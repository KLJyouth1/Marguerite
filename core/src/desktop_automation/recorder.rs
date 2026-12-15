//! 审计录制：每步 UI 动作落 `.marguerite/audit-snapshots/<session>/<ts>.json`。
//!
//! 复用规范要求的审计快照目录约定（SPEC §6）：动作 + 动作前后目标摘要 + 进程上下文。
//!
//! # observe→act→verify（W6.3）+ 像素证据轨
//!
//! `before` / `after` 是**目标节点的真实状态摘要**（`NodeState` 序列化），不是屏幕快照路径。
//! 这两个键此前恒为 `None`，审计里只有「动作发生了」，没有「发生了什么」——现在每次
//! 写动作都会落真实的前后状态，可直接用于事后回放与「回执对不对」的对账。
//!
//! `before_snapshot` / `after_snapshot` 历史上**恒写 `Value::Null`**（缺陷），现在由
//! [`crate::desktop_automation::pixel_evidence`] 填成显式载荷：
//!
//! - 采到帧 → `{ "captured": true, "frame_hash": "…", "width":…, "height":…, "path": null,
//!   "retention": "hash_only" }`（只存哈希，绝不把屏幕字节写进审计）；
//! - 采不到 → `{ "captured": false, "code": "permission_denied" | "platform_unsupported"
//!   | "capture_failed", "reason": "…" }`；
//! - 本次没启动像素轨 → `{ "captured": false, "code": "not_attempted", "reason": "…" }`。
//!
//! **三者都再也不是 `null`**——「采不到」「没采」「采到了但画面没变」是三个不同事实，
//! 各自的 `code` 不同；整份像素结论（含 `vision::diff::pixel_diff` 的 `regions`）额外落在
//! 顶层 `pixel_evidence` 键。
//!
//! # 谁落盘、谁不落盘（调用方负责）
//!
//! - **UIA 驱动的写动作**（click / invoke / set_value / type / toggle / select / expand /
//!   collapse / scroll / focus / window_activate）：调用 [`Recorder::record_step`]，带真实的
//!   `before` / `after`；
//! - **只读动作**（snapshot / find / wait）：**不调用**本模块。它们每次调用都会读一遍界面，
//!   落盘只会把审计目录刷满，而审计要回答的是「谁动了界面」。
//!
//! 判断标准不是「动作名字」，而是「这次调用是否可能改变桌面状态」。
//! ⚠️ WPS COM 驱动（`com.rs`）目前仍以 `None, None` 落盘 —— 那是 COM 调用序列的审计，
//! 不属 W6.3 的 observe→act→verify 范围；不要把它的 `null` 读成「观测失败」。
//! 它走的仍是 [`Recorder::record_step`]，因此像素两键被显式标成 `code: "not_attempted"`
//! （「没启动这条轨」），而不是「采不到」。
//!
//! # 测试隔离
//!
//! 目录默认取 `dirs::home_dir()`。单测必须调用 [`Recorder::set_root_override`] 把根指到
//! 临时目录，**绝不**往真实 `~/.marguerite/audit-snapshots` 写夹具（与 usage 台账同一条纪律）。
//! 覆盖是**线程局部**的，因为测试并行跑且每个用例在自己的线程里。
//! 像素轨同理：单测用 [`crate::desktop_automation::pixel_evidence::set_source_override`]
//! 注入可脚本化的帧来源，**绝不**依赖真实显示器（CI 无桌面也必须确定性通过）。

use std::cell::RefCell;
use std::path::PathBuf;

use serde_json::{json, Value};

use crate::desktop_automation::driver::UiAction;
use crate::desktop_automation::pixel_evidence::{FrameSlot, PixelEvidence};

thread_local! {
    /// 线程局部的审计根目录覆盖（测试/隔离网关用）。
    static ROOT_OVERRIDE: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
}

pub struct Recorder;

impl Recorder {
    /// 覆盖审计根目录（`None` 恢复默认）。**线程局部**：只影响当前线程。
    ///
    /// 测试必须调用它；生产侧也可用于隔离网关，避免与常驻 daemon 争同一目录。
    pub fn set_root_override(root: Option<PathBuf>) {
        ROOT_OVERRIDE.with(|r| *r.borrow_mut() = root);
    }

