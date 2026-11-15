// @scope.file adapter.treesitter
// @hash sha256:74d154a60ed79e27
// @implements spec.architecture sha256:3a03da38dcefa943
// @ref default core.model sha256:d87ebfec75cd5120
// @ref default core.scanner sha256:8b54ff08f535fb0a
// Tree-sitter AST adapter (`rust`/`py`/`go`/`ts`/`js`) for spans, calls, and literal masks.

use tree_sitter::{Node, Parser};

use crate::adapter::AdapterAnalysis;
use crate::model::{AstSymbol, DetectedCall};
use crate::scanner::{LineSlice, split_lines_with_offsets};

pub fn extract_string_literal_ranges(source: &str, lang_key: &str) -> Vec<(usize, usize)> {
    let mut parser = Parser::new();
    let ts_lang = match lang_key {
        "rust" => tree_sitter_rust::LANGUAGE.into(),
        "python" => tree_sitter_python::LANGUAGE.into(),
        "go" => tree_sitter_go::LANGUAGE.into(),
        "typescript" => tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
        "tsx" => tree_sitter_typescript::LANGUAGE_TSX.into(),
        "javascript" => tree_sitter_javascript::LANGUAGE.into(),
        _ => return Vec::new(),
    };
    if parser.set_language(&ts_lang).is_err() {
        return Vec::new();
    }
    let Some(tree) = parser.parse(source, None) else {
        return Vec::new();
    };
    let mut ranges = Vec::new();
    collect_literal_spans(tree.root_node(), &mut ranges);
    ranges
}

fn collect_literal_spans(node: Node<'_>, out: &mut Vec<(usize, usize)>) {
    if matches!(
        node.kind(),
        "string_literal"
            | "raw_string_literal"
            | "byte_string_literal"
            | "raw_byte_string_literal"
            | "c_string_literal"
            | "raw_c_string_literal"
            | "string"
            | "template_string"
            | "interpreted_string_literal"
            | "char_literal"
            | "byte_literal"
    ) {
        out.push((node.start_byte(), node.end_byte()));
        return;
    }
    let mut c = node.walk();
    for ch in node.children(&mut c) {
        collect_literal_spans(ch, out);
    }
}

pub fn analyze(rel_path: &str, source: &str, lang_key: &str) -> AdapterAnalysis {
    let mut parser = Parser::new();
    let (adapter_name, ts_lang) = match lang_key {
        "rust" => ("rust", tree_sitter_rust::LANGUAGE.into()),
        "python" => ("python", tree_sitter_python::LANGUAGE.into()),
        "go" => ("go", tree_sitter_go::LANGUAGE.into()),
        "typescript" => (
            "typescript",
            tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
        ),
        "tsx" => ("typescript", tree_sitter_typescript::LANGUAGE_TSX.into()),
        "javascript" => ("javascript", tree_sitter_javascript::LANGUAGE.into()),
        _ => return crate::adapter::zero::analyze(rel_path, source),
    };

    if parser.set_language(&ts_lang).is_err() {
        return crate::adapter::zero::analyze(rel_path, source);
    }

    let Some(tree) = parser.parse(source, None) else {
        return crate::adapter::zero::analyze(rel_path, source);
    };

    let lines = split_lines_with_offsets(source);
    let mut out = AdapterAnalysis {
        adapter_name,
        symbols: Vec::new(),
        calls: Vec::new(),
        diagnostics: Vec::new(),
    };

    walk_node(
        tree.root_node(),
        rel_path,
        source.as_bytes(),
        &lines,
        adapter_name,
        false,
        &mut out,
    );

    out
}

fn walk_node(
    node: Node<'_>,
    rel_path: &str,
    src: &[u8],
    lines: &[LineSlice<'_>],
    lang: &str,
    parent_exported: bool,
    out: &mut AdapterAnalysis,
) {
    let kind = node.kind();

    match lang {
        "rust" => extract_rust_node(node, rel_path, src, lines, out),
        "python" => extract_python_node(node, rel_path, src, lines, out),
        "go" => extract_go_node(node, rel_path, src, lines, out),
        "typescript" | "javascript" => {
            extract_ts_js_node(node, rel_path, src, lines, parent_exported, out)
        }
        _ => {}
    }

    // For Python `decorated_definition`, avoid duplicate-registering the inner `function_definition`/`class_definition`
    if lang == "python" && kind == "decorated_definition" {
        if let Some(def_node) = node.child_by_field_name("definition") {
            let mut cursor = def_node.walk();
            for child in def_node.children(&mut cursor) {
                walk_node(child, rel_path, src, lines, lang, false, out);
            }
        }
        return;
    }

    let is_export_stmt = matches!(kind, "export_statement");
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        walk_node(child, rel_path, src, lines, lang, is_export_stmt, out);
    }
}

