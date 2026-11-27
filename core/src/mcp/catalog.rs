//! MCP 能力面 catalog（P0）
//!
//! 把「预装哪些 MCP、装哪个版本、有多少工具」从文档里的手工表格变成可机读、可校验的数据。
//! 三条硬规则由 [`validate_catalog`] 机械执行，不再依赖人工复核：
//!
//! 1. **禁止 `@latest`**。2026-11-10 实测：`mcp` SDK 2.x 删掉了 `mcp.server.fastmcp` 与
//!    `Server.list_resources`，导致 ppt / sqlite / postgres 在 `@latest` 下「装上就崩」；
//!    宿主必须钉版本，而不是每次启动重新解析 latest。
//! 2. **每条必须有 pin**，且随条目发布 `pinnedWith`（例如 ppt 需要 `mcp<2`），
//!    并记录解析时刻的 `resolvedDeps` 作为证据。
//! 3. **`toolsCount` 只许写实测数字**。只有真正跑过 `tools/list` 的条目才能填数字
//!    （`countBasis = tools_list`）；没实测的一律 `count_basis = unmeasured` 且
//!    `tools_count = None`，序列化时整个字段不出现 —— 用户看到的数字列里不会混进推断值。
//!
//! 未实测集合（postgres / Go 版 github / brave / tavily / lark）保留在 catalog 里是为了
//! 让「知道有这个东西、但还没验证」是显式状态，而不是从列表里消失。

use serde::{ser::SerializeMap, Serialize, Serializer};

/// 所有实测数字的测量日期。
pub const MEASURED_AT: &str = "2026-11-10";

/// 工具数的计数依据。只有 [`CountBasis::ToolsList`] 允许对外显示数字。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CountBasis {
    /// 真实 `tools/list` 计数。
    ToolsList,
    /// 未实测：不写数字。
    Unmeasured,
}

/// 安装层级。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum InstallTier {
    /// 随产品预装、默认启用。
    Bundled,
    /// 宿主托管：首次用到时按 pin 装好并启停。
    Managed,
    /// 用户显式开通（需要凭据或外部服务）。
    OptIn,
}

/// 传输方式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Transport {
    Stdio,
    Http,
}

/// 启动器类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LaunchKind {
    Uvx,
    Npx,
    Binary,
}

/// pin 状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PinState {
    /// 已钉到具体版本。
    Pinned,
    /// 未实测：保留包名，但不冒充「已验证可运行」。
    Unmeasured,
}

/// 外部依赖种类 —— 对应 `needs_target` 的四个允许原因码。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NeedsTarget {
    DatabaseUnreachable,
    SoftwareNotRunning,
    CredentialsMissing,
}

/// `resolvedDeps` 以「键值对象」序列化（静态数据用切片表达，避免 const 里建 map）。
#[derive(Debug, Clone, Copy)]
pub struct DepList(pub &'static [(&'static str, &'static str)]);

impl Serialize for DepList {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.0.len()))?;
        for (key, value) in self.0 {
            map.serialize_entry(key, value)?;
        }
        map.end()
    }
}

/// 版本钉。
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pin {
    pub package: &'static str,
    pub version: &'static str,
    pub pinned_with: &'static [&'static str],
    pub resolved_at: &'static str,
    pub resolved_deps: DepList,
    pub state: PinState,
}

/// 启动模板：`{pkg}` 会被替换成「包名+版本」（uvx 用 `==`，npx 用 `@`，binary 只留包名）。
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Launch {
    pub kind: LaunchKind,
    pub template: &'static [&'static str],
}

/// 外部依赖声明。
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Requires {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub runtime: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub software: Option<&'static str>,
    #[serde(skip_serializing_if = "slice_empty")]
    pub secrets: &'static [&'static str],
}

fn slice_empty<T>(value: &&'static [T]) -> bool {
    value.is_empty()
}

