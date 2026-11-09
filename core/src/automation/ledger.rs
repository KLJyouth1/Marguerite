//! 自动化记忆（ledger）
//!
//! 每个自动化拥有独立的 memory.md 风格记忆文件：
//! 路径 `~/.marguerite/automations/<id>/memory.md`
//!
//! 文件包含可读的运行摘要，以及一段 `json` 代码块保存结构化的运行记录，
//! 以保证 load/save 往返无损。

use std::path::PathBuf;

use anyhow::Result;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// 单次运行状态
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RunStatus {
    /// 运行中
    Running,
    /// 成功（审计通过 / 无异常）
    Success,
    /// 警告（审计发现问题但不致命；用于真实反映质量门禁而非假成功）
    Warning,
    /// 失败
    Failed,
    /// 超时
    Timeout,
    /// 未实现（诚实返回，绝不冒充 Success）
    NotImplemented,
}

impl RunStatus {
    /// 状态的人类可读名称
    pub fn as_str(&self) -> &'static str {
        match self {
            RunStatus::Running => "RUNNING",
            RunStatus::Success => "DONE",
            RunStatus::Warning => "WARN",
            RunStatus::Failed => "FAILED",
            RunStatus::Timeout => "TIMEOUT",
            RunStatus::NotImplemented => "NOT_IMPLEMENTED",
        }
    }
}

/// 单次运行记录
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunRecord {
    /// 运行 ID
    pub run_id: String,
    /// 开始时间
    pub started_at: DateTime<Utc>,
    /// 结束时间（未结束为 None）
    pub finished_at: Option<DateTime<Utc>>,
    /// 状态
    pub status: RunStatus,
    /// 结果摘要
    pub result: Option<String>,
    /// 错误信息
    pub error: Option<String>,
    /// 机器可读错误码（如 `not_implemented`；无错误时为 None）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_code: Option<String>,
    /// 是否为无效的历史占位记录（加载旧台账时自动识别并标注）
    #[serde(default)]
    pub invalid: bool,
    /// 无效原因（`invalid == true` 时必填）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invalid_reason: Option<String>,
    /// 跨维度议题 / 发现
    pub notes: Vec<String>,
}

/// 自动化记忆台账
#[derive(Debug)]
pub struct AutomationLedger {
    memory_path: PathBuf,
    runs: Vec<RunRecord>,
}

impl AutomationLedger {
    /// 为指定自动化创建台账（确保目录存在）
    pub fn new(id: &str) -> Result<Self> {
        let home = dirs::home_dir().ok_or_else(|| anyhow::anyhow!("无法定位用户主目录"))?;
        let dir = home.join(".marguerite").join("automations").join(id);
        std::fs::create_dir_all(&dir)
            .map_err(|e| anyhow::anyhow!("创建自动化目录失败 {}: {e}", dir.display()))?;
        let memory_path = dir.join("memory.md");
        Ok(Self {
            memory_path,
            runs: Vec::new(),
        })
    }

    /// 从已有路径加载（用于测试注入临时路径）
    pub fn from_path(path: PathBuf) -> Self {
        Self {
            memory_path: path,
            runs: Vec::new(),
        }
    }

    /// 记忆文件路径
    pub fn memory_path(&self) -> &PathBuf {
        &self.memory_path
    }

    /// 运行记录列表
    pub fn runs(&self) -> &[RunRecord] {
        &self.runs
    }

    /// 按 run_id 取单条记录
    pub fn get(&self, run_id: &str) -> Option<&RunRecord> {
        self.runs.iter().find(|r| r.run_id == run_id)
    }

    /// 记录一次运行开始，返回 Running 态记录
    pub fn record_start(&mut self) -> RunRecord {
        let rec = RunRecord {
            run_id: uuid::Uuid::new_v4().to_string(),
            started_at: Utc::now(),
            finished_at: None,
            status: RunStatus::Running,
            result: None,
            error: None,
            error_code: None,
            invalid: false,
            invalid_reason: None,
            notes: Vec::new(),
        };
        self.runs.push(rec.clone());
        rec
    }

    /// 结束一次运行（设置状态与结果）
    pub fn record_finish(&mut self, run_id: &str, status: RunStatus, result: Option<&str>) {
        self.record_finish_with_error(run_id, status, result, None, None);
    }

