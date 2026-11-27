#!/usr/bin/env python3
"""官网 campaigns/license-tiers 配置、语义与解析器门禁。"""
from __future__ import annotations
import argparse
import copy
from datetime import datetime
from itertools import combinations
import json
import math
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parent.parent
SITE = ROOT / "website"
CAMPAIGNS = SITE / "campaigns.json"
TIERS = SITE / "license-tiers.json"
LOADER = SITE / "site-config.js"
SERVER_CONFIG = ROOT / "server" / "app" / "config.py"
NODE_TESTS = ROOT / "scripts" / "pricing-test.cjs"
NOTE = "档位、价格与权益来自后台配置；以账户中心实际开通状态为准"
CAMPAIGN_NOTE = "示例值，待所有者确认"
BOUNDARY_NOTE = "成员数按自然人成员数计：≤20 人（含 20）归小型组织；>20 人归企业；不按账号数/席位浮动，也不按并发数。"
TIME = re.compile(r"^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d{1,3})?\+08:00$")
TIER_IDS = {"personal_noncommercial", "personal_commercial", "professional", "small_organization", "enterprise"}
LOADER_PREFIX = "// GENERATED from campaigns.json + license-tiers.json by scripts/check-pricing-config.py --write-loader; do not edit.\n(function (root) {\n  'use strict';\n  var config = {\n  \"siteBaseUrl\": "
LOADER_SUFFIX = "\n};\n  if (typeof module === 'object' && module.exports) module.exports = config;\n  else root.MARGUERITE_SITE_CONFIG = config;\n}(typeof globalThis !== 'undefined' ? globalThis : this));\n"


def number(value):
    return isinstance(value, (int, float)) and not isinstance(value, bool) and math.isfinite(value)


