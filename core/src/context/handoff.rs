//! 交接包（Handoff Pack）：**能中断就交接，不能中断才压缩**。
//!
//! # 为什么不是「压缩换个名字」
//!
//! 压缩是**有损**的：它把历史摘要成一段文本，续跑只能看见摘要作者认为重要的内容。
//! 交接包是**结构化转移**：把「下一段必须知道什么」显式列出来，并允许下一段
//! 从原会话台账/文件/计划里按引用回查。它不试图保留对话原文，而是回答三个问题：
//!
//! 1. **目标是什么**（goal）
//! 2. **现在到哪了**（completed / todo / decisions）
//! 3. **下一句该做什么**（next_step / failed_attempts）
//!
//! # 必须带走 / 可丢弃的判定依据
//!
//! 判据只有一条：**能不能从工作区或台账重新推导**。
//!
//! - **必须带走**：目标、下一步、关键决策、失败尝试、待办、涉及文件。
//!   这些只存在于对话里，或重新推导要再读一遍全部历史（等于没省）。
//! - **可丢弃**：逐字对话、工具输出全文、思考过程、寒暄/确认、完整 diff/日志。
//!   它们能从原会话台账、工具产物或 git 重新取；带走只会重新制造 token 成本。
//! - **可选**：分支/提交/未提交文件/测试结果。能从 git 现场探测，探测失败时用
//!   交接时快照兜底。
//!
//! # 诚实边界
//!
//! - 纯规则抽取，不调 LLM；只认显式线索与具体标记，拿不准就不写。
//! - `next_step` 是**硬字段**：抽不出来就不产包（返回错误，调用方回落压缩）；
//!   绝不编一个「继续」冒充下一步。
//! - `failed_attempts` 字段**必须存在**；没有可归因失败时是空数组 +
//!   `source_gaps` 说明原因，而不是删掉字段。
//! - 包只写 `config_dir()/handoff/`；不碰工作区、不碰 git 历史。

use std::collections::HashSet;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::context::compact_state::CompactState;
use crate::context::session::ContextEntry;
use crate::persistence::config::Config;

/// 交接包目录（`config_dir()/handoff`）。
pub const HANDOFF_DIR: &str = "handoff";
/// 包 schema 版本（字段语义变更才升）。
pub const PACK_SCHEMA: u8 = 1;
/// 每类最多列出的条数。
pub const MAX_ITEMS: usize = 8;
/// 单条正文最大字符数。
pub const MAX_ITEM_CHARS: usize = 160;
/// 涉及文件最大条数。
pub const MAX_FILES: usize = 20;
/// 注入渲染的字符预算（与 `continuity::BRIEF_CHAR_BUDGET` 同量级）。
pub const RENDER_CHAR_BUDGET: usize = 1_400;

/// 一条交接项。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandoffItem {
    pub text: String,
    /// 来源：`plan` / `user` / `assistant` / `summary`。
    pub source: String,
    /// 证据（如 `session:12` / `plan:step-1`）。
    pub evidence: String,
}

/// 一条失败尝试。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FailedAttempt {
    /// 尝试了什么。
    pub attempt: String,
    /// 为什么失败 / 下一步不该再怎么做。
    pub why: String,
    /// 证据（`session:3` / `plan:blocked-step`）。
    pub evidence: String,
}

/// 抽取规模统计（证明「没有把整个历史搬走」）。
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SourceStats {
    /// 扫描了多少条会话条目。
    pub entries_scanned: usize,
    /// 被扫描条目的总字符数（截断后）。
    pub chars_in: usize,
    /// 交接包自身渲染后的字符数。
    pub chars_out: usize,
    /// 被丢弃（未进包）的条目数。
    pub dropped_entries: usize,
}

/// 交接包。字段名就是机器可读契约，新增字段必须带 `#[serde(default)]`。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HandoffPack {
    pub schema: u8,
    pub session: String,
    pub project_path: Option<String>,
    pub created_at_ms: u64,
    /// 源条目摘要哈希：用于「同一状态不重复产包」。
    pub source_digest: String,
    pub goal: String,
    pub completed: Vec<HandoffItem>,
    pub todo: Vec<HandoffItem>,
    pub decisions: Vec<HandoffItem>,
    pub files: Vec<String>,
    pub failed_attempts: Vec<FailedAttempt>,
    pub next_step: String,
    /// 必须带走的字段名（判据见模块头）。
    pub must_carry: Vec<String>,
    /// 可丢弃的内容类别（判据见模块头）。
    pub discardable: Vec<String>,
    /// 哪些字段为什么是空的（宁缺毋滥）。
    pub source_gaps: Vec<String>,
    pub source_stats: SourceStats,
    /// 工作区快照（分支/提交/未提交/改动文件）；没有则为 `None`。
    #[serde(default)]
    pub workspace: Option<CompactState>,
}

