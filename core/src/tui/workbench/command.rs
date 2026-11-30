//! slash 命令注册与分发（B7，17+ 条）
//!
//! 复用 core 的模式/审批/事件接口；命令在此侧负责 TUI 注册 + 解析 + 分发，
//! 产生 [`UiEffect`] 交 `WorkbenchApp::apply_effects` 执行。

use std::collections::HashMap;
use std::path::PathBuf;

use crate::mode::ModeKind;
use crate::model::selector::profile_from_flags;
use crate::tui::workbench::slot::SlotId;
use crate::tui::workbench::state::{
    ActivityKind, ChatMessage, ChatRole, CollabOp, DeployOp, ModelOp, RailTab, UiEffect,
    WorkbenchState,
};

/// 内置命令枚举（20 条，覆盖验收 B7 的 17+）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuiltinCommand {
    /// 切换模式
    Mode,
    /// 切到 plan 模式
    Plan,
    /// 模型管理
    Model,
    /// 列出模型
    Models,
    /// 压缩上下文
    Compact,
    /// 搜索会话消息
    Search,
    /// 新会话
    New,
    /// 会话列表
    Sessions,
    /// 恢复会话
    Restore,
    /// 导出
    Export,
    /// 技能
    Skills,
    /// MCP
    Mcp,
    /// 上下文
    Ctx,
    /// 记忆
    Memory,
    /// 文件树
    Tree,
    /// 自动化
    Automation,
    /// 状态
    Status,
    /// 诊断
    Doctor,
    /// 帮助
    Help,
    /// 一键部署面板（Phase I4，FR-16）
    Deploy,
    /// 协作事件流（Phase I4，FR-15）
    Collab,
    /// 退出
    Exit,
    /// 退出（别名）
    Quit,
    /// 侧边栏聚焦并展开指定路径（dsh.sidebar.open_path）
    Open,
}

/// 全部内置命令
pub fn all_commands() -> Vec<BuiltinCommand> {
    use BuiltinCommand::*;
    vec![
        Mode, Plan, Model, Models, Compact, New, Sessions, Restore, Export, Skills, Mcp, Ctx,
        Memory, Tree, Search, Automation, Status, Doctor, Help, Deploy, Collab, Exit, Quit, Open,
    ]
}

impl BuiltinCommand {
    /// 命令名（含前导 /）
    pub fn name(&self) -> &'static str {
        use BuiltinCommand::*;
        match self {
            Mode => "/mode",
            Plan => "/plan",
            Model => "/model",
            Models => "/models",
            Compact => "/compact",
            New => "/new",
            Sessions => "/sessions",
            Restore => "/restore",
            Export => "/export",
            Skills => "/skills",
            Mcp => "/mcp",
            Ctx => "/ctx",
            Memory => "/memory",
            Tree => "/tree",
            Search => "/search",
            Automation => "/automation",
            Status => "/status",
            Doctor => "/doctor",
            Help => "/help",
            Deploy => "/deploy",
            Collab => "/collab",
            Exit => "/exit",
            Quit => "/quit",
            Open => "/open",
        }
    }

    /// 命令说明
    pub fn desc(&self) -> &'static str {
        use BuiltinCommand::*;
        match self {
            Mode => "切换模式 plan/agent/bloom",
            Plan => "切到 plan 模式",
            Model => "模型管理：use/copilot/add/remove/list",
            Models => "列出可用模型",
            Compact => "压缩上下文",
            New => "新建会话",
            Sessions => "会话列表",
            Restore => "恢复历史会话",
            Export => "导出当前会话",
            Skills => "技能管理",
            Mcp => "MCP 工具管理",
            Ctx => "查看上下文快照",
            Memory => "查看记忆引用",
            Tree => "打开文件树",
            Search => "搜索本次对话：/search 关键词",
            Automation => "自动化任务",
            Status => "查看状态",
            Doctor => "系统诊断",
            Help => "显示命令帮助",
            Deploy => "部署面板：run <ssh://host|baota://别名> [--service 名称] [--no-ssl]",
            Collab => "协作事件流：join <名> / leave / send <消息>",
            Exit => "退出工作台",
            Quit => "退出工作台",
            Open => "侧边栏聚焦并展开指定路径 → /open <path>",
        }
    }
}

fn notice(state: &mut WorkbenchState, content: String) -> Vec<UiEffect> {
    state.chat.messages.push(ChatMessage {
        role: ChatRole::System,
        content,
    });
    state.main_tab = super::state::MainTab::Chat;
    vec![UiEffect::Render]
}

