"""SkillInjector budget control: per-skill truncation + graceful degradation.

These lock the Step-1 redesign: descriptions are truncated boundary- and
XML-entity-safely, and a tight budget degrades to *every* skill name (recall
preserved) rather than silently dropping the tail of the list.
"""

from __future__ import annotations

from opensquilla.skills.injector import (
    _DEGRADED_HINT,
    DEFAULT_DESCRIPTION_LIMIT,
    SkillInjector,
    _truncate_text,
)
from opensquilla.skills.types import SkillLayer, SkillSpec


def _skill(
    name: str,
    description: str = "",
    *,
    always: bool = False,
    kind: str = "skill",
    when_to_use: str = "",
) -> SkillSpec:
    return SkillSpec(
        name=name,
        description=description or f"{name} description text",
        layer=SkillLayer.BUNDLED,
        always=always,
        triggers=[],
        content="",
        kind=kind,
        when_to_use=when_to_use,
    )


# ── truncation ───────────────────────────────────────────────────────────────


def test_truncate_leaves_short_text_untouched() -> None:
    text = "Short description that is well under the limit."
    assert _truncate_text(text, 240) == text


def test_truncate_disabled_with_zero_limit() -> None:
    text = "x" * 1000
    assert _truncate_text(text, 0) == text


def test_truncate_prefers_sentence_boundary() -> None:
    text = "First sentence is complete. " + "tail " * 100
    out = _truncate_text(text, 60)
    assert out == "First sentence is complete."


def test_truncate_falls_back_to_word_boundary_with_ellipsis() -> None:
    text = "alpha beta gamma delta epsilon zeta eta theta iota kappa lambda"
    out = _truncate_text(text, 20)
    assert out.endswith("…")
    assert " " not in out[-2:]  # did not cut mid-word right before the ellipsis
    assert len(out) <= 21


def test_truncate_is_xml_entity_safe_after_escape() -> None:
    # Raw text is truncated BEFORE escaping, so an ampersand near the cut can
    # never become a dangling entity in the rendered prompt.
    raw = "Use A & B & C & D & E & F & G & H & I & J for a thing " + "z" * 200
    inj = SkillInjector()
    out = inj.inject_full("", [_skill("amp", raw)], desc_limit=30)
    desc = out.split("<description>")[1].split("</description>")[0]
    # No truncated/dangling entity like "&am" — every & starts a full entity.
    for idx, ch in enumerate(desc):
        if ch == "&":
            assert desc[idx:].startswith("&amp;"), desc


def test_inject_full_truncates_long_descriptions() -> None:
    long_desc = "This is a deliberately long description. " + "word " * 200
    inj = SkillInjector()
    out = inj.inject_full("", [_skill("verbose", long_desc)], desc_limit=80)
    desc = out.split("<description>")[1].split("</description>")[0]
    assert len(desc) <= 80
    # Default inject_full (no desc_limit) keeps the description verbatim.
    out_full = inj.inject_full("", [_skill("verbose", long_desc)])
    assert "word word word" in out_full


# ── graceful degradation ─────────────────────────────────────────────────────


def _names(prompt: str) -> int:
    return prompt.count("</name>")


def test_generous_budget_renders_full_with_descriptions() -> None:
    skills = [_skill(f"s{i}", f"description number {i}") for i in range(10)]
    out = SkillInjector().inject_skills("", skills, max_chars=100_000)
    assert "<description>" in out
    assert _names(out) == 10


def test_tight_budget_keeps_every_name_with_best_effort_descriptions() -> None:
    # Many skills with long descriptions: full overflows, but all NAMES must
    # survive. Descriptions are best-effort and locations are always omitted.
    skills = [_skill(f"skill-{i:02d}", "long " * 60) for i in range(30)]
    out = SkillInjector().inject_skills("", skills, max_chars=4000)
    assert "<location>" not in out
    assert _names(out) == 30  # no skill silently dropped
    assert len(out) <= 4000


def test_pathological_budget_respects_ceiling_and_prioritizes_pinned() -> None:
    # Budget too small even for all names → emit the largest run that FITS the
    # hard ceiling, with the pinned prefix prioritized (dropped last).
    skills = [_skill(f"skill-name-{i:03d}") for i in range(40)]
    max_chars = 600
    out = SkillInjector().inject_skills("", skills, max_chars=max_chars, pinned_count=3)
    # max_chars is a HARD ceiling — the skills block never exceeds it.
    assert len(out) <= max_chars
    rendered = _names(out)
    assert 0 < rendered < 40  # genuinely trimmed, but not empty
    # The pinned prefix is kept (prioritized), not dropped.
    assert "<name>skill-name-000</name>" in out
    assert "<name>skill-name-002</name>" in out


