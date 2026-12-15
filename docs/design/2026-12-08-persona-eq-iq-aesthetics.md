# 人格 EQ / IQ / 审美三维配权设计

> 本文是十板块多轨改造 Track F（板块 8）的交付物。
> 关联：[`../audit/2026-12-08-persona-experience-stock-audit.md`](../audit/2026-12-08-persona-experience-stock-audit.md)
> 与 [`../audit/2026-12-08-kb-brain-upgrade.md`](../audit/2026-12-08-kb-brain-upgrade.md)。

## 0. 口径

| 标记 | 含义 |
|---|---|
| 【事实】 | 本轮经仓库实读核到的现状 |
| 【设计】 | 本文提出的取舍，尚未实现 |
| 【待确认】 | 需产品或用户拍板，不阻塞其余条目 |

**本文不含任何「已实现 / 已通过」声明。** 实现完成的唯一凭据是 `bash scripts/verify.sh --clean --all`
全绿（每条 `[PASS]` + exit 0）；`[SKIP]` 不计通过。

## 1. K1 / K2 定义与 K1→K5 顺序

来源为用户提供的《融合 LumiMax 与 marguerite 打造企业级 AI 工作台》文档（仓库外文件，本文不给链接）。

| 代号 | 定义 | 本仓库落点 |
|---|---|---|
| K1 | 证据锚点：每条结论可点回原文；库里没有就明确说没有 | `kb.evidence.get`；`core/src/kb/hybrid.rs` 既有「citation 为空不得伪造 `kb://`」纪律 |
| K2 | 编译式知识卡：自动整理、跨文档串联、多 Agent 共用 | `core/src/kb/knowledge_card.rs` 的 `anchors` / `contradictions` 字段 |
| K3 | 可溯源问答与时间线 | `core/src/kb/timeline.rs`（`citation()` 给证据时间而非回答时间） |
| K4 | 生产 MCP | `core/src/mcp/` 家族；受 `scripts/check-mcp-honesty.py` 约束 |
| K5 | APP / 桌面 / 官网联动 | 见 [`2026-12-08-work-mode-opc.md`](2026-12-08-work-mode-opc.md) 的遥控链路 |

**顺序不可跳**：K1 是 K2 的输入（无锚点则知识卡不可信），K2 是 K3 的载体，K3 的引用又回到 K1。
K4/K5 建立在 K1–K3 之上，不做平行推进。

## 2. 现状地基【事实】

人格能力**已存在并接线**，本板块是扩展而非新建：

| 面 | 路径 |
|---|---|
| 协议声明 | `core/src/gateway/protocol.rs` 的 `session.persona.get/set/clear` |
| 实现 | `core/src/gateway/persona_rpc.rs`、`core/src/model/persona.rs` |
| 前端 API | `webui/src/api/sessionPersona.ts` |
| 前端组件 | `webui/src/components/chat/AgentPersonaBadge.vue`、`webui/src/components/settings/SessionPersonaPanel.vue` |
| 展示派生 | `webui/src/composables/chat/personaDisplayName.ts` |
| 已有单测 | `AgentPersonaBadge.test.ts`、`personaDisplayName.test.ts`、`useChatRouterDecisionRuntime.persona.test.ts` |

**不新造人格运行时层**（被否决方案：重复造第二套会产生双真相源）。
三维配权作为 **prompt 组装层的一个 layer + 技能 frontmatter 扩展字段**落地。

## 3. 三维动态配权【设计】

### 3.1 维度语义

| 维度 | 高位含义 | 低位含义 |
|---|---|---|
| IQ（逻辑） | 强推理、强验证、容忍长链路 | 快速直觉、容忍近似 |
| EQ（共情） | 换位思考、情绪承接、关系维护 | 直给结论、不处理情绪 |
| 审美 | 表达质感、形式与节奏、呈现取舍 | 只求信息正确 |

### 3.2 场景→配权表（初值，需产品校准）

| 场景 | IQ | EQ | 审美 | 关键约束 |
|---|---|---|---|---|
| 工程排错 | 高 | 低 | 低 | 强验证；结论必须带可复现步骤 |
| 代码审查 | 高 | 低 | 中 | 意见对事不对人 |
| 情感沟通 / 礼物约会 | 中 | 高 | 高 | 纳入天气、预算、换位思考 |
| 文案与对外表达 | 中 | 中 | 高 | 不得出现收益承诺类措辞 |
| 数据分析与回测 | 高 | 低 | 低 | 沿用研究免责声明 |

### 3.3 配权来源与优先级

1. **显式设置**：`session.persona.set` 传入的维度值（用户显式意图，最高优先）。
2. **技能 frontmatter**：技能声明自身场景维度，作为该技能激活时的默认值。
3. **意图推断**：复用 `webui/src/composables/skills/skillScenes.ts` 既有机械规则
   （触发词标记 + `RECOMMENDED_MIN_PROMPT_CHARS` + `CURATED_EXTERNAL_SKILL_PREFIXES`），**不新造分类器**。
