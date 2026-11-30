# 浏览器控制模式与设备系统操控：接线审计（2026-11-30 P7）

- 核对基准：桥头 `09b870dc`；设计稿 `browser-control-mode-2026-11-30.md`、
  `device-control-2026-11-30.md`（桥上原文）与已推代码逐行对读。
- 已推代码来源：`bf04962e` 批（14 个组件/composable/测试 + `device_control.rs` +
  `ModesView.vue`），本地 staging 副本与桥上回读逐字节一致。
- 结论：前端状态机与诚实边界基本完整，修通 3 处真断点（见
  `device-control-wiring-fix-2026-11-30.md`）；后端接线与面板挂载仍断着，
  本稿只给补法，不伪造已接线。

## 1. 链路核对表（入口 → 操作 → 后端/能力 → 结果 → 反馈 → 状态更新）

| 链路 | 结论 |
|---|---|
| 控制权状态机（`useAgentControl`：idle/running/paused/user-control，接管/停止本地同步、重复接管幂等、交还不凭空恢复任务） | ✅ 通。纯函数 + 响应式包装，测试覆盖。 |
| `BrowserControlPanel`：未接线时开始控制/打开标签页禁用并明示原因；横幅只在 running 后才显示“正在控制” | ✅ 通。`backendWired=false` 默认，`onStart`/`onOpenTab` 双重守卫。 |
| `TaskHeartbeatBar`：预定任务/Heartbeat/今日任务只展示 + 发事件，不调度、不伪造“已跑过” | ✅ 通。节流纯函数 `shouldFireHeartbeat` 规则完整。 |
| `WebAppTester`：无 runner 时断言全 `not-run`，报告 null；有 runner 才映射结果 | ✅ 通。`mapRunnerResults` 校验映射，未知 id 丢弃。 |
| `useDeviceControl` 分级/升级/审批队列/门禁 | ✅ 通（修后）。见修复文档 §1。 |
| `useDeviceControl.execute` → Tauri 命令 | ⚠️ 前端已修通，**后端未接线**：`device_control.rs` 未进 lib.rs（§3）。 |
| `device_window_list` 返回映射 | ✅ 通（修后）。旧版一律判非法返回体。 |
| 会话生命周期（`device_control_start/stop`） | ✅ 前端已补（修后）；后端命令未接线，宿主须按 §4 顺序调用。 |
| `AuditLedger` / `useDeviceAudit` | ✅ 通。只渲染真实记录；回放只看不重做。 |
| `PhoneControlPanel`（App 端 P0–P2，P3 明确不做） | ✅ 通。状态只来自 props；P3 写明“Marguerite 不做这个”。 |
| 浏览器控制后端命令（`browser_control_*` / `webapp_test_run`） | ❌ 不存在。前端诚实标未接线，本次不伪造。 |
| 面板挂载（ModesView 右侧 rail / CodingWorkspace） | ❌ 未挂载。任何视图都没 import 这 5 个组件，见 §2。 |
| `approval_decide` → 设备审批存储 | ❌ 未合入。后端 fail-closed，L2/L3 拒绝执行是故意的。 |

## 2. 面板挂载补法（宿主合并时按点位接，不要整页重写）

设计稿 §6 的集成点至今未做。宿主在合并时做以下三处（以桥头
`ModesView.vue` 为准，先读头版本再贴，不要直接覆盖整文件）：

1. **ModesView 右侧 rail**（三模式共用）：

