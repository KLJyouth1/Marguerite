# 看似有、其实没接：策略与开关统一台账

- 复核时间：2026-11-03 至 2026-11-04（Asia/Shanghai）。
- 范围：网络、写入、沙箱后端、模型/工具、记忆、遥测、代理，以及热加载 / 中断续跑 / 热插拔；覆盖 `core/src`、`pyengine/src`、`webui/src` 与既有守卫结论。
- 方法：逐条核对“定义 → 持久化 → 生产消费”。下表的命令是 Grep 工具检索式的等价可复现命令；结果列为检索返回的**原文关键行**，重复的配置回显、语言文案与测试命中不强行堆满表格。
- 判定口径：`已接线`=存在生产行为消费；`无消费点`=没有引擎执行消费（UI 编辑/回显不算）；`仅日志`=只记录日志；`仅测试消费`=执行辅助函数只有引擎测试调用。双引擎情况会注明“UI→Rust 链”与“Python 独立 Store 链”，**Python 有同名实现不代表当前 UI 写入的那一份会生效**。

## 1. 总账

| # | 开关名 | 定义位置（文件:行） | 持久化位置 | 消费点搜索命令与 grep 原文结果 | 判定 |
|---|---|---|---|---|---|
| S01 | `network.blockAllNetwork` | `core/src/sandbox/policy_store.rs:55`；`core/src/sandbox/policy.rs:238-239` | Rust：`core/src/sandbox/policy_store.rs:254-277` 写 `data_dir/sandbox-policy.json`；更新 `:298-307,339-344`。Python 另有 SQLite Store：`pyengine/.../sandbox/policy_store.py:29-68` | `grep -RInE 'block_all_network|blocks_egress|exec_policy' core/src` → `policy.rs:396 pub fn blocks_egress...`、`:609 assert!(eff.blocks_egress())`，无生产调用；`grep -RInE 'block_all_network' pyengine/src/opensquilla/sandbox` → `network_guard.py:91 if policy.network.block_all_network:` | **仅测试消费**（UI→Rust 链；Python 独立 Store 已接线） |
| S02 | `network.allowDomains` | `core/src/sandbox/policy_store.rs:56`；`webui/src/types/sandbox.ts:87` | 同 S01 的 Rust JSON；Python 模型 `policy_models.py:53` | `grep -RInE 'allowDomains|allow_domains' core/src` → 仅 `policy_store.rs:56` 默认值；`grep -RInE 'allow_domains' pyengine/src/opensquilla/sandbox` → `network_guard.py:74 allow = _best_policy_rule(host, policy.network.allow_domains)` | **无消费点**（UI→Rust 链；Python 独立 Store 已接线） |
| S03 | `network.denyDomains` | `core/src/sandbox/policy_store.rs:57`；`webui/src/types/sandbox.ts:88` | 同 S01；Python 模型 `policy_models.py:54` | `grep -RInE 'denyDomains|deny_domains' core/src` → 仅 `policy_store.rs:57`；`grep -RInE 'deny_domains' pyengine/src/opensquilla/sandbox` → `network_guard.py:75 deny = _best_policy_rule(host, policy.network.deny_domains)` | **无消费点**（UI→Rust 链；Python 独立 Store 已接线） |
| S04 | `files.customDenyWritePaths` | `core/src/sandbox/policy_store.rs:45`；`core/src/sandbox/policy.rs:240-241` | Rust JSON `policy_store.rs:102-106,186-187,254-277`；Python `policy_models.py:20` | `grep -RInE 'path_denied_for_write|deny_write_paths' core/src` → `policy.rs:389 pub fn path_denied_for_write...`，只有同文件测试；`grep -RInE 'custom_deny_write_paths' pyengine/src/opensquilla/sandbox` → `file_policy.py:323 policy.files.custom_deny_write_paths` | **仅测试消费**（UI→Rust 链；Python 独立 Store 已接线） |
| S05 | `files.recursiveDeleteBackupEnabled` | `core/src/sandbox/policy_store.rs:46`；`webui/src/types/sandbox.ts:75` | Rust JSON 默认值/原样更新；Python `policy_models.py:21` | `grep -RInE 'recursiveDeleteBackupEnabled' core/src` → 仅 `policy_store.rs:46` 与注释；`grep -RInE 'recursive_delete_backup_enabled' pyengine/src/opensquilla/sandbox` → `destructive_backup.py:164 backup_enabled = bool(policy.files.recursive_delete_backup_enabled)`、`file_mutation_broker.py:300` | **无消费点**（UI→Rust 链；Python 独立 Store 已接线） |
| S06 | `files.backupQuotaBytes` | `core/src/sandbox/policy_store.rs:47`；`webui/src/components/settings/SandboxSettingsPanel.vue:540-543` | Rust JSON 默认值/原样更新；Python `policy_models.py:22` | `grep -RInE 'backupQuotaBytes' core/src` → 仅 `policy_store.rs:47` 与注释；`grep -RInE 'backup_quota_bytes' pyengine/src/opensquilla/sandbox` → `destructive_backup.py:219 quota_bytes=policy.files.backup_quota_bytes`、`file_mutation_broker.py:304` | **无消费点**（UI→Rust 链；Python 独立 Store 已接线） |
| S07 | `commands.autoAllowPrefixes` | `core/src/sandbox/policy_store.rs:51`；`webui/src/types/sandbox.ts:81` | Rust JSON 原样更新；Python `policy_models.py:35` | `grep -RInE 'autoAllowPrefixes' core/src` → 仅 `policy_store.rs:51`；`policy.rs:232` 明说“**不实现**”；`grep -RInE 'auto_allow_prefixes' pyengine/src/opensquilla/sandbox` → `command_policy.py:338 policy.commands.auto_allow_prefixes` | **无消费点**（UI→Rust 链；Python 独立 Store 已接线；Rust 刻意不接） |
| S08 | `commands.requireApprovalPrefixes` | `core/src/sandbox/policy_store.rs:50`；`core/src/sandbox/policy.rs:244-247` | Rust JSON `policy_store.rs:108-117,191-192`；Python `policy_models.py:34` | `grep -RInE 'approval_prefix_hit|require_approval_prefixes' core/src` → `policy.rs:406 pub fn approval_prefix_hit...`、`:680` 测试；`grep -RInE 'require_approval_prefixes' pyengine/src/opensquilla/sandbox` → `command_policy.py:345` | **仅测试消费**（UI→Rust 链；Python 独立 Store 已接线） |
| S09 | `commands.systemTools` | `core/src/sandbox/policy_store.rs:52`；`webui/src/types/sandbox.ts:82` | Rust JSON 原样更新；Python `policy_models.py:36` | `grep -RInE 'systemTools' core/src` → `policy_store.rs:52 "systemTools": "auto"`、`:380` 测试；`grep -RInE 'system_tools' pyengine/src/opensquilla/sandbox` → `command_policy.py:356 system_tools = policy.commands.system_tools`、`:357-359` | **无消费点**（UI→Rust 链；Python 独立 Store 已接线） |
| S10 | `runtimes.enabled/python/node/gitBash` | `core/src/sandbox/policy_store.rs:59-64`；`core/src/sandbox/policy.rs:248-249` | Rust JSON `policy_store.rs:119-139,194-208`；Python `policy_models.py:65-69` | `grep -RInE 'disabled_runtime_hit|disabled_runtimes' core/src` → `policy.rs:418 pub fn disabled_runtime_hit...`、`:684-692` 测试；`grep -RInE 'policy\.runtimes|runtimes\.python|runtimes\.node|runtimes\.git_bash' pyengine/src/opensquilla/sandbox` → **No matches found** | **仅测试消费** |
| S11 | `sandbox.run_mode.preference` / `sandbox.run_context`（safe/full） | `core/src/sandbox/policy_store.rs:346-364`；`core/src/gateway/methods.rs:3019-3044` | `data_dir/run-mode.json`：`policy_store.rs:347-363` | `grep -RInE 'run_mode_get|run_mode_set|runMode' core/src` → 仅 `gateway/sandbox.rs:20` 状态、`methods.rs:3019-3044` 读写、`policy_store.rs:347-364`；没有执行分支。Python 另有 `network_guard.py:106 if context.run_mode == RunMode.FULL`，但不读此 JSON | **无消费点**（UI→Rust 链） |
| S12 | `MARGUERITE_SANDBOX_PROVIDER`（off/local/docker） | `core/src/sandbox/provider.rs:183-226` | 环境变量，不写配置文件 | `grep -RInE 'configured_backend|local_scope' core/src` → `provider.rs:200-201` 读取；`tools/builtin/web.rs:166` 读取，`:170-195` 分别走 `exec_with`、`exec_with_scoped` 或 Docker unsupported | **已接线** |
| M01 | `model_routing.mode` | `core/src/persistence/config.rs:458-468` | `config.yaml`；`core/src/gateway/mode.rs:281-325` 保存并发布；`gateway/config.rs:469-470,560` | `grep -RInE 'model_routing\.mode' core/src` → `gateway/mode.rs:302` 写入、`:332` 回显、`cli/program.rs:1894` 打印；没有请求链读取。对照 `orchestration/mod.rs:613` 只读 `candidate_models` | **无消费点**（Rust 请求链） |
| M02 | `model_routing.fusion_model` | `core/src/persistence/config.rs:469-471` | `config.yaml`；`gateway/config.rs:471-472,563-564`、`onboarding.rs:616-617` | `grep -RInE 'fusion_model|fusionModel' core/src` → 只有 `persistence/config.rs:471`、配置回显/写入和 onboarding；无融合执行调用 | **无消费点** |
| M03 | `model_routing.candidate_models` | `core/src/persistence/config.rs:472-474` | `config.yaml`；`gateway/config.rs:489-490` | `grep -RInE 'model_routing\.candidate_models' core/src` → `orchestration/mod.rs:613 config.model_routing.candidate_models.clone()`、`model/router.rs:422,454` | **已接线** |
| T01 | `tools.patch.disabled` | `core/src/tools/patch.rs:36-48` | `tool_patch.json`：`patch.rs:71-79,101-145,193-201` | `grep -RInE 'tools\.patch|apply_to_registry|set_disabled' core/src` → `orchestration/mod.rs:664-669 current_with_error...apply_to_registry`、`gateway/workspace.rs:406 set_disabled` | **已接线**（下一轮生效） |
| T02 | `dsh.router.set_mode`（plan/execute/weak） | `core/src/cli/dslash.rs:134-168`；`core/src/harness/dsh_bridge.rs:393-430` | `router-profile.json`：`harness/dsh_bridge.rs:442-471` | `grep -RInE 'RouterProfileStore|router_set_command_persists|dsh.router.set_mode' core/src` → `harness/dsh_bridge.rs:814 fn router_set_command_persists`；能力台账 `domain/capabilities.rs:280` 原文“除单测与端到端夹具外无人消费” | **仅测试消费** |
| MEM01 | `memory.layers.switches.*` | `core/src/memory/layers.rs:69-84,205-294` | `config.yaml memory.layers.*`：`layers.rs:250-288` | `grep -RInE 'ResolvedLayers::load|layers\.cross_project|layers\.behavior|layers\.experience' core/src` → `gateway/chat.rs:1614`、`:2071,2143,2172`；`agent/role_context.rs:151,162,173`；`harness/meta.rs:216` | **已接线**（旧“假生效”结论已过期） |
| MEM02 | `memory.auto_capture_enabled` | `core/src/persistence/config.rs:159-161` | `config.yaml`；`gateway/config.rs:347-348,530-531` | `grep -RInE 'auto_capture_enabled' core/src` → `gateway/chat.rs:1493-1497` 读取、`:2033`、`:2817`；`gateway/memory.rs:424-426` 回显 | **已接线** |
| MEM03 | `memory.synapse_enabled` | `core/src/persistence/config.rs:165` | `config.yaml` | `grep -RInE 'synapse_enabled' core/src` → `memory/synapse.rs:419-421` 读取；`memory/cross_project.rs:589 if !crate::memory::synapse::synapse_enabled()` | **已接线** |
| MEM04 | `memory.tiered_enabled` | `core/src/persistence/config.rs:173-180` | `config.yaml`；楼层写入 `memory/layers.rs:277` | `grep -RInE 'tiered_enabled|layers\.tiered' core/src` → `memory/layers.rs:134` 解析；`gateway/chat.rs:2030`；`agent/role_context.rs:142 if layers.tiered` | **已接线** |
| O01 | `privacy.disable_network_observability` | `core/src/persistence/config.rs:313-318`；`pyengine/.../gateway/config.py:229-232` | Rust `gateway/config.rs:523-527`；Python RPC 白名单 `rpc_config.py:626` | `grep -RInE 'disable_network_observability' pyengine/src/opensquilla` → `observability/network_policy.py:104` 读取；`install_telemetry.py:276`、`update_check.py:470` 调 `network_observability_disabled`。Rust 命中仅配置回显/写入 | **已接线**（Python；Rust 仅镜像） |
| O02 | `privacy.network_observability_disabled_effective`（派生状态） | `pyengine/.../gateway/config.py:2993-3001` | 派生字段，不独立持久化 | `grep -RInE 'network_observability_disabled_effective' pyengine/src/opensquilla` → `rpc_config.py:101` 列入剥离清单、`:124-127` 删除；`grep -RInE ... webui/src` → `useSetupCatalog.ts:1270-1284` 等它显示 env 禁用状态 | **无消费点**（公开 RPC 剥离，前端状态分支不可达） |
| P01 | `providers.custom.*.proxy` | `core/src/gateway/custom_providers.rs:47`；载荷校验 `:588-601` | `custom_providers.json`：`custom_providers.rs:121-122,633-684,758` | `grep -RInE 'reqwest::Proxy|\.proxy\(' core/src/gateway/custom_providers.rs` → `:1275-1278 if !proxy... builder = builder.proxy(reqwest::Proxy::all(...))` | **已接线**（仅 http/https，SOCKS 明示不支持） |
| P02 | Python managed proxy / `HTTP(S)_PROXY`、`NO_PROXY` | `pyengine/.../sandbox/managed_proxy_env.py:10-76` | 进程环境与 sandbox context，不是独立 UI 持久化开关 | `grep -RInE 'current_managed_network_proxy_url|environment_proxy_url' pyengine/src/opensquilla` → `sandbox/integration.py:1369-1371` 返回 proxy；`tools/builtin/web.py:638`、`web_fetch.py:301-303` 消费 | **已接线** |
| H01 | `IntentRouter::reload` 热加载 | `core/src/intent/router.rs:167-174` | 路由表文件：`router.rs:176-185`；无独立开关 | `grep -RInE 'IntentRouter::new|\.reload\(\)' core/src/intent/router.rs` → `:308,332,375,398,422,437,451,467` 均为测试；`:484 router2.reload().unwrap()` 也是测试 | **仅测试消费** |
| H02 | `AgentRuntime.pause/resume/interrupt` 中断恢复 | `core/src/agent/runtime.rs` 状态 API；测试 `:2016-2052` | 运行时内存状态 | `grep -RInE 'runtime\.(pause|resume|interrupt)\(' core/src/agent/runtime.rs` → `:2026,2032,2036,2047` 全在 `#[cfg(test)]`；其他文件的 `breaker.resume()`、Goal/CLI 不是这同一 API | **仅测试消费** |
| H03 | CLI `--resume` / `--continue` 中断续跑 | `core/src/cli/argv.rs:49-52,308-315` | `sessions.db`；`core/src/cli/repl.rs:83-105` | `grep -RInE 'restore_on_open|restore_session|latest_session_id' core/src/cli/repl.rs` → `:103 store.restore_on_open`、`:124-145` 恢复并复用 `session_id`、`:163-167` 查最近会话 | **已接线**（不能与 H02 混为一谈） |
| H04 | 旧 `PluginRegistry::new` / Arc 注册表热插拔口号 | `core/src/plugins/mod.rs`；旧审计 `docs/audit/2026-11-03-doc-claim-guards.md:79` | 注册表内存态 | `grep -RInE 'PluginRegistry::new' core/src/plugins` → `plugins/mod.rs:181,192,200,217,244,254,285,294`、`manifest.rs:720,744` 均为测试构造 | **仅测试消费**（指旧口号，不否定 H05） |
| H05 | `plugins.setEnabled` / `plugins.reload` 热插拔 | `core/src/gateway/plugins_rpc.rs:35-63`；`plugins_runtime.rs:293-380` | 插件注册表持久化 + DI 重跑 | `grep -RInE 'plugins_set_enabled|plugins_reload|"plugins\.setEnabled"|"plugins\.reload"' core/src/gateway` → `methods.rs:3221-3222` dispatch；`plugins_rpc.rs:46 rt.set_enabled`、`:60 rt.reload` | **已接线** |
| H06 | GDD `gddHotReload` | `webui/src/components/island/world3d/gdd/gddHotReload.ts:46-132` | 内存单例，无独立持久化 | `grep -RInE 'gddHotReload' webui/src --include='*.ts' --include='*.vue'` → 除 `glbHotReload.ts` 注释外，只有自身与 `gddHotReload.test.ts`；没有 scene 导入 | **仅测试消费** |
| H07 | GLB `glbHotReload` | `webui/src/components/island/world3d/glbHotReload.ts:201-244,352` | manifest + 内存模板库 | `grep -RInE 'loadIslandGlbAssets|glbHotReload' webui/src` → `IslandWorld3D.vue:31,200` 触发；`scene.ts:23,223,319` 导入、订阅、读取模板 | **已接线**（旧“GLB 未接”文档已过期） |
| H08 | `hybrid_retrieve` 混合检索能力 | `core/src/memory/compact.rs:328` | 纯函数，无独立开关/持久化 | `grep -RInE 'hybrid_retrieve' core/src` → 定义、`memory/mod.rs:42` re-export、`:547-589` 测试；没有生产调用 | **仅测试消费** |
| H09 | 旧 `memory_ref` 空事件（历史口号） | 旧审计 `docs/audit/2026-11-02-chat-export-gap-list.json:514-521` | 旧事件已删除；现由 `MemoryRecall` 数据驱动 | `grep -RInE 'memory_ref|MemoryRecall' core/src/tui/workbench` → `state.rs:950-952` 原文“旧 `memory_ref` 事件零构造点，已删除”并消费 `EventType::MemoryRecall`；`:958-965` 填充真实 ids | **已接线**（替代事件；不是保留旧开关） |

