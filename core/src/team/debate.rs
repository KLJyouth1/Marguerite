//! 编队辩论（P1-02）：把 `converge_debate` 接进真实执行链路。
//!
//! # 触发条件（可配，默认值见 [`DebateConfig::default`]）
//!
//! 1. **候选角色评分冲突**：同一写节点有两个可选 Worker，最高分与次高分差
//!    小于 `score_margin`（默认 0.15）→ 由辩论选角色。
//! 2. **预算/时限冲突**：至少两个就绪节点，且「并行（代价 2）」与
//!    「串行（代价 1）」两个可行方案的代价差超过 `budget_ratio`（默认 0.20）
//!    → 由辩论选宽度。
//!
//! 检测顺序：先角色评分冲突，再预算冲突。第三类「专家意见分歧」需要执行后的
//! 文本比较，当前版本未接入（不做假触发）；本版本已满足「至少两类」。
//!
//! 不命中任一条件时 [`detect`] 返回 `None`，**不发起任何模型调用**；编排器只在
//! 开关打开时调用本模块，关闭时零额外模型调用、零额外 token。
//!
//! # 硬上界
//!
//! - 最多 `max_rounds`（默认 2）轮；
//! - 每轮每个参与方的输出上限 `max_tokens_per_round`（默认 256，直接传给
//!   `ModelRouter::chat_for_capped` 的 `max_tokens`）；
//! - 累计 token 上限 `max_total_tokens`（默认 768），每次模型调用后检查，超限立即停；
//! - 整场辩论墙钟上限 `timeout_ms`（默认 20000），超时回退默认方案。
//!
//! 超限/超时/异常/无收敛 → 按**既定优先级**裁决：估算代价低 > 自带评分高 >
//! 参与方 id 字典序；事件里写 `fallbackReason`，绝不静默吞掉。

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::Utc;
use serde_json::{json, Value};

use crate::agent::team::{converge_debate, DebateArgument};
use crate::events::EventBus;
use crate::model::llm::TokenUsage;
use crate::model::router::{Complexity, IntentType, ModelRouter};
use crate::types::Message;

use super::audit::{TeamAuditEvent, TeamEventKind};
use super::bridge::TeamPlan;
use super::formation::RolePlan;
use super::routing::RoleKind;

/// 辩论开关环境变量（默认关闭）。
pub const TEAM_DEBATE_ENV: &str = "MARGUERITE_TEAM_DEBATE";
/// 评分冲突阈值。
pub const SCORE_MARGIN_ENV: &str = "MARGUERITE_TEAM_DEBATE_SCORE_MARGIN";
/// 预算冲突阈值。
pub const BUDGET_RATIO_ENV: &str = "MARGUERITE_TEAM_DEBATE_BUDGET_RATIO";
/// 最大轮数。
pub const MAX_ROUNDS_ENV: &str = "MARGUERITE_TEAM_DEBATE_MAX_ROUNDS";
/// 每轮输出 token 上限。
pub const MAX_TOKENS_PER_ROUND_ENV: &str = "MARGUERITE_TEAM_DEBATE_MAX_TOKENS_PER_ROUND";
/// 累计 token 上限。
pub const MAX_TOTAL_TOKENS_ENV: &str = "MARGUERITE_TEAM_DEBATE_MAX_TOTAL_TOKENS";
/// 墙钟超时（毫秒）。
pub const TIMEOUT_MS_ENV: &str = "MARGUERITE_TEAM_DEBATE_TIMEOUT_MS";

/// 辩论配置（默认关闭）。
#[derive(Debug, Clone, PartialEq)]
pub struct DebateConfig {
    /// 是否启用。
    pub enabled: bool,
    /// 候选评分冲突阈值。
    pub score_margin: f64,
    /// 预算冲突阈值（0..1）。
    pub budget_ratio: f64,
    /// 最多轮数（硬上界 1..=4）。
    pub max_rounds: u32,
    /// 每参与方每轮输出上限。
    pub max_tokens_per_round: u32,
    /// 累计 token 上限。
    pub max_total_tokens: u32,
    /// 整场墙钟超时。
    pub timeout_ms: u64,
}

