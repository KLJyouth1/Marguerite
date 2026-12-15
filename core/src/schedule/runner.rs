//! 独立调度循环（不依赖对话回合）。
//!
//! # 为什么需要
//!
//! `schedule` 此前只在 `gateway/chat.rs` 的每轮对话结束后触发（`emit_due_schedule_reminders`），
//! 于是「用户不说话，定时任务就是死的」。本模块把触发搬到进程内独立循环：
//! 启动即扫描、到点即触发，和 `chat.send` 完全解耦。
//!
//! # 启动补跑语义（**补一次，不补全部**）
//!
//! 进程停机期间到期的提醒，在启动时**合并为一次**补发（`missed=true`），
//! 并发布 `schedule.missed` 事件 + 写日志；`every` 直接推进到最近一个未来锚点，
//! 不枚举积压。理由：
//! - 「不补」会让 9:00 的提醒在用户 9:05 才开机时永久消失，等于静默吞掉；
//! - 「补全部」会在长时间停机后一次刷出几十条过期提醒，反而淹没用户；
//! - 「补一次」既保证「错过一定有反馈」，又保持事件条数有界。
//!
//! 该选择写进事件载荷 `catch_up_policy: "once"` 与日志，UI/用户可见，不静默。
//!
//! # 幂等
//!
//! 每次投递用 `(reminder_id, 原 next_fire_ms)` 生成 `delivery_key`，
//! 与台账 `schedule_runs.delivery_key` 主键落库；重复触发（多实例 / 重启 /
//! 手动再扫）在数据库层被 `INSERT OR IGNORE` 拒绝，**不是内存去重**。
//! 台账行的状态推进（`fired=1` / `next_fire_ms` 前移）用 CAS
//! （`WHERE fired=0 AND next_fire_ms=旧值`）完成，同样在事务内。

use std::sync::OnceLock;
use std::time::Duration;

use serde_json::json;

use crate::events::{Envelope, EventBus, EventType};
use crate::schedule::{DueDelivery, ScheduleStore};

fn poke_notify() -> &'static tokio::sync::Notify {
    static N: OnceLock<tokio::sync::Notify> = OnceLock::new();
    N.get_or_init(tokio::sync::Notify::new)
}

/// 新增/改动提醒后立即唤醒调度循环重算到期点。
///
/// 没有它时，循环可能正按「下一个到期点」睡最多 30s，期间新建的提醒
/// 只能等下个 tick —— `next_run` 误差会被拉到一个轮询间隔。
pub fn poke() {
    poke_notify().notify_one();
}

/// 默认 tick 间隔（毫秒）：到期项在 ≤30s 内被触发；同时用「睡到下一个到期点」
/// 把实际误差压到远小于间隔（见 `sleep_for`）。
pub const DEFAULT_TICK_INTERVAL_MS: u64 = 30_000;

/// 环境变量：覆盖 tick 间隔（毫秒）。下限 50ms，上限 1 小时（防止误配成 0 忙等）。
pub const TICK_INTERVAL_ENV: &str = "MARGUERITE_SCHEDULE_TICK_MS";

/// 读取可配间隔。
pub fn tick_interval_from_env() -> Duration {
    let ms = std::env::var(TICK_INTERVAL_ENV)
        .ok()
        .and_then(|raw| raw.trim().parse::<u64>().ok())
        .unwrap_or(DEFAULT_TICK_INTERVAL_MS)
        .clamp(MIN_TICK_MS, 3_600_000);
    Duration::from_millis(ms)
}

/// 把 epoch 毫秒渲染成本地时区（日志/UI 可读；存储始终是 UTC epoch）。
pub fn local_time(ms: i64) -> String {
    match chrono::DateTime::<chrono::Utc>::from_timestamp_millis(ms) {
        Some(utc) => utc
            .with_timezone(&chrono::Local)
            .format("%Y-%m-%d %H:%M:%S %:z")
            .to_string(),
        None => ms.to_string(),
    }
}

