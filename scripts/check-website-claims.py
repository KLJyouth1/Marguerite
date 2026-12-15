#!/usr/bin/env python3
"""官网/README 的硬事实对账闸门（纯标准库）。

为什么需要它：官网与 README 里的数字（代码行数、守卫道数、路由条数、测试基线……）
此前**没有任何机械核对**，而这个仓库已经吃过六次「宣传与代码漂移」的亏
（见 AGENTS.md §4：README 双份漂移、文档宣传不存在的门禁、死链指到仓库外）。
2026-10-28 首次全量对账当场查出六处漂移：内置工具写成 85（那是 capabilities 的
real 计数，注册表实际 74）、页脚又写 67、测试基线停在 4220/4816、
`core/src/provider` 这个目录**根本不存在**、代码行数台账落后一个冲刺。

口径（可复现，全部只数**随仓库发布**的那一份）：
  Rust     —— 提交集里 core/ tui/ gui/ 下的 *.rs
  前端     —— 提交集里 webui/src/ 下的 *.vue *.ts *.tsx *.js *.mjs
  Python   —— 提交集里 pyengine/src/ 下的 *.py
  技能文档 —— 提交集里 skills/ 下的 *.md
  工具模块 —— 提交集里 core/src/tools/ 顶层的 *.rs
  其余计数 —— 见各 measure_* 函数，每条都注明真实来源文件

接线：已接进 `.github/workflows/ci.yml` 的 `docs` job（第六项，纯标准库、无需 setup-python）。
**刻意不接进 `verify.sh --all`**：闸门总数（25）印在 README.md / README.zh-Hans.md / AGENTS.md / 官网四处，
并有 `check-readme-claims.py` 比对「文档写的总数 == verify.sh 真正调度的检查数」，
所以加一项要同步改四处；这条检查与 Rust/Node/Python 三个栈都无关，放 CI 更合适。

退出码：0 = 全部对得上；1 = 有漂移（逐条打印「宣称 / 实测」）；
2 = 无法验证（前置缺失、解析不出来）—— 绝不冒充通过（AGENTS.md §8）。
"""

from __future__ import annotations

import io
import json
import os
import re
import runpy
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

# 官网硬事实的 schema：site_claims() 必须覆盖这里的全部键。
# 文案结构变化导致某条抽不到时，main() 的逐项检查会报「找不到」；但若有人顺手把
# 对应 pattern 从 site_claims() 删掉，那一项就会永久静默消失。所以清单单独钉住，
# 确需退役必须登记到 RETIRED_CLAIMS 并写明理由。
SITE_CLAIM_KEYS = frozenset({
    "rust_lines", "rust_files", "fe_lines", "fe_files", "py_lines", "py_files",
    "skills_md", "tool_modules", "views", "core_dirs", "rpc_methods", "cjk_lines",
    "cli_routes", "guards", "locales", "version_sync", "gate_checks", "core_tests",
    "webui_tests", "bpm", "film_seconds", "gateway_port", "phase_ms",
})
RETIRED_CLAIMS: dict[str, str] = {}


def rel(*parts: str) -> str:
    return os.path.join(ROOT, *parts)


def read(path: str) -> str:
    return io.open(path, encoding="utf-8", errors="replace").read()


def commit_set() -> list[str]:
    """`git add -A` 会落地的集合（已跟踪 + 未跟踪但未被忽略），且磁盘上真实存在。"""
    proc = subprocess.run(
        ["git", "ls-files", "-c", "-o", "--exclude-standard", "-z"],
        cwd=ROOT,
        capture_output=True,
    )
    if proc.returncode != 0:
        raise RuntimeError("git ls-files 失败：" + proc.stderr.decode("utf-8", "replace").strip())
    out = []
    for raw in proc.stdout.split(b"\0"):
        if not raw:
            continue
        p = raw.decode("utf-8", "replace")
        if os.path.isfile(os.path.join(ROOT, p.replace("/", os.sep))):
            out.append(p)
    if not out:
        raise RuntimeError("提交集为空 —— 无法验证，按未通过处理")
    return out


def count_lines(files: list[str]) -> tuple[int, int]:
    total = 0
    for p in files:
        try:
            with io.open(os.path.join(ROOT, p.replace("/", os.sep)), "rb") as fh:
                total += sum(1 for _ in fh)
        except OSError:
            raise RuntimeError(f"读不到提交集中的文件：{p}")
    return len(files), total


