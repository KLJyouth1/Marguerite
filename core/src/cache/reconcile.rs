//! 命中率对账（设计册 §⑤.3）：把「一个百分比」升级成「残差为 0 的恒等式」。
//!
//! ```text
//! Σinput = Σcached + ΣnewContent + ΣcompRepay + ΣttlRepay        （残差必须 = 0）
//! 净节省  = Σcached × (1 − read) − Σcreation × (write − 1)        （倍率未知 → 不算，不装 0）
//! ```
//!
//! # 为什么不能只报一个百分比
//!
//! coverage 只能说「掉了一半」，说不出**掉在哪**。三分类之后，掉的 token 知道花在哪：
//! 本轮合法新增（本来就要付）、压缩折叠导致的前缀分叉重付（我们自己的压缩策略造成的）、
//! TTL 过期或客户端改写（节奏问题）。后两类的证据本仓已经有：
//! [`super::PrefixCacheTracker::observe_stable_prefix_scoped`] 的按 scope 漂移计数，
//! 以及 [`super::PrefixCacheTracker::note_prefix_repay`] 登记的重付预告。
//!
//! # 诚实边界（这一节是合同的一部分，不是脚注）
//!
//! 1. **残差 0 是构造性的**：每轮未命中按定义 = `input − cached`，四桶分完即恒等。
//!    所以 `residual == 0` 抓的是「有没有第二处偷偷求和 / 漏加字段」，
//!    **不等于**归因很准。归因准不准由 `attribution_ratio` 与逐桶 `basis` 单独暴露。
//! 2. **每一笔归因都带依据标签**（[`BASIS_*`]）：provider 事实 > 登记事件 > 推断 > 假定。
//!    只有 provider 事实与登记事件算「已归因」；推断与假定部分如实显示。
//! 3. **无流量 ≠ 0%**：没有上报时 `coverage_pct = None` + `nosample = true`。
//! 4. **塌缩不是 bug**：重启/换 key/换模型后命中骤降是 KV 缓存丢失（预期行为），
//!    单独在 `collapse` 字段说明，不混进 miss 归因。
//! 5. **无证据不摊派**：完全没有前缀登记也没有 creation 上报时，未命中全部记成
//!    `new_content` 但 basis 标为 `assumed_new`，`attribution_ratio = 0` ——
//!    面板显示「无法归因」，而不是显示一个看起来很合理的百分比。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// 桶名（与 `cache.status` 的 `reconcile` 子对象字段一一对应）。
pub const CLASS_NEW_CONTENT: &str = "new_content";
/// 压缩折叠导致的前缀分叉重付。
pub const CLASS_COMPACTION_REPAY: &str = "compaction_repay";
/// TTL 过期或客户端改写导致的前缀重付。
pub const CLASS_TTL_REPAY: &str = "ttl_repay";

/// 归因依据：provider 直接报出的缓存写入量。
pub const BASIS_PROVIDER_CREATION: &str = "provider_creation";
/// 归因依据：装配/压缩层登记的前缀重付预告。
pub const BASIS_REGISTERED_EVENT: &str = "registered_event";
/// 归因依据：先前命中过、本轮命中归零 → 推断为前缀重建（TTL/驱逐）。
pub const BASIS_INFERRED_REBUILD: &str = "inferred_rebuild";
/// 归因依据：无 —— 假定为本轮合法新增（诚实标记，不当作证据）。
pub const BASIS_ASSUMED_NEW: &str = "assumed_new";

/// 一次调用的用量事实（全部来自 provider 归一后的读数）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CallUsage {
    /// 归一后的总输入 token（Anthropic = input+read+creation；OpenAI/DeepSeek = prompt_tokens）。
    pub total_input_tokens: u64,
    /// 缓存读 token。
    pub cached_tokens: u64,
    /// 缓存写 token（provider 报的 creation）。
    pub creation_tokens: u64,
    /// provider 是否**报出**了 creation 字段（报 0 也算报了）。
    ///
    /// 这条布尔是必需的：DeepSeek 恒不报（写 = 普通输入价），
    /// 把「没报」当「写 0」就会把该归到重付的量摊给 new_content。
    pub creation_reported: bool,
}

