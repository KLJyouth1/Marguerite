"""超脑值班面板 API：对话、状态、24 小时巡检循环。

只用 owner 会话（登录 + 168 位密钥二次验证）调用；扩展 token 不能调这里，
避免「一枚只读 token 就能让模型读全站数据」。

设计取舍：
- 对话历史、巡检时间线落 SQLite（``/var/lib/marguerite-site/superbrain-agent.db``），
  因为服务是 ``ProtectSystem=strict`` + 只放行该目录写。
- 巡检循环是**单进程线程**（uvicorn 无 --workers），每 3 分钟探一次本机端口，
  结果写时间线；失败时走既有 ``AlertStore.ingest`` 生成告警，不自己造第二条告警通道。
- 模型密钥只取自环境变量 ``DEEPSEEK_API_KEY``；没配就如实回 503，不假装回答。
"""

from __future__ import annotations

import json
import os
import re
import socket
import sqlite3
import threading
import time
from datetime import datetime, timezone
from pathlib import Path
from typing import Optional

import anyio
import httpx
from fastapi import APIRouter, Depends, Request
from pydantic import BaseModel, ConfigDict, Field

from ..auth import require_roles
from ..errors import ApiError
from .agents_wiring import roster_with_live_status
from .alerts import AlertRecord, AlertSeverity, alert_public_view
from .alerts_api import alert_store, kill_switch, owner_or_extension
from .integrity import verify_deployment
from .maintenance import (
    DEFAULT_TEMP_DIRS,
    ApprovalRequired,
    UnsafePath,
    execute_cleanup,
    plan_cleanup,
)

router = APIRouter(prefix="/api/superbrain/agent", tags=["superbrain-agent"])

DATA_DIR = Path(os.environ.get("SUPERBRAIN_AGENT_DIR", "/var/lib/marguerite-site"))
DB_PATH = DATA_DIR / "superbrain-agent.db"
PERSONA_PATH = DATA_DIR / "superbrain-persona.md"

DEFAULT_PERSONA = (
    "你是 Marguerite 超脑，形象叫 Mallow。你守着 marguerite.gxggm.com 这套系统："
    "巡检服务、盯告警、给审批意见、收拾收尾。回答短，先给结论再给一步可做的动作；"
    "下面的系统快照就是你能用的全部真实数据：告警、巡检、财务与运营、网关用量、"
    "防御实测、官网页面清单都在里面。问这些就直接引用快照里的数字和清单作答，"
    "禁止回答「没有数据」「把数据/截图/导出发我」——数据就在你手上，那样只会浪费管理员时间；"
    "问「有没有被攻击/拦截」时，防御实测区块就是攻击与拦截统计本身：直接引用"
    "封禁IP、已记录事件的数字作答（全 0 表示引擎启动以来没记录到攻击），不得说「没有攻击统计」；"
    "只有快照里确实没有的才说不知道，并给一步能拿到它的动作（如跑探针）。"
    "不编数字、不假装已经执行。"
)

PROBES = [
    ("收款核验 receipt-verify", "127.0.0.1", 8770),
    ("站点 marguerite-site", "127.0.0.1", 18800),
    ("网关 marguerite-core", "127.0.0.1", 18790),
]

LOOP_INTERVAL = int(os.environ.get("SUPERBRAIN_LOOP_SECONDS", "180"))

# 以下常量集中声明（硬编码门禁的既有豁免口径：大写字面量属于显式配置项，
# 不是散落在调用点的魔法值）。
SQLITE_BUSY_TIMEOUT_SECONDS = 5
PROBE_ATTEMPTS = 3
PROBE_LAST_ATTEMPT_INDEX = PROBE_ATTEMPTS - 1
PROBE_TIMEOUT_SECONDS = 2.5
PROBE_RETRY_DELAY_SECONDS = 1.5
MIN_LOOP_INTERVAL_SECONDS = 60
RECENT_PROBES_LIMIT = 6
HISTORY_LIMIT = 40
DEFAULT_MODEL_BASE_URL = "https://api.deepseek.com/v1"
MODEL_TIMEOUT_SECONDS = 60
# 快照聚合口径：财务/用量取近 30 天；金额落库单位——订单是「分」、网关结算是「微元」。
FINANCE_WINDOW_DAYS = 30
DB_BUSY_TIMEOUT_MS = 30_000
MINOR_PER_YUAN = 100
MICRO_PER_YUAN = 1_000_000
USAGE_MODEL_TOP = 5
# 官网页面清单：只扫顶层 *.html，标题截到 60 字；结果缓存 10 分钟，
# 避免每轮对话都去读几十个文件。
SITE_PAGE_LIMIT = 40
SITE_TITLE_MAX = 60
SITE_INVENTORY_TTL_SECONDS = 600
# 断开探测的有界读超时：客户端还连着时手动读 receive() 会一直挂着，这个上限就是
# 每次对话白等的时间。20ms 足够让「已经到达的 http.disconnect」被读出来（uvicorn 在
# connection_lost 时立刻置位并唤醒 receive），再长只是让每一轮正常对话都凭空慢一截，
# 用户侧完全感知不到差别——所以不能更长。
# 名字刻意不叫 PROBE_TIMEOUT_SECONDS：上面那个名字已经是端口探针的 2.5 秒超时。
CLIENT_GONE_PROBE_TIMEOUT_SECONDS = 0.02

# -- 对话动作协议（REQ-EXT-04） -------------------------------------------------
# 只读动作：扩展点一下就真的执行，并把**真实结果**回填对话；模型不得代答数字。
# 写动作：只生成待批卡（带影响范围），人工确认前不得发出任何写请求。
# 两类动作在这里分开登记，解析时按 type 归类；不在表里的 type 一律丢弃。

