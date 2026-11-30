"""管控闭环规则引擎（P5，2026-11-30）。

落点：``server/app/governance/``（与 ``server/app/guardian/`` 同级，
同为模型无关 / 业务无关的服务端模块；纯标准库核心 + FastAPI 路由）。

- ``rules``：规则常量（梯度 G0–G4、五条线信号定档、举报、信任分、
  审核状态机、F1–F6、熔断、重定价、负余额保护）。
- ``store``：SQLite 表与只追加 + 哈希链审计日志（五元组）。
- ``engine``：检测 → 分流 → 处置 → 复核 → 改进的执行层。
- ``router``：FastAPI 路由（后台 ``/api/v1/admin/*`` 与个人中心
  ``/api/v1/account/governance/*``），在 ``server/app/main.py`` 里
  挂载（与 ``billing_admin_router`` 同一写法，只加挂载、不改旧路由）。
- ``selfcheck``：纯标准库自检（``python3 selfcheck.py`` 可跑，不发网
  络请求、不读真实密钥、不碰计费与账本代码）。

诚实边界：L1 自动扫描代码尚未实现（设计稿 §10 H03），引擎只记录
附证据的四项核对结果，不伪造扫描；财务账本表（``mt_*``）尚未实现，
引擎不写账本，只实现 §6 的接口口径（纯函数）；舆情监测无数据源，
引擎只实现 N1/N2/N3 分级联动判定，不监测。
"""

from __future__ import annotations

from .rules import RULEBOOK_VERSION

__all__ = ["RULEBOOK_VERSION"]
