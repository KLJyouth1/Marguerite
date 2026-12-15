//! 能力目录（capability catalog）：把「本机到底有什么可用」写进系统提示。
//!
//! ## 为什么需要这个模块
//!
//! 用户实测反馈：智能体不知道工作台内置了真实的浏览器、终端（PowerShell/cmd/bash
//! 真 PTY）、编辑器工作台、TUI、CLI、桌面窗口，也不知道有没有连接 MCP、有哪些技能。
//! 结果就是——明明有真终端，模型却用 `shell_exec` 反复拼命令；明明有浏览器驾驶舱，
//! 模型却说"我无法打开网页"；技能索引里有几十个技能，模型只会 `list_skills` 试探。
//!
//! 提示里只写"共有 N 个工具：a, b, c"是不够的：**名字不携带语义**（`web_video`
//! 到底是录屏还是生成视频？），而且工具之外的**表面（surface）**完全没被描述。
//!
//! ## KV-cache 纪律
//!
//! 本目录属于**会话级静态内容**：同一会话内技能索引与内置表面清单不变，只有工具
//! 可见面（ToolDisclosure 逐轮扩展）会变。因此：
//! - 表面清单 / 技能索引 / 决策规则 → 放在**稳定段**（不随轮次抖动）；
//! - 逐轮变化的"本轮工具名清单"仍由 `tool_guide_text` 负责，本模块只补**分组视图**
//!   并在末尾标注"完整参数见 function schema"，避免把 schema 正文塞进提示。
//!
//! 技能索引走进程级缓存（按 skills 根目录为键）：`scan_index` 要扫几百个 `SKILL.md`，
//! 每轮重扫会让首 token 延迟随轮次线性增长。

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};

use crate::model::llm::ToolDef;

/// 工具分组：`(组名, 该组工具名)`。
///
/// 这是**展示口径**，不是准入控制——没在这里登记的工具会落到"其他"组，不会被隐藏。
/// 新增工具时补一行即可（数据驱动，不改逻辑）。
const TOOL_GROUPS: &[(&str, &[&str])] = &[
    (
        "文件与代码",
        &[
            "read_file",
            "write_file",
            "append_file",
            "edit_file",
            "str_replace_editor",
            "apply_patch",
            "list_dir",
            "find_files",
            "glob_file_search",
            "grep",
            "codebase_search",
            "code_intel",
            "file_info",
            "copy_file",
            "move_file",
            "delete_file",
            "delete_file_permanent",
            "restore_from_trash",
            "empty_trash",
            "make_dir",
            "count_lines",
            "diff",
            "git",
        ],
    ),
    (
        "执行与终端",
        &["shell_exec", "code_exec", "terminal", "read_env"],
    ),
    (
        "浏览器与网络",
        &[
            "browser",
            "web_fetch",
            "http_request",
            "web_search",
            "web_research",
        ],
    ),
    (
        "桌面与 GUI",
        &[
            "computer_use",
            "system_control",
            "window_manage",
            "clipboard",
            "process_manage",
            "desktop_launch",
            "desktop_action",
            "desktop_attach",
            "office_automation",
        ],
    ),
    (
        "媒体与多模态",
        &[
            "media",
            "image_generate",
            "video_generate",
            "code_video",
            "web_video",
            "manim_video",
            "audio_transcribe",
            "audio_speak",
            // 内置系统 OCR：图片文字识别 + 截屏文字定位（后者返回屏幕坐标，可直接点）。
            "ocr_image",
            "ocr_screen",
            "blender",
            "vision",
            // feature-gated：默认构建不注册，但名字是真实契约（`external-detectorscope`
            // / `external-code2video`）。登记进目录，开启 feature 后模型立刻能读到语义。
            "detectorscope",
            "code2video",
        ],
    ),
    (
        "记忆与知识",
        &[
            "memory_save",
            "memory_search",
            "memory_list",
            "kb_search",
            "kb_ingest",
            "json_query",
        ],
    ),
    (
        "协作与计划",
        &[
            "todo_write",
            "tactics",
            "research",
            "automation",
            "auto_record",
            "auto_replay",
            "ssh_hosts",
            "ssh_probe",
            "ssh_exec",
        ],
    ),
    (
        // 只读运维巡检：与 WebUI 的 ops.* 共用同一执行器；没有写入口。
        "运维巡检（只读）",
        &[
            "ops_list_hosts",
            "ops_status",
            "ops_tail_logs",
            "ops_inspect_process",
        ],
    ),
    (
        "技能与发现",
        &[
            "list_skills",
            "use_skill",
            "reuse_search",
            "create_skill",
            "search_skills",
            "dsh_plugin",
            "tool_output_retrieve",
            "structured_output",
            // 必须是权威真名（`_marguerite_discover_tools`），不能写别名：
            // 目录里写错一个名字，模型就会去调一个必然不存在的工具。
            crate::agent::tool_schema::DISCOVER_TOOLS_NAME,
        ],
    ),
    (
        // 工作台自身面板 + 控制面工具的模型侧入口。`tools/workbench.rs` 与
        // `tools/workbench_control.rs` 把 UI 读的同一批 RPC 处理函数包成工具；
        // 此处不登记会被 `grouped()` 扔进「其他（含 MCP 远端工具）」组，
        // 模型会把工作台主管能力误认成第三方 MCP，且读不到任何使用指引。
        "工作台控制面",
        &[
            "artifacts",
            "team_board",
            "workbench_session",
            "workbench_project",
            "workbench_task",
            "workbench_schedule",
            "workbench_registry",
            "workbench_govern",
        ],
    ),
    (
        // 宝塔面板运维：由 `tools/baota.rs` 注册。不登记会被 `grouped()` 归到
        // 「其他（含 MCP 远端工具）」，模型会把自带的宝塔工具误认成第三方 MCP。
        "宝塔面板（运维）",
        &[
            "baota_system_info",
            "baota_network_info",
            "baota_exec_shell",
            "baota_list_sites",
            "baota_get_site_info",
            "baota_create_site",
            "baota_set_site_status",
            "baota_list_files",
            "baota_read_file",
            "baota_write_file",
            "baota_list_databases",
            "baota_create_database",
            "baota_list_ftp",
            "baota_create_ftp",
        ],
    ),
];

