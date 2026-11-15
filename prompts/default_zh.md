# Meta-lang AI 协作与注释规范

本项目使用 `mela` 管理代码设计意图（`Intent`）与局部确定性哈希（`Hash`）。

## 1. 核心职责划分

1. **Scope（管辖域）**：对高层规范、模块、核心类型和函数声明 Scope 并编写高信息密度的 Intent。
   - **Scope Hash 由 `mela hash --write` 自动生成与更新**。
2. **Reference（引用）**：调用其他 Scope 或外部库时编写 `@ref`（实现高层设计时编写 `@implements`）。
   - **Reference Hash 必须由 AI 显式填写与更新**（CLI 绝不自动刷新 Reference Hash）。
   - 若被依赖代码已在当前上下文中，无需重复读取源码即可直接更新调用处的 Intent 与 Hash；有意忽略的静态调用提示可用 `@ref.ignore <符号或Scope> [: <理由>]` 消除而不污染架构图。

## 2. 标准零浪费工作流

1. **单次批量检索与架构理解**：
   - 使用 `mela search "symA|symB|symC"` 一次性批量定位多个符号/概念（支持 `camelCase`<->`snake_case` 互匹、索引 `@scope.file` 内部函数行区间，输出精确 `file:start-end`、Intent、匹配代码行、上下游 `file:line` 及 `Root:` 绝对路径）。
   - 查看项目概览或变更影响面：`mela context` 或 `mela context <scope> --reverse`。
2. **代码与标记一次性编写**：
   - 新增 `@scope`（先写 `@hash pending`）与新增 `@ref` 应与代码修改同步写入，再运行 `mela hash --write`（新增 `@ref` 行会改变调用方 ScopeHash，而原地更新已有 `@ref` 的 Hash 不会改变调用方 ScopeHash）。
3. **单趟同步 Hash 与验证**：
   - 运行 `mela hash --write` 查看过期下游 `@ref` 的精确源码行（`line N:`），确认语义兼容后直接编辑更新（无需重复读取文件），执行 `mela check` 通过后再运行测试。
