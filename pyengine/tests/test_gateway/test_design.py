"""设计稿画布后端用例：op 日志 / 并发收敛 / 文本字符级 CRDT / 智能体生命周期 / 导出。

全部离线，直接打 `DesignStore`（与 HTTP 层同一套方法），外加一个 TestClient 用例
证明路由真的挂上去了。重点断言三件事：

1. **不后写覆盖**：两个 actor 同时改同一节点的不同字段，两条 op 都在日志里；
2. **收敛**：同一批 op 用不同投递顺序（含逆序）回放，materialize 出的文档逐字段相等；
3. **文本不丢字**：两人往同一文本块插字符，两段都保留且顺序一致；A 撤销不抹掉 B 的字。
"""

from __future__ import annotations

import random
import threading

import pytest

from opensquilla.gateway.design import (
    DesignStore,
    DesignValidationError,
    build_agent_ops,
    materialize_layers,
    materialize_text,
    materialize_tokens,
    order_after,
)


@pytest.fixture()
def store(tmp_path) -> DesignStore:
    return DesignStore(root=tmp_path / "design")


@pytest.fixture()
def doc(store: DesignStore):
    return store.create("测试稿", seed=False)


def _ins_layer(store: DesignStore, doc_id: str, lid: str, **overrides):
    layer = {
        "id": lid,
        "parent": "artboard:main",
        "order": store.next_order(doc_id),
        "name": lid,
        "kind": "rect",
        "x": 0,
        "y": 0,
        "width": 100,
        "height": 100,
        "visible": True,
        "locked": False,
        "opacity": 1,
        "rotation": 0,
        "radius": 0,
        "fill": "accent",
    }
    layer.update(overrides)
    return {"k": "ins", "layer": layer}


def _materialize(store: DesignStore, doc_id: str, ops=None) -> dict:
    """按给定顺序回放 op，得到图层表（与客户端 crdt.ts 的 materialize 同义）。"""
    return materialize_layers(store, doc_id, ops)


# --------------------------------------------------------------------------- #
# 文档 / 存盘 / 版本
# --------------------------------------------------------------------------- #
def test_create_document_seeds_artboard_and_layers(store: DesignStore):
    meta = store.create("一版首页")
    ops = store.read_ops(meta["id"])
    kinds = [op["k"] for op in ops]
    assert meta["schemaVersion"] == 1
    assert ops and kinds[0] == "ab"
    assert kinds.count("ins") == 6
    assert kinds.count("tins") == 3  # 标题 + 副标题 + 卡片正文
    text, ids = materialize_text(store, meta["id"], "L001")
    assert text == "Marguerite"
    assert len(ids) == len(text)


def test_ops_are_persisted_and_reloaded(store: DesignStore, doc):
    store.append_ops(doc["id"], [_ins_layer(store, doc["id"], "L1")], actor="human:anna")
    reopened = DesignStore(root=store.root)
    assert len(reopened.read_ops(doc["id"])) == 1
    assert reopened.load_meta(doc["id"])["rev"] == 1


def test_duplicate_op_ids_are_ignored_not_duplicated(store: DesignStore, doc):
    op = _ins_layer(store, doc["id"], "L1")
    op["id"] = "human:anna:1"
    first, rev1 = store.append_ops(doc["id"], [op], actor="human:anna")
    second, rev2 = store.append_ops(doc["id"], [op], actor="human:anna")
    assert len(first) == 1
    assert second == []
    assert rev1 == rev2 == 1


def test_invalid_op_rejects_whole_batch(store: DesignStore, doc):
    good = _ins_layer(store, doc["id"], "L1")
    bad = {"k": "set", "lid": "L1", "path": "text", "value": "整段覆盖"}
    with pytest.raises(DesignValidationError) as exc:
        store.append_ops(doc["id"], [good, bad], actor="human:anna")
    assert "tins/tdel" in str(exc.value)
    assert store.read_ops(doc["id"]) == []  # 不做部分写入


def test_versions_are_op_checkpoints(store: DesignStore, doc):
    store.append_ops(doc["id"], [_ins_layer(store, doc["id"], "L1")], actor="human:anna")
    v1 = store.create_version(doc["id"], "第一版", "anna")
    store.append_ops(doc["id"], [_ins_layer(store, doc["id"], "L2")], actor="human:anna")
    v2 = store.create_version(doc["id"], "第二版", "anna")
    assert v1["opCount"] == 1 and v2["opCount"] == 2
    assert len(store.version_ops(doc["id"], v1["rev"])) == 1
    assert len(store.version_ops(doc["id"], v2["rev"])) == 2
    assert [v["rev"] for v in store.list_versions(doc["id"])] == [v2["rev"], v1["rev"]]


def test_token_export_merges_defaults_and_last_writer(store: DesignStore, doc):
    store.append_ops(
        doc["id"],
        [
            {"k": "tok", "path": "color.accent", "value": "warn", "actor": "human:anna"},
            {"k": "tok", "path": "space.lg", "value": 28, "actor": "human:bob"},
        ],
        actor="human:anna",
    )
    tokens = materialize_tokens(store, doc["id"])
    assert tokens["color"]["accent"] == "warn"
    assert tokens["space"]["lg"] == 28
    assert tokens["fontSize"]["md"] == 16  # 默认值仍在


