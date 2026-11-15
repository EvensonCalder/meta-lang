# Meta-lang Reproducible Benchmark Suites

This directory contains the prompts, pinned upstream commits, held-out verifiers, telemetry extractors, and raw A/B evaluation artifacts comparing AI software engineering **without `mela`** vs **with `mela`**.

For full analysis, methodology, and tool-call trace optimization case studies, see [docs/BENCHMARKS.md](../docs/BENCHMARKS.md).

---

## Directory Layout

- [`httpx/verify_httpx.py`](httpx/verify_httpx.py) — Prompts and held-out `pytest` / rubric verifiers for `encode/httpx` (`b5addb64f0161ff6bfe94c124ef76f6a1fba5254`) across cold-start comprehension (`H1`), cross-module feature propagation (`H2`), breaking internal contract evolution (`H3`), and sync/async deduplication refactoring (`H4`).
- [`swebench_pro_v2/manifest.json`](swebench_pro_v2/manifest.json) — Pinned upstream repositories, base commits, and selective brownfield `mela` onboarding statistics for our `scaleapi/SWE-bench_Pro-os` (`v2/tasks/`) multi-language subset (`navidrome`, `flipt`, `ansible`).
- [`swebench_pro_v2/verify_swebench.py`](swebench_pro_v2/verify_swebench.py) — Standalone verifier that applies official `tests/test_patch.patch` onto a clean checkout overlaid with agent source edits, runs the official test harness, and verifies `mela check`.
- [`collect_telemetry.py`](collect_telemetry.py) — Extracts token breakdown (`input`, `output`, `thinking`, `cache_read`, `total`), wall-clock time, and step-level tool-call telemetry (`read_file` count, relative-path errors, `rg` calls, `mela` calls, first-edit step) from headless `agy --output-format json` and `codex exec --json` runs.
- [`render_tables.py`](render_tables.py) — Regenerates the per-run Markdown tables in `docs/BENCHMARKS.md` directly from `results/*.json`; `--check` (run by `make docs-check` and the pre-push hook) fails when the docs drift from the archived telemetry.
- [`plot_benchmarks.py`](plot_benchmarks.py) — Generates deterministic SVG charts (`docs/assets/swebench_carbon.svg`, `docs/assets/httpx_ab.svg`) directly from `results/*.json`.
- [`results/`](results/) — Archived telemetry and official verifier outputs across `Gemini 4 Hydrogen/Carbon`, `Claude Opus 5.5 / Sonnet 5.5` (`agy`), and `GPT-6.1 Sol / GPT-6 Astra` (`codex exec`).

---

## Quick Reproduction (`encode/httpx`)

```bash
# 1. Build mela release binary
cargo build --release
export PATH="$PWD/target/release:$PATH"

# 2. Clone encode/httpx at the pinned commit and install test dependencies
git clone https://github.com/encode/httpx.git /tmp/httpx-upstream
git -C /tmp/httpx-upstream checkout b5addb64f0161ff6bfe94c124ef76f6a1fba5254
python3 -m venv /tmp/httpx-venv
/tmp/httpx-venv/bin/pip install -e "/tmp/httpx-upstream[http2]" pytest trio trustme uvicorn "chardet<6"

# 3. Bootstrap selective mela index on core httpx/ source (ignoring tests/ and docs/)
git clone --shared /tmp/httpx-upstream /tmp/httpx-mela-base
mela --root /tmp/httpx-mela-base init --ignore "tests/**" --ignore "docs/**"
# (Run brownfield onboarding once via `mela --root /tmp/httpx-mela-base prompt --bootstrap`)

# 4. Print task prompts (without mela vs with mela)
python3 benchmarks/httpx/verify_httpx.py --print-prompt h3
python3 benchmarks/httpx/verify_httpx.py --print-prompt h3 --mela

# 5. Run headless agy and grade with held-out pytest suite + mela check --strict
cd /tmp/httpx-run-h3-mela
agy -p "$(python3 /path/to/benchmarks/httpx/verify_httpx.py --print-prompt h3 --mela)" \
  --model gemini-4-hydrogen-medium --output-format json \
  --dangerously-skip-permissions --disable-slash-commands > /tmp/h3-mela.json

python3 /path/to/benchmarks/httpx/verify_httpx.py \
  --task h3 --mela \
  --workspace /tmp/httpx-run-h3-mela \
  --upstream /tmp/httpx-upstream \
  --response-json /tmp/h3-mela.json
```
