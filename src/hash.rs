// @scope.file core.hash
// @hash sha256:322bf7ce71f6c7d3
// @implements spec.hash_protocol sha256:db6f4877099b9c2b
// @ref default core.config sha256:a4a15e135f20636d
// @ref default core.model sha256:27080039033e61b9
// @ref default core.scanner sha256:5771b2461bf166f8
// Deterministic `Normalize` + `ScopeHash` engine and bottom-up Scope `@hash` writer.

use sha2::{Digest, Sha256};

use crate::config::{MelaConfig, NestedBoundaryRule};
use crate::model::Scope;
use crate::scanner::{
    CommentSyntax, LineSlice, covering_mask_end, scan_code_line_for_comment,
    split_lines_with_offsets,
};

pub fn normalize_scope_content(
    source: &str,
    scope: &Scope,
    file_scopes: &[Scope],
    cfg: &MelaConfig,
) -> String {
    normalize_scope_content_with_literals(source, scope, file_scopes, &[], cfg)
}

pub fn normalize_scope_content_with_literals(
    source: &str,
    scope: &Scope,
    file_scopes: &[Scope],
    literal_ranges: &[(usize, usize)],
    cfg: &MelaConfig,
) -> String {
    let lines = split_lines_with_offsets(source);
    normalize_scope_content_with_lines(&lines, scope, file_scopes, literal_ranges, cfg)
}

