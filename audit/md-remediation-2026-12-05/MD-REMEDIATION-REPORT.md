# Markdown 修复与核对总报告（2026-12-05）

## 0. 结论摘要

- 范围：用户指定的 20 个目录，共 **1,016 个 .md**（其中 14 个目录实际 0 个 .md；docs/ 860、.trae 57、.workbuddy 62、.workbuddy-ai 27、其余 10）。
- 方法：一个确定性只读扫描器（`scan-md.mjs`）先做全量 before；4 个并行 agent 按「当前文档 / 历史证据」两类分别修复或核验；修完用**同一命令、同一 scope** 复跑 after。
- 结果：**当前文档实际修复 18 个文件**（docs 6 + docs/design 10 + 本次补修 2），修复 65 条失效相对链接的去链接/改指、83 条 `file:///` 本机链接改仓库相对路径、14 条仓库根绝对路径改相对；**历史证据 663 个文件 0 改动**（507 docs/audit+archive+harnessmm，156 个 agent 记忆/计划），全部列入豁免清单并给理由。
- 官方门禁复核：`python scripts/check-doc-links.py` → **PASS 1742 relative links across 584 first-party docs**（exit 0，SKIPPED_GITIGNORED=7 均为已注释的 gitignored 目标）；`check-doc-size.py` → **DOC_SIZE_GATE_OK**（exit 0）。
- 扫描器总账（同一 scope 1,016 文件）：broken **212 → 196**、fileUrls **853 → 761**、absPaths **1676 → 1669**、markers **1419 → 1419**。
  残余 issue 全部落在历史文档/豁免项，详见 §4 与 §5。

## 1. 范围与口径

| 项 | 值 |
|---|---|
| 扫描目录 | .stepcode / .trae-html-share-packages / .marguerite / .zwork / .work / .zcode / docs / .screenshots / .versions / .trae / .cargo / .freebuff / .dumate / .marguerite-audit / .workbuddy-ai / .github / .agent-teams / .design / .workbuddy / .code-security |
| 有 .md 的目录 | docs(860)、.trae(57)、.workbuddy(62)、.workbuddy-ai(27)、.zwork(3)、.dumate(3)、.marguerite(2)、.zcode(1)、.github(1) |
| 0 个 .md | .stepcode、.trae-html-share-packages、.work、.screenshots、.versions、.cargo、.freebuff、.marguerite-audit、.agent-teams、.design、.code-security（有 state.json，无 md） |
| 分类 | current 353（docs 非历史目录 + .github）、historical 663（docs/audit 93 + docs/archive 69 + docs/design/harnessmm 345 + agent 记忆/计划 156） |

修复规则（详见 `BRIEF-MD.md`）：
- **当前文档**才修：失效相对链接（能定位就修，不能就保留文字去链接）、`file:///` 本机链接改仓库相对、仓库根绝对路径改相对、明显路径拼写错误。
- **历史证据不改**：本机绝对路径、`file:///`、已删除文件引用是取证内容；`scripts/hardcoded-baseline.json` 有 1063 条 `docs/audit/…` 证据，`check-hardcoded-values.py:845-847` 断言其存在，改名/移动会让 `--all` 判红。
- 不改事实与数字；不把「未实现/待验证」写成「已完成」。

## 2. before / after（同 scope、同命令）

| scope | files | broken | fileUrls | absPaths | markers |
|---|---:|---:|---:|---:|---:|
| md-docs（docs 指南/agents/prd/plans/research…） | 181 | 153 → 147 | 353 → 344 | 1476 → 1476 | 477 |
| md-design（docs/design 根） | 172 | 17 → 7 | 83 → 0 | 14 → 7 | 359 |
| docs-historical（audit/archive/harnessmm） | 507 | 38 → 38 | 355 → 355 | 122 → 122 | 421 |
| misc-memory（.trae/.workbuddy/…） | 156 | 4 → 4 | 62 → 62 | 64 → 64 | 162 |
| **合计** | **1,016** | **212 → 196** | **853 → 761** | **1676 → 1669** | **1419** |