## 2. 数量与最刺眼的三条

### 判定数量（共 34 条）

- **已接线：14 条**。
- **无消费点：10 条**。
- **仅测试消费：10 条**。
- **仅日志：0 条**（本轮没有把“会打日志”误当成有效执行消费）。

### 最刺眼 1：断网注释承诺与真实调用相反

`core/src/sandbox/policy.rs:238` 原文：

> `webui network.blockAllNetwork：为 true 时**执行层**拒绝出网命令。`

但 `blocks_egress()` 的生产调用为零，只有同文件单测；UI 又写入 Rust JSON，而 Python 的真实 `network_guard.py:91` 读的是另一份 SQLite 策略。用户看到的“拒绝出网”与当前 UI 写入路径不是同一条链。

### 最刺眼 2：系统工具提供“自动放行 / 禁用”，Rust 只有默认值和测试

`webui/src/locales/zh-Hans.json:1815-1817` 原文：

> `"systemToolsAuto": "自动放行"`
>
> `"systemToolsPrompt": "每次询问"`
>
> `"systemToolsDisabled": "禁用"`

`grep -RInE 'systemTools' core/src` 的引擎原文只有：

> `core/src/sandbox/policy_store.rs:52: "systemTools": "auto",`
>
> `core/src/sandbox/policy_store.rs:380: assert!(p["commands"]["systemTools"].is_string());`