impl Default for DebateConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            score_margin: 0.15,
            budget_ratio: 0.20,
            max_rounds: 2,
            max_tokens_per_round: 256,
            max_total_tokens: 768,
            timeout_ms: 20_000,
        }
    }
}

impl DebateConfig {
    /// 从进程环境读取；开关默认关闭。
    pub fn from_env() -> Self {
        let defaults = Self::default();
        Self {
            enabled: parse_flag(std::env::var(TEAM_DEBATE_ENV).ok().as_deref()),
            score_margin: env_f64(SCORE_MARGIN_ENV, defaults.score_margin),
            budget_ratio: env_f64(BUDGET_RATIO_ENV, defaults.budget_ratio).clamp(0.0, 1.0),
            max_rounds: env_u32(MAX_ROUNDS_ENV, defaults.max_rounds).clamp(1, 4),
            max_tokens_per_round: env_u32(
                MAX_TOKENS_PER_ROUND_ENV,
                defaults.max_tokens_per_round,
            )
            .clamp(64, 2048),
            max_total_tokens: env_u32(MAX_TOTAL_TOKENS_ENV, defaults.max_total_tokens)
                .clamp(128, 8192),
            timeout_ms: env_u64(TIMEOUT_MS_ENV, defaults.timeout_ms).clamp(1000, 120_000),
        }
    }

    /// 是否启用。
    pub fn is_enabled(&self) -> bool {
        self.enabled
    }
}

/// 触发条件（结构化写进事件）。
#[derive(Debug, Clone, PartialEq)]
pub enum DebateTrigger {
    /// 候选角色评分冲突。
    ScoreConflict {
        /// 最高分。
        top: f64,
        /// 次高分。
        second: f64,
        /// 阈值。
        margin: f64,
    },
    /// 预算/时限冲突。
    BudgetConflict {
        /// 低代价方案代价。
        cheap_cost: f64,
        /// 高代价方案代价。
        expensive_cost: f64,
        /// 实际相对差（0..1）。
        ratio: f64,
        /// 触发阈值。
        threshold: f64,
    },
}

impl DebateTrigger {
    /// 稳定 kind。
    pub fn kind(&self) -> &'static str {
        match self {
            DebateTrigger::ScoreConflict { .. } => "score_conflict",
            DebateTrigger::BudgetConflict { .. } => "budget_conflict",
        }
    }

    /// 结构化细节。
    pub fn to_data(&self) -> Value {
        match self {
            DebateTrigger::ScoreConflict {
                top,
                second,
                margin,
            } => json!({
                "kind": "score_conflict",
                "top": top,
                "second": second,
                "margin": margin,
            }),
            DebateTrigger::BudgetConflict {
                cheap_cost,
                expensive_cost,
                ratio,
                threshold,
            } => json!({
                "kind": "budget_conflict",
                "cheapCost": cheap_cost,
                "expensiveCost": expensive_cost,
                "ratio": ratio,
                "threshold": threshold,
            }),
        }
    }
}

/// 一个候选方案（角色或宽度）。
#[derive(Debug, Clone)]
pub struct DebateCandidate {
    /// 参与方 id（也是 `converge_debate` 的角色名）。
    pub id: String,
    /// 人类可读标签。
    pub label: String,
    /// 落地时要换成的角色 id（角色冲突）。
    pub role: Option<String>,
    /// 落地时要设的并行宽度（预算冲突）。
    pub width: Option<u32>,
    /// 确定性自带评分（用于触发判定与回退优先级）。
    pub score: f64,
    /// 估算相对代价（用于预算冲突与回退优先级）。
    pub cost: f64,
    /// 方案依据。
    pub rationale: String,
}

/// 一次辩论设置。
#[derive(Debug, Clone)]
pub struct DebateSetup {
    /// 触发条件。
    pub trigger: DebateTrigger,
    /// 决策问题。
    pub question: String,
    /// 角色冲突时受影响的节点。
    pub target_node: Option<String>,
    /// 默认方案（超时回退用）。
    pub default_winner: String,
    /// 参与方（至少 2 个）。
    pub candidates: Vec<DebateCandidate>,
}

