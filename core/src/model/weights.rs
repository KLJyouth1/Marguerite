//! 按场景的打分权重配置（设计册 §④.2 权重纪律 + §⑧「权重全硬编码」的收口）。
//!
//! # 现状与要修的点
//!
//! audit-core-context-cache.md 域⑧ 的判定是「半有」：权重在各检索/路由/能力选择点
//! **真实存在且可解释，但全部写死在 Rust 源码里，`persistence/config.rs` 实测 0 个
//! weight 字段**；唯一真正落地的可配置检索权重在 Python 侧车（`weights.json`）。
//! 本模块把「配置面」补到 Rust 侧，并且：
//!
//! 1. **默认值 = 现行为**：不配置时逐字节等价于改造前的常量，不改变任何选择结果；
//! 2. **配置缺失如实回退并可见**：每个读数都带 [`WeightSource`] 与回落原因，
//!   面板能区分「这是你配的」和「这是默认的/这是回退的」；
//! 3. **不重犯魔数错误**：`memory/tiered.rs:7-13` 有一次「三个系数从未被测量、是魔数」
//!   的成文推翻记录，所以这里的默认值一律标注**出处**（设计册表格 / 侧车对齐值），
//!   并在 `provenance` 字段里原样带出去。
//!
//! # 配置通道（两条，优先级：环境 > 配置文件）
//!
//! ```yaml
//! # config.yaml（新增顶层段，经 Config::extra 兜底读回，不改 persistence/config.rs）
//! weights:
//!   retrieval:
//!     session:  { relevance: 0.30, recency: 0.40, importance: 0.30 }
//!     fact:     { relevance: 0.40, recency: 0.10, importance: 0.50 }
//!   omni:
//!     default:  { capability: 0.5, cost: 0.3, latency: 0.2 }
//!     code:     { capability: 0.6, cost: 0.2, latency: 0.2 }
//! ```
//!
//! ```text
//! MARGUERITE_WEIGHTS_JSON='{"retrieval":{"fact":{"recency":0.2}},"omni":{"code":{"cost":0.5}}}'
//! ```
//!
//! # 边界（诚实）
//!
//! - 本模块只做**解析、归一与来源标注**，不改变任何调用点的打分公式；
//!   `OmniWeights` 的执行点在 [`crate::model::omni`]（已提供 `for_scenario` 构造点），
//!   检索三因子的**消费点**在 `core/src/memory/**`（#27 另一轨的文件面），
//!   本轨不改动那边，因此不宣称已接进召回排序。
//! - 权重之和被归一到 1；全零/NaN/负值一律拒绝并回退默认（坏值静默生效比报错更难排查）。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::model::omni::{OmniWeights, OmniWeightsSource};

/// 权重读数来源。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum WeightSource {
    /// 未配置，按代码里的默认值（= 现行为）。缺省态就是它，故 `#[default]`。
    #[default]
    Default,
    /// 来自 config.yaml 的 `weights` 段。
    Config,
    /// 来自环境变量 `MARGUERITE_WEIGHTS_JSON`。
    Env,
    /// 配置存在但该项坏值/缺字段，回落到默认。
    Fallback,
}

impl WeightSource {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Config => "config",
            Self::Env => "env",
            Self::Fallback => "fallback",
        }
    }
}

/// 带来源的读数。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Resolved<T> {
    pub value: T,
    pub source: WeightSource,
    /// 回落 / 告警原因（空 = 无）。
    pub reason: String,
    /// 数值出处（一句话，避免「0.62 是谁定的」无处可查）。
    pub provenance: &'static str,
}

/// 检索三因子权重（§④.2 的 `w_r·relevance + w_n·recency + w_i·importance`）。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RetrievalWeights {
    pub relevance: f64,
    pub recency: f64,
    pub importance: f64,
}

