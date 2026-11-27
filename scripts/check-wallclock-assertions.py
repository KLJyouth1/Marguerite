#!/usr/bin/env python3
"""墙钟断言门禁 —— 让「并发红是调度饿死」这类量具坏可机械判红。

背景（2026-11-09）：两次并发红（心跳、终端回显）最终都证明不是产品缺陷，而是
测试用墙钟（`Instant::now()` / `time.time()`）做断言，被 CI 调度饿死后超时。
这类测试在快机器上绿、在多任务时红，属于**量具坏**，不是被测对象坏。

判据：
  1. Rust：`#[cfg(test)] mod tests` 块内，`assert*!` 行引用墙钟 API（elapsed/as_millis/
     as_secs/Instant::now/duration）→ 违规，除非同一行或该测试模块里出现
     `WALLCLOCK-OK:<原因>` 标记，或模块内调用了 `tokio::time::pause()`。
  2. Rust 测试 helper（2026-11-09 补盲区）：测试块**直接或间接调用**的同文件私有 helper、
     以及测试块内任何代码，只要出现「超时调用 + 墙钟时长」组合
     （`recv_timeout` / `wait_timeout` / `timeout(` / `try_wait(` / `.elapsed()`
     配 `Duration::from_*` 或同文件里绑定的 Duration 常量名）→ 违规，同样受
     `WALLCLOCK-OK` / `pause()` 豁免。
     背景：`context::continuity::run_git()` 把 5s 超时藏在 helper 里，超时只返回 `None`，
     再被测试的 `.expect()` 引爆 —— 旧扫描面只认 `assert*!` 行，看不见这种形态，
     于是「墙钟饿死」会伪装成「夹具不稳」。
  3. Python：`tests/` 或 `test_*.py` / `*_test.py` 中 `assert` 行引用
     `time.time()` / `perf_counter()` / `monotonic()` / `elapsed` / `duration` → 违规，
     除非该文件有 `# WALLCLOCK-OK:<原因>`。
  4. 仪器自检：发现的目标文件数必须等于成功解码的文件数，否则判红 ——
     「扫不到却绿」与「扫全了才绿」不是一回事。

基线棘轮：已知违规登记在 `scripts/wallclock-baseline.json`（按文件计数，只许减不许增）。
`--bootstrap-baseline` 仅在基线文件**不存在**时可用；存在时拒绝执行，防止为变绿重写基线。
"""
from __future__ import annotations

import json
import re
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BASELINE = ROOT / "scripts" / "wallclock-baseline.json"

RUST_SUFFIX = ".rs"
RUST_DIRS = ("core", "tui", "gui/src-tauri")
PY_DIRS = ("pyengine", "server", "workbench")

MARKER = "WALLCLOCK-OK"
# `assert*!` 的**起始行**。判据不能停在「同一行必须出现 elapsed/as_millis」——
# rustfmt 会把长断言的比较式折到下一行：
#     assert!(
#         t0.elapsed().as_millis() < 200,
#         "……实际 {}ms",
#     );
# 旧的正则（`assert!(.*elapsed`）只认同行，于是这种最常见、也最危险的写法
# （毫秒阈值写进断言消息）正好落在扫描盲区里 —— 2026-11-10 由 T01 暴露。
RUST_ASSERT_START = re.compile(r"\bassert(?:_eq|_ne)?!\s*\(")
# 断言调用体（可能跨多行）里出现任一墙钟**读数**即算「拿墙钟当判据」：
# `elapsed()` / `as_millis` / `duration_since`（Instant 差值），以及 `Instant::now()`
# 参与差值或比较的写法（`now() - t0`、`now() < deadline`）。
# 不认 `as_secs()` 与裸 `Instant::now()`：
#   · `assert_eq!(call.timeout.as_secs(), 10)` 断言配置超时值，不是墙钟；
#   · `get_at(Instant::now(), Duration::from_secs(60))` 只是拿当前时刻当入参，
#     结果与时间无关，不是延迟断言（`core/src/gateway/mcp.rs` 实测过这种假阳性）。
WALLCLOCK_TOKEN = re.compile(
    r"elapsed\(|as_millis\(|duration_since\("
    r"|Instant::now\(\)\s*[-<>]|[<>]=?\s*(?:tokio::time::|std::time::)?Instant::now\(\)"
)
PY_ASSERT = re.compile(r"\bassert\b.*(?:time\.time\(|perf_counter\(|monotonic\(|elapsed|duration)")
PAUSE = "tokio::time::pause()"

