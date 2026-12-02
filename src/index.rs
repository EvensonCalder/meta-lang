// @scope.file core.index
// @hash sha256:a936927b482a964d
// @implements spec.architecture sha256:d279535e138ccd5f
// @implements spec.brownfield sha256:4e5b07c8e9446a1f
// @ref default core.config sha256:a4a15e135f20636d
// @ref default core.model sha256:27080039033e61b9
// @ref default core.scanner sha256:5771b2461bf166f8
// @ref default core.hash sha256:322bf7ce71f6c7d3
// @ref default core.external sha256:863d3ff5df01ea56
// @ref default adapter.dispatch sha256:5030523d41cd065f
// Pruned filesystem walker, full scanned-file registry, Scope/Reference graph builder, and `.mela/cache.json` serializer.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use anyhow::{Context, Result, anyhow};
use globset::{Glob, GlobSet, GlobSetBuilder};
use ignore::WalkBuilder;
use serde::{Deserialize, Serialize};

use crate::adapter;
use crate::config::{CACHE_FILE, MELA_DIR, MelaConfig};
use crate::external::ExternalDepsIndex;
use crate::hash::compute_scope_hash_with_lines;
use crate::model::{
    AstSymbol, DetectedCall, Diagnostic, DiagnosticCode, FileImport, GraphEdge, Reference,
    RelationKind, Scope, Severity, hashes_match,
};
use crate::scanner::{LineSlice, scan_file_with_lines, split_lines_with_offsets};
use crate::{ANNOTATION_SPEC_VERSION, CLI_VERSION, DATA_SPEC_VERSION};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProjectIndex {
    pub root: PathBuf,
    pub scopes: BTreeMap<String, Scope>,
    pub references: Vec<Reference>,
    pub symbols: Vec<AstSymbol>,
    pub ignored_symbol_lines: Vec<(String, usize)>,
    #[serde(default)]
    pub ignored_symbol_spans: Vec<(String, usize, usize)>,
    pub ignored_files: Vec<String>,
    pub calls: Vec<DetectedCall>,
    pub edges: Vec<GraphEdge>,
    pub scan_diagnostics: Vec<Diagnostic>,
    pub external_deps: ExternalDepsIndex,
    pub scanned_files: usize,
    #[serde(default)]
    pub scanned_file_paths: Vec<String>,
    #[serde(default)]
    pub scanned_by_ext: BTreeMap<String, usize>,
    /// Root-relative files selected by explicit path filters (`None` = whole project).
    #[serde(default)]
    pub focus_files: Option<BTreeSet<String>>,
    /// Root-relative file -> declared package/namespace (Go `package` clause).
    #[serde(default)]
    pub file_namespaces: BTreeMap<String, String>,
    /// Root-relative file -> extracted module/package import declarations.
    #[serde(default)]
    pub file_imports: BTreeMap<String, Vec<FileImport>>,
}

enum PerFileOutcome {
    BinaryRejected(String),
    IgnoredFile(String),
    PlainFile(String),
    Indexed(Box<IndexedFileData>),
}

struct IndexedFileData {
    rel_path: String,
    ignored_lines: Vec<usize>,
    ignored_spans: Vec<(usize, usize)>,
    namespace: Option<String>,
    imports: Vec<FileImport>,
    scopes: Vec<Scope>,
    references: Vec<Reference>,
    symbols: Vec<AstSymbol>,
    calls: Vec<DetectedCall>,
    diagnostics: Vec<Diagnostic>,
}

impl ProjectIndex {
    pub fn build(root: &Path, filter_paths: &[PathBuf], cfg: &MelaConfig) -> Result<Self> {
        Self::build_for_query(root, filter_paths, cfg, true)
    }

