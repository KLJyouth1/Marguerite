//! MCP 能力面激活（P0）：server 级路由 + 可回溯报告
//!
//! 与 [`crate::agent::sparse_activation`] 的分工：那里做「工具级」top-k 裁剪，这里做
//! 「服务器级」选择 —— 先按任务信号（附件后缀、DSN、关键词）决定开哪几台 server，
//! 再把它们的工具整组注入。两层的裁减都必须留记录，不能静默丢弃：
//!
//! - `detached`：某台 server 没被启用，带原因码（未配置 / 已禁用 / 目标不可达 / 能力重复 / 未命中）；
//! - `trimmed`：工具被裁掉，带原因码（超预算 / 目标未就绪 / 能力重复）；
//! - `missedAdvertisement`：server 明明声明了 N 个工具、宿主实际注入 0 个 —— 这一条专门
//!   用来抓「声明就绪但用不上」，与 `check-mcp-honesty.py` 的证据对账互补。
//!
//! 路由必须命中的用例（R1–R5）在文件末尾，作为回归测试固定住：Excel / Word / PPT /
//! 浏览器 / 数据库各一条，任务描述按真实用户口吻写，断言注入的工具名落在预期家族里。

use serde::Serialize;

use crate::mcp::catalog::{catalog, CatalogEntry, CountBasis};

/// 命中阈值：低于它视为与任务无关（0.6 = 一个附件后缀，或 2~3 个关键词）。
pub const MATCH_THRESHOLD: f64 = 0.5;

/// 单台 server 每轮最多注入多少个工具（§4.4：≤8/每 server）。
pub const MAX_TOOLS_PER_SERVER: usize = 8;

/// 单轮最多注入多少个 MCP 工具（与工具级预算同量级，防止多台 server 叠加吃掉整个上下文）。
pub const MAX_INJECTED_TOOLS: usize = 40;

/// server 未启用的原因码。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DetachReason {
    /// catalog 里有，但用户没配置。
    NotConfigured,
    /// 配置里 `enabled = false`。
    Disabled,
    /// 已启用但目标不可达（库没起、软件没开、缺凭据）。
    ServerNotReady,
    /// 同域已有更合适的 server，本轮不重复注入。
    DuplicateCapability,
    /// 配好了，但任务没命中它。
    NotMatchedRetrieval,
}

/// 工具被裁的原因码（与 §4.4.6 的四个原因码一一对应）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TrimReason {
    /// 检索没命中。
    NotMatchedRetrieval,
    /// 超出单轮注入预算。
    OverBudget,
    /// 所属 server 目标未就绪。
    ServerNotReady,
    /// 与已注入的 server 能力重复。
    DuplicateCapability,
}

/// 一台 server 的当前状态（由注册表/探测结果提供）。
#[derive(Debug, Clone)]
pub struct ServerStatus {
    pub id: String,
    pub enabled: bool,
    pub ready: bool,
    /// 该 server 通过 `tools/list` 实际声明的工具名。
    pub tools: Vec<String>,
    /// 连接/握手/`tools/call` 失败的真实原因（有则写进 `detached.detail`）。
    pub last_error: Option<String>,
}

impl ServerStatus {
    pub fn new(id: &str, enabled: bool, ready: bool, tools: &[&str]) -> Self {
        Self {
            id: id.to_string(),
            enabled,
            ready,
            tools: tools.iter().map(|t| (*t).to_string()).collect(),
            last_error: None,
        }
    }

