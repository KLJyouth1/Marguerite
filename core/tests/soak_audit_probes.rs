//! Soak evidence probes（audit3 · 2026-12-05）——「长跑无界增长」动态实证工具。
//!
//! 全部 #[ignore]：这是证据探针，不是门禁测试。显式运行（务必串行，保证分配归因干净）：
//! ```text
//! cargo test -p marguerite-core --test soak_audit_probes -- --ignored --test-threads=1 --nocapture
//! ```
//!
//! 设计约束：
//! - 用进程内计数分配器（NET = alloc − dealloc）画增长曲线，不读任何私有字段；
//! - 不写仓库文件、不访问网络、不触碰 task_queue / SQLite（测试进程无数据目录隔离，
//!   会在真实 Marguerite-data 上落盘——队列持久化增长由 `--safe` 隔离的活体网关 soak 负责）；
//! - 每个探针自带 warmup，稳定运行时基底后再计量。

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicU64, Ordering};

static NET_ALLOC_BYTES: AtomicU64 = AtomicU64::new(0);

struct CountingAlloc;

unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let ptr = System.alloc(layout);
        if !ptr.is_null() {
            NET_ALLOC_BYTES.fetch_add(layout.size() as u64, Ordering::Relaxed);
        }
        ptr
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        NET_ALLOC_BYTES.fetch_sub(layout.size() as u64, Ordering::Relaxed);
        System.dealloc(ptr, layout);
    }
}

#[global_allocator]
static COUNTING: CountingAlloc = CountingAlloc;

fn net_alloc() -> u64 {
    NET_ALLOC_BYTES.load(Ordering::Relaxed)
}

fn mb(bytes: u64) -> f64 {
    bytes as f64 / 1_048_576.0
}

fn print_curve(title: &str, rows: &[(usize, u64)]) {
    println!("--- {title} ---");
    println!(
        "{:>10}  {:>16}  {:>12}",
        "n", "net_alloc(MB)", "net_alloc(B)"
    );
    for (n, bytes) in rows {
        println!("{n:>10}  {:>16.2}  {bytes:>12}", mb(*bytes));
    }
}

// ---------------------------------------------------------------------------
// P1 · escalation_registry.history：resolve 后进 VecDeque，只 push 不裁剪
// ---------------------------------------------------------------------------

#[test]
#[ignore]
fn soak_escalation_history_grows_without_bound() {
    use marguerite_core::guard::escalation::EscalationTrigger;
    use marguerite_core::guard::escalation_registry::{global_registry, EscalationResolution};

    let reg = global_registry();
    // warmup：稳定全局分配器基底
    for i in 0..1_000 {
        let ev = marguerite_core::guard::escalation::EscalationEvent::new(
            format!("soak-warm-{i}"),
            EscalationTrigger::HighImpactSideEffect,
            1,
            "warmup",
            serde_json::json!({ "i": i }),
            "confirm",
        );
        let id = reg.register(&ev);
        let _ = reg.resolve(&id, EscalationResolution::Continue);
    }

    let base_len = reg.recent_history(usize::MAX).len();
    let base_alloc = net_alloc();
    let n_total = 20_000usize;
    let mut rows: Vec<(usize, u64)> = Vec::new();

    for i in 1..=n_total {
        let ev = marguerite_core::guard::escalation::EscalationEvent::new(
            format!("soak-esc-{i}"),
            EscalationTrigger::HighImpactSideEffect,
            1,
            "soak probe: 历史无界增长实证",
            serde_json::json!({ "i": i }),
            "confirm",
        );
        let id = reg.register(&ev);
        let _ = reg.resolve(&id, EscalationResolution::Continue); // 消费后进 history
        if i % 5_000 == 0 {
            rows.push((i, net_alloc().saturating_sub(base_alloc)));
        }
    }

    let final_len = reg.recent_history(usize::MAX).len();
    print_curve("P1 escalation history", &rows);
    println!(
        "P1 RESULT: len {} -> {}（上限 256，超出淘汰最旧）；net_alloc +{:.2} MB",
        base_len,
        final_len,
        mb(net_alloc().saturating_sub(base_alloc))
    );
    // 2026-12-06 复查：已加上限 MAX_HISTORY=256（escalation_registry.rs:18/154）。
    // 本断言改为「上限契约守卫」：若回归无界，len 会突破 256 而失败。
    assert!(
        final_len <= 256,
        "history 必须有上限（当前实现 MAX_HISTORY=256）"
    );
}

