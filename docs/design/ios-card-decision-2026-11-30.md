# iOS 卡片开关 — 决定记录

日期：2026-11-30（按 Noah 2026-11-29 指示“要不要隐藏用户定”落地）
状态：**已实现并验证（staged，未推送，未上线，未在真实 Windows 上验证）**
分支：`muse-bridge`，基线头 `e6b8157d`（第 13 批 `a6197c77` 的 CodingWorkspace.vue，经 GitHub 连接器只读核对，与本地 batch-13 副本逐字节一致，988 行 / 39414 字节）

## 决定

1. **默认显示 iOS 卡片。** 在 Windows 上探测结果是 `unsupported`，卡片如实展示为 “Not supported” 徽章（不是 missing、不是凭空隐藏）。
2. **用户自己能隐藏。** 工具链卡片区、重查按钮旁加一个原生复选框 “Show iOS card”（`data-testid="toolchain-show-ios"`），取消勾选即隐藏 iOS 卡片，重新勾选即恢复。文案中性，无推销口吻。
3. **隐藏只是不渲染，不动探测。** 开关关闭时 `toolchain_probe` 照常跑、结果照常进 `targets`；恢复显示时直接用已有的探测结果，不重探。
4. **偏好持久化。** 存在 localStorage，键 `marguerite.toolchain.display.v1`，刷新/重新挂载后仍有效；非法值回退默认显示。

## 理由

- Noah 原话“要不要隐藏用户定”存在两种读法（他本人定 / 交给最终用户定）。按任务指令采用后者：**交给最终用户决定**。默认显示是最保守的读法——若 Noah 本意是他本人定夺，默认显示也只是多一张如实标注 “Not supported” 的卡片，不丢信息、不造假状态；反之若默认隐藏，一旦理解反了，用户会无声地失去一张卡。
- “Not supported” 不是缺陷，是探测的诚实结论：`unsupported` 与 `missing` 在第 13 批里已有明确区分（`CodingWorkspace.vue:289` 徽章文案、`useToolchainProbe.test.ts:51-53` 的 iOS fixture）。隐藏它等于把一个真实结论藏起来，所以隐藏权必须交给用户，而不是由我们代劳。
- 开关放在卡片区重查按钮旁：用户在看到 “Not supported” 的同一视线范围内就能决定，不用去找设置页；未来设置页落地时再收进去（见遗留风险）。

## 实现（全部在 `delegated/ios-card/` 下，按仓库真实路径组织）

| 文件 | 说明 |
|---|---|
| `webui/src/composables/useToolchainDisplayPrefs.ts`（126 行，新增） | 偏好 composable：键 `marguerite.toolchain.display.v1`；`parse/read/writeToolchainDisplayPrefs` + `useToolchainDisplayPrefs()`（`showIosCard` ref、`setShowIosCard`、`toggleIosCard`）；非法值/存储不可用时回退默认显示，写失败静默忽略 |
| `webui/src/components/marguerite/CodingWorkspace.vue`（1018 行，改动副本） | 相对 988 行基线仅 7 处改动：卡片循环改用 `visibleTargets`（`id !== 'ios' \|\| showIosCard`）；重查按钮旁加 “Show iOS card” 复选框；`targets` 本身、`reprobeToolchain`、`onMounted` 自动探测一字不动；`showIosCard`/`setShowIosCard` 进 `defineExpose`；新增两行开关样式 |
| `webui/src/composables/useToolchainDisplayPrefs.test.ts`（106 行，新增） | 7 个测试：解析回退、读写回路、存储抛错不抛错、composable 读写/切换 |
| `webui/src/components/marguerite/CodingWorkspace.iosCard.test.ts`（220 行，新增） | 8 个测试（见“验证”） |
| `docs/design/ios-card-toggle-2026-11-30.md`（新增） | 设计说明：存储选择理由、诚实规则、与 app store 的关系 |

## 为什么不用现成的偏好存储（Pinia `useAppStore`）

查过桥上 `webui/src/stores/`：确实有全应用偏好 store——`webui/src/stores/app.ts`（桥头 e6b8157d，实测读取）里主题 / 语言 / 开屏动画 / 侧栏宽度与图标栏都走 localStorage，键名惯例正是 `marguerite-theme`、`marguerite-boot-animation`、`marguerite.sidebar.iconRail.v1`。**不用它有三个理由：**

1. **爆炸半径。** CodingWorkspace 目前是不依赖 Pinia 的纯组件，既有 12 个 toolchain 测试直接 `mount(CodingWorkspace)`、不装 Pinia。接进 app store 会迫使组件与全部既有测试引入 Pinia，并改动 21KB 的 app.ts——为一个显示开关不值得。
2. **键名惯例已复用。** 新 composable 沿用同一惯例（`marguerite.<域>.v1`），与 app.ts 的键在命名空间上一致，未来收进统一设置 store 时只需改读写后端，不用改键。
3. **无通用偏好 store 可复用。** stores 目录下没有独立的 settings/preferences store，只有 app.ts 这一整块应用 store；没有“现成的小偏好存储机制”可直接挂。

## 证据（引用的文件与行号，均为第 13 批基线）

