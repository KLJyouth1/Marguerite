//! DetectorScope 文本检测适配器（`detectorscope`）：可解释的「AI 生成文本」判定。
//!
//! # 来源与许可结论（2026-11-02 采集）
//!
//! - 上游：<https://github.com/google-deepmind/detectorscope>（Google DeepMind × UPenn）
//! - 发行：PyPI `detectorscope` 0.0.1（`License-Expression: Apache-2.0`，
//!   wheel sha256 `bcdbe9375b89b5a28cebcafd1c1778cb2e6c54638a9d1bb47162d0771239b226`）
//! - **一行结论：代码 Apache-2.0、模型/素材 CC-BY-4.0，均可商用再分发；
//!   本适配器只经 pip 安装到独立 venv，不复制上游源码，故无同许可证传染。**
//!
//! # 为什么默认关闭
//!
//! 依赖链很重（`torch>=2.6` + `transformers>=4.57` + 2B 级 Gemma-2 权重），
//! 且模型权重要从 HuggingFace 拉取。因此：
//!
//! - Cargo feature `external-detectorscope` **默认不启用**，工具不进注册表；
//! - 运行环境装在独立 venv（默认 `%LOCALAPPDATA%\Marguerite\python\detectorscope`），
//!   **不写进本项目依赖**；
//! - 缺解释器 / 缺包 / 缺权重 / 超时 / 输出不结构化，全部返回稳定错误码，绝不静默降级。
//!
//! # 调用契约
//!
//! 输入 `text`（最多 `MAX_TEXT_CHARS` 字符）；输出严格四字段：
//! `{is_ai, confidence, reasons[], model_version}`。
//! `confidence` 是对**判定标签**的置信度（`is_ai=true` 时为 `p_ai`，否则 `1-p_ai`），
//! 不是「AI 概率」本身 —— 两者在阈值非 0.5 时会不同，这里刻意不混用。
//!
//! # 诚实边界
//!
//! - 上游自述是研究产物：对真人文本会误判，且必须**禁止**用于学术诚信、招聘等
//!   对个人不利的决策（见上游 README 的 Disclaimer）；
//! - 本适配器不做分块：超长文本明确报 `INVALID_PARAMS`，不截断、不静默丢内容；
//! - `reasons` 最多回传 `MAX_REASONS` 条，按上游返回顺序（贡献最大在前）。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Result;
use async_trait::async_trait;
use serde_json::{json, Value};

use crate::agent::tool_cycle::ToolResult;
use crate::mcp::registry::ToolExecutor;
use crate::proc::SilentCommand;

/// 工具名（与注册表 / 模型可见名一致）。
pub const TOOL_NAME: &str = "detectorscope";

/// 单次输入字符上限（避免超出 Gemma-2 的上下文；超限明确报错）。
const MAX_TEXT_CHARS: usize = 8000;
/// 默认超时：CPU 上首次加载 2B 权重可能很慢，给足 15 分钟。
const DEFAULT_TIMEOUT_SECONDS: u64 = 900;
/// 允许的最大超时。
const MAX_TIMEOUT_SECONDS: u64 = 3600;
/// 回传的 reasons 条数上限（上游可能返回上百条特征）。
const MAX_REASONS: usize = 12;
/// 桥脚本输出的唯一标记；日志/警告混进 stdout 时只认带标记的那一行。
const MARKER: &str = "__DETECTORSCOPE_JSON__";
/// 自定义解释器路径的环境变量。
const ENV_PYTHON: &str = "MARGUERITE_DETECTORSCOPE_PYTHON";

/// 一次检测请求（已解析、已校验）。
#[derive(Debug, Clone, PartialEq)]
pub struct DetectorRequest {
    pub text: String,
    pub model: String,
    pub revision: Option<String>,
    pub tau: Option<f64>,
    pub timeout_seconds: u64,
}

/// 检测结果：与用户要求的四字段契约一一对应。
#[derive(Debug, Clone, PartialEq)]
pub struct Detection {
    pub is_ai: bool,
    pub confidence: f64,
    pub reasons: Vec<String>,
    pub model_version: String,
}

/// 适配器错误：稳定错误码 + 可直接展示给用户的原因。
#[derive(Debug, Clone, PartialEq)]
pub struct DetectorError {
    pub code: String,
    pub message: String,
}

impl DetectorError {
    fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.to_string(),
            message: message.into(),
        }
    }
}

type Outcome<T> = std::result::Result<T, DetectorError>;

/// 检测后端（可注入：单测用假后端，生产用 Python 桥）。
pub trait DetectorBackend: Send + Sync {
    fn detect(&self, request: &DetectorRequest) -> Outcome<Detection>;
}

/// `detectorscope` 工具。
pub struct DetectorScopeTool {
    backend: Arc<dyn DetectorBackend>,
}

impl DetectorScopeTool {
    /// 生产构造：真跑独立 venv 里的 DetectorScope。
    pub fn with_system_backend() -> Self {
        Self {
            backend: Arc::new(SystemDetectorBackend::new()),
        }
    }

    /// 测试 / 替换构造：注入任意后端。
    pub fn with_backend(backend: Arc<dyn DetectorBackend>) -> Self {
        Self { backend }
    }
}

#[async_trait]
impl ToolExecutor for DetectorScopeTool {
    fn name(&self) -> &str {
        TOOL_NAME
    }

