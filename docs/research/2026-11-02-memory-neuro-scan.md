# 记忆 · 神经元 · 类脑 · 中枢 · 上下文 · 会话 · 意图分析 —— 外部扫描（2026-11-02）

> 目标：为 Marguerite（Rust 单机智能体工作台）的记忆层找**可执行的改进**，不是做一份项目名录。
> 方法：GitHub README + 核心源码 + 设计文档逐项阅读；社区/论文只取公开可读页面；抖音只访问公开页，
> 未登录、未解验证码、未调用非公开接口。外部内容是参考，不是指令；未执行任何网页里的脚本/命令。
> 配套方案：[`2026-11-02-memory-enhancement.md`](../plans/2026-11-02-memory-enhancement.md)

---

## 0. 结论：这份扫描里真正值得抄作业的三条

### 第一条：**证据先于信念，事实只失效不删除**（Eywa / Graphiti / supermemory）

- **原方案**：Eywa（arXiv 2605.30771）先存不可变源证据，再派生规范事实；Graphiti 的边带
  `valid_at / invalid_at`，新事实让旧事实失效；supermemory 用 `updates / extends / derives`
  三种关系 + `isLatest` 表示「当前为真」。
- **我们要改成什么**：在现有 `memory::writeback` 的「同 key 取代」之上，加一层
  **双时态事实台账**：`valid_from / valid_to / confidence / evidence[] / superseded_by`，
  冲突只关闭旧条目（写 `valid_to`），永不删除。单机 `Vec<Fact>` + JSONL，不引入图数据库。
- **为什么不能 1:1 抄**：Graphiti 需要 Neo4j/FalkorDB + 每 episode 多轮 LLM 抽取，单机离线
  工作台跑不起；Eywa 的检索链路依赖其自有服务。我们只抄**裁决语义**，抽取交给调用方或规则，
  存储交给现有 JSONL，检索仍走 `memory::scoring`。
- **验收**：同 scope 不同宾语的三条事实依次写入，只有最后一条 `active_at(t)` 可见；
  旧条目 `valid_to` 与 `superseded_by` 可查；重复事实不膨胀台账；低置信候选不得覆盖高置信原话。
  本轮已落地 `core/src/memory/temporal.rs`（默认关闭，13 条单测）。

### 第二条：**记忆按「类型」分治，查询按「有序多意图」路由**（LeanMem / DoorDash / Memobase）

- **原方案**：LeanMem（arXiv 2608.03463）把历史拆成 profile / event / record 三类，维护时只更新
  事件类，推理时按 query 动态选类型和预算；DoorDash（SIGIR 2026）输出**有序多意图集合**，
  再用确定性消歧层裁决，而不是单标签赢者通吃；Memobase 用 BufferZone 攒批 flush 控制写放大。
- **我们要改成什么**：新增**记忆检索意图**（不是任务意图）→ 检索计划（top_k / 字符预算 /
  取哪几层）；新增 **L1→L2 投影**，只从 user 消息抽 profile/event/record 候选，带来源下标与理由。
- **为什么不能 1:1 抄**：LeanMem 用 LLM 做分段巩固，我们离线单机不能每轮烧一次调用；DoorDash 的
  多意图靠目录实体检索 + agentic 网页搜索 grounding，我们没有那套商业目录。我们抄**结构**
  （多意图 + 确定性消歧 + 类型分治），不抄它的模型与检索基础设施。
- **验收**：同一句「上次那个修复为什么失败」同时命中 Recall + Debug，计划取两者并集预算；
  「记住以后都用中文」优先 Profile，不被 TaskAction 吞掉；闲聊轮 top_k=0，库里有记忆也不注入；
  投影只收 user 消息，问句/寒暄/无具体标记的泛句不产生候选。本轮已落地
  `core/src/memory/retrieval_intent.rs`（接线到 `inject::recall`，默认关闭，13 条单测）与
  `core/src/memory/projection.rs`（15 条单测）。

### 第三条：**上下文是虚拟内存，不是存储**（Letta / MemGPT）

- **原方案**：Letta 把核心块常驻 system prompt，其余全部落盘为 recall/archival，
  `ContextWindowOverview` 明确区分 `core_memory / num_archival_memory / num_recall_memory /
  external_memory_summary / memory_filesystem`；需要时由 agent 用工具换入换出，外部记忆只给元数据摘要。
- **我们要改成什么**（P1，不在本轮首批）：给 `memory::cross_project` 的事实库加一个
  **常驻核心块**（用户画像 / 长期约定 / 项目铁律，硬字符预算），其余记忆只注入
  「标题 + 类型 + 时间 + 一行摘要 + 取回入口」，正文按需取。
- **为什么不能 1:1 抄**：Letta 的核心块依赖模型可靠地调用记忆工具编辑块；小模型/离线模型工具
  调用不稳，块会漂移。我们的做法是**核心块只读**（由投影+闸门写入），模型只能读不能改，
  避免「模型把自己写坏」；编辑入口留给用户与确定性投影。
- **验收**：同一会话连续 20 轮后，system prompt 里核心块字节数不超过预算；外部记忆注入行
  只含元数据，不含正文；用户能在设置页看到「哪些条目在核心块、为什么在」。

---

## 1. 可获取性与读的边界（先把「没读到」说清楚）

| 来源 | 状态 | 说明 |
|---|---|---|
| GitHub | **已读 20 / 部分已读 2（不计入 20）/ 仅名录 2（未读，不作结论）** | 每项均要求 README + ≥1 核心源码文件；部分已读见 §2.2，仅名录见 §2.3 |
| Hacker News | **已获取** | Algolia 公开检索 API + 帖子页；分数标注为「Algolia 索引值」 |
| Reddit | **部分获取** | 直连 `reddit.com` / `old.reddit.com` 空响应；改用镜像 `redditpp.com`，计数为镜像可见值 |
| arXiv | **已获取** | `arxiv.org/abs/*` 可读；官方 API 先 Rate exceeded 后空响应，改为检索定位 ID 再抓 abs 页 |
| 知乎 | **不可得** | 搜索页只回页脚「举报中心」，反爬 + 登录 + JS 渲染；未绕过 |
| V2EX | **部分获取** | `v2ex.com/t/<id>` 可读；`/search` 空响应 |
| 抖音 | **部分获取（评论正文 0 条）** | 12 条视频记录可读（9 条原页 + 3 条索引），评论区由 JS 异步加载，未调用非公开接口；详见 §8 |

> 口径提醒：star 数与 `pushed_at` 均为 2026-11-02 抓取值；HN 同一条帖在 Algolia 与帖子页
> 可能显示不同分数（本环境实测 273/67 vs 1 分/5 分钟前），所以分数只作热度参考，不作事实断言。

---

## 2. 清单：Top 20 已读项目

### 2.1 已读（README + 核心源码/设计文档）

