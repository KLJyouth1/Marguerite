"""统一内容索引的离线评测：top-1 / top-5、构建耗时、索引体积、增量耗时。

测量纪律（必须遵守，否则读数只是拟合）：
- 评测集分 `dev` / `test`。dev 用来调权重与字段加分；`test` 只在最后跑一次，
  不参与任何调参。
- 报告三组并排：默认权重（dev）、dev 调权后（dev）、调权后（test）。
  对外只能说第三组。
- dev 与 test 差距大就如实写"存在过拟合"，不挑最好看的报。
- 增量耗时用**独立临时语料**（400 个文档，改 1 个）测，避免改动产品数据。
"""

from __future__ import annotations

import argparse
import itertools
import json
import shutil
import sys
import tempfile
import time
from pathlib import Path
from typing import Any

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "src"))

from opensquilla.gateway.content_index import (  # noqa: E402
    DEFAULT_WEIGHTS,
    ContentIndex,
    SourceDoc,
    repo_root,
)

ARTIFACT_DIR = repo_root() / "artifacts" / "content-index-and-agent-memory"
FIXTURE = Path(__file__).resolve().parents[1] / "tests" / "fixtures" / "content_search_eval.json"
V2_FIXTURE = (
    Path(__file__).resolve().parents[1] / "tests" / "fixtures" / "content_search_eval_v2.json"
)

GRID = {
    "bm25": [1.8, 2.6, 3.4],
    "cosine": [0.8, 1.4, 2.0],
    "titleExact": [1.2, 2.0],
    "titlePrefix": [0.8, 1.2],
    "titleToken": [0.3, 0.6, 0.9],
    "tag": [0.4, 0.8],
    "path": [0.2, 0.5, 0.8],
    "typeMatch": [0.4, 0.8, 1.2],
    "shapeBoost": [0.6, 1.0, 1.4],
}


def load_cases() -> tuple[dict[str, Any], list[dict[str, Any]], list[dict[str, Any]]]:
    payload = json.loads(FIXTURE.read_text(encoding="utf-8"))
    cases = payload["queries"]
    dev = [case for case in cases if case["split"] == "dev"]
    test = [case for case in cases if case["split"] == "test"]
    return payload, dev, test


def verify_expectations(index: ContentIndex, cases: list[dict[str, Any]]) -> list[str]:
    conn = index.connect()
    missing: list[str] = []
    for case in cases:
        for doc_id in case["expect"]:
            row = conn.execute("SELECT 1 FROM document WHERE id = ?", (doc_id,)).fetchone()
            if row is None:
                missing.append(f"{case['id']}: {doc_id}")
    return missing


def evaluate(
    index: ContentIndex,
    cases: list[dict[str, Any]],
    components: dict[str, list[dict[str, Any]]],
    weights: dict[str, float],
) -> dict[str, Any]:
    per_type: dict[str, dict[str, int]] = {}
    hits1 = hits5 = 0
    misses: list[dict[str, Any]] = []
    for case in cases:
        ranked = ContentIndex.rank_with_weights(components[case["id"]], weights)
        ids = [item["doc"]["id"] for item, _score in ranked[:5]]
        hit1 = bool(ids) and ids[0] in case["expect"]
        hit5 = any(doc_id in case["expect"] for doc_id in ids[:5])
        hits1 += int(hit1)
        hits5 += int(hit5)
        bucket = per_type.setdefault(case["type"], {"n": 0, "top1": 0, "top5": 0})
        bucket["n"] += 1
        bucket["top1"] += int(hit1)
        bucket["top5"] += int(hit5)
        if not hit5:
            misses.append(
                {
                    "id": case["id"],
                    "query": case["query"],
                    "expect": case["expect"],
                    "got": ids,
                }
            )
    total = len(cases)
    return {
        "weights": dict(weights),
        "top1": round(hits1 / total, 4) if total else 0.0,
        "top5": round(hits5 / total, 4) if total else 0.0,
        "n": total,
        "perType": {
            key: {
                "n": value["n"],
                "top1": round(value["top1"] / value["n"], 4),
                "top5": round(value["top5"] / value["n"], 4),
            }
            for key, value in sorted(per_type.items())
        },
        "misses": misses,
    }


