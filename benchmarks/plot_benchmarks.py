#!/usr/bin/env python3
"""Generate publication-grade SVG benchmark charts from archived v0.1.0 JSON telemetry."""

from __future__ import annotations

import html
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
RESULTS_DIR = ROOT / "benchmarks" / "results"
ASSETS_DIR = ROOT / "docs" / "assets"

FONT = "-apple-system, BlinkMacSystemFont, 'Segoe UI', Inter, Roboto, Helvetica, Arial, sans-serif"
MONO = "'SFMono-Regular', Consolas, 'Liberation Mono', Menlo, monospace"

BG = "#ffffff"
BORDER = "#e2e8f0"
PANEL_BG = "#f8fafc"
TEXT_MAIN = "#0f172a"
TEXT_SUB = "#475569"
TEXT_MUTED = "#64748b"
BASE_COLOR = "#94a3b8"       # Unassisted baseline (no mela)
BASE_DARK = "#64748b"
MELA_COLOR = "#0d9488"       # With mela (v0.1.0)
BADGE_BG = "#ecfdf5"
BADGE_BORDER = "#a7f3d0"
BADGE_TEXT = "#065f46"


def esc(text: str) -> str:
    return html.escape(str(text), quote=True)


def load_by_run(filename: str) -> dict[str, dict]:
    data = json.loads((RESULTS_DIR / filename).read_text(encoding="utf-8"))
    return {row["run"]: row for row in data}


def pill_badge(x: float, y: float, text: str) -> str:
    w = max(50.0, len(text) * 7.0 + 14.0)
    return (
        f'<rect x="{x:.1f}" y="{y - 13:.1f}" width="{w:.1f}" height="18" rx="9" '
        f'fill="{BADGE_BG}" stroke="{BADGE_BORDER}" stroke-width="1"/>'
        f'<text x="{x + w / 2:.1f}" y="{y:.1f}" text-anchor="middle" '
        f'font-family="{MONO}" font-size="11" font-weight="700" fill="{BADGE_TEXT}">{esc(text)}</text>'
    )