# --------------------------------------------------------------------------- #
# 并发：不覆盖 + 收敛
# --------------------------------------------------------------------------- #
def test_concurrent_field_edits_both_survive(store: DesignStore, doc):
    """A 改 fill、B 改 x：两条 op 都留下，没有"后写覆盖"。"""
    store.append_ops(doc["id"], [_ins_layer(store, doc["id"], "L1")], actor="human:anna")
    store.append_ops(
        doc["id"], [{"k": "set", "lid": "L1", "path": "fill", "value": "ok", "actor": "human:anna"}],
        actor="human:anna",
    )
    store.append_ops(
        doc["id"], [{"k": "set", "lid": "L1", "path": "x", "value": 240, "actor": "human:bob"}],
        actor="human:bob",
    )
    layers = _materialize(store, doc["id"])
    assert layers["L1"]["fill"] == "ok"
    assert layers["L1"]["x"] == 240
    assert len(store.read_ops(doc["id"])) == 3


def test_same_field_concurrent_write_converges_to_one_winner(store: DesignStore, doc):
    store.append_ops(doc["id"], [_ins_layer(store, doc["id"], "L1")], actor="human:anna")
    store.append_ops(
        doc["id"], [{"k": "set", "lid": "L1", "path": "x", "value": 10, "actor": "human:anna"}],
        actor="human:anna",
    )
    store.append_ops(
        doc["id"], [{"k": "set", "lid": "L1", "path": "x", "value": 20, "actor": "human:bob"}],
        actor="human:bob",
    )
    # 两条 op 都在（都保留），但字段只有一个值：clock 大的赢，且与投递顺序无关。
    ops = store.read_ops(doc["id"])
    assert len(ops) == 3
    forward = _materialize(store, doc["id"], ops)
    backward = _materialize(store, doc["id"], list(reversed(ops)))
    assert forward["L1"]["x"] == backward["L1"]["x"] == 20


def test_replay_in_any_order_converges(store: DesignStore, doc):
    """随机乱序回放同一批 op，materialize 结果必须一致（CRDT 收敛判据）。"""
    ops = [_ins_layer(store, doc["id"], "L1")]
    store.append_ops(doc["id"], ops, actor="human:anna")
    store.append_ops(
        doc["id"],
        [
            {"k": "set", "lid": "L1", "path": "fill", "value": "ok", "actor": "human:anna"},
            {"k": "set", "lid": "L1", "path": "fill", "value": "warn", "actor": "agent:atlas"},
            {"k": "set", "lid": "L1", "path": "radius", "value": 12, "actor": "human:bob"},
            {"k": "set", "lid": "L1", "path": "opacity", "value": 0.5, "actor": "agent:atlas"},
        ],
        actor="human:anna",
    )
    all_ops = store.read_ops(doc["id"])
    baseline = _materialize(store, doc["id"], all_ops)
    for seed in range(12):
        shuffled = list(all_ops)
        random.Random(seed).shuffle(shuffled)
        result = _materialize(store, doc["id"], shuffled)
        assert result["L1"]["fill"] == baseline["L1"]["fill"]
        assert result["L1"]["radius"] == baseline["L1"]["radius"]
        assert result["L1"]["opacity"] == baseline["L1"]["opacity"]


# --------------------------------------------------------------------------- #
# 文本：字符级 RGA
# --------------------------------------------------------------------------- #
def test_concurrent_text_inserts_both_survive_and_converge(store: DesignStore, doc):
    """两人同时往同一文本块插字：两段都保留，顺序在两种回放次序下一致。"""
    store.append_ops(
        doc["id"],
        [_ins_layer(store, doc["id"], "L1", kind="text")],
        actor="human:anna",
    )
    store.append_ops(
        doc["id"],
        [
            {
                "k": "tins",
                "lid": "L1",
                "after": None,
                "ids": ["base:1", "base:2"],
                "chars": ["A", "B"],
                "actor": "human:anna",
            }
        ],
        actor="human:anna",
    )
    # 两人都插在 "B" 之后（同一前驱）——正是 LWW 会吃掉一边的场景。
    store.append_ops(
        doc["id"],
        [
            {
                "k": "tins",
                "lid": "L1",
                "after": "base:2",
                "ids": ["anna:10", "anna:11"],
                "chars": ["X", "Y"],
                "actor": "human:anna",
            }
        ],
        actor="human:anna",
    )
    store.append_ops(
        doc["id"],
        [
            {
                "k": "tins",
                "lid": "L1",
                "after": "base:2",
                "ids": ["bob:10", "bob:11"],
                "chars": ["M", "N"],
                "actor": "human:bob",
            }
        ],
        actor="human:bob",
    )
    text, ids = materialize_text(store, doc["id"], "L1")
    assert set("ABXYMN") == set(text)
    assert len(text) == 6
    assert "XY" in text and "MN" in text
    # 反向回放（模拟另一个副本按相反顺序收到 op）必须得到同一串。
    forward_ops = store.read_ops(doc["id"])
    store2 = DesignStore(root=store.root.parent / "mirror")
    mirror_meta = store2.create("镜像", seed=False)
    mirror_id = mirror_meta["id"]
    for op in reversed(forward_ops):
        # replay=True：保留原 clock/id，否则"重排后再分配 clock"测的是另一件事。
        store2.append_ops(mirror_id, [op], actor=op["actor"], replay=True)
    mirror_text, mirror_ids = materialize_text(store2, mirror_id, "L1")
    assert mirror_text == text
    assert mirror_ids == ids


