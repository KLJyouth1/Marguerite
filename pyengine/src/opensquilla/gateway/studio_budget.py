"""重试预算与成本上限（工单 #38 · T4 轨缺口 4）。

审计事实（工单 #36 §4/§10）：重试是独立可追溯的新 job，但**没有上限**；`pricing.py`
里没有 video 价目；studio 侧完全没有 cost/price 字段，成本可见性只有 provider 周配额
百分比（只读不拦）。这里补三件事：

1. **预算闸**：per-shot / per-episode / per-project 三级（调研 §4.1「预算三级闸」）。
   镜头默认 ≤3 次尝试（调研 §3.6），连续同类失败两次 → 停止盲抽并给出改 prompt /
   换参考 / 换 provider 的具体对策；项目预算触顶 → 挂起待人工，不再提交任何任务。
   T3 画布写的 `shot.budget.{maxAttempts,maxCandidates,maxCostUsd}` 在这里被真消费
   （镜头级覆盖项目级），未声明的键不生效也不报错。
2. **熔断器**：provider 级连续失败计数，超过阈值开闸并带冷却窗口；冷却期内一律
   `blocked`，不是「再试一次看看」。
3. **本地成本台账**：每次尝试一条账（provider/model/秒数/状态/重试次数/参数指纹/
   计费口径），价目来源标注 `provider-quote` / `catalog` / `engine` / `unknown`，
   **读不到就写 unknown，不填一个看起来合理的数字**（调研 §4.1 flatkey 的告诫）。

计价表真源在 `opensquilla.engine.pricing.VIDEO_PRICING`（`video_price_per_second`）；
本模块优先消费它，import 失败才用镜像表，两处一致性由单测钉住。
"""

from __future__ import annotations

import hashlib
import json
import re
import time
from collections.abc import Mapping, Sequence
from typing import Any

__all__ = [
    "DEFAULT_BUDGET",
    "SHOT_BUDGET_KEYS",
    "SHOT_MAX_ATTEMPTS",
    "STOP_AFTER_SAME_FAILURE",
    "CIRCUIT_FAILURE_THRESHOLD",
    "CIRCUIT_COOLDOWN_S",
    "VIDEO_PRICE_ROWS",
    "DECLARED_RATE_KEYS",
    "ALIAS_MODEL_KEYS",
    "budget_of",
    "shot_candidate_count",
    "video_price",
    "declared_rate",
    "alias_model",
    "shot_ledger",
    "project_ledger",
    "evaluate_retry",
    "record_attempt",
    "cost_report",
    "circuit_state",
    "circuit_observe",
]

#: 单镜默认最多尝试次数（调研 §3.6：每镜默认 ≤3 次尝试）。
SHOT_MAX_ATTEMPTS = 3
#: 连续同类失败达两次 → 停止盲抽（改 prompt / 换参考 / 换 provider）。
STOP_AFTER_SAME_FAILURE = 2
#: 熔断阈值：同一 provider 连续失败次数。
CIRCUIT_FAILURE_THRESHOLD = 3
#: 熔断冷却（秒）。
CIRCUIT_COOLDOWN_S = 300.0

#: 项目级默认预算（**上限而非目标**；单位 USD）。cap<=0 视为不设上限，但仍记台账。
#: 默认给保守上限，防止无人值守把额度抽干；界面必须显示当前口径。
DEFAULT_BUDGET: dict[str, Any] = {
    "shotMaxAttempts": SHOT_MAX_ATTEMPTS,
    "shotMaxCandidates": 0,
    "shotMaxUsd": 6.0,
    "episodeMaxUsd": 60.0,
    "projectMaxUsd": 300.0,
    "stopAfterSameFailures": STOP_AFTER_SAME_FAILURE,
    "circuitFailureThreshold": CIRCUIT_FAILURE_THRESHOLD,
    "circuitCooldownSec": CIRCUIT_COOLDOWN_S,
    "source": "default",
}

#: 画布上镜头级预算（T3 前端 `ShotBudget`）→ 本模块的内部键。
#: 前端把 `shot.budget.{maxAttempts,maxCandidates,maxCostUsd}` 随整份项目 JSON 落库；
#: 不接这三个键，界面上的预算面板就只是装饰（工单 #38 对账项 1）。
SHOT_BUDGET_KEYS: dict[str, str] = {
    "maxAttempts": "shotMaxAttempts",
    "maxCandidates": "shotMaxCandidates",
    "maxCostUsd": "shotMaxUsd",
}