    pub fn build_for_query(
        root: &Path,
        filter_paths: &[PathBuf],
        cfg: &MelaConfig,
        include_unannotated_symbols: bool,
    ) -> Result<Self> {
        let exclude_set = build_glob_set(&cfg.project.exclude)?;
        let exclude_dir_set = build_dir_prune_glob_set(&cfg.project.exclude)?;
        let include_set = if cfg.project.include.is_empty() {
            None
        } else {
            Some(build_glob_set(&cfg.project.include)?)
        };

        // Always index the whole project so references resolve; path filters only narrow reporting
        let mut files = collect_files(
            root,
            &[],
            &exclude_set,
            &exclude_dir_set,
            include_set.as_ref(),
            &cfg.project.include,
        )?;
        let focus_files = if filter_paths.is_empty() {
            None
        } else {
            let subset = collect_files(
                root,
                filter_paths,
                &exclude_set,
                &exclude_dir_set,
                include_set.as_ref(),
                &cfg.project.include,
            )?;
            let rels = subset.iter().map(|p| to_rel_slash_path(root, p)).collect();
            files.extend(subset);
            files.sort();
            files.dedup();
            Some(rels)
        };

        let mut scanned_by_ext = BTreeMap::new();
        for path in &files {
            let ext = path
                .extension()
                .and_then(|s| s.to_str())
                .filter(|s| !s.is_empty())
                .map(str::to_ascii_lowercase)
                .unwrap_or_else(|| "no-ext".to_string());
            *scanned_by_ext.entry(ext).or_insert(0) += 1;
        }

        let external_deps = ExternalDepsIndex::scan_root_with_files(root, &files);

        let mut idx = ProjectIndex {
            root: root.to_path_buf(),
            scopes: BTreeMap::new(),
            references: Vec::new(),
            symbols: Vec::new(),
            ignored_symbol_lines: Vec::new(),
            ignored_symbol_spans: Vec::new(),
            ignored_files: Vec::new(),
            calls: Vec::new(),
            edges: Vec::new(),
            scan_diagnostics: Vec::new(),
            external_deps,
            scanned_files: files.len(),
            scanned_file_paths: Vec::new(),
            scanned_by_ext,
            focus_files,
            file_namespaces: BTreeMap::new(),
            file_imports: BTreeMap::new(),
        };

        let outcomes: Vec<Option<Result<PerFileOutcome>>> = if files.len() <= 4 {
            files
                .iter()
                .map(|path| {
                    process_single_file(root, path, cfg, include_unannotated_symbols).transpose()
                })
                .collect()
        } else {
            let n_workers = std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(4)
                .min(8)
                .min(files.len());
            let next_idx = AtomicUsize::new(0);
            let worker_batches = std::thread::scope(|s| {
                let mut handles = Vec::with_capacity(n_workers);
                for _ in 0..n_workers {
                    handles.push(s.spawn(|| {
                        let mut local = Vec::new();
                        loop {
                            let i = next_idx.fetch_add(1, Ordering::Relaxed);
                            if i >= files.len() {
                                break;
                            }
                            if let Some(out) = process_single_file(
                                root,
                                &files[i],
                                cfg,
                                include_unannotated_symbols,
                            )
                            .transpose()
                            {
                                local.push((i, out));
                            }
                        }
                        local
                    }));
                }
                handles
                    .into_iter()
                    .map(|handle| handle.join())
                    .collect::<Vec<_>>()
            });
            let mut ordered: Vec<Option<Result<PerFileOutcome>>> =
                std::iter::repeat_with(|| None).take(files.len()).collect();
            for batch in worker_batches {
                for (i, out) in batch.map_err(|_| anyhow!("index worker panicked"))? {
                    ordered[i] = Some(out);
                }
            }
            ordered
        };

        let mut scope_locations: HashMap<String, (String, usize)> = HashMap::new();

        for outcome in outcomes.into_iter().flatten() {
            match outcome? {
                PerFileOutcome::BinaryRejected(ext) => {
                    idx.scanned_files = idx.scanned_files.saturating_sub(1);
                    if let Some(count) = idx.scanned_by_ext.get_mut(&ext) {
                        *count = count.saturating_sub(1);
                        if *count == 0 {
                            idx.scanned_by_ext.remove(&ext);
                        }
                    }
                }
                PerFileOutcome::IgnoredFile(rel_path) => {
                    idx.ignored_files.push(rel_path);
                }
                PerFileOutcome::PlainFile(rel_path) => {
                    idx.scanned_file_paths.push(rel_path);
                }
                PerFileOutcome::Indexed(data) => {
                    let IndexedFileData {
                        rel_path,
                        ignored_lines,
                        ignored_spans,
                        namespace,
                        imports,
                        scopes,
                        references,
                        symbols,
                        calls,
                        diagnostics,
                    } = *data;

                    idx.scanned_file_paths.push(rel_path.clone());
                    for ig_line in ignored_lines {
                        idx.ignored_symbol_lines.push((rel_path.clone(), ig_line));
                    }
                    for (ig_start, ig_end) in ignored_spans {
                        idx.ignored_symbol_spans
                            .push((rel_path.clone(), ig_start, ig_end));
                    }
                    if !imports.is_empty() {
                        idx.file_imports.insert(rel_path.clone(), imports);
                    }
                    if let Some(ns) = namespace {
                        idx.file_namespaces.insert(rel_path, ns);
                    }

                    idx.scan_diagnostics.extend(diagnostics);
                    idx.references.extend(references);
                    idx.symbols.extend(symbols);
                    idx.calls.extend(calls);

                    for scope in scopes {
                        if let Some((prev_file, prev_line)) = scope_locations.get(&scope.id) {
                            let (file, line, other_file, other_line) =
                                if idx.focus_files.as_ref().is_some_and(|focus| {
                                    focus.contains(prev_file) && !focus.contains(&scope.span.file)
                                }) {
                                    (
                                        prev_file,
                                        *prev_line,
                                        &scope.span.file,
                                        scope.span.start_line,
                                    )
                                } else {
                                    (
                                        &scope.span.file,
                                        scope.span.start_line,
                                        prev_file,
                                        *prev_line,
                                    )
                                };
                            idx.scan_diagnostics.push(Diagnostic {
                                severity: Severity::Error,
                                code: DiagnosticCode::DuplicateScopeId,
                                message: format!(
                                    "duplicate scope identity `{}` (also declared at {other_file}:{other_line})",
                                    scope.id
                                ),
                                file: Some(file.clone()),
                                line: Some(line),
                                scope_id: Some(scope.id.clone()),
                                hint: Some(
                                    "Give each Scope a unique identity within the project"
                                        .to_string(),
                                ),
                            });
                        } else {
                            scope_locations.insert(
                                scope.id.clone(),
                                (scope.span.file.clone(), scope.span.start_line),
                            );
                            idx.scopes.insert(scope.id.clone(), scope);
                        }
                    }
                }
            }
        }

        idx.resolve_hierarchy(cfg);
        idx.build_edges();

        Ok(idx)
    }

