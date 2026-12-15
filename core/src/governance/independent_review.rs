//! 独立复核（不采信执行者自述）：复核包 / 超时 / 机械重放 / 结算辅助。
//!
//! # 为什么存在
//!
//! 执行器自己 stat + sha256 只能证明「产物存在且形状合法」，不能证明「任务语义
//! 已完成」。本模块把「复核者能看到什么」固化成结构化的 [`ReviewPacket`]：
//! **只有工件路径、可复现命令、期望断言**，明确排除执行者的「我已完成」叙述。
//!
//! # 超时与失败
//!
//! [`run_with_timeout`] 对复核过程施加硬超时；超时 / 失败 / 无可复核材料都返回
//! [`ReviewOutcome::Unverifiable`] / [`ReviewOutcome::Failed`]，**不会**产出
//! `Passed` 证据。调用方再经 [`settle_with_review`] 落四态：没有异体证据时
//! 只能是 `done_unverified`，绝不降级成成功。

use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

use crate::governance::completion_gate::VerificationStatus;
use crate::governance::quality_metrics::CostMetrics;
use crate::governance::settlement::{
    settle_turn, TerminalContradiction, TerminalSettlement, TURN_ARTIFACT_CRITERION,
};
use crate::governance::task_contract::{EvidenceKind, EvidenceOrigin, EvidenceRecord};

/// 复核包里的一个工件期望。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewArtifact {
    /// 相对工作区根的工件路径。
    pub path: String,
    /// 期望的 sha256（执行器提供的期望值；复核者据此重算比对）。
    pub expected_sha256: Option<String>,
}

/// 复核者拿到的全部材料（**不含执行者自述**）。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ReviewPacket {
    /// 任务 id。
    pub task_id: String,
    /// 工件路径 + 期望哈希。
    pub artifacts: Vec<ReviewArtifact>,
    /// 可复现的验证命令（复核者可重跑）。
    pub replay_commands: Vec<String>,
    /// 期望断言（结构化，不是执行者结论）。
    pub expected_assertions: Vec<String>,
}

impl ReviewPacket {
    /// 从证据构造复核包。
    ///
    /// 只读取结构化字段（路径 / 命令 / 期望值），**不读取** `note` 或
    /// 执行者输出摘要中的叙述，因此执行者的「我已完成」不会进入复核上下文。
    pub fn from_evidence(task_id: impl Into<String>, evidence: &[EvidenceRecord]) -> Self {
        let mut packet = Self {
            task_id: task_id.into(),
            ..Self::default()
        };
        for record in evidence {
            match record.kind {
                EvidenceKind::Hash => {
                    let path = record
                        .reference
                        .strip_suffix(":sha256")
                        .unwrap_or(&record.reference)
                        .to_string();
                    if path.trim().is_empty() {
                        continue;
                    }
                    let expected = record
                        .expected
                        .clone()
                        .or_else(|| Some(record.observed.clone()).filter(|v| !v.trim().is_empty()));
                    if !packet
                        .artifacts
                        .iter()
                        .any(|artifact| artifact.path == path)
                    {
                        packet.artifacts.push(ReviewArtifact {
                            path,
                            expected_sha256: expected,
                        });
                    }
                }
                EvidenceKind::CommandOutput => {
                    if !record.reference.trim().is_empty()
                        && !packet.replay_commands.contains(&record.reference)
                    {
                        packet.replay_commands.push(record.reference.clone());
                    }
                }
                EvidenceKind::Test => {
                    let assertion = format!("{}: passed>0 && failed==0", record.reference);
                    if !packet.expected_assertions.contains(&assertion) {
                        packet.expected_assertions.push(assertion);
                    }
                }
                EvidenceKind::Screenshot => {
                    // 截图没有可机械重放的期望值，只作为工件存在性材料。
                    if !record.reference.trim().is_empty()
                        && !packet
                            .artifacts
                            .iter()
                            .any(|artifact| artifact.path == record.reference)
                    {
                        packet.artifacts.push(ReviewArtifact {
                            path: record.reference.clone(),
                            expected_sha256: None,
                        });
                    }
                }
            }
        }
        packet
    }

