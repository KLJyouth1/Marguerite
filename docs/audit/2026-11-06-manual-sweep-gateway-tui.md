# Gateway / TUI 逐文件人工审查记录（2026-11-06）

> 收口口径：原始 **96 个文件均已取得逐文件回读结论**。本报告区分「前序改动」「本路补改」「静态发现的未闭合缺陷」与「实际执行过的验证」。除第 2.1 节列出原始计数的项目外，其余行为验证均为 **未验证**；静态回读不等于测试通过，也不等于文件内全部缺陷已经闭合。

## 1. 覆盖表

### 1.1 范围与跳过原因

| 目录 / 范围 | 原始文件数 | 已读 | 跳过及原因 |
|---|---:|---:|---|
| `core/src/gateway/*.rs` | 93 | 93 | 无。五个保护区文件及 `chat.rs` 测试模块只读，不计为跳过 |
| `core/src/gateway/market_install/*.rs` | 1 | 1 | 无 |
| `tui/Cargo.toml` | 1 | 1 | 无 |
| `tui/src/main.rs` | 1 | 1 | 无 |
| `tui/tests/**` | 0 | 0 | 目录不存在，不计为跳过 |
| **合计** | **96** | **96** | **无枚举后跳过** |

- 原始规模：Gateway **94 个 Rust 文件、67,595 行**；TUI **2 个文件、48 行**；合计 **96 个文件、67,643 行**。行数是扫描开始时的原始口径，后续改动不回写该快照。
- 枚举排除了 `target/`、`node_modules/`、`.git/`：分别为构建产物、依赖目录和版本控制元数据，不属于产品源码。
- 唯一真实 Gateway 子目录是 `core/src/gateway/market_install/`，其中只有 `tests.rs`；生产实现位于根目录 `market_install.rs`。
- `tui/src/main.rs` 是薄启动壳；主要 TUI 命令面和 effect 在范围外的 `core/src/tui/**`，本报告不把薄壳回读外推为整个 TUI 行为已验证。
- 保护区只读：`local_models.rs`、`workspaces.rs`、`mode.rs`、`methods.rs`、`task_ball.rs` 与 `chat.rs` 测试模块。`core/src/gateway/policy_store.rs` 在磁盘上不存在，未计入 94 个文件；实际同名文件是范围外的 `core/src/sandbox/policy_store.rs`，同样保持只读。

### 1.2 回读方式

- 主会话及前序现场已覆盖 57 个 Gateway 文件；本轮对剩余 37 个重新取得明确结论，`session_changes.rs` 不重复阅读。
- 子组回传只作为线索；主会话对候选缺陷按当前代码触发链做了独立抽查。没有再把“后台组曾运行”当作已读证据。
- 未以测试列表代替产品代码阅读，未用 `git diff` 有无倒推“无问题”。第 4 节的归属只说明改动来源，不代表健康状态。

## 2. 真实缺陷清单

### 2.1 实际验证记录与原始计数

| 验证对象 | 命令 / 检查 | 原始结果 | 边界 |
|---|---|---|---|
| Core lib 编译 | `cargo check -p marguerite-core --lib` | **exit 0，15.48s**；仅 `chat.rs:1212` 的 `register_running_task` 未使用警告 | 新鲜结果，覆盖 goal/line/onboarding/sidecar 四处补改；之后三处测试反例补修尚未再编译 |
| TUI 包 | `cargo test -p marguerite-tui` | **exit 0；0 passed / 0 failed / 0 ignored** | 只证明包可构建；包内没有用例，界面分支未验证 |
| 环境变量登记 | `python scripts/check-setting-readpoints.py` | **exit 0；switches=18 / registered=36 / dangling=0；AUDIT_NAME=setting-readpoints OK** | 按现有 schema 补登 `MARGUERITE_LEGACY_UI`，未发明新机制 |
| `gateway::team` | `cargo test -p marguerite-core --lib gateway::team` | **exit 0；8 passed / 0 failed / 0 ignored / 5627 filtered out** | 前序同任务现场计数；保存失败用例真实打到 `TEAM_COMPOSITIONS_SAVE_FAILED` |
| `gateway::formation` | 同族定向命令 | **exit 0；5 passed / 0 failed / 0 ignored / 5660 filtered out** | 日志：`E:\agent-work\gateway-tui-manual-sweep\formation-tests.log` |
| `gateway::memory_import` | 同族定向命令 | **exit 0；12 passed / 0 failed / 0 ignored / 5653 filtered out** | 日志：`memory-import-tests.log` |
| `gateway::update` | 同族定向命令 | **exit 0；12 passed / 0 failed / 0 ignored / 5653 filtered out** | 日志：`update-tests.log`；未覆盖“当前写入项自身恢复失败”反例 |
| 范围差异卫生 | `git diff --check -- core/src/gateway tui scripts/setting-readpoints.json docs/audit/2026-11-06-manual-sweep-gateway-tui.md` | **exit 0**；仅 Git 的 `workspaces.rs` CRLF 提示 | 非编译或行为验证 |
| Gateway 范围测试 | `cargo test -p marguerite-core --lib gateway::` | **exit 101；795 passed / 6 failed / 3 ignored / 4874 filtered out；100.66s** | 失败为 capability_scan 1、chat 3、models 1、sessions_portability 1；日志：`gateway-tests.log` |
| 首轮四处补改的相关用例 | `gateway::goal`、`gateway::onboarding`、`gateway::line`、`gateway::sidecar_proxy` | `paused_goal_remains_resumable`、`blocked_requires_three_rounds_and_structured_validation`、`probe_success_requires_a_model_payload`、`router_allows_capability_preview_without_gateway_token`、`store_is_bounded_and_never_leaves_the_declared_directory` 均为 **ok** | 位于上述 795 个通过项内；`line` 新增条目级错误分支仍无专门故障注入验证 |
| capability 双/单反斜杠专项 | `cargo test -p marguerite-core --lib gateway::capability_scan::tests::mixed_case_rules_still_match_lowercased_source -- --exact`；对 `single_backslash_windows_unauthorized_path_is_detected` 使用同族命令 | 两项均 **exit 0；各 1 passed / 0 failed / 0 ignored / 5679 filtered out** | 日志：`capability-mixed-green.log`、`capability-single-green.log`；原断言未改 |
| models / sessions_portability 单例复验 | 两个 `-- --exact` 定向命令 | **未验证** | 均在编译阶段以 exit 101 阻断：范围外 `core/src/doctor/tests.rs:89,100` 的 `E0603 private function`，未进入测试执行 |
| `chat.rs` 三个首轮失败用例的单例复验 | memory hooks、retry、concurrent retry，均为 `-- --exact` | 三项均 **exit 0；各 1 passed / 0 failed / 5679 filtered out**；分别耗时 3.04s / 2.25s / 1.92s | 只证明单例通过；首轮并行范围测试的失败事实保留，不改写成并行套件全绿 |

