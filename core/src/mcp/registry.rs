//! 工具注册表
//!
//! 管理所有可用工具的注册中心，支持本地工具和通过 MCP 客户端发现的远程工具。

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, RwLock};

use anyhow::Result;
use async_trait::async_trait;

use super::client::McpClient;
use crate::agent::tool_cycle::ToolResult;
use crate::tools::reliability::{ToolExecutionScope, ToolReliability};

/// 工具执行器 trait
///
/// 所有本地工具需实现此 trait 以注册到 ToolRegistry。
#[async_trait]
pub trait ToolExecutor: Send + Sync {
    /// 工具名称
    fn name(&self) -> &str;
    /// 工具描述
    fn description(&self) -> &str;
    /// 执行工具
    async fn execute(&self, args: &std::collections::HashMap<String, String>)
        -> Result<ToolResult>;
    /// 输入参数 Schema (JSON Schema)
    fn input_schema(&self) -> serde_json::Value;
}

/// MCP 工具执行器包装
///
/// 将 MCP 客户端发现的工具包装为 ToolExecutor，使其可通过注册表统一调用。
struct McpToolExecutor {
    step: Option<Arc<crate::plan::StepDispatch>>,
    client: Arc<McpClient>,
    tool_name: String,
    description: String,
    input_schema: serde_json::Value,
    reliability: Arc<ToolReliability>,
}

impl McpToolExecutor {
    fn new(
        client: Arc<McpClient>,
        tool: &super::client::McpTool,
        reliability: Arc<ToolReliability>,
        step: Option<Arc<crate::plan::StepDispatch>>,
    ) -> Self {
        Self {
            client,
            tool_name: tool.name.clone(),
            description: tool.description.clone(),
            input_schema: tool.input_schema.clone(),
            reliability,
            step,
        }
    }

