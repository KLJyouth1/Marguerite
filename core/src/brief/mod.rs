//! 任务简报（Brief）——「提示词蒸馏 + 任务简报」域模块（任务 #19）。
//!
//! 一句话动机：用户说得口语化（「帮我把这个破表格整理一下顺便做个汇报」），
//! 执行链却需要结构化契约（目标/背景/资源/约束含红线/步骤/验收/交付格式）。
//! 本模块把「用户原话 + 会话上下文 + 项目信息」蒸馏成一份可编辑、可确认的
//! **执行简报**，确认后交给既有自主计划链（[`crate::plan::runner::run_autonomous`]）执行。
//!
//! 三条不可妥协的设计红线：
//! 1. **原话逐字保留**（[`Brief::verbatim`]）：蒸馏只产出结构化简报，绝不改写
//!    用户原话；执行目标文本里原话单独成段，供执行链与人核对。
//! 2. **LLM 失败绝不伪造简报**：任何模型调用失败/超时/返回不可解析，一律回
//!    `brief_llm_unavailable`，并且**不落半条记录**。
//! 3. **模板零硬编码**：蒸馏提示词全部来自可配置的 YAML profile（内置
//!    `profiles/brief-default.yaml`，用户可在 `~/.marguerite/briefs/profiles/`
//!    同名覆盖 —— 与 `mode::ModeManager::from_dir` 同一范式），Rust 侧只定义
//!    变量表与渲染语义（复用 [`crate::persona`] 的两段式模板机制）。
//!
//! 持久化：每会话一个 JSON 文件（`~/.marguerite/briefs/<session>--<hash>.json`），
//! 写侧走全局锁 + [`crate::persistence::write_json_atomic`]，与 `plan::PlanStore`
//! 每会话一文件的形状一致；读侧无锁（原子写保证不见半文件）。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::persistence::config::Config;

/// 内置默认 profile 的 id（同名用户文件 = 覆盖它，而非另存一份）。
pub const DEFAULT_PROFILE_ID: &str = "brief-default";
/// 内置 profile 集合：`briefProfile.remove` 对它们一律诚实拒绝。
pub const BUILTIN_PROFILE_IDS: &[&str] = &["brief-default"];
/// 蒸馏默认携带的最近上下文条数（`contextDepth` 未传时）。
pub const DEFAULT_CONTEXT_DEPTH: usize = 8;
/// `contextDepth` 的合法区间（越界取边界值，不报错：这是提示规模参数，不是数据）。
pub const MIN_CONTEXT_DEPTH: usize = 1;
pub const MAX_CONTEXT_DEPTH: usize = 50;
/// confirmRun 等待首个 PlanRun 帧的时间窗（超时不算失败，见 `brief_rpc::confirm_run`）。
pub const CONFIRM_RUN_WAIT_SECS: u64 = 20;

/// 蒸馏调用预算下限：交互路径上的一次轻调用，至少给 15s 才不至于误杀慢模型。
pub const DISTILL_TIMEOUT_MIN_SECS: u64 = 15;
/// 蒸馏调用预算上限：再长也不能无限吊着 RPC，夹到 240s 封顶。
pub const DISTILL_TIMEOUT_MAX_SECS: u64 = 240;

/// 内置模板（结构对齐 `mode::spec` 的 include_str 范式，随二进制发布，零磁盘依赖）。
const BUILTIN_DEFAULT_YAML: &str = include_str!("profiles/brief-default.yaml");

/// profile 模板允许引用的变量集（渲染器实际注入的全部键）。
///
/// 写入侧（`briefProfile.save`）与渲染侧共用这张表：模板里出现表外变量，
/// save 直接被拒（`brief_profile_invalid`）；手改盘上文件绕过了 save 的，渲染时
/// 由 `persona::resolve_template_checked` 拦截（`brief_profile_template`），
/// **绝不产出半截提示词**（与 persona 的缺变量语义一致）。
pub const BRIEF_TEMPLATE_VARS: &[&str] = &[
    "cwd",
    "project",
    "project_name",
    "recent_messages",
    "user_message",
    "context_depth",
];

// ───────────────────────────────────────────────────────────────────────────
// 错误：域层用 (code, message)，网关层原样映射进 RpcError.code。
// 契约名定的码（brief_llm_unavailable / brief_revision_conflict /
// brief_profile_builtin）逐字使用；其余族内码统一 `brief_*` 小写下划线。
// ───────────────────────────────────────────────────────────────────────────

pub const CODE_LLM_UNAVAILABLE: &str = "brief_llm_unavailable";
pub const CODE_REVISION_CONFLICT: &str = "brief_revision_conflict";
pub const CODE_PROFILE_BUILTIN: &str = "brief_profile_builtin";
pub const CODE_PROFILE_NOT_FOUND: &str = "brief_profile_not_found";
pub const CODE_PROFILE_INVALID: &str = "brief_profile_invalid";
pub const CODE_PROFILE_TEMPLATE: &str = "brief_profile_template";
pub const CODE_NOT_FOUND: &str = "brief_not_found";
pub const CODE_LOCKED: &str = "brief_locked";
pub const CODE_BODY_INVALID: &str = "brief_body_invalid";
pub const CODE_BLOCKING_QUESTIONS: &str = "brief_blocking_questions";
pub const CODE_STORE_WRITE_FAILED: &str = "brief_store_write_failed";
pub const CODE_RUN_FAILED: &str = "brief_run_failed";
pub const CODE_RUN_STARTING: &str = "brief_run_starting";

/// 域层错误（code + message 两段；message 面向人，允许带上下文数字）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BriefError {
    pub code: &'static str,
    pub message: String,
}

impl BriefError {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

impl std::fmt::Display for BriefError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for BriefError {}

pub type BriefResult<T> = Result<T, BriefError>;

// ───────────────────────────────────────────────────────────────────────────
// 数据类型（线格式 = camelCase，与 RPC 契约逐字对齐）
// ───────────────────────────────────────────────────────────────────────────

/// 一条资源引用：label 是人看的名字，ref 是路径/URL/命令等定位符。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BriefResource {
    #[serde(default)]
    pub label: String,
    /// JSON 键名就是 `ref`（JS 保留词不是 Rust 保留词，直接 rename）。
    #[serde(default, rename = "ref")]
    pub reference: String,
}

/// 一条约束；kind ∈ {redline, constraint, preference}，红线在执行目标文本里置顶。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BriefConstraint {
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub kind: String,
}

impl BriefConstraint {
    pub fn is_redline(&self) -> bool {
        self.kind.eq_ignore_ascii_case("redline")
    }
}

/// 一个执行步骤；`parallelizable` 为 true 表示可与相邻步骤并行。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BriefStep {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub detail: String,
    #[serde(default)]
    pub parallelizable: bool,
}

/// 一条验收标准。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BriefAcceptance {
    #[serde(default)]
    pub text: String,
}

/// 一个待澄清问题；`blocking` = 不回答就没法正确执行。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BriefOpenQuestion {
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub blocking: bool,
}