没有运行 `scripts/verify.sh --clean --all`，原因是用户明确要求不跑全量测试、不得新建 target，且当前多路共用同一工作树。本报告不作全仓完成或通过声明。

### 2.2 前序改动与本路补改逐文件复核

> 下表的“改动”是当前工作树中客观存在的实现，不是验证结论。除 2.1 已有原始计数者外，验证列均为 **未验证**。同文件若仍有反例，列在“剩余问题”中，不能用该行改动去掩盖。

| 文件 | 缺陷与前序改动 / 本路补改 | 静态复核与剩余问题 | 验证 |
|---|---|---|---|
| `artifacts.rs` | 编辑写失败增加回滚报告；下载补 Origin、真实长度与流读错误传播（`:220-374`） | 写入与恢复仍均为 `fs::write`，恢复也失败时可能留半文件 | 未验证 |
| `auth.rs` | 仅 `NotFound` 生成 token；非法 UTF-8、权限等错误不再覆盖既有凭据（`:31-55`） | 权限收紧失败仍 best-effort，但已有告警 | 未验证 |
| `baota.rs` | 凭据读取/解析失败不再伪装成未配置或完整配置（`:96-134`） | WebUI 消费侧仍有缺口，见第 3 节 | 未验证 |
| `cache.rs` | 训练可达改查完整 dream 链；能力统计改取统一 registry（`:157-259`） | 未见新增假数据 | 未验证 |
| `capability_scan.rs` | 前序统一 ASCII 小写；**本路补改**：越权路径检测前折叠重复反斜杠，覆盖源码中的 `C:\\Users\\...` 转义形态（`:212-234`）；新增 `single_backslash_windows_unauthorized_path_is_detected` 防止普通路径回归 | 首轮混合大小写用例仍漏转义 Windows 路径；已针对成因调整，未改规则或原断言 | 首轮 **FAILED**；双/单反斜杠专项复验均 **exit 0，各 1 / 0** |
| `chat.rs` | 生效配置门禁、同会话接受门闩、并发幂等认领、partial 审计状态对齐（`:433-708,822-1078`） | 仍有第 2.3 节所列幂等、插话、abort、消息 ID 等问题 | 首轮三项 **FAILED**；三个单例复验均 **exit 0，各 1 / 0**；测试模块未改 |
| `chat_memory_hooks.rs` | 裁剪改同目录临时文件 + rename；失败保留原文件并告警（`:64-127`） | 未见新增半文件路径 | 未验证 |
| `clarify.rs` | 选项外文本仅在自由文本/`allow_other` 接受；单选多值拒绝（`:326-350`） | 非字符串标量与混合数组仍有非法输入折叠 | 未验证 |
| `collab.rs` | 台账读写错误显式化、原子保存、端口范围与删除不存在校验（`:29-149`） | SSH `-i` 顺序与并发读改写仍未闭合 | 未验证 |
| `config.rs` | 嵌套密钥写删、计划配置和 patch 的读取/保存错误开始显式传播（`:22-50,280-335,489-497`） | dot-path 写钥与 `config.get` 回退仍有反例 | 未验证 |
| `custom_providers.rs` | store 读错不再当空、激活错误显式化、验证要求模型载荷（`:129-193,856-897,1544-1760`） | 请求头密钥回显及跨文件半写仍在 | 未验证 |
| `formation.rs` | 显式坏任务不再被替换；配置损坏在执行前失败；执行结果按 verdict 投影 | `FORMATION_RUN_NOT_PASSED` 分支缺专门反例 | **5 / 0 / 0** |
| `goal.rs` | 前序补齐 mutation/read 的 terminal 投影；**本路补改**：Paused/Blocked 不再标 terminal，新增暂停恢复断言并扩展阻塞恢复断言（`:77-100,313-362`） | 前序改法会把可恢复状态禁用的回归已针对成因调整 | 暂停、阻塞两个相关用例均为 **ok** |
| `harness_rpc.rs` | 台账启用与查询失败分开投影，操作错误不再回 `enabled:false`（`:18-33`） | 各 `query_failed` 分支缺直接覆盖 | 未验证 |
| `kb.rs` | 经验库初始化/查询错误与项目图坏项不再静默成功（`:53-189`） | `Path::exists()` 仍会把 metadata 失败当不存在 | 未验证 |
| `line.rs` | 名册/运行记录读取失败、写后记录被裁与裁剪失败开始显式返回；**本路补改**：目录条目、metadata、mtime 错误全部进入 `pruneErrors`，使 `bounded:false`（`:1135-1229`） | 新增条目级错误分支缺故障注入验证 | 既有 `store_is_bounded_and_never_leaves_the_declared_directory` 为 **ok**；新分支未验证 |
| `llm_profile.rs` | 激活/回退补错误传播、active 回滚和含凭据生效配置重载（`:114-499`） | 空钥不清旧槽、删除失败仍成功、凭据先写无整体回滚 | 未验证 |
| `long_running.rs` | RPC 区分 `memoryChanged` 与 `persisted`，非法 stage 不再静默当 execute（`:23-94`） | 本文件无直接新增 RPC 失败用例 | 未验证 |
| `market.rs` | 路径校名、唯一 tmp/backup、非法版本段不再按 0（`:26-33,475-512`） | `market.search` 仍丢弃坏清单报告 | 未验证 |
| `market_install.rs` | 配置错误、残留文件、停用依赖、回滚删除和批量截断均改为显式结果（`:121-1747`） | 内置清单仍忽略请求版本 | 未验证 |
| `market_install/tests.rs` | 增加停用依赖、未登记同版文件、坏 managed 清单与批量边界用例 | 缺内置异版本反例 | 未验证 |
| `market_remote.rs` | 配置读取错误改返回 `REGISTRY_LOAD_FAILED`（`:86-169`） | 合法 JSON 的畸形索引仍可假空成功 | 未验证 |
| `mcp.rs` | 删除不存在服务器改返回 `MCP_SERVER_NOT_FOUND`（`:192-207`） | add/update 对可选字段错误类型仍静默保留旧值 | 未验证 |
| `media_edit.rs` | 回退版本改 checked conversion，拒绝 u32 溢出（`:46-85`） | 静态语义一致 | 未验证 |
| `memory.rs` | search/list/stats 故障不再变空表或六项零计数（`:80-116,243-527`） | WebUI 消费侧仍有缺口，见第 3 节 | 未验证 |
| `memory_import.rs` | 文件写入、receipt 与 undo 增加整链回滚及失败状态保留 | 相关成功/失败链有定向用例；不覆盖所有外部 I/O 反例 | **12 / 0 / 0** |
| `models.rs` | 档案加载错误显式化；切换/删除 active 后镜像配置并发布快照；**本路补修测试夹具**：两个档案补齐必填 `label`（`:723-740`） | 首轮用例因夹具缺 `label` 得到 `missing field label`；产品代码未为此改动 | 首轮 **FAILED**；复验被范围外编译错误阻断，未验证 |
| `native.rs` | 自动行牌 64 步上限改返回 `AUTO_STEP_LIMIT`，不再假成功（`:97-167`） | 缺上限专项测试；`seat` 默认 0 是另一未闭合项 | 未验证 |
| `onboarding.rs` | 配置读取失败、离线字段与探测载荷开始显式处理；**本路补改**：模型载荷字段为 `null` 时不再连接成功，并加入反例（`:877-883,1222-1233`） | `mode:null + defaultTier` 的“实际应用字段”判定仍需另审 | `probe_success_requires_a_model_payload` 为 **ok** |
| `ops_dispatch.rs` | host id/process 映射真实注册项；未注册 host 不再回落 localhost（`:118-222`） | 请求、地址与 credential ref 同源 | 未验证 |
| `orchestrate.rs` | single 落盘顺序修正；未授权请求不留记录；team/swarm 的 `ok:false` 不再冒称编排成功（`:296-525`） | single 新顺序缺直接回归 | 未验证 |
| `packs.rs` | wait/kill/stdout 错误分类，无效/越界/空产物不再假成功（`:254-472`） | `artifactId` 仍可能在登记被过滤时返回 | 未验证 |
| `plugin_status.rs` | 坏注册表不再解释为全部启用，错误时隐藏槽位（`:136-209`） | 清单/patch 装配失败仍可整体 `ok:true` | 未验证 |
| `plugins_mcp_rpc.rs` | 坏清单逐项返回错误，列表补 `degraded`（`:47-235`） | 新错误分支缺直接测试 | 未验证 |
| `plugins_rpc.rs` | 探针唯一化、详情读取错误显式化、删除说明按真实结果（`:78-231`） | managed 删除复活根因在运行时模块 | 未验证 |
| `plugins_runtime.rs` | 坏注册表写保护、回滚失败与扫描错误显式化（`:298-885`） | managed 目录未处理，重启可重新登记 | 未验证 |
| `prompt_experiment.rs` | 过期 fallback 不再永久冷却；`last_seq` 改取真实最新记录（`:368-609`） | evaluate/report 到期与环形裁剪边界缺直接覆盖 | 未验证 |
| `protocol.rs` | 握手协议缺省、类型与溢出改显式校验（`:857-881`） | Hello 的 16 MiB 限制仍只有声明 | 未验证 |
| `queue_rpc.rs` | 入队/调序/状态操作区分内存变化与完整持久化（`:40-160`） | 底层逐行 autocommit 仍可能部分落盘 | 未验证 |
| `sandbox.rs` | 恢复成功同时要求归档校验和零 mismatch（`:228-246`） | 底层 unpack 中途失败不是原子恢复 | 未验证 |
| `sandbox_paths.rs` | 目录/条目读取失败改错误或 `truncated:true`（`:132-138,358-387`） | 现有测试主要覆盖根目录失败 | 未验证 |
| `security_seam.rs` | 审批增加规范化参数指纹，改参不能复用（`:130-210`） | 未据此宣称所有生产审批链均已接线 | 未验证 |
| `security_seam_tests.rs` | 增加改参拒绝、原审批未消耗及原参数仍可执行断言（`:98-143`） | 键序等价由指纹自身测试承担 | 未验证 |
| `selfevolve.rs` | history 读取失败不再默认空；拒绝空/不可能的测量（`:116-225`） | 上游坏 JSONL 行与重复读取仍可造成部分视图 | 未验证 |
| `server.rs` | 侧车半注册、更新假回退、握手/Origin、HTML 换壳与 API 前缀限流分别收紧 | 启动副作用先于 bind、非法请求无响应仍未闭合 | 未验证 |
| `session_timeline.rs` | DB 行读取错误显式化；create→delete 净变更为 noop；失败影响总体 `ok`（`:167-1040`） | 200 条截取及跨文件整体回滚仍缺失 | 未验证 |
| `sessions.rs` | list/create/patch/abort 增加错误、持久化与真实取消状态（`:155-1328`） | 空标题、台账删除、200 条标题搜索仍未闭合 | 未验证 |
| `sessions_insights.rs` | 坏行不再被 `filter_map` 丢弃；system 行结束上一工具轮（`:95-267`） | 静态未见新增问题 | 未验证 |
| `sessions_portability.rs` | 导出保留 tool outcome/截断标记；导入可寻址 ID、设置预校验、事务回滚；**本路补修测试夹具**：创建导入数据库父目录（`:883-886`） | 全跳过仍成功、截断再导入漏报仍在；首轮设置用例因父目录不存在而 `ok:false` | 首轮 **FAILED**；复验被范围外编译错误阻断，未验证 |
| `shipped_gate.rs` | 权重/运行时应答与部署台账取 AND，调用方不能单方制造通过（`:211-258`） | 台账读错等同未部署，且不是实时权重探测 | 未验证 |
| `sidecar_proxy.rs` | 能力预览豁免收紧到 GET/HEAD + 32 位小写 hex，传输失败回 502；**本路补改**：旧测试令牌改成真实形状（`:138-150,892-903`） | 路由回归已执行 | `router_allows_capability_preview_without_gateway_token` 为 **ok** |
| `skills.rs` | 目录扫描降级、覆盖计数去重、trigger 非字符串拒绝（`:93-390`） | 插件桥接 `BridgeReport` 仍被列表/搜索/reload 丢弃 | 未验证 |
| `system.rs` | 配置读错可见，doctor 不用旧配置，model source 改取 active 档案（`:25-139`） | 轻量 JSON 判定与完整注册表加载仍有口径差 | 未验证 |
| `tactics_rpc.rs` | 查询失败不再误报 disabled；run token 缺省时饱和汇总条目（`:41-145`） | 两个新增分支无专属测试 | 未验证 |
| `task_receipt.rs` | 全量检查先裁决再截展示；退出码优先；非法窗口与模糊验证拒绝（`:94-615`） | 恰好 200 条会误报 changesTruncated | 未验证 |
| `team.rs` | 组合加载改显式错误、原子保存；配置损坏在登记前失败；未知名册拒绝 | `register` 内 `persist_quiet` 仍可让登记写失败被接受 | **8 / 0 / 0**；该余项未覆盖 |
| `trust_rpc.rs` | 撤销先删库；授予失败撤内存并报告恢复错误（`:21-174`） | 静态顺序自洽 | 未验证 |
| `update.rs` | 本地读取失败显式化；前序写入与 `syncedAt` 失败增加逆序恢复和回执字段 | 当前写入项自身恢复失败、配置恢复失败仍可让回执过强 | **12 / 0 / 0**；余项未覆盖 |
| `workspace.rs` | 缺 `content` 不再默认空串清文件；`disabled` 混合数组写前拒绝（`:65-89,404-441`） | 新分支缺专属测试 | 未验证 |
| `tui/src/main.rs` | `Config::load()?` 不再以默认配置掩盖损坏；旧界面仅接受 `MARGUERITE_LEGACY_UI=1` | 包内 0 用例，只能确认构建 | **0 tests** |

