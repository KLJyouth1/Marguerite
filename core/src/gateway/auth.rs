//! 网关本地认证：token 生成 / 持久化 / 校验
//!
//! 网关仅监听回环 127.0.0.1；token 用于防止本机其他进程/网页意外驱动
//! 引擎。token 存于 `~/.marguerite/gateway-token`，首次启动生成。

use std::fs;
use std::path::PathBuf;

use anyhow::Result;
use rand::RngCore;

/// token 文件相对数据目录的路径
const TOKEN_FILE: &str = "gateway-token";

/// 生成新的本地 token（32 字节随机，base64url 编码）
pub fn generate_token() -> String {
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    use base64::Engine;
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

fn token_path(data_dir: &std::path::Path) -> PathBuf {
    data_dir.join(TOKEN_FILE)
}

/// 实例指针目录：跟随**数据目录**解析，与 token、经验台账等走同一套规则。
///
/// 照片文件曾固定落在 `%LOCALAPPDATA%\Marguerite\instances`：隔离运行（五个环境变量
/// 全指向临时目录）时，它仍会写真实用户目录，等于隔离漏了一个口子——实测在
/// `D:\tmp` 隔离启动后，真实 profile 里多出 `instances/18790.json`。
/// 现在改为 `<data_dir>/instances`：`MARGUERITE_DATA_DIR` 一动，它跟着动。
pub fn instance_pointer_dir_for(data_dir: &std::path::Path) -> PathBuf {
    data_dir.join("instances")
}

/// 旧版固定位置（`%LOCALAPPDATA%\Marguerite\instances`），只用于清理残片。
pub fn legacy_instance_pointer_dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(dirs::data_local_dir)
        .map(|base| base.join("Marguerite").join("instances"))
}

pub fn instance_pointer_dir() -> PathBuf {
    instance_pointer_dir_for(&crate::persistence::config::Config::data_dir())
}

/// 实例指针路径：`<instance_pointer_dir>/<port>.json`。
pub fn instance_pointer_path(port: u16) -> PathBuf {
    instance_pointer_dir().join(format!("{port}.json"))
}

/// 指针内容：**只有定位信息，绝不含 token 本身**。
///
/// `pid` / `startedAtMs` 用于识别「强制结束留下的残片」：进程已不在即视为陈旧。
fn instance_pointer_body(port: u16, data_dir: &std::path::Path) -> serde_json::Value {
    serde_json::json!({
        "port": port,
        "dataDir": data_dir.to_string_lossy(),
        "tokenPath": token_path(data_dir).to_string_lossy(),
        "pid": std::process::id(),
        "startedAtMs": chrono::Utc::now().timestamp_millis(),
    })
}

/// 进程是否还活着（Windows: OpenProcess；Unix: kill(pid, 0)）。
pub fn process_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
        // SAFETY: 只查询存活，不读进程内存；句柄立即关闭。
        unsafe {
            match OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                Ok(handle) => {
                    let _ = CloseHandle(handle);
                    true
                }
                Err(_) => false,
            }
        }
    }
    #[cfg(not(windows))]
    {
        // SAFETY: signal 0 只做存在性检查，不投递信号。
        unsafe { libc::kill(pid as i32, 0) == 0 }
    }
}

/// 陈旧判定：解析失败、pid 缺失/为 0/进程已不在、或 dataDir 已不存在。
///
/// `alive` 由调用方注入，单测不需要真进程。
pub fn pointer_is_stale(raw: &str, alive: impl Fn(u32) -> bool) -> bool {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(raw) else {
        return true;
    };
    let pid = value
        .get("pid")
        .and_then(|v| v.as_u64())
        .unwrap_or(0)
        .try_into()
        .unwrap_or(0u32);
    if pid == 0 || !alive(pid) {
        return true;
    }
    // pid 还活着但数据目录已被删掉（换目录/清临时目录后的残片）同样视为陈旧。
    match value.get("dataDir").and_then(|v| v.as_str()) {
        Some(dir) if !dir.is_empty() => !std::path::Path::new(dir).exists(),
        _ => true,
    }
}

/// 清掉指定目录里指向已死进程的指针；返回被删除的文件。
pub fn sweep_stale_pointers_in(dir: &std::path::Path) -> Vec<PathBuf> {
    let mut removed = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return removed;
    };
    let own = std::process::id();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let Ok(raw) = fs::read_to_string(&path) else {
            continue;
        };
        // 自己刚写的那一份不能扫掉。
        if raw.contains(&format!("\"pid\":{own}")) {
            continue;
        }
        if pointer_is_stale(&raw, process_alive) && fs::remove_file(&path).is_ok() {
            removed.push(path);
        }
    }
    removed
}