fn show_sidebar(state: &mut WorkbenchState) -> Vec<UiEffect> {
    state.manual_sidebar = Some(false);
    state.collapse.sidebar = false;
    vec![UiEffect::SwitchActivity(state.active_activity)]
}

/// 解析 "/cmd args" → 产生副作用
pub fn dispatch(state: &mut WorkbenchState, raw: &str) -> Vec<UiEffect> {
    let raw = raw.trim();
    if !raw.starts_with('/') {
        return vec![UiEffect::Render];
    }
    let body = &raw[1..];
    let (cmd, args) = match body.split_once(' ') {
        Some((c, a)) => (c.trim(), a.trim()),
        None => (body.trim(), ""),
    };

    match cmd {
        "mode" => match ModeKind::from_name(args) {
            Some(m) => {
                // 别名降级必须看得见：`/mode swarm` 落到 Bloom，而 Bloom 只在复杂扇出
                // 任务上才走蜂群、其余走双领队。提示直接进对话流，避免用户以为切到了
                // 蜂群却拿到双领队（文案与网关 `mode.switch` 的 `notice` 同源）。
                if let Some(n) = crate::mode::alias_notice(args) {
                    state.chat.messages.push(ChatMessage {
                        role: ChatRole::System,
                        content: n.message,
                    });
                }
                vec![UiEffect::SwitchMode(m)]
            }
            None => vec![UiEffect::Render],
        },
        "plan" => vec![UiEffect::SwitchMode(ModeKind::Plan)],
        "model" | "models" => dispatch_model(state, args),
        "compact" => {
            let result = crate::context::session::context_compact(&state.session, None);
            notice(state, result.to_string())
        }
        "new" => vec![UiEffect::NewSession],
        "sessions" => {
            state.active_activity = ActivityKind::Sessions;
            state.active_sidebar = SlotId::LeftSidebarSessions;
            vec![UiEffect::SwitchActivity(ActivityKind::Sessions)]
        }
        "restore" => vec![UiEffect::RestoreSession],
        "export" => {
            if args.is_empty() {
                return notice(state, "用法：/export <新文件路径>".into());
            }
            use std::io::Write;
            let mut output = Vec::new();
            for msg in &state.chat.messages {
                output.extend_from_slice(format!("{:?}: {}\n\n", msg.role, msg.content).as_bytes());
            }
            let result = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(args)
                .and_then(|mut file| file.write_all(&output));
            notice(
                state,
                match result {
                    Ok(()) => format!("已导出到 {args}"),
                    Err(e) => format!("导出失败：{e}"),
                },
            )
        }
        "skills" => {
            state.active_sidebar = SlotId::LeftSidebarSkills;
            state.active_activity = ActivityKind::Skills;
            state.sidebar_result = match crate::persistence::config::Config::load() {
                Ok(cfg) => {
                    let dir = crate::tools::skill_tools::resolve_skills_dir(&cfg.skills.skills_dir);
                    match crate::skills::loader::SkillLoader::new(&dir).load_all() {
                        Ok(skills) if skills.is_empty() => "无目录技能".into(),
                        Ok(skills) => skills
                            .into_iter()
                            .map(|s| s.name)
                            .collect::<Vec<_>>()
                            .join("\n"),
                        Err(e) => format!("读取技能失败：{e}"),
                    }
                }
                Err(e) => format!("读取配置失败：{e}"),
            };
            show_sidebar(state)
        }
        "search" => {
            state.active_sidebar = SlotId::LeftSidebarSearch;
            state.active_activity = ActivityKind::Search;
            let matches = state
                .chat
                .messages
                .iter()
                .filter(|m| !args.is_empty() && m.content.contains(args))
                .map(|m| m.content.as_str())
                .collect::<Vec<_>>();
            state.sidebar_result = if args.is_empty() {
                "用法：/search 关键词".into()
            } else if matches.is_empty() {
                "当前对话无匹配消息".into()
            } else {
                matches.join("\n")
            };
            show_sidebar(state)
        }
        "mcp" => {
            let text = match crate::persistence::config::Config::load() {
                Ok(cfg) if cfg.mcp.servers.is_empty() => "无已配置的 MCP 服务".into(),
                Ok(cfg) => cfg
                    .mcp
                    .servers
                    .into_iter()
                    .map(|s| s.name)
                    .collect::<Vec<_>>()
                    .join("\n"),
                Err(e) => format!("读取 MCP 配置失败：{e}"),
            };
            notice(state, text)
        }
        "ctx" => vec![UiEffect::SwitchRailTab(RailTab::Context)],
        "memory" => vec![UiEffect::SwitchRailTab(RailTab::Memory)],
        "tree" => {
            state.active_activity = ActivityKind::Files;
            state.active_sidebar = SlotId::LeftSidebarFileTree;
            vec![UiEffect::SwitchActivity(ActivityKind::Files)]
        }
        "open" => {
            // dsh.sidebar.open_path：聚焦并展开侧边栏指定路径节点
            let path = args.trim();
            if path.is_empty() {
                return vec![UiEffect::Render];
            }
            state.active_activity = ActivityKind::Files;
            state.active_sidebar = SlotId::LeftSidebarFileTree;
            state.sidebar_open_path = Some(PathBuf::from(path));
            vec![UiEffect::SwitchActivity(ActivityKind::Files)]
        }
        "automation" => vec![UiEffect::SwitchRailTab(RailTab::Tasks)],
        "status" => {
            let text = format!(
                "会话 {} · 模型 {} · {:?} · token {}/{}",
                state.session,
                state.model,
                state.connection,
                state.token_usage.used,
                state.token_usage.budget
            );
            notice(state, text)
        }
        "doctor" => {
            let report = match crate::persistence::config::Config::load() {
                Ok(cfg) => crate::doctor::run_doctor_with_config(&cfg),
                Err(e) => format!("读取诊断配置失败：{e}"),
            };
            notice(state, report)
        }
        "help" => {
            state.help_open = true;
            vec![UiEffect::ShowHelp]
        }
        "deploy" => dispatch_deploy(state, args),
        "collab" => dispatch_collab(state, args),
        "exit" | "quit" => vec![UiEffect::Quit],
        _ => vec![UiEffect::Render],
    }
}