// ---------------------------------------------------------------------------
// P2 · budget_ledger RECORDS：session 键控 HashMap，只 entry 建键不删除
// ---------------------------------------------------------------------------

#[test]
#[ignore]
fn soak_budget_ledger_sessions_accumulate_without_bound() {
    use marguerite_core::context::budget_ledger::{record_model_messages, status};

    // warmup
    for i in 0..1_000 {
        record_model_messages(&format!("soak-budget-warm-{i}"), &[], 0, 0, 0);
    }

    let base_alloc = net_alloc();
    let n_total = 50_000usize;
    let first_session = "soak-budget-1";
    let mut rows: Vec<(usize, u64)> = Vec::new();

    for i in 1..=n_total {
        record_model_messages(&format!("soak-budget-{i}"), &[], 0, 0, 0);
        if i % 10_000 == 0 {
            rows.push((i, net_alloc().saturating_sub(base_alloc)));
        }
    }

    print_curve("P2 budget_ledger sessions", &rows);
    let oldest_alive = status(first_session).is_some();
    let newest_alive = status(&format!("soak-budget-{n_total}")).is_some();
    println!(
        "P2 RESULT: net_alloc +{:.2} MB over {n_total} sessions；oldest_evicted={} newest_alive={newest_alive}",
        mb(net_alloc().saturating_sub(base_alloc)),
        !oldest_alive
    );
    // 2026-12-06 复查：已加 MAX_SESSION_RECORDS=64 + LRU 淘汰（budget_ledger.rs:7/167）。
    // 守卫：上限回归（最旧仍可读）即失败。
    assert!(
        !oldest_alive && newest_alive,
        "64 条上限生效后，最旧 session 应被淘汰、最新必须可读"
    );
}

// ---------------------------------------------------------------------------
// P3 · auto_expand DECISIONS：session 键控 HashMap，begin_turn 只 insert 不删除
// ---------------------------------------------------------------------------

#[test]
#[ignore]
fn soak_auto_expand_decisions_accumulate_without_bound() {
    use marguerite_core::context::auto_expand::{
        begin_turn, current_decision, decide, AutoExpandInput,
    };

    fn input() -> AutoExpandInput {
        AutoExpandInput {
            default_window: 200_000,
            max_window: 1_000_000,
            estimated_tokens: 700_000,
            threshold_ratio: 0.60,
            output_reserve_tokens: 8_192,
        }
    }

    // warmup
    for i in 0..1_000 {
        begin_turn(&format!("soak-expand-warm-{i}"), decide(input()));
    }

    let base_alloc = net_alloc();
    let n_total = 50_000usize;
    let first_session = "soak-expand-1";
    let mut rows: Vec<(usize, u64)> = Vec::new();

    for i in 1..=n_total {
        begin_turn(&format!("soak-expand-{i}"), decide(input()));
        if i % 10_000 == 0 {
            rows.push((i, net_alloc().saturating_sub(base_alloc)));
        }
    }

    print_curve("P3 auto_expand decisions", &rows);
    let oldest_alive = current_decision(first_session).is_some();
    let newest_alive = current_decision(&format!("soak-expand-{n_total}")).is_some();
    println!(
        "P3 RESULT: net_alloc +{:.2} MB over {n_total} sessions；oldest_evicted={} newest_alive={newest_alive}",
        mb(net_alloc().saturating_sub(base_alloc)),
        !oldest_alive
    );
    // 2026-12-06 复查：已加 MAX_SESSION_DECISIONS=64 + LRU 淘汰（auto_expand.rs:11/203）。
    assert!(
        !oldest_alive && newest_alive,
        "64 条上限生效后，最旧决策应被淘汰、最新必须可读"
    );
}

// ---------------------------------------------------------------------------
// P4 · SemanticIndex：裸 Vec push，无容量上限、无淘汰
// ---------------------------------------------------------------------------

