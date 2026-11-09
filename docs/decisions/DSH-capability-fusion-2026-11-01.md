# DSH 能力融合：现状、边界与拒绝项

> 状态：**已确认（证据全部本期亲跑，非引用旧报告）**
> 日期：2026-11-01
> 技术线：`core/src/harness/`（DSH 桥）· `core/src/gateway/`（RPC 臂）· `core/src/tui/workbench/`（槽位）
> 　　　　`plugins/manifests/` + `skills/`（声明面）· `core/src/domain/capabilities.rs`（能力台账）
> 相关工单：#68（本文）· #79 #81（文案降级）· #80（门禁第三轴）· #82（死层接线或删除）

---

## 1. 决策问题

DeepSeek Harness（下称 DSH）的「融合」在本仓不是一次代码合并，而是**四条通道**能否各自把能力
真正交到用户手里。本文回答三个问题：每条通道现在**通不通**、通不通的**判据是什么**、
以及哪些 DSH 特性我们**刻意不融合**。

判据只有一条，是本期用事故换来的：

> **`pub fn` 存在 ≠ 它在链路上。** 能力是否落地，看的是「除自身定义、`use` 再导出、
> 注释与 `#[cfg(test)]` 体外，是否有生产引用」——不是「代码写了」「单测绿了」「manifest 存在」。

## 2. 四条通道的实测状态

| 通道 | 载体 | 状态 | 证据 |
|---|---|---|---|
| 声明面 | `plugins/manifests/*.plugin.json` | **通** | 盘上 19 份清单（18 `dsh-*` + `echo-mcp`；`dsh-code-review` / `dsh-miniapp` 是 2026-11-06 补入，落笔时是 17 份），经 `market.list` 浏览、`market.install` 收录 |
| RPC 面 | 网关方法臂 | **通，但没有 `dsh.*` 臂** | 能力以 `market.*` / `usage.*` / `pet.*` / `games.*` / `modlens.analyze` / `router.decision` / `harness.*` 下发；`grep -o '"dsh\.' core/src/gateway/methods.rs` = 0 |
| 前端面 | `webui/` 视图与 composable | **通** | 由 `capabilities.groups`（`methods.rs:719`）单一事实源下发，前端不再维护镜像 |
| 运行时钩子/槽位 | `install_dsh_bridges` · `dsh_slots.rs` · `dslash` 枚举 | **钩子与槽位不通；dslash 执行面已接线** | 见下节（第 3 层已于 2026-11-01 接上 games/usage） |

**台账的口径**：`capabilities.rs` 里 34 条 `dsh.*` 只按 **8 个族**记账，而盘上有 **19 份** manifest
（落笔时是 36 条 / 17 份；Router 族的 `dsh.router.set_mode` 与 `dsh.router.query` 两行在 2026-11-06 的批次里
移出清单，同批补入的 `dsh-code-review` / `dsh-miniapp` 两份清单不贡献 `dsh.*` 行）。
这不是漏记——台账记的是「进了能力清单的族」，不是「写过的清单」。两者数量不等是**事实**，
但算术必须自洽（表内行和 = 合计 = 实际行数 = 每节自称之和），这条由门禁第三轴之外的台账轴钉住。

## 3. 已证实的四层死代码（工单 #82；第 3 层本期已接线，其余三层仍未接）

1. **DSH 钩子桥从未安装。** `install_dsh_bridges` / `install_dsh_bridges_with_projection`
   （`core/src/harness/dsh_bridge.rs:561/576`）以及它们调用的 `install_modlens_hook`、
   `install_usage_hook*`，生产调用点为 **0**：全仓引用只剩 `harness/mod.rs:46-47` 的再导出、
   模块文档里的示例注释，以及该文件自己的 `#[cfg(test)] mod tests`。
   ⇒ 「PreToolUse 钩子自动注入图片描述」「PostToolUse 自动累计用量」两条文案原为 `Real`，属谎话。
   **用量累计本身是真的**，只是链路在别处：`model/llm.rs` 的响应解析里直接调 `record`（5 个调用点），
   这条属「机制说错、能力真有」，文案已改为写真链路，等级保持 `Real`。