/// 解析 `/deploy` 子命令 → 产生副作用（Phase I4，FR-16）
///
/// - `（无参 | list）`       打开部署面板
/// - `run <target> [--service X] [--no-ssl]`  对目标执行一次 dry-run 演练
///   `target` 为 `ssh://[user@]host[:port][/dir]` 或 `baota://<别名>`
pub fn dispatch_deploy(state: &mut WorkbenchState, args: &str) -> Vec<UiEffect> {
    let args = args.trim();
    if args.is_empty() || args == "list" {
        return vec![UiEffect::SwitchRailTab(RailTab::Deploy)];
    }
    let rest = match args.strip_prefix("run") {
        Some(r) => r.trim(),
        None => return vec![UiEffect::SwitchRailTab(RailTab::Deploy)],
    };
    let toks: Vec<&str> = rest.split_whitespace().collect();
    let mut target = String::new();
    let mut service: Option<String> = None;
    let mut no_ssl = false;
    let mut i = 0;
    while i < toks.len() {
        match toks[i] {
            "--service" => {
                if i + 1 < toks.len() {
                    service = Some(toks[i + 1].to_string());
                }
                i += 2;
            }
            "--no-ssl" => {
                no_ssl = true;
                i += 1;
            }
            t if target.is_empty() => {
                target = t.to_string();
                i += 1;
            }
            _ => i += 1,
        }
    }
    if target.is_empty() {
        state.chat.messages.push(ChatMessage {
            role: ChatRole::System,
            content: "用法：/deploy run <ssh://host|baota://别名> [--service 名称] [--no-ssl]"
                .into(),
        });
        return vec![UiEffect::Render];
    }
    vec![
        UiEffect::SwitchRailTab(RailTab::Deploy),
        UiEffect::DeployAction(DeployOp::Run {
            target,
            service,
            no_ssl,
        }),
    ]
}

/// 解析 `/collab` 子命令 → 产生副作用（Phase I4，FR-15）
///
/// - `（无参）`       打开协作面板并回放事件流
/// - `join <名>`      以成员名加入会话
/// - `leave`          本地成员离开
/// - `send <消息>`    广播一条协作消息
pub fn dispatch_collab(_state: &mut WorkbenchState, args: &str) -> Vec<UiEffect> {
    let args = args.trim();
    if args.is_empty() {
        return vec![
            UiEffect::SwitchRailTab(RailTab::Collab),
            UiEffect::CollabAction(CollabOp::Replay),
        ];
    }
    let (sub, rest) = match args.split_once(' ') {
        Some((s, r)) => (s.trim(), r.trim()),
        None => (args, ""),
    };
    match sub {
        "join" => {
            if rest.is_empty() {
                return vec![UiEffect::SwitchRailTab(RailTab::Collab)];
            }
            vec![
                UiEffect::SwitchRailTab(RailTab::Collab),
                UiEffect::CollabAction(CollabOp::Join(rest.to_string())),
            ]
        }
        "leave" => vec![
            UiEffect::SwitchRailTab(RailTab::Collab),
            UiEffect::CollabAction(CollabOp::Leave),
        ],
        "send" => {
            if rest.is_empty() {
                return vec![UiEffect::SwitchRailTab(RailTab::Collab)];
            }
            vec![
                UiEffect::SwitchRailTab(RailTab::Collab),
                UiEffect::CollabAction(CollabOp::Send(rest.to_string())),
            ]
        }
        _ => vec![
            UiEffect::SwitchRailTab(RailTab::Collab),
            UiEffect::CollabAction(CollabOp::Replay),
        ],
    }
}

