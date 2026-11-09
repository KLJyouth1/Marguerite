# 前沿模型接续审计：玛格丽特能不能接住下一代模型

- 日期：2026-11-07
- 范围：模型接入层（档案 / 上下文 / 输出 / 思考档 / 多模态 / 成本）、输入框交互、记忆与编排、团队协作、官网与商业站位
- 方法：公开情报核实 + 本机静态取证 + 可重复审计脚本
- 边界：**没有**对任何厂商 API 发真实请求，**没有**跑完 `scripts/verify.sh --clean --all`；下文把「已复验」「仅静态取证」「未验证」分开写

---

## 0. 结论先行

1. **“接不住新一代模型”的主因不是模型不够强，而是本机档案把输出预算锁死在 4K。**
   7 个已声明 1M 上下文的旗舰档案，`max_tokens` 只有 2,048–4,096；而自适应档本身想要 160K–384K。
   结果是：1M 文档读得进，长答案、长代码、长报告写不出。这是本轮修掉的 P0。
2. **草稿丢失已经是旧问题，不是当前缺陷。**
   `webui/src/composables/chat/useChatDraftPersistence.ts` 已按会话把输入框文本写入 `localStorage`，
   切换会话/刷新会恢复；该文件明确只覆盖文本，不覆盖附件与待发队列。真正还缺的是**附件/待发队列的保全**。
3. **“1M 开不了”是入口问题，不是引擎完全没能力。**
   引擎 `context_window_tokens()` 已经按「会话覆盖 → active 模型档案 → 64K 默认」解析；
   `sessions.patch` 也支持 `contextWindow`。但入口藏在 `SessionInspectDrawer`，输入框没有“当前窗口/来源/一键激活”，
   用户感知就是“开不了”。
4. **前沿情报需要校正：GLM-5.5 目前是未证实爆料。**
   公开可查的是 GLM-5.3（2026-08-14，1M 上下文 / 128K 输出 / Low·High·Max）、
   Qwen3.8-Flash-Next（Qwen4 架构预览，2026-08-27）、Claude 5.5 系（2026-09）、
   DeepSeek V4.1 Flash（2026-09-10）、Gemini 4（2026-10-01 报道，限可信机构）。
   “智谱 5.5 / 32B·122B·256B / RSI / 16G 4bit”没有可核验来源，不能写进能力表或对外文案。
5. **竞争不是“功能更多”，而是“执行契约更可信”。**
   Qoder 已有 40+ 连接器、70+ 插件、20K+ 技能、长期记忆、权限分级；Trae 已有三栏、Worktree、移动端远控、语音讨论。
   玛格丽特硬拼生态数量必输；可赢的是**本地优先 + 全链路回执 + 多入口（CLI/TUI/桌面/Web）+ 可审计的副作用**。

---

## 1. 情报核实（截至 2026-11-07）

| 型号 | 公开状态 | 上下文 | 输出 | 思考档 | 价格口径 | 可信度 |
|---|---|---|---|---|---|---|
| GLM-5.3 | 2026-08-14 发布 | 1M | 128K | Low / High / Max | 输入 ¥8 / 输出 ¥28 / 缓存 ¥2 每 M | 官方 + 研报 |
| DeepSeek V4.1 Flash | 2026-09-10 发布 | 1M | 未公布 | High / Max（报道口径） | 峰谷定价，闲时约为高峰半价 | 官方 |
| Claude Sonnet 5.5 | 2026-09-28 发布 | 1M 原生 | 128K | Max effort | $2 / $10 每 M | 官方 |
| Claude Opus 5.5 | 2026-09-22 发布 | 1M | 128K | Max effort | $5 / $25 每 M | 官方 |
| Gemini 4 | 2026-10-01 报道，限可信机构 | 未公布 | 1M | 未公布 | 优惠 $2/$10，后续 $4/$20 | 券商纪要 |
| Qwen3.8-Flash-Next | 2026-08-27 开源预览 | 1M | 未公布 | 未公布 | 开源 | 官方模型卡 |
| 智谱 5.5 / 32B·122B·256B / RSI | **检索不到** | — | — | — | — | **未证实爆料** |

对产品的直接含义：

- **上下文已不是稀缺项，输出与“有效上下文”才是。** 1M 窗口 + 4K 输出等于只买了一半。
- **思考档正在从“开/关”变成“Low/High/Max”的产品面。** 工作台必须能解释“这个模型支持哪几档、当前档位落到什么 wire 值”。
- **价格从单一定价变成峰谷/缓存/促销多轨。** 成本路由不能只看 `cost_per_m_in/out` 两个静态数。
- **模型 ID 的版本写法不统一**（`glm-5.3`、`deepseek-v4.1-flash`、`claude-sonnet-5-5`）。档案层必须有归一与校验，不能靠人肉。