# —— 测试 helper 里的「墙钟超时」盲区（判据 2）——
# 只看**把超时吞成值**的截止 API：`recv_timeout` / `wait_timeout` / `send_timeout` / `try_wait`
# 的到期结果常被 `.ok()`、`unwrap_or_default()`、`is_ok()`、`_ => None` 抹平成
# 「没结果」或「失败」，于是调用方的 `.expect("必须成功")` 只能报一句无信息量的 panic。
# `tokio::time::timeout(..).await` 故意不在列：它的 `Err` 携带可读的 Elapsed，
# 失败原因在日志里可见（本判据针对的是「不可见」，不是「用了时间」）。
RUST_TIMEOUT_CALL = re.compile(
    r"\b(?:recv_timeout|recv_deadline|wait_timeout|send_timeout|try_wait)\s*\("
)
# 把「超时」与「真失败」抹成同一个值的地方。
RUST_SWALLOW = re.compile(
    r"\.ok\(\)|unwrap_or_default|unwrap_or\(|is_ok\(\)|is_some\(\)|is_none\(\)"
    r"|Err\(_\)|=> None\b|=> false\b"
)
# 墙钟时长字面量。
RUST_DURATION = re.compile(r"(?:std::time::)?Duration::from_(?:secs|millis|micros|nanos|secs_f64|millis_f64)\s*\(")
# 同文件里把名字绑到墙钟时长（`const GIT_TIMEOUT: Duration = Duration::from_secs(5)` / `let d = ...`）。
RUST_DUR_BINDING = re.compile(
    r"\b(?:let|const)\s+(?:mut\s+)?([A-Za-z_][A-Za-z0-9_]*)\s*(?::\s*[^=;]+)?=\s*"
    r"(?:std::time::)?Duration::from_"
)
RUST_FN_DEF = re.compile(r"^(\s*)(pub(?:\([^)]*\))?\s+|)(?:async\s+)?fn\s+([A-Za-z_][A-Za-z0-9_]*)")
RUST_CALL = re.compile(r"\b([a-z_][A-Za-z0-9_]*)\s*\(")


def _reconfigure() -> None:
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            stream.reconfigure(encoding="utf-8", errors="replace")


def _strip_inline_code(line: str) -> str:
    return re.sub(r"`[^`]*`", "", line)


def _strip_rust_strings(seg: str) -> str:
    """剥掉双引号字符串字面量，避免断言消息里的 `(` / `)` 把括号配平算歪。"""
    return re.sub(r'"(?:\\.|[^"\\])*"', '""', seg)


def _assert_span(lines: list[str], start: int, col: int) -> tuple[bool, int | None, str]:
    """从 `assert*!(` 的 `(` 起按括号配平取整个调用体（可跨行）。

    返回 `(体内是否出现墙钟信号, 墙钟所在行 0-based 或 None, 该行原文)`。
    判据 1 的关键：**命中以「调用体」为单位，而不是「单行」**，因此
    `assert!(\n    t0.elapsed().as_millis() < 200,\n    "……{}ms",\n);`
    这种 rustfmt 折行写法也能被抓住。信号只在代码里认（先剥字符串），
    避免断言消息里出现 “elapsed/毫秒” 字样造成误报。
    """
    depth = 0
    wall_idx: int | None = None
    wall_text = ""
    opened = False
    limit = min(start + 60, len(lines))
    for j in range(start, limit):
        seg = lines[j][col:] if j == start else lines[j]
        if wall_idx is None:
            probe = _strip_rust_strings(_strip_inline_code(seg))
            if WALLCLOCK_TOKEN.search(probe):
                wall_idx = j
                wall_text = lines[j].strip()
        for ch in _strip_rust_strings(seg):
            if ch == "(":
                depth += 1
                opened = True
            elif ch == ")":
                depth -= 1
        if opened and depth <= 0:
            break
    return (wall_idx is not None), wall_idx, wall_text