    /// 结束一次运行，并记录机器可读错误码与人类可读原因。
    ///
    /// `not_implemented`、真实执行失败等都必须走这里，确保台账里既有状态也有原因。
    pub fn record_finish_with_error(
        &mut self,
        run_id: &str,
        status: RunStatus,
        result: Option<&str>,
        error_code: Option<&str>,
        error: Option<&str>,
    ) {
        if let Some(r) = self.runs.iter_mut().find(|r| r.run_id == run_id) {
            r.finished_at = Some(Utc::now());
            r.status = status;
            if let Some(res) = result {
                r.result = Some(res.to_string());
            }
            r.error_code = error_code.map(str::to_string);
            if let Some(err) = error {
                r.error = Some(err.to_string());
            }
        }
    }

    /// 追加一条备注
    pub fn append_note(&mut self, run_id: &str, note: &str) {
        if let Some(r) = self.runs.iter_mut().find(|r| r.run_id == run_id) {
            r.notes.push(note.to_string());
        }
    }

    /// 从磁盘加载历史记录（文件不存在视为空）
    pub fn load(&mut self) -> Result<()> {
        if !self.memory_path.exists() {
            self.runs.clear();
            return Ok(());
        }
        let text = std::fs::read_to_string(&self.memory_path)
            .map_err(|e| anyhow::anyhow!("读取记忆文件失败 {}: {e}", self.memory_path.display()))?;
        // 解析失败必须冒泡，不能当成空历史：下面的 mark_legacy_placeholders_invalid
        // 一旦返回 true 就会 save()，用空表覆盖掉原本损坏但仍有内容的 memory.md，
        // 造成不可逆的数据丢失。调用方（automation/mod.rs）会 warn 并保留原文件。
        match parse_runs_from_md(&text)? {
            Some(runs) => self.runs = runs,
            // 没有结构化块（手写/旧格式）：合法空历史，不清空也不覆盖。
            None => self.runs.clear(),
        }
        // 历史「占位完成」记录必须被识别为无效：它们从未执行真实工作，却曾以
        // Success 留在用户可见的 memory.md 里。加载时就地改写为 FAILED + 原因，
        // 并回写磁盘，避免下一次打开时又看到一条假成功。
        if self.mark_legacy_placeholders_invalid() {
            if let Err(e) = self.save() {
                // 标注已在内存生效；回写失败至少留日志，下一次 save 会再尝试。
                tracing::warn!(path = %self.memory_path.display(), error = %e, "历史占位记录已标注为无效，但回写台账失败");
            }
        }
        Ok(())
    }

    /// 识别并标注历史占位记录；返回是否有记录被改写。
    pub fn mark_legacy_placeholders_invalid(&mut self) -> bool {
        let mut changed = false;
        for r in &mut self.runs {
            if r.invalid || !r.result.as_deref().is_some_and(is_placeholder_result) {
                continue;
            }
            r.invalid = true;
            r.status = RunStatus::Failed;
            r.error_code = Some("not_implemented".to_string());
            r.invalid_reason =
                Some("历史占位记录：结果字符串命中占位标记，未执行真实工作".to_string());
            r.error = Some(
                "not_implemented: 历史占位记录未执行真实工作，已标注为无效；请重新运行该自动化"
                    .to_string(),
            );
            r.notes.push(
                "已标注为无效（本次加载时自动识别；此前记录的 Success 不可采信）".to_string(),
            );
            changed = true;
        }
        changed
    }

    /// 持久化到磁盘
    pub fn save(&self) -> Result<()> {
        let json = serde_json::to_string_pretty(&self.runs)
            .map_err(|e| anyhow::anyhow!("序列化运行记录失败: {e}"))?;
        let mut content = String::new();
        content.push_str("# automations memory\n\n");
        content.push_str("## 运行机制\n");
        content.push_str(&format!("- runs: {}\n", self.runs.len()));
        content.push_str(&format!(
            "- last: {}\n",
            self.runs
                .last()
                .map(|r| r.started_at.to_rfc3339())
                .unwrap_or_else(|| "-".to_string())
        ));
        content.push_str("\n## 轮次记录\n\n");
        let invalid_count = self.runs.iter().filter(|r| r.invalid).count();
        if invalid_count > 0 {
            content.push_str(&format!(
                "> 无效记录: {invalid_count} 条（历史占位记录，未执行真实工作，不可采信）\n\n"
            ));
        }
        for r in &self.runs {
            let status_label = if r.invalid {
                format!("{} · INVALID", r.status.as_str())
            } else {
                r.status.as_str().to_string()
            };
            content.push_str(&format!(
                "### Run {} ({}) — {}\n",
                &r.run_id[..8.min(r.run_id.len())],
                r.started_at.to_rfc3339(),
                status_label
            ));
            content.push_str(&format!(
                "- result: {}\n",
                r.result.as_deref().unwrap_or("-")
            ));
            if let Some(code) = &r.error_code {
                content.push_str(&format!("- error_code: {code}\n"));
            }
            if let Some(e) = &r.error {
                content.push_str(&format!("- error: {e}\n"));
            }
            if let Some(reason) = &r.invalid_reason {
                content.push_str(&format!("- invalid_reason: {reason}\n"));
            }
            if !r.notes.is_empty() {
                content.push_str("- notes:\n");
                for n in &r.notes {
                    content.push_str(&format!("  - {n}\n"));
                }
            }
            content.push('\n');
        }
        content.push_str("```json\n");
        content.push_str(&json);
        content.push_str("\n```\n");

        if let Some(parent) = self.memory_path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| anyhow::anyhow!("创建目录失败 {}: {e}", parent.display()))?;
        }
        std::fs::write(&self.memory_path, content)
            .map_err(|e| anyhow::anyhow!("写入记忆文件失败 {}: {e}", self.memory_path.display()))?;
        Ok(())
    }
}

