# 超脑经验回流 + 桌面可视化/胶囊化设计稿（2026-12-05）

> 状态：**设计稿**。全部结论来自静态阅读（未编译、未运行、未改任何代码/配置）。
> 唯一动作是新建本文档与审计报告 `audit/md-remediation-2026-12-05/reports/superbrain-design.md`。
> 资产盘点与缺口证据在审计报告里逐条给 `文件:行`；本文只引用锚点，不复述清单。
> 前序稿：[许愿式项目落地能力路线图](2026-12-05-wish-mode-capability-roadmap.md)（下称「愿望路线图」）——本文与它的分工见 §0.3。

---

## 0. 结论先行

### 0.1 五条判断

1. **「超脑二次校准」的机制内核已经存在，缺的是「跨用户」这一跳。**
   [`core/src/harness/meta.rs`](../../core/src/harness/meta.rs) 已是一个完整的五层闭环：失败信号抽取（`:107`）→ 根因裁决（`:288`）→ 白名单改进规划（`:506`）→ 沙箱裁决（`:700`）→ 灰度阶段机（`:756`）+ 只增台账（`:804`）+ 回滚落点（`:889`）。
   对外门面 [`gateway/selfevolve.rs`](../../core/src/gateway/selfevolve.rs) 已把它暴露成 `selfevolve.status/signals/analyze/sweep/cycle/approve/reject/promote/rollback`（`:6-14`），
   前端 [`EvolveView.vue`](../../webui/src/views/EvolveView.vue) 已把这些方法全接上（`:92-171`）。
   **唯一缺的是**：`MetaLedger::new(data_dir)`（`meta.rs:810`）绑定单一 data_dir，整条链是**单机**的。跨用户聚合与下发是新增的一段，不是重写。

2. **「不能影响每个用户的记忆独立性」在单机的等价形式是 bot 作用域 + data_dir 物理隔离，不是「用户」级隔离。**
   检索侧已有硬过滤：[`bot::RecallScope`](../../core/src/bot/mod.rs)（`:27`）与 [`ExperienceLedger::search_scoped`](../../core/src/memory/experience.rs)（`:524`），
   代码注释已写明语义：「`Bot(id)` 返回 `NULL + 本 bot`，**绝不命中其他 bot 的文档**」（`experience.rs:523`）。
   真正的「用户」边界在服务端的 [`server/app/multitenant/`](../../server/app/multitenant/)，单机侧不提供。
   **本稿的隔离契约只对单机侧承诺；跨用户隔离的责任必须显式留在 server，不得含糊。**

3. **回流管线不该传「经验正文」，只传「签名的抽象」。**
   这是本稿最重要的一个设计决定，也是三重防护里最便宜的那道：
   上传 payload 只允许 `{schema_version, install_bucket, signature_hash, kind, outcome, tool_class, error_class, ledger_coverage, count, sent_at}`，
   **零自由文本**。好处：① 隐私上「正文不出机」是可机器验证的强不变量（正则断言即可）；② 投毒上，下游只按枚举与哈希匹配，注入任意指令在数据结构里没有落点。
   现成机制可直接照搬：[`pyengine/src/opensquilla/observability/usage_telemetry.py`](../../pyengine/src/opensquilla/observability/usage_telemetry.py) 的「封闭日 + HMAC 幂等键 + CAS 标记已传 + 隐私开关热重载」四件套（`:95-148`）。

4. **桌面端的胶囊语法其实已经有了，只是散在四处。**
   [`webui/src/styles/attention-system.css`](../../webui/src/styles/attention-system.css) 里的 `.attn-pill`（`:60`）与 `.attn-dot`（`:112`）是**现成的一行胶囊 + 四色状态点**，
   且这套文件的头部注释（`:13-21`）已经把纪律写死：「**运动编码因果**」——只有在状态转移时才设 `data-motion`，任何定时器触发的动画都不许有。
   配套词汇表在 [`composables/ui/motionGrammar.ts`](../../webui/src/composables/ui/motionGrammar.ts)：`MotionCue = 'arrive'|'settle'|'yield'|'refuse'`（`:37`）+ `MOTION_RECIPES`（`:56`）+ `cueFromCounts`（`:97`）。
   **本稿不新增第五个 cue**，也不重做「愿望路线图」P1-5 已经规划的「四处头部统一到 `DisclosureCapsule`」。

5. **Code 模式现在跑不起来，所以先不加「运行卡」。**
   [`CodingWorkspace.vue`](../../webui/src/components/marguerite/CodingWorkspace.vue) 的 Run/Test 按钮是 `disabled`（`:241`/`:244`，行内注释 `:237-240` 明写「点下去只会发一个本地事件、没有任何真实执行」）。
   在真实执行接通前新增「运行/测试卡片」就是**假卡**——本稿把它列进 §6.2 的「不做」。

### 0.2 本稿给出的东西

| 段 | 内容 | 落点 |
|---|---|---|
| A | 经验数据模型（成功/失败/纠正 + 字段/去标识化/保留期/版本） | §1 |
| B | 七段回流管线 + 失败/投毒/隐私三重防护 | §2 |
| C | 用户记忆隔离契约（绝不上传清单 / 边界 / 可删 / 审计） | §3 |
| D | 桌面端可视化系统（胶囊/状态点/时间线/运动四原子 + Code 模式对话页与输出区改造） | §4 |
| E | P0/P1/P2 + 每阶段机器判据 + 风险 + 不做清单 | §5–§6 |

### 0.3 与「愿望路线图」的分工（避免重复）

| 主题 | 愿望路线图 | 本稿 |
|---|---|---|
| 胶囊统一 | **P1-5 负责**：抽 `DisclosureCapsule` 原子，把回执/计划卡/编排卡/活动折叠四处**头部**统一（§3.8，:497-514） | 不重做。只补它没覆盖的两件：**状态点语义表**（§4.2）与**三类新胶囊**（§4.4） |
| 记忆地貌 | **P0-4 负责**：8 层 × 命中 × 突触一张只读图（§4，:527） | 不重做。只在 §5.3 标为「由 P0-4 承接，本稿不排期」 |
| Code 模式 | P1-2：编辑 → 建议命令 → ledger | 本稿只做**对话侧**可视化（§4.4），不碰编辑器侧 |
| SOP 沉淀 | P1-3：草案三字段 → 确认后可见 → 复用率 | 本稿做**回流侧**（上传/校准/下发/回滚），SOP 落地仍归 P1-3 |
| 评测/门禁 | §6.2 只认 `--clean --all` | 一致，照抄该口径 |

---

## 1. A. 经验数据模型

