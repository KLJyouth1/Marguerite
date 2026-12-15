//! 企业协同 SSH 方法族（collab.ssh.*）
//!
//! 管理 SSH 主机台账（list/add/remove），支持真实 ssh CLI 探测与远程执行。
//!
//! ## 主机密钥（TOFU）
//!
//! 非交互连接下 `StrictHostKeyChecking=ask` 没有 tty 可问，首次连接必然失败。
//! 这里统一用 `accept-new`：首次连接信任并写入 `known_hosts`（TOFU），
//! 之后密钥变更会被 ssh 拒绝并原样上报 `HOST_KEY_UNVERIFIED`。
//! 探测成功时回传 `known_hosts` 里该主机的指纹，便于人工核对——指纹取不到就
//! 明确为空，不编造。

use std::path::PathBuf;

use serde_json::{json, Value};

use crate::gateway::_helpers::param_str;
use crate::persistence::config::Config;
use crate::proc::SilentCommand;

/// 企业协同 SSH 主机台账条目（不存密码；仅存 host/user/port/key 路径）。
#[derive(serde::Serialize, serde::Deserialize, Clone)]
struct CollabSshEntry {
    name: String,
    host: String,
    port: u16,
    user: String,
    key: Option<String>,
}

const DEFAULT_SSH_PORT: u16 = 22;

fn collab_ssh_path() -> PathBuf {
    Config::data_dir().join("collab_ssh.json")
}

fn collab_ssh_load_from(path: &std::path::Path) -> Result<Vec<CollabSshEntry>, String> {
    let raw = match std::fs::read_to_string(path) {
        Ok(raw) => raw,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("读取 SSH 主机台账 {} 失败: {e}", path.display())),
    };
    serde_json::from_str(&raw)
        .map_err(|e| format!("解析 SSH 主机台账 {} 失败: {e}", path.display()))
}

fn collab_ssh_load() -> Result<Vec<CollabSshEntry>, String> {
    collab_ssh_load_from(&collab_ssh_path())
}

fn collab_ssh_save_to(path: &std::path::Path, entries: &[CollabSshEntry]) -> Result<(), String> {
    let raw = serde_json::to_string_pretty(entries)
        .map_err(|e| format!("序列化 SSH 主机台账失败: {e}"))?;
    crate::persistence::write_json_atomic(path, &raw)
        .map_err(|e| format!("保存 SSH 主机台账 {} 失败: {e}", path.display()))
}

fn collab_ssh_save(entries: &[CollabSshEntry]) -> Result<(), String> {
    collab_ssh_save_to(&collab_ssh_path(), entries)
}

fn ledger_error(code: &str, error: String) -> Value {
    json!({ "ok": false, "code": code, "error": error, "entries": [] })
}

fn parse_ssh_port(params: &Value) -> Result<u16, String> {
    let raw = match params.get("port") {
        None | Some(Value::Null) => return Ok(DEFAULT_SSH_PORT),
        Some(Value::Number(number)) => number
            .as_u64()
            .ok_or_else(|| "port 必须是 1..=65535 的整数".to_string())?,
        Some(Value::String(text)) => text
            .trim()
            .parse::<u64>()
            .map_err(|_| "port 必须是 1..=65535 的整数".to_string())?,
        Some(_) => return Err("port 必须是 1..=65535 的整数".to_string()),
    };
    u16::try_from(raw)
        .ok()
        .filter(|port| *port > 0)
        .ok_or_else(|| "port 必须是 1..=65535 的整数".to_string())
}

/// user/host 会直接拼进 ssh argv（`user@host`）：以 `-` 开头会被 ssh 解析为选项
/// （如 `-oProxyCommand=…` → 本地命令执行），空白/控制字符破坏参数边界，`@` 破坏 destination 结构。
fn validate_ssh_fields(user: &str, host: &str) -> Result<(), String> {
    for (label, value) in [("user", user), ("host", host)] {
        if value.starts_with('-') {
            return Err(format!("SSH {label} 不得以 - 开头（会被 ssh 解析为选项）"));
        }
        if value.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err(format!("SSH {label} 不得含空白或控制字符"));
        }
        if value.contains('@') {
            return Err(format!("SSH {label} 不得含 @"));
        }
    }
    Ok(())
}

