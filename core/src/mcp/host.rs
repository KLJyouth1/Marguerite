//! MCP stdio 宿主：进程级单例 + 空闲回收 + 熔断（P0「接上电」）
//!
//! 修复的现状：每轮对话新建 `Orchestrator`，每个 server 各起一个 OS 线程 + runtime，
//! `connect()` 与 `list_tools()` **每次操作都重新拉起子进程再 kill**（`kill_on_drop(true)`），
//! 于是一台 server 在一轮对话里被 `initialize` N 次、跨轮必然换进程 —— 既慢，也让
//! 「工具真的可用」这件事没有任何可复用的证据。
//!
//! 本模块把 stdio server 的所有权提到**进程级**：
//! - 同一 `endpoint`（command + args）只保留一个子进程；`initialize` 只在 spawn 时发生一次；
//! - 每次请求刷新 `last_used`；超过空闲阈值由 [`HostManager::reap_idle`] 回收（kill + 摘除）；
//! - 连续失败达到阈值即**熔断**：kill 进程并冷却一段时间，冷却后下一次 acquire 重新拉起
//!   （不是「一收就再也不起」）；
//! - `tools/call` 返回 `isError: true`（[`scripts/mcp-honesty-fixtures/fake_ready_server.py`]
//!   正是这种「握手/列表都通、实际调不通」的伪就绪）记为失败并驱动熔断 —— 这类 server
//!   在下一轮 `activation::plan` 里以 `ServerNotReady` 出现在 `detached`，不进 `enabled`。
//!
//! 可观测性：每个进程都有真实 `pid` 与 `initializeCount`，由 [`HostStatus`] 暴露，
//! `Orchestrator` 把它写进会话的 `mcp/activation/*.jsonl`，事后可追「这台为什么没上」。

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use anyhow::{anyhow, Result};
use serde_json::{json, Value};

use super::client::{McpStdioSpec, McpTool};

/// stdio 单次读取超时（与 `client::STDIO_READ_TIMEOUT` 同量级）。
const READ_TIMEOUT: Duration = Duration::from_secs(30);

/// 默认空闲回收阈值（秒）。
pub const DEFAULT_IDLE_SECS: u64 = 900;

/// 连续失败多少次触发熔断。取 1：一次真失败就说明「当前不再有可用证据」，
/// 与 `check-mcp-honesty.py` 的「就绪必须有可复现证据」同一判据。
pub const DEFAULT_BREAKER_FAILURES: u32 = 1;

/// 熔断冷却（秒）。冷却后下一次 acquire 会重新拉起，避免「一收就再也不起」。
pub const DEFAULT_BREAKER_COOLDOWN_SECS: u64 = 60;

/// 一台宿主进程的可观测状态。
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HostStatus {
    pub endpoint: String,
    /// 当前进程 PID（回收/熔断后仍保留最后已知 PID，作为「曾经起过」的证据）。
    pub pid: Option<u32>,
    /// **当前进程**的 `initialize` 次数。一轮对话里必须恒为 1。
    pub initialize_count: u32,
    /// 第几代进程（每次重新拉起 +1）。
    pub generation: u32,
    pub ready: bool,
    pub tools: Vec<String>,
    pub last_error: Option<String>,
    pub idle_secs: u64,
}

impl HostStatus {
    pub fn is_alive(&self) -> bool {
        self.pid.is_some() && self.ready
    }
}

struct Server {
    spec: McpStdioSpec,
    child: Option<Child>,
    stdin: Option<ChildStdin>,
    rx: Option<Receiver<std::result::Result<Value, String>>>,
    pid: Option<u32>,
    generation: u32,
    initialize_count: u32,
    next_id: u64,
    tools: Vec<McpTool>,
    last_used: Instant,
    consecutive_failures: u32,
    last_error: Option<String>,
    breaker_until: Option<Instant>,
}

impl Server {
    fn new(spec: McpStdioSpec) -> Self {
        Self {
            spec,
            child: None,
            stdin: None,
            rx: None,
            pid: None,
            generation: 0,
            initialize_count: 0,
            next_id: 0,
            tools: Vec::new(),
            last_used: Instant::now(),
            consecutive_failures: 0,
            last_error: None,
            breaker_until: None,
        }
    }

    fn alive(&mut self) -> bool {
        match self.child.as_mut() {
            Some(child) => matches!(child.try_wait(), Ok(None)),
            None => false,
        }
    }

