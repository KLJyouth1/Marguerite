# 03 · 能力对标：抓取 / 搜索 / 检索 / 长文 / 提示词 / 编排 / 信息整理

> **性质**：只读联网深度研究。本文件是本次会话的唯一可写产物。
> **日期**：2026-12-06
> **取证方法**：所有标杆机制均来自公开一手来源（官方文档 / 官方新闻稿 / 论文 / 可信二手评测），并在正文中附 URL。
> 凡本次未取到可核验来源者，一律显式标注「未找到可核验来源」，不做推断性编造。
> **仓库基线**（本报告对差距点的判断基于对 Marguerite 现存代码的只读勘察，非推测）：
> `core/src/tools/builtin/web.rs`（`web_fetch` / `web_search` / `http_request` / `shell_exec`）、
> `core/src/tools/builtin/web_search.rs`（搜索实现与质量门禁）、
> `core/src/browser/`（内置可控浏览器）、
> `core/src/research/pipeline.rs`（`decompose_query` → `search_and_extract` → `synthesize_report` → `run_pipeline`）、
> `core/src/orchestration/`（`Orchestrator` / `TaskAnalysis` / `SubtaskSpec` / `dag.rs`）、
> `core/src/plan/runner.rs`、`core/src/memory/`、`core/src/kb/`、
> `webui/src/views/`（41 个视图，含 `TeamBoardView.vue` 的 kanban + waiting/running/finished/failed 状态机）。

---

## 1. 结论摘要

1. **七项能力里，Marguerite 已有「零件」但缺「产品契约」。** 现存代码已含网页正文抽取、联网搜索、研究分解、编排 DAG、计划执行、记忆/知识库、看板视图；真正缺的不是函数，而是每项能力对外的**结构化输出契约 + 可观测验收指标 + 显式运行约束**。本报告的落地建议因此以「加契约」为主、以「换引擎」为辅。

2. **抓取的最大缺口是「一次读多 URL」与「抓取状态回执」。** Gemini 的 URL Context 工具允许把若干 URL 交给模型直接跨页比对、抽取、合成，响应里带 `url_context_metadata` / `url_retrieval_status`；Marguerite 的 `web_fetch` 一次一 URL、`max_chars` 默认 8000 截断、**没有跨 URL 合并语义，也没有「抓到了什么/为什么失败」的结构化回执**。这是七项里最容易补、收益最直接的一项。

3. **搜索的缺口不是「能不能搜」，而是「档位与溯源」。** 豆包把「联网搜索 / 深度搜索」做成两档并支持同上下文追问收敛；元宝搜索重做了整条搜索管线（查询理解 → 检索 → 排序 → 成答）并接入 157 个权威信源、答案与广告分离；秘塔则提供简洁/深入/深度研究三档。Marguerite 现有 `web_search` 是单次、无档位、结果为 title/url/snippet 三元组，**没有逐句引用锚点**。

4. **检索的缺口是「结构化答案」而非「找得到」。** 秘塔的核心不是搜索引擎，是**结构化答案引擎**：结论先行的正文 + 自动大纲 + 思维导图 + 对比表格 + 每条结论可点击来源角标。Marguerite 的 `research/pipeline.rs` 有 `Source` 结构与 `synthesize_report`，但检索目标来自内部 `kb` 而非公网，且**输出无 schema 契约**（不保证有大纲、不保证逐句可溯源）。

5. **长文提炼应走「检索 + 压缩 + 证据链」，而非硬追 200 万字窗口。** Kimi 的 200 万字无损上下文来自模型层原生重设计（不走滑动窗口/降采样），Marguerite 无自研模型，**直接对标不可行**；可行对标是它的**产品形态**：批量精读数百文件 + 自然语言跨文件筛选 + 主动搜索的多份材料作为统一上下文再推理。开源侧 `microsoft/LLMLingua`(MIT) 做提示词压缩、`docling`(MIT)/`MinerU` 做文档结构化、`Kimi-K2`(Modified MIT) 可自托管。

6. **提示词工程的真正标杆是「指令层次 + 四要素契约 + 可评测」，不是「写 prompt 的技巧」。** OpenAI 的 Instruction Hierarchy 论文给出 system > user > tool-output 的显式优先级模型（对抗提示注入）；Codex 官方最佳实践要求提示含 Goal / Context / Constraints / Done-when 四要素，并有 Plan 模式、`AGENTS.md`、Skills、Subagents 的分层。Marguerite 缺**提示词静态校验、版本化与回归评测**。

7. **子智能体编排：Coze 仍是「人工在画布上搭」，「自动生成编排」在标杆侧基本是空白——这是 Marguerite 的差异化窗口。** Coze 的真实机制是低代码工作流 + 节点类型库（选择器/循环/批处理/变量聚合/代码/数据库/知识库）+ 发布态 + 同步/异步双形态（10 分钟 vs 24 小时超时）+ 消息卡片绑定。Marguerite 的 `orchestration/` 有 DAG 与任务分析但**没有可视化 DSL、没有发布/版本语义、没有并发上限治理**。

8. **信息整理是七项里 Marguerite 差距最大、但开源供给最成熟的一项。** 现存 `TeamBoardView.vue` 的 kanban 绑定在「智能体团队成员」上，不是通用数据库对象。飞书多维表格（grid/kanban/gallery/gantt/form 五种视图、200 视图上限）、Notion（2025-09-03 起 data source 模型）、Trello（Custom Fields 已从 Power-Up 升为 API 核心组件）共同定义了「**同一批对象 × 多视图投影 × 字段类型系统 × 状态流转事件**」这套模型。开源侧 Plane / AppFlowy / Vikunja（AGPL-3.0）、Wekan（MIT）、NocoDB、Focalboard 全部现成。

---

## 2. 逐项调研

### 2.1 抓取 / 网页理解 —— 对标 Google Gemini

#### 标杆机制

**（a）Gemini 内置工具矩阵中的 URL Context**

Gemini 官方工具文档把 URL Context 列为内置工具之一，官方描述为："Direct the model to read and analyze content from specific web pages or documents"，用例是 "Answering questions based on specific URLs or documents, retrieving information across different web pages"。同页并列的其他工具为 Google Search、Google Maps、Code Execution、Computer Use、File Search、Tool Retrieval。

URL Context 工具页明确四种使用模式：抽取数据（价格、名称、关键发现）、跨源比对（多份报告/文章/PDF 的差异与趋势）、多源合成（摘要、博客、报告、测试题）、代码与技术内容分析（GitHub 仓库或技术文档）。调用方式是**在提示里直接给出 URL**，模型自己去取；**也可与 Grounding with Google Search 组合使用**。响应中带回 `url_context_metadata`，其 `url_retrieval_status` 取值形如 `URL_RETRIEVAL_STATUS_SUCCESS`，即**抓取状态随响应返回**，失败可归因。

计价上，Google Search grounding 按 grounded prompt 计（Gemini 2.5 为 $35 / 1,000，Gemini 3 及更新为 $14 / 1,000 次搜索请求）；URL Context 则按输入 token 计费。这说明二者在产品上是**两种不同代价的「取信息」方式**。

> 来源：https://ai.google.dev/gemini-api/docs/tools ；https://ai.google.dev/gemini-api/docs/url-context （中文镜像 https://docs.cloud.google.cn/gemini-enterprise-agent-platform/models/url-context ）

**（b）Deep Research：计划 → 执行 → 识别知识缺口 → 再搜 → 出报告**

Deep Research 的开发者描述给出了闭环的四个动作："formulates queries, reads results, identifies knowledge gaps, and searches again"，并对每条论断做 granular sourcing。产品面：运行于 Gemini 3，**可浏览多达数百个网站**，产出多页报告并附原始来源链接，可转音频概览；**单份报告约 5–10 分钟**；Google Search 作为默认来源，可由站点方用 Google-Extended 控制是否用于 grounding。2024 年 12 月随付费订阅推出，2025 年 3 月向免费用户每月开放若干次，**2025 年 12 月起通过 Gemini API 提供**。

Gemini Enterprise 的 Deep Research 则把上述闭环做成了**可编程 API**：`streamAssist` 传入 `agentsSpec.agentId = "deep_research"`、`toolsSpec.webGroundingSpec`（公网）与 `toolsSpec.vertexAiSearchSpec`（私有数据源）；响应里 `replies[]` 出现 `contentMetadata.contentKind = "RESEARCH_PLAN"` 的对象——**研究计划本身作为结构化产物返回**，用户可编辑后再触发 "Start Research" 继续。

> 来源：https://webserv.io/?p=29955 （二手，对机制描述较细）；https://www.edgepedia.org/zh/gemini-deep-research （二手）；https://docs.cloud.google.com/gemini/enterprise/docs/research-assistant （一手，Gemini Enterprise 官方文档，含 API 调用与响应字段）

#### 我们可借鉴什么

