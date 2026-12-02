// @scope.file core.graph
// @hash sha256:bf8d16d10e4b87e9
// @implements spec.architecture sha256:d279535e138ccd5f
// @ref default core.config sha256:a4a15e135f20636d
// @ref default core.index sha256:a936927b482a964d
// @ref default core.model sha256:27080039033e61b9
// Tarjan SCC cycle detector, bidirectional navigator, token-budgeted context builder, and optional inspect code/dep/caller snippet loader.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};

use serde::{Deserialize, Serialize};

use crate::config::MelaConfig;
use crate::index::ProjectIndex;
use crate::model::{GraphEdge, RelationKind, Scope};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NavDirection {
    Down,
    Up,
    Both,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GraphExpand {
    #[default]
    None,
    Summary,
    Full,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphNode {
    pub id: String,
    pub kind: String,
    pub is_external: bool,
    pub file: Option<String>,
    pub start_line: Option<usize>,
    pub end_line: Option<usize>,
    pub computed_hash: Option<String>,
    pub declared_hash: Option<String>,
    pub hash_status: String, // "valid" | "modified" | "missing" | "external"
    pub intent: String,
    pub parent: Option<String>,
    pub children: Vec<String>,
    pub stale_outgoing: usize,
    pub stale_incoming: usize,
    pub scc_id: Option<usize>,
    pub depth: usize,
    pub is_root: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SccGroup {
    pub id: usize,
    pub members: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphData {
    #[serde(default)]
    pub root: String,
    pub project_name: String,
    pub focus: Option<String>,
    pub direction: NavDirection,
    pub max_depth: usize,
    #[serde(default)]
    pub expand: GraphExpand,
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
    pub scc_groups: Vec<SccGroup>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CodeSnippet {
    pub file: String,
    pub start_line: usize,
    pub end_line: usize,
    pub total_lines: usize,
    pub truncated: bool,
    pub lines: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RelatedCodeSnippet {
    pub id: String,
    pub relation: String,
    pub location: String,
    pub intent: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<CodeSnippet>,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct InspectCodeOptions {
    pub include_code: bool,
    pub with_deps: bool,
    pub with_callers: bool,
    /// Max lines per scope source snippet (`0` = unlimited).
    pub max_lines: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InspectView {
    pub root: String,
    pub scope: Scope,
    pub hash_valid: bool,
    pub implemented_by: Vec<String>,
    pub outgoing_dependencies: Vec<GraphEdge>,
    pub incoming_references: Vec<GraphEdge>,
    pub scc_cycle_peers: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<CodeSnippet>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dep_details: Vec<RelatedCodeSnippet>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub caller_details: Vec<RelatedCodeSnippet>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContextItem {
    pub id: String,
    pub kind: String,
    pub depth: usize,
    pub location: String,
    pub hash: String,
    pub hash_valid: bool,
    pub intent: String,
    pub parent: Option<String>,
    pub children: Vec<String>,
    pub implements: Vec<String>,
    pub implemented_by: Vec<String>,
    pub outgoing_calls: Vec<ContextLink>,
    pub incoming_callers: Vec<ContextLink>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContextLink {
    pub peer: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peer_location: Option<String>,
    pub version: Option<String>,
    pub stale: bool,
    pub intent: String,
    pub location: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContextView {
    pub root: String,
    pub project_name: String,
    pub focus: Option<String>,
    pub reverse: bool,
    pub max_depth: usize,
    pub token_budget: Option<usize>,
    pub estimated_tokens: usize,
    pub omitted_scopes: usize,
    pub items: Vec<ContextItem>,
    pub scc_groups: Vec<SccGroup>,
}

/// Tarjan's Strongly Connected Components algorithm over `Depends` edges.
/// Returns only cyclic SCCs (size >= 2, or size == 1 with self-edge).
pub fn detect_dependency_sccs(index: &ProjectIndex) -> Vec<SccGroup> {
    let mut adj: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for id in index.scopes.keys() {
        adj.entry(id.clone()).or_default();
    }
    for e in &index.edges {
        if e.kind == RelationKind::Depends
            && !e.is_external
            && index.scopes.contains_key(&e.to)
            && index.scopes.contains_key(&e.from)
        {
            adj.entry(e.from.clone()).or_default().insert(e.to.clone());
        }
    }

    struct TarjanState<'a> {
        adj: &'a BTreeMap<String, BTreeSet<String>>,
        idx_counter: usize,
        indices: HashMap<String, usize>,
        lowlink: HashMap<String, usize>,
        stack: Vec<String>,
        on_stack: BTreeSet<String>,
        sccs: Vec<Vec<String>>,
    }

    fn strongconnect(v: &str, st: &mut TarjanState<'_>) {
        let v_idx = st.idx_counter;
        st.idx_counter += 1;
        st.indices.insert(v.to_string(), v_idx);
        st.lowlink.insert(v.to_string(), v_idx);
        st.stack.push(v.to_string());
        st.on_stack.insert(v.to_string());

        if let Some(neighbors) = st.adj.get(v) {
            for w in neighbors {
                if !st.indices.contains_key(w) {
                    strongconnect(w, st);
                    let lw = st.lowlink[w];
                    let lv = st.lowlink.get_mut(v).unwrap();
                    if lw < *lv {
                        *lv = lw;
                    }
                } else if st.on_stack.contains(w) {
                    let iw = st.indices[w];
                    let lv = st.lowlink.get_mut(v).unwrap();
                    if iw < *lv {
                        *lv = iw;
                    }
                }
            }
        }

        if st.lowlink[v] == st.indices[v] {
            let mut comp = Vec::new();
            while let Some(w) = st.stack.pop() {
                st.on_stack.remove(&w);
                let done = w == v;
                comp.push(w);
                if done {
                    break;
                }
            }
            comp.sort();
            st.sccs.push(comp);
        }
    }

    let mut st = TarjanState {
        adj: &adj,
        idx_counter: 0,
        indices: HashMap::new(),
        lowlink: HashMap::new(),
        stack: Vec::new(),
        on_stack: BTreeSet::new(),
        sccs: Vec::new(),
    };

    for node in adj.keys() {
        if !st.indices.contains_key(node) {
            strongconnect(node, &mut st);
        }
    }

    let mut groups = Vec::new();
    for comp in st.sccs {
        let is_cycle = if comp.len() >= 2 {
            true
        } else if comp.len() == 1 {
            let only = &comp[0];
            adj.get(only).map(|n| n.contains(only)).unwrap_or(false)
        } else {
            false
        };
        if is_cycle {
            groups.push(SccGroup {
                id: groups.len() + 1,
                members: comp,
            });
        }
    }
    groups
}

pub fn build_inspect_view(index: &ProjectIndex, scope_id: &str) -> Option<InspectView> {
    let scope = index.scopes.get(scope_id)?.clone();
    let sccs = detect_dependency_sccs(index);

    let scc_cycle_peers = sccs
        .into_iter()
        .find(|g| g.members.iter().any(|m| m == scope_id))
        .map(|g| g.members)
        .unwrap_or_default();

    let implemented_by: Vec<String> = index
        .edges
        .iter()
        .filter(|e| e.kind == RelationKind::Implements && e.to == scope_id)
        .map(|e| e.from.clone())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();

    let outgoing_dependencies: Vec<GraphEdge> = index
        .edges
        .iter()
        .filter(|e| e.kind == RelationKind::Depends && e.from == scope_id)
        .cloned()
        .collect();

    let incoming_references: Vec<GraphEdge> = index
        .edges
        .iter()
        .filter(|e| {
            matches!(e.kind, RelationKind::Depends | RelationKind::Implements) && e.to == scope_id
        })
        .cloned()
        .collect();

    Some(InspectView {
        root: index.root.display().to_string(),
        hash_valid: scope.hash_matches(),
        scope,
        implemented_by,
        outgoing_dependencies,
        incoming_references,
        scc_cycle_peers,
        code: None,
        dep_details: Vec::new(),
        caller_details: Vec::new(),
    })
}

fn read_code_slice_cached(
    root: &std::path::Path,
    file: &str,
    start_line: usize,
    end_line: usize,
    max_lines: usize,
    file_cache: &mut BTreeMap<String, Option<Vec<String>>>,
) -> Option<CodeSnippet> {
    let all_lines = file_cache
        .entry(file.to_string())
        .or_insert_with(|| {
            std::fs::read_to_string(root.join(file))
                .ok()
                .map(|raw| raw.lines().map(str::to_string).collect())
        })
        .as_ref()?;
    if all_lines.is_empty() || start_line == 0 || start_line > all_lines.len() {
        return None;
    }
    let clamped_end = end_line.max(start_line).min(all_lines.len());
    let total_lines = clamped_end - start_line + 1;
    let take_lines = if max_lines == 0 {
        total_lines
    } else {
        total_lines.min(max_lines)
    };
    let truncated = take_lines < total_lines;
    let mut lines = Vec::with_capacity(take_lines);
    for (idx, text) in all_lines
        .iter()
        .enumerate()
        .skip(start_line - 1)
        .take(take_lines)
    {
        lines.push(format!("{:>4} | {text}", idx + 1));
    }
    Some(CodeSnippet {
        file: file.to_string(),
        start_line,
        end_line: start_line + take_lines - 1,
        total_lines,
        truncated,
        lines,
    })
}

fn parse_location_file_line(loc: &str) -> Option<(&str, usize)> {
    let (file, line_str) = loc.rsplit_once(':')?;
    let line_part = line_str.split('-').next()?;
    let line = line_part.parse::<usize>().ok()?;
    Some((file, line))
}

/// Optionally enrich an `InspectView` with line-numbered source code, dependency summaries/snippets,
/// and caller reference-site context so agents can fetch code + contracts in one turn when needed.
pub fn attach_inspect_code(
    root: &std::path::Path,
    index: &ProjectIndex,
    view: &mut InspectView,
    opts: InspectCodeOptions,
) {
    let mut file_cache: BTreeMap<String, Option<Vec<String>>> = BTreeMap::new();
    if opts.include_code {
        view.code = read_code_slice_cached(
            root,
            &view.scope.span.file,
            view.scope.span.start_line,
            view.scope.span.end_line,
            opts.max_lines,
            &mut file_cache,
        );
    }

    if opts.with_deps {
        let mut seen = BTreeSet::new();
        for dep in &view.outgoing_dependencies {
            if dep.is_external || !seen.insert(dep.to.clone()) {
                continue;
            }
            if let Some(target) = index.scopes.get(&dep.to) {
                let dep_code = if opts.include_code {
                    let cap = if opts.max_lines == 0 {
                        25
                    } else {
                        opts.max_lines.min(25)
                    };
                    read_code_slice_cached(
                        root,
                        &target.span.file,
                        target.span.start_line,
                        target.span.end_line,
                        cap,
                        &mut file_cache,
                    )
                } else {
                    None
                };
                view.dep_details.push(RelatedCodeSnippet {
                    id: target.id.clone(),
                    relation: "calls".to_string(),
                    location: format!(
                        "{}:{}-{}",
                        target.span.file, target.span.start_line, target.span.end_line
                    ),
                    intent: target.intent.clone(),
                    code: dep_code,
                });
            }
        }
        for imp in &view.scope.implements {
            if !seen.insert(imp.target.clone()) {
                continue;
            }
            if let Some(target) = index.scopes.get(&imp.target) {
                let imp_code = if opts.include_code {
                    let cap = if opts.max_lines == 0 {
                        25
                    } else {
                        opts.max_lines.min(25)
                    };
                    read_code_slice_cached(
                        root,
                        &target.span.file,
                        target.span.start_line,
                        target.span.end_line,
                        cap,
                        &mut file_cache,
                    )
                } else {
                    None
                };
                view.dep_details.push(RelatedCodeSnippet {
                    id: target.id.clone(),
                    relation: "implements".to_string(),
                    location: format!(
                        "{}:{}-{}",
                        target.span.file, target.span.start_line, target.span.end_line
                    ),
                    intent: target.intent.clone(),
                    code: imp_code,
                });
            }
        }
    }

    if opts.with_callers {
        let mut seen = BTreeSet::new();
        for inc in &view.incoming_references {
            let key = format!("{}@{}", inc.from, inc.location);
            if !seen.insert(key) {
                continue;
            }
            let rel = match inc.kind {
                RelationKind::Implements => "implements",
                RelationKind::Depends => "calls",
                RelationKind::Contains => "contains",
            };
            let caller_intent = index
                .scopes
                .get(&inc.from)
                .map(|s| s.intent.clone())
                .unwrap_or_default();
            let caller_code = if opts.include_code {
                parse_location_file_line(&inc.location).and_then(|(file, ln)| {
                    let lo = ln.saturating_sub(2).max(1);
                    let hi = ln + 3;
                    read_code_slice_cached(root, file, lo, hi, 8, &mut file_cache)
                })
            } else {
                None
            };
            view.caller_details.push(RelatedCodeSnippet {
                id: inc.from.clone(),
                relation: rel.to_string(),
                location: inc.location.clone(),
                intent: caller_intent,
                code: caller_code,
            });
        }
    }
}

pub fn build_graph_data(
    index: &ProjectIndex,
    cfg: &MelaConfig,
    focus: Option<&str>,
    max_depth: usize,
    direction: NavDirection,
) -> GraphData {
    let scc_groups = if cfg.graph.detect_scc {
        detect_dependency_sccs(index)
    } else {
        Vec::new()
    };

    let mut node_to_scc: HashMap<String, usize> = HashMap::new();
    for g in &scc_groups {
        for m in &g.members {
            node_to_scc.insert(m.clone(), g.id);
        }
    }

    let top_roots: BTreeSet<String> = compute_top_roots(index).into_iter().collect();
    let roots = select_roots(index, focus, direction);
    let visited_depths = bfs_reachable(index, &roots, max_depth, direction);

    let mut nodes = Vec::new();
    for (id, &depth) in &visited_depths {
        if let Some(s) = index.scopes.get(id) {
            let hash_status = match &s.declared_hash {
                None => "missing",
                Some(_) if s.hash_matches() => "valid",
                Some(_) => "modified",
            };
            let stale_outgoing = index
                .edges
                .iter()
                .filter(|e| e.from == *id && e.stale)
                .count();
            let stale_incoming = index
                .edges
                .iter()
                .filter(|e| e.to == *id && e.stale)
                .count();
            let is_root = top_roots.contains(&s.id);

            nodes.push(GraphNode {
                id: s.id.clone(),
                kind: s.kind.clone(),
                is_external: false,
                file: Some(s.span.file.clone()),
                start_line: Some(s.span.start_line),
                end_line: Some(s.span.end_line),
                computed_hash: Some(s.computed_hash.clone()),
                declared_hash: s.declared_hash.as_ref().map(|d| d.raw.clone()),
                hash_status: hash_status.to_string(),
                intent: s.intent.clone(),
                parent: s.parent.clone(),
                children: s.children.clone(),
                stale_outgoing,
                stale_incoming,
                scc_id: node_to_scc.get(&s.id).copied(),
                depth,
                is_root,
            });
        } else {
            let is_ext_pkg = index.edges.iter().any(|e| e.is_external && e.to == *id);
            let stale_outgoing = index
                .edges
                .iter()
                .filter(|e| e.from == *id && e.stale)
                .count();
            let stale_incoming = index
                .edges
                .iter()
                .filter(|e| e.to == *id && e.stale)
                .count();
            if is_ext_pkg {
                let ver = index
                    .edges
                    .iter()
                    .find(|e| e.is_external && e.to == *id)
                    .and_then(|e| e.declared_version.clone());
                nodes.push(GraphNode {
                    id: id.clone(),
                    kind: "external".to_string(),
                    is_external: true,
                    file: None,
                    start_line: None,
                    end_line: None,
                    computed_hash: ver.clone(),
                    declared_hash: ver,
                    hash_status: "external".to_string(),
                    intent: "External package dependency".to_string(),
                    parent: None,
                    children: Vec::new(),
                    stale_outgoing,
                    stale_incoming,
                    scc_id: None,
                    depth,
                    is_root: false,
                });
            } else if let Some(rel_file) = id.strip_prefix("file:") {
                nodes.push(GraphNode {
                    id: id.clone(),
                    kind: "file".to_string(),
                    is_external: false,
                    file: Some(rel_file.to_string()),
                    start_line: None,
                    end_line: None,
                    computed_hash: None,
                    declared_hash: None,
                    hash_status: "unscoped".to_string(),
                    intent: "Unscoped file reference source".to_string(),
                    parent: None,
                    children: Vec::new(),
                    stale_outgoing,
                    stale_incoming,
                    scc_id: None,
                    depth,
                    is_root: false,
                });
            } else {
                nodes.push(GraphNode {
                    id: id.clone(),
                    kind: "missing".to_string(),
                    is_external: false,
                    file: None,
                    start_line: None,
                    end_line: None,
                    computed_hash: None,
                    declared_hash: None,
                    hash_status: "missing".to_string(),
                    intent: "Unresolved target Scope".to_string(),
                    parent: None,
                    children: Vec::new(),
                    stale_outgoing,
                    stale_incoming,
                    scc_id: None,
                    depth,
                    is_root: false,
                });
            }
        }
    }

    let edges: Vec<GraphEdge> = index
        .edges
        .iter()
        .filter(|e| visited_depths.contains_key(&e.from) && visited_depths.contains_key(&e.to))
        .cloned()
        .collect();

    let filtered_sccs: Vec<SccGroup> = scc_groups
        .into_iter()
        .filter(|g| g.members.iter().any(|m| visited_depths.contains_key(m)))
        .collect();

    GraphData {
        root: index.root.display().to_string(),
        project_name: cfg.project.name.clone(),
        focus: focus.map(str::to_string),
        direction,
        max_depth,
        expand: GraphExpand::None,
        nodes,
        edges,
        scc_groups: filtered_sccs,
    }
}

pub fn build_context_view(
    index: &ProjectIndex,
    cfg: &MelaConfig,
    focus: Option<&str>,
    max_depth: usize,
    reverse: bool,
    token_budget: Option<usize>,
) -> ContextView {
    let dir = if reverse {
        NavDirection::Up
    } else {
        NavDirection::Down
    };
    let roots = select_roots(index, focus, dir);
    let visited = bfs_reachable(index, &roots, max_depth, dir);
    let scc_groups = detect_dependency_sccs(index)
        .into_iter()
        .filter(|g| g.members.iter().any(|m| visited.contains_key(m)))
        .collect();

    // Order by BFS depth ascending, then Scope ID
    let mut ordered_ids: Vec<(String, usize)> = visited
        .into_iter()
        .filter(|(id, _)| index.scopes.contains_key(id))
        .collect();
    ordered_ids.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.cmp(&b.0)));

    let mut items = Vec::new();
    let mut used_tokens = 24usize; // Header overhead
    let mut omitted_scopes = 0usize;

    for (id, depth) in ordered_ids {
        let Some(scope) = index.scopes.get(&id) else {
            continue;
        };

        let summarize_intent = (focus.is_none() && depth >= 1)
            || matches!(token_budget, Some(budget) if depth >= 2 && used_tokens * 2 > budget);
        let intent_text = if summarize_intent {
            summarize_first_paragraph(&scope.intent)
        } else {
            scope.intent.clone()
        };

        let implemented_by: Vec<String> = index
            .edges
            .iter()
            .filter(|e| e.kind == RelationKind::Implements && e.to == id)
            .map(|e| e.from.clone())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();

        let mut seen_out = BTreeSet::new();
        let outgoing_calls: Vec<ContextLink> = index
            .edges
            .iter()
            .filter(|e| e.kind == RelationKind::Depends && e.from == id)
            .filter(|e| {
                !e.intent.is_empty()
                    || seen_out.insert((e.to.clone(), e.stale, e.declared_version.clone()))
            })
            .map(|e| ContextLink {
                peer: e.to.clone(),
                peer_location: index
                    .scopes
                    .get(&e.to)
                    .map(|t| format!("{}:{}-{}", t.span.file, t.span.start_line, t.span.end_line)),
                version: e.declared_version.clone(),
                stale: e.stale,
                intent: e.intent.clone(),
                location: e.location.clone(),
            })
            .collect();

        let mut seen_in = BTreeSet::new();
        let incoming_callers: Vec<ContextLink> = index
            .edges
            .iter()
            .filter(|e| e.kind == RelationKind::Depends && e.to == id)
            .filter(|e| {
                !e.intent.is_empty()
                    || seen_in.insert((e.from.clone(), e.stale, e.declared_version.clone()))
            })
            .map(|e| ContextLink {
                peer: e.from.clone(),
                peer_location: index
                    .scopes
                    .get(&e.from)
                    .map(|f| format!("{}:{}-{}", f.span.file, f.span.start_line, f.span.end_line)),
                version: e.declared_version.clone(),
                stale: e.stale,
                intent: e.intent.clone(),
                location: e.location.clone(),
            })
            .collect();

        let candidate = ContextItem {
            id: scope.id.clone(),
            kind: scope.kind.clone(),
            depth,
            location: format!(
                "{}:{}-{}",
                scope.span.file, scope.span.start_line, scope.span.end_line
            ),
            hash: scope.computed_hash.clone(),
            hash_valid: scope.hash_matches(),
            intent: intent_text,
            parent: scope.parent.clone(),
            children: scope.children.clone(),
            implements: scope.implements.iter().map(|i| i.target.clone()).collect(),
            implemented_by,
            outgoing_calls,
            incoming_callers,
        };

        let item_tokens = estimate_item_tokens(&candidate, reverse);
        if let Some(budget) = token_budget
            && !items.is_empty()
            && used_tokens + item_tokens > budget
        {
            omitted_scopes += 1;
            continue;
        }
        used_tokens += item_tokens;
        items.push(candidate);
    }

    ContextView {
        root: index.root.display().to_string(),
        project_name: cfg.project.name.clone(),
        focus: focus.map(str::to_string),
        reverse,
        max_depth,
        token_budget,
        estimated_tokens: used_tokens,
        omitted_scopes,
        items,
        scc_groups,
    }
}

fn select_roots(index: &ProjectIndex, focus: Option<&str>, direction: NavDirection) -> Vec<String> {
    if let Some(f) = focus {
        if index.scopes.contains_key(f) {
            return vec![f.to_string()];
        }
        // Prefix match fallback if exact scope doesn't exist (e.g. module prefix `auth`)
        let prefix = format!("{f}.");
        let prefixed: Vec<String> = index
            .scopes
            .keys()
            .filter(|k| k.starts_with(&prefix))
            .cloned()
            .collect();
        if !prefixed.is_empty() {
            return prefixed;
        }
        // Suffix, file path, or case-insensitive substring fallback (e.g. `send_handling_redirects` or `_auth.py`)
        let f_lower = f.to_ascii_lowercase();
        let fuzzy: Vec<String> = index
            .scopes
            .values()
            .filter(|s| {
                let id_l = s.id.to_ascii_lowercase();
                id_l.ends_with(&format!(".{f_lower}"))
                    || s.span.file.to_ascii_lowercase().contains(&f_lower)
                    || id_l.contains(&f_lower)
            })
            .map(|s| s.id.clone())
            .collect();
        if !fuzzy.is_empty() {
            return fuzzy;
        }
        return Vec::new();
    }

    if direction == NavDirection::Up {
        compute_leaf_roots(index)
    } else {
        compute_top_roots(index)
    }
}

fn compute_leaf_roots(index: &ProjectIndex) -> Vec<String> {
    if index.scopes.is_empty() {
        return Vec::new();
    }

    let mut leaves: Vec<String> = index
        .scopes
        .values()
        .filter(|s| {
            s.children.is_empty()
                && !index.edges.iter().any(|e| {
                    (e.kind == RelationKind::Implements
                        && e.to == s.id
                        && e.from != s.id
                        && index.scopes.contains_key(&e.from))
                        || (!e.is_external
                            && e.kind == RelationKind::Depends
                            && e.from == s.id
                            && e.to != s.id
                            && index.scopes.contains_key(&e.to))
                })
        })
        .map(|s| s.id.clone())
        .collect();

    let mut reachable = bfs_reachable(index, &leaves, usize::MAX, NavDirection::Up);
    while index.scopes.keys().any(|id| !reachable.contains_key(id)) {
        let next_leaf = index
            .scopes
            .values()
            .find(|s| s.children.is_empty() && !reachable.contains_key(&s.id))
            .or_else(|| {
                index
                    .scopes
                    .values()
                    .find(|s| !reachable.contains_key(&s.id))
            });
        let Some(seed) = next_leaf else {
            break;
        };
        let seed_id = seed.id.clone();
        let extra = bfs_reachable(
            index,
            std::slice::from_ref(&seed_id),
            usize::MAX,
            NavDirection::Up,
        );
        for (k, v) in extra {
            reachable.entry(k).or_insert(v);
        }
        leaves.push(seed_id);
    }

    leaves
}

fn compute_top_roots(index: &ProjectIndex) -> Vec<String> {
    if index.scopes.is_empty() {
        return Vec::new();
    }

    // Top-level roots: scopes with no `parent` and not implementing an existing higher-level spec
    let mut top: Vec<String> = index
        .scopes
        .values()
        .filter(|s| {
            s.parent.is_none()
                && !index.edges.iter().any(|e| {
                    e.kind == RelationKind::Implements
                        && e.from == s.id
                        && e.to != s.id
                        && index.scopes.contains_key(&e.to)
                })
        })
        .map(|s| s.id.clone())
        .collect();

    // Ensure components trapped in an `@implements` cycle are still anchored by a deterministic root
    let mut reachable = bfs_reachable(index, &top, usize::MAX, NavDirection::Down);
    while index.scopes.keys().any(|id| !reachable.contains_key(id)) {
        let next_root = index
            .scopes
            .values()
            .find(|s| s.parent.is_none() && !reachable.contains_key(&s.id))
            .or_else(|| {
                index
                    .scopes
                    .values()
                    .find(|s| !reachable.contains_key(&s.id))
            });
        let Some(seed) = next_root else {
            break;
        };
        let seed_id = seed.id.clone();
        let extra = bfs_reachable(
            index,
            std::slice::from_ref(&seed_id),
            usize::MAX,
            NavDirection::Down,
        );
        for (k, v) in extra {
            reachable.entry(k).or_insert(v);
        }
        top.push(seed_id);
    }

    top
}

fn bfs_reachable(
    index: &ProjectIndex,
    roots: &[String],
    max_depth: usize,
    direction: NavDirection,
) -> BTreeMap<String, usize> {
    let mut visited: BTreeMap<String, usize> = BTreeMap::new();
    let mut queue: VecDeque<(String, usize)> = VecDeque::new();

    for r in roots {
        visited.insert(r.clone(), 0);
        queue.push_back((r.clone(), 0));
    }

    while let Some((cur, depth)) = queue.pop_front() {
        if depth >= max_depth {
            continue;
        }

        let mut next_nodes = Vec::new();

        if matches!(direction, NavDirection::Down | NavDirection::Both) {
            // Downward:
            // 1. Contains: cur -> child
            // 2. Implements realization: spec (cur) <- implementer (e.from)
            // 3. Depends/Calls: caller (cur) -> callee (e.to)
            for e in &index.edges {
                match e.kind {
                    RelationKind::Contains if e.from == cur => {
                        next_nodes.push(e.to.clone());
                    }
                    RelationKind::Implements if e.to == cur => {
                        next_nodes.push(e.from.clone());
                    }
                    RelationKind::Depends if e.from == cur => {
                        next_nodes.push(e.to.clone());
                    }
                    _ => {}
                }
            }
        }

        if matches!(direction, NavDirection::Up | NavDirection::Both) {
            // Upward (Bottom-up: Implementation -> Design + Reverse Callers):
            // 1. Contains: parent (e.from) -> cur
            // 2. Implements: cur (e.from) -> higher-level spec (e.to)
            // 3. Depends/Calls: upstream caller (e.from) -> cur (e.to)
            for e in &index.edges {
                match e.kind {
                    RelationKind::Contains if e.to == cur => {
                        next_nodes.push(e.from.clone());
                    }
                    RelationKind::Implements if e.from == cur => {
                        next_nodes.push(e.to.clone());
                    }
                    RelationKind::Depends if e.to == cur => {
                        next_nodes.push(e.from.clone());
                    }
                    _ => {}
                }
            }
        }

        for nxt in next_nodes {
            if !visited.contains_key(&nxt) {
                visited.insert(nxt.clone(), depth + 1);
                queue.push_back((nxt, depth + 1));
            }
        }
    }

    visited
}

fn summarize_first_paragraph(intent: &str) -> String {
    let first: Vec<&str> = intent
        .lines()
        .take_while(|l| !l.trim().is_empty())
        .take(3)
        .collect();
    if first.is_empty() {
        intent.lines().next().unwrap_or("").to_string()
    } else {
        first.join(" ")
    }
}

pub fn estimate_tokens(s: &str) -> usize {
    let mut ascii_bytes = 0usize;
    let mut non_ascii_chars = 0usize;
    for ch in s.chars() {
        if ch.is_ascii() {
            ascii_bytes += 1;
        } else {
            non_ascii_chars += 1;
        }
    }
    (ascii_bytes / 4) + non_ascii_chars + 1
}

fn estimate_item_tokens(item: &ContextItem, reverse: bool) -> usize {
    let mut total = estimate_tokens(&item.id)
        + estimate_tokens(&item.location)
        + estimate_tokens(&item.intent)
        + 16;
    if reverse {
        for c in &item.incoming_callers {
            total += estimate_tokens(&c.peer) + estimate_tokens(&c.intent) + 6;
        }
    } else {
        for c in &item.outgoing_calls {
            total += estimate_tokens(&c.peer) + estimate_tokens(&c.intent) + 6;
        }
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{BoundaryStyle, Span};

    #[test]
    fn tarjan_detects_mutual_recursion_scc() {
        let mut idx = ProjectIndex::default();
        for id in ["a", "b", "c"] {
            idx.scopes.insert(
                id.to_string(),
                Scope {
                    id: id.to_string(),
                    kind: "fn".to_string(),
                    boundary_style: BoundaryStyle::ExplicitBlock,
                    span: Span {
                        file: "test.rs".to_string(),
                        start_line: 1,
                        end_line: 2,
                        start_byte: 0,
                        end_byte: 10,
                    },
                    header_start_line: 1,
                    header_end_line: 1,
                    comment_prefix: "//".to_string(),
                    comment_suffix: String::new(),
                    declared_hash: None,
                    computed_hash: "sha256:0000000000000000".to_string(),
                    intent: "test".to_string(),
                    explicit_parent: None,
                    parent: None,
                    children: Vec::new(),
                    implements: Vec::new(),
                    symbol_name: None,
                    ignored_calls: Vec::new(),
                },
            );
        }
        // a <-> b cycle, b -> c acyclic
        for (from, to) in [("a", "b"), ("b", "a"), ("b", "c")] {
            idx.edges.push(GraphEdge {
                from: from.to_string(),
                to: to.to_string(),
                kind: RelationKind::Depends,
                is_external: false,
                declared_version: None,
                target_version: None,
                stale: false,
                is_default: true,
                intent: String::new(),
                location: "test.rs:1".to_string(),
            });
        }
        let sccs = detect_dependency_sccs(&idx);
        assert_eq!(sccs.len(), 1);
        assert_eq!(sccs[0].members, vec!["a".to_string(), "b".to_string()]);
    }
}
