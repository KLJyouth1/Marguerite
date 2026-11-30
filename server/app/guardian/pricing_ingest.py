"""大管家吃定价截图、自己制定价格卡（定价摄入流程）。

流程（缺一不可）：存档截图 → 视觉提取 → 校验价格卡 → diff → 提案
（含影响预估）→ 只有 Noah 批准后才激活（版本化，旧版保留）→ 全程审计。
手动录入 JSON 是后备通道，走同样的 validate → diff → proposal → 批准后激活，
不走视觉提取。

计费口径只引用、不改动（来源：marguerite-pricing/docs/design/
pricing-calculator.py，数字不许改）：
  锚 1 积分 = 0.0024 美元上游成本；积分面值 0.02 元（40 元 / 2000 积分）；
  成本上限 0.0175 元/积分；利润下限 0.0025 元/积分（每包 5.00 元）；
  支付通道费率 0.6%；汇率默认 7.00 元/美元；期望情形峰时占比 60%。
影响预估直接复用计算器的公式（任务画像与任务混合权重原样照抄，
只算、不改口径）；最坏利润沿用计算器 §3 的锚口径。

与计费引擎的价格卡 schema 对齐（server/app/pricing/price_cards.py）：
  必填 provider/model/input_miss/output；价格 flat 数或 {peak, offpeak}；
  input_hit 缺失按 hit = miss；三个方向须同为 flat 或同为峰谷；
  currency 非 USD 须给 fx（人民币/美元汇率，CNY→USD 除以 fx，与 fx.py 一致）；
  peak_windows 用 {weekdays: [0..6，周一=0], start, end}，end 须晚于 start
  （不支持跨午夜窗口），时区在顶层 peak_timezone（默认 UTC）；
  version 用 vN 字符串（如 v1），激活时按旧版数 +1 重新编号；
  规范化后的候选卡可直接交给引擎 PriceCard.from_dict。
  任务原文写的是 days 字符串与整数版本号，本模块同时接受这两种写法
  再规范化为引擎形态（见 normalize_card），差异见汇报。

红线：
- 不存图片本身、不存任何密钥：截图只存引用（路径/URL/文件引用），
  截图与价格卡只含公开定价数字；疑似密钥 / 内嵌图片数据一律拒绝入库。
- 未配置模型时绝不伪造提取结果；模型返回非 JSON / 缺字段时不猜、不补。
- 定价改动是高风险动作：只有 approver == "noah" 才能批准激活，绝不自动应用。
- 本模块不发真实模型调用以外的网络请求；不改 registry / adapters /
  audit / tools 的现有文件；只用标准库。

与 guardian 包的衔接：本文件放在 ``server/app/guardian/`` 下时，
``from .adapters import adapter_for`` 与 ``from .contract import ...``
正常解析；若所在包里还没有那些模块（staging 组装前），导入失败时
退化为“待模型配置”，不崩溃。测试用假适配器 / 假 registry 注入，
不调真实模型。
"""

from __future__ import annotations

import json
import math
import re
import uuid
from datetime import date, datetime, timezone
from types import SimpleNamespace
from typing import Any, Optional

# -- guardian 依赖（延迟/容错导入；缺失时退化为待配置，不伪造） --------
try:
    from .adapters import adapter_for as _adapter_for
except Exception:  # noqa: BLE001 - staging 组装前 adapters 可能不在包里
    try:
        from guardian.adapters import adapter_for as _adapter_for  # type: ignore
    except Exception:  # noqa: BLE001
        _adapter_for = None  # type: ignore[assignment]

try:
    from .contract import CapabilityNeed as _CapabilityNeed
    from .contract import ModelRequest as _ModelRequest
except Exception:  # noqa: BLE001
    try:
        from guardian.contract import CapabilityNeed as _CapabilityNeed  # type: ignore
        from guardian.contract import ModelRequest as _ModelRequest  # type: ignore
    except Exception:  # noqa: BLE001
        _CapabilityNeed = None  # type: ignore[assignment]
        _ModelRequest = None  # type: ignore[assignment]

# -- 计费口径常量（照抄 pricing-calculator.py，不许改） -------------------
ANCHOR_USD_PER_CREDIT = 0.0024  # 锚：1 积分 = 0.0024 美元上游成本
PACK_PRICE_CNY = 40.0            # 包价
PACK_CREDITS = 2000              # 包内积分
CREDIT_FACE_CNY = 0.02           # 积分面值（元）
COST_CEILING_PER_CREDIT_CNY = 0.0175
PROFIT_FLOOR_PER_CREDIT_CNY = 0.0025
PROFIT_FLOOR_PER_PACK_CNY = 5.00  # 每包利润下限（2000 × 0.0025）
PAYMENT_FEE_RATE = 0.006         # 支付通道费率（微信/支付宝约 0.6%）
FX_CNY_PER_USD = 7.00            # 汇率（元/美元）
PEAK_SHARE = 0.60                # 期望情形：按成本计，峰时请求占比
# 任务画像与任务混合权重：计算器原文照抄（建模用典型值，非实测统计）。
TASK_PROFILES = {
    "chat": {"in": 1500, "hit_ratio": 0.0, "out": 800},
    "coding": {"in": 8000, "hit_ratio": 0.0, "out": 3000},
    "video": {"in": 2000, "hit_ratio": 0.0, "out": 1000},
    "office": {"in": 30000, "hit_ratio": 0.0, "out": 5000},
    "bigcode": {"in": 50000, "hit_ratio": 0.5, "out": 10000},
}
TASK_CREDIT_SHARE = {"coding": 0.40, "chat": 0.25, "office": 0.20, "video": 0.15}