#: 价目镜像（与 `engine/pricing.py` 的 VIDEO_PRICING 同数值，单测对账）。
#: (模型前缀, USD/秒, 档位, 失败计费口径)；数字来自调研 §1.9/§4.2 的公开费率，
#: provider 实际报价优先，拿不到才用这张表，且 basis 会标成 provider-quote/catalog。
VIDEO_PRICE_ROWS: tuple[tuple[str, float, str, str], ...] = (
    ("seedance-2.5-pro", 0.68, "high", "success-only"),
    ("seedance-2.5", 0.20, "draft", "success-only"),
    ("seedance-2-lite", 0.07, "draft", "success-only"),
    ("seedance", 0.30, "standard", "unknown"),
    ("kling-v2-master", 0.49, "high", "charge-on-failure"),
    ("kling-v2", 0.35, "standard", "charge-on-failure"),
    ("kling", 0.094, "draft", "charge-on-failure"),
    ("veo", 0.40, "high", "unknown"),
    ("gemini-omni", 0.02, "draft", "unknown"),
    ("hailuo", 0.05, "draft", "refund-on-failure"),
    ("minimax", 0.05, "draft", "refund-on-failure"),
    ("runway", 0.12, "standard", "charge-on-failure"),
    ("pika", 0.08, "standard", "success-only"),
    ("ltx", 0.04, "draft", "unknown"),
    ("wan", 0.02, "draft", "unknown"),
    ("vidu", 0.04, "draft", "unknown"),
)


#: 档案可声明的「按秒单价」键（provider 实报价从这里进来，代码不猜厂商费率）。
DECLARED_RATE_KEYS: tuple[str, ...] = (
    "usdPerSecond",
    "usd_per_second",
    "pricePerSecondUsd",
    "price_per_second_usd",
    "quotedUsdPerSecond",
    "costUsdPerSecond",
)
#: 档案可声明的「本别名按哪个已列价型号记」——本机桥（muse2api 一类）套壳常用。
ALIAS_MODEL_KEYS: tuple[str, ...] = (
    "pricedAs",
    "priced_as",
    "upstreamModel",
    "upstream_model",
    "catalogModel",
    "catalog_model",
)


def _num(value: Any, default: float = 0.0) -> float:
    try:
        return float(value)
    except (TypeError, ValueError):
        return default


def _jobs(project: Mapping[str, Any]) -> list[dict[str, Any]]:
    return [job for job in (project.get("jobs") or []) if isinstance(job, Mapping)]


def _positive_number(value: Any) -> float | None:
    """只收「正数」上限：0/负数/字符串/None 一律视为没填（不拿脏值去熔断）。"""
    if isinstance(value, bool) or value is None:
        return None
    try:
        number = float(value)
    except (TypeError, ValueError):
        return None
    if number <= 0 or number != number:  # NaN 也不采信
        return None
    return number


def budget_of(
    project: Mapping[str, Any] | None, shot: Mapping[str, Any] | None = None
) -> dict[str, Any]:
    """预算 = 默认值 + `project.budget` 覆盖 + `shot.budget` 覆盖（镜头级更具体，胜出）。

    只认已知键；未知键与非法值点名进 `unknownKeys` / `ignoredKeys`，不静默吞掉，
    也不拿脏值当上限（`shot.budget.maxAttempts = "x"` 不能把闸门变成 0 次）。
    """
    merged = dict(DEFAULT_BUDGET)
    unknown: list[str] = []
    ignored: list[str] = []
    raw = (project or {}).get("budget")
    if isinstance(raw, Mapping):
        for key, value in raw.items():
            if key in DEFAULT_BUDGET:
                merged[key] = value
            else:
                unknown.append(str(key))
        merged["source"] = "project+default"
    shot_raw = (shot or {}).get("budget")
    if isinstance(shot_raw, Mapping):
        applied: list[str] = []
        for key, value in shot_raw.items():
            internal = SHOT_BUDGET_KEYS.get(str(key))
            if internal is None:
                unknown.append(f"shot.budget.{key}")
                continue
            number = _positive_number(value)
            if number is None:
                ignored.append(f"shot.budget.{key}={value!r}")
                continue
            if internal.endswith("Attempts") or internal.endswith("Candidates"):
                merged[internal] = int(number)
            else:
                merged[internal] = number
            applied.append(str(key))
        if applied:
            merged["source"] = (
                "shot+project+default" if merged["source"] != "default" else "shot+default"
            )
            merged["shotKeys"] = applied
    merged["unknownKeys"] = unknown
    merged["ignoredKeys"] = ignored
    return merged


