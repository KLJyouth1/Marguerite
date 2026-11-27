//! `mouse.cluster` RPC —— 多指针轨迹生成（只读帧，网关永不注入硬件指针）。
//!
//! 与 CLI `marguerite mouse cluster` 共用同一执行体
//! （`desktop_automation::mouse_cluster`），但网关侧多两道闸：
//! 1. `live` 强制为 false —— HTTP/WS 调用者不能借网关移动真实光标/点击；
//! 2. 时长/帧率/指针数上限收敛到「一次演示」的量级，且帧数有硬上限，
//!    避免单个 RPC 阻塞过久或把事件总线刷满。
//!
//! 每次执行同时把载荷发布为 `EventType::MouseCluster`
//!（线名 `agent.cluster_frame`），供 agent-layer 覆盖层回放真实轨迹。

use serde_json::{json, Value};

use crate::desktop_automation::mouse_cluster::{self, ClusterSpec};
use crate::events::envelope::{Envelope, EventType};
use crate::gateway::_helpers::{rpc_err, rpc_ok};

/// 与 `parse_owners` 的 9 上限对齐后再收紧一格：覆盖层同时可读的指针数。
const MAX_WORKERS: usize = 8;
/// 单次 RPC 的最长执行时长（秒）。`run` 内部按 tick 睡眠，调用是同步阻塞的。
const MAX_SECONDS: f64 = 3.0;
const MAX_FPS: u32 = 20;
/// 回放帧上限；3 秒 × 20fps = 60 帧远小于此，留出参数抖动余量。
const MAX_FRAMES: usize = 240;

fn param_f64(params: &Value, key: &str, default: f64) -> f64 {
    params.get(key).and_then(Value::as_f64).unwrap_or(default)
}

fn param_u32(params: &Value, key: &str, default: u32) -> u32 {
    params
        .get(key)
        .and_then(Value::as_u64)
        .map(|v| v.min(u32::MAX as u64) as u32)
        .unwrap_or(default)
}

pub fn mouse_cluster_rpc(params: &Value) -> Value {
    let owners = params
        .get("owners")
        .and_then(Value::as_str)
        .unwrap_or("main,expert:design,swarm:3");
    let workers = match mouse_cluster::parse_owners(owners) {
        Ok(w) => w,
        Err(e) => return rpc_err(1401, &format!("owners 无效：{e}")),
    };
    if workers.len() > MAX_WORKERS {
        return rpc_err(
            1401,
            &format!("指针数 {} 超过网关上限 {MAX_WORKERS}", workers.len()),
        );
    }
    // 调用者可以请求 live，但网关通道只读：如实回传「被拒绝」而不是静默降级。
    let live_requested = params.get("live").and_then(Value::as_bool).unwrap_or(false);
    let seconds = param_f64(params, "seconds", 2.0).clamp(0.5, MAX_SECONDS);
    let fps = param_u32(params, "fps", 12).clamp(1, MAX_FPS);
    let bounds = mouse_cluster::bounds_or_default();
    let spec = ClusterSpec {
        workers: workers.clone(),
        bounds,
        seconds,
        fps,
        live: false,
        clicks: false,
        targets: None,
    };

    let mut frames: Vec<Value> = Vec::new();
    let run_result = mouse_cluster::run(
        &spec,
        |_e| {},
        |f| {
            if frames.len() < MAX_FRAMES {
                frames.push(json!({
                    "tick": f.tick,
                    "positions": f.positions
                        .iter()
                        .map(|(id, x, y)| json!([id, x, y]))
                        .collect::<Vec<_>>(),
                }));
            }
        },
    );
    if let Err(e) = run_result {
        return rpc_err(1500, &format!("集群执行失败：{e}"));
    }

    let payload = json!({
        "ok": true,
        "mode": "dry-run",
        "live": false,
        "liveRequested": live_requested,
        "note": if live_requested {
            "网关通道只读：live 请求被拒绝，未注入硬件指针"
        } else {
            "只读帧：网关永不注入硬件指针"
        },
        "bounds": {"x": bounds.0, "y": bounds.1, "w": bounds.2, "h": bounds.3},
        "workers": workers
            .iter()
            .map(|w| json!({"id": w.id, "owner": w.label(), "color": w.color()}))
            .collect::<Vec<_>>(),
        "ticks": spec.ticks(),
        "fps": spec.fps,
        "seconds": spec.seconds,
        "frames": frames,
    });

    if let Some(bus) = crate::events::global_bus() {
        bus.publish(Envelope::new(
            EventType::MouseCluster,
            payload.clone(),
            "agent-layer",
        ));
    }
    rpc_ok(payload)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamps_and_never_goes_live() {
        let out = mouse_cluster_rpc(&json!({
            "owners": "main,sub:1",
            "seconds": 600.0,
            "fps": 999,
            "live": true
        }));
        assert_eq!(out["ok"], true);
        let data = &out["data"];
        assert_eq!(data["live"], false);
        assert_eq!(data["liveRequested"], true);
        assert_eq!(data["seconds"].as_f64(), Some(MAX_SECONDS));
        assert_eq!(data["fps"].as_u64(), Some(MAX_FPS as u64));
        let frames = data["frames"].as_array().expect("frames array");
        assert!(!frames.is_empty());
        assert!(frames.len() <= MAX_FRAMES);
        let pos = frames[0]["positions"].as_array().expect("positions");
        assert_eq!(pos.len(), 2);
    }

    #[test]
    fn rejects_bad_owners_and_over_limit() {
        let bad = mouse_cluster_rpc(&json!({"owners": "nobody"}));
        assert_eq!(bad["ok"], false);
        let many = mouse_cluster_rpc(&json!({"owners": "swarm:9", "seconds": 0.5}));
        assert_eq!(many["ok"], false);
    }

    #[test]
    fn event_name_is_top_level_cluster_frame() {
        // 线名契约：agent-layer 订阅 `agent.cluster_frame`。
        let env = Envelope::new(EventType::MouseCluster, json!({}), "agent-layer");
        let frame = crate::gateway::events::envelope_to_frame(&env, 1);
        assert_eq!(frame["event"], "agent.cluster_frame");
    }
}