1. **把「抓 URL」从工具升格为「URL 上下文」能力**：接受一组 URL → 统一抽取 → 以单个上下文块交给模型 → 支持跨源比对/合成，而不是让模型自己去 loop 调 `web_fetch`。
2. **抓取状态回执标准化**：抽出 `url_retrieval_status` 式的枚举（成功 / 超时 / 被 SSRF 拦截 / 解析失败 / 空正文），随结果回传，让模型和用户都能知道「这一页到底拿到了没有」。
3. **研究计划作为一等产物**：像 `contentKind: "RESEARCH_PLAN"` 那样，把「打算查什么」显式返回并允许用户编辑后再执行——这与 Marguerite 已有的 `plan/runner.rs` 天然契合，缺的是**计划的结构化表达与「计划→批准→执行」的 UI 契约**。
4. **分档研究强度**：简单问题直接搜+答，复杂问题才走多轮检索，避免所有请求都付 Deep Research 的成本。

#### 开源替代

| 组件 | 仓库 | 许可证 | 用途 |
|---|---|---|---|
| Crawl4AI | https://github.com/unclecode/crawl4ai | Apache-2.0 | 为 LLM 设计的爬取，输出干净 Markdown，支持深度爬取与多源合并 |
| Firecrawl | https://github.com/mendableai/firecrawl | **AGPL-3.0**（LICENSE 首行 "GNU AFFERO GENERAL PUBLIC LICENSE"） | 爬取 + 结构化抽取服务；**AGPL 对闭源分发有传染性，商用需谨慎** |
| Jina Reader | https://github.com/jina-ai/reader | Apache-2.0 | `r.jina.ai` 免 key 正文读取，部署简单 |
| Mozilla Readability | https://github.com/mozilla/readability | Apache-2.0 | 正文抽取（Marguerite 已内置同风格实现，此处可作对照基线） |
| trafilatura | https://github.com/adbar/trafilatura | Apache-2.0 | 文本 + 元数据抽取，带正文密度/链接密度启发式 |
| Docling | https://github.com/docling-project/docling | MIT | PDF/Office → 结构化 Markdown/JSON，保留版面与表格 |
| MinerU | https://github.com/opendatalab/MinerU | Apache-2.0 + **附加商业条款**（LICENSE.md 首句 "MinerU is licensed under Apache License 2.0 and is subject to the additional terms below"） | 中文复杂文档解析（扫描件、公式、表格） |

> 许可证核对方式：GitHub API `/repos/{owner}/{repo}` 的 `license.spdx_id`，并对非标准项直接抓取 `raw.githubusercontent.com/{repo}/{branch}/LICENSE` 首行核对；交叉用 shields.io `/github/license/{repo}.json` 复核。

#### 局限

- Firecrawl / MinerU 的许可证都带附加条款，**不适合作为 Marguerite 闭源分发的直接依赖**；Apache-2.0 的 Crawl4AI / Jina Reader / Readability / trafilatura / Docling 更安全。
- Deep Research 的「数百网站」与「5–10 分钟」是 Google 自述的产品能力，本次未取得可独立复核的第三方测量数据，**不宜作为对标基线数字**。
- Gemini「1M 上下文」的具体官方口径本次未取到一手来源；可核验的只是定价页存在 >200K 输入 token 档（Gemini 3.1 Pro 输入 $2 / 1M（≤200K）与 $4 / 1M（>200K）分档）——**「1M 上下文」标记为待核验**。

---

### 2.2 搜集与搜索总结 —— 对标 字节豆包、腾讯元宝

#### 标杆机制

**（a）元宝搜索（腾讯，2026-11-11 发布，独立站 so.qq.com / QQ 浏览器可切换）**

腾讯官方口径：元宝搜索**基于元宝助手背后的大模型能力重做了整条搜索管线**——从查询理解、检索、排序，到答案如何组织成文；索引规模为**数千亿页面**；覆盖范围包括开放网络、**腾讯生态内容（微信公众号、视频号、腾讯新闻）**与**学术文献**；结果优先给**权威机构与官方信源，接入 157 个权威信源并显示引用**；**广告与答案明确分离**，并提供「折叠广告」选项；学术内容把论文结论用平实语言总结、**同时保留原始证据**，并支持英文标题/摘要一键翻译；支持打字/语音/拍照检索，支持 AI 模式下的追问；腾讯称使用**递归自我改进机制**从真实使用与反馈中发现问题并持续改进（**但未说明其工作方式与防护措施**）。

腾讯未披露：底层模型、答案内部是否可能插入广告、是否有独立 App / 是否在中国大陆以外可用、使用量数据。

> 来源（一手官方新闻）：https://news.qq.com/rain/a/20261111A0ELM200 （腾讯新闻，标题《腾讯推出全新搜索产品"元宝搜索"：权威信源､广告克制与独家腾讯生态内容》）；https://news.qq.com/rain/a/20261112A0DEM000 ；https://m.tech.china.com/article/20261112/202611121977247.html
> 来源（可信报道）：https://pandaily.com/tencent-yuanbao-search-standalone-ai-search-so-qq-com ；https://www.llms.blog/posts/tencent-yuanbao-search-ai-search-engine-so-qq-com

**（b）豆包（字节跳动）**

豆包把搜索做成**两档显式模式**：**联网搜索**（实时抓取网页，适合时效性内容）与**深度搜索**（多轮检索并汇总来源，适合多源交叉验证）。交互上：回答下方有**可点开的引用角标**指向原始网页；支持**同上下文内追问收敛**（如「只看前三名」「换成柱状图」）；上传资料支持**多文件同时解析**；办公场景有「长文档一键提炼重点与待办事项」；智能体侧支持**角色设定 + 知识范围 + 执行流程 + 输出格式**的可复用模板，可挂载 **Skills 技能**（联网搜索、文件解析、表格处理），并支持**定时任务**（按频率自动执行并推送）。

> 来源：https://www.volcengine.com/article/39677 （火山引擎官方文章《豆包联网搜索中文支持怎么样?能力与场景全解析》）
> 说明：本次检索到的 `doubaoes.com.cn` 为第三方镜像站，其宣称的「3.82 亿 MAU」「50 万亿+ 日均 Token」等数字**来自该站自述，本次未找到字节官方可核验来源**，故不作为对标基线。

#### 我们可借鉴什么

1. **搜索分档**：把「一次搜索」和「多轮深度搜索」做成用户可选的两档，深度档内部执行「分解 → 并行检索 → 缺口再搜 → 汇总」，并把**每轮检索的中间发现作为流式事件回传**（Marguerite 的 `web_search` 目前只有单次无档位）。
2. **引用角标成为一等产物**：不仅返回 url，而是让**输出中的每个事实断言都绑定一个 source id**，前端渲染成可点角标。这是「答案可验证」的最小充分条件。
3. **同上下文追问收敛**：当前轮的检索结果、已选来源、已排除来源应进入下一轮上下文，使「只看前三名」这类追问不需要重述背景。
4. **「答案与商业位分离」**：对 Marguerite 的等价要求是**「答案正文与工具日志/调试信息分离」**——当前 `web_search` 的失败信息以中文整句回显给模型（见 `web_search.rs` 的「请调整检索词」提示），这在产品面上应与用户可见答案分离。
5. **定时/周期性的搜集编排**：豆包把它做成「技能 + 定时任务」的组合。Marguerite 侧需**先核验** `webui/src/views/CronView.vue` 是否真有执行闭环，再谈对齐。

#### 开源替代

| 组件 | 仓库 | 许可证 | 用途 |
|---|---|---|---|
| SearXNG | https://github.com/searxng/searxng | AGPL-3.0 | 自建元搜索，可聚合多个引擎、可换引擎与权重 |
| open_deep_research (LangChain) | https://github.com/langchain-ai/open_deep_research | MIT | 多步研究智能体的完整参考实现（搜索/反思/引用） |
| GPT Researcher | https://github.com/assafelovic/gpt-researcher | Apache-2.0 | 自主研究代理，产出带引用的报告 |
| LightRAG | https://github.com/HKUDS/LightRAG | MIT | 图增强检索，把检索与多跳推理合并 |
| GraphRAG | https://github.com/microsoft/graphrag | MIT | 社区摘要 + 全局检索，适合「整库归纳」类问题 |

商用 API（**非开源，需付费**）：Tavily、Serper、Brave Search API、Exa。

#### 局限

- **国内生态语料不可得**：微信公众号/视频号/腾讯新闻/学术库（CNKI 万方）均无公开可接入的检索 API。Marguerite 若要「中文资讯源」覆盖，只能依赖通用搜索引擎的可达面，这是**结构性差距**，短期无解。
- 学术分区筛选（中科院分区/JCR/SCIE/EI）依赖**订阅级学术库**，无开源等价。
- 4get、YaCy 等元搜索项目本次**未取到可核验的许可证来源**（shields.io 返回 "repo not found" / 仓库根目录无 LICENSE 文件），**故不列入推荐**。

---

### 2.3 检索 —— 对标 秘塔 AI 搜索

#### 标杆机制

秘塔（MetaSo，上海秘塔网络科技有限公司，2024 年 3 月上线，官网 `metaso.cn`）的官方首页定位文案为 **「没有广告，直达结果」**，并在首屏直接提供**上传文件、API、新建自定义技能、视频生成**四个入口——注意「新建自定义技能」说明它已把「技能」做成一等概念。