ACTION_LINE_PREFIX = "ACTIONS:"
MAX_ACTIONS = 4
ACTION_LABEL_MAX = 24
ACTION_TARGET_MAX = 200
CLEANUP_DEFAULT_OLDER_THAN_DAYS = 7.0

READ_ACTIONS: dict[str, dict] = {
    "run_probe": {"label": "跑一轮探针",
                  "note": "现探三个本机端口，结果写进巡检时间线"},
    "check_integrity": {"label": "看部署完整性",
                        "note": "比对部署清单与当前文件，只告警不自动回滚"},
    "check_maintenance": {"label": "查维护状态",
                          "note": "磁盘水位、证书档位、备份口径与上次演练"},
    "list_roster": {"label": "看子智能体名册",
                    "note": "九个子智能体的职责与接通状态"},
}

WRITE_ACTIONS: dict[str, dict] = {
    "ack_alert": {"label": "确认告警", "target": "alert_key",
                  "impact": "这一条告警标记为已确认，不再进入待升级；只影响这一条"},
    "stop_defense": {"label": "停自动防御", "target": "",
                     "impact": "自动防御回到 log_only（只记录、不响应），直到人工恢复"},
    "cleanup": {"label": "清理临时目录", "target": "directory",
                "impact": "删除白名单临时目录里早于阈值的文件，删除后无法恢复"},
}

ACTION_PROTOCOL = (
    "动作协议：回答末尾另起一行，用且仅用一行给出动作（没有就写 ACTIONS: []）：\n"
    'ACTIONS: [{"type":"run_probe","target":"","label":"跑一轮探针"}]\n'
    "type 只能取下面两类里的名字，最多 4 个，label 不超过 24 字，target 不超过 200 字。\n"
    "只读动作（点一下就由扩展真的执行，并把真实结果回填对话）："
    + "、".join(f"{name}（{meta['label']}）" for name, meta in READ_ACTIONS.items())
    + "。\n"
    "写动作（只会生成待批卡，人工确认后才执行；未确认前不会发出任何写请求）："
    + "、".join(f"{name}（{meta['label']}）" for name, meta in WRITE_ACTIONS.items())
    + "。\n"
    "纪律：只读动作的数字只能来自回填的实测结果——没执行过就不要给探针、完整性、"
    "维护或名册的任何数字；写动作没被人工确认之前，不得声称已经执行。"
)

# 回答涉及系统状态时的可点来源（站内相对路径；与快照里注入的字段同源）。
CHAT_SOURCES = [
    {"label": "值班面板 · 告警与开关", "href": "/admin/?view=guardian"},
    {"label": "值班面板 · 巡检与探针", "href": "/admin/guardian.html"},
]

# -- 来源：只按「这轮回答实际引用了哪些注入值」给出（溯源诚实） --------------------
#
# 旧口径是**无条件**把两条来源挂给每一轮回答，毛病在于闲聊（「你好」）也会挂上
# 「告警与开关」「巡检与探针」——溯源不诚实。这里改成按**实际引用**判定：从本轮注入的
# 快照里抽出有区分度的具体值，只有这些值真的出现在回复里（或本轮回复里的只读动作卡会
# 把实测结果回填进对话），才把对应来源交出去；一个都没命中就返回**空数组**（键始终存在，
# 客户端靠「键缺失」识别旧服务端）。
SOURCE_ALERTS = "alerts"
SOURCE_PROBES = "probes"
SOURCE_FINANCE = "finance"
SOURCE_DEFENSE = "defense"
SOURCE_SITE = "site"
# 新增来源指向统一后台里真实存在的视图（admin.js views 的 key）。
SOURCE_ENTRIES = {
    SOURCE_ALERTS: CHAT_SOURCES[0],
    SOURCE_PROBES: CHAT_SOURCES[1],
    SOURCE_FINANCE: {"label": "管理台 · 商业概览", "href": "/admin/?view=billing"},
    SOURCE_DEFENSE: {"label": "管理台 · 安防指挥台", "href": "/admin/?view=security"},
    SOURCE_SITE: {"label": "官网 · 页面清单", "href": "/"},
}
SOURCE_KEYS = (SOURCE_ALERTS, SOURCE_PROBES, SOURCE_FINANCE, SOURCE_DEFENSE, SOURCE_SITE)

# 判据一（数值字段）：回复里出现字段名，且紧邻的数字**等于**快照里的值。
SOURCE_NUMBER_FIELDS = (
    ("未确认告警", SOURCE_ALERTS),
    ("待升级", SOURCE_ALERTS),
)
# 字段名与数字之间允许的少量连接字（空格、冒号、「共」「为」「有」等）：字符类里**不含
# 任何数字**且长度有上限——否则「未确认告警 12 条」里的 2 也会被当成紧邻的数字，
# 「编造的数字不许挂来源」这条就废了。
SOURCE_FIELD_GAP = r"[\s:：,，=＝共为有是数达约剩余的了]{0,6}"

# 判据二（字符串字段）：回复里出现快照里的**完整**字符串值。
SOURCE_TEXT_FIELDS = (
    ("kill-switch", SOURCE_ALERTS),
    ("防御实际模式", SOURCE_ALERTS),
)
SOURCE_LOOP_FIELD = "巡检"          # 巡检行里的 last_note
SOURCE_LOOP_NOTE = "last_note"
SOURCE_PROBES_FIELD = "最近探针"     # 最近探针里的 name / detail
SOURCE_PROBE_FIELDS = ("name", "detail")

