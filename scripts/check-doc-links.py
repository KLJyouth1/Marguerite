#!/usr/bin/env python3
"""Fail if a relative link in *this project's own* docs does not resolve.

Why this exists
---------------
`README.zh-Hans.md` said `[SECURITY.md](../SECURITY.md)` and `[AGENTS.md](../AGENTS.md)`.
That file lives at the repository root, so `../` pointed *outside* the repository:
two dead links on the landing page, in the first file a visitor reads. Measured
scope of the same mistake: of 1446 relative links across 2096 shipped markdown
files, only 3 were broken in this project's own docs -- all three fixed.

Scope is a positive allowlist, and that is deliberate
-----------------------------------------------------
The other 195 broken links are all inside vendored third-party skill packs
(`skills/codebuddy/**`, `skills/trae/**`, `pyengine/.../bundled/**`), and some are
not links at all -- the regex sees `{videoUrl}` and `result|data|output|error` in
prose and table pipes. A "no broken links anywhere" gate would therefore demand
fixing 195 files this project does not own, or a pile of exemptions.

So this checks an allowlist of first-party doc roots instead. A vendored pack
added tomorrow cannot make the gate red; a new first-party doc under one of these
roots is checked automatically.

Targets that are gitignored (2026-11-10)
----------------------------------------
A second worktree reported **49 reds**, every one of them pointing at `artifacts/`
or `assets/website/*.log` -- paths `.gitignore` deliberately excludes. Those links
were not broken; they pointed at files that are not supposed to be in the tree at
all. A gate that is red for reasons unrelated to doc quality teaches people to
ignore it, and an ignored gate is worse than a missing one.

So an unresolvable target is now classified before it is judged:

  * still in the git index (`git ls-files`) -> failure, kind `tracked_but_missing`.
    A tracked file that vanished from the worktree is evidence loss, and no
    annotation can waive it. This is checked *first* because `git check-ignore`
    does report such a path as ignored (measured 2026-11-10: a path added with
    `git add -f` under an ignored directory still matches `check-ignore`).
    Relying on check-ignore's index behaviour would have let "delete the file +
    annotate the link" turn a red into a skip -- deleting evidence for a green.
  * `git check-ignore` matches **and** the same line carries
    `<!-- gitignored-ok -->` -> SKIPPED_GITIGNORED: counted, printed with samples,
    **not** a failure.
  * matched but not annotated -> failure. This is the anti-bloat mechanism: a link
    into an ignored path is a deliberate statement, so it must be written down in
    the document itself. Nothing is skipped silently, and the count cannot grow by
    accident -- adding one requires editing the doc, which shows up in review.
  * not matched -> failure, kind `does_not_exist`, exactly as before. The semantics
    for genuinely missing paths did not move; only the ignored-path class was
    separated out.

Exit codes
----------
0  every relative link in scope resolves (gitignored-and-annotated ones are listed
   separately as SKIPPED_GITIGNORED, never silently)
1  at least one does not resolve, or points into a gitignored path without the
   `<!-- gitignored-ok -->` annotation (each printed with file:line and the fix)
2  could not verify (no shipped files in scope) -- never reported as a pass
"""

from __future__ import annotations

import re
import subprocess
import sys
from pathlib import Path
from urllib.parse import unquote

REPO_ROOT = Path(__file__).resolve().parent.parent

# First-party doc roots. Root-level *.md files are picked up dynamically.
SCOPE_DIRS = ("docs/", ".github/", "scripts/", "design/", "workbench/")

LINK = re.compile(r"!?\[[^\]]*\]\(\s*<?([^)\s>]+)>?[^)]*\)")
SCHEME = re.compile(r"^[a-zA-Z][a-zA-Z0-9+.\-]*:")
# GitHub does not render link syntax inside code, and docs legitimately *quote* a
# broken link when explaining it (AGENTS.md does exactly that). Without this, the
# explanation itself is reported as the defect.
INLINE_CODE = re.compile(r"`[^`]*`")
FENCE = re.compile(r"^\s*(```|~~~)")
# 显式标注：这一条链接指向的是 .gitignore 排除的路径（见模块头「防膨胀」）。
GITIGNORED_OK = re.compile(r"<!--\s*gitignored-ok\s*-->")
ANNOTATION = "<!-- gitignored-ok -->"


