//! 事件总线（EventBus）
//!
//! 主题订阅 + 通配匹配 + 历史回放缓冲（LRU，上限可配，默认 2000）。
//! 路由键取自 [`Envelope::route_key`]（`{session}.{type}`），
//! 订阅模式用 `.` 分段，支持单段通配 `*` 与多段通配 `**`。

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use tokio::sync::mpsc;

use crate::events::envelope::{Envelope, EventType};
use tracing::warn;

/// 回放缓冲默认上限
pub const DEFAULT_HISTORY_CAPACITY: usize = 2000;

/// 单个订阅者事件缓冲上限（有界：提供反压，防止慢消费者拖垮发布方内存）
pub const SUBSCRIBER_BUFFER_CAPACITY: usize = 1024;

/// 每个慢订阅者最多排队等待补送的终态帧数。
///
/// 每个订阅者最多一个异步补送任务，队列本身有界；不同订阅者分别计算额度。
/// 达到上限后新终态帧会被丢弃，但必须同时增加 `dropped` / `terminal_lost` 并 warn。
pub const MAX_TERMINAL_RESENDS_IN_FLIGHT: usize = 64;

/// 单个订阅者的终态补送队列与 worker 状态。
#[derive(Debug, Default)]
struct PendingTerminalState {
    queue: VecDeque<Envelope>,
    worker_running: bool,
}

#[derive(Debug)]
struct Subscriber {
    tx: mpsc::Sender<Envelope>,
    pending: Mutex<PendingTerminalState>,
}

/// 事件总线
#[derive(Debug, Clone)]
pub struct EventBus {
    /// 历史回放缓冲（信封与发布时刻在同一锁内成对写入，杜绝回放错位）
    history: Arc<Mutex<VecDeque<(Envelope, Instant)>>>,
    /// 主题 → 订阅者列表（有界主通道 + 每订阅者有界终态补送队列）
    subs: Arc<Mutex<HashMap<String, Vec<Arc<Subscriber>>>>>,
    /// 因订阅者缓冲满或终态补送队列满而丢弃的事件总数（可观测性）
    dropped: Arc<AtomicU64>,
    /// 已接受但尚未送入订阅者主通道的终态帧总数（跨订阅者 gauge）
    terminal_resends: Arc<AtomicU64>,
    /// 因终态补送队列满 / 无运行时而明确放弃的终态帧数
    terminal_lost: Arc<AtomicU64>,
    /// 回放缓冲上限
    capacity: usize,
}

impl EventBus {
    /// 创建总线（指定回放缓冲上限）
    pub fn new(capacity: usize) -> Self {
        let cap = capacity.max(1);
        Self {
            history: Arc::new(Mutex::new(VecDeque::with_capacity(cap))),
            subs: Arc::new(Mutex::new(HashMap::new())),
            dropped: Arc::new(AtomicU64::new(0)),
            terminal_resends: Arc::new(AtomicU64::new(0)),
            terminal_lost: Arc::new(AtomicU64::new(0)),
            capacity: cap,
        }
    }

    /// 订阅主题，返回事件接收端
    ///
    /// `topic` 支持通配：`agent.*` 匹配 `agent.x`，`ws.**` 匹配 `ws.s1.tool_call`，
    /// `**` 匹配任意事件。
    pub fn subscribe(&self, topic: &str) -> mpsc::Receiver<Envelope> {
        let (tx, rx) = mpsc::channel(SUBSCRIBER_BUFFER_CAPACITY);
        self.subs
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .entry(topic.to_string())
            .or_default()
            .push(Arc::new(Subscriber {
                tx,
                pending: Mutex::new(PendingTerminalState::default()),
            }));
        rx
    }

