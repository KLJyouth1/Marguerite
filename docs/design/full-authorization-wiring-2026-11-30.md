# 完全授权开关 — 接线说明与补丁文本（2026-11-30）

- 状态：**已实现并验证（staged，未推送，未上线，未在真实 Windows 上验证）**
- 分支：`muse-bridge`，基线头 `e6b8157d`（2026-11-29 晚 Noah 本机推
  `desktop-installer.yml` 后的头）
- 授权：Noah 2026-11-29 接受审批卡行为变更——用户开了完全授权则
  无需审批，**开关默认关闭**。
- 交付根目录：`~/workspace/marguerite-push-2026-11-30/sprint-2h/full-authorization/`
  （全部文件按仓库真实路径组织；本目录只写 staged 文件，绝不推送、
  不改仓库、不创建账号、不发真实请求、不写真实密钥）

## 0. 一句话

一个用户可开的“完全授权”开关，默认关闭。开启后 CodingWorkspace
的 Run / Test 与 OfficeStudio 的 .docx / .pptx 导出跳过审批卡、直接
执行；**跳过也要留痕**——每次跳过的执行都写入本地审批记录（何时、
什么操作、在哪个面、开关何时被打开、由本机用户打开）。关闭后下一次
执行立即恢复审批卡。后端裁决链路本身不动。

## 1. 决定

1. **默认关闭，且没有任何代码路径能把它默认写成开启。** 存储缺失、
   非法 JSON、非对象、`enabled` 不是 boolean、开启态缺合法的
   `enabledAt`、存储不可用时，一律回退关闭（`parseFullAuthorizationPrefs`
   的 fail-closed 语义，12 种非法值由测试锁定）。开启态必须带开启时间，
   否则审计记录写不出“何时开的开关”。
2. **开关文案必须写清风险。** 唯一文案来源是
   `useFullAuthorization.ts` 里的 `FULL_AUTHORIZATION_WARNING_*`
   常量，组件与本文档共用同一份，不各自另写（全文见 §2）。要点：
   开启后审批卡不再拦截、操作直接执行、风险自担、可随时关闭、后端
   审批裁决本身没有被改动或绕过。
3. **前端跳过只是不再弹窗，后端裁决链路本身不动。** 本批不改
   `gui/src-tauri/src/lib.rs` 一行；`approval_decide`（见 §3.3）原样
   留在原地。CodingWorkspace / OfficeStudio 的审批卡今天本就是前端
   卡片（不调 `approval_decide`），跳过它不等于绕过后端裁决。
4. **跳过也要留痕。** 审计记录键
   `marguerite.approvals.full-authorization.audit.v1`，每条含 `at`
   （跳过时刻）、`action`、`surface`、`detail`（coding 为项目 id，
   office 为“文档类型 · .格式”）、`via: 'full-authorization'`、
   `actor: 'local-user'`、`enabledAt`（开关被打开的时间）。只存元数据，
   无密钥、无文档内容、无提示词；只留最近 100 条。
5. **“谁开的开关”的诚实写法。** 本层没有账号身份，能诚实给出的
   “谁”是“操作本机的用户”（`actor: 'local-user'`）加上开关被打开的
   时间（`enabledAt`）。它标识的是本机上的一次人工开启动作，不是具名
   账号；绝不编造用户名。
6. **偏好存 localStorage，不接 Pinia。** 键
   `marguerite.approvals.full-authorization.v1`，沿用仓库已有惯例
   （`marguerite.<域>.v1`，见 `useToolchainDisplayPrefs.ts` 与
   `webui/src/stores/app.ts` 的 `marguerite-boot-animation` /
   `marguerite.sidebar.iconRail.v1`）。CodingWorkspace / OfficeStudio
   都是不依赖 Pinia 的纯组件，为一个开关引入 Pinia 会迫使组件与全部
   既有测试改动；未来设置页落地时再把这两个键收进统一设置 store
   （键带版本号就是为此留的口子）。
