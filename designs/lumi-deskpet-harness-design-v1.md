# 露弥 Lumi 3D 桌宠 Agent Harness 架构设计

> 设计台账：2026-11-07 · lumi-deskpet · v1 · 关键决策 14 项 · 未知区 8 项 · 独立评审 待执行（本轮收尾前更新）
> 关联产物：`artifacts/deskpet-lumi/`（多视图设定图 ×2、可运行 3D 桌宠、人格规约、实机验证脚本与日志）

---

## 1. 需求规格

| 维度 | 内容 | 状态 |
|---|---|---|
| 目标与用途 | 以用户提供的两张短视频截图中的女童为原型，产出①多视图角色设定 ②可运行的 3D 桌宠 ③可驱动运行时的人格 | 已确认（用户原话：「以这个小孩为原型构建多视图，然后做出3D桌宠并赋予人格」） |
| 成功标准 | 四视图齐全且识别特征一致；桌宠在真实浏览器 `file://` 下渲染出可辨角色；人格参数变化**真实改变**运行时行为；零 JS 运行时错误 | 默认假设（用户未给量化验收口径，由本设计补齐并实测） |
| 验收来源（oracle） | `node verify-deskpet.cjs`：13 项真实浏览器断言，含像素级过曝采样与人格滑块反例；`node sync-persona.mjs --check` 守单一事实源 | 默认假设 |
| 任务结构 | 三段流水线：参考图 → 风格化设定图 → 程序化 3D 实现 + 人格规约 → 宿主运行时 | 已确认 |
| 数据/资源边界 | 仅本地文件；不联网、不读剪贴板/摄像头/文件系统、不持久化用户内容 | 默认假设（写进 `hard_rules`） |
| 硬约束 | 未成年人形象不得性化；不伪装真人；不诱导情感依赖；离线可运行 | 默认假设 + 伦理底线 |
| 用户与场景 | 单人桌面陪伴，长时间后台常驻，用户主要注意力在其他应用上 | 默认假设 |
| 边界（不做什么） | 不做任务型助理、不做 LLM 对话、不做语义记忆/用户画像、不做开机自启与系统托盘（当前原型） | 默认假设 |
| 技术栈约束 | 本机无外网 CDN 可用；仓库已有 `island3d/three.min.js`（Three.js UMD 全局，2022 版）；`webui/node_modules/playwright` + 本机 Chrome 可做实机验收 | 已确认（实测） |
| 模型策略与成本 | 陪伴型 ambient agent：全部认知步骤可由确定性代码完成；不接 LLM | 默认假设（§5 有显式质疑记录） |
| 效率与体感 | 首帧实测 **303ms**（本机 Chrome 埋点 `window.__LUMI_FIRST_FRAME_MS`，验收断言 <3000ms）；主动搭话最小间隔 12 分钟、每小时上限；一键全静默；无网络等待 | 已确认（实测） |

**澄清压缩说明**：用户此前多轮明确「你一轮对话全部做完，不用问我了」，本轮亦为「继续完成未完成的任务」。按 playbook §一（追问优先于给选项）与 §二（用户说「你来做」→ 给参考答案），此处把 11 个澄清维度一次性给参考答案并全部标注为「默认假设，可推翻」，不逐轮追问，不停在设计前等确认。用户可整体推翻任一假设。

**角色输入提取（只描述可见外貌，不评价）**：浅金中分长发低马尾、右侧银晶枝叶蝴蝶发冠带垂钻、灰绿色大眼、瓷白微粉肤色、安静矜持表情、黑色菱格钉珠泡泡袖礼服、珍珠水钻颈链。两张截图为同一帧，仅状态栏网速数值不同。

---

## 2. 架构范式 P

| 子维度 | 决策 | 理由 |
|---|---|---|
| 扩展方式 | 依赖注入 + 声明式数据：人格不写进 JS，全部在 `persona.json`；运行时只提供通用解释器 `applyBindings()` / `emit()` | 铁律 3「逻辑通用、数据可进化」；新增 mood / trait 只改数据 |
| 配置方式 | 声明式 JSON + 生成物 `persona.js`（带 sha256）；**单一事实源**，禁止手写副本 | `file://` 下不能 fetch 本地 JSON，故需 JS 副本；副本必须可校验、可再生成 |
| 部署拓扑 | 单进程、单页面、零服务端：浏览器页 → WebGL 渲染 + 本地状态机 | 桌宠是常驻运行时宿主，无后端需求；联网反而扩大隐私半径 |
| 编排模式 | 事件驱动固定管线（不是动态 function-calling）：`requestAnimationFrame` 动画环 + `setInterval(1000)` 状态机 tick | production-checklist T 层：固定管线不必配没人调用的工具注册表 |

**判别标准**：本对象是「可独立启动、常驻、有事件循环、有状态」的**运行时宿主**，不是 import 进来写代码的库，故适用 H 框架。它是 Agent Harness 的一个极简子类（陪伴型 ambient agent），不是通用任务型 Agent。