/// 本轮的前缀证据（由装配层/压缩层登记，provider 不知道这些）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PrefixEvidence {
    /// 压缩导致的前缀分叉：预计重付 token（0 = 本轮无该事件）。
    pub compaction_repay: u64,
    /// 客户端改写导致的前缀重付：预计 token（0 = 本轮无该事件）。
    pub rewrite_repay: u64,
    /// 当前冻结前缀长度（累计，含工具声明）。0 = 未登记（CLI / 老装配路径）。
    pub frozen_prefix_tokens: u64,
    /// 先前是否观测到过缓存命中：区分「冷启动首建」与「命中过期」。
    pub had_previous_hit: bool,
}

/// 健康档（起点 90/70；调研C [C-7] 明确说这是经验值不是权威标定）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HealthBand {
    /// 没有任何上报 —— 不是 0%，是没有样本。
    NoSample,
    Healthy,
    Watch,
    Investigate,
}

impl HealthBand {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NoSample => "no_sample",
            Self::Healthy => "healthy",
            Self::Watch => "watch",
            Self::Investigate => "investigate",
        }
    }
}

/// 三档阈值与异常行门槛。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HealthBands {
    pub healthy_pct: f64,
    pub watch_pct: f64,
    /// 未命中 token ≥ 该值即单独列一行异常。
    pub anomaly_miss_tokens: u64,
    /// coverage 低于该值即列行。
    pub anomaly_coverage_pct: f64,
    /// 阈值来源（面板必须显示「自标定」还是「经验起点」，否则是假精确）。
    pub source: &'static str,
}

impl Default for HealthBands {
    fn default() -> Self {
        Self {
            healthy_pct: 90.0,
            watch_pct: 70.0,
            anomaly_miss_tokens: 5_000,
            anomaly_coverage_pct: 85.0,
            source: "经验起点（调研C [C-7]，本机流量分布尚未自标定）",
        }
    }
}

impl HealthBands {
    /// 覆盖健康档。**坏值一律不生效**（来源标签保持不变就是「没用上」的证据）。
    #[must_use]
    pub fn with_coverage_bands(mut self, healthy_pct: f64, watch_pct: f64) -> Self {
        if healthy_pct.is_finite()
            && watch_pct.is_finite()
            && 0.0 < watch_pct
            && watch_pct < healthy_pct
            && healthy_pct <= 100.0
        {
            self.healthy_pct = healthy_pct;
            self.watch_pct = watch_pct;
            self.source = "运营覆盖（MARGUERITE_CACHE_HEALTH_BANDS）";
        }
        self
    }

    #[must_use]
    pub fn classify(self, coverage_pct: Option<f64>) -> HealthBand {
        match coverage_pct {
            None => HealthBand::NoSample,
            Some(v) if v >= self.healthy_pct => HealthBand::Healthy,
            Some(v) if v >= self.watch_pct => HealthBand::Watch,
            Some(_) => HealthBand::Investigate,
        }
    }
}

const ENV_BANDS: &str = "MARGUERITE_CACHE_HEALTH_BANDS";

/// 从进程环境读健康档（`"90,70"` 形态；唯一读取点）。
#[must_use]
pub fn bands_from_env() -> HealthBands {
    let Ok(raw) = std::env::var(ENV_BANDS) else {
        return HealthBands::default();
    };
    let mut parts = raw
        .split([',', '/', ' '])
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let healthy = parts.next().and_then(|v| v.parse::<f64>().ok());
    let watch = parts.next().and_then(|v| v.parse::<f64>().ok());
    match (healthy, watch) {
        (Some(h), None) => HealthBands::default().with_coverage_bands(h, 70.0),
        (Some(h), Some(w)) => HealthBands::default().with_coverage_bands(h, w),
        _ => HealthBands::default(),
    }
}

/// 一行异常记录（面板「只列异常行」的数据源）。
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Anomaly {
    /// `coverage_low` / `miss_heavy` / `unattributed_heavy` / `residual_imbalance` /
    /// `collapse` / `no_sample` / `cached_exceeds_input`
    pub kind: &'static str,
    pub detail: String,
    pub tokens: u64,
}