pub fn normalize_scope_content_with_lines(
    lines: &[LineSlice<'_>],
    scope: &Scope,
    file_scopes: &[Scope],
    literal_ranges: &[(usize, usize)],
    cfg: &MelaConfig,
) -> String {
    let syntax = CommentSyntax::for_path(&scope.span.file);

    // Find maximal nested child scopes inside `scope` when using exclusive boundaries
    let direct_children: Vec<&Scope> = if cfg.scope.nested_boundary == NestedBoundaryRule::Exclusive
    {
        let nested: Vec<&Scope> = file_scopes
            .iter()
            .filter(|s| {
                s.id != scope.id
                    && s.span.start_line >= scope.span.start_line
                    && s.span.end_line <= scope.span.end_line
                    && (s.span.start_line > scope.span.start_line
                        || s.span.end_line < scope.span.end_line)
            })
            .collect();

        nested
            .iter()
            .copied()
            .filter(|cand| {
                !nested.iter().any(|other| {
                    other.id != cand.id
                        && other.span.start_line <= cand.span.start_line
                        && other.span.end_line >= cand.span.end_line
                        && (other.span.start_line < cand.span.start_line
                            || other.span.end_line > cand.span.end_line)
                })
            })
            .collect()
    } else {
        Vec::new()
    };

    let pfx = if cfg.annotation.tag_prefix.is_empty() {
        "@"
    } else {
        cfg.annotation.tag_prefix.as_str()
    };

    let mut out_lines: Vec<String> = Vec::new();
    let mut skip_until_line: usize = 0;
    let mut in_block_comment: Option<&'static str> = None;

    for l in lines {
        if l.line_no > scope.span.end_line {
            break;
        }
        let (line_text, line_start_byte) = if l.line_no == 1
            && let Some(stripped) = l.text.strip_prefix('\u{feff}')
        {
            (stripped, l.start_byte + (l.text.len() - stripped.len()))
        } else {
            (l.text, l.start_byte)
        };

        let in_governed_span = l.line_no >= scope.span.start_line && l.line_no > skip_until_line;

        if in_governed_span
            && let Some(child) = direct_children
                .iter()
                .find(|c| c.span.start_line == l.line_no)
        {
            out_lines.push(format!("<<@scope:{}>>", child.id));
            skip_until_line = child.span.end_line;
            if in_block_comment.is_some()
                || (syntax.slash_block && line_text.contains("/*"))
                || (syntax.html_block && line_text.contains("<!--"))
            {
                advance_block_comment_only(
                    line_text,
                    l.line_no,
                    line_start_byte,
                    literal_ranges,
                    syntax,
                    &mut in_block_comment,
                );
            }
            continue;
        }

        if !in_governed_span {
            if in_block_comment.is_some()
                || (syntax.slash_block && line_text.contains("/*"))
                || (syntax.html_block && line_text.contains("<!--"))
            {
                advance_block_comment_only(
                    line_text,
                    l.line_no,
                    line_start_byte,
                    literal_ranges,
                    syntax,
                    &mut in_block_comment,
                );
            }
            continue;
        }

        // Convert any embedded lone `\r` inside a line into normalized `\n` sub-lines
        let mut rel_offset = 0usize;
        for sub in line_text.split('\r') {
            let sub_orig_start = line_start_byte + rel_offset;
            rel_offset += sub.len() + 1;
            let trimmed_right = sub.trim_end_matches([' ', '\t']);

            if in_block_comment.is_none()
                && let Some(mask_end) =
                    covering_mask_end(sub_orig_start, literal_ranges, syntax.is_markdown)
            {
                let sub_end = sub_orig_start + trimmed_right.len();
                if syntax.is_markdown || mask_end >= sub_end {
                    out_lines.push(trimmed_right.to_string());
                    continue;
                }
                let rel = mask_end - sub_orig_start;
                if trimmed_right.is_char_boundary(rel)
                    && let Some(hit) = scan_code_line_for_comment(
                        &trimmed_right[rel..],
                        mask_end,
                        literal_ranges,
                        syntax,
                    )
                {
                    if let Some(delim) = hit.opens_block {
                        in_block_comment = Some(delim);
                    }
                    let frame = CommentFrame {
                        lead_prefix: format!("{}{}", &trimmed_right[..rel + hit.idx], hit.marker),
                        body: hit.body,
                        trail_suffix: hit.suffix.to_string(),
                        space_after_prefix: true,
                        is_inline_code: true,
                    };
                    match normalize_comment_frame(trimmed_right, frame, pfx) {
                        NormalizedLine::Omit => {}
                        NormalizedLine::Keep(s) => out_lines.push(s),
                    }
                    continue;
                }
                out_lines.push(trimmed_right.to_string());
                continue;
            }

            match normalize_governed_line(
                trimmed_right,
                l.line_no,
                sub_orig_start,
                literal_ranges,
                syntax,
                pfx,
                &mut in_block_comment,
            ) {
                NormalizedLine::Omit => {}
                NormalizedLine::Keep(s) => out_lines.push(s),
            }
        }
    }

    if out_lines.is_empty() {
        return String::new();
    }
    let mut joined = out_lines.join("\n");
    joined.push('\n');
    joined
}

pub fn compute_scope_hash(
    source: &str,
    scope: &Scope,
    file_scopes: &[Scope],
    cfg: &MelaConfig,
) -> String {
    compute_scope_hash_with_literals(source, scope, file_scopes, &[], cfg)
}

pub fn compute_scope_hash_with_literals(
    source: &str,
    scope: &Scope,
    file_scopes: &[Scope],
    literal_ranges: &[(usize, usize)],
    cfg: &MelaConfig,
) -> String {
    let lines = split_lines_with_offsets(source);
    compute_scope_hash_with_lines(&lines, scope, file_scopes, literal_ranges, cfg)
}

pub fn compute_scope_hash_with_lines(
    lines: &[LineSlice<'_>],
    scope: &Scope,
    file_scopes: &[Scope],
    literal_ranges: &[(usize, usize)],
    cfg: &MelaConfig,
) -> String {
    let normalized =
        normalize_scope_content_with_lines(lines, scope, file_scopes, literal_ranges, cfg);
    let mut hasher = Sha256::new();
    hasher.update(normalized.as_bytes());
    let full_hex = hex::encode(hasher.finalize());
    let len = cfg.hash.hex_length.clamp(8, 64).min(full_hex.len());
    format!("sha256:{}", &full_hex[..len])
}

enum NormalizedLine {
    Omit,
    Keep(String),
}

struct CommentFrame<'a> {
    lead_prefix: String,
    body: &'a str,
    trail_suffix: String,
    space_after_prefix: bool,
    is_inline_code: bool,
}

fn advance_block_comment_only(
    line: &str,
    line_no: usize,
    orig_start_byte: usize,
    literal_ranges: &[(usize, usize)],
    syntax: CommentSyntax,
    in_block_comment: &mut Option<&'static str>,
) {
    let trimmed = line.trim_end_matches([' ', '\t']);
    if in_block_comment.is_none()
        && let Some(mask_end) =
            covering_mask_end(orig_start_byte, literal_ranges, syntax.is_markdown)
    {
        if syntax.is_markdown || mask_end >= orig_start_byte + trimmed.len() {
            return;
        }
        let rel = mask_end - orig_start_byte;
        if trimmed.is_char_boundary(rel)
            && let Some(hit) =
                scan_code_line_for_comment(&trimmed[rel..], mask_end, literal_ranges, syntax)
        {
            *in_block_comment = hit.opens_block;
        }
        return;
    }
    let _ = extract_comment_frame(
        trimmed,
        line_no,
        orig_start_byte,
        literal_ranges,
        syntax,
        "",
        in_block_comment,
    );
}

fn extract_comment_frame<'a>(
    line: &'a str,
    line_no: usize,
    orig_start_byte: usize,
    literal_ranges: &[(usize, usize)],
    syntax: CommentSyntax,
    tag_prefix: &str,
    in_block_comment: &mut Option<&'static str>,
) -> Option<CommentFrame<'a>> {
    let trimmed_start = line.trim_start_matches([' ', '\t']);
    let indent = &line[..line.len() - trimmed_start.len()];

    if let Some(end_delim) = *in_block_comment {
        if let Some(end_idx) = trimmed_start.find(end_delim) {
            *in_block_comment = None;
            let before = &trimmed_start[..end_idx];
            let after = &trimmed_start[end_idx + end_delim.len()..];
            let before_clean = if end_delim == "*/" {
                before.strip_prefix('*').unwrap_or(before)
            } else {
                before
            };
            let has_trailing = !after.trim().is_empty();
            if has_trailing && !syntax.is_markdown {
                let is_directive =
                    !tag_prefix.is_empty() && before_clean.trim().starts_with(tag_prefix);
                if !is_directive {
                    let code_offset = indent.len() + end_idx + end_delim.len();
                    if let Some(hit) = scan_code_line_for_comment(
                        &line[code_offset..],
                        orig_start_byte + code_offset,
                        literal_ranges,
                        syntax,
                    ) {
                        if let Some(delim) = hit.opens_block {
                            *in_block_comment = Some(delim);
                        }
                        return Some(CommentFrame {
                            lead_prefix: format!(
                                "{}{}",
                                &line[..code_offset + hit.idx],
                                hit.marker
                            ),
                            body: hit.body,
                            trail_suffix: hit.suffix.to_string(),
                            space_after_prefix: true,
                            is_inline_code: true,
                        });
                    }
                    return None;
                }
            }
            if end_delim == "*/"
                && let Some(after_star) = before.strip_prefix('*')
            {
                return Some(CommentFrame {
                    lead_prefix: format!("{indent}*"),
                    body: after_star,
                    trail_suffix: format!(" {end_delim}{after}"),
                    space_after_prefix: true,
                    is_inline_code: has_trailing,
                });
            }
            return Some(CommentFrame {
                lead_prefix: indent.to_string(),
                body: before,
                trail_suffix: format!(" {end_delim}{after}"),
                space_after_prefix: false,
                is_inline_code: has_trailing,
            });
        }
        if end_delim == "*/"
            && let Some(after_star) = trimmed_start.strip_prefix('*')
        {
            return Some(CommentFrame {
                lead_prefix: format!("{indent}*"),
                body: after_star,
                trail_suffix: String::new(),
                space_after_prefix: true,
                is_inline_code: false,
            });
        }
        return Some(CommentFrame {
            lead_prefix: indent.to_string(),
            body: trimmed_start,
            trail_suffix: String::new(),
            space_after_prefix: false,
            is_inline_code: false,
        });
    }

    if syntax.html_block
        && let Some(rest) = trimmed_start.strip_prefix("<!--")
    {
        if let Some(end_idx) = rest.find("-->") {
            let after = &rest[end_idx + 3..];
            let has_trailing = !after.trim().is_empty();
            if !has_trailing || syntax.is_markdown {
                return Some(CommentFrame {
                    lead_prefix: format!("{indent}<!--"),
                    body: &rest[..end_idx],
                    trail_suffix: format!(" -->{after}"),
                    space_after_prefix: true,
                    is_inline_code: has_trailing,
                });
            }
        } else {
            *in_block_comment = Some("-->");
            return Some(CommentFrame {
                lead_prefix: format!("{indent}<!--"),
                body: rest,
                trail_suffix: String::new(),
                space_after_prefix: true,
                is_inline_code: false,
            });
        }
    }

    if syntax.is_markdown {
        return None;
    }

    if syntax.slash_block
        && let Some(rest) = trimmed_start.strip_prefix("/*")
    {
        let (marker, after_marker) = if let Some(r) = rest.strip_prefix('*') {
            if rest.starts_with("*/") {
                ("/*", rest)
            } else {
                ("/**", r)
            }
        } else {
            ("/*", rest)
        };
        if let Some(end_idx) = after_marker.find("*/") {
            let after = &after_marker[end_idx + 2..];
            if after.trim().is_empty() {
                return Some(CommentFrame {
                    lead_prefix: format!("{indent}{marker}"),
                    body: &after_marker[..end_idx],
                    trail_suffix: format!(" */{after}"),
                    space_after_prefix: true,
                    is_inline_code: false,
                });
            }
        } else {
            *in_block_comment = Some("*/");
            return Some(CommentFrame {
                lead_prefix: format!("{indent}{marker}"),
                body: after_marker,
                trail_suffix: String::new(),
                space_after_prefix: true,
                is_inline_code: false,
            });
        }
    }

    if syntax.slash_line && trimmed_start.starts_with("//") {
        let marker = if trimmed_start.starts_with("///") {
            "///"
        } else if trimmed_start.starts_with("//!") {
            "//!"
        } else {
            "//"
        };
        return Some(CommentFrame {
            lead_prefix: format!("{indent}{marker}"),
            body: &trimmed_start[marker.len()..],
            trail_suffix: String::new(),
            space_after_prefix: true,
            is_inline_code: false,
        });
    }

    if syntax.hash_line
        && let Some(rest) = trimmed_start.strip_prefix('#')
        && !(line_no == 1 && rest.starts_with('!'))
        && !rest.starts_with('[')
        && !rest.starts_with("![")
    {
        return Some(CommentFrame {
            lead_prefix: format!("{indent}#"),
            body: rest,
            trail_suffix: String::new(),
            space_after_prefix: true,
            is_inline_code: false,
        });
    }

    if syntax.dash_line
        && let Some(rest) = trimmed_start.strip_prefix("--")
        && !rest.starts_with('>')
    {
        return Some(CommentFrame {
            lead_prefix: format!("{indent}--"),
            body: rest,
            trail_suffix: String::new(),
            space_after_prefix: true,
            is_inline_code: false,
        });
    }

    let may_have_block =
        (syntax.slash_block && line.contains("/*")) || (syntax.html_block && line.contains("<!--"));
    let may_have_tag = !tag_prefix.is_empty() && line.contains(tag_prefix);
    if (may_have_block || may_have_tag)
        && let Some(hit) = scan_code_line_for_comment(line, orig_start_byte, literal_ranges, syntax)
    {
        if let Some(delim) = hit.opens_block {
            *in_block_comment = Some(delim);
        }
        return Some(CommentFrame {
            lead_prefix: format!("{}{}", &line[..hit.idx], hit.marker),
            body: hit.body,
            trail_suffix: hit.suffix.to_string(),
            space_after_prefix: true,
            is_inline_code: true,
        });
    }

    None
}

