// @scope.file adapter.zero
// @hash sha256:9da606db0724b706
// @implements spec.architecture sha256:3a03da38dcefa943
// @ref default core.scanner sha256:139042c896377dc3
// Language-agnostic `melao` fallback block resolver without Tree-sitter grammars.

use std::path::Path;

use crate::adapter::AdapterAnalysis;
use crate::scanner::{
    BacktickMode, CommentSyntax, LineSlice, consume_template_literal, is_rust_lifetime_quote,
    split_lines_with_offsets, try_consume_rust_raw_string,
};

pub fn analyze(_rel_path: &str, _source: &str) -> AdapterAnalysis {
    AdapterAnalysis {
        adapter_name: "zero",
        symbols: Vec::new(),
        calls: Vec::new(),
        diagnostics: Vec::new(),
        namespace: None,
    }
}

fn allows_colon_indent_block(rel_path: &str) -> bool {
    let ext = Path::new(rel_path)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    matches!(ext.as_str(), "" | "py" | "pyi" | "pyw" | "nim" | "gd")
}

/// Language-agnostic fallback block finder for header-attached `@scope` when Tree-sitter is disabled
/// or unavailable for a file extension.
pub fn fallback_block_end(source: &str, header_end_line: usize) -> Option<(usize, usize)> {
    fallback_block_end_for_path("", source, header_end_line)
}

pub fn fallback_block_end_for_path(
    rel_path: &str,
    source: &str,
    header_end_line: usize,
) -> Option<(usize, usize)> {
    let lines = split_lines_with_offsets(source);
    fallback_block_end_with_lines(rel_path, source, &lines, header_end_line)
}