    /// 当前审计根目录（默认 `<config_dir>/audit-snapshots`）。
    ///
    /// 走 `Config::config_dir()` 而不是 `dirs::home_dir()`：隔离网关（e2e / 探针）
    /// 必须能通过 `MARGUERITE_CONFIG_DIR` 把审计快照挡在临时目录里，否则一次
    /// `desktop.action` 就会往真实用户的 `~/.marguerite` 写文件（与 R64 usage
    /// 台账同一条纪律）。
    pub fn root_dir() -> PathBuf {
        if let Some(p) = ROOT_OVERRIDE.with(|r| r.borrow().clone()) {
            return p;
        }
        crate::persistence::config::Config::config_dir().join("audit-snapshots")
    }

    /// 快照目录：`<root>/<session>`
    pub fn snapshot_dir(session: &str) -> PathBuf {
        Self::root_dir().join(if session.is_empty() {
            "default"
        } else {
            session
        })
    }

    /// 记录单步动作快照，返回写入的文件路径。
    ///
    /// `before` / `after` 是目标节点的状态摘要；像素两键（`before_snapshot` /
    /// `after_snapshot`）走 [`Recorder::record_step_with_pixel`]，本函数按
    /// 「本次未启动像素轨」落盘（显式 `code: not_attempted`，**不再**是 `null`）。
    /// 需要真实像素证据的驱动（UIA 写动作）请改调 [`Recorder::record_step_with_pixel`]。
    pub fn record_step(
        session: &str,
        action: &UiAction,
        before: Option<&Value>,
        after: Option<&Value>,
        context: &str,
    ) -> PathBuf {
        Self::record_step_with_pixel(
            session,
            action,
            before,
            after,
            context,
            &PixelEvidence::not_attempted(),
        )
    }

    /// 记录单步动作快照 + **像素证据**，返回写入的文件路径。
    ///
    /// 与 [`Recorder::record_step`] 的唯一差别是多带一份 [`PixelEvidence`]：
    /// - `before_snapshot` / `after_snapshot` 落**显式帧载荷**（哈希 + 几何），
    ///   采不到时落**显式失败标记**（`code` + `reason`），两者都不再是 `null`；
    /// - 顶层新增 `pixel_evidence`：像素状态 + `pixel_diff` 的变化区域列表。
    ///
    /// 注意：像素轨**不**改写结构化结论——`before` / `after`（节点摘要）仍是
    /// `observe_effect` 的唯一输入，「无像素变化」与「无节点变化」都不算已验证。
    pub fn record_step_with_pixel(
        session: &str,
        action: &UiAction,
        before: Option<&Value>,
        after: Option<&Value>,
        context: &str,
        pixel: &PixelEvidence,
    ) -> PathBuf {
        let dir = Self::snapshot_dir(session);
        let _ = std::fs::create_dir_all(&dir);
        let ts = chrono::Utc::now().timestamp();
        let nanos = chrono::Utc::now().timestamp_subsec_nanos();
        let file = dir.join(format!("{ts}_{nanos}.json"));
        let payload = json!({
            "session": session,
            "ts": ts,
            "action": action.kind,
            "params": action.params,
            "before": before,
            "after": after,
            // 屏幕快照轨：显式帧载荷或显式失败标记（历史缺陷是恒写 null，已修）。
            "before_snapshot": pixel.frame_json(FrameSlot::Before),
            "after_snapshot": pixel.frame_json(FrameSlot::After),
            "pixel_evidence": pixel.to_json(),
            "context": context,
        });
        if let Ok(s) = serde_json::to_string_pretty(&payload) {
            let _ = std::fs::write(&file, s);
        }
        file
    }

