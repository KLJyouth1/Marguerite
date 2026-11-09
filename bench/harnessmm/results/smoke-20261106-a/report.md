# Marguerite HarnessMM 双臂实测报告

**结论：未达成。** 质量：**下降**；超过论文 87.93% Actor 降幅：**否**。

> 这是 `bench/harnessmm/` 内的独立 episode-local EDG 原型实测，不是 Marguerite 产品内已上线的 EDG 能力。EDG 只替代重复模型回调；写代码、编译、运行测试与提交均真实执行。

## 论文出处与编号勘误

- HarnessMM 原文：[arXiv:2610.32813](https://arxiv.org/abs/2610.32813)，Yuhua Jiang、Chang Xu、Feifei Gao、Li Zhao 等，2026-10-23。
- 任务输入给出的 `arXiv:2610.28123` 实际是太阳物理论文，不是 HarnessMM。论文的 87.93% / 29.54% / 成功率数字全部来自 2610.32813，不是本仓实测。
- 本实验模型、harness、题集规模与原型均不同，只做数值对照，不宣称严格复现。

## 可复现命令与环境

```powershell
C:\Python314\python.exe D:\Downloads\Marguerite\bench\harnessmm\run.py live --limit 1 --actor-budget 5120 --run-id smoke-20261106-a
```

- 模型：`qwen3:4b`；temperature=`0.0`；seed=`42`；max_tokens/次=`512`。
- 模型 digest：`359d7dd4bcdab3d86b87d73ac27966f4dbb9f5efdfcc75d34a8764a09474fae7`。
- 数据集：本次 1 题 / 官方 164 题；**不是论文的完整集，不可直接等同**。选题顺序为官方文件前 N 题，无挑题。
- 数据集 manifest SHA-256：`3c4cfce3a8c3abf636d3c4d1c912ae90e68cbf1cee8d49b1958ca874f48c673d`；subset SHA-256：`d031d89344dc6614df96be4595c57999e7e93ae83c378cde06ae0be36cd076bc`。
- Actor token 预算硬上限：`5120`；人工干预：两臂均为 0。

## 主指标（真实 usage，不用字符估算）

Actor = 各次 provider 响应 `usage.completion_tokens` 之和；总 token = `usage.total_tokens` 之和，包含重复投递上下文。两组口径分列。

| 指标 | EDG 关（基线） | EDG 开 |
|---|---:|---:|
| Actor tokens | 5120 | 0 |
| 总 tokens | 12335 | 0 |
| 模型回调 | 10 | 0 |
| 跳过回调 | 0 | 0 |
| 最终成功率 | 0.00% | 0.00% |
| pass@1（首次代码） | 0.00% | 0.00% |
| 编译通过率 | 0.00% | 0.00% |
| 返工次数 | 0 | 0 |
| 真实测试次数 | 0 | 0 |
| 提交次数 | 0 | 0 |
| 人工干预 | 0 | 0 |

- **Actor token 降幅：N/A**。算法：`(baseline_actor - edg_actor) / baseline_actor`。
- **总 token 降幅：N/A**。此口径含重复上下文，不与论文 Actor 数字混用。
- token 主结论可用：**否**；estimated=`true`。
- 必需步骤完整：**否**；若任一步被缓存吞掉，降幅置为 N/A，本版判不成立。

## 质量门槛

- 成功率、pass@1、编译率、产物完整性与必需步骤均不回退：**否**。
- 可比质量指标是否提升：**否**（无提升即记「持平」，不冒充达成质量向上目标）。
- 反例保留：**是**；原因：`SUCCESS_OR_QUALITY_REGRESSION, REQUIRED_STEP_SKIPPED`。

## 逐题 token 对照

| 题目 | 基线 Actor | EDG Actor | ΔActor | 基线总 token | EDG 总 token | 基线回调 | EDG 回调 | EDG 跳过 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| HumanEval/0 | 5120 | 0 | -5120 | 12335 | 0 | 10 | 0 | 0 |

## 逐题质量对照

| 题目 | 最终代码差异 | pass@1 基线→EDG | 最终成功 基线→EDG | 编译 基线→EDG | 返工 基线→EDG | 测试 基线→EDG | 必需步骤 基线→EDG | 人工干预 基线→EDG |
|---|---|---|---|---|---:|---:|---|---:|
| HumanEval/0 | 相同 | 否→否 | 否→否 | 否→否 | 0→0 | 0→0 | 否→否 | 0→0 |

## 守卫命中与未命中原因

- EDG 关：`{}`
- EDG 开：`{}`

## 失败用例清单

- `edg_off / HumanEval/0`：success=False，required=False，errors=`['INVALID_TOOL_CALL', 'INVALID_TOOL_CALL', 'INVALID_TOOL_CALL', 'INVALID_TOOL_CALL', 'INVALID_TOOL_CALL', 'INVALID_TOOL_CALL', 'INVALID_TOOL_CALL', 'INVALID_TOOL_CALL', 'INVALID_TOOL_CALL', 'INVALID_TOOL_CALL', 'ACTOR_BUDGET_EXCEEDED']`，error=``。
- `edg_on / HumanEval/0`：success=False，required=False，errors=`['ACTOR_BUDGET_EXCEEDED']`，error=``。

## 代码差异原文

两臂逐题最终代码全部相同。
## 原始输出与估算披露

原始 provider 响应在 `raw/`，逐题记录在 `tasks/`，代码在 `artifacts/`。以下为汇总 JSON 原文；测试 stdout/stderr 保存在逐题 JSON 的 `test_history`，失败详情不以模型自述替代。

```json
{
  "schema": "harnessmm-summary/v1",
  "implementation": "bench/harnessmm/ independent episode-local EDG prototype; not a product capability",
  "arms": {
    "edg_off": {
      "tasks": 1,
      "actor_tokens": 5120,
      "prompt_tokens": 7215,
      "total_tokens": 12335,
      "usage_estimated_tasks": 1,
      "model_calls": 10,
      "skipped_callbacks": 0,
      "successes": 0,
      "success_rate": 0.0,
      "pass_at_1_successes": 0,
      "pass_at_1": 0.0,
      "compile_pass_rate": 0.0,
      "repairs": 0,
      "mean_repairs": 0.0,
      "test_runs": 0,
      "mean_test_runs": 0.0,
      "submit_runs": 0,
      "human_interventions": 0,
      "required_steps_complete": false,
      "artifacts_complete": false
    },
    "edg_on": {
      "tasks": 1,
      "actor_tokens": 0,
      "prompt_tokens": 0,
      "total_tokens": 0,
      "usage_estimated_tasks": 1,
      "model_calls": 0,
      "skipped_callbacks": 0,
      "successes": 0,
      "success_rate": 0.0,
      "pass_at_1_successes": 0,
      "pass_at_1": 0.0,
      "compile_pass_rate": 0.0,
      "repairs": 0,
      "mean_repairs": 0.0,
      "test_runs": 0,
      "mean_test_runs": 0.0,
      "submit_runs": 0,
      "human_interventions": 0,
      "required_steps_complete": false,
      "artifacts_complete": false
    }
  },
  "comparison": {
    "estimated": true,
    "token_accounting_eligible": false,
    "main_conclusion_eligible": false,
    "actor_token_reduction": null,
    "total_token_reduction": null,
    "actor_definition": "sum of provider usage.completion_tokens over all actor calls",
    "total_definition": "sum of provider usage.total_tokens, including repeatedly submitted context",
    "formula": "(edg_off - edg_on) / edg_off"
  },
  "quality": {
    "not_regressed": false,
    "improved": false,
    "status": "下降",
    "endpoints": [
      "success_rate",
      "pass_at_1",
      "compile_pass_rate",
      "required_steps_complete",
      "artifact_complete"
    ],
    "secondary_endpoints": [
      "mean_repairs",
      "mean_test_runs",
      "human_interventions"
    ]
  },
  "paper_comparison": {
    "source": "https://arxiv.org/abs/2610.32813",
    "source_correction": "The supplied arXiv:2610.28123 is an astrophysics paper; HarnessMM is arXiv:2610.32813.",
    "deepseek_actor_reduction": 0.8793,
    "beats_paper_actor_reduction": false,
    "directly_comparable": false,
    "note": "Different harness, local model, episode-local prototype and fixed subset; never equate with the paper's full evaluation."
  },
  "run_valid": false,
  "goal_attained": false,
  "counterexample": {
    "present": true,
    "reasons": [
      "SUCCESS_OR_QUALITY_REGRESSION",
      "REQUIRED_STEP_SKIPPED"
    ]
  },
  "mode": "live",
  "run_id": "smoke-20261106-a",
  "actor_budget_used": 5120,
  "actor_budget_cap": 5120
}
```

**存在估算或缺失 usage：本 run 不进主结论表，Actor/总 token 降幅为 N/A。**

## 来源

- [HarnessMM 论文](https://arxiv.org/abs/2610.32813)
- [HumanEval 官方数据](https://github.com/openai/human-eval/blob/master/data/HumanEval.jsonl.gz)