### 1.1 三类经验映射到既有 ExperienceKind

现状：[`core/src/memory/experience.rs:32`](../../core/src/memory/experience.rs) 定义了三个形态
`Pitfall`（踩坑）/ `Decision`（ADR 式决策）/ `Pattern`（可复用解法），
`as_str` 的穷尽 match 在 `:41-48`，反序列化的兜底在 `:50-56`（未知 → `Pitfall`）。

本稿需要的「成功 / 失败 / 纠正」是**判据轴**，不是形态轴。映射如下：

| 用户口径 | 形态（kind） | 判据来源 | 现成实现 |
|---|---|---|---|
| **失败** | `Pitfall` | 行为台账中的错误事件 / 用户中止 / 自承失败 | `meta.rs:107 extract_signals` 的四类 `SignalKind`（`:63`：`AgentSelf`/`ToolFault`/`ToolInsufficient`/`CapabilityGap`） |
| **成功** | `Pattern` | **回合账本里有 verified 条目** | `harness/working_ledger.rs:275 WorkingLedger` 的 `verified: Vec<VerifiedEntry>`（`:280`）与 `coverage`（`:283`） |
| **纠正** | **`Correction`（新增变体）** | 人类对上一次输出的显式改判 | **缺口**。`decision_reuse.rs:147 GuardAuditEntry` 是「每次判定一条审计」的先例，但没有「人改判」的记录类型 |

**为什么必须新增变体而不是复用 Pitfall**：纠正与踩坑的信号质量不同——纠正带一个**金标准**（人改成了什么），踩坑只有「错了」。
把两者塞进 `Pitfall` 会让 §2 的聚合端无法区分「候选改法」与「待诊断」。
新增变体的代价被编译器兜住：`as_str`（`:41`）是穷尽 match，漏改直接编译失败；
`from_kind_str`（`:50`）有 `_ => Pitfall` 兜底，旧数据读回不会炸。
**但兜底反过来是个坑**：旧前端传未知 kind 会**静默**降级成 `pitfall`。→ 必须在 gateway 层加白名单拒绝（见 §6.1 风险 2）。

### 1.2 字段表：复用 vs 新增

既有表结构（`experience.rs:199-218` 的 `CREATE TABLE`）已有列：
`id, kind, title, body, tags, signature, vector, validated, created_at, source, actor, confidence, status, session_key, deleted_at, repeat_count, last_seen_at`。

| 字段 | 状态 | 说明 | 依据 |
|---|---|---|---|
| `kind` | 复用 + 扩 1 变体 | 见 §1.1 | `experience.rs:32` |
| `title` / `body` | 复用 | **自由文本 → 永不出机**（§3.1） | `experience.rs:64-65` |
| `signature` | 复用 | 幂等签名，已有 `ExperienceScope` 携带（`:149`） | `experience.rs:67` |
| `tags` | 复用 | 以逗号串存储（`:206`） | — |
| `confidence` | 复用 | 0..1 浮点，`ExperienceMeta::normalized` 里 clamp（`:142`） | `experience.rs:75` |
| `validated` | 复用 | 「已验证」布尔，`mark_validated`（`:745`） | `experience.rs:68` |
| `source` / `actor` | 复用 | `source` 归一为 `user/agent/tool/import`（`:127-133`） | `experience.rs:71-73` |
| `status` | 复用 | `draft/active`（`:134-138`） | `experience.rs:77` |
| `agent_id` | 复用 | bot 归属，`NULL` = 旧共享数据（`:81`） | `experience.rs:81` |
| `repeat_count` / `last_seen_at` | 复用 | 时间压缩权重的输入（`:83` 注释） | `experience.rs:82-84` |
| `deleted_at` | 复用 | 软删；`delete_ids`（`:781`）写它 | `experience.rs:215` |
| **`schema_version`** | **新增** | 经验行版本；回流跨端必须可协商 | 缺口 |
| **`evidence_refs`** | **新增** | JSON 数组，指向会话/回合/工具回执 id | 对齐 [`kb/knowledge_card.rs:53`](../../core/src/kb/knowledge_card.rs) 的 `evidence[]` 字段契约 |
| **`provenance_class`** | **新增** | `local` / `synced`（本地产生 / 超脑下发） | 缺口 |
| **`sync_state`** | **新增** | `local_only` / `queued` / `uploaded` / `rejected` | 缺口；状态机见 §2.2 |
| **`redaction`** | **新增** | 已脱敏标记（三档：`none`/`secrets`/`structured`） | 缺口；脱敏器见 §1.3 |
| **`retention_until`** | **新增** | 保留期截止（ISO-8601），过期由维护任务降级 | 缺口；裁剪上限已有 `MAX_EXPERIENCE_ROWS=1000`（`:24`） |
| **`origin_version`** | **新增** | 下发时的超脑版本号，对齐 `MetaLedger` 的 `version: u32`（`meta.rs:788`） | 缺口 |
| **`superseded_by`** | **新增** | 被哪条取代（不覆盖，只指向） | **语义可复用**：`memory/governance.rs` 的 `superseded_by`（模块文档 `:13`）与 `kb/knowledge_card.rs:309 supersede()` 是同一套语义 |

**新增 8 列、1 个枚举变体**。这是一条 migration + 一次结构体扩展，**不动** `record/record_meta/record_meta_scoped`（`:299/:318/:344`）的既有签名——`ExperienceMeta`（`:103`）本就是为「签名向后兼容」而生的（`:100-102` 注释），新字段挂在它上面。

### 1.3 去标识化

| 层 | 做法 | 现成代码 | 诚实边界 |
|---|---|---|---|
| L1 密钥 | `key=value` / `key: value` / `"key":"value"` 与 PEM 块整段替换为 `[REDACTED]` | [`memory::cross_project::redact`](../../core/src/memory/cross_project.rs)（`:208`），`MAX_REDACT_MATCHES=4096`（`:210`） | **只覆盖密钥形态，不覆盖人名/邮箱/路径/代码语义**。别当成「通用 PII 脱敏器」 |
| L2 结构 | 上传 payload 只允许枚举/计数/哈希 | 缺口（新增） | 白名单在序列化层强制，不在字符串层过滤 |
| L3 哈希 | `sha256(normalized_signature + kind)` 作为跨机比对的唯一键 | [`harness_evo::sha256_hex`](../../core/src/harness_evo/mod.rs)（`:1176`） | 哈希不可逆；但**同一签名在不同机器上可被关联** → 这本身是设计意图（聚合需要），必须在隐私开关的告知文案里说清 |
| L4 身份 | `install_bucket` = `HMAC(install_id, sb:v1: + day)` 截断 | [`install_telemetry.ensure_install_telemetry_id`](../../pyengine/src/opensquilla/observability/install_telemetry.py)（`:251`）+ `_daily_event_id` 的 HMAC 写法（`usage_telemetry.py:192-199`） | `install_id` 本身由 MAC/IP 派生（`install_telemetry.py:48-50`），**伪匿名不是匿名**，文案不得写「完全匿名」 |

