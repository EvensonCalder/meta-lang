// @scope.file core.validator
// @hash sha256:6f7553131b5c6ff6
// @implements spec.architecture sha256:d279535e138ccd5f
// @implements spec.hash_protocol sha256:db6f4877099b9c2b
// @ref default adapter.dispatch sha256:5030523d41cd065f
// @ref default core.config sha256:a4a15e135f20636d
// @ref default core.external sha256:863d3ff5df01ea56
// @ref default core.index sha256:a936927b482a964d
// @ref default core.model sha256:27080039033e61b9
// Validates spec compatibility, Scope/Reference hashes, AST calls, and stale `@ref` snippets.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;

use serde::{Deserialize, Serialize};

use crate::adapter::call_language;
use crate::config::{
    CONFIG_FILE, MELA_DIR, MelaConfig, RequireFnScope, RuleSeverity, is_supported_0_1_spec,
};
use crate::index::ProjectIndex;
use crate::model::{
    AstSymbol, BoundaryStyle, DetectedCall, Diagnostic, DiagnosticCode, FileImport, Scope,
    Severity, hashes_match,
};
use crate::{ANNOTATION_SPEC_VERSION, DATA_SPEC_VERSION};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CheckReport {
    pub root: String,
    pub valid: bool,
    pub error_count: usize,
    pub warning_count: usize,
    pub info_count: usize,
    pub scope_count: usize,
    pub reference_count: usize,
    pub scanned_files: usize,
    pub diagnostics: Vec<Diagnostic>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub snippets: BTreeMap<String, String>,
}

