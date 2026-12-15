#[path = "../src/gateway/chat_turn_recovery.rs"]
mod chat_turn_recovery;

// 通过 `#[path]` 复用生产源文件时，模块内的 `crate::...` 指向本测试 crate；
// 重导出与生产 crate 相同的命名空间，避免为维护一份测试专用实现。
use marguerite_core::{agent, events, persistence, timeouts};

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use chat_turn_recovery::{
    default_turn_checkpoint_db, observe_turn, TurnObservation, TurnRecovery, TURN_PANIC_CODE,
};
use marguerite_core::agent::task_checkpoint::{CheckpointStore, TaskCheckpoint};
use marguerite_core::agent::turn_checkpoint::{Claim, TurnCheckpointStore};
use marguerite_core::events::{EventBus, EventType};
use marguerite_core::gateway::events::envelope_to_frame;

fn isolated_root(label: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "mgt-chat-turn-panic-{label}-{}-{}",
        std::process::id(),
        uuid::Uuid::new_v4()
    ))
}

fn drain_events(
    rx: &mut tokio::sync::mpsc::Receiver<marguerite_core::events::Envelope>,
) -> Vec<marguerite_core::events::Envelope> {
    let mut out = Vec::new();
    while let Ok(env) = rx.try_recv() {
        out.push(env);
    }
    out
}

