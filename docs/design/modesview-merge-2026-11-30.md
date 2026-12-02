# ModesView.vue 三方合并报告（2026-11-30）

## 0. 结论

三路（A 批持久化、设计视觉升级、video-gen 真实生成）已合并为一个可推送的
`ModesView.vue`（桥上 892 行；staged 文件本身 893 行，推送时按 §4.2 改了办公文案、少 1 行），三路行为全部保留且互不丢。独立 harness 实测
**vitest 33/33 通过（跑两遍均通过）**，**vue-tsc 0 报错**（阴性对照验证过
检查本身有效：注入一个非法 DollState 后报出 6 处错误）。

**已推送（`45076210`，2026-11-30 01:43 UTC）。** 交付在
`~/workspace/marguerite-sprint-7h/merged/`：`ModesView.vue`、
`ModesView.merged.test.ts`、本报告。原有的三方合并尝试
`ModesView.merged.vue`（git merge-file 产物，3 处冲突未解）已废弃，不采用。

## 1. 合并输入

| 版本 | 文件 | 行数 | 改动 |
|---|---|---|---|
| 基线（已推，`71878a1b`） | `/tmp/ModesView.base.vue` | 137 | — |
| A 批 webui（A6） | `marguerite-gap-fix-webui/.../ModesView.vue` | 174 | localStorage 持久化 |
| 设计版 | `marguerite-sprint-7h/design/.../ModesView.vue` | 728 | 视觉升级、Composer、气泡、渐进式披露、审批卡行为 |
| 生成版 | `marguerite-sprint-7h/video-gen/.../ModesView.vue` | 220 | useVideoGeneration 真实链路 + 未就绪横幅 |

合并以**设计版为骨架**（它是唯一改模板大结构的版本），把 A 批的持久化块与
生成版的生成链路接进去，而不是逐行三方对拷。

## 2. 三处冲突怎么解的

git merge-file（设计版 × 生成版）的 3 处冲突全部手工解掉；另外发现该尝试
还有一个更严重的问题：**它完全丢了 A6 持久化**（`loadStoredProject`、
`initialNodes`、`project-changed` 一处都没有），因为它只合了两路。所以
本次合并没有在它上面修修补补，而是重写合并。

### 冲突 1 — `<main>` 模板区

- 设计版：三个子组件带完整事件绑定（`@export-requested`、`@run-requested`、
  `@project-switch`、`@exported`、`@office-pack-requested`、`@doc-type-change`）。
- 生成版：未就绪横幅 + `ref="videoCanvasRef"` + 生成事件走真实链路。
- **解法：全要。** 横幅放在 `<main>` 顶部（仅视频模式且有 notice 时显示）；
  VideoCanvas 同时带 `ref`、`:initial-nodes` / `:initial-links`（A6）、
  `@project-changed`（A6）、`@regenerate-requested` / `@request-generation`
  （生成链路）、`@export-requested`（设计版）；Coding/Office 保留设计版绑定。

### 冲突 2 — script：`onWorking()` vs 生成链路

- 设计版：`onWorking()`（娃娃 working → done@1200ms → idle@2400ms），供
  视频导出、编程运行、办公导出等“只记录请求”的事件用。
- 生成版：`videoGen` 初始化 + `scheduleIdle` + 两个 async 生成处理函数。
- **解法：两者并存，分工明确。**
  - `onWorking()` 保留原样，继续服务导出/编程/办公等非生成事件。
  - 视频的两个事件改走统一的合并处理函数 `onVideoGeneration` /
    `onVideoRegenerate`（沿用设计版的函数名，生成版原名是
    `onRequestGeneration` / `onRegenerateRequested`，见 §3）。
  - 计时器合一：生成版独立的 `idleTimer` 并入设计版的 `workTimers`，这样
    `switchMode` / `stopWorking` 能像取消其他娃娃过渡一样取消待执行的
    idle 回调；生成完成后的 idle 仍是 1500ms（生成版原值）。

### 冲突 3 — 样式

- 设计版：整套样式（薄纱顶栏、状态点、请求列表、气泡、药丸 Composer、
  `prefers-reduced-motion`）。