### 1.4 保留期

| 类 | 本地保留 | 上传侧保留 | 理由 |
|---|---|---|---|
| 失败（Pitfall） | 180 天 / 受总表上限 1000 行约束（`experience.rs:24`） | **不保留正文**，只保留聚合计数 | 失败样本最可能夹带路径与代码片段 |
| 成功（Pattern） | 90 天 | 同上 | 成功样本的价值随时间衰减，且更容易夹带业务内容 |
| 纠正（Correction） | **不自动过期** | 只保留 `signature_hash` + 计数 | 纠正带金标准，是校准的主要原料；数量天然稀少 |

**缺口（必须显式记）**：现行裁剪策略是「最旧 + 未验证优先」（`experience.rs:22-24` 注释），
加 `Correction` 后它会被当成普通行裁掉。→ 需要**按 kind 分桶配额**，而不是全局 1000 行。这是 §5.1 P0-1 的一个必做子项。

上传侧的「只保留聚合」有现成范本：[`pyengine/migrations/V022__telemetry_daily_usage.py`](../../pyengine/migrations/V022__telemetry_daily_usage.py) 的建表文档串写着
`V022 - content-free daily usage aggregates governed by the privacy switch`，且列里**只有计数**、没有会话 id。

### 1.5 版本

三层版本，互相不混：

| 版本 | 载体 | 现状 |
|---|---|---|
| **行版本** | 新列 `schema_version` | 缺口 |
| **策略版本** | `VersionSnapshot.version: u32`（`meta.rs:788`，从 1 递增）+ `MetaLedger::latest_version`（`:869` 取 **max** 而非末条，因为回滚会为更早版本追加记录） | 已实现 |
| **Schema 版本** | `GENUI_SCHEMA_VERSION`（`genui/mod.rs:39`）、`DAILY_TELEMETRY_SCHEMA_VERSION`（`usage_telemetry.py:25`） | 已有先例，照抄「payload 里带 schema_version 整数」的做法 |

---

## 2. B. 回流管线（七段）

```
①本地采样 → ②脱敏 → ③上传 → ④超脑聚合/校准 → ⑤灰度下发 → ⑥主智能体生效 → ⑦回滚
   (本机)     (本机)   (可选通道)     (服务端)          (版本机)      (本机/租户)   (版本机)
```

**默认全关**。这是照抄两个既有默认：`install_telemetry._telemetry_skip_reason`（`install_telemetry.py:279`）与
`MetaPolicy::auto_apply`（`meta.rs:18` 明示「默认不自动上线，提案进待审队列」）。

### 2.1 ① 本地采样

| 信号 | 来源 | 代码 |
|---|---|---|
| 失败（4 类） | 行为台账 `BehaviorEvent`（[`memory/behavior.rs:36`](../../core/src/memory/behavior.rs)）→ `extract_signals` | `meta.rs:107`；埋点位置见 `behavior.rs:8-9`（`chat.send` / 工具桥 / `run_turn` / `chat.abort`） |
| 失败（轮次级） | `aborted` 事件 + `assistant_reply` 命中自承失败词表 | `meta.rs:112-114` 的 `SELF_ERR` 表 |
| **成功（新增）** | `WorkingLedger.verified` 非空（`working_ledger.rs:280`）且 `coverage.verified/required` 达标（`:248-250`） | 缺口：`extract_signals` 目前**只产出失败** |
| **纠正（新增）** | 人类改判事件 | 缺口：需新增 `BehaviorEvent` 的一个 kind（如 `user_corrected`） |

诚实标注：`extract_signals` 是**纯函数**（`meta.rs:99` 注释「确定性、无副作用」），新增成功信号必须保持这个性质——不能读时钟、不能读盘。
现有实现已经遵守：`at_ms` 由 `BehaviorEvent` 带进来（`meta.rs:96`）。

### 2.2 ② 脱敏 → ③ 上传（只传抽象）

payload 契约（唯一）：

```json
{
  "schema_version": 1,
  "event": "experience_abstract",
  "event_id": "<HMAC(install_id, day) 的 base64url>",
  "install_bucket": "<同一 HMAC 的截断，不暴露 install_id>",
  "day": "2026-12-04",
  "rows": [
    { "signature_hash": "<sha256 hex>", "kind": "pitfall",
      "outcome": "failure", "tool_class": "bash", "error_class": "timeout",
      "ledger_coverage": "3/5", "count": 2 }
  ]
}
```

四条强不变量（都可机器断言）：
1. **零自由文本**：payload 中所有字符串值必须匹配 `^[a-z0-9_:./-]{1,64}$`。违反即拒绝序列化（fail-closed）。
2. **封闭日**：只传已关闭的 UTC 日（`day < today`），避免日内快照被幂等冻结——`usage_telemetry.py:103-108` 的注释把这个坑写透了。
3. **幂等**：`Idempotency-Key = event_id`，`event_id` 对 `(install, day)` 稳定（`usage_telemetry.py:194-199`）。
4. **CAS 标记已传**：`mark_daily_usage_uploaded(..., expected_conversation_turns)` 带并发守卫（[`session/storage.py:1945-1963`](../../pyengine/src/opensquilla/session/storage.py)），传输中被新数据改动则不标记。

**这是本稿唯一新增的「网络出口」**。现有事实：Rust 侧 **0 处** `telemetry` 引用（全仓 grep 实测，只有 pyengine 有），
所以「Rust 引擎直接上传」这条路没有先例，要么新开一条 RPC，要么让 pyengine 代传。
→ **P1 阶段选择「让 pyengine 代传」**（复用它的四件套与隐私开关），并把 Rust→Python 的传递面**限制为本地 IPC**，不新开公网直连。

sync_state 状态机（正交于 `status: draft|active`）：

```
local_only --(开关开 + 日封闭)--> queued --(200/201/202/204)--> uploaded
      ^                             |                              |
      +----(开关关/删除)------------+--(4xx 非幂等错)--> rejected <-+
```

`rejected` **不回退成本地删除**——本地经验照常可用，只是不再重试。这是「失败防护」的核心：**远端失败不影响本地读路径**。