    fn description(&self) -> &str {
        "用 DetectorScope（Google DeepMind 开源、可解释）判断一段文本是否为 AI 生成，\
         并给出按贡献度排序的理由。返回 {is_ai, confidence, reasons[], model_version}，\
         其中 confidence 是对判定标签的置信度。text 必填（最多 8000 字符，超长不截断、直接报错）；\
         可选 model（默认 liamdugan/detector-scope）、revision、tau（0.00–0.95，越高越可解释）、\
         timeout_seconds（默认 900）。\
         未安装 / 缺权重 / 超时 / 输出不结构化会返回明确错误码（NOT_INSTALLED / \
         MODEL_UNAVAILABLE / TIMEOUT / BAD_OUTPUT），不会返回假结果。\
         注意：上游自述为研究产物，不得用于学术诚信、招聘等对个人不利的决策。"
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "text": {
                    "type": "string",
                    "description": "待判定文本（最多 8000 字符；超长请自行分段，工具不会静默截断）"
                },
                "model": {
                    "type": "string",
                    "description": "HuggingFace 模型仓库 id，默认 liamdugan/detector-scope"
                },
                "revision": {
                    "type": "string",
                    "description": "模型分支，如 base-sae / ft-sae / ft-model-sae；不填用默认分支"
                },
                "tau": {
                    "type": "number",
                    "description": "可解释性阈值 0.00–0.95（0.05 步进），默认 0.85；越高理由越少但越可靠"
                },
                "timeout_seconds": {
                    "type": "integer",
                    "description": "推理超时秒数，默认 900（上限 3600）"
                }
            },
            "required": ["text"]
        })
    }

    async fn execute(&self, args: &HashMap<String, String>) -> Result<ToolResult> {
        let request = match parse_request(args) {
            Ok(r) => r,
            Err(e) => {
                return Ok(ToolResult::Error {
                    message: e.message,
                    code: e.code,
                })
            }
        };

        match self.backend.detect(&request) {
            Ok(detection) => Ok(ToolResult::Success {
                data: json!({
                    "is_ai": detection.is_ai,
                    "confidence": detection.confidence,
                    "reasons": detection.reasons,
                    "model_version": detection.model_version,
                })
                .to_string(),
                metadata: HashMap::new(),
            }),
            Err(e) => Ok(ToolResult::Error {
                message: e.message,
                code: e.code,
            }),
        }
    }
}

// ───────────────────────────── 参数解析（纯函数） ─────────────────────────────

fn parse_request(args: &HashMap<String, String>) -> Outcome<DetectorRequest> {
    let text = args.get("text").cloned().unwrap_or_default();
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err(DetectorError::new(
            "INVALID_PARAMS",
            "detectorscope 需要非空的 text（待判定的文本）",
        ));
    }
    let chars = text.chars().count();
    if chars > MAX_TEXT_CHARS {
        return Err(DetectorError::new(
            "INVALID_PARAMS",
            format!(
                "text 过长（{chars} 字符），上限 {MAX_TEXT_CHARS}。\
                 请把文本分段后分别调用；本工具不做截断，以免给出基于残缺文本的判定。"
            ),
        ));
    }

    let model = arg_value(args, "model")
        .unwrap_or("liamdugan/detector-scope")
        .to_string();
    let revision = arg_value(args, "revision").map(str::to_string);
    let tau = match arg_value(args, "tau") {
        None => None,
        Some(raw) => match raw.parse::<f64>() {
            Ok(v) if (0.0..=0.95).contains(&v) && v.is_finite() => Some(v),
            _ => {
                return Err(DetectorError::new(
                    "INVALID_PARAMS",
                    format!("tau 必须在 0.00–0.95 之间，实际：{raw}"),
                ))
            }
        },
    };
    let timeout_seconds = match arg_value(args, "timeout_seconds") {
        None => DEFAULT_TIMEOUT_SECONDS,
        Some(raw) => match raw.parse::<u64>() {
            Ok(v) if v > 0 && v <= MAX_TIMEOUT_SECONDS => v,
            _ => {
                return Err(DetectorError::new(
                    "INVALID_PARAMS",
                    format!("timeout_seconds 必须是 1–{MAX_TIMEOUT_SECONDS} 的整数秒，实际：{raw}"),
                ))
            }
        },
    };

    Ok(DetectorRequest {
        text,
        model,
        revision,
        tau,
        timeout_seconds,
    })
}

fn arg_value<'a>(args: &'a HashMap<String, String>, key: &str) -> Option<&'a str> {
    args.get(key).map(|s| s.trim()).filter(|s| !s.is_empty())
}

// ───────────────────────────── 生产后端：Python 桥 ─────────────────────────────

/// 真跑独立 venv 的实现。
pub struct SystemDetectorBackend {
    explicit_python: Option<PathBuf>,
}

impl SystemDetectorBackend {
    pub fn new() -> Self {
        Self {
            explicit_python: None,
        }
    }

    /// 显式指定解释器（优先于环境变量 / 托管 venv / PATH）。
    pub fn with_python(python: PathBuf) -> Self {
        Self {
            explicit_python: Some(python),
        }
    }

    fn resolve_python(&self) -> Outcome<PathBuf> {
        let env_python = std::env::var_os(ENV_PYTHON)
            .map(PathBuf::from)
            .filter(|p| !p.as_os_str().is_empty());
        let path_dirs: Vec<PathBuf> = std::env::var_os("PATH")
            .map(|p| std::env::split_paths(&p).collect())
            .unwrap_or_default();
        pick_python(
            self.explicit_python.as_deref(),
            env_python.as_deref(),
            managed_python().as_deref(),
            &path_dirs,
        )
        .ok_or_else(|| DetectorError::new("NOT_INSTALLED", no_python_message()))
    }
}