    fn resolve_hierarchy(&mut self, cfg: &MelaConfig) {
        let snapshot: Vec<Scope> = self.scopes.values().cloned().collect();
        let mut parent_map: HashMap<String, String> = HashMap::new();
        let mut by_file: HashMap<&str, Vec<&Scope>> = HashMap::new();
        for s in &snapshot {
            by_file.entry(s.span.file.as_str()).or_default().push(s);
        }

        for s in &snapshot {
            // 1. Explicit `@parent`
            if let Some(ep) = &s.explicit_parent {
                if ep != &s.id && self.scopes.contains_key(ep) {
                    parent_map.insert(s.id.clone(), ep.clone());
                }
                continue;
            }

            // 2. Innermost physically enclosing scope in the same file
            let physical_parent = by_file[s.span.file.as_str()]
                .iter()
                .filter(|cand| {
                    cand.id != s.id
                        && cand.span.start_line <= s.span.start_line
                        && cand.span.end_line >= s.span.end_line
                        && (cand.span.start_line < s.span.start_line
                            || cand.span.end_line > s.span.end_line)
                })
                .min_by_key(|cand| cand.span.end_line.saturating_sub(cand.span.start_line));

            if let Some(pp) = physical_parent {
                parent_map.insert(s.id.clone(), pp.id.clone());
                continue;
            }

            // 3. Longest dot-namespace prefix (`a.b.c` -> `a.b` -> `a`)
            if cfg.scope.hierarchy_by_id {
                let mut prefix = s.id.as_str();
                while let Some((head, _tail)) = prefix.rsplit_once('.') {
                    if self.scopes.contains_key(head) {
                        parent_map.insert(s.id.clone(), head.to_string());
                        break;
                    }
                    prefix = head;
                }
            }
        }

        // Break any accidental `@parent` cycle before writing parent/children
        for (child_id, parent_id) in &parent_map {
            let mut cur = Some(parent_id.as_str());
            let mut depth = 0;
            let mut has_cycle = false;
            while let Some(c) = cur {
                if c == child_id || depth > self.scopes.len() {
                    has_cycle = true;
                    break;
                }
                cur = parent_map.get(c).map(String::as_str);
                depth += 1;
            }
            if !has_cycle {
                if let Some(child_scope) = self.scopes.get_mut(child_id) {
                    child_scope.parent = Some(parent_id.clone());
                }
                if let Some(parent_scope) = self.scopes.get_mut(parent_id) {
                    parent_scope.children.push(child_id.clone());
                }
            }
        }

        for s in self.scopes.values_mut() {
            s.children.sort();
            s.children.dedup();
        }
    }