def test_agent_insert_text_command_keeps_both_agents_characters(store: DesignStore, doc):
    """`insertText` 是字符级插入：两个智能体同时往同一文字块打字，两段都保留。

    与 `setText` 的区别必须说清：`setText` 是整段替换命令，后执行者按新文本 diff，
    语义上就是命令级覆盖；验证"并发不丢字"要用 insertText（RGA）。
    """
    store.append_ops(doc["id"], [_ins_layer(store, doc["id"], "L1", kind="text")], actor="human:anna")
    store.append_ops(
        doc["id"],
        [{"k": "tins", "lid": "L1", "after": None, "ids": ["base:1", "base:2"], "chars": ["A", "B"]}],
        actor="human:anna",
    )
    # 两个智能体基于**同一个**基础文本各自算 op（真实并发：先算后写）。
    atlas_ops, atlas_presence = build_agent_ops(
        store, doc["id"], "agent:atlas", {"op": "insertText", "layerId": "L1", "at": 0, "text": "XY"}
    )
    vega_ops, _ = build_agent_ops(
        store, doc["id"], "agent:vega", {"op": "insertText", "layerId": "L1", "at": 2, "text": "MN"}
    )
    assert atlas_ops[0]["after"] is None
    assert vega_ops[0]["after"] == "base:2"
    assert atlas_presence["editing"] == {"lid": "L1", "path": "text"}

    store.append_ops(doc["id"], atlas_ops, actor="agent:atlas")
    store.append_ops(doc["id"], vega_ops, actor="agent:vega")
    text, ids = materialize_text(store, doc["id"], "L1")
    assert "AB" in text and "XY" in text and "MN" in text
    assert len(text) == 6

    # 反向回放收敛：另一个副本按相反顺序收到同样的 op，文本与字符 id 完全一致。
    forward = store.read_ops(doc["id"])
    store2 = DesignStore(root=store.root.parent / "mirror-insert")
    mirror_id = store2.create("镜像", seed=False)["id"]
    for op in reversed(forward):
        store2.append_ops(mirror_id, [op], actor=op["actor"], replay=True)
    mirror_text, mirror_ids = materialize_text(store2, mirror_id, "L1")
    assert mirror_text == text
    assert mirror_ids == ids


def test_text_undo_does_not_erase_other_actor(store: DesignStore, doc):
    """A 撤销自己的插入，不能抹掉 B 之后插的字（B 的字符挂在 A 的墓碑后面）。"""
    store.append_ops(doc["id"], [_ins_layer(store, doc["id"], "L1", kind="text")], actor="human:anna")
    store.append_ops(
        doc["id"],
        [
            {
                "k": "tins",
                "lid": "L1",
                "after": None,
                "ids": ["anna:1", "anna:2", "anna:3"],
                "chars": ["A", "A", "A"],
                "actor": "human:anna",
            }
        ],
        actor="human:anna",
    )
    store.append_ops(
        doc["id"],
        [
            {
                "k": "tins",
                "lid": "L1",
                "after": "anna:3",
                "ids": ["bob:1", "bob:2", "bob:3"],
                "chars": ["B", "B", "B"],
                "actor": "human:bob",
            }
        ],
        actor="human:bob",
    )
    assert materialize_text(store, doc["id"], "L1")[0] == "AAABBB"
    # A 撤销：只 tombstone 自己的三个字符。
    store.append_ops(
        doc["id"],
        [{"k": "tdel", "lid": "L1", "ids": ["anna:1", "anna:2", "anna:3"], "deleted": True, "actor": "human:anna"}],
        actor="human:anna",
    )
    text, ids = materialize_text(store, doc["id"], "L1")
    assert text == "BBB"
    assert ids == ["bob:1", "bob:2", "bob:3"]
    # 再撤销删除（重做）：A 的字回来，且仍在 B 前面。
    store.append_ops(
        doc["id"],
        [{"k": "tdel", "lid": "L1", "ids": ["anna:1", "anna:2", "anna:3"], "deleted": False, "actor": "human:anna"}],
        actor="human:anna",
    )
    assert materialize_text(store, doc["id"], "L1")[0] == "AAABBB"


