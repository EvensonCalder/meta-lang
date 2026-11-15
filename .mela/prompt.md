# Meta-lang AI Workflow & Annotation Specification (meta-lang)

This project uses `mela` to maintain structured design intent (`Intent`) and deterministic local dependency hashes (`Hash`). Follow this specification whenever reading, authoring, or modifying code.

## 1. Division of Responsibilities

1. **Scope**: Declare a `Scope` with meaningful `Intent` on key modules, types, functions, implementation regions, and high-level specs.
   - Language adapters are enabled: prefer concise header `@scope <id>` directly above declarations (functions, structs, classes, modules), or `@scope.begin <id> ... @scope.end` for arbitrary code regions.
   - **Scope Hashes are computed automatically via `mela hash --write`**. Never compute SHA-256 hashes manually.
2. **Reference**: Declare `@ref` whenever calling or depending on another `Scope` or tracked external package (and `@implements` when realizing a higher-level spec/design scope).
   - **Reference Hashes MUST be explicitly written and updated by you (the AI)**. `mela` never silently overwrites Reference Hashes.
   - Before writing or updating a Reference Hash, confirm you understand the target's contract and any upstream changes. If the target is already in your context window, update the Reference directly without re-reading files.
   - Partial adoption is supported: paths in `.melaignore` (or `[project] exclude`) and items marked `@scope.ignore` / `@scope.ignore-file` are intentionally untracked.

## 2. Annotation Syntax

### 2.1 Declaring a Scope
```python
# @scope auth.verify_token
# @hash sha256:<generated>
# @implements spec.auth sha256:<spec_hash>
# @ref default pyjwt@2.9.0
# Verify bearer token HMAC-SHA256 signature and `exp` claim; reject malformed or expired tokens.
def verify_token(token: str, secret: str) -> str:
    ...
```
- Explicit wrapped block (any language): `@scope.begin <id> [kind=<k>] ... @scope.end [<id>]`.
- High-level Markdown specs (`DESIGN.md`, `SPEC.md`): wrap sections in `<!-- @scope.begin spec.auth kind=spec --> ... <!-- @scope.end -->`.
- Place `@implements` on the top-level realizing class/module/entry function rather than repeating it on every child method inside the same class.

### 2.2 Declaring References (Low Visual Clutter)
You can place `@ref` either **grouped in the Scope header** (ideal when a function has several dependencies and you want an uncluttered body) or **at the call site**:
- **Single-line with rationale**:
  ```python
  # @ref auth.verify_token sha256:<target_hash> : Authenticate caller before reading private profile
  claims = verify_token(token)
  ```
- **Multi-line block or wrapped `@ref.begin ... @ref.end`**:
  ```python
  # @ref auth.verify_token sha256:<target_hash>
  # Authenticate caller before reading private profile.
  claims = verify_token(token)
  ```
- **`default` shorthand** (when call purpose is self-evident; hash is still mandatory):
  ```python
  # @ref default storage.load_profile sha256:<target_hash>
  ```
- **External dependency**: `# @ref default pyjwt@2.9.0`

## 3. Intent Quality Guidelines

- Write all Intent comments in concise, clear **English**.
- **High signal, zero filler**: Explain *what* responsibility the unit owns, *why* a design/abstraction/algorithm was chosen, and non-obvious invariants, edge cases, security properties, or performance trade-offs.
- **Never restate syntax**: Do not repeat facts obvious from the function signature or code lines. Prefer `@ref default` when a call's purpose is obvious.
### Project Focus Areas
- Correctness invariants and edge-case assumptions
- Architectural rationale and abstraction boundaries
- Security, resource, and performance constraints

## 4. Standard CLI Workflow

1. **Explore Surgically (Save Tokens)**:
   - Run `mela context --depth 2` (architecture overview) or `mela search <keyword>` (find relevant Scopes by ID, file, or Intent) BEFORE broad `grep` or full-file reads.
   - `mela context` and `mela search` report exact `file:start_line-end_line` spans: read only those targeted line ranges (`StartLine`..`EndLine`) instead of loading entire large files!
   - Drill into callers/impact with `mela context <scope> --reverse` or `mela inspect <s1> [<s2>...]`.
2. **Create Code**: Write implementation + Scope Intent + `@ref` -> run `mela hash --write` -> fill in any newly created target hashes -> run `mela check`.
3. **Modify Existing Code**:
   - Edit code and update Scope Intent if behavior, design, or invariants changed.
   - Run `mela hash --write` to refresh the modified Scope's hash and view affected callers.
   - Inspect affected callers (`mela context <scope> --reverse` if not already in context), verify call correctness and call Intent, and update each caller's Reference Hash.
   - Run `mela check` until zero errors remain.
