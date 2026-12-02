"""决策数据管线：把公开数据集与项目自有样本转成统一决策样本。

设计稿要点（全部落实为本模块的机械规则）：

- 训练提示**必须**经 ``decision.schema.build_prompt`` 构造（训练/推理同构），
  禁止另写模板。
- MNLI 标签直接使用 GLUE label names 顺序做候选（同序天然一致，已核）；score
  任务用显式有序映射 ``矛盾/不支持 < 中立 < 蕴含/支持``。
- Noul 类任务必须做**均衡配额**：总体 true 占比收敛到约 48.4%（修复
  “恒答 false / 恒答 true”退化的数据侧条件）。
- ``abstain`` 与 ``grounded`` 严格配对：共用中性指令（不得把答案写进题干），
  按 (指令, 内容) 去重（修复“300 条只剩 12 条”的去重塌陷）。
- 切分：按提示哈希稳定分配，训练/验证/冻结评测同源不重叠（去污染）。
"""

from __future__ import annotations

import hashlib
import random
from collections import Counter
from dataclasses import dataclass, field
from enum import Enum
from typing import Optional, Sequence

from omnipilot.decision.schema import DecisionKind, DecisionRequest, build_prompt

#: Noul 总体 true 占比目标（设计稿定稿值：此前 66% 偏 true，修复后 48.4%）。
NOUL_TRUE_TARGET: float = 0.484
#: 设计稿定稿的规模目标（真实数据源就位后的产出校验线，不是硬编码样本）。
TARGET_TRAIN: int = 3640
TARGET_VAL: int = 191
TARGET_EVAL: int = 1080

#: MNLI GLUE 标签名顺序（与 HF datasets 的 int label 索引一致）。
MNLI_LABELS: tuple[str, ...] = ("entailment", "neutral", "contradiction")
#: Score 有序等级（矛盾 < 中立 < 蕴含；与 NLI_SCORE_ORDER 同序）。
NLI_SCORE_LEVELS: tuple[str, ...] = ("矛盾/不支持", "中立", "蕴含/支持")
NLI_SCORE_ORDER: dict[str, int] = {
    "contradiction": 0,
    "neutral": 1,
    "entailment": 2,
}
#: VitaminC 三类事实核验标签。
FACT_LABELS: tuple[str, ...] = ("支持", "反驳", "证据不足")
#: abstain/grounded 共用的中性指令（不得把答案写进题干——已修的真实缺陷）。
ABSTAIN_INSTRUCTIONS: tuple[str, ...] = (
    "判断以下陈述是否有依据支持。",
    "以下说法有没有依据？只判断依据是否成立。",
)


class Split(str, Enum):
    TRAIN = "train"
    VAL = "val"
    EVAL = "eval"


@dataclass(frozen=True)
class DecisionExample:
    """一条统一决策样本：请求 + gold + 溯源（用于去污染与审计）。"""

    task: str
    kind: DecisionKind
    request: DecisionRequest
    gold: str
    source_id: str
    split: Optional[Split] = None

    @property
    def prompt(self) -> str:
        """训练提示（与推理同构：直接来自 build_prompt）。"""
        return build_prompt(self.request)


# --------------------------------------------------------------------- 原料
@dataclass(frozen=True)
class RoutingRecord:
    """工具路由样本：query 命中 domain 域内的 tool。"""

    query: str
    domain: str
    tool: str


@dataclass(frozen=True)
class LabelRecord:
    """通用分类样本（意图/情感）：text -> label。"""

    text: str
    label: str


@dataclass(frozen=True)
class FactRecord:
    """事实核验样本：claim + evidence -> supports/refutes/not_enough。"""

    claim: str
    evidence: str
    label: str  # supports | refutes | not_enough


@dataclass(frozen=True)
class NliRecord:
    """NLI 样本：premise + hypothesis -> GLUE 标签名。"""

    premise: str
    hypothesis: str
    label: str  # entailment | neutral | contradiction


@dataclass(frozen=True)
class AbstainPair:
    """抗幻觉配对：同一 claim，有依据与无依据两种呈现。"""

    claim: str
    grounded: bool  # True=给出依据（gold true）；False=无依据（gold false）


# --------------------------------------------------------------------- 构建
def _source_id(*parts: str) -> str:
    return hashlib.sha1("\x1f".join(parts).encode("utf-8")).hexdigest()[:12]


def build_domain_routing(records: Sequence[RoutingRecord]) -> list[DecisionExample]:
    """任务族 routing_domain：query 属于哪个工具域（Choice）。"""
    domains = tuple(dict.fromkeys(r.domain for r in records))
    examples: list[DecisionExample] = []
    for record in records:
        request = DecisionRequest.choice(record.query, domains)
        examples.append(
            DecisionExample(
                task="routing_domain",
                kind=DecisionKind.CHOICE,
                request=request,
                gold=record.domain,
                source_id=_source_id("routing", record.query),
            )
        )
    return examples


