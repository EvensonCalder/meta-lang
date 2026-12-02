// @scope.file render.text
// @hash sha256:ea0d3334f7e58b98
// @ref default core.graph sha256:bf8d16d10e4b87e9
// @ref default core.model sha256:2582de1523e27248
// @ref default core.validator sha256:812e707b8dffd5a6
// Terminal renderer for check diagnostics, compact context views, inspect (with optional code/dep/caller blocks), and trees.

use std::collections::{BTreeSet, HashMap};
use std::fmt::Write;

use crate::graph::{ContextView, GraphData, GraphExpand, GraphNode, InspectView, NavDirection};
use crate::model::{RelationKind, Severity};
use crate::validator::CheckReport;

#[derive(Debug, Clone, Copy)]
pub struct Painter {
    pub color: bool,
}

impl Painter {
    pub fn new(color: bool) -> Self {
        Self { color }
    }

    fn paint(&self, code: &str, text: &str) -> String {
        if self.color {
            format!("\x1b[{code}m{text}\x1b[0m")
        } else {
            text.to_string()
        }
    }

    pub fn bold(&self, s: &str) -> String {
        self.paint("1", s)
    }
    pub fn dim(&self, s: &str) -> String {
        self.paint("2", s)
    }
    pub fn red(&self, s: &str) -> String {
        self.paint("31;1", s)
    }
    pub fn green(&self, s: &str) -> String {
        self.paint("32;1", s)
    }
    pub fn yellow(&self, s: &str) -> String {
        self.paint("33;1", s)
    }
    pub fn cyan(&self, s: &str) -> String {
        self.paint("36;1", s)
    }
}

pub fn format_check_report(report: &CheckReport) -> String {
    format_check_report_styled(report, Painter::new(false))
}

pub fn format_check_report_styled(report: &CheckReport, p: Painter) -> String {
    let mut out = String::new();

    if !report.diagnostics.is_empty() && !report.root.is_empty() {
        let _ = writeln!(out, "{} {}", p.dim("Root:"), report.root);
    }

    for d in &report.diagnostics {
        let sev_tag = match d.severity {
            Severity::Error => p.red("[ERROR]"),
            Severity::Warning => p.yellow("[WARN ]"),
            Severity::Info => p.cyan("[INFO ]"),
        };
        let loc = match (&d.file, d.line) {
            (Some(f), Some(l)) => format!("{f}:{l}"),
            (Some(f), None) => f.clone(),
            _ => "<project>".to_string(),
        };
        let _ = writeln!(
            out,
            "{sev_tag} {} at {}: {}",
            p.bold(&format!("{:?}", d.code)),
            p.dim(&loc),
            d.message
        );
        if let (Some(l), Some(snip)) = (d.line, report.snippets.get(&loc)) {
            let _ = writeln!(out, "        {} {snip}", p.dim(&format!("line {l}:")));
        }
        if let Some(hint) = &d.hint {
            let _ = writeln!(out, "        {} {hint}", p.dim("hint:"));
        }
    }

    if report.valid {
        let _ = writeln!(
            out,
            "{}: {} file(s) scanned, {} scope(s), {} reference(s) verified ({} warning(s)).",
            p.green("OK"),
            report.scanned_files,
            report.scope_count,
            report.reference_count,
            report.warning_count
        );
    } else {
        let _ = writeln!(
            out,
            "{}: {} error(s), {} warning(s) across {} scope(s) and {} reference(s).",
            p.red("FAILED"),
            report.error_count,
            report.warning_count,
            report.scope_count,
            report.reference_count
        );
    }
    out
}

pub fn format_inspect(view: &InspectView) -> String {
    format_inspect_styled(view, Painter::new(false))
}

