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
3. **Annotate Leaf Scopes Before Callers (Single-Pass Hashing)**:
   - Annotate leaf/domain/storage/transport Scopes first -> run `mela hash --write` to obtain real hashes.
   - Annotate upper service/client/API Scopes referencing those exact leaf hashes (`@ref <target> <hash> : <reason>` or `@ref default <target> <hash>`) -> run `mela hash --write`.
4. **Verify & Handoff**:
   - Run `mela check` until zero errors remain, and review `mela context --depth 2` & `mela graph`.