Python 虽有 `command_policy.py:356-359` 的真实分支，但 UI→Rust-first 更新不会写它的 SQLite Store。

### 最刺眼 3：模型路由宣称“可切换”，字段却不参与请求路由

`core/src/persistence/config.rs:464` 原文：

> `现改为 Rust 原生实现，无需侧车即可切换模型路由模式。`

实际 `model_routing.mode` 只保存、回显和 CLI 打印；请求装配点 `orchestration/mod.rs:613` 只读取 `candidate_models`。因此“写入成功”不等于 direct/router/ensemble/bloom 的请求路径真的切换。

## 3. 双源事实：为什么不能直接说“Python 已经接了，所以 UI 生效”

统一网关把 `sandbox.policy.get/defaults/update` 列为 Rust-first：`core/src/gateway/methods.rs:495-500`；更新函数 `:1922-1942` 只调用 `policy_store::policy_update`。这份 Store 是 `data_dir/sandbox-policy.json`。

Python 的真实执行链则从 `pyengine/.../sandbox/policy_store.py:147-160` 的 `pin_sandbox_policy` 读取 `state_dir/sessions.db`，再经 `active_sandbox_policy()` 进入 `network_guard.py:91-97`、`file_policy.py`、`command_policy.py` 等消费者。

所以当前至少有以下断点：

