"""Skyvern 连接器骨架（实施员 F，2026-11-30；新模型与开源工具评估集成）。

上游：Skyvern（AGPL-3.0，23,565★，2026-11-30 当日仓库页读数），
Python，视觉模型 + 浏览器自动化：Playwright 兼容 SDK，
``page.act / .extract / .validate``，支持接管本地 Chrome（CDP）、可接 MCP。

形态：有条件接——外部服务形态，只调外部 Skyvern Server，不内置。
本模块是 HTTP 客户端骨架：只构造请求（方法 / URL / 请求头 / 请求体），
绝不发真实请求；默认未接通（``status == "not_connected"``）。

AGPL-3.0 边界（必须遵守，法务确认前不动）：
- 不复制 Skyvern 代码、不把 Skyvern 嵌进 Marguerite 代码库、不随
  Marguerite 闭源发行；只通过 HTTP 调外部部署的 Skyvern Server。
- 若将来把 Skyvern 服务与 Marguerite 打包在一起分发，或改了 Skyvern
  代码后对外提供网络服务，AGPL 要求公开对应源码——在法务确认
  合规路径前，只做“独立部署的外部服务 + API 调用”这一形态。
- 上游 Skyvern 是开源项目，另有同名云端版；反 bot 能力只在云端版，
  开源自部署版没有——不要对自部署版的反 bot 能力做任何承诺。

telemetry（与本地优先冲突，须显式关闭）：
- Skyvern 默认开启 telemetry（匿名使用统计上报）；Marguerite 本地
  优先 + 隐私最小化，要求部署 Skyvern Server 时显式关闭 telemetry
  （上游配置项），并在部署清单里留档；未确认关闭前不接通。

本模块不改 agents.py 的工具清单：待外部 Skyvern Server 接通、
telemetry 关闭确认、法务确认 AGPL 调用形态后，再把工具挂进
子智能体 allow-list（候选：agent-daily-ops / agent-media-ops 的
浏览器操作类任务，须另行评估）。
"""

from __future__ import annotations

from dataclasses import dataclass
from typing import Optional

TOOL_NAME = "skyvern-browser-automation"

# Skyvern Server 默认端口（上游文档口径）；部署时按实际地址改。
DEFAULT_BASE_URL = "http://127.0.0.1:8000"


@dataclass(frozen=True)
class SkyvernConfig:
    """Skyvern Server 连接配置。

    api_key 只存引用（环境变量名 / 密钥台账键），绝不把明文写进
    本模块、日志或任务单。telemetry_off_confirmed 须部署方在
    Skyvern Server 侧显式关闭 telemetry 后才置 True，否则不接通。
    """

    base_url: str = DEFAULT_BASE_URL
    api_key_ref: str = ""  # 如 "env:SKYVERN_API_KEY"（引用，非明文）
    telemetry_off_confirmed: bool = False
    configured: bool = False  # False：未接通，任何调用都诚实返回未接通

    def check_ready(self) -> tuple[bool, str]:
        if not self.configured:
            return False, "Skyvern 未接通：外部 Skyvern Server 未配置"
        if not self.base_url:
            return False, "Skyvern 未接通：缺少 Server 地址"
        if not self.telemetry_off_confirmed:
            return False, ("Skyvern 未接通：telemetry 未确认关闭——"
                           "须在 Server 侧显式关闭后方可接通")
        return True, "已接通（配置就绪，实际可用性待探测）"


def _auth_headers(config: SkyvernConfig) -> dict:
    """请求头：api-key 只以引用占位，调用方在运行时注入明文，
    本模块不持有、不打印明文。"""
    return {"Content-Type": "application/json",
            "x-api-key": "<api-key injected at runtime from ref: "
                         f"{config.api_key_ref or '未配置'}>"}


def build_act_request(*, config: SkyvernConfig, task_url: str,
                      action: str) -> dict:
    """构造一次 page.act 请求（只构造，不发送）。

    act：让视觉模型在页面上执行一步操作（如点击、输入）。操作对象
    必须是 Noah 自己的任务页面；不接管他人账号、不绕过登录态。
    """
    ok, reason = config.check_ready()
    if not ok:
        return {"tool": TOOL_NAME, "status": "not_connected",
                "detail": reason, "request": None}
    return {"tool": TOOL_NAME, "status": "request_built",
            "detail": "请求已构造，未发送；执行须监督者复核后由调用方发送",
            "request": {"method": "POST",
                        "url": f"{config.base_url.rstrip('/')}/api/v1/tasks",
                        "headers": _auth_headers(config),
                        "body": {"url": task_url, "action": action,
                                 "step": "act"}}}


def build_extract_request(*, config: SkyvernConfig, task_url: str,
                          fields: tuple[str, ...]) -> dict:
    """构造一次 page.extract 请求（只构造，不发送）。

    extract：从页面结构化抽取指定字段。只抽 Noah 自己的任务所需
    的公开页面内容；不抽他人账号内的数据、不绕过付费墙。
    """
    ok, reason = config.check_ready()
    if not ok:
        return {"tool": TOOL_NAME, "status": "not_connected",
                "detail": reason, "request": None}
    return {"tool": TOOL_NAME, "status": "request_built",
            "detail": "请求已构造，未发送；执行须监督者复核后由调用方发送",
            "request": {"method": "POST",
                        "url": f"{config.base_url.rstrip('/')}/api/v1/tasks",
                        "headers": _auth_headers(config),
                        "body": {"url": task_url, "fields": list(fields),
                                 "step": "extract"}}}


def build_validate_request(*, config: SkyvernConfig, task_url: str,
                           expectation: str) -> dict:
    """构造一次 page.validate 请求（只构造，不发送）。

    validate：校验页面状态是否符合预期（如“已到达结算页”）。
    只做只读校验，不产生写入。
    """
    ok, reason = config.check_ready()
    if not ok:
        return {"tool": TOOL_NAME, "status": "not_connected",
                "detail": reason, "request": None}
    return {"tool": TOOL_NAME, "status": "request_built",
            "detail": "请求已构造，未发送；执行须监督者复核后由调用方发送",
            "request": {"method": "POST",
                        "url": f"{config.base_url.rstrip('/')}/api/v1/tasks",
                        "headers": _auth_headers(config),
                        "body": {"url": task_url,
                                 "expectation": expectation,
                                 "step": "validate"}}}


def status(*, config: Optional[SkyvernConfig] = None) -> dict:
    """连接状态（诚实口径）：默认未接通，不编造可用性。

    指挥台与任何界面都应直接展示本函数的返回，不另编状态。
    """
    cfg = config or SkyvernConfig()
    ok, reason = cfg.check_ready()
    return {"tool": TOOL_NAME,
            "status": "connected" if ok else "not_connected",
            "detail": reason,
            "telemetry": ("已确认关闭" if cfg.telemetry_off_confirmed
                          else "未确认关闭——接通前须显式关闭"),
            "license_boundary": "AGPL-3.0：只调外部服务，不复制、不内置、"
                                "不随闭源发行；法务确认前不改形态"}
