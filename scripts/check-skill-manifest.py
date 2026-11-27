#!/usr/bin/env python3
"""技能清单自检：五条断言，缺一条即红。

背景（2026-11-09）
------------------
`.trae/skills/agent-engineering-core-v3` 曾经存在但结构上不可注册（只有 AIGC 元数据块，
没有 `name:` / `description:` frontmatter），于是「技能数量」虚高，后来的人以为覆盖了。
散文约定「SKILL.md 必须有 frontmatter」不会拦住这种文件，所以把它变成机械断言。

断言（缺一条即红）
------------------
A1 每个 SKILL.md 的 frontmatter 都有非空的 `name` 与 `description`。
A2 `description` 至少命中触发词表（TRIGGER_WORDS）里的一个词。
A3 任意两个技能的 `description` 相似度低于阈值（默认 0.50，可用 `--similarity-threshold` 调）。
   度量：去标点后的小写字符二元组 Jaccard 系数（中文按字、英文按字母，无需分词器）。
   阈值的定法（可复核，不是拍脑袋）：在本仓现有 5 个技能上实测两两最大值 0.055；
   而「整段复制别人的 description」实测 1.000（`--self-check` 的 zeta-clone 就是这种样本，
   逐字复制 alpha-guard 的描述）。0.50 落在两者中间，离正常重叠有约 0.45 的余量，
   离克隆有 0.50 的余量 —— 既能放过「都写了『触发词：』」这类结构性相似，
   又能拦住「复制一份再改两句」（字符二元组改了词也仍会落在 0.7–0.9）。
   阈值可用 `--similarity-threshold` 调整；调到 1.0 等于只看不拦（不推荐）。
A4 技能所在目录名与 `name` 完全一致（否则安装到 `.trae/skills/<dir>` 时名字与目录漂移）。
A5 文档里引用的技能路径真实存在：`docs/agents/skills/<名>/...` 与指向 `*/SKILL.md` 的
   markdown 相对链接（外链 http(s) 不属于本仓路径，不在此列）指向的目录/文件必须落盘。

扫描面（不覆盖清单）
--------------------
本脚本只看仓库受跟踪的技能**源** `docs/agents/skills/**/SKILL.md`。
`.trae/skills/` 是本机安装副本（被 `.gitignore:150` 忽略、换台机器就不同），
它的有效性由安装动作与两处逐字节校验负责，不归本断言管 —— 所以本检查通过
不能推出「本机 `.trae/skills/` 里的副本也是好的」。

输出
----
    SCANNED skills=N docs=M refs=K violations=V max_similarity=<x.xxx> (<a> ~ <b>)

退出码
------
0  全部断言通过
1  至少一条断言失败（逐条打印 [FAIL] + 文件/行）
2  无法验证（技能目录不存在、一个 SKILL.md 都没扫到）

自证
----
脚本**每次运行都先跑 `--self-check`**：在临时目录里造缺 description、空 description、
无触发词、近重复描述、目录名不符、幽灵引用六类坏样本，逐条断言它们能被判红；
再造干净样本断言放行，并把阈值调到 1.01 证明旋钮生效。
自检失败本身判红 —— 没见过它红，就不算守卫。
"""
from __future__ import annotations

import argparse
import re
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SKILLS_REL = Path("docs") / "agents" / "skills"
DEFAULT_SIMILARITY_THRESHOLD = 0.50

# 触发词表：技能被「自动选中」依赖 description 里出现用户会说的场景词。
# 只要求命中任意一个；表本身的维护规则是「用户真的会这么说的词」，
# 不是同义词大全（同义词越多，断言越松）。
TRIGGER_WORDS = (
    # 门禁 / 验证
    "门禁", "守卫", "验证", "检查", "审计", "gate", "verify", "audit", "guard",
    # 失败 / 排查
    "失败", "报错", "排查", "调试", "复现", "根因", "归因", "对照组", "debug", "failure",
    # 测试 / 夹具
    "测试", "断言", "夹具", "桩", "mock", "stub", "fixture", "seed", "test",
    # 交付 / 结论
    "覆盖", "边界", "结论", "汇报", "交付", "claim", "报告",
    # 仓库 / 契约
    "仓库", "契约", "规则", "技能", "文档", "代码", "任务", "修复", "构建", "发布", "打包",
)

REF = re.compile(r"docs/agents/skills/([A-Za-z0-9._-]+)((?:/[A-Za-z0-9._-]+)*)")
# 任何 markdown 链接，只要目标是 SKILL.md：按所在文件解析相对路径。
SKILL_LINK = re.compile(r"\[[^\]]*\]\(([^)\s]+/SKILL\.md)\)")


def reconfigure() -> None:
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            stream.reconfigure(encoding="utf-8", errors="replace")


