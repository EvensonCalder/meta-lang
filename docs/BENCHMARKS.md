# Meta-lang (`mela` / `melao`) Steady-State Empirical Benchmarks

All **90 standardized multi-turn agent evaluations** (`12` large-repository `SWE-bench Pro V2` runs + `78` symmetric 3-arm Go/TypeScript runs), **5-repository static parity & fault-injection audits**, per-model throughput fits, and step-by-step execution traces are archived under [`benchmarks/results/`](../benchmarks/results/) (alongside earlier `encode/httpx` runs in `httpx_results.json` and `multimodel_httpx_results.json`). Reproduction scripts and pre-governed baseline patches live in [`benchmarks/`](../benchmarks/).

![Steady-State Aggregate Evaluation: Repo Scale vs. Human Review Guarantees](assets/polyglot_3arm.svg)

---

## 1. Unfiltered Overall Findings (Zero Cherry-Picking)

Every summary number below aggregates **100% of evaluated runs** without subset selection, comparing repositories where Meta-lang governance is already prepared beforehand (**With Meta-lang**: `melao` / `mela`) against an unassisted baseline (**Without Meta-lang**: `nomela`):

1. **Token Efficiency Depends on Repository Scale (Large Repos Save Tokens; Small Repos Do Not Guaranteedly Save Tokens)**:
   - **Large multi-module repositories (`SWE-bench Pro V2`, all `12` runs across `navidrome`, `flipt`, and 35k-file `ansible`)**: Cold-start localization dominates agent cost. Across all 12 runs combined, `mela` reduced **`Ideal Fresh` tokens by -9.6% (`1,026.2k -> 928.0k`)**, **`Ideal Cache` tokens by -28.6% (`33.95M -> 24.24M`)**, **LLM turns by -13.4% (`314 -> 272`)**, and **standardized time by -3.2% (`4,374.4s -> 4,232.8s`)**—driven by deep-reasoning runs (`Carbon`: `-13.8%` `Ideal Fresh`, `-35.3%` `Ideal Cache`, `-21.2%` turns), while fast skimming runs (`Hydrogen`) incurred a modest `+6.7%` `Ideal Fresh` (`+11.1%` $\widehat{T}_{\text{std}}$) sync cost.
   - **Compact `~40`-file libraries (`go-chi/chi` + `sindresorhus/ky`, all `78` runs = `26` triplets across 7 models)**: Unassisted `rg` already localizes targets in a few turns, so running `hash --write`, updating downstream `@ref` hashes, and passing `--strict` adds a net governance cost overall: **`+5.9%` `Ideal Fresh` (`+16.5%` $\widehat{T}_{\text{std}}$) on `melao`** and **`+9.6%` `Ideal Fresh` (`+19.1%` $\widehat{T}_{\text{std}}$) on `mela`**, while cutting blind `rg` searches across all 26 triplets by **`-27.1%` (`melao`)** and **`-38.8%` (`mela`)**.
2. **Human Reviewability & Deterministic Contract Safety Hold at Every Scale**:
   - **Diff-visible blast radius & caller sign-off**: Whenever an upstream `@scope` body changes, `mela` / `melao` updates its `@hash` and requires every affected downstream `@ref` hash to be reviewed and updated explicitly in the PR diff (**`137/137` = `100.0%` stale-`@ref` recall** across 5 repositories; **`100%` `--strict` compliance** across all `58/58` governed agent runs). Human reviewers immediately see *which* downstream contracts were impacted and *why* (`Intent`), instead of hunting callers manually across files.
   - **Zero silent cross-scope coupling in `<60ms`**: Across all `26` 3-arm triplets, Tree-sitter `mela` achieved **`26/26` (100%)** zero unreferenced cross-scope calls (`12.3–56.8ms`), and pure-Rust zero-AST `melao` achieved **`24/26` (92.3%)** zero unreferenced calls plus **`26/26` (100%)** held-out test pass (`11.9–26.0ms`).

<!-- overall-aggregate-table:begin -->
| Suite (100% Unfiltered Runs) | Arm | Pass | `--strict` / `0`-Unref | Ideal Fresh | Ideal Cache | LLM Turns | Reads / `rg` | Std Time ($\widehat{T}_{\text{std}}$) |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| **Large Repos: `SWE-bench Pro V2` (All 6 Pairs = 12 Runs)** | baseline | 6/6 | — | 1,026,198 | 33,945,488 | 314 | 215 / 66 | 4,374.4s |
| **Large Repos: `SWE-bench Pro V2` (All 6 Pairs = 12 Runs)** | **mela** | 6/6 | 6/6 · — | **928,042 (-9.6%)** | **24,236,776 (-28.6%)** | **272 (-13.4%)** | **204 (-5.1%)** / **54 (-18.2%)** | **4,232.8s (-3.2%)** |
| ↳ Deep Reasoning (`Gemini 4 Carbon`, All 3 Repos) | baseline | 3/3 | — | 812,212 | 29,726,056 | 217 | 164 / 52 | 3,822.2s |
| ↳ Deep Reasoning (`Gemini 4 Carbon`, All 3 Repos) | **mela** | 3/3 | 3/3 · — | **699,744 (-13.8%)** | **19,227,877 (-35.3%)** | **171 (-21.2%)** | **151 (-7.9%)** / **37 (-28.8%)** | **3,619.4s (-5.3%)** |
| ↳ Fast Production (`Gemini 4 Hydrogen`, All 3 Repos) | baseline | 3/3 | — | 213,986 | 4,219,432 | 97 | 51 / 14 | 552.3s |
| ↳ Fast Production (`Gemini 4 Hydrogen`, All 3 Repos) | **mela** | 3/3 | 3/3 · — | 228,298 (+6.7%) | 5,008,899 (+18.7%) | 101 (+4.1%) | 53 (+3.9%) / 17 (+21.4%) | 613.4s (+11.1%) |
| **Compact ~40-File Libs: `chi + ky` (All 26 Triplets = 78 Runs)** | baseline | 25/26 | — | 1,261,259 | 13,168,558 | 333 | 176 / 85 | 4,505.6s |
| **Compact ~40-File Libs: `chi + ky` (All 26 Triplets = 78 Runs)** | `melao` | 26/26 | 26/26 · 24/26 | 1,335,167 (+5.9%) | 15,534,688 (+18.0%) | 390 (+17.1%) | **167 (-5.1%)** / **62 (-27.1%)** | 5,249.7s (+16.5%) |
| **Compact ~40-File Libs: `chi + ky` (All 26 Triplets = 78 Runs)** | **mela** | 25/26 | 26/26 · 26/26 | 1,382,142 (+9.6%) | 15,235,193 (+15.7%) | 366 (+9.9%) | **162 (-8.0%)** / **52 (-38.8%)** | 5,367.9s (+19.1%) |
<!-- overall-aggregate-table:end -->

