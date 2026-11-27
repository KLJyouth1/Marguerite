"""检查项分档：确定性 vs 启发式。

为什么必须分档：门禁最贵的错误不是漏报，而是**误杀**——把合格产物判死一次，
人就开始无视整份报告。所以只有「纯结构判定、不受意图与阈值影响」的项才允许阻断，
其余一律降级为告警并写进报告。

分档依据不是拍脑袋，是 2026-11-10 的真实存量校准（见 `docs/agents/` 与交付报告）：

- `docs/**/*.md` 431 篇全量：md.placeholder 命中 59 篇（13.7%），抽检 20 条全部是
  正文在**讨论** TODO/占位符，不是真的没写完 → 语义猜测，降级为告警；
- 仓库现存 23 个真实 pptx：pptx.offslide 命中 5 个（21.7%），其中 8/9 处是
  `Oval`/`Shape`/`beam` 这类装饰形状做出血，只有 1 处是文本框真的挂到版心外
  → 出血是设计手法，无法从几何判定意图，降级为告警；
- 仓库现存 35 个真实 html：html.element_offscreen 命中 9 个（25.7%），全部是
  窄视口下表格单元格越界（轮播/抽屉式离屏定位同理）→ 降级为告警。

新增检查项时必须同时把它登记到本表，否则 `tests/unit/test_artifact_acceptance.py`
的分档完备性用例会红。
"""

from __future__ import annotations

TIER_DETERMINISTIC = "deterministic"
TIER_HEURISTIC = "heuristic"

ADVISORY_NOTE = "该项为启发式检查，只进 findings，不改变 passed"

#: 25 条检查项的档位。键必须与各检查器的 CHECK 列表一一对应。
CHECK_TIERS: dict[str, str] = {
    # ---- Markdown ----
    # 标题层级、空章节、表格列数、链接/锚点/图片是否存在：全部是文件内结构事实，
    # 没有阈值也没有估算，命中即真。
    "md.heading_skip": TIER_DETERMINISTIC,
    "md.empty_section": TIER_DETERMINISTIC,
    "md.table_column_mismatch": TIER_DETERMINISTIC,
    "md.dead_link": TIER_DETERMINISTIC,
    "md.dead_anchor": TIER_DETERMINISTIC,
    "md.image_missing": TIER_DETERMINISTIC,
    # 「TODO 是不是没写完」是语义判断：真实 docs 里 13.7% 命中几乎全是正文在讨论它。
    "md.placeholder": TIER_HEURISTIC,
    # ---- PPTX ----
    # 能不能打开、有没有空白页、图片能不能解析：文件事实。
    "pptx.readable": TIER_DETERMINISTIC,
    "pptx.empty_slide": TIER_DETERMINISTIC,
    "pptx.broken_image": TIER_DETERMINISTIC,
    # 字形宽度估算（CJK 1.0em / ASCII 0.52em）+ 缺省 18pt 兜底：估算必然带误差。
    "pptx.text_overflow": TIER_HEURISTIC,
    # 96 DPI 假设 + 1.25x 放大阈值：阈值越界不等于肉眼可见的糊。
    "pptx.image_low_res": TIER_HEURISTIC,
    # 越界几何是确定的，但「装饰形状做出血」与「元素放错位置」无法从几何区分。
    "pptx.offslide": TIER_HEURISTIC,
    # 占位符词元（TODO/点击添加）是语义判断，与 md.placeholder 同源。
    "pptx.placeholder_copy": TIER_HEURISTIC,
    # 空占位符在放映态不渲染，只是编辑态提示；是否算缺陷取决于版式意图。
    "pptx.empty_placeholder": TIER_HEURISTIC,
    # ---- HTML ----
    # 页面级横向滚动：scrollWidth > clientWidth 是浏览器直接给的数字，不看意图。
    "html.horizontal_overflow": TIER_DETERMINISTIC,
    # 资源 404/加载失败：修掉 file:// 与离线外链之后，剩下来的都是真失效。
    "html.resource_error": TIER_DETERMINISTIC,
    # 图片已 complete 但 naturalWidth=0：真破图（未加载完的另算 notChecked）。
    "html.image_zero_size": TIER_DETERMINISTIC,
    # alt 属性在不在：纯属性存在性。
    "html.image_missing_alt": TIER_DETERMINISTIC,
    # 页面真的抛了异常（已排除离线外链与 file:// CORS 噪声）。
    "html.console_error": TIER_DETERMINISTIC,
    # 轮播、抽屉、装饰层故意放到视口外，1px 容差几何分不清「故意」与「放错」。
    "html.element_offscreen": TIER_HEURISTIC,
    # 1px 容差 + 「有意省略」需要人工判定（sr-only 已在探针里排除）。
    "html.text_clipped": TIER_HEURISTIC,
    # href="#" 在原型/演示页是常规写法，真实存量 6/35 命中全部是原型导航。
    "html.empty_anchor": TIER_HEURISTIC,
    # 占位文案是语义判断。
    "html.placeholder_copy": TIER_HEURISTIC,
    # 首屏面积/字符数阈值（12 字符、h1-h3、图片有效）。
    "html.first_screen_empty": TIER_HEURISTIC,
}

#: 11 条启发式的降级理由（报告与面板直接引用，避免两处各写一套说法）。
HEURISTIC_REASONS: dict[str, str] = {
    "md.placeholder": "占位符词元是语义判断：真实 docs 抽检 20 条全部是正文在讨论 TODO",
    "pptx.text_overflow": "字形宽度估算（CJK 1.0em / ASCII 0.52em + 缺省 18pt），存在估算误差",
    "pptx.image_low_res": "96 DPI 假设 + 1.25x 放大阈值，越界不等于肉眼可见的糊",
    "pptx.offslide": "几何确定但意图未知：装饰形状出血与元素放错无法区分（真实存量 8/9 处是出血）",
    "pptx.placeholder_copy": "占位符词元是语义判断，与 md.placeholder 同源",
    "pptx.empty_placeholder": "空占位符放映态不渲染，是否算缺陷取决于版式意图",
    "html.element_offscreen": "轮播/抽屉/装饰层会故意放到视口外，1px 容差几何分不清故意与放错",
    "html.text_clipped": "1px 容差 + 「有意省略」需人工判定（sr-only 已在探针里排除）",
    "html.empty_anchor": "href=\"#\" 在原型页是常规写法（真实存量 6/35 命中全是原型导航）",
    "html.placeholder_copy": "占位文案是语义判断",
    "html.first_screen_empty": "首屏面积/字符数阈值（12 字符、h1-h3、有效图片）",
}


def tier_of(code: str) -> str:
    """未登记的检查项按确定性处理：宁可多拦一次，也不让新项静默放行。"""
    return CHECK_TIERS.get(code, TIER_DETERMINISTIC)


def is_blocking(code: str) -> bool:
    return tier_of(code) == TIER_DETERMINISTIC


def heuristic_reason(code: str) -> str:
    return HEURISTIC_REASONS.get(code, "")


__all__ = [
    "ADVISORY_NOTE",
    "CHECK_TIERS",
    "HEURISTIC_REASONS",
    "TIER_DETERMINISTIC",
    "TIER_HEURISTIC",
    "heuristic_reason",
    "is_blocking",
    "tier_of",
]