def test_max_chars_is_a_hard_ceiling_even_with_many_pinned() -> None:
    # Even when pinned_count exceeds what fits, the output must not blow the
    # ceiling: pinned are prioritized but never forced past max_chars.
    skills = [_skill(f"pinned-skill-{i:03d}") for i in range(30)]
    max_chars = 700
    out = SkillInjector().inject_skills("", skills, max_chars=max_chars, pinned_count=30)
    assert len(out) <= max_chars
    assert 0 < _names(out) < 30


def test_default_description_limit_is_applied_by_inject_skills() -> None:
    over = "x" * (DEFAULT_DESCRIPTION_LIMIT + 500)
    out = SkillInjector().inject_skills("", [_skill("one", over)], max_chars=100_000)
    desc = out.split("<description>")[1].split("</description>")[0]
    assert len(desc) <= DEFAULT_DESCRIPTION_LIMIT


# ── negative routing survives truncation ─────────────────────────────────────


def test_truncation_keeps_trailing_dont_use_clause() -> None:
    # The "when NOT to use" sentence is what stops over-triggering; a plain
    # head cut would delete exactly that sentence when it sits at the end.
    desc = "Use this when compiling a manuscript. " * 8 + "Do not use it for slide decks."
    out = _truncate_text(desc, DEFAULT_DESCRIPTION_LIMIT)

    assert len(out) <= DEFAULT_DESCRIPTION_LIMIT
    assert "Do not use it for slide decks." in out
    assert out.endswith("Do not use it for slide decks.")


def test_truncation_keeps_cjk_dont_use_clause() -> None:
    desc = "用于撰写中文学术论文与期刊投稿，支持结构、引用与格式。" * 3 + (
        "不要用于制作幻灯片或数据可视化。"
    )
    out = _truncate_text(desc, 60)

    assert len(out) <= 60
    assert "不要用于制作幻灯片或数据可视化。" in out


def test_truncation_does_not_duplicate_a_clause_already_in_the_head() -> None:
    desc = "Do not use for slide decks. " + "filler sentence here. " * 20
    out = _truncate_text(desc, 80)

    assert out.count("Do not use for slide decks.") == 1


def test_truncation_drops_the_clause_when_it_cannot_fit() -> None:
    desc = "Use for academic papers. " + "Do not use it for slide decks or plotting."
    out = _truncate_text(desc, 20)

    assert len(out) <= 20
    assert "Do not use" not in out


def test_truncation_without_a_negative_clause_is_unchanged() -> None:
    desc = "Short sentence. Too long for the limit here."
    assert _truncate_text(desc, 30) == "Short sentence."


# ── meta-skill guarantee (auto-trigger reads the description inline) ──────────


def _meta_desc(prompt: str, name: str) -> str:
    block = prompt.split(f"<name>{name}</name>", 1)[1].split("</skill>", 1)[0]
    if "<description>" not in block:
        return ""
    return block.split("<description>", 1)[1].split("</description>", 1)[0]


def test_meta_keeps_full_untruncated_description_when_nonmeta_degrade() -> None:
    # Budget too tight for everyone's description, but a meta-skill MUST still
    # carry its full text (auto-trigger decides whether to meta_invoke from it).
    meta_desc = (
        "Use this meta-skill when the user asks to draft or compile an academic "
        "paper or LaTeX manuscript. "
        + "Filler clause about orchestration. " * 8
        + "Do not use it for slide decks or generic plotting."
    )
    skills = [_skill("meta-paper-write", meta_desc, kind="meta")]
    skills += [_skill(f"plain-{i:02d}", "plain " * 50) for i in range(20)]
    out = SkillInjector().inject_skills("", skills, max_chars=4000)

    # Every name is listed — including the non-meta ones...
    assert out.count("</name>") == 21
    # ...and the meta description is the FULL text, negative clause intact.
    rendered = _meta_desc(out, "meta-paper-write")
    assert rendered == meta_desc
    assert "Do not use it for slide decks" in rendered


def test_all_names_outrank_meta_descriptions_when_names_alone_fit() -> None:
    # Names are the discovery floor: a tight-but-valid budget keeps every name
    # and lets a huge meta description go rather than dropping the name tail.
    meta = _skill("meta-huge", "M" * 2000, kind="meta")
    nonmetas = [_skill(f"s{i:02d}", "D" * 400) for i in range(40)]
    out = SkillInjector().inject_skills("", [meta] + nonmetas, max_chars=4000)

    assert out.count("</name>") == 1 + len(nonmetas)  # nobody dropped
    assert _meta_desc(out, "meta-huge") == ""  # description yields to names
    assert len(out) <= 4000  # hard ceiling still respected


