// @scope.file core.scanner
// @hash sha256:5771b2461bf166f8
// @implements spec.architecture sha256:d279535e138ccd5f
// @implements spec.brownfield sha256:4e5b07c8e9446a1f
// @ref default adapter.zero sha256:74fe39c7e9468969
// Universal comment-directive scanner with literal/fence masking and custom tag prefixes.

use std::path::Path;

use crate::model::{
    BoundaryStyle, Diagnostic, DiagnosticCode, HashEntry, ImplementsLink, RefStyle, Reference,
    Scope, Severity, Span,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BacktickMode {
    None,
    GoRaw,
    TemplateJs,
}

#[derive(Debug, Clone, Copy)]
pub struct CommentSyntax {
    pub is_markdown: bool,
    pub slash_line: bool,
    pub slash_block: bool,
    pub hash_line: bool,
    pub dash_line: bool,
    pub html_block: bool,
    pub rust_raw_and_lifetimes: bool,
    pub backtick_mode: BacktickMode,
    pub triple_quotes: bool,
}

impl CommentSyntax {
    pub fn for_path(rel_path: &str) -> Self {
        let path = Path::new(rel_path);
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let file_name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();

        match ext.as_str() {
            "md" | "markdown" | "mdx" => Self {
                is_markdown: true,
                slash_line: false,
                slash_block: false,
                hash_line: false,
                dash_line: false,
                html_block: true,
                rust_raw_and_lifetimes: false,
                backtick_mode: BacktickMode::None,
                triple_quotes: false,
            },
            "rs" => Self {
                is_markdown: false,
                slash_line: true,
                slash_block: true,
                hash_line: false,
                dash_line: false,
                html_block: false,
                rust_raw_and_lifetimes: true,
                backtick_mode: BacktickMode::None,
                triple_quotes: false,
            },
            "ts" | "tsx" | "mts" | "cts" | "js" | "jsx" | "mjs" | "cjs" => Self {
                is_markdown: false,
                slash_line: true,
                slash_block: true,
                hash_line: false,
                dash_line: false,
                html_block: false,
                rust_raw_and_lifetimes: false,
                backtick_mode: BacktickMode::TemplateJs,
                triple_quotes: false,
            },
            "go" => Self {
                is_markdown: false,
                slash_line: true,
                slash_block: true,
                hash_line: false,
                dash_line: false,
                html_block: false,
                rust_raw_and_lifetimes: false,
                backtick_mode: BacktickMode::GoRaw,
                triple_quotes: false,
            },
            "c" | "h" | "cpp" | "cc" | "cxx" | "hpp" | "hh" | "hxx" | "java" | "cs" | "zig"
            | "m" | "mm" | "proto" | "jsonc" => Self {
                is_markdown: false,
                slash_line: true,
                slash_block: true,
                hash_line: false,
                dash_line: false,
                html_block: false,
                rust_raw_and_lifetimes: false,
                backtick_mode: BacktickMode::None,
                triple_quotes: false,
            },
            "kt" | "kts" | "swift" | "scala" | "groovy" | "gradle" | "dart" => Self {
                is_markdown: false,
                slash_line: true,
                slash_block: true,
                hash_line: false,
                dash_line: false,
                html_block: false,
                rust_raw_and_lifetimes: false,
                backtick_mode: BacktickMode::None,
                triple_quotes: true,
            },
            "css" => Self {
                is_markdown: false,
                slash_line: false,
                slash_block: true,
                hash_line: false,
                dash_line: false,
                html_block: false,
                rust_raw_and_lifetimes: false,
                backtick_mode: BacktickMode::None,
                triple_quotes: false,
            },
            "scss" | "less" => Self {
                is_markdown: false,
                slash_line: true,
                slash_block: true,
                hash_line: false,
                dash_line: false,
                html_block: false,
                rust_raw_and_lifetimes: false,
                backtick_mode: BacktickMode::None,
                triple_quotes: false,
            },
            "py" | "pyi" | "pyw" => Self {
                is_markdown: false,
                slash_line: false,
                slash_block: false,
                hash_line: true,
                dash_line: false,
                html_block: false,
                rust_raw_and_lifetimes: false,
                backtick_mode: BacktickMode::None,
                triple_quotes: true,
            },
            "sh" | "bash" | "zsh" | "fish" | "rb" | "pl" | "pm" | "r" | "yml" | "yaml" | "toml"
            | "conf" | "ini" | "cfg" | "env" | "mk" | "cmake" | "nix" | "ex" | "exs" | "cr"
            | "nim" | "jl" => Self {
                is_markdown: false,
                slash_line: false,
                slash_block: false,
                hash_line: true,
                dash_line: false,
                html_block: false,
                rust_raw_and_lifetimes: false,
                backtick_mode: BacktickMode::None,
                triple_quotes: true,
            },
            "tf" | "tfvars" | "hcl" => Self {
                is_markdown: false,
                slash_line: true,
                slash_block: true,
                hash_line: true,
                dash_line: false,
                html_block: false,
                rust_raw_and_lifetimes: false,
                backtick_mode: BacktickMode::None,
                triple_quotes: false,
            },
            "sql" => Self {
                is_markdown: false,
                slash_line: false,
                slash_block: true,
                hash_line: false,
                dash_line: true,
                html_block: false,
                rust_raw_and_lifetimes: false,
                backtick_mode: BacktickMode::None,
                triple_quotes: false,
            },
            "lua" | "hs" | "lhs" | "elm" | "ada" | "adb" | "ads" | "vhdl" | "vhd" => Self {
                is_markdown: false,
                slash_line: false,
                slash_block: false,
                hash_line: false,
                dash_line: true,
                html_block: false,
                rust_raw_and_lifetimes: false,
                backtick_mode: BacktickMode::None,
                triple_quotes: false,
            },
            "html" | "htm" | "xml" | "xhtml" | "svg" => Self {
                is_markdown: false,
                slash_line: false,
                slash_block: false,
                hash_line: false,
                dash_line: false,
                html_block: true,
                rust_raw_and_lifetimes: false,
                backtick_mode: BacktickMode::None,
                triple_quotes: false,
            },
            "" if matches!(
                file_name.as_str(),
                "makefile" | "dockerfile" | "containerfile" | "justfile"
            ) =>
            {
                Self {
                    is_markdown: false,
                    slash_line: false,
                    slash_block: false,
                    hash_line: true,
                    dash_line: false,
                    html_block: false,
                    rust_raw_and_lifetimes: false,
                    backtick_mode: BacktickMode::None,
                    triple_quotes: false,
                }
            }
            _ => Self {
                is_markdown: false,
                slash_line: true,
                slash_block: true,
                hash_line: true,
                dash_line: true,
                html_block: true,
                rust_raw_and_lifetimes: false,
                backtick_mode: BacktickMode::TemplateJs,
                triple_quotes: true,
            },
        }
    }
}

pub fn is_rust_lifetime_quote(bytes: &[u8], quote_idx: usize) -> bool {
    if quote_idx + 1 >= bytes.len() {
        return true;
    }
    let next = bytes[quote_idx + 1];
    if next == b'\'' || next == b'\n' || next == b'\r' {
        return true;
    }
    if next == b'\\' {
        let mut j = quote_idx + 2;
        while j < bytes.len() && j <= quote_idx + 12 && bytes[j] != b'\n' && bytes[j] != b'\r' {
            if bytes[j] == b'\'' {
                return false;
            }
            j += 1;
        }
        return true;
    }
    let ch_len = if next < 0x80 {
        1
    } else if next & 0xE0 == 0xC0 {
        2
    } else if next & 0xF0 == 0xE0 {
        3
    } else {
        4
    };
    bytes.get(quote_idx + 1 + ch_len) != Some(&b'\'')
}

pub fn try_consume_rust_raw_string(bytes: &[u8], start: usize) -> Option<usize> {
    let r_pos = if bytes[start] == b'r' {
        start
    } else if (bytes[start] == b'b' || bytes[start] == b'c')
        && start + 1 < bytes.len()
        && bytes[start + 1] == b'r'
    {
        start + 1
    } else {
        return None;
    };
    if start > 0
        && (bytes[start - 1].is_ascii_alphanumeric()
            || bytes[start - 1] == b'_'
            || bytes[start - 1] == b'\'')
    {
        return None;
    }
    let mut hashes = 0usize;
    let mut j = r_pos + 1;
    while j < bytes.len() && bytes[j] == b'#' {
        hashes += 1;
        j += 1;
    }
    if j >= bytes.len() || bytes[j] != b'"' {
        return None;
    }
    j += 1;
    while j < bytes.len() {
        if bytes[j] == b'"' {
            let mut k = 0usize;
            while j + 1 + k < bytes.len() && k < hashes && bytes[j + 1 + k] == b'#' {
                k += 1;
            }
            if k == hashes {
                return Some(j + 1 + hashes);
            }
        }
        j += 1;
    }
    Some(bytes.len())
}

pub fn consume_template_literal(bytes: &[u8], start: usize, mode: BacktickMode) -> usize {
    if mode == BacktickMode::GoRaw {
        let mut i = start + 1;
        while i < bytes.len() {
            if bytes[i] == b'`' {
                return i + 1;
            }
            i += 1;
        }
        return bytes.len();
    }

    let mut i = start + 1;
    while i < bytes.len() {
        if bytes[i] == b'\\' {
            i = (i + 2).min(bytes.len());
            continue;
        }
        if bytes[i] == b'`' {
            return i + 1;
        }
        if bytes[i] == b'$' && i + 1 < bytes.len() && bytes[i + 1] == b'{' {
            i += 2;
            let mut depth = 1usize;
            while i < bytes.len() && depth > 0 {
                if bytes[i] == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
                    i += 2;
                    while i + 1 < bytes.len() {
                        if bytes[i] == b'*' && bytes[i + 1] == b'/' {
                            i += 2;
                            break;
                        }
                        i += 1;
                    }
                    continue;
                }
                if bytes[i] == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
                    while i < bytes.len() && bytes[i] != b'\n' {
                        i += 1;
                    }
                    continue;
                }
                if bytes[i] == b'\'' || bytes[i] == b'"' {
                    let q = bytes[i];
                    i += 1;
                    while i < bytes.len() && bytes[i] != b'\n' {
                        if bytes[i] == b'\\' {
                            i = (i + 2).min(bytes.len());
                            continue;
                        }
                        if bytes[i] == q {
                            i += 1;
                            break;
                        }
                        i += 1;
                    }
                    continue;
                }
                if bytes[i] == b'`' {
                    i = consume_template_literal(bytes, i, mode);
                    continue;
                }
                if bytes[i] == b'{' {
                    depth += 1;
                } else if bytes[i] == b'}' {
                    depth -= 1;
                }
                i += 1;
            }
            continue;
        }
        i += 1;
    }
    bytes.len()
}