7. **决策点每次重读存储。** `isEnabledNow()` 在每次 Run / 导出前重读
   存储（并同步内存状态）：设置页里的开关与工作区同时挂载时，工作区
   不用等重新挂载就能感知开关变化；关开关后下一次执行立即恢复审批。
8. **与“仅在此项目始终允许”并存，互不干扰。** CodingWorkspace 已有
   的 per-project `rememberedProjects`（审批卡上的复选框）原样保留；
   完全授权开启时优先走跳过分支（并写审计），关闭时原有逻辑一字不动。
   只有完全授权的跳过写审计，`rememberedProjects` 的跳过不在本批
   审计范围内（见遗留风险 §7-5）。

## 2. 开关文案（唯一来源：useFullAuthorization.ts 的导出常量）

- 开关旁常驻说明（`FULL_AUTHORIZATION_DESCRIPTION`）：
  > 完全授权：开启后 Run / Test 与 .docx / .pptx 导出不再弹出审批卡，
  > 直接执行，风险自担；可随时关闭，关闭后立即恢复逐次审批。
- 开启时风险提示（`FULL_AUTHORIZATION_WARNING_TITLE` +
  `FULL_AUTHORIZATION_WARNING_BODY`）：
  > **完全授权已开启**：开启后，编程模式的 Run / Test 与办公模式的
  > .docx / .pptx 导出将不再弹出审批卡，而是直接执行。被跳过的每次
  > 执行都会记入本地审批记录（时间、操作内容与开关开启时间），但不再
  > 有逐次确认——请确认你了解这一风险，风险自担。随时可以关闭开关，
  > 关闭后立即恢复逐次审批。后端审批裁决本身没有被改动或绕过。

## 3. 基线核实（GitHub 连接器只读，头 e6b8157d）

### 3.1 CodingWorkspace.vue（988 行，blob fd87971…）

与本地 batch-13 副本逐字节一致。审批卡相关行号：

| 位置 | 行号 | 内容 |
|---|---|---|
| Run / Test 按钮 | :182–189 | `run-btn` → `requestRun`，`test-btn` → `requestTest` |
| 审批卡模板 | :203–225 | 注释“tool execution is confirmed here first”；`<div v-if="pendingAction" data-testid="approval-card">` 在 :208；“允许一次” :222、“拒绝” :223 |
| `pendingAction` 声明 | :514 | `ref<{ kind: 'run' \| 'test' } \| null>(null)` |
| `requestRun` / `requestTest` | :581–587 | 各调一次 `requestAction(kind)` |
| `requestAction` | :589–596 | 先查 `rememberedProjects`，否则 `pendingAction.value = { kind }` |
| `approvePending` | :598–604 | 记 `rememberAlways` → 清卡 → `doRequest(kind)` |
| `denyPending` | :607–612 | 清卡，`lastRequest` 写 “declined by user” |
| `defineExpose` | :717–743 | 含 `approvePending / denyPending / revokeRemembered / pendingAction` |

### 3.2 OfficeStudio.vue（1026 行，blob 4de8cf2…）

与本地 office-merged 副本逐字节一致。审批卡相关行号：

| 位置 | 行号 | 内容 |
|---|---|---|
| 导出按钮 | :210 / :213 | `export-docx` / `export-pptx` → `exportOfficePack('docx' \| 'pptx')` |
| 审批卡模板 | :220–236 | `<div v-if="pendingPack" data-testid="approval-card">` 在 :224；“允许一次” :234、“拒绝” :235 |
| `pendingPack` 声明 | :422 | `ref<'docx' \| 'pptx' \| null>(null)` |
| `exportOfficePack` | :714–717 | `exportBusy` 时返回，否则 `pendingPack.value = format` |
| `approvePack` | :719–724 | 清卡 → `void doExportOfficePack(format)` |
| `denyPack` | :727–732 | 清卡，`exportNote` 写 “declined” |
| `doExportOfficePack` | :745 起 | `selectPack('office-docs')` → `selectAction` → `setParam` → `packs.run()` |
| `defineExpose` | :830 起 | 含 `approvePack / denyPack / pendingPack` |

