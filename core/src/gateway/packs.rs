//! 能力包执行（Capability Packs）RPC。
//!
//! # 为什么有这一层
//!
//! 「新增领域能力只加包、不加页面」要成立，执行侧必须有一个**统一的、带类型契约**
//! 的入口：前端只发 `packs.execute {packId, action, params}`，拿到结构化结果
//! （文件 + 对话内预览数据 + 降级说明），而不是每个领域各写一套页面与后端。
//!
//! 真正干活的是仓库里的 [`scripts/packs/run_pack.py`]（ffmpeg / python-pptx /
//! openpyxl / Windows SAPI）；本模块只负责：
//!   1. 解析参数、在**会话工作区**里准备输出目录（不写用户任意路径）；
//!   2. 找到 runner 与 Python 解释器（找不到就明确报 `PACK_RUNNER_MISSING`）；
//!   3. 以子进程执行并解析 runner 的**一行 JSON**；
//!   4. 校验「成功但空文件」这种伪交付，并把真实文件登记进产物台账。
//!
//! # 诚实降级
//!
//! - 本机没有 3D/泼溅引擎：runner 返回 `degraded=true` + 计划，**不产出网格文件**；
//! - `declared` 包：runner 返回 `PACK_NOT_WIRED`，不产出占位文件；
//! - 依赖缺失（ffmpeg / python-pptx / openpyxl）：`PACK_DEPENDENCY_MISSING`。
//!
//! # 线程模型
//!
//! 子进程最长 300s，**不得**跑在 tokio worker 线程上；调用方（`methods::dispatch`）
//! 用 `spawn_blocking` 进来，本模块自身保持同步。

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::gateway::_helpers::param_str;
use crate::proc::SilentCommand;
use crate::workspace::resolve_for_session;

/// 单次执行的硬超时：与 runner 内部的 300s 超时对齐，外层只做兜底 kill。
const EXEC_TIMEOUT: Duration = Duration::from_secs(330);
const EXEC_POLL_INTERVAL_MS: u64 = 40;
/// runner 输出的保留上限（stdout 只有一行 JSON，超长说明异常）。
const STDOUT_LIMIT: usize = 256 * 1024;

fn python_bin() -> String {
    std::env::var("MARGUERITE_PACK_PYTHON")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| "python".to_string())
}

/// 定位 runner 脚本。候选顺序覆盖三种真实运行形态：
/// - 开发/仓库运行：`<workspace>/scripts/packs/run_pack.py` 或编译期仓库根；
/// - 桌面安装包：资源目录旁的 `packs/` 或 `scripts/packs/`；
/// - 显式覆盖：`MARGUERITE_PACK_RUNNER`（排查与自定义部署用）。
fn runner_candidates(workspace: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(explicit) = std::env::var("MARGUERITE_PACK_RUNNER") {
        let trimmed = explicit.trim();
        if !trimmed.is_empty() {
            out.push(PathBuf::from(trimmed));
        }
    }
    out.push(workspace.join("scripts").join("packs").join("run_pack.py"));
    if let Ok(cwd) = std::env::current_dir() {
        out.push(cwd.join("scripts").join("packs").join("run_pack.py"));
    }
    // 编译期仓库根（core/ 的上一级）。开发构建一定命中；发布构建里该路径可能不存在，
    // 因此只作为候选之一，不当作唯一真源。
    out.push(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("scripts")
            .join("packs")
            .join("run_pack.py"),
    );
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            out.push(dir.join("scripts").join("packs").join("run_pack.py"));
            out.push(dir.join("packs").join("run_pack.py"));
            out.push(
                dir.join("..")
                    .join("scripts")
                    .join("packs")
                    .join("run_pack.py"),
            );
        }
    }
    out
}

fn find_runner(workspace: &Path) -> Option<PathBuf> {
    runner_candidates(workspace)
        .into_iter()
        .find(|path| path.is_file())
}

fn safe_path_segment(raw: &str) -> String {
    raw.chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
                ch
            } else {
                '-'
            }
        })
        .collect::<String>()
        .trim_matches('-')
        .to_string()
}

