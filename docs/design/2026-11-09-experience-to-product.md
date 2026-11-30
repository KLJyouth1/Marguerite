# 经验反推产品改进项（2026-11-09）

> 目的：把本月（11-01 → 11-09）蒸馏出的 **14 条经验**与 **3 处优先改动**，逐条反推成工作台的**产品改进项**（功能 / 能力 / 界面 / 对话页）。
> 方法：**先去重再新增** —— 先读既有 7 份设计 + 2 份更早的设计，能接住的就只标"已被覆盖"，只对缺口写新内容；不为同一件事写第二版。
> 前提：出包冻结期，本文**不改代码、不改任何既有设计文档**。每条"缺"都标注动的是：纯前端 / 前端数据模型 / 需新事件字段 / 需解冻后 RPC。
> 口径：**机制级** = 会改变行为或状态判定的；**文案级** = 只改说法。机制级优先。

关联（本文引用它们时不再复述结论）：

- [对话页与四周审计](./2026-11-09-conversation-page-audit.md)（能力×落点、状态盲区、控件分层）
- [任务工作台信息架构](./2026-11-09-task-workbench-ia.md)（三层模型、任务卡、五类画布）
- [workbench 能力面与资产盘点](./2026-11-09-workbench-capability-surface.md)（命令面、失败码、资产复用）
- [任务识别与能力召回](./2026-11-09-capability-recall-and-selection.md)、[集群角色化与写域互斥](./2026-11-09-cluster-role-and-write-domain.md)
- [生成式视频验收回路](./2026-11-09-generative-video-acceptance-loop.md)、[本地推理放置](./2026-11-09-local-inference-placement.md)
- 更早的两份：悬停提示层与工作证据条（历史标识 `b6ab2b6b:docs/design/2026-11-01-hover-affordance-and-evidence.md`）、[治理层门禁接线](./2026-11-07-governance-gate-wiring.md)

---

## 0. 结论摘要

1. **最大的去重结论：证据机制已经存在。** [`task_receipt.rs`](../../core/src/gateway/task_receipt.rs) 已实现 `task.receipt`，
   [`DeliveryReceiptCard.vue`](../../webui/src/components/chat/DeliveryReceiptCard.vue) 已挂在每条助手消息上，且后端注释明写
   「不允许用模型自述冒充验证」「`delivered` 需产物台账 + 非空合法文件 + SHA256 + `exitCode=0` 全部对齐」。
   所以 E1/E2/E6/E10 的缺口**不是"没有证据"，而是"判据停在退出码"**：档位（`--fast` / `--clean --all`）、
   `[SKIP]` 条数、扫描面为 0、判据集合、基线版本，这五项回执一个都没有。
2. **对话页审计漏了一张卡。** [对话页审计](./2026-11-09-conversation-page-audit.md) §3 逐项核对"这轮怎么跑的"，
   但没有列 `DeliveryReceiptCard`/`task.receipt` —— 而它恰好承载"改了什么 / 验证了什么 / 花了多少"。
   这不是冲突，是**审计的覆盖缺口**；本文在 §3 补位，不重复审计已下的结论。
3. 12 项机制级改进里，**8 项是纯前端**（冻结期可做），3 项需前端数据模型加字段，**1 项必须等解冻**由 `core` 出结构化字段。
   若把门禁输出解析长期留在前端，就是第二套真相 —— 这条写进了 §7 的诚实边界。
4. 机制级 12 项、文案级 5 项；机制级优先，其中 P0 八项全部是"把已有数据换个位置/加一个判定"，不新增 RPC。
5. 唯一与既有文档**正面冲突**的地方在高度预算：本文要在结论行加"证据行"，而审计 §11 `Q3` 已经在问
   "缓存三条指标进小结卡是否撑爆消息高度"。两者叠加必须先拍板，见 §6 `Q1`。
6. 经验里关于"我怎么误判"的部分，全部翻译成了**状态词表与来源标识**，没有一条写成"以后要严谨"：
   误判归属 → 非本会话改动标识（M4）；假绿 → 档位徽章（M1）；采信转述 → 转述来源（M3）；
   判据选错 → 判据集合（M2）；把"进程在"当"可用" → `started_unverified`（M7）。
7. 需要用户拍板的 6 处集中在 §6，其中 `Q2`（是否允许人工把"未验证"接受为完成）会直接决定 M1/M2 是否成立 —— **不自决**。

---

## 1. 方法与去重

### 1.1 "已覆盖"的判定

一条经验算被既有设计接住，要同时满足三条；缺一条就是**半覆盖**，只补缺的那条：

1. **有机制**：不只是"应该显示"，而是有明确的状态字段或判定规则改变了行为；
2. **有承载物**：指得出具体组件或文件，不是"页面上某处"；
3. **有可测断言**：能写成"DOM 计数 / 字段值 / 可见文本"的判据。

只满足"有人在文档里提过一句"的，一律按**未覆盖**处理。

### 1.2 14 条经验的覆盖对照

