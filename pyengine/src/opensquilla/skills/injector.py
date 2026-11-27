"""Injects active skill content into system prompts — full/compact modes."""

from __future__ import annotations

import re
from collections.abc import Callable

import structlog

from opensquilla.skills.types import SkillSpec

log = structlog.get_logger(__name__)

# Soft per-skill description budget for the inline index. Long descriptions are
# truncated to this many characters so one verbose entry can't crowd the whole
# <available_skills> block. 0 (or negative) disables truncation. kind="meta"
# entries are NEVER truncated (see _entry_lines): under auto-trigger the model
# decides whether to meta_invoke straight from this description, so its full
# positive AND negative ("do not use when…") triggers must survive intact.
DEFAULT_DESCRIPTION_LIMIT = 240

# Header preambles, kept as constants so every render path (full / compact /
# budgeted) emits byte-identical guidance and the meta instructions can't drift.
_FULL_META_LINE = (
    'Meta-skills (kind="meta"): When a kind="meta" entry clearly matches '
    "and the task benefits from multi-skill orchestration, prefer "
    '`meta_invoke(name="<name>")` over answering directly. Do not call '
    '`skill_view` for kind="meta" entries; call `meta_invoke` directly '
    "without preamble. The framework drives the multi-step DAG; do NOT "
    "call skill_view for sub-skills inside. On success the meta-skill's "
    "deliverable IS the assistant's reply for this turn — no further "
    "commentary needed."
)
_COMPACT_META_LINE = (
    'For kind="meta" entries: When a kind="meta" entry clearly matches '
    "and the task benefits from multi-skill orchestration, prefer "
    '`meta_invoke(name="<name>")` over answering directly. Do not call '
    '`skill_view` for kind="meta" entries; call `meta_invoke` directly '
    "without preamble. "
    "The framework runs the DAG and the deliverable is the turn reply."
)

# Emitted whenever the budget forced some entries down to name-only, so the
# model knows descriptions exist on demand instead of assuming the index is all
# there is. Kept as a constant so the wording is testable and can't drift.
_DEGRADED_HINT = (
    "Some entries below list only a skill name. Call "
    'skill_view(name="<skill_name>") to read the full description and '
    "instructions before using that skill."
)


def _escape_xml(s: str) -> str:
    return s.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")


_NEGATIVE_ROUTING_MARKERS = (
    "do not use",
    "don't use",
    "not for",
    "avoid using",
    "不要用于",
    "不适用于",
    "不要用",
)


def _negative_routing_clause(text: str) -> str:
    """Return the sentence stating when this skill must NOT be used, if any.

    The negative clause is the part of a description that prevents
    over-triggering; a plain head-cut silently deletes exactly that sentence
    when it sits at the end of a long description.
    """
    for sentence in re.split(r"(?<=[.!?。！？])\s*", text):
        lowered = sentence.casefold()
        if any(marker in lowered for marker in _NEGATIVE_ROUTING_MARKERS):
            return sentence.strip()
    return ""


