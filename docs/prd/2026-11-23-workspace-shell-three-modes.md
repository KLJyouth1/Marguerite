# 三模式工作台外壳（MegVideo / Work / Code）— 设计与差距审计

> 日期：2026-11-23
> 状态：P0 外壳已落地（本文件随代码同批提交）；P1–P3 为待实施设计。
> 关联：P0 复验读数见本文第 9 节；内部原始日志不随仓库发布。

## 0. 我理解你要做什么

你要的不是「再做一个 LibTV」，也不是把现有页面换个皮，而是：

1. **一个外壳**：左栏像 LibTV 一样承担「项目 / 素材 / 模式 / 新建」的导航，画布占主位，右侧是 Agent 与参数；大标题、副标题、常驻「虚拟场务」这类占位置的装饰全部退场。
2. **三种工作台**，左上角一键切换，切换后落到该模式的第一个工作面：
   - **MegVideo**：以现有制片台为底座，吸收 LibTV 及开源竞品的画布、资产、分镜、元素替换、3D、Agent 协作能力，做到「视频生产可用」。
   - **Work**：电脑操控 + 办公 + PPT/Word 专业生产 + 知识库，面向日常交付。
   - **Code**：在现有工作台能力上，补齐工程级编辑器/终端/浏览器/自动化/3D/评测，能承接商业系统与 3A 游戏项目。
3. **既有功能一个不删**：所有旧路由仍注册，收进「全部工具」；三模式只是导航与工作面，不是权限裁剪。
4. **记忆与上下文是底座**：不是再加一个「聊天记录搜索」，而是把 RAG、向量记忆、知识图谱、LLM Wiki/GBrain 的「编译式知识」融进本地优先的桌面端。

一句话：**把「多路由的后台」改造成「三工作台的前台」，把「检索式记忆」升级成「编译式知识」，把「单次对话」升级成「可验收的 Agent 循环」。**

## 1. 结论先行

- **LibTV 的强项不是某个模型，而是「画布即工作台」**：无限画布 + 5 类节点 + 人/Agent 双入口 + 技能包 + 资产库 + 3D/分镜。Marguerite 已有画布与制片数据模型，差的是「外壳组织方式」和「节点能力密度」，不是从零造。
- **Qoder 的 Repo Wiki 证明「知识要编译，不要每次重搜」**：Knowledge Cards + RepoWiki + 自动更新，和 Karpathy 的 LLM Wiki、Garry Tan 的 GBrain 是同一路线。我们的记忆层应落在「Markdown 编译页 + 混合检索 + 图谱 + 技能」四层，而不是只堆向量库。
- **FDE 是职业，不是开源技术**：Forward Deployed Engineer 指驻场/前沿部署工程师，负责把产品落到客户现场、打通数据与流程。把它当「岗位能力模型」纳入 Work/Code 的任务模板，而不是去找一个叫 FDE 的仓库。
- **OpenClaw / Hermes / GBrain 是一条生态链**：OpenClaw 提供 Agent 运行时与 `SKILL.md` 规范，GBrain 提供长期记忆与知识层，Hermes 提供「越用越聪明」的 Agent 形态。我们可以借鉴协议与分层，不必整体替换 Rust 内核。
- **腾讯马维斯（Marvis）是产品，不是开源项目**：它是 OS 级 AI 助手，可作为「系统级电脑操控」的竞品参照，但不能当开源依赖。
- **`pachat` 暂未定位到明确开源项目**，`octo` 存在多义（字节 Dreamina 的分镜工具 / 开源机器人策略 / 人机协作工作台）。这两个词需要你确认指代，否则会按错误对象做研究。

## 2. 外部证据（只列对决策有影响的）

### 2.1 LibTV：画布是产品，不是页面

LibTV 的公开介绍与截图一致：无限画布；文本 / 图片 / 视频 / 3D / 音频五类节点；节点可组合成工作流；人和 Agent 都能在画布上操作；技能包（剧本、分镜、角色、场景、道具、视角、风格）；3D-BOX；分镜宫格；元素替换；智能改片；素材库（风格库 / 特效库 / 预设提示词）。