/// 台账里可能已有旧版本写入的非法条目：probe/exec 使用前必须重新校验，不能只靠 add 入口。
fn validate_ssh_entry(entry: &CollabSshEntry) -> Result<(), String> {
    validate_ssh_fields(&entry.user, &entry.host)
}

/// collab.ssh.list：企业协同 SSH 主机台账。
pub fn collab_ssh_list() -> Value {
    match collab_ssh_load() {
        Ok(entries) => json!({ "ok": true, "entries": entries }),
        Err(error) => ledger_error("COLLAB_LEDGER_UNAVAILABLE", error),
    }
}

/// collab.ssh.add：新增/替换 SSH 主机（name 唯一）。
pub fn collab_ssh_add(params: &Value) -> Value {
    let entry = match parse_ssh_add_entry(params) {
        Ok(entry) => entry,
        Err(error) => return error,
    };
    let mut entries = match collab_ssh_load() {
        Ok(entries) => entries,
        Err(error) => return ledger_error("COLLAB_LEDGER_UNAVAILABLE", error),
    };
    entries.retain(|e| e.name != entry.name);
    entries.push(entry);
    if let Err(error) = collab_ssh_save(&entries) {
        return ledger_error("COLLAB_LEDGER_WRITE_FAILED", error);
    }
    json!({ "ok": true, "entries": entries })
}

/// 解析并校验 add 参数（不触碰台账，便于单测拒绝分支）。
fn parse_ssh_add_entry(params: &Value) -> Result<CollabSshEntry, Value> {
    let name = param_str(params, "name", "name", "").trim().to_string();
    let host = param_str(params, "host", "host", "").trim().to_string();
    let user = param_str(params, "user", "user", "").trim().to_string();
    if name.is_empty() || host.is_empty() || user.is_empty() {
        return Err(json!({ "ok": false, "error": "name/host/user 均不可为空" }));
    }
    if let Err(error) = validate_ssh_fields(&user, &host) {
        return Err(json!({ "ok": false, "code": "INVALID_PARAMS", "error": error }));
    }
    let port = parse_ssh_port(params)
        .map_err(|error| json!({ "ok": false, "code": "INVALID_PARAMS", "error": error }))?;
    let key = params
        .get("key")
        .and_then(Value::as_str)
        .map(String::from)
        .filter(|s| !s.is_empty());
    Ok(CollabSshEntry {
        name,
        host,
        port,
        user,
        key,
    })
}

fn remove_named_entry(entries: &mut Vec<CollabSshEntry>, name: &str) -> bool {
    let previous_len = entries.len();
    entries.retain(|entry| entry.name != name);
    entries.len() != previous_len
}

/// collab.ssh.remove：删除 SSH 主机。
pub fn collab_ssh_remove(params: &Value) -> Value {
    let name = param_str(params, "name", "name", "").trim();
    if name.is_empty() {
        return json!({ "ok": false, "error": "缺少 name" });
    }
    let mut entries = match collab_ssh_load() {
        Ok(entries) => entries,
        Err(error) => return ledger_error("COLLAB_LEDGER_UNAVAILABLE", error),
    };
    if !remove_named_entry(&mut entries, name) {
        return json!({
            "ok": false,
            "code": "COLLAB_HOST_NOT_FOUND",
            "error": "主机不存在",
            "entries": entries,
        });
    }
    if let Err(error) = collab_ssh_save(&entries) {
        return ledger_error("COLLAB_LEDGER_WRITE_FAILED", error);
    }
    json!({ "ok": true, "entries": entries })
}

/// collab.ssh.probe：真实 ssh CLI 探测（BatchMode 非交互，不弹密码）。
pub async fn collab_ssh_probe(params: &Value) -> Value {
    let name = param_str(params, "name", "name", "");
    let entries = match collab_ssh_load() {
        Ok(entries) => entries,
        Err(error) => return ledger_error("COLLAB_LEDGER_UNAVAILABLE", error),
    };
    let Some(entry) = entries.into_iter().find(|e| e.name == name) else {
        return json!({ "ok": false, "error": "主机不存在" });
    };
    probe_ssh_entry(&entry).await
}

