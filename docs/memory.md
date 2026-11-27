# 记忆系统

Marguerite 的完整记忆面是 **7 层记忆 + 1 层经验，共 8 层**：感知、短期、长期、召回、跨项目、行为、分层稀疏、经验。其中感知记忆 → 短期记忆 → 长期记忆构成三层沉淀骨架；另外五层与骨架各路按开关参与检索和注入，不能把“三层骨架”误写成产品总层数。

```
┌─────────────────────────────────────────────┐
│ 感知记忆 (SensoryMemory)                     │
│ 当前会话上下文 · context JSON 台账           │
└────────────────────┬────────────────────────┘
                     │ 会话结束 / 周期固化
                     ▼
┌─────────────────────────────────────────────┐
│ 短期记忆 (ShortTermMemory)                   │
│ FTS5 全文搜索 · 最近 N 个会话索引             │
└────────────────────┬────────────────────────┘
                     │ 会话落盘时沉淀与索引
                     ▼
┌─────────────────────────────────────────────┐
│ 长期记忆 (LongTermMemory)                    │
│ 向量化存储（本地特征哈希）· 余弦相似度检索     │
│ 无外部 embedding 依赖                        │
└─────────────────────────────────────────────┘
```

## 感知记忆（`core/src/memory/sensory.rs`）

- 主对话从 `context/session.rs` 的会话 JSON 台账读取当前会话历史；`SensoryMemory` 另提供 SQLite 持久化结构。
- 设计目标：快速读写（< 1ms）。
- 典型用法：运行时即时写入，会话内随时取用。

## 短期记忆（`core/src/memory/short_term.rs`）

- 基于 SQLite **FTS5** 全文搜索，按关键词快速召回最近会话。
- 维护最近 N 个会话的索引，支持模糊匹配。
- 默认仍把**最后一条消息原文**作为快照写入 `summary` 列并保存消息数量；这一路径不保存完整消息窗口，也不调用 LLM。
- `short_term_rolling_summary_enabled=true` 时可显式启用 v1 滚动摘要：合并上一份摘要与当前完整窗口，保留目标、进展、决策、下一步和工具信息，每项带 `session#mN` 来源；无法确认位置的旧内容只标 `legacy-snapshot`。生产开启路径使用 **600 字符硬上限**，按目标/决策/下一步/失败与阻塞优先截断，丢弃寒暄、重复确认与纯状态播报；6000 字符无界版仅保留为对照。**检索仅兜底：原文快照不可用或原文 FTS 零命中时才查摘要，原文有命中就直接返回原文，不扩大候选集。** 生成或来源校验失败逐字回退末条快照。
- **滚动摘要默认关闭；当前证据指向候选质量，而非单纯体量**：同一 45 条版本化 prompt + 12 条负向 prompt 下，旧快照/无界/600 字符有界/仅兜底的 hit@5 为 18/34/32/26，宏平均注入精度为 0.7083/0.6111/0.6077/0.6154，负向误注入为 2/5/5/5。仅兜底只通过 hit@5 >18，仍未达到精度 ≥0.7083、负向误注入 ≤2 两项门槛，因此默认关闭且不再开新实验。关闭时 `summary/search_text/message_count` 与旧实现逐字一致。

## 长期记忆（`core/src/memory/long_term.rs`）

- **向量化存储**：内置轻量语义嵌入——文档切块 → 特征哈希（256 维）→ L2 归一化 → SQLite 持久化。零外部模型依赖，冷启动即可用。
- **两路证据检索**：`search(query, k)` 先看实词覆盖，再以余弦参与排序；按本轮正证据分布相对截断，不再使用固定的 0.35 余弦门。
- **沉淀与索引**：会话落盘时同步沉淀，向量索引按数据库版本惰性刷新。
- **固化入口**：`consolidate(&sensory)` 将感知记忆沉淀为长期记忆。

## 八层检索与注入

主对话不把八层串成“命中即停”的单一路径，而是按楼层开关并行检索，再合并为 System 稳定前缀：