    /// 列出某会话全部快照（按 ts 倒序），供 `desktop.snapshots` 返回。
    pub fn list_snapshots(session: &str) -> Vec<Value> {
        let dir = Self::snapshot_dir(session);
        let mut out = Vec::new();
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for e in entries.flatten() {
                let p = e.path();
                if p.extension().and_then(|x| x.to_str()) != Some("json") {
                    continue;
                }
                if let Ok(text) = std::fs::read_to_string(&p) {
                    if let Ok(v) = serde_json::from_str::<Value>(&text) {
                        out.push(v);
                    }
                }
            }
        }
        out.sort_by(|a, b| b["ts"].as_i64().cmp(&a["ts"].as_i64()));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };

    use crate::desktop_automation::pixel_evidence::{self, Frame, PixelStatus};

    fn action() -> UiAction {
        UiAction {
            kind: "set_value".into(),
            params: json!({ "ref_id": "edit-1", "value": "hello" }),
        }
    }

    #[test]
    fn record_step_writes_real_before_and_after() {
        let root = std::env::temp_dir().join(format!(
            "mgt-recorder-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        Recorder::set_root_override(Some(root.clone()));

        let before =
            json!({ "node_digest": "aaa", "value": "old", "enabled": true, "focused": true });
        let after =
            json!({ "node_digest": "bbb", "value": "new", "enabled": true, "focused": true });
        let path = Recorder::record_step(
            "sess-1",
            &action(),
            Some(&before),
            Some(&after),
            "uia_set_value",
        );
        assert!(path.exists(), "审计文件必须真的落盘: {path:?}");

        let text = std::fs::read_to_string(&path).expect("读取审计文件");
        let v: Value = serde_json::from_str(&text).expect("审计文件必须是合法 JSON");
        assert_eq!(v["action"], "set_value");
        assert_eq!(v["before"], before, "审计必须含真实 before");
        assert_eq!(v["after"], after, "审计必须含真实 after");
        assert_eq!(v["context"], "uia_set_value");
        // 目录必须在覆盖根下，绝不能落到真实 home。
        assert!(path.starts_with(&root), "审计文件落到覆盖根之外: {path:?}");

        // 清理 + 复原，避免影响同线程后续用例。
        let _ = std::fs::remove_dir_all(&root);
        Recorder::set_root_override(None);
    }

    #[test]
    fn snapshot_dir_follows_the_override_and_never_the_real_home() {
        let root = std::env::temp_dir().join(format!(
            "mgt-recorder-dir-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        Recorder::set_root_override(Some(root.clone()));
        assert_eq!(Recorder::snapshot_dir("abc"), root.join("abc"));
        assert_eq!(Recorder::snapshot_dir(""), root.join("default"));
        Recorder::set_root_override(None);
    }

    /// UUID 唯一的临时审计根（绝不碰真实 `~/.marguerite`）。
    fn temp_root(tag: &str) -> PathBuf {
        std::env::temp_dir().join(format!("mgt-rec-{tag}-{}", uuid::Uuid::new_v4()))
    }

    /// 在临时根里落一次盘，并把审计 JSON 读回来。
    fn record_and_read(
        tag: &str,
        session: &str,
        pixel: Option<&PixelEvidence>,
    ) -> (PathBuf, Value) {
        let root = temp_root(tag);
        Recorder::set_root_override(Some(root.clone()));
        let before = json!({ "node_digest": "aaa", "value": "old" });
        let after = json!({ "node_digest": "bbb", "value": "new" });
        let path = match pixel {
            Some(p) => Recorder::record_step_with_pixel(
                session,
                &action(),
                Some(&before),
                Some(&after),
                "uia_set_value",
                p,
            ),
            None => Recorder::record_step(
                session,
                &action(),
                Some(&before),
                Some(&after),
                "uia_set_value",
            ),
        };
        let text = std::fs::read_to_string(&path).expect("审计文件必须存在且可读");
        let v: Value = serde_json::from_str(&text).expect("审计文件必须是合法 JSON");
        (root, v)
    }

    /// **历史缺陷的正面对修**：不带像素轨时，两个快照键也不能是 `null`，
    /// 必须是显式「没启动这条轨」的标记。
    #[test]
    fn record_step_without_pixel_marks_not_attempted_and_is_never_null() {
        let (root, v) = record_and_read("not-attempted", "sess-pix-1", None);
        for key in ["before_snapshot", "after_snapshot"] {
            assert!(
                !v[key].is_null(),
                "{key} 绝不能静默写 null 冒充「已采集」: {v}"
            );
            assert_eq!(v[key]["captured"], false, "{key}");
            assert_eq!(v[key]["code"], "not_attempted", "{key}");
            assert!(
                v[key]["reason"].as_str().unwrap().contains("像素轨"),
                "{key}"
            );
            assert_eq!(
                v[key]["slot"],
                key.split('_').next().unwrap(),
                "{key} 槽位要自证"
            );
        }
        assert_eq!(v["pixel_evidence"]["status"], "not_attempted");
        assert_eq!(v["pixel_evidence"]["attempted"], false);
        assert!(v["pixel_evidence"]["pixels_verified"] == json!(false));
        // 既有语义不受影响
        assert_eq!(v["action"], "set_value");
        assert_eq!(v["before"]["value"], "old");
        assert_eq!(v["after"]["value"], "new");
        assert!(v["context"] == json!("uia_set_value"));
        let _ = std::fs::remove_dir_all(&root);
        Recorder::set_root_override(None);
    }

    /// 采到两帧（内容不同）→ 快照键落**帧哈希**，顶层 `pixel_evidence` 落 `pixel_diff` 的区域。
    #[test]
    fn record_step_with_pixel_fills_the_two_snapshot_keys() {
        let counter = Arc::new(AtomicUsize::new(0));
        let src = pixel_evidence::source_from_fn(move || {
            let n = counter.fetch_add(1, Ordering::SeqCst);
            Ok(if n.is_multiple_of(2) {
                Frame::solid(8, 8, [0, 0, 0, 255])
            } else {
                Frame::solid(8, 8, [255, 0, 0, 255])
            })
        });
        let pixel = PixelEvidence::from_captures(src.capture(), src.capture());
        assert_eq!(pixel.status, PixelStatus::Changed, "夹具前提：两帧必须不同");

        let (root, v) = record_and_read("changed", "sess-pix-2", Some(&pixel));
        assert_eq!(v["before_snapshot"]["captured"], true);
        assert_eq!(v["after_snapshot"]["captured"], true);
        assert_eq!(v["before_snapshot"]["kind"], "pixel_frame");
        let bh = v["before_snapshot"]["frame_hash"]
            .as_str()
            .unwrap_or_default()
            .to_string();
        let ah = v["after_snapshot"]["frame_hash"]
            .as_str()
            .unwrap_or_default()
            .to_string();
        assert!(!bh.is_empty() && !ah.is_empty(), "帧哈希必须非空: {v}");
        assert_ne!(bh, ah, "两帧不同 → 哈希必不同");
        assert_eq!(bh.len(), 64, "SHA-256 十六进制应 64 字符");
        assert_eq!(v["before_snapshot"]["width"], 8);
        assert_eq!(v["pixel_evidence"]["status"], "changed");
        assert_eq!(v["pixel_evidence"]["pixels_verified"], true);
        assert_eq!(v["pixel_evidence"]["regions"].as_array().unwrap().len(), 1);
        assert!(v["pixel_evidence"]["regions"][0]["bbox"].is_array());
        // 屏幕字节绝不落审计：审计 JSON 只可能带哈希与区域，因此体积很小。
        let raw = serde_json::to_string(&v).unwrap_or_default();
        assert!(
            raw.len() < 8192,
            "审计疑似内嵌了屏幕字节（{} 字节）",
            raw.len()
        );
        assert!(
            v.get("pixels").is_none() && v.get("rgba").is_none(),
            "不得内嵌屏幕字节"
        );
        let _ = std::fs::remove_dir_all(&root);
        Recorder::set_root_override(None);
    }

    /// 采不到帧 → 审计里是**带 code 的显式失败**，且与「采到了但没变」可区分。
    #[test]
    fn record_step_with_failed_capture_is_an_explicit_marker_not_null() {
        let failed = PixelEvidence::from_captures(
            Err(pixel_evidence::CaptureError::PermissionDenied(
                "无屏幕录制权限".into(),
            )),
            Err(pixel_evidence::CaptureError::PermissionDenied(
                "无屏幕录制权限".into(),
            )),
        );
        let (root, v) = record_and_read("denied", "sess-pix-3", Some(&failed));
        assert_eq!(v["before_snapshot"]["captured"], false);
        assert_eq!(v["before_snapshot"]["code"], "permission_denied");
        assert!(v["before_snapshot"]["reason"]
            .as_str()
            .unwrap()
            .contains("无屏幕录制权限"));
        assert_eq!(v["pixel_evidence"]["status"], "capture_failed");
        assert_eq!(v["pixel_evidence"]["attempted"], true, "试过才算失败");
        assert_eq!(v["pixel_evidence"]["pixels_verified"], false);
        // 与「unchanged」严格不同码不同状态。
        let unchanged = PixelEvidence::from_captures(
            Ok(Frame::solid(8, 8, [1, 2, 3, 255])),
            Ok(Frame::solid(8, 8, [1, 2, 3, 255])),
        );
        let (root2, v2) = record_and_read("unchanged", "sess-pix-4", Some(&unchanged));
        assert_eq!(v2["pixel_evidence"]["status"], "unchanged");
        assert_eq!(v2["before_snapshot"]["captured"], true);
        assert_ne!(
            v["pixel_evidence"]["status"], v2["pixel_evidence"]["status"],
            "「采不到」与「采到但没变」必须是两个可区分的事实"
        );
        for root in [root, root2] {
            let _ = std::fs::remove_dir_all(&root);
        }
        Recorder::set_root_override(None);
    }
}
