"""strix 渗透测试工具（实施员 F，2026-11-30；新模型与开源工具评估集成）。

上游：strix（Apache-2.0，78,331★，2026-11-30 当日仓库页读数），
容器内跑 AI 渗透测试代理：Python CLI + Docker 沙箱，首次运行拉约 2GB
镜像，扫描需 LLM API key，每次扫描烧模型 token 较多。

本模块只做 CLI 调用包装，不执行任何命令：
- ``build_strix_command`` 只构造命令参数列表（list[str]），绝不调
  subprocess / os.system / os.exec*；执行须 Noah 另行批准后由监督者
  在受控环境手动跑，或由部署方按预批 runbook 执行。
- ``validate_target`` 是范围守卫：只允许 Noah 拥有或获授权的目标，
  拒绝一切外部 URL、他人系统与未列入授权清单的目标；授权清单为空
  时全部拒绝（默认拒绝）。
- ``parse_scan_output`` 把扫描输出解析为审计日志条目（只做结构化
  摘录，不替扫描下“通过/安全”结论；结论须人工复核）。
- ``strix_tool_record`` 返回 tools.py 注册表用的 ToolRecord，供
  agent-security（tools 含 "strix-pentest"）在执行前做调用者校验。

许可边界（Apache-2.0）：strix 可商用、可改、可随 Marguerite 分发，
但须保留 LICENSE / NOTICE 声明；本模块不复制 strix 代码，只调其 CLI。
合规红线（与许可无关，任何时候都成立）：只能测自己拥有或获授权
的系统；测他人系统、测未授权目标是违法与违规行为，模块层面直接拒。

token 成本提示：每次扫描按目标规模与模型定价烧 token，跑之前须在
任务单上写明模型与预算上限；未配置 LLM API key 时诚实返回
``not_configured``，不伪造扫描结果。
"""

from __future__ import annotations

from dataclasses import dataclass, field
from typing import Optional
from urllib.parse import urlparse

TOOL_NAME = "strix-pentest"

# strix 首次运行拉取的 Docker 镜像约 2GB（上游文档口径）；离线环境跑
# 不起来，须先确认镜像已拉取。
STRIX_IMAGE_SIZE_NOTE = "首次运行拉取约 2GB Docker 镜像"
STRIX_CLI_VERSION = "latest"  # 未钉死具体版：部署时按当时最新稳定版钉死

# 默认 Docker 沙箱镜像名：部署方须按上游当时的实际镜像名核对后填。
STRIX_DOCKER_IMAGE = "strix"  # 占位名，未核实——部署前按上游文档核对


@dataclass(frozen=True)
class StrixConfig:
    """strix 运行配置。API key 只存引用（环境变量名 / 密钥台账键），
    绝不把明文写进本模块、日志或任务单。"""

    llm_api_key_ref: str = ""  # 如 "env:STRIX_LLM_API_KEY"（引用，非明文）
    model: str = ""            # 扫描用模型，如部署方钉死的模型名
    docker_image: str = STRIX_DOCKER_IMAGE
    use_docker: bool = True    # True：Docker 沙箱跑；False：本地 CLI 直跑
    configured: bool = False   # False：未配置，任何调用都诚实返回未配置

    def check_configured(self) -> tuple[bool, str]:
        if not self.configured:
            return False, "strix 未配置：未设置 LLM API key 引用与模型"
        if not self.llm_api_key_ref:
            return False, "strix 未配置：缺少 LLM API key 引用"
        if not self.model:
            return False, "strix 未配置：缺少扫描用模型"
        return True, "已配置"


@dataclass
class AuthorizedScope:
    """Noah 授权的扫描范围（显式 allow-list，默认空 = 全部拒绝）。

    authorized_paths：本机目录白名单，如 ("/srv/marguerite",)；
    authorized_hosts：主机白名单，如 ("127.0.0.1", "localhost")，
    仅限 Noah 拥有的本机 / 内网主机；外部域名一律不在此列。
    """

    authorized_paths: tuple[str, ...] = ()
    authorized_hosts: tuple[str, ...] = ()

    def is_empty(self) -> bool:
        return not self.authorized_paths and not self.authorized_hosts


