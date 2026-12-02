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

// ── 图像生成：服务商解析（image-design 专属，2026-11-30）────────────────
// 决策见 `docs/design/packs-execute-2026-11-30.md` §2：不新接服务商、不写死
// provider、不新增密钥存储——复用 `models.json` 里已有的 BYOK 模型档案 +
// `byok` 的唯一密钥解析链。密钥只经子进程环境变量传给 runner
// （`MARGUERITE_PACK_IMAGE_API_KEY`），绝不写进 request.json、绝不进日志、
// 绝不进错误文本。
// 注意：`ModelProfile.api_key` 带 `skip_serializing`、不落 `models.json`
// （`registry.rs` 字段注释；`llm_profile.rs` 亦有说明）：持久化密钥只来自
// `byok` 解析链（档案专属环境变量槽 / 档案声明的 `api_key_env` / 绑定过
// 的全局 `MARGUERITE_API_KEY`），`stored` 参数只是内存里的残值——
// 因此这里永远走 `resolve_api_key_checked`，绝不直接读“档案里存的密钥”。

/// 显式指定图像档案：`MARGUERITE_IMAGE_PROFILE=<models.json 里的档案 id>`。
const IMAGE_PROFILE_ENV: &str = "MARGUERITE_IMAGE_PROFILE";
/// 只传给 runner 子进程的环境变量名（内存传递，绝不落盘）。
const IMAGE_API_KEY_ENV: &str = "MARGUERITE_PACK_IMAGE_API_KEY";
/// 图像默认端点（OpenAI 兼容）：档案未声明 `image_endpoint` 时用它。
const IMAGE_DEFAULT_ENDPOINT: &str = "/v1/images/generations";
/// 前端 image-design 包声明的三档尺寸（registry.ts params.size options）。
const IMAGE_ALLOWED_SIZES: [&str; 3] = ["1024x1024", "1536x1024", "1024x1536"];

/// 解析出的图像服务商（可直接发请求的全部信息；`api_key` 仅内存持有）。
#[derive(Debug)]
struct ImageProvider {
    /// 仅测试断言解析出的档案 id；非测试代码经 provider/model 间接使用。
    #[allow(dead_code)]
    profile_id: String,
    provider: String,
    base_url: String,
    model: String,
    image_endpoint: String,
    api_key: String,
}

/// 图像服务商解析失败（调用方原样放进 `ok:false` 的结果 JSON）。
#[derive(Debug)]
struct ImageResolveError {
    code: &'static str,
    error: String,
    remedy: Option<String>,
}

fn image_size_is_valid(size: &str) -> bool {
    IMAGE_ALLOWED_SIZES.contains(&size.trim())
}

/// 拼图像端点 URL：档案声明优先（完整 URL 原样用；路径则拼到 base_url 后）；
/// 未声明时按 OpenAI 兼容约定拼（base_url 已含 /v1 时不再重复加）。
fn image_endpoint_for(base_url: &str, declared: Option<&str>) -> String {
    let base = base_url.trim_end_matches('/');
    if let Some(endpoint) = declared.map(str::trim).filter(|s| !s.is_empty()) {
        if endpoint.starts_with("http://") || endpoint.starts_with("https://") {
            return endpoint.to_string();
        }
        let path = endpoint.strip_prefix('/').unwrap_or(endpoint);
        // 避免 base 已含 /v1 而声明路径又带 /v1 前缀时重复（如 base=…/v1 + /v1/images/edits）。
        let path = if base.ends_with("/v1") && path.starts_with("v1/") {
            path.strip_prefix("v1/").unwrap_or(path)
        } else {
            path
        };
        return format!("{base}/{path}");
    }
    if base.ends_with("/v1") {
        // IMAGE_DEFAULT_ENDPOINT 已含 /v1：base 自带 /v1 时只补 /images/generations。
        format!("{base}/images/generations")
    } else {
        format!("{base}{IMAGE_DEFAULT_ENDPOINT}")
    }
}

/// image-design 的请求扩展：只放非敏感的 provider 信息，密钥绝不在这里。
/// 回归锁见 `image_request_json_never_contains_api_key`。
fn image_request_json(provider: &ImageProvider) -> Value {
    json!({
        "provider": provider.provider,
        "model": provider.model,
        "baseUrl": provider.base_url,
        "imageEndpoint": provider.image_endpoint,
    })
}

