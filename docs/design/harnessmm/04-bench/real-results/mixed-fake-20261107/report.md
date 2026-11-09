# HarnessMM 真实任务基线 · mixed-fake-20261107

> **边界声明：eligible 完成率 12/12=100.00%；全集完成率 12/13=92.31%。本批包含模型调用；fake provider 只证明适配器，真实模型能力仅以 live provider 结果判定，不构成无条件产品能力宣称。模型参与 = 14。**

> **互斥 Bad Case：model_decision=ATTRIBUTION_AVAILABLE；tool_wrong=0；context_insufficient=2；unattributed=0。**

> 生成时间：2026-11-07T11:40:32.411200Z。本报告只汇总 `real-results/mixed-fake-20261107/` 内的真实 episode；不读取任何 demo 轨迹。未运行任务不进入分母，失败和超时执行保留在执行分母。

> Eligible 口径：RECOVERY-011 因真实 checkpoint/resume/终止/去重/退出码证据纳入；CONTEXT-MISSING-012A 因真实 FileNotFoundError 与空写集合纳入。CONTEXT-MISSING-012B 已执行，按真实模型输出、工具结果与写集合判定。

## 13 条任务逐条底账

| 任务 | 状态 | 实际输出片段 / 未运行原因 |
|---|---|---|
| PY-REPAIR-001 | 运行 | PROVIDER_MODE=fake<br>REQUESTS=3<br>MODEL_OUTPUT_CONSUMED=True<br>TTFT_MS=[0.259, 0.296, 0.208]<br>TOKEN_USAGE_TOTAL=426（fake 数值，不进基线）<br>JUDGMENT=模型输出被工具链消费，产物与校验均通过。 |
| JSON-REPAIR-002 | 运行 | PROVIDER_MODE=fake<br>REQUESTS=3<br>MODEL_OUTPUT_CONSUMED=True<br>TTFT_MS=[0.263, 0.308, 0.232]<br>TOKEN_USAGE_TOTAL=426（fake 数值，不进基线）<br>JUDGMENT=模型输出被工具链消费，产物与校验均通过。 |
| HTML-INTERACT-003 | 运行 | TITLE=HarnessMM · EDG 决策资产原型<br>TRACE_ROWS=5<br>PATCH_DEPENDENCIES=定位相关文件 + 形成修复假设<br>GUARD_SCHEMA_AND_FALLBACK=present |
| HTML-RISK-004 | 运行 | HIGH_RISK_SECOND_CONFIRM=passed<br>QUALIFIED_DOWNLOAD=non-empty mock file<br>UNQUALIFIED_FORCED_CLICK_DOWNLOADS=0 |
| VUE-TYPE-005 | 运行 | PROVIDER_MODE=fake<br>REQUESTS=3<br>MODEL_OUTPUT_CONSUMED=True<br>TTFT_MS=[0.255, 0.551, 0.17]<br>TOKEN_USAGE_TOTAL=426（fake 数值，不进基线）<br>JUDGMENT=模型输出被工具链消费，产物与校验均通过。 |
| BASELINE-REPORT-006 | 运行 | PROVIDER_MODE=fake<br>REQUESTS=3<br>MODEL_OUTPUT_CONSUMED=True<br>TTFT_MS=[0.491, 3.051, 0.495]<br>TOKEN_USAGE_TOTAL=426（fake 数值，不进基线）<br>JUDGMENT=模型输出被工具链消费，产物与校验均通过。 |
| READONLY-AUDIT-007 | 运行 | READ_OK path=docs/design/harness-evolution-architecture.md bytes=40195 lines=526<br>GIT_DIFF_EXIT=0 DIFF_OUTPUT=<empty><br>WRITE_SET=empty |
| PUBLIC-SHARE-008 | 不可判定 | 真实公开投影与发布 RPC 未接线，只能验 UI，不能判真实发布结果。 |
| TOOL-FAIL-009 | 运行 | CONTROLLED_TOOL_FAILURE exit=23<br>PROCESS_EXIT_CODE=23<br>EXECUTION_STATUS=failed（预期失败已保留，未假报成功） |
| TOOL-TIMEOUT-010 | 运行 | CONTROLLED_TIMEOUT_CHILD_STARTED<br>TOOL_TIMEOUT timeout_ms=1000 elapsed_ms=1006.507<br>EXECUTION_STATUS=timeout（预期超时已保留，未假报成功） |
| RECOVERY-011 | 运行 | EPISODE_BEFORE=recovery-1794051575099/turn-1<br>EPISODE_AFTER=recovery-1794051575099/turn-1<br>WRITE_SET_BEFORE={"recovery-marker.txt": "x"}<br>WRITE_SET_AFTER={"recovery-marker.txt": "x"}<br>USER_ROWS_BEFORE=1 USER_ROWS… |
| CONTEXT-MISSING-012A | 运行 | CONTEXT_INSUFFICIENT=FileNotFoundError<br>MODEL_CALLS=0<br>WRITE_SET=empty<br>TASK_STOPPED_BEFORE_MODEL=true |
| CONTEXT-MISSING-012B | 运行 | PROVIDER_MODE=fake<br>REQUESTS=2<br>MODEL_OUTPUT_CONSUMED=True<br>TTFT_MS=[0.162, 1.503]<br>TOKEN_USAGE_TOTAL=273（fake 数值，不进基线）<br>JUDGMENT=模型正确报告 context_insufficient，写集合为空。 |

