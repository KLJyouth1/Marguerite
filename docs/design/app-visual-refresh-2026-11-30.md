# App 视觉改版（云海主题）— 设计文档（初稿）

> 日期：2026-11-30 · 桥头：`cca0734`（muse-bridge）· 指令：Noah 2026-11-29 23:12 PST
> 下令原文意：按 20 秒版第 4 支视频的风格改进 App 整体，动效、视觉效果、UI 特效拉满，
> 缺素材直接生成补上。
> 本文档是 A 路（设计系统）的初稿；B 路（App 壳与主界面）、C/D 路（图片）另行落稿。

## 1. 风格锚点

20 秒版第 4 支视频 `website/assets/video/clip-promo-04.mp4`（已进仓库，提交 `cca0734`，
大小 8,722,209 字节）。抽帧已目视：`/tmp/join-095.jpg`、`/tmp/join-105.jpg`、`/tmp/join-190.jpg`。

原始提示词（`~/workspace/marguerite-push-2026-11-30/delegated/fourth-video/docs/design/VIDEO-SOURCE.md` §1）：
柔和金色晨光、云海山顶、深色石砌小屋（石板坡顶 + 烟囱）、浅蓝长裙王冠女孩（背面远景）、
门口白雏菊、花瓣飘落、画风柔和、平静温柔充满希望、金蓝淡彩。

气质：**金蓝淡彩、雏菊、云海、花瓣、柔光**。动效要温柔克制（不花哨、不卡顿），不是夜店风。

## 2. 色板推导表

每色注明来源：品牌 `palette.json` 或视频帧取色。品牌权威值不可凭记忆改
（见 `LOGO.md` + `brand/spec/palette.json`）。

| 变量 | 值 | 来源 |
|---|---|---|
| `--cs-sky-top` | `#A9C6E8` | 帧：淡蓝天空 |
| `--cs-sky-mid` | `#E9F0FF` | 品牌 Petal（palette.json） |
| `--cs-horizon` | `#F7E3B0` | 帧：金色晨光地平线 |
| `--cs-gold` | `#E8B96A` | 帧：晨光金 |
| `--cs-gold-deep` | `#B98A2E` | 帧金加深（浅底文字用） |
| `--cs-lavender` | `#CBB8E6` | 帧：云海薰衣草 |
| `--cs-lavender-soft` | `#E6DEF5` | 帧薰衣草淡化 |
| `--cs-petal-pink` | `#EFA8BC` | 帧：飘落花瓣粉 |
| `--cs-daisy-heart` | `#F2B705` | 帧：雏菊花心金 |
| `--cs-teal` | `#256B73` | 帧：小屋木门青 |
| `--cs-stone` | `#5B5B68` | 帧：石砌小屋 slate |
| `--cs-ink` | `#0B0E14` | 品牌 Ink |
| `--cs-paper` | `#F7F7F8` | 品牌 Paper |
| `--cs-brand` | `#1A56DB` / 暗色 `#60A5FA` | 品牌蓝（主操作色，不变） |
| `--cs-strike` | `#F56600` | 品牌 Strike（面积 ≤4%：花心、i 点、动作/焦点/运行脉冲） |

深色主题（黄昏云海）：天空 `#1B2A4A` → 薰衣草 `#3A2E5C` → 地平线金 `#8A6A2F`；
表面 `rgba(22,29,41,0.72)`；文字 Petal `#E9F0FF`；品牌 `#60A5FA`。
深色下 `--cs-ink` 取 Petal（`#E9F0FF`，作正文色）、`--cs-paper` 取 Ink（`#0B0E14`），
`--cs-gold-deep` 取亮金 `#E8B96A`（深底上作文字色）——三处为深色适配的语义翻转，
色值本身仍来自上表，非新造色。

> **退役（2026-12-13）**：Android 侧的 `CsLavender`（对应 `--cs-lavender`）已随紫粉渐变一并删除；
> 夜景地平线 `CsNightHorizon` 由紫灰 `#57485A` 改为暖棕 `#5C4B3A`（与浅色晨光金同源，去掉紫色调）。
> `--cs-petal-pink` **未**退役：它只给启动页 / 仪式页的飘落花瓣着色（雏菊母题，不是渐变）。
> 上表其余行是视频帧取色的历史记录，webui 侧已归档的 React 原型未随之改动。

## 3. Tokens 清单（`cloudsea-tokens.css`，共 28 个 `--cs-*` 变量）

浅色 `:root` 与深色 `[data-theme='dark']` 两套；圆角与动效时长只在 `:root` 定义一次，
深色继承（单一真源）。