| # | 经验一句话 | 现有接住的位置 | 判定 | 本文条目 |
|---|---|---|---|---|
| E1 | 绿测试 ≠ 诚实交付，缺反向用例 | `task_receipt` 的 `verification.status`（需真实命令 + 退出码）；证据条（历史标识 `b6ab2b6b:docs/design/2026-11-01-hover-affordance-and-evidence.md`） P2「只报可计数事实」 | 半覆盖：**"通过"没有"覆盖了哪些失败路径"这一维** | M2 |
| E2 | 门禁自己会说谎（SKIP 算过、扫描面 0、intent-to-add 假绿） | 仓库侧已由[治理层门禁接线](../design/2026-11-07-governance-gate-wiring.md)（manifest + self_test + 覆盖审计）接住 | 半覆盖：**产品侧回执只读 `exitCode`，看不见 SKIP 与扫描面** | M1 |
| E3 | 归属误判（把本线错误判成他人/反之） | 回执的 `file_change` 按**会话键**过滤（本身就是归属事实）；[IA](./2026-11-09-task-workbench-ia.md) §6.3 的"声明→事实→展开"降级 | 半覆盖：**本会话外的改动完全不显示**，用户无从知道工作区被别人动过 | M4 |
| E4 | 按任务切而非按写域切，红点接力 | [集群](./2026-11-09-cluster-role-and-write-domain.md) §2 并发上限、§3 写域、§4 独立评审 | 已覆盖（设计层）：缺的只是**"在等写域"这个状态在界面上没有词** | M8 |
| E5 | 判据选错（拿全仓总数当红绿） | 回执 `checks[]` 是**命令级**成败，已比"全仓总数"细 | 半覆盖：**没有"判据集合"概念**，也没有"集合外的失败不计入" | M2 |
| E6 | `--fast` 被升级成全绿 | 无。`VERIFY_HINTS` 只匹配命令关键词（`cargo test` 等），**不区分档位** | 未覆盖 | M1 |
| E7 | 静默失败按发现顺序修 | 回执 `scope.degraded`（仅时间窗退化）；媒体画布 `EditPlan.degradations[]` | 半覆盖：**工具级 fallback 不进回执** | M5 |
| E8 | 声明未接线（空白面板、假开关） | 仓库侧 `check_wiring_claims`；前端 `ErrorBoundary.vue` | 半覆盖：**"渲染为空但不报错"没有任何检测** | M9 |
| E9 | 局部覆盖说成全部 | `CoverageBar.vue` 只是百分比原语（`value/max`） | 未覆盖：**没有"逐项状态"的枚举表** | M10 |
| E10 | 采信报告不抽查证据 | `task_receipt` 明写"不采信自述"、`tool_ok` 仅作兼容展示 | 半覆盖：**工具层已防住，agent/子代理的转述没有标识** | M3 |
| E11 | 进程在 ≠ 可用 | [IA](./2026-11-09-task-workbench-ia.md) §6.4 失败表、[本地推理](./2026-11-09-local-inference-placement.md) §3 状态条 | 半覆盖：设计与失败态有了，**缺 `started_unverified` 这个状态词** | M7 |
| E12 | 门禁红就刷基线 | 无 | 未覆盖：**没有判据版本，也没有"判据被放宽"的记录位** | M11 |
| E13 | 墙钟杀长任务 | `TurnOutcomeStatus.vue` 已有 `timeout` 呈现；`ChatStallNotice.vue` | 半覆盖：**`timeout` 与 `still working` 共用一个词** | M6 |
| E14 | 文档数字会过期 | 回执有 `generatedAt`；审计 §6 已要求"新会话能力入口数 = 本机实际可用能力数" | 半覆盖：**空态与设置页的计数仍可能写死，且无"截至时间"** | M12 |

### 1.3 缺口索引

| 缺口 | 内容 | 条目 |
|---|---|---|
| G1 | 回执只认退出码，无档位 / SKIP / 扫描面 | M1 |
| G2 | 无判据集合，无"反向用例覆盖" | M2 |
| G3 | agent 转述与工具回执在界面上无区别 | M3 |
| G4 | 非本会话的工作区改动不可见 | M4 |
| G5 | 降级项不进回执 | M5 |
| G6 | `timeout` 吞掉了"还在跑" | M6 |
| G7 | "已启动"被当成"可用" | M7 |
| G8 | 写域等待 / 门禁排队没有状态词 | M8 |
| G9 | 空白渲染无检测 | M9 |
| G10 | 覆盖范围无枚举 | M10 |
| G11 | 判据版本与基线变更不可见 | M11 |
| G12 | 计数无新鲜度 | M12 |

---

## 2. 机制级改进

每一项都按同一结构写：**现象（可观察的坏结果）→ 机制（改什么判定）→ 落点（哪个组件/字段）→ 改完能看到什么**。
"不新增页面"是[审计 A1](./2026-11-09-conversation-page-audit.md)与[IA D1](./2026-11-09-task-workbench-ia.md)已定的决策，本文所有落点都在既有视图/既有卡内。

### 2.1 证据面

#### M1 档位与扫描面进回执（E2 + E6）

- **现象**：跑一次 `bash scripts/verify.sh --fast`（8 项），回执显示"验证通过 · 1 项检查"，用户以为全量绿。
  带 `[SKIP]` 的运行退出码是 0，回执同样显示"通过"。
- **机制**：`verification` 增加三个字段 `mode`（`fast|core|webui|gui|pyengine|workbench|all|clean_all|release|unknown`）、
  `skipped`（int）、`scanned`（int）。判定改为**四态**：`passed` 只在「完成档位」成立 ——
  即戳记 `mode_class === "full"` 且 `clean === true`（`--clean --all` / `--clean --release`）且 `skipped = 0` 且 `scanned > 0`；
  否则一律 `partial`（可读作"跑过，但不足以支撑完成"）。`mode` 无法识别时显示 `unknown`，不猜。
- **数据源（2026-11-09 更新）**：不再解析 `verify.sh` 的 stdout。`scripts/verify.sh` 已落机器可读戳记
  `artifacts/verify-stamp.json`（`schema = marguerite.verify.stamp/1`，含 `mode`、`mode_class`、`clean`、`head`、
  `worktree_dirty`、`started`、`finished`、`summary{pass,failed,unverified,not_run}`、逐项 `checks[{id,status,rc}]`），
  并在结尾打印 `STAMP=<绝对路径>`。字段映射：
  `mode ← mode_class`（`fast` / `governance` / `full`）、`skipped ← summary.unverified + summary.not_run`、
  `scanned ← checks.length`、新鲜度 ← `finished`、提交锚点 ← `head`。
  读取通道：前端从本回合工具结果里取 `STAMP=` 路径，再用既有 `workspace.file.read`（`{path}`）读 JSON；
  **两条都拿不到就显示「未验证（无戳记）」**，不推断、不补默认值。
- **落点**：`webui/src/utils/chat/verifyStamp.ts`（新建：解析 + 四态判定）、
  `DeliveryReceiptCard.vue` 的"验证"区头部（证据行）；同一徽章在 `DeliverableGateCard.vue` 复用。`AssistantMessage.vue` 负责把
  `STAMP=` 路径从工具结果传给回执卡。
