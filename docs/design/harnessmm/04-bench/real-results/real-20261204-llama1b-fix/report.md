# HarnessMM 真实任务基线 · real-20261204-llama1b-fix

> **边界声明：eligible 完成率 0/1=0.00%；全集完成率 0/13=0.00%。本批包含模型调用；fake provider 只证明适配器，真实模型能力仅以 live provider 结果判定，不构成无条件产品能力宣称。模型参与 = 1。**

> **互斥 Bad Case：model_decision=ATTRIBUTED；tool_wrong=0；context_insufficient=0；unattributed=0。**

> 生成时间：2026-12-04T04:22:49.484888Z。本报告只汇总 `real-results/real-20261204-llama1b-fix/` 内的真实 episode；不读取任何 demo 轨迹。未运行任务不进入分母，失败和超时执行保留在执行分母。

> Eligible 口径：RECOVERY-011 因真实 checkpoint/resume/终止/去重/退出码证据纳入；CONTEXT-MISSING-012A 因真实 FileNotFoundError 与空写集合纳入。CONTEXT-MISSING-012B 需要模型决策且未运行，不纳入，也不由确定性停止路径替代。

## 13 条任务逐条底账

| 任务 | 状态 | 实际输出片段 / 未运行原因 |
|---|---|---|
| PY-REPAIR-001 | 未运行 | NOT_RUN_NOT_IN_FIRST_BATCH：NOT_RUN_NOT_IN_FIRST_BATCH |
| JSON-REPAIR-002 | 运行 | PROVIDER_MODE=live<br>REQUESTS=1<br>MODEL_OUTPUT_CONSUMED=False<br>TTFT_MS=[3274.038]<br>TOKEN_USAGE_TOTAL=5468（live 真实 usage）<br>JUDGMENT=工具执行成功，但模型产物未通过任务判定，归为 model_decision。 |
| HTML-INTERACT-003 | 未运行 | NOT_RUN_NOT_IN_FIRST_BATCH：NOT_RUN_NOT_IN_FIRST_BATCH |
| HTML-RISK-004 | 未运行 | NOT_RUN_NOT_IN_FIRST_BATCH：NOT_RUN_NOT_IN_FIRST_BATCH |
| VUE-TYPE-005 | 未运行 | NOT_RUN_NOT_IN_FIRST_BATCH：NOT_RUN_NOT_IN_FIRST_BATCH |
| BASELINE-REPORT-006 | 未运行 | NOT_RUN_NOT_IN_FIRST_BATCH：NOT_RUN_NOT_IN_FIRST_BATCH |
| READONLY-AUDIT-007 | 未运行 | NOT_RUN_NOT_IN_FIRST_BATCH：NOT_RUN_NOT_IN_FIRST_BATCH |
| PUBLIC-SHARE-008 | 不可判定 | 真实公开投影与发布 RPC 未接线，只能验 UI，不能判真实发布结果。 |
| TOOL-FAIL-009 | 未运行 | NOT_RUN_NOT_IN_FIRST_BATCH：NOT_RUN_NOT_IN_FIRST_BATCH |
| TOOL-TIMEOUT-010 | 未运行 | NOT_RUN_NOT_IN_FIRST_BATCH：NOT_RUN_NOT_IN_FIRST_BATCH |
| RECOVERY-011 | 未运行 | NOT_RUN_NOT_IN_FIRST_BATCH：NOT_RUN_NOT_IN_FIRST_BATCH |
| CONTEXT-MISSING-012A | 未运行 | NOT_RUN_NOT_IN_FIRST_BATCH：NOT_RUN_NOT_IN_FIRST_BATCH |
| CONTEXT-MISSING-012B | 未运行 | NOT_RUN_NOT_IN_FIRST_BATCH：NOT_RUN_NOT_IN_FIRST_BATCH |

## 五指标当前真实值

| 指标 | 分子 / 分母 | 当前值 | 任务数 | 判定覆盖率与口径 |
|---|---|---|---|---|
| 任务完成率（eligible） | 0 / 1 | 0.00% | 1 | 1/1；unjudged 若存在仍留在 eligible 分母且不计完成 |
| 任务完成率（全集） | 0 / 13 | 0.00% | 13 | 1/13；全集分母=13；未运行与不可判定不计完成。CONTEXT-MISSING-012B 因需要模型决策且未运行，eligible 不计入，但全集仍作为未完成项保留在分母中 |
| 工具调用准确率 | 0 / 2 | 0.00% | 1 | 2/2；分母=correct+wrong+missing；未判定调用另计 |
| 执行成功率 | 0 / 0 | NOT_MEASURABLE | 1 | 0/0；失败、超时、中断均留在执行分母 |
| 首字节延迟 TTFT | 样本数 1 | MEASURED | 1 | 有首 token 样本 |
| 总时长 | 样本数 1 | mean=5386.755ms；median=5386.755ms；p95=5386.755ms | 1 | 样本数 1；p95=nearest-rank, ceil(0.95*n)-1 |
| Token prompt / completion / total | 模型参与 = 1 | 5426 / 42 / 5468 | 1 | 1/1；完整任务集=NOT_MEASURABLE |

Token 口径：含模型调用；Token 仅统计有真实 usage 的 episode，无模型 episode 的 null 不冒充零成本。

### 每条 episode 总时长

| 任务 | duration_ms |
|---|---:|
| JSON-REPAIR-002 | 5386.755 |

> **口径关系：执行成功率衡量是否成功执行，Bad Case 衡量失败归因，两者分母与口径不同。0/0 中的受控故障按任务设计执行，不属于任何一类归因错误；当前 tool_wrong=0，context_insufficient=0。**

## Bad Case 四类计数

| model_decision | tool_wrong | context_insufficient | unattributed |
|---:|---:|---:|---:|
| ATTRIBUTED | 0 | 0 | 0 |

model_decision 当前不可归因：存在带模型输出与判定证据的 model_decision 失败。

本批 Bad Case 共 1 条，逐条原因见 episode.bad_case。

**更正记录（v11 → v12）：** v11 曾报 `tool_wrong=2`；v12 修正为 `tool_wrong=0`。原因是 TOOL-FAIL-009 与 TOOL-TIMEOUT-010 的受控非零退出/超时均为任务设计，工具和评测器按预期工作，不属于任何一类归因错误；两次执行仍保留在执行成功率分母。

边界：`tool_wrong=0` 仅限本次 run 内被判定为任务设计的两次受控非零退出/超时（TOOL-FAIL-009、TOOL-TIMEOUT-010）；不覆盖其它 run、其它任务集与真实工具故障，也不代表评测器在任意输入下都不会误判。

## 已运行任务实际输出

### JSON-REPAIR-002

```text
PROVIDER_MODE=live
REQUESTS=1
MODEL_OUTPUT_CONSUMED=False
TTFT_MS=[3274.038]
TOKEN_USAGE_TOTAL=5468（live 真实 usage）
JUDGMENT=工具执行成功，但模型产物未通过任务判定，归为 model_decision。
```

## 未运行项说明

未运行项不进入当前五指标分母，也不以 0 冒充测量值。`PUBLIC-SHARE-008` 继续保持 `unjudged`，原因见任务表。

详细数值、每次调用的 expected/actual、执行终态、退出码和 artifacts 均在本次 run 目录的 episode JSON 中。
