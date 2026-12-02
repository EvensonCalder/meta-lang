// @scope.file adapter.treesitter
// @hash sha256:98903f89e35a86f9
// @implements spec.architecture sha256:d279535e138ccd5f
// @ref default adapter.zero sha256:74fe39c7e9468969
// @ref default core.model sha256:27080039033e61b9
// @ref default core.scanner sha256:5771b2461bf166f8
// Tree-sitter AST adapter (`rust`/`py`/`go`/`ts`/`js`) for spans, calls, and literal masks.

use std::cell::RefCell;

use tree_sitter::{Node, Parser, Tree};

use crate::adapter::AdapterAnalysis;
use crate::model::{AstSymbol, DetectedCall, FileImport};
use crate::scanner::{LineSlice, split_lines_with_offsets};

#[derive(Default)]
struct ParserPool {
    rust: Option<Parser>,
    python: Option<Parser>,
    go: Option<Parser>,
    typescript: Option<Parser>,
    tsx: Option<Parser>,
    javascript: Option<Parser>,
}

impl ParserPool {
    fn parse(&mut self, source: &str, lang_key: &str) -> Option<(&'static str, Tree)> {
        let (adapter_name, slot, lang_fn): (
            &'static str,
            &mut Option<Parser>,
            fn() -> tree_sitter::Language,
        ) = match lang_key {
            "rust" => ("rust", &mut self.rust, || tree_sitter_rust::LANGUAGE.into()),
            "python" => ("python", &mut self.python, || {
                tree_sitter_python::LANGUAGE.into()
            }),
            "go" => ("go", &mut self.go, || tree_sitter_go::LANGUAGE.into()),
            "typescript" => ("typescript", &mut self.typescript, || {
                tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into()
            }),
            "tsx" => ("typescript", &mut self.tsx, || {
                tree_sitter_typescript::LANGUAGE_TSX.into()
            }),
            "javascript" => ("javascript", &mut self.javascript, || {
                tree_sitter_javascript::LANGUAGE.into()
            }),
            _ => return None,
        };
        let parser = if let Some(p) = slot.as_mut() {
            p
        } else {
            let mut p = Parser::new();
            p.set_language(&lang_fn()).ok()?;
            slot.insert(p)
        };
        let tree = parser.parse(source, None)?;
        Some((adapter_name, tree))
    }
}

thread_local! {
    static PARSER_POOL: RefCell<ParserPool> = RefCell::new(ParserPool::default());
}

fn parse_with_pool(source: &str, lang_key: &str) -> Option<(&'static str, Tree)> {
    PARSER_POOL.with(|pool| pool.borrow_mut().parse(source, lang_key))
}