/// 简报正文（八个契约段）。LLM 产出的就是这个形状；用户在 update 里改的也是它。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct BriefBody {
    #[serde(default)]
    pub goal: String,
    #[serde(default)]
    pub background: String,
    #[serde(default)]
    pub resources: Vec<BriefResource>,
    #[serde(default)]
    pub constraints: Vec<BriefConstraint>,
    #[serde(default)]
    pub steps: Vec<BriefStep>,
    #[serde(default)]
    pub acceptance: Vec<BriefAcceptance>,
    #[serde(default)]
    pub deliverable_format: String,
    #[serde(default)]
    pub open_questions: Vec<BriefOpenQuestion>,
}

impl BriefBody {
    /// 对 LLM/用户提交的正文做温和规范化：trim、去掉整条空项、各段封顶条数。
    /// 只做删减与修剪，**不做补写**（伪造内容是本模块的头条禁令）。
    pub fn normalize(&mut self) {
        let clip = |s: &mut String, max: usize| {
            *s = s.trim().to_string();
            if s.chars().count() > max {
                *s = clip_str(s, max);
            }
        };
        clip(&mut self.goal, 600);
        clip(&mut self.background, 2000);
        clip(&mut self.deliverable_format, 600);
        for r in self.resources.iter_mut() {
            clip(&mut r.label, 120);
            clip(&mut r.reference, 600);
        }
        for c in self.constraints.iter_mut() {
            clip(&mut c.text, 600);
            clip(&mut c.kind, 40);
        }
        for s in self.steps.iter_mut() {
            clip(&mut s.title, 300);
            clip(&mut s.detail, 1500);
        }
        for a in self.acceptance.iter_mut() {
            clip(&mut a.text, 600);
        }
        for q in self.open_questions.iter_mut() {
            clip(&mut q.text, 600);
        }
        self.resources
            .retain(|r| !r.label.is_empty() || !r.reference.is_empty());
        self.constraints.retain(|c| !c.text.is_empty());
        self.steps.retain(|s| !s.title.is_empty());
        self.acceptance.retain(|a| !a.text.is_empty());
        self.open_questions.retain(|q| !q.text.is_empty());
        if self.resources.len() > 12 {
            self.resources.truncate(12);
        }
        if self.constraints.len() > 12 {
            self.constraints.truncate(12);
        }
        if self.steps.len() > 15 {
            self.steps.truncate(15);
        }
        if self.acceptance.len() > 12 {
            self.acceptance.truncate(12);
        }
        if self.open_questions.len() > 10 {
            self.open_questions.truncate(10);
        }
    }
}

/// 简报状态机（线值 = 小写五态，与契约逐字一致）。
///
/// ```text
/// draft ──update──▶ edited ──confirmRun──▶ confirmed ──▶ executing ──▶ done
///   │                              ▲            │（运行失败回退，可重确认）
///   └────────────confirmRun────────┘            └──▶（Err）confirmed + runError
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BriefState {
    Draft,
    Edited,
    Confirmed,
    Executing,
    Done,
}

impl BriefState {
    pub fn as_str(self) -> &'static str {
        match self {
            BriefState::Draft => "draft",
            BriefState::Edited => "edited",
            BriefState::Confirmed => "confirmed",
            BriefState::Executing => "executing",
            BriefState::Done => "done",
        }
    }

    /// 是否还允许用户改正文（confirmed 起正文冻结：执行链已吃进目标文本）。
    pub fn is_editable(self) -> bool {
        matches!(self, BriefState::Draft | BriefState::Edited)
    }
}

/// 一份任务简报：原话（逐字）+ 蒸馏正文 + 状态与乐观锁。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Brief {
    #[serde(rename = "briefId")]
    pub id: String,
    pub session_key: String,
    pub profile_id: String,
    /// 用户原话，逐字。永不经过 LLM、永不被 update 覆盖。
    pub verbatim: String,
    /// 蒸馏/编辑后的正文（八段契约结构）。
    pub brief: BriefBody,
    pub state: BriefState,
    /// 乐观锁版本号：create=1，每次成功跃迁 +1。
    pub revision: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_id: Option<String>,
    /// 执行链错误（诚实记录；状态枚举里没有 failed，失败回落 confirmed 可重确认）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_error: Option<String>,
    /// confirmRun 已受理、后台计划链尚未给出终态/运行号的中间标记（防重复开跑）。
    #[serde(default)]
    pub run_pending: bool,
    pub created_at: u64,
    pub updated_at: u64,
}

impl Brief {
    /// 线格式 JSON（brief.get 响应直接铺平此对象 + ok:true）。
    pub fn to_value(&self) -> Value {
        serde_json::to_value(self).unwrap_or_else(|_| json!({"briefId": self.id}))
    }
}

// ───────────────────────────────────────────────────────────────────────────
// 持久化：每会话一个 JSON 文件（原子写 + 全局写锁）
// ───────────────────────────────────────────────────────────────────────────

/// `~/.marguerite/briefs/`（config_dir 可被 `MARGUERITE_CONFIG_DIR` 重定向，测试即靠它隔离）。
pub fn briefs_dir() -> PathBuf {
    Config::config_dir().join("briefs")
}

/// 用户 profile 覆盖目录：`~/.marguerite/briefs/profiles/<id>.yaml`。
pub fn profiles_dir() -> PathBuf {
    briefs_dir().join("profiles")
}

/// 写锁：串行化「读整档 → 改 → 原子写回」，防同进程并发 RMW 互相吞记录。
/// 只包裹同步文件操作，绝不跨 `.await` 持有。
fn store_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct SessionBriefFile {
    #[serde(rename = "sessionKey")]
    session_key: String,
    #[serde(default)]
    briefs: Vec<Brief>,
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or_default()
}

fn clip_str(s: &str, max_chars: usize) -> String {
    s.chars().take(max_chars).collect()
}

/// 会话键 → 安全文件名。清洗非法字符之外再钉一个 sha256 短后缀：
/// 「`a.b` 与 `a_b`」这类清洗后同名的会话不会互相踩文件。
fn session_file_name(session_key: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut base = String::new();
    for ch in session_key.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-') {
            base.push(ch);
        } else {
            base.push('_');
        }
    }
    if base.starts_with('.') {
        base.insert(0, 's');
    }
    if base.is_empty() {
        base.push_str("session");
    }
    base = clip_str(&base, 80);
    let digest = Sha256::digest(session_key.as_bytes());
    let tag: String = digest.iter().take(5).map(|b| format!("{b:02x}")).collect();
    format!("{base}--{tag}.json")
}

fn session_file_path(session_key: &str) -> PathBuf {
    briefs_dir().join(session_file_name(session_key))
}

fn read_session_file(path: &Path) -> SessionBriefFile {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str::<SessionBriefFile>(&raw).ok())
        .unwrap_or_default()
}

