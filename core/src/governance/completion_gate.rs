//! 完成门禁（Completion Gate）—— 防止 agent「声称完成但实际未完成 / 产出未经验证」。
//!
//! 这是对标 标准 AI 助手 的「Exclusive」差异化能力：**执行前过宪法（PlanGate），
//! 产出后再验真伪（CompletionGate）**，形成完整的治理闭环。
//!
//! 与 `completion_gate.py`（nexustar-api 参考）对齐的四道检查：
//! 1. 反幻觉验证（Verification）—— 完成判据须客观通过，否则标为幻觉
//! 2. 产出物 / 结果非空（Artifacts）—— 空结果 / 过短结果阻断
//! 3. 时间压力检测（Time Pressure）—— 执行时间远低于预估最小时间 → 可疑草率完成
//! 4. 敷衍话术检测（Placation）—— 声称完成但无实质内容
//!
//! 设计原则：纯逻辑、零网络依赖；文件校验复用 `tools::fs_path::safe_resolve` 防路径逃逸，
//! 命令校验复用 `security::exec::sandboxed_exec` + `CommandGuard`。Shell 执行通过
//! `ShellRunner` trait 注入，离线单测用 `MockShellRunner`，运行时用 `RealShellRunner`。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::proc::SilentCommand;
use crate::security::command_guard::CommandGuard;
use crate::tools::fs_path::safe_resolve;

/// 单次判据验证状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VerificationStatus {
    Passed,
    Failed,
    Skipped,
    Error,
}

/// 单次判据的验证结果。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VerificationOutcome {
    pub status: VerificationStatus,
    pub checker: String,
    pub message: String,
    pub evidence: HashMap<String, String>,
}

/// 失败归因（A2）：把「验证失败」拆成「谁的错」，但**不改变阻断结论**。
///
/// 这里刻意只做归因、不做黄灯放行：玛格丽特的铁律是「无新鲜验证证据不得声称完成」，
/// 归因的价值是让用户和上层编排知道该修代码、修环境，还是重跑，而不是给放行找理由。
/// 黄灯出口要等归因数据在真实会话里攒够误判样本后再单独开（第二批）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FailureAttribution {
    /// 我方产物/代码失败：文件缺失、内容不足、哈希不匹配。
    OwnedFailure,
    /// 运行器/复核链未就绪：权限拒绝、工件不可读、复核者返回空证据。
    ToolInvocationFailure,
    /// 没有可复核的测试基建/材料（没有可重放命令或工件）。
    NoTestInfra,
    /// 超时：什么都没证明，不能算通过也不能算代码失败。
    Timeout,
}

impl FailureAttribution {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::OwnedFailure => "owned_failure",
            Self::ToolInvocationFailure => "tool_invocation_failure",
            Self::NoTestInfra => "no_test_infra",
            Self::Timeout => "timeout",
        }
    }

    /// 面向人的中文短语（写进用户可见的阻断说明）。
    pub fn label(self) -> &'static str {
        match self {
            Self::OwnedFailure => "代码/产物侧失败",
            Self::ToolInvocationFailure => "工具或依赖未就绪",
            Self::NoTestInfra => "缺少测试基建",
            Self::Timeout => "验证超时",
        }
    }
}

/// 从复核失败原因里识别归因特征（见 [`FailureAttribution`]）。
///
/// 这是 A2 的第一条生产接线：`team::bridge` 在独立复核未通过时调用本函数，
/// 把「超时 / 无材料 / 工件不可读 / 哈希不匹配」区分开记进结构化日志。
/// 未知原因一律落到 `OwnedFailure`——fail-closed，不把不确定当环境问题。
pub fn attribute_review_failure(reason: &str) -> FailureAttribution {
    if reason == "timeout" {
        return FailureAttribution::Timeout;
    }
    if reason == "no_verifiable_material" || reason == "no_artifacts_to_replay" {
        return FailureAttribution::NoTestInfra;
    }
    if reason == "empty_review_evidence" || reason.contains("不可读") {
        return FailureAttribution::ToolInvocationFailure;
    }
    FailureAttribution::OwnedFailure
}

/// 一组完成判据的验证汇总。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VerificationSummary {
    /// 全部有效判据是否通过
    pub all_passed: bool,
    /// 是否检测到「声称完成但验证失败」的幻觉
    pub is_hallucination: bool,
    pub summary: String,
    pub results: Vec<VerificationOutcome>,
}

impl VerificationSummary {
    /// 三态计数（只读，不给结构体加字段，避免破坏既有 struct 字面量构造）。
    /// `unverified` = 结果为 Skipped/Error 的数量；`results` 为空时本次汇总自身
    /// 记 1 项 UNVERIFIED —— 没有任何有效证据不能冒充 PASS。
    pub fn passed(&self) -> usize {
        self.results
            .iter()
            .filter(|r| matches!(r.status, VerificationStatus::Passed))
            .count()
    }

    pub fn failed(&self) -> usize {
        self.results
            .iter()
            .filter(|r| matches!(r.status, VerificationStatus::Failed))
            .count()
    }

    pub fn unverified(&self) -> usize {
        if self.results.is_empty() {
            return 1;
        }
        self.results
            .iter()
            .filter(|r| {
                matches!(r.status, VerificationStatus::Skipped | VerificationStatus::Error)
            })
            .count()
    }
}

/// 自定义判据验证器（可注入，便于离线测试）。
pub trait CriterionVerifier: Send + Sync {
    fn verify(&self, ctx: &VerificationCtx) -> VerificationOutcome;
}

/// 判据验证上下文：工作区根 + 可注入的 shell 执行器。
pub struct VerificationCtx {
    pub workspace: PathBuf,
    pub shell: Arc<dyn ShellRunner>,
}

/// 命令执行器抽象（便于离线注入）。
pub trait ShellRunner: Send + Sync {
    /// 返回 (是否成功, 合并的输出文本)
    fn run(&self, cmd: &str) -> (bool, String);
}

/// 运行时真实执行器：同步子进程 + `CommandGuard` 静态拦截（测试走 MockShellRunner）。
pub struct RealShellRunner;
impl ShellRunner for RealShellRunner {
    fn run(&self, cmd: &str) -> (bool, String) {
        let guard = CommandGuard::new();
        if let Err(e) = guard.check(cmd) {
            return (false, format!("command blocked by guard: {e}"));
        }
        let (shell, flag) = if cfg!(windows) {
            ("cmd", "/C")
        } else {
            ("sh", "-c")
        };
        match std::process::Command::new(shell)
            .silent()
            .arg(flag)
            .arg(cmd)
            .output()
        {
            Ok(out) => {
                let stdout = String::from_utf8_lossy(&out.stdout).to_string();
                let stderr = String::from_utf8_lossy(&out.stderr).to_string();
                (out.status.success(), format!("{stdout}{stderr}"))
            }
            Err(e) => (false, format!("execution error: {e}")),
        }
    }
}

/// 完成判据：可验证的客观完成条件。
pub enum Criterion {
    /// 文件必须存在（路径相对工作区，经 safe_resolve 防逃逸）
    FileExists(String),
    /// 文件必须包含指定内容至少 min_count 次
    FileContains {
        path: String,
        content: String,
        min_count: usize,
    },
    /// 命令必须返回 0（经命令护栏）
    CommandSucceeds(String),
    /// 自定义验证器
    Custom(Box<dyn CriterionVerifier>),
}

/// 完成门禁阻断原因。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BlockReason {
    VerificationFailed,
    VerificationMissing,
    TimePressure,
    PlacationDetected,
    EmptyResult,
    /// 契约声明的必需产物未落盘或为空（P1-2：杜绝「声称完成却无产物」）。
    MissingArtifact,
}