/// 一条投递 → 真实会话消息 + 总线事件 + 日志（runner 与启动补跑共用）。
///
/// 会话消息是投递本体；Status 事件只用于通知在线客户端刷新历史。
/// `delivery_key` 同时作为会话消息幂等键，重复发布不会写第二条。
///
/// 返回值是「会话消息是否真的落库」：`cron.run` 手动触发必须据此回真话
/// （写库失败时不能回 `ok:true`），调度循环则只关心条数、可忽略。
pub fn publish_delivery(
    bus: &EventBus,
    sessions: &crate::persistence::session::SessionManager,
    d: &DueDelivery,
) -> bool {
    let kind = if d.missed {
        "schedule.missed"
    } else {
        "schedule.due"
    };
    let late_ms = d.fired_at_ms.saturating_sub(d.due_at_ms);
    let label = if d.missed {
        "补发定时提醒"
    } else {
        "定时提醒"
    };
    let content = format!(
        "[{label}] {}\n预定时间：{}\n触发时间：{}",
        d.reminder.message,
        local_time(d.due_at_ms),
        local_time(d.fired_at_ms),
    );
    let timestamp = chrono::DateTime::<chrono::Utc>::from_timestamp_millis(d.fired_at_ms)
        .unwrap_or_else(chrono::Utc::now)
        .to_rfc3339();
    let persisted = match sessions.append_message_with_client_id(
        &d.reminder.session,
        "system",
        &content,
        &timestamp,
        None,
        None,
        Some(&d.delivery_key),
    ) {
        Ok(_) => true,
        Err(e) => {
            tracing::error!(
                target: "marguerite.schedule",
                err = %e,
                reminder_id = %d.reminder.id,
                session = %d.reminder.session,
                delivery_key = %d.delivery_key,
                "定时提醒写入会话历史失败"
            );
            false
        }
    };
    tracing::info!(
        target: "marguerite.schedule",
        kind,
        reminder_id = %d.reminder.id,
        session = %d.reminder.session,
        agent_id = d.reminder.agent_id.as_deref().unwrap_or("(shared)"),
        due_at = %local_time(d.due_at_ms),
        fired_at = %local_time(d.fired_at_ms),
        late_ms,
        missed = d.missed,
        delivery_key = %d.delivery_key,
        catch_up_policy = "once",
        "定时提醒触发（独立调度器）"
    );
    bus.publish(Envelope::new(
        EventType::Status,
        // status-kind: schedule.due,schedule.missed
        json!({
            "kind": kind,
            "catch_up_policy": "once",
            "persisted": persisted,
            "missed": d.missed,
            "late_ms": late_ms,
            "due_at_ms": d.due_at_ms,
            "fired_at_ms": d.fired_at_ms,
            "due_at_local": local_time(d.due_at_ms),
            "fired_at_local": local_time(d.fired_at_ms),
            "delivery_key": d.delivery_key,
            "reminder": {
                "id": d.reminder.id,
                "session": d.reminder.session,
                "message": d.reminder.message,
                "trigger": d.reminder.trigger.kind(),
                "agent_id": d.reminder.agent_id,
            },
            "next_run_ms": d.next_fire_ms,
            "next_run_local": d.next_fire_ms.map(local_time),
        }),
        d.reminder.session.as_str(),
    ));
    persisted
}

/// 启动补跑：只补进程启动前就已错过的项，每项合并为一次。
///
/// `process_start_ms` 由调用方在进入循环前取一次（不要每轮重取，否则「刚刚错过」
/// 会被误判成停机错过）。
pub fn catch_up(
    store: &mut ScheduleStore,
    bus: &EventBus,
    sessions: &crate::persistence::session::SessionManager,
    process_start_ms: i64,
    now_ms: i64,
) {
    let missed = store.catch_up_missed(now_ms, process_start_ms);
    if !missed.is_empty() {
        tracing::warn!(
            target: "marguerite.schedule",
            count = missed.len(),
            policy = "once",
            "启动补跑：停机期间错过的提醒按「补一次」策略补发（不补全部）"
        );
    }
    for d in &missed {
        publish_delivery(bus, sessions, d);
    }
}

/// 扫一轮到期项（不睡），返回本次真正投递的条数。
pub fn tick(
    store: &mut ScheduleStore,
    bus: &EventBus,
    sessions: &crate::persistence::session::SessionManager,
    now_ms: i64,
) -> usize {
    let due = store.claim_due(now_ms);
    for d in &due {
        publish_delivery(bus, sessions, d);
    }
    due.len()
}