def render_swebench_svg(swe: dict[str, dict]) -> str:
    w, h = 920, 420
    repos = [
        ("navidrome", "navidrome (Go + React)"),
        ("flipt", "flipt (Go + Protobuf)"),
        ("ansible", "ansible (Python, 35k files)"),
    ]

    out: list[str] = [
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{w}" height="{h}">',
        f'<rect x="0.5" y="0.5" width="{w - 1}" height="{h - 1}" rx="12" fill="{BG}" stroke="{BORDER}"/>',
        f'<text x="28" y="36" font-family="{FONT}" font-size="17" font-weight="700" fill="{TEXT_MAIN}">'
        f'SWE-bench Pro V2 — Baseline vs. Meta-lang (Carbon)</text>',
        f'<text x="28" y="56" font-family="{FONT}" font-size="12" fill="{TEXT_SUB}">'
        f'100% official test pass rate across all runs · Lower bars mean fewer tokens / faster localization</text>',
        f'<rect x="646" y="24" width="12" height="12" rx="3" fill="{BASE_COLOR}"/>',
        f'<text x="664" y="34" font-family="{FONT}" font-size="12" fill="{TEXT_SUB}">Baseline (no mela)</text>',
        f'<rect x="792" y="24" width="12" height="12" rx="3" fill="{MELA_COLOR}"/>',
        f'<text x="810" y="34" font-family="{FONT}" font-size="12" font-weight="600" fill="{TEXT_MAIN}">With mela</text>',
    ]

    # Left panel: Cached Context Tokens (Millions)
    lx, ly, lw, lh = 24, 76, 426, 318
    out.append(f'<rect x="{lx}" y="{ly}" width="{lw}" height="{lh}" rx="10" fill="{PANEL_BG}" stroke="{BORDER}"/>')
    out.append(
        f'<text x="{lx + 18}" y="{ly + 26}" font-family="{FONT}" font-size="13.5" font-weight="700" fill="{TEXT_MAIN}">'
        f'A. Cumulative Cached Context Tokens (Millions)</text>'
    )
    out.append(
        f'<text x="{lx + 18}" y="{ly + 43}" font-family="{FONT}" font-size="11" fill="{TEXT_MUTED}">'
        f'Total across 3 repos: 29.78M → 19.21M (-10.57M tokens / -35.5%)</text>'
    )

    bar_x0 = lx + 18
    max_bar_w = 265.0
    max_val = 16.0

    for idx, (key, label) in enumerate(repos):
        base_m = swe[f"swe-{key}-carb-nomela"]["cache_read_tokens"] / 1_000_000.0
        mela_m = swe[f"swe-{key}-carb-mela"]["cache_read_tokens"] / 1_000_000.0
        pct = (mela_m - base_m) / base_m * 100.0

        y_group = ly + 72 + idx * 82
        out.append(
            f'<text x="{bar_x0}" y="{y_group}" font-family="{FONT}" font-size="12" font-weight="600" fill="{TEXT_MAIN}">{esc(label)}</text>'
        )

        w_base = (base_m / max_val) * max_bar_w
        w_mela = (mela_m / max_val) * max_bar_w

        out.append(f'<rect x="{bar_x0}" y="{y_group + 8}" width="{w_base:.1f}" height="16" rx="4" fill="{BASE_COLOR}"/>')
        out.append(
            f'<text x="{bar_x0 + w_base + 7:.1f}" y="{y_group + 20}" font-family="{MONO}" font-size="11" fill="{BASE_DARK}">{base_m:.2f}M</text>'
        )

        out.append(f'<rect x="{bar_x0}" y="{y_group + 29}" width="{w_mela:.1f}" height="16" rx="4" fill="{MELA_COLOR}"/>')
        out.append(
            f'<text x="{bar_x0 + w_mela + 7:.1f}" y="{y_group + 41}" font-family="{MONO}" font-size="11" font-weight="700" fill="{TEXT_MAIN}">{mela_m:.2f}M</text>'
        )
        out.append(pill_badge(lx + lw - 76, y_group + 41, f"{pct:.1f}%"))

    # Right panel: Cold-Start Localization Step (First Code Edit)
    rx, ry, rw, rh = 470, 76, 426, 318
    out.append(f'<rect x="{rx}" y="{ry}" width="{rw}" height="{rh}" rx="10" fill="{PANEL_BG}" stroke="{BORDER}"/>')
    out.append(
        f'<text x="{rx + 18}" y="{ry + 26}" font-family="{FONT}" font-size="13.5" font-weight="700" fill="{TEXT_MAIN}">'
        f'B. Steps Before First Code Edit (Cold-Start Speed)</text>'
    )
    out.append(
        f'<text x="{rx + 18}" y="{ry + 43}" font-family="{FONT}" font-size="11" fill="{TEXT_MUTED}">'
        f'Agent trajectory steps spent localizing root cause before editing</text>'
    )

    rbar_x0 = rx + 18
    max_steps = 240.0

    for idx, (key, label) in enumerate(repos):
        b_row = swe[f"swe-{key}-carb-nomela"]
        m_row = swe[f"swe-{key}-carb-mela"]
        b_step = b_row["first_edit_step"]
        m_step = m_row["first_edit_step"]
        pct = (m_step - b_step) / b_step * 100.0
        time_pct = (m_row["duration_seconds"] - b_row["duration_seconds"]) / b_row["duration_seconds"] * 100.0

        y_group = ry + 72 + idx * 82
        out.append(
            f'<text x="{rbar_x0}" y="{y_group}" font-family="{FONT}" font-size="12" font-weight="600" fill="{TEXT_MAIN}">'
            f'{esc(label)} <tspan font-weight="400" fill="{TEXT_MUTED}">(wall time {time_pct:.1f}%)</tspan></text>'
        )

        w_base = (b_step / max_steps) * max_bar_w
        w_mela = (m_step / max_steps) * max_bar_w

        out.append(f'<rect x="{rbar_x0}" y="{y_group + 8}" width="{w_base:.1f}" height="16" rx="4" fill="{BASE_COLOR}"/>')
        out.append(
            f'<text x="{rbar_x0 + w_base + 7:.1f}" y="{y_group + 20}" font-family="{MONO}" font-size="11" fill="{BASE_DARK}">step {b_step}</text>'
        )

        out.append(f'<rect x="{rbar_x0}" y="{y_group + 29}" width="{w_mela:.1f}" height="16" rx="4" fill="{MELA_COLOR}"/>')
        out.append(
            f'<text x="{rbar_x0 + w_mela + 7:.1f}" y="{y_group + 41}" font-family="{MONO}" font-size="11" font-weight="700" fill="{TEXT_MAIN}">step {m_step}</text>'
        )
        out.append(pill_badge(rx + rw - 76, y_group + 41, f"{pct:.1f}%"))

    out.append("</svg>\n")
    return "\n".join(out)


