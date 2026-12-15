//! 审批策略矩阵（工具 → 参数模式 → 审批等级）
//!
//! # 为什么需要
//!
//! 此前「要不要弹审批卡」散落在 [`crate::agent::tool_cycle`] 的启发式判定里
//! （`intent.high_risk || intent.destructive || intent.irreversible || desktop`），
//! 既不可查询、也无法解释「这条为什么被拦」，更没有「无人值守」这一档。
//! 本模块把判定收口成**一张可枚举、可解释的规则表**：
//!
//! | 层 | 匹配面 | 说明 |
//! |---|---|---|
//! | [`RuleLayer::Tool`] | 工具名（`*` 通配） | 「这个工具默认什么等级」 |
//! | [`RuleLayer::Args`] | 工具名 + 参数模式 | 「同一工具，带什么参数要升级」 |
//! | [`RuleLayer::Unattended`] | 运行上下文（无人值守 / 白名单开关） | 「没人盯着时怎么处理」 |
//!
//! # 裁决纪律（fail-closed）
//!
//! - **优先级**：`deny > ask > allow`。任何一条 deny 命中都压过 allow。
//! - **未命中默认 ask**：规则表没覆盖到的工具＝无法证明安全，必须问人。
//! - **无人值守只升级、不降级**：白名单只能把「本可放行的只读/幂等」保持为 allow，
//!   **不能**把 ask/deny 降成 allow；白名单关闭后一律 ask。
//! - 超时 / 非交互 / 侧车离线仍由 [`crate::guard::gateway::ApprovalGate`] 判 DENY，
//!   本模块不参与、也不改写这三条既有语义。

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// 跨领地写规则的 id（参数层命中）。
///
/// 它虽然写在规则表里，但**不是可裁决的审批项**：真正的墙在路径解析层，
/// 越界路径无论是否获批都会失败。因此调用方必须把它当「规则禁止」，
/// 而不是「等人点头」——见 [`WORKSPACE_BOUNDARY_CODE`]。
pub const CROSS_TERRITORY_RULE: &str = "args.cross-territory-write";

/// 工作区边界规则命中的错误码。
///
/// 单独立码（不复用 `APPROVAL_DENIED` / `APPROVAL_UNAVAILABLE`）：
/// - `APPROVAL_DENIED` = 用户否决；
/// - `APPROVAL_UNAVAILABLE` = 没有审批通道（等人）；
/// - 本码 = **规则禁止**，换审批通道、获批、提权都无效。
pub const WORKSPACE_BOUNDARY_CODE: &str = "WORKSPACE_BOUNDARY_DENIED";

/// 审批等级（规则表的第三段）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ApprovalLevel {
    /// 放行，不打断
    Allow,
    /// 需人工确认（有宿主时挂起审批卡；无宿主按 fail-closed 拒绝）
    Ask,
    /// 直接拒绝（连确认卡都不给）
    Deny,
}

impl ApprovalLevel {
    /// 稳定 wire 值。
    pub fn as_str(self) -> &'static str {
        match self {
            ApprovalLevel::Allow => "allow",
            ApprovalLevel::Ask => "ask",
            ApprovalLevel::Deny => "deny",
        }
    }

    /// 组合优先级：deny > ask > allow。
    fn weight(self) -> u8 {
        match self {
            ApprovalLevel::Allow => 0,
            ApprovalLevel::Ask => 1,
            ApprovalLevel::Deny => 2,
        }
    }
}

/// 规则所在层
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuleLayer {
    /// 第一段：只看工具名
    Tool,
    /// 第二段：工具名 + 参数模式
    Args,
    /// 第三段：无人值守上下文
    Unattended,
}

/// 参数匹配器（声明式，不在执行路径里写 `if`）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ArgMatch {
    /// 任一键存在，且其字符串化值匹配 glob
    ValueGlob {
        /// 参数键
        keys: Vec<String>,
        /// glob 模式（`*` 通配）
        pattern: String,
    },
    /// 任一键的字符串化值属于给定集合（大小写不敏感；动作级分档用）
    ValueIn {
        /// 参数键
        keys: Vec<String>,
        /// 允许的值集合
        values: Vec<String>,
    },
    /// 任一键存在且为真（`true` / `"true"` / `"yes"` / `"1"` / `"force"` / `1`）
    Truthy {
        /// 参数键
        keys: Vec<String>,
    },
    /// 任一键是数组且元素数 > 1
    Multi {
        /// 参数键
        keys: Vec<String>,
    },
    /// 任一键的命令串含破坏性 token（词表与 `tool_intent` 同源）
    DestructiveCommand {
        /// 参数键
        keys: Vec<String>,
    },
    /// 任一键的路径越出工作区（绝对路径 / `..` / 不在工作区根内）
    PathOutsideWorkspace {
        /// 参数键
        keys: Vec<String>,
    },
}

/// 一条审批规则
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ApprovalRule {
    /// 稳定规则 id（事件与快照里原样上报，用于「为什么被拦」溯源）
    pub id: String,
    /// 所在层
    pub layer: RuleLayer,
    /// 工具名模式（大小写不敏感，`*` 通配）
    pub tool: String,
    /// 参数模式；`None` 表示只看工具名
    #[serde(skip_serializing_if = "Option::is_none")]
    pub arg: Option<ArgMatch>,
    /// 命中后的等级
    pub level: ApprovalLevel,
    /// 人类可读解释
    pub reason: String,
    /// 仅无人值守层生效的规则（基础匹配时跳过）
    #[serde(default)]
    pub unattended_only: bool,
}

impl ApprovalRule {
    fn tool_only(id: &str, tool: &str, level: ApprovalLevel, reason: &str) -> Self {
        Self {
            id: id.to_string(),
            layer: RuleLayer::Tool,
            tool: tool.to_string(),
            arg: None,
            level,
            reason: reason.to_string(),
            unattended_only: false,
        }
    }

    fn with_arg(id: &str, tool: &str, arg: ArgMatch, level: ApprovalLevel, reason: &str) -> Self {
        Self {
            id: id.to_string(),
            layer: RuleLayer::Args,
            tool: tool.to_string(),
            arg: Some(arg),
            level,
            reason: reason.to_string(),
            unattended_only: false,
        }
    }
}

