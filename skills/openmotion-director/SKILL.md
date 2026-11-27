---
name: openmotion-director
description: 用 OpenMotion 的导演方法提升 Marguerite 的视频风格判断与动态表现：先把“高级/丝滑/震撼”编译成可观察的主体变化与动作短句，再用真实帧审计视频是否真的在动，最后才交付。用于 AI 生视频、代码生成视频、分镜/提示词、成片审片与“全是图片没动起来”的返工；不用于安装 OpenMotion Studio，也不伪造不存在的视频生成能力。
version: 1.0.0
author: marguerite
intent:
  - AI 视频
  - 视频风格
  - 分镜
  - 动作设计
  - 审片
  - 动态表现
  - 提示词
  - 视频返工
allowed-tools: [read, write, shell_exec, video_generate, code_video, manim_video]
---

# OpenMotion 导演适配器

这一页只做三件事：**把气质词编译成动作、按动作脚本生成、用真实帧审片**。
它把 OpenMotion 的导演纪律接到 Marguerite 已有的视频工具上，不新增页面，也不假装
Marguerite 已经拥有 OpenMotion Studio 或云端视频模型。

## 何时用

- 用户说“高级一点、丝滑一点、电影感、震撼”，但没说画面里到底发生什么。
- 要写 AI 生视频提示词、代码生成视频的分镜，或返工“全是图片 / 没动起来”的成片。
- 要判断一支视频是“真的在动”，还是整张图在推拉、静态排版加入场。
- 要在交付前留下可复核的运动证据，而不是只凭模型自评“已完成”。

不用于：安装 OpenMotion Studio、调用不存在的视频 API、替代人工看片/审听。

## 三步工作流（按顺序，不跳步）

### 1. 编译：把形容词变成可观察事件

先写一句“**观众将经历怎样的变化**”，再写动作短句。每条至少包含：

```text
时间 | 主体 | 从什么状态到什么状态（可观察） | 观众获得什么 | 镜头 | 声音
```

把简报写成 JSON（示例见 `references/example-brief.json`），然后运行：

```bash
# 以 Marguerite 仓库根目录为 cwd；若当前工作区是用户项目，先用 read 定位脚本再传绝对路径
python skills/openmotion-director/scripts/openmotion.py compile brief.json --out motion-plan.json
```

- `verdict=fail`：不要继续生成。按 `issues[].code` 改简报，尤其是
  `change_not_observable`、`no_late_event`、`promise_adjective_only`。
- `verdict=pass/warn`：把 `motion-plan.json` 里的 `prompt` 作为视频生成提示词，
  `plan.beats` 作为分镜/时间线。不要另写一套只有形容词的提示词。

硬规则：

- 只有位移、缩放、透明度变化时，确认它揭示了关系，而不是仅重排版。
- 关键动作要发生在承载意义的主体上（字形、产品局部、数据关系、角色、材料），
  不是只移动展示容器。
- 后半段必须有新事件或结果落点；标题、Logo、缓慢推近不能填满时长。
- 镜头运动必须有理由，并让关键变化在可读景别完成。

### 2. 生成：接到 Marguerite 现有工具

按可用能力选择，不虚构：

| 场景 | 工具 | 说明 |
| --- | --- | --- |
| 有视频输出模型的档案 | `video_generate` | 用 `motion-plan.json.prompt` 作为 prompt；图生视频只锁首帧，段内运动仍由上游决定 |
| 代码/网页生成视频 | `code_video` / `code2video` | 按 `plan.beats` 写时间线；每段必须有主体变化，不要逐页卡片 |
| Manim 数学/图解 | `manim_video` | 让变化发生在公式/图形关系上，不用整块淡入代替推导 |
| 已有素材剪辑 | 现有媒体工具 | 先审片，再决定补拍/补运动/改剪辑 |

没有视频生成能力时，明确说明“只能交付动作脚本/分镜”，不要用静态图拼成视频冒充生成。

### 3. 审片：用真实帧判断，不用自评

```bash
# 同上：脚本在 Marguerite 仓库内，不要假设用户项目里也有这个相对路径
python skills/openmotion-director/scripts/openmotion.py audit output.mp4 --out motion-audit.json
```

审片器只测量**运动**，输出：

- `metrics.motion_coverage`：相邻采样帧中有明显变化的比例；
- `metrics.static_ratio`：几乎无变化的帧比例；
- `metrics.longest_static_s`：最长静止段；
- `metrics.camera_only_ratio`：运动中有多少只是整体镜头位移；
- `metrics.local_motion_ratio`：主体/局部运动占比；
- `issues[]`：`mostly_static`、`static_dominant`、`dead_air`、`camera_only`、`overcut` 等。

判定口径：

| 现象 | 结论 |
| --- | --- |
| `motion_coverage < 35%` | **fail**：大部分时间是静态图/静止画面 |
| `static_ratio > 65%` | **fail**：静态占比过高 |
| `longest_static_s >= 2.5s` | **fail**：超过 2.5 秒没有新事件 |
| `camera_only_ratio > 75%` 且 `local_motion_ratio < 20%` | **warn**：只是整张图在推拉 |
| `mean_mad < 3` | **warn**：动作幅度/主体尺度可能太小 |

`fail` 不交付；先修分镜/主体动作/景别，再重跑。`warn` 可以交付，但必须在交付说明里
写清哪一项没达标、为什么。**`pass` 也不等于好看**：文字可读性、品牌准确性、声音质量
必须人工看片/审听，审片器会明确输出 `readability_not_measured`。

## 审片时按这个顺序看

1. **表达**：观众是否经历了承诺的变化？主体身份、产品行为、数据关系是否准确？
2. **动作**：关键动作是否有起势、变化、落点？主体是否真的在动？
3. **节奏**：快段与停顿是否有职责差异？动作结束后是否进入空转？
4. **接点**：相邻段落是延续、对照还是切断？理由是否成立？
5. **声画**：声音是否锚定接触、到位、语义替换，而不是每个动画起点配一个音效？
6. **可读性**：文字在运动期间是否清楚，落点是否保留可读状态？

先修表达与结构，再修节奏与运动细节；修完复看受影响区间与接点，不无限加效。

## 参考

- `references/action-schema.md`：简报字段与失败码。
- `references/motion-craft.md`：从 OpenMotion 提炼的动作设计判断。
- `references/review-rubric.md`：审片清单与常见误判。
- `references/example-brief.json`：可运行示例。

## 诚实边界

- 本技能是**方法 + 本地测量**，不是 OpenMotion Studio 的移植，也不包含它的模板库、
  MCP 工具或云端生成通道。
- 审片器读取的是解码后的灰度帧，能判断“有没有动、动在哪”，不能判断“动得好不好看”。
- 没有 ffmpeg/ffprobe 时 `audit` 会报环境错误，不会给出假分数。
- 真实 1:1 复刻参考片、30 集连续剧式生成仍需要外部素材/模型；没有就如实说明。