    /// 发布事件：写入历史回放缓冲并分发给所有匹配订阅者
    pub fn publish(&self, env: Envelope) {
        // 1) 历史回放缓冲（与发布时刻同步入队，超容量 LRU 裁剪最旧）
        {
            let mut h = self.history.lock().unwrap_or_else(|e| e.into_inner());
            h.push_back((env.clone(), Instant::now()));
            while h.len() > self.capacity {
                h.pop_front();
            }
        }

        // 2) 收集匹配订阅者（持锁期间仅克隆 Arc，发送在锁外进行）
        let route = env.route_key();
        let mut targets: Vec<Arc<Subscriber>> = Vec::new();
        {
            let subs = self.subs.lock().unwrap_or_else(|e| e.into_inner());
            for (pattern, senders) in subs.iter() {
                if Self::match_topic(pattern, &route) {
                    targets.extend(senders.iter().cloned());
                }
            }
        }

        // 3) 分发（缓冲满则丢弃并计数；已断开的订阅者顺手摘除）
        //
        // 为什么区分 Full / Closed：原实现把两种失败都计入「丢弃」，而断连的僵尸 sender
        // 又从不摘除 —— 重连次数越多，`subs` 越长、每次 publish 的扇出成本越高，
        // 丢弃计数也被污染，真正的「慢消费者丢帧」反而查不出来（真机 2026-10-24 排查受此拖累）。
        let mut closed = 0usize;
        for subscriber in targets {
            let tx = &subscriber.tx;
            match tx.try_send(env.clone()) {
                Ok(_) => {}
                Err(mpsc::error::TrySendError::Full(rejected)) => {
                    // 终态帧（Error / Done）是客户端唯一的「本轮结束」证据：
                    // 缓冲满时丢弃会让界面永远停在流式中（真机表现为只收到心跳、
                    // 无声卡死）。这里改为异步排队，等订阅者腾出空间后补送，
                    // 绝不静默丢终态。非终态继续按反压策略丢弃并计数。
                    if Self::is_terminal(&rejected) {
                        self.enqueue_terminal(&subscriber, rejected, &route);
                        continue;
                    }
                    self.dropped.fetch_add(1, Ordering::Relaxed);
                    warn!(
                        route = route,
                        "事件订阅者缓冲已满，丢弃事件（慢消费者）—— 客户端可能丢失终态帧"
                    );
                }
                Err(mpsc::error::TrySendError::Closed(_)) => {
                    closed += 1;
                }
            }
        }
        if closed > 0 {
            let mut subs = self.subs.lock().unwrap_or_else(|e| e.into_inner());
            subs.retain(|_, senders| {
                senders.retain(|subscriber| !subscriber.tx.is_closed());
                !senders.is_empty()
            });
        }
    }

