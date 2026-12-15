#!/usr/bin/env python3
"""spec_tool — 校验/补全/渲染 marguerite.production.spec/v1。

  python review-kit/spec_tool.py validate --spec specs/muse_ferry_10s/muse_ferry_10s.spec.json --fix
  python review-kit/spec_tool.py render   --spec specs/muse_ferry_10s/muse_ferry_10s.spec.json

validate:
  - shots[].shot_plan 逐个通过工作台 shot-acceptance/v1 的 $defs/shotPlan
  - 计算 bible_hash（角色视觉字段的 JCS 哈希）
  - 计算 derived.lock_id = sha256(JCS(shot_plan.locks))
  - 生成 derived.shot_signature（粗粒度泛化键）
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import sys
from pathlib import Path

from jsonschema import Draft202012Validator

# 工作台 schema 随本仓发布在 `docs/design/`。副本原本把**某个人的本机绝对路径**写死在
# 这里（AGENTS §4 明令禁止的发布缺陷），现改成「环境变量优先 → 相对本文件推导」，
# 任何 clone 都能解析；要用别的 schema 就设 MARGUERITE_WORKBENCH_SCHEMA。
_REPO_ROOT = Path(__file__).resolve().parents[3]
DEFAULT_SCHEMA = Path(
    os.environ.get("MARGUERITE_WORKBENCH_SCHEMA", "").strip()
    or _REPO_ROOT / "docs" / "design" / "2026-11-09-generative-video-acceptance-loop.schema.json"
)


def canonical(obj) -> bytes:
    return json.dumps(obj, sort_keys=True, ensure_ascii=False, separators=(",", ":")).encode("utf-8")


def sha256_hex(obj) -> str:
    return hashlib.sha256(canonical(obj)).hexdigest()


def sub_validator(root: dict, name: str) -> Draft202012Validator:
    sub = dict(root["$defs"][name])
    sub["$defs"] = root["$defs"]
    sub.setdefault("$schema", root.get("$schema", "https://json-schema.org/draft/2020-12/schema"))
    return Draft202012Validator(sub)


def compute_bible_hash(bible: dict) -> str:
    chars = []
    for ch in sorted(bible.get("characters", []), key=lambda c: c.get("character_id", "")):
        chars.append({k: ch[k] for k in
                      ("character_id", "role", "age_band", "gender_presentation",
                       "ethnicity_presentation", "face", "hair", "body",
                       "costumes", "anchors")
                      if k in ch})
    return sha256_hex(chars)


def duration_bucket(d: float) -> str:
    if d < 2:
        return "lt2s"
    if d <= 4:
        return "2to4s"
    if d <= 8:
        return "4to8s"
    return "gt8s"


def derive_signature(shot_plan: dict) -> dict:
    s = shot_plan["locks"]["S"]
    p = shot_plan["locks"].get("P", {})
    d = shot_plan["locks"].get("D", {})
    blocking = s.get("blocking") or []
    if not blocking:
        blocking_class = "static"
    elif len({b.get("char_id") for b in blocking}) > 1:
        blocking_class = "multi_char_cross"
    else:
        same = all(b.get("from") == b.get("to") for b in blocking)
        blocking_class = "static" if same else "single_move"
    prop_class = "none"
    for h in d.get("hand", []):
        c = h.get("contact") or {}
        state = c.get("contact_state")
        if state in ("grip", "support"):
            prop_class = "hold"
        elif state == "strike":
            prop_class = "strike"
    return {
        "shot_size": s["shot_size"],
        "angle": s["angle"],
        "blocking_class": blocking_class,
        "duration_bucket": duration_bucket(float(s["duration_s"])),
        "char_count": len(shot_plan.get("characters", [])),
        "dialogue_present": bool(p.get("dialogue")),
        "prop_interaction_class": prop_class,
        "provider_family": "muse2api/muse-web",
    }


def cmd_validate(args):
    spec_path = Path(args.spec)
    spec = json.loads(spec_path.read_text(encoding="utf-8"))
    schema_path = Path(args.schema)
    if not schema_path.exists():
        print(f"[FAIL] 找不到工作台 schema: {schema_path}", file=sys.stderr)
        return 2
    root = json.loads(schema_path.read_text(encoding="utf-8"))
    shot_v = sub_validator(root, "shotPlan")
    bible_v = sub_validator(root, "characterBible")

    errors = []
    if "bible" in spec:
        spec["bible"]["bible_hash"] = compute_bible_hash(spec["bible"])
        for e in bible_v.iter_errors(spec["bible"]):
            errors.append(f"bible: {list(e.path)} {e.message}")

    for shot in spec.get("shots", []):
        plan = shot["shot_plan"]
        plan.setdefault("derived", {})
        plan["derived"]["lock_id"] = sha256_hex(plan["locks"])
        plan["derived"]["shot_signature"] = derive_signature(plan)
        for e in shot_v.iter_errors(plan):
            errors.append(f'{shot["shot_id"]}: {list(e.path)} {e.message}')
        print(f'[SHOT] {shot["shot_id"]} lock_id={plan["derived"]["lock_id"][:16]}… '
              f'sig={plan["derived"]["shot_signature"]["shot_size"]}/'
              f'{plan["derived"]["shot_signature"]["duration_bucket"]}')

    if errors:
        print("[FAIL] 契约校验失败：", file=sys.stderr)
        for e in errors:
            print("  -", e, file=sys.stderr)
        return 1

    if args.fix:
        spec_path.write_text(json.dumps(spec, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        print(f"[FIX] 已写回 {spec_path}")
    print(f"[PASS] {len(spec.get('shots', []))} 个 shot_plan 通过 shot-acceptance/v1 $defs/shotPlan")
    if "bible" in spec:
        print(f'[PASS] bible_hash={spec["bible"]["bible_hash"]}')
    return 0


def md_table(headers, rows):
    out = ["| " + " | ".join(map(str, headers)) + " |",
           "|" + "|".join(["---"] * len(headers)) + "|"]
    for r in rows:
        out.append("| " + " | ".join("" if v is None else str(v) for v in r) + " |")
    return "\n".join(out)


def cmd_render(args):
    spec_path = Path(args.spec)
    spec = json.loads(spec_path.read_text(encoding="utf-8"))
    out = Path(args.out) if args.out else spec_path.with_suffix(".md")

    L = []
    L.append(f'# {spec.get("title", spec.get("spec_id"))}')
    L.append("")
    L.append(f'- 规格 ID：`{spec.get("spec_id")}`')
    L.append(f'- 版本：`{spec.get("spec_version")}`')
    L.append(f'- 状态：**{spec.get("status")}**')
    L.append(f'- 一句话：{spec.get("logline", "")}')
    L.append("")
    L.append("> 机器可读版本是同目录 JSON，字段与工作台 `shot-acceptance/v1` 的 "
             "`$defs/shotPlan` 对齐；本文件由 `review-kit/spec_tool.py render` 生成，不要手改。")
    L.append("")

    conv = spec.get("conventions", {})
    if conv:
        L.append("### 口径约定")
        L.append("")
        L.append(md_table(["项", "定义"], [[k, v] for k, v in conv.items()]))
        L.append("")

    env = spec.get("runtime_envelope", {})
    L.append("## 1. 已知边界（不按接口参数设计）")
    L.append("")
    L.append(md_table(["项", "真实情况"], [
        ["16:9 原生", f'{env.get("native_16x9", {}).get("width")}×{env.get("native_16x9", {}).get("height")}，没有 4K'],
        ["图生视频档位", f'{env.get("image_to_video_native", {}).get("width")}×{env.get("image_to_video_native", {}).get("height")}'],
        ["帧率", f'{env.get("fps_fixed")} fps（固定）'],
        ["单条上限", f'约 {env.get("max_duration_s")} s'],
        ["duration / aspect_ratio / size", "只拼进提示词，不进入上游参数，实测不生效"],
        ["音频", env.get("audio", "")],
        ["账号配额", f'{env.get("quota", {}).get("account")}，本周已用约 {env.get("quota", {}).get("weekly_used_pct_at_spec_time")}%，{env.get("quota", {}).get("weekly_reset")} 重置'],
    ]))
    L.append("")
    L.append("### 能力对账")
    L.append("")
    L.append(md_table(["要求", "真实能力", "为什么", "生成时怎么处理", "后期怎么补"],
                      [[m["requirement"], m["capability"], m["why"], m["generation_handling"], m["post_fix"]]
                       for m in spec.get("capability_matrix", [])]))
    L.append("")
    L.append("能力词表：" + "；".join(f'`{k}`={v}' for k, v in env.get("capability_vocabulary", {}).items()))
    L.append("")

    dp = spec.get("delivery_prompt", {})
    if dp:
        L.append("## 2. 整条投递提示词（单次生成）")
        L.append("")
        L.append(f'- 模式：`{dp.get("mode")}`')
        L.append(f'- {dp.get("note", "")}')
        L.append("")
        L.append("```text")
        L.append(dp.get("text", ""))
        L.append("```")
        L.append("")

    L.append("## 3. 三段规格")
    L.append("")
    for i, shot in enumerate(spec.get("shots", []), 1):
        tc = shot["timecode"]
        cam = shot["directing"]["camera"]
        light = shot["directing"]["lighting"]
        L.append(f'### 段 {i} · {shot["shot_id"]} · {tc["in_s"]:.1f}–{tc["out_s"]:.1f}s（{tc["duration_s"]:.1f}s）')
        L.append("")
        L.append(f'**{shot["label"]}**')
        L.append("")
        L.append(md_table(["项", "值"], [
            ["景别 / 角度", f'{shot["shot_plan"]["locks"]["S"]["shot_size"]} / {shot["shot_plan"]["locks"]["S"]["angle"]}'],
            ["机位高度", f'{cam["height_m"]} m'],
            ["机位距离", f'{cam["distance_m"]} m'],
            ["焦距（全画幅等效）", f'{cam["lens_mm_ff"]} mm'],
            ["光圈 / 景深", f'f/{cam["aperture_f"]}；{cam["dof"]}'],
            ["运动", cam["movement"]],
            ["运动动机", cam["movement_motivation"]],
            ["构图", cam["framing_note"]],
            ["主光", f'方位 {light["key"]["azimuth_deg"]}°，仰角 {light["key"]["elevation_deg"]}°，{light["key"]["color_k"]}K，{light["key"]["quality"]}'],
            ["轮廓光", f'方位 {light["rim"]["azimuth_deg"]}°，仰角 {light["rim"]["elevation_deg"]}°；{light["rim"]["note"]}'],
            ["曝光", "锁定，不跳变" if light.get("exposure_lock") else "未锁"],
            ["禁止项", "；".join(shot["shot_plan"].get("negative_constraints", []))],
        ]))
        L.append("")
        L.append("**拼装后的英文提示词（本段）**")
        L.append("")
        L.append("```text")
        L.append(shot["prompt_en"])
        L.append("```")
        L.append("")
        L.append("可观测项：")
        for ob in shot.get("expected_observables", []):
            L.append(f"- {ob}")
        L.append("")

    L.append("## 4. 分镜面板投影")
    L.append("")
    L.append(md_table(["#", "镜头", "时间码", "时长", "景别", "焦距", "运动", "主体", "背景", "视线", "情绪"],
                      [[s["index"], s["shot_id"], f'{s["tc_in"]}–{s["tc_out"]}', f'{s["duration_s"]}s',
                        s["shot_size"], f'{s["lens_mm_ff"]}mm', s["camera_move"], s["subject"],
                        s["background"], s["gaze"], s["emotion"]]
                       for s in spec.get("storyboard_projection", [])]))
    L.append("")

    floor = spec.get("floor_projection", {})
    L.append("## 5. 场务面板投影")
    L.append("")
    L.append(md_table(["项", "内容"], [
        ["场景", f'{floor.get("scene_id")} · {floor.get("location")}'],
        ["时间 / 天气", f'{floor.get("time_of_day")}；{floor.get("weather")}'],
        ["陈设", "；".join(floor.get("set_dressing", []))],
        ["机身 / 镜头", f'{floor.get("camera_package", {}).get("body")}；' + "、".join(floor.get("camera_package", {}).get("lenses_ff", []))],
        ["支撑 / 滤镜", f'{floor.get("camera_package", {}).get("support")}；' + "、".join(floor.get("camera_package", {}).get("filters", []))],
        ["灯光", f'{floor.get("lighting", {}).get("key")}；{floor.get("lighting", {}).get("rim")}'],
        ["演员 / 服装", "；".join(f'{c["character_id"]}：{c["wardrobe"]}，{c["hair"]}' for c in floor.get("cast", []))],
        ["群演", "；".join(f'{e["count"]} 人：{e["note"]}' for e in floor.get("extras", []))],
        ["道具", "、".join(floor.get("props", []))],
        ["连续性", "；".join(floor.get("continuity", []))],
        ["后期声音", "；".join(floor.get("audio_post", []))],
    ]))
    L.append("")

    L.append("## 6. 验收计划（量具直接读这份 JSON）")
    L.append("")
    L.append(f'命令：`{spec.get("acceptance_plan", {}).get("command")}`')
    L.append("")
    L.append(md_table(["硬闸", "指标", "期望"], [
        [c["id"], c["metric"], f'{c["op"]} {c.get("value", "")}']
        for c in spec.get("acceptance_plan", {}).get("hard_checks", [])
    ]))
    L.append("")
    L.append(md_table(["镜头", "时间窗", "设计判据", "人工检查"], [
        [s["shot_id"], f'{s["window"][0]}–{s["window"][1]}s',
         "；".join(f'{c["metric"]} {c["op"]} {c["value"]}' for c in s.get("design_checks", [])),
         "；".join(s.get("manual_checks", []))]
        for s in spec.get("acceptance_plan", {}).get("segment_checks", [])
    ]))
    L.append("")
    cut = spec.get("acceptance_plan", {}).get("cut_check", {})
    L.append(f'切点：期望 {cut.get("expected_cuts_s")}，容差 ±{cut.get("tolerance_s")}s，至少 {cut.get("min_cuts")} 个。')
    L.append("")
    L.append("### 提示词逐条对账")
    L.append("")
    L.append(md_table(["ID", "要求", "能力", "自动判据", "后期"],
                      [[c["id"], c["requirement"], c["capability"],
                        f'{c["metric"]} {c["op"]} {c.get("value", "")}' if c.get("metric") and c["op"] not in ("manual", "report_only") else c["op"],
                        c.get("post_fix", "")]
                       for c in spec.get("acceptance_plan", {}).get("prompt_reconciliation", [])]))
    L.append("")

    L.append("## 7. 后期补救（仅方案与代价，不在生成轮执行）")
    L.append("")
    L.append(md_table(["优先级", "动作", "代价估计", "风险"],
                      [[p.get("priority"), p["action"], p["cost"], p["risk"]]
                       for p in spec.get("post_fix_plan", [])]))
    L.append("")

    L.append("## 8. 数据来源与边界")
    L.append("")
    prov = spec.get("provenance", {})
    for k, v in prov.items():
        L.append(f"- **{k}**：{v}")
    ip = spec.get("identity_policy", {})
    if ip:
        L.append(f'- **身份锚定**：anchor={ip.get("anchor")}；{ip.get("reason")}')
        L.append(f'- **建议**：{ip.get("recommendation")}')
    L.append("")
    L.append("量具检测边界：手指数量、头发穿模、字幕水印没有可靠自动检测器；报告会标 UNVERIFIED 并给证据帧，"
             "不会用启发式分数假装结论。机位位移只在有刚性背景的段落可信。")
    L.append("")

    out.write_text("\n".join(L), encoding="utf-8")
    print(str(out))
    return 0


def main(argv=None):
    ap = argparse.ArgumentParser(description="marguerite production spec 校验/渲染")
    sub = ap.add_subparsers(dest="cmd", required=True)
    v = sub.add_parser("validate")
    v.add_argument("--spec", required=True)
    v.add_argument("--schema", default=str(DEFAULT_SCHEMA))
    v.add_argument("--fix", action="store_true")
    v.set_defaults(func=cmd_validate)
    r = sub.add_parser("render")
    r.add_argument("--spec", required=True)
    r.add_argument("--out")
    r.set_defaults(func=cmd_render)
    args = ap.parse_args(argv)
    return args.func(args)


if __name__ == "__main__":
    sys.exit(main())
