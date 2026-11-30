# 工具链探测 `toolchain_probe`：实现说明（2026-11-30）

> 状态：实现 + 前端接线已做，**已推送（`a6197c77`，2026-11-30 03:14 UTC）、未编译**。Rust 侧只做了静态核查
> （见 §6），`cargo check` / `cargo test` 必须在 Windows 本机跑。
> 基线：`muse-bridge` `04471bd8`（第 12 批之后）。
> 前置决策：Noah 已定方案 A（Tauri 命令），并接受加 `@tauri-apps/api`
> 依赖与补 capability allowlist。

## 0. 改了什么（共 10 个文件）

| 文件 | 改动 |
|---|---|
| `gui/src-tauri/src/lib.rs` | +522 行：新增 `#[tauri::command] async fn toolchain_probe`（四目标并发探测）+ 返回类型 + 探测 helper + 4 个回归测试；相对分支只改这一文件（3 处纯插入，0 删除/替换） |
| `gui/src-tauri/capabilities/default.json` | permissions 末尾加 `"allow-toolchain-probe"` |
| `gui/src-tauri/build.rs` | `tauri_build` 的 commands 清单末尾加 `"toolchain_probe"`（不加则 release 构建的 ACL 生成不含它） |
| `webui/package.json` | dependencies 加 `"@tauri-apps/api": "^2"`（与后端 Tauri 2.x 匹配，未升大版本） |
| `webui/package-lock.json` | `npm install --package-lock-only` 生成：只新增 `node_modules/@tauri-apps/api` 2.13.0（含 integrity），其余 0 改动 |
| `webui/src/composables/useToolchainProbe.ts` | 新增：invoke + 30s 总超时 + 返回体校验 + 合并进卡片的纯函数 |
| `webui/src/composables/useToolchainProbe.test.ts` | 新增 8 项测试 |
| `webui/src/components/marguerite/CodingWorkspace.vue` | 918 → 988 行：挂载时自动探测（无 host targets 时）+ 手动“Re-check”+ `unsupported` 状态与样式 |
| `webui/src/components/marguerite/CodingWorkspace.toolchain.test.ts` | 8 项保留（1 项文案断言随接线更新，见 §5）+ 新增 4 项 |
| 本文件 | 实现说明 |

## 1. 后端：命令与返回形状

`#[tauri::command] async fn toolchain_probe() -> Result<ToolchainProbeResult, String>`，
注册进 `generate_handler!`（`doctor_check` 之后）。返回形状与设计稿
`toolchain-detection-2026-11-30.md` §3 一致，并按任务要求补了 `unchecked`：

```ts
interface ToolchainProbeResult {
  probedAt: string // ISO 8601 UTC，如 2026-11-30T00:53:20Z（std-only 生成，无 chrono 依赖）
  targets: Array<{
    id: 'android' | 'wechat' | 'ios' | 'web'
    state: 'detected' | 'missing' | 'partial' | 'unsupported' | 'unchecked'
    detail: string
    version?: string // 探测到的版本号，没有则省略
    checks: Array<{ label: string; done: boolean }>
  }>
}
```

- 四目标用 `tokio::join!` 并发探测，每目标 10s 超时（`tokio::time::timeout` +
  `kill_on_drop(true)`，超时即 kill 子进程）。最坏总耗时约 10s。
- 命令是 async，只 spawn 子进程、不创建任何 WebView：与
  `task_overlay_create` 的 WebView2 死锁问题无关（该问题只发生在同步命令
  建 WebView2 时）。前端超时 30s 兜底。
- `probedAt` 用 std-only 的 `format_iso_utc` 生成（Howard Hinnant
  civil-from-days 算法）；已用 Python datetime 交叉核对 2010 个时间点
  （含纪元、闰日、2038 年、2100 年），0 偏差。

## 2. 每个目标的探测办法

| 目标 | 探测办法 | 状态规则 |
|---|---|---|
| Web | `node --version` + `npm --version`（并发） | 两者都找到 → detected；其一 → partial；两者皆无 → missing；任一超时 → unchecked |
| Android | `gradle --version` + `emulator -list-avds`（并发，模拟器 best-effort）+ `ANDROID_HOME` / `ANDROID_SDK_ROOT` 目录存在性 | gradle 找到 → detected（附 AVD 数）；gradle 无但 SDK 目录在 → partial；两者皆无 → missing；gradle 超时 → unchecked（模拟器超时不影响状态） |
| WeChat | `WECHAT_DEVTOOLS_PATH` 环境变量（优先）→ 候选目录下的 `cli.bat`（Windows）/ `cli` | 环境变量命中 → detected；**候选命中只报 partial**；候选未命中 → missing（detail 写明候选未核实、可能漏检）；不查 PATH 里的 `cli`（名字太通用） |
| iOS | 非 macOS 直接返回 `unsupported`，不跑任何命令；macOS 跑 `xcrun simctl list devices available` | 成功 → detected；spawn 失败 / 非 0 退出 → missing；超时 → unchecked |

checks 说明：后端只返回它实际探测过的检查项。探测后前端清单即后端
checks（如 Web 的 “Tauri desktop shell” 一项恒为 done——invoke 能到
达本命令本身就证明跑在 Tauri 壳里）。某目标返回空 checks（如超时
unchecked）时，前端保留既有清单，不凭空清掉。

## 3. 微信开发者工具路径——候选，未核实（必读）

`WECHAT_DEVTOOLS_CANDIDATE_DIRS` 目前只有两条：

- `C:\Program Files (x86)\Tencent\微信web开发者工具`
- `C:\Program Files\Tencent\微信web开发者工具`

这两条是“安装程序默认会装到的地方”的**候选写法，不是已核实的事实**。
代码里有三重防护：

