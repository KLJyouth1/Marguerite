//! CLI-Anything 适配层：把「有状态、可发现、可校验」的应用 CLI 接入 `computer_use`。
//!
//! 上游：`third_party/external/CLI-Anything`（HKUDS，Apache-2.0）。
//! 设计原则与上游 `cli-anything-plugin/HARNESS.md` 对齐：
//!
//! - **结构化优先**：能通过应用自己的数据模型/命令完成的操作，不走像素点击；
//! - **有状态**：`--project` 指向项目 JSON，命令组按 `project / object / export / session` 组织；
//! - **可发现**：工具自己扫描 vendored harness，不要求用户先手工安装 60+ 个包；
//! - **可校验**：命令必须真实退出、真实产出；非零退出一律 `ToolResult::Error`；
//! - **不碰 REPL**：REPL 会等待 stdin，在工具调用里必然挂死，直接拒绝。
//!
//! 入口是 `computer_use(action="app_cli")`：
//! - `app` 省略或为 `list`：列出当前可用的 harness；
//! - `app` + `argv`：执行一条命令，自动补 `--json` 与可选 `--project`。
//!
//! 安全边界：
//! - 只从 `MARGUERITE_CLI_ANYTHING_ROOT` / 工作区 / 仓库 vendored 目录发现 harness；
//! - 用 argv 直连 `python -m <module>`，不经过 shell，不拼接命令字符串；
//! - `project` 必须是工作区内的路径，拒绝 `..`；
//! - `argv` 必须是 JSON 字符串数组，长度/单参数长度受限；
//! - 超时、输出截断、退出码都如实回报，不把「没生效」包装成成功。

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

use anyhow::{bail, Result};
use serde_json::json;

use crate::agent::tool_cycle::ToolResult;

/// vendored 仓库根目录的环境变量覆盖。
pub const ROOT_ENV: &str = "MARGUERITE_CLI_ANYTHING_ROOT";
/// Python 解释器覆盖；默认 Windows `python`、其他平台 `python3`。
pub const PYTHON_ENV: &str = "MARGUERITE_PYTHON";

const DEFAULT_TIMEOUT_MS: u64 = 120_000;
const MIN_TIMEOUT_MS: u64 = 1_000;
const MAX_TIMEOUT_MS: u64 = 300_000;
const MAX_ARGS: usize = 64;
const MAX_ARG_CHARS: usize = 4_096;
const MAX_OUTPUT_BYTES: usize = 256 * 1024;

/// 一个被发现的 CLI-Anything harness。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Harness {
    /// 工具面使用的应用 id（目录名规范化后的稳定值）。
    pub app: String,
    /// 原始目录名，用于人类阅读与别名匹配。
    pub display: String,
    /// Python 模块名，例如 `cli_anything.libreoffice.libreoffice_cli`。
    pub module: String,
    /// 运行模块时的工作目录（`agent-harness/`）。
    pub harness_dir: PathBuf,
    /// 实际命中的 `*_cli.py` 文件。
    pub source: PathBuf,
}

/// 发现 vendored harness。
///
/// 目录约定：`<app>/agent-harness/cli_anything/<package>/<package>_cli.py`。
/// 同一 app 有多个 package 时按路径排序取第一个，保证结果确定。
pub fn discover(root: &Path) -> Vec<Harness> {
    let mut found: Vec<Harness> = Vec::new();
    for app_dir in read_dir_sorted(root)
        .into_iter()
        .filter(|path| path.is_dir())
    {
        let display = match app_dir.file_name().and_then(|name| name.to_str()) {
            Some(name) if !name.is_empty() => name.to_string(),
            _ => continue,
        };
        let harness_dir = app_dir.join("agent-harness");
        if !harness_dir.is_dir() {
            continue;
        }
        let packages_dir = harness_dir.join("cli_anything");
        for package_dir in read_dir_sorted(&packages_dir)
            .into_iter()
            .filter(|path| path.is_dir())
        {
            let package = match package_dir.file_name().and_then(|name| name.to_str()) {
                Some(name) if !name.is_empty() => name.to_string(),
                _ => continue,
            };
            for file in read_dir_sorted(&package_dir) {
                if file.extension().and_then(|ext| ext.to_str()) != Some("py") {
                    continue;
                }
                let stem = match file.file_stem().and_then(|name| name.to_str()) {
                    Some(stem) if stem.ends_with("_cli") => stem.to_string(),
                    _ => continue,
                };
                found.push(Harness {
                    app: normalize_app(&display),
                    display: display.clone(),
                    module: format!("cli_anything.{package}.{stem}"),
                    harness_dir: harness_dir.clone(),
                    source: file,
                });
                break;
            }
        }
    }
    found.sort_by(|left, right| {
        left.app
            .cmp(&right.app)
            .then_with(|| left.module.cmp(&right.module))
    });
    found.dedup_by(|left, right| left.app == right.app);
    found
}

