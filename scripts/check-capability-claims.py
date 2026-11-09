#!/usr/bin/env python3
"""Fail if the capability registry sells a symbol that no production code calls.

Why this exists
---------------
`core/src/domain/capabilities.rs` is the single source of truth for what Marguerite
claims it can do: the TUI and the desktop GUI both render their capability tree from
it. The registry carries a `maturity` field that separates `Real` from `Narrative`,
so a capability can be honestly labelled "pure story" -- but nothing ever checked the
*prose inside* the description.

The defect this gate catches is narrower and nastier than a `Narrative` row.
`mem.semantic` is marked `Real` and its description names `hybrid_retrieve`
("hybrid_retrieve 词法×向量加权检索 ... 含余弦/重排单测"). The function exists, is
`pub`, is re-exported from `memory/mod.rs`, and has three unit tests -- and has
**zero production call sites**. A reader, or an agent told to "use the hybrid memory
retrieval", gets a library that is on no chain, while the chain that actually runs
ranks by a different, deliberately measured policy.

So this gate counts references instead of trusting `pub`:

  * a symbol named in a capability description AND defined in this tree,
  * with no occurrence anywhere in `core/src` outside its own definition, its own
    `#[cfg(test)]` module, `use` re-exports, comments and string prose,
  * is a decorative claim -> FAIL, printing the cap id and the definition location.

The gate grew a second axis while this was being written up. `capabilities.rs` also
carries a DSH fusion ledger in comments: a markdown table declaring how many
`cap!("dsh.*")` rows each plugin manifest contributed, a 合计, and per-section
`// ··· 名称（N）` headers. Those are self-counts, and one of them was already a lie --
`dsh.market.upgrade` was registered without bumping either number, so the file declared
35 rows while holding 36. The registry total feeds `check-readme-claims.py` and the
READMEs' self-audit line, so a ledger that is off by one makes the whole counting chain
unreliable. `ledger_check` therefore verifies the *arithmetic* (not the naming) of that
block, and `--self-test` proves it can see a row that forgot to bump the numbers.

Deliberately conservative, because a gate that cries wolf gets loosened instead of
fixed:
  * symbols NOT defined in this tree are skipped -- `session_restorer`,
    `model_router` and friends live in the `supersedes` column and name other
    projects' code.
  * `mod` names are never audited: a Rust module is wired by declaration and
    consumed through `use` + path, both of which this gate strips by design, so a
    module would report "unused" no matter how much of the product runs through it.
  * only `fn` / `struct` / `enum` / `trait` / `const` / `static` / `type` count as
    definitions; struct fields such as `use_copilot` are not definitions, so prose
    about a config field is not mistaken for prose about our code.
  * a type that is merely constructed or named still counts as referenced -- the
    question is "does anything outside its own tests touch it", not "is it called".
  * the source is masked, not parsed-by-guess: comments, block comments (nested),
    string literals, raw strings (`r#"..."#`), byte strings and char literals
    (including `'"'`, which otherwise flips quote parity and swallows real code)
    are blanked to spaces. Blanking preserves length and newlines, so every reported
    line number still points at the line a reader will open.

Exit codes
----------
0  every in-tree symbol named by the registry has a production reference, every
   mechanism claim names a symbol that can be counted, AND the DSH fusion ledger's
   declared counts equal the rows it declares
1  at least one decorative claim (each printed with its evidence), a mechanism sold
   with nothing to check, or a ledger count that no longer matches the rows under it
2  could not verify (registry missing, parser broke, ledger block absent) -- never a pass
"""

from __future__ import annotations

import json
import re
import sys
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
REGISTRY = REPO_ROOT / "core" / "src" / "domain" / "capabilities.rs"
SRC_ROOT = REPO_ROOT / "core" / "src"
CHARTER = REPO_ROOT / "docs" / "persona" / "master-charter.yaml"
SCRIPT_REL = "scripts/check-capability-claims.py"

NEWLINE = chr(10)
BACKSLASH = chr(92)

# ── registry parsing ─────────────────────────────────────────────────────────
CAP_CALL = re.compile(r"(?<![0-9A-Za-z_])cap!\s*\(")
STRING_LIT = re.compile(r'"(?:[^"]*' + BACKSLASH + r'.)*?"|"[^"]*"')
IDENT = re.compile(r"[A-Za-z_][A-Za-z0-9_]{2,}")
TOKEN = re.compile(r"[A-Za-z_][A-Za-z0-9_]*")

# words that look like symbols but are vocabulary, not identifiers we own
RUST_KEYWORDS = {
    "and", "or", "not", "for", "with", "true", "false", "some", "none", "ok",
    "err", "pub", "fn", "let", "mod", "use", "struct", "enum", "impl", "self",
    "list", "add", "show", "search", "get", "set", "map", "vec", "box", "arc",
    "hash", "json", "yaml", "toml", "utf", "ascii", "http", "https", "unix",
    "windows", "linux", "macos", "openai", "deepseek", "hermes", "claude",
    "cursor", "codex", "qoder", "trae", "bloom", "opus", "api", "rpc", "tui",
    "gui", "webui", "cli", "mcp", "sql", "fts", "bm25", "rrf", "cjk", "utf8",
    "plan", "exec", "auto", "mode", "path", "file", "line", "name", "type",
    "kind", "size", "time", "cost", "form", "step", "task", "term", "text",
}

# ── definitions ──────────────────────────────────────────────────────────────
DEF_PREFIX = r"(?:pub(?:\([^)]*\))?|default|unsafe|async|extern|auto)[ \t]+"
DEF_RE = re.compile(
    r"^[ \t]*(?:" + DEF_PREFIX + r")*?(fn|struct|enum|trait|const|static|type|union)[ \t]+([A-Za-z_][A-Za-z0-9_]*)",
    re.M,
)
USE_START = re.compile(r"^[ \t]*(?:(?:pub|crate)[ \t]+)?use[ \t]")
CFG_TEST_ATTR = re.compile(r"^[ \t]*#\[[ \t]*cfg\([^\]]*test[^\]]*\)[ \t]*\]?[ \t]*$")
ATTR_LINE = re.compile(r"^[ \t]*#\[[ \t]*(?:cfg|test|allow|expect|deprecated|repr|derive)\b")
ITEM_AFTER_ATTR = re.compile(
    r"^[ \t]*(?:(?:pub|crate|async|unsafe|default|const|static|mut)[ \t]+)*"
    r"(mod|use|fn|impl|struct|enum|trait|type|union|macro_rules!)\b"
)