def test_meta_dropped_to_name_only_only_when_descriptions_alone_overflow() -> None:
    # When the meta descriptions ALONE cannot fit, fall back to names (B/C);
    # the budget ceiling wins over the meta-description guarantee in that case.
    metas = [_skill(f"meta-{i}", "M " * 400, kind="meta") for i in range(3)]
    out = SkillInjector().inject_skills("", metas, max_chars=800)
    assert len(out) <= 800
    assert _meta_desc(out, "meta-0") == ""  # degraded to name-only


def test_budget_gradient_meta_then_all_descriptions() -> None:
    skills = [_skill("meta-x", "M " * 80, kind="meta")]
    skills += [_skill(f"s{i:02d}", "S " * 80) for i in range(15)]
    inj = SkillInjector()

    tight = inj.inject_skills("", skills, max_chars=2500)
    roomy = inj.inject_skills("", skills, max_chars=100_000)

    # Tight: every name survives, the meta description is filled first.
    assert tight.count("</name>") == 16
    assert _meta_desc(tight, "meta-x") != ""
    # Roomy: everyone described.
    assert roomy.count("<description>") == 16
    assert tight.count("<description>") < roomy.count("<description>")


# ── names-first contract (discovery must never depend on the budget) ─────────


def test_realistic_budget_keeps_every_eligible_name() -> None:
    # Regression for the 8000-char production budget that silently dropped the
    # tail of the index: every name must survive, even with 240-char descriptions.
    skills = [_skill(f"skill-{i:02d}", "D" * 240) for i in range(70)]
    out = SkillInjector().inject_skills("", skills, max_chars=8000)

    assert _names(out) == 70
    assert len(out) <= 8000


def test_render_is_deterministic_across_two_runs() -> None:
    skills = [_skill(f"skill-{i:02d}", "D" * 240) for i in range(70)]
    inj = SkillInjector()

    first = inj.inject_skills("", skills, max_chars=8000)
    second = inj.inject_skills("", skills, max_chars=8000)

    assert first == second
    assert {
        block.split("</name>")[0] for block in first.split("<name>")[1:]
    } == {block.split("</name>")[0] for block in second.split("<name>")[1:]}


def test_degraded_header_tells_model_to_call_skill_view() -> None:
    # Name-only entries must not look like the whole story: the header says the
    # full description is one skill_view call away.
    skills = [_skill(f"skill-{i:02d}", "D" * 240) for i in range(70)]
    out = SkillInjector().inject_skills("", skills, max_chars=8000)

    assert _DEGRADED_HINT in out
    assert "skill_view" in out


def test_when_to_use_renders_immediately_after_the_name() -> None:
    skill = _skill("xlsx", when_to_use="read, edit, or create Excel files")
    out = SkillInjector().inject_skills("", [skill], max_chars=100_000)

    assert "<name>xlsx</name>" in out
    assert "when_to_use: read, edit, or create Excel files" in out
    assert out.index("<name>xlsx</name>") < out.index("when_to_use:")


def test_every_skill_keeps_its_trigger_inside_the_default_budget() -> None:
    # 77 short names + 60-char triggers + meta descriptions must all fit at the
    # shipped default (12000), with no entry degraded to a bare name.
    skills = [
        _skill(f"s{i:02d}", "M " * 60, kind="meta", when_to_use="y" * 30)
        if i < 4
        else _skill(f"skill-{i:02d}", "long " * 100, when_to_use="x" * 30)
        for i in range(77)
    ]
    out = SkillInjector().inject_skills("", skills, max_chars=12000)

    assert _names(out) == 77
    assert out.count(" when_to_use: ") == 77
    assert _DEGRADED_HINT not in out
    assert len(out) <= 12000


def test_trigger_over_budget_degrades_to_bare_names_with_a_warning(monkeypatch) -> None:
    warnings: list[tuple[str, dict]] = []

    class _Recorder:
        def warning(self, event: str, **kw) -> None:
            warnings.append((event, kw))

    import opensquilla.skills.injector as injector_mod

    monkeypatch.setattr(injector_mod, "log", _Recorder())

    skills = [_skill(f"skill-{i:02d}", when_to_use="x" * 50) for i in range(40)]
    out = SkillInjector().inject_skills("", skills, max_chars=3000)

    assert _names(out) == 40  # names still all visible
    assert " when_to_use: " not in out  # triggers degraded, not silently mangled
    assert warnings and warnings[0][0] == "skills_injector.when_to_use_over_budget"


def test_unavailable_tools_are_rendered_not_hidden() -> None:
    # requires_tools that are missing annotate the entry instead of dropping it.
    from dataclasses import replace

    skill = replace(_skill("browser-use"), unavailable_tools=["browser"])
    out = SkillInjector().inject_skills("", [skill], max_chars=100_000)

    assert 'available="false"' in out
    assert 'missing_tools="browser"' in out
    assert "<name>browser-use</name>" in out
