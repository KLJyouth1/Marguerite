//! 主流终端工作台插件 融合层：声明式插件清单 + 清单→原生 Plugin 桥接 + Hook 运行时
//!
//! 融合策略（守 D3 不搬运）：
//! - 不重复造轮子，复用既有 `plugins::Plugin` trait 与 `PluginRegistry`（外部参考 派生）。
//! - 新增 **声明式清单** `PluginManifest`：以数据描述一个插件（hooks / slash_commands /
//!   skills / subagents），免去为每个插件写整块 trait 实现样板。
//! - `ManifestPlugin`：把一份 `PluginManifest` 桥接成既有 `Plugin`，从而能直接 `register`
//!   进 `PluginRegistry`，与原生编译期插件共存。
//! - `HookRegistry`：对齐 Claude Code 的 PreToolUse / PostToolUse / Notification 钩子，
//!   钩子执行复用既有 L1/L2/L3 护栏概念（命令守卫 / 执行沙箱 / 操作护栏），不内联 agent 逻辑。
//!
//! 设计边界：清单式插件的「执行」由 `capabilities()` 中声明的动作名路由到既有
//! `Plugin::execute`；slash/subagent 声明仅作可观测登记（由上层调度消费），
//! 此处保持接口完整、不越权实现整段 SDK。

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use anyhow::Result;
use serde::{Deserialize, Deserializer, Serialize};

use super::{Plugin, PluginContext, PluginMeta, PluginRegistry};

/// Claude Code 风格钩子事件（对齐 SDK 的 PreToolUse / PostToolUse / Notification / Stop）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HookEvent {
    /// 工具调用前（可用于拦截/改写参数，复用 L1 命令守卫）
    PreToolUse,
    /// 工具调用后（可用于审计/改写结果，复用 L2/L3 审计）
    PostToolUse,
    /// 通知事件（复用 events 目录语义）
    Notification,
    /// agent 停止前（终检，复用 L3 操作护栏）
    Stop,
    /// 自演化触发（由 `automation/cron.rs` 的周期任务驱动，跑评测→变异闭环）
    SelfEvolve,
}

impl HookEvent {
    pub fn as_str(&self) -> &'static str {
        match self {
            HookEvent::PreToolUse => "PreToolUse",
            HookEvent::PostToolUse => "PostToolUse",
            HookEvent::Notification => "Notification",
            HookEvent::Stop => "Stop",
            HookEvent::SelfEvolve => "SelfEvolve",
        }
    }

    pub fn parse(s: &str) -> Option<HookEvent> {
        match s {
            "PreToolUse" | "pre_tool_use" | "PreTool" => Some(HookEvent::PreToolUse),
            "PostToolUse" | "post_tool_use" | "PostTool" => Some(HookEvent::PostToolUse),
            "Notification" | "notification" => Some(HookEvent::Notification),
            "Stop" | "stop" => Some(HookEvent::Stop),
            "SelfEvolve" | "self_evolve" | "SelfEvolving" => Some(HookEvent::SelfEvolve),
            _ => None,
        }
    }
}

/// 单条钩子声明（声明式，执行语义由 `HookRegistry` 落地）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HookSpec {
    /// 监听的事件
    pub event: String,
    /// 钩子脚本/处理器标识（路由键）
    pub handler: String,
    /// 附加参数（透传给 handler）
    #[serde(default)]
    pub params: HashMap<String, String>,
}

/// 斜杠命令声明（登记可观测，由上层 REPL/SDK 消费）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlashCommand {
    pub name: String,
    pub description: String,
    #[serde(default)]
    pub arguments: Vec<String>,
}

/// 子代理声明（Claude Code SDK 概念；登记可观测，由编排器消费）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubagentSpec {
    pub name: String,
    pub description: String,
    #[serde(default)]
    pub tools: Vec<String>,
    /// 模型偏好（如 "inherit" / "sonnet" / "opus"），仅登记
    #[serde(default)]
    pub model: Option<String>,
}

/// 技能条目引用（复用既有 `skills::Skill` 体系，此处仅登记引用）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillRef {
    pub name: String,
    #[serde(default)]
    pub from: Option<String>,
}

/// 插件激活方式（P0 S3）。
///
/// 缺省 `Restart`（保守）：未声明 `entry` 的清单**不会**被假装成可热加载。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Activation {
    /// 需重启进程方可生效（缺省）
    #[default]
    Restart,
    /// 运行期热加载（要求同时声明 `entry`，见 `manifest.hot_without_entry`）
    Hot,
}

/// 插件权限声明（P0 S3 最小可用集：fs / net / exec / event / slot）。
///
/// 序列化形态为内部标签：`{"kind":"exec","allow":["git"]}`。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Permission {
    /// 文件系统访问
    Fs {
        /// 允许的路径范围（**不做 glob 解释**，仅登记）
        #[serde(default)]
        scope: Vec<String>,
        /// 是否允许写
        #[serde(default)]
        write: bool,
    },
    /// 网络访问
    Net {
        /// 允许的目标主机
        #[serde(default)]
        allow_hosts: Vec<String>,
    },
    /// 外部命令执行
    Exec {
        /// 允许的命令白名单
        #[serde(default)]
        allow: Vec<String>,
    },
    /// 事件总线收发
    Event {
        /// 允许发布的事件模式
        #[serde(default)]
        publish: Vec<String>,
        /// 允许订阅的事件模式
        #[serde(default)]
        subscribe: Vec<String>,
    },
    /// 槽位注册
    Slot {
        /// 允许注册的槽位名
        #[serde(default)]
        register: Vec<String>,
        /// 是否可影响槽位顺序
        #[serde(default)]
        order: bool,
    },
}

/// 清单自洽性诊断（P0 S3）。
///
/// **本模块自有**类型：刻意不与 `plugins::patch::PatchDiagnostic` 统一 —— S2 的
/// patch 诊断已过全量门禁，提前统一会引入无关回归。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestDiagnostic {
    /// 机器可读诊断码，如 `manifest.hot_without_entry`
    pub code: &'static str,
    /// 产生该诊断的清单 `name`
    pub manifest: String,
    /// 人类可读说明
    pub message: String,
}

impl ManifestDiagnostic {
    fn new(code: &'static str, manifest: &str, message: String) -> Self {
        Self {
            code,
            manifest: manifest.to_string(),
            message,
        }
    }
}

/// 插件接口类型：**直接映射 `marguerite.harness/v1` 的 `kind`**，不另造第二套枚举。
///
/// 规范与离线校验器（`scripts/validate_plugin_manifest.py` 的 `KINDS`）只承认这八种；
/// 本枚举是它们在声明式清单里的唯一代码侧落点，`as_v1_kind` 与规范字面量逐字一致。
///
/// 取值解析**不做大小写/别名宽容**：同一份清单在校验器与代码侧必须得到同一结论。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginInterface {
    /// `kind=tool`：提供工具契约
    Tool,
    /// `kind=skill`：提供技能契约
    Skill,
    /// `kind=provider`：提供模型 provider
    Provider,
    /// `kind=sandbox`：提供沙箱后端
    Sandbox,
    /// `kind=memory`：提供记忆层后端
    Memory,
    /// `kind=ui`：提供 A2UI 界面
    Ui,
    /// `kind=interceptor`：提供工具调用拦截器
    Interceptor,
    /// `kind=metering`：上报用量计量
    Metering,
}

impl PluginInterface {
    /// 全部合法 v1 `kind` 字面量（顺序固定，供诊断信息与校验复用）。
    pub const V1_KINDS: [&'static str; 8] = [
        "tool",
        "skill",
        "provider",
        "sandbox",
        "memory",
        "ui",
        "interceptor",
        "metering",
    ];

    /// 映射为 `marguerite.harness/v1` 的 `kind` 字面量。
    pub fn as_v1_kind(self) -> &'static str {
        match self {
            Self::Tool => "tool",
            Self::Skill => "skill",
            Self::Provider => "provider",
            Self::Sandbox => "sandbox",
            Self::Memory => "memory",
            Self::Ui => "ui",
            Self::Interceptor => "interceptor",
            Self::Metering => "metering",
        }
    }

    /// 从 v1 `kind` 字面量解析；未知值返回 `None`（由调用方逐项上报，不静默兜底）。
    pub fn parse_v1_kind(kind: &str) -> Option<Self> {
        match kind {
            "tool" => Some(Self::Tool),
            "skill" => Some(Self::Skill),
            "provider" => Some(Self::Provider),
            "sandbox" => Some(Self::Sandbox),
            "memory" => Some(Self::Memory),
            "ui" => Some(Self::Ui),
            "interceptor" => Some(Self::Interceptor),
            "metering" => Some(Self::Metering),
            _ => None,
        }
    }
}

