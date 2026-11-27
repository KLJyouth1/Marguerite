#!/usr/bin/env python3
"""从真值生成官网档位文件（2026-11-14）。

唯一源：数据库 `license_tiers`（`features` / `feature_keys` / 价格 / 成员边界 / 额度 / 速率等），
或 `/api/license-tiers`。`website/license-tiers.json` 是**只读导出物**，全部字段由本脚本产出：
  · 身份与数据字段：id / name / price / currency / scope / features / feature_keys /
    token_quota / rpm / max_concurrency / allowed_models / asset_visibility / channel_scope / key_limit；
  · 展示字段：summary ← 后台 note；included ← features；limits / paid_addons ← feature_keys 的差集；
  · 固定口径：note（示例值待确认）、mit_disclaimer、member_boundary_note。
简言之：**禁止手改**，也不存在「官网另写一份权益文案」——权益语义只认后台 features / feature_keys。

用法：
  python scripts/gen-website-tiers.py --check     # 只校验，不改文件；不一致 exit 1
  python scripts/gen-website-tiers.py --write     # 写回 website/license-tiers.json
  真值来源：--db（默认 server/data/site.db）优先，否则 --api。
"""
from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from tier_sources import (  # noqa: E402
    DEFAULT_DB, DEFAULT_WEBSITE, Blocked, load_api, load_db,
)


README = ("只读导出物：全部字段由 scripts/gen-website-tiers.py 从真值（DB / /api/license-tiers）生成；"
          "禁止手改，下次生成会覆盖。权益语义只认后台 features / feature_keys。")
NOTE = "档位、价格与权益来自后台配置；以账户中心实际开通状态为准"
MIT_DISCLAIMER = ("Rust/Python 内核依旧 MIT，任何人可自由编译使用；"
                  "付费只针对云端推理与额度服务，不是软件本体，不改变本地软件授权；"
                  "可购买性以账户中心实际订单状态为准。")
BOUNDARY_NOTE = ("成员数按自然人成员数计：≤20 人（含 20）归小型组织；>20 人归企业；"
                 "不按账号数/席位浮动，也不按并发数。")

# feature_keys 的唯一词表：官网的中文权益名只在这里维护一次，不散落在 JSON 里。
KEY_LABELS = {
    "market.private.read": "私有市场资产读取",
    "market.private.download": "私有市场资产下载",
    "organization.workspace": "组织可见性资产",
}
KEY_ORDER = list(KEY_LABELS)

# 后台能力目录里明确“当前不可用”的键：即使出现在档位 feature_keys 中，
# 也不能在官网写成“升级后获得”。说明单独列出，不改变 feature_keys 真值。
UNAVAILABLE_KEYS = {
    "organization.workspace": "组织可见性资产（organization.workspace）当前未提供",
}

DATA_KEYS = [
    ("token_quota", "quota"),
    ("rpm", "rpm"),
    ("max_concurrency", "max_concurrency"),
    ("allowed_models", "allowed_models"),
    ("asset_visibility", "asset_visibility"),
    ("channel_scope", "channel_scope"),
    ("key_limit", "key_limit"),
]


def ordered_keys(keys):
    known = [key for key in KEY_ORDER if key in keys]
    extra = sorted(key for key in keys if key not in KEY_LABELS)
    return known + extra


def label(key):
    return KEY_LABELS.get(key, key)


def derive_limits(keys):
    missing = ordered_keys(set(KEY_LABELS) - set(keys))
    out = []
    for key in missing:
        suffix = "；服务尚未启用" if key in UNAVAILABLE_KEYS else ""
        out.append(f"不含{label(key)}（{key}{suffix}）")
    return out


def derive_addons(keys, higher_keys):
    # 不可用能力不得写成“升级后获得”；它们由 unavailable_features 单独说明。
    unlocked = ordered_keys(set(higher_keys) - set(keys) - set(UNAVAILABLE_KEYS))
    return [f"升级后获得{label(key)}（{key}）" for key in unlocked]


def build(truth):
    out = []
    for index, tier in enumerate(truth):
        fields = tier["fields"]
        if not tier["present"].get("features"):
            raise SystemExit(f"真值 {tier['id']} 缺 features：无法生成权益文案，拒绝用模板补")
        if not tier["present"].get("feature_keys"):
            raise SystemExit(f"真值 {tier['id']} 缺 feature_keys：无法生成权益差集，拒绝用模板补")
        if not fields.get("note"):
            raise SystemExit(f"真值 {tier['id']} 缺 note：无法生成 summary，拒绝编造说明")

        keys = list(fields["feature_keys"])
        higher = set()
        for later in truth[index + 1:]:
            higher.update(later["fields"].get("feature_keys") or [])

        cents = tier["price_cents"]
        entry = {
            "_readme": README,
            "id": tier["id"],
            "name": tier["name"],
            "summary": fields["note"],
            "price": None if cents is None else (cents // 100 if cents % 100 == 0 else cents / 100),
            "currency": fields.get("currency"),
            "scope": fields.get("scope"),
            "note": NOTE,
            "features": list(fields["features"]),
            "feature_keys": keys,
            "included": list(fields["features"]),
            "paid_addons": derive_addons(keys, higher),
            "limits": derive_limits(keys),
            "unavailable_features": [UNAVAILABLE_KEYS[key] for key in ordered_keys(set(keys) & set(UNAVAILABLE_KEYS))],
            "mit_disclaimer": MIT_DISCLAIMER,
            "member_boundary": {
                "min": tier["min_members"],
                "max": tier["max_members"],
                "min_inclusive": True,
                "max_inclusive": tier["max_members"] is not None,
            },
        }
        if fields.get("scope") == "organization":
            entry["member_boundary_note"] = BOUNDARY_NOTE
        for out_key, source_key in DATA_KEYS:
            entry[out_key] = fields.get(source_key)
        out.append(entry)
    return out


def main(argv=None):
    parser = argparse.ArgumentParser(description="从真值生成官网档位文件")
    parser.add_argument("--db", type=Path, default=DEFAULT_DB)
    parser.add_argument("--api")
    parser.add_argument("--website", type=Path, default=DEFAULT_WEBSITE)
    group = parser.add_mutually_exclusive_group(required=True)
    group.add_argument("--check", action="store_true", help="只校验是否与真值一致")
    group.add_argument("--write", action="store_true", help="写回官网文件")
    args = parser.parse_args(argv)

    try:
        if args.db.is_file():
            truth = load_db(args.db)
        elif args.api:
            truth = load_api(args.api)
        else:
            raise Blocked("没有真值：--db 指向的库不存在，也没给 --api")
        current = args.website.read_text(encoding="utf-8") if args.website.is_file() else ""
    except Blocked as exc:
        print(f"[BLOCKED] {exc}")
        return 2

    updated = build(truth)
    rendered = json.dumps(updated, ensure_ascii=False, indent=2) + "\n"

    if args.check:
        if rendered == current:
            print(f"GEN_TIERS_OK {args.website} 与真值一致（{len(updated)} 档）")
            return 0
        print(f"GEN_TIERS_DRIFT {args.website} 与真值不一致；跑 --write 重新生成")
        print("TIER_GEN_EXIT=1")
        return 1

    args.website.write_text(rendered, encoding="utf-8", newline="\n")
    print(f"GEN_TIERS_WRITTEN {args.website}（{len(updated)} 档）")
    return 0


if __name__ == "__main__":
    sys.exit(main())
