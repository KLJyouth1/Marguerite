//! 模型配置体检：**在用户发出第一条消息之前**回答「这套配置到底能不能用」。
//!
//! # 为什么必须存在
//!
//! 2026-11-11 的实测账：用户 378 个会话、4,949 条消息，产出 0 个可交付成果。根因不是
//! 模型笨，而是配置本身发不出一次请求：
//!
//! - `provider="trae"` 不在注册表 → 上游抛 `UnknownProviderError`，回合直接挂死；
//! - `model="deepseek-v4-flash"` 在 DeepSeek 不存在（上游只有 `deepseek-flash` /
//!   `deepseek-v4-pro`），充值后仍是 400 Model Not Exist；
//! - 两个 Key 全部 `HTTP 402 Insufficient Balance`；
//! - 上下文窗口按 8192 配置 → 请求在**本地**被拒，用户消息还被回滚删除。
//!
//! 这些都不是「跑了但没跑好」，是「一次都没跑」。用户此前要等到 402/400 才知道，
//! 而 402/400 又要等到回合结束才出现。本模块把同一组事实提前到一条命令里逐项判定，
//! 每项都带**可复查的证据**（HTTP 状态码、上游模型清单、账本行数），不猜、不概括。
//!
//! # 判定口径（与运行时逐字对齐）
//!
//! - provider 合法名单 = `pyengine/src/opensquilla/provider/registry.py` 的注册表 +
//!   本仓自定义服务商规范 id（`customcp_*`）。不在名单内即为 `FAIL`：Python 侧车会
//!   在 `get_provider_spec` 抛 `UnknownProviderError`。
//! - 模型是否存在以**上游 `/models` 清单**为准（大小写与分隔符归一化后比较）；
//!   清单不可用时退化为「真实发一次 1-token 请求」，以 HTTP 状态码为结论。
//! - 上下文窗口按 `ModelProfile::to_llm_config` 的同一套优先级取：
//!   档案声明 → 已声明档位上限 → 档位默认。低于 [`REQUIRED_CONTEXT_TOKENS`] 判 `FAIL`。
//!
//! # 纪律
//!
//! 报告绝不输出密钥明文：只输出「已配置 / 未配置」与前缀长度。网络探测只发
//! `GET /models` 与一次 `max_tokens=1` 的对话请求，不写、不改任何凭据。

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::{json, Value};

use crate::persistence::config::Config;

/// 本地拒发阈值（token）。
///
/// 实测依据：系统提示 + 工具面固定约 30,867 字符 ≈ 9.6–14.8k token
/// （`provider.request_proof estimated_tokens=14779`）。窗口 8192 时任何真实请求
/// 都会被本地预算判定超限。取 32k 作为「能跑任务」的下限（审计结论同为 ≥32k）。
pub const REQUIRED_CONTEXT_TOKENS: u32 = 32 * 1024;

/// 本仓自定义服务商的规范 id 前缀（`gateway::custom_providers::PROVIDER_ID_PREFIX` 同源）。
pub const CUSTOM_PROVIDER_ID_PREFIX: &str = "customcp_";

/// 已注册 provider id（镜像 Python 侧车注册表，逐条对账）。
///
/// 只增不减地维护：新增一家服务商时两边同步。`customcp_*` 不在此表内，按自定义
/// 服务商单独放行（它们由本仓生成，Python 侧按前缀识别）。
const KNOWN_PROVIDER_IDS: &[&str] = &[
    "aihubmix",
    "anthropic",
    "azure",
    "bailian_coding",
    "bailian_coding_cn",
    "byteplus",
    "byteplus_coding_plan",
    "byteplus_coding_plan_anthropic",
    "custom",
    "custom_anthropic",
    "dashscope",
    "deepseek",
    "gemini",
    "github_copilot",
    "groq",
    "kimi_coding_anthropic",
    "kimi_coding_openai",
    "litellm_proxy",
    "lm_studio",
    "mimo_anthropic",
    "mimo_openai",
    "minimax",
    "minimax_anthropic",
    "minimax_cn",
    "minimax_coding_anthropic",
    "minimax_coding_openai",
    "minimax_global",
    "minimax_openai",
    "mistral",
    "moonshot",
    "ollama",
    "openai",
    "openai_codex",
    "openai_responses",
    "openrouter",
    "ovms",
    "qianfan",
    "qwen_token_plan",
    "qwen_token_plan_anthropic",
    "siliconflow",
    "tencent_token_plan",
    "tencent_token_plan_anthropic",
    "tencent_tokenhub",
    "tencent_tokenhub_anthropic",
    "tencent_tokenhub_intl",
    "tokenrhythm",
    "vllm",
    "volcengine",
    "volcengine_coding_plan",
    "volcengine_coding_plan_anthropic",
    "zhipu",
];

/// provider id 是否被两侧注册表认识。
///
/// `customcp_*` 视为合法：它是本仓自定义服务商的规范 id，Python 侧按前缀映射到
/// `custom` / `custom_anthropic`（见 `provider/registry.py`）。
pub fn is_known_provider(provider_id: &str) -> bool {
    let id = provider_id.trim().to_ascii_lowercase();
    id.is_empty()
        || id.starts_with(CUSTOM_PROVIDER_ID_PREFIX)
        || KNOWN_PROVIDER_IDS.contains(&id.as_str())
}