---

## 3. 技术栈选型

| 项 | 选型 | 理由 |
|---|---|---|
| 语言 | ES5 风格 JavaScript（内联脚本）+ Node.js（生成/验收脚本） | 浏览器 `file://` 直接执行，无需构建、无模块加载器 |
| 运行时/框架 | Three.js UMD（`three.min.js`，本地 607,790 字节）+ 原生 DOM/Canvas | 仓库已有；实测 `MathUtils` / `OctahedronGeometry` / `CanvasTexture` / `sRGBEncoding` / `NoToneMapping` 均存在 |
| 关键依赖 | Playwright（`../../webui/node_modules/playwright`）+ 本机 Chrome `C:\Program Files\Google\Chrome\Application\chrome.exe` | 真实渲染验收，非静态检查 |
| 运行环境 | Windows / Chrome，`file://` 协议；WebGL（headless 用 SwiftShader） | 用户环境；离线 |

**模型组合**（四分类档位；本设计不依赖任何具体模型，故不虚构规格与价格）

| 档位 | 候选模型 | 职责 | 单价量级 | 预估 token 占比 |
|---|---|---|---|---|
| 确定性代码 | — | 全部：渲染、状态机、情绪转移、台词选择、人格求值、偏好持久化 | 0 | 0%（运行时） |
| 决策型模型 | 不采用 | — | — | 0% |
| 快速低价 LLM | 不采用 | — | — | 0% |
| 强力 LLM | 不采用 | — | — | 0% |
| （一次性，非运行时） | 图像生成模型 ×2 张 | 产出多视图设定图 | 约 5–10 credits/张，本轮实耗 2 张 | 不适用（非 token 计费） |

> 知识库 `models/core/` 未收录适用于「陪伴型常驻桌宠」的模型条目；按 knowledge-policy 5.3 未收录通则，此处不推荐具体模型、不引用价格。

---

## 4. 六层设计（每层 = 决策 + 落地规格）

### 4.1 E 执行循环
- **设计决策**：两个并行循环，无 LLM 推理循环。
  - 动画环 `frame(now)`：`requestAnimationFrame`，每帧 ≤16.7ms 预算，负责插值、眨眼、呼吸、摆头、视线、渲染。
  - 治理环 `setInterval(1000)`：每秒跑 `tickMood` / `tickProactivity` / `updateDiag`。
  - **终止条件**：由用户关闭页面或按 `F` 进专注模式（全静默）；不设「模型自评完成」——本设计无模型自评。
  - **防跑飞**：无网络调用、无循环工具调用；状态机转移有 `cooldown_ms` + `priority` + `decay.after_ms` 三重上界；每小时与每会话发言次数硬上限（`per_hour_cap` / `max_bubbles_per_session`）。
  - **失败回喂**：WebGL 初始化 `try/catch` → 显示 `#fatal` 明确原因；资源缺失（persona.js / three.min.js）显式报错，不静默降级；`localStorage` 失败静默但**不影响运行**（偏好是可选增强，非主链路）。
  - **打转检测**：不适用（无工具调用循环）。等价保护是 `pointer.region` 变化的 9s 冷却，防止鼠标抖动反复触发 `curious`。
  - **可中断**：`F` 专注模式立即 `emit('focus_mode_on')` 回 calm、清气泡、屏蔽一切主动发言；`H` 隐藏 UI 不影响渲染。
- **落地规格**：`frame()` 用 `k = 1 - exp(-dt*4.2)` 做参数指数插值，避免情绪切换时几何突变；`dt` 上限 0.05s 防后台标签页恢复时跳变。

### 4.2 T 工具注册
- **设计决策**：本运行时**不向任何模型暴露工具**（无模型调用）。能力以固定管线函数存在，注册 ≠ 披露 ≠ 授权在这里退化为「注册即内部可用，不对外披露」。
  - 执行环境：全部在浏览器页内；**凭证不进执行环境**（本设计根本无凭证、无密钥、无网络请求）。
  - 写操作影响半径：仅 `localStorage['lumi-prefs']`（且默认关闭），不写磁盘、不写工作区、不上传。
- **落地规格**：`savePrefs()` / `loadPrefs()` 是唯一持久化入口；拒绝对 `persona.json` 的任何运行时写入（规约只读）。