impl Default for SystemDetectorBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl DetectorBackend for SystemDetectorBackend {
    fn detect(&self, request: &DetectorRequest) -> Outcome<Detection> {
        let python = self.resolve_python()?;

        // 唯一临时目录：文本与桥脚本都落在这里，RAII 守卫保证删除。
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let temp =
            std::env::temp_dir().join(format!("mq-detectorscope-{}-{}", std::process::id(), nanos));
        std::fs::create_dir_all(&temp)
            .map_err(|e| DetectorError::new("IO_ERROR", format!("创建临时目录失败：{e}")))?;
        let _guard = TempDirGuard(temp.clone());

        let text_path = temp.join("input.txt");
        std::fs::write(&text_path, request.text.as_bytes())
            .map_err(|e| DetectorError::new("IO_ERROR", format!("写入待判定文本失败：{e}")))?;
        let bridge_path = temp.join("bridge.py");
        std::fs::write(&bridge_path, BRIDGE_PY.as_bytes())
            .map_err(|e| DetectorError::new("IO_ERROR", format!("写入桥脚本失败：{e}")))?;

        let argv = bridge_args(
            &bridge_path,
            &text_path,
            request.model.as_str(),
            request.revision.as_deref(),
            request.tau,
        );
        let captured = run_captured(&python, &argv, Duration::from_secs(request.timeout_seconds))
            .map_err(|f| map_run_failure(f, request.timeout_seconds))?;
        classify_bridge_result(&captured, &python)
    }
}

/// 桥脚本：以文件传参（不经 shell），只回传一行带标记 JSON。
const BRIDGE_PY: &str = r##"# -*- coding: utf-8 -*-
"""DetectorScope bridge: isolated venv -> one marker-prefixed JSON line."""
import json
import os
import sys
import warnings

MARK = "__DETECTORSCOPE_JSON__"
MAX_REASONS = 12

try:
    sys.stdout.reconfigure(encoding="utf-8")
except Exception:
    pass


def emit(payload):
    print(MARK + json.dumps(payload, ensure_ascii=False), flush=True)


def fail(code, message, exit_code):
    emit({"error": {"code": code, "message": str(message)}})
    sys.exit(exit_code)


def parse_args(argv):
    options = {
        "text-file": None,
        "model": "liamdugan/detector-scope",
        "revision": "",
        "tau": "",
    }
    i = 0
    while i < len(argv):
        key = argv[i].lstrip("-")
        if key not in options or i + 1 >= len(argv):
            fail("INVALID_PARAMS", "bad argument: %s" % argv[i], 2)
        options[key] = argv[i + 1]
        i += 2
    return options


def classify_load_error(exc):
    text = str(exc).lower()
    network_tokens = (
        "connection", "timed out", "timeout", "max retries", "couldn't reach",
        "could not reach", "offline", "localentrynotfound", "repository not found",
        "huggingface.co", "no such file", "401", "403", "404",
    )
    if any(token in text for token in network_tokens):
        return "MODEL_UNAVAILABLE"
    return "INFERENCE_FAILED"


def main():
    warnings.filterwarnings("ignore")
    options = parse_args(sys.argv[1:])
    path = options["text-file"]
    if not path or not os.path.isfile(path):
        fail("INVALID_PARAMS", "text file not found: %s" % path, 2)
    with open(path, "r", encoding="utf-8") as handle:
        text = handle.read()

    try:
        import detectorscope
    except Exception as exc:
        fail("NOT_INSTALLED", "detectorscope import failed: %s" % exc, 3)

    try:
        from detectorscope import AuditableDetector
    except Exception as exc:
        fail("NOT_INSTALLED", "AuditableDetector unavailable: %s" % exc, 3)

    kwargs = {}
    if options["revision"]:
        kwargs["revision"] = options["revision"]
    if options["tau"]:
        try:
            kwargs["tau"] = float(options["tau"])
        except ValueError:
            fail("INVALID_PARAMS", "tau is not a number: %s" % options["tau"], 2)

    try:
        detector = AuditableDetector.from_pretrained(options["model"], **kwargs)
    except Exception as exc:
        fail(classify_load_error(exc), "load model failed: %s" % exc, 4)

    try:
        output = detector(text)
    except Exception as exc:
        fail("INFERENCE_FAILED", "inference failed: %s" % exc, 5)

    p_ai = getattr(output, "p_ai", None)
    if p_ai is None:
        fail("BAD_OUTPUT", "Detection has no p_ai field", 6)
    try:
        p_ai = float(p_ai)
    except (TypeError, ValueError):
        fail("BAD_OUTPUT", "p_ai is not a number: %r" % (p_ai,), 6)

    label = getattr(output, "label", None)
    is_ai = str(label).strip().lower() == "ai" if label is not None else p_ai >= 0.5
    confidence = p_ai if is_ai else 1.0 - p_ai

    reasons = []
    for feature in (getattr(output, "features", None) or []):
        description = getattr(feature, "description", None) or str(feature)
        importance = getattr(feature, "importance", None)
        if importance is None:
            reasons.append(str(description))
        else:
            try:
                reasons.append("%+.2f %s" % (float(importance), description))
            except (TypeError, ValueError):
                reasons.append(str(description))
        if len(reasons) >= MAX_REASONS:
            break

    version = getattr(detectorscope, "__version__", None)
    if not version:
        try:
            from importlib.metadata import version as package_version
            version = package_version("detectorscope")
        except Exception:
            version = "unknown"
    revision = "@" + options["revision"] if options["revision"] else ""
    model_version = "detectorscope/%s %s%s" % (version, options["model"], revision)

    emit({
        "is_ai": bool(is_ai),
        "confidence": round(float(confidence), 6),
        "reasons": reasons,
        "model_version": model_version,
    })