### 2.3 回读确认的未闭合缺陷

> 本节均为当前代码可静态指认的问题；“建议验证”是下一步证伪方式，不是已执行记录。除本轮四处补改外，这些条目没有在本轮继续扩大修改。

| 文件:行 | 问题与为什么构成缺陷 | 处理 / 建议验证 |
|---|---|---|
| `chat.rs:489-497,682-699,1186-1204` | `_retryAttempt` 可由外部 `chat.send` 直接注入，绕过 `chat.retry` 的库内末条限制并不写用户行 | 未改；用全新文本 + 内部字段调用，检查是否出现隐身执行 |
| `chat.rs:559-630,2692-2743` | 跨重启幂等只查内存；DB 判重结果被忽略；追加失败也继续接受，可能重复执行或宣称持久接受 | 未改；重建运行时重放同 ID，并注入 append 失败 |
| `chat.rs:1367-1479,3953-3984` | steer 活性检查与入队分离，回合结束后仍可 `accepted:true`；队列身份可能落到下一轮 | 未改；用屏障交错结束/入队并检查队列 |
| `chat.rs:1277-1325` | abort 忽略调用方 `taskId`，迟到旧请求可取消新回合；无任务也发 Done，审计未统一收口 | 未改；A 已完成、B 运行中时对 A 发 abort |
| `chat.rs:4168-4185` | `user_message_id/message_id` 填的是 task id，不是历史消息的真实 `hist-N` 身份 | 未改；比较 send 响应与随后 history 的消息 ID |
| `chat.rs:1654-1668` | 长/短期记忆写失败后仍清 sensory，丢失下次重试数据 | 未改；分别注入两侧写失败 |
| `chat.rs:3465-3492` | 工具结果成功状态未知时被 `unwrap_or(false)` 伪作失败进入行为台账/hooks | 未改；提交缺少 `ok/is_error` 的工具帧 |
| `chat_turn_recovery.rs:91-168` | 生产未接入 `observe_turn`；多项收口失败后仍发布“已安全收口”，磁盘可保留 running | 本路未改；真实 `chat.send` 注入 panic，再分别注入 checkpoint/DB 写失败 |
| `clarify.rs:352-367` | `null`/对象被字符串化，混合数组非法项被丢弃后仍推进队列并 `ok:true` | 未改；真实 RPC 提交 null、对象、混合数组 |
| `collab.rs:161-173,231-243` | `-i` 位于 destination 后，被 OpenSSH 当远程命令参数而非本地身份文件 | 未改；假 ssh 捕获 argv，断言选项顺序与远端命令不变 |
| `collab.rs:103-148` | 台账读改写无互斥，两个成功请求可后写覆盖先写 | 未改；屏障让两个 add 在 load 后交错写盘 |
| `sessions.rs:1178-1183,1247-1250` | 空标题被接受，底层空串 no-op，RPC 却返回新空标题成功 | 未改；patch 后重新读取 DB 标题 |
| `sessions.rs:800-823` | DB 删除后，台账删除失败只反映在一个聚合布尔，`deleted` 与 `ok` 仍成功，重启可复活 | 未改；注入台账文件/快照目录删除失败 |
| `sessions.rs:924-944,1028-1035` | 标题/ID 搜索只取最近 200 个会话，最旧唯一标题可不命中且无截断声明 | 未改；构造 201 个会话搜索最旧标题 |
| `session_load_bench.rs:143-200` | 基准不检查 `ok`、行数或 needle 命中，功能回归为空也能输出 summary | 本路未改；令列表/历史/搜索返回空，探针应失败 |
| `session_timeline.rs:1090-1110` | 只读最近 200 条却把长度当全量，目标窗外改动可静默遗漏 | 未改；构造 201 条并回退最旧所在窗口 |
| `session_timeline.rs:883-1040` | 多文件回退中前序路径已改、后续失败时无整体恢复，也没有成功路径清单 | 未改；第二项内容过期时检查第一项是否仍被改 |
| `sessions_portability.rs:615-723` | 全部会话导入失败/跳过仍恒 `ok:true` | 未改；导入单会话非法消息并检查响应 |
| `sessions_portability.rs:126,311-394,565-723` | 导入不读 `truncated/messagesTruncated`，截断导出再导入会丢尾部却漏报 omitted | 未改；做超限导出→导入往返对账 |
| `server.rs:338-422` | 侧车、调度器等先于端口绑定启动；bind 失败后后台副作用已发生且任务未取消 | 未改；预占端口并检查侧车/提醒副作用 |
| `server.rs:626-659` | JSON 解析失败或缺 method/id 仅日志 + continue，客户端只能等超时 | 未改；WS 发送带 id 缺 method 请求，应收结构化错误 |
| `methods.rs:1825-1840`（保护区） | Python 成功信封内的 `ok:false` 仍镜像写 Rust；镜像失败又保留原成功状态 | 他人改动未动；分别注入 Python 业务失败和 Rust 写失败 |
| `methods.rs:1921-1935`（保护区） | 侧车超时映射 INTERNAL_ERROR 且统一可重试；写操作副作用未取消，重试可能重复写 | 他人改动未动；用延迟写侧车核对错误码、取消和副作用次数 |
| `mode.rs:253-263`（保护区） | 切出 Bloom 后未发布新生效配置，后续聊天可能继续读旧 Bloom 快照 | 他人改动未动；预置 Bloom 快照后切 Agent 并检查下轮路由 |
| `task_ball.rs:369-400`（保护区） | 文档称与默认 `sessions.list` 同口径却取 200；同时忽略列表 `ok/degraded/error` 并始终健康 | 他人改动未动；构造 51 个运行会话及 DB 读取失败 |
| `native.rs:75-95` | `seat` 缺失或类型错误默认 0，可在座位 0 时直接执行真实动作 | 未改；省略/传字符串 seat，要求错误且房态不变 |
| `protocol.rs:894-914` + `server.rs:626-689` | Hello 宣称 `max_frame_bytes=16 MiB`，入站未执行该上限 | 未改；发送 16 MiB+1 请求，应关闭或结构化拒绝 |
| `local_models.rs:303-308,859-864,1502-1527`（保护区） | 台账读错/坏 JSON 默认空，后续可覆盖原台账；档案加载失败也 `ok:true` | 他人改动未动；注入坏 JSON/权限错误并回读原文件 |
| `local_models.rs:1749-1783`（保护区） | Ollama 档案先落盘再激活/reconcile，无完整快照恢复 | 他人改动未动；分别注入激活、reconcile 失败 |
| `local_models.rs:1882-1921`（保护区） | 微调进程先 spawn，台账后保存；保存失败留下无 PID 台账的运行进程 | 他人改动未动；注入台账写失败并检查子进程 |
| `workspaces.rs:78-83,139-147`（保护区） | 注册表读错当空、DB 故障当 `taskCount:0`，后续可覆盖注册表 | 他人改动未动；破坏 workspaces.json 与 sessions.db |
| `workspaces.rs:432-469`（保护区） | history.delete 只取 1000 条，超量残留仍整体成功 | 他人改动未动；构造 1001 条关联会话 |
| `llm_profile.rs:114-163` | 密钥先于协议校验/档案保存写删，后续失败无回滚；空凭据分支不删除旧槽 | 未改；旧钥场景注入非法协议、保存失败及空钥保存 |
| `llm_profile.rs:571-575` | active.remove 不区分“本无密钥”和“删除失败”，仍 `removed:true` | 未改；使 `.env` 不可写并重启核对 |
| `custom_providers.rs:287-335,557-581` | Authorization/x-api-key 等请求头原样落盘并经 RPC 回传，违背“明文密钥只落 .env” | 未改；用假密钥扫描 store 与所有响应 |
| `custom_providers.rs:535-555` | models.json 加载失败默认空 profile/active，list 可假健康，remove 影响面判断可被绕过 | 未改；损坏 models.json 后 list/remove dry-run |
| `custom_providers.rs:744-857` | 密钥迁移、custom store、模型档案分步写入，无跨文件回滚 | 未改；在协议切换各写入点注入失败 |
| `config.rs:611-616` | dot-path 密钥写忽略失败；空值不清旧钥，仍可 `ok:true` | 未改；注入 `.env` 写失败与空钥清除 |
| `config.rs:71-73` | `config.get` 把读取/解析失败静默回退到启动快照，陈旧数据无降级标记 | 未改；启动后破坏 config.yaml 再读取 |
| `market.rs:254-289,394-413` | 坏清单/技能装载失败被搜索丢弃，表现为普通空结果 | 未改；用坏清单搜索，要求 skipped/error 可见 |
| `market_install.rs:1314-1329,1371-1379` | 内置清单无视请求版本直接 ALREADY_INSTALLED；内置 v1、请求 v2 仍成功 noop | 未改；增加内置异版本用例 |
| `market_remote.rs:98-109,189-217` | 合法 JSON 但无有效条目数组被当空索引，`success:true,total:0` | 未改；HTTP 夹具返回错误对象或错误类型字段 |
| `plugins_runtime.rs:174-180,464-500` | 删除不清除/封锁 managed 目录，重启 discover 可重新登记并默认启用 | 未改；临时 managed 插件删除后重开运行时 |
| `plugin_status.rs:63-89,204-219` | 清单/patch/装配错误降级为空集，整体 `ok` 却只看注册表 | 未改；新进程注入坏件并要求 degraded |
| `packs.rs:408-413` | 登记函数过滤 `_helper.py` 等文件时，RPC 仍返回台账中不存在的 artifactId | 未改；交叉检查 artifacts.list，无登记不得给 ID |
| `mcp.rs:46-52,132-150` | `url/command/enabled` 错误类型被当未提供，更新仍保存成功 | 未改；传 `enabled:"false"`、`url:123`，要求配置不变 |
| `skills.rs:103-138,195,300` | 插件桥接报告被丢弃，坏插件导致技能缺失时列表/搜索/reload 仍可成功 | 未改；注入坏插件清单并检查 degraded/errors |
| `goal.rs:77-100` | 前序将 Paused/Blocked 也标 terminal，会使 UI 禁止 resume | **本路补改**；暂停恢复与阻塞恢复两个相关用例均为 **ok** |
| `line.rs:1184-1210` | 前序 `entries.flatten()`、metadata/mtime 失败 continue 可漏文件却仍 `bounded:true` | **本路补改**；既有有界性用例为 **ok**，新增条目级错误分支未验证 |
| `onboarding.rs:877-883` | 仅检查字段存在，`{"error":"bad gateway","choices":null}` 可连接成功 | **本路补改**；`probe_success_requires_a_model_payload` 为 **ok** |
| `sidecar_proxy.rs:892-903` | 路由已要求 32 位小写 hex，旧测试仍用 `cap-token`，测试与实现冲突 | **本路补改测试夹具**；`router_allows_capability_preview_without_gateway_token` 为 **ok** |
| `artifacts.rs:220-253` | 编辑写入与回滚均非原子，双失败可留下截断内容 | 未改；注入首次写与恢复写双失败并逐字节比对 |
| `kb.rs:53-55` | `Path::exists()` 把 metadata 失败也当不存在，可能继续按无库处理 | 未改；注入 metadata 权限错误 |
| `queue_rpc.rs:40-160` | `persisted:false` 只说明未完整持久化；底层逐行提交可能已写部分行，响应缺部分落盘清单 | 未改；在第 N 行注入失败并检查前后 DB |
| `sandbox.rs:228-246` | RPC 成功判定收紧了，但底层 restore 中途失败仍可留下部分工作区变更 | 未改；第 N 个 unpack 失败后核对工作区 |
| `selfevolve.rs:116-130` | 多次读取与上游坏行丢弃可使 history 各字段来自不同快照或部分为空 | 未改；注入坏 JSONL 并比较各字段同源 |
| `task_receipt.rs:257-274` | `len == 200` 被当截断，恰好 200 条时产生假截断告警 | 未改；构造恰好 200 与 201 条对照 |
| `team.rs:821-835` | `register` 内仍 `persist_quiet`，台账登记写失败可继续启动并返回 taskId | 未改；注入长任务 DB 写失败，检查响应与后台是否启动 |
| `update.rs:589-670,819-840` | 当前写入项自身恢复失败未计入 written/rollbackErrors；配置恢复失败也未完整入回执 | 未改；注入当前项替换及恢复双失败 |