    fn build_edges(&mut self) {
        let mut edges = Vec::new();

        // 1. Contains & Implements edges from scopes
        for scope in self.scopes.values() {
            for child_id in &scope.children {
                if let Some(child) = self.scopes.get(child_id) {
                    edges.push(GraphEdge {
                        from: scope.id.clone(),
                        to: child_id.clone(),
                        kind: RelationKind::Contains,
                        is_external: false,
                        declared_version: None,
                        target_version: Some(child.computed_hash.clone()),
                        stale: false,
                        is_default: true,
                        intent: String::new(),
                        location: format!("{}:{}", child.span.file, child.span.start_line),
                    });
                }
            }

            for imp in &scope.implements {
                let target_scope = self.scopes.get(&imp.target);
                let target_hash = target_scope.map(|t| t.computed_hash.clone());
                let stale = match (&imp.declared_hash, &target_hash) {
                    (Some(decl), Some(comp)) => !hashes_match(decl, comp),
                    (None, _) => false,
                    (Some(_), None) => true,
                };
                edges.push(GraphEdge {
                    from: scope.id.clone(),
                    to: imp.target.clone(),
                    kind: RelationKind::Implements,
                    is_external: false,
                    declared_version: imp.declared_hash.clone(),
                    target_version: target_hash,
                    stale,
                    is_default: false,
                    intent: String::new(),
                    location: format!("{}:{}", scope.span.file, imp.line),
                });
            }
        }

        // 2. Depends edges from References
        for r in &self.references {
            let from = r
                .source_scope
                .clone()
                .unwrap_or_else(|| format!("file:{}", r.span.file));

            if r.is_external {
                let ext_node = if let Some(eco) = &r.ecosystem {
                    format!("{eco}:{}", r.target)
                } else {
                    format!("ext:{}", r.target)
                };
                let (stale, target_ver) = match &r.declared_version {
                    Some(ver) => match self.external_deps.verify(&r.target, ver) {
                        Ok(matched) => (false, matched),
                        Err((found, _)) => (true, Some(found)),
                    },
                    None => (true, None),
                };
                edges.push(GraphEdge {
                    from,
                    to: ext_node,
                    kind: RelationKind::Depends,
                    is_external: true,
                    declared_version: r.declared_version.clone(),
                    target_version: target_ver,
                    stale,
                    is_default: r.is_default,
                    intent: r.intent.clone(),
                    location: format!("{}:{}", r.span.file, r.span.start_line),
                });
            } else {
                let target_scope = self.scopes.get(&r.target);
                let target_hash = target_scope.map(|t| t.computed_hash.clone());
                let stale = match (&r.declared_version, &target_hash) {
                    (Some(decl), Some(comp)) => !hashes_match(decl, comp),
                    _ => true,
                };
                edges.push(GraphEdge {
                    from,
                    to: r.target.clone(),
                    kind: RelationKind::Depends,
                    is_external: false,
                    declared_version: r.declared_version.clone(),
                    target_version: target_hash,
                    stale,
                    is_default: r.is_default,
                    intent: r.intent.clone(),
                    location: format!("{}:{}", r.span.file, r.span.start_line),
                });
            }
        }

        self.edges = edges;
    }