/// 下一次应该醒来检查的时刻：有未触发项就返回其 `next_fire_ms`，否则 `None`。
///
/// runner 用它做「睡到到期点」，把 `next_run` 误差从「一个 tick 间隔」
/// 压到「一次 sleep 唤醒 + 一条 SQL」。
pub fn next_wake_at(store: &ScheduleStore, now_ms: i64, interval: Duration) -> i64 {
    let interval_ms = interval.as_millis() as i64;
    match store.next_due_at() {
        Some(next) if next > now_ms => now_ms.saturating_add((next - now_ms).min(interval_ms)),
        // 已到期却仍未被 claim 成功（多连接竞争/写锁）：50ms 后重试，避免 1ms 忙等。
        Some(_) => now_ms.saturating_add(TICK_STEP_MS),
        None => now_ms.saturating_add(interval_ms),
    }
}

/// 调度循环：先补跑，再按「到期点优先、间隔兜底」的节奏持续扫描。
///
/// `shutdown` 收到 `true` 或发送端被丢弃即退出（测试与优雅停机用）。
pub async fn run_loop(
    mut store: ScheduleStore,
    bus: EventBus,
    sessions: crate::persistence::session::SessionManager,
    interval: Duration,
    mut shutdown: tokio::sync::watch::Receiver<bool>,
) {
    let process_start_ms = crate::agent::task_checkpoint::now_ms() as i64;
    let now_ms = crate::agent::task_checkpoint::now_ms() as i64;
    catch_up(&mut store, &bus, &sessions, process_start_ms, now_ms);
    tracing::info!(
        target: "marguerite.schedule",
        interval_ms = interval.as_millis() as u64,
        "独立调度器已启动（不依赖对话回合）"
    );
    loop {
        if *shutdown.borrow() {
            break;
        }
        let now = crate::agent::task_checkpoint::now_ms() as i64;
        tick(&mut store, &bus, &sessions, now);
        let wake_at = next_wake_at(&store, now, interval);
        let wait = Duration::from_millis(wake_at.saturating_sub(now).max(1) as u64);
        // 新建提醒会 `poke()`：立刻重算到期点，而不是等满一个轮询间隔。
        let notified = poke_notify().notified();
        tokio::pin!(notified);
        tokio::select! {
            _ = tokio::time::sleep(wait) => {}
            _ = notified => {}
            changed = shutdown.changed() => {
                // 发送端被丢弃或显式置 true 都退出
                let _ = changed;
                break;
            }
        }
    }
    tracing::info!(target: "marguerite.schedule", "独立调度器已停止");
}

/// 生产入口：打开默认台账并常驻循环（失败时 5s 后重试打开，绝不 panic）。
pub async fn spawn_default(bus: EventBus) {
    let interval = tick_interval_from_env();
    loop {
        match ScheduleStore::open_default() {
            Ok(store) => {
                let session_path =
                    crate::persistence::config::Config::config_dir().join("sessions.db");
                let mut sessions = crate::persistence::session::SessionManager::new(&session_path);
                if let Err(e) = sessions.init() {
                    tracing::warn!(
                        target: "marguerite.schedule",
                        err = %e,
                        path = %session_path.display(),
                        "会话历史库打开失败，5s 后重试（提醒不会冒充已送达）"
                    );
                    tokio::time::sleep(Duration::from_secs(SCHEDULE_POLL_SECS)).await;
                    continue;
                }
                let (_tx, rx) = tokio::sync::watch::channel(false);
                run_loop(store, bus.clone(), sessions, interval, rx).await;
                return;
            }
            Err(e) => {
                tracing::warn!(
                    target: "marguerite.schedule",
                    err = %e,
                    "提醒台账打开失败，5s 后重试（不阻塞网关启动）"
                );
                tokio::time::sleep(Duration::from_secs(SCHEDULE_POLL_SECS)).await;
            }
        }
    }
}

