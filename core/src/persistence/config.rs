//! 配置管理模块
//!
//! 借鉴 混合检索引擎 配置设计，实现 YAML 配置的加载和保存。
//! 默认配置文件路径: `~/.marguerite/config.yaml`

use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tracing::{info, warn};

#[cfg(test)]
thread_local! {
    /// 线程局部故障注入：前 N 次保存放行，下一次保存返回错误。
    static CONFIG_SAVE_FAIL_AFTER: std::cell::Cell<Option<usize>> =
        const { std::cell::Cell::new(None) };
}

#[cfg(test)]
pub(crate) struct ConfigSaveFailureGuard;

#[cfg(test)]
impl Drop for ConfigSaveFailureGuard {
    fn drop(&mut self) {
        CONFIG_SAVE_FAIL_AFTER.with(|remaining| remaining.set(None));
    }
}

#[cfg(test)]
pub(crate) fn fail_config_save_after_successes_for_test(
    successes: usize,
) -> ConfigSaveFailureGuard {
    CONFIG_SAVE_FAIL_AFTER.with(|remaining| remaining.set(Some(successes)));
    ConfigSaveFailureGuard
}

#[cfg(test)]
fn should_fail_config_save_for_test() -> bool {
    CONFIG_SAVE_FAIL_AFTER.with(|remaining| match remaining.get() {
        Some(0) => {
            remaining.set(None);
            true
        }
        Some(n) => {
            remaining.set(Some(n - 1));
            false
        }
        None => false,
    })
}

/// 日志配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogConfig {
    /// 日志级别 (trace/debug/info/warn/error)
    #[serde(default = "default_log_level")]
    pub level: String,
    /// 日志文件路径
    #[serde(default = "default_log_file")]
    pub file: String,
}

fn default_log_level() -> String {
    "info".to_string()
}

fn default_log_file() -> String {
    "logs/marguerite.log".to_string()
}

impl Default for LogConfig {
    fn default() -> Self {
        Self {
            level: default_log_level(),
            file: default_log_file(),
        }
    }
}

/// 模型配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelConfig {
    /// 模型提供商 (openai/anthropic/deepseek 等)
    #[serde(default = "default_provider")]
    pub provider: String,
    /// 模型名称
    #[serde(default = "default_model_name")]
    pub model_name: String,
    /// API 密钥（仅内存/env 注入用；serde 序列化跳过 —— 密钥绝不落 YAML）
    #[serde(default, skip_serializing)]
    pub api_key: String,
    /// API 基础 URL
    #[serde(default = "default_base_url")]
    pub base_url: String,
    /// 副模型（Copilot，Bloom 并行编排审校用）。为空则 Bloom 退化为同模型审校。
    #[serde(default)]
    pub copilot_model: Option<SecondaryModelConfig>,
    /// 请求超时时间（秒）。缺省 60。设置较短值可让「连接级卡死」快速失败并由重试恢复。
    #[serde(default)]
    pub timeout_secs: u64,
    /// 请求协议：`chat`（默认）或 `responses`。与 Codex 的 `wire_api` 同义。
    ///
    /// `#[serde(default)]` → 缺字段即 `Chat`，存量 `config.yaml` 零迁移。
    #[serde(default)]
    pub wire_api: crate::model::wire::WireApi,
}

/// 副模型（Copilot）配置：Bloom 并行编排时作为审校模型，与主模型区分。
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SecondaryModelConfig {
    /// 副模型提供商（缺省继承主模型）
    #[serde(default)]
    pub provider: Option<String>,
    /// 副模型名称
    #[serde(default)]
    pub model_name: String,
    /// 副模型 API 密钥（缺省继承主模型；serde 序列化跳过 —— 密钥绝不落 YAML）
    #[serde(default, skip_serializing)]
    pub api_key: Option<String>,
    /// 副模型 API 基础 URL（缺省继承主模型）
    #[serde(default)]
    pub base_url: Option<String>,
}

fn default_provider() -> String {
    "deepseek".to_string()
}

fn default_model_name() -> String {
    "deepseek-v4-pro".to_string()
}

fn default_base_url() -> String {
    "https://api.deepseek.com".to_string()
}

impl Default for ModelConfig {
    fn default() -> Self {
        Self {
            provider: default_provider(),
            model_name: default_model_name(),
            api_key: String::new(),
            base_url: default_base_url(),
            copilot_model: None,
            timeout_secs: 0,
            wire_api: crate::model::wire::WireApi::default(),
        }
    }
}

/// MCP 服务器配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpServerConfig {
    /// 服务器名称
    pub name: String,
    /// 服务器命令（子进程方式启动，可选）
    #[serde(default)]
    pub command: String,
    /// 命令行参数
    #[serde(default)]
    pub args: Vec<String>,
    /// 环境变量
    #[serde(default)]
    pub env: std::collections::HashMap<String, String>,
    /// HTTP MCP 服务 URL（如 http://127.0.0.1:18799）。
    /// 配置后引擎启动时会连接并拉取工具目录，注册进工具注册表。
    #[serde(default)]
    pub url: Option<String>,
    /// 是否参与运行期加载（工具注册 / 对话注入 / 批量探测）。
    ///
    /// 缺省 `true`：旧配置文件无需迁移。停用只影响运行期消费，
    /// 配置本身仍保留，探测 / 编辑 / 删除照常可用。
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// 数据库连接串（DSN）。
    ///
    /// **只写不回显**：落 YAML 持久化，但任何 RPC 都只报 `dsnConfigured`（bool），
    /// 绝不把值回给界面。是否「需要 DSN」由 catalog 的 `needsTarget` 决定，不由
    /// `env` 是否为空推断。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dsn: Option<String>,
    /// 需要由宿主环境提供的密钥名（只存键名，不存值）。
    ///
    /// 与 `env` 的区别：`env` 是明文键值，`secret_env` 只有名字，值由进程环境注入，
    /// 因此可以安全地在 `mcp.servers.list` 里回显（界面据此提示「已挂载 secret」）。
    #[serde(default)]
    pub secret_env: Vec<String>,
    /// HTTP Bearer Token 的环境变量**名**（不是 Token 值）。
    ///
    /// 缺省 `None`：保持旧行为，不发送 Authorization。显式配置时从进程环境读取；
    /// 桌面/WebUI 写入的 Token 另存于加密凭证台账 `mcp/<server-name>`。
    /// 本字段可安全序列化与回显，禁止在此保存 Token 明文。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bearer_token_env: Option<String>,
    /// 加密凭证台账引用，当前由 RPC 自动写为 `mcp/<server-name>`。
    /// 只保存引用，不保存 Token；显式引用存在但记录缺失时连接 fail-closed。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bearer_token_ref: Option<String>,
}

/// MCP 配置
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct McpConfig {
    /// MCP 服务器列表
    #[serde(default)]
    pub servers: Vec<McpServerConfig>,
}

/// 记忆系统配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryConfig {
    /// 感知记忆存储路径（当前会话）
    #[serde(default = "default_sensory_path")]
    pub sensory_path: String,
    /// 短期记忆存储路径
    #[serde(default = "default_short_term_path")]
    pub short_term_path: String,
    /// 短期记忆（跨会话全文检索）的留存上限，超出按 `updated_at` 淘汰最旧的。
    ///
    /// 旧默认 **50** 意味着「跑两周就把自己检索不回来了」：每轮沉淀占一个槽位，
    /// 超出的会话连内容带索引一起静默消失（消失后检索只会回「没有」，无人起疑）。
    #[serde(default = "default_short_term_max_sessions")]
    pub short_term_max_sessions: usize,
    /// 短期层滚动会话摘要：覆盖上一份摘要与当前完整窗口，并保留消息来源 ref。
    /// 默认关闭：45 条版本化 prompt 实测中，无界与 600 字符有界摘要均未同时达到
    /// hit@5、注入精度、负向误注入三项开启门槛。
    /// 关闭后仍写入调用方传入的末条快照，字段与升级前一致；生成/校验失败也逐字回退。
    #[serde(default)]
    pub short_term_rolling_summary_enabled: bool,
    /// 记忆自动捕获开关（webui `memory.auto_capture_enabled`；纯 Rust 离线模式持久化用）
    #[serde(default = "default_true")]
    pub auto_capture_enabled: bool,
    /// 联想记忆网络（突触图）开关：开启时用扩散激活分数参与召回重排并落盘突触图；
    /// 关闭时召回行为与引入该功能前**完全一致**（无强化、无重排、不发事件）。
    #[serde(default = "default_true")]
    pub synapse_enabled: bool,
    /// P2·B 分层稀疏记忆（flyhash 粗排 + 渐进检索）开关。
    ///
    /// **默认 false 是刻意的**：它会在既有五路召回之外**新增一路**上下文注入，
    /// 默认开启等于静默改变所有历史会话的 prompt 前缀——那是最难排查的一类回归。
    /// 打开后：每轮把用户消息写入进程级 tiered 库，召回时用 flyhash 近邻粗排再精排，
    /// 只注入高信号条目（见 `memory::inject`）。
    #[serde(default)]
    pub tiered_enabled: bool,
    /// 记忆楼层开关（7 层记忆；第 8 层「经验」也在这里）。
    ///
    /// 与 `tiered_enabled` 的关系：`tiered` 那一层**不重复存储**，仍由
    /// `tiered_enabled` 控制（见 `memory::layers::ResolvedLayers`）。
    /// 缺字段的旧配置走 `LayerSwitches::default()`（全开），零迁移。
    #[serde(default)]
    pub layers: crate::memory::layers::LayerSwitches,
}

fn default_sensory_path() -> String {
    "memory/sensory".to_string()
}

fn default_short_term_path() -> String {
    "memory/short_term".to_string()
}

fn default_short_term_max_sessions() -> usize {
    crate::memory::short_term::DEFAULT_MAX_SESSIONS
}

impl Default for MemoryConfig {
    fn default() -> Self {
        Self {
            sensory_path: default_sensory_path(),
            short_term_path: default_short_term_path(),
            short_term_max_sessions: default_short_term_max_sessions(),
            short_term_rolling_summary_enabled: false,
            auto_capture_enabled: default_true(),
            synapse_enabled: default_true(),
            tiered_enabled: false,
            layers: crate::memory::layers::LayerSwitches::default(),
        }
    }
}

