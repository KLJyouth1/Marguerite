//! 技能工具：让 LLM 在工具循环中列出 / 调用 / 创建技能
//!
//! - `list_skills`：枚举技能目录下所有可用技能（名称 + 描述 + 触发词）
//! - `use_skill`：加载技能 YAML，用传入变量渲染 prompt_template，返回渲染结果
//!   （LLM 拿到渲染后的专业提示后按其指引执行——技能本质是结构化专家 prompt）
//! - `create_skill`：把 name/description/prompt_template/triggers 写成新 YAML 文件

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::Result;
use serde_json::json;

use crate::agent::tool_cycle::ToolResult;
use crate::codeintel::CodeIntel;
use crate::mcp::registry::ToolRegistry;
use crate::security::skill_scan::{log_skill_block, SkillInstallScanner};
use crate::skills::invocation_policy::{
    classify, evaluate_reuse, ReuseDecision, ReuseEvidence, ReuseVerdict,
};
use crate::skills::loader::SkillLoader;

/// 解析技能目录：相对路径按 进程 cwd → 逐级上溯 → 可执行文件旁(打包 bundled) 顺序探测，
/// 仍不存在则回退到数据目录 `skills/`（首次自动创建）。与网关技能页同构。
pub fn resolve_skills_dir(configured: &str) -> PathBuf {
    let p = PathBuf::from(configured);
    if p.is_absolute() {
        if p.is_dir() {
            return p;
        }
    } else {
        if let Ok(cwd) = std::env::current_dir() {
            let direct = cwd.join(&p);
            if direct.is_dir() {
                return direct;
            }
            let mut base = cwd.as_path();
            for _ in 0..6 {
                match base.parent() {
                    Some(parent) => {
                        let candidate = parent.join(&p);
                        if candidate.is_dir() {
                            return candidate;
                        }
                        base = parent;
                    }
                    None => break,
                }
            }
        }
        // 打包/便携场景：技能目录可能位于可执行文件旁（`<app>/skills` 或 `<app>/bin/skills`），
        // 与启动 cwd 无关，确保「开箱即用」与「双击 exe 技能页不为空」。
        if let Ok(exe) = std::env::current_exe() {
            if let Some(exe_dir) = exe.parent() {
                let bundled = exe_dir.join(&p);
                if bundled.is_dir() {
                    return bundled;
                }
                if let Some(app_dir) = exe_dir.parent() {
                    let sibling = app_dir.join(&p);
                    if sibling.is_dir() {
                        return sibling;
                    }
                }
            }
        }
    }
    let fallback = crate::persistence::config::Config::data_dir().join("skills");
    let _ = std::fs::create_dir_all(&fallback);
    fallback
}

/// 随包（发行版内置）技能根的候选相对路径。
///
/// - 开发树：`gui/src-tauri/resources/pyengine/src/opensquilla/skills`
///   （`bundled/` 102 个 + `exp/` 24 个 `SKILL.md`）
/// - 打包树：Tauri 资源目录挂在 exe 旁，相对路径缩短为 `resources/pyengine/...`
const SHIPPED_SKILLS_REL: [&str; 2] = [
    "gui/src-tauri/resources/pyengine/src/opensquilla/skills",
    "resources/pyengine/src/opensquilla/skills",
];

/// 向上探测的最大层数（cwd / exe 各探测一次）
const SHIPPED_PROBE_DEPTH: usize = 6;

/// 查找随包技能根（pyengine OpenSquilla skills）。
///
/// 与 [`resolve_skills_dir`] 的差异：这里**只读**，不创建目录、不回退数据目录；
/// 找不到就返回 `None`（诚实缺失，不编造路径）。
pub fn resolve_shipped_skills_dir() -> Option<PathBuf> {
    let mut starts: Vec<PathBuf> = Vec::new();
    if let Ok(cwd) = std::env::current_dir() {
        starts.push(cwd);
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            starts.push(dir.to_path_buf());
        }
    }
    for start in starts {
        let mut base = Some(start.as_path());
        for _ in 0..=SHIPPED_PROBE_DEPTH {
            let Some(dir) = base else { break };
            for rel in SHIPPED_SKILLS_REL {
                let candidate = dir.join(rel);
                if candidate.is_dir() {
                    return Some(candidate);
                }
            }
            base = dir.parent();
        }
    }
    None
}

/// 构造「主根 + 随包只读根」的技能加载器。
///
/// 模型可见面（`list_skills` / `search_skills` / `use_skill` 与提示里的技能索引）
/// 统一走这一个口径；写入 / 启停 / 删除仍只落在主根，随包技能不会被改名或删除。
pub fn skill_loader_for(primary: &Path) -> SkillLoader {
    let extras: Vec<PathBuf> = resolve_shipped_skills_dir()
        .filter(|p| p.as_path() != primary)
        .into_iter()
        .collect();
    SkillLoader::new(primary).with_extra_roots(extras)
}

fn ok(data: String) -> Result<ToolResult> {
    Ok(ToolResult::Success {
        data,
        metadata: HashMap::new(),
    })
}

fn err(message: String, code: &str) -> Result<ToolResult> {
    Ok(ToolResult::Error {
        message,
        code: code.to_string(),
    })
}

/// 前置检查的清单归属：显式 `workspace` 优先，否则当前目录。
/// （工具参数是字符串映射，没有会话上下文；缺省值与 `code.reuse.*` RPC 一致。）
fn reuse_workspace(args: &HashMap<String, String>) -> PathBuf {
    args.get("workspace")
        .map(|w| w.trim())
        .filter(|w| !w.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from("."))
}

fn reuse_decision(args: &HashMap<String, String>) -> Option<ReuseDecision> {
    match args
        .get("reuse_decision")
        .map(|s| s.trim().to_ascii_lowercase())
        .as_deref()
    {
        Some("reuse") => Some(ReuseDecision::Reuse),
        Some("new") => Some(ReuseDecision::New),
        _ => None,
    }
}

fn reuse_user_requested(args: &HashMap<String, String>) -> bool {
    args.get("reuse_user_request")
        .map(|s| matches!(s.trim().to_ascii_lowercase().as_str(), "true" | "1" | "yes"))
        .unwrap_or(false)
}