def read(path: Path) -> str:
    return path.read_text(encoding="utf-8", errors="replace")


def blank_range(out: list[str], start: int, end: int) -> None:
    """Blank [start, end) to spaces, keeping every newline."""
    for k in range(start, min(end, len(out))):
        out[k] = "".join(NEWLINE if c == NEWLINE else " " for c in out[k])


def mask_comments_and_literals(text: str) -> str:
    """Blank comments and literal *contents*; length, offsets and lines are kept.

    One pass, because each naive shortcut has already bitten here: matching `"..."`
    with a regex flips parity on a `'"'` char literal, and finding `//` inside a
    string deletes the rest of a line of code.
    """
    s = text
    n = len(s)
    out = list(s)
    i = 0
    block_depth = 0
    while i < n:
        c = s[i]
        if block_depth:
            if s.startswith("*/", i):
                block_depth -= 1
                out[i] = out[i + 1] = " "
                i += 2
                continue
            if s.startswith("/*", i):
                block_depth += 1
                out[i] = out[i + 1] = " "
                i += 2
                continue
            out[i] = " " if c != NEWLINE else c
            i += 1
            continue
        if c == "/" and s.startswith("//", i):
            j = s.find(NEWLINE, i)
            j = n if j < 0 else j
            for k in range(i, j):
                out[k] = " "
            i = j
            continue
        if c == "/" and s.startswith("/*", i):
            block_depth = 1
            out[i] = out[i + 1] = " "
            i += 2
            continue
        if c == "'":
            # char literal vs lifetime. A char body is one char, or a backslash
            # escape -- `'"'` has to be recognised here, or the double quote inside
            # it flips string parity and the rest of the file is blanked away
            j = i + 1
            if j < n and s[j] == BACKSLASH:
                j += 2
            elif j < n:
                j += 1
            if j < n and s[j] == "'":
                for k in range(i + 1, j):
                    out[k] = " "
                i = j + 1
                continue
            i += 1
            continue
        if c == '"':
            j = i + 1
            while j < n:
                if s[j] == BACKSLASH:
                    j += 2
                    continue
                if s[j] == '"':
                    break
                j += 1
            for k in range(i + 1, min(j, n)):
                if out[k] != NEWLINE:
                    out[k] = " "
            i = min(j, n) + 1
            continue
        if c in "rb" and i + 1 < n and (s[i + 1] == '"' or s[i + 1] == "#"):
            k = i + 1
            if s[k] == "#":
                while k < n and s[k] == "#":
                    k += 1
            if k < n and s[k] == '"':
                hashes = k - (i + 1) if s[i + 1] == "#" else 0
                closer = '"' + "#" * hashes
                end = s.find(closer, k + 1)
                if end < 0:
                    i = k + 1
                    continue
                for x in range(k + 1, end):
                    if out[x] != NEWLINE:
                        out[x] = " "
                i = end + len(closer)
                continue
        i += 1
    return "".join(out)


def mask_cfg_test_items(masked: str) -> str:
    """Blank `#[cfg(test)]`-gated items: their tests must not count as callers."""
    lines = masked.split(NEWLINE)
    out = list(lines)
    i = 0
    while i < len(lines):
        if CFG_TEST_ATTR.match(lines[i]):
            j = i + 1
            while j < len(lines) and (not lines[j].strip() or ATTR_LINE.match(lines[j])):
                j += 1
            if j < len(lines):
                kind = ITEM_AFTER_ATTR.match(lines[j])
                kw = kind.group(1) if kind else ""
                if kw:
                    if lines[j].lstrip().startswith(("mod", "use", "fn", "impl")) and (
                        ";" in lines[j] and "{" not in lines[j]
                    ):
                        blank_range(out, i, j + 1)  # one-line declaration
                        i = j + 1
                        continue
                    depth = 0
                    seen_brace = False
                    k = j
                    while k < len(lines):
                        depth += lines[k].count("{") - lines[k].count("}")
                        if "{" in lines[k]:
                            seen_brace = True
                        if ";" in lines[k] and not seen_brace:
                            break
                        if seen_brace and depth <= 0:
                            break
                        k += 1
                    blank_range(out, i, min(k + 1, len(lines)))
                    i = k + 1
                    continue
            i = j if j > i else i + 1
            continue
        i += 1
    return NEWLINE.join(out)


def mask_use_statements(masked: str) -> str:
    """Blank whole `use` trees -- a re-export is not a caller.

    `use` trees span lines (`pub use self::compact::{a, b, hybrid_retrieve,};`), so
    they are consumed to the terminating `;` at brace depth 0 instead of line by
    line, or the symbol on the inner line would be counted as a reference.
    """
    lines = masked.split(NEWLINE)
    out = list(lines)
    i = 0
    while i < len(lines):
        if USE_START.match(lines[i]):
            depth = 0
            k = i
            while k < len(lines):
                depth += lines[k].count("{") - lines[k].count("}")
                if ";" in lines[k] and depth <= 0:
                    break
                k += 1
            blank_range(out, i, min(k + 1, len(lines)))
            i = k + 1
            continue
        i += 1
    return NEWLINE.join(out)


def code_view(text: str) -> str:
    """The file with everything that is not executable structure blanked out."""
    masked = mask_comments_and_literals(text)
    masked = mask_cfg_test_items(masked)
    return mask_use_statements(masked)


def split_top_level(args: str) -> list[str]:
    """Split macro args on commas that are not nested in parens/brackets/strings."""
    out, buf, depth, i = [], [], 0, 0
    while i < len(args):
        c = args[i]
        if c == '"':
            j = i + 1
            while j < len(args):
                if args[j] == BACKSLASH:
                    j += 2
                    continue
                if args[j] == '"':
                    break
                j += 1
            buf.append(args[i : j + 1])
            i = j + 1
            continue
        if c in "([{":
            depth += 1
        elif c in ")]}":
            if depth == 0:
                break  # the closing paren of the cap! call itself
            depth -= 1
        if c == "," and depth == 0:
            out.append("".join(buf).strip())
            buf = []
            i += 1
            continue
        buf.append(c)
        i += 1
    if buf:
        out.append("".join(buf).strip())
    return out


