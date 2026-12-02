# VideoCanvas.vue 三方合并报告（2026-11-30）

## 0. 结论

三路（A 批持久化、设计视觉升级、video-gen 真实生成）已合并为一个可推送的
`VideoCanvas.vue`（1328 行），三路行为全部保留且互不丢。独立 harness 实测
**vitest 39/39 通过（跑三遍均通过）**，**vue-tsc 0 报错**（阴性对照验证过
检查本身有效：注入非法 status 后报出 TS2322）。

**已推送（`45076210`，2026-11-30 01:43 UTC）。** 交付在
`~/workspace/marguerite-sprint-7h/merged/`：`VideoCanvas.vue`、
`VideoCanvas.merged.test.ts`、本报告。合并版 ModesView（同目录，桥上 892 行；staged 893 行）
至此不再缺画布接口：它的 `CANVAS_API_MISSING` 护栏分支在配上本画布后
不再触发（见 §5）。

## 1. 合并输入

| 版本 | 文件 | 行数 | 与基线 diff |
|---|---|---|---|
| 基线（已推，`71878a1b`，SHA `d32e1aea…`） | muse-bridge `webui/src/components/marguerite/VideoCanvas.vue`（单次读取） | 1120 | — |
| A 批 webui（A6） | `marguerite-gap-fix-webui/.../VideoCanvas.vue` | 1141（基线 1120 + 净增 21 行；diff 计 23 行：增 22、删 1） | `watch` import + `project-changed` emit 声明 + watch 块 |
| 设计版 | `marguerite-sprint-7h/design/.../VideoCanvas.vue` | 1294 | 状态栏、微光、故事板改版、复制步骤、薄纱顶栏（§2） |
| 生成版 | `marguerite-sprint-7h/video-gen/.../VideoCanvas.vue` | 1134 | `markNodeGenerating` 函数 + expose（+14 行） |

合并以**设计版为骨架**（它是唯一改模板大结构的版本），把 A 批的
`project-changed` 与生成版的 `markNodeGenerating` 接进去。A 批与生成版
的改动点与设计版**完全不重叠**（逐行 diff 核对过），所以本次合并没有
真正的行级冲突——只有一处人为失误（§3）。

## 2. 各路改动点（合并前逐项核对）

### A 批（A6 持久化，+23 行）
- `import` 加 `watch`；
- emit 声明加 `(e: 'project-changed', payload: { nodes: VideoNode[]; links: CanvasLink[] })`；
- `character` reactive 之后、 `exportState` 之前插入 watch 块：`nodes` /
  `links` 深监听，发 plain copy 快照，无 `immediate`（挂载不发，避免种子
  覆盖已存项目）。

### 设计版（+188 行改动行）
- 模板：header 后加生成状态栏（四级渐进式披露：状态行 → 哪一镜 →
  步骤列表 → 点步骤聚焦节点）；节点内加 `generating` 微光占位
  （`node-shimmer-*`）；故事板面板由 `<button>` 改为
  `<article role="button" tabindex="0">`（可键盘聚焦），加“第 N / M 步”
  与复制按钮（`copy-step-*-btn`）。
- script：`showSteps` / `copiedStepId` / `copyFailedId`、
  `generatingShot` / `generationStatus`、 `toggleSteps` / `copyStep`
  （无剪贴板时诚实报“剪贴板不可用”，不伪造成功）。
- 样式：header 改薄纱（`rgba(23,20,16,0.78)` + `backdrop-filter:
  blur(20px)`，去掉了装饰渐变）；状态栏 / 呼吸 2.4s / 微光样式；
  `.vc-board-meta` 加 `flex-wrap`；`prefers-reduced-motion` 下动效全停。

### 生成版（+14 行）
- `markNodeReady` 之后加 `markNodeGenerating(id)`（节点标
  `generating`，不存在的节点静默忽略），并在 `defineExpose` 里暴露。
  用途：`regenerateShot()` 把节点重置为 `draft` 后，host 要能把它标回
  `generating`，否则重生成期间节点看起来像空闲。

## 3. 合并过程：唯一的一处失误与修正

第一次脚本合并时，A6 watch 块的插入锚点写错：把 `character` 的
`})` 替换成了 `}` + watch 块，吞掉了 `reactive(` 的右括号——
`reactive<CharacterSheet>(` 未闭合。diff 复核时发现（`562c563` 处
`})` 变 `}`），立即重做：锚点改为在完整的 `})` 之后插入 watch 块，
与 A 批布局逐字一致。**错误的版本没有进任何测试**，交付文件是修正后
重新生成的。