def validate(campaigns, tiers):
    errors = []
    def fail(rule, path, detail): errors.append((rule, path, detail))
    if not isinstance(campaigns, list):
        return [("CAMPAIGNS_TYPE", "campaigns", "必须是数组")]
    if not isinstance(tiers, list):
        return [("TIERS_TYPE", "license-tiers", "必须是数组")]
    seen = set()
    windows = {}
    for i, c in enumerate(campaigns):
        p = f"campaigns[{i}]"
        if not isinstance(c, dict):
            fail("FIELD_TYPE", p, "必须是 object"); continue
        required = ("id", "title", "desc", "start", "end", "scope", "visible_pages", "banner_color", "cta_text", "cta_href", "countdown", "stackable", "note")
        for key in required:
            if key not in c: fail("FIELD_REQUIRED", f"{p}.{key}", "必填字段缺失")
        cid = c.get("id")
        if not isinstance(cid, str) or not cid:
            fail("ID_INVALID", f"{p}.id", "必须是非空字符串")
        elif cid in seen: fail("ID_DUPLICATE", f"{p}.id", f"重复 id: {cid}")
        else: seen.add(cid)
        for key in ("title", "desc", "cta_text", "cta_href"):
            if not isinstance(c.get(key), str) or not c.get(key): fail("FIELD_TYPE", f"{p}.{key}", "必须是非空字符串")
        scope = c.get("scope")
        if not isinstance(scope, list) or not scope:
            fail("SCOPE_REQUIRED", f"{p}.scope", "必须是非空数组")
        else:
            for value in scope:
                if value not in {"individual", "organization", "all"}: fail("SCOPE_UNKNOWN", f"{p}.scope", f"未知 scope: {value}")
        pages = c.get("visible_pages")
        if not isinstance(pages, list) or not pages:
            fail("VISIBLE_PAGES_REQUIRED", f"{p}.visible_pages", "必须是非空数组")
        else:
            for page in pages:
                valid = isinstance(page, str) and page.startswith("/") and page.endswith(".html") and ".." not in page
                if not valid: fail("VISIBLE_PAGE_INVALID", f"{p}.visible_pages", f"非法页面路径: {page}")
                elif not (SITE / page.lstrip("/")).is_file(): fail("VISIBLE_PAGE_MISSING", f"{p}.visible_pages", f"页面不存在: {page}")
        if c.get("banner_color") not in {"accent", "neutral", "warning"}: fail("BANNER_COLOR_UNKNOWN", f"{p}.banner_color", "仅支持 accent/neutral/warning")
        if not isinstance(c.get("countdown"), bool): fail("FIELD_TYPE", f"{p}.countdown", "必须是 boolean")
        if not isinstance(c.get("stackable"), bool): fail("STACKABLE_REQUIRED", f"{p}.stackable", "必须显式填写 boolean")
        if "priority" in c and not number(c["priority"]): fail("PRIORITY_TYPE", f"{p}.priority", "必须是有限数字")
        if c.get("note") != CAMPAIGN_NOTE: fail("EXAMPLE_NOTE_REQUIRED", f"{p}.note", f"必须标注 {CAMPAIGN_NOTE}")
        parsed = {}
        for key in ("start", "end"):
            value = c.get(key)
            if not isinstance(value, str) or not TIME.fullmatch(value):
                fail("TIMEZONE_INVALID", f"{p}.{key}", "必须是带 +08:00 的显式时间")
                continue
            try: parsed[key] = datetime.fromisoformat(value)
            except ValueError: fail("TIME_INVALID", f"{p}.{key}", "不是真实日历时间")
        if len(parsed) == 2:
            if parsed["end"] <= parsed["start"]: fail("WINDOW_REVERSED", p, "必须满足 end > start")
            else: windows[i] = (parsed["start"], parsed["end"])
        discount = c.get("discount")
        if discount is not None:
            if not isinstance(discount, dict): fail("FIELD_TYPE", f"{p}.discount", "必须是 object")
            else:
                kind, value = discount.get("type"), discount.get("value")
                if kind not in {"percent", "amount", "override"}: fail("DISCOUNT_TYPE_UNKNOWN", f"{p}.discount.type", "未知折扣类型")
                if not number(value): fail("PRICE_TYPE", f"{p}.discount.value", "必须是有限数字")
                elif kind == "percent" and not 0 <= value <= 100: fail("PERCENT_RANGE", f"{p}.discount.value", "必须在 0–100")
                elif kind in {"amount", "override"} and value < 0: fail("PRICE_NEGATIVE", f"{p}.discount.value", "金额必须 >= 0")
    for a, b in combinations(range(len(campaigns)), 2):
        if a not in windows or b not in windows: continue
        left, right = campaigns[a], campaigns[b]
        if not isinstance(left, dict) or not isinstance(right, dict): continue
        pages = set(left.get("visible_pages", [])) & set(right.get("visible_pages", []))
        ls, rs = set(left.get("scope", [])), set(right.get("scope", []))
        scopes = (ls | rs) if "all" in ls or "all" in rs else (ls & rs)
        if not pages or not scopes or max(windows[a][0], windows[b][0]) > min(windows[a][1], windows[b][1]): continue
        if left.get("stackable") is True and right.get("stackable") is True:
            fail("STACKABLE_WINDOW_OVERLAP", f"campaigns[{a},{b}]", "同一页面重叠活动均 stackable=true")
        discounts = [c.get("discount") for c in (left, right)]
        kinds = {d.get("type") for d in discounts if isinstance(d, dict)}
        if {"override", "percent"}.issubset(kinds) and not all(number(c.get("priority")) for c in (left, right)):
            fail("PRIORITY_RULE_MISSING", f"campaigns[{a},{b}]", "override 与 percent 同时命中时必须各有 priority")
    tier_seen = set()
    member_boundaries = {}
    for i, tier in enumerate(tiers):
        p = f"license-tiers[{i}]"
        if not isinstance(tier, dict): fail("FIELD_TYPE", p, "必须是 object"); continue
        for key in ("id", "name", "summary", "price", "note", "included", "paid_addons", "limits", "mit_disclaimer"):
            if key not in tier: fail("FIELD_REQUIRED", f"{p}.{key}", "必填字段缺失")
        tid = tier.get("id")
        if tid not in TIER_IDS: fail("TIER_ID_UNKNOWN", f"{p}.id", f"未知档位: {tid}")
        elif tid in tier_seen: fail("ID_DUPLICATE", f"{p}.id", f"重复 id: {tid}")
        else: tier_seen.add(tid)
        for key in ("name", "summary", "mit_disclaimer"):
            if not isinstance(tier.get(key), str) or not tier.get(key): fail("FIELD_TYPE", f"{p}.{key}", "必须是非空字符串")
        price = tier.get("price")
        if price is None:
            # 后台 /api/license-tiers 对「企业（>20 人）」返回 price=null（价格待定）。
            # 只允许企业档为 null，其余档缺失价格仍按错误处理，避免用 null 掩盖漏填。
            if tid != "enterprise":
                fail("PRICE_PENDING_INVALID", f"{p}.price", "只有企业档允许 null（价格待定），其余档必须写明确数字")
        elif not number(price): fail("PRICE_TYPE", f"{p}.price", "必须是有限数字或 null（价格待定）")
        elif price < 0: fail("PRICE_NEGATIVE", f"{p}.price", "金额必须 >= 0")
        if tier.get("note") != NOTE: fail("EXAMPLE_NOTE_REQUIRED", f"{p}.note", f"必须标注 {NOTE}")
        for key in ("included", "paid_addons", "limits"):
            if not isinstance(tier.get(key), list) or any(not isinstance(v, str) for v in tier.get(key, [])): fail("FIELD_TYPE", f"{p}.{key}", "必须是字符串数组")
        disclaimer = tier.get("mit_disclaimer", "")
        if "MIT" not in disclaimer or "不是软件本体" not in disclaimer: fail("MIT_DISCLAIMER_REQUIRED", f"{p}.mit_disclaimer", "必须保留 MIT 与“付费不是软件本体”的边界")
        if tid in {"small_organization", "enterprise"}:
            if tier.get("member_boundary_note") != BOUNDARY_NOTE:
                fail("MEMBER_BOUNDARY_NOTE", f"{p}.member_boundary_note", "必须使用自然人成员数及 ≤20/>20 的统一口径")
            boundary = tier.get("member_boundary")
            if not isinstance(boundary, dict):
                fail("MEMBER_BOUNDARY_INVALID", f"{p}.member_boundary", "组织档必须显式填写整数区间")
            else:
                valid = True
                for key in ("min", "max", "min_inclusive", "max_inclusive"):
                    if key not in boundary:
                        rule = "MEMBER_BOUNDARY_GAP" if key == "max" else "MEMBER_BOUNDARY_INVALID"
                        fail(rule, f"{p}.member_boundary.{key}", "边界字段缺失，可能造成漏档")
                        valid = False
                for key in ("min_inclusive", "max_inclusive"):
                    if key in boundary and not isinstance(boundary[key], bool):
                        fail("MEMBER_BOUNDARY_INVALID", f"{p}.member_boundary.{key}", "必须是 boolean"); valid = False
                for key in ("min", "max"):
                    value = boundary.get(key)
                    invalid = not isinstance(value, int) or isinstance(value, bool) or value < 0
                    if key == "max" and value is None: invalid = False
                    if invalid:
                        fail("MEMBER_BOUNDARY_INVALID", f"{p}.member_boundary.{key}", "min 必须是非负整数，max 必须是非负整数或 null"); valid = False
                if valid and boundary["max"] is not None and boundary["max"] < boundary["min"]:
                    fail("MEMBER_BOUNDARY_INVALID", f"{p}.member_boundary", "max 不得小于 min"); valid = False
                if valid: member_boundaries[tid] = boundary
    if set(member_boundaries) == {"small_organization", "enterprise"}:
        small, enterprise = member_boundaries["small_organization"], member_boundaries["enterprise"]
        # 后台按自然人成员数计：小型组织 min_members=1（不存在 0 人组织），企业 min_members=21。
        if small["min"] != 1 or not small["min_inclusive"] or small["max"] is None or enterprise["max"] is not None:
            fail("MEMBER_BOUNDARY_GAP", "license-tiers.member_boundary", "必须从 1 连续覆盖到正无穷")
        else:
            small_upper = small["max"] - (0 if small["max_inclusive"] else 1)
            enterprise_lower = enterprise["min"] + (0 if enterprise["min_inclusive"] else 1)
            if enterprise_lower <= small_upper:
                fail("MEMBER_BOUNDARY_OVERLAP", "license-tiers.member_boundary", "小型组织与企业区间重叠")
            elif enterprise_lower > small_upper + 1:
                fail("MEMBER_BOUNDARY_GAP", "license-tiers.member_boundary", "小型组织与企业区间存在漏档")
    if tier_seen != TIER_IDS: fail("TIER_SET_INVALID", "license-tiers", "必须且只能覆盖五个指定档位")
    return errors


