#!/usr/bin/env python3
"""结构边 vs 语义边的离线 precision/recall 评测。

被测对象不是 Marguerite 的 repo map 排序，而是**边的来源**：
- `ast-grep` 的结构边：从 `call_expression` 的语法形状直接取 `caller -> callee`；
- `rust-analyzer` 的语义边：通过 LSP `callHierarchy/outgoingCalls` 取真实解析结果。

两者对同一份 Rust fixture 各跑一遍，以 rust-analyzer 为 oracle 计算：
`TP / FP / FN / precision / recall / F1`，并列出分歧边。

为什么不用手写期望值：手写期望值会把「作者以为的语义」当成真值；
这里让编译器前端自己回答，评测才能复现。

依赖：
- `rust-analyzer`（`rustup component add rust-analyzer`）；
- `ast-grep` CLI（优先 `$AST_GREP`，否则 `npx --yes --package @ast-grep/cli ast-grep`）。
- 不需要网络；npx 仅首次下载 CLI。

用法：
    python bench/edge-eval/run_eval.py
    python bench/edge-eval/run_eval.py --json bench/edge-eval/latest-report.json
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent
DEFAULT_FIXTURE = ROOT / "fixture"


def find_ast_grep() -> list[str]:
    override = os.environ.get("AST_GREP")
    if override:
        return [override]
    local = shutil.which("ast-grep")
    if local:
        return [local]
    npx = shutil.which("npx")
    if npx:
        return [npx, "--yes", "--package", "@ast-grep/cli", "ast-grep"]
    raise SystemExit("缺少 ast-grep：设置 AST_GREP，或安装 Node/npx")


def ast_grep_json(cmd: list[str], pattern: str, lang: str, path: Path) -> list[dict]:
    proc = subprocess.run(
        cmd + ["run", "-p", pattern, "-l", lang, "--json=stream", str(path)],
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
    )
    if proc.returncode != 0:
        raise RuntimeError(f"ast-grep 失败: {proc.stderr[:800]}")
    out = []
    for line in proc.stdout.splitlines():
        line = line.strip()
        if line:
            out.append(json.loads(line))
    return out


def structural_edges(cmd: list[str], path: Path) -> tuple[set[tuple[str, str]], dict]:
    definitions = []
    for pattern in ("pub fn $F($$$A) { $$$B }", "fn $F($$$A) { $$$B }"):
        try:
            definitions.extend(ast_grep_json(cmd, pattern, "rust", path))
        except Exception:
            continue
    # 去重（pub fn 模式不会匹配普通 fn，但不同版本可能重叠）。
    unique: dict[tuple[int, int], dict] = {}
    for item in definitions:
        rng = item["range"]["byteOffset"]
        unique[(rng["start"], rng["end"])] = item
    definitions = list(unique.values())

    calls = ast_grep_json(cmd, "$F($$$ARGS)", "rust", path)
    edges: set[tuple[str, str]] = set()
    for call in calls:
        call_start = call["range"]["byteOffset"]["start"]
        # 取包含该调用的最小函数体：嵌套函数时内层更精确。
        enclosing = None
        for definition in definitions:
            rng = definition["range"]["byteOffset"]
            if rng["start"] <= call_start < rng["end"]:
                if enclosing is None or rng["start"] > enclosing["range"]["byteOffset"]["start"]:
                    enclosing = definition
        if enclosing is None:
            continue
        caller = enclosing["metaVariables"]["single"]["F"]["text"]
        callee = call["metaVariables"]["single"]["F"]["text"]
        # 只保留纯标识符调用；字段/方法调用（s.m）不是同一种结构边。
        if callee.isidentifier():
            edges.add((caller, callee))
    return edges, {"definitions": len(definitions), "calls": len(calls)}


class Lsp:
    def __init__(self, root: Path, log_path: Path):
        self.proc = subprocess.Popen(
            ["rust-analyzer"],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=open(log_path, "wb"),
        )
        self.next_id = 0
        self.root = root

    def send(self, method: str, params: dict) -> int:
        self.next_id += 1
        body = json.dumps(
            {"jsonrpc": "2.0", "id": self.next_id, "method": method, "params": params},
            ensure_ascii=False,
        ).encode("utf-8")
        self.proc.stdin.write(
            b"Content-Length: " + str(len(body)).encode() + b"\r\n\r\n" + body
        )
        self.proc.stdin.flush()
        return self.next_id

    def notify(self, method: str, params: dict) -> None:
        body = json.dumps(
            {"jsonrpc": "2.0", "method": method, "params": params}, ensure_ascii=False
        ).encode("utf-8")
        self.proc.stdin.write(
            b"Content-Length: " + str(len(body)).encode() + b"\r\n\r\n" + body
        )
        self.proc.stdin.flush()

    def read(self) -> dict:
        headers: dict[str, str] = {}
        while True:
            line = self.proc.stdout.readline()
            if not line:
                raise EOFError("rust-analyzer 提前退出")
            line = line.strip()
            if not line:
                break
            key, value = line.decode("ascii").split(":", 1)
            headers[key.lower()] = value.strip()
        length = int(headers["content-length"])
        return json.loads(self.proc.stdout.read(length))

    def wait(self, request_id: int, timeout: float = 30.0) -> dict:
        deadline = time.time() + timeout
        while time.time() < deadline:
            message = self.read()
            if message.get("id") == request_id:
                return message
        raise TimeoutError(f"LSP 请求 {request_id} 超时")

    def close(self) -> None:
        try:
            self.proc.kill()
        except Exception:
            pass


def semantic_edges(root: Path, path: Path, defs: list[dict], log_path: Path) -> tuple[set[tuple[str, str]], dict]:
    uri = path.resolve().as_uri()
    lsp = Lsp(root, log_path)
    try:
        init_id = lsp.send(
            "initialize",
            {
                "processId": os.getpid(),
                "rootUri": root.resolve().as_uri(),
                "capabilities": {},
                "workspaceFolders": [
                    {"uri": root.resolve().as_uri(), "name": root.name}
                ],
            },
        )
        lsp.wait(init_id, 60)
        lsp.notify("initialized", {})
        lsp.notify(
            "textDocument/didOpen",
            {
                "textDocument": {
                    "uri": uri,
                    "languageId": "rust",
                    "version": 1,
                    "text": path.read_text(encoding="utf-8"),
                }
            },
        )
        # 等 workspace 加载：用第一个定义反复 prepare，直到返回非空。
        first = defs[0]
        deadline = time.time() + 45
        while True:
            rid = lsp.send(
                "textDocument/prepareCallHierarchy",
                {
                    "textDocument": {"uri": uri},
                    "position": {
                        "line": first["metaVariables"]["single"]["F"]["range"]["start"]["line"],
                        "character": first["metaVariables"]["single"]["F"]["range"]["start"]["column"],
                    },
                },
            )
            response = lsp.wait(rid, 15)
            if response.get("result"):
                break
            if time.time() > deadline:
                raise RuntimeError("rust-analyzer 45s 内未加载出 call hierarchy")
            time.sleep(0.5)

        edges: set[tuple[str, str]] = set()
        for definition in defs:
            caller = definition["metaVariables"]["single"]["F"]["text"]
            pos = definition["metaVariables"]["single"]["F"]["range"]["start"]
            rid = lsp.send(
                "textDocument/prepareCallHierarchy",
                {
                    "textDocument": {"uri": uri},
                    "position": {"line": pos["line"], "character": pos["column"]},
                },
            )
            response = lsp.wait(rid, 20)
            items = response.get("result") or []
            if not items:
                continue
            rid = lsp.send("callHierarchy/outgoingCalls", {"item": items[0]})
            outgoing = lsp.wait(rid, 20).get("result") or []
            for call in outgoing:
                to = call.get("to") or {}
                name = to.get("name")
                if name:
                    edges.add((caller, name))
        return edges, {"definitions": len(defs)}
    finally:
        lsp.close()


def compare(structural: set[tuple[str, str]], semantic: set[tuple[str, str]]) -> dict:
    tp = sorted(structural & semantic)
    fp = sorted(structural - semantic)
    fn = sorted(semantic - structural)
    precision = len(tp) / len(structural) if structural else 1.0
    recall = len(tp) / len(semantic) if semantic else 1.0
    f1 = (
        2 * precision * recall / (precision + recall)
        if precision + recall
        else 0.0
    )
    return {
        "truePositives": [f"{a}->{b}" for a, b in tp],
        "falsePositives": [f"{a}->{b}" for a, b in fp],
        "falseNegatives": [f"{a}->{b}" for a, b in fn],
        "counts": {
            "structural": len(structural),
            "semantic": len(semantic),
            "tp": len(tp),
            "fp": len(fp),
            "fn": len(fn),
        },
        "precision": round(precision, 4),
        "recall": round(recall, 4),
        "f1": round(f1, 4),
    }


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--fixture", type=Path, default=DEFAULT_FIXTURE)
    parser.add_argument("--json", type=Path, default=ROOT / "latest-report.json")
    args = parser.parse_args()

    fixture = args.fixture.resolve()
    manifest = fixture / "Cargo.toml"
    source = fixture / "src" / "lib.rs"
    if not manifest.exists() or not source.exists():
        print(f"fixture 不完整：需要 {manifest} 与 {source}", file=sys.stderr)
        return 2

    cmd = find_ast_grep()
    structural, structural_meta = structural_edges(cmd, source)

    # 复用 ast-grep 的定义列表给 RA 定位，避免再写一套 Rust 函数解析器。
    defs = []
    for pattern in ("pub fn $F($$$A) { $$$B }", "fn $F($$$A) { $$$B }"):
        try:
            defs.extend(ast_grep_json(cmd, pattern, "rust", source))
        except Exception:
            continue
    unique: dict[tuple[int, int], dict] = {}
    for item in defs:
        rng = item["range"]["byteOffset"]
        unique[(rng["start"], rng["end"])] = item
    defs = sorted(unique.values(), key=lambda d: d["range"]["byteOffset"]["start"])

    log_path = ROOT / "rust-analyzer.log"
    semantic, semantic_meta = semantic_edges(fixture, source, defs, log_path)
    report = {
        "generatedAt": time.strftime("%Y-%m-%dT%H:%M:%S%z"),
        "fixture": str(fixture),
        "tools": {
            "astGrep": " ".join(cmd),
            "rustAnalyzer": subprocess.run(
                ["rust-analyzer", "--version"], capture_output=True, text=True
            ).stdout.strip(),
        },
        "structural": structural_meta,
        "semantic": semantic_meta,
        **compare(structural, semantic),
    }
    args.json.parent.mkdir(parents=True, exist_ok=True)
    args.json.write_text(
        json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )
    print(json.dumps(report, ensure_ascii=False, indent=2))
    print(f"\nreport: {args.json}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
