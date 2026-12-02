"""决策评测台：准确率 + 均衡准确率 + 多数类基线 + 退化检测 + 预测分布。

设计稿教训（本模块存在的理由）：只看 accuracy 会奖励退化答案——
``abstain`` 评测集 100% 是 false 时恒答 false 就得满分；``nli_noul`` 76% 是
true 时恒答 true 可得 0.76。因此每个任务都同时报告：

- ``balanced_accuracy``（二分类任务的均衡准确率，主判定口径）；
- ``majority_baseline``（多数类基线：低于它 = 比无脑多数类还差）；
- ``degraded``（退化检测：accuracy <= majority_baseline 即判退化）；
- ``prediction_distribution`` / ``gold_distribution``（偏置的直接证据）。

三模型同口径 A/B 用 ``compare_models``，判定以 balanced_accuracy 为准，
不再被退化分数骗。
"""

from __future__ import annotations

from collections import Counter
from dataclasses import dataclass, field
from typing import Callable, Optional, Sequence

from omnipilot.decision.schema import (
    DecisionKind,
    DecisionRequest,
    DecisionResponse,
    is_correct,
)
from omnipilot.train.decision_data import DecisionExample

Predictor = Callable[[DecisionRequest], Optional[DecisionResponse]]

#: accuracy 与多数类基线之差低于该值即判退化。
DEGRADATION_EPSILON: float = 1e-9


@dataclass(frozen=True)
class TaskReport:
    """一个任务族的评测读数。"""

    task: str
    n: int
    accuracy: float
    majority_baseline: float
    balanced_accuracy: Optional[float] = None
    degraded: bool = False
    letter_ok_rate: float = 0.0
    mean_confidence: float = 0.0
    prediction_distribution: dict[str, int] = field(default_factory=dict)
    gold_distribution: dict[str, int] = field(default_factory=dict)

    def verdict(self) -> str:
        """一句话判定（诚实版）：好于/不高于多数类基线。"""
        if self.balanced_accuracy is not None and self.degraded:
            return "[退化!] 准确率不高于多数类基线，指标已失效"
        if self.balanced_accuracy is not None and self.balanced_accuracy > self.majority_baseline:
            return "优于多数类基线"
        if self.balanced_accuracy is None and self.accuracy > self.majority_baseline:
            return "优于多数类基线"
        return "不高于多数类基线（视为未通过）"


def evaluate_task(
    task: str,
    examples: Sequence[DecisionExample],
    predict: Predictor,
) -> TaskReport:
    """评一个任务族。``predict`` 返回 None（后端缺失/不可信）一律判错。"""
    if not examples:
        raise ValueError(f"任务 {task} 没有样本")
    total = len(examples)
    correct = 0
    letter_ok_n = 0
    confidence_sum = 0.0
    predictions: Counter[str] = Counter()
    golds: Counter[str] = Counter()
    gold_list: list[str] = []
    pred_list: list[str] = []

    for example in examples:
        golds[example.gold] += 1
        response = predict(example.request)
        # 未按字母约定作答（letter_ok=False）与后端缺失同样记为无作答：
        # 静默给错答案比缺考更危险（设计稿反面样本教训）。
        predicted = (
            "<none>"
            if response is None or not response.letter_ok
            else (response.value or "<none>")
        )
        predictions[predicted] += 1
        if response is not None and response.letter_ok:
            letter_ok_n += 1
            confidence_sum += response.confidence
        if is_correct(example.request, response, example.gold):
            correct += 1
        gold_list.append(example.gold)
        pred_list.append(predicted)

    accuracy = correct / total
    majority = max(golds.values()) / total

    # 均衡准确率：仅对 Noul（二分类）任务报告，逐类召回的宏平均。
    balanced: Optional[float] = None
    if examples[0].request.kind is DecisionKind.NOUL:
        recalls: list[float] = []
        for cls in ("true", "false"):
            positions = [i for i, gold in enumerate(gold_list) if gold == cls]
            hit = sum(1 for i in positions if pred_list[i] == cls)
            recalls.append(hit / len(positions) if positions else 0.0)
        balanced = sum(recalls) / len(recalls)

    degraded = accuracy <= majority + DEGRADATION_EPSILON
    return TaskReport(
        task=task,
        n=total,
        accuracy=accuracy,
        majority_baseline=majority,
        balanced_accuracy=balanced,
        degraded=degraded,
        letter_ok_rate=letter_ok_n / total,
        mean_confidence=confidence_sum / total,
        prediction_distribution=dict(predictions),
        gold_distribution=dict(golds),
    )


def evaluate_all(
    examples: Sequence[DecisionExample],
    predict: Predictor,
) -> dict[str, TaskReport]:
    """按任务族分组评测。"""
    grouped: dict[str, list[DecisionExample]] = {}
    for example in examples:
        grouped.setdefault(example.task, []).append(example)
    return {
        task: evaluate_task(task, group, predict)
        for task, group in sorted(grouped.items())
    }


@dataclass(frozen=True)
class ModelComparison:
    """一个模型在全部任务上的读数集合。"""

    model: str
    reports: dict[str, TaskReport]

    @property
    def macro_balanced(self) -> float:
        """balanced_accuracy 宏平均（主判定口径；无二分类任务时退回 accuracy）。"""
        values = [
            r.balanced_accuracy if r.balanced_accuracy is not None else r.accuracy
            for r in self.reports.values()
        ]
        return sum(values) / len(values) if values else 0.0


def compare_models(
    candidates: Sequence[ModelComparison],
) -> dict[str, str]:
    """三模型同口径 A/B：逐任务以 balanced_accuracy（缺失退回 accuracy）判定。"""
    if len(candidates) < 2:
        raise ValueError("A/B 至少需要两个模型")
    verdicts: dict[str, str] = {}
    tasks = sorted({task for c in candidates for task in c.reports})
    for task in tasks:
        scores = {
            c.model: (
                c.reports[task].balanced_accuracy
                if c.reports[task].balanced_accuracy is not None
                else c.reports[task].accuracy
            )
            for c in candidates
            if task in c.reports
        }
        ranked = sorted(scores.items(), key=lambda kv: kv[1], reverse=True)
        verdicts[task] = " > ".join(f"{name}={score:.4f}" for name, score in ranked)
    verdicts["<macro>"] = " > ".join(
        f"{c.model}={c.macro_balanced:.4f}"
        for c in sorted(candidates, key=lambda c: c.macro_balanced, reverse=True)
    )
    return verdicts


def render_ab_table(comparisons: Sequence[ModelComparison]) -> str:
    """渲染逐任务读数表（含多数类基线与退化标记），供实验记录引用。"""
    header = f"{'model/task':<40}{'n':>6}{'acc':>8}{'bal':>8}{'majority':>10}{'letter_ok':>10}  verdict"
    lines = [header, "-" * len(header)]
    for comparison in comparisons:
        for task, report in sorted(comparison.reports.items()):
            bal = (
                f"{report.balanced_accuracy:.4f}"
                if report.balanced_accuracy is not None
                else "-"
            )
            flag = " [退化]" if report.degraded else ""
            lines.append(
                f"{comparison.model + '/' + task:<40}{report.n:>6}"
                f"{report.accuracy:>8.4f}{bal:>8}{report.majority_baseline:>10.4f}"
                f"{report.letter_ok_rate:>10.4f}  {report.verdict()}{flag}"
            )
    return "\n".join(lines)
