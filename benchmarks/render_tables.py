#!/usr/bin/env python3
"""Render the generated Markdown tables in docs/BENCHMARKS.md from archived JSON telemetry (use --check to detect drift)."""

from __future__ import annotations

import argparse
import json
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
RESULTS = ROOT / "benchmarks" / "results" / "multimodel_httpx_results.json"
SWE_RESULTS = ROOT / "benchmarks" / "results" / "swebench_pro_v2_results.json"
POLY_RESULTS = ROOT / "benchmarks" / "results" / "polyglot_chi_ky_results.json"
TRACE_BEFORE = ROOT / "benchmarks" / "results" / "polyglot_trace_opt_before.json"
GOV_RESULTS = ROOT / "benchmarks" / "results" / "governance_audit_results.json"
DOC = ROOT / "docs" / "BENCHMARKS.md"

SWE_REPOS = [
    ("navidrome", "`navidrome` (Go + React)"),
    ("flipt", "`flipt` (Go + Protobuf)"),
    ("ansible", "`ansible` (Python, 35k files)"),
]

MODEL_NAMES = {
    "claude-opus-5-5-medium": "Claude Opus 5.5",
    "claude-sonnet-5-5-medium": "Claude Sonnet 5.5",
    "codex/gpt-6.1-sol": "GPT-6.1 Sol",
    "codex/gpt-6-astra": "GPT-6 Astra",
}
TASK_ORDER = {"h1": 0, "h3": 1, "h4": 2}
POLY_MODEL_ORDER = [
    "GPT-6 Luna (low)",
    "GPT-6 Luna (high)",
    "GPT-6.1 Sol",
    "GPT-6 Astra",
    "Gemini 4 Hydrogen",
    "Gemini 4 Argon",
    "Gemini 4 Carbon",
]
POLY_TASK_ORDER = {"c1": 0, "c2": 1, "k1": 2, "k2": 3}
POLY_COND_ORDER = {"nomela": 0, "melao": 1, "mela": 2}


def fmt_delta(new: float | None, old: float | None, text: str) -> str:
    if new is None or old in (None, 0):
        return text
    pct = (new - old) / old * 100.0
    if abs(pct) < 0.05:
        return text
    sign = "+" if pct > 0 else ""
    cell = f"{text} ({sign}{pct:.1f}%)"
    return f"**{cell}**" if pct < 0 else cell


def verification(row: dict) -> str:
    if row["task"] == "h1":
        base = f"{row.get('score', '?')} rubric"
    else:
        summary = row.get("pytest_summary") or ""
        m = re.match(r"(\d+) passed", summary)
        n = m.group(1) if m else "?"
        base = f"{n}/{n} tests"
    if row.get("mela_strict_ok"):
        base += " + `mela check --strict`"
    return base if row.get("passed") else f"FAIL ({base})"


def render_swe(model_key: str) -> str:
    rows = {r["run"]: r for r in json.loads(SWE_RESULTS.read_text())}
    out = [
        "| Repository | Arm | Official Tests | Fresh In | Out (Think) | Cache Read | `read_file` / `rg` | 1st Edit Step | Wall Time |",
        "|---|---|---|---:|---:|---:|---:|---:|---:|",
    ]
    for key, label in SWE_REPOS:
        b = rows[f"swe-{key}-{model_key}-nomela"]
        for arm in ("nomela", "mela"):
            r = rows[f"swe-{key}-{model_key}-{arm}"]
            g = r.get("grade") or {}
            tests = f"{g.get('passed_required', '?')}/{g.get('required_count', '?')}"
            if arm == "mela" and g.get("mela_check_ok"):
                tests += " + `mela check`"
            ref = b if arm == "mela" else None
            d = (lambda k: ref[k]) if ref else (lambda k: None)
            out.append(
                "| "
                + " | ".join(
                    [
                        label,
                        "**mela**" if arm == "mela" else "baseline",
                        tests if g.get("passed") else f"FAIL ({tests})",
                        fmt_delta(r["input_tokens"], d("input_tokens"), f"{r['input_tokens']:,}"),
                        fmt_delta(r["output_tokens"], d("output_tokens"), f"{r['output_tokens']:,}")
                        + " ("
                        + fmt_delta(r["thinking_tokens"], d("thinking_tokens"), f"{r['thinking_tokens']:,}")
                        + ")",
                        fmt_delta(r["cache_read_tokens"], d("cache_read_tokens"), f"{r['cache_read_tokens']:,}"),
                        fmt_delta(r["read_file_calls"], d("read_file_calls"), str(r["read_file_calls"]))
                        + " / "
                        + fmt_delta(r["rg_calls"], d("rg_calls"), str(r["rg_calls"])),
                        fmt_delta(r["first_edit_step"], d("first_edit_step"), f"step {r['first_edit_step']}"),
                        fmt_delta(r["duration_seconds"], d("duration_seconds"), f"{r['duration_seconds']:,.1f}s"),
                    ]
                )
                + " |"
            )
    return "\n".join(out)