    /// 是否有可复核的材料（没有则复核只能 `Unverifiable`）。
    pub fn is_actionable(&self) -> bool {
        !self.artifacts.is_empty() || !self.replay_commands.is_empty()
    }

    /// 复核提示词：只包含工件 / 命令 / 断言，并显式声明不得采信执行者自述。
    pub fn to_prompt(&self) -> String {
        let mut out = format!(
            "你是独立复核者。任务 {} 的完成判定只能依据下列材料；\
             不得采信任何执行者的自述结论（如「我已完成」「测试通过」）。\n",
            self.task_id
        );
        out.push_str("工件路径与期望：\n");
        for artifact in &self.artifacts {
            match &artifact.expected_sha256 {
                Some(expected) => {
                    out.push_str(&format!("- {} (sha256={})\n", artifact.path, expected))
                }
                None => out.push_str(&format!("- {} (无期望哈希，仅存在性)\n", artifact.path)),
            }
        }
        out.push_str("可复现验证命令：\n");
        for command in &self.replay_commands {
            out.push_str(&format!("- {command}\n"));
        }
        out.push_str("期望断言：\n");
        for assertion in &self.expected_assertions {
            out.push_str(&format!("- {assertion}\n"));
        }
        out
    }
}

/// 复核结论。
#[derive(Debug, Clone, PartialEq)]
pub enum ReviewOutcome {
    /// 复核通过：证据由异体复核者产出。
    Verified {
        /// 复核者 id。
        verifier: String,
        /// 复核证据。
        evidence: Vec<EvidenceRecord>,
        /// 用时（毫秒）。
        elapsed_ms: u64,
    },
    /// 复核失败（工件缺失 / 哈希不匹配 / 复核者判定不通过）。
    Failed {
        /// 失败原因。
        reason: String,
        /// 用时（毫秒）。
        elapsed_ms: u64,
    },
    /// 无法复核（无材料 / 超时 / 复核者异常）。
    Unverifiable {
        /// 原因。
        reason: String,
        /// 用时（毫秒）。
        elapsed_ms: u64,
    },
}

impl ReviewOutcome {
    /// 是否拿到了异体通过证据。
    pub fn is_verified(&self) -> bool {
        matches!(self, Self::Verified { .. })
    }

    /// 复核证据（其他状态为空）。
    pub fn evidence(&self) -> &[EvidenceRecord] {
        match self {
            Self::Verified { evidence, .. } => evidence,
            _ => &[],
        }
    }

    /// 结构化的降级原因（成功为 `None`）。
    pub fn reason(&self) -> Option<&str> {
        match self {
            Self::Verified { .. } => None,
            Self::Failed { reason, .. } | Self::Unverifiable { reason, .. } => Some(reason),
        }
    }
}

/// 对复核过程施加硬超时。
///
/// `review` 返回 `Ok(evidence)` 表示复核通过；`Err(reason)` 表示明确失败。
/// 超时 / 空证据 / 复核者异常一律 `Unverifiable`，绝不冒充通过。
pub async fn run_with_timeout<F, Fut>(
    packet: ReviewPacket,
    timeout: Duration,
    review: F,
) -> ReviewOutcome
where
    F: FnOnce(ReviewPacket) -> Fut,
    Fut: std::future::Future<Output = Result<Vec<EvidenceRecord>, String>>,
{
    let started = Instant::now();
    if !packet.is_actionable() {
        return ReviewOutcome::Unverifiable {
            reason: "no_verifiable_material".to_string(),
            elapsed_ms: started.elapsed().as_millis() as u64,
        };
    }
    match tokio::time::timeout(timeout, review(packet)).await {
        Err(_) => ReviewOutcome::Unverifiable {
            reason: "timeout".to_string(),
            elapsed_ms: started.elapsed().as_millis() as u64,
        },
        Ok(Ok(evidence)) => {
            if evidence.is_empty() {
                ReviewOutcome::Unverifiable {
                    reason: "empty_review_evidence".to_string(),
                    elapsed_ms: started.elapsed().as_millis() as u64,
                }
            } else {
                ReviewOutcome::Verified {
                    verifier: evidence
                        .first()
                        .and_then(|record| record.origin.as_ref())
                        .map(|origin| origin.producer.clone())
                        .unwrap_or_else(|| "verifier".to_string()),
                    evidence,
                    elapsed_ms: started.elapsed().as_millis() as u64,
                }
            }
        }
        Ok(Err(reason)) => ReviewOutcome::Failed {
            reason,
            elapsed_ms: started.elapsed().as_millis() as u64,
        },
    }
}

