//! #67 孤儿锁判活诊断（机制源自竞品 dsh-locks：按**锁内记录的 pid** 判存活，只处理孤儿锁）。
//!
//! 背景：本项目反复被 Windows 文件锁咬过 —— cargo LNK1104 / os error 5、`target/` 被占、
//! 并发会话抢工作区。排障时最需要回答的问题是：**这个锁是不是死掉的过程留下的？**
//!
//! # 设计红线（违反任意一条即缺陷）
//! 1. **判活只认证据**：仅当锁内能解析出 pid、且系统确认该进程**不存在**时才判孤儿。
//!    读不到文件 / 内容解析不出 pid / 系统查询失败，一律 `Indeterminate` ——
//!    「读不到就当死」是把误判包装成结论，本模块明令禁止。
//! 2. **默认只报不清**：[`check_orphan_locks`] 零副作用（只读）。清理必须走
//!    [`cleanup_orphans`] 的**双显式开关**：[`CleanupPolicy::enabled`]（总开关）
//!    + [`CleanupPolicy::confirmed_paths`]（逐项确认），两者缺一即拒绝删除。
//! 3. **绝不删仍存活的锁，绝不删 cargo 的锁**：cargo 构建锁是 **OS advisory lock**
//!    （随持有进程退出自动释放），按 pid 判活模型对它不适用；强行删除正在构建的
//!    cargo 锁只会制造半损坏的 `target/`。git `index.lock` 同理（外部工具协议）。
//! 4. 判活实现复用 [`crate::pyengine::sidecar::pid_is_alive`]（本仓已实战验证：
//!    Windows 走 `tasklist /FI "PID eq n"` 并**按 CSV 字段精确比对**；查询失败
//!    保守当作「还活着」），不另起第二套误判口径。
//!
//! # 分层
//! ```text
//! LockScanRoots  —— 扫描根（生产由 Config 拼装；测试注入 UUID 临时目录，绝不碰真实 ~/.marguerite）
//! known_lock_targets —— 枚举已知锁位（只报存在者，不产生噪声）
//! classify_lock  —— 纯判定核（判活谓词注入，可测「pid 不存在 → 孤儿」与「pid 存活 → 非孤儿」）
//! cleanup_orphans —— 显式双开关清理（孤儿 ∧ 我方 ∧ 逐项确认，否则拒绝）
//! ```

use std::path::PathBuf;

use serde::Serialize;

use super::{degraded_item, missing_item, ok_item, DoctorItem};
use crate::persistence::config::Config;

/// 锁的归属类别 —— 决定它能否进入「判孤儿」与「可清理」集合。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockKind {
    /// Marguerite 自己的记录/pid/锁文件：内含 pid 即按 pid 判活；孤儿 + 双开关确认后可清理。
    Ours,
    /// cargo 构建锁（`.cargo-lock` / `.package-cache`）：OS advisory，无 pid 语义，
    /// **永不清理**，仅报告存在性。
    Cargo,
    /// 外部工具的锁（如 git `index.lock`）：无 pid 记录，判活不适用，**永不清理**。
    Foreign,
}

/// 一个被扫描的锁位。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LockTarget {
    pub path: PathBuf,
    pub kind: LockKind,
    /// 人类可读的锁位说明（进诊断 detail）。
    pub label: &'static str,
}

/// 单个锁的判活结论。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LockVerdict {
    /// 锁内 pid 对应进程仍在运行（**绝不删**）。
    Alive { pid: u32 },
    /// 锁内 pid 对应进程**确认不存在**（孤儿锁；仅在显式确认后可清理）。
    Orphan { pid: u32 },
    /// 无法判活（无 pid / 内容坏 / 读失败 / cargo 等外部锁）。
    /// ⚠️ Indeterminate **不等于**「死了」——这正是误删活锁的入口，必须拒绝清理。
    Indeterminate { reason: String },
}

/// 扫描结论（目标 + 判活）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LockFinding {
    pub target: LockTarget,
    pub verdict: LockVerdict,
}

/// 扫描根。生产用 [`production_roots`]；测试注入隔离临时目录。
#[derive(Debug, Clone)]
pub struct LockScanRoots {
    pub data_dir: PathBuf,
    pub config_dir: PathBuf,
    /// pyengine 侧车 home（`<py_home>/default/state/gateway.pid`）。
    pub py_home: PathBuf,
    /// 工作区候选根（查 `target/.cargo-lock` 存在性与 `.git/index.lock`）。
    pub workspace_roots: Vec<PathBuf>,
    /// CARGO_HOME 候选（查包缓存锁存在性；只报不碰）。
    pub cargo_home: Option<PathBuf>,
}