`.md` / `.html` 从来没有审批卡（`exportFile` 直接下载），本批不动它们，
开启后也不写审计记录（测试锁定）。

### 3.3 后端裁决 approval_decide（不动，只核实存在）

`gui/src-tauri/src/lib.rs`（头 e6b8157d，8294 行）：

- `:732` `#[tauri::command]`，`:733`
  `fn approval_decide(id: String, approve: bool) -> ApprovalDecisionView`；
- `:7126` 在 `invoke_handler` 的 `generate_handler![...]` 里注册；
- 其上方文档注释（:728–731）明确写着：**前端目前没有调用这个名字的
  代码**——聊天审批实际走 `/api/approvals/resolve`
  （`webui/src/composables/chat/useChatApprovals.ts`）；找不到 ID 时
  返回 `resolved: false`（不执行、不报错）。

结论：CodingWorkspace / OfficeStudio 的审批卡是前端卡片，本批的跳过
只作用于这两张前端卡片；`approval_decide` 命令、注册与实现一字未动，
不存在“绕过后端”的问题——前端跳过发生时，后端裁决根本不在调用链上，
改与不改它都不在本次范围内。

## 4. 文件清单

| 文件 | 说明 |
|---|---|
| `webui/src/composables/useFullAuthorization.ts`（新增，约 300 行） | 偏好 + 审计日志 + composable + 风险文案常量；默认关闭的 fail-closed 解析 |
| `webui/src/composables/useFullAuthorization.test.ts`（新增，29 个测试） | 解析回退、读写回路、存储异常、切换、重读、留痕、上限、清空 |
| `webui/src/components/marguerite/FullAuthorizationToggle.vue`（新增） | 设置开关组件：原生复选框 + 说明 + 开启时风险提示 + 审计条数（只读） |
| `webui/src/components/marguerite/FullAuthorizationToggle.test.ts`（新增，6 个测试） | 默认关闭、勾选开启、取消恢复、预置开启、非法回退、条数显示 |
| `webui/src/components/marguerite/CodingWorkspace.vue`（改动副本，988 → 1008 行） | 相对桥头仅 6 处改动（§5.1），其余一字未动 |
| `webui/src/components/marguerite/CodingWorkspace.fullAuthorization.test.ts`（新增，7 个测试） | 默认弹卡、开启跳过（run/test）、关闭恢复、无需重挂载、拒绝回归 |
| `webui/src/components/marguerite/OfficeStudio.vue`（改动副本，1026 → 1051 行） | 相对桥头仅 6 处改动（§5.2），其余一字未动 |
| `webui/src/components/marguerite/OfficeStudio.fullAuthorization.test.ts`（新增，6 个测试） | 默认弹卡、开启跳过（docx/pptx）、关闭恢复、无需重挂载、.md 不受影响 |
| `patches/coding-workspace-full-authorization.patch` | CodingWorkspace 改动的 unified diff（对桥头干净应用，输出逐字节一致，见 §6） |
| `patches/office-studio-full-authorization.patch` | OfficeStudio 改动的 unified diff（同上） |

## 5. 接线点

### 5.1 CodingWorkspace.vue（6 处）

1. **import**（头 :271 行后）：`import { useFullAuthorization } from '../../composables/useFullAuthorization'`。
2. **Run 面板提示行**（头 :187 行后，`coding__run-actions` 之后）：
   `<p v-if="fullAuthEnabled" data-testid="full-auth-notice">`——开启时
   告诉用户审批卡已跳过。注意必须用顶层 `fullAuthEnabled`，不要写
   `fullAuth.enabled`：嵌在普通对象里的 ref 在模板中不会自动解包，
   会恒为真，提示行将永远显示（2026-11-30 harness 首跑 4 个测试因此
   失败，已修；见 §6）。
3. **实例化**（头 :514 `pendingAction` 声明后）：
   `const fullAuth = useFullAuthorization()` +
   `const fullAuthEnabled = fullAuth.enabled`。
4. **决策点 `requestAction`**（头 :589–596）：函数开头先判断——
   `if (fullAuth.isEnabledNow()) { recordSkip({ action: kind, surface: 'coding', detail: currentProjectId.value }); doRequest(kind); return }`；
   否则走原有 `rememberedProjects` / 弹卡流程，一字不动。