pub fn extract_string_literal_ranges(source: &str, lang_key: &str) -> Vec<(usize, usize)> {
    let Some((_adapter_name, tree)) = parse_with_pool(source, lang_key) else {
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
    let lines = split_lines_with_offsets(source);
    match analyze_single_pass(rel_path, source, &lines, lang_key) {
        Some((_ranges, analysis)) => analysis,
        None => crate::adapter::zero::analyze(rel_path, source),
    }
}

/// Parses `source` once using the thread-local Tree-sitter pool and extracts both
/// literal byte masks and AST symbol/call analysis from the same syntax tree.
pub fn analyze_single_pass(
    rel_path: &str,
    source: &str,
    lines: &[LineSlice<'_>],
    lang_key: &str,
) -> Option<(Vec<(usize, usize)>, AdapterAnalysis)> {
    let (adapter_name, tree) = parse_with_pool(source, lang_key)?;
    let root_node = tree.root_node();

    let mut literal_ranges = Vec::new();
    collect_literal_spans(root_node, &mut literal_ranges);

    let mut out = AdapterAnalysis {
        adapter_name,
        symbols: Vec::new(),
        calls: Vec::new(),
        imports: Vec::new(),
        diagnostics: Vec::new(),
        namespace: None,
    };

    walk_node(
        root_node,
        rel_path,
        source.as_bytes(),
        lines,
        adapter_name,
        false,
        &mut out,
    );

    Some((literal_ranges, out))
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

fn clean_rust_impl_type(raw: &str) -> String {
    let no_gen = strip_generic_args(raw);
    let mut s = no_gen.trim().trim_start_matches(['&', '*']).trim();
    if s.starts_with('\'')
        && let Some((_, rest)) = s.split_once(char::is_whitespace)
    {
        s = rest.trim();
    }
    s = s.strip_prefix("mut ").map(str::trim).unwrap_or(s);
    s.rsplit("::").next().unwrap_or(s).trim().to_string()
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
        "function_item" | "function_signature_item" | "macro_definition" => Some("fn"),
        "struct_item" | "union_item" => Some("struct"),
        "enum_item" => Some("enum"),
        "trait_item" => Some("trait"),
        "impl_item" => Some("impl"),
        "mod_item" if node.child_by_field_name("body").is_some() => Some("module"),
        "type_item" | "associated_type" => Some("type"),
        "const_item" | "static_item" => Some("const"),
        _ => None,
    };

    if let Some(sk) = sym_kind {
        let name = if k == "impl_item" {
            node.child_by_field_name("type")
                .map(|n| clean_rust_impl_type(node_text(n, src)))
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| "impl".to_string())
        } else {
            node.child_by_field_name("name")
                .map(|n| node_text(n, src).to_string())
                .unwrap_or_default()
        };

        if !name.is_empty() {
            // Walk backward over `attribute_item` and doc/comment siblings (`#[...]` + `///`)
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
                receiver: None,
                owner: None,
            });
        }
    }

    if k == "use_declaration" {
        extract_rust_use_declaration(node, src, &mut out.imports);
    } else if k == "mod_item"
        && node.child_by_field_name("body").is_none()
        && let Some(name_node) = node.child_by_field_name("name")
    {
        let mod_name = node_text(name_node, src).trim().to_string();
        if !mod_name.is_empty() {
            out.imports.push(FileImport {
                source: format!("mod::{mod_name}"),
                symbols: vec![mod_name],
                is_wildcard: false,
                is_relative: true,
            });
        }
    }

    if k == "call_expression"
        && let Some(func) = node.child_by_field_name("function")
        && let Some(call) = parse_call_target(func, rel_path, src)
    {
        out.calls.push(call);
    }

    if k == "macro_invocation" {
        let mut mc = node.walk();
        for ch in node.children(&mut mc) {
            if ch.kind() == "token_tree" {
                extract_rust_macro_token_tree_calls(ch, rel_path, src, &mut out.calls);
            }
        }
    }
}

fn extract_rust_macro_token_tree_calls(
    tt: Node<'_>,
    rel_path: &str,
    src: &[u8],
    out: &mut Vec<DetectedCall>,
) {
    let mut cursor = tt.walk();
    let children: Vec<Node<'_>> = tt.children(&mut cursor).collect();
    for i in 0..children.len() {
        let ch = children[i];
        if ch.kind() == "token_tree" {
            let opens_paren = node_text(ch, src).starts_with('(');
            if opens_paren && i > 0 {
                let prev = children[i - 1];
                if matches!(prev.kind(), "identifier" | "metavariable") {
                    let prev_prev_decl = i >= 2
                        && matches!(
                            node_text(children[i - 2], src),
                            "fn" | "struct" | "enum" | "union" | "trait" | "type" | "!"
                        );
                    if !prev_prev_decl {
                        let mut start_idx = i - 1;
                        while start_idx > 0 {
                            let tok = node_text(children[start_idx - 1], src);
                            if matches!(children[start_idx - 1].kind(), "identifier")
                                || matches!(
                                    tok,
                                    "." | ":" | "::" | "self" | "Self" | "crate" | "super"
                                )
                            {
                                start_idx -= 1;
                            } else {
                                break;
                            }
                        }
                        let mut callee = String::new();
                        for part in &children[start_idx..i] {
                            callee.push_str(node_text(*part, src));
                        }
                        let trimmed = callee.trim_start_matches(['.', ':']);
                        if !is_rust_macro_non_call_ident(trimmed)
                            && let Some(call) = parse_call_target_str(
                                trimmed,
                                prev.end_position().row + 1,
                                rel_path,
                            )
                        {
                            out.push(call);
                        }
                    }
                }
            }
            extract_rust_macro_token_tree_calls(ch, rel_path, src, out);
        }
    }
}