def test_agent_set_text_is_minimal_diff(store: DesignStore, doc):
    """智能体整段替换 → 前后缀 diff，不动未变的字符（别人的并发插入才留得住）。"""
    store.append_ops(doc["id"], [_ins_layer(store, doc["id"], "L1", kind="text")], actor="human:anna")
    store.append_ops(
        doc["id"],
        [
            {
                "k": "tins",
                "lid": "L1",
                "after": None,
                "ids": ["base:1", "base:2", "base:3", "base:4"],
                "chars": list("Test"),
                "actor": "human:anna",
            }
        ],
        actor="human:anna",
    )
    ops, presence = build_agent_ops(
        store, doc["id"], "agent:atlas", {"op": "setText", "layerId": "L1", "text": "Text"}
    )
    assert presence is not None
    removed = [op for op in ops if op["k"] == "tdel"]
    inserted = [op for op in ops if op["k"] == "tins"]
    assert removed and removed[0]["ids"] == ["base:3"]  # 只删中间的 s
    assert inserted and inserted[0]["chars"] == ["x"]  # 只插一个 x
    store.append_ops(doc["id"], ops, actor="agent:atlas")
    assert materialize_text(store, doc["id"], "L1")[0] == "Text"


def test_text_is_materialized_into_layer(store: DesignStore, doc):
    store.append_ops(doc["id"], [_ins_layer(store, doc["id"], "L1", kind="text")], actor="human:anna")
    store.append_ops(
        doc["id"],
        [{"k": "tins", "lid": "L1", "after": None, "ids": ["a:1"], "chars": ["字"], "actor": "human:anna"}],
        actor="human:anna",
    )
    from opensquilla.gateway.design import _materialize_layer

    layer = _materialize_layer(store, doc["id"], "L1")
    assert layer is not None and layer["text"] == "字"


# --------------------------------------------------------------------------- #
# 智能体生命周期：暂停后真的拒收
# --------------------------------------------------------------------------- #
def test_paused_agent_ops_are_rejected(store: DesignStore, doc):
    store.register_actor(doc["id"], {"id": "agent:atlas", "kind": "agent", "label": "Atlas"})
    store.set_lifecycle(doc["id"], "agent:atlas", "pause", "human:anna")
    with pytest.raises(DesignValidationError) as exc:
        store.append_ops(
            doc["id"],
            [{"k": "set", "lid": "L1", "path": "x", "value": 1, "actor": "agent:atlas"}],
            actor="agent:atlas",
        )
    assert "paused" in str(exc.value)
    assert store.read_ops(doc["id"]) == []
    # 恢复后可以继续写。
    store.set_lifecycle(doc["id"], "agent:atlas", "resume", "human:anna")
    accepted, _ = store.append_ops(
        doc["id"],
        [_ins_layer(store, doc["id"], "L1")],
        actor="agent:atlas",
    )
    assert len(accepted) == 1


def test_terminated_agent_cannot_write_again(store: DesignStore, doc):
    store.register_actor(doc["id"], {"id": "agent:vega", "kind": "agent"})
    store.set_lifecycle(doc["id"], "agent:vega", "terminate", "human:anna")
    with pytest.raises(DesignValidationError):
        store.append_ops(
            doc["id"],
            [_ins_layer(store, doc["id"], "L9")],
            actor="agent:vega",
        )


def test_human_actors_cannot_be_paused(store: DesignStore, doc):
    store.register_actor(doc["id"], {"id": "human:bob", "kind": "human"})
    with pytest.raises(DesignValidationError):
        store.set_lifecycle(doc["id"], "human:bob", "pause", "human:anna")


def test_agent_actor_registration_keeps_status(store: DesignStore, doc):
    store.register_actor(doc["id"], {"id": "agent:atlas", "kind": "agent"})
    store.set_lifecycle(doc["id"], "agent:atlas", "pause", "human:anna")
    record = store.register_actor(doc["id"], {"id": "agent:atlas", "kind": "agent"})
    assert record["status"] == "paused"


def test_concurrent_writers_and_readers_do_not_fail_on_windows(store: DesignStore, doc):
    """回归：两个智能体同时改同一张稿，meta 的原子替换曾被 Windows 句柄冲突打断。

    失败现场是 `PermissionError: [WinError 5] ... '.json.tmp' -> '.json'`：
    两个写者用同一个临时文件名互相踩，且读者瞬时持有目标文件句柄。
    现在临时名唯一 + 短窗重试；这里用 8 线程写 + 4 线程读压一遍。
    """
    doc_id = doc["id"]
    errors: list[BaseException] = []
    barrier = threading.Barrier(12)

    def writer(index: int) -> None:
        actor = f"agent:w{index}"
        try:
            store.register_actor(doc_id, {"id": actor, "kind": "agent", "label": actor})
            barrier.wait(timeout=10)
            for step in range(6):
                store.append_ops(
                    doc_id,
                    [_ins_layer(store, doc_id, f"L{index}-{step}", x=step)],
                    actor=actor,
                )
        except BaseException as exc:  # noqa: BLE001 — 收集起来统一断言，避免线程里静默
            errors.append(exc)

    def reader() -> None:
        try:
            barrier.wait(timeout=10)
            for _ in range(30):
                store.load_meta(doc_id)
                store.read_ops(doc_id)
        except BaseException as exc:  # noqa: BLE001
            errors.append(exc)

    threads = [threading.Thread(target=writer, args=(index,)) for index in range(8)]
    threads += [threading.Thread(target=reader) for _ in range(4)]
    for thread in threads:
        thread.start()
    for thread in threads:
        thread.join(timeout=30)

    assert not errors, errors
    meta = store.load_meta(doc_id)
    assert meta["rev"] >= 48
    assert len(store.read_ops(doc_id)) == len({op["id"] for op in store.read_ops(doc_id)})
    leftovers = list((store.docs / doc_id).glob("*.tmp"))
    assert leftovers == []