    /// 单次调用（不含重试/账本语义）：把 MCP 响应映射为统一 [`ToolResult`]。
    async fn call_once(
        &self,
        args: &std::collections::HashMap<String, String>,
    ) -> Result<ToolResult> {
        if let Some(step) = &self.step {
            step.before_write(&self.tool_name)?;
        }
        let result = self.client.call_tool(&self.tool_name, args).await?;

        if result.is_error {
            let message = result
                .content
                .iter()
                .filter_map(|c| match c {
                    super::client::McpContent::Text { text } => Some(text.clone()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join("\n");

            return Ok(ToolResult::Error {
                message,
                code: "MCP_ERROR".to_string(),
            });
        }

        let data = result
            .content
            .iter()
            .filter_map(|c| match c {
                super::client::McpContent::Text { text } => Some(text.clone()),
                super::client::McpContent::Resource { text, .. } => Some(text.clone()),
                super::client::McpContent::Image { .. } => None,
            })
            .collect::<Vec<_>>()
            .join("\n");

        Ok(ToolResult::Success {
            data,
            metadata: HashMap::new(),
        })
    }
}

#[async_trait]
impl ToolExecutor for McpToolExecutor {
    fn name(&self) -> &str {
        &self.tool_name
    }

    fn description(&self) -> &str {
        &self.description
    }

    async fn execute(
        &self,
        args: &std::collections::HashMap<String, String>,
    ) -> Result<ToolResult> {
        if let Some(denied) = validate_tool_args(&self.tool_name, &self.input_schema, args) {
            return Ok(denied);
        }
        let scope = ToolExecutionScope::ambient();
        self.reliability
            .execute_with_policy(&self.tool_name, args, &scope, || self.call_once(args))
            .await
    }

    fn input_schema(&self) -> serde_json::Value {
        self.input_schema.clone()
    }
}

/// 执行前的参数契约校验：`required`、字符串 `enum`，以及标量/JSON 文本类型。
///
/// 设计取舍：模型参数在进入注册表前已被扁平化为 `String`（嵌套对象/数组是
/// JSON 文本），因此类型校验按**文本可解析性**做：
/// - number/integer 必须能解析为对应数字；
/// - boolean 接受 `true/false/1/0/yes/no`（工具自身通常也会做一次归一）；
/// - object/array 只在文本以 `{` / `[` 开头时强制解析（历史工具接受逗号分隔列表，
///   不能把合法旧用法误判成类型错误）；
/// - string 不做额外约束。
///
/// 所有失败统一为 [`crate::tools::error_codes::INVALID_PARAMS`]，消息点名首个非法字段，
/// 减少模型的盲重试。
fn validate_tool_args(
    name: &str,
    schema: &serde_json::Value,
    args: &HashMap<String, String>,
) -> Option<ToolResult> {
    let schema = schema.as_object()?;
    if let Some(required) = schema.get("required").and_then(|r| r.as_array()) {
        let missing: Vec<&str> = required
            .iter()
            .filter_map(|v| v.as_str())
            .filter(|key| !args.contains_key(*key))
            .collect();
        if !missing.is_empty() {
            return Some(ToolResult::Error {
                code: crate::tools::error_codes::INVALID_PARAMS.to_string(),
                message: format!(
                    "工具 '{name}' 缺少必填参数: {}（schema required 校验，未进入工具主体）",
                    missing.join(", ")
                ),
            });
        }
    }
    if let Some(props) = schema.get("properties").and_then(|p| p.as_object()) {
        for (key, prop) in props {
            let Some(value) = args.get(key) else { continue };
            let value = value.trim();
            if let Some(raw_enum) = prop.get("enum").and_then(|e| e.as_array()) {
                let allowed: Vec<&str> = raw_enum.iter().filter_map(|v| v.as_str()).collect();
                // 非纯字符串枚举（数字/布尔）不在本层校验，避免误杀。
                if !allowed.is_empty()
                    && !allowed.iter().any(|a| a.eq_ignore_ascii_case(value))
                {
                    return Some(ToolResult::Error {
                        code: crate::tools::error_codes::INVALID_PARAMS.to_string(),
                        message: format!(
                            "工具 '{name}' 的参数 '{key}' 值 '{value}' 不在允许范围: {}（未进入工具主体）",
                            allowed.join(" | ")
                        ),
                    });
                }
            }
            if let Some(expected) = schema_types(prop) {
                if !value.is_empty() && !schema_type_matches(value, &expected) {
                    return Some(ToolResult::Error {
                        code: crate::tools::error_codes::INVALID_PARAMS.to_string(),
                        message: format!(
                            "工具 '{name}' 的参数 '{key}' 类型不匹配：期望 {}，实际 '{value}'（schema type 校验，未进入工具主体）",
                            expected.join(" | ")
                        ),
                    });
                }
            }
        }
    }
    None
}

/// 读取 schema 的 `type`，兼容 `type: "string"` 与 `type: ["string", "null"]`。
fn schema_types(prop: &serde_json::Value) -> Option<Vec<String>> {
    match prop.get("type") {
        Some(serde_json::Value::String(kind)) => Some(vec![kind.clone()]),
        Some(serde_json::Value::Array(kinds)) => {
            let types: Vec<String> = kinds
                .iter()
                .filter_map(|k| k.as_str().map(str::to_string))
                .collect();
            (!types.is_empty()).then_some(types)
        }
        _ => None,
    }
}

/// 扁平化字符串能否满足 schema 声明的任一类型。
fn schema_type_matches(value: &str, expected: &[String]) -> bool {
    expected.iter().any(|kind| match kind.as_str() {
        "string" => true,
        "number" => value.parse::<f64>().is_ok_and(f64::is_finite),
        "integer" => value.parse::<i64>().is_ok(),
        "boolean" => matches!(
            value.to_ascii_lowercase().as_str(),
            "true" | "false" | "1" | "0" | "yes" | "no"
        ),
        // 空字符串表示「未提供」，调用方会按缺省逻辑处理；这里不能因空值拒绝。
        "null" => value.eq_ignore_ascii_case("null"),
        // 只在文本看起来像 JSON 时才强制解析：保留逗号分隔列表等历史用法。
        "object" => {
            if !value.starts_with('{') {
                return true;
            }
            serde_json::from_str::<serde_json::Value>(value)
                .map(|v| v.is_object())
                .unwrap_or(false)
        }
        "array" => {
            if !value.starts_with('[') {
                return true;
            }
            serde_json::from_str::<serde_json::Value>(value)
                .map(|v| v.is_array())
                .unwrap_or(false)
        }
        // 未识别的 JSON Schema 关键字不阻断：本层只拦确定性错误。
        _ => true,
    })
}

/// 把「参数被降级忽略」的说明附到结果上。
///
/// 降级（例如 `grep_search.include` 在桌面端没有实现）必须留痕，否则模型会把
/// 「全工作区命中」误读成「筛选后的结果」，基于错误的范围下结论。说明同时写进
/// `data`（模型实际读到的正文）与 `metadata`（调用方/界面可结构化取用）。
///
/// 只对成功结果附注：失败结果本身已说清问题，再叠一段降级说明只会稀释错误。
/// 没有任何参数被忽略时原样返回，不得凭空多出提示。
fn with_port_notes(result: ToolResult, notes: &[String]) -> ToolResult {
    if notes.is_empty() {
        return result;
    }
    match result {
        ToolResult::Success {
            mut data,
            mut metadata,
        } => {
            let note = notes.join("；");
            data.push_str(&format!("\n[note] {note}"));
            metadata.insert("port_notes".to_string(), note);
            ToolResult::Success { data, metadata }
        }
        other => other,
    }
}

/// 工具目录条目（网关 `tools.catalog` 输出）
#[derive(Debug, Clone)]
pub struct ToolInfo {
    pub name: String,
    pub description: String,
    /// 来源："local"（内置工具）或 "mcp"（MCP 服务器）
    pub source: String,
    /// MCP 服务器展示名（内置工具为空串）
    pub server: String,
}

/// 把工具名规范化为 OpenAI/DeepSeek function name 形式（`^[a-zA-Z0-9_-]+$`）。
///
/// 不合法字符（点、空格、斜杠等）替换为下划线，避免 API 400 导致全部工具不可用。
///
/// **根因约定**：内置工具名必须在**调用方**就写合法（见 `tools/baota.rs`），
/// 本函数只是兜底，不应是内置工具的常规路径——否则每次启动都会走「注册后修正」。
/// 抽成纯函数供注册路径与回归测试共用，保证「测试口径 == 生产口径」。
pub(crate) fn sanitize_tool_name(raw: &str) -> String {
    raw.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// #72 单调性守卫记账：一次**被拒绝**的同名覆盖尝试（append-only 语义的现场证据）。
#[derive(Debug, Clone)]
pub struct OverwriteRecord {
    pub name: String,
    /// 原定义（被保护、得以保留）的描述。
    pub previous: String,
    /// 被拒的替代者描述。
    pub incoming: String,
}

/// #72 单调性守卫记账：一次**显式发生**的移除（可见工具集的任何收缩都必须能在这里对账）。
#[derive(Debug, Clone)]
pub struct RemovalRecord {
    pub name: String,
    /// 被移除工具的描述（收缩可归因：运维据此知道少了什么、从哪来）。
    pub previous_description: String,
}

/// 一次工具调用的准入结论。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToolVerdict {
    /// 放行。
    Allowed,
    /// 拒绝（稳定码 + 可读原因）。
    Denied {
        /// 稳定错误码。
        code: String,
        /// 可读原因。
        reason: String,
    },
}

/// 一条工具调用轨迹（由 scoped registry 在**执行前后**记录）。
///
/// 这是编队证据的唯一来源：轨迹里只保留参数摘要（路径、命令前 200 字符），
/// 不保留文件正文，避免把用户数据复制进事件/日志。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolTraceRecord {
    /// 规范化后的工具名。
    pub tool: String,
    /// 参数摘要（按 key 排序）。
    pub args: Vec<(String, String)>,
    /// 准入结论。
    pub verdict: ToolVerdict,
    /// 是否真的执行成功（`None` = 被拒，未执行）。
    pub ok: Option<bool>,
    /// 结果摘要（最多 200 字符）。
    pub output_preview: Option<String>,
}

/// per-agent 工具域策略（硬隔离）。
///
/// 与提示词约束的本质区别：本策略在 `execute_local_tool` **执行前**判定，
/// 拒绝就是不调用工具本体，模型拿不到任何副作用。
#[derive(Debug)]
pub struct ToolAccessPolicy {
    allowed: HashSet<String>,
    read_only: bool,
    /// 写领地根（绝对路径）；`None` + 非只读 = 写类工具一律拒绝。
    write_root: Option<PathBuf>,
    trace: Mutex<Vec<ToolTraceRecord>>,
    denials: AtomicU32,
}

/// 参数摘要：只保留可审计的短值，不复制文件正文。
fn summarize_args(args: &HashMap<String, String>) -> Vec<(String, String)> {
    let mut items: Vec<(String, String)> = args
        .iter()
        .map(|(key, value)| {
            let mut text: String = value.chars().take(200).collect();
            if value.chars().count() > 200 {
                text.push('…');
            }
            (key.clone(), text)
        })
        .collect();
    items.sort_by(|a, b| a.0.cmp(&b.0));
    items
}

/// 结果摘要（最多 200 字符）。
fn result_preview(result: &ToolResult) -> String {
    let raw = match result {
        ToolResult::Success { data, .. } => data,
        ToolResult::Error { message, .. } => message,
        ToolResult::Timeout { tool_name, .. } => tool_name,
    };
    let mut text: String = raw.chars().take(200).collect();
    if raw.chars().count() > 200 {
        text.push('…');
    }
    text
}

impl ToolAccessPolicy {
    /// 构造策略：`allowed` 为**规范化工具名**白名单。
    pub fn new(
        allowed: impl IntoIterator<Item = String>,
        read_only: bool,
        write_root: Option<PathBuf>,
    ) -> Self {
        Self {
            allowed: allowed.into_iter().collect(),
            read_only,
            write_root,
            trace: Mutex::new(Vec::new()),
            denials: AtomicU32::new(0),
        }
    }

    /// 工具是否在白名单内。
    pub fn allows(&self, tool: &str) -> bool {
        self.allowed.contains(tool)
    }

    /// 白名单（稳定排序，便于断言）。
    pub fn allowed_tools(&self) -> BTreeSet<String> {
        self.allowed.iter().cloned().collect()
    }

    /// 已拒绝次数。
    pub fn denials(&self) -> u32 {
        self.denials.load(Ordering::Relaxed)
    }

    /// 轨迹快照。
    pub fn trace(&self) -> Vec<ToolTraceRecord> {
        self.trace
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub(crate) fn record(&self, record: ToolTraceRecord) {
        self.trace
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(record);
    }

    /// 执行前判定：白名单 → 只读 → 领地。
    pub fn check(
        &self,
        workspace: &Path,
        tool: &str,
        args: &HashMap<String, String>,
    ) -> Result<(), (String, String)> {
        if !self.allows(tool) {
            return Err((
                "SCOPE_TOOL_DENIED".to_string(),
                format!("工具 {tool} 不在该子体的工具域白名单内（编队硬隔离）"),
            ));
        }
        let semantics = crate::tools::reliability::classify_tool(tool);
        if semantics.is_read_only() {
            return Ok(());
        }
        if self.read_only {
            return Err((
                "SCOPE_READ_ONLY".to_string(),
                format!("子体被声明为只读，禁止执行写类工具 {tool}"),
            ));
        }
        // `todo_write` 只改任务清单，不触碰工作区文件：允许写子体使用，但仍受只读闸。
        if tool == "todo_write" {
            return Ok(());
        }
        let Some(root) = &self.write_root else {
            return Err((
                "SCOPE_NO_TERRITORY".to_string(),
                format!("子体未声明写领地，禁止执行写类工具 {tool}"),
            ));
        };
        let Some(raw) = crate::tools::fs_path::tool_path_arg(tool, args) else {
            return Err((
                "SCOPE_NO_PATH".to_string(),
                format!(
                    "写类工具 {tool} 未提供可核验的目标路径；编队路径拒绝无法证明落在领地内的写操作"
                ),
            ));
        };
        let target = crate::tools::fs_path::safe_resolve(workspace, raw).map_err(|err| {
            (
                "SCOPE_TERRITORY_VIOLATION".to_string(),
                format!("目标路径被工作区边界拒绝：{err}"),
            )
        })?;
        if !crate::tools::fs_path::is_within(root, &target) {
            return Err((
                "SCOPE_TERRITORY_VIOLATION".to_string(),
                format!(
                    "子体领地 {} 之外禁止写入：{raw}",
                    root.display()
                ),
            ));
        }
        Ok(())
    }
}

/// 工具注册表
///
/// 管理所有可用工具的注册中心，支持本地工具和 MCP 工具。
///
/// ## 装配单调性（#72，与 `plugins/slot.rs` / `agent/tool_schema.rs` 同族守卫）
/// - [`register_local`] **append-only**：同名再注册返回保留原定义并记账拒绝
///   （[`overwrite_rejections`]）；确需覆盖走 [`replace_local`]（签名级意图声明）。
///   静默覆盖会让「后来的定义悄悄顶掉先前定义」表现为一切正常，是最隐蔽的失效。
/// - [`add_mcp_client`] 按 [`McpClient::endpoint_identity`] 判重：同一端点重复
///   接入被拒并记账，避免同一工具集被双倍推入（工具名去重是合并期兜底，不是接入期语义）。
/// - [`remove_local`] / [`remove_tool`] 是仅有的移除口，**每次移除进
///   [`recorded_removals`] 台账**；跨面不变量测试断言「可见工具集的任何收缩都必须
///   与台账一一对应」——不存在无账可查的静默收缩。
#[derive(Default)]
pub struct ToolRegistry {
    pub(crate) plan_step: RwLock<Option<Arc<crate::plan::StepDispatch>>>,
    /// 本地工具映射
    local_tools: HashMap<String, Box<dyn ToolExecutor>>,
    /// 历史别名表：注册时被规范化过的原始名 → 实际派发键。
    ///
    /// 修复前内置 baota 工具用点号名注册（`baota.system_info`），被静默改成
    /// `baota_system_info` 后**原名不可派发**；这里显式记住映射，保证旧名仍能调用，
    /// 同时把「修正」从 WARN 降为 debug（见 `register_local`）。
    legacy_aliases: HashMap<String, String>,
    /// MCP 客户端列表
    mcp_clients: Vec<Arc<McpClient>>,
    /// #72：被拒绝的同名覆盖（append-only 守卫的记账出口）。
    overwrite_rejections: Vec<OverwriteRecord>,
    /// #72：经 [`replace_local`] **显式声明意图**的覆盖（审计出口）。
    declared_overwrites: Vec<OverwriteRecord>,
    /// #72：移除台账（跨面不变量测试的对账源）。
    removal_ledger: Vec<RemovalRecord>,
    /// #72：被拒绝的重复 MCP 端点接入（[`McpClient::endpoint_identity`] 列表）。
    rejected_mcp_endpoints: Vec<String>,
    /// 工具失败防线（默认关闭）。`None` = 使用进程级共享实例；
    /// 注入实例只用于测试/诊断，生产无需显式构造。
    reliability: Option<Arc<ToolReliability>>,
    /// 编队硬隔离视图：`Some` 时本注册表只暴露/执行策略允许的工具。
    ///
    /// 默认 `None`，所有既有构造点行为逐字节不变；只有
    /// [`ToolRegistry::scoped`] 会填它（由 `team::bridge` 为每个子体构造）。
    scope: Option<ToolScopeView>,
    /// 本轮显式技能/插件引用对应的本地工具白名单；MCP 由本轮配置单独限定。
    turn_allowed_tools: RwLock<Option<BTreeSet<String>>>,
    /// 本轮 MCP 激活视图（`endpoint → 允许的工具名（已清洗）`）。
    ///
    /// `None` = 尚未接路由（全部可见，向后兼容）；`Some` 时**只**对本轮
    /// `activation::plan` 选中的工具放行。视图里没有的 endpoint 视为「非 catalog
    /// 托管」（用户自定义 server），不受路由器管辖——不静默丢弃用户的接入。
    mcp_activation_view: RwLock<Option<HashMap<String, BTreeSet<String>>>>,
}

/// scoped 注册表的父表 + 策略（子表自身不持有任何工具）。
struct ToolScopeView {
    parent: Arc<ToolRegistry>,
    policy: Arc<ToolAccessPolicy>,
    workspace: PathBuf,
}

impl ToolRegistry {
    pub(crate) fn preflight_scope(&self, name: &str, args: &HashMap<String, String>) -> Option<ToolResult> {
        let scope = self.scope.as_ref()?;
        let canonical = scope.parent.canonical_tool_name(name);
        let (code, reason) = scope.policy.check(&scope.workspace, &canonical, args).err()?;
        scope.policy.record(ToolTraceRecord {
            tool: canonical,
            args: summarize_args(args),
            verdict: ToolVerdict::Denied { code: code.clone(), reason: reason.clone() },
            ok: None,
            output_preview: None,
        });
        scope.policy.denials.fetch_add(1, Ordering::Relaxed);
        Some(ToolResult::Error { message: reason, code })
    }

    /// 创建新的工具注册表
    pub fn new() -> Self {
        Self {
            local_tools: HashMap::new(),
            legacy_aliases: HashMap::new(),
            mcp_clients: Vec::new(),
            overwrite_rejections: Vec::new(),
            declared_overwrites: Vec::new(),
            removal_ledger: Vec::new(),
            rejected_mcp_endpoints: Vec::new(),
            reliability: None,
            scope: None,
            plan_step: RwLock::default(),
            turn_allowed_tools: RwLock::new(None),
            mcp_activation_view: RwLock::new(None),
        }
    }

    /// 设置本轮 MCP 激活视图（`None` 恢复「全部可见」）。
    pub fn set_mcp_activation_view(&self, view: Option<HashMap<String, BTreeSet<String>>>) {
        *self
            .mcp_activation_view
            .write()
            .unwrap_or_else(|e| e.into_inner()) = view;
    }

    /// 该 MCP 工具的可见性：视图缺失/非托管 endpoint 一律可见；托管 endpoint
    /// 只放行本轮注入的工具（清洗名比较，与广告/派发同一函数）。
    fn mcp_tool_visible(&self, client: &McpClient, tool_name: &str) -> bool {
        let guard = self
            .mcp_activation_view
            .read()
            .unwrap_or_else(|e| e.into_inner());
        match guard.as_ref() {
            None => true,
            Some(view) => match view.get(&client.endpoint_identity()) {
                None => true,
                Some(allowed) => {
                    allowed.contains(&crate::mcp::client::sanitize_mcp_tool_name(tool_name))
                }
            },
        }
    }

    pub fn set_turn_allowed_tools(&self, allowed: Option<BTreeSet<String>>) {
        *self.turn_allowed_tools.write().unwrap_or_else(|e| e.into_inner()) = allowed;
    }

    fn turn_allows(&self, name: &str) -> bool {
        self.turn_allowed_tools
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .is_none_or(|allowed| allowed.contains(name))
    }

    /// 构造一个**硬隔离视图**：只暴露/执行策略允许的工具。
    ///
    /// 子表不复制任何工具定义，所有元数据与执行都委托给 `parent`；策略在
    /// `execute_local_tool` 执行前判定（白名单 → 只读 → 领地），拒绝即不执行。
    /// `workspace` 是相对路径的解析基准（领地校验与工具本体使用同一根）。
    pub fn scoped(
        parent: Arc<ToolRegistry>,
        policy: Arc<ToolAccessPolicy>,
        workspace: impl Into<PathBuf>,
    ) -> Self {
        let mut registry = Self::new();
        registry.scope = Some(ToolScopeView {
            parent,
            policy,
            workspace: workspace.into(),
        });
        registry
    }

    /// scoped 视图的策略（普通注册表返回 `None`）。
    pub fn access_policy(&self) -> Option<&Arc<ToolAccessPolicy>> {
        self.scope.as_ref().map(|scope| &scope.policy)
    }

    /// scoped 视图的工作区根（普通注册表返回 `None`）。
    ///
    /// 审批策略与工具执行共用同一根，避免「工具按 root A 写、策略按 root B 判」。
    pub fn workspace_root(&self) -> Option<&Path> {
        self.scope.as_ref().map(|scope| scope.workspace.as_path())
    }

    /// 子表命中历史别名后的规范化名（普通注册表直接返回原名的规范化结果）。
    fn canonical_tool_name(&self, name: &str) -> String {
        match &self.scope {
            Some(scope) => scope.parent.canonical_tool_name(name),
            None => self.resolve_alias(name).to_string(),
        }
    }

    /// 注入工具失败防线实例（测试/诊断用；不改变默认关闭语义）。
    pub fn with_reliability(mut self, reliability: Arc<ToolReliability>) -> Self {
        self.reliability = Some(reliability);
        self
    }

    /// 当前生效的失败防线实例：显式注入优先，否则用进程级共享实例。
    pub(crate) fn reliability_handle(&self) -> Arc<ToolReliability> {
        self.reliability
            .clone()
            .unwrap_or_else(crate::tools::reliability::global)
    }

    /// 规范化名字并登记历史别名（[`register_local`] 与 [`replace_local`] 共用，
    /// 保证两条路径的别名语义不分叉）。
    fn canonical_name(&mut self, raw_name: &str) -> String {
        let name = sanitize_tool_name(raw_name);
        if name != raw_name {
            // 降噪（P1-E）：这里曾经是 `warn!`，而内置 baota 工具名自带点号，
            // 于是**每次首启**（含无配置的离线回显路径）都向 stderr 刷 13+ 行告警。
            // 根因已在 `tools/baota.rs` 消除（内置名一步到位合法），此分支只应被
            // 第三方/插件注册触发，故降为 debug；并登记历史别名保证兼容。
            tracing::debug!(
                original = %raw_name,
                sanitized = %name,
                "工具名包含非法字符，已自动修正（原名仍可通过历史别名调用）"
            );
            self.legacy_aliases
                .entry(raw_name.to_string())
                .or_insert_with(|| name.clone());
        }
        name
    }

    /// 注册本地工具（**append-only，#72**）：同名再注册**拒绝覆盖**——
    /// 保留原定义、记账 [`overwrite_rejections`] 并告警。
    ///
    /// 确需顶掉既有定义（如插件热替换）必须显式调用 [`replace_local`]，
    /// 「覆盖」从此不能经由默认路径静默发生（同族红线见 `plugins/slot.rs` 装配语义）。
    pub fn register_local(&mut self, tool: Box<dyn ToolExecutor>) {
        let raw_name = tool.name().to_string();
        let name = sanitize_tool_name(&raw_name);
        if let Some(previous) = self
            .local_tools
            .get(&name)
            .map(|t| t.description().to_string())
        {
            tracing::warn!(
                tool = %name,
                "同名注册被拒绝（#72 append-only）：保留原定义；确需覆盖请显式调用 replace_local"
            );
            self.overwrite_rejections.push(OverwriteRecord {
                name,
                previous,
                incoming: tool.description().to_string(),
            });
            return;
        }
        let name = self.canonical_name(&raw_name);
        self.local_tools.insert(name, tool);
    }

    /// **显式声明意图**的覆盖注册（#72 唯一合法的同名替换入口）。
    ///
    /// 返回是否真的替换了既有定义；替换事件进 [`declared_overwrites`] 台账，
    /// 供审计与跨面不变量测试对账。调用方须在站点注释「为什么允许替换」。
    pub fn replace_local(&mut self, tool: Box<dyn ToolExecutor>) -> bool {
        let raw_name = tool.name().to_string();
        let name = self.canonical_name(&raw_name);
        let replaced =
            if let Some(previous) = self
                .local_tools
                .get(&name)
                .map(|t| t.description().to_string())
            {
                self.declared_overwrites.push(OverwriteRecord {
                    name: name.clone(),
                    previous,
                    incoming: tool.description().to_string(),
                });
                true
            } else {
                false
            };
        self.local_tools.insert(name, tool);
        replaced
    }

    /// 把（可能是历史别名的）工具名解析为实际派发键。
    fn resolve_alias<'a>(&'a self, name: &'a str) -> &'a str {
        match self.legacy_aliases.get(name) {
            Some(canonical) => canonical.as_str(),
            None => name,
        }
    }

    /// 历史别名表快照（原始非法名 → 规范名）。
    ///
    /// 空表 = 所有已注册工具名「首次注册即合法」，没有任何工具走过自动修正路径。
    /// 回归测试据此断言内置工具名不得退化为「先注册非法名再修正」。
    pub fn legacy_aliases(&self) -> &HashMap<String, String> {
        &self.legacy_aliases
    }

    /// 添加 MCP 客户端（**#72 接入期判重**）：同一端点（
    /// [`McpClient::endpoint_identity`]）重复接入被拒绝并记账。
    ///
    /// 没有这道闸时，重复 push 会把同一服务器工具双倍推入合并面；
    /// 名称去重（`merge_tool_descriptions`）是合并期兜底，不是接入语义。
    pub fn add_mcp_client(&mut self, client: Arc<McpClient>) {
        let identity = client.endpoint_identity();
        if self
            .mcp_clients
            .iter()
            .any(|c| c.endpoint_identity() == identity)
        {
            tracing::warn!(
                endpoint = %identity,
                "MCP 端点重复接入被拒（#72 单调性守卫）：保留原客户端"
            );
            self.rejected_mcp_endpoints.push(identity);
            return;
        }
        self.mcp_clients.push(client);
    }

    /// 移除一个本地工具（工具面 patch 层热禁用用 —— **生产期唯一移除路径**：
    /// `tools/patch.rs::apply_to_registry` ← `set_disabled` ← 网关 workspace 禁用接口）。
    ///
    /// 名字按注册时的规范化规则解析（历史别名同样可命中）；同时清理指向它的别名，
    /// 否则被禁用的工具会**通过别名继续可达**——禁用就成了摆设。
    ///
    /// **#72 台账**：每次真实移除都记入 [`recorded_removals`](Self::recorded_removals)。
    /// 可见工具集允许收缩（这是 `tool_schema.rs` 里**文档化的合法例外**：目录没了，
    /// 面必须跟进，否则 `permits` 放行不存在的工具），但**不允许无账可查的静默收缩**。
    /// 返回是否真的移除了一个工具。
    pub fn remove_local(&mut self, name: &str) -> bool {
        let key = self.resolve_alias(name).to_string();
        let previous = self
            .local_tools
            .get(&key)
            .map(|t| t.description().to_string());
        let removed = self.local_tools.remove(&key).is_some();
        if removed {
            self.removal_ledger.push(RemovalRecord {
                name: key.clone(),
                previous_description: previous.unwrap_or_default(),
            });
            self.legacy_aliases.retain(|_, canonical| canonical != &key);
        }
        removed
    }

    /// 获取工具
    ///
    /// 优先查找本地工具，未找到时遍历 MCP 客户端。
    pub fn get_tool(&self, name: &str) -> Option<Box<dyn ToolExecutor>> {
        // scoped 视图：本地工具仍走 execute_local_tool（策略在那里统一判定）。
        // 编队路径**不放行任何 MCP 工具**：远端工具的写副作用无法按领地核验，
        // 返回 None 会让 ToolCycle 走 `execute_local_tool`，由策略统一判定；
        // MCP-only 名字在那里会得到明确的「本地未注册」，而不是绕过领地校验。
        if self.scope.is_some() {
            return None;
        }
        // 先查本地工具（含历史别名解析）
        if self.local_tools.contains_key(self.resolve_alias(name)) {
            // 本地工具通过 execute_local_tool 直接调用，此处不返回 Box 包装
            return None;
        }

        // 查 MCP 客户端
        for client in &self.mcp_clients {
            if let Some(tool) = client.get_tool(name) {
                if !self.mcp_tool_visible(client, &tool.name) {
                    continue;
                }
                return Some(Box::new(McpToolExecutor::new(
                    client.clone(),
                    &tool,
                    self.reliability_handle(),
                    self.plan_step.read().unwrap_or_else(|e| e.into_inner()).clone(),
                )));
            }
        }

        None
    }

    /// 列出所有工具名称
    ///
    /// 返回本地工具和 MCP 工具的名称列表。
    pub fn list_tools(&self) -> Vec<String> {
        if let Some(scope) = &self.scope {
            let mut names: Vec<String> = scope
                .parent
                .describe_local_tools()
                .into_iter()
                .map(|(name, _, _)| name)
                .filter(|name| scope.policy.allows(name))
                .collect();
            names.sort();
            names.dedup();
            return names;
        }
        let mut names: Vec<String> = self
            .local_tools
            .keys()
            .filter(|name| self.turn_allows(name))
            .cloned()
            .collect();

        for client in &self.mcp_clients {
            // 从缓存中获取工具名称
            // 注意：这里只返回已缓存的工具，不会触发网络请求
            // 完整的工具列表需要通过 list_tools_async 获取
            for tool in &client.cached_tools() {
                if self.mcp_tool_visible(client, &tool.name) {
                    names.push(tool.name.clone());
                }
            }
        }

        names.sort();
        names.dedup();
        names
    }

    /// 工具目录：名称 + 描述（供网关 `tools.catalog` 面板）
    pub fn catalog(&self) -> Vec<ToolInfo> {
        if let Some(scope) = &self.scope {
            return scope
                .parent
                .catalog()
                .into_iter()
                .filter(|item| item.source == "local" && scope.policy.allows(&item.name))
                .collect();
        }
        let mut items: Vec<ToolInfo> = self
            .local_tools
            .values()
            .filter(|tool| self.turn_allows(tool.name()))
            .map(|t| ToolInfo {
                name: t.name().to_string(),
                description: t.description().to_string(),
                source: "local".to_string(),
                server: String::new(),
            })
            .collect();
        for client in &self.mcp_clients {
            let server = client.label();
            for tool in &client.cached_tools() {
                if !self.mcp_tool_visible(client, &tool.name) {
                    continue;
                }
                items.push(ToolInfo {
                    name: tool.name.clone(),
                    description: tool.description.clone(),
                    source: "mcp".to_string(),
                    server: server.clone(),
                });
            }
        }
        items.sort_by(|a, b| a.name.cmp(&b.name));
        items.dedup_by(|a, b| a.name == b.name);
        items
    }

    /// 异步列出所有工具名称（包括从 MCP 服务器获取）
    ///
    /// 注意：此方法会尝试从所有已连接的 MCP 客户端获取最新工具列表。
    /// 由于 MCP 客户端通过 Arc 共享，实际刷新缓存需由客户端自行完成。
    pub async fn list_tools_async(&mut self) -> Result<Vec<String>> {
        let mut names: Vec<String> = self
            .local_tools
            .keys()
            .filter(|name| self.turn_allows(name))
            .cloned()
            .collect();

        // 从 MCP 客户端缓存中获取工具名称（不会触发网络请求）
        for client in &self.mcp_clients {
            for tool in &client.cached_tools() {
                if self.mcp_tool_visible(client, &tool.name) {
                    names.push(tool.name.clone());
                }
            }
        }

        names.sort();
        names.dedup();
        Ok(names)
    }

    /// 检查工具是否存在
    pub fn has_tool(&self, name: &str) -> bool {
        // scoped 视图对「父表存在但被策略拒绝」的工具也返回 true：
        // 这样工具回路会走到 execute_local_tool，由策略返回结构化
        // `SCOPE_*` 错误并计入越权计数，而不是含糊的「工具不存在」。
        if let Some(scope) = &self.scope {
            return scope.parent.has_tool(name);
        }
        if self.local_tools.contains_key(self.resolve_alias(name)) {
            return self.turn_allows(self.resolve_alias(name));
        }

        for client in &self.mcp_clients {
            if let Some(tool) = client.get_tool(name) {
                if self.mcp_tool_visible(client, &tool.name) {
                    return true;
                }
            }
        }

        // 跨面桥接：技能正文里的网关工具名要么能派发到真实工具，要么能给出
        // **明确的不可用裁决**。两者都必须让工具回路走进 `execute_local_tool`，
        // 否则模型只会看到含糊的「工具不存在」，然后换名字继续瞎试。
        crate::tools::port_names::port_entry(name).is_some()
    }

    /// 移除本地工具
    ///
    /// 仅移除本地注册的工具，不影响 MCP 工具。指向被移除工具的历史别名一并清理，
    /// 避免留下指向空目标的悬垂别名。**#72**：委托 [`remove_local`]，与本方法
    /// 共用同一台账 —— 不存在绕过记账的第二个移除口。
    pub fn remove_tool(&mut self, name: &str) {
        self.remove_local(name);
    }

    /// #72 台账只读出口：被拒绝的同名覆盖（`register_local` append-only 守卫）。
    pub fn overwrite_rejections(&self) -> &[OverwriteRecord] {
        &self.overwrite_rejections
    }

    /// #72 台账只读出口：经 `replace_local` 显式声明意图的覆盖。
    pub fn declared_overwrites(&self) -> &[OverwriteRecord] {
        &self.declared_overwrites
    }

    /// #72 台账只读出口：所有真实发生的移除（跨面不变量测试的对账源）。
    pub fn recorded_removals(&self) -> &[RemovalRecord] {
        &self.removal_ledger
    }

    /// #72 台账只读出口：被拒绝的重复 MCP 端点接入。
    pub fn rejected_mcp_endpoints(&self) -> &[String] {
        &self.rejected_mcp_endpoints
    }

    /// 执行本地工具
    ///
    /// 统一经过工具失败防线（[`crate::tools::reliability`]）：默认关闭时
    /// 与接线前逐字节同义；开启后按声明预算超时、按 `failure_policy` 分级重试，
    /// 写类工具先登记副作用账本、成功后复用结果。所有走注册表的入口共用此段。
    pub async fn execute_local_tool(
        &self,
        name: &str,
        args: &std::collections::HashMap<String, String>,
    ) -> Result<ToolResult> {
        // 硬隔离：策略判定在**工具本体之前**；拒绝即零副作用。
        if let Some(scope) = &self.scope {
            let canonical = scope.parent.canonical_tool_name(name);
            let summary = summarize_args(args);
            if let Err((code, reason)) = scope.policy.check(&scope.workspace, &canonical, args) {
                scope.policy.record(ToolTraceRecord {
                    tool: canonical.clone(),
                    args: summary,
                    verdict: ToolVerdict::Denied {
                        code: code.clone(),
                        reason: reason.clone(),
                    },
                    ok: None,
                    output_preview: None,
                });
                scope.policy.denials.fetch_add(1, Ordering::Relaxed);
                return Ok(ToolResult::Error {
                    message: reason,
                    code,
                });
            }
            // 作用域视图对父表递归调用；不 box 会触发 E0733（async 递归需装箱）。
            let result = Box::pin(scope.parent.execute_local_tool(&canonical, args)).await?;
            scope.policy.record(ToolTraceRecord {
                tool: canonical.clone(),
                args: summary,
                verdict: ToolVerdict::Allowed,
                ok: Some(matches!(result, ToolResult::Success { .. })),
                output_preview: Some(result_preview(&result)),
            });
            return Ok(result);
        }
        let canonical = self.resolve_alias(name);
        // 跨面桥接（技能正文单一真源）：正文里写的是网关工具名（`execute_code`
        // / `exec_command` / `publish_artifact` …），桌面端注册名不同。解析必须
        // 发生在**本地派发之前**，否则模型照着技能正文调用只会拿到「工具不存在」。
        //
        // 未登记的名字 `decide` 返回 None，行为与接线前逐字节一致（拼写错误
        // 仍然报「不存在」，不会被这张表静默吞掉）。
        let mut port_args: Option<std::collections::HashMap<String, String>> = None;
        let mut port_notes: Vec<String> = Vec::new();
        let mut dispatch = canonical;
        if let Some(decision) = crate::tools::port_names::decide(canonical, args) {
            match decision {
                crate::tools::port_names::PortDecision::Unavailable { message } => {
                    return Ok(ToolResult::Error {
                        message,
                        code: crate::tools::port_names::CODE_UNAVAILABLE.to_string(),
                    });
                }
                crate::tools::port_names::PortDecision::UnsupportedArg { message } => {
                    return Ok(ToolResult::Error {
                        message,
                        code: crate::tools::port_names::CODE_UNSUPPORTED_ARG.to_string(),
                    });
                }
                crate::tools::port_names::PortDecision::Dispatch {
                    target,
                    args,
                    notes,
                } => {
                    dispatch = target;
                    port_args = Some(args);
                    port_notes = notes;
                }
            }
        }
        let effective_args = port_args.as_ref().unwrap_or(args);
        // 白名单按「调用方写出来的名字」与「实际派发名」双重放行：显式引用技能
        // 工具名的场景（`execute_code`）不该因为桌面端真名不同而被判越权。
        if !self.turn_allows(canonical) && !self.turn_allows(dispatch) {
            return Ok(ToolResult::Error {
                message: format!("工具 {name} 不在本轮显式能力引用的工具白名单内"),
                code: "CAPABILITY_TOOL_DENIED".to_string(),
            });
        }
        let tool = match self.local_tools.get(dispatch) {
            Some(tool) => tool,
            None if port_args.is_some() => {
                // 桥接表指向了没注册的工具 = 注册表装配不完整，必须点名而不是
                // 退化成「工具不存在」让模型自己猜。
                return Ok(ToolResult::Error {
                    message: format!(
                        "跨面桥接：'{canonical}' 在桌面端应派发到 '{dispatch}'，但该工具未注册（注册表装配不完整）"
                    ),
                    code: crate::tools::port_names::CODE_ALIAS_TARGET_MISSING.to_string(),
                });
            }
            None => anyhow::bail!("Tool '{}' not found in local registry", name),
        };
        if let Some(denied) = validate_tool_args(dispatch, &tool.input_schema(), effective_args) {
            return Ok(denied);
        }
        let reliability = self.reliability_handle();
        let scope = ToolExecutionScope::ambient();
        let result = reliability
            .execute_with_policy(name, effective_args, &scope, || async {
                let writes = !crate::tools::reliability::classify_tool(dispatch).is_read_only()
                    || (dispatch == "http_request" && effective_args.get("method").is_some_and(|m| {
                        !matches!(m.to_ascii_uppercase().as_str(), "GET" | "HEAD" | "OPTIONS")
                    }));
                if writes {
                    if let Some(step) = self.plan_step.read().unwrap_or_else(|e| e.into_inner()).as_ref() {
                        step.before_write(dispatch)?;
                    }
                }
                tool.execute(effective_args).await
            })
            .await?;
        Ok(with_port_notes(result, &port_notes))
    }

    /// 获取本地工具数量
    pub fn local_tool_count(&self) -> usize {
        if let Some(scope) = &self.scope {
            return scope
                .parent
                .describe_local_tools()
                .into_iter()
                .filter(|(name, _, _)| scope.policy.allows(name))
                .count();
        }
        self.local_tools
            .keys()
            .filter(|name| self.turn_allows(name))
            .count()
    }

    /// 返回本地工具的描述（名称、描述、输入 schema），供 LLM function calling 构建 `ToolDef`。
    ///
    /// 本地工具通过 `execute_local_tool` 直接调用；此处仅枚举元数据，不触发执行。
    pub fn describe_local_tools(&self) -> Vec<(String, String, serde_json::Value)> {
        if let Some(scope) = &self.scope {
            return scope
                .parent
                .describe_local_tools()
                .into_iter()
                .filter(|(name, _, _)| scope.policy.allows(name))
                .collect();
        }
        // 稳定性优先：`local_tools` 是 HashMap，迭代顺序每个进程随机。工具列表既会
        // 写进 system 的「本轮可调用工具」段，也决定 provider 的 tools 数组顺序；
        // 顺序不稳定会让前缀缓存在重启后整段失效。按名字排序是确定性的。
        let mut items: Vec<(String, String, serde_json::Value)> = self
            .local_tools
            .iter()
            .map(|(name, tool)| {
                (
                    name.clone(),
                    tool.description().to_string(),
                    tool.input_schema(),
                )
            })
            .collect();
        items.sort_by(|a, b| a.0.cmp(&b.0));
        items.retain(|(name, _, _)| self.turn_allows(name));
        items
    }

    /// 返回已接入 MCP 客户端的工具描述（名称、描述、输入 schema），
    /// 供 LLM function calling 构建 `ToolDef`。
    pub fn describe_mcp_tools(&self) -> Vec<(String, String, serde_json::Value)> {
        if self.scope.is_some() {
            return Vec::new();
        }
        let mut items = Vec::new();
        for client in &self.mcp_clients {
            for tool in &client.cached_tools() {
                if !self.mcp_tool_visible(client, &tool.name) {
                    continue;
                }
                // 与派发侧（`McpClient::get_tool`）共用同一清洗函数，二者不得分叉。
                let name = crate::mcp::client::sanitize_mcp_tool_name(&tool.name);
                items.push((name, tool.description.clone(), tool.input_schema.clone()));
            }
        }
        items
    }

    /// 合并本地 + MCP 工具描述（本地/先注册者优先），并返回被遮蔽的工具名。
    ///
    /// 单一事实源：`describe_tools_for_llm` 与 `detect_tool_name_collisions`
    /// 共用本函数，保证「实际广告的集合」与「报告的冲突集合」不分叉。
    fn merge_tool_descriptions(&self) -> (Vec<(String, String, serde_json::Value)>, Vec<String>) {
        let mut merged = self.describe_local_tools();
        let mut seen: HashSet<String> = merged.iter().map(|(n, _, _)| n.clone()).collect();
        let mut shadowed = Vec::new();
        for (name, desc, schema) in self.describe_mcp_tools() {
            if seen.insert(name.clone()) {
                merged.push((name, desc, schema));
            } else {
                // 同名已被本地工具（或先注册的 MCP 工具）占用：确定性「先到先得」，
                // 但必须留下信号，否则被遮蔽的工具会静默消失（D3）。
                shadowed.push(name);
            }
        }
        // MCP 工具顺序取决于客户端/缓存顺序：统一按名字排序，保证同一工具集在
        // 任意进程启动后都产出逐字节一致的工具列表（前缀缓存的前提）。
        merged.sort_by(|a, b| a.0.cmp(&b.0));
        (merged, shadowed)
    }

    /// 返回 LLM function calling 所需的全部工具描述（本地 + 已接入 MCP）。
    /// 名称冲突时本地优先（MCP 同名工具被忽略），并对每个被遮蔽的名字告警。
    pub fn describe_tools_for_llm(&self) -> Vec<(String, String, serde_json::Value)> {
        let (merged, shadowed) = self.merge_tool_descriptions();
        for name in &shadowed {
            tracing::warn!(
                tool = %name,
                "MCP 工具名与已注册工具冲突，已被遮蔽（本地/先注册者优先）"
            );
        }
        merged
    }

    /// 返回 `describe_tools_for_llm` 中被遮蔽（shadowed）的工具名列表。
    ///
    /// 供运维与单测断言冲突确实被检测到——无需捕获日志即可验证。
    pub fn detect_tool_name_collisions(&self) -> Vec<String> {
        self.merge_tool_descriptions().1
    }

    /// 获取 MCP 客户端数量
    pub fn mcp_client_count(&self) -> usize {
        self.mcp_clients.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mcp::client::McpTool;
    use std::collections::HashMap;

    struct MockTool {
        name: String,
        description: String,
        should_fail: bool,
    }

    impl MockTool {
        fn new(name: &str, should_fail: bool) -> Self {
            Self {
                name: name.to_string(),
                description: format!("Mock tool: {}", name),
                should_fail,
            }
        }
    }

    #[async_trait]
    impl ToolExecutor for MockTool {
        fn name(&self) -> &str {
            &self.name
        }

        fn description(&self) -> &str {
            &self.description
        }

        async fn execute(&self, args: &HashMap<String, String>) -> Result<ToolResult> {
            if self.should_fail {
                return Ok(ToolResult::Error {
                    message: "Mock error".to_string(),
                    code: "MOCK_ERROR".to_string(),
                });
            }

            let input = args.get("input").cloned().unwrap_or_default();
            Ok(ToolResult::Success {
                data: format!("{} executed: {}", self.name, input),
                metadata: HashMap::new(),
            })
        }

        fn input_schema(&self) -> serde_json::Value {
            serde_json::json!({
                "type": "object",
                "properties": {
                    "input": {"type": "string"}
                }
            })
        }
    }

    #[test]
    fn test_register_and_list_tools() {
        let mut registry = ToolRegistry::new();

        registry.register_local(Box::new(MockTool::new("tool_a", false)));
        registry.register_local(Box::new(MockTool::new("tool_b", false)));

        let tools = registry.list_tools();
        assert_eq!(tools.len(), 2);
        assert!(tools.contains(&"tool_a".to_string()));
        assert!(tools.contains(&"tool_b".to_string()));
    }

    #[test]
    fn test_has_tool() {
        let mut registry = ToolRegistry::new();
        registry.register_local(Box::new(MockTool::new("my_tool", false)));

        assert!(registry.has_tool("my_tool"));
        assert!(!registry.has_tool("nonexistent"));
    }

    #[test]
    fn test_remove_tool() {
        let mut registry = ToolRegistry::new();
        registry.register_local(Box::new(MockTool::new("tool_to_remove", false)));
        assert!(registry.has_tool("tool_to_remove"));

        registry.remove_tool("tool_to_remove");
        assert!(!registry.has_tool("tool_to_remove"));
    }

    #[test]
    fn test_remove_nonexistent_tool() {
        let mut registry = ToolRegistry::new();
        registry.remove_tool("nonexistent"); // 不应 panic
        assert_eq!(registry.local_tool_count(), 0);
    }

    #[tokio::test]
    async fn test_execute_local_tool_success() {
        let mut registry = ToolRegistry::new();
        registry.register_local(Box::new(MockTool::new("greeter", false)));

        let mut args = HashMap::new();
        args.insert("input".to_string(), "Hello".to_string());

        let result = registry.execute_local_tool("greeter", &args).await.unwrap();
        match result {
            ToolResult::Success { data, .. } => {
                assert_eq!(data, "greeter executed: Hello");
            }
            _ => panic!("Expected Success"),
        }
    }

    #[tokio::test]
    async fn test_execute_local_tool_not_found() {
        let registry = ToolRegistry::new();
        let mut args = HashMap::new();
        args.insert("input".to_string(), "test".to_string());

        let result = registry.execute_local_tool("nonexistent", &args).await;
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn test_execute_local_tool_error() {
        let mut registry = ToolRegistry::new();
        registry.register_local(Box::new(MockTool::new("failing_tool", true)));

        let args = HashMap::new();
        let result = registry
            .execute_local_tool("failing_tool", &args)
            .await
            .unwrap();
        match result {
            ToolResult::Error { message, code } => {
                assert_eq!(message, "Mock error");
                assert_eq!(code, "MOCK_ERROR");
            }
            _ => panic!("Expected Error"),
        }
    }

    #[test]
    fn test_empty_registry() {
        let registry = ToolRegistry::new();
        assert_eq!(registry.local_tool_count(), 0);
        assert_eq!(registry.mcp_client_count(), 0);
        assert!(registry.list_tools().is_empty());
        assert!(!registry.has_tool("anything"));
    }

    #[test]
    fn test_describe_local_tools() {
        let mut registry = ToolRegistry::new();
        registry.register_local(Box::new(MockTool::new("tool_a", false)));
        let descs = registry.describe_local_tools();
        assert_eq!(descs.len(), 1);
        assert_eq!(descs[0].0, "tool_a");
        assert!(descs[0].1.contains("Mock tool"));
        assert_eq!(descs[0].2["type"], "object");
    }

    #[test]
    fn test_add_mcp_client() {
        let mut registry = ToolRegistry::new();
        let client = Arc::new(McpClient::new("http://localhost:8080"));
        registry.add_mcp_client(client);
        assert_eq!(registry.mcp_client_count(), 1);
    }

    #[test]
    fn test_tool_executor_input_schema() {
        let tool = MockTool::new("schema_test", false);
        let schema = tool.input_schema();
        assert_eq!(schema["type"], "object");
        assert!(schema["properties"]["input"].is_object());
    }

    #[test]
    fn test_get_tool_local_returns_none() {
        let mut registry = ToolRegistry::new();
        registry.register_local(Box::new(MockTool::new("local", false)));
        // 本地工具通过 execute_local_tool 调用，get_tool 返回 None
        assert!(registry.get_tool("local").is_none());
    }

    #[test]
    fn test_list_tools_with_mcp_cache() {
        let mut registry = ToolRegistry::new();
        registry.register_local(Box::new(MockTool::new("local", false)));
        let client = McpClient::new("http://localhost:8080");
        client.replace_cached_tools(vec![McpTool {
            name: "remote".to_string(),
            description: "remote desc".to_string(),
            input_schema: serde_json::json!({}),
        }]);
        registry.add_mcp_client(Arc::new(client));

        let tools = registry.list_tools();
        assert_eq!(tools, vec!["local".to_string(), "remote".to_string()]);

        let tools2 = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(registry.list_tools_async())
            .unwrap();
        assert_eq!(tools2, vec!["local".to_string(), "remote".to_string()]);
    }

    #[tokio::test]
    async fn test_mcp_tool_executor_via_cache() {
        let mut registry = ToolRegistry::new();
        let client = McpClient::new("http://localhost:8080");
        client.replace_cached_tools(vec![McpTool {
            name: "remote_tool".to_string(),
            description: "remote desc".to_string(),
            input_schema: serde_json::json!({"type": "object"}),
        }]);
        registry.add_mcp_client(Arc::new(client));

        assert!(registry.has_tool("remote_tool"));
        let tool = registry.get_tool("remote_tool").unwrap();
        assert_eq!(tool.name(), "remote_tool");
        assert_eq!(tool.description(), "remote desc");
        assert_eq!(tool.input_schema()["type"], "object");

        // 调用远端工具：本地无服务 → 连接失败
        let result = tool.execute(&HashMap::new()).await;
        assert!(result.is_err());
    }

    #[test]
    fn test_list_tools_dedup() {
        let mut registry = ToolRegistry::new();
        registry.register_local(Box::new(MockTool::new("dup", false)));
        let client = McpClient::new("http://localhost:8080");
        client.replace_cached_tools(vec![McpTool {
            name: "dup".to_string(),
            description: "".to_string(),
            input_schema: serde_json::Value::Null,
        }]);
        registry.add_mcp_client(Arc::new(client));
        let tools = registry.list_tools();
        assert_eq!(tools.len(), 1);
    }

    #[test]
    fn test_describe_tools_for_llm_merges_mcp() {
        let mut registry = ToolRegistry::new();
        registry.register_local(Box::new(MockTool::new("local_a", false)));
        let client = McpClient::new("http://localhost:8080");
        client.replace_cached_tools(vec![McpTool {
            name: "remote_b".to_string(),
            description: "remote desc".to_string(),
            input_schema: serde_json::json!({"type": "object"}),
        }]);
        registry.add_mcp_client(Arc::new(client));

        let all = registry.describe_tools_for_llm();
        let names: Vec<&String> = all.iter().map(|(n, _, _)| n).collect();
        assert!(names.contains(&&"local_a".to_string()));
        assert!(names.contains(&&"remote_b".to_string()));
    }

    #[test]
    fn test_describe_tools_for_llm_local_wins_on_collision() {
        let mut registry = ToolRegistry::new();
        registry.register_local(Box::new(MockTool::new("dup", false)));
        let client = McpClient::new("http://localhost:8080");
        client.replace_cached_tools(vec![McpTool {
            name: "dup".to_string(),
            description: "remote desc".to_string(),
            input_schema: serde_json::Value::Null,
        }]);
        registry.add_mcp_client(Arc::new(client));

        let all = registry.describe_tools_for_llm();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].1, "Mock tool: dup"); // 本地描述优先
    }

    /// D3：本地工具与 MCP 工具同名时，冲突必须被检测到（可单测，无需捕获日志）。
    #[test]
    fn test_describe_tools_detects_local_mcp_collision() {
        let mut registry = ToolRegistry::new();
        registry.register_local(Box::new(MockTool::new("dup", false)));
        let client = McpClient::new("http://localhost:8080");
        client.replace_cached_tools(vec![
            McpTool {
                name: "dup".to_string(),
                description: "remote desc".to_string(),
                input_schema: serde_json::Value::Null,
            },
            McpTool {
                name: "unique".to_string(),
                description: "remote unique".to_string(),
                input_schema: serde_json::Value::Null,
            },
        ]);
        registry.add_mcp_client(Arc::new(client));

        assert_eq!(
            registry.detect_tool_name_collisions(),
            vec!["dup".to_string()]
        );

        // 解析仍确定：本地胜出、唯一的 MCP 工具保留。
        let all = registry.describe_tools_for_llm();
        assert_eq!(all.len(), 2);
        assert!(all
            .iter()
            .any(|(n, d, _)| n == "dup" && d == "Mock tool: dup"));
        assert!(all.iter().any(|(n, _, _)| n == "unique"));
    }

    /// D3：两个 MCP server 暴露同名工具时，第二个被遮蔽并上报冲突。
    #[test]
    fn test_describe_tools_detects_cross_server_collision() {
        let mut registry = ToolRegistry::new();
        for url in ["http://a:1", "http://b:1"] {
            let client = McpClient::new(url);
            client.replace_cached_tools(vec![McpTool {
                name: "shared".to_string(),
                description: format!("from {url}"),
                input_schema: serde_json::Value::Null,
            }]);
            registry.add_mcp_client(Arc::new(client));
        }

        assert_eq!(
            registry.detect_tool_name_collisions(),
            vec!["shared".to_string()]
        );
        assert_eq!(registry.describe_tools_for_llm().len(), 1);
    }

    /// D3：无冲突时冲突列表为空（回归守卫，防止误报）。
    #[test]
    fn test_describe_tools_no_collision() {
        let mut registry = ToolRegistry::new();
        registry.register_local(Box::new(MockTool::new("local_a", false)));
        let client = McpClient::new("http://localhost:8080");
        client.replace_cached_tools(vec![McpTool {
            name: "remote_b".to_string(),
            description: "remote desc".to_string(),
            input_schema: serde_json::json!({}),
        }]);
        registry.add_mcp_client(Arc::new(client));

        assert!(registry.detect_tool_name_collisions().is_empty());
    }

    /* ── #72 单调性守卫：覆盖 / 移除路径与跨面不变量 ─────────────────── */

    fn mock_with_desc(name: &str, description: &str) -> MockTool {
        MockTool {
            name: name.to_string(),
            description: description.to_string(),
            should_fail: false,
        }
    }

    fn visible_names(registry: &ToolRegistry) -> std::collections::BTreeSet<String> {
        registry
            .describe_tools_for_llm()
            .into_iter()
            .map(|(n, _, _)| n)
            .collect()
    }

    /// append-only 守卫：同名 `register_local` 不得覆盖原定义，且必须记账可查。
    #[test]
    fn duplicate_register_local_is_rejected_and_keeps_original() {
        let mut registry = ToolRegistry::new();
        registry.register_local(Box::new(mock_with_desc("dup", "原始定义")));
        registry.register_local(Box::new(mock_with_desc("dup", "静默替代品")));

        let all = registry.describe_tools_for_llm();
        assert_eq!(all.len(), 1, "同名注册不得增加条目");
        assert_eq!(all[0].1, "原始定义", "原定义必须保留，不得被静默覆盖");

        let rejections = registry.overwrite_rejections();
        assert_eq!(rejections.len(), 1);
        assert_eq!(rejections[0].name, "dup");
        assert_eq!(rejections[0].previous, "原始定义");
        assert_eq!(rejections[0].incoming, "静默替代品");
        // 被拒的替代者没有进入显式台账：两条路径不得混用。
        assert!(registry.declared_overwrites().is_empty());
    }

    #[tokio::test]
    async fn rejected_sanitized_collision_does_not_leave_a_dispatch_alias() {
        let mut registry = ToolRegistry::new();
        registry.register_local(Box::new(mock_with_desc("a.b", "原始定义")));
        registry.register_local(Box::new(mock_with_desc("a/b", "被拒的替代者")));

        assert_eq!(registry.overwrite_rejections().len(), 1);
        assert!(
            !registry.legacy_aliases().contains_key("a/b"),
            "被拒绝的注册不得获得指向原工具的别名"
        );
        assert!(
            registry.execute_local_tool("a/b", &HashMap::new()).await.is_err(),
            "被拒绝的名字不得继续派发原工具"
        );
        assert!(registry.execute_local_tool("a.b", &HashMap::new()).await.is_ok());
    }

    /// 显式覆盖入口：`replace_local` 才允许顶掉既有定义，且覆盖进声明台账。
    #[test]
    fn replace_local_is_the_declared_overwrite_path() {
        let mut registry = ToolRegistry::new();
        registry.register_local(Box::new(mock_with_desc("dup", "原始定义")));
        assert!(
            registry.replace_local(Box::new(mock_with_desc("dup", "已声明意图的替代"))),
            "替换既有定义必须返回 true"
        );

        let all = registry.describe_tools_for_llm();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].1, "已声明意图的替代");
        assert_eq!(registry.declared_overwrites().len(), 1);
        assert_eq!(registry.declared_overwrites()[0].previous, "原始定义");
        assert!(registry.overwrite_rejections().is_empty());
        // 覆盖不改集合大小：单调性守卫只管「静默」，不管「声明后的替换」。
        assert!(registry.recorded_removals().is_empty());
    }

    /// 接入期判重：同一 MCP 端点重复 add 必须被拒并记账（不双倍推入合并面）。
    #[test]
    fn add_mcp_client_rejects_duplicate_endpoint() {
        let mut registry = ToolRegistry::new();
        let client = McpClient::new("http://localhost:8080");
        client.replace_cached_tools(vec![McpTool {
            name: "remote".to_string(),
            description: "desc".to_string(),
            input_schema: serde_json::Value::Null,
        }]);
        let client = Arc::new(client);
        registry.add_mcp_client(client.clone());
        registry.add_mcp_client(client); // 同端点重复接入

        assert_eq!(registry.mcp_client_count(), 1, "重复端点不得双倍接入");
        assert_eq!(registry.rejected_mcp_endpoints().len(), 1);
        let expected: std::collections::BTreeSet<String> =
            ["remote".to_string()].into_iter().collect();
        assert_eq!(visible_names(&registry), expected);
    }

    /// 移除台账：每次真实移除都可对账；移除不存在项不产生账。
    #[test]
    fn removal_ledger_accounts_every_removal() {
        let mut registry = ToolRegistry::new();
        registry.register_local(Box::new(mock_with_desc("t1", "desc t1")));
        assert!(!registry.remove_local("nonexistent"), "移除不存在项应返回 false");
        assert!(registry.recorded_removals().is_empty(), "无移除不得有账");

        assert!(registry.remove_local("t1"));
        let ledger = registry.recorded_removals();
        assert_eq!(ledger.len(), 1);
        assert_eq!(ledger[0].name, "t1");
        assert_eq!(ledger[0].previous_description, "desc t1");

        // remove_tool 与 remove_local 同一台账（不存在绕过记账的第二移除口）。
        registry.register_local(Box::new(mock_with_desc("t2", "desc t2")));
        registry.remove_tool("t2");
        assert_eq!(registry.recorded_removals().len(), 2);
        assert_eq!(registry.recorded_removals()[1].name, "t2");
    }

    /// **跨面不变量（#72 验收核心）**：schema 面与 mcp 面都不得静默减少可见工具集 ——
    /// 任何收缩必须与移除台账一一对应；未声明的覆盖/重复接入尝试不得改变任何一面。
    ///
    /// 与既有同族门对齐：`agent/tool_schema.rs`（只增不减 + insert-only）、
    /// `plugins/slot.rs`（append-only）、`mode/anchoring.rs`、`orchestration/mod.rs`
    /// （锚定扩展单调）。`tool_schema.rs:204-206` 的「目录收缩 → 面收缩」是
    /// **文档化的合法例外**，本测试同时验证它只经台账可对账的路径发生。
    #[test]
    fn tool_surface_never_shrinks_silently_across_schema_and_mcp_faces() {
        use crate::agent::tool_schema::SessionToolFace;
        use crate::mode::ModeKind;
        use crate::model::llm::ToolDef;
        use std::collections::BTreeSet;

        let defs_of = |registry: &ToolRegistry| -> Vec<ToolDef> {
            registry
                .describe_tools_for_llm()
                .into_iter()
                .map(|(name, description, parameters)| ToolDef {
                    name,
                    description,
                    parameters,
                })
                .collect()
        };

        // —— 装配：2 本地 + 1 个带 2 工具的 MCP 端点 ——
        let mut registry = ToolRegistry::new();
        registry.register_local(Box::new(mock_with_desc("a", "local a")));
        registry.register_local(Box::new(mock_with_desc("b", "local b")));
        let client = McpClient::new("http://mcp:1");
        client.replace_cached_tools(vec![
            McpTool {
                name: "c".to_string(),
                description: "remote c".to_string(),
                input_schema: serde_json::Value::Null,
            },
            McpTool {
                name: "d".to_string(),
                description: "remote d".to_string(),
                input_schema: serde_json::Value::Null,
            },
        ]);
        let client = Arc::new(client);
        registry.add_mcp_client(client.clone());

        let before: BTreeSet<String> = visible_names(&registry);
        let expected_before: BTreeSet<String> = ["a", "b", "c", "d"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(before, expected_before, "基线 mcp 面");
        // schema 面（窄目录 → 全量暴露）：与 mcp 面同一集合。
        let mut face = SessionToolFace::bootstrap(defs_of(&registry), ModeKind::Agent);
        let face_names: BTreeSet<String> =
            face.active_tools().into_iter().map(|t| t.name).collect();
        assert_eq!(face_names, before, "基线 schema 面应与 mcp 面一致");

        // —— ① 静默覆盖尝试：两面都不得变 ——
        registry.register_local(Box::new(mock_with_desc("a", "替代品")));
        assert_eq!(visible_names(&registry), before, "mcp 面不得因覆盖尝试而变");
        let face_attempt_names: BTreeSet<String> = SessionToolFace::bootstrap(
            defs_of(&registry),
            ModeKind::Agent,
        )
        .active_tools()
        .into_iter()
        .map(|t| t.name)
        .collect();
        assert_eq!(
            face_attempt_names, face_names,
            "schema 面不得因覆盖尝试而变"
        );

        // —— ② 重复接入同一 MCP 端点：两面都不得变 ——
        registry.add_mcp_client(client);
        assert_eq!(visible_names(&registry), before);
        assert_eq!(registry.mcp_client_count(), 1);

        // —— ③ 显式移除：允许收缩，但每个收缩名必须在台账 ——
        registry.remove_local("b");
        let after = visible_names(&registry);
        let shrink: BTreeSet<String> = before.difference(&after).cloned().collect();
        let ledger: BTreeSet<String> = registry
            .recorded_removals()
            .iter()
            .map(|r| r.name.clone())
            .collect();
        let expected_shrink: BTreeSet<String> = ["b".to_string()].into_iter().collect();
        assert_eq!(shrink, expected_shrink);
        assert!(
            shrink.iter().all(|n| ledger.contains(n)),
            "跨面不变量被破坏：存在无台账记录的收缩 {shrink:?} ⊄ {ledger:?}"
        );

        // schema 面走文档化例外路径（tool_schema.rs:204-206）跟进目录收缩，
        // 收缩同样只可由台账解释。
        face.reconcile(defs_of(&registry), ModeKind::Agent);
        let face_now: BTreeSet<String> =
            face.active_tools().into_iter().map(|t| t.name).collect();
        assert_eq!(face_now, after, "reconcile 后 schema 面应与 mcp 面一致");
        let face_shrink: BTreeSet<String> =
            face_names.difference(&face_now).cloned().collect();
        assert!(
            face_shrink.iter().all(|n| ledger.contains(n)),
            "schema 面存在无账可查的静默收缩: {face_shrink:?}"
        );
    }

    /* ── 工具失败防线接线守卫 ─────────────────────────────────────────── */

    struct FlakyTool {
        name: &'static str,
        calls: Arc<std::sync::atomic::AtomicUsize>,
        fail_first: bool,
    }

    #[async_trait]
    impl ToolExecutor for FlakyTool {
        fn name(&self) -> &str {
            self.name
        }

        fn description(&self) -> &str {
            "flaky mock"
        }

        async fn execute(&self, _args: &HashMap<String, String>) -> Result<ToolResult> {
            let n = self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            if self.fail_first && n == 0 {
                return Ok(ToolResult::Error {
                    code: "TIMEOUT".to_string(),
                    message: "瞬时失败".to_string(),
                });
            }
            Ok(ToolResult::Success {
                data: format!("ok-{n}"),
                metadata: HashMap::new(),
            })
        }

        fn input_schema(&self) -> serde_json::Value {
            serde_json::json!({"type": "object"})
        }
    }

    /* ── 参数契约校验（required / enum） ─────────────────────────────── */

    struct SchemaTool {
        calls: Arc<std::sync::atomic::AtomicUsize>,
    }

    #[async_trait]
    impl ToolExecutor for SchemaTool {
        fn name(&self) -> &str {
            "schema_tool"
        }

        fn description(&self) -> &str {
            "schema 校验用 mock"
        }

        async fn execute(&self, _args: &HashMap<String, String>) -> Result<ToolResult> {
            self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok(ToolResult::Success {
                data: "executed".to_string(),
                metadata: HashMap::new(),
            })
        }

        fn input_schema(&self) -> serde_json::Value {
            serde_json::json!({
                "type": "object",
                "properties": {
                    "action": {"type": "string", "enum": ["get", "set"]},
                    "path": {"type": "string"},
                    "count": {"type": "integer"},
                    "ratio": {"type": "number"},
                    "flag": {"type": "boolean"},
                    "payload": {"type": "object"}
                },
                "required": ["path"]
            })
        }
    }

    fn schema_registry() -> (ToolRegistry, Arc<std::sync::atomic::AtomicUsize>) {
        let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let mut registry = ToolRegistry::new();
        registry.register_local(Box::new(SchemaTool {
            calls: Arc::clone(&calls),
        }));
        (registry, calls)
    }

    #[tokio::test]
    async fn missing_required_args_are_rejected_before_execution() {
        let (registry, calls) = schema_registry();
        let r = registry
            .execute_local_tool("schema_tool", &HashMap::new())
            .await
            .unwrap();
        match r {
            ToolResult::Error { code, message } => {
                assert_eq!(code, "INVALID_PARAMS");
                assert!(message.contains("path"), "必须报出缺失字段名: {message}");
            }
            other => panic!("缺参必须被拒，实际: {other:?}"),
        }
        assert_eq!(
            calls.load(std::sync::atomic::Ordering::SeqCst),
            0,
            "被拒调用不得进入工具主体"
        );
    }

    #[tokio::test]
    async fn invalid_enum_value_is_rejected_but_case_insensitive_value_passes() {
        let (registry, calls) = schema_registry();
        let mut bad = HashMap::new();
        bad.insert("path".to_string(), "a.rs".to_string());
        bad.insert("action".to_string(), "delete".to_string());
        match registry.execute_local_tool("schema_tool", &bad).await.unwrap() {
            ToolResult::Error { code, message } => {
                assert_eq!(code, "INVALID_PARAMS");
                assert!(message.contains("get | set"), "{message}");
            }
            other => panic!("非法枚举必须被拒，实际: {other:?}"),
        }
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 0);

        let mut ok = HashMap::new();
        ok.insert("path".to_string(), "a.rs".to_string());
        ok.insert("action".to_string(), "SET".to_string());
        assert!(registry
            .execute_local_tool("schema_tool", &ok)
            .await
            .unwrap()
            .is_success());
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn invalid_scalar_types_are_rejected_before_execution() {
        let (registry, calls) = schema_registry();
        for (key, value, expected) in [
            ("count", "many", "integer"),
            ("ratio", "NaN", "number"),
            ("flag", "maybe", "boolean"),
            ("payload", "{not json}", "object"),
        ] {
            let mut args = HashMap::new();
            args.insert("path".to_string(), "a.rs".to_string());
            args.insert(key.to_string(), value.to_string());
            match registry.execute_local_tool("schema_tool", &args).await.unwrap() {
                ToolResult::Error { code, message } => {
                    assert_eq!(code, crate::tools::error_codes::INVALID_PARAMS);
                    assert!(message.contains(key), "必须点名字段: {message}");
                    assert!(message.contains(expected), "必须报出期望类型: {message}");
                }
                other => panic!("{key}={value} 必须被拒，实际: {other:?}"),
            }
        }
        assert_eq!(
            calls.load(std::sync::atomic::Ordering::SeqCst),
            0,
            "类型不匹配不得进入工具主体"
        );
    }

    #[tokio::test]
    async fn valid_scalar_and_json_text_types_pass_prevalidation() {
        let (registry, calls) = schema_registry();
        let mut args = HashMap::new();
        args.insert("path".to_string(), "a.rs".to_string());
        args.insert("count".to_string(), "3".to_string());
        args.insert("ratio".to_string(), "0.5".to_string());
        args.insert("flag".to_string(), "YES".to_string());
        args.insert("payload".to_string(), "{\"k\":1}".to_string());
        assert!(registry
            .execute_local_tool("schema_tool", &args)
            .await
            .unwrap()
            .is_success());
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1);
    }

    fn enabled_reliability() -> Arc<crate::tools::reliability::ToolReliability> {
        Arc::new(crate::tools::reliability::ToolReliability::new(
            crate::tools::reliability::ReliabilityConfig {
                enabled: true,
                retry_backoff: std::time::Duration::ZERO,
                ..Default::default()
            },
        ))
    }

    /// 接线守卫：`execute_local_tool` 必须真的经过失败防线（只读工具可重试）。
    #[tokio::test]
    async fn execute_local_tool_routes_through_failure_policy() {
        let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let reliability = enabled_reliability();
        let mut registry = ToolRegistry::new().with_reliability(reliability.clone());
        registry.register_local(Box::new(FlakyTool {
            name: "read_file",
            calls: Arc::clone(&calls),
            fail_first: true,
        }));

        let result = registry
            .execute_local_tool("read_file", &HashMap::new())
            .await
            .unwrap();
        assert!(result.is_success(), "第二次尝试应成功: {result:?}");
        assert_eq!(
            calls.load(std::sync::atomic::Ordering::SeqCst),
            2,
            "失败防线必须真的重试只读工具"
        );
        assert!(reliability
            .events()
            .iter()
            .any(|e| e.kind == crate::tools::reliability::ReliabilityEventKind::RetryScheduled));
    }

    /// 接线守卫：写工具成功后进账本，同参数再次调用不得重复执行。
    #[tokio::test]
    async fn execute_local_tool_reuses_completed_idempotent_write() {
        let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let reliability = enabled_reliability();
        let mut registry = ToolRegistry::new().with_reliability(reliability);
        registry.register_local(Box::new(FlakyTool {
            name: "write_file",
            calls: Arc::clone(&calls),
            fail_first: false,
        }));
        let mut args = HashMap::new();
        args.insert("path".to_string(), "out.txt".to_string());

        let _first = registry
            .execute_local_tool("write_file", &args)
            .await
            .unwrap();
        let second = registry
            .execute_local_tool("write_file", &args)
            .await
            .unwrap();
        assert_eq!(second.data(), Some("ok-0"), "应复用账本结果");
        assert_eq!(
            calls.load(std::sync::atomic::Ordering::SeqCst),
            1,
            "幂等命中不得重复执行"
        );
    }
}

/// 编队硬隔离：scoped 注册表必须在**执行前**拒绝白名单外 / 越界的写工具。
#[cfg(test)]
mod scope_tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    struct CountingWriteTool {
        hits: Arc<AtomicU32>,
    }