1. 感知层直接提供当前会话最近 60 条历史，属于必需上下文，锁定开启。
2. 长期与短期分别取向量和 FTS 命中；召回层读取 user/project/feedback/auto；跨项目读取本机项目记忆与写回事实。
3. 经验层读取经验台账，行为层取最近真实动作，分层稀疏层在显式开启后召回。
4. 非感知记忆共享 **1200 估算 token** 总预算，顺序为跨项目 → 长期/短期 → 召回 → 经验 → 行为 → 分层稀疏；`memory.inject.last` 可查看各层命中、保留与裁剪。
5. 任一层没有有效命中就只省略该层，不伪造记忆，也不触发额外的 LLM 重新归纳。

### 候选台账（主对话 + 委派）

每次召回先物化为 `MemoryCandidate`（层、层内名次、稳定 id、估算 token、正文预览），
裁剪后再写 `MemoryRecallLedger`：

- `kept` / `dropped_budget` 逐条归因，不再只有“命中几条、保留几条”；
- 快照含 `recallId`、`queryHash`、`unit`、`truncatedLayers`，只存预览与哈希，不复制正文；
- 进程内保留最近 16 批，`memory.candidate::recent_entries` 可查；
- **主对话**走 `tokens` 预算（`gateway::chat::memory_stable_prefix_with_layers`）；
- **委派/角色路径**走 `chars` 预算（`agent::role_context::memory_block`），台账 `unit=chars`，
  不能把两种单位直接比较；每条派单只调用一次 `role_context::build`，即一次召回批次。

这层台账是旁路：记录失败不阻断对话；`report` 未覆盖的候选一律按 `dropped_budget` 处理，
绝不静默改成“已保留”。

> `tiered` 默认关闭也有 A/B 数据：生产 `top_k=3` 下，45 条正向 prompt 有 33 条真命中，但 104 条注入中 35 条错误；12 条负向 prompt 有 5 条误注入。57 条 prompt 的增量合计为 6929 预算估算 tokens（平均 121.56/条）。在错误率与增量成本下，不建议无差别默认开启；需要高召回且能审查弱相关候选时可显式开启。

`HierarchicalMemory` 仍提供感知 → 短期 → 长期的沉淀/检索抽象；它是上述完整记忆面中的骨架，而不是另外一套层数口径。

> 2026-11-07 根修：正常 `memory.save` 与主对话注入已统一使用 `data_dir/marguerite_experience.db`。早期 `data_dir/memory/experience.db` 中的独有条目会并入权威库，冲突时保留权威库版本，旧文件另存为 `experience.migrated.db`；迁移失败则保留原文件并明确告警。端到端回归已覆盖“正常保存 → 新会话读回并注入”、旧库迁移、冲突保留与备份存在。

## 会话持久化（`core/src/persistence/session.rs`）

- 会话快照保存与恢复（含上下文与状态）。
- 会话列表管理（list / delete）。

## 配置

```yaml
memory:
  sensory_path: "memory/sensory"           # 感知记忆存储路径
  short_term_path: "memory/short_term"     # 短期记忆存储路径
  short_term_max_sessions: 2000            # 跨会话检索的留存上限，超出按 updated_at 淘汰最旧的
  short_term_rolling_summary_enabled: false # 可选滚动摘要；质量门槛未通过，默认保持末条快照
  auto_capture_enabled: true               # 自动沉淀总开关；显式 memory.save 不受它限制
  tiered_enabled: false                    # 分层稀疏层默认关闭，需用户显式开启
  layers:                                  # 其余楼层默认开启；sensory 为必需层、锁定开启
    sensory: true
    short_term: true
    long_term: true
    recall: true
    cross_project: true
    behavior: true
    experience: true
```

> 短期记忆的 `summary` 列保存上述快照原文并用于展示；全文索引（SQLite FTS5）额外索引一份**分词后的副本** `search_text`。原因：FTS5 的 `unicode61` 会把一整段没有空格的中文当成
> **一个**词元，直接索引原文时中文查询恒为 0 命中。用户文本进入检索前会先编译成
> FTS5 表达式（逐词元加引号、丢弃 `and`/`or`/`not`/`near`），所以它永远是数据、不是语法。

## 性能指标

| 指标 | 目标 | 验证方式 |
| --- | --- | --- |
| 感知记忆读写 | < 1ms | 单元测试 + 基准 |
| 长期记忆检索 | < 100ms | 性能测试 `tests/perf.rs` |
| 分层检索总耗时 | < 100ms | 性能测试 |