fn is_rust_macro_non_call_ident(s: &str) -> bool {
    matches!(
        s,
        "if" | "while"
            | "for"
            | "match"
            | "return"
            | "let"
            | "in"
            | "where"
            | "pub"
            | "crate"
            | "super"
            | "self"
            | "Self"
            | "Some"
            | "None"
            | "Ok"
            | "Err"
            | "Box"
            | "Arc"
            | "Rc"
            | "Vec"
            | "String"
    )
}

fn python_first_base(def: Node<'_>, src: &[u8]) -> Option<String> {
    let bases = def.child_by_field_name("superclasses")?;
    let raw = node_text(bases, src)
        .trim()
        .trim_start_matches('(')
        .trim_end_matches(')');
    let first = raw.split(',').next()?.trim();
    let base = strip_generic_args(first);
    let base = base.rsplit('.').next().unwrap_or(&base).trim();
    (!base.is_empty() && !base.contains('=')).then(|| base.to_string())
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
            let owner = (sk == "class")
                .then(|| python_first_base(def, src))
                .flatten();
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
                    receiver: None,
                    owner,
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
        let owner = (sk == "class")
            .then(|| python_first_base(node, src))
            .flatten();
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
                receiver: None,
                owner,
            });
        }
    }

    if k == "import_statement" || k == "import_from_statement" {
        extract_python_import(node, src, &mut out.imports);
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
    let is_test_file = rel_path.ends_with("_test.go");
    let k = node.kind();
    match k {
        "function_declaration" | "method_declaration" => {
            let (receiver, owner) = go_receiver(node, src);
            if let Some(name_node) = node.child_by_field_name("name") {
                let name = node_text(name_node, src).to_string();
                let is_pub = !is_test_file
                    && name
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
                    receiver,
                    owner,
                });
            }
        }
        "type_declaration" => {
            let mut c = node.walk();
            for ch in node.children(&mut c) {
                if matches!(ch.kind(), "type_spec" | "type_alias") {
                    let name_node = ch.child_by_field_name("name").or_else(|| {
                        let mut c2 = ch.walk();
                        ch.children(&mut c2).find(|n| n.kind() == "type_identifier")
                    });
                    if let Some(name_node) = name_node {
                        let name = node_text(name_node, src).to_string();
                        let is_pub = !is_test_file
                            && name
                                .chars()
                                .next()
                                .map(|ch| ch.is_ascii_uppercase())
                                .unwrap_or(false);
                        let is_grouped = ch.start_position().row > node.start_position().row
                            || node_end_line_1based(ch) < node_end_line_1based(node);
                        let span_node = if is_grouped { ch } else { node };
                        let start_line = span_node.start_position().row + 1;
                        let end_line = node_end_line_1based(span_node);
                        out.symbols.push(AstSymbol {
                            name,
                            kind: "type".to_string(),
                            is_public: is_pub,
                            file: rel_path.to_string(),
                            attr_start_line: start_line,
                            start_line,
                            end_line,
                            start_byte: span_node.start_byte(),
                            end_byte: line_end_byte(lines, end_line, span_node.end_byte()),
                            receiver: None,
                            owner: None,
                        });
                    }
                }
            }
        }
        "const_declaration" | "var_declaration"
            if node.parent().is_some_and(|p| p.kind() == "source_file") =>
        {
            let mut c = node.walk();
            for ch in node.children(&mut c) {
                if matches!(ch.kind(), "const_spec" | "var_spec") {
                    let is_grouped = ch.start_position().row > node.start_position().row
                        || node_end_line_1based(ch) < node_end_line_1based(node);
                    let span_node = if is_grouped { ch } else { node };
                    let start_line = span_node.start_position().row + 1;
                    let end_line = node_end_line_1based(span_node);
                    let mut c2 = ch.walk();
                    for name_node in ch.children_by_field_name("name", &mut c2) {
                        if name_node.kind() != "identifier" {
                            continue;
                        }
                        let name = node_text(name_node, src).to_string();
                        if name.is_empty() || name == "_" {
                            continue;
                        }
                        let is_pub = !is_test_file
                            && name
                                .chars()
                                .next()
                                .is_some_and(|ch| ch.is_ascii_uppercase());
                        out.symbols.push(AstSymbol {
                            name,
                            kind: "const".to_string(),
                            is_public: is_pub,
                            file: rel_path.to_string(),
                            attr_start_line: start_line,
                            start_line,
                            end_line,
                            start_byte: span_node.start_byte(),
                            end_byte: line_end_byte(lines, end_line, span_node.end_byte()),
                            receiver: None,
                            owner: None,
                        });
                    }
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
        "import_spec" => {
            extract_go_import_spec(node, src, &mut out.imports);
        }
        "package_clause" => {
            let mut c = node.walk();
            if let Some(id) = node
                .children(&mut c)
                .find(|ch| ch.kind() == "package_identifier")
            {
                out.namespace = Some(node_text(id, src).to_string());
            }
        }
        _ => {}
    }
}

/// Go method receiver variable and base type name (`(mx *Mux[T])` -> `mx`, `Mux`).
fn go_receiver(node: Node<'_>, src: &[u8]) -> (Option<String>, Option<String>) {
    let Some(params) = node.child_by_field_name("receiver") else {
        return (None, None);
    };
    let mut c = params.walk();
    let Some(decl) = params
        .children(&mut c)
        .find(|ch| ch.kind() == "parameter_declaration")
    else {
        return (None, None);
    };
    let name = decl
        .child_by_field_name("name")
        .map(|n| node_text(n, src).to_string());
    let owner = decl.child_by_field_name("type").map(|t| {
        let txt = node_text(t, src).trim_start_matches('*').trim();
        txt.split('[').next().unwrap_or(txt).trim().to_string()
    });
    (name, owner)
}

fn ts_class_extends(node: Node<'_>, src: &[u8]) -> Option<String> {
    let mut c = node.walk();
    let heritage = node
        .children(&mut c)
        .find(|ch| ch.kind() == "class_heritage")?;
    let raw = node_text(heritage, src);
    let after = raw
        .split_once("extends")?
        .1
        .split("implements")
        .next()?
        .trim();
    let clean = strip_generic_args(after);
    let base = clean.rsplit('.').next().unwrap_or(&clean).trim();
    (!base.is_empty()).then(|| base.to_string())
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
        "enum_declaration" => Some("enum"),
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
            let owner = (sk == "class")
                .then(|| ts_class_extends(node, src))
                .flatten();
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
                receiver: None,
                owner,
            });
        }
    } else if k == "lexical_declaration" {
        // Support `export const foo = (...) => { ... }` and top-level `const` / `export const` bindings
        let is_top_level = parent_exported
            || node
                .parent()
                .is_some_and(|p| matches!(p.kind(), "program" | "module" | "internal_module"));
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
        let mut c_count = node.walk();
        let decl_count = node
            .children(&mut c_count)
            .filter(|ch| ch.kind() == "variable_declarator")
            .count();
        let mut c = node.walk();
        for ch in node.children(&mut c) {
            if ch.kind() == "variable_declarator" {
                let val_is_fn = ch
                    .child_by_field_name("value")
                    .is_some_and(|v| matches!(v.kind(), "arrow_function" | "function_expression"));
                let sym_kind = if val_is_fn {
                    Some("fn")
                } else if is_top_level {
                    Some("const")
                } else {
                    None
                };
                if let (Some(sk), Some(name_node)) = (sym_kind, ch.child_by_field_name("name"))
                    && name_node.kind() == "identifier"
                {
                    let name = node_text(name_node, src).to_string();
                    if name.is_empty() {
                        continue;
                    }
                    let span_node = if decl_count > 1 { ch } else { outer };
                    let start_line = span_node.start_position().row + 1;
                    let end_line = node_end_line_1based(span_node);
                    let attr_line = if decl_count > 1 {
                        start_line
                    } else {
                        attr_start_row + 1
                    };
                    out.symbols.push(AstSymbol {
                        name,
                        kind: sk.to_string(),
                        is_public: parent_exported,
                        file: rel_path.to_string(),
                        attr_start_line: attr_line,
                        start_line,
                        end_line,
                        start_byte: span_node.start_byte(),
                        end_byte: line_end_byte(lines, end_line, span_node.end_byte()),
                        receiver: None,
                        owner: None,
                    });
                }
            }
        }
    }

    if k == "import_statement" {
        extract_ts_import_statement(node, src, &mut out.imports);
    } else if k == "export_statement" && node.child_by_field_name("source").is_some() {
        extract_ts_reexport_statement(node, src, &mut out.imports);
    }

    if k == "call_expression"
        && let Some(func) = node.child_by_field_name("function")
    {
        let func_txt = node_text(func, src).trim();
        if func.kind() == "import" || func_txt == "require" {
            extract_ts_dynamic_import(node, src, &mut out.imports);
        } else if let Some(call) = parse_call_target(func, rel_path, src) {
            out.calls.push(call);
        }
    }
    // `new Foo(...)` instantiates a (possibly Scoped) class
    if k == "new_expression"
        && let Some(ctor) = node.child_by_field_name("constructor")
        && let Some(call) = parse_call_target(ctor, rel_path, src)
    {
        out.calls.push(call);
    }
}