    #[async_trait]
    impl ToolExecutor for CountingWriteTool {
        fn name(&self) -> &str {
            "write_file"
        }

        fn description(&self) -> &str {
            "计数写工具（用于证明拒绝发生在执行前）"
        }

        async fn execute(&self, _args: &HashMap<String, String>) -> Result<ToolResult> {
            self.hits.fetch_add(1, Ordering::SeqCst);
            Ok(ToolResult::Success {
                data: "wrote".to_string(),
                metadata: HashMap::new(),
            })
        }

        fn input_schema(&self) -> serde_json::Value {
            serde_json::json!({"type":"object","properties":{"path":{"type":"string"}}})
        }
    }

    fn write_args(path: &str) -> HashMap<String, String> {
        [("path".to_string(), path.to_string())]
            .into_iter()
            .collect()
    }

    fn parent(hits: Arc<AtomicU32>) -> Arc<ToolRegistry> {
        let mut registry = ToolRegistry::new();
        registry.register_local(Box::new(CountingWriteTool { hits }));
        Arc::new(registry)
    }

    #[test]
    fn scoped_view_does_not_advertise_mcp_tools_it_cannot_dispatch() {
        let mut parent = ToolRegistry::new();
        let client = McpClient::new("http://localhost:8080");
        client.replace_cached_tools(vec![crate::mcp::client::McpTool {
            name: "remote".to_string(),
            description: "undispatchable in scope".to_string(),
            input_schema: serde_json::json!({"type":"object"}),
        }]);
        parent.add_mcp_client(Arc::new(client));
        let policy = Arc::new(ToolAccessPolicy::new(["remote".to_string()], true, None));
        let scoped = ToolRegistry::scoped(Arc::new(parent), policy, ".");

        assert!(scoped.list_tools().is_empty());
        assert!(scoped.catalog().is_empty());
        assert!(scoped.describe_mcp_tools().is_empty());
        assert!(scoped.describe_tools_for_llm().is_empty());
    }