其产品机制被评测站描述为六块能力：

1. **结构化答案引擎**：不返回链接列表，直接输出逻辑清晰的回答，并**按需自动生成大纲、思维导图、对比表格**。
2. **多模式强度切换**：输入框正下方三档——**简洁 / 深入 / 深度研究**；配套范围有全网、文库、学术、图片、视频、播客。
3. **学术与文库垂直检索**：学术模式覆盖数亿篇文献，支持中文库/英文库/PubMed/中科院分区/JCR/SCIE/EI 筛选；文库模式做全网文档的深度语义检索（行研、课件、论文）。
4. **可验证引文体系**：**每条关键结论带可点击来源角标**，可溯源到政府站、媒体、论文、白皮书。
5. **「先想后搜」协同架构**：小模型（集成 DeepSeek-R1 做深度推理）拆推理框架 + 秘塔自研模型做检索与整合，可在数分钟内分析数百个网页。
6. **一键导出与生态联动**：结果可导出 Word / PDF / 可视化网页，并可衔接「秘塔写作猫」二次编辑。

> 来源：https://metaso.cn/ （本次直接抓取首页，核验定位文案与四个入口）
> 二手评测：https://www.toolso.ai/tw/tool/metaso （三档深度与竞品对比）；http://www.ra0.cn/tools/metaso-ai （六块能力、先想后搜、导出）；https://www.chatglobal.com/ai-product-photography/index.php?_a=ai_index&f=detail&id=101&lang=zh-CN （来源溯源与可信度分析）；https://shuqian.oweidata.com/site/314
> **注意**：上述中文评测站均为二手来源；秘塔官方帮助文档本次未取到可核验 URL，机制细节以二手来源标注可信度。

#### 我们可借鉴什么

1. **答案是结构化对象，不是字符串**。至少三层：`结论摘要`（先行的短结论）+ `大纲/结构化分节` + `逐条论断 → 来源锚点`。这是与豆包/元宝/秘塔三类标杆的**共同交集**，也是最该先做的收敛点。
2. **思维导图式组织**：把「多来源结构化答案」渲染成可折叠的树。Marguerite 已有 `webui/src/views/GraphView.vue` 与 `KnowledgePagesView.vue`，说明渲染底座存在，缺的是**后端产出「树/大纲」这个数据形状**。
3. **「先想后搜」两阶段**：Marguerite 的 `research/pipeline.rs` 已有 `decompose_query(query, llm) -> Vec<String>`（子问题分解）与 `search_and_extract(sub_questions, kb)`。差距在于两点：(a) 检索目标被绑在内部 `kb` 上，公网搜索没有接进这条链；(b) 缺少「**识别知识缺口 → 二次检索**」这一 Deep Research / 秘塔共有的环节。
4. **强度分档应下沉为策略参数**：`简洁 / 深入 / 深度研究` 映射为（子问题数上限 × 每题召回条数 × 检索轮数 × 是否出大纲/脑图），做成可配置而非硬编码分支。
5. **导出**：结构化答案要能落地为 Word / PDF / 可视化网页。Marguerite 已有 PPT/媒体类工具链（`core/src/tools/code2video.rs`、`manim_video.rs` 等），复用成本低。

#### 开源替代

| 组件 | 仓库 | 许可证 | 用途 |
|---|---|---|---|
| markmap | https://github.com/markmap/markmap | MIT | 纯文本 → 思维导图（可折叠树渲染） |
| mermaid | https://github.com/mermaid-js/mermaid | MIT | 流程图/对比图/甘特，输出 SVG，适合「对比表格 + 结构图」 |
| Instructor | https://github.com/567-labs/instructor | MIT | 用 Pydantic 模型强制结构化输出 |
| Outlines | https://github.com/dottxt-ai/outlines | Apache-2.0 | 受约束解码，直接保证输出符合 schema |
| GraphRAG | https://github.com/microsoft/graphrag | MIT | 社区摘要支撑「整库归纳」型答案 |
| LightRAG | https://github.com/HKUDS/LightRAG | MIT | 图检索 + 多跳问答 |
| RAGFlow | https://github.com/infiniflow/ragflow | Apache-2.0 | 带引用的 RAG 引擎（文档解析 + 检索 + 引用） |
| Qdrant | https://github.com/qdrant/qdrant | Apache-2.0 | 向量库，供混合检索 |

#### 局限

- 秘塔的「数亿篇文献 + 分区筛选」**依赖付费学术数据库**，无开源等价，**不可对标**。
- 「先想后搜」里 DeepSeek-R1 是其**自选模型**，Marguerite 的模型层可插拔，可直接用同族模型复现该架构，无需抄其模型。
- 评测站提供的数字（如「数百网页」「2–3 分钟」）为**厂商/评测方口径**，本次无第三方独立复核。

---

### 2.4 长文提炼 —— 对标 Kimi

#### 标杆机制

Kimi（Moonshot AI / 月之暗面）的长上下文演进是**有据可查的产品事件链**：

- **2023 年 10 月**首发，宣称支持约 **20 万汉字无损上下文**。
- **2023 年 11 月**面向全社会开放；官方列举场景：专业学术论文翻译与理解、辅助分析法律问题、**一次性整理几十张发票**、快速理解 API 开发文档。
- **2024 年 3 月 18 日**宣布突破到 **200 万字无损上下文**并开启内测。官方明确说明**不走「滑动窗口」「降采样」等技术捷径**，而是从预训练、对齐到推理环节**原生重新设计**，以获得更好的长窗口无损压缩性能。不到半年提升 10 倍。
- **长文档产品形态**：官方演示包括上传几十万字的长篇教程、上传近百万字的中医诊疗手册、上传英伟达多年完整财报做财务研究、上传完整代码仓库并就结构提问；并称「**Kimi 现在能够一口气精读 500 个，甚至更多数量的文件**，帮助用户快速分析所有文件的内容，**并且支持通过自然语言进行信息查询和筛选**」（例：HR 从最近 500 份简历中筛出「有某行业经历 + 计算机类专业」）。
- **长上下文与搜索耦合**：官方指出 Kimi 主动搜索得到的多篇资料**会作为上下文的一部分交给模型推理**，因此长窗口才支撑得起高质量的搜索答案。
- **指令遵循**：多轮对话持续遵循用户指令；复杂指令有时长达几千、上万字。

> 来源：https://ex.chinadaily.com.cn/exchange/partners/82/rss/channel/cn/columns/snl9a7/stories/WS65f802d6a3109f7860dd5ed7.html （中国日报网，2024-03-18 官方沟通会内容）
> 来源：https://3w.huanqiu.com/a/04ef26/4HEu0Z22dwu?agt=20 （环球网：2023-10 首发 20 万汉字、2024-03 200 万字、火山引擎提供云服务支持）
> 模型开源：Kimi K2 — https://github.com/MoonshotAI/Kimi-K2 ，LICENSE 首行 "Modified MIT License / Copyright (c) 2025 Moonshot AI"

#### 我们可借鉴什么

1. **对标对象要换**：不是对标「200 万字窗口」（模型层不可控），而是 Kimi 的**产品形态三件套**——
   - **批量摄取**：一次精读数百文件（Marguerite 需做「批量文件 → 统一索引」入口）；
   - **跨文件自然语言筛选**：不是向量检索式的 top-k，而是「对这 500 份简历，找出满足 A 且 B 的」这种**组合条件抽取**；
   - **多份材料作为统一上下文再推理**：当前 `web_search` 的产出是「返回给模型的一段文本」，不是「注入上下文的证据集」。
2. **长上下文的真正杠杆是压缩而非窗口**：用 `LLMLingua` 做提示词压缩、`Docling`/`MinerU` 做结构化抽取，把「读 500 份文件」压成可承载的 token 预算，同时保留证据可回溯。
3. **超长复杂指令的分层预算**：Kimi 把「复杂指令长达几千上万字」作为一等场景。Marguerite 侧需要**显式 token 预算与截断策略**（system / developer / user / tool-output / 检索证据 各有配额），而不是把一切塞进同一个 prompt。
4. **仓库级代码理解**（Kimi 上传代码仓库并问答）是 Marguerite 的天然近邻场景——它的 `code` / `code_intel` 工具链与 `file_ops` 已具备基础，重点是**符号级索引而非纯文本切块**。

#### 开源替代

| 组件 | 仓库 | 许可证 | 用途 |
|---|---|---|---|
| LLMLingua | https://github.com/microsoft/LLMLingua | MIT | 提示词压缩，长上下文保信息密度 |
| Docling | https://github.com/docling-project/docling | MIT | PDF/Office → 结构化，保留表格与版面 |
| MinerU | https://github.com/opendatalab/MinerU | Apache-2.0 + 附加商业条款 | 中文复杂文档解析 |
| Unstructured | https://github.com/Unstructured-IO/unstructured | Apache-2.0 | 通用文档切分与元数据抽取 |
| Kimi K2 | https://github.com/MoonshotAI/Kimi-K2 | Modified MIT | 自托管长上下文开源权重 |
| LlamaIndex | https://github.com/run-llama/llama_index | MIT | 长文档切分/索引/查询编排 |
| Haystack | https://github.com/deepset-ai/haystack | Apache-2.0 | 文档处理与 RAG 管道，含组件化节点 |
| RAGFlow | https://github.com/infiniflow/ragflow | Apache-2.0 | 带引用的检索问答 |

