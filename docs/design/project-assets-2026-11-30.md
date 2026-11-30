# 全项目缺失素材清单与下载链接（2026-11-30）

> **先看这里：链接 3 天过期。** 下面 6 个 Muse 存储链接都在 **2026-12-02 15:20–15:24（北京时间）**过期。
> 请尽快下载，放到每行写明的目标路径，提交到 `muse-bridge` 分支（从本机推，二进制文件走不了快照推送）。
> 图片本身不在本仓库里——这个 md 只登记链接与目标路径；图片落盘、接线、验收都在 Noah 本机做。

## 一、素材总表

| # | 素材 | 目标路径（放进仓库的位置） | 用途 / 用在哪一屏 | 尺寸 | 字节数 | 来源 | Muse 存储链接 | 过期时间 |
|---|---|---|---|---|---|---|---|---|
| 1 | `clip-promo-04-poster.jpg` | `website/assets/video/clip-promo-04-poster.jpg` | 第 4 支视频（山顶小屋）在首页轮播里的专属海报 | 1280×720 | 128,152 | **取自 20 秒视频第 9.5 秒实帧**（非生成，与视频画面完全一致） | https://muse.ai/files/1577957952057089/1143980401693569/re6j2tf5quasd45nq8fe51k3/clip-promo-04-poster.jpg | 2026-12-02 07:20:22 UTC（15:20 CST） |
| 2 | `login-side.jpg` | `website/assets/login-side.jpg` | 登录页 `login.html` 侧边插画（石砌小屋 + 雏菊 + 云海 + 晨光，上方留白可叠表单） | 1120×2240 | 435,004 | AI 生成（Marguerite 原创） | https://muse.ai/files/1577957952057089/1148619764436306/4ce2ix2gp5ufjzpxdhrnhxob/media-generation-login-side-0-a55f0609-939c-449a-8d8c-459555677c8b.jpg | 2026-12-02 07:20:12 UTC（15:20 CST） |
| 3 | `video-hero.png` | `webui/src/assets/modes/video-hero.png` | 桌面端视频/后期模式主视觉（胶片条帧 + 云海 + 山顶小屋 + 雏菊） | 2048×1152 | 2,199,972 | AI 生成（Marguerite 原创） | https://muse.ai/files/1577957952057089/3865081030312488/74o77ivnzqa4rawpyv2k7bi8/video-hero.png | 2026-12-02 07:23:36 UTC（15:23 CST） |
| 4 | `coding-hero.png` | `webui/src/assets/modes/coding-hero.png` | 桌面端编程模式主视觉（代码窗口 + 手机模拟器 + 薄荷绿耳机 + 雏菊） | 2048×1152 | 2,252,728 | AI 生成（Marguerite 原创） | https://muse.ai/files/1577957952057089/29326330913693733/zqpb4g0g7eqhbh3upx53dyqx/coding-hero.png | 2026-12-02 07:23:58 UTC（15:23 CST） |
| 5 | `office-hero.png` | `webui/src/assets/modes/office-hero.png` | 桌面端办公模式主视觉（文档与演示页 + 墨蓝领结 + 雏菊 + 云海） | 2048×1152 | 2,247,076 | AI 生成（Marguerite 原创） | https://muse.ai/files/1577957952057089/1679363567187002/5zk13a50bokd9oneem9jl6kf/office-hero.png | 2026-12-02 07:24:03 UTC（15:24 CST） |
| 6 | `empty-state.png` | `webui/src/assets/empty-state.png` | 桌面端空状态插画（云海山顶空白画架 + 白雏菊，无人物无角色） | 2048×1152 | 1,989,724 | AI 生成（Marguerite 原创） | https://muse.ai/files/1577957952057089/1193595250281304/qs8oyxldye46f9vr0gfwtics/empty-state.png | 2026-12-02 07:24:09 UTC（15:24 CST） |

