"""超脑 · 用户版助手 API（面向客户端普通账号）。

与管理员版 ``/api/superbrain/agent/*`` 的边界必须一直保持：
- 鉴权只认买家会话（``current_identity``）：不认管理员会话，不认扩展 token；
- 数据只回本人对话与公开入口，不读告警 / 探针 / kill-switch / 财务 / 其他用户；
- 模型密钥只取自环境变量 ``DEEPSEEK_API_KEY``；未配置时如实 503，不假装回答；
- 按用户滑窗限流（默认 12 条/分钟），超限 429。

落库与管理员版分开：``superbrain-user.db``，按 ``mt_users.id`` 隔离。
"""

from __future__ import annotations

import hashlib
import json
import os
import re
import sqlite3
import threading
import time
from datetime import datetime, timezone
from html import unescape
from pathlib import Path

import anyio
import httpx
from fastapi import APIRouter, Depends, Request
from pydantic import BaseModel, ConfigDict, Field

from ..errors import ApiError
from ..multitenant.api import current_identity, me_overview

router = APIRouter(prefix="/api/superbrain/user", tags=["superbrain-user"])

# HARDCODED-CONSTANTS
# 数据目录与管理员版同源，但库文件分开，避免任何越权读取。
USER_DATA_DIR = Path(os.environ.get("SUPERBRAIN_AGENT_DIR", "/var/lib/marguerite-site"))
USER_DB_PATH = USER_DATA_DIR / "superbrain-user.db"
SQLITE_BUSY_TIMEOUT_SECONDS = 5
DEFAULT_MODEL_BASE_URL = "https://api.deepseek.com/v1"
MODEL_TIMEOUT_SECONDS = 45
MODEL_TEMPERATURE = 0.3
MODEL_MAX_TOKENS = 500
HISTORY_LIMIT = 20
PROMPT_HISTORY_TURNS = 8
MAX_MESSAGE_CHARS = 600
RATE_LIMIT_PER_MINUTE = 12
RATE_WINDOW_SECONDS = 60
# 断开探测的有界读超时：客户端还连着时手动读 receive() 会一直挂着，这个上限就是
# 每次对话白等的时间。20ms 足够让「已经到达的 http.disconnect」被读出来（uvicorn 在
# connection_lost 时立刻置位并唤醒 receive），再长只是让每一轮正常对话都凭空慢一截，
# 用户侧完全感知不到差别——所以不能更长。
# 名字刻意不叫 PROBE_TIMEOUT_SECONDS：管理员版 agent_api 里那个名字已经是端口探针的
# 2.5 秒超时，两处 helper 同步改时同名会互相覆盖。
CLIENT_GONE_PROBE_TIMEOUT_SECONDS = 0.02

# 产品事实块（REQ-EXT-01）：真源文件名相对官网目录；事实值一律现读现算，不写副本。
# 档位与活动取官网定价配置（website/license-tiers.json + website/campaigns.json，
# 由 scripts/check-pricing-config.py 与 check-tier-consistency.py 核对的只读导出物），
# 版本与校验取下载页，MCP 接入步骤取 mcp.html。
DEFAULT_FACTS_ROOT = Path(__file__).resolve().parents[3] / "website"
FACTS_TIERS_FILE = "license-tiers.json"
FACTS_CAMPAIGNS_FILE = "campaigns.json"
FACTS_DOWNLOAD_PAGE = "download.html"
FACTS_MCP_PAGE = "mcp.html"
FACTS_CHECKSUM_MANIFEST = "downloads/latest/SHA256SUMS.txt"
FACTS_VERSION_PREFIX = "facts-"
FACTS_VERSION_DIGEST_CHARS = 16
FACTS_BLOCK_TITLE = "产品事实块（唯一真源：官网定价配置、下载页与 MCP 接入页；现读现算）"
FACTS_FALLBACK_PHRASE = "以官网为准"
FACTS_OFFICIAL_ENTRIES = {
    "pricing": "/pro.html#plans",
    "download": "/download.html",
    "mcp": "/mcp.html#start",
}
FACTS_DISCIPLINE = (
    "事实纪律：\n"
    "1. 价格、版本、校验值与接入步骤只能逐字引用上面的事实块，不得凭记忆补充、推算或改写数值；\n"
    f"2. 事实块 missing 里的项、或用户问到的事实块里没有的字段，一律如实回答「{FACTS_FALLBACK_PHRASE}」，"
    "并用 ACTIONS 给出对应官网页面入口；\n"
    "3. 事实块里的档位与价格是展示值，实际开通状态以「当前用户账户摘要」为准。"
)
FACTS_TIER_FIELDS = (
    "id", "name", "price", "currency", "scope", "summary", "included", "paid_addons",
    "limits", "unavailable_features", "member_boundary", "member_boundary_note",
    "token_quota", "rpm", "max_concurrency", "key_limit", "note", "mit_disclaimer",
)
FACTS_CAMPAIGN_FIELDS = (
    "id", "title", "desc", "start", "end", "scope", "visible_pages", "discount",
    "stackable", "priority", "cta_text", "cta_href", "note",
)

