// @scope.file render.mermaid
// @hash sha256:6ba2c81cdf5b38af
// @ref default core.graph sha256:64f834e8ab34245b
// @ref default core.model sha256:d87ebfec75cd5120
// Exports graph topologies to Mermaid, Graphviz DOT, and Markdown architecture atlases.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use crate::graph::{GraphData, GraphNode};
use crate::model::RelationKind;

pub fn format_mermaid(graph: &GraphData) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "flowchart TD");

    let scc_members: BTreeSet<&str> = graph
        .scc_groups
        .iter()
        .flat_map(|g| g.members.iter().map(String::as_str))
        .collect();

    let mut by_ns: BTreeMap<String, Vec<&GraphNode>> = BTreeMap::new();
    let mut ungrouped: Vec<&GraphNode> = Vec::new();

    for n in &graph.nodes {
        if scc_members.contains(n.id.as_str()) {
            continue;
        }
        if !n.is_external
            && let Some((ns, _)) = n.id.split_once('.')
        {
            by_ns.entry(ns.to_string()).or_default().push(n);
        } else {
            ungrouped.push(n);
        }
    }

    // Emit namespace subgraphs for namespaces with >= 2 nodes; keep singletons ungrouped to reduce box clutter.
    let mut clustered_ns: BTreeMap<String, Vec<&GraphNode>> = BTreeMap::new();
    for (ns, nodes) in by_ns {
        if nodes.len() >= 2 {
            clustered_ns.insert(ns, nodes);
        } else {
            ungrouped.extend(nodes);
        }
    }

    for (ns, nodes) in &clustered_ns {
        let sg_id = format!("ns_{}", sanitize_token(ns));
        let _ = writeln!(out, "  subgraph {sg_id}[\"{}.*\"]", escape_mermaid(ns));
        for n in nodes {
            emit_mermaid_node(&mut out, "    ", n);
        }
        let _ = writeln!(out, "  end");
    }

    let node_by_id: BTreeMap<&str, &GraphNode> =
        graph.nodes.iter().map(|n| (n.id.as_str(), n)).collect();

    for (idx, scc) in graph.scc_groups.iter().enumerate() {
        let _ = writeln!(out, "  subgraph scc_{}[\"SCC Cycle #{}\"]", idx + 1, scc.id);
        for m in &scc.members {
            if let Some(n) = node_by_id.get(m.as_str()) {
                emit_mermaid_node(&mut out, "    ", n);
            } else {
                let _ = writeln!(out, "    {}", sanitize_id(m));
            }
        }
        let _ = writeln!(out, "  end");
    }

    for n in &ungrouped {
        emit_mermaid_node(&mut out, "  ", n);
    }

    let mut stale_edge_indices: Vec<usize> = Vec::new();
    for (edge_idx, e) in graph.edges.iter().enumerate() {
        let from = sanitize_id(&e.from);
        let to = sanitize_id(&e.to);
        match (e.kind, e.stale) {
            (RelationKind::Contains, _) => {
                let _ = writeln!(out, "  {from} -->|contains| {to}");
            }
            (RelationKind::Implements, false) => {
                let _ = writeln!(out, "  {from} -.->|implements| {to}");
            }
            (RelationKind::Implements, true) => {
                stale_edge_indices.push(edge_idx);
                let _ = writeln!(out, "  {from} -.->|implements:STALE| {to}");
            }
            (RelationKind::Depends, false) => {
                let _ = writeln!(out, "  {from} -->|ref| {to}");
            }
            (RelationKind::Depends, true) => {
                stale_edge_indices.push(edge_idx);
                let _ = writeln!(out, "  {from} ==>|ref:STALE| {to}");
            }
        }
    }

    let _ = writeln!(
        out,
        "  classDef spec fill:#eef2ff,stroke:#4f46e5,color:#1e1b4b,stroke-width:1.5px;"
    );
    let _ = writeln!(
        out,
        "  classDef synced fill:#f0fdf4,stroke:#16a34a,color:#14532d,stroke-width:1px;"
    );
    let _ = writeln!(
        out,
        "  classDef unsynced fill:#fef2f2,stroke:#dc2626,color:#7f1d1d,stroke-width:1.5px;"
    );
    let _ = writeln!(
        out,
        "  classDef external fill:#f8fafc,stroke:#64748b,color:#334155,stroke-dasharray: 4 3;"
    );

    for idx in stale_edge_indices {
        let _ = writeln!(out, "  linkStyle {idx} stroke:#dc2626,stroke-width:2px;");
    }

    out
}

