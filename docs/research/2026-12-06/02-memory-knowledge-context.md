# 02 · 记忆、知识库与上下文架构

> 调研日期：2026-12-06　｜　范围：外部对标（联网取证）+ 本仓只读现状核验
> 方法：一手来源优先（GitHub REST API 字段、arXiv API 元数据、论文 DOI、厂商官方博客/文档、Karpathy Gist 原文）；二手仅用于线索并在文中标注。
> 硬约束遵守：本次全程只读仓库，未修改/新建/删除仓库内任何既有文件，未执行 git 写操作，未运行 cargo/npm/pytest/verify.sh。唯一写产物为本文件。
> 本文件位于 artifacts/（仓库 .gitignore 忽略目录，非发布文档）。

## 0. 取证口径与可信度分级

| 标记 | 含义 |
|---|---|
| 【一手】 | 我直接抓取到原文 / API 字段 / 论文元数据 |
| 【二手】 | 仅有转述站点可见，原文未直取 |
| 【未核验】 | 检索结果之间存在冲突，或原文直取失败 |
| 【本仓】 | 来自仓库内既有文件（只读引用，附 path） |

已直取失败并降级的来源：support.google.com/notebooklm/answer/16179559 连续 3 次网络失败，改用检索快照（见 §2.2 标注）；qdrant.tech/documentation/concepts/multitenancy/ 返回 404；api.github.com/gists/442a6… 返回 Server Error。

---

## 1. 结论摘要

1. **Karpathy 的 LLM Wiki 本质是把成本从「查询时」搬到「入库时」**：raw 不可变源 + LLM 全权维护的 wiki 页 + schema 约束层，三层分工写在 Gist 原文里；其核心主张是传统 RAG「没有累积」（每问一次就重新发现一次知识）。【一手】https://gist.github.com/karpathy/442a6bf555914893e9891c11519de94f
2. **Wiki 思路的可落地前提是「可核验的接地不变量」**：每条承重事实都能逐字回指 raw 原文；Gist 明确把这条当作 lint 可检的硬约束，而不是「尽量标注来源」。这正是 Marguerite kb/ 已有的 EvidenceAnchor / kb.evidence.get 能承接的位置。【一手】Gist ＋【本仓】core/src/kb/store.rs:27-124
3. **NotebookLM 可抄的机制是三件事：内联引用（direct quotes/text/images as citations）、库外拒答（明确给出无法回答的措辞）、报告与来源双回灌（Deep Research）**；而 Gemini 侧是「接地 + 泛化」，单次生成最多 10 个接地源——两者是不同范式，不能混谈。【一手】Google 官方博客/文档 ＋【二手】帮助页快照
4. **记忆架构谱系可按「存什么 / 怎么找 / 能不能改」三分**：向量（mem0，Apache-2.0，70,127★）、稀疏（SPLADE）、混合与重排（RRF）、图谱（Graphiti 双时态 valid_at/invalid_at）、分层（MemGPT/Letta 的 core+archival、MemOS 三级、MemoryOS）、程序性经验（A-MEM 的 Zettelkasten 式链接）。**没有一个项目同时占满「累积＋双时态＋精确溯源＋可解释」四格**，这正是自建而非选型的理由。【一手】GitHub API ＋ arXiv API
5. **「类脑海马体」里可直接工程化的是四件事：闲时巩固（sleep-time compute 实测同精度下省约 5× 测试时算力）、半衰期衰减＋召回即强化（Ebbinghaus 复现曲线）、稀疏激活（WTA / PPR）、检索线索含情境（环境上下文依赖记忆）**；**仍在研究阶段的是权重侧记忆（Titans 的 neural long-term memory、Larimar 的分布式情景记忆）**——本地无训练/推理基建，不应进入近期范围。【一手】arXiv
6. **Marguerite 当前最硬的缺口不是检索算法，而是用户级隔离**：记忆侧作用域只有 RecallScope::{Legacy, Bot(id)}（core/src/bot/mod.rs:27-56），core/src/memory 全域检索无 user_id / 租户维度；知识库侧只到 workspace / 项目粒度。「每个用户记忆互不串号」目前**没有实现**。【本仓】
7. **可复用资产比想象中多**：memory.dream（闲时巩固，已打通 Rust↔Python 侧车间 cadence ＋ kill switch，默认全关）、kb.wiki.generate（确定性 Repo Wiki）、kb.cards.compile / lint、kb.evidence.get、kb.search.hybrid、memory.inject.last 台账 —— 落地应沿用这些接口扩面，而不是另起炉灶。【本仓】
8. **验收必须用行为量而非代理量**：召回侧用 hit@k / 负向误注入 / 注入精度（仓库已有棘轮基线），编译侧用接地覆盖率 / 矛盾标注召回 / lint 检出，隔离侧用跨租户泄漏率必须为 0，经济侧用 TokenEconomics 的 discovery−read 差值。

---

## 2. 逐项调研

### 2.1 Karpathy 的 LLM Wiki：入库时编译，而非查询时切片

**是什么**　一份「可以直接粘贴给你的编码 Agent 的模式说明」（Gist 原文自述：an idea file, it is designed to be copy pasted to your own LLM Agent），不是实现。【一手】

**核心机制**（均出自 Gist 原文）

| 层 | 职责 | 所有权 |
|---|---|---|
| Raw sources | 文章/论文/图片/数据文件；**不可变**，只读不改 | 人（source of truth） |
| The wiki | LLM 生成的 markdown：摘要页、实体页、概念页、对比页、overview、synthesis；交叉引用、矛盾标注由 LLM 维护 | LLM 全权（You read it; the LLM writes it） |
| The schema | CLAUDE.md / AGENTS.md：wiki 结构约定、惯例与工作流；人与 LLM 共同演进 | 人 ＋ LLM 协同 |