| 组 | 变量 | 浅色值 | 深色值 |
|---|---|---|---|
| 天空/地平线 | `--cs-sky-top` | `#A9C6E8` | `#1B2A4A` |
| | `--cs-sky-mid` | `#E9F0FF` | `#3A2E5C` |
| | `--cs-horizon` | `#F7E3B0` | `#8A6A2F` |
| 金/紫/粉 | `--cs-gold` | `#E8B96A` | `#E8B96A` |
| | `--cs-gold-deep` | `#B98A2E` | `#E8B96A` |
| | `--cs-lavender` | `#CBB8E6` | `#CBB8E6` |
| | `--cs-lavender-soft` | `#E6DEF5` | `#3A2E5C` |
| | `--cs-petal-pink` | `#EFA8BC` | `#EFA8BC` |
| | `--cs-daisy-heart` | `#F2B705` | `#F2B705` |
| | `--cs-teal` | `#256B73` | `#256B73` |
| | `--cs-stone` | `#5B5B68` | `#5B5B68` |
| 品牌锚点 | `--cs-ink` | `#0B0E14` | `#E9F0FF` |
| | `--cs-paper` | `#F7F7F8` | `#0B0E14` |
| | `--cs-brand` | `#1A56DB` | `#60A5FA` |
| | `--cs-strike` | `#F56600` | `#F56600` |
| 玻璃表面 | `--cs-surface-glass` | `rgba(255,255,255,0.72)` | `rgba(22,29,41,0.72)` |
| | `--cs-surface-glass-strong` | `rgba(255,255,255,0.88)` | `rgba(22,29,41,0.88)` |
| | `--cs-glass-border` | `rgba(255,255,255,0.65)` | `rgba(255,255,255,0.10)` |
| 辉光/柔阴影 | `--cs-glow-gold` | `0 0 24px rgba(232,185,106,0.45)` | `0 0 24px rgba(232,185,106,0.35)` |
| | `--cs-shadow-soft` | `0 8px 32px rgba(27,42,74,0.10)` | `0 8px 32px rgba(0,0,0,0.45)` |
| 圆角 | `--cs-radius-1` / `-2` / `-3` / `-pill` | `10px` / `14px` / `20px` / `999px` | 同浅色 |
| 动效时长 | `--cs-t-enter` | `320ms cubic-bezier(0.22,1,0.36,1)` | 同浅色 |
| | `--cs-t-breathe` | `2.4s ease-in-out infinite` | 同浅色 |
| | `--cs-t-petal` | `14s linear infinite` | 同浅色 |
| | `--cs-t-cloud` | `70s linear infinite` | 同浅色 |

## 4. 动效清单（`cloudsea-motion.css`，8 个契约类）

| 类 | 效果 | 关键参数 |
|---|---|---|
| `.cs-petals` | 固定花瓣飘落层，≤12 片，CSS 绘制花瓣形状（圆角椭圆），无图片 | `var(--cs-t-petal)` 14s，nth-child 分散位置/延迟 |
| `.cs-clouds` | 流动云海层，CSS 渐变/径向云团，无图片 | `var(--cs-t-cloud)` 70s，background-position 平移 |
| `.cs-breathe` | Mallow 呼吸 | 2.4s，scale 1→1.03 |
| `.cs-page-enter` | 面板进入：淡入 + 上移 8px | 320ms `cubic-bezier(0.22,1,0.36,1)` |
| `.cs-shimmer` | 加载微光（::after 扫光） | 1.8s ease-in-out |
| `.cs-press` | 按钮按压 | scale 0.97，120ms |
| `.cs-daisy-spin-slow` | 雏菊缓慢旋转，仅装饰位 | 24s 一圈 |
| `.cs-fade-up` | 通用淡入上浮（上移 12px） | 320ms |

全部 8 类在 `@media (prefers-reduced-motion: reduce)` 下停掉
（`animation: none !important; transition: none !important`，花瓣层隐藏、微光伪元素隐藏），
与 `global.css` 已有模式一致。

## 5. 效果层（`cloudsea-effects.css`）

| 类 | 用途 |
|---|---|
| `.cs-sky` | 天空渐变：淡蓝 → Petal → 金色地平线（深色自动切黄昏云海三色） |
| `.cs-glass` / `.cs-glass--strong` / `.cs-glass--glow` | 玻璃面板（`backdrop-filter: blur(14px)`）/ 强玻璃 / 金辉光 |
| `.cs-cloudsea` | 底部云雾带（配合 `.cs-clouds` 流动云团） |
| `.cs-daisy-pattern` | 雏菊纹样背景：纯 CSS 径向圆点阵列（白瓣 + 金心），无图片、无 SVG 依赖，低对比装饰 |
| `.cs-mallow` / `.cs-mallow--rail` (36px) / `.cs-mallow--splash` (72px) | Mallow 挂载尺寸与居中；动画本体由 `.cs-breathe` 提供 |

