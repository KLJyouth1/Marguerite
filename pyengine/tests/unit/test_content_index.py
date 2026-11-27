"""统一内容索引的单元测试：分词、增量计数、检索、过滤、体积状态。"""

from __future__ import annotations

import json
from pathlib import Path

from opensquilla.gateway.content_index import (
    ContentIndex,
    SourceDoc,
    expand_query_terms,
    index_root,
    query_shape_boosts,
    tokenize,
)


def test_index_root_follows_sidecar_home(tmp_path: Path, monkeypatch) -> None:
    monkeypatch.delenv("MARGUERITE_INDEX_ROOT", raising=False)
    monkeypatch.setenv("OPENSQUILLA_STATE_DIR", str(tmp_path / "state"))
    assert index_root() == tmp_path / "state" / "index"


def test_index_root_explicit_env_wins(tmp_path: Path, monkeypatch) -> None:
    target = tmp_path / "custom-index"
    monkeypatch.setenv("MARGUERITE_INDEX_ROOT", str(target))
    monkeypatch.setenv("OPENSQUILLA_STATE_DIR", str(tmp_path / "state"))
    assert index_root() == target


def _doc(
    doc_id: str,
    title: str,
    body: str,
    *,
    type_: str = "skill",
    project: str = "",
    mtime: float = 1_700_000_000.0,
    size: int = 10,
) -> SourceDoc:
    return SourceDoc(
        id=doc_id,
        type=type_,
        project=project,
        title=title,
        body=body,
        path=f"/tmp/{doc_id}",
        mtime=mtime,
        size=size,
        sha256=f"sha:{hash(body)}",
        meta={"relPath": title},
        tags=[],
    )


def test_tokenize_cjk_bigram_and_camel(tmp_path: Path) -> None:
    tokens = tokenize("CommandPalette 命令面板")
    assert "command" in tokens
    assert "palette" in tokens
    assert "命令" in tokens
    assert "令面" in tokens
    # 噪声词不进索引
    assert "怎么" not in tokenize("怎么使用工具")


def test_expand_query_terms_adds_english_identifier() -> None:
    expanded = expand_query_terms("命令面板的快捷键", tokenize("命令面板的快捷键"))
    assert "command" in expanded
    assert "palette" in expanded
    assert "shortcut" in expanded


def test_query_shape_boosts_only_for_object_shaped_queries() -> None:
    assert query_shape_boosts("画布节点 cn_9d94964ebf 是哪条资产") == {"canvas": 1.0}
    assert query_shape_boosts("素材 as_341f6e8300 的成片") == {"media": 1.0}
    assert query_shape_boosts("st_b902d7f6e0 里第二镜的资产") == {"media": 0.5, "canvas": 0.5}
    assert query_shape_boosts("看 pyengine/src/opensquilla/gateway/app.py") == {"code": 1.0}
    assert query_shape_boosts("content_index.py 的索引位置") == {"code": 1.0}
    assert query_shape_boosts("命令面板的快捷键") == {}
    assert query_shape_boosts("海风里靠在栏杆上的背影缓慢推近") == {}


def test_build_counts_and_incremental_skip(tmp_path: Path) -> None:
    index = ContentIndex(tmp_path / "idx")
    docs = [
        _doc("skill:a", "甲技能", "用无头浏览器抓网页证据"),
        _doc("plugin:b", "b", "插件清单：定时任务 cron", type_="plugin"),
    ]
    first = index.build(docs=docs)
    assert first["added"] == 2
    assert first["updated"] == 0

    second = index.build(docs=docs)
    assert second["skipped"] == 2
    assert second["added"] == 0
    assert second["updated"] == 0

    docs[0] = _doc("skill:a", "甲技能", "用无头浏览器抓网页证据，并逐步校验", mtime=1_700_000_100.0)
    third = index.build(docs=docs)
    assert third["updated"] == 1
    assert third["skipped"] == 1

    fourth = index.build(docs=docs[:1])
    assert fourth["removed"] == 1
    index.close()


def test_search_hits_chinese_content_within_limit(tmp_path: Path) -> None:
    index = ContentIndex(tmp_path / "idx")
    index.build(
        docs=[
            _doc("skill:admin", "管理台设计", "管理后台防止假控件和误操作，按钮状态必须可验证"),
            _doc("skill:media", "媒体管线", "视频生成、镜头提示词与产物实检"),
            _doc(
                "code:x",
                "gateway.py",
                "网关把未知 api 请求转发给侧车",
                type_="code",
                project="core",
            ),
        ]
    )
    result = index.search("管理后台怎么防止假控件", limit=5)
    assert result["items"], "应至少命中一条"
    assert result["items"][0]["id"] == "skill:admin"
    assert "管理台设计" == result["items"][0]["title"]
    assert result["backend"] == "hybrid-hashed-v1"
    index.close()


def test_search_filters_by_type_project_and_time(tmp_path: Path) -> None:
    index = ContentIndex(tmp_path / "idx")
    index.build(
        docs=[
            _doc(
                "code:a",
                "a.py",
                "记忆 检索 memory search",
                type_="code",
                project="core",
                mtime=1_700_000_000.0,
            ),
            _doc(
                "code:b",
                "b.ts",
                "记忆 检索 memory search",
                type_="code",
                project="webui",
                mtime=1_800_000_000.0,
            ),
        ]
    )
    only_core = index.search("记忆检索", types=["code"], project="core")
    assert [item["id"] for item in only_core["items"]] == ["code:a"]
    recent = index.search("记忆检索", since=1_750_000_000.0)
    assert [item["id"] for item in recent["items"]] == ["code:b"]
    stats = index.stats()
    assert stats["docs"] == 2
    assert stats["byType"] == {"code": 2}
    assert stats["indexBytes"] > 0
    index.close()


def test_stats_survive_reopen(tmp_path: Path) -> None:
    root = tmp_path / "idx"
    index = ContentIndex(root)
    index.build(docs=[_doc("skill:a", "甲", "内容")])
    index.close()

    reopened = ContentIndex(root)
    meta = reopened.stats()["lastBuild"]
    assert meta.get("docs") == 1
    assert json.loads(json.dumps(meta))["added"] == 1
    reopened.close()