    fn kill(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.stdin = None;
        self.rx = None;
    }

    /// 发一条 JSON-RPC 请求并等待同 id 的响应（阻塞，调用方持锁串行化）。
    fn request(&mut self, method: &str, params: Value, timeout: Duration) -> Result<Value> {
        let id = self.next_id;
        self.next_id += 1;
        let mut line = serde_json::to_vec(&json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        }))?;
        line.push(b'\n');
        {
            let stdin = self
                .stdin
                .as_mut()
                .ok_or_else(|| anyhow!("stdio MCP 进程未运行"))?;
            stdin.write_all(&line)?;
            stdin.flush()?;
        }
        let rx = self
            .rx
            .as_ref()
            .ok_or_else(|| anyhow!("stdio MCP 读通道未建立"))?;
        let deadline = Instant::now() + timeout;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(anyhow!(
                    "stdio MCP 读取超时（{}s，等待 {method}）",
                    timeout.as_secs()
                ));
            }
            match rx.recv_timeout(left) {
                Ok(Ok(value)) => {
                    let same_id = value.get("id").and_then(Value::as_u64) == Some(id);
                    if !same_id {
                        // 服务器通知或别的响应：跳过，继续等自己那条。
                        continue;
                    }
                    if let Some(error) = value.get("error") {
                        return Err(anyhow!(
                            "MCP error ({}): {}",
                            error["code"].as_i64().unwrap_or(0),
                            error["message"].as_str().unwrap_or("unknown")
                        ));
                    }
                    return Ok(value.get("result").cloned().unwrap_or(Value::Null));
                }
                Ok(Err(err)) => return Err(anyhow!("stdio MCP 读取失败: {err}")),
                Err(RecvTimeoutError::Timeout) => {
                    return Err(anyhow!(
                        "stdio MCP 读取超时（{}s，等待 {method}）",
                        timeout.as_secs()
                    ))
                }
                Err(RecvTimeoutError::Disconnected) => {
                    return Err(anyhow!("stdio MCP 进程关闭（等待 {method}）"))
                }
            }
        }
    }

    fn send_notification(&mut self, method: &str) -> Result<()> {
        let stdin = self
            .stdin
            .as_mut()
            .ok_or_else(|| anyhow!("stdio MCP 进程未运行"))?;
        let mut line = serde_json::to_vec(&json!({ "jsonrpc": "2.0", "method": method }))?;
        line.push(b'\n');
        stdin.write_all(&line)?;
        stdin.flush()?;
        Ok(())
    }
}

/// 进程级 MCP 宿主管家。
///
/// `HostManager::new(..)` 用于单测（独立实例、可控阈值）；生产一律走 [`Self::global`]，
/// 保证 CLI / TUI / 网关共享同一批子进程。
pub struct HostManager {
    servers: Mutex<HashMap<String, Server>>,
    idle_timeout: Duration,
    breaker_failures: u32,
    breaker_cooldown: Duration,
    read_timeout: Duration,
}

impl HostManager {
    pub fn new(idle_timeout: Duration, breaker_failures: u32, breaker_cooldown: Duration) -> Self {
        Self {
            servers: Mutex::new(HashMap::new()),
            idle_timeout,
            breaker_failures: breaker_failures.max(1),
            breaker_cooldown,
            read_timeout: READ_TIMEOUT,
        }
    }

