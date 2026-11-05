# 文档口号 → 可执行守卫（2026-11-03）

## 结论

本次新增 1 个声明式守卫、1 份合同表，把 **10 条**路由/接线宣称变成可执行断言；另从现行架构文档删除 **3 条**只有测试消费、不能冒充产品能力的热加载/中断恢复/热插拔口号，并纠正 2 处路由数字与 2 处 GUI 技术栈描述。

新守卫及其 `--self-check` 均真实返回 exit 0。**没有**把新守卫接进 `scripts/verify.sh`，也没有改 `core/src`、`webui/src` 或 `website/`。既有 `check-doc-cli-drift.py` 本次仍返回 exit 1，见文末“未收口项”。

## 复用而不是重造

| 已有件 | 本次如何使用 |
|---|---|
| `check-capability-claims.py` | 沿用“生产调用点才算接线，测试/再导出不算”的判据，处理架构文档的能力口号 |
| `check-doc-cli-drift.py` | 新守卫直接 import 它的 `parse_subcommands` 与 `registered_routes`，不维护第二套路由正则 |
| `check-readme-claims.py` | README 的 N/N、双语硬事实仍归它，不在新合同中重复 |
| `check-doc-links.py` | 链接有效性仍归它，不混进能力断言 |
| `check-assertion-strength.mjs` / `check-placeholder-data.py` / `check-design-authority.py` | 沿用其“完整扫描器 + 临时反例 + 红绿恢复”的自检形态 |

## 新增文件

- `scripts/check-doc-claim-contracts.py`：执行合同、打印 `[FAIL] <规则ID> <文档:行>: <原因>；原文: ...`，支持 `--self-check`。
- `scripts/doc-claim-contracts.json`：10 条宣称与测量面的绑定。

合同类型：

1. `cli_route_count`：文档的 N 路由必须等于 `argv.rs` 与 `program.rs` 一致注册的真实数量。
2. `verify_wiring`：被宣称的脚本必须位于指定 `check_*` 函数体，且函数必须真的出现在指定 `--core` / `--all` 等模式调度块。
3. `ci_wiring`：被宣称的脚本必须位于指定 CI job 的非注释执行行；注释提到脚本名不算接线。
4. `npm_script_wiring`：`package.json` 必须声明 npm script，`verify.sh` 的指定函数必须调用它并被指定模式调度。

### 已变成断言的 10 条宣称

| 规则 ID | 被核对的事实 |
|---|---|
| `ARCHITECTURE_ROUTE_COUNT` | `docs/architecture.md` 两处路由数字 = 实际 21 |
| `VERSION_SYNC_VERIFY_CORE_ALL` | 版本同步接入 `verify.sh --core/--all` |
| `VERSION_SYNC_CI_DOCS` | 版本同步接入 CI `docs` job |
| `DOC_CLI_DRIFT_CI_DOCS` | CLI 漂移检查接入 CI `docs` job |
| `CAPABILITY_CLAIMS_VERIFY_CORE_ALL` | 能力宣称检查接入 `verify.sh --core/--all` |
| `CAPABILITY_CLAIMS_CI_DOCS` | 能力宣称检查接入 CI `docs` job |
| `WEBSITE_CLAIMS_CI_DOCS` | 官网事实检查接入 CI `docs` job |
| `WEBUI_SECURITY_AUDIT_VERIFY_WEBUI_ALL` | webui 依赖审计 npm script 存在并接入 `--webui/--all` |
| `WEBUI_LOCKFILE_VERIFY_WEBUI_ALL` | webui lockfile 自洽 npm script 存在并接入 `--webui/--all` |
| `GUI_LOCKFILE_VERIFY_GUI_ALL` | gui lockfile 自洽 npm script 存在并接入 `--gui/--all` |

## 新鲜证据

### 真实仓库

```text
$ python scripts/check-doc-claim-contracts.py
[PASS] DOC_CLAIMS 10 条文档宣称均与可执行事实一致
exit code = 0
```

### 反例自检

```text
$ python scripts/check-doc-claim-contracts.py --self-check
[PASS] DOC_CLAIMS 自检 4/4 组反例均完成 exit 1 → 0
exit code = 0
```

自检不是打印 `simulated_exit`，而是在临时仓库里完整调用与正式运行相同的 `run_check()`：

| 反例 | 注入后的真实首行（节选） | 注入 / 删除反例 |
|---|---|---|
| 把 2 路由改成 3 | `[FAIL] ROUTE_COUNT docs/claims.md:1: 宣称 3 路由，实际 2；原文: Subcommand（3 路由分发）。` | exit 1 → exit 0 |
| 只从 `--core` 删除函数调用 | `[FAIL] VERIFY_WIRING ... check_version_sync 未接入 --core；原文: 版本检查已接入 verify.sh。` | exit 1 → exit 0 |
| 把 CI 执行行注释掉 | `[FAIL] CI_WIRING ... CI job docs 没有执行 scripts/check-capability-claims.py；原文: 能力检查已接入 CI docs job。` | exit 1 → exit 0 |
| 从 package.json 删除 npm script | `[FAIL] NPM_WIRING ... webui 未声明 npm script security:audit ...；原文: 安全审计已接入 verify.sh。` | exit 1 → exit 0 |