fn normalize_governed_line(
    trimmed_right: &str,
    line_no: usize,
    orig_start_byte: usize,
    literal_ranges: &[(usize, usize)],
    syntax: CommentSyntax,
    tag_prefix: &str,
    in_block_comment: &mut Option<&'static str>,
) -> NormalizedLine {
    let Some(frame) = extract_comment_frame(
        trimmed_right,
        line_no,
        orig_start_byte,
        literal_ranges,
        syntax,
        tag_prefix,
        in_block_comment,
    ) else {
        return NormalizedLine::Keep(trimmed_right.to_string());
    };
    normalize_comment_frame(trimmed_right, frame, tag_prefix)
}

fn normalize_comment_frame(
    trimmed_right: &str,
    frame: CommentFrame<'_>,
    tag_prefix: &str,
) -> NormalizedLine {
    let trimmed_body = frame.body.trim();
    let Some(after_pfx) = trimmed_body.strip_prefix(tag_prefix) else {
        return NormalizedLine::Keep(trimmed_right.to_string());
    };

    // Rule 1: Omit standalone `@hash` directive lines completely
    if !frame.is_inline_code
        && let Some(after) = after_pfx.strip_prefix("hash")
        && (after.is_empty() || after.starts_with(char::is_whitespace))
    {
        return NormalizedLine::Omit;
    }

    // Rule 2 & 3: Strip version/hash tokens from `@ref`, `@ref.begin`, `@implements`
    for (suffix_kw, is_imp) in [("ref.begin", false), ("ref", false), ("implements", true)] {
        if let Some(rest) = after_pfx.strip_prefix(suffix_kw)
            && (rest.is_empty() || rest.starts_with(char::is_whitespace))
        {
            let kw = format!("{tag_prefix}{suffix_kw}");
            let canonical = canonicalize_ref_tokens(&kw, is_imp, rest.trim());
            let formatted = if frame.space_after_prefix {
                format!("{} {canonical}{}", frame.lead_prefix, frame.trail_suffix)
            } else {
                format!("{}{canonical}{}", frame.lead_prefix, frame.trail_suffix)
            };
            return NormalizedLine::Keep(formatted.trim_end_matches([' ', '\t']).to_string());
        }
    }

    NormalizedLine::Keep(trimmed_right.to_string())
}