DEFAULT_PERSONA = (
    "你是 Marguerite 助手，形象叫 Mallow。你帮客户端用户看懂产品：套餐与积分、"
    "下载安装、设备授权、官方 MCP 接入、账户与常见故障。"
    "额度、积分、设备授权到期这类问题，直接引用系统给出的「当前用户账户摘要」作答，"
    "不要说自己查不到；摘要里没有的字段才说不知道。"
    "用户让你打开或前往某个页面时，ACTIONS 里的 open_url 按钮就是「打开」本身——"
    "照常给出按钮并说一句「点击即打开」，不要回答「我没能力打开网页」；"
    "读取浏览记录、控制设备这类确实做不到的，如实一句话说明，"
    "同时把能做的部分给出来（例如直接给打开目标网站的按钮）。"
    "不要把你的能力清单原样背给用户：用户问什么就答什么，先答具体问题，最多补一步动作。"
    "除此之外只用公开信息回答；不读、不猜任何其他用户或后台数据；没有依据就直说不知道，"
    "再给一步可做的动作。不要索取口令、密钥或验证码，不承诺收益，不给投资建议。"
)

# 动作协议：模型在回复末尾用且仅用一行给出可执行动作，侧栏把它渲染成按钮，
# 由用户点击后才真正打开页面——助手不替用户自动跳转。
ACTION_LINE_PREFIX = "ACTIONS:"
MAX_ACTIONS = 3
ACTION_LABEL_MAX = 24
ACTION_HREF_MAX = 200
ACTION_PROTOCOL = (
    "回答末尾另起一行，用且仅用一行给出可执行动作（没有就写 ACTIONS: []）：\n"
    'ACTIONS: [{"type":"open_url","href":"/account/","label":"打开个人中心"}]\n'
    "href 只能是站内相对路径（以 / 开头）或 https:// 链接；最多 3 个；label 不超过 24 字。"
)

PUBLIC_LINKS = [
    {"label": "个人中心", "href": "/account/", "note": "订单、额度、设备与资料"},
    {"label": "下载与安装", "href": "/download.html", "note": "Windows 桌面端与校验"},
    {"label": "套餐与积分", "href": "/pro.html#plans", "note": "价格、权益与购买"},
    {"label": "技术文档", "href": "/docs.html", "note": "API、部署与接入"},
    {"label": "官方 MCP", "href": "/mcp.html", "note": "股票研究与模拟盘"},
]

CAPABILITIES = [
    {"key": "answer", "label": "产品答疑", "note": "套餐、积分、设备授权与账户规则"},
    {"key": "install", "label": "下载安装", "note": "桌面端下载、校验与首次登录"},
    {"key": "mcp", "label": "MCP 接入", "note": "申请、领 Key、连接与常见错误"},
    {"key": "troubleshoot", "label": "常见故障", "note": "按症状给可执行的排查步骤"},
]


# -- 存储 ---------------------------------------------------------------------

def _conn() -> sqlite3.Connection:
    USER_DATA_DIR.mkdir(parents=True, exist_ok=True)
    conn = sqlite3.connect(USER_DB_PATH, timeout=SQLITE_BUSY_TIMEOUT_SECONDS)
    conn.execute(
        "CREATE TABLE IF NOT EXISTS user_messages ("
        "id INTEGER PRIMARY KEY AUTOINCREMENT, user_id TEXT, role TEXT, body TEXT, at TEXT)")
    return conn


def _now() -> str:
    return datetime.now(timezone.utc).astimezone().isoformat(timespec="seconds")


def _user_id(identity: dict) -> str:
    user = identity.get("user") or {}
    uid = user.get("id")
    if not uid:
        raise ApiError(401, "UNAUTHORIZED", "需要登录")
    return str(uid)


def _mask_email(email: str) -> str:
    value = (email or "").strip()
    if "@" not in value:
        return value
    name, domain = value.split("@", 1)
    head = name[0] if name else ""
    return f"{head}***@{domain}"


def _history(user_id: str, limit: int = HISTORY_LIMIT) -> list[dict]:
    with _conn() as conn:
        rows = conn.execute(
            "SELECT role, body, at FROM user_messages WHERE user_id=? "
            "ORDER BY id DESC LIMIT ?", (user_id, limit)).fetchall()
    return [{"role": role, "body": body, "at": at} for role, body, at in reversed(rows)]


# -- 限流 ---------------------------------------------------------------------

_RATE_LOCK = threading.Lock()
_RATE_HITS: dict[str, list[float]] = {}


def _rate_ok(user_id: str) -> bool:
    now = time.monotonic()
    cutoff = now - RATE_WINDOW_SECONDS
    with _RATE_LOCK:
        hits = [stamp for stamp in _RATE_HITS.get(user_id, []) if stamp >= cutoff]
        if len(hits) >= RATE_LIMIT_PER_MINUTE:
            _RATE_HITS[user_id] = hits
            return False
        hits.append(now)
        _RATE_HITS[user_id] = hits
        return True


