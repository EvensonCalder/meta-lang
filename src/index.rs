use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Result;
use globset::{Glob, GlobSet, GlobSetBuilder};
use ignore::WalkBuilder;
use serde::{Deserialize, Serialize};

use crate::adapter;
use crate::config::{CACHE_FILE, MELA_DIR, MelaConfig};
use crate::external::ExternalDepsIndex;
use crate::hash::compute_scope_hash;
use crate::model::{
    AstSymbol, DetectedCall, Diagnostic, DiagnosticCode, GraphEdge, Reference, RelationKind, Scope,
    Severity, hashes_match,
};
use crate::scanner::scan_file;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProjectIndex {
    pub root: PathBuf,
    pub scopes: BTreeMap<String, Scope>,
    pub references: Vec<Reference>,
    pub symbols: Vec<AstSymbol>,
    pub calls: Vec<DetectedCall>,
    pub edges: Vec<GraphEdge>,
    pub scan_diagnostics: Vec<Diagnostic>,
    pub external_deps: ExternalDepsIndex,
    pub scanned_files: usize,
}

impl ProjectIndex {
    pub fn build(root: &Path, filter_paths: &[PathBuf], cfg: &MelaConfig) -> Result<Self> {
        let exclude_set = build_glob_set(&cfg.project.exclude)?;
        let include_set = if cfg.project.include.is_empty() {
            None
        } else {
            Some(build_glob_set(&cfg.project.include)?)
        };

        let files = collect_files(root, filter_paths, &exclude_set, include_set.as_ref());
        let external_deps = ExternalDepsIndex::scan_root(root);

        let mut idx = ProjectIndex {
            root: root.to_path_buf(),
            scopes: BTreeMap::new(),
            references: Vec::new(),
            symbols: Vec::new(),
            calls: Vec::new(),
            edges: Vec::new(),
            scan_diagnostics: Vec::new(),
            external_deps,
            scanned_files: files.len(),
        };

        let mut scope_locations: HashMap<String, (String, usize)> = HashMap::new();

        for abs_path in files {
            let Ok(bytes) = fs::read(&abs_path) else {
                continue;
            };
            // Skip binary files containing NUL bytes in first 8 KiB
            let sample_len = bytes.len().min(8192);
            if bytes[..sample_len].contains(&0) {
                continue;
            }
            let Ok(source) = String::from_utf8(bytes) else {
                continue;
            };

            let rel_path = to_rel_slash_path(root, &abs_path);
            let mut scan = scan_file(&rel_path, &source);
            let mut analysis =
                adapter::analyze_and_bind_file(&rel_path, &source, &mut scan.scopes, cfg);

            // Compute deterministic ScopeHash for every scope in this file
            let file_scopes_snapshot = scan.scopes.clone();
            for s in &mut scan.scopes {
                s.computed_hash = compute_scope_hash(&source, s, &file_scopes_snapshot, cfg);
            }

            // Re-bind Reference.source_scope & DetectedCall.enclosing_scope to innermost enclosing Scope
            for r in &mut scan.references {
                r.source_scope =
                    find_innermost_scope(&scan.scopes, r.span.start_line).map(|s| s.id.clone());
            }
            for c in &mut analysis.calls {
                c.enclosing_scope =
                    find_innermost_scope(&scan.scopes, c.line).map(|s| s.id.clone());
            }

            idx.scan_diagnostics.extend(scan.diagnostics);
            idx.scan_diagnostics.extend(analysis.diagnostics);
            idx.references.extend(scan.references);
            idx.symbols.extend(analysis.symbols);
            idx.calls.extend(analysis.calls);

            for scope in scan.scopes {
                if let Some((prev_file, prev_line)) = scope_locations.get(&scope.id) {
                    idx.scan_diagnostics.push(Diagnostic {
                        severity: Severity::Error,
                        code: DiagnosticCode::DuplicateScopeId,
                        message: format!(
                            "duplicate scope identity `{}` (already declared at {prev_file}:{prev_line})",
                            scope.id
                        ),
                        file: Some(scope.span.file.clone()),
                        line: Some(scope.span.start_line),
                        scope_id: Some(scope.id.clone()),
                        hint: Some("Give each Scope a unique identity within the project".to_string()),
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

        idx.resolve_hierarchy(cfg);
        idx.build_edges();
        let _ = idx.save_cache_if_initialized();

        Ok(idx)
    }

    fn resolve_hierarchy(&mut self, cfg: &MelaConfig) {
        let snapshot: Vec<Scope> = self.scopes.values().cloned().collect();
        let mut parent_map: HashMap<String, String> = HashMap::new();

        for s in &snapshot {
            // 1. Explicit `@parent`
            if let Some(ep) = &s.explicit_parent
                && ep != &s.id
                && self.scopes.contains_key(ep)
            {
                parent_map.insert(s.id.clone(), ep.clone());
                continue;
            }

            // 2. Innermost physically enclosing scope in the same file
            let physical_parent = snapshot
                .iter()
                .filter(|cand| {
                    cand.id != s.id
                        && cand.span.file == s.span.file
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
    scanned_files: usize,
    scopes: &'a BTreeMap<String, Scope>,
    references: &'a [Reference],
    edges: &'a [GraphEdge],
}

fn find_innermost_scope(scopes: &[Scope], line: usize) -> Option<&Scope> {
    scopes
        .iter()
        .filter(|s| s.span.start_line <= line && line <= s.span.end_line)
        .min_by_key(|s| s.span.end_line.saturating_sub(s.span.start_line))
}

fn build_glob_set(patterns: &[String]) -> Result<GlobSet> {
    let mut builder = GlobSetBuilder::new();
    for p in patterns {
        builder.add(Glob::new(p)?);
    }
    Ok(builder.build()?)
}

fn collect_files(
    root: &Path,
    filter_paths: &[PathBuf],
    exclude: &GlobSet,
    include: Option<&GlobSet>,
) -> Vec<PathBuf> {
    let targets: Vec<PathBuf> = if filter_paths.is_empty() {
        vec![root.to_path_buf()]
    } else {
        filter_paths
            .iter()
            .map(|p| {
                if p.is_absolute() {
                    p.clone()
                } else {
                    root.join(p)
                }
            })
            .collect()
    };

    let mut out = Vec::new();
    for target in targets {
        if target.is_file() {
            out.push(target);
            continue;
        }
        let mut wb = WalkBuilder::new(&target);
        wb.hidden(false).git_ignore(true).git_exclude(true);
        for entry in wb.build().flatten() {
            let p = entry.path();
            if !p.is_file() {
                continue;
            }
            let rel = to_rel_slash_path(root, p);
            if rel.starts_with(".git/") || rel.starts_with(".mela/") {
                continue;
            }
            if exclude.is_match(&rel) {
                continue;
            }
            if let Some(inc) = include
                && !inc.is_match(&rel)
            {
                continue;
            }
            out.push(p.to_path_buf());
        }
    }
    out.sort();
    out.dedup();
    out
}

pub fn to_rel_slash_path(root: &Path, path: &Path) -> String {
    let rel = path.strip_prefix(root).unwrap_or(path);
    rel.components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}
