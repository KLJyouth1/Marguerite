# 玛格丽特 APP · 新版视觉规范（macaron / app-ui）

> 状态：设计交付稿（2026-11-17）。令牌已落入 `webui/src/themes/macaron/tokens.css`（`--app-*` 组）
> 与 `world.css` §0b / §11；高保真对照见同目录 `prototype.html`（独立运行，**不接线产品路由**）。
> 组件落地由前端（韦悠然 / 李响应）按本规范消费令牌，不在本次改动范围。
>
> **变更（2026-12-13）**：紫粉渐变按「顶级大众审美」退役。薰衣草 `--app-lavender` 与虹彩粉
> `--app-iris-pink` 已从桌面端 macaron 主题与 Android APP（`Theme.kt` / `AppChrome.kt`）两侧同时删除：
> 屏底渐变改为 天蓝 → 晨雾 → 暖米杏，头像环改为 薄荷 → 天蓝 → 晨雾 → 暖砂 的首尾闭合四色环。
> 两侧由 `webui/src/themes/macaron/palette.contract.test.ts` 与
> `mobile/android/src/test/java/app/marguerite/phone/ui/AppPaletteContractTest.kt` 静态守卫。
> 本文档下方的令牌表已按现行代码改写；`prototype.html` 是历史快照，未随之更新。

## 1. 体验目标与验收口径

用户点名美学（逐条对齐，验收时逐条勾）：

| # | 用户原话 | 落地载体 | 验收口径 |
|---|---|---|---|
| 1 | soft sky-blue → warm beige cream 渐变 | `--app-gradient` / world §0b | 168deg，顶天蓝 `#aecde8` → 底暖米杏 `#f5f1ea`/暖砂，中段晨雾；无硬边 |
| 2 | frosted glassmorphism 手机 mockup | `--glass-*` + prototype 手机壳 | 外壳级实时磨砂 blur 28 / saturate 160%；白纱而非暗纱 |
| 3 | large rounded cards | `--radius-card: 24px` / `--radius-panel: 28px` | 卡片≥24px 圆角，禁直角卡 |
| 4 | soft drop shadow | `--elev-*` / `--app-pill-shadow` / `--app-dock-shadow` | 暖褐 `rgba(96,80,52,·)` 大扩散负 spread；禁硬黑投影 |
| 5 | Apple-style minimal | 全篇 | 单屏强彩色面≤4（`--accent-area-max`）；留白 airy（pad 24 / gap 20） |
| 6 | pastel mint + sky blue + warm sand | `--app-iris-mint/--app-sky/--app-sand` | 只出现在大面积背景/光池/环；不做正文色 |
| 7 | circular pearl avatar | `--app-avatar-ring` + `.app-avatar` | 正圆；conic 低饱和珍珠环 3px + 2px 白缝；彩色仅在环上 |
| 8 | white pill buttons | `--app-pill-*` + `.app-pill` | 实白底、999px 圆角、高 48px、深墨字；hover 抬 1px |
| 9 | thin-line icons | `--app-icon-line: 1.5px` + `.app-icon` | 1.5px 等宽、round cap/join、`fill:none`、单色 currentColor |
| 10 | bottom floating frosted dock | `--app-dock-*` + `.app-dock` | 胶囊悬浮距底 16px、高 64px、blur 24px、白纱 68%；唯一 dock 级磨砂 |
| 11 | premium fintech / personal-assistant 质感 | 组合 | 数字 tabular-nums；金额大字重 700；状态色克制 |
| 12 | 8K clean vector | 品牌资产 prompt | 资产为干净矢量感粉彩；无颗粒（`--grain-opacity: 0`） |

## 2. 令牌映射（新增 `--app-*`，单一真源 tokens.css）

| 令牌 | 值 | 用途 |
|---|---|---|
| `--app-sky` | `#aecde8` | 渐变顶 / 天蓝光池 |
| `--app-sand` | `#e6d3b3` | 渐变底 / 暖砂光池 |
| `--app-cream` | `#f5f1ea` | 与 `--bg` 同源的暖米杏 |
| `--app-mist` | `#dce9f5` | 天蓝 → 暖米杏过渡晨雾 / 头像兜底色 |
| `--app-gradient` | 168deg 三 stop（天蓝 → 晨雾 → 暖米杏） | APP  screen 底 / world 背景 linear 层 |
| `--app-iris-mint` | `#bfe3d2` | 头像环补色（薄荷）/ 底部光池 |
| `--app-avatar-ring` | conic from 210deg 四色闭合（薄荷→天蓝→晨雾→暖砂→薄荷） | 头像珍珠环 |
| `--app-avatar-ring-width` / `--app-avatar-gap` / `--app-avatar-size` | 3px / 2px / 72px | 环宽 / 白缝 / 头像直径 |
| `--app-pill-bg` / `--app-pill-ink` | `#ffffff` / `var(--text)` | 白 pill 底与字 |
| `--app-pill-height` / `--app-pill-pad-x` | 48px / 24px | pill 尺寸 |
| `--app-pill-shadow(-hover)` | 暖褐双层柔投影 | pill elevation |
| `--app-icon-line` / `--app-icon-size` / `--app-icon-ink` | 1.5px / 24px / `var(--accent)` | thin-line 纪律 |
| `--app-dock-radius/blur/scrim/edge/height/inset/item/shadow` | pill / 24px / 68% / 55% / 64px / 16px / 48px / 暖褐+顶白高光 | 悬浮磨砂 dock |

