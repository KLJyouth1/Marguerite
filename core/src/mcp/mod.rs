//! MCP (Model Context Protocol) 模块
//!
//! 提供 MCP 客户端实现，用于连接 MCP Server 发现和调用工具。
//! 包含工具注册表，管理本地工具和 MCP 工具的注册与发现。

pub mod activation;
pub mod catalog;
pub mod client;
pub mod host;
pub mod registry;
pub mod server;

pub use client::{McpClient, McpContent, McpTool, McpToolResult};
pub use registry::{ToolExecutor, ToolRegistry};
pub use server::McpServer;

/// 按配置的 url / command 优先级构造 MCP 客户端。
///
/// HTTP 客户端在此统一解析 Bearer；stdio 不读取 HTTP 凭证。
/// 配置缺少 url 与 command 时返回错误，由调用方保持原有跳过/错误语义。
pub fn client_from_config(
    config: &crate::persistence::config::McpServerConfig,
    credentials: Option<&crate::credentials::CredentialsStore>,
) -> anyhow::Result<McpClient> {
    let url = config.url.as_deref().unwrap_or_default().trim();
    if !url.is_empty() {
        let token = McpClient::resolve_bearer_token(config, credentials)?;
        return Ok(McpClient::new_with_bearer(url, token.as_deref()));
    }

    let command = config.command.trim();
    if !command.is_empty() {
        return Ok(McpClient::new_stdio_scoped(
            &config.name,
            command,
            &config.args,
            config.env.clone(),
        ));
    }

    Err(anyhow::anyhow!("服务器未配置 url 或 command"))
}