/// 从分组名字里挑出「在已知真实工具集中不存在」的名字（保持目录顺序）。
///
/// 抽成纯函数是为了让一致性门禁自带负控：喂一组假名必须能被抓出来，
/// 否则门禁本身无法证明自己有效。
#[cfg(test)]
fn unresolvable_tool_names<'a>(
    groups: &'a [(&'a str, &'a [&'a str])],
    known: &std::collections::BTreeSet<String>,
) -> Vec<&'a str> {
    groups
        .iter()
        .flat_map(|(_, names)| names.iter().copied())
        .filter(|name| !known.contains(*name))
        .collect()
}

/// 紧凑表面表登记的「对应工具名」也必须能在真实工具面解析到。
/// 空串是诚实的「该面没有模型可调用工具」（如 TUI/CLI），不参与校验；
/// 但非空却写错名字等于骗子代理去调一个必然不存在的工具。
#[cfg(test)]
fn unresolvable_surface_tools<'a>(
    surfaces: &'a [(&'a str, &'a str, &'a str)],
    known: &std::collections::BTreeSet<String>,
) -> Vec<(&'a str, &'a str)> {
    surfaces
        .iter()
        .flat_map(|(surface, _, tools)| {
            tools
                .split(|c: char| c == '、' || c == ',' || c.is_whitespace())
                .map(str::trim)
                .filter(|t| !t.is_empty())
                .map(move |t| (*surface, t))
        })
        .filter(|(_, name)| !known.contains(*name))
        .collect()
}

/// 内置应用表面（工作台**真实存在**的界面，不是概念）。
///
/// 每项写清"是什么 / 什么时候该用 / 与工具的关系"。这段是用户反复抱怨的核心：
/// 模型此前只知道有工具，不知道有这些**可被它驱动**的表面。
const BUILTIN_SURFACES: &[(&str, &str)] = &[
    (
        "内置浏览器（浏览器驾驶舱）",
        "工作台内嵌的真实 Chromium 浏览器会话：可导航、点击、输入、截图、取无障碍树。\
         需要\"看网页真实渲染\"或复现用户描述的前端问题时用它（`browser` 工具驱动同一实现）；\
         只是读一篇文章用 `web_fetch` 就够，不要为此起浏览器。",
    ),
    (
        "终端（真 PTY）",
        "PowerShell / cmd / pwsh / bash / sh 均可选，运行在工作区根目录、支持 resize 与真实退出码。\
         探查环境、跑构建/测试、看进程用它；**一次性的短命令用 `shell_exec` 更省事**，\
         需要交互式会话（连续多条命令、需要保持 cwd/环境）才开终端。",
    ),
    (
        "编辑器工作台",
        "带语法高亮与 diff 的代码编辑器面板，用户能看到你改了什么。\
         写/改代码走文件工具（`write_file`/`edit_file`/`apply_patch`），\
         需要用户直接查看或手改时，产物会在编辑器里打开。",
    ),
    (
        "产物中心",
        "跨会话汇总所有产物（文档/图片/视频/压缩包），会校验文件是否真的还在磁盘上。\
         交付类任务（PPT/报告/视频）完成后产物会自动登记，不必手写清单；\
         **但要核对「到底交付了什么、文件是否还在」必须用 `artifacts` 工具查**（action=list/get），\
         不要凭上下文记忆猜，也不要把没登记的东西说成已交付。",
    ),
    (
        "团队看板",
        "主智能体 / 子代理 / 专家 / 蜂群 / 团队成员的实时状态与动向。\
         编排层会自动写进度，不需要你手动汇报；\
         **但要核对「谁在跑、谁已失败、派出去的活回来没有」必须用 `team_board` 工具查**\
         （action=members/compositions），不要凭上一轮的印象说成员仍在运行。",
    ),
    (
        "TUI 与 CLI",
        "同一引擎的命令行形态：`marguerite`（一次性指令）与 `marguerite tui`（终端界面）。\
         需要无人值守批量执行、或在没有桌面时复现问题时用它；它不是\"另一个模型\"，工具面相同。",
    ),
    (
        "桌面窗口（GUI）",
        "主窗口、桌宠悬浮窗、任务悬浮球。这些是 Tauri 窗口，可用 `computer_use` 操控，\
         但**优先用应用自己的 RPC/工具**（更稳、可审计），图形坐标点击是兜底手段。",
    ),
];

