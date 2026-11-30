# VideoCanvas 真实生成：堵点全貌、前端接线与 core 实现方案

- 日期：2026-11-30（七小时冲刺，Noah 睡眠窗口至约 09:43 CST）
- 基准：`muse-bridge` 分支头 `b6b06c4e`（McpCatalog 接线）
- 状态：**已推送（`d4a9c159`，2026-11-30 01:02 UTC）。** 写稿时全部产出只在 staging：`~/workspace/marguerite-sprint-7h/video-gen/`；现已上桥。另：本稿的 220 行 ModesView / 1134 行 VideoCanvas 已随后被三方合并版（`45076210`，ModesView 892 行、VideoCanvas 1328 行）取代（纠错，2026-11-30，核查头 `e6b8157d`）。
- 核查方式：GitHub 连接器 `get_file_contents` 只读直读（VideoCanvas.vue、
  ModesView.vue、registry.ts、store.ts、schema.ts 全文）；`search_code`
  对本仓库返回 `total_count: 0, incomplete_results: true`，无法全仓检索，
  因此「某实现不存在」的结论以「已读文件 + 源码自认」为准（见 §1.4）。
  另：本次核查中途 GitHub 返回 HTTP 429，后续读取被规则叫停——
  ModesView.test.ts、stores/rpc.ts、office.ts、core 侧 lib.rs 未能重读，
  相关结论明确标为「未重读」，以 GAP-AUDIT（2026-11-30）的核查为准。

---

## 1. 堵点全貌（查清的部分）

### 1.1 前端：事件发出去了，没人接；节点永远到不了 ready

| # | 位置 | 现状（分支头原文） |
|---|---|---|
| F1 | `webui/src/components/marguerite/ModesView.vue:25` | 唯一 host 把两个生成事件都接到 `onWorking`：`<VideoCanvas v-if="mode === 'video'" @regenerate-requested="onWorking" @request-generation="onWorking" />`。`onWorking`（`:75-83`）不收 payload，只把娃娃状态 working→done→idle（1200/2400ms 定时器）。没有任何真实调用。 |
| F2 | 同上 | 无 `ref` 指向 VideoCanvas，无 `usePacksStore` / `useCapabilityPacks` 导入。`markNodeReady` / `markNodeFailed` 在全分支头**没有任何调用方**（VideoCanvas README:89 只写了 host 应该调）。节点永远到不了 `ready`，导出也永远凑不齐 ready 镜头。 |
| F3 | `webui/src/components/marguerite/VideoCanvas.vue:717`、`:733` | 事件本身没问题：`request-generation { nodeId, kind, prompt }`、 `regenerate-requested { nodeId }`、`export-requested { readyShotIds }`（`:791`）。`requestGeneration()`（`:711-718`）先把节点标 `generating` 再 emit；`regenerateShot()`（`:726-735`）只重置**该**镜头节点为 `draft` 并清空其 assets，其他节点不动——符合“单镜头重生成”要求。 |
| F4 | `VideoCanvas.vue:738-747`、`:839-856` | `markNodeReady(id, assets)` / `markNodeFailed(id)` 已存在且已 `defineExpose`，host 回写的接收端是现成的，缺的只是调用方。另缺一个 `markNodeGenerating`：重生成路径里节点先被重置为 `draft`，host 生成期间它看起来像空闲（见 §2.3，本次已补）。 |
| F5 | `VideoCanvas.vue:256-260`（检查器说明） | 画布本身诚实地写着“Generation is not run by this canvas”，但**没有任何一处 UI 显示“生成服务未就绪”**：用户点 Generate 只看到节点变 `generating`，然后娃娃转一圈变 done——看起来像生成成功了，实际什么都没发生。这是最容易误导人的假阳性。 |

### 1.2 前端：store 的 run() 有两道诚实短路，image-design 走不到 RPC

`webui/src/capabilities/packs/store.ts`（`useCapabilityPacks().run()`，`:261-372`）：