/// 插件展示元数据（对齐 Codex `plugin.json` 的 `interface` 对象，取**有消费方**的子集）。
///
/// Codex 那份是 16 个键；这里只收 8 个，理由逐条写在各字段上。原则是
/// 「加了没人读的字段 = 让清单作者以为它有用」，所以宁可少收，等 UI 真要用时再加。
///
/// 全部字段 `Option` + `#[serde(default)]`：既有 19 份清单不写这段，必须照旧加载。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginPresentation {
    /// 展示名（缺省回落 `name`）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    /// 一句话简介（列表卡片用；缺省回落 `description`）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub short_description: Option<String>,
    /// 长简介（详情页用）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub long_description: Option<String>,
    /// 开发者名（与 `author` 区分：`author` 是维护者，这里是**展示用**归属）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub developer_name: Option<String>,
    /// 分类（自由文本，不设枚举：Codex 的 `category` 本身也没有封闭取值）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    /// 品牌色（`#RRGGBB`）。渲染层直接用，不在此校验格式。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brand_color: Option<String>,
    /// 暗色品牌色。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brand_color_dark: Option<String>,
    /// Logo 路径（相对 manifest 所在目录，与 `entry` 同基准）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub logo: Option<String>,
}

impl PluginPresentation {
    /// 展示名：`display_name` 优先，回落清单 `name`。
    #[must_use]
    pub fn title<'a>(&'a self, fallback: &'a str) -> &'a str {
        self.display_name.as_deref().unwrap_or(fallback)
    }

    /// 列表简介：`short_description` 优先，回落 `long_description`，再回落清单 `description`。
    #[must_use]
    pub fn summary<'a>(&'a self, fallback: &'a str) -> &'a str {
        self.short_description
            .as_deref()
            .or(self.long_description.as_deref())
            .unwrap_or(fallback)
    }
}

/// 单份清单的字段级问题：**带文件与项名**，供逐份上报。
///
/// 设计取舍：`load_dir` 的「任一份坏即整体 `Err`」是既有契约（`plugin_status` 有门禁
/// 依赖），本类型服务于「坏文件可见、其余照常装载」的路径，二者不互相顶替。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestIssue {
    /// 出问题的清单文件路径（`from_json_reported` 由调用方传入；无文件时为 `""`）
    pub file: String,
    /// 出问题的项名，如 `interface` / `author` / `author.name` / `$`（根）
    pub item: String,
    /// 机器可读码，如 `manifest.interface_unknown`
    pub code: &'static str,
    /// 人类可读说明（含实际非法值与合法取值）
    pub message: String,
}

impl ManifestIssue {
    /// 构造一条字段级问题（供逐份装载器与上层装配路径复用）。
    pub fn new(file: &str, item: &str, code: &'static str, message: impl Into<String>) -> Self {
        Self {
            file: file.to_string(),
            item: item.to_string(),
            code,
            message: message.into(),
        }
    }
}

/// 逐份装载结果：成功清单 + 字段级问题（**不整批失败**）。
#[derive(Debug, Default)]
pub struct ManifestLoadReport {
    /// 解析成功的清单（按 `name` 稳定排序）
    pub manifests: Vec<PluginManifest>,
    /// 被拒绝或降级的问题，逐份逐项
    pub issues: Vec<ManifestIssue>,
}

impl ManifestLoadReport {
    /// 是否零问题。
    pub fn is_clean(&self) -> bool {
        self.issues.is_empty()
    }
}

/// `author` 兼容反序列化：接受 v1 的字符串，也接受 `{"name": "..."}` 形态。
///
/// 只归一化**形状**（对象形态只取 `name`，其余键忽略，与 v1 的字符串语义对齐），
/// 不在此判空：空串/类型错的逐项上报由 [`PluginManifest::from_json_reported`] 负责
/// —— 只有那里知道文件名与项名。序列化输出仍是字符串或 `null`，既有消费方
/// （`PluginMeta.author`、`market.rs`）无需改动。
fn de_author<'de, D>(deserializer: D) -> std::result::Result<Option<String>, D::Error>
where
    D: Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum RawAuthor {
        Name(String),
        Object { name: String },
    }
    match Option::<RawAuthor>::deserialize(deserializer)? {
        None => Ok(None),
        Some(RawAuthor::Name(name)) => Ok(Some(name)),
        Some(RawAuthor::Object { name }) => Ok(Some(name)),
    }
}

/// JSON 值的类型名（诊断信息用）。
fn json_type_name(value: &serde_json::Value) -> &'static str {
    match value {
        serde_json::Value::Null => "null",
        serde_json::Value::Bool(_) => "boolean",
        serde_json::Value::Number(_) => "number",
        serde_json::Value::String(_) => "string",
        serde_json::Value::Array(_) => "array",
        serde_json::Value::Object(_) => "object",
    }
}

/// 合法 `interface` 取值提示（与 v1 `KINDS` 同源）。
fn kinds_hint() -> String {
    PluginInterface::V1_KINDS.join(" / ")
}

/// 把字段级问题拼成单行错误（`from_json` 的 `Err` 文本，含项名）。
fn format_issues(issues: &[ManifestIssue]) -> String {
    issues
        .iter()
        .map(|i| format!("[{}] 项 `{}`: {}", i.code, i.item, i.message))
        .collect::<Vec<_>>()
        .join("；")
}

/// 声明式插件清单（主流终端工作台插件 融合核心数据结构）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginManifest {
    pub name: String,
    pub version: String,
    pub description: String,
    /// 作者（v1 语义为**非空字符串**）。
    ///
    /// 反序列化兼容两种上游形态：`"name"` 与 `{"name": "name", ...}`（只取 `name`）；
    /// 序列化输出仍是字符串或 `null`，既有消费方（`PluginMeta.author`）不受影响。
    #[serde(default, deserialize_with = "de_author")]
    pub author: Option<String>,
    /// 插件接口类型：映射 `marguerite.harness/v1` 的 `kind`（不另造语义）。
    ///
    /// - 缺省 `None` = 未声明；既有 19 份清单一律如此，必须照旧可加载（向后兼容）。
    /// - 只接受 v1 的八种 `kind` 字面量；未知值/类型错/空串由
    ///   [`PluginManifest::from_json_reported`] / [`PluginManifest::load_dir_reporting`]
    ///   逐文件逐项上报（`manifest.interface_*`），不静默忽略、不整批失败。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interface: Option<PluginInterface>,
    /// 展示元数据（P1-2，对齐 Codex `plugin.json` 的 `interface` 对象）。
    ///
    /// **为什么不复用 `interface` 字段名**：本仓 `interface` 已被 v1 的 `kind`
    /// 枚举占用（8 种 `tool|skill|provider|sandbox|memory|ui|interceptor|metering`），
    /// 语义是「这个插件**是什么**」；Codex 的同名字段是一个展示对象
    /// （`displayName` / `logo` / `brandColor` / `screenshots` …），语义是
    /// 「这个插件**长什么样**」。两者放进同一字段会立刻冲突：既有清单里的
    /// `interface: "tool"` 会变成非法值。故另起 `presentation`，只增不改。
    ///
    /// 缺省 `None` = 未声明展示信息，UI 回落到 `name` / `description`（向后兼容）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub presentation: Option<PluginPresentation>,
    /// 声明的能力（供 `PluginRegistry` 路由；缺省时由 hooks/skills 推导）
    #[serde(default)]
    pub capabilities: Vec<String>,
    /// 钩子声明
    #[serde(default)]
    pub hooks: Vec<HookSpec>,
    /// 斜杠命令声明
    #[serde(default)]
    pub slash_commands: Vec<SlashCommand>,
    /// 子代理声明
    #[serde(default)]
    pub subagents: Vec<SubagentSpec>,
    /// 技能引用
    #[serde(default)]
    pub skills: Vec<SkillRef>,
    /// 分层 bundle 依赖（按 `topo_order` 有序加载），声明本插件依赖的其它插件名。
    #[serde(default)]
    pub dependencies: Vec<String>,
    /// 本插件声明会订阅或发布的事件路由键名（DSH 二创扩展）。
    ///
    /// 与 `EventBus` 主题模式一致，可用通配（`*` / `**`）；仅用于文档 / 对账 / 订阅自动注册。
    ///
    /// 例：`["vision.recognized", "slash.**", "agent.*", "usage.daily"]`
    #[serde(default)]
    pub events: Vec<String>,
    /// 能力级模型路由：能力名 → 模型偏好（如 "opus"/"sonnet"/"inherit"），
    /// 供 `agent::multi_strategy` 的 fleet 路由消费（每能力指定目标模型）。
    #[serde(default)]
    pub capability_models: HashMap<String, String>,

    // ── P0 S3 新增字段：全部 `#[serde(default)]`，16 份既有 JSON 必须仍能解析 ──
    /// 原生入口：**相对 manifest 所在目录**的路径；`None` = 纯声明式（无原生实现）。
    #[serde(default)]
    pub entry: Option<String>,
    /// 激活方式；缺省 `Restart`（保守，不假装能热加载）。
    #[serde(default)]
    pub activation: Activation,
    /// 卸载入口：相对 manifest 所在目录的路径。
    #[serde(default)]
    pub dispose: Option<String>,
    /// 声明的权限（最小可用集）。
    #[serde(default)]
    pub permissions: Vec<Permission>,

    // ── 动态加载（2026-10-24）：MCP 子进程后端 ──
    /// MCP 子进程启动声明。`Some` 时该插件可经 `plugins.mcp.start` 真启动，
    /// 并把其工具暴露给调用方；`None` = 纯声明式（不假装可执行）。
    ///
    /// 为什么不是 `entry`：`entry` 是 DLL/WASM 入口语义（同步 `DynamicLoad`）；
    /// MCP 是**长驻子进程 + 行分隔 JSON-RPC**，需要独立生命周期与超时，
    /// 硬塞进同一字段会让"原生入口"含义模糊。
    #[serde(default)]
    pub mcp: Option<crate::plugins::mcp_launch::McpLaunchSpec>,
}

