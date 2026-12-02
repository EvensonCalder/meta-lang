// @scope.file core.strip
// @hash sha256:5f40fa5a0c0fadc7
// @implements spec.architecture sha256:d279535e138ccd5f
// @implements spec.brownfield sha256:4e5b07c8e9446a1f
// @ref default core.config sha256:a4a15e135f20636d
// @ref default core.index sha256:a936927b482a964d
// @ref default core.scanner sha256:5771b2461bf166f8
// @ref default adapter.zero sha256:74fe39c7e9468969
// Clean-tree exporter (`mela strip` / `melao strip`) that removes Meta-lang directives while preserving all ordinary comments, strings, and project files.

use std::fs;
use std::path::{Component, Path, PathBuf};

use anyhow::{Context, Result, bail};
use globset::{Glob, GlobSet, GlobSetBuilder};
use ignore::WalkBuilder;
use ignore::gitignore::{Gitignore, GitignoreBuilder};
use serde::Serialize;

use crate::adapter::zero::{
    extract_markdown_fence_ranges, extract_zero_multiline_string_ranges_for_path,
};
use crate::config::{MELA_DIR, MelaConfig};
use crate::index::to_rel_slash_path;
use crate::scanner::{CommentSyntax, covering_mask_end, scan_code_line_for_comment};

const MELA_DIRECTIVES: &[&str] = &[
    "scope.ignore-file",
    "scope.ignore",
    "scope.begin",
    "scope.end",
    "scope.file",
    "scope",
    "ref.ignore",
    "ref.begin",
    "ref.end",
    "ref",
    "implements",
    "parent",
    "kind",
    "hash",
];

#[derive(Debug, Clone, Copy, Default)]
pub struct StripOptions {
    pub force: bool,
    pub all_files: bool,
    pub no_gitignore: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct StripSummary {
    pub root: String,
    pub output_dir: String,
    pub copied_files: usize,
    pub stripped_files: usize,
    pub removed_directives: usize,
}

#[derive(Debug)]
struct RawLine<'a> {
    line_no: usize,
    start_byte: usize,
    text: &'a str,
    eol: &'a str,
}

#[derive(Debug)]
struct PendingBlockComment {
    end_delim: &'static str,
    code_before_open: String,
    lines: Vec<(String, String)>,
    orig_lines: Vec<(String, String)>,
    has_kept_content: bool,
    removed_count: usize,
}

pub fn is_mela_directive(trimmed_body: &str, tag_prefix: &str) -> bool {
    let pfx = if tag_prefix.is_empty() {
        "@"
    } else {
        tag_prefix
    };
    let Some(after_pfx) = trimmed_body.strip_prefix(pfx) else {
        return false;
    };
    for kw in MELA_DIRECTIVES {
        if let Some(rest) = after_pfx.strip_prefix(kw)
            && (rest.is_empty() || rest.starts_with(char::is_whitespace))
        {
            return true;
        }
    }
    false
}

fn split_raw_lines(source: &str) -> Vec<RawLine<'_>> {
    let mut out = Vec::new();
    let bytes = source.as_bytes();
    let mut start = 0usize;
    let mut line_no = 1usize;

    for (i, &b) in bytes.iter().enumerate() {
        if b == b'\n' {
            let (text_end, eol) = if i > start && bytes[i - 1] == b'\r' {
                (i - 1, &source[i - 1..=i])
            } else {
                (i, &source[i..=i])
            };
            out.push(RawLine {
                line_no,
                start_byte: start,
                text: &source[start..text_end],
                eol,
            });
            start = i + 1;
            line_no += 1;
        }
    }
    if start < source.len() {
        out.push(RawLine {
            line_no,
            start_byte: start,
            text: &source[start..],
            eol: "",
        });
    }
    out
}

struct CodeTailResult {
    cleaned_code: String,
    removed: usize,
    opened_block: Option<PendingBlockComment>,
}