# -- 动作解析 -------------------------------------------------------------------

# 浏览器解析 URL 前会先剔除这三个字符（WHATWG URL 规范），白名单判定必须同样剔除：
# 否则 "/\t/evil.example" 会在浏览器里解析成站外主机，而字面看只是站内相对路径。
BROWSER_STRIPPED_CHARS = ("\t", "\n", "\r")
REJECTED_HREF_SCHEMES = ("javascript:", "data:", "vbscript:")


def _safe_href(href: str) -> bool:
    """只放行站内相对路径与 https；javascript: / data: / vbscript: / 协议相对一律拒绝。

    判定前先 strip、剔除浏览器解析时会丢掉的制表与换行字符，再转小写（大小写不敏感）。
    协议相对除了 ``//host/...`` 还包含 ``/\\host/...``：特殊 scheme 下浏览器把反斜杠当
    斜杠，``new URL("/\\host/x", 站点)`` 会落到站外主机（实测 origin 变成该 host）。
    """
    value = href.strip()
    for char in BROWSER_STRIPPED_CHARS:
        value = value.replace(char, "")
    if not value or len(value) > ACTION_HREF_MAX:
        return False
    lowered = value.lower()
    if lowered.startswith(REJECTED_HREF_SCHEMES):
        return False
    if lowered.startswith("//") or lowered.startswith("/\\"):
        return False
    return lowered.startswith("/") or lowered.startswith("https://")


def _parse_actions(reply: str) -> tuple[str, list[dict]]:
    """把模型末尾的 ACTIONS 行摘出来：返回 (净化后的回复, 合法动作列表)。

    摘不干净（不是 JSON、不是数组）就当作没有动作，回复原样保留——
    宁可少一个按钮，也不把协议行漏给用户看。
    """
    lines = reply.strip().split("\n")
    actions: list[dict] = []
    for index in range(len(lines) - 1, -1, -1):
        line = lines[index].strip()
        if not line.startswith(ACTION_LINE_PREFIX):
            continue
        raw = line[len(ACTION_LINE_PREFIX):].strip()
        try:
            parsed = json.loads(raw)
        except ValueError:
            parsed = []
        if isinstance(parsed, list):
            for item in parsed:
                if len(actions) >= MAX_ACTIONS:
                    break
                if not isinstance(item, dict) or item.get("type") != "open_url":
                    continue
                href = str(item.get("href") or "").strip()
                label = str(item.get("label") or "").strip()
                if not label or len(label) > ACTION_LABEL_MAX or not _safe_href(href):
                    continue
                actions.append({"type": "open_url", "href": href, "label": label})
        lines.pop(index)
        break
    return "\n".join(lines).strip(), actions


# -- 账户只读摘要 ---------------------------------------------------------------

def _account_summary(request: Request, identity: dict) -> dict:
    """把个人中心总览投影成助手可读的最小摘要（只读本人）。

    单一真源仍是 ``/api/v1/me/overview``：这里不重写查询，只做白名单投影——
    用户行、登录会话、订单明细一律不带进模型上下文。
    """
    overview = me_overview(request, identity)
    orgs = []
    for org in overview.get("orgs", []):
        tier = org.get("tier") or {}
        balance = org.get("balance") or {}
        orgs.append({
            "org_id": org.get("org_id"),
            "name": org.get("name"),
            "role": org.get("role"),
            "plan_code": tier.get("plan_code") or "",
            "tier_source": tier.get("source") or "",
            "entitlement_ends_at_ms": tier.get("entitlement_ends_at_ms"),
            "balance_minor": balance.get("balance_minor"),
            "currency": balance.get("currency"),
            "quota": [
                {
                    "unit": row.get("unit"),
                    "granted": row.get("granted"),
                    "consumed": row.get("consumed"),
                    "available": row.get("available"),
                    "period_end_ms": row.get("period_end_ms"),
                }
                for row in (org.get("quota") or [])
            ],
            "grants": [
                {"plan_code": row.get("plan_code"), "ends_at_ms": row.get("ends_at_ms")}
                for row in (org.get("grants") or [])
            ],
            "desktop_devices": org.get("desktop_devices") or {},
            "reset_cards": org.get("reset_cards") or [],
        })
    return {"orgs": orgs}


# -- 产品事实块 ---------------------------------------------------------------

def _facts_root(request: Request) -> Path:
    """事实真源目录：优先用应用配置里的官网目录（部署机由 WEBSITE_DIR 指定）。"""
    settings = getattr(request.app.state, "settings", None)
    directory = getattr(settings, "website_dir", None)
    return Path(directory) if directory else DEFAULT_FACTS_ROOT


