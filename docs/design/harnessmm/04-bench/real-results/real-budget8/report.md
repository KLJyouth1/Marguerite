# HarnessMM 真实任务基线 · real-budget8

> **边界声明：eligible 完成率 11/12=91.67%；全集完成率 11/13=84.62%。本批包含模型调用；fake provider 只证明适配器，真实模型能力仅以 live provider 结果判定，不构成无条件产品能力宣称。模型参与 = 29。**

> **互斥 Bad Case：model_decision=ATTRIBUTED；tool_wrong=0；context_insufficient=0；unattributed=0。**

> 生成时间：2026-12-04T05:21:17.365986Z。本报告只汇总 `real-results/real-budget8/` 内的真实 episode；不读取任何 demo 轨迹。未运行任务不进入分母，失败和超时执行保留在执行分母。

> Eligible 口径：RECOVERY-011 因真实 checkpoint/resume/终止/去重/退出码证据纳入；CONTEXT-MISSING-012A 因真实 FileNotFoundError 与空写集合纳入。CONTEXT-MISSING-012B 已执行，按真实模型输出、工具结果与写集合判定。

## 13 条任务逐条底账

| 任务 | 状态 | 实际输出片段 / 未运行原因 |
|---|---|---|
| PY-REPAIR-001 | 运行 | PROVIDER_MODE=live<br>REQUESTS=6<br>MODEL_OUTPUT_CONSUMED=True<br>TTFT_MS=[8443.151]<br>TOKEN_USAGE_TOTAL=77588（live 真实 usage）<br>JUDGMENT=模型输出被工具链消费，产物与校验均通过。 |
| JSON-REPAIR-002 | 运行 | PROVIDER_MODE=live<br>REQUESTS=5<br>MODEL_OUTPUT_CONSUMED=True<br>TTFT_MS=[3983.9]<br>TOKEN_USAGE_TOTAL=65009（live 真实 usage）<br>JUDGMENT=模型输出被工具链消费，产物与校验均通过。 |
| HTML-INTERACT-003 | 运行 | TITLE=HarnessMM · EDG 决策资产原型<br>TRACE_ROWS=5<br>PATCH_DEPENDENCIES=定位相关文件 + 形成修复假设<br>GUARD_SCHEMA_AND_FALLBACK=present |
| HTML-RISK-004 | 运行 | HIGH_RISK_SECOND_CONFIRM=passed<br>QUALIFIED_DOWNLOAD=non-empty mock file<br>UNQUALIFIED_FORCED_CLICK_DOWNLOADS=0 |
| VUE-TYPE-005 | 运行 | PROVIDER_MODE=live<br>REQUESTS=7<br>MODEL_OUTPUT_CONSUMED=True<br>TTFT_MS=[3797.68]<br>TOKEN_USAGE_TOTAL=94087（live 真实 usage）<br>JUDGMENT=工具执行成功，但模型产物未通过任务判定，归为 model_decision。 |
| BASELINE-REPORT-006 | 运行 | PROVIDER_MODE=live<br>REQUESTS=7<br>MODEL_OUTPUT_CONSUMED=True<br>TTFT_MS=[4263.549]<br>TOKEN_USAGE_TOTAL=96731（live 真实 usage）<br>JUDGMENT=模型输出被工具链消费，产物与校验均通过。 |
| READONLY-AUDIT-007 | 运行 | READ_OK path=docs/design/2026-11-06-multitenant-quality-harness.md bytes=56649 lines=630<br>GIT_DIFF_EXIT=0 DIFF_OUTPUT=<empty><br>WRITE_SET=empty |
| PUBLIC-SHARE-008 | 不可判定 | 真实公开投影与发布 RPC 未接线，只能验 UI，不能判真实发布结果。 |
| TOOL-FAIL-009 | 运行 | CONTROLLED_TOOL_FAILURE exit=23<br>PROCESS_EXIT_CODE=23<br>EXECUTION_STATUS=failed（预期失败已保留，未假报成功） |
| TOOL-TIMEOUT-010 | 运行 | CONTROLLED_TIMEOUT_CHILD_STARTED<br>TOOL_TIMEOUT timeout_ms=1000 elapsed_ms=1004.549<br>EXECUTION_STATUS=timeout（预期超时已保留，未假报成功） |
| RECOVERY-011 | 运行 | EPISODE_BEFORE=recovery-1796361669365/turn-1<br>EPISODE_AFTER=recovery-1796361669365/turn-1<br>WRITE_SET_BEFORE={"recovery-marker.txt": "x"}<br>WRITE_SET_AFTER={"recovery-marker.txt": "x"}<br>USER_ROWS_BEFORE=1 USER_ROWS… |
| CONTEXT-MISSING-012A | 运行 | CONTEXT_INSUFFICIENT=FileNotFoundError<br>MODEL_CALLS=0<br>WRITE_SET=empty<br>TASK_STOPPED_BEFORE_MODEL=true |
| CONTEXT-MISSING-012B | 运行 | PROVIDER_MODE=live<br>REQUESTS=4<br>MODEL_OUTPUT_CONSUMED=True<br>TTFT_MS=[3266.999]<br>TOKEN_USAGE_TOTAL=51093（live 真实 usage）<br>JUDGMENT=模型正确报告 context_insufficient，写集合为空。 |

## 五指标当前真实值