/// 从锁文件内容提取 pid：支持 JSON（`{"pid": 1234}`，sidecar/gateway.pid 形态）
/// 与裸整数（传统 pidfile 形态）。其余一律 `None`（**不得猜测**）。
pub fn extract_pid(text: &str) -> Option<u32> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    // JSON 对象形态（sidecar.json / `{"pid": 1234}`）。裸整数也会被 `serde_json`
    // 解析成 `Number`，因此这里必须**只认对象**；否则 `"12345"` 会走到 JSON 分支
    // 后因拿不到 `pid` 字段被误判成「解析不出 pid」。
    if let Ok(serde_json::Value::Object(map)) = serde_json::from_str::<serde_json::Value>(trimmed) {
        return map
            .get("pid")
            .and_then(serde_json::Value::as_u64)
            .and_then(|pid| u32::try_from(pid).ok());
    }
    // 裸整数行（可能带尾随空白/换行）；只接受纯数字，混入任何别的字符即放弃。
    trimmed
        .lines()
        .next()
        .map(str::trim)
        .filter(|l| !l.is_empty() && l.chars().all(|c| c.is_ascii_digit()))
        .and_then(|l| l.parse::<u32>().ok())
}

/// 判活核心（纯判定，谓词注入 —— 自证用例的验收点）。
///
/// - Cargo / Foreign：恒 `Indeterminate`（判活模型不适用，与内容无关 —— 即使伪造
///   `.cargo-lock` 里写一个死 pid，也不得被识别成可清理孤儿，见红线 3）。
/// - Ours：解析 pid → 谓词判活；任何环节拿不到**正向死亡证据**都落 `Indeterminate`。
pub fn classify_lock(target: &LockTarget, is_alive: &dyn Fn(u32) -> bool) -> LockVerdict {
    match target.kind {
        LockKind::Cargo => LockVerdict::Indeterminate {
            reason: "cargo 构建锁：OS advisory lock，随持有进程退出自动释放；按 pid 判活不适用，永不删除"
                .to_string(),
        },
        LockKind::Foreign => LockVerdict::Indeterminate {
            reason: "外部工具锁：锁内无 pid 记录，无法判活（读不到 ≠ 死）".to_string(),
        },
        LockKind::Ours => {
            let text = match std::fs::read_to_string(&target.path) {
                Ok(t) => t,
                Err(e) => {
                    return LockVerdict::Indeterminate {
                        reason: format!("读取锁文件失败（{:?}）：读失败不得等价于进程死亡", e.kind()),
                    }
                }
            };
            match extract_pid(&text) {
                None => LockVerdict::Indeterminate {
                    reason: "锁内容解析不出 pid：不得猜测归属".to_string(),
                },
                Some(0) => LockVerdict::Indeterminate {
                    reason: "锁内 pid=0 非法：不得据此判死".to_string(),
                },
                Some(pid) => {
                    if is_alive(pid) {
                        LockVerdict::Alive { pid }
                    } else {
                        LockVerdict::Orphan { pid }
                    }
                }
            }
        }
    }
}