impl RetrievalWeights {
    /// 按寿命/类型档的起点值（设计册 §④.2 表格，来自调研A R2 与多源一致结论）。
    #[must_use]
    pub fn start_for(kind: &str) -> Self {
        match kind.trim().to_ascii_lowercase().as_str() {
            "session" => Self {
                relevance: 0.30,
                recency: 0.40,
                importance: 0.30,
            },
            // fact / profile / reflection / lesson：「事实不因旧而消失」。
            "profile" | "reflection" | "lesson" => Self {
                relevance: 0.40,
                recency: 0.10,
                importance: 0.50,
            },
            _ => Self {
                relevance: 0.40,
                recency: 0.10,
                importance: 0.50,
            },
        }
    }

    #[must_use]
    pub fn sum(self) -> f64 {
        self.relevance + self.recency + self.importance
    }

    /// 归一到 1；和为 0 或含 NaN 时返回 `None`（坏值不静默生效）。
    #[must_use]
    pub fn normalized(self) -> Option<Self> {
        let values = [self.relevance, self.recency, self.importance];
        if values.iter().any(|v| !v.is_finite() || *v < 0.0) {
            return None;
        }
        let sum = values.iter().sum::<f64>();
        if sum <= 0.0 || !sum.is_finite() {
            return None;
        }
        Some(Self {
            relevance: values[0] / sum,
            recency: values[1] / sum,
            importance: values[2] / sum,
        })
    }
}

/// Omni 路由权重档。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct OmniScenarioWeights {
    pub capability: f64,
    pub cost: f64,
    pub latency: f64,
}

impl Default for OmniScenarioWeights {
    /// 与 [`OmniWeights::default`] 一致（0.5 / 0.3 / 0.2）——不配置就不变行为。
    fn default() -> Self {
        Self {
            capability: 0.5,
            cost: 0.3,
            latency: 0.2,
        }
    }
}

impl OmniScenarioWeights {
    #[must_use]
    pub fn to_omni(self, source: WeightSource, reason: String) -> Resolved<OmniWeights> {
        let built = OmniWeights::new(self.capability, self.cost, self.latency);
        match built {
            Ok(weights) => Resolved {
                value: weights,
                source,
                reason,
                provenance: "model/omni.rs 默认 0.5/0.3/0.2（能力·成本·延迟）",
            },
            Err(_) => Resolved {
                value: OmniWeights::default(),
                source: WeightSource::Fallback,
                reason: if reason.is_empty() {
                    "权重值非法（负数/NaN/全零），回落默认 0.5/0.3/0.2".to_string()
                } else {
                    format!("{reason}；权重值非法，回落默认 0.5/0.3/0.2")
                },
                provenance: "model/omni.rs 默认 0.5/0.3/0.2（能力·成本·延迟）",
            },
        }
    }
}

/// 环境变量通道（唯一读取点）。
pub const ENV_WEIGHTS: &str = "MARGUERITE_WEIGHTS_JSON";
/// 配置段名（`weights`，经 `Config::extra` 兜底读回）。
pub const CONFIG_SECTION: &str = "weights";

/// 两条通道合并后的权重配置树。
#[derive(Debug, Clone, Default)]
pub struct WeightConfig {
    /// `retrieval.<kind>` 覆盖。
    pub retrieval: BTreeMap<String, Value>,
    /// `omni.<scenario>` 覆盖。
    pub omni: BTreeMap<String, Value>,
    pub source: WeightSource,
    pub reason: String,
}

fn absorb(tree: &Value, out: &mut WeightConfig, source: WeightSource) {
    let Some(root) = tree.as_object() else { return };
    if let Some(retrieval) = root.get("retrieval").and_then(Value::as_object) {
        for (kind, value) in retrieval {
            out.retrieval
                .insert(kind.to_ascii_lowercase(), value.clone());
            out.source = source;
        }
    }
    if let Some(omni) = root.get("omni").and_then(Value::as_object) {
        for (scenario, value) in omni {
            out.omni
                .insert(scenario.to_ascii_lowercase(), value.clone());
            out.source = source;
        }
    }
}