- **三种操作**：Ingest（读源 → 讨论要点 → 写摘要页 → 更新 index → 更新相关实体/概念页 → 追加 log；原文明说 A single source might touch 10-15 wiki pages）、Query（先读 index.md 再钻进相关页；答案可按需产出 markdown 页 / 对比表 / Marp 幻灯片 / matplotlib 图）、Lint（查页间矛盾、被新源推翻的过期论断、无入链的孤儿页、被提及但无独立页的概念、缺失的交叉引用、可用检索补齐的数据缺口）。
- **两个特殊文件**：index.md 是**面向内容**的目录（链接 ＋ 一行摘要 ＋ 可选元数据，按类别分组，每次 ingest 都更新）；log.md 是**面向时间**的只追加流水，条目用一致前缀（原文示例为 `## [2026-04-02] ingest | Article Title` 形式）以便用 grep 这类 unix 工具直接解析。
- **两个关键洞见**：(a) **好答案应回填成 wiki 页**——探索成果不该消失在聊天记录里，这样探索也会像资料一样在知识库里复利；(b) 维护之所以难是因为**簿记**而非阅读思考，LLM 不会厌倦、不会忘记更新交叉引用、一次能改 15 个文件。
- **接地不变量**：wiki 里每条承重事实（数字、日期、直接引语）必须逐字存在于该页 Raw 字段指向的 raw 文件中；编译时「先定位再写」，lint 时可机械复核。
- **规模边界（作者自述）**：index.md 路线在中等规模（约 100 份源、数百页）下效果出奇地好，可以免掉 embedding 式 RAG 基建；规模变大后再上检索引擎，原文点名 qmd（本地 markdown 搜索引擎，混合 BM25/向量 ＋ LLM 重排，MIT）。
- **思想谱系**：原文把该模式与 Vannevar Bush 1945 年的 Memex 相提并论——私有、主动策展、以文档之间的连接本身即价值。

**与传统 RAG 切片检索的差异**

| 维度 | 传统 RAG 切片 | LLM Wiki |
|---|---|---|
| 知识产生时机 | 查询时（每次重新拼装） | 入库时（编译一次，持续保鲜） |
| 累积性 | 无累积（Karpathy 原话：There is no accumulation） | 复利（persistent, compounding artifact） |
| 跨文档综合 | 每次问都现场拼 | 综合已固化在页里 |
| 矛盾处理 | 隐含在检索片段里 | 显式标注 ＋ Lint 定期巡检 |
| 溯源 | 切片级 citation | 承重事实级接地不变量（逐字回指 raw） |
| 成本重心 | 查询侧 | 写入侧（每源可触及 10-15 页） |
| 失败模式 | 召不回 / 拼错 | **错误会被累积并放大**（故必须有 Lint 与接地校验） |

**适用边界（可借鉴点 / 局限）**

- 可借鉴：①「编译一次」的缓存思想；②实体/概念页 ＋ 交叉引用把五文档综合从查询成本搬到写入成本；③index.md / log.md 双索引（内容目录 ＋ 时间流水）是极低成本的可观测性；④答案回填形成复利；⑤接地不变量 ＋ Lint 把「知识库健康」变成可机械检查的问题。
- 局限与代价：①**写入成本高且不可摊销到查询侧**——若用户查询分布发散，预编译会大量做无用功；②**错误累积**：一次错误抽取会污染多页并被后续页引用，故 Gist 本身把 Lint 列为三大操作之一；③**规模上限**：作者只背书到约 100 源 / 数百页；④**依赖 LLM 质量的编排**：无确定性协议、无回归测试机制；⑤原文明确声明「本文刻意抽象，只讲想法不讲实现」，目录结构/页格式/工具链都要按域自定——即**这是模式，不是可抄的实现**。
- 许可与可用性：Gist 文本未声明明确的开源许可（GitHub API 元数据直取失败）→ **建议只借鉴模式、不复制其原文表述**；其点名的 qmd 为 MIT（GitHub API 实测 31,899★，2026-12-06）。

### 2.2 NotebookLM / Gemini：精确溯源与「库里没有就说没有」

**NotebookLM 的产品机制（官方一手）**

- 定位（2023 发布博客原文）：ground the language model in your notes and sources，让模型基于**你自己选的内容**做摘要/问答/联想；与普通聊天机器人的关键差异就是 grounding。https://blog.google/innovation-and-ai/technology/ai/notebooklm-google-ai/
- Deep Research（官方博客，已直取）：Fast Research（快速扫描、给出来源清单供导入）与 Deep Research（后台深度分析、产出有组织的 source-grounded 报告）两种模式；关键设计是**报告只是开始——报告与其来源可以一并导入 notebook**，从而把外部探索回流为知识库资产，且可在后台运行期间继续添加源。https://blog.google/innovation-and-ai/models-and-research/google-labs/notebooklm-deep-research-file-types/
- 引用与拒答（官方帮助页，**直取失败，以下为检索快照【二手】**）：页面标题已为 Use chat in Gemini Notebook（URL 仍是 /notebooklm/）；要点原文摘录：To answer your questions and perform actions, Gemini Notebook uses direct quotes, text, and images from your sources as citations. These citations help you check response accuracy.／**Chat responses in Gemini Notebook only use data from your sources.**／If you ask for more creative tasks … you may get **Gemini Notebook can't answer this question** in response.／以及 Chat history is retained and **kept private to you**。https://support.google.com/notebooklm/answer/16179559

**Gemini 侧的「接地 ＋ 泛化」是另一范式**

- Grounding with Google Search：面向需要世界知识、最新信息的场景，用公开网络数据接地并给出溯源。https://docs.cloud.google.com/gemini-enterprise-agent-platform/models/grounding/grounding-with-google-search
- Grounding with Your Search API：把**自有**搜索服务作为接地源（企业私有数据场景）；官方注明**一次生成请求最多支持 10 个接地源**，可与 Google 搜索接地组合。https://docs.cloud.google.com/vertex-ai/generative-ai/docs/grounding/grounding-with-your-search-api
- 由此可画出**两种知识行为的对照**：NotebookLM ＝ 闭集、逐句可核、必要时拒答；Gemini ＝ 开集、允许泛化、但用 grounding 元数据把「哪句来自哪儿」标出来。Karpathy 的 Wiki 站在两者之间：**闭集的库，但库内可泛化综合**。

**可借鉴点 / 局限**