1. **UI 写 Rust JSON，Python 执行读 SQLite**：同名、同 schema，但不是同一持久化对象。
2. **Rust 类型化辅助函数存在，不等于执行链读取**：`exec_policy` 在当前 `core/src` 只有注释引用，没有实现文件或生产调用。
3. **sidecar 离线回退与在线执行已经分叉**：只删 Rust-first 会让离线能力退化，也不能覆盖 Rust 模型和 Rust 工具。

## 4. 网络禁用接线方案（只写方案，本轮不动代码）

### 目标语义

`network.blockAllNetwork=true` 时，模型请求与工具网络访问必须在各自真实请求发送前失败；网关内部必需的回环控制面不能误伤。建议统一错误契约（**以下是设计值，不是当前已存在的行为**）：

```json
{
  "ok": false,
  "error": "网络访问已被沙箱策略禁用",
  "code": "SANDBOX_NETWORK_BLOCKED"
}
```

### 必改位置与影响面

| 层 | 文件与位置 | 需要的改动 |
|---|---|---|
| UI 策略入口 | `core/src/gateway/methods.rs:495-500`、`:1922-1942` | 不能只写 Rust JSON 后返回成功；要发布同版本的有效策略快照，并处理 Python 在线/离线一致性。 |
| Rust 策略真源 | `core/src/sandbox/policy_store.rs:83-150`、`:254-307` | 提供每次请求可读的 effective snapshot；版本冲突与读取失败必须 fail-closed 或显式报错，不能静默回退全开。 |
| Python 策略真源 | `pyengine/src/opensquilla/sandbox/policy_store.py:29-68`、`:147-160` | 消除 SQLite 与 Rust JSON 双源；一次性迁移旧 SQLite 后再让 `pin_sandbox_policy` 读取同一有效版本。 |
| Rust 模型请求 | `core/src/model/llm.rs:627-701` | 在共享 `reqwest::Client` 发出前做同步硬闸门；连接池缓存键还需包含策略版本或发送前逐次检查，不能因为 client 已建成就绕过。 |
| Rust provider 校验请求 | `core/src/gateway/custom_providers.rs:1271-1280`、`core/src/gateway/onboarding.rs:893-912` | “测试服务商可用性”同样是外部请求，必须受同一开关约束。 |
| Rust Web 工具 | `core/src/tools/builtin/web.rs:385-461`、`web_search.rs:39,207-244` | 在 SSRF 校验之后、`.send()` 之前检查；拒绝时不得发起 DNS/TCP。 |
| Rust 媒体工具 | `core/src/tools/image_gen.rs:50-80`、`audio.rs:120-153`、`video_gen.rs:65-129`，以及 `tools/media.rs:568` | 生成、状态轮询、下载都算网络访问，不能只封首页 fetch。 |
| Python 工具执行 | `pyengine/src/opensquilla/sandbox/integration.py:143-168,1680` 与 `network_guard.py:71-98` | 复用已有 `decide_network_access`，但必须确认收到的是 UI 同版本策略，而不是 SQLite 默认值。 |
| Python 模型 providers | `pyengine/src/opensquilla/provider/openai.py`、`anthropic.py`、`openai_responses.py`、`ollama.py` 等实际传输点 | 在统一 transport 层加同一策略检查；逐个文件只封 `openai.py` 会漏掉其他 provider。 |
| 正在改写的调用链 | `core/src/agent/` | 本轮禁止修改；最终接入时必须与断网续跑线会合，确认没有旁路直接调用 provider。 |

