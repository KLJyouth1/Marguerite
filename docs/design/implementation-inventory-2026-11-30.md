# 设计稿落地实施盘点表（2026-11-30）

盘点员：全部设计稿落地实施盘点（只盘点，不实现）。盘点基准：2026-11-30 01:25 PST，桥 `muse-bridge` 头 `5910c87af2647c49f58e4709da4cb508015abdd2`。

Noah 于 2026-11-30 01:23 PST 下令把所有设计稿全部实现落地；总协调员要求先盘点、再动手。本表即盘点结果，供实施工人直接领任务。

## 总计数

| 分类 | 份数 | 说明 |
|---|---|---|
| ① 已实现 | **56** | 实现代码已在桥上，本盘点已核实关键文件存在或提交存在 |
| ② 现在能实现 | **107** | 代码可写、无需外部条件，按 7 个优先级分组见下 |
| ③ 被真实条件卡住 | **22** | 须外部条件（密钥/账号/审批/服务器/Windows 编译/真机/官方审批等），见各行解卡条件 |
| **合计** | **185** | 桥上 `docs/design/` 根目录 109 份 md + 子目录 21 份 md + 本地独有 55 份 |

② 类中含调研/复盘/盘点类文档（只供实施参考、不直接产生代码）共 32 份，设计类 75 份；两类在总表“依据”栏已标明。
③ 类中“绝不实现”项 1 份：抖音 video.create 官方自动发布（只对党政机关/事业单位开放），大管家对此只做准备→递交→回收三段，见 guardian-butler-research 一行。

## ② 类按 7 个优先级分组（领任务清单）

优先级由总协调员定：1 协作方舟、2 技能花圃原型、3 积分计费接线、4 财务账本一阶段、5 管控闭环规则引擎、6 大管家后续阶段、7 早期设计稿。

### 1 协作方舟（4 份）

- `collaboration-ark-2026-11-30.md`（桥上 `docs/design/`）——文档已上桥（2826f7f），但 Skill 系统代码未实现；任务①定义要求实现代码在桥上，故不进①。按总协调员优先级 P1 首批实现。
- `collaboration-ark-landing-plan-2026-11-30.md`（桥上 `docs/design/`）——方舟落地计划；同上，代码待实现。
- `personas-pain-points-2026-11-30.md`（桥上 `docs/design/`）——用户画像与痛点报告；调研类，供协作方舟 P1 参考。
- `trae-inspiration-2026-11-30.md`（桥上 `docs/design/`）——Trae 全站调研；调研类，供协作方舟 P1 参考。

### 2 技能花圃原型（4 份）

- `ecosystem-closed-loop-2026-11-30.md`（桥上 `docs/design/`）——文档已上桥；技能花圃/市场代码待实现。
- `ecosystem-landing-plan-2026-11-30.md`（桥上 `docs/design/`）——生态闭环落地计划；同上。
- `workbuddy-ecosystem-2026-11-30.md`（桥上 `docs/design/`）——WorkBuddy 生态调研简报；调研类，供技能花圃 P2 参考。
- `workbuddy-research.md`（本地 ~/workspace/marguerite-ecosystem/）——WorkBuddy 生态调研；调研类，供技能花圃 P2 参考。注：该目录不在任务原列举范围内，盘点时顺带发现。

### 3 积分计费接线（1 份）

- `relay-credits-pricing-2026-11-30.md`（桥上 `docs/design/`）——模型与计算器已交付（1498d4a，配套 pricing-calculator.py）；积分计费接线（扣费、余额、失败 0 扣、预扣 + 宽限）待实现。诚实边界：5 元下限只在现行价格与汇率 7.29 以内有硬保证。

### 4 财务账本一阶段（2 份）

- `financial-data-model-2026-11-30.md`（桥上 `docs/design/`）——文档已上桥（56b586f）；17 张表账本代码待实现（财务账本一阶段）。
- `financial-system-2026-11-30.md`（桥上 `docs/design/`）——文档已上桥（56b586f）；账本与充值/消耗记账待实现。税目与发票等 18 项待会计/法务确认，见该文档。

### 5 管控闭环规则引擎（6 份）

- `2026-11-07-governance-gate-wiring.md`（桥上 `docs/design/`）——治理门禁接线；归入管控闭环规则引擎一路，待与 governance-closed-loop 对表后实现。
- `governance-closed-loop-2026-11-30.md`（桥上 `docs/design/`）——文档已上桥（755e041），后台页面已先行；管控闭环规则引擎（检测→分流→处置→复核→改进）代码待实现。
- `governance-research-2026-11-30.md`（桥上 `docs/design/`）——管控调研综合；调研类，供规则引擎实施参考。
- `research/admin-personal.md`（本地 ~/workspace/marguerite-governance/research/）——官网后台与个人中心模式调研；调研类，供管控 P5 参考。
- `research/ops-governance.md`（本地 ~/workspace/marguerite-governance/research/）——运营体系与生态治理调研；调研类。
- `research/risk-opinion.md`（本地 ~/workspace/marguerite-governance/research/）——风控与舆情监管调研；调研类。

### 6 大管家后续阶段（4 份）

- `guardian-butler-research-2026-11-30.md`（桥上 `docs/design/`）——大管家调研；调研类，供后续阶段参考。抖音 video.create 结论已定：只对党政机关/事业单位开放，绝不实现。
- `research/agent-memory-reasoning.md`（本地 ~/workspace/guardian-butler/research/）——大管家研究：Agent 记忆与推理；调研类，供 P6 参考。注：该目录不在任务原列举范围内，盘点时顺带发现。
- `research/model-douyin.md`（本地 ~/workspace/guardian-butler/research/）——大管家研究：模型与抖音；调研类。抖音 video.create 只对党政机关/事业单位开放的结论与之一致，绝不实现自动发布。
- `research/ops-security-console.md`（本地 ~/workspace/guardian-butler/research/）——大管家研究：运营安全控制台；调研类。

### 7 早期设计稿（86 份）

