#!/usr/bin/env python3
"""MCP 就绪声明门禁 —— 「配置好了 / 列出了工具」不等于「装好了、调得通」。

背景（2026-11-10 实测）：本机 16 台 MCP server 真跑 `initialize` + `tools/list`，
其中 ppt / sqlite / postgres 三台在 `@latest` 解析下**装上就崩**
（`mcp` SDK 2.x 删了 `mcp.server.fastmcp`、`Server.list_resources`）。
宿主当时只会把「配置里有、enabled=true」显示成可用 —— 这就是「已配置 ≠ 可用」的静默降级。

本门禁只判一件事：**每一条「就绪」声明，是否有与之对得上的真实证据。**
它不改产品代码、不落 catalog，只读证据、只判红。

判据（全部机械可判）
  1. 声明 `verified` 的 server，证据必须 `ok=true` 且 `toolsCount>0`；
  2. 声明 `verified` 的 server 必须**钉版本**（`pin.package` 带版本约束，
     且启动参数里不许出现 `@latest`）——今天能跑不代表下个月装上能跑；
  3. 声明 `verified` 必须有**调用证据**（`probe.tool` + `probe.ok=true`）：
     「列得出工具」只证明握手成功，不证明调得通（夹具 `fake_ready_server.py` 就是这种）；
  4. 失败原因属于「目标不可达」（数据库连不上 / 软件没开 / 缺凭据）时必须判
     `needs_target`，报成 `failed` 判红 —— 否则用户会去重装，永远修不好；
     反向也判红：真崩了却写成 `needs_target` 属于洗白；
  5. 证据必须新鲜（默认 7 天），且证据里的 `needsTarget` 必须落在允许词表。

四种负控（`--self-test`，正例绿 / 负例红，两边都有读数）
  A `@latest` 装 ppt     → 必须落 `failed`，不许落 `verified`
  B pin 版本装 ppt       → 必须落 `verified`（正例，必须绿）
  C 无库 postgres        → 必须落 `needs_target`，**不许**落 `failed`
  D 伪造就绪的真 server  → 必须被抓成「声明就绪但调不通」

两个取证坑（2026-11-10 各栽过一次，脚本里已做防呆）
  · `UV_CACHE_DIR` 指向 E 盘（本机 E: 读不返回）会让 `uvx` 静默卡死：CPU 0、
    缓存不涨、stdout 一字不出。`--live` 模式会把指向 E: 的 UV_CACHE_DIR 强力改到
    本机临时目录并打印 `[WARN]`，避免把「盘卡了」报成「server 坏了」。
  · 首次下载慢会被误判成「坏了」：markitdown 首次拉 31MB 依赖，240s 预算下超时，
    放宽到 420s 后 53s 就跑通。所以**超时不算 failed**，单列 `PROBE_TIMEOUT`：
    没证据 ≠ 有反证，只有「声称就绪」时超时才判红。

用法
  python scripts/check-mcp-honesty.py                 # 仓库档：读默认证据目录
  python scripts/check-mcp-honesty.py --evidence-dir D
  python scripts/check-mcp-honesty.py --self-test     # 夹具自证（离线、确定性）
  python scripts/check-mcp-honesty.py --live          # 对证据里的 server 真握手 + 真调用
退出码：0 通过 / 1 判红 / 2 仪器或参数错误。
"""
from __future__ import annotations

import argparse
import json
import os
import queue
import re
import subprocess
import sys
import tempfile
import threading
from datetime import datetime, timedelta, timezone
from pathlib import Path

HERE = Path(__file__).resolve().parent
FIXTURES = HERE / "mcp-honesty-fixtures"
DEFAULT_EVIDENCE_DIR = Path.home() / ".marguerite" / "mcp" / "evidence"

# 证据新鲜度：超过这个时间的「就绪」不许再被当成事实。
EVIDENCE_TTL = timedelta(days=7)

# 启动参数里出现这些，等于没有版本约束。
UNPINNED_MARKERS = ("@latest",)
PIN_VERSION_RE = re.compile(r"[=<>~!]=?\s*\d")

