# 许可与分发边界

## 上游

- 技能：`chinese-official-writing` v1.3.2
- 上游仓库：https://github.com/gongyu0918-debug/chinese-official-writing-skill
- 来源：SCNet 技能市场 `yiziqinx/chinese-official-writing` 的已安装资源（见 `SOURCE.md`）
- 许可声明：**MIT-0**（上游 `SKILL.md` frontmatter `license: MIT-0`；`SOURCE.md` 与 `skill-card.md` 重复声明）

## 本目录的性质

- 主 `SKILL.md` 与 5 个子技能（`drafting/`、`review/`、`format/`、`compute/`、`delivery/`）是按语义**重新组织**的版本：路由与硬边界留在主技能，细则下沉到子技能，原文规则不变。
- `references/`、`scripts/prose_lint.py`、`SOURCE.md` 为上游原样复制，未改动内容。

## 分发结论

- **可分发**：上游声明 MIT-0（无署名义务、允许商用与修改）。
- **但上游未随包提供 LICENSE 正文**。正式随包分发前应补 MIT-0 全文（SPDX 标识：`MIT-0`，文本见 https://spdx.org/licenses/MIT-0.html），并在随包文档中保留本文件与 `SOURCE.md`。
- 若上游后续改许可或该声明被撤回，以更新后的上游许可为准，本目录需重新评估。