fn collapse_multiline_callee(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_ws = false;
    for ch in s.chars() {
        if ch.is_whitespace() {
            prev_ws = true;
            continue;
        }
        if prev_ws {
            let prev_ident = out
                .chars()
                .last()
                .is_some_and(|p| p.is_ascii_alphanumeric() || p == '_');
            let next_ident = ch.is_ascii_alphanumeric() || ch == '_';
            if prev_ident && next_ident {
                out.push(' ');
            }
            prev_ws = false;
        }
        out.push(ch);
    }
    out
}

/// Rewrites `<Self as Trait>::method` -> `Trait::method` and `<Type>::method` -> `Type::method`.
fn rewrite_qualified_self(s: &str) -> String {
    let Some(rest) = s.strip_prefix('<') else {
        return s.to_string();
    };
    let mut depth = 1usize;
    for (idx, ch) in rest.char_indices() {
        match ch {
            '<' => depth += 1,
            '>' => {
                depth -= 1;
                if depth == 0 {
                    let inner = rest[..idx].trim();
                    let after = &rest[idx + 1..];
                    if let Some(member) = after.strip_prefix("::") {
                        let qual = inner
                            .rsplit_once(" as ")
                            .map_or(inner, |(_, trait_part)| trait_part.trim());
                        return format!("{qual}::{member}");
                    }
                    break;
                }
            }
            _ => {}
        }
    }
    s.to_string()
}

