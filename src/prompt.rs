// @scope.file core.prompt
// @hash sha256:a81ba480416820f8
// @implements spec.brownfield sha256:44849078acd64d96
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

1. **Scope**: Declare a `Scope` with meaningful `Intent` on key modules, types, functions, implementation regions, and high-level specs.
   - {scope_mode_note}
   - **Scope Hashes are computed automatically via `{bin} hash --write`**. Never compute SHA-256 hashes manually.
2. **Reference**: Declare `{pfx}ref` whenever calling or depending on another `Scope` or tracked external package (and `{pfx}implements` when realizing a higher-level spec/design scope).
   - **Reference Hashes MUST be explicitly written and updated by you (the AI)**. `{bin}` never silently overwrites Reference Hashes.
   - Before writing or updating a Reference Hash, confirm you understand the target's contract and any upstream changes. If the target is already in your context window, update the Reference directly without re-reading files.
   - Partial adoption is supported: paths in `.melaignore` (or `[project] exclude`) and items marked `{pfx}scope.ignore` / `{pfx}scope.ignore-file` are intentionally untracked.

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
        r#"# Meta-lang Bootstrap & Incremental Onboarding Guide ({project_name})

Use this guide when introducing `{bin}` into an **existing (brownfield) repository** or expanding `{bin}` coverage incrementally—without needing to annotate every file at once.

## Core Principle: Selective, Leaf-First Adoption

**Do NOT blindly annotate every trivial helper, test, migration, or generated file.** Partial adoption is a first-class workflow in `{bin}`: unannotated legacy modules coexist cleanly alongside governed Scopes.

## Step-by-Step Migration Workflow

### Step 1: Initialize & Define Ignore Boundaries
1. If `.mela/` is not initialized yet, initialize with ignore patterns in one command, e.g.:
   `{bin} init --ignore tests/ --ignore docs/ --ignore vendor/`
2. Run `{bin} status --untracked` to view scanned files and candidate public symbols across the repository.
3. Refine `.melaignore` (gitignore syntax) if additional legacy/generated directories exist, or use `# {pfx}scope.ignore-file` / `# {pfx}scope.ignore` for single-file or single-function exemptions. Keep `[scope] require_fn_scope = "none"` during incremental adoption.

### Step 2: Anchor High-Level Architecture First (Top-Down)
1. Read the core entry points and domain modules to understand the *actual* architecture, invariants, and boundaries.
2. Create or annotate a concise `DESIGN.md` (using `<!-- {pfx}scope.begin spec.<area> kind=spec --> ... <!-- {pfx}scope.end -->`) or module-level `{pfx}scope.file` headers capturing key architectural contracts and invariants.
3. Run `{bin} hash --write` so high-level Spec hashes are generated immediately.

### Step 3: Batch Annotations with Zero Hash Churn
Because **adding a new `{pfx}ref` line changes a Scope's `ScopeHash`, whereas replacing `pending` with `sha256:...` on an existing `{pfx}ref` line NEVER changes the caller's `ScopeHash`**, follow either of these zero-churn patterns:
1. **Single-Pass `pending` Batching (Fastest for Multi-File / Cyclic Code)**:
   - Write all `{pfx}scope`, `{pfx}hash pending`, `{pfx}implements spec.<area> <spec_hash>`, `Intent`, and every cross-scope `{pfx}ref [default] <target> pending` line up front across your target files.
   - Place `{pfx}scope` blocks **above** any existing JSDoc (`/** ... */`), `rustdoc` (`///`), or Go doc comments (leave a blank line before Go doc comments so `gofmt` never rewrites them; `{bin}` binds across blank lines and doc comments automatically).
   - Run `{bin} hash --write` once: every Scope immediately gets its **final** `ScopeHash`, and `{bin}` prints every `pending` reference with its exact `line N:` and `target is now sha256:...` hash so you can fill them in one pass without re-hashing.
2. **Leaf-First Order**:
   - Alternatively, annotate leaf/utility Scopes (including all of *their* outgoing `{pfx}ref` lines) -> run `{bin} hash --write` -> annotate upper callers with those final hashes -> run `{bin} hash --write`.

### Step 4: Verify & Handoff
1. Run `{bin} check --strict` and resolve any missing/mismatched hashes (heuristic `UnreferencedCall` hints remain non-blocking warnings unless configured otherwise; add `{pfx}ref` for true cross-scope dependencies or `{pfx}ref.ignore <sym_or_scope> : <reason>` for intentional exemptions—if you add a `{pfx}ref` line, run `{bin} hash --write` once more and update any reported caller `{pfx}ref`).
2. Run `{bin} context --depth 2` and `{bin} graph -i` to review the resulting architecture graph for clarity and accuracy.
3. Once initial onboarding is complete, follow `.mela/prompt.md` (`{bin} prompt`) for ongoing development.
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