def scope(files: list[str], prefix: str, exts: tuple[str, ...]) -> list[str]:
    return [f for f in files if f.startswith(prefix) and f.lower().endswith(exts)]


def measure(files: list[str]) -> dict[str, int]:
    m: dict[str, int] = {}

    rust = scope(files, "core/", (".rs",)) + scope(files, "tui/", (".rs",)) + scope(files, "gui/", (".rs",))
    n, l = count_lines(rust)
    m["rust_lines"], m["rust_files"] = l, n

    fe = scope(files, "webui/src/", (".vue", ".ts", ".tsx", ".js", ".mjs"))
    n, l = count_lines(fe)
    m["fe_lines"], m["fe_files"] = l, n

    py = scope(files, "pyengine/src/", (".py",))
    n, l = count_lines(py)
    m["py_lines"], m["py_files"] = l, n

    m["skills_md"] = len(scope(files, "skills/", (".md",)))
    m["tool_modules"] = len(
        [f for f in files if f.startswith("core/src/tools/") and f.count("/") == 3 and f.endswith(".rs")]
    )
    m["views"] = len([f for f in files if re.fullmatch(r"webui/src/views/[^/]+\.vue", f)])
    m["core_dirs"] = len({f.split("/")[2] for f in files if f.startswith("core/src/") and f.count("/") >= 3})
    m["locales"] = len([f for f in files if f.startswith("webui/src/locales/") and f.endswith(".json")])

    # 架构守卫：package.json 里 check:architecture 串起来的脚本数
    pkg = json.loads(read(rel("webui", "package.json")))
    script = pkg["scripts"].get("check:architecture", "")
    guards = re.findall(r"node scripts/([A-Za-z0-9._-]+\.mjs)", script)
    if not guards:
        raise RuntimeError("解析不出 check:architecture 的守卫清单")
    m["guards"] = len(guards)

    # i18n 硬编码中文棘轮基线（逐文件行数之和）
    base = json.loads(read(rel("webui", "scripts", "i18n-cjk-baseline.json")))
    vals = [v for v in base.values() if isinstance(v, int)] if isinstance(base, dict) else []
    if not vals:
        raise RuntimeError("i18n-cjk-baseline.json 解析不出行数列")
    m["cjk_lines"] = sum(vals)

    # CLI 路由：program.rs 的 route_table.register(...)
    program = read(rel("core", "src", "cli", "program.rs"))
    routes = len(re.findall(r"route_table\.register\(", program))
    if routes == 0:
        raise RuntimeError("解析不出 CLI 路由注册数")
    m["cli_routes"] = routes

    # RPC 声明：与 webui/scripts/check-rpc-contract.mjs 同一口径 —— 先剥行注释再取字面量，
    # 否则注释里出现的方法名会被当成声明（实测 451 → 假 454）。
    protocol = read(rel("core", "src", "gateway", "protocol.rs"))
    block = re.search(r"SUPPORTED_METHODS\s*:\s*&\[.*?\]\s*=\s*&\[(.*?)\];", protocol, re.S)
    if not block:
        raise RuntimeError("解析不出 SUPPORTED_METHODS 数组")
    body = re.sub(r"^\s*//.*$", "", block.group(1), flags=re.M)
    m["rpc_methods"] = len(set(re.findall(r'"([^"]+)"', body)))
    # 英文页与 docs.html 还宣称「幽灵声明 0 条」，复用接线审计的同一判据，
    # 不把方法声明数当成实现完整性的替代品。
    wiring = runpy.run_path(rel("scripts", "audit-wiring.py"))
    declared = wiring["declared_methods"]()
    rust_impl = wiring["rust_implemented"]()
    py_impl = wiring["py_implemented"]()
    m["rpc_ghosts"] = len([name for name in declared if name not in rust_impl and name not in py_impl])

    # 版本号同步处数：check-version-sync.py 自己报的那一行
    # 子进程必须显式要 UTF-8 —— 本机控制台是 cp936，中文输出按 utf-8 解码会得到乱码，
    # 于是正则永远匹配不上（这正是 AGENTS.md §4「别用终端显示下结论」那条坑的变体）。
    env = dict(os.environ, PYTHONUTF8="1", PYTHONIOENCODING="utf-8")
    vs = subprocess.run(
        [sys.executable, os.path.join("scripts", "check-version-sync.py"), "--print"],
        cwd=ROOT,
        capture_output=True,
        env=env,
    )
    if vs.returncode != 0:
        detail = (vs.stderr or vs.stdout).decode("utf-8", "replace").strip()
        raise RuntimeError(
            "check-version-sync.py --print 失败（rc=%d）：%s" % (vs.returncode, detail[-500:])
        )
    mm = re.search(r"(\d+)\s*\u5904\u7248\u672c", vs.stdout.decode("utf-8", "replace"))
    if not mm:
        raise RuntimeError("check-version-sync.py --print 没报出同步处数（rc=%d）" % vs.returncode)
    m["version_sync"] = int(mm.group(1))

    # 全量门禁项数：verify.sh 的 --all 分支调度的检查数
    m["gate_checks"] = gate_checks()

    # 测试基线以 README 的质量闸门表为单一事实源（官网不得各自漂移）
    # 同时读出「测量时刻」：只对数字不对日期，会出现一边更新、另一边的旧日期照样报绿。
    readme = read(rel("README.md"))
    mm = re.search(r"`cargo test -p marguerite-core --lib` \| ([\d,]+) passed / ([\d,]+) failed[^\n]*?(\d{4}-\d{2}-\d{2})", readme)
    if not mm:
        raise RuntimeError("README.md 的质量闸门表里找不到核心测试基线（或缺少测量日期）")
    m["core_tests"] = int(mm.group(1).replace(",", ""))
    m["core_failed"] = int(mm.group(2).replace(",", ""))
    m["core_tests_at"] = mm.group(3)
    # 旧正则写死了 `passed / 0 failed`：README 一旦如实报出失败数（2026-11-03 起就是
    # `5505 passed / 55 failed`），这里就抛异常、整条检查退成 2 —— 于是「官网印着
    # 5142 passed / 0 failed」这种真漂移永远报不出来，因为它前面先崩了。
    # 如实读两个数，漂移才会以 exit 1 的形式露出来（不是放宽基线，是读得懂基线）。
    mm = re.search(r"`webui` unit tests \(Vitest\) \| ([\d,]+) passed / ([\d,]+) failed[^\n]*?(\d{4}-\d{2}-\d{2})", readme)
    if not mm:
        raise RuntimeError("README.md 的质量闸门表里找不到控制台测试基线（或缺少测量日期）")
    m["webui_tests"] = int(mm.group(1).replace(",", ""))
    m["webui_failed"] = int(mm.group(2).replace(",", ""))
    m["webui_tests_at"] = mm.group(3)

    # 配乐拍点：beat-map.json 是唯一事实源
    beats = json.loads(read(rel("website", "beat-map.json")))
    m["bpm"] = int(round(beats["beatBpm"]))
    m["film_seconds"] = int(round(beats["duration"]))
    m["phase_ms"] = int(round(float(beats["beatPhase"]) * 1000))

    # 回环端口：`gateway::DEFAULT_PORT` 是唯一事实源（官网四处印 127.0.0.1:18790）
    gmod = read(rel("core", "src", "gateway", "mod.rs"))
    mm = re.search(r"pub const DEFAULT_PORT:\s*u16\s*=\s*([0-9_]+);", gmod)
    if not mm:
        raise RuntimeError("解析不出 gateway::DEFAULT_PORT")
    m["gateway_port"] = int(mm.group(1).replace("_", ""))

    return m


