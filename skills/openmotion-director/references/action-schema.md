# 动作脚本字段与失败码

## 最小简报

```json
{
  "title": "第七夜的灯",
  "duration_s": 24,
  "audience": "喜欢都市奇幻短片的观众",
  "promise": "观众从一盏将熄的灯，经历到城市重新亮起",
  "beats": [
    {
      "at_s": 0,
      "subject": "灯芯",
      "change": "灯芯从暗红变成稳定金色",
      "viewer_gain": "先看见希望",
      "camera": "从灯罩局部缓慢拉远",
      "sound": "划火柴"
    },
    {
      "at_s": 8,
      "subject": "窗外城市",
      "change": "街灯从近到远依次亮起",
      "viewer_gain": "理解这盏灯与城市的关系",
      "camera": "保持中景，不抢主体",
      "sound": "低频铺底进入"
    },
    {
      "at_s": 16,
      "subject": "女孩",
      "change": "她抬头，瞳孔映出灯光并眨眼",
      "viewer_gain": "把城市的变化收回到人物",
      "camera": "近景，轻微跟随抬头",
      "sound": "呼吸声"
    }
  ]
}
```

## 字段

| 字段 | 必填 | 说明 |
| --- | --- | --- |
| `title` | 是 | 片名/项目名 |
| `duration_s` | 是 | 总时长（秒），必须 > 0 |
| `audience` | 否 | 受众；影响信息密度与可读性 |
| `promise` | 是 | “观众将经历怎样的变化”，不能只有气质词 |
| `beats[].at_s` | 是 | 事件开始时间，必须严格递增，第一条为 0 |
| `beats[].subject` | 是 | 发生变化的主体（不是“画面”“整体”） |
| `beats[].change` | 是 | 可观察的状态变化；不能只写“高级/丝滑/震撼” |
| `beats[].viewer_gain` | 建议 | 观众因此获得什么理解/感受 |
| `beats[].camera` | 否 | 镜头运动；必须服务事件 |
| `beats[].sound` | 否 | 声音锚点；对齐接触/到位/语义替换等感知事件 |
| `beats[].duration_s` | 否 | 该动作持续时间；不填则到下一事件 |

## 失败码（`compile` 输出）

| code | 严重度 | 含义 / 修法 |
| --- | --- | --- |
| `title_missing` | fail | 补片名 |
| `duration_invalid` | fail | `duration_s > 0` |
| `promise_missing` | fail | 写“观众从 X 经历到 Y” |
| `promise_adjective_only` | fail | 把“高级/丝滑/震撼”换成可观察变化 |
| `beats_missing` | fail | 至少写动作短句 |
| `too_few_beats` | fail | 至少 3 条；不是凑数，是让时间有发展 |
| `first_beat_not_zero` | fail | 第一条从 0 秒开始 |
| `beat_order` | fail | 时间严格递增 |
| `beat_out_of_range` | fail | 最后一条早于总时长 |
| `subject_missing` | fail | 写清谁/什么在变 |
| `change_missing` | fail | 写清变化 |
| `change_not_observable` | fail | 改成“从 A 到 B”“打开/亮起/穿过/停住”等可观察事件 |
| `no_late_event` | fail | 后半段加新事件或结果落点，不要用标题/Logo/推近填时间 |
| `viewer_gain_missing` | warn | 补“观众获得什么” |
| `duplicate_change` | warn | 后续应推进，不要重复同一入场 |
| `long_gap` | warn | 确认长间隔内有持续发展，而不是空转 |

## 审片失败码（`audit` 输出）

| code | 严重度 | 含义 |
| --- | --- | --- |
| `mostly_static` | fail | 运动覆盖率 < 35% |
| `static_dominant` | fail | 静态帧占比 > 65% |
| `dead_air` | fail | 最长静止段 ≥ 2.5 秒 |
| `camera_only` | warn | 运动主要来自整体镜头位移 |
| `overcut` | warn | 强切过多，确认不是碎剪掩盖空转 |
| `low_energy` | warn | 整体帧间变化偏低 |
| `readability_not_measured` | info | 文字/品牌/声音未测，必须人工看片审听 |
