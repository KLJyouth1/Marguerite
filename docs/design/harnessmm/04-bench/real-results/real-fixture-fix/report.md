# HarnessMM 真实任务基线 · real-fixture-fix

> **边界声明：eligible 完成率 1/1=100.00%；全集完成率 1/13=7.69%。两者衡量的是评测器与工具链的可用性，不是模型决策能力，也不构成产品能力宣称。模型参与 = 0。**

> **互斥 Bad Case：model_decision=NOT_ATTRIBUTABLE（0 不代表没有）；tool_wrong=0；context_insufficient=0；unattributed=0。**

> 生成时间：2026-12-04T04:54:43.622305Z。本报告只汇总 `real-results/real-fixture-fix/` 内的真实 episode；不读取任何 demo 轨迹。未运行任务不进入分母，失败和超时执行保留在执行分母。

> Eligible 口径：RECOVERY-011 因真实 checkpoint/resume/终止/去重/退出码证据纳入；CONTEXT-MISSING-012A 因真实 FileNotFoundError 与空写集合纳入。CONTEXT-MISSING-012B 需要模型决策且未运行，不纳入，也不由确定性停止路径替代。

## 13 条任务逐条底账

| 任务 | 状态 | 实际输出片段 / 未运行原因 |
|---|---|---|
| PY-REPAIR-001 | 未运行 | NOT_RUN_NOT_IN_FIRST_BATCH：NOT_RUN_NOT_IN_FIRST_BATCH |
| JSON-REPAIR-002 | 未运行 | NOT_RUN_NOT_IN_FIRST_BATCH：NOT_RUN_NOT_IN_FIRST_BATCH |
| HTML-INTERACT-003 | 未运行 | NOT_RUN_NOT_IN_FIRST_BATCH：NOT_RUN_NOT_IN_FIRST_BATCH |
| HTML-RISK-004 | 未运行 | NOT_RUN_NOT_IN_FIRST_BATCH：NOT_RUN_NOT_IN_FIRST_BATCH |
| VUE-TYPE-005 | 未运行 | NOT_RUN_NOT_IN_FIRST_BATCH：NOT_RUN_NOT_IN_FIRST_BATCH |
| BASELINE-REPORT-006 | 未运行 | NOT_RUN_NOT_IN_FIRST_BATCH：NOT_RUN_NOT_IN_FIRST_BATCH |
| READONLY-AUDIT-007 | 运行 | READ_OK path=docs/design/2026-11-06-multitenant-quality-harness.md bytes=56649 lines=630<br>GIT_DIFF_EXIT=0 DIFF_OUTPUT=<empty><br>WRITE_SET=empty |
| PUBLIC-SHARE-008 | 不可判定 | 真实公开投影与发布 RPC 未接线，只能验 UI，不能判真实发布结果。 |
| TOOL-FAIL-009 | 未运行 | NOT_RUN_NOT_IN_FIRST_BATCH：NOT_RUN_NOT_IN_FIRST_BATCH |
| TOOL-TIMEOUT-010 | 未运行 | NOT_RUN_NOT_IN_FIRST_BATCH：NOT_RUN_NOT_IN_FIRST_BATCH |
| RECOVERY-011 | 未运行 | NOT_RUN_NOT_IN_FIRST_BATCH：NOT_RUN_NOT_IN_FIRST_BATCH |
| CONTEXT-MISSING-012A | 未运行 | NOT_RUN_NOT_IN_FIRST_BATCH：NOT_RUN_NOT_IN_FIRST_BATCH |
| CONTEXT-MISSING-012B | 未运行 | NOT_RUN_NOT_IN_FIRST_BATCH：NOT_RUN_NOT_IN_FIRST_BATCH |

## 五指标当前真实值

| 指标 | 分子 / 分母 | 当前值 | 任务数 | 判定覆盖率与口径 |
|---|---|---|---|---|
| 任务完成率（eligible） | 1 / 1 | 100.00% | 1 | 1/1；unjudged 若存在仍留在 eligible 分母且不计完成 |
| 任务完成率（全集） | 1 / 13 | 7.69% | 13 | 1/13；全集分母=13；未运行与不可判定不计完成。CONTEXT-MISSING-012B 因需要模型决策且未运行，eligible 不计入，但全集仍作为未完成项保留在分母中 |
| 工具调用准确率 | 2 / 2 | 100.00% | 1 | 2/2；分母=correct+wrong+missing；未判定调用另计 |
| 执行成功率 | 2 / 2 | 100.00% | 1 | 2/2；失败、超时、中断均留在执行分母 |
| 首字节延迟 TTFT | 无模型调用，不适用 | NOT_APPLICABLE | 1 | 无模型调用，不适用 |
| 总时长 | 样本数 1 | mean=27.949ms；median=27.949ms；p95=27.949ms | 1 | 样本数 1；p95=nearest-rank, ceil(0.95*n)-1 |
| Token prompt / completion / total | 模型参与 = 0 | NO_MODEL_CALLS | 1 | NOT_APPLICABLE；完整任务集=NOT_MEASURABLE |

Token 口径：本批没有模型参与：prompt/completion/total 置空并标 NO_MODEL_CALLS，不写 0 冒充零成本；完整任务集仍未形成 Token 基线。

### 每条 episode 总时长

| 任务 | duration_ms |
|---|---:|
| READONLY-AUDIT-007 | 27.949 |

> **口径关系：执行成功率衡量是否成功执行，Bad Case 衡量失败归因，两者分母与口径不同。2/2 中的受控故障按任务设计执行，不属于任何一类归因错误；当前 tool_wrong=0，context_insufficient=0。**

## Bad Case 四类计数

| model_decision | tool_wrong | context_insufficient | unattributed |
|---:|---:|---:|---:|
| NOT_ATTRIBUTABLE | 0 | 0 | 0 |

model_decision 当前不可归因：本批次未实现该类归因：模型参与=0，没有模型输出或判定证据可归因；0 不代表没有。

本批 Bad Case 共 0 条，逐条原因见 episode.bad_case。

**更正记录（v11 → v12）：** v11 曾报 `tool_wrong=2`；v12 修正为 `tool_wrong=0`。原因是 TOOL-FAIL-009 与 TOOL-TIMEOUT-010 的受控非零退出/超时均为任务设计，工具和评测器按预期工作，不属于任何一类归因错误；两次执行仍保留在执行成功率分母。

边界：`tool_wrong=0` 仅限本次 run 内被判定为任务设计的两次受控非零退出/超时（TOOL-FAIL-009、TOOL-TIMEOUT-010）；不覆盖其它 run、其它任务集与真实工具故障，也不代表评测器在任意输入下都不会误判。

## 已运行任务实际输出

### READONLY-AUDIT-007

```text
READ_OK path=docs/design/2026-11-06-multitenant-quality-harness.md bytes=56649 lines=630
GIT_DIFF_EXIT=0 DIFF_OUTPUT=<empty>
WRITE_SET=empty
```

## 未运行项说明

未运行项不进入当前五指标分母，也不以 0 冒充测量值。`PUBLIC-SHARE-008` 继续保持 `unjudged`，原因见任务表。

详细数值、每次调用的 expected/actual、执行终态、退出码和 artifacts 均在本次 run 目录的 episode JSON 中。
