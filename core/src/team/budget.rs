//! 团队预算账本：按份额分配、闲置返还、可扩容挂点。
//!
//! 账本只做**记账与约束**，不决定「什么时候扩容」——那是 [`ExpansionPolicy`] 的
//! 职责。默认策略把「有实际进展」作为扩容依据；没有进展就拒绝，这是为了只拦
//! 病态循环，不把正常的长任务误杀。

use std::collections::BTreeMap;

use serde::Serialize;

/// 一个角色的预算份额（万分比）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BudgetShare {
    /// 角色 id。
    pub role: String,
    /// 份额（万分比），所有角色合计必须为 10000。
    pub share_bp: u32,
}

impl BudgetShare {
    /// 构造份额。
    pub fn new(role: impl Into<String>, share_bp: u32) -> Self {
        Self {
            role: role.into(),
            share_bp,
        }
    }
}

/// 账本错误。
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LedgerError {
    /// 总量必须大于 0。
    #[error("预算总量必须大于 0")]
    ZeroBudget,
    /// 份额表为空。
    #[error("份额表为空")]
    NoShares,
    /// 角色重复。
    #[error("角色 {0} 的份额重复")]
    DuplicateRole(String),
    /// 份额合计不是 10000。
    #[error("份额合计必须是 10000 bp，实际 {0}")]
    ShareSum(u32),
    /// 未知角色。
    #[error("未知角色：{0}")]
    UnknownRole(String),
    /// 预算池不足。
    #[error("预算池不足：申请 {requested}，可用 {pool}")]
    PoolExhausted {
        /// 申请量。
        requested: u64,
        /// 当前池余量。
        pool: u64,
    },
    /// 角色授权不足。
    #[error("角色 {role} 授权不足：已用 {used} / 授权 {granted}，本次再要 {requested}")]
    GrantExceeded {
        /// 角色 id。
        role: String,
        /// 已授权。
        granted: u64,
        /// 已使用。
        used: u64,
        /// 本次申请。
        requested: u64,
    },
}

#[derive(Debug, Clone, Copy, Default)]
struct Slot {
    granted: u64,
    used: u64,
    released: u64,
}

/// 角色余额快照。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoleBalance {
    /// 角色 id。
    pub role: String,
    /// 已授权。
    pub granted: u64,
    /// 已使用。
    pub used: u64,
    /// 剩余可用（授权 - 已用）。
    pub remaining: u64,
    /// 已返还给公共池的闲置额度。
    pub released: u64,
}

/// 账本快照。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LedgerSnapshot {
    /// 当前总量（含扩容）。
    pub total: u64,
    /// 公共池余量。
    pub pool: u64,
    /// 全部角色已用合计。
    pub used: u64,
    /// 全部角色已返还合计。
    pub released: u64,
    /// 扩容次数。
    pub expansions: u32,
    /// 角色余额（按 id 升序）。
    pub roles: Vec<RoleBalance>,
}

/// 扩容请求。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpansionRequest {
    /// 请求时的总量。
    pub total: u64,
    /// 请求时的公共池余量。
    pub pool: u64,
    /// 全部角色已用合计。
    pub used: u64,
    /// 本次希望新增的额度。
    pub requested: u64,
    /// 是否已有实际进展（新产出 / 命令成功 / 依赖推进）。
    pub has_progress: bool,
    /// 扩容理由（写进审计事件）。
    pub reason: String,
}

/// 扩容结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpansionGrant {
    /// 实际批准的新增额度；0 表示拒绝。
    pub granted: u64,
    /// 稳定理由码。
    pub code: String,
    /// 可读理由。
    pub reason: String,
}

/// 扩容策略挂点。A1 的自适应预算实现可在此接入，不需要改本账本。
pub trait ExpansionPolicy {
    /// 决定是否批准扩容。
    fn decide(&self, request: &ExpansionRequest) -> ExpansionGrant;
}