if __name__ == "__main__":
    main()
"##;

/// 桥脚本 argv：固定形状，文本只走文件路径，不拼进命令行。
fn bridge_args(
    bridge: &Path,
    text: &Path,
    model: &str,
    revision: Option<&str>,
    tau: Option<f64>,
) -> Vec<String> {
    let mut args = vec![
        bridge.to_string_lossy().into_owned(),
        "--text-file".to_string(),
        text.to_string_lossy().into_owned(),
        "--model".to_string(),
        model.to_string(),
    ];
    if let Some(rev) = revision.filter(|s| !s.trim().is_empty()) {
        args.push("--revision".to_string());
        args.push(rev.to_string());
    }
    if let Some(t) = tau {
        args.push("--tau".to_string());
        args.push(format!("{t:.2}"));
    }
    args
}

/// 子进程输出。
struct Captured {
    exit_code: i32,
    stdout: String,
    stderr: String,
}

/// 子进程失败原因（超时 / 启动失败 / 等待失败必须可区分）。
enum RunFailure {
    Timeout(String),
    Spawn(String),
    Wait(String),
}

fn run_captured(
    program: &Path,
    args: &[String],
    timeout: Duration,
) -> Result<Captured, RunFailure> {
    let mut cmd = Command::new(program);
    cmd.silent();
    cmd.args(args);
    // 抑制进度条 / 警告；保持 UTF-8 输出，避免 Windows 控制台代码页把中文变成乱码。
    cmd.env("HF_HUB_DISABLE_PROGRESS_BARS", "1")
        .env("TRANSFORMERS_VERBOSITY", "error")
        .env("TOKENIZERS_PARALLELISM", "false")
        .env("PYTHONIOENCODING", "utf-8")
        .env("PYTHONWARNINGS", "ignore");
    cmd.stdout(Stdio::piped());
    cmd.stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| {
        RunFailure::Spawn(format!("启动 Python 失败（{}）：{e}", program.display()))
    })?;

    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if started.elapsed() > timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(RunFailure::Timeout(format!(
                        "超过 {}s 未完成",
                        timeout.as_secs()
                    )));
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(e) => return Err(RunFailure::Wait(format!("等待子进程失败：{e}"))),
        }
    }

    let out = child
        .wait_with_output()
        .map_err(|e| RunFailure::Wait(format!("读取子进程输出失败：{e}")))?;
    Ok(Captured {
        exit_code: out.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    })
}

fn map_run_failure(failure: RunFailure, timeout_seconds: u64) -> DetectorError {
    match failure {
        RunFailure::Timeout(msg) => DetectorError::new(
            "TIMEOUT",
            format!(
                "DetectorScope 推理超时：{msg}（timeout_seconds={timeout_seconds}）。\
                 已终止子进程。首次运行需要在 HuggingFace 下载权重（数 GB），\
                 可先离线缓存模型，或把 timeout_seconds 调大后重试。"
            ),
        ),
        RunFailure::Spawn(msg) => DetectorError::new(
            "EXEC_ERROR",
            format!("{msg}。请确认解释器路径可执行，或重装独立 venv。"),
        ),
        RunFailure::Wait(msg) => DetectorError::new("EXEC_ERROR", msg),
    }
}

/// 从桥输出里取带标记的那一行并解析；错误码必须可分类。
fn classify_bridge_result(captured: &Captured, python: &Path) -> Outcome<Detection> {
    let line = captured
        .stdout
        .lines()
        .rev()
        .find(|l| l.trim_start().starts_with(MARKER));

    let Some(line) = line else {
        let detail = if captured.stderr.trim().is_empty() {
            tail(&captured.stdout, 800)
        } else {
            tail(&captured.stderr, 800)
        };
        return match captured.exit_code {
            2 => Err(DetectorError::new(
                "INVALID_PARAMS",
                format!("DetectorScope 桥拒绝了参数：{detail}"),
            )),
            3 => Err(DetectorError::new(
                "NOT_INSTALLED",
                format!("{detail}\n\n{}", not_installed_hint(python)),
            )),
            4 => Err(DetectorError::new(
                "MODEL_UNAVAILABLE",
                format!("{detail}\n\n{}", model_unavailable_hint()),
            )),
            code => Err(DetectorError::new(
                "INFERENCE_FAILED",
                format!(
                    "DetectorScope 未返回结构化结果（退出码 {code}）：{detail}\n\n\
                     可执行排查：用同一解释器运行 `python -c \"import detectorscope\"` 确认安装，\
                     并检查模型权重是否已缓存。"
                ),
            )),
        };
    };

    let raw = line.trim_start().trim_start_matches(MARKER).trim();
    let value: Value = serde_json::from_str(raw).map_err(|e| {
        DetectorError::new(
            "BAD_OUTPUT",
            format!(
                "DetectorScope 桥返回了非 JSON 内容（{e}）。原始输出（截断）：{}",
                tail(raw, 600)
            ),
        )
    })?;

    if let Some(error) = value.get("error") {
        let code = error
            .get("code")
            .and_then(Value::as_str)
            .unwrap_or("INFERENCE_FAILED");
        let message = error
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("DetectorScope 未提供失败原因");
        let mapped = match code {
            "NOT_INSTALLED" => "NOT_INSTALLED",
            "MODEL_UNAVAILABLE" => "MODEL_UNAVAILABLE",
            "INVALID_PARAMS" => "INVALID_PARAMS",
            "BAD_OUTPUT" => "BAD_OUTPUT",
            _ => "INFERENCE_FAILED",
        };
        let hint = match mapped {
            "NOT_INSTALLED" => format!("\n\n{}", not_installed_hint(python)),
            "MODEL_UNAVAILABLE" => format!("\n\n{}", model_unavailable_hint()),
            _ => String::new(),
        };
        return Err(DetectorError::new(mapped, format!("{message}{hint}")));
    }

    parse_detection_json(raw)
}

