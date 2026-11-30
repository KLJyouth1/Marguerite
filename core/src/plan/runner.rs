//! 复杂任务计划驱动长执行（Bloom 长续航核心）
//!
//! 聊天主路径检测到复杂任务（复杂度 Complex）时，不再跑单轮，而是进入
//! 「自动拆解 → 计划驱动分步执行」闭环：
//!
//! 1. `plans.analyze` 自动拆解 → 发布 `session.event.plan_revision`（前端
//!    PlanRunRibbon 出现计划步骤）；
//! 2. `plans.run` 启动运行 → 发布 `session.event.plan_run`（running）；
//! 3. 注册长时任务（心跳 + 检查点，跨会话续跑/恢复）；
//! 4. 逐步执行：每步由 Orchestrator 子任务驱动，进度与完成事件逐步发布，
//!    步骤间做上下文渐进压缩（防长窗口爆掉）、行为捕获；
//! 5. 步骤失败：只阻塞下游并继续无关旁支，最终按事实收为 partial/failed；
//! 6. 全部完成：运行置 completed，聚合各步结论作为 lead 收据返回。

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use serde_json::{json, Value};

use crate::automation::long_running::{self, Stage};
use crate::domain::AgentMode;
use crate::events::{Envelope, EventBus, EventType};
use crate::gateway::mode_route::mode_route;
use crate::goal::runner_guard::{GoalGuardDecision, GoalRunnerGuard};
use crate::governance::completion_gate::{CompletionGate, RealShellRunner, ShellRunner};
use crate::guard::gateway::RiskLevel;
use crate::mode::ModeKind;
use crate::model::router::Complexity;
use crate::orchestration::deliverable;
use crate::orchestration::{OrchestrationOutcome, Orchestrator};
use crate::persistence::config::Config;
use crate::plan;

/// 复杂任务判定与分析共享的分析器（纯规则、零 LLM、进程内缓存避免重复构造）。
fn analyzer() -> &'static Orchestrator {
    static R: OnceLock<Orchestrator> = OnceLock::new();
    R.get_or_init(|| Orchestrator::new(Config::default()))
}

/// 子步骤瞬时失败的最大重试次数：交给自适应预算（Standard 档 3 次，与历史一致），
/// 不再全局写死；任务越重允许更多次（Complex 4 / Deep 5），仍受硬护栏 5 次约束。
fn plan_step_retries(goal: &str) -> usize {
    crate::agent::budget_policy::resolve(goal, ONE_MEMBER, NO_MEMBERS).max_retries as usize
}

/// 单步执行的**总**墙钟预算（秒）：覆盖所有重试 + 退避的总耗时上限，而非每次重试
/// 各自计时。任何 LLM/工具调用若在此预算内仍无法返回，视为「远端无响应」并终止
/// 本步，确保「卡死子步骤」不会拖垮整个计划闭环（对应「任务执行效果垃圾」的真实
/// 根因——无界挂起）。采用「总预算递减」而非「每次重试独立超时」，避免重试次数
/// 放大等待时长。
///
/// 2026-10-24：默认值不再写死 120s，而是按整体目标走 `budget_policy`
/// （Simple 120s / Standard 300s / Complex 600s / Deep 900s）。显式配置
/// `plan.step_timeout_secs > 0` 仍然优先——那是用户/运维的明确选择。
fn plan_step_budget(goal: &str) -> u64 {
    let configured = cached_plan_config()
        .map(|c| c.plan.step_timeout_secs)
        .unwrap_or(0);
    if configured > 0 {
        configured
    } else {
        crate::agent::budget_policy::resolve(goal, 1, 0)
            .step_timeout
            .as_secs()
    }
}

/// 进程级 `Config` 缓存（P2-12）：`plan_step_budget()` 每步都会调用，
/// 而 `Config::load()` 每次都要解析配置文件——旧实现还**静默**把解析失败
/// 回落成 0（→ 默认 120s），既不提示也无从排查。现首次 load 后冻结（进程是
/// 长驻网关，配置热变更另有通道），解析失败只 `warn!` 一次并缓存「无配置」标记。
static PLAN_CONFIG_CACHE: OnceLock<Option<Config>> = OnceLock::new();
static PLAN_CONFIG_WARNED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

#[cfg(test)]
static PLAN_CONFIG_LOADS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

fn cached_plan_config() -> Option<&'static Config> {
    use std::sync::atomic::Ordering;
    PLAN_CONFIG_CACHE
        .get_or_init(|| {
            #[cfg(test)]
            PLAN_CONFIG_LOADS.fetch_add(1, Ordering::Relaxed);
            match Config::load() {
                Ok(c) => Some(c),
                Err(e) => {
                    if !PLAN_CONFIG_WARNED.swap(true, Ordering::Relaxed) {
                        tracing::warn!(
                            error = %e,
                            "plan: Config::load() 失败，step_timeout 回落默认值（此告警仅出现一次）"
                        );
                    }
                    None
                }
            }
        })
        .as_ref()
}

/// N2：计划步骤 dispatch 期间挂上 `SESSION`（产物归属）与 `RUN_ID`（成本归因）
/// 两个 task-local。
///
/// 计划运行由独立的 `tokio::spawn`/`JoinSet` 执行，`SESSION` task-local **不会**
/// 自动继承到新任务；缺了它，步骤内的文件工具登记产物时 `current_session()` 为空，
/// 产物被记到默认会话、而非本次会话——于是「本次会话产物列表」永远为空
/// （真机现象：磁盘已有 `output.html`，右栏仍是空态）。
async fn with_step_scope<T, F>(session: &str, run_id: &str, fut: F) -> T
where
    F: std::future::Future<Output = T>,
{
    crate::usage::SESSION
        .scope(
            session.to_string(),
            crate::usage::RUN_ID.scope(run_id.to_string(), fut),
        )
        .await
}

/// 计划子步骤的**固定输出结构约束**（P1-2）。
///
/// 步骤**标题**由 core 生成（`【计划子步骤 {sid}｜{title}】`，格式稳定），但子步骤的
/// **正文/结论**此前由 LLM 自由发挥 → 同一需求在不同会话里小节标题、表格列名、emoji
/// 都不一致（实测举例：`# step-1｜理解需求与约束` vs `# Step-1 结论：…`）。本约束以
/// **system 消息**随子步骤编排注入，固定小节标题与表格列名，使同类任务产出稳定格式。
///
/// 诚实边界：LLM 仍**可能**不完全遵守（提示约束非强保证）；此处只把「稳定格式」从
/// 「碰运气」提升为「明确要求」，并在下方给出可见的约束原文。
pub const PLAN_SUBSTEP_OUTPUT_CONTRACT: &str = "\
【计划子步骤输出结构（固定，必须严格遵守）】\n\
严格按以下固定小节输出，**不得**自创小节标题、序号或 emoji 前缀：\n\
## 结论\n\
用一句话给出本子步骤的最终结论（不要展开其它子步骤）。\n\
## 依据\n\
支撑结论的证据或来源，每条一行并标注来源（文件路径 / 链接 / 工具名）。\n\
## 产出\n\
本子步骤交付的文件 / 代码 / 数据；无则写「无」。\n\
## 风险与假设\n\
列出假设与未决项；无则写「无」。\n\
若需表格，一律使用固定中文列名：| 项目 | 内容 | 依据 |";

/// 步骤错误是否可重试（P1-5/T05）：裁决已收口到 `crate::errors`（结构化类别 +
/// provider 归类优先，子串仅作过渡兜底）。
pub use crate::errors::is_retryable_step_error;

/// 以已完成步骤的**真实**耗时估算剩余时长：返回 `(平均单步耗时, 剩余预计耗时)`。
///
/// 串行 runner 与并行批共用这一份口径——此前两处各写一遍均值公式，并行路径则
/// 完全没有 ETA；收口到纯函数后既消除重复，也让「无样本时不虚报」有单测锁定：
/// 无完成样本时返回 `(0, 0)`，前端降级为纯进度条（`PlanRunRibbon` 只在
/// `etaMs > 0` 时展示剩余时间）。
fn step_timing_estimate(samples: &[u64], remaining: usize) -> (u64, u64) {
    if samples.is_empty() {
        return (0, 0);
    }
    let avg = samples.iter().sum::<u64>() / samples.len() as u64;
    (avg, avg.saturating_mul(remaining as u64))
}

/// 项目型多阶段信号检测：不依赖复杂度分类器。
///
/// 覆盖「帮我做一个完善的FPS…」这类被分类器判为 Simple/Chat、但本质是多阶段
/// 交付型诉求的文本——命中「构建动作词 + 产物名/强化词」即视为复杂任务。
fn has_project_signal(text: &str) -> bool {
    let t = text.to_lowercase();
    const BUILD: &[&str] = &[
        "做一个",
        "做个",
        "构建",
        "开发",
        "搭建",
        "创建",
        "实现一个",
        "实现",
        "设计一个",
        "写一个",
        "完成一个",
        "做出一个",
        "完成",
    ];
    if !BUILD.iter().any(|w| t.contains(w)) {
        return false;
    }
    const PRODUCT: &[&str] = &[
        "游戏",
        "系统",
        "平台",
        "项目",
        "应用",
        "app",
        "工具",
        "网站",
        "网页",
        "软件",
        "编译器",
        "框架",
        "引擎",
        "客户端",
        "服务端",
        "数据库",
        "编辑器",
        "机器人",
        "模块",
        "组件",
    ];
    const STRENGTHEN: &[&str] = &["完善", "完整", "全套", "高级", "从零"];
    PRODUCT.iter().any(|w| t.contains(w)) || STRENGTHEN.iter().any(|w| t.contains(w))
}

/// 统一判定：是否应走「计划驱动长执行」（主路径判定与 runner 兜底复核共用）。
fn qualifies(config: &Config, text: &str) -> bool {
    if !config.plan.auto_decompose {
        return false;
    }
    let text = text.trim();
    let len = text.chars().count();
    // 极短/中短输入（闲聊式响应）不拆解；防过度
    if text.is_empty() || len < 12 {
        return false;
    }
    let a = analyzer().analyze(text);
    // 计划层第二条机制修复：复合任务（一句话含多个交付物）也必须触发自动拆解，
    // 否则会漏掉「搜索新闻并整理成网页再成PPT」这类明显需分解的诉求。
    a.complexity == Complexity::Complex
        || has_project_signal(text)
        || deliverable::detect(text).is_some()
}

/// 聊天主路径判定：该输入是否应走「计划驱动长执行」。
///
/// 开启 `plan.auto_decompose` 且满足以下任一条件时返回 true：
/// 1. 复杂度分类为 Complex（编程/科研等长任务）；
/// 2. 命中项目型信号（做/构建/开发 + 产物名/强化词，如「做一个完善的FPS射击游戏」）；
///
/// 简单/中等任务保持原单轮路径，行为完全向后兼容。
///
/// 门槛只做「闲聊过滤」：小于 12 字符的输入不拆解（避免"帮我修个bug"/"好"等
/// 简短诉求被切成多步噪音）。
pub fn should_auto_decompose(config: &Config, text: &str) -> bool {
    qualifies(config, text)
}

/// 从复合任务文本解析**契约声明的必需产物路径**（交付流水线 `target_path`）。
///
/// 计划路径（Plan/Agent/Ensemble/Bloom/Omni 共用）收尾完成门禁据此核验真实落盘：
/// 契约声明了 `output.html` / `presentation.pptx` 就必须真实存在，否则终态降为
/// `partial`——修复「4 秒显示已完成却无交付物」的真实根因（计划路径原先完全绕过产物门禁）。
pub fn required_artifacts_for(prompt: &str) -> Vec<String> {
    deliverable::detect(prompt)
        .map(|c| {
            c.deliverables
                .iter()
                .filter_map(|d| d.target_path.clone())
                .collect()
        })
        .unwrap_or_default()
}

/// 对产物文件跑「否定式硬约束」检查（R68）。
///
/// 返回 `(违规清单, 实际检查到的文件数)`。文件数为 0 表示「没有可读文本产物」，
/// 调用方据此如实提示「未能对账」，而不是默认「已核对通过」。
///
/// **只查产物，不查聊天正文**：模型常在总结里复述「不要用占位符」，把正文纳入检查
/// 会产生稳定的假阳性 —— 那比不检查更糟（用户会学会忽略这个告警）。
fn check_hard_constraints(
    prompt: &str,
    required: &[String],
    workspace: &std::path::Path,
) -> (Vec<crate::governance::HardConstraintViolation>, usize) {
    let wish = crate::governance::WishParser::parse(prompt);
    if wish.constraints.is_empty() {
        return (Vec::new(), 0);
    }
    let mut checked = 0usize;
    let mut violations = Vec::new();
    for f in required {
        let path = workspace.join(f);
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue; // 二进制/不可读 → 跳过（不做假核对）
        };
        checked += 1;
        violations.extend(crate::governance::HardConstraintChecker::check_all(
            &wish.constraints,
            &text,
            None,
        ));
    }
    (violations, checked)
}

/// 从步骤标题里提取**产物目标路径**（形如 `output.html` / `presentation.pptx` /
/// `report.docx`）。
///
/// 步骤级完成核验用：标题声明了产物（含已知交付物扩展名）就必须真实落盘；不含任何
/// 产物路径的步骤（如「理解需求与约束」/「检索 …」）返回空，不施加约束（不误伤）。
pub fn step_target_paths(title: &str) -> Vec<String> {
    const ARTIFACT_EXT: &[&str] = &[
        "html", "htm", "pptx", "ppt", "xlsx", "xls", "csv", "docx", "doc", "pdf", "md",
    ];
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    static DIR_RE: OnceLock<regex::Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        // 可选 Windows 盘符前缀（`C:\` / `D:/`），否则 `C:\tmp\a.docx` 会被截成 `\tmp\a.docx`。
        regex::Regex::new(r"(?:[A-Za-z]:[\\/])?[A-Za-z0-9_./\\-]+\.[A-Za-z0-9]{1,6}")
            .expect("步骤产物路径正则应可编译")
    });
    let dir_re = DIR_RE.get_or_init(|| {
        // 目录 token：以 `/` 或 `\` 结尾，用于把「产物目录 + 裸文件名」补成完整路径。
        regex::Regex::new(r"(?:[A-Za-z]:[\\/])?[A-Za-z0-9_./\\-]+[/\\]")
            .expect("步骤产物目录正则应可编译")
    });
    let mut out: Vec<String> = Vec::new();
    for m in re.find_iter(title) {
        let tok = m.as_str();
        let Some(ext) = std::path::Path::new(tok)
            .extension()
            .and_then(|e| e.to_str())
        else {
            continue;
        };
        if !ARTIFACT_EXT.contains(&ext.to_ascii_lowercase().as_str()) {
            continue;
        }
        // 真实缺陷（2026-11-21）：标题写「产物写入 artifacts/muse-canvas-batch-01/，
        // 至少包含 design-spec.md」时，裸文件名曾被拿到工作区**根目录**核验 → 文件
        // 明明生成在子目录却判缺失，触发无休止重规划。裸文件名必须继承最近的产物
        // 目录；已带分隔符的路径保持原样。
        let mut path = tok.to_string();
        let has_sep = tok.contains('/') || tok.contains('\\');
        if !has_sep {
            if let Some(dir) = dir_re
                .find_iter(&title[..m.start()])
                .map(|d| d.as_str())
                .filter(|d| !d.is_empty() && *d != "/" && *d != "\\")
                .last()
            {
                path = format!("{dir}{tok}");
            }
        }
        if !out.iter().any(|p| p == &path) {
            out.push(path);
        }
    }
    out
}

/// 计划子步骤的**单产物契约**：把本步限定在自己声明的路径上。
///
/// 真实缺陷（2026-11-21）：步骤 prompt 带完整用户输入，模型看到“另一份文件也还没做”
/// 就会在文档步里顺手把 HTML 也写了，下一步再重写一遍；token 翻倍后直接 hard_cap。
/// 没有声明产物的分析/检索步返回空串，不施加约束。
fn step_scope_hint(title: &str) -> String {
    let targets = step_target_paths(title);
    if targets.is_empty() {
        return String::new();
    }
    format!(
        "\n本步唯一交付路径：{}\n只允许创建/修改这些路径；其他交付物由后续步骤负责，\
         不要在本步创建、重写或预生成。",
        targets.join("、")
    )
}

/// 计划子步骤任务头的三个字面部件：`【计划子步骤 <步骤号>｜<标题>】` + 换行 + 目标标签。
///
/// 构造（`run` 里的 `step_task`）与解析（[`substep_title`]）共用这一组：格式只在这里定义，
/// 改任一部件时两处一起变。标题本身可能含 `】`，所以头部结束符带上换行与目标标签。
pub(crate) const SUBSTEP_HEAD: &str = "【计划子步骤 ";
pub(crate) const SUBSTEP_TITLE_SEP: &str = "｜";
pub(crate) const SUBSTEP_HEAD_END: &str = "】\n整体目标：";

/// 从计划子步骤的任务文本里取回**步骤标题**；不是这个格式时返回 `None`。
///
/// 消费方是工作账本：账本的 `Goal` 槽要向用户说明「本回合在做什么」，不能把
/// 「【计划子步骤 step-2｜…】\n整体目标：…」这层写给模型看的包装原样显示出来
/// （2026-11-25 实机回合里目标槽混进了整段包装文本）。
pub(crate) fn substep_title(task: &str) -> Option<&str> {
    let rest = task.strip_prefix(SUBSTEP_HEAD)?;
    let sep = rest.find(SUBSTEP_TITLE_SEP)?;
    let end = rest.find(SUBSTEP_HEAD_END)?;
    if end <= sep {
        return None;
    }
    let title = rest[sep + SUBSTEP_TITLE_SEP.len()..end].trim();
    (!title.is_empty()).then_some(title)
}

/// 停止原因 → 面向用户的文案。
///
/// 绝不把内部枚举（`not_armed` / `stale_revision` …）原样写进用户可见的回复：
/// 用户曾看到「计划执行结束（not_armed）。」这种只有实现者才读得懂的收尾语。
fn stopped_reason_text(reason: &str) -> &'static str {
    match reason {
        "completed" => "计划已执行完毕，但没有产生可复述的结论。",
        "paused" => "目标已被暂停，计划随之停止。恢复目标后可继续。",
        "pending_confirmation" => "计划已保留，请先核对外部动作的回执。",
        "blocked" => "目标已被标记为阻塞，计划随之停止。",
        "complete" => "目标已完成，计划随之停止。",
        "partial" => "计划部分完成：失败/阻塞的分支已保留，其余分支的结论仍可交付。",
        "failed" => "计划执行失败：没有可交付的完成步骤。",
        "cancelled" => "计划已取消。",
        "superseded" => "计划已被新的修订取代，本次运行停止。",
        "not_armed" => "目标当前未激活（重开后需重新激活目标），计划未继续执行。",
        "stale_revision" => "目标已被其他操作修改，为避免冲突计划已停止。",
        "max_goal_rounds" => "已达目标轮次上限，计划已停止。",
        "max_steps" => "已达单次运行的步骤上限，计划已停止。",
        _ => "计划已停止。",
    }
}

/// 计划驱动长执行入口。
///
/// 调用方保证已通过 [`should_auto_decompose`] 判定（本函数内部也会兜底复核）。
/// 事件经 `bus` 回流网关 → 前端；返回的 `OrchestrationOutcome` 由调用方包装
/// `session.event.router_decision` + `session.event.done` 富收据。
/// `experience_hint` 为可选的系统提示注入片段（如跨项目记忆），随每个子步骤
/// 编排器一并注入；空串时行为与旧版完全一致。
/// `cache` 为可选的共享前缀缓存（v9）：长任务各步骤复用同一缓存，可重复请求
/// 命中不重复预填充；None 时每步骤自建缓存。
/// `mode` 为当前**运行时模式**：计划路径据此经 [`mode_route`] 应用模式偏置
/// （MSC-2），使「切换模式 → 编排路径是否真实改变」在计划路径上同样可观测。
/// 计划运行期间的上下文台账订阅句柄。
///
/// 计划路径的事件同步发布到**网关总线**（见 `gateway::chat` 中 `run_autonomous` 调用点
/// 的注释），**不**经过 gateway 私总线桥 —— 那条桥只覆盖 bloom/单回合路径。因此计划路径的
/// 工具开销此前在令牌台账里**完全漏记**（`context_status` 偏低 → 压缩触发过晚）。
///
/// 这里在计划运行期间订阅本会话事件流补记；与 bloom 路径**互不重叠**（两者走不同总线，
/// 且同一回合只会走其中一条路径）。`Drop` 时 abort，避免任何早退路径泄漏后台任务。
struct LedgerTap(tokio::task::JoinHandle<()>);

