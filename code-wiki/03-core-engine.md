# 03 · Rust 核心引擎（`core/`）

> 本文件按模块列出职责与关键类型/函数，引用格式 `路径:行号`。行号来自 2026-12-04 工作树。
> `core/src/lib.rs` 是模块清单的唯一权威（`pub mod` 列表）。

## 0. 库入口与二进制入口

| 位置 | 内容 |
|---|---|
| `core/src/lib.rs:5-136` | `pub mod` 声明全部模块（`agent` `assistant` `rules` `aris_brain` `audit_store` `automation` `bot` `brief` `browser` `cache` `chain` `cli` `codeintel` `collab` `context` `credentials` `deploy` `dev` `desktop_automation` `devices` `doctor` `domain` `e` `errors` `events` `games` `gateway` `genui` `goal` `governance` `guard` `harness` `intent` `kb` `line` `mcp` `memory` `mode` `model` `node` `observability` `orchestration` `ops` `persistence` `persona` `vault` `plan` `plugins` `poker` `proc` `projection` `pyengine` `rbac` `recovery` `research` `review` `miniapp` `platform` `router` `runtime` `sandbox` `schedule` `security` `serve` `session` `skills` `tactics` `team` `terminal` `timeouts` `tools` `tui` `types` `usage` `workspace` `vision` `workbench` `workflow`） |
| `core/src/lib.rs:143-151` | `#[cfg(test)] pub mod tests { dsh_e2e, test_serialization, team_kernel_e2e, joint_call, mock_http }` |
| `core/src/main.rs:19` | `fn main() -> std::process::ExitCode`：唯一进程退出点，把库层 `CliExit` 落实为退出码 |
| `core/src/main.rs:32-142` | `run_main()`：元信息早退 → Safe Mode（`--safe`）→ 半隔离告警 → `upgrade_guard` 启动快照 → 恢复信任授予与任务队列 → 无参数进 TUI、否则 `Program::run()` |

`main.rs` 的启动顺序有讲究：Safe Mode 必须在**任何 `Config` 读取之前**注入隔离目录（`:48-66`）；只读命令跳过启动快照以省约 40s（`:82-85`）。

## 1. CLI 路由层（`core/src/cli/`）

模块：`approval_host` `argv` `dslash` `output` `pipe_input` `preview` `program` `repl` `route`（`cli/mod.rs:7-15`）。

| 符号 | 位置 | 说明 |
|---|---|---|
| `SUBCOMMANDS` | `argv.rs:96-119` | 权威子命令白名单，**22 个**：`doctor` `model` `ledger` `mcp` `skills` `session` `exec` `deploy` `serve` `sandbox` `subagent` `team` `browser` `mouse` `chat` `gateway` `goal` `capabilities` `cache` `dispatch` `games` `export-diagnostics` |
| `parse_args` / `Args` / `CliMode` | `argv.rs`（`cli/mod.rs:17` 导出） | 自研解析器（不依赖 clap），模式为 `Interactive` / `Direct` / `Subcommand` |
| `Route` / `RouteTable` | `route.rs:12` / `:22` | `register()`（`:33`）注册 name+handler+desc；`route()`（`:51`）只对 `CliMode::Subcommand` 匹配 |
| `Program` | `program.rs:53` | `new()`（`:62`）注册 22 条路由；`run()`（`:126`）解析 → 顶层发现（version/help/usage/unknown）→ 加载配置（`apply_effective_model`）→ 初始化嵌入后端 → 日志 → 分发 |
| `handle_direct` | `program.rs:230` | 单指令模式；三段式降级：调用链 → 离线回显（`Orchestrator::analyze`，不调 LLM）→ 真实模型 |
| `ExitCode` / `CliExit` | `output.rs:10` / `:42` | 分层退出码（2/3/4/5/9） |
| `print_json_ok` / `print_json_ok_with_meta` / `print_json_err` | `output.rs:72` / `:111` / `:124` | JSON 包络 `{ok,data,meta}`，`meta` 固定含 `schema_version`（默认 `"1.0"`）与 `cli: "marguerite"` |
| `dslash` 8 种 kind | `dslash.rs:28-71` | `modlens` `usage` `pet` `games` `market` `router` `sidebar` `schedule` |
| `CLI_VERSION` / `print_top_help` | `cli/mod.rs:24` 导出 | 供 `tui/src/main.rs:20-25` 复用 |

`Program::run()` 内含 7 处 `std::process::exit`（`program.rs:120-125` 注明），**仅供 bin 调用**；库内（TUI/GUI/RPC/测试）必须改走返回 `Result<_, CliExit>` 的 handler。

## 2. Agent 运行时（`core/src/agent/`，40 个 `.rs`）

子模块（`agent/mod.rs:6-43`）：`benchmarks` `bloom_cache` `budget_policy` `capability` `capability_bench` `capability_cards` `capability_guard` `cost` `energy_budget` `expertise` `intent_election` `introspection` `multi_strategy` `network_recovery` `obs` `prefix_scope` `profile` `retry_guard` `role_context` `runtime` `sparse_activation` `store` `stream_loop` `subagent` `team` `team_contract` `timeout_learning` `tool_cache` `tool_catalog` `task_checkpoint` `tool_compress` `tool_cycle` `tool_schedule` `tool_schema` `trellis` `turn_budget` `turn_checkpoint` `worktree`。

对外 re-export（`agent/mod.rs:45-73`）：`AgentEvent` `run_tool_loop_streaming` `ToolResult` `CircuitBreaker` `trellis_wait_all` `AgentRuntime` `AgentState` `Message` `SessionContext` `SubAgent*` `Team*` `ToolCache` `ToolCycle` `ToolCall` `tool_fingerprint` `CircuitReason` `CircuitVerdict` `WorktreeManager` `cost_usd` `Price` `Pricing` `TurnCost` `BloomDecisionCache` `SemanticIntentCache` `SharedPrefixCache` `Persona` `CompressionReport` 等。

### 2.1 运行时状态机 `runtime.rs`