# -- 价格卡 schema --------------------------------------------------------
REQUIRED_FIELDS = ("provider", "model", "input_miss", "output")
PRICE_DIRECTIONS = ("input_miss", "input_hit", "output")
DIRECTION_LABELS = {
    "input_miss": "输入（未命中）",
    "input_hit": "输入（缓存命中）",
    "output": "输出",
}
ALLOWED_UNITS = ("per_million_tokens", "per_1m_tokens", "per_million_token")
ALLOWED_CURRENCIES_RE = re.compile(r"^[A-Za-z]{3}$")
_VERSION_RE = re.compile(r"^[vV]([1-9]\d*)$")
WEEKDAYS = ("Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun")
# Mon=0 … Sun=6（datetime.weekday()，与引擎 price_cards.py 一致）。
WEEKDAY_TO_INT = {name: i for i, name in enumerate(WEEKDAYS)}
_TIME_RE = re.compile(r"^([01]\d|2[0-3]):[0-5]\d$")
_DATE_RE = re.compile(r"^\d{4}-\d{2}-\d{2}$")
# 内嵌图片 / 疑似密钥：截图登记时一律拒绝，绝不入库。
_FORBIDDEN_RECORD_KEYS = ("image_b64", "image_bytes", "image_data",
                          "api_key", "apikey", "secret", "token", "password")

EXTRACTION_PROMPT = (
    "你看到的是一张模型定价截图（公开定价数字）。请只输出一个 JSON 对象，"
    "不要输出任何其他文字、不要猜测、不要补全截图上没有的数字。\n"
    "JSON 字段：provider（服务商标识，如 deepseek）、model（模型标识）、"
    "currency（货币 3 字母代码，如 USD）、input_miss、input_hit、output"
    "（美元/每百万 token；峰谷价用 {\"peak\": 数字, \"offpeak\": 数字}，"
    "无峰谷用单个数字；价格必须 > 0；三个方向须同为 flat 或同为峰谷价；"
    "input_hit 截图上没有就不要写这个字段）、"
    "peak_timezone（可选，时区名，如 UTC）、peak_windows（可选，峰时窗口列表，"
    "每项 {weekdays: [0..6 的整数，周一=0], start: HH:MM, end: HH:MM}，"
    "end 须晚于 start，不支持跨午夜窗口）、weekend_offpeak（可选，布尔）、"
    "holidays（可选，YYYY-MM-DD 列表）、source（可选，来源页）。\n"
    "截图上没有的信息一律不要写；不确定的数字不要写，宁可缺字段。"
)

STATUS_PENDING_MODEL_CONFIG = "pending_model_config"
STATUS_EXTRACT_FAILED = "extract_failed"


def _now_iso() -> str:
    return datetime.now(timezone.utc).isoformat()


def _is_number(value: Any) -> bool:
    return isinstance(value, (int, float)) and not isinstance(value, bool) \
        and math.isfinite(value)


def _floor_sig(x: float, sig: int = 2) -> int:
    """向下取整到 sig 位有效数字（照抄 pricing-calculator.py）。"""
    if x <= 0:
        return 0
    order = 10 ** (math.floor(math.log10(x)) - sig + 1)
    return int(math.floor(x / order) * order)


def _parse_date(value: Any) -> Optional[date]:
    """解析 YYYY-MM-DD 或 ISO 日期时间；解析失败返回 None。"""
    if not isinstance(value, str) or not value:
        return None
    if _DATE_RE.fullmatch(value):
        try:
            return date.fromisoformat(value)
        except ValueError:
            return None
    try:
        return datetime.fromisoformat(value.replace("Z", "+00:00")).date()
    except ValueError:
        return None


# -- 存储：截图登记 + 价格卡版本化（内存态；持久化由部署方决定） ---------
class PricingCardStore:
    """截图登记 + 价格卡版本库（内存态）。

    价格卡按 (provider, model) 分组保存版本历史；激活只追加新版本，
    旧版保留备查，绝不覆盖、绝不删除。
    """

    def __init__(self) -> None:
        self.screenshots: dict[str, dict[str, Any]] = {}
        self._cards: dict[tuple[str, str], list[dict[str, Any]]] = {}
        self.proposals: dict[str, dict[str, Any]] = {}

    # -- 截图 --
    def put_screenshot(self, record: dict[str, Any]) -> dict[str, Any]:
        self.screenshots[record["screenshot_id"]] = dict(record)
        return dict(record)

    def get_screenshot(self, screenshot_id: str) -> Optional[dict[str, Any]]:
        found = self.screenshots.get(screenshot_id)
        return dict(found) if found is not None else None

    # -- 价格卡 --
    def active_card(self, provider: str, model: str) -> Optional[dict[str, Any]]:
        history = self._cards.get((provider, model)) or []
        return dict(history[-1]) if history else None

    def history(self, provider: str, model: str) -> list[dict[str, Any]]:
        return [dict(c) for c in self._cards.get((provider, model)) or []]

    def add_version(self, card: dict[str, Any]) -> dict[str, Any]:
        key = (card["provider"], card["model"])
        history = self._cards.setdefault(key, [])
        versioned = dict(card)
        # 版本号用引擎的 vN 字符串（v1、v2…），与价格卡 JSON 口径一致。
        versioned["version"] = f"v{len(history) + 1}"
        history.append(versioned)
        return dict(versioned)

    def put_proposal(self, proposal: dict[str, Any]) -> dict[str, Any]:
        self.proposals[proposal["proposal_id"]] = proposal
        return proposal


_DEFAULT_STORE = PricingCardStore()


def _store(store: Optional[PricingCardStore]) -> PricingCardStore:
    return store if store is not None else _DEFAULT_STORE


