#![allow(dead_code)]
//! 质量守恒闸门（Quality-Safe Reuse Gate）
//!
//! 设计依据：`docs/design/2026-11-06-multitenant-quality-harness.md`
//! 目标函数：**最大化 token 节省，约束 `ΔQ >= 0` 且部署类副作用真实执行**。
//! 这是带硬约束的优化，不是多目标加权求和 —— 加权和会允许「省 90% 换降 1% 质量」。
//!
//! 三条不变量：
//!   I1 部署不可跳过：`SideEffectClass::Provisioning` 永不复用，且必须真实执行 + 冒烟通过。
//!   I2 质量守恒    ：`Q(reuse) >= Q(actor)` 且独立验收置信度达标才允许 bypass。
//!   I3 节省再投资 ：verifier 成本只从 `saved_tokens * rho` 预算出，净节省仍须为正。
//!
//! ## 与既有模块的关系（避免双实现漂移）
//! 本模块**不重复实现**守卫哈希、环境指纹、参数 schema、命中口径。
//! 那些由 `crate::harness::decision_guard::verify_guard` 与 `crate::agent::tool_cache` 负责；
//! 本模块只消费「守卫是否已通过」这一结论（`guard_passed`）并做质量裁决。
//! 因此本文件零外部依赖、可被 `rustc --edition 2021 --test` 单文件直编，
//! 用于在并发 cargo target 锁被占用时仍能拿到真实测试证据。

use std::fmt;

// ── 类型定义 ────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SideEffectClass {
    /// 部署 / 创建 / 写 / 发 / 删 / 建会话：永远真实执行，永不复用。
    Provisioning,
    /// 有副作用但幂等：仅在幂等键 + 状态查询齐备时按 I2 判定。
    Execution,
    /// 查询 / 渲染 / 模板 / 只读分析。
    ReadOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerifierKind {
    /// 断网降级档：确定性规则。此时**不得自动 bypass**，只允许案例推荐。
    DeterministicRule,
    /// 独立上下文模型裁判（验证强度阶梯第二档）。
    IndependentModel,
    /// 回归集验收。
    RegressionSuite,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitKind {
    ExactHit,
    SemanticHit,
    CallbackBypass,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RejectReason {
    GuardNotPassed,
    VersionDrift,
    HazardForbidden,
    ProvisioningReuseAttempt,
    DeploymentNotExecuted,
    SmokeFailed,
    QualityRegression,
    NoSavings,
    LowConfidence,
    VerificationOverBudget,
    OfflineVerifierCannotBypass,
    /// ρ 与 verifier 成本量级尚未实测标定：自动复用必须整体关闭。
    CalibrationPending,
}

impl fmt::Display for RejectReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            RejectReason::GuardNotPassed => "guard not passed",
            RejectReason::VersionDrift => "evidence version drift",
            RejectReason::HazardForbidden => "hazard class not allowed",
            RejectReason::ProvisioningReuseAttempt => "provisioning action marked as reused",
            RejectReason::DeploymentNotExecuted => "deployment not actually executed",
            RejectReason::SmokeFailed => "deployment smoke check failed",
            RejectReason::QualityRegression => "quality regression (delta_q < 0)",
            RejectReason::NoSavings => "no token savings",
            RejectReason::LowConfidence => "verifier confidence below floor",
            RejectReason::VerificationOverBudget => "verification spent over budget",
            RejectReason::OfflineVerifierCannotBypass => "offline rule verifier cannot auto-bypass",
            RejectReason::CalibrationPending => "verification budget not yet calibrated",
        };
        f.write_str(s)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReuseVerdict {
    /// 允许跳过 Actor 推理。四要件缺一不可（DDL CHECK 同步强制）。
    VerifiedReuse {
        saved_tokens: u64,
        delta_q_bp: i32,
        verification_budget: u64,
    },
    /// 回退原生推理；draft 丢弃，绝不把旧决策当结论。
    RejectToActor { reason: RejectReason },
    /// 仅作案例推荐，不自动执行（断网 / 低风险降级路径）。
    RecommendOnly { reason: RejectReason },
}

/// 判定输入：由 `decision_guard::verify_guard` 的结论 + 执行观测 + 独立 verifier 结论组装。
/// 字段与 `docs/design/quality-receipt-v1.schema.json` 逐项对齐。
#[derive(Debug, Clone)]
pub struct QualityEvidence {
    pub side_effect_class: SideEffectClass,
    pub deployment_executed: bool,
    pub deployment_smoke_passed: bool,
    /// 是否有把该动作标记为「复用」的企图；Provisioning 下必须为 false。
    pub reused_marker: bool,
    /// 上游守卫是否已通过（哈希 + 原文逐字节 + 未过期 + 环境指纹）。
    pub guard_passed: bool,
    /// 版本三元组任一变更即为 true。
    pub version_drift: bool,
    /// 危险档是否在 allowlist 内（默认只允许 ReadOnly）。
    pub hazard_allowed: bool,
    pub actor_q_bp: i32,
    pub reuse_q_bp: i32,
    pub saved_tokens: u64,
    pub verifier_kind: VerifierKind,
    pub verifier_conf_bp: i32,
    pub verification_spent: u64,
    pub hit_kind: HitKind,
}

#[derive(Debug, Clone, Copy)]
pub struct Policy {
    /// I3 再投资系数，3000 = 30%。
    pub rho_bp: u16,
    /// verifier 置信度下限。
    pub min_conf_bp: i32,
    /// U2 下必须恒为 true，不可配置为 false。
    pub require_smoke: bool,
}

impl Default for Policy {
    fn default() -> Self {
        Self {
            rho_bp: 3_000,
            min_conf_bp: 9_000,
            require_smoke: true,
        }
    }
}

/// 上线闸门：ρ 与 verifier 相对 Actor 的成本量级**尚未实测标定**前，
/// 自动复用一律关闭（只给案例推荐），避免「验收被预算卡死」或「ρ 抬到 100%
/// 令净节省趋零」这两种假闭环。
///
/// 独立模型 verifier 是另一次完整 LLM 推理，并不比被跳过的 Actor 调用便宜；
/// 在线常规验收必须由**结构性便宜**的确定性验证承担，独立裁判只做离线标定
/// 与低频抽样仲裁（成本走离线预算）。`Calibrated` 只在附实测标定报告后人工切换。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CalibrationState {
    Uncalibrated,
    Calibrated {
        quality_floor_bp: i32,
        baseline_receipt_id: String,
    },
}

