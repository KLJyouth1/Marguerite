use marguerite_core::context::auto_expand::{
    conservative_estimate_factor, decide, decide_with_factor, AutoExpandInput, ExpandTrigger,
    TokenBasis,
};

fn input(estimated_tokens: u64) -> AutoExpandInput {
    AutoExpandInput {
        default_window: 200_000,
        max_window: 1_000_000,
        estimated_tokens,
        threshold_ratio: 0.60,
        output_reserve_tokens: 8_192,
    }
}

#[test]
fn auto_stays_inactive_below_threshold_and_keeps_the_formula() {
    let decision = decide(input(320_000));
    assert!(!decision.activated);
    assert_eq!(decision.effective_window, 200_000);
    assert_eq!(decision.threshold_tokens, 600_000);
    assert_eq!(decision.estimated_tokens, 320_000);
    assert_eq!(decision.trigger, None);
}

#[test]
fn auto_activates_only_at_the_configured_threshold() {
    let mut request = input(600_000);
    let decision = decide(request.clone());
    assert!(decision.activated);
    assert_eq!(decision.effective_window, 1_000_000);
    assert_eq!(decision.trigger, Some(ExpandTrigger::Threshold));

    request.threshold_ratio = 0.25;
    request.estimated_tokens = 320_000;
    let customized = decide(request);
    assert!(customized.activated);
    assert_eq!(customized.threshold_tokens, 250_000);
}

#[test]
fn auto_never_invents_expansion_for_an_undeclared_model() {
    let mut request = input(900_000);
    request.max_window = request.default_window;
    let decision = decide(request);
    assert!(!decision.activated);
    assert_eq!(decision.effective_window, 200_000);
}

#[test]
fn provider_usage_calibrates_local_estimate_and_re_evaluates_activation() {
    let decision = decide(input(320_000)).calibrate(650_000);
    assert!(decision.activated);
    assert_eq!(decision.token_basis, TokenBasis::ProviderUsage);
    assert_eq!(decision.local_estimated_tokens, 320_000);
    assert_eq!(decision.provider_tokens, Some(650_000));
    assert_eq!(decision.calibration_delta_tokens, Some(330_000));
    assert_eq!(decision.estimated_tokens, 650_000);
}

#[test]
fn conservative_factor_only_exists_for_families_with_official_evidence() {
    let (factor, evidence) = conservative_estimate_factor("claude-sonnet-4-5-20250929")
        .expect("Claude 家族必须有官方证据支撑的保守系数");
    assert_eq!(factor, 1.3);
    assert!(evidence.contains("Anthropic"));
    assert!(conservative_estimate_factor("claude").is_some());

    // 没有「同文本 token 更多」官方证据的家族不得瞎加系数。
    for model in [
        "gpt-5",
        "kimi-k2-0905-preview",
        "gemini-2.5-pro",
        "vendor-neutral-model",
    ] {
        assert_eq!(
            conservative_estimate_factor(model),
            None,
            "{model} 不应有保守系数"
        );
    }
}

#[test]
fn conservative_factor_advances_activation_but_keeps_raw_estimate_visible() {
    // 470k 原始估算低于 600k 阈值；乘 1.3 后越过阈值 —— 保守化的目的正是
    // 「宁可早判超窗，也不要把实际已超窗判成还没到」。
    let plain = decide_with_factor(input(470_000), 1.0, None);
    assert!(!plain.activated);
    assert_eq!(plain.judged_tokens, 470_000);
    assert_eq!(plain.estimate_multiplier, 1.0);
    assert!(!plain.conservative_estimate);
    assert_eq!(plain.estimate_multiplier_evidence, None);

    let evidence = "Anthropic 官方代际说明：新一代 tokenizer 对同文本约多 30% tokens";
    let conservative = decide_with_factor(input(470_000), 1.3, Some(evidence.to_string()));
    assert!(conservative.activated);
    assert_eq!(conservative.estimated_tokens, 470_000);
    assert!((611_000..=611_001).contains(&conservative.judged_tokens));
    assert_eq!(conservative.estimate_multiplier, 1.3);
    assert!(conservative.conservative_estimate);
    assert_eq!(
        conservative.estimate_multiplier_evidence.as_deref(),
        Some(evidence)
    );
}

#[test]
fn conservative_factor_never_makes_the_judgement_optimistic() {
    // < 1 / NaN / 无穷都会被退回 1.0：系数只能保守化，不能放宽。
    for bad in [0.5, f64::NAN, f64::INFINITY] {
        let decision = decide_with_factor(input(599_000), bad, Some("ignored".into()));
        assert_eq!(decision.estimate_multiplier, 1.0);
        assert!(!decision.conservative_estimate);
        assert_eq!(decision.estimate_multiplier_evidence, None);
        assert!(!decision.activated);
        assert_eq!(decision.judged_tokens, 599_000);
    }
}

#[test]
fn provider_usage_calibration_drops_the_conservative_multiplier() {
    let decision =
        decide_with_factor(input(470_000), 1.3, Some("evidence".into())).calibrate(650_000);
    assert_eq!(decision.token_basis, TokenBasis::ProviderUsage);
    assert_eq!(decision.provider_tokens, Some(650_000));
    assert_eq!(decision.judged_tokens, 650_000);
    assert_eq!(decision.estimate_multiplier, 1.0);
    assert!(!decision.conservative_estimate);
    assert_eq!(decision.estimate_multiplier_evidence, None);
    assert_eq!(decision.local_estimated_tokens, 470_000);
}

#[test]
fn auto_expand_ratio_is_configurable_and_defaults_to_point_six() {
    let config = marguerite_core::persistence::config::CompactionConfig::default();
    assert_eq!(config.auto_expand_ratio, 0.60);
}

fn client_with_context(activation: serde_json::Value) -> marguerite_core::model::LLMClient {
    let capability = serde_json::from_value(serde_json::json!({
        "context": {
            "default_tokens": 200_000,
            "max_tokens": 1_000_000,
            "max_output_tokens": 65_536,
            "activation": activation
        }
    }))
    .unwrap();
    marguerite_core::model::LLMClient::new(marguerite_core::model::LLMConfig {
        model: "vendor-neutral-model".into(),
        capability,
        ..Default::default()
    })
}

#[test]
fn expanded_client_applies_only_declared_provider_activation() {
    let client = client_with_context(serde_json::json!({
        "kind": "request_field",
        "name": "context_1m",
        "value": true
    }));
    let mut collapsed = serde_json::json!({ "model": "vendor-neutral-model" });
    marguerite_core::model::capability_contract::apply_context_activation_body(
        &mut collapsed,
        &client.config.capability,
    );
    assert!(collapsed.get("context_1m").is_none());

    let expanded = client.with_context_expansion(true);
    let mut body = serde_json::json!({ "model": "vendor-neutral-model" });
    marguerite_core::model::capability_contract::apply_context_activation_body(
        &mut body,
        &expanded.config.capability,
    );
    assert_eq!(body["context_1m"], true);
    assert_eq!(expanded.config.context_window, 1_000_000);

    let header_client = client_with_context(serde_json::json!({
        "kind": "header",
        "name": "anthropic-beta",
        "value": "context-1m-2025-08-07"
    }));
    let expanded_header_client = header_client.with_context_expansion(true);
    let header = marguerite_core::model::capability_contract::context_activation_header(
        &expanded_header_client.config.capability,
    );
    assert_eq!(header, Some(("anthropic-beta", "context-1m-2025-08-07")));
}
