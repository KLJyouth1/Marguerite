# 设备与系统操控 — 交付说明（review）

- 日期：2026-11-30
- 来源：Noah 追加的方向——桌面端和 App 对设备与系统的操控（电脑桌面
  操控、第三方软件操作），参考“代理操作 + 控制权交接”的设计，但只作
  参考：本批先想清楚什么才是真正适合、合适、有先见之明的优秀现代设计，
  再真实完整落地，不只写设计稿。
- 状态：**全部 staged，未推送，未改仓库既有文件，未创建账号，未发真实
  请求，未写真实密钥**
- 设计稿：`docs/design/device-control-2026-11-30.md`

只借鉴通用交互模式（代理侧栏、任务卡片、控制权交接、顶部控制提示条、
任务与心跳栏），绝不复制 Muse 的图片、字体、代码、文案与商标；
Mallow 仍是 Marguerite 自己的原创角色。“Heartbeat”这个产品名不搬进
Marguerite 界面（复盘 §5.6 红线），本批只用“定时任务”这个通用词。

## 一句话结论

操控能力按“不可逆程度”分级（L0 观察 / L1 本地可逆 / L2 本地不可逆 /
L3 对外·敏感），越不可逆离用户的眼睛越近：L2/L3 每次都进审批卡，
没有审批记录后端就拒绝执行；控制权复用浏览器控制模式的同一套状态机，
接管/停止本地同步、永不等待后端；每条操作只记真实发生的，进可回放的
审计台账。

## 文件清单

| 文件 | 说明 |
|---|---|
| `docs/design/device-control-2026-11-30.md` | 设计稿：① 为什么选这个控制粒度 ② 三条备选路线对比 ③ 三层定位（API 优先 / 无障碍其次 / 纯视觉最后） ④ 五层安全边界 ⑤ Rust 命令表与审批验证 ⑥ 前端复用扩展 ⑦ App 端 P0–P3 ⑧ 与现有机制关系 ⑨ 集成点 ⑩ 遗留风险 |
| `gui/src-tauri/src/device_control.rs` | Tauri 命令：14 个 async 命令（会话、窗口、鼠标键盘、截图、文件），零新依赖（Windows 上走 PowerShell + user32/.NET），审批存储再验、路径越界拒绝、凭证目录 deny-read、删文件先进应用内回收站；含 `#[cfg(test)]` Rust 单元测试（未编译、未跑过） |
| `webui/src/composables/useDeviceControl.ts` | 复用并扩展 `useAgentControl`：L0–L3 分级 + Rule of Two 升级（参数来自屏幕升一档）+ 审批队列（只记“已请求”，批准是后端事实）+ 执行门禁 `canExecute` + 注入式 invoke 执行（超时 + 返回体校验，永不抛错） |
| `webui/src/composables/useDeviceAudit.ts` | 审计台账纯逻辑 + composable：只记真实操作；`done` 的硬证据是真实后端返回 + L2/L3 审批记录（缺审批降级为未执行）；缺截图只标“无截图存证”不降级；回放只看不重做；追加式、上限 200 条 |
| `webui/src/components/marguerite/DeviceControlBar.vue` | 控制条：常驻状态（谁在控制、控制范围）、随时一键接管/停止、当前操作、审批卡入口（“允许一次”只发事件，不在前端写成已批准） |
| `webui/src/components/marguerite/AuditLedger.vue` | 审计台账：时间/动作/目标/分级/审批记录/操作前后截图/结果，分级与结果筛选，只看不重做的回放视图 |
| `webui/src/components/marguerite/PhoneControlPanel.vue` | App 端权限通道界面草稿：P0–P3 分级展示，状态只来自 props，P3 明确写“Marguerite 不做这个”，“去系统设置开启”只发事件 |
| `webui/src/components/marguerite/phoneControl.ts` | PhoneControlPanel 的纯逻辑（`<script setup>` 内不能有值导出，故单列模块；McpCatalog 已踩过这个坑） |
| `webui/src/composables/useDeviceControl.test.ts` | 状态机与分级测试（28） |
| `webui/src/composables/useDeviceAudit.test.ts` | 台账诚实性测试（19） |
| `webui/src/components/marguerite/DeviceControlBar.test.ts` | 控制条测试（8，DollCompanion 用 stub） |
| `webui/src/components/marguerite/AuditLedger.test.ts` | 台账测试（9） |
| `webui/src/components/marguerite/PhoneControlPanel.test.ts` | App 面板测试（8，DollCompanion 用 stub） |
| `webui/src/components/marguerite/tokens.ts` | **原样拷贝**（已推送的 batch-3 版本）：三件组件复用同一份 mode tokens；不是本批新写 |
| `webui/src/components/marguerite/DollCompanion.vue` | **原样拷贝**（已推送的 batch-3 版本）：仅供 harness 自包含；不是本批新写 |
| `harness/` | 独立验证 harness（与浏览器控制模式同一套，已验证模式） |

