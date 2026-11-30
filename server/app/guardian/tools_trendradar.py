"""TrendRadar MCP 客户端骨架（实施员 F，2026-11-30；新模型与开源工具评估集成）。

上游：TrendRadar（GPL-3.0，63,969★，2026-11-30 当日仓库页读数），
聚合 35+ 平台热点 + RSS + 关键词过滤 + MCP Server，推送支持微信 /
飞书 / 钉钉 / Telegram / 邮件等；高度活跃。

形态：有条件接——外部服务形态，只调外部 TrendRadar MCP Server，不内置。
本模块是 MCP 客户端配置骨架：只构造 MCP 调用请求（tool 名 + 参数），
绝不发真实请求；默认未接通（``status == "not_connected"``）。

工具清单口径（须诚实说明）：
- 任务核实口径称 MCP Server 有“13 种 AI 对话分析工具”；但第三方
  MCP 目录 Glama 在 2026-09-29 的实测计分为 27 个工具（检索 / 分析 /
  通知 / 配置 / 存储 / 文章阅读多组）。两者差的是统计口径（分析类
  子集 vs 全部工具），不是谁造假。
- 本模块的 ``ANALYSIS_TOOLS`` 列出 13 个分析检索类工具（名字取自
  Glama 公开的工具清单），作为接通后优先开放的子集；其余通知 /
  配置 / 存储 / 同步类工具默认不开放（写操作须 Noah 另行批准）。
- 权威清单以接通时 MCP ``tools/list`` 的实际返回为准；本模块
  不硬编码“只有 13 个工具”的断言，接通后须按实测清单复核。

GPL-3.0 边界（必须遵守，法务确认前不动）：
- 不复制 TrendRadar 代码、不把 TrendRadar 嵌进 Marguerite 代码库、
  不随 Marguerite 闭源发行；只通过 MCP 调外部部署的 TrendRadar 服务。
- 若将来把 TrendRadar 服务与 Marguerite 打包在一起分发，或改了
  TrendRadar 代码，GPL-3.0 要求公开对应源码——在法务确认合规路径
  前，只做“独立部署的外部服务 + MCP 调用”这一形态。

newsnow 上游依赖风险：
- TrendRadar 的部分热点数据源依赖第三方 newsnow 项目的 API；
  newsnow 若挂掉、改接口或限流，对应平台的热点会断供。本模块
  不掩盖这层依赖：数据源健康须在接通后单独监测，断供时在界面
  诚实标“数据源中断”，不编造热点。
- 推送渠道（微信 / 飞书 / 钉钉 / Telegram / 邮件）走 TrendRadar
  自身配置，不经 Marguerite 代发；Marguerite 只读分析结果。

本模块不改 agents.py 的工具清单：待外部 MCP Server 接通、法务确认
GPL 调用形态、数据源健康监测就绪后，再把只读分析工具挂进
agent-opinion（舆情监督）的 allow-list；写操作（trigger_crawl、
send_notification 等）默认不挂。
"""

from __future__ import annotations

from dataclasses import dataclass
from typing import Optional

TOOL_NAME = "trendradar-mcp-client"

# 分析检索类工具子集（13 个）：名字取自 Glama 公开的 TrendRadar MCP
# 工具清单（2026-09-29 实测 27 个工具中的分析检索类）。接通后以
# MCP tools/list 的实际返回为准复核；本清单不是“全部工具”。
ANALYSIS_TOOLS: tuple[str, ...] = (
    "analyze_data_insights",   # 数据洞察分析
    "analyze_sentiment",       # 情感分析
    "analyze_topic_trend",     # 话题趋势分析
    "compare_periods",         # 时段对比
    "find_related_news",       # 关联新闻
    "get_latest_news",         # 最新资讯
    "get_latest_rss",          # 最新 RSS
    "get_news_by_date",        # 按日期取资讯
    "get_trending_topics",     # 热门话题
    "list_available_dates",    # 可用日期列表
    "read_article",            # 读单篇文章
    "read_articles_batch",     # 批量读文章
    "search_news",             # 资讯搜索
)
# 注：Glama 清单里另有 search_rss，与 search_news 功能重叠（Glama
# 点评原话）；本子集只留 search_news 一项，search_rss 接通后按
# tools/list 实测再决定是否加回——分析子集以 13 个为准。