### 4.3 C 上下文管理
- **设计决策**：本运行时没有 LLM 上下文窗口，「上下文」退化为**规约字节稳定性**问题。
  - 稳定区：`hard_rules`、`moods`、`transitions`、`lines`、`trait_bindings` —— 启动后只读，永不重写。
  - 可变区：`RuntimeState`（mood/计时/计数）只在内存尾部追加式更新，不回写规约。
  - **序列化确定性**：`persona.js` 由 `JSON.stringify(persona, null, 2)` 生成，字段名顺序由 JSON 源文件固定；sha256 绑定该字节串。
  - **重写失效预算**：改人格规约 = 一次全量重写生成物（0 token 成本，1 次文件写），`--check` 会立即判红；**失效条件先于缓存**：sha256 不一致即拒绝运行（当前为拒绝生成/校验，运行时展示 sha 供对账）。
  - **外部内容消毒**：不适用（无检索/网页/文件输入）。参考图只作为一次性设计输入，不进入运行时。
  - 若未来接 LLM：稳定前缀 = `hard_rules` + persona 摘要，可变尾部 = 最近交互事件；工具/规则表须固定序，时间戳与随机 id 一律不许进前缀。
- **落地规格**：`sync-persona.mjs` 的 `validate()` 校验字段、mood 唯一性、transfer 引用完整性、trait 值域、默认快照一致性；`--check` 比对生成物字节。

### 4.4 S 状态存储
- **设计决策**：`RuntimeState` 全在内存，跨轮次（跨刷新）**只**保留可选偏好。
  - 结构：`persona.json.state_schema` 定义 9 个字段；JSON 对象，单写者（主线程），无并发写。
  - 记忆治理：不记用户内容、不记对话历史、不做用户画像。`last_line_index` 只用于避免连续重复台词，不是记忆。
  - 外部副作用幂等：不适用（无外部副作用）。
  - 证据版本绑定：实测证据（`verify-deskpet.cjs` 13 项）只对 `persona.sha256=2fb73c36` 与当前 `index.html` 有效；任一变更须重跑验收，旧结论失效。
- **落地规格**：`S` 对象 + `savePrefs()`（默认不调用）。无 WAL/连接池需求。

### 4.5 L 生命周期钩子
- **设计决策**：拦截点在 `pre-render` / `pre-speech` / `pre-persist` 三处。
  - `canSpeak(now)` 是发言前的集中门禁：专注 / 静音 / 静默时段 / 最小间隔 / 小时上限 / 会话上限，六条全过才放行。
  - `hard_rules` 是内容边界（不伪装真人、不索取隐私、不性化、不诱导依赖），写在规约里由加载器读入，**不能由 UI 改**（滑块只暴露 4 个 trait，不暴露 hard_rules）。
  - 人在回路四档：本设计全部动作落在「自动执行」（动画/台词）；「执行前确认」用于未来接 LLM 或持久化扩展；「直接阻断」用于 `hard_rules`；「执行后告知」用于设置面板实时读数。
  - 纵深：`F` 专注模式是独立于状态机的硬开关（`emit('focus_mode_on')` 优先级 95 且 `cooldown_ms=0`），不依赖分类器判断。
- **落地规格**：`toggleFocus()` / `canSpeak()` / `syncToggles()`；`loadPrefs()` 恢复的 trait 经过 `DEFAULT_TRAITS` 白名单逐键过滤，防止 localStorage 被写入未知键。

### 4.6 V 评估接口
- **设计决策**：确定性规则为首选验证强度（阶梯第一档），不让生成方自评。
  - 独立读路径：验收脚本用 Playwright 另起浏览器上下文，读取页面 DOM 与 canvas 像素，不经过运行时内部函数。
  - 生成者与评估者分离：`verify-deskpet.cjs` 是独立文件、独立进程，只读产物；不调用运行时内部 `emit()`。
  - 工具回执 ≠ 业务事实：`canvas.toDataURL().length > 20000` 只证明有像素，故另加**头部区域近纯白像素占比 < 45%** 的语义化断言，以及人格滑块 `cap/h 1→4` 的行为反例。
  - **独立模型裁判**：关键决策内容正确性另起独立上下文子智能体评审（§独立评审节），不并入脚本。
- **落地规格**：`node verify-deskpet.cjs` 输出 13 项 PASS/FAIL + SUMMARY，exit 1 表示失败；截图 `03-runtime-screenshot.png` 作为人工复核证据。

---

## 5. 模型组合与任务分派

- **形态判定：A（单智能体 + 单模型）的退化形态 —— 单运行时 + 零模型**。
  - 显式质疑记录：① 是否因「人格拟真」需要 LLM？→ 不需要：陪伴型桌宠的价值在**克制的节奏**，不在开放域生成；LLM 会带来不可控内容、隐私半径与成本，且与 `hard_rules` 冲突。② 是否需要决策型模型做情绪分类？→ 不需要：触发条件是具名事件（`pet_or_click` / `pointer_velocity_spike` …），答案集可枚举，确定性规则即可。③ 是否上多 Agent？→ 否：无可拆子任务、无并行收益，编排决策卡第 1 步即否决。④ 若未来要「能聊天」，分档是否改变结论？→ 会变成形态 B（单循环内快速 LLM 起草 + 确定性规则过滤），但**本版明确不做**，标注为演进方向而非既成事实。

**任务-模型分派表**

