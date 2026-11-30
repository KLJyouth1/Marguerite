"""新模型与开源工具评估集成自检（实施员 F，2026-11-30）。

只用 Python 标准库。跑法（在 staging 根目录或任意目录）：

    python3 server/app/guardian/selfcheck_opensource.py

覆盖：
- strix：命令构造（Docker / 本地）、范围守卫（拒外部 URL、拒未授权
  目标、授权清单为空全拒、放行清单内目标）、未配置时诚实返回、
  扫描输出解析不编造结论；
- Skyvern：默认未接通、telemetry 未确认关闭时挡住、配置就绪后
  只构造请求不发送；
- TrendRadar：默认未接通、写操作工具拒绝构造、分析工具放行、
  13 个分析工具计数、查询天数越界拒绝；
- agents.py：agent-security 含 strix-pentest、其余 8 个子智能体
  与桥上原文一致（对照本目录外 /tmp 不可用时，改为对照内嵌
  的 8 个 allow-list 快照——见 _EXPECTED_OTHER_AGENTS）；
- tools.py 注册表：strix-pentest 可注册，调用者校验只放行
  agent-security。

退出码 0 = 全部通过；非 0 = 有失败项（逐项打印）。
本自检不执行任何外部命令、不发任何网络请求、不碰真实服务。
"""

from __future__ import annotations

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)

import agents as agents_mod
import tools_skyvern as skyvern
import tools_strix as strix
import tools_trendradar as trendradar
from tools import ToolCallRequest, ToolRegistry

PASSED = 0
FAILED: list[str] = []


def check(name: str, cond: bool, detail: str = "") -> None:
    global PASSED
    if cond:
        PASSED += 1
        print(f"  PASS {name}")
    else:
        FAILED.append(name)
        print(f"  FAIL {name} {detail}")


# 其余 8 个子智能体的 tools（桥上原文快照，来自 agents.py 2050b2c；
# 自检对照用：改 agents.py 时若动了它们，此处会立刻失败）。
_EXPECTED_OTHER_AGENTS = {
    "agent-daily-ops": ("content-library-read", "schedule-read-write-reversible",
                        "analytics-read", "review-feed-read", "reply-draft-write"),
    "agent-media-ops": ("local-spec-check", "share-handoff", "video-data-read",
                        "publish-state-write"),
    "agent-opinion": ("keyword-search-read", "google-alerts-read",
                      "onsite-sentiment-read", "sentiment-triage"),
    "agent-risk": ("signal-read", "report-classify-dedupe",
                   "rate-limit-execute-g2-below"),
    "agent-finance": ("reconcile-read", "ledger-read", "usage-read",
                      "circuit-breaker-read"),
    "agent-user": ("user-read", "penalty-record-read", "feedback-read",
                   "authorization-list-read"),
    "agent-eco": ("l1-scan-execute", "trust-score-compute", "review-read",
                  "remix-chain-read"),
    "agent-platform": ("backup-execute-append-only", "deploy-execute-after-approval",
                       "status-read", "alert-read"),
}


