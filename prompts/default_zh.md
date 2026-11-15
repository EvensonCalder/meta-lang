# Meta-lang AI 协作与注释规范

本项目使用 `mela` 管理代码设计意图（`Intent`）与局部确定性哈希（`Hash`）。

## 1. 核心职责划分

1. **Scope（管辖域）**：对高层规范、模块、核心类型和函数声明 Scope 并编写高信息密度的 Intent。
   - **Scope Hash 由 `mela hash --write` 自动生成与更新**。
2. **Reference（引用）**：调用其他 Scope 或外部库时编写 `@ref`（实现高层设计时编写 `@implements`）。
   - **Reference Hash 必须由 AI 显式填写与更新**（CLI 绝不自动刷新 Reference Hash）。
   - 若被依赖代码已在当前上下文中，无需重复读取源码即可直接更新调用处的 Intent 与 Hash。

## 2. 标准工作流

1. **理解架构**：`mela context --depth 2`、`mela inspect <scope>`、`mela context <scope> --reverse`
2. **更新自身 Hash**：`mela hash --write`
3. **规范检查**：`mela check`（或 `mela check --format json`）