def _iter_files() -> list[Path]:
    out: list[Path] = []
    for top in RUST_DIRS:
        base = ROOT / top
        if base.is_dir():
            out.extend(p for p in base.rglob(f"*{RUST_SUFFIX}") if p.is_file())
    for top in PY_DIRS:
        base = ROOT / top
        if base.is_dir():
            out.extend(
                p for p in base.rglob("*.py")
                if p.is_file() and (p.name.startswith("test_") or p.name.endswith("_test.py") or "tests" in p.parts)
            )
    return sorted(set(out))


def _rust_test_blocks(text: str) -> list[tuple[int, int]]:
    """返回 `#[cfg(test)]` 模块的行区间（含端点，0-based）。"""
    lines = text.splitlines()
    blocks: list[tuple[int, int]] = []
    for idx, line in enumerate(lines):
        if "#[cfg(test)]" not in line:
            continue
        start = None
        depth = 0
        opened = False
        for j in range(idx, min(idx + 4, len(lines))):
            if "mod " in lines[j] and "{" in lines[j]:
                start = idx
                opened = True
                depth = lines[j].count("{") - lines[j].count("}")
                break
        if not opened or start is None:
            continue
        end = len(lines) - 1
        for k in range(start + 1, len(lines)):
            depth += lines[k].count("{") - lines[k].count("}")
            if depth <= 0:
                end = k
                break
        blocks.append((start, end))
    return blocks


def _fn_body_end(lines: list[str], start: int) -> int:
    """从 `fn` 声明行开始，按花括号配平找函数体结束行（0-based，含端点）。"""
    depth = 0
    opened = False
    for k in range(start, len(lines)):
        depth += lines[k].count("{") - lines[k].count("}")
        if "{" in lines[k]:
            opened = True
        if opened and depth <= 0:
            return k
    return len(lines) - 1


def _rust_test_helpers(lines: list[str], test_blocks: list[tuple[int, int]]) -> list[tuple[int, int]]:
    """返回测试代码**直接或间接调用**的同文件私有 helper 的函数体区间（0-based，含端点）。

    只认私有（非 `pub`）且不在测试块内的 `fn`；按名字做调用图闭包，一跳不够
    （`temp_repo` → `run_git` 就是两跳）。
    """
    def in_tests(idx: int) -> bool:
        return any(s <= idx <= e for s, e in test_blocks)

    fns: dict[str, tuple[int, int, bool]] = {}
    for idx, line in enumerate(lines):
        m = RUST_FN_DEF.match(line)
        if not m or in_tests(idx):
            continue
        name, is_pub = m.group(3), bool(m.group(2).strip())
        fns[name] = (idx, _fn_body_end(lines, idx), is_pub)

    called: set[str] = set()
    for s, e in test_blocks:
        for line in lines[s:e + 1]:
            called.update(RUST_CALL.findall(line))

    # 一跳 + 传递闭包：`temp_repo` → `run_git` 这种两跳也要覆盖。
    reachable: list[str] = [n for n in sorted(called) if n in fns and not fns[n][2]]
    seen = set(reachable)
    changed = True
    while changed:
        changed = False
        for name in list(reachable):
            s, e, _ = fns[name]
            for line in lines[s:e + 1]:
                for callee in RUST_CALL.findall(line):
                    if callee in fns and not fns[callee][2] and callee not in seen:
                        seen.add(callee)
                        reachable.append(callee)
                        changed = True

    # 生产路径也在调用的 helper 不算「测试仪器」：它们里面的超时是产品语义
    # （网关请求超时、sidecar 启动超时），不是测试拿墙钟当判据。
    # 注意要把「测试可达函数体内」的调用排除在外，否则两跳链会被自己误杀。
    bodies = [(fns[n][0], fns[n][1]) for n in reachable]
    prod_called: set[str] = set()
    for idx, line in enumerate(lines):
        if in_tests(idx) or any(s <= idx <= e for s, e in bodies):
            continue
        prod_called.update(RUST_CALL.findall(line))
    return [(fns[n][0], fns[n][1]) for n in reachable if n not in prod_called]


