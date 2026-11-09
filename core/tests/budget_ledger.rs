use marguerite_core::context::budget_ledger::{
    BudgetAction, BudgetLedger, ProviderUsage, USAGE_CALIBRATION_TOLERANCE_RATIO,
};

#[test]
fn exact_segments_do_not_reserve_the_max_window() {
    let ledger = BudgetLedger {
        system_tokens: 100,
        tools_tokens: 200,
        history_tokens: 300,
        retrieval_tokens: 400,
        output_reserve_tokens: 1_024,
    };
    assert_eq!(ledger.input_tokens(), 1_000);
    assert_eq!(ledger.total_with_reserve(), 2_024);
    assert!(matches!(ledger.evaluate(4_096), BudgetAction::Fit));
}

#[test]
fn usage_reconciliation_separates_cached_and_reasoning_tokens() {
    let ledger = BudgetLedger {
        system_tokens: 100,
        tools_tokens: 200,
        history_tokens: 300,
        retrieval_tokens: 400,
        output_reserve_tokens: 1_024,
    };
    let report = ledger.reconcile(ProviderUsage {
        prompt_tokens: 1_020,
        completion_tokens: 50,
        cache_read_tokens: 400,
        cache_creation_tokens: 100,
        reasoning_tokens: 120,
    });
    assert_eq!(report.delta_tokens, 20);
    assert!(report.within_tolerance);
    assert_eq!(USAGE_CALIBRATION_TOLERANCE_RATIO, 0.05);
    assert_eq!(report.cache_read_tokens, 400);
    assert_eq!(report.cache_creation_tokens, 100);
    assert_eq!(report.reasoning_tokens, 120);

    let outside = ledger.reconcile(ProviderUsage {
        prompt_tokens: 1_100,
        completion_tokens: 50,
        cache_read_tokens: 0,
        cache_creation_tokens: 0,
        reasoning_tokens: 0,
    });
    assert!(!outside.within_tolerance);
}

#[test]
fn over_limit_is_compact_or_explicit_reject_never_silent_truncation() {
    let compact = BudgetLedger {
        system_tokens: 100,
        tools_tokens: 100,
        history_tokens: 500,
        retrieval_tokens: 400,
        output_reserve_tokens: 100,
    };
    match compact.evaluate(600) {
        BudgetAction::Compact {
            history_and_retrieval_budget,
            user_message,
        } => {
            assert_eq!(history_and_retrieval_budget, 300);
            assert!(user_message.contains("压缩"));
        }
        other => panic!("expected deterministic compaction, got {other:?}"),
    }

    let reject = BudgetLedger {
        system_tokens: 500,
        tools_tokens: 200,
        history_tokens: 0,
        retrieval_tokens: 0,
        output_reserve_tokens: 100,
    };
    match reject.evaluate(600) {
        BudgetAction::Reject { user_message } => {
            assert!(user_message.contains("拒绝"));
            assert!(user_message.contains("输出预留"));
        }
        other => panic!("expected explicit rejection, got {other:?}"),
    }
}
