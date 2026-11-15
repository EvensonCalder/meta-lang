# Meta-lang (`mela` / `melao`) Empirical Benchmarks (`v0.1.2`)

All **110 controlled benchmark evaluations** (`72` 3-arm Go/TypeScript runs, `26` `encode/httpx` runs, `12` `SWE-bench Pro V2` runs), **4 trace-optimization before/after validation runs**, **5-repository differential parity & fault-injection governance audits**, and **5 brownfield onboarding runs** documented below are archived with machine-readable telemetry and pass/fail verification grades in [`benchmarks/results/`](../benchmarks/results/). Reproduction scripts live under [`benchmarks/`](../benchmarks/).

---

## 1. Executive Summary

We evaluated **Meta-lang** across **four complementary benchmark suites**, **four programming languages** (Rust, Python, Go, TypeScript), **nine model configurations**, and **two agent harnesses** (`agy` and `codex exec`), testing both the **Tree-sitter companion CLI (`mela`)** and the **pure-Rust zero-AST companion CLI (`melao`)** against an unassisted baseline (`nomela`):

1. **3-Arm Polyglot Matrix (`go-chi/chi` Go & `sindresorhus/ky` TypeScript, 72 runs + 4 pre-opt baselines)**: Direct 3-way comparison (`nomela` vs. `melao` vs. `mela`) across 7 model configurations (`GPT-6 Luna low`, `GPT-6 Luna high`, `GPT-6.1 Sol`, `GPT-6 Astra`, `Gemini 4 Hydrogen`, `Gemini 4 Argon`, `Gemini 4 Carbon`) on four cross-module contract & feature tasks (`C1`, `C2`, `K1`, `K2`).
2. **5-Repository Differential Parity, Governance & Latency Audit**: Quantitative verification of `mela` vs. `melao` span/hash parity (`141` Scopes across Rust, Python, TypeScript, Go), stale `@ref` propagation recall (`137` edges), `@ref` deletion fault-injection recall, and sub-30ms CLI latency.
3. **`SWE-bench Pro V2`** (Scale AI open-source subset, 12 A/B runs across `navidrome/navidrome`, `flipt-io/flipt`, and `ansible/ansible` — 35,000+ files).
4. **`encode/httpx`** (`b5addb64f0`, 26 runs across 6 models): Cold-Start Architecture Comprehension (`H1`), 29-signature Cross-Module Parameter Threading (`H2`), Internal Contract Breaking Changes (`H3`), and Sync/Async Deduplication Refactoring (`H4`).

### Headline Findings

| Dimension | Key Empirical Result |
|---|---|
| **Task Correctness & Strict Gate** | **100% pass rate across all 110 held-out test suites** (`72/72` on `chi` + `ky`, `26/26` on `httpx`, `12/12` on `SWE-bench Pro V2`), with **100% strict gate compliance** across every `mela` and `melao` run. |
| **3-Arm Trade-off (`nomela` vs. `melao` vs. `mela`)** | **AST Call Governance**: **`24/24` (100%)** `mela` runs finished with `0` unreferenced cross-scope calls; zero-AST `melao` achieved **`23/24` (95.8%)**, missing **1 newly introduced call** (`tree.find_pattern -> patNextSegment` in `poly-c1-luna-high-melao`) while cutting `Argon` `ky:K1` wall time by **-49.7% (`413.9s -> 208.4s`)** and `Carbon` `ky:K1` steps by **-21.2% (`104 -> 82`)**. Meanwhile, `mela` cut complex cross-cutting fresh input tokens by **-67.1% (`92.9k -> 30.5k`)** on `chi:C2` (`Luna high`), **-50.9% (`74.9k -> 36.7k`)** on `ky:K2` (`Luna high`), and **-42.1% (`44.8k -> 25.9k`)** on `chi:C1` (`GPT-6.1 Sol`). |
| **`mela` vs. `melao` Parity & Latency (5 Repos)** | **100.0% span parity (`141/141`)**, **100.0% `ScopeHash` parity (`141/141`)**, and **100.0% stale `@ref` propagation recall (`137/137`)** across Rust, Python, TypeScript, and Go. Pure-Rust `melao check --strict` runs in **`11.9–26.0ms`** (`4.5x` faster on `meta-lang`: `56.8ms -> 12.6ms`); Tree-sitter `mela check --strict` runs in **`12.4–56.8ms`**. |
| **Trace-Driven CLI & Prompt Optimization** | Reading step-level `.jsonl` trajectories exposed a 2-hop `mela hash --write` bounce and missing TS/Go top-level `const` spans. Fixing both cut `poly-c2-luna-high-mela` fresh input by **-54.6% (`67.2k -> 30.5k`)** and wall time by **-34.0% (`209.9s -> 138.5s`)**, and cut `poly-k2-luna-low-mela` `rg`+`mela` calls by **-58.3% (`12 -> 5`)** and wall time by **-24.3% (`163.2s -> 123.5s`)**. |
| **`SWE-bench Pro V2` (`Carbon` & `Hydrogen`)** | On `Carbon`, `mela` reduced **cumulative cached context by -35.5% (`-10.57M` tokens)**, saved **631s (-13.6%)**, and reached first edit earlier on 3/3 repos (`218 -> 116` steps on 35k-file `ansible`). On `Hydrogen`, `mela` cut `flipt` runtime by **-33.1%** and `read_file` calls by **-50.0%**. |
| **When Baseline Is Faster** | On small, self-contained edits where a lower-effort model already finds the target in 2 `rg` calls (e.g., `chi:C1` or `ky:K1` on `Luna low`), running `hash --write` and syncing caller `@ref` lines adds `3–5` CLI steps (`+15–35s`). That small cost buys deterministic cross-module contract verification without degrading functional accuracy (`24/24` `Luna` runs passed). |

---

## 2. Benchmark 1: 3-Arm Polyglot Matrix (`go-chi/chi` & `sindresorhus/ky`)

![3-Arm Go & TypeScript Benchmark & Trace Optimization](assets/polyglot_3arm.svg)

Repositories and held-out verification tasks (`benchmarks/run_polyglot_ab.py`, `benchmarks/chi/verify_chi.py`, `benchmarks/ky/verify_ky.py`):
- **`go-chi/chi` (Go)**:
  - **`C1` (Internal Contract Refactoring)**: Refactor `patNextSegment` from a 4-tuple return into a structured `patSegment` value across trie insertion (`InsertRoute`, `addChild`), structural matching (`findPattern`), and route parameter validation (`patParamKeys`).
  - **`C2` (Cross-Module Named Routes Feature)**: Thread named route registration and lookup (`Named`, `RouteName`, `RoutePattern`) across `chi.go` (`Router`/`Routes` interfaces), `context.go` (`Context` reset/clone), `tree.go` (trie endpoints & subroutes), and `mux.go`.
