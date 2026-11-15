# Meta-lang Annotation & Hash Specification (`v0.1`)

> **Specification Series**: `0.1` (`annotation_spec = "0.1"` in `.mela/config.toml`)  
> **Decoupling Guarantee**: Source-code comments **never** carry specification or software version numbers. All version declarations live exclusively inside `.mela/` (see [`DATA_SPEC.md`](DATA_SPEC.md)). Upgrading the `mela` CLI binary (`v0.1.0 -> v0.1.x -> v0.2.x`) preserves 100% `ScopeHash` stability for any workspace declaring `annotation_spec = "0.1"`.

---

## 1. Minimalist Comment Philosophy

Annotations must stay **concise, high-signal, and zero-ceremony**:

- Prefer **1–3 short lines** of non-obvious `Intent` (purpose, architectural why, key invariant) over restating signatures or code line-by-line.
- Use `@ref default <target> <hash>` whenever the reason for a call is self-evident from context.
- Never embed tool version tags, timestamps, or boilerplate section headers unless explicitly required by project configuration.

---

## 2. Comment Carriers & Literal Masking

Directives are recognized inside line or block comments beginning with `#`, `//`, `///`, `//!`, `--`, `/* ... */`, or `<!-- ... -->` (using configurable `tag_prefix`, default `"@"`).

To prevent false positives in documentation and string templates:
- Fenced code blocks (` ``` ` / `~~~`) in Markdown files are masked.
- Raw strings, multiline string literals, and docstrings in AST-supported languages (`rust`, `python`, `go`, `typescript`, `javascript`) are masked prior to directive scanning.

---

## 3. Normative Directives

### 3.1 Scope Declarations

| Form | Syntax | Governed Span (`Boundary`) |
|---|---|---|
| Header-attached | `@scope <id> [kind=<k>]` | Header comment block through the end of the immediately following AST declaration (or fallback block in `zero` mode) |
| Explicit block | `@scope.begin <id> [kind=<k>]` ... `@scope.end [<id>]` | Start of `@scope.begin` line through end of `@scope.end` line |
| Whole-file | `@scope.file <id> [kind=<k>]` | Entire source file (`1..=EOF`) |

Optional Scope metadata lines inside the header block:
- `@hash sha256:<hex>` (or `@hash pending` prior to running `mela hash --write`)
- `@parent <parent_scope_id>`
- `@implements <spec_scope_id> [sha256:<hex>]`

### 3.2 Reference Declarations

| Form | Syntax | Notes |
|---|---|---|
| Minimal shorthand | `@ref default <target> <version>` | Self-evident call; requires zero prose lines |
| Single-line rationale | `@ref <target> <version> : <reason>` | Concise inline rationale (usable in Scope headers or above call sites) |
| Leading block | `@ref <target> <version>` + comment line(s) | Multi-line rationale immediately preceding call site |
| Wrapped block | `@ref.begin <target> <version>` ... `@ref.end` | Explicit multi-statement dependency block |
| External package | `@ref [default] <pkg>@<ver>` (or `<eco>:<pkg>@<ver>`) | Verified against lockfiles/manifests (`Cargo.lock`, `pyproject.toml`, `go.mod`, `package.json`) |

**Authority Invariant**: `<version>` on `@ref` and `@implements` is authored and updated **only** by the AI or human developer after verifying target behavior—never auto-rewritten by `mela`.

### 3.3 Selective Opt-Out Directives

- `@scope.ignore-file` (near the top of a file): Excludes the entire file from `mela` governance.
- `@scope.ignore` (immediately above a symbol or test module): Exempts that symbol and calls within it from `mela` governance.
- `@ref.ignore <symbol_or_scope> [: <reason>]` (inside a Scope header or inline): Suppresses heuristic `UnreferencedCall` hints without adding false edges to the dependency graph.

---

## 4. Normative `ScopeHash` Calculation (`v0.1`)

Given governed source text and Scope `S`, `ScopeHash(S) = "sha256:" + hex(SHA-256(Normalize(S)))[0..hex_length]` (default `hex_length = 16`):

1. **BOM & Line Endings**: Strip leading UTF-8 BOM (`U+FEFF`), convert `\r\n` and `\r` to `\n`, and trim trailing spaces/tabs (`' '`, `'\t'`) from each line.
2. **Exclusive Nested Child Stubbing**: When `nested_boundary = "exclusive"` (default), replace each strictly nested child Scope span `[child.start..child.end]` with the single deterministic line `<<@scope:<child.id>>>` (excluding the child's body and hash).
3. **Self-Hash Stripping**: Omit standalone unmasked `@hash ...` comment lines completely so `mela hash --write` is strictly idempotent.
4. **Reference Version Token Stripping**: On unmasked `@ref`, `@ref.begin`, and `@implements` lines, strip only the version/hash token (`sha256:[0-9a-fA-F]+`, `pending`, `<reference>`, or `@<ver>`) and collapse adjacent horizontal whitespace, while **preserving** directive keywords, `default`, target ID, and `: <reason>` text.
   - Consequence: Updating only a Reference Hash inside caller `B` **never** changes `ScopeHash(B)`.
5. **Canonical Termination**: Join retained lines with `\n` and terminate with a single trailing `\n` (empty input hashes `""`).