def test_strix() -> None:
    print("== strix ==")
    scope = strix.AuthorizedScope(authorized_paths=("/srv/marguerite",),
                                  authorized_hosts=("127.0.0.1", "localhost"))
    cfg = strix.StrixConfig(llm_api_key_ref="env:STRIX_LLM_API_KEY",
                            model="strix-model", configured=True)
    # 命令构造：Docker 沙箱形态，目标只读挂载。
    cmd = strix.build_strix_command("/srv/marguerite/app", config=cfg, scope=scope)
    check("strix docker 命令含只读挂载", cmd[:5] == ["docker", "run", "--rm", "-v",
          "/srv/marguerite/app:/target:ro"] and cmd[-2:] == ["--target", "/target"], str(cmd))
    check("strix 命令不含 shell 注入点", all(";" not in a and "|" not in a
          and "$(" not in a for a in cmd), str(cmd))
    # 本地 CLI 形态。
    local = strix.StrixConfig(llm_api_key_ref="env:STRIX_LLM_API_KEY",
                              model="strix-model", configured=True, use_docker=False)
    check("strix 本地命令", strix.build_strix_command("/srv/marguerite/app", config=local,
          scope=scope) == ["strix", "--target", "/srv/marguerite/app"])
    # 范围守卫：拒绝外部 URL / 他人系统 / 未授权路径 / 空清单。
    check("strix 拒外部 URL", strix.validate_target("https://example.com", scope=scope)[0] is False)
    check("strix 拒他人路径", strix.validate_target("/etc/passwd", scope=scope)[0] is False)
    check("strix 拒未授权主机", strix.validate_target("8.8.8.8", scope=scope)[0] is False)
    check("strix 空清单全拒", strix.validate_target("/srv/marguerite/app",
          scope=strix.AuthorizedScope())[0] is False)
    check("strix 放行清单内路径", strix.validate_target("/srv/marguerite/app", scope=scope)[0] is True)
    check("strix 放行清单内主机", strix.validate_target("127.0.0.1:8080", scope=scope)[0] is True)
    # 未配置时诚实返回，不构造命令。
    uncfg = strix.StrixConfig()
    r = strix.request_scan(target="/srv/marguerite/app", config=uncfg, scope=scope)
    check("strix 未配置诚实返回", r["status"] == "not_configured" and r["command"] is None, str(r))
    r2 = strix.request_scan(target="https://example.com", config=cfg, scope=scope)
    check("strix 未授权目标诚实拒绝", r2["status"] == "rejected" and r2["command"] is None, str(r2))
    r3 = strix.request_scan(target="/srv/marguerite/app", config=cfg, scope=scope,
                            task_sheet_id="TS-1")
    check("strix 就绪只构造不执行", r3["status"] == "ready_to_execute"
          and isinstance(r3["command"], list) and "cost_note" in r3, str(r3))
    # 解析：空输出不编造“0 漏洞”；有输出不下结论。
    check("strix 空输出诚实标 empty", strix.parse_scan_output("")["status"] == "empty")
    p = strix.parse_scan_output("critical finding: CVE-2026-0001 in auth\nok line")
    check("strix 解析不下结论", p["finding_lines"] == 1
          and p["conclusion"].startswith("未下结论"), str(p))
    # extra_args 只允许 --json / --verbose。
    try:
        strix.build_strix_command("/srv/marguerite/app", config=cfg, scope=scope,
                                  extra_args=("--rm",))
        check("strix 拒任意 flag", False, "应抛 ValueError")
    except ValueError:
        check("strix 拒任意 flag", True)


def test_skyvern() -> None:
    print("== skyvern ==")
    check("skyvern 默认未接通", skyvern.status()["status"] == "not_connected")
    check("skyvern 默认请求被挡", skyvern.build_act_request(
        config=skyvern.SkyvernConfig(), task_url="https://example.com",
        action="click")["status"] == "not_connected")
    no_telemetry = skyvern.SkyvernConfig(base_url="http://127.0.0.1:8000",
                                         api_key_ref="env:SKYVERN_API_KEY",
                                         configured=True,
                                         telemetry_off_confirmed=False)
    check("skyvern telemetry 未确认关闭时挡住",
          skyvern.status(config=no_telemetry)["status"] == "not_connected")
    ready = skyvern.SkyvernConfig(base_url="http://127.0.0.1:8000",
                                  api_key_ref="env:SKYVERN_API_KEY",
                                  configured=True, telemetry_off_confirmed=True)
    r = skyvern.build_act_request(config=ready, task_url="https://example.com",
                                  action="click")
    check("skyvern 就绪只构造请求", r["status"] == "request_built"
          and r["request"]["method"] == "POST", str(r))
    check("skyvern 请求头不含明文 key",
          "env:SKYVERN_API_KEY" in r["request"]["headers"]["x-api-key"]
          and "sk-" not in r["request"]["headers"]["x-api-key"], str(r["request"]["headers"]))
    check("skyvern extract/validate 构造",
          skyvern.build_extract_request(config=ready, task_url="https://example.com",
                                        fields=("title",))["status"] == "request_built"
          and skyvern.build_validate_request(config=ready, task_url="https://example.com",
                                             expectation="已到达结算页")["status"] == "request_built")