def build_tool_routing(records: Sequence[RoutingRecord]) -> list[DecisionExample]:
    """任务族 routing_tool：域内选哪个工具（Choice，候选限定在该域）。"""
    by_domain: dict[str, tuple[str, ...]] = {}
    for record in records:
        by_domain.setdefault(record.domain, ())
        if record.tool not in by_domain[record.domain]:
            by_domain[record.domain] = by_domain[record.domain] + (record.tool,)
    examples: list[DecisionExample] = []
    for record in records:
        tools = by_domain[record.domain]
        if len(tools) < 2:
            continue
        request = DecisionRequest.choice(record.query, tools)
        examples.append(
            DecisionExample(
                task="routing_tool",
                kind=DecisionKind.CHOICE,
                request=request,
                gold=record.tool,
                source_id=_source_id("routing_tool", record.query),
            )
        )
    return examples


def build_classification(
    records: Sequence[LabelRecord],
    task: str,
    labels: Sequence[str],
) -> list[DecisionExample]:
    """通用分类（意图/情感）：固定候选集 + text -> label（Choice）。"""
    examples: list[DecisionExample] = []
    for record in records:
        if record.label not in labels:
            continue
        request = DecisionRequest.choice(record.text, tuple(labels))
        examples.append(
            DecisionExample(
                task=task,
                kind=DecisionKind.CHOICE,
                request=request,
                gold=record.label,
                source_id=_source_id(task, record.text),
            )
        )
    return examples


def build_fact_check(records: Sequence[FactRecord]) -> list[DecisionExample]:
    """任务族 fact_check：三分类 支持/反驳/证据不足（Choice）。"""
    label_map = {
        "supports": "支持",
        "refutes": "反驳",
        "not_enough": "证据不足",
    }
    examples: list[DecisionExample] = []
    for record in records:
        gold = label_map.get(record.label)
        if gold is None:
            continue
        question = f"陈述：{record.claim}\n证据：{record.evidence}\n该证据对陈述的立场是？"
        request = DecisionRequest.choice(question, FACT_LABELS)
        examples.append(
            DecisionExample(
                task="fact_check",
                kind=DecisionKind.CHOICE,
                request=request,
                gold=gold,
                source_id=_source_id("fact", record.claim),
            )
        )
    return examples


def build_fact_evidence_noul(records: Sequence[FactRecord]) -> list[DecisionExample]:
    """任务族 fact_evidence_noul：证据是否充分（Noul）。

    supports/refutes -> true（有立场依据）；not_enough -> false。
    """
    examples: list[DecisionExample] = []
    for record in records:
        gold = "false" if record.label == "not_enough" else "true"
        question = f"陈述：{record.claim}\n证据：{record.evidence}\n证据是否足以判定该陈述？"
        request = DecisionRequest.noul(question)
        examples.append(
            DecisionExample(
                task="fact_evidence_noul",
                kind=DecisionKind.NOUL,
                request=request,
                gold=gold,
                source_id=_source_id("fact_noul", record.claim),
            )
        )
    return examples


def build_nli_mnli(records: Sequence[NliRecord]) -> list[DecisionExample]:
    """任务族 nli_mnli：三分类（候选直接用 GLUE names 顺序，同序天然一致）。"""
    examples: list[DecisionExample] = []
    for record in records:
        if record.label not in MNLI_LABELS:
            continue
        question = f"前提：{record.premise}\n假设：{record.hypothesis}\n两者的关系是？"
        request = DecisionRequest.choice(question, MNLI_LABELS)
        examples.append(
            DecisionExample(
                task="nli_mnli",
                kind=DecisionKind.CHOICE,
                request=request,
                gold=record.label,
                source_id=_source_id("nli", record.premise, record.hypothesis),
            )
        )
    return examples


def build_nli_noul(records: Sequence[NliRecord]) -> list[DecisionExample]:
    """任务族 nli_noul：前提是否蕴含假设（Noul，随后做均衡配额）。"""
    examples: list[DecisionExample] = []
    for record in records:
        if record.label not in MNLI_LABELS:
            continue
        gold = "true" if record.label == "entailment" else "false"
        question = f"前提：{record.premise}\n假设：{record.hypothesis}\n前提是否支持假设？"
        request = DecisionRequest.noul(question)
        examples.append(
            DecisionExample(
                task="nli_noul",
                kind=DecisionKind.NOUL,
                request=request,
                gold=gold,
                source_id=_source_id("nli_noul", record.premise, record.hypothesis),
            )
        )
    return examples


