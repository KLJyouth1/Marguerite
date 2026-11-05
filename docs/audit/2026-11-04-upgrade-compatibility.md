# 2026-11-04 升级兼容性只读审计

## 一句话结论

**当前 0.2.20 工作树不能视为可安全直接升级：发现 6 类 P0（覆盖 14 个存储路径），存在“旧数据仍在盘上但应用读空、随后被清除或覆写”的确定代码链；新版发布前第一件事必须是“先做可验证全量快照，再由失败关闭的统一预检决定是否允许任何迁移/seed/save”，备份或预检失败就拒绝写入并停在恢复模式。**

> 审计基准：当前工作树，`core/Cargo.toml` 为 0.2.20（`core/Cargo.toml:1-4`）。只读静态审计；未运行迁移、构建或测试，未打开真实用户数据库。下文“已确认”指代码路径已确认，**不等于已用真实 0.2.17 / 0.2.19 样本复现**。行号对应当前工作树。
>
> 判级：P0 = 可造成用户数据空读、清除、错误迁移完成或后续正常操作覆写；P1 = 无版本/备份、失败语义错误或恢复能力明显不足，但影响需要额外故障或操作触发；P2 = 主要是可重建数据、局部偏好，或已有相对完整的版本保护。`tmp + rename` 只防半写，**不算可回滚备份**。

## P0 摘要（报告开头的最坏情况）

1. `agents.json` 读取/解析失败会变空库，首次访问随即 seed 内置智能体并覆写原文件，自定义智能体消失。
2. `plans.json` 结构不合法也会写出空 `plans/legacy.json` 并写迁移完成标记；坏的 `legacy.json` 还会阻断完整旧库再次迁移。
3. `task_queue.db` 生产 RPC 从不恢复旧队列，内存序号从 `q_1` 重启，下一次入队以 upsert 覆盖旧任务。
4. Python `memory.db` 遇到索引版本不一致会直接 `DROP` 全部索引表；provider/分块元数据变化也会先清空全部索引内容。
5. workbench 旧 `memory.jsonl` 只被保存为一个字段，当前读取和查询完全转到 SQLite，旧记忆没有导入路径。
6. 一组同型 JSON/JSONL 存储把“读失败/解析失败/坏行”当成空数据，后续正常保存会全量覆写：知识页、跨项目事实、突触图、工作区、团队组合、本地模型台账、助手 pins、桌宠养成、workbench KB。

## 兼容性矩阵

路径缩写：`C` = Rust `Config::config_dir()`（默认 `~/.marguerite`），`D` = Rust `Config::data_dir()`；`PY` = 侧车 profile 的 `state/`，`AGENT` = 侧车 `agents/<id>/`。路径解析证据：`core/src/persistence/config.rs:711-785`。