| # | 位置 | 现状 |
|---|---|---|
| S1 | `store.ts:266-284` | 包 `status === 'declared'` 时直接短路：返回 `ok:false, code:'PACK_NOT_WIRED'`，`preview.steps` 就是该包的 `blockers` 清单。image-design 是 `declared`，所以今天任何对它的 `run()` 都**到不了** `rpc.call`，这是设计好的诚实降级，必须保留。 |
| S2 | `store.ts:294-326` | 只有 office-docs 走了另一条路（`/api/office/*`，pyengine 真生成）。3D 包走前端计划降级（`:287-292`）。其余 wired 包才落到通用 RPC 路径。 |
| S3 | `store.ts:331-338` | 通用路径：`rpc.call<PackRunResult>('packs.execute', { packId, action, sessionKey, projectPath, params })`。 |
| S4 | `store.ts:350-364` | catch 里注释自认“`packs.execute` 内核 RPC 尚未接入”，回退 `PACK_RPC_PENDING`（`degraded:true` + blocker 清单）。即：**前端调了一条 core 尚未实现的 RPC**。 |
| S5 | `store.ts` 的 `run()` 签名 | `run(options?: { sessionKey?, projectPath? })`——**不接受 packId/params 参数**。调用方必须先 `selectPack(packId)` + `setParam(...)` 再 `run()`，且 `selectPack` 会改写模块级单例的当前包（`state.activePackId`），会顶掉别处面板正在选的包。这是本次接线必须遵守的调用顺序，也是一处待改进的 API 形状（见 §4.5）。 |
| S6 | `store.ts` 的 `selectPack` | 选包后 `activeActionId` 默认取该包 `actions[0]`。image-design 只有一个 action `design`，所以选包即选对动作，无需另调 `selectAction`。 |

### 1.3 注册表：image-design 的两处 blocker（逐字照录）

`webui/src/capabilities/packs/registry.ts:156-185`，`status: 'declared'`：

```text
blockers: [
  { missing: '图像 provider 路由（模型档案声明 image 输出）', reasonKey: 'packs.image.blocker.provider' },
  { missing: 'packs.execute 的 image 动作分支', reasonKey: 'packs.image.blocker.executor' },
]
```

- `tools: ['image_generate', 'packs.execute']`（`:169`）——但 `image_generate`
  工具本身在已读文件里**未核实到实现**：`search_code` 对本仓库返回空
  （`total_count: 0, incomplete_results: true`），registry 之外没有第二处
  提到它。不得假定它存在。
- `actions: [{ id: 'design', producesFiles: false }]`（`:168`）与
  `acceptance: ['产出真实图片文件并登记产物']`（`:178`）自相矛盾：
  验收要求产出真实图片文件，动作却声明不产文件。接线 core 时必须把
  `producesFiles` 改为 `true`，否则产物台账与验收永远对不上。
- `permissions.scopes: ['provider.image']`（`:170`）——provider 侧的
  授权范围名已占位，但没有对应的授权实现（与 B5 的 MCP 授权同理：
  分服务、分权限、可撤销，缺一不可）。
- 另：`schema.ts` 的 `PackStatus = 'wired' | 'declared'`（已读全文）与
  `validatePack()` 要求 declared 包必须写 blockers——image-design 合规，
  只是未接线。

### 1.4 core：packs.execute 未实现（本轮未重读 core，结论来源写清）

| # | 内容 | 来源与可信度 |
|---|---|---|
| C1 | `packs.execute` 内核 RPC 尚未接入 | `store.ts:350` 注释自认（本轮已读原文）+ GAP-AUDIT §C3（2026-11-30 逐文件核查）。**可信。** |
| C2 | `lib.rs` 的 `invoke_handler`（约 `:6633` 起）注册列表里没有 packs.execute 相关命令 | GAP-AUDIT §A7（已读 `lib.rs` 全文 7748 行）。本轮因 GitHub 429 **未能重读 lib.rs**，以 GAP-AUDIT 为准，待 Windows 完整检出复核。 |
| C3 | `rpc.call` 在前端如何把方法名路由到 Rust 命令（`useRpcStore` 的实现、`@/stores/rpc`） | **未核实。**`webui/src/stores/rpc.ts` 本轮读取时撞上 GitHub 429，未取到。§4 的方案按 `store.ts:331` 的调用形状写接口契约，Rust 侧的落点（新 Tauri 命令 vs 复用已有 RPC 分发）必须在完整检出上先读 `stores/rpc.ts` 与 `lib.rs` 再定，不得凭记忆猜。 |
| C4 | 模型档案（model profile）长什么样、放哪里、谁声明 image 输出 | **未核实。**本次只读了 packs 的 5 个文件，没有读到模型档案的定义。§4.2 写的是“需要补的形状”，不是“已有的形状”。 |