| 符号 | 位置 | 说明 |
|---|---|---|
| `AgentState` | `runtime.rs:49` | `Init` `Ready` `Running` `Paused` `Done` `Error(String)` |
| `SessionContext` | `runtime.rs:79` | 会话上下文；`add_message`（`:109`） |
| `AgentRuntime` | `runtime.rs:327` | 构造 `new`（`:445`）；setter 家族（`set_event_bus` `:483`、`set_experience_hint` `:496`、`set_stable_prefix` `:502`、`push_pending_steer` `:509`、`set_route_decision` `:525`、`set_bootstrap_max_tokens` `:531`、`set_defer_skill_catalog` `:539`、`set_mode_section` `:564`、`set_workspace` `:574`） |
| 生命周期 | `runtime.rs:1086` `init` / `:1108` `process_input` / `:2082` `pause` / `:2096` `resume` / `:2111` `interrupt` / `:2148` `reset` | |
| 回合执行 | `runtime.rs:1256` `chat_stream` / `:1275` `run_tool_loop` / `:1968` `run_tool_loop_stream` / `:1983` `run_tool_loop_stream_with_limits` | |

### 2.2 流式回路 `stream_loop.rs`

| 符号 | 位置 | 说明 |
|---|---|---|
| `AgentEvent` | `stream_loop.rs:93-158` | `StepStart` `TextDelta` `Thinking` `StepFinish` `ToolCall` `ToolResult` `DoomLoop` `OutputSuppressed` `Done` `Error` `BudgetExhausted` `BudgetUpdate` |
| `StreamAggregator` | `:166` | 事件聚合 |
| `detect_doom_loop` | `:280` | 同工具同参重复检测（阈值 `DOOM_LOOP_THRESHOLD`，中止常量 `DOOM_LOOP_ABORT`） |
| `run_tool_loop_streaming` | `:314` | 主入口；另有 `_with_disclosure`（`:344`）、`_with_limits`（`:397`）、`_with_disclosure_and_session`（`:414`） |
| `StreamingLoopParams` | `:379` | 静态参数：`checkpoint`、`provider_base_url`、`network_recovery_policy` |

### 2.3 工具循环 `tool_cycle.rs`

| 符号 | 位置 | 说明 |
|---|---|---|
| `ToolResult` | `tool_cycle.rs:21` | `Success` / `Error` / `Timeout`；`is_success` `is_error` `is_timeout` `data` |
| `ToolCall` | `:72` | `new`（`:88`）、`with_timeout`（`:106`）；`default_timeout_for`（`:186`） |
| `CircuitReason` / `CircuitVerdict` / `CircuitBreaker` | `:257` / `:313` / `:340` | `observe`（`:377`）按连续错误、60s 错误率、同参重复判定；`pause`（`:459`）、`pause_with_rollback_point`（`:471`） |
| `observe_tool_steps` / `pauses_task` / `tool_fingerprint` | `:495` / `:520` / `:532` | |
| `ToolCycle` | `:628` | `new`（`:662`）；builder：`with_unattended`（`:692`）`with_approval_gate`（`:698`）`with_workspace`（`:710`）`with_session`（`:716`）`with_tool_cache`（`:722`）`with_tool_compressor`（`:728`）；执行：`execute`（`:734`）`execute_sequential`（`:741`）`execute_parallel`（`:782`）`call_tool`（`:922`）；并发与迭代上限 `set_max_iterations`（`:928`）`set_max_concurrent`（`:933`） |

### 2.4 回合断点 `turn_checkpoint.rs`

模块头（`:1-20`）说明三要素：`messages`（已确定转录）、`batch`（当前工具批次 + 已完成结果 + 下一待执行下标）、`effects`（每次外写的序号与**与工具账本同源**的幂等键）。恢复时不重放非幂等写：只有账本明确 `completed` 才允许复用结果，否则产出 `TOOL_OUTCOME_UNKNOWN`。DB 路径可用 `MARGUERITE_TURN_CHECKPOINT_DB` 覆盖（`:250`）。

### 2.5 网络恢复 `network_recovery.rs`

`NetworkRecoveryPolicy`（`:11`，`from_env` `:37`）、`is_retryable_provider_error`（`:58`，仅 `NETWORK`/`TIMEOUT`/`SERVER`/`RATE_LIMITED`）、`NetworkRecovery`（`:66`，`attempts` `max_attempts` `max_wait_ms` `elapsed_ms` `next_delay` 指数退避 + 抖动）。

### 2.6 子代理与团队

| 符号 | 位置 | 说明 |
|---|---|---|
| `SubAgentConfig` | `subagent.rs:26` | |
| `subagent_timeout` / `subagent_tool_rounds` | `:52` / `:63` | |
| `SubAgentStatus` | `:97` | `Pending` `Running` `Completed` `Failed` `TimedOut` |
| `SubAgent` | `:116` | 含产物校验（`accept` `:279`、`reverify` `:298`）、进度上报（`for_run` `:335`、`register_member` `:411`、`emit` `:731`、`finish_run` `:808`） |
| `SubAgentManager` | `:859` | `new`（`:998`）、`scoped_to_root`（`:1036`）、`set_transcript_root`（`:1079`）；并发上限 `MARGUERITE_TEAM_MAX_CONCURRENT`（`:1337`） |
| `TeamMember` | `team.rs:25` | 角色、系统提示、子任务、模型路由意图/复杂度、P2P 依赖（`depends_on` `:149`） |
| `TeamMessage` / 邮箱 | `:42` / `:77` | `send` `send_to` `drain_for` `peek_for` `broadcast` |
| `TeamOutcome` | `:157` | |
| `Team` | `:176` | `member`（`:230`）`member_dep`（`:249`）`with_prefix_cache`（`:272`）`with_prefetch`（`:278`）`with_session`（`:284`）；`run`（`:295`）`run_p2p`（`:385`） |
| `trellis_wait_all` / `trellis_wait_any` | `trellis.rs` | 事件驱动等待（订阅 `*.tool_result`，按 `payload.tool == "expert"` 识别子代理结束），替代忙轮询 |

## 3. 模型层（`core/src/model/`，40 个 `.rs`）

子模块：`access` `bloom_failover` `byok` `cap` `capability_contract` `capability_matrix` `context_budget_prompt` `deepseek_recipe` `dsml` `dual` `ensemble` `ensemble_deep` `error_taxonomy` `failover` `failure_policy` `fleet` `llm` `media_capability` `model_id_guard` `omni` `omni_execution` `pairing` `persona` `prefetch` `preflight` `prompt_cache_audit` `prompt_contract` `prompt_layout` `provider_protocol` `registry` `router` `routing_contract` `selector` `thinking` `tier` `tokenizer` `weights` `wire`（`model/mod.rs:6-31`）。

