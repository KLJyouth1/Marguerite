"""GELab-Zero GUI-MCP 客户端配置骨架（Workbench 后端）。

背景（已核实）：GELab-Zero 的部署形态含 MCP Server（2025-12-12 上线），
即把 GUI 操作能力以 MCP 工具形式暴露给 Agent 运行时。本模块是**客户端
配置骨架**：只登记 MCP Server 地址、期望的工具清单核对状态与高隐私模式
说明；不连真实 Server、不调用任何 MCP 工具、不发任何 MCP 请求。

工具清单——诚实边界：
- MCP Server 的真实工具名，须在拿到 2025-12-12 版 Server 后逐项亲读核对，
  本骨架**不编造**工具名。``KNOWN_TOOLS`` 为空就是诚实状态：未核对 = 没有。
- ``EXPECTED_TOOL_CATEGORIES`` 只是设计时的“期望分类”（截图 / 点按 /
  滑动 / 输入 / 应用切换），用于将来核对时打勾，不是已确认的工具清单；
  任何一处把它当成已确认清单来引用都是错的。

高隐私模式（与大管家“本地优先”一致，写死在配置里、默认开启）：
- 推理在本地电脑跑，不把屏幕截图 / 屏幕内容发往任何云端；
- MCP 工具调用只在本机回环上发生，不经过公网；
- 屏幕内容是敏感个人信息：默认不记录轨迹截图；若将来要记轨迹，
  须 Noah 显式开启，且只存本机、须可一键清除；
- 手机上的每一步操作都要用户在手机上可随时打断；本骨架不设静默自动操作。
"""

from __future__ import annotations

from dataclasses import dataclass

from .config import GelabConfig

# 真实工具名：须亲读 2025-12-12 版 MCP Server 后逐项填入；未核对前保持为空。
KNOWN_TOOLS: tuple[str, ...] = ()

# 设计时期望分类（未核实，仅供将来核对打勾；不是已确认的工具清单）。
EXPECTED_TOOL_CATEGORIES: tuple[str, ...] = (
    "screenshot",   # 截屏（读屏）
    "tap",          # 点按
    "swipe",        # 滑动
    "type",         # 输入文字
    "app_switch",   # 应用切换 / 启动应用
)

PRIVACY_MODE_DEFAULT = "high"  # 高隐私模式：默认开启，不可静默关闭


@dataclass(frozen=True)
class McpClientConfig:
    """GUI-MCP 客户端配置（只配地址与策略，不建连接）。"""

    server_url: str = ""  # 空 = 未接通
    privacy_mode: str = PRIVACY_MODE_DEFAULT
    known_tools: tuple[str, ...] = KNOWN_TOOLS
    expected_tool_categories: tuple[str, ...] = EXPECTED_TOOL_CATEGORIES


def load_mcp_config(config: GelabConfig) -> McpClientConfig:
    """从 GelabConfig 派生 MCP 客户端配置。"""
    return McpClientConfig(server_url=config.mcp_url)


def mcp_status(config: GelabConfig) -> dict:
    """MCP 接入状态（诚实占位：不发任何 MCP 请求）。

    - 未配 server_url → not_connected。
    - 配了地址 → not_verified：地址有了，但本骨架不发探测请求，
      是否真通须在 Windows 本机联调时核对（到时再加一次只读探测）。
    """
    mcp = load_mcp_config(config)
    if not mcp.server_url:
        return {
            "status": "not_connected",
            "server_url": "",
            "privacy_mode": mcp.privacy_mode,
            "known_tools": list(mcp.known_tools),
            "expected_tool_categories": list(mcp.expected_tool_categories),
            "detail": "GUI-MCP Server 未接通：未配置 MCP Server 地址；"
                      "真实工具名须亲读 2025-12-12 版 Server 后逐项核对，本骨架不编造",
        }
    return {
        "status": "not_verified",
        "server_url": mcp.server_url,
        "privacy_mode": mcp.privacy_mode,
        "known_tools": list(mcp.known_tools),
        "expected_tool_categories": list(mcp.expected_tool_categories),
        "detail": "MCP Server 地址已配，但未验证连通：本骨架不发 MCP 请求；"
                  "须在 Windows 本机联调时核对地址与工具清单",
    }


def privacy_notice() -> str:
    """高隐私模式说明（前端面板直接引用本段文案，不另写一套）。"""
    return ("高隐私模式（默认开启）：推理在本地电脑跑，屏幕截图与屏幕内容"
            "不发往任何云端；MCP 调用只走本机回环；默认不记录轨迹截图，"
            "轨迹记录须 Noah 显式开启、只存本机、可一键清除；"
            "手机上的操作可随时由用户打断，不设静默自动操作。")