/// 交接包构建错误。
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum HandoffError {
    #[error("会话没有任何可交接内容（无消息、无计划）")]
    EmptySession,
    #[error("交接包缺少目标：无法从会话或计划里确定 goal")]
    MissingGoal,
    #[error("交接包缺少 next_step：抽不出下一步时不产包，回落压缩")]
    MissingNextStep,
    #[error("交接包缺少 failed_attempts 字段（必须存在，允许空数组）")]
    MissingFailedAttempts,
    #[error("交接包 schema 不匹配：{0}")]
    InvalidSchema(String),
    #[error("交接包读写失败：{0}")]
    Io(String),
}

/// 字段的携带等级。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CarryClass {
    /// 必须带走：只存在于对话里，或重新推导要重读全部历史。
    MustCarry,
    /// 可选：能从 git/台账现场探测；探测失败时用快照兜底。
    Optional,
    /// 可丢弃：能从原会话/工具产物/git 重新取。
    Discardable,
}

/// 携带等级的唯一判定表。新增字段必须在这里显式归类。
pub fn carry_class(field: &str) -> CarryClass {
    match field {
        "goal" | "next_step" | "decisions" | "failed_attempts" | "todo" | "files" => {
            CarryClass::MustCarry
        }
        "completed" | "branch" | "last_commit" | "dirty_files" | "test_status" => {
            CarryClass::Optional
        }
        "raw_messages" | "tool_outputs" | "thinking" | "chitchat" | "full_diff" | "logs" => {
            CarryClass::Discardable
        }
        _ => CarryClass::Optional,
    }
}

fn clip(s: &str, max: usize) -> String {
    let t = s.trim();
    if t.chars().count() <= max {
        t.to_string()
    } else {
        let mut out: String = t.chars().take(max).collect();
        out.push('…');
        out
    }
}

fn contains_any(text: &str, cues: &[&str]) -> bool {
    let lower = text.to_lowercase();
    cues.iter().any(|cue| lower.contains(cue))
}

fn is_completion(text: &str) -> bool {
    contains_any(
        text,
        &[
            "已完成",
            "已修复",
            "已通过",
            "完成",
            "搞定",
            "通过了",
            "done",
            "completed",
            "fixed",
            "passed",
        ],
    )
}

fn is_todo(text: &str) -> bool {
    contains_any(
        text,
        &[
            "待办",
            "下一步",
            "接下来",
            "还需要",
            "需要处理",
            "尚未",
            "todo",
            "next step",
            "remaining",
            "pending",
        ],
    )
}

fn is_decision(text: &str) -> bool {
    contains_any(
        text,
        &[
            "决定",
            "采用",
            "就用",
            "选型",
            "方案定",
            "最终选",
            "改用",
            "decided",
            "choose",
            "adopt",
            "settle on",
        ],
    )
}

fn is_failure(text: &str) -> bool {
    contains_any(
        text,
        &[
            "失败",
            "报错",
            "错误码",
            "不行",
            "不工作",
            "崩溃",
            "error",
            "failed",
            "crash",
            "doesn't work",
            "does not work",
        ],
    )
}

fn looks_like_question(text: &str) -> bool {
    let t = text.trim();
    t.ends_with('?')
        || t.ends_with('？')
        || [
            "怎么",
            "如何",
            "为什么",
            "什么",
            "哪",
            "是否",
            "能不能",
            "可不可以",
        ]
        .iter()
        .any(|p| t.to_lowercase().starts_with(p))
}

fn push_item(
    items: &mut Vec<HandoffItem>,
    text: &str,
    source: &str,
    evidence: String,
    seen: &mut HashSet<String>,
) {
    if items.len() >= MAX_ITEMS {
        return;
    }
    let clipped = clip(text, MAX_ITEM_CHARS);
    let key = clipped.to_lowercase();
    if clipped.is_empty() || !seen.insert(key) {
        return;
    }
    items.push(HandoffItem {
        text: clipped,
        source: source.to_string(),
        evidence,
    });
}