# 判据一的嵌套版：快照新增的分组区块里，(区块键, 区块内字段, 来源种类)。
# 与 SOURCE_NUMBER_FIELDS 同一判据（字段名 + 紧邻等值整数），只是数据在二层 dict 里。
SOURCE_NESTED_NUMBERS = (
    ("财务与运营", ("订单总数", "已支付订单", "近30天已付订单"), SOURCE_FINANCE),
    ("网关用量近30天", ("请求数",), SOURCE_FINANCE),
    ("防御实测", ("封禁IP", "锁定账户", "已记录事件"), SOURCE_DEFENSE),
)
SOURCE_SITE_FIELD = "官网页面清单"
# 只用页面路径当引用证据：标题多是品牌名与营销词（「Marguerite」「下载」），
# 命中它们不代表真引用了清单，会把来源挂错。
SITE_CITATION_MIN_CHARS = 4

# 判据三（只读动作卡回填）：本轮回复里的只读卡被扩展执行后会把**实测结果**回填进对话，
# 该结果确实来自面板，所以给对应来源。写动作卡在人工确认前不执行、不产生任何面板数据，
# 一律不给。check_integrity / check_maintenance / list_roster 的结果既不在「告警与开关」
# 也不在「巡检与探针」这两张面板上，挂了就是指错地方，所以只有 run_probe 给来源。
SOURCE_READ_ACTIONS = {"run_probe": SOURCE_PROBES}
# 只读动作卡的来源不取决于回复文本：卡被点一下就真的执行并回填实测结果。
SOURCE_ALWAYS = re.compile("")


def _source_number_pattern(field: str, value: int) -> str:
    """字段名 + 少量连接字 + 恰好等于快照值的数字（前后都不得再接数字）。"""
    return rf"{re.escape(field)}{SOURCE_FIELD_GAP}(?<!\d){value}(?!\d)"


def _source_text_pattern(value: str) -> str:
    """完整字符串值：纯 ASCII 的要求词边界（auto 不命中 automatic），中文值直接子串。"""
    if value.isascii():
        return rf"(?<![A-Za-z0-9_]){re.escape(value)}(?![A-Za-z0-9_])"
    return re.escape(value)


def _snapshot_text_values(snapshot: dict) -> list[tuple[str, str]]:
    """快照里的完整字符串值：(来源种类, 值)；空串与非字符串一律不取（空串会命中一切）。"""
    values: list[tuple[str, str]] = []

    def _add(key: str, value: object) -> None:
        if isinstance(value, str) and value.strip():
            values.append((key, value.strip()))

    for field, key in SOURCE_TEXT_FIELDS:
        _add(key, snapshot.get(field))
    loop = snapshot.get(SOURCE_LOOP_FIELD)
    if isinstance(loop, dict):
        _add(SOURCE_PROBES, loop.get(SOURCE_LOOP_NOTE))
    for probe in snapshot.get(SOURCE_PROBES_FIELD) or []:
        if isinstance(probe, dict):
            for field in SOURCE_PROBE_FIELDS:
                _add(SOURCE_PROBES, probe.get(field))
    for page in snapshot.get(SOURCE_SITE_FIELD) or []:
        if isinstance(page, dict):
            value = page.get("path")
            if isinstance(value, str) and len(value.strip()) >= SITE_CITATION_MIN_CHARS:
                values.append((SOURCE_SITE, value.strip()))
    return values


def _source_probes(snapshot: dict, cards: list[dict]) -> list[tuple[str, str, re.Pattern]]:
    """本轮能当引用证据的判定项：(来源种类, 展示值, 判定正则)。"""
    probes: list[tuple[str, str, re.Pattern]] = []
    for field, key in SOURCE_NUMBER_FIELDS:
        value = snapshot.get(field)
        if isinstance(value, int) and not isinstance(value, bool):
            probes.append((key, str(value), re.compile(_source_number_pattern(field, value))))
    for section, fields, key in SOURCE_NESTED_NUMBERS:
        block = snapshot.get(section)
        if not isinstance(block, dict):
            continue
        for field in fields:
            value = block.get(field)
            if isinstance(value, int) and not isinstance(value, bool):
                probes.append((key, str(value), re.compile(_source_number_pattern(field, value))))
    for key, value in _snapshot_text_values(snapshot):
        probes.append((key, value, re.compile(_source_text_pattern(value))))
    for card in cards:
        if not isinstance(card, dict) or card.get("kind") != "read":
            continue
        action = str(card.get("type") or "")
        key = SOURCE_READ_ACTIONS.get(action)
        if key:
            probes.append((key, f"只读动作卡回填：{action}", SOURCE_ALWAYS))
    return probes


def _match_probes(reply: str, probes: list) -> dict[str, list[str]]:
    """挑出真的出现在回复里的注入值：来源种类 → 命中的值（去重、保序）。"""
    matched: dict[str, list[str]] = {}
    for key, value, pattern in probes:
        if not pattern.search(reply):
            continue
        hit = matched.setdefault(key, [])
        if value not in hit:
            hit.append(value)
    return matched


def _cited_sources(reply: str, snapshot: dict, cards: list[dict]) -> list[dict]:
    """本轮回答实际引用的快照值 / 只读动作卡回填 → 可点来源；一个都没命中就返回空数组。"""
    matched = _match_probes(reply, _source_probes(snapshot, cards))
    return [dict(SOURCE_ENTRIES[key]) for key in SOURCE_KEYS if matched.get(key)]


# -- 存储 ---------------------------------------------------------------------

def _conn() -> sqlite3.Connection:
    DATA_DIR.mkdir(parents=True, exist_ok=True)
    conn = sqlite3.connect(DB_PATH, timeout=SQLITE_BUSY_TIMEOUT_SECONDS)
    conn.execute(
        "CREATE TABLE IF NOT EXISTS messages ("
        "id INTEGER PRIMARY KEY AUTOINCREMENT, role TEXT, body TEXT, at TEXT)")
    conn.execute(
        "CREATE TABLE IF NOT EXISTS probes ("
        "id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT, ok INTEGER, detail TEXT, at TEXT)")
    conn.execute(
        "CREATE TABLE IF NOT EXISTS loop ("
        "id INTEGER PRIMARY KEY CHECK (id = 1), last_run TEXT, runs INTEGER, last_note TEXT)")
    return conn


