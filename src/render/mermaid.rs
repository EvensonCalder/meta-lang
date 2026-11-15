use std::fmt::Write;

use crate::graph::GraphData;
use crate::model::RelationKind;

pub fn format_mermaid(graph: &GraphData) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "flowchart TD");

    for n in &graph.nodes {
        let mid = sanitize_id(&n.id);
        let label = format!("{} ({})", n.id.replace('"', "'"), n.kind);
        let _ = writeln!(out, "  {mid}[\"{label}\"]");
    }

    for (idx, scc) in graph.scc_groups.iter().enumerate() {
        let _ = writeln!(out, "  subgraph scc_{}[\"SCC Cycle #{}\"]", idx + 1, scc.id);
        for m in &scc.members {
            let _ = writeln!(out, "    {}", sanitize_id(m));
        }
        let _ = writeln!(out, "  end");
    }

    for e in &graph.edges {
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
                let _ = writeln!(out, "  {from} -.->|implements:STALE| {to}");
            }
            (RelationKind::Depends, false) => {
                let _ = writeln!(out, "  {from} ==>|calls| {to}");
            }
            (RelationKind::Depends, true) => {
                let _ = writeln!(out, "  {from} ==>|calls:STALE| {to}");
            }
        }
    }

    out
}

pub fn format_dot(graph: &GraphData) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "digraph MetaLang {{");
    let _ = writeln!(out, "  rankdir=TB;");
    let _ = writeln!(
        out,
        "  node [shape=box, style=\"rounded,filled\", fontname=\"Helvetica\", fillcolor=\"#f8fafc\"];"
    );

    for n in &graph.nodes {
        let fill = match n.hash_status.as_str() {
            "modified" | "missing" => "#fee2e2",
            "external" => "#f1f5f9",
            _ => "#e0f2fe",
        };
        let _ = writeln!(
            out,
            "  \"{}\" [label=\"{}\\n({})\", fillcolor=\"{fill}\"];",
            escape_dot(&n.id),
            escape_dot(&n.id),
            escape_dot(&n.kind)
        );
    }

    for e in &graph.edges {
        let (style, color, label) = match (e.kind, e.stale) {
            (RelationKind::Contains, _) => ("solid", "#64748b", "contains"),
            (RelationKind::Implements, false) => ("dashed", "#6366f1", "implements"),
            (RelationKind::Implements, true) => ("dashed", "#dc2626", "implements (STALE)"),
            (RelationKind::Depends, false) => ("solid", "#0f766e", "calls"),
            (RelationKind::Depends, true) => ("bold", "#dc2626", "calls (STALE)"),
        };
        let _ = writeln!(
            out,
            "  \"{}\" -> \"{}\" [style=\"{style}\", color=\"{color}\", label=\"{label}\"];",
            escape_dot(&e.from),
            escape_dot(&e.to)
        );
    }

    let _ = writeln!(out, "}}");
    out
}

fn sanitize_id(id: &str) -> String {
    let mut s = String::from("n_");
    for ch in id.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            s.push(ch);
        } else {
            s.push('_');
        }
    }
    s
}

fn escape_dot(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}
