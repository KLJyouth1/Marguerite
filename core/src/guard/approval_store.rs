//! 审批规则持久化（「记住决定」的真实落盘层）
//!
//! # 为什么需要
//!
//! `GET /api/approvals` 过去恒回 `mode=prompt` + 空 `allowPatterns/denyPatterns`，
//! 因为 Rust 侧确实没有规则存储：WebUI 审批卡片上的「始终允许（同类）」只把
//! `choice=allow_same_type` 发到 `POST /api/approvals/resolve`，而该处理函数只读
//! `id`/`approved`，`choice` 被丢弃 —— 用户在界面上「记住」的决定落不了盘，
//! 下次同类操作照样弹卡。
//!
//! 本模块是这条链路的**存储端**：把裁决时得到的「工具 + 精确参数」落成一条
//! **精确匹配**规则（无通配、无前缀、无子串），供 `GET /api/approvals` 如实回读。
//!
//! # 语义纪律（fail-closed）
//!
//! - **只存精确匹配**：规则签名 = 工具名 + 参数 JSON 的 SHA-256 摘要。不写 `*`，
//!   不做 glob / 前缀 / 子串比较；参数里任何一个字节不同即视为不同规则。
//! - **deny 永远优先**：同一签名同时存在 allow 与 deny 时，[`ExactVerdict::Denied`]
//!   胜出（[`ApprovalPolicyStore::verdict`]）。
//! - **损坏即空**：文件解析失败 / 版本不符 / 不可读 → 视为空规则表并记 `warn`，
//!   绝不把「读不懂」当成「全部允许」。空规则表本身不改变任何既有审批行为
//!   （未命中 = 照旧逐条等人裁决）。
//! - **模式不可伪造**：Rust 网关唯一被执行的模式是 `prompt`（逐条等人工裁决）。
//!   文件里若有其它 `mode`（例如手改成 `auto-approve`），加载时**降级回 `prompt`**
//!   并记 `warn` —— 不执行的能力不对外声称。
//! - **原子写**：落盘走 [`crate::persistence::write_json_atomic`]（同目录 `.tmp`
//!   再 `rename`），并发写由进程内 `Mutex` 串行化，读者看不到半截 JSON。
//!
//! # 本轮范围（Lane D · 第 1 轮）
//!
//! 只做「持久化 + GET 回读 + 单测」。把规则**自动应用**到 guard 决策点
//! （`ApprovalGate` / tool_cycle）属于下一轮：那需要跨文件改判定链，且必须
//! 带审计日志（谁、哪条规则、哪个操作）。在此之前规则只被**记录与展示**，
//! 不会绕过任何审批 —— 因此不会削弱 fail-closed。

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

/// 数据目录下的规则文件名。
const POLICY_FILE_NAME: &str = "approvals_policy.json";

/// 规则文件 schema 版本。不匹配即按空规则处理（fail-closed）。
const POLICY_VERSION: u32 = 1;

/// Rust 网关**唯一被执行**的审批模式。
pub const ENFORCED_MODE: &str = "prompt";

/// 单条精确规则。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExactRule {
    /// 工具名（原样精确比较，不含通配）。
    pub tool: String,
    /// 参数 JSON 的 SHA-256（小写十六进制）—— 精确匹配的实际依据。
    pub args_sha256: String,
    /// 脱敏后的参数预览（仅供展示，不参与匹配）。
    #[serde(default)]
    pub preview: String,
    /// 规则来源（如 `resolve:allow_same_type`）。
    pub source: String,
    /// 产生该规则的审批 id（溯源）。
    pub approval_id: String,
    /// 落盘时间（Unix 毫秒）。
    pub created_at_ms: u64,
}

/// 规则裁决结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExactVerdict {
    /// 命中 deny 规则（优先级最高）。
    Denied,
    /// 仅命中 allow 规则。
    Allowed,
    /// 未命中任何规则（调用方按 fail-closed 走既有审批流程）。
    Unspecified,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PolicyFile {
    version: u32,
    #[serde(default = "default_mode")]
    mode: String,
    #[serde(default)]
    allow: Vec<ExactRule>,
    #[serde(default)]
    deny: Vec<ExactRule>,
}

fn default_mode() -> String {
    ENFORCED_MODE.to_string()
}

#[derive(Debug, Default)]
struct State {
    mode: String,
    allow: Vec<ExactRule>,
    deny: Vec<ExactRule>,
    /// 加载时发现文件损坏 / 版本不符 / 不可读（仅用于诊断与门禁取证）。
    corrupt: bool,
}

/// 进程内规则存储（路径 + 内存表 + 落盘）。
pub struct ApprovalPolicyStore {
    path: PathBuf,
    state: Mutex<State>,
}

