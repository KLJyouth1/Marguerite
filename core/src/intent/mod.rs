//! 意图系统模块
//!
//! 提供本地意图分类、意图路由和规则引擎三大核心功能：
//!
//! - `classifier`：基于规则 + 关键词匹配的轻量意图分类器，实现高频意图的即时识别
//! - `router`：生产复用 `IntentContext/IntentOutput`；旧 `IntentRouter` 仅在测试中保留
//! - `rules`：用户可自定义的规则引擎，支持 Always / Requested / Manual 三种模式

pub mod classifier;
pub mod need;
pub mod router;
pub mod rules;

pub use classifier::{ClassificationResult, ClassificationRule, Classifier, IntentType};
pub use need::{
    ambiguous_targets, derive_capability_need, explicit_targets, CapabilityNeed,
};
pub use router::{IntentContext, IntentOutput};
#[cfg(test)]
pub use router::{IntentHandler, IntentRouter};
pub use rules::{Rule, RuleAction, RuleCondition, RuleContext, RuleMode, RulesEngine};
