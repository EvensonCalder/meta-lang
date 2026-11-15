// @scope.file adapter.zero
// @hash sha256:4a4844ca070930d4
// @implements spec.architecture sha256:3a03da38dcefa943
// @ref default core.scanner sha256:d5a78cf4712f9744
// Language-agnostic `melao` fallback block resolver without Tree-sitter grammars.

use crate::adapter::AdapterAnalysis;
use crate::scanner::{byte_is_masked, split_lines_with_offsets};

pub fn analyze(_rel_path: &str, _source: &str) -> AdapterAnalysis {
    AdapterAnalysis {
        adapter_name: "zero",
        symbols: Vec::new(),
        calls: Vec::new(),
        diagnostics: Vec::new(),
    }
}

/// Language-agnostic fallback block finder for header-attached `@scope` when Tree-sitter is disabled
/// or unavailable for a file extension.
pub fn fallback_block_end(source: &str, header_end_line: usize) -> Option<(usize, usize)> {
    let lines = split_lines_with_offsets(source);
    let mut start_idx = None;
    for (idx, l) in lines.iter().enumerate() {
        if l.line_no > header_end_line && !l.text.trim().is_empty() {
            start_idx = Some(idx);
            break;
        }
    }
    let idx = start_idx?;
    let first_line = lines[idx].text;
    let base_indent = indent_width(first_line);

    // Case 1: Indentation-delimited block (single-line or multi-line Python `def (...) -> T:` / `class ...:`)
    let mut sig_paren_depth: i32 = 0;
    let mut sig_brace_depth: i32 = 0;
    let mut colon_sig_end: Option<usize> = None;
    for (offset, l) in lines[idx..].iter().take(20).enumerate() {
        let clean = strip_strings_simple(l.text);
        let clean_trimmed = clean.trim_end();
        for ch in clean_trimmed.chars() {
            match ch {
                '(' | '[' => sig_paren_depth += 1,
                ')' | ']' => sig_paren_depth -= 1,
                '{' => sig_brace_depth += 1,
                '}' => sig_brace_depth -= 1,
                _ => {}
            }
        }
        if sig_paren_depth <= 0 && sig_brace_depth <= 0 && clean_trimmed.ends_with(':') {
            colon_sig_end = Some(idx + offset);
            break;
        }
        if sig_paren_depth <= 0 && (sig_brace_depth > 0 || clean_trimmed.ends_with(';')) {
            break;
        }
    }

    if let Some(sig_end_idx) = colon_sig_end {
        let str_ranges = extract_zero_multiline_string_ranges(source);
        let mut last_line_no = lines[sig_end_idx].line_no;
        let mut last_end_byte = lines[sig_end_idx].end_byte;
        for l in &lines[sig_end_idx + 1..] {
            if l.text.trim().is_empty() {
                continue;
            }
            if byte_is_masked(l.start_byte, &str_ranges, false)
                || indent_width(l.text) > base_indent
            {
                last_line_no = l.line_no;
                last_end_byte = l.end_byte;
            } else {
                break;
            }
        }
        if last_line_no > lines[sig_end_idx].line_no {
            return Some((last_line_no, last_end_byte));
        }
    }

    // Case 2: Brace-delimited declaration (look for `{` within the signature header lines)
    let mut brace_depth: i32 = 0;
    let mut saw_open_brace = false;
    for l in &lines[idx..] {
        for ch in strip_strings_simple(l.text).chars() {
            if ch == '{' {
                brace_depth += 1;
                saw_open_brace = true;
            } else if ch == '}' {
                brace_depth -= 1;
            }
        }
        if saw_open_brace && brace_depth <= 0 {
            return Some((l.line_no, l.end_byte));
        }
        // Single-statement declaration ending in `;` before any `{`
        if !saw_open_brace && l.text.trim_end().ends_with(';') {
            return Some((l.line_no, l.end_byte));
        }
        if !saw_open_brace && l.line_no > lines[idx].line_no + 6 {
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

fn strip_strings_simple(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_double = false;
    let mut in_single = false;
    let mut escaped = false;
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if escaped {
            escaped = false;
            i += 1;
            continue;
        }
        if (in_double || in_single) && c == '\\' {
            escaped = true;
            i += 1;
            continue;
        }
        if !in_single && c == '"' {
            in_double = !in_double;
            i += 1;
            continue;
        }
        if !in_double && c == '\'' {
            in_single = !in_single;
            i += 1;
            continue;
        }
        if !in_double && !in_single {
            if c == '/' && i + 1 < chars.len() && chars[i + 1] == '/' {
                break;
            }
            if c == '#' {
                break;
            }
            out.push(c);
        }
        i += 1;
    }
    out
}

/// Extracts CommonMark fenced code block byte spans (` ``` ` or ` ~~~ `) in Markdown files
/// so example code blocks inside docs never trigger false `@scope` or `@ref` matches.
pub fn extract_markdown_fence_ranges(source: &str) -> Vec<(usize, usize)> {
    let lines = split_lines_with_offsets(source);
    let mut ranges = Vec::new();
    let mut open_fence: Option<(char, usize, usize)> = None;

    for l in &lines {
        let trimmed = l.text.trim_start();
        if let Some((fence_ch, fence_len, start_byte)) = open_fence {
            let count = trimmed.chars().take_while(|&c| c == fence_ch).count();
            if count >= fence_len && trimmed[count..].trim().is_empty() {
                ranges.push((start_byte, l.end_byte));
                open_fence = None;
            }
        } else {
            for ch in ['`', '~'] {
                let count = trimmed.chars().take_while(|&c| c == ch).count();
                if count >= 3 {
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
    let bytes = source.as_bytes();
    let mut ranges = Vec::new();
    let mut i = 0;

    while i < bytes.len() {
        // Skip C-style block comments `/* ... */` and HTML comments `<!-- ... -->`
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
        if i + 3 < bytes.len() && &bytes[i..i + 4] == b"<!--" {
            i += 4;
            while i + 2 < bytes.len() {
                if &bytes[i..i + 3] == b"-->" {
                    i += 3;
                    break;
                }
                i += 1;
            }
            continue;
        }

        // Skip single-line comments (`//`, `--`, `#`) so quotes inside comments don't open fake multiline strings
        if (bytes[i] == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/')
            || (bytes[i] == b'-'
                && i + 1 < bytes.len()
                && bytes[i + 1] == b'-'
                && !(i + 2 < bytes.len() && bytes[i + 2] == b'>'))
        {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if bytes[i] == b'#' && !(i + 1 < bytes.len() && bytes[i + 1] == b'[') {
            // Only treat `#` as comment if not preceded by `r` (`r#"..."#`)
            let prev_is_r = i > 0 && (bytes[i - 1] == b'r' || bytes[i - 1] == b'#');
            if !prev_is_r {
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
                continue;
            }
        }

        // Triple quotes `"""` or `'''`
        if i + 2 < bytes.len()
            && ((bytes[i] == b'"' && bytes[i + 1] == b'"' && bytes[i + 2] == b'"')
                || (bytes[i] == b'\'' && bytes[i + 1] == b'\'' && bytes[i + 2] == b'\''))
        {
            let q = bytes[i];
            let start = i;
            i += 3;
            while i + 2 < bytes.len() {
                if bytes[i] == b'\\' {
                    i += 2;
                    continue;
                }
                if bytes[i] == q && bytes[i + 1] == q && bytes[i + 2] == q {
                    i += 3;
                    break;
                }
                i += 1;
            }
            ranges.push((start, i.min(bytes.len())));
            continue;
        }

        // Backtick raw/template literals `` `...` `` (Go, JS, TS)
        if bytes[i] == b'`' {
            let start = i;
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'`' {
                    i += 1;
                    break;
                }
                i += 1;
            }
            ranges.push((start, i.min(bytes.len())));
            continue;
        }

        // Rust raw string `r#"..."#` / `r##"..."##`
        if bytes[i] == b'r' && i + 1 < bytes.len() && (bytes[i + 1] == b'#' || bytes[i + 1] == b'"')
        {
            let prev_ok = i == 0 || !(bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_');
            if prev_ok {
                let start = i;
                let mut hashes = 0usize;
                let mut j = i + 1;
                while j < bytes.len() && bytes[j] == b'#' {
                    hashes += 1;
                    j += 1;
                }
                if j < bytes.len() && bytes[j] == b'"' {
                    j += 1;
                    while j < bytes.len() {
                        if bytes[j] == b'"' {
                            let mut k = 0usize;
                            while j + 1 + k < bytes.len() && k < hashes && bytes[j + 1 + k] == b'#'
                            {
                                k += 1;
                            }
                            if k == hashes {
                                j += 1 + hashes;
                                break;
                            }
                        }
                        j += 1;
                    }
                    ranges.push((start, j.min(bytes.len())));
                    i = j;
                    continue;
                }
            }
        }

        // Regular single-line `"..."` string so `"r#\""` inside a normal string doesn't confuse scanner
        if bytes[i] == b'"' {
            let start = i;
            i += 1;
            while i < bytes.len() && bytes[i] != b'\n' {
                if bytes[i] == b'\\' {
                    i += 2;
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

        i += 1;
    }

    ranges
}