fn process_code_segment(
    code_seg: &str,
    seg_start_byte: usize,
    eol: &str,
    literal_ranges: &[(usize, usize)],
    syntax: CommentSyntax,
    pfx: &str,
) -> CodeTailResult {
    let may_have_block = (syntax.slash_block && code_seg.contains("/*"))
        || (syntax.html_block && code_seg.contains("<!--"));
    if (code_seg.contains(pfx) || may_have_block)
        && let Some(hit) =
            scan_code_line_for_comment(code_seg, seg_start_byte, literal_ranges, syntax)
    {
        if let Some(delim) = hit.opens_block {
            let code_before = code_seg[..hit.idx].to_string();
            let body_trimmed = hit.body.trim();
            let is_dir = is_mela_directive(body_trimmed, pfx);
            let open_marker = if delim == "*/"
                && code_seg[hit.idx..].starts_with("/**")
                && !code_seg[hit.idx..].starts_with("/**/")
            {
                "/**"
            } else {
                hit.marker
            };
            let first_line = if is_dir {
                format!("{}{open_marker}", &code_seg[..hit.idx])
            } else {
                code_seg.to_string()
            };
            return CodeTailResult {
                cleaned_code: String::new(),
                removed: 0,
                opened_block: Some(PendingBlockComment {
                    end_delim: delim,
                    code_before_open: code_before,
                    lines: vec![(first_line, eol.to_string())],
                    orig_lines: vec![(code_seg.to_string(), eol.to_string())],
                    has_kept_content: !is_dir && !body_trimmed.is_empty(),
                    removed_count: usize::from(is_dir),
                }),
            };
        }
        if is_mela_directive(hit.body.trim(), pfx) {
            return CodeTailResult {
                cleaned_code: code_seg[..hit.idx]
                    .trim_end_matches([' ', '\t'])
                    .to_string(),
                removed: 1,
                opened_block: None,
            };
        }
    }
    CodeTailResult {
        cleaned_code: code_seg.to_string(),
        removed: 0,
        opened_block: None,
    }
}