def render() -> str:
    rows = [r for r in json.loads(RESULTS.read_text()) if r["task"] in TASK_ORDER]
    by_key = {(r["model"], r["task"], r["condition"]): r for r in rows}
    rows.sort(key=lambda r: (r["harness"] != "agy", TASK_ORDER[r["task"]], r["model"], r["condition"] != "nomela"))

    out = [
        "| Task | Model (Harness) | Arm | Verification | Fresh In | Out | Cache Read | Steps | 1st Edit | Reads / `rg` / `mela` | Wall Time |",
        "|---|---|---|---|---:|---:|---:|---:|---:|---:|---:|",
    ]
    for r in rows:
        base = by_key.get((r["model"], r["task"], "nomela")) if r["condition"] == "mela" else None
        g = (lambda k: base.get(k)) if base else (lambda k: None)
        arm = "**mela**" if r["condition"] == "mela" else "baseline"
        model = f"{MODEL_NAMES.get(r['model'], r['model'])} (`{r['harness'].replace('-', ' ')}`)"
        steps_unit = " cmds" if r["harness"] == "codex-exec" else ""
        dur = r.get("duration_seconds")
        out.append(
            "| "
            + " | ".join(
                [
                    f"`{r['task'].upper()}`",
                    model,
                    arm,
                    verification(r),
                    fmt_delta(r["input_tokens"], g("input_tokens"), f"{r['input_tokens']:,}"),
                    fmt_delta(r["output_tokens"], g("output_tokens"), f"{r['output_tokens']:,}"),
                    fmt_delta(r["cache_read_tokens"], g("cache_read_tokens"), f"{r['cache_read_tokens']:,}"),
                    fmt_delta(r["steps"], g("steps"), f"{r['steps']}{steps_unit}"),
                    "—" if r.get("first_edit_step") is None else str(r["first_edit_step"]),
                    f"{r['read_file_calls']} / {r['rg_calls']} / {r['mela_calls']}",
                    "—" if not dur else fmt_delta(dur, g("duration_seconds"), f"{dur:.1f}s"),
                ]
            )
            + " |"
        )
    return "\n".join(out)


def render_polyglot_3arm() -> str:
    rows = json.loads(POLY_RESULTS.read_text())
    by_key = {(r["model_label"], r["task"], r["condition"]): r for r in rows}
    model_idx = {m: i for i, m in enumerate(POLY_MODEL_ORDER)}
    rows.sort(
        key=lambda r: (
            model_idx.get(r["model_label"], 99),
            POLY_TASK_ORDER.get(r["task"], 99),
            POLY_COND_ORDER.get(r["condition"], 99),
        )
    )
    out = [
        "| Model (Harness) | Task | Arm | Suite & Strict Gate | AST Unref | Fresh In | Out | Cache Read | Steps | 1st Edit | Reads / `rg` / `mela` | Wall Time |",
        "|---|---|---|---|---:|---:|---:|---:|---:|---:|---:|---:|",
    ]
    for r in rows:
        cond = r["condition"]
        base = by_key.get((r["model_label"], r["task"], "nomela")) if cond != "nomela" else None
        g = (lambda k: base.get(k)) if base else (lambda k: None)
        arm = "baseline" if cond == "nomela" else (f"**{cond}**" if cond == "mela" else "`melao`")
        harness_short = "codex" if r["harness"] == "codex-exec" else "agy"
        model_col = f"{r['model_label']} (`{harness_short}`)"
        task_label = f"`chi:{r['task'].upper()}`" if r["task"].startswith("c") else f"`ky:{r['task'].upper()}`"
        gate = "PASS" if r.get("passed") else "FAIL"
        if cond in ("mela", "melao") and r.get("mela_strict_ok"):
            gate += f" + `{cond} --strict`"
        unref = "—" if cond == "nomela" else str(r.get("ast_unreferenced_calls", 0))
        if unref not in ("—", "0"):
            unref = f"**{unref}**"
        dur = r.get("duration_seconds")
        out.append(
            "| "
            + " | ".join(
                [
                    model_col,
                    task_label,
                    arm,
                    gate,
                    unref,
                    fmt_delta(r["input_tokens"], g("input_tokens"), f"{r['input_tokens']:,}"),
                    fmt_delta(r["output_tokens"], g("output_tokens"), f"{r['output_tokens']:,}"),
                    fmt_delta(r["cache_read_tokens"], g("cache_read_tokens"), f"{r['cache_read_tokens']:,}"),
                    fmt_delta(r["steps"], g("steps"), str(r["steps"])),
                    "—" if r.get("first_edit_step") is None else str(r["first_edit_step"]),
                    f"{r['read_file_calls']} / {r['rg_calls']} / {r['mela_calls']}",
                    "—" if not dur else fmt_delta(dur, g("duration_seconds"), f"{dur:.1f}s"),
                ]
            )
            + " |"
        )
    return "\n".join(out)


