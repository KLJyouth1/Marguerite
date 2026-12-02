"""外部检索契约：主动求知回路的“上网”入口（可注入，测试不发真实请求）。"""

from __future__ import annotations

from dataclasses import dataclass
from typing import Callable, Sequence


@dataclass(frozen=True)
class SearchResult:
    """一次外部检索的条目：内容 + 出处（出处是入库的硬前提）。"""

    content: str
    source: str


#: 检索函数签名：query -> 条目列表；返回空列表表示查无结果。
SearchFn = Callable[[str], Sequence[SearchResult]]
