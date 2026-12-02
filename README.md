# Meta-lang (`mela` / `melao`)

[![License: Apache-2.0](https://img.shields.io/badge/License-Apache_2.0-blue.svg)](LICENSE)
[![Spec](https://img.shields.io/badge/Spec-0.1-2563eb.svg)](docs/SPEC.md)
[![CLI](https://img.shields.io/github/v/release/EvensonCalder/meta-lang)](https://github.com/EvensonCalder/meta-lang/releases)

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

Download `mela` and `melao` for Linux, macOS, or Windows from
[GitHub Releases](https://github.com/EvensonCalder/meta-lang/releases). Choose
the archive matching your operating system and CPU, verify it against
`SHA256SUMS`, and extract the binaries somewhere on your `PATH`.

To build from source, use Rust 1.91 or newer. Initialize a workspace or
adopt a selected slice of an existing repository.

```bash
cargo install --locked --path .                           # Installs `mela` and `melao`
mela init --ignore tests/ --ignore docs/                  # Creates `.mela/` & `.melaignore`
mela prompt --bootstrap                                   # Prints incremental onboarding guide for AI agents
```

Existing repositories onboard **progressively toward 100% implementation coverage** (leaf-first, module by module). Prefer whole-repo scanning paired with `.melaignore` (excluding generated/vendor/build noise rather than maintaining narrow manual `[project] include` allowlists) so newly authored files automatically enter coverage tracking.

| Command | Purpose |
|---|---|
| `mela status [--summary \| --untracked] [dir]` | View sync health, directory-level coverage progress (`--summary`), and untracked public symbol candidates |
| `mela context [<scope>] [--reverse]` | Query a token-budgeted architecture overview or trace upstream callers & specs |
| `mela inspect <scope...> [--code] [--with-deps] [--with-callers]` | Inspect Scope contracts, `@implements`, dependencies, and optionally line-numbered source code (alias: `show` / `explain`) |
| `mela search "<pattern>" [--text [-C N]]` | Locate Scopes/AST symbols, or full-text search all scanned files (`--text` / `-t`) with enclosing Scope, Intent, and caller/callee relations |
| `mela impact [--base <ref>] [--staged] [--code]` | Map `git diff` hunks and untracked files onto touched Scopes, transitive downstream callers, and untracked implementation edits |
| `mela hash --write` | Refresh modified Scope `@hash` lines in-place and surface affected downstream callers |
| `mela check [--strict]` | Verify all Scope hashes, `@ref` links, AST calls, and external package versions |
| `mela graph [-i \| -e full] [-o ARCH.md]` | Render topology with `file:start-end` spans (plus `-i`/`-e` `Intent` expansion, Mermaid, DOT, JSON, or Atlas) |
| `mela prompt [--bootstrap]` | Print the active AI collaboration workflow or progressive full-coverage onboarding prompt |
| `mela mcp [--print-config]` | Run built-in stdio MCP server (`mela_*` tools & `mela://*` resources) or print `mcpServers` client config |
| `mela strip -o <dir>` | Export a clean copy of the project with all Meta-lang tags stripped while preserving ordinary comments |

---

## Empirical Impact

We evaluated steady-state collaboration (**With Meta-lang** vs. **Without Meta-lang**, and pure-Rust **`melao`** vs. Tree-sitter **`mela`**) on pre-governed repositories across **90 standardized multi-turn evaluations** ([`SWE-bench Pro V2`](https://github.com/scaleapi/SWE-bench_Pro-os) across `navidrome`, `flipt`, and 35k-file `ansible`, plus a symmetric **78-run 3-arm matrix** on [`go-chi/chi`](https://github.com/go-chi/chi) and [`sindresorhus/ky`](https://github.com/sindresorhus/ky) across 7 `GPT-6` and `Gemini 4` configurations), using exact trace-derived prefix-cache splits (`Ideal Fresh` / `Ideal Cache`) and unified per-model standardized latency ($\widehat{T}_{\text{std}}$). Across **100% of runs aggregated without cherry-picking**, two clear conclusions emerge:

1. **Large Repositories Save Tokens; Small Repositories Trade Modest Tokens for Sync**:
   - Across **all 12 large-repository `SWE-bench Pro V2` runs**, `mela` reduced **`Ideal Fresh` context by -9.6% (`1,026.2k -> 928.0k`)**, **`Ideal Cache` context by -28.6% (`33.95M -> 24.24M`)**, **LLM turns by -13.4% (`314 -> 272`)**, and **standardized time by -3.2%** (led by deep-reasoning `Carbon`: `-13.8%` `Ideal Fresh`, `-35.3%` `Ideal Cache`, `-21.2%` turns; fast-model `Hydrogen` alone was `+6.7%` `Ideal Fresh`).
   - Across **all 78 runs (`26` triplets) on compact `~40`-file libraries (`chi` + `ky`)**, where unassisted `rg` already localizes files in a few turns, maintaining `@hash` / `@ref` contracts added **`+5.9%` `Ideal Fresh` (`+16.5%` $\widehat{T}_{\text{std}}$) on `melao`** and **`+9.6%` `Ideal Fresh` (`+19.1%` $\widehat{T}_{\text{std}}$) on `mela`** overall, while cutting blind `rg` searches by **`-27.1%` (`melao`)** and **`-38.8%` (`mela`)**.
2. **Human Auditability & Deterministic Blast-Radius Safety Win at Every Scale**:
   - Regardless of repository size, upstream changes surface every affected downstream caller directly inside the PR diff via explicit `@ref` hash updates (**`137/137` = `100.0%` stale-`@ref` recall** and **`141/141` = `100.0%` span/hash parity** across 5 repositories in **`12–26ms`** on pure-Rust `melao` and **`12–57ms`** on `mela`), while `mela` flagged **100% (`26/26`)** of newly introduced cross-scope calls (`24/26` on zero-AST `melao`) and **100% (`58/58`)** of governed runs passed `--strict` verification:

![Steady-State Aggregate Evaluation: Repo Scale vs. Human Review Guarantees](docs/assets/polyglot_3arm.svg)

Methodology, fitted per-model throughput parameters, unfiltered aggregate and per-run tables, 5-repository parity audits, and step-level trace analyses are documented in [`docs/BENCHMARKS.md`](docs/BENCHMARKS.md) (with reproducible scripts and archived telemetry under [`benchmarks/`](benchmarks/)).

---

## Versioning & Documentation

To keep source comments minimal and hash values stable across tool upgrades, Meta-lang decouples its core **Annotation Specification** (`0.1`) and **Workspace Data Specification** (`0.1`) from companion **CLI releases** (`v0.2.x`), declaring versions exclusively inside `.mela/config.toml`.

- **Architecture & Self-Hosting**: [`DESIGN.md`](DESIGN.md) (this repository governs itself—try running `mela context` or `mela check --strict` at the repo root)
- **Normative Specifications**: [`docs/ANNOTATION_SPEC.md`](docs/ANNOTATION_SPEC.md) · [`docs/DATA_SPEC.md`](docs/DATA_SPEC.md) · [`docs/SPEC.md`](docs/SPEC.md)
- **Example & Collaboration**: [`examples/auth_service/`](examples/auth_service/) · [`CONTRIBUTING.md`](CONTRIBUTING.md) · [`CHANGELOG.md`](CHANGELOG.md)

## License

Licensed under the [Apache License, Version 2.0](LICENSE).
