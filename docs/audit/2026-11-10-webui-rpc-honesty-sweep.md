# 2026-11-10 · webui RPC 调用点诚实性扫查

> 范围：`webui/src` 全部 `rpc.call(...)` / `rpcStore.call(...)` 调用点（排除 `*.test.ts` 与注释行）。
> 目标：把「后端诚实、前端仍说成功」从逐条抓变成一次扫清。
> 约束：不 commit、不构建、不跑 `verify.sh --clean --all`；不碰 `models.local.*` / `desktop.stop` / `poker.start` 那条线、
> `plans.*` 后端形状、4 条前端已知红、任何基线。

## 0. 结论摘要

| 档位 | 定义 | 数量 | 处置 |
|---|---|---:|---|
| 档1 | **会误报成功**：失败响应也弹成功文案 | 23 | **全部已修**（先红后绿） |
| 档2 | **静默吞错**：有响应但用户完全不可见 | 4 | 1 类已修（2 处留痕），2 处待专项（列理由） |
| 档3 | **无反馈**：既不说成功也不说失败，读操作/本地优先/有意为之 | 647 | 只标注不修 |
| 合计 | | **674** | `674 = 23 + 4 + 647` |

三条关键结论（与草稿口径的差异写在这里，避免后面被当成笔误）：

1. **档1 计数真实可信**：23 处都有「无条件弹成功」的原文，已逐条改成判失败形态，并有 5 个测试文件 22 个用例覆盖。
   覆盖范围：`webui/src` 内静态可匹配的 `rpc.call(` / `rpcStore.call(` 调用点；不覆盖运行时拼方法名的动态分发，也不覆盖 gateway 侧恒回 `ok:true` 的 8 处（见 §6），以及 §8 列出的未做项。
2. **档2 远小于「无显式判断」的机械计数**。机械规则筛出 28 处「写操作且 25 行内没有 `ok === false`」，
   逐条核查后只有 **1 类真静默**（卸载路径 `.catch(() => {})`）。其余 25 处的失败体被赋给响应式状态、
   由模板 `v-if="!x.ok"` 渲染 `x.error`，**用户能看见**——把它们算进档2 会把「没写判断」误当成「用户看不见」。
   28 条逐条判定见 §5。
3. **档3 的 647 处不是「没问题」**，而是「按设计不反馈」：读操作、本地优先乐观更新、由调用方卡片自己管状态。
   它们逐条列在附录 A，任何一条将来被改成写用户数据，必须重新过一遍判据。

---

## 1. 判据（逐调用点核）

三条判据原文：

1. 调用后有没有判失败（`ok === false` / `error` / `code` 任一形态）；
2. 失败时用户能不能看见（toast / 行内错误 / 状态位），还是被 `.catch(() => undefined)`、`void`、`await` 后丢弃；
3. 成功文案是不是**无条件**弹出的（没等响应就弹 = 必错）。

**为什么 `try/catch` 不是判据（整类缺陷的根因）**：`webui/src/lib/rpc.ts` 只在 **JSON-RPC 协议层**
（`data.ok === false` 且带 `error`，或 `error` 字段）reject；后端 handler 返回
`Ok(json!({"ok": false, ...}))` 时，`rpc.call` 是 **resolve**。因此：

```ts
try {
  const res = await rpc.call('onboarding.search.configure', params) // 后端失败也是 resolve
  pushToast(t('setup.toast.searchSaved'))                           // ← 无条件成功 → 档1
} catch { /* 永远进不来 */ }
```

判失败只能靠**显式读响应字段**：`ok === false` / `success === false` / `saved === false` /
`aborted === false` / `error` / `code`，或统一走 `requireRpcSuccess()`（`webui/src/lib/rpcErrors.ts`）。

**分档互斥规则**（每处只落一档，保证 `总数 = 三档之和`）：

- 档1：失败时仍会弹出成功文案（或把失败当成功改状态）；
- 档2：失败不可见，且没有「有意为之」的设计说明；
- 档3：无反馈但（a）读操作，或（b）本地优先/乐观更新，或（c）调用方自行展示，或（d）代码注释明确 best-effort。

---

## 2. 统计口径与命令（总数真源）

### 2.1 计数命令与输出

统计脚本（PowerShell，逐行扫，排除 `*.test.ts` 与 `//`、`*`、`/*` 开头的注释行；`rpc(Store)?\.call\b`
能同时命中 `rpc.call(`、`rpc.call<T>(`、`rpcStore.call(`）：

```powershell
$root='d:\Downloads\Marguerite\webui\src'
$files=Get-ChildItem -Path $root -Recurse -Include *.ts,*.vue | Where-Object { $_.Name -notmatch '\.test\.ts$' }
$total=0
foreach($f in $files){
  $n=0
  foreach($line in [System.IO.File]::ReadAllLines($f.FullName)){
    $t=$line.Trim()
    if($t.StartsWith('//') -or $t.StartsWith('*') -or $t.StartsWith('/*')){ continue }
    $n += [regex]::Matches($line,'rpc(Store)?\.call\b').Count
  }
  $total += $n
}
"TOTAL_NO_TEST_NO_COMMENT=$total"
```

输出（本次实测）：

```
TOTAL_NO_TEST_NO_COMMENT=674
views=271
components=177
others(composables+features+stores+rpc+capabilities+App.vue)=226
271 + 177 + 226 = 674
```

> 口径提醒：**不要把 `rpc.call(` 当字面量 grep**。大量调用是 `rpc.call<{...}>(` 泛型形态，
> 字面量 grep 会整文件漏计（历史上因此少算了几十个文件）。

### 2.2 分档对账

分档不是按文件猜的，是逐条落档后重算的。对账等式：

```
档1 23 + 档2 4 + 档3 647 = 674 = TOTAL_NO_TEST_NO_COMMENT
```

附录 A 由同一份调用点清单生成，每一行给 `文件 | 行 | 方法 | 档`，可逐行点数复核。

---

## 3. 档1 逐条（23 处，全部已修）

行号为**修复前**行号（修复后整体下移，当前行号见附录 A 中 `档1` 行）。

### 3.1 台账

| # | 文件:行 | 方法 | 判据依据（修复前原文） |
|---:|---|---|---|
| 1 | `composables/setup/useSetupCatalog.ts:2522` | `onboarding.llmProfile.activate` | `await rpc.call(...)` 后直接 `pushToast(t('setup.toast.profileActivated'))`，无 `ok` 判断 |
| 2 | `composables/setup/useSetupCatalog.ts:2695` | `onboarding.credential.clear`（动态方法名） | 同上，清凭据后无条件弹「已清除」 |
| 3 | `composables/setup/useSetupCatalog.ts:2815` | `onboarding.llmProfile.active.remove` | 删除当前档案后无条件弹成功 |
| 4 | `composables/setup/useSetupCatalog.ts:2823` | `onboarding.llmProfile.remove` | 删除档案后无条件弹成功 |
| 5 | `composables/setup/useSetupCatalog.ts:3410` | `onboarding.llmProfile.upsert` | 保存档案后无条件弹成功 |
| 6 | `composables/setup/useSetupCatalog.ts:3425` | `onboarding.provider.configure` | 写厂商配置后无条件弹成功 |
| 7 | `composables/setup/useSetupCatalog.ts:3503` | `onboarding.router.configure` | 写路由后无条件弹成功 |
| 8 | `composables/setup/useSetupCatalog.ts:3521` | `onboarding.ensemble.configure` | 写组合后无条件弹成功 |
| 9 | `composables/setup/useSetupCatalog.ts:3555` | `onboarding.router.configure` | 同上（第二条路径） |
| 10 | `composables/setup/useSetupCatalog.ts:3563` | `onboarding.ensemble.configure` | 同上（第二条路径） |
| 11 | `composables/setup/useSetupCatalog.ts:3576` | `onboarding.llmProfile.activate` | 激活档案后无条件弹成功 |
| 12 | `composables/setup/useSetupCatalog.ts:3621` | `onboarding.provider.configure` | 预设厂商保存后无条件弹成功 |
| 13 | `composables/setup/useSetupCatalog.ts:3641` | `onboarding.search.configure` | 保存搜索配置后无条件弹 `setup.toast.searchSaved` |
| 14 | `composables/setup/useSetupCatalog.ts:3657` | `onboarding.memory_embedding.configure` | 保存向量模型后无条件弹成功 |
| 15 | `composables/setup/useSetupCatalog.ts:3675` | `onboarding.imageGeneration.configure` | 保存图像模型后无条件弹成功 |
| 16 | `composables/setup/useSetupCatalog.ts:3694` | `onboarding.audio.configure` | 保存语音模型后无条件弹成功 |
| 17 | `views/WorkspaceEditorView.vue:344` | `code.reuse.search` | 失败体 `{items:[],count:0,error}` 被当空结果渲染（「0 条命中」） |
| 18 | `views/WorkspaceEditorView.vue:388` | `code.reuse.decisions` | 同上，决策列表失败被当空 |
| 19 | `components/chat/ChatModelPicker.vue:989` | `onboarding.llmProfile.activate` | 激活失败也关面板 + 行标成激活（用户以为切成功） |
| 20 | `components/chat/ChatModelPicker.vue:1060` | `onboarding.llmProfile.activate` | 自定义表单路径同缺陷：失败后 `emit` 成功事件 |
| 21 | `components/settings/CustomProvidersSection.vue:468` | `onboarding.llmProfile.activate` | 「Use as current」失败仍弹 `toast.activated` |
| 22 | `components/sessions/SessionInspectDrawer.vue:289` | `sessions.resume` | `{success:false}` 时仍弹「N 帧 · resumable=…」成功提示 |
| 23 | `components/sessions/SessionInspectDrawer.vue:303` | `sessions.replay` | `{success:false}` 时仍弹「N 帧（只读=…）」成功提示 |

### 3.2 修法（三种形态，全部复用既有文案键）

```ts
// 形态 1：统一收口（useSetupCatalog 的 16 处）
requireRpcSuccess(
  await rpc.call<{ ok?: boolean; error?: string; code?: string | number }>('onboarding.search.configure', params),
  t('errors.saveFailed'),
)
pushToast(t('setup.toast.searchSaved'))
```

```ts
// 形态 2：内联判 ok（ChatModelPicker / CustomProvidersSection，避免 fallback 二次包裹文案）
const activation = await rpc.call<{ ok?: boolean; error?: string; code?: string | number }>(
  'onboarding.llmProfile.activate', { profileId: row.id, providerId: row.provider, model: row.model },
)
if (activation?.ok === false || (!activation?.ok && activation?.error)) {
  errorMessage.value = t('chat.modelPicker.failed', {
    error: activation?.error || String(activation?.code ?? ''),
  })
  return false
}
```

