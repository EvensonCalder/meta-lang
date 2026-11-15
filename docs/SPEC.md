# Meta-lang Specification

## 1. Overview

Meta-lang is an AI-native, language-agnostic code intent and dependency tracking system.

It consists of three components:

1. **Code Annotation Specification**: Records the purpose, design rationale, implementation approach, and correctness invariants on code and design units (`Scope`), and records call rationale plus target version hashes on dependency sites (`Reference`).
2. **Command-Line Tool (`mela` / `melao`)**: Validates annotation compliance, computes deterministic local Scope hashes, verifies Reference hash freshness, and provides structured architecture and dependency queries.
3. **Visualization & Context Interface**: Organizes high-level specifications, module architecture, function implementations, and call graphs into a multi-layered, navigable graph consumable by both humans and AI agents.

**Core Idea**:
> Let AI leave behind structured, verifiable, reusable design intent while writing code, and detect upstream changes immediately through deterministic local hashes.

Deterministic verification and graph indexing are handled by `mela`; semantic understanding, design judgment, annotation authoring, and post-change review are handled by AI. Meta-lang does not build a compiler or attempt full static/formal verification.

---

## 2. Design Principles

- **AI-Native**: Built around how AI coding agents already read, search, and edit code. No artificial `ack` state machines—if a target's code is already in context, the AI updates the caller's `Intent` and `Reference Hash` directly.
- **Minimal Overhead (`melao` & `mela` Balance)**: Achieves maximum practical accuracy at minimum runtime and token cost. `melao` targets near-zero extra program overhead via pure comment/brace lexical scanning; `mela` adds lightweight single-pass AST adaptation for common languages without ever inflating into a slow, heavyweight compiler or type checker.
- **Zero False-Positive Graph Pollution**: False positives that force authors to add bogus `@ref` edges corrupt the architecture graph and are treated as worse than minor heuristic omissions. Deterministic contract breaks are hard errors; heuristic call hints stay non-blocking by default and support fine-grained `@ref.ignore <symbol> [: <reason>]` suppression.
- **Local, Deterministic Hashes**: Each unit's `ScopeHash` is computed solely from its own governed content—never recursively from referenced units' hashes.
- **Cross-Language & Extensible**: Combines a universal comment-directive scanner (`meta-lang-zero` / `melao`) with pluggable AST language adapters (`Tree-sitter` for Rust, Python, Go, TypeScript/JavaScript).
- **Unified High-Level Design & Low-Level Implementation**: Connects top-level project specs and architecture documents (`DESIGN.md` / `SPEC.md`) with concrete functions, algorithms, and call sites.

---

## 3. Core Concepts

### 3.1 Scope

A `Scope` represents any code or design unit that records `Intent` and maintains a deterministic `Hash` (e.g., project spec, module, class/struct, function/method, or implementation region).

| Field | Meaning |
|---|---|
| `Identity` | Project-unique identifier locating the Scope (e.g. `auth.verify_token`, `spec.auth`) |
| `Hash` | Local content fingerprint automatically computed by `mela` (`sha256:<hex>`) |
| `Intent` | AI-authored explanation of purpose, design choices, and correctness invariants |
| `Boundary` | Governed source file and line/byte range |
| `Relations` | Optional hierarchy parent (`@parent`) and higher-level design targets (`@implements`) |

### 3.2 Reference

A `Reference` represents a dependency from code or design onto another `Scope` or external library.

| Field | Meaning |
|---|---|
| `Target` | Target Scope ID or external package identifier (e.g. `auth.verify_token` or `pyjwt@2.9.0`) |
| `Hash / Version` | Target version **explicitly written by AI** (`mela` never silently overwrites Reference hashes) |
| `Intent` | Purpose/reason for the dependency, or `default` shorthand |
| `Boundary / Location` | Source location of the call or dependency |

### 3.3 Intent

Concise natural-language documentation authored and maintained by AI explaining what the unit does, *why* its design/abstraction/algorithm was chosen, key correctness assumptions or security/performance constraints, and why dependencies are invoked. The natural language used for `Intent` defaults to English (`en`) and is configurable per project.

---

## 4. Annotation Syntax

Universal comment prefixes are supported across languages (`#`, `//`, `///`, `//!`, `--`, `/* ... */`, `<!-- ... -->`).

### 4.1 Explicit Wrapped Scope

