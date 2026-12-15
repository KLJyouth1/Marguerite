//! dsh 插件宿主客户端（Marguerite → `@deepseek-ai/dsh` 生态）
//!
//! 为什么需要它：`dist/market/dsh-manifests/*.plugin.json` 里每一条都写着
//! 「本工作台不执行 Cordis(TS) 插件，故 entry 恒为 null」—— 也就是说我们只
//! **声明**了 dsh 生态，一个插件都没真正跑过。本模块把「加载一个真包并调用它的
//! 一个方法」落成可用的调用面：Node 侧宿主见 `tools/dsh-host/host.mjs`，
//! Rust 侧只负责起进程、喂一行 JSON、收一行 JSON。
//!
//! 三条硬约束（对应用户的验收口径）：
//! 1. **超时**：每次调用都有上限，超时按进程树终止（复用 `security::exec` 的
//!    `ProcessTreeGuard`），不是只丢 future。
//! 2. **失败关闭**：加载失败 / 方法不存在 / 方法抛错 / 响应不是 JSON，一律返回
//!    `Err`，绝不返回伪造的空值。
//! 3. **可观测**：每次调用都记 `plugin / method / elapsed_ms / ok`，失败带原因。

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::Command;

use crate::security::exec::ProcessTreeGuard;

/// 默认单次调用超时。冷启动 Node + 加载 dsh 包约 100–300ms，给足余量。
pub const DEFAULT_CALL_TIMEOUT: Duration = Duration::from_secs(8);

/// 宿主的失败分类（错误码稳定，便于前端与日志按类型分流）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DshHostError {
    /// 没找到宿主脚本或插件根目录（部署缺件，不是插件的问题）
    NotConfigured(String),
    /// Node 进程起不来
    Spawn(String),
    /// 超过调用预算，进程树已被终止
    Timeout {
        /// 本次预算
        timeout_ms: u64,
        /// 插件包名
        plugin: String,
        /// 方法名
        method: String,
    },
    /// 宿主输出不是可解析的 JSON，或缺少 `ok` 字段
    BadResponse(String),
    /// 插件自己报告失败（加载 / 方法缺失 / 运行期抛错）
    Plugin {
        /// 宿主给出的分类：load / method / runtime / config / bad_request
        kind: String,
        /// 原始错误信息
        message: String,
    },
}

impl DshHostError {
    /// 稳定错误码（工具层直接用它填 `ToolResult::Error.code`）。
    pub fn code(&self) -> &'static str {
        match self {
            DshHostError::NotConfigured(_) => "DSH_NOT_CONFIGURED",
            DshHostError::Spawn(_) => "DSH_SPAWN_FAILED",
            DshHostError::Timeout { .. } => "DSH_TIMEOUT",
            DshHostError::BadResponse(_) => "DSH_BAD_RESPONSE",
            DshHostError::Plugin { .. } => "DSH_PLUGIN_ERROR",
        }
    }
}

impl std::fmt::Display for DshHostError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DshHostError::NotConfigured(detail) => {
                write!(f, "dsh 插件宿主未就绪: {detail}")
            }
            DshHostError::Spawn(detail) => write!(f, "dsh 宿主进程启动失败: {detail}"),
            DshHostError::Timeout {
                timeout_ms,
                plugin,
                method,
            } => write!(
                f,
                "dsh 插件调用超时（{timeout_ms}ms，已终止进程树）: {plugin}::{method}"
            ),
            DshHostError::BadResponse(detail) => {
                write!(f, "dsh 宿主响应不可解析: {detail}")
            }
            DshHostError::Plugin { kind, message } => {
                write!(f, "dsh 插件失败（{kind}）: {message}")
            }
        }
    }
}

impl std::error::Error for DshHostError {}

/// 一次 dsh 插件调用的客户端。
#[derive(Debug, Clone)]
pub struct DshPluginHost {
    node: String,
    plugin_root: PathBuf,
    script: PathBuf,
}

impl DshPluginHost {
    /// 显式构造（测试与嵌入方用）。
    pub fn new(
        node: impl Into<String>,
        plugin_root: impl Into<PathBuf>,
        script: impl Into<PathBuf>,
    ) -> Self {
        Self {
            node: node.into(),
            plugin_root: plugin_root.into(),
            script: script.into(),
        }
    }