def parse_capabilities(text: str) -> list[dict]:
    """Every `cap!(...)` row in the registry: {id, name, desc, maturity, line}."""
    caps = []
    for m in CAP_CALL.finditer(text):
        head = text[m.end() : m.end() + 2].lstrip()
        if not head.startswith('"'):
            continue  # the macro's own arms, and any non-quoted first arg
        args = split_top_level(text[m.end() :])
        if len(args) < 5:
            continue
        literals = STRING_LIT.findall(" ".join(args))
        if not literals:
            continue
        desc = max(literals, key=len)[1:-1]  # ids and names are short and paren-free
        maturity = args[5].strip() if len(args) >= 6 else ""
        if maturity not in ("Real", "Partial", "Narrative"):
            maturity = "?"
        caps.append(
            {
                "id": literals[0][1:-1],
                "name": literals[1][1:-1] if len(literals) > 1 else "",
                "desc": desc,
                "maturity": maturity,
                "line": text[: m.start()].count(NEWLINE) + 1,
            }
        )
    return caps


# ── the registry's own arithmetic ────────────────────────────────────────────
# `capabilities.rs` carries a DSH fusion ledger: a markdown table in comments that
# declares how many `cap!("dsh.*")` rows each plugin manifest contributed, a 合计,
# and per-section `// ··· 名称（N）` headers. Those are self-counts, i.e. exactly the
# kind of claim that rots the moment someone adds a row. Found live: `dsh.market.upgrade`
# was registered without bumping either number, so the file declared 35 while holding 36.
SECTION_HEADER = re.compile(r"^//+\s*···\s*(.+?)（(\d+)）")
LEDGER_CELL = re.compile(r"^//+\s*\|(.+)\|\s*$")
# the two rows of the markdown table that carry no counts (a header and a separator),
# spelled once here and reused by the fixtures so they describe the real shape
LEDGER_HEADER_ROW = "// | 来源插件 | 条数 |"
LEDGER_SEP_ROW = "// |---|---|"


def ledger_check(text: str, dsh_total: int):
    """(problems, measurable) for the ledger's declared counts vs the rows it describes.

    Deliberately does NOT try to map a table row to a section by name (`dsh-pet-whale`
    vs `鲸鱼娘桌宠` has no shared token) -- it checks the four arithmetic invariants that
    hold regardless of naming, which is enough to catch an un-bumped row while staying
    immune to renaming a section label.
    """
    lines = text.split(NEWLINE)
    declared: list[tuple[str, int, int]] = []
    declared_total = None
    sections: list[tuple[str, int, int]] = []
    for idx, raw in enumerate(lines, start=1):
        s = raw.strip()
        m = SECTION_HEADER.match(s)
        if m:
            sections.append((m.group(1).strip(), int(m.group(2)), idx))
            continue
        m = LEDGER_CELL.match(s)
        if not m:
            continue
        cells = [c.strip() for c in m.group(1).split("|")]
        if len(cells) != 2 or not cells[1].isdigit() or set(cells[0]) <= set("-: "):
            continue
        if "合计" in cells[0]:
            declared_total = (int(cells[1]), idx)
        else:
            declared.append((cells[0], int(cells[1]), idx))

    if not declared or declared_total is None or not sections:
        return ["ledger block could not be parsed"], False

    problems = []
    row_sum = sum(n for _, n, _ in declared)
    if row_sum != declared_total[0]:
        problems.append(
            f"ledger table rows sum to {row_sum}, but 合计 (line {declared_total[1]}) says {declared_total[0]}"
        )
    if declared_total[0] != dsh_total:
        problems.append(
            f'ledger 合计 declares {declared_total[0]} rows, but the registry holds {dsh_total} cap!("dsh.*") rows'
        )
    if len(declared) != len(sections):
        problems.append(
            f"ledger table lists {len(declared)} manifests, but the registry has {len(sections)} `···` sections"
        )
    measured_total = 0
    for k, (label, n, idx) in enumerate(sections):
        end = sections[k + 1][2] - 1 if k + 1 < len(sections) else len(lines)
        measured = sum(1 for ln in lines[idx:end] if ln.strip().startswith('cap!("dsh.'))
        measured_total += measured
        if measured != n:
            problems.append(
                f"section `··· {label}（{n}）` at line {idx} actually holds {measured} dsh rows"
            )
    if measured_total != dsh_total:
        problems.append(
            f"sections between them contain {measured_total} dsh rows, but the registry holds "
            f"{dsh_total} -- a dsh row lives outside the ledger region"
        )
    return problems, True


# ── mechanism claims need a countable symbol ────────────────────────────────
# The symbol axis above only audits identifiers the prose *names*. Five rows of the
# DSH ledger sold a mechanism without naming one, and every one of them was false:
# "PreToolUse 钩子自动注入" and "PostToolUse 自动累计" both rest on `install_dsh_bridges`,
# which is re-exported and unit-tested but called by no production path; "sidebar_open_path
# 状态供渲染消费" names a field that only a `#[test]` reads (the 6 DSH renderers in
# `dsh_slots.rs` are never handed to `register_builtins`); "含 SKILL_SCAN 二次签名校验"
# describes a scanner that `market_install` never touches; "对应 upstream 0.1.0-rc.7"
# pinned a version of a directory `.gitignore` excludes, so nobody cloning can check it.
# A clause that asserts one of these mechanisms therefore has to name something this
# gate can count -- a definition with a reference. Negated clauses ("未接入", "从未注册")
# are the honest shape and stay untouched.
MECHANISM_CLAIM = re.compile(
    r"钩子|自动注入|自动累计|自动加载|自动落盘"
    r"|供[^；;，,。]{0,12}消费|供[^；;，,。]{0,12}渲染"
    r"|二次[^；;，,。]{0,6}校验|upstream|随仓库发布"
)
NEGATED = re.compile(r"未|无|没有|从未|不成立|零实现|不在|不随|无法|不可")
CLAUSE_SPLIT = re.compile(r"[；;，,。]|\s-\s")


def mechanism_problems(desc: str, defined: set) -> list:
    """Clauses that assert a mechanism while naming no auditable symbol."""
    problems = []
    for clause in CLAUSE_SPLIT.split(desc):
        hit = MECHANISM_CLAIM.search(clause)
        if not hit or NEGATED.search(clause):
            continue
        if not any(tok in defined for tok in IDENT.findall(clause)):
            problems.append(hit.group(0))
    return problems