/// 技能系统配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillsConfig {
    /// 技能目录
    #[serde(default = "default_skills_dir")]
    pub skills_dir: String,
    /// 编码模式开关（前端 `useChatFeatureToggles.ts` 写入 `skills.coding_mode`）。
    ///
    /// 此前 Rust 侧没有这个字段：`config.patch` 写进来即被 serde 静默丢弃，
    /// `config.get` 也读不回来，开关表现为「保存成功但一刷新就回弹」。
    #[serde(default)]
    pub coding_mode: bool,
}

fn default_skills_dir() -> String {
    "skills".to_string()
}

impl Default for SkillsConfig {
    fn default() -> Self {
        Self {
            skills_dir: default_skills_dir(),
            coding_mode: false,
        }
    }
}

/// 复杂任务自动拆解与长续航配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanConfig {
    /// 聊天主路径是否自动拆解复杂任务（关掉则退回单轮执行，简单任务不受影响）
    #[serde(default = "default_auto_decompose")]
    pub auto_decompose: bool,
    /// 计划执行前是否需要**人工批准**（默认 false）。
    ///
    /// 默认 false = 复杂任务自动拆解后直接执行（长续航是产品主张，保持既有行为不变）。
    /// 置 true 时：拆解 → 抬升一次审批（与控制台审批卡片同一套注册表/裁决面）→
    /// **未批准绝不启动运行实例**（fail-closed）。用于「长任务要先看清计划再花钱」的用户。
    #[serde(default = "default_plan_require_approval")]
    pub require_approval: bool,
    /// 单次自主执行的最大步骤数（防失控，超限自动停止）
    #[serde(default = "default_plan_max_steps")]
    pub max_steps: usize,
    /// 每执行 N 步保存一次检查点（供续跑/恢复）
    #[serde(default = "default_checkpoint_interval_steps")]
    pub checkpoint_interval_steps: usize,
    /// 长时任务心跳间隔（秒）
    #[serde(default = "default_heartbeat_interval_s")]
    pub heartbeat_interval_s: i64,
    /// 计划单步执行的**总**墙钟预算（秒）。0 = 使用默认（120s）。
    /// v3.2：可配置化——真实 LLM（DeepSeek v4 等）+ 工具回路单步常超 30s，
    /// 旧硬编码 30s 导致复杂任务自动拆解第一步即失败。
    #[serde(default)]
    pub step_timeout_secs: u64,
}

fn default_auto_decompose() -> bool {
    true
}

/// 计划审批闸门默认关闭：开启后每个复杂任务都会停在「等你批准」，与长续航主张冲突。
fn default_plan_require_approval() -> bool {
    false
}

fn default_plan_max_steps() -> usize {
    12
}

fn default_checkpoint_interval_steps() -> usize {
    1
}

fn default_heartbeat_interval_s() -> i64 {
    30
}

impl Default for PlanConfig {
    fn default() -> Self {
        Self {
            auto_decompose: default_auto_decompose(),
            require_approval: default_plan_require_approval(),
            max_steps: default_plan_max_steps(),
            checkpoint_interval_steps: default_checkpoint_interval_steps(),
            heartbeat_interval_s: default_heartbeat_interval_s(),
            step_timeout_secs: 0, // 0 = runner 使用内置默认 120s
        }
    }
}

/// 行为命名配置（webui 设置页 Behavior 分节；纯 Rust 离线模式持久化用）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NamingConfig {
    /// 会话标题自动生成开关（webui `behaviorForm.patches()` 写 `naming.enabled`）
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn default_true() -> bool {
    true
}

impl Default for NamingConfig {
    fn default() -> Self {
        Self {
            enabled: default_true(),
        }
    }
}

/// 隐私配置（webui 设置页 Privacy 分节；纯 Rust 离线模式持久化用）
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PrivacyConfig {
    /// 禁用网络遥测/观测（webui `privacy.disable_network_observability`）
    #[serde(default)]
    pub disable_network_observability: bool,
}

/// 控制台界面配置（JSON 键 `control_ui.*`）
///
/// 与 pyengine 的 `[control_ui]`（`gateway/config.py`）对齐：`default_locale` 是
/// 「浏览器无本地偏好时首屏渲染的语言」+「渠道固定通知的网关级语言」。
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ControlUiConfig {
    /// 网关级默认语言（`en` / `zh-Hans` / `ja` / `fr` / `de` / `es`）。
    ///
    /// **`en` 是基线语义**（与 Python 侧 `_resolve_locale` 一致）：仅当它被显式钉成
    /// 非英语值时才强制覆盖首屏语言；否则由请求的 `Accept-Language` 决定，
    /// 都没有才落到 `en`。客户端 localStorage 与手动切换始终优先。
    #[serde(default = "default_ui_locale")]
    pub default_locale: String,
}

fn default_ui_locale() -> String {
    "en".to_string()
}

/// 网关安全配置（JSON 键 `gateway.*`）
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct GatewayConfig {
    /// WS 握手 Origin 白名单的**追加**项（默认白名单之外的额外合法来源）。
    ///
    /// 默认白名单覆盖桌面端全部内置来源（见 `core/src/gateway/server.rs` 的
    /// `DEFAULT_WS_ORIGIN_ALLOWLIST`）：`localhost` / `127.0.0.1` / `[::1]` 的
    /// `http(s)` 任意端口、`tauri://localhost`、`http(s)://tauri.localhost`、
    /// `app://localhost`。本字段用于放行自定义桌面壳 / 反向代理来源；语义是
    /// **在默认白名单之上做加法**，无法通过它删掉默认项（防误配置把自家
    /// 桌面壳锁死在外）。
    ///
    /// 条目形如 `scheme://host[:port]`；带端口须精确匹配，不带端口接受任意端口。
    #[serde(default)]
    pub origin_allowlist: Vec<String>,
    /// 生产限流（W3.4）：默认开启，只作用于 `/api/*` REST（`/api/health` 与
    /// WS/静态资源豁免）。`None` = 默认；显式 false 才关闭（并应写审计）。
    #[serde(default)]
    pub rate_limit_enabled: Option<bool>,
    /// 令牌桶容量（突发上限）。默认 240。
    #[serde(default)]
    pub rate_limit_capacity: Option<u32>,
    /// 令牌桶补充速率（token/秒）。默认 40。
    #[serde(default)]
    pub rate_limit_refill_per_second: Option<f64>,
    /// 局域网监听显式 opt-in（OPC 遥控链路）。
    ///
    /// **默认 `false` = 只绑回环**，与改动前 `("127.0.0.1", port)` 逐字节一致。
    /// 置 `true` 只是**必要条件之一**：[`crate::node::decide_bind`] 还要求
    /// 「至少一台未撤销的已配对设备」且「地址在 RFC1918 之内」，三条同时成立才真绑。
    /// 因此把本字段单独改成 `true` 不会让网关暴露到局域网——这是刻意的：
    /// 开关被误改（配置被同步盘覆盖、UI 手滑）不该等于把引擎开到局域网。
    #[serde(default)]
    pub lan_opt_in: bool,
    /// 局域网监听地址（RFC1918 字面量，如 `"192.168.1.10"`）。
    ///
    /// `None` 或回环字面量 = 回环。`0.0.0.0` 与公网地址一律被
    /// [`crate::node::decide_bind`] 判 [`crate::node::BindError::NotPrivateLan`]，
    /// **回落回环并告警**，而不是拒绝启动——拒绝启动会让一个配置笔误变成
    /// 「应用打不开」，而回落回环只是「遥控没开」，两者代价不对称。
    #[serde(default)]
    pub bind_host: Option<String>,
}

impl GatewayConfig {
    /// 限流是否启用。环境变量 `MARGUERITE_RATE_LIMIT=off` 是运维紧急开关
    /// （优先级高于配置；只接受明确的 on/off 词，拼错时回落到配置）。
    pub fn rate_limit_is_enabled(&self) -> bool {
        if let Ok(raw) = std::env::var("MARGUERITE_RATE_LIMIT") {
            match raw.trim().to_ascii_lowercase().as_str() {
                "off" | "0" | "false" | "no" => return false,
                "on" | "1" | "true" | "yes" => return true,
                _ => {}
            }
        }
        self.rate_limit_enabled.unwrap_or(true)
    }

    pub fn rate_limit_capacity(&self) -> u32 {
        self.rate_limit_capacity.unwrap_or(240).max(1)
    }

    pub fn rate_limit_refill(&self) -> f64 {
        match self.rate_limit_refill_per_second {
            Some(value) if value.is_finite() && value >= 0.0 => value,
            _ => 40.0,
        }
    }
}

/// 运行时模式持久化（JSON 键 `mode.*`）。
///
/// `mode.switch` 把用户**最后一次选择**写进 `mode.current`，启动时据此恢复。
/// 此前这里只有一个 `bloom.parallel_enabled` 布尔，Plan / Ensemble / Omni 等模式
/// 无法被表达 → 重启静默回落 Agent。
///
/// 兼容边界：`current` 缺省为空串（= 升级前的老配置，未记录模式名），
/// 此时由 `crate::mode::persist::resolve_mode_from_config` 回落到历史语义
/// （`bloom.parallel_enabled` true ⇒ bloom，否则 agent）；不得因此解析失败。
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ModeConfig {
    /// 当前模式名（与 `modes/<name>.yaml` / `ModeKind::as_str()` 一致）。
    /// 空串 = 未记录（老配置），不是「无效值」。
    #[serde(default)]
    pub current: String,
}

