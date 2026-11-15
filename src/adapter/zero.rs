use crate::adapter::AdapterAnalysis;
use crate::scanner::split_lines_with_offsets;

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
    let trimmed = first_line.trim();

    // Case 1: Brace-delimited declaration (look for `{` within the signature header lines)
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

    // Case 2: Indentation-delimited block (e.g., Python `def ...:` or Ruby/Lua/Elixir)
    if trimmed.ends_with(':') {
        let base_indent = indent_width(first_line);
        let mut last_line_no = lines[idx].line_no;
        let mut last_end_byte = lines[idx].end_byte;
        for l in &lines[idx + 1..] {
            if l.text.trim().is_empty() {
                continue;
            }
            if indent_width(l.text) > base_indent {
                last_line_no = l.line_no;
                last_end_byte = l.end_byte;
            } else {
                break;
            }
        }
        if last_line_no > lines[idx].line_no {
            return Some((last_line_no, last_end_byte));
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