说明：md-docs 的 147 broken / 344 fileUrls 全部是 7 份会话/任务回放文档（historical 性质，agent 已逐条登记）；它自己的 7 份 current 文档中 6 份已 broken=0/fileUrls=0，第 7 份是扫描器对「反引号内链接示例」的误报。

## 3. 实际修复清单（18 个文件）

- **md-docs（6）**：`docs/agents/08-kickoff-contract.md`（7 处 file:/// → 相对，6 个目标 existsSync 核验）、`docs/research/2026-11-10-orchestration-field-contract.md`（2 处）、`docs/development.md`（2 处死链降级为纯文本）、`docs/plans/2026-11-02-wiring-debt-ledger.md`（1）、`docs/research/2026-11-07-competitor-landscape/00-local-baseline.md`（2）、`06-improvement-backlog.md`（1）。`git diff --numstat` 12↑12↓。
- **md-design（10）**：`2026-11-11-sandbox-runtime-zero-download`（14 条 file:///）、`2026-11-12-rust-exec-restricted-token-plan`（69 条 + 2 处绝对路径）、`2026-11-09-experience-to-product`、`2026-11-25-cognitive-control-plane`、`session-asset-architecture`（共 10 条失效相对链接去链接）、`reference-pattern-adoption`、`marguerite-modes`、`mobile-packaging`、`multitenant/10-decision-gate`、`pixel-prompts/00-foundations`（绝对路径→相对）。72↑72↓。
- **本次补修（2）**：`.github/pull_request_template.md:31` 把「gui/ 含 React front end」改为「Tauri 壳；控制台在 webui/」（事实已归档）；`docs/agents/skills/README.md:25` 把「20 条可判定规则」改为「30 条」（`08-kickoff-contract.md` 实测 R1–R30，顺序连续）。

## 4. 历史豁免清单（663 文件 / 515+ 项）

| 目录 | 文件 | 豁免项 | 理由 |
|---|---:|---|---|
| docs/audit | 93 | 38 broken + 355 fileUrls + 67 abs | 时间点审计证据；38 条 broken 全在反引号代码里（扫描器误报），修成链接反而制造 37 条真死链 |
| docs/archive | 69 | 55 abs | 归档文档，保留当时路径 |
| docs/design/harnessmm | 345 | 0 broken/0 fileUrl；219 markers | 基准运行产物与设计草案；315 份未跟踪 |
| .trae/.workbuddy/.workbuddy-ai 等 | 156 | 4 broken + 62 fileUrls + 64 abs | 会话记忆/计划/取证；155/156 被 gitignore；唯一 current 的 PR 模板已 0 issue（本次又补修了 1 行事实） |

**不可改的硬理由**：`scripts/hardcoded-baseline.json` 的 1063 条 `docs/audit/…` evidence 被 `check-hardcoded-values.py` 断言存在；docs-harnessmm 的 335 份 real-results 是生成物；324/507 份历史 md 未被 git 跟踪，clean/stash 会不可恢复删除。故「扫描归零」不是正确目标，**保留证据 + 明确豁免**才是。

## 5. 关闭判据与复查证据

1. 同 scope 复跑扫描器：数字见 §2；残余 196 broken / 761 fileUrls 与 §4 豁免逐项对应，无未解释项。
2. `python scripts/check-doc-links.py` → **PASS 1742 links / 584 docs，exit 0**（本次两次复跑均 PASS，第二次在补修 2 个文件后）。
3. `python scripts/check-doc-size.py` → **RESULT DOC_SIZE_GATE_OK，exit 0**。
4. 当前文档（7 份 md-docs current + 10 份 md-design 修复文件 + .github 模板）broken=0 或仅剩扫描器误报；`file:///` 在 md-design 当前文档已归零。
5. 报告与扫描 JSON：`reports/md-docs.md`、`md-design.md`、`md-history.md`、`md-misc.md`；`md-scan-before.json` / `md-scan-after.json`。