def shipping_markdown() -> list[str] | None:
    proc = subprocess.run(
        ["git", "ls-files", "-co", "--exclude-standard", "-z"],
        cwd=REPO_ROOT, capture_output=True,
    )
    if proc.returncode != 0:
        return None
    names = [p for p in proc.stdout.decode("utf-8", "replace").split("\0") if p]
    return [p for p in names if p.lower().endswith((".md", ".markdown"))]


def in_scope(rel: str) -> bool:
    if rel.lower().endswith((".md", ".markdown")) and "/" not in rel:
        return True  # root-level docs: README, CONTRIBUTING, SECURITY, ...
    return rel.startswith(SCOPE_DIRS)


def repo_relative(path: Path) -> str | None:
    """把目标路径写成仓库内相对路径；落在仓库外返回 None（不可能是 gitignored）。"""
    try:
        return path.resolve().relative_to(REPO_ROOT.resolve()).as_posix()
    except (ValueError, OSError):
        return None


def ignored_by_git(candidates: list[str]) -> set[str]:
    """一次性问 git：这批路径里哪些被 .gitignore 命中（不等同于「可以跳过」）。"""
    uniq = sorted({c for c in candidates if c})
    if not uniq:
        return set()
    proc = subprocess.run(
        ["git", "check-ignore", "--stdin", "-z"],
        cwd=REPO_ROOT, input="\0".join(uniq).encode("utf-8"), capture_output=True,
    )
    if proc.returncode not in (0, 1):  # 1 = 无命中，属正常
        print("[WARN] git check-ignore 无法判定，忽略类链接按「未忽略」处理", file=sys.stderr)
        return set()
    return {p for p in proc.stdout.decode("utf-8", "replace").split("\0") if p}


def tracked_by_git(candidates: list[str]) -> set[str]:
    """一次性问 git：这批路径里哪些仍在索引里（= 曾是/仍是受版本控制的文件）。

    必须单独问，不能靠 `check-ignore` 的索引行为：实测（2026-11-10）用
    `git add -f` 把一个路径加进被忽略目录后，`check-ignore` 仍报它命中规则。
    所以「跟踪文件从工作区消失」要靠 `git ls-files` 判，且排在忽略判定**之前** ——
    否则删掉文件、给链接补个标注，就能把红换成跳过。
    """
    uniq = sorted({c for c in candidates if c})
    if not uniq:
        return set()
    proc = subprocess.run(
        ["git", "--literal-pathspecs", "ls-files", "-z", "--", *uniq],
        cwd=REPO_ROOT, capture_output=True,
    )
    if proc.returncode != 0:
        print("[WARN] git ls-files 无法判定，缺失路径按「未被跟踪」处理", file=sys.stderr)
        return set()
    return {p for p in proc.stdout.decode("utf-8", "replace").split("\0") if p}


