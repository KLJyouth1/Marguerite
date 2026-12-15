//! 精确到 token 的分段预算账本与 provider usage 对账。

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Mutex, OnceLock};

/// 进程内最多保留的会话台账数；超出时优先淘汰非运行中且最久未访问的会话。
const MAX_SESSION_RECORDS: usize = 64;

use serde::{Deserialize, Serialize};

pub const USAGE_CALIBRATION_TOLERANCE_RATIO: f64 = 0.05;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BudgetLedger {
    pub system_tokens: u64,
    pub tools_tokens: u64,
    pub history_tokens: u64,
    pub retrieval_tokens: u64,
    pub output_reserve_tokens: u64,
}

impl BudgetLedger {
    pub fn input_tokens(&self) -> u64 {
        self.system_tokens + self.tools_tokens + self.history_tokens + self.retrieval_tokens
    }

    pub fn total_with_reserve(&self) -> u64 {
        self.input_tokens() + self.output_reserve_tokens
    }

    pub fn evaluate(&self, window: u64) -> BudgetAction {
        if self.total_with_reserve() <= window {
            return BudgetAction::Fit;
        }
        let fixed = self.system_tokens + self.tools_tokens + self.output_reserve_tokens;
        if fixed > window {
            return BudgetAction::Reject {
                user_message: format!(
                    "拒绝本轮请求：system、tools 与输出预留共 {fixed} tokens，已超过窗口 {window}；请减少工具或输出预留"
                ),
            };
        }
        let history_and_retrieval_budget = window - fixed;
        BudgetAction::Compact {
            history_and_retrieval_budget,
            user_message: format!(
                "压缩历史与检索至 {history_and_retrieval_budget} tokens，为 system、tools 和输出预留保留 {fixed} tokens"
            ),
        }
    }