def shot_candidate_count(project: Mapping[str, Any], shot_id: str) -> int:
    """该镜头已有的候选成片数（与 `studio_metrics` 的 lineage 口径一致）。"""
    if not shot_id:
        return 0
    return sum(
        1
        for asset in (project.get("assets") or [])
        if isinstance(asset, Mapping)
        and str(asset.get("kind") or "") == "video"
        and str(((asset.get("lineage") or {}) if isinstance(asset.get("lineage"), Mapping) else {}).get("shotId"))
        == str(shot_id)
    )


def video_price(
    model: str,
    *,
    base_url: str = "",
    video_params: Mapping[str, Any] | None = None,
) -> dict[str, Any]:
    """按模型名取价目（引擎真源优先，其次精确/最长前缀）。取不到如实标 unknown。

    工单 #38 缺口 4 要的是「provider 计价或估算标注」，因此这里分四级口径，**每级都落进
    `source`，不混用**：

    ① 档案声明单价（`capabilities.video_params` 里的 `usdPerSecond` 等键）
       → `source="provider-quote"`，档位/失败口径仍按型号查目录；
    ② 引擎价目命中（可用 `pricedAs` 把本机桥别名映射到真实上游型号）
       → `source="catalog"` / `"catalog-prefix"`；
    ③ 回环（127.0.0.1/localhost）桥接端点且①②都没命中
       → `usdPerSecond=0.0`、`source="local_free"`（对齐 token 侧的 local_free 短路）。
       含义是「侧车看不见上游结算」，**不是**「这次生成免费」；
    ④ 其余 → `usdPerSecond=None`（`basis=unknown`，不填一个看起来合理的数字）。
    """
    declared = declared_rate(video_params)
    alias = alias_model(video_params)
    priced = _catalog_price(alias or model)
    if alias and priced["usdPerSecond"] is None:
        priced = _catalog_price(model)
    if declared is not None:
        return {
            "usdPerSecond": declared,
            "tier": priced["tier"],
            "billingOnFailure": priced["billingOnFailure"],
            "source": "provider-quote",
            "asOf": priced.get("asOf", ""),
            "pricedAs": alias or model,
            "priceNote": "单价来自档案声明（capabilities.video_params）",
        }
    if priced["usdPerSecond"] is not None:
        return {**priced, "pricedAs": alias or model} if alias else priced
    if _is_loopback_url(base_url):
        return {
            "usdPerSecond": 0.0,
            "tier": "local-bridge",
            "billingOnFailure": "unknown",
            # 与 `pricing.resolve_model_price` 的 local_free 短路同一口径：
            # 本机运行时的钱不在侧车这一层结算，台账记 0 而不是编一个数。
            "source": "local_free",
            "asOf": "",
            "pricedAs": model,
            "priceNote": (
                "本机桥接端点不按秒结算，侧车看不见上游真实扣费，本次按 0 记；"
                "要把上游成本记进台账，请在档案 capabilities.video_params.usdPerSecond 声明单价"
                "（或用 pricedAs 指到已列价的上游型号）"
            ),
        }
    return priced


def _catalog_price(model: str) -> dict[str, Any]:
    """引擎价目（真源）→ 镜像表兜底 → 精确/最长前缀；都没命中返回 usdPerSecond=None。"""
    name = str(model or "").strip().lower()
    if not name:
        return {"usdPerSecond": None, "tier": "unknown", "billingOnFailure": "unknown",
                "source": "unknown"}
    try:
        from opensquilla.engine.pricing import video_price_per_second

        quoted = video_price_per_second(name)
        if isinstance(quoted, Mapping) and quoted.get("usdPerSecond") is not None:
            return {
                "usdPerSecond": _num(quoted.get("usdPerSecond"), -1.0),
                "tier": str(quoted.get("tier") or "unknown"),
                "billingOnFailure": str(quoted.get("billingOnFailure") or "unknown"),
                "source": str(quoted.get("source") or "engine-pricing"),
                "asOf": str(quoted.get("asOf") or ""),
            }
    except Exception:  # noqa: BLE001 - 引擎侧不可用（打包裁剪/循环导入）时回镜像表
        pass
    for row in VIDEO_PRICE_ROWS:
        if row[0] == name:
            return {"usdPerSecond": row[1], "tier": row[2], "billingOnFailure": row[3],
                    "source": "catalog"}
    candidates = [row for row in VIDEO_PRICE_ROWS if name.startswith(row[0])]
    if not candidates:
        return {"usdPerSecond": None, "tier": "unknown", "billingOnFailure": "unknown",
                "source": "unknown"}
    row = max(candidates, key=lambda item: len(item[0]))
    return {"usdPerSecond": row[1], "tier": row[2], "billingOnFailure": row[3],
            "source": "catalog-prefix"}