def render_httpx_svg(httpx: dict[str, dict], swe: dict[str, dict]) -> str:
    w, h = 920, 420
    out: list[str] = [
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{w}" height="{h}">',
        f'<rect x="0.5" y="0.5" width="{w - 1}" height="{h - 1}" rx="12" fill="{BG}" stroke="{BORDER}"/>',
        f'<text x="28" y="36" font-family="{FONT}" font-size="17" font-weight="700" fill="{TEXT_MAIN}">'
        f'encode/httpx &amp; Cross-Repo Efficiency — Baseline vs. Meta-lang</text>',
        f'<text x="28" y="56" font-family="{FONT}" font-size="12" fill="{TEXT_SUB}">'
        f'Normalized against unassisted baseline (100%) · All runs passed 100% of held-out pytest &amp; Go test suites</text>',
        f'<rect x="646" y="24" width="12" height="12" rx="3" fill="{BASE_COLOR}"/>',
        f'<text x="664" y="34" font-family="{FONT}" font-size="12" fill="{TEXT_SUB}">Baseline (100%)</text>',
        f'<rect x="792" y="24" width="12" height="12" rx="3" fill="{MELA_COLOR}"/>',
        f'<text x="810" y="34" font-family="{FONT}" font-size="12" font-weight="600" fill="{TEXT_MAIN}">With mela</text>',
    ]

    # Left panel: Carbon token & runtime reductions on encode/httpx
    lx, ly, lw, lh = 24, 76, 440, 318
    out.append(f'<rect x="{lx}" y="{ly}" width="{lw}" height="{lh}" rx="10" fill="{PANEL_BG}" stroke="{BORDER}"/>')
    out.append(
        f'<text x="{lx + 18}" y="{ly + 26}" font-family="{FONT}" font-size="13.5" font-weight="700" fill="{TEXT_MAIN}">'
        f'A. encode/httpx Token &amp; Time Cost (Carbon)</text>'
    )
    out.append(
        f'<text x="{lx + 18}" y="{ly + 43}" font-family="{FONT}" font-size="11" fill="{TEXT_MUTED}">'
        f'Cold-start Q&amp;A (H1), contract change (H3), and refactoring (H4)</text>'
    )

    h1_car_b, h1_car_m = httpx["httpx-h1-carb-nomela"], httpx["httpx-h1-carb-mela"]
    h3_car_b, h3_car_m = httpx["httpx-h3-carb-nomela"], httpx["httpx-h3-carb-mela"]
    h4_car_b, h4_car_m = httpx["httpx-h4-carb-nomela"], httpx["httpx-h4-carb-mela"]

    left_metrics = [
        (
            "H1 Cold-Start Reasoning Tokens",
            h1_car_m["thinking_tokens"] / h1_car_b["thinking_tokens"],
            f'{h1_car_b["thinking_tokens"] // 1000}k → {h1_car_m["thinking_tokens"] // 1000}k',
        ),
        (
            "H3 Contract Change Fresh Input",
            h3_car_m["input_tokens"] / h3_car_b["input_tokens"],
            f'{h3_car_b["input_tokens"] // 1000}k → {h3_car_m["input_tokens"] // 1000}k',
        ),
        (
            "H3 Contract Change Wall Time",
            h3_car_m["duration_seconds"] / h3_car_b["duration_seconds"],
            f'{h3_car_b["duration_seconds"]:.0f}s → {h3_car_m["duration_seconds"]:.0f}s',
        ),
        (
            "H4 Refactoring Fresh Input",
            h4_car_m["input_tokens"] / h4_car_b["input_tokens"],
            f'{h4_car_b["input_tokens"] // 1000}k → {h4_car_m["input_tokens"] // 1000}k',
        ),
        (
            "H4 Refactoring Cache Read",
            h4_car_m["cache_read_tokens"] / h4_car_b["cache_read_tokens"],
            f'{h4_car_b["cache_read_tokens"] // 1000}k → {h4_car_m["cache_read_tokens"] // 1000}k',
        ),
    ]

    _draw_ratio_bars(out, lx, ly, lw, lh, left_metrics)

    # Right panel: Surgical I/O & Exploration Reductions (Hydrogen & Carbon)
    rx, ry, rw, rh = 480, 76, 416, 318
    out.append(f'<rect x="{rx}" y="{ry}" width="{rw}" height="{rh}" rx="10" fill="{PANEL_BG}" stroke="{BORDER}"/>')
    out.append(
        f'<text x="{rx + 18}" y="{ry + 26}" font-family="{FONT}" font-size="13.5" font-weight="700" fill="{TEXT_MAIN}">'
        f'B. Surgical File Reads &amp; Search Overhead</text>'
    )
    out.append(
        f'<text x="{rx + 18}" y="{ry + 43}" font-family="{FONT}" font-size="11" fill="{TEXT_MUTED}">'
        f'Targeted line-range reads via Scope spans vs. broad file scanning</text>'
    )

    h1_hyd_b, h1_hyd_m = httpx["httpx-h1-hyd-nomela"], httpx["httpx-h1-hyd-mela"]
    f_hyd_b, f_hyd_m = swe["swe-flipt-hyd-nomela"], swe["swe-flipt-hyd-mela"]
    f_car_b, f_car_m = swe["swe-flipt-carb-nomela"], swe["swe-flipt-carb-mela"]
    a_car_b, a_car_m = swe["swe-ansible-carb-nomela"], swe["swe-ansible-carb-mela"]

    right_metrics = [
        (
            "httpx H1 File Reads (Hydrogen)",
            h1_hyd_m["read_file_calls"] / h1_hyd_b["read_file_calls"],
            f'{h1_hyd_b["read_file_calls"]} → {h1_hyd_m["read_file_calls"]} reads',
        ),
        (
            "httpx H4 File Reads (Carbon)",
            h4_car_m["read_file_calls"] / h4_car_b["read_file_calls"],
            f'{h4_car_b["read_file_calls"]} → {h4_car_m["read_file_calls"]} reads',
        ),
        (
            "flipt File Reads (Hydrogen)",
            f_hyd_m["read_file_calls"] / f_hyd_b["read_file_calls"],
            f'{f_hyd_b["read_file_calls"]} → {f_hyd_m["read_file_calls"]} reads',
        ),
        (
            "flipt Wall-Clock Time (Hydrogen)",
            f_hyd_m["duration_seconds"] / f_hyd_b["duration_seconds"],
            f'{f_hyd_b["duration_seconds"]:.0f}s → {f_hyd_m["duration_seconds"]:.0f}s',
        ),
        (
            "ansible Grep Calls (Carbon)",
            a_car_m["rg_calls"] / a_car_b["rg_calls"],
            f'{a_car_b["rg_calls"]} → {a_car_m["rg_calls"]} rg',
        ),
    ]

    _draw_ratio_bars(out, rx, ry, rw, rh, right_metrics)

    out.append("</svg>\n")
    return "\n".join(out)