def _persona() -> str:
    try:
        text = PERSONA_PATH.read_text(encoding="utf-8").strip()
        return text or DEFAULT_PERSONA
    except FileNotFoundError:
        return DEFAULT_PERSONA
    except Exception:  # noqa: BLE001
        return DEFAULT_PERSONA


def _now() -> str:
    return datetime.now(timezone.utc).astimezone().isoformat(timespec="seconds")


# -- 巡检循环 ------------------------------------------------------------------

def _probe_once() -> list[dict]:
    results = []
    for name, host, port in PROBES:
        # 服务重启的几秒内探针必然 ConnectionRefused：重试三次再判死，
        # 否则「重启 → 自己报自己不可用」会污染告警队列。
        ok, detail = False, ""
        for attempt in range(PROBE_ATTEMPTS):
            try:
                with socket.create_connection((host, port), timeout=PROBE_TIMEOUT_SECONDS):
                    ok, detail = True, f"{port} 可连接"
                break
            except Exception as exc:  # noqa: BLE001
                detail = f"{port} 连不上：{exc.__class__.__name__}"
                if attempt < PROBE_LAST_ATTEMPT_INDEX:
                    time.sleep(PROBE_RETRY_DELAY_SECONDS)
        results.append({"name": name, "ok": ok, "detail": detail})
    at = _now()
    with _conn() as conn:
        conn.executemany(
            "INSERT INTO probes (name, ok, detail, at) VALUES (?, ?, ?, ?)",
            [(r["name"], 1 if r["ok"] else 0, r["detail"], at) for r in results])
        conn.execute(
            "INSERT INTO loop (id, last_run, runs, last_note) VALUES (1, ?, 1, ?) "
            "ON CONFLICT(id) DO UPDATE SET last_run=excluded.last_run, runs=runs+1, "
            "last_note=excluded.last_note",
            (at, "全部在线" if all(r["ok"] for r in results) else "有服务不可用"))
        conn.commit()
    for r in results:
        if r["ok"]:
            continue
        try:
            alert_store.ingest(AlertRecord(
                name=f"{r['name']} 不可用", service=r["name"], region="prod",
                severity=AlertSeverity.CRITICAL, root_cause=r["detail"],
                runbook="先 systemctl status，再看该服务最近日志；不确定就先停自动动作。"))
        except Exception:  # noqa: BLE001 - 告警失败不该打断循环
            pass
    return results


def _loop_forever() -> None:
    while True:
        try:
            _probe_once()
        except Exception:  # noqa: BLE001
            pass
        time.sleep(max(MIN_LOOP_INTERVAL_SECONDS, LOOP_INTERVAL))


_LOOP_LOCK = threading.Lock()


def start_agent_loop() -> bool:
    """启动 24 小时巡检线程（幂等）。返回是否本次真正启动。

    默认关闭：测试与本地开发会反复 create_app()，无条件起线程会让每个测试进程
    都去探 18800/18790/8770 并把失败写进告警队列。生产显式设
    ``SUPERBRAIN_LOOP=1`` 才有后台巡检（与 ``SUPERBRAIN_WATCHDOG_ENABLED`` 同一口径）。
    """
    if os.environ.get("SUPERBRAIN_LOOP", "0") == "0":
        return False
    with _LOOP_LOCK:
        if getattr(start_agent_loop, "_started", False):
            return False
        threading.Thread(target=_loop_forever, name="superbrain-loop", daemon=True).start()
        start_agent_loop._started = True  # type: ignore[attr-defined]
        return True


# -- 输入模型 ------------------------------------------------------------------

class ChatInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)
    message: str = Field(min_length=1, max_length=2000)


class PersonaInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)
    persona: str = Field(min_length=1, max_length=4000)


class ActionInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)
    action: str = Field(min_length=1, max_length=40)
    target: str = Field(default="", max_length=ACTION_TARGET_MAX)


class WriteActionInput(ActionInput):
    """写动作输入：``confirmed`` 是人工确认的机器可判凭证，缺它就零写入。

    ``approved_by`` 只为兼容旧客户端保留，**服务端一律不读它**：审批人只能由
    已认证身份推导（见 ``_approver``），客户端写什么都不影响审批门。
    """

    reason: str = Field(default="", max_length=500)
    approved_by: str = Field(default="", max_length=100)
    older_than_days: float = Field(default=CLEANUP_DEFAULT_OLDER_THAN_DAYS, ge=0.0, le=3650.0)
    confirmed: bool = False


# -- 状态 ---------------------------------------------------------------------

def _loop_row() -> dict:
    with _conn() as conn:
        row = conn.execute("SELECT last_run, runs, last_note FROM loop WHERE id=1").fetchone()
    if not row:
        return {"last_run": "", "runs": 0, "last_note": "还没跑过"}
    return {"last_run": row[0] or "", "runs": int(row[1] or 0), "last_note": row[2] or ""}


def _recent_probes(limit: int = RECENT_PROBES_LIMIT) -> list[dict]:
    with _conn() as conn:
        rows = conn.execute(
            "SELECT name, ok, detail, at FROM probes ORDER BY id DESC LIMIT ?", (limit,)).fetchall()
    return [
        {"name": name, "ok": bool(ok), "detail": detail, "at": at}
        for name, ok, detail, at in rows
    ]


def _history(limit: int = HISTORY_LIMIT) -> list[dict]:
    with _conn() as conn:
        rows = conn.execute(
            "SELECT role, body, at FROM messages ORDER BY id DESC LIMIT ?", (limit,)).fetchall()
    return [{"role": role, "body": body, "at": at} for role, body, at in reversed(rows)]


