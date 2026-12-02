# 早期设计稿分流清单（2026-11-30 P7）

- 范围：盘点表 `implementation-inventory-2026-11-30.md` P7 一节的 86 份。
- 方法：盘点表逐行依据 + 本地已知的 248 条已推路径（27 份
  `.muse-github-snapshot-sync.json` 汇总）grep 核对。
- **方法局限（诚实说明）**：GitHub MCP 在本次任务中途返回 429
  （too many requests），按速率限制规则不得重试——桥上正文未能逐份
  重读。本表 verdict 分三档：**A**（盘点已核实 + 已推路径可查）、
  **B**（仅盘点表依据）、**C**（暂定，须在实施前重读正文并 grep 核对）。
  C 档的“可实现”只是按标题与盘点依据的分流建议，不是已核实的结论。
- 本任务只做分流，不全量实现；每份一句话：做什么、放哪条线。

## 分流总览（C 档暂定，合计 86 = 盘点表 P7 一节原数）

| 去向 | 份数 |
|---|---|
| 本批已实现（Qoder 四份，见 `qoder-implementation-2026-11-30.md`） | 4 |
| 已实现 / 部分实现（有 A/B 依据） | 19 |
| 调研 / 盘点 / 复盘 / 审计类（不产生代码，列为参考） | 24 |
| 真正可实现、未被其他线覆盖（列入下表各线） | 38 |
| 被真实条件卡住 | 1 |
| 作废 | 0 |

## 1. 已实现 / 部分实现（19 份）

| 设计稿 | 结论与依据 |
|---|---|
| `2026-11-04-license-channel-contract.md` | 部分实现（B）：`LicenseStatus.vue` 已推；`license.status` 的 ja/fr/de/es 仍缺键，契约落地待做 → P7 后续。 |
| `2026-11-06-multitenant-quality-harness.md` + `multitenant/` 11 份 | 部分实现（A）：`server/app/multitenant/db.py` 已推（72c5e274，MySQL 迁移批）；设计系列本身未实现，`04-quota-ledger` 须与积分计费 P3、财务账本 P4 对表，`05-payments` 另受商户号条件卡住，`09` 须 Postgres 真实环境 → P3/P4 对表后做。 |
| `2026-11-09-generative-video-acceptance-loop.md` | 部分实现（B）：视频生成接线已推（d4a9c159）+ 本批视频管线（调性→分镜→生成）已落地确认流程；验收环的 schema JSON 与评分/硬故障门待对表接入 → 视频线。 |
| `2026-11-10-mcp-capability-plane.md` | 部分实现（B）：McpCatalog 只覆盖目录一角，能力面本身未逐项核对 → P7 后续。 |
| `2026-11-10-mcp-current-state-gap-and-landing.md` | 部分实现（B）：部分缺口已由 McpCatalog / MCP 授权落地，其余未核对 → P7 后续。 |
| `2026-11-25-code-work-modes.md` | 部分实现（A）：ModesView 接线已推（71878a1b）；其余内容未逐项核对 → P7 后续。 |
| `2026-11-25-megvideo-workflow.md` | 部分实现（A）：视频生成接线已推（d4a9c159）+ 本批视频管线；其余待做 → 视频线。 |
| `toolchain-detection-2026-11-30.md` | 部分实现（A）：`toolchain_probe` 已推（a6197c77）；其余接线未逐项核对 → P7 后续。 |

## 2. 调研 / 盘点 / 复盘 / 审计类（24 份，不产生代码）

