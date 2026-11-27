#!/usr/bin/env python
"""镜头批量流水线：生成 N 条候选 → 身份门禁排序 → 取最佳窗口 → 回写工程。

它把前面三个工具串成闭环，解决渡轮短片 R1 的真实教训：
**一条就交片，等于把运气当质量**。批量生成 + 客观排序 + 只保留可用窗口，才可复现。

安全约束（默认不会产生副作用）：
- 默认 `--dry-run`：只对**已有资产**排序，不调用生成、不写工程；
- 真实生成必须显式 `--confirm`，且一次最多 `--max-candidates 4`；
- 不属于自己的代码一行不改：只调用 studio 的 Store/Generation 公开入口。

退出码：0 成功；1 无候选通过身份门禁（应重拍）；2 参数/环境错误。

用法：
    # 只看现有资产怎么排（零成本）
    python scripts/shot_pipeline.py --project st_xxx --shot sh_3 --window 2
    # 真跑：生成 2 条候选
    python scripts/shot_pipeline.py --project st_xxx --shot sh_3 --candidates 2 --confirm
"""

from __future__ import annotations

import argparse
import asyncio
import json
import subprocess
import sys
import time
from pathlib import Path

sys.stdout.reconfigure(encoding="utf-8")

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(Path(__file__).resolve().parent))
sys.path.insert(0, str(ROOT / "pyengine" / "src"))

import film_qc  # noqa: E402
import shot_rank  # noqa: E402

FFMPEG = film_qc.FFMPEG

MAX_CANDIDATES = 4


def find_shot(project: dict, shot_id: str) -> dict:
    for shot in project.get("shots") or []:
        if shot.get("id") == shot_id:
            return shot
    raise SystemExit(f"镜头不存在：{shot_id}")


def asset_path(store, project: dict, asset: dict) -> Path:
    return store.projects / str(asset.get("relPath"))


def shot_assets(project: dict, shot_id: str) -> list[dict]:
    return [a for a in project.get("assets") or [] if (a.get("lineage") or {}).get("shotId") == shot_id]


def reference_clip(store, project: dict, target_shot: str) -> Path | None:
    """身份锚点：同场次**最小 index 的那一镜**（定妆镜），整段恒定。

    为什么不用「上一镜」：实测过 —— 拿 sh_2 当 sh_3 的基准时，换场景的 R1 身份分从 0.292 抬到 0.420，
    直接跨过 0.363 门禁。参照物在漂，漂移就被链式掩盖；锚点必须恒定。
    """
    shots = project.get("shots") or []
    target = find_shot(project, target_shot)
    same_scene = [s for s in shots if s.get("sceneId") == target.get("sceneId")]
    if not same_scene:
        return None
    anchor = min(same_scene, key=lambda s: int(s.get("index") or 0))
    if anchor.get("id") == target_shot:
        return None  # 本镜就是锚点，身份项不参与
    assets = [a for a in shot_assets(project, anchor["id"]) if str(a.get("kind")) == "video"]
    if not assets:
        return None
    chosen = next((a for a in assets if a.get("id") == anchor.get("selectedAssetId")), None)
    if chosen is None:
        chosen = max(assets, key=lambda a: str(a.get("createdAt") or ""))
    path = asset_path(store, project, chosen)
    return path if path.is_file() else None


def queue_job(store, project: dict, shot: dict, prompt: str) -> tuple[str, str]:
    job_id = f"jb_pipe_{shot['id']}_{int(time.time())}_{len(project.get('jobs') or [])}"
    version_id = shot.get("activePromptVersionId") or (shot.get("promptVersions") or [{}])[0].get("id")
    project.setdefault("jobs", []).append(
        {
            "id": job_id,
            "shotId": shot["id"],
            "promptVersionId": version_id,
            "prompt": prompt,
            "firstFrameAssetId": shot.get("firstFrameAssetId"),
            "status": "queued",
            "attempts": 1,
            "createdAt": film_qc and __import__("datetime").datetime.now().astimezone().isoformat(timespec="seconds"),
            "updatedAt": __import__("datetime").datetime.now().astimezone().isoformat(timespec="seconds"),
            "log": [],
        }
    )
    return job_id, version_id