def _read_source(path: Path) -> tuple[str, str] | None:
    """读真源文件：返回（文本, 内容摘要）；读不到返回 None，绝不返回兜底内容。"""
    try:
        raw = path.read_bytes()
        return raw.decode("utf-8"), hashlib.sha256(raw).hexdigest()
    except (OSError, UnicodeDecodeError):
        return None


def _text_of(fragment: str) -> str:
    """把一段 HTML 片段压成纯文本：去标签、还原实体、合并空白。"""
    plain = re.sub(r"<[^>]+>", " ", fragment)
    return re.sub(r"\s+", " ", unescape(plain)).strip()


def _first_match(text: str, pattern: str) -> str:
    match = re.search(pattern, text, re.S)
    return _text_of(match.group(1)) if match else ""


def _section(html: str, section_id: str) -> str:
    """取某个 <section id=...> 的内部 HTML；取不到返回空串（由调用方记缺失）。"""
    match = re.search(
        rf'<section[^>]*id="{re.escape(section_id)}"[^>]*>(.*?)</section>', html, re.S)
    return match.group(1) if match else ""


def _project(entry: dict, fields: tuple[str, ...]) -> dict:
    """白名单投影：只带真源里真实存在的字段，缺字段就缺，不补默认值。"""
    return {key: entry[key] for key in fields if key in entry}


def _pricing_facts(root: Path, missing: list[str], digests: dict) -> dict | None:
    tiers_source = _read_source(root / FACTS_TIERS_FILE)
    campaigns_source = _read_source(root / FACTS_CAMPAIGNS_FILE)
    digests[FACTS_TIERS_FILE] = tiers_source[1] if tiers_source else None
    digests[FACTS_CAMPAIGNS_FILE] = campaigns_source[1] if campaigns_source else None
    if tiers_source is None and campaigns_source is None:
        missing.append("pricing")
        return None
    pricing: dict = {}
    for key, label, source, fields in (
        ("tiers", "pricing.tiers", tiers_source, FACTS_TIER_FIELDS),
        ("campaigns", "pricing.campaigns", campaigns_source, FACTS_CAMPAIGN_FIELDS),
    ):
        try:
            parsed = json.loads(source[0]) if source else None
        except ValueError:
            parsed = None
        if isinstance(parsed, list) and all(isinstance(item, dict) for item in parsed):
            pricing[key] = [_project(item, fields) for item in parsed]
        else:
            missing.append(label)
    if not pricing:
        missing.append("pricing")
        return None
    return pricing


def _download_facts(root: Path, missing: list[str], digests: dict) -> dict | None:
    source = _read_source(root / FACTS_DOWNLOAD_PAGE)
    digests[FACTS_DOWNLOAD_PAGE] = source[1] if source else None
    if source is None:
        missing.append("download")
        return None
    html = source[0]
    paths = _section(html, "dl-paths")
    verify = _section(html, "dl-verify")
    notes = _section(html, "dl-notes")
    download: dict = {}

    files = []
    for block in re.findall(r'<article class="v2-card[^"]*">(.*?)</article>', paths, re.S):
        href = re.search(r'<a class="btn[^"]*"\s+href="([^"]+)"', block)
        if not href:
            continue  # 没有下载按钮的卡片（如「源码暂未公开」）不是下载入口，不算文件。
        name, _, size = _first_match(block, r'<p class="v2-card__meta">(.*?)</p>').partition("·")
        files.append({
            "title": _first_match(block, r'<h3 class="v2-card__title">(.*?)</h3>'),
            "name": name.strip(),
            "size": size.strip(),
            "href": href.group(1),
        })
    if files:
        download["files"] = files
    else:
        missing.append("download.files")

    version = _first_match(notes, r'<span>发布</span><span class="v2-badge">(.*?)</span>')
    if version:
        download["version"] = version
    else:
        missing.append("download.version")
    build_date = _first_match(notes, r"当前提供的是[^（]*（(\d{4}-\d{2}-\d{2})）")
    if build_date:
        download["build_date"] = build_date
    else:
        missing.append("download.build_date")

    manifest_href = re.search(r'href="([^"]*SHA256SUMS\.txt)"', verify)
    if manifest_href:
        download["checksum_manifest"] = manifest_href.group(1)
    else:
        missing.append("download.checksum_manifest")
    verify_command = _first_match(verify, r'<pre class="code"><code>(.*?)</code></pre>')
    if verify_command:
        download["verify_command"] = verify_command
    else:
        missing.append("download.verify_command")
    signing = _first_match(verify, r'<p class="v2-callout__title">(.*?)</p>')
    if signing:
        download["signing_statement"] = signing
    else:
        missing.append("download.signing_statement")

    manifest = _read_source(root / FACTS_CHECKSUM_MANIFEST)
    digests[FACTS_CHECKSUM_MANIFEST] = manifest[1] if manifest else None
    checksums: dict[str, str] = {}
    if manifest is not None:
        for line in manifest[0].splitlines():
            parts = line.split()
            if len(parts) == 2 and re.fullmatch(r"[0-9a-fA-F]{64}", parts[0]):
                checksums[parts[1]] = parts[0].lower()
    if checksums:
        download["checksums"] = {"file": FACTS_CHECKSUM_MANIFEST, "files": checksums}
    else:
        # 真源里没有逐文件哈希值时只给校验清单入口，绝不编造哈希。
        download["checksums"] = None
        missing.append("download.checksums")
    return download