def validate_target(target: str, *, scope: AuthorizedScope) -> tuple[bool, str]:
    """范围守卫：目标是否在 Noah 授权范围内。

    拒绝规则（任一命中即拒）：
    - 目标为空；
    - 目标是 http(s):// URL（外部 URL 一律拒绝；strix 测的是本地
      目标路径 / 本机服务，不是拿它去扫别人的网站）；
    - 目标含 URL scheme（ftp://、ssh:// 等一律拒绝）；
    - 目标不在授权清单里（路径须在 authorized_paths 某项之下，
      主机须在 authorized_hosts 里）。
    通过只表示“在授权清单里”，不表示“扫描一定安全”——执行仍须
    Noah 批（agent-security 的最高风险动作）+ 任务单留痕。
    """
    target = (target or "").strip()
    if not target:
        return False, "目标为空"
    parsed = urlparse(target)
    if parsed.scheme in ("http", "https"):
        return False, f"拒绝外部 URL：{target}（strix 只测授权的本地目标）"
    if parsed.scheme:
        return False, f"拒绝带 scheme 的目标：{target}"
    if scope.is_empty():
        return False, "授权清单为空：未配置任何授权目标，全部拒绝"
    # 本地路径：须落在某条授权路径之下。
    if target.startswith(("/", "~", ".")) or "/" in target or "\\" in target:
        for root in scope.authorized_paths:
            if target == root or target.startswith(root.rstrip("/") + "/"):
                return True, "通过：本地路径在授权清单内"
        return False, f"拒绝未授权路径：{target} 不在授权清单内"
    # 裸主机名 / IP：须在主机白名单里。
    host = target.split(":")[0]
    if host in scope.authorized_hosts:
        return True, "通过：主机在授权清单内"
    return False, f"拒绝未授权主机：{host} 不在授权清单内"


def build_strix_command(target: str, *, config: StrixConfig,
                        scope: AuthorizedScope,
                        extra_args: tuple[str, ...] = ()) -> list[str]:
    """构造 strix 命令（只构造，不执行）。

    先过范围守卫与配置检查，任一不通过即抛 ValueError，绝不产出
    一条可执行的命令。Docker 沙箱形态：
    ``docker run --rm -v <target>:/target:ro <image> strix --target /target``；
    本地 CLI 形态：``strix --target <target>``。
    目标以只读方式挂进沙箱（:ro），扫描不写目标。
    """
    ok, reason = config.check_configured()
    if not ok:
        raise ValueError(f"strix 未配置，无法构造命令：{reason}")
    ok, reason = validate_target(target, scope=scope)
    if not ok:
        raise ValueError(f"范围守卫拒绝：{reason}")
    if any(a.startswith("-") and a not in ("--json", "--verbose")
           for a in extra_args):
        raise ValueError("extra_args 只允许 --json / --verbose，不接受任意 flag")
    if config.use_docker:
        return ["docker", "run", "--rm",
                "-v", f"{target}:/target:ro",
                config.docker_image,
                "strix", "--target", "/target", *extra_args]
    return ["strix", "--target", target, *extra_args]


def estimate_token_cost_note(*, target: str) -> str:
    """token 成本提示：不编数字，只给诚实口径。

    每次扫描烧的 token 取决于目标规模、扫描深度与模型定价；本模块
    不掌握模型定价，无法预估具体 token 数。跑之前须在任务单上写明
    模型与预算上限，跑完按实际用量记账（relay usage 回读）。
    """
    return (
        "token 成本提示：strix 每次扫描按目标规模与模型定价烧 token，"
        "目标越大烧得越多；本模块不掌握模型定价，无法预估具体数。"
        "跑之前须在任务单写明模型与预算上限，跑完按实际用量记账。"
        f"目标：{target}；另：{STRIX_IMAGE_SIZE_NOTE}。"
    )