# -- 1. 截图存档登记 --------------------------------------------------------
def store_screenshot(record: dict[str, Any],
                     *, store: Optional[PricingCardStore] = None) -> dict[str, Any]:
    """登记一张定价截图：只存引用，不存图片本身，不存任何密钥。

    record 字段：screenshot_id（必填）、file_ref（必填，路径/URL/文件引用）、
    source（可选，默认 "noah"）、received_at（可选，默认现在 UTC）。
    截图本身只含公开定价数字。file_ref 为 ``data:`` 内嵌图片、或 record
    含图片字节/密钥类字段时拒绝登记（ValueError）。
    """
    if not isinstance(record, dict):
        raise ValueError("截图登记须传 dict")
    screenshot_id = record.get("screenshot_id")
    file_ref = record.get("file_ref")
    if not isinstance(screenshot_id, str) or not screenshot_id.strip():
        raise ValueError("截图登记缺 screenshot_id（非空字符串）")
    if not isinstance(file_ref, str) or not file_ref.strip():
        raise ValueError("截图登记缺 file_ref（文件引用，只存引用不存图片本身）")
    if file_ref.strip().startswith("data:"):
        raise ValueError("拒绝登记：file_ref 是内嵌图片数据（data:），只存文件引用")
    for key in record:
        if str(key).lower() in _FORBIDDEN_RECORD_KEYS:
            raise ValueError(f"拒绝登记：截图记录不得含 {key}（图片字节/密钥不入库）")
    st = _store(store)
    if screenshot_id in st.screenshots:
        raise ValueError(f"截图已登记: {screenshot_id}（不覆盖、不重复登记）")
    stored = {
        "screenshot_id": screenshot_id,
        "file_ref": file_ref.strip(),
        "source": record.get("source") or "noah",
        "received_at": record.get("received_at") or _now_iso(),
    }
    if record.get("note"):
        stored["note"] = str(record["note"])
    return st.put_screenshot(stored)


# -- 价格卡校验与规范化 ------------------------------------------------------
def _validate_price(value: Any, field: str, errors: list[str]) -> None:
    if _is_number(value):
        if value <= 0:
            errors.append(f"{field} 价格须 > 0，当前为 {value}")
        return
    if isinstance(value, dict):
        extra = sorted(set(value) - {"peak", "offpeak"})
        if extra:
            errors.append(f"{field} 只允许 peak/offpeak 两个键，多余键: {extra}")
        for tier in ("peak", "offpeak"):
            if tier not in value:
                errors.append(f"{field} 为峰谷卡时缺 {tier} 价")
            elif not _is_number(value[tier]):
                errors.append(f"{field}.{tier} 须为数字，当前为 {value[tier]!r}")
            elif value[tier] <= 0:
                errors.append(f"{field}.{tier} 价格须 > 0，当前为 {value[tier]}")
        return
    errors.append(f"{field} 须为数字或 {{\"peak\": x, \"offpeak\": y}}，当前为 {value!r}")


