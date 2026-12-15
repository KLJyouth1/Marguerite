//! 插件原生加载后端 v1：MCP 子进程。
//!
//! ## 选型结论（ADR 见 `docs/plugin-dynamicload-adr.md`）
//!
//! 在「abi_stable 原生 DLL / wasmtime / MCP 子进程」三者中选 **MCP 子进程**：
//! - **稳定**：插件在独立进程里，崩溃/死循环不会拖垮宿主；协议是行分隔 JSON-RPC，
//!   无 ABI 耦合，不受 Rust 编译器版本影响。
//! - **好用**：任意语言都能写（示例插件是纯 Python 标准库），第三方 MCP server 可直接用。
//! - **可热重载**：stop = kill 子进程，start = 重新拉起，是真热替换。
//! - **体积**：不引入 wasmtime/abi_stable 等重依赖（用户明确表示体积不是约束，
//!   但仍优先选择协议成熟、失败模式更少的方案）。
//!
//! 代价（如实登记）：插件只能提供 MCP 工具，不能 `provide` 宿主内部 Rust 服务；
//! 每个插件进程有独立内存开销。
//!
//! ## 安全边界
//! - **不经过 shell**：`Command` 直接 spawn，`args` 原样传参 → 无命令注入面。
//! - 先清空继承环境，只注入系统运行必需键与清单 `env` 显式声明的键；
//!   API token、云凭据、代理 URL 中的凭据等其余宿主变量不会传给第三方进程。
//! - 每次请求都有超时（默认 20s，钳制到 1..=120s）；超时后调用方拿到结构化错误。
//! - 进程在 `Drop` 时 `start_kill`，避免退出后残留子进程。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};

/// 插件清单里的 `mcp` 启动声明。
///
/// 字段用 camelCase（与 WebUI/JSON 生态一致），同时接受 snake_case 别名 ——
/// 历史清单可能写成 `timeout_ms`，静默回落默认值会让"我设了 8s 却是 20s"无法解释。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpLaunchSpec {
    /// 可执行文件：不含路径分隔符时按 PATH 查找；相对路径按清单目录解析。
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: HashMap<String, String>,
    /// 工作目录（相对清单目录）；缺省 = 清单目录。
    #[serde(default)]
    pub cwd: Option<String>,
    #[serde(default = "default_timeout", alias = "timeout_ms")]
    pub timeout_ms: u64,
}

fn default_timeout() -> u64 {
    20_000
}

/// 单次请求的最大超时（防止清单写一个离谱值把 RPC 挂死）。
pub const MAX_TIMEOUT_MS: u64 = 120_000;

impl McpLaunchSpec {
    pub fn effective_timeout(&self) -> Duration {
        Duration::from_millis(self.timeout_ms.clamp(1_000, MAX_TIMEOUT_MS))
    }
}

/// 一个运行中的 MCP 插件进程。
struct Proc {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    seq: u64,
    tools: Vec<Value>,
    timeout: Duration,
}

impl Proc {
    /// 发一条请求并等待**同 id** 的响应；通知与非本 id 的响应会被跳过。
    async fn request(&mut self, method: &str, params: Value) -> Result<Value, String> {
        self.seq += 1;
        let id = self.seq;
        let frame = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        let line = format!("{frame}\n");
        let timeout_ms = self.timeout.as_millis();
        let deadline = tokio::time::Instant::now() + self.timeout;
        // 写路径也必须受超时约束：子进程不读 stdin 时管道会写满，
        // `write_all` 会永久挂住，连读超时都轮不到——一次卡死就会拖垮整个插件子系统。
        let write = async {
            self.stdin.write_all(line.as_bytes()).await?;
            self.stdin.flush().await
        };
        tokio::time::timeout_at(deadline, write)
            .await
            .map_err(|_| format!("写入 `{method}` 请求超时（{timeout_ms}ms，插件未读取 stdin）"))?
            .map_err(|e| format!("写入插件 stdin 失败: {e}"))?;

        loop {
            let mut buf = String::new();
            let read = tokio::time::timeout_at(deadline, self.stdout.read_line(&mut buf))
                .await
                .map_err(|_| format!("等待 `{method}` 响应超时（{timeout_ms}ms）"))?
                .map_err(|e| format!("读取插件 stdout 失败: {e}"))?;
            if read == 0 {
                return Err("插件进程已退出（stdout EOF）".to_string());
            }
            let Ok(value) = serde_json::from_str::<Value>(buf.trim()) else {
                continue; // 非 JSON 行（日志混入）不视为错误
            };
            if value.get("id").and_then(Value::as_u64) != Some(id) {
                continue; // 通知或过期响应
            }
            if let Some(err) = value.get("error") {
                return Err(format!("插件返回错误: {err}"));
            }
            return Ok(value.get("result").cloned().unwrap_or(Value::Null));
        }
    }

