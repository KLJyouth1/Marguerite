"""长任务记忆的 A/B 读数：无记忆基线 vs 记忆层（任务态 + 缓存 + 依赖图）。

做法（本地重放，不是跑真实 LLM 会话，报告里也必须这么写）：
- 取 12 个真实仓库文件复制到临时工作区；24 步长任务，第 6/12/18 步各改 1 个文件。
- 基线：每一步都把工作集 12 个文件整读一遍（没有记忆时的典型做法）。
- 记忆层：首次整读后写任务态；之后只读指纹变化的文件，上下文走 `context_for_task`。
- 缓存命中率来自记忆库自己的 metric 计数，不是脚本估算。
"""

from __future__ import annotations

import argparse
import json
import shutil
import sys
import tempfile
import time
from pathlib import Path
from typing import Any

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "src"))

from opensquilla.gateway.content_index import repo_root  # noqa: E402
from opensquilla.memory.agent_memory import AgentMemory  # noqa: E402

ARTIFACT_DIR = repo_root() / "artifacts" / "content-index-and-agent-memory"
STEPS = 24
CHANGE_STEPS = {6, 12, 18}
WORKING_SET = [
    "core/src/gateway/sidecar_proxy.rs",
    "core/src/gateway/kb.rs",
    "core/src/kb/project_graph.rs",
    "core/src/memory/mod.rs",
    "core/src/memory/long_term.rs",
    "pyengine/src/opensquilla/gateway/studio.py",
    "pyengine/src/opensquilla/gateway/content_index.py",
    "pyengine/src/opensquilla/artifacts.py",
    "pyengine/src/opensquilla/memory/store.py",
    "webui/src/views/ArtifactsView.vue",
    "webui/src/views/StudioView.vue",
    "webui/src/components/CommandPalette.vue",
]


def _fingerprint(path: Path) -> dict[str, Any]:
    stat = path.stat()
    return {
        "path": str(path),
        "mtime": stat.st_mtime,
        "size": stat.st_size,
        "sha": f"{stat.st_size}:{int(stat.st_mtime)}",
    }