#[test]
#[ignore]
fn soak_semantic_index_pushes_without_bound() {
    use marguerite_core::cache::semantic::{Embedding, SemanticIndex};

    let index = SemanticIndex::new();
    let embedding = Embedding(vec![0.0f32; 8]);

    // warmup
    for i in 0..1_000 {
        index.insert(
            &format!("soak-sem-warm-{i}"),
            embedding.clone(),
            "warm".into(),
            1,
        );
    }

    let base_len = index.len();
    let base_alloc = net_alloc();
    let n_total = 100_000usize;
    let mut rows: Vec<(usize, u64)> = Vec::new();

    for i in 1..=n_total {
        index.insert(
            &format!("soak-sem-{i}"),
            embedding.clone(),
            "soak probe: 语义缓存无界实证".into(),
            1,
        );
        if i % 25_000 == 0 {
            rows.push((i, net_alloc().saturating_sub(base_alloc)));
        }
    }

    let final_len = index.len();
    print_curve("P4 SemanticIndex entries", &rows);
    println!(
        "P4 RESULT: len {base_len} -> {final_len}（上限 1024，FIFO 淘汰）；net_alloc +{:.2} MB",
        mb(net_alloc().saturating_sub(base_alloc))
    );
    // 2026-12-06 已修复：MAX_SEMANTIC_ENTRIES=1024 + FIFO 淘汰（cache/semantic.rs）。
    // 本断言是上限契约守卫：若回归无界，len 会突破 1024 而失败。
    assert!(
        final_len <= 1024,
        "语义缓存必须有上限（当前 MAX_SEMANTIC_ENTRIES=1024）"
    );
}

// ---------------------------------------------------------------------------
// P5 · EventBus 终态帧补送：订阅者缓冲满后每个终态帧 spawn 一个挂起任务，
//      消费者不读 → 任务无界堆积；释放消费者后应全部回收。
// ---------------------------------------------------------------------------

#[tokio::test]
#[ignore]
async fn soak_event_bus_terminal_frames_spawn_pending_tasks_without_bound() {
    use marguerite_core::events::bus::EventBus;
    use marguerite_core::events::envelope::{Envelope, EventType};

    let bus = EventBus::new(8);
    let rx = bus.subscribe("**"); // 通配订阅，但全程不读 → 缓冲(1024)满

    // warmup：先把订阅者缓冲填满并稳定分配器
    for i in 0..1_200 {
        bus.publish(Envelope::new(
            EventType::Done,
            serde_json::json!({ "warm": i }),
            "soak-bus-warm",
        ));
    }
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;

    let base_alloc = net_alloc();
    let n_total = 20_000usize;
    let mut rows: Vec<(usize, u64)> = Vec::new();

    for i in 1..=n_total {
        bus.publish(Envelope::new(
            EventType::Done,
            serde_json::json!({ "i": i }),
            "soak-bus",
        ));
        if i % 5_000 == 0 {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            rows.push((i, net_alloc().saturating_sub(base_alloc)));
        }
    }

    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    let peak = net_alloc().saturating_sub(base_alloc);
    print_curve("P5 EventBus terminal spawn backlog", &rows);
    println!(
        "P5 PEAK: net_alloc +{:.2} MB（订阅者未读，挂起补送任务堆积）",
        mb(peak)
    );

    // 释放消费者：补送任务收到 Err 立即结束 → 内存应大幅回收
    drop(rx);
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    let after = net_alloc().saturating_sub(base_alloc);
    println!(
        "P5 RESULT: peak +{:.2} MB -> after-drop +{:.2} MB（回收 {:.1}%）",
        mb(peak),
        mb(after),
        if peak > 0 {
            (1.0 - after as f64 / peak as f64) * 100.0
        } else {
            0.0
        }
    );
    // 2026-12-06 复查：已加 MAX_TERMINAL_RESENDS_IN_FLIGHT=64，超限按反压丢弃并计数（bus.rs:29/116）。
    let dropped = bus.dropped_events();
    println!("P5 dropped_events={dropped}");
    assert!(
        peak < 5_000_000,
        "在途补送任务必须有上限（64），内存不得随发布量线性增长"
    );
    assert!(dropped > 0, "超过在途上限的终态帧必须走反压丢弃并计数");
    assert!(after < peak / 2 + 1_000_000, "释放消费者后应大幅回收");
}