#[tokio::test]
async fn panic_emits_terminal_and_closes_all_checkpoints_without_poison_cascade() {
    let root = isolated_root("terminal");
    let session = "agent:main:webchat:panic-terminal";
    let turn = "turn-1";
    let task_id = "task-panic-terminal";
    let bus = Arc::new(EventBus::default());
    let mut rx = bus.subscribe("**");

    let task_store = CheckpointStore::open(root.join("tasks")).unwrap();
    task_store
        .record(TaskCheckpoint::new(task_id, session, "panic probe"))
        .unwrap();

    let turn_db = root.join("turn-checkpoints.db");
    let mut turn_store = TurnCheckpointStore::open(Some(turn_db.clone())).unwrap();
    assert!(matches!(
        turn_store.claim(session, turn, task_id),
        Claim::Fresh { .. }
    ));

    // 模拟另一个锁已经因 panic 中毒：收尾必须沿用仓库的 into_inner 纪律，
    // 不能在处理 JoinError 时再触发第二次 PoisonError。
    let poisoned = Arc::new(Mutex::new(()));
    let poisoned_in_thread = poisoned.clone();
    std::thread::spawn(move || {
        let _guard = poisoned_in_thread.lock().unwrap();
        panic!("intentionally poison cleanup lock");
    })
    .join()
    .unwrap_err();

    let attempt = Arc::new(Mutex::new(Vec::<(String, String)>::new()));
    let attempt_in_cleanup = attempt.clone();
    let poisoned_in_cleanup = poisoned.clone();
    let running = Arc::new(AtomicBool::new(true));
    let running_in_cleanup = running.clone();

    let recovery = TurnRecovery::new(bus.clone(), session, Some(turn), task_id)
        .with_task_checkpoint(task_store)
        .with_turn_checkpoint_db(turn_db.clone())
        .with_finish_attempt(move |code| {
            let _poison_guard = poisoned_in_cleanup
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            attempt_in_cleanup
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push((code.to_string(), "failed".to_string()));
        })
        .with_on_exit(move || {
            running_in_cleanup.store(false, Ordering::SeqCst);
        });

    let panicking = tokio::spawn(async {
        panic!("cfg(test) panic injection: model/tool/stream boundary");
    });
    assert_eq!(
        observe_turn(panicking, recovery).await,
        TurnObservation::Panic
    );

    // 1) 终态事件：实际 WS 名称为 session.event.error + sessions.changed。
    let events = drain_events(&mut rx);
    let error = events
        .iter()
        .find(|env| env.r#type == EventType::Error)
        .expect("panic must emit an Error envelope");
    assert_eq!(error.payload["code"], TURN_PANIC_CODE);
    assert_eq!(error.payload["task_id"], task_id);
    assert_eq!(envelope_to_frame(error, 1)["event"], "session.event.error");
    let changed = events
        .iter()
        .find(|env| env.r#type == EventType::SessionsChanged)
        .expect("panic must emit a sessions.changed terminal state");
    assert_eq!(changed.payload["run_status"], "error");
    assert_eq!(changed.payload["occasion"], "turn_end");
    assert_eq!(envelope_to_frame(changed, 2)["event"], "sessions.changed");

    // 2) 两类 checkpoint 都从 running 收口为 interrupted；不再出现在中断候选里。
    let task_store = CheckpointStore::open(root.join("tasks")).unwrap();
    let task = task_store.get(task_id).expect("task checkpoint exists");
    assert_eq!(task.status, "interrupted");
    assert!(task_store.list_interrupted().is_empty());
    let turn = turn_store
        .load(session, turn)
        .expect("turn checkpoint exists");
    assert_eq!(turn.status, "interrupted");
    assert!(turn_store.list_running().is_empty());

    // 3) 运行态与 turn-attempt 均收口；中毒锁没有造成第二次 panic。
    assert!(!running.load(Ordering::SeqCst));
    assert_eq!(
        attempt.lock().unwrap().as_slice(),
        &[(TURN_PANIC_CODE.to_string(), "failed".to_string())]
    );

    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test]
async fn cancelled_turn_uses_the_same_resource_finalization_as_panic() {
    let root = isolated_root("cancelled");
    let session = "agent:main:webchat:cancel-terminal";
    let turn = "turn-1";
    let task_id = "task-cancel-terminal";
    let bus = Arc::new(EventBus::default());
    let mut rx = bus.subscribe("**");

    let task_store = CheckpointStore::open(root.join("tasks")).unwrap();
    task_store
        .record(TaskCheckpoint::new(task_id, session, "cancel probe"))
        .unwrap();
    let turn_db = root.join("turn-checkpoints.db");
    let mut turn_store = TurnCheckpointStore::open(Some(turn_db.clone())).unwrap();
    assert!(matches!(
        turn_store.claim(session, turn, task_id),
        Claim::Fresh { .. }
    ));
    marguerite_core::agent::energy_budget::begin_turn(
        session,
        &marguerite_core::agent::turn_budget::TurnBudgetLimits::for_tier(
            marguerite_core::agent::turn_budget::BudgetTier::Chat,
        ),
    );

    let attempt = Arc::new(Mutex::new(Vec::<(String, String)>::new()));
    let attempt_in_cleanup = attempt.clone();
    let running = Arc::new(AtomicBool::new(true));
    let running_in_cleanup = running.clone();
    let recovery = TurnRecovery::new(bus.clone(), session, Some(turn), task_id)
        .with_task_checkpoint(task_store)
        .with_turn_checkpoint_db(turn_db.clone())
        .with_finish_attempt(move |code| {
            attempt_in_cleanup
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push((code.to_string(), "interrupted".to_string()));
        })
        .with_on_exit(move || {
            running_in_cleanup.store(false, Ordering::SeqCst);
        });

    let inner = tokio::spawn(async {
        std::future::pending::<()>().await;
    });
    inner.abort();
    assert_eq!(
        observe_turn(inner, recovery).await,
        TurnObservation::Cancelled
    );

    let task_store = CheckpointStore::open(root.join("tasks")).unwrap();
    assert_eq!(task_store.get(task_id).unwrap().status, "interrupted");
    assert_eq!(
        turn_store.load(session, turn).unwrap().status,
        "interrupted"
    );
    assert_eq!(
        attempt.lock().unwrap().as_slice(),
        &[("TURN_ABORTED".to_string(), "interrupted".to_string())]
    );
    assert!(!running.load(Ordering::SeqCst));
    let energy = marguerite_core::agent::energy_budget::report(&serde_json::json!({
        "sessionKey": session
    }));
    assert_eq!(energy["finished"], true, "abort 后能量台账必须收口");

    let events = drain_events(&mut rx);
    assert!(events
        .iter()
        .any(|env| { env.r#type == EventType::Done && env.payload["reason"] == "aborted" }));
    assert!(events.iter().any(|env| {
        env.r#type == EventType::SessionsChanged
            && env.payload["run_status"] == "idle"
            && env.payload["occasion"] == "turn_end"
    }));

    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test]
async fn next_turn_after_panic_runs_without_restart() {
    let session = "agent:main:webchat:panic-next";
    let bus = Arc::new(EventBus::default());
    let active = Arc::new(AtomicUsize::new(0));
    let exits = Arc::new(AtomicUsize::new(0));

    for (task_id, should_panic) in [("turn-panic", true), ("turn-normal", false)] {
        active.fetch_add(1, Ordering::SeqCst);
        let active_in_cleanup = active.clone();
        let exits_in_cleanup = exits.clone();
        let recovery = TurnRecovery::new(bus.clone(), session, Some("turn-1"), task_id)
            .with_on_exit(move || {
                active_in_cleanup.fetch_sub(1, Ordering::SeqCst);
                exits_in_cleanup.fetch_add(1, Ordering::SeqCst);
            });
        let task = tokio::spawn(async move {
            if should_panic {
                panic!("cfg(test) panic injection: first turn only");
            }
        });
        let observed = observe_turn(task, recovery).await;
        assert_eq!(
            observed,
            if should_panic {
                TurnObservation::Panic
            } else {
                TurnObservation::Finished
            }
        );
    }

    assert_eq!(active.load(Ordering::SeqCst), 0);
    assert_eq!(exits.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn normal_and_business_error_results_are_not_reclassified_as_panic() {
    assert!(default_turn_checkpoint_db().ends_with("turn-checkpoints.db"));
    let bus = Arc::new(EventBus::default());
    let mut rx = bus.subscribe("**");
    let session = "agent:main:webchat:normal-path";

    let normal = observe_turn(
        tokio::spawn(async {}),
        TurnRecovery::new(bus.clone(), session, Some("turn-1"), "normal-1"),
    )
    .await;
    assert_eq!(normal, TurnObservation::Finished);

    let business_error = observe_turn(
        tokio::spawn(async { Err::<(), _>("provider interrupted") }),
        TurnRecovery::new(bus.clone(), session, Some("turn-2"), "normal-2"),
    )
    .await;
    assert_eq!(business_error, TurnObservation::Finished);

    assert!(drain_events(&mut rx)
        .iter()
        .all(|env| env.r#type != EventType::Error));
}

struct MarkDropped(Arc<AtomicBool>);

impl Drop for MarkDropped {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

#[tokio::test]
async fn aborting_supervisor_also_aborts_inner_turn() {
    let bus = Arc::new(EventBus::default());
    let dropped = Arc::new(AtomicBool::new(false));
    let dropped_in_turn = dropped.clone();
    let (started_tx, started_rx) = tokio::sync::oneshot::channel();
    let inner = tokio::spawn(async move {
        let _mark = MarkDropped(dropped_in_turn);
        let _ = started_tx.send(());
        std::future::pending::<()>().await;
    });
    let outer = tokio::spawn(observe_turn(
        inner,
        TurnRecovery::new(bus, "agent:main:webchat:abort", Some("turn-1"), "abort-1"),
    ));

    started_rx.await.expect("inner turn must start first");
    outer.abort();
    assert!(outer.await.unwrap_err().is_cancelled());
    tokio::time::timeout(std::time::Duration::from_secs(1), async {
        while !dropped.load(Ordering::SeqCst) {
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("inner turn must be dropped when supervisor is aborted");
}