5. **`defineExpose`**（头 :719 起）：加 `setFullAuthorization`、
   `fullAuthorizationEnabled`、`fullAuthorizationAuditLog`（供设置页与
   测试用；`approvePending / denyPending / revokeRemembered` 原样保留）。
6. **样式**：`.coding__full-auth-note` 一行（琥珀色提示）。

### 5.2 OfficeStudio.vue（6 处）

1. **import**（头 :276 行后）：同上。
2. **导出栏提示行**（头 :214 行后，`office__export-group` 之后）：
   `<p v-if="fullAuthEnabled" data-testid="full-auth-notice">`。
3. **实例化**（头 :422 `pendingPack` 声明后）：同上。
4. **决策点 `exportOfficePack`**（头 :714–717）：`exportBusy` 判断
   之后先判断——开启时 `recordSkip({ action: 'export-docx' | 'export-pptx', surface: 'office', detail: \`${docType.value} · .${format}\` })`
   然后 `void doExportOfficePack(format)` 直接执行；否则走原有
   `pendingPack.value = format` 弹卡流程。
5. **`defineExpose`**（头 :840 起）：加同一组三个导出。
6. **样式**：`.office__full-auth-note` 一行。

### 5.3 FullAuthorizationToggle.vue（设置页 / 工具链区复用）

- 原生 `<input type="checkbox">`（`data-testid="full-authorization-checkbox"`），
  `:checked` 绑 `enabled`、`@change` 调 `setEnabled(target.checked)`。
- 开启时显示 `FULL_AUTHORIZATION_WARNING_*` 全文（`role="alert"`）。
- 审计条数只读显示（`data-testid="full-authorization-audit-count"`）。
- `defineExpose` 同样三个控制项 + `clearAuditLog`（组件内未放清除按钮，
  见 §7-6）。
- **接线位置（待定，不在本批）**：设置页尚未落地，本组件只交付、不挂载；
  挂载点由设置页落地时定（候选：ModesView 的设置区或工具链区旁，与
  iOS 卡片开关 `Show iOS card` 并列）。开关在 CodingWorkspace /
  OfficeStudio 内不渲染——它们只读偏好、不提供开关 UI。

## 6. 验证（独立 harness，真实通过数）

Harness：`/tmp/fa-harness/`（待推的精确文件 + 从桥上取回的原文件
`useToolchainProbe.ts`；既有回归测试原样取自 batch-13 /
office-merged；batch-13 的 `package.json`；另加 harness 专用的
`@vue/test-utils` dev 依赖；vitest + happy-dom；`@` 指向 `src`；
`src/vite-env.d.ts` 补了标准 `vite/client` 引用——真实 webui 本来就有，
ios-card 的 harness 没用到 `?raw` 所以没补）。

```sh
cd /tmp/fa-harness && npx vitest run   # 两遍，结果一致
npx vue-tsc --noEmit -p tsconfig.json
```

| 套件 | 通过 |
|---|---|
| `useFullAuthorization.test.ts`（新增 29 个） | 29/29 |
| `FullAuthorizationToggle.test.ts`（新增 6 个） | 6/6 |
| `CodingWorkspace.fullAuthorization.test.ts`（新增 7 个） | 7/7 |
| `OfficeStudio.fullAuthorization.test.ts`（新增 6 个） | 6/6 |
| **新增合计（两遍一致）** | **48/48，0 失败** |
| `CodingWorkspace.toolchain.test.ts`（既有 12 个，回归） | 12/12 |
| `useToolchainProbe.test.ts`（既有 8 个，回归） | 8/8 |
| `OfficeStudio.test.ts`（既有 18 个，回归） | 16/18（见下） |
| **全套（含回归，两遍一致）** | **84/86** |
| `vue-tsc --noEmit`（harness 的 tsconfig） | **exit 0，0 报错** |