/// 历史占位结果标记。命中即证明该次运行没有执行真实工作。
const LEGACY_PLACEHOLDER_MARKERS: &[&str] = &[
    "占位完成",
    "占位执行",
    "审计维度占位执行完成",
    "placeholder complete",
    "placeholder executed",
];

/// 结果字符串是否来自历史占位实现。
fn is_placeholder_result(result: &str) -> bool {
    LEGACY_PLACEHOLDER_MARKERS
        .iter()
        .any(|m| result.contains(m))
}

/// 从 memory.md 中提取结构化运行记录（解析 ```json 代码块）。
///
/// 三态而不是二态，是为了区分「本来就没有块」与「有块但坏了」：
/// - `Ok(None)`：没有结构化块（手写文件或旧格式），合法空历史；
/// - `Ok(Some(runs))`：解析成功；
/// - `Err`：块存在却未闭合/JSON 损坏 —— 调用方不得当空历史，否则下一次
///   `save()` 会用空表覆盖原文件，把还能人工抢救的历史永久抹掉。
fn parse_runs_from_md(text: &str) -> Result<Option<Vec<RunRecord>>> {
    let Some(found) = text.find("```json") else {
        return Ok(None);
    };
    let start = found + "```json".len();
    let rest = &text[start..];
    let Some(end) = rest.find("```") else {
        return Err(anyhow::anyhow!(
            "结构化运行记录块未闭合：找到 ```json 起始但缺少结束围栏"
        ));
    };
    let json = rest[..end].trim();
    let runs = serde_json::from_str(json)
        .map_err(|e| anyhow::anyhow!("结构化运行记录解析失败（原文件已保留，未覆盖）: {e}"))?;
    Ok(Some(runs))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_ledger(name: &str) -> AutomationLedger {
        let dir =
            std::env::temp_dir().join(format!("marguerite_auto_{}_{}", name, std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        AutomationLedger::from_path(dir.join("memory.md"))
    }

    #[test]
    fn new_creates_dir_and_path() {
        let home = dirs::home_dir().unwrap();
        let _ = std::fs::remove_dir_all(home.join(".marguerite/automations/__probe__"));
        let ledger = AutomationLedger::new("__probe__").unwrap();
        assert!(
            ledger.memory_path().exists()
                || ledger
                    .memory_path()
                    .parent()
                    .map(|p| p.exists())
                    .unwrap_or(false)
        );
        let _ = std::fs::remove_dir_all(home.join(".marguerite/automations/__probe__"));
    }

    /// 损坏的结构化块必须报错，且**不得覆盖原文件**（否则历史被静默抹掉）。
    #[test]
    fn corrupt_json_block_fails_load_without_overwriting_history() {
        let mut ledger = temp_ledger("corrupt_json");
        let path = ledger.memory_path().clone();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        // 块存在但 JSON 被截断：这正是"读到坏文件"的现场。
        let corrupt = "# automations memory\n\n```json\n[{\"run_id\": \"r1\", \"status\": \n```\n";
        std::fs::write(&path, corrupt).unwrap();

        let err = ledger
            .load()
            .expect_err("损坏的 json 块必须返回 Err，不能当空历史");
        assert!(
            format!("{err}").contains("解析失败"),
            "错误须点明解析失败: {err}"
        );

        // 关键：原文件必须一字未动，留给人工抢救。
        let after = std::fs::read_to_string(&path).unwrap();
        assert_eq!(after, corrupt, "load 失败时不得回写覆盖原文件");

        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    /// 没有结构化块（手写/旧格式）是合法空历史：load 成功且不覆盖文件。
    #[test]
    fn missing_json_block_is_legal_empty_history() {
        let mut ledger = temp_ledger("no_json_block");
        let path = ledger.memory_path().clone();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let handwritten = "# automations memory\n\n## 运行机制\n\n- 手工记录\n";
        std::fs::write(&path, handwritten).unwrap();

        ledger.load().expect("没有 json 块不算损坏");
        assert!(ledger.runs().is_empty());
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            handwritten,
            "合法空历史同样不应被改写"
        );

        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn start_finish_note_and_roundtrip() {
        let mut ledger = temp_ledger("roundtrip");
        let rec = ledger.record_start();
        let rid = rec.run_id.clone();
        assert_eq!(rec.status, RunStatus::Running);
        ledger.record_finish(&rid, RunStatus::Success, Some("2 高危修复"));
        ledger.append_note(&rid, "跨维度议题：clippy 警告上升");
        ledger.save().unwrap();
        assert!(ledger.memory_path().exists());

        // 重新加载（直接挂载已保存文件；勿再调用 temp_ledger，否则会 remove_dir_all 清掉刚写的 memory.md）
        let mut loaded = AutomationLedger::from_path(ledger.memory_path().clone());
        loaded.load().unwrap();
        assert_eq!(loaded.runs().len(), 1);
        let r = loaded.get(&rid).unwrap();
        assert_eq!(r.status, RunStatus::Success);
        assert_eq!(r.result.as_deref(), Some("2 高危修复"));
        assert_eq!(r.notes.len(), 1);
        assert_eq!(r.notes[0], "跨维度议题：clippy 警告上升");

        let _ = std::fs::remove_dir_all(ledger.memory_path().parent().unwrap());
    }

    #[test]
    fn load_missing_file_is_empty() {
        let mut ledger = temp_ledger("missing");
        ledger.load().unwrap();
        assert!(ledger.runs().is_empty());
        let _ = std::fs::remove_dir_all(ledger.memory_path().parent().unwrap());
    }

    /// 历史「占位完成」记录：加载时必须被识别、改成 FAILED、带 not_implemented 原因，
    /// 并回写磁盘（用户可见的 memory.md 里不能再以 Success 出现）。
    #[test]
    fn legacy_placeholder_records_are_marked_invalid_on_load() {
        let mut ledger = temp_ledger("legacy_placeholder");
        let rec = ledger.record_start();
        let rid = rec.run_id.clone();
        ledger.record_finish(&rid, RunStatus::Success, Some("报告生成占位完成"));
        ledger.save().unwrap();

        let mut loaded = AutomationLedger::from_path(ledger.memory_path().clone());
        loaded.load().unwrap();
        let r = loaded.get(&rid).unwrap();
        assert!(r.invalid, "历史占位记录必须标记为无效");
        assert_eq!(r.status, RunStatus::Failed, "无效记录不得保持 Success");
        assert_eq!(r.error_code.as_deref(), Some("not_implemented"));
        assert!(r.error.as_deref().unwrap_or("").contains("not_implemented"));
        assert!(r.invalid_reason.is_some());

        // 回写生效：磁盘文本里出现 INVALID 与 error_code，而不是假 Success。
        let text = std::fs::read_to_string(ledger.memory_path()).unwrap();
        assert!(text.contains("INVALID"), "memory.md 应显式标注无效");
        assert!(text.contains("error_code: not_implemented"));

        let _ = std::fs::remove_dir_all(ledger.memory_path().parent().unwrap());
    }

    /// 真实结果即使包含“占位”二字（如零占位门禁的审计报告）也不得被误判：
    /// 只有命中历史占位短语（“占位完成/占位执行”）才算无效。
    #[test]
    fn real_result_is_not_marked_invalid() {
        let mut ledger = temp_ledger("real_result");
        let rec = ledger.record_start();
        let rid = rec.run_id.clone();
        ledger.record_finish(
            &rid,
            RunStatus::Success,
            Some("零占位门禁通过：扫描 554 个 .rs 文件，未发现代码级占位符"),
        );
        assert!(!ledger.mark_legacy_placeholders_invalid());
        assert!(!ledger.get(&rid).unwrap().invalid);
        let _ = std::fs::remove_dir_all(ledger.memory_path().parent().unwrap());
    }
}