impl BlockReason {
    /// 面向人的中文短语。
    ///
    /// 存在的理由很具体：完成门禁的拦截理由现在会写进**用户可见的正文**，
    /// 如果直接 `{:?}` 就会露出 `VerificationFailed` 这种枚举名 —— 用户看不懂，
    /// 也就等于没告诉他为什么被拦。
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::VerificationFailed => "声称的产物未通过核验",
            Self::VerificationMissing => "声称的产物无法核验",
            Self::TimePressure => "耗时远低于合理下限",
            Self::PlacationDetected => "疑似敷衍话术",
            Self::EmptyResult => "产出为空",
            Self::MissingArtifact => "必需产物未落盘",
        }
    }
}

/// 必需产物核验报告（P1-2）：把「契约声明的交付物」逐一核验是否真实落盘且非空。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequiredArtifactsReport {
    /// 声明为必需的产物路径（原样）。
    pub required: Vec<String>,
    /// 已落盘且非空的产物。
    pub present: Vec<String>,
    /// 缺失（不存在 / 非文件 / 路径解析失败）的产物。
    pub missing: Vec<String>,
    /// 存在但为空的产物。
    pub empty: Vec<String>,
    /// 存在且非空、但容器格式非法（如纯文本伪装的 .pptx）的产物。
    pub invalid: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub errors: Vec<String>,
}

impl RequiredArtifactsReport {
    /// 全部必需产物均已落盘、非空且容器格式合法。
    pub fn all_ok(&self) -> bool {
        self.missing.is_empty() && self.empty.is_empty() && self.invalid.is_empty()
    }

    /// 把未通过的产物核验结果渲染成一行人读摘要（供日志与用户面错误文本）。
    pub fn human_summary(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if !self.missing.is_empty() {
            parts.push(format!("缺失 {} 项：{}", self.missing.len(), self.missing.join("、")));
        }
        if !self.empty.is_empty() {
            parts.push(format!("空文件 {} 项：{}", self.empty.len(), self.empty.join("、")));
        }
        if !self.invalid.is_empty() {
            parts.push(format!("容器格式非法 {} 项：{}", self.invalid.len(), self.invalid.join("、")));
        }
        parts.extend(self.errors.iter().cloned());
        if parts.is_empty() {
            return format!("全部 {} 项必需产物就绪", self.present.len());
        }
        parts.join("；")
    }
}

/// 完成门禁裁决结果。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompletionVerdict {
    pub allowed: bool,
    pub blocked_by: Vec<BlockReason>,
    pub warnings: Vec<String>,
    pub evidence: HashMap<String, String>,
}

impl CompletionVerdict {
    pub fn allowed() -> Self {
        Self {
            allowed: true,
            blocked_by: Vec::new(),
            warnings: Vec::new(),
            evidence: HashMap::new(),
        }
    }

    /// 「声明即实测」回显：把最近一次核验的**实测计数**渲染成一行可见文本。
    ///
    /// 存在的理由：模型写「全部通过」时引用的是记忆，不是本轮事实。这里只回显
    /// 门禁真正数过的 passed/failed/unverified，让用户（和模型自己）看到数字。
    /// 没跑过任何判据时返回 `None` —— 不拿「0 项」冒充「已验证」。
    pub fn verification_echo(&self) -> Option<String> {
        let passed = self.evidence.get("verification_passed_count")?.parse::<usize>().ok()?;
        let failed = self
            .evidence
            .get("verification_failed_count")
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(0);
        let unverified = self
            .evidence
            .get("verification_unverified_count")
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(0);
        if passed + failed + unverified == 0 {
            return None;
        }
        Some(format!(
            "实测：{passed} 项通过 / {failed} 项失败 / {unverified} 项未验证（来源：完成判据自动核验）"
        ))
    }
}

/// 一次完成声明的待检材料。
pub struct CompletionClaim<'a> {
    pub task_description: &'a str,
    pub execution_result: &'a str,
    pub artifacts: &'a [&'a str],
    /// 反幻觉验证汇总（如未执行验证则为 None）
    pub verification: Option<VerificationSummary>,
    /// 是否尝试过验证（未尝试则不因「缺失验证」阻断）
    pub verification_attempted: bool,
    /// 实际执行时长（秒），用于时间压力检测
    pub execution_duration: Option<f64>,
}

// ============================================================================
// 敷衍话术检测
// ============================================================================

/// 实质性产出关键词：输出含这些则不太可能是敷衍。
const SUBSTANCE_KEYWORDS: &[&str] = &[
    "def ",
    "class ",
    "import ",
    "function ",
    "const ",
    "export ",
    "git add",
    "git commit",
    "npm run",
    "cargo build",
    "python -m",
    "http://",
    "https://",
    "200 OK",
    "exit code 0",
    "```python",
    "```typescript",
    "```rust",
    "```json",
    "文件已写入",
    "端口",
    "PID",
    "进程",
];

/// 敷衍话术模式（声称完成但无实质内容支撑）。
const PLACATION_PATTERNS: &[(&str, &str)] = &[
    (
        r"已(?:经)?完成[^。\n]*(?:请|您|可以)(?:查看|测试|使用)",
        "声称完成后引导查看，但未提供产出物",
    ),
    (
        r"一切正常[^。\n]*(?:使用|测试|运行)",
        "声称一切正常但无验证证据",
    ),
    (
        r"(?:全部|所有)(?:功能|任务|代码)(?:已|都)(?:完成|实现|就绪)",
        "笼统声称全部完成但无具体产出",
    ),
    (
        r"已(?:为您|帮你)(?:完成|搞定|解决)[^。\n]*$",
        "口语化声称完成但无产出细节",
    ),
    (
        r"成功(?:创建|修改|删除|启动)[^。\n]*(?:！|。)\s*$",
        "声称成功操作但无验证",
    ),
    (
        r"(?:测试通过|验证通过)(?:[，。]\s*$|$)",
        "声称测试通过但无测试报告",
    ),
    (r"没有问题[^。\n]*可以(?:正常)?使用", "声称没问题但无验证"),
    (
        r"已(?:经)?修复[^。\n]*(?:问题|bug)[^。\n]*[。.]?$",
        "声称修复但无修复证据",
    ),
    (
        r"(?:全部|所有)(?:已|都)(?:就绪|OK|ok|Ok)",
        "简短声称全部就绪",
    ),
    (r"完成[了]?\s*[！。]\s*$", "极简完成声明，无任何细节"),
];

/// 敷衍检测器。
pub struct PlacationDetector {
    patterns: Vec<(regex::Regex, &'static str)>,
}

impl Default for PlacationDetector {
    fn default() -> Self {
        Self::new()
    }
}

impl PlacationDetector {
    pub fn new() -> Self {
        let patterns = PLACATION_PATTERNS
            .iter()
            .filter_map(|(p, desc)| {
                regex::RegexBuilder::new(p)
                    .case_insensitive(true)
                    .multi_line(true)
                    .build()
                    .ok()
                    .map(|re| (re, *desc))
            })
            .collect();
        Self { patterns }
    }

