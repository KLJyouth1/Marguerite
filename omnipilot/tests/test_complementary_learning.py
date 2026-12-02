"""互补学习三件套单测：快层闸门 / 慢层回放 / 主动求知。"""

from pathlib import Path

from omnipilot.decision.active import ActiveInquirer
from omnipilot.decision.external_search import SearchResult
from omnipilot.decision.schema import (
    DecisionKind,
    DecisionRequest,
    DecisionResponse,
)
from omnipilot.knowledge.store import (
    MIN_CONTENT_CHARS,
    KnowledgeGateError,
    KnowledgeStore,
)
from omnipilot.train.online import (
    MIN_NEW_SAMPLES,
    Lesson,
    OnlineTrainer,
)


# --------------------------------------------------------------------- 快层
def test_gate_rejects_missing_source() -> None:
    store = KnowledgeStore()
    try:
        store.add("OpenSquilla 的决策模型返回候选概率分布，用于工具路由。", "")
    except KnowledgeGateError as error:
        assert "无出处" in error.reason
        return
    raise AssertionError("无出处必须被拒")


def test_gate_rejects_short_content() -> None:
    store = KnowledgeStore()
    try:
        store.add("太短了", "出处：某文档")
    except KnowledgeGateError as error:
        assert "过短" in error.reason
        return
    raise AssertionError("短内容必须被拒")
    assert MIN_CONTENT_CHARS >= 20


def test_gate_rejects_unbacked_numbers() -> None:
    store = KnowledgeStore()
    try:
        store.add(
            "评测集共 1080 条，其中路由样本 300 条。",
            "出处：评测报告（正文只提到 1080，未提另一个数字）",
        )
    except KnowledgeGateError as error:
        assert "数值无证据" in error.reason
        return
    raise AssertionError("数值无证据必须被拒")


def test_add_search_revoke_roundtrip() -> None:
    store = KnowledgeStore()
    entry = store.add(
        "评测集共 1080 条，覆盖 10 个任务族。",
        "出处：评测报告 1080 条冻结评测集说明",
        tags=("评测",),
    )
    assert len(store) == 1
    hits = store.search("评测 1080")
    assert hits and hits[0].id == entry.id
    assert store.revoke(entry.id) is True
    assert store.search("评测 1080") == []
    assert len(store) == 0
    # dump/load 往返保留撤销状态（可审计）。
    restored = KnowledgeStore.load(store.dump())
    assert restored.get(entry.id) is not None and restored.get(entry.id).revoked  # type: ignore[union-attr]


def test_add_is_idempotent_for_same_content_source() -> None:
    store = KnowledgeStore()
    text = "这条内容写得很长，绝对能够通过最短长度闸门。"
    first = store.add(text, "出处：文档一")
    second = store.add(text, "出处：文档一")
    assert first.id == second.id and len(store) == 1


# --------------------------------------------------------------------- 慢层
def _fake_runner(base: Path):
    def run(job) -> Path:
        out = base / job.output_version
        out.mkdir(parents=True, exist_ok=True)
        return out

    return run


def test_online_refuses_without_replay() -> None:
    """回放不足必须拒绝更新（防灾难性遗忘的硬闸门）。"""
    trainer = OnlineTrainer(Path("unused"), _fake_runner(Path("unused")))
    lessons = [
        Lesson(prompt=f"p{i}", response="r", quality=0.9) for i in range(MIN_NEW_SAMPLES + 2)
    ]
    assert trainer.learn(lessons) is None  # 缓冲为空，无回放 -> 不动权重


def test_online_produces_version_and_mandatory_replay() -> None:
    import tempfile

    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        trainer = OnlineTrainer(root, _fake_runner(root))
        history = [
            Lesson(prompt=f"old{i}", response="r", quality=0.95) for i in range(12)
        ]
        trainer.observe(history)
        fresh = [
            Lesson(prompt=f"new{i}", response="r", quality=0.9) for i in range(MIN_NEW_SAMPLES)
        ]
        update = trainer.learn(fresh, seed=5)
        assert update is not None
        assert update.version == "v1"
        assert update.replay_count >= 1  # 回放强制混入
        assert update.adapter_dir.name == "v1"
        assert trainer.active_version() == "v1"
        assert trainer.replay_size == 20  # 历史 12 + 本轮成功 8