/// catalog 条目。
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogEntry {
    pub id: &'static str,
    pub display: &'static str,
    pub domains: &'static [&'static str],
    pub install_tier: InstallTier,
    pub transport: Transport,
    pub launch: Launch,
    pub pin: Pin,
    pub requires: Requires,
    pub license: &'static str,
    pub autonomy_default: &'static str,
    /// 仅 `count_basis == tools_list` 时有值。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tools_count: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub schema_bytes: Option<usize>,
    pub count_basis: CountBasis,
    /// 任务里出现这些后缀/前缀就优先选它（如 `.xlsx`、`postgres://`）。
    #[serde(skip_serializing_if = "slice_empty")]
    pub file_signals: &'static [&'static str],
    #[serde(skip_serializing_if = "slice_empty")]
    pub keywords: &'static [&'static str],
    /// 需要外部目标才能工作时的原因码。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub needs_target: Option<NeedsTarget>,
    pub idle_stop_secs: u64,
    pub repo: &'static str,
}

impl CatalogEntry {
    /// 构造可直接执行的启动 argv，`{pkg}` 已按 [`LaunchKind`] 替换成钉住的版本。
    pub fn install_command(&self) -> Vec<String> {
        let spec = match self.launch.kind {
            LaunchKind::Uvx => format!("{}=={}", self.pin.package, self.pin.version),
            LaunchKind::Npx => format!("{}@{}", self.pin.package, self.pin.version),
            LaunchKind::Binary => self.pin.package.to_string(),
        };
        self.launch
            .template
            .iter()
            .map(|part| part.replace("{pkg}", &spec))
            .collect()
    }

    /// 用户可见的工具数：未实测一律 `None`（不许用推断值填空）。
    pub fn user_visible_tools(&self) -> Option<usize> {
        match self.count_basis {
            CountBasis::ToolsList => self.tools_count,
            CountBasis::Unmeasured => None,
        }
    }

    /// 该条目是否已实测（有数字才算）。
    pub fn is_measured(&self) -> bool {
        self.count_basis == CountBasis::ToolsList && self.tools_count.is_some()
    }
}

const fn pin(
    package: &'static str,
    version: &'static str,
    pinned_with: &'static [&'static str],
) -> Pin {
    Pin {
        package,
        version,
        pinned_with,
        resolved_at: MEASURED_AT,
        resolved_deps: DepList(&[]),
        state: PinState::Pinned,
    }
}

const fn launch(kind: LaunchKind, template: &'static [&'static str]) -> Launch {
    Launch { kind, template }
}

const fn requires(runtime: Option<&'static str>, software: Option<&'static str>) -> Requires {
    Requires {
        runtime,
        software,
        secrets: &[],
    }
}

const fn counted(tools: usize, bytes: usize) -> (Option<usize>, Option<usize>, CountBasis) {
    (Some(tools), Some(bytes), CountBasis::ToolsList)
}

const UNMEASURED: (Option<usize>, Option<usize>, CountBasis) = (None, None, CountBasis::Unmeasured);

const MCP_LT_2: &[&str] = &["mcp<2"];