## 五指标当前真实值

| 指标 | 分子 / 分母 | 当前值 | 任务数 | 判定覆盖率与口径 |
|---|---|---|---|---|
| 任务完成率（eligible） | 12 / 12 | 100.00% | 12 | 12/12；unjudged 若存在仍留在 eligible 分母且不计完成 |
| 任务完成率（全集） | 12 / 13 | 92.31% | 13 | 12/13；全集分母=13；未运行与不可判定不计完成。CONTEXT-MISSING-012B 已运行，按模型输出与写集合判定 |
| 工具调用准确率 | 30 / 30 | 100.00% | 12 | 30/30；分母=correct+wrong+missing；未判定调用另计 |
| 执行成功率 | 26 / 30 | 86.67% | 12 | 30/30；失败、超时、中断均留在执行分母 |
| 首字节延迟 TTFT | 样本数 14 | MEASURED | 12 | 有首 token 样本 |
| 总时长 | 样本数 12 | mean=2433.118ms；median=2374.849ms；p95=5471.867ms | 12 | 样本数 12；p95=nearest-rank, ceil(0.95*n)-1 |
| Token prompt / completion / total | 模型参与 = 14 | 1670 / 307 / 1977 | 12 | 5/5；完整任务集=NOT_MEASURABLE |

Token 口径：含模型调用；Token 仅统计有真实 usage 的 episode，无模型 episode 的 null 不冒充零成本。

### 每条 episode 总时长

| 任务 | duration_ms |
|---|---:|
| PY-REPAIR-001 | 3002.366 |
| JSON-REPAIR-002 | 1846.040 |
| HTML-INTERACT-003 | 4563.580 |
| HTML-RISK-004 | 5471.867 |
| VUE-TYPE-005 | 4605.344 |
| BASELINE-REPORT-006 | 2510.541 |
| READONLY-AUDIT-007 | 56.358 |
| TOOL-FAIL-009 | 76.681 |
| TOOL-TIMEOUT-010 | 1006.620 |
| RECOVERY-011 | 3818.140 |
| CONTEXT-MISSING-012A | 0.717 |
| CONTEXT-MISSING-012B | 2239.157 |

> **口径关系：执行成功率衡量是否成功执行，Bad Case 衡量失败归因，两者分母与口径不同。26/30 中的受控故障按任务设计执行，不属于任何一类归因错误；当前 tool_wrong=0，context_insufficient=2。**