/// 枚举**当前存在**的已知锁位（不存在的目标不进报告，避免噪声）。
pub fn known_lock_targets(roots: &LockScanRoots) -> Vec<LockTarget> {
    let mut targets: Vec<LockTarget> = Vec::new();

    // ── 我们自己的 pid/记录/锁文件（含 pid 语义，可判孤儿） ──
    // ① 侧车运行记录 `<data_dir>/sidecar.json`（含 pid，见 pyengine::sidecar::record_path）。
    push_existing(
        &mut targets,
        roots.data_dir.join("sidecar.json"),
        LockKind::Ours,
        "侧车运行记录（内含 pid）",
    );
    // ② Python 侧网关 pidfile `<py_home>/default/state/gateway.pid`。
    push_existing(
        &mut targets,
        roots
            .py_home
            .join("default")
            .join("state")
            .join("gateway.pid"),
        LockKind::Ours,
        "pyengine 网关 pidfile",
    );
    // ③ 深度 1 泛扫 data_dir / config_dir 下我们的 `*.pid` / `*.lock`
    //    （未来新增的会话锁 / pid 文件自动纳入，无需改本模块）。
    for dir in [&roots.data_dir, &roots.config_dir] {
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                let ext = path.extension().and_then(|e| e.to_str());
                if matches!(ext, Some("pid") | Some("lock")) {
                    push_existing(
                        &mut targets,
                        path,
                        LockKind::Ours,
                        "数据/配置目录下的 pid/锁文件",
                    );
                }
            }
        }
    }

    // ── cargo 构建锁：只报存在性，永不参与判孤儿、永不删除 ──
    for tdir in roots.workspace_roots.iter().map(|r| r.join("target")) {
        push_existing(
            &mut targets,
            tdir.join(".cargo-lock"),
            LockKind::Cargo,
            "cargo 构建锁（target/）",
        );
        push_existing(
            &mut targets,
            tdir.join(".package-cache").join(".cargo-lock"),
            LockKind::Cargo,
            "cargo 构建锁（target/.package-cache）",
        );
    }
    if let Some(home) = &roots.cargo_home {
        push_existing(
            &mut targets,
            home.join(".package-cache").join(".cargo-lock"),
            LockKind::Cargo,
            "cargo 包缓存锁（CARGO_HOME）",
        );
        push_existing(
            &mut targets,
            home.join("registry").join(".cargo-lock"),
            LockKind::Cargo,
            "cargo registry 锁（CARGO_HOME）",
        );
    }

    // ── 外部锁（git）：并发会话抢工作区的典型现场；只报 ──
    for ws in &roots.workspace_roots {
        push_existing(
            &mut targets,
            ws.join(".git").join("index.lock"),
            LockKind::Foreign,
            "git 索引锁（外部工具协议）",
        );
    }

    // 确定性输出（read_dir 顺序随机；诊断报告要求同机重复运行逐字节稳定）。
    targets.sort_by(|a, b| a.path.cmp(&b.path));
    targets.dedup_by(|a, b| a.path == b.path);
    targets
}

fn push_existing(list: &mut Vec<LockTarget>, path: PathBuf, kind: LockKind, label: &'static str) {
    if path.exists() {
        list.push(LockTarget { path, kind, label });
    }
}

/// 扫描 + 逐项判活（只读，零副作用）。
pub fn scan_locks(roots: &LockScanRoots, is_alive: &dyn Fn(u32) -> bool) -> Vec<LockFinding> {
    known_lock_targets(roots)
        .into_iter()
        .map(|target| {
            let verdict = classify_lock(&target, is_alive);
            LockFinding { target, verdict }
        })
        .collect()
}