/// Bloom 并行编排配置（webui 模型策略/对话路由可见；默认关闭，零行为变化）
///
/// 消费边界（诚实标注）：`parallel_enabled` 由 Rust 对话路径读取；
/// `selection_mode` / `all_failed_policy` / `candidates` 由 Python 侧车的
/// `llm_ensemble.*` 真实现消费（本段是离线镜像，纯 Rust 离线模式不参与决策）。
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct BloomConfig {
    /// 是否启用 Captain+Copilot 双模型并行推理（对话路径走 BloomOrchestrator）
    #[serde(default)]
    pub parallel_enabled: bool,
    /// 候选模型选择策略（由 Python 侧车消费；Rust 仅作离线镜像）
    #[serde(default)]
    pub selection_mode: String,
    /// 全部候选失败时的策略（由 Python 侧车消费；Rust 仅作离线镜像）
    #[serde(default = "default_all_failed_policy")]
    pub all_failed_policy: String,
    /// 集成候选模型配置（由 Python 侧车消费；Rust 仅作离线镜像）
    #[serde(default)]
    pub candidates: serde_json::Value,
}

fn default_all_failed_policy() -> String {
    "fallback_single".to_string()
}

/// 记忆 Dream 配置（设置页 › 高级 › 记忆与自学习组）
///
/// 默认全关闭：dream/自学习均为显式 opt-in，避免后台训练消耗 API Key。
/// 「高级选项」勾选后，self-learning 开关开启时 dream.enabled/auto_schedule
/// 会同步打开（config.patch.safe 返回 `linked: [...]`）。
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DreamConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub auto_schedule: bool,
}

/// 路由自学习的独立开关（JSON 键 `squilla_router.self_learning.*`）。
///
/// 与 [`RouterSelfLearningConfig::enabled`] **是两条不同的轴**：顶层 `enabled` 是
/// 老 YAML / 侧车契约里的路由自学习总开关，`self_learning.enabled` 是前端新写入的
/// 自学习开关。两者互不覆盖，只做各自投影。
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SelfLearningConfig {
    #[serde(default)]
    pub enabled: bool,
}

/// 路由自学习配置（设置页 › 高级 › 记忆与自学习组）
///
/// 真训练由 Python 侧车 + dream cadence 提供；Rust 离线模式保留「启用但无数据/
/// 不训练」基线（self-learning 状态 RPC 显示 disabled/no_data）。
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RouterSelfLearningConfig {
    /// 老契约的总开关（旧 YAML 只写这一项）；缺键即 false，零迁移。
    #[serde(default)]
    pub enabled: bool,
    /// 视觉模式（前端 `squilla_router.visual_mode`）；空串 = 未设置。
    #[serde(default)]
    pub visual_mode: String,
    /// 前端新写入的自学习开关；缺键即默认关闭（老 YAML 无此子表也能解析）。
    #[serde(default)]
    pub self_learning: SelfLearningConfig,
}

/// 嵌入后端配置（JSON 键 embeddings.*）
///
/// - `backend = "local"`（默认）：零依赖特征哈希（`LocalEmbedding`），离线、无需模型权重。
/// - `backend = "model"`：真实语义模型后端（需 `real-embed` feature 编译进引擎；加载失败自动回退 local）。
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct EmbeddingsConfig {
    /// 后端选择："local" | "model"
    #[serde(default = "default_embedding_backend")]
    pub backend: String,
    /// 模型标识（如 "all-minilm-l6-v2"）；留空用后端默认模型
    #[serde(default)]
    pub model: Option<String>,
}

fn default_embedding_backend() -> String {
    "local".to_string()
}

/// 模型路由模式配置（JSON 键 model_routing.mode）
///
/// 由 webui 模型路由切换器（`models.routing.set`）写入，持久化到 config.yaml。
/// 取值：direct（单模型直连）/ router（Squilla 路由）/ ensemble（LLM 集成）/ bloom（Bloom 并行编排）。
/// 此前该 RPC 仅由 Python 侧车实现（`PY_ENGINE_PREFIXES` 含 `models.routing.`），
/// 侧车离线时返回 NOT_IMPLEMENTED，导致「切换模型路由失败，请检查网关连接」。
/// 现改为 Rust 原生实现，无需侧车即可切换模型路由模式。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelRoutingConfig {
    #[serde(default = "default_routing_mode")]
    pub mode: String,
    /// 多模型融合时的汇总模型
    #[serde(default)]
    pub fusion_model: String,
    /// 候选模型列表（多模型融合/智能路由）
    #[serde(default)]
    pub candidate_models: Vec<String>,
    /// 跨供应商分层路由（Python 侧车消费 `squilla_router.cross_provider_tiers`；
    /// 本字段是 Rust 侧离线镜像，供 `config.get` 回读）
    #[serde(default)]
    pub cross_provider_tiers: bool,
}

fn default_routing_mode() -> String {
    "direct".to_string()
}

impl Default for ModelRoutingConfig {
    fn default() -> Self {
        Self {
            mode: default_routing_mode(),
            fusion_model: String::new(),
            candidate_models: Vec::new(),
            cross_provider_tiers: false,
        }
    }
}

/// 运维只读主机表配置（`ops.hosts`）。
///
/// 主机条目复用 [`crate::ops::HostRef`]（`{id, address, credential_ref}`），
/// 是 `ops.list_hosts` 的真实数据源。`credential_ref` 只存引用不存密钥明文；
/// 响应/错误边界一律脱敏（见 `gateway/ops_dispatch.rs::redact_credentials`）。
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct OpsConfig {
    /// 配置的运维主机清单；空表表示未配置（`list_hosts` 返回空，不报错）。
    #[serde(default)]
    pub hosts: Vec<crate::ops::HostRef>,
}

/// 上下文压力与入口截流配置（JSON 键 `context.*`）。
///
/// 整块**新增** ⇒ 缺字段的旧配置走 `ContextConfig::default()`，零迁移
/// （同 `MemoryConfig.layers` 的处理方式）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContextConfig {
    /// 三档压力阶梯 `[watch, advise, compact]`，必须严格递增且落在 `(0, 1]`。
    /// 坏值由 `crate::context::pressure::sanitize_ladder` 回落默认，不静默生效。
    #[serde(default = "default_context_ladder")]
    pub ladder: [f64; 3],
    /// 工具输出进历史前是否做入口截流（M1 Task 3）。
    ///
    /// **默认 true，且与现网一致**：D11（2026-10-29）已把中间截断无条件接进
    /// runtime / stream_loop / multi_strategy 三条回路 —— 此键是**紧急关闭阀**，
    /// 不是灰度开关。默认若取 false，升级后的第一天就会静默把模型看到的文本从
    /// 截断版换回全文（prompt 前缀全变、缓存全废），那正是最难排查的那种回归。
    #[serde(default = "default_entry_truncation")]
    pub entry_truncation: bool,
    /// 按窗口比例计算的压缩策略（`context.compaction.*`）。
    #[serde(default)]
    pub compaction: CompactionConfig,
    /// 交接包策略（`context.handoff.*`）。交接优先：能产出有效交接包时，
    /// 在软阈值只产包不压缩；只有继续硬撑到硬阈值才压缩。
    #[serde(default)]
    pub handoff: HandoffConfig,
}

/// 压缩策略配置：**没有固定 token 数**，触发点由窗口 × 比例 + 输出预留/余量算出。
///
/// 历史教训：固定 250K 这类硬数会直接扼杀 1M 窗口的长上下文模型（还没到一半就压）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompactionConfig {
    /// 是否启用按窗口比例的压缩策略。关闭时回落 legacy（预算 × 0.85）。
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// 是否允许自动压缩（false = 只允许手动 `context.compact`）。
    #[serde(default = "default_true")]
    pub auto: bool,
    /// 触发比例 `(0, 1]`；触发点还会被「窗口 − 输出预留 − 余量」压住。
    #[serde(default = "default_compaction_threshold_ratio")]
    pub threshold_ratio: f64,
    /// auto 扩张最大窗口的触发比例；默认 0.60，可按模型与成本调整。
    #[serde(default = "default_auto_expand_ratio")]
    pub auto_expand_ratio: f64,
    /// 输出预留之外的额外余量（token）。小窗口必须显式调低，否则解析会拒绝。
    #[serde(default = "default_compaction_headroom_tokens")]
    pub headroom_tokens: u64,
    /// 压缩后逐字保留的近期预算比例 `(0, 1]`。
    #[serde(default = "default_compaction_retain_ratio")]
    pub retain_ratio: f64,
    /// 本次请求的输出预留（token）。默认 8192，不随窗口放大。
    #[serde(default = "default_compaction_output_reserve")]
    pub output_reserve_tokens: u64,
}

fn default_compaction_threshold_ratio() -> f64 {
    0.80
}
fn default_auto_expand_ratio() -> f64 {
    crate::context::auto_expand::DEFAULT_AUTO_EXPAND_RATIO
}
fn default_compaction_headroom_tokens() -> u64 {
    8_192
}
fn default_compaction_retain_ratio() -> f64 {
    0.16
}
fn default_compaction_output_reserve() -> u64 {
    8_192
}

impl Default for CompactionConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            auto: true,
            threshold_ratio: default_compaction_threshold_ratio(),
            auto_expand_ratio: default_auto_expand_ratio(),
            headroom_tokens: default_compaction_headroom_tokens(),
            retain_ratio: default_compaction_retain_ratio(),
            output_reserve_tokens: default_compaction_output_reserve(),
        }
    }
}

/// 交接包配置。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HandoffConfig {
    /// 是否启用交接包（默认 true；关闭时行为与引入前一致）。
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// 新会话是否自动注入最近一份交接包（仅当会话尚无历史且项目一致）。
    #[serde(default = "default_true")]
    pub new_session_inject: bool,
    /// 软阈值：压力达到「窗口 × ratio」就产交接包（默认 0.60）。
    #[serde(default = "default_handoff_ratio")]
    pub ratio: f64,
}

fn default_handoff_ratio() -> f64 {
    0.60
}

impl Default for HandoffConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            new_session_inject: true,
            ratio: default_handoff_ratio(),
        }
    }
}

/// 见 `ContextConfig::entry_truncation` 的说明：缺键 = 开（保持现网行为）。
fn default_entry_truncation() -> bool {
    true
}

/// `context.ladder` 缺键时的默认三档阶梯；与压力分级共用同一常量，
/// 避免"配置默认"和"运行时默认"两份漂移。
fn default_context_ladder() -> [f64; 3] {
    crate::context::pressure::DEFAULT_LADDER
}