/// 解析默认 vendored 根目录。
///
/// 优先级：环境变量 → 当前工作区 → 编译期仓库根。后者只用于开发机与测试；
/// 打包产物没有 `third_party/` 时，调用方应显式设置 `MARGUERITE_CLI_ANYTHING_ROOT`。
pub fn default_root(workspace: &Path) -> Option<PathBuf> {
    if let Ok(raw) = std::env::var(ROOT_ENV) {
        let path = PathBuf::from(raw.trim());
        if path.is_dir() {
            return Some(path);
        }
    }
    let candidates = [
        workspace
            .join("third_party")
            .join("external")
            .join("CLI-Anything"),
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("third_party")
            .join("external")
            .join("CLI-Anything"),
    ];
    candidates.into_iter().find(|path| path.is_dir())
}

/// 应用目录名 → 稳定 id。保留数字/字母/连字符，其余折叠为 `-`。
fn normalize_app(raw: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for ch in raw.trim().chars().flat_map(char::to_lowercase) {
        if ch.is_ascii_alphanumeric() || ch == '-' {
            out.push(ch);
            last_dash = ch == '-';
        } else if !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    out
}

/// 少量人类常用别名；不追求覆盖所有拼写，未知 id 原样返回。
fn canonical_app(raw: &str) -> String {
    let id = normalize_app(raw);
    for (alias, canonical) in [
        ("obs", "obs-studio"),
        ("obsstudio", "obs-studio"),
        ("obs-studio", "obs-studio"),
        ("lo", "libreoffice"),
        ("office", "libreoffice"),
        ("libre-office", "libreoffice"),
        ("three-mf", "3mf"),
        ("qgis", "qgis"),
    ] {
        if id == alias {
            return canonical.to_string();
        }
    }
    id
}

/// 按 app id 或原始显示名解析一个 harness。
pub fn resolve(root: &Path, app: &str) -> Result<Harness> {
    let wanted = canonical_app(app);
    let all = discover(root);
    if let Some(hit) = all
        .iter()
        .find(|harness| harness.app == wanted || harness.display.eq_ignore_ascii_case(app.trim()))
    {
        return Ok(hit.clone());
    }
    let available = all
        .iter()
        .map(|harness| harness.app.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    bail!("未知 CLI-Anything 应用 `{app}`。可用应用：{available}");
}

/// 解析 `argv`：必须是 JSON 字符串数组（拒绝 shell 字符串，避免二次解释）。
fn parse_argv(raw: &str) -> Result<Vec<String>> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Ok(Vec::new());
    }
    if !raw.starts_with('[') {
        bail!(
            "argv 必须是 JSON 字符串数组，例如 [\"writer\",\"add-heading\",\"-t\",\"标题\",\"-l\",\"1\"]；不接收 shell 命令字符串"
        );
    }
    let argv: Vec<String> = serde_json::from_str(raw)
        .map_err(|error| anyhow::anyhow!("argv JSON 解析失败：{error}"))?;
    if argv.len() > MAX_ARGS {
        bail!("argv 最多 {MAX_ARGS} 个参数（当前 {}）", argv.len());
    }
    for arg in &argv {
        if arg.contains('\0') {
            bail!("argv 参数不能包含 NUL");
        }
        if arg.chars().count() > MAX_ARG_CHARS {
            bail!("单个 argv 参数最多 {MAX_ARG_CHARS} 字符");
        }
    }
    if argv
        .first()
        .is_some_and(|first| first.eq_ignore_ascii_case("repl"))
    {
        bail!("app_cli 不支持 REPL：REPL 会等待 stdin，在工具调用里必然挂死；请用一次性子命令");
    }
    Ok(argv)
}