- **改完能看到**：回执头部从「验证通过」变成「**已验证 · --clean --all · SKIP 0 · 扫描 49 项 · 11-09 14:02**」，
  或「**部分验证 · --fast（非完成档位）· SKIP 3**」。后者在任务卡上不可进入"完成"。
- **冻结期口径**：读戳记是临时通道（戳记已经存在，不是前端自造的第二套真相）；解冻后由 `task_receipt`
  直接透出这三个字段与戳记路径，前端只删解析、不删判定（见 §7 边界 3）。

#### M2 判据集合与反向证据（E5 + E1）

- **现象**：回执能把"跑了哪些命令"列出来，但说不出"这条任务的成功标准是哪几条"；
  于是"全仓 0 失败"和"目标模块不新增失败"在界面上长得一样。任务"通过"时也看不出失败路径有没有被覆盖。
- **机制**：
  1. 任务卡与回执顶部各有一个 `criteria` 字段：`{set: string, items: [{check, expect}], reverse_cases: n | null}`；
  2. 判定规则：`criteria.set` 为空 → 徽章只能是「未声明判据」，且**不允许出现"全部通过"这种措辞**；
  3. `reverse_cases` 为 `null`（拿不到）→ 显示「反向证据未声明」，**不得显示为 0**；
     `reverse_cases = 0` 且任务声明为"修复/新增能力" → 「通过（无反向证据）」，与「通过（含 N 条反向用例）」区分。
- **数据源（2026-11-09 更新）**：判据集合优先取戳记 `checks[]` 的 `id` 列表（本次实际执行过的门禁项，就是判据的可证伪形式）；
  戳记缺失时回落到回执 `verification.checks[].command`。`reverse_cases` 当前两处都没有，**一律显示"未声明"**。
- **落点**：`DeliveryReceiptCard.vue`（验证区首行 + 判据区）、`DeliverableGateCard.vue`（状态词表 + 判据区）、
  任务卡（[IA](./2026-11-09-task-workbench-ia.md) §3.2）的次操作区上方一行。
- **改完能看到**：任务卡从「✓ 完成」变成「**✓ 通过 · 判据 49 项（--clean --all）· 反向证据未声明**」。

#### M3 转述来源标识（E10 的残余）

- **现象**：子代理/协作者回报"14 条宣称全部核对完毕"，主会话转述给用户，界面上与"本机跑过命令"长得完全一样。
  工具层已有防线（回执只认退出码），但**转述在消息层没有标记**，用户无法判断这句话是谁说的。
- **机制**：助手消息增加 `provenance: {kind: 'local_exec' | 'tool_receipt' | 'agent_relay' | 'model_claim', from?: agentId}`。
  渲染规则：`agent_relay` 与 `model_claim` 在结论行右侧显示徽标「转述 · 未抽查」，点击跳到对应工具行或子代理卡；
  `local_exec`/`tool_receipt` 显示「本机实测」。**任何徽标都不改变消息正文**，只加标注。
- **落点**：`AssistantMessage.vue` 结论行、`SubagentCard.vue`（子代理回报卡）、`SourcesRow.vue`（来源行扩展为"来源 + 等级"）。
- **改完能看到**：同一条结论旁边出现「转述 · 未抽查 ↗」，点一下定位到那条 `shell_exec` 的真实输出。

### 2.2 状态面

#### M4 非本会话改动（E3 的产品化）

- **现象**：回执"改动"区只列本会话 `file_change`。工作区里另一条会话（或用户自己）改过的文件不复存在，
  于是"我改了什么"与"工作区现在什么样"是两件事，而界面只说前者。
- **机制**：回执"改动"区底部增加一行汇总：`本会话外另有 N 个文件被改动（不归属本次回执）`，可展开为路径列表；
  **不合并进改动计数**，只作提示。数据源用现有的工作区变更列表与 `session_key` 做差集。
- **落点**：`DeliveryReceiptCard.vue` 改动区尾部；任务层"改动清单"（[IA](./2026-11-09-task-workbench-ia.md) §6.3）同款一行。
- **改完能看到**：回执从"改了 3 个文件"变成"改了 3 个文件 · 工作区另有 5 个文件非本会话改动"，
  点开可看到路径与时间，避免把红点当自己的。

#### M5 降级清单（E7）

- **现象**：工具失败后走了 fallback（换端口、跳过检测、用缓存兜底），界面只显示"成功"。
  用户后来发现字幕是空的、镜头切点没检测，但当时没有任何提示。
- **机制**：回执增加 `degradations: [{scope, capability, reason, impact}]`。
  规则：**任何 `skipped` / `fallback` / `partial` 的工具结果必须产生一条**，不允许只写日志。
  展示为回执内一行「降级 2 项」，展开逐条；任务卡上只要有降级，状态行必须带「含降级」。
- **落点**：`DeliveryReceiptCard.vue` 新增"降级"分区（P0 已落：直接内联，条目为戳记里非 `pass` 的检查 + `scope.degraded`）；
  任务卡与媒体画布后续再抽 `DegradationList.vue` 复用（P1，需后端 `degradations[]` 字段），
  媒体画布已有的 `EditPlan.degradations[]` 届时接进同一组件（[IA](./2026-11-09-task-workbench-ia.md) §6.2 已要求"不可折叠隐藏"）。
- **改完能看到**：原来那句"已完成剪辑"旁边出现「降级 2 项：字幕未生成（无本地 ASR）· 镜头切点未检测」。

#### M6 止损口径：`timeout` 拆成 `stalled`（E13）

- **现象**：一次探针编译 639.5 秒被墙钟杀掉，界面显示"超时失败"，而日志里没有任何错误、产物也快出来了。
  下一次用户就学会了不信任"失败"这个词。
- **机制**：轮次结局从五态扩为六态，`timeout` 只在**配置的硬上限**触发；新增 `stalled`，
  判定依据改为"无新日志且无新产物 ≥ N 秒"，不按墙钟。`stalled` 的文案与操作是"仍在运行 / 继续等待 / 停止"，不是"失败"。
- **落点**：`webui/src/utils/chat/turnOutcome.ts`（判定函数）、`TurnOutcomeStatus.vue`（词表）、
  `ChatStallNotice.vue`（显示最后活动时间与判据："最后输出 92s 前 · 进程仍在"）。