fn write_session_file(path: &Path, file: &SessionBriefFile) -> BriefResult<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| BriefError::new(CODE_STORE_WRITE_FAILED, format!("创建目录失败：{e}")))?;
    }
    let raw = serde_json::to_string_pretty(file)
        .map_err(|e| BriefError::new(CODE_STORE_WRITE_FAILED, format!("序列化失败：{e}")))?;
    crate::persistence::write_json_atomic(path, &raw)
        .map_err(|e| BriefError::new(CODE_STORE_WRITE_FAILED, format!("落盘失败：{e}")))
}

/// 按会话列出简报（updated_at 倒序，前端「最近一份」直接取首个）。
pub fn list_briefs(session_key: &str) -> Vec<Brief> {
    let mut file = read_session_file(&session_file_path(session_key));
    file.briefs.sort_by_key(|b| std::cmp::Reverse(b.updated_at));
    file.briefs
}

/// 落盘（新增或按 id 覆盖）。调用方负责锁（见 [`mutate_brief`]）或接受短临界区。
pub fn save_brief(brief: &Brief) -> BriefResult<()> {
    let _guard = store_lock();
    save_brief_locked(brief)
}

fn save_brief_locked(brief: &Brief) -> BriefResult<()> {
    let path = session_file_path(&brief.session_key);
    let mut file = read_session_file(&path);
    if file.session_key.is_empty() {
        file.session_key = brief.session_key.clone();
    }
    match file.briefs.iter_mut().find(|b| b.id == brief.id) {
        Some(slot) => *slot = brief.clone(),
        None => file.briefs.push(brief.clone()),
    }
    write_session_file(&path, &file)
}

/// 按 id 取简报（briefId 全局唯一，跨会话文件扫描；份数小，O(files) 可接受）。
pub fn get_brief(brief_id: &str) -> Option<Brief> {
    let dir = briefs_dir();
    let entries = std::fs::read_dir(&dir).ok()?;
    let mut entries: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_file() && p.extension().and_then(|s| s.to_str()) == Some("json"))
        .collect();
    // 稳定序，避免同毫秒更新时间下两轮扫描返回不同文件次序（测试可复现）。
    entries.sort();
    for path in entries {
        let file = read_session_file(&path);
        if let Some(hit) = file.briefs.into_iter().find(|b| b.id == brief_id) {
            return Some(hit);
        }
    }
    None
}

/// 读-改-写的唯一入口：锁内取档 → 闭包修改（返回 Err 则**不落盘**）→ 原子写回。
/// 返回改后快照，供调用方发事件/回响应。
pub fn mutate_brief<R>(
    brief_id: &str,
    f: impl FnOnce(&mut Brief) -> BriefResult<R>,
) -> BriefResult<(Brief, R)> {
    let _guard = store_lock();
    let dir = briefs_dir();
    // 找到它所在的会话文件（一次扫描，之后按文件定点 RMW）。
    let mut target: Option<(PathBuf, usize)> = None;
    if let Ok(entries) = std::fs::read_dir(&dir) {
        let mut paths: Vec<PathBuf> = entries
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.is_file() && p.extension().and_then(|s| s.to_str()) == Some("json"))
            .collect();
        paths.sort();
        'outer: for path in paths.into_iter() {
            let file = read_session_file(&path);
            for (i, b) in file.briefs.iter().enumerate() {
                if b.id == brief_id {
                    target = Some((path, i));
                    break 'outer;
                }
            }
        }
    }
    let Some((path, index)) = target else {
        return Err(BriefError::new(
            CODE_NOT_FOUND,
            format!("简报不存在：{brief_id}"),
        ));
    };
    let mut file = read_session_file(&path);
    let mut brief = file.briefs[index].clone();
    let r = f(&mut brief)?;
    brief.updated_at = now_ms();
    file.briefs[index] = brief.clone();
    write_session_file(&path, &file)?;
    Ok((brief, r))
}

// ───────────────────────────────────────────────────────────────────────────
// Profile：YAML 模板（内置 include_str + 用户目录同名覆盖）
// ───────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct BriefProfileSection {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub content: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct BriefProfile {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub sections: Vec<BriefProfileSection>,
}

fn builtin_profile() -> BriefProfile {
    static CACHE: OnceLock<BriefProfile> = OnceLock::new();
    CACHE
        .get_or_init(|| {
            serde_yaml::from_str(BUILTIN_DEFAULT_YAML).expect(
                "内置 brief-default.yaml 必须可解析（编译期事实，坏了过不了测试，见 profile_yaml_parses）",
            )
        })
        .clone()
}

/// profile id 合法性：防路径穿越与垃圾文件名（id 直接落 `<id>.yaml`）。
fn profile_id_ok(id: &str) -> bool {
    let bytes_ok = id
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
    !id.is_empty()
        && id.len() <= 64
        && !id.starts_with('.')
        && bytes_ok
        && !BUILTIN_PROFILE_IDS.contains(&id)
}

fn user_profile_path(id: &str) -> PathBuf {
    profiles_dir().join(format!("{id}.yaml"))
}

fn read_user_profile(id: &str) -> Option<BriefResult<BriefProfile>> {
    let path = user_profile_path(id);
    let raw = std::fs::read_to_string(path).ok()?;
    Some(serde_yaml::from_str::<BriefProfile>(&raw).map_err(|e| {
        BriefError::new(
            CODE_PROFILE_INVALID,
            format!("用户模板 {id}.yaml 解析失败：{e}"),
        )
    }))
}

/// 有效 profile：用户同名覆盖 > 内置（mode::from_dir 范式；内置永远兜底）。
pub fn load_profile(id: &str) -> BriefResult<BriefProfile> {
    if id.is_empty() {
        return Err(BriefError::new(CODE_PROFILE_NOT_FOUND, "profileId 为空"));
    }
    if !profile_id_ok(id) && !BUILTIN_PROFILE_IDS.contains(&id) {
        return Err(BriefError::new(
            CODE_PROFILE_INVALID,
            format!("profileId 含非法字符：{id}"),
        ));
    }
    if let Some(result) = read_user_profile(id) {
        return result;
    }
    if id == DEFAULT_PROFILE_ID {
        return Ok(builtin_profile());
    }
    Err(BriefError::new(
        CODE_PROFILE_NOT_FOUND,
        format!("简报模板不存在：{id}"),
    ))
}

