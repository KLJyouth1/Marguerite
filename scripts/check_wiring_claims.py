#!/usr/bin/env python3
"""接线声明对账（wiring claims）：把「注释说没接」与「代码其实接了」的漂移变成硬闸。

本守卫审的是**声明面**，与 scripts/audit-wiring.py 的 A–G 七轴（**符号面**：RPC 方法名、
枚举变体、模块名、help 表）互补而不重叠：

  - 符号面能抓「有实现、界面没入口」；
  - 声明面能抓「注释还写着尚未接线，其实 prompt_contract 早已在用」——
    后者是 2026-11-06 在 core/src/model/prompt_cache_audit.rs 上真实发生的漂移：
    模块头注释自称「尚未接线 / 不提供开关」，而 PromptAssembly::diff() 已经在调用
    它的 audit() / is_cache_stable() / CacheVerdict。两边各自「自洽」，合起来是假信息。

为什么不直接扩展 audit-wiring.py：
  1. 它的判据结果写进 scripts/wiring-baseline.json 棘轮，新增一轴会改动
     RATCHET_KEYS、--update-baseline 的 payload 与 16 项计数契约 —— 属共享门禁改动，
     需主控裁决，不适合由单轮增量擅自动。
  2. 本轴判据是自然语言声明状态 ↔ 引用事实，与符号面判据不同；独立成脚本既避免
     污染棘轮基线，将来要并入也能整段迁移。
本守卫复用它的判据思想（剥测试块、剥行注释、只认生产引用），不复制实现、不改基线。

判据刻意采用**机器可读标记** `WIRING_STATE: wired | unwired`，不扫「尚未接线」这类
自然语言：同一份注释里完全可能合理地出现「例如有人重新写回『尚未接线』」这样的
说明文字，按裸子串判会把正确注释误判成漂移（这是本脚本第一版就踩到的反例）。
没有标记的模块不参与硬闸，由 --scan 列为 INFO，供后续具名登记。

**语义边界（独立评审回修）**：`wired` 只表示「存在生产引用点」，**不等于运行时生效**。
灰度开关是否默认开启、开启率有多少、分桶是否命中，属于另一层事实，不在本守卫
判定范围 —— 例如 `prompt_contract` 有真实读取点，但 `gateway/chat.rs` 的
`prompt_contract_enabled()` 默认 `unwrap_or(false)`。相关欠账见台账 G8。

**强制力边界（独立评审回修，2026-11-13 校正）**：本脚本**已接入 `scripts/verify.sh`**
的 `--fast` / `--core` / `--governance` / `--all` 四档（见各档 `check_wiring_claims`
调度行），并由 `scripts/gate-guard-manifest.json` 纳入门禁覆盖审计；不再是
"只在单轮人工执行"的守卫。此前本节误写"尚未接入任何模式"，与 verify.sh 的实际
调度矛盾（`docs/audit/2026-11-06-measurement-gap-register.md` G9 已记录 2026-11-07
完成接入），现按代码事实更正。

退出码：0 = 对账通过；1 = 漂移或锚点丢失；2 = 契约表/文件不可读。
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path

if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")

ROOT = Path(__file__).resolve().parents[1]
CORE_SRC = ROOT / "core" / "src"

# 具名登记：新增模块必须显式加入，不允许靠泛扫自动「变绿」。
# consumers 是**锚点绊线**：登记了但引用被删 => 判红，而不是静默少一项。
CLAIMS: list[dict] = [
    {
        "path": "core/src/model/prompt_cache_audit.rs",
        "module": "prompt_cache_audit",
        "expect": "wired",
        "consumers": ["core/src/model/prompt_contract.rs"],
        "note": "判定由 PromptAssembly::diff() 消费；装配链路与灰度开关在 prompt_contract.rs / gateway/chat.rs",
    },
    {
        "path": "core/src/model/prompt_contract.rs",
        "module": "prompt_contract",
        "expect": "wired",
        "consumers": ["core/src/gateway/chat.rs"],
        "note": "宿主模块（独立评审回修后纳入硬闸）：FEATURE_ENV 灰度开关由 gateway/chat.rs::prompt_contract_enabled() 真实读取但默认关；其头注释此前自称『尚未接线』，是第二处声明漂移，已一并更正",
    },
    {
        "path": "core/src/harness/working_ledger.rs",
        "module": "working_ledger",
        "expect": "wired",
        "consumers": [
            "core/src/orchestration/mod.rs",
            "core/src/gateway/harness_rpc.rs",
        ],
        "note": "认知控制面 P1/P0：Orchestrator 在回合收口时投影账本、loop 档在回合内建账本并按工具批次重锚；harness_rpc 经 harness.working_ledger / harness.profile 只读暴露。账本进模型上下文由 MARGUERITE_HARNESS_LEDGER_CONTEXT 控制且默认关闭（理由见工作账本模块文档）",
    },
    {
        "path": "core/src/harness/mod.rs",
        "module": "Harness",
        "expect": "unwired",
        "consumers": [],
        "note": "门面 Harness 除自身单测外没有生产构造点（2026-11-25 核对）：网关子代理/团队路径各自持有带会话、进度、取消与领地策略的 SubAgentManager，替换会丢语义，故本轮不做。状态同时钉成编译期常量 FACADE_WIRING 并由单测断言；一旦生产代码出现 Harness::new，本项判红，提醒同步改 WIRING_STATE 与本表",
    },
]

STATE_RE = re.compile(r"^\s*//!\s*WIRING_STATE:\s*(wired|unwired)\s*$", re.M)
TEST_PATH_RE = re.compile(r"(\.test\.|\.spec\.|__tests__|/tests/|_test\.rs$)")


def read(path: Path) -> str:
    try:
        return path.read_text(encoding="utf-8", errors="replace")
    except OSError:
        return ""


def strip_test_blocks(text: str) -> str:
    """剥掉 #[cfg(test)] 块，避免测试自己引用模块被算成生产接线。"""
    parts: list[str] = []
    i = 0
    while True:
        m = re.search(r"#\[cfg\(test\)\]", text[i:])
        if not m:
            parts.append(text[i:])
            return "".join(parts)
        start = i + m.start()
        parts.append(text[i:start])
        b = text.find("{", start)
        if b < 0:
            return "".join(parts)
        depth, j = 0, b
        while j < len(text):
            if text[j] == "{":
                depth += 1
            elif text[j] == "}":
                depth -= 1
                if depth == 0:
                    break
            j += 1
        i = j + 1


