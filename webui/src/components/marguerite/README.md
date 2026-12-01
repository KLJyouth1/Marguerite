# Marguerite 模式组件 (muse-bridge, 2026-11-29)

新增的三个模式 + 娃娃伴侣，全部是自包含的 Vue 3 组件，不依赖新的后端接口。

## 文件

- `DollCompanion.vue` / `tokens.ts` / `DollCompanion.test.ts` — 原创娃娃 Mallow（纯 SVG/CSS），十五种状态：idle / listening / thinking / working / done / error / celebrating / looking / puzzled / dozing / petted / proud / shy / greeting / attentive；按模式换装；支持 `prefers-reduced-motion`。`tokens.ts` 是四种模式的设计令牌（视频 / 编程 / 办公 / 主页），各模式的强调色、背景、字体均不相同。
- `VideoCanvas.vue` / `VideoCanvas.test.ts` — 工业级后期画布（参考 LibTV / OiiOii）：脚本 / 角色 / 场景 / 镜头 / 音频 / 剪辑节点，可拖拽、可连线；单镜头可单独重生成，不动相邻节点；分镜条、时间线、角色三视图、诚实的导出状态。生成本身不在此层运行，只发出 `request-generation`，由现有的 skill / MCP 调用承接；节点只有在宿主上报真实产物后才变为 `ready`。
- `CodingWorkspace.vue` / `CodingWorkspace.test.ts` — 编程模式：项目切换会同步切换目录、文件树、编辑器和工具上下文；Android、微信小程序、iOS 模拟器、Web/Desktop 四张目标卡，工具链状态如实显示（缺失就是缺失，不伪装就绪）。
- `OfficeStudio.vue` / `OfficeStudio.test.ts` — 办公模式：企业文档、竞赛 PPT、科研论文三种模板，各有自己的版式与强调色；`.md` / `.html` 是真实的浏览器内下载，`.docx` / `.pptx` 已接线，经由 office pack 真实生成（见审计 B10），不再是“当前层未接线”标注。
- `ModesView.vue` — 三个模式的组合入口 + 模式切换器 + 娃娃状态联动。
- `docs/design/marguerite-modes-2026-11-29.md` — 设计与实施计划记录。

## 尚未接线（诚实说明）

- `ModesView.vue` 已接线（提交 `71878a1b`，2026-11-30）：`webui/src/router/sharedRoutes.ts` 加了 `/modes/:mode?` 路由，Work 组，`navOrder 37.6` 紧贴 `/design`；左侧导航由路由 meta 驱动，路由条目本身即是导航入口。补丁版含 `initialMode` prop（`/modes/coding`、`/modes/office` 可直达对应模式，非法值回落到视频），`ModesView.test.ts` 46 个测试（7 个 describe，桥上实测）。
- 没有新增 Tauri 命令、没有新增 RPC、没有改动 Rust 核心、没有改动 `master`。
- 本次推送只含新文件，不修改任何已有文件。
- 仓库全量门禁 `scripts/verify.sh --clean --release` 未在本机跑过（约 65 分钟，且本环境没有 Rust 工具链与 Windows 构建条件），不要把本次推送当作“全绿”。

## 阶段测试（staging 内实测）

- 视频画布：vitest 22/22 通过，SFC 可正常编译。
- 编程 + 办公：vitest 10/10 通过，`vue-tsc --noEmit` 干净。
- 娃娃：测试文件已随附，尚未在仓库内跑过 `test:unit`。

下一步：路由接线已完成（见上）。在完整检出上跑 `npm run typecheck` 与 `npm run test:unit`（仓库级尚未跑过，见 Windows 清单），再做架构守卫。