| 存储 | 路径 | 版本 / 迁移 | 旧→新失败行为 | 证据 | 级别与建议动作 |
|---|---|---|---|---|---|
| Rust 会话 | `C/sessions.db` | **无** `user_version` / `schema_migrations`；多次幂等补列、索引和标题修复 | DDL 失败上抛，通常不会静默整库读空；但迁移无整体事务、无备份，列表逐行解码错误被丢弃 | `core/src/persistence/session.rs:162-310,614-642` | **P1**；统一版本、迁移前 SQLite backup、禁止行级吞错 |
| Rust 主配置 | `C/config.yaml` | 无版本；缺字段走 serde default，未知字段未拒绝 | YAML 解析失败上抛，不静默清空；保存为直接写，崩溃可留半截；无备份 | `core/src/persistence/config.rs:636-698,791-810,932-945` | **P1**；版本戳、原子写、保留上一有效配置 |
| Rust `.env` | `C/.env` | 无版本/迁移 | 读取失败被当成空文本，后续写 key 可整份覆写 | `core/src/persistence/config.rs:1047-1081` | **P1**；IO 错误与文件不存在分离，禁止降级写回 |
| 模型档案 | `C/models.json` | `seed_revision=5`，只补内置种子，不是完整 schema 版本 | 语法错误上抛，但旧 `models.list` 可返回假空；保存直接写、无备份 | `core/src/model/registry.rs:441-529,561-567`; `core/src/gateway/models.rs:33-57` | **P1**；原子写，禁止假空列表 |
| 自定义 provider | `C/custom_providers.json` | 有 `STORE_VERSION=1`，未见高版本拒绝 | 语法错误上抛；读取 IO 错误或空文件会当空 store，之后 upsert 覆写 | `core/src/gateway/custom_providers.rs:36,84-91,129-162,633-759` | **P1**；高版本拒写，IO 错误禁止保存 |
| 智能体台账 | `D/agents.json` | 无版本，只有内置 seed | 空读→自动 seed→覆写自定义数据 | `core/src/agent/store.rs:73-89,107-151` | **P0**；加载失败禁止 seed-save，先隔离原件 |
| 计划库 | `D/plans.json`、`D/plans/*.json`、迁移 marker | 无文件 schema；有一次性旧库迁移 | 结构错误也可写空 legacy 和 marker；坏会话文件被跳过，后续同会话保存可覆写 | `core/src/plan/mod.rs:497-596,722-786,1864-1887` | **P0**；采用成功且回读核对后才可写 marker |
| 任务队列 | `C/task_queue.db` | 无版本/迁移 | 生产全局队列不 restore；序号重置后同 ID upsert 覆盖 | `core/src/automation/task_queue.rs:111-149,357-470`; `core/src/gateway/queue_rpc.rs:9-40` | **P0**；启动恢复并校验最大序号，冲突时拒绝写 |
| Rust 长期记忆 | `D/marguerite_ltm_gw.db` | 无 DB 版本；补 `agent_id`，向量戳记变化会重写向量 | ALTER 失败上抛；调用方把整个记忆栈静默禁用；无迁移备份 | `core/src/memory/long_term.rs:191-258`; `core/src/gateway/chat.rs:1435-1486` | **P1**；保留内容和旧向量，失败要显式降级可见 |
| Rust 短期记忆 | `D/marguerite_short_term.db` | 无 DB 版本；旧 `sessions` 表复制后删除，补列并重建 FTS | 旧表探测错误可当“不存在”；`INSERT OR IGNORE` 后 `DROP TABLE sessions` 无整体事务/备份；坏行被跳过 | `core/src/memory/short_term.rs:218-368` | **P1**；复制+核对+事务化后再删旧表 |
| Rust 经验台账 | `D/marguerite_experience.db` | 无 DB 版本；幂等补治理列和 `agent_id` | DDL 失败上抛，调用方静默返回 `None`；无备份 | `core/src/memory/experience.rs:168-235`; `core/src/gateway/chat.rs:1439-1453` | **P1**；显式降级状态和迁移备份 |
| tiered 记忆 | `C/memory_tiered.sqlite` | 无 schema 版本；`PRAGMA data_version` 只是连接变更检测 | 建表/加载错误上抛；写入有 `BEGIN IMMEDIATE`，但无升级迁移与备份 | `core/src/memory/inject.rs:60-89`; `core/src/memory/tiered_store.rs:23-59,89-219` | **P1**；加 schema 版本与旧库验收 |
| 感知记忆 | `D/marguerite_sensory.db` | 无版本/迁移 | `save()` 在事务外先 DELETE，再插入，失败可留空/残缺；load 丢坏行、坏时间/角色被改写 | `core/src/memory/sensory.rs:35-58,143-229` | **P1**；DELETE+INSERT 同事务，解析失败上抛 |
| 知识页 | `D/knowledge-pages.json` | 无版本/迁移 | 整个文件解析失败回默认；下一次 create/touch/remove 覆写 | `core/src/memory/pages.rs:40-69,72-118` | **P0**；无效文件只读隔离，禁止默认保存 |
| 跨项目事实 | `C/memory/cross_project_facts.jsonl` | 无版本；`FactRecord` 多数字段必填 | 任何坏行/不兼容行被跳过；下一次 remember/forget 将剩余行全量直写，旧行永久丢失 | `core/src/memory/writeback.rs:92-125,299-344,386-432` | **P0**；坏行使整个存储只读，原子写并留备份 |
| 突触图 | `D/memory/synapse.json` | 无版本/迁移 | 读取/解析失败回空图；后续 save 覆写 | `core/src/memory/synapse.rs:381-428`; `core/src/memory/cross_project.rs:579-605` | **P0**；无效文件不得参与自动保存 |
| 用量 | `C/usage.db` | 无 DB 版本；补 `run_id` 和 cache 列 | 初始化失败可让记账 no-op；状态/聚合读取失败可回全零或空数组；无备份 | `core/src/usage/mod.rs:78-115,137-155,1006-1024` | **P1**；区分零用量与读取失败 |
| 审计 | `D/audit.db` | 无版本；只建表和 append-only 触发器 | 写入错误可丢弃；recent 查询/逐行错误可形成空表；append 有事务，无全库备份 | `core/src/audit_store/mod.rs:65-149`; `core/src/events/product.rs:154-161,176-210,217-268` | **P1**；审计写失败必须可见，补版本 |
| 工具账本 | `C/tool-ledger.db` | 无 DB 版本；固定 schema | 打开/健康检查失败进入 Broken，非幂等写 fail-closed；30 天归档 JSONL 与 DELETE 非同事务，不是全库备份 | `core/src/tools/reliability.rs:554-583,797-848,902-959,1429-1479` | **P1**；保留 fail-closed，归档核对后再删 |
| 提醒 | `C/schedule.db` | 无 DB 版本；补 `agent_id` | prepare/query/坏行都变空 Vec，调度把读取故障视为无提醒；迁移无备份 | `core/src/schedule/mod.rs:111-171,275-337,398-429` | **P1**；读取错误不得静默等于无任务 |
| 长时任务 | `C/long_running.db` | 无版本/迁移 | 恢复失败继续空内存；坏行跳过，checkpoint JSON 变 `[]`，未知状态变 Pending；后续 persist 可写回 | `core/src/automation/long_running.rs:341-351,370-533` | **P1**；恢复失败禁止全量写回 |
| 回合断点 | `C/turn-checkpoints.db` | 无版本/迁移 | SQL 错误变 None，messages/effects 变空；可带着残缺断点 resumed；claim 无备份删除 7 天前全部行 | `core/src/agent/turn_checkpoint.rs:249-335,341-396,463-481` | **P1**；损坏断点隔离，保留 running 行 |
| trust / goal | `C/trust.db`、`C/goal.db` | 均无 DB 版本；trust 只补列 | trust 恢复坏行丢弃且未见生产 restore；goal 恢复失败空内存运行，持久化失败仍可回报成功 | `core/src/guard/trust.rs:302-457`; `core/src/goal/mod.rs:50-56,125-153,304-406` | **P1**；启动恢复、错误传给 RPC |
| 工作区索引 | `D/workspaces.json` | 无版本/迁移 | 空读→open/create/pin 等整份直写覆写；项目目录本身不被删除 | `core/src/gateway/workspaces.rs:62-105,184-223` | **P0（元数据）**；无效文件禁止保存 |
| 团队组合 | `D/team_compositions.json` | 无版本；成员字段全必填 | list 假空；save/remove 全量直写覆写 | `core/src/gateway/team.rs:23-53,487-553` | **P0**；无效文件禁止保存并显式报错 |
| 本地模型台账 | `C/local_models.json` | 无版本/迁移 | status 假空；download/deploy 在空台账上直写覆写 | `core/src/gateway/local_models.rs:274-317,1033-1075` | **P0**；无效文件禁止下载/部署写回 |
| 助手 pins | `C/assistant_pins.json` | 无版本；单条字段必填 | 空读→pin/unpin 覆写 | `core/src/assistant/brief.rs:96-128`; `core/src/gateway/assistant.rs:94-144` | **P0**；无效文件禁止 pin/unpin |
| 桌宠养成 | `D/pet_state.json` | 无版本；只有后加时间字段有 default | 默认重置→下一次真实互动覆写 | `core/src/workbench/pet.rs:103-133,187-209` | **P0（养成数据）**；无效文件禁止互动写回 |
| 投影 | `D/session-projections.db` | 只有行级 `state_version`，无 DB 版本 | SQL/JSON 错误都当无状态，从 init 重算并 upsert；可重建但不是原样迁移 | `core/src/projection/mod.rs:51-156` | **P2**；区分损坏与版本不符，保留重放证据 |
| codeintel | `C/codeintel/idx_*.db` | 无 DB 版本；只建表，旧 reuse 表未见补列 | 多处 `rows.flatten()` 丢行；索引可重建，reuse 审计未必是纯缓存 | `core/src/codeintel/mod.rs:32-45`; `core/src/codeintel/index.rs:232-295,327-340,376-458`; `core/src/codeintel/reuse.rs:125-172` | **P1**；reuse 与索引分库或分别验收 |
| harness | `D/harness.db` | **有** `user_version=2`，高版本拒绝，v1→v2 补列 | 失败上抛，不静默降级；迁移 DDL 与版本写回无统一事务/备份 | `core/src/harness/ledger.rs:216-264` | **P2**；作为其余库范本，补事务与备份 |
| bot 工作区 | `D/workspaces/<bot>/` | 普通目录，无格式版本；只负责创建和路径校验 | 未发现启动时清空或格式迁移；旧文件保持原样 | `core/src/bot/workspace.rs:1-100` | **P2**；备份纳入整包即可 |
| 沙箱快照 | `<workspace>/.marguerite-sandbox/snapshots/` | manifest 有 `schema=1`，但恢复未校验该字段 | 归档 hash 先验；随后直接写入工作区，逐文件 mismatch 只进报告，无回滚；未来 manifest 可带旧 hash 被误读 | `core/src/sandbox/snapshot.rs:25-56,157-175,193-289` | **P1**；校验 schema，先解到 staging，全验后原子换入 |
| tool output spool | `D/tool_spool/<fingerprint>.txt` | 内容寻址，无独立版本也无需格式迁移 | 写失败返回 None；retrieve 失败返回 None 而非空文本；tmp+rename，超限淘汰 | `core/src/context/spool.rs:25-65,80-160` | **P2**；保留原样，验收指纹与淘汰边界 |
| 恢复索引 | `<workspace>/.marguerite-sidegit/<session>/recovery-index.json` | 无版本/迁移 | 解析失败回空映射；下一 checkpoint 直接写索引，标签丢失；底层快照是否仍在需另验 | `core/src/recovery/mod.rs:29-80` | **P1**；无效索引禁止覆盖，原子写 |
| 任务 checkpoint | `D/checkpoints/<task>.json` | 无版本/迁移 | 坏文件 get=None/list 跳过；同 task 新记录可覆盖；原子写无备份 | `core/src/agent/task_checkpoint.rs:41-57,101-147`; `core/src/plan/checkpoint.rs:67-78` | **P1**；无效文件隔离，禁止自动新建覆盖 |
| 其他局部偏好 | `session_state.json`、`swarm_config.json`、`assistant_scope.json`、`pet_prefs.json`、companion policy | 均无完整 schema 迁移 | 多处损坏回默认，下一次设置覆写；影响主要是偏好而非核心语料 | `core/src/model/tier.rs:631-671`; `core/src/mode/swarm.rs:14-47`; `core/src/assistant/scope.rs:84-126`; `core/src/gateway/pet.rs:257-322`; `core/src/assistant/companion.rs:518-537` | **P1**；统一“无效即只读” |
| Python 会话主库 | `PY/sessions.db` | **有 yoyo ledger 和高版本拒绝**；V001–V032；启动先迁移再 connect | 迁移失败阻断启动；有 `.pre-<id>.bak` 和进程锁；但备份失败只告警仍继续迁移，ledger 结构读取异常可被当空集 | `pyengine/src/opensquilla/gateway/boot.py:2947-2997`; `pyengine/src/opensquilla/persistence/migrator.py:458-548,653-735,724-834`; `pyengine/migrations/V001__initial_schema.py:37-59` | **P1**；备份失败必须中止，ledger 不可读必须 fail-closed |
| Python 配置 | profile `config.toml` | 有 `config_version=1`、弃字段转换、备份和原子替换 | TOML/校验错误上抛；迁移重写失败只告警并使用内存迁移结果；部分配置块有意 ignore unknown | `pyengine/src/opensquilla/gateway/config.py:3222-3296,3321-3339`; `pyengine/src/opensquilla/gateway/config_migration.py:23-39,300-356,661-712` | **P2**；保留机制，补高版本配置拒绝策略 |
| Python 记忆索引 | `AGENT/memory.db` | 有表列 `schema_version` 和索引 meta `v2`；连接时补列 | 索引版本不匹配直接 DROP；provider meta 变化清空；FTS 异常回 `[]`；无迁移备份 | `pyengine/src/opensquilla/memory/store.py:44-53,202-210,256-301,392-488,975-1049` | **P0**；禁止启动时破坏性重建，先备份并显式迁移 |
| Python scheduler | `PY/scheduler.db` | 无 DB 版本；JobStore 幂等补列与归一化 | 坏 payload 当 `{}` 后可能归一化写回；迁移无备份 | `pyengine/src/opensquilla/scheduler/persistence.py:351-456`; `pyengine/migrations/V002__scheduler_session_fields.py:1-17` | **P1**；坏 payload 不改写，纳入统一备份 |
| Python 审批 | `PY/approval_queue.sqlite` | 无 DB 版本；连接时补 deadline/resolution/claim 列 | 坏审批 params 变 `{}`，可能以错误参数恢复审批；DDL 无备份；Rust 离线读错又按 0 展示 | `pyengine/src/opensquilla/application/approval_queue.py:92-195,283-324`; `core/src/gateway/approvals.rs:114-175` | **P1**；解析失败拒绝加载该审批，离线计数报未知而非 0 |
| Python 渠道投递 | `PY/channel_delivery.sqlite` | 无 DB 版本；连接时补列 | 初始化错误上抛；schema 无统一版本/备份，需旧库样本验证全部 SELECT 列 | `pyengine/src/opensquilla/channels/delivery_store.py:151-200,202-295` | **P1**；补版本与旧库契约测试 |
| workbench 旧记忆 | workbench data `memory.jsonl` | **无迁移**；当前桥接 SQLite | 旧文件仅保存为 `legacy_path`，所有 store/query 走 CoreBridge，旧记忆不可见 | `workbench/backend/marguerite_workbench/engine.py:24-34`; `memory.py:39-85`; `core_bridge.py:525-564` | **P0**；发布前实现 JSONL→SQLite 导入和数量核对 |
| workbench 桥接库 | `core_bridge.db`，或自动发现的 Marguerite 核心库 | `BRIDGE_VERSION` 不是 DB schema 版本；只建 `memory_items` | 核心库不可写时回退 Local，可能造成记忆分裂；自动发现首个候选可能变化；无迁移备份 | `workbench/backend/marguerite_workbench/core_bridge.py:70-80,133-145,464-506,525-575` | **P1**；固定权威路径，降级必须显式阻塞或告警 |
| workbench KB | workbench data `kb.jsonl` | 无版本/迁移 | 坏行跳过；下一次 ingest 全量直写，丢失未加载行 | `workbench/backend/marguerite_workbench/kb.py:135-194` | **P0**；坏行使 KB 只读，备份后原子写 |
| workbench 文件卡 | data `files.json` | 无版本/迁移 | JSON/类型错误只告警并从空 cards 开始，后续 save 可覆写 | `workbench/backend/marguerite_workbench/file_intel.py:47-49,280-313` | **P1**；无效文件禁止保存 |
| workbench 会话日志 | SessionLog `<id>.jsonl`；FileIntel `sessions.jsonl` | 无版本；append-only | SessionLog 读取遇到坏 JSON 行会上抛，不会静默整文件变空；写入只 append | `workbench/backend/marguerite_workbench/events.py:93-137`; `workbench/backend/marguerite_workbench/file_intel.py:47-49` | **P2**；保留，增加坏行定位 |

