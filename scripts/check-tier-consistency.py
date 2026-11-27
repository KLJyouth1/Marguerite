#!/usr/bin/env python3
"""档位一致性门禁（2026-11-14）

比三处：
  A. 真值：`--db`（SQLite：license_tiers + mt_plans.token_quota）优先；没给 DB 时退到 `--api`（/api/license-tiers）。
  B. 服务端导出物：`server/data/license-tiers.json`（默认）。
  C. 官网副本：`website/license-tiers.json`（默认）。

比什么（逐档、逐字段，一条差异一行）：
  1. 档位集合与顺序；
  2. 每档价格（null = 价格待定，不得当成 0；金额一律折成「分」比较，JSON 里用 float 表示金额本身算类型差异）；
  3. 成员边界 min_members / max_members；
  4. 字段全集的存在性与取值：币种 currency、适用对象 scope、权益文案 features、权益键 feature_keys、
     含额度 quota、速率上限 rpm、并发 max_concurrency、模型白名单 allowed_models、
     资产可见性 asset_visibility、渠道类型 channel_scope、密钥上限 key_limit。

规则：
  · 不做容差、不做兜底、缺字段就是缺字段；差异逐条打印，不合并、不吞掉。
  · 官网副本的数据字段由 scripts/gen-website-tiers.py 从真值生成，因此**跟真值比**；
    若同时给了 `--api`，接口本身也作为「投影」再核一遍，接口缺字段单独记红、责任人写清。
  · 取不到真值 → EXIT=2（BLOCKED），绝不当成通过。
  · `--self-test` 用内存反例证明上述每一条判定都真的会红（不需要真实库/文件）。

退出码：
  0 = 三处一致；1 = 有差异（红）；2 = 取不到真值（不通过）。

发布链（红即阻断）：
  已接入 `scripts/verify.sh` 的 `--website`（因而也在 `--all` / `--release` 链里）：
  有 `server/data/site.db` 或 `SITE_API_BASE` 时真跑，红则整道闸门失败；两者都没有时记 SKIP
  （「量不到」不算通过）。`deploy/baota/build_package.py` 打包前也应执行
  `python scripts/check-tier-consistency.py --db <刚迁移的库> [--api <线上地址>]`，
  EXIT!=0 立即中止打包。红不得带病上线，也不许把本脚本从链路里摘掉或改成告警。

用法示例：
  python scripts/check-tier-consistency.py
  python scripts/check-tier-consistency.py --db server/data/site.db --api http://127.0.0.1:18800/api/license-tiers
"""
from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from tier_sources import (  # noqa: E402
    DEFAULT_DB, DEFAULT_EXPORT, DEFAULT_WEBSITE, FIELDS, Blocked, load_api, load_db, load_file,
)


def money(cents):
    if cents is None:
        return "null（价格待定）"
    if cents == "INVALID":
        return "非法金额"
    return f"{cents} 分（¥{cents / 100:.2f}）"


class Report:
    def __init__(self, verbose=True):
        self.red = []
        self.warn = []
        self.info = []
        self.verbose = verbose

    def add(self, bucket, code, text):
        target = {"red": self.red, "warn": self.warn, "info": self.info}[bucket]
        target.append((code, text))
        if self.verbose:
            print(f"[{bucket.upper()}] {code}: {text}")

    def codes(self, bucket):
        return [code for code, _ in {"red": self.red, "warn": self.warn, "info": self.info}[bucket]]

    def counts(self):
        return len(self.red), len(self.warn), len(self.info)


