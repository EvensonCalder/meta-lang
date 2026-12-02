# Meta-lang Architecture & Core Design Specifications

<!-- @scope.begin spec.architecture kind=spec -->
<!-- @hash sha256:3a03da38dcefa943 -->
## 1. Layered Zero-Daemon Pipeline (`spec.architecture`)

Meta-lang separates deterministic structural verification (`mela` / `melao`) from semantic judgment (AI / human authors):

1. **Universal Directive Scanner (`scanner`)**: Parses comment-embedded `@scope`, `@hash`, `@ref`, and `@implements` directives across `#`, `//`, `--`, `/* ... */`, and `<!-- ... -->` comments while respecting AST string/fence literal masks.
2. **Pluggable Language Adapters (`adapter`)**: Resolves header-attached declaration spans, AST symbol tables, and call sites via Tree-sitter (`rust`, `python`, `go`, `typescript`, `javascript`) while guaranteeing 100% fallback parity in language-agnostic `zero` mode (`melao`).
3. **Deterministic Indexing, Validation & Graph Query (`index`, `validator`, `graph`, `render`, `cli`)**: Prunes ignored directories early, validates hashes and external lockfiles, groups mutual recursion via Tarjan SCCs, and emits zero-waste context/search/diagnostic outputs (`Root:`, `file:start-end`, `line N:` stale `@ref` snippets).
<!-- @scope.end spec.architecture -->

<!-- @scope.begin spec.hash_protocol kind=spec -->
<!-- @hash sha256:db6f4877099b9c2b -->
## 2. Non-Cascading Local Hash Protocol (`spec.hash_protocol`)

1. **Strict Authority Boundary**: `mela hash --write` rewrites `@hash` declarations on **Scopes** only; **Reference Hashes** (`@ref` / `@implements`) are never silently auto-updated by the CLI.
2. **Normalization Invariance**: `Normalize(ScopeContent)` strips UTF-8 BOM, normalizes line endings and trailing horizontal whitespace, omits standalone `@hash` lines, strips version/hash tokens inside `@ref`/`@implements` while preserving `: <reason>` rationale text, and replaces `exclusive` nested child scopes with `<<@scope:<child_id>>>` stubs.
3. **Cycle & Cascade Freedom**: Updating only a Reference Hash inside caller `B` never mutates `B`'s own `ScopeHash`, preventing `A -> B -> C` hash cascades and allowing cyclic dependencies (`A <-> B`) to converge cleanly.
<!-- @scope.end spec.hash_protocol -->

<!-- @scope.begin spec.brownfield kind=spec -->
<!-- @hash sha256:b5e3c80c093ce6c4 -->
## 3. Progressive Full-Coverage Brownfield Adoption (`spec.brownfield`)

Existing repositories adopt Meta-lang progressively layer by layer toward comprehensive coverage of all implementation code:

- Exclude only non-implementation noise (generated files, vendor trees, build outputs, snapshots) via `.mela/config.toml`, `mela init --ignore`, and `.melaignore` (with filesystem walk-time pruning for 35k+ file monorepos), plus explicit `@scope.ignore-file` / `@scope.ignore` exemptions where truly warranted.
- Continuously close untracked implementation gaps via `mela status --untracked` (leaf-first and module-by-module) and guided onboarding via `mela prompt --bootstrap`.
- Make `mela` the primary navigation, impact-analysis, and verification loop for AI agents (`mela context`, `mela graph -i`, `mela search`, `mela inspect`, `mela hash --write`, `mela check --strict`).
<!-- @scope.end spec.brownfield -->
