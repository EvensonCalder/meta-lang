# Meta-lang Bootstrap & Incremental Onboarding Guide (meta-lang)

Use this guide when introducing `mela` into an **existing (brownfield) repository** or expanding `mela` coverage incrementally—without needing to annotate every file at once.

## Core Principle: Selective, Leaf-First Adoption

**Do NOT blindly annotate every trivial helper, test, migration, or generated file.** Partial adoption is a first-class workflow in `mela`: unannotated legacy modules coexist cleanly alongside governed Scopes.

## Step-by-Step Migration Workflow

### Step 1: Initialize & Define Ignore Boundaries
1. If `.mela/` is not initialized yet, initialize with ignore patterns in one command, e.g.:
   `mela init --ignore tests/ --ignore docs/ --ignore vendor/`
2. Run `mela status --untracked` to view scanned files and candidate public symbols across the repository.
3. Refine `.melaignore` (gitignore syntax) if additional legacy/generated directories exist, or use `# @scope.ignore-file` / `# @scope.ignore` for single-file or single-function exemptions. Keep `[scope] require_fn_scope = "none"` during incremental adoption.

### Step 2: Anchor High-Level Architecture First (Top-Down)
1. Read the core entry points and domain modules to understand the *actual* architecture, invariants, and boundaries.
2. Create or annotate a concise `DESIGN.md` (using `<!-- @scope.begin spec.<area> kind=spec --> ... <!-- @scope.end -->`) or module-level `@scope.file` headers capturing key architectural contracts and invariants.
3. Run `mela hash --write` so high-level Spec hashes are generated immediately.

### Step 3: Annotate Leaf Scopes Before Callers (Single-Pass Hashing)
To avoid editing files twice with placeholder hashes, annotate in **bottom-up dependency order**:
1. **Leaf / Domain / Storage / Utility Scopes first**:
   - Add `@scope <module>.<name>`, `@implements spec.<area> <spec_hash>` (where applicable), external `@ref default <pkg>@<ver>`, and concise, high-signal `Intent` (documenting *why*, hidden assumptions, invariants, or existing technical debt).
   - Run `mela hash --write` to compute and write all leaf Scope hashes.
2. **Service / Controller / Entry-Point Callers next**:
   - Add `@scope` + `Intent` and reference the leaf Scope hashes obtained above using `@ref <target> <hash> : <reason>` or `@ref default <target> <hash>` (grouped cleanly in the Scope header or at call sites).
   - Run `mela hash --write` to populate caller Scope hashes.

### Step 4: Verify & Handoff
1. Run `mela check` and resolve any missing/mismatched hashes or unreferenced cross-scope calls.
2. Run `mela context --depth 2` and `mela graph` to review the resulting architecture graph for clarity and accuracy.
3. Once initial onboarding is complete, follow `.mela/prompt.md` (`mela prompt`) for ongoing development.
