// @scope.file render.mermaid
// @hash sha256:667afb4c4ec4e6ae
// @ref default core.graph sha256:7eac82c994a7f7c1
// @ref default core.model sha256:2582de1523e27248
// Exports graph topologies to Mermaid, Graphviz DOT, and Markdown architecture atlases.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use crate::graph::{GraphData, GraphExpand, GraphNode};
use crate::model::RelationKind;

pub fn format_mermaid(graph: &GraphData) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "flowchart TD");
    let ids = unique_node_ids(graph);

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

    let mut clustered_ns: BTreeMap<String, Vec<&GraphNode>> = BTreeMap::new();
    for (ns, nodes) in by_ns {
        if nodes.len() >= 2 {
            clustered_ns.insert(ns, nodes);
        } else {
            ungrouped.extend(nodes);
        }
    }

    let ns_ids = unique_ids(clustered_ns.keys().map(String::as_str), "ns_");
    for (ns, nodes) in &clustered_ns {
        let sg_id = &ns_ids[ns.as_str()];
        let _ = writeln!(out, "  subgraph {sg_id}[\"{}.*\"]", escape_mermaid(ns));
        for n in nodes {
            emit_mermaid_node(&mut out, "    ", n, graph.expand, &ids);
        }
        let _ = writeln!(out, "  end");
    }

    let node_by_id: BTreeMap<&str, &GraphNode> =
        graph.nodes.iter().map(|n| (n.id.as_str(), n)).collect();

    for (idx, scc) in graph.scc_groups.iter().enumerate() {
        let _ = writeln!(out, "  subgraph scc_{}[\"SCC Cycle #{}\"]", idx + 1, scc.id);
        for m in &scc.members {
            if let Some(n) = node_by_id.get(m.as_str()) {
                emit_mermaid_node(&mut out, "    ", n, graph.expand, &ids);
            } else {
                let _ = writeln!(out, "    {}", ids[m.as_str()]);
            }
        }
        let _ = writeln!(out, "  end");
    }

    for n in &ungrouped {
        emit_mermaid_node(&mut out, "  ", n, graph.expand, &ids);
    }

    let mut stale_edge_indices: Vec<usize> = Vec::new();
    let mut emitted_idx: usize = 0;
    let mut seen_mmd_edges: BTreeSet<(&str, &str, u8, bool, &str)> = BTreeSet::new();
    for e in &graph.edges {
        let kind_code = match e.kind {
            RelationKind::Contains => 0,
            RelationKind::Implements => 1,
            RelationKind::Depends => 2,
        };
        let reason_key = if graph.expand != GraphExpand::None {
            e.intent.trim()
        } else {
            ""
        };
        if !seen_mmd_edges.insert((
            e.from.as_str(),
            e.to.as_str(),
            kind_code,
            e.stale,
            reason_key,
        )) {
            continue;
        }
        let from = &ids[e.from.as_str()];
        let to = &ids[e.to.as_str()];
        let reason_suffix = if graph.expand != GraphExpand::None && !e.intent.trim().is_empty() {
            let short = truncate_str(e.intent.lines().next().unwrap_or("").trim(), 48);
            format!(": {}", escape_mermaid(&short))
        } else {
            String::new()
        };
        match (e.kind, e.stale) {
            (RelationKind::Contains, _) => {
                let _ = writeln!(out, "  {from} -->|\"contains\"| {to}");
            }
            (RelationKind::Implements, false) => {
                let _ = writeln!(out, "  {from} -.->|\"implements{reason_suffix}\"| {to}");
            }
            (RelationKind::Implements, true) => {
                stale_edge_indices.push(emitted_idx);
                let _ = writeln!(
                    out,
                    "  {from} -.->|\"implements:STALE{reason_suffix}\"| {to}"
                );
            }
            (RelationKind::Depends, false) => {
                let _ = writeln!(out, "  {from} -->|\"ref{reason_suffix}\"| {to}");
            }
            (RelationKind::Depends, true) => {
                stale_edge_indices.push(emitted_idx);
                let _ = writeln!(out, "  {from} ==>|\"ref:STALE{reason_suffix}\"| {to}");
            }
        }
        emitted_idx += 1;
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

fn emit_mermaid_node(
    out: &mut String,
    indent: &str,
    n: &GraphNode,
    expand: GraphExpand,
    ids: &BTreeMap<&str, String>,
) {
    let mid = &ids[n.id.as_str()];
    let mut label = if n.is_external {
        escape_mermaid(&n.id)
    } else {
        let base = format!("{} ({})", escape_mermaid(&n.id), escape_mermaid(&n.kind));
        if let (Some(f), Some(s), Some(e)) = (&n.file, n.start_line, n.end_line) {
            format!("{base}\n{}:{s}-{e}", escape_mermaid(f))
        } else {
            base
        }
    };

    if expand != GraphExpand::None && !n.is_external {
        let intent_text = match expand {
            GraphExpand::None => String::new(),
            GraphExpand::Summary => summarize_intent(&n.intent, 68),
            GraphExpand::Full => wrap_lines(&n.intent, 64),
        };
        if !intent_text.is_empty() {
            label.push('\n');
            label.push_str(&escape_mermaid(&intent_text));
        }
    }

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

    let clustered: Vec<&str> = by_ns
        .iter()
        .filter(|(_, nodes)| nodes.len() >= 2)
        .map(|(ns, _)| ns.as_str())
        .collect();
    let cluster_ids = unique_ids(clustered.iter().copied(), "cluster_ns_");
    for (ns, nodes) in &by_ns {
        if nodes.len() >= 2 {
            let _ = writeln!(out, "  subgraph {} {{", cluster_ids[ns.as_str()]);
            let _ = writeln!(out, "    label=\"{}.*\";", escape_dot(ns));
            let _ = writeln!(
                out,
                "    style=\"rounded,filled\"; color=\"#cbd5e1\"; fillcolor=\"#f8fafc\"; fontcolor=\"#334155\"; fontsize=11;"
            );
            for n in nodes {
                emit_dot_node(&mut out, "    ", n, graph.expand);
            }
            let _ = writeln!(out, "  }}");
        } else {
            ungrouped.extend(nodes.iter().copied());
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
                emit_dot_node(&mut out, "    ", n, graph.expand);
            }
        }
        let _ = writeln!(out, "  }}");
    }

    for n in ungrouped {
        emit_dot_node(&mut out, "  ", n, graph.expand);
    }

    let mut seen_dot_edges: BTreeSet<(&str, &str, u8, bool, &str)> = BTreeSet::new();
    for e in &graph.edges {
        let kind_code = match e.kind {
            RelationKind::Contains => 0,
            RelationKind::Implements => 1,
            RelationKind::Depends => 2,
        };
        let reason_key = if graph.expand != GraphExpand::None {
            e.intent.trim()
        } else {
            ""
        };
        if !seen_dot_edges.insert((
            e.from.as_str(),
            e.to.as_str(),
            kind_code,
            e.stale,
            reason_key,
        )) {
            continue;
        }
        let (style, color, base_label) = match (e.kind, e.stale) {
            (RelationKind::Contains, _) => ("solid", "#94a3b8", "contains"),
            (RelationKind::Implements, false) => ("dashed", "#4f46e5", "implements"),
            (RelationKind::Implements, true) => ("dashed,bold", "#dc2626", "implements (STALE)"),
            (RelationKind::Depends, false) => ("solid", "#0f766e", "ref"),
            (RelationKind::Depends, true) => ("bold", "#dc2626", "ref (STALE)"),
        };
        let label = if graph.expand != GraphExpand::None && !e.intent.trim().is_empty() {
            let short = truncate_str(e.intent.lines().next().unwrap_or("").trim(), 50);
            format!("{base_label}: {}", escape_dot(&short))
        } else {
            base_label.to_string()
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

fn emit_dot_node(out: &mut String, indent: &str, n: &GraphNode, expand: GraphExpand) {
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
    let intent_suffix = if expand != GraphExpand::None && !n.is_external {
        let txt = match expand {
            GraphExpand::None => String::new(),
            GraphExpand::Summary => summarize_intent(&n.intent, 72),
            GraphExpand::Full => wrap_lines(&n.intent, 64),
        };
        if txt.is_empty() {
            String::new()
        } else {
            format!("\\n{}", escape_dot(&txt))
        }
    } else {
        String::new()
    };

    let _ = writeln!(
        out,
        "{indent}\"{}\" [label=\"{}\\n({}){loc_suffix}{intent_suffix}\", fillcolor=\"{fill}\", color=\"{border}\", fontcolor=\"{font}\"];",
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
            (Some(f), Some(s), Some(e)) => format!("`{}:{s}-{e}`", f.replace('|', "\\|")),
            _ => "-".to_string(),
        };
        let status = if n.hash_status == "valid" && n.stale_outgoing == 0 {
            "OK"
        } else if n.stale_outgoing > 0 {
            "STALE_REF"
        } else {
            n.hash_status.as_str()
        };
        let raw_intent = if graph.expand == GraphExpand::Full {
            n.intent
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .collect::<Vec<_>>()
                .join(" ")
        } else {
            summarize_intent(&n.intent, 140)
        };
        let intent_cell = escape_markdown_cell(&raw_intent);
        let id_cell = n.id.replace('|', "\\|");
        let kind_cell = n.kind.replace('|', "\\|");
        let _ = writeln!(
            out,
            "| `{id_cell}` | `{kind_cell}` | `{status}` | {loc} | {intent_cell} |"
        );
    }

    out
}

fn summarize_intent(intent: &str, max_chars: usize) -> String {
    let lines: Vec<&str> = intent
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    for (i, line) in lines.iter().enumerate() {
        let stripped = line.trim_start_matches('#').trim();
        if stripped.ends_with(':') && stripped.chars().count() <= 24 && i + 1 < lines.len() {
            continue;
        }
        if line.starts_with('#') && i + 1 < lines.len() {
            let next = lines[i + 1].trim_start_matches('-').trim();
            return truncate_str(&format!("{stripped} — {next}"), max_chars);
        }
        return truncate_str(stripped, max_chars);
    }
    String::new()
}

fn truncate_str(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let head: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{}...", head.trim_end())
    } else {
        head
    }
}

fn wrap_lines(s: &str, max_width: usize) -> String {
    let mut out_lines: Vec<String> = Vec::new();
    for raw in s.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if raw.chars().count() <= max_width {
            out_lines.push(raw.to_string());
        } else {
            let mut cur = String::new();
            for word in raw.split_whitespace() {
                if !cur.is_empty() && cur.chars().count() + 1 + word.chars().count() > max_width {
                    out_lines.push(cur);
                    cur = word.to_string();
                } else {
                    if !cur.is_empty() {
                        cur.push(' ');
                    }
                    cur.push_str(word);
                }
            }
            if !cur.is_empty() {
                out_lines.push(cur);
            }
        }
    }
    out_lines.join("\n")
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

/// Maps every graph ID to a Mermaid-safe node ID, de-duplicating IDs that sanitize identically.
fn unique_node_ids(graph: &GraphData) -> BTreeMap<&str, String> {
    let all: BTreeSet<&str> = graph
        .nodes
        .iter()
        .map(|n| n.id.as_str())
        .chain(
            graph
                .edges
                .iter()
                .flat_map(|e| [e.from.as_str(), e.to.as_str()]),
        )
        .chain(
            graph
                .scc_groups
                .iter()
                .flat_map(|g| g.members.iter().map(String::as_str)),
        )
        .collect();
    unique_ids(all.into_iter(), "n_")
}

/// Assigns `prefix + sanitized` IDs in sorted order, suffixing `_2`, `_3`, ... on collisions.
fn unique_ids<'a>(names: impl Iterator<Item = &'a str>, prefix: &str) -> BTreeMap<&'a str, String> {
    let sorted: BTreeSet<&str> = names.collect();
    let mut used: BTreeSet<String> = BTreeSet::new();
    let mut out = BTreeMap::new();
    for name in sorted {
        let base = format!("{prefix}{}", sanitize_token(name));
        let mut candidate = base.clone();
        let mut n = 2;
        while !used.insert(candidate.clone()) {
            candidate = format!("{base}_{n}");
            n += 1;
        }
        out.insert(name, candidate);
    }
    out
}

/// Escapes label text with Mermaid entity codes so quotes, `#`, pipes, fences, and `%%` survive verbatim.
fn escape_mermaid(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("#92;"),
            '"' => out.push_str("#quot;"),
            '#' => out.push_str("#35;"),
            '<' => out.push_str("#lt;"),
            '>' => out.push_str("#gt;"),
            '|' => out.push_str("#124;"),
            '`' => out.push_str("#96;"),
            '%' => out.push_str("#37;"),
            '&' => out.push_str("#38;"),
            _ => out.push(ch),
        }
    }
    out
}

fn escape_dot(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => {}
            _ => out.push(ch),
        }
    }
    out
}

fn escape_markdown_cell(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('|', "\\|")
        .replace('`', "\\`")
}
