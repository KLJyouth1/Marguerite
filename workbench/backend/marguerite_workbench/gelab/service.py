"""GELab-Zero 状态探测（Workbench 后端）。

只探测、不发真实推理、不执行真实操作：
- Ollama / vLLM endpoint：只发一次只读 GET（Ollama ``/api/tags``、
  vLLM ``/v1/models``），读“可达吗、模型在列表里吗”，不发任何推理请求。
- ADB 设备列表：本骨架默认**不执行**任何 ADB 命令（见 ``probe_adb`` 的
  说明）。调用方可注入一个 ``adb_lister``（例如 Windows 本机上已验证过的
  ``adb devices`` 封装）来提供真实设备列表；不注入就诚实返回
  ``not_connected``，绝不编一个假设备。

三档诚实状态（``overall``）：
- ``not_configured`` —— 未启用或配置自检不通过（配都没配好）。
- ``unreachable`` —— 已配置，但 endpoint 不可达 / 模型不存在 /
  探测本身失败（配好了但服务没起来）。
- ``ready`` —— endpoint 可达且模型在列表里（模型就绪；ADB 设备是
  单独的一栏，``devices`` 为空时任务仍不可提交，见 tasks.py）。

与 ``server/app/guardian/douyin.py`` 同一写法：状态机 + 占位 + 诚实未接通。
"""

from __future__ import annotations

import json
import urllib.error
import urllib.request
from dataclasses import dataclass, field
from datetime import datetime, timezone
from enum import Enum
from typing import Callable, Optional

from .config import GelabConfig

# 探测超时：状态探测不能拖垮面板，2 秒没回就按不可达算。
PROBE_TIMEOUT_S = 2.0


class GelabOverall(str, Enum):
    NOT_CONFIGURED = "not_configured"
    UNREACHABLE = "unreachable"
    READY = "ready"


@dataclass
class AdbProbe:
    """ADB 设备探测结果。默认不执行 ADB 命令，见 probe_adb。"""

    status: str  # "not_connected" | "connected" | "unknown"
    devices: list[str] = field(default_factory=list)  # 设备序列号（只记 id，不记型号以外的信息）
    detail: str = ""


@dataclass
class GelabStatus:
    overall: GelabOverall
    ollama_reachable: Optional[bool] = None  # None = 未探测（未配置）
    model_present: Optional[bool] = None     # None = 未探测（未配置/不可达）
    devices: list[str] = field(default_factory=list)
    adb_status: str = "not_connected"
    detail: str = ""
    checked_at: str = ""
    config_version: str = ""


def _http_get_json(url: str, *, timeout: float = PROBE_TIMEOUT_S) -> Optional[dict]:
    """一次只读 GET，读 JSON；任何失败返回 None（调用方按不可达处理）。"""
    request = urllib.request.Request(url, method="GET")
    try:
        with urllib.request.urlopen(request, timeout=timeout) as response:
            return json.loads(response.read().decode("utf-8"))
    except (urllib.error.URLError, urllib.error.HTTPError, TimeoutError,
            json.JSONDecodeError, OSError, ValueError):
        return None


def probe_endpoint(config: GelabConfig,
                   http_get_json: Callable[[str], Optional[dict]] = _http_get_json
                   ) -> tuple[Optional[bool], Optional[bool], str]:
    """探测推理 endpoint：返回 (可达与否, 模型在列表里与否, 说明)。

    Ollama 读 ``/api/tags`` 的 ``models[].name``；vLLM 读 ``/v1/models`` 的
    ``data[].id``。只读列表，不发推理。
    """
    base = config.endpoint.rstrip("/")
    if config.provider == "ollama":
        payload = http_get_json(f"{base}/api/tags")
        if payload is None:
            return False, None, f"Ollama endpoint 不可达：{config.endpoint}"
        names = [str(m.get("name", "")) for m in payload.get("models", [])
                 if isinstance(m, dict)]
        present = any(config.model in name or name.startswith(config.model)
                      for name in names)
        return True, present, (
            f"Ollama 可达，模型 {'已在列表中' if present else '不在列表中'}"
            f"（{config.model}；需 Noah 在本机拉取权重后才可用）" if present else
            f"Ollama 可达，但模型不在列表中：{config.model}（需先拉取权重）")
    payload = http_get_json(f"{base}/v1/models")
    if payload is None:
        return False, None, f"vLLM endpoint 不可达：{config.endpoint}"
    ids = [str(m.get("id", "")) for m in payload.get("data", [])
           if isinstance(m, dict)]
    present = config.model in ids
    return True, present, (
        f"vLLM 可达，模型 {'已在列表中' if present else '不在列表中'}"
        f"（{config.model}）")


def probe_adb(adb_lister: Optional[Callable[[], list[str]]] = None) -> AdbProbe:
    """ADB 设备列表探测。

    默认不执行任何 ADB 命令：本骨架不知道宿主有没有装 ADB、不知道
    ``adb`` 二进制在哪、在沙箱里执行外部命令本身就是风险；“绝不实现真实
    ADB 操作”是本次任务的红线。调用方（Windows 本机联调）可注入一个
    已验证过的 lister；不注入就诚实返回未接通。
    """
    if adb_lister is None:
        return AdbProbe(
            status="not_connected", devices=[],
            detail="ADB 未接通：本骨架不执行真实 ADB 命令；"
                   "需在 Windows 本机装好 ADB、手机开开发者模式 + USB 调试并授权后，"
                   "由联调层注入设备列表")
    try:
        devices = [str(d) for d in adb_lister()]
    except Exception as exc:  # 注入的 lister 出错也不伪装，直接报
        return AdbProbe(status="unknown", devices=[],
                        detail=f"ADB 设备列表读取失败：{exc}")
    if not devices:
        return AdbProbe(status="not_connected", devices=[],
                        detail="ADB 已通但未发现设备：请确认手机已连 USB、"
                               "已开 USB 调试并在手机上点“允许 USB 调试”")
    return AdbProbe(status="connected", devices=devices,
                    detail=f"已发现 {len(devices)} 台 ADB 设备")


def probe(config: GelabConfig,
          http_get_json: Callable[[str], Optional[dict]] = _http_get_json,
          adb_lister: Optional[Callable[[], list[str]]] = None) -> GelabStatus:
    """三档状态探测总入口。只读探测，不产生任何副作用。"""
    now = datetime.now(timezone.utc).isoformat()
    problems = config.validate()
    if not config.enabled:
        return GelabStatus(
            overall=GelabOverall.NOT_CONFIGURED, detail="GELab-Zero 未启用："
            "请先配置 MARGUERITE_GELAB_ENABLED=1 与推理 endpoint（Ollama 或 vLLM）",
            checked_at=now, config_version=config.config_version)
    if problems:
        return GelabStatus(
            overall=GelabOverall.NOT_CONFIGURED,
            detail="配置自检不通过：" + "；".join(problems),
            checked_at=now, config_version=config.config_version)
    reachable, present, detail = probe_endpoint(config, http_get_json)
    adb = probe_adb(adb_lister)
    if not reachable:
        return GelabStatus(
            overall=GelabOverall.UNREACHABLE, ollama_reachable=False,
            model_present=None, devices=adb.devices, adb_status=adb.status,
            detail=detail + "；" + adb.detail,
            checked_at=now, config_version=config.config_version)
    overall = GelabOverall.READY if present else GelabOverall.UNREACHABLE
    return GelabStatus(
        overall=overall, ollama_reachable=True, model_present=present,
        devices=adb.devices, adb_status=adb.status,
        detail=detail + "；" + adb.detail,
        checked_at=now, config_version=config.config_version)
