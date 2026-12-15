//! `chat.send` 的 MemoryHooks 生产接线：开关、后台写入与单文件上限。
//!
//! 冻结的 `memory::hooks` 只负责事件生成、脱敏和追加写；本模块决定真实会话
//! 何时启用，并由后台 worker 裁剪最旧记录，避免阻塞会话关键路径和审计无限增长。

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use crate::memory::MemoryHooks;
use crate::persistence::config::Config;

pub(crate) const MEMORY_HOOKS_ENV: &str = "MARGUERITE_MEMORY_HOOKS_ENABLED";
const DEFAULT_MAX_FILE_BYTES: u64 = 64 * 1024;

/// 默认关闭：提示词与工具输出可能含敏感内容，新增留痕必须由用户显式选择。
fn enabled_from_env() -> bool {
    std::env::var(MEMORY_HOOKS_ENV)
        .map(|value| {
            matches!(
                value.trim().to_ascii_lowercase().as_str(),
                "1" | "true" | "on" | "yes"
            )
        })
        .unwrap_or(false)
}

fn io_lock() -> &'static tokio::sync::Mutex<()> {
    static LOCK: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| tokio::sync::Mutex::new(()))
}

enum HookMessage {
    SessionStart,
    UserPrompt(String),
    PostToolUse {
        tool: String,
        success: bool,
        output: String,
        duration_ms: u64,
    },
    Summary(String),
    SessionEnd,
    #[cfg(test)]
    Flush(tokio::sync::oneshot::Sender<()>),
}

struct HookWorker {
    hooks: MemoryHooks,
    data_dir: PathBuf,
    max_file_bytes: u64,
}

fn atomic_temp_path(path: &Path) -> PathBuf {
    let mut name = path
        .file_name()
        .map(|name| name.to_os_string())
        .unwrap_or_else(|| std::ffi::OsString::from("hooks"));
    name.push(format!(".{}.tmp", std::process::id()));
    path.with_file_name(name)
}

/// 裁剪是整文件替换，不能像追加事件一样直接截断目标后重写。
/// 临时文件写失败或 rename 失败时都保留原文件；清理失败只追加告警，不覆盖主错误。
async fn replace_file_atomically(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = atomic_temp_path(path);
    if let Err(error) = tokio::fs::write(&tmp, bytes).await {
        if let Err(cleanup_error) = tokio::fs::remove_file(&tmp).await {
            if cleanup_error.kind() != std::io::ErrorKind::NotFound {
                tracing::warn!(path = %tmp.display(), error = %cleanup_error, "memory hooks 临时文件清理失败");
            }
        }
        return Err(error);
    }
    let replace_tmp = tmp.clone();
    let replace_path = path.to_path_buf();
    let replace_result = tokio::task::spawn_blocking(move || {
        crate::memory::replace_file(&replace_tmp, &replace_path)
    })
    .await
    .map_err(std::io::Error::other)
    .and_then(|result| result);
    if let Err(error) = replace_result {
        if let Err(cleanup_error) = tokio::fs::remove_file(&tmp).await {
            if cleanup_error.kind() != std::io::ErrorKind::NotFound {
                tracing::warn!(path = %tmp.display(), error = %cleanup_error, "memory hooks 临时文件清理失败");
            }
        }
        return Err(error);
    }
    Ok(())
}

impl HookWorker {
    fn file_path(&self) -> PathBuf {
        let date = chrono::Utc::now().format("%Y-%m-%d").to_string();
        self.data_dir
            .join("memory")
            .join("hooks")
            .join(format!("hooks-{date}.jsonl"))
    }