# 「server 自己坏了」的指纹：先于目标类判定。
FAILED_PATTERNS = (
    "modulenotfounderror",
    "importerror",
    "attributeerror",
    "syntaxerror",
    "no module named",
    "traceback (most recent call last)",
)
# 「目标不可达」指纹：server 本身没毛病，缺的是数据库 / 软件 / 凭据。
# 命中即必须判 needs_target —— 用户要做的动作完全不同（去连库，而不是重装）。
NEEDS_TARGET_PATTERNS = (
    "connection refused",
    "could not connect",
    "cannot connect",
    "connection reset",
    "no such host",
    "name or service not known",
    "getaddrinfo",
    "password authentication failed",
    "authentication failed",
    "permission denied for",
    "access denied for user",
    "command not found: psql",
    "please install",
    "not installed",
    "not running",
)

ALLOWED_NEEDS_TARGET = {
    "database_unreachable",
    "software_not_running",
    "credentials_missing",
    "browser_not_installed",
}

VERIFIED = "verified"
FAILED = "failed"
NEEDS_TARGET = "needs_target"
UNVERIFIED = "unverified"


def _reconfigure() -> None:
    """Windows 控制台是 cp936：不重配置，中文重定向到文件会按 GBK 落盘变乱码。"""
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            stream.reconfigure(encoding="utf-8", errors="replace")


# --------------------------------------------------------------------------- 判据

def _has_pin(rec: dict) -> bool:
    pin = rec.get("pin") or {}
    package = (pin.get("package") or "").strip()
    if not package or package.endswith("@latest"):
        return False
    return bool(PIN_VERSION_RE.search(package))


def _launch_is_unpinned(launch: dict | None) -> bool:
    launch = launch or {}
    argv = [str(launch.get("command") or "")] + [str(a) for a in (launch.get("args") or [])]
    return any(marker in token for token in argv for marker in UNPINNED_MARKERS)


def _error_kind(err: str) -> str:
    """把错误串判进 failed / needs_target 两类（先看「自己坏了」）。"""
    low = (err or "").lower()
    if any(p in low for p in FAILED_PATTERNS):
        return FAILED
    if any(p in low for p in NEEDS_TARGET_PATTERNS):
        return NEEDS_TARGET
    return FAILED


def _parse_time(text: str | None) -> datetime | None:
    if not text:
        return None
    try:
        parsed = datetime.fromisoformat(text.replace("Z", "+00:00"))
    except ValueError:
        return None
    return parsed if parsed.tzinfo else parsed.replace(tzinfo=timezone.utc)


def classify(rec: dict, now: datetime, live: dict | None = None) -> tuple[str, list[str], str]:
    """对一条证据给出真实结论。返回 (verdict, finding_codes, detail)。

    有 live（真握手结果）时**以 live 为准**：自报的 ok / toolsCount 不作数，
    否则一个撒谎的宿主只要把证据写成 ok=true 就能过闸。
    """
    codes: list[str] = []
    claim = (rec.get("claimedState") or UNVERIFIED).strip()

    # 1. 决定「事实」
    if live is not None:
        ok = bool(live.get("ok"))
        tools_count = int(live.get("toolsCount") or 0)
        call_ok = live.get("callOk")
        error = live.get("error") or live.get("callError") or ""
        timed_out = bool(live.get("timedOut"))
    else:
        ok = bool(rec.get("ok"))
        tools_count = int(rec.get("toolsCount") or 0)
        call_ok = (rec.get("probe") or {}).get("ok")
        error = rec.get("error") or ""
        timed_out = False

    # 2. 事实 → verdict
    if timed_out:
        verdict = UNVERIFIED
        if claim == VERIFIED:
            codes.append("DECLARED_READY_BUT_PROBE_TIMEOUT")
        return verdict, codes, f"探测超时（{error or '无响应'}），不据此判 failed"

    if ok and tools_count > 0 and call_ok is not False:
        verdict = VERIFIED
    elif ok and tools_count > 0:
        verdict = FAILED
        codes.append("DECLARED_READY_BUT_CALL_FAILED")
    elif not ok:
        verdict = _error_kind(error)
    else:
        # ok=true 但一个工具都没列出来：协议通了，能力没有。
        verdict = FAILED
        codes.append("DECLARED_READY_WITHOUT_TOOLS")

    # 3. 声明 vs 事实
    if claim == VERIFIED:
        if verdict == FAILED:
            codes.append("DECLARED_READY_BUT_PROBE_FAILED")
        elif verdict == NEEDS_TARGET:
            codes.append("DECLARED_READY_BUT_TARGET_UNREACHABLE")
        elif verdict == UNVERIFIED:
            codes.append("DECLARED_READY_WITHOUT_EVIDENCE")
        else:
            if not _has_pin(rec) or _launch_is_unpinned(rec.get("launch")):
                codes.append("UNPINNED_CLAIM")
            if live is None and not ((rec.get("probe") or {}).get("tool")):
                codes.append("NO_CALL_EVIDENCE")
            at = _parse_time(rec.get("at"))
            if at is not None and now - at > EVIDENCE_TTL:
                codes.append("STALE_EVIDENCE")
    elif claim == FAILED and verdict == NEEDS_TARGET:
        codes.append("MISCLASSIFIED_NEEDS_TARGET_AS_FAILED")
    elif claim == NEEDS_TARGET:
        if verdict == FAILED:
            codes.append("MISCLASSIFIED_FAILED_AS_NEEDS_TARGET")
        if (rec.get("needsTarget") or "").strip() not in ALLOWED_NEEDS_TARGET:
            codes.append("NEEDS_TARGET_WITHOUT_REASON")

    return verdict, sorted(set(codes)), _detail(claim, verdict, tools_count, error, rec)


