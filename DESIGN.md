# Meta-lang Architecture & Core Design Specifications

<!-- @scope.begin spec.architecture kind=spec -->
<!-- @hash sha256:d279535e138ccd5f -->
## 1. Layered Zero-Daemon Pipeline (`spec.architecture`)

Meta-lang separates deterministic structural verification (`mela` / `melao`) from semantic judgment (AI / human authors):

1. **Universal Directive Scanner (`scanner`)**: Parses comment-embedded `@scope`, `@hash`, `@ref`, and `@implements` directives across `#`, `//`, `--`, `/* ... */`, and `<!-- ... -->` comments while respecting AST string/fence literal masks.
2. **Pluggable Language Adapters (`adapter`)**: Resolves header-attached declaration spans, AST symbol tables, and call sites via Tree-sitter (`rust`, `python`, `go`, `typescript`, `javascript`) while guaranteeing 100% fallback parity in language-agnostic `zero` mode (`melao`).
3. **Deterministic Indexing, Validation, Impact & Graph Query (`index`, `validator`, `graph`, `impact`, `render`, `cli`)**: Prunes ignored directories early, indexes all scanned files for full-text enrichment, validates hashes and external lockfiles, maps `git diff` hunks onto touched Scopes and transitive callers, groups mutual recursion via Tarjan SCCs, and emits zero-waste context/search/inspect (optional `--code`)/diagnostic outputs (`Root:`, `file:start-end`, `line N:` stale `@ref` snippets).
<!-- @scope.end spec.architecture -->

<!-- @scope.begin spec.hash_protocol kind=spec -->
<!-- @hash sha256:db6f4877099b9c2b -->
## 2. Non-Cascading Local Hash Protocol (`spec.hash_protocol`)

1. **Strict Authority Boundary**: `mela hash --write` rewrites `@hash` declarations on **Scopes** only; **Reference Hashes** (`@ref` / `@implements`) are never silently auto-updated by the CLI.
2. **Normalization Invariance**: `Normalize(ScopeContent)` strips UTF-8 BOM, normalizes line endings and trailing horizontal whitespace, omits standalone `@hash` lines, strips version/hash tokens inside `@ref`/`@implements` while preserving `: <reason>` rationale text, and replaces `exclusive` nested child scopes with `<<@scope:<child_id>>>` stubs.
3. **Cycle & Cascade Freedom**: Updating only a Reference Hash inside caller `B` never mutates `B`'s own `ScopeHash`, preventing `A -> B -> C` hash cascades and allowing cyclic dependencies (`A <-> B`) to converge cleanly.
<!-- @scope.end spec.hash_protocol -->

<!-- @scope.begin spec.brownfield kind=spec -->
<!-- @hash sha256:4e5b07c8e9446a1f -->
## 3. Progressive Full-Coverage Brownfield Adoption (`spec.brownfield`)

Existing repositories adopt Meta-lang progressively batch by batch with the **mandatory end goal of 100% implementation coverage**:

- Prefer **whole-repo scanning + `.melaignore` / `[project] exclude`** to filter non-implementation noise (generated files, vendor trees, build outputs, snapshots/fixtures) instead of hand-maintaining a narrow `[project] include` allowlist that lets new implementation files silently escape governance.
- Continuously drain `mela status --untracked` (and untracked diff alerts from `mela impact`) until every production implementation module and public symbol is covered; use `@scope.ignore-file` / `@scope.ignore` strictly for rare, justified non-implementation exemptions.
- Make `mela` the primary AI navigation, source inspection, full-text discovery, and change-impact engine (`mela context`, `mela graph -i`, `mela search [--text]`, `mela inspect/show [--code --with-deps --with-callers]`, `mela impact`, `mela hash --write`, `mela check --strict`).
<!-- @scope.end spec.brownfield -->
