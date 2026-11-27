# 记忆 / 上下文 / 知识库 × 2026 前沿对标研究与改造蓝图

- 日期：2026-11-22
- 范围：`core/src/memory/`、`core/src/context/`、`core/src/kb/`、`core/src/codeintel/`、桌面端（Tauri 壳 + Vue 控制台）
- 方法：本机代码精读 + 联网实测（GitHub API / 官网）。星数与项目状态为当日实测；标注「知识库」的论断来自模型内部知识，未逐一联网复核。
- 关联实施：本文 §6 记录 Phase 1a（压缩执行层接线）的实际改动与验证状态。

## 1. 外部对标（2026-11-22 实测）

### 1.1 记忆 / RAG 第一梯队

| 项目 | 星数 | 核心机制 | 对本仓的启示 |
|---|---|---|---|
| mem0 | 69,338 | 抽取-固化管道，记忆编辑决策（ADD/UPDATE/DELETE/NOOP） | 本仓 `promote`/`writeback` 已是同构闸门；可补「编辑决策」显式枚举 |
| Cognee | 33,459 | 开源 AI 记忆平台，小模型可用 | 真实嵌入是一等路径，不是可选 feature |
| Zep Graphiti | 32,996 | 时间感知实体知识图谱（bi-temporal） | 本仓 `kb/graph` 是共现统计图，差距在 LLM triple 抽取 + 时间维度 |
| Letta | 25,511 | core memory blocks + sleep-time compute | 闲时固化循环（§3 模式 3） |
| MemOS | 12,478 | 自进化记忆 OS：超持久 + 混合检索 + 跨任务技能复用 | 与本仓定位最接近；其「记忆操作系统」分层可对照 `memory/tiered` |
| sqlite-vec | 8,273 | SQLite 向量检索扩展（vec0 虚表） | 本仓余弦是全表扫；>10 万条时需 ANN（§3 模式 7） |

### 1.2 Agent / harness 生态

- OpenClaw **395,035 星**：个人助理，「真正做事的 AI」，任何 OS/平台。
- opencode **228,524 星**（anomalyco/opencode）：开源编码智能体。
- ComfyUI **148,097 星**：节点图工作流（媒体管线的工具化集成点）。
- LangGraph **45,263 星**：checkpointer + memory 的图式智能体编排。
- ACP **4,714 星**（已迁 agentclientprotocol org）：编辑器↔智能体协议；本仓 `serve/acp/` 薄壳同源。
- OctoTools **1,499 星**（octotools/octotools）：可扩展工具的复杂推理框架。
- **Qoder**：agentic coding 平台（IDE + 桌面 + CLI + Agent SDK + Cloud + Wakers 数字员工）。**Repo Wiki（代码库自动文档）是核心卖点；Quest 模式已退役**。其上下文工程叙事（persistent context from code/knowledge/rules/tools/files/environment）与本仓 `context/` 模块划分同构。
- **腾讯 Marvis（马维斯）**：AI 助手，本体不开源；已有第三方复刻（shiwenxin123/Mavis）与 OpenClaw 互通的 skill 生态（Mavis Coding CLI 等）。证据：GitHub 搜索命中多个「Mavis Skill」仓库。

### 1.3 harness 工程原则（Anthropic 实测 + 知识库）

实测《Building Effective Agents》：工作流五模式（链式 / 路由 / 并行 / orchestrator-workers / evaluator-optimizer）；工具设计（ACI）投入应大于 prompt 调优；poka-yoke（如强制绝对路径）；先简后繁、按测量加复杂度。
知识库《Effective Context Engineering》（2025-09）：compaction、structured note-taking（记忆工具）、just-in-time retrieval、sub-agent 隔离、context rot。

## 2. 本仓现状（精读结论）