# --------------------------------------------------------------------------- #
# presence
# --------------------------------------------------------------------------- #
def test_presence_reports_paused_and_age(store: DesignStore, doc):
    store.register_actor(doc["id"], {"id": "agent:atlas", "kind": "agent"})
    store.update_presence(
        doc["id"],
        {"actor": "agent:atlas", "cursor": {"x": 10, "y": 20}, "selection": ["L1"], "sentAt": 1},
    )
    snapshot = store.presence_snapshot(doc["id"])
    assert snapshot["presence"][0]["paused"] is False
    store.set_lifecycle(doc["id"], "agent:atlas", "takeover", "human:anna")
    snapshot = store.presence_snapshot(doc["id"])
    assert snapshot["presence"][0]["paused"] is True
    assert snapshot["presence"][0]["status"] == "taken_over"


def test_presence_keeps_cursor_anchor_and_rejects_malformed(store: DesignStore, doc):
    """光标锚（相对图层左上角的偏移）要原样透传；形状不对就存 None，不让脏数据进快照。"""
    record = store.update_presence(
        doc["id"],
        {
            "actor": "human:anna",
            "cursor": {"x": 130, "y": 70},
            "anchor": {"lid": "L1", "dx": 30, "dy": 20},
        },
    )
    assert record["anchor"] == {"lid": "L1", "dx": 30.0, "dy": 20.0}
    snapshot = store.presence_snapshot(doc["id"])
    assert snapshot["presence"][0]["anchor"] == {"lid": "L1", "dx": 30.0, "dy": 20.0}

    store.update_presence(
        doc["id"],
        {"actor": "human:anna", "cursor": {"x": 0, "y": 0}, "anchor": {"dx": 1}},
    )
    assert store.presence_snapshot(doc["id"])["presence"][0]["anchor"] is None


def test_presence_rename_keeps_agent_kind_and_level(store: DesignStore, doc):
    """presence 改名只换名字，不能把智能体的 kind/level 重置成人类。"""
    store.register_actor(
        doc["id"], {"id": "agent:atlas", "kind": "agent", "level": 3, "label": "Atlas · 布局"}
    )
    store.update_presence(doc["id"], {"actor": "agent:atlas", "label": "Atlas 2.0", "cursor": {"x": 1, "y": 1}})
    snapshot = store.presence_snapshot(doc["id"])
    actor = next(item for item in snapshot["actors"] if item["id"] == "agent:atlas")
    assert actor["label"] == "Atlas 2.0"
    assert actor["kind"] == "agent"
    assert actor["level"] == 3


def test_human_labels_default_to_unique_user_suffix(store: DesignStore, doc):
    """两个客户端都只传历史默认「我」：显示名要变成可区分的「用户-短id」。"""
    first = store.register_actor(doc["id"], {"id": "human:aaaa11", "label": "我"})
    second = store.register_actor(doc["id"], {"id": "human:bbbb22", "label": "我"})
    assert first["label"] == "用户-aa11"
    assert second["label"] == "用户-bb22"
    assert first["label"] != second["label"]


def test_duplicate_custom_labels_get_actor_suffix(store: DesignStore, doc):
    first = store.register_actor(doc["id"], {"id": "human:aaaa11", "label": "小林"})
    second = store.register_actor(doc["id"], {"id": "human:bbbb22", "label": "小林"})
    assert first["label"] == "小林"
    assert second["label"] == "小林-bb22"
    assert first["label"] != second["label"]


def test_presence_rename_and_legacy_wo_labels(store: DesignStore, doc):
    """改名随 presence 生效；老数据里两条「我」在快照里也必须显示成两个不同名字。"""
    default = store.register_actor(doc["id"], {"id": "human:aaaa11"})["label"]
    assert default.startswith("用户-")
    store.update_presence(
        doc["id"],
        {"actor": "human:aaaa11", "label": "设计师小林", "cursor": {"x": 1, "y": 2}},
    )
    snapshot = store.presence_snapshot(doc["id"])
    labels = {actor["id"]: actor["label"] for actor in snapshot["actors"]}
    assert labels["human:aaaa11"] == "设计师小林"

    meta = store.load_meta(doc["id"])
    for actor_id in ("human:old1", "human:old2"):
        meta["actors"][actor_id] = {
            "id": actor_id,
            "label": "我",
            "kind": "human",
            "level": 0,
            "status": "active",
        }
    store.save_meta(meta)
    snapshot = store.presence_snapshot(doc["id"])
    labels = {actor["id"]: actor["label"] for actor in snapshot["actors"]}
    assert labels["human:old1"] == "用户-old1"
    assert labels["human:old2"] == "用户-old2"
    assert "我" not in labels.values()


