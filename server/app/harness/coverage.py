"""产物登记 + 覆盖边界表（设计稿 §6，Marguerite 版）。

每个需求登记产物，分阶段计数；覆盖率诚实写四张表：

1. 可触发能力覆盖率——已验证的能力 / 全部能力；
2. 业务主流流程覆盖率——已验证的主流流程 / 全部主流流程；
3. 未纳入本轮项——逐条写原因；
4. 未覆盖项交接——逐条写明未测原因，交接独立测试。

没有数字就写“未测”，不编百分比；独立 harness 的数字（如 58/58）
是独立 harness 数字，不是仓库级验证，表里必须注明来源。
"""

from __future__ import annotations

from dataclasses import dataclass, field


@dataclass
class CoverageBoundaryTable:
    """一张需求的覆盖边界表。四张表缺一不可，否则不算交付完成。"""

    requirement_id: str
    # 表 1：可触发能力（能力名 → 是否已验证）。
    capabilities: dict[str, bool] = field(default_factory=dict)
    # 表 2：业务主流流程（流程名 → 是否已验证）。
    flows: dict[str, bool] = field(default_factory=dict)
    # 表 3：未纳入本轮项（项 → 原因）。
    excluded: dict[str, str] = field(default_factory=dict)
    # 表 4：未覆盖项交接（项 → 未测原因）。
    handover: dict[str, str] = field(default_factory=dict)
    # 数字来源说明，如 "独立 harness（vitest）" 或 "仓库级 typecheck"。
    evidence_source: str = "未注明"

    def capability_coverage(self) -> tuple[int, int]:
        done = sum(1 for v in self.capabilities.values() if v)
        return done, len(self.capabilities)

    def flow_coverage(self) -> tuple[int, int]:
        done = sum(1 for v in self.flows.values() if v)
        return done, len(self.flows)

    def uncovered_capabilities(self) -> list[str]:
        return [k for k, v in self.capabilities.items() if not v]

    def uncovered_flows(self) -> list[str]:
        return [k for k, v in self.flows.items() if not v]

    def is_complete(self) -> bool:
        """四张表是否都填了：能力与流程至少各一项，未覆盖项必须交接。

        未覆盖的能力/流程若既不在 excluded 也不在 handover 里，就是
        漏记——不算交付完成。
        """
        if not self.capabilities or not self.flows:
            return False
        for name in self.uncovered_capabilities() + self.uncovered_flows():
            if name not in self.excluded and name not in self.handover:
                return False
        return True

    def to_dict(self) -> dict:
        done_c, total_c = self.capability_coverage()
        done_f, total_f = self.flow_coverage()
        return {
            "requirement_id": self.requirement_id,
            "capability_coverage": f"{done_c}/{total_c}",
            "flow_coverage": f"{done_f}/{total_f}",
            "uncovered_capabilities": self.uncovered_capabilities(),
            "uncovered_flows": self.uncovered_flows(),
            "excluded": self.excluded,
            "handover": self.handover,
            "evidence_source": self.evidence_source,
            "complete": self.is_complete(),
        }