pub fn auto_reuse_enabled(state: &CalibrationState) -> bool {
    matches!(state, CalibrationState::Calibrated { .. })
}

/// 上线入口：未标定直接降级为「仅推荐」，标定后才进入质量守恒硬约束判定。
pub fn evaluate_with_calibration(
    state: &CalibrationState,
    ev: &QualityEvidence,
    policy: &Policy,
) -> ReuseVerdict {
    if !auto_reuse_enabled(state) {
        return ReuseVerdict::RecommendOnly {
            reason: RejectReason::CalibrationPending,
        };
    }
    evaluate_reuse(ev, policy)
}

impl QualityEvidence {
    /// 构造一个「合法且质量提高」的基线样本，供测试与合成基准复用。
    pub fn healthy() -> Self {
        Self {
            side_effect_class: SideEffectClass::ReadOnly,
            deployment_executed: true,
            deployment_smoke_passed: true,
            reused_marker: false,
            guard_passed: true,
            version_drift: false,
            hazard_allowed: true,
            actor_q_bp: 8_000,
            reuse_q_bp: 8_250,
            saved_tokens: 1_800,
            verifier_kind: VerifierKind::IndependentModel,
            verifier_conf_bp: 9_500,
            verification_spent: 400,
            hit_kind: HitKind::ExactHit,
        }
    }
}

// ── 纯函数 ──────────────────────────────────────────────────────────────────

/// I1：部署类副作用永不可跳过。漏判方向安全 —— 宁可少复用、变慢，不可跳过部署。
pub fn is_skippable(class: SideEffectClass) -> bool {
    !matches!(class, SideEffectClass::Provisioning)
}

/// Q 差值，basis point。正值 = 产出质量提高。
pub fn quality_delta(actor_q_bp: i32, reuse_q_bp: i32) -> i32 {
    reuse_q_bp - actor_q_bp
}

/// I3：验证再投资预算。整数运算，u128 中转防溢出；rho 上限 10000 bp。
pub fn verification_budget(saved_tokens: u64, rho_bp: u16) -> u64 {
    let rho = u128::from(rho_bp.min(10_000));
    let v = (u128::from(saved_tokens) * rho) / 10_000u128;
    v.min(u128::from(u64::MAX)) as u64
}

/// 净节省 = 省下 - 验证实耗。必须为正，否则复用不成立。
pub fn net_saved(saved_tokens: u64, verification_spent: u64) -> i64 {
    i64::try_from(saved_tokens).unwrap_or(i64::MAX)
        - i64::try_from(verification_spent).unwrap_or(i64::MAX)
}