| 步骤 | 档位 | 理由 | 成本/延迟预算 |
|---|---|---|---|
| 3D 渲染 / 插值 / 眨眼 | 确定性代码 | 纯几何与时间函数 | ≤16.7ms/帧，0 token |
| 情绪转移判定 | 确定性代码 | 具名事件 + 优先级表 + 冷却 | ≤1ms/次（1s tick），0 token |
| 主动搭话门控 | 确定性代码 | 六条布尔规则 | ≤1ms/次，0 token |
| 台词选择 | 确定性代码 | 本地台词库 + 语体阈值 | ≤1ms/次，0 token |
| 人格求值 | 确定性代码 | `linear` 结构化映射 | 启动一次 + 每次滑块变化，0 token |
| 设定图生成 | 图像模型（离线、一次性） | 视觉创作非运行时 | 2 张 × 5–10 credits，已实耗 |

- **token 预算按档位分配**：运行时总预算 **0 token**；评估/验证步骤同样 0 token（Playwright 本地执行）。一次性图像生成走独立计费，不占 token 预算。
- **缓存与重算账**：无 prompt 缓存；等价物是规约生成物。命中口径 = `persona.js` 与 `persona.json` sha256 一致（当前 100%，1/1）。重写触发点只有「编辑 persona.json」1 处，代价 = 0 token + 1 次文件写 + 必须重跑 `--check` 与浏览器验收（证据版本失效）。
- **级联升级条件**：不适用（无低档→高档模型）。等价升级是「确定性规则无法覆盖的输入」→ 不升级，直接忽略（calm technology：沉默是合法回应）。
- **降级链**：WebGL 不可用 → 显示明确错误层，不假装降级成 2D；persona.js 缺失 → 明确报错；localStorage 不可用 → 偏好降级为内存态并静默，主链路不受影响。
- **评估者档位与生成者档位关系**：评估者是 Node 脚本 + 独立评审子智能体，与生成者（浏览器运行时）完全分离；独立性不因「便宜」而省。

### 经济性三视角（每份设计必答）

| 视角 | 结论 | 可验证依据 |
|---|---|---|
| **成本** | 运行时 **0 token/小时**；一次性图像生成 2 张（约 10–20 credits，已实耗）。对照「每小时调一次 LLM 起草台词」方案：按 300 input + 40 output、8h/天 ≈ 2,720 token/天，本方案为 0。渲染成本是 CPU/GPU 帧时间，不是 token。 | `persona.json.boundary_not_doing` 明确「不做 LLM 对话」；代码中无任何 `fetch` / `XMLHttpRequest` / `WebSocket` |
| **缓存** | 无 prompt 前缀可缓存，但存在**字节稳定**问题：`persona.json` → `persona.js` 生成物带 sha256，`--check` 比对字节；稳定区（规则/台词/转移表）与可变区（RuntimeState）分离；重写一次只需 1 次文件写、0 重算 token；失效条件（sha 不一致）先于任何复用。未来接 LLM 时稳定前缀布局已在上文 C 层给出。 | `sync-persona.mjs --check` 实测 PASS；`validate()` 含默认快照一致性校验（改 trait 不改快照即判红） |
| **体感** | 首帧 **实测 303ms**：`frame()` 首次 `renderer.render` 后写 `window.__LUMI_FIRST_FRAME_MS = now`（rAF 时间戳相对导航起点），验收断言 `>0 && <3000`；环境 = 本机 Chrome headless / SwiftShader / 1280×860。另有「2.6s 时刻 canvas 产出 297,126 字节 PNG」证明持续渲染，但**不把测量时刻当首帧耗时**（首版文档曾如此夸大，已回修）。除首帧外，下列为**设计预算值、未逐项埋点**：脚本解析 <100ms（本地 607KB UMD）、几何构建约 300 个 Mesh <300ms、渲染 ≤16.7ms/帧、状态机 tick 1s、气泡打字 42ms/字、气泡停留 5.2s。**可中断**：F 键即时全静默；**并行上限**：单线程事件循环，无并发网络；**不索取注意力**：静默时段 23:00–07:00、最小间隔 12 分钟、每小时上限（默认 1）、每会话上限 12，被忽视时回 calm 不升级打扰。 | `verify-deskpet.cjs` 13 项实测（含首帧埋点）；`persona.json.proactivity` 具体数值 |

---

## 6. 多 Agent 编排

**不适用 + 理由**：单运行时、无可拆子任务、无并行收益，编排决策卡第 1 步即否决。唯一「独立第三方」是验收脚本与独立评审子智能体，它们属于 V 层评估，不是参与执行的子 Agent，不共享可变状态、不需要委派契约与熔断。

---

## 7. 模块 / 目录结构（代码骨架）