关键不是「功能清单」，而是**入口结构**：打开就是画布，左侧是项目与资产，右侧是 Agent；没有「先找设置里的制片台」这一步。我们这次的外壳改造就是对齐这个结构。

### 2.2 Qoder Repo Wiki：知识卡 + 编译页

Qoder 的 Repo Wiki 把代码库知识编译成结构化 Wiki，并用 Knowledge Cards 承载「架构决策、模块职责、接口契约、坑」等可复用知识，代码变更后自动更新。它和普通 RAG 的差别是：**知识在写入时已经完成综合、去重、矛盾和交叉引用，查询时不再从零推导**。

### 2.3 LLM Wiki / GBrain：编译式知识的工程化

Karpathy 的 LLM Wiki 用 Markdown 维护「当前最佳理解」，Agent 负责持续改写与交叉引用；GBrain 把它工程化为「Postgres/PGLite + pgvector + MCP + 技能」的本地知识脑，页面分「Compiled Truth（上方，可改写）」与「Timeline（下方，只追加）」；公开资料称其 GitHub 约 11.5K stars、MIT。核心纪律是 **supersession（显式取代）而不是覆盖**，以及 **先 grep/BM25、再向量、最后 LLM 的三层检索**。

### 2.4 OpenClaw / Hermes / harness

公开资料称 OpenClaw 以「Agent 运行时 + SKILL.md 技能规范」快速冲到 34 万 stars；Hermes Agent 主打「随使用成长」。这两者共同说明：**Agent 的竞争力在 harness（工具、沙箱、技能、评测、遥测、审批）**，而不是单个 prompt。Marguerite 已有 Rust 网关、ACP/MCP、审批与门禁，应该把 harness 显性化，而不是另起炉灶。

### 2.5 FDE

FDE（Forward Deployed Engineer）是岗位：驻场解决客户现场的数据、流程、权限、集成问题，把通用产品变成可交付方案。对 Marguerite 的映射是：

- Work 模式提供「客户现场任务模板」：盘点、数据接入、权限梳理、验收脚本。
- Code 模式提供「前沿部署包」：环境探测、依赖锁定、离线部署、回滚、验收证据。
- 不是新增一个 FDE 技术栈。

## 3. 当前桌面端 vs LibTV：差距矩阵

| 维度 | LibTV | 当前 Marguerite | 差距等级 | 处理 |
|---|---|---|---|---|
| 首屏 | 画布 + 左栏项目/资产 + 右栏 Agent | 路由式后台；制片台要进菜单找 | 高 | P0 已加三模式左栏与制片台直达 |
| 制片台头部 | 极简，画布占主位 | H1 + 副标题 + 能力条 + 常驻右栏 | 高 | P0 已改紧凑工具条，参数收抽屉 |
| 画布节点 | 文本/图片/视频/3D/音频 5 类 | 分镜/镜头/资产为主，节点类型少 | 高 | P1 Canvas Substrate 统一节点注册 |
| 资产库 | 风格库/特效库/预设提示词/资产分类 | 有资产与素材，但入口分散 | 中 | P1 资产库侧栏 + 分类 |
| Agent 在画布 | 人/Agent 双入口，可代操作 | 制片台与 Chat 分离 | 高 | P1 Agent Dock（同一会话可拖到画布） |
| 分镜宫格 | 有 | 有镜头列表/画布，宫格视图弱 | 中 | P1 宫格视图 |
| 元素替换 | 有 | 部分生成/重绘，替换链路不完整 | 中 | P2 元素替换 + 一致性校验 |
| 3D | 3D-BOX | Blender MCP 已有，未进画布 | 中 | P2 3D 节点 + 资产落盘 |
| 技能包 | 剧本/分镜/角色/场景/道具/视角/风格 | Skill 体系有，制片技能未产品化 | 中 | P2 制片技能包 |
| 知识/记忆 | 未见完整知识库 | 有 memory/知识库雏形，检索层未统一 | 高 | P1–P2 编译式 Wiki + 混合检索 |
| 工作台模式 | 单一创作工作台 | 多路由，无模式轴 | 高 | P0 已加 MegVideo/Work/Code |