def _walk_price_keys(params: Any, depth: int = 0) -> float | None:
    if depth > 2 or not isinstance(params, Mapping):
        return None
    for key in DECLARED_RATE_KEYS:
        if params.get(key) is None:
            continue
        value = _num(params[key], -1.0)
        if value > 0:
            return value
    for nested in ("pricing", "price", "cost"):
        if isinstance(params.get(nested), Mapping):
            found = _walk_price_keys(params[nested], depth + 1)
            if found is not None:
                return found
    return None


def declared_rate(video_params: Mapping[str, Any] | None) -> float | None:
    """档案里真声明了按秒单价才返回数字；0/负数/字符串/None 一律视为没声明。"""
    return _walk_price_keys(video_params)


def alias_model(video_params: Mapping[str, Any] | None) -> str:
    """档案声明「这个别名按哪个已列价型号记」——本机桥（muse2api 一类）常用。"""
    if not isinstance(video_params, Mapping):
        return ""
    for key in ALIAS_MODEL_KEYS:
        value = video_params.get(key)
        if isinstance(value, str) and value.strip():
            return value.strip().lower()
    for nested in ("pricing", "price", "cost"):
        if isinstance(video_params.get(nested), Mapping):
            alias = alias_model(video_params[nested])
            if alias:
                return alias
    return ""


def _is_loopback_url(base_url: str) -> bool:
    return bool(re.search(r"://(127\.0\.0\.1|localhost|\[::1\])", str(base_url or "")))


def _attempt_chain(jobs: Sequence[Mapping[str, Any]], job_id: str) -> list[Mapping[str, Any]]:
    """沿 `parentJobId` 回溯同一条重试链（含根任务），按时间正序返回。"""
    by_id = {str(job.get("id")): job for job in jobs}
    chain: list[Mapping[str, Any]] = []
    seen: set[str] = set()
    cursor = by_id.get(str(job_id))
    while cursor is not None and str(cursor.get("id")) not in seen:
        seen.add(str(cursor.get("id")))
        chain.append(cursor)
        cursor = by_id.get(str(cursor.get("parentJobId") or ""))
    return list(reversed(chain))


def shot_ledger(project: Mapping[str, Any], shot_id: str) -> dict[str, Any]:
    """某镜头的尝试台账：任务列表 + 链数 + 最大 attempts + 已花成本。"""
    rows: list[dict[str, Any]] = []
    for job in _jobs(project):
        if str(job.get("shotId")) != str(shot_id):
            continue
        cost = job.get("cost") if isinstance(job.get("cost"), Mapping) else None
        rows.append(
            {
                "jobId": job.get("id"),
                "chainRoot": job.get("chainRootId") or _chain_root(job)[0],
                "parentJobId": job.get("parentJobId"),
                "attempts": int(job.get("attempts") or 1),
                "status": job.get("status"),
                "errorCode": job.get("errorCode") or "",
                "failureLabel": job.get("failureLabel") or "",
                "upstreamTaskId": job.get("upstreamTaskId") or "",
                "cost": dict(cost) if cost else None,
                "createdAt": job.get("createdAt"),
                "elapsedSec": job.get("elapsedSec"),
            }
        )
    usd = sum(_num((row.get("cost") or {}).get("usd")) for row in rows if row.get("cost"))
    bases = {str((row.get("cost") or {}).get("basis")) for row in rows if row.get("cost")}
    return {
        "shotId": shot_id,
        "jobs": rows,
        "attempted": len(rows),
        "chains": len({str(row["chainRoot"]) for row in rows}),
        "maxAttempts": max([int(row.get("attempts") or 1) for row in rows], default=0),
        "spentUsd": round(usd, 6),
        "costBasis": sorted(bases) or ["none"],
    }