def read_json(path):
    raw = path.read_bytes()
    if raw.startswith(b"\xef\xbb\xbf"): raise ValueError("UTF-8 不得带 BOM")
    text = raw.decode("utf-8")
    return text, json.loads(text)


def read_site_base_url():
    source = SERVER_CONFIG.read_text(encoding="utf-8")
    match = re.search(r'os\.environ\.get\("SITE_BASE_URL",\s*"([^"]*)"\)', source)
    if not match:
        raise ValueError("SITE_BASE_URL_DEFAULT_NOT_FOUND")
    return match.group(1).strip().rstrip("/")


def expected_loader(campaign_text, tier_text, site_base_url):
    return LOADER_PREFIX + json.dumps(site_base_url, ensure_ascii=False) + ",\n  \"campaigns\": " + campaign_text.strip() + ",\n  \"licenseTiers\": " + tier_text.strip() + LOADER_SUFFIX


def run_gate(campaign_path, tier_path, skip_node=False, write_loader=False):
    try:
        campaign_text, campaigns = read_json(campaign_path)
        tier_text, tiers = read_json(tier_path)
        site_base_url = read_site_base_url()
    except (OSError, UnicodeDecodeError, ValueError, json.JSONDecodeError) as exc:
        print(f"[FAIL] CONFIG_READ {exc}"); print("PRICING_GATE FAIL errors=1"); return 1
    errors = validate(campaigns, tiers)
    if errors:
        for rule, path, detail in errors: print(f"[FAIL] {rule} {path}: {detail}")
        print(f"PRICING_GATE FAIL errors={len(errors)}"); return 1
    print(f"WEBSITE_CONFIG_SCHEMA PASS campaigns={len(campaigns)} tiers={len(tiers)}")
    if write_loader:
        payload = expected_loader(campaign_text, tier_text, site_base_url)
        LOADER.write_text(payload, encoding="utf-8", newline="\n")
        print(f"PRICING_LOADER_WRITE PASS bytes={len(payload.encode('utf-8'))}"); return 0
    if campaign_path.resolve() == CAMPAIGNS.resolve() and tier_path.resolve() == TIERS.resolve():
        if not LOADER.is_file() or LOADER.read_text(encoding="utf-8") != expected_loader(campaign_text, tier_text, site_base_url):
            print("[FAIL] LOADER_DRIFT site-config.js 与两份 JSON 不一致"); print("PRICING_GATE FAIL errors=1"); return 1
        print(f"PRICING_LOADER PASS bytes={LOADER.stat().st_size}")
    if not skip_node:
        node = shutil.which("node")
        if not node:
            print("[FAIL] NODE_UNAVAILABLE"); print("PRICING_GATE FAIL errors=1"); return 1
        result = subprocess.run([node, str(NODE_TESTS)], cwd=ROOT, text=True, encoding="utf-8", stdout=subprocess.PIPE, stderr=subprocess.STDOUT, check=False)
        print(result.stdout.rstrip())
        if result.returncode: print(f"PRICING_GATE FAIL node_exit={result.returncode}"); return result.returncode
    print("PRICING_GATE PASS errors=0"); return 0