```
D:\Downloads\Marguerite\
├─ designs\
│  └─ lumi-deskpet-harness-design-v1.md       # 本文件（唯一权威设计文档）
└─ artifacts\deskpet-lumi\                     # 交付目录
   ├─ 01-turnaround-sheet.png                  # 四视图设定图（FRONT/3-4/SIDE/BACK）
   ├─ 02-expression-and-accessories.png       # 表情集 + 配饰/色卡拆解
   ├─ 03-runtime-screenshot.png                # 真实浏览器运行截图（验收证据）
   ├─ index.html                               # 3D 桌宠运行时（内联 CSS/JS，单页）
   ├─ persona.json                             # 人格规约（唯一事实源）
   ├─ persona.js                               # 生成物：window.LUMI_PERSONA + sha256，禁止手改
   ├─ sync-persona.mjs                         # 单一事实源守卫：生成 / --check / 结构校验
   ├─ verify-deskpet.cjs                       # 真实浏览器验收（13 项断言）
   ├─ three.min.js                             # 本地 Three.js UMD（从 island3d/ 复制）
   └─ README.md                                # 快速开始与能力边界说明
```

---

## 8. 关键接口签名

> 以下函数全部**真实存在**于 `index.html` / `sync-persona.mjs` / `verify-deskpet.cjs`，签名可直接照抄实现；Three.js API 已逐个在本机 `three.min.js` 中确认存在。

### 8.1 数据源接口
```js
// sync-persona.mjs（Node ESM）
function validate(p: PersonaSpec): void            // 不合规直接 fail() 并 process.exit(1)
function fail(msg: string): never
// 生成：node sync-persona.mjs
// 校验：node sync-persona.mjs --check  → exit 0 一致 / exit 1 漂移
```
```js
// index.html 内联脚本
function clone(o: object): object
function setPath(obj: object, path: string, value: number|string|boolean): void
function getPath(obj: object, path: string): any
function applyBindings(persona: PersonaSpec, cfg: RuntimeConfig): number   // 返回生效绑定条数（当前 8）
```

### 8.2 运行时接口
```js
function moodById(id: MoodId): Mood
function setMood(id: MoodId, now: number): void
function emit(event: TriggerId): boolean                 // 返回是否发生转移
function tickMood(now: number): void
function tickProactivity(now: number): void
function canSpeak(now: number): boolean
function pickLine(kind: LineBankId): string
function speak(kind: LineBankId, force: boolean): void
function frame(now: number): void                       // requestAnimationFrame 回调
function buildSliders(): void
function updateDiag(): void
function savePrefs(): void
function loadPrefs(): void
function toggleFocus(): void
function resetView(): void
```

### 8.3 钩子接口 / 验收接口
```js
// 发言前门禁（L 层 pre-speech hook）：canSpeak(now) 六条规则全过才放行
// 验收 CLI：node verify-deskpet.cjs → 13 项 PASS/FAIL + SUMMARY，exit 1 = 失败
```
**Three.js 实际用到的 API（均已 grep 确认）**：`WebGLRenderer({canvas,alpha,antialias,preserveDrawingBuffer})`、`setPixelRatio`、`setClearColor`、`outputEncoding=sRGBEncoding`、`toneMapping=NoToneMapping`、`Scene`、`PerspectiveCamera`、`AmbientLight`、`DirectionalLight`、`PointLight`、`Group`、`Mesh`、`SphereGeometry`、`CylinderGeometry`、`OctahedronGeometry`、`TorusGeometry`、`PlaneGeometry`、`MeshStandardMaterial`、`MeshBasicMaterial`、`CanvasTexture`、`Color`、`MathUtils.clamp`、`DoubleSide` 未用。

---

## 9. 核心数据结构

### 9.1 状态结构 `RuntimeState`（`persona.json.state_schema` 定义，代码中的 `S`）
| 字段 | 类型 | 含义 |
|---|---|---|
| `mood_id` | string | 当前情绪 id，取值于 `moods[].id` |
| `mood_since_ms` | number | 进入当前 mood 的 epoch ms，用于 decay |
| `last_interaction_ms` | number | 最近一次用户交互，用于 idle 判定 |
| `last_speech_ms` | number | 最近一次发言，用于 min_gap |
| `speech_count_this_hour` | number | 小时配额计数，`hour_mark` 每小时清零 |
| `hour_mark` | number | 计数窗口起点 epoch ms |
| `speech_count_session` | number | 会话总发言数，上限 12 |
| `last_line_index` | number | 上次台词下标，仅用于避免连续重复 |
| `focus_mode` | boolean | 专注模式硬开关 |
| `persist_preferences` | boolean | 是否允许写 localStorage，默认 false |
| `cooldowns` | object | `{ [moodId]: epochMs }`，转移冷却表（代码扩展字段） |
| `yawTarget/pitchTarget/offsetX/offsetY/zoom/gazeX/gazeY` | number | 视图与视线插值目标（代码扩展字段） |