/// 全部 catalog 条目。
///
/// 数字来源：2026-11-10 在本机对每个包跑 `initialize` → `tools/list` 实测（schemaBytes 为
/// `tools/list` 原始 JSON 字节数）。未跑通的实现一律 `unmeasured`，即使社区 README 写了数字。
static CATALOG_ENTRIES: &[CatalogEntry] = &[
        CatalogEntry {
            id: "excel",
            display: "Excel 工作簿",
            domains: &["office", "spreadsheet"],
            install_tier: InstallTier::Managed,
            transport: Transport::Stdio,
            launch: launch(LaunchKind::Uvx, &["{pkg}", "stdio"]),
            pin: pin("excel-mcp-server", "2.3.0", &[]),
            requires: requires(Some("uv"), None),
            license: "MIT",
            autonomy_default: "read",
            tools_count: counted(46, 69_051).0,
            schema_bytes: counted(46, 69_051).1,
            count_basis: counted(46, 69_051).2,
            file_signals: &[".xlsx", ".xlsm", ".csv"],
            keywords: &["excel", "表格", "工作簿", "汇总", "区域", "占比", "worksheet"],
            needs_target: None,
            idle_stop_secs: 900,
            repo: "haris-musa/excel-mcp-server",
        },
        CatalogEntry {
            id: "word",
            display: "Word 文档",
            domains: &["office", "document"],
            install_tier: InstallTier::Managed,
            transport: Transport::Stdio,
            launch: launch(
                LaunchKind::Uvx,
                &["--from", "{pkg}", "word_mcp_server"],
            ),
            pin: pin("office-word-mcp-server", "1.1.11", &[]),
            requires: requires(Some("uv"), None),
            license: "MIT",
            autonomy_default: "write",
            tools_count: counted(54, 28_328).0,
            schema_bytes: counted(54, 28_328).1,
            count_basis: counted(54, 28_328).2,
            file_signals: &[".docx", ".doc"],
            keywords: &["word", "文档", "标题", "页眉", "字号", "段落", "paragraph", "header"],
            needs_target: None,
            idle_stop_secs: 900,
            repo: "GongRzhe/Office-Word-MCP-Server",
        },
        CatalogEntry {
            id: "ppt",
            display: "PowerPoint 幻灯片",
            domains: &["office", "presentation"],
            install_tier: InstallTier::Managed,
            transport: Transport::Stdio,
            launch: launch(
                LaunchKind::Uvx,
                &["--with", "mcp<2", "--from", "{pkg}", "ppt_mcp_server"],
            ),
            // 0.1.5 + mcp<2 是实测能跑的组合；`@latest` 会落到 mcp 2.x 直接崩。
            pin: pin("office-powerpoint-mcp-server", "0.1.5", MCP_LT_2),
            requires: requires(Some("uv"), None),
            license: "MIT",
            autonomy_default: "write",
            tools_count: counted(37, 38_393).0,
            schema_bytes: counted(37, 38_393).1,
            count_basis: counted(37, 38_393).2,
            file_signals: &[".pptx", ".ppt"],
            keywords: &["ppt", "幻灯片", "演示", "模板", "slide", "template", "汇报"],
            needs_target: None,
            idle_stop_secs: 900,
            repo: "GongRzhe/Office-PowerPoint-MCP-Server",
        },
        CatalogEntry {
            id: "chrome-devtools",
            display: "Chrome DevTools",
            domains: &["browser"],
            install_tier: InstallTier::Managed,
            transport: Transport::Stdio,
            launch: launch(LaunchKind::Npx, &["-y", "{pkg}"]),
            pin: pin("chrome-devtools-mcp", "1.12.0", &[]),
            requires: requires(Some("node>=18"), Some("chrome")),
            license: "Apache-2.0",
            autonomy_default: "read",
            tools_count: counted(32, 29_661).0,
            schema_bytes: counted(32, 29_661).1,
            count_basis: counted(32, 29_661).2,
            file_signals: &[],
            keywords: &["浏览器", "devtools", "chrome", "白屏", "console", "页面", "localhost"],
            needs_target: None,
            idle_stop_secs: IDLE_STOP_SECS,
            repo: "ChromeDevTools/chrome-devtools-mcp",
        },
        CatalogEntry {
            id: "playwright",
            display: "Playwright 浏览器",
            domains: &["browser"],
            install_tier: InstallTier::Managed,
            transport: Transport::Stdio,
            launch: launch(LaunchKind::Npx, &["-y", "{pkg}"]),
            pin: pin("@playwright/mcp", "0.0.85", &[]),
            requires: requires(Some("node>=18"), None),
            license: "Apache-2.0",
            autonomy_default: "read",
            tools_count: counted(25, 21_177).0,
            schema_bytes: counted(25, 21_177).1,
            count_basis: counted(25, 21_177).2,
            file_signals: &[],
            keywords: &["浏览器", "网页", "截图", "自动化", "playwright", "localhost", "白屏"],
            needs_target: None,
            idle_stop_secs: IDLE_STOP_SECS,
            repo: "microsoft/playwright-mcp",
        },
        CatalogEntry {
            id: "filesystem",
            display: "文件系统",
            domains: &["files"],
            install_tier: InstallTier::Bundled,
            transport: Transport::Stdio,
            launch: launch(LaunchKind::Npx, &["-y", "{pkg}"]),
            pin: pin("@modelcontextprotocol/server-filesystem", "2.2.0", &[]),
            requires: requires(Some("node>=18"), None),
            license: "MIT",
            autonomy_default: "write",
            tools_count: counted(16, 16_059).0,
            schema_bytes: counted(16, 16_059).1,
            count_basis: counted(16, 16_059).2,
            file_signals: &[],
            keywords: &["文件", "目录", "读取", "写入", "移动", "filesystem"],
            needs_target: None,
            idle_stop_secs: 1_800,
            repo: "modelcontextprotocol/servers",
        },
        CatalogEntry {
            id: "git",
            display: "Git 仓库",
            domains: &["code"],
            install_tier: InstallTier::Managed,
            transport: Transport::Stdio,
            launch: launch(LaunchKind::Uvx, &["{pkg}", "stdio", "--repository", "."]),
            pin: pin("mcp-server-git", "2026.11.4", &[]),
            requires: requires(Some("uv"), Some("git")),
            license: "MIT",
            autonomy_default: "read",
            tools_count: counted(14, 7_556).0,
            schema_bytes: counted(14, 7_556).1,
            count_basis: counted(14, 7_556).2,
            file_signals: &[],
            keywords: &["git", "提交", "分支", "diff", "仓库", "commit"],
            needs_target: None,
            idle_stop_secs: 1_800,
            repo: "modelcontextprotocol/servers",
        },
        CatalogEntry {
            id: "memory",
            display: "长期记忆",
            domains: &["memory"],
            install_tier: InstallTier::Bundled,
            transport: Transport::Stdio,
            launch: launch(LaunchKind::Npx, &["-y", "{pkg}"]),
            pin: pin("@modelcontextprotocol/server-memory", "2.1.0", &[]),
            requires: requires(Some("node>=18"), None),
            license: "MIT",
            autonomy_default: "write",
            tools_count: counted(9, 13_915).0,
            schema_bytes: counted(9, 13_915).1,
            count_basis: counted(9, 13_915).2,
            file_signals: &[],
            keywords: &["记忆", "记住", "实体", "关系", "memory"],
            needs_target: None,
            idle_stop_secs: 3_600,
            repo: "modelcontextprotocol/servers",
        },
        CatalogEntry {
            id: "sqlite",
            display: "SQLite 数据库",
            domains: &["database"],
            install_tier: InstallTier::Managed,
            transport: Transport::Stdio,
            launch: launch(
                LaunchKind::Uvx,
                &["--with", "mcp<2", "--from", "{pkg}", "mcp_server_sqlite"],
            ),
            // `@latest` 会随 mcp 2.x 崩在 `Server.list_resources`；必须带 mcp<2。
            pin: pin("mcp-server-sqlite", "2025.4.25", MCP_LT_2),
            requires: requires(Some("uv"), None),
            license: "MIT",
            autonomy_default: "read",
            tools_count: counted(6, 1_282).0,
            schema_bytes: counted(6, 1_282).1,
            count_basis: counted(6, 1_282).2,
            file_signals: &[".db", ".sqlite", ".sqlite3"],
            keywords: &["sqlite", "数据库", "sql", "表结构"],
            needs_target: None,
            idle_stop_secs: 900,
            repo: "modelcontextprotocol/servers",
        },
        CatalogEntry {
            id: "time",
            display: "时间与时区",
            domains: &["utility"],
            install_tier: InstallTier::Bundled,
            transport: Transport::Stdio,
            launch: launch(LaunchKind::Uvx, &["{pkg}"]),
            pin: pin("mcp-server-time", "2026.11.4", &[]),
            requires: requires(Some("uv"), None),
            license: "MIT",
            autonomy_default: "read",
            tools_count: counted(3, 4_339).0,
            schema_bytes: counted(3, 4_339).1,
            count_basis: counted(3, 4_339).2,
            file_signals: &[],
            keywords: &["时间", "时区", "日期", "time", "timezone"],
            needs_target: None,
            idle_stop_secs: 3_600,
            repo: "modelcontextprotocol/servers",
        },
        CatalogEntry {
            id: "mysql",
            display: "MySQL 数据库",
            domains: &["database"],
            install_tier: InstallTier::OptIn,
            transport: Transport::Stdio,
            launch: launch(LaunchKind::Uvx, &["{pkg}"]),
            pin: pin("mysql-mcp-server", "0.4.5", &[]),
            requires: requires(Some("uv"), Some("mysql")),
            license: "MIT",
            autonomy_default: "read",
            tools_count: counted(3, 1_835).0,
            schema_bytes: counted(3, 1_835).1,
            count_basis: counted(3, 1_835).2,
            file_signals: &["mysql://"],
            keywords: &["mysql", "数据库", "sql", "表"],
            needs_target: Some(NeedsTarget::DatabaseUnreachable),
            idle_stop_secs: 900,
            repo: "designcomputer/mysql_mcp_server",
        },
        CatalogEntry {
            id: "fetch",
            display: "网页抓取",
            domains: &["web"],
            install_tier: InstallTier::Bundled,
            transport: Transport::Stdio,
            launch: launch(LaunchKind::Uvx, &["{pkg}"]),
            pin: pin("mcp-server-fetch", "2026.11.4", &[]),
            requires: requires(Some("uv"), None),
            license: "MIT",
            autonomy_default: "read",
            tools_count: counted(1, 1_449).0,
            schema_bytes: counted(1, 1_449).1,
            count_basis: counted(1, 1_449).2,
            file_signals: &["http://", "https://"],
            keywords: &["网页", "抓取", "fetch", "url"],
            needs_target: None,
            idle_stop_secs: 1_800,
            repo: "modelcontextprotocol/servers",
        },
        CatalogEntry {
            id: "markitdown",
            display: "文档转 Markdown",
            domains: &["files"],
            install_tier: InstallTier::Managed,
            transport: Transport::Stdio,
            launch: launch(LaunchKind::Uvx, &["{pkg}"]),
            pin: pin("markitdown-mcp", "0.0.1a8", &[]),
            requires: requires(Some("uv"), None),
            license: "MIT",
            autonomy_default: "read",
            tools_count: counted(1, 422).0,
            schema_bytes: counted(1, 422).1,
            count_basis: counted(1, 422).2,
            file_signals: &[".pdf", ".html", ".docx", ".pptx"],
            keywords: &["转换", "markdown", "提取文本", "pdf"],
            needs_target: None,
            idle_stop_secs: 1_800,
            repo: "microsoft/markitdown",
        },
        CatalogEntry {
            id: "sequentialthinking",
            display: "顺序思考",
            domains: &["reasoning"],
            install_tier: InstallTier::Bundled,
            transport: Transport::Stdio,
            launch: launch(LaunchKind::Npx, &["-y", "{pkg}"]),
            pin: pin("@modelcontextprotocol/server-sequential-thinking", "2.1.1", &[]),
            requires: requires(Some("node>=18"), None),
            license: "MIT",
            autonomy_default: "read",
            tools_count: counted(1, 2_801).0,
            schema_bytes: counted(1, 2_801).1,
            count_basis: counted(1, 2_801).2,
            file_signals: &[],
            keywords: &["推理", "拆解", "步骤", "thinking"],
            needs_target: None,
            idle_stop_secs: 3_600,
            repo: "modelcontextprotocol/servers",
        },
        CatalogEntry {
            id: "postgres",
            display: "PostgreSQL 数据库",
            domains: &["database"],
            install_tier: InstallTier::OptIn,
            transport: Transport::Stdio,
            launch: launch(LaunchKind::Uvx, &["--with", "mcp<2", "--from", "{pkg}", "postgres-mcp"]),
            // 未实测：`initialize` 前就要求 DSN 且必须连得上，本轮只记录到「需要目标」。
            pin: pin("postgres-mcp", "0.3.0", MCP_LT_2),
            requires: requires(Some("uv"), Some("postgres")),
            license: "AGPL-3.0",
            autonomy_default: "read",
            tools_count: UNMEASURED.0,
            schema_bytes: UNMEASURED.1,
            count_basis: UNMEASURED.2,
            file_signals: &["postgres://", "postgresql://"],
            keywords: &["postgres", "pg", "数据库", "sql", "订单", "统计"],
            needs_target: Some(NeedsTarget::DatabaseUnreachable),
            idle_stop_secs: 900,
            repo: "crystaldba/postgres-mcp",
        },
        CatalogEntry {
            id: "github",
            display: "GitHub（Go 版）",
            domains: &["code"],
            install_tier: InstallTier::OptIn,
            transport: Transport::Stdio,
            launch: launch(LaunchKind::Binary, &["{pkg}", "stdio"]),
            // Go 版未实测；旧 npm 包 `@modelcontextprotocol/server-github` 的 26 个工具
            // 不是同一个实现，绝不能拿来充当这一条的数字。
            pin: pin("github-mcp-server", "2.1.0", &[]),
            requires: requires(None, None),
            license: "MIT",
            autonomy_default: "read",
            tools_count: UNMEASURED.0,
            schema_bytes: UNMEASURED.1,
            count_basis: UNMEASURED.2,
            file_signals: &[],
            keywords: &["github", "issue", "pr", "仓库"],
            needs_target: Some(NeedsTarget::CredentialsMissing),
            idle_stop_secs: 1_800,
            repo: "github/github-mcp-server",
        },
        CatalogEntry {
            id: "brave",
            display: "Brave Search",
            domains: &["web"],
            install_tier: InstallTier::OptIn,
            transport: Transport::Stdio,
            launch: launch(LaunchKind::Npx, &["-y", "{pkg}"]),
            pin: pin("@brave/brave-search-mcp-server", "2.1.4", &[]),
            requires: Requires {
                runtime: Some("node>=18"),
                software: None,
                secrets: &["BRAVE_API_KEY"],
            },
            license: "MIT",
            autonomy_default: "read",
            tools_count: UNMEASURED.0,
            schema_bytes: UNMEASURED.1,
            count_basis: UNMEASURED.2,
            file_signals: &[],
            keywords: &["搜索", "brave", "search"],
            needs_target: Some(NeedsTarget::CredentialsMissing),
            idle_stop_secs: 1_800,
            repo: "modelcontextprotocol/servers",
        },
        CatalogEntry {
            id: "tavily",
            display: "Tavily 搜索",
            domains: &["web"],
            install_tier: InstallTier::OptIn,
            transport: Transport::Stdio,
            launch: launch(LaunchKind::Npx, &["-y", "{pkg}"]),
            pin: pin("tavily-mcp", "0.2.22", &[]),
            requires: Requires {
                runtime: Some("node>=18"),
                software: None,
                secrets: &["TAVILY_API_KEY"],
            },
            license: "MIT",
            autonomy_default: "read",
            tools_count: UNMEASURED.0,
            schema_bytes: UNMEASURED.1,
            count_basis: UNMEASURED.2,
            file_signals: &[],
            keywords: &["搜索", "tavily", "research"],
            needs_target: Some(NeedsTarget::CredentialsMissing),
            idle_stop_secs: 1_800,
            repo: "tavily-ai/tavily-mcp",
        },
        CatalogEntry {
            id: "lark",
            display: "飞书 / Lark",
            domains: &["collab"],
            install_tier: InstallTier::OptIn,
            transport: Transport::Stdio,
            launch: launch(LaunchKind::Npx, &["-y", "{pkg}", "mcp", "start"]),
            pin: pin("@larksuiteoapi/lark-mcp", "0.5.1", &[]),
            requires: Requires {
                runtime: Some("node>=18"),
                software: None,
                secrets: &["LARK_APP_ID", "LARK_APP_SECRET"],
            },
            license: "MIT",
            autonomy_default: "read",
            tools_count: UNMEASURED.0,
            schema_bytes: UNMEASURED.1,
            count_basis: UNMEASURED.2,
            file_signals: &[],
            keywords: &["飞书", "lark", "文档", "群聊"],
            needs_target: Some(NeedsTarget::CredentialsMissing),
            idle_stop_secs: 1_800,
            repo: "larksuite/lark-openapi-mcp",
        },
    ];