impl PluginManifest {
    /// 从 JSON 字符串严格解析（单份清单；失败时错误信息含**项名**）。
    ///
    /// 内部走 [`PluginManifest::from_json_reported`]，因此 `interface` / `author` 的
    /// 非法值报的是项名（如 `项 interface`），而不是无字段信息的 serde 原文。
    pub fn from_json(s: &str) -> Result<Self> {
        let (manifest, issues) = Self::from_json_reported("", s);
        match manifest {
            Some(m) => Ok(m),
            None if issues.is_empty() => Err(anyhow::anyhow!("清单解析失败（无诊断）")),
            None => Err(anyhow::anyhow!("{}", format_issues(&issues))),
        }
    }

    /// 逐项解析 + 字段级问题上报：**不 panic、不整批失败**。
    ///
    /// 返回 `(None, issues)` 表示该文件被拒绝（非法值不静默忽略）；
    /// `file` 只填入 issue 的溯源字段，供上层原样展示「哪份文件哪一项」。
    pub fn from_json_reported(file: &str, text: &str) -> (Option<Self>, Vec<ManifestIssue>) {
        let mut issues: Vec<ManifestIssue> = Vec::new();

        let value: serde_json::Value = match serde_json::from_str(text) {
            Ok(v) => v,
            Err(e) => {
                issues.push(ManifestIssue::new(
                    file,
                    "$",
                    "manifest.invalid_json",
                    format!("JSON 非法：{e}"),
                ));
                return (None, issues);
            }
        };
        let Some(obj) = value.as_object() else {
            issues.push(ManifestIssue::new(
                file,
                "$",
                "manifest.root_type",
                format!("顶层必须是 JSON object，实际是 {}", json_type_name(&value)),
            ));
            return (None, issues);
        };

        // interface：只认 v1 的八种 kind；空串/类型错/未知枚举逐项上报。
        match obj.get("interface") {
            None | Some(serde_json::Value::Null) => {}
            Some(serde_json::Value::String(raw)) => {
                if raw.is_empty() {
                    issues.push(ManifestIssue::new(
                        file,
                        "interface",
                        "manifest.interface_empty",
                        format!("`interface` 不得为空串；合法值：{}", kinds_hint()),
                    ));
                } else if PluginInterface::parse_v1_kind(raw).is_none() {
                    issues.push(ManifestIssue::new(
                        file,
                        "interface",
                        "manifest.interface_unknown",
                        format!(
                            "`interface` = {raw:?} 不是 marguerite.harness/v1 的 kind；合法值：{}",
                            kinds_hint()
                        ),
                    ));
                }
            }
            Some(other) => {
                issues.push(ManifestIssue::new(
                    file,
                    "interface",
                    "manifest.interface_type",
                    format!(
                        "`interface` 必须是字符串 kind，实际是 {}（{other}）",
                        json_type_name(other)
                    ),
                ));
            }
        }

        // author：v1 语义为非空字符串；兼容 `{"name": ...}` 形状，但 name 必须非空。
        match obj.get("author") {
            None | Some(serde_json::Value::Null) => {}
            Some(serde_json::Value::String(raw)) => {
                if raw.trim().is_empty() {
                    issues.push(ManifestIssue::new(
                        file,
                        "author",
                        "manifest.author_empty",
                        "`author` 不得为空串或纯空白（v1 要求非空作者/组织名）",
                    ));
                }
            }
            Some(serde_json::Value::Object(map)) => match map.get("name") {
                Some(serde_json::Value::String(name)) => {
                    if name.trim().is_empty() {
                        issues.push(ManifestIssue::new(
                            file,
                            "author.name",
                            "manifest.author_empty",
                            "`author.name` 不得为空串或纯空白（对象形态只取 name）",
                        ));
                    }
                }
                Some(other) => {
                    issues.push(ManifestIssue::new(
                        file,
                        "author.name",
                        "manifest.author_type",
                        format!(
                            "`author.name` 必须是字符串，实际是 {}（{other}）",
                            json_type_name(other)
                        ),
                    ));
                }
                None => {
                    issues.push(ManifestIssue::new(
                        file,
                        "author.name",
                        "manifest.author_type",
                        format!("对象形态的 `author` 必须含非空字符串 `name`：{map:?}"),
                    ));
                }
            },
            Some(other) => {
                issues.push(ManifestIssue::new(
                    file,
                    "author",
                    "manifest.author_type",
                    format!(
                        "`author` 必须是字符串或 {{\"name\": \"...\"}}，实际是 {}（{other}）",
                        json_type_name(other)
                    ),
                ));
            }
        }

        if !issues.is_empty() {
            return (None, issues);
        }

        match serde_json::from_value::<Self>(value) {
            Ok(m) => (Some(m), issues),
            Err(e) => {
                issues.push(ManifestIssue::new(
                    file,
                    "$",
                    "manifest.invalid_field",
                    format!("清单字段非法：{e}"),
                ));
                (None, issues)
            }
        }
    }