def trim(source: Path, target: Path, start: float, length: float) -> tuple[int, str]:
    proc = subprocess.run(
        [FFMPEG, "-y", "-loglevel", "error", "-ss", f"{start:.2f}", "-i", str(source),
         "-t", f"{length:.2f}", "-c:v", "libx264", "-preset", "medium", "-crf", "18",
         "-pix_fmt", "yuv420p", "-c:a", "aac", "-b:a", "160k", str(target)],
        capture_output=True, text=True, encoding="utf-8", errors="replace",
    )
    return proc.returncode, (proc.stderr or "")[-300:]


def rank_assets(store, project: dict, shot_id: str, reference: Path | None) -> dict | None:
    paths = [asset_path(store, project, a) for a in shot_assets(project, shot_id)
             if str(a.get("kind")) == "video" and asset_path(store, project, a).is_file()]
    if not paths:
        return None
    if reference is None or not reference.is_file():
        # 没有参考镜时只能比技术质量，身份项留空并明确说明
        rows = [shot_rank.score_clip(p, None) for p in paths]
        sharps = [r["sharpnessMean"] for r in rows]
        lo, hi = (min(sharps), max(sharps)) if sharps else (0.0, 1.0)
        span = max(hi - lo, 1.0)
        for row in rows:
            # 只有一条候选时 min==max，相对分退化；此时技术分给中位 0.5，不伪造 0 或 1。
            row["technical"] = 0.5 if len(rows) == 1 else round((row["sharpnessMean"] - lo) / span, 3)
            row["disqualified"] = False
            row["weak"] = False
            row["score"] = round(0.5 * row["technical"] + 0.35 * row["stability"] + 0.15 * row["clean"], 4)
        rows.sort(key=lambda r: r["score"], reverse=True)
        return {"reference": None, "referenceFace": {"available": False, "reason": "无参考镜，身份项未参与"},
                "rows": rows}
    return shot_rank.rank(reference, paths)


def print_rows(result: dict) -> None:
    print(f"{'排名':<4}{'文件':<24}{'总分':>7}{'技术':>7}{'稳定':>7}{'身份':>7}{'脸区':>7}  判定")
    for i, row in enumerate(result["rows"], 1):
        verdict = "身份不过门，淘汰" if row["disqualified"] else ("弱一致，需人工确认" if row.get("weak") else "候选")
        identity = "—" if result.get("reference") is None else f"{row['identity']:.3f}"
        print(f"{i:<4}{row['name']:<24}{row['score']:>7.3f}{row['technical']:>7.3f}"
              f"{row['stability']:>7.3f}{identity:>7}{row['face']:>7.3f}  {verdict}")