def parse_frontmatter(text: str) -> dict[str, str] | None:
    """Read the leading YAML block. None means there is no frontmatter at all."""
    lines = text.splitlines()
    if not lines or lines[0].strip() != "---":
        return None
    end = next((i for i in range(1, len(lines)) if lines[i].strip() == "---"), None)
    if end is None:
        return None
    fields: dict[str, str] = {}
    key: str | None = None
    for raw in lines[1:end]:
        if not raw.strip() or raw.lstrip().startswith("#"):
            continue
        match = re.match(r"^([A-Za-z0-9_-]+):\s*(.*)$", raw)
        if match:
            key = match.group(1)
            fields[key] = match.group(2).strip()
        elif key and raw[:1].isspace():
            # YAML 折行：缩进续行属于上一个键。
            fields[key] = f"{fields[key]} {raw.strip()}".strip()
    cleaned: dict[str, str] = {}
    for name, value in fields.items():
        if len(value) >= 2 and value[0] == value[-1] and value[0] in "\"'":
            value = value[1:-1]
        cleaned[name] = value.strip()
    return cleaned


def normalize(text: str) -> str:
    return re.sub(r"[^0-9a-z\u4e00-\u9fff]+", "", text.lower())


def bigrams(text: str) -> set[str]:
    normalized = normalize(text)
    if not normalized:
        return set()
    if len(normalized) == 1:
        return {normalized}
    return {normalized[i : i + 2] for i in range(len(normalized) - 1)}


def similarity(left: str, right: str) -> float:
    a, b = bigrams(left), bigrams(right)
    if not a or not b:
        return 0.0
    return len(a & b) / len(a | b)


def trigger_hit(description: str) -> str | None:
    lowered = description.lower()
    for word in TRIGGER_WORDS:
        if word.lower() in lowered:
            return word
    return None


def scan_skills(project_root: Path) -> tuple[list[dict[str, object]], list[str]]:
    """Return (skills, violations). An empty skill list is the caller's exit-2 case."""
    skills_root = project_root / SKILLS_REL
    skills: list[dict[str, object]] = []
    violations: list[str] = []
    if not skills_root.is_dir():
        return skills, [f"技能目录不存在: {SKILLS_REL.as_posix()}"]
    directories = sorted(path for path in skills_root.iterdir() if path.is_dir())
    for directory in directories:
        manifest = directory / "SKILL.md"
        if not manifest.is_file():
            violations.append(
                f"{directory.relative_to(project_root).as_posix()}: 目录里没有 SKILL.md"
            )
            continue
        rel = manifest.relative_to(project_root).as_posix()
        text = manifest.read_text(encoding="utf-8-sig", errors="replace")
        fields = parse_frontmatter(text)
        if fields is None:
            violations.append(f"{rel}: 缺少 YAML frontmatter（--- 块）")
            fields = {}
        name = fields.get("name", "")
        description = fields.get("description", "")
        if not name:
            violations.append(f"{rel}: A1 缺非空 name")
        if not description:
            violations.append(f"{rel}: A1 缺非空 description")
        else:
            hit = trigger_hit(description)
            if hit is None:
                violations.append(
                    f"{rel}: A2 description 未命中触发词表（{len(TRIGGER_WORDS)} 个词里一个都没有）"
                )
        if name and name != directory.name:
            violations.append(
                f"{rel}: A4 目录名 {directory.name!r} 与 name {name!r} 不一致"
            )
        skills.append(
            {
                "dir": directory.name,
                "path": rel,
                "name": name,
                "description": description,
            }
        )
    return skills, violations


def scan_descriptions(skills: list[dict[str, object]], threshold: float) -> tuple[list[str], float, tuple[str, str] | None]:
    violations: list[str] = []
    worst = 0.0
    worst_pair: tuple[str, str] | None = None
    for index, left in enumerate(skills):
        for right in skills[index + 1 :]:
            score = similarity(str(left["description"]), str(right["description"]))
            if score > worst:
                worst, worst_pair = score, (str(left["path"]), str(right["path"]))
            if score >= threshold:
                violations.append(
                    f"A3 description 高相似 {score:.3f} >= 阈值 {threshold:.2f}: "
                    f"{left['path']} ~ {right['path']}（两份描述会互相抢触发，读者也无法判断该用哪个）"
                )
    return violations, worst, worst_pair


def iter_doc_files(project_root: Path) -> list[Path]:
    files: list[Path] = []
    for name in ("README.md", "README.zh-Hans.md", "AGENTS.md", "CONTRIBUTING.md"):
        path = project_root / name
        if path.is_file():
            files.append(path)
    docs_root = project_root / "docs"
    if docs_root.is_dir():
        files.extend(sorted(docs_root.rglob("*.md")))
    return sorted(set(files))


