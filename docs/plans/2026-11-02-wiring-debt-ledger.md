# 接线债务台账（2026-11-02 实测）

> 缘起（用户原话）：「Marguerite 有很多整套渠道层和功能没有完整实现或者连起来、运用、显示出来，
> 很多东西做了但没做完或者没用、没显示出来。」
>
> 这句话此前只能靠感觉争论。本篇把它变成**可机械复跑的十六项计数（A–G 七轴）**，并给出分档接通计划。
> 台账工具：[`scripts/audit-wiring.py`](../../scripts/audit-wiring.py) + 棘轮基线
> [`scripts/wiring-baseline.json`](../../scripts/wiring-baseline.json)。
>
> **2026-11-02 第二轮扩轴**：A–E 只覆盖 RPC / 渠道面，而本项目宣传的是「终端优先」两张脸
> （CLI + TUI）——那里**一条闸门都没有**。补 F 轴四项（§3.8），实测 15 项债务，
> 其中 `marguerite browser --help` 直接报错退出，属"当场可复现"级。
>
> **2026-11-02 第三轮扩轴**：F5「浮层打不开」——`*_open` 声明面 ∖ `= true` 接通面。
> 这一条是 §3.8 里那句「判据必须分面」的落地：先自证不会把 `/help` 这条真通路误报成债，
> 再把命令面板这个"字段在、键位无、effect 零生产者"的死开关计进台账（F 轴合计 **16** 项）。
>
> **2026-11-02 第四轮（webui 面，结论是"没有债"）**：把同一把尺子对准 Tauri 主窗口加载的那张脸，
> 59 条路由里"侧栏看不见"的 17 条**逐条有具名理由**，唯一零消费者的 `/formation` 是当天正在建的骨架页。
> 假设被推翻，§3.10 记全过程与两条会让未来**导航扫描轴**假红的判据坑。
>
> **2026-11-02 第五轮扩轴（G 轴 = 事件推送面）**：A–D 对账请求/应答，E 对账渠道，F 对账终端，
> 而把能力送到用户眼前的**第三种机制——推送**历来零对账（工单 #65 早记过「events 契约无对账」）。
> 26 个 `EventType` 变体逐个算出 WS 帧名再查订阅：**1 个幽灵（永远发不出去）+ 3 个发了没人看**，
> 其中 `desktop_action_done` 是「网关在 `SUPPORTED_EVENTS` 里声明、Rust 侧真发、TUI 空臂注释写着
> 『仅 Web UI 渲染审计回执』，而 webui 零订阅」的**三方互相甩锅**型缺陷（§3.11）。

## 1. 结论（新鲜证据）

```
python scripts/audit-wiring.py            # WIRING_RC=0（本次实测，2026-11-02 第五轮复跑；省略各项明细行）
WIRING AUDIT  declared=488 rust_impl=620 py_impl=257 modules=76
              webui_ship_files=800 webui_test_files=544
[PASS] A_ghost_declared: 0（与基线一致）
[PASS] anchors: 17
[PASS] B_implemented_no_shipped_consumer: 78（与基线一致）
[PASS] C_implemented_test_only_consumer: 7（与基线一致）
[PASS] D_orphan_rust_modules: 3（与基线一致）
[PASS] E1_adapter_never_registered: 0（与基线一致）
[PASS] E2_entry_model_without_module: 0（与基线一致）
[PASS] E3_registered_but_not_in_ui_order: 0（与基线一致）
[PASS] E4_markdown_hint_without_module: 0（与基线一致；修前 3，已还清并重生成基线）
[PASS] E5_adapter_zero_references: 2（与基线一致）
[PASS] F1_tui_rail_rendered_unreachable: 4（与基线一致）
[PASS] F2_tui_sidebar_rendered_unreachable: 3（与基线一致）
[PASS] F3_cli_subcommand_without_help_arm: 1（与基线一致）
[PASS] F4_tui_slash_stub_advertised: 7（与基线一致）
[PASS] F5_tui_overlay_never_opened: 1（与基线一致）
        [1] overlay: overlay.palette_open
[PASS] G1_event_never_published: 1（与基线一致）
        [1] event: event.memory_ref
[PASS] G2_event_published_unconsumed: 3（与基线一致）
        [3] event: event.desktop_action_done event.plan event.review_done
[INFO] 1-2 处引用（可疑装饰接通）: research(1) serve(2) vault(2)
AUDIT_NAME=wiring OK
```

> 五轮复跑之间 `webui_ship_files` 从 786 → 790 → 796 → 800、`webui_test_files` 从 534 → 537 → 542 → 544，
> 是并发会话在加文件；这两数是**输入面大小**，不是债务计数，所以棘轮基线不受影响（各项仍逐条"与基线一致"）。
> `anchors` 11 → 13 → 17 是本篇**加轴**（F5 带来 2 个计算锚点、G 轴带来 4 个契约锚点），
> 不是原锚点变多后再变少。

| 轴 | 含义 | 实测 | 判定 |
|---|---|---|---|
| A | 声明在 `SUPPORTED_METHODS` 但两侧都无实现（幽灵声明） | **0** | 硬闸：非 0 即红 |
| B | 有实现，但**发运代码**（webui 非测试源）里没有任何字面量消费者 | **78** | 棘轮：只准减 |
| C | 有实现，只在 webui 测试里出现（契约测试断言了一个没人渲染的形状） | **7** | 棘轮：只准减 |
| D | `core/src` 顶层 `pub mod`，除自身目录外零生产引用（已剥离 `#[cfg(test)]`） | **3** | 棘轮：只准减 |
| E1 | 渠道模块定义了 `class *Channel` 却永不注册（`gateway/config.py` 无匹配 `type` 默认值） | **0**（修前 2） | 棘轮：只准减 |
| E2 | 有 `*ChannelEntry` 却没有对应适配器模块 | **0** | 棘轮：只准减 |
| E3 | 已注册但不在界面排序表 `channelPlatformOrder.ts` 里 | **0** | 棘轮：只准减 |
| E4 | Markdown 渲染提示指向磁盘上不存在的渠道类型 | **0**（修前 signal / sms / whatsapp） | 棘轮：只准减 |
| E5 | 渠道适配器除 `__init__.py` 的 re-export 外**零引用**（含测试） | **2**（terminal / websocket） | 棘轮：只准减 |
| F1 | `rail.rs` 有 `RailTab::X => render_x` 渲染臂，但全仓没有 `rail_tab = RailTab::X` 写入 | **4**（Tools / Context / Memory / Tasks） | 棘轮：只准减 |
| F2 | 同上，作用于侧栏 `SlotId::X => render_x` vs `active_sidebar = …` | **3**（Search / Skills / Commands） | 棘轮：只准减 |
| F3 | 在 `argv.rs::SUBCOMMANDS` 登记、`print_subcommand_help` 却无臂 ⇒ `--help` 报「未知子命令」+ exit 2 | **1**（browser） | 棘轮：只准减 |
| F4 | TUI `"x" => vec![UiEffect::Render]` 空壳，而 `x` 同时被帮助表对用户宣称 | **7**（compact / export / skills / mcp / automation / status / doctor） | 棘轮：只准减 |
| F5 | `WorkbenchState` 声明了 `pub *_open: bool`，全仓（剥测试后）没有任何 `= true` 写入 ⇒ 浮层字段活着、开关路径死了 | **1**（`palette_open`：只有 Esc 把自己关掉的分支，`UiEffect::OpenCommandPalette` 零生产者） | 棘轮：只准减 |
| G1 | `EventType` 变体在线名表里，但 Rust 侧（剥测试/注释/match 模式位）**零构造点** ⇒ 推送永远不存在 | **1**（`memory_ref`：`rail.rs` 真的渲染 `state.memory_refs`，唯一写入点是它的读取臂，而无人发布） | 棘轮：只准减 |
| G2 | 有构造点，但按 `gateway/events.rs` 现算的帧名在 webui 非测试源里**零订阅** ⇒ 每轮都发、界面一条不显示 | **3**（`desktop_action_done` / `plan` / `review_done`） | 棘轮：只准减 |
| 锚点 | E 轴 3 个 + F 轴 10 个（8 字面 + 2 计算）+ G 轴 4 个（线名表 / 帧前缀 / 重命名表 / 兜底前提绊线）在位 | **17/17** | 硬闸：任一动失即红 |

488 条已声明 RPC 中 **85 条（B+C ≈ 17.4%）在界面上没有任何入口**；另有 3 个 Rust 整模块、
2 个渠道适配器没人调用、**4 条事件推送发不出去或发了没人看**。用户的感受不是错觉，但**范围比"很多"精确得多**：RPC 缺口集中在
20 个前缀簇里，渠道层的真问题不在"清单缺项"而在 §3.6 那条**永不触发的提示机制**，
终端层的真问题在 §3.8 那 16 项**渲染器写好了却切不过去**的面板与空壳命令，
推送层的真问题在 §3.11 那 4 条**线名表里有、界面里没有**的事件（1 条零构造点 + 3 条零订阅）。

> **上面这一段是 2026-11-02 审计日的快照，别当现状读。** 2026-11-03 12:0x 复跑 `python scripts/audit-wiring.py`
> （只读，未 `--update-baseline`，`/tmp/aw_r4.log`，**exit 1**）的现值是：
> `declared 488 → 509`、`webui_ship_files 800 → 834`、`webui_test_files 544 → 574`、
> **A=0 / C=0 / G1=0 / G2=0 / 锚点 17/17 / `WIRING_SELFTEST: PASS`**，F1–F5 全部**原封不动**（4/3/1/7/1），
> D=3、E5=2 也原封不动。变化集中在两处：
> ① **G 轴四条债已还清**——§3.11 的 1 条零构造点（`memory_ref`）与 3 条零订阅（`desktop_action_done` /
> `plan` / `review_done`）全部归零，落点见工单 #107、#108（含 `EventType::MemoryRef` 变体连同反查表、
> 往返测试、TUI 读取臂**同批删除**，而不是留个空臂）。
> ② **B 轴新长出来 7 条，且闸门当场判红**：`budget.energy.report`、`capability.router.report`、
> `capability.router.usage`、`code.reuse.decisions`、`context.handoff`、`guard.approval.policy`、
> `sandbox.provider.capabilities`（基线 0 → 现值 7，`[FAIL] B_implemented_no_shipped_consumer`）。
> 这 7 条是本轮新功能自带的接线债，**处置见 #109**：逐条按「三判性」分诊（该有界面 / 该只走 RPC 面 /
> 该连实现一起摘除），**不许**用再跑一次 `--update-baseline` 把它抹平——那等于把闸门刚喊出来的
> 红灯抄成"基线本来就如此"，而这正是 B 轴存在的全部理由被反向使用。
> ⚠️ 复跑前先看 `git status` 的脏路径数：基线由并发会话在 11-02 20:32 整体重生成过，
> 我的"78→8→0"这类历史数字只有在同一棵树上才可比。

> **2026-11-10 现状（当前口径，以本条为准）**：`python scripts/audit-wiring.py` 实测
> `AUDIT_RC=0`、`WIRING_SELFTEST: PASS`、`declared=517`，**B = 0**、C = 0、G1 = 0、G2 = 0、锚点 17/17；
> B 轴曾长到 8 条（`session.acceptance.get/stats`、`code.reuse.decisions`、`context.handoff`、
> `guard.approval.policy`、`sandbox.provider.capabilities`、`sandbox.snapshot.create/restore`），
> 已在 **§7.4.1 逐条给出归宿**（7 条接上、1 条删除登墓碑），**没有一条留在基线里**。
> 同轮把已归零的 F2 / F4 / F5 基线收紧为 `[]`（§7.4.2）。
> 因此上文「85 条在界面上没有任何入口」只描述 11-02 那天，**不要当作现值引用**。

## 2. 怎么复跑 / 门禁自证

```bash
python scripts/audit-wiring.py                 # 判定（exit 0/1）
python scripts/audit-wiring.py --json          # 完整清单（排查用）
python scripts/audit-wiring.py --update-baseline   # 债务减少后重生成基线
```

棘轮不是空转，本次已用真值表自证（`ratchet()` 三种输入）：

```
grew_returns_false= True     # 基线 1 项、实测 2 项 → [FAIL] 并具名 `+ z.z`
shrank_returns_true= True    # 减少 → [PASS] 并提示同步基线
same_returns_true= True
SELFTEST= PASS
```

判据（每一条都朝"防假绿"方向收紧，宁可多报也不漏报）：

- **消费者必须是带引号字面量**（`"x.y"` / `'x.y'` / `` `x.y` ``）。点分名同样出现在 i18n 键、
  注释与文档里；裸子串匹配会把"文案里提过"冒充成"界面用上了"——这正是 #75 装饰性控制族、
  #79/#80 能力宣称漂移的同源错误。
- **`//` 行注释先剥掉再解析 `SUPPORTED_METHODS`**。不剥就会把注释里的 `"models.routing."`
  当成一条幽灵声明（本次第一版就中招，实测假幽灵 1 条 → 修判据后为 0）。
- **侧车实现只认两处权威**：`@_d.method("m")` 注册器（250 条）+ `gateway/scopes.py` 作用域表。
  不认任意 `"a.b":` 字典字面量——那会把配置默认值表当成实现，让 A 轴假绿（收紧前 py_impl=1418，
  收紧后 257）。
- **webui 测试文件单独成面**：只在测试里出现的方法进 C 轴，不进"已接通"。

已知局限（诚实列出）：若前端用**拼接名**调用（`'models.local.' + kind`），字面量判据会把它误报为
孤儿。本次对两个最可疑族做了人工核验，均为普通字面量调用，未发现拼接消费者：
[`webui/src/views/LocalModelsView.vue:422-561`](../../webui/src/views/LocalModelsView.vue) 用
`'models.local.ollama' / .system / .catalog / .status / .recommend / .download`；
[`webui/src/composables/channels/useChannelEditor.ts`](../../webui/src/composables/channels/useChannelEditor.ts)
的 `onboarding.channel.*` 命中处是注释。

