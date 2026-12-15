# 调研综述：智能体记忆 · RAG · 三域生产任务（2026-12-15 联网）

> 本卷为 [README](README.md) 思维体系的证据底座：回答「为什么这样设计」。
> 每条结论标注来源；结论只用于指导本体系，不构成对第三方产品的主张。
> 检索时间：2026-12-15。时效边界：AI 领域月度级变化，引用请以原文为准。

## A. 智能体记忆系统（为什么是「三层记忆 + SOP 程序性记忆」）

- **标准三层分类**：工作记忆（working）/ 情景记忆（episodic）/ 语义记忆（semantic）+ 程序性记忆（procedural）已是 2026 年记忆调研的共识框架。情景记忆带时间戳、重要度分与向量；语义记忆是「去语境化」的稳定知识（例：三次日期纠正 → 固化「用户偏好 DD/MM/YYYY」）。
- **关键事实 1 —— 巩固不是自动的**：从情景到语义的巩固「大多数系统仍需显式提示或启发式触发」。这直接决定了设计：**任务结束必须挂自动教训提取钩子**，不能靠模型自觉。
- **关键事实 2 —— 程序性记忆正在外化**：程序性记忆（怎么做事的可复用动作抽象）的落地形态正从「参数化神经策略」向「显式工作流模板」演进（Agent Workflow Memory、LEGOMem 等）。**SOP 库就是程序性记忆的显式载体** —— 本体系的 272 条 SOP 即此。
- **记忆主体维度**：程序性/工作/感知记忆以 agent 为中心；语义/情景记忆同时服务用户与 agent。Marguerite 的 `recall.rs` 四类记忆（User/Feedback/Auto/Project）正好覆盖用户侧。
- **失效分类学**：2026 年已有按「阶段-症状-根因」的记忆失效分类研究 —— 记忆系统评测要看「为什么失败」，而非只看总分。本体系的 SOP 判据字段即按此设计（可判定、可归因）。

## B. RAG 检索配方（混合检索 + 重排的证据链）

- **Anthropic 语境检索**：分块时附 LLM 写的短语境说明（50–100 token），入嵌入与 BM25 双索引 → 检索失败 −49%；加重排（top-150 用 Cohere rerank）→ −67%。
- **2026 反方证据（必须记录）**：Kuehlkamp 等发现英文语料下「按标题切块」在嵌入检索上胜过语境说明（说明文字可能只靠「加长文本」起效）。结论分歧，不迷信单一手法。
- **日文产线实测（AQUA 报告，7 种索引方案对照）**：按标题切块在嵌入侧最优；语境说明在 BM25 侧有效；**混合（RRF 融合）后方案间差异消失**；LLM 重排 top-50 使漏检率 18.0%→9.8% 减半。上生产后：答案证据可达率 59%→81%，正确率 67%→87%，注入上下文从约 3 万字降到约 4 千字，检索耗时 +1.2s。
- **落到本仓库的配方**：
  1. **分块**：按标题层级切（SOP 四段式天然带标题路径，无需 LLM 写语境）；
  2. **混合检索**：BM25 + 向量（有 real-embed 用语义向量，无则特征哈希并如实标注）→ RRF 融合；
  3. **重排只在必要时加**：先看混合后排序是否已够（产线证据：LLM 重排收益最大且抹平方案差异，代价是 +1.2s 延迟）—— 重排作为「召回好但排序差」时的开关，不默认全开；
  4. **上下文预算**：命中块拼装控制在数千字，而不是把整个知识库灌进上下文。

## C. 长视频生成（多镜头一致性的主流打法）

