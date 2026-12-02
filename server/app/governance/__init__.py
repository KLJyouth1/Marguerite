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

- ``l1scan``：服务端 L1 自动扫描器（D-08，2026-11-30；纯标准库）：
  manifest 校验 + 密钥扫描 + 附带的测试报告核验，结果经
  ``engine.run_l1_scan`` 走同一 ``l1_screen`` 入口记录，失败直接拒、
  不进人工队列；逐项详情存 ``gv_l1_scans``，``GET .../l1`` 可查。

诚实边界：财务账本表（``mt_*``）尚未实现，引擎不写账本，只实现 §6
的接口口径（纯函数）；舆情监测无数据源，引擎只实现 N1/N2/N3 分级
联动判定，不监测。用户删除（DELETE）未实现：删号不可逆，需 Noah
单独确认；组织成员移除只退群，不删号。
"""

from __future__ import annotations

from .rules import RULEBOOK_VERSION

__all__ = ["RULEBOOK_VERSION"]