impl Default for ContextConfig {
    fn default() -> Self {
        Self {
            ladder: default_context_ladder(),
            entry_truncation: default_entry_truncation(),
            compaction: CompactionConfig::default(),
            handoff: HandoffConfig::default(),
        }
    }
}

/// 权限档位配置。`default_mode` 取值 `off` / `on` / `bypass` / `full`，空串表示未设置。
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct PermissionsConfig {
    #[serde(default)]
    pub default_mode: String,
}

/// 智能体配置段（`agent.*`）。
///
/// `roles` 是角色 → 模型偏好覆盖表（W3 角色路由配置面）：键为角色名（保存原样，
/// 运行时经 `normalize_role` 归一），值为模型名。命中覆盖表时优先于内置角色表；
/// 空段 = 全部走 `multi_strategy::builtin_role_route_table` 内置偏好。
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct AgentConfig {
    #[serde(default)]
    pub roles: std::collections::BTreeMap<String, String>,
}

/// 主配置结构体
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Config {
    /// 模型配置
    #[serde(default)]
    pub model: ModelConfig,
    /// MCP 配置
    #[serde(default)]
    pub mcp: McpConfig,
    /// 记忆系统配置
    #[serde(default)]
    pub memory: MemoryConfig,
    /// 上下文压力与入口截流配置（`context.*`）
    #[serde(default)]
    pub context: ContextConfig,
    /// 记忆 Dream 子配置（嵌套在 memory 下，JSON 键 memory.dream.*）
    #[serde(default)]
    pub dream: DreamConfig,
    /// 路由自学习（JSON 键 squilla_router.self_learning.*）
    #[serde(default)]
    pub squilla_router: RouterSelfLearningConfig,
    /// 技能系统配置
    #[serde(default)]
    pub skills: SkillsConfig,
    /// 护栏配置
    #[serde(default)]
    pub guard: crate::guard::GuardConfig,
    /// 权限档位（`permissions.default_mode`）。
    ///
    /// 此前后端没有这个字段：前端「完全权限」开关写的键被 serde 静默丢弃，
    /// 既存不住也读不回，表现为「开了完全权限仍然弹审批」（2026-11-08 真机）。
    #[serde(default)]
    pub permissions: PermissionsConfig,
    /// 智能体段（`agent.roles`：角色 → 模型偏好覆盖表，W3 角色路由配置面）。
    #[serde(default)]
    pub agent: AgentConfig,
    /// 日志配置
    #[serde(default)]
    pub log: LogConfig,
    /// 复杂任务自动拆解与长续航配置
    #[serde(default)]
    pub plan: PlanConfig,
    /// 行为命名配置（纯 Rust 离线模式：会话标题自动生成开关）
    #[serde(default)]
    pub naming: NamingConfig,
    /// 隐私配置（纯 Rust 离线模式：网络遥测开关）
    #[serde(default)]
    pub privacy: PrivacyConfig,
    /// 运行时模式持久化（`mode.current`）：重启后恢复用户上次选择的模式
    #[serde(default)]
    pub mode: ModeConfig,
    /// Bloom 并行编排配置（对话路径 Captain+Copilot 双模型并行）
    #[serde(default)]
    pub bloom: BloomConfig,
    /// 嵌入后端配置（语义检索/语义意图缓存的向量来源）
    #[serde(default)]
    pub embeddings: EmbeddingsConfig,
    /// 模型路由模式（direct/router/ensemble/bloom），由 webui 模型路由切换器写入
    #[serde(default)]
    pub model_routing: ModelRoutingConfig,
    /// 控制台界面配置（`control_ui.default_locale`）：网关托管的 console 首屏语言
    #[serde(default)]
    pub control_ui: ControlUiConfig,
    /// 网关安全配置（`gateway.origin_allowlist` 等）：WS 握手来源白名单扩展
    #[serde(default)]
    pub gateway: GatewayConfig,
    /// 运维只读主机表（`ops.hosts`）：`ops.list_hosts` 的真实数据源。
    ///
    /// 默认空表（零行为变化），配置后 `ops.*` 才拿到真实主机；见 `ops/executor.rs`。
    #[serde(default)]
    pub ops: OpsConfig,
    /// 插件远程源（DSH 开源生态接入）：`market.remote.search` / `market.install_url`
    #[serde(default)]
    pub plugins: PluginsConfig,
    /// 未声明的配置键兜底（`ui.*` / `audio.*` / `models.*` 等前端或侧车自有段）。
    ///
    /// 为什么必须有：`serde_yaml` 默认**丢弃**未知键，而 [`Config::save_to`] 是
    /// `to_string(self)` 的**全量覆盖写** —— 用户手写/其它进程写入的段会在每次
    /// Rust 保存时被物理删除，接口却回 `ok:true`（静默丢配置）。
    /// `flatten` 让读盘时把这些键收进来，写盘时再**平铺回父对象**（不会包成
    /// `extra:` 子键），从而 Rust 只改自己认识的键。
    #[serde(flatten, default)]
    pub extra: std::collections::BTreeMap<String, serde_yaml::Value>,
}

/// 插件市场配置（远程索引）。
///
/// 默认**空 URL = 不启用**：不在用户不知情时对外发起请求；
/// 一旦填写，`market.remote.search` 就按该索引拉取插件列表。
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PluginsConfig {
    /// 插件索引 JSON 的 https 地址（形状见 `gateway::market_remote` 模块文档）
    #[serde(default)]
    pub registry_url: String,
}

/// 解析配置目录（纯函数，便于单测；顺序：`MARGUERITE_CONFIG_DIR` > 用户主目录）。
///
/// 空串视为未设置（Windows 上传空变量很常见，不能因此把配置目录解析成当前目录）。
fn resolve_config_dir(env_override: Option<std::ffi::OsString>, home: Option<PathBuf>) -> PathBuf {
    if let Some(dir) = env_override.filter(|v| !v.is_empty()) {
        return PathBuf::from(dir);
    }
    home.unwrap_or_else(|| PathBuf::from("."))
        .join(".marguerite")
}

/// 解析数据目录（纯函数，便于单测；顺序：`MARGUERITE_DATA_DIR` > 平台默认）。
///
/// 与 [`resolve_config_dir`] 同构：空串视为未设置。两者必须**成对**覆盖 ——
/// 只隔离 `config_dir()` 会漏掉所有走 `data_dir()` 的运行时数据
/// （`audit.db` / `credentials.json` / `gateway-token` / cache / `sidecar.json`）。
fn resolve_data_dir(env_override: Option<std::ffi::OsString>, base: Option<PathBuf>) -> PathBuf {
    if let Some(dir) = env_override.filter(|v| !v.is_empty()) {
        return PathBuf::from(dir);
    }
    base.unwrap_or_else(|| PathBuf::from("."))
        .join("Marguerite")
}

/// 剥离 UTF-8 BOM（`EF BB BF` 对应的 `U+FEFF`）。
///
/// # 为什么必须容忍而不是报错
///
/// 实测缺陷：`.opensquilla/config.toml` 首字节带 BOM，网关启动直接
/// `Invalid statement (at line 1, column 1)`；同样的字节在 YAML / JSON 上会让解析器
/// 在首行报 "did not find expected node content"。配置文件是用户可直接编辑的，
/// Windows 记事本与不少编辑器默认写 BOM —— 让用户猜「哪一份、为什么」成本远高于
/// 读取时剥离三个字节。BOM 只在文件开头有意义，剥离不影响任何合法内容。
pub fn strip_bom(raw: &str) -> &str {
    raw.strip_prefix('\u{feff}').unwrap_or(raw)
}

impl Config {
    /// 获取默认配置目录路径（~/.marguerite/；单测可覆盖，或多实例/隔离测试用
    /// `MARGUERITE_CONFIG_DIR` 显式指定）
    pub fn config_dir() -> PathBuf {
        if let Some(dir) = crate::persistence::OVERRIDE_CONFIG_DIR.with(|c| c.borrow().clone()) {
            return dir;
        }
        // 显式环境变量覆盖：`dirs::home_dir()` 在 Windows 上走 Known Folder API，
        // **不认 USERPROFILE/HOME**。仅改 HOME 起「隔离网关」时它会照样读写真实
        // ~/.marguerite/config.yaml，既污染用户配置、又与生产 daemon 争抢同一份文件
        // （正是并发写丢更新的现场）。隔离测试/多实例部署必须用这个变量隔离。
        resolve_config_dir(std::env::var_os("MARGUERITE_CONFIG_DIR"), dirs::home_dir())
    }

    /// 覆盖配置根目录（测试辅助）。线程局部、可重复覆盖：每个用例线程注入各自的
    /// 临时目录，并行测试互不串扰（取代 OnceLock「设一次」语义，根除跨用例 flaky）。
    ///
    /// **不挂 `#[cfg(test)]`**：`core/tests/*` 是独立 crate，链接的是非 test 构建的
    /// 库产物，`cfg(test)` 下的辅助函数在那边根本不存在 —— 集成测试一旦调用就整体
    /// 编译失败（`cargo test --all-targets` 直接挂掉，不只是少跑几个用例）。
    /// 生产代码除测试外不会调用它，留下无副作用。
    pub fn set_config_dir_override(path: PathBuf) {
        crate::persistence::OVERRIDE_CONFIG_DIR.with(|c| *c.borrow_mut() = Some(path));
    }

    /// 测试辅助：读取当前线程的配置目录覆盖（None = 未注入）。
    /// 供依赖 `Config::data_dir()` 的持久化模块（如桌宠状态台账）在单测时
    /// 优先落到注入的临时目录，避免读写真实用户数据。
    #[cfg(test)]
    pub fn current_config_dir_override() -> Option<PathBuf> {
        crate::persistence::OVERRIDE_CONFIG_DIR.with(|c| c.borrow().clone())
    }

    /// 获取默认配置文件路径 (~/.marguerite/config.yaml)
    pub fn config_path() -> PathBuf {
        Self::config_dir().join("config.yaml")
    }