| 符号 | 位置 | 说明 |
|---|---|---|
| `LLMProvider` | `llm.rs:72` | `OpenAI` `DeepSeek`（默认）`Anthropic` `AnthropicCompatible` `Custom{base_url}` |
| `AnthropicAuth` | `llm.rs:98` | `XApiKey`（官方）/ `Bearer`（兼容网关） |
| `speaks_anthropic_messages` / `anthropic_auth` | `:108` / `:119` | 协议与鉴权头分离 |
| `LLMConfig` / `LLMResponse` / `LLMClient` | `:129` / `:463` / `:684` | |
| `LLMClient` 构造与配置 | `:825` `new`、`:835` `with_cache`、`:842` `with_adaptive_profile`、`:860` `with_context_expansion`、`:871` `with_thinking`、`:881` `with_temperature`、`:890` `with_max_tokens`、`:900` `with_timeout_secs`、`:909` `with_max_thinking`、`:916` `with_long_context` | |
| 调用面 | `:1678` `chat_complete`、`:1835` `chat_complete_cached`、`:1938` `chat_complete_with_tools_cached`、`:2046` `warmup`、`:2077` `chat_complete_stream`、`:2337` `chat_complete_with_tools`、`:2485` `chat_stream_with_tools`、`:3042` `count_tokens` | |
| 工具桥 | `llm.rs:370` `bridge_content_action` | |
| URL 构造 | `llm.rs:809` `build_chat_url` | |
| 缓存落盘 | `:929` `save_cache` / `:938` `load_cache` | |
| `ModelRouter` | `router.rs:68` | `new`（`:209`）`new_with_cache`（`:218`）`new_with_credentials`（`:254`）`with_fallback`（`:300`）`with_fallback_chain`（`:312`）`failover_chain`（`:321`）`tier_candidate_chain`（`:438`）`with_tier_governance`（`:462`）`with_auto_tier`（`:505`）`add_rule`（`:532`）`select_model`（`:633`）`chat_for`（`:678`）`chat_for_capped`（`:692`）`chat`（`:707`）`chat_with_tools`（`:716`）`chat_stream`（`:810`） |
| BYOK | `byok.rs` | 密钥优先环境变量，持久化用 AES-256-GCM，解密失败明确报错（模块头 `:4-8`）；本地推理/回环端点豁免（`:127-193`） |
| 启动自检 | `preflight.rs`（`run_offline`） | 网关启动时离线判定 provider/窗口/密钥/BOM（`gateway/server.rs:386-395`）；联网判定留给 `marguerite model check` |
| 生效模型叠加 | `selector.rs`（`apply_effective_model`、`models_path`） | CLI/TUI/Gateway 三处会话入口统一叠加 `models.json` 的 active 档案 |

## 4. 工具层（`core/src/tools/`，69 个 `.rs`）

`tools/mod.rs:3-61` 声明子模块；`:63-81` re-export；`:92` `register_host_tools`（SSH + 只读 ops，编排器/CLI/ACP 必须同源注册）。

### 4.1 内置工具注册

`builtin.rs:109` `register_builtin_tools` / `:130` `register_builtin_tools_with_roots`（多根工作区，`roots[0]` 为主根）。注册项（`:142-220+` 实测片段）覆盖：

- 文件域：`read_file` `tool_output_retrieve` `write_file` `append_file` `list_dir` `find_files` `file_info` `grep` `codebase_search` `code_intel` `edit_file` `str_replace_editor` `apply_patch` `glob_file_search` `todo_write` `copy_file` `move_file` `delete_file` `delete_file_permanent` `restore_from_trash` `empty_trash` `make_dir`
- 执行：`shell_exec`（共享 `CommandGuard`）、`terminal`（真 PTY，转调 `sandbox.terminal.*`）
- 工作台面板：`artifacts_tool` `team_board_tool` `workbench_session_tool` `workbench_project_tool` `workbench_task_tool` `workbench_schedule_tool` `workbench_registry_tool` `workbench_govern_tool`
- 网络：`web_fetch` `http_request` `web_search` `web_research`（共享 `SsrfGuard`）、`browser`
- 系统：`system_control` `window_manage` `clipboard` `process_manage` `office_automation` `json_query` `diff` `count_lines` `read_env` `git`
- 多模态与媒体：`ocr_image` `ocr_screen`（引擎在 `vision::system_ocr`）、`MediaTool`（ffmpeg/ffprobe）、`ImageGenerateTool` `VideoGenerateTool`、代码打字动画/网页动效/Manim
- 代码执行与结构化输出：`code_exec` `structured_output` `tactics_tool`

### 4.2 工具可靠性与副作用账本 `reliability.rs`

| 符号 | 位置 | 说明 |
|---|---|---|
| `OUTCOME_UNKNOWN_CODE` / `NOT_STARTED_CODE` | `:68` / `:70` | `"TOOL_OUTCOME_UNKNOWN"` / `"TOOL_NOT_STARTED"` |
| `SideEffectClass` | `:83` | 副作用等级 |
| `ToolSemantics` | `:105` | `is_read_only` `is_idempotent` `allows_retry` `uses_ledger` |
| `classify_tool` | `:138` | 工具名 → 语义 |
| `READ_ONLY_TOOLS` | `:154` | 只读白名单（含 `read_file` `list_dir` `grep` 等） |
| `FailureMarkers` / `ToolExecutionScope` | `:267` / `:344` | |
| `RESTART_PROMOTED_EVENT` | `:525` | |
| `ArchiveProbe` / `LedgerProbe` / `LedgerEntryView` / `LedgerFilter` | `:610` / `:659` / `:676` / `:693` | 账本查询与过滤（对应 CLI `ledger list/resolve`） |
| `ReliabilityEvent` / `ReliabilityConfig` | `:1970` / `:2027` | |
| `ToolReliability` | `:2143` | 账本不可用时非幂等写 **fail-closed**：不派发，返回 `TOOL_OUTCOME_UNKNOWN`（`:2327`） |

### 4.3 桌面自动化 `computer_use.rs`