/// 一个参与方的最终记录。
#[derive(Debug, Clone, PartialEq)]
pub struct DebateParticipant {
    /// 参与方 id。
    pub id: String,
    /// 标签。
    pub label: String,
    /// 角色（如适用）。
    pub role: Option<String>,
    /// 宽度（如适用）。
    pub width: Option<u32>,
    /// 自带评分。
    pub score: f64,
    /// 估算代价。
    pub cost: f64,
    /// 模型主张（未调用模型时为 `None`）。
    pub claim: Option<String>,
    /// 模型给出的证据强度（未调用模型时为 `None`）。
    pub evidence: Option<f64>,
}

/// token 消耗。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DebateTokens {
    /// 输入 token。
    pub input: u32,
    /// 输出 token。
    pub output: u32,
    /// 总 token。
    pub total: u32,
}

/// 辩论裁决（可核对结构）。
#[derive(Debug, Clone)]
pub struct DebateDecision {
    /// 裁决 id。
    pub debate_id: String,
    /// 触发条件。
    pub trigger: DebateTrigger,
    /// 决策问题。
    pub question: String,
    /// 参与方。
    pub participants: Vec<DebateParticipant>,
    /// 胜出参与方 id。
    pub winner: String,
    /// 裁决依据。
    pub rationale: String,
    /// 实际轮数。
    pub rounds: u32,
    /// 耗时（毫秒）。
    pub elapsed_ms: u64,
    /// token 消耗。
    pub tokens: DebateTokens,
    /// 降级原因（成功收敛为 `None`）。
    pub fallback_reason: Option<String>,
    /// 实际落地结果（`node:<id>.role=<role>` / `width=<n>`）。
    pub applied: String,
}

impl DebateDecision {
    /// 事件 data（camelCase，与 `team.dispatch.decided` 的 data 命名风格一致）。
    pub fn to_data(&self) -> Value {
        json!({
            "debateId": self.debate_id,
            "trigger": self.trigger.to_data(),
            "question": self.question,
            "participants": self.participants.iter().map(|p| json!({
                "id": p.id,
                "label": p.label,
                "role": p.role,
                "width": p.width,
                "score": p.score,
                "cost": p.cost,
                "claim": p.claim,
                "evidence": p.evidence,
            })).collect::<Vec<_>>(),
            "winner": self.winner,
            "rationale": self.rationale,
            "rounds": self.rounds,
            "elapsedMs": self.elapsed_ms,
            "tokens": {
                "input": self.tokens.input,
                "output": self.tokens.output,
                "total": self.tokens.total,
            },
            "fallbackReason": self.fallback_reason,
            "applied": self.applied,
        })
    }
}

fn parse_flag(value: Option<&str>) -> bool {
    let value = value.unwrap_or("").trim().to_ascii_lowercase();
    matches!(value.as_str(), "1" | "true" | "on" | "yes")
}

fn env_f64(name: &str, default: f64) -> f64 {
    std::env::var(name)
        .ok()
        .and_then(|v| v.trim().parse::<f64>().ok())
        .filter(|v| v.is_finite())
        .unwrap_or(default)
}

fn env_u32(name: &str, default: u32) -> u32 {
    std::env::var(name)
        .ok()
        .and_then(|v| v.trim().parse::<u32>().ok())
        .unwrap_or(default)
}

fn env_u64(name: &str, default: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
        .unwrap_or(default)
}

fn role_score(role: &RolePlan) -> f64 {
    0.6 + f64::from(role.budget_bp) / 100_000.0
}

fn role_candidate(role: &RolePlan) -> DebateCandidate {
    DebateCandidate {
        id: role.id.clone(),
        label: format!("{}（{} 档）", role.id, role.tier.as_str()),
        role: Some(role.id.clone()),
        width: None,
        score: role_score(role),
        cost: 1.0,
        rationale: role.rationale.clone(),
    }
}