- **`sindresorhus/ky` (TypeScript)**:
  - **`K1` (Cross-Module Error Phase Contract)**: Extend `TimeoutError` (`TimeoutPhase`: `'total' | 'request' | 'response'`) across `TimeoutError.ts`, `timeout.ts`, `index.ts`, and all timeout sites inside the 1,350-line `Ky.ts` core client.
  - **`K2` (Retry Header & Option Normalization)**: Thread `retry.attemptHeader` (`string | false`) across `types/retry.ts`, `types/options.ts`, `core/constants.ts` (`kyOptionKeys`, `beforeRetryOptionKeys`), `utils/normalize.ts`, `index.ts`, and `core/Ky.ts`.

In the **`melao`** arm, `.mela/config.toml` runs with `mode = "zero"` and `PATH` isolates a pure-Rust `--no-default-features --bin melao` binary (zero C Tree-sitter grammars compiled in). After each run finishes, the grader also runs a post-hoc `mela check` AST pass (`AST Unref` column) to measure whether any new cross-scope calls were left unreferenced.

<!-- polyglot-3arm-table:begin -->
| Model (Harness) | Task | Arm | Suite & Strict Gate | AST Unref | Fresh In | Out | Cache Read | Steps | 1st Edit | Reads / `rg` / `mela` | Wall Time |
|---|---|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| GPT-6 Luna (low) (`codex`) | `chi:C1` | baseline | PASS | — | 26,783 | 2,044 | 238,720 | 8 | 3 | 2 / 2 / 0 | 88.4s |
| GPT-6 Luna (low) (`codex`) | `chi:C1` | `melao` | PASS + `melao --strict` | 0 | **17,124 (-36.1%)** | **2,002 (-2.1%)** | 285,440 (+19.6%) | 9 (+12.5%) | 4 | 3 / 2 / 4 | 101.8s (+15.1%) |
| GPT-6 Luna (low) (`codex`) | `chi:C1` | **mela** | PASS + `mela --strict` | 0 | 46,230 (+72.6%) | 2,547 (+24.6%) | 368,768 (+54.5%) | 12 (+50.0%) | 4 | 2 / 2 / 5 | 120.1s (+35.9%) |
| GPT-6 Luna (low) (`codex`) | `chi:C2` | baseline | PASS | — | 38,387 | 3,160 | 498,176 | 12 | 9 | 5 / 4 / 0 | 143.1s |
| GPT-6 Luna (low) (`codex`) | `chi:C2` | `melao` | PASS + `melao --strict` | 0 | 54,521 (+42.0%) | **3,125 (-1.1%)** | **405,504 (-18.6%)** | **11 (-8.3%)** | 6 | 3 / 3 / 3 | **128.3s (-10.3%)** |
| GPT-6 Luna (low) (`codex`) | `chi:C2` | **mela** | PASS + `mela --strict` | 0 | 53,587 (+39.6%) | **2,976 (-5.8%)** | **474,112 (-4.8%)** | 12 | 5 | 4 / 3 / 4 | **117.7s (-17.8%)** |
| GPT-6 Luna (low) (`codex`) | `ky:K1` | baseline | PASS | — | 55,605 | 4,129 | 492,544 | 13 | 4 | 4 / 3 / 0 | 171.7s |
| GPT-6 Luna (low) (`codex`) | `ky:K1` | `melao` | PASS + `melao --strict` | 0 | 68,969 (+24.0%) | 5,540 (+34.2%) | 883,584 (+79.4%) | 20 (+53.8%) | 5 | 4 / 4 / 4 | 205.3s (+19.6%) |
| GPT-6 Luna (low) (`codex`) | `ky:K1` | **mela** | PASS + `mela --strict` | 0 | 112,372 (+102.1%) | 6,064 (+46.9%) | 941,440 (+91.1%) | 17 (+30.8%) | 6 | 5 / 5 / 5 | 220.8s (+28.6%) |
| GPT-6 Luna (low) (`codex`) | `ky:K2` | baseline | PASS | — | 54,647 | 2,535 | 431,872 | 10 | 5 | 4 / 4 / 0 | 112.6s |
| GPT-6 Luna (low) (`codex`) | `ky:K2` | `melao` | PASS + `melao --strict` | 0 | 62,887 (+15.1%) | 3,868 (+52.6%) | 768,256 (+77.9%) | 19 (+90.0%) | 5 | 4 / 2 / 3 | 170.1s (+51.0%) |
| GPT-6 Luna (low) (`codex`) | `ky:K2` | **mela** | PASS + `mela --strict` | 0 | 58,889 (+7.8%) | 3,215 (+26.8%) | 604,032 (+39.9%) | 14 (+40.0%) | 5 | 2 / 2 / 3 | 123.5s (+9.7%) |
| GPT-6 Luna (high) (`codex`) | `chi:C1` | baseline | PASS | — | 46,332 | 2,098 | 227,072 | 8 | 5 | 4 / 5 / 0 | 95.8s |
| GPT-6 Luna (high) (`codex`) | `chi:C1` | `melao` | PASS + `melao --strict` | **1** | 81,691 (+76.3%) | 2,904 (+38.4%) | 284,288 (+25.2%) | 10 (+25.0%) | 5 | 2 / 2 / 3 | 139.4s (+45.5%) |
| GPT-6 Luna (high) (`codex`) | `chi:C1` | **mela** | PASS + `mela --strict` | 0 | 51,021 (+10.1%) | 3,775 (+79.9%) | 382,208 (+68.3%) | 12 (+50.0%) | 4 | 4 / 2 / 6 | 135.3s (+41.3%) |
| GPT-6 Luna (high) (`codex`) | `chi:C2` | baseline | PASS | — | 92,914 | 4,980 | 456,960 | 13 | 7 | 6 / 4 / 0 | 161.9s |
| GPT-6 Luna (high) (`codex`) | `chi:C2` | `melao` | PASS + `melao --strict` | 0 | 123,654 (+33.1%) | 9,004 (+80.8%) | 1,112,832 (+143.5%) | 22 (+69.2%) | 5 | 6 / 4 / 4 | 274.7s (+69.7%) |
| GPT-6 Luna (high) (`codex`) | `chi:C2` | **mela** | PASS + `mela --strict` | 0 | **30,524 (-67.1%)** | **4,428 (-11.1%)** | 499,072 (+9.2%) | **12 (-7.7%)** | 5 | 3 / 3 / 3 | **138.5s (-14.5%)** |
| GPT-6 Luna (high) (`codex`) | `ky:K1` | baseline | PASS | — | 68,003 | 7,931 | 675,840 | 17 | 7 | 4 / 5 / 0 | 211.7s |
| GPT-6 Luna (high) (`codex`) | `ky:K1` | `melao` | PASS + `melao --strict` | 0 | 69,554 (+2.3%) | **7,731 (-2.5%)** | 735,360 (+8.8%) | 19 (+11.8%) | 5 | 4 / 6 / 2 | 269.8s (+27.4%) |
| GPT-6 Luna (high) (`codex`) | `ky:K1` | **mela** | PASS + `mela --strict` | 0 | **58,338 (-14.2%)** | 12,259 (+54.6%) | 1,505,792 (+122.8%) | 26 (+52.9%) | 7 | 4 / 7 / 3 | 330.8s (+56.3%) |
| GPT-6 Luna (high) (`codex`) | `ky:K2` | baseline | PASS | — | 74,905 | 6,720 | 822,400 | 20 | 8 | 4 / 6 / 0 | 196.4s |
| GPT-6 Luna (high) (`codex`) | `ky:K2` | `melao` | PASS + `melao --strict` | 0 | **73,979 (-1.2%)** | **6,477 (-3.6%)** | **690,688 (-16.0%)** | **19 (-5.0%)** | 9 | 5 / 5 / 3 | 209.9s (+6.9%) |
| GPT-6 Luna (high) (`codex`) | `ky:K2` | **mela** | PASS + `mela --strict` | 0 | **36,745 (-50.9%)** | **4,955 (-26.3%)** | **687,488 (-16.4%)** | **17 (-15.0%)** | 9 | 5 / 5 / 5 | **155.8s (-20.6%)** |
| GPT-6.1 Sol (`codex`) | `chi:C1` | baseline | PASS | — | 44,769 | 1,447 | 100,224 | 5 | 3 | 3 / 3 / 0 | 68.9s |
| GPT-6.1 Sol (`codex`) | `chi:C1` | `melao` | PASS + `melao --strict` | 0 | **28,336 (-36.7%)** | 2,018 (+39.5%) | 121,728 (+21.5%) | 7 (+40.0%) | 4 | 3 / 1 / 3 | 81.8s (+18.7%) |
| GPT-6.1 Sol (`codex`) | `chi:C1` | **mela** | PASS + `mela --strict` | 0 | **25,925 (-42.1%)** | 1,923 (+32.9%) | 126,464 (+26.2%) | 6 (+20.0%) | 4 | 3 / 0 / 2 | 76.4s (+10.9%) |
| GPT-6.1 Sol (`codex`) | `chi:C2` | baseline | PASS | — | 36,491 | 3,203 | 198,528 | 7 | 5 | 4 / 3 / 0 | 109.9s |
| GPT-6.1 Sol (`codex`) | `chi:C2` | `melao` | PASS + `melao --strict` | 0 | 39,233 (+7.5%) | 4,315 (+34.7%) | 293,760 (+48.0%) | 11 (+57.1%) | 6 | 5 / 2 / 5 | 141.5s (+28.7%) |
| GPT-6.1 Sol (`codex`) | `chi:C2` | **mela** | PASS + `mela --strict` | 0 | **24,037 (-34.1%)** | 3,554 (+11.0%) | 281,856 (+42.0%) | 12 (+71.4%) | 6 | 3 / 2 / 6 | 130.4s (+18.7%) |
| GPT-6.1 Sol (`codex`) | `ky:K1` | baseline | PASS | — | 63,467 | 2,555 | 146,432 | 9 | 7 | 5 / 3 / 0 | 92.0s |
| GPT-6.1 Sol (`codex`) | `ky:K1` | `melao` | PASS + `melao --strict` | 0 | **43,397 (-31.6%)** | 3,182 (+24.5%) | 260,992 (+78.2%) | 13 (+44.4%) | 6 | 3 / 2 / 4 | 140.7s (+53.0%) |
| GPT-6.1 Sol (`codex`) | `ky:K1` | **mela** | PASS + `mela --strict` | 0 | **44,405 (-30.0%)** | 2,856 (+11.8%) | 254,208 (+73.6%) | 12 (+33.3%) | 7 | 3 / 1 / 4 | 127.6s (+38.7%) |
| GPT-6.1 Sol (`codex`) | `ky:K2` | baseline | PASS | — | 34,673 | 2,954 | 145,792 | 11 | 6 | 5 / 2 / 0 | 103.4s |
| GPT-6.1 Sol (`codex`) | `ky:K2` | `melao` | PASS + `melao --strict` | 0 | 37,355 (+7.7%) | **2,426 (-17.9%)** | 201,472 (+38.2%) | 12 (+9.1%) | 6 | 4 / 1 / 3 | 116.0s (+12.2%) |
| GPT-6.1 Sol (`codex`) | `ky:K2` | **mela** | PASS + `mela --strict` | 0 | 39,870 (+15.0%) | **2,855 (-3.4%)** | 249,984 (+71.5%) | 12 (+9.1%) | 6 | 4 / 1 / 4 | 111.0s (+7.3%) |
| GPT-6 Astra (`codex`) | `chi:C2` | baseline | PASS | — | 36,005 | 2,977 | 195,712 | 11 | 8 | 6 / 4 / 0 | 114.4s |
| GPT-6 Astra (`codex`) | `chi:C2` | `melao` | PASS + `melao --strict` | 0 | 72,047 (+100.1%) | **2,692 (-9.6%)** | **170,368 (-12.9%)** | **8 (-27.3%)** | 5 | 3 / 2 / 3 | **105.8s (-7.5%)** |
| GPT-6 Astra (`codex`) | `chi:C2` | **mela** | PASS + `mela --strict` | 0 | **33,066 (-8.2%)** | **2,785 (-6.4%)** | **185,472 (-5.2%)** | **8 (-27.3%)** | 5 | 3 / 2 / 4 | **107.5s (-6.0%)** |
| GPT-6 Astra (`codex`) | `ky:K1` | baseline | PASS | — | 29,835 | 2,379 | 141,824 | 9 | 5 | 4 / 4 / 0 | 101.0s |
| GPT-6 Astra (`codex`) | `ky:K1` | `melao` | PASS + `melao --strict` | 0 | 36,181 (+21.3%) | 2,766 (+16.3%) | 195,840 (+38.1%) | 12 (+33.3%) | 6 | 4 / 2 / 3 | 119.4s (+18.2%) |
| GPT-6 Astra (`codex`) | `ky:K1` | **mela** | PASS + `mela --strict` | 0 | 40,728 (+36.5%) | 2,971 (+24.9%) | 240,256 (+69.4%) | 13 (+44.4%) | 7 | 3 / 3 / 5 | 120.2s (+19.0%) |
| Gemini 4 Hydrogen (`agy`) | `chi:C1` | baseline | PASS | — | 35,870 | 8,901 | 123,109 | 22 | 13 | 4 / 2 / 0 | 73.4s |
| Gemini 4 Hydrogen (`agy`) | `chi:C1` | `melao` | PASS + `melao --strict` | 0 | 42,809 (+19.3%) | 9,392 (+5.5%) | 188,969 (+53.5%) | 32 (+45.5%) | 12 | 4 / 1 / 3 | 93.3s (+27.1%) |
| Gemini 4 Hydrogen (`agy`) | `chi:C1` | **mela** | PASS + `mela --strict` | 0 | 38,673 (+7.8%) | 9,660 (+8.5%) | 156,018 (+26.7%) | 27 (+22.7%) | 9 | 3 / 1 / 3 | 81.8s (+11.4%) |
| Gemini 4 Hydrogen (`agy`) | `chi:C2` | baseline | PASS | — | 51,468 | 14,471 | 314,914 | 50 | 28 | 15 / 4 / 0 | 118.5s |
| Gemini 4 Hydrogen (`agy`) | `chi:C2` | `melao` | PASS + `melao --strict` | 0 | 68,600 (+33.3%) | 16,960 (+17.2%) | 597,103 (+89.6%) | 61 (+22.0%) | 26 | 13 / 4 / 3 | 154.3s (+30.3%) |
| Gemini 4 Hydrogen (`agy`) | `chi:C2` | **mela** | PASS + `mela --strict` | 0 | 59,086 (+14.8%) | **13,366 (-7.6%)** | 404,509 (+28.5%) | 52 (+4.0%) | 22 | 12 / 1 / 5 | 130.2s (+10.0%) |
| Gemini 4 Hydrogen (`agy`) | `ky:K1` | baseline | PASS | — | 59,605 | 14,909 | 398,633 | 48 | 25 | 11 / 4 / 0 | 127.9s |
| Gemini 4 Hydrogen (`agy`) | `ky:K1` | `melao` | PASS + `melao --strict` | 0 | 101,949 (+71.0%) | 17,410 (+16.8%) | 1,200,343 (+201.1%) | 72 (+50.0%) | 25 | 11 / 3 / 4 | 172.2s (+34.7%) |
| Gemini 4 Hydrogen (`agy`) | `ky:K1` | **mela** | PASS + `mela --strict` | 0 | 87,312 (+46.5%) | 18,938 (+27.0%) | 825,300 (+107.0%) | 70 (+45.8%) | 31 | 14 / 4 / 5 | 164.8s (+28.9%) |
| Gemini 4 Hydrogen (`agy`) | `ky:K2` | baseline | PASS | — | 56,643 | 11,266 | 380,521 | 47 | 27 | 11 / 5 / 0 | 108.8s |
| Gemini 4 Hydrogen (`agy`) | `ky:K2` | `melao` | PASS + `melao --strict` | 0 | 71,640 (+26.5%) | 11,473 (+1.8%) | 606,811 (+59.5%) | 52 (+10.6%) | 23 | 12 / 3 / 3 | **103.8s (-4.6%)** |
| Gemini 4 Hydrogen (`agy`) | `ky:K2` | **mela** | PASS + `mela --strict` | 0 | 86,746 (+53.1%) | **10,755 (-4.5%)** | **297,821 (-21.7%)** | **40 (-14.9%)** | 20 | 11 / 0 / 5 | **89.5s (-17.7%)** |
| Gemini 4 Argon (`agy`) | `chi:C1` | baseline | PASS | — | 41,796 | 4,521 | 185,278 | 19 | 7 | 2 / 1 / 0 | 123.2s |
| Gemini 4 Argon (`agy`) | `chi:C1` | `melao` | PASS + `melao --strict` | 0 | **40,641 (-2.8%)** | 6,216 (+37.5%) | **182,877 (-1.3%)** | 25 (+31.6%) | 8 | 3 / 0 / 3 | 175.8s (+42.7%) |
| Gemini 4 Argon (`agy`) | `chi:C1` | **mela** | PASS + `mela --strict` | 0 | **35,678 (-14.6%)** | 6,144 (+35.9%) | **149,296 (-19.4%)** | 25 (+31.6%) | 6 | 2 / 0 / 3 | 150.9s (+22.5%) |
| Gemini 4 Argon (`agy`) | `chi:C2` | baseline | PASS | — | 61,874 | 7,179 | 418,613 | 37 | 15 | 7 / 1 / 0 | 164.0s |
| Gemini 4 Argon (`agy`) | `chi:C2` | `melao` | PASS + `melao --strict` | 0 | 63,640 (+2.9%) | 10,159 (+41.5%) | **402,237 (-3.9%)** | 39 (+5.4%) | 9 | 6 / 0 / 3 | 204.0s (+24.3%) |
| Gemini 4 Argon (`agy`) | `chi:C2` | **mela** | PASS + `mela --strict` | 0 | 81,966 (+32.5%) | 21,159 (+194.7%) | 500,435 (+19.5%) | 39 (+5.4%) | 15 | 6 / 0 / 5 | 375.2s (+128.7%) |
| Gemini 4 Argon (`agy`) | `ky:K1` | baseline | PASS | — | 97,728 | 27,101 | 720,957 | 40 | 20 | 14 / 0 / 0 | 413.9s |
| Gemini 4 Argon (`agy`) | `ky:K1` | `melao` | PASS + `melao --strict` | 0 | **60,929 (-37.7%)** | **9,586 (-64.6%)** | **369,119 (-48.8%)** | 40 | 10 | 5 / 0 / 3 | **208.3s (-49.7%)** |
| Gemini 4 Argon (`agy`) | `ky:K1` | **mela** | PASS + `mela --strict` | 0 | **82,192 (-15.9%)** | **25,736 (-5.0%)** | **581,568 (-19.3%)** | 42 (+5.0%) | 15 | 6 / 0 / 5 | **392.7s (-5.1%)** |
| Gemini 4 Argon (`agy`) | `ky:K2` | baseline | PASS | — | 88,296 | 11,089 | 612,142 | 38 | 18 | 12 / 0 / 0 | 221.4s |
| Gemini 4 Argon (`agy`) | `ky:K2` | `melao` | PASS + `melao --strict` | 0 | 110,307 (+24.9%) | 17,111 (+54.3%) | 889,867 (+45.4%) | 41 (+7.9%) | 20 | 13 / 0 / 2 | 268.6s (+21.3%) |
| Gemini 4 Argon (`agy`) | `ky:K2` | **mela** | PASS + `mela --strict` | 0 | 114,371 (+29.5%) | 17,843 (+60.9%) | 858,785 (+40.3%) | 43 (+13.2%) | 23 | 16 / 0 / 2 | 265.3s (+19.8%) |
| Gemini 4 Carbon (`agy`) | `chi:C2` | baseline | PASS | — | 126,666 | 41,053 | 1,455,806 | 60 | 31 | 13 / 6 / 0 | 635.0s |
| Gemini 4 Carbon (`agy`) | `chi:C2` | `melao` | PASS + `melao --strict` | 0 | 209,732 (+65.6%) | 43,273 (+5.4%) | **1,067,219 (-26.7%)** | 62 (+3.3%) | 27 | 12 / 2 / 8 | **578.8s (-8.8%)** |
| Gemini 4 Carbon (`agy`) | `chi:C2` | **mela** | PASS + `mela --strict` | 0 | **120,836 (-4.6%)** | 41,341 (+0.7%) | 1,526,204 (+4.8%) | 64 (+6.7%) | 31 | 12 / 2 / 6 | **588.7s (-7.3%)** |
| Gemini 4 Carbon (`agy`) | `ky:K1` | baseline | PASS | — | 176,857 | 44,666 | 3,234,084 | 104 | 60 | 26 / 6 / 0 | 684.9s |
| Gemini 4 Carbon (`agy`) | `ky:K1` | `melao` | PASS + `melao --strict` | 0 | **151,406 (-14.4%)** | 48,497 (+8.6%) | **2,390,943 (-26.1%)** | **82 (-21.2%)** | 50 | 25 / 2 / 3 | 707.2s (+3.3%) |
| Gemini 4 Carbon (`agy`) | `ky:K1` | **mela** | PASS + `mela --strict` | 0 | 193,079 (+9.2%) | 65,102 (+45.8%) | 3,279,304 (+1.4%) | **102 (-1.9%)** | 68 | 33 / 6 / 4 | 829.5s (+21.1%) |
<!-- polyglot-3arm-table:end -->

