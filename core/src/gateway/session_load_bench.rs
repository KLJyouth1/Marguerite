use std::path::{Path, PathBuf};
use std::time::Instant;

use rusqlite::Connection;
use serde_json::{json, Value};

use crate::gateway::methods::GatewayContext;
use crate::gateway::session_search::search_messages;
use crate::gateway::sessions::{chat_history, sessions_list, sessions_search};
use crate::persistence::config::Config;
use crate::persistence::session::SessionManager;

const LIST_SESSIONS: usize = 600;
const LARGE_MESSAGES: usize = 2_500;
const SEARCH_MESSAGES: usize = 10_000;
const NEEDLE: &str = "needle-session-load-10000";

fn isolated_config_dir() -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "marguerite-session-load-bench-{}-{stamp}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).expect("create benchmark config dir");
    Config::set_config_dir_override(dir.clone());
    dir
}

fn seed_synthetic_database(dir: &Path) {
    let db_path = dir.join("sessions.db");
    let mut manager = SessionManager::new(&db_path);
    manager.init().expect("init benchmark database");
    drop(manager);

    let conn = Connection::open(&db_path).expect("open benchmark database");
    let tx = conn
        .unchecked_transaction()
        .expect("begin seed transaction");
    let ts = "2026-11-03T00:00:00Z";
    for index in 0..LIST_SESSIONS {
        // 1/3 是不可寻址探针行，钉住“先过滤再截断”的既有语义。
        let key = if index % 3 == 0 {
            format!("ws.synthetic-{index}")
        } else {
            format!("agent:main:webchat:synthetic-{index}")
        };
        tx.execute(
            "INSERT INTO sessions (session_id, summary, state, message_count, tokens_used, created_at, updated_at)
             VALUES (?1, ?2, 'idle', 2, 0, ?3, ?3)",
            rusqlite::params![key, format!("synthetic session {index}"), ts],
        )
        .expect("insert list session");
        for role in ["user", "assistant"] {
            tx.execute(
                "INSERT INTO session_messages (session_id, role, content, timestamp)
                 VALUES (?1, ?2, ?3, ?4)",
                rusqlite::params![key, role, format!("synthetic list body {index}"), ts],
            )
            .expect("insert list message");
        }
    }

    seed_session(
        &tx,
        "agent:main:webchat:synthetic-large",
        LARGE_MESSAGES,
        "large history body",
        None,
    );
    seed_session(
        &tx,
        "agent:main:webchat:synthetic-search",
        SEARCH_MESSAGES,
        "ordinary searchable body",
        Some((SEARCH_MESSAGES - 1, NEEDLE)),
    );
    tx.commit().expect("commit synthetic data");
}

fn seed_session(
    tx: &rusqlite::Transaction,
    key: &str,
    count: usize,
    body: &str,
    needle: Option<(usize, &str)>,
) {
    let ts = "2026-11-03T00:00:00Z";
    tx.execute(
        "INSERT INTO sessions (session_id, summary, state, message_count, tokens_used, created_at, updated_at)
         VALUES (?1, ?2, 'idle', ?3, 0, ?4, ?4)",
        rusqlite::params![key, format!("synthetic {key}"), count as i64, ts],
    )
    .expect("insert benchmark session");
    let mut stmt = tx
        .prepare(
            "INSERT INTO session_messages (session_id, role, content, timestamp)
             VALUES (?1, ?2, ?3, ?4)",
        )
        .expect("prepare message seed");
    for index in 0..count {
        let role = if index % 2 == 0 { "user" } else { "assistant" };
        let content = if needle.map(|(at, _)| at) == Some(index) {
            needle.map(|(_, text)| text).expect("needle text")
        } else {
            body
        };
        stmt.execute(rusqlite::params![key, role, content, ts])
            .expect("insert benchmark message");
    }
}

fn test_ctx() -> GatewayContext {
    GatewayContext {
        config: Config::default(),
        token: "bench".into(),
        started_at: Instant::now(),
        bus: std::sync::Arc::new(crate::events::EventBus::default()),
    }
}

#[cfg(windows)]
fn memory_sample() -> (u64, u64) {
    use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows::Win32::System::Threading::GetCurrentProcess;
    unsafe {
        let mut counters = PROCESS_MEMORY_COUNTERS::default();
        let result = GetProcessMemoryInfo(
            GetCurrentProcess(),
            &mut counters as *mut _ as *mut _,
            std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        );
        assert!(result.is_ok(), "GetProcessMemoryInfo failed");
        (
            counters.WorkingSetSize as u64,
            counters.PeakWorkingSetSize as u64,
        )
    }
}

#[cfg(not(windows))]
fn memory_sample() -> (u64, u64) {
    (0, 0)
}

fn measure(label: &str, rows: usize, mut call: impl FnMut() -> Value) {
    let mut samples = Vec::new();
    for iteration in 0..3 {
        let (rss_before, peak_before) = memory_sample();
        let started = Instant::now();
        let value = call();
        let elapsed_ms = started.elapsed().as_secs_f64() * 1_000.0;
        let (rss_after, peak_after) = memory_sample();
        samples.push(elapsed_ms);
        println!(
            "SESSION_LOAD_BENCH synthetic=true metric={label} iteration={iteration} elapsed_ms={elapsed_ms:.3} rows={rows} rss_before_bytes={rss_before} rss_after_bytes={rss_after} process_peak_before_bytes={peak_before} process_peak_after_bytes={peak_after} response={}",
            match label {
                "list_first_page" => value["sessions"].as_array().map(Vec::len).unwrap_or(0),
                "open_large" | "search_10000" => value["messages"].as_array().map(Vec::len).unwrap_or(0),
                _ => 0,
            }
        );
    }
    samples.sort_by(|a, b| a.total_cmp(b));
    println!(
        "SESSION_LOAD_BENCH_SUMMARY synthetic=true metric={label} median_ms={:.3} min_ms={:.3} max_ms={:.3}",
        samples[1], samples[0], samples[2]
    );
}

fn measure_indexed_search(dir: &Path) {
    let path = dir.join("sessions.db");
    for iteration in 0..3 {
        let started = Instant::now();
        let outcome = search_messages(&path, NEEDLE, 50).expect("indexed search");
        let total_ms = started.elapsed().as_secs_f64() * 1_000.0;
        println!(
            "SESSION_INDEX_BENCH synthetic=true iteration={iteration} total_ms={total_ms:.3} build_ms={:.3} reused={} entries={} hits={}",
            outcome.build_ms,
            outcome.reused,
            outcome.entries,
            outcome.hits.len()
        );
    }
}

#[test]
#[ignore = "explicit synthetic session-load performance probe"]
fn session_load_three_metrics() {
    let dir = isolated_config_dir();
    seed_synthetic_database(&dir);
    let ctx = test_ctx();
    measure("list_first_page", 50, || {
        sessions_list(&ctx, &json!({ "limit": 50 }))
    });
    measure("open_large", 50, || {
        chat_history(
            &ctx,
            &json!({ "sessionKey": "agent:main:webchat:synthetic-large", "limit": 50 }),
        )
    });
    measure_indexed_search(&dir);
    measure("search_10000", 1, || {
        sessions_search(&ctx, &json!({ "query": NEEDLE, "limit": 50 }))
    });
    let _ = std::fs::remove_dir_all(dir);
}
