pub mod treesitter;
pub mod zero;

use std::path::Path;

use crate::config::{AdapterMode, MelaConfig};
use crate::model::{
    AstSymbol, BoundaryStyle, DetectedCall, Diagnostic, DiagnosticCode, Scope, Severity,
};

#[derive(Debug, Default)]
pub struct AdapterAnalysis {
    pub adapter_name: &'static str,
    pub symbols: Vec<AstSymbol>,
    pub calls: Vec<DetectedCall>,
    pub diagnostics: Vec<Diagnostic>,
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
        "py" | "pyi" => Some("python"),
        "go" => Some("go"),
        "ts" => Some("typescript"),
        "tsx" => Some("tsx"),
        "js" | "mjs" | "cjs" | "jsx" => Some("javascript"),
        "md" | "markdown" => Some("markdown"),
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

                // Match earliest AST symbol starting right after the header comment block
                let candidate = symbols
                    .iter()
                    .filter(|sym| {
                        sym.attr_start_line >= scope.header_start_line
                            && sym.attr_start_line <= scope.header_end_line + 2
                            && sym.end_line >= scope.header_end_line
                    })
                    .min_by_key(|sym| (sym.attr_start_line, std::cmp::Reverse(sym.end_line)));

                if let Some(sym) = candidate {
                    scope.span.end_line = sym.end_line;
                    scope.span.end_byte = sym.end_byte;
                    scope.symbol_name = Some(sym.name.clone());
                    if scope.kind == "unit" {
                        scope.kind = sym.kind.clone();
                    }
                } else if let Some((end_line, end_byte)) =
                    zero::fallback_block_end(source, scope.header_end_line)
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
                    .find(|sym| sym.name == id_tail)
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