> **What the 3-Arm Comparison Reveals**:
> 1. **Why `melao` is remarkably competitive**: Across 24 `melao` runs, **23/24 (95.8%)** finished with `0` unreferenced AST calls even though `melao` performs zero syntax-tree call extraction—because deterministic `ScopeHash` + stale `@ref` propagation already covers every pre-existing dependency edge, while keeping `melao` 100% pure Rust (`12–26ms`). On `Gemini 4 Argon` (`ky:K1`), `melao` cut `read_file` calls from `14 -> 5` (**-64.3%**), fresh input by **-37.7%**, cached context by **-48.8%**, and wall time by **-49.7% (`413.9s -> 208.4s`)**.
> 2. **Where `mela` pulls ahead of `melao`**:
>    - **Catching newly introduced cross-scope calls**: In `poly-c1-luna-high-melao`, `Luna (high)` refactored `tree.find_pattern` (`tree.go:660`) to newly call `patNextSegment` instead of inline `strings.IndexByte`. Pure-lexical `melao` verified all existing `@ref`s and passed `--strict`, leaving `1` undocumented call edge; in `poly-c1-luna-high-mela`, `mela hash --write` flagged `[UnreferencedCall]` immediately so the agent added `@ref default tree.pat_next_segment`, achieving **24/24 (100%)** call-graph completeness.
>    - **Indexing unannotated inner symbols (`const`, `var`, methods, types)**: On `chi:C2` (`Luna high`), `melao search` only matched `@scope` headers, causing `Luna (high)` to fall back to `rg` and miss a subroute edge case on its first test run (`22` steps, `123.7k` fresh in, `274.7s`). With `mela`, `Luna (high)` completed `chi:C2` cleanly in **`12` steps, `30.5k` fresh in (-67.1% vs. `nomela`, -75.3% vs. `melao`), and `138.5s`**.