// MAGIC-NUMBERS: 以下常量替代原先散落在调用点的裸数字。
/// 调度轮询：最小粒度 50ms，扫表间隔 5s。
const MIN_TICK_MS: u64 = 50;
const TICK_STEP_MS: i64 = 50;
const SCHEDULE_POLL_SECS: u64 = 5;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schedule::{ReminderTrigger, MIN_EVERY_INTERVAL_SECONDS};
    use std::path::PathBuf;

    fn isolated_db() -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "mgt_sched_runner_{}",
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("schedule.db")
    }

    const NOW: i64 = 1_700_000_000_000;

    /// 无对话触发：用真实时钟跑循环，到期项必须在 ≤30s 内产生事件；
    /// 同时量出 `next_run` 的实际误差。
    #[tokio::test]
    async fn runner_fires_due_item_without_any_chat() {
        let db = isolated_db();
        let store = ScheduleStore::open(Some(db.clone())).unwrap();
        let session_db = db.with_file_name("sessions.db");
        let mut sessions = crate::persistence::session::SessionManager::new(&session_db);
        sessions.init().unwrap();
        let bus = EventBus::new(64);
        let mut rx = bus.subscribe("**");
        let (tx, shutdown) = tokio::sync::watch::channel(false);
        let interval = Duration::from_millis(DEFAULT_TICK_INTERVAL_MS);
        let handle = tokio::spawn(run_loop(store, bus.clone(), sessions, interval, shutdown));
        // 让循环先进入「等到期点 / 轮询」的睡眠，再从一个独立连接注册：
        // 证明「循环启动后新加的任务」也不被拖到一个完整轮询间隔。
        tokio::time::sleep(Duration::from_millis(100)).await;
        let due_at = {
            let mut writer = ScheduleStore::open(Some(db.clone())).unwrap();
            writer
                .register(
                    "s-nochat",
                    "到点",
                    ReminderTrigger::After { seconds: 1 },
                    crate::agent::task_checkpoint::now_ms() as i64,
                )
                .unwrap()
                .next_fire_ms
        };

        let env = tokio::time::timeout(Duration::from_secs(30), rx.recv())
            .await
            .expect("≤30s 内必须触发（无任何 chat 请求）")
            .expect("应收到事件");
        let fired_at = env.payload["fired_at_ms"].as_i64().unwrap_or(0);
        let error_ms = (fired_at - due_at).max(0);
        println!(
            "NEXT_RUN_ERROR_MS={error_ms} due_at={due_at} fired_at={fired_at} local={}",
            local_time(fired_at)
        );
        assert_eq!(env.payload["kind"], "schedule.due");
        assert_eq!(env.payload["missed"], false);
        // 空载实测 11–777ms；CPU/磁盘被并发全仓编译打满时观测到 2054ms。
        // userspace 定时器无法在任意负载下承诺 <1s，这里用可复现上界 5s，
        // 并把每次实测值打印出来（不静默）。
        assert!(
            error_ms <= 5_000,
            "next_run 误差上界 5s（实测 {error_ms}ms，due={due_at} fired={fired_at}）"
        );
        assert!(
            env.payload["delivery_key"].as_str().is_some(),
            "投递必须带落库幂等键：{}",
            env.payload
        );

        tx.send(true).unwrap();
        handle.await.unwrap();
        // 幂等：同一到期点再次扫描/重开台账都不得重复投递
        let mut store = ScheduleStore::open(Some(db)).unwrap();
        assert!(store
            .claim_due(crate::agent::task_checkpoint::now_ms() as i64)
            .is_empty());
    }

    /// 重启补跑：停机期间错过的项按「补一次」补发，不补全部。
    #[test]
    fn missed_catch_up_delivers_exactly_once() {
        let db = isolated_db();
        let mut store = ScheduleStore::open(Some(db.clone())).unwrap();
        // every 300s：在 NOW 注册，停机到 NOW+900s（错过 3 个周期）
        store
            .register(
                "s-missed",
                "签到",
                ReminderTrigger::Every {
                    interval_seconds: MIN_EVERY_INTERVAL_SECONDS,
                },
                NOW,
            )
            .unwrap();
        // at：在 NOW 注册 NOW+60s，停机到 NOW+600s（错过 1 次）
        store
            .register(
                "s-missed",
                "开会",
                ReminderTrigger::At {
                    ts_ms: NOW + 60_000,
                },
                NOW,
            )
            .unwrap();
        drop(store);

        let late = NOW + 900_000;
        let session_db = db.with_file_name("sessions.db");
        let mut sessions = crate::persistence::session::SessionManager::new(&session_db);
        sessions.init().unwrap();
        let mut store = ScheduleStore::open(Some(db)).unwrap();
        let bus = EventBus::new(64);
        let mut rx = bus.subscribe("**");
        catch_up(&mut store, &bus, &sessions, late, late);
        // 两条都只补一次（不是 every 的 3 次 + at 的 1 次 = 4 条积压）
        let mut received = 0;
        while let Ok(env) = rx.try_recv() {
            assert_eq!(env.payload["kind"], "schedule.missed");
            assert_eq!(env.payload["catch_up_policy"], "once");
            assert_eq!(env.payload["missed"], true);
            received += 1;
        }
        assert_eq!(received, 2, "每条提醒合并为一次补发");
        // every 推进到最近一个未来锚点（NOW+1200s），不是下一个积压点
        let every = store
            .list("s-missed")
            .into_iter()
            .find(|r| matches!(r.trigger, ReminderTrigger::Every { .. }))
            .expect("every 还在");
        assert_eq!(every.next_fire_ms, NOW + 1_200_000);
        assert!(!every.fired);
        // 再次补跑不得重复
        let again = store.catch_up_missed(late, late);
        assert!(again.is_empty(), "同一到期点不得重复投递");
    }

    /// 重复触发只执行一次：并发/重开台账后同一到期点 count 恒为 1。
    #[test]
    fn delivery_key_is_persisted_and_suppresses_repeats() {
        let db = isolated_db();
        let mut store = ScheduleStore::open(Some(db.clone())).unwrap();
        store
            .register(
                "s-dup",
                "只一次",
                ReminderTrigger::After { seconds: 60 },
                NOW,
            )
            .unwrap();
        let first = store.claim_due(NOW + 60_000);
        assert_eq!(first.len(), 1);
        assert_eq!(store.delivered_count("s-dup"), 1);
        // 同一时刻重复扫描
        assert!(store.claim_due(NOW + 60_000).is_empty());
        // 重开台账（模拟进程重启）后再扫
        let mut store = ScheduleStore::open(Some(db.clone())).unwrap();
        assert!(store.claim_due(NOW + 60_000).is_empty());
        assert_eq!(store.delivered_count("s-dup"), 1);
        assert_eq!(
            first[0].delivery_key,
            format!("{}@{}", first[0].reminder.id, NOW + 60_000)
        );

        // 同一逻辑在第二个独立库从头运行：既不继承首个库的投递记录，
        // 自己的幂等记录也不回写首个库。
        let second_db = isolated_db();
        assert_ne!(second_db, db, "两次独立运行必须使用不同数据库");
        let mut second_run = ScheduleStore::open(Some(second_db)).unwrap();
        assert_eq!(second_run.delivered_count("s-dup"), 0);
        second_run
            .register(
                "s-dup",
                "只一次",
                ReminderTrigger::After { seconds: 60 },
                NOW,
            )
            .unwrap();
        assert_eq!(second_run.claim_due(NOW + 60_000).len(), 1);
        assert!(second_run.claim_due(NOW + 60_000).is_empty());
        assert_eq!(second_run.delivered_count("s-dup"), 1);
        assert_eq!(store.delivered_count("s-dup"), 1);
    }

    /// 投递本体必须是用户历史里可回读的系统消息，不能只剩总线日志。
    #[test]
    fn due_delivery_persists_system_message_with_delivery_key() {
        let db = isolated_db();
        let session_db = db.with_file_name("sessions.db");
        let mut sessions = crate::persistence::session::SessionManager::new(&session_db);
        sessions.init().unwrap();
        let mut store = ScheduleStore::open(Some(db.clone())).unwrap();
        store
            .register(
                "s-visible",
                "喝水",
                ReminderTrigger::After { seconds: 60 },
                NOW,
            )
            .unwrap();
        let due = store.claim_due(NOW + 60_000);
        assert_eq!(due.len(), 1);
        let bus = EventBus::new(8);

        publish_delivery(&bus, &sessions, &due[0]);
        // 同一 delivery_key 重放只能是幂等命中，不能再写一条用户历史。
        publish_delivery(&bus, &sessions, &due[0]);

        let snapshot = sessions.load_snapshot("s-visible").unwrap();
        assert_eq!(snapshot.messages.len(), 1);
        assert_eq!(snapshot.messages[0].role(), "system");
        match &snapshot.messages[0] {
            crate::types::Message::System { content, .. } => assert!(content.contains("喝水")),
            other => panic!("提醒必须是系统消息，实际为 {}", other.role()),
        }
        assert!(
            sessions
                .has_client_message("s-visible", &due[0].delivery_key)
                .unwrap(),
            "落库行必须用调度幂等键防止重复投递"
        );

        let independent_session_db = isolated_db().with_file_name("sessions.db");
        let mut independent_sessions =
            crate::persistence::session::SessionManager::new(&independent_session_db);
        independent_sessions.init().unwrap();
        assert!(
            !independent_sessions
                .has_client_message("s-visible", &due[0].delivery_key)
                .unwrap(),
            "另一独立运行不得读到本次投递；其库也不应影响本次计数"
        );
        assert_eq!(snapshot.messages.len(), 1);
    }
}