    /// 终态帧进入每订阅者有界补送队列；不阻塞 publish。
    fn enqueue_terminal(&self, subscriber: &Arc<Subscriber>, env: Envelope, route: &str) {
        let mut pending = subscriber.pending.lock().unwrap_or_else(|e| e.into_inner());
        let duplicate = pending
            .queue
            .iter()
            .any(|queued| Self::same_turn_terminal(queued, &env));
        if duplicate {
            // 重试/取消路径可能重复发布同一轮 Done/Error。只合并待送队列中的重复项；
            // 已进入主通道的帧无法撤回，也不为了去重增加无界状态。
            return;
        }
        if pending.queue.len() >= MAX_TERMINAL_RESENDS_IN_FLIGHT {
            self.dropped.fetch_add(1, Ordering::Relaxed);
            self.terminal_lost.fetch_add(1, Ordering::Relaxed);
            warn!(
                route,
                session = %env.session,
                event_type = env.r#type.as_str(),
                limit = MAX_TERMINAL_RESENDS_IN_FLIGHT,
                dropped_events = self.dropped.load(Ordering::Relaxed),
                terminal_lost = self.terminal_lost.load(Ordering::Relaxed),
                "慢消费者终态补送队列已满，明确丢弃终态帧；客户端可能停留在运行态"
            );
            return;
        }
        pending.queue.push_back(env.clone());
        self.terminal_resends.fetch_add(1, Ordering::AcqRel);
        if pending.worker_running {
            return;
        }

        let Ok(handle) = tokio::runtime::Handle::try_current() else {
            pending.queue.pop_back();
            self.terminal_resends.fetch_sub(1, Ordering::AcqRel);
            self.dropped.fetch_add(1, Ordering::Relaxed);
            self.terminal_lost.fetch_add(1, Ordering::Relaxed);
            warn!(
                route,
                session = %env.session,
                "订阅者缓冲已满且无 Tokio 运行时，终态帧无法排队补送，已计入 terminal_lost"
            );
            return;
        };

        pending.worker_running = true;
        let subscriber = Arc::clone(subscriber);
        let counter = Arc::clone(&self.terminal_resends);
        let dropped = Arc::clone(&self.dropped);
        let terminal_lost = Arc::clone(&self.terminal_lost);
        handle.spawn(async move {
            loop {
                // 锁只覆盖同步出队；guard 必须在任何 await 之前离开作用域。
                let next = {
                    let mut pending = subscriber.pending.lock().unwrap_or_else(|e| e.into_inner());
                    match pending.queue.pop_front() {
                        Some(env) => Some(env),
                        None => {
                            // 持锁标记空闲：后续 enqueue 看到 false 后会启动新 worker，
                            // 不会出现「队列有帧但没有任务」的竞态。
                            pending.worker_running = false;
                            None
                        }
                    }
                };
                let Some(env) = next else { break };

                // 断开后 send 返回 Err；队列中剩余终态帧不再可能送达，必须计入
                // terminal_lost 并清空，不能留下永不释放的队列和 worker 计数。
                if subscriber.tx.send(env).await.is_err() {
                    Self::fail_pending_terminals(
                        &subscriber,
                        &counter,
                        &dropped,
                        &terminal_lost,
                        1,
                    );
                    break;
                }
                counter.fetch_sub(1, Ordering::AcqRel);
            }
        });
    }

    fn fail_pending_terminals(
        subscriber: &Arc<Subscriber>,
        counter: &AtomicU64,
        dropped: &AtomicU64,
        terminal_lost: &AtomicU64,
        failed_in_flight: u64,
    ) {
        let mut pending = subscriber.pending.lock().unwrap_or_else(|e| e.into_inner());
        let queued = pending.queue.len() as u64;
        let lost = queued + failed_in_flight;
        pending.queue.clear();
        pending.worker_running = false;
        counter.fetch_sub(lost, Ordering::AcqRel);
        dropped.fetch_add(lost, Ordering::Relaxed);
        terminal_lost.fetch_add(lost, Ordering::Relaxed);
        warn!(
            queued_lost = lost,
            terminal_lost = terminal_lost.load(Ordering::Relaxed),
            "慢消费者已断开，待补送终态帧无法投递并已明确计数"
        );
    }