- 可借鉴：①**引用必须可点回原文片段**（而非只给文档名）——对应本仓 EvidenceAnchor 的六维定位与 kb.evidence.get；②**「答不了」必须是一等公民**，用明确措辞而不是幻觉填空——这需要上层显式的「库外」判定与拒答协议；③**报告 ＋ 来源双回灌**，把一次深度检索变成知识库资产而非一次性消费；④**会话历史归属用户且私有**。
- 局限：NotebookLM / Gemini 的**内部机制完全闭源**（检索器结构、分块策略、是否有图/RRF、拒答阈值均未公开），**只能当产品行为证据，不能当机制来源**；其 Deep Research 依赖大规模联网浏览，不符合本仓「本地优先、离线可降级」的架构约束（§4）。
- 命名现状（【二手】）：有第三方称 Google 已于 2026-07-16 将 NotebookLM 更名为 Gemini Notebook（https://prompt-architects.com/blog/237-how-to-prompt-notebooklm-source-grounded-only）；检索到 Google 帮助中心页面标题确为 Use chat in Gemini Notebook，但更名公告原文未直取核验 → 标【未核验】。

### 2.3 记忆架构谱系：六类机制 ＋ 开源项目实测

**A. 向量记忆**

- mem0（https://github.com/mem0ai/mem0）：**Apache-2.0**，GitHub API 实测 70,127★ / 8,369 fork / 最近推送 2026-12-04 / 未归档。论文《Mem0: Building Production-Ready AI Agents with Scalable Long-Term Memory》提出面向长期对话的记忆抽取-固化管道，核心是**对记忆做增删改决策**而非无脑追加。https://arxiv.org/abs/2504.19413
- 本仓对应：core/src/memory/long_term.rs 的 LongTermMemory ＋ LocalEmbedding（**256 维特征哈希**，零外部模型依赖），PRD 记载 real-embed（fastembed MiniLM）为**可选 feature 且离线不可用** → 语义能力是当前最大短板。【本仓】docs/memory.md；docs/prd/2026-11-22-memory-kb-context-research.md §1.1

**B. 稀疏检索与混合重排**

- BM25 谱系：Robertson & Zaragoza《The Probabilistic Relevance Framework: BM25 and Beyond》（2009），PRF 框架产出 BM25 与 BM25F。https://doi.org/10.1561/1500000019
- SPLADE：学习稀疏词表做**第一阶段**检索，用词权重上卷替代稠密向量（2107.05720，摘要直取）。https://arxiv.org/abs/2107.05720
- 混合融合：RRF（Reciprocal Rank Fusion）以排名倒数融合多路排序，论文直取于 SIGIR'09。https://doi.org/10.1145/1571941.1572114
- 本仓对应：core/src/kb/hybrid.rs（BM25 ＋ 向量 ＋ RRF ＋ 查询改写多路）、core/src/memory/compact.rs::hybrid_retrieve（词法腿 0.6 / 向量腿 0.4 加权融合）。【本仓】
- 关键坑（已在仓内被踩过并修复）：SQLite FTS5 的 unicode61 会把**整段无空格中文当成一个词元**，直接索引原文时中文查询恒 0 命中 → 仓内改为索引分词后的副本 search_text。【本仓】docs/memory.md；另有 jieba 词典资产 core/src/memory/segment.rs:38。

**C. 知识图谱记忆（带时间维）**

- Zep / Graphiti：事实是**带时间戳的关系边**，valid_at / invalid_at 定义事实的有效区间，四个时间戳区分「世界何时如此」与「系统何时记录/失效」（created_at / valid_at / invalid_at / expired_at）；官方文档明确这些字段不证明来源内容或派生事实为真——**时间性 ≠ 真值性**，这是很值得抄的一句免责声明。https://help.getzep.com/facts.md；论文 https://arxiv.org/abs/2501.13956
- Graphiti 仓库：**Apache-2.0**，33,340★，最近推送 2026-12-04。https://github.com/getzep/graphiti
- HippoRAG：以**个性化 PageRank** 在 KG 上做一步检索（稀疏、联想式），标题即 Neurobiologically Inspired Long-Term Memory。https://arxiv.org/abs/2405.14831
- Microsoft GraphRAG：**MIT**，36,929★，以社区摘要回答跨全库全局问题——与 Wiki 思路同源的另一实现路线（先摘要再检索，而非查询时才拼）。https://github.com/microsoft/graphrag
- 本仓对应：core/src/kb/graph.rs 目前是**共现统计图**，PRD 明确其与 LLM 实体-关系图的差距在**三元组抽取 ＋ 时间维度**。【本仓】

**D. 记忆分层：episodic / semantic / procedural**

| 项目 | 分层形态 | 许可 / 状态（GitHub API 实测 2026-12-06） |
|---|---|---|
| MemGPT / Letta | 虚拟上下文管理，core（常驻）/ archival（按需换页）/ recall（外部检索），模型用函数调用自行换页 | **Apache-2.0**，25,662★，最近推送 2026-10-18；论文 https://arxiv.org/abs/2310.08560 |
| Generative Agents | 记忆流 ＋ 反思（reflection）＋ 检索（按新近性/相关性/重要性打分） | 论文 https://arxiv.org/abs/2304.03442 |
| A-MEM | Agentic Memory：笔记自动互相链接并**演化**（Zettelkasten 式） | 论文 https://arxiv.org/abs/2502.12110 |
| MemOS | 记忆增强生成（MAG）的操作系统：三级记忆（Main/System/User）＋ 短时/长时/KV-cache 记忆 | 论文 https://arxiv.org/abs/2505.22101 |
| MemoryOS | AI Agent 的记忆操作系统（记忆分片/更新/路由） | 论文 https://arxiv.org/abs/2506.06326 |
| LangMem | 框架内建记忆：后台记忆 ＋ 语义/情景/程序性记忆工具 | **MIT**，1,811★，最近推送 2026-11-16；https://github.com/langchain-ai/langmem |
| Cognee | 开源 AI 记忆平台（小模型可用） | **Apache-2.0**，33,865★，最近推送 2026-12-04；https://github.com/topoteretes/cognee |
| STORM | LLM 驱动的知识策展：带引用生成长报告 | **MIT**，32,019★，最近推送 2025-09-30；https://github.com/stanford-oval/storm |