fn line_end_byte(lines: &[LineSlice<'_>], line_1based: usize, fallback: usize) -> usize {
    lines
        .get(line_1based.saturating_sub(1))
        .map(|l| l.end_byte)
        .unwrap_or(fallback)
}

fn node_end_line_1based(node: Node<'_>) -> usize {
    let end_pos = node.end_position();
    if end_pos.column == 0 && end_pos.row > node.start_position().row {
        end_pos.row
    } else {
        end_pos.row + 1
    }
}

fn node_text<'a>(node: Node<'_>, src: &'a [u8]) -> &'a str {
    node.utf8_text(src).unwrap_or("")
}

fn extract_rust_node(
    node: Node<'_>,
    rel_path: &str,
    src: &[u8],
    lines: &[LineSlice<'_>],
    out: &mut AdapterAnalysis,
) {
    let k = node.kind();
    let sym_kind = match k {
        "function_item" => Some("fn"),
        "struct_item" => Some("struct"),
        "enum_item" => Some("enum"),
        "trait_item" => Some("trait"),
        "impl_item" => Some("impl"),
        "mod_item" => Some("module"),
        "type_item" => Some("type"),
        "const_item" | "static_item" => Some("const"),
        _ => None,
    };

    if let Some(sk) = sym_kind {
        let name = if k == "impl_item" {
            node.child_by_field_name("type")
                .map(|n| node_text(n, src).to_string())
                .unwrap_or_else(|| "impl".to_string())
        } else {
            node.child_by_field_name("name")
                .map(|n| node_text(n, src).to_string())
                .unwrap_or_default()
        };

        if !name.is_empty() {
            // Walk backward over preceding attributes and doc comments
            let mut attr_start_row = node.start_position().row;
            let mut prev_opt = node.prev_sibling();
            while let Some(prev) = prev_opt {
                if prev.kind() == "attribute_item" {
                    attr_start_row = prev.start_position().row;
                    prev_opt = prev.prev_sibling();
                } else if matches!(prev.kind(), "line_comment" | "block_comment") {
                    prev_opt = prev.prev_sibling();
                } else {
                    break;
                }
            }

            let mut is_pub = false;
            let mut c = node.walk();
            for ch in node.children(&mut c) {
                if ch.kind() == "visibility_modifier" {
                    is_pub = node_text(ch, src).trim() == "pub";
                    break;
                }
            }

            let start_line = node.start_position().row + 1;
            let end_line = node_end_line_1based(node);
            out.symbols.push(AstSymbol {
                name,
                kind: sk.to_string(),
                is_public: is_pub,
                file: rel_path.to_string(),
                attr_start_line: attr_start_row + 1,
                start_line,
                end_line,
                start_byte: node.start_byte(),
                end_byte: line_end_byte(lines, end_line, node.end_byte()),
            });
        }
    }

    if k == "call_expression"
        && let Some(func) = node.child_by_field_name("function")
        && let Some(call) = parse_call_target(func, rel_path, src)
    {
        out.calls.push(call);
    }
}

fn extract_python_node(
    node: Node<'_>,
    rel_path: &str,
    src: &[u8],
    lines: &[LineSlice<'_>],
    out: &mut AdapterAnalysis,
) {
    let k = node.kind();
    if k == "decorated_definition" {
        if let Some(def) = node.child_by_field_name("definition") {
            let sk = match def.kind() {
                "function_definition" => "fn",
                "class_definition" => "class",
                _ => "unit",
            };
            if let Some(name_node) = def.child_by_field_name("name") {
                let name = node_text(name_node, src).to_string();
                let end_line = node_end_line_1based(node);
                out.symbols.push(AstSymbol {
                    is_public: !name.starts_with('_'),
                    name,
                    kind: sk.to_string(),
                    file: rel_path.to_string(),
                    attr_start_line: node.start_position().row + 1,
                    start_line: def.start_position().row + 1,
                    end_line,
                    start_byte: node.start_byte(),
                    end_byte: line_end_byte(lines, end_line, node.end_byte()),
                });
            }
        }
        return;
    }

    if k == "function_definition" || k == "class_definition" {
        let sk = if k == "function_definition" {
            "fn"
        } else {
            "class"
        };
        if let Some(name_node) = node.child_by_field_name("name") {
            let name = node_text(name_node, src).to_string();
            let start_line = node.start_position().row + 1;
            let end_line = node_end_line_1based(node);
            out.symbols.push(AstSymbol {
                is_public: !name.starts_with('_'),
                name,
                kind: sk.to_string(),
                file: rel_path.to_string(),
                attr_start_line: start_line,
                start_line,
                end_line,
                start_byte: node.start_byte(),
                end_byte: line_end_byte(lines, end_line, node.end_byte()),
            });
        }
    }

    if k == "call"
        && let Some(func) = node.child_by_field_name("function")
        && let Some(call) = parse_call_target(func, rel_path, src)
    {
        out.calls.push(call);
    }
}

fn extract_go_node(
    node: Node<'_>,
    rel_path: &str,
    src: &[u8],
    lines: &[LineSlice<'_>],
    out: &mut AdapterAnalysis,
) {
    let k = node.kind();
    match k {
        "function_declaration" | "method_declaration" => {
            if let Some(name_node) = node.child_by_field_name("name") {
                let name = node_text(name_node, src).to_string();
                let is_pub = name
                    .chars()
                    .next()
                    .map(|c| c.is_ascii_uppercase())
                    .unwrap_or(false);
                let start_line = node.start_position().row + 1;
                let end_line = node_end_line_1based(node);
                out.symbols.push(AstSymbol {
                    name,
                    kind: if k == "method_declaration" {
                        "method".to_string()
                    } else {
                        "fn".to_string()
                    },
                    is_public: is_pub,
                    file: rel_path.to_string(),
                    attr_start_line: start_line,
                    start_line,
                    end_line,
                    start_byte: node.start_byte(),
                    end_byte: line_end_byte(lines, end_line, node.end_byte()),
                });
            }
        }
        "type_declaration" => {
            let mut c = node.walk();
            for ch in node.children(&mut c) {
                if ch.kind() == "type_spec"
                    && let Some(name_node) = ch.child_by_field_name("name")
                {
                    let name = node_text(name_node, src).to_string();
                    let is_pub = name
                        .chars()
                        .next()
                        .map(|ch| ch.is_ascii_uppercase())
                        .unwrap_or(false);
                    let start_line = node.start_position().row + 1;
                    let end_line = node_end_line_1based(node);
                    out.symbols.push(AstSymbol {
                        name,
                        kind: "type".to_string(),
                        is_public: is_pub,
                        file: rel_path.to_string(),
                        attr_start_line: start_line,
                        start_line,
                        end_line,
                        start_byte: node.start_byte(),
                        end_byte: line_end_byte(lines, end_line, node.end_byte()),
                    });
                }
            }
        }
        "call_expression" => {
            if let Some(func) = node.child_by_field_name("function")
                && let Some(call) = parse_call_target(func, rel_path, src)
            {
                out.calls.push(call);
            }
        }
        _ => {}
    }
}

fn extract_ts_js_node(
    node: Node<'_>,
    rel_path: &str,
    src: &[u8],
    lines: &[LineSlice<'_>],
    parent_exported: bool,
    out: &mut AdapterAnalysis,
) {
    let k = node.kind();
    let sym_kind = match k {
        "function_declaration" => Some("fn"),
        "method_definition" => Some("method"),
        "class_declaration" => Some("class"),
        "interface_declaration" => Some("interface"),
        "type_alias_declaration" => Some("type"),
        _ => None,
    };

    if let Some(sk) = sym_kind {
        if let Some(name_node) = node.child_by_field_name("name") {
            let name = node_text(name_node, src).to_string();
            let outer = if parent_exported {
                node.parent().unwrap_or(node)
            } else {
                node
            };
            let mut attr_start_row = outer.start_position().row;
            let mut prev_opt = outer.prev_sibling();
            while let Some(prev) = prev_opt {
                if prev.kind() == "decorator" {
                    attr_start_row = prev.start_position().row;
                    prev_opt = prev.prev_sibling();
                } else if prev.kind() == "comment" {
                    prev_opt = prev.prev_sibling();
                } else {
                    break;
                }
            }
            let is_public = if k == "method_definition" {
                let is_hash_private =
                    name_node.kind() == "private_property_identifier" || name.starts_with('#');
                let mut is_ts_non_public = false;
                let mut mc = node.walk();
                for mch in node.children(&mut mc) {
                    if mch.kind() == "accessibility_modifier"
                        && matches!(node_text(mch, src).trim(), "private" | "protected")
                    {
                        is_ts_non_public = true;
                        break;
                    }
                }
                !is_hash_private && !is_ts_non_public
            } else {
                parent_exported
            };
            let start_line = outer.start_position().row + 1;
            let end_line = node_end_line_1based(outer);
            out.symbols.push(AstSymbol {
                name,
                kind: sk.to_string(),
                is_public,
                file: rel_path.to_string(),
                attr_start_line: attr_start_row + 1,
                start_line,
                end_line,
                start_byte: outer.start_byte(),
                end_byte: line_end_byte(lines, end_line, outer.end_byte()),
            });
        }
    } else if k == "lexical_declaration" {
        // Support `export const foo = (...) => { ... }`
        let mut c = node.walk();
        for ch in node.children(&mut c) {
            if ch.kind() == "variable_declarator" {
                let val_is_fn = ch
                    .child_by_field_name("value")
                    .map(|v| matches!(v.kind(), "arrow_function" | "function_expression"))
                    .unwrap_or(false);
                if val_is_fn && let Some(name_node) = ch.child_by_field_name("name") {
                    let name = node_text(name_node, src).to_string();
                    let outer = if parent_exported {
                        node.parent().unwrap_or(node)
                    } else {
                        node
                    };
                    let start_line = outer.start_position().row + 1;
                    let end_line = node_end_line_1based(outer);
                    out.symbols.push(AstSymbol {
                        name,
                        kind: "fn".to_string(),
                        is_public: parent_exported,
                        file: rel_path.to_string(),
                        attr_start_line: start_line,
                        start_line,
                        end_line,
                        start_byte: outer.start_byte(),
                        end_byte: line_end_byte(lines, end_line, outer.end_byte()),
                    });
                }
            }
        }
    }

    if k == "call_expression"
        && let Some(func) = node.child_by_field_name("function")
        && let Some(call) = parse_call_target(func, rel_path, src)
    {
        out.calls.push(call);
    }
}

fn parse_call_target(func: Node<'_>, rel_path: &str, src: &[u8]) -> Option<DetectedCall> {
    let raw_full = node_text(func, src).trim();
    if raw_full.is_empty() || raw_full.contains('\n') {
        return None;
    }
    let stripped_generics = strip_generic_args(raw_full);
    let raw = stripped_generics.trim();

    let (qualifier, short_name) = if let Some((q, name)) = raw.rsplit_once("::") {
        (Some(q.trim().to_string()), name.trim().to_string())
    } else if let Some((q, name)) = raw.rsplit_once('.') {
        (Some(q.trim().to_string()), name.trim().to_string())
    } else {
        (None, raw.to_string())
    };

    if short_name.is_empty()
        || !short_name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return None;
    }

    Some(DetectedCall {
        callee_text: raw.to_string(),
        short_name,
        qualifier,
        file: rel_path.to_string(),
        line: func.start_position().row + 1,
        enclosing_scope: None,
    })
}

fn strip_generic_args(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut angle_depth = 0usize;
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        // Strip Rust turbofish `::<...>` as well as TS/Go `<...>`
        if angle_depth == 0
            && i + 2 < chars.len()
            && chars[i] == ':'
            && chars[i + 1] == ':'
            && chars[i + 2] == '<'
        {
            angle_depth = 1;
            i += 3;
            continue;
        }
        if chars[i] == '<' {
            angle_depth += 1;
        } else if chars[i] == '>' {
            angle_depth = angle_depth.saturating_sub(1);
        } else if angle_depth == 0 {
            out.push(chars[i]);
        }
        i += 1;
    }
    out
}