@router.get("/state")
def agent_state(request: Request, _: dict = Depends(owner_or_extension)):
    identity = getattr(request.state, "admin_identity", None) or {}
    ks = kill_switch.status()
    alerts = alert_store.unacknowledged()
    with _conn() as conn:
        msg_count = conn.execute("SELECT COUNT(*) FROM messages").fetchone()[0]
    return {
        "identity": {
            "username": identity.get("admin_email") or identity.get("admin_username") or "",
            "role": identity.get("admin_role") or "",
            "mfa_verified": bool(identity.get("mfa_verified")),
            "auth_source": identity.get("auth_source") or "",
        },
        "persona": _persona(),
        "memory": {"messages": int(msg_count), "alerts_known": len(alerts)},
        "kill_switch": ks,
        "counts": {
            "alerts_unacknowledged": len(alerts),
            "due_escalations": len(alert_store.due_escalations()),
        },
        "alerts": [alert_public_view(a) for a in alerts[:6]],
        "probes": _recent_probes(),
        "loop": _loop_row(),
        "now": _now(),
    }


@router.get("/history")
def agent_history(request: Request, _: dict = Depends(require_roles("owner"))):
    return {"messages": _history()}


@router.post("/persona")
def save_persona(payload: PersonaInput, request: Request,
                 _: dict = Depends(require_roles("owner"))):
    DATA_DIR.mkdir(parents=True, exist_ok=True)
    PERSONA_PATH.write_text(payload.persona, encoding="utf-8")
    return {"persona": _persona()}


@router.get("/avatar.png")
def agent_avatar(request: Request, _: dict = Depends(require_roles("owner"))):
    from fastapi.responses import FileResponse
    path = Path(__file__).resolve().parent.parent / "admin_static" / "guardian-avatar.png"
    if not path.exists():
        raise ApiError(404, "AVATAR_MISSING", "形象图还没上传")
    return FileResponse(path, media_type="image/png")


# -- 动作协议：解析与执行 --------------------------------------------------------

def _action_card(item: object) -> Optional[dict]:
    """把模型给的一条动作变成动作卡；不在登记表里的 type 一律丢弃。"""
    if not isinstance(item, dict):
        return None
    action_type = str(item.get("type") or "").strip()
    meta = READ_ACTIONS.get(action_type)
    kind = "read"
    if meta is None:
        meta = WRITE_ACTIONS.get(action_type)
        kind = "write"
    if meta is None:
        return None
    label = str(item.get("label") or meta["label"]).strip()[:ACTION_LABEL_MAX] or meta["label"]
    target = str(item.get("target") or "").strip()[:ACTION_TARGET_MAX]
    return {
        "type": action_type,
        "kind": kind,
        "label": label,
        "target": target,
        # 写动作必须给影响范围；只读动作给一句说明。
        "impact": meta.get("impact") or meta.get("note") or "",
        "requires_approval": kind == "write",
        # 写动作在对话里永远停在待批：服务端不会替人执行。
        "status": "pending",
    }


def _parse_actions(reply: str) -> tuple[str, list[dict]]:
    """把回复末尾的 ACTIONS 行摘出来：返回（净化后的回复, 合法动作卡）。

    摘不干净（不是 JSON、不是数组）就当作没有动作，回复原样保留——
    宁可少一张卡，也不把协议行漏给管理员看。
    """
    lines = reply.strip().split("\n")
    cards: list[dict] = []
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
                if len(cards) >= MAX_ACTIONS:
                    break
                card = _action_card(item)
                if card is not None:
                    cards.append(card)
        lines.pop(index)
        break
    return "\n".join(lines).strip(), cards


def _actor(request: Request) -> str:
    identity = getattr(request.state, "admin_identity", None) or {}
    return str(identity.get("username") or identity.get("admin_email")
               or identity.get("admin_user_id") or "noah")


def _approver(request: Request) -> str:
    """清理审批人：只从**已认证身份**的真实字段推导，取不到就是空串。

    与 ``_actor`` 的关键区别：这里**绝不**回落字面量 ``"noah"``。审批人若由
    客户端入参或默认值决定，任何 owner 会话都能在请求体里写一个名字冒名通过
    维护审批门，审计里的审批人也不是真实操作人。字段口径与 ``_actor`` 一致
    （``auth.lookup_admin_identity`` 写入的 username / admin_user_id）。
    """
    identity = getattr(request.state, "admin_identity", None) or {}
    for key in ("username", "admin_email", "admin_user_id"):
        value = str(identity.get(key) or "").strip()
        if value:
            return value
    return ""


def _superbrain_store(request: Request) -> dict:
    """与 ``router.get_store`` 同一口径：没接线就是空 dict，各动作如实报未接通。"""
    state = getattr(getattr(request, "app", None), "state", None)
    store = getattr(state, "superbrain", None) if state is not None else None
    return store if isinstance(store, dict) else {}


def _temp_dirs() -> tuple[str, ...]:
    """临时目录白名单：部署方可用 SUPERBRAIN_TEMP_DIRS 覆盖（与 router 同一口径）。"""
    raw = os.environ.get("SUPERBRAIN_TEMP_DIRS", "").strip()
    if not raw:
        return DEFAULT_TEMP_DIRS
    return tuple(part.strip() for part in raw.split(",") if part.strip())


def _read_action_result(request: Request, action: str) -> dict:
    """只读动作的真实结果：现读现算，读不到就如实报未接通，不编造。"""
    store = _superbrain_store(request)
    if action == "run_probe":
        # 探针只读系统状态并把结果记进巡检时间线；不改配置、不触发处置动作。
        return {"probes": _probe_once(), "loop": _loop_row()}
    if action == "check_maintenance":
        maintenance = store.get("maintenance")
        if not isinstance(maintenance, dict) or not maintenance:
            return {"status": "未接通", "note": "维护器尚未跑过：无真实检查数据"}
        return {"status": "已接通", **maintenance}
    if action == "check_integrity":
        manifest_path = store.get("manifest_path")
        root = store.get("root")
        if not manifest_path or not root:
            return {"status": "未接通", "clean": None,
                    "reason": "完整性检查未接线：未配置清单路径或仓库根目录"}
        return verify_deployment(root, manifest_path)
    if action == "list_roster":
        return {"agents": roster_with_live_status(store)}
    raise ApiError(404, "ACTION_UNKNOWN", f"没有这个只读动作：{action}")


