// @scope.file core.prompt
// @hash sha256:ad10cdb1912c16b7
// @implements spec.brownfield sha256:b5e3c80c093ce6c4
// Renders localized (`en`/`zh`) workflow prompts (`mela prompt` and `--bootstrap`).

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Result;

use crate::config::{AdapterMode, MelaConfig};

pub const BOOTSTRAP_FILE: &str = "bootstrap.md";

pub fn render_prompt(cfg: &MelaConfig, bin_name: &str) -> String {
    let lang = cfg.intent.language.trim().to_ascii_lowercase();
    if lang.starts_with("zh") {
        render_prompt_zh(cfg, bin_name)
    } else {
        render_prompt_en(cfg, bin_name)
    }
}

pub fn render_bootstrap_prompt(cfg: &MelaConfig, bin_name: &str) -> String {
    let lang = cfg.intent.language.trim().to_ascii_lowercase();
    if lang.starts_with("zh") {
        render_bootstrap_zh(cfg, bin_name)
    } else {
        render_bootstrap_en(cfg, bin_name)
    }
}

fn render_prompt_en(cfg: &MelaConfig, bin_name: &str) -> String {
    let pfx = if cfg.annotation.tag_prefix.is_empty() {
        "@"
    } else {
        cfg.annotation.tag_prefix.as_str()
    };

    let scope_mode_note = match cfg.language.mode {
        AdapterMode::Zero => format!(
            "This project runs in `zero` (language-agnostic) mode: prefer explicit `{pfx}scope.begin <id> ... {pfx}scope.end` blocks or whole-file `{pfx}scope.file <id>`."
        ),
        AdapterMode::Auto => format!(
            "Language adapters are enabled: prefer concise header `{pfx}scope <id>` directly above declarations (functions, structs, classes, modules), or `{pfx}scope.begin <id> ... {pfx}scope.end` for arbitrary code regions."
        ),
    };

    let lang_directive = if cfg.intent.language.eq_ignore_ascii_case("en")
        || cfg.intent.language.eq_ignore_ascii_case("en-us")
        || cfg.intent.language.eq_ignore_ascii_case("english")
    {
        "Write all Intent comments in concise, clear **English**.".to_string()
    } else {
        format!(
            "Write all Scope and Reference Intent prose in **`{}`**.",
            cfg.intent.language
        )
    };

    let required_sections = if cfg.intent.required_sections.is_empty() {
        String::new()
    } else {
        format!(
            "\n- Every Scope Intent MUST include these sections: {}\n",
            cfg.intent.required_sections.join(", ")
        )
    };

    let max_lines = if cfg.intent.max_lines > 0 {
        format!(
            "\n- Keep each Scope Intent under {} lines.\n",
            cfg.intent.max_lines
        )
    } else {
        String::new()
    };

    let focus = if cfg.prompt.focus_areas.is_empty() {
        String::new()
    } else {
        let items = cfg
            .prompt
            .focus_areas
            .iter()
            .map(|f| format!("- {f}"))
            .collect::<Vec<_>>()
            .join("\n");
        format!("\n### Project Focus Areas\n{items}\n")
    };

    let extra = if cfg.prompt.extra_rules.is_empty() {
        String::new()
    } else {
        let items = cfg
            .prompt
            .extra_rules
            .iter()
            .map(|r| format!("- {r}"))
            .collect::<Vec<_>>()
            .join("\n");
        format!("\n### Custom Project Rules\n{items}\n")
    };

    format!(
        r#"# Meta-lang AI Workflow & Annotation Specification ({project_name})

This project uses `{bin}` to maintain structured design intent (`Intent`) and deterministic local dependency hashes (`Hash`). Follow this specification whenever reading, authoring, or modifying code.

## 1. Division of Responsibilities

1. **Scope**: Declare a `Scope` with meaningful `Intent` across all implementation modules, types, functions, key regions, and high-level specs.
   - {scope_mode_note}
   - **Aim for comprehensive implementation coverage**: whenever you author new implementation code or modify/investigate an untracked implementation module, add `{pfx}scope` + `Intent` + `{pfx}ref` annotations so coverage steadily converges to 100% of production code.
   - **Scope Hashes are computed automatically via `{bin} hash --write`**. Never compute SHA-256 hashes manually.
2. **Reference**: Declare `{pfx}ref` whenever calling or depending on another `Scope` or tracked external package (and `{pfx}implements` when realizing a higher-level spec/design scope).
   - **Reference Hashes MUST be explicitly written and updated by you (the AI)**. `{bin}` never silently overwrites Reference Hashes.
   - Before writing or updating a Reference Hash, confirm you understand the target's contract and any upstream changes. If the target is already in your context window, update the Reference directly without re-reading files.
   - Exclude only non-implementation artifacts (generated files, vendor directories, build outputs, test fixtures) via `.melaignore` / `[project] exclude`, or rare explicit `{pfx}scope.ignore` / `{pfx}scope.ignore-file` exemptions—never treat untracked production code as permanently out of scope.

## 2. Annotation Syntax

### 2.1 Declaring a Scope
```python
# {pfx}scope auth.verify_token
# {pfx}hash sha256:<generated>
# {pfx}implements spec.auth sha256:<spec_hash>
# {pfx}ref default pyjwt@2.9.0
# Verify bearer token HMAC-SHA256 signature and `exp` claim; reject malformed or expired tokens.
def verify_token(token: str, secret: str) -> str:
    ...
```
- Explicit wrapped block (any language): `{pfx}scope.begin <id> [kind=<k>] ... {pfx}scope.end [<id>]`.
- High-level Markdown specs (`DESIGN.md`, `SPEC.md`): wrap sections in `<!-- {pfx}scope.begin spec.auth kind=spec --> ... <!-- {pfx}scope.end -->`.
- Place `{pfx}implements` on the top-level realizing class/module/entry function rather than repeating it on every child method inside the same class.
- **Coexisting with JSDoc / Go doc / `rustdoc`**: When a declaration already has a doc comment (`/** ... */`, `///`, or Go `// Name ...`), place the `{pfx}scope` header block **above** the doc comment (separated by a blank line in Go so `gofmt` and doc tooling stay untouched; `{bin}` still binds across doc comments and blank lines to the declaration below).

### 2.2 Declaring References & Hash-Cascade Invariance
- **Key Hash Rule**: Adding or removing a `{pfx}ref` line (or editing its `: <reason>`) changes that Scope's `ScopeHash`, whereas **updating only the hash token on an existing `{pfx}ref` / `{pfx}implements` line (`pending` -> `sha256:...`, or `old` -> `new`) NEVER changes the caller's `ScopeHash`**. Always declare all known `{pfx}ref` lines up front (using `pending` if a target hash is not computed yet) before running `{bin} hash --write`.
- You can place `{pfx}ref` either **grouped in the Scope header** (ideal when a function has several dependencies and you want an uncluttered body) or **at the call site**:
- **Single-line with rationale**:
  ```python
  # {pfx}ref auth.verify_token sha256:<target_hash> : Authenticate caller before reading private profile
  claims = verify_token(token)
  ```
- **Multi-line block or wrapped `{pfx}ref.begin ... {pfx}ref.end`**:
  ```python
  # {pfx}ref auth.verify_token sha256:<target_hash>
  # Authenticate caller before reading private profile.
  claims = verify_token(token)
  ```
- **`default` shorthand** (when call purpose is self-evident; hash is still mandatory):
  ```python
  # {pfx}ref default storage.load_profile sha256:<target_hash>
  ```
- **External dependency**: `# {pfx}ref default pyjwt@2.9.0`
- **Suppressing intentional call hints**: `# {pfx}ref.ignore <symbol_or_scope> [: <reason>]` silences heuristic `UnreferencedCall` warnings without adding artificial edges to the architecture graph (`UnreferencedCall` stays a non-blocking warning by default even under `--strict`).

## 3. Intent Quality Guidelines

- {lang_directive}
- **High signal, zero filler**: Explain *what* responsibility the unit owns, *why* a design/abstraction/algorithm was chosen, and non-obvious invariants, edge cases, security properties, or performance trade-offs.
- **Never restate syntax**: Do not repeat facts obvious from the function signature or code lines. Prefer `{pfx}ref default` when a call's purpose is obvious.{required_sections}{max_lines}{focus}{extra}
## 4. Standard CLI Workflow

1. **Explore Surgically (Save Tokens)**:
   - Run `{bin} graph -i` (topology + `file:start-end` + 1-line Intent/reason), `{bin} context` (architecture overview), or `{bin} search "termA|termB"` (case-insensitive regex, `|` alternation, `camelCase`<->`snake_case` matching, and inner AST symbol spans inside `{pfx}scope.file` / class Scopes) BEFORE broad `grep` or full-file reads.
   - `{bin} graph`, `{bin} context`, and `{bin} search` emit workspace `Root:` plus exact `file:start-end` spans: read only those targeted line ranges (`StartLine`..`EndLine`) instead of loading entire large files.
   - Drill into callers/impact with `{bin} context <scope> --reverse` or `{bin} inspect <s1> [<s2>...]`.
2. **Create Code**: Write implementation + Scope Intent + `{pfx}ref` -> run `{bin} hash --write` -> fill in any newly created target hashes -> run `{bin} check`.
3. **Modify Existing Code (Zero-Waste Sync)**:
   - Edit code, update Scope Intent if behavior or invariants changed, and include any newly added `{pfx}ref` lines up front (use `pending` if a new target hash does not exist yet).
   - Run your language formatter / compiler / test suite FIRST (e.g., `gofmt`, `tsc`, `cargo check`, unit tests) so code edits and formatting are completely settled before syncing hashes.
   - Run `{bin} hash --write` once: `{bin}` refreshes modified Scope hashes and prints both any scope-local issues (`EmptyScopeIntent`, `UnreferencedCall`) and affected caller `line N:` `{pfx}ref` snippets. If `{bin} hash --write` reports scope-local issues on a Scope, fix those first and re-run `{bin} hash --write` before finalizing caller `{pfx}ref` hashes; otherwise update each stale `{pfx}ref` hash directly in one pass and run `{bin} check` once at the end (avoid chaining `{bin} hash --write && {bin} check --strict` before updating stale `{pfx}ref`s).
"#,
        project_name = cfg.project.name,
        bin = bin_name,
        pfx = pfx,
        scope_mode_note = scope_mode_note,
        lang_directive = lang_directive,
        required_sections = required_sections,
        max_lines = max_lines,
        focus = focus,
        extra = extra,
    )
}

