# Meta-lang (`mela` / `melao`)

**Meta-lang** is an AI-native, language-agnostic code intent and dependency tracking system written in Rust.

It enables AI coding agents (and humans) to leave behind structured, verifiable, high-signal design intent (`Intent`) directly alongside code and specifications, while using deterministic **local Scope hashes** (`Hash`) to detect upstream behavioral or architectural changes without building a compiler or imposing rigid `ack` state machines.

---

## Key Features

- **Dual Binaries (`mela` & `melao`)**:
  - `mela`: Full multi-language CLI combining the universal directive scanner with built-in **Tree-sitter** adapters for **Rust**, **Python**, **Go**, **TypeScript**, and **JavaScript**, plus HTML-comment **Markdown** specs.
  - `melao` (`meta-lang-zero`): Pure language-agnostic CLI preset (`--zero` mode) that works across *any* programming language using comment markers (`#`, `//`, `--`, `/* ... */`, `<!-- ... -->`).
- **Clear AI vs. Tool Division of Labor**:
  - `mela hash --write` automatically computes and updates **Scope Hashes** from normalized governed content.
  - **Reference Hashes** (`@ref` / `@implements`) are **never** silently rewritten by `mela`—the AI updates them explicitly after verifying call semantics and upstream changes.
- **Non-Cascading, Cycle-Safe Hash Protocol**:
  - Updating only a Reference Hash inside caller `B` does **not** mutate `B`'s own `ScopeHash`, preventing pointless hash cascades across `A -> B -> C`.
  - Exclusive nested boundaries (`<<@scope:child>>`) prevent leaf edits from needlessly invalidating parent module/class wrappers, while detecting structural additions/renames.
  - Mutual recursion (`A <-> B`) converges cleanly and is grouped via Tarjan Strongly Connected Components (SCC).
- **Rich Query & Visualization Interfaces**:
  - `mela context` provides token-budgeted (`--tokens <N>`) top-down and reverse-impact (`--reverse`) architectural context for AI agents.
  - `mela graph` exports terminal trees, JSON, Mermaid, Graphviz DOT, and a **zero-dependency interactive HTML Explorer** (`mela graph -o graph.html`).
- **Configurable Natural Language**:
  - Defaults to English (`en`), with natural language configurable per project (e.g., `mela init --lang zh-CN` or `[intent] language = "..."` in `.mela/config.toml`).

---

## Installation & Build

```bash
cargo build --release
# Binaries:
#   target/release/mela
#   target/release/melao
```

Or install locally via Cargo:

```bash
cargo install --path .
```

---

## Quick Start

### 1. Initialize a Project

```bash
mela init                     # Default: English prompt + auto language adapters
mela init --lang zh-CN        # Optional: Chinese prompt & Intent language
melao init                    # Language-agnostic zero mode
```

This creates `.mela/config.toml` and `.mela/prompt.md`. Print the active AI prompt anytime with:

```bash
mela prompt
```

### 2. Annotate Specs, Scopes, and References

**High-level Spec (`DESIGN.md`)**:
```markdown
<!-- @scope.begin spec.auth kind=spec -->
<!-- @hash sha256:9b28d374e1475558 -->
## Authentication Contract
Every private endpoint must verify HMAC-SHA256 JWT signatures and `exp` claims before touching storage.
<!-- @scope.end spec.auth -->
```

**Implementation (`src/auth.py`)**:
```python
# @scope auth.verify_token
# @hash sha256:2aeca1a670dee1ca
# @implements spec.auth sha256:9b28d374e1475558
# Validate bearer token signature and expiration before returning subject claims.
def verify_token(token: str, secret: str) -> str:
    # @ref default pyjwt@2.9.0
    claims = jwt.decode(token, secret, algorithms=["HS256"])
    return claims["sub"]
```

**Caller (`src/api.py`)**:
```python
# @scope api.get_my_profile
# @hash sha256:e743a539c18f2caf
# Authenticate request token and return the caller's profile record.
def get_my_profile(token: str, secret: str, data_dir: Path) -> dict:
    # @ref auth.verify_token sha256:2aeca1a670dee1ca
    # Enforce spec.auth requirement before accessing private user storage.
    user_id = verify_token(token, secret)

    # @ref default storage.load_profile sha256:12a86e4e16d5e778
    return load_profile(data_dir, user_id)
```

### 3. Compute Scope Hashes & Validate

```bash
# Compute and write Scope @hash fields in-place (never touches Reference hashes)
mela hash --write

# Validate all Scopes, Intents, Reference hashes, AST calls, and external dep versions
mela check
mela check --format json
```

### 4. Query Context & Explore Architecture

```bash
# Inspect a single Scope's Intent, hashes, callers, and callees
mela inspect auth.verify_token

# Bird's-eye top-down context for AI onboarding (with optional token budget)
mela context --depth 2 --tokens 2000

# Reverse impact analysis (who calls or depends on this Scope, up to higher-level Specs)
mela context auth.verify_token --reverse

# Render terminal, Mermaid, JSON, or interactive HTML dependency & design graphs
mela graph --depth 4
mela graph -o architecture.html
```

Try these commands directly on the bundled example project:

```bash
cargo run --bin mela -- --root examples/auth_service check
cargo run --bin mela -- --root examples/auth_service context --depth 2
cargo run --bin mela -- --root examples/auth_service graph -o /tmp/auth_graph.html
```

---

## Project Structure

- [docs/SPEC.md](docs/SPEC.md) — Complete Meta-lang design & hash normalization specification
- [prompts/](prompts/) — Built-in reusable AI workflow prompt templates (`default_en.md`, `default_zh.md`)
- [examples/auth_service/](examples/auth_service/) — Complete Spec-to-Code showcase project
- `src/`
  - `scanner.rs` — Universal multi-comment directive scanner
  - `adapter/` — `zero` language-agnostic mode + Tree-sitter AST adapters (`rust`, `python`, `go`, `ts`/`js`)
  - `hash.rs` — Deterministic `Normalize` + `ScopeHash` engine & bottom-up in-place writer
  - `external.rs` — Lockfile & manifest version verifier (`Cargo.lock`/`Cargo.toml`, `pyproject.toml`/`requirements.txt`, `package.json`, `go.mod`)
  - `index.rs` — Unified project indexer & hierarchy resolver (`Contains`, `Implements`, `Depends`)
  - `validator.rs` — Deterministic rule & hash consistency checker
  - `graph.rs` — Tarjan SCC cycle detector, bidirectional navigator, and token-budgeted context builder
  - `render/` — Terminal text, JSON, Mermaid, Graphviz DOT, and interactive HTML explorer

## License

[Apache-2.0](LICENSE)