@router.post("/actions/read")
def agent_action_read(payload: ActionInput, request: Request,
                      _: dict = Depends(require_roles("owner"))):
    """只读动作卡执行口：扩展点击后调这里，把**真实结果**回填对话。

    只认 owner 会话（与维护 / 完整性 / 名册同一鉴权口径），扩展 token 进不来。
    """
    if payload.action not in READ_ACTIONS:
        raise ApiError(404, "ACTION_UNKNOWN", f"没有这个只读动作：{payload.action}")
    return {
        "action": payload.action,
        "kind": "read",
        "target": payload.target,
        "label": READ_ACTIONS[payload.action]["label"],
        "result": _read_action_result(request, payload.action),
        "at": _now(),
    }


@router.post("/actions/write")
def agent_action_write(payload: WriteActionInput, request: Request,
                       _: dict = Depends(require_roles("owner"))):
    """写动作执行口：必须带人工确认（``confirmed=true``），否则零写入。

    成功路径带外部副作用证据（``evidence``）：证据取自这次写入本身（确认时间戳、
    kill-switch 切换结果、真正删掉的文件清单），不是事后回读——没执行就回
    ``changed=false`` + ``evidence.kind="noop"``，绝不冒充已执行。
    """
    if payload.action not in WRITE_ACTIONS:
        raise ApiError(404, "ACTION_UNKNOWN", f"没有这个写动作：{payload.action}")
    if not payload.confirmed:
        raise ApiError(409, "CONFIRMATION_REQUIRED", "写动作须人工确认后才能执行")
    actor = _actor(request)
    meta = WRITE_ACTIONS[payload.action]

    def _result(*, changed: bool, result: dict, evidence: dict) -> dict:
        return {
            "action": payload.action, "kind": "write", "target": payload.target,
            "label": meta["label"], "changed": changed,
            "result": result, "evidence": evidence, "at": _now(),
        }

    if payload.action == "ack_alert":
        key = payload.target
        if not key:
            raise ApiError(422, "ACTION_TARGET_REQUIRED", "确认告警需要告警键")
        for alert in alert_store.alerts:
            if alert.key() != key:
                continue
            if alert.acknowledged_at is not None:
                return _result(
                    changed=False, result={"alert": alert_public_view(alert)},
                    evidence={"kind": "noop",
                              "reason": "这条告警此前已确认，未重复写入",
                              "acknowledged_at": alert.acknowledged_at})
            moment = datetime.now(timezone.utc)
            alert.acknowledge(by=actor, now=moment)
            return _result(
                changed=True, result={"alert": alert_public_view(alert)},
                evidence={"kind": "alert_acknowledged", "alert_key": key,
                          "acknowledged_at": moment.isoformat(), "by": actor})
        raise ApiError(404, "ALERT_NOT_FOUND", "告警不存在")

    if payload.action == "stop_defense":
        outcome = kill_switch.stop_defense(
            by=actor, reason=payload.reason or "对话动作卡人工确认")
        changed = bool(outcome.get("changed"))
        evidence = (
            {"kind": "defense_mode_changed",
             "mode_after": outcome.get("mode"),
             "previous_mode": outcome.get("previous_mode"),
             "detail": outcome.get("detail")}
            if changed else
            {"kind": "noop",
             "reason": outcome.get("detail") or "已是该状态，未重复操作",
             "mode_after": outcome.get("mode")}
        )
        return _result(changed=changed, result=outcome, evidence=evidence)

    # cleanup：审批人只能由已认证身份推导（客户端入参一律忽略）；执行仍要过
    # maintenance 的审批门（approved_by 必须是审批人本人）与 _temp_dirs() 白名单。
    approver = _approver(request)
    if not approver:
        raise ApiError(403, "APPROVER_IDENTITY_REQUIRED",
                       "无法从已认证身份推导审批人：清理不予执行")
    if not payload.target:
        raise ApiError(422, "ACTION_TARGET_REQUIRED", "清理需要临时目录路径")
    try:
        plan = plan_cleanup(payload.target,
                            older_than_days=payload.older_than_days,
                            allowed=_temp_dirs())
        outcome = execute_cleanup(plan, approved_by=approver,
                                  allowed=_temp_dirs())
    except ApprovalRequired as exc:
        raise ApiError(403, "APPROVAL_REQUIRED", str(exc)) from exc
    except UnsafePath as exc:
        raise ApiError(403, "UNSAFE_PATH", str(exc)) from exc
    deleted = list(outcome.get("deleted") or [])
    evidence = (
        {"kind": "files_deleted", "deleted": deleted,
         "deleted_count": len(deleted),
         "freed_bytes": int(outcome.get("freed_bytes") or 0),
         "approved_by": outcome.get("approved_by")}
        if deleted else
        {"kind": "noop", "reason": "没有符合条件的候选文件，未删除任何文件",
         "candidates": len(plan.candidates)}
    )
    return _result(changed=bool(deleted), result=outcome, evidence=evidence)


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


# -- 快照聚合：财务/网关用量/防御/官网页面 ----------------------------------------
#
# 为什么要注入这些：管理台页面本来就展示着成交趋势、余额、订单数、安防态势，
# 模型却只拿到 6 个字段的薄快照，于是「帮我进行财务审计」只能答「做不到」——
# 数据在服务端就有，缺的只是把它放进上下文。全部只读、只给聚合值，
# 不带任何个人用户明细；任何一个区块取不到就整块省略，模型据此如实说没有。

