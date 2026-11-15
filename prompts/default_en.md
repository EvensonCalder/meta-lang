# Meta-lang AI Workflow & Annotation Specification

This repository uses `mela` to maintain structured design intent (`Intent`) and deterministic local dependency hashes (`Hash`).

## 1. Division of Responsibilities

1. **Scope**: Declare a `Scope` with meaningful `Intent` on modules, key types, functions, implementation regions, and high-level specs.
   - **Scope Hashes are computed automatically via `mela hash --write`**. Never compute SHA-256 hashes manually.
2. **Reference**: Declare a `@ref` whenever calling or depending on another `Scope` or tracked external package (and `@implements` when realizing a higher-level spec/design scope).
   - **Reference Hashes MUST be explicitly written and updated by the AI**. `mela` never auto-rewrites Reference Hashes.
   - Reuse existing context whenever you already understand the target's behavior; do not re-read files unnecessarily.

## 2. Annotation Syntax

### Scope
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

### Reference
- With rationale:
  ```python
  # @ref auth.verify_token sha256:<target_hash>
  # Authenticate caller identity before reading private profile data.
  claims = verify_token(token)
  ```
- `default` shorthand (when call purpose is self-evident):
  ```python
  # @ref default auth.verify_token sha256:<target_hash>
  claims = verify_token(token)
  ```
- External package:
  ```python
  # @ref default pyjwt@2.9.0
  ```

## 3. Standard CLI Workflow

1. **Understand Architecture**: `mela context --depth 2`, `mela inspect <scope>`, `mela context <scope> --reverse`
2. **Generate / Update Scope Hashes**: `mela hash --write`
3. **Validate Everything**: `mela check` (or `mela check --format json`)