`NativeCmd`（`:67`）、`CaptureMode`（`:100`）、三个核心 trait：`ScreenPerception`（`:117`）`InputControl`（`:125`）`GuiGrounding`（`:164`）；实现 `OsComputerUse`（`:172`）；`Patch`（`:1266`）`GroundedCandidate`（`:1350`）`PatchGrounding`（`:1552`）；注册入口 `register_computer_use_tools`（`:2782`）。原生分辨率裁剪用 `png` crate（`core/Cargo.toml:54-58`）。

### 4.4 其他工具模块

`baota` / `baota_guard`（宝塔）、`blender`、`cli_anything`（GUI 应用 → 有状态 CLI）、`code2video` / `code_video` / `manim_video` / `web_video`、`detectorscope`、`file_change`（产物与文件变更台账：`record_file_change` / `list_file_changes`）、`frame_diff`（截图像素比对）、`ffmpeg_bin`、`fs_path`（`safe_resolve` 路径安全）、`git`（`GitRunner` / `SystemGitRunner` / `RecordingGitRunner`）、`image_gen` / `video_gen`、`layered`（分层图像编辑契约）、`media` / `media_edit` / `media_workflow`（DAG 禁环 + 断点续跑）、`ooxml`（Office 附件文本抽取）、`ops_tools`、`patch`、`port_names`（Python 网关工具名 → 桌面端真实注册名）、`skill_tools`、`ssh`、`structured_output`、`tactics_tool`、`terminal` / `terminal_backend`、`timeout_policy`、`trash`（自有回收站）、`versions`、`workbench` / `workbench_control`。

## 5. MCP（`core/src/mcp/`）

模块：`activation` `catalog` `client` `host` `registry` `server`（`mcp/mod.rs:6-11`）；导出 `McpClient` `McpContent` `McpTool` `McpToolResult` `ToolExecutor` `ToolRegistry` `McpServer`（`:13-15`）。

| 符号 | 位置 | 说明 |
|---|---|---|
| `ToolExecutor` | `registry.rs:21` | 统一 trait：`name` / `description` / `execute` / `input_schema` |
| `ToolInfo` | `:275` | 工具目录项 |
| `ToolVerdict` / `ToolTraceRecord` / `ToolAccessPolicy` | `:323` / `:340` / `:358` | `allows`（`:414`）`allowed_tools`（`:419`）`denials`（`:424`）`trace`（`:429`）`check`（`:444`） |
| `OverwriteRecord` / `RemovalRecord` | `:305` / `:315` | 覆盖与移除审计 |
| `ToolRegistry` | `:517` | `new`（`:587`）`set_mcp_activation_view`（`:604`）`set_turn_allowed_tools`（`:629`）`scoped`（`:646`）`access_policy`（`:661`）`workspace_root`（`:668`）`with_reliability`（`:681`）`register_local`（`:719`）`replace_local`（`:746`）`legacy_aliases`（`:780`）`add_mcp_client`（`:789`）`remove_local`（`:816`）`get_tool`（`:836`）`list_tools`（`:870`）`catalog`（`:907`）`list_tools_async`（`:950`）`has_tool`（`:973`）`remove_tool`（`:1003`）`execute_local_tool`（`:1032`）`local_tool_count`（`:1139`）`describe_local_tools`（`:1157`）`describe_mcp_tools`（`:1187`） |

## 6. 技能与插件

| 符号 | 位置 | 说明 |
|---|---|---|
| `SkillSource` / `Skill` / `SkillRegistry` | `skills/registry.rs:34` / `:46` / `:87` | `register`（`:105`）`register_batch_ranked`（`:113`）`unregister`（`:272`）`get`（`:288`）`list`（`:293`）`find_by_intent`（`:300`）`update_rating`（`:333`）`increment_uses`（`:339`）`rank_histogram`（`:350`） |
| `SkillLoader` / `SkillEngine` | `skills/loader.rs` / `skills/engine.rs` | `SkillLoader::new(skills_dir).load_all()` 只扫顶层（`docs/agents/07-third-party.md:36-38`） |
| `Plugin` trait | `plugins/mod.rs:53` | `meta` / `on_load` / `on_unload` / `capabilities` / `execute` |
| `PluginRegistry` | `plugins/mod.rs:80` | `register`（`:92`）`load_all`（`:108`）`unload_all`（`:119`）`invoke`（`:126`）`list_meta`（`:145`） |
| `ServiceContainer` | `plugins/di.rs:38` | `provide`（`:47`） |
| `PluginLoader` | `plugins/di.rs:481` | `discover`（`:536`）`context_leak_suspects`（`:598`）`reload_plugin`（`:658`）`guarded_provide`（`:777`） |
| `PluginManifest` | `plugins/manifest.rs` | 必填 `name`/`version`/`description`；可选 `capabilities`/`hooks`/`slash_commands`/`subagents`/`skills`/`dependencies`（`docs/agents/07-third-party.md:26`） |

## 7. 记忆（`core/src/memory/`，41 个 `.rs`）

### 7.1 楼层开关（唯一事实源 `layers.rs`）

| 楼层 | id | 注入内容 | 实现位置（`layers.rs:16-26`） |
|---|---|---|---|
| 1 感知 | `sensory` | 当前会话历史消息 | `gateway::chat::session_history_messages` |
| 2 短期 | `short_term` | 末条快照（默认）/ 滚动摘要（可选） | `memory_stable_prefix` 第二路 |
| 3 长期 | `long_term` | 向量长时池 | 同上 |
| 4 召回 | `recall` | user/feedback/auto/project 四类 | 同上第三路 |
| 5 跨项目 | `cross_project` | 其他项目经验 | 同上第一路 |
| 6 知识 | `knowledge` | 知识库相关片段 | `kb::gateway::auto_recall` |
| 7 行为 | `behavior` | 当前会话最近动作台账 | `memory::behavior::recent_session_events` |
| 8 分层稀疏 | `tiered` | flyhash 近邻 | `memory::inject` |
| 9 经验 | `experience` | 踩坑/决策/模式台账 | 同上第四路 |

| 符号 | 位置 | 说明 |
|---|---|---|
| `FLOOR_ORDER` | `layers.rs:44` | 9 项，顺序是 UI 与文档的公共契约 |
| `LOCKED_FLOORS` / `lock_reason` | `:62` / `:65` | `sensory` 不可关闭（关掉等于删会话历史） |
| `LayerSwitches` | `:76` | 8 个持久化开关（`tiered` 不在此结构） |
| `ResolvedLayers` / `from_config` / `load` | `:120` / `:140` / `:156` | 读配置失败时**全开**（记忆是增强不是门禁）；`sensory` 即使配 `false` 也按 `true` |