/// 单项判定。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Verdict {
    /// 通过（有证据）
    Pass,
    /// 可疑但未阻断（清单不可用、上游 5xx 等）
    Warn,
    /// 阻断：这一项不通，请求必然发不出去或必然失败
    Fail,
    /// 跳过（离线模式或该协议不走此探测）
    Skip,
}

impl Verdict {
    pub fn as_str(self) -> &'static str {
        match self {
            Verdict::Pass => "PASS",
            Verdict::Warn => "WARN",
            Verdict::Fail => "FAIL",
            Verdict::Skip => "SKIP",
        }
    }

    fn symbol(self) -> &'static str {
        match self {
            Verdict::Pass => "✓",
            Verdict::Warn => "!",
            Verdict::Fail => "✗",
            Verdict::Skip => "-",
        }
    }
}

/// 单项体检结果。
#[derive(Debug, Clone, Serialize)]
pub struct Check {
    /// 机器可读 id（`provider` / `model_exists` / `live_request` …）
    pub id: String,
    /// 人可读名称
    pub label: String,
    pub verdict: Verdict,
    /// 结论一句话
    pub detail: String,
    /// 证据（HTTP 状态码 / 原始报文摘要 / 行数），绝不含密钥
    pub evidence: String,
    /// 修复动作（通过时为空）
    pub fix: String,
}

impl Check {
    fn new(
        id: &str,
        label: &str,
        verdict: Verdict,
        detail: impl Into<String>,
        evidence: impl Into<String>,
    ) -> Self {
        Self {
            id: id.to_string(),
            label: label.to_string(),
            verdict,
            detail: detail.into(),
            evidence: evidence.into(),
            fix: String::new(),
        }
    }

    fn with_fix(mut self, fix: impl Into<String>) -> Self {
        self.fix = fix.into();
        self
    }
}

/// 体检总报告。
#[derive(Debug, Clone, Serialize)]
pub struct Report {
    /// 生效 provider（来自 `models.json` active 档案，缺省回落 config.yaml）
    pub provider: String,
    /// 生效模型名
    pub model: String,
    /// 生效 base_url
    pub base_url: String,
    /// 是否可用：任何阻断项为 FAIL 即为 false
    pub usable: bool,
    /// 逐项判定
    pub checks: Vec<Check>,
    /// 一句话结论
    pub summary: String,
}

/// 体检选项。
#[derive(Debug, Clone, Copy)]
pub struct Options {
    /// 是否联网（`GET /models` + 一次 1-token 对话）。离线时相关项为 SKIP。
    pub network: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self { network: true }
    }
}

impl Report {
    /// 阻断项数量（`FAIL`）。
    pub fn blockers(&self) -> usize {
        self.checks
            .iter()
            .filter(|c| c.verdict == Verdict::Fail)
            .count()
    }

    /// 机器可读 JSON（供 `--json` / 后续 `system.health` 接入口）。
    pub fn to_json(&self) -> Value {
        json!({
            "provider": self.provider,
            "model": self.model,
            "base_url": self.base_url,
            "usable": self.usable,
            "blockers": self.blockers(),
            "summary": self.summary,
            "checks": self.checks,
        })
    }

    /// 终端表格。
    pub fn render(&self) -> String {
        let mut out = String::new();
        out.push_str("模型配置体检（判定 / 项目 / 结论 / 证据）\n");
        out.push_str("────────────────────────────────────────────────────────────────────\n");
        for check in &self.checks {
            out.push_str(&format!(
                "{} {:<4} {:<18} {}\n",
                check.verdict.symbol(),
                check.verdict.as_str(),
                check.label,
                check.detail
            ));
            if !check.evidence.is_empty() {
                out.push_str(&format!("       证据: {}\n", check.evidence));
            }
            if !check.fix.is_empty() {
                out.push_str(&format!("       修复: {}\n", check.fix));
            }
        }
        out.push_str("────────────────────────────────────────────────────────────────────\n");
        out.push_str(&format!(
            "生效配置: provider={} model={} base_url={}\n",
            self.provider, self.model, self.base_url
        ));
        out.push_str(&format!(
            "结论: {}（{} 项阻断 / 共 {} 项）\n",
            if self.usable { "可用" } else { "不可用" },
            self.blockers(),
            self.checks.len()
        ));
        out
    }
}

/// 解析后的体检目标。
struct Target {
    provider: String,
    model: String,
    base_url: String,
    /// active 档案 id（无档案时为 `None`）
    profile_id: Option<String>,
    key: String,
    /// 密钥来源的人类可读说明（槽名/环境变量名），不含明文
    key_source: String,
    context_window: u32,
    context_source: &'static str,
}

impl Target {
    fn mask(&self) -> String {
        if self.key.is_empty() {
            "未配置".to_string()
        } else {
            format!("已配置（{} 位，来源 {}）", self.key.len(), self.key_source)
        }
    }
}