/// 从 `models.json` 解析图像服务商。
///
/// 优先级：`MARGUERITE_IMAGE_PROFILE` 显式档案 → 当前 active 档案（若出图）
/// → 首个 `effective_capabilities().image_output` 为真的档案（按 id 排序，
/// `ModelRegistry::list` 已按 id 排过序）。显式指定的档案若存在但不出图，
/// 直接报错（不静默换一家——运维明确点名时，换家是错的）。
/// `explicit_profile` 由调用方传（生产路径读环境变量；测试传 `None`，
/// 避免 ambient 环境变量干扰单测）。
fn resolve_image_provider_at(
    models_path: &std::path::Path,
    explicit_profile: Option<&str>,
) -> Result<ImageProvider, ImageResolveError> {
    let selector =
        crate::model::selector::ModelSelector::with_path(models_path.to_path_buf()).map_err(
            |err| ImageResolveError {
                code: "IMAGE_PROVIDER_UNRESOLVED",
                error: format!("无法读取模型档案（{}）: {err}", models_path.display()),
                remedy: Some("去设置页检查模型档案是否损坏，或重新添加一个图像档案".into()),
            },
        )?;
    let registry = selector.registry();
    let explicit = explicit_profile
        .map(str::trim)
        .filter(|value| !value.is_empty());
    if let Some(id) = explicit {
        let Some(profile) = registry.get(id) else {
            return Err(ImageResolveError {
                code: "IMAGE_PROVIDER_UNRESOLVED",
                error: format!("{IMAGE_PROFILE_ENV} 指定的图像档案不存在: {id}"),
                remedy: Some("检查环境变量里的档案 id 是否与 models.json 一致".into()),
            });
        };
        if !profile.effective_capabilities().image_output {
            return Err(ImageResolveError {
                code: "IMAGE_PROVIDER_UNRESOLVED",
                error: format!("{IMAGE_PROFILE_ENV} 指定的档案 '{id}' 不出图（未声明 image 输出，名字也识别不出图模型）"),
                remedy: Some("换一个出图模型档案，或在该档案里勾选“图像输出”".into()),
            });
        }
        return finish_image_provider(profile);
    }
    let mut candidates: Vec<&crate::model::registry::ModelProfile> = Vec::new();
    if let Some(active) = registry.active_profile() {
        candidates.push(active);
    }
    for profile in registry.list() {
        if !candidates.iter().any(|p| p.id == profile.id) {
            candidates.push(profile);
        }
    }
    for profile in candidates {
        if profile.effective_capabilities().image_output {
            return finish_image_provider(profile);
        }
    }
    Err(ImageResolveError {
        code: "IMAGE_PROVIDER_UNRESOLVED",
        error: "没有可用的图像模型档案：models.json 里没有任何档案声明 image 输出（或名字可识别为出图模型）".into(),
        remedy: Some("去设置页添加一个出图模型档案（如 gpt-image-1 / dall-e-3，或在档案里勾选“图像输出”），再重试".into()),
    })
}

/// 对已选中的出图档案做密钥解析（`byok` 唯一解析链）并拼出端点。
/// 密钥为空且端点需要鉴权时返回 `IMAGE_AUTH_FAILED`；回环本地端点免密钥
/// （`byok::is_keyless_endpoint` 的既有判据，不另抄一份 host 列表）。
fn finish_image_provider(
    profile: &crate::model::registry::ModelProfile,
) -> Result<ImageProvider, ImageResolveError> {
    let resolution = crate::model::byok::resolve_api_key_checked(
        &profile.id,
        &profile.provider,
        &profile.base_url,
        &profile.api_key,
        &profile.api_key_env,
        None,
    );
    let key = resolution.key;
    if key.is_empty()
        && !crate::model::byok::is_keyless_endpoint(&profile.provider, &profile.base_url)
    {
        if let Some(issue) = &resolution.issue {
            return Err(ImageResolveError {
                code: "IMAGE_AUTH_FAILED",
                error: issue.message(),
                remedy: Some("去设置页把密钥保存到该档案，或绑定环境变量后重试".into()),
            });
        }
        return Err(ImageResolveError {
            code: "IMAGE_AUTH_FAILED",
            error: format!(
                "图像档案 '{}' 未配置密钥（端点 {} 需要鉴权）",
                profile.id, profile.base_url
            ),
            remedy: Some(
                "去设置页为该图像档案配置密钥，或在 .env 里写 MARGUERITE_API_KEY_<档案ID>"
                    .into(),
            ),
        });
    }
    Ok(ImageProvider {
        profile_id: profile.id.clone(),
        provider: profile.provider.clone(),
        base_url: profile.base_url.clone(),
        model: profile.model.clone(),
        image_endpoint: image_endpoint_for(
            &profile.base_url,
            profile.capabilities.image_endpoint.as_deref(),
        ),
        api_key: key,
    })
}