/// 内置表面的紧凑行（子代理 / 团队用）：`(名称, 一句话, 对应工具名)`。
///
/// 名称必须与 [`BUILTIN_SURFACES`] 逐项一致（有回归测试咬合），只是把长段描述压成
/// 一句话 + 工具名，让紧凑目录不牺牲「有哪些面」这条核心信息。无直接工具的面留空串。
const BUILTIN_SURFACES_COMPACT: &[(&str, &str, &str)] = &[
    (
        "内置浏览器（浏览器驾驶舱）",
        "真实 Chromium 会话：导航/点击/输入/截图",
        "browser",
    ),
    (
        "终端（真 PTY）",
        "pwsh/cmd/bash 交互会话；短命令用 shell_exec",
        "terminal、shell_exec",
    ),
    (
        "编辑器工作台",
        "用户可实时查看与手改的面板",
        "write_file、edit_file、apply_patch",
    ),
    (
        "产物中心",
        "交付产物自动登记并校验落盘；核对交付物用工具查",
        "artifacts",
    ),
    (
        "团队看板",
        "子代理/成员进度实时状态；核对成员用工具查",
        "team_board",
    ),
    ("TUI 与 CLI", "同引擎命令行形态，工具面相同", ""),
    (
        "桌面窗口（GUI）",
        "Tauri 窗口；优先 RPC/工具，坐标点击兜底",
        "computer_use",
    ),
];

/// 能力快照：会话级稳定的那部分（技能索引）。
#[derive(Debug, Clone, Default)]
pub struct CapabilitySnapshot {
    /// 技能索引（Level-1：name + description 摘要，**截断到提示上限**）
    pub skills: Vec<(String, String)>,
    /// 全量技能索引（路由候选；可能远大于 `skills`）
    pub all_skills: Vec<(String, String)>,
    /// 扫描到的技能总数（去重后）
    pub skill_total: usize,
    /// 是否因上限被截断（诚实标注）
    pub skill_truncated: bool,
}

/// 技能索引上限：目录里有 300+ 个 SKILL.md 时，全量塞进提示会挤掉真正的任务上下文。
/// 只列前 N 个（按名字排序，稳定），并在末尾如实写"另有 M 个未列出，用 list_skills 查看"。
const MAX_SKILLS_IN_PROMPT: usize = 60;
/// 单条技能描述的展示上限（Level-1 只用于意图匹配，不需要长文）
const MAX_SKILL_DESC_CHARS: usize = 96;

/// 进程级技能索引缓存（键 = skills 根目录的规范化字符串）。
///
/// 同一进程内 skills 目录不会在会话中途搬家；`skills.reload` 后由调用方
/// 用 [`invalidate_skill_cache`] 主动失效，避免读到旧索引。
fn skill_cache() -> &'static Mutex<BTreeMap<String, Arc<CapabilitySnapshot>>> {
    static C: OnceLock<Mutex<BTreeMap<String, Arc<CapabilitySnapshot>>>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(BTreeMap::new()))
}

/// 进程级技能目录（由编排层装配时登记一次）。
///
/// 子代理 / 团队成员拿不到应用 `Config`（它们只持有 ModelRouter 与 ToolRegistry），
/// 所以用这个只写一次的登记点把技能目录传下去；未登记时返回空快照（诚实降级，
/// 不会编造技能名）。
static REGISTERED_SKILLS_DIR: OnceLock<std::path::PathBuf> = OnceLock::new();

/// 登记技能根目录（编排层启动时调用；幂等，后到的调用被忽略）。
pub fn register_skills_dir(dir: std::path::PathBuf) {
    let _ = REGISTERED_SKILLS_DIR.set(dir);
}

/// 取已登记技能目录的快照（未登记 → 空快照）。
pub fn global_snapshot() -> Arc<CapabilitySnapshot> {
    match REGISTERED_SKILLS_DIR.get() {
        Some(dir) => snapshot(dir),
        None => Arc::new(CapabilitySnapshot::default()),
    }
}

/// 失效技能索引缓存（`skills.reload` / `skills.save` 之后必须调用）。
pub fn invalidate_skill_cache() {
    if let Ok(mut m) = skill_cache().lock() {
        m.clear();
    }
}

/// 取技能索引快照（带缓存）。读取失败返回空快照——**绝不 panic**，
/// 也绝不在提示里编造技能名。
pub fn snapshot(skills_dir: &Path) -> Arc<CapabilitySnapshot> {
    let key = skills_dir.to_string_lossy().to_string();
    if let Ok(m) = skill_cache().lock() {
        if let Some(hit) = m.get(&key) {
            return hit.clone();
        }
    }
    let snap = Arc::new(scan_skills(skills_dir));
    if let Ok(mut m) = skill_cache().lock() {
        m.insert(key, snap.clone());
    }
    snap
}

fn scan_skills(skills_dir: &Path) -> CapabilitySnapshot {
    // 与 `list_skills` / `use_skill` 同口径：主根 + 随包只读根。
    let loader = crate::tools::skill_tools::skill_loader_for(skills_dir);
    let scan = match loader.scan_index() {
        Ok(s) => s,
        Err(_) => return CapabilitySnapshot::default(),
    };
    let total = scan.skills.len();
    let mut items: Vec<(String, String)> = scan
        .skills
        .iter()
        .filter_map(|s| {
            let name = s.name.trim();
            if name.is_empty() {
                return None;
            }
            let desc: String = s
                .description
                .trim()
                .chars()
                .take(MAX_SKILL_DESC_CHARS)
                .collect();
            Some((name.to_string(), desc))
        })
        .collect();
    // 名字排序：提示文本字节级稳定，否则整段前缀缓存每轮失效。
    items.sort_by(|a, b| a.0.cmp(&b.0));
    let truncated = items.len() > MAX_SKILLS_IN_PROMPT;
    let all_skills = items.clone();
    items.truncate(MAX_SKILLS_IN_PROMPT);
    CapabilitySnapshot {
        skills: items,
        all_skills,
        skill_total: total,
        skill_truncated: truncated,
    }
}