## P0 清单（按根因计 6 类，覆盖 14 个存储路径）

### P0-1：自定义智能体会在降级加载后被自动覆写

- 证据：`core/src/agent/store.rs:84-89` 将 IO/JSON 错误统一 `unwrap_or_default()`；`:145-151` 首次访问立即 `seed_builtins()`；`:107-133` seed 有变化即 `save()`。
- 结果：旧文件字节仍在时可能先显示只剩内置项，随后原文件被内置项覆写；代码注释 `:91-96` 也明确记录了同族事故。
- 动作：只有 `NotFound` 能构造默认库；`Invalid/IOError/FutureVersion` 必须进入只读恢复态，禁止 seed-save。

### P0-2：计划迁移可把“采用失败”写成“迁移完成”

- 证据：`core/src/plan/mod.rs:571-596` 的 `adopt_snapshot` 结构错误只 return，没有错误结果；`:531-540` 随后仍 persist 并写 marker；`:515-525` 在解析前设置 `legacy_file_seen`，`:554-557` 又据此补 marker。
- 结果：旧 `plans.json` 可能保留在盘上，但应用不再读取，呈现为空计划；新 `plans/<session>.json` 损坏后也有同会话覆写链（`:722-766`）。
- 动作：`adopt_snapshot` 返回 `Result`；persist 后回读并比较 revision/run 数与源 hash，全部成功才写 marker。