/// 把 `project` 收敛到工作区内，并拒绝 `..`。
fn resolve_project(workspace: &Path, raw: &str) -> Result<PathBuf> {
    let raw = raw.trim();
    if raw.is_empty() {
        bail!("project 不能为空");
    }
    if raw.contains('\0') {
        bail!("project 不能包含 NUL");
    }
    let input = Path::new(raw);
    if input
        .components()
        .any(|component| matches!(component, Component::ParentDir))
    {
        bail!("project 不允许包含 `..`");
    }
    let workspace = absolute(workspace);
    let project = if input.is_absolute() {
        input.to_path_buf()
    } else {
        workspace.join(input)
    };
    let project = lexical_normalize(&project);
    if !project.starts_with(&workspace) {
        bail!(
            "project 必须位于工作区内：{}（工作区 {}）",
            project.display(),
            workspace.display()
        );
    }
    Ok(project)
}

fn absolute(path: &Path) -> PathBuf {
    if path.is_absolute() {
        lexical_normalize(path)
    } else {
        lexical_normalize(&std::env::current_dir().unwrap_or_default().join(path))
    }
}

/// 词法归一化：不访问文件系统，不解析符号链接；只用于工作区边界判断。
fn lexical_normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push(component);
                }
            }
            other => out.push(other),
        }
    }
    out
}

/// 构造 `python -m` 参数。全局选项必须放在子命令之前。
fn build_args(harness: &Harness, project: Option<&Path>, argv: &[String]) -> Result<Vec<String>> {
    if argv
        .first()
        .is_some_and(|first| first.eq_ignore_ascii_case("repl"))
    {
        bail!("app_cli 不支持 REPL");
    }
    if argv
        .iter()
        .any(|arg| arg == "--project" || arg.starts_with("--project="))
    {
        bail!(
            "argv 里不要写 --project；请用单独的 project 参数（会校验工作区边界），避免绕过路径限制"
        );
    }
    let mut out = vec!["-m".to_string(), harness.module.clone()];
    if !argv.iter().any(|arg| arg == "--json") {
        out.push("--json".to_string());
    }
    if let Some(project) = project {
        out.push("--project".to_string());
        out.push(project.to_string_lossy().to_string());
    }
    if argv.is_empty() {
        // 多数 harness 在无子命令时会进入交互式 REPL；stdin 已置空，必须显式要 help，
        // 否则会挂到超时。schema 的「省略 argv 时执行 --help」在这里兑现。
        out.push("--help".to_string());
    } else {
        out.extend(argv.iter().cloned());
    }
    Ok(out)
}

fn timeout_ms(args: &HashMap<String, String>) -> u64 {
    args.get("timeout_ms")
        .and_then(|value| value.trim().parse::<u64>().ok())
        .unwrap_or(DEFAULT_TIMEOUT_MS)
        .clamp(MIN_TIMEOUT_MS, MAX_TIMEOUT_MS)
}

fn clip_output(raw: &str) -> (String, bool) {
    if raw.len() <= MAX_OUTPUT_BYTES {
        return (raw.to_string(), false);
    }
    let mut end = MAX_OUTPUT_BYTES;
    while end > 0 && !raw.is_char_boundary(end) {
        end -= 1;
    }
    (
        format!(
            "{}\n...[输出截断，剩余 {} 字节未显示]",
            &raw[..end],
            raw.len() - end
        ),
        true,
    )
}