### 7.2 其他关键文件

| 文件 | 关键符号/职责 |
|---|---|
| `recall.rs` | `MemoryCategory`（`:37` 区分类）、`RecallHit`（`:70`）、`PersistentKV`（`:89`）、`MemoryBackend` trait（`:185`）、`KbBackedMemory`（`:205`） |
| `inject.rs` | 第六路 tiered 的进程级单例接线；`remember`（`:183`）`tier_counts`（`:237`）`tier_limits`（`:277`）；默认关闭（`memory.tiered_enabled`） |
| `tiered.rs` / `tiered_store.rs` | 分层稀疏记忆与 SQLite 落盘 |
| `vector.rs` | `sqlite-vec` 经 `sqlite3_auto_extension()` 静态注册进 bundled SQLite；`ensure_extension_registered`（`:180`）必须在 `Connection::open*` 前调用 |
| `schema.rs` | FTS5 建表：主路 `memory_fts` 用 `unicode61`，辅路 `memory_trig` 用 `trigram`（`:119-137`） |
| `sensory.rs` `short_term.rs` `long_term.rs` | 三层沉淀骨架 |
| `cross_project.rs` `behavior.rs` `experience.rs` | 跨项目、行为台账、经验台账 |
| `embedding.rs` / `embedding_real.rs` | 嵌入后端（默认零依赖特征哈希；`real-embed` feature 走 fastembed） |
| `compact.rs` `curve.rs` `importance.rs` `scoring.rs` `promote.rs` `segment.rs` `temporal.rs` `synapse.rs` `flyhash.rs` `lexical.rs` `retrieval.rs` `retrieval_intent.rs` `candidate.rs` `pages.rs` `projection.rs` `writeback.rs` `governance.rs` `hooks.rs` `home_memory.rs` `federated.rs` `memstore.rs` `migrate.rs` `gateway.rs` `recall_probe.rs` `bench27a.rs` | 压缩、评分、晋升、分词、检索、治理、迁移等 |

中文检索依赖 `jieba-rs`（`core/Cargo.toml:90-97` 注释说明 FTS5 `unicode61` 把无空格中文整句当一个 token）。

## 8. 上下文引擎（`core/src/context/`，20 个 `.rs`）

模块：`auto_expand` `budget` `budget_ledger` `cache` `compact_state` `compaction` `compaction_policy` `continuity` `handoff` `middle_truncate` `optimize` `paging` `prefix_guard` `prefix_plan` `pressure` `project_docs` `recipe` `session` `spool`（`context/mod.rs:5-23`）。

导出：`BudgetAlert` `TokenBudget` `TokenBudgetError`（`:25`）、`CacheStats` `SummaryCache`（`:26`）、`ContextPage` `PagingEngine` `PagingOptions`（`:30`）。

## 9. 缓存（`core/src/cache/`）

模块：`capability` `hitcache` `liveness_tests` `mod` `reconcile` `selfcheck` `semantic`。

| 符号 | 位置 | 说明 |
|---|---|---|
| `MultiTierCache` | `semantic.rs:551` | 三层：Tier 0 精确 / Tier 1 规范化精确 / Tier 2 语义近似 |
| `TierPolicy` | `:539` | `ExactOnly`（工具路径，零假阳性）/ `NormalizedOnly`（普通文本默认）/ `Full` |
| `MultiTierStats` | `:459` | 含工具路径真实查询计数 |
| `tier2_opted_in` / `tier2_opted_in_from_env` / `text_path_policy` | `:598` / `:607` / `:615` | 语义层默认关闭，环境变量 `MARGUERITE_SEMANTIC_CACHE`（`:584`） |
| 构造与查询 | `:627` `with_embedder`、`:646` `new`、`:657` `with_shared_exact`、`:678` `with_semantic_enabled`、`:689` `get_with_policy`、`:734` `get`、`:740` `put`、`:759` `put_exact`、`:778` `stats`、`:784` `hit_rate`、`:797` `exact_arc`、`:803` `semantic_enabled`、`:857` `clear`、`:871` `save`、`:900` `open`、`:909` `open_with_shared_exact` | |

## 10. 护栏（`core/src/guard/`，17 个 `.rs`）

模块：`approval_policy` `approval_registry` `approval_store` `contract` `device_perms` `elevated` `escalation` `escalation_registry` `fact` `gateway` `permission_matrix` `repair` `semantic` `syntax` `tool_intent` `trust`（`guard/mod.rs:9-24`）。

| 符号 | 位置 | 说明 |
|---|---|---|
| `GuardLayer` | `mod.rs:35` | `Syntax` `Semantic` `Fact` `Contract` |
| `Severity` | `:48` | `Error` `Warning` `Info` |
| `SourceRange` / `GuardIssue` / `GuardReport` | `:56` / `:65` / `:93` | `GuardIssue::new`（`:74`）、`GuardReport::merge`（`:100`）、`has_error`（`:107`） |
| `GuardConfig` | `:114` | |
| `GuardGateway` | `:160` | `new`（`:169`）`check`（`:182`）`check_layer`（`:223`） |
| `syntax.rs` | `SyntaxChecker`（`:54`） | tree-sitter，支持 JavaScript / TypeScript / Python / Rust / Go（`:13-21`） |
| 审批 | `approval_registry.rs` `approval_store.rs` `approval_policy.rs` `escalation*.rs` | 挂起项注册、持久化、无人值守白名单、升级 |
| `trust.rs` | `restore_global`（由 `main.rs:112` 调用）、DB 路径 `MARGUERITE_TRUST_DB`（`:304`） | |

## 11. 治理（`core/src/governance/`，20 个 `.rs` + 1 个 `scenario_policy.default.yaml`）

模块：`brief` `blueprint` `completion_gate` `constitution` `critic` `decisions` `decompose` `degradation_ladder` `independent_review` `intent_reading` `persona_charter` `quality_metrics` `reliability_engine` `review` `scenario_policy` `settlement` `task_contract` `verifier` `wish`（`governance/mod.rs:11-29`）。