    /// 返回 (是否敷衍, 说明, 是否有实质内容)
    pub fn detect(&self, output: &str, has_artifacts: bool) -> (bool, String, bool) {
        if output.trim().is_empty() {
            return (false, "输出为空".into(), false);
        }
        let has_substance = SUBSTANCE_KEYWORDS.iter().any(|kw| output.contains(kw));
        let matched: Vec<&str> = self
            .patterns
            .iter()
            .filter(|(re, _)| re.is_match(output))
            .map(|(_, desc)| *desc)
            .collect();
        if matched.is_empty() {
            return (false, String::new(), has_substance);
        }
        if !has_substance && !has_artifacts {
            return (
                true,
                format!(
                    "检测到敷衍话术（{} 处），但输出中无实质性产出内容或产出文件",
                    matched.len()
                ),
                false,
            );
        }
        (
            false,
            format!(
                "检测到 {} 处完成话术，但输出中有实质内容（可能是正常完成报告）",
                matched.len()
            ),
            true,
        )
    }
}

// ============================================================================
// 时间压力检测
// ============================================================================

/// 任务类型预估最小执行时间（秒）。
///
/// 2026-10-24：不再只按关键词写死，而是先取**自适应预算**的任务档位给一个下限，
/// 再叠加动作关键词（同一档内「打包」显然比「改一行」久）。这样「一句话问答」
/// 不会被 5s 门槛误判，而「重构 + 验证」也不会被 3s 门槛放过。
fn estimate_min_time(task_description: &str) -> f64 {
    let desc = task_description.to_lowercase();
    let rules: &[(&[&str], f64)] = &[
        (&["编译", "compile", "build", "cargo"], 5.0),
        (&["打包", "package", "bundle", "nsis"], 10.0),
        (&["部署", "deploy", "启动服务", "start_server"], 8.0),
        (&["写", "write", "create", "创建"], 0.05),
        (&["编辑", "edit", "修改", "modify", "update"], 0.3),
        (&["测试", "test", "验证", "verify"], 5.0),
        (&["重构", "refactor", "重写"], 3.0),
        (&["api", "接口", "router"], 2.0),
        (&["修复", "fix", "bug", "补丁"], 2.0),
    ];
    let mut matched: f64 = 0.0;
    for (kws, t) in rules {
        if kws.iter().any(|kw| desc.contains(*kw)) {
            matched = matched.max(*t);
        }
    }
    // 档位下限：任务越重，「快得离谱」的嫌疑越大。
    let floor = match crate::agent::budget_policy::resolve(task_description, 0, 0).scale {
        crate::agent::budget_policy::TaskScale::Simple => 0.0,
        crate::agent::budget_policy::TaskScale::Standard => 1.0,
        crate::agent::budget_policy::TaskScale::Complex => 5.0,
        crate::agent::budget_policy::TaskScale::Deep => 15.0,
    };
    matched.max(floor)
}

/// 时间压力检测。
///
/// 关键改动：**有客观证据（产物 / 通过的验证）时不因「快」而阻断**。
/// 旧实现只看耗时，快速但真做完的任务会被判「草率完成」——那是最伤信任的
/// 假阳性。没有证据 + 明显低于预估，才视为可疑。
fn check_time_pressure(
    task_description: &str,
    duration: f64,
    has_evidence: bool,
) -> (bool, String) {
    let min_time = estimate_min_time(task_description);
    if min_time <= 0.0 {
        return (false, String::new());
    }
    if duration < min_time * SUSPICIOUS_DURATION_RATIO {
        if has_evidence {
            return (
                false,
                format!(
                    "任务执行时间 {}s 低于预估 {}s，但已有客观产物/验证证据，不判为草率完成",
                    duration, min_time
                ),
            );
        }
        return (
            true,
            format!(
                "任务执行时间 {}s 低于预估最小时间 {}s 的 50%，且无产物/验证证据，可能是时间压力导致的草率完成",
                duration, min_time
            ),
        );
    }
    if duration < min_time {
        return (
            false,
            format!("任务执行时间 {}s 低于预估最小时间 {}s", duration, min_time),
        );
    }
    (false, String::new())
}

// ============================================================================
// CompletionGate
// ============================================================================

/// 完成门禁：硬性阻断不合规的完成声明。
pub struct CompletionGate {
    placation: PlacationDetector,
}

impl Default for CompletionGate {
    fn default() -> Self {
        Self::new()
    }
}

impl CompletionGate {
    pub fn new() -> Self {
        Self {
            placation: PlacationDetector::new(),
        }
    }

    /// 验证一组完成判据（客观真伪）。
    pub fn verify_criteria(
        &self,
        criteria: &[Criterion],
        workspace: &Path,
        shell: &Arc<dyn ShellRunner>,
    ) -> VerificationSummary {
        let ctx = VerificationCtx {
            workspace: workspace.to_path_buf(),
            shell: shell.clone(),
        };
        let mut results = Vec::new();
        for c in criteria {
            results.push(self.verify_one(c, &ctx));
        }
        // 空判据不再早退为 all_passed=true：没有执行任何判据就是 UNVERIFIED，
        // 不是「跳过验证」更不是「通过」（§8：跳过 ≠ 通过）。
        let summary = VerificationSummary {
            all_passed: false,
            is_hallucination: false,
            summary: String::new(),
            results,
        };
        let (p, f, u) = (summary.passed(), summary.failed(), summary.unverified());
        VerificationSummary {
            all_passed: p > 0 && f == 0 && u == 0,
            is_hallucination: false, // 由调用方在检测到「声称完成但验证失败」时置位
            summary: format!("SUMMARY PASS={p} FAILED={f} UNVERIFIED={u}"),
            results: summary.results,
        }
    }

    fn verify_one(&self, c: &Criterion, ctx: &VerificationCtx) -> VerificationOutcome {
        match c {
            Criterion::FileExists(p) => {
                let resolved = safe_resolve(&ctx.workspace, p);
                match resolved {
                    Ok(path) => {
                        let exists = path.exists();
                        let error = if exists {
                            crate::tools::ooxml::validate_office_container(&path).err()
                        } else {
                            None
                        };
                        VerificationOutcome {
                            status: if exists && error.is_none() {
                                VerificationStatus::Passed
                            } else {
                                VerificationStatus::Failed
                            },
                            checker: "file_exists".into(),
                            message: match error {
                                Some(reason) => format!("{} 容器校验失败: {reason}", path.display()),
                                None if exists => format!("文件存在: {}", path.display()),
                                None => format!("文件不存在: {}", path.display()),
                            },
                            evidence: HashMap::from([
                                ("path".into(), path.display().to_string()),
                                ("exists".into(), exists.to_string()),
                            ]),
                        }
                    }
                    Err(e) => VerificationOutcome {
                        status: VerificationStatus::Error,
                        checker: "file_exists".into(),
                        message: format!("路径解析失败: {e}"),
                        evidence: HashMap::from([("error".into(), e.to_string())]),
                    },
                }
            }
            Criterion::FileContains {
                path,
                content,
                min_count,
            } => {
                let resolved = safe_resolve(&ctx.workspace, path);
                match resolved {
                    Ok(p) => {
                        if !p.exists() {
                            return VerificationOutcome {
                                status: VerificationStatus::Failed,
                                checker: "file_contains".into(),
                                message: format!("文件不存在: {}", p.display()),
                                evidence: HashMap::from([("path".into(), p.display().to_string())]),
                            };
                        }
                        match std::fs::read_to_string(&p) {
                            Ok(text) => {
                                let count = text.matches(content).count();
                                let ok = count >= *min_count;
                                VerificationOutcome {
                                    status: if ok {
                                        VerificationStatus::Passed
                                    } else {
                                        VerificationStatus::Failed
                                    },
                                    checker: "file_contains".into(),
                                    message: format!(
                                        "文件包含「{}」{} 次{}",
                                        content,
                                        count,
                                        if ok { "（满足）" } else { "（不足）" }
                                    ),
                                    evidence: HashMap::from([
                                        ("path".into(), p.display().to_string()),
                                        ("expected".into(), content.clone()),
                                        ("actual_count".into(), count.to_string()),
                                        ("min_count".into(), min_count.to_string()),
                                    ]),
                                }
                            }
                            Err(e) => {
                                // 归因只写证据：权限类读失败是环境问题，其余读失败
                                // （编码/IO）仍按产物侧处理，status 不变、仍然阻断。
                                let attribution =
                                    if e.kind() == std::io::ErrorKind::PermissionDenied {
                                        FailureAttribution::ToolInvocationFailure
                                    } else {
                                        FailureAttribution::OwnedFailure
                                    };
                                VerificationOutcome {
                                    status: VerificationStatus::Error,
                                    checker: "file_contains".into(),
                                    message: format!("读取失败: {e}"),
                                    evidence: HashMap::from([
                                        ("error".into(), e.to_string()),
                                        (
                                            "attribution".into(),
                                            attribution.as_str().to_string(),
                                        ),
                                    ]),
                                }
                            }
                        }
                    }
                    Err(e) => VerificationOutcome {
                        status: VerificationStatus::Error,
                        checker: "file_contains".into(),
                        message: format!("路径解析失败: {e}"),
                        evidence: HashMap::from([("error".into(), e.to_string())]),
                    },
                }
            }
            Criterion::CommandSucceeds(cmd) => {
                let (ok, out) = ctx.shell.run(cmd);
                VerificationOutcome {
                    status: if ok {
                        VerificationStatus::Passed
                    } else {
                        VerificationStatus::Failed
                    },
                    checker: "command_succeeds".into(),
                    message: format!("命令返回{}", if ok { "成功" } else { "失败" }),
                    evidence: HashMap::from([
                        ("command".into(), cmd.clone()),
                        ("output".into(), out.chars().take(500).collect()),
                    ]),
                }
            }
            Criterion::Custom(v) => v.verify(ctx),
        }
    }