    /// 获取应用数据目录（持久化数据：经验台账 / 长期记忆）
    ///
    /// 优先 `AppData/Local`（Windows）/ `~/Library/Application Support`（macOS）/
    /// `~/AppData`（Linux XDG 回退），末尾统一加 `Marguerite`，
    /// 保证跨会话持久、不落临时目录。
    ///
    /// `MARGUERITE_DATA_DIR` 可整体覆盖（空串视为未设置），与
    /// [`Config::config_dir`] 的 `MARGUERITE_CONFIG_DIR` 同构。
    /// 这是 Safe Mode（S10）的前置条件：只有 `config_dir()` 能隔离是不够的 ——
    /// `audit.db` / `credentials.json` / `gateway-token` / 各类 cache / `sidecar.json`
    /// 都经 `data_dir()` 拼路径，不覆盖就仍会读用户真实数据。
    pub fn data_dir() -> PathBuf {
        resolve_data_dir(
            std::env::var_os("MARGUERITE_DATA_DIR"),
            dirs::data_local_dir().or_else(dirs::home_dir),
        )
    }

    /// 加载配置
    ///
    /// 从 `~/.marguerite/config.yaml` 加载配置。
    /// 如果文件不存在，则创建默认配置并写入。
    pub fn load() -> Result<Self> {
        let config_path = Self::config_path();

        let mut config = if config_path.exists() {
            let content = std::fs::read_to_string(&config_path)?;
            let config: Config = serde_yaml::from_str(strip_bom(&content))?;
            info!("配置已加载: {}", config_path.display());
            config
        } else {
            info!("配置文件不存在，创建默认配置: {}", config_path.display());
            let config = Config::default();
            config.save()?;
            config
        };

        // 安全注入：API Key / 模型 / BaseURL / 提供商 优先从环境变量与 .env 文件读取，
        // **绝不**要求把密钥写进 config.yaml（避免误提交）。优先级：进程环境变量 > .env 文件 > YAML 默认值。
        config.apply_env_overrides();
        Ok(config)
    }

    /// 从环境变量与项目根 `.env` 文件叠加模型配置覆盖。
    ///
    /// 设计铁律：密钥只走环境变量 / `.env`，不进版本库、不进 YAML 明文。
    /// 若进程环境变量已设置则直接采用；否则尝试从候选路径读取 `.env`（手动解析，
    /// 不依赖 `dotenv` 第三方库，也不调用已弃用的 `std::env::set_var`）。
    fn apply_env_overrides(&mut self) {
        use std::collections::HashMap;

        // 1) 收集 .env 文件中的覆盖（手动解析 KEY=VALUE，忽略注释与空行）
        let mut dotenv: HashMap<String, String> = HashMap::new();
        // 注入了配置目录覆盖（测试隔离 / 多实例）时**不读工作区 `.env`**：那份文件属于
        // 开发机真实凭据，会让「不得借用密钥」的用例读到 sk-… 而假红（实测
        // `model::selector` 两条 copilot 用例）。生产路径没有覆盖，候选顺序不变。
        let isolated = crate::persistence::OVERRIDE_CONFIG_DIR.with(|c| c.borrow().is_some());
        let candidates: Vec<PathBuf> = if isolated {
            vec![Self::config_dir().join(".env")]
        } else {
            vec![PathBuf::from(".env"), Self::config_dir().join(".env")]
        };
        for candidate in candidates {
            if let Ok(content) = std::fs::read_to_string(&candidate) {
                for line in strip_bom(&content).lines() {
                    let line = line.trim();
                    if line.is_empty() || line.starts_with('#') {
                        continue;
                    }
                    if let Some((k, v)) = line.split_once('=') {
                        let k = k.trim();
                        let v = v.trim().trim_matches('"').trim_matches('\'');
                        if !k.is_empty() {
                            dotenv.insert(k.to_string(), v.to_string());
                        }
                    }
                }
            }
        }

        // 2) 解析单个键：进程环境变量优先，其次 .env
        let resolve = |key: &str| -> Option<String> {
            if let Ok(v) = std::env::var(key) {
                if !v.is_empty() {
                    return Some(v);
                }
            }
            dotenv.get(key).filter(|v| !v.is_empty()).cloned()
        };

        // 3) 先叠加 provider/model/base_url —— 密钥归属判定必须基于**最终的** provider，
        //    否则「同一次 load 里先读密钥、后换 provider」会用旧 provider 的归属标记放行。
        if let Some(v) = resolve("MARGUERITE_MODEL") {
            self.model.model_name = v;
        }
        if let Some(v) = resolve("MARGUERITE_BASE_URL") {
            self.model.base_url = v;
        }
        if let Some(v) = resolve("MARGUERITE_PROVIDER") {
            self.model.provider = v;
        }

        // 4) 密钥：**唯一解析链**在 `byok::resolve_api_key_checked`，本层只负责调用。
        //
        //    历史缺陷：这里曾内联一份「全局槽 + provider 标签」的判定，与 byok 里那份重复，
        //    且标记缺省时默认放行 → A 家 key 被发给 B 家端点（见 docs/evidence）。
        //    现在归属只认 `MARGUERITE_API_KEY_BINDING=profile:<id>` / `endpoint:<url>`，
        //    未绑定一律 fail-closed，并把可诊断问题写进日志（请求侧会回 API_KEY_UNBOUND）。
        let (profile_id, profile_provider, declared_env, profile_base_url) =
            match Self::active_profile_identity() {
                Some((id, provider, declared, base_url)) => (id, provider, declared, base_url),
                None => (
                    String::new(),
                    self.model.provider.clone(),
                    String::new(),
                    self.model.base_url.clone(),
                ),
            };
        let resolution = crate::model::byok::resolve_api_key_checked(
            &profile_id,
            &profile_provider,
            &profile_base_url,
            "",
            &declared_env,
            None,
        );
        if let Some(ref issue) = resolution.issue {
            // 具名本地运行时（ollama/lmstudio…）免密钥：未绑定的全局云 key 与它无关，
            // 门禁会豁免放行（见 chat::api_key_gate 缺陷 C），此处不再误报“已拒绝”。
            // 清空 api_key 的逻辑保持不变——本地端点本就不带密钥。
            if !crate::model::byok::is_local_runtime(&profile_provider) {
                warn!("{}", issue.message());
            }
        }
        if !resolution.key.is_empty() {
            self.model.api_key = resolution.key;
        } else if resolution.issue.is_some() {
            // 存在未绑定的全局密钥：fail-closed，清掉可能残留的旧值，
            // 让请求在门禁处拿到 API_KEY_UNBOUND（而不是带着别家 key 发出去）。
            self.model.api_key.clear();
        }
        // 无全局密钥、解析为空：保留配置文件里已有的值（旧 YAML 手写密钥的兼容路径）。

        if !self.model.api_key.is_empty() {
            info!(
                "模型后端已启用：provider={} model={}（密钥来源：环境变量/.env，仅驻内存，save() 不落 YAML）",
                self.model.provider, self.model.model_name
            );
        }
    }

    /// 保存配置到默认路径
    ///
    /// E3/K1 凭证护栏：`api_key` 带 `#[serde(skip_serializing)]`，本方法**结构性**
    /// 不可能把密钥写进 YAML（即使内存中已由 env/.env/补丁注入）。
    pub fn save(&self) -> Result<()> {
        let config_path = Self::config_path();
        self.save_to(&config_path)
    }

    /// 保存配置到指定路径（同样受 `skip_serializing` 护栏保护，密钥不落盘）
    pub fn save_to(&self, path: &PathBuf) -> Result<()> {
        #[cfg(test)]
        if should_fail_config_save_for_test() {
            return Err(anyhow::anyhow!("测试注入的配置保存失败"));
        }
        // 确保目录存在
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let content = serde_yaml::to_string(self)?;
        debug_assert!(
            !content.contains("api_key"),
            "config.yaml 序列化产物不得包含 api_key 字段"
        );
        std::fs::write(path, content)?;
        info!("配置已保存: {}", path.display());
        Ok(())
    }

    /// 把 API Key 写入配置目录 `.env`（MARGUERITE_API_KEY=...），返回 .env 路径。
    ///
    /// E3/K1 凭证护栏的配套写入侧：`config.patch.safe` 收到 `model.api_key` 时
    /// 调用本方法转写 `.env`（密钥唯一合法落盘位置），YAML 永不落钥。
    /// 已存在的同名键会被替换；无 `.env` 时创建。失败仅告警不阻断（密钥仍在内存生效）。
    pub fn write_env_key(key: &str) -> Option<PathBuf> {
        Self::write_env_key_to(&Self::config_dir().join(".env"), key)
    }

    /// [`Self::write_env_key`] 的路径注入版本（单测用，避免触碰真实用户目录）。
    fn write_env_key_to(env_path: &std::path::Path, key: &str) -> Option<PathBuf> {
        let written = Self::write_env_var_to(env_path, "MARGUERITE_API_KEY", key);
        if let Some(p) = &written {
            info!("API Key 已转写 {}（YAML 不落钥）", p.display());
        }
        written
    }

    /// 获取日志目录路径
    pub fn log_dir(&self) -> PathBuf {
        Self::config_dir().join("logs")
    }

    /// 从配置目录 `.env` 删除 API Key（`MARGUERITE_API_KEY=` 整行移除）。
    ///
    /// 为什么必须有它：`save()` 结构性不落钥（`api_key` 带 `skip_serializing`），
    /// 所以「清空内存里的密钥再 save」**不会**改变已生效的密钥 —— 下次
    /// [`Self::load`] 的 `apply_env_overrides` 会从 `.env` 原样读回来。任何
    /// 「移除密钥/移除主档案」的入口都必须经这里真正删掉 `.env` 里那一行，
    /// 否则就是「UI 说已移除、引擎照旧在用」。其余键（provider/base_url/…）保留。
    ///
    /// 返回 `true` = 确实删掉了一行；`false` = 文件不存在或本就没有该键（如实报告，不谎称）。
    pub fn remove_env_key() -> bool {
        let env_path = Self::config_dir().join(".env");
        let key_removed = Self::remove_env_key_from(&env_path);
        // 归属标记与全局密钥同生共死：残留标记会让后来手动写入的「无标记」全局密钥
        // 被误判为属于别家 provider 而拒绝使用（一次移除变成永久静默失效）。
        let _ = Self::remove_env_var_from(&env_path, Self::ENV_KEY_PROVIDER_MARKER);
        let _ = Self::remove_env_var_from(&env_path, Self::ENV_KEY_BINDING);
        key_removed
    }