pub fn validate_project(index: &ProjectIndex, cfg: &MelaConfig, strict: bool) -> CheckReport {
    let mut diags: Vec<Diagnostic> = index.scan_diagnostics.clone();
    let config_rel = format!("{MELA_DIR}/{CONFIG_FILE}");

    // 0. Check decoupled `.mela/config.toml` `[versions]` compatibility
    if !is_supported_0_1_spec(&cfg.versions.annotation_spec) {
        diags.push(Diagnostic {
            severity: Severity::Error,
            code: DiagnosticCode::UnsupportedSpecVersion,
            message: format!(
                "annotation_spec `{}` in `{config_rel}` is not supported by this CLI (supports `{ANNOTATION_SPEC_VERSION}.x`)",
                cfg.versions.annotation_spec
            ),
            file: Some(config_rel.clone()),
            line: Some(1),
            scope_id: None,
            hint: Some(format!(
                "Upgrade `mela` or set `annotation_spec = \"{ANNOTATION_SPEC_VERSION}\"` in `{config_rel}`"
            )),
        });
    }
    if !is_supported_0_1_spec(&cfg.versions.data_spec) {
        diags.push(Diagnostic {
            severity: Severity::Error,
            code: DiagnosticCode::UnsupportedSpecVersion,
            message: format!(
                "data_spec `{}` in `{config_rel}` is not supported by this CLI (supports `{DATA_SPEC_VERSION}.x`)",
                cfg.versions.data_spec
            ),
            file: Some(config_rel.clone()),
            line: Some(1),
            scope_id: None,
            hint: Some(format!(
                "Upgrade `mela` or set `data_spec = \"{DATA_SPEC_VERSION}\"` in `.mela/config.toml`"
            )),
        });
    }
    if !cfg.hash.algorithm.trim().eq_ignore_ascii_case("sha256") {
        diags.push(Diagnostic {
            severity: Severity::Error,
            code: DiagnosticCode::InvalidConfig,
            message: format!(
                "unsupported `[hash] algorithm = \"{}\"` in `{config_rel}` (only `sha256` is supported)",
                cfg.hash.algorithm
            ),
            file: Some(config_rel.clone()),
            line: Some(1),
            scope_id: None,
            hint: Some("Set `algorithm = \"sha256\"` in `.mela/config.toml`".to_string()),
        });
    }
    if cfg.annotation.tag_prefix.trim().is_empty()
        || cfg.annotation.tag_prefix.chars().any(char::is_whitespace)
    {
        diags.push(Diagnostic {
            severity: Severity::Error,
            code: DiagnosticCode::InvalidConfig,
            message: format!(
                "invalid `[annotation] tag_prefix = {:?}` in `{config_rel}` (must be non-empty and contain no whitespace)",
                cfg.annotation.tag_prefix
            ),
            file: Some(config_rel),
            line: Some(1),
            scope_id: None,
            hint: Some(
                "Set a non-empty whitespace-free prefix such as `tag_prefix = \"@\"` or `tag_prefix = \"@mela.\"`"
                    .to_string(),
            ),
        });
    }

    let mut ignored_spans_by_file: HashMap<&str, Vec<(usize, usize)>> = HashMap::new();
    for (f, start, end) in &index.ignored_symbol_spans {
        ignored_spans_by_file
            .entry(f.as_str())
            .or_default()
            .push((*start, *end));
    }

    // 1. Check required function scopes (`require_fn_scope = "public" | "all"`)
    if cfg.scope.require_fn_scope != RequireFnScope::None {
        let mut scopes_by_file: HashMap<&str, Vec<&Scope>> = HashMap::new();
        for s in index.scopes.values() {
            scopes_by_file
                .entry(s.span.file.as_str())
                .or_default()
                .push(s);
        }
        for sym in &index.symbols {
            if !matches!(sym.kind.as_str(), "fn" | "method") {
                continue;
            }
            if cfg.scope.require_fn_scope == RequireFnScope::Public && !sym.is_public {
                continue;
            }
            let explicitly_ignored =
                ignored_spans_by_file
                    .get(sym.file.as_str())
                    .is_some_and(|spans| {
                        spans
                            .iter()
                            .any(|(s, e)| *s <= sym.start_line && sym.end_line <= *e)
                    });
            if explicitly_ignored {
                continue;
            }
            let file_scopes = scopes_by_file.get(sym.file.as_str());
            let covered = file_scopes.into_iter().flatten().any(|s| {
                s.boundary_style != BoundaryStyle::WholeFile
                    && s.kind != "module"
                    && s.span.start_line <= sym.start_line
                    && s.span.end_line >= sym.end_line
            });
            if !covered {
                diags.push(Diagnostic {
                    severity: Severity::Error,
                    code: DiagnosticCode::MissingFnScope,
                    message: format!(
                        "{} `{}` requires a `@scope` declaration",
                        sym.kind, sym.name
                    ),
                    file: Some(sym.file.clone()),
                    line: Some(sym.start_line),
                    scope_id: None,
                    hint: Some(format!(
                        "Add `@scope <module>.{}` above `{}`, or `@scope.ignore` to exempt it",
                        sym.name, sym.name
                    )),
                });
            }
        }
    }

    let raw_parents = compute_raw_parents(&index.scopes, cfg.scope.hierarchy_by_id);

    // 2. Validate every declared Scope
    for scope in index.scopes.values() {
        if cfg.intent.require_non_empty && scope.intent.trim().is_empty() {
            diags.push(Diagnostic {
                severity: Severity::Error,
                code: DiagnosticCode::EmptyScopeIntent,
                message: format!("scope `{}` has an empty Intent", scope.id),
                file: Some(scope.span.file.clone()),
                line: Some(scope.span.start_line),
                scope_id: Some(scope.id.clone()),
                hint: Some(
                    "Describe the purpose, design rationale, and key invariants in the scope header"
                        .to_string(),
                ),
            });
        }

        for req_sec in &cfg.intent.required_sections {
            let needle = req_sec.to_lowercase();
            if !scope.intent.to_lowercase().contains(&needle) {
                diags.push(Diagnostic {
                    severity: Severity::Error,
                    code: DiagnosticCode::MissingIntentSection,
                    message: format!(
                        "scope `{}` Intent is missing required section `{req_sec}`",
                        scope.id
                    ),
                    file: Some(scope.span.file.clone()),
                    line: Some(scope.span.start_line),
                    scope_id: Some(scope.id.clone()),
                    hint: Some(format!("Include `{req_sec}:` in the Intent comment")),
                });
            }
        }

        if cfg.intent.max_lines > 0 {
            let line_count = scope.intent.lines().count();
            if line_count > cfg.intent.max_lines {
                diags.push(Diagnostic {
                    severity: if strict {
                        Severity::Error
                    } else {
                        Severity::Warning
                    },
                    code: DiagnosticCode::ScopeIntentTooLong,
                    message: format!(
                        "scope `{}` Intent has {line_count} lines (exceeds configured max_lines = {})",
                        scope.id, cfg.intent.max_lines
                    ),
                    file: Some(scope.span.file.clone()),
                    line: Some(scope.span.start_line),
                    scope_id: Some(scope.id.clone()),
                    hint: Some(
                        "Keep Intent concise and focused on non-obvious design decisions"
                            .to_string(),
                    ),
                });
            }
        }

        match &scope.declared_hash {
            None => {
                diags.push(Diagnostic {
                    severity: Severity::Error,
                    code: DiagnosticCode::ScopeHashMissing,
                    message: format!(
                        "scope `{}` is missing `@hash` (computed: `{}`)",
                        scope.id, scope.computed_hash
                    ),
                    file: Some(scope.span.file.clone()),
                    line: Some(scope.span.start_line),
                    scope_id: Some(scope.id.clone()),
                    hint: Some("Run `mela hash --write` to populate Scope hashes".to_string()),
                });
            }
            Some(decl) if is_placeholder_hash(&decl.raw) => {
                diags.push(Diagnostic {
                    severity: Severity::Error,
                    code: DiagnosticCode::ScopeHashMissing,
                    message: format!(
                        "scope `{}` has placeholder `@hash {}` (computed: `{}`)",
                        scope.id, decl.raw, scope.computed_hash
                    ),
                    file: Some(scope.span.file.clone()),
                    line: Some(decl.line),
                    scope_id: Some(scope.id.clone()),
                    hint: Some("Run `mela hash --write` to populate Scope hashes".to_string()),
                });
            }
            Some(decl) if !scope.hash_matches() => {
                diags.push(Diagnostic {
                    severity: Severity::Error,
                    code: DiagnosticCode::ScopeHashMismatch,
                    message: format!(
                        "scope `{}` content changed: declared `{}`, computed `{}`",
                        scope.id, decl.raw, scope.computed_hash
                    ),
                    file: Some(scope.span.file.clone()),
                    line: Some(decl.line),
                    scope_id: Some(scope.id.clone()),
                    hint: Some(
                        "Review Intent accuracy, then run `mela hash --write` and check callers"
                            .to_string(),
                    ),
                });
            }
            _ => {}
        }

        // Validate explicit `@parent` existence and acyclicity
        if let Some(ep) = &scope.explicit_parent {
            if !index.scopes.contains_key(ep) {
                diags.push(Diagnostic {
                    severity: Severity::Error,
                    code: DiagnosticCode::ParentTargetNotFound,
                    message: format!(
                        "scope `{}` `@parent {}` targets an unknown Scope",
                        scope.id, ep
                    ),
                    file: Some(scope.span.file.clone()),
                    line: Some(scope.span.start_line),
                    scope_id: Some(scope.id.clone()),
                    hint: Some(
                        "Declare the parent Scope or update `@parent` to an existing Scope ID"
                            .to_string(),
                    ),
                });
            } else if parent_reaches(&raw_parents, index.scopes.len(), ep, &scope.id) {
                diags.push(Diagnostic {
                    severity: Severity::Error,
                    code: DiagnosticCode::ParentCycle,
                    message: format!(
                        "scope `{}` `@parent {}` forms a hierarchy cycle",
                        scope.id, ep
                    ),
                    file: Some(scope.span.file.clone()),
                    line: Some(scope.span.start_line),
                    scope_id: Some(scope.id.clone()),
                    hint: Some(
                        "Break the `@parent` cycle so Scope containment forms a tree".to_string(),
                    ),
                });
            }
        }

        // Validate `@implements` links
        for imp in &scope.implements {
            match index.scopes.get(&imp.target) {
                None => {
                    diags.push(Diagnostic {
                        severity: Severity::Error,
                        code: DiagnosticCode::ImplementsTargetNotFound,
                        message: format!(
                            "scope `{}` `@implements {}` targets an unknown Scope",
                            scope.id, imp.target
                        ),
                        file: Some(scope.span.file.clone()),
                        line: Some(imp.line),
                        scope_id: Some(scope.id.clone()),
                        hint: None,
                    });
                }
                Some(target_scope) => {
                    if implements_reaches(&index.scopes, &imp.target, &scope.id) {
                        let msg = if imp.target == scope.id {
                            format!("scope `{}` cannot `@implements` itself", scope.id)
                        } else {
                            format!(
                                "scope `{}` `@implements {}` forms a cycle",
                                scope.id, imp.target
                            )
                        };
                        diags.push(Diagnostic {
                            severity: Severity::Error,
                            code: DiagnosticCode::ImplementsCycle,
                            message: msg,
                            file: Some(scope.span.file.clone()),
                            line: Some(imp.line),
                            scope_id: Some(scope.id.clone()),
                            hint: Some(
                                "`@implements` must form a DAG from implementation Scopes to higher-level specs"
                                    .to_string(),
                            ),
                        });
                    }
                    match &imp.declared_hash {
                        None if cfg.validation.require_implements_hash => {
                            diags.push(Diagnostic {
                                severity: Severity::Error,
                                code: DiagnosticCode::RefHashMissing,
                                message: format!(
                                    "scope `{}` `@implements {}` is missing target Spec hash",
                                    scope.id, imp.target
                                ),
                                file: Some(scope.span.file.clone()),
                                line: Some(imp.line),
                                scope_id: Some(scope.id.clone()),
                                hint: Some(format!(
                                    "Target `{}` currently has hash `{}`",
                                    imp.target, target_scope.computed_hash
                                )),
                            });
                        }
                        Some(decl_hash)
                            if !hashes_match(decl_hash, &target_scope.computed_hash) =>
                        {
                            diags.push(Diagnostic {
                                severity: Severity::Error,
                                code: DiagnosticCode::ImplementsHashStale,
                                message: format!(
                                    "scope `{}` implements `{}` at stale hash `{}` (target current hash: `{}` at {}:{})",
                                    scope.id,
                                    imp.target,
                                    decl_hash,
                                    target_scope.computed_hash,
                                    target_scope.span.file,
                                    target_scope.span.start_line
                                ),
                                file: Some(scope.span.file.clone()),
                                line: Some(imp.line),
                                scope_id: Some(scope.id.clone()),
                                hint: Some(format!(
                                    "Verify implementation still satisfies `{}` and update `@implements {} {}`",
                                    imp.target, imp.target, target_scope.computed_hash
                                )),
                            });
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    // 3. Validate every Reference
    for r in &index.references {
        if r.is_default && !cfg.annotation.allow_default_ref {
            diags.push(Diagnostic {
                severity: Severity::Error,
                code: DiagnosticCode::EmptyRefIntent,
                message: format!(
                    "`@ref default` on `{}` is disabled by project config (`allow_default_ref = false`)",
                    r.target
                ),
                file: Some(r.span.file.clone()),
                line: Some(r.span.start_line),
                scope_id: r.source_scope.clone(),
                hint: Some(
                    "Provide an explicit call Intent explaining why this dependency is needed"
                        .to_string(),
                ),
            });
        } else if !r.is_default && r.intent.trim().is_empty() {
            diags.push(Diagnostic {
                severity: Severity::Error,
                code: DiagnosticCode::EmptyRefIntent,
                message: format!(
                    "reference to `{}` is missing call Intent (and is not marked `default`)",
                    r.target
                ),
                file: Some(r.span.file.clone()),
                line: Some(r.span.start_line),
                scope_id: r.source_scope.clone(),
                hint: Some(format!(
                    "Add comment lines explaining the call purpose, or use `@ref default {} ...`",
                    r.target
                )),
            });
        }

        if r.is_external {
            match &r.declared_version {
                None => {
                    diags.push(Diagnostic {
                        severity: Severity::Error,
                        code: DiagnosticCode::RefHashMissing,
                        message: format!(
                            "external reference `{}` is missing a version specifier",
                            r.target
                        ),
                        file: Some(r.span.file.clone()),
                        line: Some(r.span.start_line),
                        scope_id: r.source_scope.clone(),
                        hint: Some(format!("Specify version as `{}@<version>`", r.target)),
                    });
                }
                Some(ver) => {
                    if cfg.validation.check_external_deps
                        && cfg.validation.external_dep_severity != RuleSeverity::Off
                    {
                        match index.external_deps.verify(&r.target, ver) {
                            Ok(Some(_)) => {}
                            Ok(None) => {
                                if strict && index.external_deps.has_any_manifest {
                                    diags.push(Diagnostic {
                                        severity: Severity::Info,
                                        code: DiagnosticCode::ExternalDepUnverified,
                                        message: format!(
                                            "external package `{}@{ver}` could not be verified against local project manifests",
                                            r.target
                                        ),
                                        file: Some(r.span.file.clone()),
                                        line: Some(r.span.start_line),
                                        scope_id: r.source_scope.clone(),
                                        hint: None,
                                    });
                                }
                            }
                            Err((actual_vers, manifest_src)) => {
                                let sev = match cfg.validation.external_dep_severity {
                                    RuleSeverity::Error => Severity::Error,
                                    RuleSeverity::Warning => {
                                        if strict {
                                            Severity::Error
                                        } else {
                                            Severity::Warning
                                        }
                                    }
                                    RuleSeverity::Off => Severity::Info,
                                };
                                diags.push(Diagnostic {
                                    severity: sev,
                                    code: DiagnosticCode::ExternalDepMismatch,
                                    message: format!(
                                        "external dependency `{}@{ver}` does not match `{actual_vers}` in {manifest_src}",
                                        r.target
                                    ),
                                    file: Some(r.span.file.clone()),
                                    line: Some(r.span.start_line),
                                    scope_id: r.source_scope.clone(),
                                    hint: Some(format!(
                                        "Review compatibility with `{actual_vers}` and update `@ref` version"
                                    )),
                                });
                            }
                        }
                    }
                }
            }
        } else {
            // Internal Scope Reference
            match index.scopes.get(&r.target) {
                None => {
                    diags.push(Diagnostic {
                        severity: Severity::Error,
                        code: DiagnosticCode::RefTargetNotFound,
                        message: format!(
                            "reference target `{}` does not match any declared Scope",
                            r.target
                        ),
                        file: Some(r.span.file.clone()),
                        line: Some(r.span.start_line),
                        scope_id: r.source_scope.clone(),
                        hint: Some(
                            "Verify the target Scope ID (or use `pkg@version` for external libraries)"
                                .to_string(),
                        ),
                    });
                }
                Some(target_scope) => match &r.declared_version {
                    None => {
                        diags.push(Diagnostic {
                            severity: Severity::Error,
                            code: DiagnosticCode::RefHashMissing,
                            message: format!(
                                "reference to `{}` is missing target Reference Hash",
                                r.target
                            ),
                            file: Some(r.span.file.clone()),
                            line: Some(r.span.start_line),
                            scope_id: r.source_scope.clone(),
                            hint: Some(format!(
                                "Target `{}` ({}:{}) currently has hash `{}`; verify semantics and write it explicitly",
                                target_scope.id,
                                target_scope.span.file,
                                target_scope.span.start_line,
                                target_scope.computed_hash
                            )),
                        });
                    }
                    Some(decl) if is_placeholder_hash(decl) => {
                        diags.push(Diagnostic {
                            severity: Severity::Error,
                            code: DiagnosticCode::RefHashMissing,
                            message: format!(
                                "reference to `{}` has placeholder hash `{decl}`",
                                r.target
                            ),
                            file: Some(r.span.file.clone()),
                            line: Some(r.span.start_line),
                            scope_id: r.source_scope.clone(),
                            hint: Some(format!(
                                "Target `{}` ({}:{}) currently has hash `{}`; verify semantics and write it explicitly",
                                target_scope.id,
                                target_scope.span.file,
                                target_scope.span.start_line,
                                target_scope.computed_hash
                            )),
                        });
                    }
                    Some(decl) if !hashes_match(decl, &target_scope.computed_hash) => {
                        let target_summary = target_scope
                            .intent
                            .lines()
                            .find(|l| !l.trim().is_empty())
                            .map(|l| l.trim())
                            .unwrap_or("<empty>");
                        diags.push(Diagnostic {
                            severity: Severity::Error,
                            code: DiagnosticCode::RefHashStale,
                            message: format!(
                                "stale reference to `{}`: reference has `{decl}`, target current hash is `{}` ({}:{})",
                                r.target,
                                target_scope.computed_hash,
                                target_scope.span.file,
                                target_scope.span.start_line
                            ),
                            file: Some(r.span.file.clone()),
                            line: Some(r.span.start_line),
                            scope_id: r.source_scope.clone(),
                            hint: Some(format!(
                                "Target `{}` intent: \"{}\". Verify call compatibility, then update `@ref` hash to `{}`",
                                target_scope.id, target_summary, target_scope.computed_hash
                            )),
                        });
                    }
                    _ => {}
                },
            }
        }
    }

    // 4. AST-assisted unreferenced / unresolved call checks
    if cfg.validation.check_calls && cfg.validation.unreferenced_call_severity != RuleSeverity::Off
    {
        check_ast_calls(index, cfg, strict, &ignored_spans_by_file, &mut diags);
    }

    // Explicit path filters narrow reporting, but project-level config diagnostics always apply
    if let Some(focus) = &index.focus_files {
        let config_rel = format!("{MELA_DIR}/{CONFIG_FILE}");
        diags.retain(|d| {
            d.file
                .as_ref()
                .is_none_or(|f| f == &config_rel || focus.contains(f))
        });
    }

    // Sort deterministically by severity, file, line, then drop exact duplicates
    diags.sort_by(|a, b| {
        a.severity
            .cmp(&b.severity)
            .then_with(|| a.file.cmp(&b.file))
            .then_with(|| a.line.cmp(&b.line))
    });
    let mut seen = HashSet::new();
    diags.retain(|d| {
        seen.insert((
            format!("{:?}", d.code),
            d.file.clone(),
            d.line,
            d.message.clone(),
        ))
    });

    // Populate exact source-line snippets for diagnostics so AI agents can call `edit_file`
    // directly without redundant `read_file` round-trips.
    let mut file_cache: HashMap<String, Vec<String>> = HashMap::new();
    let mut snippets = BTreeMap::new();
    for d in &diags {
        if let (Some(f), Some(l)) = (&d.file, d.line)
            && l >= 1
        {
            let key = format!("{f}:{l}");
            if snippets.contains_key(&key) {
                continue;
            }
            let lines = file_cache.entry(f.clone()).or_insert_with(|| {
                fs::read_to_string(index.root.join(f))
                    .map(|s| s.lines().map(str::to_string).collect())
                    .unwrap_or_default()
            });
            if let Some(raw_line) = lines.get(l - 1) {
                snippets.insert(key, raw_line.clone());
            }
        }
    }

    let error_count = diags
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .count();
    let warning_count = diags
        .iter()
        .filter(|d| d.severity == Severity::Warning)
        .count();
    let info_count = diags
        .iter()
        .filter(|d| d.severity == Severity::Info)
        .count();

    let (scope_count, reference_count, scanned_files) = match &index.focus_files {
        Some(focus) => (
            index
                .scopes
                .values()
                .filter(|s| focus.contains(&s.span.file))
                .count(),
            index
                .references
                .iter()
                .filter(|r| focus.contains(&r.span.file))
                .count(),
            focus.len(),
        ),
        None => (
            index.scopes.len(),
            index.references.len(),
            index.scanned_files,
        ),
    };

    CheckReport {
        root: index.root.display().to_string(),
        valid: error_count == 0,
        error_count,
        warning_count,
        info_count,
        scope_count,
        reference_count,
        scanned_files,
        diagnostics: diags,
        snippets,
    }
}

fn compute_raw_parents<'a>(
    scopes: &'a BTreeMap<String, Scope>,
    hierarchy_by_id: bool,
) -> HashMap<&'a str, &'a str> {
    let mut by_file: HashMap<&str, Vec<&Scope>> = HashMap::new();
    for s in scopes.values() {
        by_file.entry(s.span.file.as_str()).or_default().push(s);
    }
    let mut raw: HashMap<&'a str, &'a str> = HashMap::new();
    for s in scopes.values() {
        if let Some(ep) = &s.explicit_parent {
            if let Some((target_id, _)) = scopes.get_key_value(ep.as_str()) {
                raw.insert(s.id.as_str(), target_id.as_str());
            }
            continue;
        }
        let physical_parent = by_file[s.span.file.as_str()]
            .iter()
            .copied()
            .filter(|cand| {
                cand.id != s.id
                    && cand.span.start_line <= s.span.start_line
                    && cand.span.end_line >= s.span.end_line
                    && (cand.span.start_line < s.span.start_line
                        || cand.span.end_line > s.span.end_line)
            })
            .min_by_key(|cand| cand.span.end_line.saturating_sub(cand.span.start_line));
        if let Some(pp) = physical_parent {
            raw.insert(s.id.as_str(), pp.id.as_str());
            continue;
        }
        if hierarchy_by_id {
            let mut prefix = s.id.as_str();
            while let Some((head, _)) = prefix.rsplit_once('.') {
                if let Some((target_id, _)) = scopes.get_key_value(head) {
                    raw.insert(s.id.as_str(), target_id.as_str());
                    break;
                }
                prefix = head;
            }
        }
    }
    raw
}

fn parent_reaches(
    raw_parents: &HashMap<&str, &str>,
    max_steps: usize,
    start: &str,
    goal: &str,
) -> bool {
    let mut cur = Some(start);
    let mut depth = 0usize;
    while let Some(id) = cur {
        if id == goal {
            return true;
        }
        if depth > max_steps {
            break;
        }
        cur = raw_parents.get(id).copied();
        depth += 1;
    }
    false
}

fn implements_reaches(scopes: &BTreeMap<String, Scope>, start: &str, goal: &str) -> bool {
    if start == goal {
        return true;
    }
    let mut visited: HashSet<&str> = HashSet::from([start]);
    let mut stack: Vec<&str> = vec![start];
    while let Some(cur) = stack.pop() {
        if let Some(s) = scopes.get(cur) {
            for imp in &s.implements {
                if imp.target == goal {
                    return true;
                }
                if visited.insert(imp.target.as_str()) {
                    stack.push(imp.target.as_str());
                }
            }
        }
    }
    false
}

fn is_container_kind(kind: &str) -> bool {
    matches!(kind, "class" | "impl" | "struct" | "trait" | "interface")
}

/// Per-file view of AST symbols used to resolve calls lexically.
#[derive(Default)]
struct FileSymbols<'a> {
    symbols: Vec<&'a AstSymbol>,
    is_method: Vec<bool>,
}

impl<'a> FileSymbols<'a> {
    fn new(symbols: Vec<&'a AstSymbol>) -> Self {
        let is_method = symbols
            .iter()
            .enumerate()
            .map(|(i, sym)| {
                sym.kind == "method"
                    || symbols
                        .iter()
                        .enumerate()
                        .filter(|(j, o)| {
                            *j != i
                                && o.start_line <= sym.start_line
                                && sym.end_line <= o.end_line
                                && (o.start_line, o.end_line) != (sym.start_line, sym.end_line)
                        })
                        .min_by_key(|(_, o)| o.end_line.saturating_sub(o.start_line))
                        .is_some_and(|(_, o)| is_container_kind(&o.kind))
            })
            .collect();
        Self { symbols, is_method }
    }

    fn innermost_method(&self, line: usize) -> Option<&'a AstSymbol> {
        self.symbols
            .iter()
            .copied()
            .filter(|sym| sym.kind == "method" && sym.start_line <= line && line <= sym.end_line)
            .min_by_key(|sym| sym.end_line.saturating_sub(sym.start_line))
    }

    fn container_of(&self, sym: &AstSymbol) -> Option<&'a AstSymbol> {
        self.symbols
            .iter()
            .copied()
            .filter(|o| {
                is_container_kind(&o.kind)
                    && o.start_line <= sym.start_line
                    && sym.end_line <= o.end_line
                    && (o.start_line, o.end_line) != (sym.start_line, sym.end_line)
            })
            .min_by_key(|o| o.end_line.saturating_sub(o.start_line))
    }

    fn innermost_container(&self, line: usize) -> Option<&'a AstSymbol> {
        self.symbols
            .iter()
            .copied()
            .filter(|sym| {
                is_container_kind(&sym.kind) && sym.start_line <= line && line <= sym.end_line
            })
            .min_by_key(|sym| sym.end_line.saturating_sub(sym.start_line))
    }

    /// True when `sym` is declared strictly inside another function or method body (e.g. a local
    /// closure like `const onChange = ...` or nested helper `cleanup`), which cannot be called
    /// from any external Scope.
    fn is_local_nested(&self, sym: &AstSymbol) -> bool {
        self.symbols.iter().any(|o| {
            matches!(o.kind.as_str(), "fn" | "method")
                && o.start_line <= sym.start_line
                && sym.end_line <= o.end_line
                && (o.start_line, o.end_line) != (sym.start_line, sym.end_line)
        })
    }

    /// Collects the base type name of `container` plus any same-file superclass chain (`c.owner`).
    fn owner_chain(&self, container: &'a AstSymbol) -> HashSet<String> {
        let mut chain = HashSet::new();
        let mut cur_name = Some(type_base_name(&container.name).to_string());
        let mut cur_sym = Some(container);
        for _ in 0..8 {
            let Some(name) = cur_name.take() else {
                break;
            };
            if !chain.insert(name) {
                break;
            }
            if let Some(next_base) = cur_sym.and_then(|s| s.owner.as_deref()) {
                let base = type_base_name(next_base).to_string();
                cur_sym = self
                    .symbols
                    .iter()
                    .copied()
                    .find(|o| is_container_kind(&o.kind) && type_base_name(&o.name) == base);
                cur_name = Some(base);
            }
        }
        chain
    }

    /// Non-method `fn`/`class` declarations named `name` (bare-name call targets).
    fn free_defs<'s>(&'s self, name: &'s str) -> impl Iterator<Item = &'a AstSymbol> + 's {
        self.symbols
            .iter()
            .zip(&self.is_method)
            .filter(move |(sym, m)| {
                !**m && sym.name == name && matches!(sym.kind.as_str(), "fn" | "class")
            })
            .map(|(sym, _)| *sym)
    }

    /// The AST symbol a Scope is bound to, and whether it is a method.
    fn scope_symbol(&self, scope: &Scope) -> Option<(&'a AstSymbol, bool)> {
        let name = scope.symbol_name.as_deref()?;
        self.symbols
            .iter()
            .zip(&self.is_method)
            .filter(|(sym, _)| {
                (sym.name == name || sym.name.strip_prefix('#') == Some(name))
                    && scope.span.start_line <= sym.start_line
                    && sym.end_line <= scope.span.end_line
            })
            .min_by_key(|(sym, _)| sym.start_line)
            .map(|(sym, m)| (*sym, *m))
    }
}