    /// 保留末尾完整 JSONL 行；单条事件超过上限时宁可丢弃该条，也不写半截 JSON。
    async fn enforce_file_cap(&self) {
        let path = self.file_path();
        let metadata = match tokio::fs::metadata(&path).await {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return,
            Err(error) => {
                tracing::warn!(path = %path.display(), %error, "memory hooks 上限检查失败");
                return;
            }
        };
        if metadata.len() <= self.max_file_bytes {
            return;
        }
        let bytes = match tokio::fs::read(&path).await {
            Ok(bytes) => bytes,
            Err(error) => {
                tracing::warn!(path = %path.display(), %error, "memory hooks 上限裁剪读取失败");
                return;
            }
        };
        let mut start = bytes.len();
        let mut kept = 0u64;
        for line in bytes.split_inclusive(|byte| *byte == b'\n').rev() {
            if kept.saturating_add(line.len() as u64) > self.max_file_bytes {
                break;
            }
            kept += line.len() as u64;
            start -= line.len();
        }
        if let Err(error) = replace_file_atomically(&path, &bytes[start..]).await {
            tracing::warn!(path = %path.display(), %error, "memory hooks 上限截断失败；原文件保持不变");
        }
    }

    async fn handle(&self, message: HookMessage) {
        let _guard = io_lock().lock().await;
        match message {
            HookMessage::SessionStart => self.hooks.on_session_start().await,
            HookMessage::UserPrompt(prompt) => self.hooks.on_user_prompt(&prompt).await,
            HookMessage::PostToolUse {
                tool,
                success,
                output,
                duration_ms,
            } => {
                self.hooks
                    .on_post_tool_use(&tool, success, &output, duration_ms)
                    .await;
            }
            HookMessage::Summary(text) => self.hooks.on_summary(&text).await,
            HookMessage::SessionEnd => self.hooks.on_session_end().await,
            #[cfg(test)]
            HookMessage::Flush(done) => {
                if done.send(()).is_err() {
                    tracing::warn!("memory hooks 测试 flush 接收方已关闭");
                }
                return;
            }
        }
        self.enforce_file_cap().await;
    }
}

#[derive(Clone)]
pub(crate) struct ChatMemoryHooks {
    sender: Option<tokio::sync::mpsc::UnboundedSender<HookMessage>>,
    #[cfg(test)]
    data_dir: PathBuf,
}

impl ChatMemoryHooks {
    pub(crate) fn new(session_id: &str, project: String) -> Self {
        Self::with_policy(
            session_id,
            project,
            Config::config_dir(),
            enabled_from_env(),
            DEFAULT_MAX_FILE_BYTES,
        )
    }

    fn with_policy(
        session_id: &str,
        project: String,
        data_dir: PathBuf,
        enabled: bool,
        max_file_bytes: u64,
    ) -> Self {
        let sender = if enabled {
            let worker = HookWorker {
                hooks: MemoryHooks::new(session_id, project, data_dir.clone()),
                data_dir: data_dir.clone(),
                max_file_bytes,
            };
            let (sender, mut receiver) = tokio::sync::mpsc::unbounded_channel();
            tokio::spawn(async move {
                while let Some(message) = receiver.recv().await {
                    worker.handle(message).await;
                }
            });
            Some(sender)
        } else {
            None
        };
        Self {
            sender,
            #[cfg(test)]
            data_dir,
        }
    }

    fn send(&self, message: HookMessage) {
        let Some(sender) = &self.sender else {
            return;
        };
        if sender.send(message).is_err() {
            tracing::warn!("memory hooks 后台写任务已停止，事件未能投递");
        }
    }

    #[cfg(test)]
    fn file_path(&self) -> PathBuf {
        let date = chrono::Utc::now().format("%Y-%m-%d").to_string();
        self.data_dir
            .join("memory")
            .join("hooks")
            .join(format!("hooks-{date}.jsonl"))
    }

    #[cfg(test)]
    async fn flush(&self) {
        if self.sender.is_none() {
            return;
        }
        let (done, wait) = tokio::sync::oneshot::channel();
        self.send(HookMessage::Flush(done));
        wait.await.expect("后台 worker 必须处理完前序 hooks 事件");
    }

    pub(crate) async fn on_session_start(&self) {
        self.send(HookMessage::SessionStart);
    }

    pub(crate) async fn on_user_prompt(&self, prompt: &str) {
        self.send(HookMessage::UserPrompt(prompt.to_string()));
    }