/// 解析 `/model` 子命令 → 产生副作用（H5 顶栏同构）
///
/// 子命令：
/// - `use <id>`            切换主模型
/// - `copilot <id|off>`    设置 / 关闭 Bloom 副模型
/// - `add --id <id> --base-url <url> --model <name> [--provider <p>] [--label <l>] [--api-key <k>] [--kind <custom|cloud|local>]`  新增自定义 API 接入点
/// - `remove <id>`         删除档案
/// - `list`（默认）        列出全部档案
/// - `deploy <id> [--activate]`         部署本地模型目录项（P2·A）
/// - `ollama deploy <tag> [--activate]` 部署真实存在的 Ollama tag（P2·A）
/// - `activate <profile_id>`            按档案 id 激活（P2·A）
/// - `routing [get|set <mode>]`         查看 / 设置路由模式（P2·A）
/// - `system`                           查看主机真实系统规格（P2·A）
pub fn dispatch_model(state: &mut WorkbenchState, args: &str) -> Vec<UiEffect> {
    let args = args.trim();
    let (sub, rest) = match args.split_once(' ') {
        Some((s, r)) => (s.trim(), r.trim()),
        None => (args, ""),
    };
    match sub {
        "" | "list" => {
            // `/model` 直接开面板：用户要的是"看见并切换"，不是回显 20 行文本。
            state.rail_tab = RailTab::Models;
            state.refresh_model_panel();
            vec![
                UiEffect::SwitchRailTab(RailTab::Models),
                UiEffect::ModelAction(ModelOp::List),
            ]
        }
        "use" => {
            if rest.is_empty() {
                vec![UiEffect::Render]
            } else {
                vec![UiEffect::ModelAction(ModelOp::UseActive(rest.to_string()))]
            }
        }
        "copilot" => {
            if rest.is_empty() || rest == "off" {
                vec![UiEffect::ModelAction(ModelOp::UseCopilot(None))]
            } else {
                vec![UiEffect::ModelAction(ModelOp::UseCopilot(Some(
                    rest.to_string(),
                )))]
            }
        }
        "add" => {
            let flags = parse_flags(rest);
            match profile_from_flags(&flags) {
                Ok(p) => vec![UiEffect::ModelAction(ModelOp::Add(Box::new(p)))],
                Err(e) => {
                    state.chat.messages.push(ChatMessage {
                        role: ChatRole::System,
                        content: format!(
                            "添加模型失败：{e}\n用法：/model add --id <id> --base-url <url> --model <name> [--provider custom] [--label <展示名>] [--api-key <key>] [--kind custom|cloud|local]"
                        ),
                    });
                    vec![UiEffect::Render]
                }
            }
        }
        "remove" | "rm" => {
            if rest.is_empty() {
                vec![UiEffect::Render]
            } else {
                vec![UiEffect::ModelAction(ModelOp::Remove(rest.to_string()))]
            }
        }
        // P2·A：`deploy <id> [--activate]`
        "deploy" => {
            let mut toks = rest.split_whitespace();
            let id = toks.next().unwrap_or("").to_string();
            if id.is_empty() {
                state.chat.messages.push(ChatMessage {
                    role: ChatRole::System,
                    content: "用法：/model deploy <id> [--activate]".into(),
                });
                return vec![UiEffect::Render];
            }
            let activate = toks.any(|t| t == "--activate");
            vec![UiEffect::ModelAction(ModelOp::Deploy(id, activate))]
        }
        // P2·A：`ollama deploy <tag> [--activate]`
        "ollama" => {
            let mut toks = rest.split_whitespace();
            if toks.next().unwrap_or("") != "deploy" {
                state.chat.messages.push(ChatMessage {
                    role: ChatRole::System,
                    content: "用法：/model ollama deploy <tag> [--activate]".into(),
                });
                return vec![UiEffect::Render];
            }
            let tag = toks.next().unwrap_or("").to_string();
            if tag.is_empty() {
                state.chat.messages.push(ChatMessage {
                    role: ChatRole::System,
                    content: "用法：/model ollama deploy <tag> [--activate]".into(),
                });
                return vec![UiEffect::Render];
            }
            let activate = toks.any(|t| t == "--activate");
            vec![UiEffect::ModelAction(ModelOp::OllamaDeploy(tag, activate))]
        }
        // P2·A：`activate <profile_id>`
        "activate" => {
            let id = rest.trim().to_string();
            if id.is_empty() {
                state.chat.messages.push(ChatMessage {
                    role: ChatRole::System,
                    content: "用法：/model activate <profile_id>".into(),
                });
                return vec![UiEffect::Render];
            }
            vec![UiEffect::ModelAction(ModelOp::Activate(id))]
        }
        // P2·A：`routing [get|set <mode>]`
        "routing" => {
            let mut toks = rest.split_whitespace();
            let action = toks.next().unwrap_or("get");
            let mode = match action {
                "get" => None,
                "set" => Some(toks.next().unwrap_or("").to_string()),
                other => {
                    state.chat.messages.push(ChatMessage {
                        role: ChatRole::System,
                        content: format!("未知 routing 动作: {other}（应为 get 或 set <mode>）"),
                    });
                    return vec![UiEffect::Render];
                }
            };
            vec![UiEffect::ModelAction(ModelOp::Routing(mode))]
        }
        // P2·A：`system`
        "system" => vec![UiEffect::ModelAction(ModelOp::System)],
        _ => vec![UiEffect::Render],
    }
}

