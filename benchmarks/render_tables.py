#!/usr/bin/env python3
"""Render the standardized Markdown tables in docs/BENCHMARKS.md from archived JSON telemetry (use --check to detect drift)."""

from __future__ import annotations

import argparse
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SWE_RESULTS = ROOT / "benchmarks" / "results" / "swebench_pro_v2_results.json"
POLY_RESULTS = ROOT / "benchmarks" / "results" / "polyglot_chi_ky_results.json"
MODEL_RATES = ROOT / "benchmarks" / "results" / "polyglot_model_latency_models.json"
GOV_RESULTS = ROOT / "benchmarks" / "results" / "governance_audit_results.json"
DOC = ROOT / "docs" / "BENCHMARKS.md"

SWE_REPOS = [
    ("navidrome", "`navidrome` (Go + React)"),
    ("flipt", "`flipt` (Go + Protobuf)"),
    ("ansible", "`ansible` (Python, 35k files)"),
]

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


def render_overall_aggregates() -> str:
    swe = json.loads(SWE_RESULTS.read_text())
    poly = json.loads(POLY_RESULTS.read_text())

    out = [
        "| Suite (100% Unfiltered Runs) | Arm | Pass | `--strict` / `0`-Unref | Ideal Fresh | Ideal Cache | LLM Turns | Reads / `rg` | Std Time ($\\widehat{T}_{\\text{std}}$) |",
        "|---|---|---:|---:|---:|---:|---:|---:|---:|",
    ]

    for label, flt in (
        ("**Large Repos: `SWE-bench Pro V2` (All 6 Pairs = 12 Runs)**", ""),
        ("↳ Deep Reasoning (`Gemini 4 Carbon`, All 3 Repos)", "-carb-"),
        ("↳ Fast Production (`Gemini 4 Hydrogen`, All 3 Repos)", "-hyd-"),
    ):
        b_rs = [r for r in swe if r["run"].endswith("-nomela") and (not flt or flt in r["run"])]
        m_rs = [r for r in swe if r["run"].endswith("-mela") and (not flt or flt in r["run"])]
        n = len(b_rs)
        b_f, m_f = sum(r["ideal_fresh_tokens"] for r in b_rs), sum(r["ideal_fresh_tokens"] for r in m_rs)
        b_c, m_c = sum(r["ideal_cache_tokens"] for r in b_rs), sum(r["ideal_cache_tokens"] for r in m_rs)
        b_t, m_t = sum(r["llm_turns"] for r in b_rs), sum(r["llm_turns"] for r in m_rs)
        b_rd, m_rd = sum(r["read_file_calls"] for r in b_rs), sum(r["read_file_calls"] for r in m_rs)
        b_rg, m_rg = sum(r["rg_calls"] for r in b_rs), sum(r["rg_calls"] for r in m_rs)
        b_s, m_s = sum(r["std_duration_seconds"] for r in b_rs), sum(r["std_duration_seconds"] for r in m_rs)
        b_p = sum(1 for r in b_rs if (r.get("grade") or {}).get("passed"))
        m_p = sum(1 for r in m_rs if (r.get("grade") or {}).get("passed"))
        m_st = sum(1 for r in m_rs if (r.get("grade") or {}).get("mela_check_ok"))

        out.append(
            f"| {label} | baseline | {b_p}/{n} | — | {b_f:,} | {b_c:,} | {b_t} | {b_rd} / {b_rg} | {b_s:,.1f}s |"
        )
        out.append(
            "| "
            + " | ".join(
                [
                    label,
                    "**mela**",
                    f"{m_p}/{n}",
                    f"{m_st}/{n} · —",
                    fmt_delta(m_f, b_f, f"{m_f:,}"),
                    fmt_delta(m_c, b_c, f"{m_c:,}"),
                    fmt_delta(m_t, b_t, str(m_t)),
                    f"{fmt_delta(m_rd, b_rd, str(m_rd))} / {fmt_delta(m_rg, b_rg, str(m_rg))}",
                    fmt_delta(m_s, b_s, f"{m_s:,.1f}s"),
                ]
            )
            + " |"
        )

    p_base = [r for r in poly if r["condition"] == "nomela"]
    nb = len(p_base)
    pb_tot = {
        "fresh": sum(r["ideal_fresh_tokens"] for r in p_base),
        "cache": sum(r["ideal_cache_tokens"] for r in p_base),
        "turns": sum(r["llm_turns"] for r in p_base),
        "reads": sum(r["read_file_calls"] for r in p_base),
        "rg": sum(r["rg_calls"] for r in p_base),
        "std_t": sum(r["std_duration_seconds"] for r in p_base),
    }
    for cond in ("nomela", "melao", "mela"):
        rs = [r for r in poly if r["condition"] == cond]
        p_cnt = sum(1 for r in rs if r["passed"])
        s_cnt = sum(1 for r in rs if r.get("mela_strict_ok"))
        u_cnt = sum(1 for r in rs if r.get("ast_unreferenced_calls") == 0)
        f_tot = sum(r["ideal_fresh_tokens"] for r in rs)
        c_tot = sum(r["ideal_cache_tokens"] for r in rs)
        t_tot = sum(r["llm_turns"] for r in rs)
        rd_tot = sum(r["read_file_calls"] for r in rs)
        rg_tot = sum(r["rg_calls"] for r in rs)
        s_tot = sum(r["std_duration_seconds"] for r in rs)

        arm = "baseline" if cond == "nomela" else (f"**{cond}**" if cond == "mela" else "`melao`")
        ref = pb_tot if cond != "nomela" else None
        d = (lambda k: ref[k]) if ref else (lambda k: None)
        gov = "—" if cond == "nomela" else f"{s_cnt}/{nb} · {u_cnt}/{nb}"
        out.append(
            "| "
            + " | ".join(
                [
                    "**Compact ~40-File Libs: `chi + ky` (All 26 Triplets = 78 Runs)**",
                    arm,
                    f"{p_cnt}/{nb}",
                    gov,
                    fmt_delta(f_tot, d("fresh"), f"{f_tot:,}"),
                    fmt_delta(c_tot, d("cache"), f"{c_tot:,}"),
                    fmt_delta(t_tot, d("turns"), str(t_tot)),
                    f"{fmt_delta(rd_tot, d('reads'), str(rd_tot))} / {fmt_delta(rg_tot, d('rg'), str(rg_tot))}",
                    fmt_delta(s_tot, d("std_t"), f"{s_tot:,.1f}s"),
                ]
            )
            + " |"
        )
    return "\n".join(out)