    pub(crate) async fn on_post_tool_use(
        &self,
        tool: &str,
        success: bool,
        output: &str,
        duration_ms: u64,
    ) {
        self.send(HookMessage::PostToolUse {
            tool: tool.to_string(),
            success,
            output: output.to_string(),
            duration_ms,
        });
    }

    pub(crate) async fn on_summary(&self, assistant_text: &str) {
        self.send(HookMessage::Summary(assistant_text.to_string()));
    }

    pub(crate) async fn on_session_end(&self) {
        self.send(HookMessage::SessionEnd);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn hooks_file_cap_truncates_old_events_and_keeps_valid_jsonl() {
        let dir = crate::tests::test_serialization::unique_temp_path("memory-hooks-cap");
        let hooks = ChatMemoryHooks::with_policy(
            "cap-session",
            "cap-project".into(),
            dir.clone(),
            true,
            1024,
        );
        for index in 0..24 {
            hooks
                .on_user_prompt(&format!("event-{index}-{}", "x".repeat(300)))
                .await;
        }
        hooks.flush().await;

        let path = hooks.file_path();
        let bytes = std::fs::read(&path).expect("启用后必须产生 hooks 文件");
        assert!(
            bytes.len() as u64 <= 1024,
            "单文件必须 capped: {}",
            bytes.len()
        );
        let text = String::from_utf8(bytes).expect("JSONL 必须是 UTF-8");
        let lines: Vec<&str> = text.lines().collect();
        assert!(!lines.is_empty(), "上限内应保留最近事件");
        assert!(lines.len() < 24, "超限后必须丢弃最旧事件");
        for line in lines {
            serde_json::from_str::<serde_json::Value>(line).expect("截断后每行仍必须是完整 JSON");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn cap_replacement_overwrites_an_existing_file() {
        let dir = crate::tests::test_serialization::unique_temp_path("memory-hooks-replace");
        std::fs::create_dir_all(&dir).expect("创建临时目录");
        let path = dir.join("hooks.jsonl");
        replace_file_atomically(&path, b"first\n")
            .await
            .expect("首次写入");
        replace_file_atomically(&path, b"second\n")
            .await
            .expect("Windows 也必须覆盖既有文件");
        assert_eq!(std::fs::read(&path).expect("读取替换结果"), b"second\n");
        assert!(!atomic_temp_path(&path).exists(), "不得残留临时文件");
        std::fs::remove_dir_all(&dir).expect("清理临时目录");
    }

    #[tokio::test]
    async fn failed_cap_replacement_preserves_the_original_file() {
        let dir = crate::tests::test_serialization::unique_temp_path("memory-hooks-atomic");
        std::fs::create_dir_all(&dir).expect("创建临时目录");
        let path = dir.join("hooks.jsonl");
        std::fs::write(&path, b"old-complete-line\n").expect("写入原始完整 JSONL");
        // 同目录临时路径被目录占用时，write 必然失败；不得先截断原文件。
        std::fs::create_dir(atomic_temp_path(&path)).expect("制造临时文件写入冲突");
        replace_file_atomically(&path, b"new-partial-line\n")
            .await
            .expect_err("临时文件写入失败必须向上返回");
        assert_eq!(
            std::fs::read(&path).expect("读取原文件"),
            b"old-complete-line\n".to_vec(),
            "替换失败不得破坏原有审计内容"
        );
        std::fs::remove_dir_all(&dir).expect("清理临时目录");
    }

    #[test]
    fn default_switch_is_off_and_explicit_values_enable_it() {
        let _serial = crate::tests::test_serialization::lock_blocking();
        let _off = crate::tests::test_serialization::EnvVarGuard::remove(MEMORY_HOOKS_ENV);
        assert!(!enabled_from_env());
        let _on = crate::tests::test_serialization::EnvVarGuard::set(MEMORY_HOOKS_ENV, "true");
        assert!(enabled_from_env());
    }
}