- **改完能看到**：长任务不再跳"失败"，而是「仍在运行 · 最后输出 92s 前」，并给出"继续等待"而不是只有"重试"。

#### M7 就绪 = 首帧 + 一次真实交互（E11）

- **现象**：Tauri 悬浮窗 WebView2 进程在、窗口在，整窗纯白；本地模型服务"已启动"，实际不可用。
- **机制**：状态机加 `started_unverified`：`started` 之后必须收到 `first_frame`（壳侧上报首帧可见）
  与 `interaction_ok`（一次真实交互回执）才升级为 `ready`。未升级前所有入口显示"已启动，未验证可用"，且**不显示绿色**。
- **落点**：`ComputerUseActivityCard.vue`（消息内摘要）、本地模型页 `LocalModelsView.vue` 的状态列
  （[本地推理](./2026-11-09-local-inference-placement.md) §3 已定义该表，本项只加状态词）、`WorkbenchHost.vue` 的面板标签。
- **改完能看到**：从"运行中（绿点）"变成"已启动 · 未验证可用（灰点，悬停给原因）"，验证过后才转绿。

### 2.3 归属与并发面

#### M8 写域等待与门禁排队（E4 的呈现补位）

- **现象**：任务卡只显示"运行中"，不显示"在等别人释放写域"；全量门禁因并发写者未停而一直红，
  用户在界面上看到的是"又一次失败"，而不是"排队中"。
- **机制**：任务状态增两个原因码 `waiting_write_claim`（带 holder 与文件集）、`gate_queued`（带等待的写者数）。
  规则：有原因码时状态色为 `queued`（`CoverageBar` 已有该 tone），**不显示失败红**；
  悬停显示"等 agent-B 释放 `src/App.vue`"。
- **落点**：`TaskHeader.vue`（任务头状态位）、`StepList.vue`（阶段行）、集群视图（[IA](./2026-11-09-task-workbench-ia.md) §6.3）。
- **依赖**：[集群](./2026-11-09-cluster-role-and-write-domain.md) §3 的 `WriteClaim` 先落地；未落地时原因码恒为 `unknown`，
  界面显示"未声明写域"，**不假装在排队**。
- **改完能看到**：从"运行中…（其实是阻塞）"变成「等待写域 · agent-B 持有 `src/App.vue`」。

### 2.4 能力面

#### M9 运行时接线探针（E8）

- **现象**：设置里某个面板引用了三个未导入的组件，打开后整块空白；没有任何报错，用户以为是"没数据"。
- **机制**：`WorkbenchHost` 在挂载每个 provider 后做一次**空渲染断言**：渲染节点数为 0、无 loading、无错误态
  → 显示"该面板不可用（未注册实现）"+ 面板 id，而不是空白。真正的异常仍交给 `ErrorBoundary.vue`。
- **落点**：`webui/src/components/workbench/WorkbenchHost.vue` + `ErrorBoundary.vue` 的兜底文案；设置页各面板同样包一层。
- **改完能看到**：从"打开是白的"变成「该面板不可用：`budget` 未注册实现」。

#### M10 覆盖枚举表（E9）

- **现象**："已接管全部出口"/"支持全部格式"这类说法，实际只覆盖了五类；用户按字面理解，出事时才发现有洞。
- **机制**：凡出现"全部/已覆盖/已接管"的位置，旁边必须挂一张可展开的枚举表：`项 | 状态(覆盖/部分/不支持) | 证据`；
  汇总用 `CoverageBar` 显示 `N/M`，**禁止只写"N 项"**。`部分` 必须写清缺的是哪几项。
- **落点**：本地模型页放置表（[本地推理](./2026-11-09-local-inference-placement.md) §3 已定义"放置方案/降级原因"）；
  新增 `webui/src/components/ui/CoverageTable.vue`（新建，复用 `CoverageBar` 的 tone）；
  出口类声明的具体设置视图本文**未核对**（见 §7 边界 5）。
- **改完能看到**：从"已接管全部出口"变成「已覆盖 5/9 类出口」，展开能看到另外 4 类的状态与原因。

### 2.5 判据治理面

#### M11 判据版本与基线变更（E12）

- **现象**：门禁红了就重生成基线，界面上的"通过率"依然好看，但判据已经松了。事后无法回答"这次通过是按哪版判据"。
- **机制**：回执与交付门显示 `criteriaVersion`；判据/基线被修改时，在验收区留一条「判据放宽」记录
  （`before → after` + 理由 + 谁改的），与"通过"分开显示。没有版本号时显示「判据版本未知」，**不显示为通过**。
- **落点**：`DeliveryReceiptCard.vue` 验证区脚注、`DeliverableGateCard.vue`；数据解冻后由 core 提供，冻结期显示"未知"。
- **改完能看到**：从"通过"变成「通过 · 判据 v12（11-07 放宽了 `BASELINE_CAP`）」——放宽这件事本身可见。

#### M12 数字新鲜度（E14）

- **现象**：空态说"本机可用能力 12 项"，实际装了 9 项；设置页统计数写在文案里，随版本过期。
- **机制**：任何界面数字要么实时计算，要么带 `截至 <时间> · 来源 <脚本/接口>`；两者都做不到就不显示该数字。
- **落点**：`LandingHero.vue` / `EmptyStateChips.vue` 的能力入口数（审计 §6 已要求"入口数 = 本机实际可用能力数"，
  本项只补"时间戳与来源"）、设置页统计块。
- **改完能看到**：从"12 项"变成「9 项 · 截至 14:02」。

---

## 3. 对话页专章

用户的原话是"表层和深层、细节、布局都做得不够支撑那么多能力，包括四周包含的东西"。
下面按"承载不了什么 → 表现为什么现象 → 落在哪个组件"回答，不重复审计已列的入口与控件分层问题。

### 3.1 现有对话页承载不了什么

判定基准：一条消息读完之后，用户能不能回答"**这轮凭什么算完成**"。现状是不能 —— 因为答案在一个默认折叠的卡片里，
而且卡片里也没有档位、判据、降级这三样。

