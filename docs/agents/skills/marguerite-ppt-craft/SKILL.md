---
name: "marguerite-ppt-craft"
description: "Marguerite 的 PPT 交付技能：把主题写成 JSON 大纲，编译成 pptx，再渲染回读做机器判定；不通过不返回成功。当用户要求做 PPT / 演示文稿 / 汇报材料 / 路演稿 / 复盘稿 / 培训课件 / slides / deck / presentation，或要求把 Markdown、笔记、报告转成可交付 pptx，或要检查既有 pptx 是否有文字溢出、空页、占位符残留、图片糊掉时调用。触发词：做一份PPT、生成演示文稿、做个汇报、路演稿、复盘PPT、把这份文档转成PPT、检查这个pptx、PPT排版、deck。不适用于：纯 Markdown 写作、docx 正文、静态网页报告。"
---

# Marguerite PPT 交付技能

> 北极星：**交付物是 `.pptx`，不是一段 Markdown；判定来自检查器，不来自自我感觉。**

## 30 秒流程

1. **先定主题与页序**：`research`（评审/研究）/ `pitch`（发布/路演）/ `retro`（复盘）。
2. **写 JSON 大纲**（不是 Markdown）：3–24 页，首页 `cover`，末页 `closing` 或 `quote`。
3. **一条命令编译 + 自检**：
   ```powershell
   python scripts\ppt_deck.py build --outline <大纲.json> --out <产物.pptx>
   ```
   退出码 `0` 才算交付；`2` = 检查未通过（`DECK_CHECK_FAILED`），按报错修内容。
4. **只检查别人的文件**：`python scripts\ppt_deck.py check --pptx <文件.pptx> [--out-dir <目录>]`。
5. **先查能力再动笔**：`python scripts\ppt_deck.py schema` 打印支持的版式与字数上限。

## 版式选择（照这个选，别自创）

| 想说的事 | 用哪种页 | 关键约束 |
|---|---|---|
| 立结论 / 开场 | `cover` | 标题 ≤40 字 |
| 讲清结构 | `agenda` | 2–6 条 |
| 换章 | `section` | `number` + `title` + `lead` |
| 三个并列观点 | `bullets` | 2–6 条，每条 ≤80 字 |
| 三个能力/步骤 | `cards` | 2–4 张，`title` ≤16、`body` ≤110 |
| 有数字要对比 | `data` | 2–8 类，1–3 组，`insights` 2–3 条 |
| 方案 A vs 方案 B | `comparison` | 每侧 2–4 条，每条 ≤60 字 |
| 逐项对账 | `table` | 2–6 列、2–8 行，单元格 ≤22 字 |
| 一句重话 | `quote` | ≤120 字，可省标题 |
| 收尾 | `closing` | 标题 + 一句副标题 |

## 三条硬规则

1. **超限就在生成时失败**：`OUTLINE_TEXT_OVERFLOW` 出现时，拆页或删字，**不要**调小 `min_font_size` 硬塞。
2. **不通过不交付**：`strict` 模式下检查未过会抛 `DECK_CHECK_FAILED`，此时产物**不存在**（临时文件已删除），不要去找文件。
3. **渲染依赖要如实说**：机器上没 WPS/Office 时用 `--no-render`，只跑静态层，并在交付说明里写明「未做渲染级取证」。

## 完成判据（缺一不算）

- 命令退出码 `0`，且 `check.json` 里 `summary.passed == true`、`issue_count == 0`；
- `outputs/<名字>_qa/render/slide-NN.png` 存在（渲染级取证）；
- 交付说明写清：页数、主题、文件字节数与 sha256、以及**未覆盖项**。

## 反例与清单

- 反例（10 条，含「Markdown 当交付」「改小字号硬塞」「只看文件能不能打开」）：见 [anti-patterns.md](anti-patterns.md)。
- 交付前逐项打勾：见 [checklist.md](checklist.md)。

## 选中验证（怎么确认技能真的生效）

| 你说 | 技能生效时应发生 |
|---|---|
| 「帮我做一份关于 X 的 PPT」 | 先产出 `outlines/xxx.json`，再跑 `ppt_deck.py build`，最后给出 `check.json` 摘要 |
| 「这份 pptx 能交付吗」 | 跑 `ppt_deck.py check`，按问题类型与页号回答，而不是「我看了下没问题」 |
| 「字太多了塞不下」 | 拆页或删字后重跑 build，而不是改小字号 |

若上述行为没发生（例如直接回了一段 Markdown），说明本技能未被加载：退化路径是手工执行上面第 3 步的命令。
安装与两处同步见 [README.md](README.md)。