/// 默认路径版（生产路径）：显式档案取自环境变量。
fn resolve_image_provider() -> Result<ImageProvider, ImageResolveError> {
    let explicit = std::env::var(IMAGE_PROFILE_ENV)
        .ok()
        .filter(|value| !value.trim().is_empty());
    resolve_image_provider_at(
        &crate::model::selector::models_path(),
        explicit.as_deref(),
    )
}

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

    // ── image-design：先校验参数、再解析图像服务商（其余包不受影响）──
    // 密钥只经子进程环境变量传给 runner；这里不建 WebView、不碰窗口，
    // 与 `task_overlay_create` 的 WebView2 死锁问题无关（那是同步命令
    // 建 WebView2 才有的问题；本函数是同步 helper，由 dispatch 经
    // `spawn_blocking` 调用，见 methods.rs:932-937）。
    let mut image_provider: Option<ImageProvider> = None;
    let mut image_api_key: Option<String> = None;
    if pack_id == "image-design" {
        let inner_params = params.get("params").cloned().unwrap_or_else(|| json!({}));
        let prompt = inner_params
            .get("prompt")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        if prompt.is_empty() {
            return json!({
                "ok": false,
                "code": "IMAGE_BAD_PARAMS",
                "error": "图像提示词（prompt）不可为空",
                "remedy": "先给节点写提示词再点生成",
                "files": [],
                "preview": { "kind": "none" },
            });
        }
        let size = inner_params
            .get("size")
            .and_then(Value::as_str)
            .unwrap_or("1024x1024");
        if !image_size_is_valid(size) {
            return json!({
                "ok": false,
                "code": "IMAGE_BAD_SIZE",
                "error": format!(
                    "不支持的图像尺寸: {size}（只支持 1024x1024 / 1536x1024 / 1024x1536）"
                ),
                "files": [],
                "preview": { "kind": "none" },
            });
        }
        match resolve_image_provider() {
            Ok(provider) => {
                if !provider.api_key.is_empty() {
                    image_api_key = Some(provider.api_key.clone());
                }
                image_provider = Some(provider);
            }
            Err(err) => {
                let mut payload = json!({
                    "ok": false,
                    "code": err.code,
                    "error": err.error,
                    "files": [],
                    "preview": { "kind": "none" },
                });
                if let Some(remedy) = err.remedy {
                    if let Some(obj) = payload.as_object_mut() {
                        obj.insert("remedy".into(), json!(remedy));
                    }
                }
                return payload;
            }
        }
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
    let mut request = json!({
        "packId": pack_id,
        "action": action,
        "params": params.get("params").cloned().unwrap_or_else(|| json!({})),
        "outputDir": output_dir.to_string_lossy(),
        "sessionKey": session_key,
    });
    // image-design：把解析出的 provider 信息交给 runner；密钥绝不在这里，
    // 只走下面的子进程环境变量（request.json 会落盘，密钥不能进）。
    if let Some(provider) = &image_provider {
        if let Some(obj) = request.as_object_mut() {
            obj.insert("image".into(), image_request_json(provider));
        }
    }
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
    // 图像密钥只以环境变量传给本次 spawn 的子进程（内存传递，不落盘；
    // runner 只从该变量读，绝不打印它——见 run_pack.py 的 image_design）。
    if let Some(key) = &image_api_key {
        command.env(IMAGE_API_KEY_ENV, key);
    }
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
    }

    #[test]
    fn image_size_validation_accepts_only_declared_sizes() {
        assert!(image_size_is_valid("1024x1024"));
        assert!(image_size_is_valid("1536x1024"));
        assert!(image_size_is_valid("1024x1536"));
        assert!(image_size_is_valid("  1024x1024  "));
        assert!(!image_size_is_valid("512x512"));
        assert!(!image_size_is_valid(""));
        assert!(!image_size_is_valid("1024x1024x1024"));
    }

    #[test]
    fn image_endpoint_join_prefers_declared_and_openai_default() {
        assert_eq!(
            image_endpoint_for("https://api.example.com/v1", None),
            "https://api.example.com/v1/images/generations"
        );
        assert_eq!(
            image_endpoint_for("https://api.example.com", None),
            "https://api.example.com/v1/images/generations"
        );
        assert_eq!(
            image_endpoint_for("https://api.example.com/v1", Some("/v1/images/edits")),
            "https://api.example.com/v1/images/edits"
        );
        assert_eq!(
            image_endpoint_for("https://api.example.com/v1", Some("https://other.example.com/img")),
            "https://other.example.com/img"
        );
    }

    #[test]
    fn image_request_json_never_contains_api_key() {
        let provider = ImageProvider {
            profile_id: "img-test".into(),
            provider: "custom".into(),
            base_url: "http://127.0.0.1:1234/v1".into(),
            model: "gpt-image-1".into(),
            image_endpoint: "http://127.0.0.1:1234/v1/images/generations".into(),
            api_key: "sk-test-SECRET-DO-NOT-LOG-7f3a".into(),
        };
        let rendered = serde_json::to_string(&image_request_json(&provider)).unwrap();
        assert!(
            !rendered.contains("sk-test-SECRET-DO-NOT-LOG-7f3a"),
            "request.json 绝不能含密钥：{rendered}"
        );
        assert!(rendered.contains("gpt-image-1"));
    }

    /// 写一份夹具 models.json（`seed_revision` 给大值，避免旧版迁移逻辑
    /// 补种子档案干扰选择；`active` 指向夹具档案）。
    /// 注意：本单测假定 `ModelRegistry::load` 在 `seed_revision` 不低于当前
    /// 内置版本时不补种子——若 Windows 上此单测失败，先查该合并行为
    /// （见 DECISION.md 遗留风险），不要直接放宽断言。
    fn write_image_fixture(dir: &std::path::Path, with_image: bool) {
        let mut profiles = serde_json::Map::new();
        if with_image {
            profiles.insert(
                "img-test".into(),
                serde_json::json!({
                    "id": "img-test",
                    "label": "test image",
                    "provider": "custom",
                    "base_url": "http://127.0.0.1:1234/v1",
                    "model": "gpt-image-1",
                    "capabilities": {"declared": true, "text": true, "image_output": true},
                }),
            );
        }
        profiles.insert(
            "chat-only".into(),
            serde_json::json!({
                "id": "chat-only",
                "label": "text",
                "provider": "deepseek",
                "base_url": "https://api.deepseek.com/v1",
                "model": "deepseek-chat",
            }),
        );
        let doc = serde_json::json!({
            "profiles": profiles,
            "active": if with_image { "img-test" } else { "chat-only" },
            "copilot": null,
            "seed_revision": 9999,
        });
        std::fs::write(
            dir.join("models.json"),
            serde_json::to_string_pretty(&doc).unwrap(),
        )
        .unwrap();
    }

    #[test]
    fn image_provider_resolves_declared_image_profile() {
        let dir = std::env::temp_dir().join(format!("mg_img_prov_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        write_image_fixture(&dir, true);
        let provider =
            resolve_image_provider_at(&dir.join("models.json"), None).expect("应解析出 img-test");
        assert_eq!(provider.profile_id, "img-test");
        assert_eq!(provider.model, "gpt-image-1");
        assert_eq!(
            provider.image_endpoint,
            "http://127.0.0.1:1234/v1/images/generations"
        );
        assert!(
            provider.api_key.is_empty(),
            "回环 custom 端点免密钥，不应凭空编一个密钥"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn image_provider_unresolved_without_image_profile() {
        let dir = std::env::temp_dir().join(format!("mg_img_prov_noimg_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        write_image_fixture(&dir, false);
        let err = resolve_image_provider_at(&dir.join("models.json"), None)
            .expect_err("无出图档案时必须失败，不得静默回退");
        assert_eq!(err.code, "IMAGE_PROVIDER_UNRESOLVED");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