/// 严格解析四字段契约：类型 / 取值范围不对一律 `BAD_OUTPUT`，不做「尽量猜」。
fn parse_detection_json(raw: &str) -> Outcome<Detection> {
    let value: Value = serde_json::from_str(raw).map_err(|e| {
        DetectorError::new(
            "BAD_OUTPUT",
            format!("DetectorScope 输出不是合法 JSON（{e}）：{}", tail(raw, 600)),
        )
    })?;

    let is_ai = value
        .get("is_ai")
        .and_then(Value::as_bool)
        .ok_or_else(|| bad_field(raw, "is_ai", "布尔值"))?;

    let confidence = value
        .get("confidence")
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite() && (0.0..=1.0).contains(v))
        .ok_or_else(|| bad_field(raw, "confidence", "0.0–1.0 的数字"))?;

    let mut reasons = value
        .get("reasons")
        .and_then(Value::as_array)
        .ok_or_else(|| bad_field(raw, "reasons", "字符串数组"))?
        .iter()
        .map(|item| {
            item.as_str().map(str::to_string).ok_or_else(|| {
                DetectorError::new(
                    "BAD_OUTPUT",
                    format!(
                        "DetectorScope 输出的 reasons 含非字符串元素：{}",
                        tail(raw, 600)
                    ),
                )
            })
        })
        .collect::<Outcome<Vec<String>>>()?;
    // 合同上限：桥端已截断，这里再兜一次，保证无论谁实现后端都不会挤爆上下文。
    reasons.truncate(MAX_REASONS);

    let model_version = value
        .get("model_version")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| bad_field(raw, "model_version", "非空字符串"))?
        .to_string();

    Ok(Detection {
        is_ai,
        confidence,
        reasons,
        model_version,
    })
}

fn bad_field(raw: &str, field: &str, expected: &str) -> DetectorError {
    DetectorError::new(
        "BAD_OUTPUT",
        format!(
            "DetectorScope 输出缺少或写错了字段 `{field}`（期望{expected}）。原始输出（截断）：{}",
            tail(raw, 600)
        ),
    )
}

// ───────────────────────────── 解释器发现 ─────────────────────────────

/// 按优先级挑选解释器：显式 → 环境变量 → 托管 venv → PATH。
fn pick_python(
    explicit: Option<&Path>,
    env: Option<&Path>,
    managed: Option<&Path>,
    path_dirs: &[PathBuf],
) -> Option<PathBuf> {
    if let Some(p) = explicit.filter(|p| p.is_file()) {
        return Some(p.to_path_buf());
    }
    if let Some(p) = env.filter(|p| p.is_file()) {
        return Some(p.to_path_buf());
    }
    if let Some(p) = managed.filter(|p| p.is_file()) {
        return Some(p.to_path_buf());
    }
    for dir in path_dirs {
        for name in python_candidates().iter().copied() {
            let cand = dir.join(name);
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    None
}

/// 托管独立 venv 的解释器（与设置页「托管工具链目录」同一约定）。
fn managed_python() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(dirs::data_local_dir)?;
    let cand = if cfg!(windows) {
        base.join("Marguerite")
            .join("python")
            .join("detectorscope")
            .join("Scripts")
            .join("python.exe")
    } else {
        base.join("Marguerite")
            .join("python")
            .join("detectorscope")
            .join("bin")
            .join("python")
    };
    cand.is_file().then_some(cand)
}

fn python_candidates() -> &'static [&'static str] {
    if cfg!(windows) {
        &["python.exe", "python3.exe"]
    } else {
        &["python", "python3"]
    }
}

fn not_installed_hint(python: &Path) -> String {
    format!(
        "DetectorScope 未安装或解释器不可用（当前解释器：{}）。\n\
         安装到独立 venv（不会写入本项目依赖）：\n\
         ① python -m venv \"%LOCALAPPDATA%\\Marguerite\\python\\detectorscope\"\n\
         ② \"%LOCALAPPDATA%\\Marguerite\\python\\detectorscope\\Scripts\\pip\" install \
         -i https://pypi.tuna.tsinghua.edu.cn/simple detectorscope\n\
         ③ 或设置 MARGUERITE_DETECTORSCOPE_PYTHON 指向已装好 detectorscope 的 python.exe。\n\
         自检：python -c \"import detectorscope\"",
        python.display()
    )
}

fn model_unavailable_hint() -> String {
    "模型权重不可用：DetectorScope 需要从 HuggingFace 拉取 Gemma-2-2b 级权重（数 GB）。\n\
     修复方式：确认网络可达 huggingface.co（或已用官方 CLI 预先把 \
     liamdugan/detector-scope 缓存到 HF 缓存目录），再重试；\
     本适配器不会从非官方镜像或来源不明的脚本下载权重。"
        .to_string()
}