### 2.3 ④ 超脑聚合 / 校准

复用 `meta.rs` 的**结构体与判据**，不新增一套：

| 步骤 | 复用 | 位置 | 缺口 |
|---|---|---|---|
| 聚合去重 | `signature` 幂等（本地已用 `ExperienceScope` 做） | `experience.rs:149` | 跨机聚合键 = `signature_hash` |
| 最小支持度 | **新增**：同一 `signature_hash` 需 ≥N 个**不同** `install_bucket` 才进候选 | — | 缺口；这是投毒防护的第二道（§2.7） |
| 诊断 | `RootCause` 四类（`meta.rs:245`） | `diagnose` `:288` | 聚合端只需把同一 signature 的样本喂进去 |
| 规划 | `ImprovementPlan`（`:456`）+ `ChangeTarget` 白名单（`:364`） | `plan_improvement` `:506` | — |
| 裁决 | `PromotionCriteria`（`:576`）+ `task_level_gate`（`:662`）+ `evaluate_candidate`（`:700`） | — | 需补「跨机任务集」的 `TaskOutcome` 来源 |
| 台账 | `VersionSnapshot`（`:786`）+ `MetaLedger` 只增 JSONL（`:804`） | `append/folded/active/rollback_target`（`:822/:852/:878/:889`） | 需要「多机台账」的合并语义（缺口） |

**`task_level_gate` 的判据顺序值得整段照抄**（`meta.rs:651-661` 注释）：
**先红线、再单任务、最后才轮到总分**。理由它自己写了——Recursia 的公开案例里总分 7/50→11/50 涨了，但某任务丢掉两个原本通过的状态，候选**仍被拒绝**。
这条规则直接对应用户要求「保证任务质量」：总分上涨不能掩盖单任务退化。

### 2.4 ⑤ 灰度下发

状态机：`Proposed → Approved → Canary → Live`，旁支 `Rejected` / `RolledBack`（`meta.rs:756-769`）。

**「不能一步跳过」是已经强制执行的**：[`gateway/selfevolve.rs:256-260`](../../core/src/gateway/selfevolve.rs) 的注释写着
「`Proposed` 直接 `Live` 会被台账状态机拒绝」，`promote` 是独立方法（`:256`），与 `approve`（`:228`）分开——「批准」与「分批放量」是两件事。

灰度桶：按 `install_bucket` 稳定分桶（同一 install 永远落在同一档），**不按用户身份分桶**。
理由：下发的是**策略参数**，不是用户数据；按身份分桶会制造「同一家庭不同设备行为不一致」的诡异体验。

**风险分级决定能不能下发**（`meta.rs:419-432` 的 `ChangeTarget::risk`）：

| 风险 | 目标 | 是否允许下发 |
|---|---|---|
| Low | `SystemPrompt` / `TaskRules` / `FewShot` | 允许 |
| Medium | `ToolDefaultParams` / `KnowledgeBase` / `ExpertChecklist` / `TeamSop` / `MemoryWeight` / `RetrievalPolicy` | 允许（需人工批准） |
| High | `ToolScript` / `SwarmPolicy` / `SkillDefinition` / `EvalTaskSet` | **永不下发** |

**结构上不可能改核心代码**：`ChangeTarget` 里没有「改 core 源码」这个变体，且护栏测试 `tests::core_source_is_not_a_change_target` 断言了这一点（`meta.rs:15-17` 注释）。
这条是「超脑不能反噬引擎」的硬边界，比任何文案都可靠。

### 2.5 ⑥ 主智能体生效

生效点 = `MetaLedger::active()`（`:878`）折叠出的 `Canary|Live` 版本 → 把 `ImprovementPlan` 应用到对应 `ChangeTarget`。

**缺口（诚实）**：`MetaLedger` 只有 `append / history / folded / latest_version / active / rollback_target` 六个读方法，
**没有 apply**。也就是说版本是记下来了，但「把它读出来并作用到运行时」这一段在代码里找不到。
→ P1-4 的核心工作量在这里；在此之前，「实时同步优化主智能体」只是台账层的事实，不是运行时的事实。

### 2.6 ⑦ 回滚

`MetaLedger::rollback_target()`（`:889-895`）只认**更早且仍为 Live** 的版本；没有更早的 Live 版本时返回 `None`，
注释写明「**不假装能回到一个不存在的版本**」（`:888`）。这是本仓少见的「诚实失败」范例，本稿直接沿用。

回滚后的连锁：

| 连锁点 | 处理 | 缺口 |
|---|---|---|
| 已注入的 prompt 前缀 | 版本号进入前缀 → 缓存必失效 | **需先量**：`CacheStrip.vue` 是现成观测面（`webui/src/components/chat/CacheStrip.vue`） |
| 已下发到其他机器的策略 | 按 `install_bucket` 反灰（Canary → 撤销） | 缺口 |
| 已上传的经验 | 不回滚（历史事实），只标记 `origin_version` 失效 | 缺口 |

### 2.7 三重防护（逐条给可机器验收的判据）

**① 失败防护**
- 任何一段失败 → `sync_state=queued` 保留、指数退避、**绝不丢**。
- 上传失败不改本地经验条数（`count()` 与 `count_deleted()` 前后相等）。
- 判据：断网 fixture 跑一轮 → `sync_state` 全 `queued`，且 `count()` 不变。

**② 投毒防护（五道，从便宜到贵）**
1. **文本不出机**（§2.2 不变量 1）→ 注入指令在数据结构里没有落点。
2. **最小支持度**：≥N 个不同 `install_bucket` 才进候选 → 单机刷量无效。
3. **`task_level_gate` 红线**：`protected_tasks` 退化一票否决（`meta.rs:671-679`）。
4. **`RiskLevel::High` 结构性不可下发**（§2.4 表）。
5. **审计链**：每一个「接受/拒绝」落 [`audit_store`](../../core/src/audit_store/mod.rs) 的 SHA-256 哈希链（`GENESIS_HASH` 在 `:10`，`AuditStore` 在 `:59`）。
- 判据：① 同一 install 重复上报 1000 次 → 候选数 0；② 构造含指令文本的 `detail` → 序列化被拒 + 审计行存在；③ 声称下发一个 `ToolScript` 类 → 状态机拒绝 + 审计行。