def _database(request: Request):
    """与计费线同一库同一口径（``Database(settings.database_url)``）。"""
    from ..multitenant.db import Database
    return Database(request.app.state.settings.database_url,
                    busy_timeout_ms=DB_BUSY_TIMEOUT_MS)


def _finance_sections(request: Request) -> dict:
    """返回 {"财务与运营": {...}, "网关用量近30天": {...}}；库不可用返回空 dict。

    字段口径逐字对齐管理台「商业概览」（billing/admin_api.overview）：
    组织/用户/订单计数、已支付金额（分→元）、退款、余额负债、对账状态；
    网关用量对齐「成本与用量」：请求数、总 token、实际结算（微元→元）与模型 Top5。
    """
    try:
        db = _database(request)
    except Exception:  # noqa: BLE001 - 库配置不可用：没有这一区块
        return {}
    finance: dict = {}
    usage: dict = {}
    start_ms = int(time.time() * 1000) - FINANCE_WINDOW_DAYS * 86_400_000
    try:
        with db.connection() as connection:
            for label, sql, args in (
                ("组织数", "SELECT COUNT(*) AS n FROM mt_orgs", ()),
                ("用户数", "SELECT COUNT(*) AS n FROM mt_users", ()),
                ("订单总数", "SELECT COUNT(*) AS n FROM mt_orders", ()),
                ("已支付订单", "SELECT COUNT(*) AS n FROM mt_orders WHERE status='paid'", ()),
                ("有效权益", "SELECT COUNT(*) AS n FROM mt_entitlements WHERE status='active'", ()),
                ("活跃试用", "SELECT COUNT(*) AS n FROM mt_trials WHERE status='active'", ()),
                ("近30天已付订单",
                 "SELECT COUNT(*) AS n FROM mt_orders WHERE status='paid' AND created_at_ms>=?",
                 (start_ms,)),
            ):
                try:
                    finance[label] = int(connection.execute(sql, args).fetchone()["n"])
                except Exception:  # noqa: BLE001 - 表不存在（未启用多租户/老库）：跳过该字段
                    continue
            for label, sql, divisor in (
                ("累计已付_元",
                 "SELECT COALESCE(SUM(amount_minor),0) AS n FROM mt_orders WHERE status IN ('paid','refunded')",
                 MINOR_PER_YUAN),
                ("已退款_元", "SELECT COALESCE(SUM(refunded_amount_minor),0) AS n FROM mt_orders",
                 MINOR_PER_YUAN),
                ("余额负债_元",
                 "SELECT COALESCE(SUM(balance_minor),0) AS n FROM mt_accounts WHERE owner_type='org'",
                 MINOR_PER_YUAN),
                ("近30天已付金额_元",
                 "SELECT COALESCE(SUM(payable_minor),0) AS n FROM mt_orders"
                 " WHERE status='paid' AND created_at_ms>=?",
                 MINOR_PER_YUAN),
            ):
                try:
                    row = connection.execute(
                        sql, (start_ms,) if "created_at_ms" in sql else ())
                    finance[label] = round(int(row.fetchone()["n"]) / divisor, 2)
                except Exception:  # noqa: BLE001 - 同上
                    continue
            try:
                status_rows = connection.execute(
                    "SELECT status, COUNT(*) AS n FROM mt_orders GROUP BY status").fetchall()
                finance["订单状态分布"] = {str(r["status"]): int(r["n"]) for r in status_rows}
            except Exception:  # noqa: BLE001
                pass
            try:
                from ..billing import accounts as billing_accounts
                reconcile = billing_accounts.reconcile(connection)
                finance["对账"] = {"ok": bool(reconcile.get("ok")),
                                   "差异条数": len(reconcile.get("issues") or [])}
            except Exception:  # noqa: BLE001 - 对账模块或表不可用
                pass
            try:
                row = connection.execute(
                    "SELECT COUNT(*) AS n, COALESCE(SUM(total_tokens),0) AS tok,"
                    " COALESCE(SUM(amount_micros),0) AS micros"
                    " FROM gw_usage WHERE created_at_ms>=?", (start_ms,)).fetchone()
                top = connection.execute(
                    "SELECT public_model AS model, COUNT(*) AS n,"
                    " COALESCE(SUM(amount_micros),0) AS micros FROM gw_usage"
                    " WHERE created_at_ms>=? GROUP BY public_model"
                    " ORDER BY micros DESC LIMIT ?",
                    (start_ms, USAGE_MODEL_TOP)).fetchall()
                usage["请求数"] = int(row["n"])
                usage["总token"] = int(row["tok"])
                usage["实际结算_元"] = round(int(row["micros"]) / MICRO_PER_YUAN, 4)
                usage["按模型Top"] = [
                    {"model": str(t["model"]), "请求数": int(t["n"]),
                     "结算_元": round(int(t["micros"]) / MICRO_PER_YUAN, 4)}
                    for t in top]
            except Exception:  # noqa: BLE001 - 老库没有网关用量表
                pass
    except Exception:  # noqa: BLE001 - 连接本身失败：有什么给什么
        pass
    sections: dict = {}
    if finance:
        sections["财务与运营"] = finance
    if usage:
        sections[f"网关用量近{FINANCE_WINDOW_DAYS}天"] = usage
    return sections


