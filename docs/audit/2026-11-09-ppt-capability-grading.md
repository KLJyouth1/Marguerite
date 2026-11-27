# PPT / 文档产物能力定级（2026-11-09）

- **口径**：对着 worktree `feat/ppt-skill-package` 的现有代码逐项核查，不按印象打分。
- **路径前缀**：`scripts/` = `pyengine/src/opensquilla/skills/bundled/office-automation/scripts/`。
- **四档定义**：
  - **已有可用** —— 有实现、有调用点、本轮实跑产出过可交付文件；
  - **半程** —— 有实现但只覆盖一部分场景，或缺少判定；
  - **空壳** —— 有函数入口，但只能跑写死的样例；
  - **未建** —— 没有对应实现。

## 一、十项定级

| # | 能力 | 定级 | 证据（file:line） | 缺口 / 说明 |
|---|---|---|---|---|
| 1 | 场景版 pptx 生成 | 已有可用 | `scripts/ppt_quality/academic_deck.py:607`、`product_deck.py:758`、`retro_deck.py:734` | 三套场景文案全部写死，不能换主题 |
| 2 | 原生图表（柱/条/线/饼） | 已有可用 | `scripts/ppt_quality/drawing.py:30`、`drawing.py:116` | 数据标签与整数轴本轮补（`drawing.py:155-164`） |
| 3 | 渲染导出（PDF / 逐页 PNG） | 已有可用 | `scripts/ppt_quality/render.py:21`、`render.py:9` | 依赖本机 WPS 或 Office，缺失即无法取证 |
| 4 | 版式纠正（网格/字体/收缩/对比度/重叠） | 已有可用 | `scripts/ppt_quality/corrections.py:189` | 收缩会写 `meta["overflow_px"]`，但此前无人据此拒绝交付 |
| 5 | 模板与母版继承 | 半程 | `scripts/ppt_provider.py:56-87` | 只填「标题 + 第一个正文占位符」，多占位符版式会漏填 |
| 6 | 字体与字号继承 | 半程 | `scripts/ppt_quality/fonts.py:29-44` | 只认 5 个字体，未知字体**静默回退**微软雅黑 |
| 7 | 图片排版 | 半程 | `scripts/ppt_quality/drawing.py:196-223` | cover/contain 裁剪可用；**没有**分辨率下限判定，放大 12 倍也照排 |
| 8 | 任意主题大纲生成 | 空壳 → **本轮补齐** | 新增 `scripts/ppt_quality/outline_deck.py:1016` | 此前只有第 1 行的三套写死场景 |
| 9 | 独立产物验收（不依赖 manifest） | 未建 → **本轮补齐** | 新增 `scripts/ppt_quality/deck_check.py:551` | 旧审计 `scripts/ppt_quality/audit.py:966` 必须喂生成时的 manifest，外部 pptx 一律测不了 |
| 10 | 文档（docx）版式生成与验收 | 未建 | `scripts/word_provider.py:9/42/58` | 只有 read / fill / replace，没有任何版式或溢出判定 |

**定级分布：已有可用 4 · 半程 3 · 空壳 1 · 未建 2**（与 `outputs/01-研究评审-终端智能体的产物验收.pptx` 第 7 页图表数值一致）。

## 二、本轮补齐的三段（8、9 及 7 的判定）

| 新增 | 文件 | 补的是哪一段 |
|---|---|---|
| 大纲版式引擎 | `scripts/ppt_quality/outline_deck.py` | 10 种版式 × 3 套主题；模型只写内容，坐标与字号由代码算；超限在**生成时**抛 `OUTLINE_TEXT_OVERFLOW` |
| 独立检查器 | `scripts/ppt_quality/deck_check.py` | 任意 pptx 可检：文本溢出、空页、占位符残留、图片上采样、越界、渲染丢字 |
| 请求层入口 | `scripts/ppt_quality/outline_provider.py:35`、`:107` | 生成→纠正→落盘→检查；`strict` 下检查不过即抛 `DECK_CHECK_FAILED` |
| 操作面 | `scripts/office_worker.py:37/46`（`ppt_build` / `ppt_check`） | 网关 / 侧车可调用，不只是本地脚本 |
| 仓库级 CLI | `scripts/ppt_deck.py` | `build` / `check` / `schema`；检查失败退出码 2 |

**用户能感知到什么**：给一份 JSON 大纲和主题名，直接得到能打开、能投影的 pptx；检查不过时命令返回非 0 并列出第几页哪个形状溢出多少像素，而不是「生成了文件」就算完。
**以前为什么没有**：生成侧只有三套写死场景（第 1 项），检查侧唯一的质量闸门绑死 manifest（第 9 项）——两者都只对「自己造的那一份」有效，换个主题或换个人做的文件就失效。

## 三、明确不做的部分

- **docx 版式生成与验收（第 10 项）仍是未建**：本轮不碰，避免把「读改写」包装成「会写文档」。要做需要另一套等价物：版式解析 → 段落/表格几何 → 溢出判定，工作量与 pptx 同量级。
- **字体回退仍是静默的（第 6 项）**：检查器能拦「渲染丢字」，但拦不住「字体被换成了雅黑而你没发现」。补它要先定义「允许的字体清单」，属于产品决策。

## 四、怎么复核

```powershell
python scripts\ppt_deck.py schema
python scripts\ppt_deck.py build --outline outputs\outlines\01-research.json --out outputs\tmp.pptx
python scripts\ppt_deck.py check --pptx outputs\01-研究评审-终端智能体的产物验收.pptx
python -m pytest pyengine\tests\test_skills\test_ppt_deck_gate.py -q
```