/// 检测触发条件；`None` = 走原路径，不发起任何模型调用。
pub fn detect(plan: &TeamPlan, config: &DebateConfig) -> Option<DebateSetup> {
    if !config.enabled {
        return None;
    }
    let workers: Vec<&RolePlan> = plan
        .formation
        .roles
        .iter()
        .filter(|role| role.kind == RoleKind::Worker)
        .collect();

    // ① 候选角色评分冲突：同一写节点有两个可用 Worker。
    if workers.len() >= 2 {
        if let Some(node) = plan
            .spec
            .nodes()
            .iter()
            .find(|node| node.write && workers.iter().any(|role| role.id == node.role))
        {
            // 不用 `?`：找不到当前角色时只跳过本条件，不能让整个 `detect`
            // 提前返回而漏掉后面的预算冲突检测。
            let current = workers.iter().find(|role| role.id == node.role);
            let alternative = workers
                .iter()
                .filter(|role| role.id != node.role)
                .min_by_key(|role| role.id.clone());
            if let (Some(current), Some(alternative)) = (current, alternative) {
                let mut scores = [role_score(current), role_score(alternative)];
                scores.sort_by(|a, b| b.total_cmp(a));
                if scores[0] - scores[1] < config.score_margin {
                    // 把非当前角色排在第一：同分时 `converge_debate` 取首个严格最大，
                    // 让辩论文本（证据强度）成为真正的决定因素，而不是默认沿用旧角色。
                    let candidates = vec![role_candidate(alternative), role_candidate(current)];
                    return Some(DebateSetup {
                        trigger: DebateTrigger::ScoreConflict {
                            top: scores[0],
                            second: scores[1],
                            margin: config.score_margin,
                        },
                        question: format!(
                            "节点 {} 应由哪个执行子体承担（两个候选都可执行、工具域一致）？",
                            node.id
                        ),
                        target_node: Some(node.id.clone()),
                        default_winner: node.role.clone(),
                        candidates,
                    });
                }
            }
        }
    }

    // ② 预算/时限冲突：至少两个就绪节点，并行 vs 串行的代价差超过阈值。
    let ready = plan
        .spec
        .nodes()
        .iter()
        .filter(|node| node.deps.is_empty())
        .count();
    let cheap_cost = 1.0_f64;
    let expensive_cost = 2.0_f64;
    let ratio = (expensive_cost - cheap_cost) / expensive_cost;
    if ready >= 2 && ratio > config.budget_ratio {
        let candidates = vec![
            DebateCandidate {
                id: "parallel".to_string(),
                label: "并行（宽度 2，代价 2）".to_string(),
                role: None,
                width: Some(2),
                score: 0.8,
                cost: expensive_cost,
                rationale: "两个就绪节点可同批派发，耗时更短但并发代价更高".to_string(),
            },
            DebateCandidate {
                id: "economy".to_string(),
                label: "串行（宽度 1，代价 1）".to_string(),
                role: None,
                width: Some(1),
                score: 0.8,
                cost: cheap_cost,
                rationale: "逐节点串行，代价最低但总耗时更长".to_string(),
            },
        ];
        return Some(DebateSetup {
            trigger: DebateTrigger::BudgetConflict {
                cheap_cost,
                expensive_cost,
                ratio,
                threshold: config.budget_ratio,
            },
            question: "本轮编队应按并行宽度 2 还是串行宽度 1 执行？".to_string(),
            target_node: None,
            default_winner: "economy".to_string(),
            candidates,
        });
    }

    None
}

/// 既定优先级：代价低 > 自带评分高 > id 字典序。
pub fn priority_winner(candidates: &[DebateCandidate]) -> Option<&DebateCandidate> {
    candidates.iter().min_by(|a, b| {
        a.cost
            .total_cmp(&b.cost)
            .then_with(|| b.score.total_cmp(&a.score))
            .then_with(|| a.id.cmp(&b.id))
    })
}

fn apply(
    plan: &mut TeamPlan,
    setup: &DebateSetup,
    candidate: &DebateCandidate,
) -> Result<String, String> {
    if let Some(role) = &candidate.role {
        let node_id = setup
            .target_node
            .as_deref()
            .ok_or_else(|| "角色裁决缺少目标节点".to_string())?;
        plan.spec
            .set_node_role(node_id, role.clone(), RoleKind::Worker)
            .map_err(|err| err.to_string())?;
        if let Some(current) = plan.node_roles.get_mut(node_id) {
            *current = role.clone();
        }
        return Ok(format!("node:{node_id}.role={role}"));
    }
    if let Some(width) = candidate.width {
        plan.width.base = width;
        plan.width.ceiling = width;
        return Ok(format!("width={width}"));
    }
    Err("候选方案既不是角色也不是宽度".to_string())
}