pub struct InlineCommentHit<'a> {
    pub idx: usize,
    pub marker: &'static str,
    pub body: &'a str,
    pub suffix: &'static str,
    pub opens_block: Option<&'static str>,
}

pub fn scan_code_line_for_comment<'a>(
    line: &'a str,
    line_orig_start_byte: usize,
    literal_ranges: &[(usize, usize)],
    syntax: CommentSyntax,
) -> Option<InlineCommentHit<'a>> {
    let bytes = line.as_bytes();
    let mut i = 0usize;

    while i < bytes.len() {
        if byte_is_masked(line_orig_start_byte + i, literal_ranges, true) {
            i += 1;
            continue;
        }
        if syntax.rust_raw_and_lifetimes
            && matches!(bytes[i], b'r' | b'b' | b'c')
            && let Some(next_i) = try_consume_rust_raw_string(bytes, i)
        {
            i = next_i;
            continue;
        }
        if bytes[i] == b'"' {
            if syntax.triple_quotes && i + 2 < bytes.len() && &bytes[i..i + 3] == b"\"\"\"" {
                i += 3;
                let mut closed = false;
                while i + 2 < bytes.len() {
                    if bytes[i] == b'\\' {
                        i = (i + 2).min(bytes.len());
                        continue;
                    }
                    if &bytes[i..i + 3] == b"\"\"\"" {
                        i += 3;
                        closed = true;
                        break;
                    }
                    i += 1;
                }
                if !closed {
                    return None;
                }
                continue;
            }
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' {
                    i = (i + 2).min(bytes.len());
                    continue;
                }
                if bytes[i] == b'"' {
                    i += 1;
                    break;
                }
                i += 1;
            }
            continue;
        }
        if bytes[i] == b'\'' {
            if syntax.rust_raw_and_lifetimes && is_rust_lifetime_quote(bytes, i) {
                i += 1;
                continue;
            }
            if syntax.triple_quotes && i + 2 < bytes.len() && &bytes[i..i + 3] == b"'''" {
                i += 3;
                let mut closed = false;
                while i + 2 < bytes.len() {
                    if bytes[i] == b'\\' {
                        i = (i + 2).min(bytes.len());
                        continue;
                    }
                    if &bytes[i..i + 3] == b"'''" {
                        i += 3;
                        closed = true;
                        break;
                    }
                    i += 1;
                }
                if !closed {
                    return None;
                }
                continue;
            }
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' {
                    i = (i + 2).min(bytes.len());
                    continue;
                }
                if bytes[i] == b'\'' {
                    i += 1;
                    break;
                }
                i += 1;
            }
            continue;
        }
        if syntax.backtick_mode != BacktickMode::None && bytes[i] == b'`' {
            i = consume_template_literal(bytes, i, syntax.backtick_mode);
            continue;
        }

        if syntax.slash_block && bytes[i] == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            let rest = &line[i + 2..];
            if let Some(end_rel) = rest.find("*/") {
                let after = &rest[end_rel + 2..];
                if after.trim().is_empty() {
                    let body = rest[..end_rel]
                        .strip_prefix('*')
                        .unwrap_or(&rest[..end_rel]);
                    return Some(InlineCommentHit {
                        idx: i,
                        marker: "/*",
                        body,
                        suffix: " */",
                        opens_block: None,
                    });
                }
                i = i + 2 + end_rel + 2;
                continue;
            }
            return Some(InlineCommentHit {
                idx: i,
                marker: "/*",
                body: rest.strip_prefix('*').unwrap_or(rest),
                suffix: "",
                opens_block: Some("*/"),
            });
        }
        if syntax.html_block && i + 3 < bytes.len() && &bytes[i..i + 4] == b"<!--" {
            let rest = &line[i + 4..];
            if let Some(end_rel) = rest.find("-->") {
                let after = &rest[end_rel + 3..];
                if after.trim().is_empty() {
                    return Some(InlineCommentHit {
                        idx: i,
                        marker: "<!--",
                        body: &rest[..end_rel],
                        suffix: " -->",
                        opens_block: None,
                    });
                }
                i = i + 4 + end_rel + 3;
                continue;
            }
            return Some(InlineCommentHit {
                idx: i,
                marker: "<!--",
                body: rest,
                suffix: "",
                opens_block: Some("-->"),
            });
        }
        if syntax.slash_line && bytes[i] == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            return Some(InlineCommentHit {
                idx: i,
                marker: "//",
                body: &line[i + 2..],
                suffix: "",
                opens_block: None,
            });
        }
        if syntax.hash_line && bytes[i] == b'#' {
            if i + 1 < bytes.len() && bytes[i + 1] == b'[' {
                i += 1;
                continue;
            }
            return Some(InlineCommentHit {
                idx: i,
                marker: "#",
                body: &line[i + 1..],
                suffix: "",
                opens_block: None,
            });
        }
        if syntax.dash_line
            && bytes[i] == b'-'
            && i + 1 < bytes.len()
            && bytes[i + 1] == b'-'
            && !(i + 2 < bytes.len() && bytes[i + 2] == b'>')
        {
            return Some(InlineCommentHit {
                idx: i,
                marker: "--",
                body: &line[i + 2..],
                suffix: "",
                opens_block: None,
            });
        }
        i += 1;
    }
    None
}

