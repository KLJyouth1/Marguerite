//! 跨模块等待上限的单一真源：网关、团队与存储共用的超时策略集中在此，
//! 调用点只引用常量，不再各自写死秒数。
use std::time::Duration;

/// SQLite 写锁争用等待上限（网关回合恢复 / 长任务队列 / 记忆库共用）。
pub const BUSY_TIMEOUT_SECS: u64 = 5;
/// 侧车审批列表拉取上限。
pub const SIDECAR_LIST_TIMEOUT: Duration = Duration::from_secs(2);
/// 侧车审批裁决上限。
pub const SIDECAR_RESOLVE_TIMEOUT: Duration = Duration::from_secs(5);
/// 澄清请求转发侧车的上限。
pub const SIDECAR_FORWARD_TIMEOUT: Duration = Duration::from_secs(3);
/// MCP 探活与 tools/call 的共用预算。
pub const MCP_PROBE_TIMEOUT_SECS: u64 = 8;
/// onboarding 侧车调用上限。
pub const ONBOARDING_TIMEOUT_SECS: u64 = 15;
/// 视觉模型单次调用上限。
pub const VISION_TIMEOUT_SECS: u64 = 30;
/// 更新检查（GitHub API / Release 清单拉取）上限。
pub const UPDATE_HTTP_TIMEOUT_SECS: u64 = 10;
/// 团队回合缺省上限（可被回合配置覆盖）。
pub const DEFAULT_TURN_TIMEOUT_SECS: u64 = 180;