def render_trace_opt() -> str:
    before_rows = {r["run"]: r for r in json.loads(TRACE_BEFORE.read_text())}
    after_rows = {r["run"]: r for r in json.loads(POLY_RESULTS.read_text())}
    order = [
        "poly-c2-luna-high-mela",
        "poly-c1-luna-high-mela",
        "poly-k2-luna-low-mela",
        "poly-c1-luna-low-mela",
    ]
    out = [
        "| Run (`mela` Arm) | Phase | Fresh In | Out | Cache Read | Steps | Reads / `rg` / `mela` | Wall Time |",
        "|---|---|---:|---:|---:|---:|---:|---:|",
    ]
    for rid in order:
        b = before_rows[rid]
        a = after_rows[rid]
        label = f"`{rid}`"
        out.append(
            "| "
            + " | ".join(
                [
                    label,
                    "Pre-Opt (Round 1)",
                    f"{b['input_tokens']:,}",
                    f"{b['output_tokens']:,}",
                    f"{b['cache_read_tokens']:,}",
                    str(b["steps"]),
                    f"{b['read_file_calls']} / {b['rg_calls']} / {b['mela_calls']}",
                    f"{b['duration_seconds']:.1f}s",
                ]
            )
            + " |"
        )
        out.append(
            "| "
            + " | ".join(
                [
                    label,
                    "**Post-Opt (Round 2)**",
                    fmt_delta(a["input_tokens"], b["input_tokens"], f"{a['input_tokens']:,}"),
                    fmt_delta(a["output_tokens"], b["output_tokens"], f"{a['output_tokens']:,}"),
                    fmt_delta(a["cache_read_tokens"], b["cache_read_tokens"], f"{a['cache_read_tokens']:,}"),
                    fmt_delta(a["steps"], b["steps"], str(a["steps"])),
                    f"{a['read_file_calls']} / {a['rg_calls']} / {a['mela_calls']}",
                    fmt_delta(a["duration_seconds"], b["duration_seconds"], f"{a['duration_seconds']:.1f}s"),
                ]
            )
            + " |"
        )
    return "\n".join(out)


def render_governance() -> str:
    data = json.loads(GOV_RESULTS.read_text())["results"]
    out = [
        "| Repository (Language) | Scopes | Span Parity (`mela`=`melao`) | Hash Parity (`mela`=`melao`) | Stale `@ref` Recall | Direct Call `@ref` Recall* | `melao check` | `mela check` | `mela search` |",
        "|---|---:|---:|---:|---:|---:|---:|---:|---:|",
    ]
    for r in data:
        label = r.get("label", r["repo"])
        lat = r["latency_ms"]
        out.append(
            "| "
            + " | ".join(
                [
                    f"`{label}`",
                    str(r["total_scopes"]),
                    f"**{r['span_parity']}** ({r['parity_pct']:.0f}%)",
                    f"**{r['hash_parity']}** ({r['parity_pct']:.0f}%)",
                    f"**{r['stale_propagation']}** ({r['stale_propagation_pct']:.0f}%)",
                    f"{r['ref_deletion_recall']} ({r['ref_deletion_recall_pct']:.1f}%)",
                    f"**{lat['melao_check_strict']:.1f}ms**",
                    f"{lat['mela_check_strict']:.1f}ms",
                    f"{lat['mela_search']:.1f}ms",
                ]
            )
            + " |"
        )
    return "\n".join(out)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="Exit non-zero if docs/BENCHMARKS.md is out of date")
    args = parser.parse_args()

    doc = DOC.read_text()
    updated = doc
    for name, table in (
        ("multimodel-table", render()),
        ("swe-carbon-table", render_swe("carb")),
        ("swe-hydrogen-table", render_swe("hyd")),
        ("polyglot-3arm-table", render_polyglot_3arm()),
        ("trace-opt-table", render_trace_opt()),
        ("governance-parity-table", render_governance()),
    ):
        begin, end = f"<!-- {name}:begin -->", f"<!-- {name}:end -->"
        start, stop = updated.index(begin) + len(begin), updated.index(end)
        updated = updated[:start] + "\n" + table + "\n" + updated[stop:]
    if args.check:
        if updated != doc:
            raise SystemExit("docs/BENCHMARKS.md tables are stale; run benchmarks/render_tables.py")
        print("benchmark tables up to date")
        return
    DOC.write_text(updated)
    print(f"Updated {DOC.relative_to(ROOT)}")


if __name__ == "__main__":
    main()