/// 解析 `--key value` 形式的 flag（值取下一空白分隔 token）
fn parse_flags(s: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let toks: Vec<&str> = s.split_whitespace().collect();
    let mut i = 0;
    while i < toks.len() {
        let tok = toks[i];
        if let Some(key) = tok.strip_prefix("--") {
            let val = if i + 1 < toks.len() { toks[i + 1] } else { "" };
            map.insert(key.to_string(), val.to_string());
            i += 2;
        } else {
            i += 1;
        }
    }
    map
}

/// 帮助文本（列出所有命令；供 ShowHelp 浮层渲染）
pub fn help_text() -> String {
    let mut s = String::from("可用命令：\n");
    for c in all_commands() {
        s.push_str(&format!("  {}  — {}\n", c.name(), c.desc()));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mode::ModeKind;
    use crate::tui::workbench::state::WorkbenchState;

    #[test]
    fn test_command_count_at_least_17() {
        assert!(
            all_commands().len() >= 17,
            "命令数应 >= 17，实际 {}",
            all_commands().len()
        );
    }

    #[test]
    fn search_projects_only_matching_messages_and_opens_sidebar() {
        let mut state = WorkbenchState::new("s1".into(), "m".into());
        for text in ["before", "needle here", "after"] {
            state.chat.messages.push(ChatMessage {
                role: ChatRole::User,
                content: text.into(),
            });
        }
        dispatch(&mut state, "/search needle");
        assert_eq!(state.sidebar_result, "needle here");
        assert_eq!(state.active_sidebar, SlotId::LeftSidebarSearch);
        assert!(!state.collapse.sidebar);
    }

    #[test]
    fn export_writes_transcript_without_overwriting_existing_file() {
        let path = std::env::temp_dir().join(format!("conversation {}.txt", uuid::Uuid::new_v4()));
        let mut state = WorkbenchState::new("s1".into(), "m".into());
        state.chat.messages.push(ChatMessage {
            role: ChatRole::User,
            content: "first turn".into(),
        });
        let cmd = format!("/export {}", path.display());
        dispatch(&mut state, &cmd);
        let first = std::fs::read_to_string(&path).unwrap();
        assert!(first.contains("first turn"));
        dispatch(&mut state, &cmd);
        assert!(state
            .chat
            .messages
            .last()
            .unwrap()
            .content
            .contains("导出失败"));
        assert_eq!(std::fs::read_to_string(path).unwrap(), first);
    }

    #[test]
    fn test_dispatch_mode_yolo() {
        let mut s = WorkbenchState::new("s1".into(), "m".into());
        let eff = dispatch(&mut s, "/mode yolo");
        assert!(matches!(
            eff.as_slice(),
            [UiEffect::SwitchMode(ModeKind::Bloom)]
        ));
    }

    /// `/mode swarm` 不能静默落到 Bloom：对话流里必须出现「蜂群只在复杂扇出时触发」的提示。
    #[test]
    fn test_dispatch_mode_swarm_is_announced() {
        let mut s = WorkbenchState::new("s1".into(), "m".into());
        let eff = dispatch(&mut s, "/mode swarm");
        assert!(matches!(
            eff.as_slice(),
            [UiEffect::SwitchMode(ModeKind::Bloom)]
        ));
        let last = s.chat.messages.last().expect("必须播报别名提示");
        assert_eq!(last.role, ChatRole::System);
        assert!(
            last.content.contains("蜂群"),
            "提示必须说清蜂群的可达条件：{}",
            last.content
        );
        // 规范名不播报（否则每次切模式都多一句噪声）
        let mut s2 = WorkbenchState::new("s2".into(), "m".into());
        dispatch(&mut s2, "/mode bloom");
        assert!(s2.chat.messages.is_empty(), "规范名不应产生提示消息");
    }

    #[test]
    fn test_dispatch_mode_invalid_ignored() {
        let mut s = WorkbenchState::new("s1".into(), "m".into());
        let eff = dispatch(&mut s, "/mode bogus");
        assert!(eff.iter().any(|e| matches!(e, UiEffect::Render)));
    }

    #[test]
    fn test_dispatch_plan() {
        let mut s = WorkbenchState::new("s1".into(), "m".into());
        let eff = dispatch(&mut s, "/plan");
        assert!(matches!(
            eff.as_slice(),
            [UiEffect::SwitchMode(ModeKind::Plan)]
        ));
    }

    #[test]
    fn test_dispatch_open_path_focuses_sidebar() {
        let mut s = WorkbenchState::new("s1".into(), "m".into());
        let eff = dispatch(&mut s, "/open src/main.rs");
        assert_eq!(s.active_activity, ActivityKind::Files);
        assert_eq!(s.active_sidebar, SlotId::LeftSidebarFileTree);
        assert_eq!(
            s.sidebar_open_path.as_deref(),
            Some(std::path::Path::new("src/main.rs"))
        );
        assert!(eff
            .iter()
            .any(|e| matches!(e, UiEffect::SwitchActivity(ActivityKind::Files))));
        let eff2 = dispatch(&mut s, "/open");
        assert!(eff2.iter().any(|e| matches!(e, UiEffect::Render)));
    }

    #[test]
    fn test_dispatch_help_sets_overlay() {
        let mut s = WorkbenchState::new("s1".into(), "m".into());
        let eff = dispatch(&mut s, "/help");
        assert!(s.help_open);
        assert!(eff.iter().any(|e| matches!(e, UiEffect::ShowHelp)));
    }

    #[test]
    fn test_dispatch_exit_quits() {
        let mut s = WorkbenchState::new("s1".into(), "m".into());
        assert!(dispatch(&mut s, "/exit")
            .iter()
            .any(|e| matches!(e, UiEffect::Quit)));
        assert!(dispatch(&mut s, "/quit")
            .iter()
            .any(|e| matches!(e, UiEffect::Quit)));
    }

    #[test]
    fn test_dispatch_tree_switches_activity() {
        let mut s = WorkbenchState::new("s1".into(), "m".into());
        dispatch(&mut s, "/tree");
        assert_eq!(s.active_activity, ActivityKind::Files);
        assert_eq!(s.active_sidebar, SlotId::LeftSidebarFileTree);
    }

    #[test]
    fn test_dispatch_unknown_no_panic() {
        let mut s = WorkbenchState::new("s1".into(), "m".into());
        let eff = dispatch(&mut s, "/zzz");
        assert!(eff.iter().any(|e| matches!(e, UiEffect::Render)));
    }

    #[test]
    fn test_help_text_lists_all() {
        let h = help_text();
        for c in all_commands() {
            assert!(h.contains(c.name()), "帮助应含 {}", c.name());
        }
    }

    #[test]
    fn test_dispatch_model_list() {
        // 契约（2026-10-21 变更）：`/model` 不再只回显十几行文本，而是**先打开模型面板**
        // 再列档案。因此必须是"切面板 + 列档案"两个副作用，顺序固定（切页在前）。
        let mut s = WorkbenchState::new("s1".into(), "m".into());
        let eff = dispatch(&mut s, "/model");
        assert!(
            matches!(
                eff.as_slice(),
                [
                    UiEffect::SwitchRailTab(RailTab::Models),
                    UiEffect::ModelAction(ModelOp::List)
                ]
            ),
            "/model 应先切到模型面板再列档案，实际: {eff:?}"
        );
        assert_eq!(s.rail_tab, RailTab::Models, "面板打开后状态必须同步");

        let mut s2 = WorkbenchState::new("s2".into(), "m".into());
        let eff = dispatch(&mut s2, "/models list");
        assert!(
            matches!(
                eff.as_slice(),
                [
                    UiEffect::SwitchRailTab(RailTab::Models),
                    UiEffect::ModelAction(ModelOp::List)
                ]
            ),
            "/models list 与 /model 同义，实际: {eff:?}"
        );
    }

    #[test]
    fn test_dispatch_model_use() {
        let mut s = WorkbenchState::new("s1".into(), "m".into());
        let eff = dispatch(&mut s, "/model use deepseek-chat");
        assert!(matches!(
            eff.as_slice(),
            [UiEffect::ModelAction(ModelOp::UseActive(id))] if id == "deepseek-chat"
        ));
    }

    #[test]
    fn test_dispatch_model_copilot_off_and_id() {
        let mut s = WorkbenchState::new("s1".into(), "m".into());
        let eff = dispatch(&mut s, "/model copilot off");
        assert!(matches!(
            eff.as_slice(),
            [UiEffect::ModelAction(ModelOp::UseCopilot(None))]
        ));

        let eff = dispatch(&mut s, "/model copilot openai-compatible");
        assert!(matches!(
            eff.as_slice(),
            [UiEffect::ModelAction(ModelOp::UseCopilot(Some(id)))] if id == "openai-compatible"
        ));
    }

    #[test]
    fn test_dispatch_model_add_parses_flags() {
        let mut s = WorkbenchState::new("s1".into(), "m".into());
        let eff = dispatch(
            &mut s,
            "/model add --id my-openai --base-url https://api.openai.com/v1 --model gpt-4o --provider openai --kind cloud",
        );
        match eff.as_slice() {
            [UiEffect::ModelAction(ModelOp::Add(p))] => {
                assert_eq!(p.id, "my-openai");
                assert_eq!(p.base_url, "https://api.openai.com/v1");
                assert_eq!(p.kind, crate::model::registry::ProfileKind::Cloud);
            }
            _ => panic!("应为 ModelAction(Add)"),
        }
    }

    #[test]
    fn test_dispatch_model_remove() {
        let mut s = WorkbenchState::new("s1".into(), "m".into());
        let eff = dispatch(&mut s, "/model remove deepseek-chat");
        assert!(matches!(
            eff.as_slice(),
            [UiEffect::ModelAction(ModelOp::Remove(id))] if id == "deepseek-chat"
        ));
    }

    #[test]
    fn test_dispatch_model_unknown_subcommand_no_panic() {
        let mut s = WorkbenchState::new("s1".into(), "m".into());
        let eff = dispatch(&mut s, "/model bogus");
        assert!(eff.iter().any(|e| matches!(e, UiEffect::Render)));
    }

    // P2·A：deploy / ollama deploy / activate / routing / system 子命令分发
    #[test]
    fn test_dispatch_model_deploy() {
        let mut s = WorkbenchState::new("s1".into(), "m".into());
        let eff = dispatch(&mut s, "/model deploy qwen3.8-27b --activate");
        assert!(matches!(
            eff.as_slice(),
            [UiEffect::ModelAction(ModelOp::Deploy(id, true))] if id == "qwen3.8-27b"
        ));
        let eff = dispatch(&mut s, "/model deploy qwen3.8-27b");
        assert!(matches!(
            eff.as_slice(),
            [UiEffect::ModelAction(ModelOp::Deploy(id, false))] if id == "qwen3.8-27b"
        ));
        // 缺 id：回显用法，不产生副作用
        let eff = dispatch(&mut s, "/model deploy");
        assert!(eff.iter().any(|e| matches!(e, UiEffect::Render)));
    }

    #[test]
    fn test_dispatch_model_ollama_deploy() {
        let mut s = WorkbenchState::new("s1".into(), "m".into());
        let eff = dispatch(&mut s, "/model ollama deploy qwen3:8b --activate");
        assert!(matches!(
            eff.as_slice(),
            [UiEffect::ModelAction(ModelOp::OllamaDeploy(tag, true))] if tag == "qwen3:8b"
        ));
        let eff = dispatch(&mut s, "/model ollama deploy qwen3:8b");
        assert!(matches!(
            eff.as_slice(),
            [UiEffect::ModelAction(ModelOp::OllamaDeploy(tag, false))] if tag == "qwen3:8b"
        ));
        // 缺 tag / 非 deploy 动作：回显用法
        let eff = dispatch(&mut s, "/model ollama");
        assert!(eff.iter().any(|e| matches!(e, UiEffect::Render)));
        let eff = dispatch(&mut s, "/model ollama pull qwen3:8b");
        assert!(eff.iter().any(|e| matches!(e, UiEffect::Render)));
    }

    #[test]
    fn test_dispatch_model_activate() {
        let mut s = WorkbenchState::new("s1".into(), "m".into());
        let eff = dispatch(&mut s, "/model activate local-qwen3.8-27b");
        assert!(matches!(
            eff.as_slice(),
            [UiEffect::ModelAction(ModelOp::Activate(id))] if id == "local-qwen3.8-27b"
        ));
        let eff = dispatch(&mut s, "/model activate");
        assert!(eff.iter().any(|e| matches!(e, UiEffect::Render)));
    }

    #[test]
    fn test_dispatch_model_routing() {
        let mut s = WorkbenchState::new("s1".into(), "m".into());
        let eff = dispatch(&mut s, "/model routing");
        assert!(matches!(
            eff.as_slice(),
            [UiEffect::ModelAction(ModelOp::Routing(None))]
        ));
        let eff = dispatch(&mut s, "/model routing get");
        assert!(matches!(
            eff.as_slice(),
            [UiEffect::ModelAction(ModelOp::Routing(None))]
        ));
        let eff = dispatch(&mut s, "/model routing set omni");
        assert!(matches!(
            eff.as_slice(),
            [UiEffect::ModelAction(ModelOp::Routing(Some(m)))] if m == "omni"
        ));
        let eff = dispatch(&mut s, "/model routing bogus");
        assert!(eff.iter().any(|e| matches!(e, UiEffect::Render)));
    }

    #[test]
    fn test_dispatch_model_system() {
        let mut s = WorkbenchState::new("s1".into(), "m".into());
        let eff = dispatch(&mut s, "/model system");
        assert!(matches!(
            eff.as_slice(),
            [UiEffect::ModelAction(ModelOp::System)]
        ));
    }

    #[test]
    fn test_dispatch_deploy_opens_panel() {
        let mut s = WorkbenchState::new("s1".into(), "m".into());
        let eff = dispatch(&mut s, "/deploy");
        assert!(eff
            .iter()
            .any(|e| matches!(e, UiEffect::SwitchRailTab(RailTab::Deploy))));
    }

    #[test]
    fn test_dispatch_deploy_run_parses_target_and_flags() {
        let mut s = WorkbenchState::new("s1".into(), "m".into());
        let eff = dispatch(
            &mut s,
            "/deploy run ssh://deploy@host/opt/mgt --service bot --no-ssl",
        );
        match eff.last() {
            Some(UiEffect::DeployAction(DeployOp::Run {
                target,
                service,
                no_ssl,
            })) => {
                assert_eq!(target, "ssh://deploy@host/opt/mgt");
                assert_eq!(service.as_deref(), Some("bot"));
                assert!(no_ssl);
            }
            other => panic!("应为 DeployAction(Run)，实际 {:?}", other),
        }
    }

    #[test]
    fn test_dispatch_deploy_run_without_target_prompts() {
        let mut s = WorkbenchState::new("s1".into(), "m".into());
        let eff = dispatch(&mut s, "/deploy run");
        // 无目标：给出用法提示（Render），不应产生 DeployAction
        assert!(!eff.iter().any(|e| matches!(e, UiEffect::DeployAction(_))));
        assert!(s
            .chat
            .messages
            .iter()
            .any(|m| m.content.contains("用法：/deploy run")));
    }

    #[test]
    fn test_dispatch_collab_join() {
        let mut s = WorkbenchState::new("s1".into(), "m".into());
        let eff = dispatch(&mut s, "/collab join alice");
        match eff.last() {
            Some(UiEffect::CollabAction(CollabOp::Join(name))) => assert_eq!(name, "alice"),
            other => panic!("应为 CollabAction(Join)，实际 {:?}", other),
        }
    }

    #[test]
    fn test_dispatch_collab_send_and_leave() {
        let mut s = WorkbenchState::new("s1".into(), "m".into());
        let eff = dispatch(&mut s, "/collab send hello team");
        assert!(matches!(
            eff.last(),
            Some(UiEffect::CollabAction(CollabOp::Send(m))) if m == "hello team"
        ));
        let eff = dispatch(&mut s, "/collab leave");
        assert!(matches!(
            eff.last(),
            Some(UiEffect::CollabAction(CollabOp::Leave))
        ));
    }
}