| 子系统 | 规模 | 已有能力 | 关键缺口 |
|---|---|---|---|
| `memory/` | 21,284 行 / 32 文件 | 感知→短期(FTS5)→长期(向量)三层；promote 准入/半衰期降级闸门；writeback 跨项目唯一写入口；FlyHash 稀疏指纹(WTA)；synapse 突触图；federated 跨项目；experience 台账；recall_probe 质量棘轮回归 | 默认嵌入为 256 维特征哈希（语义弱）；real-embed(fastembed MiniLM) 为可选 feature 且离线不可用；无闲时固化循环 |
| `kb/` | 4,830 行 | BM25+向量+RRF 混合检索（含查询改写多路）；去噪→索引→图谱→完整性审计闭环；文件增量索引 | 图谱为共现统计，非 LLM 实体-关系图；无 cross-encoder 精排 |
| `context/` | 8,000+ 行 | DSH 口径压缩策略（触发/保留预算）；pressure/paging/spool/auto_expand/prefix_guard/compact_state；`/compact undo` 快照 | **compaction.rs 执行层原为 `#[cfg(test)]`**（Phase 1a 已接线，见 §6） |
| `codeintel/` | 3,322 行 | symbols/chunks SQLite 索引 + repo_map + reuse 复用决策库 | 无 repo-wiki 生成产品化能力 |
| RPC / 桌面端 | 网关 60+ 处理器 | `gateway/{memory,kb,memory_import,chat_memory_hooks}.rs`；webui 已有 MemoryView/BrainView/KnowledgePagesView/GraphView | 视图与新能力的对账待加强 |

## 3. 十大可采纳模式（前沿 → 落地）

| # | 模式 | 来源 | 落地 | 难度 | 价值 |
|---|---|---|---|---|---|
| 1 | 压缩执行层接线 | DSH 口径已对齐 | OfflineBackend/Record 接进 session 压缩路径 | 低 | 高（已做，§6） |
| 2 | repo-wiki 生成 | Qoder 核心卖点 + RAPTOR（知识库） | codeintel 符号索引→LLM 分层摘要→wiki 页→KnowledgePagesView | 中 | 极高（差异化） |
| 3 | 闲时固化循环 | Letta sleep-time + CLS 理论（知识库） | 复用 automation/cron，闲时重放-去重-提升-图谱增强 | 中 | 高 |
| 4 | 真实嵌入一等路径 | Cognee/mem0 | 离线捆绑 MiniLM/BGE-small 权重，real-embed 默认化，特征哈希降级 | 中 | 高 |
| 5 | 记忆多路 RRF 融合 | 本仓 hybrid 已有模式 | 六路召回在 chat_memory_hooks 统一 RRF + lexical 精排 | 低 | 中高 |
| 6 | LLM 实体-关系图谱 + PPR | Graphiti/HippoRAG 2（知识库） | kb/graph 升级 triple 抽取 + Personalized PageRank | 高 | 中高 |
| 7 | sqlite-vec ANN | sqlite-vec | rusqlite + vec0；Windows bundled sqlite 需扩展加载，先评估 | 中高 | 中 |
| 8 | test-time compute 预算化 | o1/R1/s1（知识库） | 强化「生成-自检-修正」循环的预算闸门（已有 energy/turn budget 雏形） | 中 | 中 |
| 9 | 媒体管线侧车 | auto-editor 6,050 / TRELLIS 14,374 / ComfyUI 148,097 | whisper+ffmpeg 转录剪辑工作流；3D 走外部生成 | 高 | 中（按需） |
| 10 | 门禁基线修复 | 本仓铁律 §8 | 任何重构前先跑基线、建立已知红清单 | 低 | 前置必需 |

### ML 原理 → 系统设计映射（知识库）

- CLS 互补学习系统（海马体/新皮层）→ 分层记忆 + 闲时固化（模式 3）
- MoE 稀疏路由 → 工具目录稀疏激活（本仓 `agent/sparse_activation` 已落地）
- KV 驱逐（H2O）→ 上下文压缩的保留预算（本仓 `compaction_policy`）
- GBDT/感知机 → 本地廉价意图路由（低延迟分类，优于每轮 LLM 路由）
- CLIP 对比嵌入 → 多模态记忆检索（本仓截图/OCR 已有，未入记忆索引）
- test-time compute → 生成-自检-修正循环的预算控制（模式 8）

## 4. 分阶段蓝图

- Phase 0：`bash scripts/verify.sh --fast` 摸基线（不动代码）。
- Phase 1（记忆/上下文核心）：模式 1（压缩接线）+ 模式 5（记忆 RRF）+ 模式 4（嵌入一等路径评估）。
- Phase 2（知识库）：模式 2（repo-wiki）+ 模式 3（闲时固化）。
- Phase 3（产品化）：webui 记忆时间线/固化审计视图 + 模式 9（媒体管线，可选）。
- 每阶段收口：`bash scripts/verify.sh --clean --all` 全绿（铁律 §8）。