    pub fn reconcile(&self, provider: ProviderUsage) -> UsageReconciliation {
        let local = self.input_tokens();
        let delta = provider.prompt_tokens as i64 - local as i64;
        let relative_error = if local == 0 {
            if provider.prompt_tokens == 0 {
                0.0
            } else {
                1.0
            }
        } else {
            delta.unsigned_abs() as f64 / local as f64
        };
        UsageReconciliation {
            local_prompt_tokens: local,
            provider_prompt_tokens: provider.prompt_tokens,
            provider_completion_tokens: provider.completion_tokens,
            delta_tokens: delta,
            relative_error,
            within_tolerance: relative_error <= USAGE_CALIBRATION_TOLERANCE_RATIO,
            cache_read_tokens: provider.cache_read_tokens,
            cache_creation_tokens: provider.cache_creation_tokens,
            reasoning_tokens: provider.reasoning_tokens,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BudgetAction {
    Fit,
    Compact {
        history_and_retrieval_budget: u64,
        user_message: String,
    },
    Reject {
        user_message: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProviderUsage {
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    pub cache_read_tokens: u64,
    pub cache_creation_tokens: u64,
    pub reasoning_tokens: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UsageReconciliation {
    pub local_prompt_tokens: u64,
    pub provider_prompt_tokens: u64,
    pub provider_completion_tokens: u64,
    pub delta_tokens: i64,
    pub relative_error: f64,
    pub within_tolerance: bool,
    pub cache_read_tokens: u64,
    pub cache_creation_tokens: u64,
    pub reasoning_tokens: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LedgerRecord {
    pub ledger: Option<BudgetLedger>,
    pub reconciliation: Option<UsageReconciliation>,
}

#[derive(Default)]
struct BoundedRecords {
    by_session: HashMap<String, LedgerRecord>,
    /// 访问顺序：队首最久未访问；重复访问移到队尾，淘汰时跳过已删除键的陈旧队项。
    order: VecDeque<String>,
}

impl BoundedRecords {
    fn touch(&mut self, session: &str) {
        self.order.retain(|key| key != session);
        self.order.push_back(session.to_string());
    }

    fn get(&mut self, session: &str) -> Option<&LedgerRecord> {
        if self.by_session.contains_key(session) {
            self.touch(session);
        }
        self.by_session.get(session)
    }

    fn peek(&self, session: &str) -> Option<&LedgerRecord> {
        self.by_session.get(session)
    }

    fn upsert_ledger(&mut self, session: &str, ledger: BudgetLedger, protected: &HashSet<String>) {
        let is_new = !self.by_session.contains_key(session);
        self.by_session
            .entry(session.to_string())
            .and_modify(|record| record.ledger = Some(ledger))
            .or_insert_with(|| LedgerRecord {
                ledger: Some(ledger),
                reconciliation: None,
            });
        self.touch(session);
        if is_new {
            self.evict_over_capacity(protected, session);
        }
    }

    fn set_reconciliation(&mut self, session: &str, reconciliation: UsageReconciliation) -> bool {
        let Some(record) = self.by_session.get_mut(session) else {
            return false;
        };
        record.reconciliation = Some(reconciliation);
        self.touch(session);
        true
    }

    fn evict_over_capacity(&mut self, protected: &HashSet<String>, current: &str) {
        while self.by_session.len() > MAX_SESSION_RECORDS {
            let Some(victim) = self.next_victim(protected, current) else {
                break;
            };
            self.by_session.remove(&victim);
        }
        self.compact_order_if_needed();
    }

    /// 容量淘汰按访问序找最旧的非运行会话；没有非运行候选时才淘汰最旧键，
    /// 以硬上限优先。本次写入键始终最后才考虑，避免插入后立即删掉自己。
    fn next_victim(&mut self, protected: &HashSet<String>, current: &str) -> Option<String> {
        let mut fallback = None;
        for key in &self.order {
            if !self.by_session.contains_key(key) {
                continue;
            }
            if key != current && fallback.is_none() {
                fallback = Some(key.clone());
            }
            if key != current && !protected.contains(key) {
                return Some(key.clone());
            }
        }
        fallback.or_else(|| {
            self.by_session
                .keys()
                .find(|key| key.as_str() != current)
                .cloned()
        })
    }

    fn compact_order_if_needed(&mut self) {
        if self.order.len() > MAX_SESSION_RECORDS.saturating_mul(4) {
            self.order.retain(|key| self.by_session.contains_key(key));
            self.order.shrink_to_fit();
        }
    }
}

fn records() -> &'static Mutex<BoundedRecords> {
    static RECORDS: OnceLock<Mutex<BoundedRecords>> = OnceLock::new();
    RECORDS.get_or_init(|| Mutex::new(BoundedRecords::default()))
}

fn lock_records() -> std::sync::MutexGuard<'static, BoundedRecords> {
    records().lock().unwrap_or_else(|error| error.into_inner())
}

/// 仅在真实回合的 task-local 中查询运行集合；CLI/单测等无 session 上下文的
/// 写入不初始化网关运行表，也不把全局测试任务误判为当前会话。
fn running_sessions_for_eviction() -> HashSet<String> {
    // METER_SESSION 在子代理中可能是子键，而台账仍可能记父会话；只要处于
    // 真实回合的 task-local，就保护网关报告的全部运行中会话。
    if crate::usage::current_session().is_none() {
        return HashSet::new();
    }
    crate::gateway::chat::running_sessions()
        .into_iter()
        .collect()
}

pub fn record_model_messages(
    session: &str,
    messages: &[crate::types::Message],
    tools_tokens: u64,
    retrieval_tokens: u64,
    output_reserve_tokens: u64,
) {
    let mut system_tokens = 0;
    let mut history_tokens = 0;
    for message in messages {
        let text = match message {
            crate::types::Message::System { content, .. } => {
                system_tokens += crate::context::session::estimate_tokens(content);
                continue;
            }
            crate::types::Message::User { content, .. }
            | crate::types::Message::Assistant { content, .. } => content,
            crate::types::Message::Tool { output, .. } => output,
        };
        history_tokens += crate::context::session::estimate_tokens(text);
    }
    let ledger = BudgetLedger {
        system_tokens: system_tokens.saturating_sub(retrieval_tokens),
        tools_tokens,
        history_tokens,
        retrieval_tokens,
        output_reserve_tokens,
    };
    // §⑤.2 前缀稳定化的结构根因修复：资格判定用的是**累计**冻结长度
    // （开头连续 System 段的静态正文 + 工具声明），不是「静态四段有多少字」。
    // 台账这里是唯一同时看见「本轮消息」与「工具 schema token」的地方，
    // 所以由它把累计口径登记给缓存能力表门槛与 §⑤.3 的重付归因。
    //
    // 只取 leading run（`optimize::leading_stable_prefix` 的同一口径）：首个非 System
    // 之后的 System 段是逐轮变化的记忆召回，把它们算进冻结段会把「已经掉命的缓存」
    // 读成「还能命中」。
    let frozen_prefix_tokens =
        crate::context::prefix_plan::leading_frozen_tokens(messages).saturating_add(tools_tokens);
    crate::cache::note_frozen_prefix_tokens(frozen_prefix_tokens);
    let is_new = {
        let records = lock_records();
        !records.by_session.contains_key(session)
    };
    let protected = if is_new {
        running_sessions_for_eviction()
    } else {
        HashSet::new()
    };
    lock_records().upsert_ledger(session, ledger, &protected);
}

/// 本轮的累计冻结前缀长度（观测面读数；未登记过 = 0，不猜）。
#[must_use]
pub fn frozen_prefix_tokens() -> u64 {
    crate::cache::prefix_cache_tracker()
        .stats()
        .frozen_prefix_tokens
}

pub fn current(session: &str) -> Option<BudgetLedger> {
    lock_records().get(session).and_then(|record| record.ledger)
}

pub fn status(session: &str) -> Option<LedgerRecord> {
    lock_records().get(session).cloned()
}

pub fn reconcile_and_store(session: &str, provider: ProviderUsage) -> Option<UsageReconciliation> {
    let mut records = lock_records();
    let ledger = records.peek(session)?.ledger?;
    let reconciliation = ledger.reconcile(provider);
    if records.set_reconciliation(session, reconciliation.clone()) {
        Some(reconciliation)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ledger() -> BudgetLedger {
        BudgetLedger {
            system_tokens: 1,
            tools_tokens: 2,
            history_tokens: 3,
            retrieval_tokens: 4,
            output_reserve_tokens: 5,
        }
    }

    fn provider_usage() -> ProviderUsage {
        ProviderUsage {
            prompt_tokens: 10,
            completion_tokens: 2,
            cache_read_tokens: 0,
            cache_creation_tokens: 0,
            reasoning_tokens: 0,
        }
    }

    fn insert(records: &mut BoundedRecords, session: &str, protected: &HashSet<String>) {
        records.upsert_ledger(session, ledger(), protected);
    }

    #[test]
    fn session_records_are_bounded_and_oldest_unread_keys_are_evicted() {
        let mut records = BoundedRecords::default();
        let protected = HashSet::new();
        let total = MAX_SESSION_RECORDS + 5;
        for i in 0..total {
            insert(&mut records, &format!("s{i}"), &protected);
        }

        assert_eq!(records.by_session.len(), MAX_SESSION_RECORDS);
        for i in 0..5 {
            assert!(
                records.peek(&format!("s{i}")).is_none(),
                "最旧键 s{i} 应被淘汰"
            );
        }
        assert!(records.peek("s5").is_some());
        assert!(records.peek(&format!("s{}", total - 1)).is_some());
    }

    #[test]
    fn reading_refreshes_lru_and_reconciliation_survives_ledger_updates() {
        let mut records = BoundedRecords::default();
        let protected = HashSet::new();
        for i in 0..MAX_SESSION_RECORDS {
            insert(&mut records, &format!("s{i}"), &protected);
        }
        let expected = ledger().reconcile(provider_usage());
        assert!(records.set_reconciliation("s0", expected.clone()));
        assert_eq!(
            records.peek("s0").and_then(|r| r.reconciliation.as_ref()),
            Some(&expected)
        );

        assert!(records.get("s0").is_some());
        insert(&mut records, "s-new", &protected);
        assert!(
            records.peek("s0").is_some(),
            "刚读取/对账的会话不应作为最旧键淘汰"
        );
        assert!(records.peek("s1").is_none(), "s1 才是读取 s0 后的最旧键");
        assert!(records.peek("s-new").is_some());

        insert(&mut records, "s0", &protected);
        assert_eq!(
            records.peek("s0").and_then(|r| r.reconciliation.as_ref()),
            Some(&expected),
            "重建 ledger 不得清掉同一记录上的 provider 对账"
        );
    }

    #[test]
    fn running_sessions_are_preferred_and_current_insert_never_evicts_itself() {
        let mut records = BoundedRecords::default();
        for i in 0..MAX_SESSION_RECORDS {
            insert(&mut records, &format!("s{i}"), &HashSet::new());
        }

        let mut protected = HashSet::from(["s0".to_string()]);
        insert(&mut records, "s-new", &protected);
        assert!(records.peek("s0").is_some(), "运行中的最旧会话应优先保留");
        assert!(records.peek("s1").is_none());
        assert!(records.peek("s-new").is_some());
        assert_eq!(records.by_session.len(), MAX_SESSION_RECORDS);

        // 所有旧键都在运行：硬上限仍须守住，但不能淘汰本次刚写入的新键。
        let mut records = BoundedRecords::default();
        let mut all_running = HashSet::new();
        for i in 0..MAX_SESSION_RECORDS {
            let key = format!("s{i}");
            insert(&mut records, &key, &HashSet::new());
            all_running.insert(key);
        }
        protected = all_running;
        insert(&mut records, "s-current", &protected);
        assert_eq!(records.by_session.len(), MAX_SESSION_RECORDS);
        assert!(records.peek("s-current").is_some());
        assert_eq!(records.by_session.len(), MAX_SESSION_RECORDS);
    }
}