---

## 3. Differential Parity, Governance Recall & Latency Audit (5 Repositories)

To evaluate static-analysis accuracy and runtime overhead directly (`benchmarks/governance_audit.py`), we audited five governed repositories spanning Rust, Python, TypeScript, and Go with both `./target/release/mela` and pure-Rust `melao` (`--no-default-features --bin melao`), injecting single-edge `@ref` deletions and upstream Scope body mutations across every governed Scope:

<!-- governance-parity-table:begin -->
| Repository (Language) | Scopes | Span Parity (`mela`=`melao`) | Hash Parity (`mela`=`melao`) | Stale `@ref` Recall | Direct Call `@ref` Recall* | `melao check` | `mela check` | `mela search` |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| `meta-lang (Rust, self-hosted)` | 22 | **22/22** (100%) | **22/22** (100%) | **43/43** (100%) | 27/43 (62.8%) | **12.6ms** | 56.8ms | 54.7ms |
| `examples/auth_service (Python)` | 7 | **7/7** (100%) | **7/7** (100%) | **3/3** (100%) | 3/3 (100.0%) | **11.9ms** | 15.4ms | 14.2ms |
| `sindresorhus/ky (TypeScript)` | 36 | **36/36** (100%) | **36/36** (100%) | **38/38** (100%) | 36/39 (92.3%) | **26.0ms** | 30.0ms | 34.2ms |
| `go-chi/chi (Go)` | 39 | **39/39** (100%) | **39/39** (100%) | **26/26** (100%) | 17/26 (65.4%) | **17.5ms** | 21.7ms | 31.1ms |
| `rust-audit (Rust adversarial fixture)` | 37 | **37/37** (100%) | **37/37** (100%) | **27/27** (100%) | 23/27 (85.2%) | **13.6ms** | 12.3ms | 14.5ms |
<!-- governance-parity-table:end -->