| 符号 | 位置 | 说明 |
|---|---|---|
| `ActionIntent` / `ProposedPlan` / `GateDecision` / `PlanGate` | `mod.rs:83` / `:120` / `:147` / `:176` | 执行前宪法检查（`impl PlanGate` `:181`） |
| `Constitution` `Rule` `RuleKind` `RuleSeverity` `Violation` | `constitution.rs`（`mod.rs:45` 导出） | |
| `decompose` `Difficulty` `RiskLevel` `TaskDag` `TaskNode` `MVP_SLICE_THRESHOLD` | `decompose.rs`（`mod.rs:35`） | |
| `CompletionGate` 四道检查 | `completion_gate.rs:6-10` | 反幻觉验证 / 产出非空 / 时间压力检测 / 敷衍话术检测 |
| `VerificationStatus` / `VerificationOutcome` / `FailureAttribution` | `completion_gate.rs:28` / `:37` / `:50` | `attribute_review_failure`（`:87`） |
| `VerificationSummary` / `VerificationCtx` / `RealShellRunner` | `:102` / `:148` / `:160` | `passed` `failed` `unverified` |
| `Criterion` / `BlockReason` / `RequiredArtifactsReport` | `:189` / `:206` / `:236` | |
| `Verifier` `Verdict` `VerifyRun` `VerifyRunner` `VerifySpec` `OsShellRunner` | `verifier.rs`（`mod.rs:48`） | |
| `AutoReview` `ReviewIssue` `ReviewSeverity` `ReviewVerdict` | `review.rs`（`mod.rs:47`） | |

## 12. 模式系统（`core/src/mode/`，8 个 `.rs` + `modes/` 子目录 5 个 yaml 规格）

模块：`anchoring` `ask` `capability_profile` `persist` `privileges` `spec` `swarm`（`mode/mod.rs:26-32`）。

| 符号 | 位置 | 说明 |
|---|---|---|
| `ModeKind` | `mod.rs:122` | `Plan` `Agent` `Ensemble` `Bloom` `OmniTranscend`；`as_str`（`:145`）`from_name`（`:160`）`all_names`（`:192`）`label`（`:197`） |
| `runtime_mode` / `set_runtime_mode` | `:68` / `:80` | 进程级当前模式 |
| `approval_timeout_secs` / `set_approval_timeout_secs` | `:105` / `:113` | 网关启动时注入（`gateway/server.rs:374`） |
| `ModeNotice` / `alias_notice` | `:229` / `:238` | |
| `runtime_denies_tool` / `mode_denies_tool` / `is_desktop_class` | `:348` / `:353` / `:388` | 工具面裁剪 |
| `ModeChange` / `ModeManager` | `:405` / `:431` | `new`（`:451`）`from_dir`（`:476`）`spec_origin`（`:509`）`current`（`:517`）`switch`（`:524`）`set_mode_change_callback`（`:555`）`switch_user`（`:563`）`set_event_bus`（`:568`）`spec`（`:573`）`bloom_spec`（`:578`）`sandbox_policy`（`:583`）`approval_gate`（`:599`）`gate`（`:604`） |
| `AnchorStage` | `anchoring.rs:24` | `Anchored = 1` `Ptc = 2` `Full = 3` |
| `AnchorState` | `anchoring.rs:35` | `new`（`:68`）`with_spec`（`:73`，锚定关闭时直接 `Full`）`stage`（`:90`）`is_promoted`（`:94`）`is_full`（`:98`）`active_tools`（`:106`）`minimal_tools`（`:115`）`ptc_tool`（`:120`）`prefix_gate`（`:125`）`message_sources`（`:130`）`source_allowed`（`:138`） |

## 13. 编排、计划、目标、团队、产线

| 模块 | 关键符号 |
|---|---|
| `orchestration/` | `TaskAnalysis`（`mod.rs:215`）、`Orchestrator`（`:310`）、`analyze`（`:1597`，纯规则不调 LLM）、`dispatch`（`:1620`）、`dispatch_bloom`（`:2480`）、`dispatch_team_dag`（`:3625`）、`dispatch_team`（`:3771`）、`dispatch_team_sized`（`:3780`）、`dispatch_team_with_roster`（`:3812`） |
| `plan/` | 任务拆解规划，对齐 Web UI `types/plans.ts` 的 `PlanRevisionSnapshot` / `PlanRunSnapshot`（模块头） |
| `goal/` | `GoalPhase`（`mod.rs:33`）、`Activation`（`:62`）、`Goal`（`:68`）、`GoalRegistry`（`:81`：`create` `:140` `edit` `:168` `pause` `:183` `resume` `:197` `complete` `:209` `block` `:221` `can_continue` `:243` `begin_round_at` `:262` `begin_round` `:283` `revision` `:291` `is_stale` `:296`）、`sqlite_path`（`:301`，`MARGUERITE_GOAL_DB`）、`persist`（`:333`）、`restore_from_sqlite`（`:363`） |
| `team/` | 战术推演系统（编排内核骨架，**默认关闭**，`MARGUERITE_TEAM_KERNEL` 在 `team/mod.rs:97`）；`team/bridge.rs` 有 `MARGUERITE_TEAM_SCOPE_DENIAL_LIMIT` / `MARGUERITE_TEAM_TURN_TIMEOUT_SECS` |
| `line/` | 对话产线：把「蜂群/专家团/子智能体/主智能体」做成可编译的阶段规格 |
| `workflow/` | 声明式 `WorkflowSpec` + `WorkflowEngine`；`ralph.rs` 每轮全新子代理（`RalphRound` / `RalphOutcome::{Completed,Blocked,RoundLimit}` `:24-44`，`RalphRunner::run_with` `:105`） |
| `chain/` | 调用链执行器（意图 → 有序/并行步骤链：tool/skill/expert/guard） |
| `tactics/` | 回答「蜂群/专家团/子智能体/主智能体怎么组合」 |
| `router/` | 纯规则零 LLM 的任务路由器 |
| `intent/` | `classifier.rs`（关键词 + 正则，置信度阈值 `MARGUERITE_INTENT_CONFIDENCE_THRESHOLD` `:93`）、`router.rs`、`rules.rs` |

## 14. 持久化、配置、可观测、安全

### 14.1 持久化（`core/src/persistence/`）

模块：`activity_store` `config` `migrations` `safe_mode` `session` `task_queue` `upgrade_guard`（`persistence/mod.rs:17-24`）；导出 `Task` `TaskHandler` `TaskQueue` `TaskStatus`（`:26`）。