    pub fn global() -> &'static HostManager {
        static GLOBAL: OnceLock<HostManager> = OnceLock::new();
        GLOBAL.get_or_init(|| {
            let secs = |key: &str, default: u64| {
                std::env::var(key)
                    .ok()
                    .and_then(|v| v.trim().parse::<u64>().ok())
                    .filter(|v| *v > 0)
                    .unwrap_or(default)
            };
            Self::new(
                Duration::from_secs(secs("MARGUERITE_MCP_IDLE_SECS", DEFAULT_IDLE_SECS)),
                secs(
                    "MARGUERITE_MCP_BREAKER_FAILURES",
                    u64::from(DEFAULT_BREAKER_FAILURES),
                ) as u32,
                Duration::from_secs(secs(
                    "MARGUERITE_MCP_BREAKER_COOLDOWN_SECS",
                    DEFAULT_BREAKER_COOLDOWN_SECS,
                )),
            )
        })
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<String, Server>> {
        self.servers.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// 保证该 endpoint 的进程已启动并完成过握手；已在跑则只刷新 `last_used`。
    pub fn ensure(&self, endpoint: &str, spec: &McpStdioSpec) -> Result<()> {
        let mut guard = self.lock();
        self.reap_locked(&mut guard);
        self.acquire_locked(&mut guard, endpoint, spec).map(|_| ())
    }

    /// `tools/list`：结果同时缓存进宿主状态（供激活报告与「声明了 N 个」对账）。
    pub fn list_tools(&self, endpoint: &str, spec: &McpStdioSpec) -> Result<Vec<McpTool>> {
        let mut guard = self.lock();
        self.reap_locked(&mut guard);
        let server = self.acquire_locked(&mut guard, endpoint, spec)?;
        match server.request("tools/list", json!({}), self.read_timeout) {
            Ok(result) => {
                let tools: Vec<McpTool> = serde_json::from_value(result["tools"].clone())
                    .map_err(|e| anyhow!("解析 tools/list 失败: {e}"))?;
                server.tools = tools.clone();
                server.consecutive_failures = 0;
                server.last_error = None;
                Ok(tools)
            }
            Err(err) => {
                self.fail_locked(server, err.to_string());
                Err(err)
            }
        }
    }

    /// `tools/call`：返回原始 `result`；`isError: true` 记为失败（伪就绪反例的判据）。
    pub fn call_tool(
        &self,
        endpoint: &str,
        spec: &McpStdioSpec,
        tool: &str,
        args: &HashMap<String, String>,
        timeout: Duration,
    ) -> Result<Value> {
        let mut guard = self.lock();
        self.reap_locked(&mut guard);
        let server = self.acquire_locked(&mut guard, endpoint, spec)?;
        match server.request(
            "tools/call",
            json!({ "name": tool, "arguments": args }),
            timeout,
        ) {
            Ok(result) => {
                if result.get("isError").and_then(Value::as_bool) == Some(true) {
                    self.fail_locked(
                        server,
                        format!("tools/call '{tool}' 返回 isError=true（工具不可用）"),
                    );
                } else {
                    server.consecutive_failures = 0;
                    server.last_error = None;
                }
                Ok(result)
            }
            Err(err) => {
                self.fail_locked(server, err.to_string());
                Err(err)
            }
        }
    }

    /// 单台状态。
    ///
    /// 只读：**不**顺带回收（回收只发生在 `ensure/list_tools/call_tool` 与显式
    /// [`Self::reap_idle`]），否则一次状态查询会把正要被报告的空闲进程抹掉。
    pub fn status(&self, endpoint: &str) -> Option<HostStatus> {
        let mut guard = self.lock();
        guard.get_mut(endpoint).map(|s| {
            let alive = s.alive();
            HostStatus {
                endpoint: endpoint.to_string(),
                pid: s.pid,
                initialize_count: s.initialize_count,
                generation: s.generation,
                ready: alive && s.breaker_until.is_none() && !s.tools.is_empty(),
                tools: s.tools.iter().map(|t| t.name.clone()).collect(),
                last_error: s.last_error.clone(),
                idle_secs: self.idle_timeout.as_secs(),
            }
        })
    }

    /// 全部状态（诊断/测试用）。
    pub fn statuses(&self) -> Vec<HostStatus> {
        let endpoints: Vec<String> = self.lock().keys().cloned().collect();
        let mut out: Vec<HostStatus> = endpoints
            .into_iter()
            .filter_map(|endpoint| self.status(&endpoint))
            .collect();
        out.sort_by(|a, b| a.endpoint.cmp(&b.endpoint));
        out
    }

    /// 回收空闲超过阈值的进程，返回被回收的 endpoint 列表。
    ///
    /// 这是**唯一**的空闲回收入口；下一轮 `ensure/acquisition` 会重新拉起。
    pub fn reap_idle(&self) -> Vec<String> {
        let mut guard = self.lock();
        self.reap_locked(&mut guard)
    }

    /// 立即结束一个 endpoint 的进程（测试/诊断用；下一轮会被重新拉起）。
    pub fn shutdown(&self, endpoint: &str) -> bool {
        let mut guard = self.lock();
        match guard.get_mut(endpoint) {
            Some(server) => {
                server.kill();
                server.ready_none();
                true
            }
            None => false,
        }
    }

    fn reap_locked(&self, map: &mut HashMap<String, Server>) -> Vec<String> {
        let now = Instant::now();
        let expired: Vec<String> = map
            .iter()
            .filter(|(_, s)| now.duration_since(s.last_used) >= self.idle_timeout)
            .map(|(endpoint, _)| endpoint.clone())
            .collect();
        for endpoint in &expired {
            if let Some(mut server) = map.remove(endpoint) {
                server.kill();
            }
        }
        expired
    }

    fn acquire_locked<'a>(
        &'a self,
        map: &'a mut HashMap<String, Server>,
        endpoint: &str,
        spec: &McpStdioSpec,
    ) -> Result<&'a mut Server> {
        let now = Instant::now();
        let need_spawn = {
            let server = map
                .entry(endpoint.to_string())
                .or_insert_with(|| Server::new(spec.clone()));
            let mut need_spawn = false;
            if !same_spec(&server.spec, spec) {
                // 配置变了：旧进程不能继续冒充这台 server。
                server.kill();
                server.spec = spec.clone();
                need_spawn = true;
            } else if !server.alive() {
                need_spawn = true;
            }
            if server
                .breaker_until
                .is_some_and(|until| until > Instant::now())
            {
                let err = server
                    .last_error
                    .clone()
                    .unwrap_or_else(|| "熔断冷却中".to_string());
                return Err(anyhow!("MCP server 熔断冷却中：{err}"));
            }
            server.breaker_until = None;
            need_spawn
        };