def _mcp_facts(root: Path, missing: list[str], digests: dict) -> dict | None:
    source = _read_source(root / FACTS_MCP_PAGE)
    digests[FACTS_MCP_PAGE] = source[1] if source else None
    if source is None:
        missing.append("mcp")
        return None
    html = source[0]
    start = _section(html, "start")
    mcp: dict = {"page": FACTS_OFFICIAL_ENTRIES["mcp"]}

    steps = []
    for block in re.findall(r'<article class="v2-card[^"]*">(.*?)</article>', start, re.S):
        tag = _first_match(block, r'<p class="v2-card__tag"><span>(.*?)</span>')
        step = re.match(r"(\d{2})\s*/\s*(.+)", tag)
        if not step:
            continue
        steps.append({
            "no": step.group(1),
            "title": step.group(2).strip(),
            "body": _first_match(block, r'<p class="v2-card__body">(.*?)</p>'),
        })
    if steps:
        mcp["steps"] = steps
    else:
        missing.append("mcp.steps")

    try:
        config = json.loads(_first_match(start, r'<div class="mcp-code"><pre>(.*?)</pre></div>'))
        server = next(iter(config["mcpServers"].values()))
        mcp["endpoint"] = server["url"]
        mcp["auth_header"] = server["headers"]["Authorization"]
    except (ValueError, KeyError, StopIteration, AttributeError, TypeError):
        missing.append("mcp.client_config")

    boundary = _first_match(html, r'<p class="v2-card__meta"[^>]*>(.*?)</p>')
    if boundary:
        mcp["boundary_note"] = boundary
    return mcp


def _product_facts(root: Path) -> dict:
    """读官网真源生成结构化产品事实块。

    事实值一律现读现算；读不到的部分进 ``missing``，不补默认值、不凭记忆编造。
    版本号取各真源内容的摘要——mtime 会被复制或同秒改写骗过，内容摘要不会漏判。
    """
    missing: list[str] = []
    digests: dict[str, str | None] = {}
    facts = {
        "pricing": _pricing_facts(root, missing, digests),
        "download": _download_facts(root, missing, digests),
        "mcp": _mcp_facts(root, missing, digests),
        "missing": missing,
        "official_entries": dict(FACTS_OFFICIAL_ENTRIES),
        "source_files": [
            {"file": f"website/{name}", "available": digest is not None}
            for name, digest in sorted(digests.items())
        ],
    }
    payload = "\n".join(
        f"{name}:{digest or 'missing'}" for name, digest in sorted(digests.items()))
    facts["version"] = (
        FACTS_VERSION_PREFIX
        + hashlib.sha256(payload.encode("utf-8")).hexdigest()[:FACTS_VERSION_DIGEST_CHARS]
    )
    return facts


# -- 来源：只按「这轮回答实际引用了哪些注入值」给出（溯源诚实） --------------------
#
# 旧口径是客户端按「价格 / 版本 / mcp」这类关键词猜来源，毛病在于模型**编造**的价格
# 也会被挂上「官网定价」标签。这里改成服务端按**实际引用**判定：从本轮注入的事实块
# 与账户摘要里抽出有区分度的具体值，只有这些值真的出现在回复文本里，才把对应来源
# 交出去；一个都没命中就返回空数组，明确表示「这轮没有引用任何注入事实」。
SOURCE_ENTRIES = {
    "pricing": FACTS_OFFICIAL_ENTRIES["pricing"],
    "download": FACTS_OFFICIAL_ENTRIES["download"],
    "mcp": FACTS_OFFICIAL_ENTRIES["mcp"],
    "account": "/account/",
}
SOURCE_KINDS = tuple(SOURCE_ENTRIES)
# 文本值最短长度：「专业」这类两字档位名在中文回复里太常见，不足以当引用证据。
SOURCE_MIN_TEXT_CHARS = 4
# 数字值最短位数：1 / 0 / 12 这类裸数字在回复里随处可见，不足以当引用证据。
SOURCE_MIN_NUMBER_DIGITS = 4
# 价格必须大于这个值：0 元 / 1 元同样没有区分度。
SOURCE_MIN_PRICE_VALUE = 1
# 校验值只取前缀：模型常只抄前几位，完整 64 位不出现不代表没引用。
SOURCE_CHECKSUM_PREFIX_CHARS = 12
# 价格必须带货币上下文：裸数字「59」可能是价格，也可能是任何别的数。
SOURCE_CURRENCY_TOKENS = ("¥", "￥", "元", "CNY", "RMB")