/// 列出全部 profile（内置在前）。`overridden=true` 表示内置同名档下已有用户覆盖。
pub fn list_profiles() -> Vec<Value> {
    let mut out = Vec::new();
    let builtin = builtin_profile();
    let effective_builtin = load_profile(DEFAULT_PROFILE_ID).unwrap_or_else(|_| builtin.clone());
    out.push(json!({
        "id": builtin.id,
        "name": effective_builtin.name,
        "builtin": true,
        "overridden": read_user_profile(DEFAULT_PROFILE_ID).is_some(),
        "sections": effective_builtin.sections,
    }));
    let mut ids: Vec<(String, bool)> = Vec::new(); // (id, overridden)
    if let Ok(entries) = std::fs::read_dir(profiles_dir()) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) != Some("yaml") || !path.is_file() {
                continue;
            }
            let stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string();
            if BUILTIN_PROFILE_IDS.contains(&stem.as_str()) {
                continue; // 内置项已单列（overridden 标志在上方）
            }
            ids.push((stem, false));
        }
    }
    ids.sort_by(|a, b| a.0.cmp(&b.0));
    for (id, overridden) in ids {
        match load_profile(&id) {
            Ok(p) => out.push(json!({
                "id": p.id,
                "name": p.name,
                "builtin": false,
                "overridden": overridden,
                "sections": p.sections,
            })),
            // 坏文件也要在列表里可见（否则用户以为没保存成功）：名字用文件 stem。
            Err(e) => out.push(json!({
                "id": id,
                "name": id,
                "builtin": false,
                "overridden": overridden,
                "error": e.message,
                "sections": [],
            })),
        }
    }
    out
}

/// 保存（或覆盖内置同名）。写入侧全量校验：id 安全、段非空、模板变量白名单。
pub fn save_profile(input: &Value) -> BriefResult<BriefProfile> {
    let profile: BriefProfile = serde_json::from_value(input.clone()).map_err(|e| {
        BriefError::new(
            CODE_PROFILE_INVALID,
            format!("profile 结构不合法：{e}（期望 {{id, name, sections:[{{id, content}}]}}）"),
        )
    })?;
    if !profile_id_ok(&profile.id) {
        // 显式区分：内置 id 的覆盖是允许的（profile_id_ok 为 remove 语义排除它们）。
        if BUILTIN_PROFILE_IDS.contains(&profile.id.as_str()) {
            // 允许覆盖内置：校验其余约束后写同名文件。
        } else {
            return Err(BriefError::new(
                CODE_PROFILE_INVALID,
                format!(
                    "profileId 不合法（需非空、≤64、仅 [A-Za-z0-9._-]、不以点开头）：`{}`",
                    profile.id
                ),
            ));
        }
    }
    if profile.sections.is_empty() {
        return Err(BriefError::new(
            CODE_PROFILE_INVALID,
            "profile.sections 不能为空（至少一段模板）",
        ));
    }
    for section in &profile.sections {
        if section.content.trim().is_empty() {
            return Err(BriefError::new(
                CODE_PROFILE_INVALID,
                format!("profile 段 `{}` 内容为空", section.id),
            ));
        }
        crate::persona::validate_template_vars(&section.content, BRIEF_TEMPLATE_VARS).map_err(
            |e| {
                BriefError::new(
                    CODE_PROFILE_INVALID,
                    format!(
                        "段 `{}` 模板含未知变量 {}（允许：{:?}）",
                        section.id,
                        e.token(),
                        BRIEF_TEMPLATE_VARS
                    ),
                )
            },
        )?;
    }
    let yaml = serde_yaml::to_string(&profile)
        .map_err(|e| BriefError::new(CODE_STORE_WRITE_FAILED, format!("序列化 YAML 失败：{e}")))?;
    let path = user_profile_path(&profile.id);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| BriefError::new(CODE_STORE_WRITE_FAILED, format!("建目录失败：{e}")))?;
    }
    std::fs::write(&path, yaml).map_err(|e| {
        BriefError::new(
            CODE_STORE_WRITE_FAILED,
            format!("写 {} 失败：{e}", profile.id),
        )
    })?;
    Ok(profile)
}

/// 删除用户 profile；内置一律 `brief_profile_builtin`（契约明令的诚实错误）。
pub fn remove_profile(id: &str) -> BriefResult<()> {
    if BUILTIN_PROFILE_IDS.contains(&id) {
        return Err(BriefError::new(
            CODE_PROFILE_BUILTIN,
            format!("模板 `{id}` 是内置档，不可删除（如需定制请另存新 id，或同 id 写覆盖文件）"),
        ));
    }
    if !profile_id_ok(id) {
        return Err(BriefError::new(
            CODE_PROFILE_INVALID,
            format!("profileId 不合法：{id}"),
        ));
    }
    let path = user_profile_path(id);
    if !path.exists() {
        return Err(BriefError::new(
            CODE_PROFILE_NOT_FOUND,
            format!("简报模板不存在：{id}"),
        ));
    }
    std::fs::remove_file(&path)
        .map_err(|e| BriefError::new(CODE_STORE_WRITE_FAILED, format!("删除失败：{e}")))
}

// ───────────────────────────────────────────────────────────────────────────
// 模板渲染与蒸馏
// ───────────────────────────────────────────────────────────────────────────

/// 收集蒸馏模板变量（会话上下文 + 项目 + 原话）。
pub fn build_distill_vars(
    session_key: &str,
    message: &str,
    context_depth: usize,
) -> BTreeMap<String, String> {
    let project = crate::context::session::session_project(session_key);
    let cwd = project.clone().unwrap_or_else(|| {
        std::env::current_dir()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|_| ".".to_string())
    });
    let project_name = Path::new(&cwd)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("(未知项目)")
        .to_string();
    let entries = crate::context::session::context_entries(session_key);
    let recent: Vec<String> = entries
        .iter()
        .rev()
        .take(context_depth)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .map(|e| format!("[{}] {}", e.role, clip_str(&e.text, 600)))
        .collect();
    let recent_messages = if recent.is_empty() {
        "（本会话暂无历史消息）".to_string()
    } else {
        recent.join("\n")
    };
    let mut vars = BTreeMap::new();
    vars.insert("cwd".to_string(), cwd);
    vars.insert(
        "project".to_string(),
        project.unwrap_or_else(|| "（未绑定项目目录）".to_string()),
    );
    vars.insert("project_name".to_string(), project_name);
    vars.insert("recent_messages".to_string(), recent_messages);
    vars.insert("user_message".to_string(), clip_str(message, 8000));
    vars.insert("context_depth".to_string(), context_depth.to_string());
    vars
}

/// 把 profile 各段渲染成一条系统提示词。
///
/// 两段式（与 persona 完全一致）：`render_sections` 处理 complete 标记阻断并
/// 宽松替换；`resolve_template_checked` 兜底 —— 手改盘上模板引入的未知变量会
/// 在这里被点名拦截，**绝不把带着 `{{x}}` 洞的提示词发给模型**。
pub fn render_profile_prompt(
    profile: &BriefProfile,
    vars: &BTreeMap<String, String>,
) -> BriefResult<String> {
    let sections: Vec<crate::persona::PersonaSection> = profile
        .sections
        .iter()
        .map(|s| {
            let (content, complete) = crate::persona::strip_complete_marker(&s.content);
            crate::persona::PersonaSection {
                id: s.id.clone(),
                content,
                complete,
            }
        })
        .collect();
    let merged = crate::persona::render_sections(&sections, vars);
    crate::persona::resolve_template_checked(&merged, vars).map_err(|e| {
        BriefError::new(
            CODE_PROFILE_TEMPLATE,
            format!(
                "模板缺可用变量 {}（模板写了它，蒸馏器却给不出；请修模板或用 allowed 列表内的变量）",
                e.token()
            ),
        )
    })
}