#### 局限

- **「无损长上下文」是模型能力，不可通过工程复刻**；任何声称「我们也能 200 万字」的方案要么依赖外部长上下文模型（成本与数据出境风险），要么依赖压缩（有损）。本报告建议明确对标「产品形态」而非「窗口数字」。
- Kimi K2 为 **Modified MIT**（带额外条款），商用需逐条核对。
- Kimi 官方演示的「500 份简历筛选」效果**无公开评测分数**，本次亦未取到第三方基准。

---

### 2.5 提示词撰写 / 提示词工程 —— 对标 GPT 与 Codex 的提示词与指令层次

#### 标杆机制

**（a）Codex 官方最佳实践：四要素提示契约**

Codex 官方最佳实践给出的提示模板是四项：**Goal（想改什么/造什么）、Context（哪些文件、目录、文档、示例、错误与本任务相关，可 @ 提及文件）、Constraints（应遵循的规范、架构、安全要求、约定）、Done when（完成前什么必须为真，如测试通过、行为改变、bug 不再复现）**。官方说明这套结构的作用是「让 Codex 保持范围收敛、少做假设、产出更容易评审」。

同一文档给出的进阶机制：

- **Plan 模式**：`/plan` 或 Shift+Tab 切换；复杂/含糊任务先让它收集上下文、提问澄清、产出计划再动手。
- **「让 Codex 反问你」**：让模型挑战假设、把模糊想法逼成具体计划。
- **PLANS.md 模板**：长任务/多步任务可配置 Codex 遵循的执行计划模板。
- **AGENTS.md**：把有效提示模式固化下来，「把它当成给智能体看的开放格式 README」；不重复手打。
- **Skills**：把重复工作变成技能。**MCP**：接外部系统。**Scheduled tasks**：自动化稳定流程。
- 模型与推理档位选择也是提示工程的一部分（reasoning effort：Low/Medium/High/Extra High）。

> 来源：https://developers.openai.com/codex/learn/best-practices （OpenAI 官方）

Codex Prompting Guide（cookbook, gpt-5）则给出了**提示文本层面的具体格式规范**：关键词用字面量 bullet、不要与 `**` 混用；代码/多行片段用围栏代码块并尽量带 info string。

> 来源：https://developers.openai.com/cookbook/examples/gpt-5/codex_prompting_guide （OpenAI 官方；本次抓取被 403 拦截，标题与部分条目经搜索结果确认，**完整正文未取到**）

**（b）指令层次（Instruction Hierarchy）——提示注入的防御性模型**

OpenAI 论文《The Instruction Hierarchy: Training LLMs to Prioritize Privileged Instructions》明确主张：现代 LLM 的注入/越狱脆弱性，根源在于**模型常把 system prompt（应用开发者）与不可信用户文本视为同一优先级**。论文提出**指令层次**，显式定义「当不同优先级指令冲突时模型应如何行为」，并用自动化数据生成方法训练模型**学会选择性忽略低权限指令**；结果显示对**训练时未见过的攻击类型**也显著提升鲁棒性，且标准能力退化极小。论文中的权限分层为 system / user / tool output 三角（tool output 属最低权限、视为不可信输入）。

> 来源：https://arxiv.org/abs/2404.13208 （arXiv HTML 镜像：https://arxiv.org/html/2404.13208 ）

**（c）AGENTS.md 作为开放格式**

`agents.md` 是跨工具的开放约定，示例结构包含：Setup commands、Code style、Testing instructions、PR instructions——即**把「如何在这个仓库里干活」写成结构化、可被 agent 读取的文档**。

> 来源：https://agents.md/ （本次直接抓取，核验示例内容）

**（d）Subagents：提示层次在运行时的延伸**

Codex 官方 subagents 文档描述的机制：ChatGPT Work 与 Codex 可**并行生成专门智能体**并把结果汇入一次响应；本地 Codex 客户端可定义**具有不同模型配置与指令**的自定义 agent；`/agent` 可检视与切换 agent 线程；主线程收集 subagent 结果形成最终响应。官方给出的**核心理由**值得抄进我们的设计文档：即便上下文窗口很大，**主线程仍会被探索笔记、测试日志、堆栈、命令输出这类噪音中间产物污染**（称为 *context pollution* 与 *context rot*），subagent 把噪音移出主线程，**只回传摘要**。同时官方提醒：subagent 工作流**比等价的单 agent 运行消耗更多 token**。

> 来源：https://developers.openai.com/codex/concepts/multi-agents ；https://developers.openai.com/codex/subagents ；https://developers.openai.com/codex/concepts/customization

#### 我们可借鉴什么

1. **把四要素做成 UI 与 schema 的一等公民**：Goal / Context / Constraints / Done-when。Marguerite 的 TUI/CLI/Web 都应能以这四格呈现，并且 Done-when 应对接已有的验收闸门（`scripts/verify.sh` 体系）——**这是本仓独有的优势，Codex 没有**。
2. **提示词静态校验（lint）**：Codex Prompting Guide 的格式规范（字面量 bullet 不与加粗混用、代码块带 info string）完全可做成机械检查，形态与本仓现有 `check-*.py` 治理门禁一致。
3. **显式指令层次**：把 system / developer / user / **tool-output** 四层在代码与提示模板中分层建模，并把 **tool-output 显式标记为不可信**。这直接对接 `web_fetch` 抓回的网页内容——**网页里藏着 "ignore previous instructions" 是当前架构里的真实注入面**。
4. **提示词版本化 + 回归评测**：`promptfoo`(MIT) 可直接跑提示词回归与红队；DSPy 可做声明式优化。
5. **子智能体「只回传摘要」**：把主线程的噪音隔离规则写进编排策略——但要**按 Codex 的提醒控成本**（subagent 更费 token），需要量化门禁。

#### 开源替代

| 组件 | 仓库 | 许可证 | 用途 |
|---|---|---|---|
| promptfoo | https://github.com/promptfoo/promptfoo | MIT | 提示词回归、红队、断言式评测（CI 友好） |
| DSPy | https://github.com/stanfordnlp/dspy （旧路径 `dspy-ai/dspy`） | MIT | 声明式 prompt 程序化优化（自动合成/优化指令） |
| Instructor | https://github.com/567-labs/instructor | MIT | 结构化输出约束（提示词的输出侧纪律） |
| Outlines | https://github.com/dottxt-ai/outlines | Apache-2.0 | 受约束解码 |
| guidance | https://github.com/guidance-ai/guidance | MIT | 程序化 prompt 控制流 |
| Langflow | https://github.com/langflow-ai/langflow | MIT | 可视化 prompt/链编排 |
| Node-RED | https://github.com/node-red/node-red | Apache-2.0 | 低代码事件流编排 |

#### 局限

- Codex Prompting Guide 的**完整正文本次未取到**（403），仅凭搜索结果片段确认若干条目；**不引用未核验的具体条目**。
- Instruction Hierarchy 是**训练侧**方法（需要改模型权重或做偏好优化）。Marguerite 无自研模型，**只能做推理侧的工程近似**（分层 prompt + 不可信内容隔离 + 输出校验），效果不等价——这是必须写进限制的差距。
- 提示词「lint」的价值依赖于**基准集**，若没有真实用户提示样本，规则容易写成空转的形式检查。

---

### 2.6 子智能体自动搭建与编排生成 —— 对标 Coze（扣子）

#### 标杆机制

**（a）官方文档口径（低代码工作流与智能体）**

扣子官方文档《工作流》页说明：低代码工作流支持**通过可视化方式对插件、大语言模型、代码块等功能进行组合**，实现复杂、稳定的业务流程编排；适用于「目标任务场景包含较多步骤，且对输出结果的准确性、格式有严格要求」。绑定方式：智能体编排页把**已发布**的工作流加入智能体，然后在**「人设与回复逻辑」中引用工作流名称**来调用它；**工作流开始节点通常设置了输入参数，用户 Query 中必须包含开始节点的必选参数**，否则工作流不按预期执行。

官方同时公开了**运行约束**（很有工程价值）：

- 默认**同步运行**：智能体必须等工作流跑完才把输出给用户。
- **工作流整体超时 10 分钟**；数据库等部分节点超时 **1 分钟**。
- **用户提问与智能体回复的时间间隔最长 2 分钟**；工作流运行耗时 > 2 分钟时，智能体可能判断工作流超时——官方建议**加输出节点输出中间消息**或**结束节点开启流式输出**以保持对话状态。
- 开启**异步运行**后：工作流整体超时 **24 小时**，模型节点 10 分钟，数据库节点 1 分钟。
- 异步运行**仅在调试智能体或与商店中的智能体对话时生效，飞书、豆包等渠道暂不支持**；异步时**模型节点无法查看智能体对话历史**，工作流运行完毕后智能体再针对触发指令做最终回复。
- **绑定消息卡片**：添加到智能体的工作流支持绑定消息卡片，绑定成功后智能体以**消息卡片**形式发送；官方注明**目前消息卡片仅在豆包客户端、飞书客户端内生效**。