# --------------------------------------------------------------------------- #
# 分数索引
# --------------------------------------------------------------------------- #
def test_order_keys_sort_strictly_and_grow(store: DesignStore, doc):
    keys = [store.next_order(doc["id"])]
    for _ in range(40):
        keys.append(order_after(keys[-1]))
    assert keys == sorted(keys)
    assert len(set(keys)) == len(keys)


def test_order_keys_match_frontend_vectors():
    """与 `webui/src/design/orderKey.ts` 的同一组向量互相钉住。

    两侧各算各的，如果哪天有人只改了一边（比如换字母表、换 midpoint 规则），
    这个用例会先炸，而不是等到"智能体插的图层顺序莫名乱跳"才发现。
    """
    from opensquilla.gateway.design import _mid

    keys = [order_after(None)]
    for _ in range(20):
        keys.append(order_after(keys[-1]))
    assert keys == [
        "i", "j", "k", "l", "m", "n", "o", "p", "q", "r", "s",
        "t", "u", "v", "w", "x", "y", "z", "zi", "zj", "zk",
    ]
    assert _mid("i", "j") == "ii"
    assert _mid("ii", "ij") == "iii"
    assert _mid(None, "i") == "9"
    assert _mid("9", "a") == "9i"
    assert _mid("i", None) == "j"
    assert _mid(None, None) == "i"


def test_agent_commands_translate_to_ops(store: DesignStore, doc):
    ops, presence = build_agent_ops(
        store,
        doc["id"],
        "agent:atlas",
        {"op": "addText", "x": 40, "y": 60, "text": "Hi"},
    )
    assert [op["k"] for op in ops] == ["ins", "tins"]
    assert ops[0]["layer"]["kind"] == "text"
    assert presence and presence["selection"] == [ops[0]["layer"]["id"]]


def test_agent_move_is_relative_to_current_value(store: DesignStore, doc):
    store.append_ops(doc["id"], [_ins_layer(store, doc["id"], "L1", x=100, y=50)], actor="human:anna")
    ops, _ = build_agent_ops(
        store, doc["id"], "agent:atlas", {"op": "move", "layerId": "L1", "dx": 25, "dy": -5}
    )
    assert {(op["path"], op["value"]) for op in ops} == {("x", 125.0), ("y", 45.0)}


def test_tombstone_merge_keeps_late_insert_after_deleted_char(store: DesignStore, doc):
    """墓碑合并：同一字符被两个 actor 并发删除后，仍有人把新字插在它后面。

    墓碑如果被"真删"，后来者的 `after` 就失去锚点，字会掉到开头或整段消失。
    这里同时验证：并发删除幂等、后插可见、正反回放一致。
    """
    doc_id = doc["id"]
    store.append_ops(doc_id, [_ins_layer(store, doc_id, "T1", kind="text")], actor="human:anna")
    store.append_ops(
        doc_id,
        [{"k": "tins", "lid": "T1", "after": None, "ids": ["k1", "k2"], "chars": ["甲", "乙"]}],
        actor="human:anna",
    )
    # 两人并发删同一个字符
    store.append_ops(doc_id, [{"k": "tdel", "lid": "T1", "ids": ["k2"], "deleted": True}], actor="human:anna")
    store.append_ops(doc_id, [{"k": "tdel", "lid": "T1", "ids": ["k2"], "deleted": True}], actor="human:bob")
    # 删除之后仍然往"乙"后面插字
    store.append_ops(doc_id, [{"k": "tins", "lid": "T1", "after": "k2", "ids": ["b1"], "chars": ["丙"]}], actor="human:bob")

    text, ids = materialize_text(store, doc_id, "T1")
    assert text == "甲丙"
    assert ids == ["k1", "b1"]

    forward = store.read_ops(doc_id)
    mirror = DesignStore(root=store.root.parent / "mirror-tombstone")
    mirror_id = mirror.create("镜像", seed=False)["id"]
    for op in reversed(forward):
        mirror.append_ops(mirror_id, [op], actor=op["actor"], replay=True)
    assert materialize_text(mirror, mirror_id, "T1") == (text, ids)


