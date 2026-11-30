"""失败归因与回传（设计稿 §5）。

联调 / 生成失败先归因，再决定回传到哪。归因只有四类，猜不出来就
交给人（``needs-human``），绝不把“不知道”写成某一类：

- ``code`` 代码缺陷 → 回传实现任务，修复后复跑；
- ``env`` 环境问题 → 走部署 / 环境修复，不改业务代码，修复后复跑；
- ``requirements`` 需求不清 → 列为待决问题交给人，定好再继续；
- ``human-found`` 人工验证发现 → 回传实现任务，按真实数据复查验证。

回传台账：每条失败记录问题、归因类型、处置结果、是否闭环。
"""

from __future__ import annotations

from dataclasses import dataclass, field

ATTRIBUTIONS = ("code", "env", "requirements", "human-found")

ATTRIBUTION_LABELS = {
    "code": "代码缺陷",
    "env": "环境问题",
    "requirements": "需求不清",
    "human-found": "人工验证发现",
}

# 归因 → 回传去向（设计稿 §5 的表）。
ATTRIBUTION_ROUTES = {
    "code": "implementation",
    "env": "deployment",
    "requirements": "human",
    "human-found": "implementation",
}

ROUTE_LABELS = {
    "implementation": "回传实现任务，修复后复跑",
    "deployment": "走部署 / 环境修复，不改业务代码，修复后复跑",
    "human": "列为待决问题交给人，定好再继续",
}


@dataclass
class FailureRecord:
    """一条失败记录。``attribution`` 为空 = 尚未归因，不得回传。"""

    failure_id: str
    problem: str
    attribution: str | None = None
    route: str | None = None
    resolution: str | None = None
    closed: bool = False
    history: list[str] = field(default_factory=list)

    def attribute(self, attribution: str) -> None:
        """定归因，同时定出去向。非法归因抛错，不静默接受。"""
        if attribution not in ATTRIBUTIONS:
            raise ValueError(f"unknown attribution: {attribution!r}")
        self.attribution = attribution
        self.route = ATTRIBUTION_ROUTES[attribution]
        self.history.append(f"attributed:{attribution}")

    def resolve(self, resolution: str, *, rerun_passed: bool) -> None:
        """记处置结果。复跑通过才算闭环；没复跑通过不得写 closed。"""
        if self.attribution is None:
            raise ValueError("cannot resolve an unattributed failure")
        self.resolution = resolution
        self.closed = bool(rerun_passed)
        self.history.append(f"resolved:closed={self.closed}")

    def to_dict(self) -> dict:
        return {
            "failure_id": self.failure_id,
            "problem": self.problem,
            "attribution": self.attribution,
            "route": self.route,
            "resolution": self.resolution,
            "closed": self.closed,
            "history": self.history,
        }


def open_failures(records: list[FailureRecord]) -> list[FailureRecord]:
    """未闭环的失败（待办清单）。"""
    return [r for r in records if not r.closed]


def unattributed(records: list[FailureRecord]) -> list[FailureRecord]:
    """尚未归因的失败——必须先归因才能回传。"""
    return [r for r in records if r.attribution is None]