def main() -> int:
    files = shipping_markdown()
    if files is None:
        print("[SKIP] not verified: not a git work tree (or git unavailable)", file=sys.stderr)
        return 2
    scoped = [f for f in files if in_scope(f)]
    if not scoped:
        print("[SKIP] not verified: no first-party markdown found", file=sys.stderr)
        return 2

    # 未解析的目标先收集、后分类：判定要一次 git check-ignore，不能每条链接起一个进程。
    missing: list[tuple[str, int, str, str, str | None]] = []
    unreadable: list[str] = []
    checked = 0
    for rel in scoped:
        path = REPO_ROOT / rel
        try:
            text = path.read_text(encoding="utf-8")
        except (UnicodeDecodeError, OSError) as exc:
            unreadable.append(f"{rel}: {exc}")
            continue
        in_fence = False
        for lineno, line in enumerate(text.splitlines(), 1):
            if FENCE.match(line):
                in_fence = not in_fence
                continue
            if in_fence:
                continue
            for raw in LINK.findall(INLINE_CODE.sub("", line)):
                target = raw.strip()
                if SCHEME.match(target) or target.startswith(("#", "/")):
                    continue
                target_path = target.partition("#")[0]
                if not target_path:
                    continue  # pure in-page anchor
                checked += 1
                resolved = path.parent / unquote(target_path)
                if not resolved.exists():
                    missing.append((rel, lineno, target, line, repo_relative(resolved)))

    candidates = [m[4] for m in missing if m[4]]
    tracked = tracked_by_git(candidates)
    ignored = ignored_by_git(candidates)

    broken: list[tuple[str, int, str, str]] = []
    skipped: list[tuple[str, int, str]] = []
    for rel, lineno, target, line, rel_repo in missing:
        if rel_repo is not None and rel_repo in tracked:
            broken.append((rel, lineno, target, "tracked_but_missing"))
        elif rel_repo is not None and rel_repo in ignored:
            if GITIGNORED_OK.search(line):
                skipped.append((rel, lineno, rel_repo))
            else:
                broken.append((rel, lineno, target, "gitignored_without_annotation"))
        else:
            broken.append((rel, lineno, target, "does_not_exist"))

    # 扫描面：进入本次检查的一手文档数。空集合下面已有红色判定（checked==0 -> rc 2），
    # 这里把「到底扫了多少文档」显式打出来，避免报告里只有结论没有规模。
    print(f"SCANNED={len(scoped)}")
    if skipped:
        print(f"SKIPPED_GITIGNORED={len(skipped)}")
        for rel, lineno, rel_repo in skipped[:5]:
            print(f"       skip {rel}:{lineno}  ->  {rel_repo}")

    if unreadable:
        print(f"[FAIL] not verified: {len(unreadable)} scoped document(s) could not be read", file=sys.stderr)
        for item in unreadable[:20]:
            print(f"       {item}", file=sys.stderr)
        return 2

    if checked == 0:
        # Every link matching attempt failing would silently "pass" forever.
        print("[SKIP] not verified: no relative links found in scope", file=sys.stderr)
        return 2

    if broken:
        dead = [b for b in broken if b[3] == "does_not_exist"]
        tracked_missing = [b for b in broken if b[3] == "tracked_but_missing"]
        unannotated = [b for b in broken if b[3] == "gitignored_without_annotation"]
        print(f"[FAIL] {len(broken)} relative link(s) in first-party docs do not resolve:")
        for rel, lineno, target, kind in broken:
            print(f"       {rel}:{lineno}  ->  {target}   [{kind}]")
        if tracked_missing:
            print(
                f"\n       {len(tracked_missing)} link(s) point at a file that is still tracked by git\n"
                "       but missing from the worktree. That is lost evidence, not an ignored path:\n"
                "       restore the file (e.g. `git show HEAD:<path> > <path>`). The\n"
                f"       `{ANNOTATION}` annotation does not apply here.",
                file=sys.stderr,
            )
        if dead:
            print(
                "\n       Links are relative to the file that contains them. A file at the\n"
                "       repository root reaches a sibling with `SECURITY.md`, not `../SECURITY.md`.",
                file=sys.stderr,
            )
        if unannotated:
            print(
                f"\n       {len(unannotated)} link(s) point into a .gitignore'd path without the\n"
                f"       annotation. If that is intentional, append `{ANNOTATION}` to the same\n"
                "       line; otherwise fix the path. Ignored targets are never skipped silently.",
                file=sys.stderr,
            )
        return 1

    tail = f" (SKIPPED_GITIGNORED={len(skipped)}: gitignored targets, annotated)" if skipped else ""
    print(f"[PASS] {checked} relative links across {len(scoped)} first-party docs all resolve{tail}")
    return 0


