// @scope.file adapter.dispatch
// @hash sha256:5030523d41cd065f
// @implements spec.architecture sha256:d279535e138ccd5f
// @ref default adapter.treesitter sha256:98903f89e35a86f9
// @ref default adapter.zero sha256:74fe39c7e9468969
// @ref default core.config sha256:a4a15e135f20636d
// @ref default core.model sha256:27080039033e61b9
// @ref default core.scanner sha256:5771b2461bf166f8
// Dispatches file analysis between Tree-sitter language adapters and `zero` mode.

#[cfg(feature = "treesitter")]
pub mod treesitter;
pub mod zero;

use std::path::Path;

#[cfg(feature = "treesitter")]
use crate::config::AdapterMode;
use crate::config::MelaConfig;
use crate::model::{
    AstSymbol, BoundaryStyle, DetectedCall, Diagnostic, DiagnosticCode, FileImport, Scope, Severity,
};
use crate::scanner::{CommentSyntax, LineSlice, split_lines_with_offsets};

#[derive(Debug, Default)]
pub struct AdapterAnalysis {
    pub adapter_name: &'static str,
    pub symbols: Vec<AstSymbol>,
    pub calls: Vec<DetectedCall>,
    pub imports: Vec<FileImport>,
    pub diagnostics: Vec<Diagnostic>,
    /// Declared package/namespace of the file (Go `package` clause).
    pub namespace: Option<String>,
}

fn classify_lang_key(rel_path: &str) -> Option<&'static str> {
    let ext = Path::new(rel_path)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    if ext.eq_ignore_ascii_case("rs") {
        Some("rust")
    } else if ext.eq_ignore_ascii_case("py")
        || ext.eq_ignore_ascii_case("pyi")
        || ext.eq_ignore_ascii_case("pyw")
    {
        Some("python")
    } else if ext.eq_ignore_ascii_case("go") {
        Some("go")
    } else if ext.eq_ignore_ascii_case("ts")
        || ext.eq_ignore_ascii_case("mts")
        || ext.eq_ignore_ascii_case("cts")
    {
        Some("typescript")
    } else if ext.eq_ignore_ascii_case("tsx") {
        Some("tsx")
    } else if ext.eq_ignore_ascii_case("js")
        || ext.eq_ignore_ascii_case("mjs")
        || ext.eq_ignore_ascii_case("cjs")
        || ext.eq_ignore_ascii_case("jsx")
    {
        Some("javascript")
    } else if ext.eq_ignore_ascii_case("md")
        || ext.eq_ignore_ascii_case("markdown")
        || ext.eq_ignore_ascii_case("mdx")
    {
        Some("markdown")
    } else {
        None
    }
}

pub(crate) fn call_language(rel_path: &str) -> Option<&'static str> {
    match classify_lang_key(rel_path) {
        Some("typescript" | "tsx" | "javascript") => Some("javascript"),
        language => language,
    }
}

#[cfg(feature = "treesitter")]
fn should_use_treesitter(lang_key: Option<&str>, cfg: &MelaConfig) -> bool {
    cfg.language.mode == AdapterMode::Auto
        && lang_key.filter(|&k| k != "markdown").is_some_and(|k| {
            let normalized = if k == "tsx" { "typescript" } else { k };
            cfg.language.adapters.is_empty()
                || cfg
                    .language
                    .adapters
                    .iter()
                    .any(|a| a.eq_ignore_ascii_case(normalized))
        })
}

pub fn compute_literal_ranges(
    rel_path: &str,
    source: &str,
    cfg: &MelaConfig,
) -> Vec<(usize, usize)> {
    let lang_key = classify_lang_key(rel_path);
    if lang_key == Some("markdown") {
        return zero::extract_markdown_fence_ranges(source);
    }

    #[cfg(feature = "treesitter")]
    if should_use_treesitter(lang_key, cfg)
        && let Some(lk) = lang_key
    {
        return treesitter::extract_string_literal_ranges(source, lk);
    }

    let _ = cfg;
    zero::extract_zero_multiline_string_ranges_for_path(rel_path, source)
}

/// Single-pass file parser: extracts literal byte ranges and AST symbols/calls in one parse.
pub fn parse_file_single_pass(
    rel_path: &str,
    source: &str,
    lines: &[LineSlice<'_>],
    cfg: &MelaConfig,
) -> (Vec<(usize, usize)>, AdapterAnalysis) {
    let lang_key = classify_lang_key(rel_path);
    if lang_key == Some("markdown") {
        return (
            zero::extract_markdown_fence_ranges(source),
            zero::analyze(rel_path, source),
        );
    }

    #[cfg(feature = "treesitter")]
    if should_use_treesitter(lang_key, cfg)
        && let Some(lk) = lang_key
        && let Some(res) = treesitter::analyze_single_pass(rel_path, source, lines, lk)
    {
        return res;
    }

    let _ = (lines, cfg);
    (
        zero::extract_zero_multiline_string_ranges_for_path(rel_path, source),
        zero::analyze(rel_path, source),
    )
}

pub fn analyze_and_bind_file(
    rel_path: &str,
    source: &str,
    scopes: &mut [Scope],
    cfg: &MelaConfig,
) -> AdapterAnalysis {
    let lines = split_lines_with_offsets(source);
    let lang_key = classify_lang_key(rel_path);

    let mut analysis = {
        #[cfg(feature = "treesitter")]
        {
            if should_use_treesitter(lang_key, cfg)
                && let Some(lk) = lang_key
            {
                treesitter::analyze_single_pass(rel_path, source, &lines, lk)
                    .map(|(_, a)| a)
                    .unwrap_or_else(|| zero::analyze(rel_path, source))
            } else {
                zero::analyze(rel_path, source)
            }
        }
        #[cfg(not(feature = "treesitter"))]
        {
            let _ = lang_key;
            zero::analyze(rel_path, source)
        }
    };

    bind_scopes_with_lines(
        rel_path,
        source,
        &lines,
        scopes,
        &analysis.symbols,
        &mut analysis.diagnostics,
        cfg,
    );
    analysis
}

pub fn bind_scopes_with_lines(
    rel_path: &str,
    source: &str,
    lines: &[LineSlice<'_>],
    scopes: &mut [Scope],
    symbols: &[AstSymbol],
    diagnostics: &mut Vec<Diagnostic>,
    cfg: &MelaConfig,
) {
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
                                lines,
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
                } else if let Some((end_line, end_byte)) = zero::fallback_block_end_bounded(
                    rel_path,
                    source,
                    lines,
                    scope.header_end_line,
                    scope_starts
                        .iter()
                        .copied()
                        .filter(|&s| s > scope.header_end_line)
                        .min(),
                ) {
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
    bind_ignored_lines_with_lines(rel_path, &lines, scopes, symbols, ignored_lines)
}

pub fn bind_ignored_lines_with_lines(
    rel_path: &str,
    lines: &[LineSlice<'_>],
    scopes: &[Scope],
    symbols: &[AstSymbol],
    ignored_lines: &[usize],
) -> Vec<(usize, usize)> {
    if ignored_lines.is_empty() || symbols.is_empty() {
        return Vec::new();
    }
    let syntax = CommentSyntax::for_path(rel_path);
    let scope_starts: Vec<usize> = scopes.iter().map(|s| s.span.start_line).collect();
    let mut spans = Vec::new();
    for &ig_line in ignored_lines {
        if let Some(sym) = symbols
            .iter()
            .filter(|sym| {
                sym.start_line > ig_line
                    && gap_has_no_other_scope_or_code(
                        lines,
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