/// Strips all Meta-lang directives (`@scope*`, `@hash`, `@ref*`, `@implements`, `@parent`, `@kind`)
/// from `source` while preserving every ordinary comment, prose Intent line, string literal,
/// docstring, and Markdown code fence. Returns `(stripped_source, removed_directive_count)`.
pub fn strip_directives_in_source(
    rel_path: &str,
    source: &str,
    tag_prefix: &str,
) -> (String, usize) {
    let pfx = if tag_prefix.is_empty() {
        "@"
    } else {
        tag_prefix
    };
    if !source.contains(pfx) {
        return (source.to_string(), 0);
    }

    let syntax = CommentSyntax::for_path(rel_path);
    let literal_ranges = if syntax.is_markdown {
        extract_markdown_fence_ranges(source)
    } else {
        extract_zero_multiline_string_ranges_for_path(rel_path, source)
    };

    let raw_lines = split_raw_lines(source);
    if raw_lines.is_empty() {
        return (source.to_string(), 0);
    }

    let had_bom = source.starts_with('\u{feff}');
    let mut out_lines: Vec<(String, String)> = Vec::with_capacity(raw_lines.len());
    let mut total_removed = 0usize;
    let mut pending_block: Option<PendingBlockComment> = None;
    let mut just_omitted_directive = false;

    for rl in &raw_lines {
        let (line, line_start_byte) = if rl.line_no == 1
            && let Some(stripped) = rl.text.strip_prefix('\u{feff}')
        {
            (stripped, rl.start_byte + (rl.text.len() - stripped.len()))
        } else {
            (rl.text, rl.start_byte)
        };
        let eol = rl.eol;

        // 1. Inside an open multi-line `/* ... */` or `<!-- ... -->` comment
        if let Some(mut blk) = pending_block.take() {
            let trimmed_start = line.trim_start_matches([' ', '\t']);
            let indent = &line[..line.len() - trimmed_start.len()];

            if let Some(end_idx) = trimmed_start.find(blk.end_delim) {
                let before = &trimmed_start[..end_idx];
                let after = &trimmed_start[end_idx + blk.end_delim.len()..];
                let before_body = if blk.end_delim == "*/" {
                    before
                        .trim()
                        .strip_prefix('*')
                        .unwrap_or(before.trim())
                        .trim()
                } else {
                    before.trim()
                };

                let after_offset = indent.len() + end_idx + blk.end_delim.len();
                let tail_res = if !after.trim().is_empty() && !syntax.is_markdown {
                    process_code_segment(
                        after,
                        line_start_byte + after_offset,
                        eol,
                        &literal_ranges,
                        syntax,
                        pfx,
                    )
                } else {
                    CodeTailResult {
                        cleaned_code: after.to_string(),
                        removed: 0,
                        opened_block: None,
                    }
                };

                let close_is_dir = is_mela_directive(before_body, pfx);
                if close_is_dir {
                    blk.removed_count += 1;
                } else if !before_body.is_empty() {
                    blk.has_kept_content = true;
                }
                blk.removed_count += tail_res.removed;

                let orig_close = (line.to_string(), eol.to_string());
                blk.orig_lines.push(orig_close);

                // Flush completed block comment
                total_removed += blk.removed_count;
                if let Some(mut next_blk) = tail_res.opened_block {
                    // Rare case: `*/ code /* ...` opened a new multi-line block on the same line!
                    let prefix_line = if !blk.has_kept_content && blk.removed_count > 0 {
                        if blk.code_before_open.trim().is_empty() {
                            format!(
                                "{indent}{}",
                                next_blk.lines[0].0.trim_start_matches([' ', '\t'])
                            )
                        } else {
                            format!(
                                "{} {}",
                                blk.code_before_open.trim_end_matches([' ', '\t']),
                                next_blk.lines[0].0.trim_start_matches([' ', '\t'])
                            )
                        }
                    } else {
                        for item in blk.lines {
                            out_lines.push(item);
                        }
                        let close_prefix = if close_is_dir {
                            format!("{indent}{}", blk.end_delim)
                        } else {
                            format!("{indent}{before}{}", blk.end_delim)
                        };
                        format!("{close_prefix}{}", next_blk.lines[0].0)
                    };
                    next_blk.lines[0].0 = prefix_line;
                    pending_block = Some(next_blk);
                    just_omitted_directive = false;
                    continue;
                }

                if blk.removed_count == 0 {
                    out_lines.extend(blk.orig_lines);
                    just_omitted_directive = false;
                } else if !blk.has_kept_content {
                    let has_before = !blk.code_before_open.trim().is_empty();
                    let has_after = !tail_res.cleaned_code.trim().is_empty();
                    match (has_before, has_after) {
                        (false, false) => {
                            just_omitted_directive = true;
                        }
                        (true, false) => {
                            out_lines.push((
                                blk.code_before_open
                                    .trim_end_matches([' ', '\t'])
                                    .to_string(),
                                eol.to_string(),
                            ));
                            just_omitted_directive = false;
                        }
                        (false, true) => {
                            out_lines.push((
                                format!(
                                    "{indent}{}",
                                    tail_res.cleaned_code.trim_start_matches([' ', '\t'])
                                ),
                                eol.to_string(),
                            ));
                            just_omitted_directive = false;
                        }
                        (true, true) => {
                            out_lines.push((
                                format!(
                                    "{} {}",
                                    blk.code_before_open.trim_end_matches([' ', '\t']),
                                    tail_res.cleaned_code.trim_start_matches([' ', '\t'])
                                ),
                                eol.to_string(),
                            ));
                            just_omitted_directive = false;
                        }
                    }
                } else {
                    out_lines.extend(blk.lines);
                    let close_line = if close_is_dir {
                        format!("{indent}{}{}", blk.end_delim, tail_res.cleaned_code)
                    } else {
                        format!("{indent}{before}{}{}", blk.end_delim, tail_res.cleaned_code)
                    };
                    out_lines.push((close_line, eol.to_string()));
                    just_omitted_directive = false;
                }
                continue;
            }

            // Middle line inside multi-line block comment
            let mid_body = if blk.end_delim == "*/" {
                trimmed_start
                    .strip_prefix('*')
                    .unwrap_or(trimmed_start)
                    .trim()
            } else {
                trimmed_start.trim()
            };
            blk.orig_lines.push((line.to_string(), eol.to_string()));
            if is_mela_directive(mid_body, pfx) {
                blk.removed_count += 1;
            } else {
                if !mid_body.is_empty() {
                    blk.has_kept_content = true;
                }
                blk.lines.push((line.to_string(), eol.to_string()));
            }
            pending_block = Some(blk);
            continue;
        }

        // 2. Check multiline string literal / Markdown fenced code block mask
        if let Some(mask_end) =
            covering_mask_end(line_start_byte, &literal_ranges, syntax.is_markdown)
        {
            let line_end_byte = line_start_byte + line.len();
            if syntax.is_markdown || mask_end >= line_end_byte {
                if !line.trim().is_empty() {
                    just_omitted_directive = false;
                }
                out_lines.push((line.to_string(), eol.to_string()));
                continue;
            }
            let rel = mask_end - line_start_byte;
            if line.is_char_boundary(rel) {
                let tail =
                    process_code_segment(&line[rel..], mask_end, eol, &literal_ranges, syntax, pfx);
                total_removed += tail.removed;
                if let Some(mut next_blk) = tail.opened_block {
                    next_blk.code_before_open =
                        format!("{}{}", &line[..rel], next_blk.code_before_open);
                    next_blk.lines[0].0 = format!("{}{}", &line[..rel], next_blk.lines[0].0);
                    next_blk.orig_lines[0].0 = line.to_string();
                    pending_block = Some(next_blk);
                } else {
                    out_lines.push((
                        format!("{}{}", &line[..rel], tail.cleaned_code),
                        eol.to_string(),
                    ));
                }
                just_omitted_directive = false;
                continue;
            }
        }

        // 3. Blank line handling (collapse duplicate/leading blank line created by stripped block)
        if line.trim().is_empty() {
            let is_orphan_blank = just_omitted_directive
                && (out_lines.is_empty()
                    || out_lines
                        .last()
                        .is_some_and(|(prev, _)| prev.trim().is_empty()));
            if !is_orphan_blank {
                out_lines.push((line.to_string(), eol.to_string()));
                just_omitted_directive = false;
            }
            continue;
        }

        let trimmed_start = line.trim_start_matches([' ', '\t']);
        let indent = &line[..line.len() - trimmed_start.len()];

        // 4. HTML block comment `<!-- ... -->`
        if syntax.html_block
            && let Some(rest) = trimmed_start.strip_prefix("<!--")
        {
            if let Some(end_idx) = rest.find("-->") {
                let body = rest[..end_idx].trim();
                let after = &rest[end_idx + 3..];
                if is_mela_directive(body, pfx) {
                    total_removed += 1;
                    if after.trim().is_empty() {
                        just_omitted_directive = true;
                    } else {
                        out_lines.push((
                            format!("{indent}{}", after.trim_start_matches([' ', '\t'])),
                            eol.to_string(),
                        ));
                        just_omitted_directive = false;
                    }
                    continue;
                }
                if after.trim().is_empty() || syntax.is_markdown {
                    out_lines.push((line.to_string(), eol.to_string()));
                    just_omitted_directive = false;
                    continue;
                }
            } else {
                let body = rest.trim();
                let is_dir = is_mela_directive(body, pfx);
                let first_line = if is_dir {
                    format!("{indent}<!--")
                } else {
                    line.to_string()
                };
                pending_block = Some(PendingBlockComment {
                    end_delim: "-->",
                    code_before_open: String::new(),
                    lines: vec![(first_line, eol.to_string())],
                    orig_lines: vec![(line.to_string(), eol.to_string())],
                    has_kept_content: !is_dir && !body.is_empty(),
                    removed_count: usize::from(is_dir),
                });
                continue;
            }
        }

        if syntax.is_markdown {
            out_lines.push((line.to_string(), eol.to_string()));
            just_omitted_directive = false;
            continue;
        }

        // 5. C-style block comment `/* ... */` or `/** ... */`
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
                let body = after_marker[..end_idx].trim();
                let after = &after_marker[end_idx + 2..];
                if is_mela_directive(body, pfx) {
                    total_removed += 1;
                    if after.trim().is_empty() {
                        just_omitted_directive = true;
                    } else {
                        let after_offset = indent.len() + marker.len() + end_idx + 2;
                        let tail = process_code_segment(
                            after,
                            line_start_byte + after_offset,
                            eol,
                            &literal_ranges,
                            syntax,
                            pfx,
                        );
                        total_removed += tail.removed;
                        if let Some(mut next_blk) = tail.opened_block {
                            next_blk.lines[0].0 = format!(
                                "{indent}{}",
                                next_blk.lines[0].0.trim_start_matches([' ', '\t'])
                            );
                            pending_block = Some(next_blk);
                        } else if !tail.cleaned_code.trim().is_empty() {
                            out_lines.push((
                                format!(
                                    "{indent}{}",
                                    tail.cleaned_code.trim_start_matches([' ', '\t'])
                                ),
                                eol.to_string(),
                            ));
                        } else {
                            just_omitted_directive = true;
                            continue;
                        }
                        just_omitted_directive = false;
                    }
                    continue;
                }
                if after.trim().is_empty() {
                    out_lines.push((line.to_string(), eol.to_string()));
                    just_omitted_directive = false;
                    continue;
                }
            } else {
                let body = after_marker.trim();
                let is_dir = is_mela_directive(body, pfx);
                let first_line = if is_dir {
                    format!("{indent}{marker}")
                } else {
                    line.to_string()
                };
                pending_block = Some(PendingBlockComment {
                    end_delim: "*/",
                    code_before_open: String::new(),
                    lines: vec![(first_line, eol.to_string())],
                    orig_lines: vec![(line.to_string(), eol.to_string())],
                    has_kept_content: !is_dir && !body.is_empty(),
                    removed_count: usize::from(is_dir),
                });
                continue;
            }
        }

        // 6. Single-line `//` (`///`, `//!`, `//`)
        if syntax.slash_line && trimmed_start.starts_with("//") {
            let marker_len = if trimmed_start.starts_with("///") || trimmed_start.starts_with("//!")
            {
                3
            } else {
                2
            };
            let body = trimmed_start[marker_len..].trim();
            if is_mela_directive(body, pfx) {
                total_removed += 1;
                just_omitted_directive = true;
                continue;
            }
            out_lines.push((line.to_string(), eol.to_string()));
            just_omitted_directive = false;
            continue;
        }

        // 7. Single-line `#` (preserving line-1 shebang `#!` and Rust attributes `#[` / `#![`)
        if syntax.hash_line
            && let Some(rest) = trimmed_start.strip_prefix('#')
            && !(rl.line_no == 1 && rest.starts_with('!'))
            && !rest.starts_with('[')
            && !rest.starts_with("![")
        {
            if is_mela_directive(rest.trim(), pfx) {
                total_removed += 1;
                just_omitted_directive = true;
                continue;
            }
            out_lines.push((line.to_string(), eol.to_string()));
            just_omitted_directive = false;
            continue;
        }

        // 8. Single-line `--`
        if syntax.dash_line
            && let Some(rest) = trimmed_start.strip_prefix("--")
            && !rest.starts_with('>')
        {
            if is_mela_directive(rest.trim(), pfx) {
                total_removed += 1;
                just_omitted_directive = true;
                continue;
            }
            out_lines.push((line.to_string(), eol.to_string()));
            just_omitted_directive = false;
            continue;
        }

        // 9. Code line with optional trailing inline directive or opening block comment
        let tail = process_code_segment(line, line_start_byte, eol, &literal_ranges, syntax, pfx);
        total_removed += tail.removed;
        if let Some(blk) = tail.opened_block {
            pending_block = Some(blk);
        } else {
            out_lines.push((tail.cleaned_code, eol.to_string()));
        }
        just_omitted_directive = false;
    }

    // Unclosed block comment at EOF
    if let Some(blk) = pending_block.take() {
        total_removed += blk.removed_count;
        if blk.removed_count == 0 {
            out_lines.extend(blk.orig_lines);
        } else if blk.has_kept_content {
            out_lines.extend(blk.lines);
        } else if !blk.code_before_open.trim().is_empty() {
            let last_eol = blk
                .orig_lines
                .last()
                .map(|(_, e)| e.clone())
                .unwrap_or_default();
            out_lines.push((
                blk.code_before_open
                    .trim_end_matches([' ', '\t'])
                    .to_string(),
                last_eol,
            ));
        }
    }

    if total_removed == 0 {
        return (source.to_string(), 0);
    }

    let mut rendered = String::with_capacity(source.len());
    if had_bom && !out_lines.is_empty() {
        rendered.push('\u{feff}');
    }
    for (txt, eol) in out_lines {
        rendered.push_str(&txt);
        rendered.push_str(&eol);
    }
    (rendered, total_removed)
}

