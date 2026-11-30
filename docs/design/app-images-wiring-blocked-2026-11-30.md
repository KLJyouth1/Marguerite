# App 图片接线被卡住（2026-11-30 P7）

- 状态：**被卡住，未接线。绝不假装已接线。**
- 原因：图片文件不在仓库里，Muse 存储链接 2026-12-02 过期。
- 解卡条件（唯一）：Noah 在本机下载图片，转 WebP 后放进仓库对应目录，
  再做 `<img>` 接线。本任务不写任何指向不存在图片的 `<img>` 引用。

## 1. 5 张 App 图（App 视觉改版，提交 269f5cf）

| 图 | 目标路径 | 接线点（解卡后做，各 1–3 行） |
|---|---|---|
| hero-cloudsea | `workbench/frontend/src/assets/hero-cloudsea.webp` | App 首页 hero 区 |
| splash-cabin | `workbench/frontend/src/assets/splash-cabin.webp` | 启动闪屏 |
| empty-daisies | `workbench/frontend/src/assets/empty-daisies.webp` | 空状态页 |
| app-icon | `workbench/frontend/src/assets/app-icon.webp` | 应用图标 |
| panel-banner | `workbench/frontend/src/assets/panel-banner.webp` | 面板横幅 |

- 来源：Muse 存储链接，**2026-12-02 约 07:19 UTC 过期**；登记在
  App 改版设计文档 §10。过期后本机若未下载将无法取回。
- 现状：代码里三处 `<img>` 接线位是空的（改版时故意没写假引用）；
  云海主题 CSS 与 Mallow App 版 SVG 不受影响（不依赖这 5 张图）。

## 2. 6 张项目素材（第 8 批，提交 674e206f）

| 图 | 目标路径 |
|---|---|
| clip-promo-04-poster.jpg（第 4 支视频海报，取自 20 秒版第 9.5 秒帧） | `website/assets/video/` |
| login-side.jpg | `website/assets/` |
| video-hero.png | `webui/src/assets/` |
| coding-hero.png | `webui/src/assets/` |
| office-hero.png | `webui/src/assets/` |
| empty-state.png | `webui/src/assets/` |

- 来源：Muse 存储链接，**2026-12-02 约 07:20 UTC 过期**；登记在
  `docs/design/project-assets-2026-11-30.md`（76 行，6 条链接，已回读验证）。
- 现状：6 张图都不在仓库里，相关页面的图片引用须等图落地后再接；
  本任务未给任何一处写假引用。

## 3. 故意没补的（不是卡住，是不做）

- `assets/ui/` 三张真实界面截图：只能本机实拍，AI 图不能冒充。
- Mallow：纯 SVG/CSS 原创娃娃，不用位图。
- 品牌标志、“大肥鱼”、竞品素材：不在本次范围。

## 4. 解卡后 checklist（给接线的人）

1. Noah 本机下载 → 转 WebP（App 图）→ 按上表放进仓库。
2. 在对应位置加 `<img>`（App 图三处，项目素材按页面逐处加），
   每处回读验证文件存在。
3. 图片进仓库后，Muse 存储链接过期不再影响；过期前未下载的图须重新生成。