/// 解析生效目标：`models.json` active 档案优先，缺失回落 `config.yaml`。
///
/// 与 [`crate::model::selector::apply_effective_model`] 同一口径，但这里额外取回
/// 档案 id 与上下文声明 —— 体检要解释「窗口为什么是这个数」，只拿三要素不够。
fn resolve_target(config: &Config) -> Target {
    let path = crate::model::selector::models_path();
    let registry = crate::model::registry::ModelRegistry::load(&path).ok();
    let active = registry.as_ref().and_then(|r| r.active_profile());
    match active {
        Some(profile) => {
            let key = crate::model::byok::resolve_api_key(
                &profile.id,
                &profile.provider,
                &profile.base_url,
                &profile.api_key,
                &profile.api_key_env,
                None,
            );
            let key_source = if !profile.api_key_env.trim().is_empty() {
                profile.api_key_env.clone()
            } else {
                crate::persistence::config::Config::env_slot_name(&profile.id)
            };
            let (context_window, context_source) = effective_context(profile);
            Target {
                provider: profile.provider.clone(),
                model: profile.model.clone(),
                base_url: profile.base_url.clone(),
                profile_id: Some(profile.id.clone()),
                key,
                key_source,
                context_window,
                context_source,
            }
        }
        None => {
            let key = config.model.api_key.clone();
            Target {
                provider: config.model.provider.clone(),
                model: config.model.model_name.clone(),
                base_url: config.model.base_url.clone(),
                profile_id: None,
                key,
                key_source: "config.yaml / MARGUERITE_API_KEY".to_string(),
                context_window: crate::model::thinking::CONTEXT_WINDOW_DEFAULT,
                context_source: "config.yaml 未声明，按引擎默认",
            }
        }
    }
}

/// 生效上下文窗口：与 [`crate::model::registry::ModelProfile::to_llm_config`] 逐字同序。
fn effective_context(profile: &crate::model::registry::ModelProfile) -> (u32, &'static str) {
    if profile.capability.context.default_tokens > 0 {
        (
            profile.capability.context.default_tokens,
            "档案声明 context.default_tokens",
        )
    } else if profile.tier_caps_declared && profile.tier_caps.context_window > 0 {
        (
            profile.tier_caps.context_window,
            "档案声明 tier_caps.context_window",
        )
    } else {
        (
            profile.tier.caps().context_window,
            "档位默认（档案未声明窗口）",
        )
    }
}

/// 执行体检（同步外壳）。
///
/// 内部自建 current-thread runtime，故**不得**在已持有 runtime 的线程上调用；
/// async 调用方用 [`run_async`]。
pub fn run(config: &Config, opts: Options) -> Report {
    if !opts.network {
        return run_offline(config);
    }
    match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt.block_on(run_async(config, opts)),
        Err(error) => {
            let mut report = run_offline(config);
            report.checks.push(Check::new(
                "runtime",
                "探测运行时",
                Verdict::Warn,
                format!("无法创建异步运行时：{error}"),
                "网络项已跳过",
            ));
            report.summary = summarize(&report);
            report
        }
    }
}

/// 离线体检：只做静态判定（不联网、不耗 token）。
pub fn run_offline(config: &Config) -> Report {
    let target = resolve_target(config);
    let mut checks = vec![check_config_files()];
    checks.push(check_provider(&target));
    checks.push(check_base_url(&target));
    checks.push(check_api_key(&target));
    checks.push(Check::new(
        "key_validity",
        "密钥有效性",
        Verdict::Skip,
        "离线模式未校验",
        "加 --online（默认即联网）才会真实请求上游",
    ));
    checks.push(Check::new(
        "model_exists",
        "模型名存在性",
        Verdict::Skip,
        "离线模式未校验",
        "加 --online 后按上游 /models 清单判定",
    ));
    checks.push(Check::new(
        "live_request",
        "真实发一次请求",
        Verdict::Skip,
        "离线模式未校验",
        "加 --online 后发一次 max_tokens=1 的请求",
    ));
    checks.push(check_context(&target));
    checks.push(check_audit_flood(config));
    finish(target, checks)
}

/// 成立体检（联网）：静态判定 + 上游模型清单 + 一次真实请求。
pub async fn run_async(config: &Config, opts: Options) -> Report {
    if !opts.network {
        return run_offline(config);
    }
    let target = resolve_target(config);
    let mut checks = vec![check_config_files()];
    checks.push(check_provider(&target));
    checks.push(check_base_url(&target));
    checks.push(check_api_key(&target));

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(PREFLIGHT_TIMEOUT_SECS))
        .build()
        .unwrap_or_default();

    let listing = if target.base_url.trim().is_empty() || target.model.trim().is_empty() {
        None
    } else {
        let fetched = fetch_model_list(&client, &target).await;
        // 探测成功即把真实清单交给改写闸门：只有清单里的 id 才允许被路由改写。
        if let Ok(evidence) = &fetched {
            crate::model::model_id_guard::global().record(
                &crate::model::model_id_guard::endpoint_key(&target.base_url),
                evidence.ids.clone(),
                "GET /models",
            );
        }
        Some(fetched)
    };

    match &listing {
        Some(Ok(evidence)) => {
            checks.push(Check::new(
                "key_validity",
                "密钥有效性",
                Verdict::Pass,
                format!("上游接受该密钥（HTTP {}）", evidence.status),
                evidence.summary.clone(),
            ));
            checks.push(check_model_exists(&target, &evidence.ids, evidence.status));
        }
        Some(Err(failure)) => {
            checks.push(failure.key_check.clone());
            checks.push(Check::new(
                "model_exists",
                "模型名存在性",
                Verdict::Skip,
                "模型清单不可用，改由真实请求判定",
                failure.evidence.clone(),
            ));
        }
        None => {
            checks.push(Check::new(
                "key_validity",
                "密钥有效性",
                Verdict::Skip,
                "缺少 base_url 或模型名，无法探测",
                "",
            ));
            checks.push(Check::new(
                "model_exists",
                "模型名存在性",
                Verdict::Skip,
                "缺少 base_url 或模型名，无法探测",
                "",
            ));
        }
    }

    checks.push(check_live_request(&client, &target).await);
    checks.push(check_context(&target));
    checks.push(check_audit_flood(config));
    finish(target, checks)
}