- `2026-10-31-attention-first-workbench.md`（桥上 `docs/design/`）——早期设计稿；未在桥上核实到对应实现，按性质归入可实现，工人开工前须先 grep 核对是否已有实现。
- `2026-10-31-memory-provenance.md`（桥上 `docs/design/`）——早期设计稿；同上，未逐文件核实实现状态。
- `2026-11-03-sparse-routing.md`（桥上 `docs/design/`）——类脑稀疏路由设计；未核实实现状态。
- `2026-11-04-license-channel-contract.md`（桥上 `docs/design/`）——License 通道契约；commerce-gaps 记 license.status 仍有 i18n 缺键，契约落地待做。
- `2026-11-06-decision-reuse-refactor.md`（桥上 `docs/design/`）——早期设计稿；未核实实现状态。
- `2026-11-06-harnessmm-integration-plan.md`（桥上 `docs/design/`）——Harnessmm 集成计划；配套子目录 docs/design/harnessmm/ 设计稿亦未实现。
- `2026-11-06-multitenant-quality-harness.md`（桥上 `docs/design/`）——多租户质量 Harness；配套子目录 docs/design/multitenant/ 设计稿亦未实现。
- `2026-11-06-wiring-and-calibration-increment.md`（桥上 `docs/design/`）——早期接线增量设计；未核实实现状态。
- `2026-11-09-capability-recall-and-selection.md`（桥上 `docs/design/`）——早期设计稿；未核实实现状态。
- `2026-11-09-cluster-role-and-write-domain.md`（桥上 `docs/design/`）——早期设计稿；未核实实现状态。
- `2026-11-09-conversation-page-audit.md`（桥上 `docs/design/`）——对话页审计；审计指出的问题是否已修未逐项核对。
- `2026-11-09-experience-to-product.md`（桥上 `docs/design/`）——早期设计稿；未核实实现状态。
- `2026-11-09-generative-video-acceptance-loop.md`（桥上 `docs/design/`）——生成式视频验收环；与视频管线设计稿（video-pipeline-design）同属一路，待实现。配套 schema JSON 未计入本表。
- `2026-11-09-local-inference-placement.md`（桥上 `docs/design/`）——本地推理部署；代码可写，验证需下载真实模型文件。
- `2026-11-09-task-workbench-ia.md`（桥上 `docs/design/`）——早期设计稿；未核实实现状态。
- `2026-11-09-workbench-capability-surface.md`（桥上 `docs/design/`）——早期设计稿；未核实实现状态。
- `2026-11-10-mcp-capability-plane.md`（桥上 `docs/design/`）——MCP 能力面；McpCatalog 只覆盖了目录一角，能力面本身未逐项核对。
- `2026-11-10-mcp-current-state-gap-and-landing.md`（桥上 `docs/design/`）——MCP 现状缺口；部分缺口已由 McpCatalog / MCP 授权落地，其余未核对。
- `2026-11-10-reference-pattern-adoption.md`（桥上 `docs/design/`）——早期设计稿；未核实实现状态。
- `2026-11-11-sandbox-runtime-zero-download.md`（桥上 `docs/design/`）——沙箱运行时设计；未核实实现状态。
- `2026-11-15-agent-overlay-and-phases.md`（桥上 `docs/design/`）——早期设计稿；未核实实现状态。
- `2026-11-15-agentic-infra-feedback.md`（桥上 `docs/design/`）——早期设计稿；未核实实现状态。
- `2026-11-15-improvement-plan.md`（桥上 `docs/design/`）——早期改进计划；未逐项核对哪些已做。
- `2026-11-16-workbench-workspace-ia.md`（桥上 `docs/design/`）——早期设计稿；未核实实现状态。
- `2026-11-25-code-work-modes.md`（桥上 `docs/design/`）——编程模式设计；ModesView 接线已实现（71878a1b），本文档其余内容是否覆盖未逐项核对。
- `2026-11-25-cognitive-control-plane.md`（桥上 `docs/design/`）——早期设计稿；未核实实现状态。
- `2026-11-25-megvideo-workflow.md`（桥上 `docs/design/`）——视频工作流设计；与 video-pipeline-design、video-generation-wiring 同属视频一路，部分已实现（d4a9c159），其余待做。
- `2026-11-27-hardcoded-baseline-prune.md`（桥上 `docs/design/`）——824 字节小文档；本盘点未能读到正文（桥上文本下载未回显内容），不敢断言已完成，暂归可实现，工人须先读正文再定。
- `commerce-gaps-2026-11-30.md`（桥上 `docs/design/`）——商业化缺口清单；其中两处“接口不存在”已过时（用量 API 已实现，04471bd8），清单本身待更新后逐项清缺口。
- `design-docs-corrections-2026-11-30.md`（桥上 `docs/design/`）——设计稿纠错清单；纠错本身待逐条执行。
- `design-docs-decision-2026-11-30.md`（桥上 `docs/design/`）——设计稿纠错裁决原则；正文未读到（桥上文本下载未回显内容），暂归可实现，工人须先读正文。
- `harness-design-2026-11-30.md`（桥上 `docs/design/`）——Qoder 启发 Harness 设计；未实现。
- `liquid-glass.md`（桥上 `docs/design/`）——液态玻璃视觉设计；正文未读到（桥上文本下载未回显内容），未核实实现状态，暂归可实现。
- `model-forwarding-decision-2026-11-30.md`（桥上 `docs/design/`）——模型转发裁决笔记；L2/L3 指纹混淆 Noah 已明确必须实现、不能只留设计稿。验证需真实模型转发链路。另注：server/app/relay.py 多处引用的 model-forwarding/DECISION.md 在桥上不存在。
- `model-forwarding-design-2026-11-30.md`（桥上 `docs/design/`）——模型请求转发/指纹混淆设计；实现待做（relay.py 已上桥，转发与混淆逻辑待按本文档实现）。
- `repo-wiki-design-2026-11-30.md`（桥上 `docs/design/`）——项目地图（Repo Wiki）设计；未实现。
- `script-batch-design-2026-11-30.md`（桥上 `docs/design/`）——脚本批处理设计；未实现。
- `session-asset-architecture.md`（桥上 `docs/design/`）——会话资产架构；未核实实现状态。
- `toolchain-detection-2026-11-30.md`（桥上 `docs/design/`）——工具链检测设计；后端接口缺口已由 toolchain_probe 补齐（a6197c77），但本文档本身标注的其余接线是否全覆盖未逐项核对，暂归可实现。
- `ui-overlap-audit.md`（桥上 `docs/design/`）——UI 重叠审计；审计指出的问题整改待做。
- `video-pipeline-design-2026-11-30.md`（桥上 `docs/design/`）——视频管线（调性→分镜→生成）；未实现。
- `website-authority.md`（桥上 `docs/design/`）——官网权威相关设计；正文未细读，暂归可实现，工人须先读正文。
- `harnessmm/01-edg-schema.md`（桥上 `docs/design/`）——Harnessmm 子目录设计稿；未实现。
- `harnessmm/02-controller-pseudocode.md`（桥上 `docs/design/`）——同上。
- `harnessmm/03-dual-store-ddl.md`（桥上 `docs/design/`）——同上。
- `harnessmm/04-rust-gdr-validation.md`（桥上 `docs/design/`）——同上；且 Rust 部分验证需 Windows 编译。
- `harnessmm/05-operations-config.md`（桥上 `docs/design/`）——同上。
- `multitenant/00-overview-and-inventory.md`（桥上 `docs/design/`）——多租户设计稿系列；未实现。
- `multitenant/01-tenant-model.md`（桥上 `docs/design/`）——同上。
- `multitenant/02-isolation.md`（桥上 `docs/design/`）——同上。
- `multitenant/03-authentication.md`（桥上 `docs/design/`）——同上。
- `multitenant/04-quota-ledger.md`（桥上 `docs/design/`）——同上；与积分计费 P3、财务账本 P4 相关，实现时须对表。
- `multitenant/05-payments.md`（桥上 `docs/design/`）——同上；支付部分另受真实商户号条件卡住（见财务稿）。
- `multitenant/06-entitlement-atomicity.md`（桥上 `docs/design/`）——同上。
- `multitenant/07-audit.md`（桥上 `docs/design/`）——同上。
- `multitenant/08-domain-and-base-url.md`（桥上 `docs/design/`）——同上；域名部分与 is-a.dev / gxggm.com 绑定相关。
- `multitenant/09-metering-and-postgres-verification.md`（桥上 `docs/design/`）——同上；Postgres 验证需真实数据库环境。
- `multitenant/10-decision-gate.md`（桥上 `docs/design/`）——同上。
- `pixel-prompts/00-foundations.md`（桥上 `docs/design/`）——像素提示词设计稿；未实现。
- `pixel-prompts/01-layers-and-occlusion.md`（桥上 `docs/design/`）——同上。
- `pixel-prompts/gaps.md`（桥上 `docs/design/`）——像素提示词缺口清单；待逐项补。
- `app-shell/mouse-cluster-integration.md`（桥上 `docs/design/`）——鼠标集群集成设计；代码可写，验证需真机/多设备。
- `app-ui/DESIGN.md`（桥上 `docs/design/`）——App UI 设计；未核实实现状态。
- `MUSE-AI-DESIGN-REF.md`（本地 ~/workspace/marguerite-design-ref/）——muse.ai 设计调研；调研类，供 App 与桌面端三模式界面借鉴。
- `GAP-AUDIT.md`（本地 ~/workspace/marguerite-gap-audit/）——2026-11-29 未完成项全面盘点；盘点类文档，其 A 类多已实现（gap-fix-webui 6d5065fa 等），本文档本身无需“实现”，列为参考。
- `INSPIRATION.md`（本地 ~/workspace/marguerite-inspiration/）——全球灵感与方案调研（第一轮）；调研类。
- `SKILLS-AGENTS-QUALITY-AESTHETICS.md`（本地 ~/workspace/marguerite-inspiration/）——第二轮专项调研（Skill/Tool/Agent、视频抽卡、代码质量、AI 审美）；调研类。
- `round3/A-agents-models/AGENTS-MODELS.md`（本地 ~/workspace/marguerite-inspiration/）——第三轮 A 路：智能体与模型；调研类。
- `round3/B-ecosystem-business/ECOSYSTEM-BUSINESS.md`（本地 ~/workspace/marguerite-inspiration/）——第三轮 B 路：生态与商业；调研类。
- `round3/C-control-automation/CONTROL-AUTOMATION.md`（本地 ~/workspace/marguerite-inspiration/）——第三轮 C 路：操控与自动化；调研类。
- `round3/D-competitors/COMPETITORS.md`（本地 ~/workspace/marguerite-inspiration/）——第三轮 D 路：竞品工作台与 AI 助理产品；调研类。
- `round3/E-creation-dev/CREATION-DEV.md`（本地 ~/workspace/marguerite-inspiration/）——第三轮 E 路：创作与开发能力；调研类。
- `round3/F-pet-memory/PET-MEMORY.md`（本地 ~/workspace/marguerite-inspiration/）——第三轮 F 路：桌宠与记忆；调研类。
- `round3/G-math-inspiration/MATH-INSPIRATION.md`（本地 ~/workspace/marguerite-inspiration/）——第三轮 G 路：数学灵感；调研类。
- `round3/ROUND3-SUMMARY.md`（本地 ~/workspace/marguerite-inspiration/）——第三轮总汇总；调研类。
- `round3/ROUND4-CHINA-COMPETITORS.md`（本地 ~/workspace/marguerite-inspiration/）——第四轮补充调研：中国市场 + 未覆盖竞品；调研类。
- `round5/QODER-INSPIRATION.md`（本地 ~/workspace/marguerite-inspiration/）——第 5 轮竞品对比调研 Qoder × Marguerite（742 行）；调研类，其 4 份落地设计稿已在桥上（harness/repo-wiki/video-pipeline/script-batch）。
- `delegated/design-docs/CORRECTIONS.md`（本地 ~/workspace/marguerite-push-2026-11-30/）——设计稿纠错清单；纠错本身待逐条执行。
- `delegated/design-docs/DECISION.md`（本地 ~/workspace/marguerite-push-2026-11-30/）——设计稿纠错裁决原则；工人须先读再执行纠错。
- `delegated/model-forwarding/docs/design/model-forwarding-design-2026-11-30.md（修订版）`（本地 ~/workspace/marguerite-push-2026-11-30/）——模型转发设计修订版（2026-11-30 已裁决）；桥上同名文档为另一版，两版差异未逐字核对，工人须先对版再实现。见存疑项。
- `REVIEW.md`（本地 ~/workspace/marguerite-review-2026-11-30/）——全面复盘与长远规划；复盘类，供 P7 参考。
- `working/closed-loop.md`（本地 ~/workspace/marguerite-review-2026-11-30/）——闭环检查表；复盘类。
- `working/differentiation.md`（本地 ~/workspace/marguerite-review-2026-11-30/）——差异化与借鉴提炼；复盘类。
- `working/head-verification.md`（本地 ~/workspace/marguerite-review-2026-11-30/）——muse-bridge 头提交核查报告；核查类。
- `working/inventory.md`（本地 ~/workspace/marguerite-review-2026-11-30/）——复盘台账核对报告；核查类（本盘点为新版，以本表为准）。
- `WEBSITE-AUDIT.md`（本地 ~/workspace/marguerite-website-staging/）——官网改版盘点；盘点类，供 P7 参考。