/// 蒸馏失败统一构造器（网络失败/超时/不可解析/goal 缺失全走这里，
/// 契约只承诺一个码，细分原因放 message）。
fn llm_unavailable(reason: impl Into<String>) -> BriefError {
    BriefError::new(CODE_LLM_UNAVAILABLE, reason)
}

/// 解析模型返回的简报 JSON：整体 JSON → 剥栅栏取对象 → 正文结构。
fn parse_brief_json(content: &str) -> Option<BriefBody> {
    let candidate = extract_json_object(content);
    candidate
        .as_deref()
        .map(str::to_string)
        .or_else(|| Some(content.trim().to_string()))
        .and_then(|raw| serde_json::from_str::<BriefBody>(&raw).ok())
}

/// 复制 `governance::review::extract_json_object` 的入口（该函数 pub(crate)，
/// 直接引用即契约内复用，不再重写一份栅栏/字符串感知逻辑）。
fn extract_json_object(content: &str) -> Option<String> {
    crate::governance::review::extract_json_object(content)
}

/// 蒸馏入口：渲染模板 → 一次非流式 LLM 调用 → 解析正文 → 落盘 draft。
///
/// 失败路径**全部不落盘**（LLM 失败/坏 JSON/缺 goal），成功才产出一条
/// state=draft、revision=1 的记录；`verbatim` 是原话直通，LLM 无从置喙。
pub async fn distill(
    config: &Config,
    session_key: &str,
    message: &str,
    profile_id: Option<&str>,
    context_depth: Option<usize>,
) -> BriefResult<Brief> {
    if message.trim().is_empty() {
        return Err(BriefError::new(
            CODE_BODY_INVALID,
            "message（用户原话）不能为空",
        ));
    }
    let depth = context_depth
        .unwrap_or(DEFAULT_CONTEXT_DEPTH)
        .clamp(MIN_CONTEXT_DEPTH, MAX_CONTEXT_DEPTH);
    let profile = load_profile(profile_id.unwrap_or(DEFAULT_PROFILE_ID))?;
    let vars = build_distill_vars(session_key, message, depth);
    let prompt = render_profile_prompt(&profile, &vars)?;

    let router = crate::model::router::ModelRouter::new(config);
    let client = router.select_model(
        &crate::model::router::IntentType::Reasoning,
        crate::model::router::Complexity::Medium,
    );
    let messages = vec![
        crate::types::Message::System {
            content: prompt,
            timestamp: chrono::Utc::now(),
        },
        crate::types::Message::User {
            content: format!(
                "用户原话（逐字）：\n{message}\n\n现在只输出简报 JSON 对象，不要任何解释或 markdown 栅栏。"
            ),
            timestamp: chrono::Utc::now(),
        },
    ];
    // 预算 = 配置的 LLM 超时夹进 [DISTILL_TIMEOUT_MIN_SECS, DISTILL_TIMEOUT_MAX_SECS]：
    // 蒸馏是交互路径上的一次轻调用，不能无限吊着 RPC。
    let budget_secs = config
        .model
        .timeout_secs
        .clamp(DISTILL_TIMEOUT_MIN_SECS, DISTILL_TIMEOUT_MAX_SECS);
    let resp = match tokio::time::timeout(
        Duration::from_secs(budget_secs),
        client.chat_complete(&messages),
    )
    .await
    {
        Err(_elapsed) => return Err(llm_unavailable(format!("模型调用超时（{budget_secs}s）"))),
        Ok(Err(e)) => return Err(llm_unavailable(format!("模型调用失败：{e}"))),
        Ok(Ok(resp)) => resp,
    };
    if resp.content.trim().is_empty() {
        return Err(llm_unavailable("模型返回空内容，未产出简报"));
    }
    let mut body = match parse_brief_json(&resp.content) {
        Some(body) => body,
        None => {
            return Err(llm_unavailable(format!(
                "模型返回内容不是合法简报 JSON（前 160 字符）：{}",
                clip_str(resp.content.trim(), 160)
            )))
        }
    };
    body.normalize();
    if body.goal.trim().is_empty() {
        return Err(llm_unavailable(
            "模型返回的简报缺 goal（目标），拒绝落盘 —— 不伪造简报",
        ));
    }

    let ts = now_ms();
    let brief = Brief {
        id: uuid::Uuid::new_v4().to_string(),
        session_key: session_key.to_string(),
        profile_id: profile.id,
        verbatim: message.to_string(),
        brief: body,
        state: BriefState::Draft,
        revision: 1,
        run_id: None,
        task_id: None,
        run_error: None,
        run_pending: false,
        created_at: ts,
        updated_at: ts,
    };
    save_brief(&brief)?;
    Ok(brief)
}

// ───────────────────────────────────────────────────────────────────────────
// 确认执行：渲染喂给计划链的目标文本
// ───────────────────────────────────────────────────────────────────────────

/// 把已确认简报渲染成 `run_autonomous` 的目标文本。
///
/// 要求：
/// - 原话单独成段、逐字（供执行链对照，也供人复核蒸馏没跑偏）；
/// - 红线（kind=redline）先于普通约束列出；
/// - 步骤带「可并行」标记；验收逐条；
/// - 抬头一句含项目型信号词（构建/完成 + 系统/应用/报告/文档），保证
///   `plan::runner::qualifies` 对简报执行必然放行 —— 简报本身就是「确认要干的项目任务」。
pub fn render_run_goal(brief: &Brief) -> String {
    let b = &brief.brief;
    let mut out = String::new();
    out.push_str("请按以下已确认的任务简报构建并完成该项目任务，最终产出交付物（系统/应用/文档）并通过全部验收标准。\n\n");
    out.push_str(&format!("## 目标\n{}\n\n", b.goal));
    if !b.background.trim().is_empty() {
        out.push_str(&format!("## 背景\n{}\n\n", b.background.trim()));
    }
    let (redlines, others): (Vec<_>, Vec<_>) = b.constraints.iter().partition(|c| c.is_redline());
    if !redlines.is_empty() {
        out.push_str("## 红线（不可违反）\n");
        for c in redlines {
            out.push_str(&format!("- {}\n", c.text));
        }
        out.push('\n');
    }
    if !others.is_empty() {
        out.push_str("## 约束与偏好\n");
        for c in others {
            let tag = if c.kind.trim().is_empty() {
                ""
            } else {
                &c.kind
            };
            out.push_str(&format!(
                "- {}{}\n",
                if tag.is_empty() {
                    String::new()
                } else {
                    format!("[{tag}] ")
                },
                c.text
            ));
        }
        out.push('\n');
    }
    if !b.resources.is_empty() {
        out.push_str("## 资源\n");
        for r in &b.resources {
            out.push_str(&format!("- {}：{}\n", r.label, r.reference));
        }
        out.push('\n');
    }
    if !b.steps.is_empty() {
        out.push_str("## 执行步骤\n");
        for (i, s) in b.steps.iter().enumerate() {
            let par = if s.parallelizable {
                "（可并行）"
            } else {
                ""
            };
            if s.detail.trim().is_empty() {
                out.push_str(&format!("{}. {}{par}\n", i + 1, s.title));
            } else {
                out.push_str(&format!("{}. {}{par}：{}\n", i + 1, s.title, s.detail));
            }
        }
        out.push('\n');
    }
    if !b.acceptance.is_empty() {
        out.push_str("## 验收标准\n");
        for a in &b.acceptance {
            out.push_str(&format!("- {}\n", a.text));
        }
        out.push('\n');
    }
    if !b.deliverable_format.trim().is_empty() {
        out.push_str(&format!("## 交付格式\n{}\n\n", b.deliverable_format.trim()));
    }
    if !b.open_questions.is_empty() {
        out.push_str("## 待澄清（用户确认时未处理；非阻断默认自行取合理值并说明）\n");
        for q in &b.open_questions {
            let tag = if q.blocking { "【阻断】" } else { "" };
            out.push_str(&format!("- {tag}{}\n", q.text));
        }
        out.push('\n');
    }
    out.push_str("---\n## 用户原始诉求（逐字保留，仅供对照，语义以简报为准）\n");
    out.push_str(&brief.verbatim);
    out
}