fn normalize_lexical_path(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in p.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push(comp);
                }
            }
            other => out.push(other),
        }
    }
    out
}

fn normalize_glob_str(raw: &str) -> (String, bool) {
    let slash = raw.trim().replace('\\', "/");
    let mut s = slash.as_str();
    while let Some(rest) = s.strip_prefix("./") {
        s = rest;
    }
    let trailing_slash = s.ends_with('/');
    let clean = s.trim_end_matches('/').to_string();
    (clean, trailing_slash)
}

fn build_glob_set(patterns: &[String]) -> Result<GlobSet> {
    let mut builder = GlobSetBuilder::new();
    for raw in patterns {
        let (p, trailing_slash) = normalize_glob_str(raw);
        if p.is_empty() {
            continue;
        }
        builder.add(Glob::new(&p)?);
        let literal = !p.contains(['*', '?', '[', '{']);
        if (trailing_slash || literal) && !p.ends_with("/**") && p != "**" {
            builder.add(Glob::new(&format!("{p}/**"))?);
        }
    }
    Ok(builder.build()?)
}

fn build_dir_prune_glob_set(patterns: &[String]) -> Result<GlobSet> {
    let mut builder = GlobSetBuilder::new();
    for raw in patterns {
        let (p, trailing_slash) = normalize_glob_str(raw);
        let literal = !p.contains(['*', '?', '[', '{']);
        let prefix = p
            .strip_suffix("/**")
            .or((trailing_slash || literal).then_some(p.as_str()));
        if let Some(prefix) = prefix
            && !prefix.is_empty()
        {
            builder.add(Glob::new(prefix)?);
        }
    }
    Ok(builder.build()?)
}

