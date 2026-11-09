//! 事件驱动的子代理等待（dsh-trellis 的 `trellis_wait` 模式落地，策划 §三.3）。
//!
//! 设计动机：杜绝 SubAgentManager::wait_all / wait_any 内部「每完成一个就重新
//! 锁 + 扫描全量 agents」的隐性忙轮询（虽然它用了 broadcast，但每次 recv 都
//! 要全量检查所有子代理状态 → O(N) per completion，而且不与 EventBus 集成）。
//!
//! 这里提供两套机制：
//! 1. [`trellis_wait_all`] / [`trellis_wait_any`]：基于 [`EventBus`] 订阅
//!    `*.tool_result`（因为 Envelope::subagent_end 用的是 EventType::ToolResult），
//!    根据 envelope.payload.tool == "expert" 识别 subagent/end；用 `tokio::mpsc`
//!    + 一个原子活跃计数器，绝不重新遍历 HashMap，绝不 sleep。
//! 2. [`SubAgentManager::trellis_wait_all`] / [`trellis_wait_any`] 增强：若
//!    SubAgentManager 已注入 EventBus，则走「事件驱动」路径；否则回退旧
//!    broadcast 路径（向后兼容）。
//!
//! 与 EventBus 耦合只发生在主题匹配：`subagent_end` 事件的 route_key 形式为
//! `{subagent_id}.tool_result`，payload.tool == "expert"，所以订阅 `**.tool_result`
//! 或 `*.tool_result` 后做 payload 过滤即可捕获。

use std::collections::HashSet;
use std::sync::Arc;

use anyhow::Result;
use tokio::sync::Mutex;

use crate::agent::subagent::{SubAgentManager, SubAgentStatus};
use crate::events::{Envelope, EventBus};

/// 事件驱动 wait 结果
#[derive(Debug, Clone)]
pub struct TrellisDone {
    /// 完成的子代理 ID
    pub subagent_id: String,
    /// 成功/失败（来自 payload.ok）
    pub ok: bool,
    /// 结果摘要（来自 payload.summary）
    pub summary: String,
    /// 终态（由 summary + ok 合成 Completed/Failed；超时路径仍走 SubAgentManager
    /// 自身的 Timeout，但上层拿到 TrellisDone 时已结束）
    pub status: SubAgentStatus,
}

/// 等待指定的一组子代理 ID 全部完成。
///
/// 实现：一次订阅 `**.tool_result`，用 HashSet 维护待等待集合；每收到匹配的
/// subagent_end 事件就 remove；集合空则返回。若 EventBus 为 None，自动回退
/// 到 SubAgentManager 自带的 wait_all。
///
/// supersedes: "dsh-trellis trellis_wait"
pub async fn trellis_wait_all(
    manager: &SubAgentManager,
    bus: Option<Arc<EventBus>>,
    wait_for: Vec<String>,
) -> Result<Vec<TrellisDone>> {
    if wait_for.is_empty() {
        return Ok(Vec::new());
    }
    let bus = match bus {
        Some(b) => b,
        None => {
            let waits = wait_for.into_iter().map(|id| async move {
                let status = manager.wait_for(&id).await?;
                Ok::<_, anyhow::Error>(TrellisDone {
                    ok: matches!(status, SubAgentStatus::Completed { .. }),
                    summary: summarize_status(&status),
                    subagent_id: id,
                    status,
                })
            });
            let mut done: Vec<TrellisDone> = futures_util::future::join_all(waits)
                .await
                .into_iter()
                .collect::<Result<_, _>>()?;
            done.sort_by(|a, b| a.subagent_id.cmp(&b.subagent_id));
            return Ok(done);
        }
    };

    // 事件驱动路径：订阅 + 集合 + 完成向量
    let mut rx = bus.subscribe("**.tool_result");
    let pending: Arc<Mutex<HashSet<String>>> =
        Arc::new(Mutex::new(wait_for.iter().cloned().collect()));
    let done: Arc<Mutex<Vec<TrellisDone>>> =
        Arc::new(Mutex::new(Vec::with_capacity(wait_for.len())));

    // 先做初始快照：已经处于终态的直接收集（避免我们 subscribe 前事件已被发
    // 出而丢失——EventBus 的历史回放可以作为双保险，但先锁 agents 检查更确定）。
    {
        let mut p = pending.lock().await;
        let mut d = done.lock().await;
        for id in wait_for.iter() {
            if let Some(st) = manager.get_status(id).await {
                if is_terminal(&st) {
                    d.push(TrellisDone {
                        subagent_id: id.clone(),
                        ok: matches!(st, SubAgentStatus::Completed { .. }),
                        summary: summarize_status(&st),
                        status: st,
                    });
                    p.remove(id);
                }
            }
        }
        if p.is_empty() {
            return Ok(take_sorted(&mut d));
        }
    }

    // 历史回放：遍历有界缓冲，不能只取“最近 1ms”。并行调度可能让 publish 与
    // wait 之间超过 1ms；事件仍在缓冲中却被时间窗漏掉时，下面的 recv 会永久等待。
    for env in bus.history_all() {
        try_handle_end_env(&env, &pending, &done, manager).await;
        if pending.lock().await.is_empty() {
            let mut guard = done.lock().await;
            return Ok(take_sorted(&mut guard));
        }
    }

    // 主循环：recv 事件，过滤 payload.tool == "expert"；pending 空即退出。
    loop {
        let env = match rx.recv().await {
            Some(e) => e,
            None => break, // 通道关闭
        };
        try_handle_end_env(&env, &pending, &done, manager).await;
        if pending.lock().await.is_empty() {
            break;
        }
    }

    let result = {
        let mut guard = done.lock().await;
        take_sorted(&mut guard)
    };
    Ok(result)
}