def _chain_root(job: Mapping[str, Any]) -> tuple[str, int]:
    root = str(job.get("chainRootId") or "")
    if root:
        return root, int(job.get("attempts") or 1)
    return str(job.get("id") or ""), int(job.get("attempts") or 1)


def project_ledger(project: Mapping[str, Any]) -> dict[str, Any]:
    """项目级成本台账（按 provider/model/档位/失败标签分维度）。"""
    by_provider: dict[str, dict[str, Any]] = {}
    by_label: dict[str, int] = {}
    by_tier: dict[str, dict[str, Any]] = {}
    total = 0.0
    missing = 0
    for job in _jobs(project):
        cost = job.get("cost") if isinstance(job.get("cost"), Mapping) else None
        usd = _num((cost or {}).get("usd"))
        provider = str((cost or {}).get("provider") or "unknown")
        model = str((cost or {}).get("model") or "unknown")
        tier = str((cost or {}).get("tier") or "unknown")
        bucket = by_provider.setdefault(provider, {"usd": 0.0, "jobs": 0, "models": {}, "basis": []})
        bucket["usd"] = round(_num(bucket["usd"]) + usd, 6)
        bucket["jobs"] = int(bucket["jobs"]) + 1
        bucket["models"][model] = round(_num(bucket["models"].get(model)) + usd, 6)
        basis = str((cost or {}).get("basis") or "unknown")
        if basis not in bucket["basis"]:
            bucket["basis"].append(basis)
        tier_bucket = by_tier.setdefault(tier, {"usd": 0.0, "jobs": 0})
        tier_bucket["usd"] = round(_num(tier_bucket["usd"]) + usd, 6)
        tier_bucket["jobs"] = int(tier_bucket["jobs"]) + 1
        if cost is None:
            missing += 1
        else:
            total += usd
        label = str(job.get("failureLabel") or "")
        if label:
            by_label[label] = by_label.get(label, 0) + 1
    return {
        "totalUsd": round(total, 6),
        "jobsWithoutCostRecord": missing,
        "byProvider": by_provider,
        "byTier": by_tier,
        "byFailureLabel": {key: by_label[key] for key in sorted(by_label)},
        "note": (
            "口径见 basis：provider-quote 实报价 / catalog 价目表 / catalog-prefix "
            "前缀匹配 / engine 引擎口径（含本机桥 local_free 的 0 计费）/ unknown 没记到价"
        ),
    }


def record_attempt(
    *,
    provider_id: str,
    model: str,
    seconds: float,
    status: str,
    prompt: str = "",
    refs: Sequence[Any] = (),
    params: Mapping[str, Any] | None = None,
    quoted_usd_per_second: float | None = None,
    base_url: str = "",
    video_params: Mapping[str, Any] | None = None,
    now: float | None = None,
) -> dict[str, Any]:
    """一条尝试的成本记录（提交或轮询完就调用；**失败也要记** —— 失败可能照样扣钱）。

    `basis` 四级口径与 `video_price()` 对齐：`provider-quote`（档案/参数声明单价）>
    `catalog` / `catalog-prefix`（引擎价目命中）> `engine`（引擎策略给价，含本机桥
    `local_free` 的 0 计费）> `unknown`（没命中任何来源，usd 记 0，不编数字）。
    """
    price = video_price(model, base_url=base_url, video_params=video_params)
    source = str(price.get("source") or "")
    rate = quoted_usd_per_second
    if rate is not None:
        basis = "provider-quote"
    elif source == "provider-quote":
        rate = price["usdPerSecond"]
        basis = "provider-quote"
    elif source.startswith("catalog"):
        rate = price["usdPerSecond"]
        basis = "catalog"
    elif price.get("usdPerSecond") is None:
        rate = 0.0
        basis = "unknown"
    else:
        rate = price["usdPerSecond"]
        basis = "engine"
    duration = max(0.0, _num(seconds))
    billing = str(price.get("billingOnFailure") or "unknown")
    succeeded = str(status) in {"succeeded", "completed", "success", "done"}
    charged = succeeded or billing not in {"refund-on-failure", "success-only"}
    params = params or {}
    fingerprint = hashlib.sha256(
        json.dumps(
            {
                "provider": provider_id,
                "model": model,
                "prompt": str(prompt or ""),
                "refs": sorted(str(item) for item in refs),
                "params": {key: params[key] for key in sorted(params)}
                if isinstance(params, dict)
                else {},
            },
            ensure_ascii=False,
            sort_keys=True,
            default=str,
        ).encode("utf-8")
    ).hexdigest()
    return {
        "usd": round(float(rate) * duration, 6) if charged else 0.0,
        "usdIfCharged": round(float(rate) * duration, 6),
        "basis": basis,
        "pricePerSecondUsd": float(rate),
        "priceSource": price["source"],
        "tier": price["tier"],
        "billingOnFailure": billing,
        "charged": bool(charged),
        "seconds": round(duration, 3),
        "provider": provider_id,
        "model": model,
        "fingerprint": fingerprint,
        "recordedAt": int(now if now is not None else time.time()),
        "note": (
            "秒数按请求值计费，实际以 provider 结算为准；"
            + (
                "该通道失败也扣费"
                if billing == "charge-on-failure"
                else "该通道失败退款/不计费"
                if billing in {"refund-on-failure", "success-only"}
                else "失败计费口径未声明，按最坏情况（失败也扣）记"
            )
            + (f"；{price['priceNote']}" if price.get("priceNote") else "")
            + (
                ""
                if basis != "unknown"
                else f"；型号 {model or '(空)'} 既没列价也没声明单价，本次不记成本"
            )
        ),
        "pricedAs": price.get("pricedAs") or model,
    }