4. **会话默认**：人格档案的静态默认值。

**不得**引入第二个分类器：Skill 场景表与 `skillScenes.test.ts` 会从 `skills/*.yaml` 重算比对，
另造一套必然造成漂移。

### 3.4 验收判据

| 判据 | 说明 |
|---|---|
| 显式优先 | 显式设置与推断冲突时，显式设置生效（负例：推断不得覆盖显式值） |
| 技能覆盖会话默认 | 技能 frontmatter 维度覆盖会话默认，但不覆盖显式设置 |
| 可回读 | `session.persona.get` 回读三维值与实际生效值一致，不得只回读设置值 |
| 清空回落 | `session.persona.clear` 后三维回落会话默认，不残留上一次场景值 |
| 不越界 | 三维配权**不得**改变权限、不得改变工具白名单、不得改变审批要求（负例三条） |
| 六语 | 新增文案六语 locale 同批；`zh-Hans` 值不得与 `en` 完全相同且含拉丁字母 |

## 4. 恋爱军师二选一【待确认】

现状【事实】：两套并存，且 `skillScenes.ts` 两个都登记为 `writing` 场景。

| 技能包 | references | 门禁 | 脱敏黑名单 |
|---|---|---|---|
| `skills/relationship-coach/` | 4 个（含 12 场景 `scenarios.md`） | 有 | 有 |
| `skills/love-strategist/` | 3 个 | 无 | 无 |

**建议**：保留 `relationship-coach`（有门禁 / 12 场景 / 脱敏），把 `love-strategist` 的增量内容并入后移除。

**该项属写操作且含删除，需用户确认后才执行**（计划 §17 第 5 条）。

执行时的连带改动（缺一即漂移）：
1. 合并增量内容进 `relationship-coach/`，且**不得**在其中出现 `love-strategist` 字样
   （`scripts/check-relationship-coach-skill.py` 的 `FORBIDDEN_PATTERNS` 会判红）；
2. 同步改 `skillScenes.ts` 与 `skillScenes.test.ts`（否则单测从 `skills/*.yaml` 重算比对必然漂移）；
3. 在 `scripts/change-ownership.json` 登记被删文件与被改文件。

## 5. LumiMax「八项 benchmark 最高」【设计】

来源性质：厂商自测 / 媒体转述，**无独立复现**。

**判据**：不得作为官网宣传。若确需使用，必须：
1. 自测复现，并把证据落到 `docs/design/assets/website/`；
2. 证据 mtime 必须新于页面（`check-website-authority.py --require-evidence` 只认证据比页面新）；
3. 全称断言需在 5 行内附边界说明（`scripts/check-universal-claims.py`）。

未满足上述三条时，官网与文档一律不出现该表述。

## 6. 可执行判据登记

「可点回原文」「跨文档串联」这类表述若无可执行判据，就是主观宣称。
计划要求把判据登记进 `scripts/doc-claim-contracts.json`（复用既有合同机制，**不新写门禁脚本**）。

| 宣称 | 可执行判据 |
|---|---|
| 结论可点回原文 | `KnowledgeCard.anchors` 非空时每条锚点可解析；空锚点不得渲染成 `kb://` 链接 |
| 库里没有就说没有 | 空检索返回 absent 态而非 0 条断言（沿用 `webui/src/stores/vm.ts` 的 absent 范式） |
| 跨文档串联 | 关系图与时间线索引分库存储，查询可返回来源文档 id |
| 矛盾可见 | `contradictions` 字段在渲染层可见，不得只取其一 |

## 7. 不做什么

- **不新造人格运行时层**：扩展既有 `session.persona.*`，作为 prompt 组装层的一个 layer。
- **不新造意图分类器**：复用 `skillScenes.ts` 既有机械规则。
- **不让三维配权影响权限面**：权限、工具白名单、审批要求与配权完全解耦。
- **不把 LumiMax benchmark 写进官网**（见 §5）。
- **不在 `skills/relationship-coach/` 内出现 `love-strategist` / `DeepSeek` / `豆包` / 盘符路径 / `sk-` / 学校名**。
- **不在未确认前删除 `love-strategist`**（§4）。

## 8. 开工纪律

- 本文任何「已实现/已通过」声明，必须先过 `bash scripts/verify.sh --clean --all` 全绿 + exit 0。
- 退出码不得经管道取：`> <log> 2>&1; echo NAME_EXIT=$?`。
- 新增 `docs/design/` 文件属于 `scripts/change-ownership.json` 的 `scope`，须逐条登记归属与证据。
- 工作区长期有未提交改动：`git checkout` / `restore` / `stash` 一律禁止；撤销只能用编辑法或 `git show HEAD:<path>` 手工比对。
- 六语 locale、RPC 契约表、归属清单由台账官单轨串行合并，其他轨只提交待登记清单。