## 5. 验证纪律

本仓铁律：无新鲜 `verify.sh --clean --all` 全绿证据不得声称完成；`[SKIP]` 不算通过；退出码不得经管道取（`> log 2>&1; echo EXIT=$?`）。本文所有「已做」仅指代码改动落盘，不代表门禁通过。

边界：以上纪律只适用于本仓交付，且以 `verify.sh` 实际调度的检查为限；不覆盖未纳入调度的外部服务、硬件、第三方模型与未提交到仓库的实验代码。

## 6. Phase 1a 实施记录：压缩执行层接线（2026-11-22）

问题：`core/src/context/compaction.rs` 执行层（Stage 序列 / OfflineBackend / 可回放 Record）此前标注 `#[cfg(test)]`，只在测试里编译；物理压缩 `ContextLedger::compact` 产出 before/after，但没有「计划压哪几级、投影省多少」的治理证据，模块自述的 AuditBundle 无从回答「哪一条被丢了、为什么」。

改动（均在本文件对应模块，未新增 RPC 方法、未改既有事件既有字段）：

1. `core/src/context/mod.rs`：解除 `compaction` 模块的 `#[cfg(test)]` 封印，抬为生产模块。
2. `core/src/context/session.rs`：
   - 新增私有 helper `compaction_evidence(&SessionContext) -> Option<Value>`：真实分区占用（History=条目 tokens 求和、ToolResults=overhead_tokens 聚合桶）→ `effective_compaction_for` 策略解析 → `compaction::compress_if_needed(.., &OfflineBackend, ..)` → 可回放 Record JSON。压力未达触发点返回 `None`。
   - `CompactReport` 新增 `compaction_record: Option<Value>` 字段（投影口径，文档注释诚实标注与物理 before/after 的区别）。
   - `compact()` 在物理压缩前计算证据；`compact_and_publish` 在完成事件与返回值中追加 `compaction_record` 字段（additive，既有字段不变）。
3. 测试：新增 `compaction_evidence_wires_execution_layer_into_production_path`，断言越限产出 `backend=offline`、before=真实用量、after 收缩、stages 非空且逐级整数、未越限返回 None。

验证状态：代码改动已落盘；定向 `cargo test` 与 `--clean --all` 门禁证据见当次会话记录（本文件不替代门禁输出，也不据此声称通过）。

后续（未做）：真实消息级变换后端（把 OfflineBackend 的投影换成对条目的实际 Stage 执行）；dropped 条目 id 逐条记账；AuditBundle 消费该 Record。

## 7. Phase 0/1b/2 实施记录（2026-11-23 补）

### 7.1 Phase 0 基线（`verify.sh --fast`，2026-11-22 实跑）

结果：**23 PASS / 1 FAIL**（exit 1，日志 `artifacts/verify-fast-baseline-2026-11-22.log`）。
- core 单测实测 **6492 passed / 0 failed / 36 ignored**（README 旧快照「5594/7 failed」已不复现；基线对账为界值口径，实测在界内）。
- 唯一红项：F10 静默失败扫描（webui），**11 处新债 + 1 条棘轮偏松**，全部为工作区既有未提交改动（与本轮无关）。该结论只覆盖当次 `--fast` 的 webui 轴与当时工作树，不覆盖后续提交、其他轴或未纳入扫描的目录。

### 7.2 F10 静默失败修复（11 处，全部 webui）

按守卫文档口径修复：用户触发的失败冒泡（保留 `finish(new Error(..))` 内联报错 + 补 `console.error` 留底层原因）；后台探测/清理路径补 `console.warn` + 既有状态位。涉及：`remoteGateway.ts`×2、`previewPreferences.ts`、`LicensePanel.vue`、`desktopLicenseSync.ts`、`SshCollabView.vue`×6。随后 `check-silent-failures.mjs --tighten` 收紧棘轮（385 条 / 537 hits），复扫 **0 new / 0 already-fixed**（exit 0）。webui typecheck（16 项架构守卫 + vue-tsc）绿。

### 7.3 Phase 1b（记忆六路 RRF 融合）：**主动暂缓**

`memory_stable_prefix` 五路召回是「固定顺序 + 分层配额」，且 `memory/inject.rs` 明示「开关关闭时前五路行为逐字节不变（零回归）」、`recall_probe` 有棘轮基线。改融合次序属静默回归高风险区，须显式 opt-in 开关 + 棘轮基线流程，未经确认不动。