pub fn format_inspect_styled(view: &InspectView, p: Painter) -> String {
    let mut out = String::new();
    let s = &view.scope;

    let _ = writeln!(out, "Scope:      {} ({})", p.cyan(&s.id), s.kind);
    if !view.root.is_empty() {
        let _ = writeln!(out, "Root:       {}", p.dim(&view.root));
    }
    let _ = writeln!(
        out,
        "Location:   {}",
        p.dim(&format!(
            "{}:{}-{}",
            s.span.file, s.span.start_line, s.span.end_line
        ))
    );
    let decl_str = s
        .declared_hash
        .as_ref()
        .map(|d| d.raw.as_str())
        .unwrap_or("<missing>");
    let status = if view.hash_valid {
        p.green("[VALID]")
    } else {
        p.red("[MISMATCH/MISSING]")
    };
    let _ = writeln!(out, "Computed:   {}", s.computed_hash);
    let _ = writeln!(out, "Declared:   {decl_str} {status}");

    if let Some(parent) = &s.parent {
        let _ = writeln!(out, "Parent:     {parent}");
    }
    if !s.children.is_empty() {
        let _ = writeln!(out, "Children:   {}", s.children.join(", "));
    }
    if !s.implements.is_empty() {
        let imps = s
            .implements
            .iter()
            .map(|i| match &i.declared_hash {
                Some(h) => format!("{} ({h})", i.target),
                None => i.target.clone(),
            })
            .collect::<Vec<_>>()
            .join(", ");
        let _ = writeln!(out, "Implements: {imps}");
    }
    if !view.implemented_by.is_empty() {
        let _ = writeln!(out, "RealizedBy: {}", view.implemented_by.join(", "));
    }
    if !view.scc_cycle_peers.is_empty() {
        let _ = writeln!(out, "SCC Cycle:  [{}]", view.scc_cycle_peers.join(" <-> "));
    }

    let _ = writeln!(out, "\n{}:", p.bold("Intent"));
    if s.intent.trim().is_empty() {
        let _ = writeln!(out, "  <empty>");
    } else {
        for line in s.intent.lines() {
            let _ = writeln!(out, "  {line}");
        }
    }

    if !view.outgoing_dependencies.is_empty() {
        let _ = writeln!(
            out,
            "\n{} ({}):",
            p.bold("Direct Dependencies"),
            view.outgoing_dependencies.len()
        );
        for dep in &view.outgoing_dependencies {
            let state = if dep.stale {
                p.red("[STALE]")
            } else {
                p.green("[OK]")
            };
            let ver = dep.declared_version.as_deref().unwrap_or("<missing>");
            let _ = writeln!(
                out,
                "  -> {} {state} ({ver}) at {}",
                p.cyan(&dep.to),
                p.dim(&dep.location)
            );
            if !dep.intent.is_empty() {
                let _ = writeln!(out, "     reason: {}", dep.intent.replace('\n', " "));
            }
        }
    }

    if !view.incoming_references.is_empty() {
        let _ = writeln!(
            out,
            "\n{} ({}):",
            p.bold("Referenced By"),
            view.incoming_references.len()
        );
        for inc in &view.incoming_references {
            let state = if inc.stale {
                p.red("[STALE]")
            } else {
                p.green("[OK]")
            };
            let rel = match inc.kind {
                RelationKind::Implements => "implements",
                RelationKind::Depends => "calls",
                RelationKind::Contains => "contains",
            };
            let ver = inc.declared_version.as_deref().unwrap_or("<none>");
            let _ = writeln!(
                out,
                "  <- {} ({rel}) {state} ({ver}) at {}",
                p.cyan(&inc.from),
                p.dim(&inc.location)
            );
            if !inc.intent.is_empty() {
                let _ = writeln!(out, "     reason: {}", inc.intent.replace('\n', " "));
            }
        }
    }

    if let Some(code) = &view.code {
        let _ = writeln!(
            out,
            "\n{} ({}:{}-{}, {} line(s)):",
            p.bold("Source Code"),
            code.file,
            code.start_line,
            code.end_line,
            code.total_lines
        );
        for line in &code.lines {
            let _ = writeln!(out, "  {line}");
        }
        if code.truncated {
            let remaining = code.total_lines.saturating_sub(code.lines.len());
            let _ = writeln!(
                out,
                "  {}",
                p.dim(&format!(
                    "... ({remaining} more line(s) truncated; pass `--max-lines 0` for full scope)"
                ))
            );
        }
    }

    if !view.dep_details.is_empty() {
        let _ = writeln!(
            out,
            "\n{} ({}):",
            p.bold("Dependency Details"),
            view.dep_details.len()
        );
        for dep in &view.dep_details {
            let _ = writeln!(
                out,
                "  -> {} ({}) @ {}",
                p.cyan(&dep.id),
                dep.relation,
                p.dim(&dep.location)
            );
            if !dep.intent.trim().is_empty() {
                let first = dep.intent.lines().next().unwrap_or("").trim();
                let _ = writeln!(out, "     intent: {first}");
            }
            if let Some(code) = &dep.code {
                for line in &code.lines {
                    let _ = writeln!(out, "     {line}");
                }
                if code.truncated {
                    let _ = writeln!(out, "     {}", p.dim("... (truncated)"));
                }
            }
        }
    }

    if !view.caller_details.is_empty() {
        let _ = writeln!(
            out,
            "\n{} ({}):",
            p.bold("Caller Context"),
            view.caller_details.len()
        );
        for caller in &view.caller_details {
            let _ = writeln!(
                out,
                "  <- {} ({}) @ {}",
                p.cyan(&caller.id),
                caller.relation,
                p.dim(&caller.location)
            );
            if !caller.intent.trim().is_empty() {
                let first = caller.intent.lines().next().unwrap_or("").trim();
                let _ = writeln!(out, "     intent: {first}");
            }
            if let Some(code) = &caller.code {
                for line in &code.lines {
                    let _ = writeln!(out, "     {line}");
                }
            }
        }
    }

    out
}

