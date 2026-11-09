use marguerite_core::model::capability_contract::{
    ContextActivation, ModelCapabilityContract, ReasoningTokenBilling,
};
use marguerite_core::model::thinking::{
    effort_override_for, profile_for, TaskKind, ThinkingEffort,
};
use marguerite_core::model::{LLMClient, ModelProfile};
use serde_json::json;

fn declared_profile() -> ModelProfile {
    serde_json::from_value(json!({
        "id": "future-model",
        "label": "Future model",
        "provider": "custom",
        "base_url": "https://example.invalid/v1",
        "model": "vendor-neutral-model-name",
        "max_tokens": 4096,
        "capability": {
            "thinking": {
                "protocol": "qwen_thinking",
                "efforts": {
                    "off": {},
                    "normal": { "budget_tokens": 1024 },
                    "deep": { "budget_tokens": 4096 }
                },
                "reasoning_billing": "separate"
            },
            "context": {
                "default_tokens": 131072,
                "max_tokens": 1000000,
                "max_output_tokens": 65536,
                "activation": { "kind": "automatic" }
            },
            "cache": { "semantics": "automatic" }
        }
    }))
    .expect("declared capability contract must deserialize")
}

#[test]
fn capability_contract_is_data_driven_and_rejects_undeclared_efforts() {
    let profile = declared_profile();
    let capability = &profile.capability;

    assert_eq!(capability.context.default_tokens, 131_072);
    assert_eq!(capability.context.max_tokens, 1_000_000);
    assert_eq!(capability.context.max_output_tokens, 65_536);
    assert!(matches!(
        capability.context.activation,
        ContextActivation::Automatic
    ));
    assert_eq!(
        capability.thinking.reasoning_billing,
        ReasoningTokenBilling::Separate
    );
    assert!(capability.thinking.supports(ThinkingEffort::Off));
    assert!(capability.thinking.supports(ThinkingEffort::Normal));
    assert!(capability.thinking.supports(ThinkingEffort::Deep));
    assert!(!capability.thinking.supports(ThinkingEffort::Max));
    assert!(capability
        .thinking
        .unsupported_reason(ThinkingEffort::Max)
        .contains("未声明"));
}

#[test]
fn task_adaptation_preserves_declared_window_and_clamps_output() {
    let client =
        LLMClient::new(declared_profile().to_llm_config()).with_adaptive_profile(TaskKind::Long);

    assert_eq!(client.config.context_window, 131_072);
    assert_eq!(client.config.max_tokens, 65_536);
}

#[test]
fn missing_contract_does_not_invent_expanded_context_or_thinking() {
    let capability = ModelCapabilityContract::default();
    assert!(!capability.thinking.supports(ThinkingEffort::Deep));
    assert!(!capability.context.supports_expansion());
    assert_eq!(capability.context.window(false), 0);
    assert_eq!(capability.context.window(true), 0);
}

#[test]
fn normal_is_default_and_long_or_code_tasks_upgrade_to_deep() {
    assert_eq!(profile_for(TaskKind::Chat).effort, ThinkingEffort::Normal);
    assert_eq!(
        profile_for(TaskKind::Reasoning).effort,
        ThinkingEffort::Normal
    );
    assert_eq!(profile_for(TaskKind::Tool).effort, ThinkingEffort::Normal);
    assert_eq!(profile_for(TaskKind::Long).effort, ThinkingEffort::Deep);
    assert_eq!(profile_for(TaskKind::Code).effort, ThinkingEffort::Deep);
}

#[test]
fn manual_effort_and_disabled_upgrade_are_not_overridden() {
    assert_eq!(
        effort_override_for(true, true, ThinkingEffort::Max),
        Some(ThinkingEffort::Max)
    );
    assert_eq!(
        effort_override_for(false, false, ThinkingEffort::Normal),
        Some(ThinkingEffort::Normal)
    );
    assert_eq!(
        effort_override_for(false, true, ThinkingEffort::Normal),
        None
    );
}