```vue
<script setup lang="ts">
import BrowserControlPanel from './BrowserControlPanel.vue'
import DeviceControlBar from './DeviceControlBar.vue'
import TaskHeartbeatBar from './TaskHeartbeatBar.vue'
import AuditLedger from './AuditLedger.vue'
</script>

<!-- rail 内，与现有内容并列 -->
<BrowserControlPanel :mode="mode" :tasks="agentTasks" :backend-wired="false"
  @control-changed="onBrowserControlChanged" @open-tab="onOpenTab" />
<DeviceControlBar :mode="mode" :backend-wired="false" :allowed-targets="allowedTargets"
  scope-label="未指定项目"
  @control-changed="onDeviceControlChanged" @approval-decided="onApprovalDecided"
  @stop-device-action="onStopDeviceAction" />
<TaskHeartbeatBar :scheduled-tasks="scheduledTasks" :today-tasks="todayTasks"
  :heartbeat="{ intervalMinutes: 30, lastRunAt: lastHeartbeatAt, enabled: true }"
  @run-task-now="onRunTaskNow" @heartbeat-now="onHeartbeatNow"
  @toggle-heartbeat="onToggleHeartbeat" @toggle-today-task="onToggleTodayTask" />
<AuditLedger :entries="deviceAuditEntries" @replay-entry="onReplayEntry" @clear-ledger="onClearLedger" />
```

   注意：`backendWired` 先传 `false`（后端命令落地后再传 `true`）；
   任务/心跳/审计数据由宿主从真实来源（后端返回、调度器、台账）提供，
   没有就传空数组，不要编数据。`AuditLedger` 的 `entries` 只接受
   `useDeviceAudit` 产出的真实条目；`TaskHeartbeatBar` 的 `heartbeat`
   是 `{ intervalMinutes, lastRunAt, enabled }`（`lastRunAt` 为 ISO
   字符串或 null，无则写“尚未运行过”，不编造）。

2. **CodingWorkspace 的 web 目标卡片内**：嵌 `WebAppTester`，
   `targetUrl` 取当前 web 应用地址，`assertions` 由宿主按项目生成，
   `runner` 待 `webapp_test_run` 落地后注入；落地前保持未接线展示。

3. **App 端设置/权限页**：挂 `PhoneControlPanel`，权限状态由宿主经
   平台 API 实读后传入，面板不自报。

## 3. Rust 接线补法（`device_control.rs`，宿主合并时做，须 Windows 编译验证）

`device_control.rs` 文件头“接入 lib.rs 时的待办”原文照录：

1. `mod device_control;` + 把 14 个命令加进 `invoke_handler`
   （命令名见文件内 `DEVICE_COMMANDS` 常量）。
2. build.rs `AppManifest::commands` 清单 + `capabilities/default.json`
   的 `allow-*` 权限，两处同步加 14 条（缺一即在 release 下报
   `Command ... not allowed by ACL`，toolchain_probe 已验证过这个坑）。
3. 把 `approval_decide` 的批准写入 `DeviceControlState` 的审批存储，
   否则 `verify_approval` 永远报“审批存储未接线”。

另：`lib.rs` 侧 `approval_decide` 与设备命令共用同一审批存储时，
动作指纹（kind + target）必须一致；会话结束与 `device_action_stop`
须作废全部未用审批（Rust 侧已实现，调用方按顺序调即可）。

## 4. 宿主调用顺序（后端接线完成后）

```
startSession(projectRoot, allowedApps, invoke)   // device_control_start
  → control.start('device-session')              // 本地状态机
  → execute(action, invoke)                      // 每次先过 canExecute 门禁
  → stopAll() + endSession(invoke)               // 本地停止 + 后端结束会话
```

L2/L3 的审批流：`requestApproval(action)` → 宿主弹审批卡 →
`approval_decide` 批准 → 宿主调 `markApprovalGranted(requestId, approvalId)` →
`execute` 自动回填该 `approvalId`。前端说“已批准”不算数，后端
`verify_approval` 再验一遍（存在、已批准、未使用、未过期 5 分钟、
动作指纹一致），通过才执行，一次失效。

## 5. 仍须 Windows / Noah 的事

- `cargo check` / `cargo test`（`device_control.rs` 内含 `#[cfg(test)]`
  单元测试：坐标校验、SendKeys 转义、审批验证、路径越界拒绝）。
- 真机验证：窗口枚举/激活/点击落点、截图存盘、文件删改、PowerShell
  超时 kill；macOS 无障碍权限与 Windows UAC 行为分平台实测。
- 浏览器控制后端命令（`browser_control_*` / `webapp_test_run`）本身
  的实现与 Windows 真机验证；`webapp_test_run` 落地前 `WebAppTester`
  保持未接线。
- 截图存证保留期 30 天待 Noah 定；台账导出不打包截图（除非用户明确勾选）。