/// 组装诊断项（纯函数入口：roots 与判活谓词注入，自证用例走这条）。
pub fn orphan_locks_item(roots: &LockScanRoots, is_alive: &dyn Fn(u32) -> bool) -> DoctorItem {
    let findings = scan_locks(roots, is_alive);
    let id = "orphan_locks";
    let label = "孤儿锁判活";

    let orphans: Vec<&LockFinding> = findings
        .iter()
        .filter(|f| matches!(f.verdict, LockVerdict::Orphan { .. }))
        .collect();
    let indeterminate_ours: Vec<&LockFinding> = findings
        .iter()
        .filter(|f| {
            f.target.kind == LockKind::Ours
                && matches!(f.verdict, LockVerdict::Indeterminate { .. })
        })
        .collect();
    let alive: Vec<&LockFinding> = findings
        .iter()
        .filter(|f| matches!(f.verdict, LockVerdict::Alive { .. }))
        .collect();
    let cargo_present: Vec<&LockTarget> = findings
        .iter()
        .filter(|f| f.target.kind == LockKind::Cargo)
        .map(|f| &f.target)
        .collect();
    let foreign_present: Vec<&LockTarget> = findings
        .iter()
        .filter(|f| f.target.kind == LockKind::Foreign)
        .map(|f| &f.target)
        .collect();

    if !orphans.is_empty() {
        let detail = orphans
            .iter()
            .map(|f| {
                let pid = match f.verdict {
                    LockVerdict::Orphan { pid } => pid,
                    _ => unreachable!("过滤条件保证 Orphan"),
                };
                format!(
                    "孤儿锁：{}（{}，pid {pid} 已不存在）",
                    f.target.path.display(),
                    f.target.label
                )
            })
            .collect::<Vec<_>>()
            .join("；");
        let mut hint = String::from(
            "确认 pid 确已消失后手动删除对应锁文件；清理必须经显式开关 + 逐项确认（CleanupPolicy），绝不删存活锁",
        );
        if !cargo_present.is_empty() {
            hint.push_str("；cargo 锁由 OS 随进程退出自动释放，不在清理范围");
        }
        return missing_item(id, label, detail, hint);
    }
    if !indeterminate_ours.is_empty() {
        let detail = indeterminate_ours
            .iter()
            .map(|f| {
                let reason = match &f.verdict {
                    LockVerdict::Indeterminate { reason } => reason.clone(),
                    _ => unreachable!("过滤条件保证 Indeterminate"),
                };
                format!("无法判活：{}（{reason}）", f.target.path.display())
            })
            .collect::<Vec<_>>()
            .join("；");
        return degraded_item(
            id,
            label,
            detail,
            "检查该锁文件是否可读、内容是否含合法 pid；判活不确定时按只读处理，不得清理"
                .to_string(),
        );
    }

    let mut parts: Vec<String> = Vec::new();
    if alive.is_empty() && cargo_present.is_empty() && foreign_present.is_empty() {
        parts.push("未发现任何已知锁位上的锁文件".to_string());
    } else {
        for f in &alive {
            let pid = match f.verdict {
                LockVerdict::Alive { pid } => pid,
                _ => unreachable!("过滤条件保证 Alive"),
            };
            parts.push(format!(
                "存活锁：{}（{}，pid {pid}）",
                f.target.path.display(),
                f.target.label
            ));
        }
        for t in cargo_present {
            parts.push(format!(
                "cargo 构建锁存在：{}（正常状态：OS advisory lock，随构建进程退出自动释放；本工具从不触碰）",
                t.path.display()
            ));
        }
        for t in foreign_present {
            parts.push(format!(
                "外部锁存在：{}（只报不判，永不删除）",
                t.path.display()
            ));
        }
    }
    ok_item(id, label, parts.join("；"))
}

/// 生产入口：从 [`Config`] 拼装扫描根，判活走 [`crate::pyengine::sidecar::pid_is_alive`]。
///
/// **只读**：不删除、不触碰任何锁（包括 cargo 的锁）。
pub fn check_orphan_locks(config: &Config) -> DoctorItem {
    let roots = production_roots(config);
    orphan_locks_item(&roots, &crate::pyengine::sidecar::pid_is_alive)
}

/// 生产扫描根：`data_dir`/`config_dir` 来自 [`Config`] 的解析器（含环境变量覆盖，
/// 与全仓唯一口径同源）；cargo 锁探测绑定工作区根的 `target/` 与 CARGO_HOME。
/// doctor 是「本机自证」，不越界爬盘。
pub fn production_roots(_config: &Config) -> LockScanRoots {
    let workspace = crate::workspace::Workspace::resolve(None).root;
    let cargo_home = std::env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|| dirs::home_dir().map(|h| h.join(".cargo")));
    let mut workspace_roots = vec![workspace];
    if let Ok(cwd) = std::env::current_dir() {
        if !workspace_roots.contains(&cwd) {
            workspace_roots.push(cwd);
        }
    }
    LockScanRoots {
        data_dir: Config::data_dir(),
        config_dir: Config::config_dir(),
        py_home: Config::data_dir().join("pyengine-home"),
        workspace_roots,
        cargo_home,
    }
}

/// 清理的双显式开关（默认关 —— 「默认只报」红线的类型化表达）。
#[derive(Debug, Clone, Default)]
pub struct CleanupPolicy {
    /// 总开关：false 时对本模块看到的**一切**目标返回 Refused。
    pub enabled: bool,
    /// 逐项确认清单：只有列在此处的路径才允许删除（对应 CLI 的逐锁 y/N 确认）。
    pub confirmed_paths: Vec<PathBuf>,
}

/// 单条清理动作的结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum CleanupAction {
    /// 孤儿锁已经逐项确认并成功删除。
    Removed { path: String, pid: u32 },
    /// 删除被拒绝（未开关 / 非我方锁 / 存活 / 判活不确定）。
    Refused { path: String, reason: String },
    /// 已确认为孤儿且可清理，但未在逐项确认清单中 —— 保持不动。
    Unconfirmed { path: String },
    /// 已确认删除但 I/O 失败（如实上报，不谎报成功）。
    RemoveFailed { path: String, error: String },
}