    /// 读取映射后的 v1 `kind` 字面量（`interface` 未声明时为 `None`）。
    pub fn interface_kind(&self) -> Option<&'static str> {
        self.interface.map(PluginInterface::as_v1_kind)
    }

    /// 批量装载某目录下的全部 `*.plugin.json` 为 `PluginManifest`。
    ///
    /// 逐项失败一律响亮（读目录/读目录项/读文件/解析任一失败 → `anyhow::bail!` 带路径）。
    /// 与 `market::collect_plugin_items` 的「逐项 skipped」不同：此处装配需要**结构体**，
    /// 故任一条损坏即整体失败（boot 装配不应带半截清单跑）。
    pub fn load_dir(dir: &Path) -> Result<Vec<PluginManifest>> {
        let rd = std::fs::read_dir(dir)
            .map_err(|e| anyhow::anyhow!("读取插件清单目录失败 {}: {e}", dir.display()))?;
        let mut out: Vec<PluginManifest> = Vec::new();
        for entry in rd {
            let entry = entry
                .map_err(|e| anyhow::anyhow!("读取插件清单目录项失败（{}）: {e}", dir.display()))?;
            let path = entry.path();
            let is_manifest = path
                .file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.ends_with(".plugin.json"))
                .unwrap_or(false);
            if !is_manifest {
                continue;
            }
            let text = std::fs::read_to_string(&path)
                .map_err(|e| anyhow::anyhow!("读取插件清单文件失败 {}: {e}", path.display()))?;
            let m = Self::from_json(&text)
                .map_err(|e| anyhow::anyhow!("解析插件清单文件失败 {}: {e:?}", path.display()))?;
            out.push(m);
        }
        Ok(out)
    }

    /// 批量装载：**逐文件报告**，坏文件只影响自己（不整批失败）。
    ///
    /// 与 [`PluginManifest::load_dir`] 的分工：
    /// - `load_dir` 保持既有「任一份坏即整体 `Err`」契约（`gateway/plugin_status.rs`
    ///   有门禁依赖它），不在此改动；
    /// - 本函数供需要「坏清单可见、其余照常装载」的装配 / 诊断路径使用：读文件失败、
    ///   JSON 非法、`interface` / `author` 非法值都记为带文件与项名的 [`ManifestIssue`]，
    ///   其余清单继续装载。目录本身不可读仍返回 `Err`（无单文件可归因）。
    pub fn load_dir_reporting(dir: &Path) -> Result<ManifestLoadReport> {
        let rd = std::fs::read_dir(dir)
            .map_err(|e| anyhow::anyhow!("读取插件清单目录失败 {}: {e}", dir.display()))?;
        let mut report = ManifestLoadReport::default();
        for entry in rd {
            let entry = entry
                .map_err(|e| anyhow::anyhow!("读取插件清单目录项失败（{}）: {e}", dir.display()))?;
            let path = entry.path();
            let is_manifest = path
                .file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.ends_with(".plugin.json"))
                .unwrap_or(false);
            if !is_manifest {
                continue;
            }
            let file = path.display().to_string();
            let text = match std::fs::read_to_string(&path) {
                Ok(t) => t,
                Err(e) => {
                    report.issues.push(ManifestIssue::new(
                        &file,
                        "$",
                        "manifest.unreadable",
                        format!("读取失败：{e}"),
                    ));
                    continue;
                }
            };
            let (manifest, mut issues) = Self::from_json_reported(&file, &text);
            report.issues.append(&mut issues);
            if let Some(m) = manifest {
                report.manifests.push(m);
            }
        }
        // 稳定顺序，便于门禁读数与逐份对账。
        report.manifests.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(report)
    }

    /// 推导能力名集合（显式 capabilities + 各子结构自动登记键 + events 派生订阅能力）。
    fn derived_capabilities(&self) -> Vec<String> {
        let mut caps: Vec<String> = self.capabilities.clone();
        for h in &self.hooks {
            let key = format!("hook.{}", h.handler);
            if !caps.contains(&key) {
                caps.push(key);
            }
        }
        if !self.slash_commands.is_empty() {
            caps.push("slash.commands".to_string());
        }
        if !self.subagents.is_empty() {
            caps.push("subagent.spawn".to_string());
        }
        if !self.skills.is_empty() {
            caps.push("skill.invoke".to_string());
        }
        // DSH 二创扩展：每条事件订阅路由登记为 `event.<pattern>` 能力，
        // 以便 `PluginRegistry` 可按事件模式反向查询感兴趣的插件。
        for e in &self.events {
            let key = format!("event.{}", e);
            if !caps.contains(&key) {
                caps.push(key);
            }
        }
        caps
    }

    /// 取得能力级模型偏好（fleet 路由消费点）。
    ///
    /// 例：`capability_models = {"review.run": "opus"}` 时，
    /// `model_for_capability("review.run")` 返回 `Some("opus")`。
    pub fn model_for_capability(&self, capability: &str) -> Option<&str> {
        self.capability_models.get(capability).map(|s| s.as_str())
    }

    /// 取得分层 bundle 依赖列表（按 `topo_order` 有序加载）。
    pub fn dependencies(&self) -> &[String] {
        &self.dependencies
    }

    /// 取得本插件声明的事件路由键列表（DSH 二创扩展）。
    ///
    /// 与 `EventBus` 主题模式一致，可用通配；用于订阅自动注册与能力对账。
    pub fn events(&self) -> &[String] {
        &self.events
    }

    /// 是否**纯声明式**（P0 S3）：既无原生入口、也未声明任何权限。
    ///
    /// 当前 16 份 DSH 清单全部为 `true` —— 即「声明了但没实现」，须在 UI / doctor 可见。
    pub fn is_declarative_only(&self) -> bool {
        self.entry.is_none() && self.permissions.is_empty()
    }

    /// 清单「能力块」字段族：任一非空即视为清单**有实质内容**。
    ///
    /// 口径与门禁 `plugin_manifest_gate::manifests_are_self_consistent` 共用
    /// （`declares_content`），避免「门禁说空、validate 说不空」的分叉。
    ///
    /// 刻意**不**计入能力块，各有理由：
    /// - `entry` / `dispose` / `activation`：实现与生命周期，不是可路由的能力面；
    /// - `permissions`：约束而非内容（只有权限没有能力本就是无意义清单）；
    /// - `dependencies`：依赖关系，不对外暴露任何能力；
    /// - `capability_models`：给能力配模型偏好，离开 `capabilities` 无意义；
    /// - `author` / `interface` / `description` / `version`：元数据。
    pub const CONTENT_FIELDS: [&'static str; 7] = [
        "capabilities",
        "hooks",
        "slash_commands",
        "subagents",
        "skills",
        "events",
        "mcp",
    ];

    /// 清单是否实际承载了至少一个能力块（空壳判定的唯一口径）。
    ///
    /// `mcp` 必须计入：`echo-mcp` 这类插件的能力全部来自 MCP 子进程，
    /// 漏掉它会把「有 mcp 却没有 hooks/skills」的清单误判为空壳。
    pub fn declares_content(&self) -> bool {
        !self.capabilities.is_empty()
            || !self.hooks.is_empty()
            || !self.slash_commands.is_empty()
            || !self.subagents.is_empty()
            || !self.skills.is_empty()
            || !self.events.is_empty()
            || self.mcp.is_some()
    }

    /// 清单自洽性校验（P0 S3）：一次报全，不短路。
    ///
    /// 覆盖四类 code：
    /// ① `manifest.hot_without_entry`：`activation == Hot` 却无 `entry`（无从热加载）；
    /// ② `manifest.undeclared_side_effect`：`capabilities` 出现 `fs.`/`exec.`/`net.` 前缀，
    ///    但 `permissions` 为空；
    /// ③ `manifest.empty_shell`：`capabilities`/`hooks`/`slash_commands`/`subagents`/
    ///    `skills`/`events`/`mcp` 全空（空壳清单）；口径见 [`Self::CONTENT_FIELDS`]；
    /// ④ `manifest.exec_without_decl`：声明了 `Permission::Exec`，却无任何 `exec.` 前缀能力。
    pub fn validate(&self) -> Vec<ManifestDiagnostic> {
        let mut diags = Vec::new();

        // ① 声明热加载但无原生入口
        if self.activation == Activation::Hot && self.entry.is_none() {
            diags.push(ManifestDiagnostic::new(
                "manifest.hot_without_entry",
                &self.name,
                "activation=hot 但未声明 entry，热加载无从谈起".to_string(),
            ));
        }

        // ② 副作用能力未声明权限
        let side_effects: Vec<&str> = self
            .capabilities
            .iter()
            .map(String::as_str)
            .filter(|c| c.starts_with("fs.") || c.starts_with("exec.") || c.starts_with("net."))
            .collect();
        if self.permissions.is_empty() && !side_effects.is_empty() {
            diags.push(ManifestDiagnostic::new(
                "manifest.undeclared_side_effect",
                &self.name,
                format!("声明了副作用能力 {side_effects:?}，但 permissions 为空（未声明权限）"),
            ));
        }

        // ③ 空壳清单（唯一口径：`declares_content` / `CONTENT_FIELDS`）
        if !self.declares_content() {
            diags.push(ManifestDiagnostic::new(
                "manifest.empty_shell",
                &self.name,
                format!("{} 全空（空壳清单）", Self::CONTENT_FIELDS.join("/")),
            ));
        }

        // ④ 声明 exec 权限却无 exec. 能力
        let has_exec_perm = self
            .permissions
            .iter()
            .any(|p| matches!(p, Permission::Exec { .. }));
        let has_exec_cap = self.capabilities.iter().any(|c| c.starts_with("exec."));
        if has_exec_perm && !has_exec_cap {
            diags.push(ManifestDiagnostic::new(
                "manifest.exec_without_decl",
                &self.name,
                "声明了 exec 权限，但 capabilities 中无 exec. 前缀能力（权限与能力不对齐）"
                    .to_string(),
            ));
        }

        diags
    }
}

/// 把 `PluginManifest` 桥接为原生 `Plugin` 实现。
///
/// 这样一份声明式清单即可 `register` 进既有 `PluginRegistry`，与原生编译期插件共存。
pub struct ManifestPlugin {
    manifest: PluginManifest,
    /// 派生能力（构造时算好，确保 `capabilities()` 稳定）
    caps: Vec<String>,
}

impl ManifestPlugin {
    pub fn new(manifest: PluginManifest) -> Self {
        let caps = manifest.derived_capabilities();
        Self { manifest, caps }
    }

    /// 取得内部清单（供上层调度消费 hooks/slash/subagents/skills 登记）
    pub fn manifest(&self) -> &PluginManifest {
        &self.manifest
    }
}

impl Plugin for ManifestPlugin {
    fn meta(&self) -> PluginMeta {
        PluginMeta {
            name: self.manifest.name.clone(),
            version: self.manifest.version.clone(),
            description: self.manifest.description.clone(),
            author: self.manifest.author.clone(),
        }
    }

    fn capabilities(&self) -> Vec<String> {
        self.caps.clone()
    }

    fn execute(&self, capability: &str, input: &str, _ctx: &PluginContext) -> Result<String> {
        // 钩子能力路由：hook.<handler> 执行时复用 L1/L2/L3 护栏概念做声明式校验
        if let Some(handler) = capability.strip_prefix("hook.") {
            // 在既有护栏模型下，钩子执行 = 把输入经命令守卫/沙箱/操作护栏校验后回显决策
            // 此处接入真实守卫时由 security 模块落地；当前保持接口完整并给出可观测回包。
            if let Some(spec) = self.manifest.hooks.iter().find(|h| h.handler == handler) {
                let event = HookEvent::parse(&spec.event)
                    .map(|e| e.as_str())
                    .unwrap_or("unknown");
                return Ok(format!(
                    "hook[{}] event={} params={:?} -> allow (guard passthrough)",
                    handler, event, spec.params
                ));
            }
            return Err(anyhow::anyhow!("未知钩子 handler: {handler}"));
        }
        if capability == "slash.commands" {
            let names: Vec<&str> = self
                .manifest
                .slash_commands
                .iter()
                .map(|s| s.name.as_str())
                .collect();
            return Ok(format!("slash_commands: {:?}", names));
        }
        if capability == "subagent.spawn" {
            let names: Vec<&str> = self
                .manifest
                .subagents
                .iter()
                .map(|s| s.name.as_str())
                .collect();
            return Ok(format!("subagents: {:?}", names));
        }
        if capability == "skill.invoke" {
            let names: Vec<&str> = self
                .manifest
                .skills
                .iter()
                .map(|s| s.name.as_str())
                .collect();
            return Ok(format!("skills: {:?}", names));
        }
        // 显式声明的原生能力直接回显（由真实实现或测试覆盖）
        if self.manifest.capabilities.contains(&capability.to_string()) {
            return Ok(format!("capability[{}] -> {}", capability, input));
        }
        Err(anyhow::anyhow!(
            "插件 `{}` 未实现能力 `{}`",
            self.meta().name,
            capability
        ))
    }
}