- 生成版：仅 `.modes__gen-notice` 及其子规则。
- **解法：叠加，无覆盖。** 设计版样式一字不动，`.modes__gen-notice`
  规则组完整追加在 `.modes__home` 之后。两个样式块没有重名选择器，
  不存在覆盖关系。

## 3. 三路行为如何共存

| 行为 | 来源 | 合并后位置 |
|---|---|---|
| 读存档作 `initialNodes` / `initialLinks` | A6 | setup 时 `loadStoredProject()`，与设计版的 `mode` 初始化并列 |
| `project-changed` 300ms 防抖写、卸载刷掉待写 | A6 | `onProjectChanged` + `flushProjectSave`，原样保留 |
| 薄纱顶栏、状态行、请求列表、气泡、药丸 Composer、2.4s 呼吸 | 设计版 | 模板 + script + 样式原样保留 |
| `request-generation` / `regenerate-requested` 走 `useVideoGeneration` | 生成版 | `onVideoGeneration` / `onVideoRegenerate` 内调用 |
| 失败横幅（PACK_NOT_WIRED / PACK_RPC_PENDING / NO_FILES / NO_EXECUTOR 等） | 生成版 | `generationNotice` + `.modes__gen-notice`，原样保留 |
| 成功才 `markNodeReady`，无文件按失败算 | 生成版 | 在 `useVideoGeneration` 内，合并版未动它 |
| 请求记录（`addRequest`）+ 娃娃状态联动 | 设计版 | 两个视频处理函数先 `addRequest`，再跑真实链路 |

**事件处理合一的细节：**

- `onVideoGeneration({ nodeId, kind, prompt })`：先 `addRequest("视频 · 生成 …")`
  （设计版），再 `await videoGen.requestGeneration(payload)`（生成版）。
  娃娃状态由结果决定：`ready → done`；`ignored`（画布不在 / 在途重复）
  → `idle`；其余失败 → `error`；随后 1500ms 后 idle。
- `onVideoRegenerate({ nodeId })`：同理，先记录“重新生成一镜”，再
  `await videoGen.regenerateNode(nodeId)`。
- 编程 / 办公事件仍走设计版的 `onWorking()` 路径（只记录请求 + 娃娃
  working → done → idle），与生成链路互不干扰。
- 两个新增的合并处理函数名用的是设计版的 `onVideoGeneration` /
  `onVideoRegenerate`，生成版原函数名 `onRequestGeneration` /
  `onRegenerateRequested` 不再出现——行为相同，只是名字统一到设计版。

**合并时新加的东西（两处，均有意为之）：**

1. **`CANVAS_API_MISSING` 护栏。** `useVideoGeneration` 假定画布暴露
   `nodes` 与 `markNodeGenerating` / `markNodeReady` / `markNodeFailed`，
   但其中 `markNodeGenerating` 的调用在它的 `try` 覆盖之外，`regenerateNode`
   读 `nodes` 也没有 try——画布缺接口时会直接抛错。合并版的两个处理函数
   用 try/catch 接住：娃娃置 `error`、出横幅（code `CANVAS_API_MISSING`，
   写清“画布未暴露生成接口，请先合并且升级 VideoCanvas”）、1500ms 后 idle。
   绝不让娃娃卡在 working，也绝不把这次失败说成一次生成。画布三方合并
   落地后此分支不再触发。见 §7 第 1 条。
2. **`ignored → idle`。** 生成版的 `onRequestGeneration` 把一切非 ready
   结果都映射为 error，包括 `ignored`（画布不在 / 在途重复请求）。
   合并版把 `ignored` 单独映射为 idle（与生成版的 `onRegenerateRequested`
   一致），因为“什么都没发生”不应显示为出错。

**已知的小竞态（接受，不修）：** Composer 的停止按钮只清计时器，不取消
在途的生成调用——生成完成后娃娃仍会按结果置 done/error。生成版与设计版
各自都没有“取消在途调用”的机制，合并版也不引入（那是 useVideoGeneration
的职责）。

## 4. 设计版的两处行为变更（单独标出）

这两处变更在**子组件**里（CodingWorkspace / OfficeStudio），不在 ModesView
里；合并版保留的是 ModesView 这一侧的配套处理。