fn parse_call_target(func: Node<'_>, rel_path: &str, src: &[u8]) -> Option<DetectedCall> {
    let raw_full = node_text(func, src).trim();
    if raw_full.is_empty() {
        return None;
    }
    let normalized = if raw_full.contains('\n') {
        if !matches!(
            func.kind(),
            "member_expression"
                | "selector_expression"
                | "field_expression"
                | "scoped_identifier"
                | "attribute"
                | "generic_function"
        ) {
            return None;
        }
        collapse_multiline_callee(raw_full)
    } else {
        raw_full.to_string()
    };
    parse_call_target_str(&normalized, func.end_position().row + 1, rel_path)
}

fn parse_call_target_str(normalized: &str, line: usize, rel_path: &str) -> Option<DetectedCall> {
    let dequalified = rewrite_qualified_self(normalized);
    // Optional chaining `a?.b()` and TS non-null `a!.b()` address the same member
    let stripped_generics = strip_generic_args(&dequalified)
        .replace("?.", ".")
        .replace("!.", ".");
    let raw = stripped_generics.trim();

    let (qualifier, short_name) = if let Some((q, name)) = raw.rsplit_once("::") {
        (Some(q.trim()), name.trim().to_string())
    } else if let Some((q, name)) = raw.rsplit_once('.') {
        (Some(q.trim()), name.trim().to_string())
    } else {
        (None, raw.to_string())
    };
    let qualifier = qualifier
        .map(|q| q.trim_end_matches(['?', '!']).trim().to_string())
        .filter(|q| !q.is_empty());

    let ident = short_name.strip_prefix('#').unwrap_or(&short_name);
    if ident.is_empty()
        || !ident
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
    {
        return None;
    }

    Some(DetectedCall {
        callee_text: raw.to_string(),
        short_name,
        qualifier,
        file: rel_path.to_string(),
        line,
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

fn unquote_import_string(raw: &str) -> String {
    let t = raw.trim();
    if t.len() >= 2
        && ((t.starts_with('"') && t.ends_with('"'))
            || (t.starts_with('\'') && t.ends_with('\''))
            || (t.starts_with('`') && t.ends_with('`')))
    {
        t[1..t.len() - 1].to_string()
    } else {
        t.to_string()
    }
}

fn is_ts_relative_specifier(spec: &str) -> bool {
    spec.starts_with("./")
        || spec.starts_with("../")
        || spec == "."
        || spec == ".."
        || spec.starts_with("@/")
        || spec.starts_with("~/")
        || spec.starts_with('#')
}

fn extract_ts_import_statement(node: Node<'_>, src: &[u8], out: &mut Vec<FileImport>) {
    let raw_stmt = node_text(node, src).trim_start();
    // Skip pure type imports (`import type { Foo } from '...'`) so they don't shadow/claim runtime calls.
    if raw_stmt.starts_with("import type ") || raw_stmt.starts_with("import type{") {
        return;
    }
    let Some(source_node) = node.child_by_field_name("source") else {
        return;
    };
    let source = unquote_import_string(node_text(source_node, src));
    if source.is_empty() {
        return;
    }
    let is_relative = is_ts_relative_specifier(&source);
    let mut symbols = Vec::new();
    let mut is_wildcard = false;

    let mut c = node.walk();
    for ch in node.children(&mut c) {
        if ch.kind() == "import_clause" {
            collect_ts_import_clause(ch, src, &mut symbols, &mut is_wildcard);
        }
    }

    out.push(FileImport {
        source,
        symbols,
        is_wildcard,
        is_relative,
    });
}

fn collect_ts_import_clause(
    clause: Node<'_>,
    src: &[u8],
    symbols: &mut Vec<String>,
    is_wildcard: &mut bool,
) {
    let mut c = clause.walk();
    for ch in clause.children(&mut c) {
        match ch.kind() {
            "identifier" => {
                let name = node_text(ch, src).trim();
                if !name.is_empty() {
                    symbols.push(name.to_string());
                }
            }
            "namespace_import" => {
                *is_wildcard = true;
                let mut nc = ch.walk();
                for nch in ch.children(&mut nc) {
                    if nch.kind() == "identifier" {
                        let name = node_text(nch, src).trim();
                        if !name.is_empty() {
                            symbols.push(name.to_string());
                        }
                    }
                }
            }
            "named_imports" => {
                let mut nc = ch.walk();
                for spec in ch.children(&mut nc) {
                    if spec.kind() == "import_specifier" {
                        let raw_spec = node_text(spec, src).trim_start();
                        if raw_spec.starts_with("type ") {
                            continue;
                        }
                        let local = spec
                            .child_by_field_name("alias")
                            .or_else(|| spec.child_by_field_name("name"));
                        if let Some(id) = local {
                            let name = node_text(id, src).trim();
                            if !name.is_empty() {
                                symbols.push(name.to_string());
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

fn extract_ts_reexport_statement(node: Node<'_>, src: &[u8], out: &mut Vec<FileImport>) {
    let raw_stmt = node_text(node, src).trim_start();
    if raw_stmt.starts_with("export type ") || raw_stmt.starts_with("export type{") {
        return;
    }
    let Some(source_node) = node.child_by_field_name("source") else {
        return;
    };
    let source = unquote_import_string(node_text(source_node, src));
    if source.is_empty() {
        return;
    }
    let is_relative = is_ts_relative_specifier(&source);
    let mut symbols = Vec::new();
    let mut is_wildcard = false;

    let mut c = node.walk();
    for ch in node.children(&mut c) {
        match ch.kind() {
            "*" | "namespace_export" => {
                is_wildcard = true;
            }
            "export_clause" => {
                let mut ec = ch.walk();
                for spec in ch.children(&mut ec) {
                    if spec.kind() == "export_specifier" {
                        let raw_spec = node_text(spec, src).trim_start();
                        if raw_spec.starts_with("type ") {
                            continue;
                        }
                        let exported = spec
                            .child_by_field_name("alias")
                            .or_else(|| spec.child_by_field_name("name"));
                        if let Some(id) = exported {
                            let name = node_text(id, src).trim();
                            if !name.is_empty() {
                                symbols.push(name.to_string());
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }

    out.push(FileImport {
        source,
        symbols,
        is_wildcard,
        is_relative,
    });
}

fn extract_ts_dynamic_import(node: Node<'_>, src: &[u8], out: &mut Vec<FileImport>) {
    let Some(args) = node.child_by_field_name("arguments") else {
        return;
    };
    let mut c = args.walk();
    for ch in args.children(&mut c) {
        if matches!(ch.kind(), "string" | "template_string") {
            let source = unquote_import_string(node_text(ch, src));
            if !source.is_empty() && !source.contains("${") {
                let is_relative = is_ts_relative_specifier(&source);
                out.push(FileImport {
                    source,
                    symbols: Vec::new(),
                    is_wildcard: true,
                    is_relative,
                });
            }
            break;
        }
    }
}

fn extract_rust_use_declaration(node: Node<'_>, src: &[u8], out: &mut Vec<FileImport>) {
    let Some(arg) = node.child_by_field_name("argument") else {
        return;
    };
    let mut symbols = Vec::new();
    let mut is_wildcard = false;
    let mut prefix_parts: Vec<String> = Vec::new();
    collect_rust_use_tree(arg, src, &mut prefix_parts, &mut symbols, &mut is_wildcard);

    let raw_arg = node_text(arg, src).trim().trim_start_matches("::");
    let root_seg = raw_arg
        .split("::")
        .next()
        .unwrap_or("")
        .trim()
        .trim_start_matches('{')
        .trim();
    let is_relative = matches!(root_seg, "crate" | "super" | "self");
    let source = if !root_seg.is_empty() {
        root_seg.to_string()
    } else {
        raw_arg.to_string()
    };
    if !source.is_empty() {
        out.push(FileImport {
            source,
            symbols,
            is_wildcard,
            is_relative,
        });
    }
}

fn collect_rust_use_tree(
    node: Node<'_>,
    src: &[u8],
    prefix: &mut Vec<String>,
    symbols: &mut Vec<String>,
    is_wildcard: &mut bool,
) {
    match node.kind() {
        "identifier" => {
            let name = node_text(node, src).trim();
            if !name.is_empty() && name != "self" && name != "_" {
                symbols.push(name.to_string());
            }
        }
        "self" => {
            if let Some(last) = prefix.last()
                && !matches!(last.as_str(), "crate" | "super" | "self")
            {
                symbols.push(last.clone());
            }
        }
        "scoped_identifier" => {
            if let Some(name_node) = node.child_by_field_name("name") {
                let name = node_text(name_node, src).trim();
                if !name.is_empty() && name != "self" && name != "_" {
                    symbols.push(name.to_string());
                }
            }
        }
        "use_as_clause" => {
            if let Some(alias) = node.child_by_field_name("alias") {
                let name = node_text(alias, src).trim();
                if !name.is_empty() && name != "_" {
                    symbols.push(name.to_string());
                }
            }
        }
        "use_wildcard" => {
            *is_wildcard = true;
        }
        "scoped_use_list" => {
            let saved_len = prefix.len();
            if let Some(path) = node.child_by_field_name("path") {
                for seg in node_text(path, src).split("::") {
                    let s = seg.trim();
                    if !s.is_empty() {
                        prefix.push(s.to_string());
                    }
                }
            }
            if let Some(list) = node.child_by_field_name("list") {
                collect_rust_use_tree(list, src, prefix, symbols, is_wildcard);
            }
            prefix.truncate(saved_len);
        }
        "use_list" => {
            let mut c = node.walk();
            for ch in node.children(&mut c) {
                if !matches!(ch.kind(), "{" | "}" | ",") {
                    collect_rust_use_tree(ch, src, prefix, symbols, is_wildcard);
                }
            }
        }
        _ => {}
    }
}

fn extract_python_import(node: Node<'_>, src: &[u8], out: &mut Vec<FileImport>) {
    match node.kind() {
        "import_statement" => {
            let mut c = node.walk();
            for ch in node.children(&mut c) {
                match ch.kind() {
                    "dotted_name" => {
                        let source = node_text(ch, src).trim().to_string();
                        if let Some(top) = source.split('.').next()
                            && !top.is_empty()
                        {
                            out.push(FileImport {
                                source: source.clone(),
                                symbols: vec![top.to_string()],
                                is_wildcard: false,
                                is_relative: false,
                            });
                        }
                    }
                    "aliased_import" => {
                        let source = ch
                            .child_by_field_name("name")
                            .map(|n| node_text(n, src).trim().to_string())
                            .unwrap_or_default();
                        let alias = ch
                            .child_by_field_name("alias")
                            .map(|n| node_text(n, src).trim().to_string())
                            .unwrap_or_default();
                        if !source.is_empty() && !alias.is_empty() {
                            out.push(FileImport {
                                source,
                                symbols: vec![alias],
                                is_wildcard: false,
                                is_relative: false,
                            });
                        }
                    }
                    _ => {}
                }
            }
        }
        "import_from_statement" => {
            let mod_node = node.child_by_field_name("module_name");
            let source = mod_node
                .map(|n| node_text(n, src).trim().to_string())
                .unwrap_or_default();
            let mod_id = mod_node.map(|n| n.id());
            let is_relative = source.starts_with('.');
            let mut symbols = Vec::new();
            let mut is_wildcard = false;
            let mut c = node.walk();
            for ch in node.children(&mut c) {
                if Some(ch.id()) == mod_id {
                    continue;
                }
                match ch.kind() {
                    "wildcard_import" => {
                        is_wildcard = true;
                    }
                    "dotted_name" => {
                        let name = node_text(ch, src).trim();
                        if !name.is_empty() {
                            symbols.push(name.to_string());
                        }
                    }
                    "aliased_import" => {
                        if let Some(alias) = ch.child_by_field_name("alias") {
                            let name = node_text(alias, src).trim();
                            if !name.is_empty() {
                                symbols.push(name.to_string());
                            }
                        }
                    }
                    _ => {}
                }
            }
            if !source.is_empty() || is_relative {
                out.push(FileImport {
                    source,
                    symbols,
                    is_wildcard,
                    is_relative,
                });
            }
        }
        _ => {}
    }
}

fn extract_go_import_spec(node: Node<'_>, src: &[u8], out: &mut Vec<FileImport>) {
    let Some(path_node) = node.child_by_field_name("path") else {
        return;
    };
    let source = unquote_import_string(node_text(path_node, src));
    if source.is_empty() {
        return;
    }
    let mut is_wildcard = false;
    let mut symbols = Vec::new();
    if let Some(name_node) = node.child_by_field_name("name") {
        let alias = node_text(name_node, src).trim();
        if alias == "." {
            is_wildcard = true;
        } else if alias != "_" && !alias.is_empty() {
            symbols.push(alias.to_string());
        }
    } else if let Some(last) = source.rsplit('/').next()
        && !last.is_empty()
    {
        symbols.push(last.to_string());
    }
    out.push(FileImport {
        source,
        symbols,
        is_wildcard,
        is_relative: false,
    });
}