def circuit_state(
    project: Mapping[str, Any], provider_id: str, *, now: float | None = None
) -> dict[str, Any]:
    """provider 熔断器状态（连续失败达阈值 → open，冷却期内不开闸）。"""
    budget = budget_of(project)
    entry = (project.get("circuits") or {}).get(provider_id) or {}
    threshold = int(budget.get("circuitFailureThreshold") or CIRCUIT_FAILURE_THRESHOLD)
    cooldown = _num(budget.get("circuitCooldownSec"), CIRCUIT_COOLDOWN_S)
    failures = int(entry.get("consecutiveFailures") or 0)
    opened_at = _num(entry.get("openedAt"), 0.0)
    current = now if now is not None else time.time()
    if failures >= threshold and opened_at:
        remain = max(0.0, round(opened_at + cooldown - current, 1))
        if remain <= 0:
            return {
                "state": "half-open",
                "consecutiveFailures": failures,
                "threshold": threshold,
                "reason": "冷却窗口已过：放行一次探测，别再整批提交",
            }
        return {
            "state": "open",
            "consecutiveFailures": failures,
            "threshold": threshold,
            "retryAfterSec": remain,
            "reason": f"连续失败 {failures} 次（阈值 {threshold}），熔断中",
        }
    return {
        "state": "closed",
        "consecutiveFailures": failures,
        "threshold": threshold,
        "reason": "正常放行",
    }


def circuit_observe(
    project: dict[str, Any], provider_id: str, *, ok: bool, now: float | None = None
) -> dict[str, Any]:
    """记一次结果并返回新的熔断状态（调用方负责保存项目）。"""
    budget = budget_of(project)
    threshold = int(budget.get("circuitFailureThreshold") or CIRCUIT_FAILURE_THRESHOLD)
    circuits = dict(project.get("circuits") or {})
    entry = dict(circuits.get(provider_id) or {})
    current = now if now is not None else time.time()
    if ok:
        entry = {"consecutiveFailures": 0, "openedAt": None, "lastSuccessAt": current}
    else:
        failures = int(entry.get("consecutiveFailures") or 0) + 1
        entry["consecutiveFailures"] = failures
        entry["openedAt"] = current if failures >= threshold else None
        entry["lastFailureAt"] = current
    circuits[provider_id] = entry
    project["circuits"] = circuits
    return entry


