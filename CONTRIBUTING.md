# Contributing to Meta-lang

Welcome! This guide helps collaborators orient quickly in the `meta-lang` (`mela` / `melao`) codebase, verify changes locally, and uphold core system invariants.

---

## 1. Quick Orientation & Local Hook Setup (No Remote CI Required)

After cloning, enable the repository's version-controlled Git hooks (`pre-commit` + `pre-push`) so formatting, `clippy`, tests, and `mela check --strict` run automatically before code reaches the remote:

```bash
make hooks        # Sets `git config core.hooksPath .githooks`
make check        # Runs the full CI-equivalent gate locally anytime
```

`meta-lang` tracks its own design specifications ([`DESIGN.md`](DESIGN.md)) and Rust module dependencies using `mela`. After building, try:

```bash
cargo build --release
./target/release/mela status
./target/release/mela context
./target/release/mela search "ScopeHash|validate_project"
./target/release/mela check --strict
```

---

## 2. Crate Architecture

The pipeline is intentionally modular and deterministic (no background daemons, no database, no network calls):

```text
Source & Spec Files
   │
   ▼
src/scanner.rs          Universal comment-directive scanner (`@scope`, `@hash`, `@ref`, `@implements`)
   │
   ├──► src/adapter/zero.rs        Language-agnostic `melao` boundary & symbol resolver
   └──► src/adapter/treesitter.rs  AST boundary, call-site & literal-masking adapters (Rust/Py/Go/TS/JS)
   │
   ▼
src/index.rs            Project walker (`.melaignore` + static glob pruning) & hierarchy resolver
   │
   ├──► src/hash.rs     `Normalize(ScopeContent)` + `ScopeHash` calculator & bottom-up `--write` engine
   ├──► src/external.rs Lockfile / manifest version verifier (`Cargo.lock`, `pyproject.toml`, `go.mod`, `package.json`)
   ├──► src/validator.rs Deterministic rule & stale-reference checker with `line N:` source snippets
   └──► src/graph.rs    Tarjan SCC cycle detector, bidirectional navigator & token-budgeted context builder
            │
            ▼
       src/render/      Terminal (`text.rs`), Mermaid & Graphviz DOT (`mermaid.rs`), JSON
```

---

## 3. Non-Negotiable Core Invariants

When modifying `mela`, preserve these invariants:

1. **Never Auto-Rewrite Reference Hashes**: `mela hash --write` updates `@hash` declarations on **Scopes** only. `@ref` and `@implements` hashes represent semantic verification by an AI or human author and must **never** be silently rewritten by the CLI.
2. **Non-Cascading `ScopeHash`**: Updating only the version/hash token inside a `@ref` or `@implements` directive in Scope `B` must **not** alter `B`'s own `ScopeHash` (whereas editing the `: <reason>` rationale or code body **must** alter `B`'s `ScopeHash`).
3. **Zero-Mode Parity (`melao`)**: Every core workflow (`init`, `check`, `hash`, `search`, `context`, `graph`) must continue working in `--zero` mode using explicit `@scope.begin` / `@scope.end` markers without requiring a Tree-sitter grammar.
4. **Zero-Waste CLI Output**: Keep default CLI outputs token-efficient and directly actionable (include `Root: /abs/path`, exact `file:start-end` spans, and `line N:` snippets on stale `@ref` diagnostics so AI agents do not waste extra `read_file` or `rg` calls).

---

## 4. Adding a New Language Adapter

1. Add the `tree-sitter-<lang>` grammar crate to [`Cargo.toml`](Cargo.toml).
2. Implement symbol extraction (`SymbolInfo`), AST call extraction (`CallSite`), and raw/multiline string literal masking (`masked_Byte_ranges`) in [`src/adapter/treesitter.rs`](src/adapter/treesitter.rs).
3. Register the file extensions in [`src/adapter/mod.rs`](src/adapter/mod.rs) and default adapter list in [`src/config.rs`](src/config.rs).
4. Add external manifest/lockfile parsing in [`src/external.rs`](src/external.rs) if applicable.
5. Add integration tests in [`tests/integration_tests.rs`](tests/integration_tests.rs).

---

## 5. Pre-PR Verification Checklist

Before pushing to `main` or opening a pull request, run:

```bash
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --all-targets
cargo run --bin mela -- check --strict
cargo run --bin mela -- --root examples/auth_service check --strict
```

If modifying prompt templates ([`prompts/`](prompts/)) or CLI query ergonomics (`search`, `context`, `check`, `hash`), create a git branch checkpoint (`checkpoint/...`) and run an A/B check with [`benchmarks/httpx/verify_httpx.py`](benchmarks/httpx/verify_httpx.py) + [`benchmarks/collect_telemetry.py`](benchmarks/collect_telemetry.py) to verify there are no token or tool-call regressions.

---

## Publishing Releases

Once `workflow_dispatch` is on `main`, run the Release workflow manually and
select the branch containing the release candidate and workflow. A manual run
checks all six native targets and uploads one archive per target. Download
and extract those artifacts for smoke tests before tagging.

Pushing a stable version tag `vX.Y.Z` triggers publication. When ready, use
`git tag -s vX.Y.Z <commit>` and verify it with `git tag -v vX.Y.Z`. Use a
signing key registered with GitHub and match the package version in
`Cargo.toml`. Leave existing public tags in place and use a new version for
a replacement release. Rerunning an older run uses its original workflow
and commit.

The workflow verifies that the signed tag points to the triggering commit,
builds that commit, and checks for exactly the six expected archives. It
uploads the archives and `SHA256SUMS` to a draft, then rechecks the same tag
object before making the release public.

Rerunning a build replaces its target artifact in that run. If artifacts
expired, rerun all jobs to recreate the complete set. If publication stopped
after creating a draft, inspect its tag, assets, and checksums before deciding
how to recover. The workflow stops on an existing draft or published release.

## License

Contributions are licensed under the [Apache License, Version 2.0](LICENSE).