---

## 2. Deterministic Trace Standardization (`standardize_telemetry.py`)

Raw API `input_tokens` vs. `cache_read_tokens` and raw wall-clock duration suffer from two external provider confounders:
- **Load-balanced KV-cache replica misses**: When a load-balanced pool routes a turn to a cold replica (or starts with/without a warm system-prompt cache), identical trajectories report drastically different raw API `input_tokens` (e.g., on `GPT-6 Astra`, Turn 1 hit `13,184` cached system tokens on `chi:C2` vs. `0` on `chi:C1`; on `SWE-bench Pro V2` `flipt` `Carbon`, mid-run cache misses inflated raw API fresh input despite a `-22.0%` smaller true prompt trajectory).
- **Time-varying provider inference throughput**: Queueing and token/sec fluctuations across hours distort raw `duration_seconds`.

Because every run archives its exact per-turn native token log (`rollout.jsonl` `token_count.last_token_usage` on `codex exec`, and `transcript_full.jsonl` `PLANNER_RESPONSE` token records on `agy`) plus tool timestamps, [`benchmarks/standardize_telemetry.py`](../benchmarks/standardize_telemetry.py) computes provider-invariant metrics directly from the saved traces (while keeping raw API fields in JSON):

1. **Exact Deterministic Prefix-Cache Split** from native per-turn prompt token lengths $(L_1, \dots, L_N)$:
   $$S_{\text{in}} = \sum_{t=1}^{N} L_t, \qquad I_{\text{fresh}}^{\star} = L_1 + \sum_{t=2}^{N} \max(0,\, L_t - L_{t-1}), \qquad I_{\text{cache}}^{\star} = S_{\text{in}} - I_{\text{fresh}}^{\star}$$
   alongside **`Tool Read Tok`** (native tokens of file reads and shell outputs ingested into prompt history).
2. **Unified Per-Model Standardized Latency ($\widehat{T}_{\text{std}}$)**: Non-overlapping local tool intervals are merged into $T_{\text{tool}}$, and Huber-weighted coordinate descent across all `1,010` per-turn observations fits unified throughput constants $(\alpha_m, \beta_{\text{fresh},m}, \beta_{\text{cache},m}, \gamma_{\text{out},m})$ per model $m$:
   $$\widehat{T}_{\text{std}}(r) = T_{\text{tool}}(r) + \alpha_m N_r + \beta_{\text{fresh},m}\frac{I_{\text{fresh},r}^{\star}}{1000} + \beta_{\text{cache},m}\frac{I_{\text{cache},r}^{\star}}{1000} + \gamma_{\text{out},m}\frac{O_{\text{out},r}}{1000}$$

<!-- model-rates-table:begin -->
| Model Configuration | Harness | Runs (Turn Obs) | $\alpha_m$ (`s / turn`) | $\beta_{\text{fresh},m}$ (`s / 1k`) | $\beta_{\text{cache},m}$ (`s / 1k`) | $\gamma_{\text{out},m}$ (`s / 1k`) |
|---|---|---:|---:|---:|---:|---:|
| GPT-6 Luna (low) | `codex exec` | 12 (183) | 4.98s | 0.0196s | 0.00245s | 19.03s |
| GPT-6 Luna (high) | `codex exec` | 12 (211) | 3.73s | 0.1258s | 0.03145s | 14.12s |
| GPT-6.1 Sol | `codex exec` | 12 (90) | 4.30s | 0.1938s | 0.04844s | 19.46s |
| GPT-6 Astra | `codex exec` | 12 (79) | 5.97s | 0.3992s | 0.09980s | 7.28s |
| Gemini 4 Hydrogen | `agy` | 12 (170) | 1.52s | 0.1056s | 0.00504s | 2.41s |
| Gemini 4 Argon | `agy` | 12 (121) | 5.50s | 0.1333s | 0.03332s | 5.86s |
| Gemini 4 Carbon | `agy` | 6 (156) | 5.49s | 0.0350s | 0.00241s | 8.45s |
<!-- model-rates-table:end -->

---

## 3. Full Dataset Breakdown: Large vs. Compact Repositories

### 3.1 Large Multi-Module Repositories (`SWE-bench Pro V2`, All 12 Runs)