enum LoopEnd {
    Converged {
        winner: String,
        summary: String,
        rounds: u32,
    },
    Fallback {
        reason: String,
        rounds: u32,
    },
}

async fn ask_participant(
    router: &ModelRouter,
    config: &DebateConfig,
    candidate: &DebateCandidate,
    question: &str,
) -> Result<(String, f64, TokenUsage), String> {
    let system = "你是编队决策辩论的参与方（DEBATE_PARTICIPANT）。只输出你的主张与证据，不要复述问题。";
    let user = format!(
        "决策问题：{question}\n\
         你的候选方案：{}\n\
         方案依据：{}\n\
         估算代价：{:.2}\n\
         请严格输出三行：\n\
         主张：<不超过两句话>\n\
         证据强度：<0.0-1.0 的数字>\n\
         依据：<一句话>\n\
         输出上限 {} token。",
        candidate.label,
        truncate(&candidate.rationale, 200),
        candidate.cost,
        config.max_tokens_per_round
    );
    let prompt_chars = system.chars().count() + user.chars().count();
    let messages = vec![
        Message::System {
            content: system.to_string(),
            timestamp: Utc::now(),
        },
        Message::User {
            content: user,
            timestamp: Utc::now(),
        },
    ];
    let response = router
        .chat_for_capped(
            &IntentType::General,
            Complexity::Medium,
            &messages,
            Some(config.max_tokens_per_round),
        )
        .await
        .map_err(|err| err.to_string())?;
    // provider 未返回 usage 时按 4 字符≈1 token 估算，保证 token 上界仍然生效
    // （不是所有 OpenAI 兼容实现都回 usage）。
    let mut usage = response.usage;
    if usage.total_tokens == 0 {
        usage.prompt_tokens = (prompt_chars / 4) as u32;
        usage.completion_tokens = (response.content.chars().count() / 4) as u32;
        usage.total_tokens = usage.prompt_tokens.saturating_add(usage.completion_tokens);
    }
    let evidence = parse_evidence(&response.content).unwrap_or(candidate.score);
    let claim = extract_claim(&response.content);
    Ok((claim, evidence, usage))
}

fn extract_claim(text: &str) -> String {
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let claim = line
            .strip_prefix("主张：")
            .or_else(|| line.strip_prefix("主张:"))
            .or_else(|| line.strip_prefix("CLAIM:"))
            .or_else(|| line.strip_prefix("CLAIM："))
            .unwrap_or(line);
        return truncate(claim.trim(), 240);
    }
    String::new()
}

fn parse_evidence(text: &str) -> Option<f64> {
    for line in text.lines() {
        let line = line.trim();
        let rest = line
            .strip_prefix("证据强度：")
            .or_else(|| line.strip_prefix("证据强度:"))
            .or_else(|| line.strip_prefix("EVIDENCE:"))
            .or_else(|| line.strip_prefix("EVIDENCE："));
        let Some(rest) = rest else {
            continue;
        };
        let rest = rest.trim();
        let percent = rest.ends_with('%');
        let raw = rest.trim_end_matches('%').trim();
        let Ok(value) = raw.parse::<f64>() else {
            continue;
        };
        let value = if percent { value / 100.0 } else { value };
        if value.is_finite() {
            return Some(value.clamp(0.0, 1.0));
        }
    }
    None
}

fn truncate(text: &str, max: usize) -> String {
    let mut out: String = text.chars().take(max).collect();
    if text.chars().count() > max {
        out.push('…');
    }
    out
}