impl LedgerTap {
    /// 订阅 `{session}.*`，把工具调用参数 / 工具结果计入令牌台账。
    fn spawn(bus: &Arc<EventBus>, session: &str) -> Self {
        let mut rx = bus.subscribe(&format!("{session}.*"));
        let sess = session.to_string();
        let handle = tokio::spawn(async move {
            // 工具入参缓存：ToolCall 带 input、ToolResult 不带，按 call_id 配对后再落盘。
            let mut pending_inputs: std::collections::HashMap<String, String> =
                std::collections::HashMap::new();
            while let Some(env) = rx.recv().await {
                let payload = &env.payload;
                // 记账口径保持原样（ToolResult 只认 `result`），但**落盘**要更宽容：
                // 部分工具（web_search 等）只在 `summary` 里给结果，按 `result` 取会整条丢掉。
                let persist_body = ["result", "output", "summary"].iter().find_map(|k| {
                    payload
                        .get(*k)
                        .filter(|v| !v.is_null())
                        .map(|v| match v.as_str() {
                            Some(s) => s.to_string(),
                            None => v.to_string(),
                        })
                        .filter(|s| !s.trim().is_empty())
                });
                let value = match env.r#type {
                    EventType::ToolCall => payload.get("input"),
                    EventType::ToolResult => payload.get("result"),
                    _ => None,
                };
                let tool = payload
                    .get("name")
                    .and_then(|n| n.as_str())
                    .unwrap_or("tool");
                let call_id = ["id", "tool_use_id"]
                    .iter()
                    .find_map(|k| payload.get(*k).and_then(|v| v.as_str()))
                    .filter(|s| !s.trim().is_empty());
                let body = value.and_then(|v| {
                    if v.is_null() {
                        return None;
                    }
                    Some(match v.as_str() {
                        Some(s) => s.to_string(),
                        None => v.to_string(),
                    })
                });
                // 计划路径的 ToolResult 与引擎侧共用同一 `id` 幂等键：若某步已由
                // `Message::Tool` 入上下文处（引擎）记过，这里不再重复计数。
                match env.r#type {
                    EventType::ToolCall => {
                        let Some(text) = body else { continue };
                        // 入参与引擎侧共用 slot=in 幂等键（谁先记谁生效，不重复计数）。
                        crate::context::session::record_tool_input_event_fallback(
                            &sess, call_id, tool, &text,
                        );
                        if let Some(id) = call_id {
                            pending_inputs.insert(id.to_string(), text.clone());
                        }
                        pending_inputs.insert(tool.to_string(), text);
                    }
                    EventType::ToolResult => {
                        if let Some(text) = body.as_deref() {
                            crate::context::session::record_tool_output_event_fallback(
                                &sess, call_id, tool, text,
                            );
                        }
                        // 复盘证据：计划路径不经过网关私总线桥，工具行只能在这里落盘。
                        let Some(evidence) = persist_body.or(body) else {
                            continue;
                        };
                        let input = call_id
                            .and_then(|id| pending_inputs.remove(id))
                            .or_else(|| pending_inputs.remove(tool))
                            .unwrap_or_default();
                        let elapsed_ms = payload
                            .get("elapsed_ms")
                            .or_else(|| payload.get("elapsedMs"))
                            .and_then(|v| v.as_u64());
                        let ok = payload.get("ok").and_then(|v| v.as_bool()).or_else(|| {
                            payload
                                .get("is_error")
                                .and_then(|v| v.as_bool())
                                .map(|is_err| !is_err)
                        });
                        crate::persistence::session::append_tool_activity(
                            &sess, call_id, tool, &input, &evidence, elapsed_ms, ok,
                        );
                    }
                    _ => {}
                }
            }
        });
        Self(handle)
    }
}