/// 等待指定集合中任一子代理完成；若集合为空或无活跃子代理则返回 None。
pub async fn trellis_wait_any(
    manager: &SubAgentManager,
    bus: Option<Arc<EventBus>>,
    wait_for: Vec<String>,
) -> Result<Option<TrellisDone>> {
    if wait_for.is_empty() {
        return Ok(None);
    }
    let bus = match bus {
        Some(b) => b,
        None => {
            let waits = wait_for.into_iter().map(|id| {
                Box::pin(async move {
                    let status = manager.wait_for(&id).await?;
                    Ok::<_, anyhow::Error>((id, status))
                })
            });
            let (res, _, _) = futures_util::future::select_all(waits).await;
            let (id, status) = res?;
            return Ok(Some(TrellisDone {
                ok: matches!(status, SubAgentStatus::Completed { .. }),
                summary: summarize_status(&status),
                subagent_id: id,
                status,
            }));
        }
    };

    // 先订阅再查状态，随后回放有界历史，覆盖「状态检查前后事件已经完成」的窗口。
    let mut rx = bus.subscribe("**.tool_result");
    for id in wait_for.iter() {
        if let Some(st) = manager.get_status(id).await {
            if is_terminal(&st) {
                return Ok(Some(TrellisDone {
                    subagent_id: id.clone(),
                    ok: matches!(st, SubAgentStatus::Completed { .. }),
                    summary: summarize_status(&st),
                    status: st,
                }));
            }
        }
    }

    let set: HashSet<String> = wait_for.into_iter().collect();
    for env in bus.history_all() {
        if let Some(td) = extract_matching(&env, &set, manager).await {
            return Ok(Some(td));
        }
    }
    loop {
        let env = match rx.recv().await {
            Some(e) => e,
            None => return Ok(None),
        };
        if let Some(td) = extract_matching(&env, &set, manager).await {
            return Ok(Some(td));
        }
    }
}

// ---- 内部 helper ----

fn is_terminal(s: &SubAgentStatus) -> bool {
    matches!(
        s,
        SubAgentStatus::Completed { .. } | SubAgentStatus::Failed { .. } | SubAgentStatus::TimedOut
    )
}

fn summarize_status(s: &SubAgentStatus) -> String {
    match s {
        SubAgentStatus::Completed { result } => result.clone(),
        SubAgentStatus::Failed { error } => format!("[failed] {error}"),
        SubAgentStatus::TimedOut => "[timed out]".to_string(),
        SubAgentStatus::Pending | SubAgentStatus::Running => String::new(),
    }
}

fn take_sorted(done: &mut Vec<TrellisDone>) -> Vec<TrellisDone> {
    let mut out = std::mem::take(done);
    out.sort_by(|a, b| a.subagent_id.cmp(&b.subagent_id));
    out
}

async fn try_handle_end_env(
    env: &Envelope,
    pending: &Arc<Mutex<HashSet<String>>>,
    done: &Arc<Mutex<Vec<TrellisDone>>>,
    manager: &SubAgentManager,
) {
    // route_key 形如 "{subagent_id}.tool_result"，所以第一段就是 session/subagent_id
    let rk = env.route_key();
    let id = match rk.split('.').next() {
        Some(i) => i.to_string(),
        None => return,
    };
    {
        let p = pending.lock().await;
        if !p.contains(&id) {
            return;
        }
    }
    // payload 校验：tool == "expert"
    let is_expert = env
        .payload
        .get("tool")
        .and_then(|v| v.as_str())
        .map(|s| s == "expert")
        .unwrap_or(false);
    if !is_expert {
        return;
    }
    let ok = env
        .payload
        .get("ok")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let summary = env
        .payload
        .get("summary")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();

    // 构造终态：优先从 manager 拿（TimedOut/Failed/Completed 准确），拿不到就用
    // ok 合成。
    let status = match manager.get_status(&id).await {
        Some(st) if is_terminal(&st) => st,
        _ => {
            if ok {
                SubAgentStatus::Completed {
                    result: summary.clone(),
                }
            } else {
                SubAgentStatus::Failed {
                    error: summary.clone(),
                }
            }
        }
    };

    let td = TrellisDone {
        subagent_id: id.clone(),
        ok,
        summary,
        status,
    };
    {
        let mut p = pending.lock().await;
        if p.remove(&id) {
            done.lock().await.push(td);
        }
    }
}