pub fn format_context(view: &ContextView, markdown: bool) -> String {
    format_context_styled(view, markdown, Painter::new(false))
}

pub fn format_context_styled(view: &ContextView, markdown: bool, p: Painter) -> String {
    let mut out = String::new();
    let mode_label = if view.reverse {
        "reverse (upward impact & design)"
    } else {
        "top-down"
    };
    let focus_label = view.focus.as_deref().unwrap_or("<project-roots>");

    if markdown {
        let _ = writeln!(
            out,
            "# Context: `{}` ({}, max_depth={})",
            focus_label, mode_label, view.max_depth
        );
        if !view.root.is_empty() {
            let _ = writeln!(out, "- **Root**: `{}`", view.root);
        }
    } else {
        let _ = writeln!(
            out,
            "=== Context: {} | mode: {} | depth: {} | ~{} tokens ===",
            p.bold(focus_label),
            mode_label,
            view.max_depth,
            view.estimated_tokens
        );
        if !view.root.is_empty() {
            let _ = writeln!(out, "{} {}", p.dim("Root:"), view.root);
        }
    }

    for item in &view.items {
        let validity = if item.hash_valid {
            String::new()
        } else {
            format!(" {}", p.red("[HASH-UNSYNCED]"))
        };
        let _ = writeln!(
            out,
            "\n[d={}] {} ({}) @ {} | {}{}",
            item.depth,
            p.cyan(&item.id),
            item.kind,
            p.dim(&item.location),
            p.dim(&item.hash),
            validity
        );
        if let Some(parent) = &item.parent {
            let _ = writeln!(out, "  parent: {parent}");
        }
        if !item.implements.is_empty() {
            let _ = writeln!(out, "  implements: {}", item.implements.join(", "));
        }
        if !item.implemented_by.is_empty() {
            let _ = writeln!(out, "  implemented_by: {}", item.implemented_by.join(", "));
        }
        if !item.children.is_empty() {
            let _ = writeln!(out, "  children: {}", item.children.join(", "));
        }
        if !item.intent.is_empty() {
            for l in item.intent.lines() {
                let _ = writeln!(out, "  | {l}");
            }
        }
        if !view.reverse && !item.outgoing_calls.is_empty() {
            let mut simple_default_peers = Vec::new();
            for c in &item.outgoing_calls {
                let peer_with_loc = match &c.peer_location {
                    Some(loc) => format!("{} @ {}", c.peer, p.dim(loc)),
                    None => c.peer.clone(),
                };
                if c.intent.is_empty() && !c.stale {
                    simple_default_peers.push(peer_with_loc);
                } else {
                    let st = if c.stale {
                        format!(" {}", p.red("[STALE]"))
                    } else {
                        String::new()
                    };
                    let reason = if c.intent.is_empty() {
                        "default".to_string()
                    } else {
                        c.intent.replace('\n', " ")
                    };
                    let _ = writeln!(out, "  -> {peer_with_loc}{st} ({reason})");
                }
            }
            if !simple_default_peers.is_empty() {
                let _ = writeln!(out, "  -> calls: {}", simple_default_peers.join(", "));
            }
        }
        if view.reverse && !item.incoming_callers.is_empty() {
            for c in &item.incoming_callers {
                let st = if c.stale {
                    format!(" {}", p.red("[STALE]"))
                } else {
                    String::new()
                };
                let reason = if c.intent.is_empty() {
                    "default".to_string()
                } else {
                    c.intent.replace('\n', " ")
                };
                let _ = writeln!(out, "  <- {} @ {}{} ({})", c.peer, c.location, st, reason);
            }
        }
    }

    if !view.scc_groups.is_empty() {
        let _ = writeln!(out, "\nCyclic Dependency Groups (SCC):");
        for g in &view.scc_groups {
            let _ = writeln!(out, "  SCC #{}: {}", g.id, g.members.join(" <-> "));
        }
    }

    if view.omitted_scopes > 0 {
        let _ = writeln!(
            out,
            "\n... (+{} scope(s) omitted to stay within token budget; run `mela context <scope>` or `mela search \"<term1|term2>\"` to drill down)",
            view.omitted_scopes
        );
    }

    out
}

