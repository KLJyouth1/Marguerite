# 编程模式工具链检测：缺的后端接口与接线方案

日期：2026-11-30；状态：设计稿 + 前端诚实修复已做（见 §1），后端接口已实现（见纠错注）。
分支头：`muse-bridge` `836e8f64`（2026-11-30 核查时）。

> 纠错注（2026-11-30，核查头 `e6b8157d`）：后端接口已落地——Tauri 命令 `toolchain_probe`（方案 A）已实现并推送（`a6197c77`），前端诚实修复已推送（`a28da4c6`）。§2 的“仓库里不存在可用的检测通道”是写稿时（`836e8f64`）的核查结论，现已被 `toolchain_probe` 取代；§6 第 1、3 项已定（见各条内注），第 2 项（Windows 实测）仍待做。

## 1. 已做的事（本批，方案 B）

GAP-AUDIT C4（2026-11-29）指出 `CodingWorkspace.vue` 的工具链检测是写死
默认值：Android / 微信写死 `missing`，Web / Desktop 写死 `detected`，
没有任何探测源，`targets` 虽是 props 但没有任何 host 传值。

2026-11-30 复核结论：**仓库里不存在可用的检测通道**，因此不编造命令，
只做最小诚实修复（`CodingWorkspace.vue`，与本文件同批）：

- `ToolchainState` 增加 `'unchecked'`；四个默认卡片全部改为
  `unchecked`，徽章文案为 “Not checked”，详情写明“未探测、未知、
  不是缺失”。
- 清单项在未检测时渲染为 `?`（`target__check--unknown`），不再用
  `✓`/`○` 冒充已核实的状态；默认清单的 `done` 全部为 `false`。
- 终端种子文案里的 “Gradle not detected…” / “toolchain detected…”
  改为 “not checked in this layer”。
- 目标卡片区下方加说明（`target-detection-note`）：“Not checked”
  表示未知、不是缺失；“Missing” 只在探测跑过且确实没找到时才显示。
- host 经 `targets` prop 传入真实探测结果的通路原样保留（`detected` /
  `partial` / `missing` 仍可渲染）。

测试：`CodingWorkspace.toolchain.test.ts`（8 项，见 §5）。

## 2. 为什么判定“没有可用通道”（核查记录，2026-11-30）

| 候选通道 | 核查结果 |
|---|---|
| Tauri `invoke` | `webui/package.json` 没有 `@tauri-apps/api`；`main.ts`、`ChatView.vue` 全文 0 处 `invoke(` / Tauri 引用。webui 现有架构不走 Tauri 命令。 |
| 网关 RPC `doctor.status` | `webui/src/lib/rpc.ts` 注释提到概览页用 `doctor.status`；但其后端 `doctor_check`（`gui/src-tauri/src/lib.rs`）只查 config / api_key / mcp / skills / sandbox / engine，**不含任何工具链**。 |
| Tauri `doctor_check` | 同上。 |
| `lib.rs` 全文检索 | `gradle` / `simctl` / `xcrun` / `wechat` / `node --version` / `npm --version` / `which ` 均为 0 命中；`Command::new` 仅用于开机自启注册表与打开 URL。 |
| `webui/src/capabilities/packs/store.ts`、`registry.ts` | `detect` / `doctor` / `toolchain` 0 命中（`detectPackIntent` 只是意图识别）；`registry.ts` 反而证实 `packs.execute` 的 image 分支缺失。 |
| `webui/src/stores/rpc.ts` | 只有 WS 网关 `call(method, params)`；无工具链相关方法。 |
| webui composables | `useDoctor.ts` / `doctor.ts` / `lib/tauri.ts` / `useTauri.ts` 均不存在。 |

结论：真实探测需要**新增**后端接口（二选一，见 §3），不是“接一下现成的”。

## 3. 缺的后端接口（二选一）

### 方案 A（推荐）：Tauri 命令 `toolchain_probe`

前端经 `@tauri-apps/api` 的 `invoke('toolchain_probe')` 调用。需同时做：

1. `webui/package.json` 增加 `@tauri-apps/api` 依赖；
2. `gui/src-tauri/src/lib.rs` 新增 `#[tauri::command] fn toolchain_probe()`
   并注册进 `generate_handler!`；
3. `capabilities/default.json`（或对应 capability 文件）补 allow 项，
   否则 release 下会报 `not allowed by ACL`（lib.rs 补丁已有同类前科，
   见 `LIBRS-PATCH.md`）；
4. 在 Windows 本机先实测每条探测命令，再接线（见 §4）。

### 方案 B：网关 RPC `toolchain.status`