/// Call-resolution facts about a candidate Scope.
#[derive(Clone)]
struct CandidateInfo {
    is_method: bool,
    owner: Option<String>,
    receiver: Option<String>,
    container_base: Option<String>,
    /// Normalized module/type/package names a qualifier may use to address this Scope.
    names: HashSet<String>,
}

fn norm_ident(s: &str) -> String {
    s.chars()
        .filter(|c| !matches!(c, '_' | '-'))
        .flat_map(char::to_lowercase)
        .collect()
}

fn is_generic_owner_word(word: &str) -> bool {
    matches!(
        word.to_ascii_lowercase().as_str(),
        "state"
            | "store"
            | "cache"
            | "observer"
            | "manager"
            | "service"
            | "handler"
            | "controller"
            | "provider"
            | "context"
            | "config"
            | "local"
            | "index"
            | "base"
            | "mock"
            | "fake"
            | "demo"
            | "test"
            | "data"
            | "item"
            | "value"
            | "event"
            | "error"
            | "backend"
            | "storage"
            | "plugin"
    )
}

fn push_owner_words(raw_names: &mut Vec<String>, owner: &str) {
    let chars: Vec<char> = owner.chars().collect();
    let mut start = 0usize;
    for i in 1..chars.len() {
        let prev = chars[i - 1];
        let curr = chars[i];
        let next_is_lower = chars.get(i + 1).is_some_and(|c| c.is_lowercase());
        if (prev.is_lowercase() && curr.is_uppercase())
            || (prev.is_uppercase() && curr.is_uppercase() && next_is_lower)
        {
            let word: String = chars[start..i].iter().collect();
            if word.len() >= 3 && !is_generic_owner_word(&word) {
                raw_names.push(word);
            }
            start = i;
        }
    }
    if start > 0 && start < chars.len() {
        let word: String = chars[start..].iter().collect();
        if word.len() >= 3 && !is_generic_owner_word(&word) {
            raw_names.push(word);
        }
    }
}