# 默认不开放的写操作 / 配置类工具（须 Noah 另行批准才考虑）：
WRITE_TOOLS: tuple[str, ...] = (
    "trigger_crawl",        # 手动触发爬取（写操作）
    "send_notification",    # 发推送（对外动作）
    "generate_summary_report",  # 生成汇总报告（写操作）
    "sync_from_remote",     # 远端同步（会下载数据到本地）
    "resolve_date_range",   # 日期解析（写操作类，PolicyLayer 口径）
)


@dataclass(frozen=True)
class TrendRadarConfig:
    """TrendRadar MCP Server 连接配置。

    transport 为 "stdio"（本地拉起 MCP Server 子进程）或 "http"
    （连已部署的远程 MCP Server）；Marguerite 侧优先用 http 连
    独立部署的服务，不把 TrendRadar 进程嵌进大管家进程。
    """

    transport: str = "http"
    server_url: str = ""       # http 形态：MCP Server 地址
    command: str = ""          # stdio 形态：拉起命令（部署方填）
    configured: bool = False   # False：未接通，任何调用都诚实返回未接通

    def check_ready(self) -> tuple[bool, str]:
        if not self.configured:
            return False, "TrendRadar 未接通：外部 MCP Server 未配置"
        if self.transport == "http" and not self.server_url:
            return False, "TrendRadar 未接通：缺少 MCP Server 地址"
        if self.transport == "stdio" and not self.command:
            return False, "TrendRadar 未接通：缺少 MCP Server 拉起命令"
        if self.transport not in ("http", "stdio"):
            return False, f"TrendRadar 未接通：未知传输方式 {self.transport}"
        return True, "已接通（配置就绪，实际可用性待探测）"


def build_mcp_call(*, config: TrendRadarConfig, tool: str,
                   arguments: Optional[dict] = None) -> dict:
    """构造一次 MCP tools/call 请求（只构造，不发送）。

    只放行 ANALYSIS_TOOLS 里的只读分析工具；WRITE_TOOLS 与清单外
    的工具一律拒绝构造（须 Noah 另行批准才考虑开放）。
    """
    ok, reason = config.check_ready()
    if not ok:
        return {"tool": TOOL_NAME, "status": "not_connected",
                "detail": reason, "request": None}
    if tool in WRITE_TOOLS:
        return {"tool": TOOL_NAME, "status": "rejected",
                "detail": f"写操作工具 {tool} 默认不开放，须 Noah 另行批准",
                "request": None}
    if tool not in ANALYSIS_TOOLS:
        return {"tool": TOOL_NAME, "status": "rejected",
                "detail": f"未知或未开放的工具 {tool}（接通后以 tools/list 实测清单为准）",
                "request": None}
    return {"tool": TOOL_NAME, "status": "request_built",
            "detail": "MCP 调用请求已构造，未发送；执行须监督者复核后由调用方发送",
            "request": {"method": "tools/call",
                        "params": {"name": tool,
                                   "arguments": arguments or {}}}}


def build_query(*, config: TrendRadarConfig, keywords: tuple[str, ...],
                days: int = 7) -> dict:
    """构造一次热点查询（只构造，不发送）：关键词 + 近 N 天。

    供 agent-opinion 舆情监督接通后调用：查品牌词 / 风险词的热点
    与情感初标，只做只读查询，不触发爬取、不发推送。
    """
    if days < 1 or days > 30:
        return {"tool": TOOL_NAME, "status": "rejected",
                "detail": "查询天数须在 1–30 天内", "request": None}
    return build_mcp_call(config=config, tool="search_news",
                          arguments={"keywords": list(keywords),
                                     "days": days})


def status(*, config: Optional[TrendRadarConfig] = None) -> dict:
    """连接状态（诚实口径）：默认未接通，不编造可用性。

    指挥台与任何界面都应直接展示本函数的返回，不另编状态。
    newsnow 上游依赖风险随状态一并返回，提醒接通后监测数据源健康。
    """
    cfg = config or TrendRadarConfig()
    ok, reason = cfg.check_ready()
    return {"tool": TOOL_NAME,
            "status": "connected" if ok else "not_connected",
            "detail": reason,
            "analysis_tools": len(ANALYSIS_TOOLS),
            "analysis_tools_note": "分析子集 13 个（search_rss 与 "
                                   "search_news 重叠未列入，接通后按 "
                                   "tools/list 实测再定）；"
                                   "权威清单以 tools/list 实测为准",
            "upstream_risk": "部分热点数据源依赖第三方 newsnow 项目 API；"
                             "newsnow 中断则对应平台热点断供，须单独监测",
            "license_boundary": "GPL-3.0：只调外部 MCP 服务，不复制、"
                                "不内置、不随闭源发行；法务确认前不改形态"}
