"""GELab-Zero 纯标准库自检（不依赖 FastAPI，可在无后端环境跑）。

用法（在仓库根目录，或把 staging 的 workbench/backend 加进 PYTHONPATH 后）：
    python -m marguerite_workbench.gelab.selfcheck

检查项（与任务书一一对应）：
1. 配置读写：默认未启用；环境变量能改 provider / endpoint / model；
   非法 provider / 非法 device 能被 validate() 揪出；模型名不是已核实
   的预览版标识时报问题。
2. 状态探测三档：未配置 → not_configured；已配置但 endpoint 不可达 →
   unreachable；endpoint 可达且模型在列表中 → ready（用注入的假 HTTP
   getter，不发真实请求）；模型不在列表中 → unreachable。
3. 任务提交未配置时诚实返回：未配置提交 → status=not_connected 且
   state=draft；空任务描述 → 校验报错；就绪 + 有设备 → queued 占位，
   且 queued 的任务绝不声称已执行。
4. MCP：未配地址 → not_connected；配了地址 → not_verified（不发请求）；
   工具清单为空（未核对，不编造）。

退出码：全过 0；任一失败 1。
"""

from __future__ import annotations

import os
import sys

# 自检要能直接跑：把包的父目录（workbench/backend）加进 sys.path。
# 在仓库里跑 pytest 时不需要这一段；单文件自检时需要。
_PARENT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
if _PARENT not in sys.path:
    sys.path.insert(0, _PARENT)

from marguerite_workbench.gelab import config as config_mod  # noqa: E402
from marguerite_workbench.gelab import mcp as mcp_mod  # noqa: E402
from marguerite_workbench.gelab import service as service_mod  # noqa: E402
from marguerite_workbench.gelab import tasks as tasks_mod  # noqa: E402


def _check(name: str, cond: bool, detail: str = "") -> bool:
    print(("PASS " if cond else "FAIL ") + name + (f" — {detail}" if detail and not cond else ""))
    return cond


def _fake_tags(models: list[str]):
    def _get(url: str):
        assert url.endswith("/api/tags"), url
        return {"models": [{"name": name} for name in models]}
    return _get


def _fake_unreachable(url: str):
    return None