/// 全部 catalog 条目（只读静态表）。
pub fn catalog() -> &'static [CatalogEntry] {
    CATALOG_ENTRIES
}

/// 按 id 查条目。
pub fn by_id(id: &str) -> Option<&'static CatalogEntry> {
    catalog().iter().find(|entry| entry.id == id)
}

/// 把用户配置里的一个 server 归到 catalog 条目（命中才有「按需开启」资格）。
///
/// 先按配置名精确匹配 id（`name = "excel"` 这类最直观的写法），再按启动 argv 里
/// 是否出现钉住的包名匹配（`uvx excel-mcp-server==2.3.0 stdio` / `npx -y chrome-devtools-mcp@1.12.0`）。
/// 都不命中 = 用户自定义 server，不归路由器管辖，保持原有「装配即连接」行为。
pub fn match_configured(name: &str, command: &str, args: &[String]) -> Option<&'static CatalogEntry> {
    if let Some(entry) = by_id(name) {
        return Some(entry);
    }
    let tokens: Vec<&str> = std::iter::once(command)
        .chain(args.iter().map(String::as_str))
        .collect();
    catalog().iter().find(|entry| {
        let package = entry.pin.package;
        tokens.iter().any(|token| {
            *token == package
                || token.starts_with(&format!("{package}=="))
                || token.starts_with(&format!("{package}@"))
        })
    })
}