/// 执行清理（唯一允许删除锁的入口）。
///
/// 每条动作都必须同时满足四个门：
/// ① [`CleanupPolicy::enabled`]；② kind 为 [`LockKind::Ours`]；③ verdict 为
/// [`LockVerdict::Orphan`]（存活与「判活不确定」一律拒绝）；④ 路径逐项出现在
/// [`CleanupPolicy::confirmed_paths`]。任何一条不满足 → Refused / Unconfirmed，
/// 且**绝不产生对 cargo / git / 活锁的写操作**。
pub fn cleanup_orphans(findings: &[LockFinding], policy: &CleanupPolicy) -> Vec<CleanupAction> {
    findings
        .iter()
        .map(|f| {
            let path = f.target.path.display().to_string();
            if !policy.enabled {
                return CleanupAction::Refused {
                    path,
                    reason: "清理总开关未启用（默认只报不清）".to_string(),
                };
            }
            if f.target.kind != LockKind::Ours {
                return CleanupAction::Refused {
                    path,
                    reason: "cargo/外部锁永不删除（advisory 锁由 OS 释放；删之只会破坏进行中的构建/操作）".to_string(),
                };
            }
            let pid = match f.verdict {
                LockVerdict::Orphan { pid } => pid,
                LockVerdict::Alive { pid } => {
                    return CleanupAction::Refused {
                        path,
                        reason: format!("持锁进程 pid {pid} 仍存活：绝不删除活锁"),
                    }
                }
                LockVerdict::Indeterminate { ref reason } => {
                    return CleanupAction::Refused {
                        path,
                        reason: format!("判活不确定，不得按孤儿处理：{reason}"),
                    }
                }
            };
            if !policy.confirmed_paths.iter().any(|p| p == &f.target.path) {
                return CleanupAction::Unconfirmed { path };
            }
            match std::fs::remove_file(&f.target.path) {
                Ok(()) => CleanupAction::Removed { path, pid },
                Err(e) => CleanupAction::RemoveFailed {
                    path,
                    error: e.to_string(),
                },
            }
        })
        .collect()
}