fn render_bootstrap_en(cfg: &MelaConfig, bin_name: &str) -> String {
    let pfx = if cfg.annotation.tag_prefix.is_empty() {
        "@"
    } else {
        cfg.annotation.tag_prefix.as_str()
    };

    format!(
        r#"# Meta-lang Bootstrap & Progressive Full-Coverage Guide ({project_name})

Use this guide when initializing `{bin}` in an **existing (brownfield) repository** and systematically expanding coverage until **every production implementation module and symbol is governed by `{bin}`**.

## Core Principle: Progressive Rollout Toward Full Implementation Coverage

**The goal is complete `{bin}` coverage across all implementation code—not leaving most of the codebase permanently untracked.** Roll out annotations **progressively** (layer by layer, module by module, or alongside feature/bugfix work) so each pass stays clean, accurate, and verifiable without stalling delivery. Reserve `.melaignore`, `[project] exclude`, and `{pfx}scope.ignore*` strictly for non-implementation artifacts (generated code, vendor/third-party trees, build outputs, snapshots/fixtures), not for skipping real implementation files.

## Step-by-Step Progressive Onboarding Workflow

### Step 1: Initialize & Exclude Non-Implementation Noise
1. If `.mela/` is not initialized yet, initialize with ignore patterns for non-implementation directories in one command, e.g.:
   `{bin} init --ignore vendor/ --ignore dist/ --ignore generated/`
2. Run `{bin} status --untracked` to inventory all unannotated implementation files and public symbols across the repository—this is your progressive coverage backlog.
3. Put only generated files, vendor directories, build artifacts, and fixtures in `.melaignore` (gitignore syntax) or `[project] exclude`. Keep `[scope] require_fn_scope = "none"` while onboarding progressively, then tighten to `"public"` once your implementation backlog is cleared.

### Step 2: Anchor High-Level Architecture First (Top-Down)
1. Read the core entry points and domain modules to understand the *actual* architecture, invariants, and boundaries.
2. Create or annotate a concise `DESIGN.md` (using `<!-- {pfx}scope.begin spec.<area> kind=spec --> ... <!-- {pfx}scope.end -->`) capturing the system's domain contracts and invariants.
3. Run `{bin} hash --write` so high-level Spec hashes are generated immediately.

### Step 3: Onboard Implementation Modules Progressively with Zero Hash Churn
Work through the `{bin} status --untracked` backlog **module by module** (and whenever you modify or investigate any untracked implementation file, annotate it in the same pass). Because **adding a new `{pfx}ref` line changes a Scope's `ScopeHash`, whereas replacing `pending` with `sha256:...` on an existing `{pfx}ref` line NEVER changes the caller's `ScopeHash`**, follow either zero-churn pattern:
1. **Single-Pass `pending` Batching (Fastest for Multi-File / Cyclic Subsystems)**:
   - Write all `{pfx}scope` / `{pfx}scope.file`, `{pfx}hash pending`, `{pfx}implements spec.<area> <spec_hash>`, `Intent`, and every cross-scope `{pfx}ref [default] <target> pending` line up front across the current batch of implementation files.
   - Place `{pfx}scope` blocks **above** any existing JSDoc (`/** ... */`), `rustdoc` (`///`), or Go doc comments (leave a blank line before Go doc comments so `gofmt` never rewrites them; `{bin}` binds across blank lines and doc comments automatically).
   - Run `{bin} hash --write` once: every Scope immediately gets its **final** `ScopeHash`, and `{bin}` prints every `pending` reference with its exact `line N:` and `target is now sha256:...` hash so you can fill them in one pass without re-hashing.
2. **Leaf-First Rollout**:
   - Alternatively, annotate leaf/utility implementation Scopes first (including all of *their* outgoing `{pfx}ref` lines) -> run `{bin} hash --write` -> annotate upper callers with those final hashes -> run `{bin} hash --write`, repeating batch by batch until `{bin} status --untracked` reaches zero remaining implementation modules.

### Step 4: Verify, Audit Coverage & Make `{bin}` Your Default Agent Loop
1. Run `{bin} check --strict` and resolve any missing/mismatched hashes (add `{pfx}ref` for every true cross-scope dependency; use `{pfx}ref.ignore <sym_or_scope> : <reason>` only for verified non-dependencies).
2. Run `{bin} status --untracked`, `{bin} context --depth 2`, and `{bin} graph -i` after each rollout pass to track remaining implementation coverage and verify architectural clarity.
3. Use `{bin}` actively on every subsequent task—start exploration with `{bin} context`, `{bin} graph -i`, `{bin} search`, and `{bin} inspect` before broad `grep`/full-file reads, and follow `.mela/prompt.md` (`{bin} prompt`) to keep every new or touched implementation covered.
"#,
        project_name = cfg.project.name,
        bin = bin_name,
        pfx = pfx,
    )
}