补丁验证：两份 `.patch` 对桥头原文件（GitHub 取回的
`fd87971…` / `4de8cf2…`）`git apply --check` 通过，应用后与 staged
副本逐字节一致。

### 6.1 首跑失败与修正（实现改动 1 处 + 测试改动 1 处）

首跑 38/42 + 1 个文件收集失败：

1. **模板 ref 解包陷阱（实现 bug，已修）。** 4 个测试失败，全部是
   `full-auth-notice` 的存在性断言：默认关闭时提示行仍显示。根因：
   模板里写了 `v-if="fullAuth.enabled"`——`fullAuth` 是普通对象，
   嵌在里面的 ref 在模板中不会自动解包，表达式恒为真。修法：两组件
   各加顶层 `const fullAuthEnabled = fullAuth.enabled`，模板改用
   `v-if="fullAuthEnabled"`；注释里写明陷阱。修后 48/48。
   （FullAuthorizationToggle.vue 本来就是顶层 `enabled`，不受影响。）
2. **测试文件相对路径错一级（测试 bug，已修）。**
   `FullAuthorizationToggle.test.ts` 写了 `../composables/...`，
   应为 `../../composables/...`，文件收集失败。修路径后 6/6。

### 6.2 84/86 里那 2 个失败：不是回归，是既有 harness  artifact

`OfficeStudio.test.ts` 的两个 “source check” 测试（:513 accent、
:521 字体）在本 harness 里失败，报错
`TypeError: URL is not a constructor`——该测试文件的 `beforeEach`
用 `vi.stubGlobal('URL', { ...URL, createObjectURL… })` 把全局 URL
换成普通对象（不可构造），而这两个测试用的 `import('./OfficeStudio.vue?raw')`
在 Vite 内部要 `new URL(...)`。对照实验：把 OfficeStudio.vue 换回
**未打补丁的桥头原文件**重跑同一文件，同样 2 失败 / 16 通过——
与打补丁后逐项相同，证明与本批改动无关。

这两个测试断言的源文件事实，改用 grep 静态核对（打补丁后的文件）：

- 含 `--office-accent: #1e4fa3` ✓（桥头原文件也有，未动）；
- 不含 `#b7791f` / `#c0392b` / `#1e4a7a` ✓（本批新增的提示色是
  `#b45309`，不在禁写之列）；
- 含 `font-family: system-ui, -apple-system, 'Segoe UI', sans-serif;`
  与 `.doc, .doc input, .doc textarea,` ✓。

也就是说：这两个测试在能正常跑 `?raw` 的环境里应当通过；本 harness
里跑不起来是 URL 桩的问题，不是代码问题。推送后在完整检出上重跑
`OfficeStudio.test.ts` 时应恢复全绿——若仍失败，以完整检出结果为准。

## 7. 闭环检查（Noah 追加的全任务质量门）

验收标准：开开关 → 执行 → 留痕 → 关开关 → 恢复审批，每一段都走得通；
断掉的要么修通，要么诚实标成未实现 / 待 Windows / 待 Noah；前端不许调
不存在的后端接口。