# ── charter-driven external claims (F9) and routing contract (P11) ──────────
ROUTING_REL = "core/src/agent/sparse_activation.rs"


def charter_block(text: str, rule_id: str) -> str:
    """Return one principle/forbidden item without requiring a YAML dependency."""
    start = re.search(rf'(?m)^  - id: "{re.escape(rule_id)}"[ \t]*$', text)
    if not start:
        raise ValueError(f"charter rule {rule_id} is missing")
    following = re.search(r'(?m)^  - id: "[^"]+"[ \t]*$', text[start.end():])
    end = start.end() + following.start() if following else len(text)
    return text[start.end():end]


def yaml_field(block: str, name: str) -> str:
    match = re.search(rf"(?m)^      {re.escape(name)}:[ \t]*(.*?)[ \t]*$", block)
    if not match:
        raise ValueError(f"enforcement.{name} is missing")
    return match.group(1)


def yaml_string(block: str, name: str) -> str:
    value = json.loads(yaml_field(block, name))
    if not isinstance(value, str):
        raise ValueError(f"enforcement.{name} must be a string")
    return value


def yaml_json(block: str, name: str):
    # The charter deliberately uses JSON flow syntax for machine-read arrays/maps.
    return json.loads(yaml_field(block, name))


def binding_problems(block: str, rule_id: str) -> list[str]:
    """The charter points at this script; this script refuses any other binding."""
    problems = []
    try:
        if yaml_string(block, "level") != "hard_gate":
            problems.append(f"{rule_id} enforcement.level must be hard_gate")
        if yaml_string(block, "event_tag") != rule_id:
            problems.append(f"{rule_id} enforcement.event_tag must be {rule_id}")
        if yaml_string(block, "script") != SCRIPT_REL:
            problems.append(f"{rule_id} enforcement.script must be {SCRIPT_REL}")
    except (ValueError, json.JSONDecodeError) as exc:
        problems.append(f"{rule_id} binding is unreadable: {exc}")
    return problems


def parse_routing_contract(source: str) -> dict:
    core = re.search(
        r"pub const CORE_TOOL_NAMES:\s*&\[&str\]\s*=\s*&\[(.*?)\]\s*;", source, re.S
    )
    if not core:
        raise ValueError("CORE_TOOL_NAMES could not be parsed")
    top = dict(re.findall(r"pub const TOP_K_(SKILLS|TOOLS):\s*usize\s*=\s*(\d+)\s*;", source))
    if set(top) != {"SKILLS", "TOOLS"}:
        raise ValueError("TOP_K_SKILLS/TOP_K_TOOLS could not be parsed")
    return {
        "core_tool_names": re.findall(r'"([^"]+)"', core.group(1)),
        "top_k_skills": int(top["SKILLS"]),
        "top_k_tools": int(top["TOOLS"]),
    }


def parse_p11_charter(block: str) -> dict:
    contract = {
        "core_tool_names": yaml_json(block, "core_tool_names"),
        "top_k_skills": yaml_json(block, "top_k_skills"),
        "top_k_tools": yaml_json(block, "top_k_tools"),
        "explanation": yaml_string(block, "explanation"),
    }
    if not isinstance(contract["core_tool_names"], list) or not all(
        isinstance(name, str) and name for name in contract["core_tool_names"]
    ):
        raise ValueError("P11 core_tool_names must be a non-empty string list")
    if not contract["core_tool_names"]:
        raise ValueError("P11 core_tool_names must not be empty")
    for key in ("top_k_skills", "top_k_tools"):
        if not isinstance(contract[key], int) or contract[key] < 1:
            raise ValueError(f"P11 {key} must be a positive integer")
    return contract


def p11_problems(source: str, block: str) -> list[str]:
    """Rust is the routing truth; both YAML data and its prose must move with it."""
    try:
        if yaml_string(block, "routing_source") != ROUTING_REL:
            return [f"P11 routing_source must stay {ROUTING_REL}"]
        expected = parse_p11_charter(block)
        actual = parse_routing_contract(source)
    except (ValueError, json.JSONDecodeError) as exc:
        return [f"P11 contract is unreadable: {exc}"]

    problems = []
    for key, label in (
        ("core_tool_names", "CORE_TOOL_NAMES"),
        ("top_k_skills", "TOP_K_SKILLS"),
        ("top_k_tools", "TOP_K_TOOLS"),
    ):
        if actual[key] != expected[key]:
            problems.append(
                f"P11 {label} 未同步：Rust={actual[key]!r}；YAML={expected[key]!r}"
            )
    explanation = expected["explanation"]
    for name in sorted(set(actual["core_tool_names"]) | set(expected["core_tool_names"])):
        if name not in explanation:
            problems.append(f"P11 explanation 未同步：缺少核心工具 {name}")
    for key, label in (("top_k_skills", "TOP_K_SKILLS"), ("top_k_tools", "TOP_K_TOOLS")):
        for value in {actual[key], expected[key]}:
            if f"{label}={value}" not in explanation:
                problems.append(f"P11 explanation 未同步：缺少 {label}={value}")
    expected_count = len(expected["core_tool_names"])
    if f"常驻核心 {expected_count} 个" not in explanation:
        problems.append(f"P11 explanation 未同步：缺少常驻核心 {expected_count} 个")
    return problems


CLAIM_VERB = r"(?:支持|实现了?|supports?|implements?|implemented)"
BACKTICK_CLAIM = re.compile(CLAIM_VERB + r"\s*`([^`\n]+)`", re.I)
BARE_CLAIM = re.compile(
    CLAIM_VERB
    + r"\s*(`?)([A-Za-z_][A-Za-z0-9_]*(?:\.[A-Za-z_][A-Za-z0-9_]*)+"
    r"|[A-Za-z_][A-Za-z0-9_]*_[A-Za-z0-9_]*)\1",
    re.I,
)
DOTTED_SYMBOL = re.compile(r"[A-Za-z_][A-Za-z0-9_]*(?:\.[A-Za-z_][A-Za-z0-9_]*)+")
FUNCTION_SYMBOL = re.compile(r"[A-Za-z_][A-Za-z0-9_]*_[A-Za-z0-9_]*")
COMMAND_SYMBOL = re.compile(r"[a-z][a-z0-9_-]*(?: [a-z][a-z0-9_-]+)+")