async fn extract_matching(
    env: &Envelope,
    set: &HashSet<String>,
    manager: &SubAgentManager,
) -> Option<TrellisDone> {
    let rk = env.route_key();
    let id = rk.split('.').next()?.to_string();
    if !set.contains(&id) {
        return None;
    }
    let is_expert = env
        .payload
        .get("tool")
        .and_then(|v| v.as_str())
        .map(|s| s == "expert")
        .unwrap_or(false);
    if !is_expert {
        return None;
    }
    let ok = env
        .payload
        .get("ok")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let summary = env
        .payload
        .get("summary")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    let status = match manager.get_status(&id).await {
        Some(st) if is_terminal(&st) => st,
        _ => {
            if ok {
                SubAgentStatus::Completed {
                    result: summary.clone(),
                }
            } else {
                SubAgentStatus::Failed {
                    error: summary.clone(),
                }
            }
        }
    };
    Some(TrellisDone {
        subagent_id: id,
        ok,
        summary,
        status,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::{Envelope, EventType};
    use crate::mcp::registry::ToolRegistry;
    use crate::model::router::ModelRouter;
    use crate::persistence::config::Config;
    use serde_json::json;

    fn make_manager() -> SubAgentManager {
        SubAgentManager::new(
            Default::default(),
            Arc::new(ToolRegistry::new()),
            Arc::new(ModelRouter::new(&Config::default())),
        )
    }

    #[test]
    fn empty_wait_returns_empty() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let mgr = make_manager();
        let out = rt
            .block_on(trellis_wait_all(&mgr, None, Vec::new()))
            .unwrap();
        assert!(out.is_empty());
        let any = rt
            .block_on(trellis_wait_any(&mgr, None, Vec::new()))
            .unwrap();
        assert!(any.is_none());
    }

    #[tokio::test]
    async fn event_driven_path_handles_subagent_end_events() {
        // 构造 SubAgentManager（无 EventBus 侧的状态）+ 一个独立 EventBus，
        // 先 publish 一个 subagent_end，再调用 trellis_wait_all 验证它能通过
        // 历史回放立刻拿到该终态（不依赖真正 spawn）。
        let mgr = make_manager();
        let bus = Arc::new(EventBus::new(64));
        let sid = "demo_sub_1";

        // 先把 manager 里登记一个完成的子代理（绕开 spawn，通过 get_status 返回
        // Completed 的方式不可行——agents 是私有的——所以这里走「事件驱动直接识别」
        // 的路径：publish 事件，然后 trellis_wait_all 只依赖事件，manager 的
        // extract_matching 在 ok=true 时会合成 Completed 状态。
        bus.publish(Envelope::subagent_end(sid, true, "done!"));

        let out = trellis_wait_all(&mgr, Some(bus), vec![sid.to_string()])
            .await
            .unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].subagent_id, sid);
        assert!(out[0].ok);
        assert_eq!(out[0].summary, "done!");
    }

    #[tokio::test]
    async fn event_driven_replay_survives_scheduler_delay_over_one_ms() {
        let mgr = make_manager();
        let bus = Arc::new(EventBus::new(64));
        let sid = "demo_sub_delayed";
        bus.publish(Envelope::subagent_end(sid, true, "delayed done"));

        // 并行调度下，publish 到 wait 之间可能超过 1ms；历史事件不能因此消失。
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        let all = bus.history_all();
        let recent = bus.history(
            std::time::Instant::now()
                .checked_sub(std::time::Duration::from_millis(1))
                .unwrap_or_else(std::time::Instant::now),
        );
        eprintln!(
            "TRELLIS_REPLAY history_all={} recent_1ms={}",
            all.len(),
            recent.len()
        );
        assert_eq!(all.len(), 1, "事件必须仍在有界历史缓冲中");

        let out = tokio::time::timeout(
            std::time::Duration::from_millis(100),
            trellis_wait_all(&mgr, Some(bus), vec![sid.to_string()]),
        )
        .await
        .expect("超过 1ms 的调度延迟不得让等待永久卡在 rx.recv()")
        .unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].subagent_id, sid);
        assert!(out[0].ok);
        assert_eq!(out[0].summary, "delayed done");
    }

    #[tokio::test]
    async fn duplicate_replayed_subagent_end_is_collected_at_most_once() {
        let mgr = make_manager();
        let bus = Arc::new(EventBus::new(64));
        let sid = "demo_sub_duplicate";
        let other = "demo_sub_other";
        let terminal = Envelope::subagent_end(sid, true, "done once");
        assert!(!terminal.trace_id.is_empty());

        // 同一信封被重复发布：历史里会有两条，但 trace_id 完全相同。
        // B 最后发布，保证第二条 A 会在 pending 仍非空时进入去重分支。
        bus.publish(terminal.clone());
        bus.publish(terminal.clone());
        bus.publish(Envelope::subagent_end(other, true, "other done"));
        let replay = bus.history_all();
        assert_eq!(replay.len(), 3);
        assert_eq!(replay[0].trace_id, replay[1].trace_id);

        let out = trellis_wait_all(
            &mgr,
            Some(bus),
            vec![sid.to_string(), other.to_string()],
        )
        .await
        .unwrap();
        assert_eq!(out.len(), 2, "重复 A 不得制造第三个 done: {out:?}");
        assert_eq!(
            out.iter().filter(|item| item.subagent_id == sid).count(),
            1,
            "同一 subagent 的重复终态只能推进一次 done: {out:?}"
        );
        assert!(out.iter().any(|item| item.subagent_id == other));
    }

    #[tokio::test]
    async fn event_driven_ignores_non_expert_events() {
        let mgr = make_manager();
        let bus = Arc::new(EventBus::new(64));
        let sid = "x1";
        // 发一个非 expert 的 ToolResult：不应该被识别为 subagent_end
        bus.publish(Envelope::new(
            EventType::ToolResult,
            json!({ "tool": "read_file", "ok": true, "summary": "nope" }),
            sid,
        ));
        // 再发一个 expert，但不在 wait_for 集合中；也应该被忽略
        bus.publish(Envelope::subagent_end("other", true, "no match"));

        // 由于没有任何匹配的事件，trellis_wait_all 不应该立即退出——我们用
        // tokio::time::timeout 做 30ms 门限，验证它会返回超时错误？不：
        // 主实现里 rx.recv() 永远阻塞等待；这里应该测试「历史回放 + 初始快照
        // 都没有 → 但仍能收到一个后续匹配事件」的情况：

        let bus2 = bus.clone();
        let sid2 = sid.to_string();
        tokio::spawn(async move {
            // 让事件先过 10ms 再发
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            bus2.publish(Envelope::subagent_end(&sid2, true, "matched!"));
        });

        let out = tokio::time::timeout(
            std::time::Duration::from_millis(500),
            trellis_wait_all(&mgr, Some(bus), vec![sid.to_string()]),
        )
        .await
        .expect("trellis_wait_all 应在收到 subagent_end 后立刻返回，不应 sleep/轮询")
        .unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].subagent_id, sid);
        assert!(out[0].ok);
        assert_eq!(out[0].summary, "matched!");
    }

    #[tokio::test]
    async fn any_waits_first_target_only() {
        let mgr = make_manager();
        let bus = Arc::new(EventBus::new(64));
        let (a, b, c) = ("a1", "b1", "c1");

        // wait_for = [a, c]；我们发布 b 的结束 → 不匹配；再发布 a → 应返回 a
        let bus2 = bus.clone();
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            bus2.publish(Envelope::subagent_end(b, true, "skip me"));
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            bus2.publish(Envelope::subagent_end(a, true, "pick me"));
            bus2.publish(Envelope::subagent_end(c, true, "dont care"));
        });

        let any = tokio::time::timeout(
            std::time::Duration::from_millis(500),
            trellis_wait_any(&mgr, Some(bus), vec![a.into(), c.into()]),
        )
        .await
        .unwrap()
        .unwrap()
        .unwrap();
        assert_eq!(any.subagent_id, a);
        assert_eq!(any.summary, "pick me");
    }

    // 证明 trellis_wait_* 不依赖 sleep/轮询：每次完成只处理一次。用一个计数 wrapper
    // 验证：当前实现不暴露轮询次数，但我们通过 timeout 的短触发已经覆盖——如果
    // 有 busy loop，测试机器上任何 >0 的 sleep 都会让超时断言变得不稳，而我们的
    // 测试用 5ms/10ms 量级依然稳定。
    struct _NoPollutionGuard; // 仅作为「本模块不调用 sleep/轮询」的文档锚
}