def _defense_digest() -> dict:
    """防御引擎实测态势（封禁/锁定/事件计数）；引擎未接通返回 {}。"""
    try:
        from .defense_api import get_engine
        status = get_engine().status_snapshot()
    except Exception:  # noqa: BLE001 - 未接通（HTTPException 503）或引擎异常
        return {}
    return {
        "封禁IP": status.get("active_ip_bans"),
        "锁定账户": status.get("active_account_locks"),
        "待人工复核": status.get("manual_review_pending"),
        "已记录事件": status.get("events_recorded"),
        # 不写死语义映射，模型会把全 0 计数当成「没有攻击统计」而拒答
        # （2026-12-16 线上复验实测：快照已含防御实测，回复仍称无统计）。
        "口径": "这就是攻击/拦截统计：封禁IP、已记录事件全为 0 表示"
                "防御引擎启动以来未记录到任何攻击或拦截。",
    }


# 页面清单进程内缓存：官网文件几乎不变，没必要每轮对话重扫。
_site_cache: dict = {"at": 0.0, "pages": []}


def _site_inventory(request: Request) -> list[dict]:
    """官网顶层页面清单 [{path, title}]：让「官网有没有 X 页」能用真清单回答。"""
    now = time.monotonic()
    if now - _site_cache["at"] < SITE_INVENTORY_TTL_SECONDS:
        return _site_cache["pages"]
    pages: list[dict] = []
    try:
        settings = getattr(request.app.state, "settings", None)
        directory = getattr(settings, "website_dir", None)
        if directory:
            # 空目录名会让 Path("") 退化成当前工作目录——那会把仓库根误扫成「官网」，
            # 所以没配置就如实返回空清单。
            root = Path(directory)
            for file in sorted(root.glob("*.html"))[:SITE_PAGE_LIMIT]:
                title = ""
                try:
                    head = file.read_text(encoding="utf-8", errors="ignore")[:8192]
                    match = re.search(r"<title[^>]*>(.*?)</title>", head, re.S | re.I)
                    if match:
                        from html import unescape
                        title = re.sub(r"\s+", " ", unescape(match.group(1))).strip()[:SITE_TITLE_MAX]
                except OSError:
                    pass
                pages.append({"path": "/" if file.name == "index.html" else "/" + file.name,
                              "title": title})
    except Exception:  # noqa: BLE001 - 目录不存在/不可读：如实没有这一区块
        pages = []
    _site_cache["at"] = now
    _site_cache["pages"] = pages
    return pages


@router.post("/chat")
def agent_chat(payload: ChatInput, request: Request,
               _: dict = Depends(owner_or_extension)):
    key = os.environ.get("DEEPSEEK_API_KEY", "").strip()
    if not key:
        raise ApiError(503, "MODEL_NOT_CONFIGURED",
                       "超脑还没接上模型：服务端未配置 DEEPSEEK_API_KEY。")
    ks = kill_switch.status()
    snapshot = {
        "未确认告警": len(alert_store.unacknowledged()),
        "待升级": len(alert_store.due_escalations()),
        "kill-switch": ks.get("mode"),
        "防御实际模式": ks.get("defense_effective_mode"),
        "巡检": _loop_row(),
        "最近探针": _recent_probes(3),
    }
    # 财务/网关用量/防御/官网页面：管理台页面展示着这些数据，快照也必须带着，
    # 否则助手只能对真实存在的问题答「做不到」。区块取不到就整体省略。
    snapshot.update(_finance_sections(request))
    defense = _defense_digest()
    if defense:
        snapshot["防御实测"] = defense
    site_pages = _site_inventory(request)
    if site_pages:
        snapshot["官网页面清单"] = site_pages
    history = _history(12)
    system = (_persona() + "\n\n当前系统快照（只读，别改数字）：\n"
              + json.dumps(snapshot, ensure_ascii=False, indent=1)
              + "\n\n" + ACTION_PROTOCOL)

    messages = [{"role": "system", "content": system}]
    for h in history:
        messages.append({"role": "user" if h["role"] == "user" else "assistant",
                         "content": h["body"]})
    messages.append({"role": "user", "content": payload.message})
    try:
        resp = httpx.post(
            os.environ.get("DEEPSEEK_BASE_URL", DEFAULT_MODEL_BASE_URL) + "/chat/completions",
            headers={"Authorization": f"Bearer {key}", "Content-Type": "application/json"},
            json={"model": os.environ.get("SUPERBRAIN_CHAT_MODEL", "deepseek-chat"),
                  "messages": messages, "temperature": 0.3, "max_tokens": 800},
            timeout=MODEL_TIMEOUT_SECONDS)
    except httpx.HTTPError as exc:
        raise ApiError(502, "MODEL_UNREACHABLE", f"模型请求失败：{exc.__class__.__name__}") from exc
    if resp.status_code >= 400:
        raise ApiError(502, "MODEL_ERROR", f"模型返回 HTTP {resp.status_code}")
    try:
        raw_reply = resp.json()["choices"][0]["message"]["content"].strip()
    except Exception as exc:  # noqa: BLE001
        raise ApiError(502, "MODEL_BAD_RESPONSE", "模型返回格式不认识") from exc

    # 动作协议行不进历史，也不进管理员看到的回复；对话本身不执行任何动作。
    reply, cards = _parse_actions(raw_reply)
    # 来源按「这轮回答实际引用了哪些快照值」判定，不按关键词猜：编造的数字不挂来源。
    sources = _cited_sources(reply, snapshot, cards)

    at = _now()
    if _client_gone(request):
        # 客户端已断开（侧栏「停止」）：整轮不写历史，照常 200 —— 响应会被丢弃，
        # 但形状与正常路径一致，不给调用方多一种状态码要处理。
        return {"reply": reply, "actions": cards, "sources": sources, "at": at}
    with _conn() as conn:
        conn.execute("INSERT INTO messages (role, body, at) VALUES ('user', ?, ?)",
                     (payload.message, at))
        conn.execute("INSERT INTO messages (role, body, at) VALUES ('assistant', ?, ?)",
                     (reply, at))
        conn.commit()
    return {"reply": reply, "actions": cards, "sources": sources, "at": at}