def symbol_shaped(value: str) -> bool:
    return any(pattern.fullmatch(value) for pattern in (DOTTED_SYMBOL, FUNCTION_SYMBOL, COMMAND_SYMBOL))


def external_claims(text: str) -> list[tuple[int, str]]:
    """Only symbol-shaped X is machine-checkable; natural-language features stay editorial."""
    found: set[tuple[int, str]] = set()
    for line_number, line in enumerate(text.split(NEWLINE), start=1):
        for match in BACKTICK_CLAIM.finditer(line):
            symbol = match.group(1).strip()
            if symbol_shaped(symbol):
                found.add((line_number, symbol))
        for match in BARE_CLAIM.finditer(line):
            found.add((line_number, match.group(2)))
    return sorted(found)


def external_claim_problems(
    text: str, doc_name: str, known: set[str], allowlist: dict
) -> tuple[list[str], int, set[str]]:
    problems = []
    claims = external_claims(text)
    used: set[str] = set()
    for line_number, symbol in claims:
        if symbol in known:
            continue
        key = f"{doc_name}:{symbol}"
        if key in allowlist:
            reason = allowlist[key]
            if isinstance(reason, str) and reason.strip():
                used.add(key)
                continue
            problems.append(f"{doc_name}:{line_number}: [F9] 白名单条目 {key} 缺少逐条解释")
            continue
        problems.append(
            f"{doc_name}:{line_number}: [F9] 支持/实现宣称 `{symbol}` 缺少可数符号 "
            "(RPC 名、函数名、命令名或生产引用)"
        )
    return problems, len(claims), used


def known_external_symbols(caps: list[dict], references: dict[str, list[str]]) -> set[str]:
    """Countable public symbols: real capabilities, wired functions, RPC and CLI names."""
    known = {cap["id"] for cap in caps if cap["maturity"] in ("Real", "Partial")}
    known.update(symbol for symbol, callers in references.items() if callers)

    # RPC means a publicly declared method, not an arbitrary dotted filename/string.
    protocol = SRC_ROOT / "gateway" / "protocol.rs"
    if protocol.is_file():
        text = read(protocol)
        declared = re.search(
            r"pub const SUPPORTED_METHODS[^=]*=\s*&\[(.*?)\]\s*;", text, re.S
        )
        if declared:
            known.update(re.findall(r'"([A-Za-z][A-Za-z0-9_]*(?:\.[A-Za-z0-9_-]+)+)"', declared.group(1)))
    pyengine = REPO_ROOT / "pyengine" / "src"
    if pyengine.is_dir():
        decorator = re.compile(r'@_d\.method\(\s*"([A-Za-z][A-Za-z0-9_]*(?:\.[A-Za-z0-9_]+)+)"')
        for path in pyengine.rglob("*.py"):
            if path.is_file() and "tests" not in path.parts:
                known.update(decorator.findall(read(path)))

    # CLI names are counted only in the real CLI implementation tree.
    cli = SRC_ROOT / "cli"
    literal_command = re.compile(r"[\"']([a-z][a-z0-9_-]*(?: [a-z][a-z0-9_-]+)+)[\"']")
    if cli.is_dir():
        for path in cli.rglob("*.rs"):
            if path.is_file():
                known.update(match for match in literal_command.findall(read(path)) if symbol_shaped(match))
    return known


# ── self-test ────────────────────────────────────────────────────────────────
# Both masking bugs this gate replaced were silent-overreach bugs: the first
# `#[cfg(test)]` in a 6.4k-line file was an attribute on a `use` statement, and the
# scanner read "the next {" as the start of a test module -- so it deleted half of
# `orchestration/mod.rs` and reported three wired functions as dead. A quote-parity
# slip on a `'"` char literal did the same damage from the other side. Neither would
# have been visible as anything but a wrong answer, so the mask layer carries its
# own assertions: `--self-test` fails if a fixture regresses, before the registry is
# ever consulted. The ledger fixtures earn their keep the same way -- a count-checker
# that cannot see a deliberately un-bumped row would print `[PASS]` for a lie, and that
# is exactly the shape the real registry happened to be in.
def L(*lines: str) -> str:
    """A Rust snippet from source lines -- keeps the fixtures free of escape soup."""
    return NEWLINE.join(lines) + NEWLINE


Q = chr(34)  # a double quote, spelled out so fixtures can embed `"` and `r"{"`

SELF_TEST = [
    # (name, source, expectation on the masked view)
    (
        "cfg(test) on a use statement must not swallow later code",
        L("#[cfg(test)]", "use crate::research::MockResearchLlm;", "fn wired() { target_call(); }"),
        lambda v: "target_call" in v and "MockResearchLlm" not in v,
    ),
    (
        "cfg(test) module body is blanked",
        L(
            "fn wired() { target_call(); }",
            "#[cfg(test)]",
            "mod tests {",
            "    fn t() { dead_call(); }",
            "}",
        ),
        lambda v: "target_call" in v and "dead_call" not in v,
    ),
    (
        "char literal double-quote keeps quote parity",
        L("fn wired() { let c = '" + Q + "'; target_call(); }"),
        lambda v: "target_call" in v,
    ),
    (
        "line comment prose is not a reference",
        L("fn wired() { target_call(); }", "// mentions dead_call here"),
        lambda v: "target_call" in v and "dead_call" not in v,
    ),
    (
        "multi-line use tree is not a reference",
        L(
            "pub use self::compact::{",
            "    alpha_one,",
            "    dead_call,",
            "};",
            "fn wired() { target_call(); }",
        ),
        lambda v: "target_call" in v and "dead_call" not in v,
    ),
    (
        "braces inside a raw string do not confuse block scanning",
        L(
            "#[cfg(test)]",
            "mod tests {",
            "    fn t() { let s = r" + Q + "{" + Q + "; }",
            "}",
            "fn wired() { target_call(); }",
        ),
        lambda v: "target_call" in v,
    ),
    (
        "string contents are blanked, code is not",
        L("fn wired() { log(" + Q + "dead_call is mentioned here" + Q + "); target_call(); }"),
        lambda v: "target_call" in v and "dead_call" not in v,
    ),
]