Rust core 实现同名只读方法，前端走现有 `rpc.call('toolchain.status')`。
优点是不用给 webui 加 Tauri 依赖；缺点是 core 改动面更大，且与
`packs.execute` 未实现是同一类“core 缺方法”问题（GAP-AUDIT C3），
建议与 C3 合并决策。方法名以后缀 `.status` 结尾，可进
`webui/src/lib/rpc.ts` 的只读重放白名单（`_isReplaySafeMethod`）。

### 返回形状（两方案共用）

```ts
interface ToolchainProbeResult {
  probedAt: string // ISO 时间
  targets: Array<{
    id: 'android' | 'wechat' | 'ios' | 'web'
    state: 'detected' | 'missing' | 'partial' | 'unsupported'
    detail: string // 人话，如 "Gradle 8.5 found on PATH"
    version?: string // 探测到的版本号，没有则省略
    checks: Array<{ label: string; done: boolean }>
  }>
}
```

- `unsupported` 是新增状态：平台根本不支持该目标时用（见 §4），
  不得用 `missing` 冒充。前端接入时需把 `ToolchainState` 再扩展
  `'unsupported'`，徽章文案 “Not supported”，样式走中性灰。
- 单个目标探测超时（建议每目标 10s）或失败时，该目标返回
  `state` 保持旧值、前端仍显示 `unchecked` 并在 `detail` 写明
  失败原因；**失败绝不能写成 `missing`，超时绝不能写成 `detected`**。
- 前端由 ModesView 作 host，在进入 coding 模式时调一次（并提供
  手动“重新检测”入口）；结果经现有 `targets` prop 传入
  `CodingWorkspace`，不改组件内部状态机。

## 4. 每个目标的探测办法（候选命令，需 Windows 实测确认）

| 目标 | 探测办法（候选） | 平台注意 |
|---|---|---|
| Android | `gradle --version`（PATH 内）；无则查 `ANDROID_HOME` / `ANDROID_SDK_ROOT` 下的 gradle；模拟器另查 `emulator -list-avds` | Windows 上 `gradle` 常不在 PATH，需同时查默认安装位置与环境变量，实测后定 |
| Web / Desktop | `node --version` + `npm --version`；webui 源码是否在场由宿主直接判断（不是探测命令） | — |
| WeChat | 查微信开发者工具是否安装（安装目录 + CLI 是否可执行） | 安装路径因版本与安装方式而异，**候选路径一律需在 Windows 本机实测确认后才能写进代码**，不得凭记忆写死 |
| iOS | `xcrun simctl list`（仅 macOS） | Windows / Linux 上直接返回 `unsupported`，文案写“iOS 模拟器只在 macOS 上可用”，不得写“未安装” |

## 5. 验证

- 本批前端修复的测试：`CodingWorkspace.toolchain.test.ts`，8 项——
  四卡默认全为 “Not checked”；默认不渲染 Detected / Missing /
  Partial；详情写 “unknown, not missing”；清单 12 项全为 `?`；
  检测未接线说明存在；终端种子无探测断言；host 传入的真实结果
  仍可渲染（Missing / Detected）；切换项目仍正常。
- 独立 harness 实测（2026-11-30，复用设计 lane 的 node_modules，
  组件与测试均为交付的精确文件）：vitest **8/8 通过**；vue-tsc
  **0 报错**。
- 后端接口实现后，在 Windows 本机补做：每条探测命令实测 →
  `cargo check` / `cargo test`（方案 A）或网关定向测试（方案 B）
  → 真机上四个目标卡片各跑一次（全检出 / 部分缺失 / 超时）。

## 6. 仍需 Noah / Windows 做的事

1. 定方案 A 还是方案 B——已定方案 A（Noah，2026-11-29 18:29 PST），并已实现推送（`a6197c77`）。
2. Windows 本机实测 §4 的每条探测命令（含微信开发者工具的实际
   安装路径），确认后再写进后端代码。
3. 若选方案 A，确认是否接受给 webui 增加 `@tauri-apps/api` 依赖，以及 capability allowlist 的补法——已接受并已落地（`webui/package.json` 加 `@tauri-apps/api: ^2`，`capabilities/default.json` 加 `allow-toolchain-probe`，`build.rs` 加 `toolchain_probe`，均在 `a6197c77`）。
4. iOS 目标在 Windows 上永远是 `unsupported`——这是平台事实，不是缺陷；是否在 Windows 版里隐藏 iOS 卡片，由 Noah 定——Noah 原话是“用户定”，Muse 按此理解为交给最终用户决定（加设置开关，默认显示、用户自己能隐藏），如 Noah 意思是他本人定、请他纠正（2026-11-29 晚授权记录）。