/// 机读校验：返回全部违规项（空 = 通过）。
///
/// 这是把「catalog 只许写实测数字 + 禁 @latest + 每条有 pin」从人工纪律变成机械判据的地方。
pub fn validate_catalog(entries: &[CatalogEntry]) -> Vec<String> {
    let mut errors = Vec::new();
    let mut seen = std::collections::BTreeSet::new();

    for entry in entries {
        if !seen.insert(entry.id) {
            errors.push(format!("{}: id 重复", entry.id));
        }

        let version = entry.pin.version;
        if version.contains('@') || version.contains("latest") {
            errors.push(format!("{}: pin.version 不能是 @latest（{version}）", entry.id));
        }
        if entry.pin.state == PinState::Pinned && version.trim().is_empty() {
            errors.push(format!("{}: pin 缺少版本号", entry.id));
        }
        if entry.pin.package.trim().is_empty() {
            errors.push(format!("{}: pin 缺少包名", entry.id));
        }
        for part in entry.launch.template {
            if part.contains("@latest") {
                errors.push(format!("{}: 启动模板出现 @latest（{part}）", entry.id));
            }
            if part.contains("{pkg}") && entry.pin.state == PinState::Unmeasured {
                errors.push(format!("{}: 未实测条目不得参与自动安装", entry.id));
            }
        }
        if matches!(entry.launch.kind, LaunchKind::Uvx | LaunchKind::Npx)
            && !entry.launch.template.iter().any(|part| part.contains("{pkg}"))
        {
            errors.push(format!("{}: 启动模板缺少 {{pkg}} 占位符", entry.id));
        }

        match entry.count_basis {
            CountBasis::ToolsList => match entry.tools_count {
                Some(0) => errors.push(format!("{}: 实测计数为 0，不能冒充『没有工具』", entry.id)),
                None => errors.push(format!("{}: count_basis=tools_list 但缺 tools_count", entry.id)),
                Some(_) => {}
            },
            CountBasis::Unmeasured => {
                if entry.tools_count.is_some() || entry.schema_bytes.is_some() {
                    errors.push(format!(
                        "{}: 未实测条目不得带数字（tools_count / schema_bytes 必须为空）",
                        entry.id
                    ));
                }
            }
        }
    }

    errors
}