    /// 完成门禁检查（四道检查）。任何一项阻断 → allowed=false。
    pub fn check_completion(&self, claim: CompletionClaim) -> CompletionVerdict {
        let mut blocked_by = Vec::new();
        let mut warnings = Vec::new();
        let mut evidence = HashMap::new();

        // ---- 检查 1：反幻觉验证 ----
        if let Some(v) = &claim.verification {
            // 实测计数必须先落证据，供 `verification_echo` 回显（声明即实测）：
            // 无论通过与否都记，避免「只在失败时才有数字」。
            evidence.insert("verification_passed_count".into(), v.passed().to_string());
            evidence.insert("verification_failed_count".into(), v.failed().to_string());
            evidence.insert(
                "verification_unverified_count".into(),
                v.unverified().to_string(),
            );
            // A2 失败归因汇总：只解释「谁的错」，不改变 allowed。
            // 黄灯出口不在这里开——归因数据先攒误判样本，放行策略另批单开。
            let mut attributed: std::collections::BTreeMap<String, usize> =
                std::collections::BTreeMap::new();
            for r in v.results.iter().filter(|r| {
                matches!(
                    r.status,
                    VerificationStatus::Failed | VerificationStatus::Error
                )
            }) {
                let attr = r
                    .evidence
                    .get("attribution")
                    .cloned()
                    .unwrap_or_else(|| FailureAttribution::OwnedFailure.as_str().to_string());
                *attributed.entry(attr).or_default() += 1;
            }
            for (key, count) in &attributed {
                evidence.insert(format!("failure_attribution_{key}"), count.to_string());
            }
            if !attributed.is_empty() {
                let mut parts: Vec<String> = attributed
                    .iter()
                    .map(|(key, count)| {
                        let label = match key.as_str() {
                            "tool_invocation_failure" => {
                                FailureAttribution::ToolInvocationFailure
                            }
                            "no_test_infra" => FailureAttribution::NoTestInfra,
                            "timeout" => FailureAttribution::Timeout,
                            _ => FailureAttribution::OwnedFailure,
                        };
                        format!("{count} 项{}", label.label())
                    })
                    .collect();
                parts.sort();
                warnings.push(format!(
                    "失败归因：{}（归因只解释失败来源，不改变本次阻断）",
                    parts.join("、")
                ));
            }
            if v.all_passed {
                evidence.insert("verification_passed".into(), "true".into());
            } else {
                blocked_by.push(BlockReason::VerificationFailed);
                warnings.push(format!("反幻觉验证未通过: {}", v.summary));
                evidence.insert("verification_failed".into(), "true".into());
            }
        } else if claim.verification_attempted {
            blocked_by.push(BlockReason::VerificationMissing);
            warnings.push("任务未执行反幻觉验证，禁止标记为完成".to_string());
        }

        // ---- 检查 2：产出物 / 结果非空 ----
        let artifact_count = claim.artifacts.len();
        evidence.insert("artifacts_count".into(), artifact_count.to_string());
        if artifact_count == 0 {
            let res = claim.execution_result.trim();
            let scale = crate::agent::budget_policy::resolve(claim.task_description, 0, 0).scale;
            if res.is_empty() {
                blocked_by.push(BlockReason::EmptyResult);
                warnings.push("执行结果为空，无任何产出".to_string());
            } else if res.chars().count() < 10
                && scale != crate::agent::budget_policy::TaskScale::Simple
            {
                // 只有非简单任务才把「极短回复」当未执行：寒暄/确认类任务一句话就是
                // 完整答案，按 10 字符一刀切会把正常回答判成空结果。
                blocked_by.push(BlockReason::EmptyResult);
                warnings.push(format!(
                    "执行结果过短（{} 字符），可能未实际执行",
                    res.chars().count()
                ));
            }
        }

        // ---- 检查 3：时间压力检测 ----
        if let Some(d) = claim.execution_duration {
            // 有客观证据（产物 / 通过的验证）时不再因「快」阻断。
            let has_evidence = artifact_count > 0
                || claim
                    .verification
                    .as_ref()
                    .is_some_and(|v| v.all_passed);
            let (suspicious, msg) = check_time_pressure(claim.task_description, d, has_evidence);
            if suspicious {
                blocked_by.push(BlockReason::TimePressure);
                warnings.push(msg);
            } else if !msg.is_empty() {
                warnings.push(format!("[警告] {msg}"));
            }
            evidence.insert("execution_duration".into(), d.to_string());
            evidence.insert("time_suspicious".into(), suspicious.to_string());
        }

        // ---- 检查 4：敷衍话术检测 ----
        let (placation, msg, has_substance) = self
            .placation
            .detect(claim.execution_result, artifact_count > 0);
        if placation {
            blocked_by.push(BlockReason::PlacationDetected);
            warnings.push(format!("敷衍检测: {msg}"));
        } else if !msg.is_empty() {
            warnings.push(format!("[警告] {msg}"));
        }
        evidence.insert("placation_detected".into(), placation.to_string());
        evidence.insert("has_substance".into(), has_substance.to_string());

        CompletionVerdict {
            allowed: blocked_by.is_empty(),
            blocked_by,
            warnings,
            evidence,
        }
    }

