// @scope.file core.impact
// @hash sha256:53f51c681a862ad9
// @implements spec.architecture sha256:d279535e138ccd5f
// @implements spec.brownfield sha256:4e5b07c8e9446a1f
// @ref default core.index sha256:0962b45d68fe0215
// @ref default core.model sha256:2582de1523e27248
// @ref default render.text sha256:ea0d3334f7e58b98
// Maps `git diff` hunks and untracked files onto Meta-lang Scopes, reverse downstream callers, and untracked implementation candidates.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::index::ProjectIndex;
use crate::model::{RelationKind, Scope};
use crate::render::text::Painter;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TouchedScope {
    pub id: String,
    pub kind: String,
    pub location: String,
    pub hash_valid: bool,
    pub intent: String,
    pub implements: Vec<String>,
    pub changed_lines: Vec<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImpactedCaller {
    pub id: String,
    pub depth: usize,
    pub relation: String,
    pub via: String,
    pub location: String,
    pub ref_location: String,
    pub intent: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UntrackedChange {
    pub file: String,
    pub changed_lines: Vec<usize>,
    pub symbols: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImpactReport {
    pub root: String,
    pub diff_mode: String,
    pub changed_files: Vec<String>,
    pub touched_scopes: Vec<TouchedScope>,
    pub impacted_callers: Vec<ImpactedCaller>,
    pub untracked_changes: Vec<UntrackedChange>,
}

/// Root-relative file path -> sorted list of inclusive 1-based `(start_line, end_line)` diff hunks.
pub type DiffHunkMap = BTreeMap<String, Vec<(usize, usize)>>;

/// Parse `git diff --unified=0 --no-color` output into `rel_path -> Vec<(start_line, end_line)>`.
/// Pure function so diff parsing is unit-testable without invoking git.
pub fn parse_unified_diff_hunks(diff: &str) -> DiffHunkMap {
    let mut map: DiffHunkMap = BTreeMap::new();
    let mut current_file: Option<String> = None;

    for raw_line in diff.lines() {
        let line = raw_line.trim_end_matches('\r');
        if let Some(rest) = line.strip_prefix("+++ ") {
            let trimmed = rest.trim();
            if trimmed == "/dev/null" {
                current_file = None;
            } else {
                let unquoted = trimmed.trim_matches('"');
                let rel = unquoted
                    .strip_prefix("b/")
                    .unwrap_or(unquoted)
                    .replace('\\', "/");
                current_file = Some(rel);
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("@@ ")
            && let Some(file) = current_file.as_ref()
            && let Some(plus_idx) = rest.find('+')
        {
            let after_plus = &rest[plus_idx + 1..];
            let token = after_plus
                .split(|c: char| c.is_whitespace() || c == '@')
                .next()
                .unwrap_or("");
            let (start, count) = if let Some((s, c)) = token.split_once(',') {
                (
                    s.parse::<usize>().unwrap_or(1),
                    c.parse::<usize>().unwrap_or(0),
                )
            } else {
                (token.parse::<usize>().unwrap_or(1), 1)
            };
            let span = if count == 0 {
                // Pure deletion anchored at line `start` (at least line 1).
                let anchor = start.max(1);
                (anchor, anchor)
            } else {
                (start.max(1), start.saturating_add(count).saturating_sub(1))
            };
            map.entry(file.clone()).or_default().push(span);
        }
    }
    map
}

pub fn collect_git_diff_changes(
    root: &Path,
    base: Option<&str>,
    staged: bool,
) -> Result<(String, DiffHunkMap)> {
    let mut diff_args: Vec<&str> = vec![
        "diff",
        "--relative",
        "--unified=0",
        "--no-color",
        "--no-renames",
    ];
    let diff_mode = if let Some(b) = base {
        diff_args.push(b);
        format!("base:{b}")
    } else if staged {
        diff_args.push("--cached");
        "staged".to_string()
    } else {
        // Diff working tree + index against HEAD when HEAD exists; otherwise fall back to unstaged diff.
        let has_head = Command::new("git")
            .current_dir(root)
            .args(["rev-parse", "--verify", "HEAD"])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
        if has_head {
            diff_args.push("HEAD");
        }
        "working-tree".to_string()
    };

    let output = Command::new("git")
        .current_dir(root)
        .args(&diff_args)
        .output()
        .with_context(|| "failed to execute `git diff` (ensure git is installed and root is a git repository)")?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        bail!("`git {}` failed: {}", diff_args.join(" "), stderr.trim());
    }
    let diff_stdout = String::from_utf8_lossy(&output.stdout);
    let mut changes = parse_unified_diff_hunks(&diff_stdout);

    // Include newly created untracked files in working-tree mode so newly authored files
    // surface immediately in impact / untracked onboarding reports.
    if base.is_none() && !staged {
        let untracked = Command::new("git")
            .current_dir(root)
            .args(["ls-files", "--others", "--exclude-standard"])
            .output();
        if let Ok(out) = untracked
            && out.status.success()
        {
            for raw in String::from_utf8_lossy(&out.stdout).lines() {
                let rel = raw.trim().replace('\\', "/");
                if rel.is_empty() || changes.contains_key(&rel) {
                    continue;
                }
                let line_count = fs::read_to_string(root.join(&rel))
                    .map(|s| s.lines().count().max(1))
                    .unwrap_or(1);
                changes.insert(rel, vec![(1, line_count)]);
            }
        }
    }

    Ok((diff_mode, changes))
}

fn expand_lines(spans: &[(usize, usize)]) -> BTreeSet<usize> {
    let mut lines = BTreeSet::new();
    for &(s, e) in spans {
        for ln in s..=e {
            lines.insert(ln);
        }
    }
    lines
}

pub fn build_impact_report(
    root: &Path,
    index: &ProjectIndex,
    diff_mode: String,
    raw_changes: &DiffHunkMap,
    include_code: bool,
) -> ImpactReport {
    let scanned_set: BTreeSet<&str> = index
        .scanned_file_paths
        .iter()
        .map(String::as_str)
        .collect();
    let scopes_by_file: BTreeMap<&str, Vec<&Scope>> = {
        let mut map: BTreeMap<&str, Vec<&Scope>> = BTreeMap::new();
        for s in index.scopes.values() {
            map.entry(s.span.file.as_str()).or_default().push(s);
        }
        map
    };

    let mut changed_files = Vec::new();
    let mut touched_map: BTreeMap<String, BTreeSet<usize>> = BTreeMap::new();
    let mut untracked_changes = Vec::new();

    for (file, spans) in raw_changes {
        // Skip files excluded by `.melaignore` / binary filters / non-project files.
        if !scanned_set.contains(file.as_str()) && !scopes_by_file.contains_key(file.as_str()) {
            continue;
        }
        changed_files.push(file.clone());
        let file_scopes = scopes_by_file
            .get(file.as_str())
            .map(Vec::as_slice)
            .unwrap_or(&[]);

        let changed_line_set = expand_lines(spans);
        let mut uncovered_lines = Vec::new();

        for &ln in &changed_line_set {
            // Find all scopes covering this line; prefer the innermost scope(s) if nested,
            // while also recording parent scopes if the line belongs directly to them.
            let covering: Vec<&Scope> = file_scopes
                .iter()
                .copied()
                .filter(|s| s.span.start_line <= ln && ln <= s.span.end_line)
                .collect();
            if covering.is_empty() {
                uncovered_lines.push(ln);
            } else {
                let min_len = covering
                    .iter()
                    .map(|s| s.span.end_line.saturating_sub(s.span.start_line))
                    .min()
                    .unwrap_or(usize::MAX);
                for s in covering {
                    if s.span.end_line.saturating_sub(s.span.start_line) == min_len {
                        touched_map.entry(s.id.clone()).or_default().insert(ln);
                    }
                }
            }
        }

        if !uncovered_lines.is_empty() {
            let mut syms: Vec<String> = index
                .symbols
                .iter()
                .filter(|sym| {
                    sym.file == *file
                        && uncovered_lines
                            .iter()
                            .any(|&ln| sym.start_line <= ln && ln <= sym.end_line)
                })
                .map(|sym| {
                    format!(
                        "[{}] {} (L{}-L{})",
                        sym.kind, sym.name, sym.start_line, sym.end_line
                    )
                })
                .collect();
            syms.sort();
            syms.dedup();
            untracked_changes.push(UntrackedChange {
                file: file.clone(),
                changed_lines: uncovered_lines,
                symbols: syms,
            });
        }
    }

    let mut file_lines_cache: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut touched_scopes = Vec::new();
    for (scope_id, lines_set) in &touched_map {
        let Some(scope) = index.scopes.get(scope_id) else {
            continue;
        };
        let hash_valid = scope
            .declared_hash
            .as_ref()
            .is_some_and(|d| d.raw == scope.computed_hash);
        let changed_lines: Vec<usize> = lines_set.iter().copied().collect();
        let code = if include_code {
            let lines = file_lines_cache
                .entry(scope.span.file.clone())
                .or_insert_with(|| {
                    fs::read_to_string(root.join(&scope.span.file))
                        .map(|s| s.lines().map(str::to_string).collect())
                        .unwrap_or_default()
                });
            let mut snippet_lines = BTreeSet::new();
            for &ln in &changed_lines {
                let lo = ln.saturating_sub(1).max(scope.span.start_line);
                let hi = (ln + 1).min(scope.span.end_line).min(lines.len());
                for x in lo..=hi {
                    snippet_lines.insert(x);
                }
            }
            let rendered: Vec<String> = snippet_lines
                .into_iter()
                .take(40)
                .filter_map(|ln| {
                    lines.get(ln.saturating_sub(1)).map(|txt| {
                        let marker = if lines_set.contains(&ln) { ">" } else { " " };
                        format!("{marker} {ln:>4} | {txt}")
                    })
                })
                .collect();
            Some(rendered)
        } else {
            None
        };

        touched_scopes.push(TouchedScope {
            id: scope.id.clone(),
            kind: scope.kind.clone(),
            location: format!(
                "{}:{}-{}",
                scope.span.file, scope.span.start_line, scope.span.end_line
            ),
            hash_valid,
            intent: scope.intent.clone(),
            implements: scope.implements.iter().map(|i| i.target.clone()).collect(),
            changed_lines,
            code,
        });
    }

    // BFS over reverse edges from touched Scopes to compute direct & transitive impacted callers.
    let mut incoming_by_target: BTreeMap<&str, Vec<&crate::model::GraphEdge>> = BTreeMap::new();
    for edge in &index.edges {
        if matches!(edge.kind, RelationKind::Depends | RelationKind::Implements) {
            incoming_by_target
                .entry(edge.to.as_str())
                .or_default()
                .push(edge);
        }
    }

    let mut visited: BTreeSet<String> = touched_map.keys().cloned().collect();
    let mut queue: VecDeque<(String, usize)> =
        touched_map.keys().map(|id| (id.clone(), 0usize)).collect();
    let mut impacted_callers = Vec::new();

    while let Some((cur, depth)) = queue.pop_front() {
        if depth >= 4 {
            continue;
        }
        let Some(inc_edges) = incoming_by_target.get(cur.as_str()) else {
            continue;
        };
        for edge in inc_edges {
            if !visited.insert(edge.from.clone()) {
                continue;
            }
            let Some(caller_scope) = index.scopes.get(&edge.from) else {
                continue;
            };
            let rel = match edge.kind {
                RelationKind::Implements => "implements",
                RelationKind::Depends => "calls",
                RelationKind::Contains => "contains",
            };
            impacted_callers.push(ImpactedCaller {
                id: caller_scope.id.clone(),
                depth: depth + 1,
                relation: rel.to_string(),
                via: cur.clone(),
                location: format!(
                    "{}:{}-{}",
                    caller_scope.span.file,
                    caller_scope.span.start_line,
                    caller_scope.span.end_line
                ),
                ref_location: edge.location.clone(),
                intent: caller_scope.intent.clone(),
            });
            queue.push_back((caller_scope.id.clone(), depth + 1));
        }
    }

    impacted_callers.sort_by(|a, b| a.depth.cmp(&b.depth).then_with(|| a.id.cmp(&b.id)));

    ImpactReport {
        root: root.display().to_string(),
        diff_mode,
        changed_files,
        touched_scopes,
        impacted_callers,
        untracked_changes,
    }
}

pub fn format_impact_styled(report: &ImpactReport, p: Painter) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "{} ({}, {} changed file(s))",
        p.bold("Git Diff Impact Analysis"),
        report.diff_mode,
        report.changed_files.len()
    );
    let _ = writeln!(out, "Root: {}", p.dim(&report.root));

    if report.changed_files.is_empty() {
        let _ = writeln!(out, "\nNo tracked or scannable file changes detected.");
        return out;
    }

    let _ = writeln!(
        out,
        "\n{} ({}):",
        p.bold("Touched Scopes"),
        report.touched_scopes.len()
    );
    if report.touched_scopes.is_empty() {
        let _ = writeln!(out, "  <none>");
    } else {
        for ts in &report.touched_scopes {
            let status = if ts.hash_valid {
                p.green("[VALID]")
            } else {
                p.yellow("[HASH STALE -> run `mela hash --write`]")
            };
            let _ = writeln!(
                out,
                "  * {} ({}) @ {} {}",
                p.cyan(&ts.id),
                ts.kind,
                p.dim(&ts.location),
                status
            );
            if !ts.implements.is_empty() {
                let _ = writeln!(out, "    implements: {}", ts.implements.join(", "));
            }
            if !ts.intent.trim().is_empty() {
                let first_line = ts.intent.lines().next().unwrap_or("").trim();
                let _ = writeln!(out, "    intent: {first_line}");
            }
            if let Some(code) = &ts.code {
                for cl in code {
                    let _ = writeln!(out, "    {cl}");
                }
            }
        }
    }

    let _ = writeln!(
        out,
        "\n{} ({}):",
        p.bold("Impacted Downstream Callers"),
        report.impacted_callers.len()
    );
    if report.impacted_callers.is_empty() {
        let _ = writeln!(out, "  <none>");
    } else {
        for caller in &report.impacted_callers {
            let _ = writeln!(
                out,
                "  [d={}] {} ({} -> {}) @ {} (ref at {})",
                caller.depth,
                p.cyan(&caller.id),
                caller.relation,
                caller.via,
                p.dim(&caller.location),
                p.dim(&caller.ref_location)
            );
            if !caller.intent.trim().is_empty() {
                let first_line = caller.intent.lines().next().unwrap_or("").trim();
                let _ = writeln!(out, "        intent: {first_line}");
            }
        }
    }

    if !report.untracked_changes.is_empty() {
        let _ = writeln!(
            out,
            "\n{} ({} — consider onboarding with `@scope`):",
            p.yellow("Untracked Implementation Changes"),
            report.untracked_changes.len()
        );
        for uc in &report.untracked_changes {
            let line_preview = summarize_line_numbers(&uc.changed_lines);
            let _ = writeln!(out, "  ! {} ({})", uc.file, line_preview);
            for sym in &uc.symbols {
                let _ = writeln!(out, "      {sym}");
            }
        }
    }

    out
}

fn summarize_line_numbers(lines: &[usize]) -> String {
    if lines.is_empty() {
        return String::new();
    }
    let mut parts = Vec::new();
    let mut start = lines[0];
    let mut prev = lines[0];
    for &ln in &lines[1..] {
        if ln == prev + 1 {
            prev = ln;
        } else {
            parts.push(if start == prev {
                format!("L{start}")
            } else {
                format!("L{start}-L{prev}")
            });
            start = ln;
            prev = ln;
        }
    }
    parts.push(if start == prev {
        format!("L{start}")
    } else {
        format!("L{start}-L{prev}")
    });
    if parts.len() > 6 {
        let omitted = parts.len() - 6;
        parts.truncate(6);
        parts.push(format!("... (+{omitted} more)"));
    }
    parts.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_unified_diff_hunks_for_adds_edits_and_deletions() {
        let diff = "\
diff --git a/src/foo.rs b/src/foo.rs
--- a/src/foo.rs
+++ b/src/foo.rs
@@ -10,0 +11,3 @@
+line11
+line12
+line13
@@ -25,2 +28,0 @@
-old25
-old26
diff --git a/src/bar.ts b/src/bar.ts
--- a/src/bar.ts
+++ b/src/bar.ts
@@ -4 +4 @@
-old
+new
";
        let hunks = parse_unified_diff_hunks(diff);
        assert_eq!(hunks.get("src/foo.rs"), Some(&vec![(11, 13), (28, 28)]));
        assert_eq!(hunks.get("src/bar.ts"), Some(&vec![(4, 4)]));
    }
}