---

## 2. 本机取证：六层接续面

### 2.1 档案层：25 个 profile，但缺两款关键型号

`core/src/model/seed_models.json` 是随仓库发布的种子档案，`seed_revision=5`。本轮前：

- 已有 GLM-5.3、DeepSeek V4 Pro/V4 Flash/V4.1 Flash（标签）、Claude Sonnet 4.6 / Opus 4.7 / Haiku 4.5、GPT-5.5、Gemini 2.5。
- 缺 Claude 5.5 系、Gemini 4、Qwen4 预览。
- `deepseek-flash` 的标签写“DeepSeek V4.1 Flash”，实际发送的 `model` 却是 `deepseek-flash` —— 与公开型号名不一致，真实请求很可能 404。

### 2.2 上下文层：引擎已按模型窗口解析，入口不够显眼

`core/src/agent/turn_budget.rs` 的 `context_window_tokens()` 解析顺序：

1. `MARGUERITE_CONTEXT_WINDOW_TOKENS` 显式覆盖；
2. 会话台账 `context_window`（`sessions.patch` 可写，1M 走这里）；
3. `models.json` active 档案的 `context_window`；
4. 默认 64K。

所以“引擎只会 64K”这个判断不成立。真正的问题是：**用户不知道当前窗口是多少、来源是什么、怎么把 1M 打开**。
`SessionInspectDrawer` 有输入框，但入口在会话检查抽屉，不在输入框。

### 2.3 输出层：P0，已修

`core/src/model/llm.rs::with_adaptive_profile`：

```rust
let declared_output = self.config.capability.context.max_output_tokens;
self.config.max_tokens = if declared_output > 0 {
    p.max_tokens.min(declared_output)
} else {
    p.max_tokens
};
```

自适应档 `p.max_tokens` 是 160K/384K，但 `declared_output` 来自档案的 `max_tokens`。
档案写 4,096，`min()` 就把输出锁死在 4,096。这不是“模型不行”，是档案把模型阉了。

本轮把已声明 1M 上下文的旗舰输出预算改成：

| profile | 旧 | 新 |
|---|---:|---:|
| `deepseek-v4-pro` | 4,096 | 131,072 |
| `deepseek-flash`（V4.1 Flash） | 4,096 | 65,536 |
| `openai-gpt-5-5` | 4,096 | 131,072 |
| `anthropic-claude-sonnet-4-6` | 4,096 | 65,536 |
| `anthropic-claude-opus-4-7` | 4,096 | 65,536 |
| `zhipu-glm-5-3` | 4,096 | 131,072 |
| `zhipu-glm-5-3-flash` | 2,048 | 65,536 |

同时把 DeepSeek V4.1 Flash 的 wire id 修为 `deepseek-v4.1-flash`，并新增
`anthropic-claude-sonnet-5-5`、`anthropic-claude-opus-5-5`（1M / 128K / Max，价格 $2/$10 与 $5/$25）。

**风险声明：** 这些是“不超过公开上限”的保守值，但没有对每家 API 发真实请求验证。上线前应各做一次
`max_tokens=1` 的连通性探针 + 一次 `max_tokens=32768` 的真实请求，确认不返回 400。

### 2.4 思考档层：滑轨能发，但不知道模型支不支持

- 前端 `webui/src/types/effort.ts` 把 `off/normal/deep/max` 映射到 wire `null/low/medium/high`；
- `chat.send` 接受 `reasoningEffort`，`with_adaptive_profile` 再落到 `config.thinking`；
- 后端对未知 provider 会安全降级为“只做本地 max_tokens 自适应”。

问题在**能力事实缺失**：档案只有 `max_reasoning`，没有“支持哪几档”；前端没有按模型禁用/解释滑轨。
用户把滑轨拉到 Max，模型只认 High 或完全不认，界面没有任何提示——这就是“摆设感”的来源。

### 2.5 多模态层：声明落后于型号

GLM-5.3 是纯文本（档案写 `image:false`，正确）；GLM-5.3-Flash 档案写 image/video，需以官方模型卡复核。
Claude 5.5 系已补 image。Gemini 4 / Qwen4 预览未接入，暂不声明。

### 2.6 成本层：静态单价不够

