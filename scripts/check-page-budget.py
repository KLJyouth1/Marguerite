#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
# =============================================================================
# check-page-budget.py — 页面 / 路由预算守卫
# -----------------------------------------------------------------------------
# 目的：把「能力进能力包，不要新增页面」变成可执行判据。
#
# 统计：
#   · webui/src/views/*.vue 的视图数
#   · webui/src/router/{shared,desktop,web}Routes.ts 里 path: '...' 的路由注册数
#
# 基线锁在 scripts/page-budget.json：
#   · views.max / routes.max 是当前真实值，只许不增（actual > max → FAIL）
#   · views.baseline / routes.baseline 是当前名字清单；任何新名字都必须进
#     views.approved / routes.approved，并写非空理由，否则 FAIL。
#     这一条比 max 更严格：删掉一个旧页面再塞一个新页面，数量不变也会被抓住。
#
# 已知边界：
#   · 只统计静态 `path: '...'` 字面量；动态拼接的路由不在此判据内（本仓当前为 0）。
#   · views/*.vue 只算视图文件；features/ 下的非 views 组件不计入页面预算。
#   · 不做 UI 语义判断：一个已有页面被改成「两个能力塞进同一文件」不会被发现。
#
# 用法：
#   python scripts/check-page-budget.py
#   python scripts/check-page-budget.py --print-baseline
#   python scripts/check-page-budget.py --self-check
# =============================================================================
import argparse
import json
import re
import shutil
import sys
import tempfile
from pathlib import Path

sys.stdout.reconfigure(encoding="utf-8")
sys.stderr.reconfigure(encoding="utf-8")

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
BUDGET_PATH = HERE / "page-budget.json"
VIEW_DIR = "webui/src/views"
ROUTER_FILES = [
    "webui/src/router/sharedRoutes.ts",
    "webui/src/router/desktopRoutes.ts",
    "webui/src/router/webRoutes.ts",
]
ROUTE_RE = re.compile(r"\bpath:\s*(?:'([^']+)'|\"([^\"]+)\")")


def scan(root: Path):
    views_dir = root / VIEW_DIR
    if not views_dir.is_dir():
        raise SystemExit(f"[FAIL] 视图目录不存在: {views_dir}")
    views = sorted(p.name for p in views_dir.glob("*.vue") if p.is_file())

    routes = []
    for rel in ROUTER_FILES:
        p = root / rel
        if not p.is_file():
            raise SystemExit(f"[FAIL] 路由文件不存在: {p}")
        text = p.read_text(encoding="utf-8", errors="replace")
        for m in ROUTE_RE.finditer(text):
            routes.append(m.group(1) or m.group(2))
    return views, sorted(routes)


def load_budget(path: Path):
    if not path.is_file():
        raise SystemExit(f"[FAIL] 基线文件不存在: {path}")
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except json.JSONDecodeError as e:
        raise SystemExit(f"[FAIL] 基线 JSON 无法解析: {e}")
    for section in ("views", "routes"):
        if section not in data or not isinstance(data[section], dict):
            raise SystemExit(f"[FAIL] 基线缺少 {section} 段")
        sec = data[section]
        if not isinstance(sec.get("max"), int) or sec["max"] < 0:
            raise SystemExit(f"[FAIL] 基线 {section}.max 不是非负整数")
        for key in ("baseline", "approved"):
            if key not in sec:
                raise SystemExit(f"[FAIL] 基线 {section}.{key} 缺失")
        if not isinstance(sec.get("approved"), dict):
            raise SystemExit(f"[FAIL] 基线 {section}.approved 必须是对象")
    return data


def approved_names(section):
    """只返回理由非空的登记；空理由视为未登记（防止占位放行）。"""
    out = {}
    for name, reason in section.get("approved", {}).items():
        if isinstance(reason, str) and reason.strip():
            out[name] = reason.strip()
    return out


def evaluate(root: Path, budget_path: Path):
    views, routes = scan(root)
    budget = load_budget(budget_path)

    problems = []
    infos = []

    for label, actual, section in (
        ("视图", views, budget["views"]),
        ("路由", routes, budget["routes"]),
    ):
        max_allowed = section["max"]
        baseline = set(section.get("baseline", []))
        approved = approved_names(section)
        # 上限本身只许不增；经批准的例外按「批准一条、允许一条」计入有效上限。
        effective_max = max_allowed + len(approved)

        if len(actual) > effective_max:
            problems.append(
                f"{label}数 {len(actual)} 超过有效上限 {effective_max}"
                f"（基线 {max_allowed} + 已批准 {len(approved)}；只许经批准例外）"
            )
        if len(actual) < max_allowed:
            infos.append(f"{label}数 {len(actual)} 低于上限 {max_allowed}，可收紧 page-budget.json")

        for name in actual:
            if name in baseline or name in approved:
                continue
            problems.append(f"新增{label} {name!r} 未在 page-budget.json 的 {label}.approved 登记理由")
        for name, reason in section.get("approved", {}).items():
            if not approved.get(name):
                problems.append(f"{label} {name!r} 的 approved 条目不生效：reason 必须非空（当前 {reason!r}）")
        for name in baseline:
            if name not in actual:
                infos.append(f"{label} {name!r} 已不存在，可从 baseline 移除（只许变好）")
    return views, routes, problems, infos


def print_baseline():
    views, routes = scan(ROOT)
    data = {
        "_note": "当前真实值基线：max 与 baseline 只许变好。新增视图/路由必须在 approved 登记非空理由。",
        "views": {"max": len(views), "baseline": views, "approved": {}},
        "routes": {"max": len(routes), "baseline": routes, "approved": {}},
    }
    print(json.dumps(data, ensure_ascii=False, indent=2))