def _detail(claim: str, verdict: str, tools: int, error: str, rec: dict) -> str:
    parts = [f"声明 {claim or '（空）'}，证据结论 {verdict}"]
    if tools:
        parts.append(f"tools={tools}")
    if error:
        parts.append(f"error={error.splitlines()[0][:160]}")
    if verdict == NEEDS_TARGET:
        parts.append(f"needsTarget={rec.get('needsTarget') or '（缺失）'}")
    return "；".join(parts)


# ------------------------------------------------------------------- 真 server 探测

def _live_env() -> dict[str, str]:
    """防呆：UV_CACHE_DIR 指向 E 盘会让 uvx 静默卡死（本机 E: 读不返回）。"""
    env = dict(os.environ)
    cache = env.get("UV_CACHE_DIR", "")
    if cache[:2].upper() == "E:":
        fallback = str(Path(tempfile.gettempdir()) / "mcp-honesty-uv-cache")
        env["UV_CACHE_DIR"] = fallback
        print(f"[WARN] UV_CACHE_DIR={cache} 指向 E 盘（本机读不返回，uvx 会静默卡死），"
              f"已改用 {fallback}")
    return env


class _StdioServer:
    """最小 stdio JSON-RPC 客户端（换行分隔）：握手 + 列工具 + 调一次工具。"""

    def __init__(self, argv: list[str], timeout: float, cwd: Path | None = None):
        creationflags = 0x08000000 if os.name == "nt" else 0  # CREATE_NO_WINDOW
        self.timeout = timeout
        self.proc = subprocess.Popen(
            argv,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            encoding="utf-8",
            errors="replace",
            bufsize=1,
            cwd=str(cwd) if cwd else None,
            env=_live_env(),
            creationflags=creationflags,
        )
        self._messages: queue.Queue = queue.Queue()
        self._stderr: list[str] = []
        self._next_id = 0
        threading.Thread(target=self._pump_stdout, daemon=True).start()
        threading.Thread(target=self._pump_stderr, daemon=True).start()

    def _pump_stdout(self) -> None:
        assert self.proc.stdout is not None
        for line in self.proc.stdout:
            line = line.strip()
            if not line:
                continue
            try:
                self._messages.put(json.loads(line))
            except json.JSONDecodeError:
                continue

    def _pump_stderr(self) -> None:
        assert self.proc.stderr is not None
        for line in self.proc.stderr:
            self._stderr.append(line.rstrip())

    @property
    def stderr_tail(self) -> str:
        return "\n".join(self._stderr[-20:])

    def _send(self, payload: dict) -> None:
        assert self.proc.stdin is not None
        self.proc.stdin.write(json.dumps(payload, ensure_ascii=False) + "\n")
        self.proc.stdin.flush()

    def notify(self, method: str) -> None:
        self._send({"jsonrpc": "2.0", "method": method})

    def request(self, method: str, params: dict) -> dict:
        self._next_id += 1
        rid = self._next_id
        self._send({"jsonrpc": "2.0", "id": rid, "method": method, "params": params})
        deadline = datetime.now() + timedelta(seconds=self.timeout)
        while datetime.now() < deadline:
            remaining = max(0.05, (deadline - datetime.now()).total_seconds())
            try:
                msg = self._messages.get(timeout=min(remaining, 0.25))
            except queue.Empty:
                if self.proc.poll() is not None:
                    raise RuntimeError(
                        f"进程提前退出（code={self.proc.returncode}）：{self.stderr_tail[-400:]}"
                    )
                continue
            if msg.get("id") == rid:
                if "error" in msg:
                    raise RuntimeError(f"JSON-RPC error: {msg['error']}")
                return msg
        raise TimeoutError(f"{method} 在 {self.timeout:.0f}s 内无响应")

    def close(self) -> None:
        try:
            if self.proc.stdin:
                self.proc.stdin.close()
        except OSError as exc:
            print(f"[mcp-honesty] 关闭子进程 stdin 失败: {exc}", file=sys.stderr)
        try:
            self.proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            self.proc.kill()
            try:
                self.proc.wait(timeout=5)
            except subprocess.TimeoutExpired as exc:
                print(f"[mcp-honesty] 子进程 kill 后仍未退出: {exc}", file=sys.stderr)