- 四张卡片渲染：`webui/src/components/marguerite/CodingWorkspace.vue:71-75`（`<div data-testid="target-cards">`，`v-for="target in targets"`，`data-testid="target-card-${target.id}"`）；徽章文案 `:289`（`unsupported` → `'Not supported'`）；iOS 默认文案 `:446`（“iOS Simulator needs macOS + Xcode; on other platforms it is unsupported, not missing.”）。
- 探测逻辑：`:493`（`targets = probedTargets ?? props.targets ?? defaultTargets()`）、`:647`（`applyProbeToTargets`）、`:660-663`（`onMounted` 自动探测，除非 host 传了 `targets`）、`:121`（手动重查按钮 `target-reprobe`）。本次改动均未触碰这些行。
- iOS 的 unsupported 是后端真实结论：`webui/src/composables/useToolchainProbe.test.ts:51-53`（fixture：`state: 'unsupported'`，detail “only available on macOS (unsupported on this platform, not missing)”）。
- 既有测试写法：`webui/src/components/marguerite/CodingWorkspace.toolchain.test.ts`（12 个测试，probe mock 模式与 mount 方式被新测试原样沿用）。
- 偏好存储先例：`webui/src/stores/app.ts`（桥头 e6b8157d）：`marguerite-boot-animation`、`marguerite.sidebar.iconRail.v1`、`marguerite-theme` 均为 localStorage + try/catch + 非法值回退默认。

## 验证（独立 harness，真实通过数）

Harness：`/tmp/delegated-ios-card/`（待推的精确文件 + 从桥上取回的依赖原文件：`useToolchainProbe.ts`、`useToolchainProbe.test.ts`、`CodingWorkspace.toolchain.test.ts`；batch-13 的 `package.json`/`package-lock.json`，另加 harness 专用的 `@vue/test-utils` dev 依赖；vitest + happy-dom 环境）。

```sh
cd /tmp/delegated-ios-card && npm install --no-audit --no-fund
npx vitest run        # 两遍
npx vue-tsc --noEmit -p tsconfig.json
```

结果（两遍一致）：

| 套件 | 通过 |
|---|---|
| `CodingWorkspace.toolchain.test.ts`（既有 12 个，回归） | 12/12 |
| `CodingWorkspace.iosCard.test.ts`（新增 8 个） | 8/8 |
| `useToolchainDisplayPrefs.test.ts`（新增 7 个） | 7/7 |
| `useToolchainProbe.test.ts`（既有 8 个，回归） | 8/8 |
| **合计** | **35/35，两遍均为 0 失败** |
| `vue-tsc --noEmit`（harness 的 tsconfig） | **exit 0，0 报错** |

新测试锁定的行为：默认显示 iOS 卡片且为 “Not supported” 徽章；取消勾选后 iOS 卡片消失、其余三张卡片与徽章不受影响（剩余 9 个 checklist 标记）；偏好写入后重新挂载仍保持关闭；重新勾选恢复已探测状态且不重探（probe 只被调用 1 次）；5 种非法偏好值（非法 JSON、字符串/数字/null 型 `showIosCard`、`[]`、`{}`）全部回退默认显示；开关是原生 checkbox（可聚焦、未禁用，change 事件驱动隐藏/显示；happy-dom 下合成 click 不翻转 checkbox，故键盘操作以原生 checkbox 语义 + focus 断言锁定，见测试内注释）；隐藏后项目切换仍正常。

验证过程中的两个修正（实现未动，只改测试）：第一次跑 33/35——host fixture 每卡只写了 1 条 checklist（应为 3 条）导致计数断言错；happy-dom 下 `focus()` 需 `attachTo: document.body`。另：`setChecked` 在 @vue/test-utils 2.5.1 类型里是私有的（vue-tsc 报 5 错），改用“设 `checked` 属性 + 派发组件实际监听的 `change` 事件”的公开写法后，vitest 与 vue-tsc 双双全绿。

## 遗留风险

1. **未在真实 Windows 上验证。** 只有 happy-dom harness；真机上 localStorage、Tauri 壳内行为、卡片区实际布局均未验证。需 Windows 本机跑 `npm run typecheck` 与单测，并在桌面端实际开关一次。
2. **偏好键与未来设置页的整合待定。** 键 `marguerite.toolchain.display.v1` 目前只由本 composable 读写；若日后落地统一设置页，需把它收进设置 store（或 settings UI），并决定旧键的迁移策略。键带版本号就是为此留的口子。
3. **开关只在 CodingWorkspace 内可见。** 用户必须进编程模式才能找到它；若 Noah 希望在全局设置里也能关，另需接线。
4. **理解风险未完全消除。** 若 Noah 原意是“他本人定夺要不要隐藏”，本实现默认显示、把决定权交给最终用户，与他的本意可能有出入——需他本人确认（见 MEMORY 备注）。在得到纠正前，默认显示是最安全的保守选择。
5. **仓库级 typecheck 未跑。** Harness 的 vue-tsc 只覆盖了这 4 个文件所在的最小 tsconfig；仓库级 `npm run typecheck`（含架构守卫）仍需在完整检出上跑。
6. **隐藏时探测仍在跑。** 这是有意为之（恢复无需重探），但意味着用户隐藏 iOS 卡片后，后台仍对 iOS 做一次探测；若日后认为应彻底跳过，需改 `reprobeToolchain`，不在本次范围。
