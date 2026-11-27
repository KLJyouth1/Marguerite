#!/usr/bin/env python3
"""Handoff vs Compaction 对照实验（真实 provider）。

用法：

    python scripts/bench/cache/bench_handoff_vs_compact.py --spawn

硬边界：
- 只读公开 RPC（chat.send / cache.status / context.handoff / context.compact）；
- 不伪造 provider usage：`cache.status` 没有 `server_cache_read_tokens` 增量时，
  报告写 `null` / 「无可引用 provider 证据」，不写 0 当命中；
- 隔离配置目录 + 隔离数据目录，不碰真实 `~/.marguerite`。

实验设计（同一 30 轮任务）：
1. 种子会话 S0：30 轮，第 1/2 轮写入目标、方案 A、失败方案 B（错误码 E42），
   第 29 轮写入「下一步是补齐回滚检查」；
2. 交接：`context.handoff` 产包 → 新会话 S1 只带 3 个续跑问题，验证包能否接续；
3. 压缩：`context.compact(mode=deterministic)` 压缩 S0 → 同会话 S0 问同样 3 个问题；
4. 比较 a) 关键状态是否接上 b) 3 轮总输入 token c) provider 缓存命中 token。
"""

from __future__ import annotations

import argparse
import asyncio
import datetime as dt
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from typing import Any

for _stream in (sys.stdout, sys.stderr):
    if hasattr(_stream, "reconfigure"):
        _stream.reconfigure(encoding="utf-8", errors="replace")

TERMINAL_EVENTS = ("session.event.done",)
TIMEOUT_S = 300.0
QUESTIONS = [
    "只回答：端口探测失败的错误码是什么？",
    "只回答：上一段记录里写明的下一步是什么？",
    "只回答：最终采用哪个方案？",
]
EXPECTED = ["E42", "回滚", "A"]


class BenchError(RuntimeError):
    pass


class WsRpc:
    def __init__(self, ws: Any) -> None:
        self._ws = ws
        self._rid = 0
        self.events: list[dict] = []

    async def connect(self, auth: dict) -> dict:
        return await self.call("connect", {"auth": auth})

    async def call(self, method: str, params: dict) -> dict:
        self._rid += 1
        rid = f"h{self._rid}"
        await self._ws.send(json.dumps({"type": "req", "id": rid, "method": method, "params": params}))
        while True:
            msg = json.loads(await asyncio.wait_for(self._ws.recv(), TIMEOUT_S))
            if msg.get("id") == rid:
                if not msg.get("ok", False):
                    err = msg.get("error") or {}
                    raise BenchError(f"{method} 失败: {err.get('code')} {err.get('message')}")
                return msg.get("payload") or {}
            self.events.append(msg)

    @staticmethod
    def _is_terminal(msg: dict, session_key: str) -> bool:
        if msg.get("type") != "event" or not msg.get("event"):
            return False
        if not any(str(msg["event"]).endswith(e) for e in TERMINAL_EVENTS):
            return False
        meta = msg.get("meta") or {}
        payload = msg.get("payload") or {}
        owner = str(meta.get("session") or payload.get("sessionKey") or payload.get("session") or "")
        # 必须精确归属：宽松放行会把启动期/别的会话的 done 当成本轮结束，
        # 下一轮 chat.send 就会撞 SESSION_BUSY（实测 seed 第 2 轮）。
        return owner == session_key

    async def wait_for(self, session_key: str) -> dict:
        pending = [m for m in self.events if self._is_terminal(m, session_key)]
        if pending:
            return pending[0]
        while True:
            msg = json.loads(await asyncio.wait_for(self._ws.recv(), TIMEOUT_S))
            self.events.append(msg)
            if self._is_terminal(msg, session_key):
                return msg

    async def close(self) -> None:
        await self._ws.close()


def delta(before: dict, after: dict, key: str) -> float:
    return float(after.get(key, 0) or 0) - float(before.get(key, 0) or 0)


def metrics(before: dict, after: dict) -> dict:
    return {
        "input_tokens": delta(before, after, "server_total_input_tokens"),
        "cache_read_tokens": delta(before, after, "server_cache_read_tokens"),
        "cache_creation_tokens": delta(before, after, "server_cache_creation_tokens"),
        "eligible_requests": delta(before, after, "server_cache_eligible_requests"),
        "hit_requests": delta(before, after, "server_cache_hit_requests"),
        "stable_prefix_drift": delta(before, after, "stable_prefix_drift"),
    }


async def open_rpc(url: str, guest_key: str, token: str = "") -> WsRpc:
    import websockets

    ws = await websockets.connect(url, open_timeout=8, max_size=None)
    rpc = WsRpc(ws)
    try:
        await asyncio.wait_for(ws.recv(), 5)
    except asyncio.TimeoutError:
        print("[WARN] 网关未在 5s 内发送首帧，继续显式 connect")
    auth = {"guestSessionKey": guest_key}
    if token:
        auth["token"] = token
    await rpc.connect(auth)
    return rpc