风格统一按第 4 支视频（20 秒版）的调子：柔和金色晨光 + 淡蓝、云海、白雏菊、花瓣飘落、画风柔和、平静温柔。
6 张图在上传前都已亲眼看过：无文字、无水印、无真实人物、无竞品元素、无品牌字标（字标只能用 `brand/` 的 SVG，绝不生成）。
生成快照溯源：video-hero `a1183efe-4d7c-4c58-a99a-1677a769a781:tuv7is`；
coding-hero `358f7aa2-0c3c-443c-8421-5b254ac6d7c6:6esa97`；
office-hero `47d72d37-6c07-402e-84fd-f73723b0498c:0ba56n`；
empty-state `51c2adfe-a68c-4662-9dd5-9e4c869bf992:y2qzhd`；
login-side `fe45efe2-44d1-4df2-8f0b-cc9f044e5336:boc3ez`。
（注：原定的 `/tmp` 三张抽帧在生成时已被系统清掉，webui 四张改用仓库现存的两张小屋静帧
`marguerite-website-staging/cabin-still-wide-13s.jpg`、`cabin-still-closeup-22s.jpg` 建立视觉印象，
画面要素与第 4 支视频一致，未影响生成。）

## 二、App 素材（不在本表，见另一路）

App（`workbench/frontend/`）的视觉改版与 8 张图由并行工作流负责，
设计文档与链接见 `docs/design/app-visual-refresh-2026-11-30.md`。
本表写成时那路还在进行中——App 的图以那份文档为准，不要从这里重复生成。

## 三、盘点结论：查过且确实不缺的

- **官网全部被引用图片都存在**（2026-11-30 逐一核对）：`assets/og-card.jpg`、
  `assets/brand/favicon.ico` / `favicon.svg` / `apple-touch-icon-180.png`、
  `assets/brand/svg/marguerite-logo-horizontal-dark.svg`、
  `assets/brand/svg/cabin-silhouette.svg`、`assets/video/splash-poster.jpg`、
  `assets/video/hero-poster.jpg`、鹈鹕案例三张 webp、`assets/ui/` 三张 webp、
  第 4 支视频 `assets/video/clip-promo-04.mp4`（20 秒版，已在 `cca0734`）。没有坏链。
- **品牌 `brand/` 完整**：按 `LOGO.md`，logo 各版式、favicon、PWA 图标、桌面/Android/iOS 图标、
  量子标一应俱全，不缺——也不应补，LOGO.md 禁止重绘与改色。
- **`webui/src/assets/` 本身存在**（`agents/`、`fonts/`、若干 css），只是之前一张图片都没有；
  本次 4 张是新增的模式主视觉与空状态，不是修坏链。

## 四、故意没补的（及原因）

- **`assets/ui/chat.webp` / `settings.webp` / `pet.webp`**：它们是“桌面端真实界面”截图，
  只能从 Noah 本机真实截取；用 AI 生成假截图冒充真实界面是不诚实的，所以不生成。
  若这三张将来要换，请在本机实拍后替换。
- **Mallow 娃娃**：纯 SVG/CSS，不生成图片；空状态插画里也刻意没画任何角色。
- **品牌标志与字标**：只能用 `brand/` 的 SVG，绝不重绘、改色或生成。
- **“大肥鱼”桌宠**：负面例子，形象/名字/梗一律不借用。
- **竞品素材**：任何竞品的图片、字体、文案一律不抄、不仿。

## 五、Noah 本机处理步骤

1. 在过期前（2026-12-02 15:24 CST 之前）把 6 个链接的图下载下来。
2. 按上表“目标路径”放进本地仓库对应位置（`webui/src/assets/modes/` 是新目录，需新建）。
3. 提交到 `muse-bridge`（不要动 `master`）。
4. 两个接线待办（本次只补素材，未改代码）：
   - 首页轮播现在 4 支视频共用一张 `hero-poster.jpg`；想让第 4 支用自己的海报，
     需在 `website/main.js` 里按当前 clip 切换 poster（`clip-promo-04-poster.jpg`）。
   - webui 四张图需在组件里引用（如 ModesView / VideoCanvas 的空状态与主视觉位），
     接线时再做；不接线也可以先放着，不影响现有功能。

## 六、诚实边界

- 每张图生成后都亲眼看过才上传；但**没有在真实浏览器或真机上验证过效果**——
  待 Noah 本机放置后验收。
- 本次没有跑任何构建或出包（`npm run build`、`vite build`、`package_workbench.py` 一律未跑），
  代码改动为零；只有这份 md 文档进了仓库。
- 生成额度：本次共生成 5 张 AI 图（上限 16 张，未用完）；第 4 支视频海报取自视频实帧，不占生成额度。