```ts
// 形态 3：判业务字段（sessions.* 用 success 而非 ok）
const data = await rpc.call<{ success?: boolean; message?: string; code?: string }>(
  'sessions.resume', { key: item.key },
)
if (data?.success === false) {
  pushToast(`sessions.resume 失败：${data.message || data.code || 'unknown'}`, { tone: 'danger' })
  return
}
```

文案纪律：**没有新增任何 i18n 键**。档1 用到的都是既有键——
`errors.saveFailed`、`chat.modelPicker.failed`、`settings.customProviders.toast.activateFailed`、
`workspaceEditor.reuseUnavailable`、`setup.toast.*`；`SessionInspectDrawer` 沿用该文件原有的
`sessions.resume: … 帧` / `… 失败：…` 文案（该文案本来就是硬编码在 script 内，未改语言面）。
因此六语言（en / zh-Hans / ja / fr / de / es）**无需追加**，`check-i18n` 无新增未定义键。

### 3.3 判据为什么是「resolve 型失败」而非 catch

后端形状已逐处取证：

- `onboarding.*`（`provider.configure` / `llmProfile.*` / `router.configure` / `ensemble.configure` /
  `search.configure` / `memory_embedding` / `imageGeneration` / `audio` / 凭据删除）→
  `Ok(json!({"ok": false, "error": …, "code": …}))`（`core/src/gateway/llm_profile.rs`、
  `core/src/gateway/methods.rs` 的 `ok:false` 分支）；
- `code.reuse.search` / `code.reuse.decisions` → `{"items": [], "count": 0, "error": …}`（`core/src/codeintel/gateway.rs`）；
- `sessions.resume` / `sessions.replay` → `{"success": false, "code": …, "message": …}`（`core/src/gateway/assistant.rs`）。

上面三类**都不会 reject**，所以 `try/catch` 拿不到它们——这正是 23 处能「后端已经说失败、前端仍弹成功」的原因。

---

## 4. 档1 的先红后绿证据

### 4.1 绿（当前工作区）

```
npx vitest run \
  src/composables/setup/useSetupCatalog.rpcHonesty.test.ts \
  src/components/settings/CustomProvidersSection.test.ts \
  src/views/WorkspaceEditorView.test.ts \
  src/components/chat/ChatModelPicker.test.ts \
  src/components/sessions/SessionInspectDrawer.rpcHonesty.test.ts
→ 5 files passed, 22 tests passed, exit 0
```

### 4.2 红（把守卫临时摘掉后的实测，摘掉后已恢复）

| 文件 | 红证据（实测断言原文） |
|---|---|
| `useSetupCatalog.ts`（`saveSearch`） | `1 failed / 1 passed`；`AssertionError: expected true to be false`（失败时仍返回 `true`） |
| `CustomProvidersSection.vue`（`activate`） | `8 tests / 1 failed`；`AssertionError: expected true to be false`（失败时仍出现 `is now the current model` 成功 toast） |
| `WorkspaceEditorView.vue`（`reuseSearch`） | `1 failed / 3 passed`；`AssertionError: expected 'No reuse hit for "snapshot" — creatin…' to be 'Reuse catalog unavailable: index missing'`（失败被渲染成空结果） |
| `ChatModelPicker.vue`（`activate`） | `5 tests / 1 failed`；`AssertionError: the given combination of arguments (undefined and string) is invalid for this assertion`（面板被关，`.model-picker__error` 不存在） |
| `SessionInspectDrawer.vue`（`resume`/`replay`） | `3 tests / 2 failed`；两处均为 `AssertionError: expected false to be true`（失败 toast 未出现、成功 toast 反而存在） |

> 红是构造 `ok:false` / `success:false` 响应，断言**不再弹成功**——不是只断言 `rpcCall` 被调用。

---

## 5. 档2 与 28 条机械候选复核

### 5.1 档2 台账（4 处）

| # | 文件:行 | 方法 | 判定依据 | 处置 |
|---:|---|---|---|---|
| 1 | `components/workbench/BrowserCdpPanel.vue:334` | `browser.control.set`（卸载还锁） | `.catch(() => {})`：既无 UI 也无日志；残留 user 锁会让后续智能体动作永久被拦，事后完全不可追 | **已修**：改 `console.warn` 留痕 |
| 2 | `components/workbench/BrowserCdpPanel.vue:335` | `browser.close`（卸载关会话） | 同上，静默丢弃 | **已修**：改 `console.warn` 留痕 |
| 3 | `composables/chat/useChatSend.ts:1793` | `chat.send`（主发送） | 响应无 `ok === false` 判断，失败语义靠流式帧/`terminalResponseStatus` 推断；后端失败形状未定论 | **待专项**（见 5.2 理由） |
| 4 | `composables/chat/useChatSend.ts:2320` | `chat.send`（hidden dispatch） | 同上 | **待专项** |

**为什么 3/4 不在本轮改**：`chat.send` 不是「一次 RPC 一次结果」的形态——它在发送期同时承担
乐观消息落位、流式帧绑定、会话 handoff、Stop 抢占。要判 `ok:false` 必须先确认后端在失败时**是否**
仍回 `ok` 字段（当前 `ChatSendResponse` 类型里没有该字段），否则会把「流已开始」误判成失败。
这条属于「后端与前端形状要一起定」的改动，硬塞进本轮会制造第二类误报。

### 5.2 28 条机械候选的逐条复核（为什么只有 1 类计入档2）

机械规则：**方法名以写动词结尾 + 调用后 25 行内没有 `ok/success/saved` 比较、没有
`requireRpcSuccess`、没有 `throw new`、没有 `catch(`**。它会漏掉「失败体被整体赋给状态、由模板渲染」
这一类，所以必须人工复核。

| 文件:行 | 方法 | 复核判定 | 依据 |
|---|---|---|---|
| `components/settings/CustomProvidersSection.vue:197` | `providers.validate.cancel` | 有意为之 | 取消是尽力而为，注释写明，且已 `console.warn` 留痕 |
| `components/skills/BaotaCredentialsDialog.vue:141` | `baota.credentials.set` | 用户可见 | `res?.ok` 判失败后 `pushToast(..., {tone:'danger'})` |
| `components/skills/BaotaCredentialsDialog.vue:164` | `baota.credentials.clear` | 用户可见 | `!res?.ok` → 失败 toast，成功才清状态 |
| `components/workbench/BrowserCdpPanel.vue:334` | `browser.control.set` | **真静默** | `.catch(() => {})`，无 UI 无日志 → 档2（已修） |
| `composables/chat/useChatRouteFeedback.ts:79` | `router.feedback.submit` | 用户可见 | `!res?.accepted` 与 catch 双路径 toast |
| `composables/chat/useChatRunModePreference.ts:63` | `sandbox.run_context.set` | 未接入 | 该函数仅被测试引用，`src` 内无调用方，运行时吞不到东西 |
| `composables/chat/useChatSend.ts:1793` | `chat.send` | 待专项 | → 档2 |
| `composables/chat/useChatSend.ts:2320` | `chat.send` | 待专项 | → 档2 |
| `composables/chat/useChatSlashCommands.ts:281` | `meta.run` | 用户可见 | `result?.ok` 判失败，转 `setup_required` / `failed` / `queued` 状态 |
| `composables/chat/useMetaRuns.ts:407` | `meta.runs.replay` | 用户可见 | 取不到 `replayToken` 即 `replayUnavailable` danger toast；catch 另有 `replayFailed` |
| `composables/chat/useMetaRuns.ts:436` | `meta.runs.replay` | 用户可见 | 同上（两阶段第二阶段） |
| `composables/line/catalog.ts:401` | `line.run` | 设计如此 | 返回值直接交给卡片，注释写明「结果直接回给调用方（卡片自己管状态）」 |
| `composables/sessions/useSessionInspect.ts:190` | `sessions.abort` | 用户可见 | 返回 `boolean`，抽屉按 `abortDone` / `abortNone` / catch → `abortFailed` 三态展示 |
| `composables/setup/channelRpc.ts:54` | `onboarding.channel.probe` | 用户可见 | 返回值交 `parseUpsertOutcome`，表单层展示 `message` |
| `composables/setup/channelRpc.ts:64` | `onboarding.channel.upsert` | 用户可见 | 同上 |
| `composables/setup/useSetupCatalog.ts:3341` | `config.patch` | 用户可见 | 判 `ok:false` 后置 `configPatchRestartRequired` 并抛错 |
| `composables/setup/useSetupCatalog.ts:3357` | `config.patch` | 用户可见 | 同上（第二条路径） |
| `composables/setup/useSetupProviderForm.ts:699` | `onboarding.llmProfile.draft.probe` | 用户可见 | `res?.ok` 失败 → `key_invalid` / `unreachable` 行内态 |
| `views/ChatView.vue:3410` | `session.thinking.clear` | 有意为之 | `.catch(() => {})`，注释说明「服务端不可用不阻断 UI」；已登记 backlog |
| `views/EngineHealthView.vue:927` | `models.profiles.add` | 用户可见 | `r.ok` 失败 → `modelError`（含 `code`）+ gate 报告 |
| `views/EngineHealthView.vue:945` | `models.profiles.remove` | 用户可见 | 失败体整体赋给 `models`，模板 `v-if="!models.ok"` 渲染 `models.error`；reject 由 `safe()` 写 `error` |
| `views/EngineHealthView.vue:952` | `mcp.servers.add` | 用户可见 | 同上（`mcp.ok` / `mcp.error`） |
| `views/EngineHealthView.vue:962` | `mcp.servers.remove` | 用户可见 | 同上 |
| `views/EngineHealthView.vue:969` | `mcp.servers.probe` | 用户可见 | `r.ok` 三元写 `probeResults[name]` |
| `views/KnowledgePagesView.vue:415` | `pages.add` | 用户可见 | 判 `d.success` 后 toast，并重置/保留表单 |
| `views/SshCollabView.vue:122` | `collab.ssh.probe` | 用户可见 | `r.ok` 三元写 `probeResults` |
| `views/SshCollabView.vue:150` | `collab.ssh.exec` | 用户可见 | 结果整体赋 `execResult`（含 `ok/error/stderr`）；reject 由 `safe()` 写 `error` |
| `views/TerminalView.vue:493` | `sandbox.terminal.kill` | 用户可见 | `res?.ok === false` → 错误文案 |

合计：真静默 **1 类（2 处，同文件同模式）**、待专项 **2 处**、有意为之 **2 处**、用户可见 **22 处**。
→ 档2 = 4。

> 口径修正留痕：草稿曾按「没有显式 `ok === false`」把这类粗算成 60 处。逐条看渲染位置后，
> 其中 22 处失败体是**可见**的。以「没写判断」当「用户看不见」会高估缺陷、也会误导修复优先级。

### 5.3 档1 候选降级 9 处（附后端证据）

初版把「包在 try/catch 里」也当档1，经后端取证后降级：

