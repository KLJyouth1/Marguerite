//! 报告生成作业的真实执行体。
//!
//! 历史实现把 `JobKind::Report` 直接写成 `RunStatus::Success` + “报告生成占位完成”，
//! 既没有产物也没有数据源。本模块改为生成一份**真实可打开**的 Markdown 报告：
//! 数据来自各自动化的台账（运行次数、成功/警告/失败/未实现、无效记录、最近一次结果），
//! 产物落到该自动化自己的台账目录 `reports/` 下。
//!
//! 设计约束：同步、离线、确定性；读不到台账就如实返回 Failed，绝不伪造 Success。

use std::collections::HashMap;
use std::path::Path;

use anyhow::{anyhow, Result};
use chrono::Utc;

use crate::automation::ledger::{AutomationLedger, RunStatus};

/// 一次报告生成的产物与摘要。
pub struct ReportOutcome {
    /// 产物路径（用户可直接打开）
    pub path: String,
    /// 写入台账 result 字段的摘要
    pub summary: String,
    /// 统计到的台账数
    pub ledgers: usize,
    /// 统计到的运行记录数
    pub runs: usize,
}

/// 生成一份自动化运行报告。
///
/// `out_dir` 由调用方保证是该自动化可写的台账目录；报告文件名带秒级时间戳，
/// 多次运行不会互相覆盖。
pub fn generate_report(
    id: &str,
    name: &str,
    base_dir: &Path,
    out_dir: &Path,
    ledgers: &HashMap<String, AutomationLedger>,
) -> Result<ReportOutcome> {
    let now = Utc::now();
    let reports_dir = out_dir.join("reports");
    std::fs::create_dir_all(&reports_dir)
        .map_err(|e| anyhow!("创建报告目录失败 {}: {e}", reports_dir.display()))?;
    let path = reports_dir.join(format!("report-{}.md", now.format("%Y%m%d-%H%M%S-%3f")));

    let entries: Vec<(&String, &AutomationLedger)> = {
        let mut v: Vec<_> = ledgers.iter().collect();
        v.sort_by(|a, b| a.0.cmp(b.0));
        v
    };

    // 当前这次 Report 运行在生成报告时仍是 Running：它不属于历史，也不该被
    // 统计成失败。所有统计/明细一律排除未结束记录。
    let finished_runs = |l: &AutomationLedger| {
        l.runs()
            .iter()
            .filter(|r| !matches!(r.status, RunStatus::Running))
            .count()
    };
    let total_runs: usize = entries.iter().map(|(_, l)| finished_runs(l)).sum();
    let invalid_runs: usize = entries
        .iter()
        .map(|(_, l)| l.runs().iter().filter(|r| r.invalid).count())
        .sum();

    let mut body = String::new();
    body.push_str("# Marguerite 自动化运行报告\n\n");
    body.push_str(&format!("- 生成时间：{}\n", now.to_rfc3339()));
    body.push_str(&format!("- 触发自动化：`{id}`（{name}）\n"));
    body.push_str(&format!("- 工作目录：`{}`\n", base_dir.display()));
    body.push_str("- 数据源：各自动化 ledger（`memory.md` 的结构化运行记录）\n");
    body.push_str(&format!(
        "- 覆盖：{} 个自动化台账，{total_runs} 次运行，其中 {invalid_runs} 条历史占位记录已标注为无效\n\n",
        entries.len()
    ));

    body.push_str("## 台账概览\n\n");
    body.push_str("| 自动化 | 总运行 | 成功 | 警告 | 失败 | 未实现 | 无效 | 最近一次 |\n");
    body.push_str("|---|---:|---:|---:|---:|---:|---:|---|\n");
    for (lid, ledger) in &entries {
        let mut success = 0usize;
        let mut warning = 0usize;
        let mut failed = 0usize;
        let mut not_implemented = 0usize;
        let mut invalid = 0usize;
        for r in ledger.runs() {
            if r.invalid {
                invalid += 1;
            }
            match r.status {
                RunStatus::Success => success += 1,
                RunStatus::Warning => warning += 1,
                RunStatus::Failed => failed += 1,
                RunStatus::NotImplemented => not_implemented += 1,
                RunStatus::Timeout => failed += 1,
                RunStatus::Running => {}
            }
        }
        let latest = ledger
            .runs()
            .iter()
            .rev()
            .find(|r| !matches!(r.status, RunStatus::Running))
            .map(|r| {
                let result = r.result.as_deref().unwrap_or("-");
                format!(
                    "{} · {} · {}",
                    r.started_at.to_rfc3339(),
                    r.status.as_str(),
                    truncate(result, 80)
                )
            })
            .unwrap_or_else(|| "-".to_string());
        body.push_str(&format!(
            "| `{lid}` | {} | {success} | {warning} | {failed} | {not_implemented} | {invalid} | {latest} |\n",
            finished_runs(ledger)
        ));
    }

    body.push_str("\n## 运行明细\n\n");
    for (lid, ledger) in &entries {
        body.push_str(&format!("### `{lid}`\n\n"));
        if ledger.runs().is_empty() {
            body.push_str("- 暂无运行记录\n\n");
            continue;
        }
        for r in ledger
            .runs()
            .iter()
            .rev()
            .filter(|r| !matches!(r.status, RunStatus::Running))
            .take(20)
        {
            body.push_str(&format!(
                "- {} · `{}` · {}{}\n",
                r.started_at.to_rfc3339(),
                r.run_id,
                r.status.as_str(),
                if r.invalid { " · INVALID" } else { "" }
            ));
            if let Some(result) = &r.result {
                body.push_str(&format!("  - result: {}\n", truncate(result, 200)));
            }
            if let Some(code) = &r.error_code {
                body.push_str(&format!("  - error_code: `{code}`\n"));
            }
            if let Some(error) = &r.error {
                body.push_str(&format!("  - error: {}\n", truncate(error, 200)));
            }
        }
        if finished_runs(ledger) > 20 {
            body.push_str(&format!(
                "- … 其余 {} 次较早运行已省略（完整记录见 `{}`）\n",
                finished_runs(ledger) - 20,
                ledger.memory_path().display()
            ));
        }
        body.push('\n');
    }

    std::fs::write(&path, body)
        .map_err(|e| anyhow!("写入报告失败 {}: {e}", path.display()))?;

    Ok(ReportOutcome {
        path: path.display().to_string(),
        summary: format!(
            "报告已生成：{}（{} 个台账，{total_runs} 次运行，{invalid_runs} 条无效历史记录）",
            path.display(),
            entries.len()
        ),
        ledgers: entries.len(),
        runs: total_runs,
    })
}