def tune(
    cases: list[dict[str, Any]], components: dict[str, list[dict[str, Any]]]
) -> tuple[dict[str, float], dict[str, Any]]:
    best_weights = dict(DEFAULT_WEIGHTS)
    best_score = (-1.0, -1.0)
    best_report: dict[str, Any] = {}
    keys = list(GRID)
    for combo in itertools.product(*(GRID[key] for key in keys)):
        weights = dict(zip(keys, combo))
        report = evaluate_weights_only(cases, components, weights)
        score = (report["top1"], report["top5"])
        if score > best_score:
            best_score = score
            best_weights = weights
            best_report = report
    return best_weights, best_report


def evaluate_weights_only(
    cases: list[dict[str, Any]],
    components: dict[str, list[dict[str, Any]]],
    weights: dict[str, float],
) -> dict[str, Any]:
    hits1 = hits5 = 0
    for case in cases:
        ranked = ContentIndex.rank_with_weights(components[case["id"]], weights)
        ids = [item["doc"]["id"] for item, _score in ranked[:5]]
        hits1 += int(bool(ids) and ids[0] in case["expect"])
        hits5 += int(any(doc_id in case["expect"] for doc_id in ids[:5]))
    total = len(cases)
    return {
        "top1": hits1 / total if total else 0.0,
        "top5": hits5 / total if total else 0.0,
        "n": total,
    }


def incremental_benchmark() -> dict[str, Any]:
    """独立临时语料：400 个真实代码文件 -> 建索引 -> 改 1 个 -> 增量重建。"""
    tmp = Path(tempfile.mkdtemp(prefix="mg-index-bench-"))
    corpus = tmp / "corpus"
    corpus.mkdir()
    sources: list[Path] = []
    for path in (repo_root() / "core" / "src").rglob("*.rs"):
        if path.is_file():
            sources.append(path)
        if len(sources) >= 400:
            break

    def make_docs() -> list[SourceDoc]:
        docs = []
        for index, source in enumerate(sources):
            target = corpus / f"m{index:04d}.rs"
            if not target.exists():
                shutil.copyfile(source, target)
            st = target.stat()
            text = target.read_text(encoding="utf-8", errors="replace")[:8192]
            docs.append(
                SourceDoc(
                    id=f"code:bench:{target.name}",
                    type="code",
                    project="bench",
                    title=target.name,
                    body=text,
                    path=str(target),
                    mtime=st.st_mtime,
                    size=st.st_size,
                    sha256=f"bench:{st.st_size}:{int(st.st_mtime)}",
                    meta={"surface": "/graph"},
                    tags=["rs"],
                )
            )
        return docs

    index = ContentIndex(tmp / "index")
    try:
        full_started = time.perf_counter()
        index.build(full=True, docs=make_docs())
        full_ms = round((time.perf_counter() - full_started) * 1000, 1)

        target = corpus / "m0000.rs"
        target.write_text(
            target.read_text(encoding="utf-8", errors="replace")
            + "\n// incremental probe: 影调校正 镜头运动\n",
            encoding="utf-8",
        )
        changed_started = time.perf_counter()
        result = index.build(docs=make_docs())
        changed_ms = round((time.perf_counter() - changed_started) * 1000, 1)
        return {
            "docs": len(sources),
            "fullBuildMs": full_ms,
            "incrementalBuildMs": changed_ms,
            "incrementalCounters": {
                "added": result["added"],
                "updated": result["updated"],
                "skipped": result["skipped"],
                "removed": result["removed"],
            },
            "indexBytes": index.stats()["indexBytes"],
            "note": "临时语料（400 个真实 .rs 复制件），改 1 个文件后增量重建；不触碰产品数据。",
        }
    finally:
        index.close()
        shutil.rmtree(tmp, ignore_errors=True)


