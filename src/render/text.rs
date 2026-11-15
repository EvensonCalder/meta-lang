use std::collections::{BTreeSet, HashMap};
use std::fmt::Write;

use crate::graph::{ContextView, GraphData, GraphNode, InspectView};
use crate::model::{RelationKind, Severity};
use crate::validator::CheckReport;

pub fn format_check_report(report: &CheckReport) -> String {
    let mut out = String::new();

    for d in &report.diagnostics {
        let sev_tag = match d.severity {
            Severity::Error => "ERROR",
            Severity::Warning => "WARN ",
            Severity::Info => "INFO ",
        };
        let loc = match (&d.file, d.line) {
            (Some(f), Some(l)) => format!("{f}:{l}"),
            (Some(f), None) => f.clone(),
            _ => "<project>".to_string(),
        };
        let _ = writeln!(out, "[{sev_tag}] {:?} at {loc}: {}", d.code, d.message);
        if let Some(hint) = &d.hint {
            let _ = writeln!(out, "        hint: {hint}");
        }
    }

    if report.valid {
        let _ = writeln!(
            out,
            "OK: {} file(s) scanned, {} scope(s), {} reference(s) verified ({} warning(s)).",
            report.scanned_files, report.scope_count, report.reference_count, report.warning_count
        );
    } else {
        let _ = writeln!(
            out,
            "FAILED: {} error(s), {} warning(s) across {} scope(s) and {} reference(s).",
            report.error_count, report.warning_count, report.scope_count, report.reference_count
        );
    }
    out
}

pub fn format_inspect(view: &InspectView) -> String {
    let mut out = String::new();
    let s = &view.scope;

    let _ = writeln!(out, "Scope:      {} ({})", s.id, s.kind);
    let _ = writeln!(
        out,
        "Location:   {}:{}-{}",
        s.span.file, s.span.start_line, s.span.end_line
    );
    let decl_str = s
        .declared_hash
        .as_ref()
        .map(|d| d.raw.as_str())
        .unwrap_or("<missing>");
    let status = if view.hash_valid {
        "VALID"
    } else {
        "MISMATCH/MISSING"
    };
    let _ = writeln!(out, "Computed:   {}", s.computed_hash);
    let _ = writeln!(out, "Declared:   {decl_str} [{status}]");

    if let Some(p) = &s.parent {
        let _ = writeln!(out, "Parent:     {p}");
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

    let _ = writeln!(out, "\nIntent:");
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
            "\nDirect Dependencies ({}):",
            view.outgoing_dependencies.len()
        );
        for dep in &view.outgoing_dependencies {
            let state = if dep.stale { "STALE" } else { "OK" };
            let ver = dep.declared_version.as_deref().unwrap_or("<missing>");
            let _ = writeln!(out, "  -> {} [{state}] ({ver}) at {}", dep.to, dep.location);
            if !dep.intent.is_empty() {
                let _ = writeln!(out, "     reason: {}", dep.intent.replace('\n', " "));
            }
        }
    }

    if !view.incoming_references.is_empty() {
        let _ = writeln!(out, "\nReferenced By ({}):", view.incoming_references.len());
        for inc in &view.incoming_references {
            let state = if inc.stale { "STALE" } else { "OK" };
            let rel = match inc.kind {
                RelationKind::Implements => "implements",
                RelationKind::Depends => "calls",
                RelationKind::Contains => "contains",
            };
            let ver = inc.declared_version.as_deref().unwrap_or("<none>");
            let _ = writeln!(
                out,
                "  <- {} ({rel}) [{state}] ({ver}) at {}",
                inc.from, inc.location
            );
            if !inc.intent.is_empty() {
                let _ = writeln!(out, "     reason: {}", inc.intent.replace('\n', " "));
            }
        }
    }

    out
}

pub fn format_context(view: &ContextView, markdown: bool) -> String {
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
    } else {
        let _ = writeln!(
            out,
            "=== Context: {} | mode: {} | depth: {} | ~{} tokens ===",
            focus_label, mode_label, view.max_depth, view.estimated_tokens
        );
    }

    for item in &view.items {
        let validity = if item.hash_valid {
            ""
        } else {
            " [HASH-UNSYNCED]"
        };
        let _ = writeln!(
            out,
            "\n[d={}] {} ({}) @ {} | {}{}",
            item.depth, item.id, item.kind, item.location, item.hash, validity
        );
        if let Some(p) = &item.parent {
            let _ = writeln!(out, "  parent: {p}");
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
            for c in &item.outgoing_calls {
                let st = if c.stale { " [STALE]" } else { "" };
                let reason = if c.intent.is_empty() {
                    "default".to_string()
                } else {
                    c.intent.replace('\n', " ")
                };
                let _ = writeln!(out, "  -> {}{} ({})", c.peer, st, reason);
            }
        }
        if view.reverse && !item.incoming_callers.is_empty() {
            for c in &item.incoming_callers {
                let st = if c.stale { " [STALE]" } else { "" };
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
            "\n... (+{} scope(s) omitted to stay within token budget)",
            view.omitted_scopes
        );
    }

    out
}