fn push_failure(
    items: &mut Vec<FailedAttempt>,
    text: &str,
    evidence: String,
    seen: &mut HashSet<String>,
) {
    if items.len() >= MAX_ITEMS {
        return;
    }
    let attempt = clip(text, MAX_ITEM_CHARS);
    let key = attempt.to_lowercase();
    if attempt.is_empty() || !seen.insert(key) {
        return;
    }
    items.push(FailedAttempt {
        attempt: clip(text, 120),
        why: clip(text, MAX_ITEM_CHARS),
        evidence,
    });
}

/// 纯函数构建：调用方传入条目、计划与工作区快照；`at_ms` 不读墙钟。
pub fn build(
    session: &str,
    project_path: Option<&str>,
    entries: &[ContextEntry],
    plan: Option<&crate::plan::PlanHandoff>,
    workspace: Option<CompactState>,
    at_ms: u64,
) -> Result<HandoffPack, HandoffError> {
    if entries.is_empty() && plan.is_none() {
        return Err(HandoffError::EmptySession);
    }
    let mut completed = Vec::new();
    let mut todo = Vec::new();
    let mut decisions = Vec::new();
    let mut failed_attempts = Vec::new();
    let mut seen_completed = HashSet::new();
    let mut seen_todo = HashSet::new();
    let mut seen_decision = HashSet::new();
    let mut seen_failure = HashSet::new();

    let mut first_user: Option<String> = None;
    let mut last_user: Option<String> = None;
    let mut chars_in = 0usize;

    for (index, entry) in entries.iter().enumerate() {
        let text = entry.text.trim();
        if text.is_empty() {
            continue;
        }
        chars_in = chars_in.saturating_add(text.chars().count());
        let role = entry.role.as_str();
        if role == "user" {
            if first_user.is_none() {
                first_user = Some(text.to_string());
            }
            last_user = Some(text.to_string());
        }
        // 失败尝试：优先于完成项（一条「已修复 B 的失败」既含完成也含失败，不能两边都算）。
        if is_failure(text) {
            push_failure(
                &mut failed_attempts,
                text,
                format!("session:{index}"),
                &mut seen_failure,
            );
            continue;
        }
        if is_completion(text) {
            push_item(
                &mut completed,
                text,
                role,
                format!("session:{index}"),
                &mut seen_completed,
            );
        }
        if is_todo(text) {
            push_item(
                &mut todo,
                text,
                role,
                format!("session:{index}"),
                &mut seen_todo,
            );
        }
        if is_decision(text) {
            push_item(
                &mut decisions,
                text,
                role,
                format!("session:{index}"),
                &mut seen_decision,
            );
        }
    }

    // 计划状态优先于文本抽取：它们是结构化的，文本抽取只做补漏。
    let mut plan_completed = Vec::new();
    let mut plan_todo = Vec::new();
    if let Some(p) = plan {
        for title in &p.completed {
            plan_completed.push(HandoffItem {
                text: clip(title, MAX_ITEM_CHARS),
                source: "plan".to_string(),
                evidence: format!("plan:{}", p.plan_id),
            });
        }
        for title in &p.pending {
            plan_todo.push(HandoffItem {
                text: clip(title, MAX_ITEM_CHARS),
                source: "plan".to_string(),
                evidence: format!("plan:{}", p.plan_id),
            });
        }
        for title in &p.blocked {
            if failed_attempts.len() < MAX_ITEMS {
                failed_attempts.push(FailedAttempt {
                    attempt: clip(title, 120),
                    why: "计划步骤失败/阻塞".to_string(),
                    evidence: format!("plan:{}", p.plan_id),
                });
            }
        }
    }
    // 计划项排前面；文本项去重后追加。
    plan_completed.extend(completed);
    plan_todo.extend(todo);
    let completed = dedupe_items(plan_completed);
    let todo = dedupe_items(plan_todo);

    let goal = plan
        .map(|p| p.title.trim().to_string())
        .filter(|t| !t.is_empty())
        .or_else(|| first_user.as_deref().map(|t| clip(t, 200)))
        .filter(|t| !t.is_empty())
        .ok_or(HandoffError::MissingGoal)?;

    let next_step = plan
        .and_then(|p| p.current_step.clone())
        .filter(|t| !t.trim().is_empty())
        .or_else(|| todo.first().map(|i| i.text.clone()))
        .or_else(|| {
            last_user
                .as_deref()
                .filter(|t| !looks_like_question(t))
                .map(|t| clip(t, 200))
        })
        .filter(|t| !t.trim().is_empty())
        .ok_or(HandoffError::MissingNextStep)?;

    let mut files: Vec<String> = Vec::new();
    let mut seen_files: HashSet<String> = HashSet::new();
    if let Some(state) = &workspace {
        for path in state.open_files.iter().chain(state.dirty_files.iter()) {
            let p = path.trim();
            if !p.is_empty() && seen_files.insert(p.to_string()) && files.len() < MAX_FILES {
                files.push(p.to_string());
            }
        }
    }

    let mut source_gaps: Vec<String> = Vec::new();
    if plan.is_none() {
        source_gaps.push("active_plan: 本会话没有进行中的计划；目标/待办来自会话文本".to_string());
    }
    if failed_attempts.is_empty() {
        source_gaps
            .push("failed_attempts: 本会话没有可归因的失败记录（字段存在，空数组）".to_string());
    }
    if files.is_empty() {
        source_gaps.push("files: 本会话没有文件变更记录".to_string());
    }
    if completed.is_empty() {
        source_gaps.push("completed: 未抽取到明确的完成项".to_string());
    }
    if decisions.is_empty() {
        source_gaps.push("decisions: 未抽取到明确的关键决策".to_string());
    }
    if workspace.is_none() {
        source_gaps.push("workspace: 未采集到分支/提交/未提交文件快照".to_string());
    }

    let mut pack = HandoffPack {
        schema: PACK_SCHEMA,
        session: session.to_string(),
        project_path: project_path.map(str::to_string),
        created_at_ms: at_ms,
        source_digest: digest_entries(entries),
        goal,
        completed,
        todo,
        decisions,
        files,
        failed_attempts,
        next_step,
        must_carry: [
            "goal",
            "next_step",
            "decisions",
            "failed_attempts",
            "todo",
            "files",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect(),
        discardable: [
            "raw_messages",
            "tool_outputs",
            "thinking",
            "chitchat",
            "full_diff",
            "logs",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect(),
        source_gaps,
        source_stats: SourceStats {
            entries_scanned: entries.len(),
            chars_in,
            chars_out: 0,
            dropped_entries: 0,
        },
        workspace,
    };
    pack.source_stats.dropped_entries = entries.len().saturating_sub(
        pack.completed
            .len()
            .saturating_add(pack.todo.len())
            .saturating_add(pack.decisions.len())
            .saturating_add(pack.failed_attempts.len()),
    );
    pack.source_stats.chars_out = render(&pack).map(|s| s.chars().count()).unwrap_or(0);
    validate(&pack)?;
    Ok(pack)
}

fn dedupe_items(items: Vec<HandoffItem>) -> Vec<HandoffItem> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for item in items {
        if out.len() >= MAX_ITEMS {
            break;
        }
        let key = item.text.to_lowercase();
        if seen.insert(key) {
            out.push(item);
        }
    }
    out
}

fn digest_entries(entries: &[ContextEntry]) -> String {
    let mut s = String::new();
    for e in entries {
        s.push_str(&e.role);
        s.push('\u{1f}');
        s.push_str(e.text.trim());
        s.push('\u{1e}');
    }
    crate::context::prefix_guard::sha256_hex(&s)
}

/// 校验结构字段：`goal` 非空、`next_step` 非空、`failed_attempts` 字段存在。
pub fn validate(pack: &HandoffPack) -> Result<(), HandoffError> {
    if pack.schema != PACK_SCHEMA {
        return Err(HandoffError::InvalidSchema(format!(
            "期望 {PACK_SCHEMA}，实际 {}",
            pack.schema
        )));
    }
    if pack.goal.trim().is_empty() {
        return Err(HandoffError::MissingGoal);
    }
    if pack.next_step.trim().is_empty() {
        return Err(HandoffError::MissingNextStep);
    }
    // 结构上字段一定在，但序列化后可能被 `skip_serializing` 之类改掉；以 JSON 为准。
    let v = serde_json::to_value(pack).map_err(|e| HandoffError::Io(e.to_string()))?;
    validate_json(&v)
}

/// JSON 级校验：字段存在性（防止未来 serde 标注把字段漏掉）。
pub fn validate_json(v: &serde_json::Value) -> Result<(), HandoffError> {
    let goal = v.get("goal").and_then(|x| x.as_str()).unwrap_or("");
    if goal.trim().is_empty() {
        return Err(HandoffError::MissingGoal);
    }
    let next = v.get("next_step").and_then(|x| x.as_str()).unwrap_or("");
    if next.trim().is_empty() {
        return Err(HandoffError::MissingNextStep);
    }
    if !v
        .get("failed_attempts")
        .map(|x| x.is_array())
        .unwrap_or(false)
    {
        return Err(HandoffError::MissingFailedAttempts);
    }
    Ok(())
}

/// 渲染成可注入文本（预算内；`失败尝试` 标签始终存在，空时写「无记录」）。
pub fn render(pack: &HandoffPack) -> Option<String> {
    if pack.goal.trim().is_empty() || pack.next_step.trim().is_empty() {
        return None;
    }
    let mut lines: Vec<String> = Vec::new();
    lines.push("## 交接包（上一段任务的结构化交接，供本段直接接续）".to_string());
    lines.push("- 接续纪律：从下面的「下一步」继续；不要自行另起下一步。".to_string());
    lines.push(format!("- 目标：{}", clip(&pack.goal, 200)));
    lines.push(format!("- 下一步：{}", clip(&pack.next_step, 200)));
    if pack.failed_attempts.is_empty() {
        lines.push(format!(
            "- 失败尝试：无记录（{}）",
            pack.source_gaps
                .iter()
                .find(|g| g.contains("failed_attempts"))
                .map(|s| s.as_str())
                .unwrap_or("本会话没有可归因的失败记录")
        ));
    } else {
        lines.push("- 失败尝试：".to_string());
        for f in &pack.failed_attempts {
            lines.push(format!("  · {}（{}）", clip(&f.attempt, 120), f.evidence));
        }
    }
    if !pack.decisions.is_empty() {
        lines.push("- 关键决策：".to_string());
        for d in &pack.decisions {
            lines.push(format!("  · {}", clip(&d.text, 120)));
        }
    }
    if !pack.files.is_empty() {
        lines.push(format!("- 涉及文件（{}）：", pack.files.len()));
        for p in pack.files.iter().take(8) {
            lines.push(format!("  · {p}"));
        }
        if pack.files.len() > 8 {
            lines.push(format!("  · …（其余 {} 项省略）", pack.files.len() - 8));
        }
    }
    if !pack.completed.is_empty() {
        lines.push("- 已完成：".to_string());
        for c in &pack.completed {
            lines.push(format!("  · {}", clip(&c.text, 120)));
        }
    }
    if !pack.todo.is_empty() {
        lines.push("- 待办：".to_string());
        for t in &pack.todo {
            lines.push(format!("  · {}", clip(&t.text, 120)));
        }
    }
    let discard = pack.discardable.join(" / ");
    lines.push(format!(
        "- 丢弃：{discard}（原文/工具输出留在原会话与产物，不搬进本段）"
    ));

    let mut out = String::new();
    let mut used = 0usize;
    for line in lines {
        let cost = line.chars().count() + 1;
        if used + cost > RENDER_CHAR_BUDGET {
            if RENDER_CHAR_BUDGET.saturating_sub(used) > 12 {
                let room = RENDER_CHAR_BUDGET.saturating_sub(used + 2);
                let clipped: String = line.chars().take(room).collect();
                out.push('\n');
                out.push_str(&clipped);
                out.push('…');
            }
            break;
        }
        used += cost;
        out.push('\n');
        out.push_str(&line);
    }
    Some(out)
}

/// 包目录（`config_dir()/handoff`）。
pub fn handoff_dir() -> PathBuf {
    Config::config_dir().join(HANDOFF_DIR)
}

fn safe_name(session: &str) -> String {
    let cleaned: String = session
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let truncated: String = cleaned.chars().take(120).collect();
    if truncated.is_empty() {
        return "default".to_string();
    }
    if cleaned == session && cleaned.chars().count() <= 120 {
        return truncated;
    }
    // 只有清洗或截断改变了输入时才加哈希，既保留旧文件兼容，又避免
    // `a:b` 与 `a_b`、以及长前缀相同的两个会话共用一份交接包。
    let digest = crate::context::prefix_guard::sha256_hex(session);
    format!("{}-{}", truncated, &digest[..16])
}

/// 单会话包路径。
pub fn pack_path(session: &str) -> PathBuf {
    handoff_dir().join(format!("{}.json", safe_name(session)))
}

/// 最近一份包路径（供新会话自动接续）。
pub fn latest_path() -> PathBuf {
    handoff_dir().join("latest.json")
}

/// 原子写入单会话包 + `latest.json`。
pub fn store(pack: &HandoffPack) -> Result<PathBuf, HandoffError> {
    validate(pack)?;
    let raw = serde_json::to_string_pretty(pack).map_err(|e| HandoffError::Io(e.to_string()))?;
    let path = pack_path(&pack.session);
    let previous = match std::fs::read_to_string(&path) {
        Ok(previous) => Some(previous),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(HandoffError::Io(error.to_string())),
    };
    crate::persistence::write_json_atomic(&path, &raw)
        .map_err(|e| HandoffError::Io(e.to_string()))?;
    if let Err(error) = crate::persistence::write_json_atomic(&latest_path(), &raw) {
        let rollback = match previous {
            Some(previous) => crate::persistence::write_json_atomic(&path, &previous)
                .map_err(|rollback_error| rollback_error.to_string()),
            None => {
                std::fs::remove_file(&path).map_err(|rollback_error| rollback_error.to_string())
            }
        };
        if let Err(rollback_error) = rollback {
            return Err(HandoffError::Io(format!(
                "{error}；单会话包回滚也失败：{rollback_error}"
            )));
        }
        return Err(HandoffError::Io(error.to_string()));
    }
    Ok(path)
}

/// 旧版文件名（只用于读取迁移前的交接包，不再用于写入）。
fn legacy_pack_path(session: &str) -> PathBuf {
    let cleaned: String = session
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let truncated: String = cleaned.chars().take(120).collect();
    let name = if truncated.is_empty() {
        "default".to_string()
    } else {
        truncated
    };
    handoff_dir().join(format!("{name}.json"))
}

/// 读取单会话包（损坏/校验失败一律 `None`，不臆造）。
pub fn load_for_session(session: &str) -> Option<HandoffPack> {
    let current = pack_path(session);
    if current.exists() {
        read_pack(&current)
    } else {
        read_pack(&legacy_pack_path(session))
    }
}

/// 读取最近一份包。
pub fn load_latest() -> Option<HandoffPack> {
    read_pack(&latest_path())
}

fn read_pack(path: &std::path::Path) -> Option<HandoffPack> {
    let raw = std::fs::read_to_string(path).ok()?;
    let pack: HandoffPack = serde_json::from_str(&raw).ok()?;
    validate(&pack).ok()?;
    Some(pack)
}

/// 生产入口：采集会话台账 + 计划 + 工作区 → 构建并落盘。
///
/// `snapshot_count` 由调用方从 `context_status` 传入（避免本函数再取一次台账锁）。
pub fn build_and_store(
    session: &str,
    project_path: Option<&str>,
    snapshot_count: u32,
    at_ms: u64,
) -> Result<HandoffPack, HandoffError> {
    let entries = crate::context::session::context_entries(session);
    let plan = crate::plan::handoff_summary(session);
    let workspace = Some(crate::context::compact_state::collect_for(
        session,
        project_path,
        snapshot_count,
    ));
    let pack = build(
        session,
        project_path,
        &entries,
        plan.as_ref(),
        workspace,
        at_ms,
    )?;
    store(&pack)?;
    Ok(pack)
}

/// 新会话自动接续：最近包与当前项目**必须一致**才注入（含「都为 None」）。
pub fn latest_block_for_project(project: Option<&str>) -> Option<String> {
    let pack = load_latest()?;
    if pack.project_path.as_deref() != project {
        return None;
    }
    render(&pack)
}

/// 交接包配置读取：单测下没有显式配置目录覆盖时**不碰磁盘**，返回 `None`。
fn config_snapshot() -> Option<Config> {
    #[cfg(test)]
    {
        Config::current_config_dir_override()?;
    }
    Config::load().ok()
}

/// 开关是否启用（默认 false 于读取失败；正常配置默认 true）。
pub fn enabled() -> bool {
    config_snapshot()
        .map(|c| c.context.handoff.enabled)
        .unwrap_or(false)
}

/// 新会话是否自动注入交接包。
pub fn new_session_inject_enabled() -> bool {
    config_snapshot()
        .map(|c| c.context.handoff.enabled && c.context.handoff.new_session_inject)
        .unwrap_or(false)
}

/// 软阈值比例（窗口 × ratio）。
pub fn handoff_ratio() -> f64 {
    config_snapshot()
        .map(|c| c.context.handoff.ratio)
        .unwrap_or(0.60)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::compact_state::CompactState;

    fn entry(role: &str, text: &str, at_ms: u64) -> ContextEntry {
        ContextEntry {
            role: role.to_string(),
            text: text.to_string(),
            tokens: text.chars().count() as u64,
            at_ms,
        }
    }

    fn sample_entries() -> Vec<ContextEntry> {
        vec![
            entry("user", "任务：整理发布检查清单，最终采用方案 A", 1),
            entry("user", "补充：方案 B 的失败错误码是 E42，不要再试", 2),
            entry("assistant", "已完成发布脚本审查，下一步补齐回滚检查", 3),
            entry("user", "继续第 3 步，只回复 OK", 4),
        ]
    }

    #[test]
    fn pack_carries_goal_next_step_failures_and_decisions() {
        let pack = build("s1", None, &sample_entries(), None, None, 100).expect("应能产包");
        assert!(pack.goal.contains("发布检查清单"));
        assert!(pack.next_step.contains("回滚检查") || pack.next_step.contains("继续第 3 步"));
        assert!(!pack.decisions.is_empty(), "应抽出「采用方案 A」");
        assert!(pack
            .failed_attempts
            .iter()
            .any(|f| f.attempt.contains("E42") || f.why.contains("E42")));
        assert!(!pack.completed.is_empty(), "应抽出「已完成」");
    }

    #[test]
    fn missing_next_step_is_an_error_not_a_fake_continue() {
        let entries = vec![
            entry("user", "任务：检查发布流程", 1),
            entry("user", "这个检查够了吗？", 2),
            entry("assistant", "已完成静态检查", 3),
        ];
        let err = build("s2", None, &entries, None, None, 100).expect_err("没有下一步应拒绝");
        assert_eq!(err, HandoffError::MissingNextStep);
    }

    #[test]
    fn empty_session_is_rejected() {
        let err = build("s3", None, &[], None, None, 100).expect_err("空会话不得产包");
        assert_eq!(err, HandoffError::EmptySession);
    }

    #[test]
    fn failed_attempts_field_must_exist_even_when_empty() {
        let entries = vec![entry("user", "任务：写一个 README，下一步先列大纲", 1)];
        let mut pack = build("s4", None, &entries, None, None, 100).expect("应能产包");
        pack.failed_attempts.clear();
        assert!(validate(&pack).is_ok(), "空数组合法（字段存在）");
        let mut v = serde_json::to_value(&pack).expect("序列化");
        v.as_object_mut().unwrap().remove("failed_attempts");
        assert_eq!(
            validate_json(&v).expect_err("删字段必须判红"),
            HandoffError::MissingFailedAttempts
        );
    }

    #[test]
    fn missing_next_step_field_is_red_at_json_level() {
        let mut v = serde_json::to_value(
            build("s5", None, &sample_entries(), None, None, 100).expect("应能产包"),
        )
        .expect("序列化");
        v["next_step"] = serde_json::json!("");
        assert_eq!(
            validate_json(&v).expect_err("空 next_step 必须判红"),
            HandoffError::MissingNextStep
        );
        v.as_object_mut().unwrap().remove("next_step");
        assert_eq!(
            validate_json(&v).expect_err("缺 next_step 必须判红"),
            HandoffError::MissingNextStep
        );
    }

    #[test]
    fn pack_does_not_copy_the_whole_history() {
        let mut entries = Vec::new();
        for i in 0..200 {
            entries.push(entry(
                if i % 2 == 0 { "user" } else { "assistant" },
                &format!("第 {i} 轮：这是一段很长的过程文本，用来验证交接包不会把整个历史搬走。"),
                i as u64,
            ));
        }
        entries.push(entry("user", "最终决定采用方案 A；下一步补齐回滚检查", 999));
        let pack = build("s6", None, &entries, None, None, 1000).expect("应能产包");
        assert_eq!(pack.source_stats.entries_scanned, 201);
        assert!(
            pack.source_stats.chars_out < pack.source_stats.chars_in,
            "输出 {} 必须小于输入 {}",
            pack.source_stats.chars_out,
            pack.source_stats.chars_in
        );
        assert!(pack.completed.len() <= MAX_ITEMS);
        assert!(pack.todo.len() <= MAX_ITEMS);
        assert!(pack.decisions.len() <= MAX_ITEMS);
    }

    #[test]
    fn render_has_both_guard_labels_and_respects_budget() {
        let pack = build("s7", None, &sample_entries(), None, None, 100).expect("应能产包");
        let text = render(&pack).expect("应可渲染");
        assert!(text.contains("下一步："), "{text}");
        assert!(text.contains("失败尝试："), "{text}");
        assert!(text.chars().count() <= RENDER_CHAR_BUDGET + 2);
    }

    #[test]
    fn empty_failed_attempts_still_renders_the_label() {
        let entries = vec![entry("user", "决定采用 SQLite；下一步写迁移脚本", 1)];
        let pack = build("s8", None, &entries, None, None, 100).expect("应能产包");
        let text = render(&pack).expect("应可渲染");
        assert!(text.contains("失败尝试：无记录"), "{text}");
    }

    #[test]
    fn carry_classes_encode_rederivable_rule() {
        assert_eq!(carry_class("next_step"), CarryClass::MustCarry);
        assert_eq!(carry_class("failed_attempts"), CarryClass::MustCarry);
        assert_eq!(carry_class("branch"), CarryClass::Optional);
        assert_eq!(carry_class("raw_messages"), CarryClass::Discardable);
        assert_eq!(carry_class("tool_outputs"), CarryClass::Discardable);
    }

    #[test]
    fn store_and_load_roundtrip_with_isolated_config_dir() {
        let dir = std::env::temp_dir().join(format!(
            "mgt-handoff-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).expect("建临时目录");
        Config::set_config_dir_override(dir.clone());
        let pack = build(
            "s9",
            Some("/tmp/project"),
            &sample_entries(),
            None,
            None,
            100,
        )
        .expect("应能产包");
        store(&pack).expect("落盘");
        assert!(load_for_session("s9").is_some());
        assert!(load_latest().is_some());
        assert_eq!(pack_path("s9").parent(), Some(handoff_dir().as_path()));
        crate::persistence::OVERRIDE_CONFIG_DIR.with(|c| *c.borrow_mut() = None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn session_file_names_are_injective_and_keep_legacy_simple_names() {
        assert_eq!(pack_path("plain"), handoff_dir().join("plain.json"));
        assert_ne!(pack_path("a:b"), pack_path("a_b"));
        assert_ne!(pack_path("a:b"), handoff_dir().join("a_b.json"));
    }

    #[test]
    fn latest_write_failure_rolls_back_the_session_pack() {
        let _serial = crate::tests::test_serialization::lock_blocking();
        let dir = std::env::temp_dir().join(format!(
            "mgt-handoff-rollback-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).expect("建临时目录");
        Config::set_config_dir_override(dir.clone());
        let pack = build(
            "rollback",
            Some("proj-a"),
            &sample_entries(),
            None,
            None,
            100,
        )
        .expect("应能产包");
        std::fs::create_dir_all(latest_path()).expect("让 latest 成为目录以拒绝写入");

        let error = store(&pack).expect_err("latest 写失败必须返回错误");
        assert!(!error.to_string().contains("回滚也失败"), "{error}");
        assert!(
            !pack_path("rollback").exists(),
            "latest 写失败后，新写入的单会话包必须被回滚"
        );
        crate::persistence::OVERRIDE_CONFIG_DIR.with(|c| *c.borrow_mut() = None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn latest_block_only_matches_same_project() {
        let dir = std::env::temp_dir().join(format!(
            "mgt-handoff-proj-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).expect("建临时目录");
        Config::set_config_dir_override(dir.clone());
        let pack =
            build("s10", Some("proj-a"), &sample_entries(), None, None, 100).expect("应能产包");
        store(&pack).expect("落盘");
        assert!(latest_block_for_project(Some("proj-a")).is_some());
        assert!(
            latest_block_for_project(Some("proj-b")).is_none(),
            "跨项目不得串味"
        );
        assert!(latest_block_for_project(None).is_none());
        crate::persistence::OVERRIDE_CONFIG_DIR.with(|c| *c.borrow_mut() = None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn plan_items_are_preferred_over_text_extraction() {
        let plan = crate::plan::PlanHandoff {
            plan_id: "p1".to_string(),
            title: "发布流程改造".to_string(),
            current_step: Some("补齐回滚检查".to_string()),
            completed: vec!["审查脚本".to_string()],
            pending: vec!["补齐回滚检查".to_string(), "跑全量门禁".to_string()],
            blocked: vec!["尝试 B 方案".to_string()],
        };
        let pack = build("s11", None, &sample_entries(), Some(&plan), None, 100).expect("应能产包");
        assert!(pack.goal.contains("发布流程改造"));
        assert_eq!(pack.next_step, "补齐回滚检查");
        assert!(pack
            .failed_attempts
            .iter()
            .any(|f| f.attempt == "尝试 B 方案"));
    }

    #[test]
    fn workspace_files_are_deduped_and_bounded() {
        let workspace = CompactState {
            open_files: vec!["a.rs".to_string(), "a.rs".to_string()],
            dirty_files: vec!["b.rs".to_string()],
            ..Default::default()
        };
        let pack =
            build("s12", None, &sample_entries(), None, Some(workspace), 100).expect("应能产包");
        assert_eq!(pack.files, vec!["a.rs", "b.rs"]);
    }
}