    async fn notify(&mut self, method: &str, params: Value) -> Result<(), String> {
        let frame = json!({ "jsonrpc": "2.0", "method": method, "params": params });
        let line = format!("{frame}\n");
        let timeout_ms = self.timeout.as_millis();
        let deadline = tokio::time::Instant::now() + self.timeout;
        // 与 request 同一理由：通知也走 stdin，子进程不读同样会写满管道。
        let write = async {
            self.stdin.write_all(line.as_bytes()).await?;
            self.stdin.flush().await
        };
        tokio::time::timeout_at(deadline, write)
            .await
            .map_err(|_| format!("写入 `{method}` 通知超时（{timeout_ms}ms）"))?
            .map_err(|e| e.to_string())
    }
}

impl Drop for Proc {
    fn drop(&mut self) {
        // 同步 kill：Drop 不能 await；start_kill 只发信号，不留僵尸等待。
        let _ = self.child.start_kill();
    }
}

/// 运行中插件表。每个 `Proc` 自带一把锁：`call` 只锁目标插件，
/// 不再持有全局表锁等待子进程 IO —— 否则一个插件的卡死会让所有插件的
/// `start`/`stop`/`list` 一起排队。
type Procs = tokio::sync::Mutex<HashMap<String, Arc<tokio::sync::Mutex<Proc>>>>;
static PROCS: OnceLock<Procs> = OnceLock::new();
/// 供**同步** `plugins.coverage` 读取的最近状态快照（非实时，start/stop/call 时刷新）。
static SNAPSHOT: OnceLock<Mutex<HashMap<String, Value>>> = OnceLock::new();

fn procs() -> &'static Procs {
    PROCS.get_or_init(|| tokio::sync::Mutex::new(HashMap::new()))
}

fn snapshot() -> &'static Mutex<HashMap<String, Value>> {
    SNAPSHOT.get_or_init(|| Mutex::new(HashMap::new()))
}

fn set_snapshot(name: &str, value: Value) {
    let mut guard = snapshot().lock().unwrap_or_else(|e| e.into_inner());
    guard.insert(name.to_string(), value);
}

/// 解析可执行路径：含分隔符的相对路径按 `base` 解析，否则交给 PATH。
fn resolve_command(command: &str, base: &Path) -> PathBuf {
    let p = Path::new(command);
    if p.is_absolute() {
        return p.to_path_buf();
    }
    if command.contains('/') || command.contains('\\') {
        return base.join(p);
    }
    p.to_path_buf()
}

fn resolve_cwd(cwd: Option<&str>, base: &Path) -> PathBuf {
    match cwd.map(str::trim).filter(|s| !s.is_empty()) {
        Some(rel) => {
            let p = Path::new(rel);
            if p.is_absolute() {
                p.to_path_buf()
            } else {
                base.join(p)
            }
        }
        None => base.to_path_buf(),
    }
}

/// 第三方 MCP 进程可继承的宿主系统键。
///
/// 不能直接复用完整沙箱白名单：`HOME` / `USERPROFILE` / `APPDATA` 会让进程读到
/// 用户配置与缓存；`HTTP_PROXY` / `HTTPS_PROXY` 可能内嵌账号密码。这里只保留
/// 可执行文件解析、系统库与临时目录所需的最小集合。插件需要其他变量时必须在
/// 清单 `mcp.env` 中显式声明。
const SYSTEM_ENV_KEYS: &[&str] = &[
    "PATH",
    "PATHEXT",
    "SystemRoot",
    "SystemDrive",
    "WINDIR",
    "COMSPEC",
    "TEMP",
    "TMP",
    "LANG",
    "LC_ALL",
    "TERM",
];

