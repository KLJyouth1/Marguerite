"""联网 research endpoint.

When ``SERPER_API_KEY`` (or ``UNIV_SEARCH_KEY``) is configured, performs a real
web search via the Serper API.  Otherwise it degrades gracefully to a local-KB
search and clearly labels the response as an offline fallback.  It must never
crash offline (Bloom R-rule: no swallow, log + fallback).
"""

from __future__ import annotations

from hashlib import sha256
import logging
import os
from typing import Optional

from marguerite_workbench.research_quality import screen
from marguerite_workbench.models import ResearchResult

logger = logging.getLogger("marguerite.research")

ENV_SERPER = "SERPER_API_KEY"
ENV_UNIV_SEARCH = "UNIV_SEARCH_KEY"
SERPER_URL = "https://google.serper.dev/search"
MODES = ("legacy", "offline", "layered", "academic", "code", "outline")

# Local KB handle is injected at call time (avoids an import cycle with api.py).
_KB = None


def set_kb(kb) -> None:
    global _KB
    _KB = kb


def _serper_key() -> Optional[str]:
    return os.environ.get(ENV_SERPER) or os.environ.get(ENV_UNIV_SEARCH)


def _serper_search(query: str, api_key: str) -> list[dict]:
    import httpx  # lazy (optional dep)

    resp = httpx.post(
        SERPER_URL,
        headers={"X-API-KEY": api_key, "Content-Type": "application/json"},
        json={"q": query, "gl": "cn", "hl": "zh-cn"},
        timeout=30,
    )
    resp.raise_for_status()
    data = resp.json()
    results: list[dict] = []
    for item in data.get("organic", [])[:8]:
        results.append({
            "title": item.get("title", ""),
            "url": item.get("link", ""),
            "snippet": (item.get("snippet") or item.get("description") or "")[:280],
        })
    return results


def text_digest(text):
    return sha256(text.encode("utf-8")).hexdigest()


def _local(query, kb):
    hits = kb.search(query, k=5) if kb is not None else []
    return [{"title": h["title"], "url": f"local://kb/{h['chunk_id']}", "snippet": h["text"][:280],
             "origin_key": f"kb:{h['chunk_id']}", "locator": {"chunk_id": h["chunk_id"], "doc_id": h["doc_id"],
             "source": h["source"], "sha256": text_digest(h["text"])}} for h in hits]


def research(query: str, *, mode="legacy", kb=None, history=None) -> ResearchResult:
    kb = _KB if kb is None else kb
    report = ResearchResult(query=query)

    def collect(name, layer, kind, fetch):
        source = {"source": name, "layer": layer, "count": 0}
        report.sources.append(source)
        try:
            rows = fetch()
            report.results.extend(dict(row, source=name, layer=layer, content_kind=kind) for row in rows)
            source.update(status="ok" if rows else "empty", count=len(rows))
        except Exception as exc:
            source.update(status="failed", error=type(exc).__name__)
            response = getattr(exc, "response", None)
            if response is not None:
                source["http_status"] = response.status_code
            logger.warning("research source %s failed (%s)", name, source["error"])
        return source

    key = _serper_key()
    if mode == "legacy" and key:
        collect("serper", "web", "index", lambda: _serper_search(query, key))

    collect("kb", "local", "original_excerpt", lambda: _local(query, kb))
    if mode in ("layered", "academic", "code"):
        from marguerite_workbench import research_sources as public

        sources = [(public.pubmed, "literature"), (public.arxiv, "literature")] if mode != "code" else []
        if mode != "academic":
            sources.append((public.github, "repository"))
        for fetch, layer in sources:
            collect(fetch.__name__, layer, "index", lambda: fetch(query))
        report.portals.append({"title": "MIT DSpace", "url": "https://dspace.mit.edu/", "access": "official_portal"})

    evidence = screen(report.results)
    live_count = len(report.results)
    if history is not None:
        def leads():
            return [{"title": str(row.get("title") or "历史线索"), "url": str(row.get("url") or ""),
                     "snippet": str(row.get("snippet") or ""), "evidence_kind": "history",
                     "quality": {"decision": "lead", "reason": "项目历史选项，需重新核对原文。"}}
                    for row in history.selected_evidence()]
        collect("history", "history", "history", leads)
    failed = [s["source"] for s in report.sources if s["status"] == "failed"]
    if failed:
        report.status = "partial" if live_count else "failed"
        message = "检索失败来源：" + ", ".join(failed)
    elif mode == "offline" or (mode == "legacy" and not key):
        report.status = "offline"
        message = "[离线] 仅检索本地知识库"
    else:
        report.status = "ok" if live_count or mode == "outline" else "empty"
        message = "检索结果"
    summary = "\n".join(f"[{r['reference_id']}] {r['title']} — {r['snippet']}" for r in evidence)
    if mode == "outline":
        message += f"\n研究提纲：{query}\n1. 界定问题与比较范围。\n2. 核对以下材料的原文与方法。\n3. 列出分歧与待补证据。"
    report.synthesized = message + "\n" + (summary or "缺少可定位的原文，暂不形成实证结论。")
    return report