/// 注册全部技能相关工具到工具注册表
pub fn register_skill_tools(registry: &mut ToolRegistry, skills_dir: PathBuf) {
    let dir = Arc::new(skills_dir);

    // list_skills
    {
        let dir = dir.clone();
        registry.register_local(crate::tools::make_local_tool(
            "list_skills",
            "列出所有可用技能（专业 prompt 模板）。返回名称、描述、触发词。无参数。",
            json!({"type":"object","properties":{}}),
            Arc::new(move |_args| {
                let dir = dir.clone();
                Box::pin(async move {
                    // PY-04：优先消费侧车只读清单 `skills.bundled.list`，让工具面与
                    // 技能页同源。任何不可用都必须回落本地扫描并**标注来源**，
                    // 绝不静默返回空清单（空清单会被模型读成「没有技能」）。
                    let mut sidecar_note: Option<String> = None;
                    let mut sidecar_skills: Vec<(String, String, Vec<String>)> = Vec::new();
                    match crate::gateway::server::py_client() {
                        None => sidecar_note = Some("侧车不可用：无客户端".to_string()),
                        Some(client) => {
                            match client.call("skills.bundled.list", json!({})).await {
                                Err(e) => {
                                    sidecar_note =
                                        Some(format!("侧车调用失败：{}", e.message));
                                }
                                Ok(v) => {
                                    if v.get("loader_available").and_then(|b| b.as_bool())
                                        == Some(true)
                                    {
                                        if let Some(arr) =
                                            v.get("skills").and_then(|s| s.as_array())
                                        {
                                            for s in arr {
                                                let name = s
                                                    .get("name")
                                                    .and_then(|x| x.as_str())
                                                    .unwrap_or("")
                                                    .trim()
                                                    .to_string();
                                                if name.is_empty() {
                                                    continue;
                                                }
                                                sidecar_skills.push((
                                                    name,
                                                    s.get("description")
                                                        .and_then(|x| x.as_str())
                                                        .unwrap_or("")
                                                        .to_string(),
                                                    s.get("triggers")
                                                        .and_then(|t| t.as_array())
                                                        .map(|a| {
                                                            a.iter()
                                                                .filter_map(|x| {
                                                                    x.as_str().map(str::to_string)
                                                                })
                                                                .collect()
                                                        })
                                                        .unwrap_or_default(),
                                                ));
                                            }
                                        }
                                    } else {
                                        sidecar_note = Some(
                                            "侧车技能加载器不可用（loader_available=false）"
                                                .to_string(),
                                        );
                                    }
                                }
                            }
                        }
                    }

                    if sidecar_note.is_none() && sidecar_skills.is_empty() {
                        // 侧车在线且 loader 可用，但 bundled 层确实为空：也要写明，
                        // 免得「本地扫描」被误解成侧车没响应。
                        sidecar_note = Some("侧车清单为空".to_string());
                    }

                    let loader = skill_loader_for(dir.as_path());
                    match loader.scan_index() {
                        Ok(scan) => {
                            let local = scan.skills;
                            let mut lines: Vec<String> = Vec::new();
                            let mut seen: std::collections::HashSet<String> =
                                std::collections::HashSet::new();
                            for (name, desc, triggers) in &sidecar_skills {
                                seen.insert(name.clone());
                                lines.push(format!(
                                    "- {name}: {desc}\n  触发词: {}",
                                    if triggers.is_empty() {
                                        "（无）".to_string()
                                    } else {
                                        triggers.join(", ")
                                    }
                                ));
                            }
                            let mut local_extra = 0usize;
                            for s in &local {
                                if !seen.insert(s.name.clone()) {
                                    continue;
                                }
                                local_extra += 1;
                                lines.push(format!(
                                    "- {} (v{}): {}\n  触发词: {}",
                                    s.name,
                                    s.version,
                                    s.description,
                                    if s.intent.is_empty() {
                                        "（无）".to_string()
                                    } else {
                                        s.intent.join(", ")
                                    }
                                ));
                            }
                            let total = sidecar_skills.len() + local_extra;
                            if total == 0 {
                                return ok(format!(
                                    "当前无可用技能（来源: 本地扫描；{}）。可用 create_skill 创建。",
                                    sidecar_note.unwrap_or_else(|| "侧车在线但清单为空".to_string())
                                ));
                            }
                            let source = if sidecar_skills.is_empty() {
                                format!(
                                    "本地扫描（{}）",
                                    sidecar_note.unwrap_or_else(|| "侧车在线但清单为空".to_string())
                                )
                            } else if local_extra == 0 {
                                "侧车 skills.bundled.list".to_string()
                            } else {
                                format!(
                                    "侧车 skills.bundled.list（bundled={}）+ 本地扫描（其他={}）",
                                    sidecar_skills.len(),
                                    local_extra
                                )
                            };
                            ok(format!(
                                "可用技能（{}个，来源: {}）:\n{}",
                                total,
                                source,
                                lines.join("\n")
                            ))
                        }
                        Err(e) => err(format!("加载技能列表失败: {e}"), "SKILL_LOAD_ERROR"),
                    }
                })
            }),
        ));
    }

    // use_skill
    {
        let dir = dir.clone();
        registry.register_local(crate::tools::make_local_tool(
            "use_skill",
            "调用指定技能：加载技能的专家 prompt 模板并用变量渲染，返回专业指引供你遵循执行。\
             参数: name(必填), 以及模板中用到的变量(如 text/query/language 等，作为额外字符串参数传入)。\
             UI 生成/新建组件类技能必须先调用 reuse_search（或 code.reuse.search）：\
             查空才允许新建；有命中时须传 reuse_decision=reuse，或 reuse_decision=new + reuse_reason，\
             且仅当用户明确要求新造时传 reuse_user_request=true。裁决会写入 code.reuse.decisions 审计。",
            json!({"type":"object","properties":{
                "name":{"type":"string","description":"技能名称，如 commit/fix/explain/refactor"},
                "text":{"type":"string","description":"技能要处理的文本/内容（多数技能的主输入）"},
                "query":{"type":"string","description":"查询/问题（部分技能使用）"},
                "language":{"type":"string","description":"语言（可选）"},
                "workspace":{"type":"string","description":"工作区根（前置检查检索的清单归属；缺省当前目录）"},
                "reuse_decision":{"type":"string","description":"复用裁决: reuse(复用已有) | new(新建)"},
                "reuse_reason":{"type":"string","description":"新建理由（reuse_decision=new 时必填）"},
                "reuse_user_request":{"type":"string","description":"用户是否明确要求新造: true | false"}
            },"required":["name"]}),
            Arc::new(move |args| {
                let dir = dir.clone();
                Box::pin(async move {
                    let name = match args.get("name") {
                        Some(n) if !n.trim().is_empty() => n.trim().to_string(),
                        _ => return err("use_skill 需要非空 name 参数".into(), "INVALID_PARAMS"),
                    };
                    let loader = skill_loader_for(dir.as_path());
                    let skill = match loader.load(&name) {
                        Ok(s) => s,
                        Err(e) => return err(format!("技能 '{name}' 不存在或加载失败: {e}"), "SKILL_NOT_FOUND"),
                    };

                    // 复用前置检查：只对 UI 生成/新建组件类技能生效；其余技能逐字节不变。
                    let mut gate_note = String::new();
                    if classify(&skill.name, &skill.description, &skill.intent)
                        == crate::skills::invocation_policy::SkillClass::UiGeneration
                    {
                        let workspace = reuse_workspace(args);
                        let snapshot = match CodeIntel::reuse_snapshot(&workspace) {
                            Ok(s) => s,
                            Err(e) => {
                                return err(
                                    format!("复用清单不可用，无法完成前置检查（拒绝跳过）: {e}"),
                                    "REUSE_CATALOG_UNAVAILABLE",
                                )
                            }
                        };
                        let evidence = snapshot.latest_search.as_ref().map(|hit| ReuseEvidence {
                            query: hit.query.clone(),
                            keywords: hit.keywords.clone(),
                            hit_count: hit.hit_count,
                            top_hits: hit.top_hits.clone(),
                        });
                        let verdict = evaluate_reuse(
                            crate::skills::invocation_policy::SkillClass::UiGeneration,
                            snapshot.entries_total,
                            evidence.as_ref(),
                            reuse_decision(args),
                            args.get("reuse_reason").map(String::as_str),
                            reuse_user_requested(args),
                        );
                        let (decision, exemption, reason) = verdict.audit_fields();
                        if let Err(e) = CodeIntel::reuse_record_decision(
                            &workspace,
                            &skill.name,
                            decision,
                            exemption,
                            &reason,
                            snapshot.latest_search.as_ref(),
                        ) {
                            return err(
                                format!("复用前置检查无法留痕（拒绝无审计执行）: {e}"),
                                "REUSE_AUDIT_UNAVAILABLE",
                            );
                        }
                        match verdict {
                            ReuseVerdict::Blocked { code, message } => return err(message, code),
                            ReuseVerdict::Allowed {
                                mode,
                                exemption,
                                detail,
                            } => {
                                gate_note = format!(
                                    "【复用前置检查】{detail}（mode={mode}, exemption={exemption}）\n"
                                );
                            }
                            ReuseVerdict::NotRequired => {}
                        }
                    }

                    // 渲染 prompt_template：{{var}} 替换为 args 中的值
                    let mut rendered = skill.prompt_template.clone();
                    for (k, v) in args {
                        let placeholder = format!("{{{{{k}}}}}");
                        rendered = rendered.replace(&placeholder, v);
                    }
                    ok(format!(
                        "{gate_note}【技能: {} v{}】\n{}\n\n请严格遵循以上技能指引完成任务。",
                        skill.name, skill.version, rendered
                    ))
                })
            }),
        ));
    }

    // reuse_search：复用清单检索（UI 生成类技能的前置条件；检索即审计）
    {
        registry.register_local(crate::tools::make_local_tool(
            "reuse_search",
            "检索复用清单（Vue 组件名/props/事件、样式 token、Rust 公共函数与 trait、RPC 方法名）。\
             UI 生成/新建组件类技能的 use_skill 前置条件：先查，查空才允许新建；有命中默认复用。\
             每次检索都会把关键词与命中结果写入审计。参数: query(必填), kind(可选: component/token/function/trait/rpc), limit(可选), workspace(可选)。",
            json!({"type":"object","properties":{
                "query":{"type":"string","description":"检索关键词，如 Button / --bg-surface / load_config / codeintel.search"},
                "kind":{"type":"string","description":"可选种类过滤: component | token | function | trait | rpc"},
                "limit":{"type":"integer","description":"返回条数，默认 10，最大 50"},
                "workspace":{"type":"string","description":"工作区根；缺省当前目录"}
            },"required":["query"]}),
            Arc::new(move |args| {
                Box::pin(async move {
                    let query = match args.get("query") {
                        Some(q) if !q.trim().is_empty() => q.trim().to_string(),
                        _ => return err("reuse_search 需要非空 query".into(), "INVALID_PARAMS"),
                    };
                    let kind = args
                        .get("kind")
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty());
                    let limit = args
                        .get("limit")
                        .and_then(|v| v.parse::<u64>().ok())
                        .map(|n| n.clamp(1, 50) as usize)
                        .unwrap_or(10);
                    let workspace = reuse_workspace(args);
                    match CodeIntel::reuse_search(&workspace, &query, kind.as_deref(), limit) {
                        Ok(items) if items.is_empty() => ok(format!(
                            "复用清单命中 0 条（关键词 [{query}]，检索已留痕）。确认确无同类实现后可新建；\
                             use_skill 时按需传 reuse_decision=new。"
                        )),
                        Ok(items) => {
                            let lines: Vec<String> = items
                                .iter()
                                .map(|item| {
                                    format!(
                                        "- [{}] {} — {}:{} (refs={}) {}",
                                        item.kind,
                                        item.name,
                                        item.path,
                                        item.line,
                                        item.refs,
                                        item.signature
                                    )
                                })
                                .collect();
                            ok(format!(
                                "复用清单命中 {} 条（关键词 [{query}]，检索已留痕）。默认复用已有实现；\
                                 确需新建时 use_skill 须传 reason，且仅用户明确要求时传 reuse_user_request=true：\n{}",
                                items.len(),
                                lines.join("\n")
                            ))
                        }
                        Err(e) => err(format!("复用清单检索失败: {e}"), "REUSE_SEARCH_ERROR"),
                    }
                })
            }),
        ));
    }

    // create_skill
    {
        let dir = dir.clone();
        registry.register_local(crate::tools::make_local_tool(
            "create_skill",
            "创建新技能（YAML prompt 模板文件）。参数: name(必填,英文标识), description(必填), prompt_template(必填,可用 {{text}} 等变量), triggers(可选,逗号分隔触发词)。",
            json!({"type":"object","properties":{
                "name":{"type":"string","description":"技能英文标识，如 my-skill"},
                "description":{"type":"string","description":"技能描述"},
                "prompt_template":{"type":"string","description":"技能 prompt 模板，可用 {{text}} 等占位符"},
                "triggers":{"type":"string","description":"逗号分隔的触发词"}
            },"required":["name","description","prompt_template"]}),
            Arc::new(move |args| {
                let dir = dir.clone();
                Box::pin(async move {
                    let name = match args.get("name") {
                        Some(n) if !n.trim().is_empty() => {
                            match crate::skills::loader::slugify_skill_name(n.trim()) {
                                Ok(n) => n,
                                Err(e) => return err(format!("技能名不合法: {e}"), "INVALID_PARAMS"),
                            }
                        }
                        _ => return err("create_skill 需要非空 name".into(), "INVALID_PARAMS"),
                    };
                    let description = args.get("description").cloned().unwrap_or_default();
                    let template = args.get("prompt_template").cloned().unwrap_or_default();
                    if description.is_empty() || template.is_empty() {
                        return err("description 和 prompt_template 不可为空".into(), "INVALID_PARAMS");
                    }
                    let triggers = args.get("triggers").cloned().unwrap_or_default();
                    let trigger_list: Vec<String> = triggers
                        .split(',')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect();

                    if let Err(e) = std::fs::create_dir_all(dir.as_path()) {
                        return err(format!("创建技能目录失败: {e}"), "IO_ERROR");
                    }
                    let path = dir.as_path().join(format!("{name}.yaml"));
                    if path.exists() {
                        return err(format!("技能 '{name}' 已存在: {}", path.display()), "SKILL_EXISTS");
                    }
                    let content = render_create_skill_yaml(&name, &description, &template, &trigger_list);
                    // 落盘前 L2 恶意扫描（与 SkillLoader::install_yaml 同源同标准）
                    let verdict = SkillInstallScanner::new().scan(&content);
                    if verdict.blocked {
                        log_skill_block("tool_create", &name, Some(path.as_path()), &verdict);
                        return err(
                            format!(
                                "技能内容被安全层拒绝（{}）：{}",
                                verdict.code(),
                                verdict.reason
                            ),
                            crate::security::skill_scan::SKILL_MALWARE_BLOCKED,
                        );
                    }
                    match std::fs::write(&path, content) {
                        Ok(()) => ok(format!("技能 '{name}' 已创建: {}", path.display())),
                        Err(e) => err(format!("写入技能文件失败: {e}"), "IO_ERROR"),
                    }
                })
            }),
        ));
    }

    // search_skills：按关键词在全部技能里检索（技能多到记不住名字时的入口）
    {
        let dir = dir.clone();
        registry.register_local(crate::tools::make_local_tool(
            "search_skills",
            "按关键词检索全部技能（匹配名称/描述/正文），返回技能名、描述与命中片段。\
             当你不确定该用哪个技能，或技能列表很长时，先 search_skills 定位，再用 use_skill 加载完整流程。\
             参数: query(必填), limit(可选,默认 5)。",
            json!({"type":"object","properties":{
                "query":{"type":"string","description":"关键词，如「规则」「设计稿转代码」「会议纪要」"},
                "limit":{"type":"integer","description":"返回条数，默认 5，最大 20"}
            },"required":["query"]}),
            Arc::new(move |args| {
                let dir = dir.clone();
                Box::pin(async move {
                    let query = match args.get("query") {
                        Some(q) if !q.trim().is_empty() => q.trim().to_lowercase(),
                        _ => return err("search_skills 需要非空 query".into(), "INVALID_PARAMS"),
                    };
                    let limit = args
                        .get("limit")
                        .and_then(|v| v.parse::<u64>().ok())
                        .map(|n| n.clamp(1, 20) as usize)
                        .unwrap_or(5);
                    let loader = skill_loader_for(dir.as_path());
                    let scan = match loader.scan_index() {
                        Ok(s) => s,
                        Err(e) => return err(format!("扫描技能目录失败: {e}"), "SKILL_SCAN_ERROR"),
                    };
                    // 打分：名称命中 3 分，描述 2 分，正文 1 分；同分按名称排序保证确定性。
                    let mut hits: Vec<(u8, String, String, String)> = Vec::new();
                    for skill in &scan.skills {
                        let name = skill.name.to_lowercase();
                        let desc = skill.description.to_lowercase();
                        let body = skill.prompt_template.to_lowercase();
                        let score = if name.contains(&query) {
                            3
                        } else if desc.contains(&query) {
                            2
                        } else if body.contains(&query) {
                            1
                        } else {
                            continue;
                        };
                        // 片段取正文里第一处命中的那一行（截断），没有就给描述。
                        let snippet = skill
                            .prompt_template
                            .lines()
                            .find(|l| l.to_lowercase().contains(&query))
                            .map(|l| l.trim().chars().take(160).collect::<String>())
                            .unwrap_or_else(|| skill.description.chars().take(160).collect());
                        hits.push((score, skill.name.clone(), skill.description.clone(), snippet));
                    }
                    if hits.is_empty() {
                        return ok(format!(
                            "没有匹配「{query}」的技能（已扫描 {} 个）。可换关键词，或用 list_skills 查看全部。",
                            scan.skills.len()
                        ));
                    }
                    hits.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
                    let total = hits.len();
                    let lines: Vec<String> = hits
                        .into_iter()
                        .take(limit)
                        .map(|(score, name, desc, snippet)| {
                            let why = match score {
                                3 => "名称命中",
                                2 => "描述命中",
                                _ => "正文命中",
                            };
                            format!("- {name}（{why}）：{desc}\n  片段：{snippet}")
                        })
                        .collect();
                    ok(format!(
                        "命中 {total} 个技能，返回前 {} 个。用 use_skill(name=...) 加载完整流程：\n{}",
                        lines.len(),
                        lines.join("\n")
                    ))
                })
            }),
        ));
    }

    // kb_search：检索本地知识库
    {
        registry.register_local(crate::tools::make_local_tool(
            "kb_search",
            "检索本地知识库（BM25全文检索）。当用户询问之前对话内容、已灌入的文档、项目资料时使用。参数: query(必填), top_k(可选,默认5)。",
            json!({"type":"object","properties":{
                "query":{"type":"string","description":"检索查询词"},
                "top_k":{"type":"integer","description":"返回结果数，默认5"}
            },"required":["query"]}),
            Arc::new(move |args| {
                Box::pin(async move {
                    let query = match args.get("query") {
                        Some(q) if !q.trim().is_empty() => q.clone(),
                        _ => return err("kb_search 需要非空 query".into(), "INVALID_PARAMS"),
                    };
                    let top_k = args.get("top_k").and_then(|v| v.parse::<u64>().ok()).unwrap_or(5) as usize;
                    let result = crate::kb::gateway::search(&json!({"query": query, "topK": top_k}));
                    match result.get("items").and_then(|v| v.as_array()) {
                        Some(items) if !items.is_empty() => {
                            let lines: Vec<String> = items.iter().enumerate().map(|(i, item)| {
                                let title = item.get("title").and_then(|v| v.as_str()).unwrap_or("");
                                let chunk = item.get("chunk").and_then(|v| v.as_str()).unwrap_or("");
                                let score = item.get("score").and_then(|v| v.as_f64()).unwrap_or(0.0);
                                let citation = item.get("citation").and_then(|v| v.as_str()).unwrap_or("");
                                let source_path = item.get("source_path").and_then(|v| v.as_str()).unwrap_or("");
                                let source = if source_path.is_empty() {
                                    citation.to_string()
                                } else {
                                    format!("{citation} · {source_path}")
                                };
                                format!("[S{}] [{}] (相关度:{:.0}) {}\n  引用: {}", i+1, title, score*100.0, chunk, source)
                            }).collect();
                            ok(format!("知识库检索结果（{}条；回答引用时请保留对应的 [Sx] 标号）:\n{}", items.len(), lines.join("\n---\n")))
                        }
                        _ => ok("知识库中未找到相关内容。可用 kb_ingest 灌入文档。".into()),
                    }
                })
            }),
        ));
    }

    // kb_ingest：灌入文档到知识库
    {
        registry.register_local(crate::tools::make_local_tool(
            "kb_ingest",
            "向本地知识库灌入文档（标题+正文），之后可用 kb_search 检索。参数: title(必填), text(必填)。",
            json!({"type":"object","properties":{
                "title":{"type":"string","description":"文档标题"},
                "text":{"type":"string","description":"文档正文"}
            },"required":["title","text"]}),
            Arc::new(move |args| {
                Box::pin(async move {
                    let title = match args.get("title") {
                        Some(t) if !t.trim().is_empty() => t.clone(),
                        _ => return err("kb_ingest 需要非空 title".into(), "INVALID_PARAMS"),
                    };
                    let text = match args.get("text") {
                        Some(t) if !t.trim().is_empty() => t.clone(),
                        _ => return err("kb_ingest 需要非空 text".into(), "INVALID_PARAMS"),
                    };
                    let result = crate::kb::gateway::ingest(&json!({"title": title, "text": text}));
                    if !result.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) {
                        return err(result.get("error").and_then(|v| v.as_str()).unwrap_or("灌入失败").to_string(), "KB_INGEST_ERROR");
                    }
                    let documents = result.get("documents").and_then(|v| v.as_u64()).unwrap_or(0);
                    let chunks = result.get("chunks").and_then(|v| v.as_u64()).unwrap_or(0);
                    if result.get("ingested").and_then(|v| v.as_bool()).unwrap_or(false) {
                        ok(format!("文档已灌入知识库（总计{documents}篇，{chunks}个分块）"))
                    } else if result.get("duplicate").and_then(|v| v.as_bool()).unwrap_or(false) {
                        let doc_id = result.get("doc_id").and_then(|v| v.as_str()).unwrap_or("未知");
                        ok(format!("未新增：知识库已有重复文档 {doc_id}（总计{documents}篇，{chunks}个分块）"))
                    } else if result.get("rejectedByDenoiser").and_then(|v| v.as_bool()).unwrap_or(false) {
                        ok("未新增：正文被去噪关卡拒绝，未写入知识库索引。".into())
                    } else {
                        ok("未新增：摄取关卡未产生新文档。".into())
                    }
                })
            }),
        ));
    }
}