def evaluate_retry(
    project: Mapping[str, Any],
    shot: Mapping[str, Any] | None,
    job: Mapping[str, Any] | None,
    *,
    provider_id: str = "",
    now: float | None = None,
) -> dict[str, Any]:
    """能不能再试一次 —— 三级预算 + 停止条件 + 熔断，一次问完。

    返回 `{allowed, level, reason, used, limit, checks, suggestions}`；
    `allowed=False` 时 `suggestions` 给出具体出路（改 prompt / 换参考 / 换 provider /
    人工接管），而不是只说「不行」。
    """
    shot = shot or {}
    budget = budget_of(project, shot)
    job = job or {}
    shot_id = str(shot.get("id") or job.get("shotId") or "")
    ledger = (
        shot_ledger(project, shot_id)
        if shot_id
        else {"attempted": 0, "maxAttempts": int(job.get("attempts") or 1), "spentUsd": 0.0}
    )
    attempts = int(ledger.get("maxAttempts") or job.get("attempts") or 1)
    shot_limit = int(budget.get("shotMaxAttempts") or SHOT_MAX_ATTEMPTS)
    checks: list[dict[str, Any]] = []

    def deny(
        level: str,
        reason: str,
        used: Any,
        limit: Any,
        suggestions: Sequence[str],
        **extra: Any,
    ) -> dict[str, Any]:
        return {
            "allowed": False,
            "level": level,
            "reason": reason,
            "used": used,
            "limit": limit,
            "checks": checks,
            "suggestions": list(suggestions),
            "budget": budget,
            **extra,
        }

    if provider_id:
        circuit = circuit_state(project, provider_id, now=now)
        if circuit["state"] == "open":
            return deny(
                "circuit",
                str(circuit["reason"]),
                circuit["consecutiveFailures"],
                circuit["threshold"],
                [
                    "换 provider 档案（熔断按 provider 独立计数）",
                    f"等 {circuit.get('retryAfterSec', CIRCUIT_COOLDOWN_S)} 秒后单条探测",
                ],
                retryAfterSec=circuit.get("retryAfterSec"),
            )

    if attempts >= shot_limit:
        return deny(
            "shot",
            f"镜头尝试次数已达上限（第 {attempts} 次）",
            attempts,
            shot_limit,
            [
                "改提示词：主体/动作/运镜分开写成约束段，不要原样重抽",
                "换/补参考图：给角色与地点绑 referenceAssetIds",
                "拆镜：把高动作幅度段拆成两镜",
                "换 provider：不同通道对同一提示词的响应差别很大",
            ],
        )
    checks.append({"level": "shot", "used": attempts, "limit": shot_limit, "ok": True})

    # 候选成片上限（T3 画布 `shot.budget.maxCandidates`）：只在镜头显式声明时生效，
    # 未声明 = 不设上限（`shotMaxCandidates` 默认 0），因此不会改变既有项目的行为。
    cand_cap = int(_num(budget.get("shotMaxCandidates"), 0.0))
    if cand_cap > 0 and shot_id:
        candidates = shot_candidate_count(project, shot_id)
        if candidates >= cand_cap:
            return deny(
                "candidates",
                f"镜头候选成片数已达上限（{candidates}/{cand_cap}）",
                candidates,
                cand_cap,
                [
                    "先审片选一条留下（disposition=accept），再决定要不要继续抽",
                    "确实要多条备选就显式提高 shot.budget.maxCandidates",
                ],
            )
        checks.append(
            {"level": "candidates", "used": candidates, "limit": cand_cap, "ok": True}
        )

    chain = _attempt_chain(_jobs(project), str(job.get("id") or ""))
    labels = [str(item.get("failureLabel") or item.get("errorCode") or "") for item in chain]
    same_run = 0
    if labels and labels[-1]:
        for label in reversed(labels):
            if label == labels[-1]:
                same_run += 1
            else:
                break
    stop_after = int(budget.get("stopAfterSameFailures") or STOP_AFTER_SAME_FAILURE)
    if same_run >= stop_after:
        return deny(
            "stop-condition",
            f"连续 {same_run} 次同类失败（{labels[-1]}），停止盲抽",
            same_run,
            stop_after,
            [
                "同参数重抽不会变好：先改 prompt 或参考图",
                "确认该要求是否超出 provider 能力（看 capabilityEvidence）",
                "人工接管：拉片后重写这条镜头",
            ],
            failureLabel=labels[-1],
        )
    checks.append(
        {"level": "stop-condition", "used": same_run, "limit": stop_after, "ok": True}
    )

    shot_usd = round(_num(ledger.get("spentUsd")), 6)
    shot_cap = _num(budget.get("shotMaxUsd"), 0.0)
    if shot_cap > 0 and shot_usd >= shot_cap:
        return deny(
            "shot-cost",
            "镜头成本预算触顶",
            shot_usd,
            shot_cap,
            ["降档出草稿（draft tier），精选后再高清", "把该镜头并入相邻镜头"],
        )
    if shot_cap > 0:
        checks.append({"level": "shot-cost", "used": shot_usd, "limit": shot_cap, "ok": True})

    project_usd = round(_num(project_ledger(project).get("totalUsd")), 6)
    project_cap = _num(budget.get("projectMaxUsd"), 0.0)
    episode_cap = _num(budget.get("episodeMaxUsd"), 0.0)
    if episode_cap > 0 and shot_id:
        episode_key = str(shot.get("episode") or shot.get("sceneId") or "default")
        episode_usd = round(
            sum(
                _num(shot_ledger(project, str(item.get("id"))).get("spentUsd"))
                for item in (project.get("shots") or [])
                if isinstance(item, Mapping)
                and str(item.get("episode") or item.get("sceneId") or "default") == episode_key
            ),
            6,
        )
        if episode_usd >= episode_cap:
            return deny(
                "episode-cost",
                f"集级成本预算触顶（{episode_key}）",
                episode_usd,
                episode_cap,
                ["人工确认后再提高 project.budget.episodeMaxUsd"],
            )
        checks.append(
            {"level": "episode-cost", "used": episode_usd, "limit": episode_cap, "ok": True}
        )
    if project_cap > 0 and project_usd >= project_cap:
        return deny(
            "project-cost",
            "项目成本预算触顶 → 挂起待人工",
            project_usd,
            project_cap,
            ["人工确认后提高 project.budget.projectMaxUsd", "清理废片，只做未完成镜头"],
        )
    if project_cap > 0:
        checks.append(
            {"level": "project-cost", "used": project_usd, "limit": project_cap, "ok": True}
        )

    return {
        "allowed": True,
        "level": "none",
        "reason": "预算与停止条件均通过",
        "used": attempts,
        "limit": shot_limit,
        "checks": checks,
        "suggestions": [],
        "nextAttempt": attempts + 1,
        "budget": budget,
    }