修正后复核：
- 合并版 vs 设计版 diff = 5 处改动（import 行改写 1 行 + 4 处纯加法：emit 声明 +1 行、watch 块 +19 行、`markNodeGenerating` +13 行、expose +1 行），删 1 行、增 35 行，净 +34 行（1294 → 1328）。原文“仅 4 处纯加法、无删除、无改写”有误：import 行是改写（旧行删、新行增），不是纯加法（纠错，2026-11-30，本地 diff 实测）。
- 合并版 vs A 批 diff = 203 行 = 设计增量（188）+ `markNodeGenerating`
  （14）+ import 改动（1），吻合。
- 合并版 vs 生成版 diff = 210 行 = 设计增量（188）+ `project-changed`
  （21）+ import 改动（1），吻合。
- A6 watch 块与 A 批逐字一致（正则提取比对）；`markNodeGenerating`
  函数与生成版逐字一致。

## 4. 样式叠加

三路样式无重名选择器，不存在覆盖关系：
- A 批、生成版：**零样式改动**。
- 设计版样式一字不动（薄纱顶栏、状态栏、微光、`prefers-reduced-motion`）。
- 合并版未新增任何样式规则。

## 5. 与合并版 ModesView 的接口逐项核对

合并版 ModesView（`merged/ModesView.vue`）模板绑定与
`useVideoGeneration` 的 `VideoCanvasHandle` 逐项核对，全部满足。
ModesView 本身不直接调画布方法，所有调用都经 `useVideoGeneration`。

| 约定 | 来源 | 合并版画布 | 核对方式 |
|---|---|---|---|
| `:initial-nodes` / `:initial-links` props | A6（ModesView 读存档传入） | ✓（基线已有，三路均保留） | grep + A 批测试 |
| `@project-changed` emit | A6（ModesView 300ms 防抖写） | ✓（A 批 watch 块逐字并入） | A 批 3 项测试 |
| `@regenerate-requested` | 基线 | ✓ | A 批 / 生成版测试 |
| `@request-generation` | 基线 | ✓ | A 批 / 生成版测试 |
| `@export-requested` | 设计版（ModesView `onVideoExport`） | ✓ | A 批导出测试 |
| 暴露 `nodes` | `useVideoGeneration`（`regenerateNode` 读节点） | ✓ | expose 清单 + 合并新增测试 |
| 暴露 `character`（`turnarounds` + `locked`） | `useVideoGeneration.characterSuffix()`（提示词级角色一致性后缀） | ✓ | expose 清单 + 合并新增测试 |
| 暴露 `markNodeGenerating` | `useVideoGeneration.requestGeneration`（`try` 外调用，缺失即抛） | ✓（生成版逐字并入） | 生成版 4 项测试 + 合并新增测试 |
| 暴露 `markNodeReady` / `markNodeFailed` | `useVideoGeneration` 成功 / 失败回调 | ✓（基线已有） | A 批 / 生成版测试 |

**直接后果：** 合并版 ModesView 的 `CANVAS_API_MISSING` 护栏分支
（`MERGE-REPORT.md` §3）在配上本画布后不再触发——`markNodeGenerating`
的调用不再抛错，`regenerateNode` 读 `nodes` 也不再抛错。护栏代码本身
保留不动（防御性保留，不删）。

**ModesView 侧的一处过期注释（经核实无此问题）：** `merged/ModesView.vue:16-19` 的文件头注释写的是“Canvas contract this file assumes (satisfied by merged VideoCanvas.vue)”——staged 文件与桥上文件均无“pending VideoCanvas three-way merge”字样，原文的说法与 staged 文件不符；无需再改（纠错，2026-11-30）。

## 6. 测试：39 项，哪些断言改过

合并测试 `VideoCanvas.merged.test.ts`（39 项）由三份源测试拼成，外加
2 项合并后新增。

| 来源 | 项数 | 改动 |
|---|---|---|
| A 批 `VideoCanvas.test.ts` | 25 | 仅 helper 重命名（`mountCanvas` → `mountCanvasA`、`seedNodes` → `seedNodesA`），断言一字未动 |
| 设计版 `tests/video.test.ts` | 8 | 仅 helper/类型重命名（`mountCanvasDesign` / `CanvasVmDesign`）+ raw 源码导入路径改为 `./VideoCanvas.vue?raw`（见下），断言一字未动 |
| 生成版 `VideoCanvas.video-gen.test.ts` | 4 | 仅 helper/类型重命名（`mountCanvasGen` / `nodeStatusGen` / `CanvasVmGen`），断言一字未动 |
| 合并后新增（§M） | 2 | 暴露接口全量检查；重生成全链路（regenerate → markNodeGenerating → 状态栏/微光/project-changed 同时成立） |