## 总表

| # | 设计稿 | 位置 | 分类 | 优先级 | 依据 / 提交 SHA / 卡住原因与解卡条件 |
|---|---|---|---|---|---|
| 1 | `2026-10-31-attention-first-workbench.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | 早期设计稿；未在桥上核实到对应实现，按性质归入可实现，工人开工前须先 grep 核对是否已有实现。 |
| 2 | `2026-10-31-memory-provenance.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | 早期设计稿；同上，未逐文件核实实现状态。 |
| 3 | `2026-11-03-sparse-routing.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | 类脑稀疏路由设计；未核实实现状态。 |
| 4 | `2026-11-04-license-channel-contract.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | License 通道契约；commerce-gaps 记 license.status 仍有 i18n 缺键，契约落地待做。 |
| 5 | `2026-11-06-decision-reuse-refactor.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | 早期设计稿；未核实实现状态。 |
| 6 | `2026-11-06-harnessmm-integration-plan.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | Harnessmm 集成计划；配套子目录 docs/design/harnessmm/ 设计稿亦未实现。 |
| 7 | `2026-11-06-multitenant-quality-harness.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | 多租户质量 Harness；配套子目录 docs/design/multitenant/ 设计稿亦未实现。 |
| 8 | `2026-11-06-wiring-and-calibration-increment.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | 早期接线增量设计；未核实实现状态。 |
| 9 | `2026-11-07-governance-gate-wiring.md` | 桥上 `docs/design/` | ② 现在能实现 | P5 | 治理门禁接线；归入管控闭环规则引擎一路，待与 governance-closed-loop 对表后实现。 |
| 10 | `2026-11-09-capability-recall-and-selection.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | 早期设计稿；未核实实现状态。 |
| 11 | `2026-11-09-cluster-role-and-write-domain.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | 早期设计稿；未核实实现状态。 |
| 12 | `2026-11-09-conversation-page-audit.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | 对话页审计；审计指出的问题是否已修未逐项核对。 |
| 13 | `2026-11-09-experience-to-product.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | 早期设计稿；未核实实现状态。 |
| 14 | `2026-11-09-generative-video-acceptance-loop.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | 生成式视频验收环；与视频管线设计稿（video-pipeline-design）同属一路，待实现。配套 schema JSON 未计入本表。 |
| 15 | `2026-11-09-local-inference-placement.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | 本地推理部署；代码可写，验证需下载真实模型文件。 |
| 16 | `2026-11-09-task-workbench-ia.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | 早期设计稿；未核实实现状态。 |
| 17 | `2026-11-09-workbench-capability-surface.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | 早期设计稿；未核实实现状态。 |
| 18 | `2026-11-10-mcp-capability-plane.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | MCP 能力面；McpCatalog 只覆盖了目录一角，能力面本身未逐项核对。 |
| 19 | `2026-11-10-mcp-current-state-gap-and-landing.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | MCP 现状缺口；部分缺口已由 McpCatalog / MCP 授权落地，其余未核对。 |
| 20 | `2026-11-10-reference-pattern-adoption.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | 早期设计稿；未核实实现状态。 |
| 21 | `2026-11-11-sandbox-runtime-zero-download.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | 沙箱运行时设计；未核实实现状态。 |
| 22 | `2026-11-12-rust-exec-restricted-token-plan.md` | 桥上 `docs/design/` | ③ 被真实条件卡住 | — | 卡住：Rust 受限执行 token 方案，落地与验证需 Windows 本机 cargo 编译；本环境无法编译，Noah 本机按 Windows 清单跑 cargo check/test 才能解卡。 |
| 23 | `2026-11-15-agent-overlay-and-phases.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | 早期设计稿；未核实实现状态。 |
| 24 | `2026-11-15-agentic-infra-feedback.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | 早期设计稿；未核实实现状态。 |
| 25 | `2026-11-15-improvement-plan.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | 早期改进计划；未逐项核对哪些已做。 |
| 26 | `2026-11-16-workbench-workspace-ia.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | 早期设计稿；未核实实现状态。 |
| 27 | `2026-11-25-code-work-modes.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | 编程模式设计；ModesView 接线已实现（71878a1b），本文档其余内容是否覆盖未逐项核对。 |
| 28 | `2026-11-25-cognitive-control-plane.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | 早期设计稿；未核实实现状态。 |
| 29 | `2026-11-25-megvideo-workflow.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | 视频工作流设计；与 video-pipeline-design、video-generation-wiring 同属视频一路，部分已实现（d4a9c159），其余待做。 |
| 30 | `2026-11-27-hardcoded-baseline-prune.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | 824 字节小文档；本盘点未能读到正文（桥上文本下载未回显内容），不敢断言已完成，暂归可实现，工人须先读正文再定。 |
| 31 | `VIDEO-SOURCE.md` | 桥上 `docs/design/` | ① 已实现 | — | 已实现：第 4 支视频来源记录；mp4 已上桥（cca0734，website/assets/video/clip-promo-04.mp4，8,722,209 字节，本盘点已核实存在）。 |
| 32 | `admin-personal-center-2026-11-30.md` | 桥上 `docs/design/` | ① 已实现 | — | 已实现：755e041；后台 website/admin/finance.html 与个人中心 website/account/（9 个 html）已核实存在。注：宣称 10 页，实数 9 个 html，见存疑项。 |
| 33 | `app-visual-refresh-2026-11-30.md` | 桥上 `docs/design/` | ① 已实现 | — | 已实现：269f5cf；workbench/frontend/src/styles/cloudsea-tokens.css、cloudsea-motion.css、cloudsea-effects.css 已核实存在。5 张图未进仓库是遗留（见 project-assets 一行），不影响本次判定。 |
| 34 | `app-visual-refresh-image-specs-2026-11-30.md` | 桥上 `docs/design/` | ③ 被真实条件卡住 | — | 卡住：5 张 App 图（hero-cloudsea、splash-cabin、empty-daisies、app-icon、panel-banner）不在仓库，Muse 存储链接 2026-12-02 约 07:19 UTC 过期；解卡：Noah 本机下载转 WebP 后放入 workbench/frontend/src/assets/，再做 3 处 <img> 接线。 |
| 35 | `browser-control-mode-2026-11-30.md` | 桥上 `docs/design/` | ① 已实现 | — | 已实现：bf04962e；webui/src/components/marguerite/BrowserControlPanel.vue 已核实存在。 |
| 36 | `browser-control-readme-2026-11-30.md` | 桥上 `docs/design/` | ① 已实现 | — | 已实现：同批 bf04962e 配套说明。 |
| 37 | `cabin-footer-integration-2026-11-30.md` | 桥上 `docs/design/` | ① 已实现 | — | 已实现：0648f5a0 + dbfbb4f1（19 页补推）；页脚小屋剪影已落地。 |
| 38 | `ci-desktop-installer-2026-11-30.md` | 桥上 `docs/design/` | ① 已实现 | — | 已实现：设计稿 9be086c5；workflow 文件 .github/workflows/desktop-installer.yml 已核实在桥上（blob a149b76a，220 行）。CI 实际跑通结果待验证，见存疑项。 |
| 39 | `collaboration-ark-2026-11-30.md` | 桥上 `docs/design/` | ② 现在能实现 | P1 | 文档已上桥（2826f7f），但 Skill 系统代码未实现；任务①定义要求实现代码在桥上，故不进①。按总协调员优先级 P1 首批实现。 |
| 40 | `collaboration-ark-landing-plan-2026-11-30.md` | 桥上 `docs/design/` | ② 现在能实现 | P1 | 方舟落地计划；同上，代码待实现。 |
| 41 | `commerce-gaps-2026-11-30.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | 商业化缺口清单；其中两处“接口不存在”已过时（用量 API 已实现，04471bd8），清单本身待更新后逐项清缺口。 |
| 42 | `commerce-i18n-keys-2026-11-30.md` | 桥上 `docs/design/` | ① 已实现 | — | 已实现（存疑级）：文档自述 i18n 键已补进六个 locale 文件；本盘点未逐文件核对 locale，见存疑项。 |
| 43 | `commerce-usage-api-contract-2026-11-30.md` | 桥上 `docs/design/` | ① 已实现 | — | 已实现：04471bd8，真实 GET /api/v1/account/usage 已落地；文档原注“待后端实现”已过时。 |
| 44 | `real-integration-checklist-2026-11-30.md` | 桥上 `docs/design/` | ③ 被真实条件卡住 | — | 卡住：真实联调总清单；执行需真实条件——沙箱账号、真实模型 key、Noah 审批。解卡：Noah 提供联调凭证后按清单执行。 |
| 45 | `real-integration-image-smoke-2026-11-30.md` | 桥上 `docs/design/` | ③ 被真实条件卡住 | — | 卡住：出图档案冒烟测试；需真实出图链路与模型 key 才能跑通。 |
| 46 | `real-integration-relay-staging-e2e-2026-11-30.md` | 桥上 `docs/design/` | ③ 被真实条件卡住 | — | 卡住：模型转发 staging 端到端计划；需真实 relay 与模型转发链路。 |
| 47 | `real-integration-sandbox-accounts-2026-11-30.md` | 桥上 `docs/design/` | ③ 被真实条件卡住 | — | 卡住：滴滴 / 麦当劳沙箱账号激活与只读核查；需 Noah 提供/激活沙箱账号。 |
| 48 | `relay-credits-pricing-2026-11-30.md` | 桥上 `docs/design/` | ② 现在能实现 | P3 | 模型与计算器已交付（1498d4a，配套 pricing-calculator.py）；积分计费接线（扣费、余额、失败 0 扣、预扣 + 宽限）待实现。诚实边界：5 元下限只在现行价格与汇率 7.29 以内有硬保证。 |
| 49 | `delegated-decisions-2026-11-30.md` | 桥上 `docs/design/` | ① 已实现 | — | 已实现：受托六件事决策总记录，已随 de8ccd5e 推上桥。 |
| 50 | `design-docs-corrections-2026-11-30.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | 设计稿纠错清单；纠错本身待逐条执行。 |
| 51 | `design-docs-decision-2026-11-30.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | 设计稿纠错裁决原则；正文未读到（桥上文本下载未回显内容），暂归可实现，工人须先读正文。 |
| 52 | `device-control-2026-11-30.md` | 桥上 `docs/design/` | ① 已实现 | — | 已实现：bf04962e；webui/src/components/marguerite/DeviceControlBar.vue 已核实存在。 |
| 53 | `device-control-readme-2026-11-30.md` | 桥上 `docs/design/` | ① 已实现 | — | 已实现：同批 bf04962e 配套说明。 |
| 54 | `ecosystem-closed-loop-2026-11-30.md` | 桥上 `docs/design/` | ② 现在能实现 | P2 | 文档已上桥；技能花圃/市场代码待实现。 |
| 55 | `ecosystem-landing-plan-2026-11-30.md` | 桥上 `docs/design/` | ② 现在能实现 | P2 | 生态闭环落地计划；同上。 |
| 56 | `financial-data-model-2026-11-30.md` | 桥上 `docs/design/` | ② 现在能实现 | P4 | 文档已上桥（56b586f）；17 张表账本代码待实现（财务账本一阶段）。 |
| 57 | `financial-system-2026-11-30.md` | 桥上 `docs/design/` | ② 现在能实现 | P4 | 文档已上桥（56b586f）；账本与充值/消耗记账待实现。税目与发票等 18 项待会计/法务确认，见该文档。 |
| 58 | `fourth-video-2026-11-30.md` | 桥上 `docs/design/` | ① 已实现 | — | 已实现：df5fb1e5 接线 + cca0734（20 秒版 mp4，8,722,209 字节，已核实）。 |
| 59 | `fourth-video-checklist-2026-11-30.md` | 桥上 `docs/design/` | ① 已实现 | — | 已实现：同批配套清单；视频已落地。 |
| 60 | `fourth-video-decision-2026-11-30.md` | 桥上 `docs/design/` | ① 已实现 | — | 已实现：同批决策记录；视频已落地。 |
| 61 | `fourth-video-source-2026-11-30.md` | 桥上 `docs/design/` | ① 已实现 | — | 已实现：来源与许可记录；mp4 已上桥 cca0734。 |
| 62 | `full-authorization-decision-2026-11-30.md` | 桥上 `docs/design/` | ① 已实现 | — | 已实现：0648f5a0；webui/src/components/marguerite/FullAuthorizationToggle.vue 已核实存在。 |
| 63 | `full-authorization-wiring-2026-11-30.md` | 桥上 `docs/design/` | ① 已实现 | — | 已实现：0648f5a0；CodingWorkspace.fullAuthorization.test.ts 已核实存在。 |
| 64 | `gap-fix-webui-2026-11-30.md` | 桥上 `docs/design/` | ① 已实现 | — | 已实现：6d5065fa（盘点 A 类 webui/文档批 A1、A2、A3、A6）。 |
| 65 | `governance-closed-loop-2026-11-30.md` | 桥上 `docs/design/` | ② 现在能实现 | P5 | 文档已上桥（755e041），后台页面已先行；管控闭环规则引擎（检测→分流→处置→复核→改进）代码待实现。 |
| 66 | `governance-research-2026-11-30.md` | 桥上 `docs/design/` | ② 现在能实现 | P5 | 管控调研综合；调研类，供规则引擎实施参考。 |
| 67 | `guardian-butler-design-2026-11-30.md` | 桥上 `docs/design/` | ① 已实现 | — | 已实现（第 1 阶段骨架）：5910c87；server/app/guardian/ 14 个文件已核实存在，selfcheck 68/68（据提交说明）。阶段 3（开放平台审核 + OAuth）待做，见该文档遗留。 |
| 68 | `guardian-butler-landing-2026-11-30.md` | 桥上 `docs/design/` | ① 已实现 | — | 已实现：5910c87；指挥台 website/admin/guardian.html 已核实存在。 |
| 69 | `guardian-butler-research-2026-11-30.md` | 桥上 `docs/design/` | ② 现在能实现 | P6 | 大管家调研；调研类，供后续阶段参考。抖音 video.create 结论已定：只对党政机关/事业单位开放，绝不实现。 |
| 70 | `harness-design-2026-11-30.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | Qoder 启发 Harness 设计；未实现。 |
| 71 | `ios-card-decision-2026-11-30.md` | 桥上 `docs/design/` | ① 已实现 | — | 已实现：de8ccd5e 批；CodingWorkspace.iosCard.test.ts 已核实存在。 |
| 72 | `ios-card-toggle-2026-11-30.md` | 桥上 `docs/design/` | ① 已实现 | — | 已实现：同批；iOS 卡片开关已落地。 |
| 73 | `liquid-glass.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | 液态玻璃视觉设计；正文未读到（桥上文本下载未回显内容），未核实实现状态，暂归可实现。 |
| 74 | `login-deployment-checklist-2026-11-30.md` | 桥上 `docs/design/` | ③ 被真实条件卡住 | — | 卡住：login.html 是否被静态托管收录，须在完整检出/部署环境上确认；本环境无法验证。解卡：部署环境实查或 Noah 确认。 |
| 75 | `mallow-pet-capability-snippet-2026-11-30.md` | 桥上 `docs/design/` | ① 已实现 | — | 已实现：0648f5a0 配套 snippet；Mallow 桌宠已落地。 |
| 76 | `mallow-pet-closed-loop-2026-11-30.md` | 桥上 `docs/design/` | ① 已实现 | — | 已实现：0648f5a0；闭环检查已随批落地。 |
| 77 | `mallow-pet-design-2026-11-30.md` | 桥上 `docs/design/` | ① 已实现 | — | 已实现：0648f5a0；webui/src/views/MallowPetView.vue 已核实存在；鲸鱼娘 PetOverlayView.vue 已 404（移除核实）。 |
| 78 | `mallow-pet-readme-2026-11-30.md` | 桥上 `docs/design/` | ① 已实现 | — | 已实现：同批配套说明。 |
| 79 | `mallow-upgrade-2026-11-30.md` | 桥上 `docs/design/` | ① 已实现 | — | 已实现：bc78600；DollCompanion.upgrade.test.ts 与 MallowPetWindow.upgrade.test.ts 已核实存在。遗留：仓库级 typecheck/build 与 15 态目视验收待 Windows 本机。 |
| 80 | `marguerite-modes-2026-11-29.md` | 桥上 `docs/design/` | ① 已实现 | — | 已实现：模式总设计；ModesView 接线 71878a1b 已落地，webui/src/components/marguerite/ModesView.vue 已核实存在。 |
| 81 | `mcp-authorization-flow-2026-11-29.md` | 桥上 `docs/design/` | ① 已实现 | — | 已实现：de8ccd5e / 04471bd8；MCP 真实授权已落地。 |
| 82 | `mcp-catalog-2026-11-29.md` | 桥上 `docs/design/` | ① 已实现 | — | 已实现：b6b06c4e + 6d5065fa（44 项数据）；McpCatalog.vue、mcpCatalogData.ts 已核实存在。遗留缺口：i18n 日/法/德/西缺失、组件仍有中文硬编码、local-skill-router 只在文档里。 |
| 83 | `mcp-oauth-decision-2026-11-30.md` | 桥上 `docs/design/` | ① 已实现 | — | 已实现：de8ccd5e；McpView.oauth.test.ts 已核实存在。 |
| 84 | `mcp-oauth-flow-2026-11-30.md` | 桥上 `docs/design/` | ① 已实现 | — | 已实现：同批；MCP 真实 OAuth 接入设计已落地。 |
| 85 | `mcp-wiring-2026-11-29.md` | 桥上 `docs/design/` | ① 已实现 | — | 已实现：b6b06c4e；McpCatalog 接入 McpView。 |
| 86 | `mobile-packaging-2026-11-30.md` | 桥上 `docs/design/` | ③ 被真实条件卡住 | — | 卡住：Android/iOS 无出包配置（只有图标，无 Gradle/Xcode 工程），Android App 源码不在本仓库；缺签名流程。解卡：Noah 提供原生工程/源码并确认签名流程，或改由 Windows 本机出包。 |
| 87 | `model-forwarding-decision-2026-11-30.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | 模型转发裁决笔记；L2/L3 指纹混淆 Noah 已明确必须实现、不能只留设计稿。验证需真实模型转发链路。另注：server/app/relay.py 多处引用的 model-forwarding/DECISION.md 在桥上不存在。 |
| 88 | `model-forwarding-design-2026-11-30.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | 模型请求转发/指纹混淆设计；实现待做（relay.py 已上桥，转发与混淆逻辑待按本文档实现）。 |
| 89 | `modes-wiring-2026-11-29.md` | 桥上 `docs/design/` | ① 已实现 | — | 已实现：71878a1b；ModesView.vue 已核实存在。 |
| 90 | `modesview-merge-2026-11-30.md` | 桥上 `docs/design/` | ① 已实现 | — | 已实现：45076210 三方合并 ModesView。 |
| 91 | `mysql-migration-2026-11-30.md` | 桥上 `docs/design/` | ① 已实现 | — | 已实现：72c5e274；server/app/main.py 已核实存在（据提交说明 841 行同时含 relay_router 与 MySQL；本盘点未逐行核对 main.py 内容）。 |
| 92 | `open-problem-board-2026-11-30.md` | 桥上 `docs/design/` | ① 已实现 | — | 已实现：0648f5a0 sprint-2h 批；开放问题榜单已落地。 |
| 93 | `packs-execute-2026-11-30.md` | 桥上 `docs/design/` | ① 已实现 | — | 已实现：de8ccd5e；packs.execute image-design 分支已落地。 |
| 94 | `packs-execute-decision-2026-11-30.md` | 桥上 `docs/design/` | ① 已实现 | — | 已实现：同批决策记录。 |
| 95 | `personas-pain-points-2026-11-30.md` | 桥上 `docs/design/` | ② 现在能实现 | P1 | 用户画像与痛点报告；调研类，供协作方舟 P1 参考。 |
| 96 | `project-assets-2026-11-30.md` | 桥上 `docs/design/` | ③ 被真实条件卡住 | — | 卡住：登记的 6 张素材（clip-promo-04-poster、login-side、video/coding/office-hero、empty-state）未进仓库，Muse 存储链接 2026-12-02 约 07:20 UTC 过期；解卡：Noah 本机下载后放入对应目录，再接线。assets/ui/ 三张真实界面截图只能本机实拍。 |
| 97 | `repo-wiki-design-2026-11-30.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | 项目地图（Repo Wiki）设计；未实现。 |
| 98 | `script-batch-design-2026-11-30.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | 脚本批处理设计；未实现。 |
| 99 | `session-asset-architecture.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | 会话资产架构；未核实实现状态。 |
| 100 | `toolchain-detection-2026-11-30.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | 工具链检测设计；后端接口缺口已由 toolchain_probe 补齐（a6197c77），但本文档本身标注的其余接线是否全覆盖未逐项核对，暂归可实现。 |
| 101 | `toolchain-probe-implementation-2026-11-30.md` | 桥上 `docs/design/` | ① 已实现 | — | 已实现：a6197c77；toolchain_probe 已落地。 |
| 102 | `trae-inspiration-2026-11-30.md` | 桥上 `docs/design/` | ② 现在能实现 | P1 | Trae 全站调研；调研类，供协作方舟 P1 参考。 |
| 103 | `ui-overlap-audit.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | UI 重叠审计；审计指出的问题整改待做。 |
| 104 | `usage-api-mcp-authorization-2026-11-30.md` | 桥上 `docs/design/` | ① 已实现 | — | 已实现：04471bd8；用量 API 与 MCP 授权已落地。 |
| 105 | `video-generation-wiring-2026-11-30.md` | 桥上 `docs/design/` | ① 已实现 | — | 已实现：d4a9c159；webui/src/components/marguerite/useVideoGeneration.ts 已核实存在。 |
| 106 | `video-pipeline-design-2026-11-30.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | 视频管线（调性→分镜→生成）；未实现。 |
| 107 | `videocanvas-merge-2026-11-30.md` | 桥上 `docs/design/` | ① 已实现 | — | 已实现：45076210 三方合并 VideoCanvas；VideoCanvas.vue 已核实存在。 |
| 108 | `website-authority.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | 官网权威相关设计；正文未细读，暂归可实现，工人须先读正文。 |
| 109 | `workbuddy-ecosystem-2026-11-30.md` | 桥上 `docs/design/` | ② 现在能实现 | P2 | WorkBuddy 生态调研简报；调研类，供技能花圃 P2 参考。 |
| 110 | `harnessmm/01-edg-schema.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | Harnessmm 子目录设计稿；未实现。 |
| 111 | `harnessmm/02-controller-pseudocode.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | 同上。 |
| 112 | `harnessmm/03-dual-store-ddl.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | 同上。 |
| 113 | `harnessmm/04-rust-gdr-validation.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | 同上；且 Rust 部分验证需 Windows 编译。 |
| 114 | `harnessmm/05-operations-config.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | 同上。 |
| 115 | `multitenant/00-overview-and-inventory.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | 多租户设计稿系列；未实现。 |
| 116 | `multitenant/01-tenant-model.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | 同上。 |
| 117 | `multitenant/02-isolation.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | 同上。 |
| 118 | `multitenant/03-authentication.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | 同上。 |
| 119 | `multitenant/04-quota-ledger.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | 同上；与积分计费 P3、财务账本 P4 相关，实现时须对表。 |
| 120 | `multitenant/05-payments.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | 同上；支付部分另受真实商户号条件卡住（见财务稿）。 |
| 121 | `multitenant/06-entitlement-atomicity.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | 同上。 |
| 122 | `multitenant/07-audit.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | 同上。 |
| 123 | `multitenant/08-domain-and-base-url.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | 同上；域名部分与 is-a.dev / gxggm.com 绑定相关。 |
| 124 | `multitenant/09-metering-and-postgres-verification.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | 同上；Postgres 验证需真实数据库环境。 |
| 125 | `multitenant/10-decision-gate.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | 同上。 |
| 126 | `pixel-prompts/00-foundations.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | 像素提示词设计稿；未实现。 |
| 127 | `pixel-prompts/01-layers-and-occlusion.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | 同上。 |
| 128 | `pixel-prompts/gaps.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | 像素提示词缺口清单；待逐项补。 |
| 129 | `app-shell/mouse-cluster-integration.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | 鼠标集群集成设计；代码可写，验证需真机/多设备。 |
| 130 | `app-ui/DESIGN.md` | 桥上 `docs/design/` | ② 现在能实现 | P7 | App UI 设计；未核实实现状态。 |
| 131 | `STYLE-BRIEF.md` | 本地 ~/workspace/app-visual-refresh/ | ① 已实现 | — | 已实现：App 云海改版工作简报；改版本身已落地 269f5cf，简报为配套文档（桥上无此文件）。 |
| 132 | `IMAGE-SPECS.md` | 本地 ~/workspace/app-visual-refresh/assets/ | ③ 被真实条件卡住 | — | 卡住：与桥上 app-visual-refresh-image-specs 同源的图片规格；5 张图未进仓库，等 Noah 本机放入后接线（同上）。 |
| 133 | `MUSE-AI-DESIGN-REF.md` | 本地 ~/workspace/marguerite-design-ref/ | ② 现在能实现 | P7 | muse.ai 设计调研；调研类，供 App 与桌面端三模式界面借鉴。 |
| 134 | `AVAILABILITY-EVIDENCE.md` | 本地 ~/workspace/marguerite-domains/ | ③ 被真实条件卡住 | — | 卡住：域名可用性核查证据记录；后续动作（注册/申请/PR）需 Noah 在浏览器操作并等外部审批，见域名组。 |
| 135 | `README.md（域名）` | 本地 ~/workspace/marguerite-domains/ | ③ 被真实条件卡住 | — | 卡住：免费域名核查结果与提交材料；is-a.dev PR #63520 已提待维护者人工审核（通常几小时到 3 天），仓库改私有后预览链接已 404，维护者若因此卡住须再处理。 |
| 136 | `digitalplat/STEPS.md` | 本地 ~/workspace/marguerite-domains/ | ③ 被真实条件卡住 | — | 卡住：marguerite.us.kg 与 marguerite.dpdns.org 注册步骤；未核实占用，需 Noah 注册操作。 |
| 137 | `eu.org/APPLICATION-DRAFT.md` | 本地 ~/workspace/marguerite-domains/ | ③ 被真实条件卡住 | — | 卡住：marguerite.eu.org 申请草稿；申请邮箱 admin@gxggm.com，需 Noah 提交并等审批。 |
| 138 | `is-a.dev/PR-STEPS.md` | 本地 ~/workspace/marguerite-domains/ | ③ 被真实条件卡住 | — | 卡住：is-a.dev 提交步骤；PR 已提（见 README 一行），待维护者审核。 |
| 139 | `pp.ua/STEPS.md` | 本地 ~/workspace/marguerite-domains/ | ③ 被真实条件卡住 | — | 卡住：pp.ua 注册步骤；不推荐（须绑卡 1 UAH 预授权 + WHOIS 公开真实信息 + 每年手机激活），是否做由 Noah 定。 |
| 140 | `GAP-AUDIT.md` | 本地 ~/workspace/marguerite-gap-audit/ | ② 现在能实现 | P7 | 2026-11-29 未完成项全面盘点；盘点类文档，其 A 类多已实现（gap-fix-webui 6d5065fa 等），本文档本身无需“实现”，列为参考。 |
| 141 | `research/admin-personal.md` | 本地 ~/workspace/marguerite-governance/research/ | ② 现在能实现 | P5 | 官网后台与个人中心模式调研；调研类，供管控 P5 参考。 |
| 142 | `research/ops-governance.md` | 本地 ~/workspace/marguerite-governance/research/ | ② 现在能实现 | P5 | 运营体系与生态治理调研；调研类。 |
| 143 | `research/risk-opinion.md` | 本地 ~/workspace/marguerite-governance/research/ | ② 现在能实现 | P5 | 风控与舆情监管调研；调研类。 |
| 144 | `INSPIRATION.md` | 本地 ~/workspace/marguerite-inspiration/ | ② 现在能实现 | P7 | 全球灵感与方案调研（第一轮）；调研类。 |
| 145 | `SKILLS-AGENTS-QUALITY-AESTHETICS.md` | 本地 ~/workspace/marguerite-inspiration/ | ② 现在能实现 | P7 | 第二轮专项调研（Skill/Tool/Agent、视频抽卡、代码质量、AI 审美）；调研类。 |
| 146 | `round3/A-agents-models/AGENTS-MODELS.md` | 本地 ~/workspace/marguerite-inspiration/ | ② 现在能实现 | P7 | 第三轮 A 路：智能体与模型；调研类。 |
| 147 | `round3/B-ecosystem-business/ECOSYSTEM-BUSINESS.md` | 本地 ~/workspace/marguerite-inspiration/ | ② 现在能实现 | P7 | 第三轮 B 路：生态与商业；调研类。 |
| 148 | `round3/C-control-automation/CONTROL-AUTOMATION.md` | 本地 ~/workspace/marguerite-inspiration/ | ② 现在能实现 | P7 | 第三轮 C 路：操控与自动化；调研类。 |
| 149 | `round3/D-competitors/COMPETITORS.md` | 本地 ~/workspace/marguerite-inspiration/ | ② 现在能实现 | P7 | 第三轮 D 路：竞品工作台与 AI 助理产品；调研类。 |
| 150 | `round3/E-creation-dev/CREATION-DEV.md` | 本地 ~/workspace/marguerite-inspiration/ | ② 现在能实现 | P7 | 第三轮 E 路：创作与开发能力；调研类。 |
| 151 | `round3/F-pet-memory/PET-MEMORY.md` | 本地 ~/workspace/marguerite-inspiration/ | ② 现在能实现 | P7 | 第三轮 F 路：桌宠与记忆；调研类。 |
| 152 | `round3/G-math-inspiration/MATH-INSPIRATION.md` | 本地 ~/workspace/marguerite-inspiration/ | ② 现在能实现 | P7 | 第三轮 G 路：数学灵感；调研类。 |
| 153 | `round3/ROUND3-SUMMARY.md` | 本地 ~/workspace/marguerite-inspiration/ | ② 现在能实现 | P7 | 第三轮总汇总；调研类。 |
| 154 | `round3/ROUND4-CHINA-COMPETITORS.md` | 本地 ~/workspace/marguerite-inspiration/ | ② 现在能实现 | P7 | 第四轮补充调研：中国市场 + 未覆盖竞品；调研类。 |
| 155 | `round5/QODER-INSPIRATION.md` | 本地 ~/workspace/marguerite-inspiration/ | ② 现在能实现 | P7 | 第 5 轮竞品对比调研 Qoder × Marguerite（742 行）；调研类，其 4 份落地设计稿已在桥上（harness/repo-wiki/video-pipeline/script-batch）。 |
| 156 | `DECISIONS.md（delegated）` | 本地 ~/workspace/marguerite-push-2026-11-30/delegated/ | ① 已实现 | — | 已实现：受托决策总记录；桥上对应版为 delegated-decisions-2026-11-30.md，已随 de8ccd5e 上桥。 |
| 157 | `delegated/design-docs/CORRECTIONS.md` | 本地 ~/workspace/marguerite-push-2026-11-30/ | ② 现在能实现 | P7 | 设计稿纠错清单；纠错本身待逐条执行。 |
| 158 | `delegated/design-docs/DECISION.md` | 本地 ~/workspace/marguerite-push-2026-11-30/ | ② 现在能实现 | P7 | 设计稿纠错裁决原则；工人须先读再执行纠错。 |
| 159 | `delegated/fourth-video/DECISION.md` | 本地 ~/workspace/marguerite-push-2026-11-30/ | ① 已实现 | — | 已实现：第 4 支视频决定记录；视频已落地 df5fb1e5 + cca0734。 |
| 160 | `delegated/ios-card/DECISION.md` | 本地 ~/workspace/marguerite-push-2026-11-30/ | ① 已实现 | — | 已实现：iOS 卡片开关决定记录；已随 de8ccd5e 落地。 |
| 161 | `delegated/mcp-oauth/DECISION.md` | 本地 ~/workspace/marguerite-push-2026-11-30/ | ① 已实现 | — | 已实现：MCP 真实 OAuth 接入决定记录；已随 de8ccd5e 落地。 |
| 162 | `delegated/model-forwarding/DECISION.md` | 本地 ~/workspace/marguerite-push-2026-11-30/ | ① 已实现 | — | 已实现（决策记录本身）：模型转发裁决笔记；注意与桥上 model-forwarding-decision-2026-11-30.md 的关系未逐字核对，且 relay.py 引用的 model-forwarding/DECISION.md 在桥上不存在。 |
| 163 | `delegated/packs-execute/DECISION.md` | 本地 ~/workspace/marguerite-push-2026-11-30/ | ① 已实现 | — | 已实现：packs.execute image-design 分支决定记录；已随 de8ccd5e 落地。 |
| 164 | `sprint-2h/full-authorization/DECISION.md` | 本地 ~/workspace/marguerite-push-2026-11-30/ | ① 已实现 | — | 已实现：完全授权开关决定记录；已随 0648f5a0 落地。 |
| 165 | `delegated/model-forwarding/docs/design/model-forwarding-design-2026-11-30.md（修订版）` | 本地 ~/workspace/marguerite-push-2026-11-30/ | ② 现在能实现 | P7 | 模型转发设计修订版（2026-11-30 已裁决）；桥上同名文档为另一版，两版差异未逐字核对，工人须先对版再实现。见存疑项。 |
| 166 | `sprint-2h/mallow-pet/CLOSED-LOOP.md` | 本地 ~/workspace/marguerite-push-2026-11-30/ | ① 已实现 | — | 已实现：Mallow 桌宠闭环检查；桌宠已随 0648f5a0 落地。 |
| 167 | `REVIEW.md` | 本地 ~/workspace/marguerite-review-2026-11-30/ | ② 现在能实现 | P7 | 全面复盘与长远规划；复盘类，供 P7 参考。 |
| 168 | `working/closed-loop.md` | 本地 ~/workspace/marguerite-review-2026-11-30/ | ② 现在能实现 | P7 | 闭环检查表；复盘类。 |
| 169 | `working/differentiation.md` | 本地 ~/workspace/marguerite-review-2026-11-30/ | ② 现在能实现 | P7 | 差异化与借鉴提炼；复盘类。 |
| 170 | `working/head-verification.md` | 本地 ~/workspace/marguerite-review-2026-11-30/ | ② 现在能实现 | P7 | muse-bridge 头提交核查报告；核查类。 |
| 171 | `working/inventory.md` | 本地 ~/workspace/marguerite-review-2026-11-30/ | ② 现在能实现 | P7 | 复盘台账核对报告；核查类（本盘点为新版，以本表为准）。 |
| 172 | `BAOTA-DEPLOY.md` | 本地 ~/workspace/marguerite-server-deploy/ | ③ 被真实条件卡住 | — | 卡住：宝塔面板可视化部署指南；服务器购买已搁置（Noah 以后再买），无服务器可部署。解卡：Noah 买服务器（推荐 RackNerd 4GB $47.98/年）后按部署包执行。 |
| 173 | `COMPARISON.md` | 本地 ~/workspace/marguerite-server-deploy/ | ③ 被真实条件卡住 | — | 卡住：低价服务器比较；同上，服务器购买已搁置。 |
| 174 | `COSTS.md` | 本地 ~/workspace/marguerite-server-deploy/ | ③ 被真实条件卡住 | — | 卡住：首月与年成本表；同上。 |
| 175 | `README.md（server-deploy）` | 本地 ~/workspace/marguerite-server-deploy/ | ③ 被真实条件卡住 | — | 卡住：服务器部署包使用说明；同上，无服务器可部署。 |
| 176 | `SQLITE-VS-MYSQL.md` | 本地 ~/workspace/marguerite-server-deploy/ | ③ 被真实条件卡住 | — | 卡住：用量账本 SQLite vs MySQL 决策备忘录；决策本身与 MySQL 迁移实现（72c5e274）有关，但部署验证需真实服务器/MySQL 环境。 |
| 177 | `dns-plan.md` | 本地 ~/workspace/marguerite-server-deploy/ | ③ 被真实条件卡住 | — | 卡住：DNS 规划（Cloudflare 免费套餐）；gxggm.com 尚未绑定官网，部署时由 Noah 绑定后才能实施。 |
| 178 | `LIBRS-PATCH.md` | 本地 ~/workspace/marguerite-sprint-7h/librs/ | ① 已实现 | — | 已实现（存疑级）：lib.rs 补丁说明（盘点 A7）；对应提交 836e8f64 已在桥上核实。但 MEMORY 记 Noah 本机另有两处 lib.rs 修复未上桥，两者是否同一批无法在本环境核实，见存疑项。 |
| 179 | `CABIN-FINDING.md` | 本地 ~/workspace/marguerite-website-staging/ | ① 已实现 | — | 已实现：黑色小屋定位结果（第一轮）；小屋已按定位结果落地（df5fb1e5/dbfbb4f1）。 |
| 180 | `CABIN-FINDING-ROUND2.md` | 本地 ~/workspace/marguerite-website-staging/ | ① 已实现 | — | 已实现：第二轮定位（找到了，小屋在品牌片约 11–23 秒）；已落地。 |
| 181 | `WEBSITE-AUDIT.md` | 本地 ~/workspace/marguerite-website-staging/ | ② 现在能实现 | P7 | 官网改版盘点；盘点类，供 P7 参考。 |
| 182 | `research/agent-memory-reasoning.md` | 本地 ~/workspace/guardian-butler/research/ | ② 现在能实现 | P6 | 大管家研究：Agent 记忆与推理；调研类，供 P6 参考。注：该目录不在任务原列举范围内，盘点时顺带发现。 |
| 183 | `research/model-douyin.md` | 本地 ~/workspace/guardian-butler/research/ | ② 现在能实现 | P6 | 大管家研究：模型与抖音；调研类。抖音 video.create 只对党政机关/事业单位开放的结论与之一致，绝不实现自动发布。 |
| 184 | `research/ops-security-console.md` | 本地 ~/workspace/guardian-butler/research/ | ② 现在能实现 | P6 | 大管家研究：运营安全控制台；调研类。 |
| 185 | `workbuddy-research.md` | 本地 ~/workspace/marguerite-ecosystem/ | ② 现在能实现 | P2 | WorkBuddy 生态调研；调研类，供技能花圃 P2 参考。注：该目录不在任务原列举范围内，盘点时顺带发现。 |