def gate_checks() -> int:
    """verify.sh 里 `MODE_ALL` 分支实际调度的 check_* 数。

    与 scripts/check-readme-claims.py 的 dispatched_checks() 同一套行级解析：
    `--all` 是 `if [ "$MODE_ALL" -eq 1 ]; then … fi`，不是 case 分支，
    拿 `--all)` 去匹配会解析出 0 项（AGENTS.md §8「无法验证 ≠ 通过」）。
    """
    lines = read(rel("scripts", "verify.sh")).splitlines()
    start = next(
        (i for i, ln in enumerate(lines) if ln.startswith('if [ "$MODE_ALL" -eq 1 ]')),
        None,
    )
    if start is None:
        raise RuntimeError("解析不出 verify.sh 的 MODE_ALL 分支")
    body = []
    for line in lines[start + 1 :]:
        if line.startswith("fi"):
            break
        body.append(line)
    # 2026-12-02：与 check-readme-claims.py 的 DISPATCH 用同一套解析——纯调用、run_precheck、
    # run_dependent 三种形态都要数。原正则只数纯调用，漏掉经 run_precheck / run_dependent
    # 调度的 18 项，于是要求官网写 43，而单一真源 scripts/gate-facts.json 记的是 61。
    triples = re.findall(
        r'^\s{2}(?:(check_\w+)\s*$|run_precheck\s+(check_\w+)\s*$|run_dependent\s+"[^"]+"\s+(check_\w+)\s*$)',
        "\n".join(body),
        re.M,
    )
    calls = [name for triple in triples for name in triple if name]
    if not calls:
        raise RuntimeError("MODE_ALL 分支里没找到任何检查调用")
    return len(calls)