### P0-3：任务队列以相同 ID 覆盖旧任务

- 证据：生产 RPC 使用空全局队列（`core/src/gateway/queue_rpc.rs:9-20,35-40`），`global()` 只 `TaskQueue::new()`（`core/src/automation/task_queue.rs:459-469`）；仓内 `restore_global` 没有生产调用点。序号从 0 递增生成 `q_N`（`:111-149`），保存是 `ON CONFLICT(id) DO UPDATE`（`:393-415`）。
- 结果：旧 `q_1` 等任务在新进程第一次 enqueue 时被覆盖；持久化错误还被 RPC 忽略。
- 动作：任何 enqueue 前必须完成 restore，并验证 `seq >= max(old_id)`；未恢复或冲突时拒绝写入。

### P0-4：Python 记忆升级采用破坏性重建

- 证据：`pyengine/src/opensquilla/memory/store.py:417-433` 对 `stored_version != SCHEMA_VERSION` 直接 DROP `chunks_fts/chunks/files/embedding_cache`；`:278-301` provider/分块 meta 变化先 DELETE 全部索引内容；`:1047-1049` FTS 错误返回空数组。
- 结果：旧库可以打开，但记忆检索为空，且索引原文和 embedding cache 被删除。Markdown/会话源文件并未在这些语句中删除（源目录见 `memory/manager.py:514-530`），**能否完整重建、重建前空窗多久不可判定**。
- 动作：先备份 `memory.db`，采用显式、可恢复迁移；重建只写新库，核对源文档数/chunk 数后再切换，禁止 DROP 唯一现成索引。