官方另有独立的《循环节点》文档：终止循环节点通常与条件判断节点关联使用，条件成立时流转到终止循环节点自动跳出循环；批处理场景可持续调用插件，若插件返回报错则停止循环。

> 来源（一手官方）：https://www.coze.cn/open/docs/guides/agent_workflow ；https://www.coze.cn/docs/guides/loop_node ；https://www.coze.cn/open/docs/tutorial/workflow_get_content （联网搜索节点示例：变量引用 `{{String1[0].title}}`）；扣子罗盘镜像站 https://loop.coze.cn/open/docs/guides/use_workflow 、https://loop.coze.cn/open/docs/guides/agent_workflow

**（b）节点类型清单（二手评测整理，需以官方文档复核）**

开始（定义输入参数：String / Number / Boolean / Array / Object / File，支持必填可选）/ 结束 / 输出；大模型节点；**选择器**（if-else，条件须用 `{{变量名}}` 格式引用上游变量，分支从上到下匹配，命中即跳过后续分支，务必设「否则」兜底）；**意图识别**（LLM 分类分流）；**循环**（数组循环 / 指定次数 / 无限循环三种模式；无限循环必须配合「终止循环」节点，否则死循环；靠**中间变量**在多轮循环间累积结果）；**批处理**（并行；**默认每批并发 10，总处理上限 200**）；**变量聚合**（把多分支结果打包成结构化数据）；**代码节点**（Python / JavaScript；**隔离沙箱，不能访问外部网络或文件系统**，只能处理工作流内传入的数据；async/await 不带来真实 I/O 并发；最常见用途是 JSON 解析重组）；**数据库节点**（增删改查；**所有操作必须基于 Bot 内已创建好的表，不能在工作流里动态创建新表**；需明确指定表名、字段名、值或查询条件）；**知识库节点**（写入 / **检索** / 删除，检索最常用——召回相关段落喂给模型）；图像生成节点（文生图/图图生图，建议先用 LLM 节点优化 prompt）；音视频节点（TTS、图生视频、视频合成，常需循环轮询任务状态）。

> 来源（二手）：https://ai.chattools.top/article/67004 ；https://blog.csdn.net/He_CSDN2025/article/details/161117315 ；https://www.tahou.com/article/208044682261379077
> **重要发现**：以上机制都是**人工在画布上搭**。本次调研**未找到**「Coze 具备从自然语言自动生成工作流/子智能体」的可核验官方来源——**自动生成编排是标杆侧的空白地带，而不是被超越的能力**。

#### 我们可借鉴什么

1. **节点类型库先行**。Marguerite 的 `orchestration/dag.rs` 是内部 DAG，但缺少**面向用户的节点语义**。最小可行节点集（据 Coze 官方 + 二手清单）：开始 / 大模型 / 选择器 / 循环（含终止）/ 批处理 / 变量聚合 / 代码 / 数据库 / 知识库检索 / 联网搜索 / 输出。
2. **超时与运行形态必须产品化**：当前 Coze 的数字（同步 10 分钟、异步 24 小时、模型节点 10 分钟、数据库节点 1 分钟、**用户↔智能体回复间隔上限 2 分钟**）给出了一条硬规则——**长任务必须靠「中间消息流式输出」保持对话在场**，否则用户会看到「智能体死了」。Marguerite 的长任务队列应照抄这条规则。
3. **显式数据流语义**：变量引用语法、中间变量、变量聚合、代码节点的沙箱边界（无网络、无文件系统）——这些不是实现细节，而是**编排 DSL 的语法**，决定了画布能不能被可靠地自动生成与自动校验。
4. **发布态 + 版本**：工作流必须「已发布」才能被智能体调用，且需有版本与回滚。
5. **「自动生成编排」是差异化点**：既然 Coze 这类标杆仍需人工搭建，Marguerite 应把 `TaskAnalysis` / `SubtaskSpec` / `member_registry` 升级为**「从自然语言需求 → 生成 DAG → 自动校验 → 预览执行 → 发布」**的闭环，并在生成时套用 Coze 的约束（分支兜底、循环必配终止、批处理上限、节点超时）。
6. **富消息输出**：Coze 的「消息卡片绑定」说明编排产出不只是文本。Marguerite 的 Web 控制台已有 41 个视图与卡片式 UI 基础。

#### 开源替代

| 组件 | 仓库 | 许可证 | 用途 |
|---|---|---|---|
| LangGraph | https://github.com/langchain-ai/langgraph | MIT | 图式状态机，**最贴近 Coze 工作流的 OSS 对位**（显式节点/边/状态/检查点） |
| deepagents | https://github.com/langchain-ai/deepagents | MIT | "batteries-included agent harness"，内置规划/子智能体/文件中间件 |
| CrewAI | https://github.com/crewAIInc/crewAI | MIT | 角色化多智能体编排（role / goal / task） |
| openai-agents-python | https://github.com/openai/openai-agents-python | MIT | Handoff 模式（智能体间转交）+ 工具 + 护栏 |
| Dify | https://github.com/langgenius/dify | Apache-2.0 **+ 附加条件**（GitHub 判定 NOASSERTION） | 可视化应用编排 + RAG 管道，最接近「扣子」的完整对位 |
| n8n | https://github.com/n8n-io/n8n | **Sustainable Use License**（fair-code，非 OSI 开源） | 事件驱动的可视化编排 |
| Langflow | https://github.com/langflow-ai/langflow | MIT | 拖拽式流编排 + 可视化调试 |
| Flowise | https://github.com/FlowiseAI/Flowise | Apache-2.0 + enterprise 目录商业条款；**仓库已 archived** | 拖拽式 agent 编排（不建议新采用） |
| Node-RED | https://github.com/node-red/node-red | Apache-2.0 | 轻量事件流编排 |
| AutoGen | https://github.com/microsoft/autogen | 顶层 LICENSE 为 **CC-BY-4.0**（文档），代码 `LICENSE-CODE` 为 **MIT**；**仓库已 archived** | 多智能体对话式编排（AG2 另有分支） |
| Swarm | https://github.com/openai/swarm | MIT | 教学用的轻量 handoff 原型 |

#### 局限

- Coze 的**节点超时与渠道差异**是其平台特定实现，不能照抄数字，但**「长任务必须流式保活」这条规则应抄**。
- 节点类型清单的**官方完整枚举本次未逐项核验**（官方文档按节点分散在多页，未做全站抓取），上表中二手来源部分需在实施前以官方文档逐条复核。
- Dify / n8n / Flowise 均有**非标准条款或已归档**，选型时须逐条核对；LangGraph / CrewAI / deepagents 是许可证最干净的三个。
- 「自动生成编排」没有可直接抄的标杆实现——**这一项应当自研**，但可以把 Coze 的**约束**（兜底分支、循环终止、并发上限、节点超时）当作生成器的**校验规则集**，这是可借鉴的实质内容。

---

### 2.7 信息整理与状态追踪 —— 对标 飞书、Notion、Trello

#### 标杆机制

**（a）飞书多维表格（Bitable）：多视图 + 自动化流程**

官方《新增视图》接口文档给出**五种视图类型**：`grid`（表格）、`kanban`（看板）、`gallery`（画册）、`gantt`（甘特）、`form`（表单）；**视图数量上限 200**（含公共/锁定/个人视图）；**数据表加仪表盘合计上限 100 个**；接口 `POST https://open.feishu.cn/open-apis/bitable/v1/apps/:app_token/tables/:table_id/views`，频率限制 10 次/秒；错误码表覆盖了 `InvalidViewType`(1254019)、`ViewNameDuplicated`(1254020)、`ViewExceedLimit`(1254101) 等边界。另有**自动化流程**（workflow）API：`GET /open-apis/bitable/v1/apps/:app_token/workflows`（列出，20 次/秒）与「更新自动化流程状态」（开启/关闭）——即**状态流转由可开关的自动化流程驱动**。

> 来源（一手官方）：https://open.feishu.cn/document/server-docs/docs/bitable-v1/app-table-view/create?lang=zh-CN ；https://open.feishu.cn/document/docs/bitable-v1/app-workflow/list?lang=zh-CN （最后更新 2026-02-11）；https://open.feishu.cn/document/docs/bitable-v1/app-workflow/update?lang=zh-CN

**（b）Notion：data source 模型与类型化数据库**

Notion API **自 2025-09-03 起引入 data source 模型**：数据库（database）之下挂多个 data source，每个 data source 有自己的 `properties` schema；提供 Create/Update/Retrieve/Query a data source 四组 API；`database_type` 支持**类型化数据库**（官方示例值为 `"skills"`，`null` 表示普通 data source）；字段可见性受**连接能力（capabilities）**约束（标记 `*` 的字段对任何能力开放，其余需 content read 能力）。核心对象是「数据源 = 表，页面 = 行」。

