# Meta-lang 存量项目接入与渐进式初始化指南（`non-mela -> mela`）

本指南用于将**已有（未使用 `mela` 的）项目**渐进式接入 `mela`，无需一次性标注所有文件。

## 渐进式初始化四步法

1. **识别结构与划分忽略边界**：
   - 运行 `mela status --untracked` 查看扫描文件与候选公开符号。
   - 将非核心目录（如 `tests/`、`vendor/`、`generated/`、`legacy/`）写入 `.melaignore`（或 `mela init --ignore tests/`）；单文件或单函数可用 `@scope.ignore-file` / `@scope.ignore` 豁免。
2. **先建立高层设计锚点（Top-Down）**：
   - 在 `DESIGN.md` 中使用 `<!-- @scope.begin spec.<area> kind=spec -->` 记录核心架构契约与不变量，运行 `mela hash --write`。
3. **一次性 `pending` 批量标注（零级联返工）**：
   - 原地替换已有 `@ref` 行上的 `pending` -> `sha256:...` 不会改变调用方 `ScopeHash`：可先一次性写齐 `@scope`、`@hash pending`、`@implements`、`Intent` 与全部出边 `@ref [default] <target> pending`（置于原 JSDoc / `///` / Go doc 上方，Go 中留空行兼容 `gofmt`），执行一次 `mela hash --write` 后按输出的 `line N:` 一步填齐目标 Hash。
4. **校验与移交**：
   - 运行 `mela check --strict` 直至零错误（有意忽略的调用提示用 `@ref.ignore <符号或Scope> : <理由>` 消除），并通过 `mela context --depth 2` 与 `mela graph -i` 审视整体架构图。