impl ApprovalPolicyStore {
    /// 打开（或首次创建）`path` 上的规则存储；文件损坏时返回空规则表。
    pub fn load(path: PathBuf) -> Self {
        let state = load_state(&path);
        Self {
            path,
            state: Mutex::new(state),
        }
    }

    /// 规则文件路径。
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// 加载时是否发现损坏（损坏已按空规则表降级）。
    pub fn is_corrupt(&self) -> bool {
        self.state.lock().unwrap().corrupt
    }

    /// 当前生效模式（恒为 [`ENFORCED_MODE`]）。
    pub fn mode(&self) -> String {
        let state = self.state.lock().unwrap();
        if state.mode.is_empty() {
            ENFORCED_MODE.to_string()
        } else {
            state.mode.clone()
        }
    }

    /// allow 规则（wire 形状：`tool#sha256:<digest>` 字符串）。
    pub fn allow_patterns(&self) -> Vec<String> {
        self.state
            .lock()
            .unwrap()
            .allow
            .iter()
            .map(pattern_of)
            .collect()
    }

    /// deny 规则（wire 形状同 allow）。
    pub fn deny_patterns(&self) -> Vec<String> {
        self.state
            .lock()
            .unwrap()
            .deny
            .iter()
            .map(pattern_of)
            .collect()
    }

    /// 精确裁决：deny 优先，其次 allow，未命中返回 `Unspecified`。
    pub fn verdict(&self, tool: &str, args_json: &str) -> ExactVerdict {
        let (tool, digest) = signature(tool, args_json);
        let state = self.state.lock().unwrap();
        if state
            .deny
            .iter()
            .any(|r| r.tool == tool && r.args_sha256 == digest)
        {
            return ExactVerdict::Denied;
        }
        if state
            .allow
            .iter()
            .any(|r| r.tool == tool && r.args_sha256 == digest)
        {
            return ExactVerdict::Allowed;
        }
        ExactVerdict::Unspecified
    }

    /// 记录一条精确规则并原子落盘。
    ///
    /// - `tool` 为空 / 含 `*` 或 `|` → 拒绝（不写通配）；
    /// - `args_json` 不是合法 JSON → 拒绝（无法确定精确签名）；
    /// - 同 (工具, 摘要) 已存在 → 幂等（不重复追加，但仍重写文件）。
    pub fn record_exact(
        &self,
        tool: &str,
        args_json: &str,
        allow: bool,
        approval_id: &str,
        source: &str,
    ) -> std::io::Result<()> {
        let tool = tool.trim();
        if tool.is_empty() || tool.contains('*') || tool.contains('|') {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "审批规则只接受精确工具名（不接受空值/通配）",
            ));
        }
        let parsed: Value = serde_json::from_str(args_json).map_err(|error| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("审批参数不是合法 JSON，无法生成精确规则：{error}"),
            )
        })?;
        let canonical = canonical_json(&parsed);
        let digest = sha256_hex(&canonical);
        let entry = ExactRule {
            tool: tool.to_string(),
            args_sha256: digest.clone(),
            preview: preview_of(&canonical),
            source: source.to_string(),
            approval_id: approval_id.to_string(),
            created_at_ms: now_ms(),
        };
        let mut state = self.state.lock().unwrap();
        let bucket = if allow {
            &mut state.allow
        } else {
            &mut state.deny
        };
        if !bucket
            .iter()
            .any(|rule| rule.tool == entry.tool && rule.args_sha256 == entry.args_sha256)
        {
            bucket.push(entry);
        }
        persist(&self.path, &state)?;
        // 成功覆盖后，先前「损坏」的文件已被合法内容替换。
        state.corrupt = false;
        Ok(())
    }
}

/// 进程级单例（网关 REST 面共用；路径来自数据目录）。
static STORE: OnceLock<ApprovalPolicyStore> = OnceLock::new();

/// 全局规则存储。
pub fn global() -> &'static ApprovalPolicyStore {
    STORE.get_or_init(|| ApprovalPolicyStore::load(default_path()))
}

/// 默认规则文件：`<数据目录>/approvals_policy.json`。
pub fn default_path() -> PathBuf {
    crate::persistence::config::Config::data_dir().join(POLICY_FILE_NAME)
}

/// wire 形状：`tool#sha256:<hex>`（精确、无通配；前端当前不消费该字段）。
fn pattern_of(rule: &ExactRule) -> String {
    format!("{}#sha256:{}", rule.tool, rule.args_sha256)
}

