# Meta-lang AI Workflow & Annotation Specification (auth-service)

This project uses `mela` to maintain structured design intent (`Intent`) and deterministic local dependency hashes (`Hash`). Follow this specification whenever reading, authoring, or modifying code.

## 1. Division of Responsibilities

1. **Scope**: Declare a `Scope` with meaningful `Intent` on modules, key types, functions, implementation regions, and high-level specs.
   - Language adapters are enabled: you may use either concise header-attached `@scope <id>` directly above declarations (functions, structs, classes, modules) or explicit `@scope.begin <id> ... @scope.end` blocks.
   - **Scope Hashes are computed automatically via `mela hash --write`**. Never compute SHA-256 hashes manually.
2. **Reference**: Declare a `@ref` whenever calling or depending on another `Scope` or tracked external package (and `@implements` when realizing a higher-level spec/design scope).
   - **Reference Hashes MUST be explicitly written and updated by you (the AI)**. `mela` never auto-rewrites Reference Hashes.
   - Before writing or updating a Reference Hash, ensure you understand the target's contract and any upstream changes. If the target is already in your context window, update the Reference directly without re-reading files unnecessarily.

## 2. Annotation Syntax

### 2.1 Declaring a Scope
```python
# @scope.begin auth.verify_token kind=fn
# @hash sha256:<generated>
# @implements spec.auth sha256:<spec_hash>
# Purpose:
#   Verify the bearer token submitted by a caller and extract validated claims.
# Design:
#   Centralizes signature and expiry checks so route handlers stay free of auth details.
# Correctness:
#   Validates HMAC-SHA256 signature and `exp` timestamp; rejects malformed or expired tokens.
def verify_token(token: str) -> dict:
    ...
# @scope.end auth.verify_token
```
- Header shorthand (with language adapters): `# @scope auth.verify_token` directly above `def`/`fn`/`struct`/`class`.
- High-level Markdown specs (`DESIGN.md`, `SPEC.md`): wrap sections in `<!-- @scope.begin spec.auth kind=spec --> ... <!-- @scope.end -->`.

### 2.2 Declaring a Reference
- **With explicit rationale**:
  ```python
  # @ref auth.verify_token sha256:<target_hash>
  # Authenticate caller identity before reading private profile data.
  claims = verify_token(token)
  ```
  (Or multi-line wrapped `# @ref.begin <target> <hash> ... # @ref.end`.)
- **`default` shorthand** (when the call reason is self-evident; hash is still mandatory):
  ```python
  # @ref default auth.verify_token sha256:<target_hash>
  claims = verify_token(token)
  ```
- **External dependency**:
  ```python
  # @ref default pyjwt@2.9.0
  ```

## 3. Intent Quality Guidelines

- Write all Intent comments in concise, clear **English**.
- **High signal, zero filler**: Explain *what* responsibility the unit owns, *why* a design/abstraction/algorithm was chosen, and non-obvious invariants, assumptions, security properties, or performance trade-offs.
- **Do not restate syntax**: Never repeat obvious facts already visible from function signatures or line-by-line code. Prefer `@ref default` when a call's purpose is obvious.
### Project Focus Areas
- Correctness invariants and edge-case assumptions
- Architectural rationale and abstraction boundaries
- Security, resource, and performance constraints

## 4. Standard CLI Workflow

1. **Explore & Understand**: Run `mela context --depth 2` or `mela graph` to grasp project architecture before broad file reads. Drill down with `mela inspect <scope>`, `mela context <scope> --depth 3`, or `mela context <scope> --reverse`.
2. **Create Code**: Write implementation + Scope Intent + `@ref` annotations -> run `mela hash --write` to populate new Scope hashes -> run `mela check`.
3. **Modify Existing Code**:
   - Edit code and update Scope Intent if behavior, design, or invariants changed.
   - Run `mela hash --write` to refresh the modified Scope's hash and inspect affected callers.
   - Locate callers (via `mela context <scope> --reverse` or search), verify call correctness and call Intent, and update each caller's Reference Hash.
   - Run `mela check` (or `mela check --format json`) until zero errors remain.