def _draw_ratio_bars(
    out: list[str],
    px: int,
    py: int,
    pw: int,
    ph: int,
    metrics: list[tuple[str, float, str]],
) -> None:
    track_x = px + 18
    full_w = pw - 216.0  # leaves clean room for detail label + badge
    base_line_x = track_x + full_w
    out.append(
        f'<line x1="{base_line_x:.1f}" y1="{py + 60}" x2="{base_line_x:.1f}" y2="{py + ph - 12}" '
        f'stroke="{BASE_DARK}" stroke-width="1.2" stroke-dasharray="4 3"/>'
    )
    out.append(
        f'<text x="{base_line_x:.1f}" y="{py + 56}" text-anchor="middle" font-family="{MONO}" font-size="9.5" fill="{BASE_DARK}">100%</text>'
    )

    for idx, (title, ratio, detail) in enumerate(metrics):
        yg = py + 76 + idx * 47
        pct_delta = (ratio - 1.0) * 100.0
        bw = ratio * full_w
        out.append(
            f'<text x="{track_x}" y="{yg}" font-family="{FONT}" font-size="11.5" font-weight="600" fill="{TEXT_MAIN}">{esc(title)}</text>'
        )
        out.append(f'<rect x="{track_x}" y="{yg + 6}" width="{full_w:.1f}" height="14" rx="4" fill="#e2e8f0"/>')
        out.append(f'<rect x="{track_x}" y="{yg + 6}" width="{bw:.1f}" height="14" rx="4" fill="{MELA_COLOR}"/>')
        out.append(
            f'<text x="{track_x + full_w + 9:.1f}" y="{yg + 17}" font-family="{MONO}" font-size="10.5" fill="{TEXT_SUB}">{esc(detail)}</text>'
        )
        out.append(pill_badge(px + pw - 74, yg + 17, f"{pct_delta:.1f}%"))


def main() -> None:
    ASSETS_DIR.mkdir(parents=True, exist_ok=True)
    swe = load_by_run("swebench_pro_v2_results.json")
    httpx = load_by_run("httpx_results.json")

    swe_path = ASSETS_DIR / "swebench_carbon.svg"
    httpx_path = ASSETS_DIR / "httpx_ab.svg"

    swe_path.write_text(render_swebench_svg(swe), encoding="utf-8")
    httpx_path.write_text(render_httpx_svg(httpx, swe), encoding="utf-8")
    print(f"Wrote {swe_path.relative_to(ROOT)} and {httpx_path.relative_to(ROOT)}")


if __name__ == "__main__":
    main()