### 1.5 堵点依赖链（一句话）

```text
用户点 Generate
  → VideoCanvas emit（通）→ ModesView onWorking（断：只改娃娃）
      →（本次接通）useCapabilityPacks().run('image-design')
          → store 短路 PACK_NOT_WIRED（断：registry declared）
              → 即使改 wired → rpc.call('packs.execute')（断：core 未实现）
                  → 即使 core 实现 → image 动作分支（断：无）
                      → 即使分支实现 → 图像 provider 路由（断：模型档案无 image 输出）
```

**今天真实走得通的只有前两段。**后三段是本次的 core 方案（§4），不是已实现的功能。

---

## 2. 本次接通的部分（staging，已推送 `d4a9c159`）

### 2.1 改动清单

| 文件（staging 内按仓库相对路径） | 改动 |
|---|---|
| `webui/src/components/marguerite/ModesView.vue`（补丁版，全文） | 见 §2.2。原文件 137 行 → 220 行；除下列改动外一字未动（由分支头原文做机械替换生成，diff 见 TEST-REPORT.md）。 |
| `webui/src/components/marguerite/useVideoGeneration.ts`（新增） | 生成链路 composable：选包 → run → 回写 ready/failed + 横幅。见 §2.3。 |
| `webui/src/components/marguerite/VideoCanvas.vue`（补丁版，全文） | 只加 `markNodeGenerating`（13 行注释+函数）与 `defineExpose` 里的一行导出；其余 1120 行一字未动。 |
| `webui/src/components/marguerite/useVideoGeneration.test.ts`（新增） | 15 个测试（composable 层）。 |
| `webui/src/components/marguerite/ModesView.video-gen.test.ts`（新增） | 7 个测试（ModesView 挂载层，子组件 stub + 假 store）。 |
| `webui/src/components/marguerite/VideoCanvas.video-gen.test.ts`（新增） | 4 个测试（VideoCanvas 新增回调层，挂载真组件）。 |
| `docs/design/video-generation-wiring-2026-11-30.md` | 本文件。 |
| `TEST-REPORT.md` | 独立 harness 实测结果与未验证项。 |

### 2.2 ModesView.vue 补丁（相对分支头）

1. VideoCanvas 加 `ref="videoCanvasRef"`；两个事件改接真实处理函数
   `onRequestGeneration` / `onRegenerateRequested`（删掉只改娃娃的
   `onWorking`；`switchMode` 的娃娃动画不动）。
2. 视频模式下失败时显示横幅（`data-testid="video-gen-notice"`）：
   `生成服务未就绪` + 原因文案 + 原样错误码（`PACK_NOT_WIRED` /
   `PACK_RPC_PENDING` / `NO_FILES` …）+ “知道了”关闭按钮。
   横幅只在失败时出现；成功时节点本身变 ready、娃娃变 done，不另弹窗。
3. 娃娃状态改由生成结果驱动：开始 `working` → 成功 `done` / 失败
   `error` → 1500ms 后回 `idle`。`error` 是 Mallow 七态之一，已有。
4. 其余（模板、样式、模式切换、娃娃挂载）未动。

### 2.3 useVideoGeneration.ts 的行为矩阵

