# 从许愿到对账：工作台产品与交互横向研究

- 研究日期：2026-11-07
- 范围：ComfyUI、InvokeAI、Stable Diffusion WebUI、SwarmUI、OpenHands、goose、Eigent、n8n、Node-RED、Activepieces，以及 Marguerite 当前 `webui` 实现
- 方法：官方文档与截图、GitHub 原帖、官方论坛、设计原则与人机交互论文、本地静态代码审计
- 边界：未实机操作这 10 个外部产品；Marguerite 也未在本轮启动做视觉回归。外部 issue 只证明特定版本和环境下发生过，不代表当前普遍比例，更不代表最新版仍未修复。下文把“官方事实”“单条用户证据”“研究推断”分开书写；`INFERENCE` 表示多源证据后的设计推断，不是“多数产品”的统计口径。

## 1. 执行摘要

### 1.1 最值得做顺的那一步

“许愿式工作台”的断点通常不在“听懂一句话”，而在这句话被接走以后：

> **用户离开再回来，能否立刻知道：哪些在跑、哪些在等自己、哪些可能卡住、刚才到底做了什么、结果凭什么可信。**

本次产品中，队列、进度、审批、回执、参数预设、自然语言生成都已有好样本，但往往分散在不同产品、不同页面，甚至前后端两套状态里。Eigent 的持久任务、Activepieces 的 checkpoint、ComfyUI 的 Job History、InvokeAI 的模型默认参数、n8n 的 Waiting 执行与 HITL，各自解决了一段；真实 issue 又反复证明：**短暂动画、持久执行与可验证副作用不是一回事**。[cite:1][cite:7][cite:26][cite:31][cite:43]

因此，Marguerite 的机会不是再造一个“更多能力的控制台”，而是形成一条跨会话、跨刷新、跨窗口都不丢的执行契约：

**意图 → 计划 → 执行 → 等待人/机器 → 可恢复 → 副作用证据 → 交付回执。**

### 1.2 三个主要结论

1. **[INFERENCE] 多任务界面应按“注意力债务”排序，而不是只按时间排列。** “等待你”必须比“正在跑”更醒目；“运行中”还要拆出排队、执行、取消中、等待审批、等待澄清、疑似卡住。goose 的三态会话指示很轻巧，但不足以表达长任务诊断；n8n 的 Waiting 和 ComfyUI 的队列更接近完整模型。[cite:1][cite:24][cite:31]
2. **[INFERENCE] 最可信的进度是“真实阶段 + 绝对工作量 + 两个时钟 + 可展开证据”，不是单独百分比。** 两个时钟分别是“已运行多久”和“距上次实质进展多久”。心跳只能说明连接或进程活着，不能说明工作前进。OpenHands 用户、Activepieces 用户和 n8n 用户的原话都指向同一个问题：动画仍在，事实却不可见。[cite:23][cite:32][cite:44][cite:50]
3. **[CONFIRMED] Marguerite 已有很好的审批与交付回执零件，短板是它们还没有共享一个持久运行模型。** 审批卡有意图、范围、副作用、不可逆与备份提示；交付回执有 diff、产物存在性、验证和未证实项。与此同时，任务工作区只跟随一个 run，刷新只能重订阅、不能重新取回任务状态。把这两侧接起来，比继续加新面板更有价值。

### 1.3 建议顺序

- **先保真：** 去掉像进度但不代表进度的装饰；断连不得显示成空闲；补齐刷新后的 run 恢复。
- **再收注意力：** 在现有 Sessions/Chat/Workbench 内形成“等待你优先”的任务矩阵，不新增页面。
- **最后收敛：** 用默认档、已改项计数、覆盖来源、草稿—测试—发布，替代原始 RPC 名和手工 ID。

## 2. 比较框架与证据口径

六个维度使用同一口径：

| 维度 | “强”的判定 | 不能因为什么得分 |
|---|---|---|
| 多任务状态 | 能区分运行、排队、等待人、失败，并能回到对应工作 | 只有 spinner 或总数量 |
| 长任务进度 | 有真实阶段/计数/耗时/恢复依据，能定位沉默 | 只有不确定动画 |
| 审批与回执 | 执行前能理解动作，执行后能核查结果 | 只有允许/拒绝按钮或绿色勾 |
| 参数收敛 | 有安全默认、渐进披露、预设或模型感知推荐 | 仅把参数分组 |
| 人工介入 | 介入发生在高价值决策点，且保留上下文 | 每步都确认，或完全不可干预 |
| 空状态 | 首屏有能力线索、可运行示例和依赖引导 | 只有空白画布或“暂无数据” |

下表的“弱/未见”是本次公开证据下的相对评价，不是全面产品排名。

| 产品 | 多任务 | 进度 | 审批/回执 | 参数 | 介入点 | 空状态 |
|---|---|---|---|---|---|---|
| ComfyUI | 强（实验性停靠面板） | 强 | 中 | 强（App Mode） | 强 | 强（模板） |
| InvokeAI | 中 | 中 | 中 | 强 | 强 | 中 |
| SD WebUI | 弱 | 中 | 中（参数回执） | 弱 | 中 | 弱 |
| SwarmUI | 中 | 强 | 中 | 强 | 中 | 强 |
| OpenHands | 强 | 中 | 强 | 中 | 强 | 中 |
| goose | 强 | 弱 | 中 | 强（Recipe） | 中 | 中 |
| Eigent | 中 | 强（持久恢复） | 强 | 中 | 强 | 未见足够证据 |
| n8n | 强（Executions） | 中 | 强 | 中 | 强 | 中 |
| Node-RED | 弱 | 中（节点局部） | 弱 | 中 | 弱 | 弱 |
| Activepieces | 中 | 强（后端）/弱（失步案例） | 强 | 强 | 强 | 强 |

## 3. 每个产品的观察记录

### 3.1 ComfyUI：节点图是母版，App Mode 是面向使用者的收缩外壳

