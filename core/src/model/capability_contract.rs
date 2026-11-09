//! 模型能力声明：只消费档案显式声明，不按模型名推断协议能力。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::model::thinking::ThinkingEffort;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ModelCapabilityContract {
    #[serde(default)]
    pub thinking: ThinkingCapability,
    #[serde(default)]
    pub context: ContextCapability,
    #[serde(default)]
    pub cache: CacheCapability,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ThinkingProtocol {
    #[default]
    Disabled,
    ReasoningEffort,
    ResponsesReasoning,
    AnthropicThinking,
    QwenThinking,
    GlmThinking,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ReasoningTokenBilling {
    #[default]
    Unknown,
    IncludedInOutput,
    Separate,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ThinkingEffortMapping {
    #[serde(default)]
    pub effort: Option<String>,
    #[serde(default)]
    pub budget_tokens: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ThinkingCapability {
    #[serde(default)]
    pub protocol: ThinkingProtocol,
    #[serde(default)]
    pub efforts: BTreeMap<String, ThinkingEffortMapping>,
    #[serde(default)]
    pub reasoning_billing: ReasoningTokenBilling,
}

impl ThinkingCapability {
    pub fn mapping(&self, effort: ThinkingEffort) -> Option<&ThinkingEffortMapping> {
        self.efforts.get(effort.as_key())
    }

    pub fn supports(&self, effort: ThinkingEffort) -> bool {
        self.mapping(effort).is_some()
            && (effort == ThinkingEffort::Off || self.protocol != ThinkingProtocol::Disabled)
    }

    pub fn unsupported_reason(&self, effort: ThinkingEffort) -> String {
        if self.protocol == ThinkingProtocol::Disabled {
            "模型未声明思考能力".to_string()
        } else {
            format!("模型未声明 {} 思考档位", effort.as_key())
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThinkingWireOutcome {
    pub supported: bool,
    pub injected: bool,
    pub field: &'static str,
    pub value: Option<String>,
}

impl ThinkingWireOutcome {
    fn unsupported() -> Self {
        Self {
            supported: false,
            injected: false,
            field: "-",
            value: None,
        }
    }

    fn supported(injected: bool, field: &'static str, value: Option<String>) -> Self {
        Self {
            supported: true,
            injected,
            field,
            value,
        }
    }
}

/// 把显式档位映射到 provider 请求体。协议与档位都必须已声明。
pub fn apply_declared_thinking(
    body: &mut serde_json::Value,
    capability: &ModelCapabilityContract,
    effort: ThinkingEffort,
    responses: bool,
    anthropic: bool,
) -> ThinkingWireOutcome {
    let protocol = capability.thinking.protocol;
    let compatible = if responses {
        protocol == ThinkingProtocol::ResponsesReasoning
    } else if anthropic {
        protocol == ThinkingProtocol::AnthropicThinking
    } else {
        protocol != ThinkingProtocol::ResponsesReasoning
            && protocol != ThinkingProtocol::AnthropicThinking
    };
    if !compatible || protocol == ThinkingProtocol::Disabled {
        return ThinkingWireOutcome::unsupported();
    }
    let Some(mapping) = capability.thinking.mapping(effort) else {
        return ThinkingWireOutcome::unsupported();
    };

    if effort == ThinkingEffort::Off {
        return match protocol {
            ThinkingProtocol::ReasoningEffort | ThinkingProtocol::ResponsesReasoning => {
                if let Some(value) = &mapping.effort {
                    let field = if responses {
                        "reasoning.effort"
                    } else {
                        "reasoning_effort"
                    };
                    if responses {
                        body["reasoning"] = serde_json::json!({ "effort": value });
                    } else {
                        body["reasoning_effort"] = serde_json::json!(value);
                    }
                    ThinkingWireOutcome::supported(true, field, Some(value.clone()))
                } else {
                    ThinkingWireOutcome::supported(false, "-", None)
                }
            }
            ThinkingProtocol::AnthropicThinking => {
                if let Some(object) = body.as_object_mut() {
                    object.remove("thinking");
                }
                ThinkingWireOutcome::supported(false, "-", None)
            }
            ThinkingProtocol::QwenThinking => {
                body["enable_thinking"] = serde_json::json!(false);
                if let Some(object) = body.as_object_mut() {
                    object.remove("thinking_budget");
                }
                ThinkingWireOutcome::supported(true, "enable_thinking", Some("false".into()))
            }
            ThinkingProtocol::GlmThinking => {
                body["thinking"] = serde_json::json!({ "type": "disabled" });
                ThinkingWireOutcome::supported(true, "thinking.type", Some("disabled".into()))
            }
            ThinkingProtocol::Disabled => ThinkingWireOutcome::unsupported(),
        };
    }

    match protocol {
        ThinkingProtocol::ReasoningEffort | ThinkingProtocol::ResponsesReasoning => {
            let Some(value) = &mapping.effort else {
                return ThinkingWireOutcome::unsupported();
            };
            let field = if responses {
                "reasoning.effort"
            } else {
                "reasoning_effort"
            };
            if responses {
                body["reasoning"] = serde_json::json!({ "effort": value });
            } else {
                body["reasoning_effort"] = serde_json::json!(value);
            }
            ThinkingWireOutcome::supported(true, field, Some(value.clone()))
        }
        ThinkingProtocol::AnthropicThinking => {
            let Some(budget) = mapping.budget_tokens else {
                return ThinkingWireOutcome::unsupported();
            };
            body["thinking"] = serde_json::json!({ "type": "enabled", "budget_tokens": budget });
            if body["max_tokens"]
                .as_u64()
                .is_some_and(|max| max <= budget as u64)
            {
                body["max_tokens"] = serde_json::json!(budget as u64 + 4096);
            }
            if let Some(object) = body.as_object_mut() {
                object.remove("temperature");
            }
            ThinkingWireOutcome::supported(true, "thinking.budget_tokens", Some("enabled".into()))
        }
        ThinkingProtocol::QwenThinking => {
            let Some(budget) = mapping.budget_tokens else {
                return ThinkingWireOutcome::unsupported();
            };
            body["enable_thinking"] = serde_json::json!(true);
            body["thinking_budget"] = serde_json::json!(budget);
            ThinkingWireOutcome::supported(true, "thinking_budget", Some(budget.to_string()))
        }
        ThinkingProtocol::GlmThinking => {
            body["thinking"] = serde_json::json!({ "type": "enabled" });
            if let Some(value) = &mapping.effort {
                body["reasoning_effort"] = serde_json::json!(value);
                ThinkingWireOutcome::supported(true, "reasoning_effort", Some(value.clone()))
            } else {
                ThinkingWireOutcome::supported(true, "thinking.type", Some("enabled".into()))
            }
        }
        ThinkingProtocol::Disabled => ThinkingWireOutcome::unsupported(),
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ContextActivation {
    #[default]
    Automatic,
    Header {
        name: String,
        value: String,
    },
    RequestField {
        name: String,
        value: serde_json::Value,
    },
    ModelAlias {
        model: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ContextCapability {
    #[serde(default)]
    pub default_tokens: u32,
    #[serde(default)]
    pub max_tokens: u32,
    #[serde(default)]
    pub max_output_tokens: u32,
    #[serde(default)]
    pub activation: ContextActivation,
    /// 本轮是否实际扩张；由 auto 决策或显式运行时覆盖设置，不是默认预留。
    #[serde(default)]
    pub expanded: bool,
}

impl ContextCapability {
    pub fn supports_expansion(&self) -> bool {
        self.max_tokens > self.default_tokens && self.max_tokens > 0
    }

    pub fn window(&self, expanded: bool) -> u32 {
        if expanded && self.supports_expansion() {
            self.max_tokens
        } else {
            self.default_tokens
        }
    }
}

pub fn apply_context_activation_body(
    body: &mut serde_json::Value,
    capability: &ModelCapabilityContract,
) {
    if !capability.context.expanded || !capability.context.supports_expansion() {
        return;
    }
    match &capability.context.activation {
        ContextActivation::RequestField { name, value } => {
            body[name] = value.clone();
        }
        ContextActivation::ModelAlias { model } => {
            body["model"] = serde_json::json!(model);
        }
        ContextActivation::Automatic | ContextActivation::Header { .. } => {}
    }
}

pub fn context_activation_header(capability: &ModelCapabilityContract) -> Option<(&str, &str)> {
    if !capability.context.expanded || !capability.context.supports_expansion() {
        return None;
    }
    match &capability.context.activation {
        ContextActivation::Header { name, value } => Some((name.as_str(), value.as_str())),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CacheSemantics {
    #[default]
    Unknown,
    Disabled,
    Automatic,
    ExplicitBreakpoints,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct CacheCapability {
    #[serde(default)]
    pub semantics: CacheSemantics,
}