def test_trendradar() -> None:
    print("== trendradar ==")
    check("trendradar 分析工具正好 13 个", len(trendradar.ANALYSIS_TOOLS) == 13,
          str(len(trendradar.ANALYSIS_TOOLS)))
    check("trendradar 默认未接通", trendradar.status()["status"] == "not_connected")
    check("trendradar 默认调用被挡", trendradar.build_mcp_call(
        config=trendradar.TrendRadarConfig(), tool="search_news",
        arguments={"keywords": ["Marguerite"]})["status"] == "not_connected")
    cfg = trendradar.TrendRadarConfig(transport="http",
                                      server_url="http://127.0.0.1:9000",
                                      configured=True)
    r = trendradar.build_mcp_call(config=cfg, tool="search_news",
                                  arguments={"keywords": ["Marguerite"]})
    check("trendradar 分析工具放行构造", r["status"] == "request_built"
          and r["request"]["params"]["name"] == "search_news", str(r))
    check("trendradar 写操作工具拒绝", trendradar.build_mcp_call(
        config=cfg, tool="send_notification")["status"] == "rejected")
    check("trendradar 未知工具拒绝", trendradar.build_mcp_call(
        config=cfg, tool="not_a_tool")["status"] == "rejected")
    check("trendradar 查询天数越界拒绝",
          trendradar.build_query(config=cfg, keywords=("Marguerite",),
                                 days=31)["status"] == "rejected")
    check("trendradar 查询构造", trendradar.build_query(
        config=cfg, keywords=("Marguerite",), days=7)["status"] == "request_built")
    check("trendradar 状态含上游风险提示",
          "newsnow" in trendradar.status(config=cfg)["upstream_risk"])


def test_agents_and_registry() -> None:
    print("== agents.py + 注册表 ==")
    sec = agents_mod.get_agent("agent-security")
    check("agent-security 含 strix-pentest",
          sec is not None and "strix-pentest" in sec.tools, str(sec.tools if sec else None))
    check("agent-security 排除未授权目标扫描",
          sec is not None and any("未授权目标扫描" in e for e in sec.tools_excluded))
    check("9 个子智能体都在", len(agents_mod.AGENTS) == 9, str(len(agents_mod.AGENTS)))
    for aid, tools in _EXPECTED_OTHER_AGENTS.items():
        a = agents_mod.get_agent(aid)
        check(f"{aid} 未动", a is not None and a.tools == tools,
              str(a.tools if a else None))
    reg = ToolRegistry()
    reg.register(strix.strix_tool_record())
    check("strix-pentest 可注册进 tools.py 注册表", reg.get("strix-pentest") is not None)
    ok, _ = reg.check_call(ToolCallRequest(caller="agent-security",
                                           tool_name="strix-pentest",
                                           arguments={"target": "/srv/marguerite"}))
    check("注册表放行 agent-security", ok is True)
    ok2, _ = reg.check_call(ToolCallRequest(caller="agent-opinion",
                                            tool_name="strix-pentest",
                                            arguments={"target": "/srv/marguerite"}))
    check("注册表拒绝其他调用者", ok2 is False)


def main() -> int:
    test_strix()
    test_skyvern()
    test_trendradar()
    test_agents_and_registry()
    print(f"\n{PASSED} 通过，{len(FAILED)} 失败")
    if FAILED:
        print("失败项：" + "、".join(FAILED))
        return 1
    print("全部通过")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