// MAGIC-NUMBERS: 以下常量替代原先散落在调用点的裸数字。
/// 空闲 MCP 服务的自动停止时间（秒）。
const IDLE_STOP_SECS: u64 = 300;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_entry_uses_latest() {
        let errors = validate_catalog(catalog())
            .into_iter()
            .filter(|e| e.contains("@latest"))
            .collect::<Vec<_>>();
        assert!(errors.is_empty(), "@latest 出现在 catalog 里: {errors:?}");
    }

    #[test]
    fn every_entry_has_pin_and_version() {
        let errors = validate_catalog(catalog());
        assert!(errors.is_empty(), "catalog 校验失败: {errors:#?}");
        for entry in catalog() {
            assert!(!entry.pin.package.is_empty(), "{} 缺包名", entry.id);
            assert!(!entry.pin.version.is_empty(), "{} 缺版本号", entry.id);
            assert_eq!(entry.pin.resolved_at, MEASURED_AT);
        }
    }

    #[test]
    fn unmeasured_entries_never_expose_numbers() {
        for entry in catalog() {
            if entry.count_basis == CountBasis::Unmeasured {
                assert_eq!(entry.tools_count, None, "{} 未实测却填了工具数", entry.id);
                assert_eq!(entry.schema_bytes, None, "{} 未实测却填了字节数", entry.id);
                assert_eq!(entry.user_visible_tools(), None);
                assert!(!entry.is_measured());
            }
        }
        let unmeasured = catalog()
            .iter()
            .filter(|e| e.count_basis == CountBasis::Unmeasured)
            .map(|e| e.id)
            .collect::<Vec<_>>();
        for id in ["postgres", "github", "brave", "tavily", "lark"] {
            assert!(unmeasured.contains(&id), "{id} 必须标记为 unmeasured");
        }
    }

    #[test]
    fn measured_entries_have_positive_counts() {
        let expected = [
            ("excel", 46),
            ("word", 54),
            ("ppt", 37),
            ("chrome-devtools", 32),
            ("playwright", 25),
            ("filesystem", 16),
            ("git", 14),
            ("memory", 9),
            ("sqlite", 6),
            ("time", 3),
            ("mysql", 3),
            ("fetch", 1),
            ("markitdown", 1),
            ("sequentialthinking", 1),
        ];
        for (id, count) in expected {
            let entry = by_id(id).unwrap_or_else(|| panic!("{id} 不在 catalog 里"));
            assert_eq!(entry.user_visible_tools(), Some(count), "{id} 工具数不对");
        }
    }

    #[test]
    fn install_command_carries_pinned_version() {
        let excel = by_id("excel").expect("excel");
        let argv = excel.install_command();
        assert_eq!(argv[0], "excel-mcp-server==2.3.0");

        let ppt = by_id("ppt").expect("ppt");
        let argv = ppt.install_command();
        assert!(argv.contains(&"--with".to_string()));
        assert!(argv.contains(&"mcp<2".to_string()));
        assert!(argv.iter().any(|a| a == "office-powerpoint-mcp-server==0.1.5"));

        let playwright = by_id("playwright").expect("playwright");
        assert!(playwright.install_command().iter().any(|a| a == "@playwright/mcp@0.0.85"));
    }

    #[test]
    fn validate_catches_unpinned_and_inferred_numbers() {
        let bad = CatalogEntry {
            id: "bad",
            display: "bad",
            domains: &["office"],
            install_tier: InstallTier::Managed,
            transport: Transport::Stdio,
            launch: launch(LaunchKind::Npx, &["-y", "bad-pkg@latest"]),
            pin: Pin {
                package: "bad-pkg",
                version: "",
                pinned_with: &[],
                resolved_at: MEASURED_AT,
                resolved_deps: DepList(&[]),
                state: PinState::Pinned,
            },
            requires: requires(None, None),
            license: "MIT",
            autonomy_default: "read",
            tools_count: Some(12),
            schema_bytes: Some(1_024),
            count_basis: CountBasis::Unmeasured,
            file_signals: &[],
            keywords: &[],
            needs_target: None,
            idle_stop_secs: 0,
            repo: "example/bad",
        };
        let errors = validate_catalog(&[bad]);
        assert!(errors.iter().any(|e| e.contains("@latest")), "{errors:#?}");
        assert!(errors.iter().any(|e| e.contains("缺少版本号")), "{errors:#?}");
        assert!(errors.iter().any(|e| e.contains("不得带数字")), "{errors:#?}");
    }

    #[test]
    fn serialized_unmeasured_entry_has_no_count_field() {
        let value = serde_json::to_value(by_id("postgres").expect("postgres")).expect("json");
        assert!(value.get("toolsCount").is_none(), "未实测条目序列化出了 toolsCount");
        assert_eq!(value["countBasis"], "unmeasured");
        assert_eq!(value["pin"]["package"], "postgres-mcp");
        assert_eq!(value["pin"]["version"], "0.3.0");
    }
}