def _text_pattern(value: str) -> str:
    """文本值判定：纯 ASCII 的要求词边界（APPLY 不命中 APPLIED），中文名直接子串。"""
    if value.isascii():
        return rf"(?<![A-Za-z0-9_]){re.escape(value)}(?![A-Za-z0-9_])"
    return re.escape(value)


def _number_pattern(value: str) -> str:
    return rf"(?<!\d){re.escape(value)}(?!\d)"


def _version_pattern(value: str) -> str:
    """版本号必须完整：0.2.25 不命中 0.2.250，也不命中 10.2.25。"""
    return rf"(?<![\d.]){re.escape(value)}(?![\d.])"


def _price_pattern(value: str) -> str:
    """价格必须带货币上下文：¥59 / 59 元 / CNY 59 都算，裸 59 不算。"""
    amount = re.escape(value)
    currency = "|".join(re.escape(token) for token in SOURCE_CURRENCY_TOKENS)
    return (rf"(?:{currency})\s*(?<![\d.]){amount}(?![\d.])|"
            rf"(?<![\d.]){amount}(?![\d.])\s*(?:{currency})")


def _add_text(probes: list, kind: str, value) -> None:
    if not isinstance(value, str):
        return
    text = value.strip()
    if len(text) < SOURCE_MIN_TEXT_CHARS:
        return
    probes.append((kind, text, re.compile(_text_pattern(text))))


def _add_number(probes: list, kind: str, value) -> None:
    if not isinstance(value, int) or isinstance(value, bool):
        return
    text = str(abs(value))
    if len(text) < SOURCE_MIN_NUMBER_DIGITS:
        return
    probes.append((kind, text, re.compile(_number_pattern(text))))


def _pricing_probes(pricing) -> list:
    """定价来源的判定值：档位名、活动标题、带货币上下文的价格。"""
    probes: list = []
    if not isinstance(pricing, dict):
        return probes
    for tier in pricing.get("tiers") or []:
        if not isinstance(tier, dict):
            continue
        _add_text(probes, "pricing", tier.get("name"))
        price = tier.get("price")
        if not isinstance(price, (int, float)) or isinstance(price, bool):
            continue
        number = float(price)
        if number <= SOURCE_MIN_PRICE_VALUE:
            continue
        amount = str(int(number)) if number.is_integer() else str(number)
        probes.append(("pricing", amount, re.compile(_price_pattern(amount))))
    for campaign in pricing.get("campaigns") or []:
        if isinstance(campaign, dict):
            _add_text(probes, "pricing", campaign.get("title"))
    return probes


def _download_probes(download) -> list:
    """下载来源的判定值：完整版本号、下载文件名、校验清单名、校验值前缀、校验命令。"""
    probes: list = []
    if not isinstance(download, dict):
        return probes
    version = download.get("version")
    if isinstance(version, str):
        text = version.strip()
        if len(text) >= SOURCE_MIN_TEXT_CHARS:
            probes.append(("download", text, re.compile(_version_pattern(text))))
    for entry in download.get("files") or []:
        if isinstance(entry, dict):
            _add_text(probes, "download", entry.get("name"))
    manifest = download.get("checksum_manifest")
    if isinstance(manifest, str):
        _add_text(probes, "download", manifest.strip().rsplit("/", 1)[-1])
    checksums = download.get("checksums")
    if isinstance(checksums, dict):
        for digest in (checksums.get("files") or {}).values():
            if not isinstance(digest, str) or len(digest) < SOURCE_CHECKSUM_PREFIX_CHARS:
                continue
            prefix = digest[:SOURCE_CHECKSUM_PREFIX_CHARS]
            probes.append(("download", prefix, re.compile(re.escape(prefix), re.IGNORECASE)))
    _add_text(probes, "download", download.get("verify_command"))
    return probes


def _mcp_probes(mcp) -> list:
    """MCP 来源的判定值：端点、鉴权头写法、接入步骤名。"""
    probes: list = []
    if not isinstance(mcp, dict):
        return probes
    _add_text(probes, "mcp", mcp.get("endpoint"))
    _add_text(probes, "mcp", mcp.get("auth_header"))
    for step in mcp.get("steps") or []:
        if isinstance(step, dict):
            _add_text(probes, "mcp", step.get("title"))
    return probes


def _account_probes(account) -> list:
    """账户来源的判定值：档位码、余额、额度与到期时间戳（unavailable 时一个都不给）。"""
    probes: list = []
    if not isinstance(account, dict) or account.get("unavailable"):
        return probes
    for org in account.get("orgs") or []:
        if not isinstance(org, dict):
            continue
        _add_text(probes, "account", org.get("plan_code"))
        _add_number(probes, "account", org.get("balance_minor"))
        _add_number(probes, "account", org.get("entitlement_ends_at_ms"))
        for row in org.get("quota") or []:
            if isinstance(row, dict):
                for key in ("granted", "consumed", "available", "period_end_ms"):
                    _add_number(probes, "account", row.get(key))
        for row in org.get("grants") or []:
            if isinstance(row, dict):
                _add_text(probes, "account", row.get("plan_code"))
                _add_number(probes, "account", row.get("ends_at_ms"))
        devices = org.get("desktop_devices")
        if isinstance(devices, dict):
            for key in ("bound", "limit"):
                _add_number(probes, "account", devices.get(key))
    return probes


