# Meta-lang (`mela`) Empirical Benchmarks (`v0.1.1`)

All 38 controlled benchmark evaluations and 5 brownfield onboarding runs documented below are archived with machine-readable telemetry and pass/fail verification grades in [`benchmarks/results/`](../benchmarks/results/). Reproduction scripts live under [`benchmarks/`](../benchmarks/).

---

## 1. Executive Summary

We evaluated **Meta-lang (`mela` `v0.1.0`)** against an unassisted baseline (`nomela`) across **two real-world benchmarks**, **three programming languages** (Python, Go, Go+TypeScript), **six frontier models**, and **two agent harnesses** (`agy` with `Gemini 4 Hydrogen`, `Gemini 4 Carbon`, `Claude Opus 5.5`, `Claude Sonnet 5.5`; and `codex exec` with `GPT-6.1 Sol` and `GPT-6 Astra`):

1. **`SWE-bench Pro V2`** (Scale AI open-source subset, 12 A/B runs across `navidrome/navidrome`, `flipt-io/flipt`, and `ansible/ansible` — 35,000+ files).
2. **`encode/httpx`** (pinned commit `b5addb64f0161ff6bfe94c124ef76f6a1fba5254`, 26 runs across 6 models): Four software engineering tasks spanning Cold-Start Architecture Comprehension (`H1`), 29-signature Cross-Module Parameter Threading (`H2`), Internal Contract Breaking Changes (`H3`), and Sync/Async Deduplication Refactoring (`H4`).

### Headline Findings

| Dimension | Key Empirical Result (`mela` vs. Unassisted Baseline) |
|---|---|
| **Task Correctness & Governance** | **100% pass rate** across all 38 held-out test suites (`26/26` on `httpx`, `12/12` on `SWE-bench Pro V2`), with **100% `mela check --strict` compliance** on every `mela` run across all 6 models (`nomela` left an untracked scratch artifact in `httpx-h2-carb-nomela`). |
| **Cross-Vendor Generalization (`Claude 5.5` & `Codex GPT-6`)** | On `Claude Opus 5.5` (`H3`), `mela` cut **cached context by -31.1%**, **output tokens by -16.9%**, **steps by -26.7% (`15 -> 11`)**, and **wall time by -20.7% (`33.4s -> 26.5s`)**. On `codex exec`, both `GPT-6.1 Sol` and `GPT-6 Astra` completed `H3` + `mela check --strict` in **only 5–6 shell commands** (`<920` output tokens). Not every run is cheaper: on `H4` refactoring, `Claude Sonnet 5.5` spent **+37.6% cached context and +67% wall time** with `mela` because it also authored 2 new helper Scopes and 3 `@ref`s, which the baseline never had to maintain. |
| **SWE-bench Pro V2 (`Carbon`)** | Across all 3 repositories (`navidrome`, `flipt`, `ansible`), `mela` reduced **cumulative cached context tokens by -35.5% (`-10.57M` tokens: `29.78M -> 19.21M`)**, saved **631 seconds (`-13.6%`)** of wall-clock runtime, and reached its **first code edit earlier in 3/3 repos** (including **`218 -> 116` steps [-46.8%]** on 35k-file `ansible` and **`-30.9%` fresh input tokens / `-34.8%` runtime** on `navidrome`). |
| **SWE-bench Pro V2 (`Hydrogen`)** | Cut `flipt` wall-clock runtime by **-33.1% (`377.1s -> 252.4s`)** with **-50.0% `read_file` calls (`18 -> 9`)**, reduced `navidrome` thinking tokens by **-34.7%**, and cut `ansible` fresh input tokens by **-6.8%**. |
| **Contract Change & Refactoring (`httpx` `H3` & `H4`, `Carbon`)** | On internal contract modification (`H3`), `mela` cut **fresh input tokens by -29.4%**, **cached context by -39.1%**, **wall-clock time by -48.8% (`253.7s -> 130.0s`)**, and **`rg` calls to `0`**. On refactoring (`H4`), `mela` cut **fresh input tokens by -24.3%**, **cached context by -47.8%**, and **`read_file` calls by -33.3%**. |
| **Cold-Start Precision (`httpx` `H1`)** | On `Hydrogen`, `mela` reduced `read_file` calls by **-42.9% (`21 -> 12`)**, eliminated relative-path tool errors (`8 -> 0`), and cited **2.4x more exact `file:line` anchors (`68` vs `28`)**. On `Carbon`, `mela` reduced **fresh input tokens by -13.5%**, **thinking tokens by -31.6%**, and **total tokens by -13.9%**. |

---

## 2. Benchmark 1: `SWE-bench Pro V2` (Multi-Language Real-World Issues)

![SWE-bench Pro V2 Carbon Benchmark](assets/swebench_carbon.svg)

