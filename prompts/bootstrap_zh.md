# Meta-lang 存量项目接入与渐进式初始化指南（`non-mela -> mela`）

本指南用于将**已有（未使用 `mela` 的）项目**渐进式接入 `mela`，无需一次性标注所有文件。

## 渐进式初始化四步法

1. **识别结构与划分忽略边界**：
   - 运行 `mela status --untracked` 查看扫描文件与候选公开符号。
   - 将非核心目录（如 `tests/`、`vendor/`、`generated/`、`legacy/`）写入 `.melaignore`（或 `mela init --ignore tests/`）；单文件或单函数可用 `@scope.ignore-file` / `@scope.ignore` 豁免。
2. **先建立高层设计锚点（Top-Down）**：
   - 在 `DESIGN.md` 中使用 `<!-- @scope.begin spec.<area> kind=spec -->` 记录核心架构契约与不变量，运行 `mela hash --write`。
3. **按“底层叶节点 -> 上层调用方”顺序单次标注**：
   - 先标注底层/领域/存储/传输层 Scope，执行 `mela hash --write` 获取真实 Hash；
   - 再标注上层调用方 Scope 并写入对应 `@ref <target> <hash> : <理由>` 或 `@ref default <target> <hash>`，执行 `mela hash --write`。
4. **校验与移交**：
   - 运行 `mela check` 直至零错误，并通过 `mela context --depth 2` 与 `mela graph` 审视整体架构图。