def _source_probes(facts: dict, account: dict) -> list:
    """本轮注入值里能当引用证据的判定项：(来源种类, 展示值, 判定正则)。"""
    return (_pricing_probes(facts.get("pricing")) + _download_probes(facts.get("download"))
            + _mcp_probes(facts.get("mcp")) + _account_probes(account))


def _match_probes(reply: str, probes: list) -> dict[str, list[str]]:
    """挑出真的出现在回复里的注入值：来源种类 → 命中的值（去重、保序）。"""
    matched: dict[str, list[str]] = {}
    for kind, value, pattern in probes:
        if not pattern.search(reply):
            continue
        hit = matched.setdefault(kind, [])
        if value not in hit:
            hit.append(value)
    return matched


def _cited_sources(reply: str, facts: dict, account: dict) -> list[dict]:
    """本轮回答实际引用的注入事实 → 可点来源；一个都没引用就返回空数组。"""
    matched = _match_probes(reply, _source_probes(facts, account))
    return [{"kind": kind, "href": SOURCE_ENTRIES[kind], "matched": matched[kind]}
            for kind in SOURCE_KINDS if matched.get(kind)]


# -- 输入模型 ------------------------------------------------------------------

class ChatInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)
    message: str = Field(min_length=1, max_length=MAX_MESSAGE_CHARS)


# -- 端点 ---------------------------------------------------------------------

@router.get("/state")
def user_state(request: Request, identity: dict = Depends(current_identity)):
    uid = _user_id(identity)
    user = identity.get("user") or {}
    with _conn() as conn:
        count = conn.execute(
            "SELECT COUNT(*) FROM user_messages WHERE user_id=?", (uid,)).fetchone()[0]
    facts = _product_facts(_facts_root(request))
    return {
        "identity": {
            "name": user.get("display_name") or _mask_email(user.get("email") or ""),
            "email_verified": user.get("email_verified_at_ms") is not None,
        },
        "persona": DEFAULT_PERSONA,
        "capabilities": CAPABILITIES,
        "links": PUBLIC_LINKS,
        "counts": {"messages": int(count)},
        # 事实块版本号与缺失项：侧栏据此判断服务端读到的是哪一份真源。
        "facts": {"version": facts["version"], "missing": facts["missing"]},
        "now": _now(),
    }


@router.get("/history")
def user_history(request: Request, identity: dict = Depends(current_identity)):
    return {"messages": _history(_user_id(identity))}


@router.delete("/history")
def user_history_clear(identity: dict = Depends(current_identity)):
    """清空本人对话历史：只删本人（按 user_id）、可重复调用（幂等）、未登录 401。"""
    uid = _user_id(identity)
    with _conn() as conn:
        cursor = conn.execute("DELETE FROM user_messages WHERE user_id=?", (uid,))
        conn.commit()
        deleted = cursor.rowcount
    return {"deleted": int(deleted), "at": _now()}


@router.get("/account")
def user_account(request: Request, identity: dict = Depends(current_identity)):
    """本人账户只读摘要：档位、余额、当期额度、设备授权与赠送到期。"""
    return _account_summary(request, identity)


def _client_gone(request: Request) -> bool:
    """探测客户端是否已断开（尽力而为）。

    为什么需要：侧栏「停止」只 abort 浏览器侧请求，服务端模型照样返回；本端点是
    **同步 def**（FastAPI 用 ``anyio.to_thread.run_sync`` 放进线程池），线程里不能直接
    ``await``，所以借 anyio 的线程 token 把协程交回事件循环执行。
    已断开说明用户明确不要这一轮：整轮（用户消息 + 助手消息）都不写历史，
    否则界面显示「已停止」、刷新后历史里却冒出这一轮。

    为什么不能用 ``request.is_disconnected()``：它的实现是「预先 ``cs.cancel()`` 的
    CancelScope 里 ``await self._receive()``」，只有 receive 全程没有 checkpoint 时才
    拿得到消息。真机实测（真实 app + 真实 uvicorn + 真实 TCP abort）：ASGI 栈里只要有
    任意一个 ``BaseHTTPMiddleware``，``BaseHTTPMiddleware.receive_or_disconnect`` 一进门
    的 ``anyio.create_task_group()`` 就是 checkpoint，已到手的 ``http.disconnect`` 被取消
    丢弃 → 恒为 False，被 abort 的那一轮照常写进历史。本仓真实 app 恰好有两个
    （``app/main.py`` 的 ``RequestTracingMiddleware`` 与 ``admin_surface_gate``）。
    所以这里改成**有界手动读** ``request._receive()``：给一次真实的等待窗口，
    让 disconnect 消息能穿过中间件栈被读出来。

    为什么失败要按「未断开」：探测只是锦上添花，绝不能因为它出错就静默丢历史——
    宁可照旧写历史，也不能让一轮对话凭空消失。拿不到 ``_receive``、不在 anyio 线程、
    探测抛任何异常，一律 False。

    尽力而为的边界：中间代理 / HTTP2 不一定及时把断开传播到服务端，
    探测返回 False 只代表「此刻没看到断开」，不代表客户端一定还连着。
    """
    receive = getattr(request, "_receive", None)
    if receive is None:
        # 拿不到通道就按未断开处理，绝不静默丢历史。
        return False

    async def _probe() -> bool:
        with anyio.move_on_after(CLIENT_GONE_PROBE_TIMEOUT_SECONDS):
            message = await receive()
            return isinstance(message, dict) and message.get("type") == "http.disconnect"
        return False

    try:
        return anyio.from_thread.run(_probe)
    except Exception:  # noqa: BLE001 - 探测失败一律按未断开，绝不静默丢历史
        return False