## 4. 目标架构：一个外壳，三种工作台

### 4.1 外壳（P0 已实现）

- 左上角 `WorkspaceModeSwitcher`：MegVideo / Work / Code，持久化到 `localStorage`，启动时按上次路由校正。
- 左栏 `WorkspaceModeRail`：模式名 + 新建 CTA + 该模式 4–6 个高频入口 + 「全部工具」折叠。旧导航一条不删。
- 制片台 `StudioView`：H1/副标题/能力条移出主视线；顶部只留项目名、保存态、生成状态、搜索、项目切换、新建、导入、参数按钮；右侧参数抽屉默认关闭，点画布模块或「参数」才打开。
- 兼容：`iconRailActive` 图标栏模式仍走旧导航；移动端/窄屏抽屉改为纵向堆叠。

### 4.2 MegVideo

工作面：`/studio` 画布。目标能力：

1. **Canvas Substrate**：节点注册表（text/image/video/audio/3d/storyboard/asset），统一 DAG、引用边、版本、撤销。
2. **Agent Dock**：与 Chat 同一会话模型，可把 Agent 生成的结果直接拖成节点；人/Agent 操作同一份画布状态。
3. **制片流水线**：剧本 → 分镜 → 镜头 → 生成 → 质检 → 成片；每一步有可验收产物与失败归因。
4. **资产与技能**：风格库、特效库、预设提示词、角色/场景/道具卡；制片技能包版本化。
5. **3D/元素替换**：Blender MCP 节点、3D-BOX 预览、元素替换后的一致性检查（identity/mole/hands/props/physics/continuity）。
6. **质量门**：`QUALITY_CHECKS` 面板接线到生成结果，未通过不得标记「完成」。

### 4.3 Work

工作面：`/task`，可切 `/chat`、`/sessions`、`/artifacts`、`/knowledge`。

目标能力：

- 电脑操控：浏览器驾驶舱、桌面操作、文件批处理、截图/OCR、审批闸门。
- 办公生产：PPT/Word/Excel 专业生成（接 `ppt` / `word` / `sheet` 技能），模板、品牌、图表、引用、导出。
- 知识工作：资料入库 → 编译页 → 任务引用 → 交付物引用链。
- 任务台账：目标、步骤、证据、产物、失败归因、可重跑。
- FDE 模板：现场盘点、数据接入、权限矩阵、验收脚本、交接文档。

### 4.4 Code

工作面：`/editor`，可切 `/terminal`、`/browser-cockpit`、`/computer-use`、`/mcp`、`/capabilities-hub`。

目标能力：

- 工程闭环：Repo Map、符号索引、编辑、终端、测试、构建、门禁、diff 审阅。
- 自动化：浏览器/桌面操控、批处理、CI 触发、日志取证。
- 3D/游戏：Blender MCP、资产管线、场景/材质/骨骼、导出到引擎；用开源工具补足建模、重拓扑、UV、烘焙。
- 商业系统：多租户、权限、审计、部署、回滚、离线包。
- Harness：沙箱、工具白名单、成本/步数预算、无进展检测、人工升级、评测集。

## 5. 记忆/上下文/知识库：从 RAG 到编译式 Wiki

### 5.1 四层模型

| 层 | 内容 | 存储 | 写入 | 读取 |
|---|---|---|---|---|
| L0 证据 | 原始对话、文件、网页、截图、任务日志 | 本地文件/对象存储 | 追加，不改写 | 按引用取回 |
| L1 编译页 | 人物/项目/决策/概念/坑，Markdown | 仓库内 `knowledge/` 或用户目录 | Agent 编译、显式 supersede | 先读「当前理解」 |
| L2 图谱 | 实体、关系、时间、来源 | SQLite 表 | 抽取 + 人工校正 | 邻域扩展 |
| L3 索引 | FTS5/BM25 + 向量 + 元数据 | SQLite（FTS5 + sqlite-vec） | 增量 | 三层检索 |
| L4 技能 | 可复用流程、检查表、脚本 | `SKILL.md` + 工具 | 评测后晋级 | 任务匹配 |