fn no_python_message() -> String {
    "找不到可用的 Python 解释器，DetectorScope 无法运行。\n\
     修复方式（任选其一）：\n\
     ① 按 description 的步骤把 detectorscope 装进独立 venv \
     （%LOCALAPPDATA%\\Marguerite\\python\\detectorscope）；\n\
     ② 用参数或环境变量 MARGUERITE_DETECTORSCOPE_PYTHON 指定解释器绝对路径；\n\
     ③ 确认 PATH 中有 python.exe。\n\
     注意：本项目依赖不被污染，DetectorScope 只安装在独立环境。"
        .to_string()
}

/// 取字符串尾部（错误信息通常在末尾，且整段可能极长）。
fn tail(text: &str, max_chars: usize) -> String {
    let n = text.chars().count();
    if n <= max_chars {
        return text.trim().to_string();
    }
    let skip = n - max_chars;
    format!("…{}", text.chars().skip(skip).collect::<String>().trim())
}

/// 临时目录守卫：无论成败都删除（含可能数 MB 的权重下载日志）。
struct TempDirGuard(PathBuf);

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// 假后端：记录请求，按预设返回结果或错误。
    struct FakeBackend {
        detection: Option<Detection>,
        error: Option<DetectorError>,
        calls: Mutex<Vec<DetectorRequest>>,
    }

    impl FakeBackend {
        fn ok(detection: Detection) -> Arc<Self> {
            Arc::new(Self {
                detection: Some(detection),
                error: None,
                calls: Mutex::new(Vec::new()),
            })
        }

        fn err(code: &str, message: &str) -> Arc<Self> {
            Arc::new(Self {
                detection: None,
                error: Some(DetectorError::new(code, message)),
                calls: Mutex::new(Vec::new()),
            })
        }

        fn call_count(&self) -> usize {
            self.calls.lock().unwrap().len()
        }
    }

    impl DetectorBackend for FakeBackend {
        fn detect(&self, request: &DetectorRequest) -> Outcome<Detection> {
            self.calls.lock().unwrap().push(request.clone());
            if let Some(e) = &self.error {
                return Err(e.clone());
            }
            Ok(self.detection.clone().expect("测试夹具必须二选一"))
        }
    }

    fn args_of(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    fn sample_detection() -> Detection {
        Detection {
            is_ai: true,
            confidence: 0.88,
            reasons: vec![
                "+0.23 the word about used as a preposition".to_string(),
                "+0.14 repeated phrases or sequences".to_string(),
            ],
            model_version: "detectorscope/0.0.1 liamdugan/detector-scope".to_string(),
        }
    }

    fn captured(exit_code: i32, stdout: &str, stderr: &str) -> Captured {
        Captured {
            exit_code,
            stdout: stdout.to_string(),
            stderr: stderr.to_string(),
        }
    }

    #[tokio::test]
    async fn execute_returns_exact_four_field_contract() {
        let backend = FakeBackend::ok(sample_detection());
        let tool = DetectorScopeTool::with_backend(backend.clone());
        let result = tool
            .execute(&args_of(&[(
                "text",
                "Like I said, this is about accuracy.",
            )]))
            .await
            .expect("execute 不应 panic");

        let ToolResult::Success { data, .. } = result else {
            panic!("成功路径必须返回 Success：{result:?}");
        };
        let value: Value = serde_json::from_str(&data).expect("返回体必须是 JSON");
        let mut keys: Vec<&str> = value
            .as_object()
            .expect("返回体必须是对象")
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            vec!["confidence", "is_ai", "model_version", "reasons"],
            "契约字段不得增删：{data}"
        );
        assert_eq!(value["is_ai"], json!(true));
        assert_eq!(value["confidence"], json!(0.88));
        assert_eq!(value["reasons"][0], json!(sample_detection().reasons[0]));
        assert_eq!(backend.call_count(), 1, "真后端应被调用一次");

        let seen = backend.calls.lock().unwrap()[0].clone();
        assert_eq!(seen.model, "liamdugan/detector-scope");
        assert_eq!(seen.timeout_seconds, DEFAULT_TIMEOUT_SECONDS);
    }

    #[tokio::test]
    async fn empty_text_is_rejected_without_calling_backend() {
        let backend = FakeBackend::ok(sample_detection());
        let tool = DetectorScopeTool::with_backend(backend.clone());
        let result = tool
            .execute(&args_of(&[("text", "   \n\t ")]))
            .await
            .unwrap();
        match result {
            ToolResult::Error { code, message } => {
                assert_eq!(code, "INVALID_PARAMS");
                assert!(message.contains("非空"), "{message}");
            }
            other => panic!("空文本必须报错：{other:?}"),
        }
        assert_eq!(backend.call_count(), 0, "参数不合法时不得启动推理");
    }

    #[tokio::test]
    async fn oversized_text_is_rejected_instead_of_truncated() {
        let backend = FakeBackend::ok(sample_detection());
        let tool = DetectorScopeTool::with_backend(backend.clone());
        let long = "a".repeat(MAX_TEXT_CHARS + 1);
        let result = tool
            .execute(&args_of(&[("text", long.as_str())]))
            .await
            .unwrap();
        match result {
            ToolResult::Error { code, message } => {
                assert_eq!(code, "INVALID_PARAMS");
                assert!(message.contains("不做截断"), "必须说明不截断：{message}");
            }
            other => panic!("超长文本必须报错：{other:?}"),
        }
        assert_eq!(backend.call_count(), 0);
    }

    #[tokio::test]
    async fn backend_failures_keep_their_codes() {
        for (code, needle) in [
            ("NOT_INSTALLED", "detectorscope"),
            ("TIMEOUT", "超时"),
            ("MODEL_UNAVAILABLE", "权重"),
            ("BAD_OUTPUT", "结构"),
        ] {
            let tool = DetectorScopeTool::with_backend(FakeBackend::err(code, needle));
            let result = tool.execute(&args_of(&[("text", "hello")])).await.unwrap();
            match result {
                ToolResult::Error { code: got, message } => {
                    assert_eq!(got, code, "错误码必须原样透出");
                    assert!(message.contains(needle), "{code} 文案缺关键字：{message}");
                }
                other => panic!("{code} 必须返回 Error：{other:?}"),
            }
        }
    }

    #[tokio::test]
    async fn invalid_tau_and_timeout_are_rejected_before_running() {
        let backend = FakeBackend::ok(sample_detection());
        let tool = DetectorScopeTool::with_backend(backend.clone());
        for bad in [
            ("tau", "1.20"),
            ("tau", "abc"),
            ("timeout_seconds", "0"),
            ("timeout_seconds", "99999"),
        ] {
            let result = tool
                .execute(&args_of(&[("text", "hello"), bad]))
                .await
                .unwrap();
            match result {
                ToolResult::Error { code, message } => {
                    assert_eq!(code, "INVALID_PARAMS", "{bad:?} 必须被拒");
                    assert!(message.contains(bad.0), "文案应指出参数名：{message}");
                }
                other => panic!("{bad:?} 必须报错：{other:?}"),
            }
        }
        assert_eq!(backend.call_count(), 0);
    }

    #[test]
    fn parse_detection_rejects_unstructured_output() {
        let cases = [
            "not json at all",
            "{\"is_ai\": true}",
            "{\"is_ai\": \"yes\", \"confidence\": 0.5, \"reasons\": [], \"model_version\": \"x\"}",
            "{\"is_ai\": true, \"confidence\": 1.5, \"reasons\": [], \"model_version\": \"x\"}",
            "{\"is_ai\": true, \"confidence\": 0.5, \"reasons\": [1], \"model_version\": \"x\"}",
            "{\"is_ai\": true, \"confidence\": 0.5, \"reasons\": [], \"model_version\": \"  \"}",
        ];
        for raw in cases {
            let err = parse_detection_json(raw).expect_err("必须拒绝");
            assert_eq!(err.code, "BAD_OUTPUT", "输入 {raw}");
            assert!(!err.message.is_empty(), "错误必须有可读原因");
        }
    }

    #[test]
    fn parse_detection_accepts_integer_confidence_and_empty_reasons() {
        let raw = r#"{"is_ai": false, "confidence": 1, "reasons": [], "model_version": "detectorscope/0.0.1"}"#;
        let d = parse_detection_json(raw).expect("整数 1 也是合法置信度");
        assert!(!d.is_ai);
        assert_eq!(d.confidence, 1.0);
        assert!(d.reasons.is_empty(), "空 reasons 不应被当成错误");
    }

    #[test]
    fn parse_detection_caps_reasons_at_contract_limit() {
        let items: Vec<String> = (0..20).map(|i| format!("\"r{i}\"")).collect();
        let raw = format!(
            "{{\"is_ai\": true, \"confidence\": 0.5, \"reasons\": [{}], \"model_version\": \"m\"}}",
            items.join(",")
        );
        let d = parse_detection_json(&raw).expect("合法结构");
        assert_eq!(d.reasons.len(), MAX_REASONS, "reasons 必须截到合同上限");
        assert_eq!(d.reasons[0], "r0");
    }

    #[test]
    fn run_failure_maps_timeout_and_exec_errors() {
        let err = map_run_failure(RunFailure::Timeout("超过 900s 未完成".to_string()), 900);
        assert_eq!(err.code, "TIMEOUT");
        assert!(
            err.message.contains("timeout_seconds=900"),
            "{}",
            err.message
        );

        let err = map_run_failure(RunFailure::Spawn("spawn failed".to_string()), 900);
        assert_eq!(err.code, "EXEC_ERROR");

        let err = map_run_failure(RunFailure::Wait("wait failed".to_string()), 900);
        assert_eq!(err.code, "EXEC_ERROR");
    }

    #[test]
    fn bridge_result_maps_exit_codes_and_error_json() {
        let python = Path::new("C:/venv/python.exe");
        let marker = |body: &str| format!("{MARKER}{body}");

        let ok = captured(
            0,
            &marker(
                r#"{"is_ai": true, "confidence": 0.9, "reasons": ["r"], "model_version": "m"}"#,
            ),
            "",
        );
        assert_eq!(classify_bridge_result(&ok, python).unwrap().confidence, 0.9);

        let not_installed = captured(
            3,
            &marker(r#"{"error":{"code":"NOT_INSTALLED","message":"import failed"}}"#),
            "",
        );
        let err = classify_bridge_result(&not_installed, python).unwrap_err();
        assert_eq!(err.code, "NOT_INSTALLED");
        assert!(
            err.message.contains("独立 venv"),
            "应给安装指引：{}",
            err.message
        );

        let missing_model = captured(
            4,
            &marker(r#"{"error":{"code":"MODEL_UNAVAILABLE","message":"download failed"}}"#),
            "",
        );
        let err = classify_bridge_result(&missing_model, python).unwrap_err();
        assert_eq!(err.code, "MODEL_UNAVAILABLE");
        assert!(err.message.contains("HuggingFace"), "{}", err.message);

        let unknown = captured(
            5,
            &marker(r#"{"error":{"code":"WEIRD","message":"boom"}}"#),
            "",
        );
        assert_eq!(
            classify_bridge_result(&unknown, python).unwrap_err().code,
            "INFERENCE_FAILED",
            "未知错误码必须归入 INFERENCE_FAILED"
        );

        let no_marker = captured(1, "Traceback: boom", "");
        let err = classify_bridge_result(&no_marker, python).unwrap_err();
        assert_eq!(err.code, "INFERENCE_FAILED");
        assert!(err.message.contains("Traceback"), "{}", err.message);

        let garbage_marker = captured(0, &marker("not-json"), "");
        assert_eq!(
            classify_bridge_result(&garbage_marker, python)
                .unwrap_err()
                .code,
            "BAD_OUTPUT"
        );
    }

    #[test]
    fn pick_python_prefers_explicit_then_env_then_managed_then_path() {
        let root = std::env::temp_dir().join(format!(
            "mq-detectorscope-pick-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&root).unwrap();
        let explicit = root.join("explicit.exe");
        let env = root.join("env.exe");
        let managed = root.join("managed.exe");
        let path_dir = root.join("path");
        std::fs::create_dir_all(&path_dir).unwrap();
        for p in [&explicit, &env, &managed] {
            std::fs::write(p, b"x").unwrap();
        }
        for name in python_candidates().iter().copied() {
            std::fs::write(path_dir.join(name), b"x").unwrap();
        }

        assert_eq!(
            pick_python(
                Some(&explicit),
                Some(&env),
                Some(&managed),
                std::slice::from_ref(&path_dir)
            ),
            Some(explicit)
        );
        assert_eq!(
            pick_python(
                None,
                Some(&env),
                Some(&managed),
                std::slice::from_ref(&path_dir)
            ),
            Some(env)
        );
        assert_eq!(
            pick_python(None, None, Some(&managed), std::slice::from_ref(&path_dir)),
            Some(managed)
        );
        assert_eq!(
            pick_python(None, None, None, std::slice::from_ref(&path_dir)),
            Some(path_dir.join(python_candidates()[0]))
        );
        assert_eq!(pick_python(None, None, None, &[root.join("absent")]), None);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn missing_python_message_has_install_commands() {
        let msg = no_python_message();
        assert!(msg.contains("detectorscope"), "{msg}");
        assert!(msg.contains("MARGUERITE_DETECTORSCOPE_PYTHON"), "{msg}");
        assert!(msg.contains("独立"), "必须说明不污染项目依赖：{msg}");
    }

    #[test]
    fn bridge_argv_never_embeds_text() {
        let text = Path::new(r"C:\tmp\input.txt");
        let argv = bridge_args(
            Path::new(r"C:\tmp\bridge.py"),
            text,
            "liamdugan/detector-scope",
            Some("ft-sae"),
            Some(0.85),
        );
        assert_eq!(argv[1], "--text-file");
        assert_eq!(argv[2], text.to_string_lossy());
        assert!(argv
            .windows(2)
            .any(|w| w[0] == "--revision" && w[1] == "ft-sae"));
        assert!(argv.windows(2).any(|w| w[0] == "--tau" && w[1] == "0.85"));
        assert!(
            !argv.iter().any(|a| a.contains("Like I said")),
            "文本内容不得进入 argv（避免命令行注入与长度限制）"
        );
    }

    #[test]
    fn bridge_script_declares_marker_and_contract() {
        assert!(BRIDGE_PY.contains(MARKER));
        assert!(BRIDGE_PY.contains("AuditableDetector"));
        assert!(BRIDGE_PY.contains("\"is_ai\""));
        assert!(BRIDGE_PY.contains("\"confidence\""));
        assert!(BRIDGE_PY.contains("\"reasons\""));
        assert!(BRIDGE_PY.contains("\"model_version\""));
    }

    /// 端到端：真跑 DetectorScope（默认忽略，需要 venv + 已缓存权重）。
    ///
    /// `cargo test --lib -- --ignored detectorscope::tests::real_detectorscope_end_to_end`
    #[tokio::test]
    #[ignore = "需要独立 venv + 已缓存模型权重；用 --ignored 显式运行"]
    async fn real_detectorscope_end_to_end() {
        let tool = DetectorScopeTool::with_system_backend();
        let result = tool
            .execute(&args_of(&[(
                "text",
                "Like I said, this is about accuracy, about speed, and about cost.",
            )]))
            .await
            .expect("execute 不应 panic");
        match result {
            ToolResult::Success { data, .. } => {
                let value: Value = serde_json::from_str(&data).expect("必须是 JSON");
                assert!(value["is_ai"].is_boolean(), "{data}");
                assert!(
                    value["confidence"].as_f64().unwrap_or(-1.0) >= 0.0,
                    "{data}"
                );
                assert!(
                    value["model_version"].as_str().unwrap_or("").len() > 3,
                    "{data}"
                );
                println!("real detectorscope output: {data}");
            }
            ToolResult::Error { code, message } => {
                panic!("真实 DetectorScope 运行失败（{code}）：{message}")
            }
            other => panic!("非预期结果：{other:?}"),
        }
    }
}