def validate_card(candidate: Any) -> tuple[bool, list[str]]:
    """按 schema 逐项校验价格卡，返回 (ok, errors[])。

    不合法的候选一律拒绝，不入库。input_hit 缺失不报错（规范化时按
    hit = miss 补齐）；currency 缺失默认 USD；非 USD 货币须给 fx。
    """
    errors: list[str] = []
    if not isinstance(candidate, dict):
        return False, ["价格卡须为 JSON 对象"]
    for field in REQUIRED_FIELDS:
        if field not in candidate or candidate[field] in (None, ""):
            errors.append(f"缺必填字段: {field}")
    for field in ("provider", "model"):
        value = candidate.get(field)
        if value is not None and (not isinstance(value, str) or not value.strip()):
            errors.append(f"{field} 须为非空字符串")
    for direction in PRICE_DIRECTIONS:
        if direction in candidate and candidate[direction] is not None:
            _validate_price(candidate[direction], direction, errors)
    currency = candidate.get("currency") or "USD"
    if not isinstance(currency, str) or not ALLOWED_CURRENCIES_RE.fullmatch(currency):
        errors.append(f"currency 须为 3 字母代码，当前为 {currency!r}")
        currency = "USD"
    currency = currency.upper()
    fx = candidate.get("fx", candidate.get("fx_cny_per_usd"))
    if currency != "USD" and fx is None:
        errors.append(f"currency 为 {currency}（非 USD）时须给 fx（人民币/美元汇率）")
    if fx is not None and (not _is_number(fx) or fx <= 0):
        errors.append(f"fx 须为 > 0 的数字，当前为 {fx!r}")
    unit = candidate.get("unit")
    if unit is not None and unit not in ALLOWED_UNITS:
        errors.append(f"unit 须为每百万 token 计价 {sorted(ALLOWED_UNITS)}，当前为 {unit!r}")
    # 峰谷形态必须一致（引擎 price_cards.py 口径）：三个方向同为 flat 或同为峰谷。
    forms = set()
    for direction in PRICE_DIRECTIONS:
        value = candidate.get(direction)
        if value is None and direction == "input_hit":
            value = candidate.get("input_miss")
        if value is not None:
            forms.add(isinstance(value, dict))
    if len(forms) > 1:
        errors.append("input_miss/input_hit/output 须同为 flat 或同为峰谷价")
    peak_tz = candidate.get("peak_timezone")
    if peak_tz is not None and (not isinstance(peak_tz, str) or not peak_tz.strip()):
        errors.append("peak_timezone 须为非空字符串（如 UTC）")
    windows = candidate.get("peak_windows")
    if windows is not None:
        if not isinstance(windows, list):
            errors.append("peak_windows 须为列表")
        else:
            for i, window in enumerate(windows):
                if not isinstance(window, dict):
                    errors.append(f"peak_windows[{i}] 须为对象")
                    continue
                for bound in ("start", "end"):
                    value = window.get(bound)
                    if not isinstance(value, str) or not _TIME_RE.fullmatch(value):
                        errors.append(
                            f"peak_windows[{i}].{bound} 须为 HH:MM，当前为 {value!r}")
                start = _parse_hhmm(window.get("start"))
                end = _parse_hhmm(window.get("end"))
                if start is not None and end is not None and end <= start:
                    errors.append(
                        f"peak_windows[{i}] 不支持跨午夜窗口：end 须晚于 start")
                days = window.get("weekdays", window.get("days"))
                if days is None:
                    errors.append(f"peak_windows[{i}] 缺 weekdays（0-6 的非空列表）")
                elif isinstance(days, str):
                    if days not in ("weekdays", "weekend"):
                        errors.append(
                            f"peak_windows[{i}].weekdays 须为 0-6 的列表或 "
                            f"weekdays/weekend，当前为 {days!r}")
                elif isinstance(days, list):
                    if not days or any(
                            (isinstance(d, bool)
                             or (isinstance(d, int) and d not in range(7))
                             or (isinstance(d, str) and d not in WEEKDAYS))
                            or not isinstance(d, (int, str)) for d in days):
                        errors.append(
                            f"peak_windows[{i}].weekdays 须为 0-6 的非空列表"
                            f"（或 Mon..Sun），当前为 {days!r}")
                else:
                    errors.append(
                        f"peak_windows[{i}].weekdays 须为 0-6 的非空列表，"
                        f"当前为 {days!r}")
                tz = window.get("timezone")
                if tz is not None and (not isinstance(tz, str) or not tz.strip()):
                    errors.append(f"peak_windows[{i}].timezone 须为非空字符串")
    if candidate.get("weekend_offpeak") is not None \
            and not isinstance(candidate["weekend_offpeak"], bool):
        errors.append("weekend_offpeak 须为布尔值")
    holidays = candidate.get("holidays")
    if holidays is not None:
        if not isinstance(holidays, list):
            errors.append("holidays 须为 YYYY-MM-DD 列表")
        else:
            for day in holidays:
                if not isinstance(day, str) or not _DATE_RE.fullmatch(day) \
                        or _parse_date(day) is None:
                    errors.append(f"holidays 含非法日期: {day!r}（须为 YYYY-MM-DD）")
    effective_from = _parse_date(candidate.get("effective_from")) \
        if candidate.get("effective_from") is not None else None
    effective_to = _parse_date(candidate.get("effective_to")) \
        if candidate.get("effective_to") is not None else None
    if candidate.get("effective_from") is not None and effective_from is None:
        errors.append(f"effective_from 日期格式非法: {candidate['effective_from']!r}")
    if candidate.get("effective_to") is not None and effective_to is None:
        errors.append(f"effective_to 日期格式非法: {candidate['effective_to']!r}")
    if effective_from and effective_to and effective_from > effective_to:
        errors.append("effective_from 不能晚于 effective_to")
    if candidate.get("source") is not None \
            and not isinstance(candidate["source"], str):
        errors.append("source 须为字符串")
    version = candidate.get("version")
    if version is not None and version != "":
        if isinstance(version, int) and not isinstance(version, bool):
            if version < 1:
                errors.append(f"version 须为 ≥ 1 的整数或 vN 字符串，当前为 {version!r}")
        elif isinstance(version, str):
            if not _VERSION_RE.fullmatch(version):
                errors.append(f"version 须为 vN 字符串（如 v1），当前为 {version!r}")
        else:
            errors.append(f"version 须为 ≥ 1 的整数或 vN 字符串，当前为 {version!r}")
    return (not errors), errors


def _parse_hhmm(value: Any) -> Optional[tuple[int, int]]:
    """解析 HH:MM 为 (时, 分)；非法返回 None。"""
    if not isinstance(value, str) or not _TIME_RE.fullmatch(value):
        return None
    hour, minute = value.split(":")
    return int(hour), int(minute)


def _weekdays_to_ints(days: Any) -> list[int]:
    """weekdays/days 的多种写法统一成 Mon=0 … Sun=6 的整数列表。"""
    if isinstance(days, str):
        if days == "weekdays":
            return [0, 1, 2, 3, 4]
        if days == "weekend":
            return [5, 6]
        return [WEEKDAY_TO_INT[days]] if days in WEEKDAY_TO_INT else []
    out: list[int] = []
    for day in days or []:
        if isinstance(day, bool):
            continue
        if isinstance(day, int):
            out.append(day)
        elif isinstance(day, str) and day in WEEKDAY_TO_INT:
            out.append(WEEKDAY_TO_INT[day])
    return sorted(set(out))


def _normalize_version(version: Any) -> str:
    """版本号统一成引擎的 vN 字符串（如 v1）；缺失/非法时返回 ""。"""
    if isinstance(version, int) and not isinstance(version, bool) and version >= 1:
        return f"v{version}"
    if isinstance(version, str):
        match = _VERSION_RE.fullmatch(version)
        if match:
            return f"v{match.group(1)}"
    return ""