**E. 检索质量基准**

- LoCoMo（长程对话记忆评测，论文题《Evaluating Very Long-Term Conversational Memory of LLM Agents》）：https://arxiv.org/abs/2402.17753
- LongMemEval（长期交互记忆基准）：https://arxiv.org/abs/2410.10813
- Zep 论文明确以 **DMR（Deep Memory Retrieval）** 基准对比 MemGPT。【一手】https://arxiv.org/abs/2501.13956

**F. 许可证横向（GitHub API license.spdx_id 实测，2026-12-06）**

| 项目 | SPDX | 备注 |
|---|---|---|
| mem0 / Graphiti / Letta / Cognee | Apache-2.0 | 均可自建 |
| LangMem / GraphRAG / STORM / qmd | MIT | 最宽松 |
| redis/agent-memory-server | **NOASSERTION** | 非标准 OSI 标识，选型前必须逐字读其 LICENSE |

**可借鉴点 / 局限**

- 可借鉴：Mem0 的**编辑决策**（ADD/UPDATE/DELETE/NOOP 显式枚举；本仓 memory/promote.rs 是同构闸门但决策枚举不显式）；Zep 的**双时态 ＋ 真值免责声明**；HippoRAG 的**一步联想检索**；MemGPT 的**自管上下文换页**；LangMem 的**框架内建**（本仓已有自己的 memory 模块，不必引框架）。
- 局限：**没有一个项目同时占满「累积 ＋ 双时态 ＋ 精确溯源 ＋ 可解释」四格**——mem0 无双时态与页级接地，Graphiti 的实体抽取依赖 LLM 成本高且事实为派生非真值，Letta 与自身运行时强耦合不可移植，MemOS / MemoryOS 偏论文原型。故本仓应**自建存储与治理协议**，只借鉴机制与许可可用的部件。

### 2.4 「类脑海马体」：四件可工程化 ＋ 一块研究阶段

**总声明**：海马体类比是**工程启发**而非机制等价。下表严格区分「有论文/产品证据支撑的机制」与「仍是研究前沿的权重侧方案」。

| 类比机制 | 论文/产品证据 | 机制要点 | 工程化判定 |
|---|---|---|---|
| 睡眠巩固（离线把上下文转成可复用资产） | Sleep-time Compute（https://arxiv.org/abs/2504.13171） | 离线「预思考」：预计算用户**可能会问**的量 → 同精度下测试时算力约省 **5×**（Stateful GSM-Symbolic / Stateful AIME）；扩大 sleep-time 预算可再提精度 **+13% / +18%**；Multi-Query 场景摊薄后**每查询成本降 2.5×**；**查询可预测性与效果显著相关** | **可直接工程化**（闲时批处理，不是模型改动） |
| 记忆衰减与强化 | Murre & Dros《Replication and Analysis of Ebbinghaus' Forgetting Curve》PLOS ONE 2015（https://doi.org/10.1371/journal.pone.0120644） | 遗忘曲线被成功复现；**并非完全平滑**，很可能在 **24 小时数据点出现向上的跳变** | **可直接工程化**（半衰期 ＋ 召回即强化） |
| 间隔效应（间隔重复） | Cepeda et al. 2006 元分析，839 项评估 / 317 实验 / 184 篇（https://doi.org/10.1037/0033-2909.132.3.354） | 最佳间隔间隔（ISI）与**保持间隔**共同决定终测保持；存在最优间隔 | **可直接工程化**（复习排程） |
| 稀疏激活 | 稀疏随机嵌入设计分析（https://arxiv.org/abs/2501.14741）；HippoRAG 的 PPR 一步检索（https://arxiv.org/abs/2405.14831） | k-winners-take-all 式稀疏指纹 ＋ 图上一步联想，避免全表稠密扫描 | **可直接工程化**（本仓 core/src/memory/flyhash.rs 已有 WTA 指纹） |
| 检索线索（cue）含情境 | Smith & Vela 2001 环境上下文依赖记忆元分析（https://doi.org/10.3758/bf03196157） | 匹配环境/内部状态线索显著提升自由回忆；效应真实但**幅度中等**（学界提示勿夸大） | **可直接工程化**（线索 ＝ query ＋ 项目 ＋ 时间 ＋ 最近话题，而非只有 query） |
| 权重/适配器式记忆（in-weight） | Titans（https://arxiv.org/abs/2501.00663）、Larimar（https://arxiv.org/abs/2403.11901） | Titans：把 **attention 定位为短期记忆、神经记忆模块定位为长期记忆**，训练可并行、推理快；Larimar：**分布式情景记忆**，支持一次性知识更新、**选择性遗忘**与**信息泄漏防护**、上下文长度外推 | **仍是研究阶段**（需训练/改架构，本仓无此基建；不进近期范围） |
| Sakana「Memory Layers / Continuous Memory Machine」 | 仅二手转述（https://readcopilot.ionichina.com/articles/72087） | 短时记忆驱动神经元级模型学习「如何激活」，长时记忆保存待用信息，Transformer 充当读写与自组织机制 | **未找到可核验一手来源**（见 §6），不作为结论依据 |

**in-context vs in-weight 的取舍（本报告立场）**

| | in-context（上下文记忆） | in-weight（权重记忆） |
|---|---|---|
| 可解释/可撤销 | 强（删掉即失效） | 弱（难定点撤销，易残留） |
| 隔离 | 天然按会话/租户隔离 | 权重共享，**隔离风险最高**，跨用户串号风险显著 |
| 成本 | 每轮付 token | 训练/微调成本 ＋ 部署复杂 |
| 本仓适配 | 高 | 低 |

**结论**：在「每个用户记忆互相独立」这一硬目标下，**in-weight 路线在架构上与目标相斥**（权重共享 ⇒ 串号），即便研究进展也会被隔离约束挡住。因此本仓应把工程预算放在 in-context / 外部存储 ＋ 治理（衰减、强化、线索、巩固）上。

### 2.5 上下文层：压缩、预算、分工与多租户隔离