fn finish(target: Target, mut checks: Vec<Check>) -> Report {
    // 阻断项按固定顺序输出，便于脚本对账。
    let order = [
        "config_files",
        "provider",
        "base_url",
        "api_key",
        "key_validity",
        "model_exists",
        "live_request",
        "context_window",
        "audit_flood",
    ];
    checks.sort_by_key(|c| {
        order
            .iter()
            .position(|id| *id == c.id)
            .unwrap_or(order.len())
    });
    let usable = checks.iter().all(|c| c.verdict != Verdict::Fail);
    let mut report = Report {
        provider: target.provider,
        model: target.model,
        base_url: target.base_url,
        usable,
        checks,
        summary: String::new(),
    };
    report.summary = summarize(&report);
    report
}

fn summarize(report: &Report) -> String {
    if report.usable {
        let warns = report
            .checks
            .iter()
            .filter(|c| c.verdict == Verdict::Warn)
            .count();
        if warns == 0 {
            "可用：逐项通过".to_string()
        } else {
            format!("可用：{warns} 项可疑（不阻断）")
        }
    } else {
        let names: Vec<&str> = report
            .checks
            .iter()
            .filter(|c| c.verdict == Verdict::Fail)
            .map(|c| c.label.as_str())
            .collect();
        format!(
            "不可用：{} 项阻断（{}）",
            report.blockers(),
            names.join(" / ")
        )
    }
}

// ───────────────────────────────────────────────────────────────────────────
// 各项判定
// ───────────────────────────────────────────────────────────────────────────

fn check_config_files() -> Check {
    // 这些文件任何一份带 BOM 都可能让对应进程启动失败或解析出错：
    // 实测 `.opensquilla/config.toml` 首字节 EF BB BF → `Invalid statement (at line 1, column 1)`。
    let mut probed: Vec<(PathBuf, bool)> = Vec::new();
    for path in config_file_candidates() {
        if path.is_file() {
            probed.push((path.clone(), starts_with_bom(&path)));
        }
    }
    if probed.is_empty() {
        return Check::new(
            "config_files",
            "配置文件",
            Verdict::Skip,
            "未发现任何配置文件（首次运行会生成默认配置）",
            "",
        );
    }
    let bom_files: Vec<String> = probed
        .iter()
        .filter(|(_, bom)| *bom)
        .map(|(p, _)| p.display().to_string())
        .collect();
    let evidence = format!(
        "已检查 {} 份：{}",
        probed.len(),
        probed
            .iter()
            .map(|(p, bom)| format!(
                "{}{}",
                p.file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| p.display().to_string()),
                if *bom { "(含 BOM)" } else { "" }
            ))
            .collect::<Vec<_>>()
            .join(", ")
    );
    if bom_files.is_empty() {
        Check::new(
            "config_files",
            "配置文件",
            Verdict::Pass,
            "文件均可解析（无 BOM）",
            evidence,
        )
    } else {
        Check::new(
            "config_files",
            "配置文件",
            Verdict::Warn,
            format!("{} 份文件带 UTF-8 BOM（已容忍读取）", bom_files.len()),
            format!("{evidence}；具体文件: {}", bom_files.join(" | ")),
        )
        .with_fix("本版本读取时已剥离 BOM；建议用无 BOM 编辑器另存，避免其它工具链再踩")
    }
}

fn config_file_candidates() -> Vec<PathBuf> {
    let config_dir = Config::config_dir();
    let mut out = vec![
        Config::config_path(),
        config_dir.join(".env"),
        config_dir.join("models.json"),
        config_dir.join("custom_providers.json"),
    ];
    if let Some(home) = dirs::home_dir() {
        out.push(home.join(".opensquilla").join("config.toml"));
    }
    out
}

fn starts_with_bom(path: &Path) -> bool {
    use std::io::Read;
    let Ok(mut file) = std::fs::File::open(path) else {
        return false;
    };
    let mut head = [0u8; 3];
    match file.read_exact(&mut head) {
        Ok(()) => head == [0xEF, 0xBB, 0xBF],
        Err(_) => false,
    }
}

fn check_provider(target: &Target) -> Check {
    if target.provider.trim().is_empty() {
        return Check::new(
            "provider",
            "服务商",
            Verdict::Fail,
            "provider 为空",
            "models.json active 与 config.yaml 都未给出 provider",
        )
        .with_fix("设置 provider（如 deepseek / custom / customcp_<id>）");
    }
    if is_known_provider(&target.provider) {
        let custom = target
            .provider
            .trim()
            .to_ascii_lowercase()
            .starts_with(CUSTOM_PROVIDER_ID_PREFIX);
        Check::new(
            "provider",
            "服务商",
            Verdict::Pass,
            if custom {
                format!("{} 是本仓自定义服务商（按 custom 协议）", target.provider)
            } else {
                format!("{} 已在注册表", target.provider)
            },
            format!(
                "注册表共 {} 个已知 id；{}",
                KNOWN_PROVIDER_IDS.len(),
                target
                    .profile_id
                    .as_deref()
                    .map(|id| format!("active 档案 {id}"))
                    .unwrap_or_else(|| "无 models.json active 档案，取 config.yaml".to_string())
            ),
        )
    } else {
        Check::new(
            "provider",
            "服务商",
            Verdict::Fail,
            format!(
                "{} 不在注册表：Python 侧车会抛 UnknownProviderError，回合挂死",
                target.provider
            ),
            format!("已知 id: {}", KNOWN_PROVIDER_IDS.join(", ")),
        )
        .with_fix(format!(
            "把 provider 改成 custom（OpenAI 兼容）或注册表内 id；本仓自定义服务商请用 {}<id>",
            CUSTOM_PROVIDER_ID_PREFIX
        ))
    }
}