现有档案只有 `cost_per_m_in` / `cost_per_m_out`。DeepSeek V4.1 Flash 是峰谷价，GLM 有缓存命中价（¥2/M），
Claude 有缓存读 $0.2/M。**没有 `cache_read`、`peak/offpeak`、`promo_until` 字段，成本路由一定算错。**
这不是“以后再说”，是会在长会话里直接烧钱的缺陷。

---

## 3. 可重复审计：`scripts/model-intake-audit.py`

新增两个文件：

- `scripts/model-intake-frontier.json`：人工核实的前沿型号基线，逐条带 `confidence` 与来源；
- `scripts/model-intake-audit.py`：只读本机档案，输出覆盖矩阵与 P0/P1/P2，`--strict` 有 P0 即退出 1。

修复前基线：

```
P0=7 · P1=5 · P2=0 · INFO=1
- OUTPUT_STARVATION ×7（1M 上下文 + 2K/4K 输出）
- MODEL_NOT_CONFIGURED ×5（Claude 5.5 ×2、DeepSeek V4.1 Flash、Gemini 4、Qwen4 预览）
```

修复后复验：

```
P0=0 · P1=2 · P2=0 · INFO=1
- MODEL_NOT_CONFIGURED: gemini-4
- MODEL_NOT_CONFIGURED: qwen4-preview
- INFO: glm-5.5 未证实爆料
```

复验命令：

```bash
python scripts/model-intake-audit.py --strict
```

退出码为 0 表示无 P0。它**不联网**，所以只能证明“档案自洽 + 覆盖已知型号”，不能证明“厂商 API 真接受”。

---

## 4. 仍然存在的缺陷（按优先级）

### P0 · 输入框没有“1M 真激活”入口

现状：`sessions.patch` 支持 `contextWindow`，`SessionInspectDrawer` 有入口，但输入框只显示 `used/window` 的只读表。
用户必须离开对话、打开会话检查、手填数字，才知道自己有没有 1M。

验收标准：

- 输入框底栏出现“窗口”胶囊：显示 `已用 / 生效窗口`、来源（会话覆盖 / 模型档案 / 引擎默认）；
- 当模型档案声明 1M 且当前生效窗口小于 1M 时，显示“激活 1M”按钮；
- 点击后调用 `sessions.patch`，成功后用 `usage.status.contextWindowTokens` 复读确认，而不是只弹 toast；
- 模型不支持 1M 时不显示按钮，显示“该模型未声明 1M”，不造假。

### P0 · 思考档必须按模型事实禁用与解释

现状：滑轨永远可拖；`max_reasoning` 只用于路由，不用于输入框。

验收标准：

- 档案增加 `effort_levels`（如 `["low","high","max"]`）；
- 模型未知 → 滑轨可用但标注“未知，按 provider 默认”；
- 模型明确不支持 → 滑轨禁用并给出原因，不发送 `reasoning_effort`；
- 每次改档，popover 显示实际 wire 值（`low/medium/high`）与“仅下一轮生效”。

### P0 · 技能 / MCP / 插件不能内联引用

现状：`ComposerMentionPopover` 只加载 `context.references`（文件/目录/规则/历史会话）+ 专家/智能体；
`core/src/gateway/context_refs.rs` 对 `skill` 明确返回 `None`，注释写着“技能由 use_skill 工具加载”。
用户想引用技能/MCP/插件，只能跳页面——这正是体验断点。

验收标准（二选一，不许假装）：

- A. 后端支持 `kind=skill/mcp/plugin`，`render_for_turn` 注入**一行能力指令**（“本轮优先使用技能 X，按其步骤执行”），不复制整份 SKILL.md；
- B. 若暂不支持，输入 `@` 时不列出这些类型，改为“打开能力中心”的明确动作，并在选择后把 `@name` 作为纯文本 + 可见提示“仅作为角色指向，不加载能力”。

推荐 A：它把“引用”变成可审计的回合材料，而不是导航跳转。

### P1 · 模型档案缺少成本维度

增加 `cache_read_per_m`、`peak/offpeak`、`promo_until`、`max_output_tokens`；
路由排序从“输入+输出单价”改为“按最近一次真实 usage 的加权成本”。

### P1 · 记忆注入没有“为什么被召回”的回执

现有 `docs/audit/2026-11-07-memory-layer-effectiveness.md` 已指出层数与效果问题。产品面缺的是：
每条注入记忆可展开“来源 / 命中查询 / 层级 / 是否被裁剪”，否则用户无法判断模型是不是在胡编。

### P1 · 编排与团队协作缺少“同一项目”的冲突模型

Qoder/Trae 已经把 Worktree、任务看板、移动端远控做成主路径。玛格丽特有多入口，但没有回答：