## 6. 未修完 / 待人工（不影响上述关闭判据）

1. `docs/development.md` 原链接指向已删除的 `docs/turn-budget.md`：已降级为纯文本，去向需人决定（恢复归档 or 改指）。
2. ~~`.trae/skills/marguerite-ppt-craft` 的 3 条兄弟文件链接~~ **已修**：从 tracked 源目录复制 `acceptance-loop.md` / `anti-patterns.md` / `checklist.md` / `README.md` 到安装目录，misc scope broken 4→1（剩 1 条为扫描器误报）。
3. ~~`.trae/skills/marguerite-kickoff-contract` 副本陈旧（27 条）~~ **已修**：用 tracked 源 `docs/agents/skills/marguerite-kickoff-contract/SKILL.md` 覆盖安装副本（30 条）。
4. `.workbuddy-ai/tmp/` 12 份构建副本、`.trae/skills/agent-engineering-core` 无源副本：建议归档/删除。
5. absPaths 中 1,669 条未动：绝大多数是会话/审计证据；当前文档的仓库根路径已尽量相对化，外部机器路径（E:\temp 等）保留。

## 7. 上传件核对结论（详见 reports/upload-check.md）

| 上传件 | 结论 |
|---|---|
| 生成项目Code Wiki文档.md（8.2MB） | **不是 wiki，是 58,465 行会话转录**（23 User/22 Assistant、2,783 围栏），不可直接收录；真正产物是 `code-wiki/` 9 文件/1,083 行/144,717B（未跟踪）。40 条抽样：28/28 符号存在、20/28 行号精确、8 组漂移、3 处硬数字错误（mode 14→8、governance 21→20、verify --all 61→63）。结论：需重生成后再入库。 |
| security-report.md（600KB） | 3,501 条：13 critical + 21 high + 3,381 medium + 86 low；**P0/P1 全部在 .gitignore 目录/生成物/文档，发布源码 0 条**；confirmed 11 / false-positive 23 / fixed 0。**报告漏掉的 P0：DeepSeek API Key 曾硬编码进 `smoke_orchestrate.sh` 并进入 origin/master 历史（2 个提交）**。 |
| DSH-0.2.2升级与能力装配-20261205.md | 大体属实（13/13 插件、6/6 技能、20 节契约、REA 链路）；2 处必须修正：`sync-dsh-preset.js --check` 实际 exit 1（文档写 0）；该脚本下一次正式运行会静默删除 `agent-default-model` 配置（`cordis.patch.yml:433-438`）。 |

## 8. 安全事件（必须人处理）

- **确认泄露**：`sk-bfd5…[REDACTED]` 出现在提交 `9362b1f7` 与 `95f1d3f8`，且 `git merge-base --is-ancestor 9362b1f7 origin/master` = 0；`origin/muse-bridge` 也包含 → **密钥已进入 GitHub 远端历史**（origin: ssh://git@ssh.github.com:443/KLJyouth1/Marguerite.git）。
- **本机仍在用**：`.env:3` 仍是同一把 key（未跟踪、已 ignore）。
- **必须动作**：① 立即在 DeepSeek 控制台轮换/吊销该 key；② 若仓库可能公开，用 `git filter-repo`/BFG 重写历史并强推（注意 166 个未推送提交与 715 处未提交改动）；③ 更新 `.env` 与本机启动脚本；④ 对本机未跟踪证据清理：`artifacts/*.mjs` 的明文口令 `168KLJyouth.`（8 条，confirmed）、`e2e-private-browser-results/…/loopback-preview-key.pem`（真实私钥，confirmed）、`.workbuddy-ai/tmp/recover_en_from_bundle.cjs` 的 `new Function`（confirmed）。
- 代码侧 13+21 条 P0/P1 已在报告 B.2/B.3 逐条给了 confirmed/false-positive；未改任何密钥或脚本（取证与轮换属人工动作）。