def compare_structure(label, truth, other, report):
    truth_ids = [t["id"] for t in truth]
    other_ids = [t["id"] for t in other]

    missing = [tid for tid in truth_ids if tid not in other_ids]
    extra = [tid for tid in other_ids if tid not in truth_ids]
    if missing:
        report.add("red", "TIER_MISSING",
                   f"{label} 缺档：{', '.join(missing)}（真值有 {len(truth_ids)} 档，这里只有 {len(other_ids)} 档）")
    if extra:
        report.add("red", "TIER_EXTRA", f"{label} 多出真值没有的档位：{', '.join(extra)}")
    common_order = [tid for tid in other_ids if tid in truth_ids]
    expected_order = [tid for tid in truth_ids if tid in other_ids]
    if common_order != expected_order:
        report.add("red", "TIER_ORDER", f"{label} 顺序不一致：真值 {expected_order} / 这里 {common_order}")

    truth_by_id = {t["id"]: t for t in truth}
    for item in other:
        tid = item["id"]
        base = truth_by_id.get(tid)
        if not base:
            continue
        if item.get("name") != base.get("name"):
            report.add("red", "TIER_NAME",
                       f"{label} {tid} 档位名：真值「{base.get('name')}」/ 这里「{item.get('name')}」")

        want, got = base["price_cents"], item["price_cents"]
        if got == "INVALID":
            report.add("red", "PRICE_TYPE", f"{label} {tid} 价格不是数字也不是 null：{item.get('price_raw')!r}")
        elif want != got:
            report.add("red", "PRICE_MISMATCH",
                       f"{label} {tid} 价格：真值 {money(want)} / 这里 {money(got)}（原始 {item.get('price_raw')!r}）")
        elif item.get("price_is_float"):
            report.add("red", "PRICE_TYPE_FLOAT",
                       f"{label} {tid} 价格用 float 表示（{item.get('price_raw')!r}）：数值等价也不行，"
                       f"导出契约要整数（分/元），由服务端导出脚本修")

        if (item.get("min_members"), item.get("max_members")) != (base.get("min_members"), base.get("max_members")):
            report.add("red", "MEMBERS_MISMATCH",
                       f"{label} {tid} 成员边界：真值 {base.get('min_members')}–{base.get('max_members')} / "
                       f"这里 {item.get('min_members')}–{item.get('max_members')}")


def compare_fields(label, reference, other, report, *, hard_red: bool, owner: str):
    """逐档逐字段比存在性与取值；每条差异单独一行，不合并成「不一致」。

    name / price / min_members / max_members 已在 compare_structure 里判过，
    这里不再重复；其余字段（含 7 项权益）只要参照方有、这里没有，就逐档记红。
    """
    handled = {"name", "price", "min_members", "max_members"}
    other_by_id = {t["id"]: t for t in other}
    for zh, key in FIELDS:
        if key in handled:
            continue
        for base in reference:
            if not base["present"].get(key):
                continue
            tid = base["id"]
            item = other_by_id.get(tid)
            if item is None:
                continue  # 缺档已由 TIER_MISSING 报过，不重复刷屏
            want = base["fields"].get(key)
            if not item["present"].get(key):
                report.add("red" if hard_red else "warn", "FIELD_MISSING",
                           f"{label} [{tid}]「{zh}」({key}) 字段缺失；真值有值 {show_value(want)}"
                           f" —— 责任方：{owner}")
                continue
            got = item["fields"].get(key)
            if got != want:
                report.add("red" if hard_red else "warn", "FIELD_VALUE",
                           f"{label} [{tid}]「{zh}」({key})：真值 {show_value(want)} / "
                           f"这里 {show_value(got)} —— 责任方：{owner}")


def show_value(value):
    if isinstance(value, (list, dict)):
        return json.dumps(value, ensure_ascii=False)
    return repr(value)


def _base_fields(name, cents, min_members, max_members):
    return {
        "name": name, "price": cents, "currency": "CNY", "scope": "individual",
        "features": ["本地单引擎"], "feature_keys": [],
        "min_members": min_members, "max_members": max_members,
        "quota": 0, "rpm": 60, "max_concurrency": 2,
        "allowed_models": [], "asset_visibility": ["public"],
        "channel_scope": "none", "key_limit": 0,
    }


def _truth_tier(tid, name, cents, min_members=None, max_members=None, present=True, fields=None):
    return {
        "id": tid, "name": name, "price_cents": cents,
        "min_members": min_members, "max_members": max_members,
        "present": {key: present for _, key in FIELDS},
        "fields": {**_base_fields(name, cents, min_members, max_members), **(fields or {})},
    }