def _cut_text(text: str, limit: int) -> str:
    """Boundary-safe head cut: sentence boundary, then word, then hard cut."""
    floor = max(1, limit // 4)
    # Latest sentence-ending punctuation within the window (ASCII + CJK). A clean
    # sentence end needs no ellipsis, so it may extend to the full limit.
    cut = -1
    for i, ch in enumerate(text[:limit]):
        if ch in ".。!！?？\n":
            cut = i + 1
    if cut >= floor:
        return text[:cut].strip()
    # Word / hard cut adds a one-char ellipsis, so leave room to stay <= limit.
    window = text[: limit - 1]
    space = window.rfind(" ")
    if space >= floor:
        return text[:space].rstrip() + "…"
    return window.rstrip() + "…"


def _truncate_text(text: str, limit: int) -> str:
    """Boundary-safe truncation of a RAW (pre-escape) description.

    Truncating the raw string and escaping afterwards guarantees we never sever
    an XML entity (``&amp;`` → ``&am``). We prefer a sentence boundary, fall
    back to a word boundary, and only then hard-cut.

    When the description carries a negative-routing sentence ("Do not use …",
    "不要用于 …"), that sentence is reserved inside the limit and appended to
    the kept head, so the model still sees when *not* to trigger the skill.
    """
    text = " ".join(text.split())
    if limit <= 0 or len(text) <= limit:
        return text
    clause = _negative_routing_clause(text)
    if clause and clause in text[:limit]:
        clause = ""
    budget = limit
    if clause:
        # Reserve the clause plus its separator. A long exclusion sentence is
        # shortened, not dropped: losing "NOT for: …" is exactly what makes a
        # skill over-trigger, so a clipped exclusion still beats none.
        if len(clause) + 8 > limit:
            clause = _cut_text(clause, max(40, limit // 2))
        if clause and len(clause) + 8 <= limit:
            budget = limit - len(clause) - 1
        else:
            clause = ""
    head = _cut_text(text, budget)
    if clause and clause not in head:
        candidate = f"{head} {clause}"
        if len(candidate) <= limit:
            return candidate
    return head


def _skill_location(skill: SkillSpec) -> str:
    if skill.file_path:
        return skill.file_path
    if skill.path is not None:
        return str(skill.path)
    return ""


GIST_LIMIT = 160


def _gist_text(description: str, limit: int = GIST_LIMIT) -> str:
    """Return the first sentence of a description, marked when truncated.

    The default prompt budget cannot afford full descriptions, but a bare
    trigger ("what is this for?") loses the exclusion sentence that stops a
    skill from over-triggering. ``_truncate_text`` already reserves that
    sentence; this wrapper adds the explicit truncation marker so the model
    knows the full text is one ``skill_view`` away.
    """
    full = " ".join((description or "").split())
    if not full:
        return ""
    gist = _truncate_text(full, limit)
    if len(gist) < len(full) and not gist.endswith("…"):
        gist = gist + "…"
    return gist


def _is_meta(skill: SkillSpec) -> bool:
    return getattr(skill, "kind", "skill") == "meta"


class SkillInjector:
    """Injects skill content into system prompts with budget control."""

    # ── shared rendering primitives ──────────────────────────────────────────

    def _header_lines(
        self, has_meta: bool, *, full: bool, degraded: bool = False
    ) -> list[str]:
        if full:
            lines = [
                "\n\n## Skills",
                "Skills are optional task playbooks. Use them only when a listed entry "
                "clearly matches the user's current request.",
                "Skill names are identifiers for `skill_view`; they are not callable tools.",
                "Review <available_skills> before answering.",
                'When one entry is clearly relevant, call skill_view(name="<skill_name>") '
                "to load that skill's instructions, then use only the tools available "
                "in this session.",
            ]
            if has_meta:
                lines.append(_FULL_META_LINE)
            lines.append("When no entry is relevant, answer without loading a skill.")
        else:
            lines = [
                "\n\nSkills are optional task playbooks for specific request types.",
                "Skill names are identifiers for `skill_view`; they are not callable tools.",
                'Call skill_view(name="<skill_name>") only when the current request '
                "matches a listed entry.",
            ]
            if has_meta:
                lines.append(_COMPACT_META_LINE)
        if degraded:
            lines.append(_DEGRADED_HINT)
        lines.append("")
        return lines

    def _entry_lines(
        self,
        skill: SkillSpec,
        *,
        with_desc: bool,
        desc_limit: int,
        with_location: bool,
    ) -> list[str]:
        attrs = self._skill_attrs(skill)
        lines = [f"  <skill{attrs}>", f"    <name>{_escape_xml(skill.name)}</name>"]
        when = getattr(skill, "when_to_use", "") or ""
        if when:
            lines.append(f"    when_to_use: {_escape_xml(when)}")
        if with_desc:
            # Never truncate meta descriptions — they drive the auto-trigger choice.
            limit = 0 if _is_meta(skill) else desc_limit
            description = _truncate_text(skill.description, limit)
            lines.append(f"    <description>{_escape_xml(description)}</description>")
        if with_location:
            location = _skill_location(skill)
            if location:
                lines.append(f"    <location>{_escape_xml(location)}</location>")
        lines.append("  </skill>")
        return lines

    @staticmethod
    def _skill_attrs(skill: SkillSpec) -> str:
        attrs = f' kind="{_escape_xml(getattr(skill, "kind", "skill"))}"'
        # A skill whose host tools are missing stays in the index (never
        # silently disappears) but is marked unusable for this session.
        missing_tools = getattr(skill, "unavailable_tools", None) or []
        if missing_tools:
            attrs += ' available="false"'
            attrs += f' missing_tools="{_escape_xml(",".join(missing_tools))}"'
        return attrs

    def _render_compact(
        self,
        system_prompt: str,
        skills: list[SkillSpec],
        *,
        described: set[int],
        include_when: bool,
        desc_limit: int,
        gists: dict[int, str] | None = None,
    ) -> str:
        """One line per skill: name, then ``when_to_use``, then any description.

        The budgeted path uses this form because it costs ~13 characters less
        per skill than the indented form — exactly the room the one-line trigger
        needs inside ``max_chars``.
        """
        visible = [s for s in skills if not s.disable_model_invocation]
        if not visible:
            return system_prompt
        gists = gists or {}
        has_meta = any(_is_meta(s) for s in visible)
        any_desc = any(id(s) in described or id(s) in gists for s in visible)
        # "Bare" = the entry carries neither a trigger nor a description, so the
        # header must tell the model the full text is one skill_view away.
        degraded = any(
            (not include_when or not (getattr(s, "when_to_use", "") or ""))
            and id(s) not in described
            and id(s) not in gists
            for s in visible
        )
        lines = self._header_lines(has_meta, full=any_desc, degraded=degraded)
        lines.append("<available_skills>")
        for s in visible:
            parts = [
                f"<skill{self._skill_attrs(s)}>",
                f"<name>{_escape_xml(s.name)}</name>",
            ]
            when = getattr(s, "when_to_use", "") or ""
            if include_when and when:
                parts.append(f" when_to_use: {_escape_xml(when)}")
            if id(s) in described:
                # Never truncate meta descriptions — auto-trigger reads them.
                limit = 0 if _is_meta(s) else desc_limit
                desc = _truncate_text(s.description, limit)
                if desc:
                    parts.append(f"<description>{_escape_xml(desc)}</description>")
            elif id(s) in gists:
                parts.append(f"<description>{_escape_xml(gists[id(s)])}</description>")
            parts.append("</skill>")
            lines.append("".join(parts))
        lines.append("</available_skills>")
        return system_prompt + "\n".join(lines)

    def _render(
        self,
        system_prompt: str,
        skills: list[SkillSpec],
        *,
        with_desc: Callable[[SkillSpec], bool],
        desc_limit: int,
        with_location: bool,
        degraded: bool = False,
    ) -> str:
        visible = [s for s in skills if not s.disable_model_invocation]
        if not visible:
            return system_prompt
        has_meta = any(_is_meta(s) for s in visible)
        any_desc = any(with_desc(s) for s in visible)
        lines = self._header_lines(has_meta, full=any_desc, degraded=degraded)
        lines.append("<available_skills>")
        for s in visible:
            lines.extend(
                self._entry_lines(
                    s,
                    with_desc=with_desc(s),
                    desc_limit=desc_limit,
                    with_location=with_location,
                )
            )
        lines.append("</available_skills>")
        return system_prompt + "\n".join(lines)

    # ── public modes ─────────────────────────────────────────────────────────

    def inject_full(
        self,
        system_prompt: str,
        skills: list[SkillSpec],
        *,
        desc_limit: int = 0,
        include_location: bool = True,
    ) -> str:
        """Full mode: name + (truncated) description for each skill."""
        return self._render(
            system_prompt,
            skills,
            with_desc=lambda _s: True,
            desc_limit=desc_limit,
            with_location=include_location,
        )

    def inject_compact(
        self,
        system_prompt: str,
        skills: list[SkillSpec],
        *,
        include_location: bool = True,
    ) -> str:
        """Compact mode: name only (saves tokens). Use skill_view to read full content."""
        return self._render(
            system_prompt,
            skills,
            with_desc=lambda _s: False,
            desc_limit=0,
            with_location=include_location,
        )

    def inject_skills(
        self,
        system_prompt: str,
        skills: list[SkillSpec],
        max_chars: int = 30_000,
        *,
        desc_limit: int = DEFAULT_DESCRIPTION_LIMIT,
        pinned_count: int = 0,
    ) -> str:
        """Fit skills into ``max_chars`` without ever dropping a skill name.

        Degradation order, each step cheaper than the last:

          A.  full — every skill described (meta untruncated / others truncated).
          B.  discovery floor — every skill's NAME plus its one-line
              ``when_to_use`` trigger ("what is this for?"), with meta
              descriptions kept in full. Entries without a trigger fall back to
              a best-effort description (``meta → pinned → rest``). If the
              trigger-bearing index itself overflows the budget, degrade to bare
              names and log a warning — never silently.
          C.  name-only, capped — only when the names themselves overflow: emit
              the largest run that FITS (pinned + meta reordered to the front) and
              log a warning. Realistic budgets never reach this level.

        Names are the discovery floor: an unrendered name cannot be discovered,
        while a missing description is recoverable via ``skill_view``. A trigger
        is the cheapest way to say *what* the skill is for, so it rides with the
        name. ``max_chars`` remains a HARD ceiling at every level. ``<location>``
        is omitted throughout — ``skill_view`` keys on the name, so the path is
        pure overhead here.
        """
        if not skills:
            return system_prompt
        visible = [s for s in skills if not s.disable_model_invocation]
        if not visible:
            return system_prompt

        def fits(rendered: str) -> bool:
            return len(rendered) - len(system_prompt) <= max_chars

        # A. everyone described.
        full = self._render(
            system_prompt,
            visible,
            with_desc=lambda _s: True,
            desc_limit=desc_limit,
            with_location=False,
        )
        if fits(full):
            return full

        # B. discovery floor: every NAME plus its one-line ``when_to_use``
        # trigger, with meta descriptions kept in full. Triggers are the cheap
        # layer that tells the model what a skill is for without paying for a
        # full description; only entries that have no trigger fall back to a
        # best-effort description. If the trigger-bearing index itself overflows,
        # degrade to bare names and SAY SO in the log — never silently.
        has_meta = any(_is_meta(s) for s in visible)
        meta_ids = {id(s) for s in visible if _is_meta(s)}
        described: set[int] = set(meta_ids)
        with_when = self._render_compact(
            system_prompt,
            visible,
            described=described,
            include_when=True,
            desc_limit=desc_limit,
        )
        if fits(with_when):
            remaining = max_chars - (len(with_when) - len(system_prompt))
            header_pending = not described  # first added description expands header
            priority = self._description_priority(visible, pinned_count)
            # B1. one-sentence gist for every entry with no full description, so
            # the default prompt still carries what the skill is ABOUT and any
            # "do not use …" exclusion. Pinned/meta first, then the rest. The
            # gist length steps down until every candidate fits; if even the
            # shortest does not, the greedy fill is kept and the drop is logged.
            candidates = [
                visible[idx]
                for idx in priority
                if id(visible[idx]) not in described and not _is_meta(visible[idx])
            ]
            gists: dict[int, str] = {}
            dropped_gists = 0
            best_effort: tuple[dict[int, str], int, bool] | None = None
            for gist_limit in (GIST_LIMIT, 120, 90):
                trial: dict[int, str] = {}
                trial_remaining = remaining
                trial_pending = header_pending
                for skill in candidates:
                    gist = _gist_text(skill.description, gist_limit)
                    if not gist:
                        continue
                    cost = 27 + len(_escape_xml(gist))  # <description>…</description>
                    if trial_pending:
                        cost += self._header_growth(has_meta)
                    if cost > trial_remaining:
                        continue
                    trial[id(skill)] = gist
                    trial_remaining -= cost
                    trial_pending = False
                best_effort = (trial, trial_remaining, trial_pending)
                if len(trial) == len(candidates):
                    break
            if best_effort is not None:
                gists, remaining, header_pending = best_effort
                dropped_gists = len(candidates) - len(gists)
            if dropped_gists:
                log.info(
                    "skills_injector.gist_budget_dropped",
                    dropped=dropped_gists,
                    total=len(candidates),
                    max_chars=max_chars,
                )
            # B2. spend what is left on full descriptions for the few entries that
            # carry no trigger at all (they have no other routing signal).
            for idx in priority:
                skill = visible[idx]
                if (
                    id(skill) in described
                    or id(skill) in gists
                    or (getattr(skill, "when_to_use", "") or "")
                ):
                    continue
                desc = _truncate_text(skill.description, desc_limit)
                if not desc:
                    continue
                cost = 27 + len(_escape_xml(desc))  # <description>…</description>
                if header_pending:
                    cost += self._header_growth(has_meta)
                if cost <= remaining:
                    described.add(id(skill))
                    remaining -= cost
                    header_pending = False
            if described != meta_ids or gists:
                return self._render_compact(
                    system_prompt,
                    visible,
                    described=described,
                    include_when=True,
                    desc_limit=desc_limit,
                    gists=gists,
                )
            return with_when

        names_only = self._render_compact(
            system_prompt,
            visible,
            described=set(),
            include_when=False,
            desc_limit=desc_limit,
        )
        if fits(names_only):
            log.warning(
                "skills_injector.when_to_use_over_budget",
                total=len(visible),
                rendered=len(visible),
                max_chars=max_chars,
            )
            return names_only

        # C. budget too small even for all names — emit the largest name-only run
        # that FITS the hard ceiling. Pinned + meta entries are reordered to the
        # front so they are the last to be dropped; nothing is forced past
        # max_chars (best may be 0 → the section is omitted). Level B already
        # guarantees every name at realistic budgets, so this only bites
        # pathologically small budgets — and it is logged, never silent.
        priority = list(range(min(max(pinned_count, 0), len(visible))))
        priority += [i for i, s in enumerate(visible) if _is_meta(s) and i not in priority]
        rest = [i for i in range(len(visible)) if i not in priority]
        ordered = [visible[i] for i in (*priority, *rest)]
        lo, hi, best = 1, len(ordered), 0
        while lo <= hi:
            mid = (lo + hi) // 2
            test = self._render(
                system_prompt,
                ordered[:mid],
                with_desc=lambda _s: False,
                desc_limit=desc_limit,
                with_location=False,
            )
            if fits(test):
                best = mid
                lo = mid + 1
            else:
                hi = mid - 1
        if best < len(ordered):
            log.warning(
                "skills_injector.names_capped",
                total=len(ordered),
                rendered=best,
                dropped=len(ordered) - best,
                max_chars=max_chars,
            )
        return self._render(
            system_prompt,
            ordered[:best],
            with_desc=lambda _s: False,
            desc_limit=desc_limit,
            with_location=False,
        )

    def _header_growth(self, has_meta: bool) -> int:
        """Extra characters the full (any-description) header costs."""
        compact = len("\n".join(self._header_lines(has_meta, full=False, degraded=True)))
        expanded = len("\n".join(self._header_lines(has_meta, full=True, degraded=True)))
        return max(0, expanded - compact)

    @staticmethod
    def _description_priority(visible: list[SkillSpec], pinned_count: int) -> list[int]:
        """Indices in the order descriptions should be attempted: meta → pinned → rest."""
        n = len(visible)
        order = [i for i in range(n) if _is_meta(visible[i])]
        pinned = min(max(pinned_count, 0), n)
        order += [i for i in range(pinned) if i not in order]
        order += [i for i in range(n) if i not in order]
        return order