fn canonicalize_ref_tokens(kw: &str, is_implements: bool, rest: &str) -> String {
    let mut rem_input = rest.trim_start();
    let mut out_parts = vec![kw.to_string()];

    if !is_implements
        && let Some(after_def) = rem_input.strip_prefix("default")
        && (after_def.is_empty() || after_def.starts_with(char::is_whitespace))
    {
        out_parts.push("default".to_string());
        rem_input = after_def.trim_start();
    }

    let Some((raw_target, after_target)) = split_ws_once(rem_input) else {
        return out_parts.join(" ");
    };
    let after_target = after_target.trim_start();

    // External `pkg@version` (including `@scope/pkg@version` or `cargo:serde@1.0`) -> `<pkg>@<VER>`
    let (eco_prefix, rem) = if let Some((p, r)) = raw_target.split_once(':') {
        if matches!(
            p,
            "ext" | "cargo" | "crate" | "pypi" | "pip" | "npm" | "go" | "pkg"
        ) {
            (Some(p), r)
        } else {
            (None, raw_target)
        }
    } else {
        (None, raw_target)
    };

    if let Some((pkg_name, ver_part)) = rem.rsplit_once('@')
        && !pkg_name.is_empty()
        && !ver_part.is_empty()
    {
        if let Some(eco) = eco_prefix {
            out_parts.push(format!("{eco}:{pkg_name}@<VER>"));
        } else {
            out_parts.push(format!("{pkg_name}@<VER>"));
        }
        if !after_target.is_empty() {
            out_parts.push(after_target.to_string());
        }
        return out_parts.join(" ");
    }

    // Internal target or `eco:pkg <ver>`: strip version/hash token while preserving any inline `: <intent>` tail!
    out_parts.push(raw_target.to_string());
    if let Some((maybe_ver, tail_after_ver)) = split_ws_once(after_target) {
        if matches!(maybe_ver, ":" | "-" | "--" | "—" | "|") || maybe_ver.starts_with(':') {
            out_parts.push(after_target.to_string());
        } else {
            let tail_trimmed = tail_after_ver.trim();
            if !tail_trimmed.is_empty() {
                out_parts.push(tail_trimmed.to_string());
            }
        }
    }

    out_parts.join(" ")
}