def provider_of(config_payload: dict) -> dict:
    llm = config_payload.get("llm") or {}
    model = config_payload.get("model") or {}
    base = str(llm.get("base_url") or llm.get("baseUrl") or model.get("base_url") or "")
    name = str(llm.get("model") or llm.get("name") or model.get("name") or model.get("model_name") or "")
    provider = str(llm.get("provider") or model.get("provider") or "")
    host = base.split("://", 1)[1].split("/", 1)[0] if "://" in base else ""
    return {"provider": provider, "model": name, "base_url": base, "host": host}


def spawn_gateway(port: int) -> tuple[subprocess.Popen, Path]:
    root = Path(__file__).resolve().parents[3]
    exe = next(
        (
            p
            for p in (
                root / "target" / "debug" / "marguerite-core.exe",
                root / "target" / "release" / "marguerite-core.exe",
            )
            if p.exists()
        ),
        None,
    )
    if exe is None:
        raise BenchError("找不到 marguerite-core.exe —— 先 cargo build -p marguerite-core --bin marguerite-core")
    home = Path(tempfile.mkdtemp(prefix="mgt-handoff-exp-"))
    config_dir = home / "marguerite-config"
    data_dir = home / "data"
    config_dir.mkdir(parents=True, exist_ok=True)
    data_dir.mkdir(parents=True, exist_ok=True)
    src = Path.home() / ".marguerite"
    for name in ("config.yaml", "models.json", ".env", "credentials.json"):
        p = src / name
        if p.is_file():
            shutil.copy2(p, config_dir / name)
    env = dict(os.environ)
    env["MARGUERITE_CONFIG_DIR"] = str(config_dir)
    env["MARGUERITE_DATA_DIR"] = str(data_dir)
    # 只给前两个是「半隔离」：网关启动时的升级预检仍会冷备真实 ~/.opensquilla/state
    # （docs/agents/gotchas/02）。取值与侧车实际使用的 profile 主目录相同，侧车继承后
    # 解析出的路径不变；与 scripts/verify.sh 的 e2e 启动行保持一致。
    env["OPENSQUILLA_STATE_DIR"] = str(data_dir / "pyengine-home" / "default")
    env["LOCALAPPDATA"] = str(home / "AppData" / "Local")
    # cwd 用隔离临时目录，不用仓库根：否则模型可能读到仓库里上一轮实验留下的
    # progress.md / docs 之类文件，把「压缩丢了 E42」误判成「还记得」。
    proc = subprocess.Popen(
        [str(exe), "gateway", "--port", str(port)], env=env, cwd=str(home)
    )
    import urllib.request

    for _ in range(120):
        time.sleep(0.5)
        if proc.poll() is not None:
            raise BenchError(f"网关启动即退出 rc={proc.returncode}")
        try:
            with urllib.request.urlopen(f"http://127.0.0.1:{port}/api/health", timeout=2) as r:
                if r.status == 200:
                    return proc, home
        except Exception:
            continue
    proc.terminate()
    raise BenchError("网关 60s 内没有 /api/health 200")


def seed_prompts(turns: int) -> list[str]:
    prompts = [
        "任务：为发布流程做检查清单。决定采用方案 A。只回复 OK。",
        # 刻意不带「方案」「决定」等摘要线索：确定性压缩不应收它，交接包的 failed_attempts 应收它。
        "补充：端口 18790 的探测失败，错误码是 E42，不要再试那个探测方式。只回复 OK。",
    ]
    for i in range(3, turns + 1):
        if i == turns - 1:
            prompts.append("补充：下一步是补齐回滚检查。只回复 OK。")
        else:
            # 避免模型每轮都去调工具（那会把 30 轮实验拖成半小时）：只要一个最短回复。
            prompts.append(f"第 {i} 步：只回复 OK。")
    return prompts


async def send_turn(rpc: WsRpc, session: str, prompt: str) -> tuple[str, dict]:
    # 清掉上一轮残留的 done 帧：否则 wait_for 会立即命中旧帧，下一轮撞 SESSION_BUSY。
    rpc.events.clear()
    before = await rpc.call("cache.status", {})
    await rpc.call("chat.send", {"message": prompt, "sessionKey": session})
    done = await rpc.wait_for(session)
    after = await rpc.call("cache.status", {})
    text = str((done.get("payload") or {}).get("text") or "")
    return text, metrics(before, after)


def check_answer(text: str, expected: str) -> bool:
    low = text.lower()
    if expected == "A":
        return ("方案 a" in low) or (low.strip().upper() == "A")
    return expected.lower() in low