| 输入 | 调用链 | 节点状态 | 横幅 | 娃娃 |
|---|---|---|---|---|
| shot/scene/character + 有提示词，`run()` ok 且 `files.length > 0` | `selectPack('image-design')` → `setParam(prompt+角色后缀)` → `setParam(size,'1024x1024')` → `run()` | `markNodeReady(id, 文件名列表)` | 无 | done |
| 同上，`run()` 返回 `PACK_NOT_WIRED` | 同上（store 在 S1 短路） | `markNodeFailed` | 生成服务未就绪：缺图像 provider 路由与 packs.execute image 分支 | error |
| 同上，`run()` 返回 `PACK_RPC_PENDING` | 同上（store 在 S4 回退） | `markNodeFailed` | 生成服务未就绪：packs.execute 内核 RPC 尚未接入 | error |
| 同上，`run()` ok 但 `files` 为空 | 同上 | `markNodeFailed` | `NO_FILES`：返回成功但未登记任何图片文件，按失败处理 | error |
| 同上，`run()` 抛异常 | 同上 | `markNodeFailed` | `RUN_THREW` + 异常信息 | error |
| script/audio/edit 节点 | **不调 run** | `markNodeFailed` | `NO_EXECUTOR`：该类型暂无执行器，不借图像包冒充 | error |
| 空提示词 | **不调 run** | `markNodeFailed` | `EMPTY_PROMPT`：先在检查器写提示词 | error |
| 同一节点在途时重复请求 | 忽略，不调第二次 run | 保持 `generating` | 不变 | 保持 working |
| canvas 为空（已切走视频模式） | 忽略 | — | — | — |
| regenerate-requested（只带 nodeId） | 从 canvas 当前节点读 `kind`/`prompt` 再走同一链路；找不到节点则忽略 | 同上 | 同上 | 同上 |

角色一致性（提示词级，非模型级）：角色卡 `turnarounds` 有值时，
提示词后追加 `[角色一致：front=…；side=…；back=…；已锁定]`；无值时
不追加。**这只是提示词拼接，不等于模型真的保持了角色一致**——
真正的角色一致需要 provider 侧支持参考图/角色锚点（见 §4.3）。

### 2.4 故意没做的事

- **没改 registry.ts**：image-design 保持 `declared`，blockers 原样。
  今天改成 `wired` 就是撒谎（执行器不存在）。等 §4 落地并实测通过后
  再由那次改动把状态翻为 `wired` 并删 blockers。
- **没改 store.ts**：`PACK_NOT_WIRED` / `PACK_RPC_PENDING` 两道诚实
  短路原样保留。它们是今天唯一正确的行为。
- **没接 `export-requested`**：导出要的是真实视频文件组装，不在图像
  生成链路内；`queueExport` 仍只 emit 事件，host 侧无处理函数。
  接导出是另一件工作，不得用一张图冒充一段视频。
- **没碰 provider / 密钥 / 模型选择**：那是 Noah 的决定（B2），
  见 §4.1。 composable 里没有任何 provider 名、URL、密钥占位。
- **没做持久化**：A6（刷新丢项目）是另一件工作，不混进本次。

### 2.5 今天用户实际会看到什么（用真 store 时）

点任意 shot/scene/character 节点的 Generate → 节点变 `generating` →
约一个微任务后变 `failed`，横幅出现：“生成服务未就绪：图像包
image-design 尚未接线（缺图像 provider 路由与 packs.execute 的 image
动作分支）。节点已标为失败，未生成任何图片。”+ `PACK_NOT_WIRED`。
娃娃 `working → error → idle`。**这就是本次交付的正确表现**——链路
是真的，失败也是真的；等 core 落地后，同一链路不改代码就会变成功。

---

## 3. 前端调用契约（给 core 实现者）

前端已按以下形状调后端；core 实现必须按此形状接，不得另起一套：