/// 规范化签名：(工具名, 参数摘要)。
fn signature(tool: &str, args_json: &str) -> (String, String) {
    let canonical = serde_json::from_str::<Value>(args_json)
        .ok()
        .map(|value| canonical_json(&value))
        .unwrap_or_else(|| args_json.trim().to_string());
    (tool.trim().to_string(), sha256_hex(&canonical))
}

/// 键序无关的规范化 JSON。
///
/// **不能**直接依赖 `serde_json::Value` 的序列化顺序：本仓依赖图里
/// `serde_json/preserve_order` 确实被打开（`cargo tree -e features -i serde_json`
/// 显示经 `jsonschema-value` 引入），此时对象保留插入顺序，`{"a":1,"b":2}` 与
/// `{"b":2,"a":1}` 会得到不同摘要 —— 于是「同样的操作」记了却认不出来。
/// 这里显式按键排序重建，两种 Map 实现下结果都一致。
fn canonical_json(value: &Value) -> String {
    serde_json::to_string(&sort_keys(value)).unwrap_or_default()
}

fn sort_keys(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            let mut sorted = serde_json::Map::new();
            for key in keys {
                sorted.insert(key.clone(), sort_keys(&map[key]));
            }
            Value::Object(sorted)
        }
        Value::Array(items) => Value::Array(items.iter().map(sort_keys).collect()),
        other => other.clone(),
    }
}