**上下文工程（Anthropic 官方）**：https://www.anthropic.com/research/effective-context-engineering-for-ai-agents
- 核心命题从 prompt engineering 升级为 context engineering：**「什么样的上下文配置最可能产生期望行为」**；强调 compact（压缩）、structured note-taking（结构化笔记）、just-in-time retrieval（按需检索）、sub-agent 隔离、context rot（上下文腐化）。

**KV 缓存与压缩（工程层，非「记忆」）**：H2O（Heavy-Hitter Oracle，https://arxiv.org/abs/2306.14048）、SnapKV（https://arxiv.org/abs/2404.14469）、StreamingLLM / Attention Sinks（https://arxiv.org/abs/2309.17453）、PyramidKV（https://arxiv.org/abs/2406.02069）。——解决的是**吞吐与延迟**，与「记住什么」是两件事，不应混为记忆质量指标。

**多租户隔离的可核验工程模式**：PostgreSQL Row-Level Security 官方文档明确——表未启用 RLS 时所有行等价可见；**启用后若无匹配策略则采用 default-deny**（无行可见/可改）。https://www.postgresql.org/docs/current/ddl-rowsecurity.html ；向量库侧 pgvector（Postgres 内向量扩展）https://github.com/pgvector/pgvector 。Qdrant 多租户文档本次 404 → **未找到可核验来源**。

**记忆与知识库的分工（据本次证据归纳）**

| | 记忆（Memory） | 知识库（KB / Wiki） |
|---|---|---|
| 内容 | 主体自身经历、偏好、决策、程序性经验 | 外部世界：文档、代码、资料 |
| 写入 | 会话/回合中由系统自动沉淀 | 入库时显式编译（LLM 或确定性管道） |
| 时间性 | 强（半衰期、失效、冲突） | 中（需显式版本与来源锚点） |
| 溯源要求 | 指回「哪次会话/哪句对话」 | 指回「哪份原文哪一段」 |
| 生命周期 | 会衰减、会强化 | 不衰减，靠 lint 保鲜 |

**本仓现状（只读核验）**

- 记忆面口径：docs/memory.md 称 **8 层**（感知/短期/长期/召回/跨项目/行为/分层稀疏/经验）；但 core/src/memory/layers.rs 的 FLOOR_ORDER 被既有设计文档记为 **9 层** → **两套口径不一致，属待统一项**。【本仓】docs/memory.md；docs/design/2026-12-03-memory-liveness-architecture.md §1.1
- 注入预算：非感知记忆共享 **1200 估算 token** 总预算，优先级 跨项目 → 长期/短期 → 召回 → 经验 → 行为 → 分层稀疏；主对话按 tokens、委派路径按 chars 两种单位，**不可直接比较**。【本仓】docs/memory.md
- 台账：MemoryRecallLedger 逐条记录 kept / dropped_budget；memory.inject.last 可查各层命中与裁剪；快照只存预览与哈希，不复制正文。【本仓】docs/memory.md
- 隔离现状：记忆作用域枚举仅 Legacy 与 Bot(&str)（core/src/bot/mod.rs:27-56，含 from_owner / includes），写入侧 gateway/memory.rs 只透传 agent_id；core/src/memory 全域检索**未发现** user_id / 租户字段 → **用户级隔离目前不存在**。【本仓】
- 已有可复用接口（core/src/gateway/methods.rs）：memory.search/save/list/validate/delete、memory.dream、memory.import.*、memory.layers.switches.get/set、memory.cross_project.search/expand、memory.behavior.list/summary、memory.synapse.status；知识侧 kb.search.hybrid、kb.evidence.get、kb.cards.list/lint/compile、kb.graph.view/related、kb.wiki.generate、kb.rebuild(+status)。【本仓】
- memory.dream 现状：配置在 core/src/persistence/config.rs:510+（DreamConfig），**默认全关闭**（显式 opt-in，避免后台训练消耗 API Key）；真实训练由 **Python 侧车 ＋ dream cadence** 提供，Rust 离线模式保留「启用但无数据/不训练」；有 kill switch 环境变量 OPENSQUILLA_MEMORY_DREAM_DISABLED（core/src/gateway/cache.rs:171-175）；router.selflearning.status 如实报告侧车可达性/配置/kill switch 三态。【本仓】
- kb.wiki.generate 现状（core/src/kb/wiki.rs）：**确定性、离线、幂等**地生成 Repo Wiki 页写入 PageStore；覆盖面受 repo_map 预算 HARD_MAX_TOKENS 约束；页面带族标签 repo-wiki ＋ 项目标签 repo-wiki:<name>，重复生成只摘除**本项目**旧页；空索引时**如实报错**并提示先跑 codeintel.index。→ 这是本仓最接近 Karpathy Wiki 的现成骨架，缺的是「从原始资料编译 ＋ 接地校验 ＋ 矛盾标注 ＋ Lint」。【本仓】

---

## 3. 横向对比表