def ledger_src(table: list[int], total: int, per: list[tuple[str, int, int]]) -> str:
    """A registry fragment: `table`/`total` are the printed ledger numbers, `per` lists
    (label, declared N, actual rows) for each `···` section. Keeps the fixtures from
    hard-coding a wall of Chinese prose just to have something to count."""
    out = [LEDGER_HEADER_ROW, LEDGER_SEP_ROW]
    for i, n in enumerate(table):
        out.append("// | dsh-m%i | %d |" % (i, n))
    out.append("// | 合计 | %d |" % total)
    for label, declared, actual in per:
        out.append("")
        out.append("// ··· %s（%d）" % (label, declared))
        for k in range(actual):
            out.append("cap!(" + Q + "dsh." + label + str(k) + Q + ", Real),")
    return NEWLINE.join(out) + NEWLINE


# (name, fragment, dsh rows the caller says the registry holds, expectation)
LEDGER_TEST = [
    (
        "a ledger whose numbers all agree passes",
        ledger_src([4, 2], 6, [("core", 4, 4), ("mod", 2, 2)]),
        6,
        lambda problems, ok: ok and problems == [],
    ),
    (
        "a row registered without bumping the counts is named, twice",
        # the live bug: dsh.market.upgrade landed, the section header and 合计 did not move
        ledger_src([4, 2], 6, [("core", 4, 5), ("mod", 2, 2)]),
        7,
        lambda problems, ok: ok
        and any("core" in p and "holds 5" in p for p in problems)
        and any("合计" in p for p in problems),
    ),
    (
        "合计 disagreeing with its own table rows is caught even when the registry agrees",
        ledger_src([4, 3], 6, [("core", 4, 4), ("mod", 3, 3)]),
        7,
        lambda problems, ok: ok and any("sum to 7" in p for p in problems),
    ),
    (
        "one manifest row without a matching section is caught",
        ledger_src([4, 2, 1], 7, [("core", 4, 4), ("mod", 3, 3)]),
        7,
        lambda problems, ok: ok and any("lists 3 manifests" in p for p in problems),
    ),
    (
        "a dsh row that sits above every ··· section is caught",
        # this is the shape a row takes when someone registers it outside the ledger:
        # no section claims it, so only the cross-check against the registry can see it
        L(
            LEDGER_HEADER_ROW,
            LEDGER_SEP_ROW,
            "// | dsh-m0 | 5 |",
            "// | 合计 | 5 |",
            'cap!("dsh.stray", Real),',
            "",
            "// ··· core（4）",
            'cap!("dsh.c0", Real),',
            'cap!("dsh.c1", Real),',
            'cap!("dsh.c2", Real),',
            'cap!("dsh.c3", Real),',
        ),
        5,
        lambda problems, ok: ok and any("outside the ledger region" in p for p in problems),
    ),
    (
        "no ledger block at all reports unmeasurable, never green",
        "fn wired() { target_call(); }" + NEWLINE,
        0,
        lambda problems, ok: ok is False,
    ),
]

# The mechanism axis is pure prose logic, so its fixtures are descriptions rather
# than Rust: each one is a copy that shipped in the registry, plus the symbol set the
# clause is allowed to name. `caught` means "this clause sells a mechanism nobody can
# count", which is how all five DSH rows read before this batch fixed them.
MECHANISM_TEST = [
    (
        "a hook claim that names no symbol is caught",
        "图片→自然语言描述；复用 Marguerite vision/modlens，PreToolUse 钩子自动注入",
        set(),
        True,
    ),
    (
        "the same claim passes once it names the function on its real chain",
        "图片→自然语言描述：复用 `modlens_analyze` 臂（vision/modlens 版面 + OCR 链路）",
        {"modlens_analyze"},
        False,
    ),
    (
        "「供渲染消费」with a field nobody reads is caught",
        "在侧边栏聚焦并展开指定 path 的节点（切文件树 + sidebar_open_path 状态供渲染消费）",
        set(),
        True,
    ),
    (
        "a negated mechanism clause is the honest shape and passes",
        "DSH 侧「钩子自动注入」那条路未接进生产链路",
        set(),
        False,
    ),
    (
        "an external version pin of a directory that is not shipped is caught",
        "查询集成的 DSH 二创版本号（对应 upstream 0.1.0-rc.7）",
        set(),
        True,
    ),
    (
        "二次校验 without a named checker is caught",
        "按名称安装/校验 manifest；含 SKILL_SCAN 二次签名校验",
        set(),
        True,
    ),
]