/// 默认自适应扩容策略：有进展才扩，且总量不超过配置倍数。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdaptiveExpansionPolicy {
    /// 总量相对请求时点的最大倍数。
    pub max_multiplier: u32,
    /// 低于该使用率时视为「仍有闲置」，不扩容。
    pub min_used_ratio_bp: u32,
}

impl Default for AdaptiveExpansionPolicy {
    fn default() -> Self {
        Self {
            max_multiplier: 2,
            min_used_ratio_bp: 6_000,
        }
    }
}

impl ExpansionPolicy for AdaptiveExpansionPolicy {
    fn decide(&self, request: &ExpansionRequest) -> ExpansionGrant {
        if request.requested == 0 {
            return ExpansionGrant {
                granted: 0,
                code: "empty_request".to_string(),
                reason: "扩容请求为 0".to_string(),
            };
        }
        if !request.has_progress {
            return ExpansionGrant {
                granted: 0,
                code: "no_progress".to_string(),
                reason: "本轮没有实际进展，不扩容（只对病态循环止损）".to_string(),
            };
        }
        let used_ratio_bp = if request.total == 0 {
            10_000
        } else {
            (u128::from(request.used) * 10_000 / u128::from(request.total)) as u32
        };
        if used_ratio_bp < self.min_used_ratio_bp {
            return ExpansionGrant {
                granted: 0,
                code: "headroom".to_string(),
                reason: format!(
                    "使用率 {used_ratio_bp}bp 低于阈值 {}bp，仍有闲置额度，无需扩容",
                    self.min_used_ratio_bp
                ),
            };
        }
        let max_total = u128::from(request.total) * u128::from(self.max_multiplier.max(1));
        let extra_cap = max_total.saturating_sub(u128::from(request.total)) as u64;
        let granted = request.requested.min(extra_cap);
        if granted == 0 {
            ExpansionGrant {
                granted: 0,
                code: "cap_reached".to_string(),
                reason: format!(
                    "已到 {} 倍总量上限（total={}, max={}）",
                    self.max_multiplier, request.total, max_total
                ),
            }
        } else {
            ExpansionGrant {
                granted,
                code: "progress_expanded".to_string(),
                reason: format!(
                    "有进展且使用率 {used_ratio_bp}bp ≥ {}bp，批准扩容 {}",
                    self.min_used_ratio_bp, granted
                ),
            }
        }
    }
}

/// 团队预算账本。
#[derive(Debug, Clone)]
pub struct TeamLedger {
    total: u64,
    pool: u64,
    slots: BTreeMap<String, Slot>,
    progress: bool,
    expansions: u32,
}

impl TeamLedger {
    /// 按份额建立账本。份额合计必须是 10000 bp。
    pub fn new(total: u64, shares: &[BudgetShare]) -> Result<Self, LedgerError> {
        if total == 0 {
            return Err(LedgerError::ZeroBudget);
        }
        if shares.is_empty() {
            return Err(LedgerError::NoShares);
        }
        let mut slots: BTreeMap<String, Slot> = BTreeMap::new();
        let mut sum_bp: u32 = 0;
        for share in shares {
            if slots.contains_key(&share.role) {
                return Err(LedgerError::DuplicateRole(share.role.clone()));
            }
            sum_bp = sum_bp.saturating_add(share.share_bp);
            slots.insert(share.role.clone(), Slot::default());
        }
        if sum_bp != 10_000 {
            return Err(LedgerError::ShareSum(sum_bp));
        }
        let mut granted_total: u64 = 0;
        for share in shares {
            let granted = (u128::from(total) * u128::from(share.share_bp) / 10_000) as u64;
            granted_total = granted_total.saturating_add(granted);
            if let Some(slot) = slots.get_mut(&share.role) {
                slot.granted = granted;
            }
        }
        let pool = total.saturating_sub(granted_total);
        Ok(Self {
            total,
            pool,
            slots,
            progress: false,
            expansions: 0,
        })
    }