/// 执行 `app_cli`。所有用户错误都转成结构化 `ToolResult::Error`，不向上抛 anyhow。
pub async fn execute(workspace: &Path, args: &HashMap<String, String>) -> Result<ToolResult> {
    let app = args.get("app").map(String::as_str).unwrap_or("").trim();
    let argv_raw = args.get("argv").map(String::as_str).unwrap_or("").trim();
    if app.is_empty() || app.eq_ignore_ascii_case("list") || app.eq_ignore_ascii_case("discover") {
        if !argv_raw.is_empty() {
            return Ok(ToolResult::Error {
                message: "app 为空或为 list 时只用于列出 harness，不能同时传 argv；请先选具体 app 再执行子命令。"
                    .into(),
                code: "CLI_ANYTHING_BAD_ARGV".into(),
            });
        }
        return list_result(workspace);
    }

    let Some(root) = default_root(workspace) else {
        return Ok(ToolResult::Error {
            message: format!(
                "未找到 CLI-Anything 仓库。请设置 {ROOT_ENV} 指向 `CLI-Anything` 根目录，\
                 或把仓库放在工作区 third_party/external/CLI-Anything。"
            ),
            code: "CLI_ANYTHING_NOT_FOUND".into(),
        });
    };
    let harness = match resolve(&root, app) {
        Ok(harness) => harness,
        Err(error) => {
            return Ok(ToolResult::Error {
                message: error.to_string(),
                code: "CLI_ANYTHING_APP_UNKNOWN".into(),
            })
        }
    };
    let argv = match parse_argv(args.get("argv").map(String::as_str).unwrap_or("")) {
        Ok(argv) => argv,
        Err(error) => {
            return Ok(ToolResult::Error {
                message: error.to_string(),
                code: "CLI_ANYTHING_BAD_ARGV".into(),
            })
        }
    };
    let project = match args
        .get("project")
        .map(String::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        Some(raw) => match resolve_project(workspace, raw) {
            Ok(path) => Some(path),
            Err(error) => {
                return Ok(ToolResult::Error {
                    message: error.to_string(),
                    code: "CLI_ANYTHING_BAD_PROJECT".into(),
                })
            }
        },
        None => None,
    };
    let command_args = match build_args(&harness, project.as_deref(), &argv) {
        Ok(args) => args,
        Err(error) => {
            return Ok(ToolResult::Error {
                message: error.to_string(),
                code: "CLI_ANYTHING_BAD_ARGV".into(),
            })
        }
    };
    let timeout = Duration::from_millis(timeout_ms(args));
    let python = std::env::var(PYTHON_ENV)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| {
            if cfg!(windows) {
                "python".to_string()
            } else {
                "python3".to_string()
            }
        });

    let mut command = tokio::process::Command::new(&python);
    command
        .args(&command_args)
        .current_dir(&harness.harness_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    // 让模块从 vendored `agent-harness/` 导入；保留调用方已有的 PYTHONPATH。
    let mut python_paths = vec![harness.harness_dir.clone()];
    if let Some(existing) = std::env::var_os("PYTHONPATH") {
        python_paths.extend(std::env::split_paths(&existing));
    }
    if let Ok(joined) = std::env::join_paths(python_paths) {
        command.env("PYTHONPATH", joined);
    }
    command.env("PYTHONIOENCODING", "utf-8");
    command.env("PYTHONUTF8", "1");
    #[cfg(windows)]
    {
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }

    let started = Instant::now();
    let child = match command.spawn() {
        Ok(child) => child,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(ToolResult::Error {
                message: format!(
                    "找不到 Python 解释器 `{python}`。请安装 Python 3.10+，或用 {PYTHON_ENV} 指定解释器。"
                ),
                code: "CLI_ANYTHING_PYTHON_NOT_FOUND".into(),
            })
        }
        Err(error) => {
            return Ok(ToolResult::Error {
                message: format!(
                    "启动 CLI-Anything `{}` 失败：{error}（cwd: {}）",
                    harness.app,
                    harness.harness_dir.display()
                ),
                code: "CLI_ANYTHING_SPAWN_FAILED".into(),
            })
        }
    };

    let output = match tokio::time::timeout(timeout, child.wait_with_output()).await {
        Ok(Ok(output)) => output,
        Ok(Err(error)) => {
            return Ok(ToolResult::Error {
                message: format!("等待 CLI-Anything `{}` 结束失败：{error}", harness.app),
                code: "CLI_ANYTHING_WAIT_FAILED".into(),
            })
        }
        Err(_) => {
            return Ok(ToolResult::Timeout {
                tool_name: "computer_use".into(),
                duration: timeout,
            })
        }
    };

    let duration_ms = started.elapsed().as_millis() as u64;
    let exit_code = output.status.code().unwrap_or(-1);
    let (stdout, stdout_truncated) = clip_output(&String::from_utf8_lossy(&output.stdout));
    let (stderr, stderr_truncated) = clip_output(&String::from_utf8_lossy(&output.stderr));
    let mut body = String::new();
    if !stdout.is_empty() {
        body.push_str(&stdout);
    }
    if !stderr.is_empty() {
        if !body.is_empty() {
            body.push('\n');
        }
        body.push_str("[stderr]\n");
        body.push_str(&stderr);
    }
    if body.is_empty() {
        body.push_str("(无输出)");
    }

    let mut metadata = HashMap::new();
    metadata.insert("cli.app_id".to_string(), harness.app.clone());
    metadata.insert("cli.module".to_string(), harness.module.clone());
    metadata.insert(
        "cli.command".to_string(),
        serde_json::to_string(&command_args).unwrap_or_default(),
    );
    metadata.insert("cli.exit_code".to_string(), exit_code.to_string());
    metadata.insert("cli.duration_ms".to_string(), duration_ms.to_string());
    metadata.insert(
        "cli.stdout_truncated".to_string(),
        stdout_truncated.to_string(),
    );
    metadata.insert(
        "cli.stderr_truncated".to_string(),
        stderr_truncated.to_string(),
    );
    if let Some(project) = project {
        metadata.insert(
            "cli.project".to_string(),
            project.to_string_lossy().to_string(),
        );
    }

    if exit_code == 0 {
        Ok(ToolResult::Success {
            data: body,
            metadata,
        })
    } else {
        Ok(ToolResult::Error {
            message: format!(
                "CLI-Anything `{}` 以退出码 {exit_code} 结束（{duration_ms}ms）\n{body}",
                harness.app
            ),
            code: "CLI_ANYTHING_EXIT".into(),
        })
    }
}

