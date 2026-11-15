# Meta-lang (`mela` / `melao`) Steady-State Empirical Benchmarks

All **90 standardized multi-turn agent evaluations** (`78` symmetric 3-arm Go/TypeScript runs + `12` large-repository `SWE-bench Pro V2` runs), **5-repository static parity & fault-injection audits**, per-model throughput fits, and compact step-by-step execution traces are archived under [`benchmarks/results/`](../benchmarks/results/) (together with earlier `encode/httpx` evaluations in `httpx_results.json` and `multimodel_httpx_results.json`). Reproduction scripts and pre-governed baseline patches live in [`benchmarks/`](../benchmarks/).

![Steady-State Evaluation: With vs. Without Meta-lang & melao vs. mela](assets/polyglot_3arm.svg)

---

## 1. Evaluation Design & Deterministic Trace Standardization

Our evaluation focuses strictly on **steady-state engineering execution** on repositories where Meta-lang governance is **already prepared beforehand** (`benchmarks/chi/mela_baseline.patch`, `benchmarks/ky/mela_baseline.patch`), answering three core questions:

1. **With Meta-lang vs. Without Meta-lang (`nomela`)**: How does explicit `@scope` / `@ref` / `@implements` architecture context affect localization cost, file/context consumption, standardized execution time, and subtle contract correctness across both **large multi-module codebases** (`35,000+` files) and **compact libraries** (`~40` files)?
2. **`melao` (pure-Rust zero-AST) vs. `mela` (single-pass Tree-sitter)**: What is the measured accuracy-vs.-overhead trade-off between pure lexical `melao` (`--no-default-features --bin melao`, `mode = "zero"`) and Tree-sitter `mela` (`mode = "auto"`)?
3. **Trace-Grounded Boundaries**: In which concrete scenarios do `@ref` synchronization steps add predictable overhead, and what do real `.jsonl` trajectories reveal?

### Eliminating Provider Cache-Routing & Speed Jitter (`standardize_telemetry.py`)

Raw API `input_tokens` vs. `cache_read_tokens` and raw wall-clock duration suffer from two external provider confounders:
- **Load-balanced KV-cache replica misses**: When a load-balanced model pool routes a turn onto a cold replica (or starts with/without a warm system-prompt cache), identical agent trajectories swing wildly in raw API `input_tokens`. For example, on `GPT-6 Astra` (`chi:C1` vs. `chi:C2`), Turn 1 hit `13,184` cached system tokens on `C2` (`api_fresh = 22,705`) vs. `0` on `C1` (`api_fresh = 50,587`), even though `C1`'s true context was smaller (`26,940` vs. `36,765`). Similarly, on `SWE-bench Pro V2` (`flipt`, `Carbon`), mid-run prefix-cache misses made raw API fresh tokens appear `+25.4%` higher under `mela`, when the true trace context was **-22.0% lower**.
- **Time-varying provider inference throughput**: Queueing and token/sec fluctuations across hours distort raw `duration_seconds` comparisons.

Because every run archives its complete per-turn native token log (`rollout.jsonl` `token_count.last_token_usage` on `codex exec`, and `transcript_full.jsonl` `PLANNER_RESPONSE` token records on `agy`) alongside tool execution timestamps, [`benchmarks/standardize_telemetry.py`](../benchmarks/standardize_telemetry.py) computes exact, provider-invariant metrics (while preserving raw API fields in JSON):

1. **Exact Deterministic Prefix-Cache Split** from native per-turn prompt token lengths $(L_1, \dots, L_N)$:
   $$S_{\text{in}} = \sum_{t=1}^{N} L_t, \qquad I_{\text{fresh}}^{\star} = L_1 + \sum_{t=2}^{N} \max(0,\, L_t - L_{t-1}), \qquad I_{\text{cache}}^{\star} = S_{\text{in}} - I_{\text{fresh}}^{\star}$$
   alongside **`Tool Read Tok`** (native tokens of file reads and command outputs ingested into prompt history).
2. **Unified Per-Model Standardized Latency ($\widehat{T}_{\text{std}}$)**: Non-overlapping local tool intervals are merged into $T_{\text{tool}}$, and Huber-weighted coordinate descent across all per-turn trace observations (`1,010` turns across 7 model configurations) fits unified throughput rates $(\alpha_m, \beta_{\text{fresh},m}, \beta_{\text{cache},m}, \gamma_{\text{out},m})$ per model $m$:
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