### 5.2 读写路径

**写**：ingest → 解析/去重 → 编译成页（当前理解 + 时间线）→ 抽实体关系 → 建索引 → 标记 supersession。
**读**：query 归一化 → FTS/BM25（便宜）→ 向量（语义）→ 图谱邻域（关系）→ LLM 重排/综合（贵）。任何一步命中足够证据就停止，避免「每次都全量 RAG」。

### 5.3 与模型层概念的关系

- **KV cache / 多头注意力**：属于推理运行时，不是我们能改的产品层；我们能做的是 prompt cache 友好、上下文分块、前缀稳定、避免频繁改系统提示。
- **稀疏**：检索层用稀疏 BM25 + 向量混合；模型层稀疏注意力由所选模型决定，产品层不承诺。
- **类脑 / 权重**：不作为产品承诺；记忆用「可审计的文件 + 图谱」而不是「改模型权重」，避免不可回滚。
- **CLIP / 嵌入**：用于图片/视频素材的语义索引与相似检索；本地可用轻量 CLIP/Chinese-CLIP，失败时降级到标签。
- **JEPA**：作为「世界模型」研究方向，用于视频/3D 的预测式表示；近期不强绑产品，先把可验证的检索与生成闭环做好。
- **GBDT / SVM / 感知机 / 梯度下降 / CNN**：作为路由/分类/质量打分的轻量基线（例如任务分类、失败归因、素材质量），不为了「用算法」而用算法；能用规则/小模型解决就不上大网络。

### 5.4 知识卡与 Lint

- Knowledge Card 字段：`id`、`title`、`scope`、`claims[]`、`evidence[]`、`supersedes`、`updated_at`、`confidence`。
- Lint：断链、重复实体、无证据断言、过期页、矛盾 claims、孤立页、未引用产物。
- 双飞轮：任务产生证据 → 编译页更新 → 下次任务更快；评测发现错误 → 回写 Lint → 修正页/技能。

## 6. Agent 运行时：LangGraph 式 DAG + harness + autoloop

- **图而不是链**：`plan → retrieve → act → observe → verify → reflect → (loop|done|escalate)`；节点可并行，状态可 checkpoint。
- **人工闸门**：高风险动作（删除、外发、支付、权限）必须审批；审批记录进证据链。
- **autoloop 停止条件**：最大步数、成本预算、连续无进展、重复动作、验证失败次数、用户取消。
- **harness**：工具白名单、沙箱、超时、输出 schema、遥测、回放、评测集；每次失败都能归因到「模型/工具/数据/权限/网络」。
- **多 Agent**：只在需要并行取证/并行实现时启用；主 Agent 保留最终裁决，子 Agent 不直接对用户。

## 7. 计算机操控与 3D/视频生产

- **电脑操控**：浏览器驾驶舱（页面快照 + ref 操作）、桌面截屏 + 坐标操作、文件/终端；所有动作带「执行前观察 → 执行 → 执行后验证」。
- **视频生成**：模型网关（本地/云）→ 镜头级生成 → 质检 → 拼接；失败保留 attempt，不覆盖历史。
- **自动剪辑**：时间线/片段/字幕/配乐/转场；以「工程文件」为真源，导出 MP4。
- **3D**：Blender MCP + 资产库 + 材质/灯光/相机模板；生成式 3D（图生 3D）作为素材来源，不替代可编辑工程。
- **开源候选**（按需引入，不一次性全装）：ComfyUI（工作流）、Hunyuan3D/TRELLIS/TripoSR（图生 3D）、SAM2（分割）、OpenHands/UI-TARS（电脑操控）、LangGraph（图运行时）、Mem0/Letta/Zep/GraphRAG（记忆参照）、GBrain/llm-wiki-kit（编译式知识参照）。