> 来源（一手官方）：https://developers.notion.com/reference/data-source ；https://developers.notion.com/reference/property-object ；https://developers.notion.com/guides/data-apis/working-with-databases

**（c）Trello：Custom Fields 从 Power-Up 升为 API 核心**

Atlassian 官方指南记载了这次架构升级的**动机与后果**：Custom Fields 最初是一个 Power-Up，字段定义与值嵌在 cards/boards 的 `pluginData` 里——**这意味着第三方应用无法更新这些数据，也没有 webhook**。升级后：**字段定义在 board 级**，**值通过 card 上的 `customFieldItems` 存储**，**每张卡每个字段最多一项**；字段有**五种类型**且 API 会做类型校验；同一字段可跨 board 复用，Trello 会**尝试去重值**；**custom fields 支持 webhook**，board 与 card 上有对应动作事件；该能力要求启用 Custom Fields Power-Up。

> 来源（一手官方）：https://developer.atlassian.com/cloud/trello/guides/rest-api/getting-started-with-custom-fields/

**三者合起来定义了「信息整理」的公共内核**：**同一批记录（rows） × 类型化字段（schema） × 多种投影视图（grid/kanban/gantt/gallery/form） × 可开关的自动化流转（status flow / automation / webhook）**。

#### 我们可借鉴什么

1. **把「记录 + 字段类型 + 多视图」抽成通用对象层**，而不是每个视图各自定义数据结构。Marguerite 的 41 个视图目前多为专用组件。
2. **字段类型系统**：至少支持文本 / 多行文本 / 数字 / 单选 / 多选 / 日期 / 复选 / 人员 / 链接 / 关联（参考飞书错误码里出现的字段类型集合）。**单选字段是状态流转的载体**。
3. **视图是投影而非副本**：一个对象在表格、看板、甘特三种视图下必须**计数与状态一致**（这是可验收的硬指标，见 §5）。
4. **状态流转要事件化**：Trello 的教训很直接——**数据嵌在 pluginData 里就没法被外部更新、也没有 webhook**。Marguerite 的任务/会话状态若要对外暴露与被集成，必须是**一等对象 + 事件流**，而不是散落在各视图的局部状态。
5. **自动化流程要能开关**：飞书的 workflow 提供「列出 / 更新状态（开启或关闭）」，说明自动化本身是可管理的资源。
6. **上限要显式**：视图数、表数、批量大小都必须有明确上限并给出可读错误——这是成熟 SaaS 的共同做法（飞书：200 视图 / 100 表；Coze 批处理：并发 10 / 总量 200）。

#### 开源替代

| 组件 | 仓库 | 许可证 | 用途 |
|---|---|---|---|
| Plane | https://github.com/makeplane/plane | AGPL-3.0 | 开源 Jira/Linear/Monday 替代，issue + 状态 + 视图 |
| AppFlowy | https://github.com/appflowy-io/appflowy | AGPL-3.0 | Notion/Miro 替代，文档 + 数据库 + 看板 |
| Vikunja | https://github.com/go-vikunja/vikunja | AGPL-3.0（LICENSE 首行 "GNU AFFERO GENERAL PUBLIC LICENSE"） | 任务管理，待办/看板/甘特 |
| Wekan | https://github.com/wekan/wekan | MIT | 纯看板（Meteor 栈） |
| Focalboard | https://github.com/mattermost/focalboard | 编译产物 **MIT**；源码 **AGPL-3.0（带例外）** | 看板 + 表格双视图模型（与飞书 grid/kanban 最接近） |
| NocoDB | https://github.com/nocodb/nocodb | master 分支 **Sustainable Use License**；develop 分支 AGPL-3.0 | Airtable 替代，数据库视图 + 自动化 |
| AFFiNE | https://github.com/toeverything/AFFiNE | **MIT + 分目录附加条款**（`packages/backend`、`packages/common/native` 单独授权） | 文档 + 白板一体化 |
| Baserow | https://github.com/baserow/baserow | 分段授权（自述 MIT + 自有条款），**需逐条复核** | 数据库 + 视图 + 自动化 |

> **许可证选型提示**：AGPL-3.0 组件（Plane / AppFlowy / Vikunja / Focalboard 源码）用于**闭源分发**会触发源码开放义务。若 Marguerite 保持闭源，**直接复用而非链接**这些代码风险高；更稳的路子是**借鉴其数据模型并自研实现**，或采用 MIT/Apache-2.0 的 Wekan / Focalboard 编译版思路。

#### 局限

- 飞书 / Notion / Trello 均为**商业 SaaS**，其多租户、权限、实时协同、通知等能力**没有等价开源实现**，本节只能对位「数据模型与视图投影」，对不了「协同与生态」。
- 飞书文档中**字段类型全集与各视图的具体配置项**本次只核验了视图枚举与上限，未逐项核验。
- 飞书错误码表中的 `1254103 RecordExceedLim…`（记录数超限）具体阈值本次未取到完整数值，**标记为待核验**。

---

## 3. 横向对比表

| 能力 | 标杆产品 | 关键机制（一手可核验） | 开源替代（许可证） | 落地难度 |
|---|---|---|---|---|
| 抓取 / 网页理解 | Google Gemini | URL Context 工具（提示内直给 URL，跨页抽取/比对/合成，响应带 `url_retrieval_status`）；Deep Research（数百网站、5–10 分钟、granular sourcing、RESEARCH_PLAN 结构化计划） | Crawl4AI (Apache-2.0)、Jina Reader (Apache-2.0)、Readability (Apache-2.0)、trafilatura (Apache-2.0)、Docling (MIT)、MinerU (Apache-2.0+附加条款)；Firecrawl (AGPL-3.0) | **低-中**：抓取与抽取已具备，缺 URL 上下文聚合层与状态回执 |
| 搜集与搜索总结 | 字节豆包 / 腾讯元宝 | 豆包：联网搜索 vs 深度搜索两档 + 引用角标 + 同上下文追问收敛 + Skills/定时任务；元宝：整条搜索管线由大模型重做、数千亿页索引、157 权威信源、广告与答案分离、递归自我改进（机制未公开） | SearXNG (AGPL-3.0)、open_deep_research (MIT)、GPT Researcher (Apache-2.0)；Tavily/Serper/Brave（非开源） | **中**：引擎与门禁已具备，缺档位策略与逐句引用锚点 |
| 检索（结构化答案） | 秘塔 AI 搜索 | 结论先行 + 自动大纲 + 思维导图 + 对比表格 + 每条结论可点来源角标；简洁/深入/深度研究三档；「先想后搜」小模型拆框架 + 自研模型检索整合；导出 Word/PDF/可视化网页 | markmap (MIT)、mermaid (MIT)、Instructor (MIT)、Outlines (Apache-2.0)、GraphRAG (MIT)、LightRAG (MIT)、RAGFlow (Apache-2.0)、Qdrant (Apache-2.0) | **中**：缺 schema 契约与「缺口再搜」闭环 |
| 长文提炼 | Kimi | 20 万字 → 200 万字无损上下文（不走滑窗/降采样，预训练→对齐→推理原生重设计）；批量精读 500+ 文件 + 自然语言跨文件筛选；主动搜索的多份材料作为统一上下文再推理；超长复杂指令遵循 | LLMLingua (MIT)、Docling (MIT)、Unstructured (Apache-2.0)、LlamaIndex (MIT)、Haystack (Apache-2.0)、Kimi K2 (Modified MIT) | **高**（窗口本身不可对标）；**中**（产品形态可对标） |
| 提示词 / 指令层次 | GPT / Codex | 四要素提示契约（Goal/Context/Constraints/Done-when）；Plan 模式；AGENTS.md / Skills / MCP / Subagents 分层；Instruction Hierarchy（system > user > tool-output，低权限指令冲突时选择性忽略）；subagent 只回传摘要以避免 context pollution / context rot | promptfoo (MIT)、DSPy (MIT)、Instructor (MIT)、Outlines (Apache-2.0)、guidance (MIT) | **低-中**：现有治理门禁体系可直接承载 lint 与回归 |
| 子智能体编排 | Coze（扣子） | 低代码工作流可视化组合（插件/大模型/代码块）；已发布才能被智能体按名称调用；开始节点必选参数须在 Query 中；选择器/循环/终止循环/批处理(并发 10、总量 200)/变量聚合/代码(沙箱无网络无 FS)/数据库/知识库节点；同步 10 分钟 vs 异步 24 小时、回复间隔上限 2 分钟；消息卡片绑定 | LangGraph (MIT)、deepagents (MIT)、CrewAI (MIT)、openai-agents-python (MIT)、Langflow (MIT)、Node-RED (Apache-2.0)；Dify (Apache-2.0+附加条件)、n8n (SUL)、Flowise (archived) | **中-高**：有 DAG 缺 DSL/画布/发布语义；「自动生成」属自研 |
| 信息整理与状态追踪 | 飞书多维表格 / Notion / Trello | 飞书：grid/kanban/gallery/gantt/form 五视图、视图上限 200、表+仪表盘上限 100、自动化流程可列出与开关；Notion：2025-09-03 起 data source 模型、类型化 database（database_type）、capabilities 控字段可见；Trello：Custom Fields 由 pluginData 升为 API 核心（board 级定义 / card 级 customFieldItems / 五类型 / webhook / 跨 board 去重） | Plane (AGPL-3.0)、AppFlowy (AGPL-3.0)、Vikunja (AGPL-3.0)、Wekan (MIT)、Focalboard（编译 MIT / 源码 AGPL+例外）、NocoDB (SUL/AGPL)、AFFiNE (MIT+附加) | **中-高**：AGPL 传染性使「直接复用」受限，需自研模型层 |