1. **Scope（管辖域）**：对高层规范、核心模块、类型和函数建立 Scope 并编写高信息密度 Intent（语言：`{lang}`）。{required_sections}{max_lines}
   - **Scope Hash 由 `{bin} hash --write` 自动计算与回写**，切勿手算。
2. **Reference（引用）**：调用其他 Scope 或外部依赖时声明 `{pfx}ref`（实现高层 Spec 时声明 `{pfx}implements`）。
   - **Reference Hash 必须由 AI 显式填写与更新**（工具绝不静默覆盖）。
   - 支持单行说明 `{pfx}ref <target> <hash> : <调用理由>`、简写 `{pfx}ref default <target> <hash>`，且可将 `{pfx}ref` 集中写在函数 `{pfx}scope` 头部注释中以保持函数体整洁。
   - **关键防抖规则**：新增/删除 `{pfx}ref` 行（或修改 `: <理由>`）会改变本 Scope 的 `ScopeHash`，但**仅替换已有 `{pfx}ref` / `{pfx}implements` 行上的 Hash 值（如 `pending` -> `sha256:...`）绝不改变调用方自身的 `ScopeHash`**。若目标已有文档注释（JSDoc / `///` / Go doc），请将 `{pfx}scope` 块置于原文档注释**上方**（Go 中间空一行以兼容 `gofmt`）。
   - `.melaignore` 中排除的路径、`{pfx}scope.ignore` / `{pfx}scope.ignore-file` 豁免项及 `{pfx}ref.ignore <符号或Scope> [: <理由>]` 细粒度忽略项按预期跳过（`UnreferencedCall` 默认保持非阻塞 Warning，避免误报污染架构图）。
{focus}{extra}
## 2. 标准 CLI 工作流

1. 理解架构与精确定位：`{bin} graph -i`（拓扑 + `file:start-end` + 意图摘要）、`{bin} context`、`{bin} search "foo|bar"`（支持正则、`camelCase`<->`snake_case` 自动互匹及文件级 Scope 内部符号精确行区间）、`{bin} context <scope> --reverse`
2. 先验证代码再同步 Hash：完成编辑（含新增的 `{pfx}ref` 与 `Intent`）后，**先执行格式化、编译与单测**使代码定型，再运行一次 `{bin} hash --write`（若输出提示本 Scope 存在缺漏 `Intent` 或 `UnreferencedCall`，先补齐并再次 `hash --write`；随后根据输出的 `line N:` 原文一次性更新下游过期 `{pfx}ref` Hash，切勿在更新下游 `{pfx}ref` 前串联执行 `hash --write && check --strict`）
3. 最终规范校验：`{bin} check`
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
        r#"# Meta-lang 存量项目接入与渐进式初始化指南（{project_name}）

本指南用于将**已有（未使用 `{bin}` 的）项目**渐进式接入 `{bin}`，无需一次性覆盖全部源码。

## 渐进式初始化四步法

1. **识别结构与划分忽略边界**：
   - 运行 `{bin} status --untracked` 查看项目文件与未标注符号分布。
   - 将测试、生成代码、第三方/历史遗留目录写入 `.melaignore` 或 `.mela/config.toml` 的 `exclude` / `include`；单文件或单函数可用 `{pfx}scope.ignore-file` / `{pfx}scope.ignore` 豁免。
   - 保持 `require_fn_scope = "none"`，使未接入模块与已纳管模块和平共存。
2. **先建立高层设计锚点（Top-Down）**：
   - 提炼核心架构契约写入 `DESIGN.md`（`<!-- {pfx}scope.begin spec.xxx kind=spec -->`）并执行 `{bin} hash --write`。
3. **一次性 `pending` 批量标注（零级联返工）**：
   - 由于替换已有 `{pfx}ref` 行上的 `pending` -> `sha256:...` **不会**改变调用方 `ScopeHash`，可一次性为目标模块写齐 `{pfx}scope`、`{pfx}hash pending`、`{pfx}implements`、全部出边 `{pfx}ref [default] <target> pending` 与 `Intent`（置于原 JSDoc / Go doc 上方，Go 中留空行以保持 `gofmt` 兼容）；
   - 执行一次 `{bin} hash --write` 即可生成全部最终 `ScopeHash`，并根据输出的 `line N:` 提示一步填齐所有 `{pfx}ref` Hash（或按底层叶节点 -> 上层调用方顺序分两步完成）。
4. **校验与审视架构图**：
   - 运行 `{bin} check --strict` 直至零错误，并用 `{bin} context --depth 2` 与 `{bin} graph -i` 审视整体架构清晰度。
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
