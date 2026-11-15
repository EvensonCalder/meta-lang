# Meta-lang AI Workflow & Annotation Specification

This repository uses `mela` to maintain structured design intent (`Intent`) and deterministic local dependency hashes (`Hash`).

## 1. Division of Responsibilities

1. **Scope**: Declare a `Scope` with meaningful `Intent` on key modules, types, functions, implementation regions, and high-level specs.
   - **Scope Hashes are computed automatically via `mela hash --write`**. Never compute SHA-256 hashes manually.
2. **Reference**: Declare `@ref` whenever calling or depending on another `Scope` or tracked external package (and `@implements` when realizing a higher-level spec/design scope).
   - **Reference Hashes MUST be explicitly written and updated by the AI**. `mela` never silently overwrites Reference Hashes.
   - Reuse existing context whenever you already understand the target's behavior; do not re-read files unnecessarily.
   - Partial adoption is supported via `.melaignore`, `[project] exclude`/`include`, `@scope.ignore-file`, and `@scope.ignore`.

## 2. Annotation Syntax

### Scope (with optional grouped header `@ref`s)
```python
# @scope auth.verify_token
# @hash sha256:<generated>
# @implements spec.auth sha256:<spec_hash>
# @ref default pyjwt@2.9.0
# Verify bearer token HMAC-SHA256 signature and `exp` claim; reject malformed or expired tokens.
def verify_token(token: str, secret: str) -> dict:
    ...
```
- Explicit wrapped block (any language): `@scope.begin <id> [kind=<k>] ... @scope.end [<id>]`.
- High-level Markdown specs (`DESIGN.md`): `<!-- @scope.begin spec.auth kind=spec --> ... <!-- @scope.end -->`.
- When a declaration already has a doc comment (`/** ... */`, `///`, or Go `// Name ...`), place the `@scope` block **above** the doc comment (leave a blank line before Go doc comments so `gofmt` stays untouched; `mela` binds across blank lines and doc comments automatically).

### Reference (grouped in Scope header or at call site)
- Single-line with rationale:
  ```python
  # @ref auth.verify_token sha256:<target_hash> : Authenticate caller before reading private profile
  claims = verify_token(token, secret)
  ```
- Multi-line block or `@ref.begin ... @ref.end`:
  ```python
  # @ref auth.verify_token sha256:<target_hash>
  # Authenticate caller before reading private profile.
  claims = verify_token(token, secret)
  ```
- `default` shorthand (when call purpose is self-evident; hash is still mandatory):
  ```python
  # @ref default auth.verify_token sha256:<target_hash>
  ```
- External package: `# @ref default pyjwt@2.9.0`
- Fine-grained call-hint opt-out: `# @ref.ignore <symbol_or_scope> [: <reason>]` suppresses heuristic `UnreferencedCall` warnings without adding fake graph edges (`UnreferencedCall` defaults to a non-blocking warning even under `--strict`).

## 3. Standard CLI Workflow (Zero-Waste Discipline)

1. **Locate & Understand in One Pass**:
   - Batch multiple symbols/concepts in a single query: `mela search "symA|symB|symC"` (matches `camelCase`<->`snake_case`, indexes inner AST symbol spans inside `@scope.file` / class Scopes, and returns Scope `file:start-end`, Intent, matched lines, caller/callee `file:line`, and absolute `Root:` path).
   - For high-level architecture or impact radius: `mela context` or `mela context <scope> --reverse`.
2. **Edit Code & Annotations Together**:
   - Write new `@scope` headers (using `@hash pending`) and new `@ref` lines *during* your code edit, before running `mela hash --write` (adding a new `@ref` line alters the caller's ScopeHash, whereas updating an existing `@ref` hash in place does not).
3. **Sync Hashes & Verify Once**:
   - Run `mela hash --write` to update modified Scope hashes and inspect exact `line N:` snippets for any stale downstream `@ref`s.
   - Verify semantic compatibility, update those `@ref` lines directly (without redundant file reads), run `mela check`, and then run your test suite.