/// 只读发现入口：供 `computer_use.action="app_cli_list"` 使用。
///
/// 只扫描 vendored harness，不执行子命令、不创建项目、不写工作区；
/// 因此它可以进入只读审批档，而不是和可写的 [`execute`] 共用 mutate 档。
pub fn list(workspace: &Path) -> Result<ToolResult> {
    list_result(workspace)
}

fn list_result(workspace: &Path) -> Result<ToolResult> {
    let Some(root) = default_root(workspace) else {
        return Ok(ToolResult::Error {
            message: format!(
                "未找到 CLI-Anything 仓库。请设置 {ROOT_ENV} 指向 `CLI-Anything` 根目录，\
                 或把仓库放在工作区 third_party/external/CLI-Anything。"
            ),
            code: "CLI_ANYTHING_NOT_FOUND".into(),
        });
    };
    let harnesses = discover(&root);
    let apps: Vec<serde_json::Value> = harnesses
        .iter()
        .map(|harness| {
            json!({
                "app": harness.app,
                "display": harness.display,
                "module": harness.module,
                "path": harness.source.to_string_lossy(),
            })
        })
        .collect();
    let payload = json!({
        "ok": true,
        "root": root.to_string_lossy(),
        "count": apps.len(),
        "apps": apps,
        "usage": "computer_use(action=\"app_cli\", app=\"libreoffice\", argv='[\"writer\",\"add-heading\",\"-t\",\"标题\",\"-l\",\"1\"]', project=\"report.json\")",
    });
    let mut metadata = HashMap::new();
    metadata.insert("cli.root".to_string(), root.to_string_lossy().to_string());
    metadata.insert("cli.count".to_string(), harnesses.len().to_string());
    Ok(ToolResult::Success {
        data: serde_json::to_string_pretty(&payload).unwrap_or_default(),
        metadata,
    })
}