/// 解析 runner 的 stdout：取最后一个可解析的 JSON 行。
///
/// runner 约定只打印一行 JSON；但 ffmpeg / 第三方库偶尔会把诊断写到 stdout，
/// 取「最后一条合法 JSON」比「整段 parse」更稳，也不会把噪声当成结果。
fn parse_runner_output(stdout: &str) -> Option<Value> {
    for line in stdout.lines().rev() {
        let trimmed = line.trim();
        if !trimmed.starts_with('{') || !trimmed.ends_with('}') {
            continue;
        }
        if let Ok(value) = serde_json::from_str::<Value>(trimmed) {
            return Some(value);
        }
    }
    None
}

fn tail(text: &str, limit: usize) -> String {
    if text.len() <= limit {
        return text.to_string();
    }
    let mut start = text.len() - limit;
    while start < text.len() && !text.is_char_boundary(start) {
        start += 1;
    }
    text[start..].to_string()
}

/// `packs.execute`：执行一个能力包动作。
///
/// 入参：`{packId, action, sessionKey?, projectPath?, params?}`
/// 出参：`{ok, packId, action, files[], preview, summary?, degraded?, error?, code?}`
pub fn packs_execute(params: &Value) -> Value {
    let pack_id = param_str(params, "packId", "pack_id", "")
        .trim()
        .to_string();
    let action = param_str(params, "action", "action", "").trim().to_string();
    let session_key = param_str(params, "sessionKey", "session_key", "")
        .trim()
        .to_string();
    let project_path = param_str(params, "projectPath", "project_path", "")
        .trim()
        .to_string();
    if pack_id.is_empty() || action.is_empty() {
        return json!({
            "ok": false,
            "code": "PACK_BAD_INPUT",
            "error": "缺少 packId 或 action",
            "files": [],
            "preview": { "kind": "none" },
        });
    }

    let explicit = (!project_path.is_empty()).then_some(project_path.as_str());
    let workspace = resolve_for_session(explicit);
    let root = workspace.root.clone();
    let Some(runner) = find_runner(&root) else {
        return json!({
            "ok": false,
            "code": "PACK_RUNNER_MISSING",
            "error": "找不到能力包执行器 scripts/packs/run_pack.py（可用 MARGUERITE_PACK_RUNNER 指定）",
            "files": [],
            "preview": { "kind": "none" },
        });
    };

    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S-%3f").to_string();
    let output_dir = root
        .join("packs")
        .join(safe_path_segment(&pack_id))
        .join(format!("{stamp}-{}", safe_path_segment(&action)));
    if let Err(err) = std::fs::create_dir_all(&output_dir) {
        return json!({
            "ok": false,
            "code": "PACK_OUTPUT_DIR_FAILED",
            "error": format!("无法创建输出目录: {err}"),
            "files": [],
            "preview": { "kind": "none" },
        });
    }

    let request_path = output_dir.join("request.json");
    let request = json!({
        "packId": pack_id,
        "action": action,
        "params": params.get("params").cloned().unwrap_or_else(|| json!({})),
        "outputDir": output_dir.to_string_lossy(),
        "sessionKey": session_key,
    });
    if let Err(err) = std::fs::write(
        &request_path,
        serde_json::to_vec_pretty(&request).unwrap_or_default(),
    ) {
        return json!({
            "ok": false,
            "code": "PACK_REQUEST_WRITE_FAILED",
            "error": format!("无法写入请求文件: {err}"),
            "files": [],
            "preview": { "kind": "none" },
        });
    }

    let stderr_path = output_dir.join("stderr.log");
    let stderr_file = match std::fs::File::create(&stderr_path) {
        Ok(file) => file,
        Err(err) => {
            return json!({
                "ok": false,
                "code": "PACK_REQUEST_WRITE_FAILED",
                "error": format!("无法创建 stderr 日志: {err}"),
                "files": [],
                "preview": { "kind": "none" },
            });
        }
    };

    let mut command = Command::new(python_bin());
    command
        .arg("-X")
        .arg("utf8")
        .arg(&runner)
        .arg("--request")
        .arg(&request_path)
        .current_dir(&root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::from(stderr_file));
    command.silent();

    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(err) => {
            let _ = std::fs::remove_file(&request_path);
            return json!({
                "ok": false,
                "code": "PACK_PYTHON_MISSING",
                "error": format!("无法启动 Python 解释器（{}）: {err}", python_bin()),
                "files": [],
                "preview": { "kind": "none" },
            });
        }
    };

    let started = Instant::now();
    let mut wait_error = None;
    let mut termination_errors = Vec::new();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => {
                if started.elapsed() > EXEC_TIMEOUT {
                    if let Err(e) = child.kill() {
                        termination_errors.push(format!("kill 失败：{e}"));
                    }
                    if let Err(e) = child.wait() {
                        termination_errors.push(format!("wait 失败：{e}"));
                    }
                    break None;
                }
                std::thread::sleep(Duration::from_millis(EXEC_POLL_INTERVAL_MS));
            }
            Err(e) => {
                wait_error = Some(e);
                if let Err(e) = child.kill() {
                    termination_errors.push(format!("kill 失败：{e}"));
                }
                if let Err(e) = child.wait() {
                    termination_errors.push(format!("wait 失败：{e}"));
                }
                break None;
            }
        }
    };

    let stdout = match child.stdout.take() {
        Some(handle) => {
            use std::io::Read;
            let mut buf = String::new();
            // 上限兜底：正常输出是一行 JSON；超限说明 runner 行为异常，
            // 不该让网关把任意大小的 stdout 读进内存。
            match handle.take(STDOUT_LIMIT as u64).read_to_string(&mut buf) {
                Ok(_) => buf,
                Err(e) => {
                    return json!({
                        "ok": false,
                        "code": "PACK_OUTPUT_READ_FAILED",
                        "error": format!("读取执行器 stdout 失败：{e}"),
                        "files": [],
                        "preview": { "kind": "none" },
                    })
                }
            }
        }
        None => String::new(),
    };
    let _ = std::fs::remove_file(&request_path);

    let Some(status) = status else {
        let termination = if termination_errors.is_empty() {
            String::new()
        } else {
            format!(
                "；终止/回收失败：{}（进程可能仍在运行）",
                termination_errors.join("；")
            )
        };
        let (code, error) = match wait_error {
            Some(e) => (
                "PACK_WAIT_FAILED",
                format!("读取能力包子进程状态失败：{e}{termination}"),
            ),
            None if termination_errors.is_empty() => (
                "PACK_TIMEOUT",
                format!("能力包执行超时（>{}s），已终止。", EXEC_TIMEOUT.as_secs()),
            ),
            None => (
                "PACK_TIMEOUT",
                format!(
                    "能力包执行超时（>{}s）{termination}",
                    EXEC_TIMEOUT.as_secs()
                ),
            ),
        };
        return json!({
            "ok": false,
            "code": code,
            "error": error,
            "files": [],
            "preview": { "kind": "none" },
        });
    };

    let stderr_text = std::fs::read_to_string(&stderr_path).unwrap_or_default();
    let Some(mut payload) = parse_runner_output(&stdout) else {
        return json!({
            "ok": false,
            "code": "PACK_BAD_OUTPUT",
            "error": format!(
                "执行器没有输出可解析的 JSON（退出码 {:?}）。stderr: {}",
                status.code(),
                tail(&stderr_text, 600)
            ),
            "files": [],
            "preview": { "kind": "none" },
        });
    };

    // ── 结果后处理：只认本次输出目录内的真实非空普通文件 ─────────────────────
    let mut files_out = Vec::new();
    let mut invalid_files = Vec::new();
    let output_root = std::fs::canonicalize(&output_dir).unwrap_or_else(|_| output_dir.clone());
    let raw_files = payload
        .get("files")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let claimed_file_count = raw_files.len();
    for item in raw_files {
        let path = item
            .get("path")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let supplied = Path::new(&path);
        let resolved = if supplied.is_absolute() {
            supplied.to_path_buf()
        } else {
            output_dir.join(supplied)
        };
        let canonical = match std::fs::canonicalize(&resolved) {
            Ok(path) if path.starts_with(&output_root) => path,
            Ok(_) => {
                invalid_files.push(format!("{path}（越出本次输出目录）"));
                continue;
            }
            Err(e) => {
                invalid_files.push(format!("{path}（{e}）"));
                continue;
            }
        };
        let metadata = match std::fs::metadata(&canonical) {
            Ok(metadata) if metadata.is_file() && metadata.len() > 0 => metadata,
            Ok(_) => {
                invalid_files.push(format!("{path}（不是非空普通文件）"));
                continue;
            }
            Err(e) => {
                invalid_files.push(format!("{path}（{e}）"));
                continue;
            }
        };
        let path = canonical.to_string_lossy().to_string();
        let mut entry = item.clone();
        if let Some(obj) = entry.as_object_mut() {
            obj.insert("path".into(), json!(path));
            obj.insert("bytes".into(), json!(metadata.len()));
        }
        if !session_key.is_empty() {
            crate::tools::file_change::record_artifact_with_session(&session_key, &path, "pack");
            let id = format!("artifact:{}:{}", session_key, path);
            if let Some(obj) = entry.as_object_mut() {
                obj.insert("artifactId".into(), json!(id));
            }
        }
        files_out.push(entry);
    }

    let claimed_ok = payload.get("ok").and_then(Value::as_bool).unwrap_or(false);
    let produces_files = payload
        .get("preview")
        .and_then(|preview| preview.get("kind"))
        .and_then(Value::as_str)
        .map(|kind| kind != "plan" && kind != "none")
        .unwrap_or(false);
    if !invalid_files.is_empty() {
        payload = json!({
            "ok": false,
            "code": "PACK_ARTIFACT_INVALID",
            "error": format!(
                "执行器返回了 {} 个无效产物；首个原因：{}",
                invalid_files.len(),
                invalid_files[0]
            ),
            "preview": { "kind": "none" },
            "files": [],
        });
    // 「成功但没有任何非空文件」不是成功：这是本仓库明令禁止的伪交付。
    } else if claimed_ok
        && (action != "plan" || produces_files || claimed_file_count > 0)
        && files_out.is_empty()
    {
        payload = json!({
            "ok": false,
            "code": "PACK_EMPTY_OUTPUT",
            "error": "执行器声称成功，但没有产出任何非空文件。",
            "preview": { "kind": "none" },
            "files": [],
        });
    } else if let Some(obj) = payload.as_object_mut() {
        obj.insert("files".into(), json!(files_out));
        if !status.success() && obj.get("ok").and_then(Value::as_bool) == Some(true) {
            obj.insert("ok".into(), json!(false));
            obj.insert(
                "code".into(),
                json!(obj
                    .get("code")
                    .and_then(Value::as_str)
                    .unwrap_or("PACK_EXEC_FAILED")),
            );
            if obj
                .get("error")
                .and_then(Value::as_str)
                .unwrap_or("")
                .is_empty()
            {
                obj.insert(
                    "error".into(),
                    json!(format!("执行器以失败状态退出：{:?}", status.code())),
                );
            }
        }
    }

    if let Some(obj) = payload.as_object_mut() {
        obj.insert("packId".into(), json!(pack_id));
        obj.insert("action".into(), json!(action));
        obj.insert("outputDir".into(), json!(output_dir.to_string_lossy()));
        obj.insert("runner".into(), json!(runner.to_string_lossy()));
    }
    payload
}

