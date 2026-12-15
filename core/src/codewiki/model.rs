//! Code Wiki 数据模型：页面 / 证据 / 统计 / 清单。
//!
//! 落盘 schema 带版本号（[`SCHEMA_VERSION`]），JSON 字段统一 camelCase —— 与网关
//! 其余 RPC 的返回习惯一致；前端不认识的新字段可安全忽略。
//!
//! 设计铁律（对齐仓库 code-wiki 口径）：
//! - 每条结论必须有 [`Evidence`]（`文件:行号`）可回查，没有证据就不写；
//! - 业务/商业/路线图类内容只能是 [`PageStatus::NeedsHuman`]，生成器只出骨架；
//! - 生成器不执行构建/测试，产物里必须显式写明「未验证」。

use std::fmt;

use serde::{Deserialize, Serialize};

/// 落盘 schema 版本：新增字段 +1；删除/改义 +1 并在页面 README 记录迁移说明。
pub const SCHEMA_VERSION: u32 = 1;

/// 页面状态。只有两种，不存在「部分生成」这种含糊态。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PageStatus {
    /// 全部内容来自静态扫描，证据可回查。
    #[default]
    Generated,
    /// 需要人填写（业务 / 商业 / 路线图），生成器只出空骨架。
    NeedsHuman,
}

impl PageStatus {
    /// 中文标签（产物与 RPC 共用同一套措辞，避免两处口径漂移）。
    pub fn label(self) -> &'static str {
        match self {
            PageStatus::Generated => "已生成",
            PageStatus::NeedsHuman => "待人工填写",
        }
    }
}

/// 一条可回查的证据：相对项目根的路径 +（可选）行号。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Evidence {
    /// 相对项目根的路径（一律 `/` 分隔，跨端可读）。
    pub path: String,
    /// 1 起始的行号；文件级证据为 `None`。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<usize>,
    /// 这条证据说明了什么（一句话，禁止空话）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

impl Evidence {
    /// 文件级证据。
    pub fn file(path: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            line: None,
            note: None,
        }
    }

    /// 行级证据（`行号` 为 1 起始）。
    pub fn at(path: impl Into<String>, line: usize) -> Self {
        Self {
            path: path.into(),
            line: Some(line),
            note: None,
        }
    }

    /// 附一句说明（链式调用）。
    pub fn with_note(mut self, note: impl Into<String>) -> Self {
        self.note = Some(note.into());
        self
    }

    /// 渲染成 `path:line` 形式（文件级只有 `path`）。
    pub fn label(&self) -> String {
        match self.line {
            Some(line) => format!("{}:{}", self.path, line),
            None => self.path.clone(),
        }
    }
}

/// 页面内的一节：标题 + 正文（Markdown 片段）+ 证据。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WikiSection {
    pub title: String,
    /// 不含标题的 Markdown 正文。
    pub body: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub evidence: Vec<Evidence>,
}

/// 页面元信息（落到 `manifest.json`；正文单独落 `pages/<slug>.md`）。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WikiPageMeta {
    /// 文件名（不含 `.md`），只允许 `[A-Za-z0-9._-]`。
    pub slug: String,
    pub title: String,
    pub status: PageStatus,
    pub summary: String,
    /// 正文字节数（UTF-8）。
    pub bytes: usize,
    pub sections: usize,
    /// 该页引用了几条证据。
    pub evidence: usize,
}

/// 语言分布的一行。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LangStat {
    pub name: String,
    pub files: usize,
    pub bytes: u64,
    pub lines: usize,
}

/// 生成统计（口径 = 本次扫描时点，不是 git tracked 数）。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WikiStats {
    pub files_scanned: usize,
    pub bytes_scanned: u64,
    pub lines_scanned: usize,
    pub dirs_scanned: usize,
    pub symbols: usize,
    pub gateway_methods: usize,
    pub dependencies: usize,
    pub scripts: usize,
    pub pages: usize,
    /// 是否触达文件数上限（true 时页面会显式声明结果不完整）。
    pub truncated: bool,
}

