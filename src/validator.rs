// @scope.file core.validator
// @hash sha256:7619e4d39fcacf42
// @implements spec.architecture sha256:3a03da38dcefa943
// @implements spec.hash_protocol sha256:db6f4877099b9c2b
// @ref default core.config sha256:878dc45e40321814
// @ref default core.index sha256:e70ad746aa3fe75e
// @ref default core.model sha256:d87ebfec75cd5120
// Validates spec compatibility, Scope/Reference hashes, AST calls, and stale `@ref` snippets.

use std::collections::{BTreeMap, HashMap};
use std::fs;

use serde::{Deserialize, Serialize};

use crate::config::{
    CONFIG_FILE, MELA_DIR, MelaConfig, RequireFnScope, RuleSeverity, is_supported_0_1_spec,
};
use crate::index::ProjectIndex;
use crate::model::{BoundaryStyle, Diagnostic, DiagnosticCode, Scope, Severity, hashes_match};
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
            file: Some(config_rel),
            line: Some(1),
            scope_id: None,
            hint: Some(format!(
                "Upgrade `mela` or set `data_spec = \"{DATA_SPEC_VERSION}\"` in `.mela/config.toml`"
            )),
        });
    }

    // 1. Check required function scopes (`require_fn_scope = "public" | "all"`)
    if cfg.scope.require_fn_scope != RequireFnScope::None {
        for sym in &index.symbols {
            if !matches!(sym.kind.as_str(), "fn" | "method") {
                continue;
            }
            if cfg.scope.require_fn_scope == RequireFnScope::Public && !sym.is_public {
                continue;
            }
            let explicitly_ignored = index.ignored_symbol_lines.iter().any(|(f, line)| {
                f == &sym.file
                    && *line < sym.start_line
                    && sym.attr_start_line.min(sym.start_line) <= *line + 3
            });
            if explicitly_ignored {
                continue;
            }
            let covered = index.scopes.values().any(|s| {
                s.span.file == sym.file
                    && s.boundary_style != BoundaryStyle::WholeFile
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
                    hint: Some("Keep Intent concise and focused on non-obvious design decisions".to_string()),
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
                Some(target_scope) => match &imp.declared_hash {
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
                    Some(decl_hash) if !hashes_match(decl_hash, &target_scope.computed_hash) => {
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
                },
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
                hint: Some("Provide an explicit call Intent explaining why this dependency is needed".to_string()),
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
                                            "external package `{}@{ver}` not found in local project manifests",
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
        check_ast_calls(index, cfg, strict, &mut diags);
    }

    // Sort deterministically by severity, file, line
    diags.sort_by(|a, b| {
        a.severity
            .cmp(&b.severity)
            .then_with(|| a.file.cmp(&b.file))
            .then_with(|| a.line.cmp(&b.line))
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

    CheckReport {
        root: index.root.display().to_string(),
        valid: error_count == 0,
        error_count,
        warning_count,
        info_count,
        scope_count: index.scopes.len(),
        reference_count: index.references.len(),
        scanned_files: index.scanned_files,
        diagnostics: diags,
        snippets,
    }
}

fn check_ast_calls(
    index: &ProjectIndex,
    cfg: &MelaConfig,
    strict: bool,
    diags: &mut Vec<Diagnostic>,
) {
    // Map function/symbol short_name -> candidate project Scopes
    let mut symbol_to_scopes: HashMap<String, Vec<&Scope>> = HashMap::new();
    for scope in index.scopes.values() {
        if let Some(sym) = &scope.symbol_name
            && matches!(scope.kind.as_str(), "fn" | "method" | "unit")
        {
            symbol_to_scopes.entry(sym.clone()).or_default().push(scope);
        }
    }

    for call in &index.calls {
        let Some(caller_id) = &call.enclosing_scope else {
            continue;
        };
        let Some(caller_scope) = index.scopes.get(caller_id) else {
            continue;
        };

        // Check ignore lists
        if cfg
            .validation
            .ignore_calls
            .iter()
            .any(|ig| ig == &call.short_name || ig == &call.callee_text)
        {
            continue;
        }
        if caller_scope
            .ignored_calls
            .iter()
            .any(|ig| ig == &call.short_name || ig == &call.callee_text)
        {
            continue;
        }

        let Some(candidates) = symbol_to_scopes.get(&call.short_name) else {
            continue;
        };

        // Narrow candidates using qualifier if available (e.g. `auth.verify_token` or `auth::verify_token`)
        let mut receiver_unmatched = false;
        let narrowed: Vec<&Scope> = if let Some(qual) = &call.qualifier {
            if qual == "self" || qual == "this" || qual == "cls" {
                let same_file: Vec<&Scope> = candidates
                    .iter()
                    .copied()
                    .filter(|s| s.span.file == call.file)
                    .collect();
                // Narrow further to methods of the same enclosing AST class/impl/struct or dot-namespace prefix
                let enclosing_container = index
                    .symbols
                    .iter()
                    .filter(|sym| {
                        sym.file == call.file
                            && matches!(
                                sym.kind.as_str(),
                                "class" | "impl" | "struct" | "trait" | "interface"
                            )
                            && sym.start_line <= call.line
                            && call.line <= sym.end_line
                    })
                    .min_by_key(|sym| sym.end_line.saturating_sub(sym.start_line));
                let class_prefix = caller_scope
                    .parent
                    .as_deref()
                    .or_else(|| caller_id.rsplit_once('.').map(|(p, _)| p))
                    .unwrap_or(caller_id.as_str());
                let same_owner: Vec<&Scope> = same_file
                    .iter()
                    .copied()
                    .filter(|s| {
                        let in_same_ast_container = enclosing_container.is_some_and(|c| {
                            s.span.start_line >= c.attr_start_line.min(c.start_line)
                                && s.span.end_line <= c.end_line
                        });
                        in_same_ast_container
                            || s.id == class_prefix
                            || s.id.starts_with(&format!("{class_prefix}."))
                            || s.parent.as_deref() == Some(class_prefix)
                    })
                    .collect();
                if same_owner.is_empty() {
                    same_file
                } else {
                    same_owner
                }
            } else {
                let last_seg = qual
                    .rsplit([':', '.'])
                    .find(|seg| !seg.is_empty())
                    .unwrap_or(qual)
                    .to_ascii_lowercase();
                let matched: Vec<&Scope> = candidates
                    .iter()
                    .copied()
                    .filter(|s| {
                        s.id.to_ascii_lowercase().contains(&last_seg)
                            || s.span.file.to_ascii_lowercase().contains(&last_seg)
                    })
                    .collect();
                if matched.is_empty() {
                    // Per §6.2 & §11: do NOT falsely assume an arbitrary receiver variable
                    // (e.g. `dict.get()`, `buf.write()`) calls an unrelated module's Scope.
                    receiver_unmatched = true;
                    candidates.clone()
                } else {
                    matched
                }
            }
        } else {
            candidates.clone()
        };

        // Exclude direct recursive self-call
        let non_self: Vec<&Scope> = narrowed
            .into_iter()
            .filter(|s| &s.id != caller_id)
            .collect();

        if non_self.is_empty() {
            continue;
        }

        if non_self.len() == 1 && !receiver_unmatched {
            let target = non_self[0];
            let has_ref = index.references.iter().any(|r| {
                r.source_scope.as_deref() == Some(caller_id.as_str()) && r.target == target.id
            });
            if !has_ref {
                let sev = match cfg.validation.unreferenced_call_severity {
                    RuleSeverity::Error => Severity::Error,
                    RuleSeverity::Warning => {
                        if strict {
                            Severity::Error
                        } else {
                            Severity::Warning
                        }
                    }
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
                        "Add `@ref default {} {}` (or full `@ref` with call Intent)",
                        target.id, target.computed_hash
                    )),
                });
            }
        } else if (!receiver_unmatched && strict) || cfg.validation.report_unresolved_calls {
            // Check if any candidate is already referenced by this caller Scope (header or inline)
            let already_disambiguated = index.references.iter().any(|r| {
                r.source_scope.as_deref() == Some(caller_id.as_str())
                    && non_self.iter().any(|cand| cand.id == r.target)
            });
            if !already_disambiguated {
                let cand_ids = non_self
                    .iter()
                    .map(|s| s.id.as_str())
                    .collect::<Vec<_>>()
                    .join(", ");
                diags.push(Diagnostic {
                    severity: Severity::Info,
                    code: DiagnosticCode::UnresolvedCall,
                    message: format!(
                        "ambiguous call `{}` in `{}` could match multiple Scopes: [{cand_ids}]",
                        call.callee_text, caller_id
                    ),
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
    if t.is_empty()
        || t.contains('<')
        || t.contains('>')
        || t.eq_ignore_ascii_case("pending")
        || t.eq_ignore_ascii_case("todo")
    {
        return true;
    }
    let hex_part = t.strip_prefix("sha256:").unwrap_or(t);
    hex_part.len() >= 4 && hex_part.chars().all(|c| c == '0')
}
