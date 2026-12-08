"""超脑 SuperBrain 服务端包（Phase 1）。

设计稿 ``design.md`` §4 分工：
A1 探针 / A2 诊断器 / A3 维护器 / A7 完整性（core 路）、
A4 防御器（defense 路）、A5 追踪器 / A6 证据库（evidence 路）、
A8 告警 + 扩展 token + kill-switch（console 路）、
专属自定义模型接口 + 顾问模式（models 路）。

包入口只做惰性重导出（PEP 562 ``__getattr__``）：``import
app.superbrain`` 本身不 import 任何子模块，各路模块保持自包含、
互不 import；取用某个符号时才按需加载对应子模块。
这与桥头 ``server/app/guardian/__init__.py`` 的重导出惯例一致，
但避开了它那种 import 即全量加载的耦合（任一子模块 import 失败
都不会拖垮整个包的 import）。

各路子模块一律用子模块路径 import（例如
``from app.superbrain.defense import DefenseConfig``），包级符号
只是便利重导出，不作任何模块的依赖。
"""

from __future__ import annotations

__version__ = "0.1.0"

_LAZY_EXPORTS = {
    "DefenseConfig": ".defense",
    "DefenseEngine": ".defense",
    "RequestTracingMiddleware": ".tracing",
    "get_request_id": ".tracing",
    "create_evidence_router": ".evidence_api",
}

__all__ = ["__version__", *sorted(_LAZY_EXPORTS)]


def __getattr__(name: str):
    module_name = _LAZY_EXPORTS.get(name)
    if module_name is None:
        raise AttributeError(f"module {__name__!r} has no attribute {name!r}")
    import importlib

    module = importlib.import_module(module_name, __package__)
    value = getattr(module, name)
    globals()[name] = value  # 缓存，后续访问不再走 __getattr__
    return value


def __dir__():
    return sorted(__all__)
