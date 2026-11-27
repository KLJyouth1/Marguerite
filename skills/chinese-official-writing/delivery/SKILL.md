---
name: gongwen-delivery
description: 公文定稿自检：清占位符、查落款与日期、跑 prose_lint.py 脚本做表达与格式风险扫描（只提示不改写），按清单逐项确认后再交付。用于任何公文/正式材料的最终交付前。
version: 1.3.2
author: gongyu0918-debug（上游）/ 玛格丽特适配
intent:
  - 公文定稿
  - 交付自检
  - 占位符
  - prose lint
allowed-tools: [read_file, write_file, shell_exec]
---

# 定稿自检

## 一、占位符必须清零（正文里一个都不能留）

`〔签发日期〕`、`〔会议时间〕`、`〔待补充〕`、`[具体项目名称]`、`XXXX万元`、`X项`、`YYYY年MM月DD日`、`（签发日期）`。

处理方式：**移到正文外**，用一句话列"以下信息需你补充：……"；不要用当前日期去顶替会议时间、实施期限、政策依据或业务数据。

## 二、跑一遍 lint（可选，但建议）

脚本随技能发布于 `scripts/prose_lint.py`，**只提示风险、不自动改写**，纯 Python 标准库，不联网。

```bash
python "D:\Downloads\Marguerite\skills\chinese-official-writing\scripts\prose_lint.py" <草稿路径>
# 需要更全的检查（标点/数字/列表符/Emoji/重复事项）：
python "...\prose_lint.py" <草稿路径> --format --structure
# 机器可读，供你自己汇总：
python "...\prose_lint.py" <草稿路径> --json
# 有风险就以退出码 1 结束（适合放进流水线）：
python "...\prose_lint.py" <草稿路径> --strict
```

- 支持 `.txt` / `.md` / `.docx`；`-` 表示从 stdin 读。
- Windows 上若 `python` 不可用，用 `py -3`（同样参数）。
- 脚本报的是"风险位置"，不是判决：引用原文、法律条款、真实方案对比可以保留。

## 三、交付前清单（逐项打勾）

1. 文种与正文功能一致；请示一文一事且有请批语；报告无请批事项。
2. 办理要素齐：主体、对象、事项、依据、时限、责任、附件、反馈渠道。
3. 无编造：政策依据、文号、数字、日期、联系人、会议结论、审批意见都有来源或已标性质。
4. 无占位符、无 Markdown 痕迹、无 Emoji、无半角标点混用。
5. 落款、成文日期、附件说明齐全且顺序正确。
6. 自称与称谓全文一致；行文关系语气无越位。
7. 已声明抽样/缺失/边界；未把测算写成实测。
8. 审稿意见类交付：按"位置 → 风险 → 修改方向"给，未擅自重写。

## 四、更细的规则

`references/review-checklist.md`（复核清单逐项）、`references/final-review-layers.md`（总审层级）、`references/workflow.md`（完整工作流与交付形态）。
