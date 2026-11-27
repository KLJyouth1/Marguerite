"""Contract: every model-visible bundled skill carries a concrete one-line trigger.

The index must let the model tell skills apart without loading each one, while
never dropping a skill name for budget reasons.
"""

from __future__ import annotations

from pathlib import Path

import pytest

from opensquilla.gateway.config import SkillsConfig
from opensquilla.skills.injector import SkillInjector
from opensquilla.skills.loader import SkillLoader

BUNDLED = Path(__file__).resolve().parents[2] / "src" / "opensquilla" / "skills" / "bundled"

_FILLER = ("various tasks", "all kinds", "general tasks", "miscellaneous", "anything")


@pytest.fixture(scope="module")
def visible_skills(tmp_path_factory: pytest.TempPathFactory):
    snapshot = tmp_path_factory.mktemp("skills") / "snapshot.json"
    loader = SkillLoader(bundled_dir=BUNDLED, snapshot_path=snapshot)
    return [s for s in loader.load_all() if not s.disable_model_invocation]


def test_every_visible_bundled_skill_has_a_concrete_trigger(visible_skills) -> None:
    assert visible_skills, "no bundled skills loaded"
    problems = []
    for skill in visible_skills:
        text = skill.when_to_use.strip()
        if not text:
            problems.append(f"{skill.name}: missing")
        elif len(text) > 60:
            problems.append(f"{skill.name}: {len(text)} chars")
        elif any(filler in text.casefold() for filler in _FILLER):
            problems.append(f"{skill.name}: filler")
    assert not problems, problems


def test_default_budget_renders_every_name_and_trigger(visible_skills) -> None:
    out = SkillInjector().inject_skills("", visible_skills, max_chars=12000)

    assert out.count("</name>") == len(visible_skills)
    assert out.count(" when_to_use: ") == len(visible_skills)
    assert len(out) <= 12000
    assert out == SkillInjector().inject_skills("", visible_skills, max_chars=12000)


def test_meta_descriptions_stay_full_at_the_default_budget(visible_skills) -> None:
    metas = [s for s in visible_skills if s.kind == "meta"]
    out = SkillInjector().inject_skills("", visible_skills, max_chars=12000)

    for meta in metas:
        assert f"<description>{meta.description}</description>" in out, meta.name


def test_skills_config_default_budget_is_17000() -> None:
    # Deliberate contract value, not a loosened assertion. Measured on the
    # bundled tree: at 12,000 chars only 23 of 67 eligible skills render a
    # one-sentence description; at 17,000 all 67 do (16,575 chars). The index
    # sits in the cache-stable prefix, so the extra ~6.8k chars is paid once on
    # cache write rather than per turn. Lower it only with a replacement plan
    # for the routing exclusions the gist layer carries.
    assert SkillsConfig().max_skills_prompt_chars == 17000