def production_sources() -> dict[str, str]:
    """core/src 下所有非测试 Rust 源，剥测试块与行注释后的文本。"""
    out: dict[str, str] = {}
    for p in sorted(CORE_SRC.rglob("*.rs")):
        rel = p.relative_to(ROOT).as_posix()
        if TEST_PATH_RE.search(rel):
            continue
        text = strip_test_blocks(read(p))
        text = re.sub(r"//[^\n]*", "", text)
        out[rel] = text
    return out


def header_state(text: str) -> str | None:
    """只在文件头连续的 //! 文档注释里认 WIRING_STATE，不扫全文。"""
    lines = text.splitlines()
    head: list[str] = []
    for line in lines:
        if line.lstrip().startswith("//!"):
            head.append(line)
            continue
        if not line.strip():
            continue
        break
    m = STATE_RE.search("\n".join(head))
    return m.group(1) if m else None


def consumers_of(module: str, sources: dict[str, str], self_path: str) -> list[str]:
    """引用模式：module:: （含 use crate::...::module::{...}），排除模块自身。

    这里**再剥一次行注释**：production_sources() 已经剥过，但判据不该依赖调用方的
    预处理 —— selftest 直接给原始文本时也必须成立。注释里提到 module:: 不是接线。
    """
    pat = re.compile(r"(?<!\w)" + re.escape(module) + r"\s*::")
    hits = []
    for rel, text in sources.items():
        if rel == self_path:
            continue
        body = re.sub(r"//[^\n]*", "", text)
        if pat.search(body):
            hits.append(rel)
    return sorted(hits)


def natural_claim_hints(text: str) -> list[str]:
    """仅供 --scan 的 INFO：自然语言里出现了接线/未接线措辞但无机器标记。

    「尚未接线」包含「未接线」：按裸子串会把同一处措辞报两次。按长度降序取最长
    匹配后剔除其子串。这只影响 INFO 可读性，硬闸判据只看 WIRING_STATE 标记。
    """
    head = "\n".join(
        l for l in text.splitlines()[:40] if l.lstrip().startswith("//!"))
    words = ("不提供开关", "尚未接线", "尚未接入", "已接线", "未接线", "已接入")
    hits: list[str] = []
    for w in sorted(words, key=len, reverse=True):
        if w in head and not any(w in h for h in hits):
            hits.append(w)
    return sorted(hits)


