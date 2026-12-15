//! 故障转移的**可观测记录**：主模型失败后由谁接管、为什么降、试过哪些候选。
//!
//! 背景（真实缺陷）：`try_failover_chain` 的首个 `Ok` 直接 `return`，成功切换
//! 备用模型时**没有任何记录** —— 日志里看不到，`router_decision` 里也只带
//! 预先算好的模型名。用户看到的是「一切正常」，实际请求已经换了 provider。
//!
//! 本模块只负责收集与传递，不改变控制流：
//! - 失败转移发生在请求任务内 → 用 task-local 接收器收集，天然按回合隔离，
//!   并发会话不会串扰；
//! - 回合结束后由网关 `drain()` 出来，写进 `router_decision` 的 `failover` 字段。
//!
//! 没有接收器（CLI 单测、后台任务）时记录是 no-op，绝不 panic。

use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};

use crate::model::error_taxonomy::ProviderErrorClass;

/// 「换候选也没用」的提前终止原因。
///
/// 这些错误的共同点：**换一个模型不会改变判定**。继续把整条候选链烧一遍，
/// 只会让用户多等几个超时、多花几次计费，最后仍然拿到同一个错误。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailoverVeto {
    /// 内容/使用政策拒绝：请求内容本身被拒，换模型不该被当成绕过手段。
    PolicyRefused,
    /// 请求体本身非法（400/422）：同一条消息换谁都会 400。
    InvalidRequest,
}

impl FailoverVeto {
    /// 稳定原因串（日志用）。
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::PolicyRefused => "policy_refused",
            Self::InvalidRequest => "invalid_request",
        }
    }
}

/// 是否应在该错误后**停止**尝试后续候选。
///
/// 只认确定性信号（错误归类 + HTTP 状态），不做正文子串嗅探。
/// 404 刻意**不**终止：模型名不存在时，换一个候选模型正是正确动作。
pub fn veto(class: Option<ProviderErrorClass>, http_status: Option<u16>) -> Option<FailoverVeto> {
    match class {
        Some(ProviderErrorClass::RefusedByPolicy) => Some(FailoverVeto::PolicyRefused),
        Some(ProviderErrorClass::Other) if matches!(http_status, Some(400) | Some(422)) => {
            Some(FailoverVeto::InvalidRequest)
        }
        _ => None,
    }
}

/// 本次失败后，最多允许尝试的候选数（含已失败的那个）。
///
/// 推导而不是拍常量：
/// - 可自动重试的传输类（429/超时/网络/5xx）：`1 + failure_policy 的 max_retries`，
///   与工具层重试预算同源；
/// - 确定性错误（鉴权/额度/未归类）：只给**一次**换 provider 的机会（2 次尝试）——
///   同 provider 的另一个模型往往共用同一把 key，多试只是重复 401/402；
/// - 未知归类（无结构化错误，如解码失败）：按默认重试预算给 4 次。
pub fn attempt_cap(class: Option<ProviderErrorClass>) -> usize {
    use crate::model::failure_policy::{classify, FailureSignal};
    match class {
        Some(class) => {
            let plan = classify(&FailureSignal::Transport(class));
            if plan.allows_automatic_retry() {
                plan.max_retries as usize + FIRST_ATTEMPT
            } else {
                2
            }
        }
        None => {
            let retries = crate::agent::budget_policy::default_max_retries() as usize;
            (retries + FIRST_ATTEMPT)
                .min(crate::agent::budget_policy::MAX_RETRIES as usize + FIRST_ATTEMPT)
        }
    }
}

/// 一次失败尝试（哪个模型、什么原因）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FailoverAttempt {
    pub model: String,
    /// 已归类错误的安全文案（不含 provider 原始正文）。
    pub reason: String,
    /// 错误归类（`rate_limit` / `auth` / …）；无归类时为 `None`。
    pub reason_class: Option<String>,
}

/// 一次成功转移：从 `from` 降到 `to`，附完整尝试链。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FailoverRecord {
    /// 首个候选（主模型）。
    pub from: String,
    /// 最终成功的模型。
    pub to: String,
    /// 最终成功候选的 provider 标签。
    pub provider: String,
    /// 触发转移的最后一跳错误归类。
    pub reason_class: Option<String>,
    /// 触发转移的最后一跳安全文案。
    pub reason: String,
    /// 按顺序的失败尝试（不含成功那一跳）。
    pub attempts: Vec<FailoverAttempt>,
}

impl FailoverRecord {
    /// 人类可读的一行摘要（日志/UI tooltip 共用同一口径）。
    pub fn summary(&self) -> String {
        let class = self
            .reason_class
            .as_deref()
            .map(|c| format!(" [{c}]"))
            .unwrap_or_default();
        format!("{}{} → {}", self.from, class, self.to)
    }
}

/// 回合级接收器（`Mutex` 内部可变，供 `&self` 的 task-local 使用）。
#[derive(Debug, Default)]
pub struct FailoverSink {
    records: Mutex<Vec<FailoverRecord>>,
}