def _rust_duration_names(lines: list[str]) -> set[str]:
    """同文件里绑定到 `Duration::from_*` 的常量/变量名。"""
    return {m for line in lines for m in RUST_DUR_BINDING.findall(line)}


def _timeout_hit(lines: list[str], idx: int, dur_names: set[str]) -> bool:
    """判据 2 的单行判据：这一行在拿墙钟时长做截止等待，**且到期结果被抹平**。

    只看这一行 + 紧随的 2 行（rustfmt 常把 `.expect(...)` 折到下一行）：
    只要窗口里出现 `expect` / `panic!` / `unwrap_or_else`，失败原因就是可读的，不算违规。
    """
    head = lines[idx].split("//", 1)[0]
    if not RUST_TIMEOUT_CALL.search(head):
        return False
    if not (
        RUST_DURATION.search(head)
        or any(re.search(rf"\b{re.escape(n)}\b", head) for n in dur_names)
    ):
        return False
    window = "\n".join(s.split("//", 1)[0] for s in lines[idx:idx + 3])
    if re.search(r"\.expect\(|panic!|unwrap_or_else", window):
        return False
    return bool(RUST_SWALLOW.search(window))


def scan_file(path: Path) -> list[tuple[int, str]]:
    """返回 [(行号, 行文本)]。"""
    try:
        text = path.read_text(encoding="utf-8-sig", errors="strict")
    except (UnicodeDecodeError, OSError) as exc:
        raise RuntimeError(f"无法解码 {path}: {exc}") from exc
    lines = text.splitlines()
    hits: list[tuple[int, str]] = []
    if path.suffix == RUST_SUFFIX:
        blocks = _rust_test_blocks(text)
        dur_names = _rust_duration_names(lines)
        ranges = list(blocks) + _rust_test_helpers(lines, blocks)
        seen: set[int] = set()
        for start, end in ranges:
            segment = lines[start:end + 1]
            if any(MARKER in s for s in segment) or any(PAUSE in s for s in segment):
                continue
            for idx in range(start, end + 1):
                first = _strip_inline_code(lines[idx])
                if MARKER in lines[idx]:
                    continue
                # 判据 1：按整个 assert 调用体判定（可跨行），命中记在墙钟出现的行上。
                for m in RUST_ASSERT_START.finditer(first):
                    has_wall, wall_idx, wall_text = _assert_span(lines, idx, m.end() - 1)
                    if has_wall and wall_idx is not None and (wall_idx + 1) not in seen:
                        seen.add(wall_idx + 1)
                        hits.append((wall_idx + 1, wall_text))
                # 判据 2：只在「到期结果被抹平且没有可读报错」时点名（见 `_timeout_hit`）。
                if (idx + 1) not in seen and _timeout_hit(lines, idx, dur_names):
                    seen.add(idx + 1)
                    hits.append((idx + 1, lines[idx].strip()))
        hits.sort()
        return hits
    if any(MARKER in s for s in lines):
        return []
    for idx, line in enumerate(lines):
        if PY_ASSERT.search(_strip_inline_code(line)):
            hits.append((idx + 1, line.strip()))
    return hits