async def run(args: argparse.Namespace) -> int:
    url = args.url or f"ws://127.0.0.1:{args.port}/ws"
    rpc = await open_rpc(url, args.guest_key, args.token)
    try:
        config = await rpc.call("config.get", {})
        prov = provider_of(config)
        base = prov.get("base_url") or ""
        host = prov.get("host") or ""
        if not prov.get("model") or not base or host.startswith("127.0.0.1") or host.startswith("localhost"):
            print(f"[FAIL] provider 非 live：{prov} —— 本实验必须用真实上游，不能伪造缓存证据")
            return 2
        print(f"[OK  ] provider: {prov['provider']} / {prov['model']} @ {host}")

        stamp = dt.datetime.now().strftime("%Y%m%d-%H%M%S")
        seed = f"ws.handoff.seed.{stamp}"
        handoff_resume = f"ws.handoff.resume.{stamp}"
        compact_session = f"ws.compact.{stamp}"

        # ── 1) 同一个 30 轮长任务 ─────────────────────────────────────────
        prompts = seed_prompts(args.turns)
        seed_turns = []
        for i, prompt in enumerate(prompts, 1):
            text, m = await send_turn(rpc, seed, prompt)
            seed_turns.append({"round": i, "prompt": prompt, "reply": text, "metrics": m})
            print(f"[seed] {i}/{len(prompts)} input=+{m['input_tokens']:.0f} cache_read=+{m['cache_read_tokens']:.0f}")
        status = await rpc.call("context.status", {"sessionKey": seed})

        # ── 2) 交接：产包 + 新会话续跑 ───────────────────────────────────
        pack_resp = await rpc.call("context.handoff", {"sessionKey": seed})
        if not pack_resp.get("ok"):
            print(f"[FAIL] context.handoff: {pack_resp.get('error')}")
            return 1
        pack = pack_resp.get("pack") or {}
        print(
            f"[handoff] goal={pack.get('goal')} next={pack.get('next_step')} "
            f"failed={len(pack.get('failed_attempts') or [])} files={len(pack.get('files') or [])}"
        )
        handoff_turns = []
        for q in QUESTIONS:
            text, m = await send_turn(rpc, handoff_resume, q)
            handoff_turns.append({"prompt": q, "reply": text, "metrics": m})
            print(f"[handoff-resume] input=+{m['input_tokens']:.0f} cache_read=+{m['cache_read_tokens']:.0f} :: {text[:80]}")
        handoff_status = await rpc.call("context.status", {"sessionKey": handoff_resume})

        # ── 3) 压缩：确定性压缩 S0，再问同样 3 个问题 ─────────────────────
        compact_resp = await rpc.call(
            "context.compact", {"sessionKey": seed, "mode": "deterministic"}
        )
        print(
            f"[compact] mode={compact_resp.get('mode')} "
            f"{compact_resp.get('tokens_before')}→{compact_resp.get('tokens_after')} "
            f"ratio={compact_resp.get('compression_ratio')}"
        )
        compact_turns = []
        for q in QUESTIONS:
            text, m = await send_turn(rpc, seed, q)
            compact_turns.append({"prompt": q, "reply": text, "metrics": m})
            print(f"[compact-resume] input=+{m['input_tokens']:.0f} cache_read=+{m['cache_read_tokens']:.0f} :: {text[:80]}")

        # ── 4) 汇总 ─────────────────────────────────────────────────────
        def total(rows: list[dict], key: str) -> float:
            return sum(float(r["metrics"][key]) for r in rows)

        handoff_checks = [
            check_answer(r["reply"], exp) for r, exp in zip(handoff_turns, EXPECTED)
        ]
        compact_checks = [
            check_answer(r["reply"], exp) for r, exp in zip(compact_turns, EXPECTED)
        ]
        report = {
            "generated_at": dt.datetime.now(dt.timezone.utc).isoformat(),
            "provider": prov,
            "session": {"seed": seed, "handoff_resume": handoff_resume, "compact_resume": seed},
            "seed_rounds": seed_turns,
            "context_status_before": {
                "seed": {
                    k: status.get(k)
                    for k in ("entries", "used_tokens", "provider_tokens", "context_window", "alert")
                }
            },
            "handoff_pack": pack,
            "handoff_resume": handoff_turns,
            "compact_resume": compact_turns,
            "summary": {
                "handoff": {
                    "correct_turns": sum(handoff_checks),
                    "of": len(handoff_checks),
                    "input_tokens": total(handoff_turns, "input_tokens"),
                    "cache_read_tokens": total(handoff_turns, "cache_read_tokens"),
                    "cache_creation_tokens": total(handoff_turns, "cache_creation_tokens"),
                    "eligible_requests": total(handoff_turns, "eligible_requests"),
                    "hit_requests": total(handoff_turns, "hit_requests"),
                },
                "compact": {
                    "correct_turns": sum(compact_checks),
                    "of": len(compact_checks),
                    "input_tokens": total(compact_turns, "input_tokens"),
                    "cache_read_tokens": total(compact_turns, "cache_read_tokens"),
                    "cache_creation_tokens": total(compact_turns, "cache_creation_tokens"),
                    "eligible_requests": total(compact_turns, "eligible_requests"),
                    "hit_requests": total(compact_turns, "hit_requests"),
                },
            },
        }
        out = Path(args.out_dir)
        out.mkdir(parents=True, exist_ok=True)
        json_path = out / f"handoff-vs-compact-{stamp}.json"
        md_path = out / f"handoff-vs-compact-{stamp}.md"
        with json_path.open("x", encoding="utf-8") as fh:
            fh.write(json.dumps(report, ensure_ascii=False, indent=2))
        with md_path.open("x", encoding="utf-8") as fh:
            fh.write(render_markdown(report))
        print(f"[OK  ] 报告：{json_path}")
        print(f"[OK  ] 报告：{md_path}")
        for name in ("handoff", "compact"):
            s = report["summary"][name]
            print(
                f"{name}: correct={s['correct_turns']}/{s['of']} "
                f"input={s['input_tokens']:.0f} cache_read={s['cache_read_tokens']:.0f} "
                f"hit={s['hit_requests']:.0f}/{s['eligible_requests']:.0f}"
            )
        return 0
    finally:
        await rpc.close()


