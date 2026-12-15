# MEM-KB 整合蓝图：让 SOP 思维体系真正用起来

> 本卷定义「思维体系 × 记忆系统 × 知识库 × Wiki × RAG」的接线方案。
> 依据：2026-12-15 对仓库的穷尽遍历 + [调研综述](research-synthesis.md)。
> 状态：设计定稿，代码接线按 §五 分阶段落地，落地前任何「已生效」声明都不成立。

## 一、现状全景（遍历结论，2026-12-15 实测）

### 1.1 已经真实存在并接线的资产

| 资产 | 位置 | 状态 |
|---|---|---|
| 每轮记忆召回自动注入 | `core/src/agent/runtime.rs` `build_model_messages`：`stable_prefix`（跨项目召回 top-3）+ `experience_hint` + `route_decision` + `intent_hint`，落 volatile 区不破 KV 前缀 | ✅ 已接线 |
| 只读记忆召回（分楼层开关） | `core/src/agent/role_context.rs` `readonly_recall`（cross_project 等四路带来源标记） | ✅ 已接线 |
| 记忆层 RPC 四入口 | `core/src/memory/gateway.rs`：`memory.sensory/short_term/long_term/recall.search` + `memory.layers.status` 七层审计 | ✅ 已接线 |
| 长期记忆（向量+SQLite） | `core/src/memory/long_term.rs`；`marguerite_ltm_gw.db` | ✅ 已接线（默认特征哈希 256 维，`semantic=false` 如实上报） |
| 真实语义嵌入 | `core/src/memory/embedding_real.rs`（fastembed MiniLM-L6-v2 384 维），feature `real-embed` | ⚠️ 默认**不编译** |
| 召回融合（claude-mem 风格） | `core/src/memory/recall.rs`：Project→KB BM25；User/Feedback/Auto→JSON `PersistentKV`；`MemoryBackend` trait | ✅ 已接线 |
| 知识库 BM25 | `core/src/kb/`：`kb.ingest`→`data_dir/kb/store.json`（首启以会话历史做种子），`kb_search` 工具 | ✅ 已接线 |
| 代码 Wiki 生成 | `core/src/kb/wiki.rs`（codeintel repo_map → 确定性 wiki 页，幂等清理） | ✅ 已接线 |
| 工具目录「记忆与知识」组 | `core/src/agent/tool_catalog.rs`：memory_save/search/list + kb_search/kb_ingest；`core/src/tools/builtin/memory_tools.rs`（`marguerite_experience.db` ExperienceLedger） | ✅ 已接线 |
| 能力卡与意图路由 | `core/src/agent/capability_cards.rs`（route()）+ `capability_bench.rs` 60 条离线基准 | ✅ 已接线 |
| 治理门 | `core/src/governance/`：critic（W1 盲审）/ blueprint（W2）/ intent_reading / live_counters（W4） | ✅ 已接线 |
| 7 层记忆引擎（Python 侧桥接） | `workbench/backend/marguerite_workbench/memory.py` → `core_bridge.CoreBridge`（物理桥接核心 store，同语义空间） | ✅ 已接线 |
| Blender 资产工厂 | `blender/asset_pipeline.py`（spec JSON→bpy→glTF/GLB→热加载；`--validate-only` CI 可跑） | ✅ 已接线（管线侧） |

### 1.2 藏得深、未接线或预留的资产（本轮遍历挖出）