#[cfg(windows)]
fn env_key_eq(left: &str, right: &str) -> bool {
    left.eq_ignore_ascii_case(right)
}

#[cfg(not(windows))]
fn env_key_eq(left: &str, right: &str) -> bool {
    left == right
}

/// 先清空宿主环境，再注入系统必需值和插件显式声明的值。
///
/// Windows 的环境变量名不区分大小写：若清单声明 `path`，必须移除已复制的
/// `PATH`，否则 `env`/`envs` 的顺序组合可能留下两个同名项，实际取值不确定。
fn apply_child_environment(cmd: &mut Command, declared: &HashMap<String, String>) {
    cmd.env_clear();
    for key in SYSTEM_ENV_KEYS {
        if declared.keys().any(|name| env_key_eq(name, key)) {
            continue;
        }
        if let Some(value) = std::env::var_os(key) {
            cmd.env(key, value);
        }
    }
    cmd.envs(declared);
}

/// 启动插件 MCP 进程并完成 `initialize` + `tools/list`。
///
/// `base` 是清单所在目录（相对路径基准）。
pub async fn start(name: &str, spec: &McpLaunchSpec, base: &Path) -> Result<Value, String> {
    if name.trim().is_empty() {
        return Err("插件名不可为空".to_string());
    }
    // 同名已在跑：先停，保证"启动"是幂等的替换语义。
    stop(name).await;

    let exe = resolve_command(&spec.command, base);
    let cwd = resolve_cwd(spec.cwd.as_deref(), base);
    if !cwd.is_dir() {
        return Err(format!("插件工作目录不存在: {}", cwd.display()));
    }
    let mut cmd = Command::new(&exe);
    cmd.args(&spec.args)
        .current_dir(&cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    apply_child_environment(&mut cmd, &spec.env);
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("启动插件进程失败（{}）: {e}", exe.display()))?;
    let stdin = child.stdin.take().ok_or("插件进程 stdin 不可用")?;
    let stdout = child.stdout.take().ok_or("插件进程 stdout 不可用")?;
    let mut proc = Proc {
        child,
        stdin,
        stdout: BufReader::new(stdout),
        seq: 0,
        tools: Vec::new(),
        timeout: spec.effective_timeout(),
    };

    let init = proc
        .request(
            "initialize",
            json!({
                "protocolVersion": "2024-11-05",
                "capabilities": {},
                "clientInfo": { "name": "marguerite", "version": env!("CARGO_PKG_VERSION") }
            }),
        )
        .await;
    if let Err(e) = init {
        return Err(format!("MCP initialize 失败: {e}"));
    }
    // 通知失败不应阻断（部分实现宽松处理）；但工具清单失败必须响亮。
    let _ = proc.notify("notifications/initialized", json!({})).await;
    let listed = proc.request("tools/list", json!({})).await?;
    proc.tools = listed
        .get("tools")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let tool_names: Vec<String> = proc
        .tools
        .iter()
        .filter_map(|t| t.get("name").and_then(Value::as_str).map(str::to_string))
        .collect();
    // 展示用规范化路径：`manifests/../examples/x` 虽然能跑，但读起来像配置错误。
    let cwd_display = cwd.canonicalize().unwrap_or_else(|_| cwd.clone());

    set_snapshot(
        name,
        json!({
            "running": true,
            "tools": tool_names,
            "error": Value::Null,
            "command": spec.command,
        }),
    );
    procs()
        .lock()
        .await
        .insert(name.to_string(), Arc::new(tokio::sync::Mutex::new(proc)));
    Ok(json!({
        "ok": true,
        "name": name,
        "running": true,
        "tools": tool_names,
        "command": spec.command,
        "args": spec.args,
        "cwd": cwd_display.display().to_string(),
        "timeoutMs": spec.effective_timeout().as_millis() as u64,
    }))
}