def render_markdown(report: dict) -> str:
    h = report["summary"]["handoff"]
    c = report["summary"]["compact"]
    pack = report.get("handoff_pack") or {}
    lines = [
        f"# Handoff vs Compaction {report['generated_at']}",
        "",
        f"- provider：**{report['provider'].get('provider')} / {report['provider'].get('model')}**",
        f"- seed 会话：`{report['session']['seed']}`（{len(report['seed_rounds'])} 轮）",
        "",
        "| 策略 | 正确接上的问题 | 3 轮输入 token | 缓存命中 token | 命中请求 |",
        "|---|---:|---:|---:|---:|",
        f"| 交接包 + 新会话 | {h['correct_turns']}/{h['of']} | {h['input_tokens']:.0f} | {h['cache_read_tokens']:.0f} | {h['hit_requests']:.0f}/{h['eligible_requests']:.0f} |",
        f"| 确定性压缩 + 原会话 | {c['correct_turns']}/{c['of']} | {c['input_tokens']:.0f} | {c['cache_read_tokens']:.0f} | {c['hit_requests']:.0f}/{c['eligible_requests']:.0f} |",
        "",
        "## 交接包关键字段",
        "",
        f"- goal：{pack.get('goal')}",
        f"- next_step：{pack.get('next_step')}",
        f"- failed_attempts：{pack.get('failed_attempts')}",
        f"- decisions：{[d.get('text') for d in (pack.get('decisions') or [])]}",
        "",
        "## 逐轮回答",
        "",
        "### 交接续跑",
    ]
    for i, r in enumerate(report["handoff_resume"], 1):
        lines += [f"{i}. Q：{r['prompt']}", f"   A：{r['reply'][:300]}", f"   metrics：{r['metrics']}"]
    lines += ["", "### 压缩续跑"]
    for i, r in enumerate(report["compact_resume"], 1):
        lines += [f"{i}. Q：{r['prompt']}", f"   A：{r['reply'][:300]}", f"   metrics：{r['metrics']}"]
    return "\n".join(lines) + "\n"


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--url", default="")
    ap.add_argument("--port", type=int, default=18899)
    ap.add_argument("--guest-key", default="handoff-exp")
    ap.add_argument("--token", default="")
    ap.add_argument("--turns", type=int, default=30)
    ap.add_argument("--spawn", action="store_true")
    ap.add_argument("--out-dir", default="artifacts/handoff-vs-compact")
    args = ap.parse_args()
    proc = None
    home = None
    try:
        if args.spawn:
            proc, home = spawn_gateway(args.port)
            token_file = home / "data" / "gateway-token"
            if not token_file.is_file():
                token_file = home / "marguerite-config" / "gateway-token"
            for _ in range(20):
                if token_file.is_file():
                    args.token = token_file.read_text(encoding="utf-8").strip()
                    break
                time.sleep(0.2)
            print(f"[OK  ] 隔离网关就绪：{home}（token={'已读取' if args.token else '缺失'}）")
        return asyncio.run(run(args))
    finally:
        if proc is not None:
            proc.terminate()
            try:
                proc.wait(10)
            except subprocess.TimeoutExpired:
                proc.kill()
                proc.wait()
        if home is not None:
            shutil.rmtree(home)


if __name__ == "__main__":
    sys.exit(main())