/// 启动时扫一遍：当前数据目录 + 旧版固定目录。
pub fn sweep_stale_instance_pointers() -> Vec<PathBuf> {
    let mut removed = sweep_stale_pointers_in(&instance_pointer_dir());
    if let Some(legacy) = legacy_instance_pointer_dir() {
        if legacy != instance_pointer_dir() {
            removed.extend(sweep_stale_pointers_in(&legacy));
        }
    }
    removed
}

/// 正常退出时删除自己的指针。
pub fn remove_instance_pointer(port: u16) {
    if let Err(err) = fs::remove_file(instance_pointer_path(port)) {
        tracing::debug!(error = %err, port, "实例指针删除失败");
    }
}

/// 把实例指针写入指定目录（单测用；生产走 [`write_instance_pointer`]）。
pub fn write_instance_pointer_at(
    dir: &std::path::Path,
    port: u16,
    data_dir: &std::path::Path,
) -> Result<PathBuf> {
    fs::create_dir_all(dir)?;
    let path = dir.join(format!("{port}.json"));
    let body = instance_pointer_body(port, data_dir);
    crate::persistence::write_json_atomic(&path, &body.to_string())?;
    Ok(path)
}

/// 网关启动时写入本实例指针（失败只告警：脚本会回落到旧路径）。
pub fn write_instance_pointer(port: u16) -> Result<PathBuf> {
    write_instance_pointer_at(
        &instance_pointer_dir(),
        port,
        &crate::persistence::config::Config::data_dir(),
    )
}