def normalize_card(candidate: dict[str, Any]) -> dict[str, Any]:
    """规范化已校验通过的价格卡：补默认值，不改任何价格数字。

    currency 缺失 → USD（大小写不敏感，统一大写）；unit 缺失 →
    per_million_tokens；input_hit 缺失 → input_hit = input_miss；
    fx 别名统一为 fx；peak_timezone 缺失 → UTC；
    peak_windows 统一成引擎 canonical 形态
    {weekdays: [0..6 的整数，周一=0], start, end}；
    weekend_offpeak 缺失 → False；holidays 缺失 → []；
    version 统一成 vN 字符串。规范化后的卡可直接交给引擎的
    PriceCard.from_dict。
    """
    card = dict(candidate)
    card["currency"] = (card.get("currency") or "USD").upper()
    unit = card.get("unit") or "per_million_tokens"
    card["unit"] = "per_million_tokens" if unit in ALLOWED_UNITS else unit
    if card.get("input_hit") is None:
        card["input_hit"] = card["input_miss"]
    if card.get("fx") is None and card.get("fx_cny_per_usd") is not None:
        card["fx"] = card["fx_cny_per_usd"]
    card.pop("fx_cny_per_usd", None)
    windows = card.get("peak_windows") or []
    normalized_windows = []
    window_tz = None
    for window in windows:
        if not isinstance(window, dict):
            continue
        if window.get("timezone") and window_tz is None:
            window_tz = window["timezone"]
        normalized_windows.append({
            "weekdays": _weekdays_to_ints(
                window.get("weekdays", window.get("days"))),
            "start": window.get("start"),
            "end": window.get("end"),
        })
    card["peak_windows"] = normalized_windows
    card["peak_timezone"] = card.get("peak_timezone") or window_tz or "UTC"
    if card.get("weekend_offpeak") is None:
        card["weekend_offpeak"] = False
    if card.get("holidays") is None:
        card["holidays"] = []
    if card.get("version") is not None:
        card["version"] = _normalize_version(card.get("version"))
    return card


# -- 影响预估（按锚重算 40 元包利润；只算、不改口径） -------------------------
def _price_usd(card: dict[str, Any], direction: str, tier: str) -> float:
    raw = card[direction]
    price = raw[tier] if isinstance(raw, dict) else raw
    if card.get("currency") != "USD":
        return float(price) / float(card["fx"])
    return float(price)


def _tokens_per_credit(price_usd_per_m: float) -> int:
    exact = ANCHOR_USD_PER_CREDIT / price_usd_per_m * 1_000_000
    return _floor_sig(round(exact, 6))


def _credits_for(card: dict[str, Any], profile: str) -> int:
    """某任务一次请求扣多少积分：按峰时参考价算（照抄计算器 credits_for）。"""
    rates = {d: _tokens_per_credit(_price_usd(card, d, "peak"))
             for d in PRICE_DIRECTIONS}
    task = TASK_PROFILES[profile]
    miss = task["in"] * (1 - task["hit_ratio"])
    hit = task["in"] * task["hit_ratio"]
    raw = miss / rates["input_miss"] + hit / rates["input_hit"] \
        + task["out"] / rates["output"]
    return max(1, math.ceil(raw))


def _true_cost_usd(card: dict[str, Any], profile: str, tier: str) -> float:
    task = TASK_PROFILES[profile]
    miss = task["in"] * (1 - task["hit_ratio"])
    hit = task["in"] * task["hit_ratio"]
    return (miss * _price_usd(card, "input_miss", tier)
            + hit * _price_usd(card, "input_hit", tier)
            + task["out"] * _price_usd(card, "output", tier)) / 1_000_000


def _cost_per_credit_cny(card: dict[str, Any], profile: str, tier: str,
                         fx: float) -> float:
    credits = _credits_for(card, profile)
    return _true_cost_usd(card, profile, tier) * fx / credits


def _blended_cost_per_credit_cny(card: dict[str, Any], tier: str,
                                 fx: float) -> float:
    return sum(TASK_CREDIT_SHARE[k] * _cost_per_credit_cny(card, k, tier, fx)
               for k in TASK_CREDIT_SHARE)


def estimate_pack_impact(card: dict[str, Any]) -> dict[str, Any]:
    """按锚重算 40 元 / 2000 积分包的利润（只算、不改口径）。

    worst（最坏）：计算器 §3 原口径——100% 峰时、无取整红利、无缓存红利，
    每积分成本 = 锚 × 汇率。按锚的设计，价格水平本身不改变每积分锚成本，
    候选价变动体现在每积分 token 数与混合成本里；汇率变动会直接推动最坏利润。
    blended_peak（100% 峰时任务混合）与 expected（峰时占比 60%）用候选卡
    的峰/谷价 + 任务画像重算，是候选价真正起作用的地方。
    任一利润 < 5 元即标红警示（warning=True）。
    """
    fx = float(card.get("fx") or FX_CNY_PER_USD)
    fee = PACK_PRICE_CNY * PAYMENT_FEE_RATE
    anchor_cny = ANCHOR_USD_PER_CREDIT * fx
    worst_cost = anchor_cny * PACK_CREDITS + fee
    worst_profit = PACK_PRICE_CNY - worst_cost
    blended_peak_cpc = _blended_cost_per_credit_cny(card, "peak", fx)
    blended_offpeak_cpc = _blended_cost_per_credit_cny(card, "offpeak", fx)
    expected_cpc = PEAK_SHARE * blended_peak_cpc \
        + (1 - PEAK_SHARE) * blended_offpeak_cpc
    blended_peak_profit = PACK_PRICE_CNY - (blended_peak_cpc * PACK_CREDITS + fee)
    expected_profit = PACK_PRICE_CNY - (expected_cpc * PACK_CREDITS + fee)
    buffer_pool = (anchor_cny - expected_cpc) * PACK_CREDITS
    worst = min(worst_profit, blended_peak_profit, expected_profit)
    warning = worst < PROFIT_FLOOR_PER_PACK_CNY
    return {
        "method": "anchor",
        "anchor_usd_per_credit": ANCHOR_USD_PER_CREDIT,
        "fx_cny_per_usd": fx,
        "currency": card.get("currency", "USD"),
        "pack_price_cny": PACK_PRICE_CNY,
        "pack_credits": PACK_CREDITS,
        "payment_fee_cny": round(fee, 2),
        "worst_profit_cny": round(worst_profit, 2),
        "worst_cost_cny": round(worst_cost, 2),
        "blended_peak_profit_cny": round(blended_peak_profit, 2),
        "blended_peak_cost_per_credit_cny": round(blended_peak_cpc, 5),
        "expected_profit_cny": round(expected_profit, 2),
        "expected_cost_per_credit_cny": round(expected_cpc, 5),
        "buffer_pool_cny": round(buffer_pool, 2),
        "profit_floor_cny": PROFIT_FLOOR_PER_PACK_CNY,
        "warning": warning,
        "warning_message": (
            f"⚠ 最坏利润 {worst_profit:.2f} 元 < {PROFIT_FLOOR_PER_PACK_CNY:.2f} 元"
            "（利润下限），请 Noah 复核后再决定是否批准；"
            "必要时动用缓冲池或触发重定价（须提前 7 天公告）。"
            if warning else None),
        "note": "最坏利润按锚口径（100% 峰时、无取整红利）；候选价变动主要体现"
                "在每积分 token 数与混合成本（blended/expected）里，汇率变动"
                "直接推动最坏利润。数字口径与 pricing-calculator.py 一致，未改动。",
    }