| 资产 | 位置 | 状态 |
|---|---|---|
| omnipilot 决策层 | `omnipilot/decision/`（Choice/Noul/Score 契约、LetterLogitBackend prefill 概率、HeuristicBackend）、`omnipilot/knowledge/store.py`（抗幻觉闸门）、`omnipilot/agent/router.py`（heuristic/decision/hybrid 三级路由）、`omnipilot/train/`（10 任务族 + 在线增量 LoRA + 回放防遗忘）、`omnipilot/eval/decision_eval.py` | ⚠️ 接口为 Marguerite 消费**预留，未接线** |
| 主动求知回路 | `omnipilot/decision/active.py`：不确定→查记忆→检索→闸门校验→入库→再决策 | ⚠️ 未接线 |
| 工作台 LLM 实验台 | `workbench/backend/marguerite_workbench/llmlab/`（gelab 等）、`ttc.py`、`file_intel.py`、`agentloop.py` | ✅ 独立子项目已接线（自用） |
| 万物互联方案 | `next-gen-plan/`（prompts/、方案报告 HTML） | 📄 规划态 |
| 第三方适配 | `third_party/`：computer_use / deepseek-auto-evolving-harness / harness / external（DetectorScope、Code2Video 适配器，feature gated） | ⚠️ 部分 feature 关闭 |
| MCP | `mcp/activation` | ⚠️ 极薄，未展开 |

### 1.3 结论：缺的不是「记忆/KB 本体」，而是「闭环的五处接线」

记忆与 KB 基础设施已存在且真实落盘；**缺的是把 272 条 SOP（程序性记忆）接入既有记忆回路、让知识/教训自动进出、以及三个生产域的过程知识**。

## 二、七大缺口

1. **SOP 不进自动注入回路**：每轮自动注入只有跨项目记忆召回（top-3）与经验提示；SOP/知识靠模型自觉调 `kb_search`/`use_skill` —— 自觉不可靠。
2. **域过程知识缺失**：后端/前端/长视频/3D 四个生产域没有程序性记忆包（本卷补齐 m13–m16，见 [索引](sop-index.md)）。
3. **巩固不自动**：`memory_save` 靠模型自觉；无「任务结束→教训提取→入库」钩子（调研：巩固从不自动是业界通病，必须显式钩子）。
4. **检索配方未统一**：KB 只有 BM25；长期记忆向量默认特征哈希（real-embed 不默认编译）；无 RRF 混合与按需重排 —— 三路检索各走各的。
5. **分块口径未定**：kb_ingest 以会话历史为种子，未定义「文档库按标题层级分块」的固定口径（调研：标题分块在嵌入侧最优）。
6. **决策层未接线**：omnipilot 的 Choice/Noul/Score 契约与三级路由闲置，M04 决策 SOP 没有机械载体。
7. **效果无度量**：没有「用了 SOP 前后」的对照基准 —— 「实打实」无法证明。

## 三、整合方案：五条接线

> 接线顺序与既有架构同构：只读注入统一走 `role_context.rs` 的楼层开关模式；
> 写入只走既有治理入口（`memory_save` / recall `remember`），不新开旁路。

### 接线 1 · SOP 程序性记忆通道（补缺口 1/2）

- 落点：`docs/agents/mind/`（本体系入仓后）+ 触发词索引 `sop-index.md` 的「触发信号」列。
- 机制：扩展 `core/src/agent/role_context.rs` 的只读召回楼层，新增 `sop` 层 ——
  按 `intent_reading` 意图 + 关键词对触发信号列做确定性匹配，命中 top-2 条 SOP
  的「步骤+判据」注入 dynamic 区（同 `stable_prefix` 后置 volatile 位置，不破 KV 前缀）。
- 判定：无命中时静默（零 token 成本）；命中时注入 ≤ 400 字；楼层开关可关。

### 接线 2 · 知识通道与分块口径（补缺口 4/5）

- 落点：`core/src/kb/gateway.rs` 的 `kb.ingest` 扩源：`docs/agents/mind/*.md`、
  `docs/`、`code-wiki/`；分块口径固定为「按标题层级切，块头带标题路径」。
- 机制：SOP 四段式天然带标题路径（`### SOP-MXX-NN 名称`），无需 LLM 写语境说明；
  与调研结论（标题分块在嵌入侧最优、语境说明在 BM25 侧有效）对齐 ——
  标题路径同时喂 BM25 与向量，等于低成本双赢。
- 判定：`kb_search` 命中块必须带 `来源文件 + 标题路径 + 行区间`，无出处不返回。

### 接线 3 · 混合检索 + 按需重排（补缺口 4）

