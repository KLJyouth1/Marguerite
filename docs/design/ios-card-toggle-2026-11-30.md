# iOS 卡片显示开关 — 设计说明

日期：2026-11-30
基线：`muse-bridge` 头 `e6b8157d`，第 13 批（`a6197c77`）的 `toolchain_probe` 版 `CodingWorkspace.vue`（988 行）

## 问题

CodingWorkspace 的四张工具链卡片中，iOS 卡在 Windows 上因非 macOS 直接报 `unsupported`（徽章 “Not supported”）。Noah：“要不要隐藏用户定”——按“交给最终用户决定”理解，不硬编码隐藏。

## 方案

- **默认显示。** 不动任何默认值：四张卡片照常渲染，iOS 的 `unsupported` 如实展示。
- **用户开关。** 工具链卡片区、重查按钮（`data-testid="target-reprobe"`）旁加原生 checkbox “Show iOS card”（`data-testid="toolchain-show-ios"`）。取消勾选 → iOS 卡片不渲染；重新勾选 → 恢复。
- **只影响渲染。** 模板循环由 `targets` 改为 `visibleTargets`（`targets.filter(t => t.id !== 'ios' || showIosCard)`）；`targets` computed、`probedTargets`、`reprobeToolchain`、`onMounted` 自动探测一字不动。隐藏期间探测照常跑、结果照常进 `targets`，恢复显示无需重探（测试锁定：恢复后 probe 调用次数仍为 1）。
- **偏好持久化。** 新 composable `useToolchainDisplayPrefs`，localStorage 键 `marguerite.toolchain.display.v1`，值为 `{"showIosCard": boolean}`。

## 偏好存储：为什么不用 Pinia `useAppStore`

`webui/src/stores/app.ts`（桥头 e6b8157d，实测读取）确实是全应用偏好 store：主题、语言、开屏动画、侧栏宽度与图标栏都经它走 localStorage（`marguerite-theme`、`marguerite-boot-animation`、`marguerite.sidebar.iconRail.v1`），且同样用 try/catch + 非法值回退默认。但：

1. CodingWorkspace 是不依赖 Pinia 的纯组件，既有 12 个 toolchain 测试直接 `mount`、不装 Pinia；接进 app store 会迫使组件与全部既有测试引入 Pinia，并改动 21KB 的 app.ts；
2. stores 目录下没有独立的 settings/preferences store，只有 app.ts 这一整块；
3. 新 composable 沿用同一键名惯例（`marguerite.<域>.v1`）与同一容错惯例，未来设置页落地时只需把读写后端收进统一设置 store，不用改键。

## 诚实规则

- 存储缺失 / 非法 JSON / 非对象 / `showIosCard` 非 boolean → 一律回退默认显示，绝不因偏好损坏而丢卡片；
- 写存储失败静默忽略（与 app.ts 惯例一致），本次会话内的开关状态仍然生效；
- 开关不改变任何探测结论：`unsupported` 仍是 `unsupported`，只是不渲染。

## 改动清单（相对 988 行基线）

`CodingWorkspace.vue`（1018 行）仅 7 处：文件头注释、卡片循环 `targets` → `visibleTargets`、重查按钮旁的开关、import 一行、`visibleTargets` computed + `useToolchainDisplayPrefs()` 调用、`defineExpose` 加两项、开关样式两行。`useToolchainProbe.ts`、既有测试文件均未改动。

## 测试

- `webui/src/composables/useToolchainDisplayPrefs.test.ts`（7 个）：解析回退、读写回路、存储抛错。
- `webui/src/components/marguerite/CodingWorkspace.iosCard.test.ts`（8 个）：默认显示 + “Not supported” 徽章；取消勾选只隐藏 iOS 卡；持久化与重新挂载；非法值回退；重新勾选恢复已探测状态且不重探；原生 checkbox 可聚焦 + change 驱动；隐藏后项目切换正常。
- 回归：既有 `CodingWorkspace.toolchain.test.ts` 12 个 + `useToolchainProbe.test.ts` 8 个。

验证见 `DECISION.md`：独立 harness `/tmp/delegated-ios-card/`，vitest 35/35（两遍），vue-tsc exit 0。