| 设计稿 | 结论 |
|---|---|
| `MUSE-AI-DESIGN-REF.md`（本地） | 调研类，供 App 与桌面端三模式界面借鉴。 |
| `GAP-AUDIT.md`（本地） | 盘点类，本文档本身无需“实现”，列为参考。 |
| `INSPIRATION.md`、第二轮 `SKILLS-AGENTS-QUALITY-AESTHETICS.md` | 调研类（第一、二轮）。 |
| 第三轮 `round3/A-agents-models`、`B-ecosystem-business`、`C-control-automation`、`D-competitors`、`E-creation-dev`、`F-pet-memory`、`G-math-inspiration`、`ROUND3-SUMMARY.md`、`ROUND4-CHINA-COMPETITORS.md`（9 份） | 调研类；其中 Qoder 第 5 轮的 4 份落地设计稿已在本批实现。 |
| `round5/QODER-INSPIRATION.md` | 调研类（第 5 轮）；4 份落地设计稿已在本批实现。 |
| `REVIEW.md`、`working/closed-loop.md`、`working/differentiation.md`、`working/head-verification.md`、`working/inventory.md`（本地，5 份） | 复盘 / 核查类，供 P7 参考（本盘点为新版，以盘点表为准）。 |
| `WEBSITE-AUDIT.md`（本地） | 盘点类，供 P7 参考。 |
| `commerce-gaps-2026-11-30.md` | 缺口清单类：两处“接口不存在”已过时（用量 API 已实现，04471bd8）；清单本身待更新后逐项清缺口 → P3/P4 对表。 |
| `2026-11-09-conversation-page-audit.md`、`2026-11-15-improvement-plan.md`、`ui-overlap-audit.md` | 审计 / 改进清单类：须逐项核对指出的问题是否已修，未核对前不算实现 → P7 后续逐项销账。 |

## 3. 真正可实现、未被其他线覆盖（38 份，每份一句话）

### 归 P1 协作方舟（6 份）

| 设计稿 | 做什么 |
|---|---|
| `2026-11-06-decision-reuse-refactor.md`（C） | 决策复用重构：把决策记录做成可复用资产，进方舟 Skill 系统。 |
| `2026-11-09-cluster-role-and-write-domain.md`（C） | 集群角色与写域：多智能体协作时的角色分工与写权限，进方舟。 |
| `2026-11-09-task-workbench-ia.md`（C） | 任务工作台信息架构：方舟的工作日志与进度面板的信息结构。 |
| `2026-11-15-agentic-infra-feedback.md`（C） | Agent infra 反馈环：与 Harness 归因回传对表后进方舟。 |
| `2026-11-16-workbench-workspace-ia.md`（C） | 工作区信息架构：方舟工作区结构，须与方舟落地计划对表。 |
| `2026-11-06-harnessmm-integration-plan.md` + `harnessmm/01–05`（C，6 份计 1 行） | Harnessmm 集成：与本批 Harness 五段式对版，决定合并还是并行；`04` 含 Rust，验证须 Windows 编译。 |

### 归 P2 技能花圃（3 份）

| 设计稿 | 做什么 |
|---|---|
| `2026-11-09-capability-recall-and-selection.md`（C） | 能力召回与选择：花圃 Skill 检索与选择逻辑。 |
| `2026-11-09-experience-to-product.md`（C） | 经验沉淀为产品：与花圃 Skill 沉淀、Harness Archive 段对表。 |
| `2026-11-10-reference-pattern-adoption.md`（C） | 参考模式采纳：先读正文，采纳的模式进花圃模板库。 |

### 归 P3 积分计费 / 中转线（2 份）

| 设计稿 | 做什么 |
|---|---|
| `model-forwarding-decision-2026-11-30.md`（B） | 模型转发裁决：L2/L3 指纹混淆 Noah 已明确必须实现；先对版（桥上版 vs delegated 修订版）并补 `model-forwarding/DECISION.md`（relay.py 引用但桥上不存在）。 |
| `model-forwarding-design-2026-11-30.md`（B） | 模型转发/指纹混淆实现：relay.py 已上桥，转发与混淆逻辑按本文档实现；验证须真实模型转发链路。 |

### 归 P6 大管家（2 份）

| 设计稿 | 做什么 |
|---|---|
| `2026-10-31-memory-provenance.md`（C） | 记忆溯源：与大管家 memory 三层 + 检索对表，补溯源记录。 |
| `2026-11-25-cognitive-control-plane.md`（C） | 认知控制面：与大管家 orchestrator 对表后落地。 |