def main() -> int:
    ok = True

    # -- 1. 配置读写 ---------------------------------------------------------
    for key in ("MARGUERITE_GELAB_ENABLED", "MARGUERITE_GELAB_PROVIDER",
                "MARGUERITE_GELAB_ENDPOINT", "MARGUERITE_GELAB_MODEL",
                "MARGUERITE_GELAB_DEVICE", "MARGUERITE_GELAB_MCP_URL"):
        os.environ.pop(key, None)
    cfg = config_mod.load_config()
    ok &= _check("配置默认未启用", cfg.enabled is False)
    ok &= _check("配置默认 provider=ollama", cfg.provider == "ollama")
    ok &= _check("配置默认模型是已核实预览版",
                 cfg.model == "stepfun-ai/GELab-Zero-4B-preview")
    ok &= _check("配置默认自洽（未启用时无问题）", cfg.validate() == [])

    os.environ["MARGUERITE_GELAB_PROVIDER"] = "vllm"
    os.environ["MARGUERITE_GELAB_ENDPOINT"] = "http://localhost:8000"
    cfg2 = config_mod.load_config()
    ok &= _check("环境变量改 provider/endpoint 生效",
                 cfg2.provider == "vllm" and cfg2.endpoint == "http://localhost:8000")
    os.environ.pop("MARGUERITE_GELAB_PROVIDER", None)
    os.environ.pop("MARGUERITE_GELAB_ENDPOINT", None)

    bad = config_mod.GelabConfig(enabled=True, provider="nope", device="nope")
    ok &= _check("非法 provider/device 被 validate 揪出", len(bad.validate()) == 2,
                 str(bad.validate()))
    wrong_model = config_mod.GelabConfig(
        enabled=True, model="someone-else/GELab-Zero-4B")
    ok &= _check("模型名不是已核实预览版时报问题",
                 any("预览版" in p for p in wrong_model.validate()))

    # -- 2. 状态探测三档 -----------------------------------------------------
    os.environ.pop("MARGUERITE_GELAB_ENABLED", None)
    st = service_mod.probe(config_mod.load_config())
    ok &= _check("未配置 → not_configured",
                 st.overall == service_mod.GelabOverall.NOT_CONFIGURED, st.detail)

    os.environ["MARGUERITE_GELAB_ENABLED"] = "1"
    cfg_on = config_mod.load_config()
    st = service_mod.probe(cfg_on, http_get_json=_fake_unreachable)
    ok &= _check("endpoint 不可达 → unreachable",
                 st.overall == service_mod.GelabOverall.UNREACHABLE
                 and st.ollama_reachable is False, st.detail)
    st = service_mod.probe(cfg_on, http_get_json=_fake_tags(["other-model:latest"]))
    ok &= _check("模型不在列表中 → unreachable",
                 st.overall == service_mod.GelabOverall.UNREACHABLE
                 and st.model_present is False, st.detail)
    st = service_mod.probe(
        cfg_on, http_get_json=_fake_tags(
            ["stepfun-ai/GELab-Zero-4B-preview:latest"]),
        adb_lister=lambda: ["emulator-5554"])
    ok &= _check("可达且模型在列 → ready",
                 st.overall == service_mod.GelabOverall.READY
                 and st.model_present is True, st.detail)
    ok &= _check("默认不执行 ADB 命令（未注入 lister 时未接通）",
                 service_mod.probe_adb().status == "not_connected")
    os.environ.pop("MARGUERITE_GELAB_ENABLED", None)

    # -- 3. 任务提交 ---------------------------------------------------------
    queue = tasks_mod.TaskQueue()
    os.environ.pop("MARGUERITE_GELAB_ENABLED", None)
    sub = queue.submit(instruction="打开设置", config=config_mod.load_config(),
                       status=service_mod.probe(config_mod.load_config()))
    ok &= _check("未配置提交 → not_connected + draft",
                 sub.status == "not_connected"
                 and sub.state == tasks_mod.TaskState.DRAFT, sub.detail)
    try:
        queue.submit(instruction="   ", config=config_mod.load_config(),
                     status=service_mod.probe(config_mod.load_config()))
        ok &= _check("空任务描述应校验报错", False)
    except ValueError:
        ok &= _check("空任务描述应校验报错", True)
    os.environ["MARGUERITE_GELAB_ENABLED"] = "1"
    ready = service_mod.probe(
        config_mod.load_config(),
        http_get_json=_fake_tags(["stepfun-ai/GELab-Zero-4B-preview:latest"]),
        adb_lister=lambda: ["emulator-5554"])
    sub = queue.submit(instruction="打开设置", config=config_mod.load_config(),
                       status=ready)
    ok &= _check("就绪 + 有设备 → queued 占位",
                 sub.status == "queued" and sub.id.startswith("gelab-"), sub.detail)
    ok &= _check("queued 回执写明未执行", "未执行" in sub.detail, sub.detail)
    os.environ.pop("MARGUERITE_GELAB_ENABLED", None)

    # -- 4. MCP --------------------------------------------------------------
    os.environ.pop("MARGUERITE_GELAB_MCP_URL", None)
    m = mcp_mod.mcp_status(config_mod.load_config())
    ok &= _check("MCP 未配地址 → not_connected",
                 m["status"] == "not_connected")
    ok &= _check("MCP 工具清单为空（未核对，不编造）",
                 m["known_tools"] == [])
    os.environ["MARGUERITE_GELAB_MCP_URL"] = "http://localhost:8931/mcp"
    m = mcp_mod.mcp_status(config_mod.load_config())
    ok &= _check("MCP 配了地址 → not_verified（不发请求）",
                 m["status"] == "not_verified")
    ok &= _check("高隐私模式默认开启",
                 m["privacy_mode"] == "high")
    os.environ.pop("MARGUERITE_GELAB_MCP_URL", None)

    print(f"\nselfcheck: {'全部通过' if ok else '有失败项'}")
    return 0 if ok else 1


if __name__ == "__main__":
    raise SystemExit(main())