/// 把工具名按分组归类；未登记的工具进"其他"。返回稳定顺序（组内按名字排序）。
fn grouped(tools: &[ToolDef]) -> Vec<(&'static str, Vec<&str>)> {
    let mut out: Vec<(&'static str, Vec<&str>)> = Vec::new();
    let mut used: Vec<&str> = Vec::new();
    for (group, names) in TOOL_GROUPS {
        let mut hit: Vec<&str> = tools
            .iter()
            .filter(|t| names.contains(&t.name.as_str()))
            .map(|t| t.name.as_str())
            .collect();
        hit.sort_unstable();
        for n in &hit {
            used.push(n);
        }
        if !hit.is_empty() {
            out.push((group, hit));
        }
    }
    let mut rest: Vec<&str> = tools
        .iter()
        .map(|t| t.name.as_str())
        .filter(|n| !used.contains(n))
        .collect();
    rest.sort_unstable();
    if !rest.is_empty() {
        out.push(("其他（含 MCP 远端工具）", rest));
    }
    out
}

/// 完整能力目录（主智能体 / lead 用）。
///
/// 只在**非直答轮**注入（直答轮工具面为空，见 `tool_guide_text` 的空面分支）。
pub fn catalog_text(tools: &[ToolDef], snap: &CapabilitySnapshot) -> String {
    let mut out = catalog_head(tools);
    out.push_str(&legacy_skill_section(snap));
    out.push_str(&catalog_tail());
    out
}

/// 路由版能力目录：技能索引只列“常驻核心 + 本轮 top-k”，其余能力如实标注未展开。
///
/// 会话级稳定：同一会话内任务类别不变时，`sparse_activation` 复用上一次决策，
/// 因此这段文本在多轮工具回路里逐字节相同（KV 前缀不会因为换一批技能说明而失效）。
pub fn catalog_text_scoped(
    session: &str,
    task_text: &str,
    tools: &[ToolDef],
    snap: &CapabilitySnapshot,
) -> String {
    // 逃生阀必须真实生效：关闭时回到 legacy 全量目录，而不是“界面关了引擎还路由”。
    if !crate::agent::sparse_activation::enabled() {
        return catalog_text(tools, snap);
    }
    let mut out = catalog_head(tools);
    out.push_str(&routed_skill_section(session, task_text, tools, snap));
    out.push_str(&catalog_tail());
    out
}

fn catalog_head(tools: &[ToolDef]) -> String {
    let mut out = String::with_capacity(CATALOG_BUFFER_BYTES);
    out.push_str("## 本机可用能力与选择规则（会话级，稳定）\n\n");

    // ── A. 内置表面 ──
    out.push_str("### A. 内置应用表面（真实存在、可被你驱动）\n");
    for (name, desc) in BUILTIN_SURFACES {
        out.push_str(&format!("- **{name}**：{desc}\n"));
    }

    // ── B. 工具分组 ──
    out.push_str("\n### B. 本轮可见工具（按用途分组，完整参数看 function schema）\n");
    if tools.is_empty() {
        out.push_str("- 本轮没有暴露任何工具（直答轮或当前模式封禁），不要声称调用过工具。\n");
    } else {
        for (group, names) in grouped(tools) {
            out.push_str(&format!("- **{group}**：{}\n", names.join("、")));
        }
    }
    out
}

fn legacy_skill_section(snap: &CapabilitySnapshot) -> String {
    let mut out = String::new();
    out.push_str("\n### C. 技能索引（Level-1 元数据；命中后用 `use_skill` 加载正文）\n");
    if snap.skills.is_empty() {
        out.push_str("- 当前未发现技能（技能目录为空或不可读）。需要时用 `list_skills` 确认，不要编造技能名。\n");
    } else {
        for (name, desc) in &snap.skills {
            if desc.is_empty() {
                out.push_str(&format!("- `{name}`\n"));
            } else {
                out.push_str(&format!("- `{name}` — {desc}\n"));
            }
        }
        if snap.skill_truncated {
            out.push_str(&format!(
                "- （共 {} 个技能，此处只列前 {} 个；其余用 `list_skills` 查看）\n",
                snap.skill_total, MAX_SKILLS_IN_PROMPT
            ));
        }
    }
    out
}

fn routed_skill_section(
    session: &str,
    task_text: &str,
    tools: &[ToolDef],
    snap: &CapabilitySnapshot,
) -> String {
    let all = if snap.all_skills.is_empty() {
        &snap.skills
    } else {
        &snap.all_skills
    };
    let mut out = String::new();
    out.push_str("\n### C. 技能索引（Level-1 元数据；命中后用 `use_skill` 加载正文）\n");
    if all.is_empty() {
        out.push_str("- 当前未发现技能（技能目录为空或不可读）。需要时用 `list_skills` 确认，不要编造技能名。\n");
        return out;
    }

    let candidates: Vec<crate::agent::sparse_activation::Candidate> = all
        .iter()
        .map(|(name, desc)| crate::agent::sparse_activation::Candidate::skill(name, desc))
        .collect();
    // 单决策读取：工具面开场已经跑过 `route_mixed`，这里只读同一份冻结决策，
    // 不再用 `session#tools` 或第二次 route 重算。
    let selected_names: std::collections::BTreeSet<String> =
        match crate::agent::sparse_activation::CapabilityRouter::global()
            .activation(session, task_text)
        {
            Some(activation) => activation.selected_skills.into_iter().collect(),
            None => {
                // 独立调用（例如只有技能目录、没有工具面）时补一次混合决策。
                let tool_candidates: Vec<crate::agent::sparse_activation::Candidate> = tools
                    .iter()
                    .map(|tool| {
                        crate::agent::sparse_activation::Candidate::tool(
                            &tool.name,
                            &tool.description,
                        )
                    })
                    .collect();
                let activation = crate::agent::sparse_activation::CapabilityRouter::global()
                    .route_mixed(
                        session,
                        task_text,
                        &tool_candidates,
                        &candidates,
                        crate::agent::sparse_activation::TOP_K_TOOLS,
                        crate::agent::sparse_activation::TOP_K_SKILLS,
                    );
                activation.selected_skills.into_iter().collect()
            }
        };
    let mut selected: std::collections::BTreeSet<&str> = all
        .iter()
        .filter(|entry| selected_names.contains(&entry.0))
        .map(|entry| entry.0.as_str())
        .collect();
    // 防御性兜底：即使路由实现出错，安全/审批/可靠性类技能也必须出现。
    for (name, desc) in all {
        if crate::agent::sparse_activation::is_core_skill(name, desc) {
            selected.insert(name.as_str());
        }
    }

    for (name, desc) in all {
        if !selected.contains(name.as_str()) {
            continue;
        }
        if desc.is_empty() {
            out.push_str(&format!("- `{name}`\n"));
        } else {
            out.push_str(&format!("- `{name}` — {desc}\n"));
        }
    }
    if selected.is_empty() {
        out.push_str("- 本轮未命中额外技能；核心执行/检索技能仍可用。\n");
    }
    out.push_str(&format!(
        "- （本轮按相关性唤醒 {} / {} 个技能；会话级选择稳定，不逐轮重算；其余用 `search_skills` 或 `list_skills` 按需查看）\n",
        selected.len(),
        all.len()
    ));
    out
}

fn catalog_tail() -> String {
    let mut out = String::new();
    // ── D. MCP ──
    out.push_str("\n### D. MCP 远端工具\n");
    out.push_str(
        "- 已连接的 MCP 服务，其工具会出现在上面「其他（含 MCP 远端工具）」组里，名字通常带服务前缀。\n\
         - 如果那里没有带前缀的工具，说明**当前没有连接 MCP 服务**——如实告诉用户去「插件」页配置，\
         不要假装调用过 MCP。\n",
    );

    // ── E. 决策规则 ──
    out.push_str("\n### E. 选择规则（先判层级，再选具体工具）\n");
    out.push_str(
        "1. **能走结构化入口就不点像素**：写文件/跑命令/开网页走对应工具；应用有 CLI-Anything harness（Blender/GIMP/LibreOffice/Inkscape/OBS/Krita/Kdenlive/Shotcut/Audacity/FreeCAD 等）时先用 `computer_use(action=\"app_cli_list\")` 发现、再用 `computer_use(action=\"app_cli\")` 执行，其次 `desktop_action` 的 UIA，最后才用 `computer_use` 的像素坐标。\n\
         2. **技能优先于临场发明**：索引里已有技能覆盖该任务时（命名与描述命中），先 `use_skill` 加载再动手；\
         没有匹配才自己写流程。索引未展开时用 `search_skills` 按关键词查找。\n\
         3. **MCP 优先于手写等价实现**：需要外部系统（GitHub、Notion、数据库等）且已连接对应 MCP 时用它。\n\
         4. **一次性命令用 `shell_exec`，交互式会话用终端**；不要为了「显得在做事」开一堆终端。\n\
         5. **静态度/观点/改写/讲解 → 直接回答**，不调工具；实时事实（天气/股价/最新文档）→ 联网检索一次即可。\n\
         6. **证据够了就停**：拿到足以支撑结论的输出后立即作答，不要继续堆工具调用。\n\
         7. **缺能力先发现再判定**：本轮只带常用工具的 schema，`browser`/`desktop_*` 等长尾工具在发现器里；\
         需要时先调 `_marguerite_discover_tools`（一句能力描述即可）取回参数，下一轮再调用。\
         发现过仍没有，才如实说缺什么、去哪里配——不要因为「工具面里没看到」就宣布做不到。\n",
    );
    out
}

/// 紧凑能力目录（子代理 / 专家 / 团队成员 / 蜂群 worker 用）。
///
/// 这些智能体的上下文预算更紧（要放子任务描述与中间结果），所以只给：
/// 内置面每名一行（名称 + 一句话 + 工具名，不复制主面长文本）+
/// 组名 + 每组代表工具（≤5）+ 技能名的前缀列表 + 三句决策规则。
pub fn compact_catalog_text(tools: &[ToolDef], snap: &CapabilitySnapshot) -> String {
    let mut out = String::with_capacity(SUMMARY_BUFFER_BYTES);
    out.push_str("## 你的可用能力（与会话内其它智能体同一套工具面）\n");
    // 内置面缺失时子代理会退化成「写脚本盲控电脑」，所以这一段不能省；
    // 省的是描述长度（每名一句话），不是覆盖面。
    out.push_str("- 内置应用表面（真实存在、可被驱动）：\n");
    for (name, brief, surface_tools) in BUILTIN_SURFACES_COMPACT {
        if surface_tools.is_empty() {
            out.push_str(&format!("  - {name}｜{brief}\n"));
        } else {
            out.push_str(&format!("  - {name}｜{brief}（工具：{surface_tools}）\n"));
        }
    }
    let groups = grouped(tools);
    if groups.is_empty() {
        out.push_str("- 本轮没有工具：直接基于已知信息完成子任务，不要声称调用过工具。\n");
    } else {
        for (group, names) in groups {
            let shown: Vec<&str> = names.iter().take(5).copied().collect();
            let more = names.len().saturating_sub(shown.len());
            let tail = if more > 0 {
                format!("（另有 {more} 个）")
            } else {
                String::new()
            };
            out.push_str(&format!("- {group}：{}{tail}\n", shown.join("、")));
        }
    }
    if !snap.skills.is_empty() {
        let names: Vec<&str> = snap
            .skills
            .iter()
            .take(12)
            .map(|(n, _)| n.as_str())
            .collect();
        out.push_str(&format!("- 技能（前 12 个）：{}\n", names.join("、")));
    }
    out.push_str(
        "规则：内置浏览器/终端/编辑器都是真实能力，能直接用就不要说做不到；\
         技能命中先 `use_skill`；外部系统优先 MCP；证据够就停；缺能力如实上报给委派你的智能体。\n",
    );
    out
}

// MAGIC-NUMBERS: 以下常量替代原先散落在调用点的裸数字。
/// 目录/摘要渲染的预分配容量：按经验值预留，避免多次扩容。
const CATALOG_BUFFER_BYTES: usize = 2048;
const SUMMARY_BUFFER_BYTES: usize = 768;

#[cfg(test)]
mod tests {
    use super::*;

    fn tool(name: &str, desc: &str) -> ToolDef {
        ToolDef {
            name: name.to_string(),
            description: desc.to_string(),
            parameters: serde_json::json!({"type": "object", "properties": {}}),
        }
    }

    #[test]
    fn catalog_describes_builtin_surfaces_even_with_no_tools() {
        let text = catalog_text(&[], &CapabilitySnapshot::default());
        // 用户抱怨的核心：内置浏览器/终端/编辑器/CLI/TUI 必须被写进提示
        for needle in [
            "内置浏览器",
            "终端（真 PTY）",
            "编辑器工作台",
            "TUI",
            "CLI",
            "桌面窗口",
        ] {
            assert!(text.contains(needle), "能力目录缺少「{needle}」：\n{text}");
        }
        assert!(
            text.contains("本轮没有暴露任何工具"),
            "空工具面必须显式说明"
        );
    }

    #[test]
    fn catalog_groups_known_tools_and_puts_unknown_into_mcp_bucket() {
        let tools = vec![
            tool("read_file", "读文件"),
            tool("shell_exec", "执行命令"),
            tool("browser", "浏览器"),
            tool("gh__create_issue", "MCP: 建 issue"),
        ];
        let text = catalog_text(&tools, &CapabilitySnapshot::default());
        assert!(text.contains("**文件与代码**：read_file"), "{text}");
        assert!(text.contains("**执行与终端**：shell_exec"), "{text}");
        assert!(text.contains("**浏览器与网络**：browser"), "{text}");
        assert!(
            text.contains("其他（含 MCP 远端工具）\"")
                || text.contains("其他（含 MCP 远端工具）**：gh__create_issue"),
            "未登记工具必须落进 MCP/其他桶：{text}"
        );
    }

    #[test]
    fn catalog_lists_skill_index_and_honest_truncation() {
        let snap = CapabilitySnapshot {
            skills: vec![
                ("alpha".to_string(), "做 A 类事".to_string()),
                ("beta".to_string(), String::new()),
            ],
            all_skills: Vec::new(),
            skill_total: 120,
            skill_truncated: true,
        };
        let text = catalog_text(&[], &snap);
        assert!(text.contains("`alpha` — 做 A 类事"), "{text}");
        assert!(text.contains("`beta`"), "{text}");
        assert!(text.contains("共 120 个技能"), "截断必须如实标注：{text}");
    }

    #[test]
    fn compact_catalog_is_shorter_and_keeps_decision_rules() {
        let tools = vec![
            tool("read_file", "读"),
            tool("write_file", "写"),
            tool("shell_exec", "执行"),
            tool("browser", "浏览"),
            tool("computer_use", "桌面"),
        ];
        let snap = CapabilitySnapshot {
            skills: vec![("s1".to_string(), "d".to_string())],
            all_skills: Vec::new(),
            skill_total: 1,
            skill_truncated: false,
        };
        let full = catalog_text(&tools, &snap);
        let compact = compact_catalog_text(&tools, &snap);
        assert!(
            compact.len() < full.len() / 2,
            "紧凑版应显著更短：full={} compact={}",
            full.len(),
            compact.len()
        );
        assert!(
            compact.contains("内置浏览器"),
            "紧凑版也要说明内置表面是真实能力"
        );
        assert!(compact.contains("use_skill"));
    }

    #[test]
    fn compact_catalog_carries_builtin_surfaces_without_long_text() {
        let text = compact_catalog_text(&[], &CapabilitySnapshot::default());
        // 七个面一个都不能少：子代理此前只知道有工具、不知道有这些表面。
        for needle in [
            "内置浏览器（浏览器驾驶舱）",
            "终端（真 PTY）",
            "编辑器工作台",
            "产物中心",
            "团队看板",
            "TUI 与 CLI",
            "桌面窗口（GUI）",
        ] {
            assert!(
                text.contains(needle),
                "紧凑目录缺少内置面「{needle}」：\n{text}"
            );
        }
        // 每名要带对应工具名（compact 的本意：一句话 + 工具名）。
        assert!(text.contains("（工具：browser）"), "{text}");
        assert!(text.contains("terminal、shell_exec"), "{text}");
        // 但不能把主面长文本复制过来。
        assert!(
            !text.contains("复现用户描述的前端问题"),
            "紧凑版不得复制主面长描述"
        );
    }

    #[test]
    fn compact_surface_table_names_match_full_surface_table() {
        let full: Vec<&str> = BUILTIN_SURFACES.iter().map(|(n, _)| *n).collect();
        let compact: Vec<&str> = BUILTIN_SURFACES_COMPACT
            .iter()
            .map(|(n, _, _)| *n)
            .collect();
        assert_eq!(full, compact, "两张表面表的名称与顺序必须逐项一致");
    }

    #[test]
    fn skill_snapshot_of_missing_dir_is_empty_not_panic() {
        // 配置根缺失**不再**等于「一个技能都没有」：加载器会回落到随包只读根
        // （`resolve_shipped_skills_dir`）。这正是修掉「9 个内置技能调不到」的那一步，
        // 旧断言「缺失=空」钉的是回退引入之前的行为，留着会把该修复判成回归。
        // 仍然钉住的两件事：① 不 panic；② 两个根都没有时才是空。
        let snap = snapshot(Path::new("Z:\\definitely-missing-skills-dir"));
        match crate::tools::skill_tools::resolve_shipped_skills_dir() {
            Some(dir) if dir.is_dir() => {
                assert!(!snap.skills.is_empty(), "随包根存在时必须回落到它：{dir:?}");
                // `skill_total` 是真实总数，`skills` 是提示上限内的截断清单；
                // 两者只在上限内相等，超过上限时必须满足「清单 = 总数截断到上限」。
                assert!(snap.skill_total >= snap.skills.len(), "总数不得小于清单");
                assert_eq!(
                    snap.skills.len(),
                    snap.skill_total.min(MAX_SKILLS_IN_PROMPT),
                    "清单必须是总数截断到提示上限（不能只算不列）"
                );
                assert_eq!(
                    snap.skill_truncated,
                    snap.skill_total > MAX_SKILLS_IN_PROMPT,
                    "截断标记必须与真实总数一致"
                );
            }
            _ => assert!(snap.skills.is_empty(), "两个根都不存在时才允许为空"),
        }
    }

    /// B1-06 一致性门禁：目录里出现的每个名字，都必须能在真实工具面里解析到。
    ///
    /// 这是「提示词骗模型」的最低成本堵口：目录写 `discover_tools`、真实名却是
    /// `_marguerite_discover_tools` 时，模型会去调一个必然不存在的工具。
    #[test]
    fn tool_catalog_names_all_resolvable() {
        use crate::mcp::registry::ToolRegistry;
        use std::collections::BTreeSet;

        let root =
            std::env::temp_dir().join(format!("mgt_catalog_consistency_{}", uuid::Uuid::new_v4()));
        let skills = root.join("skills");
        std::fs::create_dir_all(&skills).unwrap();

        let mut registry = ToolRegistry::new();
        crate::tools::builtin::register_builtin_tools_with_roots(
            &mut registry,
            std::slice::from_ref(&root),
            None,
            None,
            None,
        )
        .expect("内置工具应能注册（目录一致性测试的前置条件）");
        crate::tools::skill_tools::register_skill_tools(&mut registry, skills);
        // 主机执行面依赖主配置（空表即可注册），必须与编排器/CLI/ACP 同源登记，
        // 否则目录里列了真名、注册表却没有 → 模型会去调一个不存在的工具。
        crate::tools::register_host_tools(
            &mut registry,
            &crate::persistence::config::Config::default(),
        );

        let mut known: BTreeSet<String> = registry.list_tools().into_iter().collect();
        // 首轮固定面是「已注册且模式允许」的真实名清单，覆盖能力门控/桌面域。
        known.extend(
            crate::agent::tool_schema::FIXED_FACE
                .iter()
                .map(|name| name.to_string()),
        );
        // 动态发现工具的权威真名（不在可执行工具表内）。
        known.insert(crate::agent::tool_schema::DISCOVER_TOOLS_NAME.to_string());
        // 仅由编排器注入能力实例时才注册；名字本身是真实契约。
        for name in ["research", "vision", "automation", "blender"] {
            known.insert(name.to_string());
        }
        // feature-gated 工具：默认构建不注册，但名字是真实契约（见 Cargo.toml）。
        for name in ["detectorscope", "code2video"] {
            known.insert(name.to_string());
        }

        let missing = unresolvable_tool_names(TOOL_GROUPS, &known);
        let surface_missing = unresolvable_surface_tools(BUILTIN_SURFACES_COMPACT, &known);
        let _ = std::fs::remove_dir_all(&root);
        assert!(
            missing.is_empty(),
            "工具目录声明了注册表中不存在的名字（提示词会骗模型）：{missing:?}"
        );
        assert!(
            surface_missing.is_empty(),
            "内置表面登记了注册表中不存在的工具（提示词会骗模型）：{surface_missing:?}"
        );
    }

    /// 「管道搭了、水没换」的回归钉子：产物中心/团队看板的工具在
    /// `tools/workbench.rs` 已注册，紧凑目录却曾把它们写成空串，
    /// 主智能体因此不知道自己能核对面板内容，只能凭记忆猜。
    #[test]
    fn workbench_surfaces_expose_their_tools_in_compact_catalog() {
        let tools_for = |name: &str| -> &str {
            BUILTIN_SURFACES_COMPACT
                .iter()
                .find(|(n, _, _)| *n == name)
                .map(|(_, _, t)| *t)
                .unwrap_or("")
        };
        assert_eq!(tools_for("产物中心"), "artifacts");
        assert_eq!(tools_for("团队看板"), "team_board");
        // 长版说明必须真的提到工具名，否则主智能体读的那份仍然在劝退核对。
        for (name, expected) in [("产物中心", "artifacts"), ("团队看板", "team_board")] {
            let desc = BUILTIN_SURFACES
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(_, d)| *d)
                .unwrap_or("");
            assert!(
                desc.contains(expected),
                "{name} 的长版说明未告知模型可用 {expected}"
            );
        }
    }

    /// 反向守卫：只查「目录里的名字能解析」不够 —— 工具造好了却没登记时，
    /// `grouped()` 会把它扔进「其他（含 MCP 远端工具）」组，模型读不到
    /// 「工作台主管」这一层的语义。这里从真实注册表反查，新增 W-7/W-8
    /// 而忘记登记会直接判红。
    #[test]
    fn registered_control_plane_tools_are_all_grouped() {
        use crate::mcp::registry::ToolRegistry;
        use std::collections::BTreeSet;

        let root = std::env::temp_dir().join(format!("mgt_control_plane_{}", uuid::Uuid::new_v4()));
        let skills = root.join("skills");
        std::fs::create_dir_all(&skills).unwrap();
        let mut registry = ToolRegistry::new();
        crate::tools::builtin::register_builtin_tools_with_roots(
            &mut registry,
            std::slice::from_ref(&root),
            None,
            None,
            None,
        )
        .expect("内置工具应能注册（控制面目录一致性测试的前置条件）");
        crate::tools::skill_tools::register_skill_tools(&mut registry, skills);
        crate::tools::ssh::register_ssh_tools(&mut registry);

        let declared: BTreeSet<String> = TOOL_GROUPS
            .iter()
            .flat_map(|(_, names)| names.iter().copied())
            .map(str::to_string)
            .collect();
        let registered: Vec<String> = registry.list_tools();
        // 全量反查：任何已注册工具都不允许漏登记（不再只筛 workbench 族）。
        let missing: Vec<&str> = registered
            .iter()
            .filter(|n| !declared.contains(n.as_str()))
            .map(|n| n.as_str())
            .collect();
        let _ = std::fs::remove_dir_all(&root);
        assert!(
            missing.is_empty(),
            "控制面工具已注册却没进 TOOL_GROUPS，会被归到「其他（含 MCP 远端工具）」：{missing:?}"
        );
        for name in [
            "workbench_session",
            "workbench_project",
            "workbench_task",
            "workbench_schedule",
            "workbench_registry",
            "workbench_govern",
        ] {
            assert!(declared.contains(name), "控制面工具 {name} 未登记");
            assert!(
                registered.iter().any(|n| n == name),
                "目录登记了 {name}，但真实注册表里没有这个名字"
            );
        }
    }

    /// 表面工具名门禁的负控：故意写错必须被抓出来，否则上面的门禁没接电。
    #[test]
    fn surface_tools_gate_catches_fabricated_names() {
        let known: std::collections::BTreeSet<String> = ["artifacts", "team_board", "computer_use"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let fake: &[(&str, &str, &str)] = &[
            ("产物中心", "", "artifacts"),
            ("团队看板", "", "team_boardd"),
            ("桌面窗口（GUI）", "", "computer_use、not_a_real_tool"),
        ];
        let missing = unresolvable_surface_tools(fake, &known);
        assert_eq!(
            missing,
            vec![
                ("团队看板", "team_boardd"),
                ("桌面窗口（GUI）", "not_a_real_tool"),
            ]
        );
    }

    /// 门禁负控：故意写错的名字必须被抓出来，否则上面的门禁等于没接电。
    #[test]
    fn tool_catalog_gate_catches_fabricated_names() {
        let known: std::collections::BTreeSet<String> = ["read_file", "todo_write"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let fake: &[(&str, &[&str])] = &[
            ("技能与发现", &["discover_tools"]),
            ("文件与代码", &["read_file", "file_read"]),
        ];
        let missing = unresolvable_tool_names(fake, &known);
        assert_eq!(
            missing,
            vec!["discover_tools", "file_read"],
            "假名必须被逐个点名"
        );
    }
}
