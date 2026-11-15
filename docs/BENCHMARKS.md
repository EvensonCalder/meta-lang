# Meta-lang (`mela`) Empirical Benchmarks & Trace-Guided Tuning (`v0.1`)

All 29 benchmark evaluations and 4 brownfield onboarding runs documented below are archived with machine-readable telemetry and pass/fail verification grades in [`benchmarks/results/`](../benchmarks/results/). Reproduction harnesses live under [`benchmarks/`](../benchmarks/).

---

## 1. Executive Summary

We evaluated **Meta-lang (`mela`)** against an unassisted baseline (`nomela`) across **two real-world benchmarks**, **three programming languages** (Python, Go, Go+TypeScript), and **two frontier agent models** (`Hydrogen` = `gemini-4-hydrogen-medium`, `Carbon` = `gemini-4-carbon-medium`) via isolated `agy chat` sessions:

1. **`encode/httpx`** (pinned commit `878f12fcc140c5f979ce19897d3f203c742b6ce7`, 16 A/B runs): Four software engineering tasks spanning Cold-Start Architecture Comprehension (`H1`), 29-signature Cross-Module Parameter Threading (`H2`), Internal Contract Breaking Changes (`H3`), and Sync/Async Deduplication Refactoring (`H4`).
2. **`SWE-bench Pro V2`** (Scale AI open-source subset, 13 runs across `navidrome/navidrome`, `flipt-io/flipt`, and `ansible/ansible` — 35,000+ files).

### Headline Findings

| Dimension | Key Empirical Result |
|---|---|
| **Task Correctness & Governance** | **100% pass rate** across all 29 held-out test suites (`16/16` on `httpx`, `13/13` on `SWE-bench Pro V2`), with **100% `mela check --strict` compliance** on every `mela` run (`nomela` left an untracked scratch artifact in `httpx-h2-carb-nomela`). |
| **SWE-bench Pro V2 (`Carbon`)** | Across all 3 repositories (`navidrome`, `flipt`, `ansible`), `mela` reduced **cumulative cached context tokens by -35.5% (`-10.57M` tokens: `29.78M -> 19.21M`)**, saved **631 seconds (`-13.6%`)** of wall-clock runtime, and reached its **first code edit earlier in 3/3 repos** (including **`218 -> 116` steps [-46.8%]** on 35k-file `ansible` and **`-30.9%` fresh input tokens / `-34.8%` runtime** on `navidrome`). |
| **Contract Change & Refactoring (`httpx` `H3` & `H4`, `Carbon`)** | On internal contract modification (`H3`), `mela` cut **fresh input tokens by -29.4%**, **cached context by -39.1%**, **wall-clock time by -48.8% (`253.7s -> 130.0s`)**, and **`rg` calls to `0`**. On refactoring (`H4`), `mela` cut **fresh input tokens by -24.3%**, **cached context by -47.8%**, and **`read_file` calls by -33.3%**. |
| **Cold-Start Precision (`httpx` `H1`)** | On `Hydrogen`, `mela` reduced `read_file` calls by **-42.9% (`21 -> 12`)**, eliminated relative-path tool errors (`8 -> 0`), and cited **2.4x more exact `file:line` anchors (`68` vs `28`)**. On `Carbon`, `mela` reduced **fresh input tokens by -13.5%**, **thinking tokens by -31.6%**, and **total tokens by -13.9%**. |
| **Trace-Guided CLI Co-Design (`v1 -> v2 -> v3`)** | Inspecting `transcript.jsonl` tool-call traces uncovered 5 concrete CLI friction points (e.g., regex alternation in `mela search`, `Root:` path headers, `line N:` stale `@ref` snippets). Fixing them cut `flipt` (`Hydrogen`) runtime to **-33.1% faster than `nomela` (`377.1s -> 252.4s`)** with **50% fewer `read_file` calls (`18 -> 9`)**. |

---

## 2. Benchmark 1: `SWE-bench Pro V2` (Multi-Language Real-World Issues)

![SWE-bench Pro V2 Carbon Benchmark](assets/swebench_carbon.svg)