Repositories from [`scaleapi/SWE-bench_Pro-os`](https://github.com/scaleapi/SWE-bench_Pro-os) graded against official `fail_to_pass` + `pass_to_pass` test suites with selective pre-governed `.mela/` scopes and `.melaignore` boundaries:

<!-- swe-standardized-table:begin -->
| Model | Repository | Arm | Official Tests | Ideal Fresh | Ideal Cache | Out | LLM Turns | `read_file` / `rg` | 1st Edit | Std Time ($\widehat{T}_{\text{std}}$) |
|---|---|---|---|---:|---:|---:|---:|---:|---:|---:|
| Gemini 4 Carbon | `navidrome` (Go + React) | baseline | 1/1 | 188,752 | 5,690,461 | 57,734 | 49 | 34 / 12 | step 77 | 869.9s |
| Gemini 4 Carbon | `navidrome` (Go + React) | **mela** | 1/1 + `mela check` | **134,915 (-28.5%)** | **2,993,644 (-47.4%)** | **42,396 (-26.6%)** | **36 (-26.5%)** | **33 (-2.9%)** / **6 (-50.0%)** | **step 67 (-13.0%)** | **651.6s (-25.1%)** |
| Gemini 4 Carbon | `flipt` (Go + Protobuf) | baseline | 5/5 | 242,837 | 9,290,294 | 57,898 | 58 | 39 / 10 | step 91 | 951.3s |
| Gemini 4 Carbon | `flipt` (Go + Protobuf) | **mela** | 5/5 + `mela check` | **189,301 (-22.0%)** | **6,154,788 (-33.8%)** | **56,843 (-1.8%)** | **50 (-13.8%)** | **30 (-23.1%)** / 10 | **step 72 (-20.9%)** | **907.0s (-4.6%)** |
| Gemini 4 Carbon | `ansible` (Python, 35k files) | baseline | 20/20 | 380,623 | 14,745,301 | 129,675 | 110 | 91 / 30 | step 218 | 2,001.0s |
| Gemini 4 Carbon | `ansible` (Python, 35k files) | **mela** | 20/20 + `mela check` | **375,528 (-1.3%)** | **10,079,445 (-31.6%)** | 150,537 (+16.1%) | **85 (-22.7%)** | **88 (-3.3%)** / **21 (-30.0%)** | **step 116 (-46.8%)** | 2,060.7s (+3.0%) |
| Gemini 4 Hydrogen | `navidrome` (Go + React) | baseline | 1/1 | 55,168 | 665,414 | 17,224 | 20 | 11 / 3 | step 33 | 110.1s |
| Gemini 4 Hydrogen | `navidrome` (Go + React) | **mela** | 1/1 + `mela check` | 55,232 (+0.1%) | 863,801 (+29.8%) | **13,033 (-24.3%)** | 24 (+20.0%) | 13 (+18.2%) / **2 (-33.3%)** | step 39 (+18.2%) | 121.1s (+10.0%) |
| Gemini 4 Hydrogen | `flipt` (Go + Protobuf) | baseline | 5/5 | 63,031 | 1,094,712 | 18,002 | 29 | 18 / 4 | step 43 | 148.7s |
| Gemini 4 Hydrogen | `flipt` (Go + Protobuf) | **mela** | 5/5 + `mela check` | **62,797 (-0.4%)** | 1,636,916 (+49.5%) | 18,356 (+2.0%) | 39 (+34.5%) | **9 (-50.0%)** / 4 | **step 38 (-11.6%)** | 158.4s (+6.6%) |
| Gemini 4 Hydrogen | `ansible` (Python, 35k files) | baseline | 20/20 | 95,787 | 2,459,306 | 27,817 | 48 | 22 / 7 | step 57 | 293.5s |
| Gemini 4 Hydrogen | `ansible` (Python, 35k files) | **mela** | 20/20 + `mela check` | 110,269 (+15.1%) | 2,508,182 (+2.0%) | 33,119 (+19.1%) | **38 (-20.8%)** | 31 (+40.9%) / 11 (+57.1%) | step 63 (+10.5%) | 333.9s (+13.8%) |
<!-- swe-standardized-table:end -->

### 3.2 Compact Libraries: 78-Run Symmetric 3-Arm Matrix (`go-chi/chi` Go & `sindresorhus/ky` TypeScript)

All `78` symmetric 3-arm evaluations (`26` triplets: `nomela` vs. `melao` vs. `mela`) across `44`-file `go-chi/chi` (`C1`: `patNextSegment` tuple-to-struct contract refactor; `C2`: cross-module named routes & sub-router composition) and `39`-file `sindresorhus/ky` (`K1`: `TimeoutError` phase contract across 1,350-line `Ky.ts`; `K2`: `retry.attemptHeader` option normalization & forwarding):

#### Per-Model & All-Models 3-Arm Aggregates (`78` Runs = `26` Triplets)

<!-- polyglot-summary-table:begin -->
| Model (Tasks) | Arm | Pass | Strict / `0`-Unref | Ideal Fresh | Tool Read Tok | Ideal Cache | Out | Reads / `rg` | Std Time ($\widehat{T}_{\text{std}}$) |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| GPT-6 Luna (low) (`4`) | baseline | 4/4 | — | 160,641 | 62,182 | 2,427,425 | 15,348 | 19 / 19 | 683.6s |
| GPT-6 Luna (low) (`4`) | `melao` | 4/4 | 4/4 · 3/4 | 163,159 (+1.6%) | 64,092 (+3.1%) | **2,149,604 (-11.4%)** | **14,722 (-4.1%)** | 14 / 13 | **642.4s (-6.0%)** |
| GPT-6 Luna (low) (`4`) | **mela** | 3/4 | 4/4 · 4/4 | **156,207 (-2.8%)** | **60,068 (-3.4%)** | **1,852,605 (-23.7%)** | **11,572 (-24.6%)** | 12 / 10 | **558.8s (-18.2%)** |
| GPT-6 Luna (high) (`4`) | baseline | 3/4 | — | 152,415 | 53,367 | 1,460,577 | 14,681 | 16 / 15 | 474.3s |
| GPT-6 Luna (high) (`4`) | `melao` | 4/4 | 4/4 · 3/4 | 207,408 (+36.1%) | 95,112 (+78.2%) | 3,692,189 (+152.8%) | 29,423 (+100.4%) | 19 / 19 | 923.4s (+94.7%) |
| GPT-6 Luna (high) (`4`) | **mela** | 4/4 | 4/4 · 4/4 | 188,060 (+23.4%) | 77,804 (+45.8%) | 3,012,129 (+106.2%) | 25,933 (+76.6%) | 11 / 14 | 808.3s (+70.4%) |
| GPT-6.1 Sol (`4`) | baseline | 4/4 | — | 142,688 | 75,127 | 745,899 | 9,785 | 14 / 11 | 421.5s |
| GPT-6.1 Sol (`4`) | `melao` | 4/4 | 4/4 · 4/4 | 150,099 (+5.2%) | 77,794 (+3.5%) | 836,691 (+12.2%) | 13,604 (+39.0%) | 16 / 9 | 499.1s (+18.4%) |
| GPT-6.1 Sol (`4`) | **mela** | 4/4 | 4/4 · 4/4 | 150,093 (+5.2%) | 78,804 (+4.9%) | 929,155 (+24.6%) | 12,854 (+31.4%) | 12 / 6 | 502.5s (+19.2%) |
| GPT-6 Astra (`4`) | baseline | 4/4 | — | 131,937 | 67,591 | 567,375 | 7,646 | 12 / 11 | 354.9s |
| GPT-6 Astra (`4`) | `melao` | 4/4 | 4/4 · 4/4 | 135,844 (+3.0%) | 68,435 (+1.2%) | 717,720 (+26.5%) | 9,913 (+29.6%) | 14 / 6 | 419.9s (+18.3%) |
| GPT-6 Astra (`4`) | **mela** | 4/4 | 4/4 · 4/4 | 136,608 (+3.5%) | 69,957 (+3.5%) | 713,299 (+25.7%) | 9,116 (+19.2%) | 12 / 8 | 392.6s (+10.6%) |
| Gemini 4 Hydrogen (`4`) | baseline | 4/4 | — | 161,349 | 80,907 | 1,259,414 | 49,547 | 41 / 15 | 401.3s |
| Gemini 4 Hydrogen (`4`) | `melao` | 4/4 | 4/4 · 4/4 | 194,255 (+20.4%) | 107,317 (+32.6%) | 2,683,969 (+113.1%) | 55,235 (+11.5%) | 40 / 11 | 528.7s (+31.7%) |
| Gemini 4 Hydrogen (`4`) | **mela** | 4/4 | 4/4 · 4/4 | 187,887 (+16.4%) | 98,769 (+22.1%) | 1,767,578 (+40.3%) | 52,719 (+6.4%) | 40 / 6 | 467.5s (+16.5%) |
| Gemini 4 Argon (`4`) | baseline | 4/4 | — | 252,466 | 168,449 | 1,974,218 | 49,890 | 35 / 2 | 877.1s |
| Gemini 4 Argon (`4`) | `melao` | 4/4 | 4/4 · 4/4 | **248,047 (-1.8%)** | 168,523 | **1,871,570 (-5.2%)** | **43,072 (-13.7%)** | 27 / 0 | 928.7s (+5.9%) |
| Gemini 4 Argon (`4`) | **mela** | 4/4 | 4/4 · 4/4 | 283,971 (+12.5%) | 189,476 (+12.5%) | 2,120,320 (+7.4%) | 70,882 (+42.1%) | 30 / 0 | 1,125.7s (+28.3%) |
| Gemini 4 Carbon (`2`) | baseline | 2/2 | — | 259,763 | 186,981 | 4,733,650 | 85,719 | 39 / 12 | 1,293.0s |
| Gemini 4 Carbon (`2`) | `melao` | 2/2 | 2/2 · 2/2 | **236,355 (-9.0%)** | **165,540 (-11.5%)** | **3,582,945 (-24.3%)** | 91,770 (+7.1%) | 37 / 4 | 1,307.6s (+1.1%) |
| Gemini 4 Carbon (`2`) | **mela** | 2/2 | 2/2 · 2/2 | 279,316 (+7.5%) | 202,184 (+8.1%) | 4,840,107 (+2.2%) | 106,443 (+24.2%) | 45 / 8 | 1,512.5s (+17.0%) |
| **All 7 Models (`26`)** | baseline | 25/26 | — | 1,261,259 | 694,604 | 13,168,558 | 232,616 | 176 / 85 | 4,505.6s |
| **All 7 Models (`26`)** | `melao` | 26/26 | 26/26 · 24/26 | 1,335,167 (+5.9%) | 746,813 (+7.5%) | 15,534,688 (+18.0%) | 257,739 (+10.8%) | 167 / 62 | 5,249.7s (+16.5%) |
| **All 7 Models (`26`)** | **mela** | 25/26 | 26/26 · 26/26 | 1,382,142 (+9.6%) | 777,062 (+11.9%) | 15,235,193 (+15.7%) | 289,519 (+24.5%) | 162 / 52 | 5,367.9s (+19.1%) |
<!-- polyglot-summary-table:end -->

#### Complete Per-Task Standardized 3-Arm Results (`78` Runs)

<!-- polyglot-3arm-table:begin -->
| Model (Harness) | Task | Arm | Suite & Strict Gate | AST Unref | Ideal Fresh | Tool Read Tok | Ideal Cache | Out | Turns | Reads / `rg` / `mela` | Std Time ($\widehat{T}_{\text{std}}$) |
|---|---|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| GPT-6 Luna (low) (`codex`) | `chi:C1` | baseline | PASS | — | 28,001 | 6,493 | 177,239 | 1,445 | 8 | 3 / 3 / 0 | 77.8s |
| GPT-6 Luna (low) (`codex`) | `chi:C1` | `melao` | PASS + `melao --strict` | **1** | 29,440 (+5.1%) | 7,143 (+10.0%) | 292,359 (+65.0%) | 2,132 (+47.5%) | 12 (+50.0%) | 1 / 2 / 3 | 112.6s (+44.8%) |
| GPT-6 Luna (low) (`codex`) | `chi:C1` | **mela** | PASS + `mela --strict` | 0 | 31,907 (+13.9%) | 9,478 (+46.0%) | 358,816 (+102.4%) | 2,199 (+52.2%) | 14 (+75.0%) | 3 / 2 / 5 | 128.5s (+65.2%) |
| GPT-6 Luna (low) (`codex`) | `chi:C2` | baseline | PASS | — | 34,982 | 12,542 | 333,486 | 2,161 | 12 | 5 / 4 / 0 | 111.2s |
| GPT-6 Luna (low) (`codex`) | `chi:C2` | `melao` | PASS + `melao --strict` | 0 | 36,932 (+5.6%) | 13,794 (+10.0%) | 452,486 (+35.7%) | 2,995 (+38.6%) | 15 (+25.0%) | 4 / 3 / 4 | 138.8s (+24.8%) |
| GPT-6 Luna (low) (`codex`) | `chi:C2` | **mela** | **FAIL** + `mela --strict` | 0 | 35,408 (+1.2%) | **12,433 (-0.9%)** | 404,786 (+21.4%) | 2,653 (+22.8%) | 14 (+16.7%) | 3 / 4 / 2 | 128.8s (+15.8%) |
| GPT-6 Luna (low) (`codex`) | `ky:K1` | baseline | PASS | — | 55,346 | 26,042 | 989,867 | 8,192 | 24 | 8 / 7 / 0 | 282.6s |
| GPT-6 Luna (low) (`codex`) | `ky:K1` | `melao` | PASS + `melao --strict` | 0 | **50,619 (-8.5%)** | **21,556 (-17.2%)** | **848,117 (-14.3%)** | **6,863 (-16.2%)** | **22 (-8.3%)** | 5 / 5 / 2 | **246.3s (-12.8%)** |
| GPT-6 Luna (low) (`codex`) | `ky:K1` | **mela** | PASS + `mela --strict` | 0 | **47,096 (-14.9%)** | **21,434 (-17.7%)** | **541,711 (-45.3%)** | **3,525 (-57.0%)** | **16 (-33.3%)** | 3 / 3 / 3 | **151.8s (-46.3%)** |
| GPT-6 Luna (low) (`codex`) | `ky:K2` | baseline | PASS | — | 42,312 | 17,105 | 926,833 | 3,550 | 26 | 3 / 5 / 0 | 212.0s |
| GPT-6 Luna (low) (`codex`) | `ky:K2` | `melao` | PASS + `melao --strict` | 0 | 46,168 (+9.1%) | 21,599 (+26.3%) | **556,642 (-39.9%)** | **2,732 (-23.0%)** | **16 (-38.5%)** | 4 / 3 / 3 | **144.6s (-31.8%)** |
| GPT-6 Luna (low) (`codex`) | `ky:K2` | **mela** | PASS + `mela --strict` | 0 | **41,796 (-1.2%)** | **16,723 (-2.2%)** | **547,292 (-41.0%)** | **3,195 (-10.0%)** | **16 (-38.5%)** | 3 / 1 / 3 | **149.7s (-29.4%)** |
| GPT-6 Luna (high) (`codex`) | `chi:C1` | baseline | PASS | — | 29,398 | 6,282 | 178,291 | 2,076 | 8 | 3 / 3 / 0 | 74.6s |
| GPT-6 Luna (high) (`codex`) | `chi:C1` | `melao` | PASS + `melao --strict` | **1** | 37,670 (+28.1%) | 12,006 (+91.1%) | 458,328 (+157.1%) | 5,125 (+146.9%) | 16 (+100.0%) | 5 / 4 / 2 | 155.3s (+108.3%) |
| GPT-6 Luna (high) (`codex`) | `chi:C1` | **mela** | PASS + `mela --strict` | 0 | 32,960 (+12.1%) | 8,960 (+42.6%) | 328,182 (+84.1%) | 2,980 (+43.5%) | 13 (+62.5%) | 1 / 2 / 4 | 110.1s (+47.7%) |
| GPT-6 Luna (high) (`codex`) | `chi:C2` | baseline | **FAIL** | — | 35,727 | 11,437 | 339,731 | 3,260 | 12 | 3 / 4 / 0 | 113.7s |
| GPT-6 Luna (high) (`codex`) | `chi:C2` | `melao` | PASS + `melao --strict` | 0 | 51,294 (+43.6%) | 23,498 (+105.5%) | 839,950 (+147.2%) | 7,534 (+131.1%) | 22 (+83.3%) | 5 / 4 / 3 | 225.8s (+98.6%) |
| GPT-6 Luna (high) (`codex`) | `chi:C2` | **mela** | PASS + `mela --strict` | 0 | 47,582 (+33.2%) | 18,824 (+64.6%) | 1,065,321 (+213.6%) | 8,048 (+146.9%) | 28 (+133.3%) | 3 / 5 / 6 | 264.9s (+133.0%) |
| GPT-6 Luna (high) (`codex`) | `ky:K1` | baseline | PASS | — | 45,702 | 19,893 | 529,942 | 4,595 | 16 | 4 / 6 / 0 | 148.9s |
| GPT-6 Luna (high) (`codex`) | `ky:K1` | `melao` | PASS + `melao --strict` | 0 | 58,445 (+27.9%) | 28,724 (+44.4%) | 1,197,619 (+126.0%) | 8,739 (+90.2%) | 29 (+81.2%) | 5 / 7 / 4 | 279.1s (+87.4%) |
| GPT-6 Luna (high) (`codex`) | `ky:K1` | **mela** | PASS + `mela --strict` | 0 | 56,083 (+22.7%) | 25,554 (+28.5%) | 1,011,811 (+90.9%) | 9,246 (+101.2%) | 24 (+50.0%) | 4 / 4 / 3 | 262.7s (+76.4%) |
| GPT-6 Luna (high) (`codex`) | `ky:K2` | baseline | PASS | — | 41,588 | 15,755 | 412,613 | 4,750 | 13 | 6 / 2 / 0 | 137.2s |
| GPT-6 Luna (high) (`codex`) | `ky:K2` | `melao` | PASS + `melao --strict` | 0 | 59,999 (+44.3%) | 30,884 (+96.0%) | 1,196,292 (+189.9%) | 8,025 (+68.9%) | 26 (+100.0%) | 4 / 4 / 3 | 263.2s (+91.9%) |
| GPT-6 Luna (high) (`codex`) | `ky:K2` | **mela** | PASS + `mela --strict` | 0 | 51,435 (+23.7%) | 24,466 (+55.3%) | 606,815 (+47.1%) | 5,659 (+19.1%) | 16 (+23.1%) | 3 / 3 / 3 | 170.7s (+24.4%) |
| GPT-6.1 Sol (`codex`) | `chi:C1` | baseline | PASS | — | 27,100 | 11,742 | 76,147 | 1,198 | 5 | 3 / 3 / 0 | 58.8s |
| GPT-6.1 Sol (`codex`) | `chi:C1` | `melao` | PASS + `melao --strict` | 0 | 28,184 (+4.0%) | **10,946 (-6.8%)** | 152,437 (+100.2%) | 2,966 (+147.6%) | 8 (+60.0%) | 4 / 2 / 3 | 110.2s (+87.4%) |
| GPT-6.1 Sol (`codex`) | `chi:C1` | **mela** | PASS + `mela --strict` | 0 | **26,210 (-3.3%)** | **9,957 (-15.2%)** | 122,982 (+61.5%) | 1,944 (+62.3%) | 7 (+40.0%) | 3 / 1 / 3 | 85.0s (+44.6%) |
| GPT-6.1 Sol (`codex`) | `chi:C2` | baseline | PASS | — | 38,374 | 20,838 | 229,051 | 3,355 | 9 | 4 / 3 / 0 | 133.0s |
| GPT-6.1 Sol (`codex`) | `chi:C2` | `melao` | PASS + `melao --strict` | 0 | 38,680 (+0.8%) | **20,229 (-2.9%)** | 240,567 (+5.0%) | 3,937 (+17.3%) | 9 | 5 / 2 / 3 | 141.3s (+6.2%) |
| GPT-6.1 Sol (`codex`) | `chi:C2` | **mela** | PASS + `mela --strict` | 0 | 42,630 (+11.1%) | 23,461 (+12.6%) | 359,144 (+56.8%) | 4,965 (+48.0%) | 12 (+33.3%) | 3 / 3 / 6 | 182.8s (+37.5%) |
| GPT-6.1 Sol (`codex`) | `ky:K1` | baseline | PASS | — | 38,557 | 20,988 | 206,721 | 2,886 | 9 | 5 / 3 / 0 | 116.8s |
| GPT-6.1 Sol (`codex`) | `ky:K1` | `melao` | PASS + `melao --strict` | 0 | 40,115 (+4.0%) | 22,017 (+4.9%) | 227,443 (+10.0%) | 3,179 (+10.2%) | 9 | 3 / 3 / 3 | 121.6s (+4.2%) |
| GPT-6.1 Sol (`codex`) | `ky:K1` | **mela** | PASS + `mela --strict` | 0 | 42,391 (+9.9%) | 24,488 (+16.7%) | 210,130 (+1.6%) | **2,844 (-1.5%)** | **8 (-11.1%)** | 3 / 1 / 3 | **113.3s (-3.0%)** |
| GPT-6.1 Sol (`codex`) | `ky:K2` | baseline | PASS | — | 38,657 | 21,559 | 233,980 | 2,346 | 9 | 2 / 2 / 0 | 112.9s |
| GPT-6.1 Sol (`codex`) | `ky:K2` | `melao` | PASS + `melao --strict` | 0 | 43,120 (+11.5%) | 24,602 (+14.1%) | **216,244 (-7.6%)** | 3,522 (+50.1%) | **8 (-11.1%)** | 4 / 2 / 3 | 126.0s (+11.6%) |
| GPT-6.1 Sol (`codex`) | `ky:K2` | **mela** | PASS + `mela --strict` | 0 | 38,862 (+0.5%) | **20,898 (-3.1%)** | 236,899 (+1.2%) | 3,101 (+32.2%) | 9 | 3 / 1 / 3 | 121.4s (+7.5%) |
| GPT-6 Astra (`codex`) | `chi:C1` | baseline | PASS | — | 26,940 | 11,768 | 75,999 | 1,077 | 5 | 3 / 2 / 0 | 62.8s |
| GPT-6 Astra (`codex`) | `chi:C1` | `melao` | PASS + `melao --strict` | 0 | **25,628 (-4.9%)** | **9,603 (-18.4%)** | 145,026 (+90.8%) | 1,700 (+57.8%) | 8 (+60.0%) | 3 / 1 / 3 | 96.2s (+53.1%) |
| GPT-6 Astra (`codex`) | `chi:C1` | **mela** | PASS + `mela --strict` | 0 | **26,311 (-2.3%)** | **10,342 (-12.1%)** | 123,571 (+62.6%) | 1,621 (+50.5%) | 7 (+40.0%) | 3 / 2 / 3 | 81.4s (+29.5%) |
| GPT-6 Astra (`codex`) | `chi:C2` | baseline | PASS | — | 36,765 | 20,528 | 153,364 | 2,032 | 7 | 3 / 3 / 0 | 91.1s |
| GPT-6 Astra (`codex`) | `chi:C2` | `melao` | PASS + `melao --strict` | 0 | **35,490 (-3.5%)** | **17,849 (-13.1%)** | 193,404 (+26.1%) | 3,177 (+56.3%) | 8 (+14.3%) | 3 / 2 / 3 | 115.4s (+26.7%) |
| GPT-6 Astra (`codex`) | `chi:C2` | **mela** | PASS + `mela --strict` | 0 | 39,892 (+8.5%) | 24,051 (+17.2%) | 213,059 (+38.9%) | 2,539 (+25.0%) | 8 (+14.3%) | 3 / 2 / 3 | 109.5s (+20.2%) |
| GPT-6 Astra (`codex`) | `ky:K1` | baseline | PASS | — | 33,496 | 17,445 | 157,850 | 2,197 | 8 | 4 / 4 / 0 | 95.6s |
| GPT-6 Astra (`codex`) | `ky:K1` | `melao` | PASS + `melao --strict` | 0 | 38,466 (+14.8%) | 21,859 (+25.3%) | 220,582 (+39.7%) | 2,917 (+32.8%) | 9 (+12.5%) | 4 / 1 / 3 | 117.8s (+23.2%) |
| GPT-6 Astra (`codex`) | `ky:K1` | **mela** | PASS + `mela --strict` | 0 | 35,355 (+5.5%) | 17,740 (+1.7%) | 187,131 (+18.5%) | 2,554 (+16.2%) | 8 | 3 / 3 / 4 | 101.5s (+6.2%) |
| GPT-6 Astra (`codex`) | `ky:K2` | baseline | PASS | — | 34,736 | 17,850 | 180,162 | 2,340 | 8 | 2 / 2 / 0 | 105.3s |
| GPT-6 Astra (`codex`) | `ky:K2` | `melao` | PASS + `melao --strict` | 0 | 36,260 (+4.4%) | 19,124 (+7.1%) | **158,708 (-11.9%)** | **2,119 (-9.4%)** | **7 (-12.5%)** | 4 / 2 / 3 | **90.5s (-14.1%)** |
| GPT-6 Astra (`codex`) | `ky:K2` | **mela** | PASS + `mela --strict` | 0 | 35,050 (+0.9%) | **17,824 (-0.1%)** | 189,538 (+5.2%) | 2,402 (+2.6%) | 8 | 3 / 1 / 3 | **100.2s (-4.8%)** |
| Gemini 4 Hydrogen (`agy`) | `chi:C1` | baseline | PASS | — | 25,623 | 7,929 | 133,356 | 8,901 | 9 | 4 / 2 / 0 | 73.5s |
| Gemini 4 Hydrogen (`agy`) | `chi:C1` | `melao` | PASS + `melao --strict` | 0 | 28,604 (+11.6%) | 8,712 (+9.9%) | 203,174 (+52.4%) | 9,392 (+5.5%) | 11 (+22.2%) | 4 / 1 / 3 | 98.4s (+33.9%) |
| Gemini 4 Hydrogen (`agy`) | `chi:C1` | **mela** | PASS + `mela --strict` | 0 | 28,521 (+11.3%) | 8,539 (+7.7%) | 166,170 (+24.6%) | 9,660 (+8.5%) | 9 | 3 / 1 / 3 | 83.8s (+14.0%) |
| Gemini 4 Hydrogen (`agy`) | `chi:C2` | baseline | PASS | — | 44,500 | 21,870 | 321,882 | 14,471 | 12 | 15 / 4 / 0 | 119.5s |
| Gemini 4 Hydrogen (`agy`) | `chi:C2` | `melao` | PASS + `melao --strict` | 0 | 51,014 (+14.6%) | 28,535 (+30.5%) | 614,689 (+91.0%) | 16,960 (+17.2%) | 18 (+50.0%) | 13 / 4 / 3 | 158.7s (+32.9%) |
| Gemini 4 Hydrogen (`agy`) | `chi:C2` | **mela** | PASS + `mela --strict` | 0 | 47,227 (+6.1%) | 23,604 (+7.9%) | 416,368 (+29.4%) | **13,366 (-7.6%)** | 14 (+16.7%) | 12 / 1 / 5 | 126.6s (+6.0%) |
| Gemini 4 Hydrogen (`agy`) | `ky:K1` | baseline | PASS | — | 48,033 | 26,599 | 410,205 | 14,909 | 14 | 11 / 4 / 0 | 111.4s |
| Gemini 4 Hydrogen (`agy`) | `ky:K1` | `melao` | PASS + `melao --strict` | 0 | 58,177 (+21.1%) | 33,112 (+24.5%) | 1,244,115 (+203.3%) | 17,410 (+16.8%) | 31 (+121.4%) | 11 / 3 / 4 | 161.5s (+45.0%) |
| Gemini 4 Hydrogen (`agy`) | `ky:K1` | **mela** | PASS + `mela --strict` | 0 | 63,644 (+32.5%) | 36,034 (+35.5%) | 848,968 (+107.0%) | 18,938 (+27.0%) | 23 (+64.3%) | 14 / 4 / 5 | 170.6s (+53.2%) |
| Gemini 4 Hydrogen (`agy`) | `ky:K2` | baseline | PASS | — | 43,193 | 24,509 | 393,971 | 11,266 | 14 | 11 / 5 / 0 | 97.0s |
| Gemini 4 Hydrogen (`agy`) | `ky:K2` | `melao` | PASS + `melao --strict` | 0 | 56,460 (+30.7%) | 36,958 (+50.8%) | 621,991 (+57.9%) | 11,473 (+1.8%) | 16 (+14.3%) | 12 / 3 / 3 | 110.1s (+13.5%) |
| Gemini 4 Hydrogen (`agy`) | `ky:K2` | **mela** | PASS + `mela --strict` | 0 | 48,495 (+12.3%) | 30,592 (+24.8%) | **336,072 (-14.7%)** | **10,755 (-4.5%)** | **11 (-21.4%)** | 11 / 0 / 5 | **86.5s (-10.8%)** |
| Gemini 4 Argon (`agy`) | `chi:C1` | baseline | PASS | — | 29,067 | 14,927 | 198,007 | 4,521 | 10 | 2 / 1 / 0 | 108.0s |
| Gemini 4 Argon (`agy`) | `chi:C1` | `melao` | PASS + `melao --strict` | 0 | 32,608 (+12.2%) | 16,235 (+8.8%) | **190,910 (-3.6%)** | 6,216 (+37.5%) | **9 (-10.0%)** | 3 / 0 / 3 | 153.6s (+42.3%) |
| Gemini 4 Argon (`agy`) | `chi:C1` | **mela** | PASS + `mela --strict` | 0 | **25,593 (-12.0%)** | **9,343 (-37.4%)** | **159,381 (-19.5%)** | 6,144 (+35.9%) | **9 (-10.0%)** | 2 / 0 / 3 | 149.2s (+38.2%) |
| Gemini 4 Argon (`agy`) | `chi:C2` | baseline | PASS | — | 51,727 | 34,008 | 428,760 | 7,179 | 12 | 7 / 1 / 0 | 202.2s |
| Gemini 4 Argon (`agy`) | `chi:C2` | `melao` | PASS + `melao --strict` | 0 | 56,708 (+9.6%) | 35,320 (+3.9%) | **409,169 (-4.6%)** | 10,159 (+41.5%) | **10 (-16.7%)** | 6 / 0 / 3 | 242.7s (+20.0%) |
| Gemini 4 Argon (`agy`) | `chi:C2` | **mela** | PASS + `mela --strict` | 0 | 71,564 (+38.3%) | 43,310 (+27.4%) | 510,837 (+19.1%) | 21,159 (+194.7%) | **11 (-8.3%)** | 6 / 0 / 5 | 291.0s (+43.9%) |
| Gemini 4 Argon (`agy`) | `ky:K1` | baseline | PASS | — | 89,541 | 57,557 | 729,144 | 27,101 | 14 | 14 / 0 / 0 | 351.0s |
| Gemini 4 Argon (`agy`) | `ky:K1` | `melao` | PASS + `melao --strict` | 0 | **56,838 (-36.5%)** | **35,568 (-38.2%)** | **373,210 (-48.8%)** | **9,586 (-64.6%)** | **10 (-28.6%)** | 5 / 0 / 3 | **242.2s (-31.0%)** |
| Gemini 4 Argon (`agy`) | `ky:K1` | **mela** | PASS + `mela --strict` | 0 | **78,103 (-12.8%)** | **51,702 (-10.2%)** | **585,657 (-19.7%)** | **25,736 (-5.0%)** | **12 (-14.3%)** | 6 / 0 / 5 | 394.7s (+12.5%) |
| Gemini 4 Argon (`agy`) | `ky:K2` | baseline | PASS | — | 82,131 | 61,957 | 618,307 | 11,089 | 11 | 12 / 0 / 0 | 216.0s |
| Gemini 4 Argon (`agy`) | `ky:K2` | `melao` | PASS + `melao --strict` | 0 | 101,893 (+24.1%) | 81,400 (+31.4%) | 898,281 (+45.3%) | 17,111 (+54.3%) | 13 (+18.2%) | 13 / 0 / 2 | 290.2s (+34.4%) |
| Gemini 4 Argon (`agy`) | `ky:K2` | **mela** | PASS + `mela --strict` | 0 | 108,711 (+32.4%) | 85,121 (+37.4%) | 864,445 (+39.8%) | 17,843 (+60.9%) | 12 (+9.1%) | 16 / 0 / 2 | 290.8s (+34.6%) |
| Gemini 4 Carbon (`agy`) | `chi:C2` | baseline | PASS | — | 110,286 | 81,203 | 1,472,186 | 41,053 | 21 | 13 / 6 / 0 | 583.5s |
| Gemini 4 Carbon (`agy`) | `chi:C2` | `melao` | PASS + `melao --strict` | 0 | **101,400 (-8.1%)** | **67,660 (-16.7%)** | **1,175,551 (-20.1%)** | 43,273 (+5.4%) | **18 (-14.3%)** | 12 / 2 / 8 | 613.8s (+5.2%) |
| Gemini 4 Carbon (`agy`) | `chi:C2` | **mela** | PASS + `mela --strict` | 0 | **105,190 (-4.6%)** | **74,864 (-7.8%)** | 1,541,850 (+4.7%) | 41,341 (+0.7%) | 22 (+4.8%) | 12 / 2 / 6 | 603.4s (+3.4%) |
| Gemini 4 Carbon (`agy`) | `ky:K1` | baseline | PASS | — | 149,477 | 105,778 | 3,261,464 | 44,666 | 37 | 26 / 6 / 0 | 709.5s |
| Gemini 4 Carbon (`agy`) | `ky:K1` | `melao` | PASS + `melao --strict` | 0 | **134,955 (-9.7%)** | **97,880 (-7.5%)** | **2,407,394 (-26.2%)** | 48,497 (+8.6%) | **30 (-18.9%)** | 25 / 2 / 3 | **693.9s (-2.2%)** |
| Gemini 4 Carbon (`agy`) | `ky:K1` | **mela** | PASS + `mela --strict` | 0 | 174,126 (+16.5%) | 127,320 (+20.4%) | 3,298,257 (+1.1%) | 65,102 (+45.8%) | **35 (-5.4%)** | 33 / 6 / 4 | 909.1s (+28.1%) |
<!-- polyglot-3arm-table:end -->

---

## 4. `melao` vs. `mela` Static Parity & Human-Review Audit (5 Repositories)

Comparing `./target/release/mela` against pure-Rust `melao` (`--no-default-features --bin melao`, zero C grammars compiled in) via single-edge `@ref` deletion and upstream Scope mutation (`benchmarks/governance_audit.py`):

<!-- governance-parity-table:begin -->
| Repository (Language) | Scopes | Span Parity (`mela`=`melao`) | Hash Parity (`mela`=`melao`) | Stale `@ref` Recall | Direct Call `@ref` Recall* | `melao check` | `mela check` | `mela search` |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| `meta-lang (Rust, self-hosted)` | 22 | **22/22** (100%) | **22/22** (100%) | **43/43** (100%) | 27/43 (62.8%) | **12.6ms** | 56.8ms | 54.7ms |
| `examples/auth_service (Python)` | 7 | **7/7** (100%) | **7/7** (100%) | **3/3** (100%) | 3/3 (100.0%) | **11.9ms** | 15.4ms | 14.2ms |
| `sindresorhus/ky (TypeScript)` | 36 | **36/36** (100%) | **36/36** (100%) | **38/38** (100%) | 36/39 (92.3%) | **26.0ms** | 30.0ms | 34.2ms |
| `go-chi/chi (Go)` | 39 | **39/39** (100%) | **39/39** (100%) | **26/26** (100%) | 17/26 (65.4%) | **17.5ms** | 21.7ms | 31.1ms |
| `rust-audit (Rust adversarial fixture)` | 37 | **37/37** (100%) | **37/37** (100%) | **27/27** (100%) | 23/27 (85.2%) | **13.6ms** | 12.3ms | 14.5ms |
<!-- governance-parity-table:end -->

\* *Why Direct Call `@ref` Recall is `<100%` by design (`docs/SPEC.md` §7)*: Unflagged deleted `@ref` edges are non-call architectural dependencies—struct/enum type imports (`core.model`, `core.config`), TypeScript `instanceof` checks or bound callbacks (`this.#retry(this.#fetch)`), and Go interface/pool contracts (`chi.router`, `context`). Detecting those automatically would require compiler type-checking; instead, `mela` surfaces **85–100%** of direct cross-scope calls as non-blocking warnings in **12–57ms**, while **stale `@ref` hash propagation achieves 100.0% (`137/137`) recall** across all edges in both `mela` and `melao`.

**Practical `melao` vs. `mela` Guidance**:
- **`melao` (`12–26ms`, zero C toolchain)**: Identical `ScopeHash` and `100%` stale-`@ref` blast-radius verification for CI gates and human PR review across *any* language with comments (`+5.9%` `Ideal Fresh` on the 78-run small-repo matrix, `26/26` test pass, `24/26` zero unreferenced calls).
- **`mela` (`12–57ms`, single-pass Tree-sitter)**: Adds inner-symbol `mela search` indexing (`-38.8%` `rg` calls vs. `-27.1%` on `melao`) and flags newly introduced cross-scope calls (`26/26` zero unreferenced calls, catching the new `tree.find_pattern -> patNextSegment` edge missed in the two `Luna` `chi:C1` `melao` runs).

---

## 5. Step-Level Trace Analysis (`polyglot_trace_summaries.json`)

Reading the archived trajectories illustrates how contract annotations aid human review and where small-library overhead arises:

1. **Preserving Non-Obvious Invariants (`chi:C2` Sub-Router `404` Case)**:
   - In `go-chi/chi`, deriving an inline router view on a mounted sub-router requires freezing the parent middleware stack (`if !mx.inline && mx.handler == nil { mx.updateRouteHandler() }`).
   - In `poly-c2-luna-high-nomela` (**FAIL**), `Luna (high)` read raw `mux.go`, assumed `updateRouteHandler()` in `With()` only mattered when adding middleware, and omitted it in `Named()`—passing upstream unit tests while breaking mounted sub-routers with `404 page not found`. In both `poly-c2-luna-high-melao` and `poly-c2-luna-high-mela` (**PASS**), `mux.with` carried `@ref mux.update_route_handler : freeze parent stack before deriving an inline view`, and both runs preserved the invariant.
   - Conversely, in `poly-c2-luna-low-mela` (**FAIL**), low reasoning effort left the new `Named()` method unannotated (without `@scope`) and skipped that invariant—highlighting that during human PR review, checking `mela status --untracked` for newly added public methods complements `mela check --strict`.
2. **Why Small Libraries Add `+1.3` to `+2.2` Turns/Task on Average**:
   - On `40`-file repositories where fast models already finish unassisted edits in `5–8` turns, running `mela hash --write`, updating caller `@ref` lines, and verifying `mela check --strict` adds `2–3` short turns (`~15–30s` $\widehat{T}_{\text{std}}$) per task—the direct, bounded price of producing a human-auditable contract diff.
3. **Trace-Driven CLI Refinements (`v0.1.2`)**:
   - `mela hash --write` reports local scope issues (`EmptyScopeIntent`, `UnreferencedCall`, broken `@ref` targets) inline on the first pass, indexes top-level TS/Go `const`/`var`/`enum` declarations in `mela search`, enforces a settle-code-first workflow in `.mela/prompt.md`, and prunes hidden harness dot-directories in $O(1)$.