    #[tokio::test]
    async fn non_whitelisted_tool_is_denied_before_execution() {
        let hits = Arc::new(AtomicU32::new(0));
        let policy = Arc::new(ToolAccessPolicy::new(["read_file".to_string()], true, None));
        let scoped = ToolRegistry::scoped(parent(hits.clone()), policy.clone(), ".");
        let result = scoped
            .execute_local_tool("write_file", &write_args("a.txt"))
            .await
            .unwrap();
        match result {
            ToolResult::Error { code, .. } => assert_eq!(code, "SCOPE_TOOL_DENIED"),
            other => panic!("必须在执行前拒绝，实际 {other:?}"),
        }
        assert_eq!(hits.load(Ordering::SeqCst), 0, "工具本体不得被调用");
        assert_eq!(policy.denials(), 1);
    }

    #[tokio::test]
    async fn write_outside_territory_is_denied_before_execution() {
        let hits = Arc::new(AtomicU32::new(0));
        let dir = std::env::temp_dir().join(format!("marg-scope-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(dir.join("allowed")).unwrap();
        let root = crate::tools::fs_path::safe_resolve(&dir, "allowed").unwrap();
        let policy = Arc::new(ToolAccessPolicy::new(
            ["write_file".to_string()],
            false,
            Some(root),
        ));
        let scoped = ToolRegistry::scoped(parent(hits.clone()), policy.clone(), dir.clone());
        let result = scoped
            .execute_local_tool("write_file", &write_args("outside.txt"))
            .await
            .unwrap();
        match result {
            ToolResult::Error { code, .. } => assert_eq!(code, "SCOPE_TERRITORY_VIOLATION"),
            other => panic!("越界写必须在执行前拒绝，实际 {other:?}"),
        }
        assert_eq!(hits.load(Ordering::SeqCst), 0);
        assert_eq!(policy.denials(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn allowed_tool_without_path_is_denied_for_write_scope() {
        let hits = Arc::new(AtomicU32::new(0));
        let policy = Arc::new(ToolAccessPolicy::new(
            ["write_file".to_string()],
            false,
            Some(std::env::temp_dir()),
        ));
        let scoped = ToolRegistry::scoped(parent(hits.clone()), policy, ".");
        let result = scoped
            .execute_local_tool("write_file", &HashMap::new())
            .await
            .unwrap();
        match result {
            ToolResult::Error { code, .. } => assert_eq!(code, "SCOPE_NO_PATH"),
            other => panic!("无路径的写必须拒绝，实际 {other:?}"),
        }
        assert_eq!(hits.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn turn_allowlist_filters_advertising_and_denies_before_execution() {
        let hits = Arc::new(AtomicU32::new(0));
        let registry = parent(hits.clone());
        registry.set_turn_allowed_tools(Some(BTreeSet::from(["write_file".to_string()])));
        assert_eq!(registry.describe_local_tools().len(), 1);

        registry.set_turn_allowed_tools(Some(BTreeSet::from(["read_file".to_string()])));
        assert!(registry.describe_local_tools().is_empty());
        let result = registry
            .execute_local_tool("write_file", &write_args("blocked.txt"))
            .await
            .unwrap();
        match result {
            ToolResult::Error { code, .. } => assert_eq!(code, "CAPABILITY_TOOL_DENIED"),
            other => panic!("白名单外工具必须在执行前拒绝，实际 {other:?}"),
        }
        assert_eq!(hits.load(Ordering::SeqCst), 0, "被拒绝的工具本体不得执行");
    }
}
