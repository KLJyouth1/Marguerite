# 第 4 支宣传视频：决定记录（DECISION.md）

> 日期：2026-11-30 · 分支 `muse-bridge`（基线头 `e6b8157d`）· 全部 staged，未推送，未改仓库。

## 决定

1. **采用 AI 生成的 `clip-promo-04.mp4` 作为第 4 支宣传视频**（1 次生成即成功，
   未用第 2 次预算），轮播名称定为“山顶小屋”，排在瀑布之后、回到品牌片之前。
2. **按第 8 批清单（`docs/design/fourth-video-checklist-2026-11-30.md`）改码**：
   `main.js` 4 处（轮播顺序注释、`CLIPS` 追加、`CLIP_NAMES` 追加、自检注释“三段”→“四段”），
   `index.html` 2 处（视频区注释“三段”→“四段”、静态计数 `1 / 3`→`1 / 4`），
   其余一字未动。计数行本来就用 `CLIPS.length`，无 hardcode 的 3 可改。
3. **第 4 支暂无专属海报**，沿用轮播共用的 `hero-poster.jpg`（只在加载前显示）；
   不动现有三支的海报与开屏 splash。

## 理由

- 调性锚点是自家品牌片“山顶加冕”段（云海山顶小屋 + 王冠女孩 + 门口白雏菊），
  第 4 支是把品牌片里一闪而过的意象单独展开，轮播收束在雏菊与小屋的视觉母题上，
  与前三支同源、顺序合理。
- 生成一次成功：10 帧抽帧核对第 1/5/10 帧，石砌小屋、云海、白雏菊、浅蓝长裙 +
  王冠女孩（背面远景）全程在场，无文字、无水印、无真实人物肖像、无竞品元素。
- 改动面最小：`diff` 原文 vs 副本只有 6 行；轮播按 `ended` 切片，10 秒片子无需改轮播逻辑。

## 证据

- 自检脚本 `selfcheck.py`：**23/23 通过，退出码 0**。输出全文：
  ```
  [PASS] CLIP_NAMES 长度为 4 — CLIP_NAMES = ['品牌片', '深海鱼群', '瀑布', '山顶小屋']
  [PASS] CLIPS 清单含第 4 支 — ['assets/video/clip-promo-bg.mp4', 'assets/video/hero.mp4', 'assets/video/band.mp4', 'assets/video/clip-promo-04.mp4']
  [PASS] CLIP_NAMES 第 4 项为“山顶小屋”
  [PASS] 轮播顺序注释含第 4 支
  [PASS] 自检注释改为“恰好四段”
  [PASS] index.html 静态计数为 1 / 4
  [PASS] index.html 视频区注释为四段
  [PASS] 原有文件引用仍在：assets/video/clip-promo-bg.mp4
  [PASS] 原有文件引用仍在：assets/video/hero.mp4
  [PASS] 原有文件引用仍在：assets/video/band.mp4
  [PASS] 四支顺序：品牌片 → 鱼群 → 瀑布 → 新片
  [PASS] CLIPS 与 CLIP_NAMES 一一对应
  [PASS] 计数用 CLIPS.length（无写死总数）
  [PASS] 轮播区无残留“三段/三支”文案（其余处如剪贴板“三段降级”与轮播无关，原样保留）
  [PASS] index.html 无残留“三段/1 / 3”轮播文案
  [PASS] 开屏 splash 视频引用未变
  [PASS] 开屏 splash 海报引用未变
  [PASS] 开屏 splash 结构未变（data-splash / 跳过按钮）
  [PASS] 首屏默认视频仍为品牌片
  [PASS] 现有三支海报引用未变
  [PASS] 新视频存在、可读、非空 — clip-promo-04.mp4，4526600 字节
  --- ffprobe 输出 ---
  codec_name=h264
  width=1280
  height=720
  codec_name=aac
  duration=10.000000
  [PASS] ffprobe 读出时长 — duration=10.000000s
  [PASS] ffprobe 读出分辨率 — 1280x720
  通过 23 项，失败 0 项。
  自检全部通过。
  ```
  （注：首轮自检 22/23，有 1 项是自检脚本自身的断言写得过宽——把 `main.js:5`
  剪贴板“三段降级”等与轮播无关的旧文案也算了进去；已把该断言收窄到轮播区，
  重跑后 23/23。代码本身未因此再改。）
- ffprobe 实测：**时长 10.000000 秒，分辨率 1280×720，H.264 + AAC，4,526,600 字节**。
- 副本与 GitHub 原文 md5 核对一致后再改；`diff` 只有 §2 所列 6 行。
- 基线文件均经 GitHub 连接器只读读取：`website/main.js`（SHA
  `46101f651d095aec05ebd99ffafa6f450ea68f24`）、`website/index.html`、
  `docs/design/fourth-video-checklist-2026-11-30.md`（SHA
  `3c80313bcbecd1f9e555204ebf809b39db7a72cb`），均为 `muse-bridge` 头 `e6b8157d`。

## 遗留风险

1. **视频未在真实浏览器里播放验证**：轮播完整走一圈（品牌片 → 鱼群 → 瀑布 →
   山顶小屋 → 回品牌片）、计数 `1 / 4`→`4 / 4`、“正在播放：山顶小屋”与画面
   一致、暂停/减少动效行为，均只按代码推断，未实测。合并前须在完整检出上用本地
   静态服务器实测。
2. **网站自检脚本的“三段”断言未在仓库内找到同步点**：`main.js:829` 注释已改为
   “恰好四段”，但 `scripts/verify.sh` 全文 grep 无 `HERO_CLIPS` 相关断言，
   GitHub `search_code` 查 `MARGUERITE_HERO_CLIPS` 返回 0 条——断言“三段”的自检
   脚本原文不在本头仓库内（可能在未推送的本地脚本或另一处）。合并时须在完整检出上
   找到它并同步改为四段，否则 `verify.sh --website` 会失败。
3. **时长偏短**：第 4 支 10.0 秒，前三支为 23/30/30 秒。轮播按 `ended` 切片，
   功能上无问题；是否拼长到 20 秒以上由 Noah 定夺，不建议循环拼接同一段画面凑时长。
4. **无专属海报**：第 4 支沿用 `hero-poster.jpg`；如需专属海报，另行提供并只在
   轮播逻辑内接。
5. **本项范围外（明确不属于本项）**：`login.html` 是否被静态托管收录、官网其他
   页面的改动、部署包是否携带新视频文件，均须在完整检出 / 部署环节另行确认。
6. **未推送、未上线**：本目录全部内容均为 staged 文件，未向仓库推送任何内容；
   所谓“支持 4 支”只在副本层面成立，仓库现状仍是 3 支。