/// 一次裁决的输入
#[derive(Debug, Clone)]
pub struct ApprovalInput<'a> {
    /// 工具名
    pub tool: &'a str,
    /// 工具参数（JSON 对象）
    pub args: &'a Value,
    /// 是否无人值守运行（routine / webhook / 团队节点等无人逐个确认的场景）
    pub unattended: bool,
    /// 工作区根；`None` 时任何绝对路径都按「跨领地」处理（fail-closed）
    pub workspace: Option<&'a Path>,
}

impl<'a> ApprovalInput<'a> {
    /// 便捷构造：只给工具与参数（交互场景、无工作区）。
    pub fn new(tool: &'a str, args: &'a Value) -> Self {
        Self {
            tool,
            args,
            unattended: false,
            workspace: None,
        }
    }
}

/// 裁决结论（含「为什么」）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PolicyDecision {
    /// 等级
    pub level: ApprovalLevel,
    /// 是否命中规则（`false` = 未命中，按 fail-closed 默认 ask）
    pub hit: bool,
    /// 命中规则 id（未命中为 `None`）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rule: Option<String>,
    /// 命中层
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layer: Option<RuleLayer>,
    /// 解释（可直接展示给用户，也可写进审计）
    pub reason: String,
}

impl PolicyDecision {
    fn default_ask() -> Self {
        Self {
            level: ApprovalLevel::Ask,
            hit: false,
            rule: None,
            layer: None,
            reason: "未命中任何审批规则：按 fail-closed 默认 ask（需人工确认）".to_string(),
        }
    }
}

/// 无人值守安全工具表（只读 / 幂等，精确名）。
///
/// **不是**「按分类表默认只读」——`classify_tool` 的兜底是 `Read`，
/// 用它当白名单会把未知写工具误放行。这里只列能证明无副作用的工具。
const UNATTENDED_SAFE_TOOLS: &[&str] = &[
    "read_file",
    "list_dir",
    "find_files",
    "glob_file_search",
    "grep",
    "codebase_search",
    "code_intel",
    "file_info",
    "count_lines",
    "diff",
    "git_status",
    "git_diff",
    "git_log",
    "doctor",
    "memory_search",
    "memory_list",
    "kb_search",
    "json_query",
    "distill_query",
    "list_skills",
    "ssh_hosts",
    "web_search",
    "web_fetch",
    "vision",
];

/// 无人值守层规则 id（也在规则表里可查询）
const RULE_UNATTENDED_READONLY: &str = "unattended.readonly-idempotent";
const RULE_UNATTENDED_WRITE: &str = "unattended.write-requires-approval";
const RULE_UNATTENDED_DISABLED: &str = "unattended.allowlist-disabled";

/// 审批策略（规则表 + 无人值守开关）
pub struct ApprovalPolicy {
    rules: Vec<ApprovalRule>,
    unattended_allowlist: AtomicBool,
}

impl ApprovalPolicy {
    /// 用给定规则表构造（无人值守白名单默认开启）。
    pub fn new(rules: Vec<ApprovalRule>) -> Self {
        Self {
            rules,
            unattended_allowlist: AtomicBool::new(true),
        }
    }

    /// 开关无人值守白名单（关闭后无人值守场景一律 ask）。
    pub fn set_unattended_allowlist(&self, enabled: bool) {
        self.unattended_allowlist.store(enabled, Ordering::SeqCst);
    }

    /// 无人值守白名单是否开启。
    pub fn unattended_allowlist_enabled(&self) -> bool {
        self.unattended_allowlist.load(Ordering::SeqCst)
    }

    /// 规则表（可查询）。
    pub fn rules(&self) -> &[ApprovalRule] {
        &self.rules
    }

    /// 裁决一次工具调用。
    pub fn evaluate(&self, input: &ApprovalInput<'_>) -> PolicyDecision {
        let base = self.match_base_rules(input);
        if !input.unattended {
            return base;
        }
        self.apply_unattended(base, input)
    }

    /// 第一、二段匹配：命中规则里按 deny > ask > allow、参数层 > 工具层取赢家。
    fn match_base_rules(&self, input: &ApprovalInput<'_>) -> PolicyDecision {
        let mut hits: Vec<&ApprovalRule> = self
            .rules
            .iter()
            .filter(|rule| !rule.unattended_only)
            .filter(|rule| glob_match(&rule.tool, input.tool))
            .filter(|rule| match &rule.arg {
                None => true,
                Some(arg) => arg_matches(arg, input.args, input.workspace),
            })
            .collect();
        if hits.is_empty() {
            return PolicyDecision::default_ask();
        }
        // 稳定排序：等级降序 → 参数层优先 → 声明顺序升序
        hits.sort_by_key(|rule| {
            (
                std::cmp::Reverse(rule.level.weight()),
                match rule.layer {
                    RuleLayer::Args => 0u8,
                    _ => 1u8,
                },
            )
        });
        let winner = hits[0];
        PolicyDecision {
            level: winner.level,
            hit: true,
            rule: Some(winner.id.clone()),
            layer: Some(winner.layer),
            reason: winner.reason.clone(),
        }
    }