pub fn fallback_block_end_with_lines(
    rel_path: &str,
    source: &str,
    lines: &[LineSlice<'_>],
    header_end_line: usize,
) -> Option<(usize, usize)> {
    let mut first_after = None;
    for (idx, l) in lines.iter().enumerate() {
        if l.line_no > header_end_line && !l.text.trim().is_empty() {
            first_after = Some(idx);
            break;
        }
    }
    let scan_from = first_after?;
    let syntax = CommentSyntax::for_path(rel_path);
    let (per_line_code, starts_in_literal) =
        tokenize_code_from_line(source, lines, scan_from, syntax, rel_path.is_empty());

    let idx = (scan_from..lines.len()).find(|&k| !per_line_code[k].trim().is_empty())?;
    let base_indent = indent_width(lines[idx].text);

    // Case 1: Indentation-delimited block (single-line or multi-line Python `def (...) -> T:` / `class ...:`)
    if allows_colon_indent_block(rel_path) {
        let mut sig_paren_depth: i32 = 0;
        let mut sig_brace_depth: i32 = 0;
        let mut colon_sig_end: Option<usize> = None;
        for (offset, k) in (idx..lines.len()).take(30).enumerate() {
            let clean_trimmed = per_line_code[k].trim_end();
            if clean_trimmed.is_empty() {
                continue;
            }
            for ch in clean_trimmed.chars() {
                match ch {
                    '(' | '[' => sig_paren_depth += 1,
                    ')' | ']' => sig_paren_depth = (sig_paren_depth - 1).max(0),
                    '{' => sig_brace_depth += 1,
                    '}' => sig_brace_depth = (sig_brace_depth - 1).max(0),
                    _ => {}
                }
            }
            if sig_paren_depth == 0 && sig_brace_depth == 0 && clean_trimmed.ends_with(':') {
                colon_sig_end = Some(idx + offset);
                break;
            }
            if sig_paren_depth == 0 && (sig_brace_depth > 0 || clean_trimmed.ends_with(';')) {
                break;
            }
        }

        if let Some(sig_end_idx) = colon_sig_end {
            let sig_indent = indent_width(lines[sig_end_idx].text).min(base_indent);
            let mut last_line_no = lines[sig_end_idx].line_no;
            let mut last_end_byte = lines[sig_end_idx].end_byte;
            for k in (sig_end_idx + 1)..lines.len() {
                if lines[k].text.trim().is_empty() {
                    continue;
                }
                if per_line_code[k].trim().is_empty() {
                    if indent_width(lines[k].text) > sig_indent {
                        last_line_no = lines[k].line_no;
                        last_end_byte = lines[k].end_byte;
                    }
                    continue;
                }
                if starts_in_literal[k] || indent_width(lines[k].text) > sig_indent {
                    last_line_no = lines[k].line_no;
                    last_end_byte = lines[k].end_byte;
                } else {
                    break;
                }
            }
            if last_line_no > lines[sig_end_idx].line_no {
                return Some((last_line_no, last_end_byte));
            }
        }
    }

    // Case 2: Brace-delimited or semicolon-terminated declaration
    let mut paren_depth: i32 = 0;
    let mut bracket_depth: i32 = 0;
    let mut top_brace_depth: i32 = 0;
    let mut saw_top_brace = false;

    for k in idx..lines.len() {
        let code = &per_line_code[k];
        for (byte_idx, ch) in code.char_indices() {
            match ch {
                '(' => paren_depth += 1,
                ')' => paren_depth = (paren_depth - 1).max(0),
                '[' => bracket_depth += 1,
                ']' => bracket_depth = (bracket_depth - 1).max(0),
                '{' if paren_depth == 0 && bracket_depth == 0 => {
                    top_brace_depth += 1;
                    saw_top_brace = true;
                }
                '}' if paren_depth == 0 && bracket_depth == 0 && top_brace_depth > 0 => {
                    top_brace_depth -= 1;
                    if top_brace_depth == 0 {
                        let rest = code[byte_idx + ch.len_utf8()..].trim();
                        if rest.is_empty() || rest == ";" {
                            return Some((lines[k].line_no, lines[k].end_byte));
                        }
                        // Closed a signature type literal (e.g. `Promise<{a: string}> {`), keep scanning
                        saw_top_brace = false;
                    }
                }
                _ => {}
            }
        }
        if !saw_top_brace
            && paren_depth == 0
            && bracket_depth == 0
            && code.trim_end().ends_with(';')
        {
            return Some((lines[k].line_no, lines[k].end_byte));
        }
        if !saw_top_brace && lines[k].line_no > lines[idx].line_no + 40 {
            break;
        }
    }

    None
}

fn indent_width(s: &str) -> usize {
    s.chars()
        .take_while(|c| c.is_whitespace())
        .map(|c| if c == '\t' { 4 } else { 1 })
        .sum()
}

fn tokenize_code_from_line(
    source: &str,
    lines: &[crate::scanner::LineSlice<'_>],
    start_line_idx: usize,
    syntax: CommentSyntax,
    universal_raw: bool,
) -> (Vec<String>, Vec<bool>) {
    let mut per_line = vec![String::new(); lines.len()];
    let mut starts_in_literal = vec![false; lines.len()];
    if start_line_idx >= lines.len() {
        return (per_line, starts_in_literal);
    }

    let bytes = source.as_bytes();
    let mut i = lines[start_line_idx].start_byte;
    let line_at = |pos: usize| -> usize {
        lines
            .partition_point(|l| l.end_byte <= pos)
            .min(lines.len() - 1)
    };
    let mark_literal =
        |per_line: &mut [String], starts_in_literal: &mut [bool], s: usize, e: usize| {
            if e <= s {
                return;
            }
            let l0 = line_at(s);
            let l1 = line_at(e - 1);
            for lk in l0..=l1 {
                per_line[lk].push('S');
                if lk > l0 {
                    starts_in_literal[lk] = true;
                }
            }
        };

    while i < bytes.len() {
        if syntax.slash_block && bytes[i] == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            i += 2;
            let mut closed = false;
            while i + 1 < bytes.len() {
                if bytes[i] == b'*' && bytes[i + 1] == b'/' {
                    i += 2;
                    closed = true;
                    break;
                }
                i += 1;
            }
            if !closed {
                break;
            }
            continue;
        }
        if syntax.html_block && i + 3 < bytes.len() && &bytes[i..i + 4] == b"<!--" {
            i += 4;
            let mut closed = false;
            while i + 2 < bytes.len() {
                if &bytes[i..i + 3] == b"-->" {
                    i += 3;
                    closed = true;
                    break;
                }
                i += 1;
            }
            if !closed {
                break;
            }
            continue;
        }
        if (syntax.slash_line && bytes[i] == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/')
            || (syntax.dash_line
                && bytes[i] == b'-'
                && i + 1 < bytes.len()
                && bytes[i + 1] == b'-'
                && !(i + 2 < bytes.len() && bytes[i + 2] == b'>'))
        {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if syntax.hash_line && bytes[i] == b'#' && !(i + 1 < bytes.len() && bytes[i + 1] == b'[') {
            let prev_is_r =
                universal_raw && i > 0 && (bytes[i - 1] == b'r' || bytes[i - 1] == b'#');
            if !prev_is_r {
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
                continue;
            }
        }

        if (syntax.rust_raw_and_lifetimes || universal_raw)
            && matches!(bytes[i], b'r' | b'b' | b'c')
            && let Some(end_i) = try_consume_rust_raw_string(bytes, i)
        {
            mark_literal(&mut per_line, &mut starts_in_literal, i, end_i);
            i = end_i;
            continue;
        }

        if syntax.triple_quotes
            && i + 2 < bytes.len()
            && ((bytes[i] == b'"' && bytes[i + 1] == b'"' && bytes[i + 2] == b'"')
                || (bytes[i] == b'\'' && bytes[i + 1] == b'\'' && bytes[i + 2] == b'\''))
        {
            let q = bytes[i];
            let start = i;
            i += 3;
            let mut closed = false;
            while i + 2 < bytes.len() {
                if bytes[i] == b'\\' {
                    i = (i + 2).min(bytes.len());
                    continue;
                }
                if bytes[i] == q && bytes[i + 1] == q && bytes[i + 2] == q {
                    i += 3;
                    closed = true;
                    break;
                }
                i += 1;
            }
            let end_i = if closed { i } else { bytes.len() };
            mark_literal(&mut per_line, &mut starts_in_literal, start, end_i);
            i = end_i;
            continue;
        }

        if syntax.backtick_mode != BacktickMode::None && bytes[i] == b'`' {
            let end_i = consume_template_literal(bytes, i, syntax.backtick_mode);
            mark_literal(&mut per_line, &mut starts_in_literal, i, end_i);
            i = end_i;
            continue;
        }

        if bytes[i] == b'"' {
            let start = i;
            i += 1;
            while i < bytes.len() && bytes[i] != b'\n' {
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
            mark_literal(&mut per_line, &mut starts_in_literal, start, i);
            continue;
        }

        if bytes[i] == b'\'' {
            if (syntax.rust_raw_and_lifetimes || universal_raw) && is_rust_lifetime_quote(bytes, i)
            {
                let lk = line_at(i);
                per_line[lk].push('\'');
                i += 1;
                continue;
            }
            let start = i;
            i += 1;
            while i < bytes.len() && bytes[i] != b'\n' {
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
            mark_literal(&mut per_line, &mut starts_in_literal, start, i);
            continue;
        }

        if bytes[i] != b'\n' && bytes[i] != b'\r' {
            let lk = line_at(i);
            if bytes[i].is_ascii() {
                per_line[lk].push(bytes[i] as char);
            } else {
                per_line[lk].push('x');
            }
        }
        i += 1;
    }

    (per_line, starts_in_literal)
}

/// Extracts CommonMark fenced code block byte spans (` ``` ` or ` ~~~ `) in Markdown files
/// so example code blocks inside docs never trigger false `@scope` or `@ref` matches.
pub fn extract_markdown_fence_ranges(source: &str) -> Vec<(usize, usize)> {
    let lines = split_lines_with_offsets(source);
    let mut ranges = Vec::new();
    let mut open_fence: Option<(char, usize, usize)> = None;

    for l in &lines {
        let text = if l.line_no == 1 {
            l.text.strip_prefix('\u{feff}').unwrap_or(l.text)
        } else {
            l.text
        };
        let trimmed = text.trim_start();
        if let Some((fence_ch, fence_len, start_byte)) = open_fence {
            let count = trimmed.chars().take_while(|&c| c == fence_ch).count();
            if count >= fence_len && trimmed[count..].trim().is_empty() {
                ranges.push((start_byte, l.end_byte));
                open_fence = None;
            }
        } else {
            for ch in ['`', '~'] {
                let count = trimmed.chars().take_while(|&c| c == ch).count();
                if count >= 3 && (ch != '`' || !trimmed[count..].contains('`')) {
                    open_fence = Some((ch, count, l.start_byte));
                    break;
                }
            }
        }
    }
    if let Some((_, _, start_byte)) = open_fence {
        ranges.push((start_byte, source.len()));
    }
    ranges
}

/// Lightweight multiline string literal detector (`"""..."""`, `'''...'''`, `` `...` ``, and Rust `r#*"..."#*`)
/// used when running in language-agnostic `zero` mode (`melao`).
pub fn extract_zero_multiline_string_ranges(source: &str) -> Vec<(usize, usize)> {
    extract_zero_multiline_string_ranges_for_path("", source)
}

pub fn extract_zero_multiline_string_ranges_for_path(
    rel_path: &str,
    source: &str,
) -> Vec<(usize, usize)> {
    let syntax = CommentSyntax::for_path(rel_path);
    let universal_raw = rel_path.is_empty();
    let bytes = source.as_bytes();
    let mut ranges = Vec::new();
    let mut i = 0;

    while i < bytes.len() {
        // Skip C-style block comments `/* ... */` and HTML comments `<!-- ... -->`
        if syntax.slash_block && bytes[i] == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            i += 2;
            let mut closed = false;
            while i + 1 < bytes.len() {
                if bytes[i] == b'*' && bytes[i + 1] == b'/' {
                    i += 2;
                    closed = true;
                    break;
                }
                i += 1;
            }
            if !closed {
                break;
            }
            continue;
        }
        if syntax.html_block && i + 3 < bytes.len() && &bytes[i..i + 4] == b"<!--" {
            i += 4;
            let mut closed = false;
            while i + 2 < bytes.len() {
                if &bytes[i..i + 3] == b"-->" {
                    i += 3;
                    closed = true;
                    break;
                }
                i += 1;
            }
            if !closed {
                break;
            }
            continue;
        }

        // Skip single-line comments so quotes inside comments don't open fake multiline strings
        if (syntax.slash_line && bytes[i] == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/')
            || (syntax.dash_line
                && bytes[i] == b'-'
                && i + 1 < bytes.len()
                && bytes[i + 1] == b'-'
                && !(i + 2 < bytes.len() && bytes[i + 2] == b'>'))
        {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if syntax.hash_line && bytes[i] == b'#' && !(i + 1 < bytes.len() && bytes[i + 1] == b'[') {
            let prev_is_r =
                universal_raw && i > 0 && (bytes[i - 1] == b'r' || bytes[i - 1] == b'#');
            if !prev_is_r {
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
                continue;
            }
        }

        // Rust raw string `r#"..."#` / `r##"..."##`
        if (syntax.rust_raw_and_lifetimes || universal_raw)
            && matches!(bytes[i], b'r' | b'b' | b'c')
            && let Some(end_i) = try_consume_rust_raw_string(bytes, i)
        {
            ranges.push((i, end_i.min(bytes.len())));
            i = end_i;
            continue;
        }

        // Triple quotes `"""` or `'''`
        if syntax.triple_quotes
            && i + 2 < bytes.len()
            && ((bytes[i] == b'"' && bytes[i + 1] == b'"' && bytes[i + 2] == b'"')
                || (bytes[i] == b'\'' && bytes[i + 1] == b'\'' && bytes[i + 2] == b'\''))
        {
            let q = bytes[i];
            let start = i;
            i += 3;
            let mut closed = false;
            while i + 2 < bytes.len() {
                if bytes[i] == b'\\' {
                    i = (i + 2).min(bytes.len());
                    continue;
                }
                if bytes[i] == q && bytes[i + 1] == q && bytes[i + 2] == q {
                    i += 3;
                    closed = true;
                    break;
                }
                i += 1;
            }
            let end_i = if closed { i } else { bytes.len() };
            ranges.push((start, end_i.min(bytes.len())));
            i = end_i;
            continue;
        }

        // Backtick raw/template literals `` `...` `` (Go, JS, TS)
        if syntax.backtick_mode != BacktickMode::None && bytes[i] == b'`' {
            let end_i = consume_template_literal(bytes, i, syntax.backtick_mode);
            ranges.push((i, end_i.min(bytes.len())));
            i = end_i;
            continue;
        }

        // Regular single-line `"..."` string
        if bytes[i] == b'"' {
            let start = i;
            i += 1;
            while i < bytes.len() && bytes[i] != b'\n' {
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
            ranges.push((start, i.min(bytes.len())));
            continue;
        }

        // Regular single-line `'...'` string/char (skipping Rust lifetimes)
        if bytes[i] == b'\'' {
            if (syntax.rust_raw_and_lifetimes || universal_raw) && is_rust_lifetime_quote(bytes, i)
            {
                i += 1;
                continue;
            }
            let start = i;
            i += 1;
            while i < bytes.len() && bytes[i] != b'\n' {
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
            ranges.push((start, i.min(bytes.len())));
            continue;
        }

        i += 1;
    }

    ranges
}