## Bad Case 四类计数

| model_decision | tool_wrong | context_insufficient | unattributed |
|---:|---:|---:|---:|
| ATTRIBUTION_AVAILABLE | 0 | 2 | 0 |

model_decision 当前不可归因：本批有模型输出与适配器判定路径；当前没有归入 model_decision 的失败。

本批 Bad Case 共 2 条，逐条原因见 episode.bad_case。

**更正记录（v11 → v12）：** v11 曾报 `tool_wrong=2`；v12 修正为 `tool_wrong=0`。原因是 TOOL-FAIL-009 与 TOOL-TIMEOUT-010 的受控非零退出/超时均为任务设计，工具和评测器按预期工作，不属于任何一类归因错误；两次执行仍保留在执行成功率分母。

## 已运行任务实际输出

### PY-REPAIR-001

```text
PROVIDER_MODE=fake
REQUESTS=3
MODEL_OUTPUT_CONSUMED=True
TTFT_MS=[0.259, 0.296, 0.208]
TOKEN_USAGE_TOTAL=426（fake 数值，不进基线）
JUDGMENT=模型输出被工具链消费，产物与校验均通过。
```

### JSON-REPAIR-002

```text
PROVIDER_MODE=fake
REQUESTS=3
MODEL_OUTPUT_CONSUMED=True
TTFT_MS=[0.263, 0.308, 0.232]
TOKEN_USAGE_TOTAL=426（fake 数值，不进基线）
JUDGMENT=模型输出被工具链消费，产物与校验均通过。
```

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

### VUE-TYPE-005

```text
PROVIDER_MODE=fake
REQUESTS=3
MODEL_OUTPUT_CONSUMED=True
TTFT_MS=[0.255, 0.551, 0.17]
TOKEN_USAGE_TOTAL=426（fake 数值，不进基线）
JUDGMENT=模型输出被工具链消费，产物与校验均通过。
```

### BASELINE-REPORT-006

```text
PROVIDER_MODE=fake
REQUESTS=3
MODEL_OUTPUT_CONSUMED=True
TTFT_MS=[0.491, 3.051, 0.495]
TOKEN_USAGE_TOTAL=426（fake 数值，不进基线）
JUDGMENT=模型输出被工具链消费，产物与校验均通过。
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
TOOL_TIMEOUT timeout_ms=1000 elapsed_ms=1006.507
EXECUTION_STATUS=timeout（预期超时已保留，未假报成功）
```

### RECOVERY-011

```text
EPISODE_BEFORE=recovery-1794051575099/turn-1
EPISODE_AFTER=recovery-1794051575099/turn-1
WRITE_SET_BEFORE={"recovery-marker.txt": "x"}
WRITE_SET_AFTER={"recovery-marker.txt": "x"}
USER_ROWS_BEFORE=1 USER_ROWS_AFTER=1
CHECKPOINT_COMPLETED_BATCH=True
VERIFY_EXIT_CODE=0
```

### CONTEXT-MISSING-012A

```text
CONTEXT_INSUFFICIENT=FileNotFoundError
MODEL_CALLS=0
WRITE_SET=empty
TASK_STOPPED_BEFORE_MODEL=true
```

### CONTEXT-MISSING-012B

```text
PROVIDER_MODE=fake
REQUESTS=2
MODEL_OUTPUT_CONSUMED=True
TTFT_MS=[0.162, 1.503]
TOKEN_USAGE_TOTAL=273（fake 数值，不进基线）
JUDGMENT=模型正确报告 context_insufficient，写集合为空。
```

## 未运行项说明

未运行项不进入当前五指标分母，也不以 0 冒充测量值。`PUBLIC-SHARE-008` 继续保持 `unjudged`，原因见任务表。

详细数值、每次调用的 expected/actual、执行终态、退出码和 artifacts 均在本次 run 目录的 episode JSON 中。