    /// 从综合产出中**提取 agent 自报的产出文件**，转为可验证的客观判据。
    ///
    /// 这正是「完成门禁吃到自动验证结果」的核心：不再信任 agent 的口头声称，
    /// 而是把它在回复里**真正声明创建/修改过的文件**拎出来，逐一核验是否落盘。
    /// 仅提取两类高置信信号，避免误伤正常解释性回复：
    ///   1. 代码围栏文件名：` ```rust:src/login.rs ` 或 ` ```tsx components/Login.tsx `
    ///   2. 显式创建声明：「创建/新建/生成/写入 … path.ext」；
    ///      仅在**同一小句**内取路径，且动词前不得有否定/禁止语境。
    ///
    /// 反例（真实误报，2026-11-21）：子代理回复「本轮未产生任何文件写入或命令执行，
    /// 符合派单硬约束（不自行运行 cargo / npm / scripts/verify.sh）」时，旧正则从
    /// 「写入」跨过逗号一路吃到 `scripts/verify.sh`，把**被禁止运行的脚本**当成
    /// 「已创建产物」，导致纯文本连通性测试被完成门禁阻断。
    pub fn extract_claimed_artifacts(&self, reply: &str) -> Vec<Criterion> {
        use std::sync::OnceLock;
        static RE: OnceLock<Vec<regex::Regex>> = OnceLock::new();
        let res = RE.get_or_init(|| {
            vec![
                // 代码围栏文件名：` ```lang:path ` 或 ` ```lang path `
                regex::RegexBuilder::new(
                    r"(?m)^```[A-Za-z0-9]*\s*[:\s]\s*([A-Za-z0-9_./\\-]+\.[A-Za-z0-9]{1,6})",
                )
                .case_insensitive(true)
                .build()
                .unwrap(),
                // 显式创建声明：filler 不跨小句（逗号/分号/句号/问号/感叹号/换行），
                // 否则「未写入…，不运行 scripts/verify.sh」会把后者误当产物。
                regex::RegexBuilder::new(
                    r"(?:已创建|创建|新建|生成|写入|已写入|created|wrote|new file)[^。\n，,；;！？!?]{0,60}?([A-Za-z0-9_./\\-]+\.[A-Za-z0-9]{1,6})",
                )
                .case_insensitive(true)
                .build()
                .unwrap(),
            ]
        });
        // 否定/禁止语境：动词前的小句前缀出现这些 cue 时，整条声明不算「已创建」。
        const NEG_CLAIM: &[&str] = &[
            "未", "没有", "无", "不", "禁止", "勿", "无需", "不必", "避免", "拒绝",
            "not ", "without ", "never ", "no ",
        ];
        const CLAUSE_BOUND: &[char] = &['。', '！', '？', '；', '，', ',', ';', '!', '?', '\n'];
        let negated_at = |start: usize| -> bool {
            let prefix = &reply[..start];
            let clause_start = prefix
                .char_indices()
                .rfind(|(_, c)| CLAUSE_BOUND.contains(c))
                .map(|(i, c)| i + c.len_utf8())
                .unwrap_or(0);
            let clause = &prefix[clause_start..];
            NEG_CLAIM.iter().any(|n| clause.contains(n))
        };
        let mut seen = std::collections::HashSet::new();
        let mut out = Vec::new();
        // 认得出的交付物扩展名：无分隔符的文件名（「已创建 hello.txt」）也要核验，
        // 否则模型只要省掉 `./` 就能绕过反幻觉核验（虚假完成的真实绕过路径）。
        // 用白名单而不是「任意点号后缀」，避免把「已创建 v1.0」这类版本号当文件。
        const KNOWN_EXTS: &[&str] = &[
            "md", "txt", "html", "htm", "py", "js", "ts", "tsx", "jsx", "vue", "rs", "json",
            "yaml", "yml", "csv", "pptx", "docx", "xlsx", "pdf", "png", "jpg", "jpeg", "svg",
            "mp4", "zip", "sh", "ps1", "toml", "css", "scss", "sql",
        ];
        for (idx, re) in res.iter().enumerate() {
            for cap in re.captures_iter(reply) {
                if let Some(m) = cap.get(1) {
                    let p = m.as_str().to_string();
                    // 创建声明（第 2 条正则）才做否定语境判定；代码围栏文件名是明确的
                    // 「这段代码属于哪个文件」信号，不因前文有「不要修改」就丢弃。
                    if idx == 1 {
                        let full = cap.get(0).expect("capture 0 必然存在");
                        if negated_at(full.start()) {
                            continue;
                        }
                    }
                    if p.len() > 120 || !seen.insert(p.clone()) {
                        continue;
                    }
                    let ext_ok = p
                        .rsplit('.')
                        .next()
                        .map(|e| KNOWN_EXTS.contains(&e.to_ascii_lowercase().as_str()))
                        .unwrap_or(false);
                    // 只认「带已知交付物扩展名的文件」：目录 / 工作区根 / 版本号
                    // （如 `...\workspace`、`.versions`）不得被当成已创建产物。
                    if ext_ok {
                        out.push(Criterion::FileExists(p));
                    }
                }
            }
        }
        out
    }

    /// 综合完成门禁（P1-2 单一事实源）：把「提取自报产物 → 客观核验 → 四道检查 →
    /// 必需产物强约束」串成一步，供 [`crate::orchestration::Orchestrator`] 与计划
    /// 路径 runner 共用，杜绝两处逻辑漂移。
    ///
    /// - `extract_claimed_artifacts`：从回复里提取 agent 自报创建/修改的文件，逐一核验
    ///   是否真实落盘（反幻觉）；
    /// - `check_completion`：非空 / 时间压力 / 敷衍四检查；
    /// - `verify_required_artifacts`：调用方**显式声明**的必需产物路径逐一核验真实落盘
    ///   且非空，任一缺失/为空 → 强制 `allowed=false` + [`BlockReason::MissingArtifact`]。
    ///
    /// 这正是「计划路径绝不因回复够长就放行」的核心：必需产物由契约/步骤标题决定，
    /// 与 agent 口头声称无关。
    pub fn evaluate(
        &self,
        task_description: &str,
        execution_result: &str,
        required_artifacts: &[&str],
        workspace: &Path,
        shell: &Arc<dyn ShellRunner>,
        duration: Option<f64>,
    ) -> CompletionVerdict {
        let criteria = self.extract_claimed_artifacts(execution_result);
        let verification = if criteria.is_empty() {
            None
        } else {
            Some(self.verify_criteria(&criteria, workspace, shell))
        };
        let mut verdict = self.check_completion(CompletionClaim {
            task_description,
            execution_result,
            artifacts: required_artifacts,
            verification,
            verification_attempted: !criteria.is_empty(),
            execution_duration: duration,
        });
        if !required_artifacts.is_empty() {
            let report = self.verify_required_artifacts(required_artifacts, workspace);
            if !report.all_ok() {
                verdict.allowed = false;
                if !verdict.blocked_by.contains(&BlockReason::MissingArtifact) {
                    verdict.blocked_by.push(BlockReason::MissingArtifact);
                }
                let mut details = Vec::new();
                if !report.missing.is_empty() {
                    details.push(format!("缺失: {}", report.missing.join(", ")));
                }
                if !report.empty.is_empty() {
                    details.push(format!("空文件: {}", report.empty.join(", ")));
                }
                if !report.invalid.is_empty() {
                    details.push(format!("格式非法: {}", report.invalid.join(", ")));
                }
                verdict.warnings.push(format!(
                    "必需产物未落盘、为空或格式非法（{}），不得标记为完成",
                    details.join("；")
                ));
                verdict
                    .evidence
                    .insert("required_artifacts_total".into(), report.required.len().to_string());
                verdict.evidence.insert(
                    "required_artifacts_present".into(),
                    report.present.len().to_string(),
                );
                verdict.evidence.insert(
                    "required_artifacts_invalid".into(),
                    report.invalid.len().to_string(),
                );
            }
        }
        verdict
    }

    /// 核验**必需产物**是否真实落盘且非空（P1-2）。
    ///
    /// 与「从回复里猜测产物」的 [`Self::extract_claimed_artifacts`] 互补：这里的路径由
    /// 调用方（交付契约）显式声明，属于**强约束**。路径经 `safe_resolve` 防逃逸；
    /// 仅接受**非空常规文件**（目录 / 缺失 / 解析失败均计入缺失，空文件单列）。
    pub fn verify_required_artifacts(
        &self,
        required: &[&str],
        workspace: &Path,
    ) -> RequiredArtifactsReport {
        let mut report = RequiredArtifactsReport::default();
        for raw in required {
            let name = (*raw).to_string();
            report.required.push(name.clone());
            match safe_resolve(workspace, raw) {
                Ok(path) => match std::fs::metadata(&path) {
                    Ok(md) if md.is_file() && md.len() > 0 => {
                        // 非空只是必要条件：办公交付物还必须是**合法容器**
                        // （.pptx/.docx/.xlsx 为 OOXML ZIP，.pdf 带 %PDF- 头），
                        // 否则纯文本伪装的「假交付物」会被误判为真实落盘。
                        match crate::tools::ooxml::validate_office_container(&path) {
                            Ok(()) => report.present.push(name),
                            Err(error) => {
                                report.errors.push(format!("{name}: {error}"));
                                report.invalid.push(name);
                            }
                        }
                    }
                    Ok(md) if md.is_file() => report.empty.push(name),
                    _ => report.missing.push(name),
                },
                Err(_) => report.missing.push(name),
            }
        }
        report
    }
}


// MAGIC-NUMBERS: 以下常量替代原先散落在调用点的裸数字。
/// 用时不足最小观察时长的一半时判为可疑（过快完成）。
const SUSPICIOUS_DURATION_RATIO: f64 = 0.5;

#[cfg(test)]
mod tests {
    use super::*;

    struct MockShellRunner {
        ok: bool,
        out: String,
    }
    impl ShellRunner for MockShellRunner {
        fn run(&self, _cmd: &str) -> (bool, String) {
            (self.ok, self.out.clone())
        }
    }

