# 设备控制接线修复（2026-11-30 P7）

- 批次：bf04962e 已推的设备控制（`useDeviceControl.ts` + `device_control.rs`）的接线修复。
- 方法：逐行对读前端 `webui/src/composables/useDeviceControl.ts` 与后端
  `gui/src-tauri/src/device_control.rs` 各 14 个命令的签名与返回体。
- 状态：前端已修通并通过独立 harness（`useDeviceControl.test.ts` 39/39，
  vue-tsc 0 报错）；后端接线仍断着，见 §3。

## 1. 修好的三处断点（都在前端，后端一字未动）

### 1.1 invoke 参数名：camelCase → Rust 形参原名（snake_case）

Tauri invoke 按 Rust 形参名精确反序列化。旧 `deviceArgsFor` 发的是
`sessionId` / `expectTitleContains` / `approvalId`，后端形参是
`session_id` / `expect_title_contains` / `approval_id`——每次调用都会
因缺字段直接失败。新版只传 Rust 声明的参数：

| 动作 | 新参数（与 Rust 签名逐条对过） |
|---|---|
| window-list / screenshot | `{ session_id }` |
| window-activate | `{ session_id, pid, expect_title_contains }` |
| window-minimize | `{ session_id, pid }` |
| window-close | `{ session_id, pid, target, approval_id }` |
| mouse-move | `{ session_id, x, y }` |
| mouse-click | `{ session_id, x, y, expect_title_contains }` |
| key-type | `{ session_id, text }` |
| file-read | `{ session_id, path }` |
| file-write | `{ session_id, path, text, approval_id }` |
| file-delete | `{ session_id, path, approval_id }` |
| device_control_start | `{ project_root, allowed_apps }` |
| device_control_stop / device_action_stop | `{ session_id }` |

另：`approval_id` 在 Rust 侧是必填 `String`，缺失时前端传 `''`
（后端验审批会明确报“审批记录不存在”，而不是反序列化类型错）；
门禁已保证 L2/L3 执行前必有已批准记录，见 1.3。

### 1.2 `device_window_list` 的返回体映射

`device_window_list` 返回 `Vec<DeviceWindowView>`，不是
`DeviceCommandResult`——旧 `execute()` 经 `mapDeviceResult` 会一律判
“非法返回体”，列窗口永远跑不通。新增 `mapDeviceWindowList`：
校验数组与每条 `{ pid, processName, title }`（Rust 侧
`#[serde(rename_all = "camelCase")]`），合法时窗口列表进
`result.data.windows`，非法时判失败不编造。

### 1.3 会话生命周期 + 审批 id 回填

- 旧版前端没有任何地方建会话，`sessionId` 只能靠宿主从 options 塞入。
  新增 `startSession(projectRoot, allowedApps, invoke)`（调
  `device_control_start`，从返回 `data.sessionId` 取 id 存入 ref）与
  `endSession(invoke)`（调 `device_control_stop`，成功才清空 id，
  失败保留以便重试）；`canExecute` 在会话未开始时直接拒绝。
- 旧版 `execute` 不回填审批 id：宿主只调 `markApprovalGranted` 的话，
  调用时 `approvalId` 仍是空，后端验审批必然拒绝。新版 `execute`
  在 L2/L3 时把已批准记录的后端 `approvalId` 回填进本次调用。
- allowlist 只卡 L1 及以上：设计稿 §1 的 L0（观察）前提只有“控制会话
  进行中”，列窗口/截图的目标本来就不是单个应用（“全部窗口”“主屏”），
  卡它等于让 L0 永远跑不通；Rule of Two 把 L0 升到 L1 后按升级后分级判。

## 2. 核对通过、未动的部分

- 动作分级 L0–L3、Rule of Two 升级、审批队列（只记“已请求”）、
  `canExecute` 门禁、接管/停止本地同步、超时与返回体校验：与
  `device_control.rs` 的 `tier_of` / `escalated_tier` /
  `verify_approval` 语义一致，未发现断点。
- 响应侧：`DeviceCommandResult` 是 `#[serde(rename_all = "camelCase")]`，
  前端 `mapDeviceResult` 读 `screenshotBefore` 等 camelCase 字段是对的。
- `AuditLedger` / `useDeviceAudit`：只渲染 props 传进来的真实记录，
  无伪造；`PhoneControlPanel`：状态只来自 props，未授予不显示为已授予；
  `WebAppTester`：无 runner 时断言全 `not-run`；`TaskHeartbeatBar`：
  只发事件不调度。以上均未发现断点，未改。

## 3. 仍断着（不在本次修复内，须 Windows / 宿主合并）

1. **`device_control.rs` 未接入 lib.rs**：`mod device_control`、
   14 个命令进 `invoke_handler`、build.rs `AppManifest::commands`
   清单、`capabilities/default.json` 的 `allow-*` 权限，四处都没加
   （设计稿写明由宿主合并时做）。不加这四处，前端 invoke 会报
   “命令不存在 / 不允许”。补法见
   `docs/design/browser-device-wiring-2026-11-30.md` §3。
2. **`approval_decide` 的批准未写入设备命令的审批存储**：
   `verify_approval` 永远报“审批存储未接线”，L2/L3 命令拒绝执行——
   这是故意的 fail-closed，不是 bug；合入前不要绕过。
3. **Rust 未编译**：`cargo check` / `cargo test` 须在 Windows 本机跑；
   PowerShell 脚本引号与 .NET API 签名以 Windows 实测为准。
4. **浏览器控制后端命令不存在**：`browser_control_*` /
   `webapp_test_run` 连 `.rs` 文件都没有；前端已诚实标 `backendWired=false`
   且开始控制/打开标签页禁用，本次不伪造后端。
5. **面板未挂载**：`BrowserControlPanel` / `DeviceControlBar` /
   `TaskHeartbeatBar` / `AuditLedger` / `WebAppTester` 在任何视图里都
   没被挂载（ModesView 也没有）；挂载点位见
   `docs/design/browser-device-wiring-2026-11-30.md` §2。

## 4. 验证

- 独立 harness（p7-early/harness，复用 review/harness 的 vitest 配置）：
  `useDeviceControl.test.ts` **39/39 通过**（旧 29 个用例全保留并更新
  期望值，新增 10 个：snake_case 参数、窗口列表映射、会话生命周期、
  L0 allowlist、审批 id 回填）。
- `vue-tsc --noEmit`：0 报错（harness 内含桥上已推文件的本地副本，
  仅作类型检查支撑，不在推送清单内）。
- 未跑：`cargo check / cargo test`（Rust 未编译，待 Windows）、
  真机验证（待 Windows）、仓库级 typecheck 与全量门禁（待完整检出）。
