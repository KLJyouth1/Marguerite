"""项目指标管道（工单 #38 · T4 轨缺口 5）。

审计事实（工单 #36 §12）：一次通过率、单镜头平均重试、废片率、生成成本这四项的
**原料都在项目 JSON 里**（`jobs[].status/attempts`、`assets[].review.verdict`、
`assets[].disposition.action`），但没有任何聚合消费它；剧本评分与资产复用率连原料都没有。

本模块只算**有原料支撑**的四项 + 成本，并且：

- 每个指标都带 `basis`（口径）与 `n`（样本量），样本为 0 时返回 `null` 而不是 0；
- 分母定义写死在代码里并有单测钉住，避免「一次通过率」在三个地方算出三个数；
- 没有原料的指标（剧本评分、跨项目复用率）显式返回 `{"status": "no-source", ...}`，
  **不返回一个看起来合理的占位数**。

RPC / 界面归 #27d 与 T3；这里只暴露内部函数（`__all__`）与窄基准。
"""

from __future__ import annotations

from collections.abc import Mapping
from typing import Any

__all__ = [
    "project_metrics",
    "shot_metrics",
    "metric_notes",
    "NO_SOURCE",
]

#: 没有原料时的统一取值（界面要显示「未采集」，不能显示 0%）。
NO_SOURCE = {"status": "no-source", "value": None}


def _jobs(project: Mapping[str, Any]) -> list[dict[str, Any]]:
    return [job for job in (project.get("jobs") or []) if isinstance(job, Mapping)]


def _assets(project: Mapping[str, Any]) -> list[dict[str, Any]]:
    return [asset for asset in (project.get("assets") or []) if isinstance(asset, Mapping)]


def _is_success(job: Mapping[str, Any]) -> bool:
    return str(job.get("status") or "").lower() in {"succeeded", "completed", "success", "done"}


def _is_terminal_attempt(job: Mapping[str, Any]) -> bool:
    """一次「有结论」的尝试：成功、失败、或被取消/中断都算进分母（抽过卡就花了钱）。"""
    return str(job.get("status") or "").lower() in {
        "succeeded",
        "completed",
        "success",
        "done",
        "failed",
        "cancelled",
        "canceled",
        "interrupted",
    }


def _round(value: float | None, digits: int = 4) -> float | None:
    return None if value is None else round(value, digits)


def _chain_root(job: Mapping[str, Any], by_id: Mapping[str, Mapping[str, Any]]) -> str:
    """重试链根任务 id：`parentJobId` 回溯到顶（与 studio_budget 同口径）。"""
    seen: set[str] = set()
    cursor = job
    while True:
        parent = str(cursor.get("parentJobId") or "")
        if not parent or parent in seen or parent not in by_id:
            return str(cursor.get("id") or "")
        seen.add(parent)
        cursor = by_id[parent]
    return str(job.get("id") or "")


def shot_metrics(project: Mapping[str, Any], shot_id: str) -> dict[str, Any]:
    """单镜指标（一次通过 / 重试数 / 最终状态 / 该镜成本）。"""
    by_id = {str(job.get("id")): job for job in _jobs(project)}
    jobs = [job for job in by_id.values() if str(job.get("shotId")) == str(shot_id)]
    if not jobs:
        return {
            "shotId": shot_id,
            "attempted": 0,
            "firstPass": None,
            "retries": 0,
            "finalStatus": "none",
            "costUsd": None,
        }
    roots = {_chain_root(job, by_id) for job in jobs}
    max_attempts = max(int(job.get("attempts") or 1) for job in jobs)
    succeeded = [job for job in jobs if _is_success(job)]
    latest = max(jobs, key=lambda job: str(job.get("createdAt") or ""))
    cost = sum(
        float((job.get("cost") or {}).get("usd") or 0.0)
        for job in jobs
        if isinstance(job.get("cost"), Mapping)
    )
    return {
        "shotId": shot_id,
        "attempted": len(jobs),
        "chains": len(roots),
        "maxAttempts": max_attempts,
        # 一次通过 = 该镜最终有产物，且重试链上只发生过 1 次尝试。
        "firstPass": bool(succeeded) and max_attempts <= 1,
        "retries": max(0, max_attempts - 1),
        "finalStatus": str(latest.get("status") or "unknown"),
        "costUsd": round(cost, 6),
        "assets": len(
            [asset for asset in _assets(project) if str((asset.get("lineage") or {}).get("shotId")) == str(shot_id)]
        ),
    }