| # | 能力 | 用户看到的现象 | 现有落点为什么不够 | 改造点（组件） |
|---|---|---|---|---|
| 1 | 交付证据 | 结论说"已完成"，下面一行小字「交付回执」默认折叠；点开只有命令与通过/失败 | `DeliveryReceiptCard` 已在，但判决只有 `exitCode`；且它在消息**末尾**，视觉权重低于结论 | 回执（M1/M2/M5） |
| 2 | 门禁档位 | 看不出这次验证是 `--fast` 还是 `--clean --all` | 回执无 `mode` 字段 | 回执头部徽章（M1） |
| 3 | 判据集合 | 说不出这条任务按哪几条标准算过 | 无 `criteria` 概念 | 交付门 + 任务卡（M2） |
| 4 | 降级 | 字幕没生成、切点没检测，界面只显示"完成" | 回执无降级分区；`EditPlan.degradations` 只在媒体面板 | `DegradationList`（M5） |
| 5 | 阻塞 | 任务"运行中"很久，其实在等写域 | 无 `waiting_write_claim` 状态词 | 任务头 / 阶段行（M8） |
| 6 | 归属 | 回执列出改动，但看不出哪些不是自己改的 | 只按会话过滤，差集不显示 | 回执改动区（M4：默认只显示数量，点开才给路径） |
| 7 | 卡住 vs 超时 | 长编译被杀，显示"超时失败" | `timeout` 单一词 | `TurnOutcomeStatus` + `ChatStallNotice`（M6） |
| 8 | 就绪未验证 | 电脑操控/本地模型显示"运行中"但实际不可用 | 无 `started_unverified` | `ComputerUseActivityCard`（M7） |
| 9 | 覆盖范围 | "已接管全部出口"看不出只覆盖 5 类 | 无枚举表 | 设置页 + `CoverageTable`（M10） |
| 10 | 判据版本 | 通过时不知道判据版本 | 无字段 | 回执脚注（M11） |

两条结构性判断：

- **证据在错的层级**：审计 §3 的结论是"细节都被塞进 popover，主视图只剩结论"。回执其实是一条**已经聚合好的结论级证据**，
  却被放在消息最底部、默认折叠 —— 位置对了，权重错了。
- **表层没有状态位**：结论行现在只承载"模型/耗时/成本"这类**过程指标**，不承载"算不算成"这类**判决指标**。
  前者帮助判断"贵不贵"，后者才决定"要不要继续"。

### 3.2 两层制：结论行 + 证据行

不新增第三层、不搬产物正文（[IA](./2026-11-09-task-workbench-ia.md) §1 的三层模型不动），只把回执的**判决部分**提到结论行下方一行：

```
┌ 助手 · glm-5.2 · 2 档 · 12.4s · $0.021 ─────────────────────────────┐
│ 已按 8 阶段完成建模，渲染在 3/4 视角有穿模，已回退 UV。                 │  ← 结论（纯文本）
│ ✓ 已验证 · --clean --all · SKIP 0 · 扫描 49 项 · 判据 v12 · 降级 0     │  ← 证据行（新增，单行）
│ ▸ 交付回执（改了什么 / 42 次工具 / 6 产物 / 1 次降级）                  │  ← 既有卡片，默认折叠
└─────────────────────────────────────────────────────────────────────┘
```

规则：

1. 证据行**只有一行**，固定行高（≤ 24px），超出部分进 tooltip，不折行（`Q1` 已拍板）。
2. 证据行的第一个字符就是状态：`✓ 已验证` / `◐ 部分验证` / `✗ 未通过` / `— 未声明判据`，四态互斥，不叠加。
3. 没有任何验证证据时，证据行**必须出现**并写「未验证（本轮无验证命令）」，不允许整行消失 ——
   消失等于把"没验证"伪装成"不需要验证"（这是 E1 的产品化）。
4. 证据行与回执卡共享同一个数据源，只是粒度不同；不存在"行说有、卡里没有"。
5. **展开互斥（`Q1` 拍板）**：证据行的明细、回执卡正文、小结卡里的变更清单/缓存指标，同一时刻只允许展开一个。
   展开任一者时自动收起其余两者，用这一条解掉审计 §11 `Q3` 的高度冲突，不再做「二选一」。

### 3.3 四周

"四周"指对话页除消息流之外的五块，以及消息流本身的头部。逐区给"缺什么 / 现象 / 组件"：

| 区域 | 现在承载 | 缺 | 现象 | 组件 |
|---|---|---|---|---|
| **左侧 rail** | 导航入口 | 不加"证据/质量"入口（`Q5` 已拍板） | 想看"哪些任务未验证"要在右侧栏或底部状态条看 | `App.vue` 侧栏结构不变 |
| **会话列表** | 标题、时间、任务注意点（`SidebarConversations.vue` 已有 task-attention 测试） | 会话级证据状态 | 列表里分不出"这条会话交付过验证"与"只是聊过" | `SidebarConversations.vue` 行尾一个状态点 |
| **顶栏** | 模型、上下文压力、交付物抽屉 | 当前会话/任务的证据状态 | 必须滚到最新消息才知道这轮算不算成 | `ChatView.vue` 顶栏（与证据行同源） |
| **右侧栏** | subagents、artifacts、文件树 | 证据/降级聚合视图 | 多轮之后"哪几轮未验证"要一条条点开 | `RightSidebar.vue` 加一栏（复用回执数据，不新增 RPC） |
| **输入区周边** | 模式、档位、模型、上下文、引用 chip | 发送前的**判据提示** | 用户不知道这条会被按什么标准验收 | `ChatComposer.vue`（文案级，见 §4 `T5`） |
| **底部状态条** | 项目 / 模式 / 分支 / 连接 / 版本（`AppStatusBar.vue`） | 门禁/验证状态一格 | 门禁在跑还是红，桌面端没有常驻位 | `AppStatusBar.vue` 加一格（可点击跳任务层） |
| **消息流头部** | 角色行 + `TurnOutcomeStatus` | 证据行 | 见 §3.2 | `AssistantMessage.vue` |

排序建议：**消息流头部 > 右侧栏 > 底部状态条 > 会话列表 > rail**。
理由：前三者都消费同一份回执数据，先做一次数据出口，再加挂载点，避免每个区域各写一套判断。

