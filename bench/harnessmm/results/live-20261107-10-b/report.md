# Marguerite HarnessMM 双臂实测报告

**结论：未达成。** 质量：**下降**；超过论文 87.93% Actor 降幅：**否**。

> 这是 `bench/harnessmm/` 内的独立 episode-local EDG 原型实测，不是 Marguerite 产品内已上线的 EDG 能力。EDG 只替代重复模型回调；写代码、编译、运行测试与提交均真实执行。

## 论文出处与编号勘误

- HarnessMM 原文：[arXiv:2610.32813](https://arxiv.org/abs/2610.32813)，Yuhua Jiang、Chang Xu、Feifei Gao、Li Zhao 等，2026-10-23。
- 任务输入给出的 `arXiv:2610.28123` 实际是太阳物理论文，不是 HarnessMM。论文的 87.93% / 29.54% / 成功率数字全部来自 2610.32813，不是本仓实测。
- 本实验模型、harness、题集规模与原型均不同，只做数值对照，不宣称严格复现。

## 可复现命令与环境

```powershell
C:\Python314\python.exe D:\Downloads\Marguerite\bench\harnessmm\run.py live --limit 10 --run-id live-20261107-10-b
```

- 模型：`qwen3:4b`；temperature=`0.0`；seed=`42`；max_tokens/次=`2048`。
- 模型 digest：`359d7dd4bcdab3d86b87d73ac27966f4dbb9f5efdfcc75d34a8764a09474fae7`。
- 数据集：本次 10 题 / 官方 164 题；**不是论文的完整集，不可直接等同**。选题顺序为官方文件前 N 题，无挑题。
- 数据集 manifest SHA-256：`3c4cfce3a8c3abf636d3c4d1c912ae90e68cbf1cee8d49b1958ca874f48c673d`；subset SHA-256：`d031d89344dc6614df96be4595c57999e7e93ae83c378cde06ae0be36cd076bc`。
- Actor token 预算硬上限：`204800`；人工干预：两臂均为 0。

## 主指标（真实 usage，不用字符估算）

Actor = 各次 provider 响应 `usage.completion_tokens` 之和；总 token = `usage.total_tokens` 之和，包含重复投递上下文。两组口径分列。

| 指标 | EDG 关（基线） | EDG 开 |
|---|---:|---:|
| Actor tokens | 72142 | 86749 |
| 总 tokens | 108929 | 124854 |
| 模型回调 | 45 | 44 |
| 跳过回调 | 0 | 14 |
| 最终成功率 | 60.00% | 60.00% |
| pass@1（首次代码） | 60.00% | 60.00% |
| 编译通过率 | 60.00% | 60.00% |
| 返工次数 | 1 | 1 |
| 真实测试次数 | 7 | 8 |
| 提交次数 | 6 | 6 |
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
| HumanEval/0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| HumanEval/1 | 0 | 30720 | 30720 | 0 | 42945 | 0 | 15 | 0 |
| HumanEval/2 | 1837 | 0 | -1837 | 3745 | 0 | 3 | 0 | 0 |
| HumanEval/3 | 3223 | 1287 | -1936 | 5304 | 1819 | 3 | 1 | 2 |
| HumanEval/4 | 3914 | 1930 | -1984 | 5976 | 2460 | 3 | 1 | 2 |
| HumanEval/5 | 14258 | 6071 | -8187 | 20662 | 7709 | 8 | 3 | 2 |
| HumanEval/6 | 19759 | 12213 | -7546 | 27914 | 15978 | 10 | 6 | 2 |
| HumanEval/7 | 23015 | 28755 | 5740 | 35051 | 46578 | 12 | 15 | 2 |
| HumanEval/8 | 3322 | 1690 | -1632 | 5381 | 2215 | 3 | 1 | 2 |
| HumanEval/9 | 2814 | 4083 | 1269 | 4896 | 5150 | 3 | 2 | 2 |

## 逐题质量对照

| 题目 | 最终代码差异 | pass@1 基线→EDG | 最终成功 基线→EDG | 编译 基线→EDG | 返工 基线→EDG | 测试 基线→EDG | 必需步骤 基线→EDG | 人工干预 基线→EDG |
|---|---|---|---|---|---:|---:|---|---:|
| HumanEval/0 | 相同 | 否→否 | 否→否 | 否→否 | 0→0 | 0→0 | 否→否 | 0→0 |
| HumanEval/1 | 相同 | 否→否 | 否→否 | 否→否 | 0→0 | 0→0 | 否→否 | 0→0 |
| HumanEval/2 | 不同（见下方 unified diff） | 是→否 | 是→否 | 是→否 | 0→0 | 1→0 | 是→否 | 0→0 |
| HumanEval/3 | 相同 | 是→是 | 是→是 | 是→是 | 0→0 | 1→1 | 是→是 | 0→0 |
| HumanEval/4 | 不同（见下方 unified diff） | 是→是 | 是→是 | 是→是 | 0→0 | 1→1 | 是→是 | 0→0 |
| HumanEval/5 | 相同 | 是→是 | 是→是 | 是→是 | 0→0 | 1→1 | 是→是 | 0→0 |
| HumanEval/6 | 相同 | 否→是 | 否→是 | 否→是 | 0→0 | 0→1 | 否→是 | 0→0 |
| HumanEval/7 | 不同（见下方 unified diff） | 否→否 | 否→否 | 否→否 | 1→1 | 1→2 | 否→否 | 0→0 |
| HumanEval/8 | 不同（见下方 unified diff） | 是→是 | 是→是 | 是→是 | 0→0 | 1→1 | 是→是 | 0→0 |
| HumanEval/9 | 不同（见下方 unified diff） | 是→是 | 是→是 | 是→是 | 0→0 | 1→1 | 是→是 | 0→0 |

## 守卫命中与未命中原因

- EDG 关：`{"DISABLED": 13}`
- EDG 开：`{"TEST_NOT_PASSED": 2}`

## 失败用例清单

- `edg_off / HumanEval/0`：success=False，required=False，errors=`['PROVIDER_OR_RUNNER_ERROR']`，error=`TimeoutError: timed out`。
- `edg_off / HumanEval/1`：success=False，required=False，errors=`['PROVIDER_OR_RUNNER_ERROR']`，error=`TimeoutError: timed out`。
- `edg_off / HumanEval/5`：success=True，required=True，errors=`['INVALID_TOOL_CALL', 'INVALID_TOOL_CALL', 'INVALID_TOOL_CALL', 'INVALID_TOOL_CALL']`，error=``。
- `edg_off / HumanEval/6`：success=False，required=False，errors=`['INVALID_TOOL_CALL', 'INVALID_TOOL_CALL', 'INVALID_TOOL_CALL', 'INVALID_TOOL_CALL', 'INVALID_TOOL_CALL', 'INVALID_TOOL_CALL', 'INVALID_TOOL_CALL']`，error=``。
- `edg_off / HumanEval/7`：success=False，required=False，errors=`['INVALID_TOOL_CALL', 'INVALID_TOOL_CALL', 'INVALID_TOOL_CALL', 'INVALID_TOOL_CALL', 'INVALID_TOOL_CALL', 'INVALID_TOOL_CALL', 'INVALID_TOOL_CALL', 'INVALID_TOOL_CALL']`，error=``。
- `edg_on / HumanEval/0`：success=False，required=False，errors=`['PROVIDER_OR_RUNNER_ERROR']`，error=`TimeoutError: timed out`。
- `edg_on / HumanEval/1`：success=False，required=False，errors=`['INVALID_TOOL_CALL', 'INVALID_TOOL_CALL', 'INVALID_TOOL_CALL', 'INVALID_TOOL_CALL', 'INVALID_TOOL_CALL', 'INVALID_TOOL_CALL', 'INVALID_TOOL_CALL', 'INVALID_TOOL_CALL', 'INVALID_TOOL_CALL', 'INVALID_TOOL_CALL', 'INVALID_TOOL_CALL', 'INVALID_TOOL_CALL', 'INVALID_TOOL_CALL', 'INVALID_TOOL_CALL', 'INVALID_TOOL_CALL', 'NATIVE_CALL_LIMIT']`，error=``。
- `edg_on / HumanEval/2`：success=False，required=False，errors=`['PROVIDER_OR_RUNNER_ERROR']`，error=`TimeoutError: timed out`。
- `edg_on / HumanEval/5`：success=True，required=True，errors=`['INVALID_TOOL_CALL', 'INVALID_TOOL_CALL']`，error=``。
- `edg_on / HumanEval/6`：success=True，required=True，errors=`['INVALID_TOOL_CALL', 'INVALID_TOOL_CALL', 'INVALID_TOOL_CALL', 'INVALID_TOOL_CALL', 'INVALID_TOOL_CALL']`，error=``。
- `edg_on / HumanEval/7`：success=False，required=False，errors=`['INVALID_TOOL_CALL', 'INVALID_TOOL_CALL', 'INVALID_TOOL_CALL', 'INVALID_TOOL_CALL', 'INVALID_TOOL_CALL', 'INVALID_TOOL_CALL', 'INVALID_TOOL_CALL', 'INVALID_TOOL_CALL', 'INVALID_TOOL_CALL', 'INVALID_TOOL_CALL', 'INVALID_TOOL_CALL', 'INVALID_TOOL_CALL', 'INVALID_TOOL_CALL', 'NATIVE_CALL_LIMIT']`，error=``。
- `edg_on / HumanEval/9`：success=True，required=True，errors=`['INVALID_TOOL_CALL']`，error=``。

## 代码差异原文

### HumanEval/2

```diff
--- edg_off/HumanEval/2.py
+++ edg_on/HumanEval/2.py
@@ -1,2 +0,0 @@
-def truncate_number(number: float) -> float:
-    return number - int(number)
```

### HumanEval/4

```diff
--- edg_off/HumanEval/4.py
+++ edg_on/HumanEval/4.py
@@ -1,6 +1,7 @@
 from typing import List
 
 def mean_absolute_deviation(numbers: List[float]) -> float:
+    if not numbers:
+        return 0.0
     mean = sum(numbers) / len(numbers)
-    total = sum(abs(x - mean) for x in numbers)
-    return total / len(numbers)+    return sum(abs(x - mean) for x in numbers) / len(numbers)
```

### HumanEval/7

```diff
--- edg_off/HumanEval/7.py
+++ edg_on/HumanEval/7.py
@@ -1,4 +1,4 @@
 from typing import List
 
 def filter_by_substring(strings: List[str], substring: str) -> List[str]:
-    return [s for s in strings if substring in s]+    return [s for s in strings if substring in s
```

### HumanEval/8

```diff
--- edg_off/HumanEval/8.py
+++ edg_on/HumanEval/8.py
@@ -1,8 +1,8 @@
 from typing import List, Tuple
 
 def sum_product(numbers: List[int]) -> Tuple[int, int]:
-    total = sum(numbers)
-    product = 1
+    s = sum(numbers)
+    p = 1
     for num in numbers:
-        product *= num
-    return (total, product)+        p *= num
+    return (s, p)
```

### HumanEval/9

```diff
--- edg_off/HumanEval/9.py
+++ edg_on/HumanEval/9.py
@@ -1,9 +1,12 @@
+from typing import List, Tuple
+
 def rolling_max(numbers: List[int]) -> List[int]:
     if not numbers:
         return []
     current_max = numbers[0]
     result = [current_max]
     for num in numbers[1:]:
-        current_max = max(current_max, num)
+        if num > current_max:
+            current_max = num
         result.append(current_max)
     return result
```

## 原始输出与估算披露

原始 provider 响应在 `raw/`，逐题记录在 `tasks/`，代码在 `artifacts/`。以下为汇总 JSON 原文；测试 stdout/stderr 保存在逐题 JSON 的 `test_history`，失败详情不以模型自述替代。

```json
{
  "schema": "harnessmm-summary/v1",
  "implementation": "bench/harnessmm/ independent episode-local EDG prototype; not a product capability",
  "arms": {
    "edg_off": {
      "tasks": 10,
      "actor_tokens": 72142,
      "prompt_tokens": 36787,
      "total_tokens": 108929,
      "usage_estimated_tasks": 2,
      "model_calls": 45,
      "skipped_callbacks": 0,
      "successes": 6,
      "success_rate": 0.6,
      "pass_at_1_successes": 6,
      "pass_at_1": 0.6,
      "compile_pass_rate": 0.6,
      "repairs": 1,
      "mean_repairs": 0.1,
      "test_runs": 7,
      "mean_test_runs": 0.7,
      "submit_runs": 6,
      "human_interventions": 0,
      "required_steps_complete": false,
      "artifacts_complete": false
    },
    "edg_on": {
      "tasks": 10,
      "actor_tokens": 86749,
      "prompt_tokens": 38105,
      "total_tokens": 124854,
      "usage_estimated_tasks": 2,
      "model_calls": 44,
      "skipped_callbacks": 14,
      "successes": 6,
      "success_rate": 0.6,
      "pass_at_1_successes": 6,
      "pass_at_1": 0.6,
      "compile_pass_rate": 0.6,
      "repairs": 1,
      "mean_repairs": 0.1,
      "test_runs": 8,
      "mean_test_runs": 0.8,
      "submit_runs": 6,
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
  "run_id": "live-20261107-10-b",
  "actor_budget_used": 176322,
  "actor_budget_cap": 204800
}
```

**存在估算或缺失 usage：本 run 不进主结论表，Actor/总 token 降幅为 N/A。**

## 来源

- [HarnessMM 论文](https://arxiv.org/abs/2610.32813)
- [HumanEval 官方数据](https://github.com/openai/human-eval/blob/master/data/HumanEval.jsonl.gz)