## 诚实说明：哪些核实过，哪些没有


**已在桥上核实（2026-11-30 01:25–01:40 PST，GitHub MCP 只读接口）：**
- 桥头：`list_commits`（sha=muse-bridge）头为 `5910c87af2647c49f58e4709da4cb508015abdd2`。
- `docs/design/` 目录清单：135 条（109 个 md + 15 个非 md 文件 + 11 个子目录），子目录逐个读过：harnessmm 5 份 md、multitenant 11 份 md、pixel-prompts 3 份 md、app-shell 1 份 md、app-ui 1 份 md；其余子目录为补丁/原型/证据/图片，未计入设计稿。
- 任务给出的 31 个已知 SHA 逐个用 `list_commits`（sha=短 SHA，perPage=1）核实，全部存在且提交信息与任务描述一致：71878a1b、b6b06c4e、6d5065fa、bd1826e3、d2550b6a、d4a9c159、45076210、f17d9fa0、836e8f64、a28da4c6、04471bd8、a6197c77、9be086c5、de8ccd5e、bf04962e、72c5e274、0648f5a0、dbfbb4f1、df5fb1e5、cad7e78b、674e206f、4127040、c73f6b2、269f5cf、bc78600、2826f7f、1498d4a、56b586f、755e041、5910c87、e6b8157d。
- 关键实现文件逐个核实存在：`webui/src/components/marguerite/` 下 ModesView.vue、McpCatalog.vue、mcpCatalogData.ts、OfficeStudio.vue、CodingWorkspace.vue、VideoCanvas.vue、useVideoGeneration.ts、DollCompanion.vue、MallowPetWindow.vue、BrowserControlPanel.vue、DeviceControlBar.vue、FullAuthorizationToggle.vue、LicenseStatus.vue；`webui/src/views/` 下 MallowPetView.vue、McpView.vue；`server/app/guardian/` 14 个文件；`server/app/main.py`、`server/app/relay.py`；`website/admin/guardian.html`、`website/admin/finance.html`；`website/account/` 9 个 html；`website/usage.html`、`website/account.html`；`workbench/frontend/src/styles/` 下 cloudsea-tokens.css、cloudsea-motion.css、cloudsea-effects.css；`.github/workflows/desktop-installer.yml`（blob a149b76a，220 行）；`website/assets/video/clip-promo-04.mp4`（8,722,209 字节，与 cca0734 记录一致）；`webui/src/views/PetOverlayView.vue` 已 404（鲸鱼娘移除核实）。
- 目标路径 `docs/design/implementation-inventory-2026-11-30.md` 推送前核实不存在，无分歧。