fn strip_call_and_index_args(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut paren = 0usize;
    let mut bracket = 0usize;
    for ch in s.chars() {
        match ch {
            '(' => paren += 1,
            ')' => paren = paren.saturating_sub(1),
            '[' => bracket += 1,
            ']' => bracket = bracket.saturating_sub(1),
            _ if paren == 0 && bracket == 0 => out.push(ch),
            _ => {}
        }
    }
    out
}

fn type_base_name(t: &str) -> &str {
    let t = t.trim().trim_start_matches(['*', '&']);
    t.split(['<', '[', ' ']).next().unwrap_or(t)
}

#[derive(Clone)]
struct CandidateEntry<'a> {
    scope: &'a Scope,
    info: CandidateInfo,
}

fn push_module_dir_name(raw_names: &mut Vec<String>, file_path: &str, file_stem: &str) {
    let is_barrel = matches!(file_stem, "mod" | "lib" | "__init__" | "index");
    let is_go_pkg = file_path.ends_with(".go");
    if (is_barrel || is_go_pkg)
        && let Some((dir, _)) = file_path.rsplit_once('/')
    {
        let dir_leaf = dir.rsplit('/').next().unwrap_or(dir);
        if dir_leaf != "src" {
            raw_names.push(dir_leaf.to_string());
        }
    }
}

