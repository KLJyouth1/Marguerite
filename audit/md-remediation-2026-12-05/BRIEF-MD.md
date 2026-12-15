# MD 修复任务简报（2026-12-05）

## 目标
核对并修复指定目录下的 Markdown 文件；修完后对同一 scope 复查，给出可核查的关闭结论。
范围见 audit/md-remediation-2026-12-05/scopes/<你的 scope>.txt。

## 硬约束
1. 只改 .md 文件；禁止改代码/配置/脚本/测试，禁止 git checkout/restore/stash/clean。
2. 不重写历史证据：docs/audit、docs/archive、docs/design/harnessmm、.trae/.workbuddy 的会话记忆与 plans 属于「历史记录」，
   其中的本机绝对路径（D:\ / E:\）、file:/// 链接、已删除文件的引用是当时的证据，**不要为了让扫描归零而篡改**。
   历史类文件的处置 = 保留 + 在报告里列出「豁免理由与数量」。
3. 面向当前读者的文档（docs/agents、docs/prd、docs/plans、docs/design 根目录、docs/*.md 指南、docs/architecture 等）
   才做实际修复：失效相对链接、file:// 本机链接、仓库根路径硬编码、明显路径拼写错误。
4. 不改变事实与数字；不把「未实现/待验证」改写成「已完成」；不删除别人的结论，除非它明显是死链占位。
5. 修复后必须用同一 scope 复跑扫描，给出 before/after 数字；如果仍有 issue，逐条解释是「历史豁免」还是「未修完」。

## 工具
只读扫描器：`node audit/md-remediation-2026-12-05/scan-md.mjs audit/md-remediation-2026-12-05/scopes/<scope>.txt`
输出：files / broken / fileUrls / absPaths / markers。可加 `--json <out>` 落盘。
修复判定：
- broken=0（当前文档）或 broken 仅剩「历史豁免且已列清单」（历史文档）；
- fileUrls=0（当前文档）；历史文档允许保留并计数；
- absPaths 中**仓库根路径**（D:\Downloads\Marguerite）在当前文档应改为相对路径；外部证据路径（E:\temp 等）在历史文档保留。
- markers 只做统计，不强制清零（很多「未实现」是诚实状态说明）。

## 交付
报告写到 audit/md-remediation-2026-12-05/reports/<name>.md，含：
1. scope 文件数、分类（current/historical）；
2. before/after 扫描数字；
3. 修复清单（文件:行 → 改了什么）；
4. 历史豁免清单（数量 + 代表例 + 理由）；
5. 未修完项（如有）与风险；
6. 复查命令与输出摘要。
最后回复 ≤25 行摘要。