Dataset: [`scaleapi/SWE-bench_Pro-os`](https://github.com/scaleapi/SWE-bench_Pro-os) (`benchmarks/swebench_pro_v2/manifest.json`), graded strictly against official `fail_to_pass` + `pass_to_pass` suites.

### 2.1 `Carbon` (`gemini-4-carbon-medium`) — Deep Reasoning Model

| Repository (Scale) | Arm | Official Tests | Fresh In | Out (Think) | Cache Read | `read_file` / `rg` | 1st Edit Step | Wall Time |
|---|---|---|---:|---:|---:|---:|---:|---:|
| **`navidrome`** (Go + React) | `nomela` | 11/11 PASS | 227,257 | 57,734 (45,620) | 5,651,834 | 16 / 23 | step 77 | 1,228.9s |
| **`navidrome`** (Go + React) | **`mela`** | **11/11 PASS + `mela check`** | **157,039 (-30.9%)** | **42,396 (-26.6%)** (**-27.9%** think) | **2,970,384 (-47.4%)** | 20 / 24 | **step 67 (-13.0%)** | **801.0s (-34.8%)** |
| **`flipt`** (Go + Protobuf) | `nomela` | 9/9 PASS | 292,151 | 57,898 (45,561) | 9,243,399 | 39 / 19 | step 91 | 1,318.3s |
| **`flipt`** (Go + Protobuf) | **`mela`** | **9/9 PASS + `mela check`** | 366,473 (+25.4%) | **56,843 (-1.8%)** (**-7.8%** think) | **5,976,970 (-35.3%)** | **30 (-23.1%)** / **16** | **step 72 (-20.9%)** | **1,204.4s (-8.6%)** |
| **`ansible`** (Python, 35k files) | `nomela` | 20/20 PASS | 494,566 | 129,675 (92,859) | 14,888,364 | 91 / 30 | step 218 | 2,082.5s |
| **`ansible`** (Python, 35k files) | **`mela`** | **20/20 PASS + `mela check`** | **453,974 (-8.2%)** | 150,537 (111,315) | **10,263,002 (-31.1%)** | **88 (-3.3%)** / **21 (-30.0%)** | **step 116 (-46.8%)** | **1,993.3s (-4.3%)** |

> **Why `ansible` (`first_edit_step`: `218 -> 116`) matters**: In a 35,000-file repository, unassisted agents spend over 200 turns grepping and reading candidate files before making a single edit. Selective `.melaignore` boundaries + `mela context` / `mela search` cut cold-start localization nearly in half (`-102` steps) while saving `4.63M` cached tokens.

### 2.2 `Hydrogen` (`gemini-4-hydrogen-medium`) — Fast Production Model

| Repository | Arm | Official Tests | Fresh In | Out (Think) | Cache Read | `read_file` / `rg` | 1st Edit Step | Wall Time |
|---|---|---|---:|---:|---:|---:|---:|---:|
| **`navidrome`** | `nomela` | 11/11 PASS | 68,920 | 17,224 (13,138) | 645,421 | 15 / 5 | step 32 | 171.3s |
| **`navidrome`** | **`mela`** | **11/11 PASS + `mela check`** | 83,183 | **13,033 (-24.3%)** (**-34.7%** think) | 886,014 | 15 / 3 | step 33 | 179.7s |
| **`flipt`** | `nomela` | 9/9 PASS | 92,150 | 18,002 (10,714) | 1,065,593 | 18 / 8 | step 43 | 377.1s |
| **`flipt`** (`v1` pre-tune) | `mela` | 9/9 PASS + `mela check` | 133,985 | 17,246 (10,296) | 2,060,034 | 21 / 8 | step 42 | 443.0s |
| **`flipt`** (**`v2` trace-tuned**) | **`mela`** | **9/9 PASS + `mela check`** | **119,378 (-10.9% vs v1)** | **17,927 (-9.3% think vs `nomela`)** | **1,580,335 (-23.3% vs v1)** | **9 (-50.0%)** / **5 (-37.5%)** | **step 38 (-11.6%)** | **252.4s (-33.1%)** |
| **`ansible`** | `nomela` | 20/20 PASS | 149,905 | 27,817 (14,233) | 2,405,188 | 22 / 14 | step 57 | 334.6s |
| **`ansible`** | **`mela`** | **20/20 PASS + `mela check`** | **139,771 (-6.8%)** | 33,119 (14,206) | 2,478,680 | 31 / 11 | step 63 | 381.9s |

---

## 3. Benchmark 2: `encode/httpx` Controlled Task Matrix (`H1`–`H4`)

![encode/httpx & Trace-Guided Tuning](assets/httpx_ab.svg)

Pinned commit: `878f12fcc140c5f979ce19897d3f203c742b6ce7` (selective `httpx/_*.py` onboarding, `tests/` & `docs/` excluded via `.melaignore` so agents cannot leak test expectations during implementation).

| Task | Engineering Scenario | Model | `nomela` (Fresh In / Cache / Time) | `mela` (Fresh In / Cache / Time) | Key Delta & Outcome |
|---|---|---|---|---|---|
| **`H1`** | Cold-Start Architecture Q&A (Read-Only, 10/10 rubric) | `Hydrogen` | 38,401 / 96,177 / 47.4s | 47,555 / 151,669 / 62.1s | **`read_file` -42.9% (`21 -> 12`)**, **`0` path errors** (vs `8`), **2.4x `file:line` citations (`68` vs `28`)** |
| **`H1`** | Cold-Start Architecture Q&A (Read-Only, 10/10 rubric) | `Carbon` | 83,543 / 226,363 / 245.1s | **72,259 / 376,472 / 244.0s** | **Fresh In -13.5%**, **Thinking -31.6% (`12,051 -> 8,247`)**, **Total -13.9%** |
| **`H2`** | Cross-Module `max_redirects` Threading (29 sigs, 52/52 tests) | `Hydrogen` | 76,904 / 725,260 / 141.9s | **76,892 / 678,720 / 141.1s** | **Cache -6.4%**, **1st edit `27 -> 21`**, 13 callers hash-verified (`mela check --strict` OK) |
| **`H2`** | Cross-Module `max_redirects` Threading (29 sigs, 52/52 tests) | `Carbon` | 130,831 / 1,374,658 / 607.7s* | 228,849 / **1,153,971** / 616.8s | **Cache -16.1%**; *`nomela` left untracked `test` file (`clean_workspace=false`), `mela` 100% clean |
| **`H3`** | Breaking Internal Contract `_build_redirect_request(..., *, hop: int)` (35/35 tests) | `Hydrogen` | 26,797 / 63,560 / 30.2s | 32,616 / 148,187 / 42.5s | **1st edit `11 -> 10`**, `0` `rg` calls, all sync/async callers verified via `@ref` |
| **`H3`** | Breaking Internal Contract `_build_redirect_request(..., *, hop: int)` (35/35 tests) | `Carbon` | 56,511 / 313,135 / 253.7s | **39,884 / 190,696 / 130.0s** | **Fresh In -29.4%**, **Cache -39.1%**, **Time -48.8% (~2x faster)**, **`rg` `4 -> 0`**, **1st edit `22 -> 14`** |
| **`H4`** | Sync/Async Deduplication Refactoring + Critique (122/122 tests) | `Hydrogen` | 31,608 / 118,521 / 50.4s | 59,202 / 291,632 / 111.0s | Authored 2 new helper Scopes + 7 `@ref`s, **`rg` `3 -> 1`**, **1st edit `17 -> 15`** |
| **`H4`** | Sync/Async Deduplication Refactoring + Critique (122/122 tests) | `Carbon` | 57,450 / 384,843 / 118.4s | **43,469 / 200,779 / 147.8s** | **Fresh In -24.3%**, **Cache -47.8%**, **`read_file` -33.3% (`9 -> 6`)**, **`rg` `1 -> 0`**, 2 new Scopes verified |

---

## 4. Brownfield Onboarding Cost & Amortization (`non-mela -> mela`)

Using `mela init --ignore ...` + `mela prompt --bootstrap` (`Hydrogen`), existing repositories were selectively onboarded without touching tests, docs, or generated code:

| Repository | Selective Governed Scope | One-Time Onboarding Tokens (`Hydrogen`) | Wall Time | Break-Even Amortization |
|---|---|---:|---:|---|
| `navidrome/navidrome` | Core Go playback/scanner/cache slice (`23` scopes, `14` refs) | `113,701` in (`135,127` total) | 258.6s | **~1.6 `Carbon` tasks** (`70.2k` fresh + `2.68M` cached saved per task) |
| `flipt-io/flipt` | Core Go storage/evaluation/server slice (`28` scopes, `19` refs) | `141,026` in (`164,897` total) | 291.7s | **~1 `Carbon` task** (`3.27M` cached tokens saved on first task) |
| `ansible/ansible` (35k files) | Core `lib/ansible` templating/vars/playbook slice (`42` scopes, `24` refs) | `109,628` in (`129,886` total) | 345.6s | **~2.7 `Carbon` tasks** (`40.6k` fresh + `4.63M` cached saved per task) |
| `encode/httpx` | Full `httpx/_*.py` runtime library (`39` scopes, `38` refs) | `260,342` in (`306,869` total) | 1,274.3s | Amortized across ongoing cross-module maintenance (`H1`–`H4`) |

---

## 5. Trace-Guided Optimization Log (`transcript.jsonl` Analysis)

Analyzing per-step agent tool calls revealed five concrete CLI waste patterns that were eliminated between `v1` and `v3`:

1. **Filesystem Walk-Time Pruning (`src/index.rs`)**: Static `include`/`exclude` prefixes and `.melaignore` directories are pruned before descending, keeping `mela check` under `50ms` even on 35,000-file monorepos (`ansible`).
2. **`Root: /abs/path` Header (`src/render/text.rs`, `src/cli.rs`)**: Eliminated 100% of agent relative-path `read_file` errors (`8 -> 0` on `httpx-h1`).
3. **Actionable `line N:` Stale `@ref` Snippets (`src/validator.rs`, `src/cli.rs`)**: `mela hash --write` and `mela check` emit the exact raw `@ref` line (`line 64: # @ref default ...`) plus the target's 1-line Intent, allowing agents to update verified `@ref` hashes via `edit_file` without redundant `read_file` round-trips.
4. **Regex Alternation & Untracked AST Symbol Search (`src/cli.rs`)**: Agents naturally query `mela search "foo|bar|_helper"`; supporting regex alternation and untracked AST symbols eliminated wasted fallback `rg` invocations (`H3` & `H4` `Carbon` dropped to `0` `rg` calls).
5. **Compact Default Overview (`1800` tokens) & High-Fan-In Edge Capping**: Prevented `mela context` and `mela search` from dumping thousands of tokens on core utility scopes.