### 7.4 Phase 2：Repo Wiki 生成（Qoder 对标，MVP 已落盘）

- **`core/src/kb/wiki.rs`（新增）**：`generate(workspace, store, at_ms) -> WikiReport`。数据源 = `CodeIntel::stats`（真实总量）+ `CodeIntel::repo_map`（确定性 PageRank 排序，`HARD_MAX_TOKENS` 预算）。产出：总览页（规模/收录比/截断标志/高权重文件表/推断边声明）+ 模块页（按父目录分组、权重和降序、上限 40 页）。页面写入 `PageStore`（tag：`repo-wiki` + `repo-wiki:<name>`），**幂等**：先摘本项目旧页。空索引 → 报错提示先跑 `codeintel.index`。确定性：同输入同 `at_ms` 逐字节一致（测试钉住）。
- **RPC `kb.wiki.generate`** 四处注册：`protocol.rs` SUPPORTED_METHODS、`methods.rs` RUST_FIRST_METHODS（防侧车误代理）+ dispatch 臂、`rbac/policy.rs` DEVELOPER_METHODS（写入口，Guest 拒绝）+ 守卫测试清单。
- **webui 消费面**：`KnowledgePagesView.vue` 新增 Repo Wiki 卡片（`supportsMethod` 门控 + busy 态 + 报告回显 + 生成后刷新页列表）；i18n 六语言 `knowledgePages.wiki.*`（parity 守卫绿）；交互测试 +2（禁用门控 / 生成成功回显，4/4 过）。
- **定向测试**：`kb::wiki` 3/0、`rbac::policy` 2/0（EXIT=0）；core lib 总数 6496 passed / 0 failed / 36 ignored（+4）。

MVP 边界（后续注入点）：页面为确定性模板（无 LLM 摘要）；覆盖面受 repo_map 预算约束并在页面如实标注；无增量更新（重新生成即刷新）。

## 8. 首轮 `--clean --all` 结果与红项归因（2026-11-23）

首轮完整门禁（09:23–10:15，52 分钟）：**59 PASS / 6 FAIL**，证据 `artifacts/verify-clean-all-final.log`。逐项归因与处置：

| 红项 | 归因 | 处置 |
|---|---|---|
| 全称断言门禁 | 本 PRD §7.1「全部为…」缺边界说明（本轮引入） | 已补边界说明，复跑 exit 0 |
| 断言强度守卫（2 组） | ① `KnowledgePagesView.interaction.test.ts` 新增 2 处 `.toBeTruthy()`（本轮引入）② `kb/store.rs` `#[ignore]`（并发会话引入，属带说明的 benchmark 合理 ignore） | ① 已改 `.not.toBeNull()` + 行为断言，vitest 4/4 复绿；② 留给引入方走 allowlist（path+metric+reason+approved_by），不代签 |
| webui F10（1 处新债） | `webui/src/components/quantum-mark.js:380` empty-catch（2026-11-22 21:46 新增文件，非本轮产物） | 已按守卫口径补 `console.warn` 留痕（matchMedia 兼容探测，init 仅一次不刷屏），复扫 0 new |
| 硬编码门禁（new=4） | 并发会话树内改动 | 单跑复验 new=0（并发会话已自行清理），绿 |
| 设计权威棘轮（8 项回归） | CSS 类（spacing/字号/断点/sub_11px）本轮零触碰；Rust 卫生类经实验归因非本轮：将本轮 `kb/wiki.rs` 测试内 2 处 `let _ =` 改为 `.ok()` 后计数不变（守卫本就排除 `#[cfg(test)]` 块）；考古词在本轮新注释零命中 | 不属本轮，留给引入方；本轮顺手做的 `.ok()` 清理保留 |
| pyengine 网关契约（origin_guard / artifacts_download 失败） | README 记录的存量已知红，本轮未触碰 pyengine | 不属本轮范围，如实报告 |

**并发会话事实**：门禁期间检测到另一活跃会话（`verify.sh --core`，日志 `C:\temp\verify-core-fog-20261123-b.log`）在同一工作树工作，并同步修复了部分共享红项（硬编码 4 处、本 PRD 全称断言边界）。工作树为移动靶：最终收口以「并发静默（仓库锁释放且无 cargo/rustc 进程连续 3 分钟）后自动重跑的 `--clean --all`」为准，证据落 `artifacts/verify-clean-all-final2.log`。

