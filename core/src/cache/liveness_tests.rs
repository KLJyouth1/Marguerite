//! §⑤.2 / §⑤.3 的契约测试（残差 0 恒等式、miss 三分类、无样本诚实）。
//!
//! 全部用**局部 tracker 实例**：进程级单例会被并行用例污染，那种断言只会得到 flaky 的绿。
//! 唯一碰单例的用例只做「读得到、写得进」的最小断言。

use super::*;

#[test]
fn residual_identity_holds_for_mixed_provider_traces() {
    let t = PrefixCacheTracker::new();
    // OpenAI/DeepSeek 形态：cached 是 prompt 的子集，creation 恒 0。
    t.report(10_000, 8_000, 0, MIN_CACHE_TOKENS_OPENAI_COMPAT);
    // Anthropic 形态：total 已归一为 input + read + creation。
    t.report(20_000, 18_000, 1_500, MIN_CACHE_TOKENS_ANTHROPIC);
    // 全冷启动：一笔都没命中。
    t.report(5_000, 0, 5_000, MIN_CACHE_TOKENS_OPENAI_COMPAT);
    let snap = t.reconcile();
    assert_eq!(snap.residual, 0, "残差必须为 0：{snap:?}");
    assert_eq!(snap.calls, 3);
    assert_eq!(snap.cached_tokens, 26_000);
    assert_eq!(
        snap.cached_tokens
            + snap.new_content_tokens
            + snap.compaction_repay_tokens
            + snap.ttl_repay_tokens,
        snap.total_input_tokens,
        "恒等式两边必须逐项相等"
    );
    assert_eq!(snap.coverage_pct, Some(26_000.0 / 35_000.0 * 100.0));
}

#[test]
fn registered_compaction_event_lands_in_its_own_bucket() {
    let t = PrefixCacheTracker::new();
    t.note_frozen_prefix(4_000);
    assert_eq!(
        t.note_prefix_repay(RepayCause::Compaction, 4_000),
        4_000,
        "预告必须原样入账"
    );
    t.report(10_000, 6_000, 0, MIN_CACHE_TOKENS_OPENAI_COMPAT);
    let snap = t.reconcile();
    assert_eq!(
        snap.compaction_repay_tokens, 4_000,
        "压缩重付不得被摊成合法新增"
    );
    assert_eq!(snap.new_content_tokens, 0);
    assert_eq!(snap.residual, 0);
    assert_eq!(
        t.stats().pending_repay_tokens,
        0,
        "预告被本轮认领后必须清零，否则下一轮会重复扣"
    );
}

#[test]
fn prefix_drift_is_attributed_by_scope_layer() {
    let t = PrefixCacheTracker::new();
    t.note_frozen_prefix(2_000);
    t.report(9_000, 2_000, 0, MIN_CACHE_TOKENS_OPENAI_COMPAT);
    // 压缩层漂移 → 记成压缩重付。
    assert!(t.observe_stable_prefix_scoped(COMPRESS_TOOL_RESULTS_SCOPE, "压缩层前缀 A"));
    assert!(!t.observe_stable_prefix_scoped(COMPRESS_TOOL_RESULTS_SCOPE, "压缩层前缀 B"));
    t.report(9_000, 7_000, 0, MIN_CACHE_TOKENS_OPENAI_COMPAT);
    let snap = t.reconcile();
    assert_eq!(snap.compaction_repay_tokens, 2_000, "{snap:?}");
    assert_eq!(snap.residual, 0);

    let t2 = PrefixCacheTracker::new();
    t2.note_frozen_prefix(1_500);
    t2.report(9_000, 1_500, 0, MIN_CACHE_TOKENS_OPENAI_COMPAT);
    assert!(t2.observe_stable_prefix_scoped(AGENT_STABLE_HALF_SCOPE, "稳定半区 A"));
    assert!(!t2.observe_stable_prefix_scoped(AGENT_STABLE_HALF_SCOPE, "稳定半区 B"));
    t2.report(9_000, 7_000, 0, MIN_CACHE_TOKENS_OPENAI_COMPAT);
    let snap2 = t2.reconcile();
    assert_eq!(snap2.ttl_repay_tokens, 1_500, "非压缩层漂移归入改写档");
    assert_eq!(snap2.compaction_repay_tokens, 0);
    assert_eq!(snap2.residual, 0);
    assert_eq!(t2.stats().stable_prefix_drift, 1, "旧漂移总量语义不变");
}

#[test]
fn cold_start_never_claims_a_repay() {
    let t = PrefixCacheTracker::new();
    t.report(10_000, 0, 0, MIN_CACHE_TOKENS_OPENAI_COMPAT);
    let snap = t.reconcile();
    assert_eq!(snap.ttl_repay_tokens, 0, "此前没命中过，就没有「重付」");
    assert_eq!(snap.new_content_tokens, 10_000);
    assert_eq!(snap.residual, 0);
}

#[test]
fn hit_collapse_is_explained_instead_of_blamed() {
    let t = PrefixCacheTracker::new();
    t.report(10_000, 9_000, 0, MIN_CACHE_TOKENS_OPENAI_COMPAT);
    // 没有登记任何前缀改写事件的归零 = 塌缩候选（重启/换实例），不能说成用户新增了内容。
    t.report(10_000, 0, 0, MIN_CACHE_TOKENS_OPENAI_COMPAT);
    let snap = t.reconcile();
    assert!(snap.collapse.is_some(), "命中骤降必须给出解释：{snap:?}");
    assert!(snap.anomalies.iter().any(|a| a.kind == "collapse"));
    assert_eq!(snap.residual, 0);
}