    /// 记录「本轮有实际进展」，供扩容策略使用。
    pub fn record_progress(&mut self) {
        self.progress = true;
    }

    /// 是否已有进展。
    pub fn has_progress(&self) -> bool {
        self.progress
    }

    /// 总量（含扩容）。
    pub fn total(&self) -> u64 {
        self.total
    }

    /// 公共池余量。
    pub fn pool(&self) -> u64 {
        self.pool
    }

    /// 角色剩余额度。
    pub fn remaining_for(&self, role: &str) -> u64 {
        self.slots
            .get(role)
            .map(|slot| slot.granted.saturating_sub(slot.used))
            .unwrap_or(0)
    }

    /// 角色已用额度。
    pub fn used_for(&self, role: &str) -> u64 {
        self.slots.get(role).map(|slot| slot.used).unwrap_or(0)
    }

    /// 从公共池给角色追加授权。
    pub fn grant_from_pool(&mut self, role: &str, amount: u64) -> Result<u64, LedgerError> {
        if !self.slots.contains_key(role) {
            return Err(LedgerError::UnknownRole(role.to_string()));
        }
        if amount > self.pool {
            return Err(LedgerError::PoolExhausted {
                requested: amount,
                pool: self.pool,
            });
        }
        if let Some(slot) = self.slots.get_mut(role) {
            slot.granted = slot.granted.saturating_add(amount);
        }
        self.pool -= amount;
        Ok(amount)
    }

    /// 记一笔消耗。
    pub fn charge(&mut self, role: &str, amount: u64) -> Result<(), LedgerError> {
        let slot = self
            .slots
            .get_mut(role)
            .ok_or_else(|| LedgerError::UnknownRole(role.to_string()))?;
        let requested_after = slot.used.saturating_add(amount);
        if requested_after > slot.granted {
            return Err(LedgerError::GrantExceeded {
                role: role.to_string(),
                granted: slot.granted,
                used: slot.used,
                requested: amount,
            });
        }
        slot.used = requested_after;
        Ok(())
    }

    /// 角色结束或暂时闲置时，把未用额度还回公共池。返回返还量。
    pub fn release_idle(&mut self, role: &str) -> u64 {
        let Some(slot) = self.slots.get_mut(role) else {
            return 0;
        };
        let unused = slot.granted.saturating_sub(slot.used);
        if unused == 0 {
            return 0;
        }
        slot.granted -= unused;
        slot.released = slot.released.saturating_add(unused);
        self.pool = self.pool.saturating_add(unused);
        unused
    }

    /// 通过策略申请扩容。批准后总量与公共池同步增加。
    pub fn expand(
        &mut self,
        policy: &dyn ExpansionPolicy,
        requested: u64,
        reason: &str,
    ) -> ExpansionGrant {
        let used: u64 = self.slots.values().map(|slot| slot.used).sum();
        let request = ExpansionRequest {
            total: self.total,
            pool: self.pool,
            used,
            requested,
            has_progress: self.progress,
            reason: reason.to_string(),
        };
        let grant = policy.decide(&request);
        if grant.granted > 0 {
            self.total = self.total.saturating_add(grant.granted);
            self.pool = self.pool.saturating_add(grant.granted);
            self.expansions += 1;
        }
        grant
    }