## 3. 缺口在哪：20 个簇（B 轴 78 条 + C 轴 7 条）

实现位置全部逐条取证（`"m" =>` 分派臂），下表只列簇与判性。三种判性区别很大：

- **该显示没显示**：能力真的在跑，只是界面看不见 / 点不动 → 接通即收益。
- **冗余第二面**：同一能力有两条 RPC 面，UI 只用了其中一条 → 接通是错的方向，应该合并或删除。
- **非人面**：给模型/侧车用的工具面，UI 本就不该有入口 → 留在台账里防止被反复"发现"。

| 簇 | 条数 | 分派位置 | 判性 | 依据 |
|---|---|---|---|---|
| `desktop.*` | 9 | `methods.rs:877-879`（异步 spawn_blocking）+ `2396-2403`，实现在 [`core/src/gateway/desktop.rs`](../../core/src/gateway/desktop.rs) | **冗余第二面**（且模块文档已经在撒谎） | 模块头 §契约 自称"为前端『桌面控制台』面板提供"，而 UI 实际只调 `computer_use.action`（[`ComputerUseView.vue`](../../webui/src/views/ComputerUseView.vue)）。9 条 `desktop.*` 无任何字面量消费者 |
| `codeintel.*` | 4 | `methods.rs:2619-2622` → `crate::codeintel::gateway::{status,index,search,symbols}` | **该显示没显示** | 与 #51（符号骨架）/#59（repo map）同题：索引器已有 RPC 面，界面既看不到状态也没有检索入口 |
| `goal.*` | 4 | [`gateway/goal.rs:85,96,116,128`](../../core/src/gateway/goal.rs) | **该显示没显示** | `GoalPanel.vue` 只读渲染 `goal.objective/roundsStarted/phase`，没有 create/edit/blocked/begin_round 的任何入口 |
| `memory.*` | 4 | `methods.rs:2423,2424`（save/list）、`2442,2444`（synapse/tiered status） | **该显示没显示** | 即 #53 记忆管理面；`memory.synapse.status`/`tiered.status` 是纯只读状态，接通成本最低 |
| `models.local.*` | 4 | `methods.rs:1787,1790,1791,1797` → `local_models::{local_list,local_set_started,local_finetune_status}` | **冗余第二面** | UI 走的是 `.ollama/.system/.catalog/.status/.download`（见 §2 核验），这 4 条是同能力的旧面 |
| `plans.*` | 4 | `methods.rs:2537-2568` | **该显示没显示** | 计划台账 RPC 齐（create/list/checklist/analyze），界面没有一页 |
| `devices.*` | 3 | `methods.rs:799-801` → [`gateway/devices.rs`](../../core/src/gateway/devices.rs)（HA 适配器，L2/L3 走审批门） | **该显示没显示** | 万物互联 WP1：后端已实装（含 `configured:false` 诚实回落），UI 零入口 |
| `long_running.*` | 3 | `methods.rs:2573-2575` | **该显示没显示** | 长跑任务的 pause/resume/checkpoint 无控制条 |
| `tasks.checkpoint.*` | 3 | `methods.rs:2593-2595` → `checkpoint_rpc` | **该显示没显示** | 检查点列表/回放/放弃三连，界面没有；与 #54（轨迹导出）同题 |
| `market.*` | 3 | `methods.rs:2644-2654` | 待核 | 市场搜索/分类/升级：需确认 UI 是否走 `plugins.*` 另一面（可能是冗余第二面） |
| `model.*`（deepseek.render/parse、tokenizer.status） | 3 | `methods.rs:1777,1778,1783` | **非人面**偏多 | 模板渲染/解析是调试与侧车用途；`tokenizer.status` 属该显示没显示（与 #16 用量条同题） |
| `registry.*` | 3 | `methods.rs:1841-1843` → `platform::registry` | **该显示没显示** | 平台注册表 register/status/unregister 全无入口；与 #72 单调性守卫同题 |
| `terminal.backend.*` | 3 | `methods.rs:2604-2606` | **该显示没显示** | 后端探测/切换没界面，用户不知道自己的终端跑在哪种后端上 |
| `tools.web_*` | 3 | `methods.rs:903-905` | **非人面** | 模型工具面经 RPC 暴露；真正的工具调用走进程内工具注册表（该簇的债是"RPC 面没人用"，不是"能力没用上"） |
| `brain.*` | 2 | `methods.rs:814,815` → `aris_brain` | **该显示没显示** | 昼夜节律/交互与桌宠助理（#89）天然同题 |
| `session.budget.get/set` | 2 | `methods.rs:2204,2210` | **该显示没显示** | 与 #16 TokenMeter 同一屏可解决 |
| `sessions.replay/resume` | 2 | `methods.rs:2078,2079` → `assistant::sessions_*` | **该显示没显示** | 远程助理 N2「手机一屏」正需要 resume；桌宠助理也需要 |
| 单条：`agent.selfcheck` `artifacts.get` `channels.list` `chat.clarify` `context.rollback` `exec.proposals.pending_count` `guard.permission_matrix.status` `harness.status` `host.metrics` `mcp.list` `mode.status` `plugin.approval.status` `plugins.mcp.call` `router.decision` `sandbox.terminal.status` `selfevolve.cycle` `taskBall.show` `wish.parse` | 18 | 见 `--json` 逐条分派位 | 混合 | 其中 `channels.list` 只是 Rust 降级桩（`methods.rs:2468` 返回 `degraded:true`），侧车未注册 → 真正的**孤儿契约**，A 轴靠路由表成员才没判红 |

**C 轴（只在测试里消费，7 条）**：`queue.start/pause/resume/cancel`（[`TaskQueuePanel`](../../webui/src/components/settings/TaskQueuePanel.vue) 发运代码只用 `queue.enqueue/list/move`）、
`onboarding.channel.enable/disable`、`exec.approval.status`。这三组最危险——**契约测试绿了，界面却没有这根控件**，
属于"测试替产品撒了谎"，比 B 轴更需要优先收口。

**D 轴（整模块零生产引用，3 个）**：

| 模块 | 公开面 | 来历与判定 |
|---|---|---|
| `core/src/workflow/` | `WorkflowSpec/WorkflowEngine/RalphRound/fanout_plan` | 由 `642c1716 feat(dsh): 融合 v8 — 剩余四项一次性收尾（workflow/ralph + …）` 引入。提交信息说"收尾"，实际只有模块落盘、没有任何分派 → **能力宣称与代码漂移**（#79/#80 同源），且是 DSH 融合线（#66/#82）的漏项 |
| `core/src/recovery/` | `RecoveryManager::{checkpoint,restore_by_label,labels,has}` | 自首个提交（`9362b1f7` 初始化仓库）就在，从未被引用 |
| `core/src/dev/` | `DevPipeline/LayerBudget::allocate/DevIntent::classify_intent` | 由 `95f1d3f8 后端既有改动落库` 引入，零消费者 |

`node` 模块（N1 局域网节点闸门）也零引用，但**有意为之**：先落凭据/配对/审计，监听器等不变量 #1
局域网例外拍板（`docs/plans/2026-11-02-remote-assistant-node.md`（历史标识 `b6ab2b6b:docs/plans/2026-11-02-remote-assistant-node.md`） §N2）。
它记在基线 `module_allowlist` 里并附解锁条件——豁免表必须写理由，不是垃圾桶。

## 3.5 渠道层单独查了一遍（用户点名的就是它）

结论：**渠道层是本项目接通得最好的一层**，但不是零缺陷。判据与实测：

- 界面目录是**由后端驱动的**（`onboarding.catalog` / `channels.get` / `onboarding.channel.probe` /
  `onboarding.channel.upsert` 四条 RPC 边，见
  [`webui/src/composables/channels/useChannelEditor.ts:16`](../../webui/src/composables/channels/useChannelEditor.ts)），
  所以"新增渠道没有界面"这一类不会发生；8 个已注册类型
  （dingtalk / discord / feishu / matrix / qq / slack / telegram / wecom）与
  [`channelPlatformOrder.ts:5-6`](../../webui/src/composables/setup/channelPlatformOrder.ts) 的
  排序表**完全一致**（E3=0）。`channels.list` 是唯一孤儿 RPC（Rust 侧只有 `degraded:true` 桩，
  侧车未注册），已计入 B 轴。
- **真缺陷（修前 E1=2）**：`channels/terminal.py` 与 `channels/websocket.py` 各自定义了
  `TerminalChannel` / `WebSocketChannel`，但 `gateway/config.py` 里没有 `type` 默认值等于
  `terminal` / `websocket` 的 `*ChannelEntry`，于是
  [`registry.py::_resolve_entry_model`](../../pyengine/src/opensquilla/channels/registry.py) 返回 None，
  `_discover_builtin()` 静默跳过——调用方只在 `ImportError` 时打日志，**None 没有任何信号**。
  运行时探针实测（非推断）：
  `discover_channel_names()` 曾枚举 18 个名字，其中 8 个注册、**10 个静默返回 None**。
- 顺带发现同类噪声：`admission` / `contract` / `delivery_store` / `stream_policy` 等 8 个**支撑模块**
  也被当成"潜在渠道"枚举一遍再扔掉，让"枚举结果"完全不能当注册表普查用。

**已修（本轮，pyengine 无并发占用）**：把支撑模块写进 `_INTERNAL`、把 `terminal` / `websocket`
写进 `_HIDDEN` 并注明理由（缺 entry 模型 + 无消费者，晋升需要两者而非一个 re-export）。
修后运行时与静态判据**双向对齐**：

```
runtime candidates = ['dingtalk','discord','feishu','matrix','qq','slack','telegram','wecom']
static  candidates = 8   registered = 同上 8   E1 = 0
```

**没有假装债务还清**：`terminal` / `websocket` 从 E1（静默跳过）移到 **E5=2（零引用死适配器）**——
名单化只是把状态说清楚，不等于接通。它们的处置（补 entry 模型并给入口 / 删除）进 §4 的 W6，
需要一次产品判断。桌面端"手机一屏"若走 WebSocket，`websocket.py` 是现成落点，与 N2 同批做最省。

## 3.6 渠道渲染提示：一条**接通了却永不触发**的机制（本轮已修）

这是 §1 末尾所指的"渠道层真问题"。它不属于"缺清单"，也不属于"缺 RPC 入口"——
它**每一段都接好了，只有两端词汇不通**，所以整条机制在生产里恒等于不存在。

机制本来的样子（三处都在，逐一取证）：

1. 管线步骤已注册：`inject_platform_hint` 在
   [`engine/runtime.py`](../../pyengine/src/opensquilla/engine/runtime.py) 的 turn 管线里，
   顺序为 `filter_skills → inject_subagent_grounding → inject_platform_hint → apply_prompt_cache`。
2. 提示表在渠道注册表：`registry.py` 的 `_MARKDOWN_RENDER_HINTS`。
3. 缓存**依赖**这个提示：[`engine/steps/prompt_cache.py:38`](../../pyengine/src/opensquilla/engine/steps/prompt_cache.py)
   `channel_pinned = bool(ctx.metadata.get("platform_markdown_hint"))` —— 命中的渠道要把
   这段指令焊进可缓存前缀。**所以"它没生效"不是无害的：它让缓存分叉策略建立在一段永不存在的文字上。**

两层不匹配，任何一层单独存在都足以让机制失效：

- **第一层：表键是幽灵类型**。修前 E4=3 —— `whatsapp` / `signal` / `sms`，磁盘上没有这三个适配器模块。
- **第二层（真正的根因）：查表用的键不是类型，是用户自己起的渠道名。**
  [`gateway/routing.py`](../../pyengine/src/opensquilla/gateway/routing.py) 的
  `build_channel_route_envelope` 把 `channel_name` 与 `channel_type` 都填成 `session_prefix`；
  [`engine/runtime.py:7058`](../../pyengine/src/opensquilla/engine/runtime.py) 再把
  `tool_context.channel_kind` 塞进 `initial_metadata["channel_kind"]`，步骤就用它查表。
  同一字段在别处的用法就是铁证：
  [`tools/policy_config.py:496`](../../pyengine/src/opensquilla/tools/policy_config.py)
  `get_field(channels, ctx.channel_kind)` —— `channel_kind` 是**配置里渠道条目的名字**（每渠道工具策略
  本来就按名字取），于是"用户把渠道改成任何别的名字"这一件事，就让即使写对了的键也永不命中。
  换句话说：**表就算写全了 8 个真实类型，也只在渠道恰好没改名时才有用。**

该给谁的提示，是逐条读发送路径定的，不是猜的：

| 适配器 | 出站证据 | 判定 |
|---|---|---|
| `qq.py:454,466` | `msg_type=0`，`text` 原样送出 | 需要"用纯文本" |
| `telegram.py:790` | `parse_mode` **只从 metadata 读**，全仓无写入方 → 恒不下发 | 需要（默认按纯文本渲染） |
| `slack.py:343` | `text` 原样，但 Slack 自带 mrkdwn 方言 | 需要，且**措辞不同**（不是"别用 Markdown"，而是"用 mrkdwn，别用 CommonMark"） |
| `matrix.py:685-688` / `discord` | matrix 每条文本路径都带 `format=org.matrix.custom.html` + `formatted_body`（`_render_html` 真跑 `markdown.markdown`）；discord 原样交给平台、平台自己渲染 CommonMark | **不能**提示，否则命令模型放弃渠道真支持的排版 |
| `wecom.py:986` 对 `wecom.py:1043` | **同一条 `send()` 两个分支口径不同**：websocket 回复发 `msgtype:markdown`，`_build_send_payload` 给 API 路径拼的却是 `msgtype:text` | 需要第三档"路径不一致"：单说渲染或单说字面量都是撒谎 |
| `dingtalk.py:673-696` 对 `799` | `send()` 走 `ChatbotHandler.reply_text`（标记原样到达），只有 `send_streaming()` 用 `MarkdownCardInstance` 真渲染；流式中途失败回退逐条投递时也走纯文本 | 同上 |
| `feishu.py:104` | `_normalize_outbound_text` 删掉标题/`**粗**`/行内码外壳与围栏行、链接改写；**单星斜体与竖线表格不转换** | 需要，且措辞不同于 qq（格式**静默消失**，不是显示成字面量） |