def parse_scan_output(output: str) -> dict:
    """把 strix 扫描输出解析为审计日志条目。

    只做结构化摘录：统计行数、摘出含 finding / vulnerability /
    critical / high 的行（上限 50 行防刷屏）；不下“通过/安全”
    结论——结论须人工复核后另行写进复盘。输出为空时诚实标
    ``empty``，不编造“0 漏洞”。
    """
    lines = [ln.strip() for ln in (output or "").splitlines() if ln.strip()]
    keywords = ("finding", "vulnerab", "critical", "high", "medium", "low")
    hits = [ln for ln in lines if any(k in ln.lower() for k in keywords)]
    return {
        "tool": TOOL_NAME,
        "status": "parsed_for_review" if lines else "empty",
        "total_lines": len(lines),
        "finding_lines": len(hits),
        "excerpt": hits[:50],
        "conclusion": "未下结论：须人工复核扫描输出后另行定级",
        "audit_note": "本条目只记扫描输出摘录；处置（修 / 封 / 复测）须 Noah 批",
    }


def request_scan(*, target: str, config: StrixConfig,
                 scope: AuthorizedScope,
                 task_sheet_id: str = "") -> dict:
    """一次 strix 扫描请求的统一入口（只构造请求，不执行）。

    返回三种诚实状态，调用方据此在界面与日志里标明，不伪造执行：
    - ``not_configured``：未配置 LLM API key / 模型；
    - ``rejected``：范围守卫拒绝（未授权目标）；
    - ``ready_to_execute``：命令已构造好，待 Noah 批后由监督者在
      受控环境手动执行；本函数本身不执行。
    """
    ok, reason = config.check_configured()
    if not ok:
        return {"tool": TOOL_NAME, "status": "not_configured",
                "detail": reason, "task_sheet_id": task_sheet_id,
                "command": None}
    ok, reason = validate_target(target, scope=scope)
    if not ok:
        return {"tool": TOOL_NAME, "status": "rejected",
                "detail": reason, "task_sheet_id": task_sheet_id,
                "command": None}
    command = build_strix_command(target, config=config, scope=scope)
    return {"tool": TOOL_NAME, "status": "ready_to_execute",
            "detail": "命令已构造，待 Noah 批准后在受控环境手动执行；"
                      "本模块不执行命令",
            "task_sheet_id": task_sheet_id,
            "command": command,
            "cost_note": estimate_token_cost_note(target=target)}


def strix_tool_record():
    """返回 tools.py 注册表用的 ToolRecord（供监督者注册时调用）。

    延迟 import，避免本模块被单独 import 时依赖 tools.py。
    风险等级 DESTRUCTIVE：扫描是主动探测行为，须 Noah 批 + 二次确认；
    姿态 IN_THE_LOOP：每步都批。允许调用者只有 agent-security。
    """
    from tools import Posture, RiskTier, ToolRecord  # noqa: PLC0415

    return ToolRecord(
        name=TOOL_NAME,
        purpose="对 Noah 拥有或获授权的目标做 AI 渗透测试扫描（CLI 包装，只构造命令）",
        when_to_use="Noah 批准对自家系统做渗透测试，且目标在授权清单内、LLM key 与模型已配置时",
        when_not_to_use="目标未授权、是外部 URL 或他人系统、未配置 key/模型、或未经 Noah 批准时；绝不测他人系统",
        input_schema={"required": ["target"],
                      "ranges": {},
                      "properties": {"target": "授权清单内的本地路径或本机主机",
                                     "task_sheet_id": "任务单号（留痕用）"}},
        output_schema={"status": "not_configured | rejected | ready_to_execute",
                       "command": "待执行的命令参数列表（本模块不执行）",
                       "cost_note": "token 成本提示"},
        risk=RiskTier.DESTRUCTIVE,
        posture=Posture.IN_THE_LOOP,
        allowed_callers=("agent-security",),
        version="1.0.0",
    )