fn render_prompt_zh(cfg: &MelaConfig, bin_name: &str) -> String {
    let pfx = if cfg.annotation.tag_prefix.is_empty() {
        "@"
    } else {
        cfg.annotation.tag_prefix.as_str()
    };

    let scope_mode_note = match cfg.language.mode {
        AdapterMode::Zero => format!(
            "本项目运行于 `zero`（语言无关）模式：请优先使用显式 `{pfx}scope.begin <id> ... {pfx}scope.end` 区块或整文件 `{pfx}scope.file <id>`。"
        ),
        AdapterMode::Auto => format!(
            "已启用语言 AST 适配器：优先在声明（函数、结构体、类、模块）正上方书写 `{pfx}scope <id>`，或对任意片段使用 `{pfx}scope.begin <id> ... {pfx}scope.end`。"
        ),
    };

    let required_sections = if cfg.intent.required_sections.is_empty() {
        String::new()
    } else {
        format!(
            "\n   - 每个 Scope Intent 必须包含以下段落：{}\n",
            cfg.intent.required_sections.join("、")
        )
    };

    let max_lines = if cfg.intent.max_lines > 0 {
        format!(
            "\n   - 每个 Scope Intent 请控制在 {} 行以内。\n",
            cfg.intent.max_lines
        )
    } else {
        String::new()
    };

    let focus = if cfg.prompt.focus_areas.is_empty() {
        String::new()
    } else {
        let items = cfg
            .prompt
            .focus_areas
            .iter()
            .map(|f| format!("- {f}"))
            .collect::<Vec<_>>()
            .join("\n");
        format!("\n### 项目关注重点\n{items}\n")
    };

    let extra = if cfg.prompt.extra_rules.is_empty() {
        String::new()
    } else {
        let items = cfg
            .prompt
            .extra_rules
            .iter()
            .map(|r| format!("- {r}"))
            .collect::<Vec<_>>()
            .join("\n");
        format!("\n### 项目自定义规则\n{items}\n")
    };

    format!(
        r#"# Meta-lang AI 协作与注释规范（{project_name}）

本项目使用 `{bin}` 管理代码设计意图（`Intent`）与局部依赖版本（`Hash`）。{scope_mode_note}

## 1. 核心职责划分

1. **Scope（管辖域）**：目标是为所有生产实现模块、类型、函数与高层规范建立 Scope 并编写高信息密度 Intent（语言：`{lang}`）。{required_sections}{max_lines}
   - **持续推进全面覆盖**：新增实现代码或修改/排查尚未纳管的实现模块时，应顺手补齐 `{pfx}scope`、`Intent` 与 `{pfx}ref`，使实现代码逐步收敛到全面覆盖。
   - **Scope Hash 由 `{bin} hash --write` 自动计算与回写**，切勿手算。
2. **Reference（引用）**：调用其他 Scope 或外部依赖时声明 `{pfx}ref`（实现高层 Spec 时声明 `{pfx}implements`）。
   - **Reference Hash 必须由 AI 显式填写与更新**（工具绝不静默覆盖）。
   - 支持单行说明 `{pfx}ref <target> <hash> : <调用理由>`、简写 `{pfx}ref default <target> <hash>`，且可将 `{pfx}ref` 集中写在函数 `{pfx}scope` 头部注释中以保持函数体整洁。
   - **关键防抖规则**：新增/删除 `{pfx}ref` 行（或修改 `: <理由>`）会改变本 Scope 的 `ScopeHash`，但**仅替换已有 `{pfx}ref` / `{pfx}implements` 行上的 Hash 值（如 `pending` -> `sha256:...`）绝不改变调用方自身的 `ScopeHash`**。若目标已有文档注释（JSDoc / `///` / Go doc），请将 `{pfx}scope` 块置于原文档注释**上方**（Go 中间空一行以兼容 `gofmt`）。
   - `.melaignore` 与 `{pfx}scope.ignore*` 仅用于排除生成代码、第三方依赖、构建产物等非实现噪音，切勿将真实业务逻辑长期留在未纳管状态；`{pfx}ref.ignore <符号或Scope> [: <理由>]` 仅用于确认非真实依赖的细粒度豁免。
{focus}{extra}
## 2. 标准 CLI 工作流（优先使用 `{bin}`）

1. **优先用 `{bin}` 探索与定位**：在广撒网 `grep` 或整文件通读之前，先运行 `{bin} graph -i`（拓扑 + `file:start-end` + 意图摘要）、`{bin} context`、`{bin} search "foo|bar"`（支持正则、`camelCase`<->`snake_case` 自动互匹及文件级 Scope 内部符号精确行区间）、`{bin} inspect <scope>` 与 `{bin} context <scope> --reverse` 精确定位目标代码及影响面。
2. **先验证代码再同步 Hash**：完成实现与注释（含为触及的未纳管实现补齐 `{pfx}scope` / `{pfx}ref` / `Intent`）后，**先执行格式化、编译与单测**使代码定型，再运行一次 `{bin} hash --write`（若输出提示本 Scope 存在缺漏 `Intent` 或 `UnreferencedCall`，先补齐并再次 `hash --write`；随后根据输出的 `line N:` 原文一次性更新下游过期 `{pfx}ref` Hash，切勿在更新下游 `{pfx}ref` 前串联执行 `hash --write && check --strict`）。
3. **最终校验与覆盖度巡检**：运行 `{bin} check --strict`，并用 `{bin} status --untracked` 持续推进剩余未纳管实现模块的补齐。
"#,
        project_name = cfg.project.name,
        bin = bin_name,
        pfx = pfx,
        lang = cfg.intent.language,
        scope_mode_note = scope_mode_note,
        required_sections = required_sections,
        max_lines = max_lines,
        focus = focus,
        extra = extra,
    )
}