/// 对账台账：逐笔累加，四桶 + basis 明细。
///
/// 之所以是「台账 + 快照」而不是「每次现算」：恒等式要在**累计量**上成立
/// （`Σinput = Σcached + Σ桶`），逐笔归因后累加才能既保持残差 0，又留下依据比例。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ReconcileLedger {
    pub calls: u64,
    pub total_input_tokens: u64,
    pub cached_tokens: u64,
    pub creation_tokens: u64,
    pub creation_reported_calls: u64,
    /// provider 报出的读数越界（cached > input）次数 —— 归一函数有问题的直接证据。
    pub clamped_calls: u64,
    /// 四桶累计。
    pub new_content_tokens: u64,
    pub compaction_repay_tokens: u64,
    pub ttl_repay_tokens: u64,
    /// 各依据累计（`basis_*` → token）。
    pub basis: BTreeMap<String, u64>,
    /// 塌缩说明（由外部登记；只解释命中骤降，不参与恒等式）。
    pub collapse: Option<String>,
}

impl ReconcileLedger {
    /// 累记一笔。返回本轮的分桶结果（便于单测逐笔核对，也便于日志复现）。
    pub fn record(&mut self, usage: CallUsage, evidence: PrefixEvidence) -> CallSplit {
        self.calls += 1;
        self.total_input_tokens = self
            .total_input_tokens
            .saturating_add(usage.total_input_tokens);
        let cached = usage.cached_tokens.min(usage.total_input_tokens);
        if usage.cached_tokens > usage.total_input_tokens {
            self.clamped_calls += 1;
        }
        self.cached_tokens = self.cached_tokens.saturating_add(cached);
        self.creation_tokens = self.creation_tokens.saturating_add(usage.creation_tokens);
        if usage.creation_reported {
            self.creation_reported_calls += 1;
        }

        let miss = usage.total_input_tokens.saturating_sub(cached);
        let split = split_miss(miss, usage, evidence);

        self.new_content_tokens = self.new_content_tokens.saturating_add(split.new_content);
        self.compaction_repay_tokens = self
            .compaction_repay_tokens
            .saturating_add(split.compaction_repay);
        self.ttl_repay_tokens = self.ttl_repay_tokens.saturating_add(split.ttl_repay);
        for (basis, tokens) in [
            (BASIS_PROVIDER_CREATION, split.basis_provider),
            (BASIS_REGISTERED_EVENT, split.basis_event),
            (BASIS_INFERRED_REBUILD, split.basis_inferred),
            (BASIS_ASSUMED_NEW, split.basis_assumed),
        ] {
            if tokens > 0 {
                *self.basis.entry(basis.to_string()).or_insert(0) += tokens;
            }
        }
        split
    }

    /// 恒等式残差：`Σinput − Σcached − Σ三桶`。**必须为 0**。
    #[must_use]
    pub fn residual(&self) -> i64 {
        let accounted = self.cached_tokens as i128
            + self.new_content_tokens as i128
            + self.compaction_repay_tokens as i128
            + self.ttl_repay_tokens as i128;
        (self.total_input_tokens as i128 - accounted) as i64
    }

    #[must_use]
    pub fn miss_tokens(&self) -> u64 {
        self.total_input_tokens.saturating_sub(self.cached_tokens)
    }

    /// 主指标：token 加权 coverage ∈ [0,100]；`None` = 无样本（**不是 0%**）。
    #[must_use]
    pub fn coverage_pct(&self) -> Option<f64> {
        if self.calls == 0 || self.total_input_tokens == 0 {
            return None;
        }
        Some(
            ((self.cached_tokens as f64 / self.total_input_tokens as f64) * 100.0)
                .clamp(0.0, 100.0),
        )
    }

    /// 已归因比例 = (provider 事实 + 登记事件) / 未命中；`None` = 没有未命中可归因。
    #[must_use]
    pub fn attribution_ratio(&self) -> Option<f64> {
        let miss = self.miss_tokens();
        if miss == 0 {
            return None;
        }
        let attributed = self
            .basis
            .get(BASIS_PROVIDER_CREATION)
            .copied()
            .unwrap_or(0)
            + self.basis.get(BASIS_REGISTERED_EVENT).copied().unwrap_or(0);
        Some((attributed as f64 / miss as f64).clamp(0.0, 1.0))
    }