/// POSIX shell 单引号转义（远端路径拼进 `cd` 时使用）。
fn shell_single_quote(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('\'');
    for c in value.chars() {
        if c == '\'' {
            out.push_str("'\\''");
        } else {
            out.push(c);
        }
    }
    out.push('\'');
    out
}

/// 远端工作目录 → `cd -- '<dir>' && ` 前缀；未指定时返回空前缀。
///
/// `--` 保证以 `-` 开头的目录名不会被 `cd` 当成选项；`&&` 保证进不去目录时
/// **直接失败**，而不是在错误的目录里执行任务。
fn cwd_prefix(cwd: Option<&str>) -> Result<String, String> {
    let Some(raw) = cwd.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(String::new());
    };
    if raw.chars().any(char::is_control) {
        return Err("cwd 不得含控制字符（换行/制表等）".to_string());
    }
    Ok(format!("cd -- {} && ", shell_single_quote(raw)))
}

/// 把 ssh stderr 归到可判定的失败类别，避免把「认证失败」和「网络不通」混成一句。
fn classify_ssh_failure(stderr: &str) -> &'static str {
    let s = stderr.to_ascii_lowercase();
    if s.contains("remote host identification has changed")
        || s.contains("host key verification failed")
    {
        "HOST_KEY_UNVERIFIED"
    } else if s.contains("permission denied")
        || s.contains("no supported authentication methods")
        || s.contains("too many authentication failures")
    {
        "AUTH_FAILED"
    } else if s.contains("could not resolve hostname") {
        "DNS_FAILED"
    } else if s.contains("connection refused") {
        "CONNECT_REFUSED"
    } else if s.contains("timed out") || s.contains("timeout") {
        "CONNECT_TIMEOUT"
    } else {
        "SSH_FAILED"
    }
}