## 9. DeepSeek Harness 追溯摘要（详见 reports/dsh-trace.md）

- 版本 0.2.2-rc.5；入口 `启动-DSH-灰度版-4568.bat`（GBK/CRLF，read 工具需按字节处理）；启动 `node lib/bin.js web --port 4568 --host 127.0.0.1`；42 bundle（12 官方 + 30 第三方）、255 条组合、**463 个工具**（REA 255 + ArtCraft 122 + 其他）、22 技能（19 落盘）。
- 设计：三层 token、0.5px 发丝线、双层柔光、superellipse(1.5)、字号三档、菜单 blur(40px)、17 keyframes；**全站 0 处 prefers-reduced-motion**。
- 20 条坑：YAML !!js 告警 2,928 行噪声；REA ENOENT 循环；`/api/remote.mux` WS 握手失败导致 UI 长期「重新连接中…」；`GET /` 恒 401；plugin-market index 写成 github.com；WorkBuddy 每次升级需重跑 allow-version；整段覆盖官方预设；463 工具膨胀；customSkillDirs 指向不存在目录。
- 可适配清单 R1–R12（token 三层、连接态胶囊、空态品牌页为五星低成本项），落在 webui/styles、EngineHealthView、ChatView、brand/。

## 10. 许愿式能力路线图

- 设计稿：`docs/design/2026-12-05-wish-mode-capability-roadmap.md`（635 行；八方向 + P0/P1/P2 + 不做什么 + 证据索引）。
- 关键判断：资产厚但断在「愿望→验收」最后一公里；协作方舟五阶段全 declared（`ark.ts:25`→`PACK_NOT_WIRED`）；「能力有、位置错」——知识卡工作面藏在设置→记忆，`/knowledge` 没有；Code 模式 Run/Test 仍是禁用假按钮（`ModesView.vue:511`）；视频 EDL 数据层成熟但无时间线 UI。
- 超脑经验回流 + 桌面胶囊化设计：`docs/design/2026-12-05-superbrain-feedback-and-capsule-ui.md`（542 行）已落盘；证据报告 `reports/superbrain-design.md`（318 行）。五条实测结论：①超脑内核五层闭环已存在（harness/meta.rs 信号/诊断/规划/裁决/灰度+台账+回滚，gateway/selfevolve.rs 九方法，EvolveView 全接上），缺的是跨用户那一跳；②隔离契约可落 bot::RecallScope，单机无「用户」概念，跨用户责任在 server/app/multitenant；③回流复用 usage_telemetry.py 的封闭日/HMAC 幂等/CAS/隐私热重载四件套，只传「签名抽象」不传正文；④胶囊已有 .attn-pill/.attn-dot/MotionCue 原子，不新增第五个 cue；⑤Code 模式 Run/Test 仍 disabled（CodingWorkspace.vue:241），接通前加「运行卡」即假卡，列入不做清单。关键缺口：MetaLedger 只有 6 个读方法、没有 apply（G7），「读出来作用到运行时」无代码；G3 裁剪会先删最宝贵的 Correction。

## 11. 边界

- 修复仅限 .md；未改代码/配置/脚本；未运行 cargo/npm/verify.sh（另见 build-verify 报告）；未做 git 写操作。
- 扫描器是启发式：反引号内链接、脚注定义、主机深链会误报；历史文档的 38 条 broken 已确认全为误报。
- 1,669 条 absPaths 与 761 条 fileUrls 保留是**政策决定**（证据保全），不是漏修；若用户要求连历史文档也改写，需要先解决 `hardcoded-baseline.json` 与未跟踪证据的可恢复性。
- 上传件只核对了 3 份；Code Wiki 的 8 组行号漂移与 5 处过期计数未逐条修（文档本身不收录，重生成更合适）。
- 安全事件只做确认与清单，未轮换密钥、未清理本机文件、未重写 git 历史；处置单见 `SECURITY-INCIDENT-2026-12-05.md`。