fn emit_mermaid_node(out: &mut String, indent: &str, n: &GraphNode) {
    let mid = sanitize_id(&n.id);
    let label = if n.is_external {
        escape_mermaid(&n.id)
    } else {
        format!("{} ({})", escape_mermaid(&n.id), escape_mermaid(&n.kind))
    };
    let class = if n.is_external {
        "external"
    } else if n.hash_status == "modified" || n.hash_status == "missing" || n.stale_outgoing > 0 {
        "unsynced"
    } else if n.kind == "spec" {
        "spec"
    } else {
        "synced"
    };

    if n.is_external {
        let _ = writeln!(out, "{indent}{mid}([\"{label}\"]):::{class}");
    } else if n.kind == "spec" {
        let _ = writeln!(out, "{indent}{mid}{{{{\"{label}\"}}}}:::{class}");
    } else {
        let _ = writeln!(out, "{indent}{mid}[\"{label}\"]:::{class}");
    }
}

pub fn format_dot(graph: &GraphData) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "digraph MetaLang {{");
    let _ = writeln!(
        out,
        "  graph [rankdir=TB, splines=true, nodesep=0.45, ranksep=0.70, fontname=\"Helvetica,Arial,sans-serif\", bgcolor=\"#ffffff\", pad=0.25];"
    );
    let _ = writeln!(
        out,
        "  node [shape=box, style=\"rounded,filled\", fontname=\"Helvetica,Arial,sans-serif\", fontsize=11, margin=\"0.16,0.10\", penwidth=1.2];"
    );
    let _ = writeln!(
        out,
        "  edge [fontname=\"Helvetica,Arial,sans-serif\", fontsize=9, arrowsize=0.75];"
    );

    let scc_members: BTreeSet<&str> = graph
        .scc_groups
        .iter()
        .flat_map(|g| g.members.iter().map(String::as_str))
        .collect();
    let node_by_id: BTreeMap<&str, &GraphNode> =
        graph.nodes.iter().map(|n| (n.id.as_str(), n)).collect();

    let mut by_ns: BTreeMap<String, Vec<&GraphNode>> = BTreeMap::new();
    let mut ungrouped: Vec<&GraphNode> = Vec::new();
    for n in &graph.nodes {
        if scc_members.contains(n.id.as_str()) {
            continue;
        }
        if !n.is_external
            && let Some((ns, _)) = n.id.split_once('.')
        {
            by_ns.entry(ns.to_string()).or_default().push(n);
        } else {
            ungrouped.push(n);
        }
    }

    for (ns, nodes) in by_ns {
        if nodes.len() >= 2 {
            let _ = writeln!(out, "  subgraph cluster_ns_{} {{", sanitize_token(&ns));
            let _ = writeln!(out, "    label=\"{}.*\";", escape_dot(&ns));
            let _ = writeln!(
                out,
                "    style=\"rounded,filled\"; color=\"#cbd5e1\"; fillcolor=\"#f8fafc\"; fontcolor=\"#334155\"; fontsize=11;"
            );
            for n in nodes {
                emit_dot_node(&mut out, "    ", n);
            }
            let _ = writeln!(out, "  }}");
        } else {
            ungrouped.extend(nodes);
        }
    }

    for scc in &graph.scc_groups {
        let _ = writeln!(out, "  subgraph cluster_scc_{} {{", scc.id);
        let _ = writeln!(out, "    label=\"SCC Cycle #{}\";", scc.id);
        let _ = writeln!(
            out,
            "    style=\"rounded,dashed,filled\"; color=\"#f59e0b\"; fillcolor=\"#fffbeb\"; fontcolor=\"#92400e\"; fontsize=11;"
        );
        for m in &scc.members {
            if let Some(n) = node_by_id.get(m.as_str()) {
                emit_dot_node(&mut out, "    ", n);
            }
        }
        let _ = writeln!(out, "  }}");
    }

    for n in ungrouped {
        emit_dot_node(&mut out, "  ", n);
    }

    for e in &graph.edges {
        let (style, color, label) = match (e.kind, e.stale) {
            (RelationKind::Contains, _) => ("solid", "#94a3b8", "contains"),
            (RelationKind::Implements, false) => ("dashed", "#4f46e5", "implements"),
            (RelationKind::Implements, true) => ("dashed,bold", "#dc2626", "implements (STALE)"),
            (RelationKind::Depends, false) => ("solid", "#0f766e", "ref"),
            (RelationKind::Depends, true) => ("bold", "#dc2626", "ref (STALE)"),
        };
        let _ = writeln!(
            out,
            "  \"{}\" -> \"{}\" [style=\"{style}\", color=\"{color}\", fontcolor=\"{color}\", label=\"{label}\"];",
            escape_dot(&e.from),
            escape_dot(&e.to)
        );
    }

    let _ = writeln!(out, "}}");
    out
}