def run_v2() -> int:
    """test-v2：旧 test 已污染后的唯一干净测试集，只跑一次，不参与调权。"""
    payload = json.loads(V2_FIXTURE.read_text(encoding="utf-8"))
    cases = payload["queries"]
    index = ContentIndex()
    build = index.build(full=False)
    stats = index.stats()
    missing = verify_expectations(index, cases)
    if missing:
        print("test-v2 里有不存在的期望文档（先修评测集，否则读数无意义）：")
        for item in missing:
            print(" -", item)
        return 2
    weights = dict(index.weights)
    components = {case["id"]: index.components(case["query"]) for case in cases}
    result = evaluate(index, cases, components, weights)
    report = {
        "generatedAt": time.strftime("%Y-%m-%dT%H:%M:%S%z"),
        "fixture": str(V2_FIXTURE),
        "note": "旧 test 已污染；test-v2 只跑一次，权重来自 dev 调权结果，未在 test-v2 上调参。",
        "n": len(cases),
        "weights": weights,
        "result": result,
        "index": {
            "docs": stats["docs"],
            "byType": stats["byType"],
            "indexBytes": stats["indexBytes"],
            "buildMs": build.get("elapsedMs"),
            "backend": stats["backend"],
        },
    }
    ARTIFACT_DIR.mkdir(parents=True, exist_ok=True)
    json_path = ARTIFACT_DIR / "eval-test-v2-2026-11-15.json"
    json_path.write_text(json.dumps(report, ensure_ascii=False, indent=2), encoding="utf-8")
    lines = [
        "# test-v2 · 干净测试集读数（2026-11-15）",
        "",
        f"- 查询：{len(cases)} 条；权重为 dev 调权结果，test-v2 未参与调参。",
        f"- 索引：{stats['docs']} 文档，{stats['indexBytes']} 字节；增量构建 {build.get('elapsedMs')} ms。",  # noqa: E501
        "",
        "| 组 | top-1 | top-5 | n |",
        "|---|---|---|---|",
        f"| **dev 调权后（test-v2，唯一可对外）** | **{result['top1']:.4f}** | "
        f"**{result['top5']:.4f}** | {result['n']} |",
        "",
        f"权重：`{json.dumps(weights)}`",
    ]
    if result["misses"]:
        lines += ["", "## 未进前 5 的查询（如实列出）", ""]
        for miss in result["misses"]:
            lines.append(
                f"- `{miss['id']}` {miss['query']} → 期望 {miss['expect']}，实际 {miss['got']}"
            )
    md_path = ARTIFACT_DIR / "eval-test-v2-2026-11-15.md"
    md_path.write_text("\n".join(lines) + "\n", encoding="utf-8")
    print(
        json.dumps(
            {
                "json": str(json_path),
                "md": str(md_path),
                "top1": result["top1"],
                "top5": result["top5"],
                "n": result["n"],
                "misses": [item["id"] for item in result["misses"]],
                "weights": weights,
            },
            ensure_ascii=False,
            indent=2,
        )
    )
    index.close()
    return 0


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--skip-build", action="store_true", help="复用已有索引")
    parser.add_argument("--skip-test", action="store_true", help="只跑 dev（开发期用）")
    parser.add_argument("--skip-incremental", action="store_true")
    parser.add_argument(
        "--write-weights", action="store_true", help="把 dev 调出的权重写进 weights.json"
    )
    parser.add_argument("--v2", action="store_true", help="只跑 test-v2（干净测试集）")
    args = parser.parse_args()
    if args.v2:
        return run_v2()

    payload, dev, test = load_cases()
    index = ContentIndex()
    if not args.skip_build:
        build = index.build(full=True)
    else:
        build = index.stats().get("lastBuild") or {}
    stats = index.stats()

    missing = verify_expectations(index, dev + test)
    if missing:
        print("评测集里有不存在的期望文档（先修评测集，否则读数无意义）：")
        for item in missing:
            print(" -", item)
        return 2

    dev_components = {case["id"]: index.components(case["query"]) for case in dev}
    default_dev = evaluate(index, dev, dev_components, DEFAULT_WEIGHTS)
    tuned_weights, tuned_dev = tune(dev, dev_components)

    test_result: dict[str, Any] | None = None
    if not args.skip_test:
        test_components = {case["id"]: index.components(case["query"]) for case in test}
        test_result = evaluate(index, test, test_components, tuned_weights)

    incremental = None if args.skip_incremental else incremental_benchmark()

    report = {
        "generatedAt": time.strftime("%Y-%m-%dT%H:%M:%S%z"),
        "fixture": str(FIXTURE),
        "split": {
            "total": len(dev) + len(test),
            "dev": len(dev),
            "test": len(test),
            "ratio": f"{len(dev)}:{len(test)}",
        },
        "index": {
            "docs": stats["docs"],
            "byType": stats["byType"],
            "byProject": stats["byProject"],
            "indexBytes": stats["indexBytes"],
            "buildMs": build.get("elapsedMs"),
            "buildCounters": {
                key: build.get(key) for key in ("added", "updated", "removed", "skipped")
            },
            "backend": stats["backend"],
        },
        "results": {
            "defaultWeightsOnDev": default_dev,
            "tunedWeightsOnDev": tuned_dev,
            "tunedWeightsOnTest": test_result,
        },
        "tunedWeights": tuned_weights,
        "incremental": incremental,
    }

    ARTIFACT_DIR.mkdir(parents=True, exist_ok=True)
    json_path = ARTIFACT_DIR / "eval-2026-11-15.json"
    json_path.write_text(json.dumps(report, ensure_ascii=False, indent=2), encoding="utf-8")

    if args.write_weights:
        (index.root / "weights.json").write_text(
            json.dumps(tuned_weights, ensure_ascii=False, indent=2), encoding="utf-8"
        )
        (ARTIFACT_DIR / "weights.dev-tuned.json").write_text(
            json.dumps(tuned_weights, ensure_ascii=False, indent=2), encoding="utf-8"
        )

    lines = [
        "# 统一内容索引 · 评测读数（2026-11-15）",
        "",
        f"- 评测集：{report['split']['total']} 条；dev {report['split']['dev']} / test {report['split']['test']}"  # noqa: E501
        f"（{report['split']['ratio']}）。dev 调权，test 只在最后跑一次。",
        f"- 索引：{stats['docs']} 文档（{stats['byType']}），{stats['indexBytes']} 字节；"
        f"全量构建 {build.get('elapsedMs')} ms；backend `{stats['backend']}`。",
        "",
        "| 组 | top-1 | top-5 | n |",
        "|---|---|---|---|",
        f"| 默认权重（dev） | {default_dev['top1']:.4f} | {default_dev['top5']:.4f} | {default_dev['n']} |",  # noqa: E501
        f"| dev 调权后（dev） | {tuned_dev['top1']:.4f} | {tuned_dev['top5']:.4f} | {tuned_dev['n']} |",  # noqa: E501
    ]
    if test_result is not None:
        lines.append(
            f"| **dev 调权后（test，唯一可对外）** | **{test_result['top1']:.4f}** | "
            f"**{test_result['top5']:.4f}** | {test_result['n']} |"
        )
    else:
        lines.append("| dev 调权后（test） | 未跑（--skip-test） | 未跑 | — |")
    lines += ["", f"调出权重：`{json.dumps(tuned_weights)}`", ""]
    if test_result is not None and dev:
        gap = abs(tuned_dev["top1"] - test_result["top1"])
        if gap >= 0.05:
            lines.append(
                f"dev→test top-1 差值 {gap:.4f}：调权收益在 test 上明显缩水，"
                "**以 test 读数为准**，不把 dev 高分当结论。"
            )
        else:
            lines.append(f"dev→test top-1 差值 {gap:.4f}，未见过拟合迹象。")
        lines.append("")
    if incremental:
        lines += [
            "## 增量重建",
            "",
            f"- 语料：{incremental['docs']} 个文档（临时目录，真实 .rs 复制件）",
            f"- 全量：{incremental['fullBuildMs']} ms；改 1 个文件后增量：{incremental['incrementalBuildMs']} ms",  # noqa: E501
            f"- 增量计数：{incremental['incrementalCounters']}",
            f"- 该语料索引体积：{incremental['indexBytes']} 字节",
            "",
        ]
    if test_result is not None and test_result["misses"]:
        lines += ["## test 未进前 5 的查询（如实列出）", ""]
        for miss in test_result["misses"]:
            lines.append(
                f"- `{miss['id']}` {miss['query']} → 期望 {miss['expect']}，实际 {miss['got']}"
            )
        lines.append("")
    md_path = ARTIFACT_DIR / "eval-2026-11-15.md"
    md_path.write_text("\n".join(lines), encoding="utf-8")

    print(
        json.dumps(
            {
                "json": str(json_path),
                "md": str(md_path),
                "default_dev": {"top1": default_dev["top1"], "top5": default_dev["top5"]},
                "tuned_dev": {"top1": tuned_dev["top1"], "top5": tuned_dev["top5"]},
                "tuned_test": None
                if test_result is None
                else {"top1": test_result["top1"], "top5": test_result["top5"]},
                "weights": tuned_weights,
                "buildMs": build.get("elapsedMs"),
                "indexBytes": stats["indexBytes"],
                "incremental": incremental,
            },
            ensure_ascii=False,
            indent=2,
        )
    )
    index.close()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
