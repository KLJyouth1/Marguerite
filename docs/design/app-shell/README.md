# 玛格丽特 APP 跨端壳 · 移动承载可行性评估与脚手架（草案）

- 日期：2026-11-19
- 状态：**评估 + 脚手架草案**。本目录全部文件为设计稿，未接入构建；未改 `gui/src-tauri` 任何生效配置、未改 `core/` / `webui/` / `scripts/`。
- 配套文件：`tauri.mobile.conf.json`（移动壳配置草案）、`capabilities/mobile.json`（移动能力声明草案）、`mouse-cluster-integration.md`（鼠标集群/电脑操控集成规格）。

## 1. 现状事实（只读核对，path:line）

| 事实 | 证据 |
|---|---|
| 主窗口 devUrl 指向回环网关 `http://localhost:18790/control/`，启动页 `splash.html` | `gui/src-tauri/tauri.conf.json:8`、`:25` |
| 前端产物 `webui/dist` 随包分发，由网关回环托管，不开放公网 | `gui/src-tauri/tauri.conf.json:10`、`:78-88`；AGENTS.md §1 |
| 壳以 **库依赖** 方式嵌入整个引擎（`marguerite-core = { path = "../../core" }`），网关在壳进程内起 | `gui/src-tauri/Cargo.toml:32`；`gui/src-tauri/src/lib.rs:21`（`gateway::{self, GatewayState, DEFAULT_PORT}`） |
| 壳依赖一批桌面专属插件：tray-icon / global-shortcut / single-instance / updater / autostart | `gui/src-tauri/Cargo.toml:18-26`；`gui/src-tauri/src/lib.rs`（tray_menu / tray_probe / recovery） |
| 三个 Windows 风格置顶透明覆盖窗（agent-layer / agent-dock / pet） | `gui/src-tauri/tauri.conf.json:27-65` |
| CSP `connect-src 'self' ipc: http://ipc.localhost ws: wss:`，能力 remote 白名单只有 `localhost/127.0.0.1:18790` | `gui/src-tauri/tauri.conf.json:68`；`gui/src-tauri/capabilities/default.json:57-62` |
| 桌面操控真实后端仅 Windows 编译（COM/UIA），非 Windows `desktop.launch` 返回 2401 | `core/src/desktop_automation/mod.rs:27-28`、`:42-43` |
| 远程手机→宿主的协议已**设计定稿但未实现、未注册** | `docs/design/remote-control-protocol.md` 头部状态声明（2026-11-03） |
| `gen/` 仅有 desktop schemas，无 `gen/android` / `gen/apple` | `gui/src-tauri/gen/schemas/`（实测 ls） |

## 2. 可行性结论

**Tauri 2 官方支持 Android/iOS，但「把现有壳原样搬上手机」不可行；可行路径是「移动薄壳 = 远程客户端」。**

- **方案 A（推荐，短期可落地）：移动薄壳 + 局域网远程业务面。**
  手机壳只装一个极简本地启动页（配对/宿主地址输入），配对后加载宿主网关的远程控制面。
  引擎、侧车、桌面操控全部留在 Windows 宿主；手机是「看 + 指挥」端。
  依赖 `remote-control-protocol.md` 的 LAN TLS 远程监听器落地（当前未实现，是最大缺口）。
- **方案 B（不推荐，短期不可行）：引擎随壳上手机。**
  `marguerite-core` 是桌面引擎：进程侧车（pyengine spawn）、COM/UIA、托盘/全局快捷键、
  文件系统布局均按桌面假设写成；**iOS 禁止 spawn 子进程**，Android 后台进程/存储限制同样冲突。
  需要给 core 做大规模平台裁剪——超出本任务所有权（禁碰 core/），列为长期议题。
- **localhost 语义陷阱**：手机上 `http://localhost:18790` 指向手机自身，不是宿主。
  任何「沿用 devUrl 就能跑」的判断都是错的；必须走方案 A 的远程地址或方案 B 的进程内网关。

## 3. 缺口清单（按阻塞程度排序）