    /// 同一轮的重复终态帧合并键。所有出现的稳定标识都必须一致；任一侧多出
    /// attempt/reason/code 等区分字段时也不合并，避免误吞不同重试或不同结局的终态。
    fn same_turn_terminal(a: &Envelope, b: &Envelope) -> bool {
        if a.r#type != b.r#type || a.session != b.session {
            return false;
        }
        const ID_KEYS: &[&str] = &[
            "task_id",
            "turn_id",
            "run_id",
            "clientRequestId",
            "client_request_id",
        ];
        const DIFFERENTIATORS: &[&str] = &["attempt", "reason", "code"];
        let mut identified = false;
        for key in ID_KEYS {
            let av = a.payload.get(*key);
            let bv = b.payload.get(*key);
            if av.is_some() || bv.is_some() {
                if av != bv {
                    return false;
                }
                identified = true;
            }
        }
        if !identified {
            return false;
        }
        DIFFERENTIATORS.iter().all(|key| {
            let av = a.payload.get(*key);
            let bv = b.payload.get(*key);
            av.is_none() && bv.is_none() || av == bv
        })
    }

    /// 因订阅者缓冲满而累计丢弃的事件数（可观测性 / 反压告警）
    pub fn dropped_events(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }

    /// 明确放弃的终态帧数（队列满、无运行时或订阅者断开时未送达的待补送帧）。
    pub fn terminal_lost_events(&self) -> u64 {
        self.terminal_lost.load(Ordering::Relaxed)
    }

    /// 当前已排队、尚未送入订阅者主通道的终态帧数。
    pub fn pending_terminal_resends(&self) -> u64 {
        self.terminal_resends.load(Ordering::Acquire)
    }

    /// 可观测性快照（供 `doctor.status` 暴露；**不新增 RPC 方法**）。
    ///
    /// 为什么需要：丢帧 / 终态丢失此前只写 `warn` 日志与原子计数，没有任何 RPC 能读到，
    /// 长稳运行下「界面卡在流式中」无法从外部归因。这里把**已有的**计数与容量常量
    /// 一次性吐出来，不新造指标。
    pub fn observability_snapshot(&self) -> serde_json::Value {
        let subscribers: usize = self
            .subs
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .values()
            .map(|senders| senders.len())
            .sum();
        let history_len = self.history.lock().unwrap_or_else(|e| e.into_inner()).len();
        serde_json::json!({
            "droppedEvents": self.dropped_events(),
            "terminalLostEvents": self.terminal_lost_events(),
            "pendingTerminalResends": self.pending_terminal_resends(),
            "subscribers": subscribers,
            "historyLen": history_len,
            "historyCapacity": self.capacity,
            "subscriberBufferCapacity": SUBSCRIBER_BUFFER_CAPACITY,
            "maxTerminalResendsInFlight": MAX_TERMINAL_RESENDS_IN_FLIGHT,
        })
    }

    /// 是否为「回合终态」事件：客户端据此结束流式渲染。
    ///
    /// 只有 Error / Done 属于终态；Thinking / Text / Progress 等中间帧丢失可接受，
    /// 但终态帧丢失会让界面永久停在流式中，因此两者采用不同的投递保证。
    pub fn is_terminal(env: &Envelope) -> bool {
        matches!(env.r#type, EventType::Error | EventType::Done)
    }

    /// 回放 `since` 之后发布的事件（断线重连补全）
    pub fn history(&self, since: Instant) -> Vec<Envelope> {
        let h = self.history.lock().unwrap_or_else(|e| e.into_inner());
        h.iter()
            .filter(|(_, published_at)| *published_at >= since)
            .map(|(envelope, _)| envelope.clone())
            .collect()
    }

    /// 缓冲里保留的全部事件（最旧在前，最多 `capacity` 条）。
    ///
    /// 为什么需要它：`history(since)` 的时间基准是 `std::time::Instant`，在 Windows 上
    /// 锚点取自开机计时 —— `Instant::now() - 24h` 在开机不足 24h 时直接**下溢**，
    /// 调用方若把 `None` 回退成 `now`，过滤结果就是空集（真机 2026-10-24 实测：
    /// 编排对账恒返回空 `runs`，卡片永远收敛不了）。需要「整个缓冲」时用这里，
    /// 再按 `Envelope::ts`（墙钟）过滤，就不会被开机时长截断。
    pub fn history_all(&self) -> Vec<Envelope> {
        let h = self.history.lock().unwrap_or_else(|e| e.into_inner());
        h.iter().map(|(envelope, _)| envelope.clone()).collect()
    }

    /// 主题通配匹配
    ///
    /// 模式用 `.` 分段：`*` 匹配单段，`**` 匹配零或多段（可置于任意位置）。
    /// 订阅模式在前，事件路由键在后。
    pub fn match_topic(pattern: &str, topic: &str) -> bool {
        let p: Vec<&str> = pattern.split('.').collect();
        let t: Vec<&str> = topic.split('.').collect();

        fn go(pi: usize, ti: usize, p: &[&str], t: &[&str]) -> bool {
            if pi == p.len() && ti == t.len() {
                return true;
            }
            if pi == p.len() {
                return false; // 模式耗尽但主题仍有剩余段（无尾部 **）
            }
            match p[pi] {
                "**" => {
                    // 零段匹配：跳过 ** 看后续是否对齐
                    if go(pi + 1, ti, p, t) {
                        return true;
                    }
                    // 一段匹配：消耗一个主题段继续
                    if ti < t.len() {
                        return go(pi, ti + 1, p, t);
                    }
                    false
                }
                "*" => {
                    if ti < t.len() {
                        go(pi + 1, ti + 1, p, t)
                    } else {
                        false
                    }
                }
                seg => {
                    if ti < t.len() && t[ti] == seg {
                        go(pi + 1, ti + 1, p, t)
                    } else {
                        false
                    }
                }
            }
        }

        go(0, 0, &p, &t)
    }
}