pub fn format_graph_text(graph: &GraphData) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "Project Graph: {} ({} node(s), {} edge(s), max_depth={})",
        graph.project_name,
        graph.nodes.len(),
        graph.edges.len(),
        graph.max_depth
    );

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

    for root in roots {
        render_tree_node(
            root.id.as_str(),
            "",
            true,
            None,
            graph,
            &node_map,
            &mut active_path,
            &mut expanded_globally,
            0,
            &mut out,
        );
    }

    if !graph.scc_groups.is_empty() {
        let _ = writeln!(out, "\nStrongly Connected Components (Cycles):");
        for scc in &graph.scc_groups {
            let _ = writeln!(out, "  [SCC #{}] {}", scc.id, scc.members.join(" <-> "));
        }
    }

    out
}

#[allow(clippy::too_many_arguments)]
fn render_tree_node(
    node_id: &str,
    prefix: &str,
    is_last: bool,
    via_edge: Option<(&str, bool)>,
    graph: &GraphData,
    node_map: &HashMap<&str, &GraphNode>,
    active_path: &mut BTreeSet<String>,
    expanded_globally: &mut BTreeSet<String>,
    depth: usize,
    out: &mut String,
) {
    let connector = if depth == 0 {
        ""
    } else if is_last {
        "└── "
    } else {
        "├── "
    };

    let via_str = match via_edge {
        Some((rel, true)) => format!("{rel}:STALE -> "),
        Some((rel, false)) => format!("{rel} -> "),
        None => String::new(),
    };

    let Some(node) = node_map.get(node_id) else {
        let _ = writeln!(out, "{prefix}{connector}{via_str}{node_id}");
        return;
    };

    let scc_tag = node
        .scc_id
        .map(|id| format!(" [SCC#{id}]"))
        .unwrap_or_default();
    let hash_short = node.computed_hash.as_deref().unwrap_or("-");
    let status_tag = match node.hash_status.as_str() {
        "modified" => " [MODIFIED]",
        "missing" => " [NO-HASH]",
        _ => "",
    };

    if active_path.contains(node_id) {
        let _ = writeln!(
            out,
            "{prefix}{connector}{via_str}{} ({}) {}{}{} ↺ [cycle]",
            node.id, node.kind, hash_short, status_tag, scc_tag
        );
        return;
    }

    if expanded_globally.contains(node_id) && depth > 0 {
        let _ = writeln!(
            out,
            "{prefix}{connector}{via_str}{} ({}) {}{}{} [see above]",
            node.id, node.kind, hash_short, status_tag, scc_tag
        );
        return;
    }

    let _ = writeln!(
        out,
        "{prefix}{connector}{via_str}{} ({}) {}{}{}",
        node.id, node.kind, hash_short, status_tag, scc_tag
    );

    if depth >= graph.max_depth {
        return;
    }

    expanded_globally.insert(node_id.to_string());
    active_path.insert(node_id.to_string());

    // Collect children edges in logical top-down order: Contains, Realized-by (Implements), Depends
    let mut children_edges: Vec<(&str, &str, bool)> = Vec::new();
    for e in &graph.edges {
        match e.kind {
            RelationKind::Contains if e.from == node_id => {
                children_edges.push((&e.to, "contains", e.stale));
            }
            RelationKind::Implements if e.to == node_id => {
                children_edges.push((&e.from, "realized-by", e.stale));
            }
            RelationKind::Depends if e.from == node_id => {
                children_edges.push((&e.to, "calls", e.stale));
            }
            _ => {}
        }
    }

    let next_prefix = if depth == 0 {
        String::new()
    } else if is_last {
        format!("{prefix}    ")
    } else {
        format!("{prefix}│   ")
    };

    for (i, (target_id, rel, stale)) in children_edges.iter().enumerate() {
        let last = i + 1 == children_edges.len();
        render_tree_node(
            target_id,
            &next_prefix,
            last,
            Some((rel, *stale)),
            graph,
            node_map,
            active_path,
            expanded_globally,
            depth + 1,
            out,
        );
    }

    active_path.remove(node_id);
}