```python
# @scope.begin auth.verify_token kind=fn
# @hash sha256:a1b2c3d4e5f60718
# @implements spec.auth sha256:9988776655443322
#
# Purpose:
#   Verify the bearer token presented by an incoming request.
# Design:
#   Centralizes signature and expiration checks so endpoint handlers do not duplicate auth logic.
# Correctness:
#   Validates HMAC-SHA256 signature and `exp` claim; rejects malformed or expired tokens.
def verify_token(token: str) -> dict:
    ...
# @scope.end auth.verify_token
```

### 4.2 Header-Attached Scope & Whole-File Scope

When a language adapter is enabled, `@scope <id>` attaches directly to the following declaration:

```rust
// @scope auth.verify_token
// @hash sha256:a1b2c3d4e5f60718
// Verify bearer token signature and expiration before returning claims.
pub fn verify_token(token: &str) -> Result<Claims, AuthError> {
    // ...
}
```

Whole-file scopes use `@scope.file <id>`. High-level Markdown specs use standard HTML comments:

```markdown
<!-- @scope.begin spec.auth kind=spec -->
<!-- @hash sha256:9988776655443322 -->
## Authentication Specification
All private endpoints must validate bearer tokens prior to reading user storage.
<!-- @scope.end -->
```

### 4.3 Reference Forms

1. **Wrapped Reference**:
   ```python
   # @ref.begin auth.verify_token sha256:a1b2c3d4e5f60718
   # Authenticate the caller before loading private profile records.
   user = verify_token(token)
   # @ref.end
   ```

2. **Leading or Inline Reference**:
   ```python
   # @ref auth.verify_token sha256:a1b2c3d4e5f60718
   # Authenticate the caller before loading private profile records.
   user = verify_token(token)
   ```

3. **`default` Shorthand**:
   ```python
   # @ref default auth.verify_token sha256:a1b2c3d4e5f60718
   user = verify_token(token)
   ```

4. **External Dependency Reference**:
   ```python
   # @ref default pyjwt@2.9.0
   payload = jwt.decode(token, key, algorithms=["HS256"])
   ```

5. **Grouped Header References & Single-Line `: <reason>` Rationale**:
   Multiple dependencies within a function or method may be declared concisely in its Scope header block using optional `: <reason>` inline Intent:
   ```python
   # @scope api.get_my_profile
   # @hash sha256:e743a539c18f2caf
   # @ref auth.verify_token sha256:a1b2c3d4e5f60718 : Authenticate token before reading storage
   # @ref default storage.load_profile sha256:12a86e4e16d5e778
   # Return the authenticated caller's profile record.
   def get_my_profile(token: str, data_dir: Path) -> dict:
       user_id = verify_token(token)
       return load_profile(data_dir, user_id)
   ```

### 4.4 Selective & Brownfield Onboarding (`non-mela -> mela`)

Existing repositories do **not** need 100% upfront annotation to adopt Meta-lang:

- **Path & Directory Exclusion**: Ignore legacy, generated, or test trees via `mela init --ignore "tests/**"`, `.mela/config.toml` (`include` / `exclude`), or a gitignore-style `.melaignore` file at the project root. `mela` prunes excluded directories before walking the filesystem so 35k+ file monorepos index in tens of milliseconds.
- **In-Source Opt-Out Directives**:
  - `@scope.ignore-file` (near the top of a file) skips `mela` governance for that file.
  - `@scope.ignore` (immediately above a helper function, module, or test block) exempts that symbol and calls inside it from `mela` governance.
  - `@ref.ignore <symbol_or_scope> [: <reason>]` (in a Scope header or inline) suppresses heuristic `UnreferencedCall` hints for decoupled/interface calls (e.g. `// @ref.ignore ServeHTTP : stdlib http.Handler interface`) without adding false edges to the graph.