| # | 段 | 状态 | 证据 / 断点 |
|---|---|---|---|
| 1 | 入口：设置开关 `FullAuthorizationToggle` 的复选框 | 覆盖 | 6/6：默认未勾选、无提示；勾选出现风险提示全文并写偏好；取消恢复关闭 |
| 2 | 操作：打开开关 → 偏好落盘（`enabled: true` + `enabledAt`） | 覆盖 | 29 个 composable 测试：读写回路、切换、真实 localStorage 上重新创建即读到开启态 |
| 3 | 执行：开启后 Run / Test / .docx / .pptx 跳过审批卡直接执行 | 覆盖 | CodingWorkspace 7/7（run/test 各跳过一次，`run-requested` 正常发出）；OfficeStudio 6/6（docx/pptx 各跳过一次，`run()` 各调 1 次、交付卡正常落地） |
| 4 | 留痕：每次跳过写审计记录（何时、什么操作、在哪个面、开关何时被打开、本机用户） | 覆盖 | 审计记录断言在 4 个套件里都有：字段齐全、`enabledAt` 与偏好一致、持久化后重读找回、上限 100 丢最旧、损坏日志回空不阻塞 |
| 5 | 界面反馈：开启时工作区提示行 + 开关风险提示同时可见 | 覆盖 | `full-auth-notice` 在开启时出现、关闭时消失（两组件各 2 个测试锁定；首跑的解包 bug 已修，见 §6.1） |
| 6 | 状态更新：关开关 → 下一次执行立即恢复审批卡 | 覆盖 | 两组件各 1 个测试：经暴露的 setter 关闭后点 Run / 导出，审批卡重新出现、`run()` 不被调用；另各 1 个测试：开开关无需重新挂载即生效 |
| 7 | 回归：关闭时原有审批流程一字未动 | 覆盖 | 默认弹卡（run/test/docx 各 1 个）、拒绝路径（CodingWorkspace 1 个：拒绝后 `lastRequest` 写 declined、不执行、不留痕）；既有 toolchain 12/12、probe 8/8、OfficeStudio 16/18（另 2 个见 §6.2） |
| 8 | 后端/能力：`approval_decide` 不动 | 覆盖（不动） | 本批 0 行 Rust 改动；lib.rs :732–733 与 :7126 已核实存在且注册；前端卡片本来就不调它 |

前端调不存在的接口？**没有。** 开关是纯前端偏好 + 本地审计，不调任何
后端接口；跳过的执行走的仍是原有执行路径（`doRequest` /
`doExportOfficePack`），没有新增调用。

### 闭环结论

链路在**代码层面是通的**（开 → 执行 → 留痕 → 关 → 恢复审批，六段
全部有测试锁定）。真正的断点只在三处，都在推送后：

1. **设置页挂载点未定。** `FullAuthorizationToggle.vue` 已交付但未挂载
   ——设置页尚未落地，开关目前只能由测试 / 暴露的 `setFullAuthorization`
   驱动；用户在界面上还找不到它。挂载点待设置页落地时定（§5.3）。
   在此之前，开关的“入口”一段在真实界面上是断的，**不是通的**——
   特此标明，不伪装。
2. **未在真实 Windows / 桌面端验证。** 只有 happy-dom harness；真机上
   localStorage、Tauri 壳内行为、提示行实际布局均未验证。需 Windows
   本机跑 `npm run typecheck` 与单测，并在桌面端实际开关一次。
3. **审计只在本地。** 记录只在浏览器 localStorage；清浏览器数据即丢；
   没有服务端审计台账。需要集中审计时须另做（见 §7-4）。

## 8. 遗留风险

1. **仓库级 typecheck 未跑。** Harness 的 vue-tsc 只覆盖本批 8 个文件
   所在的最小 tsconfig；仓库级 `npm run typecheck`（含架构守卫）仍需
   在完整检出上跑。
2. **与 iOS 卡片 lane 的合并。** iOS 卡片 lane 的 CodingWorkspace 改动
   副本（1018 行，基于同一桥头）与本批的改动副本（1008 行）改的是
   不同区域（工具链卡片区 vs 审批卡区），预计无文本冲突，但**不要
   直接叠 staged 副本**——合并时应在完整检出上对桥头依次应用两份
   patch（先 iOS 卡片、后本批，或反之），再跑全套单测。
   OfficeStudio 只有本批改动，无合并问题。
3. **提示行短暂滞后。** 设置页改开关后、工作区尚未点 Run / 导出前，
   工作区的 `full-auth-notice` 仍显示旧状态（各实例的 ref 只在挂载与
   决策时同步）；下一次执行决策时 `isEnabledNow()` 会把内存状态同步
   为存储值，提示行随之更新。决策本身永不滞后（每次都重读存储），
   只是提示行最多滞后到下一次执行。
4. **审计只在本地，无服务端备份。** 见 §7 断点 3。`clearAuditLog`
   已实现但未在组件里放按钮——清记录目前只能走代码；是否给用户
   一个“清除记录”入口，待设置页落地时定。
