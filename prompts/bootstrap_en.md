# Meta-lang Bootstrap & Incremental Onboarding Guide (`non-mela -> mela`)

Use this guide when introducing `mela` into an **existing (brownfield) repository** or expanding coverage incrementally—without needing to annotate every file at once.

## Core Principle: Selective, Leaf-First Adoption

Do NOT blindly annotate every trivial helper, test, migration, or generated file. Unannotated legacy modules coexist cleanly alongside governed Scopes.

## Step-by-Step Migration Workflow

1. **Discover Layout & Define Ignore Boundaries**:
   - Run `mela status --untracked` to inspect scanned files and candidate public symbols.
   - Add out-of-scope paths (`tests/`, `vendor/`, `generated/`, `migrations/`, `legacy/`, `docs/`) to `.melaignore` (or `mela init --ignore tests/ --ignore docs/`).
   - Use `# @scope.ignore-file` or `# @scope.ignore` for single-file or single-function exemptions.
2. **Anchor High-Level Architecture First (Top-Down)**:
   - Capture core architectural contracts and invariants in `DESIGN.md` (`<!-- @scope.begin spec.<area> kind=spec --> ... <!-- @scope.end -->`) and run `mela hash --write`.
3. **Batch Annotations with Zero Hash Churn**:
   - Adding a new `@ref` line alters a Scope's `ScopeHash`, whereas replacing `pending` -> `sha256:...` on an existing `@ref` line NEVER alters the caller's `ScopeHash`.
   - Write all `@scope`, `@hash pending`, `@implements`, `Intent`, and outgoing `@ref [default] <target> pending` lines up front (placed **above** any existing JSDoc / `///` / Go doc comments, leaving a blank line before Go doc comments so `gofmt` stays clean), run `mela hash --write` once to compute final `ScopeHash`es, and fill in the printed `line N:` target hashes in one pass (or annotate leaf Scopes first, then callers).
4. **Verify & Handoff**:
   - Run `mela check --strict` until zero errors remain (use `@ref.ignore <sym_or_scope> : <reason>` for intentional call-hint exemptions rather than fake `@ref` edges), and review `mela context --depth 2` & `mela graph -i`.