## 删除或纠正的现行文档口号

`docs/architecture.md`：

- `支持热加载` → 删除。`IntentRouter::new` 与 `reload()` 的命中都在 `#[cfg(test)]`；生产链没有调用点。
- `支持中断与恢复` → 删除。`pause()` / `resume()` / `interrupt()` 有实现和测试，但本次检索到的直接调用均在测试；不能把库方法存在写成产品已支持。
- `Arc 注册表热插拔` → 删除“热插拔”。`PluginRegistry::new` 的直接命中同样只在测试。
- 两处 `19 路由` → 实际 `21 路由`，图补齐 `export-diagnostics` 与 `ledger`。
- 两处 `React 18 前端` → 改为当前 Tauri 2 纯壳加载 `webui/` Vue 控制台的事实；React 前端已经归档移除。

这里刻意没有给上面三个能力写“静态断言通过”：那只能证明文件或函数还在，不能证明用户路径支持它。

## 哪些口号无法变成断言、为什么

这一节是本次扫描的边界，不把“没做成机械门禁”包装成“已经覆盖”。

### 1. 主观判断：没有客观真值

示例：`高端`、`好用`、`智能`、`商业级`、`高质量`、`完全满足所有职业用户`。

这些词必须先被拆成可观测指标（任务成功率、延迟、可访问性、截图评审、人工验收量表）才有断言对象。直接用关键词出现/消失做门禁，只能守文案，不能证明品质，因此本次不为它们造伪断言。

### 2. 缺当前可观测载体：只有实现或旧结果，没有现行生产证据

- 热加载、暂停/恢复、热插拔：本次能观察到定义和测试，观察不到生产调用点。要证明“产品支持”，需要真实入口与端到端探针；在本任务禁止改 `core/src` 的边界内，诚实处置是删掉口号，而不是把单测当生产证据。
- 历史文档里的 `N 项全绿`、`零警告`、`100% 成功`：它们属于当时的时点记录。当前工作树不能反向证明旧快照当时是否真实；没有原始命令、退出码、日志和 commit 的，不能升级成当前通过声明。
- “支持远程 GitHub / 在线 provider / 真实浏览器控制”：静态代码只能证明有实现，真实可用性还依赖网络、凭据、目标站点与本机运行时。无隔离环境的静态守卫不能冒称这些外部行为已通过。

### 3. 会误伤：不能用一个宽泛正则扫全仓后直接判 FAIL

- `docs/archive/`、`docs/research/`、`docs/plans/`、日期化审计与聊天记录包含“当时已实现”“计划支持”“未支持”“建议实现”等不同语义；把过去式、未来式、否定句当当前能力会产生大量假红。
- `skills/`、`pyengine`  bundled 文档和第三方 README 的“支持”描述的是上游项目，不是 Marguerite 的生产承诺；要求它们对本仓代码可断言，会逼出大范围无关修改或长白名单。
- `100%`、`所有`、`任何`、`完全`这类全称词不能靠“没搜到反例”证明。必须先限定对象、环境和样本空间，否则门禁会惩罚正常措辞而放过真正的语义缺口。
- UI 的“无遮挡、好看、易用”不能仅靠 DOM rect 或样式正则判定；祖先裁剪、真实截图和人工评审缺失时会误报。已有 gotcha 已记录过 rect 相交但屏幕不重叠的假阳性。

### 4. 缺阈值与基准环境：有方向，没有可判定条件

示例：`超高性能`、`低硬件配置`、`长任务稳定`、`快速响应`。

没有硬件型号、数据集、并发、上下文长度、延迟/内存阈值和重复次数，就无法给出可重复的 exit 0/1。这些需要先形成 benchmark 合同，不能拿一次本机感受替代。

## 未收口项

- 既有命令 `python scripts/check-doc-cli-drift.py` 本次真实返回 **exit 1**。首类失败是 `docs/creative/`、`docs/deploy/`、`docs/strategy/` 未分类；日志还包含历史转储中的旧路由数字。该既有红态不属于本新守卫的通过证据，本次也没有靠放宽断言或删除历史记录来消红。
- 既有命令 `python scripts/check-doc-links.py` 本次真实返回 **exit 1**，报告 672 条不可解析相对链接；命中均在历史转储/对话文档，新增报告未命中。这里不拿 PowerShell 表达式、正则片段等文本冒充真链接修数据，也不删历史记录求绿。
- 新守卫只执行登记在合同表里的 10 条硬宣称，**不是**对全仓自然语言的完备语义证明。新增口号需要新增合同，或按上面的边界明确删除/保留为历史记录。
- 未运行 `verify.sh --clean --all`：本任务明确不接 `verify.sh`，且既有门禁已实测为红；这里只声明新守卫及其反例自检的真实结果。