5. **`rememberedProjects` 的跳过不写审计。** 只有完全授权的跳过写
   记录；审批卡上“仅在此项目始终允许”的跳过沿用旧行为、不留痕。
   若 Noah 要求所有跳过都留痕，须另做（两处 `doRequest` 调用点各
   加一行 `recordSkip`，但 `detail` 与 `via` 的语义要另定）。
6. **开关没有二次确认。** 勾选即开启（只显示风险提示，不再弹确认框）。
   若 Noah 认为开启这样一个高风险开关应再确认一次，须在
   `FullAuthorizationToggle` 里加一层确认——本批按任务书“复选框 +
   说明文字”交付，未加。

## 附录 A. 补丁文本（与 patches/ 下两份文件逐字节一致）

### A.1 coding-workspace-full-authorization.patch

```diff
diff --git a/webui/src/components/marguerite/CodingWorkspace.vue b/webui/src/components/marguerite/CodingWorkspace.vue
index fd87971..73a6959 100644
--- a/webui/src/components/marguerite/CodingWorkspace.vue
+++ b/webui/src/components/marguerite/CodingWorkspace.vue
@@ -187,6 +187,7 @@
             ✓ Test
           </button>
         </div>
+        <p v-if="fullAuthEnabled" class="coding__full-auth-note" data-testid="full-auth-notice" role="status">完全授权已开启：Run / Test 不再弹出审批卡，直接执行；每次执行都会记入本地审批记录。</p>
         <dl class="coding__run-meta">
           <div>
             <dt>Active target</dt>
@@ -269,6 +270,7 @@
 <script setup lang="ts">
 import { computed, onMounted, ref } from 'vue'
 import { applyProbeToTargets, probeToolchains } from '../../composables/useToolchainProbe'
+import { useFullAuthorization } from '../../composables/useFullAuthorization'
 
 /* ── Types ─────────────────────────────────────────────────────── */
 
@@ -512,6 +514,18 @@ const lastRequest = ref<string | null>(null)
 const terminalOpen = ref(false)
 const buildDetailsOpen = ref(false)
 const pendingAction = ref<{ kind: 'run' | 'test' } | null>(null)
+
+/* Full authorization (ref #9 extension): an explicit user opt-in that
+ * skips the approval card for Run / Test. Default off; the decision
+ * point re-reads storage (isEnabledNow), so flipping the switch in
+ * Settings takes effect without remounting. Every skip is written to
+ * the local audit log via recordSkip(). The backend approval chain
+ * (approval_decide) is untouched — this only stops the card popping.
+ * 注意：模板里必须用顶层 fullAuthEnabled，不要写 fullAuth.enabled——
+ * 嵌在普通对象里的 ref 在模板中不会自动解包，会恒为真，提示行将
+ * 永远显示（2026-11-30 harness 首跑 4 个测试因此失败，已修）。 */
+const fullAuth = useFullAuthorization()
+const fullAuthEnabled = fullAuth.enabled
 const rememberAlways = ref(false)
 const rememberedProjects = ref<Set<string>>(new Set())
 const capsuleVisible = ref(false)
@@ -587,6 +601,11 @@ function requestTest(): void {
 }
 
 function requestAction(kind: 'run' | 'test'): void {
+  if (fullAuth.isEnabledNow()) {
+    fullAuth.recordSkip({ action: kind, surface: 'coding', detail: currentProjectId.value })
+    doRequest(kind)
+    return
+  }
   if (rememberedProjects.value.has(currentProjectId.value)) {
     doRequest(kind)
     return
@@ -719,6 +738,9 @@ defineExpose({
   approvePending,
   denyPending,
   revokeRemembered,
+  setFullAuthorization: fullAuth.setEnabled,
+  fullAuthorizationEnabled: fullAuth.enabled,
+  fullAuthorizationAuditLog: fullAuth.auditLog,
   dismissCapsule,
   reprobeToolchain,
   probing,
@@ -959,6 +981,7 @@ defineExpose({
 }
 .coding__run-note { color: var(--slate-400); font-size: 11px; margin: 8px 0; }
 .coding__run-actions { display: flex; gap: 6px; }
+.coding__full-auth-note { color: var(--amber, #b45309); font-size: 11px; margin: 8px 0 0; line-height: 1.6; }
 .coding__btn {
   background: var(--slate-800);
   color: var(--slate-200);
```