**没有改动的文件**：`CodingWorkspace.vue` / `ModesView.vue` /
`BrowserControlPanel.vue` / `useAgentControl.ts` 的已 staged 副本一律未动。
`useDeviceControl` 是包一层扩展，不改原文件。集成点只写在设计稿 §9。

## 测试结果（独立 harness，2026-11-30 实跑）

```bash
cd review/harness && npm test && npm run typecheck
```

- **vitest：127/127 通过**（10 个文件；本批新增 72 个，原有 55 个全部仍通过）
  - `useDeviceControl.test.ts` 28：分级（删文件 L2 必须进审批、列窗口 L0 不进审批、付款 L3 无设备命令）、Rule of Two 升级（屏幕来源的点击 L1→L2）、审批 5 分钟有效期、返回体校验、门禁（未接线/不在 running/目标不在 allowlist/L3/L2 无审批均拒绝、批准后放行）、审批拒绝后状态、控制权（接管/停止同步、重复接管幂等、交还、stopAll 作废待批）、注入式执行（成功、门禁拒绝不调 invoke、未注入 invoke、超时/抛错/非法返回体）
  - `useDeviceAudit.test.ts` 19：`done` 的硬证据（L2 无审批降级为未执行、L1 无截图保留 done 但标证据缺口、denied 须写原因）、只记真实操作（未执行记 not-executed、失败记 failed）、追加式上限 200、筛选、汇总、回放只看不重做、composable 全流程
  - `DeviceControlBar.test.ts` 8：未接线诚实态（说明 + 开始禁用 + 无控制条）、开始/暂停/继续/接管/交还/停止全流程、顶部提示条接管、审批卡“允许一次”只发事件（前端不写成已批准）、拒绝移出待批列表
  - `AuditLedger.test.ts` 9：汇总、条目渲染（L2 无审批写“无审批记录”）、有/无截图展示（无截图写“无截图存证”）、空态、分级/结果筛选、回放视图与关闭、清空只发事件
  - `PhoneControlPanel.test.ts` 8：未接线诚实态、P0–P3 分级展示、状态只来自 props、开启按钮只发事件不改权限、已授予显示可撤销、P3 明确不做且无开启按钮、控制权交接
- **vue-tsc：0 报错**（`npm run typecheck`，exit 0）
- **Rust**：本机 VM 无 Rust 工具链，**未编译、未跑过**；只做了括号平衡
  检查（0/0，含 raw string 与跨行字符串的状态机扫描）。文件内含
  `#[cfg(test)]` 单元测试 10 个（分级表、Rule of Two 升级、审批验证、
  路径越界、凭证目录、坐标校验、SendKeys 转义、注入指令拒绝、base64
  形状），须在 Windows 上 `cargo test` 跑。

注意：以上只验证了前端状态机与组件渲染（jsdom）及 Rust 文件的括号
平衡，**未实测真机、未编译 Rust**；仓库级 `npm run typecheck`（含架构
守卫）与全量门禁须在完整检出上跑。

## 集成点（宿主合并时接线，本批不改既有文件）

1. **ModesView 右侧 rail**（三模式共用，与 `BrowserControlPanel` 并列）：
   挂 `DeviceControlBar`（`backendWired` 先传 `false`）与 `AuditLedger`；
   `control-changed` 接后端通知，`approval-decided` 接 `approval_decide`
   （批准后宿主须调 `device.markApprovalGranted` 填入后端 approvalId），
   `stop-device-action` 接 `device_action_stop`。
2. **lib.rs 接线**（三处，见 `device_control.rs` 文件头待办）：`mod
   device_control` + 14 个命令进 `invoke_handler`；build.rs
   `AppManifest::commands` + `capabilities/default.json` 的 `allow-*`
   两处同步加 14 条（命令名见 `DEVICE_COMMANDS`，slug 为下划线换连字符）；
   把 `approval_decide` 的批准写入 `DeviceControlState` 的审批存储，
   否则 L2 命令一律报“审批存储未接线”并拒绝执行（fail-closed）。 <!-- WALL-CLAIM-OK: 设计稿内部的范围表述，非实现覆盖率结论；实现完成度以 verify.sh 门禁实测为准 -->