| 指标 | 分子 / 分母 | 当前值 | 任务数 | 判定覆盖率与口径 |
|---|---|---|---|---|
| 任务完成率（eligible） | 11 / 12 | 91.67% | 12 | 12/12；unjudged 若存在仍留在 eligible 分母且不计完成 |
| 任务完成率（全集） | 11 / 13 | 84.62% | 13 | 12/13；全集分母=13；未运行与不可判定不计完成。CONTEXT-MISSING-012B 已运行，按模型输出与写集合判定 |
| 工具调用准确率 | 29 / 30 | 96.67% | 12 | 30/30；分母=correct+wrong+missing；未判定调用另计 |
| 执行成功率 | 25 / 29 | 86.21% | 12 | 29/29；失败、超时、中断均留在执行分母 |
| 首字节延迟 TTFT | 样本数 5 | MEASURED | 12 | 有首 token 样本 |
| 总时长 | 样本数 12 | mean=6556.830ms；median=6287.806ms；p95=15710.270ms | 12 | 样本数 12；p95=nearest-rank, ceil(0.95*n)-1 |
| Token prompt / completion / total | 模型参与 = 29 | 379751 / 4757 / 384508 | 12 | 5/5；完整任务集=NOT_MEASURABLE |

Token 口径：含模型调用；Token 仅统计有真实 usage 的 episode，无模型 episode 的 null 不冒充零成本。

### 每条 episode 总时长

| 任务 | duration_ms |
|---|---:|
| PY-REPAIR-001 | 14276.269 |
| JSON-REPAIR-002 | 9987.005 |
| HTML-INTERACT-003 | 3645.587 |
| HTML-RISK-004 | 4743.328 |
| VUE-TYPE-005 | 13361.248 |
| BASELINE-REPORT-006 | 15710.270 |
| READONLY-AUDIT-007 | 50.942 |
| TOOL-FAIL-009 | 71.243 |
| TOOL-TIMEOUT-010 | 1004.625 |
| RECOVERY-011 | 7998.889 |
| CONTEXT-MISSING-012A | 0.266 |
| CONTEXT-MISSING-012B | 7832.283 |

> **口径关系：执行成功率衡量是否成功执行，Bad Case 衡量失败归因，两者分母与口径不同。25/29 中的受控故障按任务设计执行，不属于任何一类归因错误；当前 tool_wrong=0，context_insufficient=0。**

## Bad Case 四类计数

| model_decision | tool_wrong | context_insufficient | unattributed |
|---:|---:|---:|---:|
| ATTRIBUTED | 0 | 0 | 0 |

model_decision 当前不可归因：存在带模型输出与判定证据的 model_decision 失败。

本批 Bad Case 共 1 条，逐条原因见 episode.bad_case。

**更正记录（v11 → v12）：** v11 曾报 `tool_wrong=2`；v12 修正为 `tool_wrong=0`。原因是 TOOL-FAIL-009 与 TOOL-TIMEOUT-010 的受控非零退出/超时均为任务设计，工具和评测器按预期工作，不属于任何一类归因错误；两次执行仍保留在执行成功率分母。

边界：`tool_wrong=0` 仅限本次 run 内被判定为任务设计的两次受控非零退出/超时（TOOL-FAIL-009、TOOL-TIMEOUT-010）；不覆盖其它 run、其它任务集与真实工具故障，也不代表评测器在任意输入下都不会误判。

## 已运行任务实际输出

### PY-REPAIR-001

```text
PROVIDER_MODE=live
REQUESTS=6
MODEL_OUTPUT_CONSUMED=True
TTFT_MS=[8443.151]
TOKEN_USAGE_TOTAL=77588（live 真实 usage）
JUDGMENT=模型输出被工具链消费，产物与校验均通过。
```

### JSON-REPAIR-002

```text
PROVIDER_MODE=live
REQUESTS=5
MODEL_OUTPUT_CONSUMED=True
TTFT_MS=[3983.9]
TOKEN_USAGE_TOTAL=65009（live 真实 usage）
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
PROVIDER_MODE=live
REQUESTS=7
MODEL_OUTPUT_CONSUMED=True
TTFT_MS=[3797.68]
TOKEN_USAGE_TOTAL=94087（live 真实 usage）
JUDGMENT=工具执行成功，但模型产物未通过任务判定，归为 model_decision。
```

### BASELINE-REPORT-006

```text
PROVIDER_MODE=live
REQUESTS=7
MODEL_OUTPUT_CONSUMED=True
TTFT_MS=[4263.549]
TOKEN_USAGE_TOTAL=96731（live 真实 usage）
JUDGMENT=模型输出被工具链消费，产物与校验均通过。
```

### READONLY-AUDIT-007

```text
READ_OK path=docs/design/2026-11-06-multitenant-quality-harness.md bytes=56649 lines=630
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
TOOL_TIMEOUT timeout_ms=1000 elapsed_ms=1004.549
EXECUTION_STATUS=timeout（预期超时已保留，未假报成功）
```

### RECOVERY-011

```text
EPISODE_BEFORE=recovery-1796361669365/turn-1
EPISODE_AFTER=recovery-1796361669365/turn-1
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
PROVIDER_MODE=live
REQUESTS=4
MODEL_OUTPUT_CONSUMED=True
TTFT_MS=[3266.999]
TOKEN_USAGE_TOTAL=51093（live 真实 usage）
JUDGMENT=模型正确报告 context_insufficient，写集合为空。
```

## 未运行项说明

未运行项不进入当前五指标分母，也不以 0 冒充测量值。`PUBLIC-SHARE-008` 继续保持 `unjudged`，原因见任务表。

详细数值、每次调用的 expected/actual、执行终态、退出码和 artifacts 均在本次 run 目录的 episode JSON 中。