- 两个用户同时改同一文件，谁赢？
- 子代理/专家/蜂群的写入如何合并？
- 云端项目与本地项目是同一份事实，还是两套状态？

验收标准：一个 `project_id` 下，所有 run 共享 worktree 锁与变更账本；冲突必须显示“谁改了哪一行”，不能静默覆盖。

### P2 · 官网/后台与产品能力漂移

官网已有 `changelog.html`、`pricing.js`、`campaigns.json`，但没有和 `seed_models.json`、能力声明做机器对账。
建议把“模型支持列表 / 上下文 / 输出 / 价格”作为单一数据源，官网与后台都从它生成，避免“官网说 1M、产品只给 64K”。

---

## 5. 竞争站位：不要打“生态数量”，打“执行契约”

| 维度 | Qoder（2026-08-27 起） | Trae SOLO | 玛格丽特可赢的点 |
|---|---|---|---|
| 形态 | Agent 工作台 + IDE | 三栏工作台 + IDE 双模 | CLI/TUI/桌面/Web 四入口，同一引擎 |
| 生态 | 40+ 连接器、70+ 插件、20K+ 技能 | Skills 市场 | 本地技能/MCP 直接装载，不上传代码 |
| 长任务 | Goal / Plan / 持久任务 | 计划模式 + 待办 | 回合断点、回执、副作用证据 |
| 协作 | 团队/专家团 | Worktree + 移动远控 | 本地优先 + 可审计的团队账本 |
| 记忆 | 跨会话长期记忆 | 项目上下文 | 记忆分层 + 召回回执（待补） |
| 商业 | 订阅 + 企业 | 免费内测 + 企业版 | 私有化/离线 + 按用量透明 |

一句话站位：**“别把代码交给云端的团队，选玛格丽特；每一步都能回放、能对账、能离线。”**
这要求官网首屏不讲“万能”，讲“可验证”：一条任务从意图到产物的回执链。

---

## 6. 30 / 60 / 90 天

**0–30 天（把“接得住”变成可见事实）**

1. 输入框窗口胶囊 + 一键 1M（P0）。
2. 思考档按模型事实禁用/解释（P0）。
3. `@skill/@mcp/@plugin` 内联引用（P0，按 A 方案）。
4. `model-intake-audit.py --strict` 接入 `verify.sh --fast`，P0 阻断。
5. 每家模型一次真实 `max_tokens` 探针，产出 `docs/audit/model-probe-*.json`。

**31–60 天（把“长任务”做成护城河）**

6. 成本账本：缓存/峰谷/促销三维，路由按真实 usage 回算。
7. 记忆召回回执：来源、命中、裁剪原因。
8. 团队同一项目：worktree 锁 + 变更账本 + 冲突可视化。
9. 官网模型能力页由档案生成，杜绝漂移。

**61–90 天（把“许愿”变成“可交付”）**

10. 自然语言 → 计划 → 执行 → 审批 → 回执的端到端案例包（可分享、可复现）。
11. 本地 32B/4bit 压力测试：不是验证“能不能跑”，而是验证“16G 下工作台会不会 OOM、降级是否可逆”。
12. 发布一条“诚实线”：所有对外宣称必须能在产品里点开对应证据。

---

## 7. 本轮实际改动与验证

改动：

- `core/src/model/seed_models.json`：7 个输出预算修复、1 个 wire id 修复、2 个 Claude 5.5 档案新增。
- `scripts/model-intake-frontier.json`：新增。
- `scripts/model-intake-audit.py`：新增。

已验证：

- `python scripts/model-intake-audit.py` → P0=0（输出见上）；
- `python -c "json.load(...)"` → 25 个 profile，JSON 合法；
- 审计脚本自身的版本匹配规则修过一次误报（`5.5` vs `5-5`），复验通过。

未验证（不得当成通过）：

- `cargo test -p marguerite-core --lib model::registry` 首次编译超过等待窗口，被我中止；**Rust 侧测试未完成**。
- 未对任何厂商 API 发真实请求；`max_tokens` 新值可能被某家拒绝，需探针。
- 未跑 `scripts/verify.sh --clean --all`；本轮不构成“全绿完成声明”。

## 8. 一句话给下一步

先把输入框变成“能力事实面板”（窗口/来源/思考档/成本），再把 `@` 变成“可审计的能力引用”，
最后用 `model-intake-audit.py --strict` 把这一切钉进门禁。这样新一代模型发布时，玛格丽特不是“改个标签”，
而是能在同一天说清楚：接住了哪几层、哪一层还没接住、证据在哪。
