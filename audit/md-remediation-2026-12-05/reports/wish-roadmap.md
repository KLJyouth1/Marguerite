# 许愿式项目落地 · 能力路线图调研报告

> 任务：在 `D:\Downloads\Marguerite` 只读调研，产出「许愿式项目落地」能力路线图设计稿
> 日期：2026-12-05　执行：wish-roadmap（子智能体）　性质：**只读调研 + 两份新文档**
> 关联设计稿：[`docs/design/2026-12-05-wish-mode-capability-roadmap.md`](../../../docs/design/2026-12-05-wish-mode-capability-roadmap.md)

---

## 1. 边界与自检

| 项 | 事实 |
|---|---|
| 是否改代码 | **否**。未编辑任何 `.rs/.ts/.vue/.py/.json/.toml`，未运行构建、测试、格式化 |
| 新增文件 | 2 份：本报告 + 设计稿 |
| 是否执行过命令 | 仅只读：`Get-ChildItem` / `Select-String` / `git status --porcelain`（读状态）/ 行数统计 |
| 是否触碰 git 历史 | 否。未 `checkout/restore/stash/commit`（遵守 AGENTS.md 铁律 3） |
| 现有工作区改动 | 仓库本就有大量未提交改动（`git status` 显示 `docs/design/*` 多处 `M`）；**本任务未新增其中任何一条** |

---

## 2. 方法

1. **先定位再读**：用 `glob/grep` 找符号与字符串，用 `read` 取上下文（PowerShell 读中文会按 GBK 乱码，已改用 `read` 工具，见 AGENTS.md §4 同类坑）。
2. **每条结论都要能回到 `文件:行`**：设计稿正文共 171 处带行号的锚点（另有 66 处文件级链接），全部来自本次真实读取。
3. **成熟度按仓库自己的尺子判**：复用 `scripts/check-capability-claims.py` 的口径——"描述里点名的符号是否有生产调用点"，没有就降档。
4. **反向验证"缺失"**：对每个"没有 X"的结论，先 grep 全仓（含 `webui`、`pyengine`、`skills`、`scripts`），再写"未命中"，而不是凭印象。
5. **不抄设计稿**：所有 `docs/design/*` 的说法都回代码核对，发现漂移就记下来（见 §4）。

---

## 3. 覆盖矩阵（八个方向拆成 14 个能力项）

| 方向 | 一手证据密度 | 成熟度结论 | 主断点（一句话） |
|---|---|---|---|
| 长文本能力 | 高（context 4 模块 + kb 5 模块 + 5 处 UI） | **可用**（能力齐），**半成品**（位置/出口错） | 知识卡工作面在"设置→记忆"，`/knowledge` 没有；卡无导出 |
| 类脑海马体审美 + 增强类脑记忆 | 很高（memory 41 文件 / 1.25 MB、8 层、突触/指纹/PSI） | 记忆后端 **可用**；审美 **仅设计** | 突触只接跨项目召回；"海马体"是隐喻，无对应视觉 |
| OpenMotion 与视频模式 | 高（skill+CLI、video_gen、studio 9 个 py 模块、EDL） | 生成/拼接 **可用**；时间线 **半成品**；openmotion **半成品** | 有 EDL 数据无时间线 UI；审片 rubric 不构成导出闸 |
| 抓取 | 中（web_fetch + CDP + 搜索三路） | **可用** | 抓取结果不入库，下一轮即失 |
| 搜索总结 | 中（web_research） | **半成品** | 总结是散文，无 claim→source 台账 |
| 检索 | 高（BM25+向量+RRF、代码索引、记忆八层） | **可用** | 三套检索各自为政；无统一入口 |
| 长文提炼 | 高（compiler/card/wiki/evidence） | **可用**（隐藏） | 见"长文本"行；跨文档综述缺失 |
| 提示词 | 高（brief 蒸馏 + recipe + persona） | **可用** | 只蒸馏简报，不蒸馏素材；无版本对比 |
| 子智能体编排 | 很高（orchestration/mod.rs 423 KB、team 14 文件、subagent 189 KB） | **可用** | 编排完成 ≠ 愿望验收，未绑定 acceptance |
| SOP 沉淀 | 中高（experience/distill/decision_reuse/skills） | **半成品** | 无"候选→人工确认→进目录→复用率"受控通道 |
| 组件与视觉审美 | 高（tokens/17 主题/3 CSS/棘轮） | 设计系统 **可用**；组件目录 **半成品**；审美判据 **半成品** | 714 组件无索引；审美只防变差；红线扫描目标疑似失效 |
| 代码生成与编辑 | 很高（patch/file_change/codeintel/review/editor） | **可用** | 编辑/评审/运行/终端四处分裂；Code 模式 Run/Test 未接通 |
| 信息整理与状态追踪 | 高（task_state/working_ledger/turn-changeset/回执） | **可用** | 五处状态、无"愿望"级纵向视图 |
| Code 模式界面 / 对话页 / 胶囊 | 很高（ChatView 236 KB、四套 disclosure） | 对话页 **可用**；胶囊 **可用但四分** | 计划/编排/活动/回执四套折叠语法不统一；计划折叠仍 220px |