修法（分两层，全在我本轮所有的 pyengine 文件里）。第一层先把"能不能提示"接上，
第二层把"谁该被提示"从手工清单改成适配器自声明——因为第一层做完我就发现：
**手工表本身就是下一个漂移点**（上一节 8 个渠道里我逐条读发送路径才敢写，
而读的时候已经读到两处"同一条 send() 两个分支口径不同"，一张静态表根本表达不了）。

**层一 · 接通（词汇与查法）**

- 表键改为**注册表类型 slug**，不是用户起的名字。新增
  `registry.py channel_type_for_name(config, name)`：查配置把条目**名字**解析成**类型**，
  解析不出来时步骤回落直接查表，因此 `cli` / `web` / `subagent` / `cron` 这些非渠道面行为不变。
- 步骤 [`engine/steps/inject_platform_hint.py:22-23`](../../pyengine/src/opensquilla/engine/steps/inject_platform_hint.py)
  先名字→类型，再取提示；命中才写 `## Channel Rendering` 段并落 `platform_markdown_hint=<类型>`
  （缓存钉的正是这个**类型**值）。
- 措辞按损坏方式分开写，不合并成一句：**原样发出**（qq / telegram / slack 的 text）说"会显示成字面量"；
  **改写后变差**（feishu）说"格式静默消失"并点名哪些没了、哪些仍是字面量；slack 单独说 mrkdwn 方言。
  对它说"会显示成字面量"是错的，真相是"结构被吃掉"，比字面量更难被发现。

**层二 · 单一真相源（本轮补做完，原记在"留着"里）**

- 适配器自声明：8 个 `PUBLIC_VENDOR_ADAPTERS` 各自的模块上写
  `OUTBOUND_TEXT_RENDERING = "verbatim" | "rewritten" | "markdown" | "mixed"`，
  紧跟既有的 `CAPABILITY_TIER`，取值合法性由
  [`channels/contract.py`](../../pyengine/src/opensquilla/channels/contract.py) 的
  `assert_outbound_text_rendering` 在 `run_channel_contract` 里统一校验
  （照 `assert_capability_tier` 的既有形状：显式 `raise`，`python -O` 下仍然生效；**故意不给默认值**——
  没声明就是"这一条我们不知道"，不该猜）。
- `registry._MARKDOWN_RENDER_HINTS` 因此**降级成措辞覆盖表**（只剩 slack / feishu 两条），
  成员资格改由 `_declared_text_rendering()` 读适配器声明推导：`markdown` → 无提示，
  其余三档 → 该档默认文案，覆盖表存在则优先。**"哪些渠道需要提示"从此只有一个来源。**
- 读声明时只 import `discover_channel_names()` 已经给出的模块名，配置里的类型字符串
  不能把任意模块拉进进程。
- `mixed` 这一档是读代码读出来的，不是设计出来的：wecom 的 websocket 分支与 API 分支、
  dingtalk 的 `send()` 与 `send_streaming()` 口径不同。布尔表达不了它，三态也表达不了——
  这正是 §3.6 一开始 `ChannelMeta.markdown_capable` 那个死字段没人填的原因。

护栏放在**门禁会跑**的目录
[`tests/unit/engine/test_platform_hint_channel_wiring.py`](../../pyengine/tests/unit/engine/test_platform_hint_channel_wiring.py)，
12 个用例（实测 `12 passed`）。专门钉死这次的坑：
①「8 个公开适配器都声明了合法取值」；②「提示域 == 声明非 `markdown` 的集合」——手工清单回不来；
③「声明 `markdown` 的渠道拿不到提示」；④「条目名为 `我的QQ助理`、类型为 `qq` 时提示**仍然**触发」；
⑤「feishu 措辞是"改写"不是"字面量"，且不等于通用 rewritten 文案」；⑥「覆盖表键必须自己声明过出站行为」
——防止"有人顺手写了条文案"被读成"这个渠道需要提示"，那又是第二个真相源。

审计侧同时加了**锚点硬闸**（§1 表的"锚点"行）：`_INTERNAL` / `_HIDDEN` / `_MARKDOWN_RENDER_HINTS`
三个容器锚点任一动失即红。原因很具体——上一版的解析器按 `NAME = ` 找容器，若有人把 `frozenset(` 改成 `set(`，
或把提示表的值从 `_PLAIN_TEXT_MARKDOWN_HINT` 换成别的常量，正则读空 = **"债务自己清零"的假绿**。
锚点丢失时对应轴计数不可信，所以它按 §8「跳过 ≠ 通过」必须红，而不是退化成 0。
注意口径变化：E4 现在守的是**覆盖表**键合法性（仍是"键必须是磁盘上真实模块"），
提示域的完整性改由上面那条门禁跑的推导断言守——比 E4 更强，因为它要求与适配器声明逐一对齐。

顺手修了一处**测试替产品撒谎**：`tests/test_engine/test_prompt_design_stage1.py` 原来用
`"whatsapp"` 当渠道词表（断言一条磁盘上不存在的链路），已换成真实的 `qq`。
E4 从 3 → **0**，基线已 `--update-baseline` 重生成。

仍然留着的两条（诚实记录，没假装做完）：

- `channels/types.py:199 ChannelMeta` —— **整个 dataclass 零实例化**：全仓 grep 只有类定义本身、
  `channels/__init__.py` 的 import、`__all__` 字符串三处命中，没有生产者也没有消费者
  （webui / core 侧同样 0 命中）。所以 `markdown_capable:204` 不是"忘了填的字段"，
  而是"设计了一层运行时元数据却从未装载"。本轮没把声明放进它（放模块常量上，理由见层二：
  `CAPABILITY_TIER` 那套才是本仓已被消费的声明形状），也没删它——删掉的只是谎言，不是接通，
  而它作为 `__all__` 的公开面属于上游 API，删除要单独拍板。
- `channels.list` 仍是半面（Rust 侧只有 `degraded:true` 桩，侧车未注册，见 §3.5），在 W4 处置。

## 3.7 渠道面板被**自家降级桩恒抢答**（本轮查明，未修——文件归并发会话）

§3.6 修的是"提示没注入"。顺着渠道层再往下挖一层，撞上一个**更大**的：
渠道页那个列表本身在双引擎模式下永远空。

判据链（全部静态可查，本轮逐条读过）：

| 事实 | 位置 | 后果 |
|---|---|---|
| `channels.status / pairings / list` 三条列在 `RUST_FIRST_METHODS` | [`core/src/gateway/methods.rs:376-378`](../../core/src/gateway/methods.rs) | 优先于 Python 前缀代理 |
| 异步分派顺序：`PY_FIRST`(:1078) → **`RUST_FIRST`(:1103)** → `is_python_method`(:1141) | 同上 | 侧车在线时 `channels.*` 仍被 Rust 应答 |
| 同步分派顺序：`RUST_FIRST`(:2713) → `is_python_method` 直接 `Err(NOT_IMPLEMENTED)`(:2718) | 同上 | 同步路径**根本没有**代理分支 |
| 桩体硬编码 `{"channels": [], "degraded": true, "degradedReason": "sidecar_unavailable…"}` | [`methods.rs:2457-2472`](../../core/src/gateway/methods.rs) | `dispatch_rust` 返回**非 null** ⇒ 上面的 `if !v.is_null()` 直接落地 |
| 紧邻注释写「这三条只在**侧车不可用**时才会命中」 | [`methods.rs:2452`](../../core/src/gateway/methods.rs) | **注释是假的**；侧车在线时它照答，`degradedReason` 那句话当场撒谎 |
| 侧车真实现逐条输出 name/type/status/enabled/capabilities/diagnostics/bootId | [`pyengine/src/opensquilla/gateway/rpc_channels.py:327-343`](../../pyengine/src/opensquilla/gateway/rpc_channels.py) | 更完整的实现**永不执行** |
| 渠道页列表**只**读 `channelsData.channels`，没有配置回落 | [`webui/src/views/ChannelsView.vue:575-583`](../../webui/src/views/ChannelsView.vue) | 桩答 `[]` ⇒ 面板空；概览页同样 [`OverviewView.vue:539`](../../webui/src/views/OverviewView.vue) |
| `degraded` 在前端**无任何消费者**（`webui/src` 全量 grep 只有 chat/session/doctor/pet 命中） | — | 没有"降级态请重试"的界面，也没有回落 |

这个缺陷族**本仓已经认过一次账**：[`methods.rs:203-209`](../../core/src/gateway/methods.rs)
把 `onboarding.catalog` / `router.selflearning.status` / `providers.status` 改列 `PY_FIRST` 时写的
原因原话就是「Rust 的降级实现**恒抢答**，Python 侧更完整的真实现永不执行，用户看到『恒空』」。
同一段还留下反面教训：`onboarding.status` **刻意不翻**，因为两侧应答形状不同，
翻上去 webui e2e 从 95 passed 掉到 46（−49）。

所以修法不是"一行改表"，而是一条有前置的三步：

1. **先对齐形状**：拿 `rpc_channels.py` 的应答字段逐项对照 `ChannelsView.vue` /
   `channelFacts.ts` / `usePendingRestart.ts`（后者按 `boot_id` 做重启对账，桩里没有同名字段时
   会走"只能手动清"分支）。
2. **再翻优先级**：`channels.status` / `channels.pairings` 移入 `PY_FIRST_METHODS`
   （同在 `PY_ENGINE_PREFIXES` 里，离线自动落回 RUST_FIRST 桩 = 与修复前离线态一致）。
3. **A/B 实测钉死**：起一次真网关，配一个渠道，比较翻转前后的 `channels.status` 应答与
   webui e2e 计数。**本轮只有静态证据，没有这一跑，所以不声称已修。**

`channels.list` 的裁决不同：**摘除，不补注册**。理由不是"懒得写"，是三条硬事实——
① 侧车从来没实现它（`pyengine` 全量 grep 无 `@_d.method("channels.list")`）；
② 它想给的东西是 `channels.status` 的**真子集**（后者按已配置实例逐行输出，
前者按类型列清册，而清册真值另有其源：[`onboarding/channel_specs.py:579-619`](../../pyengine/src/opensquilla/onboarding/channel_specs.py)
供 `onboarding.catalog` 的 `channels` 键）；
③ 补上去 = 同一份数据第二个真相源，正撞 [`methods.rs:144-158`](../../core/src/gateway/methods.rs)
写死的"读链路必须与写链路同源"。
摘除要**同批改两处**：`protocol.rs:261`（声明）+ `methods.rs:378 / :2468-2472`（实现）+
两处注释的"三条"改"两条"；只删实现不删声明 = A 轴幽灵声明 +1，硬闸当场红。
B 轴同时 −1（`channels.list` 现以"有实现无入口"记在 B 里）。

## 3.8 终端面（TUI / CLI）：渲染器写好了，但切不过去（F 轴，本轮新增长轴）

A–E 全在对账网关面，而 AGENTS.md 开头第一句是「**终端优先**的智能体工作台」。
本轮给这两张脸补了判据，实测 15 项（第三轮加 F5 后为 **16** 项）。根因不是"没人写面板"，是**没有任何闸门看得到可达性**：

- CLI 顶层其实治理得不错：`argv.rs::SUBCOMMANDS` ↔ `route_table.register` ↔ `print_top_help`
  三条腿有同源测试（[`core/src/cli/program.rs:4009-4020`](../../core/src/cli/program.rs)），
  再加 Tier 0–2 文档门禁（[`docs/agents/06-doc-cli-drift.md`](../../docs/agents/06-doc-cli-drift.md)）。
  但那是**四张表**里的前三张 —— `print_subcommand_help` 的臂表没有测试，F3 由此漏出。
- TUI 一份同类闸门都没有。它唯一的"契约"测试断言的是**数量**：
  `assert_eq!(ids.len(), 36, "跨形态契约应为 36 槽")`
  （[`core/src/tui/workbench/slot.rs:175-178`](../../core/src/tui/workbench/slot.rs)），
  而 `register_builtins` 只注册 5 个。这是**假契约**：它能在 36 个槽位全都不达的情况下长绿。

五项判据与实测（判据一律取「有渲染器 / 有登记 / 有声明」∖「有写入路径」，两端都字面量匹配）：