**只读了本地 staging，未核实桥上状态：**
- 本地 55 份独有文档：只读了 `~/workspace/` 下 14 个指定目录（另顺带发现 `guardian-butler/` 与 `marguerite-ecosystem/` 各有本地独有文档，已标注来源），按内容去重（225 份 genuine md → 153 份 distinct，排除 node_modules  junk 与 staging 副本）；其中与桥上同名或同内容的副本未重复计数。
- 本地 55 份中，凡标 ① 者，依据是其对应的桥上实现已核实（如 LIBRS-PATCH.md 对 836e8f64、CABIN-FINDING 对 df5fb1e5），而非本地文件本身在桥上。
- 早期设计稿（2026-10-31 ~ 2026-11-27，共 30 份）与部分 2026-11-30 设计稿：未逐文件 grep 核实是否已有实现，按“设计稿性质 + 未见对应实现提交”归入 ② P7；实施工人开工前必须先 grep 核对，避免重复造轮子。
- 三份桥上小文档正文未读到（`get_file_contents` 对文本文件只返回“下载成功”提示、不回显内容）：2026-11-27-hardcoded-baseline-prune.md、design-docs-decision-2026-11-30.md、liquid-glass.md；已在总表注明，暂归 ② P7。
- 以下只核实了文件存在、未逐行核对内容：`server/app/main.py`（MySQL 分支内容）、`commerce-i18n-keys` 自述的六个 locale 文件、CI workflow 实际跑通结果、Mallow 15 态目视验收、Rust 编译、仓库级 typecheck/全量门禁。