def evaluate(claims: list[dict], sources: dict[str, str]) -> tuple[list[bool], list[str]]:
    results: list[bool] = []
    notes: list[str] = []

    def check(name: str, ok: bool, detail: str) -> None:
        results.append(ok)
        print(f"[{'PASS' if ok else 'FAIL'}] {name} :: {detail}")
        if not ok:
            notes.append(name)

    for c in claims:
        rel, module, expect = c["path"], c["module"], c["expect"]
        p = ROOT / rel
        text = read(p)
        check(f"{module}: 文件与声明标记存在",
              bool(text) and header_state(text) is not None,
              f"{rel} 需含 '//! WIRING_STATE: wired|unwired' 头标记")

        state = header_state(text)
        check(f"{module}: 声明状态与契约表一致",
              state == expect,
              f"契约表 expect={expect} / 实际 WIRING_STATE={state}")

        hits = consumers_of(module, sources, rel)
        check(f"{module}: 生产引用与声明一致",
              (bool(hits) if expect == "wired" else not hits),
              f"expect={expect} / 实际引用点 {len(hits)} 处: {', '.join(hits[:4]) or '无'}")

        for consumer in c.get("consumers", []):
            check(f"{module}: 锚点 {consumer} 仍引用",
                  consumer in hits,
                  "登记的消费点被删除或改名，闸门会被看瞎")
        if c.get("note"):
            notes.append(f"note: {module}: {c['note']}")
    return results, notes


def selftest() -> bool:
    """判据自检：两种漂移都必须被抓到，正常状态必须放过。"""
    ok = True

    def expect(cond: bool, msg: str) -> None:
        nonlocal ok
        if not cond:
            ok = False
            print(f"[FAIL] selftest: {msg}")

    wired = "//! WIRING_STATE: wired\n//! 例如有人重新写回「尚未接线」是说明文字，不应误判。\n"
    unwired = "//! WIRING_STATE: unwired\n"
    none = "//! 尚未接线：本模块只提供纯函数。\n"
    expect(header_state(wired) == "wired", "wired 标记须被识别，且说明文字不得干扰")
    expect(header_state(unwired) == "unwired", "unwired 标记须被识别")
    expect(header_state(none) is None, "无标记时不得靠自然语言猜状态")
    expect(natural_claim_hints(none) == ["尚未接线"], "--scan 提示须能列出自然语言措辞")

    sources_wired = {"core/src/model/prompt_contract.rs":
                     "use crate::model::prompt_cache_audit::{audit, is_cache_stable};"}
    sources_bare = {"core/src/model/prompt_contract.rs": "let x = 1;"}
    expect(consumers_of("prompt_cache_audit", sources_wired, "core/src/model/prompt_cache_audit.rs")
           == ["core/src/model/prompt_contract.rs"], "use 语句须算生产引用")
    expect(consumers_of("prompt_cache_audit", sources_bare, "core/src/model/prompt_cache_audit.rs")
           == [], "无引用须为空")
    # 剥注释后不得把注释里的 module:: 当引用
    expect(consumers_of("prompt_cache_audit",
                        {"core/src/x.rs": "// prompt_cache_audit::audit 只是注释"},
                        "core/src/model/prompt_cache_audit.rs") == [],
           "行注释里的引用不得算接线")
    print("WIRING_CLAIMS_SELFTEST: " + ("PASS" if ok else "FAIL"))
    return ok


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--json", action="store_true", help="输出对账结果 JSON")
    ap.add_argument("--selftest", action="store_true", help="只跑判据自检（不读仓库）")
    ap.add_argument("--scan", action="store_true",
                    help="INFO：泛扫 core/src 中带接线措辞但无机器标记的模块，供后续具名登记")
    args = ap.parse_args()

    if args.selftest:
        return 0 if selftest() else 1
    if not selftest():
        return 1

    sources = production_sources()
    print(f"SCANNED={len(sources)}")
    if len(sources) < 20:
        print(f"[FAIL] 生产源扫描数异常：{len(sources)}（扫描路径被改动？）")
        return 2

    results, notes = evaluate(CLAIMS, sources)

    if args.scan:
        print("--- INFO: 未登记但含接线措辞的模块（不判红，供具名登记）---")
        found = 0
        for rel, raw in ((p.relative_to(ROOT).as_posix(), read(p))
                         for p in sorted(CORE_SRC.rglob("*.rs"))):
            if TEST_PATH_RE.search(rel) or header_state(raw) is not None:
                continue
            hints = natural_claim_hints(raw)
            if hints:
                found += 1
                print(f"        {rel}: {' / '.join(hints)}")
        print(f"       共 {found} 个候选")

    ok = all(results)
    if args.json:
        print(json.dumps({"ok": ok, "checks": len(results),
                          "passed": sum(results), "notes": notes},
                         ensure_ascii=False, indent=1))
    print(f"=== {'PASS' if ok else 'FAIL'}: {sum(results)}/{len(results)} 项接线声明对账通过 ===")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