| 方案 | 知识形态 | 是否累积 | 溯源粒度 | 时间性 | 可解释 | 写入成本 | 许可/出处 | 与本仓关系 |
|---|---|---|---|---|---|---|---|---|
| 传统 RAG 切片 | 文档片段 | 否 | 切片级 | 弱 | 中 | 低 | 通用 | 现状：kb/store.rs ＋ kb/hybrid.rs |
| Karpathy LLM Wiki | 页（摘要/实体/概念/对比）＋ 交叉引用 | **是** | 承重事实级（逐字回指 raw） | 弱（靠 Lint） | **高**（人可读 markdown） | **高**（每源 10-15 页） | Gist（许可未声明） | **模式可借鉴**，需自建接地校验 |
| NotebookLM | 源集 ＋ 引用 | 是（报告可回灌） | 句级内联引用 | 中 | 高 | 中 | 闭源 | 引用/拒答/回灌三机制可借鉴 |
| Gemini 接地 | 搜索/自有搜索结果 | 否（单次） | 元数据级 | 实时 | 中 | 低 | 闭源 | 泛化＋溯源；不适合离线优先 |
| mem0 | 向量 ＋ 编辑决策 | 是 | 事实级（抽取来源） | 中 | 低 | 中（LLM 抽取） | Apache-2.0 | 借鉴 ADD/UPDATE/DELETE 决策枚举 |
| Graphiti / Zep | 双时态实体图 | 是 | 边级 | **强（双时态）** | 中 | 高 | Apache-2.0 | 借鉴 valid_at/invalid_at ＋ 真值免责声明 |
| HippoRAG | KG ＋ PPR | 是 | 段落级 | 中 | 低 | 高 | 论文 | 借鉴一步联想检索 |
| GraphRAG / STORM | 社区摘要 / 带引用长报告 | 是 | 引用级 | 中 | 中 | 高 | MIT | 借鉴「先摘要后检索」与报告回流 |
| Letta / MemGPT | core＋archival＋recall | 是 | 自管换页 | 中 | **高**（文本块） | 中 | Apache-2.0 | 借鉴自管上下文换页 |
| MemOS / MemoryOS | 三级记忆系统 | 是 | 视实现 | 中 | 中 | 中 | 论文 | 分层口径参考 |
| A-MEM | 笔记自动链接演化 | 是 | 笔记级 | 中 | 高 | 中 | 论文 | 借鉴「笔记互链 ＋ 演化」 |
| LangMem | 框架内建记忆 | 是 | 视实现 | 中 | 高 | 中 | MIT | 机制参考，不必引框架 |
| Titans / Larimar | **权重内**长期记忆 | 是（权重） | 无（不可逐条溯源） | 无 | **低** | 训练级 | 论文 | **研究阶段**，与租户隔离相斥 |
| sleep-time compute | 离线预计算 | 是 | 取决于产物 | 中 | 中 | 闲时成本 | 论文 | **可工程化**：映射到 memory.dream |

---

## 4. 对 Marguerite 的落地建议

### 4.1 分层架构（在既有 8/9 层上做增量，不推翻）

| 层 | 职责 | 存储 | 读写路径 | 现状落点 |
|---|---|---|---|---|
| L0 感知 | 当前会话上下文 | 会话 JSON 台账 | 每轮 | memory/sensory.rs（已具备） |
| L1 短期 | 跨会话原文召回 | SQLite FTS5（分词副本 search_text） | 查询侧 | memory/short_term.rs（已具备） |
| L2 情景 | 发生过的事（episode）：一次会话的浓缩 Observation | SQLite memory_item（类型化） | 会话落盘时沉淀 | memory/compact.rs（Observation 已有） |
| L3 语义/知识 | **实体页 / 概念页 / 对比页 / overview / synthesis** ＋ 交叉引用 ＋ 矛盾标注 | kb/page ＋ kb/page_link ＋ kb/fact_edge（双时态） | 入库时编译，查询时按需 | kb/wiki.rs（Repo Wiki 雏形）＋ kb/knowledge_card.rs |
| L4 程序性/经验 | 可复用做法与踩坑（带审批与版本） | experience 台账 | 轨迹蒸馏后写入 | memory/experience.rs（已具备；置信度恒 0.6、来源指针缺失待补） |
| L5 巩固 | 闲时把原始资料编译成 L3、蒸馏轨迹成 L4 | 复用 memory.dream 通道 | 空闲/定时 | memory.dream ＋ Python 侧车（默认关，需显式开启） |
| L6 权重侧 | in-weight 长期记忆 | — | — | **不做**（隔离相斥 ＋ 无基建） |

### 4.2 存储选型

- **主选：SQLite 单库 ＋ 表族**（与 core/src/memory/mod.rs 的 WAL ＋ busy_timeout 策略一致）：memory_item（情景/语义条目）、memory_page（知识页）、memory_page_link（页间引用/交叉引用）、memory_fact（实体-关系边 ＋ valid_at/invalid_at 双时态）、memory_event（只追加时间流水，对应 log.md）、memory_grounding（事实→raw 证据锚点）。
- **向量**：保留现有 256 维特征哈希作为**保底**（零依赖、可离线），但显式标注其语义上限；若要上真嵌入，优先评估 **sqlite-vec**（随 SQLite 走，避免引入独立服务），且必须先跑离线收益实测再替换默认路径——**不要**在没有实测的情况下把 real-embed 提为默认。
- **检索**：FTS5（jieba 分词副本）＋ 稀疏指纹（memory/flyhash.rs）＋ BM25/向量 RRF 融合，必要时在 P1 加 cross-encoder 精排（离线小模型）。
- **图**：kb/graph.rs 现状为共现统计图；升级路径是**新增 LLM 三元组抽取表**，与共现图并存（不要原地改语义，避免既有回归）。
- **不引入**：外部向量数据库、云端记忆服务、训练侧车改造（均与本地优先 ＋ 离线可降级冲突）。

### 4.3 关键接口（沿用现有 RPC 命名与台账口径）

| 接口 | 作用 | 关键参数/返回 | 复用/新增 |
|---|---|---|---|
| memory.save | 沉淀一条情景/语义条目 | 必带 owner_id（新增）、source_pointer（补来源指针）、evidence | 扩展现有 |
| memory.search / memory.list | 召回 | 入参必带作用域；返回沿用 MemoryCandidate ＋ MemoryRecallLedger | 扩展现有 |
| kb.wiki.generate | 生成/刷新**资料编译页**（非仅 Repo Wiki） | 入参 source_ids、budget；返回页列表 ＋ 接地失败清单 | 扩展现有 |
| kb.cards.compile / kb.cards.lint | 编译/巡检知识卡 | lint 需报：矛盾、过期论断、孤儿页、缺页概念、缺交叉引用 | 复用并扩检项 |
| kb.evidence.get | 按锚点回读原文片段 | 复用 EvidenceAnchor 六维定位 | 复用 |
| kb.fact.upsert / kb.fact.timeline | 写入/时间线查询双时态事实 | valid_at / invalid_at、真值免责声明随返回透出 | 新增 |
| kb.graph.view / kb.graph.related | 图谱导航 | 扩展为实体-关系图 | 扩展 |
| memory.dream / router.selflearning.status | 闲时巩固 | 需能按租户/项目分片执行与计费归属 | 复用 |
| memory.inject.last | 召回台账（观测入口） | 保持 kept / dropped_budget 逐条归因 | 复用 |
| kb.cards.lint（作为 wiki.lint 入口） | 知识库健康巡检 | 与卡片 lint 合并，避免双入口 | 复用 |

