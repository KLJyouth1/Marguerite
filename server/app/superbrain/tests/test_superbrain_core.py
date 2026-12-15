"""超脑 Phase 1 隔离桩测试（纯逻辑，不发真实网络、不读真实凭据）。

跑法（仓库根或任意目录）：
    python3 server/app/superbrain/tests/test_superbrain_core.py

- A1/A2/A3/A7 的纯逻辑：直接跑 superbrain.selfcheck_ext 的 18 项检查
  （sb1–sb18），与 guardian/selfcheck.py §16 是同一批检查。
- router.py：本地无 FastAPI 时用最小桩（APIRouter/Depends/Request/
  HTTPException + pydantic BaseModel/Field）代替真实 FastAPI，只验证
  路由注册（路径齐全、只挂本路）与 /api/version 的 unknown 诚实口径，
  不验证真实 HTTP 服务。
"""

from __future__ import annotations

import os
import sys
import types
from pathlib import Path

HERE = Path(__file__).resolve()
APP_DIR = HERE.parents[2]  # .../server/app
STAGING_APP = str(APP_DIR)

failures: list[str] = []
passes: list[str] = []


def check(name: str, cond: bool, detail: str = "") -> None:
    if cond:
        passes.append(name)
        print(f"  PASS {name}")
    else:
        failures.append(name)
        print(f"  FAIL {name} {detail}")


def main() -> int:
    sys.path.insert(0, STAGING_APP)

    # -- 1. 18 项纯逻辑检查（与 selfcheck.py §16 同一批） -------------------
    print("== 1. superbrain 自检扩展 sb1–sb18 ==")
    from superbrain import selfcheck_ext
    passed, failed = selfcheck_ext.run_superbrain_checks()
    for name in passed:
        check(name, True)
    for name in failed:
        check(name.split("（")[0], False, name)

    # -- 2. 路由桩测试 -------------------------------------------------------
    print("== 2. router.py（FastAPI 桩） ==")
    try:
        import fastapi  # noqa: F401
        import pydantic  # noqa: F401
        has_real = True
    except ImportError:
        has_real = False
    if not has_real:
        _install_fastapi_stubs()
    # 把 superbrain 包挂到 fake `app` 包下，使 `from ..auth import ...`
    # 走桩（仓库里则是真实 app.auth）。
    _install_app_package()
    import app.superbrain.router as router_mod  # noqa: E402

    routes = [(r.path, sorted(r.methods)) for r in router_mod.router.routes]
    paths = [p for p, _ in routes]
    for expected in ("/api/superbrain/health", "/api/superbrain/health/run",
                     "/api/superbrain/diagnose", "/api/superbrain/maintenance/status",
                     "/api/superbrain/maintenance/cleanup-plan",
                     "/api/superbrain/maintenance/cleanup",
                     "/api/superbrain/maintenance/restart-plan",
                     "/api/superbrain/integrity/status", "/api/superbrain/agents"):
        check(f"route-{expected}", expected in paths)
    check("route-no-other-lane",
          not any(seg in p for p in paths
                  for seg in ("defense", "tracing", "incident", "alerting", "extension")))
    version_routes = [(r.path, sorted(r.methods))
                      for r in router_mod.version_router.routes]
    check("route-version", ("/api/version", ["GET"]) in version_routes)

    # /api/version：无 SHA 时写 unknown，不编造。
    for key in ("MARGUERITE_COMMIT_SHA", "GIT_COMMIT_SHA", "MARGUERITE_BUILD_TIME",
                "MARGUERITE_VERSION"):
        os.environ.pop(key, None)
    fake_request = types.SimpleNamespace(app=types.SimpleNamespace(
        state=types.SimpleNamespace(superbrain={})))
    info = router_mod.api_version(fake_request)
    check("version-unknown-honest",
          info["commit_sha"] == "unknown" and info["build_time"] is None)

    # get_store：未接线 → 空 dict（各接口据此报“未接通”）。
    check("get-store-unwired", router_mod.get_store(fake_request) == {})

    print(f"\n通过 {len(passes)} 项，失败 {len(failures)} 项")
    if failures:
        print("失败项：" + ", ".join(failures))
        return 1
    print("全部通过。")
    return 0


def _install_fastapi_stubs() -> None:
    """最小 FastAPI/pydantic 桩：只够 import router.py 并记录路由。"""
    fastapi = types.ModuleType("fastapi")

    class HTTPException(Exception):
        def __init__(self, status_code: int, detail: str = ""):
            super().__init__(detail)
            self.status_code = status_code
            self.detail = detail

    class Request:  # noqa: D101 - 桩
        pass

    def Depends(dep):  # noqa: N802 - 与 FastAPI 同名
        return dep

    class Route:
        def __init__(self, path, methods):
            self.path = path
            self.methods = methods

    class APIRouter:
        def __init__(self, prefix: str = "", tags=None):
            self.prefix = prefix
            self.tags = tags or []
            self.routes: list[Route] = []

        def _add(self, method: str, path: str):
            def deco(fn):
                self.routes.append(Route(self.prefix + path, [method]))
                return fn
            return deco

        def get(self, path: str):
            return self._add("GET", path)

        def post(self, path: str):
            return self._add("POST", path)

    fastapi.APIRouter = APIRouter
    fastapi.Depends = Depends
    fastapi.HTTPException = HTTPException
    fastapi.Request = Request
    sys.modules["fastapi"] = fastapi

    pydantic = types.ModuleType("pydantic")

    class BaseModel:
        def __init__(self, **kwargs):
            for key, value in kwargs.items():
                setattr(self, key, value)

    def Field(default=None, default_factory=None, **kwargs):  # noqa: N802
        if default_factory is not None:
            return default_factory()
        return default

    pydantic.BaseModel = BaseModel
    pydantic.Field = Field
    sys.modules["pydantic"] = pydantic


def _install_app_package() -> None:
    """fake `app` 包：__path__ 指向 staging 的 server/app，使
    `import app.superbrain.*` 的相对 import（..auth / ..guardian）
    能解析；auth/errors 不存在时由 router.py 内的 try/except 兜底。"""
    if "app" in sys.modules:
        return
    pkg = types.ModuleType("app")
    pkg.__path__ = [STAGING_APP]
    sys.modules["app"] = pkg


if __name__ == "__main__":
    raise SystemExit(main())
