"""一键探测框架（设计稿 §4.6）。

Noah 填四项（模型 API / 接入地址 / 协议选择 / 模型名称）→ 点“探测”
→ 逐项打勾：连通性 + 最小调用 + 能力核对。

诚实边界：
- 没有配置模型时返回“未配置”，不发真实请求、不伪造通过。
- 探测本身不发真实请求：本骨架阶段 ``probe_configuration()`` 只做
  配置完整性检查与能力核对；真实的连通性/最小调用探测须在 Noah 配好
  模型后、由部署方的运行时另行执行（走 adapters.call），并把逐项结果
  写回本报告结构。
- 探测通过后可选“先切一个低风险任务类型验证 24 小时”再全量；
  全程老配置保留，一键可回滚（回滚由 registry.record_change 的版本记录支撑）。
"""

from __future__ import annotations

from dataclasses import dataclass, field
from enum import Enum
from typing import Optional

from .contract import CapabilityNeed
from .registry import ModelRegistry


class ProbeStatus(str, Enum):
    PASS = "pass"
    FAIL = "fail"
    NOT_CONFIGURED = "not_configured"  # 未配置：不发请求、不判失败
    NOT_RUN = "not_run"  # 骨架阶段：需运行时真实探测，尚未执行


@dataclass
class ProbeItem:
    name: str  # 如 connectivity / minimal_call / capability_check
    status: ProbeStatus
    detail: str


@dataclass
class ProbeReport:
    model_id: str
    items: list[ProbeItem] = field(default_factory=list)
    overall: ProbeStatus = ProbeStatus.NOT_RUN

    def summarize(self) -> str:
        parts = [f"{i.name}: {i.status.value}（{i.detail}）" for i in self.items]
        return f"探测 {self.model_id} [{self.overall.value}]\n" + "\n".join(parts)


def probe_configuration(registry: ModelRegistry, model_id: str,
                        needs: Optional[CapabilityNeed] = None) -> ProbeReport:
    """对一个已注册模型的配置做探测（骨架阶段：不发真实请求）。

    三项：
    1. 连通性：只检查 base_url 与凭证引用是否已填；未填 → 未配置。
       真实连通性探测待运行时执行。
    2. 最小调用：骨架阶段标记为 NOT_RUN（需运行时真实调用一次轻量请求）。
    3. 能力核对：注册表调用前校验；不满足 → fail，并列出缺失项。
    """
    model = registry.models.get(model_id)
    if model is None:
        return ProbeReport(model_id=model_id, overall=ProbeStatus.NOT_CONFIGURED,
                           items=[ProbeItem("model_registered", ProbeStatus.NOT_CONFIGURED,
                                            "模型未注册：请先在后台填四项并注册")])
    provider = registry.providers.get(model.provider_id)
    items: list[ProbeItem] = []
    if provider is None or not provider.base_url or not provider.credential_ref:
        items.append(ProbeItem("connectivity", ProbeStatus.NOT_CONFIGURED,
                               "未配置：接入地址或凭证引用缺失，未发真实请求"))
        items.append(ProbeItem("minimal_call", ProbeStatus.NOT_CONFIGURED,
                               "未配置：未发真实请求"))
        items.append(ProbeItem("capability_check", ProbeStatus.NOT_CONFIGURED,
                               "未配置：能力核对须先完成配置"))
        return ProbeReport(model_id=model_id, overall=ProbeStatus.NOT_CONFIGURED,
                           items=items)
    items.append(ProbeItem("connectivity", ProbeStatus.NOT_RUN,
                           "待运行时探测：配置已填，尚未执行真实连通性检查"))
    items.append(ProbeItem("minimal_call", ProbeStatus.NOT_RUN,
                           "待运行时探测：配置已填，尚未执行最小调用"))
    if needs is not None:
        missing = registry.check_call(model_id, needs)
        if missing:
            items.append(ProbeItem("capability_check", ProbeStatus.FAIL,
                                   f"能力不满足：缺失 {', '.join(missing)}"))
        else:
            items.append(ProbeItem("capability_check", ProbeStatus.PASS,
                                   "注册表能力核对通过"))
    else:
        stale = model.capabilities.is_stale()
        items.append(ProbeItem(
            "capability_check",
            ProbeStatus.FAIL if stale else ProbeStatus.PASS,
            "能力快照已过期，标“未核实”" if stale else "能力快照在有效期内"))
    overall = ProbeStatus.PASS
    for item in items:
        if item.status == ProbeStatus.FAIL:
            overall = ProbeStatus.FAIL
            break
        if item.status in (ProbeStatus.NOT_RUN, ProbeStatus.NOT_CONFIGURED):
            overall = ProbeStatus.NOT_RUN
    return ProbeReport(model_id=model_id, items=items, overall=overall)