/// 一次生成的完整清单（`manifest.json` 的根对象）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodeWiki {
    pub schema_version: u32,
    /// 规范化后的绝对路径（生成时点）。
    pub project_root: String,
    pub project_name: String,
    /// RFC3339（UTC）。
    pub generated_at: String,
    /// `.git/HEAD` 解析结果；读取不到就是 `None`，绝不编造。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub git_head: Option<String>,
    pub pages: Vec<WikiPageMeta>,
    pub stats: WikiStats,
    pub warnings: Vec<String>,
    /// 生成器是否执行过构建/测试/门禁 —— 恒为 false。
    pub verified: bool,
    /// 与 `verified` 配套的人话说明。
    pub verification_note: String,
}

/// Code Wiki 的统一错误：带稳定错误码，便于 RPC 层直出 `{ok:false, code, error}`。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WikiError {
    code: &'static str,
    message: String,
}

impl WikiError {
    /// 项目目录不可用（不存在 / 不是目录 / 无法规范化）。
    pub fn invalid_project(message: impl Into<String>) -> Self {
        Self {
            code: "INVALID_PROJECT",
            message: message.into(),
        }
    }

    /// 磁盘读写失败。
    pub fn io(message: impl Into<String>) -> Self {
        Self {
            code: "IO_ERROR",
            message: message.into(),
        }
    }

    /// 找不到已生成的 wiki / 页面。
    pub fn not_found(message: impl Into<String>) -> Self {
        Self {
            code: "NOT_FOUND",
            message: message.into(),
        }
    }

    /// 参数非法（含页面 slug 越界）。
    pub fn invalid_params(message: impl Into<String>) -> Self {
        Self {
            code: "INVALID_PARAMS",
            message: message.into(),
        }
    }

    /// 稳定错误码。
    pub fn code(&self) -> &'static str {
        self.code
    }

    /// 可直接展示给用户的错误说明。
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for WikiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for WikiError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_status_serializes_as_snake_case_and_has_label() {
        let json = serde_json::to_string(&PageStatus::NeedsHuman).unwrap();
        assert_eq!(json, "\"needs_human\"");
        assert_eq!(PageStatus::NeedsHuman.label(), "待人工填写");
        assert_eq!(PageStatus::Generated.label(), "已生成");
        let back: PageStatus = serde_json::from_str("\"generated\"").unwrap();
        assert_eq!(back, PageStatus::Generated);
    }

    #[test]
    fn evidence_label_keeps_line_only_when_present() {
        assert_eq!(Evidence::file("Cargo.toml").label(), "Cargo.toml");
        assert_eq!(Evidence::at("src/main.rs", 7).label(), "src/main.rs:7");
    }

    #[test]
    fn code_wiki_roundtrips_through_json() {
        let wiki = CodeWiki {
            schema_version: SCHEMA_VERSION,
            project_root: "/tmp/demo".to_string(),
            project_name: "demo".to_string(),
            generated_at: "2026-01-01T00:00:00Z".to_string(),
            git_head: None,
            pages: vec![WikiPageMeta {
                slug: "README".to_string(),
                title: "Code Wiki".to_string(),
                status: PageStatus::Generated,
                summary: "导览".to_string(),
                bytes: 12,
                sections: 2,
                evidence: 1,
            }],
            stats: WikiStats::default(),
            warnings: vec!["示例警告".to_string()],
            verified: false,
            verification_note: "未执行任何构建/测试".to_string(),
        };
        let text = serde_json::to_string(&wiki).unwrap();
        assert!(text.contains("\"schemaVersion\":1"), "camelCase 字段: {text}");
        assert!(!text.contains("\"needs_human\""), "默认状态是 generated");
        let back: CodeWiki = serde_json::from_str(&text).unwrap();
        assert_eq!(back.pages.len(), 1);
        assert_eq!(back.project_name, "demo");
        assert!(!back.verified);
    }

    #[test]
    fn error_carries_stable_code() {
        let e = WikiError::invalid_project("目录不存在");
        assert_eq!(e.code(), "INVALID_PROJECT");
        assert_eq!(e.to_string(), "INVALID_PROJECT: 目录不存在");
    }
}
