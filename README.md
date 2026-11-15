# Meta-lang (`mela` / `melao`)

[![License: Apache-2.0](https://img.shields.io/badge/License-Apache_2.0-blue.svg)](LICENSE)
[![Version](https://img.shields.io/badge/CLI-v0.1.0-0f766e.svg)](CHANGELOG.md)
[![Specs](https://img.shields.io/badge/Specs-annotation_0.1_%7C_data_0.1-4f46e5.svg)](docs/DATA_SPEC.md)

**Meta-lang** (`mela` & `melao`) is an AI-native, language-agnostic code intent and dependency tracking CLI written in Rust.

It pairs **concise, comment-embedded design intent (`Intent`)** with **deterministic, non-cascading local hashes (`ScopeHash`)** so AI agents and engineers can navigate unfamiliar codebases surgically, verify cross-module contract changes without silent breakage, and adopt governance incrementally on existing repositories—with zero compilers, zero background daemons, and zero comment bloat.

---

## Why Meta-lang? (Empirical Benchmark Highlights)

Evaluated across **29 controlled A/B runs** on [`encode/httpx`](https://github.com/encode/httpx) (`H1`–`H4`) and [`SWE-bench Pro V2`](https://github.com/scaleapi/SWE-bench_Pro-os) (`navidrome`, `flipt`, and 35k-file `ansible`) across `Hydrogen` and `Carbon` models (full report & raw telemetry in [`docs/BENCHMARKS.md`](docs/BENCHMARKS.md) and [`benchmarks/`](benchmarks/)):

| Benchmark / Scenario | Key Verified Result (`mela` vs. unassisted `nomela`) |
|---|---|
| **SWE-bench Pro V2 (`Carbon`, 3 repos)** | **100% official test pass**, **-35.5% cached context tokens (`-10.57M` tokens)**, **-631s faster wall-clock time**, and earlier first edit in **3/3 repos** (including **`218 -> 116` steps [-46.8%]** on 35k-file `ansible` and **-30.9% fresh input / -34.8% time** on `navidrome`). |
| **`httpx` Breaking Internal Contract (`H3`, `Carbon`)** | **-29.4% fresh input tokens**, **-39.1% cached tokens**, **-48.8% wall-clock time (`253.7s -> 130.0s`)**, **`0` `rg` calls**, and 100% caller verification via `@ref`. |
| **`httpx` Sync/Async Refactoring (`H4`, `Carbon`)** | **-24.3% fresh input tokens**, **-47.8% cached tokens**, **-33.3% `read_file` calls**, `122/122` `pytest` pass + `mela check --strict` zero warnings. |
| **`httpx` Cold-Start Comprehension (`H1`)** | `Hydrogen`: **-42.9% `read_file` calls (`21 -> 12`)**, **`0` path errors** (vs. `8`), **2.4x exact `file:line` citations (`68` vs. `28`)**. `Carbon`: **-31.6% thinking tokens**, **-13.9% total tokens**. |

---

## Architecture & Core Design

```mermaid
flowchart LR
  subgraph Specs["High-Level Specs (Markdown)"]
    S["DESIGN.md\n@scope.begin spec.auth"]
  end
  subgraph Code["Source Files (Rust / Python / Go / TS / JS / Any)"]
    B["Leaf Scope (auth.verify)\n@hash sha256:2aeca1..."]
    A["Caller Scope (api.profile)\n@ref default auth.verify sha256:2aeca1..."]
  end
  subgraph Engine["Zero-Daemon CLI (mela / melao)"]
    H["mela hash --write\n(Updates Scope @hash ONLY)"]
    C["mela check / context / search / graph\n(Flags stale @ref + emits line N: snippets)"]
  end
  A -. "@implements" .-> S
  B -. "@implements" .-> S
  A == "@ref (AI-verified)" ==> B
  H --> B
  H --> A
  C --> Code
```

### Key Properties

1. **Minimalist Comments, Zero Version Clutter**: Source comments carry **only** concise `Intent` (1–3 short lines of non-obvious *why*/invariants) and `@scope` / `@hash` / `@ref` directives (`@ref default <target> <hash>` when self-evident). **Version numbers never appear in source comments.**
2. **Three-Axis Decoupled Versioning (Inside `.mela/config.toml`)**:
   - `cli = "0.1.0"` (Software binary version)
   - `annotation_spec = "0.1"` ([`docs/ANNOTATION_SPEC.md`](docs/ANNOTATION_SPEC.md) — pins comment syntax & `ScopeHash` normalization so CLI upgrades never invalidate existing hashes)
   - `data_spec = "0.1"` ([`docs/DATA_SPEC.md`](docs/DATA_SPEC.md) — pins `.mela/` config, cache, and `--format json` schemas)
3. **Strict Authority Split (`Tool` vs. `AI`)**:
   - `mela hash --write` deterministically computes and writes **Scope `@hash`** declarations.
   - **Reference Hashes** (`@ref` / `@implements`) are **never** silently rewritten by `mela`—authors/agents update them explicitly after verifying upstream changes.
4. **Cascade-Free & Cycle-Safe**:
   - Updating only a Reference Hash inside caller `B` **never** changes `B`'s own `ScopeHash`, preventing `A -> B -> C` hash cascades and allowing mutual recursion (`A <-> B`, grouped via Tarjan SCCs) to converge in one pass.
5. **Dual Binaries (`mela` & `melao`)**:
   - `mela`: Universal comment scanner + **Tree-sitter** AST adapters (`rust`, `python`, `go`, `typescript`, `javascript`) + Markdown specs + lockfile verification (`Cargo.lock`, `pyproject.toml`, `go.mod`, `package.json`).
   - `melao`: Pure language-agnostic `--zero` preset working across **any** language with `#`, `//`, `--`, `/* ... */`, or `<!-- ... -->` comments.

---

## Installation

```bash
cargo build --release
# Produces:
#   target/release/mela
#   target/release/melao

# Or install into ~/.cargo/bin:
cargo install --path .
```

---

## Quick Start

### A. Greenfield Project (`0 -> 1`)

```bash
mela init                     # Generates .mela/config.toml, .mela/prompt.md, .mela/bootstrap.md
mela prompt                   # Print steady-state AI collaboration prompt
```

Minimal annotation example:

```python
# @scope auth.verify_token
# @hash sha256:2aeca1a670dee1ca
# @implements spec.auth sha256:9b28d374e1475558
# @ref default pyjwt@2.9.0
# Verify bearer token HMAC-SHA256 signature and `exp` claim before returning subject ID.
def verify_token(token: str, secret: str) -> str:
    claims = jwt.decode(token, secret, algorithms=["HS256"])
    return claims["sub"]

# @scope api.get_profile
# @hash sha256:e743a539c18f2caf
# @ref auth.verify_token sha256:2aeca1a670dee1ca : Enforce auth contract prior to storage read
# @ref default storage.load_profile sha256:12a86e4e16d5e778
# Return caller's profile record from backing store.
def get_profile(token: str, secret: str) -> dict:
    user_id = verify_token(token, secret)
    return load_profile(user_id)
```

### B. Existing (Brownfield) Repository (`non-mela -> mela`)

Adopt `mela` selectively on core modules while ignoring tests, docs, or legacy directories:

```bash
mela init --ignore tests/ --ignore docs/ --ignore vendor/
mela status --untracked       # Discover candidate public AST symbols in leaf-first order
mela prompt --bootstrap       # Print step-by-step incremental onboarding prompt
```

Single-file and single-symbol exemptions are also supported via `@scope.ignore-file` and `@scope.ignore`.

---

## Everyday CLI Workflow & Visualization

`meta-lang` is **self-hosted** (governed by [`DESIGN.md`](DESIGN.md) and `.mela/`). Try running `mela` directly on this repository:

```bash
# 1. Governance health, spec versions, and sync summary
mela status

# 2. Compact token-budgeted architecture overview & reverse impact query
mela context
mela context core.hash --reverse

# 3. Surgical regex / OR-alternation search across Scopes & untracked AST symbols
mela search "ScopeHash|validate_project"

# 4. Update Scope @hash declarations and inspect exact `line N:` stale @ref callers
mela hash --write
mela check --strict

# 5. Export architecture graphs for native ecosystem renderers
mela graph                                    # Styled terminal tree
mela graph --format mermaid -o arch.mmd       # Clustered Mermaid flowchart (GitHub / Gitea / IDE / Obsidian)
mela graph --format dot -o arch.dot           # Graphviz DOT (`dot -Tsvg arch.dot -o arch.svg`)
mela graph -o ARCHITECTURE.md                 # Full Markdown Architecture Atlas (Mermaid + tables + alerts)
mela graph --format json -o arch.json         # Machine-readable JSON for Cytoscape / custom tooling
```

---

## Documentation & Repository Guide

- [`DESIGN.md`](DESIGN.md) — Self-hosted high-level architecture & hash invariants of `meta-lang`
- [`docs/ANNOTATION_SPEC.md`](docs/ANNOTATION_SPEC.md) — **Annotation & Hash Specification (`v0.1`)**
- [`docs/DATA_SPEC.md`](docs/DATA_SPEC.md) — **`.mela/` Workspace Data & Version Decoupling Specification (`v0.1`)**
- [`docs/SPEC.md`](docs/SPEC.md) — End-to-end system design reference
- [`docs/BENCHMARKS.md`](docs/BENCHMARKS.md) — Empirical `httpx` & `SWE-bench Pro V2` A/B benchmark study
- [`benchmarks/`](benchmarks/) — Reproducible verification harnesses and raw JSON telemetry
- [`examples/auth_service/`](examples/auth_service/) — Self-contained Spec-to-Code example project
- [`CONTRIBUTING.md`](CONTRIBUTING.md) — Collaborator guide, crate map, and pre-PR checklist
- [`CHANGELOG.md`](CHANGELOG.md) — Release history (`v0.1.0`)

## License

Licensed under the [Apache License, Version 2.0](LICENSE).