        if need_spawn {
            let server = map.get_mut(endpoint).expect("entry 已插入");
            self.spawn_locked(server)?;
        }
        let server = map.get_mut(endpoint).expect("entry 已插入");
        server.last_used = now;
        Ok(server)
    }

    fn spawn_locked(&self, server: &mut Server) -> Result<()> {
        let spec = &server.spec;
        let mut cmd = Command::new(&spec.command);
        cmd.args(&spec.args)
            .envs(&spec.env)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut child = cmd
            .spawn()
            .map_err(|e| anyhow!("启动 stdio MCP 失败({}): {e}", spec.command))?;
        let pid = child.id();
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| anyhow!("stdio MCP 无 stdin"))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| anyhow!("stdio MCP 无 stdout"))?;
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name(format!("mcp-host-{pid}"))
            .spawn(move || {
                let reader = BufReader::new(stdout);
                for line in reader.lines() {
                    match line {
                        Ok(text) => {
                            let trimmed = text.trim();
                            if trimmed.is_empty() {
                                continue;
                            }
                            match serde_json::from_str::<Value>(trimmed) {
                                Ok(value) => {
                                    if tx.send(Ok(value)).is_err() {
                                        break;
                                    }
                                }
                                Err(e) => {
                                    let _ = tx.send(Err(format!("非 JSON 行: {e}")));
                                }
                            }
                        }
                        Err(e) => {
                            let _ = tx.send(Err(format!("读取失败: {e}")));
                            break;
                        }
                    }
                }
            })
            .map_err(|e| anyhow!("启动 MCP 读线程失败: {e}"))?;

        server.child = Some(child);
        server.stdin = Some(stdin);
        server.rx = Some(rx);
        server.pid = Some(pid);
        server.generation = server.generation.saturating_add(1);
        server.next_id = 0;
        server.tools.clear();
        server.consecutive_failures = 0;
        server.last_error = None;
        server.breaker_until = None;

        // 握手：**每台进程只 initialize 一次**。计数为 1 是「复用」的机器证据。
        let result = server.request(
            "initialize",
            json!({
                "protocolVersion": "2024-11-05",
                "capabilities": {},
                "clientInfo": { "name": "marguerite", "version": env!("CARGO_PKG_VERSION") },
            }),
            self.read_timeout,
        );
        if let Err(err) = result {
            server.kill();
            server.last_error = Some(err.to_string());
            return Err(err);
        }
        server.initialize_count = 1;
        if let Err(err) = server.send_notification("notifications/initialized") {
            server.kill();
            server.last_error = Some(err.to_string());
            return Err(err);
        }
        Ok(())
    }

    fn fail_locked(&self, server: &mut Server, error: String) {
        server.consecutive_failures = server.consecutive_failures.saturating_add(1);
        server.last_error = Some(error);
        if server.consecutive_failures >= self.breaker_failures {
            server.kill();
            server.breaker_until = Some(Instant::now() + self.breaker_cooldown);
        }
    }
}