| 项 | 已写好的东西 | 缺的那一条边 |
|---|---|---|
| **F1 = 4** | 8 个 `RailTab` 全都有渲染臂：`RailTab::Tools / Context / Memory / Tasks => render_*`（[`region/rail.rs:29-37`](../../core/src/tui/workbench/region/rail.rs)） | 全仓 `rail_tab = RailTab::X` 的写入**只有 4 个**（Ctrl 键族，[`state.rs:725-739`](../../core/src/tui/workbench/state.rs)）。`/ctx` `/memory` 确实发了 `SwitchRailTab`（[`command.rs:169-170`](../../core/src/tui/workbench/command.rs)），但该效果在 [`mod.rs:823-830`](../../core/src/tui/workbench/mod.rs) 的 `\| UiEffect::SwitchRailTab(_) \| … { /* 已在 state 生效或占位 */ }` 里被吞掉 ⇒ 键入后**屏幕上什么都没有** |
| **F2 = 3** | `render_sidebar` 有 5 个真渲染臂（FileTree/Search/Skills/Sessions/Commands，[`region/sidebar.rs:37-41`](../../core/src/tui/workbench/region/sidebar.rs)） | `active_sidebar = SlotId::X` 的写入只有 FileTree 与 Sessions 两个 ⇒ Search / Skills / Commands 三个面板**选不中** |
| **F3 = 1** | `browser` 在 `SUBCOMMANDS`（[`argv.rs:88`](../../core/src/cli/argv.rs)）且已路由（`route_table.register("browser", …)`，[`program.rs:70`](../../core/src/cli/program.rs)） | `print_subcommand_help` 19 个子命令只写了 18 个臂 ⇒ `marguerite browser --help` 落进 `_ => { eprintln!("错误: 未知子命令 '{name}'"); exit(2) }`。**当场可复现**，且现有同源测试看不见这第四条腿 |
| **F4 = 7** | `/compact /export /skills /mcp /automation /status /doctor` 在帮助表里对用户宣称（`all_commands()` + `help_text()`，[`command.rs:69-75, 461`](../../core/src/tui/workbench/command.rs)） | 它们在 `dispatch` 里的实现原样是 `"compact" => vec![UiEffect::Render]` —— 不改任何状态，只重绘一帧 |
| **F5 = 1**（第三轮新增） | `WorkbenchState` 声明了 2 个浮层开关字段：`pub help_open: bool`、`pub palette_open: bool`（[`state.rs:461-463`](../../core/src/tui/workbench/state.rs)） | 剥掉测试后，全仓 `*_open = true` 的写入**只有 1 条**：`state.help_open = true`（[`command.rs:191`](../../core/src/tui/workbench/command.rs)）。`palette_open` 只在 `:511` 初始化 false、`:770-771` 被 Esc 关成 false，`UiEffect::OpenCommandPalette` 零生产者（声明在 `state.rs:1163`，唯一引用是 `mod.rs:830` 的吞并臂）⇒ **命令面板是一个只有"关掉它"这条代码的死开关** |

F5 的两面自证（变异测在 `.f5mut` 临时副本上做，**原始文件一个字节没动**，测后校验 mtime 仍为 11:39 / 11:55 / 10-25）：

```
  [PASS] live               :: items=['overlay.palette_open'] fields=2 anchors=[]
  [PASS] mutant-regression  :: items=['overlay.help_open','overlay.palette_open'] anchors=['overlay_true_writer']
  [PASS] mutant-blind       :: items=[] fields=0 anchors=['overlay_open_field']
  [PASS] mutant-fixed       :: items=[] fields=2 anchors=[]
F5_SELFTEST=OK        （SELFTEST_RC=0）
```

四个用例各有存在理由：`live` 是**正控**（`help_open` 有写入所以不报，证明判据不把真通路误报成债）；
`mutant-regression` 证明把健康浮层改成恒 false 会具名变红；`mutant-blind` 证明字段名约定被换掉时
判据读空**不会**伪装成"全部接通"（读空即锚点红）；`mutant-fixed` 证明债务真的还清时锚点仍看得见。
判据只认字面赋值与结构体字面量两种写法；将来若改成 `state.set_help_open(true)` 这类 setter，
它会**误报为打不开**（红，不是绿）——按「宁多报不漏报」处理，修法是扩判据，不是把字段从基线里抹掉。

F 轴之外还有三类**没被计入**的（记在这里，免得下轮当新发现重新查）：

- **空转的第二张表**：快捷键表 `shortcut.rs::builtin_shortcuts()` + `detect_conflicts()` 的唯一调用点是它自己的
  3 个测试，真键位硬写在 `state.rs:712-746`。两张表**都不驱动运行时**。
  （原本和它并列的**命令面板**自第三轮起已由 **F5** 具名计入，不再属于"没被计入"。）
  本轮把这轮子账做尽了，实测双向漂移（宣称表 `builtin_shortcuts()` **20 行**，逐行取自函数体而非全文件 grep；
  真臂在 `state.rs:700-770`，Ctrl 族 13 个 + Alt+V + Esc）：
  - **表里宣称、工作台代码里没有的（6 行）**：`Ctrl+X c / n / t / e / q` 五条 Leader 和弦**完全无实现**——
    `Char('x')` 在 `state.rs` 里一次都不出现，`leader|chord|pending_key` 在整个 TUI 里零命中；
    `Tab` 只在 legacy 面有臂（`core/src/tui/app.rs:183`、`core/src/tui/input.rs:262`），而 legacy 面
    要靠 `MARGUERITE_LEGACY_UI` 才走（[`tui/src/main.rs:35-40`](../../tui/src/main.rs) 默认是 `WorkbenchApp`）。
  - **代码里有、表里没写的（3 个）**：`Ctrl+M`（Models，:728）、`Ctrl+5`（Deploy，:734）、`Ctrl+6`（Collab，:738）
    三个真臂不在宣称表里。**这恰好是 F1 的另一半解释**：4 个"写不出来所以切不过去"的
    `RailTab`（Tools / Context / Memory / Tasks）既没有真键位也没有宣称键位，
    而能切过去的 3 个反而没人告诉用户——所以 F1 不是"漏了几个渲染"，是**可达性与宣称两张表互相不认识**。
  表不驱动运行时这件事，本轮有一个**具名的坏行**当证据：`shortcut.rs:122-123` 把
  `ShowHelp` 绑在 `Esc` 上，而 `ShowHelp` 这个效果在 `mod.rs:823-830` 被吞，Esc 的真行为是
  **关闭**帮助（`state.rs:767-768`）——这一行既不开浮层也不关浮层，只是表里挂着的一个名字。
  若下一轮想把它再扩一轴（暂记 **F6**，每个 `action: X` 要么有对应状态写入、要么效果在
  `apply_effects` 有落点，否则具名报红），判据**必须分面**——这条教训在 F5 落地时被真的用上了：
  `/help` 走 `command.rs:191` 的 `state.help_open = true` ⇒ `mod.rs:788-790` `render_help_overlay`，
  链路是通的，所以"ShowHelp 被吞"只伤害 shortcut 面、不伤害 slash 面。不分面的判据会把这条真通路误报成债
  （F5 的 `live` 用例就是把 `help_open` 当正控，验证它**不**被报）。
- **`/new` `/restore` 与 `Alt+V`**：它们发的 `NewSession` / `RestoreSession` 也被 `mod.rs` 吞掉，
  但 F4 的判据只收"字面 `vec![UiEffect::Render]`"，**故意不把它们算进来**（判据不能为了数字
  好看而扩张）。`MainTab::Code` 更直白：渲染函数忽略 `_state`，把"代码视图（…填充）"这行字
  画在屏上，然后 `let _ = block;`。
- **两份发运文档在撒谎**：`docs/cli-reference.md:11` 写「双原生前端（ratatui TUI / **egui 桌面**），
  **无 Web 端**」——与 AGENTS.md §1 直接冲突（egui `desktop/` 已删除，GUI 是 Tauri 壳，
  Web 控制台是唯一主窗口）；`:339` 又写"完整键位见工作台内 `?` 帮助（如已实现）"。本轮逐条查证：
  `?` **确实没有任何键位绑定**（`grep -rn "'?'" core/src/tui/` 只命中 `region/status.rs:30` 的
  `unwrap_or('?')` 兜底字符），但帮助浮层**确实已实现**——`/help` 写 `state.help_open = true`
  （`command.rs:191`）后由 `mod.rs:788-790` 渲染，并由 `command.rs:532` 的断言把守。
  所以正确修法是**文档追上代码**（改成「`/help` 打开、`Esc` 关闭」），不是删掉一句宣称。
  文档漂移门禁按 `marguerite <sub>` 字面匹配，这两条都不在它视野里。

**本轮只落判据，不落修**：F 轴五项的修改点全在并发会话正在施工的文件里
（`core/src/tui/workbench/*`、`core/src/cli/*`、`docs/cli-reference.md` 均 dirty）。
最便宜的一刀留给下一轮：4 处一行式写入（`rail_tab = RailTab::Tools/Tasks` + 两个键位，
`command.rs:169-170` 补同一行状态写）就能把 4 个已宣称的面板从"看不见"变成"看得见"——
比删掉 `"Tl"` / `"Tk"` 两个标签诚实，后者是**藏**而不是**接**。

## 3.9 `workbench/` 子项目：五张面里唯一"能装但装不进去"的（本轮查证，结论是**产品决策缺口**，不是代码谎）

起因是我自己的一个假设——"整个子项目做了却没显示出来，可能比 F 轴还大"。查完**假设被部分推翻**，
但剩下一条真缺口，值得记下来免得下轮重新猜。四条实测事实：