**③ 隐私防护**
1. 默认全关（两个既有默认的先例见 §2 开头）。
2. **分通道授权**：「计数」与「经验抽象」是两个独立开关，默认都关。
3. 一键导出 + 一键删除：`delete_ids`（`experience.rs:781`）软删 + 导出 JSON。
4. 开关热重载，批中途中止：照抄 `usage_telemetry.py:134-137`（注释原文：The privacy flag is hot-reloadable. Do not start another request after an operator opts out while a multi-day batch is in flight.）。
- 判据：开关关闭后，从「点击关闭」到「最后一个请求发出」的窗口内**零新请求**（注入一个假 endpoint 计数即可验证）。

**缺口**：`usage_telemetry.py` 里的 `run_daily_usage_upload_loop`（`:151`）是常驻协程，
但 Rust 侧没有任何等价物；「经验回流」若走 pyengine 代传，需要确认该 loop 的生命周期由谁托管（**未核实**）。

---

## 3. C. 用户记忆隔离契约

### 3.1 绝不上传（硬清单）

| # | 内容 | 为什么 | 代码位置 |
|---|---|---|---|
| 1 | 会话/消息正文（`sensory` / `short_term` / `long_term` 原文） | 用户原话就是最敏感的数据 | `memory/layers.rs:18-25` 的注入表 |
| 2 | `Experience.title` / `Experience.body` | 自由文本 | `experience.rs:64-65` |
| 3 | 工具原始输出（`BehaviorEvent.detail` 原文） | 夹带路径/密钥/代码 | `memory/behavior.rs:36` |
| 4 | 知识库页正文 | 用户自己的资料 | `knowledge_card.rs`（L1 编译页） |
| 5 | **跨项目记忆**（`cross_project`） | 它扫的是**本机其他 AI 工具**的记忆库——那是第三方数据，用户无权授权 | `memory/federated.rs:10` 的 `CrossProjectBackend` |
| 6 | `actor` / `session_key` / `agent_id` 明文 | 可关联到具体人 | `experience.rs:73/79/81` |
| 7 | 文件路径、绝对路径 | 泄露项目名与目录结构 | — |
| 8 | 凭据（`redact` 之后仍漏的） | 见 §1.3 诚实边界 | `cross_project.rs:208` |

第 5 条特别容易被忽略：`CrossProjectBackend`（`federated.rs:458`）读的是别的工具的库。
把它纳入回流是把第三方的数据当成本产品的资产——**必须一票否决**。

### 3.2 边界：单机的边界是 bot + data_dir，不是「用户」

| 层 | 机制 | 代码 | 强度 |
|---|---|---|---|
| 检索作用域 | `RecallScope::{Legacy, Bot(id)}`，`includes()` 三行判定 | [`bot/mod.rs:27`](../../core/src/bot/mod.rs)、`:54-55` | **硬**（不属于作用域的行「连打分都不做」，`experience.rs:550`） |
| 经验检索 | `search_scoped` | `experience.rs:524` | 硬 |
| 存储 | 每个 data_dir 一套 sqlite；`MetaLedger::new(data_dir)`（`meta.rs:810`） | — | 物理隔离 |
| 租户 | **单机没有**；在 [`server/app/multitenant/`](../../server/app/multitenant/) | `quality_boundary.py:16 assert_quality_boundary` | server 侧责任 |
| RBAC | `Role` / `Actor` | [`core/src/rbac/roles.rs:9`](../../core/src/rbac/roles.rs)、`:34` | 角色级，非用户级 |

**必须写进给用户看的话术**：本产品单机形态下，「每个用户的记忆独立性」由**设备隔离 + bot 作用域**保证；
多用户（组织/租户）场景的隔离由服务端保证。**不要**在任何文案里暗示单机有「用户级」隔离——那是做不到的承诺。

现有同类不变量守卫的先例：`quality_boundary.py:8 assert_sql_has_single_budget_family`（「一条 SQL 只能属于一个预算族」）。
本稿建议照此风格新增一个 `assert_no_free_text_in_payload`，把 §2.2 不变量 1 做成运行期断言而不是只在测试里。

### 3.3 可删除

| 动作 | 机制 | 代码 | 现状 |
|---|---|---|---|
| 用户删单条 | 软删（写 `deleted_at`） | `experience.rs:781 delete_ids` | 已实现 |
| 验证删除数 | `count_deleted` | `:805` | 已实现 |
| 物理清除 | — | — | **缺口**：无自动 VACUUM / 硬删路径 |
| 治理降级 | 只下调 `governance_rank`，**永不删除** | [`memory/governance.rs`](../../core/src/memory/governance.rs) 模块文档 `:15-16`、`down_rank` `:271` | 已实现（且明确是「只降级」语义） |

**这两套语义必须分开讲**：治理的「遗忘」是**降权**（`:16` 原文：只依赖 `(hit_count, last_hit_at_ms, confidence)` 的确定性策略，只下调 `governance_rank`，永不删除），
用户的「删除」是**软删**。把它们混成一句「可以忘掉」就是误导。

### 3.4 审计

| 面 | 载体 | 代码 |
|---|---|---|
| 安全审计链 | append-only SQLite + SHA-256 哈希链 | `audit_store/mod.rs:10`（`GENESIS_HASH`）、`:59`（`AuditStore`） |
| 记忆来源/取代/降级 | `GovernanceRow` + `audit_rows` | `memory/governance.rs:347`、`:384` |
| 复用判定 | 每次评估一条 `GuardAuditEntry` | `harness/decision_reuse.rs:147`；`AuditSink` 契约「记录审计不得让复用路径失败」（`:181-184`） |
| 版本演进 | `MetaLedger` 只增 JSONL | `meta.rs:804` |

**缺口**：`audit_store` 与 `experience` / `meta` 两侧**没有接线**——各自独立。P1 要把
「经验上传」「候选接受/拒绝」「下发」「回滚」四类事件写进同一条哈希链，否则 §2.7② 的第 5 道防护只是纸面。

---

## 4. D. 桌面端可视化系统

### 4.1 设计立场

不做「更多卡片」，做**更少的语法**。现状是四处胶囊各有一套键盘行为、aria、状态点（「愿望路线图」§3.8 已记录：
回执自带 head 按钮、计划卡自带 expand 按钮并且折叠后仍占 220px、编排卡结束收起、活动折叠是 `ActivityDisclosure`——**四套实现**）。

本稿只做两件「愿望路线图」没覆盖的事：
1. **状态点语义表**（§4.2）——现在只有四个值，且散在 CSS 里，没有契约。
2. **三类新胶囊**（§4.4）——证据胶囊 / 经验胶囊 / 超脑版本徽标。

### 4.2 四原子 + 一条运动词汇

