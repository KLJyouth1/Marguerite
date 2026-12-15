# WebUI 会话空间接线报告（B 轴 16 项清零）

- 日期：2026-12-05
- 范围：`webui/src`（新增源码/测试）+ 本报告
- 未改：Rust、Python、配置、脚本；未触碰 `core/src`（`session_refs` 由另一会话维护）；未执行 `git checkout/restore/stash/clean`

## 1. 结论

`python scripts/audit-wiring.py` 的 B 轴（`B_implemented_no_shipped_consumer`）从 **10 → 26（+16，FAIL）** 回到 **10（PASS，与基线一致）**；新增的 16 项全部消失，且不是靠空字符串洗绿：每一项都有真实面板按钮/加载路径。

消失的 16 项：

- `session_refs.authorize / formats / get / import / importContent / list / materialize / parse / redact / render / scan / update / validate`
- `session.persona.get / set / clear`

剩下的 10 项是既有基线债务（pet 6 / briefProfile 3 / agent.roles.set 1），不属于本次范围。

## 2. 新增/修改文件

### 新增（webui/src）

| 文件 | 作用 |
|---|---|
| `webui/src/api/sessionRefs.ts` | 13 个 `session_refs.*` 方法的类型化封装；写型统一 `{ queue: false }`，避免断线重放造成重复导入/修订 |
| `webui/src/api/sessionPersona.ts` | `session.persona.get/set/clear` 封装；画像与五维类型来自后端 `dynamic.rs` 形状 |
| `webui/src/components/settings/useSessionSpaceKey.ts` | 会话键解析：`?session=` → `localStorage['Marguerite_active_session']`（`useChatSessionRoute` 的真实持久化槽）→ 手工输入覆盖 |
| `webui/src/components/settings/SessionRefsPanel.vue` | 会话引用完整操作面板（导入/预览/列表/打开/校验/扫描/脱敏/选择/授权/渲染/物化） |
| `webui/src/components/settings/SessionPersonaPanel.vue` | 会话人格面板（当前 decision、锁定画像、5 维滑杆、set/clear、未绑定会话空态） |
| `webui/src/components/settings/SessionSpacePanels.test.ts` | 接线回归：importContent/parse/get/render 缺参拒绝/后端错误/persona get-set-clear 共 5 个用例 |

### 修改（webui/src）

| 文件 | 改动 |
|---|---|
| `webui/src/composables/setup/settingsSections.ts` | 新增 `sessionSpace` 设置分区（`client: true`，不参与 readiness/dirty 栏） |
| `webui/src/components/settings/SettingsDialog.vue` | 导入两个面板；在 loaded 门禁之前新增 `<template v-else-if="section === 'sessionSpace'">` 分支，配置未加载完也能打开 |
| `webui/src/locales/{en,zh-Hans,ja,fr,de,es}.json` | 每个语言新增 153 个键（`settings.rail.sessionSpace` 1 个 + `settings.sessionSpace` 152 个）；占位符对齐，zh-Hans 无英文泄漏 |

### 关于 `settingsDestinations.ts`

已阅读该文件：它是「既有路由 → 设置页目的地卡片」的目录，`router/primaryRail.test.ts` 会断言每张卡片的 `path` 都存在于路由表。本次新增的是一个设置分区（RPC 动作面），不是新页面/新路由，因此**没有**往 `settingsDestinations.ts` 塞不存在的路径（那会制造死卡片并弄红既有守卫）。注册落在设置导航的真实两处：`settingsSections.ts`（左栏目的地清单）+ `SettingsDialog.vue`（面板分支）；深链 `/settings/sessionSpace` 由既有 `/settings/:section` 路由解析。

## 3. 13 个 session_refs 方法的真实调用点

面板：`SessionRefsPanel.vue`；API：`sessionRefs.ts`。