    /// 按工作区发现：脚本默认 `<workspace>/tools/dsh-host/host.mjs`，
    /// 插件根默认 `<workspace>/.dsh/node_modules`，两者都可被环境变量覆盖：
    /// - `MARGUERITE_DSH_HOST`：宿主脚本路径；
    /// - `MARGUERITE_DSH_NODE_MODULES`：插件解析根（dsh 的 profile node_modules）；
    /// - `MARGUERITE_DSH_NODE`：node 可执行文件（默认 `node`）。
    ///
    /// 缺件时返回 `NotConfigured` 而不是猜一个路径 —— 猜出来的路径会让调用
    /// 以「包不存在」的形式失败，把部署问题伪装成插件问题。
    pub fn discover(workspace: &Path) -> Result<Self, DshHostError> {
        let script_candidates: Vec<PathBuf> = std::env::var_os("MARGUERITE_DSH_HOST")
            .map(|value| vec![PathBuf::from(value)])
            .unwrap_or_else(|| {
                vec![
                    workspace.join("tools").join("dsh-host").join("host.mjs"),
                    // 会话根常常是仓库子目录；向上找一级覆盖这种布局。
                    workspace
                        .join("..")
                        .join("tools")
                        .join("dsh-host")
                        .join("host.mjs"),
                ]
            });
        let script = script_candidates
            .iter()
            .find(|candidate| candidate.is_file())
            .cloned()
            .ok_or_else(|| {
                DshHostError::NotConfigured(format!(
                    "宿主脚本不存在: {}（可用 MARGUERITE_DSH_HOST 覆盖）",
                    script_candidates
                        .iter()
                        .map(|path| path.display().to_string())
                        .collect::<Vec<_>>()
                        .join(" | ")
                ))
            })?;

        let plugin_roots: Vec<PathBuf> = std::env::var_os("MARGUERITE_DSH_NODE_MODULES")
            .map(|value| vec![PathBuf::from(value)])
            .unwrap_or_else(|| {
                vec![
                    workspace.join(".dsh").join("node_modules"),
                    // 本仓 dsh 安装位置（`dsh-data/` 随仓库存在，不是作者机器路径）。
                    workspace
                        .join("dsh-data")
                        .join("profiles")
                        .join("node_modules"),
                ]
            });
        let plugin_root = plugin_roots
            .iter()
            .find(|candidate| candidate.is_dir())
            .cloned()
            .ok_or_else(|| {
                DshHostError::NotConfigured(format!(
                    "插件根目录不存在: {}（可用 MARGUERITE_DSH_NODE_MODULES 指向 dsh 的 profile node_modules）",
                    plugin_roots
                        .iter()
                        .map(|path| path.display().to_string())
                        .collect::<Vec<_>>()
                        .join(" | ")
                ))
            })?;
        Ok(Self::new(
            std::env::var("MARGUERITE_DSH_NODE").unwrap_or_else(|_| "node".to_string()),
            plugin_root,
            script,
        ))
    }

    /// 调用插件的一个方法。
    ///
    /// `args` 是方法的位置参数数组（dsh 服务的方法多为单参对象）。
    pub async fn call(
        &self,
        plugin: &str,
        method: &str,
        args: Value,
        timeout: Duration,
    ) -> Result<Value, DshHostError> {
        let started = Instant::now();
        let result = self.call_inner(plugin, method, args, timeout).await;
        match &result {
            Ok(_) => tracing::info!(
                plugin,
                method,
                elapsed_ms = started.elapsed().as_millis() as u64,
                ok = true,
                "dsh plugin call"
            ),
            Err(error) => tracing::warn!(
                plugin,
                method,
                elapsed_ms = started.elapsed().as_millis() as u64,
                ok = false,
                code = error.code(),
                detail = %error,
                "dsh plugin call"
            ),
        }
        result
    }

