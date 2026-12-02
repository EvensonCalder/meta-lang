# Meta-lang 存量项目初始化与逐步全面覆盖指南（tmp.N9KssnBqFC）

本指南用于将**已有项目**接入 `mela`，并**按模块逐步推进，最终实现全部生产实现代码的全面 `mela` 注释覆盖**。

## 核心原则：必须实现全面覆盖（分步推进，绝不停留在半成品）

**终极目标是 100% 生产实现代码都被 `mela` 完整纳管，绝不能把“逐步推进”当成“很多实现可以一直不写注释”的借口。** 分步只是为了按子系统平稳消化存量、不阻塞交付；每推进一批次就要切实消减 `mela status --untracked`，直至剩余实现模块归零。

- **优先全仓扫描 + `.melaignore` 排除噪音，少用手工 `[project] include` 白名单**：只把生成代码、第三方依赖、构建产物、快照夹具写入 `.melaignore` / `exclude`，保持 `include` 为空，让所有新增和存量实现文件自动被 `mela status --untracked` 与 `mela impact` 感知。
- `@scope.ignore-file` / `@scope.ignore` 仅用于极少数确有理由的非实现文件或自动生成符号。

## 逐步全面覆盖四步法

1. **启用全仓扫描并排除非实现噪音**：
   - 初始化时仅排除非实现目录（不要用手工 `include` 锁死少数文件）：`mela init --ignore vendor/ --ignore dist/ --ignore generated/`
   - 运行 `mela status --summary` 查看按目录聚合的覆盖进度，再用 `mela status --untracked <dir>` 盘点当前批次子系统内未标注的实现文件与公开符号，作为必须清零的覆盖清单。
   - 初期可先保持 `require_fn_scope = "none"` 分批推进，待存量实现全部补齐后收紧为 `"public"`。
2. **先建立高层设计锚点（Top-Down）**：
   - 将各子系统的**可验证不变量、失败关闭规则、模块所有权边界与关键契约**写入 `DESIGN.md`（`<!-- @scope.begin spec.xxx kind=spec -->`）并执行 `mela hash --write`（易变的具体实现步骤写在模块自身 Intent 中）。
3. **分批 `pending` 批量标注实现代码直至全覆盖（零级联返工）**：
   - 按子系统或叶节点 -> 上层调用方分批消化 `mela status --untracked` 清单直至归零（且日常开发触及任何未纳管实现时一并补齐）。
   - 由于替换已有 `@ref` 行上的 `pending` -> `sha256:...` **不会**改变调用方 `ScopeHash`，可一次性为当前批次实现写齐 `@scope` / `@scope.file`、`@hash pending`、`@implements`、全部出边 `@ref [default] <target> pending` 与 `Intent`（置于原 JSDoc / `///` / Go doc 上方，Go 中留空行以保持 `gofmt` 兼容）；
   - 执行一次 `mela hash --write` 生成全部最终 `ScopeHash`，再根据输出的 `line N:` 提示一步填齐所有 `@ref` Hash。
4. **严格校验并让 Agent 全程使用 `mela`**：
   - 每完成一批次，运行 `mela check --strict` 直至零错误，并用 `mela status --summary`、`mela status --untracked <dir>`、`mela impact`、`mela context --depth 2` 与 `mela graph -i` 巡检剩余缺口与架构图。
   - 日常协作统一遵循 `.mela/prompt.md`（`mela prompt`）：优先使用 `mela search [--text]`、`mela inspect/show [--code --with-deps --with-callers]`、`mela impact` 与 `mela context`，持续保持全量实现覆盖。
