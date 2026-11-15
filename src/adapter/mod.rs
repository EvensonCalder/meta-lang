// @scope.file adapter.dispatch
// @hash sha256:2d0dc158899d9c8c
// @implements spec.architecture sha256:3a03da38dcefa943
// @ref default adapter.treesitter sha256:fefb8b28101218b5
// @ref default adapter.zero sha256:8153025ab964885c
// @ref default core.config sha256:a16cd841c0aa6f06
// @ref default core.model sha256:16705db21c844f26
// Dispatches file analysis between Tree-sitter language adapters and `zero` mode.

pub mod treesitter;
pub mod zero;

use std::path::Path;

use crate::config::{AdapterMode, MelaConfig};
use crate::model::{
    AstSymbol, BoundaryStyle, DetectedCall, Diagnostic, DiagnosticCode, Scope, Severity,
};
use crate::scanner::{CommentSyntax, split_lines_with_offsets};

#[derive(Debug, Default)]
pub struct AdapterAnalysis {
    pub adapter_name: &'static str,
    pub symbols: Vec<AstSymbol>,
    pub calls: Vec<DetectedCall>,
    pub diagnostics: Vec<Diagnostic>,
    /// Declared package/namespace of the file (Go `package` clause).
    pub namespace: Option<String>,
}

pub fn compute_literal_ranges(
    rel_path: &str,
    source: &str,
    cfg: &MelaConfig,
) -> Vec<(usize, usize)> {
    let ext = Path::new(rel_path)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    if matches!(ext.as_str(), "md" | "markdown" | "mdx") {
        return zero::extract_markdown_fence_ranges(source);
    }

    let lang_key = match ext.as_str() {
        "rs" => Some("rust"),
        "py" | "pyi" | "pyw" => Some("python"),
        "go" => Some("go"),
        "ts" | "mts" | "cts" => Some("typescript"),
        "tsx" => Some("tsx"),
        "js" | "mjs" | "cjs" | "jsx" => Some("javascript"),
        _ => None,
    };

    let use_treesitter = cfg.language.mode == AdapterMode::Auto
        && lang_key
            .map(|k| {
                let normalized = if k == "tsx" { "typescript" } else { k };
                cfg.language.adapters.is_empty()
                    || cfg
                        .language
                        .adapters
                        .iter()
                        .any(|a| a.eq_ignore_ascii_case(normalized))
            })
            .unwrap_or(false);

    if use_treesitter && let Some(lk) = lang_key {
        treesitter::extract_string_literal_ranges(source, lk)
    } else {
        zero::extract_zero_multiline_string_ranges_for_path(rel_path, source)
    }
}

pub fn analyze_and_bind_file(
    rel_path: &str,
    source: &str,
    scopes: &mut [Scope],
    cfg: &MelaConfig,
) -> AdapterAnalysis {
    let ext = Path::new(rel_path)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    let lang_key = match ext.as_str() {
        "rs" => Some("rust"),
        "py" | "pyi" | "pyw" => Some("python"),
        "go" => Some("go"),
        "ts" | "mts" | "cts" => Some("typescript"),
        "tsx" => Some("tsx"),
        "js" | "mjs" | "cjs" | "jsx" => Some("javascript"),
        "md" | "markdown" | "mdx" => Some("markdown"),
        _ => None,
    };

    let use_treesitter = cfg.language.mode == AdapterMode::Auto
        && lang_key
            .map(|k| {
                let normalized = if k == "tsx" { "typescript" } else { k };
                cfg.language.adapters.is_empty()
                    || cfg
                        .language
                        .adapters
                        .iter()
                        .any(|a| a.eq_ignore_ascii_case(normalized))
            })
            .unwrap_or(false);

    let mut analysis = if use_treesitter {
        match lang_key {
            Some("rust" | "python" | "go" | "typescript" | "tsx" | "javascript") => {
                treesitter::analyze(rel_path, source, lang_key.unwrap())
            }
            _ => zero::analyze(rel_path, source),
        }
    } else {
        zero::analyze(rel_path, source)
    };

    bind_scopes_to_symbols(
        rel_path,
        source,
        scopes,
        &analysis.symbols,
        &mut analysis.diagnostics,
        cfg,
    );
    analysis
}