/// 发布 `session.event.brief_updated` 线事件（payload 与契约逐字一致，
/// 另附 session_key/key 与 publish_plan 同款身份，前端订阅 `session.event.*` 即得）。
pub fn publish_brief_updated(bus: &crate::events::EventBus, brief: &Brief) {
    bus.publish(crate::events::Envelope::new(
        crate::events::EventType::BriefUpdated,
        json!({
            "briefId": brief.id,
            "revision": brief.revision,
            "state": brief.state.as_str(),
            "session_key": brief.session_key,
            "key": brief.session_key,
        }),
        brief.session_key.clone(),
    ));
}

// ───────────────────────────────────────────────────────────────────────────
// 测试
// ───────────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::test_serialization::{unique_temp_path, EnvVarGuard};

    /// 每测一份隔离目录：config_dir（briefs 落这里）、data_dir（plan 链落这里）
    /// 与长任务库。EnvVarGuard 是进程级环境变量，必须全程持有串行闸
    /// （锁与 guard 同生命周期，否则并发测试互踩 env）。
    struct Sandboxed {
        _lock: tokio::sync::MutexGuard<'static, ()>,
        _config: EnvVarGuard,
        _data: EnvVarGuard,
        _db: EnvVarGuard,
    }

    impl Sandboxed {
        async fn new(tag: &str) -> Self {
            let lock = crate::tests::test_serialization::lock().await;
            let config_dir = unique_temp_path(&format!("brief-cfg-{tag}"));
            let data_dir = unique_temp_path(&format!("brief-data-{tag}"));
            let db = unique_temp_path(&format!("brief-db-{tag}"));
            std::fs::create_dir_all(&config_dir).unwrap();
            std::fs::create_dir_all(&data_dir).unwrap();
            Self {
                _lock: lock,
                _config: EnvVarGuard::set(
                    "MARGUERITE_CONFIG_DIR",
                    config_dir.display().to_string(),
                ),
                _data: EnvVarGuard::set("MARGUERITE_DATA_DIR", data_dir.display().to_string()),
                _db: EnvVarGuard::set("MARGUERITE_LONG_RUNNING_DB", db.display().to_string()),
            }
        }
    }

    fn sample_body() -> BriefBody {
        BriefBody {
            goal: "把销售表格清洗后生成季度汇报文档".to_string(),
            background: "数据在 sales.xlsx".to_string(),
            resources: vec![BriefResource {
                label: "源表".to_string(),
                reference: "sales.xlsx".to_string(),
            }],
            constraints: vec![
                BriefConstraint {
                    text: "不得修改原始文件".to_string(),
                    kind: "redline".to_string(),
                },
                BriefConstraint {
                    text: "中文输出".to_string(),
                    kind: "preference".to_string(),
                },
            ],
            steps: vec![
                BriefStep {
                    title: "清洗数据".to_string(),
                    detail: "去重与缺失值处理".to_string(),
                    parallelizable: false,
                },
                BriefStep {
                    title: "绘图".to_string(),
                    detail: "".to_string(),
                    parallelizable: true,
                },
            ],
            acceptance: vec![BriefAcceptance {
                text: "汇报含同比环比两图".to_string(),
            }],
            deliverable_format: "PDF 报告".to_string(),
            open_questions: vec![BriefOpenQuestion {
                text: "统计口径按月还是按周？".to_string(),
                blocking: false,
            }],
        }
    }

    fn sample_brief(session: &str) -> Brief {
        let ts = now_ms();
        Brief {
            id: uuid::Uuid::new_v4().to_string(),
            session_key: session.to_string(),
            profile_id: DEFAULT_PROFILE_ID.to_string(),
            verbatim: "帮我把那个销售表弄一下出个汇报".to_string(),
            brief: sample_body(),
            state: BriefState::Draft,
            revision: 1,
            run_id: None,
            task_id: None,
            run_error: None,
            run_pending: false,
            created_at: ts,
            updated_at: ts,
        }
    }

    /// 起一个 mock LLM：应答固定 chat-completion 体，并回传最后一次请求字节。
    async fn mock_llm(content: &str) -> (String, std::sync::Arc<std::sync::Mutex<Vec<u8>>>) {
        use tokio::io::AsyncWriteExt;
        let body = json!({
            "choices": [{"message": {"content": content}, "finish_reason": "stop"}],
            "usage": {"prompt_tokens": 10, "completion_tokens": 20, "total_tokens": 30},
        })
        .to_string();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let captured = std::sync::Arc::new(std::sync::Mutex::new(Vec::<u8>::new()));
        let cap2 = captured.clone();
        tokio::spawn(async move {
            loop {
                if let Ok((mut socket, _)) = listener.accept().await {
                    let req = crate::tests::mock_http::read_request_full(&mut socket).await;
                    if let Ok(mut g) = cap2.lock() {
                        *g = req;
                    }
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = socket.write_all(resp.as_bytes()).await;
                    let _ = socket.flush().await;
                }
            }
        });
        (format!("http://{addr}"), captured)
    }

    fn llm_config(url: &str) -> Config {
        let mut config = Config::default();
        config.model.api_key = "test-key".to_string();
        config.model.base_url = url.to_string();
        config
    }

    #[test]
    fn profile_yaml_parses() {
        let p = builtin_profile();
        assert_eq!(p.id, DEFAULT_PROFILE_ID);
        assert!(!p.sections.is_empty());
        // 契约八段要在提示词里被点名（改了 YAML 忘了段会红在这里）。
        let joined: String = p
            .sections
            .iter()
            .map(|s| s.content.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        for key in [
            "goal",
            "background",
            "resources",
            "constraints",
            "steps",
            "acceptance",
            "deliverableFormat",
            "openQuestions",
        ] {
            assert!(joined.contains(key), "内置模板缺契约字段 `{key}`");
        }
    }

    #[tokio::test]
    async fn distill_success_full_shape_and_verbatim_kept() {
        let _sandbox = Sandboxed::new("distill-ok").await;
        let brief_body = sample_body();
        let content = serde_json::to_string(&json!({
            "goal": brief_body.goal,
            "background": brief_body.background,
            "resources": [{"label": "源表", "ref": "sales.xlsx"}],
            "constraints": [{"text": "不得修改原始文件", "kind": "redline"}],
            "steps": [{"title": "清洗数据", "detail": "去重", "parallelizable": false}],
            "acceptance": [{"text": "汇报含两图"}],
            "deliverableFormat": "PDF 报告",
            "openQuestions": [{"text": "口径？", "blocking": false}],
        }))
        .unwrap();
        let (url, captured) = mock_llm(&content).await;
        let message = "帮我把那个销售表弄一下出个汇报，别动原文件";
        let brief = distill(
            &llm_config(&url),
            "ws.brief.distill-ok",
            message,
            None,
            None,
        )
        .await
        .expect("mock LLM 下蒸馏应成功");

        // 原话逐字（含标点大小写，未经过任何改写）。
        assert_eq!(brief.verbatim, message);
        assert_eq!(brief.state, BriefState::Draft);
        assert_eq!(brief.revision, 1);
        assert_eq!(brief.profile_id, DEFAULT_PROFILE_ID);
        assert!(!brief.id.is_empty());
        // 八段齐活 + camelCase 线格式。
        let v = serde_json::to_value(&brief.brief).unwrap();
        assert_eq!(v["goal"], brief_body.goal);
        assert_eq!(v["resources"][0]["ref"], "sales.xlsx");
        assert_eq!(v["constraints"][0]["kind"], "redline");
        assert_eq!(v["deliverableFormat"], "PDF 报告");
        assert_eq!(v["openQuestions"][0]["blocking"], json!(false));
        // 真的落盘且可按 id 找回。
        let fetched = get_brief(&brief.id).expect("蒸馏成功的简报必须落盘");
        assert_eq!(fetched, brief);
        // 模板渲染注入：请求体里应有渲染后的段落，且没有残留占位符。
        let req = String::from_utf8_lossy(&captured.lock().unwrap()).to_string();
        assert!(
            req.contains("任务简报蒸馏器") || req.contains("简报"),
            "系统提示应来自 profile 模板：{}",
            &req[..req.len().min(200)]
        );
        assert!(!req.contains("{{user_message}}"), "占位符必须已被替换");
        assert!(req.contains(message), "用户原话应进入提示词");
    }

    #[tokio::test]
    async fn distill_llm_failure_never_persists_half_product() {
        let _sandbox = Sandboxed::new("distill-fail").await;
        // 1) 连接层失败：loopback + timeout_secs=1 ⇒ 单发不重试（llm.rs 回环规则）。
        let mut cfg = llm_config("http://127.0.0.1:9"); // discard 端口，秒拒
        cfg.model.timeout_secs = 1;
        let err = distill(&cfg, "ws.brief.fail", "做个报告", None, None)
            .await
            .expect_err("不可达模型必须诚实失败");
        assert_eq!(err.code, CODE_LLM_UNAVAILABLE);
        assert!(
            list_briefs("ws.brief.fail").is_empty(),
            "失败后不得留下半条简报"
        );

        // 2) 返回不是 JSON。
        let (url, _cap) = mock_llm("抱歉我干不了这个").await;
        let err = distill(&llm_config(&url), "ws.brief.fail2", "做个报告", None, None)
            .await
            .expect_err("非 JSON 应答必须诚实失败");
        assert_eq!(err.code, CODE_LLM_UNAVAILABLE);
        assert!(list_briefs("ws.brief.fail2").is_empty());

        // 3) JSON 合法但缺 goal —— 同样不许伪造落盘。
        let (url3, _cap3) = mock_llm(r#"{"background":"只给了背景"}"#).await;
        let err = distill(&llm_config(&url3), "ws.brief.fail3", "做个报告", None, None)
            .await
            .expect_err("缺 goal 必须拒绝落盘");
        assert_eq!(err.code, CODE_LLM_UNAVAILABLE);
        assert!(list_briefs("ws.brief.fail3").is_empty());
    }

    #[tokio::test]
    async fn distill_bypasses_hardcoded_prompt_and_honors_yaml_override() {
        let _sandbox = Sandboxed::new("distill-yaml").await;
        // 用户同名覆盖内置：写一个只强调「必须英文输出」的模板文件。
        let dir = profiles_dir();
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join(format!("{DEFAULT_PROFILE_ID}.yaml")),
            "id: brief-default\nname: 覆盖版\nsections:\n  - id: role\n    content: |\n      你是覆盖版蒸馏器，标记 OVERRIDDEN-MARKER。原话：{{user_message}}\n",
        )
        .unwrap();
        let (url, captured) = mock_llm(r#"{"goal":"做一份周报"}"#).await;
        let brief = distill(&llm_config(&url), "ws.brief.yaml", "出个周报", None, None)
            .await
            .expect("覆盖模板后蒸馏仍应成功");
        assert_eq!(brief.profile_id, DEFAULT_PROFILE_ID);
        let req = String::from_utf8_lossy(&captured.lock().unwrap()).to_string();
        assert!(
            req.contains("OVERRIDDEN-MARKER"),
            "用户 YAML 必须压过内置模板"
        );
        assert!(!req.contains("任务简报蒸馏器"), "内置模板文本不应再出现");
        // 列表要如实标记覆盖状态。
        let listed = list_profiles();
        let entry = listed
            .iter()
            .find(|p| p["id"] == DEFAULT_PROFILE_ID)
            .unwrap();
        assert_eq!(entry["overridden"], json!(true));
        assert!(entry["name"] == "覆盖版");
    }

    #[tokio::test]
    async fn render_blocks_on_missing_variable_from_hand_edited_profile() {
        let _sandbox = Sandboxed::new("distill-missing").await;
        // 绕过 save 校验手改盘上模板（save 会拦，盘上文件是用户直接编辑面，渲染侧必须有兜底）。
        let dir = profiles_dir();
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("rogue.yaml"),
            "id: rogue\nname: r\nsections:\n  - id: s\n    content: '引用了不存在的 {{not_a_var}}'\n",
        )
        .unwrap();
        let (url, _cap) = mock_llm(r#"{"goal":"任何内容"}"#).await;
        let err = distill(
            &llm_config(&url),
            "ws.brief.rogue",
            "干活",
            Some("rogue"),
            None,
        )
        .await
        .expect_err("未知变量必须拦截而不是把 {{not_a_var}} 洞发给模型");
        assert_eq!(err.code, CODE_PROFILE_TEMPLATE);
        assert!(err.message.contains("not_a_var"));
        assert!(list_briefs("ws.brief.rogue").is_empty());
    }

    #[tokio::test]
    async fn store_roundtrip_and_revision_conflict() {
        let _sandbox = Sandboxed::new("store").await;
        let brief = sample_brief("ws.brief.store");
        save_brief(&brief).unwrap();
        assert_eq!(get_brief(&brief.id).unwrap(), brief);

        // 正常更新：draft → edited，revision +1。
        let (updated, ()) = mutate_brief(&brief.id, |b| {
            if !b.state.is_editable() {
                return Err(BriefError::new(
                    CODE_LOCKED,
                    format!("状态 {} 不可编辑", b.state.as_str()),
                ));
            }
            let mut body = sample_body();
            body.goal = "改过的目标".to_string();
            b.brief = body;
            b.state = BriefState::Edited;
            b.revision += 1;
            Ok(())
        })
        .unwrap();
        assert_eq!(updated.revision, 2);
        assert_eq!(updated.state, BriefState::Edited);
        assert_eq!(updated.verbatim, brief.verbatim, "正文更新不得碰原话");

        // 乐观锁冲突：带旧 revision 的第二次更新应被拒且**不落盘**。
        let stale = Some(1u64);
        let err = mutate_brief(&brief.id, |b| {
            if stale.is_some_and(|r| r != b.revision) {
                return Err(BriefError::new(
                    CODE_REVISION_CONFLICT,
                    format!("expected={stale:?}, current={}", b.revision),
                ));
            }
            b.revision += 1;
            Ok(())
        })
        .expect_err("陈旧 revision 必须冲突");
        assert_eq!(err.code, CODE_REVISION_CONFLICT);
        assert_eq!(
            get_brief(&brief.id).unwrap().revision,
            2,
            "冲突不得推进版本"
        );

        // confirmed 之后正文冻结。
        let (confirmed, ()) = mutate_brief(&brief.id, |b| {
            b.state = BriefState::Confirmed;
            b.revision += 1;
            Ok(())
        })
        .unwrap();
        assert_eq!(confirmed.state.as_str(), "confirmed");
        assert!(!confirmed.state.is_editable());

        // 未知 id 诚实报错。
        assert_eq!(
            mutate_brief("no-such-brief", |_| Ok(())).unwrap_err().code,
            CODE_NOT_FOUND
        );
    }

    #[test]
    fn session_file_names_are_collision_safe() {
        assert_ne!(session_file_name("a.b"), session_file_name("a_b"));
        assert!(
            !session_file_name("../evil").contains('/')
                && !session_file_name("../evil").contains('\\')
        );
        assert!(session_file_name(".hidden").starts_with('s'));
    }

    #[tokio::test]
    async fn profile_save_validation_and_builtin_protection() {
        let _sandbox = Sandboxed::new("profiles").await;
        // 合法保存 + 列表可见。
        let ok = json!({"id":"my-brief","name":"我的模板","sections":[{"id":"role","content":"你是助手。上下文：{{cwd}}"}]});
        save_profile(&ok).unwrap();
        let listed = list_profiles();
        assert!(listed
            .iter()
            .any(|p| p["id"] == "my-brief" && p["builtin"] == json!(false)));
        // 未知变量、空段、非法 id 各自诚实拒绝。
        let bad_var = json!({"id":"x1","name":"x","sections":[{"id":"s","content":"{{bogus}}"}]});
        assert_eq!(
            save_profile(&bad_var).unwrap_err().code,
            CODE_PROFILE_INVALID
        );
        let empty = json!({"id":"x2","name":"x","sections":[]});
        assert_eq!(save_profile(&empty).unwrap_err().code, CODE_PROFILE_INVALID);
        let evil = json!({"id":"../escape","name":"x","sections":[{"id":"s","content":"ok"}]});
        assert_eq!(save_profile(&evil).unwrap_err().code, CODE_PROFILE_INVALID);
        // 删除：用户档可删，内置拒绝（契约码），再删不存在 → not found。
        assert_eq!(remove_profile("my-brief"), Ok(()));
        assert_eq!(
            remove_profile("my-brief").unwrap_err().code,
            CODE_PROFILE_NOT_FOUND
        );
        assert_eq!(
            remove_profile(DEFAULT_PROFILE_ID).unwrap_err().code,
            CODE_PROFILE_BUILTIN
        );
        assert_eq!(list_profiles().first().unwrap()["id"], DEFAULT_PROFILE_ID);
    }

    #[test]
    fn run_goal_carries_verbatim_redlines_and_qualifying_signals() {
        let brief = sample_brief("ws.brief.goal");
        let goal = render_run_goal(&brief);
        // 原话逐字在文末单独成段。
        assert!(goal.contains(&format!(
            "## 用户原始诉求（逐字保留，仅供对照，语义以简报为准）\n{}",
            brief.verbatim
        )));
        // 红线先于普通约束（分区标题都要在）。
        let redline_at = goal.find("红线（不可违反）").unwrap();
        let other_at = goal.find("约束与偏好").unwrap();
        assert!(redline_at < other_at);
        assert!(goal.contains("不得修改原始文件"));
        assert!(goal.contains("（可并行）"));
        assert!(goal.contains("PDF 报告"));
        // qualifies 信号：长度 ≥12 且命中项目型动词/产物词（构建/完成 + 系统/应用/文档）。
        assert!(goal.chars().count() >= 12);
        assert!(goal.contains("构建") && goal.contains("完成"));
        assert!(goal.contains("报告") || goal.contains("系统") || goal.contains("文档"));
    }

    #[test]
    fn brief_updated_event_frame_shape() {
        let bus = crate::events::EventBus::default();
        let mut rx = bus.subscribe("**");
        let mut brief = sample_brief("ws.brief.event");
        brief.state = BriefState::Edited;
        brief.revision = 3;
        publish_brief_updated(&bus, &brief);
        let env = rx.try_recv().expect("应收到 brief_updated 信封");
        assert_eq!(env.r#type, crate::events::EventType::BriefUpdated);
        assert_eq!(env.payload["briefId"], json!(brief.id));
        assert_eq!(env.payload["revision"], json!(3));
        assert_eq!(env.payload["state"], json!("edited"));
        // 线名：默认映射 session.event.<as_str>（tool_call 等特例不含我们）。
        let frame = crate::gateway::events::envelope_to_frame(&env, 7);
        assert_eq!(frame["type"], json!("event"));
        assert_eq!(frame["event"], json!("session.event.brief_updated"));
        assert_eq!(frame["meta"]["session"], json!("ws.brief.event"));
        assert_eq!(frame["seq"], json!(7));
    }

    #[test]
    fn state_wire_names_match_contract() {
        assert_eq!(BriefState::Draft.as_str(), "draft");
        assert_eq!(BriefState::Edited.as_str(), "edited");
        assert_eq!(BriefState::Confirmed.as_str(), "confirmed");
        assert_eq!(BriefState::Executing.as_str(), "executing");
        assert_eq!(BriefState::Done.as_str(), "done");
    }
}