/// 钩子运行时：按事件注册 handler，对齐 Claude Code 的钩子派发。
///
/// 钩子 handler 以 `Arc<dyn Fn(HookEvent, &str) -> Result<String>>` 注入，
/// 真实守卫逻辑（L1/L2/L3）由调用方提供；此处负责注册/派发/顺序执行。
pub struct HookRegistry {
    /// event → 有序 handler 列表
    handlers: HashMap<HookEvent, Vec<Arc<dyn HookHandler>>>,
}

/// 钩子处理器接口（注入式，真实护栏由 security 模块实现）
pub trait HookHandler: Send + Sync {
    /// 执行钩子，返回处置结果文本（如 "allow" / "deny: reason" / "modify: ..."）
    fn run(&self, event: HookEvent, payload: &str) -> Result<String>;
}

impl Default for HookRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl HookRegistry {
    pub fn new() -> Self {
        Self {
            handlers: HashMap::new(),
        }
    }

    /// 注册一个钩子处理器（同名事件可注册多个，按注册顺序执行）
    pub fn register(&mut self, event: HookEvent, handler: Arc<dyn HookHandler>) {
        self.handlers.entry(event).or_default().push(handler);
    }

    /// 派发某事件：顺序执行所有 handler，任一返回非 allow 即短路返回该结果。
    pub fn dispatch(&self, event: HookEvent, payload: &str) -> Vec<HookOutcome> {
        let mut outcomes = Vec::new();
        if let Some(list) = self.handlers.get(&event) {
            for h in list {
                match h.run(event, payload) {
                    Ok(decision) => {
                        let allow = decision.starts_with("allow");
                        outcomes.push(HookOutcome {
                            event,
                            decision,
                            allowed: allow,
                        });
                        if !allow {
                            break; // 短路：首个 deny/modify 即停
                        }
                    }
                    Err(e) => outcomes.push(HookOutcome {
                        event,
                        decision: format!("error: {e}"),
                        allowed: false,
                    }),
                }
            }
        }
        outcomes
    }

    /// 某事件是否注册了 handler
    pub fn has(&self, event: HookEvent) -> bool {
        self.handlers
            .get(&event)
            .map(|v| !v.is_empty())
            .unwrap_or(false)
    }
}

/// 单次钩子派发结果
#[derive(Debug, Clone)]
pub struct HookOutcome {
    pub event: HookEvent,
    pub decision: String,
    pub allowed: bool,
}

/// 便捷构造：把若干清单中的钩子声明 + 注入的真实 handler 装入 `HookRegistry`。
///
/// `resolver` 把 `HookSpec.handler` 解析为真实 handler；解析失败则跳过该钩子。
pub fn build_hook_registry<F>(manifests: &[PluginManifest], mut resolver: F) -> HookRegistry
where
    F: FnMut(&str) -> Option<Arc<dyn HookHandler>>,
{
    let mut reg = HookRegistry::new();
    for m in manifests {
        for spec in &m.hooks {
            if let Some(event) = HookEvent::parse(&spec.event) {
                if let Some(h) = resolver(&spec.handler) {
                    reg.register(event, h);
                }
            }
        }
    }
    reg
}

/// 把清单注册进既有 `PluginRegistry`（桥接为 `ManifestPlugin`）。
pub fn register_manifests(registry: &mut PluginRegistry, manifests: &[PluginManifest]) {
    for m in manifests {
        registry.register(Arc::new(ManifestPlugin::new(m.clone())));
    }
}