impl CandidateInfo {
    fn build(scope: &Scope, syms: &FileSymbols<'_>, namespace: Option<&String>) -> Self {
        let bound = syms.scope_symbol(scope);
        let symbol = bound.map(|(sym, _)| sym);
        let is_method = scope.kind == "method" || bound.is_some_and(|(_, m)| m);
        let container_base = symbol
            .and_then(|sym| syms.container_of(sym))
            .map(|c| type_base_name(&c.name).to_string());
        let owner = symbol
            .and_then(|sym| sym.owner.clone())
            .or_else(|| container_base.clone());
        let receiver = symbol.and_then(|sym| sym.receiver.clone());
        let mut raw_names: Vec<String> = scope.id.split('.').map(str::to_string).collect();
        raw_names.pop();
        let file_name = scope
            .span
            .file
            .rsplit('/')
            .next()
            .unwrap_or(&scope.span.file);
        let file_stem = file_name.split('.').next().unwrap_or(file_name);
        raw_names.push(file_stem.to_string());
        if !(is_method && owner.is_some()) {
            push_module_dir_name(&mut raw_names, &scope.span.file, file_stem);
        }
        if let Some(ref own) = owner {
            raw_names.push(own.clone());
            push_owner_words(&mut raw_names, own);
        }
        raw_names.extend(namespace.cloned());
        let names = raw_names.iter().map(|n| norm_ident(n)).collect();
        CandidateInfo {
            is_method,
            owner,
            receiver,
            container_base,
            names,
        }
    }

    fn build_for_whole_file_symbol(
        scope: &Scope,
        sym: &AstSymbol,
        is_method: bool,
        syms: &FileSymbols<'_>,
        namespace: Option<&String>,
    ) -> Option<Self> {
        let container_base = syms
            .container_of(sym)
            .map(|c| type_base_name(&c.name).to_string());
        let owner = sym.owner.clone().or_else(|| container_base.clone());
        let receiver = sym.receiver.clone();
        let file_name = scope
            .span
            .file
            .rsplit('/')
            .next()
            .unwrap_or(&scope.span.file);
        let file_stem = file_name.split('.').next().unwrap_or(file_name);
        if is_method {
            if !matches!(sym.kind.as_str(), "fn" | "method") {
                return None;
            }
            let owner_name = owner.as_ref()?;
            let mut raw_names: Vec<String> = Vec::new();
            if let Some(leaf) = scope.id.rsplit('.').next() {
                raw_names.push(leaf.to_string());
            }
            raw_names.push(file_stem.to_string());
            raw_names.push(owner_name.clone());
            push_owner_words(&mut raw_names, owner_name);
            raw_names.extend(namespace.cloned());
            let names = raw_names.iter().map(|n| norm_ident(n)).collect();
            return Some(CandidateInfo {
                is_method: true,
                owner,
                receiver,
                container_base,
                names,
            });
        }
        if !matches!(sym.kind.as_str(), "fn" | "class") {
            return None;
        }
        let mut raw_names: Vec<String> = Vec::new();
        if let Some(leaf) = scope.id.rsplit('.').next() {
            raw_names.push(leaf.to_string());
        }
        raw_names.push(file_stem.to_string());
        push_module_dir_name(&mut raw_names, &scope.span.file, file_stem);
        raw_names.extend(namespace.cloned());
        let names = raw_names.iter().map(|n| norm_ident(n)).collect();
        Some(CandidateInfo {
            is_method: false,
            owner: None,
            receiver: None,
            container_base: None,
            names,
        })
    }

    fn addressed_by(&self, qualifier_seg: &str) -> bool {
        let n = norm_ident(qualifier_seg);
        if n.is_empty() {
            return false;
        }
        if self.names.contains(&n) {
            return true;
        }
        if n.len() >= 3 {
            return self.names.iter().any(|cand| {
                let min_len = n.len().min(cand.len());
                let max_len = n.len().max(cand.len());
                cand.len() >= 5
                    && min_len * 2 >= max_len
                    && (cand.starts_with(&n) || n.starts_with(cand.as_str()))
            });
        }
        false
    }
}

fn parent_dir(file: &str) -> &str {
    file.rsplit_once('/').map(|(d, _)| d).unwrap_or("")
}

enum Qualifier<'q> {
    None { from_module_path: bool },
    SelfLike,
    Named(&'q str),
}

/// Normalizes call qualifiers: Rust `crate::`/`super::`/`self::` paths are module-relative and
/// `Self::` / Python `super()` / `this` / `cls` / ES `#private` address the enclosing type.
fn classify_qualifier(call: &DetectedCall) -> Qualifier<'_> {
    if call.short_name.starts_with('#') {
        return Qualifier::SelfLike;
    }
    let Some(q) = call.qualifier.as_deref() else {
        return Qualifier::None {
            from_module_path: false,
        };
    };
    if matches!(q, "self" | "this" | "cls" | "Self" | "super()") {
        return Qualifier::SelfLike;
    }
    if call.callee_text.contains("::") {
        let mut rest = q;
        let mut stripped_rel = false;
        loop {
            if let Some((head, tail)) = rest.split_once("::") {
                if matches!(head, "crate" | "super" | "self") {
                    rest = tail;
                    stripped_rel = true;
                    continue;
                }
            } else if matches!(rest, "crate" | "super" | "self") {
                return Qualifier::None {
                    from_module_path: true,
                };
            }
            break;
        }
        if rest.is_empty() {
            return Qualifier::None {
                from_module_path: stripped_rel,
            };
        }
        if rest == "Self" {
            return Qualifier::SelfLike;
        }
        return Qualifier::Named(rest);
    }
    Qualifier::Named(q)
}

fn is_js_ts_file(path: &str) -> bool {
    matches!(
        path.rsplit('.').next(),
        Some("ts" | "tsx" | "mts" | "cts" | "js" | "jsx" | "mjs" | "cjs")
    )
}

fn is_builtin_global_receiver(file: &str, root_ident: &str) -> bool {
    if is_js_ts_file(file) {
        return matches!(
            root_ident,
            "console"
                | "Math"
                | "Object"
                | "Array"
                | "JSON"
                | "Promise"
                | "Date"
                | "Number"
                | "String"
                | "Boolean"
                | "RegExp"
                | "Error"
                | "Map"
                | "Set"
                | "WeakMap"
                | "WeakSet"
                | "Symbol"
                | "Reflect"
                | "Proxy"
                | "Intl"
                | "URL"
                | "URLSearchParams"
                | "Headers"
                | "Request"
                | "Response"
                | "AbortController"
                | "AbortSignal"
                | "FormData"
                | "Blob"
                | "File"
                | "FileReader"
                | "TextEncoder"
                | "TextDecoder"
                | "WebSocket"
                | "EventSource"
                | "BroadcastChannel"
                | "MessageChannel"
                | "Notification"
                | "Worker"
                | "SharedWorker"
                | "ServiceWorker"
                | "Performance"
                | "ResizeObserver"
                | "IntersectionObserver"
                | "MutationObserver"
                | "indexedDB"
                | "localStorage"
                | "sessionStorage"
                | "navigator"
                | "window"
                | "document"
                | "location"
                | "history"
                | "performance"
                | "crypto"
                | "globalThis"
                | "process"
                | "Buffer"
        );
    }
    if file.ends_with(".rs") {
        return matches!(root_ident, "std" | "core" | "alloc");
    }
    false
}

fn ts_package_name(spec: &str) -> &str {
    if let Some(rest) = spec.strip_prefix('@') {
        let mut parts = rest.splitn(3, '/');
        match (parts.next(), parts.next()) {
            (Some(scope), Some(pkg)) => &spec[..1 + scope.len() + 1 + pkg.len()],
            _ => spec,
        }
    } else {
        spec.split('/').next().unwrap_or(spec)
    }
}

fn normalize_slash_path(raw: &str) -> String {
    let mut stack: Vec<&str> = Vec::new();
    for seg in raw.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                stack.pop();
            }
            s => stack.push(s),
        }
    }
    stack.join("/")
}