### 4.4 用户级隔离（本次最优先的缺口）

1. **写入侧强制**：memory.save / kb.* 写入口必须携带 owner_id（用户标识），缺失即拒绝（默认拒绝，而非默认放行——与 PG RLS 的 default-deny 同构）。
2. **读取侧强制**：RecallScope 从 {Legacy, Bot(id)} 扩展为 {Legacy, User(id), Bot(id), Project(id)}，includes() 同时校验 owner_id 与 agent_id；查询构造处**强制**注入作用域，禁止「无作用域全表扫」路径。
3. **分层继承**：用户级 > 项目级 > 全局；项目级条目显式标记可共享性，默认私有。
4. **检索层兜底**：即使上层漏传作用域，检索 SQL 也必须带 owner_id ＝ ? 谓词（双保险）。
5. **负向测试**：同库两个 owner，各自写入敏感条目，互相检索 → 命中数必须为 0；此测试应进 CI 门禁。

### 4.5 优先级

| 优先级 | 事项 | 依赖 | 验收锚点 |
|---|---|---|---|
| **P0** | 用户级隔离（owner_id 贯穿 ＋ RecallScope 扩展 ＋ default-deny ＋ 负向测试） | 无 | 跨租户泄漏率 ＝ 0 |
（边界：本行是建议目标而非实测结果；另经 2026-12-06 复核，代码与文档一致为「7 层记忆 + 1 层经验 = 8 层」，未找到 9 层记忆的证据，该冲突项未证实。）

| **P0** | 记忆/知识库口径统一（8 层 vs 9 层）、source_pointer 与置信度补齐 | 无 | 文档与代码口径一致；条目来源指针非空率 100% |
| **P1** | 「资料 → 编译页」管线：raw 不可变源 ＋ 接地不变量 ＋ 矛盾标注 ＋ lint | kb/knowledge_card.rs、kb.evidence.get | 接地覆盖率、lint 检出率（§5） |
| **P1** | 双时态事实表 ＋ 时间线查询 ＋ 真值免责声明 | 新表 | 冲突裁决可回放 |
| **P1** | 记忆召回台账扩展到「按层归因 ＋ 租户维度」 | 现有 ledger | 注入精度/误注入棘轮不劣化 |
| **P2** | 闲置巩固（memory.dream 分片化：按租户/项目编译页与蒸馏轨迹） | 侧车 cadence | 巩固产出页/条的接地率 |
| **P2** | 检索精排（离线 cross-encoder）＋ 稀疏检索升级 | 嵌入基线实测 | hit@k 提升幅度 |
| **P3** | 权重侧记忆 | 训练基建 | **暂不启动**（与隔离目标相斥） |

---

## 5. 验收指标建议（可观测、非代理量）

| 指标 | 定义 | 采集点 | 现状基线（来源） | 目标方向 |
|---|---|---|---|---|
| 召回命中 hit@k | 真命中条目在 top-k 中的比例 | recall_probe 回归 | 45 条正向 prompt，旧快照/无界/600 字有界/仅兜底 hit@5 ＝ **18/34/32/26**（docs/memory.md） | 仅兜底方案 ≥ 上界且不牺牲精度 |
| 注入精度 | 注入条目中被判定为相关的比例 | memory.inject.last | 宏平均 **0.7083 / 0.6111 / 0.6077 / 0.6154**（同上） | 不低于当前最好档 |
| 负向误注入 | 12 条负向 prompt 中被错误注入的条数 | 同上 | **2 / 5 / 5 / 5**（同上） | **≤ 2**（该门槛当前未达成 → 相关层默认关闭） |
| 跨租户泄漏率 | A 用户检索命中 B 用户条数 / 总命中 | 新增负向 CI 测试 | 无基线（功能不存在） | **必须为 0** |
| 接地覆盖率 | 承重事实可逐字回指 raw 的比例 | kb.cards.lint / kb.evidence.get | 无基线 | 越高越好；低于阈值即阻断发布 |
| 矛盾标注召回率 | 人工制造冲突中被 lint 检出的比例 | kb.cards.lint | 无基线 | 越高越好 |
| 库外拒答正确率 | 库外问题正确拒答率 / 误拒率 | 对话回归集 | 无基线 | 双高（NotebookLM 式显式拒答） |
| 记忆压缩收益 | discovery_tokens − read_tokens | TokenEconomics | 允许为负、如实计量 | 差值 > 0 才算收益 |
| 注入预算占用 | 非感知记忆实际占 1200 预算比例 | memory.inject.last | 总量 1200 估算 token（docs/memory.md） | 不超预算；层间配额可解释 |
| 分层召回时延 | 各层检索 p95 | memory/bench27a.rs | 目标：分层检索总耗时 < 100ms、长期检索 < 100ms（docs/memory.md 性能表） | 达标且随库规模不退化 |
| 每会话记忆成本 | 每会话因记忆新增的 token / LLM 调用 | 侧车 turn 记录 | 无基线 | 随会话增长呈次线性 |
| 巩固产出有效性 | 巩固生成的页/条中被后续真实查询命中率 | memory.dream 产出表 | 无基线 | 越高越好；过低则说明巩固方向错 |

使用纪律：每条指标必须能落到**一个具体的 RPC / 台账 / 测试**上；凡是无法回指到现有采集点的数字，一律不得写入验收结论（沿用仓库「无新鲜验证证据不得声称完成」的纪律）。

---

## 6. 未覆盖与待验证

**一手来源直取失败（已降级，结论按降级口径使用）**

- support.google.com/notebooklm/answer/16179559 连续 3 次网络失败 → NotebookLM 的引用/拒答/私有性表述来自**检索快照**，非逐字直取；URL 已给出以便复核。
- qdrant.tech/documentation/concepts/multitenancy/ 返回 404 → 多租户向量库的官方模式**未找到可核验来源**；§2.5 改用 PostgreSQL RLS 官方文档作为隔离模式来源。
- api.github.com/gists/442a6bf555914893e9891c11519de94f 返回 Server Error → Gist 的星数/评论数/创建时间**未核验**；日期仅由 Gist 内示例日志 2026-04-02 间接反映（二手称发布于 2026-04-04，未采信为事实）。