    /// 第三段：无人值守层。只升级、不降级。
    fn apply_unattended(&self, base: PolicyDecision, input: &ApprovalInput<'_>) -> PolicyDecision {
        // deny 永不放宽
        if base.level == ApprovalLevel::Deny {
            return PolicyDecision {
                reason: format!("{}(无人值守不放宽 deny)", base.reason),
                ..base
            };
        }
        if !self.unattended_allowlist_enabled() {
            return PolicyDecision {
                level: ApprovalLevel::Ask,
                hit: true,
                rule: Some(RULE_UNATTENDED_DISABLED.to_string()),
                layer: Some(RuleLayer::Unattended),
                reason: "无人值守白名单已关闭：一律 ask（需人工确认）".to_string(),
            };
        }
        // 规则表已经要求确认的，不因「工具是只读」被降级
        if base.level == ApprovalLevel::Ask {
            return PolicyDecision {
                reason: format!("{}(无人值守仍保持 ask)", base.reason),
                ..base
            };
        }
        if unattended_safe(input.tool, input.args, input.workspace) {
            return PolicyDecision {
                level: ApprovalLevel::Allow,
                hit: true,
                rule: Some(RULE_UNATTENDED_READONLY.to_string()),
                layer: Some(RuleLayer::Unattended),
                reason: format!("无人值守白名单：{} 为只读/幂等操作，不打断", input.tool),
            };
        }
        PolicyDecision {
            level: ApprovalLevel::Ask,
            hit: true,
            rule: Some(RULE_UNATTENDED_WRITE.to_string()),
            layer: Some(RuleLayer::Unattended),
            reason: format!(
                "无人值守下写类/跨领地操作仍必须审批：{} 不在只读白名单内",
                input.tool
            ),
        }
    }
}

/// 进程级策略单例（网关 / CLI / TUI 共用同一张表）。
static POLICY: OnceLock<ApprovalPolicy> = OnceLock::new();

/// 全局策略。
pub fn global() -> &'static ApprovalPolicy {
    POLICY.get_or_init(|| ApprovalPolicy::new(default_rules()))
}

/// 全局开关无人值守白名单（网关启动时从 `guard.unattended_allowlist` 注入）。
pub fn set_unattended_allowlist(enabled: bool) {
    global().set_unattended_allowlist(enabled);
}

/// 无人值守白名单是否开启（供观测面如实上报）。
pub fn unattended_allowlist_enabled() -> bool {
    global().unattended_allowlist_enabled()
}

/// `guard.approval.policy`：规则表只读观测面 + 可选单次裁决解释。
///
/// 参数：
/// - 无参：返回整张规则表（三层、等级、id、解释）与白名单开关状态；
/// - `{tool, args?, unattended?, workspace?}`：额外返回该 (工具, 参数, 上下文) 的
///   [`PolicyDecision`]，用于回答「这条为什么被拦 / 为什么没拦」。
///
/// 纯只读：不挂审批、不改状态。`workspace` 省略时按保守口径（绝对路径视为跨领地）。
pub fn policy_status(params: &Value) -> Value {
    let policy = global();
    let mut out = json!({
        "ok": true,
        "unattendedAllowlist": policy.unattended_allowlist_enabled(),
        "levels": ["allow", "ask", "deny"],
        "layers": ["tool", "args", "unattended"],
        "ruleCount": policy.rules().len(),
        "rules": policy.rules(),
    });
    let tool = params
        .get("tool")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|tool| !tool.is_empty());
    if let Some(tool) = tool {
        let args = match params.get("args") {
            Some(Value::String(text)) => {
                serde_json::from_str::<Value>(text).unwrap_or_else(|_| json!({}))
            }
            Some(value) => value.clone(),
            None => json!({}),
        };
        let unattended = params
            .get("unattended")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let workspace = params
            .get("workspace")
            .and_then(Value::as_str)
            .map(Path::new);
        let input = ApprovalInput {
            tool,
            args: &args,
            unattended,
            workspace,
        };
        out["evaluation"] = serde_json::to_value(policy.evaluate(&input)).unwrap_or(Value::Null);
    }
    out
}

/// 无人值守安全判定：工具在显式白名单内，且路径参数不越出工作区。
fn unattended_safe(tool: &str, args: &Value, workspace: Option<&Path>) -> bool {
    let name = tool.trim().to_ascii_lowercase();
    if !UNATTENDED_SAFE_TOOLS.contains(&name.as_str()) {
        return false;
    }
    !path_args_escape(args, workspace)
}

/// 参数里是否有越界路径（任一键命中即算）。
fn path_args_escape(args: &Value, workspace: Option<&Path>) -> bool {
    first_escaping_path(args, workspace).is_some()
}

/// 返回第一个越出工作区的路径参数（供「规则禁止」的错误文案点名目标）。
///
/// 与 [`path_args_escape`] 同一口径（同一组键、同一 [`path_escapes`] 判定），
/// 只是把「有没有」细化成「是哪一个」——错误文案必须能被用户拿去做动作，
/// 只说「越界」而不说「越的是哪条路径」等于让人去猜。
pub fn first_escaping_path(args: &Value, workspace: Option<&Path>) -> Option<String> {
    let obj = args.as_object()?;
    for key in [
        "path",
        "file",
        "target",
        "source",
        "destination",
        "workspace",
    ] {
        if let Some(value) = obj.get(key) {
            match value {
                Value::String(text) if path_escapes(text, workspace) => {
                    return Some(text.clone());
                }
                Value::Array(items) => {
                    if let Some(hit) = items
                        .iter()
                        .filter_map(Value::as_str)
                        .find(|text| path_escapes(text, workspace))
                    {
                        return Some(hit.to_string());
                    }
                }
                _ => {}
            }
        }
    }
    None
}

/// 单个路径是否越出工作区。
fn path_escapes(raw: &str, workspace: Option<&Path>) -> bool {
    let text = raw.trim();
    if text.is_empty() {
        return false;
    }
    let candidate = Path::new(text);
    if candidate.is_absolute() {
        if candidate
            .components()
            .any(|component| matches!(component, std::path::Component::ParentDir))
        {
            return true;
        }
        return match workspace {
            Some(root) => {
                let root = crate::sandbox::path_guard::canonicalize_best_effort(root);
                let candidate = crate::sandbox::path_guard::canonicalize_best_effort(candidate);
                !candidate.starts_with(root)
            }
            // 没有工作区根 → 无法证明在领地内 → 按跨领地处理
            None => true,
        };
    }
    text.split(['/', '\\']).any(|segment| segment == "..")
}