/// 加载或创建 token（数据目录不存在则先创建）
pub fn load_or_create_token(data_dir: &std::path::Path) -> Result<String> {
    fs::create_dir_all(data_dir)?;
    let path = token_path(data_dir);
    match fs::read_to_string(&path) {
        Ok(raw) => {
            let t = raw.trim();
            if !t.is_empty() {
                // 旧版本用默认 umask 落盘（同机其他用户可读）；这里对既有安装补一次收紧。
                // 权限收紧保持 best-effort，但失败必须可见，不能静默宣称已经收紧。
                if let Err(e) = crate::persistence::harden_private_file(&path) {
                    tracing::warn!(path = %path.display(), err = %e, "既有网关 token 权限收紧失败");
                }
                return Ok(t.to_string());
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        // 读取失败不等于文件不存在：权限错误、非法 UTF-8、临时 I/O 故障都不能
        // 触发重新生成并覆盖原 token，否则重启会无故让所有客户端失效。
        Err(e) => return Err(e.into()),
    }
    let token = generate_token();
    // R13：原子写。此处虽是短文本，但 `fs::write` 先截断——若在截断与写入之间
    // 崩溃，下次启动读到空 token 会**重新生成**，所有已连接的客户端 token 集体失效
    // （用户看到的是「刚打开就要求重新配对」）。
    crate::persistence::write_json_atomic(&path, &token)?;
    // 这个 token 等于本机网关的 bearer 凭据（拿到即可驱动引擎），必须属主独占。
    if let Err(e) = crate::persistence::harden_private_file(&path) {
        tracing::warn!(path = %path.display(), err = %e, "新建网关 token 权限收紧失败");
    }
    Ok(token)
}

/// 校验提供的 token 是否与服务端一致（恒定时间比较，避免时序侧信道）
pub fn verify(token: &str, expected: &str) -> bool {
    if token.len() != expected.len() {
        return false;
    }
    let mut diff = 0u8;
    for (a, b) in token.bytes().zip(expected.bytes()) {
        diff |= a ^ b;
    }
    diff == 0
}

/// REST 面的本地 token 请求头（与 WS 的 `connect.params.token` 同源）。
pub const TOKEN_HEADER: &str = "x-marguerite-token";

/// 从 REST 请求中提取 token：优先 `x-marguerite-token`，其次 `Authorization: Bearer`，
/// 最后允许 `?token=`（仅用于无法自定义请求头的同源下载/iframe 场景）。
///
/// 为什么不接受 Cookie：前端已统一用 Authorization 头；引入 Cookie 会扩大 CSRF 面，
/// 且 WebView 与浏览器对 SameSite 的行为不一致，难以保证「四端一致」。
pub fn token_from_request(
    headers: &axum::http::HeaderMap,
    uri: Option<&axum::http::Uri>,
) -> Option<String> {
    if let Some(raw) = headers.get(TOKEN_HEADER).and_then(|v| v.to_str().ok()) {
        let t = raw.trim();
        if !t.is_empty() {
            return Some(t.to_string());
        }
    }
    if let Some(raw) = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
    {
        let raw = raw.trim();
        if let Some(t) = raw
            .strip_prefix("Bearer ")
            .or_else(|| raw.strip_prefix("bearer "))
        {
            let t = t.trim();
            if !t.is_empty() {
                return Some(t.to_string());
            }
        }
    }
    if let Some(query) = uri.and_then(|u| u.query()) {
        for pair in query.split('&') {
            if let Some(v) = pair.strip_prefix("token=") {
                if !v.is_empty() {
                    return Some(v.to_string());
                }
            }
        }
    }
    None
}

/// REST 是否已授权（token 缺失/错误一律拒绝，fail-closed）。
pub fn rest_authorized(
    headers: &axum::http::HeaderMap,
    uri: Option<&axum::http::Uri>,
    expected: &str,
) -> bool {
    token_from_request(headers, uri)
        .map(|t| verify(&t, expected))
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_generate_token_is_urlsafe_and_unique() {
        let a = generate_token();
        let b = generate_token();
        assert_eq!(a.len(), 43, "32 字节 base64url 应为 43 字符");
        assert_ne!(a, b);
        assert!(!a.contains('+') && !a.contains('/') && !a.contains('='));
    }

    #[test]
    fn test_verify_constant_time_equality() {
        assert!(verify("abc", "abc"));
        assert!(!verify("abc", "abd"));
        assert!(!verify("abc", "abcd"));
        assert!(!verify("", "x"));
    }

    /// token 等价于本地网关的 bearer 凭据：落盘必须是 0600（不是默认 umask）。
    #[cfg(unix)]
    #[test]
    fn token_file_is_owner_only() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("marguerite-gw-mode-{}", uuid::Uuid::new_v4()));
        let _ = load_or_create_token(&dir).unwrap();
        let mode = fs::metadata(dir.join(TOKEN_FILE))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600, "gateway-token 必须只有属主可读写");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn invalid_existing_token_is_reported_without_overwrite() {
        let dir = std::env::temp_dir().join(format!(
            "marguerite-gw-invalid-token-{}",
            uuid::Uuid::new_v4()
        ));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join(TOKEN_FILE);
        let original = [0xff, 0xfe, 0xfd];
        fs::write(&path, original).unwrap();

        load_or_create_token(&dir).expect_err("既有 token 读取失败必须显式报错");
        assert_eq!(
            fs::read(&path).unwrap(),
            original,
            "读取失败不得被当成文件不存在而重新生成并覆盖"
        );
        fs::remove_dir_all(&dir).expect("清理临时目录");
    }

    #[test]
    fn test_load_or_create_token_roundtrip() {
        let dir = std::env::temp_dir().join(format!("marguerite-gw-test-{}", uuid::Uuid::new_v4()));
        let t1 = load_or_create_token(&dir).unwrap();
        let t2 = load_or_create_token(&dir).unwrap();
        assert_eq!(t1, t2, "二次加载应复用已落盘 token");
        assert!(verify(&t1, &t2));
        let _ = fs::remove_dir_all(&dir);
    }

    /// 实例指针只含定位信息：脚本可按它找到**本实例**的 token，且文件里不得出现
    /// token 明文（token 是 bearer 凭据，落到第二个文件就是把攻击面翻倍）。
    #[test]
    fn instance_pointer_carries_location_but_never_the_token() {
        let root = std::env::temp_dir().join(format!("marguerite-gw-ptr-{}", uuid::Uuid::new_v4()));
        let data = root.join("data");
        fs::create_dir_all(&data).unwrap();
        let secret = "S3CRET-TOKEN-MUST-NOT-LEAK";
        fs::write(data.join(TOKEN_FILE), secret).unwrap();

        let path =
            write_instance_pointer_at(&root.join("instances"), 18790, &data).expect("写实例指针");
        let raw = fs::read_to_string(&path).unwrap();
        assert!(!raw.contains(secret), "指针文件绝不能写入 token：{raw}");

        let value: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(value["port"], 18790);
        assert_eq!(
            value["dataDir"].as_str().unwrap(),
            data.to_string_lossy().as_ref()
        );
        assert_eq!(
            value["tokenPath"].as_str().unwrap(),
            data.join(TOKEN_FILE).to_string_lossy().as_ref()
        );
        assert_eq!(
            value.as_object().unwrap().len(),
            5,
            "只允许 port/dataDir/tokenPath/pid/startedAtMs 五个定位键：{raw}"
        );
        assert_eq!(value["pid"], std::process::id());
        let _ = fs::remove_dir_all(&root);
    }

    /// 隔离运行必须把指针写进隔离数据目录，而不是真实 profile。
    #[test]
    fn instance_pointer_follows_the_data_dir_so_isolation_never_writes_the_real_profile() {
        let root = std::env::temp_dir().join(format!("marguerite-gw-iso-{}", uuid::Uuid::new_v4()));
        let data = root.join("data");
        fs::create_dir_all(&data).unwrap();
        let dir = instance_pointer_dir_for(&data);
        assert_eq!(dir, data.join("instances"));
        // 隔离目录与真实 profile 目录必须不同源：前者跟着 data_dir 走。
        assert!(dir.starts_with(&data));
        let path = write_instance_pointer_at(&dir, 18790, &data).unwrap();
        assert_eq!(path, data.join("instances").join("18790.json"));
        let _ = fs::remove_dir_all(&root);
    }

    /// 强制结束留下的残片：pid 已死 / 缺 pid / 数据目录已消失 → 识别为陈旧并清掉；
    /// 活着的实例指针必须保留。
    #[test]
    fn stale_instance_pointers_are_detected_and_swept_but_live_ones_survive() {
        let root =
            std::env::temp_dir().join(format!("marguerite-gw-sweep-{}", uuid::Uuid::new_v4()));
        let dir = root.join("instances");
        fs::create_dir_all(&dir).unwrap();
        let live_dir = root.join("live-data");
        let dead_dir = root.join("dead-data");
        fs::create_dir_all(&live_dir).unwrap();
        fs::create_dir_all(&dead_dir).unwrap();
        let own = std::process::id();

        // 活着的另一个实例（用当前进程 pid 模拟存活）
        let live = serde_json::json!({
            "port": 18790, "dataDir": live_dir.to_string_lossy(),
            "tokenPath": live_dir.join("gateway-token").to_string_lossy(),
            "pid": own, "startedAtMs": 0
        })
        .to_string();
        fs::write(dir.join("18790.json"), &live).unwrap();

        // 被强制结束的实例：pid 已不在
        let dead = serde_json::json!({
            "port": 18801, "dataDir": dead_dir.to_string_lossy(),
            "tokenPath": dead_dir.join("gateway-token").to_string_lossy(),
            "pid": 999999, "startedAtMs": 0
        })
        .to_string();
        fs::write(dir.join("18801.json"), &dead).unwrap();

        // 缺 pid 的旧格式
        fs::write(
            dir.join("18802.json"),
            r#"{"port":18802,"dataDir":"x","tokenPath":"y"}"#,
        )
        .unwrap();

        // 纯函数判定：不依赖真进程
        assert!(pointer_is_stale(&dead, |_| false));
        assert!(!pointer_is_stale(&live, |_| true));
        assert!(pointer_is_stale(
            r#"{"port":18802,"dataDir":"x","tokenPath":"y"}"#,
            |_| true
        ));
        assert!(pointer_is_stale("not-json", |_| true));

        let removed = sweep_stale_pointers_in(&dir);
        assert_eq!(removed.len(), 2, "只清陈旧的两份：{removed:?}");
        assert!(dir.join("18790.json").exists(), "活实例指针不得被删");
        assert!(!dir.join("18801.json").exists());
        assert!(!dir.join("18802.json").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn test_rest_token_sources_and_fail_closed() {
        use axum::http::{HeaderMap, HeaderValue, Uri};

        let mut h = HeaderMap::new();
        h.insert(TOKEN_HEADER, HeaderValue::from_static("abc"));
        assert_eq!(token_from_request(&h, None).as_deref(), Some("abc"));
        assert!(rest_authorized(&h, None, "abc"));
        assert!(!rest_authorized(&h, None, "xyz"));

        let mut h2 = HeaderMap::new();
        h2.insert(
            axum::http::header::AUTHORIZATION,
            HeaderValue::from_static("Bearer e2e-test-token"),
        );
        assert!(rest_authorized(&h2, None, "e2e-test-token"));

        let uri: Uri = "/api/approvals?x=1&token=e2e-test-token".parse().unwrap();
        let empty = HeaderMap::new();
        assert!(rest_authorized(&empty, Some(&uri), "e2e-test-token"));

        // 缺失/错误一律拒绝（fail-closed）
        assert!(!rest_authorized(&HeaderMap::new(), None, "e2e-test-token"));
        assert!(!rest_authorized(
            &HeaderMap::new(),
            Some(&"/api/approvals?token=wrong".parse::<Uri>().unwrap()),
            "e2e-test-token"
        ));
    }
}
