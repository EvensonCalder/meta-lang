use std::fs;
use std::path::Path;

use anyhow::Result;

use crate::config::{AdapterMode, MelaConfig};

pub fn render_prompt(cfg: &MelaConfig, bin_name: &str) -> String {
    let lang = cfg.intent.language.trim().to_ascii_lowercase();
    if lang.starts_with("zh") {
        render_prompt_zh(cfg, bin_name)
    } else {
        render_prompt_en(cfg, bin_name)
    }
}

fn render_prompt_en(cfg: &MelaConfig, bin_name: &str) -> String {
    let scope_mode_note = match cfg.language.mode {
        AdapterMode::Zero => {
            "This project runs in `zero` (language-agnostic) mode: prefer explicit wrapped boundaries (`@scope.begin <id> ... @scope.end`) or whole-file scopes (`@scope.file <id>`)."
        }
        AdapterMode::Auto => {
            "Language adapters are enabled: you may use either concise header-attached `@scope <id>` directly above declarations (functions, structs, classes, modules) or explicit `@scope.begin <id> ... @scope.end` blocks."
        }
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

1. **Scope**: Declare a `Scope` with meaningful `Intent` on modules, key types, functions, implementation regions, and high-level specs.
   - {scope_mode_note}
   - **Scope Hashes are computed automatically via `{bin} hash --write`**. Never compute SHA-256 hashes manually.
2. **Reference**: Declare a `@ref` whenever calling or depending on another `Scope` or tracked external package (and `@implements` when realizing a higher-level spec/design scope).
   - **Reference Hashes MUST be explicitly written and updated by you (the AI)**. `{bin}` never auto-rewrites Reference Hashes.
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

- {lang_directive}
- **High signal, zero filler**: Explain *what* responsibility the unit owns, *why* a design/abstraction/algorithm was chosen, and non-obvious invariants, assumptions, security properties, or performance trade-offs.
- **Do not restate syntax**: Never repeat obvious facts already visible from function signatures or line-by-line code. Prefer `@ref default` when a call's purpose is obvious.{required_sections}{max_lines}{focus}{extra}
## 4. Standard CLI Workflow

1. **Explore & Understand**: Run `{bin} context --depth 2` or `{bin} graph` to grasp project architecture before broad file reads. Drill down with `{bin} inspect <scope>`, `{bin} context <scope> --depth 3`, or `{bin} context <scope> --reverse`.
2. **Create Code**: Write implementation + Scope Intent + `@ref` annotations -> run `{bin} hash --write` to populate new Scope hashes -> run `{bin} check`.
3. **Modify Existing Code**:
   - Edit code and update Scope Intent if behavior, design, or invariants changed.
   - Run `{bin} hash --write` to refresh the modified Scope's hash and inspect affected callers.
   - Locate callers (via `{bin} context <scope> --reverse` or search), verify call correctness and call Intent, and update each caller's Reference Hash.
   - Run `{bin} check` (or `{bin} check --format json`) until zero errors remain.
"#,
        project_name = cfg.project.name,
        bin = bin_name,
        scope_mode_note = scope_mode_note,
        lang_directive = lang_directive,
        required_sections = required_sections,
        max_lines = max_lines,
        focus = focus,
        extra = extra,
    )
}

fn render_prompt_zh(cfg: &MelaConfig, bin_name: &str) -> String {
    let scope_mode_note = match cfg.language.mode {
        AdapterMode::Zero => {
            "当前项目运行在 `zero`（语言无关）模式，请优先使用显式包裹标记 `@scope.begin <id> ... @scope.end` 或文件级 `@scope.file <id>`。"
        }
        AdapterMode::Auto => {
            "当前项目启用语言适配器辅助识别，支持头部注释 `@scope <id>`（自动绑定紧随其后的函数/类型声明）及显式包裹 `@scope.begin <id> ... @scope.end`。"
        }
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
        format!("\n### 本项目重点关注项\n{items}\n")
    };

    let required_sections = if cfg.intent.required_sections.is_empty() {
        String::new()
    } else {
        format!(
            "\n- Scope Intent 必须包含以下小节标签：{}\n",
            cfg.intent.required_sections.join("、")
        )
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
        format!("\n### 项目自定义约束\n{items}\n")
    };

    format!(
        r#"# Meta-lang AI 协作与注释规范（{project_name}）

本项目使用 `{bin}` 管理代码设计意图（Intent）与局部依赖版本（Hash）。

## 1. 核心职责划分

1. **Scope（管辖域）**：对模块、核心数据结构、函数或高层 Spec 建立管辖域并编写 Intent。
   - {scope_mode_note}
   - **Scope Hash 由 `{bin} hash --write` 自动生成与更新**，无需手工计算。
2. **Reference（引用）**：在调用其他 Scope 或关键外部依赖时声明 `@ref`（或高层设计关联 `@implements`）。
   - **Reference Hash 必须由 AI 显式填写与维护**（工具绝不静默刷新 Reference Hash）。
   - 若目标已在当前上下文中，可直接更新调用处 Intent 与 Reference Hash，无需重复读取文件。

## 2. 注释语法速览

- Scope：`# @scope.begin <id> kind=fn` + `# @hash sha256:<generated>` + Intent 正文 + `# @scope.end`（或头部简写 `# @scope <id>`）。
- Reference：`# @ref <target> sha256:<hash>` + 调用理由，或简写 `# @ref default <target> sha256:<hash>`，外部依赖 `# @ref default pkg@version`。

## 3. Intent 质量准则

- 请使用中文（`{lang}`）编写简洁、高信息密度的 Intent，说明职责、设计选型理由及关键正确性/安全性约束，不复述源码表面逻辑。{required_sections}{focus}{extra}
## 4. 标准 CLI 工作流

1. 理解项目：`{bin} context --depth 2`、`{bin} inspect <scope>`、`{bin} context <scope> --reverse`
2. 更新自身 Hash：`{bin} hash --write`
3. 规范校验：`{bin} check`（或 `{bin} check --format json`）
"#,
        project_name = cfg.project.name,
        bin = bin_name,
        scope_mode_note = scope_mode_note,
        lang = cfg.intent.language,
        required_sections = required_sections,
        focus = focus,
        extra = extra,
    )
}

pub fn load_or_render_prompt(root: &Path, cfg: &MelaConfig, bin_name: &str) -> Result<String> {
    let custom_path = root.join(&cfg.prompt.file);
    if custom_path.exists() {
        Ok(fs::read_to_string(custom_path)?)
    } else {
        Ok(render_prompt(cfg, bin_name))
    }
}
