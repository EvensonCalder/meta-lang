# Changelog

All notable changes to **Meta-lang** (`mela` / `melao`) are documented in this file.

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
