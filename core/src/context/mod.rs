//! 上下文模块：分页、摘要缓存与 Token 预算管理
//!
//! 极致利用 token：按语义边界分页、LRU 摘要缓存、预算压缩策略。

pub mod auto_expand;
pub mod big_picture;
pub mod budget;
pub mod budget_ledger;
pub mod cache;
pub mod compact_state;
pub mod compaction;
pub mod compaction_policy;
pub mod continuity;
pub mod handoff;
pub mod middle_truncate;
pub mod optimize;
pub mod paging;
pub mod prefix_guard;
pub mod prefix_plan;
pub mod pressure;
pub mod project_docs;
pub mod recipe;
pub mod session;
pub mod spool;

pub use budget::{BudgetAlert, TokenBudget, TokenBudgetError};
pub use cache::{CacheStats, SummaryCache};
// 执行层刻意**不再导出**：`Stage` / `Occupancy` / `Record` 这类名字在同包里极易与
// 其它模块的 glob 导入撞车。要用就走全路径 `crate::context::compaction::…`。
// 生产调用点：`context::session::compaction_evidence`（压缩治理证据接线）。
pub use paging::{ContextPage, PagingEngine, PagingOptions};