| 方法 | API 函数 | UI 调用路径 |
|---|---|---|
| `session_refs.formats` | `sessionRefFormats()` | 面板挂载时自动加载；格式区块「刷新」按钮再次调用 |
| `session_refs.parse` | `parseSessionRefContent()` | 粘贴文本后点「解析预览」；展示消息/工件/findings/密钥/字符数 |
| `session_refs.importContent` | `importSessionRefContent()` | 「导入文本」（带 sessionKey / format / filename / reimport） |
| `session_refs.import` | `importSessionRef()` | 「导入已解析包」：把 parse 返回的 `package` 原样入库（按钮在无预览时禁用） |
| `session_refs.list` | `listSessionRefs()` | 挂载、变体切换、「刷新列表」、以及每次写型成功后静默刷新 |
| `session_refs.get` | `getSessionRef()` | 列表每行「打开」；加载完整包后才启用编辑/渲染 |
| `session_refs.validate` | `validateSessionRef()` | 「校验包」（目标 = 当前选中包或解析预览包） |
| `session_refs.scan` | `scanSessionRef()` | 「扫描密钥」；结果列表展示 category/field/rule |
| `session_refs.redact` | `redactSessionRef()` | 选中包后「应用脱敏」；返回后同步 selected + 变体 + findings |
| `session_refs.update` | `updateSessionRefSelection()` | 「更新选择范围」：Selection JSON 编辑框，先本地 JSON 校验，再带 expectedRevision/expectedPackageSha256 调用 |
| `session_refs.authorize` | `authorizeSessionRef()` | 「授权」：Permission JSON 编辑框，同样先本地校验再调用 |
| `session_refs.render` | `renderSessionRef()` | 「渲染上下文」；缺 `workspaceId`/`grantId` 时**不发请求**并显示缺参清单；成功时展开 rendered 文本 |
| `session_refs.materialize` | `materializeSessionRef()` | 「写工件」；同样的缺参拒绝，成功时列出物化路径与 dedup 标记 |

所有写型方法都走 `{ queue: false }`。所有失败都在面板顶部 `role="alert"` 显示后端错误文本（含稳定错误码），成功后只显示后端返回的 revision/hash/count，不伪造。

## 4. 3 个 session.persona 方法的真实调用点

面板：`SessionPersonaPanel.vue`；API：`sessionPersona.ts`。

| 方法 | API 函数 | UI 调用路径 |
|---|---|---|
| `session.persona.get` | `getSessionPersona()` | 面板挂载自动读取当前会话 decision；「加载决策」可重读 |
| `session.persona.set` | `setSessionPersona()` | 选择锁定画像（5 个后端常量之一）+ 5 维滑杆（0–100）后「应用人格」 |
| `session.persona.clear` | `clearSessionPersona()` | 「清除覆盖」；成功后 selected override 归零并回到自动路由 |

画像常量与默认五维镜像自 `core/src/persona/dynamic.rs`（general/coder/research_investor/designer/emotional_support）。后端没有「列出画像」的 RPC，所以前端只提供这 5 个已知 ID；未知 ID 仍由后端拒绝并显示错误。无会话键时两个面板都显示「未绑定会话」，所有动作按钮禁用。

## 5. 会话键 / 工作区 ID 的取法

- **会话键**：`useSessionSpaceKey` 依次读 `route.query.session`、`localStorage['Marguerite_active_session']`（聊天路由真实写入的活动会话），最后允许手工输入覆盖。设置弹层导航到 `/settings` 后 URL 不再带 session，所以必须有 localStorage 兜底，否则面板永远无法工作。
- **工作区 ID**：`render/materialize` 需要已注册 `workspaceId`。面板提供手工输入 + 「加载工作区」（`workspaces.list`，需本地 owner 且网关声明该方法）填充 datalist；列表不可用时显示原因并保留手工输入，不伪造可用工作区。
- `grantId` 在 `get/import` 成功后由返回信封自动带入，也可手工修改；`expected revision/hash` 固定取当前选中信封，避免界面拿旧修订重放。

## 6. 验证证据（均实跑）

### 6.1 Wiring 审计

改动前：

```
$ python scripts/audit-wiring.py
[FAIL] B_implemented_no_shipped_consumer: 10 -> 26 新增 16 项
AUDIT_NAME=wiring FAIL        # exit 1
```

改动后：

```
$ python scripts/audit-wiring.py
WIRING_SELFTEST: PASS
WIRING AUDIT  declared=598 rust_impl=941 py_impl=316 modules=79 webui_ship_files=1035 webui_test_files=755
[PASS] B_implemented_no_shipped_consumer: 10（与基线一致）
        [6] pet ... [3] briefProfile ... [1] agent.roles.set
AUDIT_NAME=wiring OK          # exit 0
```