| # | 缺口 | 阻塞 | 归属 |
|---|---|---|---|
| G1 | 远程业务面监听器（LAN TLS + 配对/会话/签名）未实现，网关现仅回环 | **硬阻塞**（方案 A 无它不通） | core/gateway（石磐安对齐协议；本任务禁碰） |
| G2 | `gen/android` / `gen/apple` 未初始化（需 `tauri android init` / `tauri ios init`，含 Android SDK/NDK、Xcode 工具链） | 硬阻塞（出包） | gui/src-tauri（本任务禁 cargo tauri，未执行） |
| G3 | 移动入口页（配对/宿主发现/降级提示）不存在；webui 40 视图按桌面 IA 设计，无移动断点审计 | 硬阻塞（体验） | webui（颜可见统筹，本任务禁碰） |
| G4 | 壳 lib.rs 桌面插件与覆盖窗逻辑无 `#[cfg(desktop)]` 分域，移动编译会拉爆 | 硬阻塞（方案 A 需独立移动壳 crate 或 cfg 分域） | gui/src-tauri/src（本任务仅配置/能力所有权，未改；边界：静态走读结论，移动编译未实测，见 G2 未初始化） |
| G5 | CSP 与 capabilities remote 白名单不含远程 https 源（草案已给改法，见两份 json） | 中 | gui/src-tauri 配置（落地时按草案拆分） |
| G6 | bundle.resources（pyengine/btpanel-mcp/scripts 等）与 msi/nsis/updater 均桌面专属，移动需整体剥离 | 中 | 草案已剥离 |
| G7 | 鼠标集群无网关 RPC 门面（现仅 CLI `marguerite mouse cluster`），手机端拿不到 Frame/ClusterEvent 流 | 中（集成规格已给设计，见 mouse-cluster-integration.md） | core/gateway（禁碰，规格回抛） |
| G8 | 移动端 updater/autostart/single-instance 语义不存在，需走商店更新 | 低 | 草案已移除 |

## 4. 脚手架落地方式（防呆）

- `tauri.mobile.conf.json` 是**合并草案**：Tauri 2 按平台自动合并的文件名是
  `tauri.android.conf.json` / `tauri.ios.conf.json`（或 `tauri build --config <path>` 显式指定）。
  落地时把本草案按平台拆成两份放入 `gui/src-tauri/`，**不要**以 `tauri.mobile.conf.json`
  之名直接放进 `gui/src-tauri/`（不会被自动合并，白放）。
- `capabilities/mobile.json` 草案带 `"platforms": ["android", "iOS"]`，落地时放入
  `gui/src-tauri/capabilities/`；桌面 `default.json` 不动（其 55 条自定义 allow-* 权限
  在移动壳中不存在对应 command，照搬即编译红）。
- 两份 json 草案中的 `$comment` / `$comment_*` 字段是**草案注释**，落地进 `gui/src-tauri/` 前必须删除（Tauri 配置/能力反序列化可能拒绝未知字段），占位符 `<DEV_HOST>` / `<PAIRED_HOST>` 同理须替换为配对实值。
- 本次未向 `gui/src-tauri/` 写入任何文件：纯壳守卫与桌面构建不受影响。
  验证：`npm run verify:no-frontend` exit 0（日志 `D:/temp/app-shell-no-frontend.log`）；
  `npm run shell:check` 结果见 `D:/temp/app-shell-shell-check.log`。

## 5. 降级策略（多端一致底线）

1. 宿主不可达 → 移动壳停在本地启动页，给「重扫/手输地址/查看离线缓存」三出口，绝不白屏。
2. 远程面未配对/证书失效 → fail-closed 回配对页（沿用 remote-control-threat-model 的拒绝语义）。
3. 桌面操控类能力在移动端**只读可视化**（帧/事件/回执渲染），写动作一律回宿主执行并走
   `Policy` 二次确认（`core/src/desktop_automation/policy.rs:152`）；手机端永不直接注入键鼠。
4. 非 Windows 宿主：UIA/COM 不注册（`mod.rs:27-28`），移动端能力卡如实显示「不可用」，不造假树。