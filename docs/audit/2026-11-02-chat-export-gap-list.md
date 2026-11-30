# 聊天导出 → 需求 / 现状 / 缺口清单（2026-11-02）

> 范围：用户上传的 13 份 Trae 会话导出 + Trae 本机未导出记录 + 仓库真实代码对账。
> 只读：未改 `webui/src`、`core/src`，未 commit/stash/切分支，未新增依赖，未跑长时间全量构建。
> 机读版：`2026-11-02-chat-export-gap-list.json`（历史标识 `b6ab2b6b:docs/audit/2026-11-02-chat-export-gap-list.json`）；Trae 探测证据：`PROBE-EVIDENCE.md`：`trae-export-2026-11-02/PROBE-EVIDENCE.md`（本机工作记录，未随仓库发布）。

---

## 0. 结论（先看这一段）

1. **13 份导出全部逐份解析**（长文件按用户轮次切段读，未只读开头）：共 **70 轮用户指令**，去重拆出 **128 条可验收事项**；
   本轮把能落到代码对账的 **37 条**收进清单：**P0 = 9、P1 = 20、P2 = 8**。
   **2026-11-03 二次复核：当前仍未修 17 / 本轮由其他会话关闭 5 / 安装会话验证中 2 / 无法完成 2 / 已修 11**
   （见 §6；P0-05、P1-11 两条旧结论被推翻，P0-02/P1-02/P1-15/P1-16 已关闭，P1-17 撤单为「账实不一致」）。
2. **Trae 的逐字会话原文读不出，结论仍成立**：Trae CN `database.db` 9,549,312,000 B、SOLO 库 1,468,579,840 B，
   前 32 字节非 `SQLite format 3`；只读 `sqlite3` 两库均报 `file is not a database`。
   **桌面手动导出也没做成**：Computer Use 能定位到窗口，但点击被 UIPI 拒绝（`HRESULT 0x80070005`，目标进程以管理员权限运行），
   随后误触 Escape 急停，本回合通道关闭。证据见 `PROBE-EVIDENCE.md`：`trae-export-2026-11-02/PROBE-EVIDENCE.md`（本机工作记录，未随仓库发布）。
3. **能补的已经补**：从 `.trae-cn/memory` 的 68 个 `session_memory_*.jsonl`（47 个 session）里，减去旧导出已覆盖的 15~16 个，
   **补导出 32 个仅记忆层的会话** → `artifacts/trae-export-2026-11-02/memory-only/`：`trae-export-2026-11-02/memory-only`（本机工作记录，未随仓库发布）。
   这些是**摘要不是原话**，文件头已标注。
4. **对账里最刺眼的一条**：`python scripts/audit-wiring.py` 本次复跑 **FAIL**——
   `declared=493 / rust_impl=626 / py_impl=257`，**已实现但界面零入口 80 条 + 仅测试引用 7 条（≈17.6%）**，
   另有 1 条事件永不发布、3 条事件发了没人订阅。用户说的「很多做了但没用、没显示」不是错觉。

---

## 1. 13 份逐份解析（主题 / 时间 / 指令数 / 助手宣称）

> 「可执行要求」= 去掉「继续」「继续并全程你自己拍板」「teammate-message 汇报」「UI 文本噪声」后的用户指令轮次。
> 「助手宣称」= 助手正文里出现「已完成 / 已修复 / 全绿 / 通过 / 已接入」等断言；**不等于已验证**，多数来自 teammate 转报。

| # | 主题 | 导出时间 | 用户轮次 | 可执行要求 | 助手宣称（未独立验证） |
|---|---|---|---|---|---|
| 1 | 实现全功能 AI Agent 并打包 | 无（Trae 格式） | 1 | 1 | 12 条 `Now I'll…` 叙述，无 diff/测试证据 |
| 2 | 搜索今天的 AI 新闻 | 2026-11-02T10:51Z | 3 | 2 | 无助手正文块（只有 thinking） |
| 3 | 前端 UI 接线及集成 DSH 插件功能 | 2026-11-02T10:51Z | 78 | 18 | 86 条，多为 teammate 汇报（克隆 27/27、3095 单测全绿等） |
| 4 | 完善 WebUI 各项功能与智能体生态 | 2026-11-02T10:51Z | 9 | 5 | 未形成可核验清单，末轮被新任务打断 |
| 5 | 编写规格书、竞品分析与路线图 | 2026-11-02T10:50Z | 11 | 1 | 3 条「待回传/待汇编」，交付物为 teammate 文稿 |
| 6 | 提升任务测试难度与交付广度 | 2026-11-02T10:50Z | 56 | 7 | 155 条（T01/T02 三门禁全绿、冷加载 24/24、pyengine 1009/1009 等） |
| 7 | 基于当前设计方案开展竞品分析 | 2026-11-02T10:49Z | 23 | 11 | 34 条（含「25/25 全绿 exit 0」） |
| 8 | 项目设计深度查漏 | 2026-11-02T10:49Z | 7 | 3 | 无助手正文块 |
| 9 | 导入聊天记录优化项目 | 2026-11-02T10:49Z | 10 | 3 | 末条以网络失败收尾（`Unable to connect…`） |
| 10 | 定制专属 AI 工作台（11-02） | 2026-11-02T10:49Z | 8 | 5 | 末条以额度上限收尾（`credit usage limit`） |
| 11 | 执行稳定后任务 | 无（Trae 格式） | 19 | 4 | 192 条（含发版 0.2.18 证据要求）；末轮仍在改前端 |
| 12 | 定制专属 AI 工作台（10-31） | 2026-10-31T04:43Z | 6 | 4 | 22 条（含 4902 passed/496 files、25/25 全绿） |
| 13 | 执行稳定后任务 222 | 无（Trae 格式） | 23 | 6 | 273 条；末轮用户整体否定「一塌糊涂」 |