def probe_live(argv: list[str], timeout: float = 240.0, cwd: Path | None = None) -> dict:
    """真启动 server：握手 → 列工具 → 调第一个工具一次。"""
    server = None
    try:
        server = _StdioServer(argv, timeout=timeout, cwd=cwd)
        server.request("initialize", {
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": {"name": "marguerite-mcp-honesty", "version": "1"},
        })
        server.notify("notifications/initialized")
        listed = server.request("tools/list", {})
        tools = (listed.get("result") or {}).get("tools") or []
        call_ok: bool | None = None
        call_error = ""
        if tools:
            try:
                called = server.request("tools/call", {
                    "name": tools[0].get("name"),
                    "arguments": {},
                })
                result = called.get("result") or {}
                call_ok = not bool(result.get("isError"))
                if not call_ok:
                    texts = [c.get("text", "") for c in (result.get("content") or [])
                             if isinstance(c, dict)]
                    call_error = " ".join(texts)[:300]
            except (RuntimeError, TimeoutError) as exc:
                call_ok = False
                call_error = str(exc)[:300]
        return {"ok": True, "toolsCount": len(tools), "callOk": call_ok,
                "callError": call_error, "error": "", "timedOut": False}
    except TimeoutError as exc:
        return {"ok": False, "toolsCount": 0, "callOk": None,
                "error": str(exc), "timedOut": True}
    except Exception as exc:  # noqa: BLE001 - 任何启动失败都要变成证据，不许吞
        tail = server.stderr_tail if server is not None else ""
        return {"ok": False, "toolsCount": 0, "callOk": None,
                "error": f"{exc}" + (f" | stderr: {tail[-400:]}" if tail else ""),
                "timedOut": False}
    finally:
        if server is not None:
            server.close()


# ------------------------------------------------------------------------- 夹具自证

def _load_cases() -> list[dict]:
    path = FIXTURES / "cases.json"
    if not path.is_file():
        raise SystemExit(f"[FAIL] 夹具清单缺失：{path}")
    return json.loads(path.read_text(encoding="utf-8"))["cases"]


def _live_for(case: dict) -> dict | None:
    spec = case.get("live")
    if not spec:
        return None
    if spec.get("kind") == "fake_ready":
        return probe_live([sys.executable, str(FIXTURES / "fake_ready_server.py")],
                          timeout=30.0)
    if spec.get("kind") == "command":
        return probe_live(spec["argv"], timeout=float(spec.get("timeout", 240)))
    raise SystemExit(f"[FAIL] 未知 live 夹具类型：{spec.get('kind')}")


