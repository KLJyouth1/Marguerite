"""`code-review` 技能的审查门槛契约。

这组用例防的是「审查变成噪声」：技能正文必须保留 Codex `review-agent` 那套
可判定的五条准入、四条禁报、`No findings.` 的合法性、merge-base 的比较姿势与
P0–P3 输出格式。任何一条被删弱，测试先红。
"""

from __future__ import annotations

from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SKILL = ROOT / "src" / "opensquilla" / "skills" / "bundled" / "code-review" / "SKILL.md"


def _body() -> str:
    return SKILL.read_text(encoding="utf-8")


def test_review_is_read_only_and_cannot_be_delegated() -> None:
    body = _body()
    assert "Do not modify files, create commits, push branches, post review comments, or" in body
    assert "delegate the review to another agent" in body


def test_every_finding_must_pass_all_five_gates() -> None:
    body = _body()
    assert "Flag an issue only when all five are true" in body
    for clause in (
        "**meaningful** way",
        "**discrete and actionable**",
        "**introduced by the reviewed change**",
        "**can be demonstrated from the code**",
        "**The author would probably fix it if they knew about it.**",
    ):
        assert clause in body, clause


def test_non_findings_are_explicitly_excluded() -> None:
    body = _body()
    for clause in (
        "**Speculative concerns**",
        "**Pre-existing problems**",
        "**Intentional behavior changes**",
        "**Style nits** that do not obscure the code",
    ):
        assert clause in body, clause


def test_no_findings_is_a_legitimate_result() -> None:
    body = _body()
    assert "`No findings.` is a valid and expected result." in body
    assert "Do not invent a finding to fill the result" in body


def test_base_branch_review_uses_merge_base() -> None:
    body = _body()
    assert "git merge-base HEAD <comparison-ref>" in body
    assert "git diff <merge-base-sha>" in body
    assert "branch's upstream" in body


def test_findings_are_formatted_with_p0_to_p3_and_smallest_range() -> None:
    body = _body()
    assert "[P1] Imperative finding title — path/to/file.rs:line" in body
    for level in ("`P0`", "`P1`", "`P2`", "`P3`"):
        assert level in body, level
    assert "**smallest range**" in body
    assert "overlapping\n  the reviewed diff" in body


def test_skill_frontmatter_is_still_loadable() -> None:
    lines = _body().splitlines()
    assert lines[0] == "---"
    end = lines.index("---", 1)
    frontmatter = "\n".join(lines[1:end])
    assert "name: code-review" in frontmatter
    assert "description:" in frontmatter