### P0-5：workbench 旧 JSONL 记忆没有读取路径

- 证据：`workbench/backend/marguerite_workbench/memory.py:42-47` 仅保存 `legacy_path`；`:63-85` 的 store/query/count 全部委托 CoreBridge；`core_bridge.py:533-559` 只选择核心或本地 SQLite。
- 结果：旧 `memory.jsonl` 不损坏、不报错，但新版本查询不到旧记忆，随后新数据写到另一份 SQLite。
- 动作：上线一次性导入，按 ID 去重并核对 L2–L7 各层条数；未导入完成不得切换权威存储。

### P0-6：同型“静默默认/跳行 → 全量覆写”家族（9 个存储）

| 存储 | 空读证据 | 覆写证据 |
|---|---|---|
| `knowledge-pages.json` | `core/src/memory/pages.rs:41-50` | `:61-89,96-118` |
| `cross_project_facts.jsonl` | `core/src/memory/writeback.rs:409-417` | `:299-344,386-432` |
| `synapse.json` | `core/src/memory/synapse.rs:396-407` | `:381-393,425-428`; `core/src/memory/cross_project.rs:579-605` |
| `workspaces.json` | `core/src/gateway/workspaces.rs:78-84` | `:86-105,188-223` |
| `team_compositions.json` | `core/src/gateway/team.rs:43-47,487-500` | `:503-553` |
| `local_models.json` | `core/src/gateway/local_models.rs:303-309` | `:311-317,1040-1075` |
| `assistant_pins.json` | `core/src/assistant/brief.rs:107-114` | `core/src/gateway/assistant.rs:94-144` |
| `pet_state.json` | `core/src/workbench/pet.rs:114-125` | `:128-133,187-209` |
| workbench `kb.jsonl` | `workbench/backend/marguerite_workbench/kb.py:145-157` | `:170-194` |