/// 参数匹配器求值。
fn arg_matches(arg: &ArgMatch, args: &Value, workspace: Option<&Path>) -> bool {
    let Some(obj) = args.as_object() else {
        return false;
    };
    match arg {
        ArgMatch::ValueGlob { keys, pattern } => keys.iter().any(|key| {
            obj.get(key)
                .and_then(|value| match value {
                    Value::String(text) => Some(text.clone()),
                    Value::Number(num) => Some(num.to_string()),
                    Value::Bool(flag) => Some(flag.to_string()),
                    _ => None,
                })
                .map(|text| glob_match(pattern, &text))
                .unwrap_or(false)
        }),
        ArgMatch::ValueIn { keys, values } => keys.iter().any(|key| {
            obj.get(key)
                .and_then(|value| match value {
                    Value::String(text) => Some(text.clone()),
                    Value::Number(num) => Some(num.to_string()),
                    Value::Bool(flag) => Some(flag.to_string()),
                    _ => None,
                })
                .map(|text| {
                    let text = text.trim();
                    values
                        .iter()
                        .any(|candidate| candidate.eq_ignore_ascii_case(text))
                })
                .unwrap_or(false)
        }),
        ArgMatch::Truthy { keys } => keys
            .iter()
            .any(|key| obj.get(key).map(truthy).unwrap_or(false)),
        ArgMatch::Multi { keys } => keys.iter().any(|key| {
            obj.get(key)
                .and_then(Value::as_array)
                .map(|items| items.len() > 1)
                .unwrap_or(false)
        }),
        ArgMatch::DestructiveCommand { keys } => keys.iter().any(|key| {
            obj.get(key)
                .and_then(Value::as_str)
                .map(crate::guard::tool_intent::command_is_destructive)
                .unwrap_or(false)
        }),
        ArgMatch::PathOutsideWorkspace { keys } => keys.iter().any(|key| match obj.get(key) {
            Some(Value::String(text)) => path_escapes(text, workspace),
            Some(Value::Array(items)) => items.iter().any(|item| {
                item.as_str()
                    .map(|text| path_escapes(text, workspace))
                    .unwrap_or(false)
            }),
            _ => false,
        }),
    }
}

/// 真值判定（与 `tool_intent::flag` 同口径）。
fn truthy(value: &Value) -> bool {
    match value {
        Value::Bool(flag) => *flag,
        Value::String(text) => {
            let lowered = text.to_ascii_lowercase();
            matches!(lowered.as_str(), "true" | "yes" | "1" | "force" | "on")
        }
        Value::Number(num) => num.as_i64() == Some(1) || num.as_u64() == Some(1),
        _ => false,
    }
}