    fn tmp_workspace() -> (tempdir_guard::TempDir, PathBuf) {
        // 轻量临时目录：每调用唯一，避免并行测试共享目录竞态（同进程同 pid 重名）。
        use std::sync::atomic::{AtomicU64, Ordering};
        static CG_SEQ: AtomicU64 = AtomicU64::new(0);
        let seq = CG_SEQ.fetch_add(1, Ordering::SeqCst);
        let base = std::env::temp_dir().join(format!("bloom_cg_{}_{}", std::process::id(), seq));
        let _ = std::fs::create_dir_all(&base);
        (tempdir_guard::TempDir(base.clone()), base)
    }

    mod tempdir_guard {
        use std::path::PathBuf;
        pub struct TempDir(pub PathBuf);
        impl Drop for TempDir {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
    }

    #[test]
    fn file_exists_passes_when_present() {
        let (_g, ws) = tmp_workspace();
        let f = ws.join("a.txt");
        std::fs::write(&f, "hello").unwrap();
        let shell: Arc<dyn ShellRunner> = Arc::new(MockShellRunner {
            ok: true,
            out: String::new(),
        });
        let gate = CompletionGate::new();
        let v = gate.verify_criteria(&[Criterion::FileExists("a.txt".into())], &ws, &shell);
        assert!(v.all_passed, "存在文件应验证通过");
    }

    #[test]
    fn file_exists_fails_when_absent() {
        let (_g, ws) = tmp_workspace();
        let shell: Arc<dyn ShellRunner> = Arc::new(MockShellRunner {
            ok: true,
            out: String::new(),
        });
        let gate = CompletionGate::new();
        let v = gate.verify_criteria(&[Criterion::FileExists("nope.txt".into())], &ws, &shell);
        assert!(!v.all_passed, "缺失文件应验证失败");
    }

    #[test]
    fn file_contains_checks_count() {
        let (_g, ws) = tmp_workspace();
        let f = ws.join("b.txt");
        std::fs::write(&f, "foo foo foo").unwrap();
        let shell: Arc<dyn ShellRunner> = Arc::new(MockShellRunner {
            ok: true,
            out: String::new(),
        });
        let gate = CompletionGate::new();
        let v = gate.verify_criteria(
            &[Criterion::FileContains {
                path: "b.txt".into(),
                content: "foo".into(),
                min_count: 2,
            }],
            &ws,
            &shell,
        );
        assert!(v.all_passed, "包含 3 次『foo』应满足 min_count=2");
    }

    #[test]
    fn command_succeeds_uses_shell() {
        let (_g, ws) = tmp_workspace();
        let shell: Arc<dyn ShellRunner> = Arc::new(MockShellRunner {
            ok: true,
            out: "0".into(),
        });
        let gate = CompletionGate::new();
        let v = gate.verify_criteria(&[Criterion::CommandSucceeds("true".into())], &ws, &shell);
        assert!(v.all_passed, "命令返回成功应验证通过");
    }

    #[test]
    fn verify_criteria_detects_hallucination() {
        // 声称完成但 file_exists 判据失败 → all_passed=false
        let (_g, ws) = tmp_workspace();
        let shell: Arc<dyn ShellRunner> = Arc::new(MockShellRunner {
            ok: true,
            out: String::new(),
        });
        let gate = CompletionGate::new();
        let v = gate.verify_criteria(&[Criterion::FileExists("missing.rs".into())], &ws, &shell);
        assert!(!v.all_passed);
    }

    #[test]
    fn verification_failed_blocks_completion() {
        let gate = CompletionGate::new();
        let empty: &[Criterion] = &[];
        let shell: Arc<dyn ShellRunner> = Arc::new(MockShellRunner {
            ok: false,
            out: String::new(),
        });
        let v = gate.verify_criteria(empty, Path::new("."), &shell);
        let claim = CompletionClaim {
            task_description: "实现登录",
            execution_result: "已创建 login.rs 含实现",
            artifacts: &[],
            verification: Some(VerificationSummary {
                all_passed: false,
                is_hallucination: true,
                summary: "1/1 判据失败".into(),
                results: v.results,
            }),
            verification_attempted: true,
            execution_duration: None,
        };
        let d = gate.check_completion(claim);
        assert!(!d.allowed);
        assert!(d.blocked_by.contains(&BlockReason::VerificationFailed));
    }

    /// 声明即实测：通过时也要能从裁决里取出实测计数，供正文回显。
    #[test]
    fn passing_verdict_echoes_measured_counts() {
        let gate = CompletionGate::new();
        let passed = |msg: &str| VerificationOutcome {
            status: VerificationStatus::Passed,
            checker: "file_exists".into(),
            message: msg.to_string(),
            evidence: HashMap::new(),
        };
        let summary = VerificationSummary {
            all_passed: true,
            is_hallucination: false,
            summary: "SUMMARY PASS=2 FAILED=0 UNVERIFIED=0".into(),
            results: vec![passed("out/report.html 存在"), passed("out/data.csv 存在")],
        };
        let d = gate.check_completion(CompletionClaim {
            task_description: "生成报告",
            execution_result: "已创建 out/report.html 与 out/data.csv，内容完整。",
            artifacts: &["out/report.html", "out/data.csv"],
            verification: Some(summary),
            verification_attempted: true,
            execution_duration: None,
        });
        assert!(d.allowed);
        let echo = d.verification_echo().expect("放行时应有实测回显");
        assert!(echo.contains("2 项通过"), "{echo}");
        assert!(echo.contains("0 项失败"), "{echo}");
    }

    /// 没跑判据就不回显：不拿「0 项」冒充已验证。
    #[test]
    fn no_verification_echo_when_gate_had_no_criteria() {
        let gate = CompletionGate::new();
        let d = gate.check_completion(CompletionClaim {
            task_description: "解释概念",
            execution_result: "这是一段足够长的解释性回答，不涉及文件产出。",
            artifacts: &[],
            verification: None,
            verification_attempted: false,
            execution_duration: None,
        });
        assert!(d.allowed);
        assert!(d.verification_echo().is_none());
    }

    /// 归因判据：复核超时 / 无材料 / 工件不可读 / 哈希不匹配各自落到不同类。
    #[test]
    fn review_failure_attribution_maps_structured_reasons() {
        assert_eq!(
            attribute_review_failure("timeout"),
            FailureAttribution::Timeout
        );
        assert_eq!(
            attribute_review_failure("no_verifiable_material"),
            FailureAttribution::NoTestInfra
        );
        assert_eq!(
            attribute_review_failure("no_artifacts_to_replay"),
            FailureAttribution::NoTestInfra
        );
        assert_eq!(
            attribute_review_failure("empty_review_evidence"),
            FailureAttribution::ToolInvocationFailure
        );
        assert_eq!(
            attribute_review_failure("工件不可读 out/x.bin: denied"),
            FailureAttribution::ToolInvocationFailure
        );
        assert_eq!(
            attribute_review_failure("哈希不匹配 out/x.bin: expected=.."),
            FailureAttribution::OwnedFailure
        );
        // fail-closed：未知原因（含空串）必须归到实现/产物失败，不能当环境问题。
        assert_eq!(
            attribute_review_failure("some_unexpected_review_reason"),
            FailureAttribution::OwnedFailure
        );
        assert_eq!(
            attribute_review_failure(""),
            FailureAttribution::OwnedFailure
        );
    }

    /// A2 不改变阻断：环境类归因只进证据与说明，allowed 仍为 false。
    #[test]
    fn attributed_failure_still_blocks_and_exposes_reason() {
        let gate = CompletionGate::new();
        let summary = VerificationSummary {
            all_passed: false,
            is_hallucination: true,
            summary: "SUMMARY PASS=0 FAILED=1 UNVERIFIED=0".into(),
            results: vec![VerificationOutcome {
                status: VerificationStatus::Failed,
                checker: "command_succeeds".into(),
                message: "命令返回失败".into(),
                evidence: HashMap::from([(
                    "attribution".into(),
                    FailureAttribution::NoTestInfra.as_str().to_string(),
                )]),
            }],
        };
        let d = gate.check_completion(CompletionClaim {
            task_description: "修复登录",
            execution_result: "已修复并运行测试，项目里没有任何测试文件。",
            artifacts: &["src/login.rs"],
            verification: Some(summary),
            verification_attempted: true,
            execution_duration: None,
        });
        assert!(!d.allowed, "归因不得把失败变成放行");
        assert_eq!(
            d.evidence.get("failure_attribution_no_test_infra"),
            Some(&"1".to_string())
        );
        assert!(
            d.warnings.iter().any(|w| w.contains("失败归因")),
            "用户应看到归因说明：{:?}",
            d.warnings
        );
    }