### A.2 office-studio-full-authorization.patch

```diff
diff --git a/webui/src/components/marguerite/OfficeStudio.vue b/webui/src/components/marguerite/OfficeStudio.vue
index 4de8cf2..335b53e 100644
--- a/webui/src/components/marguerite/OfficeStudio.vue
+++ b/webui/src/components/marguerite/OfficeStudio.vue
@@ -214,6 +214,7 @@
           Export .pptx — via office pack
         </button>
       </div>
+      <p v-if="fullAuthEnabled" class="office__full-auth-note" data-testid="full-auth-notice" role="status">完全授权已开启：.docx / .pptx 导出不再弹出确认卡，直接执行；每次导出都会记入本地审批记录。</p>
       <p v-if="exportNote" class="office__export-note" data-testid="export-note" role="status">{{ exportNote }}</p>
     </footer>
 
@@ -274,6 +275,7 @@
 <script setup lang="ts">
 import { computed, onUnmounted, ref } from 'vue'
 import { useCapabilityPacks } from '@/capabilities/packs/store'
+import { useFullAuthorization } from '../../composables/useFullAuthorization'
 
 /* ── Types ─────────────────────────────────────────────────────── */
 
@@ -420,6 +422,19 @@ export interface OfficeDelivery {
 
 const deliveries = ref<OfficeDelivery[]>([])
 const pendingPack = ref<'docx' | 'pptx' | null>(null)
+
+/* Full authorization (ref #9 extension): an explicit user opt-in that
+ * skips the approval card for .docx / .pptx export. Default off; the
+ * decision point re-reads storage (isEnabledNow), so flipping the
+ * switch in Settings takes effect without remounting. Every skip is
+ * written to the local audit log via recordSkip(). The backend approval
+ * chain (approval_decide) is untouched — this only stops the card
+ * popping. .md / .html stay direct as before (they never had a card).
+ * 注意：模板里必须用顶层 fullAuthEnabled，不要写 fullAuth.enabled——
+ * 嵌在普通对象里的 ref 在模板中不会自动解包，会恒为真，提示行将
+ * 永远显示（2026-11-30 harness 首跑 4 个测试因此失败，已修）。 */
+const fullAuth = useFullAuthorization()
+const fullAuthEnabled = fullAuth.enabled
 let deliveryCounter = 0
 
 /** One-sentence office status (ref #2, level 1). */
@@ -713,6 +728,15 @@ function downloadFromUrl(url: string, filename: string): void {
  *  ran the pack at once. */
 function exportOfficePack(format: OfficePackFormat): void {
   if (exportBusy.value) return
+  if (fullAuth.isEnabledNow()) {
+    fullAuth.recordSkip({
+      action: format === 'docx' ? 'export-docx' : 'export-pptx',
+      surface: 'office',
+      detail: `${docType.value} · .${format}`,
+    })
+    void doExportOfficePack(format)
+    return
+  }
   pendingPack.value = format
 }
 
@@ -840,6 +864,9 @@ defineExpose({
   exportBusy,
   approvePack,
   denyPack,
+  setFullAuthorization: fullAuth.setEnabled,
+  fullAuthorizationEnabled: fullAuth.enabled,
+  fullAuthorizationAuditLog: fullAuth.auditLog,
   dismissDelivery,
   redownload,
   pendingPack,
@@ -998,6 +1025,7 @@ defineExpose({
 .office__export { border-top: 1px solid var(--line); padding-top: 16px; }
 .office__export-group { display: flex; gap: 10px; flex-wrap: wrap; }
 .office__export-note { margin-top: 10px; color: var(--ink-soft); font-style: italic; }
+.office__full-auth-note { margin-top: 10px; color: var(--amber, #b45309); font-size: 12px; }
 
 /* Approval card (ref #9): shield + title + explanation; "Allow once"
    (ink-blue, first) vs "Decline" (ghost). */
```