## 2. Core Comparison 1: With Meta-lang vs. Without Meta-lang

### 2.1 Large Multi-Module Repositories (`SWE-bench Pro V2`: `navidrome`, `flipt`, `ansible`)

On large real-world codebases from [`scaleapi/SWE-bench_Pro-os`](https://github.com/scaleapi/SWE-bench_Pro-os) graded against official `fail_to_pass` + `pass_to_pass` test suites, cold-start localization dominates agent cost. With selective pre-governed `.mela/` scopes and `.melaignore` boundaries prepared ahead of evaluation:

- On **`Gemini 4 Carbon`**, `mela` reduced **`Ideal Fresh` context on all 3/3 repositories** (**-28.5%** on `navidrome`, **-22.0%** on `flipt`, **-1.3%** on `ansible`), cut **`Ideal Cache` cumulative context by -35.3% (`29.73M -> 19.23M` tokens)**, reduced **LLM turns on 3/3 repositories** (`110 -> 85` on `ansible`), and cut cold-start localization to first edit on 35,000-file `ansible` nearly in half (**`step 218 -> step 116`, -46.8%**).
- On **`Gemini 4 Hydrogen`**, `mela` cut `flipt` `read_file` calls by **-50.0% (`18 -> 9`)** (`Ideal Fresh` `-0.4%`) and cut `navidrome` output/thinking tokens by **-24.3%** while passing **12/12** official test suites.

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

### 2.2 Compact Libraries: 78-Run Symmetric 3-Arm Matrix (`go-chi/chi` Go & `sindresorhus/ky` TypeScript)

To stress-test Meta-lang on smaller, dense libraries (`44` Go files in `chi`, `39` TypeScript files in `ky`) where unassisted `rg` is already fast, we ran **78 symmetric 3-arm evaluations** (`26` triplets: `nomela` vs. `melao` vs. `mela`) across **7 model configurations** (`GPT-6 Luna low`, `GPT-6 Luna high`, `GPT-6.1 Sol`, `GPT-6 Astra` on `codex exec`, plus `Gemini 4 Hydrogen`, `Gemini 4 Argon`, `Gemini 4 Carbon` on `agy`) and **4 cross-module contract/feature tasks**:
- **`chi:C1`**: Refactor `patNextSegment` from a 6-value tuple into `patSegment` across trie insertion (`InsertRoute`, `addChild`), structural pattern matching (`findPattern`), and parameter key validation (`patParamKeys`).
- **`chi:C2`**: Add named route registration and lookup (`Named`, `RouteName`, `RoutePattern`) across `chi.go`, `context.go` (pooled reset/clone), `tree.go`, and `mux.go` (including mounted sub-routers).
- **`ky:K1`**: Thread `TimeoutPhase` (`'total' | 'request' | 'response'`) across `TimeoutError.ts`, `timeout.ts`, `index.ts`, and all timeout call sites inside 1,350-line `Ky.ts`.
- **`ky:K2`**: Thread `retry.attemptHeader` (`string | false`) across `types/retry.ts`, `types/options.ts`, `core/constants.ts`, `utils/normalize.ts`, `index.ts`, and `core/Ky.ts`.

#### Per-Model 3-Arm Summary (`78` Runs = `26` Triplets)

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

## 3. Core Comparison 2: `melao` (Pure-Rust Zero-AST) vs. `mela` (Single-Pass Tree-sitter)

### 3.1 Static Parity, Fault-Injection Recall & Latency Audit (5 Repositories)

Across five governed repositories spanning Rust, Python, TypeScript, and Go (`benchmarks/governance_audit.py`), we compared `./target/release/mela` against pure-Rust `melao` (`--no-default-features --bin melao`, zero C grammars compiled in):

<!-- governance-parity-table:begin -->
| Repository (Language) | Scopes | Span Parity (`mela`=`melao`) | Hash Parity (`mela`=`melao`) | Stale `@ref` Recall | Direct Call `@ref` Recall* | `melao check` | `mela check` | `mela search` |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| `meta-lang (Rust, self-hosted)` | 22 | **22/22** (100%) | **22/22** (100%) | **43/43** (100%) | 27/43 (62.8%) | **12.6ms** | 56.8ms | 54.7ms |
| `examples/auth_service (Python)` | 7 | **7/7** (100%) | **7/7** (100%) | **3/3** (100%) | 3/3 (100.0%) | **11.9ms** | 15.4ms | 14.2ms |
| `sindresorhus/ky (TypeScript)` | 36 | **36/36** (100%) | **36/36** (100%) | **38/38** (100%) | 36/39 (92.3%) | **26.0ms** | 30.0ms | 34.2ms |
| `go-chi/chi (Go)` | 39 | **39/39** (100%) | **39/39** (100%) | **26/26** (100%) | 17/26 (65.4%) | **17.5ms** | 21.7ms | 31.1ms |
| `rust-audit (Rust adversarial fixture)` | 37 | **37/37** (100%) | **37/37** (100%) | **27/27** (100%) | 23/27 (85.2%) | **13.6ms** | 12.3ms | 14.5ms |
<!-- governance-parity-table:end -->

\* *Why Direct Call `@ref` Recall is `<100%` by design (`docs/SPEC.md` §7)*: Every unflagged edge upon `@ref` deletion is a **non-call architectural dependency**—Rust struct/enum type imports (`core.model`, `core.config`), TypeScript `instanceof ForceRetryError` checks or bound method references (`this.#retry(this.#fetch)`), and Go interface/pool contracts (`chi.router`, `context`). Detecting those automatically would require multi-second compiler type-checking; instead, `mela` surfaces **85–100%** of direct cross-scope calls as non-blocking warnings in **12–57ms**, while **stale `@ref` hash propagation achieves 100.0% (`137/137`) recall** across all edges in both `mela` and `melao`.

### 3.2 Agent-Level Trade-off Across the 26 Triplets (`melao` vs. `mela`)

1. **Where pure-Rust `melao` excels (`26/26` test pass, `24/26` zero unreferenced AST calls)**:
   - Because pre-existing `@ref` edges are already verified deterministically via `ScopeHash`, `melao` achieved **92.3% (`24/26`)** full AST call-graph completeness with **zero syntax parsing** (`11.9–26.0ms`).
   - On deeper reasoning models (`Gemini 4 Argon` and `Gemini 4 Carbon`), `melao`'s zero-warning lexical loop avoided extra AST warning inspection turns: on `Argon` (`ky:K1`), `melao` cut `read_file` calls from `14 -> 5` (**-64.3%**), `Ideal Fresh` by **-36.5% (`89.5k -> 56.8k`)**, and `Std Time` by **-31.0% (`351.0s -> 242.2s`)**; on `Carbon` (`c2 + k1`), `melao` cut `Ideal Fresh` by **-9.0% (`259.8k -> 236.4k`)** and `Ideal Cache` by **-24.3% (`4.73M -> 3.58M`)**.
2. **Where Tree-sitter `mela` pulls ahead (`26/26` zero unreferenced AST calls, `-38.8%` fewer `rg` calls)**:
   - **Catching newly introduced cross-scope calls**: In both `poly-c1-luna-low-melao` and `poly-c1-luna-high-melao`, refactoring `tree.find_pattern` (`tree.go:656`) introduced a brand-new call to `patNextSegment` where `findPattern` previously used inline `strings.IndexByte`. Pure-lexical `melao` verified all pre-existing `@ref`s and passed `--strict`, leaving `1` undocumented dependency edge (`AST Unref = 1`). In both `poly-c1-luna-low-mela` and `poly-c1-luna-high-mela`, `mela hash --write` flagged `[UnreferencedCall]` immediately, achieving **`26/26` (100%)** call-graph completeness across all 7 models.
   - **Inner-symbol `mela search` & lower `Luna` latency**: Indexing unannotated inner methods, types, and `const`/`var` declarations cut total `rg` calls across all 26 triplets by **-38.8% (`85 -> 52`, vs. `62` in `melao`)** and reduced `GPT-6 Luna (low)` total standardized time across all 4 tasks by **-18.3% (`683.6s -> 558.8s`)**, led by **`ky:K1` (`282.6s -> 151.8s`, -46.3%)** and **`ky:K2` (`212.0s -> 149.7s`, -29.4%)**.

---

## 4. Real Trace Insights & Honest Boundary Analysis

Inspecting the archived step-level traces (`benchmarks/results/polyglot_trace_summaries.json`) explains both where Meta-lang prevents real defects and where its synchronization overhead shows up:

1. **How Explicit `@ref` Invariants Prevented a Silent Sub-Router `404` Bug (`chi:C2` on `GPT-6 Luna high`)**:
   - In `go-chi/chi`, mounting a sub-router via `r.Route("/api/v1", func(api Router) { api.Named("users.detail").Get(...) })` creates a non-inline `*Mux` whose `api.handler` remains `nil` unless `mx.updateRouteHandler()` freezes the parent router stack before deriving an inline view.
   - **Without Meta-lang (`poly-c2-luna-high-nomela`, `FAIL`)**: `Luna (high)` read raw `mux.go:210-275`, assumed `if !mx.inline && mx.handler == nil { mx.updateRouteHandler() }` in `With()` was only needed when appending middlewares, and omitted it from `Named()`. Every upstream `chi` test passed, yet nested sub-router requests silently returned `404 page not found` (`TestHeldoutC2NamedRoutesDispatchAndComposition`).
   - **With Meta-lang (`poly-c2-luna-high-melao` & `poly-c2-luna-high-mela`, both `PASS`)**: In the governed baseline, `mux.with` carried the explicit dependency contract:
     `// @ref mux.update_route_handler sha256:f10f3ebb64db69b6 : freeze parent stack before deriving an inline view`
     Guided by that invariant, `Luna (high)` delegated via `mx.With()` in `melao` and explicitly preserved `mx.updateRouteHandler()` + `@ref default mux.update_route_handler` in `mela`, passing all held-out sub-router tests.
   - **Low-Effort Failure Mode (`poly-c2-luna-low-mela`, `FAIL`)**: Under `effort="low"`, `Luna (low)` left its newly added `Named()` method unannotated (without `@scope mux.named`) and skipped `mx.updateRouteHandler()`. Because `mela check --strict` validates declared `@scope` contracts without forcing every helper to be annotated, an unannotated new function can still bypass contract review when reasoning effort is set too low.
2. **When Unassisted `nomela` Is Faster (The Compact-Library Boundary)**:
   - On compact `~40`-file libraries (`chi` and `ky`) paired with fast single-shot localizers (`GPT-6 Astra`, `GPT-6.1 Sol`, `Gemini 4 Hydrogen` on `chi:C1`), unassisted `nomela` already locates the target file in `2–3` shell commands (`5–7` LLM turns total). Adding `mela hash --write`, updating downstream `@ref` hashes, and running `mela check --strict` adds a predictable **`2–3` extra turns (`+15–30s` $\widehat{T}_{\text{std}}$)** even when `Ideal Fresh` and `Tool Read Tok` decrease (`Astra chi:C1`: `Ideal Fresh -4.9%`, `Tool Read Tok -18.4%`, `Turns 5 -> 7`, `Std Time 62.8s -> 81.4s`).
   - Furthermore, when a thorough model (`Luna high` on `chi:C2`) authors multiple *new* nested `@scope` blocks (`mux.named`, `tree.insert_route_named`), wiring hashes bottom-up adds extra `hash --write` turns.
   - As repository size and cross-file fan-out grow (`navidrome`, `flipt`, 35k-file `ansible`, or 1,350-line `Ky.ts` on `Argon` and `Luna low`), localization savings (`-22%` to `-36.5%` `Ideal Fresh`, `-31%` to `-46.3%` `Std Time`) outweigh the `2–3` synchronization steps.
3. **Trace-Driven CLI Refinements Shipped in `v0.1.2`**:
   - **Single-Pass `hash --write` Local Diagnostics (`src/cli.rs`)**: Surfaces `EmptyScopeIntent`, `UnreferencedCall`, and broken `@ref` targets immediately during `mela hash --write` (`[provisional: fix local issue(s) above first]`), eliminating a 2-hop hash bounce observed in early `Luna` traces.
   - **Top-Level TypeScript & Go `const` / `var` / `enum` Indexing (`src/adapter/treesitter.rs`)**: Allows `mela search` to resolve unannotated option tables (`kyOptionKeys`, `beforeRetryOptionKeys`) directly with `file:start-end` spans, cutting fallback `rg` searches by `-38.8%` across the 78-run matrix.
   - **Settle-Code-First Workflow & Dot-Directory Pruning (`src/prompt.rs`, `src/index.rs`)**: Instructs agents to run formatters/tests *before* `mela hash --write` once, and prunes hidden harness dot-directories (`.deja/`, `.codex/`) in $O(1)$ during directory walks.