```ts
// store.ts:331-338 已有调用（前端不改）
rpc.call<PackRunResult>('packs.execute', {
  packId: 'image-design',          // 本链路固定
  action: 'design',                // registry actions[0]
  sessionKey: string,              // 本链路传 ''（ModesView 未接会话键；接会话后传真值）
  projectPath: string,             // 本链路传 ''（未接工作区路径）
  params: { prompt: string, size: '1024x1024' | '1536x1024' | '1024x1536' },
})

// 期望的成功返回（PackRunResult，store.ts:49-79）
{ ok: true, packId: 'image-design', action: 'design',
  files: [{ name: 'shot-1.png', path: '<工作区相对路径>', bytes: <number>,
            mime: 'image/png', downloadUrl?: string }],
  preview: { kind: 'none' }, summary?: string }

// 期望的失败返回（不要抛错到让前端 catch；优先返回 ok:false）
{ ok: false, code: '<见 §4.4>', packId: 'image-design', action: 'design',
  files: [], preview: { kind: 'none' }, error: '<人可读原因>',
  remedy?: '<可执行的修复建议>' }
```

注意 `store.ts:340-346`：返回的 `files` 非数组时会被前端置为空数组，
`preview` 缺失时补 `{ kind: 'none' }`——但前端 composable 仍要求
`ok && files.length > 0` 才算 ready，所以 **core 成功时必须登记至少
一个真实文件**，只回 `ok:true` 不算数。

---

## 4. Core 实现方案（未实现的部分：给 Windows / core  lane 的施工单）

> 本节是方案，不是实现。凡写“须先读”的，都是本次因 GitHub 429 没读到、
> 不得凭记忆猜的文件。

### 4.1 前置决定（需 Noah 定，B2 的延续）

1. **图像 provider 定哪家**：用哪个模型/服务（例如现有模型档案里已接
   的文生图服务，或新接一家）、额度与成本上限、是否走现有模型档案。
   在 Noah 定之前，core 不得擅自选一家写死——provider 名一旦进代码，
   计费与合规责任就跟着进来了。
2. **密钥放哪里**：系统钥匙串 / 环境变量 / 配置文件加密段三选一；
   **绝不**进仓库、进前端代码、进日志。`provider.image` scope 的授权
   流程（用户在设置里授权一次、可撤销）与 B5 的 MCP 授权同标准。
3. **图片落哪里**：工作区相对路径（建议 `artifacts/video-gen/<project>/<nodeId>-<时间戳>.png`），
   前端 `files[].path` 填的就是它；产物要不要进产物台账（schema.ts
   注释说“产出物同时登记到产物台账”）由 core 实现时一并登记。

### 4.2 第一步：图像 provider 路由（模型档案声明 image 输出）

- **须先读**：模型档案的定义与加载位置（本次未核实，未读到文件）。
  先找到“模型档案”到底是哪个文件/哪张表、长什么样，再动手。
- **要补的形状**（建议，不是对现状的描述）：
  - 模型档案加 `outputs: ['text' | 'image' | ...]`（或等价字段），
    至少一个档案声明 `image` 输出；
  - provider 路由函数：`resolveImageProvider(prompt, size) → { provider, model, keyRef }`，
    找不到声明 image 的档案时返回明确错误（`IMAGE_PROVIDER_UNRESOLVED`），
    不静默回退到文本模型、不伪造图片；
  - `size` 只接受 registry 声明的三档（`1024x1024` / `1536x1024` /
    `1024x1536`），其余值拒绝（`IMAGE_BAD_SIZE`），不擅自缩放。
- **验收**：无 image 档案时调生成，错误码是 `IMAGE_PROVIDER_UNRESOLVED`
  而不是超时/空成功；有档案时一次调用能在日志里看到 provider 与 model
  名（密钥打码）。

### 4.3 第二步：`packs.execute` 的 image 动作分支

- **须先读**：`webui/src/stores/rpc.ts`（`rpc.call` 如何把方法名路由到
  Rust）、`core/src/lib.rs` 的 `invoke_handler`（约 `:6633` 起，命令注册
  表）与已有命令的分发写法（GAP-AUDIT §A7 已确认 `approval_decide`
  未注册、`task_overlay_create` 的同步/异步问题——新命令不要重蹈这两处
  的覆辙：异步命令必须 async 注册，同步实现绝不直接暴露成命令）。