### 3.4 对话页验收断言

1. 每条助手消息的证据行**必然存在**，四态之一；无验证时文案含"未验证"，不出现空白。
2. 证据行单行高度 ≤ 24px（DOM 测量），1280 宽下不折行；1024 宽允许省略为"✓ 已验证 · 明细"。
3. `--fast` 运行的会话，证据行必须含"非完成档位"字样，且任务卡不出现"完成"（M1）。
4. 存在降级时，证据行末尾必含"降级 N"，`N` 与回执降级分区条数一致（M5）。
5. 回执"改动"区出现"非本会话改动"时，其计数不得被加进本会话改动数（M4）。
6. 同一会话内，证据行的判据版本与回执脚注**同值**（M11）。

---

## 4. 文案级改进（只改说法，不改判定）

这五条不改变任何状态机，只把已经有数据的说法改准。改动集中在 `webui/src/locales/`（六份 locale），受 `check-i18n` 约束。

| # | 现状 | 改成 | 为什么 | 落点 |
|---|---|---|---|---|
| T1 | "完成 / 已完成 / settled" 混用 | 统一为三词：`已验证` / `未验证` / `部分验证`；"完成"只用于**任务**，不用于**验证** | 现在一个"完成"同时表示"跑完了"和"验过了"，这正是假绿的语源 | `chat.activity.lifecycle.*`、`sessions.status.*` |
| T2 | "支持 X / 已接管 X" | "已覆盖 N/M 类 X" | 无分母的"支持"不可证伪 | 能力声明区块（与 M10 同批） |
| T3 | "重试"一个词覆盖三种动作 | 拆为`重跑本轮` / `重发消息` / `仅重跑失败阶段` | 现在用户点"重试"有时重发消息、有时重跑阶段，结果不同 | 消息菜单、任务卡次操作 |
| T4 | "超时" | "无新输出 N 秒（进程仍在）" 或 "超过硬上限 N 分钟" | 两种完全不同的处境共用一个词，直接导致误判为失败 | `ChatStallNotice`、`TurnOutcomeStatus`（与 M6 同批） |
| T5 | 错误码直出（如 `UI_CLIENT_UNAVAILABLE`） | 一句人话 + 一个下一步（"需要打开桌面端"） | [能力面 §5](./2026-11-09-workbench-capability-surface.md) 只写了"模型应做什么"，**用户侧文案没写** | 消息内错误块、设置页 |

---

## 5. 改进项 × 优先级 × 依赖

优先级判据：**P0** = 纯前端、不改 RPC、能把已有数据变成判决；**P1** = 需要前端数据模型加字段或依赖另一份设计的落地；**P2** = 依赖解冻后的 `core` 字段或尚未存在的窗口。

| ID | 项 | P | 层 | 依赖 | 动什么 | 主要观测 |
|---|---|---|---|---|---|---|
| M1 | 档位 + SKIP + 扫描面 | **P0** | 回执/交付门 | 无（读 `artifacts/verify-stamp.json`） | 纯前端 | 证据行四态 |
| M2 | 判据集合 + 反向证据 | **P0** | 回执/任务卡 | M1 | 前端模型加 `criteria` | "未声明判据"态 |
| M4 | 非本会话改动 | **P0** | 回执 | 工作区变更列表 | 纯前端差集 | 差集一行 |
| M5 | 降级清单 | **P0** | 回执/任务卡 | 无 | 纯前端 + 新组件 | "降级 N" |
| M6 | `stalled` 拆分 | **P0** | 消息/任务头 | 无 | 纯前端 | 不再跳"失败" |
| M9 | 接线探针 | **P0** | 面板宿主 | 无 | 纯前端 | 空白→"不可用" |
| T1 | 完成词表 | **P0** | 全局 | 无 | locale | 无裸"完成" |
| T4 | 超时文案 | **P0** | 消息/任务头 | M6 | locale | 两句不同文案 |
| M3 | 转述来源 | P1 | 消息/子代理 | 消息模型加 `provenance` | 前端模型 | "转述·未抽查" |
| M10 | 覆盖枚举 | P1 | 设置/本地模型 | 新 `CoverageTable` | 纯前端 | "N/M 类" |
| M11 | 判据版本 | P1 | 回执/交付门 | 解冻后补字段 | 前端先显示"未知" | 版本号可见 |
| M12 | 数字新鲜度 | P1 | 空态/设置 | 无 | 纯前端 | "截至 14:02" |
| T2/T3/T5 | 覆盖/重试/错误码文案 | P1 | 全局 | 与 M10/M6 同批 | locale | — |
| M7 | `started_unverified` | P2 | 电脑操控/本地模型 | 电脑操控窗口（[IA §6.4] 未落地） | 前端 + 壳 | 灰点"未验证可用" |
| M8 | 写域等待 / 门禁排队 | P2 | 任务头/集群 | [集群 §3] `WriteClaim` | 前端（数据未就绪则"未声明"） | "等待写域" |
| — | M1/M11 的结构化字段 | P2 | `core` | 解冻 | RPC | 去掉文本解析 |

**批次纪律**（这是 E4 教训在产品侧的直接应用）：`M1 / M2 / M4 / M5` 四项全部落在 `DeliveryReceiptCard.vue`。
必须**一个批次一次改完这张卡的分区**，不要分四次提交 —— 四次改同一文件既容易互相覆盖，也会让"回执长什么样"在中间态漂移。

依赖关系一句话：

```
M1 → M2 → M11（都在回执的"验证"区，先出字段再出判据再出版本）
M5 独立；M4 独立；M6 → T4
M3 独立（需消息模型加字段）
M8 依赖集群设计落地；M7 依赖电脑操控窗口落地
```

**P0 落地位置（2026-11-09，冻结期只动前端）**：