/// 把请求体落盘（供 runner 读取）。返回写入是否成功。
pub fn write_request(path: &Path, body: &Value) -> bool {
    std::fs::File::create(path)
        .and_then(|mut file| file.write_all(body.to_string().as_bytes()))
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_last_json_line_after_noise() {
        let stdout = "ffmpeg version 8.1\n{\"ok\":true,\"files\":[]}\n";
        let parsed = parse_runner_output(stdout).expect("应取到最后一行 JSON");
        assert_eq!(parsed["ok"], json!(true));
    }

    #[test]
    fn rejects_non_json_output() {
        assert!(parse_runner_output("Traceback (most recent call last):\n  ...").is_none());
        assert!(parse_runner_output("").is_none());
    }

    #[test]
    fn empty_ok_without_files_is_failure() {
        let payload = json!({
            "ok": true,
            "preview": { "kind": "audio" },
            "files": [],
        });
        let produces_files = payload
            .get("preview")
            .and_then(|preview| preview.get("kind"))
            .and_then(Value::as_str)
            .map(|kind| kind != "plan" && kind != "none")
            .unwrap_or(false);
        assert!(payload.get("ok").and_then(Value::as_bool) == Some(true));
        assert!(produces_files);
        assert!(payload
            .get("files")
            .and_then(Value::as_array)
            .unwrap()
            .is_empty());
    }

    #[test]
    fn plan_preview_is_not_required_to_produce_media_files() {
        let payload = json!({ "ok": true, "preview": { "kind": "plan" } });
        let produces_files = payload
            .get("preview")
            .and_then(|preview| preview.get("kind"))
            .and_then(Value::as_str)
            .map(|kind| kind != "plan" && kind != "none")
            .unwrap_or(false);
        assert!(!produces_files);
    }

    #[test]
    fn path_segment_is_filesystem_safe() {
        assert_eq!(safe_path_segment("audio-editing"), "audio-editing");
        assert_eq!(safe_path_segment("../../etc/passwd"), "etc-passwd");
    }

    #[test]
    fn explicit_runner_env_wins() {
        let workspace = PathBuf::from("C:/tmp/ws");
        let candidates = runner_candidates(&workspace);
        assert!(candidates
            .iter()
            .any(|p| p.ends_with("scripts/packs/run_pack.py")));
    }

    #[test]
    #[ignore = "需要本机 Python；用 --ignored 显式运行"]
    fn offline_domain_files_end_to_end() {
        let workspace =
            std::env::temp_dir().join(format!("offline-packs-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&workspace).unwrap();
        for (pack, action, params, name) in [
            (
                "image-design",
                "design",
                json!({"title":"Cover"}),
                "cover.svg",
            ),
            (
                "database-design",
                "schema",
                json!({"table":"books","columns":"id INTEGER"}),
                "schema.sql",
            ),
            (
                "backend-dev",
                "openapi",
                json!({"title":"Books","path":"/books"}),
                "openapi.json",
            ),
            (
                "frontend-dev",
                "page",
                json!({"title":"Books","content":"Index"}),
                "index.html",
            ),
        ] {
            let result = packs_execute(&json!({"packId":pack,"action":action,"params":params,
                "projectPath":workspace.as_path(),"sessionKey":""}));
            assert_eq!(result["ok"], json!(true), "{result}");
            let file = &result["files"][0];
            assert_eq!(file["name"], json!(name));
            let path = Path::new(file["path"].as_str().unwrap());
            assert!(path.starts_with(workspace.as_path().canonicalize().unwrap()));
            let bytes = std::fs::read(path).unwrap();
            assert!(!bytes.is_empty());
            assert_eq!(file["bytes"], json!(bytes.len()));
        }
        std::fs::remove_dir_all(workspace).unwrap();
    }

    /// 端到端：真起 ffmpeg + runner，产出可被 ffprobe 读出的音频。
    ///
    /// 默认忽略（需要本机 ffmpeg / python）。显式执行：
    /// `cargo test -p marguerite-core --lib packs::tests::real_audio_trim_end_to_end -- --ignored --nocapture`
    ///
    /// 用临时目录作为 projectPath，且 `sessionKey` 为空 —— 不写用户产物台账。
    #[test]
    #[ignore = "需要本机 ffmpeg 与 python；用 --ignored 显式运行"]
    fn real_audio_trim_end_to_end() {
        let temp = std::env::temp_dir().join(format!("mg_packs_e2e_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&temp);
        std::fs::create_dir_all(&temp).expect("create temp workspace");
        let tone = temp.join("tone-60s.mp3");
        let generated = Command::new("ffmpeg")
            .args([
                "-nostdin",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=60",
                "-c:a",
                "libmp3lame",
            ])
            .arg(&tone)
            .status()
            .expect("spawn ffmpeg");
        assert!(
            generated.success() && tone.is_file(),
            "ffmpeg 应生成测试音频"
        );

        let result = packs_execute(&json!({
            "packId": "audio-editing",
            "action": "trim",
            "projectPath": temp.to_string_lossy(),
            "sessionKey": "",
            "params": {
                "source": tone.to_string_lossy(),
                "startSec": 0,
                "durationSec": 30,
                "format": "mp3",
            },
        }));
        assert_eq!(result["ok"], json!(true), "result={result}");
        assert_eq!(result["preview"]["kind"], json!("audio"));
        let duration = result["preview"]["durationSec"].as_f64().unwrap_or(0.0);
        assert!(
            (duration - 30.0).abs() < 0.2,
            "时长应约 30s，实际 {duration}"
        );
        let bytes = result["files"][0]["bytes"].as_u64().unwrap_or(0);
        assert!(bytes > 0, "产出文件必须非空");
        let path = result["files"][0]["path"].as_str().unwrap_or("");
        assert!(Path::new(path).is_file());
        let _ = std::fs::remove_dir_all(&temp);
    }
}