/// 机械重放：只按复核包里的工件路径重新读取 + 重算 sha256，不读执行者叙述。
///
/// 任一行工件缺失或哈希不匹配 → `Err`（调用方落 `Failed`），绝不把
/// 「文件存在」当成「任务完成」。
pub fn replay_artifacts(
    packet: &ReviewPacket,
    workspace: &std::path::Path,
    verifier: &str,
    executor: &str,
) -> Result<Vec<EvidenceRecord>, String> {
    if packet.artifacts.is_empty() {
        return Err("no_artifacts_to_replay".to_string());
    }
    let mut evidence = Vec::new();
    for artifact in &packet.artifacts {
        let path = crate::tools::fs_path::safe_resolve(workspace, &artifact.path)
            .map_err(|err| format!("非法工件路径 {}: {err}", artifact.path))?;
        let bytes =
            std::fs::read(&path).map_err(|err| format!("工件不可读 {}: {err}", artifact.path))?;
        let digest = hex_sha256(&bytes);
        let matched = artifact
            .expected_sha256
            .as_deref()
            .is_some_and(|expected| expected.trim().eq_ignore_ascii_case(&digest));
        if !matched {
            return Err(format!(
                "哈希不匹配 {}: expected={:?} actual={digest}",
                artifact.path, artifact.expected_sha256
            ));
        }
        let mut record = EvidenceRecord::hash(
            TURN_ARTIFACT_CRITERION,
            "sha256",
            digest.clone(),
            artifact.expected_sha256.as_deref(),
        );
        record.reference = format!("{}:sha256", artifact.path);
        record.observed = digest;
        record.note = Some(format!("独立复核重放：bytes={}", bytes.len()));
        record.origin = Some(EvidenceOrigin::independent_replay(
            verifier,
            executor,
            "rehash_artifacts_blind",
        ));
        record.verification = Some(VerificationStatus::Passed);
        evidence.push(record);
    }
    Ok(evidence)
}

/// 把复核结论并入证据后结算。
///
/// - `Verified`：追加异体证据，正常结算（可能 `done_verified`）。
/// - `Failed` / `Unverifiable`：只用执行者证据，必然落 `done_unverified` 或
///   `blocked`，**不会**被抬成成功。
pub fn settle_with_review(
    task_id: &str,
    executor_evidence: &[EvidenceRecord],
    review: &ReviewOutcome,
    steps: u32,
    retries: u32,
    downgrades: u32,
    cost: CostMetrics,
) -> Result<TerminalSettlement, TerminalContradiction> {
    let mut evidence = executor_evidence.to_vec();
    evidence.extend_from_slice(review.evidence());
    settle_turn(task_id, &evidence, steps, retries, downgrades, cost)
}