fn bind_scopes_to_symbols(
    rel_path: &str,
    source: &str,
    scopes: &mut [Scope],
    symbols: &[AstSymbol],
    diagnostics: &mut Vec<Diagnostic>,
    cfg: &MelaConfig,
) {
    let lines = split_lines_with_offsets(source);
    let syntax = CommentSyntax::for_path(rel_path);
    let scope_starts: Vec<usize> = scopes.iter().map(|s| s.span.start_line).collect();

    for scope in scopes.iter_mut() {
        match scope.boundary_style {
            BoundaryStyle::HeaderAttached => {
                if !cfg.annotation.allow_header_scope {
                    diagnostics.push(Diagnostic {
                        severity: Severity::Error,
                        code: DiagnosticCode::HeaderScopeUnbound,
                        message: format!(
                            "header-attached `@scope {}` is disabled by config (`allow_header_scope = false`)",
                            scope.id
                        ),
                        file: Some(rel_path.to_string()),
                        line: Some(scope.span.start_line),
                        scope_id: Some(scope.id.clone()),
                        hint: Some("Use `@scope.begin ... @scope.end` instead".to_string()),
                    });
                }

                // Match earliest AST symbol following the header comment where any gap lines
                // contain only comments, attributes/decorators, or whitespace (and no other `@scope`).
                let candidate = symbols
                    .iter()
                    .filter(|sym| {
                        sym.start_line > scope.header_start_line
                            && sym.end_line >= scope.header_end_line
                            && gap_has_no_other_scope_or_code(
                                &lines,
                                syntax,
                                &scope_starts,
                                scope.header_end_line,
                                sym.attr_start_line.min(sym.start_line),
                                sym.start_line,
                            )
                    })
                    .min_by_key(|sym| (sym.start_line, std::cmp::Reverse(sym.end_line)));

                if let Some(sym) = candidate {
                    scope.span.end_line = sym.end_line;
                    scope.span.end_byte = sym.end_byte;
                    scope.symbol_name = Some(sym.name.clone());
                    if scope.kind == "unit" {
                        scope.kind = sym.kind.clone();
                    }
                } else if let Some((end_line, end_byte)) =
                    zero::fallback_block_end_for_path(rel_path, source, scope.header_end_line)
                {
                    scope.span.end_line = end_line;
                    scope.span.end_byte = end_byte;
                } else {
                    diagnostics.push(Diagnostic {
                        severity: Severity::Error,
                        code: DiagnosticCode::HeaderScopeUnbound,
                        message: format!(
                            "could not bind header `@scope {}` to a following declaration",
                            scope.id
                        ),
                        file: Some(rel_path.to_string()),
                        line: Some(scope.span.start_line),
                        scope_id: Some(scope.id.clone()),
                        hint: Some(
                            "Place `@scope` immediately above a function/type, or use `@scope.begin ... @scope.end`"
                                .to_string(),
                        ),
                    });
                }
            }
            BoundaryStyle::ExplicitBlock => {
                // Associate symbol name if a declaration sits inside this explicit scope
                let id_tail = scope.id.rsplit('.').next().unwrap_or(&scope.id);
                let matching = symbols
                    .iter()
                    .filter(|sym| {
                        sym.start_line > scope.header_end_line
                            && sym.end_line <= scope.span.end_line
                    })
                    .find(|sym| sym.name == id_tail || sym.name.strip_prefix('#') == Some(id_tail))
                    .or_else(|| {
                        let mut inner = symbols.iter().filter(|sym| {
                            sym.start_line > scope.header_end_line
                                && sym.end_line <= scope.span.end_line
                        });
                        let first = inner.next()?;
                        if inner.next().is_none() {
                            Some(first)
                        } else {
                            None
                        }
                    });

                if let Some(sym) = matching {
                    scope.symbol_name = Some(sym.name.clone());
                    if scope.kind == "unit" {
                        scope.kind = sym.kind.clone();
                    }
                }
            }
            BoundaryStyle::WholeFile => {}
        }
    }
}

pub fn bind_ignored_lines_to_symbols(
    rel_path: &str,
    source: &str,
    scopes: &[Scope],
    symbols: &[AstSymbol],
    ignored_lines: &[usize],
) -> Vec<(usize, usize)> {
    if ignored_lines.is_empty() || symbols.is_empty() {
        return Vec::new();
    }
    let lines = split_lines_with_offsets(source);
    let syntax = CommentSyntax::for_path(rel_path);
    let scope_starts: Vec<usize> = scopes.iter().map(|s| s.span.start_line).collect();
    let mut spans = Vec::new();
    for &ig_line in ignored_lines {
        if let Some(sym) = symbols
            .iter()
            .filter(|sym| {
                sym.start_line > ig_line
                    && gap_has_no_other_scope_or_code(
                        &lines,
                        syntax,
                        &scope_starts,
                        ig_line,
                        sym.attr_start_line.min(sym.start_line),
                        sym.start_line,
                    )
            })
            .min_by_key(|sym| (sym.start_line, std::cmp::Reverse(sym.end_line)))
        {
            spans.push((sym.attr_start_line.min(sym.start_line), sym.end_line));
        }
    }
    spans
}

fn gap_has_no_other_scope_or_code(
    lines: &[crate::scanner::LineSlice<'_>],
    syntax: CommentSyntax,
    scope_starts: &[usize],
    header_end_line: usize,
    sym_attr_line: usize,
    sym_start_line: usize,
) -> bool {
    if sym_start_line <= header_end_line + 1 {
        return true;
    }
    let check_until = sym_attr_line.max(header_end_line + 1);
    let mut in_block = false;
    for line_no in (header_end_line + 1)..sym_start_line {
        if scope_starts.contains(&line_no) {
            return false;
        }
        if line_no >= check_until {
            // Inside attribute/decorator span of this symbol
            continue;
        }
        let Some(slice) = lines.get(line_no - 1) else {
            break;
        };
        let t = slice.text.trim_start_matches('\u{feff}').trim();
        if in_block {
            if let Some(end_idx) = t.find("*/") {
                in_block = false;
                if t[end_idx + 2..].trim().is_empty() {
                    continue;
                }
                return false;
            }
            continue;
        }
        if t.is_empty()
            || (syntax.slash_line && t.starts_with("//"))
            || (syntax.hash_line && t.starts_with('#'))
            || t.starts_with("#[")
            || t.starts_with("#![")
            || (syntax.dash_line && t.starts_with("--"))
            || t.starts_with('@')
        {
            continue;
        }
        if syntax.slash_block && t.starts_with("/*") {
            if let Some(end_idx) = t[2..].find("*/") {
                if t[2 + end_idx + 2..].trim().is_empty() {
                    continue;
                }
                return false;
            }
            in_block = true;
            continue;
        }
        return false;
    }
    true
}