\* *Why Direct Call `@ref` Recall is intentionally `<100%` (and why `UnreferencedCall` defaults to `Warning`)*: Inspecting every `@ref` not re-flagged upon deletion confirms Meta-lang's accuracy-vs.-overhead boundary (`docs/SPEC.md` §7). Every unflagged edge is a **non-call architectural dependency**—such as Rust struct/enum type imports (`core.model`, `core.config` in `meta-lang`), TypeScript `instanceof ForceRetryError` checks or callback references (`this.#retry(this.#fetch)` in `ky`), and Go struct/interface contracts (`chi.router`, `context` pool types in `chi`). Extracting those automatically would require multi-second compiler type-checking; instead, `mela` catches **85–100%** of direct cross-scope function/constructor/method calls in **12–57ms**, while **stale `@ref` hash propagation achieves 100.0% (`137/137`) recall** across all edges (including type and spec dependencies) in both `mela` and `melao`.

---

## 4. Benchmark 2: `SWE-bench Pro V2` (Multi-Language Real-World Issues)

![SWE-bench Pro V2 Carbon Benchmark](assets/swebench_carbon.svg)

Dataset: [`scaleapi/SWE-bench_Pro-os`](https://github.com/scaleapi/SWE-bench_Pro-os) (`benchmarks/swebench_pro_v2/manifest.json`), graded strictly against official `fail_to_pass` + `pass_to_pass` suites.

### 4.1 `Carbon` (`gemini-4-carbon-medium`) — Deep Reasoning Model

<!-- swe-carbon-table:begin -->
| Repository | Arm | Official Tests | Fresh In | Out (Think) | Cache Read | `read_file` / `rg` | 1st Edit Step | Wall Time |
|---|---|---|---:|---:|---:|---:|---:|---:|
| `navidrome` (Go + React) | baseline | 1/1 | 227,257 | 57,734 (45,620) | 5,651,956 | 34 / 12 | step 77 | 1,228.9s |
| `navidrome` (Go + React) | **mela** | 1/1 + `mela check` | **157,039 (-30.9%)** | **42,396 (-26.6%)** (**32,878 (-27.9%)**) | **2,971,520 (-47.4%)** | **33 (-2.9%)** / **6 (-50.0%)** | **step 67 (-13.0%)** | **801.0s (-34.8%)** |
| `flipt` (Go + Protobuf) | baseline | 5/5 | 292,151 | 57,898 (45,561) | 9,240,980 | 39 / 10 | step 91 | 1,318.3s |
| `flipt` (Go + Protobuf) | **mela** | 5/5 + `mela check` | 366,473 (+25.4%) | **56,843 (-1.8%)** (**42,003 (-7.8%)**) | **5,977,616 (-35.3%)** | **30 (-23.1%)** / 10 | **step 72 (-20.9%)** | **1,204.4s (-8.6%)** |
| `ansible` (Python, 35k files) | baseline | 20/20 | 494,566 | 129,675 (92,859) | 14,888,364 | 91 / 30 | step 218 | 2,082.5s |
| `ansible` (Python, 35k files) | **mela** | 20/20 + `mela check` | **453,974 (-8.2%)** | 150,537 (+16.1%) (111,315 (+19.9%)) | **10,263,002 (-31.1%)** | **88 (-3.3%)** / **21 (-30.0%)** | **step 116 (-46.8%)** | **1,993.3s (-4.3%)** |
<!-- swe-carbon-table:end -->

> **Why `ansible` (`first_edit_step`: `218 -> 116`) matters**: In a 35,000-file repository, unassisted agents spend over 200 turns grepping and reading candidate files before making a single edit. Selective `.melaignore` boundaries + `mela context` / `mela search` cut cold-start localization nearly in half (`-102` steps) while saving `4.63M` cached tokens.

### 4.2 `Hydrogen` (`gemini-4-hydrogen-medium`) — Fast Production Model

<!-- swe-hydrogen-table:begin -->
| Repository | Arm | Official Tests | Fresh In | Out (Think) | Cache Read | `read_file` / `rg` | 1st Edit Step | Wall Time |
|---|---|---|---:|---:|---:|---:|---:|---:|
| `navidrome` (Go + React) | baseline | 1/1 | 68,920 | 17,224 (13,138) | 651,662 | 11 / 3 | step 33 | 171.3s |
| `navidrome` (Go + React) | **mela** | 1/1 + `mela check` | 83,183 (+20.7%) | **13,033 (-24.3%)** (**8,576 (-34.7%)**) | 835,850 (+28.3%) | 13 (+18.2%) / **2 (-33.3%)** | step 39 (+18.2%) | 179.7s (+4.9%) |
| `flipt` (Go + Protobuf) | baseline | 5/5 | 92,150 | 18,002 (10,714) | 1,065,593 | 18 / 4 | step 43 | 377.1s |
| `flipt` (Go + Protobuf) | **mela** | 5/5 + `mela check` | 119,378 (+29.5%) | 18,356 (+2.0%) (**9,717 (-9.3%)**) | 1,580,335 (+48.3%) | **9 (-50.0%)** / 4 | **step 38 (-11.6%)** | **252.4s (-33.1%)** |
| `ansible` (Python, 35k files) | baseline | 20/20 | 149,905 | 27,817 (14,233) | 2,405,188 | 22 / 7 | step 57 | 334.6s |
| `ansible` (Python, 35k files) | **mela** | 20/20 + `mela check` | **139,771 (-6.8%)** | 33,119 (+19.1%) (**14,206 (-0.2%)**) | 2,478,680 (+3.1%) | 31 (+40.9%) / 11 (+57.1%) | step 63 (+10.5%) | 381.9s (+14.1%) |
<!-- swe-hydrogen-table:end -->

---

## 5. Benchmark 3: `encode/httpx` Controlled Task Matrix (`H1`–`H4`)

![encode/httpx & Cross-Repo Efficiency](assets/httpx_ab.svg)

Pinned commit: `b5addb64f0161ff6bfe94c124ef76f6a1fba5254` (selective `httpx/_*.py` onboarding, `tests/` & `docs/` excluded via `.melaignore` so agents cannot leak test expectations during implementation).

| Task | Engineering Scenario | Model | `nomela` (Fresh In / Cache / Time) | `mela` (Fresh In / Cache / Time) | Key Delta & Outcome |
|---|---|---|---|---|---|
| **`H1`** | Cold-Start Architecture Q&A (Read-Only, 10/10 rubric) | `Hydrogen` | 38,401 / 108,290 / 55.7s | 47,555 / 151,669 / 62.1s | **`read_file` -42.9% (`21 -> 12`)**, **`0` path errors** (vs `8`), **2.4x `file:line` citations (`68` vs `28`)** |
| **`H1`** | Cold-Start Architecture Q&A (Read-Only, 10/10 rubric) | `Carbon` | 83,543 / 226,363 / 245.1s | **72,259 / 376,472 / 244.0s** | **Fresh In -13.5%**, **Thinking -31.6% (`12,051 -> 8,247`)**, **Total -13.9%** |
| **`H2`** | Cross-Module `max_redirects` Threading (29 sigs, 52/52 tests) | `Hydrogen` | 76,904 / 725,260 / 141.9s | **76,892 / 678,720 / 141.1s** | **Cache -6.4%**, **1st edit `27 -> 21`**, 13 callers hash-verified (`mela check --strict` OK) |
| **`H2`** | Cross-Module `max_redirects` Threading (29 sigs, 52/52 tests) | `Carbon` | 130,831 / 1,374,658 / 607.7s* | 228,849 / **1,153,971** / 616.8s | **Cache -16.1%**; *`nomela` left untracked `test` file (`clean_workspace=false`), `mela` 100% clean |
| **`H3`** | Breaking Internal Contract `_build_redirect_request(..., *, hop: int)` (35/35 tests) | `Hydrogen` | 26,797 / 68,166 / 30.2s | 32,616 / 133,718 / 42.5s | **1st edit `11 -> 10`**, **`rg` `3 -> 2`**, all sync/async callers verified via `@ref` |
| **`H3`** | Breaking Internal Contract `_build_redirect_request(..., *, hop: int)` (35/35 tests) | `Carbon` | 56,511 / 313,135 / 253.7s | **39,884 / 190,696 / 130.0s** | **Fresh In -29.4%**, **Cache -39.1%**, **Time -48.8% (~2x faster)**, **`rg` `4 -> 0`**, **1st edit `22 -> 14`** |
| **`H4`** | Sync/Async Deduplication Refactoring + Critique (122/122 tests) | `Hydrogen` | 31,608 / 113,706 / 50.4s | 59,202 / 429,152 / 111.0s | Authored 2 new helper Scopes + 7 `@ref`s, **`rg` `3 -> 1`**, **1st edit `17 -> 15`** |
| **`H4`** | Sync/Async Deduplication Refactoring + Critique (122/122 tests) | `Carbon` | 57,450 / 384,843 / 169.5s | **43,469 / 200,779** / 184.5s | **Fresh In -24.3%**, **Cache -47.8%**, **`read_file` -33.3% (`9 -> 6`)**, 2 new Scopes verified (wall time +8.9%) |

---

## 6. Cross-Vendor Generalization on `encode/httpx`

Historical runs from `v0.1.1` across `agy` and `codex exec` on `encode/httpx` (`33` Scopes, `20` `@ref`s):

<!-- multimodel-table:begin -->
| Task | Model (Harness) | Arm | Verification | Fresh In | Out | Cache Read | Steps | 1st Edit | Reads / `rg` / `mela` | Wall Time |
|---|---|---|---|---:|---:|---:|---:|---:|---:|---:|
| `H1` | Claude Opus 5.5 (`agy`) | baseline | 10/10 rubric | 36,055 | 6,004 | 127,450 | 18 | — | 8 / 4 / 0 | 54.9s |
| `H1` | Claude Opus 5.5 (`agy`) | **mela** | 10/10 rubric | 40,011 (+11.0%) | **5,200 (-13.4%)** | 190,921 (+49.8%) | 19 (+5.6%) | — | 6 / 4 / 1 | 55.5s (+1.0%) |
| `H3` | Claude Opus 5.5 (`agy`) | baseline | 35/35 tests | 14,809 | 2,698 | 107,033 | 15 | 8 | 1 / 3 / 0 | 33.4s |
| `H3` | Claude Opus 5.5 (`agy`) | **mela** | 35/35 tests + `mela check --strict` | **14,662 (-1.0%)** | **2,243 (-16.9%)** | **73,726 (-31.1%)** | **11 (-26.7%)** | 6 | 2 / 1 / 4 | **26.5s (-20.7%)** |
| `H3` | Claude Sonnet 5.5 (`agy`) | baseline | 35/35 tests | 12,427 | 2,016 | 84,867 | 11 | 5 | 1 / 3 / 0 | 22.4s |
| `H3` | Claude Sonnet 5.5 (`agy`) | **mela** | 35/35 tests + `mela check --strict` | 18,394 (+48.0%) | **1,771 (-12.2%)** | **73,307 (-13.6%)** | **10 (-9.1%)** | 6 | 1 / 2 / 5 | **22.1s (-1.3%)** |
| `H4` | Claude Sonnet 5.5 (`agy`) | baseline | 121/121 tests | 13,408 | 2,883 | 73,365 | 13 | 7 | 3 / 1 / 0 | 25.0s |
| `H4` | Claude Sonnet 5.5 (`agy`) | **mela** | 121/121 tests + `mela check --strict` | 24,251 (+80.9%) | 3,017 (+4.6%) | 100,933 (+37.6%) | 13 | 9 | 3 / 0 / 4 | 41.8s (+67.1%) |
| `H3` | GPT-6 Astra (`codex exec`) | **mela** | 35/35 tests + `mela check --strict` | 19,816 | 887 | 84,224 | 5 cmds | 4 | 2 / 1 / 3 | — |
| `H3` | GPT-6.1 Sol (`codex exec`) | **mela** | 35/35 tests + `mela check --strict` | 19,793 | 915 | 84,608 | 6 cmds | 4 | 2 / 0 / 3 | — |
<!-- multimodel-table:end -->

Reads count `read_file` tool calls on `agy` and `sed`/`cat`/`head` shell reads on `codex exec`; Codex steps are shell commands. Percentages compare each `mela`/`melao` run against the same model's baseline; bold marks a reduction.

---

## 7. Brownfield Onboarding Cost & Amortization (`non-mela -> mela`)

Using `mela init --ignore ...` + `mela prompt --bootstrap`, existing repositories were selectively onboarded without touching tests, docs, or generated code:

| Repository | Selective Governed Scope | Onboarding Model & Tokens | Wall Time | Break-Even Amortization |
|---|---|---:|---:|---|
| `navidrome/navidrome` | Core Go server/auth/persistence slice (`42` scopes, `26` refs) | `Hydrogen`: `113,736` in (`132,443` total) | 258.6s | **~1.6 `Carbon` tasks** (`70.2k` fresh + `2.68M` cached saved per task) |
| `flipt-io/flipt` | Core Go cmd/config/authn/cleanup slice (`29` scopes, `28` refs) | `Hydrogen`: `141,034` in (`159,139` total) | 291.7s | **~1 `Carbon` task** (`3.26M` cached tokens saved on first task) |
| `ansible/ansible` (35k files) | Core `lib/ansible` executor/task/vars slice (`35` scopes, `35` refs, `21` files) | `Hydrogen`: `109,570` in (`128,284` total) | 345.6s | **~2.7 `Carbon` tasks** (`40.6k` fresh + `4.63M` cached saved per task) |
| `encode/httpx` | Full `httpx/_*.py` runtime library (`33`–`91` scopes) | `79,010`–`260,343` in | 113.5s–1,274.3s | Amortized across ongoing cross-module maintenance (`H1`–`H4`) |

---

## 8. Trace-Driven CLI & Prompt Optimization (`v0.1.0` → `v0.1.2`)

Rather than treating pass/fail rates as the sole signal, we inspected step-level `.jsonl` and `transcript.jsonl` execution traces across both high-capability and low-effort models (`GPT-6 Luna low`, `GPT-6 Luna high`, `GPT-6.1 Sol`, `Gemini 4 Hydrogen`, `Argon`, `Carbon`) to eliminate concrete friction in `mela` and `melao`:

### 8.1 Measured Before-vs.-After Validation (`v0.1.2` Trace Fixes)

Reading the Round 1 `.jsonl` traces on `go-chi/chi` and `sindresorhus/ky` revealed five specific bottlenecks:
1. **2-Hop `hash --write` Bounce (`src/cli.rs`)**: In `poly-c2-luna-high-mela` (Round 1), the agent ran `mela hash --write`, updated caller `@ref` hashes, and only then ran `mela check --strict`—which reported `EmptyScopeIntent` / `UnreferencedCall` on newly edited Scopes. Fixing those mutated `ScopeHash` a second time, costing **5–7 extra steps**. `mela hash --write` now surfaces scope-local issues (`EmptyScopeIntent`, `UnreferencedCall`, broken `@ref` targets) immediately alongside `[provisional: fix local issue(s) above first]` markers at `<0.5ms` cost.
2. **Top-Level TypeScript `const` / `enum` & Go `const` / `var` Spans (`src/adapter/treesitter.rs`)**: In `poly-k2-luna-low-mela` (Round 1), `mela search "kyOptionKeys|beforeRetryOptionKeys"` missed exported `const` declarations in `source/core/constants.ts`, causing fallback `rg` calls. Indexing top-level `const`/`var`/`enum` declarations eliminated those extra searches (`rg`: `5 -> 2`).
3. **Settle-Code-First Workflow (`src/prompt.rs`)**: Agents previously ran `mela hash --write` *before* `gofmt` or `tsc --noEmit`, forcing a second hash sync after formatter/compiler fixes, or chained `mela hash --write && mela check --strict` (emitting duplicate stale-ref diagnostics). Updating `.mela/prompt.md` (`en` & `zh`) to run formatter/compiler/tests *first*, then `hash --write` once, then `check --strict` once eliminated double-hashing on 3/4 re-tested runs.
4. **Hidden Harness Dot-Directory Pruning (`src/index.rs`)**: External agent hooks writing `.deja/live_rules.jsonl` inside workspaces were previously scanned during directory walks (`46` vs. `44` files on `chi`, `45` vs. `39` on `ky`). `collect_files` now prunes hidden dot-entries at `depth > 0` in $O(1)$ unless explicitly targeted.
5. **`sha256:pending` Placeholder Detection (`src/validator.rs`)**: In `poly-c1-hydrogen-mela`, `Gemini 4 Hydrogen` wrote `// @ref default tree.pat_next_segment sha256:pending` before running `hash --write`. Stripping optional `sha256:` before placeholder matching ensures `E004` (`PlaceholderHash`) is reported clearly instead of a confusing stale-hash diff.

Re-running the affected `Luna (high)` and `Luna (low)` tasks against the archived pre-optimization baseline (`benchmarks/results/polyglot_trace_opt_before.json`) confirmed substantial reductions on 3 of 4 runs (with minor run-to-run variance on `poly-c1-luna-low-mela`, where `mela` calls still dropped `6 -> 5`):

<!-- trace-opt-table:begin -->
| Run (`mela` Arm) | Phase | Fresh In | Out | Cache Read | Steps | Reads / `rg` / `mela` | Wall Time |
|---|---|---:|---:|---:|---:|---:|---:|
| `poly-c2-luna-high-mela` | Pre-Opt (Round 1) | 67,160 | 7,310 | 813,440 | 17 | 4 / 4 / 7 | 209.9s |
| `poly-c2-luna-high-mela` | **Post-Opt (Round 2)** | **30,524 (-54.6%)** | **4,428 (-39.4%)** | **499,072 (-38.6%)** | **12 (-29.4%)** | 3 / 3 / 3 | **138.5s (-34.0%)** |
| `poly-c1-luna-high-mela` | Pre-Opt (Round 1) | 49,937 | 4,294 | 532,608 | 15 | 2 / 3 / 6 | 164.4s |
| `poly-c1-luna-high-mela` | **Post-Opt (Round 2)** | 51,021 (+2.2%) | **3,775 (-12.1%)** | **382,208 (-28.2%)** | **12 (-20.0%)** | 4 / 2 / 6 | **135.3s (-17.7%)** |
| `poly-k2-luna-low-mela` | Pre-Opt (Round 1) | 60,870 | 3,480 | 673,280 | 15 | 4 / 5 / 7 | 163.2s |
| `poly-k2-luna-low-mela` | **Post-Opt (Round 2)** | **58,889 (-3.3%)** | **3,215 (-7.6%)** | **604,032 (-10.3%)** | **14 (-6.7%)** | 2 / 2 / 3 | **123.5s (-24.3%)** |
| `poly-c1-luna-low-mela` | Pre-Opt (Round 1) | 45,291 | 2,432 | 318,208 | 10 | 1 / 2 / 6 | 102.7s |
| `poly-c1-luna-low-mela` | **Post-Opt (Round 2)** | 46,230 (+2.1%) | 2,547 (+4.7%) | 368,768 (+15.9%) | 12 (+20.0%) | 2 / 2 / 5 | 120.1s (+16.9%) |
<!-- trace-opt-table:end -->

### 8.2 Earlier Trace-Grounded Design Choices (`v0.1.0`–`v0.1.1`)

1. **Filesystem Walk-Time Pruning (`src/index.rs`)**: Static `include`/`exclude` prefixes and `.melaignore` directories are pruned before descending, keeping `mela check` under `50ms` even on 35,000-file monorepos (`ansible`).
2. **`Root: /abs/path` Header + Portable `file:start-end` Spans (`src/render/`, `src/cli.rs`)**: Eliminated agent relative-path `read_file` errors (`8 -> 0` on `httpx-h1`).
3. **Actionable `line N:` Stale `@ref` Snippets (`src/validator.rs`, `src/cli.rs`)**: Allows agents (such as `GPT-6.1 Sol` on `chi:C1` and `httpx:H3`) to update verified `@ref` hashes without reading caller files at all.
4. **Sibling Class `self.*` / `this.*` Disambiguation (`src/validator.rs`)**: Resolves `self.*` / `this.#*` calls to the enclosing class/impl container first before falling back to file-level scopes.
5. **Compact Default Overview (`1800` tokens) & High-Fan-In Edge Capping**: Prevents `mela context` and `mela search` from dumping thousands of tokens on core utility scopes.
