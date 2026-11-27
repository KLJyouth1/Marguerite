# Agent lessons / 会话蒸馏索引

这个目录放“给严工和后续智能体读”的实战经验，不放逐字聊天记录。

| 文件 | 状态 | 用途 |
|---|---|---|
| [`2026-session-distillation-v2.md`](./2026-session-distillation-v2.md) | 2026-11-22 可复核版 | 本机 409 会话/8,977 消息的聚合边界、真实用户要求、坏模式、严工规则 v3、影视专章 |
| [`2026-marguerite-session-distillation.md`](./2026-marguerite-session-distillation.md) | 保留，已加范围警示 | 旧版聚合；后台/经济/积分任务清单无法由本机 DB 复核，只能当候选材料 |
| [`../audit/2026-11-22-fog-harbor-continuity-audit.md`](../audit/2026-11-22-fog-harbor-continuity-audit.md) | 本次审计 | 《雾港来信》7×10s 成片的 19 个连续性问题、代码证据、修复路线 |

配套可执行物：

- `scripts/check-film-continuity.py`：连续性检查器（`--self-test` 内置正反例）。
- `scripts/video/fog_harbor_continuity.json`：本次 7 镜的失败契约，故意保留缺口。
- `skills/film-continuity-supervisor.yaml`：影视连续性监工技能。
- `skills/screenplay-studio.yaml`：剧本工作台，已加人物/道具/连续性圣经要求。

## 读法

1. 先读 v2 的“证据边界”，不要把压测会话当用户偏好。
2. 再看“真正反复出现的要求”和“坏模式”，这些是行为规则。
3. 做影视任务时，先读审计报告的“根因/修复路线”，再按 `film-continuity-supervisor` 的顺序执行。
4. 旧版只用于对照，不用于引用具体后台/经济结论。