**逐份的可执行要求要点（短引文，不贴长文）**

- **#1**：「使用所有技能…完全实现 AI agent 所有能力…最后打包成安装包」——一句话总目标，无验收定义。
- **#2**：`修复 Bloom 路由子专家无结果返回的问题和 Bloom 编排逻辑…修复无法调用内置工具联网`。
- **#3**：最长一份，核心是「离开会话页任务不能停 / 会话列表要有运行状态与闲置时间 / 用量要实时 / Bloom 卡片不能空 /
  third_party 复刻并去名 / 打正式包（去掉个人会话与 key）/ 官网模仿 doubao / 右侧栏 tasks+产物+更改 +/- /
  代码块自动折叠 / 末尾文件卡 / 画像自动生成 / 不弹 python 窗口 / 知识库入口 / 真机跑 WPS、新闻、浏览器、FPS、官网 UI」。
- **#4**：`重新设计整个 WebUI…100%缓存命中率…从底层架构升级`；U8 再列 20 项（茉莉仙子桌宠、浏览器驾驶舱、超X·全谱超模、
  企业协同 SSH、项目级关系图谱、插件市场、壁纸/沉浸主题、智能体与专家中心、蜂群上限、RAG、画像、首 token、缓存）。
- **#5**：`帮我写一份功能规格书 / 做一次竞品分析 / 规划产品路线图`（其余为 teammate 交付回传）。
- **#6**：`执行任务的过程和质量很差，切换不切换模式路由没什么区别…做一个真正的可视化工作台`；`提升任务测试难度与广度…`
- **#7**：竞品拆解 5 步法；`修复 Bloom 模式能力虚假实现与虚假标注完成问题`；`1M+ 上下文`；`KV Cache`；`图片二进制转 HTML`；
  `会话记录持久化`；`宝塔上传校验统一化`；`ChatView 4801 行拆分`。
- **#8**：`选已经打开过的工作区还要打开文件夹才能选`；`不懂智能地调用工具/技能/MCP/记忆/知识库，都是写脚本盲控`；`缓存命中率低`。
- **#9**：`导入本地 workbuddy 和 trae 的所有聊天记录…改进本项目及官网`；`跑 --release 档…官网对账`。
- **#10**：10 条编号要求（上下文接续、插件上新、悬浮球/桌宠、上下文压缩、注册表、多 Agent 辩论、DSH 接 QQ、类脑记忆、
  长任务管控、记忆开源调研），外加 `REA 逆向竞品`、`专属个人助理`、`渠道层没接起来`。
- **#11**：`把 Marguerite 0.2.18 发布出去，分三件完成并回报证据`（构建/双仓发布/官网，含禁止 reset/stash 的红线）；
  `0.2.19 下载器/安装器/更新器修复…安装后无法打开`；`实现 L1→L2 投影规则`。
- **#12**：同 #10 的首条 10 项；`结合 codex 烧 SSD 事件与各家更新日志做 0.2.19 计划`；`每一个页面和弹窗都要创新`。
- **#13**：同 #11；另加 `用 computer-use 观察 Trae/Codex/Qoder/WorkBuddy 并截图分析`；
  末轮 `现在的应用…一塌糊涂…每一个界面都是半成品`。

---

## 2. Trae 未导出记录：到底能不能导出

| 问题 | 结论 | 证据 |
|---|---|---|
| 两个 `database.db` 是不是 SQLite？ | **不是**，加密存储 | 前 32 字节 `32 51 11 A3 98 7B 5E 23 …`；`sqlite3` 只读两库均 `file is not a database` |
| 有没有明文旁证？ | **有，但只有摘要/元数据** | `.trae-cn/memory` 68 个 jsonl / 47 个 session；`state.vscdb` 561,152 B 只有映射与追问建议 |
| 旧导出覆盖了多少？ | 18 份逐字 + 16 份记忆 | `artifacts/session-export/README.md` §2、§3 |
| 本次补了多少？ | **32 个仅记忆层会话** | `memory-only/`：`trae-export-2026-11-02/memory-only`（本机工作记录，未随仓库发布），文件头标注「摘要不是原话」 |
| 桌面手动导出为什么没成？ | 能定位、点不动 | `click` → `HRESULT 0x80070005`（UIPI，管理员进程）；随后误触 Escape 急停 |
| 产品有没有导出入口？ | **有** | 用户截图 `{4FC181EB-…}.png` 的会话右键菜单含「导出 / 分享 / 复制会话」 |

**需要用户配合一次（可选）**：在 Trae 里右键会话 →「导出」，把 md 放进
`artifacts/trae-export-2026-11-02/inbox/`；本仓可直接解析并与 `memory-only/` 交叉校验。除此之外不做解密、不做破解。

---

## 3. 对账清单（按严重度排序）

