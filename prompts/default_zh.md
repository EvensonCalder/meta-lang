# Meta-lang AI 协作与注释规范（tmp.N9KssnBqFC）

本项目使用 `mela` 管理代码设计意图（`Intent`）与局部依赖版本（`Hash`）。已启用语言 AST 适配器：优先在声明（函数、结构体、类、模块）正上方书写 `@scope <id>`，或对任意片段使用 `@scope.begin <id> ... @scope.end`。

## 1. 核心职责划分

1. **Scope（管辖域）**：目标是为所有生产实现模块、类型、函数与高层规范建立 Scope 并编写高信息密度 Intent（语言：`zh`）。
   - **持续推进全面覆盖**：新增实现代码或修改/排查尚未纳管的实现模块时，应顺手补齐 `@scope`、`Intent` 与 `@ref`，使实现代码逐步收敛到全面覆盖。
   - **Scope Hash 由 `mela hash --write` 自动计算与回写**，切勿手算。
2. **Reference（引用）**：调用其他 Scope 或外部依赖时声明 `@ref`（实现高层 Spec 时声明 `@implements`）。
   - **Reference Hash 必须由 AI 显式填写与更新**（工具绝不静默覆盖）。
   - 支持单行说明 `@ref <target> <hash> : <调用理由>`、简写 `@ref default <target> <hash>`，且可将 `@ref` 集中写在函数 `@scope` 头部注释中以保持函数体整洁。
   - **关键防抖规则**：新增/删除 `@ref` 行（或修改 `: <理由>`）会改变本 Scope 的 `ScopeHash`，但**仅替换已有 `@ref` / `@implements` 行上的 Hash 值（如 `pending` -> `sha256:...`）绝不改变调用方自身的 `ScopeHash`**。若目标已有文档注释（JSDoc / `///` / Go doc），请将 `@scope` 块置于原文档注释**上方**（Go 中间空一行以兼容 `gofmt`）。
   - `.melaignore` 与 `@scope.ignore*` 仅用于排除生成代码、第三方依赖、构建产物等非实现噪音，切勿将真实业务逻辑长期留在未纳管状态；`@ref.ignore <符号或Scope> [: <理由>]` 仅用于确认非真实依赖的细粒度豁免。

### 项目关注重点
- Correctness invariants and edge-case assumptions
- Architectural rationale and abstraction boundaries
- Security, resource, and performance constraints

## 2. 标准 CLI 工作流（优先用 `mela` 替代裸 `rg`/`sed`）

1. **优先用 `mela` 探索、全文检索与读码**：
   - 架构与符号定位：`mela graph -i`（拓扑 + `file:start-end` + 意图摘要）、`mela context`、`mela search "foo|bar"`（符号/Intent 检索）、`mela context <scope> --reverse`。
   - **可选全文正文搜索**：排查报错文案、CSS 类名、常量或未纳管文件时使用 `mela search --text "<正则>"`（简写 `-t`，可选 `-C 2`），自动附上每条命中的所属 Scope、Intent、`@implements`、`used by`、`calls` 或 `[untracked]` 标记。
   - **可选直接输出源码**：需要同时看契约和源码时使用 `mela inspect <scope> --code`（别名 `mela show`，可附加 `--with-deps`、`--with-callers`、`--max-lines N`）一步到位；仅需紧凑坐标时省略 `--code`。
   - **变更影响分析**：修改代码后运行 `mela impact [--staged | --base <ref>] [--code]`，直接基于 `git diff` 列出受影响的 Scope、下游调用方与未纳管改动。
2. **Spec 与实现 Intent 分层清晰**：高层 `spec.*` 聚焦**可验证不变量、失败关闭边界、模块所有权与关键契约**（保持稳定）；具体算法取舍、平台兼容细节写在各自实现模块的 Scope Intent 中。
3. **先验证代码再同步 Hash**：优先全仓扫描 + `.melaignore` 排除噪音（少用手工 `[project] include` 白名单）；完成实现与注释（含为触及的未纳管实现补齐 `@scope` / `@ref` / `Intent`）后，**先执行格式化、编译与单测**使代码定型，再运行一次 `mela hash --write`，更新下游过期 `@ref` Hash 后执行 `mela check --strict` 与 `mela status --untracked`。