/// 检测 + 辩论 + 落地；关闭/无触发返回 `None`，不产生任何模型调用。
pub async fn maybe_decide(
    router: &Arc<ModelRouter>,
    config: &DebateConfig,
    plan: &mut TeamPlan,
    session: &str,
    bus: Option<&Arc<EventBus>>,
) -> Option<DebateDecision> {
    if !config.enabled {
        return None;
    }
    let setup = detect(plan, config)?;
    let started = Instant::now();
    let mut participants: Vec<DebateParticipant> = setup
        .candidates
        .iter()
        .map(|candidate| DebateParticipant {
            id: candidate.id.clone(),
            label: candidate.label.clone(),
            role: candidate.role.clone(),
            width: candidate.width,
            score: candidate.score,
            cost: candidate.cost,
            claim: None,
            evidence: None,
        })
        .collect();
    let mut tokens = DebateTokens::default();
    // 超时分支看不到循环内部的完成轮数，用原子计数保底：裁决结构里的 `rounds`
    // 必须是**真实已完成轮数**，而不是超时后一律写 0。
    let completed_rounds = AtomicU32::new(0);

    let loop_result = tokio::time::timeout(
        Duration::from_millis(config.timeout_ms),
        async {
            for round in 1..=config.max_rounds {
                let mut arguments = Vec::new();
                for (index, candidate) in setup.candidates.iter().enumerate() {
                    if tokens.total >= config.max_total_tokens {
                        return LoopEnd::Fallback {
                            reason: "token_budget_exhausted".to_string(),
                            rounds: round,
                        };
                    }
                    match ask_participant(router, config, candidate, &setup.question).await {
                        Ok((claim, evidence, usage)) => {
                            tokens.input = tokens.input.saturating_add(usage.prompt_tokens);
                            tokens.output = tokens.output.saturating_add(usage.completion_tokens);
                            tokens.total = tokens
                                .total
                                .saturating_add(usage.total_tokens.max(usage.prompt_tokens + usage.completion_tokens));
                            if let Some(participant) = participants.get_mut(index) {
                                participant.claim = Some(claim.clone());
                                participant.evidence = Some(evidence);
                            }
                            arguments.push(
                                DebateArgument::new(candidate.id.clone(), claim.clone())
                                    .with_reasoning(claim)
                                    .with_evidence(evidence),
                            );
                        }
                        Err(err) => {
                            return LoopEnd::Fallback {
                                reason: format!("model_error: {err}"),
                                rounds: round,
                            };
                        }
                    }
                    if tokens.total >= config.max_total_tokens {
                        return LoopEnd::Fallback {
                            reason: "token_budget_exhausted".to_string(),
                            rounds: round,
                        };
                    }
                }
                let outcome = converge_debate(&arguments);
                completed_rounds.store(round, Ordering::SeqCst);
                if outcome.converged {
                    if let Some(winner) = outcome.winner {
                        return LoopEnd::Converged {
                            winner,
                            summary: outcome.summary,
                            rounds: round,
                        };
                    }
                }
            }
            LoopEnd::Fallback {
                reason: "no_convergence".to_string(),
                rounds: config.max_rounds,
            }
        },
    )
    .await;

    let (winner, rationale, rounds, fallback_reason) = match loop_result {
        Err(_) => (
            setup.default_winner.clone(),
            "辩论超时，回退默认方案".to_string(),
            completed_rounds.load(Ordering::SeqCst),
            Some("timeout".to_string()),
        ),
        Ok(LoopEnd::Converged {
            winner,
            summary,
            rounds,
        }) => (winner, summary, rounds, None),
        Ok(LoopEnd::Fallback { reason, rounds }) => {
            let fallback = priority_winner(&setup.candidates)
                .map(|candidate| candidate.id.clone())
                .unwrap_or_else(|| setup.default_winner.clone());
            (
                fallback,
                format!(
                    "辩论未收敛（{reason}），按优先级裁决：代价低 > 评分高 > id 字典序"
                ),
                rounds,
                Some(reason),
            )
        }
    };

    let chosen = setup
        .candidates
        .iter()
        .find(|candidate| candidate.id == winner)
        .cloned()
        .or_else(|| {
            setup
                .candidates
                .iter()
                .find(|candidate| candidate.id == setup.default_winner)
                .cloned()
        });
    let (winner, applied, fallback_reason) = match chosen {
        Some(candidate) => match apply(plan, &setup, &candidate) {
            Ok(applied) => (candidate.id, applied, fallback_reason),
            Err(err) => {
                let default = setup
                    .candidates
                    .iter()
                    .find(|candidate| candidate.id == setup.default_winner)
                    .cloned();
                let applied = default
                    .as_ref()
                    .and_then(|candidate| apply(plan, &setup, candidate).ok())
                    .unwrap_or_else(|| "noop".to_string());
                (
                    default.map(|candidate| candidate.id).unwrap_or(winner),
                    applied,
                    Some(format!("apply_failed: {err}")),
                )
            }
        },
        None => {
            let applied = "noop".to_string();
            (
                setup.default_winner.clone(),
                applied,
                Some("winner_missing".to_string()),
            )
        }
    };

    let decision = DebateDecision {
        debate_id: format!(
            "debate-{}-{}",
            Utc::now().timestamp_millis(),
            &uuid::Uuid::new_v4().to_string()[..8]
        ),
        trigger: setup.trigger,
        question: setup.question,
        participants,
        winner: winner.clone(),
        rationale,
        rounds,
        elapsed_ms: started.elapsed().as_millis() as u64,
        tokens,
        fallback_reason: fallback_reason.clone(),
        applied,
    };

    if let Some(reason) = &fallback_reason {
        tracing::warn!(
            debate_id = %decision.debate_id,
            reason = %reason,
            "编队辩论降级：按优先级回退默认方案"
        );
    }
    let event = TeamAuditEvent::new(
        TeamEventKind::DebateDecided,
        plan.formation.formation_id.clone(),
    )
    .with_reason(decision.rationale.clone())
    .with_data(decision.to_data());
    crate::governance::settlement::record(session, event.payload());
    if let Some(bus) = bus {
        bus.publish(event.envelope(session));
    }
    Some(decision)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::AgentMode;
    use crate::team::bridge::{self, BridgeRequest, BridgeTask};

    fn plan_with(tasks: Vec<BridgeTask>) -> TeamPlan {
        let request = BridgeRequest {
            goal: "辩论触发测试".to_string(),
            strategy: AgentMode::ExpertTeam,
            tasks,
        };
        bridge::plan(&request, std::path::Path::new(".")).expect("应可编译")
    }

    #[test]
    fn disabled_config_detects_nothing() {
        let plan = plan_with(vec![
            BridgeTask::new("t1", "编码A", "修改 src/a/x.rs", "工程师"),
            BridgeTask::new("t2", "编码B", "修改 src/b/y.rs", "工程师"),
        ]);
        let config = DebateConfig::default();
        assert!(!config.enabled);
        assert!(detect(&plan, &config).is_none());
    }

    #[test]
    fn enabled_but_no_conflict_returns_none() {
        // Solo：一个主控节点、零 Worker、零就绪并行候选 → 不触发，走原路径。
        let request = BridgeRequest {
            goal: "解释一下闭包".to_string(),
            strategy: AgentMode::Solo,
            tasks: Vec::new(),
        };
        let plan = bridge::plan(&request, std::path::Path::new(".")).expect("Solo 应可编译");
        let config = DebateConfig {
            enabled: true,
            ..Default::default()
        };
        assert!(detect(&plan, &config).is_none());
    }

    #[test]
    fn role_score_conflict_triggers_with_two_workers() {
        let plan = plan_with(vec![
            BridgeTask::new("t1", "编码A", "修改 src/a/x.rs", "工程师"),
            BridgeTask::new("t2", "编码B", "修改 src/b/y.rs", "工程师"),
        ]);
        let config = DebateConfig {
            enabled: true,
            ..Default::default()
        };
        let setup = detect(&plan, &config).expect("两个 Worker 应触发评分冲突");
        assert_eq!(setup.trigger.kind(), "score_conflict");
        assert!(setup.target_node.is_some());
        assert_eq!(setup.candidates.len(), 2);
        assert_ne!(setup.candidates[0].id, setup.default_winner);
    }

    #[test]
    fn budget_conflict_triggers_with_two_ready_nodes_and_one_worker() {
        // 一个编码 Worker + 一个只读测试角色：Worker 只有一个，角色冲突不成立，
        // 两个就绪节点触发「并行 vs 串行」的代价冲突。
        let plan = plan_with(vec![
            BridgeTask::new("t1", "编码A", "修改 src/a/x.rs", "工程师"),
            BridgeTask::new("t2", "测试", "验证 src/a/x.rs", "测试专家"),
        ]);
        let config = DebateConfig {
            enabled: true,
            ..Default::default()
        };
        let setup = detect(&plan, &config).expect("两个就绪节点应触发预算冲突");
        assert_eq!(setup.trigger.kind(), "budget_conflict");
        assert_eq!(setup.candidates[0].width, Some(2));
        assert_eq!(setup.candidates[1].width, Some(1));
        assert_eq!(setup.default_winner, "economy");
    }

    #[test]
    fn priority_prefers_cheaper_then_higher_score() {
        let candidates = vec![
            DebateCandidate {
                id: "z".to_string(),
                label: String::new(),
                role: None,
                width: Some(1),
                score: 0.5,
                cost: 1.0,
                rationale: String::new(),
            },
            DebateCandidate {
                id: "a".to_string(),
                label: String::new(),
                role: None,
                width: Some(2),
                score: 0.9,
                cost: 2.0,
                rationale: String::new(),
            },
        ];
        assert_eq!(priority_winner(&candidates).unwrap().id, "z");
    }

    #[test]
    fn evidence_parser_accepts_fullwidth_and_percent() {
        assert_eq!(parse_evidence("证据强度：0.8"), Some(0.8));
        assert_eq!(parse_evidence("证据强度: 80%"), Some(0.8));
        assert_eq!(parse_evidence("EVIDENCE: 1.7"), Some(1.0));
        assert_eq!(parse_evidence("没有证据行"), None);
    }

    #[tokio::test]
    async fn model_failure_degrades_with_fallback_reason_and_event() {
        let plan = plan_with(vec![
            BridgeTask::new("t1", "编码A", "修改 src/a/x.rs", "工程师"),
            BridgeTask::new("t2", "编码B", "修改 src/b/y.rs", "工程师"),
        ]);
        let config = DebateConfig {
            enabled: true,
            max_rounds: 1,
            timeout_ms: 1000,
            ..Default::default()
        };
        let offline = crate::persistence::config::Config {
            model: crate::persistence::config::ModelConfig {
                provider: "custom".to_string(),
                model_name: "offline".to_string(),
                api_key: "offline".to_string(),
                base_url: "http://127.0.0.1:1".to_string(),
                copilot_model: None,
                timeout_secs: 1,
                wire_api: crate::model::wire::WireApi::Chat,
            },
            ..Default::default()
        };
        let router = Arc::new(ModelRouter::new_with_cache(
            &offline,
            Arc::new(crate::cache::PrefixCache::new(16)),
        ));
        let mut plan = plan;
        let session = format!("debate-fail-{}", uuid::Uuid::new_v4());
        let decision = maybe_decide(&router, &config, &mut plan, &session, None)
            .await
            .expect("触发条件成立时必须返回裁决");
        assert!(
            decision.fallback_reason.is_some(),
            "模型不可达必须降级并带 fallback_reason"
        );
        assert!(!decision.applied.is_empty(), "降级后仍要落默认方案");
        let events = crate::governance::settlement::query(
            Some(&session),
            &["team.debate.decided".to_string()],
            10,
        );
        assert_eq!(events["count"], 1, "降级裁决也必须发事件：{events}");
        assert!(
            events["events"][0]["payload"]["data"]["fallbackReason"].is_string(),
            "事件里必须标注 fallbackReason：{events}"
        );
    }

    #[test]
    fn defaults_are_disabled_and_have_finite_bounds() {
        let config = DebateConfig::default();
        assert!(!config.enabled, "辩论必须默认关闭");
        assert!(config.max_rounds >= 1 && config.max_rounds <= 4);
        assert!(config.max_tokens_per_round >= 64);
        assert!(config.max_total_tokens >= config.max_tokens_per_round);
        assert!(config.timeout_ms >= 1000);
    }
}