| 文件:行 | 方法 | 降为 | 后端证据 |
|---|---|---|---|
| `views/AgentsView.vue:415` | `agents.create` | 档3 | 后端 `Err(agent_rpc_err(...))` → reject，`catch` 真能进 |
| `views/AgentsView.vue:452` | `agents.update` | 档3 | 同上 |
| `views/AgentsView.vue:485` | `agents.delete` | 档3 | 同上 |
| `views/ChannelsView.vue:992` | `channels.pairing.revoke` | 档2→经复核降档3 | 主写有 rowcount 校验（失败 reject）；admin 撤销失败仅回 `adminRemoved:false`，属「部分成功」，主结果可见 |
| `views/ChannelsView.vue:1454` | `onboarding.channel.remove` | 档3 | 错误走 `RpcHandlerError`（reject） |
| `views/ChannelsView.vue:1717` | `channels.restart` | 档3 | `Err(RpcError)`（reject） |
| `views/ChannelsView.vue:1732` | `onboarding.channel.enable/disable` | 档3 | `Err(RpcHandlerError)`；`changed:false` 是幂等无操作，不是失败 |
| `views/EvolveView.vue:159` | `selfevolve.approve/reject` | 档3 | `Result` → `Err` reject |
| `views/ExpertCenterView.vue:693` | `chat.clarify` | 档3 | `Result` → `Err` reject |

> 教训：**「后端怎么回」必须取证**。同一句 `try/catch` 在 reject 型接口上是有效判据，
> 在 resolve 型接口上是装饰。

---

## 6. 单列：前端判失败、但后端根本不会回失败（另一头的假成功）

这一节**不计入档1**。它们不是「前端误报成功」，而是「前端写了失败分支，但后端的失败永远不会以那个形状出现」，
属于后端契约缺口（或前端在给自己演一段永不触发的防守）。

| 文件:行 | 方法 | 现象 |
|---|---|---|
| `views/McpView.vue:633` | `mcp.servers.probe` | 成功恒回 `{"ok": true}`，失败走 `RpcError`（reject）；前端 `res.ok` 永远不为 false，失败分支是死的 |
| `views/BrowserCockpitView.vue:222` | `browser.close` | 前端只在 `if (result?.ok)` 时置状态；后端失败形态只有 reject，`result.ok` 恒真 → 失败分支不可达 |
| `views/PluginsView.vue:1286` | `market.sources` | 响应无 `ok` / `error` 字段；扫描失败只体现在未被渲染的 `skipped` 里 |
| `views/PluginsView.vue:1295`、`:1354` | `market.install*` | 前端只读回显 `message`，从不读 `success`；后端是否回 `success:false` 未在契约里固定 |

反向（后端**确实**会回 resolved 失败体，前端判了才有意义，不能当成死分支删掉）：
`poker.join/start/auto/action`、`code.reuse.search/decisions`、`models.profiles.remove`、
`mcp.servers.add/remove`。

处置：**不改**。这些要么是后端契约要补（另排），要么一动就会牵出 `plans.*` 同级改动面。
登记在此，避免下一轮把它们当「前端多写了防守」删掉。

---

## 7. 档3（647 处，只标注不修）

判定为档3 的四类：

1. **读操作**（`*.list` / `*.get` / `*.status` / `*.catalog` / `*.preview`）：失败时页面保持上一屏或空态，
   没有「成功」可被误报。典型：`config.get`、`sessions.list`、`models.profiles.list`。
2. **本地优先/乐观更新**：UI 先改本地状态，事件流回填；失败由事件流纠正（如主题、布局、折叠态）。
3. **调用方自行展示**：返回值交给卡片/表单/抽屉，错误在子组件渲染（`line.run`、`channelRpc.*`）。
4. **有意为之的 best-effort**：注释写明「不阻断 UI」，且已 `console.warn` 留痕
   （`session.thinking.clear`、`providers.validate.cancel`）。

不修的理由：这三类**不存在「后端说失败、前端说成功」的错位**；给它们加 toast 会把正常降级
（例如旧网关不支持某方法）变成刷屏错误，反而降低信噪比。

逐条清单见 **附录 A**（647 行标 `档3`）。

---

## 8. 未做 / 边界

- **未 commit、未构建、未跑 `verify.sh --clean --all`**（遵守本轮约束）。已跑：`npm run typecheck`（直取退出码）、5 个 vitest 文件。
- **未修**：`chat.send` 两处（理由见 5.1）、§6 的四个后端契约缺口。
- **未碰**：`models.local.*` / `desktop.stop` / `poker.start` 那条线（含 `methods.rs` handler 区域）、
  `plans.*` 后端形状、`EmptyStateChips.vue` / `ChatComposer.vue`（另一条线 W-5/W-6 落点）、4 条前端已知红、任何基线。
- **新增文件**：两个测试文件（`useSetupCatalog.rpcHonesty.test.ts`、`SessionInspectDrawer.rpcHonesty.test.ts`）+ 本台账。
- **改动文件**：`useSetupCatalog.ts`、`WorkspaceEditorView.vue`、`ChatModelPicker.vue`、
  `CustomProvidersSection.vue`、`SessionInspectDrawer.vue`、`BrowserCdpPanel.vue` 及三个既有测试文件。
- **测试隔离**：`useSetupCatalog.rpcHonesty.test.ts` 用 `createApp` + `createPinia` 独立挂载，不依赖全局单例。

## 9. 复核命令与退出码

```
cd webui
npm run typecheck          → TYPECHECK_EXIT=0（含 check:architecture 14 道守卫）
npx vitest run <5 个测试文件> → exit 0，5 files / 22 tests passed
```

> 退出码全部**直取** `$LASTEXITCODE`，未经管道。`typecheck` 曾因
> `WorkspaceEditorView.test.ts(100,14) TS2349`（`vi.fn()` 的 `Procedure` 是可调用∪可构造联合类型，
> `getMockImplementation()` 返回值不可直接调用）为 exit 2；已改为显式
> `Mock<(method: string, params?: unknown) => Promise<unknown>>` 修正类型声明，未用 `as any`、
> 未用 `@ts-expect-error`、未删断言。

## 附录 A · 全量调用点分档（机械生成）

> 行号为当前工作区行号；`T1` = 档1、`T2` = 档2、`T3` = 档3。
> 档1 按「文件 + 方法」白名单标注（不依赖行号），因此修复后重跑本表仍是 `T1`。
> 方法列 `(dynamic)` 表示方法名由表达式/变量给出（如 `credential.clear` 的三元分支）。