### 9.2 消息/任务结构
| 结构 | 字段 | 说明 |
|---|---|---|
| `Mood` | `id, label_zh, expression_id, is_default, animation{eye_open,blink_interval_ms[2],head_tilt,bounce,gaze}, decay{to,after_ms}` | 6 态：calm / curious / delighted / sulky / sleepy / startled |
| `Transition` | `from, to, when, priority, cooldown_ms` | 6 条；`from='*'` 表示任意态；有效分 = `priority × mood_weight[to]` |
| `TraitBinding` | `target, mode, min, max, round?` | `mode` 当前仅 `linear`：`v = min + t*(max-min)`；运行时通用求值，禁止 eval |
| `LineBank` | `{ formal: string[], casual: string[] }` | 每个 mood 一个库，另加 `greeting`；由 `speech.register >= 0.5` 选语体 |

### 9.3 配置结构 `PersonaSpec`（`persona.json` 顶层）
`schema_version, id, name{zh,en,display}, archetype, one_line, source_reference, hard_rules[], visual_tokens{proportions,palette,signature_items}, traits{8 个 [0,1] 数值}, trait_bindings{6 组共 8 条}, speech{...}, moods[6], transitions[6], proactivity{...}, lines{7 库}, state_schema, boundary_not_doing[]`

### 9.4 `RuntimeConfig`（`CFG`）
由 `P.proactivity` / `animation` / `speech` / `mood_weight` 克隆后再由 `applyBindings()` 覆盖；滑块改动立即重算。**规约里的静态数值是「默认 trait 快照」**，由 `sync-persona.mjs --check` 校验与默认 trait 计算值一致，防止两份真相。

---

## 10. 配置文件格式（声明式流程 schema）

权威文件：`artifacts/deskpet-lumi/persona.json`（完整可读）。以下为关键节选，逐字段注释：

```jsonc
{
  "schema_version": "1.0.0",                       // 规约版本，变更须重跑验收
  "hard_rules": ["不得伪装成真人", "不得读取剪贴板…"], // 内容边界，UI 不可改
  "visual_tokens": {
    "palette": { "hair": "#D9B382", "dress": "#16171F", "eye_iris": "#7C9A86", /* …12 色 */ }
    // 设定图与 3D 实现共用同一色板，避免视觉漂移
  },
  "traits": { "extraversion": 0.28, "openness": 0.72, /* …8 项，值域 [0,1] */ },
  "trait_bindings": {
    "extraversion": [
      { "target": "proactivity.per_hour_cap", "mode": "linear", "min": 0, "max": 4, "round": true },
      { "target": "proactivity.speak_probability", "mode": "linear", "min": 0.05, "max": 0.85 }
    ]
    // 通用求值器 applyBindings() 解释；新增 trait 只加数据，不改代码
  },
  "moods": [
    { "id": "calm", "is_default": true,
      "animation": { "eye_open": 1.0, "blink_interval_ms": [3200, 6200], "head_tilt": 0, "bounce": 0.25, "gaze": 0.35 },
      "decay": { "to": "calm", "after_ms": 999999999 } }
    /* …共 6 态 */
  ],
  "transitions": [
    { "from": "*", "to": "startled", "when": "pointer_velocity_spike", "priority": 90, "cooldown_ms": 30000 }
    /* …共 6 条 */
  ],
  "proactivity": {
    "idle_threshold_ms": 174800,   // 默认快照 = 200000 - 0.18*140000
    "per_hour_cap": 1,             // 默认快照 = round(0.28*4) = 1
    "speak_probability": 0.274,    // 默认快照 = 0.05 + 0.28*0.8
    "min_gap_ms": 720000,
    "quiet_hours": { "start": 23, "end": 7 },
    "max_bubbles_per_session": 12
  }
}
```

**编辑流程（唯一合法路径）**：改 `persona.json` → `node sync-persona.mjs` → `node sync-persona.mjs --check` → `node verify-deskpet.cjs` → 人工看 `03-runtime-screenshot.png`。直接改 `persona.js` 会被 `--check` 判红。

---

## 11. 层间交叉检查

| 关系 | 说明 |
|---|---|
| C ↔ S | 规约字节稳定（C）是状态可复现（S）的前提；sha256 把两者绑在一起，证据版本失效条件明确 |
| E ↔ V | 动画环与状态机环都不自我判定成功；V 用独立浏览器上下文读像素与 DOM |
| L ↔ E | 专注模式是独立于情绪分类器的硬开关，避免「分类器误判→仍打扰」 |
| T ↔ L | 唯一写操作 `localStorage` 受 `persist_preferences` 默认 false 与 `loadPrefs()` 白名单双重收口 |
| P ↔ C | 声明式配置（`persona.json`）与生成物（`persona.js`）构成单一事实源，配置方式的决策直接决定 C 层的稳定性设计 |
| 视觉 ↔ 人格 | `visual_tokens.palette` 与 `moods[].expression_id` 分别驱动 3D 材质与表情动画；表情图里 5 个表情 ↔ 6 个 mood 的映射存在 1 个未覆盖（见 U5） |