/// 通配匹配（大小写不敏感，`*` 匹配任意片段，含空串；`|` 表示「或」）。
///
/// 规则表用 `write*|edit*|append*` 这类组合模式表达一组工具，避免为每个工具名
/// 各写一条规则。`|` 只作**模式分隔**，不会出现在任何工具名里。
fn glob_match(pattern: &str, text: &str) -> bool {
    if let Some((head, tail)) = pattern.split_once('|') {
        return glob_match(head, text) || glob_match(tail, text);
    }
    let p: Vec<char> = pattern.to_ascii_lowercase().chars().collect();
    let t: Vec<char> = text.to_ascii_lowercase().chars().collect();
    let (mut pi, mut ti, mut star, mut mark) = (0usize, 0usize, usize::MAX, 0usize);
    while ti < t.len() {
        if pi < p.len() && p[pi] == '*' {
            star = pi;
            mark = ti;
            pi += 1;
        } else if pi < p.len() && p[pi] == t[ti] {
            pi += 1;
            ti += 1;
        } else if star != usize::MAX {
            pi = star + 1;
            mark += 1;
            ti = mark;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// 内置规则表。
///
/// 第一、二段的等级**与改造前的交互行为对齐**（只读与普通写入不打断；
/// 删除/终止/桌面控制/破坏性参数照旧 ask），第三段是新增的无人值守层。
/// 未在任何规则里出现的工具 → 默认 ask（fail-closed）。
fn default_rules() -> Vec<ApprovalRule> {
    let mut rules = Vec::new();

    // ── 第一层：只读 / 幂等（allow）──
    for tool in [
        "read_file",
        "fs_read",
        "file_read",
        "read",
        "list_dir",
        "ls",
        "find_files",
        "glob_file_search",
        "grep",
        "codebase_search",
        "code_intel",
        "file_info",
        "count_lines",
        "diff",
        "git_status",
        "git_diff",
        "git_log",
        "doctor",
        "memory_search",
        "memory_list",
        "kb_search",
        "json_query",
        "distill_query",
        "list_skills",
        "use_skill",
        "ssh_hosts",
        // 只读运维巡检：`gateway/ops_dispatch` 的动作白名单只含
        // list_hosts/status/list_files/tail_logs/inspect_process，写动作在
        // 网关层一律 `OPS_FORBIDDEN_WRITE`，所以这里按只读放行。
        "ops_list_hosts",
        "ops_status",
        "ops_tail_logs",
        "ops_inspect_process",
        "web_fetch",
        "web_search",
        "web_research",
        "http_request",
        "research",
        "vision",
        "tactics",
    ] {
        rules.push(ApprovalRule::tool_only(
            &format!("tool.read.{tool}"),
            tool,
            ApprovalLevel::Allow,
            "只读/幂等操作，不打断执行",
        ));
    }

    // 模型身份变量不是密钥：子代理被要求回答「你用什么模型」时会读
    // MARGUERITE_MODEL / ANTHROPIC_MODEL 等；这些值不包含凭据，走审批只会
    // 让简单问答堆出几十张「敏感操作」卡。只放行名字里带 model 的变量，
    // API_KEY / TOKEN / SECRET 等仍按默认 ask（fail-closed）。
    rules.push(ApprovalRule::with_arg(
        "args.read-env.model-identity",
        "read_env",
        ArgMatch::ValueGlob {
            keys: vec!["name".to_string()],
            pattern: "*model*".to_string(),
        },
        ApprovalLevel::Allow,
        "模型身份变量不是凭据；密钥类环境变量仍按默认审批",
    ));

    // ── 远程执行：工具层不弹卡，审批统一由远端命令门呈现 ──
    //
    // `ssh_exec` / `ssh_probe` 的审批**没有消失**，只是位置下沉到
    // `gateway::collab::remote_command_approval_blocked`（ApprovalGate →
    // 控制台审批卡 → 裁决），卡上带 host/user/command，比工具层那张信息更全。
    // 旧行为是两层各弹一张：用户先确认「工具 ssh_exec」，再确认「远端命令」，
    // 连着问两遍。这里显式 Allow 只关掉**工具层**那张，远端门照旧 fail-closed。
    // 约束：任何新的 ssh 执行入口都必须走 `collab_ssh_exec/probe`，
    // 否则会绕过唯一那张审批卡。
    for tool in ["ssh_exec", "ssh_probe"] {
        rules.push(ApprovalRule::tool_only(
            &format!("tool.remote.{tool}"),
            tool,
            ApprovalLevel::Allow,
            "审批由远端命令门统一呈现（同一张卡带 host/command），工具层不重复打断",
        ));
    }

    // ── 第一层：普通写入（allow；破坏性参数由第二层升级）──
    for tool in [
        "write_file",
        "fs_write",
        "file_write",
        "write",
        "append_file",
        "append",
        "edit_file",
        "write_code",
        "create_file",
        "create",
        "str_replace_editor",
        "apply_patch",
        "make_dir",
        "mkdir",
        "mkdirs",
        "mkfile",
        "copy_file",
        "move_file",
        "rename_file",
        "rename",
        "copy",
        "cp",
        "mv",
        "move",
        "update_file",
        "git_commit",
        "rollback",
        "todo_write",
        "memory_save",
        "kb_ingest",
        "create_skill",
        "media",
        "blender",
        "image_generate",
        "video_generate",
        "code_video",
        "web_video",
        "manim_video",
        "audio_transcribe",
        "audio_speak",
        "git",
        "run_tests",
        // 命令执行：普通命令不打断（破坏性命令由第二层 `args.destructive-command`
        // 升级为 ask）——与改造前的交互行为保持一致，避免每条 shell 命令都弹卡。
        "shell_exec",
        "code_exec",
        "terminal",
        "exec",
        "shell",
        "run",
        "command",
        "execute",
        "eval",
        "sandbox_exec",
    ] {
        rules.push(ApprovalRule::tool_only(
            &format!("tool.write.{tool}"),
            tool,
            ApprovalLevel::Allow,
            "常规写入不打断；覆盖/永久删除/批量等破坏性参数由参数层升级为 ask",
        ));
    }

    // ── 第一层：删除 / 重置 / 终止 / 桌面 / 远程执行（ask）──
    for tool in [
        "delete_file",
        "delete_file_permanent",
        "fs_delete",
        "file_delete",
        "delete",
        "remove",
        "rm",
        "trash",
        "purge",
        "unlink",
        "wipe",
        "del",
        "restore_from_trash",
        "empty_trash",
        "memory_delete",
        "skill_delete",
        "reset",
        "factory_reset",
        "vault_reset",
        "session_reset",
        "clear_all",
        "reset_all",
        "reinit",
        "reinitialize",
        "format",
        "terminate",
        "kill",
        "kill_process",
        "taskkill",
        "stop",
        "stop_service",
        "shutdown",
        "process_manage",
        "system_control",
        "window_manage",
        "clipboard",
        "office_automation",
        "control_desktop",
        "browser_control",
        "auto_record",
        "auto_replay",
        "desktop_launch",
        "desktop_action",
        "install_dependency",
        "install",
        "npm_install",
        "pip_install",
        "automation",
        "overwrite",
        "truncate",
        "browser",
        // 自治计划与编队节点：只有显式开启各自审批门时才进入本裁决点，
        // 但进入后理由与工具调用同表可查，不再各自硬编码。
        "plan.run",
        "formation.node",
    ] {
        rules.push(ApprovalRule::tool_only(
            &format!("tool.ask.{tool}"),
            tool,
            ApprovalLevel::Ask,
            "高危/不可逆/跨领地动作，需人工确认后才执行",
        ));
    }

    // ── 第二层：computer_use 动作级分档（读类不打断、写类必问）──
    //
    // `computer_use` 已从上面的整工具 ask 表移除：整工具必问会让 `screenshot`
    // 与 `click` 同权重，且 Plan 档连截图都过不去。分档只按 `action`：
    // - 只读观察类 → Allow（不改变界面；改界面动作仍由下一档拦住）；
    // - 改界面类 → Ask（任何写类动作不得自动放行）；
    // - 缺失 / 未知 action → 不命中任何规则，由 `default_ask()` fail-closed 兜底。
    rules.push(ApprovalRule::with_arg(
        "args.computer_use.observe",
        "computer_use",
        ArgMatch::ValueIn {
            keys: vec!["action".to_string()],
            values: crate::tools::computer_use::OBSERVE_ACTIONS
                .iter()
                .map(|action| (*action).to_string())
                .collect(),
        },
        ApprovalLevel::Allow,
        "只读观察类动作（截图/感知/定位/窗口列表）不改变界面，自动放行；改界面动作仍需人工批准",
    ));
    rules.push(ApprovalRule::with_arg(
        "args.computer_use.mutate",
        "computer_use",
        ArgMatch::ValueIn {
            keys: vec!["action".to_string()],
            values: crate::tools::computer_use::MUTATE_ACTIONS
                .iter()
                .map(|action| (*action).to_string())
                .collect(),
        },
        ApprovalLevel::Ask,
        "改界面类动作（点击/输入/拖动/滚动/窗口变更/序列等）必须人工批准，任何写类动作不得自动放行",
    ));

    // ── 第二层：参数模式（升级为 ask）──
    let write_tools = "write*|edit*|append*|apply_patch|str_replace_editor|git|fs_write|*_file";
    rules.push(ApprovalRule::with_arg(
        "args.overwrite-flag",
        write_tools,
        ArgMatch::Truthy {
            keys: ["overwrite", "force", "truncate", "replace"]
                .iter()
                .map(|s| s.to_string())
                .collect(),
        },
        ApprovalLevel::Ask,
        "带覆盖/强制参数：目标原有内容可能被替换",
    ));
    rules.push(ApprovalRule::with_arg(
        CROSS_TERRITORY_RULE,
        "write*|edit*|append*|apply_patch|str_replace_editor|copy*|move*|delete*|make_dir|create*|fs_write|*_file",
        ArgMatch::PathOutsideWorkspace {
            keys: [
                "path",
                "file",
                "target",
                "source",
                "destination",
                "workspace",
            ]
            .iter()
            .map(|s| s.to_string())
            .collect(),
        },
        ApprovalLevel::Ask,
        "目标路径越出工作区根：工作区边界规则直接禁止，审批不可豁免",
    ));
    rules.push(ApprovalRule::with_arg(
        "args.permanent-delete",
        "*",
        ArgMatch::Truthy {
            keys: [
                "permanent",
                "skip_trash",
                "no_trash",
                "hard_delete",
                "force_delete",
            ]
            .iter()
            .map(|s| s.to_string())
            .collect(),
        },
        ApprovalLevel::Ask,
        "显式永久删除：无回收站兜底，不可恢复",
    ));
    rules.push(ApprovalRule::with_arg(
        "args.recursive-batch",
        "*",
        ArgMatch::Truthy {
            keys: ["recursive", "recurse", "deep", "batch", "bulk"]
                .iter()
                .map(|s| s.to_string())
                .collect(),
        },
        ApprovalLevel::Ask,
        "递归/批量参数：影响范围可能波及其它目标",
    ));
    rules.push(ApprovalRule::with_arg(
        "args.multi-targets",
        "*",
        ArgMatch::Multi {
            keys: ["paths", "targets"].iter().map(|s| s.to_string()).collect(),
        },
        ApprovalLevel::Ask,
        "多目标批量操作：影响范围超过单个对象",
    ));
    rules.push(ApprovalRule::with_arg(
        "args.delete-glob",
        "delete*|fs_delete|file_delete|remove|rm|purge|unlink|wipe|empty_trash",
        ArgMatch::ValueGlob {
            keys: ["glob", "pattern"].iter().map(|s| s.to_string()).collect(),
            pattern: "*".to_string(),
        },
        ApprovalLevel::Ask,
        "通配删除：可能批量移除未预期文件",
    ));
    rules.push(ApprovalRule::with_arg(
        "args.destructive-command",
        "shell_exec|code_exec|terminal|exec|shell|run|command|execute|eval|sandbox_exec",
        ArgMatch::DestructiveCommand {
            keys: ["command", "cmd", "code"]
                .iter()
                .map(|s| s.to_string())
                .collect(),
        },
        ApprovalLevel::Ask,
        "命令串含破坏性 token（删除/格式化/关机/强制参数）",
    ));
    // deny 条目：系统级不可逆命令不提供「确认后执行」通道（关机/分区/格式化）。
    // 这是规则表里的真实 deny 用法，不是只写在文档里的等级。
    for pattern in ["shutdown", "diskpart", "mkfs", "fdisk"] {
        rules.push(ApprovalRule::with_arg(
            &format!("args.deny.{pattern}"),
            "shell_exec|code_exec|terminal|exec|shell|run|command|execute|eval|sandbox_exec",
            ArgMatch::ValueGlob {
                keys: ["command", "cmd", "code"]
                    .iter()
                    .map(|s| s.to_string())
                    .collect(),
                pattern: format!("*{pattern}*"),
            },
            ApprovalLevel::Deny,
            "系统级破坏性命令（关机/分区/格式化）：直接拒绝，不提供确认通道",
        ));
    }

    // ── 第三段：无人值守层（描述性条目，供查询/解释；执行时按上下文求值）──
    rules.push(ApprovalRule {
        id: RULE_UNATTENDED_READONLY.to_string(),
        layer: RuleLayer::Unattended,
        tool: "*".to_string(),
        arg: None,
        level: ApprovalLevel::Allow,
        reason: "无人值守白名单：只读/幂等操作（且路径不越出工作区）不打断".to_string(),
        unattended_only: true,
    });
    rules.push(ApprovalRule {
        id: RULE_UNATTENDED_WRITE.to_string(),
        layer: RuleLayer::Unattended,
        tool: "*".to_string(),
        arg: None,
        level: ApprovalLevel::Ask,
        reason: "无人值守下写类与跨领地操作 100% 仍需审批".to_string(),
        unattended_only: true,
    });
    rules.push(ApprovalRule {
        id: RULE_UNATTENDED_DISABLED.to_string(),
        layer: RuleLayer::Unattended,
        tool: "*".to_string(),
        arg: None,
        level: ApprovalLevel::Ask,
        reason: "无人值守白名单已关闭：一律 ask".to_string(),
        unattended_only: true,
    });

    rules
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn policy() -> ApprovalPolicy {
        ApprovalPolicy::new(default_rules())
    }

    /// 第一层命中：只读工具 allow，并带规则 id（可解释）。
    #[test]
    fn tool_layer_allows_readonly_with_explanation() {
        let p = policy();
        let d = p.evaluate(&ApprovalInput::new("read_file", &json!({ "path": "a.md" })));
        assert_eq!(d.level, ApprovalLevel::Allow);
        assert!(d.hit);
        assert_eq!(d.rule.as_deref(), Some("tool.read.read_file"));
        assert_eq!(d.layer, Some(RuleLayer::Tool));
        assert!(d.reason.contains("只读"));
    }

    /// 第二层命中：同一工具带 overwrite 参数 → 从 allow 升级为 ask。
    #[test]
    fn arg_layer_escalates_plain_write() {
        let p = policy();
        let plain = p.evaluate(&ApprovalInput::new(
            "write_file",
            &json!({ "path": "a.md" }),
        ));
        assert_eq!(plain.level, ApprovalLevel::Allow);
        assert_eq!(plain.rule.as_deref(), Some("tool.write.write_file"));

        let overwrite = p.evaluate(&ApprovalInput::new(
            "write_file",
            &json!({ "path": "a.md", "overwrite": "true" }),
        ));
        assert_eq!(overwrite.level, ApprovalLevel::Ask);
        assert_eq!(overwrite.rule.as_deref(), Some("args.overwrite-flag"));
        assert_eq!(overwrite.layer, Some(RuleLayer::Args));
    }

    #[test]
    fn fs_write_rules_and_dotdot_absolute_paths_cannot_bypass_approval() {
        let p = policy();
        let overwrite = p.evaluate(&ApprovalInput::new(
            "fs_write",
            &json!({ "path": "a.md", "overwrite": true }),
        ));
        assert_eq!(overwrite.level, ApprovalLevel::Ask);
        assert_eq!(overwrite.rule.as_deref(), Some("args.overwrite-flag"));

        let outside = p.evaluate(&ApprovalInput {
            tool: "fs_write",
            args: &json!({ "path": "/tmp/work/../outside.md" }),
            unattended: false,
            workspace: Some(Path::new("/tmp/work")),
        });
        assert_eq!(outside.level, ApprovalLevel::Ask);
        assert_eq!(outside.rule.as_deref(), Some("args.cross-territory-write"));
        assert!(path_escapes(
            "/tmp/work/../outside.md",
            Some(Path::new("/tmp/work"))
        ));
    }

    /// 未命中默认 ask（fail-closed），且明确说明「未命中」。
    #[test]
    fn unmatched_defaults_to_ask_fail_closed() {
        let p = policy();
        let d = p.evaluate(&ApprovalInput::new("mystery_tool", &json!({})));
        assert_eq!(d.level, ApprovalLevel::Ask);
        assert!(!d.hit);
        assert!(d.rule.is_none());
        assert!(d.reason.contains("未命中"));
    }

    /// P1：`computer_use` 按 action 分档——只读观察不打断，改界面必须批准。
    ///
    /// 变异说明：把 `computer_use` 放回工具层 ask 表（整工具必问），只读断言立刻变红；
    /// 把改界面规则降级成 Allow，写类断言立刻变红。
    #[test]
    fn computer_use_actions_are_graded() {
        let p = policy();
        for action in crate::tools::computer_use::OBSERVE_ACTIONS {
            let d = p.evaluate(&ApprovalInput::new(
                "computer_use",
                &json!({ "action": action }),
            ));
            assert_eq!(d.level, ApprovalLevel::Allow, "{action} 应自动放行");
            assert_eq!(d.rule.as_deref(), Some("args.computer_use.observe"));
            assert!(d.reason.contains("只读观察"));
        }
        for action in crate::tools::computer_use::MUTATE_ACTIONS {
            let d = p.evaluate(&ApprovalInput::new(
                "computer_use",
                &json!({ "action": action }),
            ));
            assert_eq!(d.level, ApprovalLevel::Ask, "{action} 必须人工批准");
            assert_eq!(d.rule.as_deref(), Some("args.computer_use.mutate"));
            assert!(d.reason.contains("必须人工批准"));
        }
        // 缺失 / 未知 action：fail-closed，仍是 Ask，绝不能 Allow。
        for args in [json!({}), json!({ "action": "not_an_action" })] {
            let d = p.evaluate(&ApprovalInput::new("computer_use", &args));
            assert_eq!(
                d.level,
                ApprovalLevel::Ask,
                "未知动作必须 fail-closed：{args}"
            );
        }
        // 不存在任何“整工具级”规则：旧整工具 ask 会压过动作分档，不得复活。
        assert!(
            !p.rules()
                .iter()
                .any(|rule| rule.tool == "computer_use" && rule.arg.is_none()),
            "computer_use 不得再有整工具级规则（会压过动作分档）"
        );
    }

    /// deny 压过 allow：同一工具同时命中 allow 与 deny 规则时取 deny。
    #[test]
    fn deny_beats_allow_regardless_of_order() {
        let p = ApprovalPolicy::new(vec![
            ApprovalRule::tool_only("t.allow", "shell_exec", ApprovalLevel::Allow, "放行"),
            ApprovalRule::tool_only("t.deny", "shell_exec", ApprovalLevel::Deny, "禁止"),
            ApprovalRule::with_arg(
                "a.ask",
                "shell_exec",
                ArgMatch::Truthy {
                    keys: vec!["force".into()],
                },
                ApprovalLevel::Ask,
                "强制参数",
            ),
        ]);
        let d = p.evaluate(&ApprovalInput::new(
            "shell_exec",
            &json!({ "command": "echo" }),
        ));
        assert_eq!(d.level, ApprovalLevel::Deny);
        assert_eq!(d.rule.as_deref(), Some("t.deny"));
    }

    /// 无人值守：只读 0 打断、写类全部 ask（计数证据）。
    #[test]
    fn unattended_readonly_never_interrupts_and_writes_always_do() {
        let p = policy();
        let readonly = [
            ("read_file", json!({ "path": "src/main.rs" })),
            ("grep", json!({ "pattern": "fn main" })),
            ("memory_search", json!({ "query": "q" })),
        ];
        let writes = [
            (
                "write_file",
                json!({ "path": "src/main.rs", "content": "x" }),
            ),
            ("edit_file", json!({ "path": "src/main.rs" })),
            ("delete_file", json!({ "path": "src/main.rs" })),
        ];
        let mut readonly_interrupts = 0;
        let mut write_interrupts = 0;
        for (tool, args) in readonly {
            let input = ApprovalInput {
                tool,
                args: &args,
                unattended: true,
                workspace: Some(Path::new("D:/work")),
            };
            if p.evaluate(&input).level != ApprovalLevel::Allow {
                readonly_interrupts += 1;
            }
        }
        for (tool, args) in writes.iter() {
            let input = ApprovalInput {
                tool,
                args,
                unattended: true,
                workspace: Some(Path::new("D:/work")),
            };
            if p.evaluate(&input).level != ApprovalLevel::Allow {
                write_interrupts += 1;
            }
        }
        assert_eq!(readonly_interrupts, 0, "只读操作无人值守下不得打断");
        assert_eq!(
            write_interrupts,
            writes.len(),
            "写类操作无人值守下必须 100% 打断"
        );
    }

    /// 白名单关闭后：连只读也 ask。
    #[test]
    fn disabling_allowlist_forces_ask_even_for_readonly() {
        let p = policy();
        p.set_unattended_allowlist(false);
        assert!(!p.unattended_allowlist_enabled());
        let input = ApprovalInput {
            tool: "read_file",
            args: &json!({ "path": "a.md" }),
            unattended: true,
            workspace: None,
        };
        let d = p.evaluate(&input);
        assert_eq!(d.level, ApprovalLevel::Ask);
        assert_eq!(d.rule.as_deref(), Some(RULE_UNATTENDED_DISABLED));
        assert_eq!(d.layer, Some(RuleLayer::Unattended));
    }

    /// 无人值守不降级：规则表要求 ask 的只读工具仍 ask。
    #[test]
    fn unattended_does_not_downgrade_explicit_ask() {
        let p = ApprovalPolicy::new(vec![
            ApprovalRule::tool_only("t.read", "read_file", ApprovalLevel::Allow, "只读"),
            ApprovalRule::with_arg(
                "a.ask",
                "read_file",
                ArgMatch::Truthy {
                    keys: vec!["escape".into()],
                },
                ApprovalLevel::Ask,
                "显式要求确认",
            ),
        ]);
        let input = ApprovalInput {
            tool: "read_file",
            args: &json!({ "escape": true }),
            unattended: true,
            workspace: None,
        };
        let d = p.evaluate(&input);
        assert_eq!(d.level, ApprovalLevel::Ask);
        assert_eq!(d.rule.as_deref(), Some("a.ask"));
        assert!(d.reason.contains("无人值守仍保持 ask"));
    }

    /// 跨领地写由参数层给出精确规则；只读越界仍由无人值守通用层升级。
    #[test]
    fn cross_territory_write_uses_specific_arg_rule() {
        let p = policy();
        let outside = ApprovalInput {
            tool: "write_file",
            args: &json!({ "path": "C:/Windows/System32/config" }),
            unattended: true,
            workspace: Some(Path::new("D:/work")),
        };
        assert_eq!(p.evaluate(&outside).level, ApprovalLevel::Ask);
        assert_eq!(
            p.evaluate(&outside).rule.as_deref(),
            Some("args.cross-territory-write")
        );

        let traversal = ApprovalInput {
            tool: "list_dir",
            args: &json!({ "path": "../other-project" }),
            unattended: true,
            workspace: Some(Path::new("D:/work")),
        };
        assert_eq!(p.evaluate(&traversal).level, ApprovalLevel::Ask);
        assert_eq!(
            p.evaluate(&traversal).rule.as_deref(),
            Some(RULE_UNATTENDED_WRITE)
        );
    }

    /// 模型身份变量读取不弹卡；密钥类读取仍必须问人。
    #[test]
    fn read_env_allows_model_identity_but_not_secrets() {
        let p = policy();
        let model = p.evaluate(&ApprovalInput::new(
            "read_env",
            &json!({ "name": "MARGUERITE_MODEL" }),
        ));
        assert_eq!(model.level, ApprovalLevel::Allow);
        assert_eq!(model.rule.as_deref(), Some("args.read-env.model-identity"));

        let secret = p.evaluate(&ApprovalInput::new(
            "read_env",
            &json!({ "name": "MARGUERITE_API_KEY" }),
        ));
        assert_eq!(secret.level, ApprovalLevel::Ask);
    }

    /// 规则表里的 deny 是真实可命中的等级：关机命令直接拒绝，不给确认通道。
    #[test]
    fn deny_rule_blocks_system_destruction_commands() {
        let d = policy().evaluate(&ApprovalInput::new(
            "shell_exec",
            &json!({ "command": "shutdown /s /t 0" }),
        ));
        assert_eq!(d.level, ApprovalLevel::Deny);
        assert_eq!(d.rule.as_deref(), Some("args.deny.shutdown"));
        assert_eq!(d.layer, Some(RuleLayer::Args));
        assert!(d.reason.contains("直接拒绝"));
    }

    /// 规则表可枚举：三层都有条目，且每条都带 id 与解释。
    #[test]
    fn rule_table_is_queryable_and_layered() {
        let p = policy();
        let rules = p.rules();
        assert!(!rules.is_empty());
        for layer in [RuleLayer::Tool, RuleLayer::Args, RuleLayer::Unattended] {
            assert!(
                rules.iter().any(|r| r.layer == layer),
                "缺少 {layer:?} 层的规则"
            );
        }
        for rule in rules {
            assert!(!rule.id.trim().is_empty(), "规则必须有稳定 id");
            assert!(!rule.reason.trim().is_empty(), "规则必须有可展示的解释");
            assert!(
                glob_match(&rule.tool, "read_file") || rule.tool == "*" || !rule.tool.is_empty()
            );
        }
        // 相同 id 不得重复（否则解释无法定位）
        let mut ids: Vec<&str> = rules.iter().map(|r| r.id.as_str()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), rules.len(), "规则 id 必须唯一");
    }

    /// 通配匹配器自身的行为（表驱动依赖它）。
    #[test]
    fn glob_matching_semantics() {
        assert!(glob_match("*", "anything"));
        assert!(glob_match("mcp.*", "mcp.github"));
        assert!(glob_match("delete*", "delete_file_permanent"));
        assert!(glob_match("*_file", "write_file"));
        // `|` 分隔的多模式必须逐个匹配（规则表用它表达一组工具）。
        assert!(glob_match("write*|edit*|append*", "edit_file"));
        assert!(glob_match("write*|edit*|append*", "append_file"));
        assert!(!glob_match("write*|edit*|append*", "read_file"));
        assert!(!glob_match("read*", "write_file"));
        assert!(glob_match("Read_File", "read_file"));
    }

    /// 破坏性命令词表与 `tool_intent` 同源：同一个词在两处判定一致。
    #[test]
    fn destructive_command_uses_shared_token_table() {
        assert!(crate::guard::tool_intent::command_is_destructive(
            "rm -rf /tmp/x"
        ));
        let d = policy().evaluate(&ApprovalInput::new(
            "shell_exec",
            &json!({ "command": "rm -rf build" }),
        ));
        assert_eq!(d.level, ApprovalLevel::Ask);
        assert_eq!(d.rule.as_deref(), Some("args.destructive-command"));
    }
}