2. **6 个 DSH TUI 渲染器从未挂载。** `core/src/tui/workbench/dsh_slots.rs` 有 448 行、
   6 个 `impl Slot for Dsh*` 与 6 个通过的单测；但挂载点 `registry.rs:12-16` 的
   `register_builtins` 只注册 5 个内置区域槽。⇒ 侧边栏「pin 槽位 / 打开路径」宣称的渲染消费者不存在：
   `sidebar_open_path` 只有 `dispatch` 写入（`command.rs:184`）与一个 `#[test]` 读取（`command.rs:518`）。
3. **`/usage`、`/games` 斜杠命令解析后无人消费。** ~~`parse_dslash` 的生产消费者只有
   `schedule/mod.rs:313` 的 `/schedule` 一族；`UsageScope`（含 `Heatmap`）与 `GamesCmd`
   在 `cli/dslash.rs` 之外零引用。⇒ 热力图是真的，但链路是 `usage.daily` 臂 + WebUI 网格组件，不是 TUI 槽。~~
   **2026-11-01 已接线（工单 #82）**：`schedule::execute_slash` 现在按族路由到各自引擎 ——
   `Games` → `games::catalog()` / `games::run_game()`，`Usage` → `usage::query()` /
   `usage::daily()` / `usage::tightest_budget_snapshot()`，REPL 的 `/games` 与新增 `/usage`
   臂都走这条执行面（不再有两份各拼一遍文本的链路）。同时修掉解析层的一个真缺陷：
   `GamesCmd::Play` 原先只有 `game_id`，`<动作...>` 尾参在 `parse_games` 里被丢弃，
   现在存进 `moves: Vec<String>` 并透传到引擎（用例把执行器输出与 `run_game` 直接比对，同串才算过）。
   热力图这条另有 CLI 渲染器 `schedule::heatmap_text`（13 周 × 7 天字符网格，数据 `usage.daily(90)`）；
   **TUI 槽仍然没有**（见第 2 条），余额仍然**给不了**（本仓无账户接口，`/usage balance`
   只报实测预算剩余并明说这点）。上述断言以本次 `verify.sh --clean --all` 的 core 用例为证据。
4. **三档 Router profile 不被路由器读取。** `RouterProfile` / `RouterProfileStore`
   的消费者只剩单测与 `core/src/tests/dsh_e2e.rs`；`cli/dslash.rs:122` 的注释自己写着
   「T-1.5 再实现真实切换逻辑」——那一步从未发生。按意图选模型的真实链路是
   `model/router.rs:518 resolve_model`（`Real` 保留）。

另有 **三行锚点声明在本树里没有任何实现**：`dsh.runtime.version` / `dsh.runtime.ping` /
`dsh.runtime.list_plugins`。`0.1.0-rc` 这个字符串此前**只存在于能力文案自身**——既无版本常量，也无 RPC 臂。
本期把前两行降为 `Narrative`（零实现）、第三行降为 `Partial`（只有清单目录可枚举，无「运行期已加载」）。

## 4. 刻意不融合的五项（含核实结果）

DSH 上游有几项能力与本仓的不变量直接冲突。这些不是「还没做」，是**决定不做**，且本期逐条核实过
当前代码里也确实不存在：