统一动作：加载结果必须区分 `Missing / Valid / Invalid / IoError / FutureVersion`；只有 Missing 可以默认初始化，其他状态一律禁止自动保存，原文件先改名隔离并保留。

## P1 清单

1. **Rust `sessions.db` 无 DB 版本、无迁移备份，且逐行吞错**：DDL 在 `core/src/persistence/session.rs:162-310`，列表丢弃坏行在 `:614-642`。建议优先复用 harness 的高版本拒绝，再补事务与备份。
2. **Rust 配置写盘可制造下一次启动故障**：`config.yaml` 直接写在 `core/src/persistence/config.rs:932-945`；`.env` 读失败当空在 `:1047-1081`；`models.json` 直接写在 `core/src/model/registry.rs:561-567`。建议统一原子写和 `.bak`。
3. **共享“原子写”仍有直写回退**：`core/src/persistence/mod.rs:106-149` 在 rename 失败时退回 `std::fs::write`，与该文件 `:92-98` 自己描述的半截风险冲突。建议 rename 失败即报错，不得截断旧文件。
4. **Rust 短期/长期/经验/感知记忆缺少统一升级保护**：短期旧表复制后 DROP 在 `core/src/memory/short_term.rs:254-303`；感知先删后插在 `core/src/memory/sensory.rs:143-180`；记忆栈初始化失败静默 None 在 `core/src/gateway/chat.rs:1435-1486`。
5. **运行台账把读取故障当成“没有任务/没有用量”**：`schedule` 在 `core/src/schedule/mod.rs:305-337`，`long_running` 在 `core/src/automation/long_running.rs:474-533`，`turn-checkpoints` 在 `core/src/agent/turn_checkpoint.rs:302-335,463-481`，`usage` 在 `core/src/usage/mod.rs:137-155`。这些状态后续写回前必须阻断。
6. **Python 主库有最完整的迁移器，但备份不是硬前置**：`pyengine/src/opensquilla/persistence/migrator.py:653-683` 明确备份失败不中止，`:724-735` 也写明该策略；既有测试甚至固定“backup fails, migration continues”（`pyengine/tests/test_persistence/test_migrator.py:999-1013`）。建议发版策略改为备份失败即中止。
7. **Python 降级守卫存在盲区**：`migrator.py:495-510` 在 ledger 结构性读取错误时返回空集，`:531-537` 随即跳过高版本检查；`:698-721` 的 post-apply 校验不能保护“旧二进制打开新库”的启动前路径。建议结构错误返回 None 并 fail-closed。
8. **Python scheduler / approval 把坏 JSON 当空对象**：`scheduler/persistence.py:418-456`、`application/approval_queue.py:283-324`。审批参数和调度 payload 不能在解析失败后继续归一化写回。
9. **沙箱快照恢复不是失败原子操作**：`core/src/sandbox/snapshot.rs:197-289` 在完整逐文件验证前就 unpack 到工作区，mismatch 只报告；`:25-56,197-223` 未见 `manifest.schema` 校验。建议 staging 验证后切换。
10. **恢复元数据可被默认状态覆盖**：`core/src/recovery/mod.rs:45-65`、`core/src/agent/task_checkpoint.rs:120-147`。无效 checkpoint/index 必须隔离而不是自动新建。
11. **workbench 桥接可能分裂权威存储**：`core_bridge.py:464-506,533-564` 自动选首个候选，核心不可写又回退 Local。建议固定绑定并记录 store UUID，禁止静默切换。
12. **大量库只有 `CREATE IF NOT EXISTS`，没有高版本拒绝**：除 harness 外，本审计 Rust 生产 SQLite 未见 `PRAGMA user_version`（对照唯一命中 `core/src/harness/ledger.rs:231-258`）。建议统一 DB 头版本、备份、事务、迁移后校验四件套。