/// 停止并回收插件进程（kill + wait + drop）。
pub async fn stop(name: &str) -> Value {
    let removed = procs().lock().await.remove(name);
    let was_running = removed.is_some();
    // kill_on_drop 只在 drop 时发 kill 信号、不等收尸：显式 kill + wait 确认进程真的退出，
    // 退出码进响应 —— 「已停止」必须是进程侧事实，不是句柄从表里消失。
    // 若此刻正有一次 `call` 持有该插件锁，这里会等它结束（call 自身有读写超时兜底）。
    let exit_code = match removed {
        Some(arc) => {
            let mut proc = arc.lock().await;
            let _ = proc.child.kill().await;
            proc.child
                .wait()
                .await
                .ok()
                .and_then(|status| status.code())
        }
        None => None,
    };
    set_snapshot(
        name,
        json!({ "running": false, "tools": [], "error": Value::Null }),
    );
    json!({ "ok": true, "name": name, "stopped": was_running, "exitCode": exit_code })
}

/// 用子进程真实状态刷新快照：崩溃/退出后不得继续报 `running: true`。
///
/// 快照只在 start/call 时写入；`list` / `is_running` / `state` 若只读快照，
/// 进程死后仍会报「运行中」，模型会继续对死进程发 `tools/call`。
/// 这里用 `try_lock` + `try_wait` 做非阻塞复核：拿不到锁就保持快照，
/// 不把一次状态查询变成阻塞等待。
fn refresh_liveness() {
    let Ok(mut procs) = procs().try_lock() else {
        return;
    };
    let mut dead: Vec<(String, String)> = Vec::new();
    for (name, arc) in procs.iter() {
        // 单插件锁拿不到说明它正被 `call` 使用：保持现状，不把活着的插件误判成死的，
        // 也不阻塞一次状态查询。
        let Ok(mut proc) = arc.try_lock() else {
            continue;
        };
        match proc.child.try_wait() {
            Ok(Some(status)) => {
                dead.push((name.clone(), format!("进程已退出（{status}）")));
            }
            // 仍存活
            Ok(None) => {}
            Err(err) => {
                dead.push((name.clone(), format!("进程状态不可查询：{err}")));
            }
        }
    }
    for (name, reason) in dead {
        procs.remove(&name);
        set_snapshot(
            &name,
            json!({ "running": false, "tools": [], "error": reason }),
        );
    }
}

/// 运行中插件与工具（来自快照，不阻塞）。
///
/// 只返回 `running = true` 的条目：方法语义是"当前运行中的插件"。
/// 已停止的插件仍保留在快照里供 `state()`/coverage 解释「曾经启动过」。
pub fn list() -> Value {
    refresh_liveness();
    let guard = snapshot().lock().unwrap_or_else(|e| e.into_inner());
    let mut items: Vec<Value> = guard
        .iter()
        .filter(|(_, state)| {
            state
                .get("running")
                .and_then(Value::as_bool)
                .unwrap_or(false)
        })
        .map(|(name, state)| {
            let mut v = state.clone();
            if let Some(obj) = v.as_object_mut() {
                obj.insert("name".to_string(), json!(name));
            }
            v
        })
        .collect();
    items.sort_by(|a, b| {
        a.get("name")
            .and_then(Value::as_str)
            .cmp(&b.get("name").and_then(Value::as_str))
    });
    json!({ "ok": true, "plugins": items, "total": items.len() })
}

