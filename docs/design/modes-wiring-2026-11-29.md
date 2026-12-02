# ModesView 接线准备 — 2026-11-29（muse-bridge，下一步）

状态：接线已推送（提交 `71878a1b`，2026-11-29 17:36 UTC）。2026-11-29 约 15:48 UTC 复查时 `muse-bridge` 最新仍为 `59d1acbc`、未见接线提交，推送随后经 Noah 确认完成；第 6 节的“尚未推送”已过时（纠错，2026-11-30，核查头 `e6b8157d`）。
语言：全程中文。分支只动 `muse-bridge`，不动 `master`。

## 1. 为什么现在做这个

- 2026-11-29 三笔推送已完成：模式组件 `9c1f189f`、官网改版 `5df0a4b9`、MCP 目录 `59d1acbc`。
- 模式推送的 README 明确写着：`ModesView.vue` 尚未注册到
  `webui/src/router/sharedRoutes.ts`，也没有加入左侧导航，这是下一步，
  接线后要跑 `npm run typecheck` 与架构守卫。
- 另外发现一个接线前必须先补的缺口：`ModesView.vue` 是本次 5 个模式组件里
  唯一没有测试文件的（娃娃、视频画布 22/22、编程+办公 10/10 都有测试），
  而且它没有 `initialMode` 入口——路由接进来也只能永远落在视频模式，
  导航无法直接链到编程/办公。

## 2. 本次准备好的文件（都在 `workspace/marguerite-modes-wiring/`）

| 文件 | 内容 |
| --- | --- |
| `ModesView.vue`（补丁版） | 在已推送版基础上只加两处：`initialMode` prop（默认 `'video'`，非法值回落 `'video'`，用 `tokens.ts` 的 `isModeId` 校验）+ 切换按钮的 `data-testid="mode-switch-<id>"`。其余模板、样式、娃娃联动逻辑一字未动。 |
| `ModesView.test.ts`（新增） | 11 个测试：默认视频、initialMode 直达编程/办公/主页、非法值回落、点击切换 + 强调色令牌变化（视频 `#f5a524` / 编程 `#34d399` / 办公 `#1e4fa3`）、娃娃 working→idle（900ms）、重生成请求 working→done→idle（1200/2400ms）、四个切换按钮齐全。子组件全部 stub，只测切换器本身。 |
| `tokens.ts` | 随附副本，仅供测试对照令牌值；仓库里已有同名文件，不要重复提交。 |
| `ROUTING-WIRING.md` | 本文件。 |

## 3. 接线方案（给主 agent，须在完整检出上先读路由文件再动手）

**先读，不猜：** 在 Noah 的 Windows 完整检出（或完整克隆）上先读
`webui/src/router/sharedRoutes.ts` 全文和左侧导航的定义文件，确认现有
路由的写法（path 命名、懒加载方式、导航分组、权限/守卫）再套用下表。
不要凭记忆猜路由形状。

| 改动 | 建议 |
| --- | --- |
| 路由 | 在 `sharedRoutes.ts` 加一条模式路由，组件指向已推送的 `ModesView.vue`（如需按现有约定移到 `webui/src/views/`，随约定走）。建议同时支持按模式直达，例如 `/modes/:mode?` 或 `?mode=coding`，把参数传给 `initialMode`；非法模式由组件回落到视频。（勘误 2026-12-01，B-05(A)：未移——组件实际留在 `webui/src/components/marguerite/ModesView.vue`，见 §6 路由懒加载导入；`webui/src/views/` 下无 `ModesView.vue`。） |
| 左侧导航 | 加“模式”入口，至少链视频/编程/办公三个直达项（分别传 `initialMode`），不要只加一个总入口又让用户二次点击。 |
| 替换文件 | 用本目录的 `ModesView.vue` 覆盖 `webui/src/components/marguerite/ModesView.vue`，新增 `ModesView.test.ts` 到同一目录。不要改动其他四个组件。 |
| 不做的事 | 不改 Rust 核心、不新增 Tauri 命令、不改 `master`、不碰官网三支视频与雏菊动效、不提黑色小屋（Noah 已说先放一边，后面找到出处再补）。 |