## 旧库验收测试方案（只给方案，未实现）

### A. 最小真实样本包

分别保留一份 **0.2.17** 和 **0.2.19** 的完整 profile，不停留在“按当前 DDL 猜一份旧库”。每个样本至少包含：

1. **会话与配置**：`sessions.db`（含一条普通会话、一条含 thinking/工具输入输出/耗时/NULL 新列的会话、一条非中文内容、一条 running/失败 turn）、`config.yaml`、`.env` 的脱敏形状副本、`models.json`、custom providers。
2. **计划与队列**：自定义 `agents.json`；旧单文件 `plans.json`；至少一个 `q_1` 的 `task_queue.db`；`long_running.db`、`turn-checkpoints.db`、任务 checkpoint 各一条未完成记录。
3. **记忆**：Rust 长期/短期/经验/tiered/sensory DB，知识页、跨项目事实（含一条 superseded）、突触图；Python 每 agent `memory.db` 及对应 Markdown 源文件，记录其索引版本和 provider meta。
4. **bot 与项目状态**：至少两个 bot 工作区，各有 sentinel 文件；workspaces/team/pins/pet/local model 各一条自定义记录。
5. **审批与调度**：`schedule.db`、Python `scheduler.db`、`approval_queue.sqlite`（pending/approved 各一）、`channel_delivery.sqlite`（pending ingress/outbox 各一）。
6. **恢复与缓存**：一个沙箱 snapshot（manifest + archive）、一个 spool 文件及指纹、recovery index、session projection、tool ledger、audit、usage。
7. **workbench**：旧 `memory.jsonl`、`kb.jsonl`、`core_bridge.db`、文件卡、session JSONL，各含可全局搜索的唯一 sentinel。

每个 SQLite 样本必须同时保存：数据库一致性副本、`-wal`/`-shm` 状态说明、`integrity_check`、`PRAGMA user_version`、表/列清单、逐表行数、应用层导出。复制在线库应使用 SQLite backup API；不要在写入中直接复制单个 `.db` 文件冒充一致快照。

### B. 必加的故障/边界变体

- 空文件、半截 JSON、合法 JSON 错误顶层、旧记录缺新必填字段、未来版本字段、UTF-8 非 ASCII 内容。
- `plans.json` 完整但 `plans/legacy.json` 损坏；marker 已存在但 legacy 缺失；persist 成功而 marker 失败。
- Python `memory.db`：无版本、当前版本、旧版本、未来版本、provider meta 不匹配、FTS 损坏。
- `task_queue.db` 含 `q_1/q_2` 且生产恢复被故意置于失败状态。
- 备份路径被目录占用、目标目录只读、磁盘满、每个 DDL/copy/marker 步骤后模拟进程退出。
- 带未 checkpoint 的 WAL、另一个进程持有 DB 锁、旧二进制尝试打开已升级库。

