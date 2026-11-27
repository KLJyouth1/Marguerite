# OpenMotion 适配：把“风格判断”变成可复核的动作

> 上游：`nexu-io/openmotion`（main）。本仓只提取**导演方法与审片纪律**，不复制其
> Studio、模板库、MCP 工具或云端生成通道。适配落在现有 `skills/`、`plugins/manifests/`
> 与视频工具上，**不新增页面**。

## 为什么做

此前 AI 视频的问题不是“没有提示词”，而是提示词只有气质词：

- “高级、丝滑、震撼、电影感”无法指导具体动作；
- 生成结果常常是整张图在推近/漂移，主体没有发生可辨认变化；
- 交付时只看“任务成功”，没有看“画面到底有没有动”。

OpenMotion 的有效部分恰好是三条：

1. 先定义“观众将经历怎样的变化”，再划镜头；
2. 关键动作发生在承载意义的主体上，镜头服务事件；
3. 用实际片段审片，先修表达与结构，再修节奏与细节。

## 落地形态

| 层 | 文件 | 作用 |
| --- | --- | --- |
| 插件清单 | `plugins/manifests/openmotion-director.plugin.json` | 只声明真实的技能与子代理；不声明未实现的 `openmotion.*` 能力或事件 |
| 技能 | `skills/openmotion-director/SKILL.md` | 三步工作流：编译 → 生成 → 审片 |
| 方法参考 | `skills/openmotion-director/references/motion-craft.md` | 动作设计判断（主体、时间形态、接点、声画） |
| 审片清单 | `skills/openmotion-director/references/review-rubric.md` | 硬失败、警告、人工必看、返工顺序 |
| 字段/失败码 | `skills/openmotion-director/references/action-schema.md` | 简报结构、`compile`/`audit` 输出码 |
| 可执行工具 | `skills/openmotion-director/scripts/openmotion.py` | `compile` / `audit` / `selftest`，只用标准库 + ffmpeg |

## `compile`：把形容词变成动作

输入（示例见 `references/example-brief.json`）：

```json
{
  "title": "第七夜的灯",
  "duration_s": 24,
  "promise": "观众从一盏将熄的灯，经历到整座城市重新亮起",
  "beats": [
    {"at_s": 0, "subject": "灯芯", "change": "灯芯从暗红变成稳定金色",
     "viewer_gain": "先看见希望", "camera": "从灯罩局部缓慢拉远", "sound": "划火柴"}
  ]
}
```

```bash
python skills/openmotion-director/scripts/openmotion.py compile brief.json --out motion-plan.json
```

输出：

- `verdict`：`pass` / `warn` / `fail`；
- `issues[]`：带 `severity`、`code`、`beat` 的逐条问题；
- `plan.beats`：规范化的动作脚本；
- `prompt`：可直接交给 `video_generate` 的提示词，已把事件、观看收益、镜头与声音写进去；
- `review_checklist`：生成后要看的项。

硬失败包括：`promise_adjective_only`、`change_not_observable`、`no_late_event`、
`too_few_beats`、`beat_order`。出现 `fail` 时**不要生成**，先改脚本。

## `audit`：用真实帧判断有没有动

```bash
python skills/openmotion-director/scripts/openmotion.py audit output.mp4 --out motion-audit.json
```

实现：

1. `ffprobe` 读尺寸/时长/帧率；
2. `ffmpeg` 以 6 fps 解码为灰度小帧；
3. 逐对帧计算：
   - `MAD`（平均绝对差）；
   - 16×16 块变化比例；
   - ±2 像素整体位移搜索后的残差（区分镜头运动与主体运动）；
   - 强切（MAD > 30 且多数块变化）；
4. 汇总 `motion_coverage`、`static_ratio`、`longest_static_s`、`camera_only_ratio`、
   `local_motion_ratio`、`cuts`；
5. 按固定阈值给 `pass/warn/fail`。

阈值（写在脚本常量与审片清单里，不藏在模型自评里）：

| 指标 | fail |
| --- | --- |
| `motion_coverage` | < 35% |
| `static_ratio` | > 65% |
| `longest_static_s` | ≥ 2.5s |

`camera_only_ratio > 75%` 且 `local_motion_ratio < 20%` 是 **warn**：说明只是整张图在推拉。

## 与现有视频工具的关系

| 工具 | 用法 |
| --- | --- |
| `video_generate` | 用 `motion-plan.json.prompt`；图生视频只锁首帧，段内运动仍由上游决定，不能宣称完全可控 |
| `code_video` / `code2video` | 按 `plan.beats` 写时间线；每段必须有主体变化 |
| `manim_video` | 让变化发生在公式/图形关系上，不用整块淡入代替推导 |
| Studio 工作流 | 作为审片步骤接在导出前；不新增页面 |

## 实测（本机，2026-11-21）

- `python ... openmotion.py selftest`：静止灰底 3s → `fail`（`motion_coverage=0`）；
  动态测试图 3s → `pass`（`motion_coverage=1.0`）。
- 对已有 24 秒先导片
  `deliverables/media-1116/drama/第七夜的灯_3D动态先导片_24s.mp4`：
  `verdict=warn`，`motion_coverage=60.1%`，`static_ratio=9.8%`，
  `longest_static_s=0.167s`，`local_motion_ratio=76.2%`，`mean_mad=2.24`。
  结论：**不是“全是图片”**，但整体帧间变化偏低（`low_energy` warning），
  动作幅度/主体尺度仍可加强。该报告保存在同目录 `motion-audit-openmotion.json`。
- 10 个离线单测通过（`python -m unittest discover -s skills/openmotion-director/scripts`）。

## 诚实边界

- 这是方法 + 本地测量，不是 OpenMotion Studio 的移植；没有模板库、MCP、云端生成。
- `audit` 只测运动，不测文字可读性、品牌准确性、声音质量；这些必须人工看片/审听，
  报告会明确输出 `readability_not_measured`。
- 没有 ffmpeg/ffprobe 时 `audit` 直接报环境错误，不给假分数。
- `pass` 不等于“好看”；它只证明“画面在动，且没有大段死静”。