    /// 快照（角色按 id 升序，确定性）。
    pub fn snapshot(&self) -> LedgerSnapshot {
        let roles: Vec<RoleBalance> = self
            .slots
            .iter()
            .map(|(role, slot)| RoleBalance {
                role: role.clone(),
                granted: slot.granted,
                used: slot.used,
                remaining: slot.granted.saturating_sub(slot.used),
                released: slot.released,
            })
            .collect();
        LedgerSnapshot {
            total: self.total,
            pool: self.pool,
            used: roles.iter().map(|role| role.used).sum(),
            released: roles.iter().map(|role| role.released).sum(),
            expansions: self.expansions,
            roles,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shares(pairs: &[(&str, u32)]) -> Vec<BudgetShare> {
        pairs
            .iter()
            .map(|(role, bp)| BudgetShare::new(*role, *bp))
            .collect()
    }

    #[test]
    fn allocation_matches_shares() {
        let ledger = TeamLedger::new(1000, &shares(&[("lead", 6000), ("worker-1", 4000)]))
            .expect("份额合法");
        assert_eq!(ledger.remaining_for("lead"), 600);
        assert_eq!(ledger.remaining_for("worker-1"), 400);
        assert_eq!(ledger.pool(), 0);
        assert_eq!(ledger.total(), 1000);
    }

    #[test]
    fn idle_budget_is_returned_and_reusable() {
        let mut ledger = TeamLedger::new(1000, &shares(&[("lead", 6000), ("worker-1", 4000)]))
            .expect("份额合法");
        ledger.charge("lead", 300).expect("在授权内");
        let returned = ledger.release_idle("lead");
        assert_eq!(returned, 300, "闲置的 300 必须全部返还");
        assert_eq!(ledger.pool(), 300);

        ledger.grant_from_pool("worker-1", 100).expect("池里有钱");
        assert_eq!(ledger.remaining_for("worker-1"), 500);
        assert_eq!(ledger.pool(), 200);
        ledger.charge("worker-1", 500).expect("授权已补足");
        assert_eq!(ledger.snapshot().used, 800);
    }

    #[test]
    fn charge_beyond_grant_is_rejected() {
        let mut ledger =
            TeamLedger::new(100, &shares(&[("worker-1", 10000)]).to_vec()).expect("份额合法");
        assert!(matches!(
            ledger.charge("worker-1", 101),
            Err(LedgerError::GrantExceeded { .. })
        ));
    }

    #[test]
    fn expansion_requires_progress_then_respects_multiplier() {
        let mut ledger =
            TeamLedger::new(1000, &shares(&[("worker-1", 10000)]).to_vec()).expect("份额合法");
        let policy = AdaptiveExpansionPolicy::default();
        let denied = ledger.expand(&policy, 500, "需要更多检索预算");
        assert_eq!(denied.granted, 0);
        assert_eq!(denied.code, "no_progress");
        assert_eq!(ledger.total(), 1000);

        ledger.charge("worker-1", 850).expect("在授权内");
        ledger.record_progress();
        let granted = ledger.expand(&policy, 500, "有进展");
        assert_eq!(granted.granted, 500);
        assert_eq!(granted.code, "progress_expanded");
        assert_eq!(ledger.total(), 1500);
        assert_eq!(ledger.pool(), 500);

        let at_cap = ledger.expand(&policy, 2000, "再扩");
        assert_eq!(at_cap.granted, 0);
        assert_eq!(at_cap.code, "headroom", "公共池仍有 500，不算紧张");
    }

    #[test]
    fn share_sum_must_be_full_pie() {
        assert!(matches!(
            TeamLedger::new(100, &shares(&[("a", 5000), ("b", 4000)]).to_vec()),
            Err(LedgerError::ShareSum(9000))
        ));
        assert!(matches!(
            TeamLedger::new(0, &shares(&[("a", 10000)]).to_vec()),
            Err(LedgerError::ZeroBudget)
        ));
        assert!(matches!(
            TeamLedger::new(100, &shares(&[("a", 10000), ("a", 0)]).to_vec()),
            Err(LedgerError::DuplicateRole(_))
        ));
    }

    #[test]
    fn unknown_role_is_an_error_not_a_silent_noop() {
        let mut ledger =
            TeamLedger::new(100, &shares(&[("worker-1", 10000)]).to_vec()).expect("份额合法");
        assert!(matches!(
            ledger.charge("ghost", 10),
            Err(LedgerError::UnknownRole(_))
        ));
        assert!(matches!(
            ledger.grant_from_pool("ghost", 10),
            Err(LedgerError::UnknownRole(_))
        ));
        assert_eq!(ledger.release_idle("ghost"), 0);
    }
}