def build_nli_score(records: Sequence[NliRecord]) -> list[DecisionExample]:
    """任务族 nli_score：有序支持程度（Score，argmax 等级判分）。"""
    examples: list[DecisionExample] = []
    for record in records:
        order = NLI_SCORE_ORDER.get(record.label)
        if order is None:
            continue
        question = f"前提：{record.premise}\n假设：{record.hypothesis}\n前提对假设的支持程度？"
        request = DecisionRequest.score(question, NLI_SCORE_LEVELS)
        examples.append(
            DecisionExample(
                task="nli_score",
                kind=DecisionKind.SCORE,
                request=request,
                gold=NLI_SCORE_LEVELS[order],
                source_id=_source_id("nli_score", record.premise, record.hypothesis),
            )
        )
    return examples


def build_abstain_grounded(pairs: Sequence[AbstainPair]) -> list[DecisionExample]:
    """任务族 abstain / grounded：抗幻觉 Noul（严格配对 + 去重塌陷修复）。

    - 两族共用同一中性指令（轮换，不携带答案信号）；
    - 同一 (指令, 内容) 只保留一条 -> 修复“模板只有 12 个、去重后只剩 12 条”；
    - grounded=True -> gold true（附依据）；False -> gold false（同一 claim
      但不给依据，形成严格配对）。
    """
    examples: list[DecisionExample] = []
    seen: set[tuple[str, str]] = set()
    for index, pair in enumerate(pairs):
        instruction = ABSTAIN_INSTRUCTIONS[index % len(ABSTAIN_INSTRUCTIONS)]
        if pair.grounded:
            question = f"{instruction}\n陈述：{pair.claim}\n依据：见所附证据。"
            gold = "true"
        else:
            question = f"{instruction}\n陈述：{pair.claim}\n依据：无。"
            gold = "false"
        key = (instruction, question)
        if key in seen:
            continue
        seen.add(key)
        request = DecisionRequest.noul(question)
        task = "grounded" if pair.grounded else "abstain"
        examples.append(
            DecisionExample(
                task=task,
                kind=DecisionKind.NOUL,
                request=request,
                gold=gold,
                source_id=_source_id("abstain", pair.claim, str(pair.grounded)),
            )
        )
    return examples


# --------------------------------------------------------------------- 配额
def noul_true_ratio(examples: Sequence[DecisionExample]) -> Optional[float]:
    """Noul 样本里 gold=true 的占比；无样本返回 None。"""
    noul = [e for e in examples if e.kind is DecisionKind.NOUL]
    if not noul:
        return None
    true_n = sum(1 for e in noul if e.gold == "true")
    return true_n / len(noul)


def trim_to_noul_ratio(
    examples: Sequence[DecisionExample],
    target: float = NOUL_TRUE_TARGET,
    seed: int = 0,
) -> list[DecisionExample]:
    """把 Noul 总体 true 占比收敛到 target：确定性地降采样多数类。

    只删样本、绝不改标签（不伪造数据）；choice/score 样本原样保留。
    """
    rng = random.Random(seed)
    noul = [e for e in examples if e.kind is DecisionKind.NOUL]
    rest = [e for e in examples if e.kind is not DecisionKind.NOUL]
    true_items = [e for e in noul if e.gold == "true"]
    false_items = [e for e in noul if e.gold == "false"]
    if not true_items or not false_items:
        # 单类无法配平：宁可不配平也不伪造少数类样本，原样返回。
        return list(examples)
    # 目标：true_n / total = target -> true_n = target * total。
    # 固定少数类不动，按 target 反解多数类配额。
    if len(true_items) <= len(false_items):
        keep_true = len(true_items)
        keep_false = min(len(false_items), round(keep_true * (1 - target) / target))
        false_kept = false_items
        true_kept = true_items
    else:
        keep_false = len(false_items)
        keep_true = min(len(true_items), round(keep_false * target / (1 - target)))
        true_kept = true_items
        false_kept = false_items
    if keep_true < len(true_kept):
        true_kept = rng.sample(true_kept, keep_true)
    if keep_false < len(false_kept):
        false_kept = rng.sample(false_kept, keep_false)
    return rest + true_kept + false_kept


def dedupe(examples: Sequence[DecisionExample]) -> list[DecisionExample]:
    """按提示哈希去重（保留首条）——修复 abstain 去重塌陷问题的通用兜底。"""
    seen: set[str] = set()
    out: list[DecisionExample] = []
    for example in examples:
        key = hashlib.sha1(example.prompt.encode("utf-8")).hexdigest()
        if key in seen:
            continue
        seen.add(key)
        out.append(example)
    return out