    pub fn save_cache_if_initialized(&self) -> Result<()> {
        let mela_dir = self.root.join(MELA_DIR);
        if mela_dir.is_dir() {
            let cache_path = mela_dir.join(CACHE_FILE);
            let json = serde_json::to_string_pretty(&CacheSummary {
                data_spec: DATA_SPEC_VERSION,
                annotation_spec: ANNOTATION_SPEC_VERSION,
                cli_version: CLI_VERSION,
                scanned_files: self.scanned_files,
                scopes: &self.scopes,
                references: &self.references,
                edges: &self.edges,
            })?;
            fs::write(cache_path, json)?;
        }
        Ok(())
    }
}

#[derive(Serialize)]
struct CacheSummary<'a> {
    data_spec: &'static str,
    annotation_spec: &'static str,
    cli_version: &'static str,
    scanned_files: usize,
    scopes: &'a BTreeMap<String, Scope>,
    references: &'a [Reference],
    edges: &'a [GraphEdge],
}

fn file_ext_key(path: &Path) -> String {
    path.extension()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_lowercase)
        .unwrap_or_else(|| "no-ext".to_string())
}

fn is_known_binary_path(path: &Path) -> bool {
    if path
        .file_name()
        .and_then(|s| s.to_str())
        .is_some_and(|n| n.eq_ignore_ascii_case(".DS_Store"))
    {
        return true;
    }
    let Some(ext) = path.extension().and_then(|s| s.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "png"
            | "jpg"
            | "jpeg"
            | "gif"
            | "webp"
            | "ico"
            | "icns"
            | "bmp"
            | "tiff"
            | "tif"
            | "avif"
            | "woff"
            | "woff2"
            | "ttf"
            | "otf"
            | "eot"
            | "pdf"
            | "zip"
            | "tar"
            | "gz"
            | "tgz"
            | "bz2"
            | "xz"
            | "zst"
            | "7z"
            | "dmg"
            | "pkg"
            | "deb"
            | "rpm"
            | "msi"
            | "exe"
            | "dll"
            | "so"
            | "dylib"
            | "a"
            | "o"
            | "obj"
            | "wasm"
            | "pyc"
            | "pyo"
            | "class"
            | "jar"
            | "db"
            | "sqlite"
            | "sqlite3"
            | "gob"
            | "mp3"
            | "mp4"
            | "wav"
            | "ogg"
            | "webm"
            | "mov"
            | "avi"
    )
}