| 原子 | 复用 | 位置 | 新增 |
|---|---|---|---|
| **Capsule**（一行头） | `.attn-pill` 的尺寸/圆角/eyebrow 字重/`:active` 缩放 | `attention-system.css:60-94` | `data-capsule` 属性契约（四处组件共用，由「愿望路线图」P1-5 统一） |
| **StateDot** | `.attn-dot` 7×7 圆点 + 四色 | `attention-system.css:112-132` | 语义表补两值：`learned`(ok) / `rolled_back`(danger 描边不填) |
| **Timeline** | `AssistantActivityTimeline.vue` / `ToolCallTimeline.vue`（1738B，最薄） | `webui/src/components/chat/` | 数据源统一到 `WorkingLedger` 的 `verified/open/next`（`working_ledger.rs:280-282`） |
| **Motion** | `MotionCue` 四值 + `MOTION_RECIPES` + `cueFromCounts` | `motionGrammar.ts:37/56/97` | **不新增 cue**。「经验被采纳」用 `settle`，「被回滚」用 `refuse` |

**状态点语义表（本稿新增的唯一契约）**：

| 值 | token | 含义 | 现有/新增 |
|---|---|---|---|
| `approval` | `--warn` | 待人工批准 | 现有（`:120-122`） |
| `blocked` | `--danger` | 被阻断 | 现有（`:123-125`） |
| `failed` | `--danger` @65% | 已失败（弱化，不抢焦点） | 现有（`:126-129`） |
| `choice` | `--info` | 待选择 | 现有（`:130-132`） |
| `learned` | `--ok` | 经验已采纳 | **新增** |
| `rolled_back` | `--danger` 描边 | 已回滚 | **新增** |

六个值全部落在 `themes/contract.json` 的 `required` 角色里（`ok/warn/danger/info` 均在其中），**不新增 design token**。
这是硬约束：`check-webui-colors.mjs` 会拒绝裸色值。

### 4.3 为什么是四个原子（而不是五个）

`MotionCue` 只有四个值是有意的：`arrive`（进入）/ `settle`（成为终态）/ `yield`（仍在工作、不是卡住）/ `refuse`（被拒绝）。
`attention-system.css:303-326` 对 `settle` 与 `yield` 的注释说明了它们的语义区分：
`settle` 是「一次亚像素过冲」，`yield` 是「与主控台单一环境脉冲同周期」。
加第五个 cue 会让 `check-webui-motion.mjs` 的词汇表失去单点，
且新 cue 没有对应的「状态转移」事件源 → 只能靠定时器 → 违反 `attention-system.css:13-16` 的纪律。

### 4.4 Code 模式：对话页与输出区改造

#### 4.4.1 对话页（ChatView）

| # | 区域 | 现有 | 目标 | 验收判据 |
|---|---|---|---|---|
| 1 | 会话头 | `ChatHeaderActions.vue:10` 只有 agent 徽标 | 加三枚徽标胶囊：**模式**（mode 名）/ **能力包** / **超脑版本**（`MetaLedger::active().version`）。任一数据缺失 → 该枚不渲染 | vitest：三枚均可单独缺省；有则带 `data-capsule` |
| 2 | 状态行 | [`ChatView.vue:798`](../../webui/src/views/ChatView.vue) 的 `chat-status-row`：`WorkEvidenceStrip` + 两个 fact + `WorkingLedgerStrip`（`:813-837`） | 把「超脑同步」并入为**第 4 个 fact**：`sync_state` 四值 → 一枚 StateDot + 一词。`local_only` 时**不渲染**（零信号不画，与现有纪律一致） | vitest：`local_only` 时 DOM 无该节点；`queued` 时有一枚 dot |
| 3 | 状态行容器 | `chatStatusRowVisible` 总开关（`:799`） | 不改。新 fact 受同一开关约束 | 快照：三处计数全 0 时整行仍不渲染 |
| 4 | 悬停/展开 | 行内 pill 有 `title` + `aria-label`（`:808-811`） | 新 fact 照抄这一对属性 | a11y 断言：dot 必须有无障碍名 |

#### 4.4.2 输出区（AssistantMessage）

**铁律先说**：答案正文是第一视觉块（`AssistantMessage.vue:75` 的注释写着「层级重排（2026-12-03 工单 A-4）：**答案正文是第一视觉块**」）。本稿**不动顺序**。

| # | 区域 | 现有 | 目标 | 验收判据 |
|---|---|---|---|---|
| 5 | 结尾 footer | `AssistantMessage.vue:267` `msg-ai-footer` + `:270` `msg-provenance-chip` + `:276-300` `msg-ai-meta`（含 popover） | 把 footer 提升为**证据胶囊**：`verified/required` 覆盖度 + 工具次数 + 回滚标记，默认折叠一行 | 快照：折叠态高度 ≤48px；展开后**内容顺序不变** |
| 6 | 回执 | `DeliveryReceiptCard.vue:9` `section.receipt` + `:16` toggle | 保持；新增**经验回执**变体：本回合产生了哪条经验（kind + confidence + sync_state）。无经验 → 不渲染 | 契约测试：无经验时无节点；有则 `[data-capsule="receipt"]` |
| 7 | 活动折叠 | `ActivityDisclosure.vue`（11.9KB） | 不重做（归 P1-5）；本稿只要求它的状态点从「自绘」改用 StateDot | `[data-capsule]` 存在 |
| 8 | 计划卡 | `PlanCard.vue:32` 折叠钮；折叠后仍占 220px | 不重做（归 P1-5 的 `collapsed="one-line"` 档） | 沿用 P1-5 判据（≤48px） |

#### 4.4.3 Code 工作台（CodingWorkspace）

| # | 区域 | 现有 | 目标 | 验收判据 |
|---|---|---|---|---|
| 9 | 操作胶囊 | `CodingWorkspace.vue:309` `data-testid="op-capsule"`（浮层，注释 `:307-308` 写 never pushes content aside） | 升级为通用 `Capsule` 原子，保留 `data-testid` 以兼容现有测试 | `data-testid="op-capsule"` 仍存在 + 新增 `data-capsule` |
| 10 | 构建目标卡 | `:78` `target-cards`，每卡有 select/reprobe/build 三动作（`:130/:140/:150`） | 加「超脑建议」徽标：来源为 `ToolDefaultParams` 类下发（如超时/重试次数） | 无下发 → 徽标不渲染（fixture 断言） |
| 11 | 运行/测试 | `:241`/`:244` 按钮 **disabled**，注释 `:237-240` 说明「没有任何真实执行」 | **保持 disabled**。真实执行接通前**禁止**新增「运行卡」（否则是假卡） | 守卫：新增运行卡时 `run-btn` 必须非 disabled，否则测试红 |
| 12 | 测试结果 | `:263` `test-results`，支持粘贴/终端行解析（`:275-276`） | 保持。可在解析后补一枚 StateDot（pass/fail） | 现有测试不回归 |

