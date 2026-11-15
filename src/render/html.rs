use anyhow::Result;

use crate::graph::GraphData;

pub fn format_html(graph: &GraphData) -> Result<String> {
    let json_payload = serde_json::to_string(graph)?.replace("</", "<\\/");
    let title = html_escape(&graph.project_name);

    Ok(HTML_TEMPLATE
        .replace("__MELA_TITLE__", &title)
        .replace("__MELA_JSON_PAYLOAD__", &json_payload))
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

const HTML_TEMPLATE: &str = r####"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="UTF-8" />
<meta name="viewport" content="width=device-width, initial-scale=1.0" />
<title>Meta-lang Architecture &amp; Intent Explorer — __MELA_TITLE__</title>
<style>
  :root {
    --bg: #0f172a;
    --panel: #1e293b;
    --panel-alt: #0b1120;
    --border: #334155;
    --text: #f1f5f9;
    --muted: #94a3b8;
    --accent: #38bdf8;
    --indigo: #818cf8;
    --green: #34d399;
    --amber: #fbbf24;
    --red: #f87171;
  }
  * { box-sizing: border-box; }
  body {
    margin: 0;
    font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Inter, Roboto, sans-serif;
    background: var(--bg);
    color: var(--text);
    height: 100vh;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  header {
    height: 54px;
    padding: 0 16px;
    background: var(--panel-alt);
    border-bottom: 1px solid var(--border);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }
  .brand {
    display: flex;
    align-items: center;
    gap: 10px;
    font-weight: 600;
    font-size: 15px;
  }
  .badge {
    font-size: 11px;
    padding: 2px 7px;
    border-radius: 999px;
    background: #1e3a8a;
    color: #bae6fd;
    font-weight: 600;
  }
  .controls {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
    font-size: 12px;
  }
  input[type="search"], select, button {
    background: var(--panel);
    color: var(--text);
    border: 1px solid var(--border);
    border-radius: 6px;
    padding: 5px 10px;
    font-size: 12px;
  }
  button { cursor: pointer; }
  button:hover { border-color: var(--accent); }
  button.active { background: #0284c7; border-color: #38bdf8; color: white; }
  main {
    flex: 1;
    display: grid;
    grid-template-columns: 290px 1fr 370px;
    min-height: 0;
  }
  aside.left {
    background: var(--panel-alt);
    border-right: 1px solid var(--border);
    overflow-y: auto;
    padding: 12px;
  }
  aside.right {
    background: var(--panel-alt);
    border-left: 1px solid var(--border);
    overflow-y: auto;
    padding: 16px;
  }
  section.canvas-wrap {
    position: relative;
    overflow: hidden;
    background: radial-gradient(circle at center, #131c31 0%, #0b1120 100%);
  }
  svg#graph {
    width: 100%;
    height: 100%;
    cursor: grab;
  }
  svg#graph:active { cursor: grabbing; }
  .section-title {
    font-size: 11px;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--muted);
    margin: 14px 0 6px;
    font-weight: 600;
  }
  .tree-item {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 4px 6px;
    border-radius: 5px;
    cursor: pointer;
    font-size: 12.5px;
    user-select: none;
  }
  .tree-item:hover { background: rgba(56, 189, 248, 0.1); }
  .tree-item.selected { background: rgba(56, 189, 248, 0.22); color: #e0f2fe; }
  .tree-toggle {
    width: 14px;
    text-align: center;
    color: var(--muted);
    font-size: 10px;
  }
  .dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    flex-shrink: 0;
  }
  .dot.valid { background: var(--green); }
  .dot.modified, .dot.missing { background: var(--red); }
  .dot.stale { background: var(--amber); }
  .dot.external { background: var(--muted); }
  .intent-box {
    background: var(--panel);
    border: 1px solid var(--border);
    border-radius: 8px;
    padding: 10px 12px;
    font-size: 12.5px;
    line-height: 1.55;
    white-space: pre-wrap;
    color: #e2e8f0;
  }
  .kv {
    font-size: 12px;
    margin: 4px 0;
    color: var(--muted);
  }
  .kv code {
    color: var(--text);
    background: var(--panel);
    padding: 1px 5px;
    border-radius: 4px;
    font-size: 11.5px;
  }
  .edge-card {
    background: var(--panel);
    border: 1px solid var(--border);
    border-radius: 6px;
    padding: 8px 10px;
    margin-bottom: 6px;
    font-size: 12px;
    cursor: pointer;
  }
  .edge-card:hover { border-color: var(--accent); }
  .edge-card.stale { border-color: var(--red); background: rgba(248, 113, 113, 0.08); }
  .legend {
    position: absolute;
    bottom: 12px;
    left: 12px;
    background: rgba(15, 23, 42, 0.9);
    border: 1px solid var(--border);
    border-radius: 8px;
    padding: 8px 12px;
    font-size: 11px;
    display: flex;
    gap: 14px;
    color: var(--muted);
  }
</style>
</head>
<body>
<header>
  <div class="brand">
    <span>Meta-lang Explorer</span>
    <span class="badge" id="proj-name"></span>
    <span class="badge" id="stats-badge"></span>
  </div>
  <div class="controls">
    <input type="search" id="search" placeholder="Filter scopes or intent..." />
    <label>Mode:
      <select id="nav-mode">
        <option value="all">Unified (Design + Calls)</option>
        <option value="topdown">Top-Down (Spec → Impl)</option>
        <option value="bottomup">Bottom-Up (Impl → Spec)</option>
        <option value="calls">Call Dependencies Only</option>
      </select>
    </label>
    <label>Depth: <span id="depth-val">4</span>
      <input type="range" id="depth-slider" min="1" max="8" value="4" />
    </label>
    <button id="btn-focus">Focus Selected</button>
    <button id="btn-reset">Reset View</button>
  </div>
</header>
<main>
  <aside class="left">
    <div class="section-title" style="margin-top:0">Hierarchy &amp; Scopes</div>
    <div id="tree-root"></div>
    <div id="scc-section"></div>
  </aside>
  <section class="canvas-wrap">
    <svg id="graph">
      <defs>
        <marker id="arrow-contains" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="6" markerHeight="6" orient="auto-start-reverse">
          <path d="M 0 1 L 10 5 L 0 9 z" fill="#64748b"/>
        </marker>
        <marker id="arrow-implements" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="6" markerHeight="6" orient="auto-start-reverse">
          <path d="M 0 1 L 10 5 L 0 9 z" fill="#818cf8"/>
        </marker>
        <marker id="arrow-depends" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="6" markerHeight="6" orient="auto-start-reverse">
          <path d="M 0 1 L 10 5 L 0 9 z" fill="#38bdf8"/>
        </marker>
        <marker id="arrow-stale" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="6" markerHeight="6" orient="auto-start-reverse">
          <path d="M 0 1 L 10 5 L 0 9 z" fill="#f87171"/>
        </marker>
      </defs>
      <g id="viewport"></g>
    </svg>
    <div class="legend">
      <span><strong style="color:#64748b">──▸</strong> Contains</span>
      <span><strong style="color:#818cf8">- -▸</strong> Implements</span>
      <span><strong style="color:#38bdf8">══▸</strong> Calls / Depends</span>
      <span><strong style="color:#f87171">══▸</strong> Stale Hash</span>
    </div>
  </section>
  <aside class="right" id="inspector">
    <div style="color:var(--muted);font-size:13px;">Select any Scope node to inspect its Intent, Hash, source span, and bi-directional dependencies.</div>
  </aside>
</main>
<script>
const DATA = __MELA_JSON_PAYLOAD__;
const nodesById = new Map(DATA.nodes.map(n => [n.id, n]));
let selectedId = DATA.focus || (DATA.nodes[0] && DATA.nodes[0].id) || null;
let focusedId = DATA.focus || null;
let navMode = "all";
let maxDepth = Math.min(8, Math.max(1, DATA.max_depth || 4));
let searchQuery = "";
const collapsedIds = new Set();
let panX = 40, panY = 40, scale = 1.0;

document.getElementById("proj-name").textContent = DATA.project_name;
document.getElementById("stats-badge").textContent = `${DATA.nodes.length} nodes · ${DATA.edges.length} edges`;
document.getElementById("depth-slider").value = maxDepth;
document.getElementById("depth-val").textContent = maxDepth;

function dotClass(node) {
  if (node.is_external) return "external";
  if (node.hash_status !== "valid") return "modified";
  if (node.stale_outgoing > 0) return "stale";
  return "valid";
}

function escapeHtml(s) {
  return String(s || "").replace(/[&<>"']/g, m => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[m]));
}

function renderSidebarTree() {
  const container = document.getElementById("tree-root");
  container.innerHTML = "";
  const q = searchQuery.toLowerCase();
  const roots = DATA.nodes.filter(n => !n.parent || !nodesById.has(n.parent));

  function appendNode(node, indent, seen) {
    if (seen.has(node.id)) return;
    seen.add(node.id);
    const matchesSelf = !q || node.id.toLowerCase().includes(q) || (node.intent || "").toLowerCase().includes(q);
    const kids = (node.children || []).map(cid => nodesById.get(cid)).filter(Boolean);
    const isCollapsed = collapsedIds.has(node.id);

    if (matchesSelf || !q) {
      const row = document.createElement("div");
      row.className = "tree-item" + (node.id === selectedId ? " selected" : "");
      row.style.paddingLeft = (6 + indent * 14) + "px";

      const toggle = document.createElement("span");
      toggle.className = "tree-toggle";
      toggle.textContent = kids.length ? (isCollapsed ? "▶" : "▼") : "·";
      toggle.onclick = (ev) => {
        ev.stopPropagation();
        if (kids.length) {
          if (collapsedIds.has(node.id)) collapsedIds.delete(node.id);
          else collapsedIds.add(node.id);
          renderAll();
        }
      };

      const dot = document.createElement("span");
      dot.className = "dot " + dotClass(node);

      const label = document.createElement("span");
      label.style.overflow = "hidden";
      label.style.textOverflow = "ellipsis";
      label.style.whiteSpace = "nowrap";
      label.textContent = node.id + (node.scc_id ? ` ⟳#${node.scc_id}` : "");

      row.appendChild(toggle);
      row.appendChild(dot);
      row.appendChild(label);
      row.onclick = () => {
        selectedId = node.id;
        renderAll();
      };
      container.appendChild(row);
    }

    if (!isCollapsed || q) {
      for (const child of kids) appendNode(child, indent + 1, seen);
    }
  }

  const seen = new Set();
  for (const r of roots) appendNode(r, 0, seen);

  const sccSec = document.getElementById("scc-section");
  if (DATA.scc_groups && DATA.scc_groups.length) {
    let html = `<div class="section-title">Cyclic Groups (SCC)</div>`;
    for (const g of DATA.scc_groups) {
      html += `<div class="edge-card" onclick="selectFirst('${escapeHtml(g.members[0])}')">
        <strong>⟳ SCC #${g.id}</strong> (${g.members.length} scopes)<br/>
        <span style="color:var(--muted);font-size:11px">${g.members.map(escapeHtml).join(" ↔ ")}</span>
      </div>`;
    }
    sccSec.innerHTML = html;
  } else {
    sccSec.innerHTML = "";
  }
}

window.selectFirst = function(id) {
  selectedId = id;
  renderAll();
};

function computeVisibleSubgraph() {
  const q = searchQuery.toLowerCase();
  const activeEdges = DATA.edges.filter(e => {
    if (navMode === "calls") return e.kind === "depends";
    return true;
  });

  let seeds = [];
  if (focusedId && nodesById.has(focusedId)) {
    seeds = [focusedId];
  } else if (navMode === "bottomup" && selectedId && nodesById.has(selectedId)) {
    seeds = [selectedId];
  } else {
    seeds = DATA.nodes.filter(n => n.is_root && !n.is_external).map(n => n.id);
    if (!seeds.length) seeds = DATA.nodes.filter(n => !n.is_external).map(n => n.id);
  }

  const layers = new Map();
  const queue = [];
  for (const s of seeds) {
    layers.set(s, 0);
    queue.push([s, 0]);
  }

  while (queue.length) {
    const [cur, d] = queue.shift();
    if (d >= maxDepth) continue;
    if (collapsedIds.has(cur) && cur !== focusedId) continue;

    for (const e of activeEdges) {
      let next = null;
      if (navMode === "bottomup") {
        if (e.kind === "contains" && e.to === cur) next = e.from;
        else if (e.kind === "implements" && e.from === cur) next = e.to;
        else if (e.kind === "depends" && e.to === cur) next = e.from;
      } else if (navMode === "topdown") {
        if (e.kind === "contains" && e.from === cur) next = e.to;
        else if (e.kind === "implements" && e.to === cur) next = e.from;
        else if (e.kind === "depends" && e.from === cur) next = e.to;
      } else {
        if (e.from === cur) next = e.to;
        else if (e.kind === "implements" && e.to === cur) next = e.from;
      }
      if (next && !layers.has(next)) {
        layers.set(next, d + 1);
        queue.push([next, d + 1]);
      }
    }
  }

  const visNodes = [];
  for (const [id, d] of layers.entries()) {
    const n = nodesById.get(id);
    if (!n) continue;
    if (q && !n.id.toLowerCase().includes(q) && !(n.intent || "").toLowerCase().includes(q)) continue;
    visNodes.push({ node: n, layer: d });
  }

  const visSet = new Set(visNodes.map(v => v.node.id));
  const visEdges = activeEdges.filter(e => visSet.has(e.from) && visSet.has(e.to));
  return { visNodes, visEdges };
}

function renderGraph() {
  const vp = document.getElementById("viewport");
  vp.innerHTML = "";
  vp.setAttribute("transform", `translate(${panX},${panY}) scale(${scale})`);

  const { visNodes, visEdges } = computeVisibleSubgraph();
  const byLayer = new Map();
  for (const item of visNodes) {
    if (!byLayer.has(item.layer)) byLayer.set(item.layer, []);
    byLayer.get(item.layer).push(item.node);
  }

  const NODE_W = 210, NODE_H = 56, GAP_X = 42, GAP_Y = 86;
  const pos = new Map();
  const sortedLayers = Array.from(byLayer.keys()).sort((a, b) => a - b);

  for (const l of sortedLayers) {
    const row = byLayer.get(l);
    row.sort((a, b) => a.id.localeCompare(b.id));
    row.forEach((n, idx) => {
      pos.set(n.id, {
        x: idx * (NODE_W + GAP_X),
        y: l * (NODE_H + GAP_Y)
      });
    });
  }

  for (const e of visEdges) {
    const p1 = pos.get(e.from);
    const p2 = pos.get(e.to);
    if (!p1 || !p2) continue;
    const x1 = p1.x + NODE_W / 2;
    const y1 = p1.y + NODE_H;
    const x2 = p2.x + NODE_W / 2;
    const y2 = p2.y;
    const dy = Math.max(36, Math.abs(y2 - y1) * 0.45);

    const path = document.createElementNS("http://www.w3.org/2000/svg", "path");
    const d = y1 <= y2
      ? `M ${x1} ${y1} C ${x1} ${y1 + dy}, ${x2} ${y2 - dy}, ${x2} ${y2}`
      : `M ${p1.x + NODE_W} ${p1.y + NODE_H / 2} C ${p1.x + NODE_W + 50} ${p1.y}, ${p2.x + NODE_W + 50} ${p2.y}, ${p2.x + NODE_W} ${p2.y + NODE_H / 2}`;
    path.setAttribute("d", d);
    path.setAttribute("fill", "none");

    let stroke = "#38bdf8", marker = "url(#arrow-depends)", dash = "";
    if (e.stale) {
      stroke = "#f87171"; marker = "url(#arrow-stale)";
    } else if (e.kind === "contains") {
      stroke = "#64748b"; marker = "url(#arrow-contains)";
    } else if (e.kind === "implements") {
      stroke = "#818cf8"; marker = "url(#arrow-implements)"; dash = "5,4";
    }
    path.setAttribute("stroke", stroke);
    path.setAttribute("stroke-width", e.stale ? "2.3" : "1.6");
    if (dash) path.setAttribute("stroke-dasharray", dash);
    path.setAttribute("marker-end", marker);
    vp.appendChild(path);
  }

  for (const { node } of visNodes) {
    const p = pos.get(node.id);
    if (!p) continue;
    const g = document.createElementNS("http://www.w3.org/2000/svg", "g");
    g.setAttribute("transform", `translate(${p.x},${p.y})`);
    g.style.cursor = "pointer";

    const rect = document.createElementNS("http://www.w3.org/2000/svg", "rect");
    rect.setAttribute("width", NODE_W);
    rect.setAttribute("height", NODE_H);
    rect.setAttribute("rx", "8");
    const isSel = node.id === selectedId;
    let border = isSel ? "#38bdf8" : "#334155";
    if (node.hash_status !== "valid" && !node.is_external) border = "#f87171";
    else if (node.stale_outgoing > 0) border = "#fbbf24";

    rect.setAttribute("fill", isSel ? "#1e3a5f" : (node.is_external ? "#0f172a" : "#1e293b"));
    rect.setAttribute("stroke", border);
    rect.setAttribute("stroke-width", isSel ? "2.4" : "1.4");
    g.appendChild(rect);

    const title = document.createElementNS("http://www.w3.org/2000/svg", "text");
    title.setAttribute("x", "10");
    title.setAttribute("y", "22");
    title.setAttribute("fill", "#f8fafc");
    title.setAttribute("font-size", "12.5");
    title.setAttribute("font-weight", "600");
    const shortLabel = node.id.length > 24 ? "…" + node.id.slice(-23) : node.id;
    title.textContent = shortLabel;
    g.appendChild(title);

    const sub = document.createElementNS("http://www.w3.org/2000/svg", "text");
    sub.setAttribute("x", "10");
    sub.setAttribute("y", "41");
    sub.setAttribute("fill", "#94a3b8");
    sub.setAttribute("font-size", "10.5");
    const hShort = (node.computed_hash || "").replace("sha256:", "").slice(0, 10);
    const sccTxt = node.scc_id ? ` · SCC#${node.scc_id}` : "";
    sub.textContent = `${node.kind}${hShort ? " · " + hShort : ""}${sccTxt}`;
    g.appendChild(sub);

    g.onclick = () => {
      selectedId = node.id;
      renderAll();
    };
    g.ondblclick = () => {
      if (collapsedIds.has(node.id)) collapsedIds.delete(node.id);
      else collapsedIds.add(node.id);
      renderAll();
    };
    vp.appendChild(g);
  }
}

function renderInspector() {
  const panel = document.getElementById("inspector");
  const node = selectedId ? nodesById.get(selectedId) : null;
  if (!node) {
    panel.innerHTML = `<div style="color:var(--muted)">Select a Scope node to inspect details.</div>`;
    return;
  }

  const loc = node.file ? `${node.file}:${node.start_line}-${node.end_line}` : "external";
  const outgoing = DATA.edges.filter(e => e.from === node.id && e.kind !== "contains");
  const incoming = DATA.edges.filter(e => e.to === node.id && e.kind !== "contains");

  let html = `
    <div style="display:flex;justify-content:space-between;align-items:center;gap:8px;">
      <h3 style="margin:0;font-size:15px;word-break:break-all;">${escapeHtml(node.id)}</h3>
      <span class="badge">${escapeHtml(node.kind)}</span>
    </div>
    <div class="kv" style="margin-top:8px;">Location: <code>${escapeHtml(loc)}</code></div>
    <div class="kv">Computed Hash: <code>${escapeHtml(node.computed_hash || "-")}</code></div>
    <div class="kv">Declared Hash: <code>${escapeHtml(node.declared_hash || "<missing>")}</code> (<strong>${escapeHtml(node.hash_status.toUpperCase())}</strong>)</div>
    ${node.parent ? `<div class="kv">Parent: <code style="cursor:pointer" onclick="selectFirst('${escapeHtml(node.parent)}')">${escapeHtml(node.parent)}</code></div>` : ""}
    ${node.scc_id ? `<div class="kv" style="color:var(--amber)">Member of Cyclic SCC Group #${node.scc_id}</div>` : ""}
    <div class="section-title">Design Intent</div>
    <div class="intent-box">${escapeHtml(node.intent || "<empty>")}</div>
  `;

  if (outgoing.length) {
    html += `<div class="section-title">Outgoing Dependencies &amp; Specs (${outgoing.length})</div>`;
    for (const e of outgoing) {
      html += `<div class="edge-card ${e.stale ? 'stale' : ''}" onclick="selectFirst('${escapeHtml(e.to)}')">
        <div><strong>${escapeHtml(e.kind.toUpperCase())} → ${escapeHtml(e.to)}</strong> ${e.stale ? '<span style="color:var(--red)">[STALE]</span>' : ''}</div>
        <div style="color:var(--muted);font-size:11px;margin-top:2px;">ref: ${escapeHtml(e.declared_version || "<missing>")} · @ ${escapeHtml(e.location)}</div>
        ${e.intent ? `<div style="margin-top:4px;color:#cbd5e1;">${escapeHtml(e.intent)}</div>` : `<div style="margin-top:2px;color:var(--muted);font-style:italic;">default</div>`}
      </div>`;
    }
  }

  if (incoming.length) {
    html += `<div class="section-title">Referenced / Realized By (${incoming.length})</div>`;
    for (const e of incoming) {
      html += `<div class="edge-card ${e.stale ? 'stale' : ''}" onclick="selectFirst('${escapeHtml(e.from)}')">
        <div><strong>← ${escapeHtml(e.from)}</strong> (${escapeHtml(e.kind)}) ${e.stale ? '<span style="color:var(--red)">[STALE]</span>' : ''}</div>
        <div style="color:var(--muted);font-size:11px;margin-top:2px;">ref: ${escapeHtml(e.declared_version || "-")} · @ ${escapeHtml(e.location)}</div>
        ${e.intent ? `<div style="margin-top:4px;color:#cbd5e1;">${escapeHtml(e.intent)}</div>` : ""}
      </div>`;
    }
  }

  panel.innerHTML = html;
}

function renderAll() {
  renderSidebarTree();
  renderGraph();
  renderInspector();
}

document.getElementById("search").oninput = (e) => { searchQuery = e.target.value; renderAll(); };
document.getElementById("nav-mode").onchange = (e) => { navMode = e.target.value; renderAll(); };
document.getElementById("depth-slider").oninput = (e) => {
  maxDepth = parseInt(e.target.value, 10);
  document.getElementById("depth-val").textContent = maxDepth;
  renderAll();
};
document.getElementById("btn-focus").onclick = () => {
  focusedId = selectedId;
  document.getElementById("btn-focus").classList.toggle("active", !!focusedId);
  renderAll();
};
document.getElementById("btn-reset").onclick = () => {
  focusedId = null;
  collapsedIds.clear();
  panX = 40; panY = 40; scale = 1.0;
  document.getElementById("btn-focus").classList.remove("active");
  renderAll();
};

const svg = document.getElementById("graph");
let dragging = false, lastX = 0, lastY = 0;
svg.addEventListener("mousedown", (e) => { dragging = true; lastX = e.clientX; lastY = e.clientY; });
window.addEventListener("mousemove", (e) => {
  if (!dragging) return;
  panX += e.clientX - lastX;
  panY += e.clientY - lastY;
  lastX = e.clientX;
  lastY = e.clientY;
  document.getElementById("viewport").setAttribute("transform", `translate(${panX},${panY}) scale(${scale})`);
});
window.addEventListener("mouseup", () => { dragging = false; });
svg.addEventListener("wheel", (e) => {
  e.preventDefault();
  const factor = e.deltaY < 0 ? 1.1 : 0.9;
  scale = Math.min(2.8, Math.max(0.25, scale * factor));
  document.getElementById("viewport").setAttribute("transform", `translate(${panX},${panY}) scale(${scale})`);
}, { passive: false });

renderAll();
</script>
</body>
</html>
"####;