## 8. 概念校准

| 名词 | 判断 | 用法 |
|---|---|---|
| FDE | 职业（Forward Deployed Engineer） | 作为 Work/Code 的岗位模板与验收视角 |
| 腾讯马维斯 Marvis | 产品（OS 级 AI 助手） | 竞品参照，不是开源依赖 |
| OpenClaw | 开源 Agent 运行时 + SKILL.md 规范 | 借鉴技能协议与运行时组织 |
| Hermes Agent | 开源 Agent 形态 | 借鉴「越用越聪明」的记忆/技能闭环 |
| GBrain | 开源知识脑（MIT，约 11.5K stars） | 借鉴编译页 + 时间线 + 混合检索 |
| LLM Wiki | Karpathy 的概念/Gist | 借鉴「Agent 维护 wiki」的纪律 |
| Qoder Repo Wiki | 产品能力 | 借鉴 Knowledge Cards + 自动更新 |
| `pachat` | **未定位** | 需你确认；暂不纳入依赖 |
| `octo` | **多义** | 需你确认是 Dreamina 分镜、机器人策略，还是人机协作工作台 |
| JEPA | 研究方向（LeCun） | 中期用于视频/3D 表示，不作为近期承诺 |
| LangGraph | 开源图运行时 | 借鉴状态图/checkpoint/人工中断 |

## 9. 分阶段落地与验收

### P0（本次已落地）

- 三模式切换器 + LibTV 式模式左栏 + 「全部工具」折叠。
- 制片台紧凑工具条；H1/副标题/能力条移出主视线；参数抽屉默认关闭。
- 旧路由零删除；六语言键补齐；typecheck / 单测 / 构建 / 设计棘轮 / 静默失败 / 硬编码门禁通过。
- 验收：`npm run typecheck`、`npm run test:unit`、`npm run build`、`check-design-authority.py`、`check-silent-failures.mjs`、`check-hardcoded-values.py` 全绿；最终以 `verify.sh --clean --all` 为准。

### 2026-11-24 P0 收尾复验

- 共享页归属：`/chat`、`/artifacts`、`/market`、`/capabilities-hub`、`/settings`、`/account` 不再被任何工作台拥有；路径匹配按路由段边界执行，目标测试 8/8。
- composer A/B：隐藏交付团按钮后 composer 266→230、1440 档 thread 513→549；保留收起态 683 的金标，未放宽布局断言。
- composer 整文件 e2e：6/6；完整隔离 e2e：PASS 102 / FAILED 0 / UNVERIFIED 0 / SKIPPED 2，exit 0。
- 团队契约：接入 `teams.contracts.list`，详情抽屉 Escape 只关最上层并恢复触发按钮焦点；加载失败显示内联错误，静态团队仍可选择。单独运行 `chat.spec.ts` 契约用例 1/1，并实测详情模式/分组标题/提示的 margin-top 分别为 4px/12px/4px。
- 团队契约样式以选择器特异度替代三处 `!important`，设计权威棘轮 `important_count` 恢复为基线 84；守卫 13 项通过、0 regression、2 target unmet、`DESIGN_AUTHORITY_EXIT=0`，未放宽基线。
- WebUI 全量单测：6293 passed / 2 skipped（6295 total，673 files）；README 中英文基线已同步。
- 治理层复验：12 项通过、`GOVERNANCE_EXIT=0`。40 条既有脏 worktree 因跨过 14 天阈值按原判据登记为已知欠账（`new=0/fixed=0`，不删除、不移动）；批处理扫描新增解压暂存树负控，本次守卫受检范围内的 17 个脚本读数均为 CRLF；边界：临时解压树明确除外，不据此推断未纳入扫描的脚本。
- 硬编码量具纠正：内嵌 SVG 的 `xmlns="http://www.w3.org/2000/svg"` 是命名空间标识，不是网络端点；扫描器增加精确属性语法豁免与三条正负自测，普通 `src` 同名 URL 和其他 `xmlns` URL 仍判红。仅 prune 三条失效基线并补齐审计，cap 保持 995；复测 `baseline=1280 / new=0 / fixture=173`、`HARDCODED_EXIT=0`。
- 第三轮清洁全量门禁：`CARGO_TARGET_DIR=/e/cargo-target-full bash scripts/verify.sh --clean --all`，汇总 `PASS=65 / FAILED=0 / UNVERIFIED=0 / NOT_RUN=0`，`VERIFY_EXIT=0`；e2e 的 2 条 SKIPPED 未计作通过。原始证据：`artifacts/research/verify-all-2026-11-24-final-rerun-3.log`。
- 文档回填后再执行同一清洁全量命令，以最终一次工作树对应的全绿证据为准；单轴通过不外推为全量通过。
- 原始日志仅存本机，不随仓库发布；文档只保留命令与读数。