def scan_references(project_root: Path) -> tuple[int, list[str]]:
    """A5: every referenced skill path must exist on disk.

    反引号里的路径同样是引用（本仓的技能引用几乎都写在反引号里），所以不做剥离。
    占位写法 `docs/agents/skills/<name>/SKILL.md` 天然匹配不上（`<` 不在名字字符集里）。
    """
    skills_root = project_root / SKILLS_REL
    references = 0
    violations: list[str] = []
    for path in iter_doc_files(project_root):
        try:
            text = path.read_text(encoding="utf-8-sig", errors="replace")
        except OSError as exc:
            violations.append(f"{path.relative_to(project_root).as_posix()}: 读取失败 {exc}")
            continue
        rel = path.relative_to(project_root).as_posix()
        for lineno, line in enumerate(text.splitlines(), 1):
            for match in REF.finditer(line):
                references += 1
                target = skills_root / match.group(1)
                subpath = match.group(2).strip("/")
                if not target.is_dir():
                    violations.append(
                        f"{rel}:{lineno}: A5 引用了不存在的技能目录 "
                        f"{SKILLS_REL.as_posix()}/{match.group(1)}"
                    )
                elif subpath and not (target / subpath).exists():
                    violations.append(
                        f"{rel}:{lineno}: A5 引用了不存在的技能文件 "
                        f"{SKILLS_REL.as_posix()}/{match.group(1)}/{subpath}"
                    )
            for match in SKILL_LINK.finditer(line):
                target_text = match.group(1)
                if "://" in target_text:
                    # 外链（别人仓库里的 SKILL.md）不是本仓技能路径，不归这条断言管。
                    continue
                references += 1
                target = (path.parent / target_text).resolve()
                if not target.is_file():
                    violations.append(
                        f"{rel}:{lineno}: A5 链接指向不存在的技能 {target_text}"
                    )
    return references, violations


def build_tree(root: Path) -> None:
    """Two clean skills + one doc that references only those two."""
    skills = root / SKILLS_REL
    (skills / "alpha-guard").mkdir(parents=True)
    (skills / "alpha-guard" / "SKILL.md").write_text(
        '---\nname: "alpha-guard"\n'
        'description: "门禁可信度：先证明检查会红，再相信它。触发词：门禁、假绿。"\n---\n\n# alpha\n',
        encoding="utf-8",
    )
    (skills / "beta-attr").mkdir(parents=True)
    (skills / "beta-attr" / "SKILL.md").write_text(
        '---\nname: "beta-attr"\n'
        'description: "失败归因：用对照组区分真 bug、量具坏与环境。触发词：失败、复现。"\n---\n\n# beta\n',
        encoding="utf-8",
    )
    (root / "docs").mkdir(exist_ok=True)
    (root / "docs" / "note.md").write_text(
        f"见 `{SKILLS_REL.as_posix()}/<name>/SKILL.md` 与 "
        f"{SKILLS_REL.as_posix()}/alpha-guard/SKILL.md\n"
        # 外链不是本仓路径：它必须不被 A5 判红，否则首次真实运行就会误报 4 条。
        "[external](https://example.com/skills/other/SKILL.md)\n",
        encoding="utf-8",
    )


def violations_of(root: Path, threshold: float = DEFAULT_SIMILARITY_THRESHOLD) -> list[str]:
    skills, errors = scan_skills(root)
    if not skills:
        return errors or ["没有扫到任何技能"]
    errors = list(errors)
    sims, _, _ = scan_descriptions(skills, threshold)
    errors.extend(sims)
    _, ref_errors = scan_references(root)
    errors.extend(ref_errors)
    return errors