def self_test() -> int:
    bad = 0
    for name, src, ok in SELF_TEST:
        view = code_view(src)
        # length and line count must survive masking, or reported line numbers lie
        shape_ok = len(view) == len(src) and view.count(NEWLINE) == src.count(NEWLINE)
        if ok(view) and shape_ok:
            print(f"  [PASS] {name}")
        else:
            bad = 1
            print(f"  [FAIL] {name} (shape preserved: {shape_ok})")
            print("         masked view was:")
            for line in view.split(NEWLINE):
                print(f"         |{line}")
    if bad:
        print("[FAIL] mask layer self-test")
        return 1
    print(f"[PASS] mask layer self-test ({len(SELF_TEST)} fixtures)")
    for name, src, dsh_total, expect in LEDGER_TEST:
        problems, measurable = ledger_check(src, dsh_total)
        if expect(problems, measurable):
            print(f"  [PASS] {name}")
        else:
            bad = 1
            print(f"  [FAIL] {name} -> measurable={measurable} problems={problems}")
    if bad:
        print("[FAIL] ledger self-test")
        return 1
    print(f"[PASS] ledger arithmetic self-test ({len(LEDGER_TEST)} fixtures)")
    for name, desc, defined, caught in MECHANISM_TEST:
        problems = mechanism_problems(desc, defined)
        if bool(problems) == caught:
            print(f"  [PASS] {name}")
        else:
            bad = 1
            print(f"  [FAIL] {name} -> problems={problems} expected_caught={caught}")
    if bad:
        print("[FAIL] mechanism-claim self-test")
        return 1
    print(f"[PASS] mechanism-claim self-test ({len(MECHANISM_TEST)} fixtures)")

    f9_checks = {}
    problems, count, _ = external_claim_problems("支持 xxx.unknown", "README.zh-Hans.md", set(), {})
    f9_checks["unknown external symbol is rejected"] = (
        count == 1 and any("缺少可数符号" in problem for problem in problems)
    )
    problems, _, _ = external_claim_problems(
        "支持 `sessions.list`", "README.zh-Hans.md", {"sessions.list"}, {}
    )
    f9_checks["countable RPC symbol is accepted"] = problems == []
    problems, _, used = external_claim_problems(
        "支持 xxx.unknown",
        "README.zh-Hans.md",
        set(),
        {"README.zh-Hans.md:xxx.unknown": "外部兼容名称，生产映射见 gateway/protocol.rs"},
    )
    f9_checks["explained allowlist entry is accepted"] = problems == [] and bool(used)
    problems, _, _ = external_claim_problems(
        "支持 xxx.unknown", "README.zh-Hans.md", set(), {"README.zh-Hans.md:xxx.unknown": ""}
    )
    f9_checks["allowlist entry without a reason is rejected"] = any(
        "缺少逐条解释" in problem for problem in problems
    )
    f9_checks["command name is a countable claim"] = external_claims("支持 `model add`") == [
        (1, "model add")
    ]
    f9_checks["natural-language feature prose is not a symbol claim"] = external_claims(
        "支持 本地记忆与中文检索"
    ) == []
    for name, ok in f9_checks.items():
        print(f"  [{'PASS' if ok else 'FAIL'}] {name}")
    if not all(f9_checks.values()):
        print("[FAIL] F9 external-claim self-test")
        return 1
    print(f"[PASS] F9 external-claim self-test ({len(f9_checks)} fixtures)")

    p11_block = L(
        '      routing_source: "core/src/agent/sparse_activation.rs"',
        '      core_tool_names: ["read_file"]',
        "      top_k_skills: 10",
        "      top_k_tools: 6",
        '      explanation: "常驻核心 1 个 = read_file；TOP_K_SKILLS=10；TOP_K_TOOLS=6"',
    )
    p11_source = L(
        "pub const TOP_K_SKILLS: usize = 10;",
        "pub const TOP_K_TOOLS: usize = 6;",
        'pub const CORE_TOOL_NAMES: &[&str] = &["read_file"];',
    )
    p11_checks = {
        "matching routing contract passes": p11_problems(p11_source, p11_block) == [],
        "core list drift is rejected": any(
            "CORE_TOOL_NAMES" in problem
            for problem in p11_problems(p11_source.replace('"read_file"', '"read_file", "probe"'), p11_block)
        ),
        "top-k drift is rejected": any(
            "TOP_K_SKILLS" in problem
            for problem in p11_problems(p11_source.replace("SKILLS: usize = 10", "SKILLS: usize = 11"), p11_block)
        ),
        "stale human explanation is rejected": any(
            "explanation" in problem
            for problem in p11_problems(p11_source, p11_block.replace("read_file；", "other_tool；"))
        ),
    }
    for name, ok in p11_checks.items():
        print(f"  [{'PASS' if ok else 'FAIL'}] {name}")
    if not all(p11_checks.values()):
        print("[FAIL] P11 routing-contract self-test")
        return 1
    print(f"[PASS] P11 routing-contract self-test ({len(p11_checks)} fixtures)")
    return 0