/// 渲染 `create_skill` 产出的技能 YAML 内容。
///
/// 抽成纯函数以便落盘前安全扫描与单测复用——`create_skill` 与
/// `SkillLoader::install_yaml` 共用同一套 L2 恶意扫描标准。
///
/// 所有用户可控字段都经 [`crate::skills::loader::yaml_quote`] 转义：
/// 描述/触发词里的换行、`:`、`#` 否则会改变 YAML 结构甚至注入额外字段。
pub(crate) fn render_create_skill_yaml(
    name: &str,
    description: &str,
    prompt_template: &str,
    triggers: &[String],
) -> String {
    let triggers_yaml = triggers
        .iter()
        .map(|t| format!("  - {}", crate::skills::loader::yaml_quote(t)))
        .collect::<Vec<_>>()
        .join("\n");
    format!(
        "name: {name}\ndescription: {}\nversion: \"1.0.0\"\nauthor: marguerite-agent\nintent:\n{triggers_yaml}\ntools: []\nprompt_template: |\n{}\n",
        crate::skills::loader::yaml_quote(description),
        prompt_template
            .lines()
            .map(|l| format!("  {l}"))
            .collect::<Vec<_>>()
            .join("\n")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 良性技能 YAML 渲染正确且通过安全扫描。
    #[test]
    fn render_create_skill_yaml_benign_and_passes_scan() {
        let content = render_create_skill_yaml(
            "my-skill",
            "求和技能",
            "请对给定数字求和并返回结果。",
            &["sum".into()],
        );
        assert!(content.contains("name: my-skill"));
        assert!(content.contains("prompt_template:"));
        assert!(content.contains("  - \"sum\""));
        // 结构字段必须可被 YAML 解析器还原，而不是靠肉眼拼字符串
        let parsed: serde_yaml::Value = serde_yaml::from_str(&content).unwrap();
        assert_eq!(parsed["description"].as_str().unwrap(), "求和技能");
        assert_eq!(parsed["intent"][0].as_str().unwrap(), "sum");
        let v = crate::security::skill_scan::SkillInstallScanner::new().scan(&content);
        assert!(v.is_allowed(), "良性技能内容应放行: {:?}", v.reason);
    }

    /// 随包技能面统一：pyengine `opensquilla/skills` 下真实存在的技能，
    /// `list_skills` 与加载路径都必须命中（此前只扫单根，模型完全看不到）。
    ///
    /// 样本每次运行随机挑选（`RandomState` 随机键排序取前 3），
    /// 断言对任意 3 个当前不可见技能都成立，避免固定样本掩盖回归。
    #[tokio::test]
    async fn bundled_skills_are_listed_and_loadable() {
        use std::collections::hash_map::RandomState;
        use std::collections::HashSet;
        use std::hash::BuildHasher;

        let primary = resolve_skills_dir("skills");
        let shipped = resolve_shipped_skills_dir().expect(
            "仓库内应存在随包技能根 gui/src-tauri/resources/pyengine/src/opensquilla/skills",
        );
        assert_ne!(primary, shipped, "主根与随包根不应是同一目录");

        let primary_scan = SkillLoader::new(&primary).scan_index().unwrap();
        let primary_names: HashSet<String> =
            primary_scan.skills.iter().map(|s| s.name.clone()).collect();
        let shipped_scan = SkillLoader::new(&shipped).scan_index().unwrap();
        assert!(
            shipped_scan.skills.len() >= 100,
            "随包技能根应至少有 100 个技能，实际 {}",
            shipped_scan.skills.len()
        );

        // 「当前不可见」= 只扫主根时看不到；排除已被停用的名字（停用是显式状态）。
        let plain = SkillLoader::new(&primary);
        let mut invisible: Vec<String> = shipped_scan
            .skills
            .iter()
            .map(|s| s.name.clone())
            .filter(|n| !primary_names.contains(n) && !plain.is_disabled(n))
            .collect();
        invisible.sort();
        assert!(
            invisible.len() >= 3,
            "至少应有 3 个随包技能当前不可见，实际 {}",
            invisible.len()
        );

        let state = RandomState::new();
        let mut ranked: Vec<(u64, String)> = invisible
            .into_iter()
            .map(|n| (state.hash_one(&n), n))
            .collect();
        ranked.sort();
        let picked: Vec<String> = ranked.into_iter().take(3).map(|(_, n)| n).collect();

        // list_skills 的工具口径
        let mut registry = ToolRegistry::new();
        register_skill_tools(&mut registry, primary.clone());
        let listed = registry
            .execute_local_tool("list_skills", &HashMap::new())
            .await
            .unwrap();
        let data = match listed {
            ToolResult::Success { data, .. } => data,
            other => panic!("list_skills 应成功: {other:?}"),
        };

        for name in &picked {
            // 负控：只扫主根时这些技能确实不存在（证明修复前不可见）。
            assert!(
                plain.load(name).is_err(),
                "负控失败：单根加载器不应能看到随包技能 {name}"
            );

            // 正控：统一口径的加载器能命中，且拿到非空正文。
            let loaded = skill_loader_for(&primary)
                .load(name)
                .unwrap_or_else(|e| panic!("随包技能 {name} 应可加载: {e}"));
            assert_eq!(loaded.name, *name, "加载到的技能名必须与请求一致");
            assert!(
                !loaded.prompt_template.trim().is_empty(),
                "技能 {name} 的正文不应为空"
            );
            assert!(
                data.contains(name.as_str()),
                "list_skills 必须列出随包技能 {name}"
            );
        }
    }

    /// resolve_skills_dir：绝对存在的目录原样返回（回归守卫，不触真实数据目录）。
    #[test]
    fn resolve_skills_dir_returns_absolute_existing_dir() {
        let base =
            std::env::temp_dir().join(format!("marguerite-skills-abs-{}", std::process::id()));
        let skills = base.join("skills");
        std::fs::create_dir_all(&skills).unwrap();
        let resolved = resolve_skills_dir(skills.to_str().unwrap());
        assert_eq!(resolved, skills);
        let _ = std::fs::remove_dir_all(&base);
    }

    /// PY-04：侧车不可用时，`list_skills` 必须回落本地扫描并写明来源；
    /// 返回空清单或隐去来源都算回归（模型会把空清单读成「没有技能」）。
    #[tokio::test]
    async fn list_skills_falls_back_with_explicit_source_when_sidecar_unavailable() {
        let base =
            std::env::temp_dir().join(format!("mgt-list-skills-src-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&base).unwrap();
        std::fs::write(
            base.join("alpha.yaml"),
            "name: alpha\ndescription: 侧车不可用时的本地技能\nversion: \"1.0.0\"\nauthor: test\nintent:\n  - alpha\ntools: []\nprompt_template: |\n  你好 {{text}}\n",
        )
        .unwrap();
        let mut registry = ToolRegistry::new();
        register_skill_tools(&mut registry, base.clone());
        let listed = registry
            .execute_local_tool("list_skills", &HashMap::new())
            .await
            .unwrap();
        let data = match listed {
            ToolResult::Success { data, .. } => data,
            other => panic!("list_skills 应成功: {other:?}"),
        };
        assert!(data.contains("来源: "), "输出必须标注来源: {data}");
        assert!(
            !data.contains("当前无可用技能"),
            "本地技能不得因侧车不可用被判成「没有技能」: {data}"
        );
        assert!(data.contains("alpha"), "本地技能必须可见: {data}");
        if crate::gateway::server::py_client().is_none() {
            assert!(data.contains("来源: 本地扫描"), "必须写明回落来源: {data}");
            assert!(
                data.contains("侧车不可用"),
                "必须说明侧车为何不可用: {data}"
            );
        }
        let _ = std::fs::remove_dir_all(&base);
    }

    /// create_skill 路径：prompt_template 内嵌 eval → 落盘前必须被安全层拒绝。
    #[test]
    fn create_skill_malicious_template_blocked_by_scan() {
        let evil_tpl = "result = eval(user_input)\nreturn result";
        let content = render_create_skill_yaml("evil", "x", evil_tpl, &[]);
        let v = crate::security::skill_scan::SkillInstallScanner::new().scan(&content);
        assert!(v.blocked, "含 eval 的 create_skill 内容应被拒绝");
        assert_eq!(v.code(), crate::security::skill_scan::SKILL_MALWARE_BLOCKED);
    }

    #[tokio::test]
    async fn kb_search_injects_stable_citations_into_tool_context() {
        let skills_dir =
            std::env::temp_dir().join(format!("mgt-kb-tool-cite-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&skills_dir).unwrap();
        let mut registry = ToolRegistry::new();
        register_skill_tools(&mut registry, skills_dir.clone());
        let title = format!("citation-{}", uuid::Uuid::new_v4());
        let token = format!("zqxv{}", uuid::Uuid::new_v4().simple());
        let mut ingest_args = HashMap::new();
        ingest_args.insert("title".to_string(), title);
        ingest_args.insert(
            "text".to_string(),
            format!(
                "Knowledge retrieval preserves source identity for audits. Unique marker {token}."
            ),
        );
        let ingested = registry
            .execute_local_tool("kb_ingest", &ingest_args)
            .await
            .unwrap();
        assert!(
            matches!(ingested, ToolResult::Success { .. }),
            "{ingested:?}"
        );

        let mut search_args = HashMap::new();
        search_args.insert("query".to_string(), token);
        let searched = registry
            .execute_local_tool("kb_search", &search_args)
            .await
            .unwrap();
        match searched {
            ToolResult::Success { data, .. } => {
                assert!(
                    data.contains("[S1]"),
                    "工具上下文必须含稳定引用标号: {data}"
                );
                assert!(
                    data.contains("kb://doc_"),
                    "工具上下文必须含 KB 回链: {data}"
                );
                assert!(
                    data.contains("/chunk/0"),
                    "工具上下文必须含 chunk 位置: {data}"
                );
            }
            other => panic!("kb_search 应成功: {other:?}"),
        }
        let _ = std::fs::remove_dir_all(&skills_dir);
    }

    #[tokio::test]
    async fn duplicate_kb_ingest_does_not_claim_a_new_document_was_ingested() {
        let skills_dir =
            std::env::temp_dir().join(format!("mgt-kb-tool-dup-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&skills_dir).unwrap();
        let mut registry = ToolRegistry::new();
        register_skill_tools(&mut registry, skills_dir.clone());
        let mut args = HashMap::new();
        args.insert(
            "title".to_string(),
            format!("duplicate-{}", uuid::Uuid::new_v4()),
        );
        args.insert(
            "text".to_string(),
            "Duplicate ingestion reports the existing document instead of claiming a new index entry.".to_string(),
        );
        let first = registry
            .execute_local_tool("kb_ingest", &args)
            .await
            .unwrap();
        assert!(matches!(first, ToolResult::Success { .. }), "{first:?}");
        let second = registry
            .execute_local_tool("kb_ingest", &args)
            .await
            .unwrap();
        match second {
            ToolResult::Success { data, .. } => {
                assert!(data.contains("未新增"), "重复摄取必须说明未新增: {data}");
                assert!(data.contains("重复"), "重复摄取必须说明原因: {data}");
                assert!(!data.contains("文档已灌入知识库"), "不得谎报新增: {data}");
            }
            other => panic!("重复摄取仍应返回可处理结果: {other:?}"),
        }
        let _ = std::fs::remove_dir_all(&skills_dir);
    }

    #[tokio::test]
    async fn denoised_kb_ingest_does_not_claim_a_new_document_was_ingested() {
        let skills_dir =
            std::env::temp_dir().join(format!("mgt-kb-tool-noise-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&skills_dir).unwrap();
        let mut registry = ToolRegistry::new();
        register_skill_tools(&mut registry, skills_dir.clone());
        let mut args = HashMap::new();
        args.insert(
            "title".to_string(),
            format!("noise-{}", uuid::Uuid::new_v4()),
        );
        args.insert("text".to_string(), "hi".to_string());
        let rejected = registry
            .execute_local_tool("kb_ingest", &args)
            .await
            .unwrap();
        match rejected {
            ToolResult::Success { data, .. } => {
                assert!(data.contains("未新增"), "判噪必须说明未新增: {data}");
                assert!(data.contains("去噪"), "判噪必须说明原因: {data}");
                assert!(!data.contains("文档已灌入知识库"), "不得谎报新增: {data}");
            }
            other => panic!("判噪结果应可由模型处理: {other:?}"),
        }
        let _ = std::fs::remove_dir_all(&skills_dir);
    }

    /// 三个真实场景走完整工具链（不是只测策略函数）：
    /// 没查 → 被拦；查了没命中 → 放行且留痕；查了命中 → 默认要求复用，
    /// 新建仅「用户明确要求 + 理由」可豁免。非 UI 技能完全不受影响。
    #[tokio::test]
    async fn use_skill_reuse_gate_blocks_and_allows_with_audit() {
        use crate::persistence::config::Config;

        let base = std::env::temp_dir().join(format!(
            "marguerite_reuse_gate_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let skills_dir = base.join("skills");
        let workspace = base.join("workspace");
        let config_dir = base.join("config");
        std::fs::create_dir_all(&skills_dir).unwrap();
        std::fs::create_dir_all(workspace.join("webui/src/components")).unwrap();
        std::fs::create_dir_all(workspace.join("webui/src/views")).unwrap();
        std::fs::create_dir_all(&config_dir).unwrap();
        Config::set_config_dir_override(config_dir.clone());

        std::fs::write(
            workspace.join("webui/src/components/Button.vue"),
            "<script setup>defineProps<{ label: string }>()</script>\n<template><button /></template>\n",
        )
        .unwrap();
        std::fs::write(
            workspace.join("webui/src/views/Home.vue"),
            "<template><Button label=\"go\" /></template>\n",
        )
        .unwrap();
        std::fs::write(
            skills_dir.join("new-vue-component.yaml"),
            "name: new-vue-component\ndescription: 新建 Vue 组件 / UI 页面\nversion: \"1.0.0\"\nauthor: test\nintent:\n  - 新建组件\ntools: []\nprompt_template: |\n  按以下要求新建组件：{{text}}\n",
        )
        .unwrap();
        std::fs::write(
            skills_dir.join("commit.yaml"),
            "name: commit\ndescription: 生成规范的 Git 提交信息\nversion: \"1.0.0\"\nauthor: test\nintent:\n  - commit\ntools: []\nprompt_template: |\n  为以下改动生成提交信息：{{text}}\n",
        )
        .unwrap();

        let mut registry = ToolRegistry::new();
        register_skill_tools(&mut registry, skills_dir.clone());

        async fn run_tool(
            registry: &ToolRegistry,
            name: &str,
            args: &[(&str, &str)],
        ) -> ToolResult {
            let mut map = HashMap::new();
            for (k, v) in args {
                map.insert(k.to_string(), v.to_string());
            }
            registry.execute_local_tool(name, &map).await.unwrap()
        }
        let ws = workspace.to_str().unwrap();

        // 场景 A：没查 → 必须被真实拦截，且拦截记录可查。
        let blocked = run_tool(
            &registry,
            "use_skill",
            &[
                ("name", "new-vue-component"),
                ("workspace", ws),
                ("text", "做一个按钮"),
            ],
        )
        .await;
        println!("REUSE_CASE_A blocked={blocked:?}");
        match &blocked {
            ToolResult::Error { message, code } => {
                assert_eq!(code, "REUSE_SEARCH_REQUIRED", "{message}");
                assert!(message.contains("reuse_search"), "{message}");
            }
            other => panic!("未检索的 UI 技能必须被拦截，实际 {other:?}"),
        }
        let audits = CodeIntel::reuse_decisions(&workspace, 5).unwrap();
        assert_eq!(audits[0].decision, "blocked");
        assert_eq!(audits[0].skill, "new-vue-component");
        assert!(
            audits[0].reason.contains("REUSE_SEARCH_REQUIRED"),
            "{audits:?}"
        );

        // 场景 B：查了但没命中 → 允许新建，关键词/空结果进审计。
        let searched = run_tool(
            &registry,
            "reuse_search",
            &[("query", "ZebraWidget"), ("workspace", ws)],
        )
        .await;
        println!("REUSE_CASE_B empty_search={searched:?}");
        assert!(
            matches!(searched, ToolResult::Success { .. }),
            "{searched:?}"
        );
        let allowed = run_tool(
            &registry,
            "use_skill",
            &[
                ("name", "new-vue-component"),
                ("workspace", ws),
                ("text", "做 ZebraWidget"),
            ],
        )
        .await;
        println!("REUSE_CASE_B allowed={allowed:?}");
        match &allowed {
            ToolResult::Success { data, .. } => {
                assert!(data.contains("命中 0 条"), "{data}");
                assert!(data.contains("exemption=search_empty"), "{data}");
            }
            other => panic!("空检索后应允许新建，实际 {other:?}"),
        }
        let audits = CodeIntel::reuse_decisions(&workspace, 5).unwrap();
        assert_eq!(audits[0].decision, "new");
        assert_eq!(audits[0].exemption, "search_empty");
        assert_eq!(audits[0].query, "ZebraWidget");
        assert_eq!(audits[0].hit_count, 0);

        // 场景 C：查了且命中 → 不选即拦；复用放行；新建需用户明确要求 + 理由。
        let searched = run_tool(
            &registry,
            "reuse_search",
            &[("query", "Button"), ("workspace", ws)],
        )
        .await;
        println!("REUSE_CASE_C search={searched:?}");
        assert!(
            matches!(searched, ToolResult::Success { .. }),
            "{searched:?}"
        );
        let undecided = run_tool(
            &registry,
            "use_skill",
            &[("name", "new-vue-component"), ("workspace", ws)],
        )
        .await;
        println!("REUSE_CASE_C undecided={undecided:?}");
        match &undecided {
            ToolResult::Error { code, message } => {
                assert_eq!(code, "REUSE_DECISION_REQUIRED");
                assert!(message.contains("Button"), "{message}");
            }
            other => panic!("有命中却不选复用/新建必须被拦截，实际 {other:?}"),
        }

        let reused = run_tool(
            &registry,
            "use_skill",
            &[
                ("name", "new-vue-component"),
                ("workspace", ws),
                ("reuse_decision", "reuse"),
            ],
        )
        .await;
        println!("REUSE_CASE_C reused={reused:?}");
        match &reused {
            ToolResult::Success { data, .. } => assert!(data.contains("mode=reuse"), "{data}"),
            other => panic!("选择复用应放行，实际 {other:?}"),
        }

        let new_without_user = run_tool(
            &registry,
            "use_skill",
            &[
                ("name", "new-vue-component"),
                ("workspace", ws),
                ("reuse_decision", "new"),
                ("reuse_reason", "现有 Button 样式不符合新交互"),
            ],
        )
        .await;
        println!("REUSE_CASE_C new_without_user={new_without_user:?}");
        match &new_without_user {
            ToolResult::Error { code, .. } => {
                assert_eq!(code, "REUSE_NEW_WITHOUT_USER_REQUEST")
            }
            other => panic!("无用户授权的新建必须被拦截，实际 {other:?}"),
        }

        let new_with_user = run_tool(
            &registry,
            "use_skill",
            &[
                ("name", "new-vue-component"),
                ("workspace", ws),
                ("reuse_decision", "new"),
                ("reuse_reason", "用户明确要求一套全新视觉"),
                ("reuse_user_request", "true"),
            ],
        )
        .await;
        println!("REUSE_CASE_C new_with_user={new_with_user:?}");
        match &new_with_user {
            ToolResult::Success { data, .. } => {
                assert!(data.contains("exemption=user_request"), "{data}")
            }
            other => panic!("用户明确要求新造应豁免，实际 {other:?}"),
        }
        let audits = CodeIntel::reuse_decisions(&workspace, 10).unwrap();
        assert!(audits.iter().any(|a| a.decision == "new"
            && a.exemption == "user_request"
            && a.reason.contains("全新视觉")));
        assert!(audits
            .iter()
            .any(|a| a.decision == "reuse" && a.hit_count > 0));

        // 非 UI 技能：完全不触发前置检查（不会误伤 commit 这类技能）。
        let plain = run_tool(
            &registry,
            "use_skill",
            &[("name", "commit"), ("workspace", ws)],
        )
        .await;
        match &plain {
            ToolResult::Success { data, .. } => {
                assert!(
                    !data.contains("复用前置检查"),
                    "非 UI 技能不应出现前置检查提示: {data}"
                )
            }
            other => panic!("非 UI 技能应正常执行，实际 {other:?}"),
        }

        let _ = std::fs::remove_dir_all(&base);
    }
}