/// 从本机默认 `known_hosts` 读出该主机已信任的指纹（取不到返回 None，不猜）。
fn known_host_fingerprint(host: &str, port: u16) -> Option<String> {
    let known = dirs::home_dir()?.join(".ssh").join("known_hosts");
    if !known.exists() {
        return None;
    }
    let needle = if port == DEFAULT_SSH_PORT {
        host.to_string()
    } else {
        format!("[{host}]:{port}")
    };
    let out = std::process::Command::new("ssh-keygen")
        .silent()
        .arg("-F")
        .arg(&needle)
        .arg("-l")
        .arg("-f")
        .arg(&known)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

/// ssh 选项语义：`-i` 必须在 destination 之前，否则会被当成远程命令的一部分。
///
/// `StrictHostKeyChecking=accept-new`：首次连接信任并落盘（TOFU），已记录主机的
/// 密钥变更仍会被拒绝——非交互环境下不能停留在 `ask`，否则新主机永远连不上。
fn build_ssh_args(entry: &CollabSshEntry, command: &str, connect_timeout: u64) -> Vec<String> {
    let mut args = vec![
        "-o".to_string(),
        "BatchMode=yes".to_string(),
        "-o".to_string(),
        "StrictHostKeyChecking=accept-new".to_string(),
        "-o".to_string(),
        format!("ConnectTimeout={connect_timeout}"),
        "-p".to_string(),
        entry.port.to_string(),
    ];
    if let Some(key) = &entry.key {
        args.push("-i".to_string());
        args.push(key.clone());
    }
    args.push(format!("{}@{}", entry.user, entry.host));
    args.push(command.to_string());
    args
}

/// probe 同样会在远端执行命令（`echo ok`）：与 exec 共用审批门，审批通过之前绝不 spawn。
async fn probe_ssh_entry(entry: &CollabSshEntry) -> Value {
    if let Err(error) = validate_ssh_entry(entry) {
        return json!({ "ok": false, "code": "INVALID_PARAMS", "error": error });
    }
    if let Some(blocked) =
        remote_command_approval_blocked(entry, "collab.ssh.probe", "echo ok").await
    {
        return blocked;
    }
    let started = std::time::Instant::now();
    let mut cmd = tokio::process::Command::new("ssh");
    cmd.silent().args(build_ssh_args(entry, "echo ok", 4));
    let elapsed = || started.elapsed().as_millis() as u64;
    match cmd.output().await {
        // 探测本身就是一次远端命令执行（echo ok），成功必须同时满足：
        // 进程成功退出 + 远端真的回了内容，两个条件缺一都不算「连上」。
        Ok(o) if o.status.success() => {
            let stdout = String::from_utf8_lossy(&o.stdout).trim().to_string();
            if stdout.is_empty() {
                return json!({
                    "ok": false,
                    "code": "SSH_EMPTY_PROBE",
                    "error": "ssh 退出成功但远端无输出，无法确认命令真的执行",
                    "durationMs": elapsed(),
                });
            }
            json!({
                "ok": true,
                "message": "SSH 连接成功",
                "exitCode": o.status.code(),
                "stdout": stdout,
                "durationMs": elapsed(),
                "hostKey": known_host_fingerprint(&entry.host, entry.port),
            })
        }
        Ok(o) => {
            let stderr = String::from_utf8_lossy(&o.stderr).trim().to_string();
            json!({
                "ok": false,
                "code": classify_ssh_failure(&stderr),
                "error": stderr,
                "exitCode": o.status.code(),
                "durationMs": elapsed(),
            })
        }
        Err(e) => json!({
            "ok": false,
            "code": "SSH_SPAWN_FAILED",
            "error": e.to_string(),
            "durationMs": elapsed(),
        }),
    }
}

/// collab.ssh.exec：在已登记主机上真实执行命令（BatchMode 非交互；
/// 超时默认取自适应预算 Standard 档，调用方可传 `timeoutSec` 覆盖）。
pub async fn collab_ssh_exec(params: &Value) -> Value {
    let name = param_str(params, "name", "name", "");
    let command = param_str(params, "command", "command", "");
    if command.is_empty() {
        return json!({ "ok": false, "error": "collab.ssh.exec 需要 command" });
    }
    let entries = match collab_ssh_load() {
        Ok(entries) => entries,
        Err(error) => return ledger_error("COLLAB_LEDGER_UNAVAILABLE", error),
    };
    let Some(entry) = entries.into_iter().find(|e| e.name == name) else {
        return json!({ "ok": false, "error": "主机不存在" });
    };
    exec_ssh_entry(&entry, command, params).await
}

/// W3.1：远程命令一律先过审批 —— 与工具回路共用同一条链路
/// （ApprovalGate → 全局注册表 → 控制台审批卡 → 裁决）。无宿主 / 拒绝 /
/// 超时都 fail-closed：**审批通过之前绝不 spawn ssh**。
async fn remote_command_approval_blocked(
    entry: &CollabSshEntry,
    method: &str,
    command: &str,
) -> Option<Value> {
    let mut approval_args = std::collections::HashMap::new();
    approval_args.insert("host".to_string(), entry.host.clone());
    approval_args.insert("user".to_string(), entry.user.clone());
    approval_args.insert("command".to_string(), command.to_string());
    let blocked = crate::agent::tool_cycle::suspend_for_remote_command(
        crate::guard::gateway::agent_gate(),
        crate::guard::gateway::agent_approval_host_present(),
        None,
        method,
        &approval_args,
    )
    .await?;
    Some(match blocked {
        crate::agent::tool_cycle::ToolResult::Error { message, code } => {
            json!({ "ok": false, "code": code, "error": message })
        }
        _ => json!({
            "ok": false,
            "code": "APPROVAL_BLOCKED",
            "error": "审批未通过，未执行远程命令",
        }),
    })
}

/// 执行单个台账条目（审批 → spawn ssh）。抽成独立函数便于单测验证
/// 「审批未通过时绝不 spawn」——测试不必写真实用户数据目录的台账文件。
async fn exec_ssh_entry(entry: &CollabSshEntry, command: &str, params: &Value) -> Value {
    if let Err(error) = validate_ssh_entry(entry) {
        return json!({ "ok": false, "code": "INVALID_PARAMS", "error": error });
    }
    let cwd = param_str(params, "cwd", "cwd", "").trim().to_string();
    let prefix = match cwd_prefix(if cwd.is_empty() {
        None
    } else {
        Some(cwd.as_str())
    }) {
        Ok(prefix) => prefix,
        Err(error) => return json!({ "ok": false, "code": "INVALID_PARAMS", "error": error }),
    };
    // 审批对象必须是**真正要执行的整条命令**（含 cd 前缀），否则审批看到的
    // 和实际跑的不是一回事。
    let full_command = format!("{prefix}{command}");
    if let Some(blocked) =
        remote_command_approval_blocked(entry, "collab.ssh.exec", &full_command).await
    {
        return blocked;
    }
    let started = std::time::Instant::now();
    let mut cmd = tokio::process::Command::new("ssh");
    cmd.silent().args(build_ssh_args(entry, &full_command, 8));
    let fut = cmd.output();
    // 超时可由调用方声明（模型给出的 `timeoutSec` / `timeout_sec`），
    // 未声明时按自适应预算的 Standard 档（300s）；仍钳制在 5s..1800s。
    // 历史值固定 60s：远程编译/打包类命令必然超时。
    let declared = ["timeoutSec", "timeout_sec", "timeout"]
        .iter()
        .find_map(|key| params.get(*key))
        .and_then(|value| match value {
            Value::Number(n) => n.as_u64(),
            Value::String(s) => s.trim().parse::<u64>().ok(),
            _ => None,
        });
    let secs = declared
        .unwrap_or_else(|| {
            crate::agent::budget_policy::resolve("[[budget:standard]]", 1, 0)
                .step_timeout
                .as_secs()
        })
        .clamp(5, crate::agent::budget_policy::MAX_STEP_SECS);
    // 耗时必须在命令结束后读，不能在此之前取样（否则永远是 0ms）。
    let elapsed = || started.elapsed().as_millis() as u64;
    match tokio::time::timeout(std::time::Duration::from_secs(secs), fut).await {
        Err(_) => json!({
            "ok": false,
            "code": "SSH_EXEC_TIMEOUT",
            "error": format!("命令执行超时（{secs}s）"),
            "durationMs": elapsed(),
            "cwd": cwd,
        }),
        Ok(Err(e)) => json!({
            "ok": false,
            "code": "SSH_SPAWN_FAILED",
            "error": e.to_string(),
            "durationMs": elapsed(),
            "cwd": cwd,
        }),
        Ok(Ok(o)) => {
            let stderr = String::from_utf8_lossy(&o.stderr).trim().to_string();
            let ok = o.status.success();
            // 非零退出是命令的结论，不是连接故障；只有失败时才分类 stderr。
            let code = if ok {
                Value::Null
            } else {
                Value::String(classify_ssh_failure(&stderr).to_string())
            };
            json!({
                "ok": ok,
                "code": code,
                "exitCode": o.status.code(),
                "stdout": String::from_utf8_lossy(&o.stdout).trim().to_string(),
                "stderr": stderr,
                "durationMs": elapsed(),
                "cwd": cwd,
            })
        }
    }
}

#[cfg(test)]
mod approval_guard_tests {
    use super::*;
    use serde_json::json;

    fn fake_entry() -> CollabSshEntry {
        CollabSshEntry {
            name: "probe".into(),
            host: "127.0.0.1".into(),
            port: DEFAULT_SSH_PORT,
            user: "nobody".into(),
            key: None,
        }
    }

    #[test]
    fn ssh_port_rejects_zero_and_u16_overflow() {
        assert_eq!(parse_ssh_port(&json!({})), Ok(DEFAULT_SSH_PORT));
        assert_eq!(parse_ssh_port(&json!({"port": "2222"})), Ok(2222));
        assert!(parse_ssh_port(&json!({"port": 0})).is_err());
        assert!(parse_ssh_port(&json!({"port": u64::from(u16::MAX) + 1})).is_err());
    }

    #[test]
    fn corrupt_ledger_is_an_error_not_an_empty_host_list() {
        let dir = crate::tests::test_serialization::unique_temp_path("collab-corrupt-ledger");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("collab_ssh.json");
        std::fs::write(&path, "{not-json").unwrap();
        let error = match collab_ssh_load_from(&path) {
            Err(error) => error,
            Ok(_) => panic!("损坏台账必须返回错误"),
        };
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(error.contains("解析 SSH 主机台账"), "{error}");
    }

    #[test]
    fn removing_an_unknown_name_does_not_report_a_change() {
        let mut entries = vec![fake_entry()];
        assert!(!remove_named_entry(&mut entries, "missing"));
        assert_eq!(entries.len(), 1);
        assert!(remove_named_entry(&mut entries, "probe"));
        assert!(entries.is_empty());
    }

    /// W3.1：远程命令在批准之前**绝不 spawn ssh**。
    /// 单元测试环境没有审批宿主：直接 `APPROVAL_UNAVAILABLE`（无人可裁决，已与用户拒绝分开），
    /// 或走 10ms 短门超时（`APPROVAL_TIMEOUT`，见 `agent_gate()` 的 cfg(test) 分支）。
    #[tokio::test]
    async fn remote_exec_is_blocked_before_ssh_spawn_without_approval() {
        let _singleton_guard = crate::tests::test_serialization::lock().await;
        let out = exec_ssh_entry(&fake_entry(), "echo should-not-run", &json!({})).await;
        assert_eq!(out["ok"], false, "{out}");
        let code = out["code"].as_str().unwrap_or("");
        assert!(
            [
                "APPROVAL_TIMEOUT",
                "APPROVAL_DENIED",
                "APPROVAL_PENDING",
                "APPROVAL_UNAVAILABLE"
            ]
            .contains(&code),
            "必须由审批分支拒绝，实际: {out}"
        );
        // 批准前不得执行：没有 ssh 的 stdout/exitCode，也没有「命令执行超时」文案。
        assert!(out.get("stdout").is_none(), "{out}");
        assert!(out.get("exitCode").is_none(), "{out}");
        assert!(
            !out["error"].as_str().unwrap_or("").contains("命令执行超时"),
            "不应走到 spawn 后的超时分支: {out}"
        );
    }

    #[test]
    fn ssh_add_rejects_option_injection_and_bad_characters() {
        let cases = [
            json!({"name": "h", "host": "example.invalid", "user": "-oProxyCommand=touch pwned"}),
            json!({"name": "h", "host": "-oProxyCommand=touch pwned", "user": "alice"}),
            json!({"name": "h", "host": "example.invalid", "user": "alice@evil"}),
            json!({"name": "h", "host": "example.invalid@evil", "user": "alice"}),
            json!({"name": "h", "host": "bad host", "user": "alice"}),
            json!({"name": "h", "host": "example.invalid", "user": "bad\tuser"}),
            json!({"name": "h", "host": "bad\nhost", "user": "alice"}),
        ];
        for params in cases {
            let out = match parse_ssh_add_entry(&params) {
                Err(out) => out,
                Ok(_) => panic!("非法参数必须被拒绝: {params}"),
            };
            assert_eq!(out["ok"], false, "{out}");
            assert_eq!(out["code"], "INVALID_PARAMS", "{out}");
        }
        let valid = json!({"name": "h", "host": "example.invalid", "user": "alice"});
        assert!(parse_ssh_add_entry(&valid).is_ok());
    }

    #[test]
    fn build_ssh_args_places_identity_before_destination_and_command_last() {
        let mut entry = fake_entry();
        entry.key = Some("id_ed25519".into());
        let args = build_ssh_args(&entry, "echo ok", 4);
        let destination = format!("{}@{}", entry.user, entry.host);
        let dest_pos = args
            .iter()
            .position(|a| *a == destination)
            .expect("destination 必须在参数里");
        let key_flag = args
            .iter()
            .position(|a| a == "-i")
            .expect("-i 必须在参数里");
        assert_eq!(args[key_flag + 1], "id_ed25519");
        assert!(
            key_flag + 1 < dest_pos,
            "-i 必须在 destination 之前: {args:?}"
        );
        assert_eq!(args.last().unwrap(), "echo ok");
        assert!(
            dest_pos < args.len() - 1,
            "destination 必须在 command 之前: {args:?}"
        );
        let no_key = build_ssh_args(&fake_entry(), "echo ok", 4);
        assert!(!no_key.iter().any(|a| a == "-i"));
    }

    /// cwd 必须：空值不加前缀、含单引号正确转义、含控制字符直接拒绝。
    /// 失败要 fail-closed —— 绝不能把一个可疑目录拼进远端命令。
    #[test]
    fn cwd_prefix_is_quoted_and_fails_closed() {
        assert_eq!(cwd_prefix(None).unwrap(), "");
        assert_eq!(cwd_prefix(Some("   ")).unwrap(), "");
        assert_eq!(
            cwd_prefix(Some("/srv/app")).unwrap(),
            "cd -- '/srv/app' && "
        );
        assert_eq!(
            cwd_prefix(Some("/srv/it's")).unwrap(),
            "cd -- '/srv/it'\\''s' && "
        );
        assert!(cwd_prefix(Some("/srv\nrm -rf /")).is_err());
        assert!(cwd_prefix(Some("/srv\tapp")).is_err());
    }

    /// 失败类别不得被拍平成一句「连接失败」：认证问题与网络问题后续处置完全不同。
    #[test]
    fn ssh_failures_are_classified() {
        assert_eq!(
            classify_ssh_failure("Host key verification failed."),
            "HOST_KEY_UNVERIFIED"
        );
        assert_eq!(
            classify_ssh_failure("Permission denied (publickey)."),
            "AUTH_FAILED"
        );
        assert_eq!(
            classify_ssh_failure("ssh: Could not resolve hostname nope.invalid"),
            "DNS_FAILED"
        );
        assert_eq!(
            classify_ssh_failure("connect to host h port 22: Connection refused"),
            "CONNECT_REFUSED"
        );
        assert_eq!(
            classify_ssh_failure("banner exchange: Connection timed out"),
            "CONNECT_TIMEOUT"
        );
        assert_eq!(classify_ssh_failure("something else"), "SSH_FAILED");
    }

    #[tokio::test]
    async fn illegal_ledger_entry_is_rejected_before_probe_spawn() {
        let _singleton_guard = crate::tests::test_serialization::lock().await;
        let mut entry = fake_entry();
        entry.user = "-oProxyCommand=touch pwned".into();
        let out = probe_ssh_entry(&entry).await;
        assert_eq!(out["ok"], false, "{out}");
        assert_eq!(out["code"], "INVALID_PARAMS", "{out}");
        assert!(out.get("stdout").is_none(), "{out}");
    }

    #[tokio::test]
    async fn illegal_ledger_entry_is_rejected_before_exec_spawn() {
        let _singleton_guard = crate::tests::test_serialization::lock().await;
        let mut entry = fake_entry();
        entry.host = "bad host".into();
        let out = exec_ssh_entry(&entry, "echo should-not-run", &json!({})).await;
        assert_eq!(out["ok"], false, "{out}");
        assert_eq!(out["code"], "INVALID_PARAMS", "{out}");
        assert!(out.get("exitCode").is_none(), "{out}");
    }

    /// probe 与 exec 同契约：审批未通过时绝不 spawn ssh。
    #[tokio::test]
    async fn remote_probe_is_blocked_before_ssh_spawn_without_approval() {
        let _singleton_guard = crate::tests::test_serialization::lock().await;
        let out = probe_ssh_entry(&fake_entry()).await;
        assert_eq!(out["ok"], false, "{out}");
        let code = out["code"].as_str().unwrap_or("");
        assert!(
            [
                "APPROVAL_TIMEOUT",
                "APPROVAL_DENIED",
                "APPROVAL_PENDING",
                "APPROVAL_UNAVAILABLE"
            ]
            .contains(&code),
            "必须由审批分支拒绝，实际: {out}"
        );
        assert!(out.get("stdout").is_none(), "{out}");
    }
}