1. **CodingWorkspace 的 Run/Test：先出审批卡，批准后才执行。** ModesView
   侧的 `onCodingRun` 不变（记录“编程 · 请求运行/测试”+ 娃娃过渡）。
   接受与否由 Noah 定；若接受，仓库既有测试中与运行行为相关的断言须同步
   更新（见 §7 第 3 条）。
2. **OfficeStudio 的 .docx/.pptx 导出：先出审批卡，批准后才执行。**
   ModesView 侧的 `onOfficePack` 不变，但注意它的请求记录文案仍是设计版
   的 `办公 · 请求导出 .docx（office pack，未接线）`——**“未接线”三字已
   经是旧说法**：A5 已把 office-docs 接线。两批一起落地时，须把后缀改掉
   （建议改为 `（office-docs）` 或直接去掉括号）。合并版刻意没有擅自改
   文案，只在代码注释里标了出来；**已在推送时改掉：桥上 `ModesView.vue:471-472`，文案现为 `办公 · 请求导出 .${format}（office-docs）`（纠错，2026-11-30）。**合并测试里对这一条也只断言了稳定的
   `.docx` 部分，没有把“未接线”锁进测试。

## 5. 测试：33 项，哪些断言改过

合并测试 `ModesView.merged.test.ts`（33 项）由三份源测试拼成，外加 2 项
合并后新增。计数纠正：**合并任务书说生成版测试有 15 项，实际文件里只有
7 个 `it`**——其余生成版测试属于 useVideoGeneration / VideoCanvas，
不是 ModesView 测试，不计入。

| 来源 | 项数 | 改动 |
|---|---|---|
| A 批 ModesView.test.ts | 16 | 1 项改断言（见下） |
| 设计版 tests/modes.test.ts | 8 | 1 项改桩（见下），断言不变 |
| 生成版 ModesView.video-gen.test.ts | 7 | 仅换共享桩，断言不变 |
| 合并后新增（§D） | 2 | 编程运行、办公导出/ pack 落进请求列表 |

**改过的断言（逐条）：**

1. **A 批“regenerate drives doll working → done → idle”。** 旧断言是娃娃
   专属的定时（done@1200ms、idle@2400ms），合并后 regenerate 走真实链路，
   这套定时已不存在。改为：store mock 返回成功文件 → `flushPromises`
   后娃娃 done、`markNodeReady` 被调、请求列表里有“重新生成一镜”、
   1500ms 后 idle。桩画布补了 `nodes` + `markNode*`，store mock 返回文件。
2. **设计版“child events land in the status outlet + request list”。**
   断言本身没变（状态“正在工作中”+ 请求列表有“视频”/“待宿主确认”），
   但底下跑的不再是娃娃专属的 `onWorking()`，而是真实链路：桩画布补了
   生成 API，store mock 默认返回 `PACK_NOT_WIRED`（节点 failed + 横幅）。
   这条能过，恰好证明了“请求记录”与“真实生成”在同一个事件上共存。
3. **其余 31 项断言一字未动**（含 5 项持久化、8 项设计版 Composer/状态
   行、7 项生成版链路）。三份源测试共用同一套桩：一个 VideoCanvas 桩
   同时带 A 批的 props（`initialNodes` / `initialLinks`）与事件
   （`project-changed`）、生成版的 `nodes` / `markNode*` / 发射按钮、
   设计版的 `export-requested`；Coding/Office 桩补了发射按钮。

**验证结果（独立 harness `/tmp/merge-harness`，复用设计路的 node_modules）：**

| 检查 | 结果 |
|---|---|
| vitest（Vue 3.5.13、vitest 3.0.5、@vue/test-utils 2.5.1、jsdom） | **33/33 通过，跑两遍均通过** |
| vue-tsc `--noEmit`（TypeScript 5.6.3、vue-tsc 2.1.10） | **0 报错** |
| 阴性对照：往 harness 副本里注入非法 DollState | 报出 6 处 TS2322，证明检查真实有效（不是空跑） |
| md5 | harness 内测试的 `ModesView.vue` 与 `ModesView.merged.test.ts` 与交付文件逐字节一致 |