    /// [`Self::remove_env_key`] 的路径注入版本（单测用，避免触碰真实用户目录）。
    fn remove_env_key_from(env_path: &Path) -> bool {
        Self::remove_env_var_from(env_path, "MARGUERITE_API_KEY")
    }

    /// **旧式**归属标记：记录 `MARGUERITE_API_KEY` 属于哪个 provider。
    ///
    /// 已停用：provider 是标签而不是身份（大量第三方端点共用 `custom`），
    /// 无法区分同标签的不同端点，实测会把 A 家密钥发到 B 家端点。
    /// 现在只作为诊断线索读取（错误信息里提示用户迁移），不再具备放行能力。
    pub const ENV_KEY_PROVIDER_MARKER: &'static str = "MARGUERITE_API_KEY_PROVIDER";

    /// 全局密钥的**归属绑定**键（新口径）。
    ///
    /// 取值只有两种：
    /// - `profile:<档案 id>`：这把全局密钥属于该档案（推荐）；
    /// - `endpoint:<归一化 base_url>`：无档案的 config-only 场景，绑定到具体端点。
    ///
    /// 缺省 / 不匹配 → fail-closed：不把密钥发往未绑定的端点，并返回 `API_KEY_UNBOUND`
    /// 与绑定路径（见 `byok::KeyIssue::message`）。
    pub const ENV_KEY_BINDING: &'static str = "MARGUERITE_API_KEY_BINDING";

    /// 档案专属密钥的环境变量名：`MARGUERITE_API_KEY_<PROFILE_ID>`
    /// （大写，`-` / `.` 归一为 `_`，与 byok 回退链的历史命名一致）。
    pub fn env_slot_name(profile_id: &str) -> String {
        format!(
            "MARGUERITE_API_KEY_{}",
            profile_id.to_uppercase().replace(['-', '.'], "_")
        )
    }

