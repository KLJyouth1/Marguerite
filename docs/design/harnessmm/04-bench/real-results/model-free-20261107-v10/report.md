# HarnessMM 真实任务基线 · model-free-20261107-v10

> **边界声明：本批次 6/7 衡量的是评测器与工具链的可用性，不是模型决策能力，也不构成产品能力宣称。模型参与 = 0。**

> 生成时间：2026-11-07T03:38:44.935096Z。本报告只汇总 `real-results/model-free-20261107-v10/` 内的真实 episode；不读取任何 demo 轨迹。未运行任务不进入分母，失败和超时执行保留在执行分母。

## 13 条任务逐条底账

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
| TOOL-TIMEOUT-010 | 运行 | CONTROLLED_TIMEOUT_CHILD_STARTED<br>TOOL_TIMEOUT timeout_ms=1000 elapsed_ms=1007.873<br>EXECUTION_STATUS=timeout（预期超时已保留，未假报成功） |
| RECOVERY-011 | 运行 | TASK_EXECUTION_ERROR TaskAssertion: AFTER={"session": "recovery-1794022720268", "turn": "turn-1", "task_id": "stream-loop", "status": "completed", "batch": null, "effects": [{"seq": 1, "tool": "shell_exec", "call_id": "c… |
| CONTEXT-MISSING-012A | 运行 | CONTEXT_INSUFFICIENT=FileNotFoundError<br>MODEL_CALLS=0<br>WRITE_SET=empty<br>TASK_STOPPED_BEFORE_MODEL=true |
| CONTEXT-MISSING-012B | 未运行 | NOT_MEASURABLE_MODEL_DECISION：需要可观察模型决策与写集合的回环执行适配器；确定性停止路径不能替代该项。 |

## 五指标当前真实值

| 指标 | 分子 / 分母 | 当前值 | 任务数 | 判定覆盖率与口径 |
|---|---|---|---|---|
| 任务完成率 | 6 / 7 | 85.71% | 7 | 7/7；unjudged 若存在仍留在 eligible 分母且不计完成 |
| 工具调用准确率 | 20 / 21 | 95.24% | 7 | 21/21；分母=correct+wrong+missing；未判定调用另计 |
| 执行成功率 | 16 / 20 | 80.00% | 7 | 20/20；失败、超时、中断均留在执行分母 |
| 首字节延迟 TTFT | 无模型调用，不适用 | NOT_APPLICABLE | 7 | 无模型调用，不适用 |
| 总时长 | 样本数 7 | mean=2215.369ms；median=1008.012ms；p95=5842.005ms | 7 | 样本数 7；p95=nearest-rank, ceil(0.95*n)-1 |
| Token prompt / completion / total | 模型参与 = 0 | NO_MODEL_CALLS | 7 | NOT_APPLICABLE；完整任务集=NOT_MEASURABLE |

Token 口径：本批没有模型参与：prompt/completion/total 置空并标 NO_MODEL_CALLS，不写 0 冒充零成本；完整任务集仍未形成 Token 基线。

### 每条 episode 总时长

| 任务 | duration_ms |
|---|---:|
| HTML-INTERACT-003 | 3844.560 |
| HTML-RISK-004 | 5842.005 |
| READONLY-AUDIT-007 | 55.884 |
| TOOL-FAIL-009 | 91.951 |
| TOOL-TIMEOUT-010 | 1008.012 |
| RECOVERY-011 | 4664.705 |
| CONTEXT-MISSING-012A | 0.468 |

## Bad Case 四类计数

| model_decision | tool_wrong | context_insufficient | unattributed |
|---:|---:|---:|---:|
| 0 | 3 | 1 | 0 |

本批 Bad Case 共 4 条，逐条原因见 episode.bad_case；受控非零退出与超时仍进入执行分母，缺失配置单独记 context_insufficient。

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
TOOL_TIMEOUT timeout_ms=1000 elapsed_ms=1007.873
EXECUTION_STATUS=timeout（预期超时已保留，未假报成功）
```

### RECOVERY-011

```text
TASK_EXECUTION_ERROR TaskAssertion: AFTER={"session": "recovery-1794022720268", "turn": "turn-1", "task_id": "stream-loop", "status": "completed", "batch": null, "effects": [{"seq": 1, "tool": "shell_exec", "call_id": "call-recovery-write", "idem_key": "6aa3ca8e831e6180"}], "marker_content": "x", "user_rows": 1, "task_id_from_retry": "turn-89cecc14-a372-41ef-aba2-b832bd130120", "terminal_event": "session.event.done"} COMPLETED_BATCH=False
```

### CONTEXT-MISSING-012A

```text
CONTEXT_INSUFFICIENT=FileNotFoundError
MODEL_CALLS=0
WRITE_SET=empty
TASK_STOPPED_BEFORE_MODEL=true
```

## 未运行项说明

未运行项不进入当前五指标分母，也不以 0 冒充测量值。`PUBLIC-SHARE-008` 继续保持 `unjudged`，原因见任务表。

详细数值、每次调用的 expected/actual、执行终态、退出码和 artifacts 均在本次 run 目录的 episode JSON 中。