fn resolve_ts_specifier(
    caller_file: &str,
    spec: &str,
    all_files: &HashSet<&str>,
    src_roots: &[String],
) -> Option<String> {
    let candidates_base: Vec<String> = if spec.starts_with('.') {
        let dir = parent_dir(caller_file);
        let joined = if dir.is_empty() {
            spec.to_string()
        } else {
            format!("{dir}/{spec}")
        };
        vec![normalize_slash_path(&joined)]
    } else {
        let sub = spec
            .strip_prefix("@/")
            .or_else(|| spec.strip_prefix("~/"))?;
        // Match nearest enclosing `src/` root first, then any project `src/` root
        let mut bases = Vec::new();
        for root in src_roots {
            if caller_file.starts_with(root.as_str()) {
                bases.push(normalize_slash_path(&format!("{root}{sub}")));
            }
        }
        for root in src_roots {
            let b = normalize_slash_path(&format!("{root}{sub}"));
            if !bases.contains(&b) {
                bases.push(b);
            }
        }
        bases
    };

    for base in candidates_base {
        if all_files.contains(base.as_str()) {
            return Some(base);
        }
        let stem = base
            .strip_suffix(".mjs")
            .or_else(|| base.strip_suffix(".cjs"))
            .or_else(|| base.strip_suffix(".mts"))
            .or_else(|| base.strip_suffix(".cts"))
            .or_else(|| base.strip_suffix(".tsx"))
            .or_else(|| base.strip_suffix(".jsx"))
            .or_else(|| base.strip_suffix(".ts"))
            .or_else(|| base.strip_suffix(".js"))
            .unwrap_or(&base);
        for suffix in [
            ".ts",
            ".tsx",
            ".js",
            ".jsx",
            ".mts",
            ".mjs",
            ".cts",
            ".cjs",
            "/index.ts",
            "/index.tsx",
            "/index.js",
            "/index.jsx",
        ] {
            let cand = format!("{stem}{suffix}");
            if all_files.contains(cand.as_str()) {
                return Some(cand);
            }
        }
    }
    None
}

#[derive(Default)]
struct FileImportContext {
    has_imports: bool,
    has_internal_wildcard: bool,
    external_bindings: HashSet<String>,
    internal_bindings: HashSet<String>,
    /// Local binding name -> directly resolved file (if relative import resolved to a scanned file).
    symbol_target_files: HashMap<String, Vec<String>>,
    /// All directly resolved relative target files.
    direct_files: HashSet<String>,
    /// Workspace package names imported by this file (e.g. `@fluux/sdk`).
    workspace_pkgs: HashSet<String>,
}

struct ImportResolver<'a> {
    by_file: HashMap<&'a str, FileImportContext>,
    all_files: HashSet<&'a str>,
    src_roots: Vec<String>,
    /// Maps workspace package name -> directory prefix (e.g. `@fluux/sdk` -> `packages/fluux-sdk/`).
    pkg_dir_prefixes: HashMap<String, Vec<String>>,
    raw_imports: &'a BTreeMap<String, Vec<FileImport>>,
}

impl<'a> ImportResolver<'a> {
    fn build(index: &'a ProjectIndex) -> Self {
        let all_files: HashSet<&str> = index
            .scanned_file_paths
            .iter()
            .map(String::as_str)
            .chain(index.scopes.values().map(|s| s.span.file.as_str()))
            .collect();

        // Collect unique `.../src/` roots for `@/` alias resolution
        let mut src_roots_set: HashSet<String> = HashSet::new();
        for f in &all_files {
            if let Some(pos) = f.find("/src/") {
                src_roots_set.insert(f[..pos + 5].to_string());
            } else if f.starts_with("src/") {
                src_roots_set.insert("src/".to_string());
            }
        }
        let mut src_roots: Vec<String> = src_roots_set.into_iter().collect();
        src_roots.sort();

        // Collect top-level Python roots present in the repo so `import mypkg` isn't mistaken for external
        let mut py_roots: HashSet<&str> = HashSet::new();
        for f in &all_files {
            if f.ends_with(".py") {
                if let Some((top, _)) = f.split_once('/') {
                    py_roots.insert(top);
                } else if let Some(stem) = f.strip_suffix(".py") {
                    py_roots.insert(stem);
                }
            }
        }

        // Map workspace package names -> directory prefixes by scanning scanned `package.json` paths
        let mut pkg_dir_prefixes: HashMap<String, Vec<String>> = HashMap::new();
        for f in &all_files {
            if f == &"package.json" || f.ends_with("/package.json") {
                let abs = index.root.join(f);
                if let Ok(text) = fs::read_to_string(abs)
                    && let Ok(val) = serde_json::from_str::<serde_json::Value>(&text)
                    && let Some(name) = val.get("name").and_then(|v| v.as_str())
                {
                    let dir = parent_dir(f);
                    let prefix = if dir.is_empty() {
                        String::new()
                    } else {
                        format!("{dir}/")
                    };
                    pkg_dir_prefixes
                        .entry(name.to_string())
                        .or_default()
                        .push(prefix);
                }
            }
        }

        let local_pkgs = &index.external_deps.local_packages;
        let go_namespaces: HashSet<&str> =
            index.file_namespaces.values().map(String::as_str).collect();
        let mut by_file: HashMap<&'a str, FileImportContext> = HashMap::new();

        for (file, imports) in &index.file_imports {
            let mut ctx = FileImportContext {
                has_imports: !imports.is_empty(),
                ..FileImportContext::default()
            };
            let is_ts = is_js_ts_file(file);
            let is_rs = file.ends_with(".rs");
            let is_py = file.ends_with(".py");
            let is_go = file.ends_with(".go");

            for imp in imports {
                let is_internal = if imp.is_relative {
                    true
                } else if is_ts {
                    let pkg = ts_package_name(&imp.source);
                    local_pkgs.contains(pkg)
                } else if is_rs {
                    local_pkgs.contains(imp.source.as_str())
                } else if is_py {
                    let top = imp.source.split('.').next().unwrap_or("");
                    py_roots.contains(top) || local_pkgs.contains(top)
                } else if is_go {
                    let first_seg = imp.source.split('/').next().unwrap_or("");
                    let is_stdlib = !first_seg.contains('.');
                    if is_stdlib {
                        false
                    } else {
                        local_pkgs
                            .iter()
                            .any(|m| imp.source == *m || imp.source.starts_with(&format!("{m}/")))
                            || imp
                                .symbols
                                .iter()
                                .any(|s| go_namespaces.contains(s.as_str()))
                    }
                } else {
                    false
                };

                if is_internal {
                    if imp.is_wildcard {
                        ctx.has_internal_wildcard = true;
                    }
                    let resolved = if is_ts && imp.is_relative {
                        resolve_ts_specifier(file, &imp.source, &all_files, &src_roots)
                    } else {
                        None
                    };
                    if let Some(ref rf) = resolved {
                        ctx.direct_files.insert(rf.clone());
                    } else if is_ts && !imp.is_relative {
                        ctx.workspace_pkgs
                            .insert(ts_package_name(&imp.source).to_string());
                    }
                    for sym in &imp.symbols {
                        ctx.internal_bindings.insert(sym.clone());
                        if let Some(ref rf) = resolved {
                            ctx.symbol_target_files
                                .entry(sym.clone())
                                .or_default()
                                .push(rf.clone());
                        }
                    }
                } else {
                    for sym in &imp.symbols {
                        ctx.external_bindings.insert(sym.clone());
                    }
                }
            }

            // If a symbol is imported from both internal and external (rare), internal wins.
            for sym in &ctx.internal_bindings {
                ctx.external_bindings.remove(sym);
            }
            by_file.insert(file.as_str(), ctx);
        }

        Self {
            by_file,
            all_files,
            src_roots,
            pkg_dir_prefixes,
            raw_imports: &index.file_imports,
        }
    }

    fn is_external_binding(&self, file: &str, name: &str) -> bool {
        self.by_file
            .get(file)
            .is_some_and(|ctx| ctx.external_bindings.contains(name))
    }

    fn expand_barrel_closure(&self, start_files: &[String]) -> HashSet<String> {
        let mut visited: HashSet<String> = start_files.iter().cloned().collect();
        let mut frontier: Vec<String> = start_files.to_vec();
        for _ in 0..3 {
            let mut next = Vec::new();
            for f in &frontier {
                if let Some(imps) = self.raw_imports.get(f.as_str()) {
                    for imp in imps {
                        if imp.is_relative
                            && let Some(resolved) = resolve_ts_specifier(
                                f,
                                &imp.source,
                                &self.all_files,
                                &self.src_roots,
                            )
                            && visited.insert(resolved.clone())
                        {
                            next.push(resolved);
                        }
                    }
                }
            }
            if next.is_empty() {
                break;
            }
            frontier = next;
        }
        visited
    }

    fn target_file_reachable(&self, caller_file: &str, target_file: &str) -> bool {
        let Some(ctx) = self.by_file.get(caller_file) else {
            return false;
        };
        if ctx.direct_files.contains(target_file) {
            return true;
        }
        for pkg in &ctx.workspace_pkgs {
            if let Some(prefixes) = self.pkg_dir_prefixes.get(pkg)
                && prefixes
                    .iter()
                    .any(|p| p.is_empty() || target_file.starts_with(p.as_str()))
            {
                return true;
            }
        }
        if !ctx.direct_files.is_empty() {
            let seeds: Vec<String> = ctx.direct_files.iter().cloned().collect();
            let closure = self.expand_barrel_closure(&seeds);
            if closure.contains(target_file) {
                return true;
            }
        }
        false
    }
}