fn emit_dot_node(out: &mut String, indent: &str, n: &GraphNode) {
    let (fill, border, font) = if n.is_external {
        ("#f8fafc", "#94a3b8", "#475569")
    } else if n.hash_status == "modified" || n.hash_status == "missing" || n.stale_outgoing > 0 {
        ("#fef2f2", "#dc2626", "#7f1d1d")
    } else if n.kind == "spec" {
        ("#eef2ff", "#4f46e5", "#1e1b4b")
    } else {
        ("#f0fdf4", "#16a34a", "#14532d")
    };

    let loc_suffix = match (&n.file, n.start_line, n.end_line) {
        (Some(f), Some(s), Some(e)) => format!("\\n{}:{s}-{e}", escape_dot(f)),
        _ => String::new(),
    };
    let _ = writeln!(
        out,
        "{indent}\"{}\" [label=\"{}\\n({}){loc_suffix}\", fillcolor=\"{fill}\", color=\"{border}\", fontcolor=\"{font}\"];",
        escape_dot(&n.id),
        escape_dot(&n.id),
        escape_dot(&n.kind),
    );
}

pub fn format_markdown_atlas(graph: &GraphData) -> String {
    let mut out = String::new();
    let internal_nodes: Vec<&GraphNode> = graph.nodes.iter().filter(|n| !n.is_external).collect();
    let external_count = graph.nodes.len().saturating_sub(internal_nodes.len());
    let synced_count = internal_nodes
        .iter()
        .filter(|n| n.hash_status == "valid")
        .count();
    let stale_edges: Vec<_> = graph.edges.iter().filter(|e| e.stale).collect();

    let title_suffix = match &graph.focus {
        Some(f) => format!(" (focus: `{f}`)"),
        None => String::new(),
    };
    let _ = writeln!(
        out,
        "# Architecture & Dependency Atlas — `{}`{}\n",
        graph.project_name, title_suffix
    );
    let _ = writeln!(
        out,
        "**Scopes**: `{}` (`{}` synced) · **External Packages**: `{}` · **Edges**: `{}` · **Stale Refs**: `{}` · **SCC Cycles**: `{}`\n",
        internal_nodes.len(),
        synced_count,
        external_count,
        graph.edges.len(),
        stale_edges.len(),
        graph.scc_groups.len()
    );

    if !stale_edges.is_empty() {
        let _ = writeln!(out, "> [!WARNING]");
        let _ = writeln!(
            out,
            "> **{} stale reference(s) require verification:**",
            stale_edges.len()
        );
        for e in &stale_edges {
            let ver = e.declared_version.as_deref().unwrap_or("<missing>");
            let _ = writeln!(
                out,
                "> - `{}` -> `{}` (`{:?}`, declared `{ver}` @ `{}`)",
                e.from, e.to, e.kind, e.location
            );
        }
        let _ = writeln!(out);
    }

    let _ = writeln!(out, "## Topology Diagram\n");
    let _ = writeln!(out, "```mermaid");
    out.push_str(&format_mermaid(graph));
    let _ = writeln!(out, "```\n");

    if !graph.scc_groups.is_empty() {
        let _ = writeln!(out, "## Cyclic Dependency Groups (Tarjan SCC)\n");
        for scc in &graph.scc_groups {
            let members = scc
                .members
                .iter()
                .map(|m| format!("`{m}`"))
                .collect::<Vec<_>>()
                .join(" ↔ ");
            let _ = writeln!(out, "- **SCC #{}**: {}", scc.id, members);
        }
        let _ = writeln!(out);
    }

    let _ = writeln!(out, "## Governed Scopes\n");
    let _ = writeln!(out, "| Scope | Kind | Status | Location | Intent |");
    let _ = writeln!(out, "|---|---|---|---|---|");
    for n in internal_nodes {
        let loc = match (&n.file, n.start_line, n.end_line) {
            (Some(f), Some(s), Some(e)) => format!("`{f}:{s}-{e}`"),
            _ => "-".to_string(),
        };
        let status = if n.hash_status == "valid" && n.stale_outgoing == 0 {
            "OK"
        } else if n.stale_outgoing > 0 {
            "STALE_REF"
        } else {
            n.hash_status.as_str()
        };
        let first_line_intent = n
            .intent
            .lines()
            .next()
            .unwrap_or("")
            .trim()
            .replace('|', "\\|");
        let _ = writeln!(
            out,
            "| `{}` | `{}` | `{status}` | {loc} | {} |",
            n.id, n.kind, first_line_intent
        );
    }

    out
}

fn sanitize_id(id: &str) -> String {
    format!("n_{}", sanitize_token(id))
}

fn sanitize_token(id: &str) -> String {
    let mut s = String::with_capacity(id.len());
    for ch in id.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            s.push(ch);
        } else {
            s.push('_');
        }
    }
    s
}

fn escape_mermaid(s: &str) -> String {
    s.replace('"', "'")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn escape_dot(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}
