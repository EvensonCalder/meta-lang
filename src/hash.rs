// @scope.file core.hash
// @hash sha256:82f629547c921cc9
// @implements spec.hash_protocol sha256:db6f4877099b9c2b
// @ref default core.config sha256:878dc45e40321814
// @ref default core.model sha256:d87ebfec75cd5120
// @ref default core.scanner sha256:a44fbb7b3a090e3e
// Deterministic `Normalize` + `ScopeHash` engine and bottom-up Scope `@hash` writer.

use sha2::{Digest, Sha256};

use crate::config::{MelaConfig, NestedBoundaryRule};
use crate::model::Scope;
use crate::scanner::{byte_is_masked, split_lines_with_offsets};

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
    let clean_source = source.strip_prefix('\u{feff}').unwrap_or(source);
    let lines = split_lines_with_offsets(clean_source);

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

    let mut out_lines: Vec<String> = Vec::new();
    let mut skip_until_line: usize = 0;

    for l in &lines {
        if l.line_no < scope.span.start_line || l.line_no > scope.span.end_line {
            continue;
        }
        if l.line_no <= skip_until_line {
            continue;
        }

        if let Some(child) = direct_children
            .iter()
            .find(|c| c.span.start_line == l.line_no)
        {
            out_lines.push(format!("<<@scope:{}>>", child.id));
            skip_until_line = child.span.end_line;
            continue;
        }

        let trimmed_right = l.text.trim_end_matches([' ', '\t']);
        let is_markdown =
            scope.span.file.ends_with(".md") || scope.span.file.ends_with(".markdown");

        // Never treat lines strictly inside multiline string literals or Markdown code fences as directives
        if byte_is_masked(l.start_byte, literal_ranges, is_markdown) {
            out_lines.push(trimmed_right.to_string());
            continue;
        }

        let pfx = if cfg.annotation.tag_prefix.is_empty() {
            "@"
        } else {
            cfg.annotation.tag_prefix.as_str()
        };

        // Rule 1: Omit standalone `@hash` directive lines completely
        if is_standalone_hash_directive_line(trimmed_right, pfx) {
            continue;
        }

        // Rule 2 & 3: Strip version/hash tokens from `@ref`, `@ref.begin`, `@implements`
        let normalized_line = normalize_reference_directive_in_line(trimmed_right, pfx);
        out_lines.push(normalized_line);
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
    let normalized =
        normalize_scope_content_with_literals(source, scope, file_scopes, literal_ranges, cfg);
    let mut hasher = Sha256::new();
    hasher.update(normalized.as_bytes());
    let full_hex = hex::encode(hasher.finalize());
    let len = cfg.hash.hex_length.clamp(8, 64).min(full_hex.len());
    format!("sha256:{}", &full_hex[..len])
}

fn is_standalone_hash_directive_line(line: &str, tag_prefix: &str) -> bool {
    let t = line.trim();
    let inner = if let Some(rest) = t.strip_prefix("<!--") {
        rest.strip_suffix("-->").unwrap_or(rest).trim()
    } else if let Some(rest) = t.strip_prefix("/*") {
        let r = rest.strip_prefix('*').unwrap_or(rest);
        r.strip_suffix("*/").unwrap_or(r).trim()
    } else if let Some(rest) = t.strip_prefix("///") {
        rest.trim()
    } else if let Some(rest) = t.strip_prefix("//!") {
        rest.trim()
    } else if let Some(rest) = t.strip_prefix("//") {
        rest.trim()
    } else if let Some(rest) = t.strip_prefix('#') {
        if rest.starts_with('[') || rest.starts_with("![") {
            return false;
        }
        rest.trim()
    } else if let Some(rest) = t.strip_prefix("--") {
        rest.trim()
    } else if let Some(rest) = t.strip_prefix('*') {
        rest.trim()
    } else {
        return false;
    };

    let hash_kw = format!("{tag_prefix}hash");
    if let Some(after) = inner.strip_prefix(&hash_kw) {
        after.is_empty() || after.starts_with(char::is_whitespace)
    } else {
        false
    }
}