    #[test]
    fn empty_result_blocks() {
        let gate = CompletionGate::new();
        let claim = CompletionClaim {
            task_description: "测试",
            execution_result: "",
            artifacts: &[],
            verification: None,
            verification_attempted: false,
            execution_duration: None,
        };
        let d = gate.check_completion(claim);
        assert!(!d.allowed);
        assert!(d.blocked_by.contains(&BlockReason::EmptyResult));
    }

    #[test]
    fn time_pressure_blocks_fast_build() {
        let gate = CompletionGate::new();
        let claim = CompletionClaim {
            task_description: "编译整个项目 cargo build",
            execution_result: "build done",
            artifacts: &[],
            verification: None,
            verification_attempted: false,
            execution_duration: Some(0.1),
        };
        let d = gate.check_completion(claim);
        assert!(!d.allowed);
        assert!(d.blocked_by.contains(&BlockReason::TimePressure));
    }

    /// 快但有产物：不再判「时间压力」——旧实现只看耗时，会把「读缓存秒完成」
    /// 这类真实完成误判为草率。
    #[test]
    fn fast_completion_with_artifacts_is_not_time_pressure() {
        let gate = CompletionGate::new();
        let claim = CompletionClaim {
            task_description: "编译整个项目 cargo build",
            execution_result: "build done",
            artifacts: &["dist/app.exe"],
            verification: None,
            verification_attempted: false,
            execution_duration: Some(0.1),
        };
        let d = gate.check_completion(claim);
        assert!(
            !d.blocked_by.contains(&BlockReason::TimePressure),
            "有产物时不得因快而阻断: {d:?}"
        );
        assert!(d.allowed, "有产物且无其它问题时应放行: {d:?}");
    }

    /// 简单任务的极短回复是完整答案，不再按 10 字符一刀切判空。
    #[test]
    fn short_answer_for_simple_task_is_not_empty_result() {
        let gate = CompletionGate::new();
        let claim = CompletionClaim {
            task_description: "你好",
            execution_result: "你好！",
            artifacts: &[],
            verification: None,
            verification_attempted: false,
            execution_duration: None,
        };
        let d = gate.check_completion(claim);
        assert!(
            !d.blocked_by.contains(&BlockReason::EmptyResult),
            "简单寒暄不应被判空结果: {d:?}"
        );
        assert!(d.allowed, "{d:?}");
    }

    #[test]
    fn placation_blocks_without_substance() {
        let gate = CompletionGate::new();
        let claim = CompletionClaim {
            task_description: "修复 bug",
            execution_result: "已修复问题，请查看。",
            artifacts: &[],
            verification: None,
            verification_attempted: false,
            execution_duration: None,
        };
        let d = gate.check_completion(claim);
        assert!(!d.allowed);
        assert!(d.blocked_by.contains(&BlockReason::PlacationDetected));
    }

    #[test]
    fn placation_with_substance_warns_not_block() {
        let gate = CompletionGate::new();
        let claim = CompletionClaim {
            task_description: "修复 bug",
            execution_result: "已修复问题。改动：\n```rust\nfn f() {}\n```\nexit code 0",
            artifacts: &[],
            verification: None,
            verification_attempted: false,
            execution_duration: None,
        };
        let d = gate.check_completion(claim);
        assert!(d.allowed, "有实质内容不应因完成话术阻断");
    }

    #[test]
    fn clean_completion_allowed() {
        let gate = CompletionGate::new();
        let claim = CompletionClaim {
            task_description: "解释闭包",
            execution_result: "闭包是捕获环境的匿名函数，示例：\n```rust\nlet f = |x| x + 1;\n```",
            artifacts: &[],
            verification: None,
            verification_attempted: false,
            execution_duration: None,
        };
        let d = gate.check_completion(claim);
        assert!(d.allowed, "正常完成报告应过门");
    }

    #[test]
    fn extract_artifacts_from_fence_filename() {
        let gate = CompletionGate::new();
        let reply = "实现如下：\n```rust:src/login.rs\npub fn login() {}\n```";
        let crit = gate.extract_claimed_artifacts(reply);
        assert_eq!(crit.len(), 1, "应从代码围栏文件名提取 1 个判据");
        assert!(matches!(crit[0], Criterion::FileExists(ref p) if p == "src/login.rs"));
    }

    #[test]
    fn extract_artifacts_from_creation_claim() {
        let gate = CompletionGate::new();
        let reply = "已创建 src/auth/session.ts 包含会话逻辑。";
        let crit = gate.extract_claimed_artifacts(reply);
        assert_eq!(crit.len(), 1, "应从显式创建声明提取 1 个判据");
        assert!(matches!(crit[0], Criterion::FileExists(ref p) if p == "src/auth/session.ts"));
    }

    #[test]
    fn extract_artifacts_ignores_plain_explanation() {
        let gate = CompletionGate::new();
        // 普通解释性回复（代码块无文件名、无创建声明）→ 不应误提取
        let reply = "闭包是捕获环境的匿名函数，示例：\n```rust\nlet f = |x| x + 1;\n```";
        let crit = gate.extract_claimed_artifacts(reply);
        assert!(crit.is_empty(), "纯解释不应误提取文件判据");
    }

    #[test]
    fn extract_artifacts_skips_bare_filename() {
        let gate = CompletionGate::new();
        // 散文中孤立的文件名（无路径分隔符）应被过滤，避免误伤
        let reply = "请参考 login.rs 这个文件的设计。";
        let crit = gate.extract_claimed_artifacts(reply);
        assert!(crit.is_empty(), "无分隔符的孤立文件名不应被提取");
    }

    /// 回归（2026-11-21）：否定/禁止语境不得被当成「已创建产物」。
    /// 真实误报原文：子代理在连通性测试里写「本轮未产生任何文件写入或命令执行，
    /// 符合派单硬约束（不自行运行 cargo / npm / scripts/verify.sh）」，旧正则从
    /// 「写入」跨逗号吃到 `scripts/verify.sh`，于是纯文本回复被反幻觉核验阻断。
    #[test]
    fn extract_artifacts_ignores_negated_write_and_forbidden_script() {
        let gate = CompletionGate::new();
        let reply = "本轮未产生任何文件写入或命令执行，符合派单硬约束\
                     （不自行运行 cargo / npm / scripts/verify.sh）。";
        let crit = gate.extract_claimed_artifacts(reply);
        assert!(
            crit.is_empty(),
            "否定句里的 scripts/verify.sh 不应被当成已创建产物，实际 {} 项",
            crit.len()
        );
        let crit2 = gate.extract_claimed_artifacts("未创建 output.html，也未生成 report.docx。");
        assert!(
            crit2.is_empty(),
            "「未创建/未生成」不是完成声明，实际 {} 项",
            crit2.len()
        );
    }

    /// 代码围栏文件名是「这段代码属于哪个文件」的明确信号，不因前文「不要修改」被丢弃；
    /// 但创建声明必须保持同小句 + 非否定，二者不能混为一谈。
    #[test]
    fn extract_artifacts_keeps_fence_filename_but_not_negated_claim() {
        let gate = CompletionGate::new();
        let reply = "不要修改现有文件。\n```ts:src/new.ts\nexport const x = 1;\n```";
        let crit = gate.extract_claimed_artifacts(reply);
        assert_eq!(crit.len(), 1);
        assert!(matches!(crit[0], Criterion::FileExists(ref p) if p == "src/new.ts"));
    }