/// 核心判定。顺序即优先级：部署 > 守卫 > 版本 > 质量 > 置信度 > 预算。
/// 任一硬约束不满足即拒绝，**不与 token 节省做交易**。
pub fn evaluate_reuse(ev: &QualityEvidence, policy: &Policy) -> ReuseVerdict {
    let reject = |r| ReuseVerdict::RejectToActor { reason: r };

    // I1 —— 最高优先级，先于一切收益判断。
    if ev.side_effect_class == SideEffectClass::Provisioning && ev.reused_marker {
        return reject(RejectReason::ProvisioningReuseAttempt);
    }
    if !ev.deployment_executed {
        return reject(RejectReason::DeploymentNotExecuted);
    }
    if policy.require_smoke && !ev.deployment_smoke_passed {
        return reject(RejectReason::SmokeFailed);
    }

    // 守卫与证据新鲜度。
    if !ev.guard_passed {
        return reject(RejectReason::GuardNotPassed);
    }
    if ev.version_drift {
        return reject(RejectReason::VersionDrift);
    }
    if !ev.hazard_allowed {
        return reject(RejectReason::HazardForbidden);
    }

    // 断网降级：确定性规则 verifier 不能自动 bypass，但也不阻断本地原生推理。
    if ev.verifier_kind == VerifierKind::DeterministicRule {
        return ReuseVerdict::RecommendOnly {
            reason: RejectReason::OfflineVerifierCannotBypass,
        };
    }

    if ev.saved_tokens == 0 {
        return reject(RejectReason::NoSavings);
    }

    // I2 —— 质量守恒。即使省下巨量 token，质量降 1bp 也拒绝。
    let delta = quality_delta(ev.actor_q_bp, ev.reuse_q_bp);
    if delta < 0 {
        return reject(RejectReason::QualityRegression);
    }

    if ev.verifier_conf_bp < policy.min_conf_bp {
        return reject(RejectReason::LowConfidence);
    }

    // I3 —— 验证成本不得吃掉全部节省。
    let budget = verification_budget(ev.saved_tokens, policy.rho_bp);
    if ev.verification_spent > budget {
        return reject(RejectReason::VerificationOverBudget);
    }

    ReuseVerdict::VerifiedReuse {
        saved_tokens: ev.saved_tokens,
        delta_q_bp: delta,
        verification_budget: budget,
    }
}

/// 负例对照：被 D2 否决的「多目标加权求和」目标函数。
/// 仅用于测试证明「加权和会误放行质量下降的复用」，生产代码不得调用。
#[doc(hidden)]
pub fn naive_weighted_score_accepts(ev: &QualityEvidence) -> bool {
    let saving = i64::try_from(ev.saved_tokens).unwrap_or(i64::MAX);
    let quality = i64::from(quality_delta(ev.actor_q_bp, ev.reuse_q_bp));
    saving * 10 + quality > 0
}