fn check_base_url(target: &Target) -> Check {
    let base = target.base_url.trim();
    if base.is_empty() {
        return Check::new(
            "base_url",
            "接入地址",
            Verdict::Fail,
            "base_url 为空",
            "没有地址就没有请求可发",
        )
        .with_fix("在档案或 config.yaml 的 model.base_url 填服务商地址");
    }
    if !(base.starts_with("http://") || base.starts_with("https://")) {
        return Check::new(
            "base_url",
            "接入地址",
            Verdict::Fail,
            "base_url 不是 http(s) 地址",
            base.to_string(),
        )
        .with_fix("补全协议头：在地址前加 http 或 https 前缀");
    }
    Check::new(
        "base_url",
        "接入地址",
        Verdict::Pass,
        base.to_string(),
        if is_loopback_url(base) {
            "本机回环端点（不经过外网）"
        } else {
            "公网端点"
        },
    )
}

fn is_loopback_url(url: &str) -> bool {
    let rest = url
        .trim_start_matches("https://")
        .trim_start_matches("http://");
    let host = rest
        .split('/')
        .next()
        .unwrap_or("")
        .rsplit_once(':')
        .map_or(rest.split('/').next().unwrap_or(""), |(h, _)| h);
    let host = host
        .trim_start_matches('[')
        .split(']')
        .next()
        .unwrap_or(host);
    matches!(host, "127.0.0.1" | "localhost" | "::1") || host.starts_with("127.")
}

fn check_api_key(target: &Target) -> Check {
    let keyless = crate::model::byok::is_keyless_endpoint(&target.provider, &target.base_url);
    if target.key.trim().is_empty() {
        if keyless {
            return Check::new(
                "api_key",
                "密钥",
                Verdict::Pass,
                "本地端点免密钥",
                format!("provider={} base_url={}", target.provider, target.base_url),
            );
        }
        return Check::new(
            "api_key",
            "密钥",
            Verdict::Fail,
            "未配置密钥",
            format!(
                "provider={} 需要密钥，但槽位 {} 为空",
                target.provider, target.key_source
            ),
        )
        .with_fix("写入 ~/.marguerite/.env 的对应槽位，或设置环境变量 MARGUERITE_API_KEY");
    }
    Check::new(
        "api_key",
        "密钥",
        Verdict::Pass,
        target.mask(),
        format!("槽位 {}", target.key_source),
    )
}

struct ListEvidence {
    status: u16,
    ids: Vec<String>,
    summary: String,
}

struct ListFailure {
    key_check: Check,
    evidence: String,
}

/// `GET {base}/models`：同时回答「密钥有效吗」与「上游有哪些模型」。
async fn fetch_model_list(
    client: &reqwest::Client,
    target: &Target,
) -> Result<ListEvidence, ListFailure> {
    let url = join_url(&target.base_url, "models");
    let request = auth_request(client.get(&url), target);
    let started = Instant::now();
    let response = match request.send().await {
        Ok(r) => r,
        Err(e) => {
            return Err(ListFailure {
                key_check: Check::new(
                    "key_validity",
                    "密钥有效性",
                    Verdict::Warn,
                    "网络不可达，无法校验密钥",
                    format!("GET {url} 失败：{}", short_error(&e)),
                )
                .with_fix("检查网络/代理，或先离线确认地址"),
                evidence: format!("GET {url} 失败"),
            })
        }
    };
    let status = response.status().as_u16();
    let elapsed = started.elapsed().as_millis();
    let body = response.text().await.unwrap_or_default();
    let ids = parse_model_ids(&body);

    if (200..300).contains(&status) {
        return Ok(ListEvidence {
            status,
            summary: format!(
                "GET {url} → HTTP {status}（{} ms），清单 {} 个模型",
                elapsed,
                ids.len()
            ),
            ids,
        });
    }

    let failure_check = if status == 402 {
        Check::new(
            "key_validity",
            "密钥有效性",
            Verdict::Fail,
            "上游返回 402：账户余额不足，任何对话都会失败",
            format!("GET {url} → HTTP 402；{}", body_excerpt(&body)),
        )
        .with_fix("给该账户充值，或换到有余额的线路（本机 127.0.0.1:8092 实测可用）")
    } else if status == 401 || status == 403 {
        Check::new(
            "key_validity",
            "密钥有效性",
            Verdict::Fail,
            format!("密钥被拒（HTTP {status}）"),
            format!("GET {url} → HTTP {status}；{}", body_excerpt(&body)),
        )
        .with_fix("更新该 provider 的密钥")
    } else if status == 404 {
        Check::new(
            "key_validity",
            "密钥有效性",
            Verdict::Warn,
            "该端点没有 /models 接口，无法校验密钥",
            format!("GET {url} → HTTP 404；{}", body_excerpt(&body)),
        )
    } else {
        Check::new(
            "key_validity",
            "密钥有效性",
            Verdict::Warn,
            format!("上游返回 HTTP {status}，结论未定"),
            format!("GET {url} → HTTP {status}；{}", body_excerpt(&body)),
        )
    };
    Err(ListFailure {
        key_check: failure_check,
        evidence: format!("GET {url} → HTTP {status}；{}", body_excerpt(&body)),
    })
}