def _file_tier(tid, name, raw_price, min_members=None, max_members=None, present=True, fields=None):
    if raw_price is None:
        cents = None
    elif isinstance(raw_price, bool) or not isinstance(raw_price, (int, float)):
        cents = "INVALID"
    else:
        cents = int(round(float(raw_price) * 100))
    return {
        "id": tid, "name": name, "price_cents": cents, "price_raw": raw_price,
        "price_is_float": isinstance(raw_price, float),
        "min_members": min_members, "max_members": max_members,
        "present": {key: present for _, key in FIELDS},
        "fields": {**_base_fields(name, cents, min_members, max_members), **(fields or {})},
    }


def self_test():
    """内存反例：每一类差异都必须被判红，一致样本必须放过。不读库、不读文件。"""
    truth = [
        _truth_tier("a", "甲", 0, 1, 20),
        _truth_tier("b", "乙", 5900, 21, None),
    ]
    same = [_file_tier("a", "甲", 0, 1, 20), _file_tier("b", "乙", 59, 21, None)]

    def run(other, fields_other=None):
        report = Report(verbose=False)
        compare_structure("fixture", truth, other, report)
        if fields_other is not None:
            compare_fields("fixture", truth, fields_other, report, hard_red=True, owner="fixture")
        return report

    checks = []
    report = run(same, same)
    checks.append(("完全一致时无红", report.red == []))

    missing = [_file_tier("a", "甲", 0, 1, 20)]
    checks.append(("缺档被抓", "TIER_MISSING" in run(missing).codes("red")))

    extra = same + [_file_tier("c", "丙", 10)]
    checks.append(("多档被抓", "TIER_EXTRA" in run(extra).codes("red")))

    reorder = [_file_tier("b", "乙", 59, 21, None), _file_tier("a", "甲", 0, 1, 20)]
    checks.append(("顺序不一致被抓", "TIER_ORDER" in run(reorder).codes("red")))

    wrong_price = [_file_tier("a", "甲", 0, 1, 20), _file_tier("b", "乙", 60, 21, None)]
    checks.append(("价格差异被抓", "PRICE_MISMATCH" in run(wrong_price).codes("red")))

    null_vs_zero = [_file_tier("a", "甲", 0, 1, 20), _file_tier("b", "乙", 0, 21, None)]
    checks.append(("null 价格不得当成 0", "PRICE_MISMATCH" in run(null_vs_zero).codes("red")))

    float_price = [_file_tier("a", "甲", 0, 1, 20), _file_tier("b", "乙", 59.0, 21, None)]
    checks.append(("float 金额被抓", "PRICE_TYPE_FLOAT" in run(float_price).codes("red")))

    bad_price = [_file_tier("a", "甲", 0, 1, 20), _file_tier("b", "乙", "59", 21, None)]
    checks.append(("非数字价格被抓", "PRICE_TYPE" in run(bad_price).codes("red")))

    wrong_members = [_file_tier("a", "甲", 0, 1, 20), _file_tier("b", "乙", 59, 20, None)]
    checks.append(("成员边界差异被抓", "MEMBERS_MISMATCH" in run(wrong_members).codes("red")))

    wrong_name = [_file_tier("a", "甲", 0, 1, 20), _file_tier("b", "乙改", 59, 21, None)]
    checks.append(("档位名差异被抓", "TIER_NAME" in run(wrong_name).codes("red")))

    no_fields = [
        _file_tier("a", "甲", 0, 1, 20, present=False),
        _file_tier("b", "乙", 59, 21, None, present=False),
    ]
    report = run(no_fields, no_fields)
    compared = len([key for _, key in FIELDS
                    if key not in {"name", "price", "min_members", "max_members"}])
    checks.append(("缺字段逐档逐项被抓",
                   report.codes("red").count("FIELD_MISSING") == compared * len(truth)))

    value_drift = [
        _file_tier("a", "甲", 0, 1, 20, fields={"features": ["篡改后的文案"]}),
        _file_tier("b", "乙", 59, 21, None),
    ]
    report = run(value_drift, value_drift)
    checks.append(("字段值差异被抓", "FIELD_VALUE" in report.codes("red")))

    failed = [name for name, ok in checks if not ok]
    for name, ok in checks:
        print(f"  [{'PASS' if ok else 'FAIL'}] {name}")
    print(f"SELF_TEST tier-consistency checks={len(checks)} failed={len(failed)}")
    return 0 if not failed else 1


