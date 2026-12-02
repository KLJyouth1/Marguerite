# App 视觉改版（云海主题）— 图片规格说明 IMAGE-SPECS

> 存放目录：`~/workspace/app-visual-refresh/assets/`（staging，不进仓库、不进 `marguerite-app-build/` 参照克隆）。
> 风格锚点：STYLE-BRIEF §1——柔和金色晨光 + 淡蓝、云海山顶、石砌小屋、白雏菊、花瓣飘落、画风柔和、平静温柔充满希望。
> 铁律：全部 5 张均无文字、无水印、无真实人物、无商标、无竞品元素。

## 通用规范

- **格式**：源文件一律 PNG（无损母版，保留在 assets/ 供以后重压）；App 内实际引用时按需转码——照片感强的横幅/背景用 **WebP（quality 80–85）** 或 **JPEG（quality 82–85，渐进式）**；图标与线条感强的插画保留 PNG；需要透明底的（App 图标以外一般不需要）才用 PNG-32。
- **压缩建议**：上线前统一过一遍压缩再进包——PNG 用 `pngquant`（256 色）或 `oxipng -o 4 --strip all`；WebP/JPEG 用 `cwebp -q 82` / `mozjpeg -quality 82`；目标是单张 Web 端 ≤ 400 KB、桌面包内单张 ≤ 600 KB，视觉上与母版无可察觉差异（PSNR ≥ 40 dB 目视抽查即可）。不要直接把生成器原图（1–3 MB）塞进安装包。
- **缩放**：只向下缩放、不放大；提供 1x/2x 两档时，2x 按下表“推荐尺寸”出，1x 取一半；CSS 里一律 `object-fit: cover` + 固定宽高比容器，避免拉伸变形。
- **色彩**：sRGB；淡雅低饱和为主，品牌橙（`#F56600`）只做点缀、面积 ≤ 4%（花心、焦点），不得出现在大面积背景里。
- **Muse 文件存储链接有时效**（见各图 `expires_at`，约 2 天）：链接只作临时取用，**不要把存储链接写进代码或文档当作永久地址**；正式交付时由 Noah 从本机把文件放进仓库对应路径（见“正式落点”列）。
- **版权/来源**：5 张均为本次 AI 生成的原创插画，无外部素材、无需署名；不得替换 `brand/` 下任何平台图标文件（App 图标仅供 App 内标题栏/启动页使用）。

## 5 张图一览

| # | 文件 | 用途 | 推荐尺寸（2x 母版） | 宽高比 | 格式（上线） | 正式落点（待 Noah 本机） |
|---|---|---|---|---|---|---|
| 1 | `hero-cloudsea.png` | 主视觉背景（OverviewPanel 顶部云海 hero 横幅 / 全局主视觉） | 2048×1152 | 16:9 | WebP q82（或 JPEG q85） | `workbench/frontend/src/assets/hero-cloudsea.webp` |
| 2 | `splash-cabin.png` | 启动页插画（Splash 全屏/居中主视觉，小屋 + 云海） | 1408×1760 | 4:5 | WebP q82 | `workbench/frontend/src/assets/splash-cabin.webp` |
| 3 | `empty-daisies.png` | 空状态插画（EmptyState 雏菊变体，轻量、留白多） | 1600×1600 | 1:1 | WebP q80（或 PNG-8） | `workbench/frontend/src/assets/empty-daisies.webp` |
| 4 | `app-icon.png` | App 图标（仅 App 内标题栏/启动页使用，主体居中、留边距） | 1600×1600 母版；实际出 512/256/128/64/32 多尺寸 | 1:1 | PNG（多尺寸 `.png`，或 `.ico/.icns` 由打包时生成） | `workbench/frontend/src/assets/app-icon.png`（绝不进 `brand/`） |
| 5 | `panel-banner.png` | 面板横幅图（各面板顶部装饰背景，云海 + 花瓣 + 远处小屋剪影，淡雅低饱和、不抢正文） | 2352×1008 | 21:9 | WebP q80（或 JPEG q82）；CSS 上叠一层 `rgba(255,255,255,0.35)` 白雾可再降存在感 | `workbench/frontend/src/assets/panel-banner.webp` |

## 各图实测（生成器原图）

| 文件 | 实际像素 | 字节数 | 目视检查 |
|---|---|---|---|
| `hero-cloudsea.png` | 2048×1152 | 2,029,682 | 另组生成（D 组未复核） |
| `splash-cabin.png` | 1408×1760 | 2,885,206 | 另组生成（D 组未复核） |
| `empty-daisies.png` | 1600×1600 | 893,294 | 另组生成（D 组未复核） |
| `app-icon.png` | 1600×1600 | 391,162 | 另组生成（D 组未复核） |
| `panel-banner.png` | 2352×1008（21:9 精确） | 1,359,026 | ✅ D 组目视合格：云海 + 金色地平线 + 淡蓝/薰衣草天空 + 远处石砌小屋剪影 + 右下白雏菊 + 飘落花瓣；无文字/水印/人物/商标；中左部大面积淡色留白，正文可直接叠放 |

## panel-banner.png 存储链接（D 组）

- URL：<https://muse.ai/files/1577957952057089/895332236970125/5j8kyhenu48hits85c1h1c55/panel-banner.png>
- expires_at：`2026-12-02T07:19:33+00:00`（UTC；即 PST 2026-12-01 23:19:33）
- 生成：media.generate_image 1 次调用（D 组预算 1/1，用完）；未重生成。
