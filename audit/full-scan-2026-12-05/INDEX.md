# 审计产物索引（2026-12-05）

本目录是只读审计的全部产物。主报告：REPORT.md。

| 文件 | 内容 | 怎么用 |
|---|---|---|
| REPORT.md | 总报告：结论、覆盖、P0/P1、长期运行矩阵、被埋没能力、未覆盖边界、修复路线 | 先读这个 |
| FINDINGS.csv | 251 条结构化发现（area/id/orig_id/severity/category/location/evidence/report） | 表格筛选/排序；orig_id 可回查分报告 |
| findings-final.json | 同上，JSON 结构（含完整 evidence） | 机器处理 |
| findings-lead.md | Lead 独立核查的 L-01..L-17（含全量门禁证据缺口、仓库卫生、部署事实） | 与分报告交叉验证 |
| file-ledger.csv | 14,848 行逐文件台账：path/area/ext/bytes/lines/scope/tracked/empty/flags | 核对「哪些文件被看过/被标记」 |
| machine-pass.jsonl | 每文件机器扫描原始标记（TODO/panic/unwrap/any/U+FFFD 等） | 复核机器结论 |
| reports/ | 12 份分报告（10 个 scope + buried-capability + p0-verification） | 每条发现的完整证据 |
| BRIEF.md | 子审计员共用任务书（硬约束、严重度定义、报告格式） | 复核方法是否一致 |
| scopes/ | 每个审计员的精确文件清单（互不重叠） | 核对覆盖面 |
| worktree.diff | 审计时未提交 diff（4.6 MB，只读导出） | 对照「未提交改动」相关结论 |
| tracked.txt / untracked.txt | git 清单（UTF-8，真实中文路径） | 重建台账 |

## 口径与诚实边界（摘自上报告 §8）

- 机器覆盖：14,848 个 git 可见文件（100%）。
- 人工深/中读：278 deep + 896 medium = 1,174（约 7.9%）；12,959 个 scan-only，607 个二进制/生成物未读。
- 清单外：skills/blender-skills 611 文件（内嵌 clone）、third_party 176,794 文件/13.5 GB、deliverables 5,668 文件/678 MB、node_modules/target/ignored artifacts。
- 未运行任何构建/测试/校验；所有「运行期」结论都标了「待验证」并给了最小验证步骤。
- 审计期间仓库仍在被其他会话写入（12/5 06:09-06:11 仍有新改动），行号可能漂移。

## 复核方式（只读）

1. 任取 FINDINGS.csv 一行，按 location 打开源码核对。
2. 任取 file-ledger.csv 一行，按 scope 找对应 reports/<scope>.md 的覆盖表。
3. 对 P0，先读 reports/p0-verification.md 的 verdict 与最小验证步骤，再决定是否运行复现。
4. 门禁结论请以 REPORT.md §7 与 scripts/verify.sh 的实际调度为准；不要只看历史 verify 日志的 PASS 数。