### C. 验收流程

1. **冻结基线**：旧版启动一次并导出用户可见数据；记录每个 sentinel 的 ID、正文 hash、行数和应用层数量，再完全退出旧进程。
2. **隔离**：将样本复制到临时目录；所有 `MARGUERITE_CONFIG_DIR`、`MARGUERITE_DATA_DIR`、`OPENSQUILLA_HOME`、workspace 和 workbench data 都指向副本。禁止任何路径落回真实 profile。
3. **预检门槛**：新版在任何 init/seed/migrate/save 前生成全量快照和 manifest。备份不存在、不可读、`integrity_check` 失败或空间不足时，必须拒绝写入；这是发布验收的第一条。
4. **首次启动**：采集进程退出码、启动日志、健康状态和所有迁移 ID。启动失败可以是可接受的安全结果；**静默空数据不是**。
5. **语义核对**：逐个打开 sentinel 会话、工具消息、计划、队列、bot 文件、审批和记忆；比较升级前后应用层导出，而不只比较 SQLite 行数。所有原始用户数据必须仍在；允许的派生索引重建要单独列清单。
6. **幂等**：完全退出后第二次启动新版；不得再次应用迁移，不得再次重写内容相同的用户文件，sentinel 和语义导出保持不变。
7. **故障注入**：逐项复现 B 类变体。任何一步失败都必须保留可恢复的原始库，不得写完成 marker，不得返回假 `ok:true`，不得把读取错误显示为空列表。
8. **回滚分为两种，不混为一谈**：
   - **备份恢复回滚**：恢复升级前副本，旧版必须启动且全部 sentinel 可读；这是必须保证的底线。
   - **旧二进制直接读新库**：0.2.17/0.2.19 对升级后数据库要么正确读取，要么以“数据库版本较新”明确拒绝；不得空读、清表或覆写。当前无版本存储能否做到，需实测，不能预设可以。
9. **发布证据**：输出每类存储的 before/after 导出 diff、迁移清单、备份路径与 hash、两次启动日志、故障注入结果、回滚结果。任一项“未测”都不得写成通过。

### D. 最小通过标准

- 0.2.17 和 0.2.19 两套真实样本均完成“首次启动→数据仍在→二次启动幂等→备份恢复回滚”。
- 所有 P0 项都有反例：旧文件不可解析时应用明确报错且**原文件字节不变**；task queue 新 ID 不冲突；plan marker 不在空迁移后产生；memory 不在唯一现成索引上 DROP。
- 所有 P1 数据库都有版本检查、迁移前备份、迁移失败原子回滚或拒绝启动的证据；不能只验证“当前版本新建库能用”。

## 不确定项（不可判定，不猜）

1. **真实 0.2.17 / 0.2.19 的每份生产 schema 与当前代码的精确差异不可判定**：本次遵守只读约束，没有通过历史 git 对象或真实用户库取证。现有 Python 测试覆盖的是合成旧库（`pyengine/tests/test_gateway/test_usage_upgrade.py:46-166`），不能替代这两个 Marguerite 版本的真实样本。
2. **P0 的实际触发率不可判定**：代码链已确认，但旧版本正常文件是否恰好触发每个反序列化失败，需要 A 类样本验证。
3. **Python 记忆 DROP 后能否从 Markdown/会话完整重建不可判定**：源文件未被这些 DROP 删除，但 source 开关、历史源覆盖、同步周期与 embedding 成本会影响恢复；重建前“记忆为空”的风险已成立。
4. **旧二进制直接读取已升级 SQLite 的兼容性不可判定**：补可空列通常较温和，但旧查询、索引、触发器、row decode 和 Python yoyo guard 各自不同，必须实测。
5. **workbench `memory.jsonl` 的真实存量与格式代次不可判定**：当前代码明确没有导入路径，但是否所有 0.2.x 用户都有该文件，需样本确认。
6. **recovery index 丢失后底层 SideGit 快照能否人工枚举恢复不可判定**：本次只确认标签索引会默认并被覆写，未运行恢复流程。
7. **未执行任何运行时结论**：未启动新版、未运行迁移、未做性能或长时驻留验证；本报告不能替代上述验收。
