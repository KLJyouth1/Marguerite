//! `chat.send.capabilityRefs`：本轮显式能力引用的解析与目录核验。
//!
//! 技能/插件预载真实 prompt 并约束本地工具面；MCP 只连接本轮选中的服务器。
//! 所有引用在回合落库前解析，失效对象返回结构化错误而不是静默忽略。

use std::collections::{BTreeSet, HashMap};

use serde_json::Value;

use crate::gateway::protocol::RpcError;
use crate::persistence::config::{Config, McpServerConfig};
use crate::skills::registry::Skill;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TurnCapabilityRefs {
    pub skills: BTreeSet<String>,
    pub mcp_servers: BTreeSet<String>,
    pub plugins: BTreeSet<String>,
}

impl TurnCapabilityRefs {
    pub fn parse(value: Option<&Value>) -> Result<Self, RpcError> {
        let Some(value) = value else {
            return Ok(Self::default());
        };
        if value.is_null() {
            return Ok(Self::default());
        }
        let items = value.as_array().ok_or_else(|| {
            RpcError::new("INVALID_REQUEST", "chat.send.capabilityRefs 必须是数组")
        })?;
        if items.len() > 24 {
            return Err(RpcError::new(
                "INVALID_REQUEST",
                "chat.send.capabilityRefs 每轮最多 24 项",
            ));
        }
        let mut refs = Self::default();
        for item in items {
            let kind = item.get("kind").and_then(Value::as_str).unwrap_or("");
            if !matches!(kind, "skill" | "mcp" | "plugin") {
                // contextRefs 的材料实体不属于本字段；忽略而非误判为协议攻击。
                continue;
            }
            let id = item
                .get("id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|id| !id.is_empty())
                .ok_or_else(|| {
                    RpcError::new("INVALID_REQUEST", "capabilityRefs 的 kind/id 不可为空")
                })?;
            if id.chars().any(char::is_control) {
                return Err(RpcError::new(
                    "INVALID_REQUEST",
                    "capabilityRefs.id 不得包含控制字符",
                ));
            }
            match kind {
                "skill" => {
                    refs.skills.insert(id.to_string());
                }
                "mcp" => {
                    refs.mcp_servers.insert(id.to_string());
                }
                "plugin" => {
                    refs.plugins.insert(id.to_string());
                }
                _ => unreachable!(),
            }
        }
        Ok(refs)
    }

    pub fn is_empty(&self) -> bool {
        self.skills.is_empty() && self.mcp_servers.is_empty() && self.plugins.is_empty()
    }
}

#[derive(Debug, Clone, Default)]
pub struct ResolvedTurnCapabilities {
    pub prompt: String,
    /// 空数组 = 不改默认 MCP 面；非空 = 本轮只连接这些服务器。
    pub mcp_servers: Vec<McpServerConfig>,
    /// None = 不限制本地工具；Some = 技能/插件声明工具 + 基础执行工具。
    pub allowed_local_tools: Option<BTreeSet<String>>,
    pub has_references: bool,
}

pub fn resolve_turn_capabilities(
    config: &Config,
    refs: &TurnCapabilityRefs,
    catalog: &[Skill],
    plugin_by_skill: &HashMap<String, String>,
) -> Result<ResolvedTurnCapabilities, RpcError> {
    if refs.is_empty() {
        return Ok(ResolvedTurnCapabilities::default());
    }

    let mut selected_skills: Vec<&Skill> = Vec::new();
    for name in &refs.skills {
        let skill = catalog
            .iter()
            .find(|skill| &skill.name == name)
            .ok_or_else(|| {
                RpcError::new("REFERENCE_NOT_FOUND", format!("技能不存在或已移除：{name}"))
            })?;
        selected_skills.push(skill);
    }
    for plugin in &refs.plugins {
        let mut matched = catalog
            .iter()
            .filter(|skill| plugin_by_skill.get(&skill.name) == Some(plugin))
            .collect::<Vec<_>>();
        matched.sort_by(|a, b| a.name.cmp(&b.name));
        if matched.is_empty() {
            return Err(RpcError::new(
                "REFERENCE_NOT_EXECUTABLE",
                format!("插件 {plugin} 没有可在本轮展开的技能"),
            ));
        }
        selected_skills.extend(matched);
    }

    let has_skill_scope = !selected_skills.is_empty();
    let mut prompt = String::new();
    let mut allowed_local_tools = has_skill_scope.then(|| {
        BTreeSet::from([
            "read_file".to_string(),
            "write_file".to_string(),
            // 大产物（长 HTML/报告）必须能分块续写：缺 append_file 时模型只能
            // 一次性写完，长文会被输出上限截断（实测 30KB HTML 断在 <body>）。
            "append_file".to_string(),
            "edit_file".to_string(),
            "shell_exec".to_string(),
            "list_skills".to_string(),
            "use_skill".to_string(),
            "search_skills".to_string(),
            "reuse_search".to_string(),
            "discover_tools".to_string(),
        ])
    });
    for skill in selected_skills {
        if skill.prompt_template.trim().is_empty() {
            return Err(RpcError::new(
                "REFERENCE_NOT_EXECUTABLE",
                format!("技能 {} 没有可执行正文", skill.name),
            ));
        }
        prompt.push_str(&format!(
            "\n【本轮显式引用技能：{} v{}】\n{}\n",
            skill.name, skill.version, skill.prompt_template
        ));
        if let Some(tools) = allowed_local_tools.as_mut() {
            tools.extend(skill.tools.iter().cloned());
        }
    }

    let mut mcp_servers = Vec::new();
    if !refs.mcp_servers.is_empty() {
        for name in &refs.mcp_servers {
            let mut server = config
                .mcp
                .servers
                .iter()
                .find(|server| &server.name == name)
                .cloned()
                .ok_or_else(|| {
                    RpcError::new(
                        "REFERENCE_NOT_FOUND",
                        format!("MCP 服务不存在或已移除：{name}"),
                    )
                })?;
            // 引用是用户对本轮的显式启用，不改持久配置。
            server.enabled = true;
            mcp_servers.push(server);
        }
    }

    Ok(ResolvedTurnCapabilities {
        prompt,
        mcp_servers,
        allowed_local_tools,
        has_references: true,
    })
}