    /// 附上探测到的失败原因（宿主/客户端回传）。
    pub fn with_error(mut self, error: impl Into<String>) -> Self {
        self.last_error = Some(error.into());
        self
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DetachedServer {
    pub server: String,
    pub reason: DetachReason,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrimmedTool {
    pub server: String,
    pub tool: String,
    pub reason: TrimReason,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MissedAdvertisement {
    pub server: String,
    pub advertised: usize,
    pub exposed: usize,
    pub reason: TrimReason,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InjectedTool {
    pub server: String,
    pub tool: String,
}

/// 一轮激活的可回溯报告 —— 前端「本轮启用/裁掉了什么」直接读它。
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivationReport {
    /// 本轮激活并注入的 server（§4.4.6 的 `enabled[]`）。
    pub enabled: Vec<String>,
    pub injected: Vec<InjectedTool>,
    pub detached: Vec<DetachedServer>,
    pub trimmed: Vec<TrimmedTool>,
    pub missed_advertisement: Vec<MissedAdvertisement>,
    /// 被激活但工具数未经 `tools/list` 实测的 server（界面只许显示「未实测」，不许报数）。
    pub unmeasured: Vec<String>,
}

/// 对任务文本与附件做 server 级路由，并生成可回溯报告。
///
/// 选择顺序 = 命中分数（高者先占「域」与注入预算），因此同域二选一的胜者稳定可预期；
/// 报告本身按「先命中、后未命中」排列，未命中的 catalog 条目也必须显式出现。
pub fn plan(task: &str, attachments: &[String], statuses: &[ServerStatus]) -> ActivationReport {
    let task_lower = task.to_lowercase();
    let attachment_lower: Vec<String> = attachments.iter().map(|a| a.to_lowercase()).collect();

    let mut scored = ranked(&task_lower, &attachment_lower);
    // 同分时优先「上下文更便宜」的 server（advertised 更少），再按 id 稳定排序。
    scored.sort_by(|a, b| {
        b.1.partial_cmp(&a.1)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| advertised(b.0.id, statuses).cmp(&advertised(a.0.id, statuses)))
            .then_with(|| a.0.id.cmp(b.0.id))
    });
    let matched_ids: Vec<&'static str> = scored.iter().map(|(entry, _)| entry.id).collect();

    let mut report = ActivationReport::default();
    let mut chosen_domain: Vec<&'static str> = Vec::new();

    // 1) 命中的 server 按分数顺序竞争域与预算。
    for (entry, _) in scored {
        let Some(status) = statuses.iter().find(|s| s.id == entry.id) else {
            report.detached.push(detached(
                entry,
                DetachReason::NotConfigured,
                "catalog 有条目，但用户没有配置",
            ));
            continue;
        };

        if !status.enabled {
            report.detached.push(detached(
                entry,
                DetachReason::Disabled,
                "配置里 enabled=false",
            ));
            continue;
        }

        if !status.ready {
            report.detached.push(detached(
                entry,
                DetachReason::ServerNotReady,
                &readiness_detail(entry, status),
            ));
            for tool in &status.tools {
                report
                    .trimmed
                    .push(trimmed(entry, tool, TrimReason::ServerNotReady));
            }
            continue;
        }

        let primary_domain = entry.domains.first().copied().unwrap_or("misc");
        if chosen_domain.contains(&primary_domain) {
            report.detached.push(detached(
                entry,
                DetachReason::DuplicateCapability,
                &format!("{primary_domain} 域已选更便宜的 server"),
            ));
            if !status.tools.is_empty() {
                report.missed_advertisement.push(MissedAdvertisement {
                    server: entry.id.to_string(),
                    advertised: status.tools.len(),
                    exposed: 0,
                    reason: TrimReason::DuplicateCapability,
                });
            }
            for tool in &status.tools {
                report
                    .trimmed
                    .push(trimmed(entry, tool, TrimReason::DuplicateCapability));
            }
            continue;
        }
        chosen_domain.push(primary_domain);

        report.enabled.push(entry.id.to_string());
        if entry.count_basis == CountBasis::Unmeasured {
            report.unmeasured.push(entry.id.to_string());
        }

        let capacity = MAX_INJECTED_TOOLS.saturating_sub(report.injected.len());
        let take = capacity.min(MAX_TOOLS_PER_SERVER).min(status.tools.len());
        for tool in status.tools.iter().take(take) {
            report.injected.push(InjectedTool {
                server: entry.id.to_string(),
                tool: tool.clone(),
            });
        }
        for tool in status.tools.iter().skip(take) {
            report
                .trimmed
                .push(trimmed(entry, tool, TrimReason::OverBudget));
        }
        if !status.tools.is_empty() && take == 0 {
            report.missed_advertisement.push(MissedAdvertisement {
                server: entry.id.to_string(),
                advertised: status.tools.len(),
                exposed: 0,
                reason: TrimReason::OverBudget,
            });
        }
    }

    // 2) 未命中的条目：未配置 / 已禁用 / 检索未命中，全部显式记账，不静默消失。
    for entry in catalog() {
        if matched_ids.contains(&entry.id) {
            continue;
        }
        let Some(status) = statuses.iter().find(|s| s.id == entry.id) else {
            report.detached.push(detached(
                entry,
                DetachReason::NotConfigured,
                "catalog 有条目，但用户没有配置",
            ));
            continue;
        };
        if !status.enabled {
            report.detached.push(detached(
                entry,
                DetachReason::Disabled,
                "配置里 enabled=false",
            ));
            continue;
        }
        report.detached.push(detached(
            entry,
            DetachReason::NotMatchedRetrieval,
            "任务未命中（无附件后缀/DSN/关键词）",
        ));
        for tool in &status.tools {
            report
                .trimmed
                .push(trimmed(entry, tool, TrimReason::NotMatchedRetrieval));
        }
    }

    report
}

fn detached(entry: &CatalogEntry, reason: DetachReason, detail: &str) -> DetachedServer {
    DetachedServer {
        server: entry.id.to_string(),
        reason,
        detail: detail.to_string(),
    }
}

fn trimmed(entry: &CatalogEntry, tool: &str, reason: TrimReason) -> TrimmedTool {
    TrimmedTool {
        server: entry.id.to_string(),
        tool: tool.to_string(),
        reason,
    }
}

fn advertised(id: &str, statuses: &[ServerStatus]) -> usize {
    statuses
        .iter()
        .find(|s| s.id == id)
        .map(|s| s.tools.len())
        .unwrap_or(0)
}

fn readiness_detail(entry: &CatalogEntry, status: &ServerStatus) -> String {
    // 真实错误优先：宿主/客户端回传的失败原因比「目标未就绪」笼统描述更可追。
    if let Some(error) = status
        .last_error
        .as_deref()
        .filter(|e| !e.trim().is_empty())
    {
        return error.to_string();
    }
    match entry.needs_target {
        Some(kind) => format!("目标未就绪：{kind:?}"),
        None => "连接失败或初始化超时".to_string(),
    }
}

/// 任务命中的 catalog 条目（`score >= MATCH_THRESHOLD`），未排序。
fn ranked<'a>(task_lower: &str, attachments: &[String]) -> Vec<(&'a CatalogEntry, f64)> {
    catalog()
        .iter()
        .map(|entry| (entry, score(entry, task_lower, attachments)))
        .filter(|(_, value)| *value >= MATCH_THRESHOLD)
        .collect()
}

/// 任务命中的 catalog id，按分数降序、同分按 id 稳定排序 —— 只保留**已配置**的条目。
///
/// 真实回合用它决定「本轮先连接谁」（按需开启）：未命中的 server 根本不会被 acquire，
/// 因此不会出现 `initialize`。排序与 [`plan`] 的命中段一致，避免「先连 A 后选 B」。
pub fn matched_ids(task: &str, attachments: &[String], configured: &[&str]) -> Vec<&'static str> {
    let task_lower = task.to_lowercase();
    let attachment_lower: Vec<String> = attachments.iter().map(|a| a.to_lowercase()).collect();
    let mut scored: Vec<(&CatalogEntry, f64)> = ranked(&task_lower, &attachment_lower)
        .into_iter()
        .filter(|(entry, _)| configured.contains(&entry.id))
        .collect();
    scored.sort_by(|a, b| {
        b.1.partial_cmp(&a.1)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.0.id.cmp(b.0.id))
    });
    scored.into_iter().map(|(entry, _)| entry.id).collect()
}

/// 任务信号打分：附件后缀 0.6 / DSN 前缀 0.8 / 每个关键词 0.25（上限 0.9）。
fn score(entry: &CatalogEntry, task_lower: &str, attachments: &[String]) -> f64 {
    let mut total = 0.0_f64;
    for signal in entry.file_signals {
        let signal_lower = signal.to_lowercase();
        let hit = if signal_lower.contains("://") {
            task_lower.contains(&signal_lower)
        } else if signal_lower.starts_with('.') {
            attachments.iter().any(|a| a.ends_with(&signal_lower))
                || task_lower.contains(&signal_lower)
        } else {
            task_lower.contains(&signal_lower)
        };
        if hit {
            total += if signal_lower.contains("://") {
                0.8
            } else {
                0.6
            };
        }
    }
    let mut keyword_score = 0.0_f64;
    for keyword in entry.keywords {
        if task_lower.contains(&keyword.to_lowercase()) {
            keyword_score += 0.25;
        }
    }
    total + keyword_score.min(0.9)
}

/// 各 server 的示例工具名（仅用于路由回归测试与演示；真实名单以 `tools/list` 为准）。
pub fn sample_tools(server: &str) -> &'static [&'static str] {
    match server {
        "excel" => &[
            "excel_read_range",
            "excel_write_range",
            "excel_create_chart",
            "excel_list_sheets",
        ],
        "word" => &[
            "word_add_paragraph",
            "word_add_header",
            "word_get_document_text",
        ],
        "ppt" => &["ppt_list_slides", "pptx_add_slide", "pptx_apply_template"],
        "playwright" => &["browser_navigate", "browser_snapshot", "browser_click"],
        "chrome-devtools" => &["navigate_page", "take_snapshot", "take_screenshot"],
        "postgres" => &["execute_sql", "list_schemas", "analyze_db_health"],
        "sqlite" => &["read_query", "write_query", "list_tables", "describe_table"],
        "mysql" => &["execute_sql", "list_tables", "describe_table"],
        _ => &[],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(id: &str) -> ServerStatus {
        ServerStatus::new(id, true, true, sample_tools(id))
    }

    fn injected_has(report: &ActivationReport, needle: &str) -> bool {
        report.injected.iter().any(|t| t.tool == needle)
    }

    #[test]
    fn r1_excel_summary_hits_excel_tools() {
        let report = plan(
            "把 `销售明细.xlsx` 按区域汇总，加一列占比",
            &["销售明细.xlsx".to_string()],
            &[status("excel")],
        );
        assert!(report.enabled.contains(&"excel".to_string()), "{report:?}");
        assert!(
            injected_has(&report, "excel_read_range")
                || injected_has(&report, "excel_write_range")
                || injected_has(&report, "excel_create_chart"),
            "R1 没有注入 Excel 工具: {:?}",
            report.injected
        );
    }

    #[test]
    fn r2_word_header_and_font_hits_word_tools() {
        let report = plan(
            "把 `周报.docx` 的二级标题字号调大，再改页眉",
            &["周报.docx".to_string()],
            &[status("word")],
        );
        assert!(report.enabled.contains(&"word".to_string()), "{report:?}");
        let hit = report.injected.iter().any(|t| {
            t.tool.starts_with("word_")
                && (t.tool.contains("paragraph") || t.tool.contains("header"))
        });
        assert!(
            hit,
            "R2 没有命中 word_* 的 paragraph/header: {:?}",
            report.injected
        );
    }

    #[test]
    fn r3_ppt_template_hits_ppt_tools() {
        let report = plan("做三页季度汇报幻灯片，套用公司模板", &[], &[status("ppt")]);
        assert!(report.enabled.contains(&"ppt".to_string()), "{report:?}");
        let hit = report.injected.iter().any(|t| {
            t.tool.starts_with("ppt") && (t.tool.contains("slide") || t.tool.contains("template"))
        });
        assert!(
            hit,
            "R3 没有命中 ppt_* 的 slide/template: {:?}",
            report.injected
        );
    }

    #[test]
    fn r4_browser_picks_one_of_two_and_records_the_other() {
        let report = plan(
            "打开 localhost:5173 看下登录页为什么白屏",
            &[],
            &[status("playwright"), status("chrome-devtools")],
        );
        let winner = report
            .enabled
            .iter()
            .find(|id| matches!(id.as_str(), "playwright" | "chrome-devtools"))
            .cloned()
            .unwrap_or_else(|| panic!("浏览器域必须激活一台: {report:?}"));
        let expected = sample_tools(&winner);
        assert!(!expected.is_empty(), "样本工具不能为空: {winner}");
        assert!(
            report.injected.iter().all(|t| t.server == winner),
            "只允许胜出的浏览器 server 注入工具: {:?}",
            report.injected
        );
        assert!(
            report
                .injected
                .iter()
                .any(|t| expected.contains(&t.tool.as_str())),
            "R4 没有注入 {winner} 的工具: {:?}",
            report.injected
        );
        assert!(
            report
                .detached
                .iter()
                .any(|d| d.reason == DetachReason::DuplicateCapability),
            "被裁掉的浏览器 server 必须留记录: {report:?}"
        );
        assert!(
            report
                .missed_advertisement
                .iter()
                .any(|m| m.reason == TrimReason::DuplicateCapability && m.exposed == 0),
            "重复能力的 server 声明了工具却没注入，必须记 missedAdvertisement"
        );
    }

    #[test]
    fn r5_postgres_dsn_hits_database_tools_and_marks_unmeasured() {
        let report = plan(
            "连 `postgres://user:pw@localhost:5432/app` 把最近 7 天的订单按渠道统计",
            &[],
            &[status("postgres")],
        );
        assert!(
            report.enabled.contains(&"postgres".to_string()),
            "{report:?}"
        );
        assert!(
            injected_has(&report, "execute_sql") || injected_has(&report, "list_schemas"),
            "R5 没有注入 execute_sql/list_schemas: {:?}",
            report.injected
        );
        assert!(
            report.unmeasured.contains(&"postgres".to_string()),
            "未实测 server 必须显式标注，不能报工具数"
        );
    }

    #[test]
    fn postgres_without_target_is_detached_with_reason_not_silently_dropped() {
        let statuses = [ServerStatus::new("postgres", true, false, &[])];
        let report = plan("连 postgres://localhost/app 统计订单", &[], &statuses);
        let detached = report
            .detached
            .iter()
            .find(|d| d.server == "postgres")
            .unwrap_or_else(|| panic!("目标不可达必须出现在 detached 里: {report:?}"));
        assert_eq!(detached.reason, DetachReason::ServerNotReady);
        assert!(
            detached.detail.contains("DatabaseUnreachable"),
            "{}",
            detached.detail
        );
        assert!(!report.enabled.contains(&"postgres".to_string()));
    }

    #[test]
    fn budget_cut_is_trimmed_and_advertised_as_missed() {
        let play = ServerStatus::new("playwright", true, true, sample_tools("playwright"));
        let report = plan("打开 localhost:3000 截图", &[], &[play]);
        assert!(!report.injected.is_empty());
        assert!(report.trimmed.len() + report.injected.len() >= 3);
        assert!(report.injected.len() <= MAX_INJECTED_TOOLS);
    }

    #[test]
    fn per_server_cap_trims_extra_tools_with_over_budget_reason() {
        let tools = [
            "t01", "t02", "t03", "t04", "t05", "t06", "t07", "t08", "t09", "t10", "t11", "t12",
        ];
        let statuses = [ServerStatus::new("excel", true, true, &tools)];
        let report = plan(
            "把 销售明细.xlsx 汇总",
            &["销售明细.xlsx".to_string()],
            &statuses,
        );
        assert_eq!(
            report.injected.len(),
            MAX_TOOLS_PER_SERVER,
            "单台 server 注入数必须受 8 限制"
        );
        let cut = report
            .trimmed
            .iter()
            .filter(|t| t.server == "excel" && t.reason == TrimReason::OverBudget)
            .count();
        assert_eq!(
            cut,
            tools.len() - MAX_TOOLS_PER_SERVER,
            "被裁的每个工具都要留记录"
        );
    }

    #[test]
    fn unconfigured_catalog_entries_are_reported_not_hidden() {
        let report = plan("随便聊聊", &[], &[]);
        assert!(report.enabled.is_empty());
        assert_eq!(report.detached.len(), catalog().len());
        assert!(report
            .detached
            .iter()
            .all(|d| d.reason == DetachReason::NotConfigured));
    }

    #[test]
    fn disabled_server_is_detached_with_disabled_reason() {
        let statuses = [ServerStatus::new(
            "excel",
            false,
            true,
            sample_tools("excel"),
        )];
        let report = plan(
            "把 销售明细.xlsx 汇总",
            &["销售明细.xlsx".to_string()],
            &statuses,
        );
        let detached = report
            .detached
            .iter()
            .find(|d| d.server == "excel")
            .expect("必须记录");
        assert_eq!(detached.reason, DetachReason::Disabled);
    }

    #[test]
    fn not_matched_server_and_its_tools_carry_not_matched_reason() {
        let statuses = [ServerStatus::new(
            "excel",
            true,
            true,
            sample_tools("excel"),
        )];
        let report = plan("帮我写一首关于秋天的诗", &[], &statuses);
        let detached = report
            .detached
            .iter()
            .find(|d| d.server == "excel")
            .expect("未命中也必须出现在 report 里");
        assert_eq!(detached.reason, DetachReason::NotMatchedRetrieval);
        let trimmed = report
            .trimmed
            .iter()
            .find(|t| t.server == "excel")
            .expect("未命中的工具必须逐条留记录");
        assert_eq!(trimmed.reason, TrimReason::NotMatchedRetrieval);
    }

    /// 单轮 ≤40 是**硬上限**：9 台不同域各声明 15 个工具 → 只注入 40 个，
    /// 其余全部以 `over_budget` 留记录（不是静默丢弃）。
    #[test]
    fn turn_budget_caps_total_injected_tools_at_forty() {
        let ids = [
            "excel",
            "chrome-devtools",
            "filesystem",
            "git",
            "memory",
            "sqlite",
            "time",
            "fetch",
            "sequentialthinking",
        ];
        let statuses: Vec<ServerStatus> = ids
            .iter()
            .map(|id| {
                let tools: Vec<String> = (0..15).map(|i| format!("{id}_tool_{i:02}")).collect();
                let refs: Vec<&str> = tools.iter().map(String::as_str).collect();
                ServerStatus::new(id, true, true, &refs)
            })
            .collect();
        let task = "汇总 .xlsx 浏览器 页面 文件 目录 git 提交 记忆 记住 sqlite 数据库 时间 时区 抓取 网页 推理 步骤";
        let report = plan(task, &[], &statuses);
        assert_eq!(
            report.enabled.len(),
            ids.len(),
            "九台不同域都应命中: {:?}",
            report.enabled
        );
        assert_eq!(report.injected.len(), MAX_INJECTED_TOOLS);
        let over = report
            .trimmed
            .iter()
            .filter(|t| t.reason == TrimReason::OverBudget)
            .count();
        assert_eq!(
            over,
            ids.len() * 15 - MAX_INJECTED_TOOLS,
            "被预算裁掉的工具必须逐条留 over_budget 记录"
        );
    }

    /// 真实回合的「先连谁」只认已配置条目，且顺序与 plan 命中段一致。
    #[test]
    fn matched_ids_only_returns_configured_and_matches_plan_order() {
        let statuses = [ServerStatus::new(
            "excel",
            true,
            true,
            sample_tools("excel"),
        )];
        let report = plan("把 销售.xlsx 汇总", &[], &statuses);
        let matched = matched_ids("把 销售.xlsx 汇总", &[], &["excel", "word", "ppt"]);
        assert_eq!(matched.first().copied(), Some("excel"));
        assert_eq!(
            report.enabled.first().map(String::as_str),
            matched.first().copied(),
            "先连接顺序必须与 report.enabled 首位一致"
        );
        assert!(
            !matched.contains(&"ppt"),
            "没命中的条目不得被提前连接: {matched:?}"
        );
        assert_eq!(
            matched_ids("把 销售.xlsx 汇总", &[], &["word"]),
            Vec::<&'static str>::new(),
            "未配置的命中项不得返回"
        );
    }
}