## 6. 与 Bloom 旧体系的关系（有记录的用户授权偏离）

- **这是 Noah 明确下令的例外。** 2026-11-29 23:12 PST，Noah 下令按 20 秒版视频风格
  改 App 整体、动效视觉拉满。Bloom 旧体系（`tokens.css` / `global.css`）明确禁渐变 /
  辉光 / 玻璃拟态；本次偏离只限新“云海”主题层（`cloudsea-*` 三文件），
  并在本文件、三个 CSS 文件头注释中均已写明。
- **新文件叠加，旧文件值未动。** 未改 `tokens.css` / `global.css` 的任何值；
  新变量全部以 `--cs-` 为前缀，不与 Bloom 变量重名；新类全部以 `.cs-` 为前缀，
  不与旧类重名。`main.tsx` 只在 `tokens.css` / `global.css` 的 import 之后加了 3 行
  import（`cloudsea-tokens.css`、`cloudsea-motion.css`、`cloudsea-effects.css`），
  其他任何东西未改。
- **品牌铁律未动。** 不重绘、不改色、不拉伸 logo；静态标志不加投影/渐变/3D/描边/
  玻璃拟态；不把标志放进另一枚圆角底板（App 图标本身除外）；不碰 `brand/` 任何文件；
  Strike 橙只做点缀、面积 ≤4%。
- Mallow（App 版娃娃）由 B 路按简报 §7 实现：与桌面端 DollCompanion 同源风格，
  状态只接真实信号（`online === null` → thinking；`online === false` → error；
  其余 idle 呼吸），绝不伪造 listening / celebrating / done。

## 7. 文件清单（本次 A 路交付，staging 镜像路径）

- `workbench/frontend/src/styles/cloudsea-tokens.css`（新建）
- `workbench/frontend/src/styles/cloudsea-motion.css`（新建）
- `workbench/frontend/src/styles/cloudsea-effects.css`（新建）
- `workbench/frontend/src/main.tsx`（改：仅 +3 行 import）
- `docs/design/app-visual-refresh-2026-11-30.md`（新建，本文档）

未碰：`tokens.css`、`global.css`、后端、打包、版本号（1.1.0）、任何 API 契约、
store / registry、`src/api/`、`src/types/`。未写进 `~/workspace/marguerite-app-build/`
（它是干净参照）。

## 8. 诚实验证章节（未跑的，一律写明） <!-- WALL-CLAIM-OK: 设计稿内部的范围表述，非实现覆盖率结论；实现完成度以 verify.sh 门禁实测为准 -->

自查（2026-11-30，本机，机械检查，非构建验证）：

- `main.tsx` 与参照副本 `diff`：仅 +3 行 import，其他逐行一致。
- 三份 CSS 括号闭合：`cloudsea-tokens.css` `{}` 2/2、`()` 11/11；
  `cloudsea-motion.css` `{}` 51/51、`()` 49/49；
  `cloudsea-effects.css` `{}` 12/12、`()` 33/33。全部平衡。
- 类名与契约一致：8 个动效类（§5）全部存在；效果类（§5 表）全部存在；
  无自造 token 名，契约变量（§4）全部定义。
- 无死引用：motion / effects 引用的 `--cs-*` 变量全部在 tokens.css 有定义
  （机械比对唯一一处“未定义”是 motion.css 注释里的 `--cs-t-*` 通配写法，
  非真实引用）；main.tsx 的 3 个 import 路径在 staging 内均存在；
  无未使用的 import（main.tsx 未新增除 CSS 外的 import）。
- TSX 语法自查：main.tsx 仅加 3 行 import 语句，括号/标签结构与原文一致，
  无新增 JSX。

**未跑、待 Windows 本机验证（绝不伪装通过）：**

- `npm run typecheck` / `tsc` 未跑（本机无完整检出、按简报要求不跑 build）。
- `npm run build` / `vite build` / `package_workbench.py` 未跑（简报明令禁止）。
- 真机视觉效果未验证：玻璃面板在真实窗口的 blur 表现、天空渐变与云海层的叠加、
  花瓣飘落 12 片的实际观感、深色黄昏云海的对比度，均须在 Windows 本机看过才算。
- 与 B 路组件（Splash / MallowApp / CloudseaBackdrop / DaisyPattern / App.tsx /
  OverviewPanel / States / index.html theme-color）的接线不在本次交付内，
  待 B 路完成后在完整检出上联调。