def test_online_refuses_low_quality_lessons() -> None:
    import tempfile

    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        trainer = OnlineTrainer(root, _fake_runner(root))
        trainer.observe([Lesson(prompt="old", response="r", quality=0.95)] * 12)
        weak = [Lesson(prompt=f"w{i}", response="r", quality=0.5) for i in range(20)]
        assert trainer.learn(weak) is None  # 失败经验不配进权重


def test_rollback_restores_previous_version() -> None:
    import tempfile

    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        trainer = OnlineTrainer(root, _fake_runner(root))
        trainer.observe([Lesson(prompt="old", response="r", quality=0.95)] * 12)
        first = trainer.learn(
            [Lesson(prompt=f"n{i}", response="r", quality=0.9) for i in range(8)], seed=1
        )
        assert first is not None and first.version == "v1"
        trainer.learn(
            [Lesson(prompt=f"m{i}", response="r", quality=0.9) for i in range(8)], seed=2
        )
        assert trainer.active_version() == "v2"
        rolled = trainer.rollback("v1")
        assert rolled.rolled_back_from == "v2"
        assert trainer.active_version() == "v1"


# --------------------------------------------------------------------- 主动求知
class _ScriptedEngine:
    """脚本化决策引擎：按调用序返回预设结果。"""

    def __init__(self, responses: list[DecisionResponse | None]) -> None:
        self._responses = list(responses)

    def decide(self, request: DecisionRequest) -> DecisionResponse | None:
        return self._responses.pop(0) if self._responses else None


def _weak() -> DecisionResponse:
    return DecisionResponse(
        kind=DecisionKind.NOUL, letter="B", value="false", letter_ok=True, confidence=0.3
    )


def _strong() -> DecisionResponse:
    return DecisionResponse(
        kind=DecisionKind.NOUL, letter="A", value="true", letter_ok=True, confidence=0.95
    )


def test_active_trusted_engine_short_circuits() -> None:
    store = KnowledgeStore()
    engine = _ScriptedEngine([_strong()])
    outcome = ActiveInquirer(engine, store).resolve(DecisionRequest.noul("这条说法有依据吗？"))
    assert outcome.resolved and outcome.steps[0] == "engine:直接可信"


def test_active_memory_hit_then_reanswer() -> None:
    store = KnowledgeStore()
    store.add("决策引擎在置信度低于阈值时必须触发主动求知回路。", "出处：架构设计说明")
    engine = _ScriptedEngine([_weak(), _strong()])
    outcome = ActiveInquirer(engine, store).resolve(
        DecisionRequest.noul("主动求知回路在什么条件下触发？")
    )
    assert outcome.resolved
    assert any(step.startswith("memory:命中") for step in outcome.steps)


def test_active_search_verify_store_reanswer() -> None:
    store = KnowledgeStore()

    def search(query: str) -> list[SearchResult]:
        return [
            SearchResult(
                content="主动求知回路在置信度不足时先查记忆再上网检索。",
                source="出处：设计稿互补学习章节（含置信度不足描述）",
            )
        ]

    engine = _ScriptedEngine([_weak(), _strong()])
    outcome = ActiveInquirer(
        engine, store, search_fn=search
    ).resolve(DecisionRequest.noul("决策置信度不足时应该怎么做？"))
    assert outcome.resolved and outcome.stored_entry_ids
    assert any(step.startswith("search:取得") for step in outcome.steps)


def test_active_gated_content_never_enters_memory() -> None:
    """检索到无出处内容：闸门拒绝入库，回路诚实返回未解决。"""
    store = KnowledgeStore()

    def search(query: str) -> list[SearchResult]:
        return [SearchResult(content="凭空杜撰、没有出处的内容", source="")]

    engine = _ScriptedEngine([_weak(), None])
    outcome = ActiveInquirer(
        engine, store, search_fn=search
    ).resolve(DecisionRequest.noul("这条说法有依据吗？"))
    assert not outcome.resolved
    assert outcome.stored_entry_ids == ()
    assert len(store) == 0
    assert any(step.startswith("gate:拒绝入库") for step in outcome.steps)


def test_active_honest_failure_when_nothing_helps() -> None:
    store = KnowledgeStore()
    engine = _ScriptedEngine([None, None])
    outcome = ActiveInquirer(engine, store).resolve(DecisionRequest.noul("完全未知的问题？"))
    assert not outcome.resolved and outcome.response is None