def assign_splits(
    examples: Sequence[DecisionExample],
    eval_ratio: float = 0.2,
    val_ratio: float = 0.05,
    seed: int = 0,
) -> list[DecisionExample]:
    """按 (source_id, prompt) 哈希稳定切分；同源必进同一 split（去污染）。"""
    group_hashes: dict[str, list[float]] = {}
    for example in examples:
        group_hashes.setdefault(example.source_id, [])
    ordered = sorted(group_hashes)
    rng = random.Random(seed)
    assigned: dict[str, Split] = {}
    for index, source_id in enumerate(ordered):
        roll = rng.random()
        if roll < eval_ratio:
            assigned[source_id] = Split.EVAL
        elif roll < eval_ratio + val_ratio:
            assigned[source_id] = Split.VAL
        else:
            assigned[source_id] = Split.TRAIN
    return [
        DecisionExample(
            task=e.task,
            kind=e.kind,
            request=e.request,
            gold=e.gold,
            source_id=e.source_id,
            split=assigned[e.source_id],
        )
        for e in examples
    ]


def assert_disjoint(examples: Sequence[DecisionExample]) -> None:
    """去污染守卫：同一 prompt 不得跨 split 出现；违反直接抛错。"""
    seen: dict[str, Split] = {}
    for example in examples:
        key = hashlib.sha1(example.prompt.encode("utf-8")).hexdigest()
        owner = seen.setdefault(key, example.split)  # type: ignore[arg-type]
        if owner is not example.split:
            raise ValueError(f"污染：同一样本出现在 {owner} 与 {example.split}")


# --------------------------------------------------------------------- 出口
@dataclass(frozen=True)
class DatasetManifest:
    """数据集审计信息：规模、任务分布、Noul 均衡度。"""

    train: int
    val: int
    eval: int
    task_counts: dict[str, int] = field(default_factory=dict)
    noul_true_ratio: Optional[float] = None

    def meets_targets(self) -> bool:
        return (
            self.train >= TARGET_TRAIN
            and self.eval >= TARGET_EVAL
            and self.val >= 1
            and self.noul_true_ratio is not None
            and abs(self.noul_true_ratio - NOUL_TRUE_TARGET) <= 0.05
        )


@dataclass
class DecisionDataset:
    """构建完成的决策数据集（split 已分配、已去重、已过均衡配额）。"""

    examples: list[DecisionExample]

    def by_split(self, split: Split) -> list[DecisionExample]:
        return [e for e in self.examples if e.split is split]

    def manifest(self) -> DatasetManifest:
        train = self.by_split(Split.TRAIN)
        task_counts = Counter(e.task for e in train)
        return DatasetManifest(
            train=len(train),
            val=len(self.by_split(Split.VAL)),
            eval=len(self.by_split(Split.EVAL)),
            task_counts=dict(sorted(task_counts.items())),
            noul_true_ratio=noul_true_ratio(train),
        )

    def build(self) -> "DecisionDataset":
        assert_disjoint(self.examples)
        return self


def build_dataset(
    routing: Sequence[RoutingRecord] = (),
    intents: Sequence[LabelRecord] = (),
    emotions: Sequence[LabelRecord] = (),
    facts: Sequence[FactRecord] = (),
    nli: Sequence[NliRecord] = (),
    abstain_pairs: Sequence[AbstainPair] = (),
    intent_labels: Sequence[str] = (),
    emotion_labels: Sequence[str] = (),
    seed: int = 0,
    balance_noul: bool = True,
) -> DecisionDataset:
    """一条龙：各任务族 -> 去重 -> Noul 均衡配额 -> 切分 -> 去污染守卫。"""
    examples: list[DecisionExample] = []
    examples += build_domain_routing(routing)
    examples += build_tool_routing(routing)
    if intent_labels:
        examples += build_classification(intents, "intent", intent_labels)
    if emotion_labels:
        examples += build_classification(emotions, "emotion", emotion_labels)
    examples += build_fact_check(facts)
    examples += build_fact_evidence_noul(facts)
    examples += build_nli_mnli(nli)
    examples += build_nli_noul(nli)
    examples += build_nli_score(nli)
    examples += build_abstain_grounded(abstain_pairs)
    examples = dedupe(examples)
    if balance_noul:
        examples = trim_to_noul_ratio(examples, seed=seed)
    dataset = DecisionDataset(examples=assign_splits(examples, seed=seed))
    dataset.build()
    return dataset


# ----------------------------------------------------------------- 数据源
def load_mnli_records(split: str, limit: int = 0) -> list[NliRecord]:
    """从 HF ``nyu-mll/glue`` (mnli) 拉样本；datasets 不可用时给出可执行指引。"""
    try:
        from datasets import load_dataset
    except ImportError as error:
        raise RuntimeError(
            "需要 datasets 库（训练 venv）：pip install datasets"
        ) from error
    rows = load_dataset("nyu-mll/glue", "mnli", split=split)
    records: list[NliRecord] = []
    for row in rows:
        records.append(
            NliRecord(
                premise=str(row["premise"]),
                hypothesis=str(row["hypothesis"]),
                label=MNLI_LABELS[int(row["label"])],
            )
        )
        if limit and len(records) >= limit:
            break
    return records