**影响面结论：远超 3 个模块，且跨 Rust / Python 双引擎与双 Store；按约束本轮只交方案，不改代码。**

### 真实测试设计（本轮未执行，不预填结果）

使用隔离配置目录与本机 HTTP 计数服务器，不依赖公网、真实密钥或付费 provider。服务器记录请求行、请求体、命中次数，并可切换响应：

1. **修前 outbound-proof**：服务器固定返回 `HTTP 418`，body 为 `outbound-proof`。通过真实 chat/provider 配置与真实 Web 工具各发一次。
   - 证明标准：服务器请求数从 0 变为 2，日志含两条真实请求行；应用返回的原始错误必须包含 `418` / `outbound-proof`，同时记录 CLI 或 RPC 的真实退出码。
   - 这一步证明“修前请求真的发出去了”。本轮没有运行，因此没有可声称的修前请求数、错误原文或退出码。
2. **修后关闭对照**：`blockAllNetwork=false`，服务器改为合法 `HTTP 200` 响应。
   - 模型和工具都必须成功；服务器计数大于 0；记录真实响应、测试计数和退出码。
3. **修后开启阻断**：`blockAllNetwork=true`，服务器保持可访问且仍返回 418，以排除“目标不可达”的假阻断。
   - 模型与工具各调用一次后，服务器新增请求数必须**严格为 0**。
   - 两侧都应返回上述 `SANDBOX_NETWORK_BLOCKED`；把真实错误原文、RPC/CLI 退出码逐字贴出，不能只断言 helper 返回值。
4. **旁路覆盖**：至少再覆盖自定义 provider 校验、媒体状态轮询、一个 Python provider，防止只封主聊天和 `web_fetch`。
5. **双源一致性**：在线/离线分别更新策略并重启，确认 UI 回读版本、Rust 生效版本、Python `pin_sandbox_policy` 版本一致；版本读取失败时不得静默放行。
6. **反例**：临时让闸门恒返回 allow，开启态测试必须红且服务器计数增加；恢复后计数重新为 0。

## 5. 其余条目处置建议（不批量接线）

- **优先修双源，再修单个开关**：否则把 Rust helper 接上仍会让 Python 执行读取旧策略。
- `autoAllowPrefixes` 会放宽护栏，不能为了“消灭无消费点”直接接；需要先决定是否保留该 UI 能力及审批语义。
- `model_routing.mode` 与 `fusion_model` 要先确定权威路由入口，不能让配置字段和实际 `ModeKind` 各说各话。
- 旧审计要定期回源复核：记忆楼层、CLI 续跑、GLB 热加载、插件热启停与 `memory_ref` 替代事件均已有当前生产证据，不应继续列为未接线。
