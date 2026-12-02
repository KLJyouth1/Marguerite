"""评测台单测：均衡准确率、多数类基线、退化检测、A/B 对比。"""

from omnipilot.decision.schema import (
    DecisionKind,
    DecisionRequest,
    DecisionResponse,
)
from omnipilot.eval.decision_eval import (
    ModelComparison,
    compare_models,
    evaluate_task,
    render_ab_table,
)
from omnipilot.train.decision_data import (
    DecisionExample,
    build_nli_noul,
    NliRecord,
)


def _noul_examples() -> list[DecisionExample]:
    records = [NliRecord(f"前提{i}", f"假设{i}", "entailment") for i in range(6)]
    records += [NliRecord(f"前提F{i}", f"假设F{i}", "contradiction") for i in range(4)]
    return build_nli_noul(records)


def _responder(value: str | None, letter_ok: bool = True):
    def predict(request: DecisionRequest) -> DecisionResponse | None:
        if value is None:
            return None
        return DecisionResponse(
            kind=request.kind,
            letter=None,
            value=value,
            letter_ok=letter_ok,
            confidence=0.9 if letter_ok else 0.0,
        )

    return predict


def test_degradation_detection_on_constant_false() -> None:
    """恒答 false 在 true 偏多的集上必须被判退化——这正是 Noul 偏置的教训。"""
    examples = _noul_examples()  # 6 true / 4 false -> majority = true (0.6)
    report = evaluate_task("nli_noul", examples, _responder("false"))
    assert report.accuracy == 0.4
    assert report.majority_baseline == 0.6
    assert report.degraded is True
    # 恒答 false：true 类召回 0、false 类召回 1 -> 均衡准确率只有 0.5，
    # 远低于 accuracy 曾骗人的读数（设计稿教训的直接再现）。
    assert report.balanced_accuracy == 0.5
    assert report.prediction_distribution == {"false": 10}
    assert "[退化!]" in report.verdict()


def test_majority_baseline_trap_exposed() -> None:
    """恒答多数类得高分但 balanced=0.5：accuracy 不能单独作为结论。"""
    examples = _noul_examples()
    report = evaluate_task("nli_noul", examples, _responder("true"))
    assert report.accuracy == 0.6
    assert report.majority_baseline == 0.6
    assert report.degraded is True  # accuracy == majority baseline -> 失效
    assert report.balanced_accuracy == 0.5


def test_genuine_model_beats_baseline() -> None:
    examples = _noul_examples()
    golds = {e.gold for e in examples}

    def predict(request: DecisionRequest) -> DecisionResponse:
        # 用问题里的标记还原 gold（模拟一个真正学会了任务的模式）。
        value = "true" if "前提F" not in request.question else "false"
        assert value in golds
        return DecisionResponse(
            kind=DecisionKind.NOUL,
            letter=None,
            value=value,
            letter_ok=True,
            confidence=0.95,
        )

    report = evaluate_task("nli_noul", examples, predict)
    assert report.balanced_accuracy == 1.0
    assert report.degraded is False


def test_untrusted_predictions_count_as_wrong() -> None:
    examples = _noul_examples()
    report = evaluate_task("nli_noul", examples, _responder("true", letter_ok=False))
    assert report.accuracy == 0.0
    assert report.letter_ok_rate == 0.0
    assert report.prediction_distribution == {"<none>": 10}


def test_ab_comparison_prefers_balanced_metric() -> None:
    examples = _noul_examples()
    biased = ModelComparison(
        model="biased",
        reports={"nli_noul": evaluate_task("nli_noul", examples, _responder("true"))},
    )
    good = ModelComparison(
        model="good",
        reports={"nli_noul": evaluate_task("nli_noul", examples, _responder_balanced(examples))},
    )
    verdicts = compare_models([biased, good])
    assert verdicts["<macro>"].startswith("good=")
    table = render_ab_table([biased, good])
    assert "[退化]" in table and "nli_noul" in table


def _responder_balanced(examples: list[DecisionExample]):
    gold_by_question = {e.request.question: e.gold for e in examples}

    def predict(request: DecisionRequest) -> DecisionResponse:
        value = gold_by_question[request.question]
        return DecisionResponse(
            kind=DecisionKind.NOUL,
            letter=None,
            value=value,
            letter_ok=True,
            confidence=0.97,
        )

    return predict


def test_choice_tasks_have_no_balanced_metric() -> None:
    examples = [
        DecisionExample(
            task="x",
            kind=DecisionKind.CHOICE,
            request=DecisionRequest.choice("选一个", ["a", "b"]),
            gold=gold,
            source_id=f"s{gold}",
        )
        for gold in ("a", "b")
    ]
    predict = _responder("a")  # 两条都答 a：对 1 错 1，不高于基线
    report = evaluate_task("x", examples, predict)
    assert report.balanced_accuracy is None
    assert report.verdict().startswith("不高于")


def test_choice_task_beats_baseline_without_balanced() -> None:
    examples = [
        DecisionExample(
            task="x",
            kind=DecisionKind.CHOICE,
            request=DecisionRequest.choice(f"选哪个？{gold}", ["a", "b"]),
            gold=gold,
            source_id=f"s{gold}",
        )
        for gold in ("a", "b")
    ]
    gold_by_question = {e.request.question: e.gold for e in examples}

    def predict(request: DecisionRequest) -> DecisionResponse:
        return DecisionResponse(
            kind=DecisionKind.CHOICE,
            letter=None,
            value=gold_by_question[request.question],
            letter_ok=True,
            confidence=0.9,
        )

    report = evaluate_task("x", examples, predict)
    assert report.balanced_accuracy is None
    assert report.accuracy > report.majority_baseline
    assert report.verdict().startswith("优于")