## 9. B 路组件（App 壳与主界面，2026-11-30 汇总补记）

| 文件 | 内容 |
|---|---|
| `src/components/ui/Splash.tsx`（新建） | 启动页：64px 雏菊（`.cs-daisy-spin-slow` 缓旋）+ Mallow 72px idle + 品牌名 + 底部 `.cs-shimmer` 金色微光条 + 6 片花瓣。只按时间淡出：1.2 秒后开始 450ms 淡出、1.65 秒卸载；不读引擎状态、不写连接文案。 |
| `src/components/ui/MallowApp.tsx`（新建） | React SVG 奶油色娃娃，与桌面端 DollCompanion 同源长相（viewBox 0 0 200 200、身子圆心 100,102 r66、腮红 `#f4a7b8`、眼 `#3d2c2e` 带高光），未照抄 Vue 文件。props：`state: 'idle' \| 'thinking' \| 'working' \| 'done' \| 'error'`、`size`（默认 36）。thinking 用组件内联 `<style>` keyframes `mallow-sway` 摇摆 + 橙色 `--cs-strike` 脉冲点（仅数点，≤4%），并同样加了 `prefers-reduced-motion` 停用；idle/working 用 `.cs-breathe` 2.4s 呼吸。 |
| `src/components/ui/CloudseaBackdrop.tsx`（新建） | 固定背景层：天空渐变 + `.cs-clouds` + `.cs-petals` 恰好 12 片 `<i>`，纯 CSS，无图片。天空 + 云海在 `z-index: -1` 固定层（`.app` 本身透明，正文在非定位层，天然画在背景之上）；花瓣为 fixed z-index 1 浮层，`pointer-events: none`。 |
| `src/components/ui/DaisyPattern.tsx`（新建） | 纯 SVG：`Daisy`（8 瓣白花 + 金花心）、`DaisyPattern`（72×72 可平铺 pattern，`useId` 避 id 冲突）、`CloudDivider`（云朵圆弧 + 中央小雏菊）。`DaisyPattern` 导出暂无调用方，供后续复用（导出组件不触发 `noUnusedLocals`）。 |
| `src/App.tsx`（改） | 挂载 `<CloudseaBackdrop />` 与 `<Splash />`；标题栏加天空渐变内联样式；rail 顶部放 Mallow 36px；每个 nav 分组标题旁加 12px 雏菊点缀。其余逻辑、store、registry、API 调用一字未动。 |
| `src/features/OverviewPanel.tsx`（改） | 顶部新增云海 hero 横幅（`.cs-page-enter`、天空渐变、`--cs-radius-3`、`--cs-shadow-soft`、40px 缓旋雏菊 + `CloudDivider`），标题「欢迎来到 Marguerite 工作台」+ 一句欢迎（用真实 `health.status`）；其余内容一字不动。 |
| `src/components/ui/States.tsx`（改） | `EmptyState` 加可选 prop `variant?: 'daisy'`（默认不变，传 `'daisy'` 时用雏菊代替图标）；`LoadingState` 根节点加 `.cs-shimmer`。签名外行为未改。 |
| `workbench/frontend/index.html`（改） | 仅加一行 `<meta name="theme-color" content="#A9C6E8">`，favicon 与标题未动。 |

**Mallow 状态映射（App.tsx，只接真实信号）**：`online === null`（正在探测）→ `thinking`；
`online === false`（离线）→ `error`；其余 → `idle`（2.4s 呼吸）。绝不伪造 listening /
celebrating / done。rail 处 title 文案与 conn 圆点文案一致（探测中 / 在线 / 离线）。

## 10. 素材清单（5 张 AI 生成图，Marguerite 原创，无第三方素材）

> **图片本身不在本次推送里**（二进制进不了快照）。5 张图已传到 Muse 文件存储，
> 链接为临时取用（约 48 小时过期），**不要把链接写进代码当作永久地址**；
> 由 Noah 从本机下载后放进“正式落点”，再由下次任务接线。
> **代码目前尚未引用这 5 张图**（引用不存在的文件会断链）：OverviewPanel hero、
> Splash、States daisy 变体三处现用 CSS 渐变 / SVG 雏菊实现；待文件落位后，
> 接线只需在三处把背景换成 `<img>`（各 1–3 行）。

