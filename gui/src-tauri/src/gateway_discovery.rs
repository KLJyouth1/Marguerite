//! D-1/D-2：活网关实例发现 + 端口覆盖解析（壳侧启动 preflight，工单 #24 批次 C）。
//!
//! 复用 core 既有的实例指针基础设施（`core/src/gateway/auth.rs`）：
//! 网关启动时写 `<dataDir>/instances/<port>.json`，内容只有定位信息
//! `{port, dataDir, tokenPath, pid, startedAtMs}`，**绝不含 token 本身**。
//!
//! 本模块只做三件事：
//! 1. 只读扫描指针文件并解析（[`scan_instance_pointers`] / [`parse_instance_pointer`]）；
//! 2. 纯函数选出「同数据目录的活跃实例」端口（[`select_attach_port`]，判活注入，可单测）；
//! 3. 解析 `MARGUERITE_GATEWAY_PORT` 端口覆盖（D-2，解除 18790 编译期钉死）。
//!
//! 安全纪律：
//! - 壳**从不读取 token 文件**。附着时令牌仍走现有安全通道——网关把 `data-ws-token`
//!   注入它托管的 `/control/` 页面（core `server.rs::maybe_inject_index`），主窗口加载
//!   该页面即完成鉴权；指针里的 `tokenPath` 字段刻意不解析、不使用、不落日志。
//! - 所有探测只打回环 `127.0.0.1`（由调用方 lib.rs 的探针保证），不开放公网。
//! - 死指针只忽略不删除：清理是 core 网关启动时 `sweep_stale_instance_pointers` 的职责，
//!   壳在附着路径上对他人数据目录保持只读。

use std::path::Path;

/// 端口覆盖环境变量（D-2）。值为十进制端口号（1..=65535）；空串/非法值视为未设置。
pub const PORT_OVERRIDE_ENV: &str = "MARGUERITE_GATEWAY_PORT";

/// 实例指针的定位字段（刻意不含 `tokenPath`：壳不需要、也绝不应触碰令牌文件）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstancePointer {
    pub port: u16,
    pub data_dir: String,
    pub pid: u32,
    pub started_at_ms: i64,
}

/// 解析一份指针 JSON（纯函数）。缺字段/类型不对/端口为 0 一律视为残片返回 None。
pub fn parse_instance_pointer(raw: &str) -> Option<InstancePointer> {
    let value: serde_json::Value = serde_json::from_str(raw).ok()?;
    let port = u16::try_from(value.get("port")?.as_u64()?).ok()?;
    if port == 0 {
        return None;
    }
    let data_dir = value.get("dataDir")?.as_str()?.to_string();
    if data_dir.is_empty() {
        return None;
    }
    let pid = u32::try_from(value.get("pid")?.as_u64()?).ok()?;
    // 旧指针可能没有启动时刻：缺失记 0（排序时自然靠后），不影响判活。
    let started_at_ms = value
        .get("startedAtMs")
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    Some(InstancePointer {
        port,
        data_dir,
        pid,
        started_at_ms,
    })
}

/// 只读扫描 `<dataDir>/instances/*.json`。目录不存在/不可读/单文件损坏都静默跳过
/// （发现是增强路径，任何失败都退回默认端口，绝不阻断启动）。
pub fn scan_instance_pointers(data_dir: &Path) -> Vec<InstancePointer> {
    let dir = data_dir.join("instances");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let Ok(raw) = std::fs::read_to_string(&path) else {
            continue;
        };
        if let Some(pointer) = parse_instance_pointer(&raw) {
            out.push(pointer);
        }
    }
    out
}

/// 数据目录比较前的归一化：统一分隔符、去尾部分隔符；Windows 再折叠大小写
/// （`C:\Users\X` 与 `c:/users/x/` 是同一个目录）。不做 canonicalize：
/// 指针里的目录可能已被删除，且 UNC 前缀会引入更多歧义。
pub fn normalize_data_dir_str(raw: &str) -> String {
    let unified = raw.replace('\\', "/");
    let trimmed = unified.trim_end_matches('/');
    if cfg!(windows) {
        trimmed.to_lowercase()
    } else {
        trimmed.to_string()
    }
}

/// 两份数据目录路径是否指向同一目录（空串永不匹配）。
pub fn same_data_dir(a: &str, b: &str) -> bool {
    let a = normalize_data_dir_str(a);
    let b = normalize_data_dir_str(b);
    !a.is_empty() && a == b
}

/// 解析端口覆盖值（纯函数）：去空白后必须是 1..=65535 的十进制数。
pub fn parse_port_override(raw: Option<&str>) -> Option<u16> {
    let raw = raw?.trim();
    if raw.is_empty() {
        return None;
    }
    match raw.parse::<u16>() {
        Ok(0) | Err(_) => None,
        Ok(port) => Some(port),
    }
}