| 项 | 文件 | 说明 |
|---|---|---|
| M1/M2/M4/M5 | `webui/src/utils/chat/verifyStamp.ts`（新建）、`webui/src/components/chat/DeliveryReceiptCard.vue` | 戳记解析与四态判定是纯函数；回执第二行证据 + 判据区 + 降级区 + 外部改动差集 |
| M1 取路径 | `webui/src/components/chat/AssistantMessage.vue` | 从本回合工具结果取 `STAMP=`，收敛为 `artifacts/verify-stamp.json` 后传给回执 |
| M6/T4 | `webui/src/utils/chat/turnOutcome.ts`、`TurnOutcomeStatus.vue`、`AssistantMessage.vue` | 新增 `stalled` / `started_unverified`；`timeout` 标旧口径 |
| M9 | `webui/src/components/workbench/WorkbenchHost.vue` | 空渲染断言（覆盖层提示，不卸载插槽） |
| Q1 互斥 | `webui/src/composables/chat/turnSurfaceExclusion.ts`（新建） | 回执正文 / 变更清单同一时刻只展开一个 |
| T1 | 六份 `webui/src/locales/*.json` | `chat.receipt.*` 新增证据/判据/降级/外部改动词表；`lifecycle.settled`、`sessions.status.timeout` 改口径 |

验证口径：`npm run typecheck`（含架构/主题/i18n 守卫）exit 0；`vitest run`（`verifyStamp` + 回执/结局/变更单测）43 项全过；
`python scripts/check-doc-links.py` 1659 链接全解析。**未做浏览器实测**，见 §7.2 第 6 条。

**第二批落地位置（2026-11-09 第二轮，出包前最后一轮功能改动）**：

| 项 | 文件 | 说明 |
|---|---|---|
| M3 | `webui/src/utils/chat/provenance.ts`（新建）、`AssistantMessage.vue`、`SubagentCard.vue` | 徽标只认后端声明的 `provenanceKind`；字段缺席 → **不显示徽标**（不推断成模型自述）；子代理卡是结构位，永远标「转述」 |
| M7 | `webui/src/utils/readiness.ts`（新建）、`LocalModelsView.vue` | `started=true` 但无首帧/交互证据 → `started_unverified`；只有 `ready/verified` 或「首帧 + 交互」双证才 `ready` |
| M8 | `webui/src/components/task/TaskHeader.vue` | `reasonCode ∈ {waiting_write_claim, gate_queued}` 显示「排队中」（info 色，非失败红）；`writeDomainDeclared === null` → 什么都不显示 |
| M10/M12 | `webui/src/components/ui/CoverageTable.vue`（新建）、`LocalModelsView.vue` | 覆盖按 `catalog.intent` 分组派生 covered/partial/missing；新鲜度取本页 `loadStatus` 成功时刻，无值显示「无读取时间」 |
| M11 | `webui/src/utils/chat/verifyStamp.ts`、`DeliveryReceiptCard.vue` | 读 `criteria_version`（兼容 camelCase）；缺失显示「判据版本未知」，不填默认版本 |
| T2 | 六份 `webui/src/locales/*.json` | `coverage.summary` = 「已覆盖 N/M 类」，与 M10 同批 |
| T3/T5 | `SystemMessage.vue`、`ChatMessageList.vue`、`ChatView.vue` | 失败卡三个出口：`重跑本轮` / `编辑后重发`（回填输入框，不自动发送）/ `只重跑失败阶段`；裸错误码换成可读标题，原码留在技术细节 |
| Q2 core | `core/src/session/acceptance.rs`（新建）、`core/src/gateway/{task_receipt,sessions,methods,protocol}.rs` | 回合级接受记录落盘（每会话一文件，tmp+rename）；动作 `session.acceptance.{set,clear,stats}`（`get` 于 2026-11-10 移除，见台账 §7.4）；`task.receipt` 增 `acceptance` + `terminalStatus`，`countsAsCompletion` 恒 false |
| Q2 前端 | `webui/src/components/chat/{receiptViewModel.ts,DeliveryReceiptCard.vue}` | `accepted` 独立 tone（灰蓝，不用绿）；已接受时头部只读、不折叠；`isAcceptedUnverified` 只认显式字段，缺字段按未验证 |

验证口径（第二轮）：`npm run typecheck` exit 0；`vitest run`（provenance/readiness/receipt/errorCard/结局/变更）6 文件 34 项全过；
`node scripts/check-i18n.mjs` exit 0；`cargo test -p marguerite-core acceptance` 与 `session_acceptance_is_human_decision_not_completion` 全过。
**仍未做浏览器实测**，见 §7.2 第 6/8 条。

---

## 6. 决策台账（2026-11-09 已拍板）

六处取舍全部关闭，执行时按右列口径，不再二次征询。

| # | 决策 | 拍板口径（可直接判定对错） | 落到哪 |
|---|---|---|---|
| **Q1** | 结论行加"证据行" | **选 A 两行制**（结论行 + 证据行）。证据行固定单行高度（≤ 24px）、明细默认折叠；**证据行明细 / 回执正文 / 小结卡指标同一时刻只允许展开一个**，展开任一者自动收起其余。用互斥规则解掉审计 §11 `Q3`，不再二选一 | §3.2 规则 1/5；M1 证据行 |
| **Q2** | 是否允许手动接受「未验证」 | **允许，但不叫完成**。新增终态「已接受（未验证）」：文案/图标/颜色与完成态**永远区分**（灰蓝 + `accepted`，不使用 `ok` 绿）；回执卡**不可折叠隐藏**；统计里**单列**，**不计入完成率** | 回执状态词表、任务卡统计、`turnOutcome` 之外的交付态 |
| **Q3** | 回执显示"非本会话改动" | **默认只显示数量**；用户点开才展开到路径列表；差集**不并入**本会话改动计数 | M4 |
| **Q4** | `timeout` 拆 `stalled` 后的历史会话 | **不回填、不推断**：历史 `timeout` 一律标「旧口径」（`超时（旧口径）`），只有新消息区分 `stalled`（无新输出但进程仍在）与 `started_unverified`（已启动未验证可用） | M6、T4 |
| **Q5** | 左侧 rail 是否加"证据"入口 | **不加**。只放右侧栏聚合与底部状态条；rail 结构不变 | §3.3 rail 行 |
| **Q6** | 文案替换范围 | **完成词表全量替换**（六份 locale 的 `chat.activity.lifecycle.*`、`sessions.status.*`、`chat.receipt.*` 三组）；其余新文案**只加新 key**，不改既有措辞 | T1 |