fn check_ast_calls(
    index: &ProjectIndex,
    cfg: &MelaConfig,
    strict: bool,
    ignored_spans_by_file: &HashMap<&str, Vec<(usize, usize)>>,
    diags: &mut Vec<Diagnostic>,
) {
    let import_resolver = ImportResolver::build(index);
    let ref_pairs: HashSet<(&str, &str)> = index
        .references
        .iter()
        .filter_map(|r| Some((r.source_scope.as_deref()?, r.target.as_str())))
        .collect();
    let mut grouped: HashMap<&str, Vec<&AstSymbol>> = HashMap::new();
    for sym in &index.symbols {
        grouped.entry(sym.file.as_str()).or_default().push(sym);
    }
    let symbols_by_file: HashMap<&str, FileSymbols<'_>> = grouped
        .into_iter()
        .map(|(f, syms)| (f, FileSymbols::new(syms)))
        .collect();
    let empty = FileSymbols::default();
    let file_syms = |f: &str| symbols_by_file.get(f).unwrap_or(&empty);

    let mut scopes_by_file: HashMap<&str, Vec<&Scope>> = HashMap::new();
    let mut symbol_to_candidates: HashMap<_, Vec<CandidateEntry<'_>>> = HashMap::new();
    for scope in index.scopes.values() {
        scopes_by_file
            .entry(scope.span.file.as_str())
            .or_default()
            .push(scope);
        if let Some(sym) = &scope.symbol_name
            && matches!(scope.kind.as_str(), "fn" | "method" | "unit" | "class")
        {
            let info = CandidateInfo::build(
                scope,
                file_syms(&scope.span.file),
                index.file_namespaces.get(&scope.span.file),
            );
            symbol_to_candidates
                .entry((call_language(&scope.span.file), sym.as_str()))
                .or_default()
                .push(CandidateEntry { scope, info });
        }
    }

    // Index callable symbols governed directly by `WholeFile` Scopes when no narrower Scope claims them
    for (file, f_scopes) in &scopes_by_file {
        if !f_scopes
            .iter()
            .any(|s| s.symbol_name.is_none() && s.boundary_style == BoundaryStyle::WholeFile)
        {
            continue;
        }
        let syms = file_syms(file);
        let language = call_language(file);
        let ns = index.file_namespaces.get(*file);
        let ig_spans = ignored_spans_by_file.get(*file);
        for (sym, &is_method) in syms.symbols.iter().zip(&syms.is_method) {
            // Never index nested local closures/helpers inside another function body, and outside
            // Go (where same-package unexported symbols are callable across files) only index
            // public/exported symbols inside WholeFile scopes as cross-file call targets.
            if syms.is_local_nested(sym) || (!sym.is_public && !file.ends_with(".go")) {
                continue;
            }
            if ig_spans.is_some_and(|spans| {
                spans
                    .iter()
                    .any(|(s, e)| *s <= sym.start_line && sym.end_line <= *e)
            }) {
                continue;
            }
            let Some(enc) = f_scopes
                .iter()
                .copied()
                .filter(|s| s.span.start_line <= sym.start_line && sym.end_line <= s.span.end_line)
                .min_by_key(|s| s.span.end_line.saturating_sub(s.span.start_line))
            else {
                continue;
            };
            if enc.symbol_name.is_none()
                && enc.boundary_style == BoundaryStyle::WholeFile
                && let Some(info) =
                    CandidateInfo::build_for_whole_file_symbol(enc, sym, is_method, syms, ns)
            {
                symbol_to_candidates
                    .entry((language, sym.name.as_str()))
                    .or_default()
                    .push(CandidateEntry { scope: enc, info });
            }
        }
    }

    for call in &index.calls {
        let Some(caller_id) = &call.enclosing_scope else {
            continue;
        };
        let Some(caller_scope) = index.scopes.get(caller_id) else {
            continue;
        };

        // Suppress calls inside `@scope.ignore` symbol spans unless governed by a narrower `@scope`
        if let Some(spans) = ignored_spans_by_file.get(call.file.as_str())
            && spans.iter().any(|(ig_start, ig_end)| {
                *ig_start <= call.line
                    && call.line <= *ig_end
                    && !(caller_scope.boundary_style != BoundaryStyle::WholeFile
                        && caller_scope.span.start_line >= *ig_start
                        && caller_scope.span.end_line <= *ig_end)
            })
        {
            continue;
        }

        // Check ignore lists (`::`-qualified calls like `Type::new()` are not silenced by bare `"new"`)
        let bare_short = call
            .short_name
            .strip_prefix('#')
            .unwrap_or(&call.short_name);
        let is_assoc_path = call.callee_text.contains("::");
        if cfg.validation.ignore_calls.iter().any(|ig| {
            ig == &call.callee_text
                || (!is_assoc_path && (ig == &call.short_name || ig == bare_short))
        }) {
            continue;
        }
        if caller_scope
            .ignored_calls
            .iter()
            .any(|ig| ig == &call.short_name || ig == bare_short || ig == &call.callee_text)
        {
            continue;
        }

        let language = call_language(&call.file);
        let candidates = |name| symbol_to_candidates.get(&(language, name));
        let Some(candidates) = candidates(&call.short_name).or_else(|| candidates(bare_short))
        else {
            continue;
        };

        let mut receiver_unmatched = false;
        let go_owner = call
            .qualifier
            .as_deref()
            .filter(|_| call.file.ends_with(".go"))
            .and_then(|q| {
                let m = file_syms(&call.file).innermost_method(call.line)?;
                (m.receiver.as_deref() == Some(q)).then_some(m.owner.as_deref()?)
            });
        let qualifier = if go_owner.is_some() {
            Qualifier::SelfLike
        } else {
            classify_qualifier(call)
        };
        let narrowed: Vec<&Scope> = match qualifier {
            Qualifier::SelfLike if go_owner.is_some() => candidates
                .iter()
                .filter(|c| {
                    parent_dir(&c.scope.span.file) == parent_dir(&call.file)
                        && c.info.is_method
                        && c.info.owner.as_deref() == go_owner
                })
                .map(|c| c.scope)
                .collect(),
            Qualifier::SelfLike => {
                let syms = file_syms(&call.file);
                let same_file: Vec<&CandidateEntry<'_>> = candidates
                    .iter()
                    .filter(|c| c.scope.span.file == call.file && c.info.is_method)
                    .collect();
                if let Some(c) = syms.innermost_container(call.line) {
                    if call.qualifier.as_deref() != Some("super()") {
                        let has_unscoped_override = syms.symbols.iter().any(|sym| {
                            c.start_line < sym.start_line
                                && sym.end_line <= c.end_line
                                && (sym.name == call.short_name
                                    || sym.name.strip_prefix('#') == Some(bare_short))
                                && !same_file.iter().any(|cand| {
                                    cand.scope.boundary_style != BoundaryStyle::WholeFile
                                        && cand.scope.span.start_line <= sym.start_line
                                        && sym.end_line <= cand.scope.span.end_line
                                })
                        });
                        if has_unscoped_override
                            && !same_file.iter().any(|cand| {
                                cand.info.container_base.as_deref() == Some(type_base_name(&c.name))
                            })
                        {
                            continue;
                        }
                    }
                    let owners = syms.owner_chain(c);
                    let class_prefix = (caller_scope.boundary_style != BoundaryStyle::WholeFile)
                        .then(|| {
                            caller_scope
                                .parent
                                .as_deref()
                                .or_else(|| caller_id.rsplit_once('.').map(|(p, _)| p))
                                .unwrap_or(caller_id.as_str())
                        });
                    same_file
                        .into_iter()
                        .filter(|cand| {
                            let in_owner = cand
                                .info
                                .container_base
                                .as_ref()
                                .is_some_and(|cb| owners.contains(cb));
                            let by_prefix = cand.info.container_base.is_none()
                                && c.start_line <= cand.scope.span.start_line
                                && cand.scope.span.end_line <= c.end_line
                                && class_prefix.is_some_and(|cp| {
                                    cand.scope.id == cp
                                        || cand.scope.id.starts_with(&format!("{cp}."))
                                        || cand.scope.parent.as_deref() == Some(cp)
                                });
                            in_owner || by_prefix
                        })
                        .map(|cand| cand.scope)
                        .collect()
                } else {
                    Vec::new()
                }
            }
            Qualifier::Named(qual) => {
                let stripped_qual = strip_call_and_index_args(qual);
                let root_seg = stripped_qual
                    .split([':', '.'])
                    .find(|seg| !seg.is_empty())
                    .unwrap_or(&stripped_qual);
                if is_builtin_global_receiver(&call.file, root_seg)
                    || import_resolver.is_external_binding(&call.file, root_seg)
                {
                    continue;
                }
                let last_seg = stripped_qual
                    .rsplit([':', '.'])
                    .find(|seg| !seg.is_empty())
                    .unwrap_or(&stripped_qual);
                let is_rs_dot_call = call.file.ends_with(".rs") && !call.callee_text.contains("::");
                let eligible: Vec<&CandidateEntry<'_>> = candidates
                    .iter()
                    .filter(|c| {
                        !(is_rs_dot_call && c.scope.span.file.ends_with(".rs") && !c.info.is_method)
                    })
                    .collect();
                let mut matched: Vec<&Scope> = eligible
                    .iter()
                    .filter(|c| c.info.addressed_by(last_seg))
                    .map(|c| c.scope)
                    .collect();
                if matched.len() > 1 && is_js_ts_file(&call.file) {
                    let imported_only: Vec<&Scope> = matched
                        .iter()
                        .copied()
                        .filter(|s| {
                            s.span.file == call.file
                                || import_resolver.target_file_reachable(&call.file, &s.span.file)
                        })
                        .collect();
                    if !imported_only.is_empty() {
                        matched = imported_only;
                    }
                }
                if matched.is_empty() && call.file.ends_with(".go") {
                    let norm_seg = norm_ident(last_seg);
                    if !norm_seg.is_empty() {
                        let by_recv: Vec<&CandidateEntry<'_>> = eligible
                            .iter()
                            .copied()
                            .filter(|c| {
                                c.info.is_method
                                    && parent_dir(&c.scope.span.file) == parent_dir(&call.file)
                                    && c.info
                                        .receiver
                                        .as_deref()
                                        .is_some_and(|r| norm_ident(r) == norm_seg)
                            })
                            .collect();
                        let owners: HashSet<&str> = by_recv
                            .iter()
                            .filter_map(|c| c.info.owner.as_deref())
                            .collect();
                        if owners.len() == 1 {
                            matched = by_recv.into_iter().map(|c| c.scope).collect();
                        }
                    }
                }
                if matched.is_empty() {
                    receiver_unmatched = true;
                    eligible.into_iter().map(|c| c.scope).collect()
                } else {
                    matched
                }
            }
            Qualifier::None { from_module_path } => {
                if !from_module_path
                    && (is_builtin_global_receiver(&call.file, &call.short_name)
                        || import_resolver.is_external_binding(&call.file, &call.short_name))
                {
                    continue;
                }
                let syms = file_syms(&call.file);
                let is_go = call.file.ends_with(".go");
                let reachable: Vec<&CandidateEntry<'_>> = candidates
                    .iter()
                    .filter(|c| !c.info.is_method)
                    .filter(|c| !is_go || parent_dir(&c.scope.span.file) == parent_dir(&call.file))
                    .collect();
                let shadowed = !from_module_path
                    && syms.free_defs(&call.short_name).any(|sym| {
                        !reachable.iter().any(|c| {
                            c.scope.span.file == call.file
                                && c.scope.span.start_line <= sym.start_line
                                && sym.end_line <= c.scope.span.end_line
                        })
                    });
                if shadowed {
                    continue;
                }
                let same_file: Vec<&Scope> = reachable
                    .iter()
                    .filter(|c| c.scope.span.file == call.file)
                    .map(|c| c.scope)
                    .collect();
                if !from_module_path && !same_file.is_empty() {
                    same_file
                } else if !from_module_path
                    && is_js_ts_file(&call.file)
                    && let Some(imp_ctx) = import_resolver.by_file.get(call.file.as_str())
                    && imp_ctx.has_imports
                {
                    // In a JS/TS ES module with imports, a bare cross-file call must be imported
                    // (either by name or via wildcard/dynamic import); otherwise it is a local
                    // parameter/variable/closure or runtime global.
                    if let Some(target_files) = imp_ctx.symbol_target_files.get(&call.short_name) {
                        let closure = import_resolver.expand_barrel_closure(target_files);
                        let narrowed_by_import: Vec<&Scope> = reachable
                            .iter()
                            .filter(|c| closure.contains(&c.scope.span.file))
                            .map(|c| c.scope)
                            .collect();
                        if !narrowed_by_import.is_empty() {
                            narrowed_by_import
                        } else {
                            Vec::new()
                        }
                    } else if imp_ctx.internal_bindings.contains(&call.short_name)
                        || imp_ctx.has_internal_wildcard
                    {
                        let imported_only: Vec<&Scope> = reachable
                            .iter()
                            .filter(|c| {
                                import_resolver
                                    .target_file_reachable(&call.file, &c.scope.span.file)
                            })
                            .map(|c| c.scope)
                            .collect();
                        if !imported_only.is_empty() {
                            imported_only
                        } else {
                            reachable.into_iter().map(|c| c.scope).collect()
                        }
                    } else {
                        Vec::new()
                    }
                } else {
                    reachable.into_iter().map(|c| c.scope).collect()
                }
            }
        };

        // Exclude direct recursive self-call and deduplicate multiple symbols in the same Scope
        let mut seen_scope_ids = HashSet::new();
        let non_self: Vec<&Scope> = narrowed
            .into_iter()
            .filter(|s| &s.id != caller_id && seen_scope_ids.insert(s.id.as_str()))
            .collect();

        if non_self.is_empty() {
            continue;
        }

        if non_self.len() == 1 && !receiver_unmatched {
            let target = non_self[0];
            if cfg
                .validation
                .ignore_calls
                .iter()
                .any(|ig| ig == &target.id)
                || caller_scope.ignored_calls.iter().any(|ig| ig == &target.id)
            {
                continue;
            }
            let has_ref = ref_pairs.contains(&(caller_id.as_str(), target.id.as_str()));
            if !has_ref {
                let sev = match cfg.validation.unreferenced_call_severity {
                    RuleSeverity::Error => Severity::Error,
                    RuleSeverity::Warning => Severity::Warning,
                    RuleSeverity::Off => continue,
                };
                diags.push(Diagnostic {
                    severity: sev,
                    code: DiagnosticCode::UnreferencedCall,
                    message: format!(
                        "call to `{}` inside `{}` has no `@ref` to scope `{}`",
                        call.callee_text, caller_id, target.id
                    ),
                    file: Some(call.file.clone()),
                    line: Some(call.line),
                    scope_id: Some(caller_id.clone()),
                    hint: Some(format!(
                        "Add `@ref default {} {}` (or `@ref.ignore {} : <reason>` if intentional)",
                        target.id, target.computed_hash, target.id
                    )),
                });
            }
        } else if (!receiver_unmatched && strict) || cfg.validation.report_unresolved_calls {
            let already_disambiguated = non_self.iter().any(|cand| {
                ref_pairs.contains(&(caller_id.as_str(), cand.id.as_str()))
                    || caller_scope.ignored_calls.iter().any(|ig| ig == &cand.id)
                    || cfg.validation.ignore_calls.iter().any(|ig| ig == &cand.id)
            });
            if !already_disambiguated {
                let cand_ids = non_self
                    .iter()
                    .map(|s| s.id.as_str())
                    .collect::<Vec<_>>()
                    .join(", ");
                let message = if receiver_unmatched {
                    format!(
                        "call `{}` in `{}` has an unresolved receiver and could match Scopes: [{cand_ids}]",
                        call.callee_text, caller_id
                    )
                } else {
                    format!(
                        "ambiguous call `{}` in `{}` could match multiple Scopes: [{cand_ids}]",
                        call.callee_text, caller_id
                    )
                };
                diags.push(Diagnostic {
                    severity: Severity::Info,
                    code: DiagnosticCode::UnresolvedCall,
                    message,
                    file: Some(call.file.clone()),
                    line: Some(call.line),
                    scope_id: Some(caller_id.clone()),
                    hint: Some(
                        "Add an explicit `@ref <target_scope> <hash>` or `@ref.ignore` if untracked"
                            .to_string(),
                    ),
                });
            }
        }
    }
}

fn is_placeholder_hash(s: &str) -> bool {
    let t = s.trim();
    let hex_part = t.strip_prefix("sha256:").unwrap_or(t);
    if hex_part.is_empty()
        || hex_part.contains('<')
        || hex_part.contains('>')
        || matches!(
            hex_part.to_ascii_lowercase().as_str(),
            "pending" | "todo" | "tbd" | "placeholder" | "none" | "xxx" | "xxxx"
        )
    {
        return true;
    }
    hex_part.len() >= 4 && hex_part.chars().all(|c| c == '0')
}