def cost_report(project: Mapping[str, Any], *, episode_field: str = "episode") -> dict[str, Any]:
    """预算 vs 实际（含调研 §4.1 的可用秒成本口径 usable_cost）。"""
    ledger = project_ledger(project)
    budget = budget_of(project)
    assets = [asset for asset in (project.get("assets") or []) if isinstance(asset, Mapping)]
    kept_seconds = sum(
        _num(asset.get("durationSec"))
        for asset in assets
        if str(((asset.get("disposition") or {}).get("action")) or "") == "accept"
    )
    spent_seconds = sum(
        _num((job.get("cost") or {}).get("seconds"))
        for job in _jobs(project)
        if isinstance(job.get("cost"), Mapping)
    )
    project_cap = _num(budget.get("projectMaxUsd"), 0.0)
    episodes: dict[str, dict[str, Any]] = {}
    for shot in (project.get("shots") or []):
        if not isinstance(shot, Mapping):
            continue
        key = str(shot.get(episode_field) or shot.get("sceneId") or "default")
        entry = episodes.setdefault(key, {"usd": 0.0, "shots": 0})
        entry["shots"] = int(entry["shots"]) + 1
        entry["usd"] = round(
            _num(entry["usd"]) + _num(shot_ledger(project, str(shot.get("id"))).get("spentUsd")),
            6,
        )
    return {
        "budget": budget,
        "spentUsd": ledger["totalUsd"],
        "remainingUsd": round(project_cap - ledger["totalUsd"], 6) if project_cap > 0 else None,
        "capPct": round(100.0 * ledger["totalUsd"] / project_cap, 1) if project_cap > 0 else None,
        "generatedSeconds": round(spent_seconds, 2),
        "keptSeconds": round(kept_seconds, 2),
        "usableCostUsdPerSecond": (
            round(ledger["totalUsd"] / kept_seconds, 4) if kept_seconds > 0 else None
        ),
        "usableCostNote": (
            "usable_cost = Σ生成费用 / Σ保留时长（调研 §4.1）；没有已接受资产时为 null，"
            "不用生成秒数凑一个看起来合理的单价"
        ),
        "byEpisode": episodes,
        "byProvider": ledger["byProvider"],
        "jobsWithoutCostRecord": ledger["jobsWithoutCostRecord"],
        "costBasis": ledger["note"],
    }
