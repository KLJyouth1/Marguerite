//! Provider 网络恢复：可重试错误分类、指数退避与轻量连通性探测。
//!
//! 只处理传输层瞬时故障；鉴权、请求体、内容策略与额度错误绝不等待。

use std::time::Duration;

use anyhow::Error as AnyhowError;

/// 一次回合内的网络恢复预算。
#[derive(Debug, Clone)]
pub struct NetworkRecoveryPolicy {
    pub max_attempts: u32,
    pub max_wait: Duration,
    pub base_delay: Duration,
    pub max_delay: Duration,
}

impl Default for NetworkRecoveryPolicy {
    fn default() -> Self {
        Self {
            max_attempts: 8,
            max_wait: Duration::from_secs(120),
            base_delay: Duration::from_millis(250),
            max_delay: Duration::from_secs(8),
        }
    }
}

fn env_u64(name: &str, fallback: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|raw| raw.trim().parse::<u64>().ok())
        .unwrap_or(fallback)
}

impl NetworkRecoveryPolicy {
    pub fn from_env() -> Self {
        let defaults = Self::default();
        Self {
            max_attempts: env_u64("MARGUERITE_NETWORK_RECOVERY_MAX_ATTEMPTS", 8) as u32,
            max_wait: Duration::from_millis(env_u64(
                "MARGUERITE_NETWORK_RECOVERY_MAX_WAIT_MS",
                defaults.max_wait.as_millis() as u64,
            )),
            base_delay: Duration::from_millis(env_u64(
                "MARGUERITE_NETWORK_RECOVERY_BASE_MS",
                defaults.base_delay.as_millis() as u64,
            )),
            max_delay: Duration::from_millis(env_u64(
                "MARGUERITE_NETWORK_RECOVERY_MAX_DELAY_MS",
                defaults.max_delay.as_millis() as u64,
            )),
        }
    }
}

/// A 项判定表：超时、连接/DNS、5xx、429 可等待；其余 provider 错误立即失败。
pub fn is_retryable_provider_error(err: &AnyhowError) -> bool {
    matches!(
        crate::model::error_taxonomy::code_of(err),
        Some("NETWORK" | "TIMEOUT" | "SERVER" | "RATE_LIMITED")
    )
}

/// 单个模型 round 的恢复状态；预算不会在每次探测失败时重置。
pub struct NetworkRecovery {
    policy: NetworkRecoveryPolicy,
    attempts: u32,
    started: std::time::Instant,
}

impl NetworkRecovery {
    pub fn from_env() -> Self {
        Self::new(NetworkRecoveryPolicy::from_env())
    }

    pub fn new(policy: NetworkRecoveryPolicy) -> Self {
        Self {
            policy,
            attempts: 0,
            started: std::time::Instant::now(),
        }
    }

    pub fn attempts(&self) -> u32 {
        self.attempts
    }

    pub fn max_attempts(&self) -> u32 {
        self.policy.max_attempts
    }

    pub fn max_wait_ms(&self) -> u64 {
        self.policy.max_wait.as_millis() as u64
    }

    pub fn elapsed_ms(&self) -> u64 {
        self.started.elapsed().as_millis() as u64
    }

    /// 返回下一次退避；次数或总时长到顶后转人工继续。
    /// 抖动为确定性的 0–20%，避免多会话同时恢复时齐发请求。
    pub fn next_delay(&mut self, round: u32) -> Option<Duration> {
        if self.attempts >= self.policy.max_attempts {
            return None;
        }
        let shift = self.attempts.min(20);
        let factor = 1u128 << shift;
        let base_ms = self.policy.base_delay.as_millis().max(1);
        let capped = base_ms
            .saturating_mul(factor)
            .min(self.policy.max_delay.as_millis().max(1));
        let jitter_basis = crate::cache::hash_text(&format!("network-recovery:{round}:{}", self.attempts));
        let delay_ms = capped.saturating_add(capped / 5 * u128::from(jitter_basis % 1000) / 1000);
        let delay = Duration::from_millis(delay_ms as u64);
        if self.started.elapsed().saturating_add(delay) > self.policy.max_wait {
            return None;
        }
        self.attempts += 1;
        Some(delay)
    }
}