fn has_generated_file_header(lines: &[LineSlice<'_>]) -> bool {
    for slice in lines.iter().take(25) {
        let t = slice.text.trim_start_matches('\u{feff}').trim();
        if t.is_empty() {
            continue;
        }
        let is_comment = t.starts_with("//")
            || t.starts_with('#')
            || t.starts_with("/*")
            || t.starts_with('*')
            || t.starts_with("<!--")
            || t.starts_with("--");
        if !is_comment {
            continue;
        }
        let low = t.to_ascii_lowercase();
        if low.contains("do not edit")
            && (low.contains("code generated")
                || low.contains("auto-generated")
                || low.contains("autogenerated")
                || low.contains("automatically generated"))
        {
            return true;
        }
        if low
            .split(|c: char| !c.is_ascii_alphanumeric() && c != '@')
            .any(|tok| tok == "@generated")
        {
            return true;
        }
    }
    false
}

fn process_single_file(
    root: &Path,
    abs_path: &Path,
    cfg: &MelaConfig,
    include_unannotated_symbols: bool,
) -> Result<Option<PerFileOutcome>> {
    let bytes =
        fs::read(abs_path).with_context(|| format!("failed to read `{}`", abs_path.display()))?;
    // Skip binary files containing NUL bytes in first 8 KiB or invalid UTF-8
    let sample_len = bytes.len().min(8192);
    if bytes[..sample_len].contains(&0) {
        return Ok(Some(PerFileOutcome::BinaryRejected(file_ext_key(abs_path))));
    }
    let Ok(source) = String::from_utf8(bytes) else {
        return Ok(Some(PerFileOutcome::BinaryRejected(file_ext_key(abs_path))));
    };

    let pfx = if cfg.annotation.tag_prefix.is_empty() {
        "@"
    } else {
        cfg.annotation.tag_prefix.as_str()
    };
    let has_tag_prefix = source.contains(pfx);
    let head_sample = &source[..source.floor_char_boundary(2048)];
    let maybe_generated = head_sample.contains("DO NOT EDIT")
        || head_sample.contains("do not edit")
        || head_sample.contains("@generated");

    let rel_path = to_rel_slash_path(root, abs_path);

    // Fast-path: unannotated non-generated files cannot declare Scopes, References, or directive diagnostics.
    if !has_tag_prefix && !include_unannotated_symbols && !maybe_generated {
        return Ok(Some(PerFileOutcome::PlainFile(rel_path)));
    }

    let lines = split_lines_with_offsets(&source);

    if !has_tag_prefix {
        if maybe_generated && has_generated_file_header(&lines) {
            return Ok(Some(PerFileOutcome::IgnoredFile(rel_path)));
        }
        if !include_unannotated_symbols {
            return Ok(Some(PerFileOutcome::PlainFile(rel_path)));
        }
        let (_literal_ranges, analysis) =
            adapter::parse_file_single_pass(&rel_path, &source, &lines, cfg);
        if analysis.symbols.is_empty()
            && analysis.diagnostics.is_empty()
            && analysis.namespace.is_none()
            && analysis.imports.is_empty()
        {
            return Ok(Some(PerFileOutcome::PlainFile(rel_path)));
        }
        return Ok(Some(PerFileOutcome::Indexed(Box::new(IndexedFileData {
            rel_path,
            ignored_lines: Vec::new(),
            ignored_spans: Vec::new(),
            namespace: analysis.namespace,
            imports: analysis.imports,
            scopes: Vec::new(),
            references: Vec::new(),
            symbols: analysis.symbols,
            calls: Vec::new(),
            diagnostics: analysis.diagnostics,
        }))));
    }

    let (literal_ranges, mut analysis) =
        adapter::parse_file_single_pass(&rel_path, &source, &lines, cfg);
    let mut scan = scan_file_with_lines(
        &rel_path,
        source.len(),
        &lines,
        &literal_ranges,
        &cfg.annotation.tag_prefix,
    );
    if scan.ignore_file
        || (maybe_generated && scan.scopes.is_empty() && has_generated_file_header(&lines))
    {
        return Ok(Some(PerFileOutcome::IgnoredFile(rel_path)));
    }

    adapter::bind_scopes_with_lines(
        &rel_path,
        &source,
        &lines,
        &mut scan.scopes,
        &analysis.symbols,
        &mut analysis.diagnostics,
        cfg,
    );
    let ignored_spans = adapter::bind_ignored_lines_with_lines(
        &rel_path,
        &lines,
        &scan.scopes,
        &analysis.symbols,
        &scan.ignored_lines,
    );

    // Compute deterministic ScopeHash for every scope in this file
    let file_scopes_snapshot = scan.scopes.clone();
    for s in &mut scan.scopes {
        s.computed_hash =
            compute_scope_hash_with_lines(&lines, s, &file_scopes_snapshot, &literal_ranges, cfg);
    }

    // Re-bind Reference.source_scope, ignored_calls & DetectedCall.enclosing_scope to innermost enclosing Scope
    for s in &mut scan.scopes {
        s.ignored_calls.clear();
    }
    let mut stopped_line: Option<usize> = None;
    for (line_no, sym) in &scan.ignored_calls {
        if stopped_line == Some(*line_no) {
            continue;
        }
        if sym.starts_with(':') {
            stopped_line = Some(*line_no);
            continue;
        }
        let clean = if sym.ends_with(':') && !sym.ends_with("::") {
            stopped_line = Some(*line_no);
            sym.trim_end_matches(':')
        } else {
            sym.as_str()
        };
        if !clean.is_empty()
            && let Some(s) = find_innermost_scope_mut(&mut scan.scopes, *line_no)
            && !s.ignored_calls.iter().any(|x| x == clean)
        {
            s.ignored_calls.push(clean.to_string());
        }
    }
    for r in &mut scan.references {
        r.source_scope =
            find_innermost_scope(&scan.scopes, r.span.start_line).map(|s| s.id.clone());
    }
    if scan.scopes.is_empty() {
        analysis.calls.clear();
        if !include_unannotated_symbols {
            analysis.symbols.clear();
        }
    } else {
        for c in &mut analysis.calls {
            c.enclosing_scope = find_innermost_scope(&scan.scopes, c.line).map(|s| s.id.clone());
        }
    }

    let mut diagnostics = scan.diagnostics;
    diagnostics.extend(analysis.diagnostics);

    Ok(Some(PerFileOutcome::Indexed(Box::new(IndexedFileData {
        rel_path,
        ignored_lines: scan.ignored_lines,
        ignored_spans,
        namespace: analysis.namespace,
        imports: analysis.imports,
        scopes: scan.scopes,
        references: scan.references,
        symbols: analysis.symbols,
        calls: analysis.calls,
        diagnostics,
    }))))
}

fn find_innermost_scope(scopes: &[Scope], line: usize) -> Option<&Scope> {
    scopes
        .iter()
        .filter(|s| s.span.start_line <= line && line <= s.span.end_line)
        .min_by_key(|s| s.span.end_line.saturating_sub(s.span.start_line))
}

fn find_innermost_scope_mut(scopes: &mut [Scope], line: usize) -> Option<&mut Scope> {
    scopes
        .iter_mut()
        .filter(|s| s.span.start_line <= line && line <= s.span.end_line)
        .min_by_key(|s| s.span.end_line.saturating_sub(s.span.start_line))
}

fn normalize_glob_str(raw: &str) -> (String, bool) {
    let slash = raw.trim().replace('\\', "/");
    let mut s = slash.as_str();
    while let Some(rest) = s.strip_prefix("./") {
        s = rest;
    }
    let trailing_slash = s.ends_with('/');
    let clean = s.trim_end_matches('/').to_string();
    (clean, trailing_slash)
}

fn build_glob_set(patterns: &[String]) -> Result<GlobSet> {
    let mut builder = GlobSetBuilder::new();
    for raw in patterns {
        let (p, trailing_slash) = normalize_glob_str(raw);
        if p.is_empty() {
            continue;
        }
        builder.add(Glob::new(&p)?);
        let literal = !p.contains(['*', '?', '[', '{']);
        if (trailing_slash || literal) && !p.ends_with("/**") && p != "**" {
            builder.add(Glob::new(&format!("{p}/**"))?);
        }
    }
    Ok(builder.build()?)
}

fn build_dir_prune_glob_set(patterns: &[String]) -> Result<GlobSet> {
    let mut builder = GlobSetBuilder::new();
    for raw in patterns {
        let (p, trailing_slash) = normalize_glob_str(raw);
        let literal = !p.contains(['*', '?', '[', '{']);
        let prefix = p
            .strip_suffix("/**")
            .or((trailing_slash || literal).then_some(p.as_str()));
        if let Some(prefix) = prefix
            && !prefix.is_empty()
        {
            builder.add(Glob::new(prefix)?);
        }
    }
    Ok(builder.build()?)
}

fn static_include_roots(root: &Path, include_patterns: &[String]) -> Option<Vec<PathBuf>> {
    if include_patterns.is_empty() {
        return None;
    }
    let mut roots = Vec::new();
    for pat in include_patterns {
        let (trimmed, _) = normalize_glob_str(pat);
        let mut segs = Vec::new();
        for seg in trimmed.split('/') {
            if seg.is_empty() || seg.contains(['*', '?', '[', '{', '!']) {
                break;
            }
            segs.push(seg);
        }
        if segs.is_empty() {
            return None;
        }
        let mut pb = root.to_path_buf();
        for s in segs {
            pb.push(s);
        }
        roots.push(pb);
    }
    Some(roots)
}

enum WalkTargets {
    Single(PathBuf),
    Multiple {
        roots: HashSet<PathBuf>,
        ancestors: HashSet<PathBuf>,
    },
}

impl WalkTargets {
    fn new(roots: Vec<PathBuf>) -> Self {
        if let [root] = roots.as_slice() {
            return Self::Single(root.clone());
        }
        let mut ancestors = HashSet::new();
        for root in &roots {
            for ancestor in root.ancestors().skip(1) {
                if !ancestors.insert(ancestor.to_path_buf()) {
                    break;
                }
            }
        }
        Self::Multiple {
            roots: roots.into_iter().collect(),
            ancestors,
        }
    }

    fn matches(&self, path: &Path, is_dir: bool) -> bool {
        match self {
            Self::Single(root) => path.starts_with(root) || (is_dir && root.starts_with(path)),
            Self::Multiple { roots, ancestors } => {
                (is_dir && ancestors.contains(path))
                    || path.ancestors().any(|ancestor| roots.contains(ancestor))
            }
        }
    }
}

fn collect_files(
    root: &Path,
    filter_paths: &[PathBuf],
    exclude: &GlobSet,
    exclude_dirs: &GlobSet,
    include: Option<&GlobSet>,
    include_patterns: &[String],
) -> Result<Vec<PathBuf>> {
    let targets = if filter_paths.is_empty() {
        static_include_roots(root, include_patterns)
    } else {
        Some(filter_paths.iter().map(|path| root.join(path)).collect())
    }
    .map(WalkTargets::new);

    let explicit_hidden = filter_paths.iter().any(|p| {
        to_rel_slash_path(root, p)
            .split('/')
            .any(|seg| seg.starts_with('.') && seg != "." && seg != "..")
    });
    let allow_hidden = explicit_hidden
        || include_patterns.iter().any(|pat| {
            normalize_glob_str(pat)
                .0
                .split('/')
                .any(|seg| seg.starts_with('.') && seg != "." && seg != "..")
        });

    let root_buf = root.to_path_buf();
    let dir_pruner = exclude_dirs.clone();
    let mut walk = WalkBuilder::new(root);
    walk.current_dir(root)
        .hidden(false)
        .parents(false)
        .require_git(false)
        .git_global(false)
        .git_exclude(false)
        .add_custom_ignore_filename(".melaignore");
    walk.filter_entry(move |entry| {
        let path = entry.path();
        let is_dir = entry.file_type().is_some_and(|kind| kind.is_dir());
        if targets
            .as_ref()
            .is_some_and(|targets| !targets.matches(path, is_dir))
        {
            return false;
        }
        if entry.depth() > 0
            && !allow_hidden
            && entry.file_name().as_encoded_bytes().starts_with(b".")
        {
            return false;
        }
        if is_dir {
            let rel = to_rel_slash_path(&root_buf, path);
            return rel != ".git" && rel != ".mela" && !dir_pruner.is_match(&rel);
        }
        true
    });

    let mut out = Vec::new();
    for result in walk.build() {
        let entry = match result {
            Err(err) if err.depth().is_none() => continue,
            result => result.with_context(|| format!("failed to walk `{}`", root.display()))?,
        };
        if let Some(err) = entry.error() {
            return Err(anyhow!("failed to load ignore rules: {err}"));
        }
        let path = entry.path();
        if is_known_binary_path(path) {
            continue;
        }
        let rel = to_rel_slash_path(root, path);
        if matches!(rel.as_str(), ".melaignore" | ".gitignore")
            || exclude.is_match(&rel)
            || include.is_some_and(|include| !include.is_match(&rel))
        {
            continue;
        }
        if entry.file_type().is_some_and(|kind| kind.is_file())
            || (entry.path_is_symlink() && path.is_file())
        {
            out.push(path.to_path_buf());
        }
    }
    out.sort();
    Ok(out)
}

pub fn to_rel_slash_path(root: &Path, path: &Path) -> String {
    let rel = path.strip_prefix(root).unwrap_or(path);
    rel.components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}