fn truncate(text: &str, max: usize) -> String {
    let mut out: String = text.chars().take(max).collect();
    if text.chars().count() > max {
        out.push('…');
    }
    out.replace('\n', " ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "marguerite_report_{}_{}",
            tag,
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn report_is_a_real_file_with_counts_and_marks_invalid() {
        let root = temp_root("counts");
        let ledger_dir = root.join("a1");
        std::fs::create_dir_all(&ledger_dir).unwrap();
        let mut ledger = AutomationLedger::from_path(ledger_dir.join("memory.md"));
        let ok = ledger.record_start();
        ledger.record_finish(&ok.run_id, RunStatus::Success, Some("真实结果"));
        let bad = ledger.record_start();
        ledger.record_finish(&bad.run_id, RunStatus::Success, Some("报告生成占位完成"));
        ledger.mark_legacy_placeholders_invalid();
        ledger.save().unwrap();

        let mut ledgers = HashMap::new();
        ledgers.insert("a1".to_string(), ledger);

        let outcome = generate_report("a1", "a1", &root, &ledger_dir, &ledgers).unwrap();
        let text = std::fs::read_to_string(&outcome.path).unwrap();
        assert!(text.contains("# Marguerite 自动化运行报告"));
        assert!(text.contains("| `a1` | 2 |"));
        assert!(text.contains("INVALID"), "无效历史记录必须出现在报告里");
        assert!(outcome.summary.contains("报告已生成"));
        assert_eq!(outcome.ledgers, 1);
        assert_eq!(outcome.runs, 2);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn empty_ledgers_still_produce_a_report() {
        let root = temp_root("empty");
        let ledgers = HashMap::new();
        let outcome = generate_report("r1", "r1", &root, &root, &ledgers).unwrap();
        let text = std::fs::read_to_string(&outcome.path).unwrap();
        assert!(text.contains("0 次运行"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn report_lists_recent_run_details() {
        let root = temp_root("details");
        let mut ledger = AutomationLedger::from_path(root.join("memory.md"));
        let rec = ledger.record_start();
        ledger.record_finish_with_error(
            &rec.run_id,
            RunStatus::Failed,
            Some("跑失败"),
            Some("job_failed"),
            Some("真实失败原因"),
        );
        let mut ledgers = HashMap::new();
        ledgers.insert("a2".to_string(), ledger);
        let outcome = generate_report("a2", "a2", &root, &root, &ledgers).unwrap();
        let text = std::fs::read_to_string(&outcome.path).unwrap();
        assert!(text.contains("error_code: `job_failed`"));
        assert!(text.contains("真实失败原因"));
        let _ = std::fs::remove_dir_all(&root);
    }
}