- **last-frame 锚定（Runway）**：不再把每个镜头当独立提示 —— 把上一镜的**末帧**作为下一镜的**首帧**输入，给模型真实视觉锚点，而不是让它从文字推断一致性。多镜头工具最多连 5 个镜头。
- **STAGE（storyboard-anchored，2025-12）**：故事板 → 迭代生成逐镜**首尾帧对**（STEP² 结构预测）→ Shot Refiner 把分镜规格+首尾帧合并成完整提示 → 逐镜调用 WanX/Veo3.1 等生成 → 拼接。长程实体一致性靠 multi-shot memory pack。
- **提示结构（Seedance 2.5 指南）**：四段式 —— ①资产绑定清单 ②一句话摘要 ③时间线 ④收尾一致性说明。长多元素生成里结构不是锦上添花而是必需的。
- **首帧模式（Wan image-to-video）**：2–15 秒、480P–1080P、支持智能提示改写。
- **落到 SOP**：分镜规格化（每镜时长/运镜/首尾帧/资产锚）→ 逐镜生成 → 逐镜质检 → 跨镜连续性检查 → 拼接转场 → 失败镜头最小重生成 → 提示库沉淀。本仓库既有 `video_generate` 工具 + 本地三件套（`code_video`/`web_video`/`manim_video`）作无网络降级。

## D. 3D 建模与渲染（「2 小时微调」的对症药：写→渲染→对比→修订闭环）

- **VIGA（ECCV 2026）**：闭环 `write → run → render → compare → revise`；技能库交替承担生成器/校验器角色；**演化上下文记忆**（计划、代码 diff、渲染历史）支撑长程推理。BlenderGym 相对 one-shot 基线 +35.32%。
- **LEGO-Anything 三大失败模式（对症诊断）**：①弱场景初始化 ②**回归性编辑**（迭代中把之前做对的改坏）③不可靠的自我评估。对策是训练无关的 harness 插件（相对提升最高 +62.7%）。
- **Planner–Actor–Critic（CHI 2026）**：规划者协调步骤、执行者执行、批评者迭代反馈，人做监督 —— 与 Marguerite 既有 critic（W1 盲审）/blueprint（W2）治理门天然同构。
- **本仓库现成资产**：`blender/asset_pipeline.py`（Blender headless：spec JSON → bpy 建模 → glTF/GLB → webui 热加载；`--validate-only` 纯校验模式让 CI 无 Blender 也能拦坏 spec）。
- **落到 SOP**：场景程序化先行 → spec 校验先于渲染 → 渲染-评审-修正闭环（评审标准结构化，**不靠模型自我感觉**，对应 LEGO 失败模式③）→ 只做增量 diff 防回归性编辑（失败模式②）→ 质量分级（预览/交付/鉴赏级）→ 资产与参数入库复用。

## E. 模型无关开发（解决「很挑模型」）

- **SDAD（Spec-Driven Agentic Development，2026）**：意图捕获 → **机器可读规格** → 智能体合成 → **独立多智能体验证** + 人签核。「可让智能体开发可驾驭的单元不是提示词，而是规格。」历史钟摆：Waterfall ↔ Agile ↔ AI-code 第四范式。
- **EARS 风格需求 + spec-validator 子代理**：生成的代码对规格做独立校验，而非自我背书（AWS 生产案例）。
- **DSL 驱动建模**：文本 DSL 模型 + 即时图形化，供视觉检查与形式验证。
- **落到 SOP**：M13 后端包把「规格先行、机器可读验收、独立验证」写成固定动作序列；与仓库既有 critic/blueprint/verify 门禁闭环一致 —— 弱模型也能靠规格+门禁把质量兜住。

## F. AI 前端 UI/UX（解决「UI 很挑模型」）

- **SpecifyUI**：全局 UI 规格 G=⟨L 布局, C 色彩, S 形状, U 场景⟩ + 页面组合（Page→Section→Component 递归分解）；继承约束「页面属性必须是全局规格的子集/特化」；参数化字段（数值/枚举）+ 语义标签双轨 —— 数值保证确定性，标签保证可解释。
- **UXPin Merge/Forge**：AI 直接用**生产设计系统的真实组件与 design tokens** 生成界面（tokens 是颜色/字体/间距/阴影的唯一真源），产出无需返工的 React 代码 —— 对抗「AI 生成的 UI 要人重做」。
- **落到 SOP**：M14 前端包 = 全局规格先行（tokens + 栅格 + 形状语言）→ 组件库绑定 → 生成后渲染回读截图 QA → token 合规检查。与本仓库 `brand/` + `LOGO.md` 品牌纪律一致。

## 对 Marguerite 的直接结论（映射到缺口）