| 符号 | 位置 | 说明 |
|---|---|---|
| `ModelConfig` / `MemoryConfig` / `Config` | `config.rs:79` / `:197` / `:763` | |
| `Config::config_dir` | `:897` | `~/.marguerite/`，可用 `MARGUERITE_CONFIG_DIR` 覆盖（`dirs::home_dir()` 在 Windows 走 Known Folder，不认 `USERPROFILE`/`HOME`） |
| `Config::config_path` | `:928` | `<config_dir>/config.yaml` |
| `Config::data_dir` | `:943` | `AppData/Local`（Win）/ `~/Library/Application Support`（mac）/ `~/AppData`（Linux），末尾加 `Marguerite`；`MARGUERITE_DATA_DIR` 可覆盖 |
| `Config::load` | `:954` | 文件不存在则创建默认并写盘；API Key 优先环境变量 / `.env` / YAML |
| `set_config_dir_override` | `:915` | 线程局部、可重复覆盖（供并行测试隔离） |
| Safe Mode | `safe_mode.rs` | `ENV_CONFIG_DIR` / `ENV_DATA_DIR` / `ENV_SIDECAR_LOG_DIR`（`:37-39`）、`requested`（`:45`）、`root_under`（`:53`） |
| 升级闸门 | `upgrade_guard.rs` | `READ_ONLY`（`:14`）、`mode`（`:318`）、`write_permit`（`:326`）、`verify_backup`（`:1515`）、`restore_backup`（`:1567`）、`prune_backups`（`:2172`）、`preflight`（`:2804`）、`warn_half_isolation_once`（`:2873`）、`default_paths`（`:2992`）、`command_skips_preflight`（`:3033`） |
| 任务队列 | `automation/task_queue.rs` | `restore_global`（由 `main.rs:113` 调用）；DB 路径 `MARGUERITE_QUEUE_DB`（`:415`） |

### 14.2 可观测（`core/src/observability/`）

`redact`（全仓唯一脱敏 `scrub_text`）、`rotation`（10MB/文件、200MB/目录）、`bundle`（`--export-diagnostics` 的 tar 收集，只读、逐项降级）、`io_report`（写入量自观测，随 `system.health` 的 `io` 段下发）。模块头纪律：**任何离开本机的文本都必须先过 `scrub_text`**（`observability/mod.rs:1-17`）。

### 14.3 安全与沙箱

| 模块 | 关键符号/职责 |
|---|---|
| `security/command_guard.rs` | 命令护栏（共享给 shell 类工具） |
| `security/exec.rs` | 沙箱执行；Windows 控制台输出按「严格 UTF-8 → OS OEM 代码页 → lossy」顺序解码（`docs/agents/07-third-party.md:83`） |
| `security/os_sandbox.rs` | `IsolationLevel`（`:24`）、`OsSandboxVerdict`（`:45`，`full`/`partial`/`unsupported`）、`LinuxLandlock`（`:91`）、`MacOsSeatbelt`（`:172`）、`platform_sandbox`（`:214`）、`apply_for_current_platform`（`:226`）、`kernel_isolation_available`（`:244`）。**Windows 当前显式 `Unsupported`**（模块头 `:10-12`），fail-closed |
| `security/ssrf_guard.rs` | SSRF 防护（共享给 web 类工具） |
| `security/scanner_l2.rs` `scanner_l3.rs` `skill_scan.rs` `spotlight.rs` `preflight.rs` `win_spawn.rs` | 分层静态扫描、技能扫描、Spotlight、预检、Windows spawner |
| `sandbox/` | `policy` `policy_store` `path_guard` `whitelist` `provider` `runtime` `docker` `job` `snapshot` `audit` `rpc` `penetration_tests`：默认拒绝的命令执行层（白名单三分法 → 解释器逃逸拦截 → 路径守卫） |
| `vault/` | `derive.rs`（PBKDF2-HMAC-SHA256）、`state_path`（`mod.rs:37`）、`is_initialized`（`:53`）、`set_master_passphrase`（`:61`）、`load_master_key`（`:85`）；`<config_dir>/vault.json` 0600 |
| `credentials/` | `CredentialKey`（`:28`，`<scope>/<id>`）、`CredentialRef`（`:64`，POSIX 风格环境变量名）、`CredentialRecord`（`:78`，`api-key` / `grant`）、`CredentialsStore`（`:210`）；`<data_dir>/credentials.json` 原子写 |

### 14.4 其他