---

## 12. 六层决策表

| 层 | 决策 | 依据 | 状态 |
|---|---|---|---|
| E | 双环（rAF + 1s tick），零 LLM 推理循环 | 陪伴型常驻宿主；知识库「单智能体优先」 | 默认假设 |
| T | 不暴露工具；唯一写操作 localStorage 且默认关闭 | production-checklist「固定管线不配注册表」「凭证不进执行环境」 | 默认假设 |
| C | 规约稳定区/可变区分离 + sha256 生成物 + 快照一致性守卫 | production-checklist C 层「前缀稳定 ≠ 不更新」「重写记账」 | 默认假设 |
| S | 内存态为主、偏好可选持久化、无并发写 | 无外部副作用，幂等不适用 | 默认假设 |
| L | `canSpeak` 六条集中门禁 + 专注模式硬开关 + hard_rules 不可由 UI 改 | 人在回路四档 / 纵深防御 | 默认假设 |
| V | 确定性规则优先 + 独立浏览器读路径 + 独立评审子智能体 | E 层验证强度阶梯，禁止模型自评 | 默认假设 |
| P | 依赖注入 + 声明式 JSON + 单页离线 | 铁律 3、本机无外网实测 | 默认假设 |

---

## 13. 生产级必答项

| # | 必答项 | 结论 |
|---|---|---|
| 1 | 执行环境：工具在哪跑、凭证是否进执行环境 | 全部在浏览器页内；**无凭证、无密钥、无网络请求**；写操作半径仅可选 localStorage |
| 2 | 错误回喂：失败如何作为观察回到上下文、如何分类恢复 | 无 LLM 上下文可回喂。等效处理：WebGL/依赖缺失 → `#fatal` 显式报错不静默降级；localStorage 失败 → 降级为内存态且不影响主链路；已在代码注释标明分类 |
| 3 | 打转检测与熔断 | 无工具调用循环，故无打转。等价保护：`pointer.region` 9s 冷却、`cooldown_ms`、`decay.after_ms`、`per_hour_cap`、`max_bubbles_per_session` 五重上限 |
| 4 | 记忆治理：可信度、归属、失效条件 | 不存用户内容与对话历史；`last_line_index` 非记忆；偏好归属本机浏览器、无可信度问题；证据绑定 sha256，规约一改旧证据失效 |
| 5 | 外部副作用幂等 | N/A —— 无网络、无外部写、无支付/下单类副作用；唯一本地写是幂等覆盖整个偏好对象 |
| 6 | 证据版本绑定 | `persona.js` 带 sha256（`2fb73c36…`）；13 项浏览器验收结论只对该版本与当前 `index.html` 有效；任一改动须重跑，旧结论失效 |
| 7 | 生成者与评估者分离 | `verify-deskpet.cjs` 独立进程 + 独立浏览器上下文，只读 DOM/canvas；另起独立上下文子智能体做关键决策内容评审；两者都不看生成过程推理 |
| 8 | 前缀稳定与缓存命中 | 无 prompt 前缀。等价物：规约生成物字节稳定，命中率口径 = `--check` 一致（当前 1/1）；重写触发点 1 处、代价 0 token + 1 次文件写 + 必须重跑验收；未来接 LLM 的稳定前缀布局见 §4.3 |

**可编码三门槛自查**：① 类型完整 —— §9 给出全部结构字段与类型，§8 全部接口签名；② API 真实 —— §8.3 列出本机 `three.min.js` 已逐个 grep 确认的 API，本仓函数均真实存在；③ 标准可达 —— §5 体感栏给出硬件规格（Chrome/SwiftShader/1280×860）与逐环节预算，且 13 项断言已实测，不是口号。

---

## 14. 参考架构图

```mermaid
flowchart LR
    subgraph 一次性设计输入
      A[用户截图 ×2] --> B[图像生成]
      B --> C[01 四视图设定图<br/>02 表情/配饰设定图]
      C --> D[visual_tokens 色板与识别特征]
    end
    subgraph 单一事实源
      E[persona.json<br/>人格/情绪/台词/边界] -->|sync-persona.mjs| F[persona.js + sha256]
      E -->|validate + --check| G[快照一致性守卫]
    end
    D --> H[index.html 3D 运行时]
    F --> H
    subgraph 运行时宿主 H=(E,T,C,S,L,V)
      H --> I[E: rAF 动画环 + 1s 状态机环]
      I --> J[L: canSpeak 六条门禁 / 专注硬开关]
      J --> K[S: RuntimeState 内存态]
      K --> L[V: 台词气泡 + 实时遥测]
    end
    subgraph 独立评估
      M[verify-deskpet.cjs<br/>Playwright + Chrome] -.只读像素/DOM.-> H
      N[独立评审子智能体] -.只读产物.-> O[本设计文档]
    end
```