| 事实 | 证据 |
|---|---|
| 桌面安装包**不含**它 | `gui/src-tauri/tauri.conf.json` 的 `bundle.resources` = `webui/dist, skills, resources, resources/modes, resources/pyengine, resources/btpanel-mcp, resources/docs, resources/scripts` —— 无 workbench；`scripts/package_app.cmd` 里 `workbench` 零命中 |
| 四个入口里也**进不去** | `grep` 发运源码：`core/src` / `webui/src` / `tui/src` 除 `gateway/team.rs:55` 的一句注释外 0 引用；`core/src/cli/argv.rs` 里没有 `workbench` 子命令 |
| 它**有**自己的发布路径，但是纯手工且已过期 | `python workbench/packaging/package_workbench.py`（`workbench/README.md:55`），唯一现存产物 `workbench/dist/Marguerite_Workbench_1.1.0.zip` 的 mtime 是 **2026-08-24**，而 `git log -1 -- workbench` = `107a83a2 2026-10-31`；`dist/` 被 `.gitignore:52` 忽略，所以产物不随仓库走 |
| CI **只测不发布** | `.github/workflows/ci.yml` 六个 job（docs/rust/webui/gui/pyengine/**workbench**），workbench job 跑后端测试与版本一致；`release.yml` 只产 `marguerite-core-$TAG-$TARGET.zip`，没有任何步骤产出 workbench 的 zip |

**没有文档谎**：README×2（`README.zh-Hans.md:433-439`）、`AGENTS.md` §1 都明写它是**独立子项目**、
自己的 `VERSION`（1.1.0，与引擎 0.2.20 无关）、`:8011`、且**不是**第五个前端；
`README.md:175` 还专门说架构图"故意不画它"。三处口径一致，所以"孤儿"这个指控不成立。
顺带把一条旧误判钉死：`docs/UNIFIED_WORKBENCH_MERGE_PLAN.md:253` 早就在讨论 18790 与 8011 两个端口如何并轨。

**剩下的真问题是产品发运决策**，三条候选（裁决与理由见 §4 的 **W8**，工单 **#105**）：
① **让它随桌面端发运**——把 SPA 构建产物接进 `bundle.resources` 并从 webui 给一个入口（代价：两套前端
token/导航分类法重新同题，正是 `gui/src` React 当初被归档的原因，见 AGENTS.md §1）；
② **保留独立产物但补上流水线**——CI 加一个 job 跑 `package_workbench.py` 并上传 zip，
把"手工且两个月没打"变成"每次发版都打"（代价小，但界面仍然互不相见）；
③ **明确降级为内部工具**——那 `README.md:407` 的"this sub-project ships"要收窄成"代码随仓库发布、
产物需自行打包"，别让读者以为装了 Marguerite 就有一个 :8011 的实验台。

**Why 记进台账**：用户的原话是"整套渠道层和功能没有完整实现或者连起来…没显示出来"，
`workbench/` 是字面意义上最大的一整块——71 个离线用例、自己的版本线、自己的前端，
而**任何装过桌面版的人都看不到它**。它是"没连起来"的上界样本，F 轴这类字面量判据抓不到它
（没有任何"应当引用它却未引用"的表可对账），只能靠这条人肉核验，所以必须落字。

## 3.10 webui 导航面：**查过了，没有债**（第四轮的假设被推翻，记下来免得重查）

假设很自然：F 轴证明"TUI 画得出来却切不过去"，那主界面（webui，Tauri 唯一加载的那张脸）
大概也有一堆"路由注册了但侧栏没有"的页面——这一族若存在，比 F 轴更贴近用户说的"没显示出来"。
实测**不成立**，但过程里挖出两条会让未来导航扫描轴假红的判据坑，值得落字。

方法：三张路由表逐条取 `path`（`sharedRoutes.ts` + `webRoutes.ts` + `desktopRoutes.ts`，
实测 **59 条**，无 `children` 嵌套所以一行一路由），按 `nav.ts` 的可达性模型分三类
（`meta.nav ∈ {primary, bottom}` 走平铺主 rail；`meta.group` 走折叠分组；两者皆无 = 侧栏看不见），
再对"侧栏看不见"的 **17 条**逐条查发运代码里的**带引号字面量**消费者
（扫 `webui/src` 全部 1341 个 `.ts`/`.vue`，剥掉 `router/` 自身与测试文件）。

17 条的归属，**每一条都有具名理由**：

| 为什么没有 rail 条目 | 条数 | 具名 |
|---|---|---|
| 纯 redirect 别名（老 URL 兼容） | 5 | `/`（`redirect` 函数）、`/approvals`、`/health` → `redirect: '/overview'`（`sharedRoutes.ts:129`）、`/config`、`/setup` |
| 契约/入口上排除（显式规则，不是遗漏） | 6 | 无壳浮窗三个：`/pet-overlay` `/task-overlay` `/conversation-float`，**开窗入口在 Rust 壳**、按 URL 直达（`lib.rs:571` / `:761` `format!("http://localhost:{DEFAULT_PORT}/control/task-overlay")` / `:890`），webui 侧只有自身的 `router.replace`；`/settings` 与 `/settings/:section` 由 `nav.ts:148` 的 `skip` 集合显式交给页脚入口；`/chat/new` 是草稿态，A6 注释明写"不声明 `group`，否则与侧栏同名同位 CTA 重复" |
| hub 页承载 | 2 | `/overview`、`/channels`（`nav.ts:168-175` A4 注释：分别由 `/usage`、`/skills` 的 hub 承载；实测两者仍分别被 5 / 7 个文件按字面量链接引用，`CommandPalette.vue:285` 就 `navTo('/channels')`） |
| 有字面量入口，只是不进 rail | 3 | `/agents`（5 个文件，含 `AgentPersonaBadge.vue:35`）、`/graph`（2 个文件，`CapabilitiesHubView.vue:150`）、`/splash`（3 个文件；它同时也是**无壳窗口**，`lib.rs:4040` 把 `["pet-overlay", "task-overlay", "conversation-float", "", "splash"]` 并列处理） |
| **零消费者** | **1** | `/formation` |

唯一一条真孤儿是 `/formation`，而它**不是债**：路由行自己写着
「编队实验室（前端骨架 · 全 mock）…它是可直接访问的演示深链，数据未接后端」
（`sharedRoutes.ts:178-181`），且 `webui/src/features/formation/` 全部文件 mtime 落在
**今天 12:17–12:49**——并发会话正在建这一页。把在建工作计成债务，正是
「并发会话的热文件会红在我的门禁里」那条老坑。

两条**判据坑**（若将来真要开导航扫描轴，这两条不处理就是假红制造机）：

1. **参数路由匹配不到字面量**：`/settings/:section` 的消费者写的是 `'/settings/appearance'`
   （[`webui/src/App.vue:1017`](../../webui/src/App.vue)、`:1938`、`ChatModelIndicator.vue:15`），
   按整串查必然 0 命中。要把 `:param` 段当通配再做前缀匹配，否则每条动态路由都是假孤儿。
2. **跨栈消费者**：三个 overlay 路由的打开方在 **Rust 壳**里，且是拼 URL 字符串而不是 router 调用。
   只扫 `webui/src` 会把它们误报成孤儿——这是 B/C 轴已知局限（拼接名）的加强版：
   拼接发生在**另一个语言栈**。该轴若开，消费者面必须并上 `gui/src-tauri/**` 与 `core/src/**`
   里的 `/control/<path>` 字面量。

**结论**：webui 导航面是这几张表里治理最好的一个——可达性由 `meta` 单点声明，
未声明即不可见（`nav.ts:176` 的 `if (meta.group === undefined) continue` 是显式规则而不是遗漏，
A4 注释还记录了它顺手修掉的真 bug：「桌面悬浮窗 `/pet-overlay` 曾以「Marguerite Pet」出现在运营组里」）。
**不开导航扫描轴**；要防"以后新增路由忘了登记 meta"，便宜的口子是给 webui 单测加一条形状断言，
工单 **#106**。（字母 **G 后来被第五轮的「事件面」占用**，见 §3.11 —— 那是另一条判据、另一个面，
别把这条"导航面不开轴"的裁决读成"推送面也不用查"。）

### 3.11 事件推送面：1 个永远发不出去 + 3 个发了没人看（G 轴，第五轮）

**假设**：A–D 只数 RPC，而 RPC 是「界面主动问一次」；本项目同样靠**推送**把变化送到眼前
（`EventType` → [`core/src/gateway/events.rs`](../../core/src/gateway/events.rs) → WS 帧 → webui 订阅）。
这条链上从来没有对账（工单 #65 早在 2026-10-26 就写了「events 契约无对账」）。若不数它，
「做了但没显示」的台账就漏掉了**第三种把能力藏起来的方式**。

**判据**（两条互斥，一个事件最多进一轴）：

| 轴 | 判据 | 实测 |
|---|---|---|
| G1 | 变体在 `as_str` 线名表里，但 Rust 侧零构造点（剥测试文件、`#[cfg(test)]` 块、注释、match **模式位**） | **1** = `memory_ref` |
| G2 | 有构造点，但算出的帧名在 `webui/src` 非测试源里零**带引号**订阅 | **3** = `plan`、`desktop_action_done`、`review_done` |

26 个变体里 22 个是通的（`sessions_changed`/`artifact_updated`/`tool_call` 这类**改名帧**也都按
`events.rs` 的真实重命名表算，不按字面前缀），剩下的就是这 4 条。逐条：

1. **`memory_ref` 是幽灵，而 TUI 已经为它盖好了展厅**。全仓对它只有三处引用：
   [`core/src/events/envelope.rs:116`](../../core/src/events/envelope.rs)（线名表）、`:153`（反查表）、
   `:725`（往返测试表），**没有任何发布点**；而 [`core/src/tui/workbench/state.rs:961`](../../core/src/tui/workbench/state.rs)
   有真的读取臂、`region/rail.rs:259-265` 真的把 `state.memory_refs` 画成右栏「记忆」条目。
   于是这是一块**永久空面板**：渲染代码在、写入代码在、数据源不存在。同文件 `MemoryRecall`
   （`memory_recall`）反倒是通的——webui 真订阅了它（`useChatRpcSubscriptions.ts:109`）。
   两条几乎同名的变体一条活一条死，正是"人肉看不出、机械一查就出"的形状。
2. **`desktop_action_done` 是三方互相甩锅**（本台账目前最典型的"谁都说对方负责"）：
   网关在 [`core/src/gateway/desktop.rs:217`](../../core/src/gateway/desktop.rs) 真发，
   [`protocol.rs:690`](../../core/src/gateway/protocol.rs) 把它写进 `SUPPORTED_EVENTS` 对用户宣称，
   [`envelope.rs:87`](../../core/src/events/envelope.rs) 注释说「对齐 Web UI 顶层事件 `desktop.action_done`」，
   TUI 的空臂注释 [`state.rs:1056`](../../core/src/tui/workbench/state.rs) 写「TUI 忽略，**仅 Web UI 渲染审计回执**」——
   而 `grep -rn "desktop.action_done" webui/src` = **0**。桌面自动化每按一次键的审计回执，
   两面都不显示，并且**注释里那句"Web UI 会渲染"是假的**。这条与 #40「回执无像素证据」同族。
3. **`review_done` 的注释记录了一次真修复，却没记录另一半问题**。
   [`envelope.rs:98-103`](../../core/src/events/envelope.rs) 解释了为什么必须做成变体：
   「在 payload 里写个名字对外**根本发不出去**——客户端等的是 `session.event.review_done`，
   实际收到的永远是 `session.event.status`」。发出去这半边确实修好了（[`review/mod.rs:640,658`](../../core/src/review/mod.rs) 真发），
   但**没人订阅**这半边一直没修：`RpcEventMap`（[`webui/src/types/rpc.ts`](../../webui/src/types/rpc.ts)）里没有它，
   `handleRpcAny` 里没有臂，TUI `state.rs:1065` 是 `=> {}`。审查完成的闭环因此停在"发了，被丢弃"。
4. **`plan` 是判据自己抓出来的**——我手工初查时把它算成"有 6 个消费者"，因为**裸子串**匹配把
   `session.event.plan_revision` / `session.event.plan_run` 当成了 `session.event.plan` 的命中。
   按带引号字面量重查：webui 只订了 `plan_revision`(14) / `plan_run`(18) / `plan_delta`(1)，
   `'session.event.plan'` **0 次**。发布点是真的：[`plan/mod.rs:1576`](../../core/src/plan/mod.rs)
   每次 `start_run` 发 `PLAN_CONFIRMED`，经 [`events/product.rs:70-72`](../../core/src/events/product.rs)
   的 `PLAN_CONFIRMED => EventType::Plan` 映射。这条**可能不该"接通"而该"摘除"**——
   界面已经用 `plan_run`/`plan_revision` 表达同一事实，补订阅反而可能画两遍（同 #103 `channels.list`
   的"子集式重复声明 ⇒ 摘除"裁决）。

**建立这条轴时踩到的两个判据坑**（都朝"假绿"方向， hence 必须写进判据本身）：

1. **`=>` 的两侧含义相反**：`EventType::Gamma => {}` 里 `Gamma` 在**模式位**（读），
   而 `PLAN_CONFIRMED => EventType::Plan` 里 `Plan` 在**臂体**（写！这就是构造点）。
   我第一版按"前一个字符是 `=`/`!`/`<`/`>` 就算读侧"来剔比较式，`=>` 恰好以 `>` 结尾，
   于是把 `product.rs` 的映射表整体读成"没人发"，`plan` 被误报进 G1。**方向是假绿还是假红？**
   这里更坏：`>` 留在读侧元组里会让"只在映射表中出现的变体"永远查不出真幽灵，
   也可能反过来把真构造判成死码。判据现在写成：后随 `=>`/`|` ⇒ 读；前随 `==`/`!=`/`<=`/`>=`/`|` ⇒ 读；
   前随 `=>` ⇒ **写**。
2. **帧名是前缀封闭集**：`session.event.plan` ⊂ `session.event.plan_revision`。
   任何用**裸子串**数事件消费者的写法都会把长名字的订阅算给短名字，把 G2 洗小。
   这条和 §3.8 那句「消费者必须是带引号字面量」是同一纪律的不同表现，但事件面里它**改变结论**，
   不只是改变噪音。

**变异自证（四个用例，跑完即删的一次性脚本，与 F5 同法）**：

```
[PASS] live-repo :: G1=['memory_ref'] G2=['desktop_action_done','plan','review_done'] anchors=[]
[PASS] fixture   :: 臂体 `X => EventType::Beta` 算构造（beta∉G1、beta∈G2）；
                    模式位 `EventType::Gamma =>` 不算（gamma∈G1）；注释与 #[cfg(test)] 不算；
                    matches! 交替两侧与比较式不算；只写成更长前缀串 'session.event.deltainfo' 不算消费
[PASS] blind     :: 帧前缀字面量改成 evt. ⇒ anchors=['event_frame_prefix']（硬闸红）
[PASS] fixed     :: 补 gamma 构造点 ⇒ gamma 从 G1 迁进 G2；补 delta 订阅 ⇒ delta 退出 G2
G_SELFTEST=OK
```

四个锚点的分工：`event_as_str_table`（线名表若被重构掉，26 个变体的名单直接读空 = 整轴静默清零）、
`event_frame_prefix`（`format!("session.event.{other}")` 那句是"帧名怎么来"的唯一真相源，
丢了它 G2 全部退化成假孤儿）、`event_rename_table`（四条具名重命名少于 4 即红，理由同上）、
`rpc_any_handler`（**前提绊线**：G2 成立靠的是"`handleRpcAny` 结尾没有 else，所以不认识的名字被丢弃"。
我这次逐行确认过它，但这个前提一旦哪天加了兜底渲染器，G2 的语义就整个反过来——
锚点丢红会逼人来重读判据，而不是让判据悄悄变成噪音）。

## 4. 接通计划（按"每单位风险换多少可见能力"排序）

**W0 渠道面板恒空（优先级翻转，全台账可见能力/单位风险比最高的一条）** —
`channels.status` / `channels.pairings` 从 `RUST_FIRST_METHODS` 移入 `PY_FIRST_METHODS`，
按 §3.7 的三步走：先对齐应答形状 → 再翻优先级 → 起真网关做 A/B 与 webui e2e 计数钉死。
**前置未满足前不动**（`onboarding.status` 就是"直接翻"翻出 −49 条 e2e 的前例）。
本轮未施工的具体原因：`core/src/gateway/*` 全在并发会话的 dirty 列表里。工单 **#101**。

**W1 只读状态类（零写侧风险，纯显示，可立刻做）** — 12 条：
`memory.synapse.status` `memory.tiered.status` `codeintel.status` `model.tokenizer.status`
`terminal.backends.status` `guard.permission_matrix.status` `registry.status` `host.metrics`
`mode.status` `harness.status` `tasks.checkpoint.list` `plans.list`。
落点：`SettingsView`/`EngineHealthView` 的既有卡片位，不新增页面。做完 B 轴 78 → 66。

**W2 已有面板缺控件（写侧复用既有审批门）** — `goal.create/edit/blocked`（GoalPanel）、
`plans.create/checklist/analyze`（新面板或并入 GoalPanel）、`long_running.pause/resume` +
`tasks.checkpoint.replay/abandon`（任务队列面板）、`queue.start/pause/resume/cancel`
（把 C 轴的假绿补成真控件）、`session.budget.get/set`（与 #16 TokenMeter 合并做）。

**W3 双面合并（不是接通，是删）** — `desktop.*` ×9 与 `computer_use.action` 并存：要么把桌面控制台
真做出来（含快照/急停可视化，与 #40/#41 同题），要么把 9 条 `desktop.*` 从 `SUPPORTED_METHODS`
摘掉并同步 `RUST_FIRST/ASYNC_ONLY` 三张表（`methods.rs:3184` 的 R5 三同步守卫会管住）。
`models.local.{list,start,stop,finetune.status}` 同理。**先拍方向再动刀**，不要留"声明在、实现有、没人调"。

**W4 需要产品决策** — `devices.*`（要不要把设备总线端上街面；L2/L3 已在审批门内，风险可控）、
`market.*`（先确认是否与 `plugins.*` 重复）、`wish.parse`、`brain.*`（与 #89 桌宠助理一并做）、
`channels.list`（**本轮已裁决：摘除，不补注册**，理由与"声明+实现同批删"的坑见 §3.7 末段；工单 **#103**）。

**W6 渠道层两条尾巴** — E5 `terminal` / `websocket`：二选一（补 `*ChannelEntry` + 界面入口，或删除）；
`websocket` 与远程助理 N2 的手机端连接同题，建议并到 N2 一起做，避免两个会话各写一套 WS 通道。
E4 的三个幽灵提示键（signal / sms / whatsapp）**本轮已修完，且修法不是删表项**——见 §3.6：
名字→类型解析 + 逐类型措辞 + 成员资格改由适配器声明（`OUTBOUND_TEXT_RENDERING`，
`contract.py` 校验）推导，并入门禁跑的护栏。
顺带核掉一条本表原来写下的担心（"要先确认没有配置文件仍在写这些类型"）：**没有**。
[`migration/openclaw.py:2057`](../../pyengine/src/opensquilla/migration/openclaw.py) 对 whatsapp / signal
只输出一句"检测到设置但尚无原生迁移条目"的诚实提示，不产出 `type` 为它们的渠道条目，
所以删掉幽灵键不会把任何配置迁移路径写断。

**W5 D 轴三个模块** — 每个只能二选一：接进分派并给出界面/CLI 入口，或者删除并同步文档。
`workflow` 必须显式回答，因为提交信息已经对外宣称它"收尾"了。

**W7 F 轴（终端面）** — 工单 **#102**（文案那条另开 **#104**）。分五档，按"改一行就看得见"排序：
① **F3 补一个臂**（`browser`）+ 把 `print_subcommand_help` 的臂表纳入同源测试
（现有测试只钉住前三条腿，第四条腿一旦再次漏写不会有人红）；
② **F1/F2 共 7 处一行式状态写入**（4 个右栏 Tab + 3 个侧栏面板：键位或 `command.rs` 分支里
补 `rail_tab = …` / `active_sidebar = …`），其中 `Tasks` 还要先给 `state.tasks` 找生产者，
否则接通了也是个空面板；
③ **F4 七条空壳命令**逐条二选一（接执行器或从帮助表撤下），撤下必须在 PR 里写明"撤的是宣称，
不是功能"，否则又是一次"藏而不是接"。
④ **F5 命令面板（1 项）**：给 `palette_open` 找一条真的 `= true` 路径（键位或 slash 命令）
**并补渲染臂**——判据只查开关字段能否被置真，浮层还缺一整个 `render_palette`；两者都补齐才算接完，
只加写入会让 F5 清零而界面依旧什么都没有。**若决定不做命令面板**，那就删字段 + 删
`UiEffect::OpenCommandPalette`，F5 基线随之清空——**这条必须同批改**，否则只删实现会留下
"声明面还在"的悬空效果枚举。分面边界（免得有人以为"命令面板早已存在"）：webui 那侧
**确实接通了**（`CommandPalette.vue` 由 [`webui/src/App.vue:276`](../../webui/src/App.vue) 挂载、
`:1714` 打开），F5 报的只是 **TUI 这侧的死开关**。
⑤ **快捷键表这第五张面**（F1–F5 都不覆盖，见上一节的具名坏行 `Esc → ShowHelp`）：先决定
`builtin_shortcuts()` 到底要不要驱动运行时——要，就把它接进键位派发并**同时**扩出 **F6** 判据
（判据必须分面，别把 `/help` 那条真通路误报成债）；不要，就删表并在文档里撤掉"快捷键"宣称。
理由：`builtin_shortcuts()` 的 20 条现在只有它自己的 3 个测试读它，任何"键位已实现"的
判断只要扫到这张表就会得到假阳性。
顺带把那个**假契约**改掉：`slot.rs:175` 的 `assert_eq!(ids.len(), 36)` 换成"每个具名槽位都有
注册者"的逐名断言，否则它继续能在 36 个槽全不可达时长绿。

**W8 `workbench/` 的发运决策（§3.9，唯一一条"整块能力装不进去"；本台账 W 序列自 0 起编号，与任务 #24
那条 SSD 写入放大组里同名「W8」无关）** — 本轮**裁决走 ②**：CI 补一步
`python workbench/packaging/package_workbench.py` 产 zip 并作为 artifact 上传，把"手工且两个月没打"变成"每次发版都打"；
同时把 `README.md:407` 的 "this sub-project ships" 收窄成"代码随仓库发布，安装包需自行/CI 打包"。
**不选 ①（进桌面安装包 + webui 入口）**：那会重新造出 AGENTS.md §1 已经花代价解决掉的"两套 token 纪律 /
两套导航分类法"问题——`gui/src` React 当年就是因为与 webui 40 个视图 100% 能力重叠才归档的。
③（彻底降级为内部工具）不选，因为它有 71 个离线用例和独立版本线，且 `docs/UNIFIED_WORKBENCH_MERGE_PLAN.md`
已在讨论端口并轨，降级会否掉一条正在演进的线。工单 **#105**（改的是 `.github/workflows/`，属共享文件，
须与并发会话错开）。

**W9 webui 导航面（§3.10，裁决 = **不开导航扫描轴**）** — 第四轮把 F 轴的尺子对准主界面，实测
59 条路由里"侧栏看不见"的 17 条**逐条都有具名理由**，唯一零消费者的 `/formation` 是并发会话
今天 12:17–12:49 正在建的骨架页，且路由行自己写着"全 mock、演示深链"。所以这一族**没有债**，
开轴只会制造假红 + 一份需要理由的豁免表（`module_allowlist` 那条纪律的同源要求）。
要防的是**未来**"新路由忘了登记 `meta`"，便宜口子是形状断言而不是扫描器：给
`webui/src/router/nav.test.ts` 加一条"每条 `path` 要么有 `meta.nav`/`meta.group`，
要么出现在显式排除表里且写明理由"的**同源**断言（参数路由按前缀匹配，无壳浮窗按
`lib.rs` 的 label 表对账），随 `--webui` 跑。工单 **#106**（`webui/**` 归并发会话）。

**W10 事件面接通（§3.11，四条债务 / 三档动作）** — 按"补一个订阅能多大程度上把已存在的能力
交到用户眼前"排：

| 档 | 事件 | 动作 | 为什么这一档 |
|---|---|---|---|
| ① 删 | `memory_ref` | 连**变体 + 反查表 + 往返测试表 + TUI 读取臂 + `MemoryRefEntry`** 一起摘（或补发布点，二选一，不许留半件） | 零风险、零争议：现在什么都没有，删了用户不会失去任何东西，TUI 右栏少一个永不出现的空条目；`#103` 的"子集式重复声明 ⇒ 摘除"裁决可复用（记忆召回已由 `memory_recall` 表达） |
| ② 补显示 | `desktop_action_done` | webui 加订阅 + 一条审计回执行（与 #40 的像素证据同批做） | 桌面自动化是**已经在跑**的能力，只是没人把它做的事显示出来。风险最低（只读渲染，不动执行链），用户可见度最高 |
| ③ 补闭环 | `review_done` | webui 订阅后把审查结论挂到对应 task/review 面板 | 关的是"审查完成通知发不出"这半个问题（`envelope.rs:98-103` 记录了前半个）；需要知道事件属于哪个 task，比 ② 多一层归因 |
| ④ 待裁决 | `plan` | 先判"冗余 ⇒ 摘除发布点"还是"该显示成一条确认回执"，**不要顺手补订阅** | 界面已经用 `plan_run`/`plan_revision` 表达同一事实；补订阅可能画两遍。这类要先设计再动手，属 W3 双面裁决那种"需要拍板"的档位 |

**共同约束**：四条的落点都在并发会话的热文件上（`core/src/events/*`、`core/src/gateway/protocol.rs`、
`webui/src/composables/chat/*`、`webui/src/types/rpc.ts`），所以本轮**只落判据与台账**。
摘除类（①④）必须**声明与实现同批删**——只删 `SUPPORTED_EVENTS` 里那一行会让 A 轴 +1 当场红，
只删变体不删 TUI 臂会编译失败，这条与 #103 的教训同源。
工单 **#107**（①）、**#108**（②③④）。

## 5. 门禁接入状态（还没进 verify.sh，原因具体）

脚本已落盘并可独立复跑，但**未**接进 `scripts/verify.sh`：该文件当前被并发会话占用（146 个脏路径之一），
按并行三约束（文件所有权 / 最后统一门禁）我不去改它。接入 diff 预案（解锁后一次做完）：

1. `--core` 段追加一项 `wiring`，命令 `python scripts/audit-wiring.py`；
2. 项数 `27 → 28` 会牵动 README×2 + `AGENTS.md` §8 的分层表 + `docs/agents/02-build-and-test.md` 的计数，
   必须同批改（#77 已有同类待办，一起收）；
3. 棘轮基线随代码发布（`scripts/wiring-baseline.json`），减少债务后由改动者跑 `--update-baseline` 并附在本次 diff 里。

两条**已经在脚本内部**、不需要新增项数的闸门（写清楚，免得后人以为还要接）：

- **A 轴硬闸**：幽灵声明非 0 即红，基线为 0 时也判红（`[FAIL]` 而非 `[WARN]`）。
- **锚点硬闸**（第三轮 13 个 → 第五轮 **17** 个）：E 轴 3 个 `registry.py` 容器锚点 + F 轴 10 个函数/字段锚点
  （8 个字面：`render_rail` / `render_sidebar` / `slash_dispatch` / `slash_help_names` / `rail_tab` 字段 /
  `active_sidebar` 字段 / `SUBCOMMANDS` / `print_subcommand_help`；
  2 个计算：`overlay_open_field`——`pub *_open: bool` 声明面必须读得到东西，
  `overlay_true_writer`——必须至少有一个浮层真的被打开过，否则"打不开"与"判据看不见写入"无法区分）
  + G 轴 4 个契约锚点（`event_as_str_table`——26 个变体的线名表要读得到 ≥20 条；
  `event_frame_prefix`——`format!("session.event.{other}")` 这句是帧名的唯一真相源；
  `event_rename_table`——`events.rs` 里那 4 条具名重命名少于 4 即红；
  `rpc_any_handler`——**前提绊线**，G2 依赖"兜底链没有 else"，函数改名即红，逼重读前提）。
  任一动失即红并具名报缺哪个。
  它守的是"棘轮自己变成假绿"这条路——解析器读空与债务清零在输出上长得一模一样。
  自证不是口头承诺，三组 stub / 变异实跑过：

  ```
  REAL  anchors_missing = []                                    E4 = []
  STUB  anchors_missing = ['_HIDDEN', '_INTERNAL', '_MARKDOWN_RENDER_HINTS']
  ANCHOR_SELFTEST: PASS        SELFTEST_RC=0

  HEALTHY(全部接通桩) F1-F4 = [0, 0, 0, 0]   anchors_missing = []
  MUTANT(各断一处)    F1 = ['rail.Tools']  F3 = ['cli.browser']  F4 = ['slash.compact']
  BLIND(锚点全改名)   anchors_missing = 8 个具名
  REAL(本仓)          anchors_missing = []  total = 10  F1-F5 = [4, 3, 1, 7, 1]
  F_SELFTEST: PASS         FPROBE_RC=0

  F5（第三轮，真仓 + 三份临时副本变异）
  live              items=['overlay.palette_open'] fields=2 anchors=[]
  mutant-regression items=['overlay.help_open','overlay.palette_open'] anchors=['overlay_true_writer']
  mutant-blind      items=[] fields=0 anchors=['overlay_open_field']
  mutant-fixed      items=[] fields=2 anchors=[]
  F5_SELFTEST: OK          SELFTEST_RC=0

  G（第五轮，真仓 + 合成小树三份变异；夹具用 22 个假变体，专挑判据的四个易错位置）
  live-repo G1=['memory_ref'] G2=['desktop_action_done','plan','review_done'] anchors=[]
  fixture   臂体 `X => EventType::Beta` 算构造 ⇒ beta∉G1、beta∈G2
            模式位 `EventType::Gamma =>` 不算 ⇒ gamma∈G1；注释/#[cfg(test)]/matches! 两侧/比较式同理
            订阅写成更长前缀串 'session.event.deltainfo' ⇒ delta 仍∈G2（前缀陷阱）
  blind     帧前缀改 evt. ⇒ anchors=['event_frame_prefix']
  fixed     补 gamma 构造 ⇒ gamma 从 G1 迁进 G2（两轴互斥）；补 delta 订阅 ⇒ delta 退出 G2
  G_SELFTEST=OK            SELFTEST_RC=0
  ```

  F 轴为什么要"HEALTHY 必须全 0"这一路：只验"能报出 4 项"不够——那可能只是**恒报全部**的空洞判据。
  HEALTHY 桩先证明写入路径正则读得到真内容（漏掉一个 `rail_tab = RailTab::Models` 时它当场报出
  `rail.Models`，等于反过来验了一遍），MUTANT 桩再证明单项回归会被单独抓到。
- **新轴首次测量不误伤**：`main()` 里 `key not in base` 打 `[WARN]` 而不是拿空基线把整轴判成回归
  ——否则"闸门刚长出来"会被读成"债务变多"，下一个会话只会想把它删掉。种子基线由
  `--update-baseline` 落盘，本轮同时核过其余九项（A–E）**与旧基线逐项一致**（A 0 / B 78 / C 7 / D 3 /
  E1 0 / E2 0 / E3 0 / E4 0 / E5 2），扩轴没有顺带改动任何既有判据。
- **第三轮的 F5 基线是手插的，不是 `--update-baseline` 生成的**：后者会用当前实测重写**全部**键，
  而现在树里 299 个路径是脏的，重写等于把并发会话可能造成的一切涨跌一并认账——棘轮"只准减"的
  约束就在这一刀里被洗掉。所以只往 `scripts/wiring-baseline.json` 里加了 `"F5_tui_overlay_never_opened": ["overlay.palette_open"]`
  这一个键，其余十三个键保持原样；复跑输出逐项「与基线一致」＋ `AUDIT_NAME=wiring OK` 就是这次手插没有顺带改数的证据。

- §3.6 的机制本身还带一个**静态子集闸**（提示表键 ⊆ `discover_channel_names()`），
  它在 `--pyengine` 已经覆盖到的 `tests/unit/` 里跑，因此这条修复**不依赖**上面的接线动作就有回归保护。

## 6. 本篇未做 / 未验证

- 未跑 `bash scripts/verify.sh --clean --all`：本轮改动落在 `pyengine/`（渠道契约层 + 8 个适配器声明 +
  注册表 + 管线步骤 + 单测）与本台账 + 审计脚本，不碰 Rust/前端源；但**全树批次门禁仍未收口**（#26/#87 仍 in_progress，
  含上一片 `core/src/node`）。并发会话现在仍持有 `scripts/verify.sh`、`scripts/check-*.py`、
  `core/src/gateway/*`、`webui/**`（158 个脏路径，全树 311，均第三轮实测），批次门禁要等树冻结。
- 层二（声明推导）目前证据到 `tests/unit/engine`（12 passed，门禁会跑）与
  `tests/test_channels`（518 passed / 1 skipped，含 `run_channel_contract` 逐适配器校验）。
  **未**跑真渠道出站：没有真发一条 DingTalk/WeCom 消息去核对"两个分支确实口径不同"，
  `mixed` 判定来自读 `send()` / `send_streaming()` / `_build_send_payload` 的代码证据。
- §3.6 的修复只证明到**单元测试这一层**：提示会注入、键解析正确、幽灵键回不来。
  **没有**跑真渠道 e2e（真发一条 QQ/Telegram 消息看模型是否真的改用纯文本）——
  那需要活渠道凭据，属行为收益，不能拿"测试绿了"冒充"用户看到了"。
- `ChannelMeta` 整层运行时元数据仍是死的（零实例化，见 §3.6 末尾），本轮没激活：
  要走单一真相源，得先把布尔换成能表达"原样 / 改写变差 / 真渲染"的三态，再让 8 个适配器各自声明，
  最后让 `_MARKDOWN_RENDER_HINTS` 从声明**推导**而不是并存。这是一次独立收口（新工单 #100），
  不是本轮的顺手补刀——半途做会造出"新真相源 + 旧表"两套口径，正是 #79/#80 那族漂移的成因。
- A 轴的"实现证据"来自分派臂与路由表文本，未执行运行时探针（打一次 RPC 看返回）。若某条分派臂
  编译但恒返回错误，本表看不见——那属于 e2e 面，另议。
- 上一轮记在账尾的 3 个 `tests/test_engine/` 失败**本轮已查清并修完**（分派给子会话做，
  我逐条复核了 diff 与新鲜输出，不是采信汇报）：
  ① **两条计价口径不是实现错，是测试不隔离**——`resolve_model_price`
  （[`pricing.py:667-698`](../../pyengine/src/opensquilla/engine/pricing.py)）的权威序里
  **实时 OpenRouter 查询排在静态表之上**，而开关
  `OPENSQUILLA_OPENROUTER_LIVE_PRICING` 默认 `"1"`（[`pricing.py:203`](../../pyengine/src/opensquilla/engine/pricing.py)）；
  有网时它答 `live_openrouter`，测试断言的却是静态表口径。修法是**钉层**
  （`monkeypatch.setenv(..., "0")`），与同目录既有成本用例的写法一致，
  **没有改动任何期望数字**——改数字就是把"实时价赢了"这件事抹掉。
  顺带核实这一层本身设计没错：有缓存、有超时、不可达时 fail-open 回静态表、
  且只对 OpenRouter 生效，应答里点名"哪一层决定的"。
  ② **NUL 目标键是实现错（仅 Windows）**——`artifact_delivery_publish_target_key`
  用 `resolve(strict=False)`，Win32 不拒绝内嵌 NUL，而 `publish_artifact` 用 `strict=True` 会拒绝，
  两侧口径不同 ⇒ 补了显式 `"\x00" in raw_target` 短路（[`artifact_delivery.py:127-134`](../../pyengine/src/opensquilla/engine/artifact_delivery.py)），
  所有调用点本已处理 `None`。
  复核：`pytest tests/test_engine/test_agent_llm_budget.py test_agent_max_iterations.py`
  → **153 passed / 1 skipped，THREE_RC=0**（本次亲跑）。
- **同目录另有 29 条红是"裸跑 pytest"的产物，不是债务**：全部集中在
  `test_meta_resolution_awaiting_branch.py`，签名 `UnicodeDecodeError: 'gbk' codec can't decode
  byte 0x94`，源头是 yoyo 用 locale 编码打开 `.py` 迁移（`yoyo/migrations.py:175`）。
  `scripts/verify.sh:815-818` 已把 `PYTHONUTF8=1` 写成**必需项**并记录了同一根因
  （`docs/agents/02-build-and-test.md:34` 的 R24 实测是同一条）。
  所以：门禁覆盖不到 `tests/test_engine`，且**不该**为了让裸跑变绿而去改测试或改迁移编码——
  那会把已知的宿主 locale 问题伪装成代码问题。记在这里是为了下次不再当新发现重查一遍。
- **pyengine 三层门禁本次全绿**（本轮 §3.6 落地的渠道渲染真相源就靠这条取证：
  `contract.py` / `registry.py` / 8 个适配器 / 那份单测的 mtime 是 12:15–12:18，
  而这次门禁 12:45 起跑，所以 `[PASS]` 覆盖的是**改后**的代码，不是旧证据）：
  `bash scripts/verify.sh --pyengine` → **全绿 (3 项通过)**，exit 0。
  逐层计数（`[SKIP]` 一条都没有，检查级）：
  单测 835 passed / 7 skipped · 网关契约 2956 passed / 11 skipped ·
  契约族 `test_ci` 35/1、`test_migrations` 59/0、`test_sandbox` 1746/349、
  `test_onboarding` 956/8、`test_tools` 1205/23、`test_recovery` 445/9。
  用例会话级 skip 的具名原因都是 POSIX-only（symlink / st_mode DACL / 目录权限）与一条
  上游文档断言，`verify.sh` 逐条打印而不是静默变绿。
  **仍缺的**：`--core` / `--webui` / `--gui` 三层和 `--clean --all` 统一门禁没跑——
  `scripts/verify.sh`、`core/src/gateway/*`、`webui/**` 仍被并发会话占着（12:45 实测 272 个脏路径，第三轮复测 311）。
- **W0（§3.7）只有静态证据**：没起真网关比较翻转前后的 `channels.status` 应答，也没跑 webui e2e
  计数。"渠道面板恒空"这个结论由分派顺序 + 桩体 + 前端读取面三段代码证据支撑，
  但**未**当场复现过；`channels.list` 的"摘除"裁决同样没跑过 `check-rpc-contract.mjs` 的影响面。
- **F 轴只落判据，一处都没修**：`core/src/tui/workbench/*`、`core/src/cli/*`、
  `docs/cli-reference.md` 全在并发会话的 dirty 列表里。基线是**今天测出的种子**（4/3/1/7），
  不是已验证的正确值——如果下一轮改动了写入路径写法（例如改用 `set_rail_tab()` 方法而非字段赋值），
  正则会读空、F1 会涨到 8 并触发棘轮红，那时应改判据而不是改代码。
- **F5 的三条边界（新增轴，最容易被人当成"已经查干净了"）**：
  ① 判据只查**开关字段能否被置真**，不查渲染器——`palette_open` 这条债实际比计出的 1 项更大
  （整个 TUI 里没有 `render_palette`，`grep -rn "render_palette\|command_palette" core/src tui/src` 零命中），
  所以**清基线必须成对做**（写入 + 渲染臂），否则 F5 归零而界面仍然什么都没有；
  ② 变异自证跑在**一次性脚本**上（`.f5_selftest.py`，跑完即删，因为它不在 `verify.sh` 里、留着就是没人跑的死文件），
  能复跑的只有 `python scripts/audit-wiring.py`；要重演那四个用例得照本节代码块现写一份；
  ③ 只扫 `core/src/tui/workbench/`（`TUI_DIR`），legacy 面（`core/src/tui/app.rs`，
  需 `MARGUERITE_LEGACY_UI` 才走）里的浮层开关不在这一轴视野内——那是 W3 双面裁决的对象，不是这里的漏检。
- **§3.10（webui 导航面）是文件扫描证据，不是真机走过**：结论"没有债"由三件事支撑——
  `nav.ts` 的可达性模型逐行读、`navRoutes` 全集与 `meta` 声明逐条对账、17 条不可见路由的消费者的具名字面量命中。
  **没有做的**：起网关开浏览器逐条点侧栏与折叠分组，看每张脸在真机上是否渲染、i18n 标题是否为空串。
  所以这一节能担保的是"路由表里没有静默丢失的目的地"，不能担保"每条目的地在真机上都点得开"——
  后者要等 `webui/**` 冻结后跑一次 e2e 遍历（工单 #106 的形状断言只管未来漂移，不补这次的运行时空缺）。
- **G 轴（§3.11）的四条边界**，和 F5 那三条同性质——新长出来的轴最容易被读成"推送面已经查干净了"：
  ① **侧车事件不在 G 轴视野内**。`pyengine` 的事件经 `event_bridge` 统一以 `EventType::Status` 进总线，
  真名保存在 `payload.py_event`，帧名由 [`core/src/gateway/events.rs`](../../core/src/gateway/events.rs) 的
  `pyengine_event_name` 现算，**不走 `as_str` 线名表**。所以 G1/G2 只量 Rust 侧的 26 个变体；
  侧车那侧的推送债由 `PYENGINE_TOP_LEVEL_EVENTS` 白名单（4 条）+ 跨语言守卫
  `pyengine_event_subscriptions_match_across_languages` 看着，白名单漏一项就会把该事件拍平成
  `session.event.status`（文件头注释记的 `task.queued` / `task.running` / `session.epoch_changed`
  就是这么漏掉又补回的）——那是**另一条判据**，不是 G 轴的漏检，别顺手把两侧并成一个数。
  ② 只量**静态文本**，没有运行时取证：没起网关、没拨 WS、没观察任何一帧真的上过线。
  所以 `desktop_action_done` 这一条担保的是"webui 源码里没有 `'desktop.action_done'` 这个字面量"，
  不担保"网关此刻确实在发"——后者要 `SUPPORTED_EVENTS` 声明 + 构造点 + 一次真机 socket 遍历三段齐全。
  ③ 订阅面只认**引号字面量**（`literal_present`），动态拼出来的帧名（`` `session.event.${x}` ``）读不到。
  这条与 B 轴同源的老限制，方向是**假红不是假绿**（真订阅被判成没订阅），清基线时按 B 轴的规矩处理。
  ④ 帧名靠"4 条具名重命名 + `session.event.` 前缀"现算，`event_rename_table` 锚点少于 4 即红；
  但**新增第 5 条重命名不会自动被验**——那要求改动者同步更新锚点阈值。这一条留给读代码的人，不指望闸门提醒。

- **监工第 3 轮（2026-11-03）：e2e 覆盖面的两个实测数**，都归在 F 轴之外但同性质（"有实现、没闸门"）：
  ① `webui/e2e/` 实有 **60** 个 spec，`scripts/verify.sh:596-613` 的 `WEBUI_E2E_GREEN` 只列 **17**，
  所以**43 个 spec 任何闸门都不会重跑**（`check_webui_e2e` 只跑 GREEN 那 17 个；`.github/workflows/ci.yml`
  压根**没有 e2e job**——六个 job 是 docs / rust / webui(typecheck+unit+bundle) / gui / pyengine / workbench）。
  落在里面最疼的是 `e2e/shell-viewport.spec.ts`（463 行，「1024×550 逐像素审计」那份）：
  它**可伪**（横向滚动必须 false、边缘在 `[w±0.5]`、五组两两 `overlaps toBe(false)`，其中「右槽浮条压住
  LineDock 尾部」是带真实缺陷签名的回归项）、而且**今天真跑过**
  （`webui/test-results/.last-run.json` = `{"status":"passed","failedTests":[]}` + 三张 `shell-*.png`，mtime 11-03 10:36），
  但 `check:shell`（`webui/package.json:14`）在 `scripts/`、`.github/` 里**零引用** ⇒ 一次性证据，不是回归保护。
  排除它也不成立：spec 自己写的运行前提是「与其它 e2e 相同：一个回环网关」，而 GREEN 里已经躺着
  approval-card / settings-modal / silent-failures 这些同样要网关、甚至用 `routeWebSocket` 的文件。
  对照**做对了的那一个**：`e2e/silent-failures.spec.ts` 11-02 就同时入了 GREEN（`verify.sh:611` + 抬高基线的
  具名理由）并被 CI 的 `check-silent-failures.mjs`（`ci.yml:244`）覆盖。**同批产物，一个有闸、一个没闸**，
  差别就是有没有走「挪进 GREEN + 抬 `WEBUI_E2E_BASELINE`」这一步。工单 #113。
  ② `scripts/verify.sh:628` 的 `WEBUI_E2E_BACKLOG=18` 是**手打常量**，全文件只在 :763 被打印进 PASS 行
  文案（"18 个 spec 文件仍在待修复清单"），**没有任何断言**把它和 GREEN/目录实数对账 ⇒ 真实缺口 43，
  而闸门自己报出来的覆盖率数字低报 25。:591 的注释意图是诚实的（"不假装它们通过，skip ≠ pass"），
  实现却退化成一个永不会失配的字面量——比 #64 那类文档计数更糟，因为它出现在**闸门输出**里。工单 #114。

- **监工第 4 轮（2026-11-03）：「右栏 tasks 轴接真实编排」判定为真，但留下一处契约缺口**：
  三条来源全部追到实现与写入点（`plans.list` → `methods.rs:3109` → `plan/mod.rs:2755-2778` 会话过滤读真 store；
  `team.members` → `methods.rs:2260` → `member_registry::snapshot`:373；三股推送 `plan_run` / `progress` / `approval`），
  五个 backing ref 都有真实写入（`useChatSidebarPanels.ts:182/207/230/251/266`），
  空态是 `buildTaskAxis` 无来源时返回空数组、`tokensUsed` 保留 null 不补 0（`taskAxis.ts:203-209`、`:14-15`）——
  **不是投影，也不是假数据**。`member_registry` 还带 7 条回归测试，把「lead 的 `toolCalls` 恒为 0」
  与「成员帧因缺 `memberId` 被全丢 ⇒ 看板只剩一张主智能体卡」这两个真根因钉住（含超容量 `dropped==1`
  如实计数而非静默隐藏）。
  **缺口在帧名**：这三条帧由 `gateway/events.rs:84` 的**兜底臂** `other => format!("session.event.{other}")` 生成，
  而兜底臂对它们**零断言**——`test_envelope_to_frame_mapping`(:107) 只验改名臂与 status/done，
  `loopback_tests.rs:242` 只钉 `session.event.approval`，`cross_engine` 订阅守卫数组(:220-244) 那 10 条**全是侧车侧**的名字。
  于是给 `progress` 加一臂改名（`tool_call` 就是现成先例）时，`test_event_type_serde_snake_case`
  （`envelope.rs:705` 钉 `Progress→"progress"`）照绿，而前端 4 处订阅
  （`useChatSidebarPanels.ts:318`、`islandRuntime.ts:32`、`DesktopPet.vue:1381`、`useTeamBoard`）**同时静默失效**
  ——任务轴、团队看板、桌宠脉冲、岛屿一起变空，正是 §3.4 抓过的「面板恒空」族。
  现有 webui 测试**挡不住**：`useChatPlans.test.ts:695` 是拿名字直接调 handler，绕过了网关。工单 #115。
  ⚠️ 别把这条 done 读成"两个面都通了"：**`rail.Tasks` 至今仍是零写入点**——
  `state.tasks`（`core/src/tui/workbench/state.rs:445`）只有 `Vec::new()`(:502)，`TaskItem` 除定义外零构造点，
  渲染器 `region/rail.rs:280` 恒走「（无任务）」分支；本轮复跑 F1 仍是 `rail.Context / rail.Memory / rail.Tasks / rail.Tools`
  四项**一个没动**。所以措辞必须是「webui 右栏 tasks 已接通，TUI rail.Tasks 未动」。

---

## 7. 2026-11-02 收口：B/C/G 清零、删除项留痕、门禁锁基线

本轮按 P1-15 / P1-16 / P0-02 把「做了但没用」一次收干净。**新鲜证据**（`python scripts/audit-wiring.py`，本轮亲跑）：

```
WIRING_SELFTEST: PASS
WIRING AUDIT  declared=490 rust_impl=630 py_impl=257 modules=76
[PASS] A_ghost_declared: 0
[PASS] B_implemented_no_shipped_consumer: 0
[PASS] C_implemented_test_only_consumer: 0
[PASS] G1_event_never_published: 0
[PASS] G2_event_published_unconsumed: 0
AUDIT_NAME=wiring OK
```

D / E / F 三轴**不在本轮处置范围**（它们是 TUI / 渠道适配器 / 孤儿模块，属另一批工单），保持实测基线不动；
把它们清零需要改 TUI 渲染与侧车注册，不是「接线」一件事。

### 7.1 删掉的 9 条 RPC 声明（为什么删）

删除动作成对：`SUPPORTED_METHODS` 声明 + `methods.rs` 调度臂 + 实现函数 + 仅服务它的测试一起删，
避免留下「声明没了但实现还在」的反向漂移。

| 声明 | 删掉的实现 | 为什么删（语义被谁取代） |
|---|---|---|
| `tools.web_search` / `tools.web_research` / `tools.web_fetch` | `core/src/gateway/tools.rs` 整模块 | 网关层另起一套联网检索 RPC，与 `tools.catalog` / `tools.run` 的既有工具执行路径重复；webui 零字面消费者，模块只服务这 3 个方法。检索能力仍由 `tools::builtin::run_web_search` 经工具目录提供。 |
| `models.local.list` | `local_models::local_list` | `models.local.catalog` 已是本地模型清单唯一权威（含 managed/deployed 全量信息）；`local_list` 只回 `managed` 子集。单测改直读 `LocalModelStore::load().managed_json()`。 |
| `models.local.finetune.status` | `local_models::local_finetune_status` | `models.local.finetune.list` 已返回全部 job（每个含 status）；单任务查询无 UI 消费者。单测改直读 `LocalFinetuneStore::load().jobs`。 |
| `channels.list` | `methods.rs` 内联 `json!` 臂 | `channels.status` 是渠道面板唯一数据源（8 个适配器的注册状态）；`channels.list` 只回 id 列表，且分派顺序曾被降级桩抢答（§3.7）。 |
| `wish.parse` | `wish_parse_payload` + 单测 | 一句话许愿解析已在 `chat.send` 的 wish 流水线内完成；独立 RPC 无 UI 消费者。 |
| `mcp.list` | `mcp::mcp_list()` | `mcp.servers.list` 返回完整服务器配置（McpView 实际用后者）；`mcp_list()` 只是它的重复薄封装。 |
| `mode.status` | `mode.status` 调度臂 | 与 `mode.get` 返回同一个 `mode_get()` 载荷；`mode.get` 已被 UI 消费。只删重复声明，`mode_get()` 保留给 `mode.get`。 |

对应的双实现守卫基线同步收窄：`webui/scripts/check-rpc-contract.mjs` 的 `DUAL_IMPL_BASELINE`
删掉 `channels.list` / `models.local.list` / `models.local.finetune.status`（双实现从 44 降到 12 在册）。
RPC 声明总数 494 → 490（另有并发会话新增 `providers.custom.*`，净差不是 9）。

### 7.2 事件的「发了没人听」与「永不发布」

| 事件 | 处置 | 说明 |
|---|---|---|
| `EventType::Plan`（线名 `plan`） | **删变体** | 计划可见进度由 `PlanRevision` / `PlanRun` 表达；`PLAN_CONFIRMED` 改发 `Status`（`kind=plan.confirmed`），TUI 对应处理臂同步删除。 |
| `EventType::MemoryRef`（线名 `memory_ref`） | **删变体**（G1 永不发布） | 无任何构造点。TUI 右栏 Memory 改由 `MemoryRecall` 的 `ids` / `topScore` 填充，`MemoryRefEntry` 注释改为召回条目。 |
| `desktop.action_done` | **补订阅**（G2） | 网关真的发，webui 零订阅。`App.vue` 新增 `rpcStore.on('desktop.action_done', …)`，收到后 toast。 |
| `session.event.review_done` | **补订阅**（G2） | 同上，`App.vue` 订阅并 toast（`count>0` 用 warn 色）。 |

### 7.3 P0-02：闲置时间的定义与落点

- `lastActiveAt` = 该会话**最后一条 `session_messages.timestamp`**（`persistence/session.rs::last_message_times()`
  一条 SQL 批量取 `MAX(timestamp)`）；无消息回退 `sessions.updated_at`；仅台账（无 DB 行）回退 `cs.updated_ms`。
- `idleSeconds = max(0, (now - lastActiveAt) / 1000)`；`runStatus = running` 时恒 `0`（运行中不算闲置）。
- `sessions.list` 每行新增 `lastActiveAt` / `idleSeconds`；`updatedAt` 保留但**不再用于显示闲置**。
- 前端 `SidebarConversations.vue::idleAnchorMs()` 优先用 `idleSeconds` 反推锚点，旧网关缺字段时回退
  `updatedAt`（诚实降级）。单测 `gateway::sessions::history_pagination_tests::idle_seconds_counts_from_last_message_not_updated_at`
  与 `SidebarConversations.rowTime.test.ts` 的两个新用例锁住口径。

### 7.4 门禁（防回退）

- `scripts/verify.sh` 新增第 29 项 `check_wiring()`，挂在 `--core` 与 `--all`。
- ⚠️ 上一句「**A/B/C/G1/G2 全空**」是 2026-11-02 的旧快照。2026-11-03 12:23 复跑时 B 轴一度是 **0 → 9**，
  11-10 收口到 **0**。现值（`python scripts/audit-wiring.py`，`AUDIT_RC=0`、`WIRING_SELFTEST: PASS`、
  `declared=517 rust_impl=712 py_impl=257`、`anchors 17 [PASS]`）：
  `[PASS] B_implemented_no_shipped_consumer: 0（与基线一致）`，其余轴 A 0 / C 0 / D 3 / E1-E4 0,0,0,0 / E5 2 /
  F1 4 / F2 0 / F3 1 / F4 0 / F5 0 / G1 0 / G2 0。新增任何「有实现、UI 无引用」的声明都会作为棘轮新增项
  直接 FAIL——**这条 FAIL 是真红，不是闸门坏了**；禁止用再跑一次 `--update-baseline` 把它抹平。

#### 7.4.1 2026-11-10：B 轴 8 项逐条归宿（不许整体走基线）

> 口径：`B_implemented_no_shipped_consumer` 的定义就是「写好了但用户看不见」。8 项全部按
> 「接上 / 删 / 门控」三选一给归宿，**没有一项留在基线里**。基线仍为 `[]`（只准减不准增）。

| # | RPC | 归宿 | 用户在哪一屏、点什么能看到 |
|---|---|---|---|
| 1 | `session.acceptance.stats` | **接上** | 引擎健康页（`EngineHealthView`）诊断卡：进入即自动拉取，显示各状态计数；返回体含 `countsAsCompletion:false`，即"统计不是完成判定"这件事在界面上可见。 |
| 2 | `guard.approval.policy` | **接上** | 同卡：`{}` 合法，返回三层审批规则快照，用户能看到"当前哪些风险级要二次确认"。 |
| 3 | `sandbox.provider.capabilities` | **接上** | 同卡：暴露 `isolated:false`——即"沙箱提供方当前不具备隔离能力"这一事实，而不是让用户以为有。 |
| 4 | `code.reuse.decisions` | **接上** | 工作区编辑器（`WorkspaceEditorView`）复用面板的「决策台账」按钮：点一下列出最近 20 条复用闸门决策（decision / skill / reason）；带 `workspace` 参数，因此**不能**放无参诊断卡。 |
| 5 | `context.handoff` | **接上** | 运行态面板（`RuntimePanel`）上下文区的「生成交接包」按钮：用当前会话键调 `context.handoff`，成功回填写入路径；未选会话时按钮禁用并给提示。 |
| 6 | `sandbox.snapshot.create` | **接上** | 工作区编辑器新增「快照」区：点「导出快照」后在成功回执里回填 archive 路径。 |
| 7 | `sandbox.snapshot.restore` | **接上（带前置确认）** | 同区：路径需显式填写，**首次点击只进入待确认态**（按钮文案切换），第二次点击才真正调 RPC——破坏性动作不允许单击即执行。 |
| 8 | `session.acceptance.get` | **删（登墓碑）** | 与 `task.receipt` 内嵌的 `acceptance` 字段重复（回执把验收状态一并返回），前端零消费者；保留只会让"验收状态"出现两条读路径。 |

`session.acceptance.get` 墓碑（三处一并摘除，不是留空臂）：

> **已执行（2026-11-10）**：`protocol.rs` 声明、`methods.rs` 三处（代理清单 / 同步 / 异步分派）、
> `sessions.rs::acceptance_get` 均已摘除；`loopback_tests.rs` 已改为直读存储层。`set/clear/stats` 保留。

- `core/src/gateway/protocol.rs` 的 `SUPPORTED_METHODS` 删该条（`set`/`clear`/`stats` 保留）；
- `core/src/gateway/methods.rs` 三处同名分派（代理清单 / 同步分派 / 异步分派）同批删除；
- `core/src/gateway/sessions.rs` 删 `acceptance_get` 实现；`gateway/loopback_tests.rs` 的原断言改为
  直读 `crate::session::acceptance::get(...)` 存储层，仍覆盖「跨调用持久化」这一行为。
- 设计文档 [`docs/design/2026-11-09-experience-to-product.md`](../design/2026-11-09-experience-to-product.md) 的 Q2 行与 §424-428
  同步改为 `session.acceptance.{set,clear,stats}` 并记明移除原因。

证据口径：本轮两次 `python scripts/audit-wiring.py` 实跑——改造前 `[FAIL] B: 0 -> 8 新增 8 项` 并逐条列出
（`code.reuse.decisions` / `context.handoff` / `guard.approval.policy` / `sandbox.provider.capabilities` /
`sandbox.snapshot.create` / `sandbox.snapshot.restore` / `session.acceptance.get` / `session.acceptance.stats`）；
改造 + 基线收紧后 `[PASS] B: 0（与基线一致）`、`AUDIT_EXIT=0`、`WIRING_SELFTEST: PASS`。
命令可复跑，任何人本机按本节末行命令都能得到同一张表。

#### 7.4.2 债务真实下降后同步的范围（只收紧，不上调）

同一轮实测发现 F2 / F4 / F5 三条已归零（`3 -> 0`、`7 -> 0`、`1 -> 0`），基线原值已无对应债务：
F2（侧栏 `active_sidebar` 三个写入点现已出现在 `core/src/tui/workbench/slot.rs` 的可达路径）、
F4（7 条 slash 空壳不再是空壳）、F5（`palette_open` 有了真实 `= true` 写入点）。
三条基线数组全部清空为 `[]`——**收紧后重跑仍全绿**（同一次 `python scripts/audit-wiring.py`：三条均
`PASS（与基线一致）`、`AUDIT_EXIT=0`），下次任何一条回潮都会立刻 FAIL。
- ✅ 「三份真相源未纳入 git」的旧缺陷**已不成立**（2026-11-10 实测）：
  `git ls-files --error-unmatch` 对 `scripts/audit-wiring.py`、`scripts/wiring-baseline.json`、本台账
  三者全部命中，`git check-ignore` 零命中（不是被忽略）。即第 29 项在 clone 与 CI 上都存在，
  不再有「只在作者本机有效」的沉默降级。
- `audit-wiring.py --selftest` 走生产判据 `classify_methods()` 做自检：合成一条孤儿声明必须进 B 轴、
  仅测试引用必须进 C 轴、已接通不得进 B 轴；正式运行前先跑自检，自检红即整体红。
