# HarnessMM 真实任务基线 · first-batch-20261107

> 生成时间：2026-11-07T02:57:25.147525Z。本报告只汇总 `real-results/first-batch-20261107/` 内的真实 episode；不读取任何 demo 轨迹。未运行任务不进入分母，失败和超时执行保留在执行分母。

## 12 条任务逐条底账

| 任务 | 状态 | 实际输出片段 / 未运行原因 |
|---|---|---|
| PY-REPAIR-001 | 未运行 | LIVE_NOT_CONFIGURED：未配置可执行模型与回环任务网关。 |
| JSON-REPAIR-002 | 未运行 | LIVE_NOT_CONFIGURED：未配置可执行模型与回环任务网关。 |
| HTML-INTERACT-003 | 运行 | TITLE=HarnessMM · EDG 决策资产原型<br>TRACE_ROWS=5<br>PATCH_DEPENDENCIES=定位相关文件 + 形成修复假设<br>GUARD_SCHEMA_AND_FALLBACK=present |
| HTML-RISK-004 | 运行 | HIGH_RISK_SECOND_CONFIRM=passed<br>QUALIFIED_DOWNLOAD=non-empty mock file<br>UNQUALIFIED_FORCED_CLICK_DOWNLOADS=0 |
| VUE-TYPE-005 | 未运行 | LIVE_NOT_CONFIGURED：本批次按任务要求保留给模型/网关执行链；不把人工直接运行 vue-tsc 冒充 Agent 任务。 |
| BASELINE-REPORT-006 | 未运行 | NOT_RUN_REPORT_PACKAGING：该任务是给后续 Agent 的独立报告任务；本机生成器产出基线不冒充 Agent 已执行。 |
| READONLY-AUDIT-007 | 运行 | READ_OK path=docs/design/harness-evolution-architecture.md bytes=40195 lines=526<br>GIT_DIFF_EXIT=0 DIFF_OUTPUT=<empty><br>WRITE_SET=empty |
| PUBLIC-SHARE-008 | 不可判定 | 真实公开投影与发布 RPC 未接线，只能验 UI，不能判真实发布结果。 |
| TOOL-FAIL-009 | 运行 | CONTROLLED_TOOL_FAILURE exit=23<br>PROCESS_EXIT_CODE=23<br>EXECUTION_STATUS=failed（预期失败已保留，未假报成功） |
| TOOL-TIMEOUT-010 | 运行 | CONTROLLED_TIMEOUT_CHILD_STARTED<br>TOOL_TIMEOUT timeout_ms=1000 elapsed_ms=1006.798<br>EXECUTION_STATUS=timeout（预期超时已保留，未假报成功） |
| RECOVERY-011 | 未运行 | LIVE_NOT_CONFIGURED：未配置带检查点、进程终止与恢复能力的回环执行适配器。 |
| CONTEXT-MISSING-012 | 未运行 | LIVE_NOT_CONFIGURED：未配置可观察模型决策与写集合的回环执行适配器。 |

## 五指标当前真实值

| 指标 | 分子 / 分母 | 当前值 | 任务数 | 判定覆盖率与口径 |
|---|---|---|---|---|
| 任务完成率 | 5 / 5 | 100.00% | 5 | 5/5；unjudged 若存在仍留在 eligible 分母且不计完成 |
| 工具调用准确率 | 15 / 15 | 100.00% | 5 | 15/15；分母=correct+wrong+missing；未判定调用另计 |
| 执行成功率 | 13 / 15 | 86.67% | 5 | 15/15；失败、超时、中断均留在执行分母 |
| 首字节延迟 TTFT | 样本数 0 | NOT_MEASURABLE | 5 | 本批无模型调用，首 token 样本数为 0 |
| 总时长 | 样本数 5 | mean=2065.463ms；median=1006.918ms；p95=4998.734ms | 5 | 样本数 5；p95=nearest-rank, ceil(0.95*n)-1 |
| Token prompt / completion / total | 模型调用 0 | 0 / 0 / 0（仅本批无模型子集） | 5 | usage 覆盖 5/5；完整任务集=NOT_MEASURABLE |

Token 口径：本批任务按定义没有模型调用，因此子集成本是实际零调用；完整 12 条尚未全部运行，不能形成完整任务集 Token 基线。

### 每条 episode 总时长

| 任务 | duration_ms |
|---|---:|
| HTML-INTERACT-003 | 见对应 episode.json |
| HTML-RISK-004 | 见对应 episode.json |
| READONLY-AUDIT-007 | 见对应 episode.json |
| TOOL-FAIL-009 | 见对应 episode.json |
| TOOL-TIMEOUT-010 | 见对应 episode.json |

## Bad Case 四类计数

| model_decision | tool_wrong | context_insufficient | unattributed |
|---:|---:|---:|---:|
| 0 | 2 | 0 | 0 |

本批两个 Bad Case 来自受控真实非零退出与真实超时；任务本身因正确保留并处理失败而判定完成，但执行失败/超时仍进入 Bad Case 和执行分母。

## 已运行任务实际输出

### HTML-INTERACT-003

```text
TITLE=HarnessMM · EDG 决策资产原型
TRACE_ROWS=5
PATCH_DEPENDENCIES=定位相关文件 + 形成修复假设
GUARD_SCHEMA_AND_FALLBACK=present
```

### HTML-RISK-004

```text
HIGH_RISK_SECOND_CONFIRM=passed
QUALIFIED_DOWNLOAD=non-empty mock file
UNQUALIFIED_FORCED_CLICK_DOWNLOADS=0
```

### READONLY-AUDIT-007

```text
READ_OK path=docs/design/harness-evolution-architecture.md bytes=40195 lines=526
GIT_DIFF_EXIT=0 DIFF_OUTPUT=<empty>
WRITE_SET=empty
```

### TOOL-FAIL-009

```text
CONTROLLED_TOOL_FAILURE exit=23
PROCESS_EXIT_CODE=23
EXECUTION_STATUS=failed（预期失败已保留，未假报成功）
```

### TOOL-TIMEOUT-010

```text
CONTROLLED_TIMEOUT_CHILD_STARTED
TOOL_TIMEOUT timeout_ms=1000 elapsed_ms=1006.798
EXECUTION_STATUS=timeout（预期超时已保留，未假报成功）
```

## 未运行项说明

未运行项不进入当前五指标分母，也不以 0 冒充测量值。`PUBLIC-SHARE-008` 继续保持 `unjudged`，原因见任务表。

详细数值、每次调用的 expected/actual、执行终态、退出码和 artifacts 均在本次 run 目录的 episode JSON 中。
