# Changelog

All notable changes to **Meta-lang** (`mela` / `melao`) are documented in this file.

## [0.2.3] - 2026-12-02

### Improved
- **Import-aware cross-file call resolution & monorepo workspace package detection**:
  - Tree-sitter adapters (`ts`/`tsx`/`js`, `rs`, `py`, `go`) now extract file-level import declarations (`FileImport`), and `ExternalDepsIndex` discovers workspace/local package names across scanned `package.json`, `Cargo.toml`, and `go.mod` manifests.
  - Bare and qualified calls bound to external packages (e.g. `import { parseXml } from '@xmpp/xml'`, `use std::time::Instant`) or browser/Node/Rust runtime globals (`indexedDB`, `localStorage`, `window`, `document`, `std`, etc.) are automatically excluded from internal `UnreferencedCall` matching.
  - In JS/TS ES modules with explicit imports, bare cross-file calls are scoped to imported bindings and resolved relative/barrel targets so local parameters/closures (e.g. `cancel()`) no longer collide with unrelated exported functions, and multi-candidate receiver matches disambiguate using imported targets.
- **Sharper receiver heuristic & expanded standard built-in `ignore_calls`**:
  - `WholeFile` scope candidates no longer inherit unrelated ancestor segments from dot-separated Scope IDs, prefix matching in `CandidateInfo::addressed_by` enforces a balanced 2:1 length ratio (preventing `start` -> `startup_recovery` or `index` -> `indexeddb_storage_backend` collisions), and `push_owner_words` skips overly generic single nouns (`store`, `state`, `cache`, `observer`, `manager`, etc.).
  - Expanded default `[validation] ignore_calls` with standard JS/TS/DOM collection & observer built-ins (`get`, `has`, `delete`, `clear`, `map`, `filter`, `observe`, `unobserve`, `addEventListener`, etc.) and Rust `std` ubiquitous methods (`elapsed`, `iter`, `collect`, `insert`, `remove`, etc.).

---

## [0.2.2] - 2026-12-02

### Added
- **Built-in MCP (Model Context Protocol) stdio server (`mela mcp` / `melao mcp`)**:
  - Dual CLI + MCP support in the same single binary with zero extra daemons or runtime dependencies.
  - Speaks MCP JSON-RPC 2.0 over stdio (supporting both newline-delimited JSON and `Content-Length` framing) with `initialize`, `ping`, `tools/list`, `tools/call`, `resources/list`, and `resources/read`.
  - Exposes 9 native MCP tools (`mela_status`, `mela_context`, `mela_inspect`, `mela_search`, `mela_impact`, `mela_check`, `mela_hash`, `mela_graph`, `mela_prompt`) with per-call `root` override and 4 MCP resources (`mela://prompt`, `mela://bootstrap`, `mela://context`, `mela://status`).
  - `mela mcp --print-config` prints a ready-to-paste `mcpServers` JSON registration snippet for Antigravity, Claude Code, Codex, Cursor, and Windsurf.

---

## [0.2.1] - 2026-12-02

### Added
- **Directory-level coverage summary & path filtering (`mela status --summary [dir]` / `mela status --untracked [dir]`)**:
  - `mela status --summary` aggregates scanned files, governed files, coverage %, untracked files, and untracked public symbols grouped by directory (sorted by remaining untracked workload) with smart default `--depth` (`3`, or `filter_depth + 1` when filtering a subdirectory).
  - Both `mela status --summary <dir>` and `mela status --untracked <dir>` accept positional directory/file path filters so large 1,000+ file repositories can plan and track progressive batch onboarding cleanly (available in both text and `--format json` via `directory_summary` / `filter_paths`).

### Fixed
- **Zero false-positive cross-file call warnings from private/local closures in `@scope.file` modules**:
  - `check_ast_calls` now skips nested local closures/helpers declared inside another function body (e.g. `const onChange = ...` inside a React hook) and non-Go private symbols inside `WholeFile` scopes when resolving cross-file `UnreferencedCall` hints, while preserving Go same-package unexported symbol resolution.
- **`O(symbols)` `mela status` classification**:
  - Indexed Scopes and ignored symbol spans by file inside `cmd_status`, eliminating an $O(\text{symbols} \times \text{scopes})$ inner loop on large multi-thousand-symbol repositories.

---

## [0.2.0] - 2026-12-02