def run_check():
    try:
        views, routes, problems, infos = evaluate(ROOT, BUDGET_PATH)
    except SystemExit:
        print("SCANNED=0")
        raise
    scanned = len(views) + len(routes)
    print(f"SCANNED={scanned}")
    if scanned == 0:
        print("[FAIL] 扫描面为 0：没有枚举到任何视图或路由条目", file=sys.stderr)
        return 1
    budget = load_budget(BUDGET_PATH)
    va = len(approved_names(budget["views"]))
    ra = len(approved_names(budget["routes"]))
    print(
        f"[scan] views={len(views)}/{budget['views']['max']}"
        f"(+{va} approved) routes={len(routes)}/{budget['routes']['max']}(+{ra} approved)"
    )
    for info in infos:
        print(f"[INFO] {info}")
    if problems:
        for p in problems:
            print(f"[FAIL] {p}")
        print(f"[FAIL] 页面/路由预算守卫发现 {len(problems)} 处越界")
        return 1
    print("[PASS] 页面与路由未超预算，也没有未登记的新增")
    return 0


def write_fixture(root: Path, views, routes, budget):
    vdir = root / VIEW_DIR
    vdir.mkdir(parents=True, exist_ok=True)
    for v in views:
        (vdir / v).write_text("<template><div /></template>\n", encoding="utf-8")
    rdir = root / "webui/src/router"
    rdir.mkdir(parents=True, exist_ok=True)
    body = "import type { RouteRecordRaw } from 'vue-router'\n\nexport const routes: RouteRecordRaw[] = [\n"
    for r in routes:
        name = r["name"] if isinstance(r, dict) else r
        view = r["view"] if isinstance(r, dict) else "ChatView"
        body += f"  {{ path: '{name}', component: () => import('@/views/{view}.vue') }},\n"
    body += "]\n"
    (rdir / "sharedRoutes.ts").write_text(body, encoding="utf-8")
    (rdir / "desktopRoutes.ts").write_text("export const desktopRoutes = []\n", encoding="utf-8")
    (rdir / "webRoutes.ts").write_text("export const webRoutes = []\n", encoding="utf-8")
    bpath = root / "scripts/page-budget.json"
    bpath.parent.mkdir(parents=True, exist_ok=True)
    bpath.write_text(json.dumps(budget, ensure_ascii=False, indent=2), encoding="utf-8")
    return bpath


def self_check():
    tmp = Path(tempfile.mkdtemp(prefix="marguerite-page-budget-"))
    try:
        base_views = ["ChatView.vue"]
        base_routes = [{"name": "/chat", "view": "ChatView"}]
        baseline = {
            "views": {"max": 1, "baseline": base_views, "approved": {}},
            "routes": {"max": 1, "baseline": ["/chat"], "approved": {}},
        }

        cases = []

        def scenario(name, views, routes, budget, want_fail):
            root = tmp / name
            root.mkdir()
            bpath = write_fixture(root, views, routes, budget)
            _, _, problems, _ = evaluate(root, bpath)
            actual_fail = bool(problems)
            cases.append((name, actual_fail, want_fail, problems))

        scenario("baseline-unchanged", base_views, base_routes, baseline, False)
        scenario("new-view", base_views + ["FakeView.vue"], base_routes, baseline, True)
        scenario("new-route", base_views, base_routes + [{"name": "/fake", "view": "ChatView"}], baseline, True)
        scenario(
            "new-view-approved",
            base_views + ["FakeView.vue"],
            base_routes,
            {
                "views": {"max": 1, "baseline": base_views, "approved": {"FakeView.vue": "能力包需要独立页面（已评审）"}},
                "routes": {"max": 1, "baseline": ["/chat"], "approved": {}},
            },
            False,
        )
        scenario(
            "approved-without-reason",
            base_views + ["FakeView.vue"],
            base_routes,
            {
                "views": {"max": 1, "baseline": base_views, "approved": {"FakeView.vue": ""}},
                "routes": {"max": 1, "baseline": ["/chat"], "approved": {}},
            },
            True,
        )
        scenario(
            "swap-old-for-new",
            ["FakeView.vue"],
            base_routes,
            baseline,
            True,
        )

        bad = 0
        for name, actual_fail, want_fail, problems in cases:
            ok = actual_fail == want_fail
            bad += 0 if ok else 1
            detail = f" ({len(problems)} 处)" if problems else ""
            print(
                f"[SELF-CHECK] {'PASS' if ok else 'FAIL'} {name}: "
                f"simulated_exit={1 if actual_fail else 0} (expected {1 if want_fail else 0}){detail}"
            )
        if bad:
            print(f"[FAIL] 页面预算守卫自检失败：{bad}/{len(cases)} 个样例不符合预期")
            return 1
        print(f"[PASS] 页面预算守卫自检 {len(cases)}/{len(cases)}：新增视图/路由与空理由登记均被拦，合规样例放行")
        return 0
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


def main():
    ap = argparse.ArgumentParser(description="页面/路由预算守卫")
    ap.add_argument("--print-baseline", action="store_true", help="打印当前真实值基线 JSON")
    ap.add_argument("--self-check", action="store_true", help="用临时样例证明守卫会 FAIL")
    args = ap.parse_args()
    if args.self_check:
        return self_check()
    if args.print_baseline:
        print_baseline()
        return 0
    return run_check()


if __name__ == "__main__":
    raise SystemExit(main())
