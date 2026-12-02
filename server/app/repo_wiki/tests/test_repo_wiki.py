"""项目地图扫描 + 知识卡的测试（纯标准库 pytest，用 fixture 小仓库验证）。"""

import json

import pytest

from app.repo_wiki import (
    FocusSpec,
    build_analysis_cards,
    build_business_cards,
    build_index_cards,
    build_wiki_markdown,
    save_project_map,
    scan_project,
)


@pytest.fixture()
def tiny_repo(tmp_path):
    (tmp_path / "pyproject.toml").write_text("[project]\nname = 'demo'\n", encoding="utf-8")
    (tmp_path / "app").mkdir()
    (tmp_path / "app" / "main.py").write_text(
        'import json\nimport os\n\nif __name__ == "__main__":\n    print("hi")\n',
        encoding="utf-8",
    )
    (tmp_path / "app" / "util.py").write_text("import json\n\n\ndef f():\n    return 1\n", encoding="utf-8")
    (tmp_path / "webui").mkdir()
    (tmp_path / "webui" / "App.vue").write_text("<template><div /></template>\n", encoding="utf-8")
    (tmp_path / "node_modules").mkdir()
    (tmp_path / "node_modules" / "junk.js").write_text("x".encode() and "junk\n", encoding="utf-8")
    (tmp_path / ".git").mkdir()
    (tmp_path / ".git" / "config").write_text("[core]\n", encoding="utf-8")
    return tmp_path


def test_scan_counts_real_files_and_skips_junk(tiny_repo):
    project = scan_project(tiny_repo)
    paths = [f.path for f in project.files]
    assert "app/main.py" in paths
    assert "app/util.py" in paths
    assert "webui/App.vue" in paths
    assert not any(p.startswith("node_modules") for p in paths)
    assert not any(p.startswith(".git") for p in paths)
    assert "python" in project.tech_stack
    assert project.modules_by_language() == {"python": 2, "vue": 1}


def test_scan_records_imports_and_entry_points(tiny_repo):
    project = scan_project(tiny_repo)
    main = next(f for f in project.files if f.path == "app/main.py")
    assert main.imports == ["json", "os"]
    assert main.entry_points == ["python-main"]
    util = next(f for f in project.files if f.path == "app/util.py")
    assert util.imports == ["json"]
    assert util.entry_points == []


def test_scan_rejects_non_directory(tmp_path):
    with pytest.raises(ValueError, match="not a directory"):
        scan_project(tmp_path / "nope")


def test_index_and_analysis_cards_come_from_scan_only(tiny_repo):
    project = scan_project(tiny_repo)
    index = build_index_cards(project)
    assert any(c.title.startswith("工程索引：python") for c in index)
    assert all("app/main.py" in c.body for c in index if "python" in c.title)
    analysis = build_analysis_cards(project)
    main_card = next(c for c in analysis if "app/main.py" in c.title)
    assert "json" in main_card.body and "os" in main_card.body
    entry_card = next(c for c in analysis if c.title == "入口点清点")
    assert "app/main.py" in entry_card.body
    assert "python-main" in entry_card.body


def test_business_cards_are_human_only_stubs():
    focus = FocusSpec(audience="新同事", focus_topics=["订单从下单到完成经过哪些环节"])
    cards = build_business_cards(focus)
    assert len(cards) == 1
    assert cards[0].status == "待人工填写"
    assert "不猜业务含义" in cards[0].body


def test_revise_keeps_provenance():
    focus = FocusSpec(audience="新同事", focus_topics=["下单流程"])
    card = build_business_cards(focus)[0]
    card.revise("客户下单后看到订单状态页；规则是……（人工填写）", "人工核对后修订")
    assert card.status == "human-reviewed"
    assert len(card.revisions) == 1
    assert "下单后看到订单状态页" in card.body


def test_wiki_marks_unreviewed_and_round_trips_json(tiny_repo, tmp_path):
    project = scan_project(tiny_repo)
    focus = FocusSpec(audience="新同事", focus_topics=["下单流程"], outline=["架构", "模块", "业务链路"])
    cards = build_index_cards(project) + build_analysis_cards(project) + build_business_cards(focus)
    md = build_wiki_markdown(project, focus, cards)
    assert "不得当成最新事实引用" in md
    assert "待人工填写" in md
    out = save_project_map(project, tmp_path / "map.json")
    data = json.loads(out.read_text(encoding="utf-8"))
    assert data["tech_stack"] == ["python", "vue"]
    assert len(data["files"]) == 3