# -- 4. diff ------------------------------------------------------------------
def _price_display(value: Any) -> str:
    if isinstance(value, dict):
        return f"峰时 {value.get('peak')} / 低谷 {value.get('offpeak')}"
    return str(value)


def diff_cards(current: Optional[dict[str, Any]],
               candidate: dict[str, Any]) -> list[dict[str, Any]]:
    """与当前生效卡逐项 diff，输出人类可读的 diff 列表（中文）。

    kind：new_model（新增模型）/ price_changed（价格变动）/
    peak_rule_changed（峰谷规则变动）/ effective_changed（生效期变动）/
    currency_changed（货币/汇率变动）。内容完全一致时返回 []。
    """
    candidate = normalize_card(candidate)
    if current is None:
        return [{
            "kind": "new_model",
            "field": "model",
            "old": None,
            "new": f"{candidate['provider']}/{candidate['model']}",
            "message": f"新增模型 {candidate['provider']}/{candidate['model']}"
                       "（此前无生效价格卡）",
        }]
    current = normalize_card(current)
    diffs: list[dict[str, Any]] = []
    for direction in PRICE_DIRECTIONS:
        old, new = current.get(direction), candidate.get(direction)
        if old != new:
            diffs.append({
                "kind": "price_changed",
                "field": direction,
                "old": old,
                "new": new,
                "message": f"{DIRECTION_LABELS[direction]}价格："
                           f"{_price_display(old)} → {_price_display(new)}"
                           " 美元/百万 token",
            })
    if current.get("currency") != candidate.get("currency") \
            or current.get("fx") != candidate.get("fx"):
        diffs.append({
            "kind": "currency_changed",
            "field": "currency",
            "old": current.get("currency"),
            "new": candidate.get("currency"),
            "message": f"货币/汇率：{current.get('currency')}"
                       f"（fx={current.get('fx')}）→ {candidate.get('currency')}"
                       f"（fx={candidate.get('fx')}）",
        })
    for field, label in (("peak_windows", "峰谷窗口"),
                         ("weekend_offpeak", "周末低谷"),
                         ("holidays", "节假日低谷")):
        if current.get(field) != candidate.get(field):
            diffs.append({
                "kind": "peak_rule_changed",
                "field": field,
                "old": current.get(field),
                "new": candidate.get(field),
                "message": f"{label}规则变动：{current.get(field)} → {candidate.get(field)}",
            })
    for field in ("effective_from", "effective_to"):
        if current.get(field) != candidate.get(field):
            diffs.append({
                "kind": "effective_changed",
                "field": field,
                "old": current.get(field),
                "new": candidate.get(field),
                "message": f"{field}：{current.get(field)} → {candidate.get(field)}",
            })
    return diffs


# -- 5. 提案 ------------------------------------------------------------------
def _audit(audit_log: Any, *, run_id: str, actor: str, action: str,
           target: str, result: str, reason_code: Optional[str] = None,
           approver: Optional[str] = None,
           task_id: Optional[str] = None) -> None:
    if audit_log is None:
        return
    audit_log.append(run_id=run_id, actor=actor, action=action, target=target,
                     result=result, reason_code=reason_code,
                     approver=approver, task_id=task_id)


def build_proposal(candidate: dict[str, Any], diff: list[dict[str, Any]], *,
                   current: Optional[dict[str, Any]] = None,
                   source: str = "manual", run_id: str = "",
                   audit_log: Any = None,
                   store: Optional[PricingCardStore] = None) -> dict[str, Any]:
    """生成定价提案（候选卡 + diff + 影响预估）。只生成、不激活。

    候选不合法时返回 {"status": "invalid", "errors": [...]}，不生成提案。
    合法时返回 status 为 pending_approval 的提案；最坏利润 < 5 元时
    warning=True 并附标红警示文案。生成提案记一条审计日志（若传 audit_log）。
    """
    ok, errors = validate_card(candidate)
    if not ok:
        return {"status": "invalid", "errors": errors}
    card = normalize_card(candidate)
    if current is None:
        current = _store(store).active_card(card["provider"], card["model"])
    if diff is None:
        diff = diff_cards(current, card)
    impact = estimate_pack_impact(card)
    proposal_id = uuid.uuid4().hex[:12]
    proposal = {
        "proposal_id": proposal_id,
        "status": "pending_approval",
        "source": source,
        "candidate": card,
        "current_version": (current or {}).get("version"),
        "diff": diff,
        "impact": impact,
        "warning": impact["warning"],
        "warning_message": impact["warning_message"],
        "created_at": _now_iso(),
        "requires_approver": "noah",
    }
    _store(store).put_proposal(proposal)
    _audit(audit_log, run_id=run_id or proposal_id, actor="guardian",
           action="pricing.proposal_generated",
           target=f"{card['provider']}/{card['model']}",
           result="success", task_id=proposal_id)
    return proposal