impl WeightConfig {
    /// 从一段 JSON 文本解析（环境通道与测试共用）。
    #[must_use]
    pub fn from_json_text(raw: Option<&str>) -> Self {
        let mut out = Self::default();
        let Some(raw) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
            return out;
        };
        match serde_json::from_str::<Value>(raw) {
            Ok(tree) => {
                absorb(&tree, &mut out, WeightSource::Env);
            }
            Err(error) => {
                out.source = WeightSource::Fallback;
                out.reason = format!("{ENV_WEIGHTS} 解析失败：{error}（全部按默认值）");
            }
        }
        out
    }

    /// 从 `config.yaml` 的 `weights` 段解析。
    #[must_use]
    pub fn from_config() -> Self {
        let mut out = Self::default();
        match crate::persistence::config::Config::load() {
            Ok(config) => {
                let Some(section) = config.extra.get(CONFIG_SECTION) else {
                    return out;
                };
                match serde_json::to_value(section) {
                    Ok(tree) => absorb(&tree, &mut out, WeightSource::Config),
                    Err(error) => {
                        out.source = WeightSource::Fallback;
                        out.reason = format!("config.weights 转换失败：{error}（按默认值）");
                    }
                }
            }
            Err(error) => {
                out.source = WeightSource::Fallback;
                out.reason = format!("配置读取失败：{error}（按默认值）");
            }
        }
        out
    }

    /// 当前生效配置（环境优先于配置文件）。
    #[must_use]
    pub fn current() -> Self {
        let mut merged = Self::from_config();
        let env = Self::from_json_text(std::env::var(ENV_WEIGHTS).ok().as_deref());
        if !env.retrieval.is_empty() || !env.omni.is_empty() {
            for (k, v) in env.retrieval {
                merged.retrieval.insert(k, v);
            }
            for (k, v) in env.omni {
                merged.omni.insert(k, v);
            }
            merged.source = WeightSource::Env;
            merged.reason = env.reason;
        } else if !env.reason.is_empty() && merged.reason.is_empty() {
            merged.source = WeightSource::Fallback;
            merged.reason = env.reason;
        }
        merged
    }

    /// `retrieval.<kind>` 生效值。
    #[must_use]
    pub fn retrieval_for(&self, kind: &str) -> Resolved<RetrievalWeights> {
        let base = RetrievalWeights::start_for(kind);
        let provenance = "设计册 §④.2 起点值（调研A R2；未经中文标注集回归，不得据以调参）";
        let Some(raw) = self.retrieval.get(&kind.to_ascii_lowercase()) else {
            return Resolved {
                value: base,
                source: self.source_of_retrieval_reads(),
                reason: self.reason.clone(),
                provenance,
            };
        };
        let mut merged = base;
        let mut notes: Vec<String> = Vec::new();
        for field in ["relevance", "recency", "importance"] {
            let Some(value) = raw.get(field) else {
                continue;
            };
            match value.as_f64() {
                Some(v) if v.is_finite() && v >= 0.0 => match field {
                    "relevance" => merged.relevance = v,
                    "recency" => merged.recency = v,
                    _ => merged.importance = v,
                },
                Some(v) => notes.push(format!(
                    "retrieval.{kind}.{field}={v} 非法（负数/NaN），按默认"
                )),
                None => notes.push(format!(
                    "retrieval.{kind}.{field} 不是数值（{value}），按默认"
                )),
            }
        }
        match merged.normalized() {
            Some(value) => Resolved {
                value,
                source: if notes.is_empty() {
                    self.source_of_retrieval_reads()
                } else {
                    WeightSource::Fallback
                },
                reason: if notes.is_empty() {
                    self.reason.clone()
                } else {
                    [self.reason.as_str(), notes.join("；").as_str()]
                        .join("；")
                        .trim_start_matches('；')
                        .to_string()
                },
                provenance,
            },
            None => Resolved {
                value: base,
                source: WeightSource::Fallback,
                reason: format!(
                    "retrieval.{kind} 三个因子全零或非法，无法归一，整条按默认（{provenance}）"
                ),
                provenance,
            },
        }
    }

    /// `omni.<scenario>` 生效值。
    ///
    /// 场景键缺失时回落到 `omni.default`（若配了），最后才是代码默认 0.5/0.3/0.2。
    #[must_use]
    pub fn omni_for(&self, scenario: &str) -> Resolved<OmniWeights> {
        let key = scenario.to_ascii_lowercase();
        let base = OmniScenarioWeights::default();
        let matched = self
            .omni
            .get(&key)
            .map(|raw| (raw.clone(), key.clone()))
            .or_else(|| {
                self.omni
                    .get("default")
                    .map(|raw| (raw.clone(), "default".to_string()))
            });
        let Some((raw, matched_key)) = matched else {
            return base.to_omni(
                self.source_of_omni_reads(),
                if self.reason.is_empty() {
                    format!("omni.{key} 未配置，按默认 0.5/0.3/0.2")
                } else {
                    self.reason.clone()
                },
            );
        };
        let mut merged = OmniScenarioWeights::default();
        let mut notes: Vec<String> = Vec::new();
        for field in ["capability", "cost", "latency"] {
            let Some(value) = raw.get(field) else {
                continue;
            };
            match value.as_f64() {
                Some(v) if v.is_finite() && v >= 0.0 => match field {
                    "capability" => merged.capability = v,
                    "cost" => merged.cost = v,
                    _ => merged.latency = v,
                },
                Some(v) => notes.push(format!(
                    "omni.{matched_key}.{field}={v} 非法（负数/NaN），按默认"
                )),
                None => notes.push(format!(
                    "omni.{matched_key}.{field} 不是数值（{value}），按默认"
                )),
            }
        }
        let mut resolved = merged.to_omni(self.source_of_omni_reads(), notes.join("；"));
        if matched_key != key {
            resolved.reason = if resolved.reason.is_empty() {
                format!("omni.{key} 未配置，取 omni.{matched_key} 档")
            } else {
                format!(
                    "omni.{key} 未配置，取 omni.{matched_key} 档；{}",
                    resolved.reason
                )
            };
        }
        resolved
    }

    /// 某场景是否真的被配置覆盖过（`report` 用它区分「你配的」与「回落的」）。
    #[must_use]
    pub fn omni_configured(&self, scenario: &str) -> bool {
        let key = scenario.to_ascii_lowercase();
        self.omni.contains_key(&key) || self.omni.contains_key("default")
    }

    /// 检索域读数的来源归属：**按域独立判定**。只配了 omni 时，未配置的
    /// retrieval 读数必须报 default（设计 §⑧ 起点值）而不是 env —— 把「没配」
    /// 说成「配过」会污染面板归因，属于不诚实回退。
    fn source_of_retrieval_reads(&self) -> WeightSource {
        if self.retrieval.is_empty() {
            WeightSource::Default
        } else {
            self.source
        }
    }

    /// omni 域同理：只配了 retrieval 时，omni 档必须报 default。
    fn source_of_omni_reads(&self) -> WeightSource {
        if self.omni.is_empty() {
            WeightSource::Default
        } else {
            self.source
        }
    }

    /// 全部生效读数（观测面；ADR 候选 4 的「只读常量表 + 可观测」形态）。
    #[must_use]
    pub fn report(&self) -> Value {
        let kinds = ["session", "fact", "profile"];
        let scenarios = ["default", "code", "reasoning", "tool", "long", "chat"];
        serde_json::json!({
            "retrieval": kinds.iter().map(|kind| {
                let r = self.retrieval_for(kind);
                (kind.to_string(), serde_json::json!({
                    "relevance": r.value.relevance,
                    "recency": r.value.recency,
                    "importance": r.value.importance,
                    "sum": r.value.sum(),
                    "source": r.source.as_str(),
                    "configured": self.retrieval.contains_key(*kind),
                    "reason": r.reason,
                    "provenance": r.provenance,
                }))
            }).collect::<serde_json::Map<String, Value>>(),
            "omni": scenarios.iter().map(|scenario| {
                let r = self.omni_for(scenario);
                (scenario.to_string(), serde_json::json!({
                    "capability": r.value.capability,
                    "cost": r.value.cost,
                    "latency": r.value.latency,
                    "source": r.source.as_str(),
                    "weights_source": match r.value.source {
                        OmniWeightsSource::Default => "default",
                        OmniWeightsSource::User => "user",
                    },
                    "configured": self.omni_configured(scenario),
                    "reason": r.reason,
                    "provenance": r.provenance,
                }))
            }).collect::<serde_json::Map<String, Value>>(),
            "channels": {
                "env": ENV_WEIGHTS,
                "config": CONFIG_SECTION,
                "env_present": std::env::var(ENV_WEIGHTS).is_ok_and(|v| !v.trim().is_empty()),
            },
        })
    }
}