**结论强度不足、需进一步核验的项**

- Sakana「Memory Layers / Continuous Memory Machine」：**未找到可核验一手来源**（sakana.ai 首页直取未在返回中给出该文章链接；仅有二手转述与官方 X 转发短链），故本文未据其下结论。
- NotebookLM 的**内部机制**（检索器结构、分块、是否有图/RRF、拒答阈值）闭源未公开 → §2.2 只作产品行为证据，不作机制来源。
- mem0 / Graphiti / Letta 的实现细节仅到 README 与论文摘要级，**未逐文件读源码**；其内部是否满足本仓所需的「页级接地 ＋ 双时态 ＋ 跨租户隔离」**未核验**。
- qmd（MIT，31,899★）的混合 BM25/向量 ＋ LLM 重排能力来自其仓库描述与 Gist 提及，**未实测**。

**本仓侧待确认（只读结论，未跑任何构建/测试）**

- 层数口径冲突：docs/memory.md 称 8 层，core/src/memory/layers.rs 的 FLOOR_ORDER 被既有设计文档记为 9 层 → 需以代码为准统一。
- memory/promote.rs 的 7 天半衰期 retention **唯一调用在测试**（据 docs/design/2026-12-03-memory-liveness-architecture.md §1.1），即「衰减」目前**未真正接线**；memory/temporal.rs 自认尚未接线、callers 0 命中 → 双时态与衰减是**设计存在、生产未生效**。
- memory/experience.rs 抽取产物存在来源指针缺失、置信度恒 0.6、status=draft、validated=0（同设计文档 §1.2）→ 程序性记忆尚不可用于生产注入。
- 中文语义嵌入真实收益**未实测**（real-embed 为可选 feature 且离线不可用）→ 任何「换嵌入即提质」的结论都不成立。
- 本仓现状数字引自 docs/memory.md 与 docs/design/2026-12-03-memory-liveness-architecture.md（后者自述为**设计文档**，非实测报告）；本次受约束**未运行** cargo/npm/pytest/verify.sh，故未取得新的构建/测试证据。

**范围外（本报告未覆盖）**

- 多模态记忆（图像/音频/视频的 embedding 与检索）在本仓的实际需求与可行路径。
- 跨设备/跨端（桌面壳 / Web / 移动端）记忆一致性协议与冲突合并策略。
- 企业版多租户的计费归属与数据导出/删除（GDPR 式遗忘请求）在记忆层与权重层的双重语义。

---

## 附：本报告的引用清单（一手优先）

- Karpathy, LLM Wiki（Gist 原文，已直取）：https://gist.github.com/karpathy/442a6bf555914893e9891c11519de94f
- qmd（本地 markdown 混合检索，MIT）：https://github.com/tobi/qmd
- NotebookLM 发布博客：https://blog.google/innovation-and-ai/technology/ai/notebooklm-google-ai/
- NotebookLM Deep Research 博客：https://blog.google/innovation-and-ai/models-and-research/google-labs/notebooklm-deep-research-file-types/
- NotebookLM 聊天与引用帮助页【二手快照】：https://support.google.com/notebooklm/answer/16179559
- Gemini 接地（Google Search）：https://docs.cloud.google.com/gemini-enterprise-agent-platform/models/grounding/grounding-with-google-search
- Vertex AI 接地（自有 Search API，最多 10 个接地源）：https://docs.cloud.google.com/vertex-ai/generative-ai/docs/grounding/grounding-with-your-search-api
- Anthropic《Effective context engineering for AI agents》：https://www.anthropic.com/research/effective-context-engineering-for-ai-agents
- MemGPT：https://arxiv.org/abs/2310.08560　｜　Sleep-time Compute：https://arxiv.org/abs/2504.13171
- Titans：https://arxiv.org/abs/2501.00663　｜　Larimar：https://arxiv.org/abs/2403.11901
- Generative Agents：https://arxiv.org/abs/2304.03442　｜　A-MEM：https://arxiv.org/abs/2502.12110
- HippoRAG：https://arxiv.org/abs/2405.14831　｜　SPLADE：https://arxiv.org/abs/2107.05720
- Zep：https://arxiv.org/abs/2501.13956　｜　Zep Facts 文档：https://help.getzep.com/facts.md
- Mem0：https://arxiv.org/abs/2504.19413　｜　MemOS：https://arxiv.org/abs/2505.22101　｜　MemoryOS：https://arxiv.org/abs/2506.06326
- LoCoMo：https://arxiv.org/abs/2402.17753　｜　LongMemEval：https://arxiv.org/abs/2410.10813
- 稀疏随机嵌入设计分析：https://arxiv.org/abs/2501.14741
- BM25/PRF：https://doi.org/10.1561/1500000019　｜　RRF：https://doi.org/10.1145/1571941.1572114
- Ebbinghaus 复现（PLOS ONE 2015）：https://doi.org/10.1371/journal.pone.0120644
- 间隔效应元分析（Cepeda 2006）：https://doi.org/10.1037/0033-2909.132.3.354
- 环境上下文依赖记忆元分析（Smith & Vela 2001）：https://doi.org/10.3758/bf03196157
- PostgreSQL Row-Level Security：https://www.postgresql.org/docs/current/ddl-rowsecurity.html　｜　pgvector：https://github.com/pgvector/pgvector
- H2O：https://arxiv.org/abs/2306.14048　｜　SnapKV：https://arxiv.org/abs/2404.14469　｜　StreamingLLM：https://arxiv.org/abs/2309.17453　｜　PyramidKV：https://arxiv.org/abs/2406.02069
- 项目仓库（许可与活跃度取自 GitHub REST API，2026-12-06 实测）：https://github.com/mem0ai/mem0 ｜ https://github.com/getzep/graphiti ｜ https://github.com/letta-ai/letta ｜ https://github.com/langchain-ai/langmem ｜ https://github.com/topoteretes/cognee ｜ https://github.com/microsoft/graphrag ｜ https://github.com/stanford-oval/storm