Dataset: [`scaleapi/SWE-bench_Pro-os`](https://github.com/scaleapi/SWE-bench_Pro-os) (`benchmarks/swebench_pro_v2/manifest.json`), graded strictly against official `fail_to_pass` + `pass_to_pass` suites.

### 2.1 `Carbon` (`gemini-4-carbon-medium`) — Deep Reasoning Model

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

### 2.2 `Hydrogen` (`gemini-4-hydrogen-medium`) — Fast Production Model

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

## 3. Benchmark 2: `encode/httpx` Controlled Task Matrix (`H1`–`H4`)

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

## 4. Cross-Vendor & Cross-Harness Generalization (`Claude 5.5` & `Codex GPT-6`)

To verify that `mela` generalizes cleanly across model families and agent harnesses without vendor-specific tuning, we ran an independent brownfield onboarding of `encode/httpx` (`b5addb64f0`) using `Claude Sonnet 5.5` (`33` Scopes, `20` `@ref`s, `0` warnings under both `mela check --strict` and `melao check --strict`), followed by controlled runs across **`Claude Opus 5.5`** and **`Claude Sonnet 5.5`** (`agy`), plus **`GPT-6.1 Sol`** and **`GPT-6 Astra`** (`codex exec`):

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

Reads count `read_file` tool calls on `agy` and `sed`/`cat`/`head` shell reads on `codex exec`; Codex steps are shell commands. Percentages compare each `mela` run against the same model's baseline; bold marks a reduction.

> **Zero-Waste Shell Workflow on `Codex GPT-6`**: Both `GPT-6.1 Sol` and `GPT-6 Astra` immediately ran `mela search "_build_redirect_request|_send_handling_redirects"`, read only the exact ~150 target lines (`480-525`, `1000-1055`, `1750-1802`) out of the 2,000-line `httpx/_client.py`, applied the edit + `mela hash --write`, updated the 3 stale `@ref` lines directly from `mela`'s printed `line N:` snippets without re-reading the file, and passed `mela check --strict` + `pytest` in **5–6 total commands**.

---

## 5. Brownfield Onboarding Cost & Amortization (`non-mela -> mela`)

Using `mela init --ignore ...` + `mela prompt --bootstrap`, existing repositories were selectively onboarded without touching tests, docs, or generated code:

| Repository | Selective Governed Scope | Onboarding Model & Tokens | Wall Time | Break-Even Amortization |
|---|---|---:|---:|---|
| `navidrome/navidrome` | Core Go server/auth/persistence slice (`42` scopes, `26` refs) | `Hydrogen`: `113,736` in (`132,443` total) | 258.6s | **~1.6 `Carbon` tasks** (`70.2k` fresh + `2.68M` cached saved per task) |
| `flipt-io/flipt` | Core Go cmd/config/authn/cleanup slice (`29` scopes, `28` refs) | `Hydrogen`: `141,034` in (`159,139` total) | 291.7s | **~1 `Carbon` task** (`3.26M` cached tokens saved on first task) |
| `ansible/ansible` (35k files) | Core `lib/ansible` executor/task/vars slice (`35` scopes, `35` refs, `21` files) | `Hydrogen`: `109,570` in (`128,284` total) | 345.6s | **~2.7 `Carbon` tasks** (`40.6k` fresh + `4.63M` cached saved per task) |
| `encode/httpx` | Full `httpx/_*.py` runtime library (`Sonnet 5.5`: `33` scopes / `20` refs; `Hydrogen`: `91` scopes / `218` refs) | `Sonnet 5.5`: **`79,010` in** / `Hydrogen`: `260,343` in | **113.5s** / 1,274.3s | Amortized across ongoing cross-module maintenance (`H1`–`H4`) |

---

## 6. CLI Design Decisions Grounded in Agent Traces

Inspecting step-level `transcript.jsonl` trajectories informed six core CLI design choices in `mela` `v0.1.0`:

1. **Filesystem Walk-Time Pruning (`src/index.rs`)**: Static `include`/`exclude` prefixes and `.melaignore` directories are pruned before descending, keeping `mela check` under `50ms` even on 35,000-file monorepos (`ansible`).
2. **`Root: /abs/path` Header + Portable `file:start-end` Spans (`src/render/`, `src/cli.rs`)**: Every `mela graph` (`-i` expands Intent + edge rationale), `context`, `search`, and `inspect` output prints the absolute repository root once while keeping every Scope/reference span portable (`file:start-end`), eliminating agent relative-path `read_file` errors (`8 -> 0` on `httpx-h1`).
3. **Actionable `line N:` Stale `@ref` Snippets (`src/validator.rs`, `src/cli.rs`)**: `mela hash --write` rebuilds line indices after inserting missing `@hash` headers and emits the exact post-write `@ref` line (`line 64: # @ref default ...`), allowing agents to update verified `@ref` hashes without redundant `read_file` round-trips.
4. **Sibling Class `self.*` / `this.*` Disambiguation (`src/validator.rs`)**: Scoped methods inside sibling classes in the same file (such as `Client.send` vs `AsyncClient.send` in `httpx/_client.py`) resolve `self.*` calls to the enclosing AST class/impl container first before falling back to inherited file-level targets, preventing false ambiguity diagnostics under `mela check --strict`.
5. **Regex Alternation & Untracked AST Symbol Search (`src/cli.rs`)**: Agents naturally query `mela search "foo|bar|_helper"`; supporting regex alternation and untracked AST symbols eliminates wasted fallback `rg` invocations (`H3` on `Carbon`: `4 -> 0`; `H4` on `Sonnet 5.5`: `1 -> 0`; `GPT-6.1 Sol` finished `H3` with `0` `rg` calls).
6. **Compact Default Overview (`1800` tokens) & High-Fan-In Edge Capping**: Prevents `mela context` and `mela search` from dumping thousands of tokens on core utility scopes.