impl FailoverSink {
    pub fn record(&self, record: FailoverRecord) {
        let mut records = self.records.lock().unwrap_or_else(|e| e.into_inner());
        // 单回合内正常最多一两条；设上限防止异常重试刷爆事件体积。
        if records.len() < 16 {
            records.push(record);
        }
    }

    /// 取走本回合全部记录（调用后接收器为空）。
    pub fn drain(&self) -> Vec<FailoverRecord> {
        let mut records = self.records.lock().unwrap_or_else(|e| e.into_inner());
        std::mem::take(&mut *records)
    }

    pub fn is_empty(&self) -> bool {
        self.records
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_empty()
    }
}

tokio::task_local! {
    /// 当前回合的接收器；未设置时记录为 no-op。
    static FAILOVER_SINK: Arc<FailoverSink>;
}

/// 在指定接收器作用域内执行 `fut`（网关回合入口使用）。
///
/// 内层 future **装箱后再进 scope**：本层是套在 `usage::SESSION.scope` 里面的
/// 第二层 scope，若把 `chat_send` 那个巨大的 async 状态机内联在栈上，
/// 2 MB 的 libtest 线程栈会直接 STATUS_STACK_OVERFLOW（实测
/// `test_chat_retry_*` 会挂；去掉这一层嵌套即恢复，见控制组）。
/// 装箱放在封装里做，调用方不需要记得加。
pub fn scope<F>(sink: Arc<FailoverSink>, fut: F) -> impl std::future::Future<Output = F::Output>
where
    F: std::future::Future,
{
    FAILOVER_SINK.scope(sink, Box::pin(fut))
}

/// 记录一次成功转移；无接收器时静默忽略。
pub fn record(record: FailoverRecord) {
    let _ = FAILOVER_SINK.try_with(|sink| sink.record(record));
}

// MAGIC-NUMBERS: 以下常量替代原先散落在调用点的裸数字。
/// 首轮尝试数：零重试也至少跑 1 次。
const FIRST_ATTEMPT: usize = 1;

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> FailoverRecord {
        FailoverRecord {
            from: "primary".into(),
            to: "backup".into(),
            provider: "OpenAI".into(),
            reason_class: Some("rate_limit".into()),
            reason: "rate_limit: 429".into(),
            attempts: vec![FailoverAttempt {
                model: "primary".into(),
                reason: "rate_limit: 429".into(),
                reason_class: Some("rate_limit".into()),
            }],
        }
    }

    #[tokio::test]
    async fn sink_collects_records_inside_scope_only() {
        let sink = Arc::new(FailoverSink::default());
        let inner = sink.clone();
        scope(sink.clone(), async move {
            record(sample());
            assert_eq!(inner.drain().len(), 1);
        })
        .await;
        // 作用域外记录不得进入该接收器。
        record(sample());
        assert!(sink.is_empty());
    }

    #[test]
    fn summary_names_both_sides_and_class() {
        assert_eq!(sample().summary(), "primary [rate_limit] → backup");
    }

    #[test]
    fn veto_stops_only_on_deterministic_non_switching_errors() {
        assert_eq!(
            veto(Some(ProviderErrorClass::RefusedByPolicy), Some(403)),
            Some(FailoverVeto::PolicyRefused)
        );
        assert_eq!(
            veto(Some(ProviderErrorClass::Other), Some(400)),
            Some(FailoverVeto::InvalidRequest)
        );
        assert_eq!(
            veto(Some(ProviderErrorClass::Other), Some(422)),
            Some(FailoverVeto::InvalidRequest)
        );
        // 404：模型名不存在，换候选正是正解，不终止。
        assert_eq!(veto(Some(ProviderErrorClass::Other), Some(404)), None);
        // 传输类/鉴权类都值得给下一个候选一次机会。
        for class in [
            ProviderErrorClass::RateLimited,
            ProviderErrorClass::Timeout,
            ProviderErrorClass::Network,
            ProviderErrorClass::Server,
            ProviderErrorClass::AuthFailed,
            ProviderErrorClass::Quota,
        ] {
            assert_eq!(veto(Some(class), None), None, "{class:?}");
        }
        assert_eq!(veto(None, None), None);
    }

    #[test]
    fn attempt_cap_is_derived_from_failure_policy() {
        // 传输类：1 + failure_policy 的 max_retries（3）。
        assert_eq!(attempt_cap(Some(ProviderErrorClass::RateLimited)), 4);
        assert_eq!(attempt_cap(Some(ProviderErrorClass::Server)), 4);
        // 确定性错误：只给一次换 provider 的机会。
        assert_eq!(attempt_cap(Some(ProviderErrorClass::AuthFailed)), 2);
        assert_eq!(attempt_cap(Some(ProviderErrorClass::Quota)), 2);
        // 未知归类：按默认重试预算，且不超过硬护栏。
        assert!(attempt_cap(None) >= 2);
        assert!(attempt_cap(None) <= crate::agent::budget_policy::MAX_RETRIES as usize + 1);
    }
}