16 项全部不在 B 列表；B 计数 26 → 10（回到基线）。

### 6.2 Typecheck

```
$ cd webui && npm run typecheck
> npm run check:architecture && vue-tsc --noEmit
...
Status kind guard passed: 36 backend kinds == 36 frontend consumers.
exit 0
```

其中 `check:architecture` 含 16 个守卫：架构、聊天安全、颜色、动效、圆角、主题契约/区分/作用域、跨表面 accent、i18n、渠道目录 i18n、RPC 契约、index 注入、启动图 i18n/素材、状态事件。i18n 守卫最终读数：

```
[check-i18n] source scan: 8257 literal key(s) referenced, 0 undefined
[check-i18n] hardcoded CJK in <template>: 34 line(s) in 4 file(s), baseline 34 — no growth
[check-i18n] OK — zh-Hans, ja, fr, de, es at full key parity with en, no English leakage
```

> 过程中出现过一次真实失败：zh-Hans 的 `sessionKeyPlaceholder` 与 en 相同被 i18n 泄漏守卫拦下；已改成含中文的示例值后转绿，未放宽任何守卫。

### 6.3 测试

```
$ cd webui && npx vitest run src/components/settings
Test Files  34 passed (34)
     Tests  218 passed (218)
```

```
$ cd webui && npx vitest run src/composables/setup/useSettingsSection.test.ts src/i18n/i18n.test.ts
Test Files  2 passed (2)
     Tests  43 passed (43)
```

新增的 `SessionSpacePanels.test.ts` 5/5 通过，覆盖：

1. 挂载即调用 `session_refs.formats` + `session_refs.list`；
2. 「解析预览」调用 `session_refs.parse`，「导入文本」调用 `session_refs.importContent`；
3. 「打开」调用 `session_refs.get`；随后缺 `workspaceId` 时点「渲染上下文」**不会**调用 `session_refs.render`，并显示缺参文案；
4. 后端抛错时显示错误码且存在 `role="alert"`，不显示成功；
5. persona 面板挂载调用 `session.persona.get`，「应用人格」调用 `set`（queue:false），「清除覆盖」调用 `clear`。

## 7. 未覆盖边界（如实列出）

1. **未接真实网关跑端到端**：本会话只做了静态审计 + typecheck + mock 单测。参数名来自 `core/src/gateway/session_refs/rpc.rs` / `persona_rpc.rs` 逐字段核对，但没有启动网关执行真实导入/渲染/物化成功路径。
2. **render/materialize 成功路径**依赖真实已注册 workspace 与合法 grant；单测只证明了缺参拒绝和按钮门禁。工作区创建仍由既有 `workspaces.*` 页面负责，本面板不创建。
3. **ZIP / dataBase64 未暴露**：面板只提交粘贴文本（parse 能力本身支持 zip/base64），格式下拉刻意过滤 `zip`；二进制附件导入仍无 UI 入口。
4. **画像列表是前端常量**：没有 profile-list RPC；后端新增画像时前端需同步，否则不会出现在下拉框。未知 ID 会被后端拒绝并显示错误，不会静默回退。
5. **expected revision/hash 不可手改**：始终取当前加载信封。另一个客户端并发修改时，后端返回 `SESSION_REF_REVISION_CONFLICT`，面板如实显示，不自动重试/覆盖。
6. **redact 只用后端默认规则**：API 层保留 `rules` 参数，但 UI 未提供自定义规则编辑器。
7. **未做浏览器截图/E2E**：面板视觉只在既有 settings 测试环境渲染过（mock RPC），没有真机截图。
8. **设置目的地文件未改**：原因见 §2；这是有意为之，不是漏做路由注册。深链为 `/settings/sessionSpace`。

## 8. 改动边界核对

- 新增/修改文件全部在 `webui/src`；报告在 `audit/md-remediation-2026-12-05/reports/`。
- 未编辑 `core/src`（`session_refs` 目录状态未被本会话触碰），未编辑 Rust/Python/配置/脚本。
- 未执行任何 `git checkout/restore/stash/clean`。
- 工作区本来就存在大量其它会话的未提交改动；本报告只声明上表列出的文件与内容。