### 2.4 已读无新增问题的文件

以下文件在当前静态回读范围内未发现需要新增缺陷条目；不表示其行为测试已经执行：

`_helpers.rs`、`a2a.rs`、`approvals.rs`、`assistant.rs`、`checkpoint_rpc.rs`、`content_moderation.rs`、`context_refs.rs`、`desktop.rs`、`devices.rs`、`elevated.rs`、`escalation_rpc.rs`、`events.rs`、`fleet.rs`、`ledger.rs`、`loopback.rs`、`loopback_event_tests.rs`、`loopback_tests.rs`、`mcp_router.rs`、`mode_route.rs`、`mod.rs`、`open_path.rs`、`pet.rs`、`rate_limit.rs`、`router.rs`、`session_changes.rs`、`session_read.rs`、`session_search.rs`、`vision.rs`、`tui/Cargo.toml`。

## 3. 跨界缺陷

> 本节只登记，不越权修改。保护区内的 Gateway 文件问题已列在 2.3，而不重复搬到本节。

| 文件:行 | 问题 | 处理 / 建议验证 |
|---|---|---|
| `core/src/cli/program.rs:169` | 仍用 `is_ok()` 判开关，`=0`、空值和任意字符串都会进入旧界面，与 TUI 已收紧的 `=1` 口径不一致 | 按用户要求只登记，不跨界改；用 `0/1/空值` 做启动分支对照 |
| `webui/src/composables/chat/useChatRpcEventHandlers.ts:1698-1788` | 主聊天未检查 Done 的 `reason:"partial"` / `completion_allowed:false`，仍写入 `run_status:succeeded` | 未改；注入 partial Done，主聊天不得显示成功 |
| `webui/src/components/skills/BaotaCredentialsDialog.vue:93-97,118-125` | 只读 `configured`，未展示 Gateway 新增的 `ok:false/error`，解析失败仍可能显示成普通未配置 | 未改；坏凭据 JSON 的端到端展示核对 |
| `webui/src/components/settings/MemoryLayersPanel.vue:333-339` | 未检查 list 的 `ok:false`，后端读取失败仍可能显示“0 条” | 未改；注入 list 故障并检查错误态 |
| `core/src/context/session.rs:468-487` | 台账 `remove` 用布尔混合“本不存在”和“删除失败”，调用方无法据此保证磁盘已清理 | 未改；删除失败后重载台账，要求错误可区分 |
| `core/src/persistence/session.rs:799-810`（保护区） | `update_summary` 对空串 no-op 却返回 `Ok(())`，是 sessions 空标题假成功的底层来源之一 | 未改；空串应拒绝或由调用方明确其清除语义 |
| `core/src/automation/long_running.rs:183-188,446-480,546-550`（范围外） | `register` 内直接 `persist_quiet`，团队调用方拿不到首次登记写失败；`persist` 自身有事务，但错误被入口吞掉 | 未改；注入 DB 失败，要求登记调用方能得到 Result |
| `core/src/automation/task_queue.rs:395-413`（范围外） | 持久化逐行 autocommit，无整体事务；中途失败可留下部分队列状态 | 未改；第 N 行失败后对账内存、DB 与 RPC |
| `core/src/sandbox/snapshot.rs:233-260`（范围外） | restore 逐个 `unpack_in`，中途错误直接返回，无工作区整体恢复 | 未改；中间项失败后核对已解包文件 |
| `core/src/harness/meta.rs:843-845`（范围外） | history 坏 JSONL 行静默丢弃，上层可能把残缺历史当完整 | 未改；坏行应进入错误或显式 degraded |