fn parse_model_ids(body: &str) -> Vec<String> {
    let Ok(value) = serde_json::from_str::<Value>(body) else {
        return Vec::new();
    };
    let Some(items) = value.get("data").and_then(Value::as_array) else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            item.get("id")
                .or_else(|| item.get("name"))
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .collect()
}

/// 模型名归一化：忽略大小写与 `-_. ` 分隔符。
///
/// 实测必要性：本机 8092 的清单写 `DeepSeek-V4-Flash`，而配置里是
/// `deepseek-v4-flash`，严格比较会误判成「不存在」。
fn normalize_model_id(id: &str) -> String {
    id.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

fn check_model_exists(target: &Target, ids: &[String], status: u16) -> Check {
    if ids.is_empty() {
        return Check::new(
            "model_exists",
            "模型名存在性",
            Verdict::Warn,
            "清单为空，无法判定",
            format!("GET /models → HTTP {status} 但未返回 data[].id"),
        );
    }
    let wanted = normalize_model_id(&target.model);
    let hit = ids.iter().find(|id| normalize_model_id(id) == wanted);
    if let Some(actual) = hit {
        return Check::new(
            "model_exists",
            "模型名存在性",
            Verdict::Pass,
            format!("{} 存在于上游清单", target.model),
            if actual != &target.model {
                format!("清单中的规范写法是 {actual}（大小写不同，已归一化匹配）")
            } else {
                format!("命中 {}", actual)
            },
        );
    }
    let mut sample: Vec<&str> = ids.iter().map(String::as_str).take(12).collect();
    sample.sort_unstable();
    Check::new(
        "model_exists",
        "模型名存在性",
        Verdict::Fail,
        format!(
            "{} 不在上游清单：请求会以 400 Model Not Exist 失败（充值也救不了）",
            target.model
        ),
        format!("清单 {} 个模型，示例: {}", ids.len(), sample.join(", ")),
    )
    .with_fix(format!(
        "把模型名改成清单中真实存在的 id（实测可用：{}）",
        sample.first().copied().unwrap_or("<无>")
    ))
}

async fn check_live_request(client: &reqwest::Client, target: &Target) -> Check {
    if target.base_url.trim().is_empty() || target.model.trim().is_empty() {
        return Check::new(
            "live_request",
            "真实发一次请求",
            Verdict::Skip,
            "缺少 base_url 或模型名",
            "",
        );
    }
    if crate::model::provider_protocol::is_anthropic_family(&target.provider) {
        return Check::new(
            "live_request",
            "真实发一次请求",
            Verdict::Skip,
            "Anthropic Messages 协议不在本次探测范围（/models 已校验密钥）",
            format!("provider={}", target.provider),
        );
    }
    let url = join_url(&target.base_url, "chat/completions");
    let body = json!({
        "model": target.model,
        "messages": [{ "role": "user", "content": "ping" }],
        "max_tokens": 1,
        "stream": false,
        "temperature": 0.0,
    });
    let request = auth_request(client.post(&url), target).json(&body);
    let started = Instant::now();
    let response = match request.send().await {
        Ok(r) => r,
        Err(e) => {
            return Check::new(
                "live_request",
                "真实发一次请求",
                Verdict::Warn,
                "请求未发出（网络层失败）",
                format!("POST {url} 失败：{}", short_error(&e)),
            )
            .with_fix("检查网络 / 代理 / 端口");
        }
    };
    let status = response.status().as_u16();
    let elapsed = started.elapsed().as_millis();
    let raw = response.text().await.unwrap_or_default();
    let body_text = body_excerpt(&raw);
    match status {
        200..=299 => {
            let usage = serde_json::from_str::<Value>(&raw)
                .ok()
                .and_then(|v| v.get("usage").cloned())
                .map(|u| u.to_string())
                .unwrap_or_else(|| "无 usage 字段".to_string());
            Check::new(
                "live_request",
                "真实发一次请求",
                Verdict::Pass,
                format!("上游返回 HTTP {status}（{elapsed} ms）"),
                format!("POST {url} model={} → {usage}", target.model),
            )
        }
        400 if looks_like_unknown_model(&raw) => Check::new(
            "live_request",
            "真实发一次请求",
            Verdict::Fail,
            "上游明确拒绝：模型不存在",
            format!("POST {url} → HTTP 400；{body_text}"),
        )
        .with_fix("换成上游真实存在的模型 id"),
        400 => Check::new(
            "live_request",
            "真实发一次请求",
            Verdict::Fail,
            "请求被上游判为非法（HTTP 400）",
            format!("POST {url} → HTTP 400；{body_text}"),
        )
        .with_fix("按上游报文修正请求参数（模型/协议/字段）"),
        401 | 403 => Check::new(
            "live_request",
            "真实发一次请求",
            Verdict::Fail,
            format!("鉴权失败（HTTP {status}）"),
            format!("POST {url} → HTTP {status}；{body_text}"),
        )
        .with_fix("更新密钥"),
        402 => Check::new(
            "live_request",
            "真实发一次请求",
            Verdict::Fail,
            "余额不足（HTTP 402）：所有对话都会失败",
            format!("POST {url} → HTTP 402；{body_text}"),
        )
        .with_fix("充值，或换到有余额的线路"),
        404 => Check::new(
            "live_request",
            "真实发一次请求",
            Verdict::Fail,
            "接口不存在（HTTP 404）：base_url 或协议不对",
            format!("POST {url} → HTTP 404；{body_text}"),
        )
        .with_fix("确认 base_url 是否包含正确的 API 前缀（如 /v1）"),
        429 => Check::new(
            "live_request",
            "真实发一次请求",
            Verdict::Warn,
            "触发限流（HTTP 429），配置本身可用",
            format!("POST {url} → HTTP 429；{body_text}"),
        ),
        _ => Check::new(
            "live_request",
            "真实发一次请求",
            Verdict::Warn,
            format!("上游返回 HTTP {status}，结论未定"),
            format!("POST {url} → HTTP {status}；{body_text}"),
        ),
    }
}

fn looks_like_unknown_model(body: &str) -> bool {
    let lower = body.to_ascii_lowercase();
    lower.contains("model not exist")
        || lower.contains("model_not_found")
        || lower.contains("does not exist")
        || lower.contains("invalid model")
        || (lower.contains("model") && lower.contains("not found"))
}

fn check_context(target: &Target) -> Check {
    if target.context_window == 0 {
        return Check::new(
            "context_window",
            "上下文窗口",
            Verdict::Fail,
            "生效窗口为 0：任何请求都会被本地预算拒绝",
            format!("来源：{}", target.context_source),
        )
        .with_fix("在档案里声明 capability.context.default_tokens（建议 ≥ 65536）");
    }
    if target.context_window < REQUIRED_CONTEXT_TOKENS {
        return Check::new(
            "context_window",
            "上下文窗口",
            Verdict::Fail,
            format!(
                "窗口 {} < {}：系统提示+工具面已占 9.6–14.8k，请求会在本地被拒",
                target.context_window, REQUIRED_CONTEXT_TOKENS
            ),
            format!("来源：{}", target.context_source),
        )
        .with_fix("把窗口调到 ≥ 32768（实测 8192 会让每条消息都被本地拒发）");
    }
    Check::new(
        "context_window",
        "上下文窗口",
        Verdict::Pass,
        format!("{} token", target.context_window),
        format!("来源：{}", target.context_source),
    )
}

fn check_audit_flood(_config: &Config) -> Check {
    let path = Config::data_dir().join("audit.db");
    if !path.is_file() {
        return Check::new(
            "audit_flood",
            "网关未授权重连",
            Verdict::Skip,
            "无审计库，无法统计",
            path.display().to_string(),
        );
    }
    let Ok(conn) =
        rusqlite::Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
    else {
        return Check::new(
            "audit_flood",
            "网关未授权重连",
            Verdict::Warn,
            "审计库被占用，未统计",
            path.display().to_string(),
        );
    };
    let count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM audit_log WHERE method='ws.connect' AND result='unauthorized'",
            [],
            |row| row.get(0),
        )
        .unwrap_or(0);
    if count == 0 {
        return Check::new(
            "audit_flood",
            "网关未授权重连",
            Verdict::Pass,
            "无未授权握手记录",
            "audit_log: 0 行 ws.connect/unauthorized",
        );
    }
    let verdict = if count >= 1_000 {
        Verdict::Warn
    } else {
        Verdict::Pass
    };
    Check::new(
        "audit_flood",
        "网关未授权重连",
        verdict,
        if verdict == Verdict::Warn {
            format!("累计 {count} 次未授权握手：前端在无退避地重连")
        } else {
            format!("{count} 次未授权握手（量级正常）")
        },
        "audit_log: SELECT COUNT(*) WHERE method='ws.connect' AND result='unauthorized'",
    )
    .with_fix(if verdict == Verdict::Warn {
        "本版本已对审计写入做 60s 去重；前端重连根因在 webui rpc.ts 的 immediate 重连"
    } else {
        ""
    })
}