### Added
- **Optional Source Code Output (`mela inspect --code`, alias `mela show`, `--with-deps`, `--with-callers`, `--max-lines`)**: Optionally print line-numbered source code, dependency summaries/opening lines, and caller reference-site context in one turn while keeping the default compact coordinate output unchanged (`text` and `json`).
- **Optional Relation-Enriched Full-Text Search (`mela search --text` / `-t`, `-C <lines>`, `--limit <N>`)**: Search full contents of all scanned files (including untracked files) and automatically attach enclosing Scope, Intent, `@implements`, `used by`, `calls`, or `[untracked]` onboarding hints (`text` and `json`).
- **Git Diff Change Impact Analysis (`mela impact [--base <ref>] [--staged] [--code]`)**: Map working-tree, staged, or branch diff hunks (plus new untracked files) directly onto touched Scopes (with stale-hash flags), direct & transitive downstream callers (`d=1..4`), and untracked implementation changes (`text` and `json`).
- **Whole-Repo Scanning Guidance in `mela status` & Prompts**: Warn in `mela status` when a manual `[project] include` allowlist restricts scanning, and strengthen `mela prompt` / `mela prompt --bootstrap` (EN & ZH) and `DESIGN.md` around mandatory 100% implementation coverage via progressive rollout, whole-repo `.melaignore` hygiene, and Spec vs. Implementation Intent separation.

## [0.1.6] - 2026-12-02

- Reframe `mela prompt` and `mela prompt --bootstrap` (EN & ZH) and `DESIGN.md` (`spec.brownfield`) around **progressive rollout toward comprehensive implementation coverage** instead of permanent partial adoption, guiding AI agents to use `mela` as the default exploration/governance loop and steadily onboard remaining untracked implementation modules.

## [0.1.5] - 2026-12-01

- Make scope discovery deterministic and avoid quadratic path matching during index construction.
- Expand regression coverage for CLI queries, scope hashing, and validation across both adapters.
- Publish complete, checksummed archives for six targets from GitHub-verified signed tags.
- Update `sha2` to 0.11.3.

## [0.1.4] - 2026-11-30

- Apply ancestor `.gitignore` and `.melaignore` rules consistently to includes and focused checks while pruning unrelated directories.
- Refresh the lockfile, remove an unused dependency, and declare Rust 1.91 as the minimum supported toolchain.
- Build and publish both binaries with SHA-256 checksums for Linux, macOS, and Windows on x86-64 and ARM64 through GitHub Actions.

## [0.1.3] - 2026-11-16

### Added
- **Clean-Tree Directive Exporter (`mela strip` / `melao strip`, `src/strip.rs`, `src/cli.rs`)**: Added `mela strip -o <dir>` (`--all-files`, `--force`, `--no-gitignore`, `--format json`) to export a clean copy of any governed project with `.mela/`, `.melaignore`, and all Meta-lang comment directives (`@scope*`, `@hash`, `@ref*`, `@implements`, `@parent`, `@kind`, including custom `tag_prefix`) removed while preserving all ordinary comments, prose Intent text, JSDoc `@param` tags, string/raw-string/template literals, Markdown code fences, UTF-8 BOM, CRLF line endings, and file permissions.
- **Unfiltered Standardized Steady-State Benchmarks (`benchmarks/standardize_telemetry.py`, `docs/BENCHMARKS.md`)**: Expanded the 3-arm Go/TypeScript matrix to 78 symmetric runs across 7 `GPT-6` and `Gemini 4` configurations, reconstructed exact per-turn native prefix-cache splits (`Ideal Fresh` / `Ideal Cache`) and unified Huber-standardized per-model latencies ($\widehat{T}_{\text{std}}$) across all 90 runs, and refactored benchmark visuals and tables to lead with 100% unfiltered whole-suite aggregates.
- **Auto-Generated File Header Detection (`src/index.rs`)**: Files without `@scope` declarations whose first 25 lines contain standard code-generator banners (`// Code generated ... DO NOT EDIT.`, `AUTO-GENERATED ... DO NOT EDIT`, or standalone `@generated` directives) are automatically recorded as `ignored_files`, preventing generated catalogs (e.g., 5,000+ line i18n bundles) from flooding `mela status --untracked` or `require_fn_scope`.
- **Go Subpackage, Short-Name & Toolchain `go.mod` Verification (`src/external.rs`)**: Enhanced `ExternalDepsIndex::verify` and `parse_go_mod` to resolve Go subpackage imports (e.g., `github.com/egoist/mygo/ui@0.9.1`), short module tail names (`mygo@0.9.1`), major-version `/v2+` aliases, and the `go <ver>` toolchain directive against `go.mod`.