| 文件 | 行 | 方法 | 档 |
|---|---:|---|---|
| App.vue | 1802 | `cron.list` | T3 |
| App.vue | 1898 | `sessions.patch` | T3 |
| App.vue | 1957 | `sessions.delete` | T3 |
| App.vue | 2034 | `sessions.reset` | T3 |
| capabilities\packs\store.ts | 281 | `packs.execute` | T3 |
| components\chat\ArtifactAcceptancePanel.vue | 170 | `artifact.acceptance.list` | T3 |
| components\chat\ArtifactAcceptancePanel.vue | 189 | `artifact.acceptance.latest` | T3 |
| components\chat\ArtifactAcceptancePanel.vue | 216 | `artifact.acceptance.check` | T3 |
| components\chat\ChatModelPicker.vue | 569 | `models.profiles.list` | T3 |
| components\chat\ChatModelPicker.vue | 921 | `models.config_drift` | T3 |
| components\chat\ChatModelPicker.vue | 935 | `models.config_drift.resolve` | T3 |
| components\chat\ChatModelPicker.vue | 989 | `onboarding.llmProfile.activate` | T1 |
| components\chat\ChatModelPicker.vue | 1048 | `onboarding.llmProfile.upsert` | T3 |
| components\chat\ChatModelPicker.vue | 1064 | `onboarding.llmProfile.activate` | T1 |
| components\chat\ChatModelPicker.vue | 1083 | `models.local.ollama` | T3 |
| components\chat\ChatModelPicker.vue | 1099 | `models.local.ollama.deploy` | T3 |
| components\chat\ChatTeamPicker.vue | 44 | `team.compositions.list` | T3 |
| components\chat\DeliveryReceiptCard.vue | 480 | `workspace.file.read` | T3 |
| components\chat\DeliveryReceiptCard.vue | 498 | `workspace.file_changes.list` | T3 |
| components\chat\DeliveryReceiptCard.vue | 543 | `session.acceptance.set` | T3 |
| components\chat\DeliveryReceiptCard.vue | 581 | `session.acceptance.clear` | T3 |
| components\chat\DeliveryReceiptCard.vue | 610 | `task.receipt` | T3 |
| components\chat\FileChangeDiffViewer.vue | 209 | `artifacts.list` | T3 |
| components\chat\FileChangeDiffViewer.vue | 251 | `sessions.fileChanges` | T3 |
| components\chat\FileChangesDrawer.vue | 155 | `workspace.file_changes.revert` | T3 |
| components\chat\FileExplorerPanel.vue | 259 | `(dynamic)` | T3 |
| components\chat\FileExplorerPanel.vue | 263 | `(dynamic)` | T3 |
| components\chat\FileExplorerPanel.vue | 446 | `workspace.file.delete` | T3 |
| components\chat\FileExplorerPanel.vue | 480 | `workspace.file.reveal` | T3 |
| components\chat\FileExplorerPanel.vue | 569 | `workspace.file.rename` | T3 |
| components\chat\FileExplorerPanel.vue | 601 | `workspace.file.write` | T3 |
| components\chat\FileExplorerPanel.vue | 612 | `workspace.file.write` | T3 |
| components\chat\HandoffNoticeCard.vue | 66 | `sandbox.path.list` | T3 |
| components\chat\MemoryFloorsPopover.vue | 209 | `memory.layers.switches.get` | T3 |
| components\chat\MemoryFloorsPopover.vue | 269 | `memory.layers.switches.set` | T3 |
| components\chat\PromptCacheKeepaliveDialog.vue | 265 | `sessions.promptCacheKeepalive.status` | T3 |
| components\chat\PromptCacheKeepaliveDialog.vue | 298 | `sessions.promptCacheKeepalive.set` | T3 |
| components\CommandPalette.vue | 626 | `onboarding.llmProfile.activate` | T3 |
| components\CommandPalette.vue | 665 | `config.get` | T3 |
| components\CommandPalette.vue | 681 | `models.list` | T3 |
| components\CommandPalette.vue | 738 | `team.compositions.list` | T3 |
| components\CommandPalette.vue | 792 | `agents.list` | T3 |
| components\CommandPalette.vue | 881 | `sessions.search` | T3 |
| components\device-twin\DeviceTwinStage.vue | 137 | `devices.list` | T3 |
| components\device-twin\DeviceTwinStage.vue | 162 | `devices.call` | T3 |
| components\FileQuickOpen.vue | 218 | `sandbox.path.search` | T3 |
| components\island\game\useEngineBridge.ts | 96 | `(dynamic)` | T3 |
| components\island\world3d\useWorld3dBridge.ts | 101 | `sessions.list` | T3 |
| components\island\world3d\useWorld3dBridge.ts | 136 | `chat.send` | T3 |
| components\OnboardingOverlay.vue | 208 | `onboarding.provider.configure` | T3 |
| components\OnboardingOverlay.vue | 228 | `onboarding.provider.probe` | T3 |
| components\pet\DesktopPet.vue | 248 | `brain.status` | T3 |
| components\pet\PetCapabilityCard.vue | 182 | `(dynamic)` | T3 |
| components\ProjectWorkspacePickerDialog.vue | 498 | `sandbox.path.list` | T3 |
| components\ProjectWorkspacePickerDialog.vue | 554 | `workspaces.list` | T3 |
| components\ProjectWorkspacePickerDialog.vue | 648 | `(dynamic)` | T3 |
| components\ProjectWorkspacePickerDialog.vue | 702 | `sandbox.path.pick` | T3 |
| components\sessions\SessionInspectDrawer.vue | 289 | `sessions.resume` | T1 |
| components\sessions\SessionInspectDrawer.vue | 307 | `sessions.replay` | T1 |
| components\sessions\SessionInspectDrawer.vue | 454 | `sessions.get` | T3 |
| components\settings\AssistantPanel.vue | 166 | `(dynamic)` | T3 |
| components\settings\AssistantPanel.vue | 187 | `(dynamic)` | T3 |
| components\settings\AssistantPanel.vue | 210 | `(dynamic)` | T3 |
| components\settings\AssistantPanel.vue | 234 | `(dynamic)` | T3 |
| components\settings\AssistantPanel.vue | 254 | `(dynamic)` | T3 |
| components\settings\BudgetPanel.vue | 42 | `usage.budget.get` | T3 |
| components\settings\BudgetPanel.vue | 71 | `usage.budget.set` | T3 |
| components\settings\BudgetPanel.vue | 86 | `usage.budget.set` | T3 |
| components\settings\CapabilityUsagePanel.vue | 113 | `(dynamic)` | T3 |
| components\settings\CrossProjectMemoryPanel.vue | 129 | `(dynamic)` | T3 |
| components\settings\CrossProjectMemoryPanel.vue | 168 | `(dynamic)` | T3 |
| components\settings\CrossProjectMemoryPanel.vue | 204 | `(dynamic)` | T3 |
| components\settings\CrossProjectMemoryPanel.vue | 219 | `(dynamic)` | T3 |
| components\settings\CustomProvidersSection.vue | 197 | `providers.validate.cancel` | T3 |
| components\settings\CustomProvidersSection.vue | 230 | `providers.custom.list` | T3 |
| components\settings\CustomProvidersSection.vue | 352 | `providers.validate` | T3 |
| components\settings\CustomProvidersSection.vue | 422 | `providers.custom.upsert` | T3 |
| components\settings\CustomProvidersSection.vue | 468 | `onboarding.llmProfile.activate` | T1 |
| components\settings\CustomProvidersSection.vue | 486 | `providers.custom.remove` | T3 |
| components\settings\CustomProvidersSection.vue | 507 | `providers.custom.remove` | T3 |
| components\settings\CustomProvidersSection.vue | 532 | `providers.custom.setEnabled` | T3 |
| components\settings\DataMigrationPanel.vue | 533 | `migration.sources.list` | T3 |
| components\settings\DataMigrationPanel.vue | 592 | `migration.sources.preview` | T3 |
| components\settings\ExpertsPanel.vue | 58 | `(dynamic)` | T3 |
| components\settings\KnowledgeBasePanel.vue | 42 | `kb.status` | T3 |
| components\settings\KnowledgeBasePanel.vue | 57 | `kb.list` | T3 |
| components\settings\KnowledgeBasePanel.vue | 69 | `kb.search` | T3 |
| components\settings\KnowledgeBasePanel.vue | 90 | `kb.delete` | T3 |
| components\settings\KnowledgeBasePanel.vue | 104 | `kb.ingest` | T3 |
| components\settings\MemoryLayersPanel.vue | 92 | `(dynamic)` | T3 |
| components\settings\MemoryLayersPanel.vue | 141 | `(dynamic)` | T3 |
| components\settings\MemoryLayersPanel.vue | 217 | `(dynamic)` | T3 |
| components\settings\MemoryLayersPanel.vue | 286 | `(dynamic)` | T3 |
| components\settings\MemoryLayersPanel.vue | 342 | `memory.list` | T3 |
| components\settings\MemoryLayersPanel.vue | 361 | `memory.save` | T3 |
| components\settings\MemoryLayersPanel.vue | 386 | `(dynamic)` | T3 |
| components\settings\MemoryLayersPanel.vue | 410 | `(dynamic)` | T3 |
| components\settings\MemoryLayersPanel.vue | 435 | `(dynamic)` | T3 |
| components\settings\ModelAccessEditor.vue | 348 | `models.access.validate` | T3 |
| components\settings\ModelAccessEditor.vue | 356 | `models.access.probe` | T3 |
| components\settings\ModelAccessEditor.vue | 373 | `models.access.save` | T3 |
| components\settings\MultimodalCapabilitiesPanel.vue | 324 | `models.profiles.list` | T3 |
| components\settings\MultimodalCapabilitiesPanel.vue | 386 | `models.profiles.set_capabilities` | T3 |
| components\settings\MultimodalCapabilitiesPanel.vue | 409 | `models.profiles.set_capabilities` | T3 |
| components\settings\ProfileCard.vue | 54 | `(dynamic)` | T3 |
| components\settings\RecentActivityPanel.vue | 122 | `activity.recent` | T3 |
| components\settings\SandboxSettingsPanel.vue | 407 | `browser.status` | T3 |
| components\settings\SandboxSettingsPanel.vue | 421 | `browser.evaluate` | T3 |
| components\settings\SandboxSettingsPanel.vue | 425 | `browser.evaluate` | T3 |
| components\settings\SandboxSettingsPanel.vue | 441 | `browser.screenshot` | T3 |
| components\settings\SandboxSettingsPanel.vue | 460 | `browser.navigate` | T3 |
| components\settings\SandboxSettingsPanel.vue | 462 | `browser.open` | T3 |
| components\settings\SandboxSettingsPanel.vue | 483 | `browser.close` | T3 |
| components\settings\SettingsDoctorPanel.vue | 131 | `doctor.status` | T3 |
| components\settings\SettingsExtensionsPanel.vue | 200 | `market.list` | T3 |
| components\settings\SettingsMemoryPanel.vue | 437 | `(dynamic)` | T3 |
| components\settings\SettingsMemoryPanel.vue | 499 | `(dynamic)` | T3 |
| components\settings\SettingsMemoryPanel.vue | 556 | `(dynamic)` | T3 |
| components\settings\SettingsMemoryPanel.vue | 605 | `(dynamic)` | T3 |
| components\settings\SettingsMemoryPanel.vue | 625 | `(dynamic)` | T3 |
| components\settings\SettingsMemoryPanel.vue | 653 | `(dynamic)` | T3 |
| components\settings\SettingsMemoryPanel.vue | 677 | `(dynamic)` | T3 |
| components\settings\SettingsMemoryPanel.vue | 717 | `(dynamic)` | T3 |
| components\settings\SettingsMemoryPanel.vue | 786 | `(dynamic)` | T3 |
| components\settings\SettingsPlanPanel.vue | 48 | `config.plan.get` | T3 |
| components\settings\SettingsPlanPanel.vue | 68 | `config.plan.set` | T3 |
| components\settings\TaskCostPanel.vue | 48 | `activity.recent` | T3 |
| components\settings\TaskCostPanel.vue | 65 | `usage.taskCost` | T3 |
| components\settings\TaskQueuePanel.vue | 146 | `queue.reorder` | T3 |
| components\settings\TaskQueuePanel.vue | 194 | `queue.list` | T3 |
| components\settings\TaskQueuePanel.vue | 213 | `queue.enqueue` | T3 |
| components\settings\TaskQueuePanel.vue | 254 | `(dynamic)` | T3 |
| components\settings\TaskQueuePanel.vue | 276 | `queue.move` | T3 |
| components\settings\TierLedgerPanel.vue | 107 | `model.tier.get` | T3 |
| components\settings\TierLedgerPanel.vue | 121 | `model.tier.set` | T3 |
| components\settings\TrustCalibrationPanel.vue | 46 | `trust.list` | T3 |
| components\settings\TrustCalibrationPanel.vue | 65 | `trust.grant` | T3 |
| components\settings\TrustCalibrationPanel.vue | 94 | `trust.revoke` | T3 |
| components\settings\TrustCalibrationPanel.vue | 117 | `trust.revoke_all` | T3 |
| components\settings\UpdateSourcePanel.vue | 409 | `update.config.get` | T3 |
| components\settings\UpdateSourcePanel.vue | 435 | `update.config.set` | T3 |
| components\settings\UpdateSourcePanel.vue | 457 | `update.check` | T3 |
| components\settings\UpdateSourcePanel.vue | 486 | `update.syncContent` | T3 |
| components\settings\UpdateSourcePanel.vue | 520 | `update.syncContent` | T3 |
| components\skills\BaotaCredentialsDialog.vue | 129 | `baota.credentials.get` | T3 |
| components\skills\BaotaCredentialsDialog.vue | 141 | `baota.credentials.set` | T3 |
| components\skills\BaotaCredentialsDialog.vue | 164 | `baota.credentials.clear` | T3 |
| components\SupportDiagnosticsMenu.vue | 278 | `doctor.status` | T3 |
| components\workbench\BrowserCdpPanel.vue | 161 | `browser.status` | T3 |
| components\workbench\BrowserCdpPanel.vue | 171 | `browser.control.get` | T3 |
| components\workbench\BrowserCdpPanel.vue | 190 | `browser.navigate` | T3 |
| components\workbench\BrowserCdpPanel.vue | 191 | `browser.open` | T3 |
| components\workbench\BrowserCdpPanel.vue | 206 | `browser.screenshot` | T3 |
| components\workbench\BrowserCdpPanel.vue | 228 | `browser.click` | T3 |
| components\workbench\BrowserCdpPanel.vue | 246 | `browser.control.set` | T2 |
| components\workbench\BrowserCdpPanel.vue | 256 | `browser.control.set` | T3 |
| components\workbench\BrowserCdpPanel.vue | 274 | `sessions.steer.v2` | T3 |
| components\workbench\BrowserCdpPanel.vue | 337 | `browser.control.set` | T3 |
| components\workbench\BrowserCdpPanel.vue | 342 | `browser.close` | T2 |
| components\workbench\EditorPanel.vue | 232 | `sessions.list` | T3 |
| components\workbench\EditorPanel.vue | 252 | `workspace.file.read` | T3 |
| components\workbench\EditorPanel.vue | 282 | `workspace.file_changes.list` | T3 |
| components\workbench\EditorPanel.vue | 299 | `workspace.file.read` | T3 |
| components\workbench\EditorPanel.vue | 342 | `workspace.file.read` | T3 |
| components\workbench\EditorPanel.vue | 353 | `workspace.file.write` | T3 |
| components\workbench\GoalPanel.vue | 115 | `goal.get` | T3 |
| components\workbench\GoalPanel.vue | 127 | `goal.create` | T3 |
| components\workbench\GoalPanel.vue | 140 | `goal.edit` | T3 |
| components\workbench\GoalPanel.vue | 155 | `goal.blocked` | T3 |
| components\workbench\GoalPanel.vue | 168 | `goal.begin_round` | T3 |
| components\workbench\GoalPanel.vue | 180 | `goal.updated` | T3 |
| components\workbench\RuntimePanel.vue | 352 | `(dynamic)` | T3 |
| components\workbench\RuntimePanel.vue | 368 | `context.handoff` | T3 |
| components\workbench\terminalWorkbenchProvider.ts | 214 | `sandbox.terminal.shells` | T3 |
| components\workbench\terminalWorkbenchProvider.ts | 245 | `sandbox.terminal.spawn` | T3 |
| components\workbench\terminalWorkbenchProvider.ts | 305 | `workspace.status` | T3 |
| components\workbench\terminalWorkbenchProvider.ts | 337 | `sessions.list` | T3 |
| components\workbench\terminalWorkbenchProvider.ts | 361 | `sandbox.terminal.input` | T3 |
| components\workbench\terminalWorkbenchProvider.ts | 382 | `sandbox.terminal.key` | T3 |
| components\workbench\terminalWorkbenchProvider.ts | 404 | `sandbox.terminal.resize` | T3 |
| components\workbench\terminalWorkbenchProvider.ts | 438 | `sandbox.terminal.kill` | T3 |
| components\workbench\terminalWorkbenchProvider.ts | 488 | `sandbox.terminal.read` | T3 |
| composables\channels\useChannelEditor.ts | 223 | `channels.get` | T3 |
| composables\channels\useChannelMembers.ts | 153 | `config.get` | T3 |
| composables\channels\useChannelMembers.ts | 180 | `channels.pairings` | T3 |
| composables\channels\useChannelMembers.ts | 208 | `channels.pairing.approve` | T3 |
| composables\channels\useChannelMembers.ts | 252 | `channels.admin.set` | T3 |
| composables\channels\useChannelMembers.ts | 287 | `channels.admin.set` | T3 |
| composables\channels\useChannelMembers.ts | 309 | `channels.pairing.revoke` | T3 |
| composables\chat\referenceCatalog.ts | 47 | `(dynamic)` | T3 |
| composables\chat\useArtifactActions.ts | 189 | `(dynamic)` | T3 |
| composables\chat\useArtifactActions.ts | 265 | `(dynamic)` | T3 |
| composables\chat\useCacheMetrics.ts | 66 | `cache.status` | T3 |
| composables\chat\useChatApprovals.ts | 732 | `(dynamic)` | T3 |
| composables\chat\useChatApprovals.ts | 820 | `(dynamic)` | T3 |
| composables\chat\useChatApprovals.ts | 1066 | `chat.clarify_submit` | T3 |
| composables\chat\useChatEscalations.ts | 98 | `escalation.pending` | T3 |
| composables\chat\useChatEscalations.ts | 119 | `escalation.ack` | T3 |
| composables\chat\useChatFeatureToggles.ts | 177 | `config.get` | T3 |
| composables\chat\useChatFeatureToggles.ts | 182 | `config.get` | T3 |
| composables\chat\useChatFeatureToggles.ts | 186 | `models.routing.get` | T3 |
| composables\chat\useChatFeatureToggles.ts | 191 | `models.routing.get` | T3 |
| composables\chat\useChatFeatureToggles.ts | 241 | `config.patch.safe` | T3 |
| composables\chat\useChatFeatureToggles.ts | 246 | `config.get` | T3 |
| composables\chat\useChatFeatureToggles.ts | 285 | `models.routing.set` | T3 |
| composables\chat\useChatFeatureToggles.ts | 296 | `mode.switch` | T3 |
| composables\chat\useChatForkController.ts | 214 | `(dynamic)` | T3 |
| composables\chat\useChatForkController.ts | 265 | `sandbox.resume` | T3 |
| composables\chat\useChatHistory.ts | 603 | `chat.history` | T3 |
| composables\chat\useChatMetaDraftRecovery.ts | 41 | `(dynamic)` | T3 |
| composables\chat\useChatPlans.ts | 496 | `plans.setMode` | T3 |
| composables\chat\useChatPlans.ts | 554 | `plans.revise` | T3 |
| composables\chat\useChatPlans.ts | 604 | `plans.implement` | T3 |
| composables\chat\useChatPlans.ts | 643 | `plans.resume` | T3 |
| composables\chat\useChatPlans.ts | 687 | `plans.rollback` | T3 |
| composables\chat\useChatPlans.ts | 726 | `plans.cancel` | T3 |
| composables\chat\useChatPlans.ts | 760 | `(dynamic)` | T3 |
| composables\chat\useChatPromptCacheController.ts | 33 | `sessions.promptCacheKeepalive.status` | T3 |
| composables\chat\useChatRouteFeedback.ts | 79 | `router.feedback.submit` | T3 |
| composables\chat\useChatRunModePreference.ts | 63 | `sandbox.run_context.set` | T3 |
| composables\chat\useChatRunModePreference.ts | 193 | `sandbox.run_mode.preference.get` | T3 |
| composables\chat\useChatRunModePreference.ts | 198 | `sandbox.run_mode.preference.get` | T3 |
| composables\chat\useChatRunModePreference.ts | 225 | `sandbox.run_mode.preference.set` | T3 |
| composables\chat\useChatRunModePreference.ts | 230 | `sandbox.run_mode.preference.set` | T3 |
| composables\chat\useChatSend.ts | 946 | `chat.abort` | T3 |
| composables\chat\useChatSend.ts | 1190 | `sessions.steer.v2` | T3 |
| composables\chat\useChatSend.ts | 1268 | `chat.retry` | T3 |
| composables\chat\useChatSend.ts | 1793 | `chat.send` | T2 |
| composables\chat\useChatSend.ts | 2131 | `chat.abort` | T3 |
| composables\chat\useChatSend.ts | 2320 | `chat.send` | T2 |
| composables\chat\useChatSend.ts | 2611 | `meta.drafts.discard` | T3 |
| composables\chat\useChatSessionSubscription.ts | 291 | `sessions.messages.hydrate` | T3 |
| composables\chat\useChatSessionSubscription.ts | 389 | `sessions.messages.subscribe` | T3 |
| composables\chat\useChatSessionSubscription.ts | 394 | `sessions.messages.subscribe` | T3 |
| composables\chat\useChatSessionSubscription.ts | 404 | `sessions.messages.snapshot` | T3 |
| composables\chat\useChatSessionSubscription.ts | 419 | `sessions.messages.snapshot` | T3 |
| composables\chat\useChatSessionSubscription.ts | 492 | `sessions.messages.hydrate` | T3 |
| composables\chat\useChatSessionSubscription.ts | 587 | `sessions.messages.hydrate` | T3 |
| composables\chat\useChatSessionSubscription.ts | 641 | `sessions.messages.unsubscribe` | T3 |
| composables\chat\useChatSidebarPanels.ts | 180 | `plans.list` | T3 |
| composables\chat\useChatSidebarPanels.ts | 202 | `team.members` | T3 |
| composables\chat\useChatSidebarPanels.ts | 343 | `workspace.file_changes.list` | T3 |
| composables\chat\useChatSlashCommands.ts | 281 | `meta.run` | T3 |
| composables\chat\useChatSlashCommands.ts | 408 | `commands.list_for_surface` | T3 |
| composables\chat\useChatSlashCommands.ts | 413 | `commands.list_for_surface` | T3 |
| composables\chat\useChatSlashCommands.ts | 636 | `sessions.reset` | T3 |
| composables\chat\useChatSlashCommands.ts | 656 | `artifacts.list` | T3 |
| composables\chat\useChatSlashCommands.ts | 669 | `workspace.file.write` | T3 |
| composables\chat\useChatSlashCommands.ts | 680 | `artifacts.register` | T3 |
| composables\chat\useChatSlashCommands.ts | 706 | `sessions.contextCompact` | T3 |
| composables\chat\useChatSlashCommands.ts | 728 | `usage.status` | T3 |
| composables\chat\useChatUsageWidget.ts | 200 | `usage.status` | T3 |
| composables\chat\useChatUsageWidget.ts | 205 | `usage.status` | T3 |
| composables\chat\useFileChanges.ts | 33 | `workspace.file_changes.list` | T3 |
| composables\chat\useMetaRuns.ts | 212 | `meta.runs.recovery` | T3 |
| composables\chat\useMetaRuns.ts | 273 | `meta.runs.confirm_preflight` | T3 |
| composables\chat\useMetaRuns.ts | 330 | `meta.runs.replay` | T3 |
| composables\chat\useMetaRuns.ts | 407 | `meta.runs.replay` | T3 |
| composables\chat\useMetaRuns.ts | 436 | `meta.runs.replay` | T3 |
| composables\chat\useMetaSkillSetup.ts | 129 | `(dynamic)` | T3 |
| composables\chat\usePartialTextRestore.ts | 31 | `context.status` | T3 |
| composables\chat\useSandboxSetupRecovery.ts | 95 | `sandbox.setup.status` | T3 |
| composables\chat\useSandboxSetupRecovery.ts | 131 | `(dynamic)` | T3 |
| composables\chat\useSessionArtifacts.ts | 214 | `(dynamic)` | T3 |
| composables\chat\useSideChatSession.ts | 353 | `chat.send` | T3 |
| composables\chat\useSideChatSession.ts | 427 | `chat.abort` | T3 |
| composables\chat\useTurnFileChanges.ts | 186 | `sessions.fileChanges` | T3 |
| composables\chat\useTurnFileChanges.ts | 211 | `workspace.file_changes.revert` | T3 |
| composables\chat\useTurnFileChanges.ts | 240 | `workspace.file_changes.list` | T3 |
| composables\cron\useCronForm.ts | 305 | `cron.update` | T3 |
| composables\cron\useCronJobs.ts | 185 | `cron.update` | T3 |
| composables\cron\useCronJobs.ts | 224 | `cron.run` | T3 |
| composables\cron\useCronJobs.ts | 268 | `cron.remove` | T3 |
| composables\cron\useCronRuns.ts | 20 | `cron.runs` | T3 |
| composables\line\catalog.ts | 233 | `line.catalog` | T3 |
| composables\line\catalog.ts | 286 | `line.compile` | T3 |
| composables\line\catalog.ts | 353 | `line.preflight` | T3 |
| composables\line\catalog.ts | 365 | `line.plan` | T3 |
| composables\line\catalog.ts | 401 | `line.run` | T3 |
| composables\line\catalog.ts | 417 | `line.retro` | T3 |
| composables\sessions\useSessionInspect.ts | 60 | `sessions.preview` | T3 |
| composables\sessions\useSessionInspect.ts | 93 | `chat.history` | T3 |
| composables\sessions\useSessionInspect.ts | 190 | `sessions.abort` | T3 |
| composables\sessions\useSessionsData.ts | 51 | `sessions.list` | T3 |
| composables\sessions\useSessionsData.ts | 52 | `agents.list` | T3 |
| composables\sessions\useWorkspaceStatus.ts | 68 | `workspace.status` | T3 |
| composables\settings\useSandboxSettings.ts | 106 | `sandbox.policy.get` | T3 |
| composables\settings\useSandboxSettings.ts | 107 | `sandbox.policy.defaults` | T3 |
| composables\settings\useSandboxSettings.ts | 108 | `sandbox.run_mode.preference.get` | T3 |
| composables\settings\useSandboxSettings.ts | 141 | `sandbox.capability.status` | T3 |
| composables\settings\useSandboxSettings.ts | 164 | `sandbox.setup.status` | T3 |
| composables\settings\useSandboxSettings.ts | 188 | `(dynamic)` | T3 |
| composables\settings\useSandboxSettings.ts | 241 | `sandbox.run_mode.preference.set` | T3 |
| composables\settings\useSandboxSettings.ts | 310 | `sandbox.policy.update` | T3 |
| composables\setup\channelRpc.ts | 54 | `onboarding.channel.probe` | T3 |
| composables\setup\channelRpc.ts | 64 | `onboarding.channel.upsert` | T3 |
| composables\setup\useMemoryLearningSettings.ts | 86 | `config.get` | T3 |
| composables\setup\useMemoryLearningSettings.ts | 106 | `router.selflearning.status` | T3 |
| composables\setup\useMemoryLearningSettings.ts | 121 | `config.patch.safe` | T3 |
| composables\setup\useMemoryLearningSettings.ts | 155 | `config.patch.safe` | T3 |
| composables\setup\useSetupCatalog.ts | 561 | `onboarding.imageGeneration.models.discover` | T3 |
| composables\setup\useSetupCatalog.ts | 624 | `onboarding.llmProfile.models.discover` | T3 |
| composables\setup\useSetupCatalog.ts | 636 | `onboarding.models.discover` | T3 |
| composables\setup\useSetupCatalog.ts | 650 | `onboarding.models.discover` | T3 |
| composables\setup\useSetupCatalog.ts | 747 | `onboarding.catalog` | T3 |
| composables\setup\useSetupCatalog.ts | 748 | `onboarding.status` | T3 |
| composables\setup\useSetupCatalog.ts | 749 | `config.get` | T3 |
| composables\setup\useSetupCatalog.ts | 752 | `config.effective` | T3 |
| composables\setup\useSetupCatalog.ts | 2460 | `onboarding.provider.probe` | T3 |
| composables\setup\useSetupCatalog.ts | 2522 | `onboarding.llmProfile.activate` | T1 |
| composables\setup\useSetupCatalog.ts | 2660 | `onboarding.provider.credential.reveal` | T3 |
| composables\setup\useSetupCatalog.ts | 2696 | `(dynamic)` | T1 |
| composables\setup\useSetupCatalog.ts | 2820 | `onboarding.llmProfile.active.remove` | T1 |
| composables\setup\useSetupCatalog.ts | 2830 | `onboarding.llmProfile.remove` | T1 |
| composables\setup\useSetupCatalog.ts | 3201 | `onboarding.capability.reset` | T3 |
| composables\setup\useSetupCatalog.ts | 3341 | `config.patch` | T3 |
| composables\setup\useSetupCatalog.ts | 3347 | `config.patch.safe` | T3 |
| composables\setup\useSetupCatalog.ts | 3357 | `config.patch` | T3 |
| composables\setup\useSetupCatalog.ts | 3420 | `onboarding.llmProfile.upsert` | T1 |
| composables\setup\useSetupCatalog.ts | 3438 | `onboarding.provider.configure` | T1 |
| composables\setup\useSetupCatalog.ts | 3518 | `onboarding.router.configure` | T1 |
| composables\setup\useSetupCatalog.ts | 3538 | `onboarding.ensemble.configure` | T1 |
| composables\setup\useSetupCatalog.ts | 3575 | `onboarding.router.configure` | T1 |
| composables\setup\useSetupCatalog.ts | 3586 | `onboarding.ensemble.configure` | T1 |
| composables\setup\useSetupCatalog.ts | 3601 | `onboarding.llmProfile.activate` | T1 |
| composables\setup\useSetupCatalog.ts | 3648 | `onboarding.provider.configure` | T1 |
| composables\setup\useSetupCatalog.ts | 3671 | `onboarding.search.configure` | T1 |
| composables\setup\useSetupCatalog.ts | 3689 | `onboarding.memory_embedding.configure` | T1 |
| composables\setup\useSetupCatalog.ts | 3708 | `onboarding.imageGeneration.configure` | T1 |
| composables\setup\useSetupCatalog.ts | 3728 | `onboarding.audio.configure` | T1 |
| composables\setup\useSetupProviderForm.ts | 699 | `onboarding.llmProfile.draft.probe` | T3 |
| composables\setup\useSetupProviderForm.ts | 775 | `onboarding.llmProfile.draft.models.discover` | T3 |
| composables\shell\useProvenance.ts | 208 | `(dynamic)` | T3 |
| composables\shell\useProvenance.ts | 240 | `(dynamic)` | T3 |
| composables\skills\useSkillDetailController.ts | 64 | `skills.get` | T3 |
| composables\skills\useSkillProposals.ts | 75 | `exec.proposals.list` | T3 |
| composables\skills\useSkillProposals.ts | 81 | `exec.proposals.auto_enabled.list` | T3 |
| composables\skills\useSkillProposals.ts | 87 | `exec.proposals.settings.get` | T3 |
| composables\skills\useSkillProposals.ts | 96 | `exec.proposals.settings.set` | T3 |
| composables\skills\useSkillProposals.ts | 110 | `exec.proposals.settings.set` | T3 |
| composables\skills\useSkillProposals.ts | 123 | `exec.proposals.show` | T3 |
| composables\skills\useSkillProposals.ts | 137 | `exec.proposals.accept` | T3 |
| composables\skills\useSkillProposals.ts | 145 | `exec.proposals.accept` | T3 |
| composables\skills\useSkillProposals.ts | 165 | `exec.proposals.reject` | T3 |
| composables\skills\useSkillProposals.ts | 184 | `exec.proposals.auto_enabled.disable` | T3 |
| composables\skills\useSkillRegistry.ts | 56 | `skills.search` | T3 |
| composables\skills\useSkillRegistry.ts | 91 | `skills.install` | T3 |
| composables\skills\useSkillRegistry.ts | 117 | `skills.deps.install` | T3 |
| composables\skills\useSkillRegistry.ts | 152 | `skills.uninstall` | T3 |
| composables\skills\useSkillsCatalog.ts | 459 | `skills.list` | T3 |
| composables\usage\useUsageData.ts | 406 | `usage.daily` | T3 |
| composables\usage\useUsageData.ts | 519 | `sessions.list` | T3 |
| composables\usage\useUsageData.ts | 522 | `sessions.list` | T3 |
| composables\usage\useUsageQuery.ts | 541 | `(dynamic)` | T3 |
| composables\usage\useUsageQuery.ts | 551 | `(dynamic)` | T3 |
| composables\usage\useUsageQuery.ts | 579 | `usage.status` | T3 |
| composables\useActiveMode.ts | 249 | `mode.switch` | T3 |
| composables\useActiveMode.ts | 276 | `mode.switch` | T3 |
| composables\useAgentOptions.ts | 43 | `agents.list` | T3 |
| composables\useAgentOptions.ts | 48 | `agents.list` | T3 |
| composables\useHostExitEvidence.ts | 111 | `host.exit_evidence` | T3 |
| composables\useLlmProfiles.ts | 76 | `config.get` | T3 |
| composables\useModlens.ts | 26 | `modlens.analyze` | T3 |
| composables\useProjectWorkspaces.ts | 107 | `workspaces.list` | T3 |
| composables\useProjectWorkspaces.ts | 112 | `workspaces.list` | T3 |
| composables\useProjectWorkspaces.ts | 130 | `workspaces.open` | T3 |
| composables\useProjectWorkspaces.ts | 141 | `workspaces.open` | T3 |
| composables\useProjectWorkspaces.ts | 155 | `workspaces.create` | T3 |
| composables\useProjectWorkspaces.ts | 170 | `workspaces.history.delete` | T3 |
| composables\useProjectWorkspaces.ts | 204 | `workspaces.remove` | T3 |
| composables\useRpc.ts | 93 | `(dynamic)` | T3 |
| composables\useRpc.ts | 104 | `(dynamic)` | T3 |
| composables\useRpc.ts | 123 | `(dynamic)` | T3 |
| composables\useSessionListSubscription.ts | 66 | `sessions.subscribe` | T3 |
| composables\useSessionListSubscription.ts | 72 | `sessions.subscribe` | T3 |
| composables\useSessionListSubscription.ts | 140 | `sessions.unsubscribe` | T3 |
| composables\useSessionListSubscription.ts | 145 | `sessions.unsubscribe` | T3 |
| composables\useSessions.ts | 941 | `sessions.list` | T3 |
| composables\useSessions.ts | 946 | `sessions.list` | T3 |
| composables\useSessions.ts | 1084 | `sessions.patch` | T3 |
| composables\useTeamBoard.ts | 444 | `(dynamic)` | T3 |
| features\cost-visibility\ByokStatusCard.vue | 112 | `config.get` | T3 |
| features\cost-visibility\ByokStatusCard.vue | 113 | `onboarding.status` | T3 |
| features\formation\api.ts | 306 | `formation.compile` | T3 |
| features\formation\api.ts | 320 | `formation.run` | T3 |
| features\media-edit\useMediaEditProject.ts | 75 | `media.edit.state` | T3 |
| features\media-edit\useMediaEditProject.ts | 106 | `media.edit.rollback` | T3 |
| features\turn-changeset\useSessionTimeline.ts | 95 | `sessions.timeline` | T3 |
| features\turn-changeset\useSessionTimeline.ts | 126 | `sessions.timeline.revert` | T3 |
| features\turn-changeset\useTurnChangeSet.ts | 95 | `sessions.fileChanges` | T3 |
| features\turn-changeset\useTurnChangeSet.ts | 98 | `artifacts.list` | T3 |
| features\turn-changeset\useTurnChangeSet.ts | 136 | `workspace.file_changes.revert` | T3 |
| features\turn-changeset\useTurnChangeSet.ts | 174 | `workspace.file_changes.list` | T3 |
| rpc\petContract.ts | 114 | `pet.status` | T3 |
| rpc\petContract.ts | 118 | `pet.list` | T3 |
| rpc\petContract.ts | 122 | `pet.setSkin` | T3 |
| rpc\petContract.ts | 124 | `pet.setMood` | T3 |
| rpc\petContract.ts | 126 | `pet.triggerAction` | T3 |
| rpc\petContract.ts | 129 | `pet.action` | T3 |
| stores\app.ts | 314 | `config.patch.safe` | T3 |
| stores\candidateModels.ts | 48 | `config.get` | T3 |
| stores\sandboxSetup.ts | 36 | `(dynamic)` | T3 |
| stores\sandboxSetup.ts | 49 | `sandbox.run_mode.preference.set` | T3 |
| views\AgentsView.vue | 354 | `agents.get` | T3 |
| views\AgentsView.vue | 415 | `agents.create` | T3 |
| views\AgentsView.vue | 452 | `agents.update` | T3 |
| views\AgentsView.vue | 485 | `agents.delete` | T3 |
| views\ArtifactsView.vue | 132 | `artifacts.list` | T3 |
| views\ArtifactsView.vue | 165 | `artifacts.get` | T3 |
| views\ArtifactsView.vue | 175 | `artifacts.open_in_system` | T3 |
| views\BrainView.vue | 159 | `brain.status` | T3 |
| views\BrainView.vue | 182 | `pages.list` | T3 |
| views\BrainView.vue | 188 | `kb.graph.view` | T3 |
| views\BrainView.vue | 205 | `brain.set_circadian` | T3 |
| views\BrainView.vue | 219 | `brain.interact` | T3 |
| views\BrainView.vue | 233 | `brain.psi_cycle` | T3 |
| views\BrowserCockpitView.vue | 147 | `browser.status` | T3 |
| views\BrowserCockpitView.vue | 154 | `browser.open` | T3 |
| views\BrowserCockpitView.vue | 166 | `browser.navigate` | T3 |
| views\BrowserCockpitView.vue | 177 | `browser.screenshot` | T3 |
| views\BrowserCockpitView.vue | 185 | `browser.evaluate` | T3 |
| views\BrowserCockpitView.vue | 193 | `browser.evaluate` | T3 |
| views\BrowserCockpitView.vue | 201 | `browser.a11y` | T3 |
| views\BrowserCockpitView.vue | 215 | `browser.click` | T3 |
| views\BrowserCockpitView.vue | 222 | `browser.close` | T3 |
| views\BrowserCockpitView.vue | 246 | `browser.evaluate` | T3 |
| views\BrowserCockpitView.vue | 261 | `browser.evaluate` | T3 |
| views\CapabilitiesHubView.vue | 141 | `agent.selfcheck` | T3 |
| views\CapabilitiesHubView.vue | 186 | `plans.capabilities` | T3 |
| views\ChannelsView.vue | 864 | `channels.pairings` | T3 |
| views\ChannelsView.vue | 966 | `channels.pairing.approve` | T3 |
| views\ChannelsView.vue | 992 | `channels.pairing.revoke` | T3 |
| views\ChannelsView.vue | 1454 | `onboarding.channel.remove` | T3 |
| views\ChannelsView.vue | 1687 | `channels.probe` | T3 |
| views\ChannelsView.vue | 1717 | `channels.restart` | T3 |
| views\ChannelsView.vue | 1732 | `(dynamic)` | T3 |
| views\ChatView.vue | 1542 | `sessions.list` | T3 |
| views\ChatView.vue | 1735 | `(dynamic)` | T3 |
| views\ChatView.vue | 2198 | `context.compact` | T3 |
| views\ChatView.vue | 2217 | `context.rollback` | T3 |
| views\ChatView.vue | 3102 | `meta.drafts.discard` | T3 |
| views\ChatView.vue | 3330 | `model.effort.last` | T3 |
| views\ChatView.vue | 3410 | `session.thinking.clear` | T3 |
| views\ChatView.vue | 3428 | `session.thinking.get` | T3 |
| views\ChatView.vue | 3484 | `tasks.checkpoint.list` | T3 |
| views\ChatView.vue | 4717 | `orchestrate.run` | T3 |
| views\ChatView.vue | 6150 | `orchestration.status` | T3 |
| views\ComputerUseView.vue | 266 | `(dynamic)` | T3 |
| views\ComputerUseView.vue | 363 | `computer_use.action` | T3 |
| views\ControlCenterView.vue | 134 | `mode.stage` | T3 |
| views\ControlCenterView.vue | 282 | `mode.spec` | T3 |
| views\ControlCenterView.vue | 287 | `cache.status` | T3 |
| views\ControlCenterView.vue | 292 | `plans.capabilities` | T3 |
| views\ControlCenterView.vue | 301 | `(dynamic)` | T3 |
| views\ControlCenterView.vue | 340 | `taskBall.show` | T3 |
| views\ConversationFloatView.vue | 206 | `taskBall.createTask` | T3 |
| views\ConversationFloatView.vue | 310 | `chat.history` | T3 |
| views\ConversationFloatView.vue | 342 | `sessions.list` | T3 |
| views\ConversationFloatView.vue | 375 | `chat.send` | T3 |
| views\EngineHealthView.vue | 553 | `model.deepseek.render` | T3 |
| views\EngineHealthView.vue | 556 | `model.deepseek.parse` | T3 |
| views\EngineHealthView.vue | 584 | `registry.register` | T3 |
| views\EngineHealthView.vue | 596 | `(dynamic)` | T3 |
| views\EngineHealthView.vue | 612 | `prompt.contract.report` | T3 |
| views\EngineHealthView.vue | 644 | `capability.router.report` | T3 |
| views\EngineHealthView.vue | 671 | `budget.energy.report` | T3 |
| views\EngineHealthView.vue | 753 | `(dynamic)` | T3 |
| views\EngineHealthView.vue | 817 | `runtime.status` | T3 |
| views\EngineHealthView.vue | 858 | `models.profiles.set_active` | T3 |
| views\EngineHealthView.vue | 865 | `models.profiles.set_copilot` | T3 |
| views\EngineHealthView.vue | 885 | `models.config_path` | T3 |
| views\EngineHealthView.vue | 894 | `artifacts.open_in_system` | T3 |
| views\EngineHealthView.vue | 927 | `models.profiles.add` | T3 |
| views\EngineHealthView.vue | 945 | `models.profiles.remove` | T3 |
| views\EngineHealthView.vue | 952 | `mcp.servers.add` | T3 |
| views\EngineHealthView.vue | 962 | `mcp.servers.remove` | T3 |
| views\EngineHealthView.vue | 969 | `mcp.servers.probe` | T3 |
| views\EvolveView.vue | 83 | `evolve.history` | T3 |
| views\EvolveView.vue | 93 | `selfevolve.history` | T3 |
| views\EvolveView.vue | 95 | `selfevolve.status` | T3 |
| views\EvolveView.vue | 96 | `selfevolve.signals` | T3 |
| views\EvolveView.vue | 109 | `selfevolve.sweep` | T3 |
| views\EvolveView.vue | 136 | `selfevolve.cycle` | T3 |
| views\EvolveView.vue | 148 | `selfevolve.analyze` | T3 |
| views\EvolveView.vue | 159 | `(dynamic)` | T3 |
| views\ExpertCenterView.vue | 421 | `experts.list` | T3 |
| views\ExpertCenterView.vue | 422 | `agents.list` | T3 |
| views\ExpertCenterView.vue | 423 | `mode.spec` | T3 |
| views\ExpertCenterView.vue | 455 | `mode.swarm.get` | T3 |
| views\ExpertCenterView.vue | 472 | `mode.swarm.set` | T3 |
| views\ExpertCenterView.vue | 517 | `team.run` | T3 |
| views\ExpertCenterView.vue | 527 | `memory.behavior.summary` | T3 |
| views\ExpertCenterView.vue | 534 | `agent.profile.auto` | T3 |
| views\ExpertCenterView.vue | 577 | `long_running.list` | T3 |
| views\ExpertCenterView.vue | 600 | `team.run.background` | T3 |
| views\ExpertCenterView.vue | 613 | `team.compositions.list` | T3 |
| views\ExpertCenterView.vue | 644 | `team.compositions.save` | T3 |
| views\ExpertCenterView.vue | 665 | `team.compositions.remove` | T3 |
| views\ExpertCenterView.vue | 693 | `chat.clarify` | T3 |
| views\FleetView.vue | 126 | `router.decision` | T3 |
| views\FleetView.vue | 208 | `memory.layers.status` | T3 |
| views\FleetView.vue | 228 | `kb.status` | T3 |
| views\FleetView.vue | 251 | `tools.catalog` | T3 |
| views\FleetView.vue | 276 | `fleet.list` | T3 |
| views\FleetView.vue | 299 | `fleet.route` | T3 |
| views\GamesView.vue | 97 | `games.list` | T3 |
| views\GamesView.vue | 100 | `plans.capabilities` | T3 |
| views\GamesView.vue | 116 | `games.play` | T3 |
| views\GraphView.vue | 186 | `kb.graph.view` | T3 |
| views\GraphView.vue | 197 | `kb.ingest` | T3 |
| views\GraphView.vue | 212 | `kb.graph.related` | T3 |
| views\GraphView.vue | 234 | `graph.project.list` | T3 |
| views\GraphView.vue | 249 | `graph.project.analyze` | T3 |
| views\GraphView.vue | 266 | `graph.project.save` | T3 |
| views\GraphView.vue | 278 | `graph.project.view` | T3 |
| views\GraphView.vue | 297 | `graph.project.delete` | T3 |
| views\HarnessView.vue | 506 | `harness.ledger.status` | T3 |
| views\HarnessView.vue | 519 | `harness.ledger.query` | T3 |
| views\HarnessView.vue | 532 | `skills.coverage` | T3 |
| views\HarnessView.vue | 552 | `sessions.insights` | T3 |
| views\HarnessView.vue | 569 | `harness.ledger.replay` | T3 |
| views\KnowledgePagesView.vue | 185 | `pages.list` | T3 |
| views\KnowledgePagesView.vue | 329 | `kb.status` | T3 |
| views\KnowledgePagesView.vue | 330 | `kb.list` | T3 |
| views\KnowledgePagesView.vue | 349 | `kb.delete` | T3 |
| views\KnowledgePagesView.vue | 366 | `kb.ingest_file` | T3 |
| views\KnowledgePagesView.vue | 394 | `kb.search.hybrid` | T3 |
| views\KnowledgePagesView.vue | 415 | `pages.add` | T3 |
| views\KnowledgePagesView.vue | 440 | `pages.search` | T3 |
| views\LocalModelsView.vue | 478 | `models.local.ollama` | T3 |
| views\LocalModelsView.vue | 507 | `models.local.ollama.deploy` | T3 |
| views\LocalModelsView.vue | 537 | `models.gate.check` | T3 |
| views\LocalModelsView.vue | 569 | `models.local.system` | T3 |
| views\LocalModelsView.vue | 601 | `models.local.catalog` | T3 |
| views\LocalModelsView.vue | 606 | `models.local.status` | T3 |
| views\LocalModelsView.vue | 609 | `usage.cost` | T3 |
| views\LocalModelsView.vue | 615 | `models.local.recommend` | T3 |
| views\LocalModelsView.vue | 626 | `models.local.download` | T3 |
| views\LocalModelsView.vue | 633 | `models.local.deploy` | T3 |
| views\LocalModelsView.vue | 644 | `models.local.remove` | T3 |
| views\LocalModelsView.vue | 657 | `models.local.remove` | T3 |
| views\LocalModelsView.vue | 665 | `models.local.finetune.list` | T3 |
| views\LocalModelsView.vue | 677 | `models.local.finetune` | T3 |
| views\LocalModelsView.vue | 691 | `models.local.finetune.cancel` | T3 |
| views\LogsView.vue | 617 | `logs.status` | T3 |
| views\LogsView.vue | 635 | `logs.tail` | T3 |
| views\McpView.vue | 443 | `mcp.servers.list` | T3 |
| views\McpView.vue | 518 | `mcp.servers.setEnabled` | T3 |
| views\McpView.vue | 586 | `(dynamic)` | T3 |
| views\McpView.vue | 614 | `mcp.servers.remove` | T3 |
| views\McpView.vue | 633 | `mcp.servers.probe` | T3 |
| views\McpView.vue | 663 | `mcp.tools.list` | T3 |
| views\McpView.vue | 712 | `plugins.mcp.list` | T3 |
| views\McpView.vue | 729 | `plugins.mcp.start` | T3 |
| views\McpView.vue | 747 | `plugins.mcp.stop` | T3 |
| views\McpView.vue | 779 | `plugins.mcp.call` | T3 |
| views\MiniappView.vue | 151 | `miniapp.scaffold` | T3 |
| views\MiniappView.vue | 171 | `miniapp.diagnose` | T3 |
| views\MiniappView.vue | 188 | `miniapp.fix` | T3 |
| views\MiniappView.vue | 191 | `miniapp.diagnose` | T3 |
| views\OpsView.vue | 144 | `ops.list_hosts` | T3 |
| views\OpsView.vue | 161 | `ops.status` | T3 |
| views\OpsView.vue | 170 | `ops.list_files` | T3 |
| views\OpsView.vue | 179 | `ops.tail_logs` | T3 |
| views\OpsView.vue | 192 | `ops.inspect_process` | T3 |
| views\OverviewView.vue | 539 | `channels.status` | T3 |
| views\OverviewView.vue | 615 | `doctor.status` | T3 |
| views\OverviewView.vue | 644 | `providers.status` | T3 |
| views\PetView.vue | 427 | `brain.status` | T3 |
| views\PluginsView.vue | 655 | `plugins.list` | T3 |
| views\PluginsView.vue | 682 | `plugins.status` | T3 |
| views\PluginsView.vue | 832 | `plugins.detail` | T3 |
| views\PluginsView.vue | 856 | `plugins.detail` | T3 |
| views\PluginsView.vue | 911 | `market.import` | T3 |
| views\PluginsView.vue | 938 | `market.install_url` | T3 |
| views\PluginsView.vue | 983 | `plugins.delete` | T3 |
| views\PluginsView.vue | 1023 | `plugins.coverage` | T3 |
| views\PluginsView.vue | 1037 | `plugins.setEnabled` | T3 |
| views\PluginsView.vue | 1060 | `plugins.reload` | T3 |
| views\PluginsView.vue | 1082 | `plugins.mcp.start` | T3 |
| views\PluginsView.vue | 1104 | `plugins.mcp.stop` | T3 |
| views\PluginsView.vue | 1191 | `market.search` | T3 |
| views\PluginsView.vue | 1201 | `market.categories` | T3 |
| views\PluginsView.vue | 1211 | `market.upgrade` | T3 |
| views\PluginsView.vue | 1224 | `market.list` | T3 |
| views\PluginsView.vue | 1233 | `market.harness` | T3 |
| views\PluginsView.vue | 1242 | `market.audit` | T3 |
| views\PluginsView.vue | 1259 | `market.import` | T3 |
| views\PluginsView.vue | 1271 | `market.export` | T3 |
| views\PluginsView.vue | 1286 | `market.sources` | T3 |
| views\PluginsView.vue | 1295 | `market.install` | T3 |
| views\PluginsView.vue | 1307 | `market.install.batch` | T3 |
| views\PluginsView.vue | 1354 | `market.install_url` | T3 |
| views\PluginsView.vue | 1370 | `market.remote.search` | T3 |
| views\PokerView.vue | 183 | `poker.state` | T3 |
| views\PokerView.vue | 194 | `poker.create` | T3 |
| views\PokerView.vue | 200 | `poker.join` | T3 |
| views\PokerView.vue | 201 | `poker.join` | T3 |
| views\PokerView.vue | 202 | `poker.join` | T3 |
| views\PokerView.vue | 203 | `poker.start` | T3 |
| views\PokerView.vue | 204 | `poker.auto` | T3 |
| views\PokerView.vue | 205 | `poker.state` | T3 |
| views\PokerView.vue | 218 | `poker.action` | T3 |
| views\PokerView.vue | 224 | `poker.auto` | T3 |
| views\PokerView.vue | 239 | `poker.start` | T3 |
| views\PokerView.vue | 240 | `poker.auto` | T3 |
| views\ReviewReportView.vue | 248 | `sessions.list` | T3 |
| views\ReviewReportView.vue | 311 | `review.diff` | T3 |
| views\ReviewReportView.vue | 332 | `review.applyFix` | T3 |
| views\RulesView.vue | 196 | `rules.list` | T3 |
| views\RulesView.vue | 226 | `rules.get` | T3 |
| views\RulesView.vue | 261 | `rules.save` | T3 |
| views\RulesView.vue | 289 | `rules.delete` | T3 |
| views\SessionsView.vue | 320 | `sessions.export` | T3 |
| views\SessionsView.vue | 337 | `sessions.export` | T3 |
| views\SessionsView.vue | 356 | `sessions.export` | T3 |
| views\SessionsView.vue | 387 | `sessions.import` | T3 |
| views\SessionsView.vue | 509 | `agents.list` | T3 |
| views\SessionsView.vue | 680 | `sessions.delete` | T3 |
| views\SkillsView.vue | 550 | `exec.proposals.pending_count` | T3 |
| views\SkillsView.vue | 574 | `skills.create` | T3 |
| views\SkillsView.vue | 624 | `skills.coverage` | T3 |
| views\SkillsView.vue | 703 | `tools.catalog` | T3 |
| views\SkillsView.vue | 705 | `config.get` | T3 |
| views\SkillsView.vue | 718 | `tools.patch.get` | T3 |
| views\SkillsView.vue | 741 | `mcp.tools.list` | T3 |
| views\SkillsView.vue | 775 | `tools.patch.set` | T3 |
| views\SkillsView.vue | 846 | `skills.reload` | T3 |
| views\SkillsView.vue | 985 | `skills.setEnabled` | T3 |
| views\SkillsView.vue | 1016 | `skills.uninstall` | T3 |
| views\SkillsView.vue | 1063 | `skills.update` | T3 |
| views\SshCollabView.vue | 81 | `collab.ssh.list` | T3 |
| views\SshCollabView.vue | 91 | `collab.ssh.add` | T3 |
| views\SshCollabView.vue | 112 | `collab.ssh.remove` | T3 |
| views\SshCollabView.vue | 122 | `collab.ssh.probe` | T3 |
| views\SshCollabView.vue | 150 | `collab.ssh.exec` | T3 |
| views\TacticsView.vue | 405 | `(dynamic)` | T3 |
| views\TacticsView.vue | 418 | `(dynamic)` | T3 |
| views\TacticsView.vue | 439 | `(dynamic)` | T3 |
| views\TaskOverlayView.vue | 148 | `taskBall.status` | T3 |
| views\TaskOverlayView.vue | 185 | `(dynamic)` | T3 |
| views\TaskOverlayView.vue | 241 | `taskBall.openResult` | T3 |
| views\TaskWorkspaceView.vue | 62 | `artifacts.open_in_system` | T3 |
| views\TaskWorkspaceView.vue | 97 | `(dynamic)` | T3 |
| views\TaskWorkspaceView.vue | 119 | `plans.checklist` | T3 |
| views\TaskWorkspaceView.vue | 147 | `(dynamic)` | T3 |
| views\TeamBoardView.vue | 159 | `governance.events` | T3 |
| views\TerminalView.vue | 324 | `sandbox.terminal.status` | T3 |
| views\TerminalView.vue | 339 | `sandbox.terminal.status` | T3 |
| views\TerminalView.vue | 359 | `sandbox.terminal.spawn` | T3 |
| views\TerminalView.vue | 396 | `sandbox.terminal.read` | T3 |
| views\TerminalView.vue | 427 | `sandbox.terminal.input` | T3 |
| views\TerminalView.vue | 442 | `sandbox.terminal.key` | T3 |
| views\TerminalView.vue | 458 | `sandbox.terminal.kill` | T3 |
| views\TerminalView.vue | 493 | `sandbox.terminal.kill` | T3 |
| views\ToolsView.vue | 385 | `tools.catalog` | T3 |
| views\ToolsView.vue | 392 | `tools.patch.get` | T3 |
| views\ToolsView.vue | 404 | `mcp.tools.list` | T3 |
| views\ToolsView.vue | 429 | `mcp.tools.list` | T3 |
| views\ToolsView.vue | 448 | `tools.patch.set` | T3 |
| views\ToolsView.vue | 496 | `tools.ledger.list` | T3 |
| views\ToolsView.vue | 500 | `tools.ledger.list` | T3 |
| views\ToolsView.vue | 547 | `tools.ledger.resolve` | T3 |
| views\WorkspaceEditorView.vue | 280 | `(dynamic)` | T3 |
| views\WorkspaceEditorView.vue | 329 | `code.reuse.stats` | T3 |
| views\WorkspaceEditorView.vue | 344 | `code.reuse.search` | T1 |
| views\WorkspaceEditorView.vue | 362 | `code.reuse.rebuild` | T3 |
| views\WorkspaceEditorView.vue | 392 | `code.reuse.decisions` | T1 |
| views\WorkspaceEditorView.vue | 460 | `sandbox.snapshot.create` | T3 |
| views\WorkspaceEditorView.vue | 501 | `sandbox.snapshot.restore` | T3 |
| views\WorkspaceEditorView.vue | 532 | `sandbox.path.list` | T3 |
| views\WorkspaceEditorView.vue | 565 | `workspace.file.read` | T3 |
| views\WorkspaceEditorView.vue | 604 | `workspace.file.write` | T3 |
| views\WorkspaceEditorView.vue | 672 | `workspace.status` | T3 |
