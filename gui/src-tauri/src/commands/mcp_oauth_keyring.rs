//! mcp_oauth_keyring.rs — MCP OAuth 凭证的 OS keyring 存取命令骨架（2026-11-30）。
//!
//! 依据：docs/design/mcp-oauth-flow-2026-11-30.md §7。
//!
//! 本文件只写命令签名与注释，**不实现真实 keyring 调用**：
//! - 真实实现需在 Windows 本机上补（`keyring` crate 或 `tauri-plugin-keyring`），
//!   并在 Windows 上跑通存 / 取 / 删 / 存在性检查四项测试。
//! - token / MCP Key / client_secret 只进 OS keyring
//!   （Windows Credential Manager / macOS Keychain / Linux Secret Service），
//!   绝不进 localStorage、sessionStorage、日志、聊天记录、仓库。
//! - keyring 条目名格式：`marguerite-mcp-<serviceId>`；
//!   沙箱与生产分凭证时加环境后缀：`marguerite-mcp-<serviceId>-<environment>`。
//!
//! 注册方式（Windows 上补实现时）：在 `src-tauri/src/lib.rs` 的
//! `invoke_handler` 里加 `mcp_oauth_store_token` / `mcp_oauth_get_token` /
//! `mcp_oauth_delete_token` / `mcp_oauth_has_token`，并在 capability
//! allowlist 里放行这四个命令（与 toolchain_probe 的补法一致）。
//! 未实现前，前端不得调用这四个命令；调用方须先以 `mcp_oauth_has_token`
//! 的“未实现”错误为判据，绝不把“命令不存在”当成“无凭证”。

use serde::Serialize;

/// keyring 操作的统一回包：只报成功与否与错误码，绝不回显凭证值。
#[derive(Serialize)]
pub struct McpKeyringResult {
    pub ok: bool,
    pub code: Option<String>,
    pub error: Option<String>,
}

/// 把凭证存进 OS keyring（新建或覆盖同一条目）。
///
/// # 参数
/// - `service_id`: 目录服务 id，如 `didi` / `mcdonalds-cn`。
/// - `environment`: `sandbox` 或 `production`；分环境凭证时参与条目名。
/// - `secret`: 凭证值（MCP Key / Bearer Token / refresh_token）。
///   调用方传进来后，Rust 侧写完 keyring 即丢弃，不得记日志、不得 clone 进别的结构。
///
/// # TODO（Windows 上补实现）
/// - 接 `keyring` crate（`Entry::new("marguerite-mcp-<service_id>-<environment>", "marguerite")`）
///   或 `tauri-plugin-keyring` 的等价调用；写失败时返回 `MCP_KEYRING_WRITE_FAILED`。
/// - 实现后在 Windows 上测试：存 → 取回一致 → 覆盖 → 删除 → 取回失败，
///   且全程在日志里搜不到凭证值。
#[tauri::command]
pub async fn mcp_oauth_store_token(
    service_id: String,
    environment: String,
    secret: String,
) -> McpKeyringResult {
    let _ = (service_id, environment, secret);
    // TODO: 接入 keyring crate 后替换本行。未实现前一律报未接线，不许静默成功。
    McpKeyringResult {
        ok: false,
        code: Some("MCP_KEYRING_NOT_WIRED".to_string()),
        error: Some(
            "keyring 未接线：需在 Windows 上补 keyring 实现与测试（见文件头注释）".to_string(),
        ),
    }
}

/// 从 OS keyring 取凭证。返回值只给调用方（前端授权会话）当次使用，
/// 用完即清；本函数不得记日志。
///
/// # TODO（Windows 上补实现）
/// - 条目不存在时返回 `ok: false, code: MCP_KEYRING_NOT_FOUND`，
///   调用方据此把状态当作“未授权”处理，不许把“无凭证”写成“已撤销”。
#[tauri::command]
pub async fn mcp_oauth_get_token(
    service_id: String,
    environment: String,
) -> McpKeyringResult {
    let _ = (service_id, environment);
    // TODO: 同上。注意：真实实现返回凭证值时必须用另一个带 `secret` 字段的
    // 回包类型，且前端拿到后只放内存变量；本骨架的 McpKeyringResult 故意
    // 没有 secret 字段，就是为了不让人顺手把凭证打进日志。
    McpKeyringResult {
        ok: false,
        code: Some("MCP_KEYRING_NOT_WIRED".to_string()),
        error: Some(
            "keyring 未接线：需在 Windows 上补 keyring 实现与测试（见文件头注释）".to_string(),
        ),
    }
}

/// 从 OS keyring 删除凭证（撤销 / 凭证失效时调用）。
/// 删除失败（条目不存在除外）时返回 `MCP_KEYRING_DELETE_FAILED`，
/// 调用方应提示用户去系统凭据管理器手动删除，不许谎称“已删除”。
#[tauri::command]
pub async fn mcp_oauth_delete_token(
    service_id: String,
    environment: String,
) -> McpKeyringResult {
    let _ = (service_id, environment);
    // TODO: 接入 keyring crate 后替换本行。
    McpKeyringResult {
        ok: false,
        code: Some("MCP_KEYRING_NOT_WIRED".to_string()),
        error: Some(
            "keyring 未接线：需在 Windows 上补 keyring 实现与测试（见文件头注释）".to_string(),
        ),
    }
}

/// 只查 keyring 里有没有该服务的凭证（存在性检查，不取回凭证值）。
/// 供 `markAuthorizedAfterVerification()` 的调用方在核查前做前置判断，
/// 以及 UI 显示“已存凭证 / 未存凭证”时使用。
#[tauri::command]
pub async fn mcp_oauth_has_token(
    service_id: String,
    environment: String,
) -> McpKeyringResult {
    let _ = (service_id, environment);
    // TODO: 接入 keyring crate 后替换本行。
    McpKeyringResult {
        ok: false,
        code: Some("MCP_KEYRING_NOT_WIRED".to_string()),
        error: Some(
            "keyring 未接线：需在 Windows 上补 keyring 实现与测试（见文件头注释）".to_string(),
        ),
    }
}