---

## 15. 遗留问题与未知区（诚实标注）

| id | 未知区 / 残余 | 影响 | 占位方案 |
|---|---|---|---|
| U1 | **未做「多视图 → glTF/OBJ 网格重建」**：本会话可用工具无 text-to-3D/image-to-3D 能力（ToolSearch 已核实）；3D 桌宠是**程序化基础几何体拼装** | 与设定图的精细度有明显风格差距；不是「按图建模」 | 用 `visual_tokens.palette` + `signature_items` 共享识别特征；若要真网格，需外部 3D 重建工具或人工建模后导出 glTF 替换渲染层 |
| U2 | **不是真正的桌面置顶宠物**：当前是浏览器页，无透明置顶窗口、无系统托盘、无开机自启、无法叠在其他应用之上 | 「桌宠」的产品形态未闭环 | 需 Tauri/Electron 宿主封装（透明无边框窗口 + always-on-top + 单实例）；本设计已把运行时做成零依赖单页，可直接嵌入 WebView |
| U3 | 人格质量是主观量，无 ground truth；未做用户体感评测 | 「安静、有主见」是否讨喜无法自动判定 | 生产级清单「主观类任务」按未知区处理，不假装能自动评分；建议后续做 5–10 人小样本体感回访 |
| U4 | 未做 >1h 长时间运行的内存/帧率衰减测量；除首帧外的延迟分项（脚本解析/几何构建/单帧渲染）为设计预算值，**未逐项埋点** | 常驻场景泄漏风险未排除；§5 逐环节预算里的非首帧数字不能当实测引用 | 当前约 300 个 Mesh、无逐帧对象分配；建议后续加 8h soak + FPS/heap 采样 + 分项埋点 |
| U5 | 表情设定图实际生成 **5 个表情 + 5 色卡**（prompt 要 6+6），且无独立面料 swatch；运行时有 6 个 mood | `startled` 等 mood 无一一对应的表情参考图 | mood 由 3D 参数（eye_open / tilt / bounce）驱动，不依赖表情图；表情图作风格参考 |
| U6 | 两张设定图带工具水印「AI生成 WORKBUDDY」 | 不能直接当无水印商用素材 | 需后处理或换生成渠道；如实标注，不隐瞒 |
| U7 | 验收仅 Chrome（headless SwiftShader），未测 Firefox/Safari/移动端真机 | 跨浏览器兼容性未知 | 依赖均为 Three.js 基础 API + ES5 语法，风险较低但**未验证** |
| U8 | 未在真实桌面（置顶窗口叠加其他应用）验证遮挡与 GPU 占用 | 与 U2 同源 | 宿主封装后补测 |

### 禁止宣称线
- **不得**声称「已从图片重建 3D 模型 / 产出 glTF」——见 U1。
- **不得**声称「已完成桌面桌宠产品」——见 U2，当前是可运行的浏览器原型。
- **不得**声称「人格经过评测/质量达标」——见 U3，只有 13 项客观行为断言与四轮人工视觉复核。
- **不得**把「测量时刻已有像素」说成「首帧耗时上界」——见 §5 体感栏，首帧已单独埋点实测。
- **不得**声称「跨浏览器兼容」——见 U7。
- 设定图水印、表情数量缺口（U5/U6）必须随图一并说明。

### 实机回修记录（三轮，非纸面推演）
1. 首轮渲染：Ambient 0.84 + Key 1.15 且无色彩管理 → 金发/脸冲成纯白、五官丢失；刘海被头发壳吞掉只剩「小揪揪」。
2. 第二轮：加 `sRGBEncoding` + ACES + 降光 → 过曝消失（近纯白占比 0.000），但黑裙被抬成灰紫、金发压成米白；同时发现高 `metalness` 无 envMap 使银饰发黑、瞳孔被高光吃掉、珍珠项链落在头球内部被完全遮住。
3. 第三轮：改 `NoToneMapping` + 低强度灯光、银饰降 metalness 加自发光、瞳孔放大前推、项链下移并前推 0.20、刘海推出头发壳外、钉珠密度 96→200 → 近纯白占比 0.166（白皙肤色，非过曝块）。
4. 第四轮：补首帧埋点，把「2.6s 时已有像素」这一测量时刻从「首帧耗时上界」的夸大表述里纠正回来 → 首帧实测 303ms，13/13 断言通过。

> 上述反例均由 `ViewImage` 人工视觉复核 + 像素级断言共同确认，不是「跑通就算好」。

---

## 独立评审

> 本轮收尾前由独立上下文子智能体按 production-checklist「独立评审」四要素执行，评审范围 = §2 范式 P、§5 模型组合与分派表、§12 六层决策表；结果落点 = 设计台账行。存疑项最多回修 1 轮，仍存疑则写入 §15 并标注「独立评审未通过」。