1. 常量上方有整段 UNVERIFIED 注释，写明实测确认前不得当作确定路径；
2. 候选命中只报 `partial`（`wechat_state_for_candidate_hit`，有单测钉住），
   绝不报 `detected`；detail 也写明 “candidate path, not yet verified
   on Windows — treat as unconfirmed”；
3. 候选未命中报 `missing`，但 detail 写明“候选路径未经实测确认，可能漏检”。

**Windows 本机必须做的事**：实测微信开发者工具的实际安装路径与 `cli.bat`
位置，确认后把核实过的路径替换本表，并在本文件记录实测结果；在此之前，
微信那张卡片的结果只能当作“候选路径下的发现”，不能当作已确认安装。
用户也可设 `WECHAT_DEVTOOLS_PATH` 环境变量直接指定真实目录（命中即
detected，无需改代码）。

## 4. Allowlist：两处必须同时声明

- `capabilities/default.json`：permissions 加 `"allow-toolchain-probe"`
  （Tauri v2 的命令权限按命令名自动生成，kebab-case，与
  `allow-sidecar-status` 等既有条目同格式）。
- `gui/src-tauri/build.rs`：`tauri_build` 的 `commands(&[...])` 清单加
  `"toolchain_probe"`。只注册命令、不加这两处时，release 会回
  `Command toolchain_probe not allowed by ACL`（与 `open_devtools` 同类
  前科，见 build.rs 注释）；dev 构建不校验，看不到这类问题。

## 5. 前端接线

- `useToolchainProbe.ts`：`probeToolchains()` 调 `invoke('toolchain_probe')`，
  30s 总超时；`mapProbeResult()` 校验返回体（非法 → ok:false + 全 unchecked
  + reason）；`applyProbeToTargets()` 按 id 合并进卡片（只改命中目标；
  后端 checks 为空时保留前端清单）。`probeToolchains` 永不抛错。
- `CodingWorkspace.vue`：
  - `ToolchainState` 增加 `'unsupported'`，徽章 “Not supported”，中性灰样式
    （与 `unchecked` 同色）；unsupported 的清单项渲染为 `–`（不适用），
    不画 `✓`/`○`。
  - 挂载时自动探测——**仅当 host 没传 `targets` prop 时**（ModesView 目前
    不传任何 props，所以默认会探；传了 targets 的 host 拥有数据，不自动探）。
    另有手动 “Re-check toolchains” 按钮（探测中禁用）与探测时间
    `Last checked …`；失败只显示原因行，不改卡片。
  - 失败/超时保持 `unchecked` + 写明原因；“未检测”时的诚实文案保留
    （“unknown, not missing”），但说明文字已从“not wired in this layer”
    改为“probe runs on mount through toolchain_probe”（接线已落地，旧文案
    已是假话）；终端种子文案未动。
- `CodingWorkspace.toolchain.test.ts`：原 8 项全部保留，只把说明文案那
  1 项的断言从 “not wired in this layer” 更新为新文案（更新，不是删除）；
  另新增 4 项：挂载自动探测映射（detected + unsupported + 未返回目标保持
  Not checked）、失败保持 Not checked 并显示原因、host 传 targets 时不自动
  探测、手动 Re-check 按需探测。composable 另有 8 项：成功映射四态、未知
  state 降为 unchecked、非法返回体、invoke 抛错、超时、命令名断言、合并
  规则（缺失 id 不动 / 空 checks 保留清单）。

## 6. 验证（独立 harness，未编译 Rust）

Harness：`/tmp/verify-toolchain-probe`（复用设计 lane 的 node_modules；
`@tauri-apps/api/core` 用本地 stub 解析——stub 只为让 import 能解析，
测试一律注入假 invoke；真实包随 `npm install` 装）。

- **vitest：20/20 通过，连跑两遍**（composable 8 + 组件 12）。
- **vue-tsc：0 报错**。
- 交付文件与 harness 里的验证副本 md5 一致。
- **Rust 未编译**（本机无工具链），只做静态核查，全部通过：
  - `async fn toolchain_probe(` 在位，无同步版本；已注册进 `generate_handler!`；
  - `allow-toolchain-probe`（default.json）与 `"toolchain_probe"`（build.rs 清单）在位；
  - 微信候选路径带 UNVERIFIED 标注，命中只走 `partial`（单测钉住）；
  - lib.rs 相对分支为 3 处纯插入（7772 → 8294 行），0 删除/替换；
  - 括号平衡检查（正确处理字符串/原始字符串/字符字面量后）全平衡；
  - `format_iso_utc` 与 Python datetime 交叉核对 2010 点 0 偏差。

## 7. 仍需 Windows 本机做的事（按顺序）

1. `cargo check` / `cargo test`（lib.rs 新增的 4 个单测：async+注册回归锁、
   ISO 时间戳、版本解析、微信候选命中永不 detected）。
2. 实测每条探测命令（尤其 §3 的微信开发者工具实际安装路径与 `cli.bat`
   位置），确认后替换候选表；同时实测 `gradle` / `emulator` 在 Windows
   上是否在 PATH（常不在，需看是否要补默认安装位置候选）。
3. 真机跑四张卡：全检出 / 部分缺失 / 超时三种情形；核对 iOS 卡在
   Windows 上显示 “Not supported”（是否隐藏 iOS 卡片仍待 Noah 定）。
4. 仓库级验证：完整检出上跑 `npm run typecheck` / `test:unit`（本批
   数字来自独立 harness）；`npm ci` 需先在完整检出上跑过（lockfile 已
   随本批更新，见 §0）。
5. macOS 分支（`xcrun simctl`）未在任何真机上跑过，留待 macOS 实测。