pub fn format_graph_text(graph: &GraphData) -> String {
    format_graph_text_styled(graph, Painter::new(false))
}

pub fn format_graph_text_styled(graph: &GraphData, p: Painter) -> String {
    let mut out = String::new();
    let expand_note = match graph.expand {
        GraphExpand::None => String::new(),
        GraphExpand::Summary => ", expand=summary".to_string(),
        GraphExpand::Full => ", expand=full".to_string(),
    };
    let _ = writeln!(
        out,
        "Project Graph: {} ({} node(s), {} edge(s), max_depth={}{})",
        p.bold(&graph.project_name),
        graph.nodes.len(),
        graph.edges.len(),
        graph.max_depth,
        expand_note
    );
    if !graph.root.is_empty() {
        let _ = writeln!(out, "{} {}", p.dim("Root:"), graph.root);
    }

    let node_map: HashMap<&str, &GraphNode> =
        graph.nodes.iter().map(|n| (n.id.as_str(), n)).collect();

    let roots: Vec<&GraphNode> = if let Some(f) = &graph.focus {
        graph
            .nodes
            .iter()
            .filter(|n| &n.id == f || n.depth == 0)
            .collect()
    } else {
        let top: Vec<&GraphNode> = graph
            .nodes
            .iter()
            .filter(|n| n.depth == 0 && !n.is_external)
            .collect();
        if top.is_empty() {
            graph.nodes.iter().filter(|n| !n.is_external).collect()
        } else {
            top
        }
    };

    let mut active_path: BTreeSet<String> = BTreeSet::new();
    let mut expanded_globally: BTreeSet<String> = BTreeSet::new();

    let remaining_roots: Vec<&GraphNode> = roots;
    for (idx, root) in remaining_roots.iter().enumerate() {
        if idx > 0 && expanded_globally.contains(root.id.as_str()) {
            continue;
        }
        let is_last_root = idx + 1 == remaining_roots.len();
        render_tree_node(
            root.id.as_str(),
            "",
            is_last_root,
            None,
            None,
            graph,
            &node_map,
            &mut active_path,
            &mut expanded_globally,
            0,
            p,
            &mut out,
        );
    }

    for node in &graph.nodes {
        if !node.is_external && !expanded_globally.contains(node.id.as_str()) {
            render_tree_node(
                node.id.as_str(),
                "",
                true,
                None,
                None,
                graph,
                &node_map,
                &mut active_path,
                &mut expanded_globally,
                0,
                p,
                &mut out,
            );
        }
    }

    if !graph.scc_groups.is_empty() {
        let _ = writeln!(out, "\nStrongly Connected Components (Cycles):");
        for scc in &graph.scc_groups {
            let _ = writeln!(
                out,
                "  {} {}",
                p.yellow(&format!("[SCC #{}]", scc.id)),
                scc.members.join(" <-> ")
            );
        }
    }

    out
}