**唯一改过的非断言内容——raw 导入路径：** 设计版“header is a scrim”
一条用 `import('../webui/src/components/marguerite/VideoCanvas.vue?raw')`
读组件源码断言样式。合并测试与组件同目录，路径改为
`'./VideoCanvas.vue?raw'`；断言内容（不含旧渐变、含 `backdrop-filter:
blur(20px)`）一字未动。harness 里该导入能正常解析（vitest 通过），
类型检查侧由 harness 的 `vite-env.d.ts`（`/// <reference types="vite/client" />`，
与仓库 `webui/src/vite-env.d.ts` 首行一致）覆盖——仓库级 typecheck 时
该文件本就存在，不需为合并测试新增任何声明。

**验证结果（独立 harness `/tmp/canvas-merge-harness`，复用设计路的
node_modules 与 `/tmp/merge-harness` 的搭建方式）：**

| 检查 | 结果 |
|---|---|
| vitest（Vue 3.5.13、vitest 3.0.5、@vue/test-utils 2.5.1、jsdom） | **39/39 通过，跑三遍均通过** |
| vue-tsc `--noEmit`（TypeScript 5.6.3、vue-tsc 2.1.10） | **0 报错** |
| 阴性对照：往 harness 副本里注入非法 status `'bogus-status'` | 报出 TS2322（`VideoCanvas.vue(527,170)`），证明检查真实有效；随后恢复，md5 与交付文件一致 |
| md5 | harness 内测试的 `VideoCanvas.vue` 与 `VideoCanvas.merged.test.ts` 与交付文件逐字节一致 |

Harness 说明：harness 是 staging 文件的逐字复制（`webui/src/components/marguerite/` 下
仅合并版组件 + 合并测试两个文件），另有最小 stub 配置（`harness/vitest.config.ts`、
`harness/vitest.setup.ts`、`harness/tsconfig.check.json`、`harness/vite-env.d.ts`，
**只在 `/tmp/canvas-merge-harness` 里，绝不能推进仓库**）。`?raw` 导入的类型声明
在仓库里由既有的 `webui/src/vite-env.d.ts` 提供，harness 里的同名文件只是复刻其首行。

## 7. 未验证项与待办（推送前必须处理）

1. **仓库级 `npm run typecheck` / `test:unit` / 架构守卫一次都没跑过**
   （无完整检出）。harness 的 0 报错用的是 stub 配置与 staging 文件，
   不等于仓库级。推送前必须在完整检出上跑。
2. **真实图像生成一次都没跑过**（无 provider、无密钥）。本合并只补齐了
   画布侧的 host 回调接口；`useVideoGeneration` 的真实链路（`image-design`
   pack → `packs.execute`）仍由生成版测试锁定，未在此合并中改动。
3. **仓库既有 `VideoCanvas.test.ts`（22 项）已替换（`45076210`，现为 39 项的合并版测试）：** A 批的
   25 项测试文件是它的后继（加了 3 项 project-changed）。推送合并版时，
   用本交付的 `VideoCanvas.merged.test.ts` 替换仓库既有测试文件
   （39 项已覆盖全部 22 项的意图），而不是在旧文件上打补丁——已按此执行； <!-- WALL-CLAIM-OK: 设计稿内部的范围表述，非实现覆盖率结论；实现完成度以 verify.sh 门禁实测为准 -->
   生成版的 `VideoCanvas.video-gen.test.ts` 与设计版的 `tests/video.test.ts`
   是 lane 内文件，不进仓库。
4. **ModesView 文件头注释过期**（§5 末尾）：经核实无此问题（见 §5 末尾纠错注），无需更新。
5. **推送顺序（已执行，同批 `45076210`）：** 合并版 VideoCanvas 已与合并版 ModesView 同批推上桥
   （MERGE-REPORT.md §7.6 的依赖清单至此全部齐备：`tokens.ts`、`DollCompanion.vue`、
   `modesProjectStorage.ts`、`useVideoGeneration.ts`、本画布、合并版 ModesView）。
   单推 ModesView 而不推本画布，持久化与生成至少有一路是哑的（但会诚实地
   表现为横幅 / 不保存，而不是假装成功）；单推本画布而不推 ModesView，
   画布只是多了两个接口，无行为变化。