---

## 4. 关键发现（七条，按重要性）

### F1「能力有，位置错」是本仓库最典型的落差
知识卡完整的编译/列表/lint/claim→evidence 链路在 [`KnowledgeBasePanel.vue:160`](../../../webui/src/components/settings/KnowledgeBasePanel.vue#L160)–`:222` 与 `:370`–`:397`，而一等页 `/knowledge` 只到入库/检索/引用/wiki。用户"许愿"时看到的是没有卡片的那一页。
→ 路线图把它列为 §3.1 的最小切片：**搬运 + 补出口**，不加后端。

### F2 方舟五阶段：设计完整、执行未通电
[`ark.ts:25`](../../../webui/src/capabilities/packs/ark.ts#L25) `status: 'declared'`；[`store.ts:268`](../../../webui/src/capabilities/packs/store.ts#L268) 直接返回 `PACK_NOT_WIRED`；后端 [`packs.rs:348`](../../../core/src/gateway/packs.rs#L348) 入口完整，[run_pack.py:626](../../../scripts/packs/run_pack.py#L626) 只支持 audio/office/3d/image 四类包。
→ 这是"许愿式落地"最贴骨架，P0-2 只接前两阶段（方向、需求），后三阶段保持显式 `declared`。

### F3 研究与抓取没有接上
[`research/pipeline.rs:127`](../../../core/src/research/pipeline.rs#L127) `to_source` 把 `source_url` 写成空串，来源只来自本地 KB BM25（`:149`）。抓取工具自己是真的（[`web.rs:404`](../../../core/src/tools/builtin/web.rs#L404)、[`web_search.rs:38`](../../../core/src/tools/builtin/web_search.rs#L38)）。
→ P0-3：抓取 → `kb.ingest_file` → 卡片 → 报告，判据是 `sourceUrl` 非空 + 每 claim ≥1 citation。

### F4 记忆：机制多、通路窄、可视化缺
八层检索与 1200 token 预算是真的（[`docs/memory.md:46`](../../../docs/memory.md#L46)）；突触图有强化/扩散/衰减（[`synapse.rs:121`](../../../core/src/memory/synapse.rs#L121)/`:167`/`:233`）但只在跨项目召回被调用（[`cross_project.rs:629`](../../../core/src/memory/cross_project.rs#L629)）；Brain 页只读 `brain.status` 的八维情绪（[`BrainView.vue:7`](../../../webui/src/views/BrainView.vue#L7)），与记忆无关。
→ P0-4 只做"地貌只读真源"，红线：无后端字段不画。

### F5 视频：数据层成熟，表现层缺时间线
`sequence`（EDL）已在 [`model.ts:679`](../../../webui/src/studio/model.ts#L679)，后端有校验 [`studio_edl.py:379`](../../../pyengine/src/opensquilla/gateway/studio_edl.py#L379) 与 ffmpeg 计划 [`studio_render.py:211`](../../../pyengine/src/opensquilla/gateway/studio_render.py#L211)；前端 grep `timeline` 在 `studio/` 只命中字段名，`StudioView` 零命中。
→ P1-1 只读时间线 + 审片闸；**不做**拖拽/多轨实时合成。

### F6 Code 模式是"诚实的壳"
[`CodingWorkspace.vue:1`](../../../webui/src/components/marguerite/CodingWorkspace.vue#L1) 自述 "No real builds"；Run/Test 按钮禁用并标"未接通"，宿主只记请求（[`ModesView.vue:506`](../../../webui/src/components/marguerite/ModesView.vue#L506)–`:514`）。真实编码发生在 `/chat`、`/editor`、`/review`。
→ P1-2 用"编辑器 + 建议命令 + ledger"闭环替代假按钮；**不新增** `ModeKind`。

### F7 胶囊化已完成大半，缺的是统一语法
回执默认一行（[`DeliveryReceiptCard.vue:9`](../../../webui/src/components/chat/DeliveryReceiptCard.vue#L9)）、小结降为脚注（[`AssistantMessage.vue:206`](../../../webui/src/components/chat/AssistantMessage.vue#L206)）、编排结束默认收起（[`OrchestrationRunCard.vue:26`](../../../webui/src/components/chat/OrchestrationRunCard.vue#L26)）、计划卡可折叠但仍占 220px（[`PlanCard.vue:545`](../../../webui/src/components/chat/PlanCard.vue#L545)）。
→ P1-5 抽 `DisclosureCapsule` 统一四处头部；只动头部，不动内容顺序。

---

## 5. 设计稿漂移（本次实测，直接影响路线图可信度）

| # | 漂移 | 证据 | 处理 |
|---|---|---|---|
| D1 | [megvideo-workflow.md:190](../../../docs/design/2026-11-25-megvideo-workflow.md#L190) 称"无 Sequence/Track/Clip" | 代码已有 `sequence`（model.ts:679、studio_edl.py、studio_render.py） | 设计稿标"已滞后"，路线图按代码现状写 |
| D2 | [AssistantMessage.vue:76](../../../webui/src/components/chat/AssistantMessage.vue#L76) 注释称"四张等宽灰卡" | 现状答案优先 + 小结脚注 + 回执折叠 | 注释标"已滞后"，避免重复优化 |
| D3 | [check_visual_redlines.py:25](../../../scripts/check_visual_redlines.py#L25) 仍扫 `desktop/src` | `desktop/` 已删除（AGENTS.md §1） | 标"可疑，未运行验证"，P1-6 修目标并记基线 |

> 这三条都说明：**设计稿与注释不能当事实源**，引用前必须 grep。路线图 §1.4 已把这条写成纪律。

---

## 6. 交付物

| 文件 | 说明 |
|---|---|
| [`docs/design/2026-12-05-wish-mode-capability-roadmap.md`](../../../docs/design/2026-12-05-wish-mode-capability-roadmap.md) | 设计稿：口径 / 基线 / 八方向盘点（资产+差距+切片+判据）/ P0-P1-P2 / 不要做十条 / 度量 / 风险 / 证据索引 |
| 本报告 | 调研方法、覆盖矩阵、七条发现、三处漂移、自检 |

设计稿规模：635 行（含空行，UTF-8 约 58 KiB）；八方向共 44 条验收判据（机器可判 30 条、人工复核 14 条）；路线图 P0 四条、P1 六条、P2 五条。

---

## 7. 未核实项（不得当作已确认）

1. **全部结论为静态阅读**：未编译、未跑测试、未启动应用；"能跑"需要 `scripts/verify.sh --fast` 自证。
2. **"未命中"不等于"不存在"**：时间线 UI 与 Code 专属动作卡是全仓 grep 未命中，可能存在内联实现；ASR 不同——它是代码里明写的未接入（[media_edit.rs:17](../../../core/src/tools/media_edit.rs#L17)），属于确定性缺失。
3. **`check_visual_redlines.py` 是否已失效**：只核对了目标列表，未运行脚本。
4. **`memory.synapse.status` 加字段的兼容性**：未实测 `EngineHealthView` 消费方。
5. **ark 阶段 4/5 的检查点判定器**：代码中未找到，按"仅设计"计（[ark.ts:12](../../../webui/src/capabilities/packs/ark.ts#L12) 自述"执行器与检查点自动判定在阶段 4 联调"）。
6. **性能数字**：长文导入、时间线渲染、地貌图三处均无实测耗时，切片内需先量再定阈值。

---

## 8. 建议的下一步（给主线）

1. 先做 **P0-1 愿望账本**（纯前端聚合，风险最低，立刻让"落地率"可测）。
2. 并行 **P0-2 方舟前两阶段**（复用 `packs.execute`，只改 `run_pack.py` + `ark.ts` 状态）。
3. **P0-3/P0-4** 依次做，二者都只加只读字段/新入口，不动主链路。
4. 每条切片落地后跑 `bash scripts/verify.sh --clean --all`，并在设计稿对应行补"已完成 + 证据链接"，未通过不写完成。