def site_claims(site: str) -> dict[str, int | None]:
    """从官网文本里抽出被核对的数字；找不到某项返回 None（由调用方判失败）。"""
    out: dict[str, int | None] = {}
    plain = re.sub(r"<[^>]+>", " ", site)
    plain = re.sub(r"\s+", " ", plain)

    def num(pattern: str) -> int | None:
        m = re.search(pattern, plain)
        return None if m is None else int(m.group(1).replace(",", ""))

    out["rust_lines"] = num(r"([\d,]+) 行 Rust")
    out["rust_files"] = num(r"Rust · ([\d,]+) 个文件")
    out["fe_lines"] = num(r"([\d,]+) 行 前端")
    out["fe_files"] = num(r"前端 · ([\d,]+) 个文件")
    out["py_lines"] = num(r"([\d,]+) 行 Python")
    out["py_files"] = num(r"Python · ([\d,]+) 个文件")
    out["skills_md"] = num(r"([\d,]+) 份 技能文档")
    out["tool_modules"] = num(r"(\d+) 个 工具模块")
    out["views"] = num(r"(\d+) 控制台视图")
    out["core_dirs"] = num(r"(\d+) 内核子系统模块")
    out["rpc_methods"] = num(r"(\d+) RPC 方法声明")
    out["cjk_lines"] = num(r"当前 (\d+) 行")
    out["cli_routes"] = num(r"(\d+) 条路由")
    out["guards"] = num(r"架构守卫 (\d+) 道")
    out["locales"] = num(r"(?:界面语言\s*)?(\d+)\s*种(?:语言)?")
    out["version_sync"] = num(r"版本号 (\d+) 处同步")
    out["gate_checks"] = num(r"(\d+) 项发版门禁")
    out["core_tests"] = num(r"(\d+) 核心测试通过")
    out["webui_tests"] = num(r"(\d+) 控制台单测通过")
    out["bpm"] = num(r"(\d+) BPM")
    out["film_seconds"] = num(r"(\d+)\s*秒(?:影片|卡点)")
    out["gateway_port"] = num(r"127\.0\.0\.1:(\d+)")
    # 相位是秒小数（0.778s），单独放大成毫秒再比，避免 num() 的 int() 直接吃掉小数
    mm = re.search(r"相位 ([\d.]+)s", plain)
    out["phase_ms"] = None if mm is None else int(round(float(mm.group(1)) * 1000))
    return out


