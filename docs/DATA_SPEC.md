# Meta-lang Workspace Data Specification (`.mela` `v0.1`)

> **Specification Series**: `0.1` (`data_spec = "0.1"` in `.mela/config.toml`)  
> **Purpose**: Defines the on-disk layout of `.mela/`, `.melaignore`, configuration schema, version declarations, cache format, and machine-readable CLI JSON outputs.

---

## 1. Three-Axis Version Decoupling

All version declarations live inside `.mela/config.toml` under `[versions]` (and are echoed in `.mela/cache.json` and `mela status`—**never** inside source-code comments):

```toml
[versions]
annotation_spec = "0.1"
data_spec = "0.1"
cli = "0.2.2"
```

| Axis | Field / Source | Current Series | Compatibility & Upgrade Semantics |
|---|---|---|---|
| **Software Version** | `mela --version` / `versions.cli` | `0.2.x` (`0.2.2`) | Tracks CLI binary releases (performance, UX, new Tree-sitter grammars, bugfixes). Upgrading `mela` does **not** invalidate existing comments or `.mela/` files. |
| **Annotation Spec** | `versions.annotation_spec` | `0.1` | Pins directive syntax and `Normalize(ScopeContent)` hash rules ([`ANNOTATION_SPEC.md`](ANNOTATION_SPEC.md)). Guarantees deterministic `ScopeHash` values across CLI updates. |
| **Workspace Data Spec** | `versions.data_spec` | `0.1` | Pins `.mela/config.toml`, `.mela/cache.json`, and `--format json` schemas. Missing `[versions]` tables default to `0.1` for backward compatibility; unsupported major/minor versions raise `UNSUPPORTED_SPEC_VERSION`. |

---

## 2. Directory & File Layout

```text
<project-root>/
├── .melaignore            # Optional gitignore-style path/directory exclusions (tracked in VCS)
└── .mela/
    ├── config.toml        # Normative project & rule configuration (tracked in VCS)
    ├── prompt.md          # Steady-state AI workflow prompt (tracked in VCS)
    ├── bootstrap.md       # Incremental brownfield onboarding prompt (tracked in VCS)
    └── cache.json         # Ephemeral derived index snapshot (gitignored)
```

---

## 3. `.mela/config.toml` Schema (`data_spec = "0.1"`)

| Section | Key Fields | Default | Description |
|---|---|---|---|
| `[versions]` | `annotation_spec`, `data_spec`, `cli` | `"0.1"`, `"0.1"`, `"0.2.2"` | Decoupled specification and initializing CLI versions |
| `[project]` | `name`, `include`, `exclude` | repo dir name | Glob filters with directory walk-time pruning |
| `[language]` | `mode` (`"auto"` \| `"zero"`), `adapters` | `"auto"` | Enables Tree-sitter AST adapters or pure comment `zero` mode |
| `[scope]` | `require_fn_scope` (`"none"` \| `"public"` \| `"all"`), `hierarchy_by_id`, `nested_boundary` | `"none"`, `true`, `"exclusive"` | Function coverage policy, dot-ID hierarchy inference, and child stubbing |
| `[annotation]` | `tag_prefix`, `allow_header_scope`, `allow_default_ref` | `"@"`, `true`, `true` | Custom prefix (e.g. `"@mela."`) and shorthand toggles |
| `[hash]` | `algorithm`, `hex_length` | `"sha256"`, `16` | Hash truncation length (`8..=64` hex chars) |
| `[validation]` | `check_calls`, `check_external_deps`, `unreferenced_call_severity`, `ignore_calls` | `true`, `true`, `"warning"` | AST call checking (non-blocking by default) and manifest verification policies |
| `[intent]` | `language`, `require_non_empty`, `max_lines`, `required_sections` | `"en"`, `true`, `0`, `[]` | Natural language (`en`, `zh-CN`, etc.) and conciseness limits (`0` = unlimited) |
| `[graph]` | `default_depth`, `detect_scc` | `3`, `true` | Traversal depth and Tarjan SCC cycle grouping |
| `[prompt]` | `file`, `focus_areas`, `extra_rules` | `".mela/prompt.md"` | Custom project rules injected into `mela prompt` |

Project indexing applies `.melaignore`, `.gitignore`, and `.ignore` from the workspace root through the file's parent, including when an include glob names a file directly or a focused check selects a nested directory. It skips machine-local Git exclusions such as `core.excludesFile` and `.git/info/exclude`.

An eligible symlink to a regular file is indexed under the symlink's workspace path and follows that path's include and ignore rules. The walker skips directory symlinks and dangling symlinks, including when a configured include names a descendant of a directory symlink. CLI focus arguments resolve to canonical workspace paths before indexing.

An error walking an eligible directory, parsing workspace ignore rules, or reading an eligible source file aborts index construction. `mela check`, including `--strict`, reports the path on stderr and exits with code `2`. Focused checks still index the project for cross-file references, and configured exclusions apply before source files are read.

Heuristic call hints resolve candidates within the same language family. TypeScript, TSX and JavaScript share a family. Explicit `@ref` and `@implements` can link across languages.

---

## 4. `.mela/cache.json` & JSON CLI Contracts (`data_spec = "0.1"`)

- **`.mela/cache.json`**: Written automatically when `.mela/` exists; contains `data_spec`, `annotation_spec`, `cli_version`, `scanned_files`, `scopes`, `references`, and `edges`. Always safe to delete and regenerate.
- **Machine-Readable CLI Subcommands (`--format json`)**:
  - `mela status --format json`: Emits `cli_version`, `annotation_spec`, `data_spec`, Scope/Reference sync counts, and untracked symbol candidates.
  - `mela check --format json`: Emits `root`, `valid`, `diagnostics` (`severity`, `code`, `message`, `file`, `line`, `scope_id`, `hint`), and `snippets` (`"file:line" -> raw_source_line`).
  - `mela hash [--write] --format json`: Emits `root`, `updated_count`, and per-Scope `computed_hash` + `stale_callers` (`caller`, `location`, `declared_version`, `source_line`).
  - `mela search <q> [--text] --format json`, `mela inspect <s> [--code --with-deps --with-callers] --format json`, `mela impact [--base <ref> | --staged] [--code] --format json`, `mela context --format json`, `mela graph --format json`: Emit structured `Scope`, `TextSearchHit`, `InspectView`, `ImpactReport`, `GraphNode`, `GraphEdge`, and `SccGroup` records.