#### 4.4.4 超脑面板（不新建路由）

| # | 区域 | 现有 | 目标 |
|---|---|---|---|
| 13 | 自进化页 | [`EvolveView.vue`](../../webui/src/views/EvolveView.vue) 已接 `selfevolve.*` 九方法（`:92-171`），含 `approve/reject/promote(canary|live)/rollback`（`:167-171`） | 页内加 **「回流」页签**：上传通道开关（默认关）/ 队列长度 / 最近 5 条同步 / 回滚按钮 |
| 14 | 空态 | `EvolveView` 已有 `unmeasured` 文案（`:73`） | 队列 0 时复用同一文案风格；回滚按钮在无 Live 版本时 disabled（对应 `rollback_target() == None`） |

**不新建路由的理由**：`EvolveView` 已经是超脑的唯一控制面，另开一页会让「批准」和「上传」分居两页，
而它们共享同一个状态机（`RolloutStage`）。

### 4.5 机器验收（三个现有门禁 + 一个新增契约）

| 门禁 | 保护什么 | 现状值/上限 |
|---|---|---|
| [`scripts/check-design-authority.py`](../../scripts/check-design-authority.py) | 间距 token 覆盖率 / 字号层级 / 动效超限 / 断点重复 | `spacing_token_coverage_pct` cap 70（`:73`）、`font_size_levels` cap 8（`:75`）、`motion_over_limit` cap **0**（`:85`）、`breakpoint_distinct` cap 4（`:89`） |
| [`webui/scripts/check-webui-motion.mjs`](../../webui/scripts/check-webui-motion.mjs) | 禁裸 `ms/s` 字面量与裸 `ease` 关键字（`:8-17`），允许 `/* motion-allow: why */` 逃生 | — |
| `check-webui-radius.mjs` / `check-webui-colors.mjs` | 禁裸圆角/裸色值 | — |
| **新增** | `[data-capsule]` 四处 + StateDot 语义表 | vitest 6 例 |

**`motion_over_limit` cap = 0 意味着任何 >400ms 的动画直接判红**——这是一条不能商量的约束，
新增「经验采纳」提示动效必须 ≤400ms 且走 `var(--dur-*)`。

---

## 5. E. 分阶段落地

### 5.1 P0（2–3 周，全本地，零上传）

| # | 切片 | 复用 | 验收（机器） | 风险 |
|---|---|---|---|---|
| P0-1 | **经验三类落库**：加 `ExperienceKind::Correction` + 8 个新列 migration + 按 kind 分桶配额 | `experience.rs:32/103/199` | PRAGMA 断言 8 列存在；三类各 1 条 fixture 往返；`as_str`/`from_kind_str` 往返 3 例；灌 1001 条后 `Correction` 仍在（分桶配额生效） | 旧前端传未知 kind 静默变 pitfall（§6.1 风险 2） |
| P0-2 | **成功信号采集**：`extract_signals` 增产 success 分支，输入 `WorkingLedger.verified` | `working_ledger.rs:275-283`、`meta.rs:107` | 3 个 verified 条目 → 1 条 success 信号；0 个 verified → **0 条**（不臆造）；纯函数断言（不读时钟） | 纯函数性质被破坏 → 测试用注入的 `now_ms` |
| P0-3 | **胶囊原子契约**：`data-capsule` + StateDot 六值语义表 + `op-capsule` 升级 | `attention-system.css:60/112` | vitest 6 例（四值 + 两新值）+ 三个 webui check 脚本全绿 + `check-design-authority.py` 不回退 | 顺手改了信息层级 |
| P0-4 | **超脑面板只读页签**（队列恒 0，空态） | `EvolveView.vue` | 空态 DOM 断言；开关默认 `false` 断言 | 变成「看起来能用其实没接」的假开关 |

**P0 完成标志**：三类经验可查、可删、可导出；胶囊契约落地；`bash scripts/verify.sh --clean --all` 全绿（63 项，口径见 `scripts/gate-facts.json`）。

### 5.2 P1（4–8 周，开始回流，但只有抽象）

| # | 切片 | 复用 | 验收（机器） |
|---|---|---|---|
| P1-1 | **脱敏 + 签名**：L1 redact → L2 白名单 → L3 `signature_hash` → L4 `install_bucket` | `cross_project.rs:208`、`harness_evo/mod.rs:1176`、`usage_telemetry.py:192` | 含路径/密钥/中文正文的夹具过管线后，payload 字符串值全匹配 `^[a-z0-9_:./-]{1,64}$`（正则断言零自由文本） |
| P1-2 | **上传通道**（照搬四件套） | `usage_telemetry.py:95-148`、`storage.py:1931/1945` | 断网 → 全 `queued` 且 `count()` 不变；重放同 payload → 服务端 1 行；开关热关 → 批中途中止（假 endpoint 计数） |
| P1-3 | **聚合最小支持度** | — | 单 install 刷 1000 次 → 候选 0；2 个不同 install × 5 次 → 候选 1 |
| P1-4 | **下发白名单 + 灰度 + apply** | `meta.rs:364/419/756`、`selfevolve.rs:256` | 尝试下发 `ToolScript` → 拒绝 + 审计行；`Proposed`→`Live` 跳步 → 状态机拒绝；`apply` 后运行时读到新版本的断言 |
| P1-5 | **回滚演练** | `meta.rs:889` | 有 Live v2 时回滚 → 落回 v1 且 `rollback_target()==v1`；无更早 Live → 明确 `None`（**不假装**） |

**P1 完成标志**：一条真实失败经验走完七段；台账可读；回滚可演练。

### 5.3 P2（探索 / 重资产，先设计再动手）

| # | 方向 | 为什么放后面 |
|---|---|---|
| P2-1 | **genui 卡片进 webui** | [`genui/`](../../core/src/genui/) 的 `Widget` 枚举（`widget.rs:120`）与「先 validate 再渲染」的安全纪律（`mod.rs:9`）都齐了，但 **`render.rs` 只对 Ratatui**；webui 侧 grep 无实质消费方。接 web 是新渲染器，不是接线 |
| P2-2 | **记忆地貌**（8 层 × 命中 × 突触一图） | **由「愿望路线图」P0-4 承接，本稿不排期**（避免重复） |
| P2-3 | **回滚的 prompt 前缀失效与缓存影响** | 要先量 prompt cache 命中率；`CacheStrip.vue` 是现成观测面，但**未实测** |
| P2-4 | **跨租户隔离形式化** | 把 `quality_boundary.py:8` 的「单预算族」模式扩到经验表；属 server 侧，本稿不越界 |