/// 场景名 → 权重档（`TaskKind` 与检索意图共用一个键空间）。
#[must_use]
pub fn scenario_for_task(kind: crate::model::thinking::TaskKind) -> &'static str {
    match kind {
        crate::model::thinking::TaskKind::Chat => "chat",
        crate::model::thinking::TaskKind::Code => "code",
        crate::model::thinking::TaskKind::Reasoning => "reasoning",
        crate::model::thinking::TaskKind::Tool => "tool",
        crate::model::thinking::TaskKind::Long => "long",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_equal_current_hardcoded_behavior() {
        let config = WeightConfig::default();
        let omni = config.omni_for("default");
        assert_eq!(
            (omni.value.capability, omni.value.cost, omni.value.latency),
            (0.5, 0.3, 0.2)
        );
        assert_eq!(
            omni.source,
            WeightSource::Default,
            "没配置就必须报 default，不是 config"
        );

        let retrieval = config.retrieval_for("session");
        assert_eq!(
            (
                retrieval.value.relevance,
                retrieval.value.recency,
                retrieval.value.importance
            ),
            (0.30, 0.40, 0.30),
            "起点值必须与设计册 §④.2 表格逐一对齐"
        );
        assert_eq!(retrieval.source, WeightSource::Default);
        assert!(!retrieval.provenance.is_empty(), "默认值也必须带出处");
    }

    #[test]
    fn fact_and_session_kinds_differ_as_designed() {
        let config = WeightConfig::default();
        let fact = config.retrieval_for("fact").value;
        let session = config.retrieval_for("session").value;
        assert!(
            fact.importance > session.importance,
            "事实不因旧而消失：importance 权重更高"
        );
        assert!(session.recency > fact.recency, "会话碎片按时间衰减更快");
    }

    #[test]
    fn env_overrides_are_normalized_and_marked() {
        let config = WeightConfig::from_json_text(Some(
            r#"{"retrieval":{"session":{"relevance":3,"recency":1,"importance":0}},"omni":{"code":{"capability":2,"cost":1,"latency":1}}}"#,
        ));
        let session = config.retrieval_for("session");
        assert_eq!(session.source, WeightSource::Env);
        assert!(
            (session.value.sum() - 1.0).abs() < 1e-9,
            "必须归一：{:?}",
            session.value
        );
        assert!((session.value.relevance - 0.75).abs() < 1e-9);

        let code = config.omni_for("code");
        assert_eq!(code.source, WeightSource::Env);
        assert_eq!(
            code.value.source,
            OmniWeightsSource::User,
            "用户权重必须标 User"
        );
        assert!((code.value.capability - 0.5).abs() < 1e-9);
    }

    #[test]
    fn bad_values_fall_back_per_field_and_say_why() {
        let config = WeightConfig::from_json_text(Some(
            r#"{"retrieval":{"session":{"relevance":-1,"recency":"x"}},"omni":{"tool":{"capability":null}}}"#,
        ));
        let session = config.retrieval_for("session");
        assert!(
            session.reason.contains("非法") || session.reason.contains("不是数值"),
            "{:?}",
            session.reason
        );
        assert!(
            (session.value.relevance - 0.30).abs() < 1e-9,
            "坏字段必须逐条回落默认"
        );

        let tool = config.omni_for("tool");
        assert_eq!(
            (tool.value.capability, tool.value.cost, tool.value.latency),
            (0.5, 0.3, 0.2)
        );
    }

    #[test]
    fn all_zero_weights_are_rejected_not_normalized_into_nan() {
        let config = WeightConfig::from_json_text(Some(
            r#"{"retrieval":{"session":{"relevance":0,"recency":0,"importance":0}}}"#,
        ));
        let session = config.retrieval_for("session");
        assert_eq!(session.source, WeightSource::Fallback);
        assert!(session.reason.contains("全零"), "{:?}", session.reason);
        assert!(session.value.relevance.is_finite());
        assert!((session.value.sum() - 1.0).abs() < 1e-9);
    }

    #[test]
    fn malformed_env_json_falls_back_with_reason() {
        let config = WeightConfig::from_json_text(Some("{oops"));
        assert_eq!(config.source, WeightSource::Fallback);
        assert!(config.reason.contains("解析失败"));
        let omni = config.omni_for("code");
        assert_eq!(
            (omni.value.capability, omni.value.cost, omni.value.latency),
            (0.5, 0.3, 0.2)
        );
    }

    #[test]
    fn unconfigured_scenario_still_reports_why() {
        let config = WeightConfig::default();
        let r = config.omni_for("code");
        assert_eq!(r.source, WeightSource::Default);
        assert!(
            r.reason.contains("未配置"),
            "配置缺失必须可见：{:?}",
            r.reason
        );
    }

    #[test]
    fn report_is_self_describing() {
        let config = WeightConfig::from_json_text(Some(
            r#"{"omni":{"code":{"capability":1,"cost":0,"latency":0}}}"#,
        ));
        let view = config.report();
        assert_eq!(view["omni"]["code"]["source"], "env");
        assert_eq!(view["omni"]["code"]["configured"], Value::Bool(true));
        assert_eq!(view["omni"]["chat"]["configured"], Value::Bool(false));
        assert_eq!(view["retrieval"]["session"]["source"], "default");
        assert!(view["retrieval"]["session"]["provenance"]
            .as_str()
            .unwrap()
            .contains("设计册"));
        assert_eq!(view["channels"]["env"], ENV_WEIGHTS);
    }

    #[test]
    fn scenario_key_matches_task_kind() {
        use crate::model::thinking::TaskKind;
        assert_eq!(scenario_for_task(TaskKind::Chat), "chat");
        assert_eq!(scenario_for_task(TaskKind::Reasoning), "reasoning");
        assert_eq!(scenario_for_task(TaskKind::Long), "long");
    }

    #[test]
    fn scorer_takes_scenario_weights_without_touching_process_env() {
        let config = WeightConfig::from_json_text(Some(
            r#"{"omni":{"code":{"capability":0,"cost":1,"latency":0}}}"#,
        ));
        let (scorer, resolved) =
            crate::model::omni::OmniScorer::with_scenario_report(&config, "code");
        assert!(
            scorer.weights().cost > 0.9,
            "场景权重必须真的进到打分器：{:?}",
            scorer.weights()
        );
        assert_eq!(resolved.source, WeightSource::Env);
        assert_eq!(scorer.weights().source, OmniWeightsSource::User);
        // 未配置的场景必须回到默认值，并且把「未配置」写在 reason 里。
        let (fallback, _) =
            crate::model::omni::OmniScorer::with_scenario_report(&WeightConfig::default(), "chat");
        assert_eq!(
            (
                fallback.weights().capability,
                fallback.weights().cost,
                fallback.weights().latency
            ),
            (0.5, 0.3, 0.2)
        );
    }
}
