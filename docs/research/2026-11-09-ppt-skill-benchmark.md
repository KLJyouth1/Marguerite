# 对标：谁解决「生成」，谁解决「生成后自检」（2026-11-09）

> 只记录**能复核的事实**：仓库、提交号、许可证、它到底做了什么。star 数为当日观测值，会漂移。

## 一、六个参照物

| 项目 | 锚点 | 许可证 | 它解决什么 | 有没有自检 |
|---|---|---|---|---|
| `anthropics/skills` | commit `2c5958e` | 根目录无 LICENSE；`skills/{pptx,docx,xlsx}/LICENSE.txt` 为 **Apache-2.0**，但 frontmatter 写 Proprietary（**冲突**） | 模板版式图 → 结构增删改 → 写内容 → 渲染看图 | **有**，但靠人看渲染图 + `validate.py` 结构校验 |
| `marp-team/marp-cli` | commit `ffc4128` | MIT | Markdown → 幻灯片（Chromium 打印） | 无 |
| `slidevjs/slidev` | commit `437f139` | MIT | Markdown + Vue → 演示站点 | 无 |
| `scanny/python-pptx` | commit `278b47b` | MIT | 写 OOXML（我们已经在用的底座） | 无 |
| `gitbrent/PptxGenJS` | commit `3c9ec1b` | MIT | JS 写 OOXML | 无 |
| `icip-cas/PPTAgent` | commit `9dacac5` | MIT | 大纲 → 幻灯片，用视觉模型打分 | **有**，`visual.py` 用 VLM 判「像不像样」 |

## 二、结论：它们缺的正是我们补的那一段

| 环节 | 生态现状 | Marguerite 本轮 |
|---|---|---|
| 生成 | 成熟且免费（python-pptx / PptxGenJS / Marp / Slidev） | `outline_deck.py`：内容与几何分离，越界在生成时就失败 |
| 结构校验 | anthropics 的 `validate.py` 只查 OOXML 结构合不合法 | `deck_check.py` 静态层：溢出、占位符、上采样、空页、越界 |
| 画面校验 | 人工看图，或 PPTAgent 用 VLM 判「像不像」 | `deck_check.py` 渲染层：WPS 出 PDF，逐 span 与形状框比几何，**可复现、无模型调用** |
| 判定 | 多数项目没有「不通过就不算成功」 | `strict=True` → `DECK_CHECK_FAILED` + 退出码 2 |

**我们缺的从来不是「怎么写出 pptx」**（python-pptx 已经够用），而是**「写完怎么证明它能交付」**：渲染回读 + 几何判定 + 不通过即失败。

## 三、许可证纪律

- 本批 6 个仓库**无 GPL / AGPL**，不存在传染风险。
- `anthropics/skills` 的 LICENSE 与 frontmatter 互相矛盾，按**最严格**处理：只借鉴流程（先看版式 → 再写内容 → 改后必须重新渲染检查），**不复制任何文件**。
- 本轮所有代码为自写，未引入新依赖：沿用仓库已有的 `python-pptx` / `PyMuPDF` / `Pillow` / `pywin32`。