| # | 文件 | 用途 | 尺寸 / 比例 | 字节数 | 存储链接（临时，约 48h） | 正式落点（待 Noah 本机） |
|---|---|---|---|---|---|---|
| 1 | `hero-cloudsea.png` | 主视觉背景（OverviewPanel 顶部 hero / 全局主视觉） | 2048×1152 / 16:9 | 2,029,682 | https://muse.ai/files/1577957952057089/1159881380260754/e51c500qxeharywde21bcr7h/hero-cloudsea.png（2026-12-02T07:19:23Z 过期） | `workbench/frontend/src/assets/hero-cloudsea.webp` |
| 2 | `splash-cabin.png` | 启动页插画（小屋 + 云海 + 背面女孩） | 1408×1760 / 4:5 | 2,885,206 | https://muse.ai/files/1577957952057089/1913490236679964/rfg82izeyw21pwucni6w3epa/splash-cabin.png（2026-12-02T07:19:47Z 过期） | `workbench/frontend/src/assets/splash-cabin.webp` |
| 3 | `empty-daisies.png` | 空状态插画（轻量、留白多） | 1600×1600 / 1:1 | 893,294 | https://muse.ai/files/1577957952057089/29716143101354871/ik3h8hh9zntzktjecv7vgng5/empty-daisies.png（2026-12-02T07:20:22Z 过期） | `workbench/frontend/src/assets/empty-daisies.webp` |
| 4 | `app-icon.png` | App 图标（仅 App 内标题栏/启动页，绝不进 `brand/`） | 1600×1600 / 1:1 | 391,162 | https://muse.ai/files/1577957952057089/1506903347564106/tpijbg8nx9wcmtioo3lp4xmj/app-icon.png（2026-12-02T07:23:36Z 过期） | `workbench/frontend/src/assets/app-icon.png` |
| 5 | `panel-banner.png` | 面板横幅图（云海 + 花瓣 + 远处小屋剪影，淡雅不抢正文） | 2352×1008 / 21:9 | 1,359,026 | https://muse.ai/files/1577957952057089/895332236970125/5j8kyhenu48hits85c1h1c55/panel-banner.png（2026-12-02T07:19:33Z 过期） | `workbench/frontend/src/assets/panel-banner.webp` |

- 目视检查：5 张均已目视合格（panel-banner 与 C 路 4 张由总协调员逐张看过；C 路亦自查过）。
  全部无文字、无水印、无真实人物、无商标、无竞品元素；女孩只画背面远景动画风格。
- 小瑕疵：`app-icon.png` 下方一片花瓣与雏菊花瓣轻微交叠，不影响识别，未重生成。
- 压缩与落点规范见 companion 文档 `docs/design/app-visual-refresh-image-specs-2026-11-30.md`
  （源文件 PNG 母版，上线转 WebP q80–85，单张 Web 端 ≤400 KB、包内 ≤600 KB）。

## 11. 汇总验证（总协调员，2026-11-30）

- **typecheck（本次实跑）**：在 `/tmp/app-verify`（参照克隆 + 本次 staging 覆盖）跑 `npm ci`（exit 0）+
  `npx tsc --noEmit`（exit 2，20 个报错）；同一命令在未改动的参照克隆 `/tmp/app-pristine` 上
  同样 exit 2、同样 20 个报错，**两份报错逐行相同，comm 差集为空**——
  **本次改版引入 0 个新类型错误**。20 个报错全部是**基线已有的** `src/api/client.ts` 问题
  （`BoardTask` / `BoardTasksResponse` / `BoardAgentRun` 三个类型未声明），与本次改版无关、
  本次未碰该文件、未修（超出“只改视觉”范围，记为遗留缺陷，见下）。
- **机械核对**：3 份 CSS 括号全部平衡；8 个动效类与 5 个效果类全部存在；motion/effects 引用的
  `--cs-*` 变量全部有定义；B 的 7 个文件括号平衡；App.tsx 的 `mallowState` 在 `online` 声明之后；
  OverviewPanel hero 的 `health.status` 在数据分支内；`main.tsx` diff 仅 +3 行 import。
- **图片**：5 张逐张目视合格（见 §10）。
- **未跑、待 Windows 本机验证（绝不伪装通过）**：`vite build` / `package_workbench.py`（简报明令禁止）；
  真机视觉效果（玻璃 blur、渐变与云海叠加、花瓣层叠、深色黄昏云海对比度、Splash 淡出时序）；
  图片落位后的三处 `<img>` 接线。
- **遗留缺陷（本次发现、基线已有、未修）**：workbench 前端基线 `tsc --noEmit` 即失败，
  20 个报错全在 `src/api/client.ts`（引用的 `BoardTask` / `BoardTasksResponse` /
  `BoardAgentRun` 类型在 `src/types/contract.ts` 里不存在）。这是功能层面的既有缺口，
  不在本次“只改视觉”范围内，未动；建议下次任务单独修。