def render_model_rates() -> str:
    rates = json.loads(MODEL_RATES.read_text())
    out = [
        "| Model Configuration | Harness | Runs (Turn Obs) | $\\alpha_m$ (`s / turn`) | $\\beta_{\\text{fresh},m}$ (`s / 1k`) | $\\beta_{\\text{cache},m}$ (`s / 1k`) | $\\gamma_{\\text{out},m}$ (`s / 1k`) |",
        "|---|---|---:|---:|---:|---:|---:|",
    ]
    for m in POLY_MODEL_ORDER:
        r = rates[m]
        harness = "`codex exec`" if m.startswith("GPT-") else "`agy`"
        out.append(
            "| "
            + " | ".join(
                [
                    m,
                    harness,
                    f"{r['sample_count']} ({r['turn_sample_count']})",
                    f"{r['alpha_turn']:.2f}s",
                    f"{r['beta_fresh_1k']:.4f}s",
                    f"{r['beta_cache_1k']:.5f}s",
                    f"{r['gamma_out_1k']:.2f}s",
                ]
            )
            + " |"
        )
    return "\n".join(out)


def render_swe_standardized() -> str:
    rows = {r["run"]: r for r in json.loads(SWE_RESULTS.read_text())}
    out = [
        "| Model | Repository | Arm | Official Tests | Ideal Fresh | Ideal Cache | Out | LLM Turns | `read_file` / `rg` | 1st Edit | Std Time ($\\widehat{T}_{\\text{std}}$) |",
        "|---|---|---|---|---:|---:|---:|---:|---:|---:|---:|",
    ]
    for model_key, model_label in (("carb", "Gemini 4 Carbon"), ("hyd", "Gemini 4 Hydrogen")):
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
                            model_label,
                            label,
                            "**mela**" if arm == "mela" else "baseline",
                            tests if g.get("passed") else f"FAIL ({tests})",
                            fmt_delta(r["ideal_fresh_tokens"], d("ideal_fresh_tokens"), f"{r['ideal_fresh_tokens']:,}"),
                            fmt_delta(r["ideal_cache_tokens"], d("ideal_cache_tokens"), f"{r['ideal_cache_tokens']:,}"),
                            fmt_delta(r["output_tokens"], d("output_tokens"), f"{r['output_tokens']:,}"),
                            fmt_delta(r["llm_turns"], d("llm_turns"), str(r["llm_turns"])),
                            fmt_delta(r["read_file_calls"], d("read_file_calls"), str(r["read_file_calls"]))
                            + " / "
                            + fmt_delta(r["rg_calls"], d("rg_calls"), str(r["rg_calls"])),
                            fmt_delta(r["first_edit_step"], d("first_edit_step"), f"step {r['first_edit_step']}"),
                            fmt_delta(r["std_duration_seconds"], d("std_duration_seconds"), f"{r['std_duration_seconds']:,.1f}s"),
                        ]
                    )
                    + " |"
                )
    return "\n".join(out)