def collect() -> tuple[dict[str, list[tuple[int, str]]], int, int]:
    files = _iter_files()
    found: dict[str, list[tuple[int, str]]] = {}
    decoded = 0
    for path in files:
        rel = path.relative_to(ROOT).as_posix()
        try:
            hits = scan_file(path)
        except RuntimeError as exc:
            print(f"[FAIL] {exc}")
            continue
        decoded += 1
        if hits:
            found[rel] = hits
    return found, decoded, len(files)


def load_baseline(path: Path | None = None) -> dict:
    target = path or BASELINE
    if not target.is_file():
        return {}
    data = json.loads(target.read_text(encoding="utf-8-sig"))
    if not isinstance(data, dict) or not isinstance(data.get("files"), dict):
        raise SystemExit("[FAIL] wallclock-baseline.json 结构损坏：需要 {files: {path: count}}")
    return data["files"]


def load_stock(path: Path | None = None) -> list[dict]:
    """读取 stock 数组：已登记、但仍未处置的真墙钟断言（每次运行都要显式告警）。"""
    target = path or BASELINE
    if not target.is_file():
        return []
    data = json.loads(target.read_text(encoding="utf-8-sig"))
    stock = data.get("stock", [])
    return stock if isinstance(stock, list) else []


def write_baseline(found: dict[str, list[tuple[int, str]]]) -> None:
    if BASELINE.exists():
        print("[FAIL] 基线已存在，拒绝重写。要收紧只能逐个修掉违规后手工下调计数。")
        raise SystemExit(2)
    payload = {
        "_policy": "墙钟断言基线：按文件记录当前违规条数，只许减不许增。墙钟断言属量具坏，"
                   "修复方向是改用 tokio::time::pause() 或注入时钟，不得为变绿删断言或重写本文件。",
        "generated": "2026-11-09",
        "files": {path: len(hits) for path, hits in sorted(found.items())},
    }
    BASELINE.write_text(json.dumps(payload, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(f"[PASS] 基线已写入 {BASELINE.relative_to(ROOT).as_posix()}（{len(payload['files'])} 个文件）")


def self_test() -> int:
    checks: list[tuple[str, bool]] = []
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        (root / "a.rs").write_text(
            "#[cfg(test)]\nmod tests {\n    #[test]\n    fn t() {\n"
            "        assert!(start.elapsed().as_millis() < 50);\n    }\n}\n",
            encoding="utf-8",
        )
        (root / "b.rs").write_text(
            "#[cfg(test)]\nmod tests {\n    #[test]\n    fn t() {\n"
            "        tokio::time::pause();\n        assert!(start.elapsed() < d);\n    }\n}\n",
            encoding="utf-8",
        )
        (root / "c.rs").write_text("fn prod() { assert!(x.elapsed() < d); }\n", encoding="utf-8")
        globals()["ROOT"] = root
        checks.append(("墙钟断言被识别", len(scan_file(root / "a.rs")) == 1))
        checks.append(("pause() 放行", scan_file(root / "b.rs") == []))
        checks.append(("非测试代码不误报", scan_file(root / "c.rs") == []))

        # 跨行 assert（T01 形状）：判据必须以「调用体」为单位，不能只看同一行。
        (root / "a2.rs").write_text(
            "#[cfg(test)]\nmod tests {\n    #[tokio::test]\n    async fn t() {\n"
            "        let t0 = std::time::Instant::now();\n"
            "        assert!(\n            t0.elapsed().as_millis() < 200,\n"
            "            \"延迟应 <200ms，实际 {}ms\",\n            t0.elapsed().as_millis()\n"
            "        );\n    }\n}\n",
            encoding="utf-8",
        )
        checks.append(("跨行 assert 墙钟断言被识别（T01 形状）", len(scan_file(root / "a2.rs")) == 1))

        # T01 的修法：timeout 只做防挂死守卫，断言改成功能不变量 → 不误报。
        (root / "b2.rs").write_text(
            "#[cfg(test)]\nmod tests {\n    #[tokio::test]\n    async fn t() {\n"
            "        let env = tokio::time::timeout(\n"
            "            std::time::Duration::from_millis(500), rx.recv())\n"
            "            .await.expect(\"应收到事件\");\n"
            "        assert_eq!(env.payload[\"plan_run\"][\"status\"].as_str(), Some(\"running\"));\n"
            "    }\n}\n",
            encoding="utf-8",
        )
        checks.append(("防挂死 timeout + 功能断言不误报", scan_file(root / "b2.rs") == []))

        # `Instant::now()` 只在参与差值/比较时才算墙钟判据；当入参不算（mcp.rs 假阳性）。
        (root / "c2.rs").write_text(
            "#[cfg(test)]\nmod tests {\n    #[test]\n    fn t() {\n"
            "        assert!(cache.get_at(Instant::now(), Duration::from_secs(60)).is_none());\n"
            "    }\n}\n",
            encoding="utf-8",
        )
        checks.append(("Instant::now() 当入参不误报", scan_file(root / "c2.rs") == []))
        (root / "d2.rs").write_text(
            "#[cfg(test)]\nmod tests {\n    #[test]\n    fn t() {\n"
            "        assert!(Instant::now() < deadline, \"轮询超时\");\n    }\n}\n",
            encoding="utf-8",
        )
        checks.append(("Instant::now() 比较式被识别", len(scan_file(root / "d2.rs")) == 1))
        (root / "test_x.py").write_text(
            "def test_a():\n    assert time.time() - t0 < 1.0\n", encoding="utf-8"
        )
        checks.append(("Python 墙钟断言被识别", len(scan_file(root / "test_x.py")) == 1))
        (root / "test_y.py").write_text(
            "# WALLCLOCK-OK: 真实超时用例\ndef test_a():\n    assert time.time() - t0 < 1.0\n",
            encoding="utf-8",
        )
        checks.append(("WALLCLOCK-OK 放行", scan_file(root / "test_y.py") == []))

        # —— 判据 2：helper 里的「墙钟超时被吞成值」（2026-11-09 补盲区）——
        # 注入 A：测试块内联超时 + `.ok()` 抹平 → 必须点名。
        (root / "d.rs").write_text(
            "#[cfg(test)]\nmod tests {\n    #[test]\n    fn t() {\n"
            "        let v = rx.recv_timeout(std::time::Duration::from_secs(5)).ok();\n"
            "    }\n}\n",
            encoding="utf-8",
        )
        checks.append(("helper 内联超时被识别", len(scan_file(root / "d.rs")) == 1))

        # 注入 B：两跳私有 helper（test → temp_repo → run_git）+ 具名 Duration 常量，
        # 到期被 `Err(_) => None` 抹平 → 必须点名（这正是修前 run_git 的形状）。
        (root / "e.rs").write_text(
            "const GIT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);\n\n"
            "fn temp_repo() -> bool {\n    run_git()\n}\n\n"
            "fn run_git() -> Option<i32> {\n    let (tx, rx) = ch();\n"
            "    match rx.recv_timeout(GIT_TIMEOUT) {\n        Ok(v) => Some(v),\n"
            "        Ok(Err(_)) | Err(_) => None,\n    }\n}\n\n"
            "#[cfg(test)]\nmod tests {\n    #[test]\n    fn t() {\n        assert!(temp_repo());\n"
            "    }\n}\n",
            encoding="utf-8",
        )
        checks.append(("两跳 helper + 具名 Duration 被识别", len(scan_file(root / "e.rs")) == 1))

        # 反例 C：同样的 helper，若失败时 `.expect(...)` 带原因 → 放行（报错可读）。
        (root / "g.rs").write_text(
            "#[cfg(test)]\nmod tests {\n    fn wait() -> i32 {\n"
            "        rx.recv_timeout(std::time::Duration::from_secs(5))\n"
            "            .expect(\"mock 监听器未在 5s 内就绪\")\n    }\n"
            "    #[test]\n    fn t() {\n        assert!(wait() > 0);\n    }\n}\n",
            encoding="utf-8",
        )
        checks.append(("可读报错放行", scan_file(root / "g.rs") == []))
        # 反例 D：同样的 helper 但没人从测试里调 → 不是测试仪器，放行。
        (root / "f.rs").write_text(
            "fn warmup() -> bool {\n    let v = rx.recv_timeout(std::time::Duration::from_secs(5)).ok();\n"
            "    v.is_some()\n}\n\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn t() {\n"
            "        assert!(1 + 1 == 2);\n    }\n}\n",
            encoding="utf-8",
        )
        checks.append(("非测试可达 helper 不误报", scan_file(root / "f.rs") == []))
    ok = all(passed for _, passed in checks)
    for name, passed in checks:
        print(f"[{'PASS' if passed else 'FAIL'}] self-test: {name}")
    print(f"SELF_TEST={'PASS' if ok else 'FAIL'}")
    return 0 if ok else 1


def main(argv: list[str]) -> int:
    _reconfigure()
    if "--self-test" in argv:
        return self_test()
    baseline_path = BASELINE
    if "--baseline" in argv:
        i = argv.index("--baseline")
        if i + 1 >= len(argv):
            print("[FAIL] --baseline 需要一个路径参数")
            return 2
        baseline_path = Path(argv[i + 1])
    found, decoded, discovered = collect()
    print(f"SCANNED_FILES={decoded} TOTAL_FILES={discovered}")
    total_hits = sum(len(v) for v in found.values())
    if decoded < discovered:
        print(f"[FAIL] 仪器自检：{discovered - decoded} 个目标文件未被扫描（扫不到不算通过）")
        return 1
    if "--bootstrap-baseline" in argv:
        write_baseline(found)
        return 0
    try:
        baseline = load_baseline(baseline_path)
    except SystemExit:
        raise
    # 棘轮之外必须「让沉默变响」：stock 是已登记但尚未处置的真墙钟断言，
    # 每次运行都打印一行 [STOCK]，避免「塞进基线 = 消失」。
    stock = load_stock(baseline_path)
    if stock:
        alive, stale = [], []
        for item in stock:
            p = item.get("path", "")
            ln = int(item.get("line", 0) or 0)
            tx = item.get("text", "")
            hits_for = found.get(p, [])
            hit = next((h for h in hits_for if h[0] == ln), None)
            if hit is None and tx:
                hit = next((h for h in hits_for if h[1] == tx), None)
            if hit is not None:
                alive.append(f"{p}:{hit[0]}")
            else:
                stale.append(f"{p}:{ln}")
        print(f"[STOCK] {len(alive)} 处真墙钟断言未处置（已登记为存量，不计入通过）：" + ", ".join(alive))
        if stale:
            print(f"[STOCK-STALE] {len(stale)} 条存量已消失，请从 wallclock-baseline.json 的 stock 删除：" + ", ".join(stale))
    violations: list[str] = []
    for path, hits in sorted(found.items()):
        allowed = int(baseline.get(path, 0))
        if len(hits) > allowed:
            violations.append(f"{path}: {len(hits)} 处（基线 {allowed}）")
            for lineno, text in hits[:5]:
                violations.append(f"    L{lineno}: {text}")
    if violations:
        print("[FAIL] 墙钟断言新增（量具坏，不是产品缺陷）：")
        for line in violations:
            print(f"  {line}")
        print("修复方向：tokio::time::pause() / 注入时钟 / 用事件等待替代 sleep；")
        print("不得为变绿删断言、放宽阈值或重写 scripts/wallclock-baseline.json。")
        return 1
    print(f"[PASS] 墙钟断言：{total_hits} 处已登记，无新增（基线 {len(baseline)} 个文件）")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
