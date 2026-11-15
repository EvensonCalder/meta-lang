# Meta-lang (`mela` / `melao`)

[![License: Apache-2.0](https://img.shields.io/badge/License-Apache_2.0-blue.svg)](LICENSE)
[![Spec](https://img.shields.io/badge/Spec-0.1-2563eb.svg)](docs/SPEC.md)
[![CLI](https://img.shields.io/badge/CLI-v0.1.2-0f766e.svg)](CHANGELOG.md)

**Meta-lang** is an AI-native, language-agnostic **code annotation specification and architecture context system** that helps AI coding agents and engineers preserve **design intent** and track **cross-module dependency contracts** directly inside ordinary source comments—paired with fast, near-zero-overhead companion tools (`mela` and `melao`) for deterministic verification and graph queries.

---

## Why Meta-lang Exists

Source code records *what* executes today, not *why* a boundary was drawn or *which* hidden invariants callers rely on. As a repository grows—or when an AI agent enters a codebase cold—two failure modes appear repeatedly:

1. **Expensive Cold-Start Exploration**: Agents burn tens of thousands of tokens running broad searches and reading thousand-line files just to reconstruct module boundaries and call chains.
2. **Silent Contract Drift**: When an internal helper changes its edge-case behavior, callers keep compiling until subtle assumptions break at runtime.

Meta-lang addresses both problems without introducing a custom language, background daemon, or external database. Every governed unit (**Scope**) carries a brief, high-signal comment explaining its non-obvious intent alongside a deterministic content hash (`@hash`). Whenever another unit depends on it (**Reference**), it records the target's hash (`@ref`).

The division of labor between the companion tools (`mela` / `melao`) and the author (human or AI) is strict by design:
- **Companion tools handle mechanics**: `mela hash --write` computes normalized `ScopeHash` values automatically, and `mela check` pinpoints any caller whose `@ref` now points to an older upstream behavior.
- **Authors own semantics**: `mela` **never** silently rewrites `@ref` hashes. Updating a Reference Hash inside caller `B` requires reviewing compatibility—and crucially, doing so **never** changes `B`'s own `ScopeHash`, so updates never cascade needlessly across `A -> B -> C` or diverge on cyclic dependencies.

---

## What It Looks Like

Annotations live in standard comments (`#`, `//`, `--`, `/* ... */`, `<!-- ... -->`), contain zero tool-version tags, and collapse to a single `@ref default` line whenever a call's purpose is self-evident:

```python
# @scope auth.verify_token
# @hash sha256:2aeca1a670dee1ca
# @implements spec.auth sha256:9b28d374e1475558
# Verify HMAC-SHA256 signature and `exp` claim before returning the caller's subject ID.
def verify_token(token: str, secret: str) -> str:
    claims = jwt.decode(token, secret, algorithms=["HS256"])
    return claims["sub"]

# @scope api.get_profile
# @hash sha256:e743a539c18f2caf
# @ref auth.verify_token sha256:2aeca1a670dee1ca : Enforce auth contract before touching user storage
# @ref default storage.load_profile sha256:12a86e4e16d5e778
# Return the authenticated caller's profile record.
def get_profile(token: str, secret: str) -> dict:
    return load_profile(verify_token(token, secret))
```

Meta-lang's companion tooling ships as two binaries from the same crate, reflecting an explicit **accuracy-vs.-overhead trade-off**:

- **`melao` (Near-Zero Extra Overhead)**: Runs in pure language-agnostic lexical mode across *any* language with comments (and can be built without C grammars via `cargo build --release --no-default-features --bin melao`). It delivers deterministic `ScopeHash` calculation, stale `@ref` propagation, and architecture graph queries with virtually zero parsing overhead.
- **`mela` (Lightweight Syntax Adaptation, Never a Compiler)**: Adds fast single-pass Tree-sitter adapters (`Rust`, `Python`, `Go`, `TypeScript`, `JavaScript`, plus Markdown specs) for declaration spans, inner-symbol `mela search` indexing, and high-confidence call hints—without attempting expensive compiler-grade type inference.
- **Zero Graph Pollution**: Meta-lang serves humans and AI agents who already understand semantics. `mela check --strict` strictly enforces **deterministic contract integrity** (stale `@ref`/`@implements` hashes, modified Scope bodies, missing targets) while keeping heuristic call hints (`UnreferencedCall`) as **non-blocking warnings** by default and supporting fine-grained `@ref.ignore <symbol> : <reason>` opt-outs—so false positives never force fake dependency edges into your architecture graph.

---

## Getting Started

Build from source with Cargo (`Rust 1.85+`) and initialize either a new project or a selected slice of an existing repository:

```bash
cargo install --path .                                    # Installs `mela` and `melao`
mela init --ignore tests/ --ignore docs/                  # Creates `.mela/` & `.melaignore`
mela prompt --bootstrap                                   # Prints incremental onboarding guide for AI agents
```

Existing repositories do **not** need to be annotated all at once. Directories listed in `.melaignore` and items marked `@scope.ignore-file` or `@scope.ignore` coexist cleanly alongside governed modules, allowing teams to onboard core architecture leaf-first as code evolves.

| Command | Purpose |
|---|---|
| `mela status [--untracked]` | View sync health, decoupled spec versions, and untracked public symbol candidates |
| `mela context [<scope>] [--reverse]` | Query a token-budgeted architecture overview or trace upstream callers & specs |
| `mela search "<pattern>"` | Locate Scopes and AST symbols by regex / `\|` alternation with exact `file:start-end` spans |
| `mela hash --write` | Refresh modified Scope `@hash` lines in-place and surface affected downstream callers |
| `mela check [--strict]` | Verify all Scope hashes, `@ref` links, AST calls, and external package versions |
| `mela graph [-i \| -e full] [-o ARCH.md]` | Render topology with `file:start-end` spans (plus `-i`/`-e` `Intent` expansion, Mermaid, DOT, JSON, or Atlas) |
| `mela prompt [--bootstrap]` | Print the active AI collaboration workflow or brownfield migration prompt |

---

## Empirical Impact

We evaluated steady-state collaboration (**With Meta-lang** vs. **Without Meta-lang**, and pure-Rust **`melao`** vs. Tree-sitter **`mela`**) on pre-governed repositories across **90 standardized multi-turn evaluations** ([`SWE-bench Pro V2`](https://github.com/scaleapi/SWE-bench_Pro-os) on `navidrome`, `flipt`, and 35k-file `ansible`, plus a symmetric **78-run 3-arm matrix** on [`go-chi/chi`](https://github.com/go-chi/chi) and [`sindresorhus/ky`](https://github.com/sindresorhus/ky) across `GPT-6 Luna low/high`, `GPT-6.1 Sol`, `GPT-6 Astra`, and `Gemini 4 Hydrogen / Argon / Carbon`), reconstructing exact per-turn prefix-cache splits (`Ideal Fresh` / `Ideal Cache`) and unified Huber-standardized per-model latencies ($\widehat{T}_{\text{std}}$) directly from saved execution traces to eliminate provider cache-routing and throughput jitter:

- **Large Multi-Module Repositories (`SWE-bench Pro V2`)**: On `Carbon`, pre-governed `mela` reduced `Ideal Fresh` context across **3/3 repositories** (**-28.5%** on `navidrome`, **-22.0%** on `flipt`, **-1.3%** on `ansible`), cut cumulative `Ideal Cache` tokens by **-35.3% (`29.73M -> 19.23M`)**, and cut cold-start localization on 35,000-file `ansible` from **`step 218 -> step 116` (-46.8%)**.
- **`melao` vs. `mela` Parity & Trade-off**: Across 5 repositories (`141` Scopes in Rust, Python, TypeScript, Go), pure-Rust `melao` (`12–26ms`) and Tree-sitter `mela` (`12–57ms`) achieved **100.0% span & `ScopeHash` parity (`141/141`)** and **100.0% stale `@ref` recall (`137/137`)**. Across the 78-run 3-arm matrix (`26` triplets), `melao` passed **26/26** held-out suites (`24/26` zero unreferenced AST calls, cutting `Argon` `ky:K1` `Ideal Fresh` by **-36.5%** and `Std Time` by **-31.0%**), while `mela` achieved **26/26** zero unreferenced AST calls, cut `rg` searches by **-38.8% (`85 -> 52`)**, and cut `Luna (low)` `ky:K1` `Std Time` by **-46.3% (`282.6s -> 151.8s`)**—while explicit `@ref` invariants prevented a silent sub-router `404` bug that broke unassisted `Luna (high)` on `chi:C2` (small-library sync overheads of `2–4` turns are reported alongside the wins):

![Steady-State Evaluation: With vs. Without Meta-lang & melao vs. mela](docs/assets/polyglot_3arm.svg)

Methodology, fitted per-model throughput parameters, full 78-run standardized 3-arm tables, 5-repository parity numbers, and step-level trace analyses are documented in [`docs/BENCHMARKS.md`](docs/BENCHMARKS.md) (with reproducible scripts and archived telemetry under [`benchmarks/`](benchmarks/)).

---

## Versioning & Documentation

To keep source comments minimal and hash values stable across tool upgrades, Meta-lang decouples its core **Annotation Specification** (`0.1`) and **Workspace Data Specification** (`0.1`) from companion **CLI releases** (`v0.1.x`), declaring versions exclusively inside `.mela/config.toml`.

- **Architecture & Self-Hosting**: [`DESIGN.md`](DESIGN.md) (this repository governs itself—try running `mela context` or `mela check --strict` at the repo root)
- **Normative Specifications**: [`docs/ANNOTATION_SPEC.md`](docs/ANNOTATION_SPEC.md) · [`docs/DATA_SPEC.md`](docs/DATA_SPEC.md) · [`docs/SPEC.md`](docs/SPEC.md)
- **Example & Collaboration**: [`examples/auth_service/`](examples/auth_service/) · [`CONTRIBUTING.md`](CONTRIBUTING.md) · [`CHANGELOG.md`](CHANGELOG.md)

## License

Licensed under the [Apache License, Version 2.0](LICENSE).