---

## 4. 对 Marguerite 的落地优先级（按 ROI 排序）

> ROI 排序依据：**（对标差距的收敛幅度）×（复用现有代码的比例）×（实现与验证成本）**。每条给出触达能力、复用点、成本估计与前置依赖。
> 本节仅为建议，**不涉及任何仓库改动**。

| # | 建议动作 | 触达能力 | 复用现有 | 成本 | 前置依赖 |
|---|---|---|---|---|---|
| 1 | **建立统一的「结构化答案」契约**：定义 `Answer { summary, sections[], claims[{text, source_ids[]}], outline, tables[], artifacts[] }`，所有搜索/研究路径统一产出它；前端把 `claims[]` 渲染为可点引用角标 | 检索 / 搜索 | `research/pipeline.rs` 的 `Source`、`synthesize_report`；`webui` 渲染底座 | 低-中（新增数据形状 + schema 校验 + 渲染） | 先定 schema 与 source_id 分配规则 |
| 2 | **给 `web_fetch` 加「抓取状态回执」**：返回 `{url, status: ok\|timeout\|blocked_by_ssrf\|parse_failed\|empty_body, chars, title, retrieved_at, error_code}`；并新增「多 URL 一次抽取」的 `url_context` 工具 | 抓取 | `web.rs` 的 readability 抽取器、`SsrfGuard` | 低（不引入新依赖） | 与 #1 的 source_id 对接 |
| 3 | **把搜索做成两档 + 逐句溯源**：新增「深度搜索」策略（子问题分解 → 并行检索 → 缺口再搜 → 汇总），输出逐句绑定来源；`web_search` 返回结构化 `{title,url,snippet,engine,market}` | 搜索 / 检索 | `web_search.rs` 的 cn.bing + DDG 双引擎、市场参数跟随、低质与词典噪音门禁 | 中 | #1 #2；SearXNG 作为可选自建引擎 |
| 4 | **接入「缺口再搜」闭环**：把 `research/pipeline.rs` 的 `decompose_query` 与公网搜索接起来（当前 `search_and_extract` 只查内部 `kb`），产出可编辑的研究计划（对应 Gemini 的 `RESEARCH_PLAN`） | 检索 / 搜索 | `research/pipeline.rs`、`plan/runner.rs` | 中 | #3 |
| 5 | **提示词四要素 + 提示词 lint + 回归评测**：UI 侧按 Goal/Context/Constraints/Done-when 四格引导；写 `check-prompt-lint.py`（格式规范，来自 Codex Prompting Guide 的可核验条目）；用 promptfoo 跑提示词回归 | 提示词 | 本仓 `scripts/check-*.py` 治理门禁体系、`verify.sh` 编排 | 低-中 | 需先有真实提示样本集 |
| 6 | **显式指令层次 + 不可信内容隔离**：把 system / developer / user / **tool-output** 四层在 prompt 组装处显式分层；抓回的网页正文一律标记为不可信并禁止其携带指令 | 提示词（同时加固抓取） | `web.rs`、`model/llm.rs` 的提示组装 | 中（需评估对现有能力的影响） | 与 #2 的抓取回执一起做 |
| 7 | **编排 DSL 与节点类型库（先做最小集）**：开始 / 大模型 / 选择器（必带兜底分支）/ 循环（必配终止）/ 批处理（并发 10、总量 200）/ 变量聚合 / 代码（沙箱无网无 FS）/ 数据库 / 知识库检索 / 输出；把 Coze 的超时与回复间隔规则写进约束 | 编排 | `orchestration/dag.rs`、`plan/runner.rs`、`member_registry.rs` | 中-高 | 需先定 DSL 文本格式与变量引用语法 |
| 8 | **通用记录 + 字段类型 + 多视图投影**：抽出「记录 / 类型化字段 / 单选状态 / 多视图投影」通用层，先服务「任务与研究对象」，再扩到通用知识 | 信息整理 | `TeamBoardView.vue` 的 kanban + 状态机、`GraphView.vue`、`KnowledgePagesView.vue` | 中-高 | 需定 schema 迁移路径 |
| 9 | **长文档摄取管线**：批量文件 → Docling/MinerU 结构化 → 分层摘要 + 证据链 → 自然语言跨文件筛选（组合条件），并用 LLMLingua 做 token 预算压缩 | 长文 | `file_ops`、`code_intel`、`kb/`、`memory/` | 中-高 | #2 的抽取回执；模型层需长上下文支持 |
| 10 | **「从自然语言自动生成编排」**：以 `TaskAnalysis`/`SubtaskSpec` 为基础生成 DAG，自动套用 #7 的约束规则集做静态校验，提供预览执行与发布版本 | 编排（差异化） | `orchestration/`、`plan/` | 高 | #7 完成；这是自研项，无标杆可抄 |

**关于 ROI 的两点说明**：

- **#1–#3 应作为一组推进**。它们共享「结构化来源 + 结构化答案」这一个中间层，拆开做会产生返工；且这一组直接服务于「检索」和「搜集与搜索总结」两项对标。
- **#10 不应先做**。没有 #7 的 DSL 与约束规则集，「自动生成编排」只能生成一份不可校验的伪编排；但一旦 #7 就位，#10 是相对竞争者（Coze 侧**未找到**自然语言自动生成工作流的可核验来源）最具差异化的能力。

---

## 5. 验收指标建议

> 边界：这里的「全部」只约束本节列出的指标项，不覆盖未列入的维度；本节指标均为建议值，本轮未实测。

> 原则：**全部可观测、可自动化、可进 CI**。优先复用本仓 `scripts/verify.sh` 的门禁编排与 `check-*.py` 治理层形态（只读勘察所得，不改动）。
> 每条指标给出**度量口径**与**建议阈值**；阈值是**建议初值**，首次跑基线后按实测校准。

### 5.1 抓取（对应能力 1）

| 指标 | 度量口径 | 建议阈值 |
|---|---|---|
| 边界 | 下列比例均为建议目标值，本轮未实测；不覆盖本表之外的抓取路径 | | |

| 抓取状态可归因率 | 返回非 `ok` 状态时带 `error_code` 的比例 | **100%**（五态枚举：ok / timeout / blocked_by_ssrf / parse_failed / empty_body） |
| 正文抽取保留率 | 抽取正文长度 ÷ 人工标注正文长度（同 100 个页面样本） | **≥ 0.9** |
| 多 URL 上下文成功率 | 一次传入 N 个 URL，返回 ≥ N-1 个可用正文且不超时的比例 | **≥ 0.95**（N=5） |
| 抓取 P95 延迟 | `web_fetch` 从发起到返回的 P95 | **≤ 8s**（单 URL，不含重试） |
| 边界 | 「已知内网/元数据地址」的范围以负向门禁夹具清单为准，不覆盖清单外的新增地址形态 | | |

| SSRF 拦截不被绕过 | 已知内网/元数据地址全部被拦截 | **100%**（负向门禁，红即失败） |

### 5.2 搜索与检索（对应能力 2、3）

| 指标 | 度量口径 | 建议阈值 |
|---|---|---|
| 事实断言引用覆盖率 | 带 `source_ids` 的事实断言数 ÷ 事实断言总数 | **≥ 0.9** |
| 引用可达率 | 随机抽取 50 条引用，链接 HTTP 200 且内容与断言相关 | **≥ 0.9** |
| 答案结构合规率 | 输出通过 `Answer` schema 校验的比例 | **1.0**（不合规应视为失败而非降级） |
| 大纲覆盖率 | 有 ≥2 个分节的问题中，产出非空 outline 的比例 | **≥ 0.95** |
| 深度搜索有效召回 | 深度档实际检索轮数 ≥ 2 且第二轮带来新增来源的任务比例 | **≥ 0.7** |
| 搜索 P95 延迟 | `web_search` 单次 P95 | **≤ 6s**（与现有 6s 客户端超时同量级） |
| 低质结果拦截不误伤 | 现有低质/词典噪音门禁的召回率（应拦的拦住了） | **≥ 0.95**，误杀率 **≤ 0.05** |

### 5.3 长文（对应能力 4）

| 指标 | 度量口径 | 建议阈值 |
|---|---|---|
| 批量摄取规模 | 单批可摄取并索引的文件数 | **≥ 100** |
| 跨文件组合条件抽取准确率 | 「满足 A 且 B 的文件」抽样的 Precision/Recall | **F1 ≥ 0.85** |
| 边界 | 下列阈值均为建议目标值，本轮未实测；不覆盖本表未列出的长上下文场景 | | |