/// 从环境变量读端口覆盖；值非法时打一行 stderr 并忽略（退回默认解析路径）。
pub fn port_override_from_env() -> Option<u16> {
    let raw = std::env::var(PORT_OVERRIDE_ENV).ok()?;
    let port = parse_port_override(Some(&raw));
    if port.is_none() {
        eprintln!("[gateway] {PORT_OVERRIDE_ENV} 值无效（{raw:?}），忽略端口覆盖");
    }
    port
}

/// 从候选指针里选出可附着的端口（纯函数，判活与健康探测由调用方注入）。
///
/// 判据（全部满足才算「同数据目录的活跃实例」）：
/// 1. 指针 `dataDir` 与本进程数据目录归一化后一致（跨端口同目录才是 D-1 的争用场景；
///    不同数据目录的实例可以合法共存，不附着）；
/// 2. `pid` 非 0、不是本进程自己（启动早期本进程尚未写指针，出现即 PID 复用残片）、
///    且 `alive(pid)` 为真；
/// 3. `health_ok(port)` 为真——调用方负责真实 `GET /api/health`（200 + engine=rust +
///    status=ok，带 data_dir 时还须与本地一致）。进程活着但端口不应答的残片不附着。
///
/// 多个活实例时取**最近启动**的一个（startedAtMs 降序）；时刻相同按端口升序，
/// 保证选择不依赖目录枚举顺序（确定性，可单测）。
pub fn select_attach_port(
    pointers: &[InstancePointer],
    own_data_dir: &Path,
    own_pid: u32,
    alive: impl Fn(u32) -> bool,
    health_ok: impl Fn(u16) -> bool,
) -> Option<u16> {
    let own = own_data_dir.to_string_lossy();
    let mut candidates: Vec<&InstancePointer> = pointers
        .iter()
        .filter(|p| p.pid != 0 && p.pid != own_pid)
        .filter(|p| same_data_dir(&p.data_dir, &own))
        .filter(|p| alive(p.pid))
        .filter(|p| health_ok(p.port))
        .collect();
    candidates.sort_by(|a, b| {
        b.started_at_ms
            .cmp(&a.started_at_ms)
            .then(a.port.cmp(&b.port))
    });
    candidates.first().map(|p| p.port)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pointer(port: u16, data_dir: &str, pid: u32, started_at_ms: i64) -> InstancePointer {
        InstancePointer {
            port,
            data_dir: data_dir.to_string(),
            pid,
            started_at_ms,
        }
    }

    #[test]
    fn parses_real_pointer_shape_without_touching_token_path() {
        // 与 core auth::instance_pointer_body 同形（tokenPath 是路径不是令牌；
        // 本模块刻意不解析它——壳从不读令牌文件）。
        let raw = r#"{"port":18791,"dataDir":"C:\\Users\\me\\AppData\\Local\\Marguerite","tokenPath":"C:\\Users\\me\\AppData\\Local\\Marguerite\\gateway-token","pid":4242,"startedAtMs":1796271573533}"#;
        let parsed = parse_instance_pointer(raw).expect("合法指针必须能解析");
        assert_eq!(parsed.port, 18791);
        assert_eq!(parsed.pid, 4242);
        assert_eq!(parsed.started_at_ms, 1_796_271_573_533);
        assert!(parsed.data_dir.contains("Marguerite"));
    }

    #[test]
    fn malformed_pointers_are_ignored_not_fatal() {
        assert!(parse_instance_pointer("{broken").is_none());
        assert!(parse_instance_pointer("{}").is_none());
        assert!(parse_instance_pointer(r#"{"port":0,"dataDir":"C:/x","pid":1}"#).is_none());
        assert!(parse_instance_pointer(r#"{"port":18790,"dataDir":"","pid":1}"#).is_none());
        assert!(parse_instance_pointer(r#"{"port":18790,"dataDir":"C:/x"}"#).is_none());
        // 端口超出 u16 / pid 超出 u32：残片，不 panic。
        assert!(parse_instance_pointer(r#"{"port":70000,"dataDir":"C:/x","pid":1}"#).is_none());
        // 缺 startedAtMs 的旧指针仍可解析（记 0）。
        let old = parse_instance_pointer(r#"{"port":18790,"dataDir":"C:/x","pid":7}"#).unwrap();
        assert_eq!(old.started_at_ms, 0);
    }

    #[test]
    fn port_override_accepts_only_valid_ports() {
        assert_eq!(parse_port_override(Some("18791")), Some(18791));
        assert_eq!(parse_port_override(Some(" 18791 ")), Some(18791));
        assert_eq!(parse_port_override(Some("65535")), Some(65535));
        assert_eq!(parse_port_override(Some("")), None);
        assert_eq!(parse_port_override(Some("   ")), None);
        assert_eq!(parse_port_override(None), None);
        assert_eq!(parse_port_override(Some("0")), None);
        assert_eq!(parse_port_override(Some("65536")), None);
        assert_eq!(parse_port_override(Some("-1")), None);
        assert_eq!(parse_port_override(Some("abc")), None);
        assert_eq!(parse_port_override(Some("18791.0")), None);
    }

    #[test]
    fn data_dir_comparison_normalizes_separators_and_trailing_slash() {
        assert!(same_data_dir(
            r"C:\Users\me\AppData\Local\Marguerite",
            "C:/Users/me/AppData/Local/Marguerite/"
        ));
        assert!(!same_data_dir("C:/a/Marguerite", "C:/b/Marguerite"));
        assert!(!same_data_dir("", ""));
        assert!(!same_data_dir("C:/a", ""));
        if cfg!(windows) {
            assert!(same_data_dir("C:/Users/ME/Data", "c:/users/me/data"));
        } else {
            assert!(!same_data_dir("/Home/Me/Data", "/home/me/data"));
        }
    }

    #[test]
    fn dead_pid_and_foreign_datadir_and_unhealthy_port_never_attach() {
        let own = Path::new("C:/data/Marguerite");
        let pointers = vec![
            pointer(18790, "C:/data/Marguerite", 100, 1), // pid 已死
            pointer(18791, "C:/other/Marguerite", 200, 2), // 不同数据目录
            pointer(18792, "C:/data/Marguerite", 300, 3), // 端口无健康应答
        ];
        let alive = |pid: u32| pid != 100;
        let health = |port: u16| port != 18792;
        assert_eq!(select_attach_port(&pointers, own, 999, alive, health), None);
    }

    #[test]
    fn own_pid_pointer_is_pid_reuse_debris_not_an_attach_target() {
        let own = Path::new("C:/data/Marguerite");
        let pointers = vec![pointer(18790, "C:/data/Marguerite", 999, 1)];
        assert_eq!(
            select_attach_port(&pointers, own, 999, |_| true, |_| true),
            None
        );
    }

    #[test]
    fn newest_live_same_datadir_instance_wins() {
        // D-1 实测现场的同形夹具：18790 死指针 + 18791 活实例，同一数据目录。
        let own = Path::new("C:/data/Marguerite");
        let pointers = vec![
            pointer(18790, "C:/data/Marguerite", 100, 10),
            pointer(18791, "C:/data/Marguerite", 200, 20),
        ];
        let alive = |pid: u32| pid == 200;
        assert_eq!(
            select_attach_port(&pointers, own, 999, alive, |_| true),
            Some(18791)
        );
        // 两个都活：取最近启动的，与枚举顺序无关。
        let both = |_: u32| true;
        assert_eq!(
            select_attach_port(&pointers, own, 999, both, |_| true),
            Some(18791)
        );
        let reversed: Vec<InstancePointer> = pointers.into_iter().rev().collect();
        assert_eq!(
            select_attach_port(&reversed, own, 999, both, |_| true),
            Some(18791)
        );
    }

    #[test]
    fn equal_start_times_break_ties_by_port_deterministically() {
        let own = Path::new("C:/data/Marguerite");
        let pointers = vec![
            pointer(18795, "C:/data/Marguerite", 200, 20),
            pointer(18791, "C:/data/Marguerite", 300, 20),
        ];
        assert_eq!(
            select_attach_port(&pointers, own, 999, |_| true, |_| true),
            Some(18791)
        );
    }

    #[test]
    fn scan_missing_directory_is_empty_not_error() {
        let missing = std::env::temp_dir().join(format!(
            "marguerite-discovery-missing-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        assert!(scan_instance_pointers(&missing).is_empty());
    }

    #[test]
    fn scan_reads_only_json_pointers_and_skips_debris() {
        let root = std::env::temp_dir().join(format!(
            "marguerite-discovery-scan-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let instances = root.join("instances");
        std::fs::create_dir_all(&instances).unwrap();
        std::fs::write(
            instances.join("18791.json"),
            r#"{"port":18791,"dataDir":"C:/data/Marguerite","pid":4242,"startedAtMs":5}"#,
        )
        .unwrap();
        std::fs::write(instances.join("broken.json"), "{oops").unwrap();
        std::fs::write(instances.join("notes.txt"), "ignored").unwrap();
        let found = scan_instance_pointers(&root);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].port, 18791);
        let _ = std::fs::remove_dir_all(&root);
    }
}