fn build_melaignore_matcher(root: &Path) -> Option<Gitignore> {
    let melaignore = root.join(".melaignore");
    if !melaignore.is_file() {
        return None;
    }
    let mut builder = GitignoreBuilder::new(root);
    let _ = builder.add(melaignore);
    builder.build().ok()
}

/// Exports a clean copy of `root` into `out_dir` with `.mela/`, `.melaignore`, and all
/// Meta-lang comment directives removed while keeping ordinary comments and project files intact.
pub fn strip_workspace(
    root: &Path,
    out_dir: &Path,
    cfg: &MelaConfig,
    opts: StripOptions,
) -> Result<StripSummary> {
    let abs_root = root
        .canonicalize()
        .unwrap_or_else(|_| normalize_lexical_path(root));
    let abs_out = if out_dir.exists() {
        out_dir
            .canonicalize()
            .unwrap_or_else(|_| normalize_lexical_path(out_dir))
    } else if let Some(parent) = out_dir.parent()
        && parent.exists()
    {
        let can_parent = parent
            .canonicalize()
            .unwrap_or_else(|_| normalize_lexical_path(parent));
        match out_dir.file_name() {
            Some(name) => can_parent.join(name),
            None => can_parent,
        }
    } else {
        normalize_lexical_path(out_dir)
    };

    if abs_out == abs_root || abs_root.starts_with(&abs_out) {
        bail!(
            "output directory `{}` cannot be the project root or one of its ancestors",
            abs_out.display()
        );
    }

    if abs_out.exists() {
        if !abs_out.is_dir() {
            bail!(
                "output path `{}` already exists and is not a directory",
                abs_out.display()
            );
        }
        if !opts.force
            && fs::read_dir(&abs_out)
                .with_context(|| format!("failed to read `{}`", abs_out.display()))?
                .next()
                .is_some()
        {
            bail!(
                "output directory `{}` already exists and is not empty (pass `--force` to overwrite)",
                abs_out.display()
            );
        }
    }

    let exclude_set = build_glob_set(&cfg.project.exclude)?;
    let exclude_dir_set = build_dir_prune_glob_set(&cfg.project.exclude)?;
    let include_set = if cfg.project.include.is_empty() {
        None
    } else {
        Some(build_glob_set(&cfg.project.include)?)
    };
    let melaignore_matcher = build_melaignore_matcher(&abs_root);

    // Collect source files BEFORE creating `abs_out` so an output path inside `root` never recurses into itself
    let root_for_filter = abs_root.clone();
    let out_for_filter = abs_out.clone();
    let prune_build_dirs = !opts.no_gitignore;
    let strip_nested_mela = opts.all_files;

    let mut wb = WalkBuilder::new(&abs_root);
    wb.current_dir(&abs_root)
        .hidden(false)
        .parents(false)
        .git_ignore(!opts.no_gitignore)
        .git_exclude(!opts.no_gitignore);
    if !opts.no_gitignore {
        let root_gitignore = abs_root.join(".gitignore");
        if root_gitignore.is_file() {
            let _ = wb.add_ignore(root_gitignore);
        }
    }
    wb.filter_entry(move |entry| {
        let p = entry.path();
        if p == out_for_filter || p.starts_with(&out_for_filter) {
            return false;
        }
        if entry.file_type().is_some_and(|ft| ft.is_dir()) {
            let name = entry.file_name().to_string_lossy();
            if name == ".git" {
                return false;
            }
            let rel = to_rel_slash_path(&root_for_filter, p);
            if rel == MELA_DIR || (strip_nested_mela && name == MELA_DIR) {
                return false;
            }
            if prune_build_dirs && exclude_dir_set.is_match(&rel) {
                return false;
            }
        }
        true
    });

    let mut files: Vec<PathBuf> = Vec::new();
    for entry in wb.build().flatten() {
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        let rel = to_rel_slash_path(&abs_root, p);
        if rel == ".melaignore"
            || rel.starts_with(".git/")
            || rel.starts_with(".mela/")
            || (opts.all_files && (rel.ends_with("/.melaignore") || rel.contains("/.mela/")))
        {
            continue;
        }
        if !opts.no_gitignore && exclude_set.is_match(&rel) {
            continue;
        }
        files.push(p.to_path_buf());
    }
    files.sort();
    files.dedup();

    fs::create_dir_all(&abs_out)
        .with_context(|| format!("failed to create output directory `{}`", abs_out.display()))?;

    let mut copied_files = 0usize;
    let mut stripped_files = 0usize;
    let mut removed_directives = 0usize;

    for src_path in &files {
        let rel = to_rel_slash_path(&abs_root, src_path);
        let dst_path = abs_out.join(src_path.strip_prefix(&abs_root).unwrap_or(src_path));
        if let Some(parent) = dst_path.parent() {
            fs::create_dir_all(parent)?;
        }

        let should_strip = if opts.all_files {
            true
        } else {
            let ignored_by_mela = melaignore_matcher
                .as_ref()
                .is_some_and(|gi| gi.matched_path_or_any_parents(src_path, false).is_ignore());
            !ignored_by_mela
                && !exclude_set.is_match(&rel)
                && include_set.as_ref().is_none_or(|inc| inc.is_match(&rel))
        };

        let bytes = fs::read(src_path)
            .with_context(|| format!("failed to read `{}`", src_path.display()))?;
        let sample_len = bytes.len().min(8192);
        let is_binary = bytes[..sample_len].contains(&0);

        if should_strip
            && !is_binary
            && let Ok(source) = String::from_utf8(bytes.clone())
        {
            let (cleaned, count) =
                strip_directives_in_source(&rel, &source, &cfg.annotation.tag_prefix);
            if count > 0 {
                stripped_files += 1;
                removed_directives += count;
                fs::write(&dst_path, cleaned.as_bytes())
                    .with_context(|| format!("failed to write `{}`", dst_path.display()))?;
            } else {
                fs::write(&dst_path, &bytes)
                    .with_context(|| format!("failed to write `{}`", dst_path.display()))?;
            }
        } else {
            fs::write(&dst_path, &bytes)
                .with_context(|| format!("failed to write `{}`", dst_path.display()))?;
        }

        if let Ok(meta) = fs::metadata(src_path) {
            let _ = fs::set_permissions(&dst_path, meta.permissions());
        }
        copied_files += 1;
    }

    Ok(StripSummary {
        root: abs_root.display().to_string(),
        output_dir: abs_out.display().to_string(),
        copied_files,
        stripped_files,
        removed_directives,
    })
}
