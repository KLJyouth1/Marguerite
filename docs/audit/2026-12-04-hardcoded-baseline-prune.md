# 硬编码基线修剪（2026-12-04）

## 背景

`scripts/check-hardcoded-values.py` 报「基线失效」：基线里登记的字面量在当前工作树已无命中。
按「只许减少」的方向，用 `--prune-stale` 释放，并逐条补 `change_log` 审计。

## 逐条核验

释放判据由门禁自身的命中检测给出（`released` = 基线键 − 实际命中键）。本次共释放 22 条。

### 官网下载入口迁移（7 条）

| 文件 | 字面量 |
|---|---|
| `website/changelog.html` | `https://github.com/KLJyouth1/Marguerite-Releases/releases` |
| `website/changelog.html` | `.../releases/latest/download/MargueriteDownloader.exe` |
| `website/download.html` | `github.com/KLJyouth1/Marguerite-Releases` |
| `website/download.html` | `https://github.com/KLJyouth1/Marguerite-Releases/releases/latest` |
| `website/download.html` | `.../releases/latest/download/MargueriteDownloader.exe` |
| `website/index.html` | `https://github.com/KLJyouth1/Marguerite-Releases/releases/latest` |
| `website/index.html` | `.../releases/latest/download/MargueriteDownloader.exe` |

官网下载入口已迁移到自建下载目录，这 7 个地址在文件内 0 命中。
`website/omnipilot.html` 里同仓库的模型下载链接仍存在，**不在**释放范围内。

### 官网首页竞品链接（3 条）

| 文件 | 字面量 |
|---|---|
| `website/index.html` | `https://cursor.com/` |
| `website/index.html` | `https://github.com/anthropics/claude-code` |
| `website/index.html` | `https://github.com/getcursor/cursor` |

这 3 条是在官网首页改版过程中失去命中的。**若后续改版重新引用它们，需要重新登记基线**——
本次释放只反映当前工作树状态，不代表这些地址永久不可用。

### webui 动效时长令牌化（12 条）

| 文件 | 字面量 |
|---|---|
| `webui/src/components/marguerite/CodingWorkspace.vue` | `2.4s` |
| `webui/src/components/marguerite/DollCompanion.vue` | `0.7s` / `0.9s` / `1.2s` / `1.8s` / `2.2s` / `2.4s` / `2.8s` / `3.2s` / `4.8s` |
| `webui/src/components/marguerite/ModesView.vue` | `2.4s` |
| `webui/src/components/marguerite/VideoCanvas.vue` | `2.4s` |

这些动效时长已改为引用 `--dur-ambient-*` 令牌，文件内不再有对应字面量。

## 边界

- 本次首次提交只释放「当前无命中」的条目；后续批次见下节。
- 释放以门禁的命中检测为准，不等于这些字面量在任何环境下都不会再出现。
- 官网下载目录的真实可达性由 `scripts/check-website-links.py` 与线上核验负责，不在本文件范围内。

## 到期续期（2026-12-04）

基线中 844 条 `since=2026-11-04` / `expires=2026-12-04` 的条目到期。它们在当前工作树
**仍有真实命中**（门禁命中检测确认），不是失效条目，因此不能释放。按基线策略允许的
唯一一次续期处理：`expires` 推后 30 天、`renew_count` 0→1、填写 `renewed_reason`，
并逐条写 `change_log`（action=`renew`）。

**边界**：续期不是迁移完成。这 844 条在续期到期后 `renew_count>1`，按门禁规则不能再次
续期，必须迁移到常量/配置或从代码中删除；本文件不声称它们已经治理。

## 新增登记（2026-12-04）

同日工作树中官网改版、移动端与核心改动引入的新字面量，经门禁实测为 29 个唯一
`(file, line_pattern)` 键（33 条命中行，部分键在多行重复）。逐条以 `add` 登记并写
`change_log`；`baseline_cap` 随条目数等量调整并填写 `raised_by` / `raised_reason`。

**边界**：登记只代表「该字面量已被审计纳入棘轮」，不代表它应当长期保留；新代码应优先
使用常量、配置或设计令牌。登记范围仅限 `core/src`、`webui/src`、`server`、`website`
四个既有作用域，不含 `mobile/android`（该作用域由 `check-mobile-tokens.py` 单独负责）。

## 失效条目修剪（2026-12-04 晚）

`core/src/gateway/prompt_experiment.rs` 的上限 `100` 已迁移为 `MAX_GRAY_PCT` /
`MAX_ANOMALY_N` 命名常量，按 `prune` 移除对应挂账。`blender.rs` 的退出码 `0` 曾在一次
中间扫描中消失、随后重新出现，最终保留原基线，没有修剪。
同日曾为 `server/app/stock_research/tencent.py` 的完整 URL 登记 `add`，但随后确认该 URL
已集中为大写 `DAILY_ENDPOINT` 常量、扫描器不再报告，因此撤销了这次尚未进入 HEAD 的新增
登记及其 `change_log`，没有把失效条目留在基线里。

**边界**：本次只修剪已迁移为常量的 `100` 并撤销一条误增记录，没有修改扫描器、豁免规则或其他基线项；
腾讯公开行情的使用许可与 SLA 仍需运营核实，不代表数据源已获授权。