| 上游特性 | 拒绝理由 | 核实（2026-11-01） |
|---|---|---|
| `dsh-purge`（绕过护栏的一键清理） | 本仓安全模型依赖策略层不被自身工具绕过； purge 语义等于给越权开门 | 全仓 `dsh-purge` / `dsh_purge` 命中 0 |
| 公网隧道 / relay 暴露网关 | 网关**只绑定 127.0.0.1**（`gateway/server.rs:1`）是架构不变量；公网暴露等于取消回环边界 | 无隧道实现；`line.rs` 里的 `relay` 是产线阶段形态标签，与网络中继无关 |
| 配置文件内 `!!js` 代码执行 | 反序列化即执行 = 把配置文件变成代码执行入口，且无法审计 | 命中 0 |
| `--allow-version --accept-risk` 豁免 | 版本闸门一旦被「接受风险」旁路，就成了可被习惯性地绿 | 命中 0 |
| 运行期 `npm install` 拉取插件 | 装包即引入任意 Node 代码，且产物不受资源卫生门禁约束 | `npm install` 只作为**危险命令特征串**出现在 `gateway/capability_scan.rs:150`（检测用，且该模块本身无生产调用点） |

## 5. 交付与发布事实（写文案时必须知道的两条）

- **`plugins/` 随安装包发布**：`gui/src-tauri/build.rs:99-126` 无条件重拷到 `resources/plugins`，
  落位 `exe_dir/resources/plugins/manifests` —— 正是 `market.rs` 的 `resolve_plugins_dir` 第 4 条候选。
  所以清单残缺/残留会直接变成安装版插件市场的错货。
- **`third_party/` 不随仓库发布**：`.gitignore:49` 整目录忽略。任何「对应 upstream x.y.z」式的外部版本
  pin 都是**clone 者永远核对不了**的断言，因此能力文案里禁止再出现；这条已写进门禁第三轴
  （`upstream` / `随仓库发布` 属于必须点名可数机制的宣称词）。

## 6. 本次改动与门禁

- 台账文案：9 行按上述事实改写；`dsh.runtime.version` / `dsh.runtime.ping` → `Narrative`，
  `dsh.runtime.list_plugins` / `dsh.sidebar.pin_slot` / `dsh.sidebar.open_path` / `dsh.router.set_mode` → `Partial`。
  注册表真值随之从「96 已实装（85 真 / 11 部分）/ 1 纯叙事」变为「94 已实装（79 真 / 15 部分）/ 3 纯叙事」，
  两份 README 的自检行由 `check-readme-claims.py` 与注册表对账，**不在本文重复印数**。
- 门禁新增第三轴（`scripts/check-capability-claims.py`）：**宣称机制却不点名的子句即失败**，
  被否定的写法（「未接入 / 从未注册」）放行。fixture 从 13 涨到 19（掩码 7 + 台账 6 + 机制 6）。
  非空泛性两面验证：① 6 个 fixture 逐一钉住本期抓到的 5 个真形状；② 变异实测——把
  `dsh.vision.img2txt` 还原成修前文案后跑门禁，只报该行并退 `1`，恢复 + `touch` 后复跑退 `0`。
  该轴第一次上线就把两条**为真**的文案也报了（Win32 全局低级钩子 / 帧时钟钩子），
  修法不是放宽规则而是**把链路上的名字写进同一子句**（`AutoRecordTool` · `build_record_script` · `compose_html`），
  这正是它想要的产出。
- 退出码纪律不变：`2` 表示「测不了」（台账块缺失 / 解析器坏），**永不**算通过。

## 7. 复现方法

```bash
python3 scripts/check-capability-claims.py --self-test   # 19 个 fixture
python3 scripts/check-capability-claims.py               # 三轴：符号 / 机制宣称 / 台账算术
grep -rn "install_dsh_bridges" core/src                  # 只剩再导出 + 文档示例 + 单测
grep -n "register_builtins" core/src/tui/workbench/registry.rs   # 挂载的 5 个槽里没有 Dsh*
```

结论：**DSH 的声明面与 RPC 面是真融合的，钩子/槽位/斜杠命令那三层是移植时留下的形状**。
后续只有两种合法处置——接进链路，或删掉；停在「编译通过 + 单测全绿 + 产品里不存在」不是选项。