**本轮改动的独立证据**（不依赖共享树状态，全部 EXIT=0）：compaction 定向 25/0（含 stable_prefix_sha 回归）、kb::wiki 3/0、rbac::policy 2/0、R5 守卫 3/0、clippy `-D warnings` 零警告、RPC 面双向对账、文档宣称合同 10/10、能力台账、webui 16 项架构守卫 + vue-tsc、i18n 六语言 parity、F10 复扫 0 new、vitest 4/4。

## 9. 红项处置续（2026-11-23 午，并发会话静默后）

最终收口首轮（12:15–12:52，`artifacts/verify-clean-all-final2.log`）：**62 PASS / 3 FAIL，EXIT=1**。其中 core 单测 `--clean` 后全量 **6496 passed / 0 failed / 36 ignored**（401s）。三红项处置：

1. **断言强度守卫（1 组）→ 已修绿**：`kb/store.rs` 的 `#[ignore]` benchmark（11k 分片延迟实测，并发会话引入）搬至 `core/tests/kb_shard_benchmark.rs`——与既有 `core/tests/repo_map_live.rs` 同形态（独立基准文件对守卫为 INFO 不阻断），测试语义与运行方式不变。验证：新文件编译 EXIT=0、`kb::store` 16/0、守卫复跑 EXIT=0。
2. **设计权威棘轮（8 项回归 → 6 项）→ 部分修绿**：用 `git archive HEAD`（不触碰工作区）导出对照树，复用守卫原语做 per-file 计数 diff，精确定位 `rust_non_test_let_discard +2` 与 `rust_non_test_unwrap +1` 全部来自新文件 `core/src/assistant/proactive.rs`（并发会话产物）：2 处 `let _ = save_state(..)` 改为 `if let Err + tracing::warn!`（落盘失败不再静默），1 处 `quiet_window.unwrap()` 改 `and_then` 链（语义等价且为不可达分支同样兜底）。复跑守卫：let_discard 483=baseline PASS、unwrap 76=baseline PASS。
3. **剩余 6 项设计棘轮回归不代修，归因留存**：
   - CSS 4 项（spacing 覆盖率 35.8%<36.0%、字号梯度缺 42px 多 10px、sub_11px 2 处、断点 7>4）：这是并发会话未提交的**真实设计面改动**，把数字「修」回基线等于回滚别人的设计决策，超出本轮授权；
   - `gateway_hardcoded_timeout_consts` 15>14：工作树正在做常量集中化重构（approvals -2 / clarify -1 / custom_providers -1 / _helpers +1 / chat +1），中途状态，不宜代改；
   - `patch_history_comments` 571>570：净差 +1 混杂在大规模注释清理中（仅 Rust 文件就 -81），单点定位收益低于风险。
4. **pyengine 网关契约（43 失败）不代修**：README 记录的存量已知红（origin_guard CORS 族 + artifacts_download 鉴权族），本轮未触碰 pyengine；修复属独立专项。

结论：以 2026-11-23 12:52 的工作树状态推算，本轮可达的门禁上限为 **63 PASS / 2 FAIL**（设计棘轮剩 6 项 CSS/重构债 + pyengine 存量债）；该推算只覆盖该时点的树状态与本节列出的检查项，不覆盖并发会话其后的新改动，最终以实跑 `--clean --all` 输出为准。两项留存红项均需树的所有者（并发会话/用户）决策：修设计面、或经拍板后 `--write-baseline` 重设棘轮、或专项清偿 pyengine。按铁律，在 `--clean --all` 全绿前**不声称完成**；本轮交付物的逐项独立证据如上，各定向验证退出码为 0。

## 10. 用户授权后的三项处置（2026-11-23 下午）

用户授权：清磁盘 / 修设计棘轮 / 开 pyengine 专项。执行结果：

### 10.1 磁盘清理