#[derive(Debug, Clone)]
pub struct LineSlice<'a> {
    pub line_no: usize, // 1-based
    pub start_byte: usize,
    pub end_byte: usize,
    pub text: &'a str,
}

#[derive(Debug, Default)]
pub struct FileScanResult {
    pub ignore_file: bool,
    pub ignored_lines: Vec<usize>,
    pub ignored_calls: Vec<(usize, String)>,
    pub scopes: Vec<Scope>,
    pub references: Vec<Reference>,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug, Clone)]
struct ParsedComment {
    prefix: String,
    suffix: String,
    body: String,
    is_inline_after_code: bool,
}

pub fn split_lines_with_offsets(source: &str) -> Vec<LineSlice<'_>> {
    let mut lines = Vec::new();
    let bytes = source.as_bytes();
    let mut start = 0usize;
    let mut line_no = 1usize;

    for (i, &b) in bytes.iter().enumerate() {
        if b == b'\n' {
            let mut text_end = i;
            if text_end > start && bytes[text_end - 1] == b'\r' {
                text_end -= 1;
            }
            lines.push(LineSlice {
                line_no,
                start_byte: start,
                end_byte: i + 1,
                text: &source[start..text_end],
            });
            start = i + 1;
            line_no += 1;
        }
    }

    if start < source.len() {
        let mut text_end = source.len();
        if text_end > start && bytes[text_end - 1] == b'\r' {
            text_end -= 1;
        }
        lines.push(LineSlice {
            line_no,
            start_byte: start,
            end_byte: source.len(),
            text: &source[start..text_end],
        });
    }

    lines
}

fn parse_comment_line(
    line: &str,
    line_no: usize,
    line_start_byte: usize,
    syntax: CommentSyntax,
    literal_ranges: &[(usize, usize)],
    tag_prefix: &str,
    in_block_comment: &mut Option<(&'static str, String)>,
) -> Option<ParsedComment> {
    let (line_clean, bom_shift) = if line_no == 1 {
        if let Some(stripped) = line.strip_prefix('\u{feff}') {
            (stripped, line.len() - stripped.len())
        } else {
            (line, 0)
        }
    } else {
        (line, 0)
    };
    let trimmed_start = line_clean.trim_start();
    let indent_len = line_clean.len() - trimmed_start.len();
    let indent = &line_clean[..indent_len];

    let pfx = if tag_prefix.is_empty() {
        "@"
    } else {
        tag_prefix
    };

    // Inside multi-line /* ... */ or <!-- ... -->
    if let Some((end_delim, block_indent)) = in_block_comment.clone() {
        if let Some(end_idx) = trimmed_start.find(end_delim) {
            let before = trimmed_start[..end_idx].trim();
            let after_close = &trimmed_start[end_idx + end_delim.len()..];
            let cleaned = if end_delim == "*/" {
                before
                    .strip_prefix('*')
                    .map(str::trim_start)
                    .unwrap_or(before)
            } else {
                before
            };
            *in_block_comment = None;
            if after_close.trim().is_empty() || cleaned.starts_with(pfx) {
                let (prefix, suffix) = if end_delim == "*/" {
                    (format!("{block_indent}/*"), " */".to_string())
                } else {
                    (format!("{block_indent}<!--"), " -->".to_string())
                };
                return Some(ParsedComment {
                    prefix,
                    suffix,
                    body: cleaned.to_string(),
                    is_inline_after_code: false,
                });
            }
            let code_offset = indent_len + end_idx + end_delim.len();
            if let Some(hit) = scan_code_line_for_comment(
                &line_clean[code_offset..],
                line_start_byte + bom_shift + code_offset,
                literal_ranges,
                syntax,
            ) {
                if let Some(delim) = hit.opens_block {
                    *in_block_comment = Some((delim, indent.to_string()));
                }
                let body = hit.body.trim();
                if body.starts_with(pfx) {
                    return Some(ParsedComment {
                        prefix: hit.marker.to_string(),
                        suffix: hit.suffix.to_string(),
                        body: body.to_string(),
                        is_inline_after_code: true,
                    });
                }
            }
            return None;
        } else if end_delim == "*/" {
            if let Some(after_star) = trimmed_start.strip_prefix('*') {
                let body = after_star
                    .strip_prefix(' ')
                    .unwrap_or(after_star)
                    .trim_end();
                return Some(ParsedComment {
                    prefix: format!("{indent}*"),
                    suffix: String::new(),
                    body: body.to_string(),
                    is_inline_after_code: false,
                });
            }
            return Some(ParsedComment {
                prefix: indent.to_string(),
                suffix: String::new(),
                body: trimmed_start.trim_end().to_string(),
                is_inline_after_code: false,
            });
        } else {
            return Some(ParsedComment {
                prefix: indent.to_string(),
                suffix: String::new(),
                body: trimmed_start.trim_end().to_string(),
                is_inline_after_code: false,
            });
        }
    }

    // HTML comment <!-- ... -->
    if syntax.html_block
        && let Some(rest) = trimmed_start.strip_prefix("<!--")
    {
        if let Some(end_idx) = rest.find("-->") {
            if rest[end_idx + 3..].trim().is_empty() || syntax.is_markdown {
                let body = rest[..end_idx].trim();
                return Some(ParsedComment {
                    prefix: format!("{indent}<!--"),
                    suffix: " -->".to_string(),
                    body: body.to_string(),
                    is_inline_after_code: false,
                });
            }
        } else {
            *in_block_comment = Some(("-->", indent.to_string()));
            return Some(ParsedComment {
                prefix: indent.to_string(),
                suffix: String::new(),
                body: rest.trim().to_string(),
                is_inline_after_code: false,
            });
        }
    }

    if syntax.is_markdown {
        return None;
    }

    // C-style block comment /* ... */
    if syntax.slash_block
        && let Some(rest) = trimmed_start.strip_prefix("/*")
    {
        if let Some(end_idx) = rest.find("*/") {
            if rest[end_idx + 2..].trim().is_empty() {
                let inner = &rest[..end_idx];
                let body = inner.strip_prefix('*').unwrap_or(inner).trim();
                return Some(ParsedComment {
                    prefix: format!("{indent}/*"),
                    suffix: " */".to_string(),
                    body: body.to_string(),
                    is_inline_after_code: false,
                });
            }
        } else {
            *in_block_comment = Some(("*/", indent.to_string()));
            let rest_clean = rest.strip_prefix('*').unwrap_or(rest);
            return Some(ParsedComment {
                prefix: format!("{indent} *"),
                suffix: String::new(),
                body: rest_clean.trim().to_string(),
                is_inline_after_code: false,
            });
        }
    }

    // Single-line // (including /// and //!)
    if syntax.slash_line && trimmed_start.starts_with("//") {
        let marker = if trimmed_start.starts_with("///") {
            "///"
        } else if trimmed_start.starts_with("//!") {
            "//!"
        } else {
            "//"
        };
        let rest = &trimmed_start[marker.len()..];
        let body = rest.strip_prefix(' ').unwrap_or(rest).trim_end();
        return Some(ParsedComment {
            prefix: format!("{indent}{marker}"),
            suffix: String::new(),
            body: body.to_string(),
            is_inline_after_code: false,
        });
    }

    // Single-line # (avoiding Rust attributes #[ / #![ and line-1 shebang #!)
    if syntax.hash_line
        && let Some(rest) = trimmed_start.strip_prefix('#')
        && !(line_no == 1 && rest.starts_with('!'))
        && !rest.starts_with('[')
        && !rest.starts_with("![")
    {
        let body = rest.strip_prefix(' ').unwrap_or(rest).trim_end();
        return Some(ParsedComment {
            prefix: format!("{indent}#"),
            suffix: String::new(),
            body: body.to_string(),
            is_inline_after_code: false,
        });
    }

    // Single-line -- (SQL, Lua, Haskell, Ada)
    if syntax.dash_line
        && let Some(rest) = trimmed_start.strip_prefix("--")
        && !rest.starts_with('>')
    {
        let body = rest.strip_prefix(' ').unwrap_or(rest).trim_end();
        return Some(ParsedComment {
            prefix: format!("{indent}--"),
            suffix: String::new(),
            body: body.to_string(),
            is_inline_after_code: false,
        });
    }

    // Trailing inline comment or unclosed block comment on a code line
    let may_have_block = (syntax.slash_block && line_clean.contains("/*"))
        || (syntax.html_block && line_clean.contains("<!--"));
    if (line_clean.contains(pfx) || may_have_block)
        && let Some(hit) = scan_code_line_for_comment(
            line_clean,
            line_start_byte + bom_shift,
            literal_ranges,
            syntax,
        )
    {
        if let Some(delim) = hit.opens_block {
            *in_block_comment = Some((delim, indent.to_string()));
        }
        let body = hit.body.trim();
        if body.starts_with(pfx) {
            return Some(ParsedComment {
                prefix: hit.marker.to_string(),
                suffix: hit.suffix.to_string(),
                body: body.to_string(),
                is_inline_after_code: true,
            });
        }
    }

    None
}

#[derive(Debug)]
struct OpenScope {
    scope: Scope,
    in_header: bool,
    intent_lines: Vec<String>,
}

#[derive(Debug)]
struct OpenRef {
    reference: Reference,
    intent_lines: Vec<String>,
    awaiting_code_line: bool,
}

pub fn scan_file(rel_path: &str, source: &str) -> FileScanResult {
    let syntax = CommentSyntax::for_path(rel_path);
    let ranges = if syntax.is_markdown {
        crate::adapter::zero::extract_markdown_fence_ranges(source)
    } else {
        crate::adapter::zero::extract_zero_multiline_string_ranges_for_path(rel_path, source)
    };
    scan_file_with_options(rel_path, source, &ranges, "@")
}

pub fn covering_mask_end(
    byte_pos: usize,
    literal_ranges: &[(usize, usize)],
    inclusive_start: bool,
) -> Option<usize> {
    let idx = literal_ranges.partition_point(|&(s, _)| {
        if inclusive_start {
            s <= byte_pos
        } else {
            s < byte_pos
        }
    });
    if idx > 0 && byte_pos < literal_ranges[idx - 1].1 {
        Some(literal_ranges[idx - 1].1)
    } else {
        None
    }
}

pub fn byte_is_masked(
    byte_pos: usize,
    literal_ranges: &[(usize, usize)],
    inclusive_start: bool,
) -> bool {
    covering_mask_end(byte_pos, literal_ranges, inclusive_start).is_some()
}

fn strip_ref_ignore_reason(s: &str) -> &str {
    let bytes = s.as_bytes();
    for i in 0..bytes.len() {
        if bytes[i] == b':' {
            let prev_colon = i > 0 && bytes[i - 1] == b':';
            let next_colon = i + 1 < bytes.len() && bytes[i + 1] == b':';
            if !prev_colon && !next_colon {
                return &s[..i];
            }
        }
    }
    s
}

fn strip_directive<'a>(trimmed: &'a str, tag_prefix: &str, name: &str) -> Option<&'a str> {
    let pfx = if tag_prefix.is_empty() {
        "@"
    } else {
        tag_prefix
    };
    let after_pfx = trimmed.strip_prefix(pfx)?;
    let rest = after_pfx.strip_prefix(name)?;
    if rest.is_empty() || rest.starts_with(char::is_whitespace) {
        Some(rest)
    } else {
        None
    }
}

