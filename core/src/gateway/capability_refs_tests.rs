use std::collections::{BTreeSet, HashMap};

use serde_json::json;

use crate::gateway::capability_refs::{resolve_turn_capabilities, TurnCapabilityRefs};
use crate::persistence::config::{Config, McpServerConfig};
use crate::skills::registry::{Skill, SkillSource};

fn skill(name: &str, tools: &[&str], prompt: &str) -> Skill {
    Skill {
        name: name.to_string(),
        description: format!("{name} description"),
        version: "1.0.0".to_string(),
        author: None,
        intent: Vec::new(),
        tools: tools.iter().map(|tool| tool.to_string()).collect(),
        prompt_template: prompt.to_string(),
        dependencies: Vec::new(),
        source: SkillSource::Builtin,
        rating: 0.0,
        uses: 0,
        rank: 300,
    }
}

fn mcp(name: &str, enabled: bool) -> McpServerConfig {
    McpServerConfig {
        name: name.to_string(),
        command: format!("mcp-{name}"),
        args: Vec::new(),
        env: HashMap::new(),
        url: None,
        enabled,
        dsn: None,
        secret_env: Vec::new(),
        bearer_token_env: None,
        bearer_token_ref: None,
    }
}

#[test]
fn parses_and_deduplicates_only_supported_capability_entities() {
    let refs = TurnCapabilityRefs::parse(Some(&json!([
        { "kind": "skill", "id": "pdf" },
        { "kind": "skill", "id": "pdf" },
        { "kind": "mcp", "id": "filesystem" },
        { "kind": "plugin", "id": "office" },
        { "kind": "artifact", "id": "artifact:1" }
    ])))
    .expect("valid capability refs");

    assert_eq!(refs.skills, BTreeSet::from(["pdf".to_string()]));
    assert_eq!(refs.mcp_servers, BTreeSet::from(["filesystem".to_string()]));
    assert_eq!(refs.plugins, BTreeSet::from(["office".to_string()]));
}

#[test]
fn resolves_skill_prompt_plugin_expansion_and_turn_mcp_scope() {
    let mut config = Config::default();
    config.mcp.servers = vec![mcp("alpha", false), mcp("beta", true)];
    let catalog = vec![
        skill(
            "pdf",
            &["read_file", "web_search"],
            "PDF instructions for {{text}}",
        ),
        skill("xlsx", &["spreadsheet"], "Spreadsheet instructions"),
    ];
    let plugin_by_skill = HashMap::from([("xlsx".to_string(), "office".to_string())]);
    let refs = TurnCapabilityRefs::parse(Some(&json!([
        { "kind": "skill", "id": "pdf" },
        { "kind": "mcp", "id": "alpha" },
        { "kind": "plugin", "id": "office" }
    ])))
    .expect("valid refs");

    let resolved = resolve_turn_capabilities(&config, &refs, &catalog, &plugin_by_skill)
        .expect("catalog should satisfy refs");

    assert!(resolved.prompt.contains("PDF instructions for {{text}}"));
    assert!(resolved.prompt.contains("Spreadsheet instructions"));
    assert_eq!(resolved.mcp_servers.len(), 1);
    assert_eq!(resolved.mcp_servers[0].name, "alpha");
    assert!(
        resolved.mcp_servers[0].enabled,
        "explicit reference enables this turn only"
    );
    let tools = resolved
        .allowed_local_tools
        .expect("skill refs scope local tools");
    assert!(tools.contains("read_file"));
    assert!(
        tools.contains("append_file"),
        "技能轮次必须保留分块续写能力"
    );
    assert!(tools.contains("web_search"));
    assert!(tools.contains("spreadsheet"));
    assert!(tools.contains("use_skill"));
}

#[test]
fn missing_or_non_executable_references_fail_before_the_turn() {
    let config = Config::default();
    let refs = TurnCapabilityRefs::parse(Some(&json!([{ "kind": "skill", "id": "deleted" }])))
        .expect("valid shape");
    let error = resolve_turn_capabilities(&config, &refs, &[], &HashMap::new())
        .expect_err("deleted skill must not be silently ignored");
    assert_eq!(error.code, "REFERENCE_NOT_FOUND");

    let refs = TurnCapabilityRefs::parse(Some(&json!([{ "kind": "skill", "id": "empty" }])))
        .expect("valid shape");
    let error =
        resolve_turn_capabilities(&config, &refs, &[skill("empty", &[], "")], &HashMap::new())
            .expect_err("empty plugin reference must not pretend to execute");
    assert_eq!(error.code, "REFERENCE_NOT_EXECUTABLE");
}