def main() -> int:
    try:
        sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    except (OSError, ValueError):
        pass
    try:
        files = commit_set()
        measured = measure(files)
        site = read(rel("website", "index.html"))
        field_notes = read(rel("website", "field-notes.html"))
        docs = read(rel("website", "docs.html"))
    except (RuntimeError, OSError, KeyError, ValueError, json.JSONDecodeError) as exc:
        print("[FAIL] 无法验证（按未通过处理）：%s" % exc)
        return 2

    claims = site_claims(site)
    field_claims = site_claims(field_notes)
    docs_claims = site_claims(docs)
    # 首页迁移后，代码量台账在 field-notes.html，技术数据卡在 docs.html。
    # 按现在的实际落点取数，不能把「迁走」误报成「缺失」。
    field_keys = {
        "rust_lines", "rust_files", "fe_lines", "fe_files", "py_lines", "py_files",
        "skills_md", "tool_modules",
    }
    docs_keys = {
        "views", "core_dirs", "rpc_methods", "cjk_lines", "version_sync", "gate_checks",
        "core_tests", "webui_tests", "phase_ms",
    }
    bad: list[str] = []
    # P0-5（2026-12-08）：首页用量口径统一为“约 400 亿 token（估算）”，真实值 300–600 亿，
    # 口径更新于 2026-12-02；“万亿”“2000 个版本”“5 个大仓库”已废弃，不得重现。
    # 注意：field-notes.html 仍保留 69 个仓库的统计块（定义待 Noah 确认），故只在首页断言。
    if "万亿" in site:
        bad.append("website/index.html: 仍有已废弃的“万亿”用量口径（应为约 400 亿 token（估算））")
    if "2000" in site:
        bad.append("website/index.html: 仍有已废弃的“2000 个版本”口径（无来源，已删除）")
    if "300–600 亿" not in site:
        bad.append("website/index.html: 用量区缺少“300–600 亿”真实值区间")
    if "2026-12-02" not in site:
        bad.append("website/index.html: 用量区缺少口径更新日期“2026-12-02”")
    for key in claims:
        if key in field_keys:
            want, source = field_claims[key], "website/field-notes.html"
        elif key in docs_keys:
            want, source = docs_claims[key], "website/docs.html"
        elif key == "cli_routes":
            mm = re.search(r'data-proof="cli-routes"[^>]*>?.*?data-count="([\d,]+)"', docs)
            want = None if mm is None else int(mm.group(1).replace(",", ""))
            source = "website/docs.html"
        else:
            want, source = claims[key], "website/index.html"
        have = measured.get(key)
        if want is None:
            bad.append(f"{key}: {source} 里找不到这条数字（结构变了，检查器需要跟着改）")
        elif want != have:
            bad.append(f"{key}: {source} 宣称 {want:,} · 实测 {have:,}")

    # 自检：抽数 schema 不得静默缩水（见 SITE_CLAIM_KEYS 的说明）。
    dropped = SITE_CLAIM_KEYS - set(claims) - set(RETIRED_CLAIMS)
    if dropped:
        bad.append(
            "site_claims() 少了已登记项：%s（不要静默删 pattern；确需退役请登记 RETIRED_CLAIMS 并写明理由）"
            % ", ".join(sorted(dropped))
        )
    stale = set(RETIRED_CLAIMS) - SITE_CLAIM_KEYS
    if stale:
        bad.append("RETIRED_CLAIMS 登记了 schema 里没有的项：%s" % ", ".join(sorted(stale)))

    # docs.html 的每张 data-proof 数字卡都与同一实测值对账；测试卡连失败数也核对。
    for proof, key, label in (
        ("views", "views", "控制台视图数"),
        ("core-modules", "core_dirs", "内核子系统模块数"),
        ("rpc", "rpc_methods", "RPC 方法声明数"),
        ("cli-routes", "cli_routes", "CLI 路由数"),
        ("core-tests", "core_tests", "核心测试通过数"),
        ("webui-tests", "webui_tests", "控制台单测通过数"),
        ("gate", "gate_checks", "全量门禁检查项数"),
    ):
        # 不加 re.S：data-count 必须落在同一行，否则会串到下一张卡上。
        mm = re.search(r'data-proof="%s"[^>]*>?.*?data-count="([\d,]+)"' % proof, docs)
        if mm is None:
            bad.append(f"website/docs.html: 找不到 {label} 的数据卡（结构变了，检查器要跟着改）")
        elif int(mm.group(1).replace(",", "")) != measured[key]:
            bad.append(
                f"website/docs.html {proof}: 官网宣称 {int(mm.group(1).replace(',', '')):,} · "
                f"实测 {measured[key]:,}"
            )
    for proof, key, label in (
        ("core-tests", "core_failed", "核心测试失败数"),
        ("webui-tests", "webui_failed", "控制台单测失败数"),
    ):
        mm = re.search(
            r'data-proof="%s".*?<span class="stat__l">[^<]*· ([\d,]+) 失败' % proof, docs
        )
        if mm is None:
            bad.append(f"website/docs.html: 找不到 {label}（数据卡文案改了，检查器要跟着改）")
        elif int(mm.group(1).replace(",", "")) != measured[key]:
            bad.append(
                f"website/docs.html {proof}: 官网宣称 {int(mm.group(1).replace(',', '')):,} 失败 · "
                f"实测 {measured[key]:,} 失败"
            )
    # 闸门终端块里的 `webui tests · N passed / M failed` 是同一条宣称的第二处落点：
    # 它曾经印着 README 任何版本里都没有过的 5142/0，所以也必须钉在同一份基线上。
    mm = re.search(r"webui tests · ([\d,]+) passed / ([\d,]+) failed", docs)
    if mm is None:
        bad.append("website/docs.html: 终端块里找不到 webui tests 那一行（结构变了，检查器要跟着改）")
    elif (int(mm.group(1).replace(",", "")), int(mm.group(2).replace(",", ""))) != (
        measured["webui_tests"], measured["webui_failed"]
    ):
        bad.append(
            f"website/docs.html: 终端块宣称 {int(mm.group(1).replace(',', '')):,} passed / "
            f"{int(mm.group(2).replace(',', '')):,} failed · README 质量闸门表是 "
            f"{measured['webui_tests']:,} passed / {measured['webui_failed']:,} failed"
        )

    # 英文落地页已并入单一首页：原先在 index.en.html 核对的 4 组数字改按真实落点核对。
    # 首页承担 RPC 方法声明数与 CLI 路由数；发版门禁数与幽灵声明数只在 docs.html，
    # 由上面 docs_keys / `幽灵声明` 两处断言覆盖，不在首页重复要求（首页本来就不写）。
    index_plain = re.sub(r"<[^>]+>", " ", site)
    index_plain = re.sub(r"\s+", " ", index_plain)
    for key, pattern, label in (
        ("rpc_methods", r"([\d,]+) 条 RPC 方法声明", "RPC 方法声明数"),
        ("cli_routes", r"(?:CLI\s*路由\s*)?([\d,]+)\s*条(?!\s*RPC)(?:\s*路由)?", "CLI 路由数"),
    ):
        mm = re.search(pattern, index_plain)
        if mm is None:
            bad.append(f"website/index.html: 找不到 {label}（结构变了，检查器要跟着改）")
        elif int(mm.group(1).replace(",", "")) != measured[key]:
            bad.append(
                f"website/index.html {key}: 宣称 {int(mm.group(1).replace(',', '')):,} · "
                f"实测 {measured[key]:,}"
            )
    mm = re.search(r"幽灵声明\s*([\d,]+)\s*条", docs)
    if mm is None:
        bad.append("website/docs.html: 找不到 RPC 幽灵声明数")
    elif int(mm.group(1).replace(",", "")) != measured["rpc_ghosts"]:
        bad.append(f"website/docs.html rpc_ghosts: 宣称 {mm.group(1)} · 实测 {measured['rpc_ghosts']}")

    # field-notes.html 的开发史同时保留历史 28/28 与当前调度数；只核对后者，
    # 不把明确标注日期的历史记录当成当前基线。
    mm = re.search(r"此后调度扩到\s*([\d,]+)\s*项", field_notes)
    if mm is None:
        bad.append("website/field-notes.html: 找不到当前门禁调度数")
    elif int(mm.group(1).replace(",", "")) != measured["gate_checks"]:
        bad.append(
            f"website/field-notes.html gate_checks: 宣称 {int(mm.group(1).replace(',', '')):,} · "
            f"实测 {measured['gate_checks']:,}"
        )

    # 门禁总数在同一页面里还有其它句式与重复落点。只核对上面的主锚点和
    # data-count，会留下「一处改成 47、另一处仍是 43」的同页漂移盲区。
    # 每类文案的落点数也钉住：整句被删掉时必须报结构变化，不能静默少查。
    for page, raw, patterns in (
        ("website/field-notes.html", field_notes, (("当前门禁", r"当前\s*([\d,]+)\s*项", 1),)),
        (
            "website/docs.html",
            docs,
            (
                ("全量门禁机制", r"([\d,]+)\s*项全量门禁", 1),
                ("当前门禁", r"当前\s*([\d,]+)\s*项", 2),
                ("全量门禁卡片正文", r"([\d,]+)\s+全量门禁检查项", 1),
            ),
        ),
    ):
        plain = re.sub(r"<[^>]+>", " ", raw)
        plain = re.sub(r"\s+", " ", plain)
        for label, pattern, expected_count in patterns:
            matches = list(re.finditer(pattern, plain))
            if len(matches) != expected_count:
                bad.append(
                    f"{page} {label}: 应有 {expected_count} 处，实得 {len(matches)} 处"
                    "（文案结构变了，检查器要跟着改）"
                )
            for match in matches:
                claimed = int(match.group(1).replace(",", ""))
                if claimed != measured["gate_checks"]:
                    bad.append(
                        f"{page} {label}: 宣称 {claimed:,} · 实测 {measured['gate_checks']:,}"
                    )

    # 版本号：`core/Cargo.toml` 是单一事实源（AGENTS.md §2）。
    # 只比对「当前版本」会出现的固定位置 —— 开发史里那句「32 天里从 0.2.7 走到 0.2.17」
    # 是历史陈述，不是版本号声明，拿全站 semver 一起比会把它误判成漂移。
    cargo = read(rel("core", "Cargo.toml"))
    mm = re.search(r"^version\s*=\s*\"([^\"]+)\"", cargo, re.M)
    if not mm:
        print("[FAIL] 无法验证（按未通过处理）：core/Cargo.toml 里读不到 version")
        return 2
    canon = mm.group(1)
    for page in ("index.en.html", "docs.html", "changelog.html"):
        body = read(rel("website", page))
        found = re.findall(r"data-ver[^>]*?>([^<]*)<", body)
        found += [m for m in re.findall(r"data-ver[^>]*>([^<]{0,80})", body) if m not in found]
        versions = sorted({v for v in re.findall(r"\d+\.\d+\.\d+", " ".join(found))})
        if not versions:
            bad.append(f"website/{page}: 找不到当前版本 data-ver 标记")
        elif versions != [canon]:
            bad.append(f"website/{page}: 当前版本宣称 {versions} · core/Cargo.toml 是 {canon}")

    current = re.findall(
        r"(?:版本 (?:<code>)?|Marguerite |MARGUERITE · |notice__tag\">|开发到 )(\d+\.\d+\.\d+)",
        site,
    )
    if not current:
        bad.append("version: 官网里找不到「当前版本」位置的版本号（结构变了，检查器要跟着改）")
    for v in set(current):
        if v != canon:
            bad.append(f"version: 官网宣称 {v} · core/Cargo.toml 是 {canon}")

    # 测量时刻也纳入对照：数字相同但日期不同，说明一边改了、另一边还挂着旧基线。
    for label, key, pattern in (
        ("core", "core_tests_at", r"core tests[^\n]*?(\d{4}-\d{2}-\d{2})"),
        ("webui", "webui_tests_at", r"webui tests[^\n]*?(\d{4}-\d{2}-\d{2})"),
    ):
        mm = re.search(pattern, docs)
        if mm is None:
            bad.append(f"website/docs.html: 终端块里找不到 {label} 证据日期（结构变了，检查器要跟着改）")
        elif mm.group(1) != measured[key]:
            bad.append(
                f"website/docs.html {label} 证据日期 {mm.group(1)} · "
                f"README 质量闸门表 {measured[key]}（数字与日期必须同一次复测）"
            )

    # 两份 README 的「架构守卫道数」也一起对账：它不在 check-readme-claims.py 的
    # 事实清单里（那条只比对中英两份互相对得上的数字）。
    # 同一份文档里可能有多处落点，全部都必须等于实测道数，避免只改一处就报绿。
    for doc, pat in (
        ("README.md", r"(\d+) architecture guards"),
        ("README.zh-Hans.md", r"(\d+) 项架构守卫"),
    ):
        found = [int(v) for v in re.findall(pat, read(rel(doc)))]
        if not found:
            bad.append(f"{doc}: 找不到「架构守卫」这一行（表格改了，检查器要跟着改）")
        elif any(count != measured["guards"] for count in found):
            bad.append(
                f"{doc}: 宣称 {sorted(set(found))} 项架构守卫 · 实测 {measured['guards']} 道"
                "（同一文档的所有落点都必须一致）"
            )

    # 两份 README、CI 注释与官网那句「本页 23 个代码台账数字」必须等于本脚本实际核对的条数。
    # 不钉这一条，「约 20」就会在加第 24 项宣称的那天变成新的漂移源 ——
    # 而这类漂移正是本脚本存在的理由。
    for doc, pat in (
        ("README.md", r"landing page's (\d+) printed numbers"),
        ("README.zh-Hans.md", r"官网印的 (\d+) 个数字"),
        (".github/workflows/ci.yml", r"prints (\d+) hard numbers"),
    ):
        mm = re.search(pat, read(rel(doc)))
        if mm is None:
            bad.append(f"{doc}: 找不到「官网印了几个数」这句话（表格改了，检查器要跟着改）")
        elif int(mm.group(1)) != len(claims):
            bad.append(f"{doc}: 宣称核对 {mm.group(1)} 项 · 本脚本实际核对 {len(claims)} 项")

    # 这句话已随技术台账迁到 docs.html；仍须等于本脚本实际核对的指标数。
    mm = re.search(r"本页 (\d+) 个台账数字", docs)
    if mm is None:
        bad.append("website/docs.html: 找不到「本页 N 个台账数字」这句话（结构变了，检查器要跟着改）")
    elif int(mm.group(1)) != len(claims):
        bad.append(f"website/docs.html: 宣称 {mm.group(1)} 个 · 本脚本实际核对 {len(claims)} 项")

    # 路径指针必须真实存在（core/src/provider 就是这么被抓出来的）。
    # 只判「纯路径」的 code 片段：命令行、glob、带参数的示例一律放过，否则全是假阳性。
    for token in sorted(set(re.findall(r"<code>([^<]+)</code>", site))):
        path = token.strip().rstrip("/")
        if not re.fullmatch(r"[A-Za-z0-9_.@/-]+", path):
            continue
        if not re.match(r"(core|webui|pyengine|gui|tui|scripts|docs|skills|workbench)/", path):
            continue
        if not os.path.exists(os.path.join(ROOT, path.replace("/", os.sep))):
            bad.append(f"死路径：官网引用了 {path}，仓库里没有")

    # 未开源期间，官网不得链向**源码仓库**。链向 Releases（安装包）或模型权重仓库是刻意的，
    # 所以判据只能取 `git remote get-url origin` 那条 —— 用「任何 github 链接」当判据
    # 会把 5 条正当的权重下载全报成缺陷（假阳性）。
    origin = subprocess.run(
        ["git", "config", "--get", "remote.origin.url"], cwd=ROOT, capture_output=True
    )
    origin_repo = origin.stdout.decode("utf-8", "replace").strip().removesuffix(".git")
    if not origin_repo:
        raise RuntimeError("读不到 remote.origin.url —— 无法判断哪条是源码仓库外链")
    slug = origin_repo.split("github.com/")[-1].removesuffix("/").lower()
    for href in re.findall(r'href="(https://github\.com/[^"]+)"', site):
        parts = href.removeprefix("https://github.com/").split("/")
        # 只比对 owner/repo 这两段，否则 Marguerite-Releases 会被 Marguerite 前缀误伤
        if "/".join(parts[:2]).lower() == slug:
            bad.append(f"源码未开放期间不应外链到源码仓库：{href}")

    if bad:
        print("[FAIL] 官网硬事实对账 %d 处漂移：" % len(bad))
        for line in bad:
            print("   - " + line)
        return 1

    print(
        "[PASS] 官网硬事实对账 —— Rust {rust_lines:,} 行/{rust_files} 文件 · "
        "前端 {fe_lines:,} 行/{fe_files} 文件 · Python {py_lines:,} 行/{py_files} 文件 · "
        "技能文档 {skills_md:,} · 工具模块 {tool_modules} · 视图 {views} · 内核模块 {core_dirs} · "
        "RPC {rpc_methods} · CLI 路由 {cli_routes} · 守卫 {guards} 道 · 语言 {locales} · "
        "版本同步 {version_sync} 处 · 门禁 {gate_checks} 项 · 基线 core {core_tests:,}/webui {webui_tests:,} · "
        "{bpm} BPM · CJK 棘轮 {cjk_lines} 行".format(**measured)
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