fn render_bootstrap_zh(cfg: &MelaConfig, bin_name: &str) -> String {
    let pfx = if cfg.annotation.tag_prefix.is_empty() {
        "@"
    } else {
        cfg.annotation.tag_prefix.as_str()
    };

    format!(
        r#"# Meta-lang 存量项目初始化与逐步全面覆盖指南（{project_name}）

本指南用于将**已有项目**接入 `{bin}`，并**按模块逐步推进，最终实现全部生产实现代码的全面 `{bin}` 注释覆盖**。

## 核心原则：逐步推进，目标是全面覆盖

**不要把“分步初始化”理解成“大部分实现可以一直不写注释”。** 正确做法是按分层或业务模块**分批逐步补齐**（并在每次修改或排查未纳管模块时顺手纳管），直到所有实现代码都被 `{bin}` 清晰纳管。`.melaignore`、`exclude` 与 `{pfx}scope.ignore*` 仅用于排除生成代码、第三方依赖、构建产物与测试夹具等非实现噪音。

## 逐步全面覆盖四步法

1. **初始化并清理非实现噪音**：
   - 运行 `{bin} status --untracked` 盘点所有尚未标注的实现文件与公开符号，作为逐步覆盖清单。
   - 仅将生成代码、第三方依赖、构建产物、快照夹具写入 `.melaignore` 或 `.mela/config.toml` 的 `exclude`。初期可先保持 `require_fn_scope = "none"` 分批推进，待存量实现补齐后再收紧为 `"public"`。
2. **先建立高层设计锚点（Top-Down）**：
   - 提炼各核心子系统的架构契约写入 `DESIGN.md`（`<!-- {pfx}scope.begin spec.xxx kind=spec -->`）并执行 `{bin} hash --write`。
3. **分批 `pending` 批量标注实现代码（零级联返工）**：
   - 按子系统或叶节点 -> 上层调用方分批消化 `{bin} status --untracked` 清单（且日常开发触及任何未纳管实现时一并补齐）。
   - 由于替换已有 `{pfx}ref` 行上的 `pending` -> `sha256:...` **不会**改变调用方 `ScopeHash`，可一次性为当前批次实现写齐 `{pfx}scope` / `{pfx}scope.file`、`{pfx}hash pending`、`{pfx}implements`、全部出边 `{pfx}ref [default] <target> pending` 与 `Intent`（置于原 JSDoc / `///` / Go doc 上方，Go 中留空行以保持 `gofmt` 兼容）；
   - 执行一次 `{bin} hash --write` 生成全部最终 `ScopeHash`，再根据输出的 `line N:` 提示一步填齐所有 `{pfx}ref` Hash。
4. **严格校验并让 Agent 充分使用 `{bin}`**：
   - 每完成一批次，运行 `{bin} check --strict` 直至零错误，并用 `{bin} status --untracked`、`{bin} context --depth 2` 与 `{bin} graph -i` 检查剩余覆盖缺口与架构图清晰度。
   - 后续协作统一遵循 `.mela/prompt.md`（`{bin} prompt`）：所有调研与重构优先使用 `{bin} context` / `graph -i` / `search` / `inspect`，并持续保持实现代码全面纳管。
"#,
        project_name = cfg.project.name,
        bin = bin_name,
        pfx = pfx,
    )
}

pub fn prompt_path(root: &Path, cfg: &MelaConfig, bootstrap: bool) -> PathBuf {
    if bootstrap {
        root.join(".mela").join(BOOTSTRAP_FILE)
    } else {
        root.join(&cfg.prompt.file)
    }
}

pub fn render_prompt_kind(cfg: &MelaConfig, bin_name: &str, bootstrap: bool) -> String {
    if bootstrap {
        render_bootstrap_prompt(cfg, bin_name)
    } else {
        render_prompt(cfg, bin_name)
    }
}

pub fn load_or_render_prompt(
    root: &Path,
    cfg: &MelaConfig,
    bin_name: &str,
    bootstrap: bool,
) -> Result<String> {
    let path = prompt_path(root, cfg, bootstrap);
    // Empty files fall back to the built-in prompt (guards against `mela prompt > prompt.md` self-truncation).
    match fs::read_to_string(&path) {
        Ok(text) if !text.trim().is_empty() => Ok(text),
        Ok(_) => Ok(render_prompt_kind(cfg, bin_name, bootstrap)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            Ok(render_prompt_kind(cfg, bin_name, bootstrap))
        }
        Err(e) => Err(e.into()),
    }
}
