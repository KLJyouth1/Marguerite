"""快层：外部记忆（秒级生效、永不遗忘、可撤销）+ 抗幻觉闸门。

互补学习系统（海马体快记 + 皮层慢内化）的快层。零算力、即时生效；
带**抗幻觉闸门**：无出处一律拒绝入库，数值无证据一律拒绝入库——
否则记忆会变成幻觉放大器（设计稿明确警告）。
"""

from __future__ import annotations

import hashlib
import json
import re
from dataclasses import asdict, dataclass
from typing import Optional

#: 内容最短长度闸门：太短的“记忆”无法校验且检索价值极低（设计稿实测 17 字
#: 未过 20 字闸门的案例）。
MIN_CONTENT_CHARS: int = 20

_NUM_RE = re.compile(r"\d+(?:\.\d+)?")


class KnowledgeGateError(ValueError):
    """入库被抗幻觉闸门拒绝；``reason`` 说明是哪一道闸门。"""

    def __init__(self, reason: str) -> None:
        super().__init__(reason)
        self.reason = reason


@dataclass(frozen=True)
class KnowledgeEntry:
    """一条经校验的外部记忆。``source`` 是入库的硬前提（无出处不入库）。"""

    id: str
    content: str
    source: str
    tags: tuple[str, ...] = ()
    revoked: bool = False

    @property
    def numeric_claims(self) -> tuple[str, ...]:
        return tuple(_NUM_RE.findall(self.content))


class KnowledgeStore:
    """进程内外部记忆；支持 JSON 导入/导出做持久化。"""

    def __init__(self, entries: Optional[Mapping[str, KnowledgeEntry]] = None) -> None:
        self._entries: dict[str, KnowledgeEntry] = dict(entries or {})

    # ------------------------------------------------------------------ 写入
    def add(self, content: str, source: str, tags: tuple[str, ...] = ()) -> KnowledgeEntry:
        """经抗幻觉闸门入库；同一 (content, source) 幂等返回已有条目。"""
        content = content.strip()
        source = source.strip()
        if not source:
            raise KnowledgeGateError("无出处：source 为空，拒绝入库（无出处不入库）")
        if len(content) < MIN_CONTENT_CHARS:
            raise KnowledgeGateError(
                f"内容过短（{len(content)} < {MIN_CONTENT_CHARS} 字），拒绝入库"
            )
        numbers = set(_NUM_RE.findall(content))
        unbacked = [n for n in numbers if n not in source]
        if unbacked:
            raise KnowledgeGateError(
                f"数值无证据：{unbacked} 未出现在出处文本中，拒绝入库"
            )
        entry_id = self._id_of(content, source)
        existing = self._entries.get(entry_id)
        if existing is not None and not existing.revoked:
            return existing
        entry = KnowledgeEntry(
            id=entry_id, content=content, source=source, tags=tuple(tags)
        )
        self._entries[entry_id] = entry
        return entry

    def revoke(self, entry_id: str) -> bool:
        """撤销一条记忆（可撤销是快层的硬要求）；返回是否真的撤销了。"""
        entry = self._entries.get(entry_id)
        if entry is None or entry.revoked:
            return False
        self._entries[entry_id] = KnowledgeEntry(
            id=entry.id,
            content=entry.content,
            source=entry.source,
            tags=entry.tags,
            revoked=True,
        )
        return True

    # ------------------------------------------------------------------ 读取
    def search(self, query: str, limit: int = 5) -> list[KnowledgeEntry]:
        """按关键词重叠检索（跳过已撤销条目）；命中数排序，稳定输出。

        中文查询没有空格分词，因此额外用字符 2-gram 重叠兜底打分。
        """
        query_l = query.lower()
        terms = [t for t in query_l.split() if t]
        query_grams = {query_l[i : i + 2] for i in range(len(query_l) - 1)}
        scored: list[tuple[float, str, KnowledgeEntry]] = []
        for entry in self._entries.values():
            if entry.revoked:
                continue
            haystack = f"{entry.content} {' '.join(entry.tags)}".lower()
            hits = float(sum(1 for term in terms if term in haystack))
            if hits == 0.0 and query_grams:
                entry_grams = {haystack[i : i + 2] for i in range(len(haystack) - 1)}
                overlap = len(query_grams & entry_grams)
                if overlap:
                    hits = overlap / len(query_grams)  # 0~1 的重叠率
            if hits > 0:
                scored.append((hits, entry.id, entry))
        scored.sort(key=lambda item: (-item[0], item[1]))
        return [entry for _, _, entry in scored[:limit]]

    def get(self, entry_id: str) -> Optional[KnowledgeEntry]:
        return self._entries.get(entry_id)

    def __len__(self) -> int:
        return sum(1 for e in self._entries.values() if not e.revoked)

    # ------------------------------------------------------------------ 持久化
    def dump(self) -> str:
        """导出 JSON（含已撤销条目，保持可审计）。"""
        return json.dumps(
            [asdict(e) for e in sorted(self._entries.values(), key=lambda e: e.id)],
            ensure_ascii=False,
            indent=2,
        )

    @classmethod
    def load(cls, raw: str) -> "KnowledgeStore":
        data = json.loads(raw)
        entries = {
            item["id"]: KnowledgeEntry(
                id=item["id"],
                content=item["content"],
                source=item["source"],
                tags=tuple(item.get("tags", ())),
                revoked=bool(item.get("revoked", False)),
            )
            for item in data
        }
        return cls(entries)

    # ------------------------------------------------------------------ 内部
    @staticmethod
    def _id_of(content: str, source: str) -> str:
        digest = hashlib.sha256(f"{content}\n{source}".encode("utf-8")).hexdigest()
        return digest[:16]