- **要补的形状**（建议）：
  - Rust 侧新增一条命令（名与前端 `packs.execute` 的路由约定一致，
    具体落点按 `stores/rpc.ts` 的路由方式定），按 `packId`/`action`
    分发；`image-design` + `design` 分支：
    1. 校验 params（prompt 非空、size 在三档内），否则返回 `ok:false`
       + `code: IMAGE_BAD_PARAMS`；
    2. 调 §4.2 的 provider 路由拿 provider/model；
    3. 调 provider 生成图片（带超时；超时返回 `IMAGE_TIMEOUT`，
       不挂起前端——前端 `run()` 没有取消路径，在途节点靠重复请求
       忽略来保护，见 §2.3）；
    4. 图片写盘到 §4.1 的落点，校验文件真实存在且字节数 > 0
       （门禁测的就是“产出文件真实存在”，schema.ts 的验收原话）；
    5. 返回 §3 的成功形状；`files[].name` 用文件名，`path` 用工作区
       相对路径；`summary` 写一句话（provider/model/size，不含密钥）。
  - 其他 `packId`/`action` 未实现时返回 `ok:false` + `code: PACK_UNKNOWN`
    （或沿用现有约定），**不要**返回 `ok:true` + 空 files——前端会按
    `NO_FILES` 判失败，但语义上 core 不该把“不知道”说成“成功了”。
  - 并发：同一节点重复调用由前端在途集合挡住；core 侧仍应对同一
    `sessionKey + nodeId` 的重复执行做幂等或明确拒绝，不写两份文件
    覆盖同一路径（文件名带时间戳/随机串是最小做法）。
- **角色一致性（后续，不在最小分支里）**：真正的角色一致需要
  provider 支持参考图输入 + 角色锚点（character turnaround 三视图
  作为参考图传过去）。最小分支先只做“单张图按提示词生成”，角色
  一致只做到提示词后缀（§2.3）；参考图上传是第二步，须另排期，
  不得在最小分支里假装已实现。
- **registry 联动**：分支实测通过后，把 `registry.ts:156-185` 的
  `image-design` 改为 `status: 'wired'`，删两条 blockers，把
  `actions[0].producesFiles` 由 `false` 改为 `true`；同时确认
  `validatePack()`（schema.ts）通过。

### 4.4 错误码表（前端已识别的 + core 须返回的）

| 错误码 | 含义 | 前端表现 |
|---|---|---|
| `PACK_NOT_WIRED` | 包仍是 declared（store 短路，今天） | failed + 未就绪横幅 |
| `PACK_RPC_PENDING` | `packs.execute` RPC 未接入（store 回退，今天） | failed + 未就绪横幅 |
| `IMAGE_PROVIDER_UNRESOLVED` | 无声明 image 输出的模型档案 | failed + 横幅（文案由 core 的 `error` 透传） |
| `IMAGE_BAD_PARAMS` / `IMAGE_BAD_SIZE` | 参数非法 | failed + 横幅 |
| `IMAGE_AUTH_FAILED` | provider 密钥无效/未授权 | failed + 横幅 + `remedy: 去设置里重新授权图像服务` |
| `IMAGE_QUOTA_EXCEEDED` | 额度/费用上限 | failed + 横幅 + `remedy` |
| `IMAGE_TIMEOUT` | provider 超时 | failed + 横幅 |
| `IMAGE_GENERATE_FAILED` | 其他生成失败 | failed + 横幅 |
| `NO_FILES` | 前端侧判定：ok 但无文件（core 不应主动返回） | failed + 横幅 |
| `PACK_UNKNOWN` | 未知的 packId/action（core 分发层） | failed + 横幅 |

通用规则：失败优先返回 `ok:false` + 码 + 人可读 `error` + 可执行的
`remedy`，不要抛到让前端 `catch`（`catch` 只兜底，码会变成
`RUN_THREW`，信息最少）。

### 4.5 建议顺手改的 API 形状（不阻塞最小分支，但应排期）