fn join_url(base: &str, suffix: &str) -> String {
    format!(
        "{}/{}",
        base.trim_end_matches('/'),
        suffix.trim_start_matches('/')
    )
}

fn auth_request(builder: reqwest::RequestBuilder, target: &Target) -> reqwest::RequestBuilder {
    if target.key.trim().is_empty() {
        return builder;
    }
    // 与运行时同一条规则（`LLMClient` 的 `anthropic_auth()`）：官方与腾讯 TokenHub 用
    // `x-api-key`，MiniMax / Kimi 等兼容网关用 Bearer。体检若用错鉴权头，会把「配置正确」
    // 误报成 401 —— 比不检查更糟。
    if crate::model::provider_protocol::is_anthropic_family(&target.provider) {
        let provider =
            crate::model::provider_protocol::provider_for_id(&target.provider, &target.base_url);
        if provider.anthropic_auth() == crate::model::llm::AnthropicAuth::XApiKey {
            return builder.header("x-api-key", target.key.trim());
        }
    }
    builder.bearer_auth(target.key.trim())
}

fn body_excerpt(body: &str) -> String {
    let cleaned = body.trim().replace('\n', " ");
    cleaned.chars().take(320).collect()
}

fn short_error(error: &reqwest::Error) -> String {
    if error.is_timeout() {
        "超时".to_string()
    } else if error.is_connect() {
        format!("连接失败：{error}")
    } else {
        error.to_string()
    }
}