fn sha256_hex(text: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(text.as_bytes());
    hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// 展示用预览：文本脱敏 + 截断（不参与匹配，因此截断不影响精确性）。
fn preview_of(canonical: &str) -> String {
    crate::observability::redact::scrub_text(canonical)
        .chars()
        .take(160)
        .collect()
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

fn empty_state() -> State {
    State {
        mode: ENFORCED_MODE.to_string(),
        allow: Vec::new(),
        deny: Vec::new(),
        corrupt: false,
    }
}

fn load_state(path: &Path) -> State {
    let raw = match std::fs::read_to_string(path) {
        Ok(raw) => raw,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return empty_state(),
        Err(error) => {
            tracing::warn!(
                err = %error,
                path = %path.display(),
                "审批规则文件读取失败：按空规则表处理（fail-closed）"
            );
            return State {
                corrupt: true,
                ..empty_state()
            };
        }
    };
    let file: PolicyFile = match serde_json::from_str(&raw) {
        Ok(file) => file,
        Err(error) => {
            tracing::warn!(
                err = %error,
                path = %path.display(),
                "审批规则文件损坏：按空规则表处理（fail-closed），下次写入会覆盖"
            );
            return State {
                corrupt: true,
                ..empty_state()
            };
        }
    };
    if file.version != POLICY_VERSION {
        tracing::warn!(
            found = file.version,
            expected = POLICY_VERSION,
            path = %path.display(),
            "审批规则文件版本不符：按空规则表处理（fail-closed）"
        );
        return State {
            corrupt: true,
            ..empty_state()
        };
    }
    let mode = if file.mode == ENFORCED_MODE {
        ENFORCED_MODE.to_string()
    } else {
        tracing::warn!(
            found = %file.mode,
            "审批规则文件声称的 mode 未被本构建执行：降级为 prompt"
        );
        ENFORCED_MODE.to_string()
    };
    State {
        mode,
        allow: file.allow,
        deny: file.deny,
        corrupt: false,
    }
}

fn persist(path: &Path, state: &State) -> std::io::Result<()> {
    let file = PolicyFile {
        version: POLICY_VERSION,
        mode: ENFORCED_MODE.to_string(),
        allow: state.allow.clone(),
        deny: state.deny.clone(),
    };
    let raw = serde_json::to_string_pretty(&file)
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
    crate::persistence::write_json_atomic(path, &raw)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn temp_path(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "marguerite-approval-policy-{tag}-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(POLICY_FILE_NAME)
    }

    /// 文件损坏 → 空规则表 + `corrupt` 标记，且任何输入都未命中（fail-closed）。
    #[test]
    fn corrupt_file_fails_closed_to_empty_policy() {
        let path = temp_path("corrupt");
        std::fs::write(&path, "{ this is not json").unwrap();
        let store = ApprovalPolicyStore::load(path.clone());
        assert!(store.is_corrupt(), "损坏必须被记录");
        assert_eq!(store.mode(), ENFORCED_MODE);
        assert!(store.allow_patterns().is_empty());
        assert!(store.deny_patterns().is_empty());
        assert_eq!(
            store.verdict("shell_exec", r#"{"command":"rm -rf /"}"#),
            ExactVerdict::Unspecified,
            "损坏不得被当成放行"
        );
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    /// 文件不存在 = 空规则表（不是损坏）。
    #[test]
    fn missing_file_is_empty_not_corrupt() {
        let path = temp_path("missing");
        let store = ApprovalPolicyStore::load(path.clone());
        assert!(!store.is_corrupt());
        assert!(store.allow_patterns().is_empty());
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    /// deny 优先：同一精确签名同时登记 allow 与 deny，裁决必须是 Denied。
    #[test]
    fn deny_wins_over_allow_for_same_exact_signature() {
        let path = temp_path("deny");
        let store = ApprovalPolicyStore::load(path.clone());
        let args = r#"{"command":"git status"}"#;
        store
            .record_exact("shell_exec", args, true, "ap_allow", "test")
            .unwrap();
        store
            .record_exact("shell_exec", args, false, "ap_deny", "test")
            .unwrap();
        assert_eq!(store.verdict("shell_exec", args), ExactVerdict::Denied);
        assert_eq!(store.allow_patterns().len(), 1);
        assert_eq!(store.deny_patterns().len(), 1);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    /// 精确匹配：参数多一个字节就不算同一条规则（无通配、无前缀）。
    #[test]
    fn exact_match_never_wildcards() {
        let path = temp_path("exact");
        let store = ApprovalPolicyStore::load(path.clone());
        store
            .record_exact(
                "shell_exec",
                r#"{"command":"git status"}"#,
                true,
                "ap_1",
                "test",
            )
            .unwrap();
        assert_eq!(
            store.verdict("shell_exec", r#"{"command": "git status"}"#),
            ExactVerdict::Allowed,
            "仅空白差异经规范化后应命中"
        );
        assert_eq!(
            store.verdict("shell_exec", r#"{"command":"git status; rm -rf /"}"#),
            ExactVerdict::Unspecified,
            "参数不同即不同规则"
        );
        assert_eq!(
            store.verdict("shell", r#"{"command":"git status"}"#),
            ExactVerdict::Unspecified,
            "工具名不同即不同规则"
        );
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    /// 通配工具名被拒绝，不入盘。
    #[test]
    fn wildcard_tool_names_are_rejected() {
        let path = temp_path("wildcard");
        let store = ApprovalPolicyStore::load(path.clone());
        let result = store.record_exact("*", "{}", true, "ap_1", "test");
        assert!(result.is_err(), "不得写入通配工具名");
        assert!(store.allow_patterns().is_empty());
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    /// 并发写不产生半截 JSON：多线程各写不同签名后，文件仍可解析且条数完整。
    #[test]
    fn concurrent_writes_never_leave_half_written_json() {
        let path = temp_path("concurrent");
        let store = Arc::new(ApprovalPolicyStore::load(path.clone()));
        let mut handles = Vec::new();
        for worker in 0..8u32 {
            let store = Arc::clone(&store);
            handles.push(std::thread::spawn(move || {
                for index in 0..20u32 {
                    let args = format!(r#"{{"worker":{worker},"index":{index}}}"#);
                    store
                        .record_exact("shell_exec", &args, true, "ap_concurrent", "test")
                        .unwrap();
                }
            }));
        }
        for handle in handles {
            handle.join().unwrap();
        }
        // 文件必须是完整合法 JSON，且条数 = 8 × 20（无丢失、无重复）。
        let raw = std::fs::read_to_string(&path).unwrap();
        let parsed: PolicyFile = serde_json::from_str(&raw).expect("并发写后文件必须是完整 JSON");
        assert_eq!(parsed.allow.len(), 8 * 20);
        // 原子写不得遗留 .tmp 残片。
        let tmp = path.with_file_name(format!("{POLICY_FILE_NAME}.tmp"));
        assert!(!tmp.exists(), "原子写不应遗留 .tmp");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    /// 落盘后可回读：新实例从磁盘加载到同样的规则与 wire 形状。
    #[test]
    fn rules_roundtrip_through_disk() {
        let path = temp_path("roundtrip");
        {
            let store = ApprovalPolicyStore::load(path.clone());
            store
                .record_exact(
                    "write_file",
                    r#"{"path":"a.md","content":"x"}"#,
                    true,
                    "ap_rt",
                    "resolve:allow_same_type",
                )
                .unwrap();
        }
        let reloaded = ApprovalPolicyStore::load(path.clone());
        assert!(!reloaded.is_corrupt());
        assert_eq!(reloaded.allow_patterns().len(), 1);
        assert_eq!(
            reloaded.verdict("write_file", r#"{"content":"x","path":"a.md"}"#),
            ExactVerdict::Allowed,
            "键顺序不同但值相同应视为同一签名"
        );
        assert!(reloaded.allow_patterns()[0].starts_with("write_file#sha256:"));
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }
}