**核实方法偏差说明（重要）：**
- 任务清单把 2826f7f（Trae/协作方舟）、1498d4a（积分计费）、56b586f（财务系统）、755e041（运营管控）列为“已知的已实现批次”。逐个核实后：这 4 批交付的是设计文档（755e041 另含后台/个人中心页面与 5910c87 另含大管家骨架），**产品实现代码并未落地**（方舟 Skill 系统、计费接线、财务账本、规则引擎均待做）。按任务①定义（实现代码已在桥上），这 4 批的设计稿改入 ②（P1/P3/P4/P5），而非照抄进 ①；页面与骨架已落地的部分（admin-personal-center、guardian-butler-design/landing）仍归 ①。
- 同理：relay-credits-pricing 只出模型与计算器、未改产品代码，归 ② P3；financial-system/data-model 只出设计、未改产品代码，归 ② P4。

## 盘点中发现的存疑项


1. **lib.rs 两处修复是否同一批**：MEMORY 记 Noah 本机有两处 lib.rs 修复未上桥（有丢失风险）；桥上 836e8f64（approval_decide、task_overlay_create）已核实存在，本地 LIBRS-PATCH.md 自述为盘点 A7。两者是否同一批、本机修复是否另有内容，本环境无本机访问权限，无法核实。须 Noah 或 Windows 本机比对。
2. **model-forwarding/DECISION.md 在桥上不存在**：relay.py 多处引用它，但桥上无此文件；本地有两版 model-forwarding 设计（桥上版与 delegated 修订版），差异未逐字核对。工人实现转发/混淆前须先对版并补 DECISION.md。
3. **后台个人中心页数**：755e041 宣称个人中心 10 页，桥上 `website/account/` 实数 9 个 html（achievements、credits、index、notifications、profile、security、settings、subscription、works）。差 1 页的原因未查（可能把根目录 account.html/usage.html 计入，或漏推一页）。
4. **commerce-i18n-keys 落地未逐文件核对**：文档自述已补进六个 locale 文件，本盘点未逐个打开 locale 文件核对；另 commerce-gaps 记 license.status 的 ja/fr/de/es 仍缺键，两处说法需对表。
5. **design-docs-decision / liquid-glass / hardcoded-baseline-prune 正文未读到**：见诚实说明，分类暂定，工人须先读正文再定。
6. **早期设计稿可能已有部分实现**：30 份早期设计稿未逐份 grep 核实；其中 2026-11-09-generative-video-acceptance-loop、2026-11-10-mcp-current-state-gap-and-landing、2026-11-25-code-work-modes、2026-11-25-megvideo-workflow 与已实现项（视频生成接线、McpCatalog、ModesView）主题重叠，可能已有部分覆盖，须工人开工前核对。
7. **鲸鱼移除 core 死后端未删**：core pet.* RPC 是死后端未删（与单测、pet_v2 纠缠），待 Windows cargo check 通过后再删；本表未将其单列为设计稿，因无对应设计文档。
8. **第 4 支视频与素材链接时效**：mp4 已上桥（cca0734），无过期问题；但 project-assets 登记的 6 张素材与 App 5 张图的 Muse 存储链接均于 2026-12-02 过期，过期后 Noah 本机若未下载将无法取回。
9. **is-a.dev PR #63520 预览链接已失效**：仓库改私有后 GitHub Pages 停用，PR 预览链接（kljyouth1.github.io/Marguerite）已 404；维护者若因此卡住，须等脱敏的新公开仓库上线后再指过去。
10. **仓库级验证全部未跑**：typecheck、单测、架构守卫、全量门禁、Rust 编译、真机目视验收均未在本环境跑过（按 Noah 要求，只管做完，验证清单见 `~/workspace/marguerite-windows-checklist.md`，最后与安装包一起交给他）。本表 ① 类结论只代表“实现文件已上桥”，不代表“已验证通过”。

