//! Code Wiki 生成（静态、离线、可审计）
//!
//! 目标（对齐仓库既有 `code-wiki/` 口径与用户交付文档的验收要求）：
//! - **只写扫描得到的事实**：每条结论都带 `文件:行号` 证据，不猜、不编；
//! - **诚实边界**：生成器不执行构建 / 测试 / 门禁，产物里逐页写明「未验证」；
//! - **业务卡强制人工**：商业 / 用户 / 路线图一律 `08-business-cards` + `待人工填写`，
//!   与服务端 `repo_wiki` 的纪律一致；
//! - **可重放**：同一份源码重复生成得到逐字节相同的正文（时间戳除外），便于 diff 审计；
//! - **有界**：文件数 / 单文件字节 / 深度 / 符号数全部有上限，超限只截断不崩。
//!
//! 分层（依赖单向：model ← facts ← render ← store）：
//! - [`model`]：数据结构、页面状态、稳定错误码；
//! - [`facts`]：有界静态扫描（目录 / 语言 / 符号 / 清单 / 网关方法 / 脚本 / 入口）；
//! - [`render`]：事实 → 9 篇 Markdown；
//! - [`store`]：流水线 + 原子落盘 + 读取（manifest / pages / page）。
//!
//! 符号解析的 tree-sitter 增强由调用方注入（网关层走 `codeintel`），本模块自身
//! 只依赖 std + serde + serde_json + chrono —— 离线、可单测、无网络。

pub mod facts;
pub mod model;
pub mod render;
pub mod store;

pub use facts::{
    collect, CollectOptions, DirStat, EntryPoint, GatewayFacts, GatewayGroup, ManifestFacts,
    ModuleFacts, RepoFacts, ScriptFacts, StackMarker, SymbolFact,
};
pub use model::{
    CodeWiki, Evidence, LangStat, PageStatus, WikiError, WikiPageMeta, WikiSection, WikiStats,
    SCHEMA_VERSION,
};
pub use render::{is_valid_slug, render_all, RenderedPage};
pub use store::{
    generate, list, load, page, pages, GenerationOutcome, PageContent, WIKI_DIR_NAME,
};