/// 调用插件工具。
pub async fn call(name: &str, tool: &str, args: Value) -> Result<Value, String> {
    // 只持全局表锁取一次 Arc，随后立刻释放：真正的等待发生在该插件自己的锁上。
    let arc = {
        let guard = procs().lock().await;
        guard.get(name).cloned()
    };
    let Some(arc) = arc else {
        return Err(format!("插件 `{name}` 未运行（先 plugins.mcp.start）"));
    };
    let mut proc = arc.lock().await;
    // 快照说 running 不代表进程还活着：先向子进程要一次真实状态，
    // 已退出就移除并回报原因，而不是把调用打到死进程上再抛 IO 错。
    let dead_status = proc.child.try_wait().ok().flatten();
    if let Some(status) = dead_status {
        let reason = format!("插件 `{name}` 进程已退出（{status}），请重新 plugins.mcp.start");
        drop(proc);
        {
            let mut guard = procs().lock().await;
            // 仅当表里仍是这只 Arc 时才移除：期间可能已被 start 换成新进程。
            if guard.get(name).is_some_and(|cur| Arc::ptr_eq(cur, &arc)) {
                guard.remove(name);
            }
        }
        set_snapshot(
            name,
            json!({ "running": false, "tools": [], "error": reason }),
        );
        return Err(reason);
    }
    let result = proc
        .request("tools/call", json!({ "name": tool, "arguments": args }))
        .await?;
    drop(proc);
    Ok(json!({ "ok": true, "name": name, "tool": tool, "result": result }))
}