| 调研结论 | 仓库现状 | 缺口 → 对应接线 |
|---|---|---|
| 巩固不自动 → 需任务末钩子 | memory_save 靠模型自觉 | 接线 4：教训自动提取 |
| 程序性记忆=显式 SOP 库 | 272 条 SOP 在 docs/agents/mind/ | 接线 1：触发词自动注入 |
| 混合检索+重排按需 | kb=BM25；长期记忆有向量（默认特征哈希） | 接线 2/3：标题分块+RRF+重排开关 |
| 视频 last-frame 锚定/分镜规格 | video_generate + 本地三件套 | m15 域包 |
| 3D 写→渲染→对比→修订 + 防回归编辑 | blender/asset_pipeline.py 已存在 | m16 域包（复用现成管线） |
| SDAD 规格即控制面 | critic/blueprint/verify 已存在 | m13/m14 域包 |
| 决策契约 Choice/Noul/Score | omnipilot 决策层「为 Marguerite 预留」未接线 | 接线 5 |

## Sources

- [Memory for Autonomous LLM Agents: Mechanisms, Evaluation, and Emerging Frontiers](https://arxiv.org/pdf/2603.07670.pdf)
- [Agent Memory Research in 2026: A Data-Driven Survey and Extended Taxonomy](https://zenodo.org/records/20780709/files/agent-memory-research-2026-extended-survey.pdf)
- [TOWARD A TRANSFERABLE TAXONOMY OF AGENT MEMORY FAILURES](https://www.cse.cuhk.edu.hk/lyu/_media/presentation/report_bingrunli.pdf)
- [A Survey of Agent Memory in the Second Half](https://arxiv.org/html/2602.06052v4)
- [Anthropic: Contextual Retrieval（转载综述）](https://subvolts.com/anthropic/official/research/contextual-retrieval-in-ai-systems-74287f/)
- [Hybrid Search for RAG Chatbots: When to Add It, and Reranking (2026)](https://chatbotscape.com/academy/hybrid-search-rag-guide)
- [AQUA：Contextual Retrieval は日本語でも効くか（产线实测）](https://www.aquallc.jp/media/research/aqua-tr-007-contextual-retrieval-japanese.pdf)
- [Runway: Multi-shot AI video generator](https://runway.com/resources/multi-shot-ai-video-generator)
- [STAGE: Storyboard-Anchored Generation for Cinematic Multi-shot Narrative](https://arxiv.org/pdf/2512.12372v2)
- [Runway: Seedance 2.5 Prompts: Structure and Technique](https://runway.com/resources/seedance-2-5-prompt-guide)
- [Alibaba Cloud: Wan Image-to-Video (First Frame)](https://help.aliyun.com/en/model-studio/image-to-video-guide)
- [VIGA: Vision-as-Inverse-Graphics Agent (ECCV 2026)](https://arxiv.org/html/2601.11109v2/)
- [LEGO-Anything: Coding Agents for 3D Scene Reconstruction](https://arxiv.org/pdf/2609.36380)
- [From Idea to Co-Creation: Planner-Actor-Critic for 3D Modeling (CHI 2026)](https://dl.acm.org/doi/10.1145/3772363.3798904)
- [SceneCraft: An LLM Agent for Synthesizing 3D Scene as Blender Code](https://arxiv.org/pdf/2403.01248v1.pdf)
- [SDAD: Spec-Driven Agentic Development](https://arxiv.org/html/2608.20341v1)
- [AWS: Agentic validation for specification-driven development](https://aws.amazon.com/blogs/migration-and-modernization/agentic-validation-for-specification-driven-development-with-a-production-case-study/)
- [Specifications for Agentic Software Engineering (IEEE CS)](https://www.computer.org/publications/tech-news/research/specification-driven-agentic-software)
- [SpecifyUI: Iterative UI Design Intent via Structured Specifications](https://arxiv.org/pdf/2509.07334v1)
- [UXPin: 実際のReactコンポーネントと連携するAIデザインツール](https://www.uxpin.com/studio/jp/blog-jp/forge-ai-design-tool-react-components/)
- [UXPin: Keeping AI-generated UIs compliant with design tokens](https://www.uxpin.com/studio/blog/build-ux-gpt-5-2-mui-uxpin-merge/)