---

## 6. 风险与不做清单

### 6.1 七条风险（诚实）

1. **未编译、未运行**。本稿全部结论来自静态阅读。任何「应该能跑」都不成立，动手前先 `bash scripts/verify.sh --fast`。
2. **`from_kind_str` 的兜底是静默降级**（`experience.rs:50-56`：未知 → `Pitfall`）。新增 `Correction` 后，
   旧前端若传 `correction` 会被新分支正确识别，但传任何拼错值都会静默变 `pitfall`。
   → 必须在 gateway 层加白名单**拒绝**，不能只靠兜底。
3. **`motion_over_limit` cap 是 0**（`check-design-authority.py:85`）。任何新增 >400ms 动画直接判红。
4. **Rust 侧 0 处 telemetry 引用**（全仓 grep 实测）。「Rust→Python 代传」这条路没有先例，
   本稿选它是基于复用成本的判断，**不是**已验证的接线方案。
5. **`MAX_EXPERIENCE_ROWS=1000` 的裁剪是「最旧+未验证优先」**（`experience.rs:22-24`）。
   加 `Correction` 后它会被当普通行裁掉——这是 P0-1 必须修的子项，不修就是「设计里最宝贵的样本最先被删」。
6. **单机无「用户」概念**。§3.2 的边界是 bot + data_dir；任何「用户级隔离」的承诺都超出实现能力。
7. **`genui` 只到 Ratatui**。别把它当「现成的桌面卡片渲染器」——它现在只是 TUI 的。

### 6.2 不做（十条，每条给替代）

1. **不做「经验正文跨用户共享」**。替代：只传 `signature_hash` + 枚举（§2.2）。
2. **不做「自动上线」**。替代：默认 `auto_apply=false`（`meta.rs:18`），提案进待审队列，人工 `approve` 后才进灰度。
3. **不做「超脑改核心代码」**。替代：`ChangeTarget` 白名单里**没有**这个变体，护栏测试 `core_source_is_not_a_change_target` 守着（`meta.rs:15-17`）。
4. **不为 Code 模式新增第六个 ModeKind**。现状只有 5 个（[`core/src/mode/mod.rs:122`](../../core/src/mode/mod.rs)：`Plan/Agent/Ensemble/Bloom/OmniTranscend`）。替代：路由 `/modes/:mode`（[`router/sharedRoutes.ts:183`](../../webui/src/router/sharedRoutes.ts)）+ 能力包。
5. **不复活 gui/src 的 React 前端**。替代：前端只在 `webui/` 维护（AGENTS.md §1，`verify:no-frontend` 守卫）。
6. **不新建第二套设计系统 / 第二套 token**。替代：沿用 `themes/contract.json` 的 L1 角色与 `styles/` 现有原子。
7. **不新增第五个 MotionCue**。替代：用 `settle`（采纳）/ `refuse`（回滚）。
8. **不在 Run/Test 接通前加「运行卡」**。替代：保持 `disabled`（`CodingWorkspace.vue:241`），卡片随真实执行一起上。
9. **不改 LOCKED_FLOORS**。`sensory` 不可关闭（[`memory/layers.rs:58`](../../core/src/memory/layers.rs)，理由是「这一层不是记忆增强，而是会话本身」）。替代：UI 显示为禁用并给理由（`lock_reason`，`:65`）。
10. **不把治理的「降级」说成「删除」**。两套语义（§3.3），文案必须分开。

---

## 7. 与既有文档的关系

| 文档 | 关系 |
|---|---|
| [2026-12-05-wish-mode-capability-roadmap.md](2026-12-05-wish-mode-capability-roadmap.md) | 前序稿。本稿 §4 只补它 P1-5 未覆盖的状态点语义与三类新胶囊；§5.3 的 P2-2（记忆地貌）显式让给它 P0-4 |
| [2026-11-09-experience-to-product.md](2026-11-09-experience-to-product.md) | 经验→产品的改进项清单。本稿是**机制**设计（数据模型/管线/隔离），不是改进项清单 |
| [2026-11-06-decision-reuse-refactor.md](2026-11-06-decision-reuse-refactor.md) | 决策复用的 guard 契约。本稿 §2.3 的聚合校准与它的 `GuardAuditEntry` 审计模式对齐，但不复用其存储 |
| [2026-11-25-cognitive-control-plane.md](2026-11-25-cognitive-control-plane.md) | 认知控制面。本稿的「超脑」是它的 `selfevolve` 一段 |
| `docs/design/multitenant-v1.sql` | 租户 DDL。本稿 §3.2 明确把租户隔离留给服务端 |

---

## 8. 附录：本稿引用的一手锚点（按段）

| 段 | 锚点 |
|---|---|
| A | `core/src/memory/experience.rs:32/50/61/103/149/199/215/781/805`、`kb/knowledge_card.rs:53/309`、`harness/working_ledger.rs:275-283`、`memory/governance.rs:15/271` |
| B | `harness/meta.rs:18/63/107/245/364/419/456/506/576/662/700/756/786/804/852/878/889`、`gateway/selfevolve.rs:6-14/228/256/276`、`pyengine/.../usage_telemetry.py:95-148/192`、`pyengine/.../install_telemetry.py:251/279`、`pyengine/.../session/storage.py:1904/1931/1945`、`memory/cross_project.rs:208`、`harness_evo/mod.rs:1176`、`audit_store/mod.rs:10/59` |
| C | `bot/mod.rs:27/54`、`experience.rs:523-524/550/781`、`memory/governance.rs:15/271/347/384`、`rbac/roles.rs:9/34`、`server/app/multitenant/quality_boundary.py:8/16`、`memory/federated.rs:10/458` |
| D | `webui/src/styles/attention-system.css:13/60/112/303`、`composables/ui/motionGrammar.ts:37/56/97`、`themes/contract.json`、`views/ChatView.vue:798-837`、`components/chat/AssistantMessage.vue:75/267`、`components/chat/DeliveryReceiptCard.vue:9/16`、`components/chat/PlanCard.vue:32`、`components/marguerite/CodingWorkspace.vue:20/78/237/309`、`views/EvolveView.vue:73/92-171`、`scripts/check-design-authority.py:73-89`、`webui/scripts/check-webui-motion.mjs:8-17` |
| E | `scripts/verify.sh`、`scripts/gate-facts.json`、`core/src/mode/mod.rs:122`、`memory/layers.rs:58/65` |