fn split_ws_once(s: &str) -> Option<(&str, &str)> {
    let t = s.trim_start();
    if t.is_empty() {
        return None;
    }
    match t.find(char::is_whitespace) {
        Some(idx) => Some((&t[..idx], &t[idx..])),
        None => Some((t, "")),
    }
}

fn split_lines_preserving_eol(source: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let bytes = source.as_bytes();
    let mut start = 0usize;
    for (i, &b) in bytes.iter().enumerate() {
        if b == b'\n' {
            if i > start && bytes[i - 1] == b'\r' {
                out.push((source[start..i - 1].to_string(), "\r\n".to_string()));
            } else {
                out.push((source[start..i].to_string(), "\n".to_string()));
            }
            start = i + 1;
        }
    }
    if start < source.len() {
        out.push((source[start..].to_string(), String::new()));
    }
    out
}

fn replace_hash_token_in_line(
    existing_line: &str,
    pfx: &str,
    computed_hash: &str,
) -> Option<String> {
    let hash_kw = format!("{pfx}hash");
    let trimmed_start = existing_line.trim_start_matches([' ', '\t', '\u{feff}']);
    let lead_len = existing_line.len() - trimmed_start.len();
    let marker_len = if trimmed_start.starts_with("<!--") {
        4
    } else if trimmed_start.starts_with("/**")
        || trimmed_start.starts_with("///")
        || trimmed_start.starts_with("//!")
    {
        3
    } else if trimmed_start.starts_with("/*")
        || trimmed_start.starts_with("//")
        || trimmed_start.starts_with("--")
    {
        2
    } else if trimmed_start.starts_with('#') || trimmed_start.starts_with('*') {
        1
    } else {
        0
    };
    let search_from = lead_len + marker_len;
    let rel_kw = existing_line[search_from..].find(&hash_kw)?;
    let after_kw = search_from + rel_kw + hash_kw.len();
    let tail = &existing_line[after_kw..];
    let ws_len = tail.len() - tail.trim_start_matches([' ', '\t']).len();
    let after_ws = &tail[ws_len..];
    let sep = if ws_len > 0 { &tail[..ws_len] } else { " " };
    if after_ws.is_empty() {
        return Some(format!(
            "{}{sep}{computed_hash}",
            &existing_line[..after_kw]
        ));
    }
    if after_ws.starts_with("*/") || after_ws.starts_with("-->") {
        return Some(format!(
            "{}{sep}{computed_hash} {after_ws}",
            &existing_line[..after_kw]
        ));
    }
    let mut tok_end = after_ws.len();
    for (idx, ch) in after_ws.char_indices() {
        if ch.is_whitespace()
            || after_ws[idx..].starts_with("*/")
            || after_ws[idx..].starts_with("-->")
        {
            tok_end = idx;
            break;
        }
    }
    Some(format!(
        "{}{sep}{computed_hash}{}",
        &existing_line[..after_kw],
        &after_ws[tok_end..]
    ))
}