3. **CodingWorkspace**：工具链探测已接线后，窗口管理可用于“激活微信
   开发者工具 / Android 模拟器窗口”——目标应用必须进 allowlist，
   激活是 L1，关闭是 L2（需审批）。
4. **App 端**：`PhoneControlPanel` 挂在 App 的设置/权限页；权限状态由
   宿主经平台 API 实读后传入，面板不自报。
5. **审计台账存储**：前端条目 key 另起 `marguerite.device.audit.v1`
   （本批不写存储逻辑）；后端台账由 `DeviceControlState` 的内存 vec
   起步，持久化待定。

## allowlist 补法（不直接改桥上文件，只写补法）

build.rs `tauri_build::Attributes::new().app_manifest(...commands(&[...]))`
清单里加（与 toolchain_probe 同款注释写法）：

```rust
// 设备与系统操控（DeviceControlBar / AuditLedger）：前端经 invoke 调用。
// 只注册命令、不加 ACL 时 release 会回 `Command ... not allowed by ACL`；
// 这里和 capabilities/default.json 必须同时声明。
"device_control_start",
"device_control_stop",
"device_window_list",
"device_window_activate",
"device_window_minimize",
"device_window_close",
"device_mouse_move",
"device_mouse_click",
"device_key_type",
"device_screenshot",
"device_file_read",
"device_file_write",
"device_file_delete",
"device_action_stop",
```

`capabilities/default.json` 的 `permissions` 里加：

```json
"allow-device-control-start",
"allow-device-control-stop",
"allow-device-window-list",
"allow-device-window-activate",
"allow-device-window-minimize",
"allow-device-window-close",
"allow-device-mouse-move",
"allow-device-mouse-click",
"allow-device-key-type",
"allow-device-screenshot",
"allow-device-file-read",
"allow-device-file-write",
"allow-device-file-delete",
"allow-device-action-stop"
```

## 遗留风险（诚实边界）

- **Rust 未编译。** 本批 Rust 代码只写了、没编译过；Windows 上须先
  `cargo check` / `cargo test`（10 个 `#[cfg(test)]` 单元测试），再谈接线。
  PowerShell 脚本的引号与 .NET API 签名以 Windows 实测为准；VM 上连
  `rustfmt`/`cargo` 都没有，语法只做了括号平衡检查。
- **真机验证待 Windows/macOS。** 窗口枚举、激活、点击落点、截图存盘、
  文件删改、PowerShell 超时 kill，均须在 Windows 本机实测；macOS 的
  无障碍权限（系统设置 → 隐私与安全性 → 辅助功能）与 Windows 的
  UAC 行为各不相同，须分平台实测；非 Windows 平台命令返回
  `unsupported`（平台事实）。
- **无障碍权限需用户在系统设置里授予。** UIA/AX 定位层落地前，点击
  只能靠“窗口标题校验 + 新鲜截图坐标”，精度有限；不要在文档里把
  视觉点击写成精确操作。
- **截图存证的存储与隐私边界。** 截图默认只存本地应用数据目录
  （`device-control/screenshots/`），不上传、不进仓库；保留期默认
  30 天（待 Noah 定）；台账导出时截图只给本地路径，不打包进导出文件，
  除非用户明确勾选；清空台账必须同时清截图；删文件先进应用内回收站
  （`device-control/trash/`，30 天后清），不是直接永久删除。
- **`approval_decide` 的接线点未合入。** 设备命令验审批所读的存储，
  须由 lib.rs 侧把 `approval_decide` 的批准写入同一存储；合入前，
  后端验审批会返回“审批存储未接线”，命令拒绝执行——这是故意的
  fail-closed，不是 bug。
- **i18n**：新组件文案为中文硬编码，与仓库现有组件（McpCatalog 的已知
  缺口）同款技术债，待仓库级 i18n 补齐时一并抽 key。
- **控制权 ≠ 服务授权。** 设备控制不授予任何 MCP 服务调用权；L3 涉及
  服务调用时必须先过 MCP 授权状态机（目前 `canCallService()` 全 false），
  未授权明确拒绝。本批不写任何授权状态，不伪造 `authorized`。
- **L3 没有设备命令。** 发消息/下单/付款/登录/提交表单不走设备命令，
  前端门禁直接拒绝，后端也没有对应的命令；走 MCP 服务通道 + 授权门。
- **`packs.execute` 的前提已纠正。** RPC 本身存在（2026-11-29 受托一路
  核实：`methods.rs:346` 在 ASYNC_ONLY_METHODS 表里，分发到
  packs_execute），断的是 run_pack.py 无 image-design 分支与 registry
  的 declared 状态；设计稿 §8 已按此纠正，不再写“RPC 未实现”。