- 形态与链接：本地/云端 Web 节点工作台；[产品](https://github.com/Comfy-Org/ComfyUI)；官方队列文档与截图见 [cite:1]。
- **做得最好：多任务与成品归档。** Job History 在一个侧栏中显示运行、排队、完成、失败，运行项有进度，完成项可查看/下载资产，失败项可复制错误；未查看的活动任务会在侧栏图标上留下计数。[cite:1]
- **参数收敛也做对了方向。** App Mode 由工作流作者选择少数输入和输出，把同一节点图变成线性输入—运行—结果界面，而不是另造一个简化执行器。[cite:2]
- **明显短板：状态分散与恢复。** 停靠 Job History 是实验设置，nightly 默认开启，其他版本可能要手动启用，浮动历史层仍存在；Run 控件、历史、节点错误也分布在不同表面。[cite:1] 刷新/多标签页案例说明前端本地队列与服务端执行可能脱节。[cite:4]
- 对 Marguerite 的意义：需要的不是把每一步画成节点，而是让“专家完整视图”和“使用者少数输入”共享同一运行事实。

### 3.2 InvokeAI：参数不是简单隐藏，而是由模型给出合理起点

- 形态与链接：Generate、Canvas、Workflow 共存的创作台；官方 Generate 面板文档见 [cite:7]。
- **做得最好：模型感知默认值。** 滑杆标推荐值，可恢复单项或全部模型默认；Advanced 标题显示已改项数量，Preset 保存组合，历史图片还能按全部或单项召回元数据。[cite:7]
- **介入点合理。** 生成结果进入预览或 Canvas staging，用户比较、接受后再成为图层，创作意图没有被一次生成就强行提交。[cite:8]
- **明显短板：自动路由和入口发现。** Add Model、Gallery/Layers 同显、清理模型队列均有用户找不到或无法理解的原帖。[cite:9][cite:10][cite:11]
- 对 Marguerite 的意义：高级参数应告诉用户“推荐值是什么、我改了哪几项、谁在覆盖我”，而不是只多一个“高级”折叠标题。

### 3.3 Stable Diffusion WebUI（AUTOMATIC1111）：单轮迭代直接，多用户队列薄弱

- 形态与链接：Gradio 本地 WebUI；官方 README 与界面截图见 [cite:12]。
- **做得最好：生成—回填—再生成。** 当前任务有进度、ETA、预览和中断；图片保存参数，PNG Info 可恢复整组设置，图片本身成为一种“参数回执”。[cite:12]
- **明显短板：并行状态与覆盖透明度。** 多用户排队时队列状态不可见的原帖，与 Override settings 混淆的原帖，分别暴露“系统现在做什么”和“我的值为何没生效”两类问题。[cite:13][cite:14]
- 对 Marguerite 的意义：单任务反馈再漂亮，也不能替代全局队列；覆盖关系必须成为可见事实。

### 3.4 SwarmUI：简单 Generate 与原始 Comfy 图之间的双层渐进披露

- 形态与链接：Generate 表单加内嵌 Comfy Workflow Editor；Basic Usage 与 Advanced Usage 见 [cite:15][cite:16]。
- **做得最好：新手不必先学节点。** 安装可用默认值和 starter model，随后输入提示词、Enter 生成；参数按组折叠/启停，并有逐项帮助。[cite:15]
- **进度采用双层语义。** issue 中维护者指出绿色主进度和紫色自定义工作流阶段条，并在页面标题加入生成数量；这比单一百分比更接近“总量 + 当前阶段”。[cite:17]
- **明显短板：刷新再附着与参数优先级。** 刷新后看不到活动队列、结果不再进入批处理窗口的报告仍存在。[cite:18]
- 对 Marguerite 的意义：双层 UI 是好模式，双层状态源不是。

### 3.5 OpenHands：父子会话与事件日志强，普通长 shell 的时间反馈弱

- 形态与链接：Web/Cloud GUI 与 CLI，不应误写成原生桌面；Agent Canvas 文档见 [cite:19]。
- **做得最好：工作分解可追踪。** 子会话与父会话链接，可用独立 worktree；composer 显示当前未解决动作，`/goal` 有 running/complete/capped/interrupted 等明确状态。[cite:19]
- **审批机制完整。** `ConfirmRisky()` 只拦截风险动作；事件模型保存 Action/Observation，拒绝还能携带原因给 Agent，形成“预告—决定—后续行为”的链条。[cite:20][cite:21]
- 官方 Stuck Detector 能识别重复动作、重复错误和重复独白，但它面向 Agent 循环模式，不等于普通 shell 的耗时与心跳反馈。[cite:22]
- **明显短板：长命令不可诊断。** 用户回到长任务后，不知道 shell 是卡住还是跑了多久，只希望看到最近消息时间或运行时间。[cite:23]
- 对 Marguerite 的意义：阶段状态解决“Agent 在哪”，工具级年龄解决“这个动作还正常吗”，二者缺一不可。

### 3.6 goose：并行会话指示极简，但状态语义过薄

- 形态与链接：Desktop 与 CLI；Session Management 文档见 [cite:24]。
- **做得最好：低成本多任务提醒。** 最近十个会话用蓝色旋转表示处理中、绿点表示离开期间完成、红点表示错误；切换会话不会把任务状态藏没。[cite:24]
- **Recipe 是较好的参数外壳。** 首次运行展示标题、描述、指令；必填项明确，可选项带默认值。[cite:25]
- **明显短板：** 三态没有等待审批、当前阶段、已耗时、最后事件或取消中；因此适合“有事发生”提醒，不足以承担长任务总控。
- 对 Marguerite 的意义：可借它的轻量，不可复制它的状态上限。

### 3.7 Eigent：最接近“可返回的工作台”，但首次模型和失败反馈仍有成本

- 形态与链接：本地桌面 Cowork；v1.0.3 Durable Tasks 发布说明见 [cite:26]。
- **做得最好：持久事件与恢复纪律。** 任务历史记录工具活动、审批、超时、取消、终态、产物和恢复状态；刷新/重启后恢复，已完成外部动作不自动重跑，结果未知时要求人确认。[cite:26]
- **回执与工作区相连。** Task 级 diff、产物清单、文件预览与终端历史围绕同一任务组织，减少回到成品时重新拼上下文。[cite:26]
- v1.0.6 发布说明又补充明确停止原因、恢复后重新提问和运行历史；这是厂商声明，本轮未实机复测。[cite:27]
- **明显短板：** Space/Session/Task、Single Agent/Workforce 等概念提高首次理解成本；旧版也有“提交后无错误、无提示”的报告，新版持久机制不能反向证明该 issue 已消失。[cite:28]
- 对 Marguerite 的意义：最值得借鉴的是“不确定副作用不猜、不自动重放”，不是照搬更多概念层级。

### 3.8 n8n：Executions 与 HITL 完整，生成容易和跑通之间仍有鸿沟

- 形态与链接：Cloud/自托管可视化工作流；Executions 文档见 [cite:31]。
- **做得最好：执行筛选与带上下文审批。** 执行可按 Failed、Running、Success、Waiting 筛选；HITL 请求展示工具名和 AI 拟用参数，可通过 Slack、Teams 等通道异步审批，拒绝会取消动作并告知 Agent。[cite:30][cite:31]
- **一句话路径有合理检查点。** AI Builder 是自然语言描述、分阶段构建、检查凭据和参数、继续修正，而非生成后直接上线。[cite:29]
- **明显短板：** 用户原帖显示 Chat 永久加载时甚至可能没有对应 execution 可检查；另一帖中节点绿色完成与实际外部动作不一致。[cite:32][cite:36]
- 对 Marguerite 的意义：执行中心只能覆盖“已经进入执行系统”的任务；入口之前的断链也需要可见错误和关联 ID。

### 3.9 Node-RED：编辑态/部署态清楚，局部状态不等于全局长任务状态

- 形态与链接：浏览器流编辑器；Nodes 文档见 [cite:37]。
- **做得最好：画布上的作者反馈。** 节点下方可显示运行状态，蓝点表示未部署修改，红三角表示配置错误；Debug 可按节点或当前 flow 过滤。[cite:37][cite:38]
- **明显短板：全局队列与审计不是它的强项。** Debug 只保留最近 100 条，暂停时新消息直接丢弃；首条教程仍要理解 Inject、Debug、连线、Deploy 等概念。[cite:38][cite:39]
- 对 Marguerite 的意义：日志是诊断面，不应被当作唯一进度面；嘈杂日志甚至会挤掉关键证据。

### 3.10 Activepieces：一句话草稿、测试发布和持久执行结合得好，前端失步破坏全部信任

- 形态与链接：Cloud/自托管 Agent 与 Flow 台；Create an agent 文档见 [cite:41]。
- **做得最好：入口和承诺分级。** Agents 首屏是提示框与建议 chips，一句话生成可审草稿；Configure 收高级设置，Max steps 限制失控循环，Test 与 Publish 明确分离。[cite:41]
- **恢复证据具体。** run log 保存每步输入（隐藏秘密）、输出、状态、耗时和错误；启动、每 15 秒及终态写 checkpoint，恢复时跳过已成功步骤。[cite:43]
- Runs 还能用只读 builder 逐步检查每步输入、输出与成败，把排错放在执行上下文而非独立日志堆里。[cite:42]
- **明显短板：** 后端与 WebSocket 已返回 `SUCCEEDED`，前端仍永久显示 Testing/Agent running 的 issue，说明后端持久化再强，也需要前端状态投影和对账。[cite:44]
- 对 Marguerite 的意义：要同时建设“服务端真相”和“投影失败可发现”，不能只完成其中一半。

## 4. 论坛与 issue 里的真实抱怨

以下均为单条用户证据 `[SINGLE-SOURCE]`。保留原文是为了避免把真实问题改写成抽象功能名；它们用于发现机制，不用于估算发生率。

| 产品/出处 | 用户原话 | 揭示的问题 |
|---|---|---|
| ComfyUI #3856，QuietNoise，2025-05-11 | “Only the tab from which the prompt was queued will report progress information about that job.” | 状态属于浏览器标签页，而非持久任务。[cite:4] |
| ComfyUI #695，robinjhuang，2024-08-31 | “Currently when you cancel a workflow, it just hangs and it is unclear if it will be cancelled or not.” | 缺少 `cancelling` 过渡态。[cite:5] |
| ComfyUI #9309，civmaxai，2026-02-28 | “I'm so sick of accidentally cancelling a job that's been running for half an hour because the progress bar popped up where i was clicking.” | 浮层进度遮挡工作区，并放大危险误操作。[cite:6] |
| InvokeAI #6168，ufuksarp，2024-04-06 | “The Add Model button didn't feel intuitive.” | 首次依赖配置入口不符合心智模型。[cite:9] |
| InvokeAI #9699，Quasi-Social，2026-10-07 | “I can't find the controls needed to clear the model library queues.” | 队列存在但控制入口不可发现。[cite:11] |
| SD WebUI #13578，kabrio，2023-10-10 | “However the current queue status seems not to be visible in the UI.” | 当前生成反馈没有扩展成多用户队列反馈。[cite:13] |
| SwarmUI #751，edwardjteach，2025-05-01 | “If I have generations queued up and the page refreshes I can't see the active generation queue and outputs do not appear in the batch window on the right.” | 刷新后任务与结果路由同时丢失。[cite:18] |
| OpenHands #16267，rbren，2026-08-03 | “I came back to a long-running task, and wasn't sure if this shell script was stuck, or how long it had been running” | 长工具需要耗时和最近事件时间。[cite:23] |
| Eigent #1100，XavieLee，2026-01-28 | “Task stuck after submission, no error no hints or something else in frontend.” | 提交与执行之间也需要状态证据。[cite:28] |
| n8n #37360，NEC-AnGeL，2026-08-30 | “The agent simply remains on the loading animation indefinitely.” / “There is no visible error, no timeout message and apparently no backend workflow execution to inspect.” | 无限动画、无超时、无执行记录形成三重黑箱。[cite:32] |
| Activepieces #12386，AlbertMN，2026-04-04 | “The UI stays stuck on "Testing..." or "Agent running..." indefinitely” | 后端已成功，前端状态投影仍失败。[cite:44] |
| n8n 论坛，DanBoyDan，2023-08-12 | “I have not created 1 (one) working automation.” / “Why are you making everything so complicated? Over complicated even.” | 首次流失发生在“生成之前/首次跑通之前”。[cite:33] |
| n8n 论坛，Modular_Economy，2025-11-10 | “Because the workflow is already super complex (with dozens of google spreadsheet node, webhook and what not) its very hard to find which google spreadsheet node that I created.” | 只搜节点标题不够，用户需要搜索节点内部配置。[cite:35] |
| n8n 论坛，Darien_Kindlund，2024-04-18 | “I should be spending time creating – not time reorganizing.” | 画布整理成为额外劳动；原帖后续注明自动布局已加入，证据有版本边界。[cite:34] |
| ComfyUI 论坛，m76，2025-08-28 | “It makes the entire workflow an incomprehensible disjointed mess.” | 隐藏连线让画面更干净，却破坏因果链。[cite:45] |
| Node-RED 论坛，vikozo，2022-04-28 | “But i can't find which flow to "hold" this server node because all is deleted” | 隐藏配置与画布状态脱节，报错缺少定位入口。[cite:40] |
| n8n 论坛，mieubrisse，2025-07-31 | “So it seems like the second request is somehow getting listed as ‘done’ (it gets the green checkmark on the graph and the workflow itself completes), but it’s not actually completing.” | 绿色勾与真实外部副作用冲突。[cite:36] |
| Claude Code #28240，prezzz，2026-02-24 | “The prompt keeps appearing and cannot be whitelisted for the session, making the workflow unusable.” | 重复、无法记忆的低信息审批造成疲劳。[cite:46] |
| Claude Code #105184，cby-inc，2026-10-26 | “youre going to hang for hours on a prompt” | 无人值守任务被静默审批阻断。[cite:47] |
| n8n 论坛，n8n-er，2025-11-13 | “But before the actual sending, I would like to approve the content.” / “It is handled in another workflow which increase maintanance, and it missing some original workflow context.” | 用户要的是保留上下文的风险审批，不是不要审批。[cite:48] |

**反证也很重要：** 同一个 n8n“复杂”主题中，BramKn 表示理解 items 的工作方式后转为喜欢该工具。这说明节点模型并不天然难用；首次心智模型、排错反馈和默认路径，比永久删除高级能力更关键。[cite:33]

## 5. 六个研究问题的答案

### 5.1 多任务并行：怎么表达“在跑、卡住、等我决定”

**推荐的信息架构不是任务列表，而是注意力矩阵。** 默认顺序：

1. **等你**：待审批、待澄清、待验收、恢复时需要确认未知副作用；
2. **异常**：失败、超时、疑似卡住、状态不可知；
3. **在跑**：当前阶段、已耗时、最近实质事件；
4. **排队**：位置和依赖；
5. **已完成但未读**：结果/回执入口，随后归档。

每行至少包含：任务名、状态文字与图形、当前阶段、已运行时长、最近实质事件距今年龄、下一步动作。颜色只做辅助，不能单独承载语义。

- **goose 做对了轻量提醒**：蓝色运行、绿色离开期间完成、红色错误。[cite:24]
- **ComfyUI 做对了队列—历史—资产衔接**。[cite:1]
- **n8n 做对了 Waiting 作为独立执行状态**。[cite:31]
- **Marguerite 应再多走一步：** 将“等待你”从计数提升为跨会话可行动队列，并让“卡住/状态未知”不再借用运行中动画。

### 5.2 长任务进度：什么场景下哪种更可信

| 表达 | 适用场景 | 可信条件 | 不适用 |
|---|---|---|---|
| 百分比 | 固定批次、已知文件量、确定步骤且每步成本可估计 | 分母真实、分子来自完成事件；能解释回退 | 开放式 Agent、动态新增子任务 |
| 阶段 | 研究→生成→验证→交付等语义流程 | 阶段由后端事件推进，可显示跳过/失败 | 用定时器自动换阶段 |
| 绝对计数 | 已读 14 文件、3/8 步骤、2/20 图片 | 只统计真实完成，不把调用当成功 | 总量未知却伪装成 x/y |
| 心跳 | 长工具、远程连接、后端存活 | 明示“仅表示存活”，同时给最近事件时间 | 用心跳重置实质进度 |
| 日志流 | 排错、审计、专家复核 | 可过滤、持久、与 run/step 关联 | 作为唯一主进度 |

Nielsen 的经典响应时间原则建议长操作提供进度，无法知道总量时报告绝对工作量，spinner 只是最后手段。[cite:50] 对 Agent 更稳妥的组合是：

**当前阶段 + 已完成绝对量 + 已运行时长 + 最近实质事件年龄 + 可展开日志。**

避免“假进度条”的硬约束：

- 不用墙钟自行增加百分比；
- 不把心跳、token 输出或工具调用次数直接等同于完成度；
- 总量变化时明确“计划已扩展”，而非让百分比无解释倒退；
- 外部结果未知时显示“结果待对账”，不显示成功；
- 取消要有 `cancelling`，成功取消与仅发出取消请求分开。[cite:5]

### 5.3 审批与回执：执行前看懂，执行后相信

**执行前的最小信息单元：**

- 动词：删除、修改、发送、购买、执行；
- 对象：哪个文件、账号、收件人、工作区；
- 范围：单条/批量、目录/整库、当前会话/长期授权；
- 具体参数或 diff；
- 副作用与不可逆性；
- 备份/撤销路径；
- 审批超时后发生什么。

n8n 将工具名和 AI 参数送到审批渠道，OpenHands 用风险策略决定何时打断，都是正确方向。[cite:20][cite:30]

**执行后的最小回执单元：**

- 审批 ID、决定、决定者与时间；
- 实际执行的工具和参数摘要；
- 成功/失败/结果未知，而不是只有“已批准”；
- 外部系统 ID、diff、产物路径与哈希、验证命令和退出结果；
- 失败时的恢复动作，未知副作用时禁止盲目重放。

Amershi 等人的 Human-AI Interaction 准则强调解释系统行为、支持纠正、传达行为后果与全局控制；Bainbridge 的自动化悖论则提醒我们，不能让操作者平时脱离情境、异常时却突然承担责任。[cite:52][cite:53]

### 5.4 参数收敛：从几十个参数到几个默认档位

默认档应该按**用户结果**命名，而不是按内部技术枚举命名。例如“快速草稿 / 标准交付 / 深度打磨”比一堆并发数、轮次、模型温度更容易选择。每个档仍应可查看它改变了什么。

渐进披露的有效条件：

- 高频参数首屏可见，高级参数按需展开；[cite:49]
- 显示模型/模式推荐值、当前值与默认值的差异；
- Advanced 标题显示已改项数量；
- 提供单项和全部恢复默认；
- 当 preset、模式、手工值、历史召回互相覆盖时，显示“谁覆盖了谁”；
- 不因简化而隐藏必需凭据、风险、工作区归属或发布范围。

InvokeAI 的“推荐值 + 已改项 + 恢复默认 + 历史召回”最完整，ComfyUI App Mode 则证明另一种路线：**由懂工作流的人替使用者预先做参数治理。**[cite:2][cite:7]

### 5.5 一句话到成品：在哪里让人介入

推荐的默认路径只有四类介入点：

1. **意图真的歧义且会改变结果时**：给可选项，不做开放式审问；
2. **高成本或高风险的承诺前**：工作区、发布范围、付费/外部动作、不可逆操作；
3. **测试/草稿到正式发布之间**：Activepieces 的 Test/Publish、n8n 的生成后检查凭据都是好样本；[cite:29][cite:41]
4. **交付验收**：接受、指出修改、查看证据，而不是每一步都批准。

普通只读工具、可逆局部动作应自动执行；同类低风险审批可合并或按明确作用域记忆。介入点太多会把“自动化”变成远程摇柄：用户不能离开，Agent 也不能连续工作。反之，无人值守时等待审批必须成为可远程通知的显式状态，而不是 spinner。[cite:46][cite:47]

### 5.6 空状态与首次使用：30 秒内知道能做什么

首屏至少回答三件事：

- **它能帮我完成什么结果**：不是技术名词列表；
- **我可以点哪一个开始**：三个与当前角色/能力匹配的可运行示例；
- **开始前缺什么**：模型、凭据、项目目录等，只在缺失时出现，并给一键修复路径。

Activepieces 的提示框 + 建议 chips、ComfyUI 模板 + 模型检查、SwarmUI 默认安装 + starter model，分别对应这三点。[cite:3][cite:15][cite:41] 空状态不应只有“暂无数据”，也不应把新手直接丢进空白节点画布。

## 6. 可直接借鉴的模式清单

| 模式 | 解决的问题 | 适用场景 | 代价/约束 |
|---|---|---|---|
| 状态色 + 文字 + 年龄 | 不知道哪个在跑、哪个等自己 | 所有并行任务行 | 需要可靠事件时间；颜色不能单独编码 |
| “等待你”优先队列 | 审批沉底、无人值守被卡住 | 多会话/多 Agent | 需要跨会话统一排序与深链 |
| 双时钟：运行年龄 + 沉默年龄 | 分不清长任务与卡住 | shell、生成、远程 API | 沉默不自动等于失败，只给诊断入口 |
| 阶段 + 绝对计数 | 开放任务没有可信百分比 | 研究、创作、交付流水线 | 需要真实阶段事件和计数口径 |
| 心跳与进展分离 | 把“活着”误当“有进展” | 长连接、长工具 | UI 必须明示心跳含义 |
| 持久运行注册表 | 刷新/换窗口后任务消失 | 所有长任务 | 需要服务端快照、事件序号与重放边界 |
| `cancelling` 过渡态 | 不知道取消是否生效 | 可中断长任务 | 后端需区分请求取消与确认取消 |
| 完成未读 + 结果深链 | 后台做完没人知道 | 多任务、桌面浮球 | 已读要按 run，不应只按当前页 |
| 审批预告 → 决定 → 实际结果 | “批准了”被误当“做成了” | 危险/外部操作 | 需要 action/approval/receipt 关联 ID |
| 未知副作用不自动重放 | 恢复时重复发信、扣费、写入 | 断线恢复、checkpoint replay | 需记录外部完成边界，必要时人工对账 |
| 模型推荐值 + 已改项计数 | 参数太多、默认值不明 | 图像、模型、Agent 模式 | 需要可解释的默认来源 |
| “谁覆盖了我”参数来源 | 用户改了却不生效 | preset、模式、手工覆盖 | 需要参数 provenance，而非只存最终值 |
| App Mode/Recipe 外壳 | 专家工作流难交给普通用户 | 可复用工作流 | 需要作者治理输入、输出和默认视图 |
| 草稿 → 测试 → 发布 | 一句话生成直接上线 | 自动化与 Agent 配置 | 草稿与线上版本需要明确边界 |
| 角色化示例 + 依赖预检 | 首屏不知道能做什么 | 首次使用、空项目 | 示例必须真实可运行，缺依赖可修复 |

## 7. 反模式清单

| 反模式 | 为什么看着炫、实际增负 |
|---|---|
| 无限 spinner 作为唯一状态 | 不回答在做什么、还要多久、是否失败；多个产品原帖都指向此问题。[cite:32][cite:44] |
| 装饰条使用任意百分比长度 | 用户天然把长度读成完成度；若没有真实分母，就是假进度。 |
| 绿色勾先于外部事实 | “已批准”“已调用”“已返回消息”都不等于外部动作已成功。[cite:36] |
| 心跳推动进度 | 进程活着不代表任务前进，会掩盖死循环和无输出工具。 |
| 原始日志代替主进度 | 普通人找不到阶段与异常；Node-RED 还证明嘈杂日志会挤掉关键记录。[cite:38] |
| 每一步都审批 | 产生审批疲劳，破坏无人值守；高频低信息弹窗最终被机械点击。[cite:46] |
| 恢复时从头自动重跑 | 可能重复发信、扣费或修改外部系统。[cite:26][cite:43] |
| 隐藏连线/层级却没有依赖视图 | 视觉更干净，因果更难追踪。[cite:45] |
| 浮动进度条覆盖工作区 | 状态组件反客为主，甚至造成误取消。[cite:6] |
| 原始 RPC 名、runId、JSON 作为主角 | 把协议调试器误当产品界面，增加回忆而非识别成本。[cite:51] |
| 空白节点画布作为首次体验 | 用户先学工具概念，再考虑自己的目标，首次成功被推迟。[cite:33][cite:39] |
| 断连时归零 | “没有任务”与“不知道有没有任务”是两种状态，归零会制造虚假安心。 |

## 8. Marguerite 当前做对了什么、短板在哪里

### 8.1 多任务并行

**已经做对：**

- 顶栏同时呈现运行数和审批数，断连时使用 `null`/`—`，没有把未知审批数伪装成 0。[TopbarStatusBand.vue](file:///d:/Downloads/Marguerite/webui/src/components/shell/TopbarStatusBand.vue#L46-L86)、[App.vue](file:///d:/Downloads/Marguerite/webui/src/App.vue#L906-L913)
- Sessions 行已有 `needsInput/running/queued/failed/timeout/interrupted/cancelled` 等状态文字，并显示相对更新时间；等待输入也有独立色彩。[SessionsLedger.vue](file:///d:/Downloads/Marguerite/webui/src/components/sessions/SessionsLedger.vue#L37-L57)、[SessionsLedger.vue](file:///d:/Downloads/Marguerite/webui/src/components/sessions/SessionsLedger.vue#L109-L153)

**明显短板：**

- 任务工作区是一个全局单 run 视图，没有会话选择器；side-chat、subagent、CLI/TUI/MCP 事件会被主动丢弃。它能避免串台，却不能承担多任务总览。[useTaskWorkspace.ts](file:///d:/Downloads/Marguerite/webui/src/composables/task/useTaskWorkspace.ts#L58-L73)
- Sessions 的 trace 对 running 固定 `72%`、queued 固定 `18%`、needsInput 固定 `60%`。它实际只是状态色带，但长度非常像进度，容易形成不必要的误读。[SessionsLedger.vue](file:///d:/Downloads/Marguerite/webui/src/components/sessions/SessionsLedger.vue#L138-L153)
- 任务浮球在 RPC 失败时把 pending 和通知清零，外观等同空闲；这与顶栏“未知不归零”的纪律不一致。[TaskOverlayView.vue](file:///d:/Downloads/Marguerite/webui/src/views/TaskOverlayView.vue#L144-L160)

### 8.2 长任务进度与卡住检测

**已经做对：**

- 任务步骤来自 `router_decision/step_start/step_finish/artifact.updated/done`，不是前端自造步骤；步骤有真实状态和完成后耗时。[useTaskWorkspace.ts](file:///d:/Downloads/Marguerite/webui/src/composables/task/useTaskWorkspace.ts#L242-L317)、[StepList.vue](file:///d:/Downloads/Marguerite/webui/src/components/task/StepList.vue#L103-L124)
- 当前 Chat 的软看门狗明确把 `run_heartbeat` 视为 liveness-only，不用它重置实质进展；内容静默 30 分钟后给出等待/中断选择。[useChatStallWatchdog.ts](file:///d:/Downloads/Marguerite/webui/src/composables/chat/useChatStallWatchdog.ts#L17-L37)、[useChatStallWatchdog.ts](file:///d:/Downloads/Marguerite/webui/src/composables/chat/useChatStallWatchdog.ts#L135-L165)
- 工作证据条展示步骤、失败、在跑工具组、上下文压力等真实计数，而不是只放动画。[WorkEvidenceStrip.vue](file:///d:/Downloads/Marguerite/webui/src/components/chat/WorkEvidenceStrip.vue#L10-L36)

**明显短板：**

- 任务页的 refresh 只是重新订阅；源码明确写明没有 `task.get` 可重新水合。刷新后无法证明步骤与产物恢复完整，这是 ComfyUI/SwarmUI 同类问题在 Marguerite 的真实对应点。[useTaskWorkspace.ts](file:///d:/Downloads/Marguerite/webui/src/composables/task/useTaskWorkspace.ts#L433-L444)
- 软看门狗在 tool-running、approval-pending、ensemble-running 时完全暂停；等待审批有全局提醒是合理的，但一个 shell 长时间无输出也可能因此永远没有软卡住提示。[useChatStallWatchdog.ts](file:///d:/Downloads/Marguerite/webui/src/composables/chat/useChatStallWatchdog.ts#L104-L153)
- 任务状态只有 `idle/running/completed/partial/failed`，步骤只有 `pending/in_progress/done/failed`；等待审批、取消中、排队、结果未知不在这套任务投影里。[useTaskWorkspace.ts](file:///d:/Downloads/Marguerite/webui/src/composables/task/useTaskWorkspace.ts#L41-L44)

### 8.3 审批与事后回执

**已经做对，而且是当前最有价值的基础：**

- 全局审批会在重连时从 `/api/approvals` 重新 seed，并订阅 exec/plugin 的 requested/resolved；还能进入被阻断会话。[App.vue](file:///d:/Downloads/Marguerite/webui/src/App.vue#L2274-L2283)、[App.vue](file:///d:/Downloads/Marguerite/webui/src/App.vue#L2329-L2386)
- 审批卡展示对象、命令、结构化意图、范围、副作用、不可逆与备份状态，支持允许一次、同类允许、拒绝和倒计时。[ApprovalCard.vue](file:///d:/Downloads/Marguerite/webui/src/components/chat/turn/interrupt/ApprovalCard.vue#L45-L160)、[ApprovalCard.vue](file:///d:/Downloads/Marguerite/webui/src/components/chat/turn/interrupt/ApprovalCard.vue#L282-L346)
- 交付回执不依赖模型自述：展示验证命令、文件 diff、产物存在性与哈希对账状态、预算和未证实项；证据不齐会显示“未交付”。[DeliveryReceiptCard.vue](file:///d:/Downloads/Marguerite/webui/src/components/chat/turn/receipt/DeliveryReceiptCard.vue#L1-L13)、[DeliveryReceiptCard.vue](file:///d:/Downloads/Marguerite/webui/src/components/chat/turn/receipt/DeliveryReceiptCard.vue#L35-L123)

**明显短板：**

- 审批结果行表达 approved/denied/expired/unavailable，交付回执则表达整个回合的交付事实；从代码看，两者不是一张“这次批准造成了什么实际副作用”的因果卡。[ApprovalCard.vue](file:///d:/Downloads/Marguerite/webui/src/components/chat/turn/interrupt/ApprovalCard.vue#L348-L374)
- 任务页人工审查明确只是台账、不阻断流水线。界面已有 hint 诚实说明，这是好事；但若“质量门”被理解成硬门，仍需持续避免过度承诺。[TaskWorkspaceView.vue](file:///d:/Downloads/Marguerite/webui/src/views/TaskWorkspaceView.vue#L1-L7)

### 8.4 参数收敛

**已经做对：**

- 模式有统一的人类别名，任务页显示真实 route/strategy，缺失值用 `—`，不编造。[ModeImpactCard.vue](file:///d:/Downloads/Marguerite/webui/src/components/task/ModeImpactCard.vue#L19-L40)
- Runtime 面板按“决定/环境/约束/证据”组织，只读展示模式、审批策略、编排上限和质量结论；数据源不可用时不填假默认值。[RuntimePanel.vue](file:///d:/Downloads/Marguerite/webui/src/components/workbench/RuntimePanel.vue#L33-L115)、[RuntimePanel.vue](file:///d:/Downloads/Marguerite/webui/src/components/workbench/RuntimePanel.vue#L308-L345)

**明显短板：**

- 任务操作台直接暴露 `plans.analyze`、`plans.create`、手工 `runId/taskId` 和 240 字符 JSON 截断；这更像 RPC 调试面板，不像“许愿到成品”的主路径。[TaskWorkspaceView.vue](file:///d:/Downloads/Marguerite/webui/src/views/TaskWorkspaceView.vue#L77-L141)、[TaskWorkspaceView.vue](file:///d:/Downloads/Marguerite/webui/src/views/TaskWorkspaceView.vue#L164-L185)
- Goal 面板也直接出现 `goal.create/edit/blocked/begin_round`；已有 rounds 和 completed/total steps 的好基础，但缺默认目标模板、动作语言和高级折叠。[GoalPanel.vue](file:///d:/Downloads/Marguerite/webui/src/components/workbench/GoalPanel.vue#L14-L67)

### 8.5 人工介入点

**已经做对：**

- 审批可以等待人，步骤完成后可打开产物并通过/打回；失败操作会如实回显，不伪造成功。[StepList.vue](file:///d:/Downloads/Marguerite/webui/src/components/task/StepList.vue#L125-L154)、[TaskWorkspaceView.vue](file:///d:/Downloads/Marguerite/webui/src/views/TaskWorkspaceView.vue#L58-L72)
- Chat 同时有计划卡、审批、澄清、继续/中止和 live activity，具备把介入留在当前工作上下文的条件。[ChatView.vue](file:///d:/Downloads/Marguerite/webui/src/views/ChatView.vue#L420-L444)、[ChatView.vue](file:///d:/Downloads/Marguerite/webui/src/views/ChatView.vue#L594-L625)

**明显短板：**

- “等待审批”在 App 层很强，在 task store 的粗状态中却不是独立类别；因此用户跨视图看到的任务语义可能不一致。
- 原始操作按钮过多且平铺，无法区分默认主路径、罕见恢复动作和危险动作。

### 8.6 空状态与首次使用

**已经做对：**

- 空白 Chat 不是一句“暂无消息”，而是角色化建议 chips 和最近项目入口。[ChatView.vue](file:///d:/Downloads/Marguerite/webui/src/views/ChatView.vue#L240-L260)、[EmptyStateChips.vue](file:///d:/Downloads/Marguerite/webui/src/components/chat/EmptyStateChips.vue#L1-L54)
- 首次配置有 provider 选择、凭证、真实 probe 的步骤；保存成功但探测失败不会被写成 ready。[OnboardingOverlay.vue](file:///d:/Downloads/Marguerite/webui/src/components/OnboardingOverlay.vue#L190-L240)

**明显短板：**

- Workbench 冷启动/收起时，右侧悬浮条是唯一入口；没有 active item 时主体不挂载，缺少在原地解释“这里能放什么、先打开什么”的引导。[AppWorkbench.vue](file:///d:/Downloads/Marguerite/webui/src/components/workbench/AppWorkbench.vue#L158-L170)
- Task/Goal 空态主要是提示文字和原始输入框，尚未复用 Chat 已经做得好的“角色化示例 + 可立即开始”模式。

## 9. 给 Marguerite 的建议：便宜与昂贵分开

### 9.1 改起来便宜：现有事件与组件内的重排、文案和呈现

| 优先级 | 建议 | 解决的同类问题 | 主要落点 |
|---|---|---|---|
| P0 | 把 Sessions 固定百分比 trace 改为等长状态线/非量化标记，保留文字状态 | 假进度 | SessionsLedger |
| P0 | 浮球断连显示中性未知态，不把 pending 清零成空闲；恢复后再更新 | “没有”与“不知道”混淆 | TaskOverlayView |
| P0 | 将现有 replay 明示为“整任务重发（可能重复副作用）”，留在危险/开发者操作区，不能改称“恢复” | 当前后端语义就是 `reset_and_reissue`；[checkpoint_rpc.rs](file:///d:/Downloads/Marguerite/core/src/gateway/checkpoint_rpc.rs#L84-L104) | TaskWorkspaceView |
| P1 | Sessions 默认把 needsInput、failed/timeout 排在 running 前，并给“等待你”过滤 | 审批与异常沉底 | Sessions 现有列表与 AttentionStrip |
| P1 | 当前工具行持续显示已耗时和最近实质事件；只提示“长时间无输出”，不直接宣判卡死 | OpenHands 长 shell 问题 | Chat live activity |
| P1 | 把计划/长任务操作改为“预览计划、创建计划、暂停、续跑、保存检查点、放弃”；手工 ID 和原始 JSON 收进“开发者详情” | RPC 调试器感、入口过多 | TaskWorkspaceView |
| P1 | Goal 使用“目标、暂停原因、开始下一轮”等动作语言，隐藏 RPC 名；rounds/steps 保留 | 参数与动作难理解 | GoalPanel |
| P1 | Workbench 空态在原地放少量“打开任务/终端/运行态”动作；复用 AddMenu，不新增页面 | 找不到工作台入口 | AppWorkbench/WorkbenchHost |
| P2 | Task/Goal 空态加入少量角色化示例和“从当前会话带入”，复用 Chat 的空态策略 | 首次不知道能做什么 | TaskPanel/GoalPanel |
| P2 | 高级区显示已改项数量、恢复默认；先覆盖现有模式与 Goal 控件，不新建参数体系 | 参数收敛 | 现有 Mode/Goal 控件 |

这些修改可以明显改善可理解性，但它们**不能**解决刷新恢复、跨会话统一状态和真实卡住检测，不应被包装成完整方案。

### 9.2 改起来贵：需要服务端事实、协议或跨视图状态改造

| 优先级 | 建议 | 为什么贵 | 完成时应看到的结果 |
|---|---|---|---|
| P0 | 建立持久 Run Registry 与 `task.get/list` 快照：按 `sessionKey + taskId + eventSeq` 水合，支持断线重放 | 当前只有单 run 内存投影，没有 task.get；涉及后端存储、事件序号、幂等和多客户端 | 刷新/重启后，步骤、等待、产物、回执与断线前一致；不收其他会话串台 |
| P0 | 用关联 ID 串起 approval → action → observation → external result → delivery receipt | 需要统一审批、工具、外部副作用和回执的数据模型 | 每个危险动作都能回答“谁批准、实际做了什么、证据在哪、结果是否未知” |
| P1 | 在现有 Sessions/Chat/Workbench 上建立共享多 run 投影，不新增页面 | 当前 task store 刻意只跟一个 run；全局状态涉及会话、子 Agent、queued turn 与审批合并 | 一屏识别等待你/异常/运行/排队，点击回到正确 run |
| P1 | 后端工具级心跳、耗时、最近事件与可分派 deadline | 前端无法可靠区分长计算、无输出正常任务与死进程 | 长 shell 可显示年龄和沉默；超时进入可操作异常，不永久 spinner |
| P1 | 安全恢复协议：成功步骤跳过，未知外部结果要求对账 | 需要 checkpoint 边界、外部幂等键和恢复策略 | 恢复不会重复发信/扣费；未知项明确等人确认 |
| P2 | 参数 preset 与 provenance schema：默认、模式、手工、历史召回的来源可解释 | 只改前端无法可靠回答“谁覆盖了我” | 默认档可用，高级项可审计，覆盖关系可见 |

### 9.3 不建议做的事

- 不新增“任务中心 2.0”独立页面来掩盖现有 Sessions、Task、Goal 的分裂；应先共享投影。
- 不给所有任务补一条百分比；开放 Agent 任务用阶段与绝对量更诚实。
- 不把所有工具都改成审批；应优化风险分层与等待通知。
- 不把 Chat 的丰富 live activity 再复制到每个面板；应共享同一份 run 事实。
- 不把原始日志、RPC 名和 JSON 当成“专家感”；专家需要的是可诊断性，不是协议噪声。

## 10. 建议的验证场景

以下是后续实现的验收场景，不是本轮已经执行过的测试：

1. **三任务并行：** 一个在跑、一个等审批、一个长时间无输出；用户回来后无需逐个点开即可说清三者状态与下一步。
2. **刷新与重启：** 长任务中途刷新 WebUI、重启桌面壳，步骤、审批、产物、已耗时和未读完成不丢，不出现假 0% 或假 100%。
3. **危险操作：** 用户执行前能复述对象、范围和不可逆后果；执行后能从审批记录打开实际 diff/外部结果/验证证据。
4. **未知副作用：** 外部请求已发出但连接断开，恢复界面显示“结果待对账”，不自动重放。
5. **参数覆盖：** 选择默认档、修改高级项、召回历史配置后，界面能解释最终值来自哪里。
6. **首次使用：** 新用户从空状态选择一个真实示例，缺模型/项目时得到就地修复；主路径无需输入 runId、taskId 或阅读 JSON。
7. **断连：** 顶栏、Sessions、浮球对“未知”的表达一致，任何一处都不把断连显示为全部空闲。

## 11. 最终判断

Marguerite 已经拥有两块很多产品反而没做顺的能力：**结构化危险操作审批**与**带证据的交付回执**。当前真正拖后腿的是中间那段：任务事实仍是单 run、内存型、跨视图口径不一的投影。

所以最短的产品路线不是“更多面板、更多动画、更多参数”，而是：

> **让每一次许愿都成为一个可恢复的承诺；让每一次等待都有明确归属；让每一次完成都能对账。**

这一步做顺以后，节点、蜂群、多 Agent、视频、3D 或办公能力才是在同一个可信工作台上的能力，而不是各自需要用户盯着的黑箱。

## 12. 访问失败与未采用材料

- ScienceDirect 的 Bainbridge 页面触发人机验证，改用 IFAC 托管论文 PDF；Semantic Scholar 的 Purchase PDF 返回空内容，改用 Springer 摘要。[cite:53][cite:54]
- Reddit、Hacker News 的定向检索没有获得足够贴题且能逐字核验的原帖，因此未采用二手转述。
- 中文 CSDN、博客园、51CTO 等结果多数是教程或 SEO 功能稿，未为覆盖站点而凑数；中文用户证据采用可直接打开的 ComfyUI 官方论坛与 n8n 社区。
- Node-RED 一条猜测的 Deploy 文档路径返回 404，未据此作结论；改用实际可读的 Nodes/Debug/First Flow 文档。
- 外部产品未实机操作，本报告不声称验证了其当前视觉细节、交互延迟或 issue 修复状态；官方截图链接保留在对应文档中。

## Sources

<a id="cite-1"></a>[cite:1] [ComfyUI：Job History - Queue and Past Runs](https://docs.comfy.org/interface/job-history)

<a id="cite-2"></a>[cite:2] [ComfyUI：APP mode guide](https://docs.comfy.org/interface/app-mode)

<a id="cite-3"></a>[cite:3] [ComfyUI：Templates](https://docs.comfy.org/interface/features/template)

<a id="cite-4"></a>[cite:4] [ComfyUI frontend #3856：刷新/多标签页进度问题](https://github.com/Comfy-Org/ComfyUI_frontend/issues/3856)

<a id="cite-5"></a>[cite:5] [ComfyUI frontend #695：需要 Cancelling 状态](https://github.com/Comfy-Org/ComfyUI_frontend/issues/695)

<a id="cite-6"></a>[cite:6] [ComfyUI frontend #9309：浮层进度条导致误取消](https://github.com/Comfy-Org/ComfyUI_frontend/issues/9309)

<a id="cite-7"></a>[cite:7] [InvokeAI：Generate Panel Reference](https://invoke-ai.github.io/InvokeAI-7/users-guide/image-generation/generate-panel/)

<a id="cite-8"></a>[cite:8] [InvokeAI：Generating and modifying still images](https://invoke-ai.github.io/InvokeAI-7/users-guide/image-generation/introduction/)

<a id="cite-9"></a>[cite:9] [InvokeAI #6168：Add Model 入口](https://github.com/invoke-ai/InvokeAI/issues/6168)

<a id="cite-10"></a>[cite:10] [InvokeAI #6830：Gallery 与 Layers 同显](https://github.com/invoke-ai/InvokeAI/issues/6830)

<a id="cite-11"></a>[cite:11] [InvokeAI #9699：清理模型队列入口](https://github.com/invoke-ai/InvokeAI/issues/9699)

<a id="cite-12"></a>[cite:12] [AUTOMATIC1111 Stable Diffusion WebUI：官方 README](https://github.com/AUTOMATIC1111/stable-diffusion-webui/blob/master/README.md)

<a id="cite-13"></a>[cite:13] [SD WebUI #13578：队列状态不可见](https://github.com/AUTOMATIC1111/stable-diffusion-webui/issues/13578)

<a id="cite-14"></a>[cite:14] [SD WebUI #8039：Override settings 混淆](https://github.com/AUTOMATIC1111/stable-diffusion-webui/issues/8039)

<a id="cite-15"></a>[cite:15] [SwarmUI：Basic Usage](https://github.com/mcmonkeyprojects/SwarmUI/blob/master/docs/Basic%20Usage.md)

<a id="cite-16"></a>[cite:16] [SwarmUI：Advanced Usage](https://github.com/mcmonkeyprojects/SwarmUI/blob/master/docs/Advanced%20Usage.md#custom-workflows-comfyui)

<a id="cite-17"></a>[cite:17] [SwarmUI #28：队列与阶段进度](https://github.com/mcmonkeyprojects/SwarmUI/issues/28)

<a id="cite-18"></a>[cite:18] [SwarmUI #751：刷新后恢复生成会话](https://github.com/mcmonkeyprojects/SwarmUI/issues/751)

<a id="cite-19"></a>[cite:19] [OpenHands：Agent Canvas Conversations](https://docs.openhands.dev/openhands/usage/agent-canvas/conversations)

<a id="cite-20"></a>[cite:20] [OpenHands：Security & Action Confirmation](https://docs.openhands.dev/sdk/guides/security)

<a id="cite-21"></a>[cite:21] [OpenHands：Events](https://docs.openhands.dev/sdk/arch/events)

<a id="cite-22"></a>[cite:22] [OpenHands：Stuck Detector](https://docs.openhands.dev/sdk/guides/agent-stuck-detector)

<a id="cite-23"></a>[cite:23] [OpenHands #16267：长任务耗时不可见](https://github.com/OpenHands/OpenHands/issues/16267)

<a id="cite-24"></a>[cite:24] [goose：Session Management](https://block.github.io/goose/docs/guides/sessions/session-management/)

<a id="cite-25"></a>[cite:25] [goose：Reusable Recipes](https://block.github.io/goose/docs/guides/recipes/session-recipes/)

<a id="cite-26"></a>[cite:26] [Eigent v1.0.3：Durable Tasks 与恢复](https://www.eigent.ai/blog/eigent-v1-0-3-release-notes)

<a id="cite-27"></a>[cite:27] [Eigent v1.0.6：恢复、停止原因与运行历史](https://www.eigent.ai/blog/eigent-v1-0-6-release-notes)

<a id="cite-28"></a>[cite:28] [Eigent #1100：Task stuck](https://github.com/eigent-ai/eigent/issues/1100)

<a id="cite-29"></a>[cite:29] [n8n：AI Workflow Builder](https://docs.n8n.io/build/ways-of-building-workflows/ai-workflow-builder)

<a id="cite-30"></a>[cite:30] [n8n：Human-in-the-loop for AI tool calls](https://docs.n8n.io/advanced-ai/human-in-the-loop-tools/)

<a id="cite-31"></a>[cite:31] [n8n：All executions](https://docs.n8n.io/workflows/executions/all-executions/)

<a id="cite-32"></a>[cite:32] [n8n #37360：无限加载且无执行记录](https://github.com/n8n-io/n8n/issues/37360)

<a id="cite-33"></a>[cite:33] [n8n 社区：Great idea, terrible software](https://community.n8n.io/t/great-idea-terrible-software/29304)

<a id="cite-34"></a>[cite:34] [n8n 社区：Auto-Layout Nodes](https://community.n8n.io/t/auto-layout-nodes-please-got-created/44603)

<a id="cite-35"></a>[cite:35] [n8n 社区：搜索节点内部配置](https://community.n8n.io/t/how-to-search-something-specific-within-a-node/219387)

<a id="cite-36"></a>[cite:36] [n8n 社区：绿色完成与实际动作不一致](https://community.n8n.io/t/google-calendar-create-event-tool-hangs-and-never-finishes-but-workflow-reports-as-finished/159915/3)

<a id="cite-37"></a>[cite:37] [Node-RED：Nodes](https://nodered.org/docs/user-guide/editor/workspace/nodes)

<a id="cite-38"></a>[cite:38] [Node-RED：Debug Sidebar](https://nodered.org/docs/user-guide/editor/sidebar/debug)

<a id="cite-39"></a>[cite:39] [Node-RED：Creating your first flow](https://nodered.org/docs/tutorials/first-flow)

<a id="cite-40"></a>[cite:40] [Node-RED 论坛：如何定位报错节点](https://discourse.nodered.org/t/how-to-find-node-with-error/61931)

<a id="cite-41"></a>[cite:41] [Activepieces：Create an agent](https://www.activepieces.com/docs/agents/create)

<a id="cite-42"></a>[cite:42] [Activepieces：Debugging Runs](https://www.activepieces.com/docs/flows/debugging-runs)

<a id="cite-43"></a>[cite:43] [Activepieces：Durable Execution](https://www.activepieces.com/docs/install/architecture/durable-execution)

<a id="cite-44"></a>[cite:44] [Activepieces #12386：后端完成但前端永久运行](https://github.com/activepieces/activepieces/issues/12386)

<a id="cite-45"></a>[cite:45] [ComfyUI 论坛：Getnode/Setnode 与隐藏连线](https://forum.comfy.org/t/is-there-an-easy-way-to-replace-getnode-setnode-with-regular-links/3742)

<a id="cite-46"></a>[cite:46] [Claude Code #28240：重复且无法记忆的审批](https://github.com/anthropics/claude-code/issues/28240)

<a id="cite-47"></a>[cite:47] [Claude Code #105184：无人值守被审批阻断](https://github.com/anthropics/claude-code/issues/105184)

<a id="cite-48"></a>[cite:48] [n8n 社区：审批需要保留原工作流上下文](https://community.n8n.io/t/human-in-the-loop-ai-tools-middleware/221028)

<a id="cite-49"></a>[cite:49] [Jakob Nielsen：Progressive Disclosure](https://www.nngroup.com/articles/progressive-disclosure/)

<a id="cite-50"></a>[cite:50] [Jakob Nielsen：Response Times—The 3 Important Limits](https://www.nngroup.com/articles/response-times-3-important-limits/)

<a id="cite-51"></a>[cite:51] [Nielsen Norman Group：Recognition Rather Than Recall](https://www.nngroup.com/articles/recognition-and-recall/)

<a id="cite-52"></a>[cite:52] [Amershi 等：Guidelines for Human-AI Interaction，CHI 2019](https://www.microsoft.com/en-us/research/wp-content/uploads/2019/01/Guidelines-for-Human-AI-Interaction-camera-ready.pdf)

<a id="cite-53"></a>[cite:53] [Lisanne Bainbridge：Ironies of Automation](https://tc.ifac-control.org/4/1/newsletter/ironies-of-automation/@@download/file/Bainbridge1983_Automatica_Ironies%20of%20automation.pdf)

<a id="cite-54"></a>[cite:54] [Helen Purchase：Which Aesthetic has the Greatest Effect on Human Understanding?](https://link.springer.com/chapter/10.1007/3-540-63938-1_67)