// ───────────────────────────────────────────────────────────────────────────
// 自证用例（验收口径）：
//   ① 伪造 pid 不存在的锁 → **必须**被识别为孤儿；
//   ② 伪造 pid 存活的锁 → **不得**被识别为孤儿。
// 两条都有；另加真实判活端到端（dead child / own pid）与清理开关矩阵。
// ───────────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proc::SilentCommand;

    /// UUID 唯一临时目录（不落真实 `~/.marguerite`；用例结束自动清理）。
    struct TempRoots {
        dir: PathBuf,
        roots: LockScanRoots,
    }

    fn temp_roots(tag: &str) -> TempRoots {
        let dir =
            std::env::temp_dir().join(format!("mgt_orphan_locks_{tag}_{}", uuid::Uuid::new_v4()));
        let data = dir.join("data");
        let cfg = dir.join("config");
        let py = dir.join("py-home");
        let ws = dir.join("ws");
        for d in [&data, &cfg, &py, &ws] {
            std::fs::create_dir_all(d).unwrap();
        }
        TempRoots {
            roots: LockScanRoots {
                data_dir: data,
                config_dir: cfg,
                py_home: py,
                workspace_roots: vec![ws],
                cargo_home: None,
            },
            dir,
        }
    }

    impl Drop for TempRoots {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    /// 伪造一把「pid 不存在」的我方锁（sidecar.json 形态，JSON pid）。
    fn forge_our_lock(t: &TempRoots, name: &str, content: &str) -> PathBuf {
        let path = t.roots.data_dir.join(name);
        std::fs::write(&path, content).unwrap();
        path
    }

    /// 判活谓词 fake：只有 `std::process::id()` 活着（真实系统语义的确定性替身）。
    fn fake_alive_for_own_pid() -> impl Fn(u32) -> bool {
        let me = std::process::id();
        move |pid| pid == me
    }

    fn our_target(path: PathBuf) -> LockTarget {
        LockTarget {
            path,
            kind: LockKind::Ours,
            label: "test",
        }
    }

    #[test]
    fn extract_pid_reads_json_and_bare_integer() {
        assert_eq!(extract_pid(r#"{"pid": 32484, "port": 61750}"#), Some(32484));
        assert_eq!(extract_pid("  12345\n"), Some(12345));
        assert_eq!(extract_pid(r#"{"no_pid": true}"#), None);
        assert_eq!(extract_pid("not-a-pid"), None);
        assert_eq!(extract_pid(""), None);
        assert_eq!(extract_pid(r#"{"pid": 99999999999}"#), None); // 超 u32 → None，不猜
    }

    /// 验收 ①：伪造一个 pid 不存在的锁 → 必须被识别为孤儿。
    #[test]
    fn forged_dead_pid_lock_is_recognized_as_orphan() {
        let t = temp_roots("dead");
        let path = forge_our_lock(&t, "session.lock", r#"{"pid": 999999, "kind": "session"}"#);
        let verdict = classify_lock(&our_target(path), &fake_alive_for_own_pid());
        assert_eq!(verdict, LockVerdict::Orphan { pid: 999999 });
    }

    /// 验收 ②：伪造一个 pid 存活的锁 → **不得**被识别为孤儿（fake 谓词）。
    #[test]
    fn forged_live_pid_lock_is_not_orphan() {
        let t = temp_roots("alive");
        let me = std::process::id();
        let path = forge_our_lock(&t, "session.lock", &format!(r#"{{"pid": {me}}}"#));
        let verdict = classify_lock(&our_target(path.clone()), &fake_alive_for_own_pid());
        assert_eq!(verdict, LockVerdict::Alive { pid: me });
        // 且走真实判活（tasklist / kill -0）同样不得判孤儿 —— 本进程必然存活。
        let real = classify_lock(&our_target(path), &crate::pyengine::sidecar::pid_is_alive);
        assert_eq!(real, LockVerdict::Alive { pid: me });
    }

    /// 端到端：子进程真实退出后的 pid，在真实判活下必须是孤儿（不只依赖 fake）。
    #[test]
    fn dead_child_pid_is_orphan_with_real_probe() {
        #[cfg(windows)]
        let mut child = std::process::Command::new("cmd")
            .silent()
            .args(["/C", "exit"])
            .spawn()
            .expect("spawn cmd");
        #[cfg(not(windows))]
        let mut child = std::process::Command::new("/bin/sh")
            .silent()
            .args(["-c", "exit"])
            .spawn()
            .expect("spawn sh");
        let pid = child.id();
        child.wait().expect("wait child");
        drop(child); // 关闭句柄；此后 tasklist 不再列出该 pid

        let t = temp_roots("realdead");
        let path = forge_our_lock(&t, "gateway.pid", &format!("{pid}\n"));
        let verdict = classify_lock(&our_target(path), &crate::pyengine::sidecar::pid_is_alive);
        assert_eq!(
            verdict,
            LockVerdict::Orphan { pid },
            "已退出且句柄已关的子进程 pid 必须判为孤儿（若此断言偶发红，唯一合理解释是 pid 被系统复用）"
        );
    }

    /// 红线 3：cargo 锁即使内容写着死 pid 也不得判孤儿；清理在**全确认**下仍必须拒绝。
    #[test]
    fn cargo_lock_never_orphan_never_removable() {
        let t = temp_roots("cargo");
        let cargo = t.roots.workspace_roots[0].join("target");
        std::fs::create_dir_all(&cargo).unwrap();
        let path = cargo.join(".cargo-lock");
        std::fs::write(&path, r#"{"pid": 999999}"#).unwrap();
        let target = LockTarget {
            path: path.clone(),
            kind: LockKind::Cargo,
            label: "cargo 构建锁",
        };
        let verdict = classify_lock(&target, &fake_alive_for_own_pid());
        assert!(matches!(verdict, LockVerdict::Indeterminate { .. }));

        let findings = vec![LockFinding {
            target,
            verdict: LockVerdict::Indeterminate {
                reason: "cargo".to_string(),
            },
        }];
        let actions = cleanup_orphans(
            &findings,
            &CleanupPolicy {
                enabled: true,
                confirmed_paths: vec![path.clone()],
            },
        );
        assert!(matches!(
            actions.as_slice(),
            [CleanupAction::Refused { .. }]
        ));
        assert!(path.exists(), "cargo 锁必须原样存在（绝不触碰）");
    }

    /// 红线 1：读不到 ≠ 死 —— 路径是目录（读必失败）时落 Indeterminate，且清理拒绝。
    #[test]
    fn unreadable_lock_is_not_death() {
        let t = temp_roots("unreadable");
        let dir_like = t.roots.data_dir.join("broken.lock");
        std::fs::create_dir_all(&dir_like).unwrap();
        let verdict = classify_lock(&our_target(dir_like.clone()), &fake_alive_for_own_pid());
        assert!(
            matches!(verdict, LockVerdict::Indeterminate { .. }),
            "读失败必须是 Indeterminate，实际: {verdict:?}"
        );

        let findings = vec![LockFinding {
            target: our_target(dir_like.clone()),
            verdict,
        }];
        let actions = cleanup_orphans(
            &findings,
            &CleanupPolicy {
                enabled: true,
                confirmed_paths: vec![dir_like.clone()],
            },
        );
        assert!(matches!(
            actions.as_slice(),
            [CleanupAction::Refused { .. }]
        ));
        assert!(dir_like.exists());
    }

    /// 验收 3：默认只报不清 + 双显式开关矩阵（总开关 / 逐项确认）。
    #[test]
    fn cleanup_requires_explicit_enable_and_per_path_confirmation() {
        let t = temp_roots("cleanup");
        let path = forge_our_lock(&t, "orphan.lock", r#"{"pid": 999999}"#);
        let findings = scan_locks(&t.roots, &fake_alive_for_own_pid());
        assert!(findings
            .iter()
            .any(|f| f.target.path == path && f.verdict == LockVerdict::Orphan { pid: 999999 }));

        // ① 开关未开 → Refused，文件不动。
        let actions = cleanup_orphans(&findings, &CleanupPolicy::default());
        assert!(matches!(
            actions.as_slice(),
            [CleanupAction::Refused { .. }]
        ));
        assert!(path.exists());

        // ② 开关开了、未逐项确认 → Unconfirmed，文件不动。
        let actions = cleanup_orphans(
            &findings,
            &CleanupPolicy {
                enabled: true,
                confirmed_paths: vec![],
            },
        );
        assert!(matches!(
            actions.as_slice(),
            [CleanupAction::Unconfirmed { .. }]
        ));
        assert!(path.exists());

        // ③ 开关 + 对该路径的显式确认 → Removed，文件消失。
        let actions = cleanup_orphans(
            &findings,
            &CleanupPolicy {
                enabled: true,
                confirmed_paths: vec![path.clone()],
            },
        );
        assert!(matches!(
            actions.as_slice(),
            [CleanupAction::Removed { pid: 999999, .. }]
        ));
        assert!(!path.exists());
    }

    /// 存活锁在清理时必须被拒（与孤儿判定同一入口，双保险）。
    #[test]
    fn cleanup_never_removes_alive_lock() {
        let t = temp_roots("keepalive");
        let me = std::process::id();
        let path = forge_our_lock(&t, "alive.lock", &format!(r#"{{"pid": {me}}}"#));
        let findings = scan_locks(&t.roots, &fake_alive_for_own_pid());
        let actions = cleanup_orphans(
            &findings,
            &CleanupPolicy {
                enabled: true,
                confirmed_paths: vec![path.clone()],
            },
        );
        assert!(matches!(
            actions.as_slice(),
            [CleanupAction::Refused { .. }]
        ));
        assert!(path.exists(), "存活锁绝不被删除");
    }

    /// 诊断项管线：孤儿 → MISSING 且 detail 带路径与 pid；无锁 → OK。
    #[test]
    fn item_reports_missing_with_orphan_evidence_and_ok_when_clear() {
        let t = temp_roots("item");
        let item = orphan_locks_item(&t.roots, &fake_alive_for_own_pid());
        assert_eq!(item.id, "orphan_locks");
        assert_eq!(item.status, super::super::Status::Ok, "{}", item.detail);

        forge_our_lock(&t, "session.lock", r#"{"pid": 999999}"#);
        let item = orphan_locks_item(&t.roots, &fake_alive_for_own_pid());
        assert_eq!(
            item.status,
            super::super::Status::Missing,
            "{}",
            item.detail
        );
        assert!(item.detail.contains("999999"), "{}", item.detail);
        assert!(item.detail.contains("session.lock"), "{}", item.detail);
        assert!(!item.fix_hint.is_empty());
    }

    /// 不存在的锁位不产生噪声（空目录 → 一条 finding 都没有）。
    #[test]
    fn scan_skips_absent_targets() {
        let t = temp_roots("empty");
        let findings = scan_locks(&t.roots, &fake_alive_for_own_pid());
        assert!(
            findings.is_empty(),
            "不存在的锁位不得进入报告: {findings:?}"
        );
    }
}