## 4. 归属统计

> 归属按本任务前序现场、保护区清单及本轮实际编辑确定，不把整个工作区的数百个改动硬归给本任务。**“本路修复”仅表示该文件存在本任务改动，不表示文件内所有缺陷已闭合。** 两个无 diff 但发现既有缺陷的文件标为“他人改动（未动）”，并在备注中明确它们是既有代码而非本路新改。

| 归属 | 文件数 | 文件 |
|---|---:|---|
| **本路修复** | **60** | Gateway 59：`artifacts.rs`、`auth.rs`、`baota.rs`、`cache.rs`、`capability_scan.rs`、`chat.rs`、`chat_memory_hooks.rs`、`clarify.rs`、`collab.rs`、`config.rs`、`custom_providers.rs`、`formation.rs`、`goal.rs`、`harness_rpc.rs`、`kb.rs`、`line.rs`、`llm_profile.rs`、`long_running.rs`、`market.rs`、`market_install.rs`、`market_install/tests.rs`、`market_remote.rs`、`mcp.rs`、`media_edit.rs`、`memory.rs`、`memory_import.rs`、`models.rs`、`native.rs`、`onboarding.rs`、`ops_dispatch.rs`、`orchestrate.rs`、`packs.rs`、`plugin_status.rs`、`plugins_mcp_rpc.rs`、`plugins_rpc.rs`、`plugins_runtime.rs`、`prompt_experiment.rs`、`protocol.rs`、`queue_rpc.rs`、`sandbox.rs`、`sandbox_paths.rs`、`security_seam.rs`、`security_seam_tests.rs`、`selfevolve.rs`、`server.rs`、`session_timeline.rs`、`sessions.rs`、`sessions_insights.rs`、`sessions_portability.rs`、`shipped_gate.rs`、`sidecar_proxy.rs`、`skills.rs`、`system.rs`、`tactics_rpc.rs`、`task_receipt.rs`、`team.rs`、`trust_rpc.rs`、`update.rs`、`workspace.rs`；TUI 1：`tui/src/main.rs` |
| **他人改动（未动）** | **7** | 保护区 5：`local_models.rs`、`workspaces.rs`、`mode.rs`、`methods.rs`、`task_ball.rs`；既有代码未改且发现缺陷 2：`chat_turn_recovery.rs`、`session_load_bench.rs`（后两者当前无 diff，未虚构为他人未提交改动） |
| **已读无问题** | **29** | Gateway 28：见 2.4 的 28 个文件；TUI 1：`tui/Cargo.toml` |
| **合计** | **96** | 与第 1 节原始覆盖数一致 |

辅助登记文件 `scripts/setting-readpoints.json` 不计入上述 96 个产品源码文件；本报告自身也不计入。未执行 `git commit` / `git push`，未回滚他人改动，未新建 target，未改版本号、门禁基线或保护区文件，未新增 `#[ignore]` / `#[allow(...)]` 来掩盖问题。