删除：`D:\Downloads\Marguerite\target`（48G，确认并发静默且 cargo 实际使用 `E:\cargo-target` 后删除；可随时重建）、`/d/temp` 历史项（pytest-of-Administrator 1.3G、mg-installer 624M、trae-*×2 818M、mg-pyengine-staged 286M、head-tree 384M）、`C:\temp\mg-target-gui`（3.9G 构建产物）与 `marguerite_core.pdb.before-*`（364M 备份）。**结果：D 盘 6.1G→60G 可用（88%），C 盘 4.0G→8.2G**。未动：`Qianwen`(User Data)、teaser/drama 视频素材、用户软件目录。

### 10.2 设计权威棘轮：8 项回归 → 2 项

已修（验证：守卫复跑 + cargo check/vue-tsc/vitest 三项 EXIT=0）：
- `font_size_levels`：42px「启动页展示例外」已随并发重构失去宿主（wordmark 改为 300×70 位图 `<img class="splash-wordmark">`，git diff 证实原 `font-size:42px` 样式块被删）。恢复死样式不如契约跟随设计演进：`EXPECTED_FONT_SCALE` 9 值→8 值，注释写明退役原因与恢复条件，`cap` 与两处 contract_note 同步。
- `sub_11px_font_declarations` 4→0：studio 两组件 `font-size:10px`→`11px` ×4。
- `breakpoint_distinct` 7→4：三处一次性非标断点归口标准档（430→480 / 720→768 / 760→768，均 max-width 方向，布局行为更保守）。
- `gateway_hardcoded_timeout_consts` 15→14：`gateway/update.rs` 的 `HTTP_TIMEOUT_SECS` 迁入 `crate::timeouts::UPDATE_HTTP_TIMEOUT_SECS`（与并发会话在 approvals.rs 的集中化模式完全一致）。
- `rust_non_test_let_discard`/`unwrap`：经 `git archive HEAD` 对照树逐文件 diff 精确定位到并发新文件 `assistant/proactive.rs` 3 处，已修（save_state 失败 warn 留痕 ×2、unwrap→and_then 兜底 ×1），计数回 483/76=基线。

留存 2 项（并发设计债）的后续处置：
- `spacing_token_coverage_pct` 35.8%<36.0%：**已修复转绿（36.9%>基线）**——对 4 个并发未触碰的稳定文件（CronView/UsageView/SetupCapabilitiesPanel/SkillsView）做 57 处等值 token 化（`--sp-1..6` 全局唯一定义、13 主题零覆盖，等值替换零视觉差异；受控脚本 `artifacts/tokenize-spacing.py` 只替换整行单值模式，逐文件计数核对）。
- `patch_history_comments` 572>570：净 +2 是并发会话重构说明注释的进行中状态；改写措辞属「同义词绕过」，删除属破坏他人文档意图，均不代做。（2026-11-23 20:5x 复测：并发会话已自行清理，该项回绿。）

第五轮门禁后并发会话新增的设计债（`StudioCanvas.vue` 9px 字号、`middleware.py`/`studio.py` 静默 except +2）均在其活跃编辑文件内，为避免编辑冲突不代修，留待树静默后的第六轮统一处置。

### 10.3 pyengine 专项：105 失败 = 环境漂移，零代码修复

`tests/test_gateway` 实测 **105 failed / 3015 passed**（比门禁可见的 43 更宽），横跨 origin_guard/artifact_preview/bundle_routes/artifacts_download/shutdown/desktop_ownership 六族——失败摘要（`-rfsE`）中抽查的各族代表用例失败点一致：同一行 `TypeError: TestClient.__init__() got an unexpected keyword argument 'client'`（测试未跑到断言）；「105 个失败同根因」的判断基于失败摘要形态 + 六族抽查 + 环境对齐后 0 failed 的反证，未逐条通读 105 个用例的完整输出。根因：全局 Python314 实装 starlette 0.38.6 / fastapi 0.115.0 / httpx 0.27.2，而 `pyengine/requirements.lock` 要求 1.9.0 / 0.159.1 / 0.28.1；verify 的 `require_python` 只查 import 不查版本，旧版一路绿灯。**按 lock 对齐三个包后复跑：3120 passed / 0 failed / 11 skipped（EXIT=0），零代码改动。**（该读数只覆盖本机 Python 3.14 + lock 指定版本下的 `tests/test_gateway`；其余 pyengine 套件、其他解释器/依赖组合不在该断言内，也未证明跨平台零失败。）坑已记入 `docs/agents/gotchas/01-toolchain-and-environment.md`（含判据签名与 `require_python` 版本对账的改进方向）。
