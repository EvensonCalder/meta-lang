#!/usr/bin/env python3
"""Render the generated Markdown tables in docs/BENCHMARKS.md from archived JSON telemetry (use --check to detect drift)."""

from __future__ import annotations

import argparse
import json
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
RESULTS = ROOT / "benchmarks" / "results" / "multimodel_httpx_results.json"
DOC = ROOT / "docs" / "BENCHMARKS.md"
SWE_RESULTS = ROOT / "benchmarks" / "results" / "swebench_pro_v2_results.json"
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