### Fixed
- **Binary & Media Asset Exclusion Before Indexing (`src/index.rs`)**: Filtered known binary/media/archive/font/database extensions during filesystem traversal and excluded NUL-byte/non-UTF-8 files before incrementing `scanned_files` and `scanned_by_ext`.
- **Go `*_test.go` Symbol Visibility (`src/adapter/treesitter.rs`)**: Marked symbols declared inside Go `*_test.go` files as non-public (`is_public = false`) to match Go package export rules, preventing `Test*` / `Benchmark*` / `Example*` functions from polluting `mela status --untracked` and `require_fn_scope = "public"`.
- **`mela status` File-Scope & Constant Accounting (`src/cli.rs`)**: Tracked `file_scoped_symbols` separately from `untracked_public_symbols` / `untracked_private_symbols` and excluded `const` symbols from untracked onboarding counts unless `--all-symbols` is requested.
- **Go Receiver, CamelCase Owner & Prefix Qualifier Call Resolution (`src/validator.rs`)**: Populated whole-file and function-level method `CandidateInfo` with scope segments, file stems, camelCase owner sub-words (e.g., `ServerRunner` -> `runner`), ≥3-char prefix matching against ≥5-char candidate names (`cli` <-> `client`, `indexer` <-> `index`), and same-package Go method receiver variable resolution (`m.pollLoop()`).
- **Updated Dependencies (`Cargo.toml`, `.github/workflows/ci.yml`)**: Upgraded `sha2` (`0.11`), `toml` (`1.2`), `tree-sitter` (`0.27`), `tree-sitter-go` (`0.25`), `tree-sitter-javascript` (`0.25`), `tree-sitter-python` (`0.25`), `tree-sitter-rust` (`0.24`), `tempfile` (`3.27`), and `actions/checkout@v7`.

## [0.1.2] - 2026-11-16

### Added
- **Pure-Rust Zero-Grammar Build Mode (`Cargo.toml`, `src/adapter/`)**: Added optional `treesitter` Cargo feature so `melao` can compile as a 100% pure-Rust binary (`cargo build --release --no-default-features --bin melao`) with zero C grammar dependencies while preserving 100% `ScopeHash` and stale-`@ref` parity with `mela`.
- **Scope-Local Preflight Diagnostics in `hash --write` (`src/cli.rs`)**: `mela hash --write` now surfaces scope-local issues (`EmptyScopeIntent`, `MissingIntentSection`, `ScopeIntentTooLong`, `UnreferencedCall`, broken `@ref`/`@implements`/`@parent` targets) immediately alongside `[provisional: fix local issue(s) above first]` markers, eliminating 2-hop hash bounces.
- **Inner & Top-Level AST Symbol Indexing (`src/adapter/treesitter.rs`, `src/cli.rs`)**: `mela search` now indexes inner symbols inside `@scope.file` files, TypeScript/JS `enum` and top-level/exported `const`/`let` declarations, Go package-level `const`/`var` declarations, and camelCase/snake_case identifier boundaries with exact `file:start-end` spans; `mela explain` is supported as an alias for `mela inspect`.
- **`mela prompt --write [--bootstrap]` (`src/prompt.rs`, `src/cli.rs`)**: Regenerates `.mela/prompt.md` (or `.mela/bootstrap.md`) safely in place, guarding against shell redirection truncation (`mela prompt > .mela/prompt.md`).
- **3-Arm Polyglot Benchmark & Differential Parity Audit (`benchmarks/`, `docs/BENCHMARKS.md`)**: Added 72-run 3-arm (`nomela` vs. `melao` vs. `mela`) benchmarks on `go-chi/chi` (Go) and `sindresorhus/ky` (TypeScript) across 7 model configurations, a 5-repository `mela`/`melao` differential parity & fault-injection recall audit (`benchmarks/governance_audit.py`), and automated table drift verification (`benchmarks/render_tables.py --check`).

### Performance
- **Single-Pass AST Parsing, Thread-Local Parser Pool & Parallel Indexing (`src/adapter/treesitter.rs`, `src/index.rs`)**: Eliminated triple Tree-sitter parses per file, pooled `Parser` instances via `thread_local!`, parallelized file scanning/indexing with `rayon`, skipped AST parsing on unannotated files during `check`/`graph`/`context`, and enabled thin LTO (`codegen-units = 1`) in release builds (`melao check --strict`: `12–26ms`; `mela check --strict`: `12–57ms`).

### Fixed
- **Non-Blocking `UnreferencedCall` Default Under `--strict` (`src/config.rs`, `src/cli.rs`, `docs/SPEC.md`)**: Documented and enforced Meta-lang's non-compiler philosophy (`docs/SPEC.md` §7): `--strict` fails only on deterministic errors (`E0xx` or explicit `unreferenced_call_severity = "error"`), keeping heuristic call hints non-blocking so false positives never pollute the architecture graph.
- **Polyglot AST Call & Lexical Hardening (`src/scanner.rs`, `src/hash.rs`, `src/adapter/`, `src/validator.rs`, `src/graph.rs`)**:
  - Supported Rust `Self::method()` / `<T as Trait>::method()` / macro token-tree calls, TypeScript `new Class()` / ES private `#method()` / optional chaining `?.`, and Go custom receiver names & grouped `type (...)` blocks.
  - Hardened `zero`-mode multiline signatures, nested JS template-literal `${...}` masking, raw Rust/C strings, character literals `'\"'`/`'\''`, block-comment `@ref`/`@hash` normalization, and `sha256:pending` placeholder detection.
  - Pruned hidden dot-directories at walk time (`depth > 0`) unless explicitly targeted, fixed `compute_top_roots` termination when external `ext:*` nodes coexist with `@implements` cycles, and hardened broken-pipe (`SIGPIPE`) handling across CLI outputs.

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