- **Customizable Tag Prefix**: Configure `[annotation] tag_prefix = "@mela."` in `.mela/config.toml` if a codebase already uses `@scope` / `@ref` docstrings for another tool.
- **AST Literal Masking**: Directives appearing inside fenced Markdown code blocks (` ``` `) or raw/multiline string literals and docstrings are automatically masked by Tree-sitter so examples and templates never trigger false-positive diagnostics.

---

## 5. Deterministic Hash Protocol

`ScopeHash = sha256(Normalize(ScopeContent))[0..hex_length]` (default 16 hex chars, configurable up to 64 in `.mela/config.toml`).

`Normalize(ScopeContent)` rules:

1. **Encoding & Newline Normalization**: Strip UTF-8 BOM, convert `\r\n` and `\r` to `\n`, strip trailing horizontal whitespace per line, and terminate with a single `\n`.
2. **Exclude Self Hash Metadata**: Standalone `@hash ...` directive comment lines are omitted completely during normalization so inserting `@hash` via `mela hash --write` is strictly idempotent.
3. **Exclude Internal Reference Hash / Version Tokens**: In `@ref`, `@ref.begin`, and `@implements` directives, the version/hash token (`sha256:...`, `<reference>`, or `@<version>`) is stripped while preserving directive keywords, `default`, target identity, and Reference Intent text. Updating only a Reference hash inside `B` therefore does not alter `B`'s own `ScopeHash`.
4. **Nested Scope Boundary Ownership**: Under default `exclusive` nesting, a child Scope owns its span `[child.start..child.end]`, and the enclosing parent Scope replaces that span with a deterministic stub `<<@scope:<child_id>>>` (without embedding the child's hash or body). Internal edits inside a child do not cause cascading invalidation of enclosing module/class scopes, while adding, removing, or renaming child scopes updates the parent Scope hash.
5. **Non-Recursive & Cycle-Safe**: Mutual recursion (`A <-> B`) converges cleanly because `ScopeHash` never depends on another Scope's hash.

---

## 6. CLI Commands

- `mela init [--lang <locale>] [--ignore <glob>...]`: Initialize `.mela/config.toml` and `.mela/prompt.md` (default natural language `en`).
- `mela status [--untracked] [--all-symbols] [--format text|json]`: Report project health, governed vs. ignored file counts, Scope/Reference sync statistics, and leaf-first brownfield onboarding candidates.
- `mela check [--format text|json] [--strict]`: Validate scopes, intents, hashes, references, unreferenced AST calls, and external dependency manifests, emitting exact `line N:` source snippets and target 1-line Intent summaries on stale references.
- `mela search <query>... [--any] [--format text|json]`: Search Scope IDs, file paths, Intents, `@ref` rationales, innermost Scope body lines, and untracked AST symbols using case-insensitive regex / `|` OR-alternation.
- `mela hash [<scope>...] [--write] [--format text|json]`: Compute or update Scope hashes in-place (never rewrites Reference hashes) and report affected callers with exact `line N:` `@ref` snippets.
- `mela inspect <scope> [--format text|json]`: Inspect a Scope's metadata, hierarchy, dependencies, and incoming references.
- `mela context [<scope>] [--depth N] [--reverse] [--tokens N] [--format text|json|markdown]`: Token-budgeted hierarchical context (default compact `1800`-token overview at root) and reverse-impact query for AI agents.
- `mela graph [--depth N] [--focus <scope>] [--direction both|down|up] [-i | --expand none|summary|full] [--format text|json|mermaid|dot|markdown] [-o file]`: Generate dependency and architecture graphs (optionally expanding `file:line`, `Intent`, and call `@ref` rationales) for terminal, JSON, Mermaid, Graphviz DOT, or Markdown architecture atlases (`-o ARCHITECTURE.md`).
- `mela prompt [--bootstrap] [--write]`: Output or regenerate the active AI workflow prompt or the brownfield incremental onboarding guide (`--bootstrap`).

---

## 7. Verification Boundary & Overhead Trade-off (`mela` vs. `melao`)

Meta-lang is designed for AI coding agents and human engineers—both of whom possess semantic comprehension—rather than replacing a language compiler:

1. **Deterministic Contract Layer (`Error` in `mela check` & `--strict`)**:
   - Verifies local `ScopeHash` freshness, `@ref` / `@implements` target existence and stale-hash propagation, unique Scope identities, and configured Intent constraints.
   - Runs in streaming linear time with **100% precision (zero false positives)** across both `mela` and `melao`.
2. **Lightweight Heuristic Call Layer (`Warning` by default, even under `--strict`)**:
   - `mela`'s Tree-sitter adapters resolve common direct, constructor, and self/type-qualified calls at near-zero AST cost (~99% practical coverage) while intentionally refusing to guess receiver types on arbitrary local variables.
   - Because forcing fake `@ref` edges pollutes architecture graphs, `UnreferencedCall` stays a non-blocking warning unless `unreferenced_call_severity = "error"` is explicitly configured, and any residual false positive can be silenced locally with `@ref.ignore <name> [: <reason>]`.
3. **Near-Zero Runtime Footprint**:
   - `melao` omits AST parsing altogether for zero extra program overhead across any language.
   - `mela` performs at most one AST parse per relevant file and skips AST work on unannotated files whenever project-wide symbol rules (`require_fn_scope`) are disabled.