    /// 快照视图（不复制台账语义，只为出报表）。
    #[must_use]
    pub fn snapshot(&self, bands: HealthBands, net: NetSaving) -> ReconcileSnapshot {
        let coverage = self.coverage_pct();
        let health = bands.classify(coverage);
        let miss = self.miss_tokens();
        let attributed_ratio = self.attribution_ratio();

        let mut anomalies = Vec::new();
        match coverage {
            Some(v) if v < bands.anomaly_coverage_pct => anomalies.push(Anomaly {
                kind: "coverage_low",
                detail: format!(
                    "coverage {v:.1}% 低于异常线 {:.1}%（健康档 {}）",
                    bands.anomaly_coverage_pct,
                    bands.health_label()
                ),
                tokens: miss,
            }),
            Some(_) => {}
            None if self.calls == 0 => {}
            None => anomalies.push(Anomaly {
                kind: "no_sample",
                detail: "有调用但没有归一后的输入 token（用量字段缺失，不冒充 0%）".to_string(),
                tokens: 0,
            }),
        }
        if miss >= bands.anomaly_miss_tokens && miss > 0 {
            anomalies.push(Anomaly {
                kind: "miss_heavy",
                detail: format!(
                    "累计未命中 {miss} token ≥ 异常线 {}",
                    bands.anomaly_miss_tokens
                ),
                tokens: miss,
            });
        }
        if let Some(ratio) = attributed_ratio {
            if ratio < 0.5 {
                anomalies.push(Anomaly {
                    kind: "unattributed_heavy",
                    detail: format!(
                        "过半未命中无法归因（归因比例 {:.0}%）：provider 未报 cache_creation 且未登记前缀重付事件",
                        ratio * 100.0
                    ),
                    tokens: miss.saturating_sub(
                        self.basis
                            .get(BASIS_PROVIDER_CREATION)
                            .copied()
                            .unwrap_or(0)
                            .saturating_add(
                                self.basis.get(BASIS_REGISTERED_EVENT).copied().unwrap_or(0),
                            ),
                    ),
                });
            }
        }
        let residual = self.residual();
        if residual != 0 {
            anomalies.push(Anomaly {
                kind: "residual_imbalance",
                detail: "恒等式不平：存在第二处求和或新字段漏加（见 §⑤.3 归一防错）".to_string(),
                tokens: residual.unsigned_abs(),
            });
        }
        if self.clamped_calls > 0 {
            anomalies.push(Anomaly {
                kind: "cached_exceeds_input",
                detail: format!(
                    "{} 次的缓存读读数大于归一总输入（归一函数口径可疑，已夹住以免虚报 100%）",
                    self.clamped_calls
                ),
                tokens: self.clamped_calls,
            });
        }
        if self.collapse.is_some() {
            anomalies.push(Anomaly {
                kind: "collapse",
                detail: "命中塌缩（重启/换 key/换模型的预期行为，不是 bug）".to_string(),
                tokens: self.cached_tokens,
            });
        }

        ReconcileSnapshot {
            calls: self.calls,
            total_input_tokens: self.total_input_tokens,
            cached_tokens: self.cached_tokens,
            creation_tokens: self.creation_tokens,
            creation_reported: self.creation_reported_calls > 0,
            miss_tokens: miss,
            new_content_tokens: self.new_content_tokens,
            compaction_repay_tokens: self.compaction_repay_tokens,
            ttl_repay_tokens: self.ttl_repay_tokens,
            basis: self.basis.clone(),
            residual,
            coverage_pct: coverage,
            attribution_ratio: attributed_ratio,
            health,
            bands,
            anomalies,
            collapse: self.collapse.clone(),
            net,
        }
    }
}

impl HealthBands {
    fn health_label(self) -> &'static str {
        if self.source.contains("自标定") {
            "已自标定"
        } else {
            "经验起点"
        }
    }
}

/// 单笔分桶结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CallSplit {
    pub miss_tokens: u64,
    pub new_content: u64,
    pub compaction_repay: u64,
    pub ttl_repay: u64,
    pub basis_provider: u64,
    pub basis_event: u64,
    pub basis_inferred: u64,
    pub basis_assumed: u64,
}