fn hex_sha256(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::governance::settlement::TerminalContradictionReason;
    use crate::governance::task_contract::TaskStatus;

    fn self_passed(path: &str, digest: &str) -> EvidenceRecord {
        let mut record =
            EvidenceRecord::hash(TURN_ARTIFACT_CRITERION, "sha256", digest, Some(digest));
        record.reference = format!("{path}:sha256");
        record.origin = Some(EvidenceOrigin::executor_self_check(
            "worker-1",
            "stat+sha256",
        ));
        record.verification = Some(VerificationStatus::Passed);
        record
    }

    #[test]
    fn packet_excludes_executor_self_report() {
        let mut record = self_passed("src/out.txt", "abcdef0123456789");
        record.note = Some("EXECUTOR_CLAIM: 我已经完成，测试全部通过".to_string());
        let packet = ReviewPacket::from_evidence("t", &[record]);
        let prompt = packet.to_prompt();
        assert!(prompt.contains("src/out.txt"), "工件路径必须在复核包里");
        assert!(
            !prompt.contains("EXECUTOR_CLAIM") && !prompt.contains("我已经完成"),
            "复核包绝不能带执行者自述：{prompt}"
        );
    }

    #[test]
    fn self_passed_is_rejected_by_hard_gate() {
        let record = self_passed("unused.txt", "abcdef0123456789");
        // 伪造一个「已核验 1 条」的 assessment：即使计数被伪造，硬门也必须拒绝。
        let contract = crate::governance::task_contract::TaskContract::declare("t", "g")
            .with_criterion(TURN_ARTIFACT_CRITERION, "产物", vec![EvidenceKind::Hash]);
        let mut assessment = contract.assess(crate::governance::task_contract::CompletionInput {
            evidence: std::slice::from_ref(&record),
            blockers: &[],
            execution_completed: true,
        });
        assessment.status = TaskStatus::DoneVerified;
        assessment.verified_evidence_total = 1;
        let err =
            crate::governance::settlement::VerifiedTerminal::from_evidence(&assessment, &[record])
                .expect_err("执行器自证必须被硬门拒绝");
        assert_eq!(
            err.reason,
            TerminalContradictionReason::NoIndependentVerifier
        );
    }

    #[test]
    fn independent_replay_passes_and_settles_done_verified() {
        let dir = std::env::temp_dir().join(format!("marg-review-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let content = "fixed";
        std::fs::write(dir.join("out.txt"), content).unwrap();
        let digest = hex_sha256(content.as_bytes());
        let self_record = self_passed("out.txt", &digest);
        let packet = ReviewPacket::from_evidence("t", std::slice::from_ref(&self_record));
        let review_evidence =
            replay_artifacts(&packet, &dir, "verifier:replay", "worker-1").expect("应能重放");
        assert!(review_evidence.iter().all(EvidenceRecord::is_verified));
        let outcome = ReviewOutcome::Verified {
            verifier: "verifier:replay".to_string(),
            evidence: review_evidence,
            elapsed_ms: 0,
        };
        let settlement = settle_with_review(
            "t",
            &[self_record],
            &outcome,
            1,
            0,
            0,
            CostMetrics::default(),
        )
        .expect("应可结算");
        assert_eq!(settlement.status, TaskStatus::DoneVerified);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn review_timeout_lands_done_unverified() {
        let dir = std::env::temp_dir().join(format!("marg-review-to-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("out.txt"), "fixed").unwrap();
        let digest = hex_sha256(b"fixed");
        let self_record = self_passed("out.txt", &digest);
        let packet = ReviewPacket::from_evidence("t", std::slice::from_ref(&self_record));
        let outcome = run_with_timeout(packet, Duration::from_millis(30), |packet| async move {
            let _ = packet;
            tokio::time::sleep(Duration::from_millis(200)).await;
            Err("slow".to_string())
        })
        .await;
        assert!(matches!(outcome, ReviewOutcome::Unverifiable { .. }));
        assert_eq!(outcome.reason(), Some("timeout"));
        let settlement = settle_with_review(
            "t",
            &[self_record],
            &outcome,
            1,
            0,
            0,
            CostMetrics::default(),
        )
        .expect("超时应可结算");
        assert_eq!(
            settlement.status,
            TaskStatus::DoneUnverified,
            "复核超时绝不能变成 done_verified"
        );
        assert!(!settlement.is_success());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn failed_or_missing_artifact_is_not_success() {
        let dir = std::env::temp_dir().join(format!("marg-review-miss-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let digest = hex_sha256(b"not-there");
        let self_record = self_passed("out.txt", &digest);
        let packet = ReviewPacket::from_evidence("t", std::slice::from_ref(&self_record));
        assert!(replay_artifacts(&packet, &dir, "verifier:replay", "worker-1").is_err());
        let outcome = ReviewOutcome::Failed {
            reason: "missing_artifact".to_string(),
            elapsed_ms: 0,
        };
        let settlement = settle_with_review(
            "t",
            &[self_record],
            &outcome,
            1,
            0,
            0,
            CostMetrics::default(),
        )
        .expect("应可结算");
        assert_eq!(settlement.status, TaskStatus::DoneUnverified);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
