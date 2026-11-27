"""PY-04：随包（bundled）技能清单必须能被 Rust 工具面读到。

修复前 102 个 bundled 技能只在 Python 加载器里可见，Rust 的 `list_skills`
工具面看不到 —— 技能页有、模型说没有。`skills.bundled.list` 是给 Rust 的
只读清单 RPC，数量与技能页同源（不按 `user_invocable` 过滤）。
"""

from __future__ import annotations

from pathlib import Path

import pytest

from opensquilla.gateway import rpc_skills
from opensquilla.gateway.rpc import RpcContext
from opensquilla.skills.loader import SkillLoader

_REPO_BUNDLED = Path(__file__).resolve().parents[2] / "src" / "opensquilla" / "skills" / "bundled"


def _write_skill(dir_path: Path, name: str, *, user_invocable: bool = True) -> None:
    skill_dir = dir_path / name
    skill_dir.mkdir(parents=True, exist_ok=True)
    frontmatter = f"---\nname: {name}\ndescription: {name} skill.\n"
    if not user_invocable:
        frontmatter += "user-invocable: false\n"
    frontmatter += "---\n\n# " + name + "\n"
    (skill_dir / "SKILL.md").write_text(frontmatter, encoding="utf-8")


def _ctx(tmp_path: Path, *, with_loader: bool = True) -> RpcContext:
    bundled = tmp_path / "bundled"
    _write_skill(bundled, "docx")
    _write_skill(bundled, "internal-helper", user_invocable=False)
    loader = (
        SkillLoader(bundled_dir=bundled, snapshot_path=tmp_path / "snapshot.json")
        if with_loader
        else None
    )
    return RpcContext(conn_id="test", skill_loader=loader)


@pytest.mark.asyncio
async def test_manifest_lists_bundled_layer_including_non_invocable(tmp_path: Path) -> None:
    out = await rpc_skills._handle_skills_bundled_list(None, _ctx(tmp_path))

    assert out["source"] == "bundled"
    assert out["loader_available"] is True
    assert out["count"] == 2
    by_name = {item["name"]: item for item in out["skills"]}
    assert set(by_name) == {"docx", "internal-helper"}
    # 非 user_invocable 的技能也要在清单里：Rust 侧数量对齐的是「随包有哪些」，
    # 不是「用户能不能直接调」。
    assert by_name["internal-helper"]["user_invocable"] is False
    assert by_name["docx"]["description"] == "docx skill."


@pytest.mark.asyncio
async def test_manifest_without_loader_is_explicitly_unavailable(tmp_path: Path) -> None:
    out = await rpc_skills._handle_skills_bundled_list(
        None, _ctx(tmp_path, with_loader=False)
    )

    assert out == {
        "skills": [],
        "count": 0,
        "source": "bundled",
        "loader_available": False,
    }


@pytest.mark.asyncio
async def test_manifest_matches_the_shipped_bundle(tmp_path: Path) -> None:
    """真实随包目录：清单条数 = 含 SKILL.md 的技能目录数，且 >100。"""

    expected = {
        d.name
        for d in _REPO_BUNDLED.iterdir()
        if d.is_dir() and not d.name.startswith(".") and (d / "SKILL.md").is_file()
    }
    loader = SkillLoader(bundled_dir=_REPO_BUNDLED, snapshot_path=tmp_path / "snapshot.json")
    ctx = RpcContext(conn_id="test", skill_loader=loader)

    out = await rpc_skills._handle_skills_bundled_list(None, ctx)

    names = {item["name"] for item in out["skills"]}
    assert out["count"] == len(out["skills"])
    assert out["count"] >= 100, "随包技能应 >100 项（CORE-14/PY-04 验收口径）"
    assert names == expected
    # 工单点名的几类随包能力必须在清单里可见。
    assert {"docx", "xlsx", "pptx", "browser-use"} <= names
