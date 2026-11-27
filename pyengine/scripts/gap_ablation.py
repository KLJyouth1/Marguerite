"""三类检索缺口的最小前后对照（A/B）：证明修复代码确实被走到。

测量口径
--------
- 同一批文档源（`iter_source_docs()` 的当前快照）建两份临时索引：
  `before` 把画布/图谱正文里的 `cn_...` 节点 id 与 `asset:`/`shot:` 标题剥掉
  （模拟本轮修复前的正文），`after` 原样。语料、分词、向量、权重完全一致。
- 查询侧开关：`before` 关掉术语表、类型先验、形态提权；`after` 全开。
- 两条链路都用 `DEFAULT_WEIGHTS`，只比较机制开关，不混入 dev 调权。
- 输出每条查询的命中位置（第 1/5/未进前 5），不做挑选。

用法：python scripts/gap_ablation.py
"""

from __future__ import annotations

import json
import re
import shutil
import sys
import tempfile
from dataclasses import replace
from pathlib import Path
from typing import Any

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "src"))

import opensquilla.gateway.content_index as ci  # noqa: E402
from opensquilla.gateway.content_index import (  # noqa: E402
    DEFAULT_WEIGHTS,
    ContentIndex,
    iter_source_docs,
)

ARTIFACT_DIR = ci.repo_root() / "artifacts" / "content-index-and-agent-memory"

PROBES: list[dict[str, Any]] = [
    {
        "id": "gapA-node-id",
        "gap": "画布节点 id 不在正文",
        "query": "画布节点 cn_9d94964ebf 对应哪条资产",
        "expect": ["canvas:st_b902d7f6e0:cn_9d94964ebf"],
    },
    {
        "id": "gapB-markdown",
        "gap": "markdown 说明被媒体条目压过",
        "query": "产物清点与去重统计说明",
        "expect": ["media:fs:muse/ASSETS-SUMMARY.md"],
    },
    {
        "id": "gapB-script",
        "gap": "扫描脚本被媒体条目压过",
        "query": "扫描素材生成索引的脚本",
        "expect": ["media:fs:muse/summarize_assets.py"],
    },
    {
        "id": "gapC-cn-to-en",
        "gap": "中文查询命中英文文档",
        "query": "第二镜的审片结论汇总",
        "expect": ["media:fs:muse/REVIEW-s2_5.md"],
    },
]

_NODE_ID_RE = re.compile(r"\bcn_[0-9a-z]{4,}\b", re.IGNORECASE)
_TITLE_PREFIX_RE = re.compile(r"\b(?:asset|shot):", re.IGNORECASE)

_ORIGINAL_GLOSSARY = dict(ci._GLOSSARY)
_ORIGINAL_HINTS = {key: set(value) for key, value in ci._TYPE_HINTS.items()}
_ORIGINAL_SHAPE = ci.query_shape_boosts


def _strip_canvas_body(doc: ci.SourceDoc) -> ci.SourceDoc:
    if doc.type != "canvas":
        return doc
    body = _NODE_ID_RE.sub(" ", doc.body)
    body = _TITLE_PREFIX_RE.sub(" ", body)
    body = " ".join(body.split())
    return replace(doc, body=body)


def _set_extras(enabled: bool) -> None:
    if enabled:
        ci._GLOSSARY.clear()
        ci._GLOSSARY.update(_ORIGINAL_GLOSSARY)
        ci._TYPE_HINTS.clear()
        ci._TYPE_HINTS.update(_ORIGINAL_HINTS)
        ci.query_shape_boosts = _ORIGINAL_SHAPE
    else:
        ci._GLOSSARY.clear()
        ci._TYPE_HINTS.clear()
        ci.query_shape_boosts = lambda _query: {}


def _position(
    index: ContentIndex, query: str, expect: list[str]
) -> tuple[int | None, list[str]]:
    raw = index.components(query)
    ranked = ContentIndex.rank_with_weights(raw, DEFAULT_WEIGHTS)
    ids = [item["doc"]["id"] for item, _score in ranked]
    for position, doc_id in enumerate(ids, 1):
        if doc_id in expect:
            return position, ids[:5]
    return None, ids[:5]


def main() -> int:
    docs = list(iter_source_docs())
    before_docs = [_strip_canvas_body(doc) for doc in docs]
    tmp = Path(tempfile.mkdtemp(prefix="mg-gap-ablation-"))
    before = ContentIndex(tmp / "before", weights=DEFAULT_WEIGHTS)
    after = ContentIndex(tmp / "after", weights=DEFAULT_WEIGHTS)
    try:
        before.build(full=True, docs=before_docs)
        after.build(full=True, docs=docs)
        rows: list[dict[str, Any]] = []
        for probe in PROBES:
            _set_extras(False)
            before_pos, before_top5 = _position(before, probe["query"], probe["expect"])
            _set_extras(True)
            after_pos, after_top5 = _position(after, probe["query"], probe["expect"])
            rows.append(
                {
                    **probe,
                    "beforePosition": before_pos,
                    "afterPosition": after_pos,
                    "beforeTop5": before_top5,
                    "afterTop5": after_top5,
                    "moved": before_pos != after_pos,
                }
            )
    finally:
        _set_extras(True)
        before.close()
        after.close()
        shutil.rmtree(tmp, ignore_errors=True)

    payload = {
        "note": (
            "同一文档快照、两份临时索引；before 剥掉画布节点 id/标题并关闭术语表、"
            "类型先验、形态提权；after 全开。权重固定为 DEFAULT_WEIGHTS。"
        ),
        "probes": rows,
    }
    ARTIFACT_DIR.mkdir(parents=True, exist_ok=True)
    (ARTIFACT_DIR / "gap-ablation-2026-11-15.json").write_text(
        json.dumps(payload, ensure_ascii=False, indent=2), encoding="utf-8"
    )

    def label(position: int | None) -> str:
        return "未进前5" if position is None else f"第 {position} 位"

    lines = [
        "# 三类检索缺口 · 最小前后对照（2026-11-15）",
        "",
        payload["note"],
        "",
        "| 缺口 | 查询 | 修复前 | 修复后 | 是否变化 |",
        "|---|---|---|---|---|",
    ]
    for row in rows:
        lines.append(
            f"| {row['gap']} | {row['query']} | {label(row['beforePosition'])} | "
            f"{label(row['afterPosition'])} | {'是' if row['moved'] else '否'} |"
        )
    lines += ["", "## 前 5 名明细（前 3 条）", ""]
    for row in rows:
        lines.append(f"- `{row['id']}` 修复前：{row['beforeTop5'][:3]}")
        lines.append(f"- `{row['id']}` 修复后：{row['afterTop5'][:3]}")
    (ARTIFACT_DIR / "gap-ablation-2026-11-15.md").write_text(
        "\n".join(lines) + "\n", encoding="utf-8"
    )
    print("\n".join(lines))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