pub fn scan_file_with_options(
    rel_path: &str,
    source: &str,
    literal_ranges: &[(usize, usize)],
    tag_prefix: &str,
) -> FileScanResult {
    let lines = split_lines_with_offsets(source);
    scan_file_with_lines(rel_path, source.len(), &lines, literal_ranges, tag_prefix)
}

pub fn scan_file_with_lines(
    rel_path: &str,
    eof_byte: usize,
    lines: &[LineSlice<'_>],
    literal_ranges: &[(usize, usize)],
    tag_prefix: &str,
) -> FileScanResult {
    let mut result = FileScanResult::default();
    let syntax = CommentSyntax::for_path(rel_path);
    let is_markdown = syntax.is_markdown;

    let mut in_block_comment: Option<(&'static str, String)> = None;
    let mut explicit_stack: Vec<OpenScope> = Vec::new();
    let mut pending_header_scope: Option<OpenScope> = None;
    let mut file_scopes: Vec<OpenScope> = Vec::new();

    let mut open_wrapped_ref: Option<OpenRef> = None;
    let mut pending_leading_ref: Option<OpenRef> = None;

    let pfx = if tag_prefix.is_empty() {
        "@"
    } else {
        tag_prefix
    };

    for slice in lines {
        // Skip lines inside a multiline string literal or Markdown fenced code block,
        // while still scanning code/comments after a multiline literal closes mid-line.
        let parsed_comment = if in_block_comment.is_none()
            && let Some(mask_end) = covering_mask_end(slice.start_byte, literal_ranges, is_markdown)
        {
            let line_end_byte = slice.start_byte + slice.text.len();
            if is_markdown || mask_end >= line_end_byte {
                None
            } else {
                let rel = mask_end - slice.start_byte;
                if slice.text.is_char_boundary(rel)
                    && let Some(hit) = scan_code_line_for_comment(
                        &slice.text[rel..],
                        mask_end,
                        literal_ranges,
                        syntax,
                    )
                {
                    if let Some(delim) = hit.opens_block {
                        let indent = slice
                            .text
                            .chars()
                            .take_while(|c| *c == ' ' || *c == '\t')
                            .collect();
                        in_block_comment = Some((delim, indent));
                    }
                    let body = hit.body.trim();
                    if body.starts_with(pfx) {
                        Some(ParsedComment {
                            prefix: hit.marker.to_string(),
                            suffix: hit.suffix.to_string(),
                            body: body.to_string(),
                            is_inline_after_code: true,
                        })
                    } else {
                        None
                    }
                } else {
                    None
                }
            }
        } else {
            parse_comment_line(
                slice.text,
                slice.line_no,
                slice.start_byte,
                syntax,
                literal_ranges,
                tag_prefix,
                &mut in_block_comment,
            )
        };

        if let Some(comment) = parsed_comment {
            let trimmed = comment.body.trim();

            // 1. Handle inline `@ref` on a code line: first close any header/leading states on this code line
            if comment.is_inline_after_code {
                if let Some(mut hs) = pending_header_scope.take() {
                    hs.in_header = false;
                    hs.scope.intent = clean_intent_lines(&hs.intent_lines);
                    result.scopes.push(hs.scope);
                }
                for fs in &mut file_scopes {
                    fs.in_header = false;
                }
                for es in &mut explicit_stack {
                    es.in_header = false;
                }
                if let Some(mut lr) = pending_leading_ref.take() {
                    lr.reference.span.end_line = slice.line_no;
                    lr.reference.span.end_byte = slice.end_byte;
                    lr.reference.intent = clean_intent_lines(&lr.intent_lines);
                    result.references.push(lr.reference);
                }
                if let Some(rest) = strip_directive(trimmed, tag_prefix, "ref.ignore") {
                    for sym in strip_ref_ignore_reason(rest)
                        .split([',', ' ', '\t'])
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                    {
                        result.ignored_calls.push((slice.line_no, sym.to_string()));
                    }
                    continue;
                }
                if let Some(rest) = strip_directive(trimmed, tag_prefix, "ref")
                    && let Some(r) = parse_ref_directive(
                        rest.trim(),
                        RefStyle::Inline,
                        rel_path,
                        slice,
                        current_enclosing_scope(&explicit_stack, &file_scopes),
                    )
                {
                    result.references.push(r);
                }
                continue;
            }

            // 2. Check top-level `@` directives
            if let Some(directive_rest) = strip_directive(trimmed, tag_prefix, "scope.begin") {
                flush_pending_header(&mut pending_header_scope, &mut result.scopes);
                flush_pending_leading_ref(&mut pending_leading_ref, &mut result.references);
                mark_headers_closed(&mut explicit_stack, &mut file_scopes);

                let (id, kind) = parse_scope_id_and_kind(directive_rest.trim(), is_markdown);
                if id.is_empty() {
                    result.diagnostics.push(Diagnostic {
                        severity: Severity::Error,
                        code: DiagnosticCode::ScopeUnclosed,
                        message: "@scope.begin missing scope identity".to_string(),
                        file: Some(rel_path.to_string()),
                        line: Some(slice.line_no),
                        scope_id: None,
                        hint: Some("Use `@scope.begin <scope_id>`".to_string()),
                    });
                } else {
                    explicit_stack.push(OpenScope {
                        scope: new_scope(
                            id,
                            kind,
                            BoundaryStyle::ExplicitBlock,
                            rel_path,
                            slice,
                            &comment,
                        ),
                        in_header: true,
                        intent_lines: Vec::new(),
                    });
                }
                continue;
            }

            if let Some(directive_rest) = strip_directive(trimmed, tag_prefix, "scope.end") {
                flush_pending_header(&mut pending_header_scope, &mut result.scopes);
                flush_pending_leading_ref(&mut pending_leading_ref, &mut result.references);

                let expected_id = directive_rest.trim();
                match explicit_stack.pop() {
                    Some(mut open) => {
                        if !expected_id.is_empty() && expected_id != open.scope.id {
                            result.diagnostics.push(Diagnostic {
                                severity: Severity::Error,
                                code: DiagnosticCode::ScopeEndMismatch,
                                message: format!(
                                    "@scope.end `{expected_id}` does not match open scope `{}` (started at line {})",
                                    open.scope.id, open.scope.span.start_line
                                ),
                                file: Some(rel_path.to_string()),
                                line: Some(slice.line_no),
                                scope_id: Some(open.scope.id.clone()),
                                hint: Some(format!("Change to `@scope.end {}` or `@scope.end`", open.scope.id)),
                            });
                        }
                        open.scope.span.end_line = slice.line_no;
                        open.scope.span.end_byte = slice.end_byte;
                        open.scope.intent = clean_intent_lines(&open.intent_lines);
                        result.scopes.push(open.scope);
                    }
                    None => {
                        result.diagnostics.push(Diagnostic {
                            severity: Severity::Error,
                            code: DiagnosticCode::ScopeEndMismatch,
                            message: "unmatched `@scope.end` without an open `@scope.begin`"
                                .to_string(),
                            file: Some(rel_path.to_string()),
                            line: Some(slice.line_no),
                            scope_id: None,
                            hint: None,
                        });
                    }
                }
                continue;
            }

            if let Some(directive_rest) = strip_directive(trimmed, tag_prefix, "scope.file") {
                flush_pending_header(&mut pending_header_scope, &mut result.scopes);
                flush_pending_leading_ref(&mut pending_leading_ref, &mut result.references);
                mark_headers_closed(&mut explicit_stack, &mut file_scopes);

                let (id, kind) = parse_scope_id_and_kind(directive_rest.trim(), true);
                let final_kind = if kind == "spec" && !is_markdown {
                    "module".to_string()
                } else {
                    kind
                };
                if id.is_empty() {
                    result.diagnostics.push(Diagnostic {
                        severity: Severity::Error,
                        code: DiagnosticCode::ScopeUnclosed,
                        message: "@scope.file missing scope identity".to_string(),
                        file: Some(rel_path.to_string()),
                        line: Some(slice.line_no),
                        scope_id: None,
                        hint: Some("Use `@scope.file <scope_id>`".to_string()),
                    });
                } else {
                    file_scopes.push(OpenScope {
                        scope: new_scope(
                            id,
                            final_kind,
                            BoundaryStyle::WholeFile,
                            rel_path,
                            slice,
                            &comment,
                        ),
                        in_header: true,
                        intent_lines: Vec::new(),
                    });
                }
                continue;
            }

            if strip_directive(trimmed, tag_prefix, "scope.ignore-file").is_some() {
                result.ignore_file = true;
                return result;
            }

            if strip_directive(trimmed, tag_prefix, "scope.ignore").is_some() {
                result.ignored_lines.push(slice.line_no);
                continue;
            }

            if let Some(directive_rest) = strip_directive(trimmed, tag_prefix, "scope") {
                flush_pending_header(&mut pending_header_scope, &mut result.scopes);
                flush_pending_leading_ref(&mut pending_leading_ref, &mut result.references);
                mark_headers_closed(&mut explicit_stack, &mut file_scopes);

                let (id, kind) = parse_scope_id_and_kind(directive_rest.trim(), is_markdown);
                if id.is_empty() {
                    result.diagnostics.push(Diagnostic {
                        severity: Severity::Error,
                        code: DiagnosticCode::HeaderScopeUnbound,
                        message: "@scope missing scope identity".to_string(),
                        file: Some(rel_path.to_string()),
                        line: Some(slice.line_no),
                        scope_id: None,
                        hint: Some("Use `@scope <scope_id>`".to_string()),
                    });
                } else {
                    pending_header_scope = Some(OpenScope {
                        scope: new_scope(
                            id,
                            kind,
                            BoundaryStyle::HeaderAttached,
                            rel_path,
                            slice,
                            &comment,
                        ),
                        in_header: true,
                        intent_lines: Vec::new(),
                    });
                }
                continue;
            }

            if let Some(directive_rest) = strip_directive(trimmed, tag_prefix, "ref.begin") {
                flush_pending_leading_ref(&mut pending_leading_ref, &mut result.references);
                mark_all_scope_headers_closed(
                    &mut pending_header_scope,
                    &mut explicit_stack,
                    &mut file_scopes,
                    &mut result.scopes,
                );
                if let Some(prev_r) = open_wrapped_ref.take() {
                    result.diagnostics.push(Diagnostic {
                        severity: Severity::Error,
                        code: DiagnosticCode::RefUnclosed,
                        message: format!(
                            "unclosed `@ref.begin {}` starting at line {}",
                            prev_r.reference.target, prev_r.reference.span.start_line
                        ),
                        file: Some(rel_path.to_string()),
                        line: Some(prev_r.reference.span.start_line),
                        scope_id: prev_r.reference.source_scope,
                        hint: Some(
                            "Add a matching `@ref.end` comment before opening another `@ref.begin`"
                                .to_string(),
                        ),
                    });
                }

                let enclosing = current_enclosing_scope(&explicit_stack, &file_scopes);
                if let Some(r) = parse_ref_directive(
                    directive_rest.trim(),
                    RefStyle::Wrapped,
                    rel_path,
                    slice,
                    enclosing.clone(),
                ) {
                    open_wrapped_ref = Some(OpenRef {
                        reference: r,
                        intent_lines: Vec::new(),
                        awaiting_code_line: false,
                    });
                } else {
                    result.diagnostics.push(Diagnostic {
                        severity: Severity::Error,
                        code: DiagnosticCode::RefUnclosed,
                        message: "`@ref.begin` is missing a target Scope ID".to_string(),
                        file: Some(rel_path.to_string()),
                        line: Some(slice.line_no),
                        scope_id: enclosing,
                        hint: Some("Specify `@ref.begin <target_scope> <hash>`".to_string()),
                    });
                }
                continue;
            }

            if strip_directive(trimmed, tag_prefix, "ref.end").is_some() {
                flush_pending_leading_ref(&mut pending_leading_ref, &mut result.references);
                match open_wrapped_ref.take() {
                    Some(mut open_r) => {
                        open_r.reference.span.end_line = slice.line_no;
                        open_r.reference.span.end_byte = slice.end_byte;
                        open_r.reference.intent = clean_intent_lines(&open_r.intent_lines);
                        result.references.push(open_r.reference);
                    }
                    None => {
                        result.diagnostics.push(Diagnostic {
                            severity: Severity::Error,
                            code: DiagnosticCode::RefUnclosed,
                            message: "unmatched `@ref.end` without an open `@ref.begin`"
                                .to_string(),
                            file: Some(rel_path.to_string()),
                            line: Some(slice.line_no),
                            scope_id: None,
                            hint: None,
                        });
                    }
                }
                continue;
            }

            if let Some(directive_rest) = strip_directive(trimmed, tag_prefix, "ref.ignore") {
                if let Some(active) = active_header_scope_mut(
                    &mut pending_header_scope,
                    &mut explicit_stack,
                    &mut file_scopes,
                ) {
                    active.scope.header_end_line = slice.line_no;
                    if active.scope.boundary_style == BoundaryStyle::HeaderAttached {
                        active.scope.span.end_line = slice.line_no;
                        active.scope.span.end_byte = slice.end_byte;
                    }
                }
                for sym in strip_ref_ignore_reason(directive_rest)
                    .split([',', ' ', '\t'])
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    result.ignored_calls.push((slice.line_no, sym.to_string()));
                    if let Some(active) = active_header_or_enclosing_scope_mut(
                        &mut pending_header_scope,
                        &mut explicit_stack,
                        &mut file_scopes,
                    ) && !active.scope.ignored_calls.iter().any(|x| x == sym)
                    {
                        active.scope.ignored_calls.push(sym.to_string());
                    }
                }
                continue;
            }

            if let Some(directive_rest) = strip_directive(trimmed, tag_prefix, "ref") {
                flush_pending_leading_ref(&mut pending_leading_ref, &mut result.references);

                // If inside an active `@scope` header, keep the scope header open so grouped
                // header `@ref` declarations can coexist cleanly with Scope Intent & `@hash`!
                if let Some(active) = active_header_scope_mut(
                    &mut pending_header_scope,
                    &mut explicit_stack,
                    &mut file_scopes,
                ) {
                    active.scope.header_end_line = slice.line_no;
                    if active.scope.boundary_style == BoundaryStyle::HeaderAttached {
                        active.scope.span.end_line = slice.line_no;
                        active.scope.span.end_byte = slice.end_byte;
                    }
                    let scope_id = active.scope.id.clone();
                    if let Some(r) = parse_ref_directive(
                        directive_rest.trim(),
                        RefStyle::LeadingBlock,
                        rel_path,
                        slice,
                        Some(scope_id),
                    ) {
                        result.references.push(r);
                    }
                    continue;
                }

                let enclosing = current_enclosing_scope(&explicit_stack, &file_scopes);
                if let Some(r) = parse_ref_directive(
                    directive_rest.trim(),
                    RefStyle::LeadingBlock,
                    rel_path,
                    slice,
                    enclosing,
                ) {
                    let has_inline_intent = r.is_default || !r.intent.is_empty();
                    pending_leading_ref = Some(OpenRef {
                        reference: r,
                        intent_lines: Vec::new(),
                        awaiting_code_line: has_inline_intent,
                    });
                }
                continue;
            }

            // 3. Inside an open `@ref.begin` or `@ref` comment block?
            if let Some(open_r) = open_wrapped_ref.as_mut() {
                open_r.intent_lines.push(comment.body.clone());
                continue;
            }
            if let Some(lead_r) = pending_leading_ref.as_mut()
                && !lead_r.awaiting_code_line
            {
                lead_r.intent_lines.push(comment.body.clone());
                lead_r.reference.span.end_line = slice.line_no;
                lead_r.reference.span.end_byte = slice.end_byte;
                continue;
            }

            // 4. Inside an active Scope header (`@hash`, `@parent`, `@implements`, `@kind`, or Intent text)
            if let Some(active) = active_header_scope_mut(
                &mut pending_header_scope,
                &mut explicit_stack,
                &mut file_scopes,
            ) {
                active.scope.header_end_line = slice.line_no;
                if active.scope.boundary_style == BoundaryStyle::HeaderAttached {
                    active.scope.span.end_line = slice.line_no;
                    active.scope.span.end_byte = slice.end_byte;
                }

                if let Some(h_rest) = strip_directive(trimmed, tag_prefix, "hash") {
                    active.scope.declared_hash = Some(HashEntry {
                        raw: h_rest.trim().to_string(),
                        line: slice.line_no,
                    });
                    continue;
                }
                if let Some(p_rest) = strip_directive(trimmed, tag_prefix, "parent") {
                    let parent_id = p_rest.trim();
                    if !parent_id.is_empty() {
                        active.scope.explicit_parent = Some(parent_id.to_string());
                    }
                    continue;
                }
                if let Some(k_rest) = strip_directive(trimmed, tag_prefix, "kind") {
                    let k = k_rest.trim();
                    if !k.is_empty() {
                        active.scope.kind = k.to_string();
                    }
                    continue;
                }
                if let Some(imp_rest) = strip_directive(trimmed, tag_prefix, "implements") {
                    let mut parts = imp_rest.split_whitespace();
                    if let Some(target) = parts.next() {
                        let declared_hash = parts.next().map(|s| s.to_string());
                        active.scope.implements.push(ImplementsLink {
                            target: target.to_string(),
                            declared_hash,
                            line: slice.line_no,
                        });
                    }
                    continue;
                }

                active.intent_lines.push(comment.body.clone());
            }
        } else {
            // Non-comment line (code, blank line, or markdown prose)
            let is_blank = slice.text.trim().is_empty();

            if !is_blank {
                if let Some(mut hs) = pending_header_scope.take() {
                    hs.in_header = false;
                    hs.scope.intent = clean_intent_lines(&hs.intent_lines);
                    result.scopes.push(hs.scope);
                }
                mark_headers_closed(&mut explicit_stack, &mut file_scopes);

                if let Some(mut lr) = pending_leading_ref.take() {
                    lr.reference.span.end_line = slice.line_no;
                    lr.reference.span.end_byte = slice.end_byte;
                    lr.reference.intent = clean_intent_lines(&lr.intent_lines);
                    result.references.push(lr.reference);
                }
            } else {
                // Blank line: if pending_leading_ref was collecting comment lines, mark it ready for next code line
                if let Some(lr) = pending_leading_ref.as_mut() {
                    lr.awaiting_code_line = true;
                }
                // For header-attached scopes, a blank line between doc comment and `fn` ends the comment header
                if let Some(mut hs) = pending_header_scope.take() {
                    hs.in_header = false;
                    hs.scope.intent = clean_intent_lines(&hs.intent_lines);
                    result.scopes.push(hs.scope);
                }
                mark_headers_closed(&mut explicit_stack, &mut file_scopes);
            }
        }
    }

    // EOF cleanup
    flush_pending_header(&mut pending_header_scope, &mut result.scopes);
    flush_pending_leading_ref(&mut pending_leading_ref, &mut result.references);

    if let Some(open_r) = open_wrapped_ref.take() {
        result.diagnostics.push(Diagnostic {
            severity: Severity::Error,
            code: DiagnosticCode::RefUnclosed,
            message: format!(
                "unclosed `@ref.begin {}` starting at line {}",
                open_r.reference.target, open_r.reference.span.start_line
            ),
            file: Some(rel_path.to_string()),
            line: Some(open_r.reference.span.start_line),
            scope_id: open_r.reference.source_scope,
            hint: Some("Add a matching `@ref.end` comment".to_string()),
        });
    }

    let eof_line = lines.last().map(|l| l.line_no).unwrap_or(1);

    for mut fs in file_scopes {
        fs.scope.span.end_line = eof_line;
        fs.scope.span.end_byte = eof_byte;
        fs.scope.intent = clean_intent_lines(&fs.intent_lines);
        result.scopes.push(fs.scope);
    }

    while let Some(unclosed) = explicit_stack.pop() {
        result.diagnostics.push(Diagnostic {
            severity: Severity::Error,
            code: DiagnosticCode::ScopeUnclosed,
            message: format!(
                "unclosed `@scope.begin {}` starting at line {}",
                unclosed.scope.id, unclosed.scope.span.start_line
            ),
            file: Some(rel_path.to_string()),
            line: Some(unclosed.scope.span.start_line),
            scope_id: Some(unclosed.scope.id.clone()),
            hint: Some(format!(
                "Add `@scope.end {}` at the end of the scope",
                unclosed.scope.id
            )),
        });
    }

    // Sort scopes by start_line ascending, then span length descending (outer before inner)
    result.scopes.sort_by(|a, b| {
        a.span
            .start_line
            .cmp(&b.span.start_line)
            .then_with(|| b.span.end_line.cmp(&a.span.end_line))
    });

    // For Markdown scopes whose comment-header intent is empty, extract clean prose from body
    if is_markdown {
        populate_markdown_intents(&mut result.scopes, lines);
    }

    result
}

fn populate_markdown_intents(scopes: &mut [Scope], lines: &[LineSlice<'_>]) {
    let snapshot: Vec<(String, usize, usize)> = scopes
        .iter()
        .map(|s| (s.id.clone(), s.span.start_line, s.span.end_line))
        .collect();

    for scope in scopes.iter_mut() {
        if !scope.intent.trim().is_empty() {
            continue;
        }
        let mut prose = Vec::new();
        for l in lines {
            let past_end = if scope.boundary_style == BoundaryStyle::WholeFile {
                l.line_no > scope.span.end_line
            } else {
                l.line_no >= scope.span.end_line
            };
            if l.line_no <= scope.header_end_line || past_end {
                continue;
            }
            // Skip lines owned by nested child scopes
            let in_child = snapshot.iter().any(|(cid, cs, ce)| {
                cid != &scope.id
                    && *cs >= scope.span.start_line
                    && *ce <= scope.span.end_line
                    && l.line_no >= *cs
                    && l.line_no <= *ce
            });
            if in_child {
                continue;
            }
            let t = l.text.trim();
            if t.starts_with("<!--") && t.ends_with("-->") {
                continue;
            }
            prose.push(l.text.to_string());
        }
        scope.intent = clean_intent_lines(&prose);
    }
}

fn new_scope(
    id: String,
    kind: String,
    boundary_style: BoundaryStyle,
    rel_path: &str,
    slice: &LineSlice<'_>,
    comment: &ParsedComment,
) -> Scope {
    let (start_line, start_byte) = if boundary_style == BoundaryStyle::WholeFile {
        (1, 0)
    } else {
        (slice.line_no, slice.start_byte)
    };
    Scope {
        id,
        kind,
        boundary_style,
        span: Span {
            file: rel_path.to_string(),
            start_line,
            end_line: slice.line_no,
            start_byte,
            end_byte: slice.end_byte,
        },
        header_start_line: slice.line_no,
        header_end_line: slice.line_no,
        comment_prefix: comment.prefix.clone(),
        comment_suffix: comment.suffix.clone(),
        declared_hash: None,
        computed_hash: String::new(),
        intent: String::new(),
        explicit_parent: None,
        parent: None,
        children: Vec::new(),
        implements: Vec::new(),
        symbol_name: None,
        ignored_calls: Vec::new(),
    }
}

fn parse_scope_id_and_kind(rest: &str, is_markdown: bool) -> (String, String) {
    let mut parts = rest.split_whitespace();
    let mut id = String::new();
    let mut kind = if is_markdown {
        "spec".to_string()
    } else {
        "unit".to_string()
    };
    if let Some(first) = parts.next() {
        if let Some(k) = first.strip_prefix("kind=") {
            if !k.is_empty() {
                kind = k.to_string();
            }
        } else {
            id = first.to_string();
        }
    }
    for token in parts {
        if let Some(k) = token.strip_prefix("kind=")
            && !k.is_empty()
        {
            kind = k.to_string();
        }
    }
    (id, kind)
}

fn parse_ref_directive(
    rest: &str,
    style: RefStyle,
    rel_path: &str,
    slice: &LineSlice<'_>,
    source_scope: Option<String>,
) -> Option<Reference> {
    let mut remainder = rest.trim_start();
    let mut is_default = false;
    if let Some(after_def) = remainder.strip_prefix("default")
        && after_def.starts_with(char::is_whitespace)
    {
        is_default = true;
        remainder = after_def.trim_start();
    }

    let (raw_target, after_target) = split_first_token(remainder)?;
    let after_target = after_target.trim_start();

    // Check if `raw_target` already embeds `@version` (external dependency)
    let target_embeds_ver = {
        let rem = raw_target
            .split_once(':')
            .filter(|(p, _)| {
                matches!(
                    *p,
                    "ext" | "cargo" | "crate" | "pypi" | "pip" | "npm" | "go" | "pkg"
                )
            })
            .map(|(_, r)| r)
            .unwrap_or(raw_target);
        rem.rsplit_once('@')
            .is_some_and(|(pkg, ver)| !pkg.is_empty() && !ver.is_empty())
    };

    let (version_tok, tail_for_intent) = if target_embeds_ver {
        (None, after_target)
    } else if let Some((tok, rest_tail)) = split_first_token(after_target) {
        if matches!(tok, ":" | "-" | "--" | "—" | "|") || tok.starts_with(':') {
            (None, after_target)
        } else {
            (Some(tok), rest_tail.trim_start())
        }
    } else {
        (None, "")
    };

    let (target, declared_version, is_external, ecosystem) =
        parse_target_and_version(raw_target, version_tok);
    let inline_intent = parse_inline_intent_tail(tail_for_intent);

    Some(Reference {
        source_scope,
        target,
        declared_version,
        is_default,
        is_external,
        ecosystem,
        intent: inline_intent,
        style,
        span: Span {
            file: rel_path.to_string(),
            start_line: slice.line_no,
            end_line: slice.line_no,
            start_byte: slice.start_byte,
            end_byte: slice.end_byte,
        },
    })
}

fn split_first_token(s: &str) -> Option<(&str, &str)> {
    let trimmed = s.trim_start();
    if trimmed.is_empty() {
        return None;
    }
    match trimmed.find(char::is_whitespace) {
        Some(idx) => Some((&trimmed[..idx], &trimmed[idx..])),
        None => Some((trimmed, "")),
    }
}

fn parse_inline_intent_tail(tail: &str) -> String {
    let t = tail.trim();
    if t.is_empty() {
        return String::new();
    }
    for sep in [":", "—", "--", "-", "|"] {
        if let Some(rest) = t.strip_prefix(sep) {
            return rest.trim().to_string();
        }
    }
    String::new()
}

pub fn parse_target_and_version(
    raw_target: &str,
    explicit_version_token: Option<&str>,
) -> (String, Option<String>, bool, Option<String>) {
    // Check ecosystem prefix like `cargo:serde@1.0`, `pypi:pyjwt@2.9.0`, `ext:foo@1.0`
    let (eco, remainder) = if let Some((prefix, rem)) = raw_target.split_once(':') {
        if matches!(
            prefix,
            "ext" | "cargo" | "crate" | "pypi" | "pip" | "npm" | "go" | "pkg"
        ) {
            (Some(prefix.to_string()), rem)
        } else {
            (None, raw_target)
        }
    } else {
        (None, raw_target)
    };

    // Check `pkg@version` (handling scoped npm `@scope/pkg@version` via rsplit_once)
    if let Some((pkg_part, ver_part)) = remainder.rsplit_once('@')
        && !pkg_part.is_empty()
        && !ver_part.is_empty()
    {
        return (pkg_part.to_string(), Some(ver_part.to_string()), true, eco);
    }

    if eco.is_some() {
        return (
            remainder.to_string(),
            explicit_version_token.map(|s| s.to_string()),
            true,
            eco,
        );
    }

    (
        raw_target.to_string(),
        explicit_version_token.map(|s| s.to_string()),
        false,
        None,
    )
}

fn clean_intent_lines(lines: &[String]) -> String {
    let mut start = 0;
    let mut end = lines.len();
    while start < end && lines[start].trim().is_empty() {
        start += 1;
    }
    while end > start && lines[end - 1].trim().is_empty() {
        end -= 1;
    }
    if start >= end {
        return String::new();
    }

    let slice = &lines[start..end];
    let min_indent = slice
        .iter()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.len() - l.trim_start_matches([' ', '\t']).len())
        .min()
        .unwrap_or(0);

    slice
        .iter()
        .map(|l| {
            if l.trim().is_empty() {
                ""
            } else if l.len() >= min_indent {
                l[min_indent..].trim_end()
            } else {
                l.trim()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn flush_pending_header(pending: &mut Option<OpenScope>, out: &mut Vec<Scope>) {
    if let Some(mut hs) = pending.take() {
        hs.in_header = false;
        hs.scope.intent = clean_intent_lines(&hs.intent_lines);
        out.push(hs.scope);
    }
}

fn flush_pending_leading_ref(pending: &mut Option<OpenRef>, out: &mut Vec<Reference>) {
    if let Some(mut lr) = pending.take() {
        lr.reference.intent = clean_intent_lines(&lr.intent_lines);
        out.push(lr.reference);
    }
}

fn mark_headers_closed(explicit_stack: &mut [OpenScope], file_scopes: &mut [OpenScope]) {
    for es in explicit_stack {
        es.in_header = false;
    }
    for fs in file_scopes {
        fs.in_header = false;
    }
}

fn mark_all_scope_headers_closed(
    pending_header: &mut Option<OpenScope>,
    explicit_stack: &mut [OpenScope],
    file_scopes: &mut [OpenScope],
    out_scopes: &mut Vec<Scope>,
) {
    flush_pending_header(pending_header, out_scopes);
    mark_headers_closed(explicit_stack, file_scopes);
}

fn active_header_scope_mut<'a>(
    pending_header: &'a mut Option<OpenScope>,
    explicit_stack: &'a mut [OpenScope],
    file_scopes: &'a mut [OpenScope],
) -> Option<&'a mut OpenScope> {
    if let Some(hs) = pending_header.as_mut()
        && hs.in_header
    {
        return Some(hs);
    }
    if let Some(es) = explicit_stack.last_mut()
        && es.in_header
    {
        return Some(es);
    }
    if let Some(fs) = file_scopes.last_mut()
        && fs.in_header
    {
        return Some(fs);
    }
    None
}

fn active_header_or_enclosing_scope_mut<'a>(
    pending_header: &'a mut Option<OpenScope>,
    explicit_stack: &'a mut [OpenScope],
    file_scopes: &'a mut [OpenScope],
) -> Option<&'a mut OpenScope> {
    if let Some(hs) = pending_header.as_mut() {
        return Some(hs);
    }
    if let Some(es) = explicit_stack.last_mut() {
        return Some(es);
    }
    file_scopes.last_mut()
}

fn current_enclosing_scope(
    explicit_stack: &[OpenScope],
    file_scopes: &[OpenScope],
) -> Option<String> {
    explicit_stack
        .last()
        .map(|s| s.scope.id.clone())
        .or_else(|| file_scopes.last().map(|s| s.scope.id.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scans_explicit_scope_and_refs_python() {
        let src = r#"# @scope.begin api.get_profile kind=fn
# @hash sha256:1122334455667788
# @implements spec.auth sha256:9988776655443322
#
# Purpose: Fetch user profile record.

def get_profile(token):
    # @ref auth.verify_token sha256:aabbccddeeff0011
    # Verify caller identity prior to loading user data.
    user = verify_token(token)
    # @ref default storage.load sha256:1234567890abcdef
    return load_profile(user)

# @scope.end
"#;
        let res = scan_file("src/api.py", src);
        assert!(res.diagnostics.is_empty());
        assert_eq!(res.scopes.len(), 1);
        let s = &res.scopes[0];
        assert_eq!(s.id, "api.get_profile");
        assert_eq!(s.kind, "fn");
        assert_eq!(s.intent, "Purpose: Fetch user profile record.");
        assert_eq!(s.implements.len(), 1);
        assert_eq!(s.implements[0].target, "spec.auth");
        assert_eq!(res.references.len(), 2);
        assert!(!res.references[0].is_default);
        assert_eq!(
            res.references[0].intent,
            "Verify caller identity prior to loading user data."
        );
        assert!(res.references[1].is_default);
    }

    #[test]
    fn ignores_rust_attributes_as_comments() {
        let src = r#"// @scope auth.claims
// Validated JWT claims payload.
#[derive(Debug, Clone)]
pub struct Claims {
    pub sub: String,
}
"#;
        let res = scan_file("src/auth.rs", src);
        assert_eq!(res.scopes.len(), 1);
        assert_eq!(res.scopes[0].header_end_line, 2);
    }
}