> 状态口径：`已做且验证过`（代码 + 测试/命令证据）/ `已做但没验证`（代码在、缺验收证据）/
> `做了一半`（核心链路在、入口或下游缺）/ `没做` / `做错了·假实现`。
> 每条给「最小改动」和「会碰到的文件」，不写大改方案。

### P0（会影响正常使用，9 条）

#### P0-01 离开会话页后任务是否继续
- 来源：#3 `L11-295`、#11 `L9316-9319`；引文：「修复离开会话页面就停止任务执行的问题」。
- 状态：**已做但没验证**。
- 证据：[App.vue](../../webui/src/App.vue#L2069) 定义 `useSessionListSubscription`，[App.vue](../../webui/src/App.vue#L2428) 在 App 的 `onMounted` 订阅，[App.vue](../../webui/src/App.vue#L2467) 在 `onUnmounted` 清理；[App.vue](../../webui/src/App.vue#L2444-L2448) 另有 30s 兜底刷新（注释「更新运行状态和闲置时间」）。未找到「切路由后仍更新任务卡」的测试。
- 最小改动：加 App 级集成测试（挂载→切 `/overview`→推 `session.event.progress`→断言顶部运行数与行状态仍变）。
- 会碰：`webui/src/App.vue`、`webui/src/composables/useSessions.ts`、`webui/src/lib/rpc.ts`、`App.sidebar-contract.test.ts`。

#### P0-02 会话列表「运行状态 + 闲置时间」
- 来源：#3 `L11-295`；引文：「添加左侧会话列表的会话运行状态和闲置时间」。
- 状态：**做了一半**——运行状态是真的，闲置「时长」不是。
- 证据：[sessions.rs](../../core/src/gateway/sessions.rs#L167) `runStatus=running/idle`；payload 无 `idle_seconds/last_active`；[SidebarConversations.rowTime.test.ts](../../webui/src/components/SidebarConversations.rowTime.test.ts#L21-L36) 只断言 `updatedAt`。
- 最小改动：`sessions.list` 增 `lastActiveAt`/`idleSeconds`（服务端算），行内显示「运行中 / 闲置 12m」，补 rowTime 断言。
- 会碰：`core/src/gateway/sessions.rs`、`SidebarConversations.vue`、`SidebarConversations.rowTime.test.ts`。

#### P0-03 会话历史持久化
- 来源：#7 U23、#13 `L43525-43528`；引文：「离开页面/关闭应用后历史不丢失」。
- 状态：**已做且验证过**。
- 证据：[sessions.rs](../../core/src/gateway/sessions.rs#L1443) `create_is_idempotent_and_never_wipes_existing_history`；[sessions.rs](../../core/src/gateway/sessions.rs#L1547) `chat_history` 分页读取测试；落盘在 `core/src/persistence/session.rs`。
- 最小改动：无。若个案仍丢，先查「安装版二进制是否早于修复」（P1-17）。

#### P0-04 安装包自带运行环境 + 静默后端
- 来源：#3 `L7706-7709`、#11 `L9316-9319`；引文：「安装包内带有程序运行所需的运行环境…不出现中文乱码、网关、不能用」。
- 状态：**已做但没验证**。
- 证据：[build.rs](../../gui/src-tauri/build.rs#L130-L168) 复制 pyengine；[build.rs](../../gui/src-tauri/build.rs#L188-L235) 同步重试/校验；[proc.rs](../../core/src/proc.rs#L8-L34) 统一 `CREATE_NO_WINDOW`；[sidecar.rs](../../core/src/pyengine/sidecar.rs#L1684) 同样设置。**缺干净 VM 安装复验**。
- 最小改动：干净 Windows VM 装 0.2.20，跑 `scripts/check-sidecar-boot.py`（`/health`、`/api/config`、`/ws`），记录包 SHA256 与探针输出。
- 会碰：`gui/src-tauri/build.rs`、`core/src/proc.rs`、`core/src/pyengine/sidecar.rs`、`scripts/check-sidecar-boot.py`。

#### P0-05 Bloom 子专家「无结果返回」
- 来源：#2 `L3021-3024`；引文：「修复 Bloom 路由子专家无结果返回的问题和 Bloom 编排逻辑」。
- 状态：**已做且验证过**。
- 证据：[team.rs](../../core/src/agent/team.rs#L332-L341) 结果缺失时用真实状态回填；[subagent.rs](../../core/src/agent/subagent.rs#L682) 同类修复；[dag.rs](../../core/src/orchestration/dag.rs#L337-L361) 把失败/无结果/超时列为可识别兜底；[mod.rs](../../core/src/orchestration/mod.rs#L1847) 收口时排除该哨兵。
- 最小改动：无。建议补「子专家超时→卡片显示原因而非空」的端到端回归。

#### P0-06 内置工具联网
- 来源：#2 `L3021-3024`、#8 U3；引文：「修复无法调用内置工具联网」。
- 状态：**已做且验证过**。
- 证据：[tool_schema.rs](../../core/src/agent/tool_schema.rs#L926) 注册 `web_search`；[tool_schema.rs](../../core/src/agent/tool_schema.rs#L939) `web_research`；[collect.rs](../../core/src/browser/collect.rs#L9-L13) 无 Chromium 回退直连；[tool_cycle.rs](../../core/src/agent/tool_cycle.rs#L2163) 回路测试。
- 最小改动：无。线上再失败先查网络/代理与工具开关。

#### P0-07 对话页与左侧每个页面「都是半成品」
- 来源：#13 `L43525-43528`、#6 `L99193-99196`；引文：「每一个界面内的东西都是差至极点的半成品」。
- 状态：**做了一半**。
- 证据：#6 记录过 6 页真机签收（5/6 i18n 缺口成立）、冷加载竞态 24/24 复验、日志页刷屏修复；但仓库没有 2026-11-02 的「每页 12 项商业级签收」可复跑产物，用户末轮仍整体否定。
- 最小改动：把签收固化成脚本产物（页面×12 项，逐项 PASS/FAIL + 截图），先做对话页/会话页/设置页。
- 会碰：`webui/src/views`、`webui/src/components/chat`、`docs/qa`、`tests/e2e`。

#### P0-08 0.2.19 安装器/下载器/更新器
- 来源：#11 `L9316-9319`、#3 `L213230`；引文：「修复安装后无法正常打开的问题」。
- 状态：**已做但没验证**。
- 证据：[CHANGELOG.md](../../CHANGELOG.md#L279-L306)：updater 缺 `pubkey` → setup 前 panic（0.2.18 装完打不开）；下载器回退 NSIS 本体；安装器常量 0.2.17→0.2.19 + 构建前 pin；发布资产补 `MargueriteSetup.exe/SHA256SUMS/latest.json/.sig`。缺 0.2.19/0.2.20 安装→启动→自更新复验。
- 最小改动：干净 VM 安装 0.2.20 → 启动 → 触发一次 update 检查 → 记录 `latest.json` 与签名结果。
- 会碰：`installer/`、`gui/src-tauri/tauri.conf.json`、`.github/workflows/release.yml`。

### P1（明显缺陷，18 条）

| ID | 需求（短引文） | 状态 | 关键证据 | 最小改动 |
|---|---|---|---|---|
| P1-01 | 右栏「tasks 轴 + 产物 + 更改 +/-」 | 做了一半 | 产物/更改真：[RightSidebar.vue](../../webui/src/components/chat/RightSidebar.vue#L289-L404)、[workspace.rs](../../core/src/gateway/workspace.rs#L215-L222)；tasks 是消息投影：[useChatSidebarPanels.ts](../../webui/src/composables/chat/useChatSidebarPanels.ts#L53-L141) | tasks 改读 orchestration.run 快照，消息聚合只回填；补 step 顺序契约测试 |
| P1-02 | 多 Agent 辩论按证据链收敛 | 做了一半 | 算法+3 测试在 [team.rs](../../core/src/agent/team.rs#L700)；只在 `mod debate_tests` 调用（L1222/1255/1300），`team_run` 无调用 | 在 team_run 分歧分支调用 converge_debate，把少数派+置信度写进 run 事件 |
| P1-03 | modlens 视觉插件 | 做了一半 | 后端 [vision.rs](../../core/src/gateway/vision.rs#L8)+[methods.rs](../../core/src/gateway/methods.rs#L851)；webui grep `modlens` 0 命中；仅旧壳 [lib.rs](../../gui/src-tauri/src/lib.rs#L1756) | ChatComposer 图片附件接 `modlens.analyze`，结果出 vision 卡片 |
| P1-04 | 关系图谱按项目自动生成 | 做了一半 | [project_graph.rs](../../core/src/kb/project_graph.rs#L127-L145) 静态扫描；[GraphView.vue](../../webui/src/views/GraphView.vue#L69-L107) 手动输入路径+分析 | 打开工作区自动 analyze，会话提及文件作为边；保留手动重建 |
| P1-05 | 插件市场「下载安装+审计+批量」 | 做了一半 | UI 全接（[PluginsView.vue](../../webui/src/views/PluginsView.vue#L287-L288)）；按名安装只校验收录：[market_remote.rs](../../core/src/gateway/market_remote.rs#L6-L10)、[market.rs](../../core/src/gateway/market.rs#L810)；真下载仅 install_url | 清单型补 source.url 下载/落盘；或 UI 区分「收录/安装」 |
| P1-06 | 用量实时更新 | 做了一半 | [useUsageData.ts](../../webui/src/composables/usage/useUsageData.ts#L306-L309) 事件去抖刷新；兜底 15s 轮询；[UsageView.vue](../../webui/src/views/UsageView.vue#L32) 手动刷新 | 事件直接 patch 当前行；补「1s 内数字变化」测试 |
| P1-07 | 真实思考过程可见 | 已做且验证过 | [AssistantMessage.vue](../../webui/src/components/chat/AssistantMessage.vue#L64-L65)、[OrchestrationRunCard.vue](../../webui/src/components/chat/OrchestrationRunCard.vue#L208-L322) | 无；可补真实 reasoning 渲染测试 |
| P1-08 | 代码块框住+完成自动折叠；末尾文件卡 | 已做但没验证 | [TextPart.vue](../../webui/src/components/chat/parts/TextPart.vue#L134-L222)、L279-282；[AssistantMessage.vue](../../webui/src/components/chat/AssistantMessage.vue#L182)；TextPart 无单测 | 补「流式展开→settle 折叠→手动展开保持」单测 |
| P1-09 | 画像自动生成、不用粘贴 | 已做且验证过 | [team.rs](../../core/src/gateway/team.rs#L975-L1017)；[methods.rs](../../core/src/gateway/methods.rs#L2254)；[ExpertCenterView.vue](../../webui/src/views/ExpertCenterView.vue#L533) | 无；画像卡显示 source_count |
| P1-10 | 知识库管理入口 | 已做且验证过 | [KnowledgePagesView.vue](../../webui/src/views/KnowledgePagesView.vue#L8-L21)、L175-184；[methods.rs](../../core/src/gateway/methods.rs#L600-L602) `pages.*` | 若仍看不见：检查 [useNavigation.ts](../../webui/src/app/useNavigation.ts) 默认折叠分组 |
| P1-11 | 7 层记忆 + 经验（8 层） | 已做且验证过 | [layers.rs](../../core/src/memory/layers.rs#L180-L208)；[methods.rs](../../core/src/gateway/methods.rs#L2825-L2826)；[MemoryFloorsPopover.vue](../../webui/src/components/chat/MemoryFloorsPopover.vue#L29)、L184 | 无；补「关层后 prompt 不含该层」端到端 |
| P1-12 | 蜂群数量上限 | 已做且验证过 | [swarm.rs](../../core/src/mode/swarm.rs#L18)、L62、L86-117；[mode.rs](../../core/src/gateway/mode.rs#L196-L212) | 无；联动可视化归 P1-01 |
| P1-13 | `sandbox.path.list` / `onboarding.catalog` | 已做且验证过 | [methods.rs](../../core/src/gateway/methods.rs#L881-L887)；[WorkspaceEditorView.vue](../../webui/src/views/WorkspaceEditorView.vue#L134)；`onboarding.catalog` 由 [useSetupCatalog.ts](../../webui/src/composables/setup/useSetupCatalog.ts#L747) 调用 | 无；老包报错按 P1-17 查滞后 |
| P1-14 | `poker.start` | 已做且验证过 | [native.rs](../../core/src/gateway/native.rs#L65)；[methods.rs](../../core/src/gateway/methods.rs#L2723)；[protocol.rs](../../core/src/gateway/protocol.rs#L489)；[PokerView.vue](../../webui/src/views/PokerView.vue#L203) | 无；老包报错属构建滞后 |
| P1-15 | 「很多功能做了但没显示」 | 没做 | 本次 `audit-wiring.py`：`declared=493`、B `78→80`、C `7`（≈17.6%）；D_orphan=3（dev/recovery/workflow） | 按簇接线：tools.ledger.*、prompt.contract.report、memory.list 优先；接一个减一次基线 |
| P1-16 | 事件推送「发了没人看」 | 没做 | 同次 audit：G1 `memory_ref` 零构造；G2 `desktop_action_done/plan/review_done` 在 webui 非测试源零订阅 | 逐条：接发布/接订阅/删线名，三选一 |
| P1-17 | 已装版本仍是 8 月副本 | 没做 | #6 末条助手自述「用户现在装的 0.2.11 里仍然是8 月副本」；仓库无「已装 exe 时间/哈希 vs HEAD」对账产物 | 加 `scripts/check-installed-build.py`，不一致即报红 |
| P1-18 | 桌宠上线成助理 + QQ/WeCom | 做了一半 | 渠道真：[qq.py](../../pyengine/src/opensquilla/channels/qq.py)、[wecom.py](../../pyengine/src/opensquilla/channels/wecom.py) 且有 `test_qq_lifecycle/qq_reply_routing/wecom_websocket`；桌宠浮窗与侧聊天在，但无「助理模式」跨项目入口 | 浮窗加助理模式，复用 `agent.profile.auto` + 跨会话记忆 |

### P2（打磨，8 条）

| ID | 需求（短引文） | 状态 | 关键证据 | 最小改动 |
|---|---|---|---|---|
| P2-01 | 官网与 changelog 对账 | 做了一半 | `core/Cargo.toml:3` = 0.2.20；`check-version-sync.py` OK（15 处）；`CHANGELOG.md:279` 最新节仍是 0.2.19 | 补 `## [0.2.20]` 或回退版本，二选一 |
| P2-02 | 剑侠江湖水墨主题 | 做了一半 | [TextPart.vue](../../webui/src/components/chat/parts/TextPart.vue#L270-L272) 有 ink 排版；无整套主题皮肤清单/逐主题验收 | theme id 可枚举 + 设置页预览 + token 契约测试 |
| P2-03 | 游戏大厅/扑克/18 款小游戏 | 做了一半 | [PokerView.vue](../../webui/src/views/PokerView.vue) 完整；#3 记录 Mini Games 只做 4/5/2，其余延后 | 每游戏「开局/操作/结束/重开」四项真机签收 |
| P2-04 | 企业协同 SSH | 已做且验证过 | [SshCollabView.vue](../../webui/src/views/SshCollabView.vue)；[collab_session.rs](../../core/src/collab/collab_session.rs)；跨平台编译已在 0.2.19 修 | 无；「超越飞书」需另做时延/并发基准 |
| P2-05 | 1M 上下文 / 100% 缓存命中 | 做了一半 | `cache/semantic.rs`、`context/middle_truncate.rs`、`compact_state.rs` 在；无 1M/100% 的可复跑基准；ChatContextMeter 只展示 | 固定 turn 组，记录 `cache_read_tokens/total_tokens` 并设阈值；不做口头承诺 |
| P2-06 | 「破甲 / purge community」 | 没做 | 全仓 grep 无 purge/破甲实现；只有 [thinking.rs](../../core/src/model/thinking.rs) 的档位 | 先定义可验收行为（强制反例检查/极限思考），落可选开关+对照基准；不引入来路不明提示词 |
| P2-07 | 逆向蒸馏第三方工作台 | 做了一半 | `artifacts/reverse-competitive-analysis.md`(78KB)、`competitive-ui-design-notes-2026-11-01.md`、`docs/plans` 多份；代码只有零散借鉴，无「来源→落点→测试」映射 | 建蒸馏映射表，只登记已落地；未落地列 P2 |
| P2-08 | 正式版官网（模仿 doubao） | 做了一半 | [website/index.html](../../website/index.html) 有电影感首屏/开屏/广告位/一页纸；`data-ver=0.2.20`；无对照验收清单/移动端断点签收 | 官网验收 4 项（首屏 3s 可读、下载可达、390/768 无横滚、无 404 资产）逐项截图 |

> 注：上表 P2-01..P2-08 与 JSON 中同 ID；P1-01..P1-18 亦同。JSON 里 T-01..T-03 是 Trae 专条（T-01 记为 P0、T-02/T-03 记为 P1）。

### Trae 专条（3 条）

| ID | 事项 | 状态 | 证据 | 最小改动 |
|---|---|---|---|---|
| T-01 | Trae 逐字原文导出 | 没做（不可读） | 9.55 GB / 1.47 GB 两库头非 SQLite；`sqlite3` 两库 `file is not a database` | 不尝试解密；走产品内导出或用户手工导出 |
| T-02 | 记忆层补导出 | 已做 | 68 jsonl / 47 session；补出 32 个 → memory-only/：`trae-export-2026-11-02/memory-only`（本机工作记录，未随仓库发布） | 后续把用户手工逐字文件按同 sid 合并，memory 版做交叉校验 |
| T-03 | 桌面手动导出 | 没做（受阻） | `click` → `HRESULT 0x80070005`；Escape 急停；证据 desktop-20261102.png：`trae-export-2026-11-02/desktop-20261102.png`（本机工作记录，未随仓库发布） | 提权重试，或用户手工导出到 `inbox/` 后本仓解析 |

---

## 4. 最该先动的 5 条（建议顺序）

1. **P1-15 + P1-16**（≈17.6% 已实现 RPC 无界面入口 + 4 条事件死的）——这是「做了但没用、没显示」的总根，机械可复跑，接一条少一条。
2. **P0-02**（闲置时间是 `updatedAt` 冒充）——会话列表是用户每天第一眼看到的东西，服务端补 `idleSeconds` 即可，改动小、收益直观。
3. **P1-02**（辩论算法只在测试里）——`converge_debate` 已写好且有 3 条测试，接进 `team_run` 是低成本高质量；不接就等于「假实现」。
4. **P0-04 + P0-08**（干净 VM 安装复验）——0.2.18 装完打不开是已发生的事故；0.2.19 修了但没复验，必须把「安装→启动→自更新」跑成证据。
5. **P1-17**（已装版本仍可能是 8 月副本）——不做这条，前面所有修复用户都可能「看不见」，等于白改。

---

## 5. 方法与覆盖（可复跑）

- 逐份解析：`artifacts/trae-export-2026-11-02/_parse2.py` 产出 `u2/*.md`（用户轮次，带 L 行号）与 `prose/*.md`（助手正文分块）；
  `_reqs.py` 产出 `REQS.md`（去噪声的需求摘要）；`_claims_count.py` 统计助手宣称。
- Trae 探测：`_memory_export.py` 补导出 32 个记忆层会话；`PROBE-EVIDENCE.md` 记录头字节、sqlite 报错、UIPI 卡点。
- 接线审计：`python scripts/audit-wiring.py`（本次 **FAIL**，B 78→80；输出已写入 §0）。
- 版本对账：`python scripts/check-version-sync.py` → `OK — 15 处一致（0.2.20）`。
- 未做：`verify.sh --clean --all`（按边界「不跑长时间全量构建」，且有并发会话）；因此本清单**不声称门禁全绿**，
  只对每条给「代码/测试/命令」级证据。

---

## 6. 37 条逐条定性（2026-11-03 二次复核）

> 本轮以工作区真实代码为准（不采信文档自述），复跑命令：
> `python scripts/audit-wiring.py` → `AUDIT_NAME=wiring OK`（B=0 / C=0 / G1=0 / G2=0）；
> `python scripts/check-installed-build.py` → `installed-version PASS / registry-version FAIL`（exit 1）。
> 上一版 24 条「未修」中：**5 条已关闭、2 条转「安装会话验证中」**；当前仍未修 **17 条**。

### 6.1 当前仍未修（17 条）

| ID | 需求 | 缺什么 | 依据 |
|---|---|---|---|
| P0-05 | Bloom 子专家真的产出结果 | 只回填真实错误/超时文案，缺「成功产出」回归 | [subagent.rs L680-691](../../core/src/agent/subagent.rs#L680-L691)、[team.rs L332-341](../../core/src/agent/team.rs#L332-L341) |
| P0-01 | 离开会话页任务继续 | 缺切路由后的集成测试 | [App.vue L2069](../../webui/src/App.vue#L2069) / [L2428](../../webui/src/App.vue#L2428) / [L2467](../../webui/src/App.vue#L2467) |
| P0-07 | 对话页/侧栏页面商业级 | 缺「每页 12 项」可复跑签收产物 | `docs/qa` 无 2026-11-02 逐页签收报告；#6 仅有 6 页零散记录 |
| P1-01 | 右栏 tasks 轴真实编排 | tasks 仍是消息投影，未读 orchestrator step | [useChatSidebarPanels.ts L53-141](../../webui/src/composables/chat/useChatSidebarPanels.ts#L53-L141) |
| P1-03 | modlens 视觉插件 | webui 零调用；仅旧 Tauri 壳有 invoke | [vision.rs L8](../../core/src/gateway/vision.rs#L8)、[methods.rs L851](../../core/src/gateway/methods.rs#L851) |
| P1-04 | 关系图谱自动生成 | 仅手动静态扫描，不接历史/记忆 | [project_graph.rs L127-145](../../core/src/kb/project_graph.rs#L127-L145)；[GraphView.vue L69-107](../../webui/src/views/GraphView.vue#L69-L107) |
| P1-05 | 插件市场下载安装 | 按名安装只校验收录，不下载不落盘 | [market.rs L403-423](../../core/src/gateway/market.rs#L403-L423)；`market_plugin_items_are_all_declarative_only_today` |
| P1-06 | 用量实时 | 事件去抖 + 15s 轮询，非严格实时 | [useUsageData.ts L306-309](../../webui/src/composables/usage/useUsageData.ts#L306-L309) |
| P1-11 | 记忆楼层开关真的生效 | 假生效：只写配置，检索/prompt 不读 | [layers.rs L212-257](../../core/src/memory/layers.rs#L212-L257)；全仓只有本文件读 `cfg.memory.layers` |
| P1-18 | 桌宠=助理、QQ/WeCom | 渠道在，缺「助理模式」跨项目入口 | [qq.py](../../pyengine/src/opensquilla/channels/qq.py)、[wecom.py](../../pyengine/src/opensquilla/channels/wecom.py) |
| P2-01 | 官网 vs changelog | 版本 0.2.20，changelog 最新节 0.2.19 | `core/Cargo.toml:3`；[CHANGELOG.md L279](../../CHANGELOG.md#L279) |
| P2-02 | 水墨主题成套 | 只有 ink 排版，无主题清单/预览/契约测试 | [TextPart.vue L270-272](../../webui/src/components/chat/parts/TextPart.vue#L270-L272) |
| P2-03 | 游戏大厅 18 款 | 只做 4/5/2，其余延后；无逐游戏签收 | #3 U64 记录；[PokerView.vue](../../webui/src/views/PokerView.vue) 完整 |
| P2-06 | 破甲/purge community | 无实现；参照物不可考 | 全仓 grep 无 purge/破甲；仅有 [thinking.rs](../../core/src/model/thinking.rs) |
| P2-07 | 逆向蒸馏第三方工作台 | 只有研究文档，无「来源→落点→测试」映射 | `artifacts/reverse-competitive-analysis.md`、`docs/plans` |
| P2-08 | 正式版官网（模仿 doubao） | 无对照验收清单/移动端断点签收 | [website/index.html](../../website/index.html) |
| T-03 | 提权后桌面导出 | 本轮只恢复窗口，未执行提权助手；UAC 需用户点一次 | restore.log：`trae-export-2026-11-02/tools/restore.log`（本机工作记录，未随仓库发布）；`shots/20261102-201424-after-restore.png` |

### 6.2 本轮已由其他会话关闭 / 推进（7 条）

| ID | 会话/产物 | 复核结论 | 依据 |
|---|---|---|---|
| P0-02 | 接线会话 | **已关闭**：闲置秒数由服务端按「最后一条消息时间」计算；前端优先 `idleSeconds`，旧网关才回退 `updatedAt`；并有「never from updatedAt」用例 | [sessions.rs L138-174](../../core/src/gateway/sessions.rs#L138-L174)、[persistence/session.rs L642](../../core/src/persistence/session.rs#L642)、[useSessions.ts L385](../../webui/src/composables/useSessions.ts#L385)、[SidebarConversations.vue L160-172](../../webui/src/components/SidebarConversations.vue#L160-L172)、[rowTime.test.ts L146/L155](../../webui/src/components/SidebarConversations.rowTime.test.ts#L146) |
| P1-02 | 编排会话 | **已关闭**：生产链路 `orchestration::run` → `team::execute_team`（= `bridge::execute`）→ `maybe_decide` → `team/debate.rs` 内 `converge_debate`；默认 `enabled=false`，关闭时零模型调用、计划不变；无第二个未接调用点（`agent/team.rs:700` 只是纯函数定义） | [debate.rs L80-91](../../core/src/team/debate.rs#L80-L91)、[L606-615](../../core/src/team/debate.rs#L606-L615)、[L680](../../core/src/team/debate.rs#L680)、[bridge.rs L548-556](../../core/src/team/bridge.rs#L548-L556)、[orchestration/mod.rs L1227/L1241](../../core/src/orchestration/mod.rs#L1227)、[team_kernel_e2e.rs L755-968](../../core/src/tests/team_kernel_e2e.rs#L755-L968) |
| P1-15 | 入口对账会话 | **已关闭**：B/C 轴清零；`verify.sh` 已接 `check_wiring` | 本次 `audit-wiring.py`：declared=492、B=0、C=0；[verify.sh L405/L1164/L1214](../../scripts/verify.sh#L405) |
| P1-16 | 入口对账会话 | **已关闭**：G1/G2 清零 | 同次 audit：G1=0、G2=0 |
| P1-17 | 安装会话 | **撤单（原假设被推翻）**：不是 8 月副本，是**账实不一致**——exe 0.2.20（2026-11-02 18:56:57） vs 卸载项 0.2.19（uninstall.exe 2026-10-30） | `check-installed-build.py`：`installed-version PASS`、`registry-version FAIL`（exit 1） |
| P0-04 | 安装会话（验证中） | **不再判「缺证据」**：安装会话正在跑隔离安装与噪音复测 | [InstallerRunner.cs](../../installer/Marguerite.Setup/Services/InstallerRunner.cs) 23:42、[installer/build.ps1](../../installer/build.ps1) 23:43、[check-installed-build.py](../../scripts/check-installed-build.py) 19:44；尚无最终安装报告 |
| P0-08 | 安装会话（验证中） | **同上**：0.2.19/0.2.20 安装链路由安装会话在验 | [test_asyncio_connection_noise_filter.py](../../pyengine/tests/test_gateway/test_asyncio_connection_noise_filter.py) 21:41、`deliverables/ws-noise-2026-11-02/` 21:37；2 个 `marguerite-core` 进程 20:54/21:27 |

### 6.3 无法完成（2 条，不变）

| ID | 需求 | 外部条件 | 依据 |
|---|---|---|---|
| T-01 | Trae 逐字原文导出 | 库加密且不允许解密/镜像 | 9,549,312,000 B / 1,468,579,840 B；头 `32 51 11 A3…`；`sqlite3` 两库 `file is not a database`（PROBE-EVIDENCE.md：`trae-export-2026-11-02/PROBE-EVIDENCE.md`（本机工作记录，未随仓库发布）） |
| P2-05 | 「100% 缓存命中」「1M+ 上下文」原话指标 | 指标无定义、无基准；`1M` 取决于 provider 实际窗口 | `cache/semantic.rs`、`context/middle_truncate.rs` 在；无阈值断言；ChatContextMeter 只展示 |

### 6.4 已修（11 条，不变）

P0-03、P0-06、P1-07、P1-08、P1-09、P1-10、P1-12、P1-13、P1-14、P2-04、T-02
（逐条证据见上一版 §6.3，未发生变化，不再重复展开。）

## 7. 91 条不可对账项：主题归类

> 先纠正一个口径：**91 = 128 条可验收事项 − 37 条清单项**，是算术差，不等于「只有记忆层」。
> 13 份导出全部有用户原话；真正无原话的是 **32 个仅记忆层会话**（另见 T-02），它们是「会话」不是「要求」。
> 下面按主题分 91 条，并标「可由代码事实间接验证」或「永久不可验」。

| 主题 | 条数 | 可间接验证 | 永久不可验 | 说明 |
|---|---:|---:|---:|---|
| A 会话/任务生命周期与恢复 | 7 | 6 | 1 | 「离开页继续跑」可查订阅与测试；「跑得稳」不可验 |
| B 对话页 UI/输出呈现 | 13 | 10 | 3 | 组件/测试可查；「一塌糊涂/商业级/眼前一亮」不可验 |
| C 记忆/上下文/压缩/缓存/画像 | 11 | 9 | 2 | 存储与 RPC 可查；「100% 命中/极限思考」不可验 |
| D 智能体/专家/蜂群/编排/辩论/路由 | 13 | 11 | 2 | 编排/辩论/上限可查；「像人一样/不越辩越偏」效果不可验 |
| E 工具/技能/插件/渠道/MCP/电脑操控 | 12 | 10 | 2 | 注册表/适配器可查；「智能调用而非盲控」质量不可验 |
| F 知识库/RAG/关系图谱 | 6 | 5 | 1 | API 可查；「图谱质量」不可验 |
| G 打包/安装/更新/官网/发布 | 9 | 7 | 2 | 配置/脚本可查；「装完就能用/模仿 doubao」需真机与对照 |
| H 主题/桌宠/游戏/岛屿/协同 | 9 | 7 | 2 | 视图存在可查；「仙气飘飘/水墨艺术」审美不可验 |
| I 调研/逆向/蒸馏/文档 | 6 | 2 | 4 | 产物存在可查；结论质量与竞品真实性不可验 |
| J 流程性/管理性（全部做完/跑门禁/并行） | 5 | 1 | 4 | 门禁命令可复跑；「最高预期/全部做完」无定义 |
| **合计** | **91** | **68** | **23** | |

**永久不可验的 23 条，统一是三类**：
1. **主观质量词**（一塌糊涂/商业级/眼前一亮/仙气飘飘）——没有验收标准，只能转成逐页清单或对照截图后才可验。
2. **无界指标**（100% 缓存命中/1M+/极限思考/超越飞书）——没有测量口径，必须先定义阈值（如 `cache_read/total`）。
3. **不可得原文**（32 个记忆层会话的用户原话、Trae 逐字库）——加密且不允许解密，永久不可验；只能靠记忆摘要 + 代码事实交叉。

**可由代码事实间接验证的 68 条**，验证方式固定为三选一：
`RPC 声明 + 实现分派`（如 `pages.*`、`poker.*`）、`webui 非测试源调用点`（如 `modlens` 的反例）、
`测试名/命令输出`（如 `audit-wiring.py`、`check-version-sync.py`）。