- `store.ts` 的 `run()` 应接受 `{ packId, action, params }` 参数，
  而不是靠调用方先 `selectPack` 再 `setParam` 改写模块级单例。
  今天的形状会顶掉别处面板正在选的包（§1.2 S5）。改时保持向后兼容
  （无参数时沿用当前包），并补测试。
- `registry.ts` 的 `image-design` 在变 wired 后，`preview.kind`
  仍是 `'none'`：图片生成后用户只能在节点 assets 里看到文件名。
  后续应加一种图片预览（`preview.kind: 'image'` + `PackPreview`
  新变体），让结果在对话内可见。改 `PackPreview` 联合类型时注意
  `store.ts:37-43` 的定义与各渲染点。

### 4.6 Windows 本机验证清单（core 落地后，VM 做不了）

```text
cargo check                                   # 新命令编译通过，无死锁式同步暴露（对照 A7）
npm run typecheck                             # 前端：ModesView/useVideoGeneration/registry 改动
npm run test:unit -- src/components/marguerite/
                                              # 含本次 3 个新测试文件 + 既有 VideoCanvas 22 个
# 真生成冒烟（沙箱/小额度，先只读验证，不批量生成）：
#  1. 设好图像 provider 与密钥（钥匙串），模型档案声明 image 输出
#  2. 进 /modes/video，点 Shot 1 的 Regenerate this shot
#  3. 断言：节点 generating → ready；artifacts/video-gen/ 下有真实 png；
#     文件能打开、字节数 > 0；再点一次同一镜头，不覆盖、不重复计费
#  4. 拔掉密钥再点一次：节点 failed，横幅为 IMAGE_AUTH_FAILED，不假装成功
#  5. 跑 scripts/verify.sh --clean --release 前的单测门（约 65 分钟全量门禁仍按清单走）
```

---

## 5. 未验证项（不要当作已确认）

1. `webui/src/stores/rpc.ts` 未读到（GitHub 429）：`rpc.call` 的路由
   方式、错误形态、超时行为均未核实；§4.3 的 Rust 落点待完整检出确认。
2. `core/src/lib.rs` 本轮未重读（GitHub 429）：`invoke_handler` 注册表、
   已有命令的分发写法以 GAP-AUDIT §A7 为准，待复核。
3. `ModesView.test.ts`（既有 11 个测试）本轮未读到（GitHub 429）：
   本次新增的是 `ModesView.video-gen.test.ts`（7 个），**不是**对既有
   11 个测试的复跑；两者是否冲突（同名 mock、定时器策略）须在完整检出
   上跑 `test:unit -- src/components/marguerite/` 验证。
4. 模型档案的位置与形状未核实（§1.4 C4）；`image_generate` 工具在
   registry 之外无任何已读实现（§1.3）。
5. 仓库级 `npm run typecheck` / `vue-tsc` 未在完整检出上跑过；
   独立 harness 的类型检查结果见 TEST-REPORT.md（harness 内用 stub
   store，不等于仓库级）。
6. 真实图像生成一次都没跑过：没有 provider、没有密钥、没有图片文件。
   本次所有“成功”断言用的都是注入的假 runner；真成功只能等 §4 落地。
7. `export-requested` 未接（§2.4）；项目持久化未做（A6）；`office-docs`
   之外的包与本链路无关，未动。

---

## 6. 交接给主 agent 的话

- 已推送（`d4a9c159`）：本目录按仓库相对路径替换/新增 6 个文件
  （ModesView.vue、VideoCanvas.vue、useVideoGeneration.ts、3 个测试），
  外加 `docs/design/` 下的本文件。不要把 harness 用的 stub
  （tokens.ts / store.ts 的 harness 版）带进仓库——它们只在
  `/tmp/video-gen-harness` 里，不在 staging 内。
- 先跑 `npm run typecheck` 与 `npm run test:unit --
  src/components/marguerite/`，再推；全量门禁与真生成冒烟走
  §4.6 的 Windows 清单。
- 若 Noah 先定了图像 provider（§4.1），core lane 可直接按 §4.2–4.4
  开工，前端不用改——链路已就绪。