## 不计入本表的本地文件（排除规则）


- 测试脚手架与测试报告：各目录 TEST-REPORT.md、harness、node_modules（712 份本地 md 中约 487 份为 node_modules 内 README/LICENSE/CHANGELOG，已排除）。
- 推送过程文件：staging-batch*-MAPPING.md、SPRINT-PUSH-PLAN.md、BATCH-14-CHECKLIST.md、DIVERGENCE-REPORT.md、.divergence-tables.md、MERGE-REPORT.md、MAINPY-REPORT.md、ACCEPTANCE.md、SPRINT-REPORT-2026-11-30.md、INSTALLER-CI-REPORT.md、IMPLEMENTATION-REPORT.md。
- 与桥上同名/同内容的 staging 副本（约 100 份副本）：只计桥上版一次。
- 桥上非 md 文件：3 个 schema JSON、2 个 SQL、3 个 py、1 个 sh、1 个 txt、1 个 patch、1 个 html、2 个 snippet、open-problem-board.json；其中 pricing-calculator.py 与 guard-contract-v1.sql 等作为配套文件在相关行中引用。
- 桥上 `docs/design/` 11 个子目录中非设计稿内容：full-authorization-patches、model-forwarding-patches、packs-execute-patches（补丁文件）、prototypes（原型 html）、ui-audit-evidence（截图证据）、assets（子目录）、app-shell/capabilities 与 tauri.mobile.conf.json。

---
盘点完成时间：2026-11-30（PST）。盘点员只盘点、不实现；实施由别的工人按“② 类按 7 个优先级分组”领任务。