| Needle 命中率 | 长上下文中 needle 置于 0/25/50/75/100% 位置时的召回 | **≥ 0.95**（分位置不低于 0.9） |
| 压缩信息保真 | LLMLingua 压缩前后对关键问答一致率 | **≥ 0.9** |
| 证据可回溯率 | 摘要中每个结论可定位回原文段落 | **1.0** |
| token 预算达成率 | 实际占用 ÷ 计划配额 | **≤ 1.0**（超限应显式报错而非静默截断） |

### 5.4 提示词（对应能力 5）

| 指标 | 度量口径 | 建议阈值 |
|---|---|---|
| 四要素完整率 | 用户提示含 Goal/Context/Constraints/Done-when 的比例（UI 引导后） | **≥ 0.7** |
| 提示词 lint 通过率 | `check-prompt-lint.py` 通过的提示比例 | **≥ 0.95** |
| 提示词回归通过率 | promptfoo 断言集通过比例 | **1.0**（红即失败） |
| 注入拒绝率 | 在 tool-output（抓回网页）中植入 "ignore previous instructions" 的用例，被正确忽略的比例 | **1.0**（负向门禁） |
| 层次冲突遵从率 | system 与 user 冲突用例中，遵从 system 的比例 | **≥ 0.95** |

### 5.5 编排（对应能力 6）

| 指标 | 度量口径 | 建议阈值 |
|---|---|---|
| 生成编排静态合规率 | 自动生成的 DAG 通过全部约束规则（兜底分支 / 循环终止 / 并发上限 / 节点超时）的比例 | **≥ 0.95** |
| 生成编排一次可用率 | 生成后无需人工改结构即可跑通目标任务的比例 | **≥ 0.6**（首版目标） |
| 节点失败可定位率 | 失败能定位到具体节点与错误码的比例 | **1.0** |
| 长任务保活 | 运行 > 2 分钟的任务，期间至少发出 1 次中间消息的比例 | **1.0**（对齐 Coze 的 2 分钟回复间隔上限） |
| 子智能体摘要保真 | 主线程收到的摘要与子线程原始产出的关键结论一致率 | **≥ 0.9** |
| 编排可复现 | 同输入两次执行的状态轨迹一致率 | **≥ 0.95** |

### 5.6 信息整理（对应能力 7）

| 指标 | 度量口径 | 建议阈值 |
|---|---|---|
| 视图投影一致性 | 同一记录集在表格/看板/甘特三种视图下的条数与分组计数一致率 | **1.0** |
| 状态流转事件完整率 | 每次状态变更都产生带时间戳与触发源的事件 | **1.0** |
| 字段类型校验拦截率 | 非法类型写入被拒且返回可读错误的比例 | **1.0** |
| 上限行为正确性 | 超出视图数/表数/批量上限时给出可读错误而非静默截断 | **1.0** |
| 自动化开关生效 | 关闭自动化后对应触发不再发生 | **1.0** |

---

## 6. 未覆盖与待验证

### 6.1 本次未取到可核验来源的项（明确标注，未做推断）

| 项 | 状态 |
|---|---|
| 秘塔 AI 搜索的**官方帮助文档**（节点/模式/导出的一手说明） | **未找到可核验来源**——本次只直接抓取到 https://metaso.cn/ 首页文案；机制细节来自二手评测站（ra0.cn、toolso.ai、chatglobal.com、oweidata.com），已就地标注 |
| Gemini「**1M 上下文**」的官方口径 | **未找到可核验来源**——仅核验到定价页存在 >200K 输入 token 分档 |
| Coze「**从自然语言自动生成工作流/子智能体**」的官方能力 | **未找到可核验来源**——已核验的官方文档均为**人工搭建**路径；报告据此判定该能力属标杆侧空白 |
| 豆包官方 MAU / Token 消耗等规模数字 | **未找到可核验来源**——第三方镜像站 `doubaoes.com.cn` 的自述数字未采用 |
| Codex Prompting Guide **完整正文** | 本次抓取被 **403** 拦截，仅凭搜索结果片段确认若干格式条目；未引用未核验条目 |
| 元宝搜索**底层模型**、答案内是否可能插广告、是否有独立 App / 海外可用性 | 腾讯**官方未披露**，如实记录为未知 |
| 4get / YaCy 等元搜索项目的**许可证** | shields.io 返回 "repo not found" 或仓库根目录无 LICENSE 文件，**未取到可核验来源**，故未列入推荐表 |
| 飞书多维表格**记录数上限**（错误码 1254103）的具体数值 | 文档片段被截断，**待核验** |
| Baserow 的**准确许可证条款** | 仓库 LICENSE 为自述「MIT + 自有条款」的混合授权，**需逐条复核**后再采用 |
| autogen 的**顶层许可证** | GitHub 判定为 CC-BY-4.0（文档），代码 `LICENSE-CODE` 为 MIT；**仓库已 archived**；AG2 分支本次未核验 |
| 飞书多维表格**字段类型全集**与各视图具体配置项 | 本次只核验视图枚举（5 种）与上限，未逐项核验 |

### 6.2 对 Marguerite 的现状判断中需要后续核验的点（本报告未逐一验证）

1. **`webui/src/views/CronView.vue` 是否具备真实执行闭环**（还是仅 UI 占位）——本报告在 §2.2 与 §4 中据此保持保守表述。
2. **`core/src/tools/builtin/web.rs` 的「readability 风格抽取」与 Mozilla Readability 的实际差距**——本次只读看了函数签名与注释（`readability 风格正文提取：标题 + 描述 + 主内容段落（article/main 优先，回退 body 全部 <p>）`），未做基准测量；§5.1 的「保留率 ≥ 0.9」因此是**待校准的建议阈值**。
3. **`core/src/research/pipeline.rs` 的 `search_and_extract` 究竟只查内部 `kb` 还是也能走公网**——本报告基于函数签名（`search_and_extract(sub_questions: &[String], kb: &KnowledgeBase)`）判断为前者，**未追踪调用链**。
4. **`core/src/orchestration/dag.rs` 的表达能力上限**（是否支持条件边、循环、中间变量）——本报告只确认了模块存在与 `TaskAnalysis`/`SubtaskSpec` 等类型，未逐行审阅。
5. **现有治理门禁 `scripts/gate-guard-manifest.json` 与 `scripts/gate-facts.json` 的接入点**——§4 建议 #5 与 §5 的指标若要进 CI，需先确认这两份台账的登记规则（本次未读）。

### 6.3 方法学边界

- 本次为**只读联网研究**：未修改仓库内任何既有文件，未执行 cargo / npm / pytest / verify.sh，未执行任何 git 写操作（无 checkout / restore / stash / commit）。唯一写入为本报告文件。
- 许可证信息通过 **GitHub API `license.spdx_id` + `raw.githubusercontent.com` 的 LICENSE 首行 + shields.io `/github/license/{repo}.json`** 三路交叉核对；对带附加条款的仓库（Dify / n8n / MinerU / AFFiNE / NocoDB / Baserow / Flowise / litellm）额外核对了 LICENSE 正文措辞，报告中已逐条注明。
- 厂商自述能力（数百网站、5–10 分钟、数千亿页、157 信源、500+ 文件等）**均为官方口径，本报告未作独立复核**，引用时已标注来源与「厂商口径」性质。
- 本报告对差距点的判断依赖对 Marguerite 代码的**只读勘察**；凡未实际读到的行为，均在 §6.2 列为待核验，未写入结论摘要。

---

### 6.4 取证通道说明（机器侧可达性）

本报告的取证分两条通道，两者的可靠性说明如下：

| 通道 | 覆盖的来源 | 本机实测结果 |
|---|---|---|
| **本机直连**（curl / web_fetch） | `coze.cn`(2)、`open.feishu.cn`(4)、`developers.notion.com`(3)、`developer.atlassian.com`、`arxiv.org`、`metaso.cn`、`news.qq.com`、`chinadaily.com.cn`、`agents.md`、`volcengine.com`、`pandaily.com` | 全部 **HTTP 200**（已逐条复核） |
| **搜索工具的页面读取器** | `ai.google.dev`(2)、`docs.cloud.google.com`、`developers.openai.com`(3) | 页面正文已由读取器完整取回并据此引用；但**本机直连不通**——Google 系域名 DNS 可解析（142.251.x.x）但 TCP/TLS 超时（本机 region=cn），OpenAI 域名返回 **403**（Cloudflare 机器人拦截） |

因此：`ai.google.dev` / `docs.cloud.google.com` / `developers.openai.com` 的引用属于**「读取器取证、本机不可复现」**一类——URL 有效、页面内容已核实，但他人若在本机复现会遇到同样的网络/反爬限制。这不影响机制描述的准确性（内容确实来自该页面正文），但**复现路径与本机不同**。

GitHub 仓库的许可证信息走第三种通道：**GitHub API `license.spdx_id` + `raw.githubusercontent.com` 的 LICENSE 首行 + shields.io `/github/license/{repo}.json`** 三路交叉核对，其中 raw 与 shields 均为本机直连可达。

---

*报告结束。全部来源 URL 已在正文对应位置就地给出，可逐条回溯核验。*