fn read_dir_sorted(path: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(path) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .collect();
    paths.sort();
    paths
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(tag: &str) -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("marg_cli_anything_{tag}_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    fn write_harness(root: &Path, display: &str, package: &str, stem: &str) -> PathBuf {
        let source = root
            .join(display)
            .join("agent-harness")
            .join("cli_anything")
            .join(package)
            .join(format!("{stem}.py"));
        std::fs::create_dir_all(source.parent().unwrap()).unwrap();
        std::fs::write(&source, "print('{}')\n").unwrap();
        source
    }

    #[test]
    fn discovers_the_agent_harness_layout() {
        let root = temp_root("discover");
        let source = write_harness(&root, "LibreOffice", "libreoffice", "libreoffice_cli");
        let found = discover(&root);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].app, "libreoffice");
        assert_eq!(found[0].display, "LibreOffice");
        assert_eq!(found[0].module, "cli_anything.libreoffice.libreoffice_cli");
        assert_eq!(found[0].source, source);
        assert_eq!(
            found[0].harness_dir,
            root.join("LibreOffice").join("agent-harness")
        );
    }

    #[test]
    fn app_ids_and_aliases_are_stable() {
        assert_eq!(normalize_app("QGIS"), "qgis");
        assert_eq!(normalize_app("slay_the_spire_ii"), "slay-the-spire-ii");
        assert_eq!(normalize_app("3MF"), "3mf");
        assert_eq!(canonical_app("obs"), "obs-studio");
        assert_eq!(canonical_app("LO"), "libreoffice");
    }

    #[test]
    fn discovers_and_resolves_by_alias() {
        let root = temp_root("alias");
        write_harness(&root, "OBS-Studio", "obs_studio", "obs_studio_cli");
        let found = resolve(&root, "obs").expect("obs 应解析到 obs-studio");
        assert_eq!(found.app, "obs-studio");
        assert_eq!(found.module, "cli_anything.obs_studio.obs_studio_cli");
    }

    #[test]
    fn argv_must_be_a_json_string_array() {
        assert_eq!(
            parse_argv(r#"["writer","add-heading","-t","标题"]"#).unwrap(),
            vec!["writer", "add-heading", "-t", "标题"]
        );
        assert!(parse_argv("writer add-heading -t 标题").is_err());
        assert!(parse_argv(r#"["repl"]"#).is_err());
        assert!(parse_argv(r#"["--project","x"]"#).is_ok());
    }

    #[test]
    fn project_must_stay_inside_workspace() {
        let root = temp_root("project");
        let ok = resolve_project(&root, "reports/a.json").unwrap();
        assert!(ok.starts_with(lexical_normalize(&root)));
        assert!(resolve_project(&root, "../outside.json").is_err());
        assert!(resolve_project(&root, "a/../../outside.json").is_err());
    }

    #[tokio::test]
    async fn list_rejects_argv_instead_of_silently_ignoring_it() {
        let mut args = HashMap::new();
        args.insert("app".to_string(), "list".to_string());
        args.insert(
            "argv".to_string(),
            r#"["writer","add-heading"]"#.to_string(),
        );
        match execute(Path::new("."), &args)
            .await
            .expect("execute 不应抛错")
        {
            ToolResult::Error { code, message } => {
                assert_eq!(code, "CLI_ANYTHING_BAD_ARGV");
                assert!(message.contains("不能同时传 argv"), "message={message}");
            }
            other => panic!("list + argv 应明确报错，不能静默只列应用：{other:?}"),
        }
    }

    #[test]
    fn empty_argv_requests_help_instead_of_repl() {
        let harness = Harness {
            app: "libreoffice".into(),
            display: "libreoffice".into(),
            module: "cli_anything.libreoffice.libreoffice_cli".into(),
            harness_dir: PathBuf::from("."),
            source: PathBuf::from("cli.py"),
        };
        let args = build_args(&harness, None, &[]).unwrap();
        assert_eq!(args.last().map(String::as_str), Some("--help"));
        assert!(
            !args.iter().any(|arg| arg.eq_ignore_ascii_case("repl")),
            "无子命令时不能落进 REPL：{args:?}"
        );
        assert!(
            build_args(
                &harness,
                None,
                &["--project".into(), "../outside.json".into()]
            )
            .is_err(),
            "argv 里的 --project 会绕过工作区校验，必须拒绝"
        );
        assert!(
            build_args(&harness, None, &["--project=../outside.json".into()]).is_err(),
            "--project=... 同样必须拒绝"
        );
    }

    #[test]
    fn global_options_come_before_subcommand() {
        let harness = Harness {
            app: "libreoffice".into(),
            display: "libreoffice".into(),
            module: "cli_anything.libreoffice.libreoffice_cli".into(),
            harness_dir: PathBuf::from("."),
            source: PathBuf::from("cli.py"),
        };
        let args = build_args(
            &harness,
            Some(Path::new("report.json")),
            &["writer".to_string(), "add-heading".to_string()],
        )
        .unwrap();
        assert_eq!(
            args,
            vec![
                "-m".to_string(),
                "cli_anything.libreoffice.libreoffice_cli".to_string(),
                "--json".to_string(),
                "--project".to_string(),
                "report.json".to_string(),
                "writer".to_string(),
                "add-heading".to_string()
            ]
        );
    }

    /// 真机验收：走完整的 `execute` 路径（Python 子进程 + `--json` + `--project`），
    /// 不是只测纯函数。默认忽略，避免没有 Python/click 的 CI 变红；本机用
    /// `cargo test -p marguerite-core --lib live_libreoffice -- --ignored` 实跑。
    #[tokio::test]
    #[ignore = "真机：需要 vendored CLI-Anything 与 Python click"]
    async fn live_libreoffice_project_creation_is_verified() {
        let workspace = temp_root("live_libreoffice");
        let project = workspace.join("report.json");
        let mut create = HashMap::new();
        create.insert("app".to_string(), "libreoffice".to_string());
        create.insert(
            "argv".to_string(),
            serde_json::json!([
                "document",
                "new",
                "--type",
                "writer",
                "--name",
                "LiveProbe",
                "-o",
                project.to_string_lossy()
            ])
            .to_string(),
        );
        match execute(&workspace, &create)
            .await
            .expect("execute 不应抛错")
        {
            ToolResult::Success { data, .. } => {
                assert!(data.contains("LiveProbe"), "stdout 应包含项目名：{data}");
            }
            other => panic!("创建项目应成功：{other:?}"),
        }
        let content = std::fs::read_to_string(&project).expect("项目 JSON 应真实落盘");
        assert!(
            content.contains("LiveProbe"),
            "项目 JSON 应包含项目名：{content}"
        );

        // 第二步走 `--project` 读取既有项目，证明适配层的 project 参数真实生效。
        let mut info = HashMap::new();
        info.insert("app".to_string(), "libreoffice".to_string());
        info.insert("project".to_string(), project.to_string_lossy().to_string());
        info.insert("argv".to_string(), r#"["document","info"]"#.to_string());
        match execute(&workspace, &info).await.expect("execute 不应抛错") {
            ToolResult::Success { data, .. } => {
                assert!(
                    data.contains("LiveProbe"),
                    "document info 应读到项目名：{data}"
                );
            }
            other => panic!("读取项目应成功：{other:?}"),
        }
    }

    /// 真机验收：省略 `argv` 时真的拿到 help，而不是落进 REPL 挂到超时。
    #[tokio::test]
    #[ignore = "真机：需要 vendored CLI-Anything 与 Python click"]
    async fn live_empty_argv_returns_help_not_repl() {
        let workspace = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .to_path_buf();
        let mut args = HashMap::new();
        args.insert("app".to_string(), "libreoffice".to_string());
        match execute(&workspace, &args).await.expect("execute 不应抛错") {
            ToolResult::Success { data, .. } => {
                assert!(
                    data.contains("Usage") && data.contains("--project"),
                    "空 argv 应返回 help：{data}"
                );
            }
            other => panic!("空 argv 应成功返回 help，不应超时/进 REPL：{other:?}"),
        }
    }

    /// 真机验收：确认 `computer_use` 的 action 分派真的走到本模块（不是只测 execute）。
    #[tokio::test]
    #[ignore = "真机：需要 vendored CLI-Anything"]
    async fn live_dispatch_app_cli_lists_harnesses() {
        let workspace = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .to_path_buf();
        let mut args = HashMap::new();
        // 走专用的只读发现 action，验证它不经过 app_cli 的写路径也能列出 harness。
        args.insert("action".to_string(), "app_cli_list".to_string());
        args.insert(
            "workspace".to_string(),
            workspace.to_string_lossy().to_string(),
        );
        let result = crate::tools::computer_use::dispatch(args, None)
            .await
            .expect("dispatch 不应抛错");
        match result {
            ToolResult::Success { data, .. } => {
                assert!(data.contains("libreoffice"), "应列出 libreoffice：{data}");
                assert!(data.contains("blender"), "应列出 blender：{data}");
            }
            other => panic!("app_cli list 应成功：{other:?}"),
        }
    }

    #[test]
    fn vendored_repo_is_discoverable_when_present() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("third_party")
            .join("external")
            .join("CLI-Anything");
        if !root.is_dir() {
            return;
        }
        let all = discover(&root);
        assert!(
            all.iter().any(|harness| harness.app == "libreoffice"),
            "vendored CLI-Anything 应至少发现 libreoffice: {all:?}"
        );
        assert!(
            all.iter().any(|harness| harness.app == "blender"),
            "vendored CLI-Anything 应至少发现 blender: {all:?}"
        );
    }
}