**不动的门禁契约**（改即判红，勿碰）：
- 差异化签名 `14/24/28/32 | radius-msg 18 | +2 airy | shadow | soft`（`themes/differentiation.json`）。
- WCAG 已校验色档：`--text/--text-muted/--accent/--*-fill` 等一律原值；`--app-*` 只做装饰面，不做正文色。
- 玻璃参数组 `--glass-*` 原值保留；dock 用独立 `--app-dock-blur/scrim` 以免扰动参数面板语义。

## 3. 信息层级与交互流程（首页 mockup）

1. 状态栏 → 2. 问候行（珍珠环头像 + 名字 + 通知圆钮）→ 3. 资产卡（label→金额→涨幅 chip→pill 行）
→ 4. 快捷动作四宫格 → 5. 助手建议卡 → 6. 悬浮 dock（首页/对话/钱包/我的）。
- 层级靠**白玻璃叠层 + 投影深度**，不靠彩色块：金额 36px/700 为唯一视觉锚点。
- 交互态：pill hover 抬 1px + 投影加深、active 落 1px；dock 选中项 = 白圆底 + `--accent` 图标；
  卡片 hover 抬 `--glass-lift`(2px)。全部走 `--dur-fast: 190ms` + `--ease-standard`。
- 异常态：无磨砂能力 → dock/卡退 92–94% 白纱实底（`@supports not`）；`prefers-reduced-motion` → 关抬升与流光。
- 焦点：沿用 `--focus-ring` 天蓝双层环，pill/dock 项不得移除 outline 替代物。

## 4. 视觉规范（可执行约束）

- 间距：screen 内边距 20px；卡内 22px；卡间 16px；dock 距底 16px（airy 档同源）。
- 圆角：卡 24 / 面板 28 / 控件 14 / pill 999 / 快捷 tile 20 / dock 999。
- 色彩：粉彩装饰色只进背景渐变与光池（不透明度≤55%）；正文 `--text`，次级 `--text-muted`；
  图标墨色 `--accent`；状态 chip 用 `--ok` 字 + `--ok-fill` 16% 底。
- 投影：一律暖褐 `rgba(96,80,52,·)`，spread 为负、blur≥24px；顶面 inset 白高光 1px。
- 图标：24px 视窗、1.5px  stroke、round cap/join、无填充；参考表见资产③。
- 头像：正圆裁切 `object-fit: cover`；环 conic 六 stop；环外柔投影 `0 10px 24px -12px`。
- 字体：`--font-display` 圆体栈；金额/数字 `font-variant-numeric: tabular-nums`。

## 5. 还原度要求（给前端）

- 只消费令牌，禁止在组件里写裸色/裸投影（`check-webui-colors.mjs` 会判红）。
- class 钩子已在 world.css §11 备好：`.app-pill(.--ghost)` / `.app-icon` / `.app-avatar(__img)` / `.app-dock(__item.is-active)`；
  组件套 class 即得规范态，勿自写平行样式。
- 磨砂纪律：实时 `backdrop-filter` 只在外壳级（screen 卡层 / dock），tile 用 16px 轻磨砂、禁止三层嵌套实时模糊。
- 对照基准：`prototype.html` 截图逐区块比对（渐变 stop、圆角、投影、dock 悬浮距、环宽）。

## 6. Do / Don't

**Do**
- 用 `--app-gradient` 做 screen 底；光池用 `color-mix` 兑透。
- 白 pill 承载主操作；次级用 `--ghost` 白纱 pill。
- 彩色只给头像环；其余面保持粉彩/白。
- 数字 tabular-nums；状态色走已校验墨档。
- 降级与 reduced-motion 分支随组件一起交付。

**Don't**
- 不改 `--radius-*`/`--density-*`/`--dur-*` 契约值冒充"新版"。
- 不把 `--app-sky/--app-iris-mint/--app-sand` 当正文色（对比度不足）。
- 不用纯黑投影、直角卡、实心 duotone 图标、霓虹虹彩。
- 不在卡片上叠第二层实时 backdrop-filter；不给 dock 加不透明实底（除降级分支）。
- 不把 prototype.html 接进产品路由 / 不在 locales、studio、e2e、业务组件里落地本次改动。

## 7. 资产清单（webui/public/brand/）

| 文件 | 内容 | 备注 |
|---|---|---|
| `marguerite-avatar-iridescent.png` | 玛格丽特公主圆形虹彩头像（1024²） | 圆形裁切后水印落在裁切区外 |
| `marguerite-app-hero.png` | 首页 hero 插画（1024×1536，pastel 三色 + 玻璃卡 + 雏菊 + 虹彩珠） | 含手机框构图，用作展示底/营销面 |
| `marguerite-thinline-icon-sheet.png` | 12 枚 thin-line 图标参考表（1536×1024） | 参考用；生产图标按 §4 以 SVG 重绘 |

三张右下角含生成器「AI生成」水印：生产使用前裁切或重导出；头像因正圆裁切天然避开水印。

## 8. 本次验证证据

- `node webui/scripts/check-theme-scope.mjs` exit 0（world 选择器全部 `[data-theme="macaron"]`  scoped）。
- `node webui/scripts/check-webui-colors.mjs` exit 0（裸色/对比度守卫；日志 D:/temp/check-webui-colors.log）。
- `check-theme-differentiation / check-theme-contract / check-webui-radius / check-webui-motion` 均 exit 0。
- 未跑 `verify.sh --clean --all`（任务硬约束禁止）；本交付为设计层，完成声明以主题守卫 + 产物落盘为限。