def test_random_text_ops_converge_under_shuffle_and_duplicates(store: DesignStore, doc):
    """随机 op 序列 + 乱序投递 + 重复投递：服务端物化必须逐字符收敛。

    读数（跑完打印）：seeds / 每个 seed 的 op 数 / 重复投递后 op 日志长度不变。
    """
    doc_id = doc["id"]
    store.append_ops(doc_id, [_ins_layer(store, doc_id, "T1", kind="text")], actor="human:anna")
    actors = ["human:anna", "human:bob", "agent:atlas", "agent:vega"]
    seeds = 20
    total_ops = 0
    for seed in range(1, seeds + 1):
        rng = random.Random(seed)
        base_text, base_ids = materialize_text(store, doc_id, "T1")
        pending: list[dict] = []
        live = list(base_ids)
        for step in range(12):
            actor = rng.choice(actors)
            if live and rng.random() < 0.3:
                victim = rng.choice(live)
                live.remove(victim)
                pending.append({"k": "tdel", "lid": "T1", "ids": [victim], "deleted": True})
            else:
                after = None if not live or rng.random() < 0.25 else rng.choice(live)
                size = rng.randint(1, 3)
                ids = [f"{actor.replace(':', '_')}#s{seed}:{step}:{i}" for i in range(size)]
                chars = [chr(0x4E00 + (seed * 37 + step * 11 + i) % 400) for i in range(size)]
                live.extend(ids)
                pending.append({"k": "tins", "lid": "T1", "after": after, "ids": ids, "chars": chars})
        accepted, _ = store.append_ops(doc_id, pending, actor="human:anna")
        total_ops += len(accepted)
        # 重复投递同一批：必须全部被 id 去重
        again, _ = store.append_ops(doc_id, accepted, actor="human:anna", replay=True)
        assert again == []

    full = store.read_ops(doc_id)
    assert len(full) == len({op["id"] for op in full}) == total_ops + 1
    reference = materialize_text(store, doc_id, "T1")

    # 镜像副本：把整份日志打乱后逐条 replay，结果必须逐字符相同
    mirror = DesignStore(root=store.root.parent / "mirror-random")
    mirror_id = mirror.create("镜像", seed=False)["id"]
    shuffled = list(full)
    random.Random(4242).shuffle(shuffled)
    for op in shuffled:
        mirror.append_ops(mirror_id, [op], actor=op["actor"], replay=True)
    assert materialize_text(mirror, mirror_id, "T1") == reference
    print(f"[crdt-readings] seeds={seeds} ops={total_ops} chars={len(reference[0])}")


# --------------------------------------------------------------------------- #
# HTTP 面（证明路由真的挂上去了，且拒绝语义是状态码而不是 200 里的假 ok）
# --------------------------------------------------------------------------- #
@pytest.fixture()
def client(store: DesignStore):
    import httpx
    from starlette.applications import Starlette

    from opensquilla.gateway.design import register_design_routes

    app = Starlette()
    register_design_routes(app, store=store)
    return httpx.AsyncClient(
        transport=httpx.ASGITransport(app=app), base_url="http://design.test"
    )


def _run(coro):
    import asyncio

    return asyncio.run(coro)


def test_http_create_then_read_doc(client):
    async def run():
        created = await client.post("/api/design/docs", json={"title": "HTTP 稿"})
        assert created.status_code == 200, created.text
        doc_id = created.json()["doc"]["id"]
        full = await client.get(f"/api/design/docs/{doc_id}")
        assert full.status_code == 200
        assert full.json()["ops"], "新建文档应当已经带种子 op"
        listed = await client.get("/api/design/docs")
        assert any(item["id"] == doc_id for item in listed.json()["docs"])

    _run(run())


def test_http_append_ops_keeps_both_actors(client):
    async def run():
        doc_id = (
            await client.post("/api/design/docs", json={"title": "并发", "seed": False})
        ).json()["doc"]["id"]
        layer = {
            "id": "L1",
            "parent": "artboard:main",
            "order": "i",
            "name": "块",
            "kind": "rect",
            "x": 0,
            "y": 0,
            "width": 10,
            "height": 10,
        }
        r1 = await client.post(
            f"/api/design/docs/{doc_id}/ops",
            json={"actor": "human:anna", "ops": [{"k": "ins", "layer": layer}]},
        )
        assert r1.status_code == 200, r1.text
        r2 = await client.post(
            f"/api/design/docs/{doc_id}/ops",
            json={"actor": "human:bob", "ops": [{"k": "set", "lid": "L1", "path": "x", "value": 42}]},
        )
        assert r2.status_code == 200, r2.text
        ops = (await client.get(f"/api/design/docs/{doc_id}/ops?since=0&wait=0")).json()["ops"]
        assert [op["k"] for op in ops] == ["ins", "set"]
        assert ops[1]["value"] == 42

    _run(run())


def test_http_duplicate_post_is_idempotent_and_returns_accepted_zero(client):
    """断线重连时客户端会重发同一批 op：不能写两遍，要回 accepted=0 而不是报错。"""

    async def run():
        doc_id = (
            await client.post("/api/design/docs", json={"title": "重发", "seed": False})
        ).json()["doc"]["id"]
        batch = [
            {
                "k": "ins",
                "layer": {
                    "id": "L1",
                    "parent": "artboard:main",
                    "order": "i",
                    "name": "块",
                    "kind": "rect",
                    "x": 0,
                    "y": 0,
                    "width": 10,
                    "height": 10,
                },
            }
        ]
        first = await client.post(f"/api/design/docs/{doc_id}/ops", json={"actor": "human:anna", "ops": batch})
        assert first.status_code == 200, first.text
        first_body = first.json()
        assert len(first_body["accepted"]) == 1
        # 用服务端回的 id/clock 原样重发（真实客户端重试就是这样）
        retry = await client.post(
            f"/api/design/docs/{doc_id}/ops", json={"actor": "human:anna", "ops": first_body["accepted"]}
        )
        assert retry.status_code == 200, retry.text
        assert retry.json()["accepted"] == []
        ops = (await client.get(f"/api/design/docs/{doc_id}/ops?since=0&wait=0")).json()["ops"]
        assert len(ops) == 1

    _run(run())