> Q2 的实现边界：`accepted` 是**人**的决定，不是机器验证结论。它必须显示"谁在什么时候接受、接受时缺什么证据"，
> 且导出/统计接口要能把它与 `passed` 分开计数；任何把 `accepted` 折算成 `passed` 的实现都视为缺陷。
>
> **已落地（2026-11-09 第二轮）**：`core/src/session/acceptance.rs` 按 `sessionKey + turnKey` 落盘
> （`<data_dir>/acceptance/<sha256 前 16>.json`，tmp + rename）；动作 `session.acceptance.{set,clear,stats}`
> （`get` 于 2026-11-10 移除：`task.receipt` 已内嵌同一条记录，前端零消费，读回改为直接走存储层）；
> 回执读取侧与写入侧共用 `window_key_for`（`parse_bound` → RFC3339），避免前端传毫秒、回执按 ISO 对不上。
> `task.receipt` 新增 `acceptance` 与 `terminalStatus`：`passed + delivered` 才是 `verified`，否则有接受记录即
> `accepted_unverified`；`countsAsCompletion` 在设/清/统计三处**恒为 `false`**。字段可缺席：旧会话（无记录）
> 前端按「未验证」原样降级，不推断、不回填。

---

## 7. 验收与诚实边界

### 7.1 本文自身的验收

1. 上文每个"落点"里的**既有文件**都真实存在，相对链接可解析（`scripts/check-doc-links.py`，见 §7.3）。
2. 新建文件的路径都以代码格式写出、**不加链接**（避免死链）。
3. 每条经验在 §1.2 有覆盖判定，每条缺口在 §1.3 有归属，不存在"提了但没落点"的经验。
4. 与既有 7 份文档不重复：重叠部分只写"见 §X"，新内容集中在 M1/M2/M3/M5/M6/M11。

### 7.2 诚实边界

1. `DeliveryReceiptCard.vue` 已通读并按 §5 P0 表落地；仍**未逐行核对**它的历史字段来源（`task.receipt` 的 `unattested` 码表只用了已知部分）。
2. M1 的数据源已从"解析 `verify.sh` 输出"改为"读 `artifacts/verify-stamp.json`"；戳记的**字段与写出时机**已核实
   （`scripts/verify.sh` `write_stamp()`，`schema = marguerite.verify.stamp/1`），但**读取通道**（工具结果里的 `STAMP=` 路径 → `workspace.file.read`）
   未在浏览器实测；若路径在回合结束后被清理或工具结果被截断，回执必须显示"未验证（无戳记）"而不是沿用旧结论。
3. 长期把门禁解析放在前端就是**第二套真相**（[能力召回 §5](./2026-11-09-capability-recall-and-selection.md) 已警告同类问题）。
   本文把它标为"冻结期临时口径"：戳记本身是门禁的**唯一产物**，前端只读不造；解冻后由 `task_receipt` 直接产出
   `mode/skipped/scanned/criteriaVersion/stampPath`，届时删掉路径嗅探与文件读取。
4. M4 的数据源已核实：`workspace.file_changes.list` 返回进程级台账（`{path,kind,before,after,tool,ts}`），
   **不含 `sessionKey`**，因此只能做"台账内、本回执外"的差集；文案必须写「本回执外另有 N 个改动（可能来自其他会话）」，
   **不得**声称"其他会话"是确定归属。
5. M10 只核对了本地模型页（有明确文档），**出口类设置视图未核对**，具体组件名待落地时确认。
6. 所有布局（§3.2 的两层制）**未在浏览器实测**，1280/1024 两档的实际高度预算未测量；`Q1` 已由拍板（两行制 + 展开互斥）关闭，
   但"证据行 ≤ 24px 不折行"这条断言仍需在浏览器里量一次。
7. 第一轮只落了 §5 的 **P0 八项**；第二轮补齐 M3/M7/M8/M10/M11/M12 与 T2/T3/T5，并**破了冻结期边界**：Q2 需要 core 侧
   持久化，`core/` 因此新增 `session/acceptance.rs` 与 4 个 RPC（这是用户本轮明确要求的"一并做"）。未 commit。
8. 第二轮**只做了前端可验证部分 + core 单测**，没有启动 `webui` 的 dev server 做浏览器实测：
   - `M3` 徽标依赖后端给 `provenanceKind`，**当前没有任何真会话带这个字段**，所以线上看到的是"不显示徽标"，属预期降级；
   - `M7` 只落在 `LocalModelsView`；`ComputerUseActivityCard.vue` / `WorkbenchHost.vue` **未接** `readinessOf`（那两处目前没有就绪字段）；
   - `M8` 的 `reasonCode` / `writeDomainDeclared` 已进 `TaskHeader` 的 props，但**没有调用方传值**，即任务页仍不显示排队态；
   - `M10` 的覆盖表只在本地模型页落地（按 `catalog.intent` 派生），出口类设置视图仍未接；
   - `M11` 的判据版本依赖戳记里出现 `criteria_version`；**已核实 `scripts/verify.sh` 的 `write_stamp()` 目前不写这个字段**
     （`grep criteria_version scripts/verify.sh` 零命中），所以现在一律显示「判据版本未知」——这是设计上的前端先行，不是显示错误；
   - `T3` 的「编辑后重发」只在回填输入框这一层验证过（单测 + 类型检查），**未在真实会话里点过**；
   - Q2 的 `session.acceptance.*` 已在 loopback 测试里跑通，但**未在浏览器里点过**"接受/撤销"。
9. 出包前仍需一次真机走查：本地模型页覆盖表与新鲜度、任务卡排队态（需要后端真的传 `reasonCode`）、
   回执接受动作（需要网关真的暴露 `session.acceptance.*`）、以及 `T3` 三个出口的点击行为。

### 7.3 文档自检

```bash
python scripts/check-doc-links.py      # 相对链接可解析；exit 0 才算过
```

若报红，先修本文链接，不得用豁免绕过（[AGENTS.md §8](../../AGENTS.md) 的"跳过 ≠ 通过"同样适用于文档门禁）。
