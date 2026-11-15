# Changelog

All notable changes to **Meta-lang** (`mela` / `melao`) are documented in this file.

## [Unreleased]

### Fixed
- **Prompt Self-Truncation (`src/prompt.rs`)**: `mela prompt > .mela/prompt.md` previously truncated the file before `mela` read it, printing (and committing) an empty prompt. Empty or whitespace-only prompt files now fall back to the built-in rendered prompt, and the restored `.mela/prompt.md` files are regenerated.

- **Benchmark Data Integrity (`docs/BENCHMARKS.md`)**: Several hand-copied table cells had drifted from the archived JSON telemetry (e.g. `H4` Carbon wall time, SWE-bench `read_file`/`rg` counts, official test counts, onboarding Scope counts). All per-run tables are now generated from `benchmarks/results/*.json`, regressions are reported next to wins, and `mela_strict_ok` is recorded for every cross-model `mela` run.

### Added
- **`mela prompt --write [--bootstrap]`**: Regenerates `.mela/prompt.md` (or `.mela/bootstrap.md`) from `.mela/config.toml` in place, replacing error-prone shell redirection.
- **`benchmarks/render_tables.py [--check]`**: Generates benchmark tables from archived telemetry and detects documentation drift (`make docs-check`, pre-push hook). `verify_httpx.py` now runs `mela check` automatically whenever the graded workspace contains `.mela/`.

## [0.1.1] - 2026-11-15

### Fixed
- **Sibling Class `self.*` / `this.*` Call Resolution (`src/validator.rs`)**: Disambiguated `self` / `this` / `cls` method calls inside sibling classes in the same file (such as `Client.send` vs `AsyncClient.send`) using the innermost enclosing AST container and Scope ID namespace before falling back to inherited file-level symbols.
- **Post-Write Stale `@ref` Line Offsets & Cache Freshness (`src/cli.rs`)**: Rebuilt `ProjectIndex` immediately after `mela hash --write` inserts missing `@hash` headers so downstream stale `@ref` `line N:` snippets and `.mela/cache.json` always report exact post-write line numbers.
- **Innermost `@ref.ignore` Scope Binding (`src/scanner.rs`, `src/index.rs`)**: Bound body-level and inline `@ref.ignore <symbol>` directives to the innermost enclosing Scope after AST span resolution instead of dropping them or leaking to `@scope.file`.
- **Zero-Mode Multiline Signatures, Literal Masking & UTF-8 BOM (`src/adapter/zero.rs`, `src/scanner.rs`)**: Supported multi-line Python signatures with trailing comments and column-0 multiline docstrings in `melao`, skipped block/SQL comments before string masking, masked Go/JS/TS backtick literals, and stripped leading UTF-8 BOM (`\u{feff}`).
- **Duplicate Graph Edge Deduplication (`src/render/text.rs`, `src/render/mermaid.rs`)**: Deduplicated repeated identical `@ref` edges between the same Scope pair in terminal trees and Mermaid link styles.

### Added
- **Expanded Automated Test Suite (`tests/integration_tests.rs`)**: Broadened test coverage to 25 unit and integration tests covering `hash --write` line-shift invariance, `@ref.ignore` scoping, `zero`-mode multiline/BOM edge cases, polyglot Rust/Go/TSX/lockfile validation, portable JSON/Markdown Atlas outputs, and sibling class `self.*` disambiguation.
- **Cross-Vendor & Cross-Harness Empirical Benchmarks (`benchmarks/`, `docs/BENCHMARKS.md`)**: Added multi-model `encode/httpx` evaluations across `Claude Opus 5.5`, `Claude Sonnet 5.5` (`agy`), `GPT-6.1 Sol`, and `GPT-6 Astra` (`codex exec`) alongside `codex exec --json` telemetry support.

## [0.1.0] - 2026-11-15

### Added
- **Dual CLI Binaries (`mela` & `melao`)**:
  - `mela`: Multi-language CLI with Tree-sitter adapters for Rust, Python, Go, TypeScript, and JavaScript plus HTML-comment Markdown specifications.
  - `melao`: Language-agnostic `--zero` mode preset operating purely on universal comment markers (`#`, `//`, `--`, `/* ... */`, `<!-- ... -->`).
- **Deterministic Non-Cascading Hash Engine**:
  - `ScopeHash` normalization stripping `@hash` lines, stripping `@ref`/`@implements` version tokens while retaining `: <reason>` rationale text, and replacing `exclusive` nested child scopes with `<<@scope:<id>>>` stubs.
  - Tarjan Strongly Connected Components (SCC) cycle detection supporting mutual recursion without hash divergence.
- **Selective & Brownfield Onboarding (`non-mela -> mela`)**:
  - `mela init --ignore <glob>...`, `.melaignore` directory pruning, `@scope.ignore-file`, `@scope.ignore`, configurable `tag_prefix`, `mela status --untracked [--all-symbols]`, and `mela prompt --bootstrap`.
  - Tree-sitter raw/multiline string, docstring, and Markdown code-fence literal masking to eliminate false-positive tag scans.
  - Grouped header `@ref <target> <hash> : <reason>` syntax and `self`/`cls` receiver-aware AST call disambiguation.
- **Trace-Tuned AI Query & Diagnostic Ergonomics**:
  - `mela search` with case-insensitive regex & `|` OR-alternation, `--any`, innermost Scope body-line matching, untracked AST symbol fallback, caller/callee `file:line` locations, and edge list capping.
  - Compact `1800`-token default overview in `mela context` and `Root: /abs/path` headers across query commands.
  - Exact `line N:` source snippets and 1-line target Intent summaries in `mela check` and `mela hash --write` stale-reference diagnostics.
- **Visualization & Reproducible Benchmarks**:
  - Terminal tree, JSON, clustered Mermaid (`--format mermaid`), Graphviz DOT (`--format dot`), and GitHub/Gitea/IDE-native Markdown Architecture Atlas (`mela graph -o ARCHITECTURE.md`) exporters with Tarjan SCC grouping.
  - Reproducible A/B evaluation harnesses and telemetry datasets on `encode/httpx` (`H1`–`H4`) and `SWE-bench Pro V2` (`navidrome`, `flipt`, `ansible`) under [`benchmarks/`](benchmarks/) and [`docs/BENCHMARKS.md`](docs/BENCHMARKS.md).