/// 三分类规则（**唯一实现**，禁止第二处再算一遍）。
///
/// 判定顺序（provider 事实优先，其次登记事件，再退回推断）：
/// 1. 登记的压缩重付预告 → `compaction_repay`（压缩改写前缀 = CacheLint 的 openclaw#58038 缺陷类）；
/// 2. 登记的改写出预告 → `ttl_repay`（客户端改写）；
/// 3. provider 报出的 creation 中仍未被上面覆盖的部分 → `ttl_repay`（确凿的缓存写入）；
/// 4. 没报 creation、也没有登记事件，但**先前命中过而本轮 cached 归零** → 按冻结前缀长度
///    推断为前缀重建（TTL 过期 / provider 驱逐）→ `ttl_repay`，basis 标 `inferred_rebuild`；
/// 5. 其余 → `new_content`，basis 标 `assumed_new`（冷启动首建也落在这里，本来就要付）。
#[must_use]
pub fn split_miss(miss: u64, usage: CallUsage, evidence: PrefixEvidence) -> CallSplit {
    let mut out = CallSplit {
        miss_tokens: miss,
        ..Default::default()
    };
    if miss == 0 {
        return out;
    }

    // 1) 压缩重付（登记事件优先）
    let comp = evidence.compaction_repay.min(miss);
    out.compaction_repay = comp;
    out.basis_event += comp;
    let mut rest = miss - comp;

    // 2) 客户端改写重付（登记事件）
    let rewrite = evidence.rewrite_repay.min(rest);
    out.ttl_repay += rewrite;
    out.basis_event += rewrite;
    rest -= rewrite;

    // 3) provider 报出的写入量，扣掉已被登记事件覆盖的部分
    let claimed_by_events = comp + rewrite;
    let creation_left = usage
        .creation_tokens
        .saturating_sub(claimed_by_events)
        .min(rest);
    if creation_left > 0 {
        out.ttl_repay += creation_left;
        out.basis_provider += creation_left;
        rest -= creation_left;
    }

    // 4) 无 creation 上报时，用「先前命中过、本轮归零」推断前缀重建
    if rest > 0 && usage.cached_tokens == 0 && evidence.had_previous_hit {
        let inferred = evidence.frozen_prefix_tokens.min(rest);
        if inferred > 0 {
            out.ttl_repay += inferred;
            out.basis_inferred += inferred;
            rest -= inferred;
        }
    }

    // 5) 剩下的都是合法新增（含冷启动首建）
    out.new_content = rest;
    out.basis_assumed += rest;
    out
}

/// 净节省（读节省 − 写溢价）。倍率未知 → `None` + 原因，绝不按 1.0 假装免费。
#[derive(Debug, Clone, PartialEq)]
pub struct NetSaving {
    pub tokens: Option<f64>,
    pub reason: Option<String>,
}

impl NetSaving {
    #[must_use]
    pub fn compute(
        cached_tokens: u64,
        creation_tokens: u64,
        read_multiplier: Option<f64>,
        write_multiplier: Option<f64>,
    ) -> Self {
        let Some(read) = read_multiplier else {
            return Self {
                tokens: None,
                reason: Some(
                    "读倍率未声明（能力表该行没有价格数据），宁可不报也不按 1.0 假装免费"
                        .to_string(),
                ),
            };
        };
        let write = write_multiplier.unwrap_or(1.0);
        if !read.is_finite() || !write.is_finite() {
            return Self {
                tokens: None,
                reason: Some("倍率读数非有限值，未计算".to_string()),
            };
        }
        let value = cached_tokens as f64 * (1.0 - read) - creation_tokens as f64 * (write - 1.0);
        if !value.is_finite() {
            return Self {
                tokens: None,
                reason: Some("净节省溢出，未计算".to_string()),
            };
        }
        Self {
            tokens: Some(value),
            reason: None,
        }
    }
}

/// 对账快照（`cache.status` 的 `reconcile` / `health` / `anomalies[]` / `net_saving` 数据源）。
#[derive(Debug, Clone, PartialEq)]
pub struct ReconcileSnapshot {
    pub calls: u64,
    pub total_input_tokens: u64,
    pub cached_tokens: u64,
    pub creation_tokens: u64,
    pub creation_reported: bool,
    pub miss_tokens: u64,
    pub new_content_tokens: u64,
    pub compaction_repay_tokens: u64,
    pub ttl_repay_tokens: u64,
    pub basis: BTreeMap<String, u64>,
    pub residual: i64,
    pub coverage_pct: Option<f64>,
    pub attribution_ratio: Option<f64>,
    pub health: HealthBand,
    pub bands: HealthBands,
    pub anomalies: Vec<Anomaly>,
    pub collapse: Option<String>,
    pub net: NetSaving,
}