/// 某个插件是否在运行（给 coverage 用，读快照 + 子进程真实状态）。
pub fn is_running(name: &str) -> bool {
    refresh_liveness();
    snapshot()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(name)
        .and_then(|v| v.get("running"))
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

/// 某个插件的运行态（快照）：`{running, tools, error}`；未知插件返回 `running=false`。
pub fn state(name: &str) -> Value {
    refresh_liveness();
    snapshot()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(name)
        .cloned()
        .unwrap_or_else(|| json!({ "running": false, "tools": [], "error": Value::Null }))
}

/// 关闭全部插件进程（网关 `serve` 返回时由 `gateway/server.rs` 调用；最多等 2s）。
///
/// 进程被强杀（无机会执行 Rust 代码）时本函数不会运行，因此它只是正常/错误退出
/// 路径的兜底，不是「任何情况下都不留孤儿」的保证。
pub async fn stop_all() -> usize {
    let mut guard = procs().lock().await;
    let names: Vec<String> = guard.keys().cloned().collect();
    for name in &names {
        set_snapshot(
            name,
            json!({ "running": false, "tools": [], "error": Value::Null }),
        );
    }
    // 清表即移除所有 Arc；若有 `call` 仍持有某只 Arc，该进程会在那次调用
    // 结束（受读写超时约束）后随 Arc 析构而 kill_on_drop——不会无限期存活。
    guard.clear();
    names.len()
}

/// 测试夹具：登记一个真实存活、但不会说 MCP 协议的子进程。
///
/// 用于验证「停用/退出是否真的收掉了运行体」，不依赖外部服务或配置文件。
#[cfg(test)]
pub(crate) async fn debug_insert_running_proc(name: &str) {
    let mut command = if cfg!(windows) {
        let mut c = Command::new("cmd");
        c.args(["/C", "ping -n 30 127.0.0.1 > NUL"]);
        c
    } else {
        let mut c = Command::new("sh");
        c.args(["-c", "sleep 30"]);
        c
    };
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .expect("spawn test child");
    let stdin = child.stdin.take().expect("test child stdin");
    let stdout = child.stdout.take().expect("test child stdout");
    procs().lock().await.insert(
        name.to_string(),
        Arc::new(tokio::sync::Mutex::new(Proc {
            child,
            stdin,
            stdout: BufReader::new(stdout),
            seq: 0,
            tools: Vec::new(),
            timeout: Duration::from_secs(5),
        })),
    );
    set_snapshot(
        name,
        json!({ "running": true, "tools": [], "error": Value::Null }),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_parses_camel_case_and_snake_case_timeout() {
        let camel: McpLaunchSpec = serde_json::from_str(
            r#"{"command":"python","args":["server.py"],"cwd":".","timeoutMs":8000}"#,
        )
        .unwrap();
        assert_eq!(
            camel.timeout_ms, 8_000,
            "camelCase 必须生效（不能静默回默认值）"
        );
        assert_eq!(camel.effective_timeout(), Duration::from_millis(8_000));

        let snake: McpLaunchSpec =
            serde_json::from_str(r#"{"command":"python","timeout_ms":3000}"#).unwrap();
        assert_eq!(snake.timeout_ms, 3_000, "snake_case 别名必须兼容");
    }

    #[test]
    fn timeout_is_clamped_to_safe_range() {
        let mk = |ms| McpLaunchSpec {
            command: "x".into(),
            args: vec![],
            env: HashMap::new(),
            cwd: None,
            timeout_ms: ms,
        };
        assert_eq!(mk(0).effective_timeout(), Duration::from_millis(1_000));
        assert_eq!(mk(10).effective_timeout(), Duration::from_millis(1_000));
        assert_eq!(
            mk(u64::MAX).effective_timeout(),
            Duration::from_millis(MAX_TIMEOUT_MS)
        );
        assert_eq!(mk(5_000).effective_timeout(), Duration::from_millis(5_000));
    }

    #[test]
    fn command_resolution_uses_base_only_for_paths() {
        let base = Path::new("C:/plugins/echo");
        assert_eq!(resolve_command("python", base), PathBuf::from("python"));
        assert_eq!(
            resolve_command("./bin/server", base),
            base.join("./bin/server")
        );
        // 「是否绝对路径」由平台决定：`C:/...` 只在 Windows 上是绝对路径，
        // Unix 上它会被当成相对路径拼到 base 后面（Linux CI 曾因此判红）。
        #[cfg(windows)]
        assert_eq!(
            resolve_command("C:/abs/server.exe", base),
            PathBuf::from("C:/abs/server.exe")
        );
        #[cfg(not(windows))]
        assert_eq!(
            resolve_command("/abs/server.exe", base),
            PathBuf::from("/abs/server.exe")
        );
    }

    #[test]
    fn cwd_defaults_to_base() {
        let base = Path::new("C:/plugins/echo");
        assert_eq!(resolve_cwd(None, base), base.to_path_buf());
        assert_eq!(resolve_cwd(Some("  "), base), base.to_path_buf());
        assert_eq!(resolve_cwd(Some("sub"), base), base.join("sub"));
    }

    const ENV_PROBE: &str = "MARGUERITE_MCP_ENV_PROBE_CHILD";
    const ENV_FAKE_SECRET: &str = "MARGUERITE_MCP_FAKE_CLOUD_CREDENTIAL";
    const ENV_DECLARED: &str = "MARGUERITE_MCP_DECLARED_SETTING";
    const ENV_EXPECTED_SYSTEM_KEY: &str = "MARGUERITE_MCP_EXPECTED_SYSTEM_KEY";
    const ENV_EXPECTED_SYSTEM_VALUE: &str = "MARGUERITE_MCP_EXPECTED_SYSTEM_VALUE";

    struct RestoreEnv {
        key: &'static str,
        previous: Option<std::ffi::OsString>,
    }

    impl Drop for RestoreEnv {
        fn drop(&mut self) {
            match self.previous.take() {
                Some(value) => std::env::set_var(self.key, value),
                None => std::env::remove_var(self.key),
            }
        }
    }

    /// 子进程入口：断言失败会以非零退出码回传父测试。
    fn run_environment_probe_if_requested() {
        if std::env::var_os(ENV_PROBE).is_none() {
            return;
        }
        assert!(
            std::env::var_os(ENV_FAKE_SECRET).is_none(),
            "未声明的宿主敏感变量不得出现在 MCP 子进程"
        );
        assert_eq!(
            std::env::var(ENV_DECLARED).as_deref(),
            Ok("declared-fake-value"),
            "清单显式声明的变量必须可见"
        );
        let system_key =
            std::env::var(ENV_EXPECTED_SYSTEM_KEY).expect("测试应传入一个父进程实际存在的系统键名");
        let expected =
            std::env::var_os(ENV_EXPECTED_SYSTEM_VALUE).expect("测试应传入系统键的期望值");
        assert_eq!(
            std::env::var_os(&system_key).as_ref(),
            Some(&expected),
            "系统必需键 {system_key} 必须按原值注入"
        );
        std::process::exit(0);
    }

    /// 用当前测试二进制作为真实子进程，证明不是只过滤了返回值：
    /// 父进程临时放入假云凭据，子进程必须看不到；显式声明键和系统键必须可见。
    #[tokio::test]
    async fn child_environment_hides_undeclared_secrets_and_keeps_allowlist() {
        run_environment_probe_if_requested();

        let previous = std::env::var_os(ENV_FAKE_SECRET);
        std::env::set_var(ENV_FAKE_SECRET, "fake-not-a-real-credential");
        let _restore = RestoreEnv {
            key: ENV_FAKE_SECRET,
            previous,
        };

        let (system_key, system_value) = SYSTEM_ENV_KEYS
            .iter()
            .find_map(|key| std::env::var(key).ok().map(|value| (*key, value)))
            .expect("测试进程至少应有一个可按 UTF-8 读取的系统必需环境键");
        let mut declared = HashMap::new();
        declared.insert(ENV_PROBE.to_string(), "1".to_string());
        declared.insert(ENV_DECLARED.to_string(), "declared-fake-value".to_string());
        declared.insert(ENV_EXPECTED_SYSTEM_KEY.to_string(), system_key.to_string());
        declared.insert(ENV_EXPECTED_SYSTEM_VALUE.to_string(), system_value);

        let test_name =
            "plugins::mcp_launch::tests::child_environment_hides_undeclared_secrets_and_keeps_allowlist";
        let mut cmd = Command::new(std::env::current_exe().expect("当前测试可执行文件"));
        cmd.args([test_name, "--exact", "--nocapture"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        apply_child_environment(&mut cmd, &declared);
        let output = cmd.output().await.expect("启动环境探针子进程失败");
        assert!(
            output.status.success(),
            "环境探针子进程失败：\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    #[tokio::test]
    async fn missing_executable_returns_structured_error() {
        let spec = McpLaunchSpec {
            command: "definitely-not-a-real-binary-xyz".into(),
            args: vec![],
            env: HashMap::new(),
            cwd: None,
            timeout_ms: 2_000,
        };
        let err = start("ghost", &spec, &std::env::temp_dir())
            .await
            .expect_err("不存在的可执行文件必须失败");
        assert!(err.contains("启动插件进程失败"), "错误必须可读: {err}");
    }

    #[tokio::test]
    async fn start_rejects_missing_workdir() {
        let spec = McpLaunchSpec {
            command: "python".into(),
            args: vec![],
            env: HashMap::new(),
            cwd: Some("no-such-dir-xyz".into()),
            timeout_ms: 2_000,
        };
        let err = start("ghost", &spec, &std::env::temp_dir())
            .await
            .expect_err("工作目录不存在必须失败");
        assert!(err.contains("工作目录不存在"), "错误必须可读: {err}");
    }

    #[tokio::test]
    async fn call_on_stopped_plugin_is_rejected() {
        let err = call("never-started", "echo", json!({}))
            .await
            .expect_err("未运行必须失败");
        assert!(err.contains("未运行"), "错误必须可读: {err}");
    }

    #[test]
    fn list_is_stable_when_empty() {
        let v = list();
        assert_eq!(v["ok"], true);
        assert!(v["plugins"].is_array());
    }

    /// 回归：`stop` 必须真的收掉运行体，而不是只改快照。
    #[tokio::test]
    async fn stop_kills_registered_process_and_clears_snapshot() {
        let name = "test-stop-plugin";
        debug_insert_running_proc(name).await;
        assert!(is_running(name), "插入后应报运行中");
        let v = stop(name).await;
        assert_eq!(v["ok"], true);
        assert_eq!(v["stopped"], true);
        assert!(!is_running(name), "stop 后不得再报运行中");
    }

    /// 回归：网关退出兜底必须能回收全部运行体。
    #[tokio::test]
    async fn stop_all_reclaims_registered_processes() {
        let name = "test-stop-all-plugin";
        debug_insert_running_proc(name).await;
        let reclaimed = stop_all().await;
        assert!(reclaimed >= 1, "至少应回收刚登记的 1 个进程");
        assert!(!is_running(name), "stop_all 后不得再报运行中");
    }
}