impl Drop for LedgerTap {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// 状态字符串是否已落终态（runner 的循环出口）。
fn is_terminal_status(status: &str) -> bool {
    matches!(
        status,
        "completed" | "cancelled" | "superseded" | "partial" | "failed"
    )
}

/// 当前 run 的累计 token（`usage.task_cost` 的 `total_tokens`；无台账时如实返回 0）。
fn run_tokens(run_id: &str) -> u64 {
    crate::usage::task_cost(&json!({ "runId": run_id }))
        .get("total_tokens")
        .and_then(Value::as_u64)
        .unwrap_or(0)
}

/// 步骤「同类」判定：优先取角色徽标 `[HTML]` / `[检索]`，否则取标题首个词。
///
/// 用于「同类步骤连续失败」触发条件——同一角色的步骤反复失败说明该分支的
/// 策略/工具选择有问题，继续硬跑只会重复烧额度。
fn step_kind(title: &str) -> String {
    let t = title.trim();
    if let Some(rest) = t.strip_prefix('[') {
        if let Some((kind, _)) = rest.split_once(']') {
            let kind = kind.trim();
            if !kind.is_empty() {
                return kind.to_string();
            }
        }
    }
    t.split_whitespace().next().unwrap_or("").to_string()
}

/// 尾部连续同类失败的次数。
fn same_kind_streak(kinds: &[String]) -> usize {
    let Some(last) = kinds.last() else {
        return 0;
    };
    kinds.iter().rev().take_while(|k| *k == last).count()
}

/// 写一条步骤检查点（产物路径取步骤标题里声明的交付物）。
#[allow(clippy::too_many_arguments)]
fn checkpoint_step(
    run_id: &str,
    session: &str,
    step_id: &str,
    title: &str,
    status: &str,
    elapsed_ms: u64,
    tokens: u64,
    token_scope: &str,
    error: Option<&str>,
) {
    let artifacts = step_target_paths(title);
    plan::checkpoint::record_step(&plan::checkpoint::StepCheckpoint {
        run_id,
        session_id: session,
        step_id,
        status,
        artifacts: &artifacts,
        elapsed_ms,
        tokens,
        token_scope,
        error,
    });
}

/// 同一步骤 + 同一原因只允许一次自动重规划。
///
/// 全局上限 [`plan::MAX_AUTO_REPLANS_PER_RUN`] 只能保证「最多烧 3 次」，不能阻止
/// 三次都撞在同一根因上。这里按 `(reason_code, step_kind, step_id)` 记指纹：
/// 第二次出现时不再生成新修订，改为发布一条带修复建议的进度事件，让回路按真实
/// 失败收口，而不是继续「重规划 → 再失败 → 再重规划」。
#[derive(Debug, Default)]
struct ReplanGate {
    attempts: HashMap<(String, String, String), u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ReplanDecision {
    allowed: bool,
    attempts: u32,
    hint: Option<String>,
}

const NO_REPLAN_ATTEMPTS: u32 = 0;
const FIRST_REPLAN_ATTEMPT: u32 = 1;

impl ReplanGate {
    fn decide(&mut self, reason_code: &str, step_kind: &str, step_id: &str) -> ReplanDecision {
        let key = (
            reason_code.to_string(),
            step_kind.to_string(),
            step_id.to_string(),
        );
        let attempts = self.attempts.entry(key).or_insert(NO_REPLAN_ATTEMPTS);
        *attempts += FIRST_REPLAN_ATTEMPT;
        if *attempts == FIRST_REPLAN_ATTEMPT {
            ReplanDecision {
                allowed: true,
                attempts: FIRST_REPLAN_ATTEMPT,
                hint: None,
            }
        } else {
            ReplanDecision {
                allowed: false,
                attempts: *attempts,
                hint: Some(replan_stalled_hint(
                    reason_code,
                    step_kind,
                    step_id,
                    *attempts,
                )),
            }
        }
    }
}

fn replan_stalled_hint(reason_code: &str, step_kind: &str, step_id: &str, attempts: u32) -> String {
    format!(
        "已尝试 {attempts} 次自动重规划（原因 {reason_code}，步骤 {step_id}/{step_kind}），\
         同一失败再次出现，说明重规划没有改变根因。建议：停止重复重规划，改为缩小该步\
         范围、换用不同工具或参数，或先补齐缺失的前置条件/产物；仍无法推进时向用户\
         说明阻塞点并请求补充信息。"
    )
}

/// 记录被抑制的重规划。复用 `Progress` 事件（不新增事件类型/RPC/UI），
/// 前端忽略未知 `kind`；排障与后续审计能看到「为什么这次没有再规划」。
fn publish_replan_stalled(
    bus: &Arc<EventBus>,
    session: &str,
    run_id: &str,
    reason_code: &str,
    step_kind: &str,
    step_id: &str,
    decision: &ReplanDecision,
) {
    publish_plan(
        bus,
        session,
        EventType::Progress,
        json!({
            "kind": "plan_replan_stalled",
            "runId": run_id,
            "reasonCode": reason_code,
            "stepKind": step_kind,
            "stepId": step_id,
            "attempts": decision.attempts,
            "hint": decision.hint,
        }),
    );
}

/// 先过指纹闸门，再生成新修订；返回是否真的重规划成功。
#[allow(clippy::too_many_arguments)]
fn attempt_replan(
    gate: &mut ReplanGate,
    bus: &Arc<EventBus>,
    session: &str,
    run_id: &str,
    reason_code: &str,
    step_kind: &str,
    step_id: &str,
    detail: &str,
    prompt: &str,
) -> bool {
    let decision = gate.decide(reason_code, step_kind, step_id);
    if !decision.allowed {
        publish_replan_stalled(
            bus,
            session,
            run_id,
            reason_code,
            step_kind,
            step_id,
            &decision,
        );
        return false;
    }
    try_auto_replan(bus, session, run_id, reason_code, detail, prompt).is_some()
}

/// 自动重规划 + 结构化 `plan_replan` 事件（原因码 / 旧计划 diff / 保留步数）。
fn try_auto_replan(
    bus: &Arc<EventBus>,
    session: &str,
    run_id: &str,
    reason_code: &str,
    detail: &str,
    prompt: &str,
) -> Option<plan::AutoReplanReport> {
    let report = plan::auto_replan_run(run_id, reason_code, detail, prompt)?;
    publish_plan(
        bus,
        session,
        EventType::Progress,
        json!({
            "kind": "plan_replan",
            "reasonCode": report.reason_code,
            "runId": report.run_id,
            "previousRevisionId": report.previous_revision_id,
            "revisionId": report.revision_id,
            "planId": report.plan_id,
            "stepsChanged": report.steps_changed,
            "carriedOverSteps": report.carried_over_steps,
            "removedSteps": report.removed_steps,
            "skippedSteps": report.carried_over_steps,
            "diff": report.diff,
        }),
    );
    if let Some(run) = plan::plans_checklist(&json!({ "runId": run_id })).get("run") {
        publish_plan(
            bus,
            session,
            EventType::PlanRun,
            json!({ "plan_run": run.clone() }),
        );
    }
    // 新修订同步给方案卡：界面需要看到「重规划后的计划」，而不是只有一条进度事件。
    if let Some(rev) = plan::get_revision_view(&report.revision_id) {
        publish_plan(
            bus,
            session,
            EventType::PlanRevision,
            json!({
                "plan_revision": rev,
                "replanned": true,
                "reasonCode": report.reason_code,
                "previousRevisionId": report.previous_revision_id,
            }),
        );
    }
    Some(report)
}

/// 结构化 `plan_resume` 事件（恢复步数 / 跳过步数 / 起点）。
fn publish_resume_event(bus: &Arc<EventBus>, session: &str, report: &plan::RunResumeReport) {
    publish_plan(
        bus,
        session,
        EventType::Progress,
        json!({
            "kind": "plan_resume",
            "reasonCode": "checkpoint_recovery",
            "runId": report.run.run_id,
            "wasInterrupted": report.was_interrupted,
            "reopenedStepId": report.reopened_step,
            "resumedFromStepId": report.resumed_from_step,
            "restoredSteps": report.restored_steps,
            "skippedSteps": report.skipped_steps,
            "remainingSteps": report.remaining_steps,
            "orphanedSteps": report.orphaned_steps,
        }),
    );
}

/// 失败后的统一收口：写检查点 + 发布运行快照 + 判断是否还有旁支可跑。
///
/// 返回 `true` 表示整条 run 已落终态（`partial` / `failed`），调用方应跳出循环。
fn record_step_failure(
    bus: &Arc<EventBus>,
    session: &str,
    run_id: &str,
    sid: &str,
    title: &str,
    elapsed_ms: u64,
    reason: &str,
) -> bool {
    checkpoint_step(
        run_id,
        session,
        sid,
        title,
        "failed",
        elapsed_ms,
        0,
        "step",
        Some(reason),
    );
    let Some(report) = plan::fail_step_run(run_id, sid, reason) else {
        return true;
    };
    if let Some(run) = plan::plans_checklist(&json!({ "runId": run_id })).get("run") {
        publish_plan(
            bus,
            session,
            EventType::PlanRun,
            json!({ "plan_run": run.clone() }),
        );
    }
    is_terminal_status(&report.run.status.to_string())
}

pub async fn run_autonomous(
    config: Config,
    prompt: String,
    session: String,
    bus: Arc<EventBus>,
    experience_hint: String,
    cache: Option<Arc<crate::cache::PrefixCache>>,
    mode: ModeKind,
) -> anyhow::Result<OrchestrationOutcome> {
    if !qualifies(&config, &prompt) {
        return Err(anyhow::anyhow!(
            "run_autonomous 仅用于复杂/项目型任务，当前输入不满足"
        ));
    }
    // 模式路由偏置（MSC-2/Gap2）：计划路径也必须参考 mode_route 并应用 bias_strategy。
    // 原子子步骤的编排形态下界随模式抬升：Plan→Solo / Agent→Solo / Ensemble→ExpertTeam /
    // Bloom→DualLeader / Omni→Cluster。修复「计划路径完全无视运行时模式、五档事件流相同」。
    let route = mode_route(mode);
    let step_shape = route.bias_strategy(AgentMode::Solo);
    // 工作区根：会话已绑定项目目录时用它，未绑定才回落默认根（应用数据目录 / cwd）。
    // 子步骤编排器与完成门禁必须用**同一个**根 —— 早先两者都硬编码默认根，于是项目会话
    // 的产物被写到应用数据目录，而模型在系统提示里也被告知「未绑定项目目录」。
    // 绑定来源取台账（`bind_session_project` 由 chat.send 的 workspaceId 写入），
    // 与网关 `resolve_session_project` 的持久化层是同一份事实。
    let workspace = crate::context::session::session_project(&session)
        .map(std::path::PathBuf::from)
        .unwrap_or_else(crate::orchestration::default_workspace_root);
    let gate = CompletionGate::new();
    let shell: Arc<dyn ShellRunner> = Arc::new(RealShellRunner);
    let max_steps = config.plan.max_steps.max(1);
    let ckpt_every = config.plan.checkpoint_interval_steps.max(1);
    let heartbeat_s = config.plan.heartbeat_interval_s.max(MIN_HEARTBEAT_SECS as i64);

    // 1) 自动拆解 + 落库修订（会话归属随首条事件一起落库）
    let created = plan::plans_create(&json!({ "prompt": prompt, "session": session }));
    let Some(rev) = created.get("revision") else {
        let why = created
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("未知");
        return Err(anyhow::anyhow!("自动拆解失败：{why}"));
    };
    let mut revision_payload = json!({ "plan_revision": rev.clone() });
    // D-05/T08：同需求指纹命中「上次跑通」的计划时，随事件把复用候选一并下发
    // （不静默复用；前端 PlanCard 据此出现「继续上次计划」按钮）。
    if let Some(candidate) = created.get("reuse_candidate") {
        if !candidate.is_null() {
            revision_payload["reuse_candidate"] = candidate.clone();
        }
    }
    publish_plan(&bus, &session, EventType::PlanRevision, revision_payload);

    // 1.5) 计划审批闸门（可选：`plan.require_approval`）
    //
    // 历史缺陷：`plan::approval::PlanApproval` 这个状态机**零调用点** —— 模块文档写着
    // 「Plan-mode 审批闭环」，而执行链路上根本没有任何审批：`plan.auto_decompose`
    // 默认 true ⇒ 复杂任务自动拆解后**直接**跑满 `max_steps` 步。这里把状态机接到真实
    // 决策点：开启闸门时先抬升一次审批，**未批准绝不启动运行实例**（fail-closed）。
    //
    // 复用既有裁决面（`approval_registry` + 控制台 2s 轮询的 `/api/approvals`）：
    // 控制台的审批卡片因此**无需任何新 UI** 就能裁决计划审批；TUI 靠 Approval 事件。
    if config.plan.require_approval {
        let plan_args = json!({
            "revisionId": rev["revisionId"],
            "steps": rev["steps"].as_array().map(|a| a.len()).unwrap_or_default(),
            "maxSteps": max_steps,
        });
        let policy = crate::guard::approval_policy::global().evaluate(
            &crate::guard::approval_policy::ApprovalInput {
                tool: "plan.run",
                args: &plan_args,
                unattended: false,
                workspace: Some(workspace.as_path()),
            },
        );
        if policy.level == crate::guard::approval_policy::ApprovalLevel::Deny {
            let why = format!(
                "APPROVAL_DENIED_BY_POLICY: {}（规则 {}）",
                policy.reason,
                policy.rule.as_deref().unwrap_or("unmatched")
            );
            publish_plan(
                &bus,
                &session,
                EventType::Error,
                json!({ "message": why, "code": "PLAN_APPROVAL_DENIED_BY_POLICY" }),
            );
            return Err(anyhow::anyhow!(why));
        }
        // `Allow` 时无需挂起；`Ask` 才进入下方真实审批轨道。
        if policy.level == crate::guard::approval_policy::ApprovalLevel::Ask {
            let mut plan_approval = plan::approval::PlanApproval::new();
            plan_approval.submit()?;
            let gate = Arc::new(crate::guard::gateway::ApprovalGate::default());
            let reason = format!(
                "计划已拆解为 {} 步（最大自主执行 {} 步），需你确认后才开始执行",
                rev["steps"].as_array().map(|a| a.len()).unwrap_or_default(),
                max_steps
            );
            // 多 pending：审批门可同时挂起多条（计划审批不再与其它挂起项互斥）。
            let pending = gate.request_with(crate::guard::gateway::ApprovalRequest {
                tool: "plan.run".to_string(),
                args: rev.to_string(),
                risk: RiskLevel::High,
                origin: crate::guard::gateway::ApprovalOrigin::default(),
                session: Some(session.clone()),
                turn: None,
                task: Some(rev["revisionId"].as_str().unwrap_or_default().to_string()),
                unattended: false,
                interactive: None,
                timeout: None,
                policy_rule: policy.rule.clone(),
                policy_reason: Some(policy.reason.clone()),
            });
            crate::guard::approval_registry::global_registry().register(gate.clone(), &pending);
            publish_plan(
                &bus,
                &session,
                EventType::Approval,
                json!({
                    "id": pending.id,
                    "approval_id": pending.id,
                    "tool": "plan.run",
                    "tool_name": "plan.run",
                    "risk": "high",
                    "reason": reason,
                    "policy_rule": policy.rule,
                    "policy_reason": policy.reason,
                    "session_key": session,
                    "key": session,
                    "args": rev.to_string(),
                    "intent": {
                        "kind": "execute",
                        "scope": format!("将按计划自主执行最多 {} 步（每步都会真实调用模型与工具）", max_steps),
                        "side_effects": ["产生真实模型调用与工具执行，消耗预算"],
                    },
                    "source": "plan.runner",
                }),
            );
            // 等待裁决（与 chain::executor / agent::tool_cycle 共用 ApprovalGate::wait）
            let outcome = gate.wait(&pending).await;
            crate::guard::approval_registry::global_registry().unregister(&pending.id);
            match outcome {
                crate::guard::gateway::ApprovalOutcome::Approved => {
                    let _ = plan_approval.approve();
                    publish_plan(
                        &bus,
                        &session,
                        EventType::PlanRevision,
                        json!({ "plan_approval": "approved", "settled": true }),
                    );
                }
                other => {
                    let why = match other {
                        crate::guard::gateway::ApprovalOutcome::Timeout => "审批超时",
                        _ => "审批被拒绝",
                    };
                    let _ = plan_approval.reject(why);
                    publish_plan(
                        &bus,
                        &session,
                        EventType::PlanRevision,
                        json!({ "plan_approval": "rejected", "settled": true, "why": why }),
                    );
                    publish_plan(
                        &bus,
                        &session,
                        EventType::Error,
                        json!({
                            "message": format!("{why}：计划已生成但未执行，可在计划页显式启动"),
                            "code": "PLAN_APPROVAL_REJECTED",
                        }),
                    );
                    return Err(anyhow::anyhow!(
                        "{why}：计划未执行（fail-closed）。计划已保留，可在计划页显式启动。"
                    ));
                }
            }
        }
    }

    // 2) 启动运行实例
    let revision_id = rev["revisionId"].as_str().unwrap_or("").to_string();
    let started = plan::plans_run(&json!({ "revisionId": revision_id, "session": session }));
    let Some(run) = started.get("run") else {
        return Err(anyhow::anyhow!(
            "计划运行启动失败：{}",
            started
                .get("error")
                .and_then(Value::as_str)
                .unwrap_or("未知")
        ));
    };
    let run_id = run["runId"].as_str().unwrap_or("").to_string();
    publish_plan(
        &bus,
        &session,
        EventType::PlanRun,
        json!({ "plan_run": run.clone() }),
    );

    // 3) 长时任务注册（心跳 + 检查点，跨会话续跑）
    let lrt_id = {
        let mut g = long_running::global()
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        g.register(&prompt, heartbeat_s)
    };

    // 上下文令牌台账：补记 plan 路径的工具开销（详见 [`LedgerTap`]）。
    let _ledger_tap = LedgerTap::spawn(&bus, &session);

    let mut lead_replies: Vec<String> = Vec::new();
    // 预算按**整条 run**计：续跑时已完成步骤也要算进去，否则 resume 会额外多跑 max_steps。
    let mut completed_steps = plan::completed_step_count(&run_id);
    let mut stopped_reason = "completed";
    let mut failed_step: Option<String> = None;
    // 「同类步骤连续失败」触发自动重规划（阈值复用 team::stop 的重复上限）。
    let mut failure_kinds: Vec<String> = Vec::new();
    let mut replan_gate = ReplanGate::default();
    let mut budget_replanned = false;
    // Goal 状态机是可选护栏：无 armed goal 时保持既有 plan runner 行为。
    // 有目标时每次 dispatch 前都必须先以 race-fenced revision 预留一轮。
    let mut goal_guard = GoalRunnerGuard::from_global();
    // 遥测（C1：任务执行质量）：累计成功 dispatch 的 LLM 调用数与耗时。
    // 失败/重试/超时的 dispatch 不纳入 total_elapsed_ms，但计划每步无论成败都有
    // LLM 往返；为保持「1 次 dispatch = 1 次 LLM 调用」的真实语义，仅统计进入成功
    // 分支的 dispatch（Solo 路径，单次调用）。两者在收尾处回填进 OrchestrationOutcome。
    let mut llm_call_count: u64 = 0;
    let mut total_elapsed_ms: u64 = 0;
    // C3 状态监控：记录每步真实耗时（毫秒），供平均单步耗时 → 剩余 ETA 估算。
    // run 启动但尚无完成步骤时 ETA 为 0（前端降级显示进度条，不虚报时间）。
    let mut step_elapsed_hist: Vec<u64> = Vec::new();

    // 4) 逐步执行
    while let Some((sid, title)) = current_step(&run_id) {
        match goal_guard.begin_global() {
            GoalGuardDecision::ContinueLegacy | GoalGuardDecision::Continue { .. } => {}
            GoalGuardDecision::Stopped { reason, .. } => {
                stopped_reason = reason.as_str();
                tracing::info!(session = %session, run_id = %run_id,
                    reason = stopped_reason, "自治目标终态护栏停止计划运行");
                // Close the plan run as cancelled so a Goal terminal state never
                // leaves an orphaned running plan behind.
                // C3：取消侧必须沿事件总线广播 PlanRun 终态，使 Web/GUI 状态流闭环。
                cancel_and_broadcast(&bus, &session, &run_id);
                break;
            }
        }
        // 「预算接近上限」触发一次自动重规划（硬停之前给计划一次收缩/重排的机会）。
        let done_steps = plan::completed_step_count(&run_id);
        if !budget_replanned && plan::budget_near_limit(done_steps, max_steps) {
            budget_replanned = true;
            let detail = format!("已完成 {done_steps}/{max_steps} 步，预算接近上限");
            if attempt_replan(
                &mut replan_gate,
                &bus,
                &session,
                &run_id,
                "budget_near_limit",
                "",
                "run",
                &detail,
                &prompt,
            ) {
                completed_steps = plan::completed_step_count(&run_id);
                continue;
            }
        }
        completed_steps += 1;
        if completed_steps > max_steps {
            stopped_reason = "max_steps";
            tracing::warn!(session = %session, run_id = %run_id, steps = completed_steps,
                "计划执行达 max_steps 上限，自动停止");
            cancel_and_broadcast(&bus, &session, &run_id);
            break;
        }

        // 步骤间上下文渐进压缩（防长窗口爆掉）
        compact_if_needed(&session, &bus);

        // 子步骤任务文本：步骤标题 + 整体目标上下文。
        // 真实缺陷（2026-11-21）：计划步骤把完整用户 prompt 原样带入，模型看到
        // 另一份产物也去做，导致“文档步”先写 HTML、下一步再重写一遍，token 翻倍
        // 并直接撞上 hard_cap。步骤声明了产物路径时，必须把本步写成**单产物契约**。
        let step_scope = step_scope_hint(&title);
        let step_task = format!(
            "{SUBSTEP_HEAD}{sid}{SUBSTEP_TITLE_SEP}{title}{SUBSTEP_HEAD_END}{prompt}{step_scope}\n\n请完成上述子步骤，输出有依据的结论；不要展开其他子步骤。"
        );

        let mut orch = Orchestrator::new_with_workspace_credentials_cache(
            config.clone(),
            workspace.clone(),
            None,
            cache.clone(),
        );
        orch.set_event_bus(bus.clone(), session.clone());
        // 模式偏置（MSC-2/Gap2）：子步骤编排器的运行时模式 = 当前模式，使 mode_route 分派
        // 真实生效（Ensemble → 多 Agent 强编排；Bloom/Omni → 并行编排入口）。
        orch.set_mode(mode);
        // 仅当模式偏置后的子步骤形态为 Solo（Plan/Agent）时强制 Solo：原子任务无需升级为
        // 多 Agent 策略（浪费额度且易失控挂起）。Ensemble/Bloom/Omni 档保留 mode_route 分派，
        // 使子步骤真实走 ExpertTeam / 并行编排——这是「模式切换真实改变执行路径」的核心。
        orch.set_force_solo(matches!(step_shape, AgentMode::Solo));
        // 计划子步骤带工具执行（Gap1/Gap3）：Solo 步骤真实调用 write_file 等把产物落盘，
        // 而非只输出文本。Plan 档的写类工具由 tool_cycle 的运行时模式裁决硬拒绝
        // （产物不落盘 → 完成门禁阻断 → 终态 partial），非 Plan 档放行（产物真实落盘）。
        orch.set_solo_with_tools(true);
        // 计划子步骤：编排决策由方案卡一次性呈现，子步骤不再复述决策（A2/A3）。
        orch.bind_plan_step(&run_id, &sid);
        // v3.3 步骤开始进度事件：携带 stepIndex/stepsTotal/percent + taskKind 标签，
        // WebUI 据此渲染「第 n/N 步」进度条与任务类型徽章（编码/文档/对话…）。
        {
            let intent = crate::intent::Classifier::new().classify(&title).intent;
            let (idx, total) = plan::plan_run_progress(&run_id);
            // C3 状态监控：每阶段时间估计——以已完成步骤耗时的均值 × 剩余步数（含当前步）。
            // 无完成样本时 ETA=0，前端降级为纯进度条，避免虚报。
            let remaining_steps = total.saturating_sub(idx.saturating_sub(1));
            let (avg_ms, eta_ms) = step_timing_estimate(&step_elapsed_hist, remaining_steps);
            publish_plan(
                &bus,
                &session,
                EventType::Progress,
                json!({
                    "kind": "step_progress",
                    "stepId": sid,
                    "stepTitle": title,
                    "stepIndex": idx,
                    "stepsTotal": total,
                    "percent": if total > 0 { ((idx.saturating_sub(1)) as f64 / total as f64 * 100.0) as u32 } else { 0 },
                    "phase": "started",
                    "elapsedMs": total_elapsed_ms,
                    "etaMs": eta_ms,
                    "avgStepMs": avg_ms,
                    "taskKind": intent.task_label(),
                }),
            );
        }
        // 跨项目记忆等提示随子步骤编排注入（空串自动跳过）
        if !experience_hint.is_empty() {
            orch.set_experience_hint(experience_hint.clone());
        }
        // 步骤执行 + 瞬时失败退避重试（v 完成性补强）：
        // 治理门/宪法/反思门禁的拒绝是确定性裁决，绝不重试（重试无意义且烧额度）；
        // 网络/超时/5xx 等瞬时错误按自适应预算退避重试（Standard 3 次，Deep 5 次）。
        // 每一步包裹**总**墙钟预算（按整体目标分档）：用单调递减的剩余时间包装
        // 单次 dispatch，任何单步 LLM/工具调用若无限挂起（连接停滞、远端无响应），
        // 预算耗尽即判定为可重试瞬时错误并终止本步，绝不让一个卡死的子步骤拖垮整个
        // 计划闭环（对应「任务执行效果垃圾」的真实根因——无界挂起）。
        let mut last_err: Option<anyhow::Error> = None;
        let mut step_outcome = None;
        let step_started_at = std::time::Instant::now();
        // 步骤 token 增量：本步 dispatch 前后的 run 累计差（无台账时如实为 0）。
        let tokens_before = run_tokens(&run_id);
        let step_budget = plan_step_budget(&prompt);
        let step_retries = plan_step_retries(&prompt);
        let step_deadline =
            tokio::time::Instant::now() + std::time::Duration::from_secs(step_budget);
        for attempt in 0..step_retries {
            if attempt > 0 && plan::step_needs_confirmation(&run_id, &sid) {
                break;
            }
            let remaining = step_deadline.saturating_duration_since(tokio::time::Instant::now());
            if remaining.is_zero() {
                last_err = Some(anyhow::anyhow!(
                    "子步骤 {sid} 执行超出总预算 {step_budget}s，疑似远端无响应"
                ));
                break;
            }
            // C1 遥测：记录本步 dispatch 起始时刻，成功后据此统计耗时。
            // M3-D2 成本归因：dispatch 期间把 RUN_ID 挂进 task-local，让 usage::record
            // 把本步 LLM 用量按 run 归因（成本卡片可读 usage.taskCost）。
            let t0 = std::time::Instant::now();
            let dispatched = tokio::time::timeout(
                remaining,
                with_step_scope(&session, &run_id, orch.dispatch(&step_task)),
            )
            .await;
            match dispatched {
                Ok(Ok(outcome)) => {
                    let elapsed_ms = t0.elapsed().as_millis() as u64;
                    step_elapsed_hist.push(elapsed_ms);
                    llm_call_count += 1;
                    total_elapsed_ms += elapsed_ms;
                    step_outcome = Some(outcome);
                    break;
                }
                Ok(Err(e)) => {
                    let msg = e.to_string();
                    if !is_retryable_step_error(&e) || attempt + ATTEMPT_STEP >= step_retries {
                        last_err = Some(e);
                        break;
                    }
                    tracing::warn!(
                        session = %session, run_id = %run_id, attempt = attempt + ATTEMPT_STEP,
                        err = %msg, "步骤瞬时失败，退避重试"
                    );
                    tokio::time::sleep(std::time::Duration::from_secs((attempt + ATTEMPT_STEP) as u64)).await;
                }
                Err(_elapsed) => {
                    // 墙钟预算耗尽：视为可重试瞬时错误（确定性超时与确定性裁决不同），
                    // 若仍有重试次数则退避后重试；否则本步失败并终止本轮（沿用既有语义）。
                    let msg = format!("子步骤 {sid} 执行超出总预算 {step_budget}s，疑似远端无响应");
                    tracing::warn!(
                        session = %session, run_id = %run_id, attempt = attempt + ATTEMPT_STEP,
                        "步骤执行墙钟超时，退避重试"
                    );
                    if attempt + ATTEMPT_STEP >= step_retries {
                        last_err = Some(anyhow::anyhow!(msg));
                        break;
                    }
                    tokio::time::sleep(std::time::Duration::from_secs((attempt + ATTEMPT_STEP) as u64)).await;
                }
            }
        }
        match step_outcome {
            Some(outcome) => {
                let reply = outcome.lead_reply;
                // 步骤级产物核验（P1-2/Gap3）：步骤标题声明的产物必须**真实落盘**，
                // 否则本步不算完成——绝不出现「步骤 completed + checklist 勾选却无产物」。
                let step_targets = step_target_paths(&title);
                let missing: Vec<String> = step_targets
                    .iter()
                    .filter(|p| {
                        !gate
                            .verify_required_artifacts(&[p.as_str()], &workspace)
                            .all_ok()
                    })
                    .cloned()
                    .collect();
                if !missing.is_empty() {
                    let msg = format!(
                        "计划子步骤 {sid}（{title}）未产出声明的产物（缺失: {}），不标记完成",
                        missing.join(", ")
                    );
                    tracing::warn!(session = %session, run_id = %run_id, %msg, "步骤产物缺失");
                    crate::memory::behavior::record_behavior(
                        &session,
                        "plan_step_artifact_missing",
                        &msg,
                    );
                    // 触发条件 ①：预期产物缺失 → 先尝试自动重规划（记录原因码 + 旧计划 diff）。
                    // 同一步骤同一原因第二次出现时不再重规划，按真实失败收口。
                    if attempt_replan(
                        &mut replan_gate,
                        &bus,
                        &session,
                        &run_id,
                        "artifact_missing",
                        &step_kind(&title),
                        &sid,
                        &msg,
                        &prompt,
                    ) {
                        completed_steps = plan::completed_step_count(&run_id);
                        continue;
                    }
                    // R65/B1：错误正文改为「稳定码 + 结构化上下文」，人话化文案由前端
                    // 按码本地化（内部术语只留在 `msg` 的日志/行为记录里）。
                    bus.publish(plan_step_artifact_missing_error(
                        &session, &sid, &title, &missing,
                    ));
                    failed_step = Some(format!("{sid} {title}"));
                    let step_ms = step_elapsed_hist.last().copied().unwrap_or(0);
                    failure_kinds.push(step_kind(&title));
                    if record_step_failure(&bus, &session, &run_id, &sid, &title, step_ms, &msg) {
                        stopped_reason = "failed";
                        break;
                    }
                    // 单步失败只阻塞下游，无关旁支继续执行。
                    continue;
                }
                lead_replies.push(reply.clone());
                crate::gateway::chat::record_turn_persisted(&session, "assistant", &reply);
                crate::memory::behavior::record_behavior(
                    &session,
                    "plan_step_done",
                    &format!("{sid} {title}"),
                );
                failure_kinds.clear();
                // 步骤级检查点（先落盘再推进）：崩溃发生在 advance 之前也能从本步续跑。
                let step_ms = step_elapsed_hist.last().copied().unwrap_or(0);
                let step_tokens = run_tokens(&run_id).saturating_sub(tokens_before);
                checkpoint_step(
                    &run_id,
                    &session,
                    &sid,
                    &title,
                    "completed",
                    step_ms,
                    step_tokens,
                    "step",
                    None,
                );
                // 心跳 + 检查点（每 ckpt_every 步）
                let mut g = long_running::global()
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                let _ = g.heartbeat(&lrt_id);
                if completed_steps.is_multiple_of(ckpt_every) {
                    let _ = g.save_checkpoint(
                        &lrt_id,
                        Stage::Execute,
                        json!({
                            "runId": run_id,
                            "stepId": sid,
                            "completedSteps": completed_steps,
                            "maxSteps": max_steps,
                        }),
                    );
                }
                drop(g);
                // C3 状态监控：步骤完成时发布 phase:"finished"，带该步真实耗时
                // 与整体已用时长，前端据此展示单步耗时/ETA 余量，而非 UI 局部模拟。
                let (avg_step, _) = step_timing_estimate(&step_elapsed_hist, 0);
                if let Some(&step_ms) = step_elapsed_hist.last() {
                    publish_plan(
                        &bus,
                        &session,
                        EventType::Progress,
                        json!({
                            "kind": "step_progress",
                            "stepId": sid,
                            "stepTitle": title,
                            "phase": "finished",
                            "stepElapsedMs": step_ms,
                            "elapsedMs": total_elapsed_ms,
                            "avgStepMs": avg_step,
                        }),
                    );
                }
                // 推进运行：最后一步仅公开步骤完成，运行状态留在 running 等待门禁。
                let advanced = plan::plans_run_advance_for_verification(
                    &json!({ "runId": run_id, "advance": true }),
                );
                if let Some(r) = advanced.get("run") {
                    publish_plan(
                        &bus,
                        &session,
                        EventType::PlanRun,
                        json!({ "plan_run": r.clone() }),
                    );
                    if r["status"].as_str().is_some_and(is_terminal_status) {
                        break;
                    }
                }
            }
            None => {
                let e = last_err.unwrap_or_else(|| anyhow::anyhow!("步骤执行失败"));
                failed_step = Some(format!("{sid} {title}"));
                let msg = format!("计划子步骤 {sid} 执行失败：{e}");
                tracing::warn!(session = %session, run_id = %run_id, err = %e, "计划步骤失败");
                crate::memory::behavior::record_behavior(&session, "plan_step_failed", &msg);
                // D1：失败原因中途落库（running 行错误三列），否则 partial 收口只剩 null。
                {
                    let code = crate::agent::turn_budget::budget_code_of(&e)
                        .unwrap_or("PLAN_STEP_FAILED");
                    let manager = crate::gateway::chat::session_db();
                    let manager = manager.lock().unwrap_or_else(|e| e.into_inner());
                    let _ = manager.annotate_running_turn_attempt(&session, code, "plan_step", &msg);
                }
                // R65/B1：内层已归类（如 AUTH_FAILED）则沿用其稳定码，否则 PLAN_STEP_FAILED。
                // 用户可见文案由前端按码 + `step_id`/`step_title` 组装，不再回显内部术语。
                bus.publish(plan_step_failed_error(&session, &sid, &title, &e));
                // 失败前落最终检查点（重试耗尽后的状态可被续跑机制消费）
                {
                    let mut g = long_running::global()
                        .lock()
                        .unwrap_or_else(|e| e.into_inner());
                    let _ = g.save_checkpoint(
                        &lrt_id,
                        Stage::Execute,
                        json!({
                            "runId": run_id,
                            "stepId": sid,
                            "completedSteps": plan::completed_step_count(&run_id),
                            "maxSteps": max_steps,
                            "failedStep": format!("{sid} {title}"),
                        }),
                    );
                }
                failure_kinds.push(step_kind(&title));
                // 触发条件 ②：同类步骤连续失败（阈值复用 team::stop 的重复上限）。
                let repeated =
                    same_kind_streak(&failure_kinds) >= crate::team::stop::DEFAULT_REPEAT_LIMIT;
                if repeated {
                    let detail = format!(
                        "同类步骤（{}) 连续失败 {} 次：{msg}",
                        step_kind(&title),
                        same_kind_streak(&failure_kinds)
                    );
                    if attempt_replan(
                        &mut replan_gate,
                        &bus,
                        &session,
                        &run_id,
                        "repeated_step_failure",
                        &step_kind(&title),
                        &sid,
                        &detail,
                        &prompt,
                    ) {
                        completed_steps = plan::completed_step_count(&run_id);
                        failure_kinds.clear();
                        continue;
                    }
                }
                // 失败隔离：只阻塞下游，无关旁支继续跑；整条 run 是否收口由 store 裁决。
                let step_ms = step_started_at.elapsed().as_millis() as u64;
                if record_step_failure(&bus, &session, &run_id, &sid, &title, step_ms, &msg) {
                    stopped_reason = "failed";
                    break;
                }
                continue;
            }
        }
    }

    // 5) 全部步骤成功时保持内部待验收 running；其它路径按步骤事实先结算。
    // `partial` / `failed` 不能被循环里的临时 `stopped_reason` 覆盖成 `completed`。
    let awaiting_completion_gate = plan::run_awaits_completion_gate(&run_id);
    if !awaiting_completion_gate {
        plan::settle_run(&run_id);
    }
    match plan::run_status(&run_id).as_deref() {
        Some("paused") => stopped_reason = "pending_confirmation",
        Some("partial") => stopped_reason = "partial",
        Some("failed") if stopped_reason != "max_steps" => stopped_reason = "failed",
        Some("cancelled") => stopped_reason = "cancelled",
        Some("superseded") => stopped_reason = "superseded",
        Some("running") if stopped_reason == "completed" && !awaiting_completion_gate => {
            stopped_reason = "failed"
        }
        _ => {}
    }
    let completed_now = plan::completed_step_count(&run_id);
    let mut lead_reply = if lead_replies.is_empty() {
        format!("计划执行结束：{}", stopped_reason_text(stopped_reason))
    } else if matches!(stopped_reason, "failed" | "partial") {
        format!(
            "已完成 {completed_now} 个步骤，{} 失败/阻塞后停止；其余分支结论如下：\n\n{}",
            failed_step.unwrap_or_default(),
            lead_replies.join("\n\n")
        )
    } else {
        lead_replies.join("\n\n")
    };

    // 完成门禁（v9 完成性补强 + P1-2/Gap1 产物门禁）：聚合结论必须过四检查、且契约声明的
    // **必需产物**真实落盘才可标记 allowed——绝不硬编码放行；未放行时如实回传裁决与警告。
    let completion_verdict = if stopped_reason == "completed" {
        // 计划路径产物门禁：把契约声明的必需产物（如 output.html / presentation.pptx）
        // 作为强约束逐一核验真实落盘；缺失/为空 → MissingArtifact 阻断，终态降为 partial。
        // 这是「4 秒显示已完成却无交付物」的核心修复——此前此处硬编码 `artifacts: &[]`。
        let required = required_artifacts_for(&prompt);
        let required_refs: Vec<&str> = required.iter().map(String::as_str).collect();
        let mut verdict = gate.evaluate(
            &prompt,
            &lead_reply,
            &required_refs,
            &workspace,
            &shell,
            None,
        );
        // ── 硬约束对账（R68）──
        // 用户说「不要用占位符 / 不要省略任何条目 / 不要缩写号」时，这些要求此前只作为
        // 提示词文本存在 —— 模型遵守与否**没人核对**，正是 R64 里「产物全是占位符」的根因。
        // 这里把它变成可判定检查：从同一句 prompt 重新解析约束（与注入同源，不会漂移），
        // 然后**只查产物文件**（不查聊天正文：正文里常复述「不要占位符」，查正文必误报）。
        // 没有可读产物时如实说明「未能对账」，不假装已核对。
        if verdict.allowed {
            let (violations, checked_files) =
                check_hard_constraints(&prompt, &required, &workspace);
            if !violations.is_empty() {
                verdict.allowed = false;
                verdict
                    .blocked_by
                    .push(crate::governance::completion_gate::BlockReason::MissingArtifact);
                for v in &violations {
                    verdict.warnings.push(format!(
                        "产物违反硬约束「{}」：{}（文件已生成，需修掉后再交付）",
                        v.raw, v.detail
                    ));
                }
            } else if checked_files == 0
                && !crate::governance::WishParser::parse(&prompt)
                    .constraints
                    .is_empty()
            {
                verdict.warnings.push(
                    "硬约束已登记，但没有可读的文本产物可供对账（二进制/未声明产物），\
                     请人工确认产物是否违反上述约束"
                        .to_string(),
                );
            }
        }
        // 可选 LLM 验收（opt-in，默认关闭；fail-open）：确定性门禁放行之后，再由 LLM 复核
        // 「结果是否真的满足任务」。未启用 / 无 key / 调用失败 → 完全不影响本裁决。
        if verdict.allowed {
            if let Some(v) =
                crate::governance::verifier::verify_completion_if_enabled(&prompt, &lead_reply)
                    .await
            {
                if !v.satisfied {
                    verdict.allowed = false;
                    verdict
                        .blocked_by
                        .push(crate::governance::completion_gate::BlockReason::VerificationFailed);
                    verdict
                        .warnings
                        .push(format!("LLM 验收未通过：{}", v.reasoning));
                }
            }
        }
        // 可选自动评审（opt-in，默认关闭；fail-open）：仅阻断 blocking 级问题。
        if verdict.allowed {
            if let Some(rv) = crate::governance::review::review_completion_if_enabled(
                &prompt,
                &lead_reply,
                &workspace,
            )
            .await
            {
                if !rv.pass {
                    verdict.allowed = false;
                    verdict
                        .blocked_by
                        .push(crate::governance::completion_gate::BlockReason::VerificationFailed);
                    verdict.warnings.push(format!(
                        "自动评审未通过（{} 项阻断）：{}",
                        rv.blocking_count(),
                        rv.summary
                    ));
                }
            }
        }
        // 声明即实测：放行时也回显门禁数过的 passed/failed/unverified，
        // 让「已完成」旁边有可核对的事实，而不是只有模型自述。
        if verdict.allowed {
            if let Some(line) = verdict.verification_echo() {
                lead_reply = format!("{lead_reply}\n\n> ✅ {line}");
            }
        }
        if !verdict.allowed {
            let warns = verdict.warnings.join("；");
            lead_reply = format!("{lead_reply}\n\n[完成门禁未放行] {warns}");
            // R65/B1：完成门禁未放行——稳定码 + 中性英文兜底；具体警告 `warns` 已并入
            // 上方 `lead_reply`（用户可在正文/日志查看），错误卡不再回显内部术语。
            bus.publish(plan_completion_blocked_error(&session));
        }
        verdict
    } else {
        // 失败/max_steps 终态：不允许标记完成，如实呈现
        crate::governance::completion_gate::CompletionVerdict {
            allowed: false,
            blocked_by: vec![],
            warnings: vec![format!("任务以 {stopped_reason} 结束")],
            evidence: std::collections::HashMap::new(),
        }
    };

    // 完成门禁是最终完成度的唯一裁决：PlanRun、长时任务、checkpoint 在这里统一提交；
    // 外层 Done 继续使用同一个 completion_verdict，不再各自提前写成功再补丁式回滚。
    let final_run_status = plan::finalize_run_with_verdict(
        &run_id,
        completion_verdict.allowed,
        "completion_gate_blocked",
    )
    .unwrap_or_else(|| "failed".to_string());
    stopped_reason = match final_run_status.as_str() {
        "completed" => "completed",
        "partial" => "partial",
        "failed" => "failed",
        "cancelled" => "cancelled",
        "superseded" => "superseded",
        _ => stopped_reason,
    };
    let final_succeeded = final_run_status == "completed" && completion_verdict.allowed;
    {
        let mut g = long_running::global()
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let _ = g.heartbeat(&lrt_id);
        let terminal = if final_succeeded {
            g.complete(&lrt_id)
        } else {
            g.fail(&lrt_id)
        };
        if let Err(error) = terminal {
            tracing::warn!(run_id = %run_id, err = %error, "长时任务终态写入失败");
        }
    }
    plan::checkpoint::finalize(
        &run_id,
        match final_run_status.as_str() {
            "completed" if final_succeeded => "succeeded",
            "paused" => "paused",
            "completed" | "partial" => "partial",
            "failed" => "failed",
            _ => "cancelled",
        },
    );
    if let Some(r) = plan::plans_checklist(&json!({ "runId": run_id })).get("run") {
        publish_plan(
            &bus,
            &session,
            EventType::PlanRun,
            json!({ "plan_run": r.clone() }),
        );
    }

    let analysis = analyzer().analyze(&prompt);
    // C1 遥测：把聚合的 LLM 调用数与总耗时回填进最终编排结果，并发布一帧遥测事件。
    // 事件总线 publish 属可观测性增强；签名与 emit_thinking 一致（kind 字段区分语义）。
    bus.publish(Envelope::new(
        EventType::Thinking,
        json!({
            "text": "计划执行质量遥测",
            "kind": "plan_telemetry",
            "llm_call_count": llm_call_count,
            "total_elapsed_ms": total_elapsed_ms,
            "completed_steps": completed_steps,
            "stopped_reason": stopped_reason,
        }),
        session.clone(),
    ));
    Ok(OrchestrationOutcome {
        // 模式偏置后的**子步骤编排形态**（MSC-2/Gap2）：计划路径逐原子步骤执行，
        // 其编排形态由 mode_route 抬升（Plan/Agent→Solo、Ensemble→ExpertTeam、
        // Bloom→DualLeader、Omni→Cluster），使 router_decision.strategy 随模式真实变化。
        strategy: step_shape,
        lead_reply,
        subagent_summaries: lead_replies,
        analysis,
        completion_verdict,
        reflect_verdict: None,
        llm_call_count,
        total_elapsed_ms,
    })
}

/// 方案 markdown → 步骤执行的「整体目标」上下文。
///
/// 剔除 `**编排形态**` / `**决策理由**` 等元信息行：这些行里的策略理由文本
/// （如「单 Agent 循环即可覆盖」）会被宪法前置裁决的破坏性关键词扫描误判为
/// C1 违规（「覆盖」命中），导致已批准实施的方案步骤被治理门拦截。
fn plan_step_context(markdown: &str) -> String {
    markdown
        .lines()
        .filter(|line| {
            let t = line.trim();
            !(t.starts_with("**编排形态**") || t.starts_with("**决策理由**"))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// 步骤执行的「整体目标」：计划标题（用户原话 / 编辑后标题）+ 剔除元信息后的正文。
///
/// A4 之后方案正文**只承载步骤列表**，不再重复写 `# 计划：…`（标题是唯一派生点，
/// 卡片 `<h3>` 呈现）。故这里以 `title` 补齐目标语义，避免实现路径丢失用户原始诉求。
fn plan_goal_context(title: &str, markdown: &str) -> String {
    let body = plan_step_context(markdown);
    let t = title.trim();
    if t.is_empty() {
        body
    } else if body.trim().is_empty() {
        t.to_string()
    } else {
        format!("{t}\n\n{body}")
    }
}

/// 按既有修订逐步执行（`plans.implement` 的后台执行体）。
///
/// 与 [`run_autonomous`] 的区别：不重新拆解，直接复用修订的标题与 markdown
/// 作为整体目标，按修订步骤逐条经 Orchestrator 真实执行；进度事件经 `bus`
/// 实时回流，`run_id` 由调用方先行创建（立即返回运行中卡片）。
pub async fn run_plan_revision_steps(
    config: Config,
    revision_id: String,
    run_id: String,
    session: String,
    bus: Arc<EventBus>,
    experience_hint: String,
) -> anyhow::Result<String> {
    let Some(rev_view) = plan::get_revision_view(&revision_id) else {
        let detail = format!("Plan revision not found: {revision_id}");
        plan::fail_run_before_start(&run_id, "revision_not_found");
        if let Some(run) = plan::plans_checklist(&json!({ "runId": run_id })).get("run") {
            publish_plan(
                &bus,
                &session,
                EventType::PlanRun,
                json!({ "plan_run": run.clone() }),
            );
        }
        bus.publish(Envelope::error_structured(
            &session,
            "PLAN_REVISION_NOT_FOUND",
            "Plan revision not found.",
            json!({
                "source": "plan_runner",
                "revision_id": revision_id,
                "run_id": run_id,
                "detail": detail.clone(),
            }),
        ));
        anyhow::bail!(detail);
    };
    // 步骤「整体目标」用剔除元信息后的方案正文（标题先行补齐目标语义，见
    // `plan_goal_context`），避免决策理由文本（如「单 Agent 循环即可覆盖」）被
    // 宪法 C1 破坏性关键词扫描误判拦截。
    let title = rev_view["title"].as_str().unwrap_or("").to_string();
    let prompt = plan_goal_context(&title, rev_view["markdown"].as_str().unwrap_or(""));
    let workspace = crate::context::session::session_project(&session)
        .map(std::path::PathBuf::from)
        .unwrap_or_else(crate::orchestration::default_workspace_root);
    let max_steps = config.plan.max_steps.max(1);
    let ckpt_every = config.plan.checkpoint_interval_steps.max(1);
    let heartbeat_s = config.plan.heartbeat_interval_s.max(MIN_HEARTBEAT_SECS as i64);

    let lrt_id = {
        let mut g = long_running::global()
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        g.register(&prompt, heartbeat_s)
    };

    // 断点续跑：先把步骤检查点里的完成项并回运行，再决定从哪一步开始。
    let resume = plan::resume_run_from_checkpoint(&run_id);
    if let Some(report) = resume.as_ref() {
        if report.was_interrupted || report.restored_steps > 0 {
            publish_resume_event(&bus, &session, report);
        }
    }
    let mut lead_replies: Vec<String> = Vec::new();
    // 预算按整条 run 计（已完成步骤也算）。
    let mut completed_steps = plan::completed_step_count(&run_id);
    let mut stopped_reason = "completed";
    let mut failed_step: Option<String> = None;
    let mut failure_kinds: Vec<String> = Vec::new();
    let mut replan_gate = ReplanGate::default();
    let mut budget_replanned = false;
    let mut goal_guard = GoalRunnerGuard::from_global();

    while let Some((sid, step_title)) = current_step(&run_id) {
        match goal_guard.begin_global() {
            GoalGuardDecision::ContinueLegacy | GoalGuardDecision::Continue { .. } => {}
            GoalGuardDecision::Stopped { reason, .. } => {
                stopped_reason = reason.as_str();
                tracing::info!(session = %session, run_id = %run_id,
                    reason = stopped_reason, "自治目标终态护栏停止计划修订执行");
                cancel_and_broadcast(&bus, &session, &run_id);
                break;
            }
        }
        let done_steps = plan::completed_step_count(&run_id);
        if !budget_replanned && plan::budget_near_limit(done_steps, max_steps) {
            budget_replanned = true;
            let detail = format!("已完成 {done_steps}/{max_steps} 步，预算接近上限");
            if attempt_replan(
                &mut replan_gate,
                &bus,
                &session,
                &run_id,
                "budget_near_limit",
                "",
                "run",
                &detail,
                &prompt,
            ) {
                completed_steps = plan::completed_step_count(&run_id);
                continue;
            }
        }
        completed_steps += 1;
        if completed_steps > max_steps {
            stopped_reason = "max_steps";
            tracing::warn!(session = %session, run_id = %run_id, steps = completed_steps,
                "计划执行达 max_steps 上限，自动停止");
            cancel_and_broadcast(&bus, &session, &run_id);
            break;
        }

        // 步骤间上下文渐进压缩（防长窗口爆掉）
        compact_if_needed(&session, &bus);

        // 子步骤任务文本：步骤标题 + 修订全文作整体目标
        let step_scope = step_scope_hint(&step_title);
        let step_task = format!(
            "【计划子步骤 {sid}｜{step_title}】\n整体目标：{title}\n\n{prompt}{step_scope}\n\n请完成上述子步骤，输出有依据的结论；不要展开其他子步骤。"
        );

        let mut orch = Orchestrator::new_with_workspace(config.clone(), workspace.clone());
        orch.set_event_bus(bus.clone(), session.clone());
        // 原子子步骤强制 Solo：避免子步骤被升级为多 Agent 策略（浪费额度且易失控挂起）。
        orch.set_force_solo(true);
        // 与自动计划路径同源：产物步骤必须真实调用写文件等工具，且写入本次会话的工作区。
        orch.set_solo_with_tools(true);
        // 计划子步骤：编排决策已由方案卡一次性呈现，子步骤只执行、不再复述决策（A2/A3）。
        orch.bind_plan_step(&run_id, &sid);
        // 跨项目记忆等提示随子步骤编排注入（空串自动跳过）
        if !experience_hint.is_empty() {
            orch.set_experience_hint(experience_hint.clone());
        }
        // M3-D2 成本归因：dispatch 期间挂 RUN_ID task-local，按 run 归因用量。
        let step_started_at = std::time::Instant::now();
        let tokens_before = run_tokens(&run_id);
        let step_budget = if config.plan.step_timeout_secs > 0 {
            config.plan.step_timeout_secs
        } else {
            plan_step_budget(&prompt)
        };
        let dispatch_outcome = match tokio::time::timeout(
            std::time::Duration::from_secs(step_budget),
            with_step_scope(&session, &run_id, orch.dispatch(&step_task)),
        )
        .await
        {
            Ok(outcome) => outcome,
            Err(_) => Err(anyhow::anyhow!(
                "计划子步骤 {sid} 执行超时：超过单步总预算 {step_budget}s"
            )),
        };
        match dispatch_outcome {
            Ok(outcome) => {
                // 只有步骤标题显式声明产物时才检查；普通分析/保存步骤保持原语义。
                let targets = step_target_paths(&step_title);
                if !targets.is_empty() {
                    let refs: Vec<&str> = targets.iter().map(String::as_str).collect();
                    let report = CompletionGate::new().verify_required_artifacts(&refs, &workspace);
                    if !report.all_ok() {
                        let detail = format!(
                            "计划子步骤 {sid}（{step_title}）的产物未通过容器核验：{}",
                            report.human_summary()
                        );
                        tracing::warn!(session = %session, run_id = %run_id, error = %detail, "步骤产物无效");
                        bus.publish(Envelope::error_structured(
                            &session,
                            crate::model::error_taxonomy::PLAN_STEP_ARTIFACT_MISSING,
                            "Plan step did not produce a valid declared artifact.",
                            json!({
                                "source": "plan_runner",
                                "step_id": sid,
                                "step_title": step_title,
                                "detail": detail,
                                "invalid": report.invalid,
                                "missing": report.missing,
                                "empty": report.empty,
                            }),
                        ));
                        failed_step = Some(format!("{sid} {step_title}"));
                        if record_step_failure(
                            &bus,
                            &session,
                            &run_id,
                            &sid,
                            &step_title,
                            step_started_at.elapsed().as_millis() as u64,
                            &detail,
                        ) {
                            stopped_reason = "failed";
                            break;
                        }
                        // 与其它执行失败一致：旁支继续，统一走下方真实终态收尾。
                        continue;
                    }
                }
                let reply = outcome.lead_reply;
                lead_replies.push(reply.clone());
                crate::gateway::chat::record_turn_persisted(&session, "assistant", &reply);
                crate::memory::behavior::record_behavior(
                    &session,
                    "plan_step_done",
                    &format!("{sid} {step_title}"),
                );
                failure_kinds.clear();
                // 步骤级检查点（先落盘再推进）。
                let step_ms = step_started_at.elapsed().as_millis() as u64;
                let step_tokens = run_tokens(&run_id).saturating_sub(tokens_before);
                checkpoint_step(
                    &run_id,
                    &session,
                    &sid,
                    &step_title,
                    "completed",
                    step_ms,
                    step_tokens,
                    "step",
                    None,
                );
                // 心跳 + 检查点（每 ckpt_every 步）
                let mut g = long_running::global()
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                let _ = g.heartbeat(&lrt_id);
                if completed_steps.is_multiple_of(ckpt_every) {
                    let _ = g.save_checkpoint(
                        &lrt_id,
                        Stage::Execute,
                        json!({
                            "runId": run_id,
                            "stepId": sid,
                            "completedSteps": completed_steps,
                            "maxSteps": max_steps,
                        }),
                    );
                }
                drop(g);
                // 推进运行：当前步骤 completed → 下一 pending
                let advanced =
                    plan::plans_run_advance(&json!({ "runId": run_id, "advance": true }));
                if let Some(r) = advanced.get("run") {
                    publish_plan(
                        &bus,
                        &session,
                        EventType::PlanRun,
                        json!({ "plan_run": r.clone() }),
                    );
                    if r["status"].as_str().is_some_and(is_terminal_status) {
                        break;
                    }
                }
            }
            Err(e) => {
                failed_step = Some(format!("{sid} {step_title}"));
                let msg = format!("计划子步骤 {sid} 执行失败：{e}");
                tracing::warn!(session = %session, run_id = %run_id, err = %e, "计划步骤失败");
                crate::memory::behavior::record_behavior(&session, "plan_step_failed", &msg);
                // D1：失败原因中途落库（running 行错误三列），否则 partial 收口只剩 null。
                {
                    let code = crate::agent::turn_budget::budget_code_of(&e)
                        .unwrap_or("PLAN_STEP_FAILED");
                    let manager = crate::gateway::chat::session_db();
                    let manager = manager.lock().unwrap_or_else(|e| e.into_inner());
                    let _ = manager.annotate_running_turn_attempt(&session, code, "plan_step", &msg);
                }
                // R65/B1：稳定码 + 结构化上下文（同上一处；内部术语只留在日志）。
                bus.publish(plan_step_failed_error(&session, &sid, &step_title, &e));
                failure_kinds.push(step_kind(&step_title));
                // 触发条件 ②：同类步骤连续失败 → 自动重规划。
                let repeated =
                    same_kind_streak(&failure_kinds) >= crate::team::stop::DEFAULT_REPEAT_LIMIT;
                if repeated {
                    let detail = format!(
                        "同类步骤（{}）连续失败 {} 次：{msg}",
                        step_kind(&step_title),
                        same_kind_streak(&failure_kinds)
                    );
                    if attempt_replan(
                        &mut replan_gate,
                        &bus,
                        &session,
                        &run_id,
                        "repeated_step_failure",
                        &step_kind(&step_title),
                        &sid,
                        &detail,
                        &prompt,
                    ) {
                        completed_steps = plan::completed_step_count(&run_id);
                        failure_kinds.clear();
                        continue;
                    }
                }
                // 失败隔离：只阻塞下游，无关旁支继续跑；整条 run 是否收口由 store 裁决。
                let step_ms = step_started_at.elapsed().as_millis() as u64;
                if record_step_failure(&bus, &session, &run_id, &sid, &step_title, step_ms, &msg) {
                    stopped_reason = "failed";
                    break;
                }
                continue;
            }
        }
    }

    // 以运行快照的真实终态为准（partial / failed 不能被临时 stopped_reason 覆盖）。
    plan::settle_run(&run_id);
    match plan::run_status(&run_id).as_deref() {
        Some("paused") => stopped_reason = "pending_confirmation",
        Some("partial") => stopped_reason = "partial",
        Some("failed") if stopped_reason != "max_steps" => stopped_reason = "failed",
        Some("cancelled") => stopped_reason = "cancelled",
        Some("superseded") => stopped_reason = "superseded",
        Some("running") if stopped_reason == "completed" => stopped_reason = "failed",
        _ => {}
    }
    // 长时任务必须跟随已结算的运行终态，不能在失败/部分完成时假报 completed。
    let mut g = long_running::global()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let _ = g.heartbeat(&lrt_id);
    let terminal = if stopped_reason == "completed" {
        g.complete(&lrt_id)
    } else {
        g.fail(&lrt_id)
    };
    if let Err(error) = terminal {
        tracing::warn!(run_id = %run_id, err = %error, "长时任务终态写入失败");
    }
    drop(g);
    plan::checkpoint::finalize(
        &run_id,
        match stopped_reason {
            "completed" => "succeeded",
            "pending_confirmation" => "paused",
            "partial" => "partial",
            "failed" => "failed",
            _ => "cancelled",
        },
    );
    if let Some(r) = plan::plans_checklist(&json!({ "runId": run_id })).get("run") {
        publish_plan(
            &bus,
            &session,
            EventType::PlanRun,
            json!({ "plan_run": r.clone() }),
        );
    }
    let completed_now = plan::completed_step_count(&run_id);
    let lead_reply = if lead_replies.is_empty() {
        format!("计划执行结束：{}", stopped_reason_text(stopped_reason))
    } else if matches!(stopped_reason, "failed" | "partial") {
        format!(
            "已完成 {completed_now} 个步骤，{} 失败/阻塞后停止；其余分支结论如下：\n\n{}",
            failed_step.unwrap_or_default(),
            lead_replies.join("\n\n")
        )
    } else {
        lead_replies.join("\n\n")
    };
    // 把本会话上下文落盘（新任务实施时新建会话，sessions.list / chat.history 可见）
    crate::gateway::chat::persist_session(&session);
    Ok(lead_reply)
}

/// 并行步骤并发上限（Bloom 长续航策略：有界并发防瞬时打爆模型配额）。
const PARALLEL_STEP_CONCURRENCY: usize = 3;

/// 并行子步骤执行产物：终态 + **真实**耗时/尝试次数。
///
/// 此前并行批只回传 `(sid, title, ok, summary)`，于是前端拿不到单步耗时、
/// 也没有任何 ETA 依据（串行 runner 早已有 `stepElapsedMs`/`etaMs`）。补齐后
/// 并行批与串行批的进度契约一致，`PlanRunRibbon` 无需分叉渲染。
struct ParallelStepOutcome {
    step_id: String,
    title: String,
    ok: bool,
    summary: String,
    /// 本步真实墙钟耗时（含退避重试的等待）
    elapsed_ms: u64,
    /// 实际尝试次数（1 = 一次通过；>1 表示发生过退避重试）
    attempts: usize,
    /// 是否因耗尽单步总预算被判超时（与「远端明确报错」区分，便于诊断）
    timed_out: bool,
}

/// 派发一个并行子步骤任务（真执行，经 Orchestrator）。
///
/// 入参较多为并行调度上下文（set/config/bus + 会话/步骤字段），
/// 保持扁平签名便于调用方构造；clippy 风格 lint 局部豁免。
#[allow(clippy::too_many_arguments)]
fn spawn_step(
    set: &mut tokio::task::JoinSet<ParallelStepOutcome>,
    config: Config,
    bus: Arc<EventBus>,
    session: String,
    run_id: String,
    title_ctx: String,
    prompt_ctx: String,
    step: (String, String),
) -> (tokio::task::Id, String, String) {
    let (sid, step_title) = step;
    let task_sid = sid.clone();
    let task_title = step_title.clone();
    // N2：`session` 会被 set_event_bus 消费，先留一份给 SESSION task-local 作用域，
    // 否则 JoinSet 子任务里 `current_session()` 为空、产物归错会话。
    let session_scope = session.clone();
    // 思考档位同理（`TURN_EFFORT` 是 task-local）：JoinSet 子任务是独立任务，
    // 不继承父任务的档位；在此取值，子任务 dispatch 期间重新 scope。
    let effort_for_step = crate::model::thinking::current_turn_effort();
    let handle = set.spawn(async move {
        let step_scope = step_scope_hint(&step_title);
        let step_task = format!(
            "【计划并行子步骤 {sid}｜{step_title}】\n整体目标：{title_ctx}\n\n{prompt_ctx}{step_scope}\n\n请完成上述子步骤，输出有依据的结论；不要展开其他子步骤。"
        );
        let workspace = crate::context::session::session_project(&session_scope)
            .map(std::path::PathBuf::from)
            .unwrap_or_else(crate::orchestration::default_workspace_root);
        let mut orch = Orchestrator::new_with_workspace(config, workspace.clone());
        orch.set_event_bus(bus, session);
        // 每个并行步骤都是原子任务，不得在步骤内部再次展开整条交付流水线。
        orch.set_force_solo(true);
        // 与串行计划路径同源：并行产物步骤也必须能真实写文件，且写入本次会话的工作区。
        orch.set_solo_with_tools(true);
        // 计划并行子步骤：编排决策由方案卡一次性呈现，子步骤不再复述决策（A2/A3）。
        orch.bind_plan_step(&run_id, &sid);
        // 单步**总**墙钟预算（与串行 runner 同一口径：显式配置 > 自适应分档）：
        // 并行批此前完全没有超时保护——一个卡死的子步骤会永久占住并发额度，
        // 使整批永远收不了口（`join_next` 永不返回），前端进度条就此凝固。
        // 串行路径早已有这层保护，这里补齐对称性。
        let budget = plan_step_budget(&title_ctx);
        let retries = plan_step_retries(&title_ctx);
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(budget);
        let t0 = std::time::Instant::now();
        let mut attempts = 0usize;
        let mut timed_out = false;
        let mut last_err = String::new();
        for attempt in 0..retries {
            if attempt > 0 && plan::step_needs_confirmation(&run_id, &sid) {
                break;
            }
            attempts = attempt + ATTEMPT_STEP;
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            if remaining.is_zero() {
                timed_out = true;
                last_err = format!("子步骤 {sid} 执行超出总预算 {budget}s，疑似远端无响应");
                break;
            }
            // M3-D2 成本归因 + N2 产物归属：dispatch 期间挂 RUN_ID / SESSION task-local；
            // 外层补回思考档位（JoinSet 不继承 task-local）。
            let dispatched = tokio::time::timeout(
                remaining,
                crate::model::thinking::scoped_effort(
                    effort_for_step,
                    with_step_scope(&session_scope, &run_id, orch.dispatch(&step_task)),
                ),
            )
            .await;
            match dispatched {
                Ok(Ok(outcome)) => {
                    let targets = step_target_paths(&step_title);
                    if !targets.is_empty() {
                        let refs: Vec<&str> = targets.iter().map(String::as_str).collect();
                        let report = CompletionGate::new().verify_required_artifacts(&refs, &workspace);
                        if !report.all_ok() {
                            return ParallelStepOutcome {
                                step_id: sid,
                                title: step_title,
                                ok: false,
                                summary: format!(
                                    "产物未通过容器核验：{}",
                                    report.human_summary()
                                ),
                                elapsed_ms: t0.elapsed().as_millis() as u64,
                                attempts,
                                timed_out: false,
                            };
                        }
                    }
                    let summary: String = outcome.lead_reply.chars().take(120).collect();
                    return ParallelStepOutcome {
                        step_id: sid,
                        title: step_title,
                        ok: true,
                        summary,
                        elapsed_ms: t0.elapsed().as_millis() as u64,
                        attempts,
                        timed_out: false,
                    };
                }
                Ok(Err(e)) => {
                    last_err = e.to_string();
                    // 治理门/宪法/反思门禁是确定性裁决 → 绝不重试（重试无意义且烧额度）。
                    if !is_retryable_step_error(&e) || attempts >= retries {
                        break;
                    }
                }
                Err(_elapsed) => {
                    timed_out = true;
                    last_err = format!("子步骤 {sid} 执行超出总预算 {budget}s，疑似远端无响应");
                    if attempts >= retries {
                        break;
                    }
                }
            }
            tracing::warn!(
                run_id = %run_id, step = %sid, attempt = attempts, err = %last_err,
                "并行子步骤瞬时失败/超时，退避重试"
            );
            tokio::time::sleep(std::time::Duration::from_secs(attempts as u64)).await;
        }
        ParallelStepOutcome {
            step_id: sid,
            title: step_title,
            ok: false,
            summary: format!("执行失败：{last_err}"),
            elapsed_ms: t0.elapsed().as_millis() as u64,
            attempts,
            timed_out,
        }
    });
    (handle.id(), task_sid, task_title)
}

/// 并行子步骤终态 → 聚合结果 JSON（`plans.parallel.run` 的 `parallel_batch.results` 项）。
///
/// 抽出纯函数是为了让「回传真实耗时/尝试次数」这一前端契约有单测锁定——此前该
/// JSON 在异步执行体里内联构造，只能靠跑真实 LLM 才能验证，等于没有守卫。
fn parallel_result_json(
    step_id: &str,
    title: &str,
    ok: bool,
    summary: &str,
    elapsed_ms: u64,
    attempts: usize,
    timed_out: bool,
) -> Value {
    json!({
        "stepId": step_id,
        "title": title,
        "status": if ok { "completed" } else { "failed" },
        "summary": summary,
        // 真实耗时与尝试次数（前端可展示单步耗时/重试提示；无数据即不显示）
        "elapsedMs": elapsed_ms,
        "attempts": attempts,
        "timedOut": timed_out,
    })
}

/// 并行真执行（v19 真执行化）：`plans.parallel.run` 的后台执行体。
///
/// 对目标步骤（`step_ids` 缺省取全部 pending）**有界并发**经 Orchestrator 真实
/// 执行，逐步骤产出真实 summary；结果经 [`plan::parallel_apply`] 回填
/// （`executed=true`，绝不冒充），进度事件实时回流。失败步骤不中断兄弟任务
/// （与串行 runner 的「失败即终止」语义区分：并行扇出聚合全部结论后统一收口）。
pub async fn run_plan_steps_parallel(
    config: Config,
    run_id: String,
    session: String,
    bus: Arc<EventBus>,
    step_ids: Vec<String>,
) -> anyhow::Result<()> {
    run_plan_steps_parallel_with_options(config, run_id, session, bus, step_ids, false).await
}

/// 带显式授权边界的并行真执行入口。
pub async fn run_plan_steps_parallel_with_options(
    config: Config,
    run_id: String,
    session: String,
    bus: Arc<EventBus>,
    step_ids: Vec<String>,
    include_dependencies: bool,
) -> anyhow::Result<()> {
    use tokio::task::JoinSet;

    let selection = plan::parallel_snapshot(&run_id, &step_ids, include_dependencies)
        .map_err(|error| anyhow::anyhow!(error.to_string()))?;
    if selection.waves.is_empty() {
        anyhow::bail!("没有待并行执行的步骤");
    }
    plan::audit_parallel_dependency_inclusions(
        &run_id,
        &session,
        &step_ids,
        &selection.included_dependencies,
    )
    .map_err(|error| anyhow::anyhow!("隐式依赖审计写入失败，本次未执行任何步骤：{error}"))?;
    // 整体目标上下文（与串行 runner 同源：剔除元信息的修订正文）
    let revision_id = plan::plans_checklist(&json!({ "runId": run_id }))
        .pointer("/run/planRevisionId")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let (title, prompt) = plan::get_revision_view(&revision_id)
        .map(|rev| {
            let title = rev["title"].as_str().unwrap_or("").to_string();
            let prompt = plan_goal_context(&title, rev["markdown"].as_str().unwrap_or(""));
            (title, prompt)
        })
        .unwrap_or_default();

    // 运行级进度基数：并行批只覆盖部分步骤，因此进度必须以**整条运行**为分母，
    // 否则百分比会相对批次虚高。终态步数在批开始前取一次，批内每收口一步 +1。
    let (steps_total, mut steps_done) = {
        let view = plan::plans_checklist(&json!({ "runId": run_id }));
        let steps = view
            .pointer("/run/steps")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let done = steps
            .iter()
            .filter(|st| matches!(st["status"].as_str(), Some("completed" | "failed")))
            .count();
        (steps.len(), done)
    };
    let dependencies = selection.dependencies;
    let mut unavailable = std::collections::HashSet::new();
    let mut results = Vec::new();
    let mut step_elapsed_hist: Vec<u64> = Vec::new();
    let batch_started = std::time::Instant::now();
    let mut record_outcome = |outcome: ParallelStepOutcome| {
        let ParallelStepOutcome {
            step_id: sid,
            title: step_title,
            ok,
            summary,
            elapsed_ms,
            attempts,
            timed_out,
        } = outcome;
        let identity = (sid.clone(), ok);
        crate::memory::behavior::record_behavior(
            &session,
            if ok {
                "plan_parallel_step_done"
            } else {
                "plan_parallel_step_failed"
            },
            &format!("{sid} {step_title}"),
        );
        // 未实际执行的依赖阻塞项 attempts=0，不得用 0ms 拉低真实 ETA 样本。
        if attempts > 0 {
            step_elapsed_hist.push(elapsed_ms);
        }
        steps_done += 1;
        checkpoint_step(
            &run_id,
            &session,
            &sid,
            &step_title,
            if ok { "completed" } else { "failed" },
            elapsed_ms,
            run_tokens(&run_id),
            "run_total",
            if ok { None } else { Some(summary.as_str()) },
        );
        let remaining = steps_total.saturating_sub(steps_done);
        let (avg_ms, eta_ms) = step_timing_estimate(&step_elapsed_hist, remaining);
        publish_plan(
            &bus,
            &session,
            EventType::Progress,
            json!({
                "kind": "step_progress",
                "stepId": sid,
                "stepTitle": step_title,
                "stepIndex": steps_done,
                "stepsTotal": steps_total,
                "percent": if steps_total > 0 { (steps_done as f64 / steps_total as f64 * 100.0) as u32 } else { 0 },
                "phase": "finished",
                "taskKind": crate::intent::Classifier::new()
                    .classify(&step_title)
                    .intent
                    .task_label(),
                "stepElapsedMs": elapsed_ms,
                "elapsedMs": batch_started.elapsed().as_millis() as u64,
                "avgStepMs": avg_ms,
                "etaMs": eta_ms,
                "parallel": true,
            }),
        );
        results.push(parallel_result_json(
            &sid,
            &step_title,
            ok,
            &summary,
            elapsed_ms,
            attempts,
            timed_out,
        ));
        identity
    };

    for wave in selection.waves {
        let mut ready = Vec::new();
        for (sid, step_title) in wave {
            let blocked = dependencies
                .get(&sid)
                .is_some_and(|deps| deps.iter().any(|dep| unavailable.contains(dep)));
            if blocked {
                let identity = record_outcome(ParallelStepOutcome {
                    step_id: sid,
                    title: step_title,
                    ok: false,
                    summary: "上游依赖失败，本步骤未执行".to_string(),
                    elapsed_ms: 0,
                    attempts: NO_ATTEMPTS,
                    timed_out: false,
                });
                unavailable.insert(identity.0);
            } else {
                ready.push((sid, step_title));
            }
        }
        let mut queue = ready.into_iter();
        let mut set: JoinSet<ParallelStepOutcome> = JoinSet::new();
        let mut in_flight: std::collections::HashMap<
            tokio::task::Id,
            (String, String, std::time::Instant),
        > = std::collections::HashMap::new();
        for _ in 0..PARALLEL_STEP_CONCURRENCY {
            if let Some(step) = queue.next() {
                let (task_id, sid, step_title) = spawn_step(
                    &mut set,
                    config.clone(),
                    bus.clone(),
                    session.clone(),
                    run_id.clone(),
                    title.clone(),
                    prompt.clone(),
                    step,
                );
                in_flight.insert(task_id, (sid, step_title, std::time::Instant::now()));
            }
        }
        while let Some(joined) = set.join_next_with_id().await {
            let outcome = match joined {
                Ok((task_id, outcome)) => {
                    drop(in_flight.remove(&task_id));
                    outcome
                }
                Err(error) => {
                    let (step_id, title, started) = in_flight
                        .remove(&error.id())
                        .expect("并行任务必须登记步骤身份");
                    tracing::warn!(run_id = %run_id, step = %step_id, err = %error, "并行子步骤任务异常退出");
                    ParallelStepOutcome {
                        step_id,
                        title,
                        ok: false,
                        summary: "执行失败：并行子步骤任务异常退出".to_string(),
                        elapsed_ms: started.elapsed().as_millis() as u64,
                        attempts: NO_ATTEMPTS,
                        timed_out: false,
                    }
                }
            };
            let identity = record_outcome(outcome);
            if !identity.1 {
                unavailable.insert(identity.0);
            }
            if let Some(step) = queue.next() {
                let (task_id, sid, step_title) = spawn_step(
                    &mut set,
                    config.clone(),
                    bus.clone(),
                    session.clone(),
                    run_id.clone(),
                    title.clone(),
                    prompt.clone(),
                    step,
                );
                in_flight.insert(task_id, (sid, step_title, std::time::Instant::now()));
            }
        }
    }
    let _ = record_outcome;
    // 回填终态 + 广播（失败步骤不阻断聚合收口）
    let Some(run) = plan::parallel_apply(&run_id, &results) else {
        anyhow::bail!("计划运行不存在：{run_id}");
    };
    let final_status = run.status.to_string();
    // 只执行了一个子集时 run 仍是 running：不得把活跃检查点提前 finalize 成 cancelled。
    if is_terminal_status(&final_status) {
        plan::checkpoint::finalize(
            &run_id,
            match final_status.as_str() {
                "completed" => "succeeded",
                "partial" => "partial",
                "failed" => "failed",
                _ => "cancelled",
            },
        );
    }
    publish_plan(
        &bus,
        &session,
        EventType::PlanRun,
        json!({ "plan_run": run }),
    );
    crate::gateway::chat::persist_session(&session);
    Ok(())
}

/// 取当前进行中（或下一个待执行）步骤的 (stepId, title)。
fn current_step(run_id: &str) -> Option<(String, String)> {
    let view = plan::plans_checklist(&json!({ "runId": run_id }));
    let run = view.get("run")?;
    let steps = run.get("steps")?.as_array()?;
    for st in steps {
        let status = st["status"].as_str().unwrap_or("");
        if status == "in_progress" {
            return Some((
                st["stepId"].as_str()?.to_string(),
                st["title"].as_str().unwrap_or("").to_string(),
            ));
        }
    }
    // 无 in_progress 时取第一个 pending（守护：状态机异常时仍可推进）
    for st in steps {
        if st["status"].as_str() == Some("pending") {
            return Some((
                st["stepId"].as_str()?.to_string(),
                st["title"].as_str().unwrap_or("").to_string(),
            ));
        }
    }
    None
}

/// 上下文压缩：assistant 回复已记录；告警「需压缩」时触发 4 层渐进压缩并广播事件。
fn compact_if_needed(session: &str, bus: &Arc<EventBus>) {
    if crate::context::session::context_status(session)["alert"] == "compact_required" {
        crate::context::session::context_compact(session, Some(bus));
    }
}

/// 发布 `session.event.plan_revision` / `session.event.plan_run`（payload 含
/// session_key/key，对齐 Web UI `payloadBelongsToSession` 归属判定）。
pub(crate) fn publish_plan(bus: &Arc<EventBus>, session: &str, ty: EventType, payload: Value) {
    let mut p = payload;
    if p.get("session_key").is_none() {
        p["session_key"] = json!(session);
        p["key"] = json!(session);
    }
    bus.publish(Envelope::new(ty, p, session));
}

/// C3 状态监控：取消/终止计划运行并沿事件总线广播 PlanRun 终态。
///
/// 任意触发（max_steps / goal 护栏 / 步骤失败）统一走此通道，保证计划终态
/// 一定通过 `session.event.plan_run` 广播，Web/GUI 状态流与 core 实际一致。
fn cancel_and_broadcast(bus: &Arc<EventBus>, session: &str, run_id: &str) {
    if let Some(r) = plan::plans_cancel(&json!({ "runId": run_id })).get("run") {
        publish_plan(
            bus,
            session,
            EventType::PlanRun,
            json!({ "plan_run": r.clone() }),
        );
    }
}

// ── R65/B1：计划失败的结构化错误帧 ───────────────────────────────────────────
// 这四处 `Envelope::error_structured` 调用点此前**没有任何测试覆盖**（变异自检证明：
// 把正文退回内部串、或退回 `Envelope::error`，`cargo test` 全绿）。这里把「稳定码 +
// 中性正文 + source/step_id/step_title 上下文」抽成三个**纯函数**，让调用点必须经过
// 它们，从而可被单测直接锁定语义（见 `b1_*` 用例）。

/// 步骤执行失败：内层已归类则沿用 provider 稳定码（如 `AUTH_FAILED`），否则回退
/// `PLAN_STEP_FAILED`；正文固定中性英文，**绝不回显内部术语**。
fn plan_step_failed_error(session: &str, sid: &str, title: &str, err: &anyhow::Error) -> Envelope {
    Envelope::error_structured(
        session,
        crate::model::error_taxonomy::plan_step_code(err),
        &format!("Plan step {sid} failed."),
        json!({ "source": "plan_runner", "step_id": sid, "step_title": title }),
    )
}

/// 步骤声明了产物却未真实落盘：稳定码 + 缺失清单。
fn plan_step_artifact_missing_error(
    session: &str,
    sid: &str,
    title: &str,
    missing: &[String],
) -> Envelope {
    Envelope::error_structured(
        session,
        crate::model::error_taxonomy::PLAN_STEP_ARTIFACT_MISSING,
        &format!("Plan step {sid} did not produce its declared artifact(s)."),
        json!({
            "source": "plan_runner",
            "step_id": sid,
            "step_title": title,
            "missing": missing,
        }),
    )
}

/// 完成门禁未放行：稳定码 + 中性正文（具体警告已并入正文，不再回显内部术语）。
fn plan_completion_blocked_error(session: &str) -> Envelope {
    Envelope::error_structured(
        session,
        crate::model::error_taxonomy::PLAN_COMPLETION_BLOCKED,
        "The plan finished but did not pass the completion gate.",
        json!({ "source": "plan_runner" }),
    )
}

/// 步骤重试：`resolve` 的单成员入参、心跳下界、尝试步长与初值。
const ONE_MEMBER: usize = 1;
const NO_MEMBERS: usize = 0;
const MIN_HEARTBEAT_SECS: u64 = 5;
const ATTEMPT_STEP: usize = 1;
const NO_ATTEMPTS: usize = 0;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::EventBus;

    /// 「同类步骤」判定：角色徽标优先，否则首个词；用于连续失败重规划触发。
    #[test]
    fn step_kind_prefers_role_badge_then_first_word() {
        assert_eq!(step_kind("[HTML] 生成网页"), "HTML");
        assert_eq!(step_kind("[检索] 搜索新闻"), "检索");
        assert_eq!(step_kind("  修复构建错误 "), "修复构建错误");
        assert_eq!(step_kind(""), "");
    }

    /// 连续同类失败只统计尾部：中间出现成功（kinds 被清空）后不再累计。
    #[test]
    fn same_kind_streak_counts_only_tail() {
        assert_eq!(same_kind_streak(&[]), 0);
        assert_eq!(same_kind_streak(&["HTML".into(), "HTML".into()]), 2);
        assert_eq!(
            same_kind_streak(&["HTML".into(), "检索".into(), "检索".into()]),
            2
        );
        assert_eq!(
            same_kind_streak(&["HTML".into(), "HTML".into(), "检索".into()]),
            1
        );
        // 阈值复用 team::stop 的 DEFAULT_REPEAT_LIMIT（见 run_autonomous 调用点）。
    }

    /// 同一步骤 + 同一原因第二次失败 → 不再重规划，并给出可执行的修复建议。
    #[test]
    fn replan_gate_blocks_second_identical_failure_with_actionable_hint() {
        let mut gate = ReplanGate::default();
        let first = gate.decide("artifact_missing", "HTML", "step-2");
        assert!(first.allowed, "第一次应允许重规划");
        assert_eq!(first.attempts, 1);
        assert!(first.hint.is_none());

        let second = gate.decide("artifact_missing", "HTML", "step-2");
        assert!(!second.allowed, "同一 (step, reason) 第二次必须阻塞");
        assert_eq!(second.attempts, 2);
        let hint = second.hint.expect("阻塞必须带修复建议");
        assert!(hint.contains("artifact_missing"), "{hint}");
        assert!(hint.contains("step-2"), "{hint}");
        assert!(
            hint.contains("建议") && hint.contains("不同工具"),
            "建议必须指出换策略而不是继续重规划：{hint}"
        );
    }

    /// 指纹按 `(reason, kind, step)` 区分：旁支/不同原因不会被前一次失败连坐。
    #[test]
    fn replan_gate_scopes_fingerprint_to_reason_and_step() {
        let mut gate = ReplanGate::default();
        assert!(gate.decide("artifact_missing", "HTML", "step-2").allowed);
        assert!(
            gate.decide("artifact_missing", "HTML", "step-3").allowed,
            "不同步骤的同类失败是新的收敛机会"
        );
        assert!(
            gate.decide("repeated_step_failure", "HTML", "step-2")
                .allowed,
            "不同原因不能被另一原因的指纹提前阻塞"
        );
        assert!(!gate.decide("artifact_missing", "HTML", "step-2").allowed);
    }

    // ── R65/B1 守卫：计划失败的结构化错误帧 ──────────────────────────────────
    // 变异自检锚点：把 `plan_step_failed_error` 的正文退回内部串（如
    // `计划子步骤 {sid} 执行失败：{e}`）→ 本用例红；或把它退回 `Envelope::error`
    // （丢掉 source/step_id/step_title）→ 本用例红。

    /// 内层已归类 → 沿用 provider 码；正文不含任何内部术语；上下文齐全。
    #[test]
    fn b1_plan_step_failed_error_is_classified_and_term_free() {
        let err = anyhow::Error::new(crate::model::error_taxonomy::ProviderError::from_status(
            401,
            "AUTH_FAILED: The model provider rejected the API key (HTTP 401)",
        ));
        let env = plan_step_failed_error("sess", "step-1", "理解需求与约束", &err);

        assert_eq!(env.r#type, EventType::Error);
        assert_eq!(env.payload["code"].as_str(), Some("AUTH_FAILED"));
        assert_eq!(env.payload["source"].as_str(), Some("plan_runner"));
        assert_eq!(env.payload["step_id"].as_str(), Some("step-1"));
        assert_eq!(env.payload["step_title"].as_str(), Some("理解需求与约束"));

        let msg = env.payload["message"].as_str().unwrap_or("");
        assert_eq!(msg, "Plan step step-1 failed.");
        for term in [
            "AUTH_FAILED",
            "401",
            "HTTP",
            "api key",
            "API key",
            "计划子步骤",
            "rejected",
        ] {
            assert!(
                !msg.contains(term),
                "用户可见正文不得回显内部术语 `{term}`：{msg}"
            );
        }
    }

    /// 未归类错误 → 回退 `PLAN_STEP_FAILED`，但仍携带结构化上下文（正文不回显内部细节）。
    #[test]
    fn b1_plan_step_failed_error_falls_back_and_keeps_context() {
        let err = anyhow::anyhow!("计划子步骤 step-2 执行失败：内部细节 secret-stack");
        let env = plan_step_failed_error("sess", "step-2", "实施与产出", &err);

        assert_eq!(env.payload["code"].as_str(), Some("PLAN_STEP_FAILED"));
        assert_eq!(env.payload["source"].as_str(), Some("plan_runner"));
        assert_eq!(env.payload["step_id"].as_str(), Some("step-2"));
        assert_eq!(env.payload["step_title"].as_str(), Some("实施与产出"));
        assert!(
            !env.payload["message"]
                .as_str()
                .unwrap_or("")
                .contains("secret-stack"),
            "正文不得回显内部错误串"
        );
    }

    /// 产物缺失 / 完成门禁阻断 → 稳定码 + 结构化上下文（正文中性）。
    #[test]
    fn b1_artifact_and_completion_gate_errors_are_structured() {
        let missing = vec!["output.html".to_string()];
        let env = plan_step_artifact_missing_error("sess", "step-3", "生成 HTML 网页", &missing);
        assert_eq!(
            env.payload["code"].as_str(),
            Some("PLAN_STEP_ARTIFACT_MISSING")
        );
        assert_eq!(env.payload["source"].as_str(), Some("plan_runner"));
        assert_eq!(env.payload["step_id"].as_str(), Some("step-3"));
        assert_eq!(env.payload["step_title"].as_str(), Some("生成 HTML 网页"));
        assert_eq!(env.payload["missing"][0].as_str(), Some("output.html"));
        assert_eq!(
            env.payload["message"].as_str(),
            Some("Plan step step-3 did not produce its declared artifact(s).")
        );

        let env2 = plan_completion_blocked_error("sess");
        assert_eq!(
            env2.payload["code"].as_str(),
            Some("PLAN_COMPLETION_BLOCKED")
        );
        assert_eq!(env2.payload["source"].as_str(), Some("plan_runner"));
        assert_eq!(
            env2.payload["message"].as_str(),
            Some("The plan finished but did not pass the completion gate.")
        );
    }

    /// P1-2：计划子步骤的固定输出结构约束必须包含全部固定小节标题与固定表格列名，
    /// 否则「稳定格式」无从保证（回归守卫）。
    #[test]
    fn plan_substep_output_contract_pins_sections_and_columns() {
        let c = PLAN_SUBSTEP_OUTPUT_CONTRACT;
        for section in ["## 结论", "## 依据", "## 产出", "## 风险与假设"] {
            assert!(c.contains(section), "固定输出结构缺少小节 {section}: {c}");
        }
        assert!(
            c.contains("| 项目 | 内容 | 依据 |"),
            "固定输出结构缺少固定表格列名: {c}"
        );
        // 明确禁止自创小节，避免「碰运气」的格式漂移。
        assert!(c.contains("不得"), "约束应显式禁止自创小节: {c}");
    }

    /// 停止原因文案：任何内部枚举都不得原样出现在用户可见的回复里
    /// （此前的「计划执行结束（not_armed）。」就是原样泄露）。
    #[test]
    fn stopped_reason_text_never_leaks_internal_enum() {
        use crate::goal::runner_guard::GoalStopReason;
        let reasons = [
            "completed",
            "failed",
            "partial",
            "max_steps",
            "unknown_reason",
            GoalStopReason::MissingGoal.as_str(),
            GoalStopReason::StaleRevision.as_str(),
            GoalStopReason::Paused.as_str(),
            GoalStopReason::Blocked.as_str(),
            GoalStopReason::Complete.as_str(),
            GoalStopReason::NotArmed.as_str(),
            GoalStopReason::MaxGoalRounds.as_str(),
        ];
        for reason in reasons {
            let text = stopped_reason_text(reason);
            assert!(text.ends_with('。'), "{reason} 应是完整句子：{text}");
            assert!(
                !text.contains(reason),
                "文案不得含内部枚举 {reason}：{text}"
            );
        }
    }

    /// C3 状态监控：多端共享总线下，PlanRun 事件必须送达订阅者。
    ///
    /// 这里**不断言墙钟延迟**：`<200ms` 是多端同步的 SLO，属调度敏感量，在共享
    /// CI 上会因饿死假红（量具坏，不是产品缺陷），改由基准/观测面单独度量。
    /// 单测只锁**功能不变量**：事件送达、路由类型正确、状态正确。
    #[tokio::test]
    async fn c3_plan_run_event_reaches_subscriber() {
        let bus = Arc::new(EventBus::default());
        // 订阅端模拟"另一端"（GUI/Web 任一），只订阅本 session 的 plan_run 路由
        // （EventBus route_key = `{session}.{type}` => `sess.plan_run`）。
        let mut rx = bus.subscribe("sess.plan_run");
        publish_plan(
            &bus,
            "sess",
            EventType::PlanRun,
            json!({ "plan_run": { "runId": "r1", "status": "running" } }),
        );
        // 500ms 只是「别把测试挂死」的守卫，不是被测阈值：超时即说明事件没送达。
        let env = tokio::time::timeout(std::time::Duration::from_millis(500), rx.recv())
            .await
            .expect("应收到 PlanRun 事件")
            .expect("channel 不应关闭");
        assert_eq!(env.r#type, EventType::PlanRun);
        assert_eq!(env.payload["plan_run"]["status"].as_str(), Some("running"));
        // 路由完整性：订阅端收到的必须是这次发布的那个 run（不是串了别的 run）。
        assert_eq!(env.payload["plan_run"]["runId"].as_str(), Some("r1"));
    }

    /// A 组剩余项回归：plan 路径的工具开销必须计入上下文令牌台账。
    ///
    /// 计划路径事件走**网关总线**、不经过 gateway 私总线桥，故此前完全漏记
    /// （`context_status` 偏低 → 压缩触发过晚）。
    #[tokio::test]
    async fn ledger_tap_records_plan_path_tool_overhead() {
        let bus = Arc::new(EventBus::default());
        let session = format!("sess-tap-{}", uuid::Uuid::new_v4());
        let _tap = LedgerTap::spawn(&bus, &session);

        let before = crate::context::session::context_status(&session)["overhead_tokens"]
            .as_u64()
            .unwrap_or(0);

        bus.publish(Envelope::new(
            EventType::ToolCall,
            json!({"name": "read_file", "input": {"path": "src/main.rs"}}),
            session.clone(),
        ));
        bus.publish(Envelope::new(
            EventType::ToolResult,
            json!({"name": "read_file", "result": "fn main() { /* 工具输出 */ }"}),
            session.clone(),
        ));

        // 有界轮询等待转发任务处理（避免脆弱的长 sleep）
        let mut after = before;
        for _ in 0..100 {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            after = crate::context::session::context_status(&session)["overhead_tokens"]
                .as_u64()
                .unwrap_or(0);
            if after > before {
                break;
            }
        }
        assert!(
            after > before,
            "plan 路径工具开销应计入台账（before={before}, after={after}）"
        );
    }

    #[tokio::test]
    async fn missing_revision_settles_started_run_as_failed() {
        let _singleton = crate::tests::test_serialization::lock().await;
        // `run_plan_revision_steps` 会经 `long_running::global().register(...)` 落库；
        // 不隔离 `MARGUERITE_LONG_RUNNING_DB` 就会把本夹具的运行实例写进用户真实
        // `~/.marguerite/long_running.db`（2026-11-26 实测单跑本用例 +2 行）。
        let root = crate::tests::test_serialization::unique_temp_path("plan-runner-missing-rev");
        let _config = crate::tests::test_serialization::EnvVarGuard::set(
            "MARGUERITE_CONFIG_DIR",
            root.join("config"),
        );
        let _data = crate::tests::test_serialization::EnvVarGuard::set(
            "MARGUERITE_DATA_DIR",
            root.join("data"),
        );
        let _long_running = crate::tests::test_serialization::EnvVarGuard::set(
            "MARGUERITE_LONG_RUNNING_DB",
            root.join("long-running.db"),
        );
        let session = format!("ws.plan-runner-missing-{}", uuid::Uuid::new_v4());
        let created = plan::plans_create(&json!({
            "prompt": "帮我做一个完整的 FPS 射击游戏",
            "session": session,
        }));
        let revision_id = created["revision"]["revisionId"]
            .as_str()
            .expect("应产出规划修订");
        let started = plan::plans_run(&json!({ "revisionId": revision_id }));
        let run_id = started["run"]["runId"]
            .as_str()
            .expect("应产出运行实例")
            .to_string();

        let bus = Arc::new(EventBus::default());
        let mut rx = bus.subscribe(&format!("{session}.plan_run"));
        let result = run_plan_revision_steps(
            Config::default(),
            format!("missing-revision-{}", uuid::Uuid::new_v4()),
            run_id.clone(),
            session,
            bus,
            String::new(),
        )
        .await;

        assert!(result.is_err(), "缺失修订必须返回错误");
        assert_eq!(
            plan::run_status(&run_id).as_deref(),
            Some("failed"),
            "执行体提前失败时不得把已启动 run 永久留在 running"
        );
        let event = rx.try_recv().expect("提前失败必须广播运行终态");
        assert_eq!(event.payload["plan_run"]["status"], "failed");
        assert_eq!(
            event.payload["plan_run"]["terminalReason"],
            "revision_not_found"
        );
        let settled = plan::plans_checklist(&json!({ "runId": run_id }));
        assert!(settled["run"]["steps"].as_array().is_some_and(|steps| {
            steps.iter().all(|step| {
                !matches!(step["status"].as_str(), Some("pending" | "in_progress"))
            })
        }));
    }

    /// C3 状态监控：取消计划运行后，总线必须广播 PlanRun 终态（cancelled），
    /// 使未发起取消的另一端也能收敛到一致状态。
    ///
    /// 与 `c3_plan_run_event_reaches_subscriber` 同理：只锁功能不变量（终态广播 +
    /// 事件内容正确），不断言墙钟延迟 —— `<200ms` 是同一条 SLO，由观测面度量。
    #[tokio::test]
    async fn c3_cancel_broadcasts_terminal_plan_run_event() {
        let _singleton = crate::tests::test_serialization::lock().await;
        // `cancel_and_broadcast` 会对全局调度器收尾并落库，而 `persist()` 会把**整个内存
        // 任务集**写回当前库路径。本用例无 env 隔离时，会把同进程其他用例留在内存里的
        // 任务一并刷进用户真实 `~/.marguerite/long_running.db`（2026-11-26 实测整 suite
        // 多出 5 行、running 残留）。隔离后只写临时库。
        let root = crate::tests::test_serialization::unique_temp_path("plan-runner-c3-cancel");
        let _config = crate::tests::test_serialization::EnvVarGuard::set(
            "MARGUERITE_CONFIG_DIR",
            root.join("config"),
        );
        let _data = crate::tests::test_serialization::EnvVarGuard::set(
            "MARGUERITE_DATA_DIR",
            root.join("data"),
        );
        let _long_running = crate::tests::test_serialization::EnvVarGuard::set(
            "MARGUERITE_LONG_RUNNING_DB",
            root.join("long-running.db"),
        );
        let bus = Arc::new(EventBus::default());
        let mut rx = bus.subscribe("sess.plan_run");
        // 走 RPC 同路径创建并启动 run（全局 store），随后通过
        // cancel_and_broadcast 模拟 max_steps/护栏/失败统一终止通道。
        let created = plan::plans_create(&json!({ "prompt": "帮我做一个完整的 FPS 射击游戏" }));
        let rev_id = created["revision"]["revisionId"]
            .as_str()
            .expect("应产出规划修订")
            .to_string();
        let started = plan::plans_run(&json!({ "revisionId": rev_id }));
        let run_id = started["run"]["runId"]
            .as_str()
            .expect("应产出运行实例")
            .to_string();
        // 消费掉 run 启动时可能混入 bus 的事件，仅统计取消广播这一跳。
        while tokio::time::timeout(std::time::Duration::from_millis(50), rx.recv())
            .await
            .map(|o| o.is_some())
            .unwrap_or(false)
        {}
        cancel_and_broadcast(&bus, "sess", &run_id);
        // 500ms 只是防挂死守卫，不参与断言。
        let env = tokio::time::timeout(std::time::Duration::from_millis(500), rx.recv())
            .await
            .expect("取消后应收到 PlanRun 终态事件")
            .expect("channel 不应关闭");
        assert_eq!(
            env.payload["plan_run"]["status"].as_str(),
            Some("cancelled")
        );
        // 终态事件必须指向被取消的那个 run，而不是任意 run。
        assert_eq!(
            env.payload["plan_run"]["runId"].as_str(),
            Some(run_id.as_str())
        );
    }

    #[test]
    fn plan_step_context_strips_strategy_meta_lines() {
        // 用户实测触发治理门 C1 误判的方案 markdown：决策理由含「覆盖」。
        let md = "# 计划：帮我做一个fps射击游戏\n\n**编排形态**: Solo Agent\n\n**决策理由**: 单一意图（Unknown），单 Agent 循环即可覆盖（标准 AI 助手 基线等价）\n\n1. 理解需求与约束\n2. 实施与产出\n3. 验证与收尾\n";
        let ctx = plan_step_context(md);
        // 元信息行被剔除，且不再携带会命中宪法 C1 破坏性关键词的「覆盖」
        assert!(!ctx.contains("**编排形态**"));
        assert!(!ctx.contains("**决策理由**"));
        assert!(!ctx.contains("覆盖"));
        // 方案正文保留：标题 + 步骤列表
        assert!(ctx.contains("# 计划：帮我做一个fps射击游戏"));
        assert!(ctx.contains("1. 理解需求与约束"));
        assert!(ctx.contains("3. 验证与收尾"));
        // 破坏性关键词信号全部消失（C1 前置裁决据此放行）
        for keyword in [
            "删除",
            "覆盖",
            "force",
            "强制",
            "格式化",
            "format",
            "shutdown",
            "重启",
        ] {
            assert!(
                !ctx.to_lowercase().contains(keyword),
                "误命中破坏性关键词: {keyword}"
            );
        }
    }

    #[test]
    fn plan_step_context_keeps_plain_markdown_unchanged() {
        let md = "# 计划：测试\n\n1. 写代码\n2. 跑测试\n";
        let ctx = plan_step_context(md);
        assert_eq!(ctx.trim(), "# 计划：测试\n\n1. 写代码\n2. 跑测试");
    }

    #[test]
    fn short_input_never_decomposes() {
        let cfg = Config::default();
        assert!(!should_auto_decompose(&cfg, "你好"));
    }

    #[test]
    fn auto_decompose_off_disables() {
        let mut cfg = Config::default();
        cfg.plan.auto_decompose = false;
        assert!(!should_auto_decompose(&cfg, "请用 Rust 实现一个完整的 HTTP 服务器，包含路由、中间件、静态文件、TLS 与压力测试，并撰写架构文档与性能报告。"));
    }

    #[test]
    fn complex_coding_task_triggers_decompose() {
        let cfg = Config::default();
        // 编程类多阶段复杂任务（命中 Complex 分类）
        let text = "请从零构建一个 Rust 命令行编译器项目：先做词法分析、再做语法分析、语义检查、中间代码生成、目标代码优化，最后用基准测试验证正确性并撰写完整文档。";
        assert!(
            should_auto_decompose(&cfg, text),
            "复杂编程任务应触发自动拆解"
        );
    }

    #[test]
    fn short_project_request_triggers_decompose() {
        let cfg = Config::default();
        // 用户实测场景：17 字符的项目型诉求（此前被 20 字符门槛误拦）
        let text = "帮我做一个完善的FPS第一人称射击游戏";
        assert!(
            should_auto_decompose(&cfg, text),
            "短项目诉求（≥12 字符）应触发自动拆解"
        );
    }

    #[test]
    fn terse_fix_request_skips_decompose() {
        let cfg = Config::default();
        // 简短修复诉求（<12 字符）：不拆解，避免多步噪音
        let text = "帮我修个bug";
        assert!(
            !should_auto_decompose(&cfg, text),
            "简短修复诉求不应触发拆解"
        );
    }

    #[test]
    fn compound_deliverable_task_triggers_decompose() {
        // 计划层漏判修复：复合交付物（检索 → HTML → PPT）必须触发自动拆解。
        let cfg = Config::default();
        let text = "搜索今天的AI新闻，并整理成html网页再成PPT给我看";
        assert!(
            should_auto_decompose(&cfg, text),
            "复合交付物任务应触发自动拆解（修复计划层漏判）"
        );
    }

    #[test]
    fn publish_plan_attaches_session_identity() {
        let bus = Arc::new(EventBus::default());
        let session = "ws.plan-test";
        let mut rx = bus.subscribe(&format!("{session}.*"));
        publish_plan(
            &bus,
            session,
            EventType::PlanRevision,
            json!({ "plan_revision": { "revisionId": "rev-1", "planId": "plan-1", "title": "t", "markdown": "m", "steps": [], "current": true } }),
        );
        let env = rx.try_recv().expect("应收到事件");
        assert_eq!(env.r#type, EventType::PlanRevision);
        assert_eq!(env.payload["session_key"], "ws.plan-test");
        assert_eq!(env.payload["key"], "ws.plan-test");
    }

    #[tokio::test]
    async fn run_autonomous_rejects_simple_task() {
        let cfg = Config::default();
        let bus = Arc::new(EventBus::default());
        let err = run_autonomous(
            cfg,
            "简单问题".to_string(),
            "ws.x".to_string(),
            bus,
            String::new(),
            None,
            ModeKind::Agent,
        )
        .await
        .expect_err("简单任务应被拒绝");
        assert!(err.to_string().contains("仅用于复杂/项目型任务"));
    }

    /// 计划审批闸门（`plan.require_approval`）：把 `PlanApproval` 状态机从
    /// 「零调用点」接成**真实决策点**的守卫。
    ///
    /// 背景（实测）：`plan::approval` 模块文档写着「审批闭环」，但全仓无人调用它；
    /// `plan_auto_decompose` 默认 true ⇒ 复杂任务拆解后**直接**跑满 max_steps 步。
    /// 下面两条用例分别钉住「拒绝 → 绝不启动运行」与「批准 → 真的启动运行」。
    mod plan_approval_gate {
        use super::*;

        /// 复杂/项目型任务（与 `should_auto_decompose` 用例同一句，保证 `qualifies` 通过）。
        const COMPLEX: &str = "请用 Rust 实现一个完整的 HTTP 服务器，包含路由、中间件、静态文件、TLS 与压力测试，并撰写架构文档与性能报告。";

        fn gated_cfg() -> Config {
            let mut cfg = Config::default();
            cfg.plan.require_approval = true;
            cfg
        }

        /// 等出现「plan.run」挂起审批后按 `approve` 裁决；最多等 5s。
        async fn judge_plan_approval(approve: bool) -> bool {
            use crate::guard::approval_registry::global_registry;
            for _ in 0..500 {
                let target = global_registry()
                    .pending_snapshots()
                    .into_iter()
                    .find(|p| p.tool == "plan.run");
                if let Some(p) = target {
                    let _ = global_registry().decide(&p.id, approve);
                    return true;
                }
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
            false
        }

        /// 拒绝：**绝不**进入第 2 步（启动运行实例），并如实给出错误帧与错误码。
        #[tokio::test]
        async fn rejected_plan_never_starts_a_run() {
            let _singleton_guard = crate::tests::test_serialization::lock().await;
            let bus = Arc::new(EventBus::default());
            let mut rx = bus.subscribe("**");
            let judge = tokio::spawn(judge_plan_approval(false));
            let res = tokio::time::timeout(
                std::time::Duration::from_secs(15),
                run_autonomous(
                    gated_cfg(),
                    COMPLEX.to_string(),
                    "ws.plan-gate-deny".to_string(),
                    bus.clone(),
                    String::new(),
                    None,
                    ModeKind::Agent,
                ),
            )
            .await
            .expect("审批应在超时内完成（拒绝路径不应卡住）");
            assert!(judge.await.unwrap_or(false), "裁决方应真的命中计划审批");

            let err = res.expect_err("拒绝后必须 fail-closed（不得返回成功）");
            assert!(
                err.to_string().contains("计划未执行"),
                "错误必须明确说明未执行: {err}"
            );

            let mut kinds: Vec<(EventType, Value)> = Vec::new();
            while let Ok(env) = rx.try_recv() {
                kinds.push((env.r#type, env.payload));
            }
            assert!(
                !kinds.iter().any(|(t, _)| *t == EventType::PlanRun),
                "被拒绝的计划**绝不能**启动运行实例（PlanRun 事件不得出现）: {:?}",
                kinds.iter().map(|(t, _)| *t).collect::<Vec<_>>()
            );
            assert!(
                kinds.iter().any(
                    |(t, p)| *t == EventType::PlanRevision && p["plan_approval"] == "rejected",
                ),
                "必须发布 rejected 结论（前端据此把卡片标成已拒绝）: {kinds:?}"
            );
            assert!(
                kinds
                    .iter()
                    .any(|(t, p)| *t == EventType::Error && p["code"] == "PLAN_APPROVAL_REJECTED"),
                "必须发带稳定错误码的错误帧: {kinds:?}"
            );
            assert!(
                kinds
                    .iter()
                    .any(|(t, p)| *t == EventType::Approval
                        && p["policy_rule"] == "tool.ask.plan.run"),
                "计划审批必须来自统一规则表，而不是另一条硬编码分支: {kinds:?}"
            );
        }

        /// 批准：闸门放行后**必须**进入第 2 步（启动运行实例）。
        #[tokio::test]
        async fn approved_plan_starts_the_run() {
            let _singleton_guard = crate::tests::test_serialization::lock().await;
            // 批准放行 → 第 2 步 `long_running::global().register(...)` 会落库。不隔离
            // `MARGUERITE_LONG_RUNNING_DB` 则把本夹具的运行实例写进用户真实
            // `~/.marguerite/long_running.db`（2026-11-26 实测单跑本用例 +1 行）。
            let root = crate::tests::test_serialization::unique_temp_path("plan-gate-allow");
            let _config = crate::tests::test_serialization::EnvVarGuard::set(
                "MARGUERITE_CONFIG_DIR",
                root.join("config"),
            );
            let _data = crate::tests::test_serialization::EnvVarGuard::set(
                "MARGUERITE_DATA_DIR",
                root.join("data"),
            );
            let _long_running = crate::tests::test_serialization::EnvVarGuard::set(
                "MARGUERITE_LONG_RUNNING_DB",
                root.join("long-running.db"),
            );
            let bus = Arc::new(EventBus::default());
            let mut rx = bus.subscribe("**");
            let judge = tokio::spawn(judge_plan_approval(true));
            // 只等「运行已启动」这一事实；后续离线执行（无 Key）会失败/重试，不关心终态。
            // 上限 8s：PlanRun 事件在批准后 1s 内必然发布，无需陪跑整个离线重试序列。
            let _ = tokio::time::timeout(
                std::time::Duration::from_secs(8),
                run_autonomous(
                    gated_cfg(),
                    COMPLEX.to_string(),
                    "ws.plan-gate-allow".to_string(),
                    bus.clone(),
                    String::new(),
                    None,
                    ModeKind::Agent,
                ),
            )
            .await;
            assert!(judge.await.unwrap_or(false), "裁决方应真的命中计划审批");

            let mut kinds: Vec<(EventType, Value)> = Vec::new();
            while let Ok(env) = rx.try_recv() {
                kinds.push((env.r#type, env.payload));
            }
            assert!(
                kinds.iter().any(|(t, _)| *t == EventType::PlanRun),
                "批准后必须启动运行实例: {:?}",
                kinds.iter().map(|(t, _)| *t).collect::<Vec<_>>()
            );
            assert!(
                kinds.iter().any(|(t, _)| *t == EventType::Approval),
                "审批请求必须经事件流下发（TUI 内联审批框依赖它）: {kinds:?}"
            );
        }

        /// 默认关闭：不开闸门时行为与旧版一致（不产生 plan.run 审批）。
        #[test]
        fn approval_gate_is_off_by_default() {
            assert!(
                !Config::default().plan.require_approval,
                "默认必须关闭：自动拆解后直接执行是长续航主张，不得静默改成等待批准"
            );
        }

        /// 「等待是被唤醒的」自证：裁决落在同一调度窗口，虚拟时钟**零推进**。
        ///
        /// `ApprovalGate::wait` 是「先订阅结果、再 `rx.changed()`」的唤醒式等待；
        /// 若它退回 `sleep(50ms)` 轮询（历史实现形态），`start_paused` 下的
        /// `tokio::time::Instant::now()` 至少前进 50ms，本用例必红 —— 这正是要钉住
        /// 的不变量。一条用例覆盖两阶段：
        /// - 批准：`decide(_, true)` 后立即得到 `plan_approval=approved`（闸门放行）；
        /// - 拒绝：`decide(_, false)` 后立即得到 `plan_approval=rejected` +
        ///   `PLAN_APPROVAL_REJECTED`，且 run 以「计划未执行」fail-closed。
        #[tokio::test(start_paused = true)]
        async fn plan_approval_is_woken_not_polled() {
            use crate::guard::approval_registry::{global_registry, DecisionResult};
            use crate::guard::gateway::ApprovalOutcome;

            // 计划存储与审批注册表都是进程级单例，必须与其它用例串行。
            let _serial = crate::tests::test_serialization::lock().await;
            // 放行后进入第 2 步会 `long_running::global().register(...)`，并可能把
            // 全局初始化时从真实库恢复出的 running 任务一并落回；不隔离就会污染
            // 用户真实 `~/.marguerite/long_running.db`（2026-11-26 实测单跑 +1 行、
            // 另把 8 条真机 running 标成 interrupted）。
            let root = crate::tests::test_serialization::unique_temp_path("plan-gate-woken");
            let _config = crate::tests::test_serialization::EnvVarGuard::set(
                "MARGUERITE_CONFIG_DIR",
                root.join("config"),
            );
            let _data = crate::tests::test_serialization::EnvVarGuard::set(
                "MARGUERITE_DATA_DIR",
                root.join("data"),
            );
            let _long_running = crate::tests::test_serialization::EnvVarGuard::set(
                "MARGUERITE_LONG_RUNNING_DB",
                root.join("long-running.db"),
            );

            // ── 阶段 1：批准 → 闸门放行 ──
            let approved_session = format!("ws.plan-gate-wake-{}", uuid::Uuid::new_v4());
            {
                let bus = Arc::new(EventBus::default());
                let mut approval_rx = bus.subscribe(&format!("{approved_session}.approval"));
                let mut revision_rx = bus.subscribe(&format!("{approved_session}.plan_revision"));
                let run = run_autonomous(
                    gated_cfg(),
                    COMPLEX.to_string(),
                    approved_session.clone(),
                    bus.clone(),
                    String::new(),
                    None,
                    ModeKind::Agent,
                );
                tokio::pin!(run);

                // Approval 事件由 run_autonomous 在**同一次 poll** 内、进入
                // `gate.wait` 之前发布：收到它即说明 run 此刻正挂在唤醒式等待上。
                // 5s 只是防挂死守卫（在 t0 之前，不参与零虚拟时间断言）。
                let approval = tokio::time::timeout(std::time::Duration::from_secs(5), async {
                    tokio::select! {
                        env = approval_rx.recv() => env.expect("approval 订阅不应关闭"),
                        _ = &mut run => panic!("计划在抬起 plan.run 审批前就提前结束"),
                    }
                })
                .await
                .expect("run_autonomous 必须抬起 plan.run 审批（未抬起说明闸门规则未命中）");
                assert_eq!(approval.r#type, EventType::Approval);
                assert_eq!(
                    approval.payload["tool"].as_str(),
                    Some("plan.run"),
                    "抬起的必须是计划执行审批"
                );
                assert_eq!(
                    approval.payload["policy_rule"].as_str(),
                    Some("tool.ask.plan.run"),
                    "审批必须来自统一规则表（Ask），而非硬编码分支"
                );
                let id = approval.payload["approval_id"]
                    .as_str()
                    .expect("审批事件必须携带 approval_id")
                    .to_string();

                // 零虚拟时间窗口：从裁决到 approved 结论发布，不得有任何定时器空转。
                let t0 = tokio::time::Instant::now();
                assert_eq!(
                    global_registry().decide(&id, true),
                    DecisionResult::Decided(ApprovalOutcome::Approved),
                    "批准必须经全局注册表按 approval_id 命中挂起项"
                );
                let mut approved = false;
                loop {
                    tokio::select! {
                        env = revision_rx.recv() => {
                            let env = env.expect("plan_revision 订阅不应关闭");
                            if env.payload["plan_approval"] == "approved" {
                                assert_eq!(
                                    env.payload["settled"].as_bool(),
                                    Some(true),
                                    "批准结论必须标记 settled"
                                );
                                approved = true;
                                break;
                            }
                        }
                        _ = &mut run => break,
                    }
                }
                // run 若已自行结束，结论仍可能已在队列里（事件先于返回发布）。
                if !approved {
                    while let Ok(env) = revision_rx.try_recv() {
                        if env.payload["plan_approval"] == "approved" {
                            assert_eq!(
                                env.payload["settled"].as_bool(),
                                Some(true),
                                "批准结论必须标记 settled"
                            );
                            approved = true;
                            break;
                        }
                    }
                }
                assert!(approved, "批准后必须发布 plan_approval=approved 的结论");
                assert_eq!(
                    tokio::time::Instant::now(),
                    t0,
                    "批准唤醒推进了虚拟时间：说明等待是 sleep 轮询而非唤醒"
                );
                // run future 在本块结束时丢弃：只验证闸门放行，不陪跑后续真实步骤。
            }

            // ── 阶段 2：拒绝 → 绝不放行 ──
            let rejected_session = format!("ws.plan-gate-wake-deny-{}", uuid::Uuid::new_v4());
            {
                let bus = Arc::new(EventBus::default());
                let mut approval_rx = bus.subscribe(&format!("{rejected_session}.approval"));
                let mut revision_rx = bus.subscribe(&format!("{rejected_session}.plan_revision"));
                let mut error_rx = bus.subscribe(&format!("{rejected_session}.error"));
                let run = run_autonomous(
                    gated_cfg(),
                    COMPLEX.to_string(),
                    rejected_session.clone(),
                    bus.clone(),
                    String::new(),
                    None,
                    ModeKind::Agent,
                );
                tokio::pin!(run);

                let approval = tokio::time::timeout(std::time::Duration::from_secs(5), async {
                    tokio::select! {
                        env = approval_rx.recv() => env.expect("approval 订阅不应关闭"),
                        _ = &mut run => panic!("计划在抬起 plan.run 审批前就提前结束"),
                    }
                })
                .await
                .expect("run_autonomous 必须抬起 plan.run 审批（未抬起说明闸门规则未命中）");
                let id = approval.payload["approval_id"]
                    .as_str()
                    .expect("审批事件必须携带 approval_id")
                    .to_string();

                let t0 = tokio::time::Instant::now();
                assert_eq!(
                    global_registry().decide(&id, false),
                    DecisionResult::Decided(ApprovalOutcome::Denied),
                    "拒绝必须经全局注册表按 approval_id 命中挂起项"
                );
                // 拒绝分支在 wait 返回后**同步**发事件并返回 Err，中间没有 await 点。
                let res = (&mut run).await;
                let err = res.expect_err("拒绝后必须 fail-closed（不得返回成功）");
                assert!(
                    err.to_string().contains("计划未执行"),
                    "错误必须以可理解的方式说明计划未执行: {err}"
                );
                assert_eq!(
                    tokio::time::Instant::now(),
                    t0,
                    "拒绝结论必须由裁决唤醒后同步发布，不得推进虚拟时间"
                );

                let mut rejected_settled = false;
                while let Ok(env) = revision_rx.try_recv() {
                    if env.payload["plan_approval"] == "rejected" {
                        assert_eq!(
                            env.payload["settled"].as_bool(),
                            Some(true),
                            "拒绝结论必须标记 settled"
                        );
                        rejected_settled = true;
                    }
                }
                assert!(
                    rejected_settled,
                    "拒绝后必须发布 plan_approval=rejected 的结论"
                );
                let mut rejected_code = false;
                while let Ok(env) = error_rx.try_recv() {
                    if env.payload["code"] == "PLAN_APPROVAL_REJECTED" {
                        rejected_code = true;
                    }
                }
                assert!(
                    rejected_code,
                    "拒绝后必须发布 PLAN_APPROVAL_REJECTED 错误帧"
                );
            }
        }
    }

    #[test]
    fn retryable_error_classification_is_honest() {
        // 瞬时错误可重试（无 provider 归类时按 Unknown 放行）
        assert!(is_retryable_step_error(&anyhow::anyhow!(
            "连接超时 timeout"
        )));
        assert!(is_retryable_step_error(&anyhow::anyhow!("502 Bad Gateway")));
        assert!(is_retryable_step_error(&anyhow::anyhow!(
            "Chat completion failed: 网络错误"
        )));
        // 确定性裁决不可重试（重试无意义且烧额度）
        assert!(
            !is_retryable_step_error(&anyhow::anyhow!("治理门裁决未通过（违反：C1），需人工放行")),
            "治理门拦截不可重试"
        );
        assert!(!is_retryable_step_error(&anyhow::anyhow!(
            "宪法违规：破坏性操作"
        )));
        assert!(
            !is_retryable_step_error(&anyhow::anyhow!(format!(
                "{} 反思门禁失败",
                crate::orchestration::REFLECT_GATE_MARKER
            ))),
            "反思门禁失败不可重试"
        );
    }

    /// T05 行为终点（真实调用点 `is_retryable_step_error`）：外层 context 含「治理门」
    /// 字样的**瞬时网络错误**必须可重试——旧实现的子串嗅探（只看 e.to_string()）
    /// 会把最外层 context 里的「治理门」当成确定性裁决，误判不可重试。
    #[test]
    fn transient_error_mentioning_governance_gate_is_retryable() {
        let transient = anyhow::Error::new(crate::model::error_taxonomy::ProviderError::new(
            crate::model::error_taxonomy::ProviderErrorClass::Network,
            "raw transport failure",
        ))
        .context("讨论「治理门」设计时网络中断（timeout）");
        assert!(transient.to_string().contains("治理门"));
        assert!(
            is_retryable_step_error(&transient),
            "含「治理门」字样的瞬时网络错误必须可重试（旧实现误判不可重试）"
        );
    }

    /// P2-12：`plan_step_budget` 的配置读取走进程级缓存——第二次调用不得再
    /// `Config::load()`（旧实现每步都解析配置文件）。
    #[test]
    fn step_budget_reads_config_through_process_cache() {
        use std::sync::atomic::Ordering;
        let _ = plan_step_budget("编译整个项目");
        let after_first = PLAN_CONFIG_LOADS.load(Ordering::Relaxed);
        let _ = plan_step_budget("编译整个项目");
        let after_second = PLAN_CONFIG_LOADS.load(Ordering::Relaxed);
        assert_eq!(
            after_second, after_first,
            "第二次 plan_step_budget 不得再次 Config::load()（缓存未生效）"
        );
        // 返回值必须落在合法域内（显式配置优先，否则按任务档位）。
        let t = plan_step_budget("编译整个项目");
        assert!(t > 0, "plan_step_budget 必须为正的墙钟预算");
        assert!(
            t <= crate::agent::budget_policy::MAX_STEP_SECS,
            "step 预算不得超过硬护栏：{t}"
        );
    }

    /// N2 行为终点：计划步骤 dispatch 的作用域必须把产物登记到**本次会话**。
    ///
    /// 以真实的登记调用形态（`record_artifact(current_session(), path, kind)`）+ 真实
    /// 台账读取（`list_artifacts`，即 `artifacts.list` 的数据源）验证：作用域内产出的
    /// 文件出现在该会话的产物列表里；作用域缺失时（旧实现）产物落到默认会话、列表为空。
    #[tokio::test]
    async fn with_step_scope_attributes_artifacts_to_the_run_session() {
        let session = format!("sess-n2-{}", uuid::Uuid::new_v4());
        let run_id = "run-n2";
        let dir = std::env::temp_dir().join(format!("marguerite-n2-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("output.html");
        std::fs::write(&file, b"<h1>ok</h1>").unwrap();
        let path = file.to_string_lossy().to_string();

        crate::tools::file_change::clear_artifacts(&session);
        crate::tools::file_change::clear_artifacts("");

        // 与 fs.rs 写文件后完全相同的登记形态：会话取自 SESSION task-local。
        with_step_scope(&session, run_id, async {
            let sess = crate::usage::SESSION
                .try_with(|s| s.clone())
                .unwrap_or_default();
            crate::tools::file_change::record_artifact(&sess, &path, "created");
        })
        .await;

        let (items, _, _) = crate::tools::file_change::list_artifacts(&session, None, 50);
        assert!(
            items.iter().any(|a| a.path == path),
            "计划步骤产出的文件必须登记到本次会话（N2），实际: {:?}",
            items.iter().map(|a| a.path.clone()).collect::<Vec<_>>()
        );

        crate::tools::file_change::clear_artifacts(&session);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// ETA 口径守卫：无完成样本时**必须**为 (0,0)（前端据此降级为纯进度条，
    /// 绝不虚报剩余时间）；有样本时按真实均值 × 剩余步数推算。
    #[test]
    fn step_timing_estimate_never_fabricates_without_samples() {
        assert_eq!(step_timing_estimate(&[], 5), (0, 0), "无样本不得虚报 ETA");
        assert_eq!(step_timing_estimate(&[], 0), (0, 0));
    }

    #[test]
    fn step_timing_estimate_uses_real_average() {
        // 已完成两步 1s / 3s → 均值 2s；剩 3 步 → ETA 6s
        assert_eq!(step_timing_estimate(&[1000, 3000], 3), (2000, 6000));
        // 剩余 0 步 → ETA 归零，但均值仍如实给出（前端展示单步均值）
        assert_eq!(step_timing_estimate(&[1000, 3000], 0), (2000, 0));
    }

    /// 极端样本不得 panic（整数溢出在 release 下会回绕成荒谬的小 ETA）。
    #[test]
    fn step_timing_estimate_saturates_on_huge_samples() {
        let (avg, eta) = step_timing_estimate(&[u64::MAX], usize::MAX);
        assert_eq!(avg, u64::MAX);
        assert_eq!(eta, u64::MAX, "饱和而非回绕");
    }

    /// 前端契约守卫：并行聚合项必须带真实耗时/尝试次数/超时标记，
    /// 且 `ok` → status 的映射不得反向（失败绝不能显示成 completed）。
    #[test]
    fn parallel_result_carries_real_timing_and_honest_status() {
        let ok = parallel_result_json("s1", "编码", true, "已完成：编码", 1234, 1, false);
        assert_eq!(ok["status"], "completed");
        assert_eq!(ok["elapsedMs"], 1234);
        assert_eq!(ok["attempts"], 1);
        assert_eq!(ok["timedOut"], false);
        assert_eq!(ok["stepId"], "s1");

        let failed = parallel_result_json("s2", "测试", false, "执行失败：超时", 900, 3, true);
        assert_eq!(failed["status"], "failed", "失败不得被标成 completed");
        assert_eq!(failed["attempts"], 3, "重试次数须如实回传");
        assert_eq!(failed["timedOut"], true, "超时须与远端报错区分");
    }

    /// 每调用唯一的临时工作区（避免并行测试共享目录竞态）。
    fn tmp_workspace(tag: &str) -> std::path::PathBuf {
        use std::sync::atomic::{AtomicU64, Ordering};
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let seq = SEQ.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!(
            "mgt_plan_gate_{}_{}_{}",
            std::process::id(),
            tag,
            seq
        ));
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    /// 构造一个含必需条目的最小 `.pptx`（未压缩 ZIP）字节串。
    ///
    /// 完成门禁现在会校验办公交付物的**容器真实性**（缺陷 E1），因此测试里
    /// 不能再拿纯文本冒充 `presentation.pptx`。
    fn minimal_pptx_bytes() -> Vec<u8> {
        let names = ["[Content_Types].xml", "ppt/presentation.xml"];
        let mut out = Vec::new();
        let mut offsets = Vec::new();
        for name in names {
            offsets.push(out.len() as u32);
            out.extend_from_slice(&[0x50, 0x4B, 0x03, 0x04]); // local file header
            out.extend_from_slice(&20u16.to_le_bytes()); // version needed
            out.extend_from_slice(&0u16.to_le_bytes()); // flags
            out.extend_from_slice(&0u16.to_le_bytes()); // compression = stored
            out.extend_from_slice(&0u16.to_le_bytes()); // mod time
            out.extend_from_slice(&0u16.to_le_bytes()); // mod date
            out.extend_from_slice(&0u32.to_le_bytes()); // crc32
            out.extend_from_slice(&0u32.to_le_bytes()); // compressed size
            out.extend_from_slice(&0u32.to_le_bytes()); // uncompressed size
            out.extend_from_slice(&(name.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes()); // extra len
            out.extend_from_slice(name.as_bytes());
        }
        let cd_start = out.len() as u32;
        for (i, name) in names.iter().enumerate() {
            out.extend_from_slice(&[0x50, 0x4B, 0x01, 0x02]); // central directory
            out.extend_from_slice(&20u16.to_le_bytes()); // version made by
            out.extend_from_slice(&20u16.to_le_bytes()); // version needed
            out.extend_from_slice(&0u16.to_le_bytes()); // flags
            out.extend_from_slice(&0u16.to_le_bytes()); // compression
            out.extend_from_slice(&0u16.to_le_bytes()); // mod time
            out.extend_from_slice(&0u16.to_le_bytes()); // mod date
            out.extend_from_slice(&0u32.to_le_bytes()); // crc32
            out.extend_from_slice(&0u32.to_le_bytes()); // compressed size
            out.extend_from_slice(&0u32.to_le_bytes()); // uncompressed size
            out.extend_from_slice(&(name.len() as u16).to_le_bytes()); // name len
            out.extend_from_slice(&0u16.to_le_bytes()); // extra len
            out.extend_from_slice(&0u16.to_le_bytes()); // comment len
            out.extend_from_slice(&0u16.to_le_bytes()); // disk start
            out.extend_from_slice(&0u16.to_le_bytes()); // internal attrs
            out.extend_from_slice(&0u32.to_le_bytes()); // external attrs
            out.extend_from_slice(&offsets[i].to_le_bytes()); // local header offset
            out.extend_from_slice(name.as_bytes());
        }
        let cd_size = out.len() as u32 - cd_start;
        out.extend_from_slice(&[0x50, 0x4B, 0x05, 0x06]); // EOCD
        out.extend_from_slice(&0u16.to_le_bytes()); // disk number
        out.extend_from_slice(&0u16.to_le_bytes()); // cd start disk
        out.extend_from_slice(&(names.len() as u16).to_le_bytes()); // entries this disk
        out.extend_from_slice(&(names.len() as u16).to_le_bytes()); // total entries
        out.extend_from_slice(&cd_size.to_le_bytes());
        out.extend_from_slice(&cd_start.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // comment len
        out
    }

    /// R68：硬约束必须真的对产物做检查，且**只查产物不查正文**（正文复述会误报）。
    #[test]
    fn hard_constraints_are_checked_against_artifacts_only() {
        // 用 uuid 隔离临时目录：测试并行跑，共享目录会互相删文件（本用例第一版就这么翻的车）。
        let ws = std::env::temp_dir().join(format!("marg_hc_{}", uuid::Uuid::new_v4()));
        let _ = std::fs::remove_dir_all(&ws);
        std::fs::create_dir_all(&ws).unwrap();

        let prompt = "做个分子网站，不要用占位符";
        // 1) 产物含占位符 → 必须报违规
        std::fs::write(ws.join("output.html"), "<div>TODO: 待补充</div>").unwrap();
        let (v, checked) = check_hard_constraints(prompt, &["output.html".to_string()], &ws);
        assert_eq!(checked, 1);
        assert_eq!(v.len(), 1, "占位符必须被抓到");
        assert!(v[0].raw.contains("占位符"));

        // 2) 干净产物 → 无违规
        std::fs::write(ws.join("output.html"), "<div>完整内容，没有待补标记</div>").unwrap();
        let (v, checked) = check_hard_constraints(prompt, &["output.html".to_string()], &ws);
        assert_eq!(checked, 1);
        assert!(v.is_empty(), "干净产物不得误报：{v:?}");

        // 3) 没有产物可读 → checked=0（调用方据此提示「未能对账」，不假装通过）
        let (v, checked) = check_hard_constraints(prompt, &["missing.html".to_string()], &ws);
        assert_eq!(checked, 0);
        assert!(v.is_empty());

        // 4) 没有约束的 prompt → 不检查（checked=0）
        let (_, checked) = check_hard_constraints("做个网站", &["output.html".to_string()], &ws);
        assert_eq!(checked, 0);

        let _ = std::fs::remove_dir_all(&ws);
    }

    /// Gap1：基准句解析出契约声明的必需产物（HTML + PPT）。
    #[test]
    fn required_artifacts_for_baseline_lists_html_and_pptx() {
        let required = required_artifacts_for("搜索今天的AI新闻，并整理成html网页再成PPT给我看");
        assert!(
            required.iter().any(|p| p == "output.html"),
            "必需产物应含 output.html，实际 {required:?}"
        );
        assert!(
            required.iter().any(|p| p == "presentation.pptx"),
            "必需产物应含 presentation.pptx，实际 {required:?}"
        );
        // 非复合任务无契约 → 无必需产物（不误伤普通复杂任务）
        assert!(required_artifacts_for("帮我做一个完善的FPS第一人称射击游戏").is_empty());
    }

    /// Gap3：步骤标题里声明的产物路径被精确提取（供步骤级完成核验）。
    #[test]
    fn step_target_paths_extracts_declared_artifacts() {
        let t = "[HTML] 生成 HTML 网页（output.html）。";
        let paths = step_target_paths(t);
        assert_eq!(paths, vec!["output.html".to_string()]);
        let t2 = "[PPT] 生成 PPT（presentation.pptx）。";
        assert_eq!(step_target_paths(t2), vec!["presentation.pptx".to_string()]);
        // 无产物路径的步骤（理解需求 / 检索）不施加约束
        assert!(step_target_paths("理解需求与约束").is_empty());
        assert!(
            step_target_paths("[检索] 围绕「今天的AI新闻」进行联网检索，汇总可信来源与要点。")
                .is_empty()
        );
        // 版本号类 token（无已知扩展名）不误当产物
        assert!(step_target_paths("升级到 v2.0 并兼容 1.5").is_empty());
    }

    /// 回归（2026-11-21）：标题声明「产物写入 artifacts/.../，至少包含 design-spec.md」时，
    /// 裸文件名必须继承最近的目录，否则步骤门禁会去工作区根目录找一个不存在的文件，
    /// 把已真实落盘的产物判成缺失并触发无休止重规划。
    #[test]
    fn step_target_paths_inherits_nearest_artifact_directory() {
        let t = "[架构设计] 产物写入当前工作区 artifacts/muse-canvas-batch-01/，\
                 至少包含 design-spec.md 和 design-board.html；先给出简短计划。";
        assert_eq!(
            step_target_paths(t),
            vec![
                "artifacts/muse-canvas-batch-01/design-spec.md".to_string(),
                "artifacts/muse-canvas-batch-01/design-board.html".to_string(),
            ]
        );
        // 已带分隔符 / 绝对路径不重复拼接目录。
        assert_eq!(
            step_target_paths("[编码] 写入 src/output.html"),
            vec!["src/output.html".to_string()]
        );
        assert_eq!(
            step_target_paths("[编码] 写入 C:\\tmp\\out\\report.docx"),
            vec!["C:\\tmp\\out\\report.docx".to_string()]
        );
    }

    #[test]
    fn step_scope_hint_pins_single_artifact_contract() {
        let hint = step_scope_hint("[文档] 生成 文档（artifacts/x/design-spec.md）。");
        assert!(hint.contains("本步唯一交付路径：artifacts/x/design-spec.md"), "{hint}");
        assert!(hint.contains("不要在本步创建、重写或预生成"), "{hint}");
        assert!(
            step_scope_hint("理解需求与约束").is_empty(),
            "分析步不得被产物约束误伤"
        );
    }

    fn started_multi_step_run(session: &str) -> (String, String) {
        let created = plan::plans_create(&json!({
            "prompt": "帮我做一个完整的 FPS 射击游戏",
            "session": session,
        }));
        let revision_id = created["revision"]["revisionId"]
            .as_str()
            .expect("应产出规划修订")
            .to_string();
        let started = plan::plans_run(&json!({
            "revisionId": revision_id,
            "sessionKey": session,
        }));
        assert!(
            started["run"]["steps"].as_array().is_some_and(|steps| steps.len() > 1),
            "本用例至少需要两个步骤：{started}"
        );
        let run_id = started["run"]["runId"]
            .as_str()
            .expect("应产出 runId")
            .to_string();
        (revision_id, run_id)
    }

    fn long_running_ids() -> std::collections::HashSet<String> {
        let g = long_running::global()
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        g.list().iter().map(|task| task.task_id.clone()).collect()
    }

    fn new_long_running_status(
        before: &std::collections::HashSet<String>,
        goal: &str,
    ) -> Option<String> {
        let g = long_running::global()
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        g.list()
            .into_iter()
            .find(|task| !before.contains(&task.task_id) && task.goal == goal)
            .map(|task| task.status.as_str().to_string())
    }

    fn plan_checkpoint_status(run_id: &str) -> Option<String> {
        crate::agent::task_checkpoint::default_store()
            .ok()?
            .get(run_id)
            .map(|checkpoint| checkpoint.status)
    }

    struct GoalReset;

    impl GoalReset {
        fn new() -> Self {
            let mut registry = crate::goal::global()
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if registry.get().is_some() {
                let _ = registry.complete();
            }
            registry.disarm();
            Self
        }
    }

    impl Drop for GoalReset {
        fn drop(&mut self) {
            let mut registry = crate::goal::global()
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if registry.get().is_some() {
                let _ = registry.complete();
            }
            registry.disarm();
        }
    }

    /// 本地 LLM 替身服务器的回环绑定地址；端口 0 表示由 OS 分配空闲临时端口。
    const LLM_STUB_BIND_ADDR: &str = "127.0.0.1:0";
    /// 本地 LLM 替身服务器的 base URL 模板（`{addr}` 替换为实际监听地址）。
    const LLM_STUB_BASE_URL_TEMPLATE: &str = "http://{addr}";

    async fn responding_llm_server(body: &str) -> String {
        use tokio::io::AsyncWriteExt;
        let listener = tokio::net::TcpListener::bind(LLM_STUB_BIND_ADDR)
            .await
            .expect("应绑定本地模型替身");
        let addr = listener.local_addr().expect("应取得监听地址");
        let body = body.to_string();
        tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    break;
                };
                let body = body.clone();
                tokio::spawn(async move {
                    let mut buf = Vec::new();
                    loop {
                        let Some(request) = crate::tests::mock_http::read_request_keepalive(
                            &mut socket,
                            &mut buf,
                        )
                        .await
                        else {
                            break;
                        };
                        if request.is_empty() {
                            continue;
                        }
                        let header = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: keep-alive\r\n\r\n",
                            body.len()
                        );
                        if socket.write_all(header.as_bytes()).await.is_err()
                            || socket.write_all(body.as_bytes()).await.is_err()
                            || socket.flush().await.is_err()
                        {
                            break;
                        }
                    }
                });
            }
        });
        LLM_STUB_BASE_URL_TEMPLATE.replace("{addr}", &addr.to_string())
    }

    async fn silent_llm_server() -> String {
        let listener = tokio::net::TcpListener::bind(LLM_STUB_BIND_ADDR)
            .await
            .expect("应绑定本地停滞端点");
        let addr = listener.local_addr().expect("应取得监听地址");
        tokio::spawn(async move {
            let mut held = Vec::new();
            while let Ok((socket, _)) = listener.accept().await {
                held.push(socket);
            }
        });
        LLM_STUB_BASE_URL_TEMPLATE.replace("{addr}", &addr.to_string())
    }

    #[tokio::test]
    async fn completion_gate_rejection_unifies_terminal_projections() {
        let _singleton = crate::tests::test_serialization::lock().await;
        let root = crate::tests::test_serialization::unique_temp_path("gate-four-state");
        let _config = crate::tests::test_serialization::EnvVarGuard::set(
            "MARGUERITE_CONFIG_DIR",
            root.join("config"),
        );
        let _data = crate::tests::test_serialization::EnvVarGuard::set(
            "MARGUERITE_DATA_DIR",
            root.join("data"),
        );
        let _long_running = crate::tests::test_serialization::EnvVarGuard::set(
            "MARGUERITE_LONG_RUNNING_DB",
            root.join("long-running.db"),
        );
        let _goal = GoalReset::new();
        let prompt = format!(
            "请用 Rust 实现一个完整的 HTTP 服务器，包含路由、中间件、静态文件、TLS 与压力测试，并撰写架构文档与性能报告。任务编号 {}",
            uuid::Uuid::new_v4()
        );
        let mut config = Config::default();
        assert!(qualifies(&config, &prompt), "前置条件：必须进入自动计划");
        assert!(
            required_artifacts_for(&prompt).is_empty(),
            "本夹具用无实质结论触发门禁，不应混入产物缺失路径"
        );
        let url = responding_llm_server(
            r#"{"choices":[{"message":{"content":"已完成。"},"finish_reason":"stop"}],"usage":{"prompt_tokens":10,"completion_tokens":2,"total_tokens":12}}"#,
        )
        .await;
        config.model.provider = "custom".to_string();
        config.model.model_name = "offline-test".to_string();
        config.model.api_key = "offline-test".to_string();
        config.model.base_url = url;
        config.model.timeout_secs = 10;
        let session = format!("ws.gate-four-state-{}", uuid::Uuid::new_v4());
        let bus = Arc::new(EventBus::default());
        let mut rx = bus.subscribe("**");
        let before = long_running_ids();

        let outcome = tokio::time::timeout(
            std::time::Duration::from_secs(60),
            run_autonomous(
                config,
                prompt.clone(),
                session.clone(),
                bus,
                String::new(),
                None,
                ModeKind::Agent,
            ),
        )
        .await
        .expect("自动计划应在 60s 内到达完成门禁")
        .expect("模型替身应让各步骤执行到完成门禁");
        assert!(!outcome.completion_verdict.allowed, "无实质结论必须被完成门禁否决");

        let runs = plan::plans_list_for_session(&json!({"sessionKey": session}));
        let run = runs["runs"]
            .as_array()
            .and_then(|runs| runs.first())
            .expect("应存在本次 PlanRun")
            .clone();
        let run_id = run["runId"].as_str().expect("runId").to_string();
        let lrt_status = new_long_running_status(&before, &prompt);
        let checkpoint_status = plan_checkpoint_status(&run_id);
        let actual = json!({
            "planRun": run["status"],
            "longRunning": lrt_status,
            "checkpoint": checkpoint_status,
            "completionAllowed": outcome.completion_verdict.allowed,
        });
        assert_eq!(
            actual,
            json!({
                "planRun": "partial",
                "longRunning": "failed",
                "checkpoint": "partial",
                "completionAllowed": false,
            }),
            "门禁否决后四态必须由同一裁决产生"
        );
        assert_eq!(run["terminalReason"], "completion_gate_blocked");

        let mut first_running_revision = None;
        let mut completed_events = 0usize;
        let mut final_partial_revision = 0;
        while let Ok(env) = rx.try_recv() {
            if env.r#type != EventType::PlanRun || env.payload["plan_run"]["runId"] != run_id {
                continue;
            }
            let revision = env.payload["plan_run"]["stateRevision"]
                .as_u64()
                .unwrap_or(0);
            match env.payload["plan_run"]["status"].as_str() {
                Some("running") => {
                    first_running_revision = Some(
                        first_running_revision.map_or(revision, |current: u64| current.min(revision)),
                    );
                }
                Some("completed") => completed_events += 1,
                Some("partial") => final_partial_revision = revision,
                _ => {}
            }
        }
        assert_eq!(
            completed_events, 0,
            "门禁未裁决前不得向消费者发布 provisional completed"
        );
        assert!(
            final_partial_revision > first_running_revision.expect("应有运行中事件"),
            "最终 partial 的状态版本必须高于运行中事件"
        );
    }

    #[tokio::test]
    async fn manual_goal_stop_cancels_run_and_finalizes_checkpoint() {
        let _singleton = crate::tests::test_serialization::lock().await;
        let root = crate::tests::test_serialization::unique_temp_path("manual-goal-stop");
        let _config = crate::tests::test_serialization::EnvVarGuard::set(
            "MARGUERITE_CONFIG_DIR",
            root.join("config"),
        );
        let _data = crate::tests::test_serialization::EnvVarGuard::set(
            "MARGUERITE_DATA_DIR",
            root.join("data"),
        );
        let _long_running = crate::tests::test_serialization::EnvVarGuard::set(
            "MARGUERITE_LONG_RUNNING_DB",
            root.join("long-running.db"),
        );
        let _goal = GoalReset::new();
        crate::goal::global()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .create("首轮即达到目标轮次上限", Some(0))
            .expect("应创建首轮停止的 armed Goal");
        let session = format!("ws.manual-goal-stop-{}", uuid::Uuid::new_v4());
        let (revision_id, run_id) = started_multi_step_run(&session);
        let revision = plan::get_revision_view(&revision_id).expect("修订应存在");
        let goal_prompt = plan_goal_context(
            revision["title"].as_str().unwrap_or(""),
            revision["markdown"].as_str().unwrap_or(""),
        );
        let before = long_running_ids();
        crate::agent::task_checkpoint::default_store()
            .expect("checkpoint store")
            .record(crate::agent::task_checkpoint::TaskCheckpoint::new(
                run_id.clone(),
                session.clone(),
                "manual Goal fixture",
            ))
            .expect("应建立运行 checkpoint");
        let bus = Arc::new(EventBus::default());
        let mut rx = bus.subscribe("**");

        tokio::time::timeout(
            std::time::Duration::from_secs(5),
            run_plan_revision_steps(
                Config::default(),
                revision_id,
                run_id.clone(),
                session,
                bus,
                String::new(),
            ),
        )
        .await
        .expect("Goal 停止不应等待 dispatch")
        .expect("Goal 停止应经现有 runner 收尾");

        let view = plan::plans_checklist(&json!({"runId": run_id}));
        assert_eq!(view["run"]["status"], "cancelled", "Goal 停止必须真正取消 run");
        assert!(view["run"]["finishedAt"].is_number(), "取消必须写 finishedAt");
        assert!(view["run"]["steps"].as_array().is_some_and(|steps| {
            steps.iter().all(|step| {
                !matches!(step["status"].as_str(), Some("pending" | "in_progress"))
            })
        }));
        assert_eq!(plan_checkpoint_status(&run_id).as_deref(), Some("cancelled"));
        assert_eq!(
            new_long_running_status(&before, &goal_prompt).as_deref(),
            Some("failed")
        );
        let saw_cancelled = std::iter::from_fn(|| rx.try_recv().ok()).any(|env| {
            env.r#type == EventType::PlanRun
                && env.payload["plan_run"]["runId"] == run_id
                && env.payload["plan_run"]["status"] == "cancelled"
        });
        assert!(saw_cancelled, "必须广播 cancelled 终态");
    }

    #[tokio::test]
    async fn manual_dispatch_timeout_carries_step_reason_and_settles_run() {
        let _singleton = crate::tests::test_serialization::lock().await;
        let root = crate::tests::test_serialization::unique_temp_path("manual-step-timeout");
        let _config = crate::tests::test_serialization::EnvVarGuard::set(
            "MARGUERITE_CONFIG_DIR",
            root.join("config"),
        );
        let _data = crate::tests::test_serialization::EnvVarGuard::set(
            "MARGUERITE_DATA_DIR",
            root.join("data"),
        );
        let _long_running = crate::tests::test_serialization::EnvVarGuard::set(
            "MARGUERITE_LONG_RUNNING_DB",
            root.join("long-running.db"),
        );
        let _goal = GoalReset::new();
        let session = format!("ws.manual-step-timeout-{}", uuid::Uuid::new_v4());
        let (revision_id, run_id) = started_multi_step_run(&session);
        let revision = plan::get_revision_view(&revision_id).expect("修订应存在");
        let goal_prompt = plan_goal_context(
            revision["title"].as_str().unwrap_or(""),
            revision["markdown"].as_str().unwrap_or(""),
        );
        let first_step_id = plan::plans_checklist(&json!({"runId": run_id}))["run"]["steps"][0]
            ["stepId"]
            .as_str()
            .expect("首个 stepId")
            .to_string();
        let before = long_running_ids();
        let mut config = Config::default();
        config.model.provider = "custom".to_string();
        config.model.model_name = "offline-test".to_string();
        config.model.api_key = "offline-test".to_string();
        config.model.base_url = silent_llm_server().await;
        config.model.timeout_secs = 30;
        config.plan.step_timeout_secs = 1;
        let bus = Arc::new(EventBus::default());
        let mut rx = bus.subscribe("**");

        tokio::time::timeout(
            std::time::Duration::from_secs(8),
            run_plan_revision_steps(
                config,
                revision_id,
                run_id.clone(),
                session,
                bus,
                String::new(),
            ),
        )
        .await
        .unwrap_or_else(|_| panic!("手动 dispatch 超过 8s watchdog，runId={run_id}"))
        .expect("超时应进入现有失败收尾，而不是挂起");

        let view = plan::plans_checklist(&json!({"runId": run_id}));
        assert_eq!(view["run"]["status"], "failed", "超时必须落失败终态");
        let reason = view["run"]["steps"][0]["reason"]
            .as_str()
            .expect("超时步骤必须记录原因");
        assert!(reason.contains(&first_step_id), "原因必须带 stepId：{reason}");
        assert!(
            reason.contains("超时") || reason.contains("预算"),
            "原因必须明确超时/预算：{reason}"
        );
        assert_eq!(plan_checkpoint_status(&run_id).as_deref(), Some("failed"));
        assert_eq!(
            new_long_running_status(&before, &goal_prompt).as_deref(),
            Some("failed")
        );
        let saw_failed = std::iter::from_fn(|| rx.try_recv().ok()).any(|env| {
            env.r#type == EventType::PlanRun
                && env.payload["plan_run"]["runId"] == run_id
                && env.payload["plan_run"]["status"] == "failed"
        });
        assert!(saw_failed, "必须广播失败终态");
    }

    /// Gap1：计划路径完成门禁对「契约声明的必需产物」做落盘强约束——
    /// 产物缺失 → MissingArtifact 阻断（终态 partial）；产物落盘 → 放行（completed）。
    #[test]
    fn plan_completion_gate_blocks_on_missing_required_artifact() {
        let ws = tmp_workspace("gate");
        let gate = CompletionGate::new();
        let shell: Arc<dyn ShellRunner> = Arc::new(RealShellRunner);
        let prompt = "搜索今天的AI新闻，并整理成html网页再成PPT给我看";
        // 足够长的聚合结论（避免 EmptyResult 干扰），但未声明任何相对路径产物。
        let reply = "第 1 步：已完成 AI 新闻检索，汇总了若干可信来源与要点，供后续整理使用。\
                     第 2 步：已整理为网页内容。第 3 步：已整理为演示内容。";
        let required = required_artifacts_for(prompt);
        let refs: Vec<&str> = required.iter().map(String::as_str).collect();
        let missing = gate.evaluate(prompt, reply, &refs, &ws, &shell, None);
        assert!(
            !missing.allowed,
            "必需产物缺失时不得放行（这正是「4 秒已完成却无交付物」的修复）"
        );
        assert!(
            missing
                .blocked_by
                .contains(&crate::governance::completion_gate::BlockReason::MissingArtifact),
            "应以 MissingArtifact 阻断，实际 {:?}",
            missing.blocked_by
        );

        // 产物真实落盘（非空 + 合法容器）后 → 放行。
        std::fs::write(ws.join("output.html"), "<html>news</html>").unwrap();
        std::fs::write(ws.join("presentation.pptx"), minimal_pptx_bytes()).unwrap();
        let ok = gate.evaluate(prompt, reply, &refs, &ws, &shell, None);
        assert!(
            ok.allowed,
            "必需产物全部落盘且非空应放行：{:?}",
            ok.warnings
        );
        let _ = std::fs::remove_dir_all(&ws);
    }

    /// Gap1/Gap3：步骤级产物核验——标题声明了产物但文件缺失 → 该步不得判完成。
    #[test]
    fn step_level_gate_rejects_missing_declared_artifact() {
        let ws = tmp_workspace("step");
        let gate = CompletionGate::new();
        let title = "[HTML] 生成 HTML 网页（output.html）。";
        let targets = step_target_paths(title);
        assert_eq!(targets.len(), 1);
        let missing: Vec<String> = targets
            .iter()
            .filter(|p| !gate.verify_required_artifacts(&[p.as_str()], &ws).all_ok())
            .cloned()
            .collect();
        assert_eq!(missing, vec!["output.html".to_string()], "缺失产物应被识别");
        // 落盘后不再算缺失 → 步骤可判完成
        std::fs::write(ws.join("output.html"), "<html>x</html>").unwrap();
        assert!(
            gate.verify_required_artifacts(&["output.html"], &ws)
                .all_ok(),
            "产物落盘后步骤级核验应通过"
        );
        let _ = std::fs::remove_dir_all(&ws);
    }

    /// Gap2：计划路径的子步骤编排形态由 mode_route 偏置，五档映射下
    /// `bias_strategy(Solo)` 至少产出 **4 个互异** 形态标签（Plan/Agent 同为 Solo，
    /// 但 Plan 档由写工具硬拒绝与 Agent 区分）。
    #[test]
    fn plan_step_shape_is_mode_biased_four_distinct() {
        let labels: Vec<&str> = ModeKind::ALL
            .iter()
            .map(|k| mode_route(*k).bias_strategy(AgentMode::Solo).label())
            .collect();
        let mut uniq = labels.clone();
        uniq.sort_unstable();
        uniq.dedup();
        assert!(
            uniq.len() >= 4,
            "五档模式的计划子步骤形态至少应有 4 个互异标签，实际 {labels:?}"
        );
        // 显式锚定每档
        assert_eq!(
            mode_route(ModeKind::Plan).bias_strategy(AgentMode::Solo),
            AgentMode::Solo
        );
        assert_eq!(
            mode_route(ModeKind::Agent).bias_strategy(AgentMode::Solo),
            AgentMode::Solo
        );
        assert_eq!(
            mode_route(ModeKind::Ensemble).bias_strategy(AgentMode::Solo),
            AgentMode::ExpertTeam,
            "Ensemble(MultiCandidate) 必须体现多 Agent 强编排"
        );
        assert_eq!(
            mode_route(ModeKind::Bloom).bias_strategy(AgentMode::Solo),
            AgentMode::DualLeader
        );
        assert_eq!(
            mode_route(ModeKind::OmniTranscend).bias_strategy(AgentMode::Solo),
            AgentMode::Cluster
        );
    }
}