| 模块 | 职责 |
|---|---|
| `events/` | `EventBus`（`bus.rs:25`：`new` `:38` `subscribe` `:52` `publish` `:64` `dropped_events` `:139` `is_terminal` `:147` `history` `:152` `history_all` `:167` `match_topic` `:176`）；`Envelope`（`envelope.rs:349`，`route_key` `:379`）；`EventType`（`:42`，含 `Thinking` `ToolCall` `ToolResult` `Approval` `Progress` `Error` `Done` `Status` `RouterDecision` `Compaction` `PlanRevision` `PlanRun` `EnsembleProgress` `TextDelta` `StepStart` `StepFinish` `Usage` `SessionsChanged` `ArtifactUpdated` `DesktopActionDone` `AgentStarted` `AgentStopped` `Escalation` `MemoryRecall` `RunHeartbeat` `ReviewDone` `MouseCluster` `RunCounters` `BriefUpdated` `RunLiveness`） |
| `errors.rs` | `StepErrorKind`（`:24`：`GovernanceGate` `Constitution` `ReflectGate` `Unknown`）、`classify_step_error`；把「该不该重试」从中文子串嗅探换成类型裁决 |
| `timeouts.rs` | 跨模块超时单一真源：`BUSY_TIMEOUT_SECS=5`、`SIDECAR_LIST_TIMEOUT=2s`、`SIDECAR_RESOLVE_TIMEOUT=5s`、`SIDECAR_FORWARD_TIMEOUT=3s`、`MCP_PROBE_TIMEOUT_SECS=8`、`ONBOARDING_TIMEOUT_SECS=15`、`VISION_TIMEOUT_SECS=30`、`UPDATE_HTTP_TIMEOUT_SECS=10`、`DEFAULT_TURN_TIMEOUT_SECS=180` |
| `proc.rs` | `SilentCommand` trait：Windows 下 `CREATE_NO_WINDOW` 静默启动子进程（GUI 宿主无控制台） |
| `types.rs` | `Message`（`:9`）等共享类型，避免循环依赖 |
| `workspace.rs` | 工作区解析与「可执行提示」 |
| `audit_store/` | append-only SQLite 审计日志 + SHA-256 哈希链；`airgap::is_private_lan` 是 LAN 判定的唯一真源（被 `node` 复用） |
| `usage/` | Token 用量台账（真实记录 prompt/completion tokens），供 `usage.status` / `usage.query` 聚合 |
| `rbac/` | 方法级 RBAC（本地声明式角色） |
| `schedule/` | `ReminderTrigger`（`mod.rs:70`：`After`/`At`/`Every`）、`Reminder`（`:91`）、`ScheduleStore`（`:107`）、`DueDelivery`（`:35`）、`ScheduleError`（`:52`）；`runner.rs:54` `TICK_INTERVAL_ENV = "MARGUERITE_SCHEDULE_TICK_MS"`；台账 `<config_dir>/schedule.db`（`MARGUERITE_SCHEDULE_DB` 可覆盖）；`delivery_key` 幂等落库 |
| `node/` | 局域网移动节点闸门：一次性配对码、逐设备可撤销令牌（只存 SHA-256）、`DEFAULT_SCOPES` 只读、`decide_bind` 三重与（显式 opt-in ∧ 有未撤销设备 ∧ RFC1918）；**不含监听器** |
| `devices/` | 设备总线：统一注册 + 危险等级 L0-L3 + 协议 adapter（HA REST/WS、MQTT）；物理致动默认 fail-closed |
| `kb/` | `store`（分块 + BM25 + 文件增量索引）`graph` `denoiser` `integrity` `rebuild` `hybrid` `fusion` `knowledge_card` `project_graph` `wiki` `gateway` |
| `codeintel/` | 项目索引 + 混合检索 + 复用清单 + 上下文组装；进程级按 workspace 键控，SQLite 落 `config_dir/codeintel` |
| `session/` | 会话回滚（侧 git 快照 tar + sha256）、会话级思考偏好、分支/恢复/回放 |
| `projection/` | session-projection fold 契约（`ProjectionUnit` + `SessionProjectionStateMap`） |
| `review/` | `review.diff` / `review.applyFix` 的确定性命中面；数据源唯一取 `gateway::session_changes::file_changes` |
| `genui/` | 版本化 `Widget` 枚举 + action 回模型 + 沙箱 XSS 校验（`genui::validate`） |
| `miniapp/` | 小程序工程生成器（模板 `include_str!` 内嵌 + 确定性 diagnose/fix） |
| `research/` | 深度研究 pipeline：查询分解 → 检索 → 提取 → 综合 → 报告 |
| `brief/` | 口语诉求 → LLM 蒸馏结构化简报 → 用户确认 → 喂自主计划链 |
| `bot/` | bot 作为一等实体：会话/记忆/定时任务的归属与隔离（`RecallScope`） |
| `persona/` | persona 组合渲染（`PersonaSection` 有序拼接 + `{{model}}`/`{{cwd}}` 模板） |
| `doctor/` | 纯本机体检，输出可复制 JSON（`OK`/`MISSING`/`DEGRADED` + 修复动作） |
| `deploy/` | SSH 推送 + systemd/nohup + 健康探活 + 回滚；`baota.rs` 宝塔面板 |
| `ops/` | transport-neutral 只读运维契约（注入 executor，不执行命令） |
| `browser/` | Chrome DevTools Protocol over `ws://` 本机桥 |
| `terminal/` | 行模式终端会话；`pty.rs`（`MARGUERITE_PTY_TRACE`） |
| `vision/` | 视觉桥；`system_ocr.rs` 用 Windows.Media.Ocr（零安装、离线），`MARGUERITE_OCR` 开关（`:135`） |
| `desktop_automation/` | 桌面应用「启动/发现/操控/录制/闸门」统一抽象；COM/UIA 驱动在 `cfg(windows)` |
| `harness/` | 原生 harness 层（子代理隔离、生命周期钩子、动态路由、检查点、决策守卫、账本、活性）；**模块头标注 `WIRING_STATE: unwired`**（`harness/mod.rs:1`，截至 2026-11-25 无生产构造点） |
| `harness_evo/` | Harness² 最小闭环（确定性提案、物理隔离探针、保守判优） |
| `runtime/` | 重型运行时（ASR / 本地量化模型）诚实占位，不预下载 |
| `recovery/` | 恢复内核，复用 `session::rollback::SideGit` |
| `games/` `poker/` | 纯逻辑确定性游戏引擎（井字棋、德州扑克） |
| `aris_brain/` | PSI 意识引擎（量子认知循环 + 八维情感 + GWT 广播） |
| `rules/` | 用户规则（`<config_dir>/rules/<id>.md`，frontmatter + 正文） |
| `e/` | 第三阶段研究主干纯逻辑切片（context_budget 四态、self-learning 策略、NLP 原语、KG 召回接口） |
| `domain/` | 统一领域模型（Single Source of Truth） |
| `workbench/`（core 内） | `agent.rs` `panel.rs` `pet.rs` `pet_v2.rs` `theme.rs` `usage.rs`：面板注册表、AgentMeta、主题 token、用量仪表、桌宠状态机 |
| `tui/`（core 内） | `app.rs` `chat.rs` `glyph.rs` `input.rs` `status.rs` + `bloom/`（capabilities、particles、spectral、theme、widget）+ `workbench/`（`RealEngine` `:122`、`WorkbenchApp` `:673`、command、dsh_slots、history、input、layout、palette_audit、registry、shortcut、slot、state、theme、workspace_watcher、`region/{activity,main,rail,sidebar,status,topbar}`） |
| `serve/` | ACP 薄壳：`acp/listener.rs:32` `start_listener`（`TcpListener::bind(("127.0.0.1", port_hint))`）、`acp/protocol.rs`、`acp/session.rs`（`AcpSession` / `AgentInvoker`） |
| `pyengine/`（Rust 侧桥） | 见 [06-python-stacks.md](06-python-stacks.md) |

## 15. 未证实 / 边界

- 本文件未编译、未运行测试；符号与行号来自静态读取。
- `harness` 模块的 `WIRING_STATE: unwired` 是模块头自述（`harness/mod.rs:19-25`），本次未独立验证「生产代码是否真的没有构造点」。
- 各模块的单元测试数量、覆盖率未统计。