# -- 2. 视觉提取 --------------------------------------------------------------
def _build_extraction_request(screenshot: dict[str, Any],
                              prompt: Optional[str], run_id: str) -> Any:
    system_prompt = (
        "你是定价截图提取器。只输出价格表 JSON，不输出任何解释、"
        "不猜测、不补全截图上没有的数字。")
    text = (prompt or EXTRACTION_PROMPT)
    text += (f"\n\n截图登记：screenshot_id={screenshot['screenshot_id']}，"
             f"文件引用：{screenshot['file_ref']}。"
             "请按该截图的公开定价数字提取（只输出 JSON）。")
    messages = [{"role": "user", "content": text}]
    needs = None
    if _CapabilityNeed is not None:
        needs = _CapabilityNeed(vision=True, json_mode=True)
    else:
        needs = SimpleNamespace(vision=True, json_mode=True)
    if _ModelRequest is not None:
        return _ModelRequest(messages=messages, needs=needs,
                             system_prompt=system_prompt,
                             task_type="pricing_extraction", run_id=run_id)
    return SimpleNamespace(messages=messages, needs=needs,
                           system_prompt=system_prompt,
                           task_type="pricing_extraction", run_id=run_id)


def _resolve_extraction_model(model_registry: Any) -> tuple[Any, Any, list[str]]:
    """解析用于视觉提取的模型：返回 (provider, model, missing)。

    角色依次取 pricing → general；任一环节缺失都返回 missing 说明，
    调用方据此返回 pending_model_config，绝不伪造。
    """
    if model_registry is None:
        return None, None, ["model_registry 未配置"]
    model = None
    for role in ("pricing", "general"):
        getter = getattr(model_registry, "model_for_role", None)
        if callable(getter):
            model = getter(role)
            if model is not None:
                break
    if model is None:
        return None, None, ["未配置可用于定价提取的模型（角色 pricing/general 均无模型）"]
    provider = None
    providers = getattr(model_registry, "providers", None)
    if isinstance(providers, dict):
        provider = providers.get(getattr(model, "provider_id", ""))
    if provider is None:
        return None, None, [f"模型 {getattr(model, 'id', '?')} 的 provider 未注册"]
    check = getattr(model, "check_needs", None)
    if callable(check):
        needs = None
        if _CapabilityNeed is not None:
            needs = _CapabilityNeed(vision=True, json_mode=True)
        else:
            needs = SimpleNamespace(vision=True, json_mode=True)
        missing = check(needs)
        if missing:
            return provider, model, [
                f"模型 {getattr(model, 'id', '?')} 不满足视觉提取能力："
                f"{', '.join(missing)}（未知能力按不满足处理，待模型配置）"]
    return provider, model, []


def extract_pricing(model_registry: Any, *, screenshot_id: str,
                    prompt: Optional[str] = None,
                    adapter_factory: Any = None,
                    store: Optional[PricingCardStore] = None,
                    run_id: str = "") -> dict[str, Any]:
    """调已配置的模型做视觉提取：截图 → 价格表 JSON（候选卡）。

    未配置模型时返回 {"status": "pending_model_config", ...}，绝不伪造；
    模型返回非 JSON / 缺字段 / 拒答 / 空完成时返回
    {"status": "extract_failed", "reason": ...}，不猜、不补。
    成功返回 {"status": "ok", "candidate": {...}, ...}（候选卡，未激活；
    须再经 build_proposal 生成提案、Noah 批准后才生效）。
    """
    st = _store(store)
    screenshot = st.get_screenshot(screenshot_id)
    if screenshot is None:
        return {"status": "extract_failed",
                "reason": f"截图未登记: {screenshot_id}（请先用 store_screenshot 登记）"}
    provider, model, missing = _resolve_extraction_model(model_registry)
    if missing:
        return {"status": STATUS_PENDING_MODEL_CONFIG,
                "reason": "待模型配置：" + "；".join(missing)}
    try:
        if adapter_factory is not None:
            adapter = adapter_factory(provider, model)
        elif _adapter_for is not None:
            adapter = _adapter_for(provider, model)
        else:
            return {"status": STATUS_PENDING_MODEL_CONFIG,
                    "reason": "待模型配置：适配器模块未就绪（adapter_for 不可用）"}
    except Exception as exc:  # noqa: BLE001 - 原生适配器未实现等都属待配置
        return {"status": STATUS_PENDING_MODEL_CONFIG,
                "reason": f"待模型配置：适配器不可用（{exc}）"}
    request = _build_extraction_request(screenshot, prompt, run_id)
    try:
        response = adapter.call(request)
    except ValueError as exc:
        # 未配 base_url / 凭证引用等配置类失败：诚实待配置，不伪造。
        return {"status": STATUS_PENDING_MODEL_CONFIG,
                "reason": f"待模型配置：模型调用未配置（{exc}）"}
    except Exception as exc:  # noqa: BLE001
        return {"status": STATUS_EXTRACT_FAILED,
                "reason": f"模型调用失败：{exc}"}
    if getattr(response, "refusal", None) is not None:
        refusal = response.refusal
        message = getattr(refusal, "message", str(refusal))
        return {"status": STATUS_EXTRACT_FAILED,
                "reason": f"模型拒答，未提取：{message}"}
    text = (getattr(response, "text", "") or "").strip()
    if not text or getattr(response, "is_empty_completion", False):
        return {"status": STATUS_EXTRACT_FAILED,
                "reason": "模型返回空完成，未提取到价格表"}
    cleaned = text
    fence = re.search(r"```(?:json)?\s*(.*?)\s*```", cleaned, re.DOTALL)
    if fence:
        cleaned = fence.group(1).strip()
    try:
        parsed = json.loads(cleaned)
    except (ValueError, TypeError):
        return {"status": STATUS_EXTRACT_FAILED,
                "reason": "模型返回非 JSON，无法提取价格表（不猜、不补）。"
                          f"原文前 120 字：{text[:120]}"}
    if not isinstance(parsed, dict):
        return {"status": STATUS_EXTRACT_FAILED,
                "reason": "模型返回的 JSON 不是价格表对象"}
    ok, errors = validate_card(parsed)
    if not ok:
        return {"status": STATUS_EXTRACT_FAILED,
                "reason": "模型返回的价格卡缺字段/不合法：" + "；".join(errors)}
    return {
        "status": "ok",
        "candidate": normalize_card(parsed),
        "screenshot_id": screenshot_id,
        "model_id": getattr(model, "id", ""),
        "provider_id": getattr(provider, "id", ""),
    }