impl Default for EventBus {
    fn default() -> Self {
        Self::new(DEFAULT_HISTORY_CAPACITY)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::envelope::EventType;
    use serde_json::json;
    use std::time::Duration;

    fn env(session: &str, ty: EventType) -> Envelope {
        Envelope::new(ty, json!({}), session)
    }

    fn terminal_for_turn(session: &str, task_id: &str, ty: EventType) -> Envelope {
        Envelope::new(ty, json!({"task_id": task_id, "terminal": true}), session)
    }

    async fn wait_terminal_lost(bus: &EventBus, expected: u64) {
        tokio::time::timeout(Duration::from_secs(2), async {
            while bus.terminal_lost_events() < expected {
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect("断开后的待补送终态帧必须计入 terminal_lost");
        assert_eq!(bus.terminal_lost_events(), expected);
        assert_eq!(bus.pending_terminal_resends(), 0);
    }

    // ---- E3 通配匹配 ----

    #[test]
    fn test_e3_topic_match_exact() {
        assert!(EventBus::match_topic("agent.foo", "agent.foo"));
        assert!(!EventBus::match_topic("agent.foo", "agent.bar"));
    }

    #[test]
    fn test_e3_topic_match_single_wildcard() {
        assert!(EventBus::match_topic("agent.*", "agent.foo"));
        assert!(!EventBus::match_topic("agent.*", "agent.foo.bar"));
        assert!(!EventBus::match_topic("agent.*", "ws.foo"));
    }

    #[test]
    fn test_e3_topic_match_double_wildcard() {
        assert!(EventBus::match_topic("ws.**", "ws.s1.tool_call"));
        assert!(EventBus::match_topic("ws.**", "ws.s1"));
        assert!(EventBus::match_topic("**", "anything.here.now"));
        assert!(EventBus::match_topic("**", "x"));
    }

    #[test]
    fn test_e3_topic_no_match() {
        assert!(!EventBus::match_topic("agent.*", "ws.foo"));
        assert!(!EventBus::match_topic("ws.s1.*", "ws.s2.tool_call"));
        assert!(!EventBus::match_topic("a.b.c", "a.b"));
    }

    // ---- E4 历史回放 / 订阅分发 ----

    #[test]
    fn test_subscribe_and_publish() {
        let bus = EventBus::default();
        let mut rx = bus.subscribe("core.*");
        bus.publish(env("core", EventType::Status));
        let got = rx.try_recv().expect("应收到事件");
        assert_eq!(got.session, "core");
        assert_eq!(got.r#type, EventType::Status);
    }

    /// 断连订阅者：不计入「慢消费者丢帧」，且会被从订阅表摘除（防僵尸 sender 累积）。
    #[test]
    fn test_closed_subscriber_pruned_without_counting_as_drop() {
        let bus = EventBus::default();
        let rx = bus.subscribe("**");
        drop(rx);
        bus.publish(env("s", EventType::Progress));
        assert_eq!(bus.dropped_events(), 0, "断连订阅者不得计为慢消费者丢帧");
        let sender_count: usize = bus
            .subs
            .lock()
            .unwrap()
            .values()
            .map(|senders| senders.len())
            .sum();
        assert_eq!(sender_count, 0, "已断开的 sender 必须被摘除");
        bus.publish(env("s", EventType::Progress));
        assert_eq!(bus.dropped_events(), 0);
    }

    #[test]
    fn test_wildcard_star_pair_receives_all() {
        // 路由键为 `{session}.{type}`（两段），单段通配需逐位使用 `*`
        let bus = EventBus::default();
        let mut rx = bus.subscribe("*.*");
        bus.publish(env("a", EventType::Thinking));
        bus.publish(env("b", EventType::Done));
        assert!(rx.try_recv().is_ok());
        assert!(rx.try_recv().is_ok());
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn test_double_wildcard_receives_all() {
        let bus = EventBus::default();
        let mut rx = bus.subscribe("**");
        bus.publish(env("ws.s1", EventType::ToolCall));
        bus.publish(env("agent", EventType::Progress));
        assert!(rx.try_recv().is_ok());
        assert!(rx.try_recv().is_ok());
    }

    #[test]
    fn test_specific_subscriber_not_receives_other() {
        // 订阅 ws.s1 会话全事件；route_key = ws.s1.status（三段）
        let bus = EventBus::default();
        let mut rx = bus.subscribe("ws.s1.*");
        bus.publish(env("agent", EventType::Status)); // route: agent.status → 不匹配
        assert!(rx.try_recv().is_err());
        bus.publish(env("ws.s1", EventType::Status)); // route: ws.s1.status → 匹配
        assert!(rx.try_recv().is_ok());
    }

    #[test]
    fn test_multiple_subscribers_same_topic() {
        let bus = EventBus::default();
        let mut r1 = bus.subscribe("core.*");
        let mut r2 = bus.subscribe("core.*");
        bus.publish(env("core", EventType::Done));
        assert!(r1.try_recv().is_ok());
        assert!(r2.try_recv().is_ok());
    }

    #[test]
    fn test_publish_no_subscribers_no_panic() {
        let bus = EventBus::default();
        bus.publish(env("core", EventType::Error)); // 无订阅者，不应 panic
    }

    /// 终态帧在订阅者缓冲满时不得丢弃：这是「失败必须被看见」的最后一道保证。
    /// 旧实现用 `try_send`，满即丢 —— 客户端只会看到心跳，界面永远停在流式中。
    #[tokio::test]
    async fn terminal_error_survives_full_subscriber_buffer() {
        let bus = EventBus::default();
        let mut rx = bus.subscribe("**");
        // 精确填满订阅者缓冲（不读走任何一条）。
        for i in 0..SUBSCRIBER_BUFFER_CAPACITY {
            bus.publish(env(&format!("s{i}"), EventType::Progress));
        }
        assert_eq!(bus.dropped_events(), 0, "填满阶段不应丢帧");

        bus.publish(env("terminal", EventType::Error));
        let got_error = tokio::time::timeout(Duration::from_secs(2), async {
            while let Some(envelope) = rx.recv().await {
                if envelope.r#type == EventType::Error {
                    return true;
                }
            }
            false
        })
        .await
        .expect("终态帧必须在订阅者腾出空间后补送，而不是被丢弃");
        assert!(got_error, "必须收到 Error 终态帧");
        assert_eq!(bus.dropped_events(), 0, "终态帧不得计入丢弃");
    }

    /// 终态补送队列是**每订阅者有界**的，且每个订阅者最多一个 worker。
    /// 慢消费者永不 drain 时，超出容量的终态帧必须明确计入 dropped/terminal_lost。
    #[tokio::test]
    async fn terminal_resend_tasks_are_bounded_under_persistent_backpressure() {
        let bus = EventBus::default();
        let _rx = bus.subscribe("**"); // 持有但不读走 → 订阅者缓冲永满
        for _ in 0..SUBSCRIBER_BUFFER_CAPACITY {
            bus.publish(env("filler", EventType::Progress));
        }
        let overflow = 40usize;
        for i in 0..(MAX_TERMINAL_RESENDS_IN_FLIGHT + overflow) {
            bus.publish(terminal_for_turn(
                "s",
                &format!("term{i}"),
                EventType::Error,
            ));
        }
        let pending = bus.pending_terminal_resends() as usize;
        assert_eq!(pending, MAX_TERMINAL_RESENDS_IN_FLIGHT);
        assert_eq!(bus.terminal_lost_events(), overflow as u64);
        assert_eq!(bus.dropped_events(), overflow as u64);

        let workers: usize = bus
            .subs
            .lock()
            .unwrap()
            .values()
            .flatten()
            .filter(|subscriber| subscriber.pending.lock().unwrap().worker_running)
            .count();
        assert_eq!(workers, 1, "同一慢订阅者只能有一个补送任务");
    }

    #[tokio::test]
    async fn disconnected_slow_subscriber_releases_queue_and_reports_terminal_loss() {
        let bus = EventBus::default();
        let rx = bus.subscribe("**");
        for _ in 0..SUBSCRIBER_BUFFER_CAPACITY {
            bus.publish(env("filler", EventType::Progress));
        }
        for i in 0..8 {
            bus.publish(terminal_for_turn(
                "s",
                &format!("disconnect-{i}"),
                EventType::Error,
            ));
        }
        assert_eq!(bus.pending_terminal_resends(), 8);
        drop(rx);
        wait_terminal_lost(&bus, 8).await;
        assert_eq!(bus.dropped_events(), 8);
    }

    #[tokio::test]
    async fn duplicate_terminal_frames_for_same_turn_do_not_accumulate() {
        let bus = EventBus::default();
        let _rx = bus.subscribe("**");
        for _ in 0..SUBSCRIBER_BUFFER_CAPACITY {
            bus.publish(env("filler", EventType::Progress));
        }
        for _ in 0..10 {
            bus.publish(terminal_for_turn("s", "same-turn", EventType::Done));
        }
        bus.publish(terminal_for_turn("s", "other-turn", EventType::Done));
        assert_eq!(bus.pending_terminal_resends(), 2);
        assert_eq!(bus.terminal_lost_events(), 0);
        assert_eq!(bus.dropped_events(), 0);
    }

    #[tokio::test]
    async fn terminal_worker_drains_and_can_be_reused_after_backpressure_clears() {
        let bus = EventBus::default();
        let mut rx = bus.subscribe("**");
        for _ in 0..SUBSCRIBER_BUFFER_CAPACITY {
            bus.publish(env("filler", EventType::Progress));
        }
        bus.publish(terminal_for_turn("s", "first", EventType::Done));
        assert_eq!(bus.pending_terminal_resends(), 1);

        let first = tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                if let Ok(envelope) = rx.try_recv() {
                    if envelope.payload["task_id"] == "first" {
                        break;
                    }
                }
                tokio::task::yield_now().await;
            }
        })
        .await;
        assert!(first.is_ok(), "消费者 drain 后第一个终态必须补送成功");
        tokio::time::timeout(Duration::from_secs(2), async {
            while bus.pending_terminal_resends() != 0 {
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect("补送计数应在发送完成后归零");

        // 等 worker 标记空闲，再制造一次满缓冲并发布新终态；若 worker_running
        // 卡在 true，新帧会永久躺在队列里，本测试超时失败。
        tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                let idle = bus
                    .subs
                    .lock()
                    .unwrap()
                    .values()
                    .flatten()
                    .all(|s| !s.pending.lock().unwrap().worker_running);
                if idle {
                    break;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect("worker 应在队列清空后标记空闲");

        // 清空主通道并再次填满，确保第二次终态也必须走补送路径。
        while rx.try_recv().is_ok() {}
        for _ in 0..SUBSCRIBER_BUFFER_CAPACITY {
            bus.publish(env("filler2", EventType::Progress));
        }
        bus.publish(terminal_for_turn("s", "second", EventType::Error));
        let second = tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                if let Ok(envelope) = rx.try_recv() {
                    if envelope.payload["task_id"] == "second" {
                        break;
                    }
                }
                tokio::task::yield_now().await;
            }
        })
        .await;
        assert!(second.is_ok(), "空闲后的新终态必须能再次启动补送 worker");
        assert_eq!(bus.terminal_lost_events(), 0);
    }

    #[tokio::test]
    async fn terminal_queue_capacity_is_per_subscriber() {
        let bus = EventBus::default();
        let _rx1 = bus.subscribe("**");
        let _rx2 = bus.subscribe("**");
        // 两个订阅者的主通道分别填满；同一 publish 会分别尝试入各自队列。
        for _ in 0..SUBSCRIBER_BUFFER_CAPACITY {
            bus.publish(env("filler", EventType::Progress));
        }
        for i in 0..MAX_TERMINAL_RESENDS_IN_FLIGHT {
            bus.publish(terminal_for_turn(
                "s",
                &format!("per-sub-{i}"),
                EventType::Error,
            ));
        }
        assert_eq!(
            bus.pending_terminal_resends(),
            (MAX_TERMINAL_RESENDS_IN_FLIGHT * 2) as u64
        );
        assert_eq!(bus.terminal_lost_events(), 0);
    }

    /// 非终态帧仍遵循反压策略：缓冲满时丢弃并计数（不能因为终态保送而失去告警）。
    #[tokio::test]
    async fn non_terminal_frames_still_drop_under_backpressure() {
        let bus = EventBus::default();
        let _rx = bus.subscribe("**");
        for i in 0..SUBSCRIBER_BUFFER_CAPACITY {
            bus.publish(env(&format!("s{i}"), EventType::Progress));
        }
        bus.publish(env("progress-overflow", EventType::Progress));
        assert_eq!(bus.dropped_events(), 1, "缓冲满时非终态帧必须计入丢弃");
    }

    #[test]
    fn test_history_replay_since() {
        let bus = EventBus::default();
        // since 之前发布 2 条
        bus.publish(env("core", EventType::Thinking));
        bus.publish(env("core", EventType::Thinking));
        let since = Instant::now();
        std::thread::sleep(Duration::from_millis(5));
        // since 之后发布 3 条
        bus.publish(env("core", EventType::Status));
        bus.publish(env("core", EventType::Progress));
        bus.publish(env("ws.s1", EventType::ToolCall));

        let replayed = bus.history(since);
        assert_eq!(replayed.len(), 3);
        assert!(replayed.iter().all(|e| e.ts.timestamp() >= 0));
    }

    // ---- E5 回放缓冲上限 ----

    #[test]
    fn concurrent_history_writes_keep_envelope_and_timestamp_pairs() {
        let bus = std::sync::Arc::new(EventBus::new(64));
        let mut workers = Vec::new();
        for worker in 0..4 {
            let bus = bus.clone();
            workers.push(std::thread::spawn(move || {
                for i in 0..8 {
                    bus.publish(env(&format!("worker-{worker}-{i}"), EventType::Progress));
                }
            }));
        }
        for worker in workers {
            worker.join().expect("并发发布不得 panic");
        }
        let all = bus.history_all();
        assert_eq!(all.len(), 32);
        let unique: std::collections::BTreeSet<String> =
            all.into_iter().map(|envelope| envelope.session).collect();
        assert_eq!(unique.len(), 32, "信封与时间错位不得吞掉事件");
    }

    #[test]
    fn test_history_capacity_trim() {
        let bus = EventBus::new(5); // 小容量便于测试
        let since = Instant::now();
        for i in 0..10u32 {
            bus.publish(env(&format!("s{i}"), EventType::Status));
        }
        let retained = bus.history(since);
        assert_eq!(retained.len(), 5, "超出容量应裁剪为 5 条");
        // 最旧（s0..s4）应被丢弃，仅保留 s5..s9
        assert_eq!(retained[0].session, "s5");
        assert_eq!(retained[4].session, "s9");
    }

    #[test]
    fn test_mode_changed_builder_published() {
        let bus = EventBus::default();
        let mut rx = bus.subscribe("**");
        let since = Instant::now();
        bus.publish(Envelope::mode_changed("core", "agent", "bloom"));
        let got = rx.try_recv().expect("应收到 mode.changed");
        assert_eq!(got.payload["kind"], "mode.changed");
        assert_eq!(got.payload["from"], "agent");
        assert_eq!(got.payload["to"], "bloom");
        assert_eq!(bus.history(since).len(), 1);
    }
}