def self_check() -> int:
    """Every 坏样本 must be caught; the clean tree must stay green."""
    threshold = DEFAULT_SIMILARITY_THRESHOLD
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        build_tree(root)
        checks: list[tuple[str, bool]] = []

        clean = violations_of(root)
        checks.append(("干净样本放行", clean == []))

        broken = root / SKILLS_REL / "gamma-broken"
        broken.mkdir()
        (broken / "SKILL.md").write_text(
            '---\nname: "gamma-broken"\n---\n\n# gamma\n', encoding="utf-8"
        )
        errors = violations_of(root)
        checks.append(
            ("缺 description 判红", any("gamma-broken" in e and "description" in e for e in errors))
        )

        empty = root / SKILLS_REL / "delta-empty"
        empty.mkdir()
        (empty / "SKILL.md").write_text(
            '---\nname: "delta-empty"\ndescription: ""\n---\n\n# delta\n', encoding="utf-8"
        )
        errors = violations_of(root)
        checks.append(("空 description 判红", any("delta-empty" in e for e in errors)))

        mute = root / SKILLS_REL / "epsilon-mute"
        mute.mkdir()
        (mute / "SKILL.md").write_text(
            '---\nname: "epsilon-mute"\ndescription: "一些操作说明若干。"\n---\n\n# epsilon\n',
            encoding="utf-8",
        )
        errors = violations_of(root)
        checks.append(
            ("无触发词判红", any("epsilon-mute" in e and "A2" in e for e in errors))
        )

        clone = root / SKILLS_REL / "zeta-clone"
        clone.mkdir()
        (clone / "SKILL.md").write_text(
            '---\nname: "zeta-clone"\n'
            'description: "门禁可信度：先证明检查会红，再相信它。触发词：门禁、假绿。"\n---\n\n# zeta\n',
            encoding="utf-8",
        )
        errors = violations_of(root)
        checks.append(("近重复描述判红", any("A3" in e and "zeta-clone" in e for e in errors)))

        drift = root / SKILLS_REL / "eta-drift"
        drift.mkdir()
        (drift / "SKILL.md").write_text(
            '---\nname: "eta-other"\ndescription: "构建失败排查：先看日志再看对照组。"\n---\n\n# eta\n',
            encoding="utf-8",
        )
        errors = violations_of(root)
        checks.append(("目录名与 name 不一致判红", any("A4" in e and "eta-drift" in e for e in errors)))

        (root / "docs" / "ghost.md").write_text(
            f"{SKILLS_REL.as_posix()}/ghost-skill/SKILL.md\n", encoding="utf-8"
        )
        errors = violations_of(root)
        checks.append(("幽灵技能引用判红", any("A5" in e and "ghost-skill" in e for e in errors)))

        # 阈值真的可调：把阈值压到 1.01，近似重复就不再触发 A3（只证明旋钮有效，
        # 不改变默认 0.50 的判据）。
        loosened = [
            e for e in violations_of(root, threshold=1.01) if e.startswith("A3")
        ]
        checks.append(("阈值可调（1.01 时 A3 不触发）", loosened == []))

    failed = [name for name, passed in checks if not passed]
    for name, passed in checks:
        print(f"  [{'PASS' if passed else 'FAIL'}] self-check: {name}")
    if failed:
        print(f"SELF_CHECK=FAIL ({len(failed)}/{len(checks)})")
        return 1
    print(f"SELF_CHECK=PASS ({len(checks)}/{len(checks)})")
    return 0


def main(argv: list[str]) -> int:
    reconfigure()
    parser = argparse.ArgumentParser(description="技能清单自检（五条断言）")
    parser.add_argument(
        "--similarity-threshold",
        type=float,
        default=DEFAULT_SIMILARITY_THRESHOLD,
        help=f"description 两两相似度上限（默认 {DEFAULT_SIMILARITY_THRESHOLD:.2f}，度量与定法见文件头）",
    )
    parser.add_argument("--self-check", action="store_true", help="只跑自证样本")
    parser.add_argument("--root", type=Path, default=ROOT, help="被扫描的仓库根目录")
    args = parser.parse_args(argv)

    if args.self_check:
        return self_check()

    # 每次运行先自证：守卫自己变瞎比没有守卫更危险。
    if self_check() != 0:
        return 1

    project_root = args.root.resolve()
    skills, violations = scan_skills(project_root)
    if not skills:
        for line in violations:
            print(f"[FAIL] {line}")
        print("SCANNED skills=0 docs=0 refs=0 violations=0 -- 扫不到技能不算通过")
        return 2

    sim_errors, worst, worst_pair = scan_descriptions(skills, args.similarity_threshold)
    violations.extend(sim_errors)
    references, ref_errors = scan_references(project_root)
    violations.extend(ref_errors)
    doc_count = len(iter_doc_files(project_root))

    for path in skills:
        print(
            f"SKILL {path['dir']} / name={path['name'] or '-'} / "
            f"desc_words={len(str(path['description']))} / trigger={trigger_hit(str(path['description'])) or '-'}"
        )

    worst_text = f"{worst:.3f}"
    if worst_pair:
        worst_text += f" ({worst_pair[0]} ~ {worst_pair[1]})"
    else:
        worst_text += " (n/a)"
    print(
        f"SCANNED skills={len(skills)} docs={doc_count} refs={references} "
        f"violations={len(violations)} max_similarity={worst_text}"
    )
    if references == 0:
        # 引用扫描面为 0 时 A5「看起来」通过，实际一条引用都没核对过 —— 必须判红。
        print("[FAIL] 文档里没有扫到任何技能引用：A5 等于没跑（不是通过）")
        return 2
    if violations:
        for line in violations:
            print(f"[FAIL] {line}")
        print("技能清单自检未通过：修正上列条目，不要放宽阈值或删断言。")
        return 1
    print(
        f"[PASS] 技能清单 {len(skills)} 个：frontmatter 完整、触发词命中、"
        f"描述两两相似度 < {args.similarity_threshold:.2f}、目录名一致、文档引用可达"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