type TreeChildEdge<'a> = (
    &'a str,
    &'a str,
    bool,
    &'a str,
    &'a str,
    (&'a str, &'a str, RelationKind),
);

#[allow(clippy::too_many_arguments)]
fn render_tree_node(
    node_id: &str,
    prefix: &str,
    is_last: bool,
    via_edge: Option<(&str, bool, &str, &str)>,
    arrival_edge: Option<(&str, &str, RelationKind)>,
    graph: &GraphData,
    node_map: &HashMap<&str, &GraphNode>,
    active_path: &mut BTreeSet<String>,
    expanded_globally: &mut BTreeSet<String>,
    depth: usize,
    p: Painter,
    out: &mut String,
) {
    let connector = if depth == 0 {
        ""
    } else if is_last {
        "└── "
    } else {
        "├── "
    };

    let (via_str, edge_reason, edge_loc) = match via_edge {
        Some((rel, true, reason, loc)) => {
            let at = if loc.is_empty() {
                String::new()
            } else {
                format!(" {}", p.dim(&format!("[at {loc}]")))
            };
            (
                format!("{}{at} -> ", p.red(&format!("{rel}:STALE"))),
                reason,
                loc,
            )
        }
        Some((rel, false, reason, loc)) => (format!("{} -> ", p.dim(rel)), reason, loc),
        None => (String::new(), "", ""),
    };

    let Some(node) = node_map.get(node_id) else {
        let _ = writeln!(out, "{prefix}{connector}{via_str}{node_id}");
        return;
    };

    let scc_tag = node
        .scc_id
        .map(|id| format!(" {}", p.yellow(&format!("[SCC#{id}]"))))
        .unwrap_or_default();
    let hash_short = node.computed_hash.as_deref().unwrap_or("-");
    let status_tag = match node.hash_status.as_str() {
        "modified" => format!(" {}", p.red("[MODIFIED]")),
        "missing" => format!(" {}", p.red("[NO-HASH]")),
        _ => String::new(),
    };
    let loc_tag = match (&node.file, node.start_line, node.end_line) {
        (Some(f), Some(s), Some(e)) => format!(" @ {} ", p.dim(&format!("{f}:{s}-{e}"))),
        _ => " ".to_string(),
    };

    let styled_id = if node.is_external {
        p.dim(&node.id)
    } else {
        p.cyan(&node.id)
    };

    let next_prefix = if depth == 0 {
        String::new()
    } else if is_last {
        format!("{prefix}    ")
    } else {
        format!("{prefix}│   ")
    };

    if active_path.contains(node_id) {
        let _ = writeln!(
            out,
            "{prefix}{connector}{via_str}{} ({}){loc_tag}{}{}{} ↺ [cycle]",
            styled_id,
            node.kind,
            p.dim(hash_short),
            status_tag,
            scc_tag
        );
        return;
    }

    if expanded_globally.contains(node_id) && depth > 0 {
        let _ = writeln!(
            out,
            "{prefix}{connector}{via_str}{} ({}){loc_tag}{}{}{} {}",
            styled_id,
            node.kind,
            p.dim(hash_short),
            status_tag,
            scc_tag,
            p.dim("[see above]")
        );
        if graph.expand != GraphExpand::None && !edge_reason.trim().is_empty() {
            let flat = edge_reason.lines().collect::<Vec<_>>().join(" ");
            let loc_note = if edge_loc.is_empty() {
                String::new()
            } else {
                format!(" {}", p.dim(&format!("({edge_loc})")))
            };
            let _ = writeln!(
                out,
                "{next_prefix}   {} {}{loc_note}",
                p.dim("reason:"),
                flat.trim()
            );
        }
        return;
    }

    let mut children_edges: Vec<TreeChildEdge<'_>> = Vec::new();
    if depth < graph.max_depth {
        let go_down = matches!(graph.direction, NavDirection::Down | NavDirection::Both);
        let go_up = matches!(graph.direction, NavDirection::Up | NavDirection::Both);
        let mut seen_child_edges: BTreeSet<(&str, &str, bool, &str)> = BTreeSet::new();
        for e in &graph.edges {
            let edge_id = (e.from.as_str(), e.to.as_str(), e.kind);
            if arrival_edge == Some(edge_id) {
                continue;
            }
            if go_down {
                match e.kind {
                    RelationKind::Contains if e.from == node_id => {
                        if seen_child_edges.insert((e.to.as_str(), "contains", e.stale, "")) {
                            children_edges.push((
                                &e.to,
                                "contains",
                                e.stale,
                                e.intent.as_str(),
                                "",
                                edge_id,
                            ));
                        }
                    }
                    RelationKind::Implements if e.to == node_id => {
                        let parent_also_implements = node_map
                            .get(e.from.as_str())
                            .and_then(|child| child.parent.as_deref())
                            .is_some_and(|parent_id| {
                                graph.edges.iter().any(|pe| {
                                    pe.kind == RelationKind::Implements
                                        && pe.from == parent_id
                                        && pe.to == node_id
                                })
                            });
                        if !parent_also_implements
                            && seen_child_edges.insert((
                                e.from.as_str(),
                                "realized-by",
                                e.stale,
                                e.intent.trim(),
                            ))
                        {
                            children_edges.push((
                                &e.from,
                                "realized-by",
                                e.stale,
                                e.intent.as_str(),
                                e.location.as_str(),
                                edge_id,
                            ));
                        }
                    }
                    RelationKind::Depends
                        if e.from == node_id
                            && seen_child_edges.insert((
                                e.to.as_str(),
                                "calls",
                                e.stale,
                                e.intent.trim(),
                            )) =>
                    {
                        children_edges.push((
                            &e.to,
                            "calls",
                            e.stale,
                            e.intent.as_str(),
                            e.location.as_str(),
                            edge_id,
                        ));
                    }
                    _ => {}
                }
            }
            if go_up {
                match e.kind {
                    RelationKind::Contains if e.to == node_id => {
                        if seen_child_edges.insert((e.from.as_str(), "parent", e.stale, "")) {
                            children_edges.push((
                                &e.from,
                                "parent",
                                e.stale,
                                e.intent.as_str(),
                                "",
                                edge_id,
                            ));
                        }
                    }
                    RelationKind::Implements
                        if e.from == node_id
                            && seen_child_edges.insert((
                                e.to.as_str(),
                                "implements",
                                e.stale,
                                e.intent.trim(),
                            )) =>
                    {
                        children_edges.push((
                            &e.to,
                            "implements",
                            e.stale,
                            e.intent.as_str(),
                            e.location.as_str(),
                            edge_id,
                        ));
                    }
                    RelationKind::Depends
                        if e.to == node_id
                            && seen_child_edges.insert((
                                e.from.as_str(),
                                "called-by",
                                e.stale,
                                e.intent.trim(),
                            )) =>
                    {
                        children_edges.push((
                            &e.from,
                            "called-by",
                            e.stale,
                            e.intent.as_str(),
                            e.location.as_str(),
                            edge_id,
                        ));
                    }
                    _ => {}
                }
            }
        }
    }

    let _ = writeln!(
        out,
        "{prefix}{connector}{via_str}{} ({}){loc_tag}{}{}{}",
        styled_id,
        node.kind,
        p.dim(hash_short),
        status_tag,
        scc_tag
    );

    if graph.expand != GraphExpand::None {
        let detail_rail = if !children_edges.is_empty() {
            format!("{next_prefix}│  ")
        } else {
            format!("{next_prefix}   ")
        };

        if !edge_reason.trim().is_empty() {
            let loc_note = if edge_loc.is_empty() {
                String::new()
            } else {
                format!(" {}", p.dim(&format!("({edge_loc})")))
            };
            match graph.expand {
                GraphExpand::None => {}
                GraphExpand::Summary => {
                    let flat = edge_reason.lines().next().unwrap_or("").trim();
                    let _ = writeln!(out, "{detail_rail}{} {flat}{loc_note}", p.dim("reason:"));
                }
                GraphExpand::Full => {
                    for (li, line) in edge_reason.lines().enumerate() {
                        let tag = if li == 0 { "reason:" } else { "       " };
                        let suffix = if li == 0 { loc_note.as_str() } else { "" };
                        let _ =
                            writeln!(out, "{detail_rail}{} {}{suffix}", p.dim(tag), line.trim());
                    }
                }
            }
        }

        if !node.is_external && !node.intent.trim().is_empty() {
            match graph.expand {
                GraphExpand::None => {}
                GraphExpand::Summary => {
                    let summary = summarize_intent(&node.intent, 110);
                    let _ = writeln!(out, "{detail_rail}{} {summary}", p.dim("intent:"));
                }
                GraphExpand::Full => {
                    for line in node.intent.lines() {
                        let _ = writeln!(out, "{detail_rail}{} {}", p.dim("|"), line.trim_end());
                    }
                }
            }
        }
    }

    expanded_globally.insert(node_id.to_string());
    if depth >= graph.max_depth {
        return;
    }

    active_path.insert(node_id.to_string());

    for (i, (target_id, rel, stale, reason, loc, step_edge)) in children_edges.iter().enumerate() {
        let last = i + 1 == children_edges.len();
        render_tree_node(
            target_id,
            &next_prefix,
            last,
            Some((rel, *stale, reason, loc)),
            Some(*step_edge),
            graph,
            node_map,
            active_path,
            expanded_globally,
            depth + 1,
            p,
            out,
        );
    }

    active_path.remove(node_id);
}

fn summarize_intent(intent: &str, max_chars: usize) -> String {
    let lines: Vec<&str> = intent
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    for (i, line) in lines.iter().enumerate() {
        let stripped = line.trim_start_matches('#').trim();
        // Skip bare section labels like `Purpose:` when prose follows
        if stripped.ends_with(':') && stripped.chars().count() <= 24 && i + 1 < lines.len() {
            continue;
        }
        // Combine short Markdown heading with first prose line when available
        if line.starts_with('#') && i + 1 < lines.len() {
            let next = lines[i + 1].trim_start_matches('-').trim();
            return truncate_chars(&format!("{stripped} — {next}"), max_chars);
        }
        return truncate_chars(stripped, max_chars);
    }
    String::new()
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let head: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{}...", head.trim_end())
    } else {
        head
    }
}