    /// 读取 `.env` 键值对（先 cwd 的 `.env`，再配置目录的 `.env`，后者覆盖前者）。
    ///
    /// 与 [`Self::apply_env_overrides`] 的读取顺序严格一致 —— 两处若不一致，
    /// 就会出现「load 时读到 A 值、resolve 时读到 B 值」的分裂真相。
    pub fn read_env_vars() -> std::collections::HashMap<String, String> {
        let mut map = std::collections::HashMap::new();
        // 与 `apply_env_overrides` 同一隔离口径：注入了配置目录覆盖（测试/多实例）时
        // 不读工作区 `.env`，否则开发机真实密钥会漏进「不得借用密钥」的断言。
        let isolated = crate::persistence::OVERRIDE_CONFIG_DIR.with(|c| c.borrow().is_some());
        let candidates: Vec<PathBuf> = if isolated {
            vec![Self::config_dir().join(".env")]
        } else {
            vec![PathBuf::from(".env"), Self::config_dir().join(".env")]
        };
        for candidate in candidates {
            let Ok(content) = std::fs::read_to_string(&candidate) else {
                continue;
            };
            for line in content.lines() {
                let line = line.trim();
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }
                if let Some((k, v)) = line.split_once('=') {
                    let k = k.trim();
                    let v = v.trim().trim_matches('"').trim_matches('\'');
                    if !k.is_empty() {
                        map.insert(k.to_string(), v.to_string());
                    }
                }
            }
        }
        map
    }

    /// 写入单个键到 `.env`：替换同名行或追加；空值 no-op；保留其余行与注释。
    ///
    /// 路径注入版本（单测用，避免触碰真实用户目录）。
    pub fn write_env_var_to(env_path: &Path, name: &str, value: &str) -> Option<PathBuf> {
        if value.is_empty() || name.is_empty() {
            return None;
        }
        let res = (|| -> Result<(), anyhow::Error> {
            let mut lines: Vec<String> = std::fs::read_to_string(env_path)
                .map(|c| c.lines().map(str::to_string).collect())
                .unwrap_or_default();
            let new_line = format!("{name}={value}");
            let prefix = format!("{name}=");
            match lines
                .iter_mut()
                .find(|l| l.trim_start().starts_with(&prefix))
            {
                Some(l) => *l = new_line,
                None => lines.push(new_line),
            }
            if let Some(p) = env_path.parent() {
                std::fs::create_dir_all(p)?;
            }
            std::fs::write(env_path, lines.join("\n") + "\n")?;
            // `.env` 是本仓**唯一合法**的明文密钥落盘位置（见 observability::redact），
            // 因此必须只有属主可读。每次写入都收紧一次：覆写不会重置已有文件的
            // mode，老的 0644 文件不补这一步就永远是 0644。
            let _ = crate::persistence::harden_private_file(env_path);
            Ok(())
        })();
        match res {
            Ok(()) => Some(env_path.to_path_buf()),
            Err(e) => {
                tracing::warn!("写入 .env 键 {name} 失败（仅驻内存生效）: {e}");
                None
            }
        }
    }

    /// 删除 `.env` 中指定键（整行），返回是否确实删掉了一行（不谎称成功）。
    pub fn remove_env_var_from(env_path: &Path, name: &str) -> bool {
        let Ok(content) = std::fs::read_to_string(env_path) else {
            return false;
        };
        let prefix = format!("{name}=");
        let kept: Vec<&str> = content
            .lines()
            .filter(|l| !l.trim_start().starts_with(&prefix))
            .collect();
        if kept.len() == content.lines().count() {
            return false; // 本来就没有该键
        }
        match std::fs::write(env_path, kept.join("\n") + "\n") {
            Ok(()) => {
                info!("键 {name} 已从 {} 移除", env_path.display());
                true
            }
            Err(e) => {
                tracing::warn!("从 .env 移除键 {name} 失败: {e}");
                false
            }
        }
    }

    /// 把密钥写进**档案专属槽**（`MARGUERITE_API_KEY_<PROFILE_ID>`）。
    pub fn write_env_key_slot(profile_id: &str, key: &str) -> Option<PathBuf> {
        Self::write_env_var_to(
            &Self::config_dir().join(".env"),
            &Self::env_slot_name(profile_id),
            key,
        )
    }

    /// 删除档案专属槽；返回是否确实删掉。
    pub fn remove_env_key_slot(profile_id: &str) -> bool {
        Self::remove_env_var_from(
            &Self::config_dir().join(".env"),
            &Self::env_slot_name(profile_id),
        )
    }

    /// **旧式**写法：把密钥写进全局槽 `MARGUERITE_API_KEY`，并写入 provider 标记。
    ///
    /// 仅用于兼容/测试“升级前形态”。新代码禁止再用它（写出来的 key 在新解析链里
    /// 是未绑定的，会被 fail-closed 拒绝）；请用 [`Self::write_env_key_slot`] 或
    /// [`Self::write_env_key_binding`]。
    pub fn write_env_key_for(provider: &str, key: &str) -> Option<PathBuf> {
        if key.is_empty() {
            return None;
        }
        let env_path = Self::config_dir().join(".env");
        Self::write_env_var_to(&env_path, "MARGUERITE_API_KEY", key)?;
        if !provider.trim().is_empty() {
            Self::write_env_var_to(&env_path, Self::ENV_KEY_PROVIDER_MARKER, provider.trim());
        }
        Some(env_path)
    }

    /// 当前 active 档案的身份 `(id, provider, api_key_env, base_url)`。
    ///
    /// `api_key_env` 为档案声明的密钥环境变量名（设置页「使用环境变量」，可为空）；
    /// `base_url` 用于端点级归属绑定（`endpoint:<归一化 url>`）。
    /// 只做轻量 JSON 解析而不依赖 `ModelRegistry`：持久化层被模型层依赖，
    /// 反向依赖会形成模块环。文件缺失 / 损坏 → `None`（调用方回退全局槽）。
    pub fn active_profile_identity() -> Option<(String, String, String, String)> {
        let content = std::fs::read_to_string(Self::config_dir().join("models.json")).ok()?;
        let v: serde_json::Value = serde_json::from_str(strip_bom(&content)).ok()?;
        let active = v.get("active")?.as_str()?.to_string();
        let profile = v.get("profiles")?.get(&active)?;
        let provider = profile.get("provider")?.as_str()?.to_string();
        let api_key_env = profile
            .get("api_key_env")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_string();
        let base_url = profile
            .get("base_url")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_string();
        Some((active, provider, api_key_env, base_url))
    }

    /// 写入全局密钥的归属绑定（`profile:<id>` 或 `endpoint:<url>`）。
    ///
    /// 只改绑定、不动密钥本身；供设置页/迁移脚本把旧式 `.env` 升到新口径。
    pub fn write_env_key_binding(binding: &str) -> Option<PathBuf> {
        let binding = binding.trim();
        if binding.is_empty() {
            return None;
        }
        let env_path = Self::config_dir().join(".env");
        Self::write_env_var_to(&env_path, Self::ENV_KEY_BINDING, binding)?;
        // 旧标记会让诊断信息误以为仍是旧口径；绑定成功后一并清掉。
        let _ = Self::remove_env_var_from(&env_path, Self::ENV_KEY_PROVIDER_MARKER);
        Some(env_path)
    }

    /// 按「生效归属」写入密钥：
    /// - active 档案的 provider 与传入 provider 相符 → 写该档案的分槽（多 provider 并存）；
    /// - 否则 → 写全局槽 + **端点绑定**（`endpoint:<base_url>`，不再用 provider 标签）。
    pub fn write_env_key_for_active(provider: &str, base_url: &str, key: &str) -> Option<PathBuf> {
        if key.is_empty() {
            return None;
        }
        if let Some((id, active_provider, _, _)) = Self::active_profile_identity() {
            if active_provider.eq_ignore_ascii_case(provider.trim()) {
                return Self::write_env_key_slot(&id, key);
            }
        }
        let env_path = Self::write_env_key_for("", key)?;
        let token = crate::model::byok::binding_token_for_endpoint(base_url);
        Self::write_env_var_to(&env_path, Self::ENV_KEY_BINDING, &token)?;
        Some(env_path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn test_config_default() {
        let config = Config::default();
        assert_eq!(config.model.provider, "deepseek");
        assert_eq!(config.model.model_name, "deepseek-v4-pro");
        assert_eq!(config.log.level, "info");
    }

    #[test]
    fn an_old_config_file_without_the_context_section_still_loads() {
        // 这就是「零迁移」的可执行证明：删掉整节也必须能解析。
        let cfg: Config = serde_json::from_str(r#"{"model":{"provider":"openai"}}"#)
            .expect("缺 context 节的旧配置必须解析成功");
        assert_eq!(cfg.context.ladder, crate::context::pressure::DEFAULT_LADDER);
        // D11 已无条件上线入口截流 ⇒ 缺键必须等于**现网行为**（开），
        // 否则「升级」这件事本身就会把模型看到的文本换掉。
        assert!(cfg.context.entry_truncation);
    }

    #[test]
    fn a_ladder_written_backwards_does_not_take_effect() {
        let cfg: Config = serde_json::from_str(r#"{"context":{"ladder":[0.9,0.5,0.3]}}"#).unwrap();
        assert_eq!(
            crate::context::pressure::sanitize_ladder(cfg.context.ladder),
            crate::context::pressure::DEFAULT_LADDER
        );
    }

    /// 配置目录解析顺序：`MARGUERITE_CONFIG_DIR` 覆盖 > 用户主目录。
    ///
    /// 该变量是隔离测试/多实例部署的**唯一可靠手段**：Windows 上
    /// `dirs::home_dir()` 走 Known Folder API，不认 `USERPROFILE`/`HOME`，
    /// 只改 HOME 起的「隔离网关」会照样读写真实 `~/.marguerite`。
    #[test]
    fn test_resolve_config_dir_prefers_env_override() {
        use std::ffi::OsString;

        // 显式覆盖优先（且不回落到 home）
        assert_eq!(
            resolve_config_dir(
                Some(OsString::from("D:\\iso\\cfg")),
                Some(PathBuf::from("C:\\Users\\real"))
            ),
            PathBuf::from("D:\\iso\\cfg")
        );
        // 未设置 → 主目录下 .marguerite
        assert_eq!(
            resolve_config_dir(None, Some(PathBuf::from("C:\\Users\\real"))),
            PathBuf::from("C:\\Users\\real").join(".marguerite")
        );
        // 空串按未设置处理：否则配置目录会被解析成当前工作目录（配置静默丢失）
        assert_eq!(
            resolve_config_dir(
                Some(OsString::new()),
                Some(PathBuf::from("C:\\Users\\real"))
            ),
            PathBuf::from("C:\\Users\\real").join(".marguerite")
        );
        // 主目录不可得时的兜底：相对当前目录，不 panic
        assert_eq!(
            resolve_config_dir(None, None),
            PathBuf::from(".").join(".marguerite")
        );
    }

    /// S10 前置：`data_dir()` 必须也能被环境变量整体覆盖，否则 Safe Mode
    /// 只能隔离 `config.yaml`，而 `audit.db` / `credentials.json` /
    /// `gateway-token` / cache / `sidecar.json` 仍会读用户真实数据。
    #[test]
    fn test_resolve_data_dir_prefers_env_override() {
        use std::ffi::OsString;

        // 显式覆盖优先（且不回落到平台默认）
        assert_eq!(
            resolve_data_dir(
                Some(OsString::from("D:\\iso\\data")),
                Some(PathBuf::from("C:\\Users\\real\\AppData\\Local"))
            ),
            PathBuf::from("D:\\iso\\data")
        );
        // 未设置 → 平台默认目录下 Marguerite
        assert_eq!(
            resolve_data_dir(None, Some(PathBuf::from("C:\\Users\\real\\AppData\\Local"))),
            PathBuf::from("C:\\Users\\real\\AppData\\Local").join("Marguerite")
        );
        // 空串按未设置处理：否则数据目录会被解析成当前工作目录
        assert_eq!(
            resolve_data_dir(
                Some(OsString::new()),
                Some(PathBuf::from("C:\\Users\\real\\AppData\\Local"))
            ),
            PathBuf::from("C:\\Users\\real\\AppData\\Local").join("Marguerite")
        );
        // 平台默认不可得时的兜底：相对当前目录，不 panic
        assert_eq!(
            resolve_data_dir(None, None),
            PathBuf::from(".").join("Marguerite")
        );
    }

    #[test]
    fn test_config_serialize_deserialize() {
        let config = Config::default();
        let yaml = serde_yaml::to_string(&config).unwrap();
        let deserialized: Config = serde_yaml::from_str(&yaml).unwrap();
        assert_eq!(deserialized.model.provider, config.model.provider);
        assert_eq!(deserialized.log.level, config.log.level);
    }

    #[test]
    fn test_config_ops_hosts_round_trip() {
        // `ops.hosts` 是可序列化/反序列化的主机注册表（M3 生产接线的数据源）。
        let mut config = Config::default();
        config.ops.hosts = vec![
            crate::ops::HostRef::new("node-1", "deploy@10.0.0.5:22", "cred-ref-1").unwrap(),
            crate::ops::HostRef::new("node-2", "10.0.0.6", "cred-ref-2").unwrap(),
        ];
        let yaml = serde_yaml::to_string(&config).unwrap();
        let deserialized: Config = serde_yaml::from_str(&yaml).unwrap();
        assert_eq!(deserialized.ops.hosts.len(), 2);
        assert_eq!(deserialized.ops.hosts[0].id, "node-1");
        assert_eq!(deserialized.ops.hosts[0].address, "deploy@10.0.0.5:22");
        assert_eq!(deserialized.ops.hosts[1].address, "10.0.0.6");
        // 默认配置 -> ops.hosts 为空（零行为变化）
        assert!(Config::default().ops.hosts.is_empty());
    }

    #[test]
    fn test_config_save_and_load() {
        let tmp_dir = std::env::temp_dir().join("marguerite_test_config");
        let config_path = tmp_dir.join("config.yaml");

        let config = Config::default();
        config.save_to(&config_path).unwrap();

        assert!(config_path.exists());

        let loaded: Config = {
            let content = fs::read_to_string(&config_path).unwrap();
            serde_yaml::from_str(&content).unwrap()
        };
        assert_eq!(loaded.model.provider, "deepseek");

        // 清理
        let _ = fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn test_config_paths() {
        // config_dir 语义：生产时指向 ~/.marguerite；单测被 methods::tests 覆盖后
        // 指向临时目录（不再以 .marguerite 结尾）。这里断言「路径一致」即可；
        // 不强制后缀（避免依赖并行测试顺序）。
        let dir = Config::config_dir();
        assert_eq!(Config::config_path().parent(), Some(dir.as_path()));
        let config = Config::default();
        assert!(config.log_dir().ends_with("logs"));
    }

    #[test]
    fn test_save_to_nested_dir() {
        let tmp_dir = std::env::temp_dir()
            .join("marguerite_test_nested")
            .join("a")
            .join("b");
        let config_path = tmp_dir.join("config.yaml");
        let config = Config::default();
        config.save_to(&config_path).unwrap();
        assert!(config_path.exists());
        let _ = fs::remove_dir_all(std::env::temp_dir().join("marguerite_test_nested"));
    }

    #[test]
    fn test_mcp_and_memory_defaults() {
        let config = Config::default();
        assert!(config.mcp.servers.is_empty());
        assert_eq!(config.memory.sensory_path, "memory/sensory");
        assert_eq!(config.skills.skills_dir, "skills");
        assert!(config.guard.syntax);
    }

    #[test]
    fn test_mcp_server_config_roundtrip() {
        let server = McpServerConfig {
            name: "srv".to_string(),
            command: "echo".to_string(),
            args: vec!["-x".to_string()],
            env: std::collections::HashMap::new(),
            url: None,
            enabled: true,
            dsn: Some("postgres://127.0.0.1/db".to_string()),
            secret_env: vec!["PG_PASSWORD".to_string()],
            bearer_token_env: None,
            bearer_token_ref: None,
        };
        let yaml = serde_yaml::to_string(&server).unwrap();
        let back: McpServerConfig = serde_yaml::from_str(&yaml).unwrap();
        assert_eq!(back.name, "srv");
        assert_eq!(back.args, vec!["-x".to_string()]);
        // DSN 必须持久化（密钥不回显是 RPC 层的事，不是丢数据的理由）。
        assert_eq!(back.dsn.as_deref(), Some("postgres://127.0.0.1/db"));
        assert_eq!(back.secret_env, vec!["PG_PASSWORD".to_string()]);
    }

    #[test]
    fn test_naming_privacy_persist_roundtrip() {
        // 纯 Rust 离线设置：naming/privacy 必须随其余配置一道序列化到 config.yaml，
        // 且离线（无网络/外部服务）可读写。
        let mut config = Config::default();
        config.naming.enabled = false;
        config.privacy.disable_network_observability = true;

        let yaml = serde_yaml::to_string(&config).unwrap();
        assert!(
            yaml.contains("naming:") && yaml.contains("privacy:"),
            "命名/隐私字段应写入 YAML"
        );

        let back: Config = serde_yaml::from_str(&yaml).unwrap();
        assert!(!back.naming.enabled);
        assert!(back.privacy.disable_network_observability);

        // 写盘读回（离线路径）
        let tmp = std::env::temp_dir().join(format!("mgt_cfg_{}.yaml", uuid::Uuid::new_v4()));
        config.save_to(&tmp).unwrap();
        let content = fs::read_to_string(&tmp).unwrap();
        let loaded: Config = serde_yaml::from_str(&content).unwrap();
        assert!(!loaded.naming.enabled);
        assert!(loaded.privacy.disable_network_observability);
        let _ = fs::remove_file(&tmp);
    }

    /// `gateway.origin_allowlist` 契约：缺省为空（零行为变化），
    /// YAML 显式配置后按序读回——WS Origin 白名单的配置覆盖入口。
    #[test]
    fn test_gateway_origin_allowlist_roundtrip() {
        let empty: Config = serde_yaml::from_str("model:\n  provider: deepseek\n").unwrap();
        assert!(
            empty.gateway.origin_allowlist.is_empty(),
            "未配置时白名单扩展项必须为空（默认白名单由网关内置）"
        );

        let yaml = "gateway:\n  origin_allowlist:\n    - https://console.internal.example\n    - http://127.0.0.1:9999\n";
        let loaded: Config = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(
            loaded.gateway.origin_allowlist,
            vec![
                "https://console.internal.example".to_string(),
                "http://127.0.0.1:9999".to_string()
            ]
        );
    }

    /// E3/K1 凭证护栏回归：内存中的 api_key（无论来自 env/.env/补丁注入）
    /// 在 save()/save_to() 序列化时**结构性**不落 YAML。
    #[test]
    fn test_save_never_persists_api_key() {
        let tmp_dir = std::env::temp_dir().join(format!("mgt_cfg_sec_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&tmp_dir).unwrap();
        let config_path = tmp_dir.join("config.yaml");

        let mut config = Config::default();
        config.model.api_key = "sk-secret-test-key-0123456789".to_string();
        config.save_to(&config_path).unwrap();

        let content = fs::read_to_string(&config_path).unwrap();
        assert!(
            !content.contains("sk-secret-test-key"),
            "密钥明文不得出现在 config.yaml"
        );
        assert!(
            !content.contains("api_key"),
            "YAML 序列化产物不应包含 api_key 字段（skip_serializing）"
        );

        // 读回后 api_key 为空（由 env/.env 注入，不由 YAML 提供）
        let loaded: Config = serde_yaml::from_str(&content).unwrap();
        assert!(loaded.model.api_key.is_empty());
        assert_eq!(loaded.model.provider, "deepseek");

        let _ = fs::remove_dir_all(&tmp_dir);
    }

    /// write_env_key：写入 / 替换 MARGUERITE_API_KEY 且保留 .env 其他行
    #[test]
    fn test_write_env_key_replaces_and_preserves() {
        let tmp_dir = std::env::temp_dir().join(format!("mgt_env_sec_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&tmp_dir).unwrap();
        let env_path = tmp_dir.join(".env");
        fs::write(&env_path, "# 注释\nMARGUERITE_MODEL=deepseek-v4-flash\n").unwrap();

        Config::write_env_key_to(&env_path, "sk-new-key-abc");

        let content = fs::read_to_string(&env_path).unwrap();
        assert!(
            content.contains("MARGUERITE_API_KEY=sk-new-key-abc"),
            "{content}"
        );
        assert!(
            content.contains("MARGUERITE_MODEL=deepseek-v4-flash"),
            "其他键必须保留"
        );
        assert!(content.contains("# 注释"), "注释必须保留");

        // 二次写入 → 替换而非追加
        Config::write_env_key_to(&env_path, "sk-new-key-def");
        let content = fs::read_to_string(&env_path).unwrap();
        assert!(content.contains("MARGUERITE_API_KEY=sk-new-key-def"));
        assert_eq!(content.matches("MARGUERITE_API_KEY=").count(), 1);

        let _ = fs::remove_dir_all(&tmp_dir);
    }

    /// remove_env_key：真正删掉密钥行并保留其余内容。
    ///
    /// 这是「移除主档案」能生效的唯一途径：`save()` 结构性不落钥，所以只清内存
    /// 再保存是无效动作——`apply_env_overrides` 下次会从 `.env` 原样读回来。
    #[test]
    fn test_remove_env_key_deletes_only_the_key() {
        let tmp_dir = std::env::temp_dir().join(format!("mgt_env_rm_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&tmp_dir).unwrap();
        let env_path = tmp_dir.join(".env");
        fs::write(
            &env_path,
            "# 注释\nMARGUERITE_API_KEY=sk-to-be-removed\nMARGUERITE_MODEL=deepseek-v4-flash\n",
        )
        .unwrap();

        assert!(
            Config::remove_env_key_from(&env_path),
            "首次移除应如实返回 true"
        );
        let content = fs::read_to_string(&env_path).unwrap();
        assert!(
            !content.contains("MARGUERITE_API_KEY"),
            "密钥行必须删除: {content}"
        );
        assert!(
            content.contains("MARGUERITE_MODEL=deepseek-v4-flash"),
            "其他键必须保留: {content}"
        );
        assert!(content.contains("# 注释"), "注释必须保留: {content}");

        // 二次移除：本就没有该键 → 如实返回 false（不谎称删过）
        assert!(
            !Config::remove_env_key_from(&env_path),
            "无该键时应返回 false，而不是假报成功"
        );

        // 文件不存在同样如实返回 false，不写坏文件
        let missing = tmp_dir.join("nope.env");
        assert!(!Config::remove_env_key_from(&missing));
        assert!(!missing.exists(), "不得凭空创建 .env");

        let _ = fs::remove_dir_all(&tmp_dir);
    }

    /// 空密钥写入仍是 no-op（移除必须走 remove_env_key，不能靠写空串绕过）。
    #[test]
    fn test_write_env_key_keeps_empty_key_a_noop() {
        let tmp_dir = std::env::temp_dir().join(format!("mgt_env_noop_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&tmp_dir).unwrap();
        let env_path = tmp_dir.join(".env");
        fs::write(&env_path, "MARGUERITE_API_KEY=sk-keep-me\n").unwrap();

        assert!(Config::write_env_key_to(&env_path, "").is_none());
        let content = fs::read_to_string(&env_path).unwrap();
        assert!(
            content.contains("MARGUERITE_API_KEY=sk-keep-me"),
            "{content}"
        );

        let _ = fs::remove_dir_all(&tmp_dir);
    }

    /// 第一优先级回归：**未声明键不得在保存时被物理删除**。
    ///
    /// 缺陷背景：`Config` 20 个字段全有 `#[serde(default)]`，但未知键没有兜底，
    /// 而 `save_to` 用 `serde_yaml::to_string(self)` 全量覆盖写 —— 用户手写的
    /// `ui:` / `audio:` 等段每次 Rust 保存都被抹掉，接口却回 `ok:true`。
    /// `#[serde(flatten)]` 必须把它们平铺回**顶层**（不是嵌套成 `extra:`）。
    #[test]
    fn unknown_config_keys_survive_roundtrip() {
        let raw = r#"
model:
  provider: openai
ui:
  theme: dark
audio:
  tts:
    enabled: true
"#;
        let cfg: Config = serde_yaml::from_str(raw).expect("含未知键的 YAML 必须能解析");
        // 已知字段照常落位，且不被吞进 extra
        assert_eq!(cfg.model.provider, "openai");
        assert!(cfg.extra.contains_key("ui"), "未知键 ui 应进入 extra");
        assert!(cfg.extra.contains_key("audio"), "未知键 audio 应进入 extra");
        assert!(
            !cfg.extra.contains_key("model"),
            "已知字段绝不能被抓进 extra: {:?}",
            cfg.extra.keys().collect::<Vec<_>>()
        );

        let written = serde_yaml::to_string(&cfg).expect("配置序列化必须成功");
        // 平铺：顶层直接出现 ui/audio，而不是 extra: 子键
        assert!(
            !written.contains("extra:"),
            "flatten 必须平铺到父对象，不能落成 extra 子键:\n{written}"
        );
        let reparsed: Config = serde_yaml::from_str(&written).expect("回写结果必须可再解析");
        let ui = reparsed.extra.get("ui").expect("ui 键必须保留");
        assert_eq!(
            ui.get("theme").and_then(|v| v.as_str()),
            Some("dark"),
            "ui.theme 原值被改写: {ui:?}"
        );
        let tts_enabled = reparsed
            .extra
            .get("audio")
            .and_then(|v| v.get("tts"))
            .and_then(|v| v.get("enabled"))
            .and_then(|v| v.as_bool());
        assert_eq!(tts_enabled, Some(true), "audio.tts.enabled 原值被改写");

        // 再写一次仍稳定（幂等，不因二次读改写而丢键）
        let again = serde_yaml::to_string(&reparsed).unwrap();
        assert!(again.contains("theme: dark"), "{again}");
        assert!(again.contains("enabled: true"), "{again}");
    }

    /// 老 YAML 只有 `squilla_router.enabled`（无 `self_learning` 子表）必须能读；
    /// 新旧键共存时互不覆盖（两条独立轴）。
    #[test]
    fn squilla_router_legacy_and_new_keys_coexist() {
        let legacy: Config =
            serde_yaml::from_str("squilla_router:\n  enabled: true\n").expect("老配置必须可读");
        assert!(legacy.squilla_router.enabled);
        assert!(
            !legacy.squilla_router.self_learning.enabled,
            "缺 self_learning 子表时默认关闭，不得被顶层 enabled 覆盖"
        );
        assert_eq!(legacy.squilla_router.visual_mode, "");

        let mixed: Config = serde_yaml::from_str(
            "squilla_router:\n  enabled: true\n  visual_mode: graph\n  self_learning:\n    enabled: false\n",
        )
        .expect("新旧键共存必须可读");
        assert!(mixed.squilla_router.enabled, "顶层 enabled 不得被子表覆盖");
        assert!(
            !mixed.squilla_router.self_learning.enabled,
            "子表 enabled 不得被顶层覆盖"
        );
        assert_eq!(mixed.squilla_router.visual_mode, "graph");

        // 反向：顶层 false + 子表 true，两值都必须原样保留
        let flipped: Config = serde_yaml::from_str(
            "squilla_router:\n  enabled: false\n  self_learning:\n    enabled: true\n",
        )
        .unwrap();
        assert!(!flipped.squilla_router.enabled);
        assert!(flipped.squilla_router.self_learning.enabled);

        let written = serde_yaml::to_string(&flipped).unwrap();
        let reparsed: Config = serde_yaml::from_str(&written).unwrap();
        assert!(!reparsed.squilla_router.enabled);
        assert!(reparsed.squilla_router.self_learning.enabled);
    }
}