// MAGIC-NUMBERS: 以下常量替代原先散落在调用点的裸数字。
/// 模型预检的探测超时（秒）。
const PREFLIGHT_TIMEOUT_SECS: u64 = 25;

#[cfg(test)]
mod tests {
    use super::*;

    fn target(provider: &str, model: &str, base: &str, key: &str) -> Target {
        Target {
            provider: provider.into(),
            model: model.into(),
            base_url: base.into(),
            profile_id: Some("p".into()),
            key: key.into(),
            key_source: "TEST".into(),
            context_window: 65_536,
            context_source: "测试",
        }
    }

    #[test]
    fn unknown_provider_is_a_blocker_with_actionable_fix() {
        let check = check_provider(&target(
            "trae",
            "glm-5.3-flash",
            "http://127.0.0.1:8092/v1",
            "k",
        ));
        assert_eq!(check.verdict, Verdict::Fail);
        assert!(
            check.detail.contains("UnknownProviderError"),
            "{}",
            check.detail
        );
        assert!(check.fix.contains("custom"), "{}", check.fix);
    }

    #[test]
    fn customcp_prefix_is_accepted_as_custom_provider() {
        for id in ["customcp_trae", "customcp_trae_anthropic", "CUSTOMCP_X"] {
            assert!(is_known_provider(id), "{id}");
        }
        let check = check_provider(&target(
            "customcp_trae",
            "glm-5.3-flash",
            "http://127.0.0.1:8092/v1",
            "k",
        ));
        assert_eq!(check.verdict, Verdict::Pass);
    }

    #[test]
    fn registry_ids_are_accepted() {
        for id in ["deepseek", "openai", "custom", "anthropic", "tokenrhythm"] {
            assert!(is_known_provider(id), "{id}");
        }
        assert!(!is_known_provider("trae"));
    }

    #[test]
    fn model_name_matching_ignores_case_and_separators() {
        assert_eq!(
            normalize_model_id("DeepSeek-V4-Flash"),
            normalize_model_id("deepseek-v4-flash")
        );
        assert_eq!(
            normalize_model_id("glm-5.3-flash"),
            normalize_model_id("GLM_5_3_Flash")
        );
        let ids = vec!["DeepSeek-V4-Flash".to_string(), "glm-5.3-flash".to_string()];
        let check = check_model_exists(
            &target("custom", "deepseek-v4-flash", "http://x/v1", "k"),
            &ids,
            200,
        );
        assert_eq!(check.verdict, Verdict::Pass, "{}", check.detail);
    }

    #[test]
    fn absent_model_is_a_blocker_naming_real_alternatives() {
        let ids = vec!["deepseek-flash".to_string(), "deepseek-v4-pro".to_string()];
        let check = check_model_exists(
            &target(
                "deepseek",
                "deepseek-v4-flash",
                "https://api.deepseek.com",
                "k",
            ),
            &ids,
            200,
        );
        assert_eq!(check.verdict, Verdict::Fail);
        assert!(check.detail.contains("Model Not Exist"), "{}", check.detail);
        assert!(
            check.evidence.contains("deepseek-flash"),
            "{}",
            check.evidence
        );
    }

    #[test]
    fn empty_window_and_8192_are_blockers() {
        let mut t = target("custom", "glm-5.3-flash", "http://127.0.0.1:8092/v1", "k");
        t.context_window = 8192;
        let check = check_context(&t);
        assert_eq!(check.verdict, Verdict::Fail);
        assert!(
            check.detail.contains("8192") || check.detail.contains("8"),
            "{}",
            check.detail
        );
        t.context_window = 0;
        assert_eq!(check_context(&t).verdict, Verdict::Fail);
        t.context_window = REQUIRED_CONTEXT_TOKENS;
        assert_eq!(check_context(&t).verdict, Verdict::Pass);
    }

    #[test]
    fn loopback_detection_covers_ports_and_paths() {
        assert!(is_loopback_url("http://127.0.0.1:8092/v1"));
        assert!(is_loopback_url("http://localhost:11434"));
        assert!(!is_loopback_url("https://api.deepseek.com"));
    }

    #[test]
    fn report_is_unusable_when_any_blocker_exists() {
        let mut checks = vec![check_provider(&target(
            "trae",
            "glm-5.3-flash",
            "http://127.0.0.1:8092/v1",
            "k",
        ))];
        checks.push(Check::new("base_url", "接入地址", Verdict::Pass, "ok", ""));
        let report = finish(
            target("trae", "glm-5.3-flash", "http://127.0.0.1:8092/v1", "k"),
            checks,
        );
        assert!(!report.usable);
        assert_eq!(report.blockers(), 1);
        assert!(report.summary.contains("不可用"), "{}", report.summary);
    }

    #[test]
    fn render_contains_verdicts_and_no_secret() {
        let report = Report {
            provider: "customcp_trae".into(),
            model: "glm-5.3-flash".into(),
            base_url: "http://127.0.0.1:8092/v1".into(),
            usable: true,
            checks: vec![Check::new(
                "provider",
                "服务商",
                Verdict::Pass,
                "ok",
                "evidence",
            )],
            summary: "可用：逐项通过".into(),
        };
        let text = report.render();
        assert!(text.contains("PASS"), "{text}");
        assert!(text.contains("可用"), "{text}");
        assert!(!text.contains("sk-"), "{text}");
    }

    #[test]
    fn body_excerpt_is_bounded() {
        let long = "x".repeat(2000);
        assert!(body_excerpt(&long).chars().count() <= 320);
    }
}