    async fn call_inner(
        &self,
        plugin: &str,
        method: &str,
        args: Value,
        timeout: Duration,
    ) -> Result<Value, DshHostError> {
        let request = json!({
            "id": "call-1",
            "op": "call",
            "plugin": plugin,
            "method": method,
            "args": args,
        });
        let mut child = Command::new(&self.node)
            .arg(&self.script)
            .env("DSH_PLUGIN_ROOT", &self.plugin_root)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(|error| DshHostError::Spawn(format!("{}: {error}", self.node)))?;

        // 守卫在函数返回（含超时返回）时接管：杀掉整棵树，而不是只丢 future。
        let mut tree = ProcessTreeGuard::new(child.id());

        let mut stdin = match child.stdin.take() {
            Some(stdin) => stdin,
            None => {
                tree.disarm();
                return Err(DshHostError::Spawn("宿主 stdin 不可用".into()));
            }
        };
        let mut stdout = match child.stdout.take() {
            Some(stdout) => stdout,
            None => {
                tree.disarm();
                return Err(DshHostError::Spawn("宿主 stdout 不可用".into()));
            }
        };
        let mut stderr = match child.stderr.take() {
            Some(stderr) => stderr,
            None => {
                tree.disarm();
                return Err(DshHostError::Spawn("宿主 stderr 不可用".into()));
            }
        };

        let out_task = tokio::spawn(async move {
            let mut buf = Vec::new();
            stdout.read_to_end(&mut buf).await.map(|_| buf)
        });
        let err_task = tokio::spawn(async move {
            let mut buf = Vec::new();
            stderr.read_to_end(&mut buf).await.map(|_| buf)
        });

        let mut payload = serde_json::to_vec(&request)
            .map_err(|error| DshHostError::BadResponse(format!("请求序列化失败: {error}")))?;
        payload.push(b'\n');
        let write = stdin.write_all(&payload).await;
        drop(stdin);
        if let Err(error) = write {
            out_task.abort();
            err_task.abort();
            // tree 未 disarm：返回时由守卫终止进程树。
            return Err(DshHostError::Spawn(format!("写入请求失败: {error}")));
        }

        let status = match tokio::time::timeout(timeout, child.wait()).await {
            Ok(Ok(status)) => status,
            Ok(Err(error)) => {
                out_task.abort();
                err_task.abort();
                return Err(DshHostError::Spawn(format!("等待宿主退出失败: {error}")));
            }
            Err(_) => {
                out_task.abort();
                err_task.abort();
                return Err(DshHostError::Timeout {
                    timeout_ms: timeout.as_millis() as u64,
                    plugin: plugin.to_string(),
                    method: method.to_string(),
                });
            }
        };
        tree.disarm();

        let stdout = out_task
            .await
            .map_err(|error| DshHostError::BadResponse(format!("读取 stdout 失败: {error}")))?
            .map_err(|error| DshHostError::BadResponse(format!("stdout 读取错误: {error}")))?;
        let stderr = err_task
            .await
            .map_err(|error| DshHostError::BadResponse(format!("读取 stderr 失败: {error}")))?
            .unwrap_or_default();

        let text = String::from_utf8_lossy(&stdout);
        let line = text
            .lines()
            .rev()
            .find(|line| line.trim_start().starts_with('{'))
            .ok_or_else(|| {
                DshHostError::BadResponse(format!(
                    "宿主没有输出 JSON（exit={status}，stderr={}）",
                    String::from_utf8_lossy(&stderr).trim()
                ))
            })?;
        let response: Value = serde_json::from_str(line).map_err(|error| {
            DshHostError::BadResponse(format!("JSON 解析失败: {error}: {line}"))
        })?;

        if response.get("ok").and_then(Value::as_bool) == Some(true) {
            return Ok(response.get("value").cloned().unwrap_or(Value::Null));
        }
        let kind = response
            .pointer("/error/kind")
            .and_then(Value::as_str)
            .unwrap_or("unknown")
            .to_string();
        let message = response
            .pointer("/error/message")
            .and_then(Value::as_str)
            .unwrap_or("插件未给出错误信息")
            .to_string();
        Err(DshHostError::Plugin { kind, message })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 夹具根：`core/tests/fixtures/dsh_plugin`。里面有两个包：
    /// `dsh-fixture-service`（服务型：default export 是 class）与最小 `cordis`。
    fn fixture_root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("fixtures")
            .join("dsh_plugin")
    }

    fn host() -> DshPluginHost {
        DshPluginHost::new(
            std::env::var("MARGUERITE_DSH_NODE").unwrap_or_else(|_| "node".to_string()),
            fixture_root(),
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("..")
                .join("tools")
                .join("dsh-host")
                .join("host.mjs"),
        )
    }

    #[tokio::test]
    async fn service_plugin_method_returns_real_value() {
        let value = host()
            .call(
                "dsh-fixture-service",
                "echo",
                json!(["hello"]),
                DEFAULT_CALL_TIMEOUT,
            )
            .await
            .expect("服务型插件应能加载并调用");
        assert_eq!(value.get("echo").and_then(Value::as_str), Some("hello"));
        assert_eq!(
            value.get("marker").and_then(Value::as_str),
            Some("fixture-service"),
            "构造函数必须真的跑过（marker 由构造期写入）"
        );
    }

    #[tokio::test]
    async fn method_that_throws_is_reported_not_swallowed() {
        let error = host()
            .call(
                "dsh-fixture-service",
                "boom",
                json!([]),
                DEFAULT_CALL_TIMEOUT,
            )
            .await
            .expect_err("抛错必须变成 Err");
        match error {
            DshHostError::Plugin { kind, message } => {
                assert_eq!(kind, "runtime");
                assert!(
                    message.contains("fixture boom"),
                    "原始信息必须保留: {message}"
                );
            }
            other => panic!("期望 Plugin 错误，实际 {other:?}"),
        }
    }

    #[tokio::test]
    async fn unknown_method_fails_closed() {
        let error = host()
            .call(
                "dsh-fixture-service",
                "no_such_method",
                json!([]),
                DEFAULT_CALL_TIMEOUT,
            )
            .await
            .expect_err("未知方法必须失败");
        assert_eq!(error.code(), "DSH_PLUGIN_ERROR");
        assert!(error.to_string().contains("no_such_method"));
    }

    #[tokio::test]
    async fn unknown_plugin_fails_closed() {
        let error = host()
            .call(
                "dsh-plugin-that-does-not-exist",
                "x",
                json!([]),
                DEFAULT_CALL_TIMEOUT,
            )
            .await
            .expect_err("未知插件必须失败");
        assert_eq!(error.code(), "DSH_PLUGIN_ERROR");
    }

    /// 超时必须终结进程，且必须在预算附近返回 —— 不能等插件自己 30 秒醒来。
    #[tokio::test]
    async fn hanging_method_times_out_and_is_killed() {
        let started = Instant::now();
        let error = host()
            .call(
                "dsh-fixture-service",
                "slow",
                json!([]),
                Duration::from_millis(400),
            )
            .await
            .expect_err("卡死的方法必须超时");
        assert_eq!(error.code(), "DSH_TIMEOUT");
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "超时后应立即返回，实际耗时 {:?}",
            started.elapsed()
        );
    }
}