def render_polyglot_summary() -> str:
    rows = json.loads(POLY_RESULTS.read_text())
    by_key = {(r["model_label"], r["task"], r["condition"]): r for r in rows}
    out = [
        "| Model (Tasks) | Arm | Pass | Strict / `0`-Unref | Ideal Fresh | Tool Read Tok | Ideal Cache | Out | Reads / `rg` | Std Time ($\\widehat{T}_{\\text{std}}$) |",
        "|---|---|---:|---:|---:|---:|---:|---:|---:|---:|",
    ]

    groups: list[tuple[str, list[tuple[str, str]]]] = []
    all_pairs: list[tuple[str, str]] = []
    for m in POLY_MODEL_ORDER:
        pairs = [(m, t) for t in ("c1", "c2", "k1", "k2") if (m, t, "nomela") in by_key]
        groups.append((f"{m} (`{len(pairs)}`)", pairs))
        all_pairs.extend(pairs)
    groups.append((f"**All 7 Models (`{len(all_pairs)}`)**", all_pairs))

    for group_label, pairs in groups:
        base_rs = [by_key[(m, t, "nomela")] for m, t in pairs]
        b_tot = {
            "fresh": sum(r["ideal_fresh_tokens"] for r in base_rs),
            "tool_tok": sum(r["tool_output_tokens"] for r in base_rs),
            "cache": sum(r["ideal_cache_tokens"] for r in base_rs),
            "out": sum(r["output_tokens"] for r in base_rs),
            "std_t": sum(r["std_duration_seconds"] for r in base_rs),
        }
        for cond in ("nomela", "melao", "mela"):
            rs = [by_key[(m, t, cond)] for m, t in pairs]
            n = len(rs)
            p_cnt = sum(1 for r in rs if r["passed"])
            s_cnt = sum(1 for r in rs if r.get("mela_strict_ok"))
            u_cnt = sum(1 for r in rs if r.get("ast_unreferenced_calls") == 0)
            fresh = sum(r["ideal_fresh_tokens"] for r in rs)
            tool_tok = sum(r["tool_output_tokens"] for r in rs)
            cache = sum(r["ideal_cache_tokens"] for r in rs)
            out_tok = sum(r["output_tokens"] for r in rs)
            reads = sum(r["read_file_calls"] for r in rs)
            rgs = sum(r["rg_calls"] for r in rs)
            std_t = sum(r["std_duration_seconds"] for r in rs)

            arm = "baseline" if cond == "nomela" else (f"**{cond}**" if cond == "mela" else "`melao`")
            ref = b_tot if cond != "nomela" else None
            d = (lambda k: ref[k]) if ref else (lambda k: None)
            gov_col = "—" if cond == "nomela" else f"{s_cnt}/{n} · {u_cnt}/{n}"
            out.append(
                "| "
                + " | ".join(
                    [
                        group_label,
                        arm,
                        f"{p_cnt}/{n}",
                        gov_col,
                        fmt_delta(fresh, d("fresh"), f"{fresh:,}"),
                        fmt_delta(tool_tok, d("tool_tok"), f"{tool_tok:,}"),
                        fmt_delta(cache, d("cache"), f"{cache:,}"),
                        fmt_delta(out_tok, d("out"), f"{out_tok:,}"),
                        f"{reads} / {rgs}",
                        fmt_delta(std_t, d("std_t"), f"{std_t:,.1f}s"),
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
        "| Model (Harness) | Task | Arm | Suite & Strict Gate | AST Unref | Ideal Fresh | Tool Read Tok | Ideal Cache | Out | Turns | Reads / `rg` / `mela` | Std Time ($\\widehat{T}_{\\text{std}}$) |",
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
        gate = "PASS" if r.get("passed") else "**FAIL**"
        if cond in ("mela", "melao") and r.get("mela_strict_ok"):
            gate += f" + `{cond} --strict`"
        unref = "—" if cond == "nomela" else str(r.get("ast_unreferenced_calls", 0))
        if unref not in ("—", "0"):
            unref = f"**{unref}**"
        std_dur = r.get("std_duration_seconds")
        out.append(
            "| "
            + " | ".join(
                [
                    model_col,
                    task_label,
                    arm,
                    gate,
                    unref,
                    fmt_delta(r["ideal_fresh_tokens"], g("ideal_fresh_tokens"), f"{r['ideal_fresh_tokens']:,}"),
                    fmt_delta(r["tool_output_tokens"], g("tool_output_tokens"), f"{r['tool_output_tokens']:,}"),
                    fmt_delta(r["ideal_cache_tokens"], g("ideal_cache_tokens"), f"{r['ideal_cache_tokens']:,}"),
                    fmt_delta(r["output_tokens"], g("output_tokens"), f"{r['output_tokens']:,}"),
                    fmt_delta(r["llm_turns"], g("llm_turns"), str(r["llm_turns"])),
                    f"{r['read_file_calls']} / {r['rg_calls']} / {r['mela_calls']}",
                    "—" if not std_dur else fmt_delta(std_dur, g("std_duration_seconds"), f"{std_dur:.1f}s"),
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
        ("overall-aggregate-table", render_overall_aggregates()),
        ("model-rates-table", render_model_rates()),
        ("swe-standardized-table", render_swe_standardized()),
        ("polyglot-summary-table", render_polyglot_summary()),
        ("polyglot-3arm-table", render_polyglot_3arm()),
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