## 4. 接线后必须跑的验证（完整检出上）

```bash
npm run typecheck
npm run test:unit -- src/components/marguerite/ModesView.test.ts
npm run test:unit -- src/components/marguerite/
# 再按仓库约定跑架构守卫（路由/导航改动触发的那一项）
```

全量门禁 `scripts/verify.sh --clean --release`（约 65 分钟）仍未跑过，
不要把这次接线当作“全绿”；在 Windows 完整检出上跑。

## 5. 已验证 / 仍未验证

- **本地独立测试已跑通：`ModesView.test.ts` 11/11 通过。**（2026-11-29 14:50 UTC 初版；推送前用待推送的精确文件复跑，15:22 UTC 再次 11/11 通过。）
  环境：Vue 3.5.13、`@vue/test-utils` 2.5.1、vitest 3.0.5、jsdom，
  独立 harness（`/tmp/modes-harness`，子组件 stub）。第一轮 9/11，
  两个定时器断言因 Vue 响应式需 `nextTick` 才落到 DOM 而失败，
  补 `await wrapper.vm.$nextTick()` 后 11/11 通过——这是测试写法问题，
  组件本身无改动。补丁版与已推送版的 diff 只有三处：`initialMode`
  prop、`isModeId` 回落、切换按钮 `data-testid`。
- **仓库级 `vue-tsc` / `npm run typecheck` 未在本机跑过**（本 VM 无仓库
  完整检出、无 Rust 工具链；尝试装 vue-tsc 时被环境网络限制拦下，
  未重试）。接线后必须在完整检出上跑第 4 节的验证。
- 路由文件的实际写法、左侧导航的实际位置：本地 VM 没有完整克隆，
  未读到，须在完整检出上确认（见第 3 节）。
- `McpCatalog.vue` 接 `McpView` 是另一件工作，不在本次范围，
  不要顺手混进这一次提交（该接线已随后由 `b6b06c4e` 完成）。

## 6. 接线已推送（2026-11-29，muse-bridge）

接线方案已按第 3 节做完（本地推送目录里的文件即为准），已推送到仓库（提交 `71878a1b`）。实际接线与第 3 节一致，
但有一处调整：左侧导航由路由 meta 驱动（`nav: 'primary'` + `navOrder`），
因此没有单独的导航文件可改——路由条目本身即是导航入口。

- 路由：`webui/src/router/sharedRoutes.ts` 加懒加载导入
  `const ModesView = () => import('@/components/marguerite/ModesView.vue')`
  （组件作路由组件已有先例：`/device-twin` 直接用
  `@/components/device-twin/DeviceTwinStage.vue`）。
- 新路由：`{ path: '/modes/:mode?', name: 'modes', component: ModesView,
  props: (route) => ({ initialMode: route.params.mode }),
  meta: { title: 'Modes', group: 'Work', icon: 'mode', nav: 'primary',
  navOrder: 37.6, platforms: ['web', 'desktop'], keepAlive: true } }`
  放在 `/design` 之后，`navOrder 37.6` 紧贴 37.5，不重排既有条目。
  `/modes` 落视频，`/modes/coding`、`/modes/office` 直达对应模式，
  非法值由组件回落到视频。
- `ModesView.vue` 换成补丁版（`initialMode` prop + 切换按钮
  `data-testid`），新增 `ModesView.test.ts`。
- 未做的事：第 3 节的“不做的事”全部遵守；`McpCatalog.vue` 接
  `McpView` 仍是另一件未接线的工作，不在本次提交里。
- 仍未验证：仓库级 `npm run typecheck` / `test:unit` / 架构守卫，
  须在完整检出上跑第 4 节的验证；全量门禁仍未跑过。