### P1（下一增量）

1. Canvas Substrate：节点注册表 + DAG + 引用边 + 版本/撤销。
2. Agent Dock：制片台内嵌 Agent 会话，结果可拖成节点。
3. 资产库侧栏：风格/特效/预设/分类。
4. 宫格视图 + 镜头级参数抽屉。
5. 制片台 e2e：打开即画布、参数抽屉、模块点击、生成失败归因。

### P2（知识与生产能力）

1. 编译式 Wiki + Knowledge Cards + Lint + 三层检索（SQLite FTS5 + 向量 + 图谱）。
2. 元素替换 + 一致性质检接线。
3. 制片技能包（剧本/分镜/角色/场景/道具/视角/风格）。
4. Work 的 PPT/Word/Excel 生产线与 FDE 模板。
5. Code 的 Repo Map / 测试门禁 / 3D 资产管线。

### P3（系统级）

1. 多 Agent 编排与可视化（只在并行收益明确时启用）。
2. 视频自动剪辑时间线 + 导出。
3. 3D-BOX / 图生 3D / 引擎导出。
4. 评测集、回放、成本与质量仪表盘。
5. 安装包级验收：侧车启动冒烟、离线包、回滚。

## 10. 非目标与诚实边界

- 不做「第二个 LibTV」的云端平台；本地优先、可离线、数据在自己机器上。
- 不承诺「改模型权重」式记忆；记忆必须可审计、可删除、可回滚。
- 不为了堆概念而上模型：GBDT/SVM/CNN 只在有标注数据和明确收益时引入。
- 不在本轮声称 LibTV 全能力已对齐；P0 只解决外壳与制片台信息密度，P1 起补画布能力。
- `pachat` / `octo` 未确认前不写进依赖清单。

## 11. 参考

- LibTV 产品介绍（机器之心）：https://www.jiqizhixin.com/articles/2026-07-08-5
- Qoder Repo Wiki：https://qoder.com/blog/repo-wiki
- Karpathy LLM Wiki Gist：https://gist.github.com/karpathy/442a6bf555914893e9891c11519de94f
- GBrain：https://github.com/garrytan/gbrain
- OpenClaw：https://github.com/openclaw/openclaw
- LangGraph：https://github.com/langchain-ai/langgraph
- Mem0：https://github.com/mem0ai/mem0
- Letta：https://github.com/letta-ai/letta
- Zep / Graphiti：https://github.com/getzep/graphiti
- Cognee：https://github.com/topoteretes/cognee
- ComfyUI：https://github.com/comfyanonymous/ComfyUI
- Hunyuan3D：https://github.com/Tencent/Hunyuan3D-2
- TRELLIS：https://github.com/microsoft/TRELLIS
- SAM 2：https://github.com/facebookresearch/sam2
- OpenHands：https://github.com/All-Hands-AI/OpenHands
- UI-TARS：https://github.com/bytedance/UI-TARS