def project_metrics(project: Mapping[str, Any]) -> dict[str, Any]:
    """项目级四项指标 + 成本 + 无原料项（口径全部显式）。"""
    jobs = _jobs(project)
    assets = _assets(project)
    shots = [shot for shot in (project.get("shots") or []) if isinstance(shot, Mapping)]
    by_id = {str(job.get("id")): job for job in jobs}

    shots_with_jobs = {
        str(job.get("shotId")) for job in jobs if job.get("shotId")
    }
    chains: dict[str, int] = {}
    chain_final: dict[str, bool] = {}
    for job in jobs:
        root = _chain_root(job, by_id)
        chains[root] = max(chains.get(root, 0), int(job.get("attempts") or 1))
        chain_final[root] = chain_final.get(root, False) or _is_success(job)
    first_pass_chains = [root for root, attempts in chains.items() if attempts <= 1 and chain_final.get(root)]
    first_pass_den = len(chains)

    per_shot = [shot_metrics(project, str(shot.get("id"))) for shot in shots if shot.get("id")]
    attempted_shots = [row for row in per_shot if row["attempted"] > 0]
    retries_total = sum(int(row["maxAttempts"]) - 1 for row in attempted_shots if row["maxAttempts"])
    avg_retries = (retries_total / len(attempted_shots)) if attempted_shots else None

    # 废片率：有审片结论或处置记录的视频资产里，被 rerun/裁掉或审片 FAIL 的占比。
    judged_assets = [
        asset
        for asset in assets
        if str(asset.get("kind") or "") == "video"
        and (
            isinstance(asset.get("disposition"), Mapping)
            or isinstance((asset.get("review") or {}).get("verdict"), Mapping)
        )
    ]
    rejected = 0
    for asset in judged_assets:
        action = str(((asset.get("disposition") or {}) or {}).get("action") or "")
        verdict_code = str(((asset.get("review") or {}).get("verdict") or {}) or {}).strip()
        verdict_obj = (asset.get("review") or {}).get("verdict")
        code = str(verdict_obj.get("code") or "") if isinstance(verdict_obj, Mapping) else verdict_code
        if action in {"rerun", "reject", "crop"} or code.upper() in {"FAIL", "FAILED"}:
            rejected += 1
    waste = (rejected / len(judged_assets)) if judged_assets else None

    cost_usd = 0.0
    cost_basis: set[str] = set()
    priced_jobs = 0
    for job in jobs:
        cost = job.get("cost")
        if isinstance(cost, Mapping) and cost.get("usd") is not None:
            cost_usd += float(cost.get("usd") or 0.0)
            cost_basis.add(str(cost.get("basis") or "unknown"))
            priced_jobs += 1

    accepted_seconds = sum(
        float(asset.get("durationSec") or 0.0)
        for asset in assets
        if str(((asset.get("disposition") or {}) or {}).get("action") or "") == "accept"
    )
    generated_seconds = sum(
        float((job.get("cost") or {}).get("seconds") or 0.0)
        for job in jobs
        if isinstance(job.get("cost"), Mapping)
    )

    return {
        "schemaVersion": 1,
        "shots": {
            "total": len(shots),
            "withGeneration": len(shots_with_jobs),
            "withoutGeneration": len([s for s in shots if str(s.get("id")) not in shots_with_jobs]),
        },
        "jobs": {
            "total": len(jobs),
            "terminal": sum(1 for job in jobs if _is_terminal_attempt(job)),
            "succeeded": sum(1 for job in jobs if _is_success(job)),
            "chains": len(chains),
        },
        "firstPassRate": {
            "value": _round(first_pass_chains and len(first_pass_chains) / first_pass_den)
            if first_pass_den
            else None,
            "numerator": len(first_pass_chains),
            "denominator": first_pass_den,
            "n": first_pass_den,
            "basis": "重试链（parentJobId 归并）里只发生 1 次尝试且最终成功的链数 / 有终态尝试的链数",
        },
        "avgRetriesPerShot": {
            "value": _round(avg_retries, 3) if avg_retries is not None else None,
            "total": retries_total,
            "n": len(attempted_shots),
            "basis": "Σ(每镜 attempts 最大值 - 1) / 有生成记录的镜头数",
        },
        "wasteRate": {
            "value": _round(waste) if waste is not None else None,
            "rejected": rejected,
            "n": len(judged_assets),
            "basis": "有审片结论或处置记录的视频资产中 disposition∈{rerun,reject,crop} 或 review.verdict=FAIL 的占比；"
            "未审片的资产不进分母（否则废片率会被稀释成 0）",
        },
        "generationCost": {
            "value": round(cost_usd, 6),
            "currency": "USD",
            "n": priced_jobs,
            "jobsWithoutCostRecord": len(jobs) - priced_jobs,
            "basis": sorted(cost_basis) or ["none"],
            "note": "口径来自每条 job.cost.basis：provider-quote 实报价 / catalog 价目 / estimated 估算 / unknown 未记价",
        },
        "seconds": {
            "generated": round(generated_seconds, 2),
            "kept": round(accepted_seconds, 2),
            "usableCostUsdPerSecond": (
                round(cost_usd / accepted_seconds, 4) if accepted_seconds > 0 else None
            ),
        },
        "notInstrumented": {
            "scriptScore": dict(NO_SOURCE, reason="没有剧本评分器；需先有评分实现（本工单只做候选评分通道）"),
            "assetReuseRate": dict(NO_SOURCE, reason="没有跨项目资产引用记录，单项目无法算复用率"),
        },
        "perShot": per_shot,
    }


def metric_notes(metrics: Mapping[str, Any]) -> list[str]:
    """给界面/日志的一句话：哪些指标现在还不能信（样本不足或未采集）。"""
    notes: list[str] = []
    for key in ("firstPassRate", "avgRetriesPerShot", "wasteRate"):
        item = metrics.get(key) or {}
        if not item.get("n"):
            notes.append(f"{key}: 样本为 0，值为 null（不是 0%）")
    cost = metrics.get("generationCost") or {}
    if cost.get("jobsWithoutCostRecord"):
        notes.append(
            f"generationCost: {cost['jobsWithoutCostRecord']} 条任务没有成本记录，合计偏低"
        )
    if "unknown" in (cost.get("basis") or []):
        notes.append("generationCost: 存在 basis=unknown 的任务（价目未命中），口径已在台账标注")
    for key, item in (metrics.get("notInstrumented") or {}).items():
        if isinstance(item, Mapping) and item.get("status") == "no-source":
            notes.append(f"{key}: 未采集（{item.get('reason')}）")
    return notes
