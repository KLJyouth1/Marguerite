//! 子体工具域硬隔离：把编队角色翻译成 per-agent 工具白名单 + 写领地。
//!
//! # 三条硬约束（都在**工具执行前**判定，不是提示词约束）
//!
//! 1. **白名单**：子体只能调用本角色工具域里的工具；目录里不出现、执行时也拒绝。
//! 2. **只读**：蜂群 / 审查者 / 主控（只读角色）拒绝一切写类工具。
//! 3. **领地**：写类工具必须带可核验的单一路径，且解析后落在本节点领地内；
//!    无法证明的写（`shell_exec`、`apply_patch`、`copy_file` 等）一律拒绝。
//!
//! # 诚实边界
//!
//! - 这套白名单只覆盖**本地工具**。MCP 远端工具不进入白名单（名字未知、写副作用
//!   无法核验），因此编队路径下 MCP 工具不可用；这是刻意的保守取舍。
//! - `shell_exec` 不在任何编队白名单里：它能写任意路径，无法在命令文本层可靠判定
//!   领地。需要跑构建/测试的节点必须由主控（非子体）承担，或等后续引入命令沙箱。

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::dag::DagNode;
use super::formation::RolePlan;
use crate::mcp::registry::ToolAccessPolicy;

/// 只读工具（文件 / 检索 / web / 记忆）；与 `tools::reliability::READ_ONLY_TOOLS`
/// 同源，避免「重试安全」与「只读安全」两套白名单漂移。
fn read_tools() -> BTreeSet<String> {
    crate::tools::reliability::READ_ONLY_TOOLS
        .iter()
        .filter(|name| **name != "http_request")
        .map(|name| name.to_string())
        .collect()
}

/// 文件写工具（都要求单一 `path` 参数，可做领地校验）。
const FILE_WRITE_TOOLS: &[&str] = &[
    "write_file",
    "append_file",
    "edit_file",
    "str_replace_editor",
    "make_dir",
    "delete_file",
    "delete_file_permanent",
    "restore_from_trash",
];

/// 文件读 + 代码智能（`workspace` 域的只读部分）。
const FILE_READ_EXTRA: &[&str] = &[
    "read_file",
    "list_dir",
    "grep",
    "find_files",
    "glob_file_search",
    "codebase_search",
    "code_intel",
    "count_lines",
    "file_info",
    "diff",
    "git_status",
    "git_diff",
    "git_log",
];

/// web 域。
const WEB_TOOLS: &[&str] = &["web_search", "web_fetch", "web_research", "http_request"];

/// `workspace` 域：只读 + 文件写（**不含** shell / apply_patch / copy_file / move_file）。
fn workspace_tools() -> BTreeSet<String> {
    let mut out: BTreeSet<String> = FILE_READ_EXTRA.iter().map(|s| s.to_string()).collect();
    out.extend(FILE_WRITE_TOOLS.iter().map(|s| s.to_string()));
    out.insert("todo_write".to_string());
    out
}

/// 角色工具域 → 工具白名单。
///
/// 未知域返回空集（拒绝一切），而不是回落成「全开」：编队路径的默认必须是安全侧。
pub fn tools_for_domains(domains: &[String]) -> BTreeSet<String> {
    let mut out: BTreeSet<String> = BTreeSet::new();
    for domain in domains {
        match domain.as_str() {
            "read" => out.extend(read_tools()),
            "review" => {
                out.extend(read_tools());
                out.insert("code_intel".to_string());
                out.insert("count_lines".to_string());
            }
            "workspace" | "repo" => out.extend(workspace_tools()),
            "web" => out.extend(WEB_TOOLS.iter().map(|s| s.to_string())),
            "plan" | "verdict" | "accept" => out.extend(read_tools()),
            // `shell` 刻意留空：命令写副作用无法按路径核验（见模块文档）。
            _ => {}
        }
    }
    out
}

/// 为一个节点构造执行策略。
///
/// `territory` 由映射层给出（相对工作区的路径）；`None` 且节点声明写 → 写类工具全拒。
pub fn policy_for(role: &RolePlan, node: &DagNode, workspace: &Path) -> ToolAccessPolicy {
    let read_only = role.read_only || !node.write;
    let write_root = if read_only {
        None
    } else {
        node.territory
            .as_deref()
            .and_then(|territory| crate::tools::fs_path::safe_resolve(workspace, territory).ok())
    };
    let allowed = tools_for_domains(&role.tool_domains);
    ToolAccessPolicy::new(allowed, read_only, write_root)
}

/// 节点是否被声明为可写（供审计/测试断言）。
pub fn node_is_writable(node: &DagNode) -> bool {
    node.write
}

/// 领地根（绝对路径）；无领地或越界时 `None`。
pub fn territory_root(workspace: &Path, territory: Option<&str>) -> Option<PathBuf> {
    let territory = territory?;
    crate::tools::fs_path::safe_resolve(workspace, territory).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::team::formation::{FormationInputs, FormationPlan, TeamSwitches};
    use crate::team::routing::RoleKind;

    fn plan() -> FormationPlan {
        FormationPlan::compile(
            &FormationInputs::new(TeamSwitches {
                sub_agents: Some(2),
                swarm: true,
                ..Default::default()
            }),
            &super::super::formation::AdaptiveFormationPolicy::default(),
        )
        .expect("编队应可编译")
    }

    #[test]
    fn unknown_domain_denies_everything() {
        assert!(tools_for_domains(&["mystery".to_string()]).is_empty());
    }

    #[test]
    fn shell_is_never_granted_by_any_domain() {
        for domain in ["read", "review", "workspace", "repo", "shell", "web"] {
            let set = tools_for_domains(&[domain.to_string()]);
            assert!(
                !set.contains("shell_exec")
                    && !set.contains("code_exec")
                    && !set.contains("terminal"),
                "域 {domain} 不得授予命令执行器：{set:?}"
            );
        }
    }

    #[test]
    fn swarm_policy_is_read_only_and_has_no_territory() {
        let plan = plan();
        let node = DagNode::new("enum-1", "swarm-1", RoleKind::SwarmNode);
        let role = plan.role("swarm-1").expect("蜂群角色");
        let policy = policy_for(role, &node, Path::new("."));
        assert!(!policy.allows("write_file"), "蜂群不得拿到写工具");
        assert!(!policy.allows("shell_exec"), "蜂群不得拿到命令执行器");
        assert!(policy.allows("read_file"));
    }

    #[test]
    fn worker_write_requires_territory_path() {
        let plan = plan();
        let role = plan.role("worker-1").expect("子体");
        let node = DagNode::new("w", "worker-1", RoleKind::Worker).as_write("src/module-a");
        let policy = policy_for(role, &node, Path::new("."));
        assert!(policy.allows("write_file"));
        // 无 path 参数的写工具必须在执行前拒绝。
        let args = std::collections::HashMap::new();
        assert!(policy.check(Path::new("."), "shell_exec", &args).is_err());
        assert!(policy.check(Path::new("."), "apply_patch", &args).is_err());
    }
}