impl ReconcileSnapshot {
    /// 恒等式是否平。非 0 时 UI 必须显示「对账不平」，不得隐藏。
    #[must_use]
    pub fn balanced(&self) -> bool {
        self.residual == 0
    }

    #[must_use]
    pub fn to_json(&self) -> Value {
        serde_json::json!({
            "identity": "Σinput = Σcached + Σnew_content + Σcompaction_repay + Σttl_repay",
            "residual": self.residual,
            "residual_ok": self.balanced(),
            "calls": self.calls,
            "total_input_tokens": self.total_input_tokens,
            "cached_tokens": self.cached_tokens,
            "creation_tokens": self.creation_tokens,
            "creation_reported": self.creation_reported,
            "miss_tokens": self.miss_tokens,
            "new_content_tokens": self.new_content_tokens,
            "compaction_repay_tokens": self.compaction_repay_tokens,
            "ttl_repay_tokens": self.ttl_repay_tokens,
            "attribution": {
                "ratio": self.attribution_ratio,
                "basis": self.basis,
            },
            "nosample": self.calls == 0 || self.total_input_tokens == 0,
            "net_saving": {
                "tokens": self.net.tokens,
                "reason": self.net.reason,
            },
            "health": {
                "band": self.health.as_str(),
                "coverage_pct": self.coverage_pct,
                "healthy_pct": self.bands.healthy_pct,
                "watch_pct": self.bands.watch_pct,
                "anomaly_miss_tokens": self.bands.anomaly_miss_tokens,
                "anomaly_coverage_pct": self.bands.anomaly_coverage_pct,
                "source": self.bands.source,
            },
            "anomalies": self.anomalies.iter().map(|a| serde_json::json!({
                "kind": a.kind,
                "detail": a.detail,
                "tokens": a.tokens,
            })).collect::<Vec<_>>(),
            "collapse": self.collapse,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn usage(total: u64, cached: u64, creation: u64, reported: bool) -> CallUsage {
        CallUsage {
            total_input_tokens: total,
            cached_tokens: cached,
            creation_tokens: creation,
            creation_reported: reported,
        }
    }

    #[test]
    fn identity_holds_call_by_call_and_in_total() {
        let mut ledger = ReconcileLedger::default();
        let s1 = ledger.record(usage(10_000, 6_000, 0, false), PrefixEvidence::default());
        assert_eq!(s1.miss_tokens, 4_000);
        assert_eq!(s1.new_content + s1.compaction_repay + s1.ttl_repay, 4_000);
        let s2 = ledger.record(
            usage(20_000, 18_000, 2_000, true),
            PrefixEvidence {
                compaction_repay: 0,
                ..Default::default()
            },
        );
        assert_eq!(s2.compaction_repay + s2.ttl_repay + s2.new_content, 2_000);
        assert_eq!(ledger.residual(), 0, "残差必须为 0：{ledger:?}");
        assert_eq!(ledger.miss_tokens(), 6_000);
    }

    #[test]
    fn registered_compaction_event_is_attributed_first() {
        let mut ledger = ReconcileLedger::default();
        let s = ledger.record(
            usage(100_000, 60_000, 0, false),
            PrefixEvidence {
                compaction_repay: 20_000,
                rewrite_repay: 5_000,
                frozen_prefix_tokens: 20_000,
                had_previous_hit: true,
            },
        );
        assert_eq!(s.compaction_repay, 20_000);
        assert_eq!(s.ttl_repay, 5_000);
        assert_eq!(s.new_content, 15_000);
        assert_eq!(s.basis_event, 25_000);
        assert_eq!(ledger.residual(), 0);
        assert!(
            ledger.attribution_ratio().unwrap() > 0.6,
            "登记事件应算已归因"
        );
    }

    #[test]
    fn provider_creation_is_counted_exactly_once() {
        // 同笔写入既有 creation 又有登记事件时，不得重复计数。
        let mut ledger = ReconcileLedger::default();
        let s = ledger.record(
            usage(10_000, 8_000, 2_000, true),
            PrefixEvidence {
                compaction_repay: 2_000,
                ..Default::default()
            },
        );
        assert_eq!(s.compaction_repay, 2_000);
        assert_eq!(s.ttl_repay, 0, "写入量已被压缩事件认领，不能再进 ttl 桶");
        assert_eq!(s.new_content, 0);
        assert_eq!(s.basis_event, 2_000);
        assert_eq!(s.basis_provider, 0);
        assert_eq!(ledger.residual(), 0);
    }

    #[test]
    fn repay_evidence_can_never_exceed_the_miss() {
        let mut ledger = ReconcileLedger::default();
        // 一次压缩对应多轮请求时，登记的预告量会大于本轮未命中。
        let s = ledger.record(
            usage(10_000, 9_000, 0, false),
            PrefixEvidence {
                compaction_repay: 50_000,
                rewrite_repay: 50_000,
                ..Default::default()
            },
        );
        assert_eq!(s.compaction_repay + s.ttl_repay + s.new_content, 1_000);
        assert_eq!(s.new_content, 0, "未命中被事件认领完，不得再出现负数或重复");
        assert_eq!(ledger.residual(), 0);
    }

    #[test]
    fn no_evidence_is_labeled_as_assumption_not_legitimate_new_content() {
        let mut ledger = ReconcileLedger::default();
        let s = ledger.record(usage(10_000, 6_000, 0, false), PrefixEvidence::default());
        assert_eq!(s.new_content, 4_000);
        assert_eq!(
            s.basis_assumed, 4_000,
            "无证据部分必须标成假定，而不是伪装成合法新增"
        );
        assert_eq!(ledger.attribution_ratio(), Some(0.0));
        let snap = ledger.snapshot(
            HealthBands::default(),
            NetSaving::compute(6_000, 0, None, None),
        );
        assert!(snap
            .anomalies
            .iter()
            .any(|a| a.kind == "unattributed_heavy"));
    }

    #[test]
    fn hit_to_zero_without_creation_is_inferred_as_rebuild() {
        // DeepSeek 不报 creation：前缀未变而命中归零 → 推断 TTL/驱逐重付，并如实标 basis。
        let mut ledger = ReconcileLedger::default();
        let evidence = PrefixEvidence {
            frozen_prefix_tokens: 8_000,
            had_previous_hit: true,
            ..Default::default()
        };
        let s = ledger.record(usage(12_000, 0, 0, false), evidence);
        assert_eq!(s.ttl_repay, 8_000, "冻结前缀那 8_000 是重付，不是新增");
        assert_eq!(s.new_content, 4_000);
        assert_eq!(s.basis_inferred, 8_000);
        assert_eq!(ledger.residual(), 0);
    }

    #[test]
    fn cold_start_is_new_content_not_repay() {
        let mut ledger = ReconcileLedger::default();
        let s = ledger.record(
            usage(12_000, 0, 0, false),
            PrefixEvidence {
                frozen_prefix_tokens: 8_000,
                had_previous_hit: false,
                ..Default::default()
            },
        );
        assert_eq!(s.ttl_repay, 0, "此前没命中过，就没有「重付」可算");
        assert_eq!(s.new_content, 12_000);
    }

    #[test]
    fn no_sample_is_not_zero_percent() {
        let ledger = ReconcileLedger::default();
        let snap = ledger.snapshot(HealthBands::default(), NetSaving::compute(0, 0, None, None));
        assert_eq!(snap.coverage_pct, None, "无流量不得报成 0%");
        assert_eq!(snap.health, HealthBand::NoSample);
        assert_eq!(snap.residual, 0);
        let view = snap.to_json();
        assert_eq!(view["nosample"], Value::Bool(true));
        assert_eq!(view["health"]["band"], "no_sample");
    }

    #[test]
    fn cached_exceeding_input_is_flagged_not_bluffed() {
        let mut ledger = ReconcileLedger::default();
        // 归一函数漏加 read+creation 时会出现 cached > input（Anthropic 口径错误的典型形态）。
        ledger.record(usage(100, 900, 0, true), PrefixEvidence::default());
        assert_eq!(ledger.clamped_calls, 1);
        assert_eq!(
            ledger.cached_tokens, 100,
            "越界读数必须夹住，否则 coverage 被 clamp 成 100%"
        );
        let snap = ledger.snapshot(
            HealthBands::default(),
            NetSaving::compute(100, 0, None, None),
        );
        assert!(snap
            .anomalies
            .iter()
            .any(|a| a.kind == "cached_exceeds_input"));
        assert_eq!(snap.residual, 0);
    }

    #[test]
    fn net_saving_refuses_missing_multipliers() {
        let none = NetSaving::compute(10_000, 1_000, None, None);
        assert_eq!(none.tokens, None);
        assert!(none.reason.is_some());
        // 读 10_000（0.1×）省 9_000，写 1_000（1.25×）多付 250 → 净 8_750
        let known = NetSaving::compute(10_000, 1_000, Some(0.1), Some(1.25));
        assert!((known.tokens.unwrap() - 8_750.0).abs() < 1e-6);
        // 只给读倍率（GPT 系「写免费」）→ 写按 1.0，不扣溢价
        let write_free = NetSaving::compute(10_000, 1_000, Some(0.5), None);
        assert!((write_free.tokens.unwrap() - 5_000.0).abs() < 1e-6);
    }

    #[test]
    fn health_bands_are_three_way_and_bad_override_is_visible() {
        let bands = HealthBands::default();
        assert_eq!(bands.classify(Some(95.0)), HealthBand::Healthy);
        assert_eq!(bands.classify(Some(80.0)), HealthBand::Watch);
        assert_eq!(bands.classify(Some(30.0)), HealthBand::Investigate);
        assert_eq!(bands.classify(None), HealthBand::NoSample);

        let broken = HealthBands::default().with_coverage_bands(10.0, 90.0);
        assert_eq!(broken.healthy_pct, 90.0, "递增关系不成立时不得生效");
        assert!(broken.source.contains("经验起点"));

        let good = HealthBands::default().with_coverage_bands(88.0, 60.0);
        assert_eq!(good.healthy_pct, 88.0);
        assert!(good.source.contains("运营覆盖"));
    }

    #[test]
    fn view_carries_the_whole_contract() {
        let mut ledger = ReconcileLedger::default();
        // 夹具口径对齐设计 §⑤.3：miss_heavy 异常线 = 累计未命中 ≥5000 token
        // （`HealthBands::default().anomaly_miss_tokens`，实现与设计一致）。
        // 原夹具 10_000−6_000=4_000 未过线，断言 miss_heavy 与设计矛盾，故只调
        // 流量数据（cached=4_500 → miss=5_500 ≥ 5_000），断言本身原样保留。
        ledger.record(
            usage(10_000, 4_500, 0, false),
            PrefixEvidence {
                compaction_repay: 2_000,
                ..Default::default()
            },
        );
        ledger.collapse = Some("网关重启：服务端 KV 丢失（预期）".to_string());
        let snap = ledger.snapshot(
            HealthBands::default(),
            NetSaving::compute(4_500, 0, Some(0.1), Some(1.25)),
        );
        let view = snap.to_json();
        for field in [
            "identity",
            "residual",
            "residual_ok",
            "miss_tokens",
            "new_content_tokens",
            "compaction_repay_tokens",
            "ttl_repay_tokens",
            "attribution",
            "net_saving",
            "health",
            "anomalies",
            "nosample",
            "collapse",
        ] {
            assert!(view.get(field).is_some(), "缺字段 {field}");
        }
        assert_eq!(view["residual_ok"], Value::Bool(true));
        assert!(snap.balanced());
        assert!(snap.anomalies.iter().any(|a| a.kind == "collapse"));
        assert!(snap.anomalies.iter().any(|a| a.kind == "miss_heavy"));
    }

    #[test]
    fn buckets_are_reported_even_when_zero() {
        // 稳态全命中时，三个桶都要在（0 本身是「没有重付」的证据，不隐藏）。
        let mut ledger = ReconcileLedger::default();
        ledger.record(usage(10_000, 10_000, 0, true), PrefixEvidence::default());
        let view = ledger
            .snapshot(
                HealthBands::default(),
                NetSaving::compute(10_000, 0, Some(0.1), None),
            )
            .to_json();
        assert_eq!(view["new_content_tokens"], Value::from(0u64));
        assert_eq!(view["compaction_repay_tokens"], Value::from(0u64));
        assert_eq!(view["ttl_repay_tokens"], Value::from(0u64));
        assert_eq!(view["miss_tokens"], Value::from(0u64));
    }
}
