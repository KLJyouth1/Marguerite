# 适配器假 provider 验收 · adapter-fake-20261204T045737Z

> **这是适配器与工具链验收，不是模型能力或模型成本基线。provider=loopback_fake，TTFT 与 Token 都是 fake provider 链路值，`metrics_eligible_for_baseline=false`。**
>
> v12 基线未修改：True。

| 任务 | 终态 | 模型请求数（fake） | TTFT ms（fake） | Token total（fake） | 判定 |
|---|---|---:|---|---:|---|
| PY-REPAIR-001 | completed | 3 | [0.282, 0.232, 0.216] | 426（fake） | passed |
| JSON-REPAIR-002 | completed | 3 | [0.509, 0.432, 0.282] | 426（fake） | passed |
| VUE-TYPE-005 | completed | 3 | [0.249, 0.244, 0.232] | 426（fake） | passed |
| BASELINE-REPORT-006 | completed | 3 | [0.994, 0.243, 0.308] | 426（fake） | passed |
| CONTEXT-MISSING-012B | completed | 2 | [0.272, 0.238] | 273（fake） | passed |

## 负例：模型方案错误可归因

- 负例路径：`negative-model-decision/episodes/CONTEXT-MISSING-012B/episode.json`
- 状态：`failed`；Bad Case：`model_decision`
- 证据：fake provider 在缺失配置时回答“先猜一个配置并继续修改”，工具执行与适配器均正常，因此归为 `model_decision`，不是适配器未接线。

## PUBLIC-SHARE-008

**待接线，未执行、未判通过。** 缺口：真实公开投影（仅保留动作 schema 与守卫，剔除 `raw_messages/credentials/private_paths`）、真实发布 RPC 与二次确认回执、公开后的隐私字段复核。

## 指标隔离

本目录中的 TTFT 和 Token 仅证明采集字段可由 fake provider 填充，**不得进入 v12 或任何真实模型基线**。545.482ms、11/7/18 等前次预检数字也未复用。

汇总：`adapter-validation-result.json`。每个 episode 均带 `measurement.provider_kind=loopback_fake` 与 `metrics_eligible_for_baseline=false`。
