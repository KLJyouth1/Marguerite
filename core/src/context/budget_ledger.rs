//! 精确到 token 的分段预算账本与 provider usage 对账。

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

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

fn records() -> &'static Mutex<HashMap<String, LedgerRecord>> {
    static RECORDS: OnceLock<Mutex<HashMap<String, LedgerRecord>>> = OnceLock::new();
    RECORDS.get_or_init(|| Mutex::new(HashMap::new()))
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
    records()
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .entry(session.to_string())
        .and_modify(|record| record.ledger = Some(ledger))
        .or_insert_with(|| LedgerRecord {
            ledger: Some(ledger),
            reconciliation: None,
        });
}

pub fn current(session: &str) -> Option<BudgetLedger> {
    records()
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .get(session)
        .and_then(|record| record.ledger)
}

pub fn status(session: &str) -> Option<LedgerRecord> {
    records()
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .get(session)
        .cloned()
}

pub fn reconcile_and_store(session: &str, provider: ProviderUsage) -> Option<UsageReconciliation> {
    let ledger = current(session)?;
    let reconciliation = ledger.reconcile(provider);
    records()
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .entry(session.to_string())
        .and_modify(|record| record.reconciliation = Some(reconciliation.clone()));
    Some(reconciliation)
}