# -- 6. 批准与激活（只有 Noah） ----------------------------------------------
def approve_and_activate(proposal: dict[str, Any], *, approver: str,
                         audit_log: Any,
                         store: Optional[PricingCardStore] = None,
                         run_id: str = "") -> dict[str, Any]:
    """只有 Noah 批准后才生效：批准 → 版本化激活（旧版保留备查）。

    approver 必须为 "noah"，否则拒绝并记 denied 审计，不激活、不改任何卡。
    激活时新版本号 = 旧版数 + 1，effective_from 为激活时间；每一步
    （批准、激活）写审计日志，含批准人、时间、前后版本号。
    """
    st = _store(store)
    target = "unknown"
    if isinstance(proposal, dict) and isinstance(proposal.get("candidate"), dict):
        cand = proposal["candidate"]
        target = f"{cand.get('provider')}/{cand.get('model')}"
    rid = run_id or (proposal.get("proposal_id") if isinstance(proposal, dict) else "") or ""
    if not isinstance(proposal, dict) or proposal.get("status") not in (
            "pending_approval", "activated"):
        _audit(audit_log, run_id=rid, actor="guardian",
               action="pricing.proposal_approved", target=target,
               result="denied", reason_code="invalid_proposal",
               approver=approver)
        return {"status": "invalid_proposal",
                "reason": "提案无效（缺候选卡或状态不是待批准），拒绝激活"}
    if proposal.get("status") == "activated":
        return {"status": "already_active",
                "reason": "该提案已激活，不重复生成新版本",
                "card": proposal.get("activated_card")}
    if approver != "noah":
        _audit(audit_log, run_id=rid, actor="guardian",
               action="pricing.proposal_approved", target=target,
               result="denied", reason_code="approver_not_noah",
               approver=approver, task_id=proposal.get("proposal_id"))
        return {"status": "denied",
                "reason": "定价改动须 Noah 本人批准；"
                          f"当前批准人 {approver!r} 无权激活，提案保持待批准"}
    candidate = normalize_card(proposal["candidate"])
    previous = st.active_card(candidate["provider"], candidate["model"])
    previous_version = previous.get("version") if previous else None
    activated = dict(candidate)
    activated["activated_at"] = _now_iso()
    activated["activated_by"] = "noah"
    activated["proposal_id"] = proposal.get("proposal_id")
    activated["effective_from"] = activated.get("effective_from") or _now_iso()
    activated = st.add_version(activated)
    proposal["status"] = "activated"
    proposal["activated_card"] = dict(activated)
    proposal["activated_at"] = activated["activated_at"]
    _audit(audit_log, run_id=rid, actor="guardian",
           action="pricing.proposal_approved", target=target,
           result="allowed", approver="noah",
           task_id=proposal.get("proposal_id"))
    _audit(audit_log, run_id=rid, actor="guardian",
           action="pricing.card_activated", target=target,
           result="success",
           reason_code=f"{previous_version or 'none'}->{activated['version']}",
           approver="noah", task_id=proposal.get("proposal_id"))
    return {
        "status": "activated",
        "card": dict(activated),
        "version": activated["version"],
        "previous_version": previous_version,
    }


# -- 7. 手动录入 JSON（后备通道，不走视觉提取） -------------------------------
def ingest_manual_json(raw_json: Any, *, source: str = "manual",
                       store: Optional[PricingCardStore] = None,
                       audit_log: Any = None,
                       run_id: str = "") -> dict[str, Any]:
    """手动录入价格卡 JSON（Noah 或管家直接贴数字）。

    走同样的 validate → diff → proposal 流程，返回待批准的提案；
    批准与激活仍须走 approve_and_activate（approver="noah"）。
    JSON 解析失败或校验不通过时返回 {"status": "invalid", "errors": [...]}。
    """
    if isinstance(raw_json, str):
        try:
            parsed = json.loads(raw_json)
        except (ValueError, TypeError) as exc:
            return {"status": "invalid", "errors": [f"JSON 解析失败：{exc}"]}
    else:
        parsed = raw_json
    if not isinstance(parsed, dict):
        return {"status": "invalid", "errors": ["价格卡须为 JSON 对象"]}
    ok, errors = validate_card(parsed)
    if not ok:
        return {"status": "invalid", "errors": errors}
    card = normalize_card(parsed)
    st = _store(store)
    current = st.active_card(card["provider"], card["model"])
    diff = diff_cards(current, card)
    return build_proposal(card, diff, current=current, source=source,
                          run_id=run_id, audit_log=audit_log, store=st)