def test_http_text_ops_survive_and_lww_text_is_refused(client):
    async def run():
        doc_id = (
            await client.post("/api/design/docs", json={"title": "文本", "seed": False})
        ).json()["doc"]["id"]
        layer = {
            "id": "T1",
            "parent": "artboard:main",
            "order": "i",
            "name": "文字",
            "kind": "text",
            "x": 0,
            "y": 0,
            "width": 200,
            "height": 40,
        }
        await client.post(
            f"/api/design/docs/{doc_id}/ops",
            json={"actor": "human:anna", "ops": [{"k": "ins", "layer": layer}]},
        )
        for actor, ids, chars in (
            ("human:anna", ["a:1"], ["甲"]),
            ("human:bob", ["b:1"], ["乙"]),
        ):
            resp = await client.post(
                f"/api/design/docs/{doc_id}/ops",
                json={
                    "actor": actor,
                    "ops": [{"k": "tins", "lid": "T1", "after": None, "ids": ids, "chars": chars}],
                },
            )
            assert resp.status_code == 200, resp.text
        ops = (await client.get(f"/api/design/docs/{doc_id}/ops?since=0&wait=0")).json()["ops"]
        assert [op["k"] for op in ops] == ["ins", "tins", "tins"]
        refused = await client.post(
            f"/api/design/docs/{doc_id}/ops",
            json={
                "actor": "human:anna",
                "ops": [{"k": "set", "lid": "T1", "path": "text", "value": "覆盖"}],
            },
        )
        assert refused.status_code == 400
        assert "tins/tdel" in refused.json()["error"]

    _run(run())


def test_http_paused_agent_is_409(client):
    async def run():
        doc_id = (
            await client.post("/api/design/docs", json={"title": "暂停", "seed": False})
        ).json()["doc"]["id"]
        await client.post(
            f"/api/design/docs/{doc_id}/join",
            json={"id": "agent:atlas", "kind": "agent", "label": "Atlas"},
        )
        pause = await client.post(
            f"/api/design/docs/{doc_id}/agents/agent:atlas/lifecycle",
            json={"action": "pause", "by": "human:anna"},
        )
        assert pause.status_code == 200, pause.text
        resp = await client.post(
            f"/api/design/docs/{doc_id}/agent",
            json={"actor": "agent:atlas", "command": {"op": "addRect", "x": 1, "y": 1}},
        )
        assert resp.status_code == 409
        assert resp.json()["actorStatus"] == "paused"
        ops = (await client.get(f"/api/design/docs/{doc_id}/ops?since=0&wait=0")).json()["ops"]
        assert ops == []

    _run(run())


def test_http_body_over_limit_is_rejected_before_buffering(client, monkeypatch):
    """请求体超限必须 413 拒掉，不能先把整个 body 读进内存。"""
    from opensquilla.gateway import design as design_mod

    monkeypatch.setattr(design_mod, "MAX_BODY_BYTES", 1024)

    async def run():
        declared = await client.post(
            "/api/design/docs",
            content=b"x" * 4096,
            headers={"content-type": "application/json"},
        )
        assert declared.status_code == 413, declared.text
        assert declared.json()["ok"] is False

        async def chunks():
            for _ in range(4):
                yield b"x" * 1024

        chunked = await client.post(
            "/api/design/docs",
            content=chunks(),
            headers={"content-type": "application/json"},
        )
        assert chunked.status_code == 413, chunked.text

        # 未超限的正常请求不能被误伤
        created = await client.post("/api/design/docs", json={"title": "正常稿", "seed": False})
        assert created.status_code == 200, created.text

    _run(run())


def test_http_agent_command_then_export_tokens(client):
    async def run():
        doc_id = (
            await client.post("/api/design/docs", json={"title": "智能体", "seed": False})
        ).json()["doc"]["id"]
        resp = await client.post(
            f"/api/design/docs/{doc_id}/agent",
            json={
                "actor": "agent:atlas",
                "label": "Atlas",
                "command": {"op": "addText", "x": 32, "y": 48, "text": "hi", "fill": "transparent"},
            },
        )
        assert resp.status_code == 200, resp.text
        body = resp.json()
        assert [op["k"] for op in body["accepted"]] == ["ins", "tins"]
        assert body["presence"]["selection"] == [body["accepted"][0]["layer"]["id"]]
        exported = await client.get(f"/api/design/docs/{doc_id}/export/tokens.json")
        assert exported.status_code == 200
        assert exported.json()["tokens"]["color"]["accent"] == "accent"

    _run(run())