def run_process(arguments):
    env = os.environ.copy(); env["PYTHONIOENCODING"] = "utf-8"
    result = subprocess.run([sys.executable, str(Path(__file__).resolve()), *arguments], cwd=ROOT, env=env, text=True, encoding="utf-8", stdout=subprocess.PIPE, stderr=subprocess.STDOUT, check=False)
    return result.returncode, result.stdout


def show(label, code, output):
    print(f"{label}_BEGIN\n{output.rstrip()}\n{label}_END exit={code}")


def self_test():
    campaigns = json.loads(CAMPAIGNS.read_text(encoding="utf-8"))
    tiers = json.loads(TIERS.read_text(encoding="utf-8"))
    bad = []
    c = copy.deepcopy(campaigns); c[0]["start"], c[0]["end"] = c[0]["end"], c[0]["start"]; bad.append(("date-reversed", "WINDOW_REVERSED", "campaigns", c))
    t = copy.deepcopy(tiers); t[1]["price"] = -1; bad.append(("negative-price", "PRICE_NEGATIVE", "tiers", t))
    t = copy.deepcopy(tiers); t[0]["price"] = None; bad.append(("null-price-free-tier", "PRICE_PENDING_INVALID", "tiers", t))
    c = copy.deepcopy(campaigns); c[0]["scope"] = ["team"]; bad.append(("unknown-scope", "SCOPE_UNKNOWN", "campaigns", c))
    c = copy.deepcopy(campaigns); c[0]["visible_pages"] = ["/does-not-exist.html"]; bad.append(("missing-visible-page", "VISIBLE_PAGE_MISSING", "campaigns", c))
    c = copy.deepcopy(campaigns); c.append(copy.deepcopy(c[0])); bad.append(("duplicate-id", "ID_DUPLICATE", "campaigns", c))
    c = copy.deepcopy(campaigns); c[0]["start"] = "2026-11-03T00:00:00Z"; bad.append(("wrong-timezone", "TIMEZONE_INVALID", "campaigns", c))
    c = copy.deepcopy(campaigns); second = copy.deepcopy(c[0]); second["id"] = "stack-conflict"; c[0]["stackable"] = second["stackable"] = True; c.append(second); bad.append(("stackable-conflict", "STACKABLE_WINDOW_OVERLAP", "campaigns", c))
    c = copy.deepcopy(campaigns); second = copy.deepcopy(c[0]); second["id"] = "override-no-priority"; second["discount"] = {"type": "override", "value": 1}; c[0].pop("priority", None); second.pop("priority", None); c.append(second); bad.append(("missing-priority", "PRIORITY_RULE_MISSING", "campaigns", c))
    small_index = next(i for i, item in enumerate(tiers) if item.get("id") == "small_organization")
    t = copy.deepcopy(tiers); del t[small_index]["member_boundary"]["max"]; bad.append(("boundary-gap", "MEMBER_BOUNDARY_GAP", "tiers", t))
    before, before_out = run_process([]); show("INJECTION_BEFORE", before, before_out)
    failures = 1 if before else 0; passed = 0
    with tempfile.TemporaryDirectory(prefix="website-config-bad-") as directory:
        for name, rule, kind, payload in bad:
            path = Path(directory) / f"{name}.json"; path.write_text(json.dumps(payload, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
            code, output = run_process([f"--{kind}", str(path), "--skip-node"]); show(f"NEGATIVE_{name}", code, output)
            ok = code == 1 and rule in output; passed += int(ok); failures += int(not ok)
            print(f"NEGATIVE_ASSERT {name} expected_exit=1 actual_exit={code} rule={rule} {'PASS' if ok else 'FAIL'}")
    restored, restored_out = run_process([]); show("INJECTION_RESTORED", restored, restored_out)
    failures += int(restored != 0)
    print(f"NEGATIVE_CASES PASS={passed} FAIL={len(bad)-passed} TOTAL={len(bad)}")
    sequence = before == 0 and restored == 0 and passed == len(bad)
    print(f"INJECTION_SEQUENCE before={before} after=1 restored={restored} {'PASS' if sequence else 'FAIL'}")
    print(f"SELF_TEST {'PASS' if sequence and not failures else 'FAIL'}"); return 0 if sequence and not failures else 1


def main():
    if hasattr(sys.stdout, "reconfigure"): sys.stdout.reconfigure(encoding="utf-8")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--campaigns", type=Path, default=CAMPAIGNS)
    parser.add_argument("--tiers", type=Path, default=TIERS)
    parser.add_argument("--skip-node", action="store_true")
    parser.add_argument("--write-loader", action="store_true")
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    if args.self_test: return self_test()
    return run_gate(args.campaigns, args.tiers, args.skip_node, args.write_loader)

if __name__ == "__main__": raise SystemExit(main())