def main() -> int:
    # the ledger's own vocabulary (合计, the `···` section labels) is Chinese, and on
    # Windows an un-reconfigured stdout would write those bytes in the console's cp936
    # while every log reader downstream assumes UTF-8 (AGENTS.md §4 has this exact trap)
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    sys.stderr.reconfigure(encoding="utf-8", errors="replace")
    if "--self-test" in sys.argv[1:]:
        return self_test()
    # The mask layer IS the verdict's trustworthiness: a mask that over-blanks real
    # code reports live functions as dead (both happened while writing this gate),
    # so it is verified on every run rather than only when someone remembers to pass
    # --self-test. One dispatch instead of two also keeps `verify.sh --all` honest:
    # the gate count the READMEs print stays equal to one line per real check.
    mask_code = self_test()
    if mask_code != 0:
        return mask_code
    if not REGISTRY.is_file():
        print(f"[FAIL] registry not found: {REGISTRY}")
        print("SCANNED=0")
        return 2
    registry_text = read(REGISTRY)
    caps = parse_capabilities(registry_text)
    if len(caps) < 50:
        print(f"[FAIL] parsed only {len(caps)} cap!() rows -- parser broke, not a pass")
        print("SCANNED=0")
        return 2

    if not CHARTER.is_file():
        print(f"[FAIL] master charter not found: {CHARTER}")
        print("SCANNED=0")
        return 2
    try:
        charter_text = read(CHARTER)
        f9_block = charter_block(charter_text, "F9")
        p11_block = charter_block(charter_text, "P11")
        binding = binding_problems(f9_block, "F9") + binding_problems(p11_block, "P11")
        if binding:
            for problem in binding:
                print(f"[FAIL] {problem}")
            print("SCANNED=0")
            return 2
        external_docs = yaml_json(f9_block, "external_docs")
        allowlist = yaml_json(f9_block, "allowlist")
        if not isinstance(external_docs, list) or not external_docs or not all(
            isinstance(name, str) and name for name in external_docs
        ):
            raise ValueError("F9 external_docs must be a non-empty string list")
        if not isinstance(allowlist, dict):
            raise ValueError("F9 allowlist must be a file:symbol -> reason map")
        for key, reason in allowlist.items():
            if not isinstance(key, str) or ":" not in key or not isinstance(reason, str) or not reason.strip():
                raise ValueError(f"F9 allowlist entry {key!r} lacks a per-entry explanation")
        routing_path = REPO_ROOT / ROUTING_REL
        if not routing_path.is_file():
            raise ValueError(f"P11 routing source missing: {routing_path}")
        routing_problems = p11_problems(read(routing_path), p11_block)
    except (ValueError, json.JSONDecodeError) as exc:
        print(f"[FAIL] charter gate configuration is unreadable: {exc}")
        print("SCANNED=0")
        return 2

    # the ledger axis runs first: if the registry cannot count its own DSH rows, the
    # totals it feeds to the READMEs are already untrustworthy, and that verdict should
    # not wait behind a whole-tree symbol scan
    dsh_total = sum(1 for c in caps if c["id"].startswith("dsh."))
    ledger_problems, measurable = ledger_check(registry_text, dsh_total)
    if not measurable:
        print("[SKIP] not verified: the DSH ledger block is absent or unreadable, "
              "so nobody counted its counts", file=sys.stderr)
        print("SCANNED=0")
        return 2

    rust_files = sorted(p for p in SRC_ROOT.rglob("*.rs") if p.is_file())
    print(f"SCANNED={len(rust_files)}")
    if len(rust_files) < 100:
        print(f"[FAIL] found only {len(rust_files)} .rs under {SRC_ROOT}")
        return 2

    views: dict[Path, str] = {}
    for path in rust_files:
        views[path] = code_view(read(path))

    # symbol -> "file:line kind", taken from the masked view so a `/// fn foo` in a
    # doc comment is not mistaken for a definition, and `mod`/`macro_rules!` names
    # are not audited at all (see the header)
    definitions: dict[str, list[str]] = {}
    for path, view in views.items():
        rel = path.relative_to(REPO_ROOT).as_posix()
        for dm in DEF_RE.finditer(view):
            kind, name = dm.group(1), dm.group(2)
            if kind in ("mod", "macro_rules!"):
                continue
            definitions.setdefault(name, []).append(f"{rel}:{view[: dm.start()].count(NEWLINE) + 1} {kind}")

    # symbol -> first production references (presence is the question, not volume)
    references: dict[str, list[str]] = {}

    def mask_def(m: re.Match) -> str:
        return m.group(0)[: m.start(2) - m.start(0)] + " " * len(m.group(2))

    for path, view in views.items():
        rel = path.relative_to(REPO_ROOT).as_posix()
        ref_view = DEF_RE.sub(mask_def, view)
        for idx, line in enumerate(ref_view.split(NEWLINE), start=1):
            for tm in TOKEN.finditer(line):
                tok = tm.group(0)
                if tok not in definitions:
                    continue
                bucket = references.setdefault(tok, [])
                if len(bucket) < 6:
                    bucket.append(f"{rel}:{idx}")

    offenders = []
    audited = 0
    bad = 0
    mechanism_rows = []
    defined_names = set(definitions)
    for cap in caps:
        named = []
        for token in IDENT.findall(cap["desc"]):
            if token in RUST_KEYWORDS or token in named:
                continue
            if token in definitions:
                named.append(token)
        for sym in named:
            audited += 1
            if not references.get(sym):
                offenders.append((cap, sym))
        sold = mechanism_problems(cap["desc"], defined_names)
        if sold:
            mechanism_rows.append((cap, sold))

    print(
        f"registry: {len(caps)} capabilities across {len(rust_files)} sources; "
        f"{len(definitions)} in-tree symbols; {audited} named by prose"
    )

    if routing_problems:
        print("[FAIL] [P11] 路由单一真相源、宪章清单与人读说明未同步：")
        for problem in routing_problems:
            print(f"  - [P11] {problem}")
        bad = 1
    else:
        print("[PASS] [P11] CORE_TOOL_NAMES / TOP_K_SKILLS / TOP_K_TOOLS 与宪章清单及说明同步")

    known = known_external_symbols(caps, references)
    external_rows: list[str] = []
    external_claim_count = 0
    used_allowlist: set[str] = set()
    for doc_name in external_docs:
        doc_path = REPO_ROOT / doc_name
        if not doc_path.is_file():
            print(f"[SKIP] not verified: F9 external document missing: {doc_path}", file=sys.stderr)
            return 2
        rows, count, used = external_claim_problems(read(doc_path), doc_name, known, allowlist)
        external_rows.extend(rows)
        external_claim_count += count
        used_allowlist.update(used)
    for stale in sorted(set(allowlist) - used_allowlist):
        external_rows.append(f"[F9] 白名单条目未命中任何对外宣称，必须删除或更新：{stale}")
    if external_rows:
        print("[FAIL] [F9] 对外文案存在无可数符号的能力宣称或无效白名单：")
        for row in external_rows:
            print(f"  - {row}")
        bad = 1
    else:
        print(
            f"[PASS] [F9] 对外符号宣称均有生产符号；"
            f"claims={external_claim_count}, explained_allowlist={len(used_allowlist)}"
        )

    if offenders:
        print()
        print(f"[FAIL] {len(offenders)} capability description(s) name a symbol that is defined")
        print("       in this tree and referenced NOWHERE outside its own definition,")
        print("       its own #[cfg(test)] module, use re-exports, comments and strings:")
        for cap, sym in offenders:
            print(
                f"  - {cap['id']} (capabilities.rs:{cap['line']}, maturity={cap['maturity']}): `{sym}`"
            )
            for d in definitions[sym][:3]:
                print(f"      defined at {d}")
        print()
        print("       Fix either side: put it on a real chain, or stop selling it in the")
        print("       capability copy (the registry is what the TUI and GUI render).")
        bad = 1
    else:
        print("[PASS] every in-tree symbol named by the registry has a production reference")

    if mechanism_rows:
        print()
        print(f"[FAIL] {len(mechanism_rows)} capability description(s) sell a mechanism (a hook, an")
        print("       auto-injection, something 「供渲染消费」, a second signature check, an external")
        print("       version pin) while naming no symbol this gate can count -- so nothing in the")
        print("       tree can be checked against the claim:")
        for cap, sold in mechanism_rows:
            print(f"  - {cap['id']} (capabilities.rs:{cap['line']}, maturity={cap['maturity']}): {' / '.join(sold)}")
        print()
        print("       Name the function on the real chain, or say 未接入/从未注册 out loud.")
        bad = 1
    else:
        print("[PASS] every mechanism claim in the registry names a symbol that can be counted")

    if ledger_problems:
        print()
        print(f"[FAIL] DSH ledger: {len(ledger_problems)} declared count(s) do not match the rows")
        print("       they claim to describe (the ledger is the only explanation of where")
        print("       the dsh rows came from, so a stale number is a stale story):")
        for problem in ledger_problems:
            print(f"  - {problem}")
        bad = 1
    else:
        print(
            f"[PASS] DSH ledger: {dsh_total} dsh rows, and the table, 合计 and every "
            "`···` section agree"
        )
    return bad


if __name__ == "__main__":
    sys.exit(main())