fn normalize_reference_directive_in_line(line: &str, tag_prefix: &str) -> String {
    let kw_ref_begin = format!("{tag_prefix}ref.begin");
    let kw_ref = format!("{tag_prefix}ref");
    let kw_imp = format!("{tag_prefix}implements");

    if !line.contains(&kw_ref) && !line.contains(&kw_imp) {
        return line.to_string();
    }

    // Locate comment segment containing `@ref` or `@implements`
    if let Some((prefix_part, body, suffix_part)) = split_directive_comment_parts(line) {
        let trimmed_body = body.trim();
        for (kw, is_imp) in [
            (kw_ref_begin.as_str(), false),
            (kw_ref.as_str(), false),
            (kw_imp.as_str(), true),
        ] {
            if let Some(rest) = trimmed_body.strip_prefix(kw)
                && (rest.is_empty() || rest.starts_with(char::is_whitespace))
            {
                let canonical = canonicalize_ref_tokens(kw, is_imp, rest.trim());
                return format!("{prefix_part} {canonical}{suffix_part}")
                    .trim_end_matches([' ', '\t'])
                    .to_string();
            }
        }
    }

    line.to_string()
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

fn split_directive_comment_parts(line: &str) -> Option<(&str, &str, &str)> {
    let trimmed_start = line.trim_start();
    let indent_len = line.len() - trimmed_start.len();

    // Full-line HTML comment
    if trimmed_start.starts_with("<!--") {
        let p_end = indent_len + 4;
        let rest = &line[p_end..];
        if let Some(end_idx) = rest.rfind("-->") {
            return Some((&line[..p_end], &rest[..end_idx], " -->"));
        }
        return Some((&line[..p_end], rest, ""));
    }

    // Full-line /* comment
    if trimmed_start.starts_with("/*") {
        let marker_len = if trimmed_start.starts_with("/**") {
            3
        } else {
            2
        };
        let p_end = indent_len + marker_len;
        let rest = &line[p_end..];
        if let Some(end_idx) = rest.rfind("*/") {
            return Some((&line[..p_end], &rest[..end_idx], " */"));
        }
        return Some((&line[..p_end], rest, ""));
    }

    // Full-line //, ///, //!, #, --
    for marker in ["///", "//!", "//", "#", "--"] {
        if trimmed_start.starts_with(marker) {
            if marker == "#"
                && (trimmed_start.starts_with("#[") || trimmed_start.starts_with("#!["))
            {
                break;
            }
            let p_end = indent_len + marker.len();
            return Some((&line[..p_end], &line[p_end..], ""));
        }
    }

    // Inline comment on a code line (outside string quotes)
    let bytes = line.as_bytes();
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if escaped {
            escaped = false;
            i += 1;
            continue;
        }
        if (in_single || in_double) && b == b'\\' {
            escaped = true;
            i += 1;
            continue;
        }
        if !in_double && b == b'\'' {
            in_single = !in_single;
            i += 1;
            continue;
        }
        if !in_single && b == b'"' {
            in_double = !in_double;
            i += 1;
            continue;
        }
        if !in_single && !in_double {
            if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
                return Some((&line[..i + 2], &line[i + 2..], ""));
            }
            if b == b'#' && !(i + 1 < bytes.len() && bytes[i + 1] == b'[') {
                return Some((&line[..i + 1], &line[i + 1..], ""));
            }
        }
        i += 1;
    }

    None
}

#[derive(Debug)]
enum LineEdit {
    Replace {
        line_1based: usize,
        new_line: String,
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

    let newline = if source.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let had_trailing_newline = source.ends_with('\n');
    let mut raw_lines: Vec<String> = source
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l).to_string())
        .collect();
    if had_trailing_newline && raw_lines.last().map(|s| s.is_empty()).unwrap_or(false) {
        raw_lines.pop();
    }

    let mut edits: Vec<LineEdit> = Vec::new();
    for scope in scopes_to_update {
        if scope.hash_matches() {
            continue;
        }
        let formatted_hash_line = format!(
            "{} {pfx}hash {}{}",
            scope.comment_prefix, scope.computed_hash, scope.comment_suffix
        );
        if let Some(decl) = &scope.declared_hash {
            edits.push(LineEdit::Replace {
                line_1based: decl.line,
                new_line: formatted_hash_line,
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
                new_line,
            } => {
                if line_1based >= 1 && line_1based <= raw_lines.len() {
                    raw_lines[line_1based - 1] = new_line;
                }
            }
            LineEdit::InsertAfter {
                line_1based,
                new_line,
            } => {
                let idx = line_1based.min(raw_lines.len());
                raw_lines.insert(idx, new_line);
            }
        }
    }

    let mut out = raw_lines.join(newline);
    if had_trailing_newline {
        out.push_str(newline);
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