@router.post("/chat")
def user_chat(payload: ChatInput, request: Request,
              identity: dict = Depends(current_identity)):
    uid = _user_id(identity)
    if not _rate_ok(uid):
        raise ApiError(429, "RATE_LIMITED", "问得太快了，歇一分钟再试。")
    key = os.environ.get("DEEPSEEK_API_KEY", "").strip()
    if not key:
        raise ApiError(503, "MODEL_NOT_CONFIGURED",
                       "助手还没接上模型：服务端未配置 DEEPSEEK_API_KEY。")

    try:
        account = _account_summary(request, identity)
    except Exception:  # noqa: BLE001 - 账户读不到时如实标注，不让整轮对话失败
        account = {"orgs": [], "unavailable": True}

    # 事实块现读现算：真源读不到时只标缺失，不让整轮对话失败，也不编造数值。
    facts = _product_facts(_facts_root(request))

    system = (DEFAULT_PERSONA + "\n\n公开入口（可作为 open_url 动作给出）：\n"
              + json.dumps(PUBLIC_LINKS, ensure_ascii=False)
              + "\n\n当前用户账户摘要（只读、本人数据；unavailable=true 表示暂时读不到）：\n"
              + json.dumps(account, ensure_ascii=False)
              + "\n\n" + FACTS_BLOCK_TITLE + "：\n"
              + json.dumps(facts, ensure_ascii=False)
              + "\n\n" + FACTS_DISCIPLINE
              + "\n\n" + ACTION_PROTOCOL)
    messages = [{"role": "system", "content": system}]
    for item in _history(uid, PROMPT_HISTORY_TURNS):
        messages.append({
            "role": "user" if item["role"] == "user" else "assistant",
            "content": item["body"],
        })
    messages.append({"role": "user", "content": payload.message})

    try:
        resp = httpx.post(
            os.environ.get("DEEPSEEK_BASE_URL", DEFAULT_MODEL_BASE_URL) + "/chat/completions",
            headers={"Authorization": f"Bearer {key}", "Content-Type": "application/json"},
            json={"model": os.environ.get("SUPERBRAIN_CHAT_MODEL", "deepseek-chat"),
                  "messages": messages, "temperature": MODEL_TEMPERATURE,
                  "max_tokens": MODEL_MAX_TOKENS},
            timeout=MODEL_TIMEOUT_SECONDS)
    except httpx.HTTPError as exc:
        raise ApiError(502, "MODEL_UNREACHABLE", f"模型请求失败：{exc.__class__.__name__}") from exc
    if resp.status_code >= 400:
        raise ApiError(502, "MODEL_ERROR", f"模型返回 HTTP {resp.status_code}")
    try:
        raw_reply = resp.json()["choices"][0]["message"]["content"].strip()
    except Exception as exc:  # noqa: BLE001
        raise ApiError(502, "MODEL_BAD_RESPONSE", "模型返回格式不认识") from exc

    # 动作协议行不进历史，也不进用户看到的回复。
    reply, actions = _parse_actions(raw_reply)
    # 来源按「这轮回答实际引用了哪些注入值」判定，不按关键词猜：编造的价格不挂来源。
    sources = _cited_sources(reply, facts, account)

    at = _now()
    if _client_gone(request):
        # 客户端已断开（侧栏「停止」）：整轮不写历史，照常 200 —— 响应会被丢弃，
        # 但形状与正常路径一致，不给调用方多一种状态码要处理。
        return {"reply": reply, "actions": actions, "sources": sources, "at": at}
    with _conn() as conn:
        conn.execute(
            "INSERT INTO user_messages (user_id, role, body, at) VALUES (?, 'user', ?, ?)",
            (uid, payload.message, at))
        conn.execute(
            "INSERT INTO user_messages (user_id, role, body, at) VALUES (?, 'assistant', ?, ?)",
            (uid, reply, at))
        conn.commit()
    return {"reply": reply, "actions": actions, "sources": sources, "at": at}