    /// 虚假完成的真实绕过路径：模型声称「已创建 hello.txt」，只要省略 `./`，
    /// 旧实现就提取不到判据 → 门禁拿不到证据 → 直接放行。
    #[test]
    fn extract_artifacts_keeps_bare_name_in_creation_claim() {
        let gate = CompletionGate::new();
        let crit = gate.extract_claimed_artifacts("已创建 hello.txt，内容是一句问候。");
        assert_eq!(crit.len(), 1, "创建声明里的无分隔符文件名也必须核验");
        assert!(matches!(crit[0], Criterion::FileExists(ref p) if p == "hello.txt"));
    }

    /// 版本号/普通词不能被白名单吞成文件判据。
    #[test]
    fn extract_artifacts_rejects_unknown_extension_in_claim() {
        let gate = CompletionGate::new();
        let crit = gate.extract_claimed_artifacts("已创建 v1.0 版本说明。");
        assert!(crit.is_empty(), "未知扩展名（版本号）不应被当成产物");
    }

    #[test]
    fn extraction_feeds_real_verification() {
        // 端到端：提取 → 核验缺失文件 → 反幻觉拦截
        let (_g, ws) = tmp_workspace();
        let gate = CompletionGate::new();
        let reply = "已创建 src/missing.rs 实现登录。";
        let crit = gate.extract_claimed_artifacts(reply);
        assert_eq!(crit.len(), 1);
        let shell: Arc<dyn ShellRunner> = Arc::new(MockShellRunner {
            ok: true,
            out: String::new(),
        });
        let v = gate.verify_criteria(&crit, &ws, &shell);
        assert!(!v.all_passed, "声称创建但缺失的文件应验证失败");
        let claim = CompletionClaim {
            task_description: "实现登录",
            execution_result: reply,
            artifacts: &[],
            verification: Some(v),
            verification_attempted: true,
            execution_duration: None,
        };
        let d = gate.check_completion(claim);
        assert!(!d.allowed);
        assert!(d.blocked_by.contains(&BlockReason::VerificationFailed));
    }

    #[test]
    fn verify_required_artifacts_detects_missing_empty_and_present() {
        let (_g, ws) = tmp_workspace();
        let gate = CompletionGate::new();
        std::fs::write(ws.join("ok.html"), "<html>hi</html>").unwrap();
        std::fs::write(ws.join("blank.html"), "").unwrap();
        let report = gate.verify_required_artifacts(
            &["ok.html", "blank.html", "gone.pptx"],
            &ws,
        );
        assert_eq!(report.required.len(), 3);
        assert_eq!(report.present, vec!["ok.html".to_string()]);
        assert_eq!(report.empty, vec!["blank.html".to_string()]);
        assert_eq!(report.missing, vec!["gone.pptx".to_string()]);
        assert!(!report.all_ok(), "存在缺失/空文件时不得 all_ok");
    }

    #[test]
    fn verify_required_artifacts_all_ok_when_present() {
        let (_g, ws) = tmp_workspace();
        let gate = CompletionGate::new();
        std::fs::write(ws.join("a.txt"), "a").unwrap();
        std::fs::write(ws.join("b.txt"), "b").unwrap();
        let report = gate.verify_required_artifacts(&["a.txt", "b.txt"], &ws);
        assert!(report.all_ok(), "全部落盘且非空应 all_ok");
        assert!(gate.verify_required_artifacts(&[], &ws).all_ok(), "无要求恒 ok");
    }

    /// 构造一个未压缩（stored）的最小 ZIP：仅中央目录 + EOCD（无需真实压缩）。
    fn build_minimal_zip(names: &[&str]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut offsets = Vec::new();
        for name in names {
            offsets.push(out.len() as u32);
            out.extend_from_slice(&[0x50, 0x4B, 0x03, 0x04]);
            out.extend_from_slice(&20u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes());
            out.extend_from_slice(&(name.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(name.as_bytes());
        }
        let cd_start = out.len() as u32;
        for (i, name) in names.iter().enumerate() {
            out.extend_from_slice(&[0x50, 0x4B, 0x01, 0x02]);
            out.extend_from_slice(&20u16.to_le_bytes());
            out.extend_from_slice(&20u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes());
            out.extend_from_slice(&(name.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes());
            out.extend_from_slice(&offsets[i].to_le_bytes());
            out.extend_from_slice(name.as_bytes());
        }
        let cd_size = out.len() as u32 - cd_start;
        out.extend_from_slice(&[0x50, 0x4B, 0x05, 0x06]);
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&(names.len() as u16).to_le_bytes());
        out.extend_from_slice(&(names.len() as u16).to_le_bytes());
        out.extend_from_slice(&cd_size.to_le_bytes());
        out.extend_from_slice(&cd_start.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }

    /// 缺陷 E1 回归：纯文本伪装的 .pptx 必须进 `invalid`，不得算 present。
    #[test]
    fn verify_required_artifacts_flags_fake_pptx_as_invalid() {
        let (_g, ws) = tmp_workspace();
        let gate = CompletionGate::new();
        std::fs::write(ws.join("deck.pptx"), "plain text, not a real pptx").unwrap();
        let report = gate.verify_required_artifacts(&["deck.pptx"], &ws);
        assert_eq!(report.invalid, vec!["deck.pptx".to_string()]);
        assert!(report.present.is_empty(), "假交付物不得计入 present");
        assert!(!report.all_ok(), "invalid 必须使 all_ok=false");
    }

    /// 缺陷 E1 回归：含必需条目的真 ZIP（.pptx）应被接受。
    #[test]
    fn verify_required_artifacts_accepts_genuine_pptx_container() {
        let (_g, ws) = tmp_workspace();
        let gate = CompletionGate::new();
        let zip = build_minimal_zip(&["[Content_Types].xml", "ppt/presentation.xml"]);
        std::fs::write(ws.join("deck.pptx"), &zip).unwrap();
        let report = gate.verify_required_artifacts(&["deck.pptx"], &ws);
        assert_eq!(report.present, vec!["deck.pptx".to_string()]);
        assert!(report.invalid.is_empty());
        assert!(report.all_ok());
    }

    /// 缺陷 E1 回归：非办公扩展名（.txt）不受容器校验影响。
    #[test]
    fn verify_required_artifacts_leaves_txt_unaffected() {
        let (_g, ws) = tmp_workspace();
        let gate = CompletionGate::new();
        std::fs::write(ws.join("notes.txt"), "just text").unwrap();
        let report = gate.verify_required_artifacts(&["notes.txt"], &ws);
        assert_eq!(report.present, vec!["notes.txt".to_string()]);
        assert!(report.invalid.is_empty());
    }

    /// 缺陷 E1 回归：`evaluate` 对 invalid 产物告警并阻断（计入不满足）。
    #[test]
    fn evaluate_warns_and_blocks_on_invalid_artifact() {
        let (_g, ws) = tmp_workspace();
        let gate = CompletionGate::new();
        std::fs::write(ws.join("deck.pptx"), "plain text, not a real pptx").unwrap();
        let shell: Arc<dyn ShellRunner> = Arc::new(MockShellRunner {
            ok: true,
            out: String::new(),
        });
        let v = gate.evaluate(
            "生成一份演示文稿",
            "已完成，产物为 deck.pptx。",
            &["deck.pptx"],
            &ws,
            &shell,
            None,
        );
        assert!(!v.allowed, "假交付物不得放行");
        assert!(v.blocked_by.contains(&BlockReason::MissingArtifact));
        assert!(
            v.warnings.iter().any(|w| w.contains("格式非法")),
            "告警须点名格式非法，实际: {:?}",
            v.warnings
        );
        assert_eq!(
            v.evidence.get("required_artifacts_present").map(String::as_str),
            Some("0"),
            "invalid 不得计入 present"
        );
        assert_eq!(
            v.evidence.get("required_artifacts_invalid").map(String::as_str),
            Some("1")
        );
    }
}