- 落点：新增统一检索门面（如 `core/src/memory/retrieval.rs`）：BM25（kb）+ 向量
  （long_term，real-embed 开启时语义、否则特征哈希并标注）→ RRF 融合 → top-k。
- 重排策略（对齐产线实测）：默认**不开**；当「召回对但排序差」（用 60 条
  capability_bench 同款离线夹具量化）时，再开 LLM 重排 top-50（代价 +1.2s 量级）。
- 判定：每次检索输出标注通道（bm25/vector/hybrid）与语义性（semantic=true/false），
  禁止把特征哈希冒充语义检索（沿用 `vector.rs` 的诚实边界）。

### 接线 4 · 巩固闭环（补缺口 3）

- 落点：任务终态（verify 门禁结束 / 会话收尾）挂教训提取钩子：
  ① 提取「本任务犯了什么错、下次怎么做」；② 走 `memory_save` 入 ExperienceLedger；
  ③ 命中「用户偏好类」事实时走 recall `remember` 入 User 类；④ 复用性动作模板
  候选进 KB（人工确认后）。
- 判定：每轮任务结束必须有巩固记录或显式「无新教训」；记入 `memory.layers.status` 可审计。

### 接线 5 · 决策层接线（补缺口 6）

- 落点：`omnipilot/agent/router.py` 三级路由（heuristic/decision/hybrid）接入
  `core/src/agent/multi_strategy.rs` 的模型角色选择；M04 决策 SOP 的「判据」字段
  与 omnipilot `Choice/Noul/Score` 契约对齐（Noul=不确定→走 active.py 主动求知）。
- 判定：决策可信度低于阈值时自动回退 heuristic —— 弱模型/弱信号不硬决策。

## 四、度量方案（「实打实」的机械载体）

每域一个离线基准（对齐 `capability_bench.rs` 60 条口径），**前后对照**：

| 域 | 基准夹具 | 指标 | 目标 |
|---|---|---|---|
| 后端（m13） | 10 个任务规格（EARS 式） | 首轮交付对规格的合规率、独立验证拦截缺陷数 | 规格合规 ≥ 90% |
| 前端（m14） | 10 个页面规格（tokens+栅格+组件绑定） | 渲染回读截图 QA 通过率、token 违例数 | 零 token 违例 |
| 长视频（m15） | 5 组分镜规格（含连续性断言） | 跨镜连续性检查通过率、单镜重生成次数 | 重生成 ≤ 1 次/镜 |
| 3D（m16） | 5 份资产/场景 spec | spec 校验拦截率、渲染-评审循环收敛轮数 | 收敛 ≤ 3 轮 |
| 检索（接线 3） | 60 条问答对（含 SOP 触发句） | top-k 命中率、排序质量 | 对照配方开关 |

基线记录：接线前先跑一轮记录基线数字，接线后同一夹具复测 —— 无对照数字不提效声明。

## 五、落地顺序

1. **P1（内容层，零代码风险）**：本体系入仓 `docs/agents/mind/`（m01–m16 + 本卷 + 综述 + 索引）；跑 doc 门禁 + 全量 `--clean --all`。
2. **P2（接线 1+2）**：SOP 触发词注入 + kb_ingest 扩源分块；补离线基准（capability_bench 口径）。
3. **P3（接线 3+4）**：统一检索门面 + 巩固钩子；跑度量基准取前后对照数字。
4. **P4（接线 5）**：omnipilot 决策层接线（依赖决策侧评测台全绿）。

每阶段完成判据 = 该阶段接线对应的测试/基准全绿 + 全量门禁无新增 FAIL。

## 六、边界声明（不覆盖清单）

- 不覆盖：模型参数训练/微调（omnipilot train 侧只是接线预留）、外部视频/3D 云服务的账号与配额、prompt 注入防御（既有 spotlight 层负责）、多租户权限（server 层负责）。
- 本卷是设计蓝图：**在 P1–P4 落地并全量门禁全绿之前，「已生效/已闭环」一律不成立**；当前成立的事实仅限「272 条 SOP 落盘且机械校验通过」。
