# 第 4 支宣传视频：来源与许可（VIDEO-SOURCE.md）

> 对应文件：`website/assets/video/clip-promo-04.mp4`（轮播第 4 支，名称“山顶小屋”）
> 生成日期：2026-11-30（UTC+8，Noah 冲刺期间由 Muse 生成）
> 本文件与 `fourth-video-2026-11-30.md` 一并 staged，未推送。

## 1. 来源：AI 生成（原创，无第三方素材）

- 生成工具：Muse 媒体生成管线（`media.generate_video`，视频生成子代理）。
- 生成次数：**1 次即成功**（任务预算最多 2 次，未用第 2 次）。
- 生成快照 id：`abfbb910-3eaa-47b8-a152-da753184cff0:k0vnwq`
  （媒体管线内部快照标识，仅作溯源用，不是外部链接）。
- 生成后处理：无剪辑、无调色、无拼接、无配音；仅把生成器输出的文件重命名为
  `clip-promo-04.mp4`。ffprobe 实测：10.0 秒、1280×720、H.264 + AAC、4,526,600 字节。

### 完整提示词（逐字）

> A gentle cinematic short film, soft warm morning light, no text, no watermark,
> no real people: a small dark stone cabin with a slate roof and chimney stands
> on a quiet mountaintop above a sea of clouds; white daisies bloom beside the
> stone steps at its door; a young girl in a pale blue long dress and a small
> crown stands at the doorway, seen from behind at a distance in a painterly
> animated style; petals drift slowly in the breeze; the camera glides slowly
> forward and slightly upward, clouds flowing below the mountain; calm, tender,
> hopeful mood; soft golden and pale-blue palette

### 调性依据（只取意象，不抄任何他人画面与文案）

- 锚点是 Marguerite 自家品牌片 `clip-promo-bg.mp4` 约 11–23 秒“山顶加冕”段：
  云海山顶深色石砌小屋 + 戴王冠浅蓝长裙女孩 + 门口白雏菊
  （定位证据：`~/workspace/marguerite-website-staging/CABIN-FINDING-ROUND2.md`；
  抽帧静帧 `cabin-still-wide-13s.jpg`、`cabin-still-closeup-22s.jpg`）。
- Qoder 调研文档（`marguerite-inspiration/round5/QODER-INSPIRATION.md`）只看了
  “调性先定、分镜先确认、再生成”的方法论一句，未采用 Qoder 的任何画面、文案、
  名字、品牌元素；本片无任何竞品元素。

## 2. 许可说明

- **原创生成**：本片由上述提示词经 AI 视频生成管线全新生成，不含任何第三方
  视频、图片、音乐或字体素材；画面中无真实人物肖像（女孩为动画风格背面远景，
  无面部、无可识别真人），无文字、无水印、无商标、无竞品标识。
- **无需外部授权**：无第三方权利需要取得许可；无需署名第三方。
- **使用范围**：作为 Marguerite 官网首页首屏轮播第 4 支宣传视频使用，与前三支
  同等地位；遵循官网改版约束——不替换、不改动现有三支与视频开屏。
- **权利归属**：按 Noah 的授权（设计素材可由 Muse 自行生成），本片作为 Marguerite
  项目的官网资产随仓库 `muse-bridge` 分支管理；若 Noah 另有授权安排，以他的决定为准。

## 3. 目视核对记录

- 方法：ffmpeg 从新视频每秒抽 1 帧（共 10 帧），目视第 1、5、10 帧。
- 结果：第 1 帧（小屋全景 + 女孩背影 + 门口雏菊）、第 5 帧（王冠、花瓣、云海）、
  第 10 帧（镜头上摇后云海全景 + 女孩背影）均与提示词一致；全程无文字、无水印、
  无真实人物肖像、无竞品元素。抽帧为临时文件，已删。
- 未在真实浏览器里播放验证（遗留风险，见 `DECISION.md`）。

## 4. 延长版（20 秒，2026-11-30，Noah 决定拼长）

- 第二段：用原生成快照 `abfbb910-3eaa-47b8-a152-da753184cff0:k0vnwq` 做续生成
  （`media.generate_video` + `resume_from_snapshot_id`），续写提示词与原片同调：
  同一座云海山顶小屋、同一位浅蓝长裙王冠女孩（背面远景）、镜头继续缓慢前推上摇、
  云海流动、花瓣飘落、无文字、无水印、无真实人物、温柔希望、金蓝淡彩。
  新快照 `abfbb910-3eaa-47b8-a152-da753184cff0:k5xhpl`，第二段 10.0 秒、1280×720、
  H.264 + AAC、4,236,089 字节。
- 拼接：ffmpeg concat demuxer，`-c copy` 无重编码，第一段 + 第二段 =
  **20.043 秒、1280×720、H.264 + AAC、8,722,209 字节**。原 10 秒版备份为
  `clip-promo-04-10s-backup.mp4`（同目录，仅本地留存，不进仓库）。
- 接点核对（目视 9.5 / 10.5 / 19 秒三帧）：两段同一位女孩、同一身浅蓝长裙与王冠、
  同一座石砌小屋、同一丛白雏菊、同一套金蓝淡彩；接点是一次跳切到更近的小屋镜头
  （非无缝连续运镜，但属于正常镜头切换、无穿帮）；全程无文字、无水印、无真实人物。
- 未在真实浏览器里播放验证（与原片同一遗留风险）。