#[test]
fn no_traffic_is_not_reported_as_zero_percent() {
    let t = PrefixCacheTracker::new();
    let snap = t.reconcile();
    assert_eq!(snap.coverage_pct, None);
    assert_eq!(snap.health, reconcile::HealthBand::NoSample);
    let view = snap.to_json();
    assert_eq!(view["nosample"], serde_json::Value::Bool(true));
    assert_eq!(view["residual_ok"], serde_json::Value::Bool(true));
    assert_eq!(
        t.stats().cache_coverage_pct(),
        0.0,
        "旧字段的既有语义保持不变"
    );
}

#[test]
fn eligibility_denominator_follows_the_capability_table() {
    let _serial = capability::table_test_lock();
    capability::install_rows(vec![capability::CapabilityRowSpec {
        match_model: "t2-eligibility-model".into(),
        min_cache_tokens: Some(4_096),
        marker_shape: Some("explicit".into()),
        read_multiplier: Some(0.1),
        dated: Some(capability::TABLE_DATED.into()),
    }]);
    let t = PrefixCacheTracker::new();
    // 2_000 token 的请求在写死 1024 的旧口径里算「合格」，在 4096 档下不合格。
    t.report_for_model(2_000, 0, 0, "t2-eligibility-model", true);
    let s = t.stats();
    assert_eq!(s.eligible_requests, 0, "门槛必须查表，不写死 1024");
    assert_eq!(s.calls, 1, "不合格的请求照样计数，只是不进分母");
    capability::clear_rows();
    t.report_for_model(2_000, 0, 0, "t2-eligibility-model", true);
    assert_eq!(
        t.stats().eligible_requests,
        1,
        "撤掉声明行后回到保守默认 1024"
    );
}

#[test]
fn legacy_report_signature_is_unchanged() {
    // 回归守卫：兼容签名的判定必须与改造前逐字一致（gateway/cache.rs 的回归测试依赖它）。
    let t = PrefixCacheTracker::new();
    t.report(1_000, 800, 0, min_cache_tokens(false));
    t.report(1_000, 800, 0, min_cache_tokens(false));
    let s = t.stats();
    assert_eq!((s.calls, s.eligible_requests, s.hit_requests), (2, 0, 0));
    assert_eq!(min_cache_tokens(false), MIN_CACHE_TOKENS_OPENAI_COMPAT);
    assert_eq!(min_cache_tokens(true), MIN_CACHE_TOKENS_ANTHROPIC);
}

#[test]
fn net_saving_uses_declared_multipliers_only() {
    let _serial = capability::table_test_lock();
    capability::install_rows(vec![capability::CapabilityRowSpec {
        match_model: "t2-priced-model".into(),
        min_cache_tokens: Some(1_024),
        marker_shape: Some("explicit".into()),
        read_multiplier: Some(0.1),
        dated: None,
    }]);
    let t = PrefixCacheTracker::new();
    t.report_for_model(10_000, 8_000, 2_000, "t2-priced-model", true);
    let snap = t.reconcile();
    let saving = snap.net.tokens.expect("声明了倍率就要能算");
    // 8_000×(1−0.1) − 2_000×(1.25−1) = 7_200 − 500
    assert!((saving - 6_700.0).abs() < 1e-6, "{saving}");
    capability::clear_rows();

    let unpriced = PrefixCacheTracker::new();
    unpriced.report_for_model(10_000, 8_000, 2_000, "t2-unknown-model", false);
    let snap = unpriced.reconcile();
    assert_eq!(snap.net.tokens, None, "倍率没声明就不报净节省");
    assert!(snap.net.reason.is_some());
}

#[test]
fn reconcile_view_exposes_the_new_subobjects() {
    let t = PrefixCacheTracker::new();
    t.note_frozen_prefix(1_200);
    t.report_for_model(10_000, 6_000, 4_000, "t2-view-model", true);
    let stats = t.stats();
    assert_eq!(stats.frozen_prefix_tokens, 1_200);
    assert!(stats.capability.is_some(), "按模型上报后必须留痕能力行");
    let view = stats.reconcile.to_json();
    for field in [
        "residual",
        "residual_ok",
        "compaction_repay_tokens",
        "ttl_repay_tokens",
        "new_content_tokens",
        "net_saving",
        "health",
        "anomalies",
        "collapse",
    ] {
        assert!(
            view.get(field).is_some(),
            "cache.status 新增子对象缺字段 {field}"
        );
    }
    let row = stats.capability.clone().expect("能力行已登记");
    let cap_view = capability::capability_json(
        &row,
        Some(capability::gate(stats.frozen_prefix_tokens, &row)),
    );
    assert_eq!(cap_view["dated"].as_str(), Some(capability::TABLE_DATED));
    assert_eq!(cap_view["gate"]["attained"], serde_json::Value::Bool(true));
}

#[test]
fn process_level_readings_are_addressable() {
    // 进程级单例的两个新读数必须可读可写（观测面数据源），且不因写入丢历史。
    let t = prefix_cache_tracker();
    let before = t.frozen_prefix_tokens();
    t.note_frozen_prefix(before);
    assert_eq!(t.frozen_prefix_tokens(), before);
    let view = cache_reconcile_json();
    assert!(
        view.get("reconcile").is_some(),
        "对账视图必须挂在 reconcile 子对象下"
    );
    assert!(view.get("frozen_prefix_tokens").is_some());
}