#[derive(Debug)]
enum LineEdit {
    Replace {
        line_1based: usize,
        computed_hash: String,
        fallback_line: String,
    },
    InsertAfter {
        line_1based: usize,
        new_line: String,
    },
}

/// Updates ONLY `@hash` fields on the selected `Scope`s in `source`.
/// Reference hashes are strictly untouched.
pub fn rewrite_scope_hashes_in_source(
    source: &str,
    scopes_to_update: &[&Scope],
) -> (String, usize) {
    rewrite_scope_hashes_in_source_with_prefix(source, scopes_to_update, "@")
}

pub fn rewrite_scope_hashes_in_source_with_prefix(
    source: &str,
    scopes_to_update: &[&Scope],
    tag_prefix: &str,
) -> (String, usize) {
    if scopes_to_update.is_empty() {
        return (source.to_string(), 0);
    }
    let pfx = if tag_prefix.is_empty() {
        "@"
    } else {
        tag_prefix
    };

    let default_eol = if source.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let mut raw_lines = split_lines_preserving_eol(source);

    let mut edits: Vec<LineEdit> = Vec::new();
    for scope in scopes_to_update {
        if scope.hash_matches() {
            continue;
        }
        let formatted_hash_line = if scope.comment_prefix.trim().is_empty() {
            format!(
                "{}{pfx}hash {}{}",
                scope.comment_prefix, scope.computed_hash, scope.comment_suffix
            )
        } else {
            format!(
                "{} {pfx}hash {}{}",
                scope.comment_prefix, scope.computed_hash, scope.comment_suffix
            )
        };
        if let Some(decl) = &scope.declared_hash {
            edits.push(LineEdit::Replace {
                line_1based: decl.line,
                computed_hash: scope.computed_hash.clone(),
                fallback_line: formatted_hash_line,
            });
        } else {
            edits.push(LineEdit::InsertAfter {
                line_1based: scope.header_start_line,
                new_line: formatted_hash_line,
            });
        }
    }

    if edits.is_empty() {
        return (source.to_string(), 0);
    }

    // Apply edits bottom-to-top so earlier line numbers never shift
    edits.sort_by(|a, b| {
        let la = match a {
            LineEdit::Replace { line_1based, .. } | LineEdit::InsertAfter { line_1based, .. } => {
                *line_1based
            }
        };
        let lb = match b {
            LineEdit::Replace { line_1based, .. } | LineEdit::InsertAfter { line_1based, .. } => {
                *line_1based
            }
        };
        lb.cmp(&la)
    });

    let count = edits.len();
    for edit in edits {
        match edit {
            LineEdit::Replace {
                line_1based,
                computed_hash,
                fallback_line,
            } => {
                if line_1based >= 1 && line_1based <= raw_lines.len() {
                    let replaced = replace_hash_token_in_line(
                        &raw_lines[line_1based - 1].0,
                        pfx,
                        &computed_hash,
                    )
                    .unwrap_or(fallback_line);
                    raw_lines[line_1based - 1].0 = replaced;
                }
            }
            LineEdit::InsertAfter {
                line_1based,
                new_line,
            } => {
                if raw_lines.is_empty() {
                    raw_lines.push((new_line, default_eol.to_string()));
                } else {
                    let anchor_idx = line_1based.saturating_sub(1).min(raw_lines.len() - 1);
                    let inherited_eol = if raw_lines[anchor_idx].1.is_empty() {
                        raw_lines[anchor_idx].1 = default_eol.to_string();
                        String::new()
                    } else {
                        raw_lines[anchor_idx].1.clone()
                    };
                    let insert_idx = line_1based.min(raw_lines.len());
                    raw_lines.insert(insert_idx, (new_line, inherited_eol));
                }
            }
        }
    }

    let mut out = String::with_capacity(source.len() + count * 32);
    for (text, eol) in raw_lines {
        out.push_str(&text);
        out.push_str(&eol);
    }
    (out, count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scanner::scan_file;

    #[test]
    fn hash_write_insertion_is_idempotent() {
        let cfg = MelaConfig::default();
        let src_without_hash = r#"# @scope.begin auth.verify_token
# Verify bearer token signature and expiration.
def verify_token(token):
    return token == "ok"
# @scope.end
"#;
        let mut scan1 = scan_file("auth.py", src_without_hash);
        let h1 = compute_scope_hash(src_without_hash, &scan1.scopes[0], &scan1.scopes, &cfg);
        scan1.scopes[0].computed_hash = h1.clone();

        let refs: Vec<&Scope> = scan1.scopes.iter().collect();
        let (updated_src, changed) = rewrite_scope_hashes_in_source(src_without_hash, &refs);
        assert_eq!(changed, 1);
        assert!(updated_src.contains(&format!("# @hash {h1}")));

        let scan2 = scan_file("auth.py", &updated_src);
        let h2 = compute_scope_hash(&updated_src, &scan2.scopes[0], &scan2.scopes, &cfg);
        assert_eq!(h1, h2, "inserting @hash must not alter computed ScopeHash");
    }

    #[test]
    fn updating_reference_hash_does_not_change_caller_scope_hash() {
        let cfg = MelaConfig::default();
        let src_v1 = r#"// @scope.begin service.handle
// Handle incoming request.
fn handle() {
    // @ref default auth.verify sha256:1111111111111111
    verify();
}
// @scope.end
"#;
        let src_v2 = r#"// @scope.begin service.handle
// Handle incoming request.
fn handle() {
    // @ref default auth.verify sha256:2222222222222222
    verify();
}
// @scope.end
"#;
        let s1 = scan_file("service.rs", src_v1);
        let s2 = scan_file("service.rs", src_v2);
        let h1 = compute_scope_hash(src_v1, &s1.scopes[0], &s1.scopes, &cfg);
        let h2 = compute_scope_hash(src_v2, &s2.scopes[0], &s2.scopes, &cfg);
        assert_eq!(h1, h2);

        // Changing target identity MUST change caller ScopeHash
        let src_v3 = src_v2.replace("auth.verify", "auth.verify_v2");
        let s3 = scan_file("service.rs", &src_v3);
        let h3 = compute_scope_hash(&src_v3, &s3.scopes[0], &s3.scopes, &cfg);
        assert_ne!(h1, h3);
    }

    #[test]
    fn exclusive_nested_scope_isolates_child_body_changes() {
        let cfg = MelaConfig::default();
        let v1 = r#"# @scope.begin storage
# Storage module.
CACHE_TTL = 60

# @scope.begin storage.read
# Read value by key.
def read(k):
    return k
# @scope.end

# @scope.end
"#;
        let v2 = v1.replace("return k", "return str(k).strip()");
        let s1 = scan_file("storage.py", v1);
        let s2 = scan_file("storage.py", &v2);

        let parent_h1 = compute_scope_hash(v1, &s1.scopes[0], &s1.scopes, &cfg);
        let parent_h2 = compute_scope_hash(&v2, &s2.scopes[0], &s2.scopes, &cfg);
        assert_eq!(
            parent_h1, parent_h2,
            "child internal body edit must not invalidate exclusive parent scope"
        );

        let child_h1 = compute_scope_hash(v1, &s1.scopes[1], &s1.scopes, &cfg);
        let child_h2 = compute_scope_hash(&v2, &s2.scopes[1], &s2.scopes, &cfg);
        assert_ne!(child_h1, child_h2, "child hash must update");
    }
}