// ── 单元测试（含反例） ──────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    fn p() -> Policy {
        Policy::default()
    }

    fn reason(v: ReuseVerdict) -> RejectReason {
        match v {
            ReuseVerdict::RejectToActor { reason } => reason,
            ReuseVerdict::RecommendOnly { reason } => reason,
            ReuseVerdict::VerifiedReuse { .. } => panic!("expected rejection, got VerifiedReuse"),
        }
    }

    fn is_verified(v: &ReuseVerdict) -> bool {
        matches!(v, ReuseVerdict::VerifiedReuse { .. })
    }

    #[test]
    fn provisioning_is_never_skippable() {
        assert!(!is_skippable(SideEffectClass::Provisioning));
        assert!(is_skippable(SideEffectClass::Execution));
        assert!(is_skippable(SideEffectClass::ReadOnly));
    }

    #[test]
    fn healthy_evidence_passes_with_quality_gain() {
        let ev = QualityEvidence::healthy();
        match evaluate_reuse(&ev, &p()) {
            ReuseVerdict::VerifiedReuse {
                saved_tokens,
                delta_q_bp,
                verification_budget,
            } => {
                assert_eq!(saved_tokens, 1_800);
                assert_eq!(delta_q_bp, 250);
                assert_eq!(verification_budget, 540);
                assert!(delta_q_bp > 0, "U2: quality must improve, not merely hold");
            }
            other => panic!("unexpected verdict: {other:?}"),
        }
    }

    #[test]
    fn quality_held_flat_is_acceptable_floor() {
        let mut ev = QualityEvidence::healthy();
        ev.reuse_q_bp = ev.actor_q_bp;
        match evaluate_reuse(&ev, &p()) {
            ReuseVerdict::VerifiedReuse { delta_q_bp, .. } => assert_eq!(delta_q_bp, 0),
            other => panic!("unexpected verdict: {other:?}"),
        }
    }

    #[test]
    fn huge_saving_cannot_buy_a_one_bp_quality_regression() {
        // 魔鬼代言人反例：省 90% token、质量只降 1bp，也必须拒绝。
        let mut ev = QualityEvidence::healthy();
        ev.saved_tokens = 100_000;
        ev.reuse_q_bp = ev.actor_q_bp - 1;
        assert_eq!(
            reason(evaluate_reuse(&ev, &p())),
            RejectReason::QualityRegression
        );
    }

    #[test]
    fn weighted_sum_would_wrongly_accept_what_hard_constraint_rejects() {
        // 证明 D2：加权求和会把质量当可交易项，硬约束不会。
        let mut ev = QualityEvidence::healthy();
        ev.saved_tokens = 100_000;
        ev.reuse_q_bp = ev.actor_q_bp - 1;
        assert!(
            naive_weighted_score_accepts(&ev),
            "naive objective should accept"
        );
        assert!(
            !is_verified(&evaluate_reuse(&ev, &p())),
            "hard constraint must reject"
        );
    }

    #[test]
    fn provisioning_marked_reused_is_rejected_even_with_perfect_quality() {
        let mut ev = QualityEvidence::healthy();
        ev.side_effect_class = SideEffectClass::Provisioning;
        ev.reused_marker = true;
        ev.reuse_q_bp = 10_000;
        ev.saved_tokens = 1_000_000;
        assert_eq!(
            reason(evaluate_reuse(&ev, &p())),
            RejectReason::ProvisioningReuseAttempt
        );
    }

    #[test]
    fn deployment_not_executed_is_rejected() {
        let mut ev = QualityEvidence::healthy();
        ev.deployment_executed = false;
        assert_eq!(
            reason(evaluate_reuse(&ev, &p())),
            RejectReason::DeploymentNotExecuted
        );
    }

    #[test]
    fn smoke_failure_is_rejected() {
        let mut ev = QualityEvidence::healthy();
        ev.deployment_smoke_passed = false;
        assert_eq!(reason(evaluate_reuse(&ev, &p())), RejectReason::SmokeFailed);
    }

    #[test]
    fn guard_not_passed_is_rejected() {
        let mut ev = QualityEvidence::healthy();
        ev.guard_passed = false;
        assert_eq!(
            reason(evaluate_reuse(&ev, &p())),
            RejectReason::GuardNotPassed
        );
    }

    #[test]
    fn version_drift_is_rejected() {
        let mut ev = QualityEvidence::healthy();
        ev.version_drift = true;
        assert_eq!(
            reason(evaluate_reuse(&ev, &p())),
            RejectReason::VersionDrift
        );
    }

    #[test]
    fn forbidden_hazard_is_rejected() {
        let mut ev = QualityEvidence::healthy();
        ev.hazard_allowed = false;
        assert_eq!(
            reason(evaluate_reuse(&ev, &p())),
            RejectReason::HazardForbidden
        );
    }

    #[test]
    fn no_savings_is_rejected() {
        let mut ev = QualityEvidence::healthy();
        ev.saved_tokens = 0;
        assert_eq!(reason(evaluate_reuse(&ev, &p())), RejectReason::NoSavings);
    }

    #[test]
    fn low_verifier_confidence_is_rejected() {
        let mut ev = QualityEvidence::healthy();
        ev.verifier_conf_bp = 8_999;
        assert_eq!(
            reason(evaluate_reuse(&ev, &p())),
            RejectReason::LowConfidence
        );
    }

    #[test]
    fn verification_over_budget_is_rejected() {
        let mut ev = QualityEvidence::healthy();
        ev.verification_spent = 541; // budget = 1800 * 0.30 = 540
        assert_eq!(
            reason(evaluate_reuse(&ev, &p())),
            RejectReason::VerificationOverBudget
        );
    }

    #[test]
    fn offline_rule_verifier_recommends_only_and_never_bypasses() {
        let mut ev = QualityEvidence::healthy();
        ev.verifier_kind = VerifierKind::DeterministicRule;
        let v = evaluate_reuse(&ev, &p());
        assert!(matches!(v, ReuseVerdict::RecommendOnly { .. }));
        assert_eq!(reason(v), RejectReason::OfflineVerifierCannotBypass);
    }

    #[test]
    fn verification_budget_is_integer_exact_and_capped() {
        assert_eq!(verification_budget(1_800, 3_000), 540);
        assert_eq!(verification_budget(1, 3_000), 0);
        assert_eq!(verification_budget(1_000, 10_000), 1_000);
        assert_eq!(verification_budget(u64::MAX, 20_000), u64::MAX);
    }

    #[test]
    fn quality_delta_and_net_saved_are_signed_consistently() {
        assert_eq!(quality_delta(8_000, 8_250), 250);
        assert_eq!(quality_delta(8_000, 7_999), -1);
        assert_eq!(net_saved(1_800, 400), 1_400);
        assert!(net_saved(100, 400) < 0);
    }

    #[test]
    fn hit_kind_is_not_a_verdict_and_does_not_change_it() {
        // D9：命中口径三分是观测，不是判定；换 hit_kind 不改变质量裁决。
        let mut ev = QualityEvidence::healthy();
        let baseline = evaluate_reuse(&ev, &p());
        for kind in [
            HitKind::ExactHit,
            HitKind::SemanticHit,
            HitKind::CallbackBypass,
        ] {
            ev.hit_kind = kind;
            assert_eq!(evaluate_reuse(&ev, &p()), baseline);
        }
    }

    #[test]
    fn every_verified_reuse_satisfies_all_three_invariants() {
        // 遍历一组合成证据，任何 VerifiedReuse 都必须同时满足 I1/I2/I3。
        let mut cases = Vec::new();
        for q_delta in [-50, -1, 0, 1, 250] {
            for exec in [false, true] {
                for smoke in [false, true] {
                    for conf in [8_000, 9_500] {
                        let mut ev = QualityEvidence::healthy();
                        ev.reuse_q_bp = ev.actor_q_bp + q_delta;
                        ev.deployment_executed = exec;
                        ev.deployment_smoke_passed = smoke;
                        ev.verifier_conf_bp = conf;
                        cases.push(ev);
                    }
                }
            }
        }
        let mut verified = 0;
        for ev in &cases {
            if let ReuseVerdict::VerifiedReuse {
                saved_tokens,
                delta_q_bp,
                verification_budget,
            } = evaluate_reuse(ev, &p())
            {
                verified += 1;
                assert!(
                    ev.deployment_executed && ev.deployment_smoke_passed,
                    "I1 violated"
                );
                assert!(delta_q_bp >= 0, "I2 violated");
                assert!(ev.verification_spent <= verification_budget, "I3 violated");
                assert!(saved_tokens > 0, "savings must be positive");
            }
        }
        // 非降质量的 3 个 delta × 部署真 × 冒烟真 × 置信达标（9500 >= 9000） = 3。
        assert_eq!(
            verified, 3,
            "only non-regressing, deployed, smoked, confident cases pass"
        );
    }

    #[test]
    fn uncalibrated_state_never_allows_auto_reuse_even_with_perfect_evidence() {
        // 评审问题 1：ρ 未实测标定前，再漂亮的证据也不得自动 bypass。
        let mut ev = QualityEvidence::healthy();
        ev.saved_tokens = 1_000_000;
        ev.reuse_q_bp = 10_000;
        let v = evaluate_with_calibration(&CalibrationState::Uncalibrated, &ev, &p());
        assert!(matches!(v, ReuseVerdict::RecommendOnly { .. }));
        assert_eq!(reason(v), RejectReason::CalibrationPending);
        assert!(!auto_reuse_enabled(&CalibrationState::Uncalibrated));
    }

    #[test]
    fn calibrated_state_delegates_to_hard_constraints_not_to_savings() {
        let state = CalibrationState::Calibrated {
            quality_floor_bp: 8_000,
            baseline_receipt_id: "offline-run-1".to_string(),
        };
        assert!(auto_reuse_enabled(&state));
        let ev = QualityEvidence::healthy();
        assert!(matches!(
            evaluate_with_calibration(&state, &ev, &p()),
            ReuseVerdict::VerifiedReuse { .. }
        ));
        // 标定后硬约束依然不可交易：质量降 1bp 仍拒绝。
        let mut bad = ev.clone();
        bad.reuse_q_bp = bad.actor_q_bp - 1;
        bad.saved_tokens = 1_000_000;
        assert_eq!(
            reason(evaluate_with_calibration(&state, &bad, &p())),
            RejectReason::QualityRegression
        );
    }
}