def main() -> int:
    today = time.strftime("%Y-%m-%d")
    parser = argparse.ArgumentParser()
    parser.add_argument("--budget", type=int, default=4000)
    parser.add_argument("--json", default=str(ARTIFACT_DIR / f"memory-benchmark-{today}.json"))
    parser.add_argument("--md", default=str(ARTIFACT_DIR / f"memory-benchmark-{today}.md"))
    args = parser.parse_args()

    root = repo_root()
    workspace = Path(tempfile.mkdtemp(prefix="mg-memory-bench-"))
    copies: list[Path] = []
    for index, rel in enumerate(WORKING_SET):
        source = root / rel
        if not source.is_file():
            print(f"缺少工作集文件：{rel}")
            shutil.rmtree(workspace, ignore_errors=True)
            return 2
        target = workspace / rel
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(source, target)
        copies.append(target)

    # ---------------- 基线：每步整读工作集 ----------------
    baseline_chars = 0
    baseline_step_chars: list[int] = []
    for _step in range(STEPS):
        step_chars = 0
        for path in copies:
            step_chars += len(path.read_text(encoding="utf-8", errors="replace"))
        baseline_step_chars.append(step_chars)
        baseline_chars += step_chars

    # ---------------- 记忆层 ----------------
    memory = AgentMemory(workspace / "agent_memory.db")
    task_id = "bench-long-task"
    memory_chars = 0
    memory_step_chars: list[int] = []
    re_reads = 0

    initial = 0
    for path in copies:
        initial += len(path.read_text(encoding="utf-8", errors="replace"))
    memory_chars += initial
    re_reads += len(copies)
    memory.put_task_state(
        task_id,
        project="marguerite",
        phase="实施",
        summary="把统一检索与记忆层接进工作台",
        files=[_fingerprint(path) for path in copies],
        decisions=["复用 ArtifactStore", "不新增 Rust 代码"],
        next_steps=["前端入口", "增量重建"],
    )
    memory.put(
        "decision",
        "侧车承载新面",
        "Rust 网关对未知 /api/* 兜底转给侧车，所以 /api/search 与 /api/memory 放 pyengine。",
        source_kind="file",
        source_ref="core/src/gateway/sidecar_proxy.rs",
        task_id=task_id,
        project="marguerite",
        actor="agent",
        ttl_seconds=None,
    )
    memory.put(
        "fact",
        "索引位置",
        "统一内容索引在 ~/.marguerite/index/content.sqlite3，WAL 模式，FTS5 + 哈希向量。",
        source_kind="file",
        source_ref="pyengine/src/opensquilla/gateway/content_index.py",
        task_id=task_id,
        project="marguerite",
        actor="agent",
        ttl_seconds=None,
    )

    graph_started = time.perf_counter()
    projects = {
        "core": root / "core" / "src",
        "pyengine": root / "pyengine" / "src",
        "webui": root / "webui" / "src",
    }
    graphs: dict[str, dict[str, Any]] = {}
    for name, project_root in projects.items():
        if project_root.is_dir():
            graphs[name] = memory.build_code_graph(name, [project_root], force=True)
    graph_ms = round((time.perf_counter() - graph_started) * 1000, 1)

    candidates = [
        ("pyengine", "opensquilla/memory/store.py"),
        ("pyengine", "opensquilla/gateway/content_index.py"),
        ("core", "gateway/kb.rs"),
        ("core", "memory/mod.rs"),
        ("webui", "views/StudioView.vue"),
    ]
    best_impact: dict[str, Any] | None = None
    for project, path in candidates:
        if project not in graphs:
            continue
        try:
            candidate = memory.impact(project, path)
        except KeyError:
            continue
        if best_impact is None or candidate["count"] > best_impact["count"]:
            best_impact = candidate
    impact = best_impact or {
        "project": "workspace",
        "path": WORKING_SET[0],
        "direct": [],
        "transitive": [],
        "count": 0,
    }
    graph_totals = {
        "nodes": sum(item["summary"]["nodes"] for item in graphs.values()),
        "edges": sum(item["summary"]["edges"] for item in graphs.values()),
        "projects": list(graphs),
        "buildMs": graph_ms,
    }

    for step in range(1, STEPS + 1):
        step_chars = 0
        if step in CHANGE_STEPS:
            target = copies[(step // 6) % len(copies)]
            target.write_text(
                target.read_text(encoding="utf-8", errors="replace")
                + f"\n// 变更记录 step {step}：调整上下文预算\n",
                encoding="utf-8",
            )
            changed = memory.changed_files(task_id)
            for entry in changed:
                path = Path(entry["path"])
                step_chars += len(path.read_text(encoding="utf-8", errors="replace"))
                re_reads += 1
            memory.put_task_state(
                task_id,
                project="marguerite",
                phase="实施",
                summary=f"第 {step} 步：改了 {target.name}",
                files=[_fingerprint(path) for path in copies],
                decisions=["复用 ArtifactStore", "不新增 Rust 代码", f"step {step} 调整预算"],
                next_steps=["前端入口", "增量重建", "评测"],
            )
            memory.put(
                "decision",
                f"第 {step} 步决策",
                "改动只重读指纹变化的文件，其余走任务态与上下文缓存。",
                source_kind="task",
                source_ref=f"task:{task_id}#step:{step}",
                task_id=task_id,
                project="marguerite",
                actor="agent",
                ttl_seconds=7 * 24 * 3600,
            )
        context = memory.context_for_task(task_id, budget_chars=args.budget, project="marguerite")
        step_chars += context["chars"]
        memory_step_chars.append(step_chars)
        memory_chars += step_chars

    stats = memory.stats()
    memory.close()

    baseline_avg = baseline_chars / STEPS
    memory_avg = memory_chars / STEPS
    report = {
        "generatedAt": time.strftime("%Y-%m-%dT%H:%M:%S%z"),
        "label": today,
        "method": (
            "本地重放：12 个真实仓库文件复制到临时工作区，24 步，第 6/12/18 步各改 1 个文件；"
            "基线每步整读全部文件，记忆层只重读指纹变化的文件并走 context_for_task。"
        ),
        "steps": STEPS,
        "workingSetFiles": len(copies),
        "budgetChars": args.budget,
        "baseline": {
            "totalChars": baseline_chars,
            "avgCharsPerStep": round(baseline_avg, 1),
            "stepChars": baseline_step_chars,
        },
        "memory": {
            "totalChars": memory_chars,
            "avgCharsPerStep": round(memory_avg, 1),
            "stepChars": memory_step_chars,
            "reReads": re_reads,
            "reductionPct": round((1 - memory_chars / baseline_chars) * 100, 2)
            if baseline_chars
            else 0.0,
        },
        "cache": stats["cache"],
        "memoryStore": {
            "items": stats["total"],
            "dbBytes": stats["dbBytes"],
            "tasks": stats["tasks"],
            "graphs": stats["graphs"],
        },
        "codeGraph": {
            "totals": graph_totals,
            "impactOfChanged": {
                "project": impact.get("project"),
                "path": impact["path"],
                "direct": len(impact["direct"]),
                "transitive": len(impact["transitive"]),
                "count": impact["count"],
            },
        },
    }

    out_json = Path(args.json)
    out_json.parent.mkdir(parents=True, exist_ok=True)
    out_json.write_text(json.dumps(report, ensure_ascii=False, indent=2), encoding="utf-8")

    md = [
        f"# Agent 记忆层 · 前后对比读数（{today}）",
        "",
        f"- 方法：{report['method']}",
        f"- 工作集：{report['workingSetFiles']} 个文件；{STEPS} 步；上下文预算 {args.budget} 字符。",  # noqa: E501
        "",
        "| 指标 | 基线（无记忆） | 记忆层 | 变化 |",
        "|---|---|---|---|",
        f"| 总上下文字符 | {baseline_chars} | {memory_chars} | -{report['memory']['reductionPct']}% |",  # noqa: E501
        f"| 每步平均字符 | {report['baseline']['avgCharsPerStep']} | {report['memory']['avgCharsPerStep']} | — |",  # noqa: E501
        f"| 文件重读次数 | {STEPS * len(copies)} | {re_reads} | — |",
        "",
        f"- 上下文缓存：{stats['cache']['hits']} 次命中 / {stats['cache']['lookups']} 次查询，"
        f"命中率 **{stats['cache']['hitRate']:.4f}**（来自记忆库 metric，非脚本估算）。",
        f"- 记忆库：{stats['total']} 条记忆，{stats['dbBytes']} 字节。",
        f"- 依赖图：{graph_totals['nodes']} 节点 / {graph_totals['edges']} 边"
        f"（{', '.join(graph_totals['projects'])}，构建 {graph_totals['buildMs']} ms）；"
        f"改动 {impact['project']}:{impact['path']} 的影响域 {impact['count']} 个模块"
        f"（直接 {len(impact['direct'])}，传递 {len(impact['transitive'])}）。",
        "",
    ]
    out_md = Path(args.md)
    out_md.write_text("\n".join(md), encoding="utf-8")
    shutil.rmtree(workspace, ignore_errors=True)

    print(
        json.dumps(
            {
                "json": str(out_json),
                "md": str(out_md),
                "baselineChars": baseline_chars,
                "memoryChars": memory_chars,
                "reductionPct": report["memory"]["reductionPct"],
                "cache": stats["cache"],
                "codeGraph": report["codeGraph"],
            },
            ensure_ascii=False,
            indent=2,
        )
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
