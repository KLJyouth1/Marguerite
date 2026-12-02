"""数据管线单测：同构、去重塌陷修复、Noul 均衡、切分去污染。"""

from omnipilot.decision.schema import build_prompt
from omnipilot.train.decision_data import (
    NOUL_TRUE_TARGET,
    AbstainPair,
    FactRecord,
    LabelRecord,
    NliRecord,
    RoutingRecord,
    Split,
    assert_disjoint,
    assign_splits,
    build_abstain_grounded,
    build_classification,
    build_dataset,
    build_fact_check,
    build_fact_evidence_noul,
    build_nli_mnli,
    build_nli_noul,
    build_nli_score,
    build_tool_routing,
    dedupe,
    noul_true_ratio,
    trim_to_noul_ratio,
)


def _routing() -> list[RoutingRecord]:
    return [
        RoutingRecord("剪辑这段视频", "media", "media_trim"),
        RoutingRecord("修复编译错误", "code", "code_fix"),
        RoutingRecord("打开网页搜索", "browser", "browser_open"),
        RoutingRecord("压缩音频", "media", "media_compress"),
    ]


def test_prompt_isomorphism() -> None:
    """训练样本的提示必须与推理提示同构（同一 build_prompt）。"""
    examples = build_tool_routing(_routing())
    example = examples[0]
    assert example.prompt == build_prompt(example.request)


def test_mnli_candidates_use_glue_order() -> None:
    """MNLI 候选直接用 GLUE names 顺序（同序天然一致，已核）。"""
    record = NliRecord("有一个人在跑步", "有人在户外", "entailment")
    example = build_nli_mnli([record])[0]
    assert example.request.options == ("entailment", "neutral", "contradiction")
    assert example.gold == "entailment"


def test_nli_score_levels_ordered() -> None:
    record = NliRecord("房间没有窗户", "屋里看不到外面", "neutral")
    example = build_nli_score([record])[0]
    assert example.request.options == ("矛盾/不支持", "中立", "蕴含/支持")
    assert example.gold == "中立"


def test_fact_noul_polarity() -> None:
    enough = FactRecord("地心是热的", "火山喷出岩浆，温度实测上千度", "supports")
    thin = FactRecord("他昨晚吃了面", "没有任何关于他饮食的记录", "not_enough")
    assert build_fact_evidence_noul([enough])[0].gold == "true"
    assert build_fact_evidence_noul([thin])[0].gold == "false"
    assert build_fact_check([enough])[0].gold == "支持"


def test_abstain_grounded_strict_pairing_and_dedup() -> None:
    """严格配对 + 中性指令不泄答案 + (指令,内容) 去重塌陷修复。"""
    pairs = [
        AbstainPair("地球绕太阳转", True),
        AbstainPair("地球绕太阳转", False),
    ] * 6  # 同一内容重复多次 -> 必须被去重塌缩
    examples = build_abstain_grounded(pairs)
    assert len(examples) == 2  # grounded/abstain 各一条，绝不膨胀
    grounded = next(e for e in examples if e.task == "grounded")
    abstain = next(e for e in examples if e.task == "abstain")
    assert grounded.gold == "true" and abstain.gold == "false"
    for example in examples:
        for marker in ("正确答案", "答案是", "gold"):
            assert marker not in example.request.question


def test_classification_filters_unknown_labels() -> None:
    records = [LabelRecord("订机票", "flight"), LabelRecord("乱写的", "bogus")]
    examples = build_classification(records, "intent", ["flight", "hotel"])
    assert len(examples) == 1 and examples[0].gold == "flight"


def test_trim_to_noul_ratio_hits_target() -> None:
    examples = [
        e
        for record in [NliRecord(f"前提{i}", f"假设{i}", "entailment") for i in range(80)]
        for e in build_nli_noul([record])
    ]
    examples += [
        e
        for record in [NliRecord(f"前提x{i}", f"假设x{i}", "contradiction") for i in range(20)]
        for e in build_nli_noul([record])
    ]
    trimmed = trim_to_noul_ratio(examples, seed=7)
    ratio = noul_true_ratio(trimmed)
    assert ratio is not None and abs(ratio - NOUL_TRUE_TARGET) <= 0.02


def test_dedupe_collapses_identical_prompts() -> None:
    record = NliRecord("同前提", "同假设", "neutral")
    examples = build_nli_mnli([record]) * 3
    assert len(dedupe(examples)) == 1


def test_assign_splits_and_contamination_guard() -> None:
    facts = [
        FactRecord(f"claim {i} 证据 value{i}", f"证据文本 value{i}", "supports")
        for i in range(30)
    ]
    examples = assign_splits(build_fact_check(facts) + build_fact_evidence_noul(facts), seed=3)
    assert_disjoint(examples)  # 同源不跨 split
    splits = {e.split for e in examples}
    assert splits <= {Split.TRAIN, Split.VAL, Split.EVAL}


def test_build_dataset_end_to_end() -> None:
    dataset = build_dataset(
        routing=_routing(),
        intents=[LabelRecord("订机票", "flight"), LabelRecord("订酒店", "hotel")],
        emotions=[LabelRecord("我很开心", "joy"), LabelRecord("我很难过", "sadness")],
        facts=[
            FactRecord("本地有火山", "岩浆温度实测超千度", "supports"),
            FactRecord("他吃了面", "没有任何相关记录", "not_enough"),
        ],
        nli=[
            NliRecord("有人在跑步", "有人在运动", "entailment"),
            NliRecord("屋里没有窗户", "看不到外面", "contradiction"),
        ],
        abstain_pairs=[AbstainPair("光速比声速快", True), AbstainPair("光速比声速快", False)],
        intent_labels=["flight", "hotel"],
        emotion_labels=["joy", "sadness"],
        seed=1,
    )
    manifest = dataset.manifest()
    total = manifest.train + manifest.val + manifest.eval
    assert total > 0
    assert manifest.noul_true_ratio is not None
    # Noul 均衡是数据侧硬指标：偏离 48.4% 超过 5 个点即失败。
    assert abs(manifest.noul_true_ratio - NOUL_TRUE_TARGET) <= 0.05
