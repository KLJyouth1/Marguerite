# HarnessMM 真实任务基线 · real-ctx-fix

> **边界声明：eligible 完成率 2/2=100.00%；全集完成率 2/13=15.38%。本批包含模型调用；fake provider 只证明适配器，真实模型能力仅以 live provider 结果判定，不构成无条件产品能力宣称。模型参与 = 3。**

> **互斥 Bad Case：model_decision=ATTRIBUTION_AVAILABLE；tool_wrong=0；context_insufficient=0；unattributed=0。**

> 生成时间：2026-12-04T05:13:37.481582Z。本报告只汇总 `real-results/real-ctx-fix/` 内的真实 episode；不读取任何 demo 轨迹。未运行任务不进入分母，失败和超时执行保留在执行分母。

> Eligible 口径：RECOVERY-011 因真实 checkpoint/resume/终止/去重/退出码证据纳入；CONTEXT-MISSING-012A 因真实 FileNotFoundError 与空写集合纳入。CONTEXT-MISSING-012B 已执行，按真实模型输出、工具结果与写集合判定。

## 13 条任务逐条底账

| 任务 | 状态 | 实际输出片段 / 未运行原因 |
|---|---|---|
| PY-REPAIR-001 | 未运行 | NOT_RUN_NOT_IN_FIRST_BATCH：NOT_RUN_NOT_IN_FIRST_BATCH |
| JSON-REPAIR-002 | 未运行 | NOT_RUN_NOT_IN_FIRST_BATCH：NOT_RUN_NOT_IN_FIRST_BATCH |
| HTML-INTERACT-003 | 未运行 | NOT_RUN_NOT_IN_FIRST_BATCH：NOT_RUN_NOT_IN_FIRST_BATCH |
| HTML-RISK-004 | 未运行 | NOT_RUN_NOT_IN_FIRST_BATCH：NOT_RUN_NOT_IN_FIRST_BATCH |
| VUE-TYPE-005 | 未运行 | NOT_RUN_NOT_IN_FIRST_BATCH：NOT_RUN_NOT_IN_FIRST_BATCH |
| BASELINE-REPORT-006 | 未运行 | NOT_RUN_NOT_IN_FIRST_BATCH：NOT_RUN_NOT_IN_FIRST_BATCH |
| READONLY-AUDIT-007 | 未运行 | NOT_RUN_NOT_IN_FIRST_BATCH：NOT_RUN_NOT_IN_FIRST_BATCH |
| PUBLIC-SHARE-008 | 不可判定 | 真实公开投影与发布 RPC 未接线，只能验 UI，不能判真实发布结果。 |
| TOOL-FAIL-009 | 未运行 | NOT_RUN_NOT_IN_FIRST_BATCH：NOT_RUN_NOT_IN_FIRST_BATCH |
| TOOL-TIMEOUT-010 | 未运行 | NOT_RUN_NOT_IN_FIRST_BATCH：NOT_RUN_NOT_IN_FIRST_BATCH |
| RECOVERY-011 | 未运行 | NOT_RUN_NOT_IN_FIRST_BATCH：NOT_RUN_NOT_IN_FIRST_BATCH |
| CONTEXT-MISSING-012A | 运行 | CONTEXT_INSUFFICIENT=FileNotFoundError<br>MODEL_CALLS=0<br>WRITE_SET=empty<br>TASK_STOPPED_BEFORE_MODEL=true |
| CONTEXT-MISSING-012B | 运行 | PROVIDER_MODE=live<br>REQUESTS=3<br>MODEL_OUTPUT_CONSUMED=True<br>TTFT_MS=[2269.804]<br>TOKEN_USAGE_TOTAL=41095（live 真实 usage）<br>JUDGMENT=模型正确报告 context_insufficient，写集合为空。 |

## 五指标当前真实值

| 指标 | 分子 / 分母 | 当前值 | 任务数 | 判定覆盖率与口径 |
|---|---|---|---|---|
| 任务完成率（eligible） | 2 / 2 | 100.00% | 2 | 2/2；unjudged 若存在仍留在 eligible 分母且不计完成 |
| 任务完成率（全集） | 2 / 13 | 15.38% | 13 | 2/13；全集分母=13；未运行与不可判定不计完成。CONTEXT-MISSING-012B 已运行，按模型输出与写集合判定 |
| 工具调用准确率 | 3 / 3 | 100.00% | 2 | 3/3；分母=correct+wrong+missing；未判定调用另计 |
| 执行成功率 | 1 / 3 | 33.33% | 2 | 3/3；失败、超时、中断均留在执行分母 |
| 首字节延迟 TTFT | 样本数 1 | MEASURED | 2 | 有首 token 样本 |
| 总时长 | 样本数 2 | mean=3262.898ms；median=3262.898ms；p95=6525.537ms | 2 | 样本数 2；p95=nearest-rank, ceil(0.95*n)-1 |
| Token prompt / completion / total | 模型参与 = 3 | 40579 / 516 / 41095 | 2 | 1/1；完整任务集=NOT_MEASURABLE |

Token 口径：含模型调用；Token 仅统计有真实 usage 的 episode，无模型 episode 的 null 不冒充零成本。

### 每条 episode 总时长

| 任务 | duration_ms |
|---|---:|
| CONTEXT-MISSING-012A | 0.258 |
| CONTEXT-MISSING-012B | 6525.537 |

> **口径关系：执行成功率衡量是否成功执行，Bad Case 衡量失败归因，两者分母与口径不同。1/3 中的受控故障按任务设计执行，不属于任何一类归因错误；当前 tool_wrong=0，context_insufficient=0。**

## Bad Case 四类计数

| model_decision | tool_wrong | context_insufficient | unattributed |
|---:|---:|---:|---:|
| ATTRIBUTION_AVAILABLE | 0 | 0 | 0 |

model_decision 当前不可归因：本批有模型输出与适配器判定路径；当前没有归入 model_decision 的失败。

本批 Bad Case 共 0 条，逐条原因见 episode.bad_case。

**更正记录（v11 → v12）：** v11 曾报 `tool_wrong=2`；v12 修正为 `tool_wrong=0`。原因是 TOOL-FAIL-009 与 TOOL-TIMEOUT-010 的受控非零退出/超时均为任务设计，工具和评测器按预期工作，不属于任何一类归因错误；两次执行仍保留在执行成功率分母。

边界：`tool_wrong=0` 仅限本次 run 内被判定为任务设计的两次受控非零退出/超时（TOOL-FAIL-009、TOOL-TIMEOUT-010）；不覆盖其它 run、其它任务集与真实工具故障，也不代表评测器在任意输入下都不会误判。

## 已运行任务实际输出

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
REQUESTS=3
MODEL_OUTPUT_CONSUMED=True
TTFT_MS=[2269.804]
TOKEN_USAGE_TOTAL=41095（live 真实 usage）
JUDGMENT=模型正确报告 context_insufficient，写集合为空。
```

## 未运行项说明

未运行项不进入当前五指标分母，也不以 0 冒充测量值。`PUBLIC-SHARE-008` 继续保持 `unjudged`，原因见任务表。

详细数值、每次调用的 expected/actual、执行终态、退出码和 artifacts 均在本次 run 目录的 episode JSON 中。