/// 按 `dependencies` 做拓扑有序加载（Kahn 算法）。
///
/// 插件 A 依赖 B 时，B 必排在 A 之前。存在环时返回 `Err`（环上的插件名），
/// 调用方应拒绝该 bundle；无依赖的插件保持入参相对顺序（稳定）。
pub fn topo_order(manifests: &[PluginManifest]) -> Result<Vec<PluginManifest>> {
    use std::collections::{HashMap, VecDeque};

    let mut indeg: HashMap<&str, usize> = HashMap::new();
    let mut adj: HashMap<&str, Vec<&str>> = HashMap::new();
    for m in manifests {
        indeg.entry(m.name.as_str()).or_insert(0);
        for d in &m.dependencies {
            *indeg.entry(m.name.as_str()).or_insert(0) += 1;
            adj.entry(d.as_str()).or_default().push(m.name.as_str());
        }
    }

    let mut q: VecDeque<&str> = indeg
        .iter()
        .filter(|(_, &d)| d == 0)
        .map(|(&n, _)| n)
        .collect();
    let mut name_to_manifest: HashMap<&str, &PluginManifest> =
        manifests.iter().map(|m| (m.name.as_str(), m)).collect();
    let mut out: Vec<PluginManifest> = Vec::with_capacity(manifests.len());
    let mut placed = 0usize;

    while let Some(n) = q.pop_front() {
        if let Some(m) = name_to_manifest.remove(n) {
            out.push(m.clone());
            placed += 1;
        }
        if let Some(succ) = adj.get(n) {
            for s in succ {
                if let Some(d) = indeg.get_mut(s) {
                    *d = d.saturating_sub(1);
                    if *d == 0 {
                        q.push_back(s);
                    }
                }
            }
        }
    }

    if placed != manifests.len() {
        // 未能放置的节点即环上（或依赖缺失）的插件
        let cycle: Vec<String> = indeg
            .iter()
            .filter(|(_, &d)| d > 0)
            .map(|(&n, _)| n.to_string())
            .collect();
        return Err(anyhow::anyhow!("插件依赖存在环或缺失: {:?}", cycle));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{
        "name": "code-review-bot",
        "version": "1.2.0",
        "description": "声明式代码审查插件",
        "author": "marguerite",
        "capabilities": ["review.run"],
        "hooks": [
            {"event": "PreToolUse", "handler": "guard_cmd", "params": {"scope": "shell"}},
            {"event": "PostToolUse", "handler": "audit_io", "params": {}}
        ],
        "slash_commands": [
            {"name": "/review", "description": "审查当前变更", "arguments": ["target"]}
        ],
        "subagents": [
            {"name": "reviewer", "description": "专职审查", "tools": ["read","grep"], "model": "inherit"}
        ],
        "skills": [
            {"name": "security-scan", "from": "builtin"}
        ]
    }"#;

    #[test]
    fn manifest_parses_all_sections() {
        let m = PluginManifest::from_json(SAMPLE).unwrap();
        assert_eq!(m.name, "code-review-bot");
        assert_eq!(m.hooks.len(), 2);
        assert_eq!(m.slash_commands.len(), 1);
        assert_eq!(m.subagents.len(), 1);
        assert_eq!(m.skills.len(), 1);
        assert_eq!(m.hooks[0].handler, "guard_cmd");
        assert_eq!(m.slash_commands[0].name, "/review");
        assert_eq!(m.subagents[0].tools, vec!["read", "grep"]);
    }

    #[test]
    fn manifest_derives_capabilities() {
        let m = PluginManifest::from_json(SAMPLE).unwrap();
        let caps = m.derived_capabilities();
        assert!(caps.contains(&"review.run".to_string()));
        assert!(caps.contains(&"hook.guard_cmd".to_string()));
        assert!(caps.contains(&"hook.audit_io".to_string()));
        assert!(caps.contains(&"slash.commands".to_string()));
        assert!(caps.contains(&"subagent.spawn".to_string()));
        assert!(caps.contains(&"skill.invoke".to_string()));
    }

    #[test]
    fn manifest_plugin_bridges_into_registry() {
        let m = PluginManifest::from_json(SAMPLE).unwrap();
        let mut reg = PluginRegistry::new();
        register_manifests(&mut reg, &[m]);
        assert_eq!(reg.len(), 1);

        let ctx = PluginContext::default();
        // 钩子能力路由
        let r = reg.invoke("hook.guard_cmd", "ls -la", &ctx).unwrap();
        assert!(r.contains("hook[guard_cmd]"), "got: {r}");
        assert!(r.contains("PreToolUse"));
        // 声明式子结构能力
        let r = reg.invoke("slash.commands", "", &ctx).unwrap();
        assert!(r.contains("/review"));
        let r = reg.invoke("subagent.spawn", "", &ctx).unwrap();
        assert!(r.contains("reviewer"));
        let r = reg.invoke("skill.invoke", "", &ctx).unwrap();
        assert!(r.contains("security-scan"));
        // 显式能力
        let r = reg.invoke("review.run", "diff", &ctx).unwrap();
        assert!(r.contains("diff"));
    }

    #[test]
    fn manifest_plugin_unknown_capability_errors() {
        let m = PluginManifest::from_json(SAMPLE).unwrap();
        let mut reg = PluginRegistry::new();
        register_manifests(&mut reg, &[m]);
        let ctx = PluginContext::default();
        assert!(reg.invoke("nonexistent", "x", &ctx).is_err());
    }

    // ---- HookRegistry 测试 ----

    struct AllowHandler;
    impl HookHandler for AllowHandler {
        fn run(&self, _event: HookEvent, _payload: &str) -> Result<String> {
            Ok("allow".to_string())
        }
    }

    struct DenyHandler;
    impl HookHandler for DenyHandler {
        fn run(&self, _event: HookEvent, _payload: &str) -> Result<String> {
            Ok("deny: blocked by policy".to_string())
        }
    }

    #[test]
    fn hook_registry_dispatches_in_order() {
        let mut reg = HookRegistry::new();
        reg.register(HookEvent::PreToolUse, Arc::new(AllowHandler));
        reg.register(HookEvent::PreToolUse, Arc::new(AllowHandler));
        let out = reg.dispatch(HookEvent::PreToolUse, "cmd");
        assert_eq!(out.len(), 2);
        assert!(out.iter().all(|o| o.allowed));
    }

    #[test]
    fn hook_registry_short_circuits_on_deny() {
        let mut reg = HookRegistry::new();
        reg.register(HookEvent::PreToolUse, Arc::new(AllowHandler));
        reg.register(HookEvent::PreToolUse, Arc::new(DenyHandler));
        reg.register(HookEvent::PreToolUse, Arc::new(AllowHandler)); // 不应被执行
        let out = reg.dispatch(HookEvent::PreToolUse, "rm -rf");
        assert_eq!(out.len(), 2);
        assert!(out[0].allowed);
        assert!(!out[1].allowed);
        assert!(out[1].decision.contains("deny"));
    }

    #[test]
    fn hook_registry_empty_event_has_no_outcomes() {
        let reg = HookRegistry::new();
        assert!(!reg.has(HookEvent::Stop));
        assert!(reg.dispatch(HookEvent::Stop, "x").is_empty());
    }

    #[test]
    fn build_hook_registry_from_manifests() {
        let m = PluginManifest::from_json(SAMPLE).unwrap();
        let reg = build_hook_registry(&[m], |handler| {
            if handler == "guard_cmd" {
                Some(Arc::new(AllowHandler) as Arc<dyn HookHandler>)
            } else {
                None // audit_io 未提供真实 handler，跳过
            }
        });
        assert!(reg.has(HookEvent::PreToolUse));
        assert!(!reg.has(HookEvent::PostToolUse)); // audit_io 被跳过
        let out = reg.dispatch(HookEvent::PreToolUse, "git status");
        assert_eq!(out.len(), 1);
        assert!(out[0].allowed);
    }

    #[test]
    fn hook_event_parse_roundtrip() {
        assert_eq!(HookEvent::parse("PreToolUse"), Some(HookEvent::PreToolUse));
        assert_eq!(
            HookEvent::parse("post_tool_use"),
            Some(HookEvent::PostToolUse)
        );
        assert_eq!(
            HookEvent::parse("notification"),
            Some(HookEvent::Notification)
        );
        assert_eq!(HookEvent::parse("Stop"), Some(HookEvent::Stop));
        assert_eq!(HookEvent::parse("self_evolve"), Some(HookEvent::SelfEvolve));
        assert_eq!(HookEvent::parse("bogus"), None);
        assert_eq!(HookEvent::PreToolUse.as_str(), "PreToolUse");
        assert_eq!(HookEvent::SelfEvolve.as_str(), "SelfEvolve");
    }

    #[test]
    fn manifest_capability_model_and_deps() {
        let json = r#"{
            "name": "b",
            "version": "0.1.0",
            "description": "dep demo",
            "dependencies": ["a"],
            "capability_models": {"review.run": "opus"}
        }"#;
        let m = PluginManifest::from_json(json).unwrap();
        assert_eq!(m.dependencies(), &["a".to_string()]);
        assert_eq!(m.model_for_capability("review.run"), Some("opus"));
        assert_eq!(m.model_for_capability("missing.cap"), None);
    }

    #[test]
    fn topo_order_respects_dependencies() {
        let a = PluginManifest::from_json(r#"{"name":"a","version":"0.1.0","description":"a"}"#)
            .unwrap();
        let b = PluginManifest::from_json(
            r#"{"name":"b","version":"0.1.0","description":"b","dependencies":["a"]}"#,
        )
        .unwrap();
        // 入参故意逆序（b 在 a 前），拓扑排序须把 a 提到 b 之前
        let ordered = topo_order(&[b.clone(), a.clone()]).unwrap();
        assert_eq!(ordered[0].name, "a");
        assert_eq!(ordered[1].name, "b");
    }

    #[test]
    fn topo_order_detects_cycle() {
        let a = PluginManifest::from_json(
            r#"{"name":"a","version":"0.1.0","description":"a","dependencies":["b"]}"#,
        )
        .unwrap();
        let b = PluginManifest::from_json(
            r#"{"name":"b","version":"0.1.0","description":"b","dependencies":["a"]}"#,
        )
        .unwrap();
        assert!(topo_order(&[a, b]).is_err(), "a<->b 环应被拒绝");
    }

    // ---- DSH 二创扩展：events 字段测试 ----

    const DSH_MODLENS: &str = r#"{
        "name": "dsh-modlens",
        "version": "0.1.0-dsh",
        "description": "DSH Modlens 二创：纯文本模型识图能力",
        "author": "marguerite-dsh",
        "capabilities": ["dsh.vision.img2txt", "dsh.vision.extract_json"],
        "events": ["vision.recognized", "slash.recognize", "agent.paste"],
        "hooks": [
            {"event": "PreToolUse", "handler": "modlens_prepare", "params": {"step": "ocr"}}
        ],
        "slash_commands": [
            {"name": "/recognize", "description": "识别剪贴板/附件图片", "arguments": ["format"]}
        ]
    }"#;

    #[test]
    fn dsh_events_field_parses_and_getter_works() {
        let m = PluginManifest::from_json(DSH_MODLENS).unwrap();
        assert_eq!(m.name, "dsh-modlens");
        assert_eq!(
            m.events(),
            &[
                "vision.recognized".to_string(),
                "slash.recognize".to_string(),
                "agent.paste".to_string(),
            ]
        );
    }

    #[test]
    fn dsh_events_derived_as_event_capabilities() {
        let m = PluginManifest::from_json(DSH_MODLENS).unwrap();
        let caps = m.derived_capabilities();
        // 显式能力
        assert!(caps.contains(&"dsh.vision.img2txt".to_string()));
        assert!(caps.contains(&"dsh.vision.extract_json".to_string()));
        // events → event.<pattern> 派生能力
        assert!(caps.contains(&"event.vision.recognized".to_string()));
        assert!(caps.contains(&"event.slash.recognize".to_string()));
        assert!(caps.contains(&"event.agent.paste".to_string()));
        // hooks + slash 派生能力不应缺失
        assert!(caps.contains(&"hook.modlens_prepare".to_string()));
        assert!(caps.contains(&"slash.commands".to_string()));
    }

    // ---- T-1.2：DSH manifest 实装验证 ----

    /// DSH 清单目录：`DSH_MANIFEST_DIR` 覆盖 > 默认 `<repo>/plugins/manifests`。
    ///
    /// `CARGO_MANIFEST_DIR` = `<repo>/core`，故上溯**一层**即仓库根。
    ///
    /// 历史缺陷：此处曾写成 `.join("..").join("..")`（多一层）→ 解析到
    /// `<repo>/../plugins/manifests`（工作区之外，本项目实测为 `D:\Downloads\plugins\manifests`）
    /// → 目录不存在 → `read_dir` 返回 Err → 清单列表为空 → 本模块两条 DSH 清单测试
    /// 走 `if list.is_empty() { return }` **空转通过**。门禁 16/16 全绿，实际零验证
    /// —— 比 FAIL 更隐蔽（vacuous pass）。
    fn dsh_manifest_dir() -> std::path::PathBuf {
        std::env::var("DSH_MANIFEST_DIR")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| {
                std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("..")
                    .join("plugins")
                    .join("manifests")
            })
    }

    /// 是否由 `DSH_MANIFEST_DIR` 显式覆盖目录。
    ///
    /// 覆盖模式下目录缺失视为调用方的选择（允许跳过）；**默认路径下缺失视为缺陷**
    /// （路径解析错或清单被删），必须失败而不是静默跳过。
    fn dsh_manifest_dir_is_override() -> bool {
        std::env::var("DSH_MANIFEST_DIR")
            .map(|v| !v.trim().is_empty())
            .unwrap_or(false)
    }

    /// 从 DSH 清单目录加载全部 `dsh-*.plugin.json`。
    ///
    /// 读取失败或 JSON 解析失败**直接 panic 并带上路径** —— 曾经这两处都是
    /// `if let Ok(..)`，坏清单会被静默丢弃，表现为「份数莫名少一份」，
    /// 与上文空转缺陷同类。门禁宁可响亮失败，也不静默减计数。
    fn load_dsh_manifests_from_disk() -> Vec<(std::path::PathBuf, PluginManifest)> {
        let base = dsh_manifest_dir();
        let rd = match std::fs::read_dir(&base) {
            Ok(rd) => rd,
            Err(e) => {
                if dsh_manifest_dir_is_override() {
                    return Vec::new();
                }
                panic!(
                    "默认 DSH 清单目录 {} 不可读（{e}）—— 路径解析缺陷或清单目录被删",
                    base.display()
                );
            }
        };
        let mut out = Vec::new();
        for entry in rd {
            let path = entry
                .unwrap_or_else(|e| panic!("读取目录项失败（{}）: {e}", base.display()))
                .path();
            if path
                .file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.starts_with("dsh-") && n.ends_with(".plugin.json"))
                .unwrap_or(false)
            {
                let text = std::fs::read_to_string(&path)
                    .unwrap_or_else(|e| panic!("读取清单 {} 失败: {e}", path.display()));
                let m = PluginManifest::from_json(&text)
                    .unwrap_or_else(|e| panic!("解析清单 {} 失败: {e:?}", path.display()));
                out.push((path, m));
            }
        }
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out
    }

    #[test]
    fn load_all_dsh_manifests_success() {
        let list = load_dsh_manifests_from_disk();
        // 仅当调用方用 DSH_MANIFEST_DIR 显式指定目录时，空目录才允许跳过。
        // 默认路径下空 = 缺陷（见 dsh_manifest_dir 的历史空转说明），必须响亮失败。
        if list.is_empty() {
            assert!(
                dsh_manifest_dir_is_override(),
                "默认清单目录 {} 下未找到任何 dsh-*.plugin.json —— 路径解析缺陷或清单缺失\
                 （本测试曾因多一层 `..` 而空转通过，不得再静默跳过）",
                dsh_manifest_dir().display()
            );
            eprintln!(
                "skip: DSH_MANIFEST_DIR={} 下无 dsh-*.plugin.json（显式覆盖，允许跳过）",
                dsh_manifest_dir().display()
            );
            return;
        }
        // 动态下界：磁盘实际份数（基线 16）。下界而非等式，避免新增清单时再度漂移；
        // 但仍设下限，防止「只剩 1 份也绿」。
        assert!(
            list.len() >= 16,
            "应至少找到 16 份 DSH 二创 manifest，实际 {} 份：{:?}",
            list.len(),
            list.iter()
                .map(|(p, _)| p.display().to_string())
                .collect::<Vec<_>>()
        );
        for (path, m) in &list {
            // 字段齐全：name/version/description 非空；dependencies/events 至少其一非空。
            assert!(!m.name.is_empty(), "name empty @ {}", path.display());
            assert!(!m.version.is_empty(), "version empty @ {}", path.display());
            assert!(
                !m.description.is_empty(),
                "description empty @ {}",
                path.display()
            );
            let has_ext = !m.dependencies.is_empty() || !m.events.is_empty();
            assert!(
                has_ext,
                "manifest {} 至少应包含 dependencies 或 events 其中一个扩展字段",
                path.display()
            );
        }
    }

    #[test]
    fn at_least_6_manifests_have_ext_fields_populated() {
        let list = load_dsh_manifests_from_disk();
        // 与 load_all_dsh_manifests_success 同口径：默认路径空必须失败，不得静默跳过。
        if list.is_empty() {
            assert!(
                dsh_manifest_dir_is_override(),
                "默认清单目录 {} 下无清单，无法统计扩展字段实装率",
                dsh_manifest_dir().display()
            );
            eprintln!("skip: DSH_MANIFEST_DIR override with no manifests on disk");
            return;
        }
        let n = list
            .iter()
            .filter(|(_, m)| !m.dependencies.is_empty() || !m.events.is_empty())
            .count();
        assert!(n >= 6, "至少 6 份 manifest 实装了扩展字段，实际 {n}");
    }

    // ---- P0 S3：entry / activation / dispose / permissions 新字段 ----

    /// 旧 JSON（无新字段）必须仍能解析，且缺省值保守。
    #[test]
    fn p0_s3_new_fields_default_conservatively() {
        let m = PluginManifest::from_json(
            r#"{"name":"legacy","version":"0.1.0","description":"无新字段的旧清单"}"#,
        )
        .unwrap();
        assert_eq!(m.entry, None);
        assert_eq!(m.activation, Activation::Restart);
        assert_eq!(m.dispose, None);
        assert!(m.permissions.is_empty());
        assert!(m.is_declarative_only());
    }

    /// 五种权限的 serde 内部标签（`kind`）往返。
    #[test]
    fn p0_s3_permission_variants_roundtrip() {
        let json = r#"{
            "name":"native-demo",
            "version":"0.2.0",
            "description":"带原生入口与权限",
            "entry":"bin/demo.exe",
            "activation":"hot",
            "dispose":"bin/demo-stop.exe",
            "capabilities":["exec.shell","demo.run"],
            "permissions":[
                {"kind":"fs","scope":["work"],"write":true},
                {"kind":"net","allow_hosts":["api.example.com"]},
                {"kind":"exec","allow":["git"]},
                {"kind":"event","publish":["demo.out"],"subscribe":["tool.**"]},
                {"kind":"slot","register":["tools"],"order":true}
            ]
        }"#;
        let m = PluginManifest::from_json(json).unwrap();
        assert_eq!(m.entry.as_deref(), Some("bin/demo.exe"));
        assert_eq!(m.activation, Activation::Hot);
        assert_eq!(m.dispose.as_deref(), Some("bin/demo-stop.exe"));
        assert_eq!(m.permissions.len(), 5);
        assert!(!m.is_declarative_only());
        assert!(
            m.validate()
                .iter()
                .all(|d| d.code != "manifest.exec_without_decl"),
            "已声明 exec. 能力时不应报 exec_without_decl"
        );
        // 内部标签序列化 → 反序列化保持同一形态
        let text = serde_json::to_string(&m.permissions).unwrap();
        let back: Vec<Permission> = serde_json::from_str(&text).unwrap();
        assert!(matches!(back[0], Permission::Fs { write: true, .. }));
        assert!(matches!(back[4], Permission::Slot { order: true, .. }));
    }

    /// 热加载但无入口 → 自相矛盾，必须报 `manifest.hot_without_entry`。
    #[test]
    fn p0_s3_hot_without_entry_is_flagged() {
        let m = PluginManifest::from_json(
            r#"{"name":"hot-ghost","version":"0.1.0","description":"d","activation":"hot","capabilities":["x.run"]}"#,
        )
        .unwrap();
        let codes: Vec<&str> = m.validate().iter().map(|d| d.code).collect();
        assert!(codes.contains(&"manifest.hot_without_entry"), "{codes:?}");
    }

    // ---- B1-05：`interface`（映射 v1 `kind`）+ `author` 兼容 ----

    /// 唯一临时目录（不依赖 tempfile：pid + 纳秒时间戳）。
    fn unique_tmp_dir(tag: &str) -> std::path::PathBuf {
        let n = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("mg-b105-{tag}-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir)
            .unwrap_or_else(|e| panic!("创建临时目录 {} 失败: {e}", dir.display()));
        dir
    }

    /// 缺字段照旧可用：既不声明 `interface` 也不声明 `author` 的旧清单必须仍能解析。
    #[test]
    fn b1_05_missing_fields_stay_loadable() {
        let m = PluginManifest::from_json(
            r#"{"name":"legacy","version":"0.1.0","description":"旧清单","capabilities":["x.run"]}"#,
        )
        .unwrap();
        assert_eq!(
            m.interface, None,
            "缺 `interface` 必须是 None，不得变成必填"
        );
        assert_eq!(m.interface_kind(), None);
        assert_eq!(m.author, None, "缺 `author` 必须仍是 None");
        // 显式 null 与缺字段同义（不因 null 报错）
        let m = PluginManifest::from_json(
            r#"{"name":"null-fields","version":"0.1.0","description":"d","author":null,"interface":null,"capabilities":["x.run"]}"#,
        )
        .unwrap();
        assert_eq!(m.author, None);
        assert_eq!(m.interface, None);
    }

    /// 字段被正确读出：八种 v1 `kind` 全部可解析，且字面量与规范逐字一致。
    #[test]
    fn b1_05_interface_reads_all_v1_kinds() {
        for kind in PluginInterface::V1_KINDS {
            let json = format!(
                r#"{{"name":"iface-{kind}","version":"0.1.0","description":"d","interface":"{kind}","capabilities":["x.run"]}}"#
            );
            let m = PluginManifest::from_json(&json)
                .unwrap_or_else(|e| panic!("interface={kind} 应可解析，实际 {e:?}"));
            let parsed = PluginInterface::parse_v1_kind(kind).expect("kind 应可解析");
            assert_eq!(m.interface, Some(parsed), "interface={kind}");
            assert_eq!(m.interface_kind(), Some(kind), "映射字面量必须与 v1 一致");
            assert_eq!(parsed.as_v1_kind(), kind);
        }
        assert_eq!(
            PluginInterface::parse_v1_kind("Tool"),
            None,
            "不做大小写宽容"
        );
        assert_eq!(PluginInterface::parse_v1_kind(""), None);
    }

    /// P1-2：`presentation` 是**独立字段**，不与 v1 的 `interface` 语义冲突。
    ///
    /// 反例价值：若把 Codex 的展示对象塞进 `interface`，既有的 `interface:"tool"`
    /// 会立刻变成非法值 —— 这个用例把两条语义钉死在各自的字段上。
    #[test]
    fn presentation_is_separate_from_interface_kind() {
        // 用 r##"…"## 而非 r#"…"#：内容里含 `"#3366ff"`，其中 `"#` 会提前终止 r#"…"#。
        let json = r##"{
            "name":"demo","version":"0.1.0","description":"清单描述",
            "interface":"tool","capabilities":["x.run"],
            "presentation":{"display_name":"演示插件","short_description":"一句话简介",
                            "brand_color":"#3366ff","logo":"assets/logo.png"}
        }"##;
        let m = PluginManifest::from_json(json).expect("两字段共存必须可解析");
        assert_eq!(m.interface, Some(PluginInterface::Tool), "v1 kind 不受影响");
        let p = m.presentation.expect("presentation 应被读出");
        assert_eq!(p.title("demo"), "演示插件");
        assert_eq!(p.summary("清单描述"), "一句话简介");
        assert_eq!(p.brand_color.as_deref(), Some("#3366ff"));
        assert_eq!(p.logo.as_deref(), Some("assets/logo.png"));
    }

    /// P1-2：不写 `presentation` 的既有清单必须照旧加载，且回落取 `name`/`description`。
    #[test]
    fn presentation_absent_keeps_backward_compatibility() {
        let json = r#"{"name":"legacy","version":"0.1.0","description":"老清单","capabilities":["x.run"]}"#;
        let m = PluginManifest::from_json(json).expect("无 presentation 必须可解析");
        assert!(m.presentation.is_none());
        let empty = PluginPresentation::default();
        assert_eq!(empty.title("legacy"), "legacy");
        assert_eq!(empty.summary("老清单"), "老清单");
    }

    /// P1-2：只给 `long_description` 时 `summary` 也要能回落，而不是返回空。
    #[test]
    fn presentation_summary_falls_back_through_long_description() {
        let p = PluginPresentation {
            long_description: Some("长简介".to_string()),
            ..Default::default()
        };
        assert_eq!(p.summary("清单描述"), "长简介");
        assert_eq!(p.title("name"), "name", "没 display_name 就用 name");
    }

    /// `author` 两种形态都能解析，且序列化输出仍是字符串（不改变既有消费方）。
    #[test]
    fn b1_05_author_accepts_string_and_object() {
        let plain = PluginManifest::from_json(
            r#"{"name":"a1","version":"0.1.0","description":"d","author":"marguerite","capabilities":["x.run"]}"#,
        )
        .unwrap();
        assert_eq!(plain.author.as_deref(), Some("marguerite"));

        let dict = PluginManifest::from_json(
            r#"{"name":"a2","version":"0.1.0","description":"d","author":{"name":"TRAE","url":"https://example.com"},"capabilities":["x.run"]}"#,
        )
        .unwrap();
        assert_eq!(dict.author.as_deref(), Some("TRAE"), "对象形态只取 name");

        // 序列化输出不变：仍是字符串字面量
        assert_eq!(serde_json::to_string(&dict.author).unwrap(), "\"TRAE\"");
    }

    /// 非法值：逐文件逐项上报，**其余清单照常装载**（不整批失败）。
    #[test]
    fn b1_05_invalid_values_report_file_and_item_without_batch_failure() {
        let dir = unique_tmp_dir("issues");
        std::fs::write(
            dir.join("ok-legacy.plugin.json"),
            r#"{"name":"ok-legacy","version":"0.1.0","description":"无新字段","capabilities":["x.run"]}"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("ok-declared.plugin.json"),
            r#"{"name":"ok-declared","version":"0.1.0","description":"新字段","interface":"tool","author":{"name":"TRAE"},"capabilities":["x.run"]}"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("bad-unknown.plugin.json"),
            r#"{"name":"bad-unknown","version":"0.1.0","description":"d","interface":"galaxy","capabilities":["x.run"]}"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("bad-type.plugin.json"),
            r#"{"name":"bad-type","version":"0.1.0","description":"d","interface":3,"capabilities":["x.run"]}"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("bad-empty-author.plugin.json"),
            r#"{"name":"bad-empty-author","version":"0.1.0","description":"d","author":"   ","capabilities":["x.run"]}"#,
        )
        .unwrap();

        let report = PluginManifest::load_dir_reporting(&dir).unwrap();
        let loaded: Vec<&str> = report.manifests.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(
            loaded,
            vec!["ok-declared", "ok-legacy"],
            "好清单必须照常装载"
        );

        let hits: Vec<(&str, &str, &str)> = report
            .issues
            .iter()
            .map(|i| (i.code, i.item.as_str(), i.file.as_str()))
            .collect();
        for expected in [
            "manifest.interface_unknown",
            "manifest.interface_type",
            "manifest.author_empty",
        ] {
            let hit = report
                .issues
                .iter()
                .find(|i| i.code == expected)
                .unwrap_or_else(|| panic!("缺少诊断 {expected}，实际 {hits:?}"));
            assert!(!hit.file.is_empty(), "诊断 {expected} 必须带文件名");
            assert!(
                ["interface", "author", "author.name"].contains(&hit.item.as_str()),
                "诊断 {expected} 的项名应可定位，实际 `{}`",
                hit.item
            );
        }
        let unknown = report
            .issues
            .iter()
            .find(|i| i.code == "manifest.interface_unknown")
            .unwrap();
        assert!(
            unknown.file.ends_with("bad-unknown.plugin.json"),
            "{}",
            unknown.file
        );
        assert_eq!(unknown.item, "interface");
        assert!(unknown.message.contains("galaxy"), "{}", unknown.message);
        assert!(
            unknown.message.contains("interceptor"),
            "应列出合法值：{}",
            unknown.message
        );

        std::fs::remove_dir_all(&dir).ok();
    }

    /// 严格入口 `from_json` 的 `Err` 也必须点名到项，而不是裸 serde 原文。
    #[test]
    fn b1_05_strict_from_json_names_the_item() {
        let e = PluginManifest::from_json(
            r#"{"name":"n","version":"0.1.0","description":"d","interface":"galaxy","capabilities":["x.run"]}"#,
        )
        .expect_err("未知 kind 必须报错");
        let text = format!("{e:#}");
        assert!(text.contains("interface"), "{text}");
        assert!(text.contains("galaxy"), "{text}");

        let e = PluginManifest::from_json(
            r#"{"name":"n","version":"0.1.0","description":"d","author":42,"capabilities":["x.run"]}"#,
        )
        .expect_err("author 类型错必须报错");
        let text = format!("{e:#}");
        assert!(text.contains("author"), "{text}");
        assert!(text.contains("number"), "{text}");
    }

    // ---- 空壳判定口径：七个能力块 + 负控 ----

    /// 正控：`CONTENT_FIELDS` 里**每一个**能力块单独出现都能让清单脱离空壳。
    ///
    /// 包括 `mcp`（`echo-mcp` 的能力全部来自 MCP 子进程），
    /// 并保证 validate 与门禁共用同一口径。
    #[test]
    fn empty_shell_counts_every_content_block() {
        let cases: [(&str, &str); 7] = [
            ("capabilities", r#""capabilities":["x.run"]"#),
            (
                "hooks",
                r#""hooks":[{"event":"tool.before","handler":"guard"}]"#,
            ),
            (
                "slash_commands",
                r#""slash_commands":[{"name":"/review","description":"d"}]"#,
            ),
            (
                "subagents",
                r#""subagents":[{"name":"s","description":"d"}]"#,
            ),
            ("skills", r#""skills":[{"name":"echo"}]"#),
            ("events", r#""events":["agent.*"]"#),
            ("mcp", r#""mcp":{"command":"python","args":["-m","echo"]}"#),
        ];
        assert_eq!(
            cases.len(),
            PluginManifest::CONTENT_FIELDS.len(),
            "夹具必须逐块覆盖 CONTENT_FIELDS，增删字段时同步本表"
        );

        for (field, block) in cases {
            assert!(
                PluginManifest::CONTENT_FIELDS.contains(&field),
                "`declares_content` 漏了能力块 `{field}`"
            );
            let json =
                format!(r#"{{"name":"only-{field}","version":"0.1.0","description":"d",{block}}}"#);
            let m = PluginManifest::from_json(&json)
                .unwrap_or_else(|e| panic!("`{field}` 夹具解析失败: {e:#}"));
            assert!(m.declares_content(), "`{field}` 非空却判成空壳");
            let codes: Vec<&'static str> = m.validate().iter().map(|d| d.code).collect();
            assert!(
                !codes.contains(&"manifest.empty_shell"),
                "`{field}` 非空却被 validate 判成空壳：{codes:?}"
            );
        }
    }

    /// 负控：真正没有任何能力块的清单**必须仍判空壳**。
    ///
    /// 元数据（name/version/description）、约束（permissions）、依赖（dependencies）、
    /// 实现（entry/activation）、路由偏好（capability_models）都不算能力块。
    #[test]
    fn empty_shell_negative_control_still_flags() {
        let m = PluginManifest::from_json(
            r#"{
                "name":"bare-shell",
                "version":"0.1.0",
                "description":"只有元数据、约束与实现声明",
                "entry":"bin/bare",
                "activation":"restart",
                "dependencies":["x"],
                "permissions":[{"kind":"fs","scope":["work"]}],
                "capability_models":{"any":"inherit"}
            }"#,
        )
        .expect("负控夹具必须可解析");
        assert!(
            !m.declares_content(),
            "元数据/约束/实现/路由不得被算作能力块"
        );
        let diag = m
            .validate()
            .into_iter()
            .find(|d| d.code == "manifest.empty_shell")
            .unwrap_or_else(|| panic!("无能力块必须判空壳"));
        assert!(
            diag.message.contains("mcp"),
            "空壳诊断口径必须包含 mcp：{}",
            diag.message
        );
    }
}