| # | 项目 | ★ | 最近提交 | 读到的证据（文件 / 函数 / 类） | 一句话机制 |
|---|---|---|---|---|---|
| 1 | [Letta](https://github.com/letta-ai/letta) | 25,291 | 2026-10-18 | `archive/letta/schemas/memory.py`、`ContextWindowOverview`、letta-code README | 上下文当虚拟内存：核心块常驻，其余落盘，工具换入换出 |
| 2 | [mem0](https://github.com/mem0ai/mem0) | 36,607 | 2025-07-11 | `mem0/memory/main.py`、`mem0/utils/scoring.py::score_and_rank` | ADD-only 抽事实进向量库；语义+BM25+实体加性融合 |
| 3 | [Graphiti](https://github.com/getzep/graphiti) | 20,375 | 2025-11-21 | `graphiti_core/graphiti.py::Graphiti.__init__`、`AddEpisodeResults` | 双时态知识图；新事实失效旧事实，边带 valid/invalid |
| 4 | [Cognee](https://github.com/topoteretes/cognee) | 32,990 | 2026-11-01 | `cognee/api/v1/recall/recall.py::recall`、`ResponseGraphEntry` | remember/recall/improve/forget 四动词，文本/代码/会话分路 |
| 5 | [A-MEM](https://github.com/agiresearch/A-mem) | 1,211 | 2025-12-12 | `agentic_memory/memory_system.py::MemoryNote`、`process_memory` | Zettelkasten 原子笔记，LLM 自建链接并演化邻近记忆 |
| 6 | [MemOS](https://github.com/MemTensor/MemOS) | 12,044 | 2026-10-21 | `src/memos/mem_os/core.py::MOSCore.chat/_build_system_prompt` | 记忆当 OS：MemCube + 异步调度器 + 文本/激活/参数三平面 |
| 7 | [HippoRAG](https://github.com/OSU-NLP-Group/HippoRAG) | 4,083 | 2026-10-06 | `src/hipporag/HippoRAG.py::retrieve_knn`、`OpenIE` | 仿海马体：短语图 + 查询实体链接 + Personalized PageRank |
| 8 | [LangMem](https://github.com/langchain-ai/langmem) | 1,736 | 2026-10-28 | `src/langmem/knowledge/extraction.py::MemoryState`、`SummarizeThread` | 记忆读写做成工具/后台管理器，复用 LangGraph BaseStore |
| 9 | [memU](https://github.com/NevaMind-AI/memU) | 14,592 | 2026-10-31 | `src/memu/vector.py::cosine_topk`、README「服务端零 LLM」 | 记忆存成人可读 Markdown 技能，agent 自己蒸馏，注入 ≤5 条 |
| 10 | [GraphRAG](https://github.com/microsoft/graphrag) | 36,435 | 2026-10-20 | `packages/graphrag/.../global_search/search.py::GlobalSearch` | 实体图 + 社区报告，全局问题 map-reduce 摘要 |
| 11 | [Generative Agents](https://github.com/joonspk-research/generative_agents) | 22,291 | 2024-08-05 | `persona/memory_structures/associative_memory.py`、`retrieve.py::new_retrieve` | 记忆流 + 新近/重要/相关三因子打分（`gw=[0.5,3,2]`） |
| 12 | [MemoryOS](https://github.com/BAI-LAB/MemoryOS) | 1,615 | 2026-07-07 | `memoryos-pypi/memoryos.py::Memoryos.add_memory`、`compute_segment_heat` | 短期/中期/长期三层 + 热度换页 + 画像/知识更新 |
| 13 | [Memori](https://github.com/MemoriLabs/Memori) | 17,288 | 2026-10-03 | `core/src/lib.rs`（Rust 核心）、`WorkerRuntime`、`StorageBridge` | 插在执行层：工具轨迹也是记忆；本地嵌入 + dense+BM25 重排 |
| 14 | [LightRAG](https://github.com/HKUDS/LightRAG) | 24,119 | 2025-11-22 | `lightrag/operate.py`、`BaseGraphStorage`、`QueryParam` | 图+向量双索引，低层实体/高层主题双层检索 |
| 15 | [basic-memory](https://github.com/basicmachines-co/basic-memory) | 4,342 | 2026-10-24 | `src/basic_memory/services/search_service.py::SearchService` | Markdown 是唯一事实源，SQLite 只是可重建索引，wikilink 成图 |
| 16 | [MIRIX](https://github.com/Mirix-AI/MIRIX) | 3,456 | 2026-10-28 | `mirix/agent/agent.py::plan_tool_calls`、`MAX_RETRIEVAL_LIMIT_IN_SYSTEM` | 每种记忆配专职 agent，meta agent 编排；auto_dream 合并冲突 |
| 17 | [Honcho](https://github.com/plastic-labs/honcho) | 7,882 | 2026-11-01 | `src/deriver/deriver.py::process_representation_tasks_batch`、`src/dialectic/core.py::DialecticAgent` | Peer 统一实体；按 (observer, observed) 维护视角化画像 |
| 18 | [Memobase](https://github.com/memodb-io/memobase) | 2,939 | 2026-01-11 | `controllers/buffer.py::flush_buffer_by_ids`、`modal/chat/{entry_summary,extract,merge_yolo}.py` | BufferZone 攒批 flush；主链固定 3 次 LLM 出 profile + event gist |
| 19 | [supermemory](https://github.com/supermemoryai/supermemory) | 31,497 | 2026-11-02 | `packages/tools/src/tools-shared.ts::getProfileWithSearch`、`apps/docs/concepts/graph-memory.mdx`（**本体引擎闭源**，见 §3.19） | 单一天然本体：memories + updates/extends/derives；profile static/dynamic/buckets |
| 20 | [Soar](https://github.com/SoarGroup/Soar) | 451 | 2026-10-30 | `working_memory_activation.cpp::wma_sum_history`、`preference.cpp::make_preference`、`ebc.cpp` | WME 图 + preference 决策 + WMA `log(Σt^-d)` + EBC chunking |

### 2.2 部分已读（README 读到，核心实现未读或截断）

| 项目 | ★ / 最近提交 | 读到了什么 | 为什么没读完 |
|---|---|---|---|
| [OpenCog AtomSpace](https://github.com/opencog/atomspace) | 未取元数据 | README（元图 KR + 模式匹配 + 图重写） | C++ 实现体积大，只作认知架构参照 |
| [ACT-R](https://github.com/asmaloney/ACT-R) | 15 / 2023-03-23 | README、`core-modules/declarative-memory.lisp` 前 286 行、官方 Unit 4 教程 | `WebFetch` 单文件 15.6 KB 截断，未读到 `base-level-activation` 函数体；公式来自教程 |

### 2.3 未读 / 仅名录（不作结论，不计入 20）

| 项目 | 状态 | 原因 |
|---|---|---|
| `affaan-m/ECC`（★294,911）、`ruvnet/ruflo`（★80,560） | 仅搜索命中元数据 | 未抓 README 与源码，描述里的 memory/harness 不能当结论 |
| Soar / ACT-R 之外的认知架构（如 Clarion、Sigma） | 未检索 | 本轮预算优先给「能被 agent 记忆直接复用」的项目 |

### 2.4 读的标准与筛选理由

- **已读**必须同时满足：仓库主页可访问；README 成功抓取；至少一个核心源码文件读到**函数/类名**；
  有设计文档能抓就抓。只看到 README 的不算已读。
- **相关度排序**：单机/离线可运行 > 有可复用裁决/检索逻辑 > 有源码 > 纯论文。
  因此把 Letta、mem0、memU、basic-memory 排前；把 GraphRAG（维护模式）、Generative Agents（停更）
  只作对照。
- **成本**：只做了公开页面抓取，没有 clone、没有安装、没有跑 benchmark。所有性能数字都是
  **作者自报**，文中标注来源。

---

## 3. 逐项深读（机制 / 数据流 / 成本 / 规模 / 失败模式）

> 数据流统一按「写入 → 压缩 → 检索 → 注入」四段写；没有的环节写「无」。

### 3.1 Letta（MemGPT）

- **机制**：上下文 = 虚拟内存。核心块常驻 system prompt，recall/archival 落盘，agent 用工具换页。
- **数据流**：写入每条消息进 recall，块编辑受 `CORE_MEMORY_BLOCK_CHAR_LIMIT` 硬截断；压缩用
  summarization + sleep-time/dream 离线重构；检索按 `ContextWindowOverview` 分区；注入只给外部记忆
  **元数据摘要**，正文按需工具取。
- **成本/延迟**：每步可能多次工具调用；dreaming 是额外后台 LLM 批量。**规模**：单用户长生命周期 agent；
  服务侧 Postgres + 向量库。**失败**：模型自改块导致漂移/污染；小模型工具调用不稳时记忆不更新；
  `archive` 与 `main` 双轨导致文档错位（本次就踩到）。
- **证据**：`archive/letta/schemas/memory.py`、`ContextWindowOverview` 字段族。

### 3.2 mem0

- **机制**：一次 LLM 调用把对话抽成事实条目，ADD-only 追加；检索端三路加性融合。
- **数据流**：写入 `extract_entities*` + 嵌入 + `_IDENTITY_KEYS` scope；压缩不做摘要；
  检索向量 top-N → `threshold` 先卡语义 → `score_and_rank(semantic, bm25, entity_boost)`，
  `combined=(semantic+bm25+entity_boost)/max_possible`，`ENTITY_BOOST_WEIGHT=0.5`；注入由调用方拼 top-k。
- **成本/延迟**：写入 1 次 LLM；检索自报 6.7–7.0K tokens、p50 0.88–1.09s。**规模**：多租户 SaaS。
- **失败**：ADD-only 累积近义重复；`threshold` 先卡语义淘汰「关键词精确但语义弱」；
  无关系结构，多跳/时序弱；托管版与 OSS 指标不可比。
- **证据**：`mem0/utils/scoring.py::score_and_rank`、`normalize_bm25`、`ENTITY_BOOST_WEIGHT`。

### 3.3 Graphiti（Zep）

- **机制**：双时态上下文图；事实被新事实**失效**而不是删除。
- **数据流**：`EpisodicNode` → `extract_nodes/edges`（LLM）→ `resolve_extracted_nodes/edges` →
  `EntityNode/EntityEdge`；`build_communities` 生成社区摘要；检索三套 recipe（余弦+BM25+图 BFS→RRF/MMR→cross-encoder）；
  注入按 token 预算拼边/节点/社区。
- **成本/延迟**：写入极重（每 episode 多轮 LLM + 实体消解）；并发靠 `semaphore_gather`。
- **规模**：企业级知识图（Neo4j/FalkorDB/Neptune），万级 episode 以上要调 `max_coroutines`。
- **失败**：抽取+消解贵；实体消解误合并（一堆 `dedupe_helpers` 补丁）；长 saga 摘要截断早期细节；图库运维重。
- **证据**：`graphiti_core/graphiti.py::Graphiti.__init__`、`AddEpisodeResults`、`SAGA_SUMMARY_MAX_EPISODE_CHARS`。

### 3.4 Cognee

- **机制**：`remember / recall / improve / forget` 四动词；文本/代码/会话分 ingestion 路径，落地「图+向量+摘要」。
- **数据流**：chunk → LLM 或本地 GLiNER 抽实体关系 → 图库+向量库；代码走 symbol/dependency 图；
  会话另存 `SessionQAEntry`；`improve` 把会话沉淀为长期图；`recall(auto_route=True)` 先路由 `SearchType`。
- **成本**：无 LLM key 也能跑（小模型 CPU）；有 key 走 LLM。**规模**：公司级知识库；1.0 起单 Postgres 可跑（官方标 demo 级）。
- **失败**：抽象层多、1074 open issues；自动路由选错策略时召回骤降；本地小模型抽取精度不足；图/向量双写一致性窗口。
- **证据**：`cognee/api/v1/recall/recall.py::recall`、`ResponseGraphEntry/ResponseCodeEntry/ResponseSessionContextEntry`。

### 3.5 A-MEM

- **机制**：Zettelkasten 原子笔记 + LLM 自主建链；新增时让 LLM 决定是否演化邻近记忆。
- **数据流**：`MemoryNote(content, keywords, links, retrieval_count, timestamp, last_accessed, context, evolution_history, category, tags)`；
  `analyze_content` 抽 keywords/context/tags；`process_memory` 返回 strengthen/update_neighbor；检索 Chroma top-k + links 邻居。
- **成本**：每条记忆 2+ 次 LLM；`consolidate_memories` O(n) 全量重嵌入。**规模**：研究/中小个人 agent。
- **失败**：链式演化易过度连接；全量重建写放大；无时间衰减/冲突消解；检索只有一次向量 top-k。
- **证据**：`MemoryNote` 字段、`AgenticMemorySystem.analyze_content/add_note/consolidate_memories`。

### 3.6 MemOS

- **机制**：记忆当操作系统的可管理资源；`MemCube` 内容+溯源+版本，可组合/迁移/融合；三平面（文本/激活/参数）。
- **数据流**：`MemReader` 解析 → `MemScheduler` 异步 `ADD_TASK/ANSWER_TASK/QUERY_TASK`；
  reorganizer 后台重构；检索 `text_mem.search`（FTS5+向量），激活记忆把 KV-cache 当 `past_key_values`；
  注入 `_build_system_prompt` 编号列记忆。
- **成本/延迟**：异步调度降低在线延迟；自报 token -72% / 35.24%（两个口径，未第三方复现）。
- **规模**：多用户+多知识库；自托管需 Neo4j+Qdrant。**失败**：组件重；激活记忆仅 HF 后端；
  调度器关闭退化同步；指标自报。
- **证据**：`MOSCore.chat/_build_system_prompt/_validate_cube_access`、`MemCube`、`ScheduleMessageItem`。

### 3.7 HippoRAG

- **机制**：仿海马体索引：OpenIE 三元组短语图；查询实体链接后跑 Personalized PageRank 找概念邻居。
- **数据流**：chunk → OpenIE NER+三元组 → 段落/实体节点 + 同义边；无摘要；
  检索 query 实体识别 → `retrieve_knn` 种子 → PPR → 可选 `DSPyFilter`；注入 top 段落。
- **成本**：离线索引重（每 chunk 一次 OpenIE）；在线便宜（一次链接+PPR+生成）。
- **规模**：多跳问答知识库；索引与模型绑定（`index_manifest.json` 记录 endpoint/model/normalization，不匹配拒绝加载）。
- **失败**：换模型/endpoint 必须重建；OpenIE 抽错污染图；实体链接失败则 PPR 无种子；只服务文档记忆，不是会话记忆。
- **证据**：`HippoRAG.__init__/_validate_or_create_index_manifest`、`OpenIE`、`retrieve_knn`。

### 3.8 LangMem

- **机制**：记忆读写做成 agent 工具（热路径）或后台管理器（冷路径），存储复用 LangGraph `BaseStore` namespace。
- **数据流**：`create_manage_memory_tool` 让模型决定存什么；冷路径 `create_memory_store_manager` 用
  `trustcall.create_extractor` 按 pydantic schema 做增量 patch；`SummarizeThread` 摘要；检索 `create_search_memory_tool` 向量索引。
- **成本**：热路径每次工具调用=一次 LLM 决策；冷路径批处理省但延迟到下一轮。
- **规模**：已在 LangGraph 上的应用；dev 级。**失败**：完全依赖模型自觉；无图；与 LangGraph 强耦合；冲突交给 LLM patch 可能静默覆盖。
- **证据**：`extraction.py` 的 `MemoryState`、`ExtractMemory`、`trustcall.create_extractor`。

### 3.9 memU

- **机制**：个人记忆存成人可读 Markdown wiki；agent 自己蒸馏「可复用技能」；服务端零 LLM。
- **数据流**：host adapter 扫会话日志（`~/.codex/sessions/**/*.jsonl` 等）→ `prepare` 切 job →
  agent 读旧技能后 不动/patch/新建 → `commit_results` 落 Markdown → 嵌入 name+description；
  `progressive_retrieve` → `cosine_topk` 返回 ≤5 hits；注入 patch 宿主 `AGENTS.md`/`CLAUDE.md`/`SOUL.md`。
- **成本**：只有嵌入开销。**规模**：单机/单用户跨 agent；SQLite 暴力余弦，Postgres pgvector。
- **失败**：依赖宿主目录结构与 instruction 文件可写；检索质量取决于 agent 写的 Markdown；万级片段线性变慢。
- **证据**：`src/memu/vector.py::cosine_topk`、README「MemoryService 不做 LLM 调用」「≤5 hits」。

### 3.10 GraphRAG（微软，维护模式）

- **机制**：语料压成实体-关系图 + Leiden 社区报告；全局问题在社区报告上 map-reduce。
- **数据流**：chunk → LLM 抽 entity/relationship → 图 → 社区聚类 → 每社区 report；
  检索 `GlobalSearch` 对每份 report map → `map_responses` → reduce；注入 map+reduce 上下文。
- **成本**：README 明确警告 indexing 可能非常昂贵；社区报告 O(社区数) 次 LLM。
- **规模**：静态语料、一次建库多次查询；增量弱。**失败**：**项目已 maintenance mode，不再接新功能 PR**；全量重建贵；全局答案偏综述；社区参数敏感。
- **证据**：`GlobalSearch`、`GlobalSearchResult`、`MAP_SYSTEM_PROMPT/REDUCE_SYSTEM_PROMPT/NO_DATA_ANSWER`。

### 3.11 Generative Agents

- **机制**：记忆流 + 三因子检索：`recency_decay^i`、`poignancy`、`cos_sim`，
  `master = 0.5*recency + 3*relevance + 2*importance`（代码 `gw=[0.5,3,2]`）。
- **数据流**：`ConceptNode` 入流，维护关键词倒排；`thought.depth` 形成反思树；
  检索 O(n) 全量扫描；注入 planning 上下文。
- **成本**：每节点 1 次 poignancy LLM + 1 次 embedding；检索线性扫描。**规模**：几十 agent、每 agent 数千节点。
- **失败**：规模一上来就崩；衰减与权重是手调魔数；关键词倒排同义/跨语言失效；无冲突消解。
- **证据**：`associative_memory.py::add_event/add_thought`、`retrieve.py::extract_recency/extract_importance/extract_relevance/new_retrieve`。

### 3.12 MemoryOS

- **机制**：短期对话窗口 / 中期按页+热度 / 长期画像+知识；热度超阈值把中期换页进长期。
- **数据流**：`add_memory` → `ShortTermMemory(10)` → 满则 `MidTermMemory(2000)` + `compute_segment_heat`；
  `_trigger_profile_and_knowledge_update_if_needed`（`H_PROFILE_UPDATE_THRESHOLD=5.0`）→ 长期（100）；
  检索画像+相关页+语义；注入系统提示。
- **成本**：每轮 1 次 LLM 生成；画像/知识更新是阈值触发批量。**规模**：个人助理长对话；本地 JSON+向量库。
- **失败**：热度公式启发式、阈值敏感；画像更新滞后；只评 LoCoMo；目录结构与 README 不完全一致（踩过一次 404）。
- **证据**：`Memoryos.__init__` 四个 capacity、`add_memory/get_response`、`H_PROFILE_UPDATE_THRESHOLD`。

### 3.13 Memori（Rust 核心）

- **机制**：插在 agent 执行层而非对话层——工具调用/执行轨迹也是记忆；Rust 引擎 + 宿主数据库。
- **数据流**：`EngineOrchestrator` 提交 `PostprocessJob/AugmentationJob` 到有界 worker 池；
  `run_advanced_augmentation` 转语义三元组 + 实体/事实嵌入；检索 `RetrievalRequest` 同步
  dense cosine + BM25 re-rank；`RankedFact` 交宿主拼 prompt。
- **成本**：本地 `fastembed` ONNX 零 API；写异步、读同步。**规模**：企业既有数据栈（VPC/on-prem）。
- **失败**：依赖宿主实现 `StorageBridge`；异步后处理有滞后窗口（需 `flush`）；license 非标准；三元组化丢叙事细节。
- **证据**：`core/src/lib.rs` 模块注释、`WorkerRuntime`、`StorageBridge`。

### 3.14 LightRAG

- **机制**：图+向量双索引，低层实体/关系关键词 + 高层主题，两路结果与原文 chunk 融合。
- **数据流**：chunk（4 种策略）→ LLM 抽实体/关系 → Graph/Vector/KV 三存储抽象；增量插入带去重；
  `atruncate_list_by_token_size` 按预算裁剪；查询 `QueryParam` 组装 keywords + 向量召回 + reranker。
- **成本**：每 chunk 一次抽取；比 GraphRAG 轻（无社区报告）。**规模**：万级 chunk 单机可跑；大规模建议 Neo4j/OpenSearch。
- **失败**：图质量依赖抽取模型；增量删除后重建不完整留脏边；双层关键词靠 LLM；默认 0.0.0.0 + 无鉴权（README 安全提示）。
- **证据**：`lightrag/operate.py`、`BaseGraphStorage/BaseKVStorage/BaseVectorStorage`、`PROMPTS`。

### 3.15 basic-memory

- **机制**：Markdown 是唯一事实源，SQLite 只是可重建索引；wikilink 成图；AI 通过 MCP 读写笔记。
- **数据流**：note 落 `.md` → 解析 `Entity(note/entity/observation/relation)` → `SearchIndexRow`；
  无自动摘要；检索 `SearchRetrievalMode`（关键词/向量/混合）+ `TemporalFilter` + `ProjectScope`；
  MCP 返回结果给 agent。
- **成本**：嵌入可选；索引与文件可能不同步，需 refresh。**规模**：单机个人/团队知识库（Obsidian 兼容）。
- **失败**：文件与索引漂移（代码专门处理 race/缺行）；**AGPL-3.0 商用传染性风险**；依赖人工维护结构；无衰减/冲突消解。
- **证据**：`search_service.py::SearchService`、`SearchRetrievalMode`、`TemporalFilter`、`MAX_CONTENT_STEMS_SIZE=6000`。

### 3.16 MIRIX

- **机制**：每种记忆配一个专职 agent（Core/Episodic/Semantic/Procedural/Resource/Knowledge Vault），meta agent 编排；架构脱胎于 Letta。
- **数据流**：`client.add(user_id, messages, session_id)` 支持 `role="tool"` 与 `tool_calls`；
  各 memory agent 落 Postgres（BM25+pgvector）；`POST /memory/auto_dream` 合并重复、消解过期/冲突；
  检索 `retrieve_with_conversation(messages, limit=5)`；注入 `plan_tool_calls` 规划记忆工具。
- **成本**：每轮可能多 agent + 多工具链；auto_dream 是显式批量。**规模**：桌面个人助理（含屏幕采集）。
- **失败**：基础设施重（DB 迁移手工 psql 8 条）；多 agent 易超步数；屏幕采集隐私/存储压力；继承 Letta 块漂移。
- **证据**：`mirix/agent/agent.py`、`MAX_RETRIEVAL_LIMIT_IN_SYSTEM`、auto_dream 模式表。

### 3.17 Honcho

- **机制**：Peer 统一实体；按 `(observer, observed)` 维护视角化画像；Deriver 抽 explicit/deductive，
  Dreamer 周期做 inductive/contradiction + peer card；DialecticAgent 带工具检索后作答。
- **数据流**：消息落 Postgres + 队列；`process_representation_tasks_batch` 一批消息**只发一次 LLM**，
  结论按 observers 逐个 `save_representation`（统计 exact/semantic dup）；摘要默认每 20 条短/每 60 条长；
  检索 `levels=["explicit"]` 与 `["deductive","inductive","contradiction"]` 两路；注入 `session.context().to_openai()`。
- **成本**：写入异步，刚写入不立刻可读（README 建议用 representation 端点低延迟读）。**规模**：多用户/多 agent 共享工作区。
- **失败**：AGPL-3.0；异步滞后；observer 模型增加 scope 复杂度。
- **证据**：`src/deriver/deriver.py`、`src/dialectic/core.py`、`docs/v3/.../representation.mdx`。

### 3.18 Memobase

- **机制**：不做每条消息即时写记忆；按用户维护 BufferZone，攒够 token 或后台触发 flush；
  一次 flush 走「整批摘要 → 抽主题事实 → 批量合并」，出 profile + event gist。
- **数据流**：`insert_blob_to_buffer` → `detect_buffer_full_or_not`（token 阈值）→
  `flush_buffer_by_ids`（idle→processing→done）→ `entry_chat_summary` →
  `extract_topics` → `merge_yolo`（**一次** LLM 批量 UPDATE/APPEND/ABORT）→ profile；
  event `append_user_event` 按 `-` 开头的行取 gist；检索 event gist 近 21 天 + cosine 0.2。
- **成本**：主链固定 **3 次 LLM**（摘要/抽主题/合并），旁路 event tag 可选 1 次。**规模**：陪伴/教育/客服「记住这个用户」。
- **失败**：profile 合并按 topic 路由，topic 配置错会丢事实；flush 并发有 FIXME（靠 status+Redis lock）；默认删 blob，原始对话不可回溯。
- **证据**：`controllers/buffer.py`、`modal/chat/{__init__,entry_summary,extract,merge_yolo}.py`、`event_gist.py`。

### 3.19 supermemory

- **机制**：单一天然本体：memories 是原子事实，事实之间只靠 `updates/extends/derives` 三种关系；
  文档 chunk 只做 RAG grounding；profile 从同一批 memories 抽 static/dynamic/buckets。
- **数据流**：document pipeline（queued→extracting→chunking→embedding→indexing→done）+
  **dreaming**（默认 dynamic 分组后抽记忆；instant 单文档立即进图）；`getProfileWithSearch` 并行
  `client.profile` 与 `client.search`；`deduplicateMemories` 按 static > dynamic > searchResults 去重；
  `mode==="query"` 只注入 search，不注入 profile（避免「有但没注入」被误判重复）。
- **成本**：托管 Cloudflare+Postgres；也可单二进制本地跑（含 Ollama 离线）。**规模**：个人工具到产品级 API。
- **失败**：**本体引擎闭源**（文档原文「custom learning model and a graph database built internally」），
  只有 SDK/文档级可参考；`containerTag` 隔离靠调用方自觉；指标厂商自报。
- **证据**：`packages/tools/src/tools-shared.ts`、`packages/lib/similarity.ts`、`apps/docs/concepts/{graph-memory,user-profiles,buckets}.mdx`。

### 3.20 Soar（认知架构参照）

- **机制**：工作记忆是 WME 图（`id ^attr value`）；规则产生 preference（acceptable/better/worse），
  decider 每周期选一个候选；WMA 用 `Σ num_references * pow(cycle_diff, -0.5)` 再 `log` 得激活，
  低于阈值可遗忘；EBC 把 impasse 解决过程编译成 chunk。
- **数据流**：WME 图 → preference 汇总 → 决策 → 新 chunk 写规则库；WMA 历史窗口做衰减激活。
- **成本**：符号匹配，非 LLM；50ms 决策目标。**规模**：认知架构，不是 LLM 记忆库。
- **失败**：WME 图与自然语言 embedding 没有桥；preference 需要符号化候选，不能直接套开放文本记忆。
- **证据**：`working_memory_activation.cpp::wma_sum_history/wma_calculate_decay_activation`、
  `preference.cpp::make_preference`、`ebc.cpp::Explanation_Based_Chunker`。

### 3.21 ACT-R（部分已读）

- **机制**：`A_i = B_i + context + noise`；`B_i = log(Σ t_j^-d)`，`d≈0.5`；检索取匹配 chunk 中
  激活最高且超过 `:rt` 者；检索延迟 `F * e^{-A}`。
- **可迁移**：`B_i` 是与 query 无关的 recency/frequency 先验，可作记忆排序的第二路加分，
  或作最低门槛；但 noise/threshold 是认知建模参数，不能当业务阈值。
- **证据**：`core-modules/declarative-memory.lisp` 头部（`base-level-activation` 函数名、
  `:rt=-0.5`、`:bll` 参数）+ 官方 Unit 4 教程。**函数体未读到**（抓取截断），按部分已读。

---

## 4. 归类总结

### 4.1 记忆分层

外部项目几乎都收敛到三层：**工作/情节/语义（画像）**。差别在层间转换：

| 路线 | 代表 | 转换触发 |
|---|---|---|
| 容量+热度换页 | MemoryOS | 短期满 10 → 中期 2000；热度 > 5.0 → 长期 100 |
| 类型分治 | LeanMem、Memobase | profile/event/record 各自维护；event 只更新时间线 |
| 核心块+外部页 | Letta | 块预算满 → archival；sleep-time 重构 |
| 原子笔记 + 链接 | A-MEM、basic-memory | 新笔记触发邻居演化 / wikilink |
| 时间图 | Graphiti、supermemory | 新事实失效旧事实（valid_to / isLatest） |

Marguerite 已有 **8 层楼层**（`memory/layers.rs`：sensory / short_term / long_term / recall /
cross_project / behavior / tiered / experience），但**层间投影规则是缺的**：L1 会话消息 → L2 稳定画像
没有显式路径（只有 `writeback` 的「够长/显式记住」单闸门）。这是本轮 P0-3 补的空白。

### 4.2 压缩策略

| 策略 | 代表 | 成本 | 失真风险 |
|---|---|---|---|
| 抽取式 Observation（确定性） | claude-mem 蒸馏；Marguerite `memory/compact.rs` | 极低（无 LLM） | 丢叙事细节 |
| LLM 整批摘要 | Memobase `entry_chat_summary` | 1 次/批 | 摘要错则下游全错 |
| 社区/主题摘要 | GraphRAG、Graphiti | O(社区数) LLM | 早期细节被压掉 |
| 文档即压缩（Markdown 技能） | memU、basic-memory | 仅嵌入 | 依赖 agent 写作质量 |
| 分层容量淘汰 | MemoryOS、Marguerite `tiered` | 极低 | 阈值敏感 |
| 不压缩，靠检索筛 | mem0、HippoRAG | 存储涨 | 重复/陈旧累积 |

**共识**：压缩粒度（「多久巩固一次」）和「留什么」同样重要——LycheeMemory 证明批量分段巩固
比每轮 LLM 巩固省 86% 构建 token，精度不降。

### 4.3 检索与注入

- **混合检索是默认**：mem0 语义+BM25+实体；Memori dense+BM25；LightRAG 图+向量；Marguerite `kb/hybrid.rs`
  已是 BM25+向量+RRF。
- **图检索只在多跳硬需求时划算**：HippoRAG/Graphiti/LightRAG 的在线检索不贵，贵在**离线建图**；
  GraphRAG 已进维护模式，且全量重建成本被官方明确警告。
- **注入策略从「top-k 正文」转向「元数据 + 按需取回」**：Letta 只给外部记忆摘要；memU 只给 ≤5 条
  hit + instruction patch；supermemory 在 query 模式只注入 search、不注入 profile。
- **反例**：Generative Agents 的 O(n) 全量扫描 + `gw` 魔数、A-MEM 的 O(n) 重建，都是「看着优雅、跑起来贵」。

### 4.4 遗忘与冲突消解

| 机制 | 代表 | 做法 |
|---|---|---|
| 双时态失效 | Graphiti、supermemory | `valid_at/invalid_at`、`isLatest`；不删除 |
| 分层降级 | Marguerite `promote.rs` | 保留度 < 0.15 只降一层，绝不删除 |
| 同 key 取代 | Marguerite `writeback.rs` | 旧记录 `superseded_by`，检索只回最新 |
| 冲突调和 | Honcho `contradiction`、MIRIX `auto_dream` | 显式 contradiction 类型 / 周期合并 |
| 衰减激活 | Soar、ACT-R、Marguerite `synapse.rs` | `log(Σt^-d)` / 6h 乘 0.9 / 7 天半衰期 |
| 噪声过滤 | supermemory | 时间到期 + 矛盾 + 噪声 |

**关键共识（HN/Reddit 反复出现）**：相似度检索**挡不住**「当时找错方向/后来被证伪」的记忆——
它们在语义上仍然高度相关。必须靠时间有效性、证据状态、显式退役解决，而不是调阈值。

### 4.5 意图分析

- **任务意图**（解释/修复/构建/检索）用规则分类器足够：COLM 2026 论文显示训练式在难分场景占优，
  但**无训练方法对混合意图与对抗提示更鲁棒**；工程上先用规则 + 确定性消歧，难分场景再上监督信号。
- **检索意图**是另一层：LeanMem 按 query 选记忆类型与预算；DoorDash 输出有序多意图 + 确定性消歧层，
  长尾 +13.0pp，覆盖 95%+ 日搜索曝光。**这层在 Marguerite 完全缺失**——现有 `crate::intent` 只做任务类型。
- **不要**让 LLM 自由发挥来决定「取哪些记忆」：成本高、不可复现、出错难归因。

### 4.6 会话生命周期

| 阶段 | 外部做法 | 代表 |
|---|---|---|
| 创建 | session 绑定 workspace/peer | Honcho、Letta |
| 写入 | 同步落消息 + 异步派生 | Honcho、Memobase |
| 压缩 | 阈值/空闲 flush；短/长摘要 | Memobase、Honcho |
| 收尾 | 结束蒸馏为长期记忆 / 归档 | Cognee `improve`、MIRIX `auto_dream` |
| 过期 | TTL / 降级 / 失效 | supermemory、Marguerite `promote` |
| 恢复 | snapshot + summary + 最近窗口 | Marguerite `persistence/session.rs` |

Marguerite 已有 sessions 表（summary/state/message_count/tokens/project）、消息行、
pending thinking、tool activity；**缺**「会话结束时的蒸馏/归档策略」与「跨会话画像更新」。
目前 `short_term` 只存 SessionSummary，不会把「用户三次说喜欢深色主题」升级成一条画像。

### 4.7 类脑 / 中枢式调度

- **真类脑**（Soar/ACT-R/OpenCog）提供的是**激活方程与决策仲裁**，不是 LLM 记忆库：
  `B_i=log(Σt^-d)`、preference 解析、EBC chunking。可直接借的是**打分先验**（recency/frequency），
  不是整套符号架构。
- **参数级记忆**（MEMIT→LoRA）在 HN 有自报案例，但自报第 14 条事实崩到 0.57、RLHF 对齐税 37%，
  且无同行评审。**本轮明确不采用**。
- **中枢式调度**（MemOS/MIRIX）本质是「异步 worker + 多记忆 agent 编排」。对单机工作台，
  先做**一个**调度器（写队列 + 批量 flush），不要一上来多 agent。

### 4.8 横向对比表（按记忆环节）

| 环节 | 代表做法 | 代表项目 | 代价 | 对 Marguerite 的适配度 |
|---|---|---|---|---|
| 写入 | ADD-only 抽事实 | mem0 | 便宜，累积重复 | 中（需去重） |
| 写入 | OpenIE 三元组+图 | HippoRAG/Graphiti/LightRAG | 贵（每 chunk/episode 多轮 LLM） | 低（离线单机） |
| 写入 | agent 自主决定 | Letta/LangMem/memU/A-MEM | 依赖模型自觉 | 中（只读核心块更稳） |
| 写入 | 批量 buffer flush | Memobase | 固定 3 次 LLM | **高**（写放大可控） |
| 压缩 | 分层容量+热度 | MemoryOS | 阈值敏感 | 高（已有 tiered 骨架） |
| 压缩 | 社区/主题摘要 | GraphRAG/Graphiti | 全量重建贵 | 低（维护模式） |
| 压缩 | Markdown 即记忆 | memU/basic-memory | 需维护纪律 | **高**（可审计） |
| 检索 | 语义+BM25+实体融合 | mem0 | 权重需调 | **高**（已有 hybrid 骨架） |
| 检索 | 图游走/PPR | HippoRAG/Graphiti | 依赖图质量 | 中（P1 轻量图） |
| 检索 | 三因子打分 | Generative Agents | O(n) 全扫 | 低（只借公式） |
| 注入 | 核心块常驻+外部摘要 | Letta | 需工具纪律 | **高**（P1） |
| 注入 | ≤5 hit + instruction patch | memU | 依赖宿主可写 | 中 |

---

## 5. Marguerite 现状对照（有 / 没有 / 我们更好 / 它更好）

> 判据只看代码，不看宣传。路径均为本仓相对路径。

| 能力 | 现状 | 判断 |
|---|---|---|
| 多层记忆 | `memory/layers.rs` 8 层开关，`ResolvedLayers::from_config` 真按开关裁剪 | **有**；「关掉的层连检索都不做」比多数项目更严谨 |
| 短期记忆 | `memory/short_term.rs` SQLite FTS5 跨会话 | **有** |
| 长期向量 | `memory/long_term.rs` + `embedding.rs`；默认 LocalHash | **有**，但 `scoring::LOCAL_HASH_IS_SEMANTIC=false`——默认后端不承载真语义，这是**诚实空白** |
| 混合检索 | `kb/hybrid.rs` BM25+向量+RRF；`kb/fusion.rs` | **有**；`kb` 是知识库，不是会话记忆 |
| 记忆打分 | `memory/scoring.rs` 词面优先、相对截断、零重合闸 | **我们更好**：有 `recall_probe` 常驻回归与实测依据，避免绝对阈值饿死 |
| 写入闸门 | `memory/promote.rs` 准入/退场/同 key 取代；`writeback.rs` 唯一写入口，JSONL | **有**，且「降级不删除」符合最佳实践 |
| 遗忘曲线 | `promote::retention = importance * 0.5^(age/7d)`；`synapse` 6h ×0.9 | **有**，但只作用于写回/突触，不作用于 `long_term::search` |
| 冲突消解 | 同 key `superseded_by`；无跨谓语双时态 | **没有**（本轮 P0-2 补） |
| 联想图 | `memory/synapse.rs` Hebbian 共现 + 扩散激活 + 衰减 | **有**；不是实体关系图，不能多跳语义推理 |
| 实体图/GraphRAG | `core/src/e/recall.rs` 只有 `KeywordRecall`（Jaccard）接口;`kb` 无图 | **没有**（P1 轻量图） |
| L1→L2 投影 | 无显式规则；`writeback` 单闸门 + `short_term` 摘要 | **没有**（本轮 P0-3 补） |
| 会话生命周期 | `persistence/session.rs` sessions/messages/summary/state/tool_activity；`context/session.rs` 压缩台账+快照 | **有**；缺收尾蒸馏/归档 |
| 上下文压缩 | `context/compaction_policy.rs` 触发点/保留预算；`middle_truncate`、`compact_state` | **有**；compaction_policy 默认关闭（env），尚无生产接线点 |
| 上下文压力 | `context/pressure.rs` 四档 + 与侧车口径对齐 | **有** |
| 工具输出留底 | `context/spool.rs` 指纹落盘 + 取回工具 | **我们更好**：多数项目没有这一层 |
| 意图分析（任务） | `intent/classifier.rs` 8+ 类型；接线在 `agent/runtime.rs`、`router`、`plan` | **有** |
| 意图分析（记忆检索） | 无；`agent/tool_schema.rs::is_direct_answer_request` 只影响提示，不决定记忆预算 | **没有**（本轮 P0-1 补） |
| 核心块常驻 | 无；`gateway/chat.rs::memory_stable_prefix` 是五路召回拼接 | **没有**（P1） |
| 写入节流 | 每条消息 `inject::remember` → `writeback::remember_fact`；无 buffer flush | **没有**（P1） |
| observer/observed scope | scope 是 project/session，不是「谁观察谁」 | **没有**（P1） |
| 多用户结构性隔离 | 单机单用户；跨项目层按 project 字段 | **不适用**（P2 多 agent 时再做） |
| 记忆可删/可溯源 | `writeback` JSONL 留 `superseded_by`；`sessions.export`；无记忆删除 UI | **部分有**（P1 补 UI/隔离） |

**「它更好」的四处**：Letta 的核心块（token 经济性）、Graphiti 的双时态（跨谓语失效）、
LeanMem 的类型分治（维护成本）、DoorDash 的多意图（长尾覆盖）。

---

## 6. 我们自己的全景图（先成体系，再补强）

### 6.1 总图：记忆—上下文—意图

```text
用户输入 / 工具事件 / 会话结束
        │
        ▼
┌────────────────────────────── 意图层（每轮一次，纯规则） ──────────────────────────────┐
│  任务意图 crate::intent::Classifier（Explain/Fix/Build/Search…）→ 工具面 / 计划          │
│  检索意图 memory::retrieval_intent（Correction/Preference/Decision/Recall/Debug/...）    │
│        → RetrievalPlan { top_k, char_budget, 取哪几层, 理由 }                            │
└──────────────────────────────────────────────────────────────────────────────────────────┘
        │
        ▼
┌────────────────────────────── 记忆楼层（memory/layers.rs） ─────────────────────────────┐
│  L1 sensory      当前会话逐字消息（context/session + sessions 表）                        │
│  L2 short_term   跨会话摘要（SQLite FTS5）                                               │
│  L3 long_term    向量长时池（默认 LocalHash，真嵌入需 real-embed feature）                │
│  L4 recall       user/feedback/auto/project 四类持久记忆                                 │
│  L5 cross_project 其他项目经验 + writeback JSONL（闸门 promote）                          │
│  L6 behavior     最近真实执行动作（工具台账）                                             │
│  L7 tiered       flyhash 近邻（默认关）                                                   │
│  L8 experience   踩坑/决策/模式（experience.db）                                          │
└──────────────────────────────────────────────────────────────────────────────────────────┘
        │   ▲
        │   │  P0-3 L1→L2 投影（projection::project）
        │   │  profile / event / record 候选 → promote::decide → writeback
        ▼   │
┌────────────────────────────── 四段路径 ──────────────────────────────────────────────────┐
│ ① 写入：消息 → inject::remember（进程内 tiered）→ writeback::remember_fact（磁盘）        │
│         P0-2 temporal::apply（证据/双时态；P1 接 writeback）                              │
│ ② 压缩：compact::compact_messages（抽取式 Observation，确定性）                          │
│         context::session 压缩台账（摘要/滑窗/快照） + compaction_policy（默认关）          │
│ ③ 检索：五路并行（gateway/chat::memory_stable_prefix）+ tiered 第六路                     │
│         scoring：词面优先 → 相对截断；synapse：扩散激活重排                                │
│ ④ 注入：System 稳定前缀（KV-cache 友好）；tiered 命中带 [分层记忆] 与 (弱相关) 标注        │
└──────────────────────────────────────────────────────────────────────────────────────────┘
        │
        ▼
┌────────────────────────────── 会话生命周期 ──────────────────────────────────────────────┐
│  创建 sessions 行 → 逐轮 append_message/append_tool_message → 压缩（阈值/手动）            │
│  → 快照/恢复 → （缺）结束蒸馏/归档/过期 → 删除 delete_session                              │
└──────────────────────────────────────────────────────────────────────────────────────────┘
        │
        ▼
┌────────────────────────────── 冲突与遗忘 ────────────────────────────────────────────────┐
│  同 key：writeback 旧记录 superseded_by（不删）                                           │
│  跨谓语：缺（P0-2 temporal 提供 valid_to/valid_from/证据裁决）                            │
│  衰减：promote 7 天半衰期只降层；synapse 6h ×0.9 剪枝                                     │
│  失败模式：中毒/陈旧/饿死/过注入/跨项目串味/异步滞后/索引漂移/评测泄漏                      │
└──────────────────────────────────────────────────────────────────────────────────────────┘
```

### 6.2 L1→L2 投影规则（当前空白 → 本轮规则）

| 维度 | 规则 |
|---|---|
| 来源 | **只** user 消息；assistant/tool/system 不投影（防自述污染画像） |
| 最短长度 | 8 字符；寒暄/确认（好的/继续/ok/谢谢）不投影 |
| 问句 | 以 `?/？` 结尾或以「怎么/如何/为什么/什么/哪/是否/能不能」开头 → 不投影（需求不是事实） |
| Profile | 显式线索（记住/以后/始终/一律/我喜欢/我习惯/偏好/不要再/remember/always/never/prefer） |
| Event | 时间或已发生线索（今天/昨天/上周/会议/发布/上线/已部署/已完成） |
| Record | 决策线索（决定/采用/就用/选型/方案定）、纠正线索（纠正/说错了/记错了/不是…而是）、
| | 有源线索（默认/位于/端口/版本/路径/地址/配置项）或具体标记（数字/路径/URL/`=`/反引号/文件名） |
| 重要度 | correction 0.90 > profile 0.82 > decision 0.76 > record 0.62 > event 0.55；显式 +0.08（封顶 1.0） |
| 去重 | key = `kind::归一化正文`；同 key 保留「更重要 → 更可信 → 更早来源」 |
| 落盘 | 仍过 `promote::decide` 与 `writeback` 闸门；本模块不直接写盘 |
| 可追溯 | 候选带 `source_index`（回指原消息）与 `reason`（人话理由） |

### 6.3 四段路径的现状与空白

| 段 | 已有 | 空白 | 对应改进 |
|---|---|---|---|
| 写入 | `inject::remember`、`writeback::remember_fact`、`promote` 闸门 | 无批量节流；无跨谓语失效；无类型分治 | P0-2/P0-3；P1 buffer flush |
| 压缩 | `compact` 抽取式；`context/session` 摘要+快照；`compact_state` 交接 | 无「会话结束蒸馏」；无社区/主题摘要 | P1 收尾蒸馏；P2 社区摘要 |
| 检索 | 五路+tiered；`scoring` 词面优先；`synapse` 扩散 | 无检索意图预算；无实体图多跳；无激活先验 | P0-1；P1 轻量图；P2 激活先验 |
| 注入 | System 稳定前缀；弱证据标注；8 层开关 | 无核心块；外部记忆仍注入正文 | P1 核心块 + 元数据注入 |

### 6.4 失败模式清单（必须在方案里逐条有对策）

| # | 失败模式 | 现状风险 | 对策 |
|---|---|---|---|
| F1 | 记忆中毒（错误事实进库，下游全污染） | `writeback` 只按长度/显式词过闸，不校验矛盾 | P0-2 证据/置信度裁决；P1 隔离区 + 可删 |
| F2 | 陈旧事实与当前事实同权 | 同 key 能取代，跨谓语不能 | P0-2 双时态 |
| F3 | 饿死（阈值太高，整档不注入） | 已用相对截断修复 | 保持；新增意图计划不得退回绝对门 |
| F4 | 过注入（top-k 正文吃满窗口） | tiered 有 1200 字符预算 | P0-1 按意图预算；P1 元数据注入 |
| F5 | 跨项目串味 | `cross_project` 按 project 标注，但无隔离校验 | P1 project scope 校验 |
| F6 | 异步滞后（刚写读不到） | 当前写入同步落盘，暂无 | 引入 buffer flush 时必须给 `flush`/read-your-write |
| F7 | 索引漂移（文件与索引不同步） | `long_term` 有 `reindex_all`；无自动校验 | P1 索引健康检查 |
| F8 | 评测泄漏（用 benchmark 数据调参） | `recall_probe` 是自有夹具，未泄漏 | 保持；新增模块测试用合成夹具 |
| F9 | 模型自改记忆导致漂移 | 当前模型不能直接写 writeback | P1 核心块只读 |
| F10 | 多 agent 并发写冲突 | 单机单用户；未来多 agent | P2 结构性隔离 + 单写者 |

---

## 7. 外部点子 → 全景图空白映射（每条走完四步）

> 规则：**原方案 → 我们改成什么 → 为什么这么改（模型/成本/离线/单机/多 agent/隐私）→ 怎么验收**。
> 凡照搬会水土不服的，明确写「不采用」或「只借公式」。

### M1 Letta 核心块常驻（→ 空白：注入段无核心块）

- **原方案**：核心块常驻 system prompt，外部记忆只给摘要，agent 用工具换页。
- **我们改成什么**：`cross_project` 事实库上加**只读核心块**（用户画像/长期约定/项目铁律），
  硬字符预算（建议 1200–1600）；其余记忆注入「类型 + 时间 + 一行摘要 + 取回入口」。
- **为什么**：单机小模型工具调用不稳，让模型自改块会漂移（Letta 自己的失败模式）；我们让
  投影+闸门写入、模型只读。离线无服务端，核心块直接从 JSONL 读，零额外基础设施。
- **验收**：20 轮后核心块 ≤ 预算；外部记忆行不含正文；设置页可查「哪些条目在核心块、为什么」。
- **优先级**：P1。

### M2 Graphiti/Eywa 双时态 + 证据（→ 空白：冲突段无跨谓语失效）

- **原方案**：边带 valid/invalid；证据先于信念；检索零 LLM。
- **我们改成什么**：`memory/temporal.rs` 的 `Fact` + `Evidence` + `resolve/apply`；只做裁决，
  不做图、不做 LLM 抽取；JSONL 由调用方持久化。
- **为什么**：Graphiti 要图数据库 + 每 episode 多轮 LLM，单机跑不起；我们的 scope 只有
  「同主语+同谓语」的冲突，够解决「SQLite→Postgres」这类最常见问题；不做跨谓语逻辑矛盾，
  避免猜自然语言否定。
- **验收**：本轮 13 条单测；P1 接 `writeback` 后，JSONL 里旧事实有 `valid_to/superseded_by`，
  检索默认只回 `active_at(now)`。
- **优先级**：**P0 已落地（库层）**，P1 接线。

### M3 LeanMem 类型分治 + DoorDash 多意图（→ 空白：意图层无检索预算；L1→L2 无规则）

- **原方案**：profile/event/record 三分；有序多意图 + 确定性消歧层。
- **我们改成什么**：`retrieval_intent.rs` 输出 `RetrievalPlan`；`projection.rs` 输出三类候选。
  两者都是纯规则、零 LLM。
- **为什么**：LeanMem 的 LLM 分段巩固与 DoorDash 的目录 grounding 在我们这里没有；
  我们抄**结构**：多意图不吞并、优先级显式、预算可解释。离线单机必须确定性可复现，
  否则同一句话两次召回不同，排障无从下手。
- **验收**：本轮 12 + 13 条单测；接线测试证明闲聊计划 top_k=0 时库里有记忆也不注入；
  多意图计划取并集预算。
- **优先级**：**P0 已落地**。

### M4 Memobase BufferZone 攒批 flush（→ 空白：写入段无节流）

- **原方案**：按用户 buffer，token 阈值/后台触发 flush；主链固定 3 次 LLM。
- **我们改成什么**：P1 在 `writeback` 前加一个 `WriteBuffer`：按会话攒 N 条或 T 秒，
  批量走投影+闸门；**不引入 LLM**（投影是规则），所以 flush 是纯本地计算。
- **为什么**：Memobase 的 3 次 LLM 是它的核心成本，我们不需要；但「攒批」能减少 JSONL
  重写次数与重复候选。单机不需要 Redis 锁，用进程内 `Mutex` + 单写者即可。
- **验收**：100 条消息的写入次数从 100 降到 ≤10；flush 后立即可读（read-your-write）；
  崩溃时未 flush 的 buffer 可从会话表重建（不丢原始消息）。
- **优先级**：P1。

### M5 Honcho (observer, observed) scope（→ 空白：scope 只有 project/session）

- **原方案**：Peer 统一实体；每个 observer 对 observed 维护独立画像。
- **我们改成什么**：P1 给事实记录加 `observer` / `observed` 两个可选字段；单机默认
  `observer=main-agent`、`observed=user`；多 agent 时每个 agent 只读自己的观察视角。
- **为什么**：直接上「每个 agent 一份画像」在单机会造成存储与一致性问题；先加字段、
  默认单视角，等多 agent 真出现再启用。隐私上，视角化画像天然支持「这个 agent 不该知道那个
  agent 看到的东西」。
- **验收**：同一事实在 `observer=A` 与 `observer=B` 下检索结果可不同；默认配置行为不变。
- **优先级**：P1（字段）/ P2（多视角启用）。

### M6 Soar/ACT-R 激活先验（→ 空白：检索段无 recency/frequency 项）

- **原方案**：`B_i = log(Σ t_j^-d)`，`d≈0.5`；检索取激活最高且过阈值。
- **我们改成什么**：只把 `B_i` 作为**第二路重排加分**，不替换现有词面/语义判据；
  权重先设小（如 0.1），并用 `recall_probe` 棘轮测「不降精度」。
- **为什么**：ACT-R 的 noise/threshold 是认知建模参数，不是业务阈值；直接套会把
  「很久没命中但很重要」的记忆压死。只借公式，且必须可回退。
- **验收**：常驻回归 hit@5 不降；`f` 列精度不降；注入预算不增。
- **优先级**：P2。

### M7 basic-memory/memU 人可读事实 + git 可 diff（→ 空白：事实库可读性）

- **原方案**：Markdown 唯一事实源，SQLite 可重建；wikilink 成图。
- **我们改成什么**：P1 给 `cross_project_facts.jsonl` 增加**可选的 Markdown 镜像**
  （每条事实一行 `- [id] subject predicate object (valid_from→)`），供人审阅/ git diff；
  JSONL 仍是机器事实源，Markdown 是导出视图，避免双写冲突。
- **为什么**：basic-memory 是 AGPL，不能直接集成；我们只抄「人可读 + 可 diff」的产品思路。
  双事实源会漂移，所以 Markdown 明确是**只读导出**，不参与检索。
- **验收**：导出文件可被 `git diff` 看出「哪条事实何时失效」；JSONL 与导出一致性有单测。
- **优先级**：P1。

### M8 mem0 三路加性融合（→ 已有 hybrid，但记忆层没有实体信号）

- **原方案**：`(semantic + bm25 + entity_boost) / max_possible`，BM25 sigmoid 归一。
- **我们改成什么**：不直接改 `scoring`（它已有实测依据）；P1 在 `temporal` 事实检索里
  加「实体命中数」作为**第三路**，权重可配、默认为 0（关闭）。
- **为什么**：`scoring` 的「词面优先 + 相对截断」是被 `recall_probe` 实测钉住的，
  直接换公式会破坏现有回归；新信号只能加在**新事实层**，不能污染旧路径。
- **验收**：权重 0 时行为逐字节不变；权重 >0 时实体精确命中排在语义近似之前。
- **优先级**：P1/P2。

### 不采用（明确写出来，避免以后有人再抄）

| 方案 | 为什么不采用 |
|---|---|
| GraphRAG 全量社区摘要 | 微软已 maintenance mode；全量重建成本官方警告；单机语料规模不值 |
| 参数级记忆（MEMIT→LoRA） | 自报第 14 条事实崩、对齐税 37%、无同行评审；离线单机无法审计 |
| MemOS 三平面 + 激活 KV-cache | 组件过重（Neo4j+Qdrant+调度器）；激活记忆仅 HF 后端；单机不需要 |
| A-MEM 全量 O(n) 重建 | 写放大不可接受；链式演化过度连接 |
| Generative Agents `gw` 魔数 | 手调权重换域即失效；O(n) 全扫 |
| 多 agent 每记忆一专职 agent（MIRIX） | 单机步数/成本失控；先做单调度器 |

---

## 8. 抖音：公开可见内容与「真实痛点清单」

> 取证时间：2026-11-02 12:51 +08:00。全程未登录、未解验证码、未调用非公开接口。
> 结论先说：**评论区正文 0 条可读**；能拿到的是 12 条视频记录（9 条原页 + 3 条索引）
> 与评论**计数**，以及 4 条搜索索引残留的二手评论片段。

### 8.1 可核实记录（摘录）

| # | 标题 | 作者 | 互动计数（推断：赞/评/藏/转） | 评论区 |
|---|---|---|---|---|
| A | 豆包里的崽崽突然失忆怎么办 | 循道AI（粉丝 2168） | 3037 / **698** / 1630 / 269 | 仅「全部评论」，正文未渲染 |
| B | 豆包崽崽失忆还得靠这个 | 循道AI | 1181 / **270** / 526 / 74 | 仅「全部评论」，正文未渲染 |
| C | 豆包崽崽长期记忆 几个重要问题 | 循道AI | 353 / **75** / 164 / 20 | 仅「全部评论」，正文未渲染 |
| D | 第22集｜聊聊智能体的记忆机制 | AI大白话 | 22 / 1 / 22 / 2 | 正文未渲染 |
| E–H | LangGraph 记忆实战 / ADK Session-State-Memory / 向量+精确+摘要记忆 / 持久记忆四件套 | 但问智能 / yee / 危东 / 酌沧 | 0–19 赞、0 评论（抢首评） | 0 条 |
| I | AI进入「记忆战」！MemOS 让大模型变身「长期员工」 | AI大模型工场 | 11 / **0** / 5 / 4 | 页面明确「暂无评论」 |
| J | 你的智能体是不是个「金鱼脑」？ | Travis | 点赞 3941（其余未显示） | 原页不可得（索引可读） |

- **一手可见**：A/B/C 的高评论计数（698/270/75）证明「失忆」是真实高讨论痛点；
  B 的简介逐字给出 5 步方案（登录 coze → 切 Function Call → 开长期记忆 → 建工作流写库检索 → 补提示词约束人设）。
- **一手可见**：I 的 MemOS 宣传视频评论为 0；E–H 教程/科普类评论 0–个位数。
  **间接推论**：宣传热度与真实讨论错位（不能当评论原话引用）。

### 8.2 真实痛点清单（带证据等级）

| # | 痛点 | 证据 | 等级 |
|---|---|---|---|
| P1 | 「聊两句就忘 / 金鱼脑 / 失忆」是最高频、最情绪化的抱怨主题 | A/B/C/J 标题与简介；A/B/C 评论计数 698/270/75 | 一手（标题/简介/计数）；评论原话不可见 |
| P2 | 长对话/复杂任务上下文耗尽，表现为「失忆」 | 索引摘要「超出范围后停止处理，表现为失忆」「上秒精准作答，转头就忘」 | 二手未核实 |
| P3 | 长期记忆「开关」存在，但真正可用门槛高：跨平台登录、切模型、建工作流写库检索、补提示词 | B 的 5 步简介原文；L 卡片「评论区回答不过来了」 | 一手 |
| P4 | 平台割裂/迁移成本：豆包智能体在扣子找不到；记忆与人设无法一键迁移 | 标题「为啥豆包里创建的智能体，扣子里找不到？」；媒体报道「没有记忆导出，没有人设同步」 | 一半一手 + 二手 |
| P5 | 记忆功能上线滞后，用户靠反复举报/催促推动 | 二手片段「我一给他举报，我等了好几个月，他终于加入了记忆功能」 | 二手未核实 |
| P6 | 「被吹过头」的结构性错位：宣传型内容评论 0，求助型内容高评论 | I（MemOS）0 评论；A/B/C 高评论；J 营销式标题 | 一手计数 + 间接推论 |
| P7 | 记忆碎片化，固定大小笔记本/简单记忆方案不管用 | 索引摘要「记忆碎片化挑战，传统固定大小笔记本、简单记忆银…」 | 二手未核实 |
| P8 | 情感成本：用户把 AI 当角色/伴侣，失忆被体验为「背叛」 | 二手片段「因为它失忆，害我哭了两次」；一手简介「气的要砸手机啊」 | 一手文案 + 二手评论 |
| P9 | 隐私与记忆的矛盾：有创作者称「为保护隐私不长期存储」正是失忆原因 | 索引摘要（创作者说法，非官方口径） | 二手未核实 |
| P10 | 评测/验收口径缺失：只讲「四件套」，没有可复现的「记住/忘掉」标准 | H 的章节要点；所有内容均无验收方法 | 一手（内容缺失本身） |

### 8.3 这些痛点对方案的直接约束

- **P1/P2/P8**：失忆的体感来自「上下文耗尽 + 跨会话无画像」→ P0-3 投影 + P1 会话收尾蒸馏
  必须解决「同一偏好第三次出现仍没有画像」。
- **P3**：可用性门槛高 → 我们的记忆能力默认关闭 + 设置页可见，不能反过来变成「默认一堆
  静默注入」；每个开关都要能在 UI 看到「开没开、为什么」。
- **P6**：宣传与真实讨论错位 → 本报告不引用任何宣传型视频作为「用户共识」；只把评论计数
  当「痛点存在」的证据，把原话不足如实写出来。
- **P10**：没有验收口径 → 我们的每个记忆改动必须带可复跑单测/回归，不能只写「效果更好」。

### 8.4 不可得清单（抖音）

| 对象 | 卡在哪一步 | 拦截形式 |
|---|---|---|
| `/search/智能体记忆` | 打开搜索页 | 点选式人机验证（两个相同形状） |
| `/search/AI记忆`、`/search/什么是记忆智力` | 打开搜索页 | 登录墙「登录后即可搜索更多精彩视频」 |
| `#大模型记忆`、`#智能体记忆` 话题页 | 打开话题页 | 只显示播放量，视频列表未渲染 |
| 所有视频评论区 | 评论渲染 | HTML 中 `comment_list/comments/commentCount` 出现 0 次；评论由前端 JS 异步调接口加载 |
| `m.douyin.com` / `iesdouyin.com` 分享页 | 打开分享页 | 只回导航壳/元数据，无评论 |
| 部分视频（如 `7416923527011519798`） | 打开视频页 | 「你要观看的视频不存在」 |
| 360 跳转链接 | 解析真实地址 | 部分空内容、部分 HTTP 400 |

> 若必须拿到评论原文：只能人工登录后查看，或由用户授权导出。本次**没有**使用非公开接口、
> 没有解验证码、没有登录。二手片段来自 360 搜索索引摘要，无法区分「简介」与「评论」，
> 只能作方向性证据，不能当「按点赞排序的前若干评论」。

---

## 9. 读不到 / 不可得（汇总）

| 项 | 状态 | 原因 / 边界 |
|---|---|---|
| 知乎搜索页 | 不可得 | 反爬 + 登录 + JS；只回页脚「举报中心」，未绕过 |
| Reddit 直连 | 不可得 | `reddit.com` / `old.reddit.com` 空响应；改用镜像，计数不完全可靠 |
| arXiv 官方 API | 不可得 | Rate exceeded → 持续空响应；改用 abs 页 |
| 抖音评论区 | 不可得 | JS 异步加载 + 登录墙/验证码；未调用非公开接口 |
| supermemory 本体引擎 | 未开源 | 文档原文「custom learning model and a graph database built internally」；只读到 SDK/文档 |
| ACT-R 函数体 | 部分不可得 | WebFetch 15.6 KB 截断，只读到文件头；公式来自官方教程 |
| GraphRAG | 维护模式 | README 明确不再接新功能 PR；只作历史参照 |
| Memobase 旧路径 | 已修正 | 上次 `api_layer/blocks/profile.py` 404 是路径猜错；实际在 `controllers/` |
| Letta 主仓 | 已修正 | 源码已迁 `letta-ai/letta-code`；V1 在 `archive` 分支 |

---

## 10. 复现与证据

- GitHub 元数据：`https://api.github.com/repos/<owner>/<repo>`（star=`stargazers_count`，
  最近提交=`pushed_at`）；README/源码：`cdn.jsdelivr.net/gh/<owner>/<repo>@<branch>/<path>` 与
  `raw.githubusercontent.com`（部分大文件间歇返回空，非 404）。
- HN：`https://hn.algolia.com/api/v1/search?query=<q>&tags=story` + `news.ycombinator.com/item?id=<id>`。
- arXiv：`https://arxiv.org/abs/<id>`（ID 由 WebSearch 定位）。
- 抖音：`https://www.douyin.com/search/<q>`、`/video/<id>`、`/hashtag/<id>`；拦截形式见 §8.4。
- 本报告的「已读」证据均写在 §2.1 / §3 的文件路径与函数名；未读项在 §2.2 / §2.3 明确标注。
- 本报告不引用任何从网页抄来的命令或脚本；未 clone、未安装、未跑 benchmark。