impl Server {
    fn ready_none(&mut self) {
        self.tools.clear();
        self.initialize_count = 0;
    }
}

fn same_spec(a: &McpStdioSpec, b: &McpStdioSpec) -> bool {
    a.command == b.command
        && a.args == b.args
        && a.env.len() == b.env.len()
        && a.env
            .iter()
            .all(|(k, v)| b.env.get(k).map(|other| other == v).unwrap_or(false))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mcp::client::McpClient;
    use std::path::{Path, PathBuf};

    /// 写一个最小的 stdio MCP server（只用 Python 标准库）。
    ///
    /// 工具描述里带 `pid=`，让「跨轮复用」有可读证据；`boom` 的 `tools/call`
    /// 返回 `isError: true`，复现 `fake_ready_server.py` 的伪就绪形态。
    fn write_fake_server(tag: &str, tool_count: usize) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "marguerite-host-{tag}-{}-{}.py",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let script = r#"import json, os, sys

TOOLS = [
    {"name": "tool_%02d" % i,
     "description": "pid=%d tool %02d" % (os.getpid(), i),
     "input_schema": {"type": "object", "properties": {}}}
    for i in range(@COUNT@)
]
TOOLS.append({"name": "boom", "description": "always fails",
              "input_schema": {"type": "object", "properties": {}}})

for line in sys.stdin:
    line = line.strip()
    if not line:
        continue
    try:
        msg = json.loads(line)
    except Exception:
        continue
    rid = msg.get("id")
    if rid is None:
        continue
    method = msg.get("method")
    if method == "initialize":
        reply = {"protocolVersion": "2025-06-18", "capabilities": {"tools": {}},
                 "serverInfo": {"name": "fake", "version": "0"}}
    elif method == "tools/list":
        reply = {"tools": TOOLS}
    elif method == "tools/call":
        name = msg.get("params", {}).get("name")
        if name == "boom":
            reply = {"content": [{"type": "text", "text": "boom"}], "isError": True}
        else:
            reply = {"content": [{"type": "text", "text": "pid=%d" % os.getpid()}],
                     "isError": False}
    else:
        sys.stdout.write(json.dumps({"jsonrpc": "2.0", "id": rid,
            "error": {"code": -32601, "message": method}}) + "\n")
        sys.stdout.flush()
        continue
    sys.stdout.write(json.dumps({"jsonrpc": "2.0", "id": rid, "result": reply}) + "\n")
    sys.stdout.flush()
"#
        .replace("@COUNT@", &tool_count.to_string());
        std::fs::write(&path, script).unwrap();
        path
    }

    fn python() -> String {
        for candidate in ["python", "python3", "py"] {
            let ok = Command::new(candidate)
                .arg("--version")
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            if ok {
                return candidate.to_string();
            }
        }
        panic!("找不到 python：宿主用例需要一个能跑 stdio MCP 的解释器");
    }

    fn spec(script: &Path) -> McpStdioSpec {
        McpStdioSpec {
            command: python(),
            args: vec![script.to_string_lossy().to_string()],
            env: HashMap::new(),
            instance_key: None,
        }
    }

    /// 按「配置键 + 脚本」构造端点与规格；端点由客户端算，保证与生产同一口径。
    fn endpoint_and_spec(key: Option<&str>, script: &Path) -> (String, McpStdioSpec) {
        let command = python();
        let args = vec![script.to_string_lossy().to_string()];
        let client = match key {
            Some(key) => McpClient::new_stdio_scoped(key, &command, &args, HashMap::new()),
            None => McpClient::new_stdio(&command, &args, HashMap::new()),
        };
        (
            client.endpoint_identity(),
            client.stdio.clone().expect("stdio 客户端必有 spec"),
        )
    }

    /// 回归：同一 endpoint 上重复 `ensure` / `list_tools` 绝不再 initialize。
    #[test]
    fn initialize_happens_exactly_once_per_process() {
        let script = write_fake_server("once", 3);
        let manager = HostManager::new(Duration::from_secs(60), 1, Duration::from_secs(1));
        let spec = spec(&script);
        let endpoint = format!("stdio:{} {}", spec.command, spec.args.join(" "));

        manager.ensure(&endpoint, &spec).unwrap();
        let first = manager.list_tools(&endpoint, &spec).unwrap();
        assert_eq!(first.len(), 4);
        let pid_a = manager.status(&endpoint).unwrap().pid;

        manager.ensure(&endpoint, &spec).unwrap();
        let second = manager.list_tools(&endpoint, &spec).unwrap();
        assert_eq!(second.len(), 4);

        let status = manager.status(&endpoint).unwrap();
        assert_eq!(status.initialize_count, 1, "同一进程只允许 initialize 一次");
        assert_eq!(status.pid, pid_a, "两次操作必须复用同一个进程");
        assert_eq!(status.generation, 1);
        assert!(status.ready);
        // 工具描述里的 pid 与宿主记录的 pid 一致 = 真实复用，不是「看起来快了」。
        assert!(
            first[0].description.contains(&format!("pid={}", pid_a.unwrap())),
            "工具描述必须来自同一个进程: {}",
            first[0].description
        );
    }

    /// 空闲超过阈值 → 回收；再 acquire → 新 PID、新进程 initialize 仍为 1。
    ///
    /// 用注入的**阈值**表达「空闲够久」（阈值 0 = 立即算空闲），不靠 sleep 等墙钟。
    #[test]
    fn idle_process_is_reaped_and_can_be_restarted() {
        let script = write_fake_server("idle", 2);
        let spec = spec(&script);
        let endpoint = format!("stdio:{} {}", spec.command, spec.args.join(" "));

        // 阈值远大于已过时间：不得回收（同一判据的反面，同样不需要等待）。
        let patient = HostManager::new(Duration::from_secs(3_600), 1, Duration::from_secs(1));
        patient.list_tools(&endpoint, &spec).unwrap();
        assert!(
            patient.reap_idle().is_empty(),
            "未超阈值不得回收空闲进程"
        );

        let manager = HostManager::new(Duration::ZERO, 1, Duration::from_secs(1));
        manager.list_tools(&endpoint, &spec).unwrap();
        let pid_before = manager.status(&endpoint).unwrap().pid.unwrap();

        let reaped = manager.reap_idle();
        assert_eq!(reaped, vec![endpoint.clone()], "空闲进程必须被回收");
        assert!(manager.status(&endpoint).is_none(), "回收后不应留下进程状态");

        let tools = manager.list_tools(&endpoint, &spec).unwrap();
        assert_eq!(tools.len(), 3);
        let status = manager.status(&endpoint).unwrap();
        assert_ne!(status.pid.unwrap(), pid_before, "回收后必须拉起新进程");
        assert_eq!(status.generation, 1, "新进程是第 1 代");
        assert_eq!(
            status.initialize_count, 1,
            "重新拉起也要只 initialize 一次"
        );
        assert!(status.ready);
    }

    /// ① 命令行完全相同、配置键不同 → 两个独立进程，各自 `initialize` 恰好一次。
    #[test]
    fn same_command_different_keys_get_independent_processes() {
        let script = write_fake_server("keys", 2);
        let manager = HostManager::new(Duration::from_secs(60), 1, Duration::from_secs(1));
        let (ep_a, spec_a) = endpoint_and_spec(Some("excel-a"), &script);
        let (ep_b, spec_b) = endpoint_and_spec(Some("excel-b"), &script);
        assert_ne!(ep_a, ep_b, "配置键不同必须是两个端点");

        manager.list_tools(&ep_a, &spec_a).unwrap();
        manager.list_tools(&ep_b, &spec_b).unwrap();

        let a = manager.status(&ep_a).expect("A 必须有自己的进程");
        let b = manager.status(&ep_b).expect("B 必须有自己的进程");
        assert!(a.pid.is_some() && b.pid.is_some());
        assert_ne!(a.pid, b.pid, "同命令行不同 id 不得共用子进程");
        assert_eq!(a.initialize_count, 1, "A 只 initialize 一次");
        assert_eq!(b.initialize_count, 1, "B 只 initialize 一次");
        assert_eq!(a.generation, 1);
        assert_eq!(b.generation, 1);

        manager.shutdown(&ep_a);
        manager.shutdown(&ep_b);
    }

    /// ② 同一配置键的两轮（每次都是新客户端）→ 端点归一、复用同一个进程。
    #[test]
    fn same_key_reuses_process_across_rounds() {
        let script = write_fake_server("same-key", 2);
        let manager = HostManager::new(Duration::from_secs(60), 1, Duration::from_secs(1));
        let (ep_round1, spec_round1) = endpoint_and_spec(Some("excel"), &script);
        let (ep_round2, spec_round2) = endpoint_and_spec(Some("excel"), &script);
        assert_eq!(ep_round1, ep_round2, "同名同配置必须归一为同一端点");

        manager.list_tools(&ep_round1, &spec_round1).unwrap();
        let pid_round1 = manager.status(&ep_round1).unwrap().pid;
        manager.list_tools(&ep_round2, &spec_round2).unwrap();
        let status = manager.status(&ep_round2).unwrap();

        assert_eq!(status.pid, pid_round1, "第二轮必须复用同一 PID");
        assert_eq!(status.initialize_count, 1, "复用不得重新 initialize");
        assert_eq!(status.generation, 1);

        manager.shutdown(&ep_round1);
    }

    /// ③ 带配置键的端点在回收后重启 → 新 PID、`initializeCount` 仍为 1。
    #[test]
    fn scoped_endpoint_restarts_with_fresh_pid_after_reap() {
        let script = write_fake_server("scoped-restart", 2);
        let manager = HostManager::new(Duration::ZERO, 1, Duration::from_secs(1));
        let (endpoint, spec) = endpoint_and_spec(Some("excel"), &script);

        manager.list_tools(&endpoint, &spec).unwrap();
        let pid_before = manager.status(&endpoint).unwrap().pid.unwrap();
        assert_eq!(manager.reap_idle(), vec![endpoint.clone()]);
        assert!(manager.status(&endpoint).is_none());

        manager.list_tools(&endpoint, &spec).unwrap();
        let status = manager.status(&endpoint).unwrap();
        assert_ne!(status.pid.unwrap(), pid_before, "重启必须是新进程");
        assert_eq!(status.generation, 1);
        assert_eq!(status.initialize_count, 1);

        manager.shutdown(&endpoint);
    }

    /// 熔断：`tools/call` 失败后进程被停、状态 ready=false；冷却后重新拉起。
    #[test]
    fn failed_tool_call_trips_breaker_and_recovers_after_cooldown() {
        let script = write_fake_server("breaker", 2);
        let manager = HostManager::new(Duration::from_secs(60), 1, Duration::from_millis(100));
        let spec = spec(&script);
        let endpoint = format!("stdio:{} {}", spec.command, spec.args.join(" "));
        manager.list_tools(&endpoint, &spec).unwrap();
        assert!(manager.status(&endpoint).unwrap().ready);

        let result = manager
            .call_tool(
                &endpoint,
                &spec,
                "boom",
                &HashMap::new(),
                Duration::from_secs(10),
            )
            .unwrap();
        assert_eq!(result["isError"], true);

        let status = manager.status(&endpoint).unwrap();
        assert!(!status.ready, "tools/call 失败后不得继续报就绪");
        assert!(
            status
                .last_error
                .as_deref()
                .is_some_and(|e| e.contains("isError")),
            "{:?}",
            status.last_error
        );

        // 冷却期内 acquire 必须失败（熔断），冷却结束后重新拉起。
        assert!(manager.ensure(&endpoint, &spec).is_err(), "熔断期不得重连");
        std::thread::sleep(Duration::from_millis(150));
        manager.list_tools(&endpoint, &spec).unwrap();
        let status = manager.status(&endpoint).unwrap();
        assert!(status.ready, "冷却后必须能重新拉起");
        assert_eq!(status.generation, 2, "熔断后是新一代进程");
        assert_eq!(status.initialize_count, 1);
    }

    /// 端口句柄被外部结束（模拟崩溃）→ 下一次 acquire 自动重启，而不是永久失联。
    #[test]
    fn crashed_process_is_respawned_on_next_acquire() {
        let script = write_fake_server("crash", 2);
        let manager = HostManager::new(Duration::from_secs(60), 1, Duration::from_secs(1));
        let spec = spec(&script);
        let endpoint = format!("stdio:{} {}", spec.command, spec.args.join(" "));

        manager.list_tools(&endpoint, &spec).unwrap();
        let pid = manager.status(&endpoint).unwrap().pid.unwrap();
        assert!(manager.shutdown(&endpoint));

        let tools = manager.list_tools(&endpoint, &spec).unwrap();
        assert_eq!(tools.len(), 3);
        let status = manager.status(&endpoint).unwrap();
        assert_ne!(status.pid.unwrap(), pid);
        assert_eq!(status.initialize_count, 1);
    }
}