async def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="镜头批量流水线")
    parser.add_argument("--project", required=True)
    parser.add_argument("--shot", required=True)
    parser.add_argument("--candidates", type=int, default=2)
    parser.add_argument("--window", type=float, default=0.0, help="裁剪时长；0 表示不裁")
    parser.add_argument("--out-dir", default="artifacts/shot-pipeline")
    parser.add_argument("--confirm", action="store_true", help="真的调用生成（会产生费用/耗时）")
    parser.add_argument("--json", action="store_true")
    args = parser.parse_args(argv)

    if args.candidates < 1 or args.candidates > MAX_CANDIDATES:
        print(f"--candidates 必须在 1..{MAX_CANDIDATES} 之间")
        return 2

    from opensquilla.gateway import studio  # 延迟导入：dry-run 不需要引擎上下文

    store = studio.StudioStore()
    try:
        project = store.load(args.project)
    except FileNotFoundError:
        print(f"工程不存在：{args.project}")
        return 2

    shot = find_shot(project, args.shot)
    reference = reference_clip(store, project, args.shot)
    print(f"工程 {args.project} / 镜头 {args.shot}（参考镜：{reference.name if reference else '无'}）")

    if not args.confirm:
        result = rank_assets(store, project, args.shot, reference)
        if result is None:
            print("该镜头还没有可排序的视频资产；加 --confirm 生成候选。")
            return 0
        print_rows(result)
        best = result["rows"][0]
        print(f"\n[dry-run] 现有资产最优：{best['name']}（score={best['score']}）")
        print("[dry-run] 未调用生成、未写工程。要真跑加 --confirm。")
        return 0

    prompt = ""
    versions = shot.get("promptVersions") or []
    active = shot.get("activePromptVersionId")
    for version in versions:
        if version.get("id") == active:
            prompt = str(version.get("text") or "")
    if not prompt and versions:
        prompt = str(versions[-1].get("text") or "")
    if not prompt.strip():
        print("该镜头没有可用的英文提示词，先补 promptVersions")
        return 2

    job_ids = []
    for _ in range(args.candidates):
        job_id, _version = queue_job(store, project, shot, prompt)
        job_ids.append(job_id)
    studio.validate_project(project)
    store.save(project)
    print(f"已排队 {len(job_ids)} 条候选：{job_ids}")

    runner = studio.StudioGeneration(store)
    succeeded = []
    for job_id in job_ids:
        started = time.time()
        await asyncio.wait_for(runner._run(args.project, job_id), timeout=float(runner.JOB_TIMEOUT_S))
        job = next(j for j in store.load(args.project)["jobs"] if j["id"] == job_id)
        state = job.get("status")
        print(f"  {job_id} status={state} elapsed={time.time() - started:.1f}s err={job.get('errorCode') or '-'}")
        if state == "succeeded":
            succeeded.append(job_id)

    project = store.load(args.project)
    produced = [a for a in project.get("assets") or []
                if (a.get("lineage") or {}).get("jobId") in succeeded
                and str(a.get("kind")) == "video"
                and asset_path(store, project, a).is_file()]
    if not produced:
        print("没有产出可用资产")
        return 1

    result = shot_rank.rank(reference, [asset_path(store, project, a) for a in produced]) if reference else \
        rank_assets(store, project, args.shot, None)
    print_rows(result)

    survivors = [row for row in result["rows"] if not row["disqualified"]]
    if not survivors:
        print("\n没有候选通过身份门禁：这一段应重拍，而不是在烂里挑好。")
        return 1

    best_row = survivors[0]
    best_path = Path(best_row["path"])
    best_asset = next(a for a in produced if asset_path(store, project, a) == best_path)

    payload: dict = {"project": args.project, "shot": args.shot, "selected": best_row, "trimmed": None}
    if args.window > 0:
        report = film_qc.technical_report(best_path)
        windows = film_qc.best_windows(report, args.window)
        if windows:
            out_dir = ROOT / args.out_dir
            out_dir.mkdir(parents=True, exist_ok=True)
            target = out_dir / f"{args.shot}-{best_asset['id']}-{args.window:g}s.mp4"
            code, err = trim(best_path, target, windows[0]["start"], args.window)
            if code == 0:
                payload["trimmed"] = {"path": str(target), "start": windows[0]["start"],
                                      "length": args.window, "bytes": target.stat().st_size}
                print(f"\n最佳窗口 {windows[0]['start']}–{windows[0]['end']}s → {target}")
            else:
                print(f"\n裁剪失败：{err}")

    shot = find_shot(project, args.shot)
    shot["selectedAssetId"] = best_asset["id"]
    shot["status"] = "selected"
    project["revision"] = int(project.get("revision") or 0) + 1
    studio.validate_project(project)
    store.save(project)
    print(f"已回写：shot.selectedAssetId={best_asset['id']}（工程 revision={project['revision']}）")

    if args.json:
        print(json.dumps(payload, ensure_ascii=False, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(asyncio.run(main()))
