## 总体方案

Marguerite 的 WebUI（`webui/`）采用**纯 CSS + CSS Custom Properties (Variables)** 的前端样式方案，没有引入 Tailwind、SCSS、SASS、LESS、CSS-in-JS 等任何样式预处理器或原子化工具。所有视觉差异通过 `:root` / `[data-theme="*"]` 变量切换实现。

品牌设计令牌作为跨产物 SSOT 存放在 `brand/spec/`（`palette.json`、`surface-tokens.json`），由脚本校验各表面是否一致；WebUI 运行时只消费这些令牌生成的 `var(--mq-*)` 与 `--brand-*` 变量（见 `brand/web/marguerite-tokens.css`），不直接写十六进制色值。

## 关键文件与包

- **全局样式入口**：`webui/src/main.ts` —— 按明确顺序批量 import `styles/` 下的一系列 `.css` 文件（layers → control-visual-system → route-fx → chat-markdown → ink-typeset → chat-shared → chat-surface-v2 → apple-mod modern → shell-a11y → attention-system → console-refresh）。导入顺序即渲染顺序，是唯一的样式装配点。
- **应用级层级 token（唯一真源）**：`webui/src/styles/layers.css` 定义一组 `--layer-*` 变量（content/0、aux/100、workbench/400、pet/600、drawer-scrim/700–720、modal-scrim/800–850、toast/860–880、boot/2147483000），并提供 TS 导出 `LAYER`，约定组件内部浮层只引用变量禁止硬编码数字。
- **主题契约**：`webui/src/themes/contract.json` 声明 L1 语义角色清单（`bg` / `text` / `border` / `accent` / `ok|warn|danger|info|queued` / `syntax-*` 为 required；`elev-1..3`、`scrim`、`sidebar-*` 等为 derivedOptional），由 `check-theme-contract.mjs` 强制校验。`webui/src/themes/tokens.ts` 用 `import.meta.glob('./*/tokens.css', { eager: true })` 把每个主题的 L1 token block 全部打包进 entry stylesheet，`skin.css` 则按路由懒加载。
- **主题列表**：`webui/src/themes/` 下列 out 多个主题（arctic、crt-green、dark、editor-mint、ember、ink、light、liquid-glass、macaron、marguerite-night、miami、out-of-register、studio-amber、synthwave、task-ink、terminal、vapor），每个主题提供 `manifest.ts`（可选 expressive skin 声明）、`tokens.css`（必填 L1 tokens）、`world.css`（主题背景氛围）及少量 `fonts/` 字重。
- **品牌设计令牌**：`brand/spec/palette.json`（6 个颜色 hex + 字号/几何/间距规则）、`brand/spec/surface-tokens.json`（`webui`/`website`/`mobile` 三 surface 的角色命名映射表，被 `scripts/check-cross-surface-brand.py` 守护）。
- **主题辅助工具**：`webui/src/themes/useSurfaceSkin.ts`、`apply.ts`、`types.ts`、`registry.ts` 以及 `registry.test.ts` 负责主题发现、注册与皮肤应用。
- **其他领域样式模块**：`webui/src/styles/` 下的 `chat-*.css`（聊天消息气泡与阅读栏）、`vm.css`、`settings-forms.css`、`a11y-overrides.css`、`attention-system.css`、`control-visual-system.css`、`ink-typeset.css`、`route-fx.css`、`shell-a11y.css`、`console-refresh.css` 均为独立功能域的全局样式，按需 import。
- **桌面壳层样式**：Tauri `gui/` 仅托管 `src-tauri/` Rust 代码，其窗口外观由 `brand/web/marguerite-tokens.css` 注入的变量驱动，未见独立 Tauri 专属样式目录。

## 架构与约定

1. **样式组织分层**：全局基础层（`main.ts` 批量引入的 `styles/*.css`） + 组件按需局部样式。组件内只允许在自身 stacking context 内使用局部数值，应用级 z-index 一律走 `@/styles/layers` 导出的 `--layer-*` 变量。
2. **颜色与语义 Token 分两层**：第一层是品牌固定语义 `--brand-*` / `--mq-*`（ink、paper、petal、blue、blue-bright、strike），第二层是每套主题可覆盖的 L1 语义（`bg`、`text`、`border`、`accent*`、状态色、`syntax-*`），二者都由 `contract.json` 约束完整性。
3. **多主题冷/热加载分离**：`tokens.css` 通过 ESM glob 提前打包，保证“删掉某个主题的目录就同时删除该主题的选择项与样式”，避免主题可用性与可用性脱节；`skin.css` 按需 lazy 加载以减小首屏体积。
4. **跨表面一致性由脚本而非框架保证**：`surface-tokens.json` + `check-cross-surface-brand.py` + `check-design-authority.py` 校验 webui / website / mobile 三方对同一 brand role 的命名与 hex 必须来自 `palette.json`，未在此表的 hex 会让门禁失败。
5. **无响应式断点策略**：当前证据中未发现媒体查询类断点逻辑集中管理，尺寸适配主要通过变量（如 `--icon-radius`、`--min-mark`、`--min-lockup`）与容器级布局实现。

## 约定的约束

- 组件不得硬编码 `z-index` 数字，只能使用 `@/styles/layers` 提供的 `--layer-*` 变量（由 `webui/src/styles/layers.css` 中的注释明确声明，并由 `webui/src/styles/layers.ts` 同步暴露给 TS）。
- 新增或修改主题时，`tokens.css` 必须补齐 `contract.json` 中列出的所有 `required` 语义角色，否则 `check-theme-contract.mjs` 会报错（契约由 `webui/src/themes/contract.json` 声明）。
- 颜色 hex 只能来源于 `brand/spec/palette.json`，其它位置不得发明新 hex，否则 `check-cross-surface-brand.py` 守护校验失败（约束声明于 `brand/spec/surface-tokens.json` 的 `authority` 字段）。
- L1 主题块只能通过 Vite `import.meta.glob` 机制纳入 entry 样式，不允许在其它位置手动 import 单个主题的 `tokens.css`（源码注释在 `webui/src/themes/tokens.ts` 中说明其必要性）。

### 风格关键词
`CSS Custom Properties`、`Z-Index Layer System`、`Semantic Tokens (L1)`、`Theme Manifest + Contract`、`No Preprocessor / No Atomic CSS`、`Cross-Surface Brand Guard`、`Global Styles via Entry Import Order`、`Lazy Expressive Skins`.