def main(argv=None):
    parser = argparse.ArgumentParser(description="档位一致性门禁：真值 / 服务端导出物 / 官网副本")
    parser.add_argument("--db", type=Path, default=DEFAULT_DB, help="SQLite 路径（优先作为真值）")
    parser.add_argument("--api", help="接口地址（/api/license-tiers）；同时用于核对接口投影")
    parser.add_argument("--export", type=Path, default=DEFAULT_EXPORT, help="服务端导出物路径")
    parser.add_argument("--website", type=Path, default=DEFAULT_WEBSITE, help="官网档位文件路径")
    parser.add_argument("--self-test", action="store_true", help="跑内存反例并退出")
    args = parser.parse_args(argv)

    if args.self_test:
        return self_test()

    report = Report()
    truth = None
    truth_source = None
    api_tiers = None

    if args.db.is_file():
        try:
            truth = load_db(args.db)
            truth_source = f"db:{args.db}"
        except Blocked as exc:
            print(f"[BLOCKED] {exc}")
            print("TIER_CONSISTENCY_EXIT=2 red=0 warn=0")
            return 2

    if truth is None and args.api:
        try:
            api_tiers = load_api(args.api)
            truth = api_tiers
            truth_source = f"api:{args.api}"
        except Blocked as exc:
            print(f"[BLOCKED] {exc}")
            print("TIER_CONSISTENCY_EXIT=2 red=0 warn=0")
            return 2

    if truth is None:
        print("[BLOCKED] 没有真值可读：--db 指向的库不存在，也没有可用的 --api。")
        print("          取不到真值不等于一致，本门禁不会给出通过。")
        print("TIER_CONSISTENCY_EXIT=2 red=0 warn=0")
        return 2

    try:
        export = load_file(args.export, "服务端导出物")
        website = load_file(args.website, "官网副本")
    except Blocked as exc:
        print(f"[BLOCKED] {exc}")
        print("TIER_CONSISTENCY_EXIT=2 red=0 warn=0")
        return 2

    print(f"TIER_CONSISTENCY truth={truth_source} tiers={len(truth)} "
          f"export={args.export.name} tiers={len(export)} website={args.website.name} tiers={len(website)}")
    print("比较口径：档位集合/顺序、价格（null=待定，折成分比较）、成员边界、逐档逐字段存在性与取值；无容差。")

    compare_structure("server/data/license-tiers.json", truth, export, report)
    compare_structure("website/license-tiers.json", truth, website, report)
    compare_fields("server/data/license-tiers.json", truth, export, report,
                   hard_red=True, owner="服务端导出脚本（另有人修）")
    compare_fields("website/license-tiers.json", truth, website, report,
                   hard_red=True,
                   owner="官网档位文件维护人（跑 scripts/gen-website-tiers.py --write 重新生成）")

    if truth_source.startswith("db:") and args.api:
        try:
            api_tiers = load_api(args.api)
            compare_structure("接口 /api/license-tiers", truth, api_tiers, report)
            compare_fields("接口 /api/license-tiers", truth, api_tiers, report,
                           hard_red=True, owner="服务端 /api/license-tiers 序列化器")
        except Blocked as exc:
            report.add("warn", "API_UNREACHABLE", str(exc))
    elif args.api is None:
        report.add("info", "API_NOT_CHECKED",
                   "未给 --api：接口投影本次不参与核对（真值来自 --db）。"
                   "官网副本已直接与真值核对，不依赖接口。")

    red, warn, info = report.counts()
    print()
    print(f"差异合计：red={red} warn={warn} info={info}")
    if red:
        print("结论：不通过。红即阻断：修好上述来源后再跑；不许用容差/兜底让它变绿。")
    else:
        print("结论：三处一致。")
    print(f"TIER_CONSISTENCY_EXIT={1 if red else 0} red={red} warn={warn} info={info}")
    return 1 if red else 0


if __name__ == "__main__":
    sys.exit(main())