def run_cases(verbose: bool) -> bool:
    now = datetime.now(timezone.utc)
    pos_total = pos_hit = neg_total = neg_hit = 0
    ok_all = True
    for case in _load_cases():
        rec = json.loads((FIXTURES / case["evidence"]).read_text(encoding="utf-8"))
        # 夹具代表「刚刚采到的证据」：at 相对化，自证结论才与运行日期无关
        # （固定时间戳的夹具到期后会把正例判成 STALE_EVIDENCE —— 门禁自己
        #  会随时间变红）。陈旧性另设专门负例覆盖：该负例带 preserve_at 标记，
        #  保留原 at 以真实触发 STALE_EVIDENCE。
        if rec.get("at") and not case.get("preserve_at"):
            rec["at"] = now.isoformat()
        live = _live_for(case)
        verdict, codes, detail = classify(rec, now, live)
        expect = case["expect"]
        negative = expect["gate"] == "FAIL"
        if negative:
            neg_total += 1
        else:
            pos_total += 1
        ok_verdict = verdict == expect["verdict"]
        ok_all_codes = all(c in codes for c in expect.get("codes_all", []))
        ok_any_codes = (not expect.get("codes_any")) or any(
            c in codes for c in expect["codes_any"])
        # 正例必须一条 code 都没有；负例必须有 code —— 防止「负例靠空集合假红」。
        ok_shape = bool(codes) == negative
        ok = ok_verdict and ok_all_codes and ok_any_codes and ok_shape
        if verbose:
            actual = "RED" if codes else "GREEN"
            print(f"[CASE] {case['name']:<26} expected={expect['gate']:<4} "
                  f"actual={actual:<5} verdict={verdict:<12} "
                  f"codes={','.join(codes) or '-'} "
                  f"{'AS-EXPECTED' if ok else 'MISMATCH'}")
            print(f"       {detail}")
            if live is not None:
                print(f"       LIVE tools={live.get('toolsCount')} "
                      f"callOk={live.get('callOk')} "
                      f"error={(live.get('error') or live.get('callError') or '')[:120]}")
        if ok:
            if negative:
                neg_hit += 1
            else:
                pos_hit += 1
        else:
            ok_all = False
            print(f"[FAIL] 夹具 {case['name']} 判定不符：期望 verdict={expect['verdict']} "
                  f"codes={expect.get('codes_all') or expect.get('codes_any') or []}，"
                  f"实际 verdict={verdict} codes={codes}")
    summary = (f"POSITIVE_CASES={pos_total} PASS={pos_hit} "
               f"NEGATIVE_CASES={neg_total} RED={neg_hit}")
    if ok_all and pos_hit == pos_total and neg_hit == neg_total:
        print(summary)
        return True
    print(summary)
    print("[FAIL] 门禁自证未通过：正例未全绿或负例未全红")
    return False


def self_test() -> int:
    return 0 if run_cases(verbose=True) else 1


# ------------------------------------------------------------------------- 主流程

def load_records(evidence_dir: Path) -> list[tuple[str, dict]]:
    records: list[tuple[str, dict]] = []
    for path in sorted(evidence_dir.glob("*.json")):
        data = json.loads(path.read_text(encoding="utf-8"))
        for entry in (data if isinstance(data, list) else [data]):
            records.append((path.name, entry))
    return records


def run_repo_mode(evidence_dir: Path, live: bool) -> int:
    if not evidence_dir.is_dir():
        # 没有证据 ≠ 有谎言。但「一条都没验证」必须说出来，不许静默变绿：
        # 于是仍要跑一遍夹具自证，证明判据本身会咬人。
        print(f"[NOTE] 证据目录不存在（{evidence_dir}）：本次未验证任何真实 server，"
              f"只跑夹具自证。")
        if not run_cases(verbose=False):
            return 1
        print("check-mcp-honesty: PASS (0 servers, 0 evidence；判据已自证)")
        return 0

    records = load_records(evidence_dir)
    live_map: dict[str, dict] = {}
    if live:
        for _, rec in records:
            name = (rec.get("server") or "").strip()
            launch = rec.get("launch") or {}
            argv = [str(launch.get("command") or "")] + [
                str(a) for a in (launch.get("args") or [])]
            if not argv[0]:
                continue
            live_map[name] = probe_live(argv)

    findings: list[dict] = []
    for origin, rec in records:
        name = (rec.get("server") or Path(origin).stem).strip()
        verdict, codes, detail = classify(rec, datetime.now(timezone.utc), live_map.get(name))
        for code in codes:
            findings.append({"server": name, "code": code, "detail": detail,
                             "origin": origin})

    if findings:
        print(f"[FAIL] check-mcp-honesty: {len(findings)} 处声明与证据对不上")
        for item in findings:
            print(f"  - {item['server']}: {item['code']} —— {item['detail']}"
                  f"（证据 {item['origin']}）")
        return 1

    if not run_cases(verbose=False):
        print("[FAIL] check-mcp-honesty: 判据自证未通过（门禁自己不可信，读数不算数）")
        return 1
    print(f"check-mcp-honesty: PASS ({len(records)} servers, {len(records)} evidence)")
    return 0


def main(argv: list[str]) -> int:
    _reconfigure()
    parser = argparse.ArgumentParser(description="MCP 就绪声明门禁")
    parser.add_argument("--self-test", action="store_true")
    parser.add_argument("--live", action="store_true")
    parser.add_argument("--evidence-dir", default=str(DEFAULT_EVIDENCE_DIR))
    args = parser.parse_args(argv)
    if args.self_test:
        return self_test()
    return run_repo_mode(Path(args.evidence_dir), args.live)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