### 归视频线（2 份）

| 设计稿 | 做什么 |
|---|---|
| `pixel-prompts/00-foundations.md`、`01-layers-and-occlusion.md`、`gaps.md`（C，3 份计 1 行） | 像素提示词：与视频管线/角色一致性对表，缺口逐项补。 |
| `2026-11-09-generative-video-acceptance-loop.md` 剩余部分 | 见 §1：验收环 schema 与评分/硬故障门接入本批视频管线。 |

### 归 P7 后续（17 份）

| 设计稿 | 做什么 |
|---|---|
| `2026-10-31-attention-first-workbench.md`（C） | 注意力优先工作台：先读正文拆任务，可能与 ModesView/三模式部分重叠。 |
| `2026-11-03-sparse-routing.md`（C） | 类脑稀疏路由：研究性强，先读正文评估是否进 Harness/模型路由。 |
| `2026-11-06-wiring-and-calibration-increment.md`（C） | 早期接线增量：逐项核对是否已被后续接线覆盖，剩下的补齐。 |
| `2026-11-09-workbench-capability-surface.md`（C） | 工作台能力面：与 McpCatalog/能力面核对后补缺口。 |
| `2026-11-11-sandbox-runtime-zero-download.md`（C） | 沙箱运行时：与脚本批处理沙箱规则、设备控制沙箱×审批对表。 |
| `2026-11-15-agent-overlay-and-phases.md`（C） | Agent 覆盖层：部分思想已由 useAgentControl/任务卡片体现，读正文核对剩余。 |
| `2026-11-27-hardcoded-baseline-prune.md`（C） | 硬编码基线清理：824 字节小文档，盘点未能读到正文，先读再定。 |
| `design-docs-corrections-2026-11-30.md`、`design-docs-decision-2026-11-30.md`、本地 `delegated/design-docs/CORRECTIONS.md`、`DECISION.md`（B/C，4 份计 1 行） | 设计稿纠错：先读 DECISION 裁决原则，再逐条执行纠错。 |
| `liquid-glass.md`（C） | 液态玻璃视觉：盘点未能读到正文；App 云海改版（269f5cf）已有玻璃质感相关实现，须核对是否重复。 |
| `session-asset-architecture.md`（C） | 会话资产架构：与 Harness 产物登记、记忆系统对表后落地。 |
| `website-authority.md`（C） | 官网权威相关：盘点未细读正文，先读再定。 |
| `app-shell/mouse-cluster-integration.md`（B） | 鼠标集群集成：代码可写，验证须真机/多设备。 |
| `app-ui/DESIGN.md`（C） | App UI 设计：未核实实现状态；App 云海改版已推（269f5cf），可能部分覆盖，须核对。 |
| `2026-11-04-license-channel-contract.md` 剩余部分 | 见 §1：license.status 缺键补齐与契约落地。 |
| `2026-11-10-mcp-capability-plane.md`、`2026-11-10-mcp-current-state-gap-and-landing.md` 剩余部分 | 见 §1：能力面逐项核对、剩余缺口清掉。 |
| `2026-11-25-code-work-modes.md` 剩余部分 | 见 §1：ModesView 接线之外的内容逐项核对。 |
| `toolchain-detection-2026-11-30.md` 剩余部分 | 见 §1：toolchain_probe 之外的接线逐项核对。 |
| 本地 `delegated/model-forwarding/docs/design/model-forwarding-design-2026-11-30.md`（修订版） | 与桥上版对版后再实现（见 P3 两行）。 |

## 4. 被真实条件卡住（1 份）

| 设计稿 | 卡住原因与解卡条件 |
|---|---|
| `2026-11-09-local-inference-placement.md`（B） | 本地推理部署：代码可写，验证须下载真实模型文件；Noah 定模型与部署方式后做。 |

## 5. 作废（0 份）

本次分流无作废项。唯一“绝不实现”项（抖音 video.create 官方自动发布）
属于 P6 大管家线，不在 P7 的 86 份内。