/// HEAD 只证明「网络已恢复」；任何 HTTP 状态都算连通，随后真实请求仍按原错误表裁决。
pub async fn probe_provider(base_url: &str) -> Result<(), String> {
    crate::sandbox::policy_store::egress_guard::check().map_err(|e| e.to_string())?;
    let mut builder = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(2))
        .read_timeout(Duration::from_secs(2));
    if crate::model::router::is_loopback_endpoint(base_url) {
        builder = builder.no_proxy();
    }
    let client = builder.build().map_err(|err| err.to_string())?;
    client
        .head(base_url)
        .send()
        .await
        .map(|_| ())
        .map_err(|err| err.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::error_taxonomy::{ProviderError, ProviderErrorClass};

    #[test]
    fn classification_separates_retryable_and_fatal_provider_errors() {
        for class in [
            ProviderErrorClass::Network,
            ProviderErrorClass::Timeout,
            ProviderErrorClass::RateLimited,
        ] {
            assert!(is_retryable_provider_error(&ProviderError::new(class, "probe").into()));
        }
        assert!(is_retryable_provider_error(&ProviderError::from_status(503, "probe").into()));
        for class in [
            ProviderErrorClass::AuthFailed,
            ProviderErrorClass::Quota,
            ProviderErrorClass::RefusedByPolicy,
            ProviderErrorClass::Other,
        ] {
            assert!(!is_retryable_provider_error(&ProviderError::new(class, "probe").into()));
        }
        assert!(!is_retryable_provider_error(&ProviderError::from_status(400, "probe").into()));
    }

    #[test]
    fn backoff_has_jitter_and_a_hard_attempt_cap() {
        let mut recovery = NetworkRecovery::new(NetworkRecoveryPolicy {
            max_attempts: 2,
            max_wait: Duration::from_secs(10),
            base_delay: Duration::from_millis(100),
            max_delay: Duration::from_millis(150),
        });
        let first = recovery.next_delay(1).unwrap();
        assert!((100..=120).contains(&first.as_millis()));
        let second = recovery.next_delay(1).unwrap();
        assert!((150..=180).contains(&second.as_millis()));
        assert!(recovery.next_delay(1).is_none());
    }

    #[test]
    fn total_wait_cap_turns_recovery_over_to_manual_continue() {
        let mut recovery = NetworkRecovery::new(NetworkRecoveryPolicy {
            max_attempts: 8,
            max_wait: Duration::ZERO,
            base_delay: Duration::from_millis(1),
            max_delay: Duration::from_millis(1),
        });
        assert!(recovery.next_delay(1).is_none());
    }

    #[tokio::test(flavor = "current_thread")]
    async fn egress_head_real_http_418_200_and_zero_when_blocked() {
        use crate::tests::mock_http::{CountingHttpServer, EgressPolicyGuard};

        let policy = EgressPolicyGuard::new(false);
        let server = CountingHttpServer::start(418, "outbound-proof", "text/plain").await;
        let url = server.url("/recovery-head");
        let before = probe_provider(&url).await;
        println!(
            "EGRESS_HEAD BEFORE hits={} requests={:?} result={:?}",
            server.hits(),
            server.request_lines(),
            before
        );
        assert!(before.is_ok(), "HEAD 的 418 仍代表 TCP/HTTP 已连通");
        assert!(server.hits() > 0);

        server.set_response(200, "ok", "text/plain");
        let before_ok = server.hits();
        probe_provider(&url).await.unwrap();
        assert!(server.hits() > before_ok);
        println!(
            "EGRESS_HEAD OFF_OK hits={} requests={:?}",
            server.hits(),
            server.request_lines()
        );

        policy.set(true);
        server.set_response(418, "outbound-proof", "text/plain");
        let before_blocked = server.hits();
        let blocked = probe_provider(&url).await;
        println!(
            "EGRESS_HEAD BLOCKED hits_before={} hits_after={} requests={:?} result={:?}",
            before_blocked,
            server.hits(),
            server.request_lines(),
            blocked
        );
        let err = blocked.expect_err("开启后 HEAD 必须被策略拒绝");
        assert!(err.contains("SANDBOX_NETWORK_BLOCKED"), "{err}");
        assert_eq!(server.hits(), before_blocked, "开启后 HEAD 不得发请求");
    }
}