def self_test() -> int:
    """证明这门禁真的会红、也会正确放过 gitignored 目标（不是只跑一遍就算）。"""
    import contextlib
    import io
    import tempfile

    global REPO_ROOT

    tmp = Path(tempfile.mkdtemp(prefix="doc-links-selftest-"))
    REPO_ROOT = tmp  # 夹具即「仓库根」，否则 main() 会去扫真实仓库而恒绿
    try:
        subprocess.run(["git", "init", "-q"], cwd=tmp, check=True)
        (tmp / ".gitignore").write_text("artifacts/\n", encoding="utf-8")
        (tmp / "docs").mkdir()
        (tmp / "docs" / "b.md").write_text("# b\n", encoding="utf-8")
        doc = tmp / "docs" / "a.md"

        def run_case(body: str) -> tuple[int, str]:
            doc.write_text(body, encoding="utf-8")
            buf = io.StringIO()
            with contextlib.redirect_stdout(buf), contextlib.redirect_stderr(io.StringIO()):
                rc = main()
            return rc, buf.getvalue()

        cases: list[tuple[str, int, str, bool]] = []

        # 1. 正常 + 指向 gitignored 且带标注 -> 绿，且计入 SKIPPED_GITIGNORED=1
        rc, out = run_case(
            "[b](b.md)\n[log](artifacts/run.log) <!-- gitignored-ok -->\n"
        )
        cases.append(("annotated gitignored + ok link", rc, out, "SKIPPED_GITIGNORED=1" in out))

        # 2. 真不存在、且未被忽略 -> 必须红（语义没有跟着放宽）
        rc, out = run_case("[b](b.md)\n[dead](nope.md)\n")
        cases.append(("missing, not ignored", rc, out, True))

        # 3. 指向 gitignored 但没标注 -> 必须红（防膨胀：跳过不是默认行为）
        rc, out = run_case("[b](b.md)\n[log](artifacts/run.log)\n")
        cases.append(("gitignored without annotation", rc, out, True))

        # 4. 标注不能洗白真缺陷：标注 + 真不存在且未被忽略 -> 仍然红
        rc, out = run_case("[dead](nope.md) <!-- gitignored-ok -->\n")
        cases.append(("annotation cannot launder a dead link", rc, out, True))

        # 5. 已跟踪文件从工作区消失 -> 仍然红，且**不是**被归成 gitignored。
        #    这正是 2026-11-07 那类事故：路径命中 .gitignore 规则但仍在索引里。
        #    实测（2026-11-10）`git check-ignore` 会把它报成「命中规则」，所以
        #    必须先查 `git ls-files`，否则「删掉工作区文件 + 补标注」就能换绿灯。
        (tmp / "artifacts").mkdir(exist_ok=True)
        (tmp / "artifacts" / "tracked.md").write_text("# tracked\n", encoding="utf-8")
        subprocess.run(["git", "add", "-f", "artifacts/tracked.md"], cwd=tmp, check=True)
        (tmp / "artifacts" / "tracked.md").unlink()
        rc, out = run_case("[t](../artifacts/tracked.md)\n")
        cases.append((
            "tracked-but-missing stays red",
            rc, out, "tracked_but_missing" in out and "SKIPPED_GITIGNORED=" not in out,
        ))

        # 6. 同一目标补上标注 -> **仍然红**：标注只能豁免「本来就不该在树里的文件」，
        #    不能豁免「该在却被删掉的文件」（删证据换绿灯的入口必须堵死）。
        rc, out = run_case("[t](../artifacts/tracked.md) <!-- gitignored-ok -->\n")
        cases.append((
            "annotation cannot launder a tracked-but-missing file",
            rc, out, "tracked_but_missing" in out and "SKIPPED_GITIGNORED=" not in out,
        ))

        expected = [0, 1, 1, 1, 1, 1]
        bad = 0
        for (name, got, _out, extra_ok), want in zip(cases, expected):
            ok = got == want and extra_ok
            print(f"  {'PASS' if ok else 'FAIL'} {name}: exit={got} want={want}"
                  f"{'' if extra_ok else ' (secondary assertion failed)'}")
            bad += 0 if ok else 1

        print(f"SELFTEST {'PASS' if bad == 0 else 'FAIL'} cases={len(cases)} mismatched={bad}")
        return 0 if bad == 0 else 1
    finally:
        import shutil
        shutil.rmtree(tmp, ignore_errors=True)


if __name__ == "__main__":
    if "--self-test" in sys.argv:
        raise SystemExit(self_test())
    raise SystemExit(main())