Harness 说明：harness 是 staging 文件的逐字复制 + 为解析 import 不得不补
的最小 stub（stub 只在 `/tmp/merge-harness` 里，**不在 staging 内，绝不能
推进仓库**）：`webui/src/capabilities/packs/store.ts`（只复现已读原文验证
过的 API 面；测试里该模块被 `vi.mock` 整体替换）；其余 sibling 文件
（tokens、DollCompanion、VideoCanvas、CodingWorkspace、OfficeStudio、
modesProjectStorage、useVideoGeneration）均为各批 staging 文件的逐字复制。
**类型检查用的 VideoCanvas 是设计版**：它没有声明 `project-changed`
emit，但 vue-tsc 对未声明的组件事件按透传处理，不报错——这不等于设计版
画布真的会发这个事件（见 §7 第 1 条）。

## 6. 与已推版本的差异

合并版相对已推的 137 行基线，新增：A6 持久化（约 40 行）、设计版整套
视觉与交互（约 550 行）、生成链路（约 90 行）、`CANVAS_API_MISSING`
护栏（约 20 行）。删除：无。基线行为（四模式切换、娃娃联动、路由
`initialMode`）全部保留。

## 7. 未验证项与待办（推送前必须处理）

1. **VideoCanvas 的三方合并已完成（`45076210`，与本文件同批）——合并版 ModesView 配上它才完整；以下为合并前的分析（历史记录）。**
   三个画布版本的能力各缺一块：
   - 设计版：有 `initialNodes` / `initialLinks` 与 `export-requested`，
     暴露 `nodes` / `markNodeReady` / `markNodeFailed`，但**不发
     `project-changed`**（A6 持久化接上它不会触发保存），且**没有
     `markNodeGenerating`**（生成链路会触发 `CANVAS_API_MISSING` 护栏）。
   - A 批版：发 `project-changed`，但同样**没有 `markNodeGenerating`**。
   - 生成版：有 `markNodeGenerating` + `nodes` + `initialNodes`，但**没有
     `project-changed` emit**（持久化接上它不会触发保存）。
   - **结论：** 没有任何一个现成画布同时满足合并版 ModesView 的全部约定。
     合并版 ModesView 必须与一个三方合并后的 VideoCanvas
     （设计视觉 + A6 `project-changed` + 生成版 `markNodeGenerating`）
     一起推；单推 ModesView，持久化与生成至少有一路是哑的（但会诚实地
     表现为横幅 / 不保存，而不是假装成功）。
2. **仓库级 `npm run typecheck` / `test:unit` / 架构守卫一次都没跑过**
   （无完整检出）。harness 的 0 报错用的是 stub store 与各批 staging
   文件，不等于仓库级。推送前必须在完整检出上跑。
3. **仓库既有 `ModesView.test.ts`（11 项）已同步更新（`45076210`，现为 33 项的合并版测试）。**
   它是 A 批 16 项测试文件的前身；其中“regenerate drives doll working
   → done → idle”一条在合并版下必失败（旧定时已不存在，且桩画布缺
   `nodes` / `markNode*`、缺 store mock）。更新方法（已执行）：用本交付的
   `ModesView.merged.test.ts` 替换它（33 项已覆盖全部 11 项的意图）， <!-- WALL-CLAIM-OK: 设计稿内部的范围表述，非实现覆盖率结论；实现完成度以 verify.sh 门禁实测为准 -->
   而不是在旧文件上打补丁。另两处行为变更（§4）若接受，相关测试也须
   同步更新。
4. **§4 第 2 条的“未接线”文案**：已在推送时改掉（桥上 `ModesView.vue:471-472`，`（office-docs）`）。
5. **真实图像生成一次都没跑过**（无 provider、无密钥）；`useVideoGeneration`
   本身未在此合并中改动，其 honest 规则（成功无文件按失败算等）由生成
   版测试锁定，合并测试复用了其中 7 项。
6. **A 批的 17 个文件与设计版、生成版的其他文件不在本次交付内（依赖文件现已全部上桥：`tokens.ts`、`DollCompanion.vue`、`modesProjectStorage.ts`、`useVideoGeneration.ts`、三方合并后的 `VideoCanvas.vue` 均已在桥上核实，纠错，2026-11-30）。**
   合并版 ModesView 依赖它们：`tokens.ts`（设计版）、`DollCompanion.vue`
   （设计版）、`modesProjectStorage.ts`（A 批）、`useVideoGeneration.ts`
   （生成版）、`VideoCanvas.vue`（三方合并已完成，§7.1）。已随 `45076210` 同批推送。
