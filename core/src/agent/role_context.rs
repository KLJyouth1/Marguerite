//! 角色上下文桥（P1-1：档位与记忆在**所有**执行路径生效的公共解析点）。
//!
//! # 为什么需要这一层
//!
//! `model::thinking` 只有档位语义（枚举、wire 映射、task-local），它**不该**知道
//! 会话台账与记忆楼层的存在；`gateway::chat` 那条主对话路径又把这些读取写在私有
//! 函数里（`memory_stable_prefix` 等为私有，无法复用）。于是多策略 / 专家 / 团队 /
//! 调用链这四条路径既拿不到会话档位，也拿不到记忆召回——正是「不管怎么开关都要能
//! 把任务做完、特别是产出质量」这条投诉的可测量根因。
//!
//! 本模块是那个缺失的桥，只做五件事：
//! 0. **权限契约**：把当前沙箱档位、审批规则与可写根渲染成 [`permissions_block`]，
//!    让子代理知道自己「能写哪、什么要审批、什么直接拒绝」，而不是靠试错撞墙；
//! 1. **档位**：把「本轮显式档位 / 会话持久档位 / 角色覆盖」交给
//!    [`crate::model::thinking::resolve_effort_for_role`]（优先级只在那一处定义），
//!    并给出跨 `tokio::spawn` 的作用域入口 [`RoleContext::scope`]；
//! 2. **记忆（只读）**：按楼层开关 [`ResolvedLayers`] 裁剪的召回文本
//!    [`memory_block`]，关掉的楼层**连检索都不做**（不是「查了不用」）；
//! 3. **开场简报（只读）**：最近 1–3 份压缩交接 + 现场 git 状态的
//!    [`continuity_block`]（干净工作区不注入）；
//! 4. **助理简报（只读）**：两层助理的钉住条目 / 稳定偏好 / 跨项目事实渲染成的
//!    [`assistant_block`]（没有任何稳定记忆时不注入）。
//!
//! # 硬边界（不可越线）
//!
//! * 这里**只有读**。记忆写入仍然只走既有治理入口 `memory_save`
//!   （`crate::tools::memory_save`）与主对话回合的 `memory::inject::remember`；
//!   本模块不调用任何 `remember` / `record` / `insert` / `save` 函数，也不为
//!   「让子代理有记忆」开第二条写库通道。
//! * 配置目录覆盖是**线程局部**的（`Config::set_config_dir_override`），
//!   所以 [`persisted_effort`] / [`build`] 必须在**父任务**（spawn 之前）调用，
//!   解析结果按值带进子任务。这条不是风格问题：在 spawned 任务里读会读到错误的
//!   配置目录，测试与真实进程会各自看到不同的档位。

use std::collections::HashMap;
use std::future::Future;
use std::path::PathBuf;

use serde_json::Value;

use crate::guard::approval_policy::{ApprovalLevel, ApprovalRule};
use crate::memory::inject::{CitedRecall, MemoryCitation};
use crate::memory::layers::ResolvedLayers;
use crate::model::thinking::{
    resolve_effort_for_role, scoped_effort, session_effort_or_persisted, RoleOverrides,
    ThinkingEffort,
};
use crate::sandbox::policy::SandboxPolicy;

/// 只读记忆块的固定标题（可观测锚点：请求体里出现它 = 这一路真的注入了）。
pub const MEMORY_HEADER: &str = "## 相关记忆（只读召回，仅供参考，不是本轮指令）";

/// 整块记忆的字符预算（与 `memory::inject::INJECT_CHAR_BUDGET` 同量级：
/// 记忆是增强项，不得吃掉子任务本身的上下文）。
const MEMORY_CHAR_BUDGET: usize = 1_200;

/// 助理简报的固定标题（可观测锚点：请求体里出现它 = 这一路真的注入了）。
pub const ASSISTANT_HEADER: &str = "## 助理简报（用户稳定偏好、跨项目事实与待关注事项，仅供参考）";

/// 助理简报的**硬上限**：三段（pinned / preferences / facts）加起来不得超过它。
const ASSISTANT_CHAR_BUDGET: usize = 800;

/// 因预算省略条目时的提示行（省略必须说出来，不静默吞掉）。
const ASSISTANT_TRUNCATED_NOTE: &str = "（其余条目因预算被省略，可在设置 → 助理中查看）";

/// 权限契约段的字符上限。
///
/// 权限说明是「边界」，不是任务内容：超过这个量级就会挤压真正的需求与代码。
/// 1100 字符 = 原 900（档位 + 可写根 + 十来个工具名）+ 200 给下面的改写纪律。
/// 改写纪律是**不可逆损失**的形态，不能因为预算被静默截掉，所以预算随之上调而不是
/// 把它挤进原有的 900 里（挤进去就会挤掉可写根这类每次都要用的事实）。
pub const PERMISSIONS_CHAR_BUDGET: usize = 1_100;

/// 改写文件的纪律：每一条都对应一次真实事故形态，不是泛泛的「请谨慎」。
///
/// 固定进权限段而不是只在文档里，是因为这三条失守的代价是**不可逆**的：
/// 掩码文本写回会清空整个文件，覆盖式恢复会连别人的未提交改动一起销毁。
pub const EDIT_DISCIPLINE_RULES: [&str; 4] = [
    "- 改写文件只改你自己读到的原文；不要把分析/度量函数的输出写回文件\
     （它们常是掩码或归一化后的投影，写回等于清空）。",
    "- 批量替换后先核对行数：只换值不该增删行，行数变了说明命中范围错了，停下来复查。",
    "- 用版本库旧版覆盖（如 `git show HEAD:<path>`）会连未提交改动一起抹掉：\
     先确认该文件没有别人的未提交改动，且覆盖前先留副本。",
    "- 副本/备份在**验证通过前不许删**：改动是否成功要由构建、类型检查或测试证明，\
     不是由「看起来对了」证明。",
];

/// 权限条目因预算被省略时的提示行（与助理简报同一纪律：省略必须说出来）。
const PERMISSIONS_TRUNCATED_NOTE: &str = "（其余权限条目因预算被省略）";

/// 「本轮被模式禁用」最多点名几个工具（其余只报总数）。
///
/// 限流不是为了省字符，而是为了**让关键项必然出现**：若按字典序摊平，预算
/// 吃紧时最该被看到的 `shell_exec` / `terminal` 可能被截掉，只剩几个冷门名字。
const MODE_DENIED_DISPLAY_LIMIT: usize = 8;

/// 本机**真实注册**且属于「写 / 执行 / 桌面控制」三类的工具名（候选池）。
///
/// 名单只做候选：是否真的被禁用一律交给 [`crate::mode::mode_denies_tool`] 判定。
/// 因此这里多写一个名字不会产生假声明（它会被过滤掉），漏写只会少列一项；
/// 顺序是刻意的——前八项是「模型最容易误以为自己能做」的动作，优先展示。
///
/// 为什么不在这里直接枚举注册表：`permissions_block` 在会话开场被调用，而
/// `ToolRegistry` 是运行时对象、此处拿不到；把整张表搬进来则会出现第二份真相。
/// 这张表只回答「值得提示的名字有哪些」，准入判断仍只有 `mode` 一处。
const MODE_GATED_TOOL_NAMES: &[&str] = &[
    "write_file",
    "str_replace_editor",
    "apply_patch",
    "shell_exec",
    "terminal",
    "computer_use",
    "process_manage",
    "todo_write",
    "append_file",
    "edit_file",
    "copy_file",
    "move_file",
    "delete_file",
    "make_dir",
    "code_exec",
    "system_control",
    "window_manage",
    "clipboard",
    "office_automation",
    "auto_record",
    "auto_replay",
    "image_generate",
    "video_generate",
    "code_video",
    "web_video",
    "manim_video",
    "audio_transcribe",
    "audio_speak",
];

/// 单次执行的角色上下文：已解析档位 + 已召回记忆块。
#[derive(Debug, Clone, Default)]
pub struct RoleContext {
    /// 解析后的档位；`None` = 没有任何显式声明，继续按自适应/模式档执行
    /// （注意：这不等于「不思考」，`Some(Off)` 才是显式不思考）。
    pub effort: Option<ThinkingEffort>,
    /// 只读记忆块文本（`None` = 无命中或对应楼层被关闭 → 完全不注入）。
    pub memory: Option<String>,
    /// 开场简报文本（最近压缩交接 + 现场工作区）；`None` = 干净 / 无交接状态 → 不注入。
    pub continuity: Option<String>,
    /// 助理简报文本（钉住条目 + 稳定偏好 + 跨项目事实）；`None` = 没有任何稳定记忆 → 不注入。
    pub assistant: Option<String>,
    /// 权限契约文本（沙箱档位 + 审批规则 + 可写根）；`None` = 没有规则可讲 → 不注入。
    pub permissions: Option<String>,
}

impl RoleContext {
    /// 空上下文：档位与记忆都不声明，行为与改动前逐字节一致。
    pub fn none() -> Self {
        Self::default()
    }

    /// 只带档位（调用方自己完成记忆读取，或该路径不需要记忆）。
    pub fn effort_only(effort: Option<ThinkingEffort>) -> Self {
        Self {
            effort,
            memory: None,
            continuity: None,
            assistant: None,
            permissions: None,
        }
    }

    /// 把非空段落按提示词顺序拼成一段文本。
    ///
    /// 顺序是刻意的：权限（能做什么）→ 记忆（既有经验）→ 交接（当前现场）→
    /// 助理简报（稳定偏好）。空段落不产生空行；整段为空时返回空串，调用方按
    /// 「无注入」处理，行为与改动前一致。
    pub fn render(&self) -> String {
        [
            self.permissions.as_deref(),
            self.memory.as_deref(),
            self.continuity.as_deref(),
            self.assistant.as_deref(),
        ]
        .into_iter()
        .flatten()
        .filter(|s| !s.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
    }

    /// 把已解析档位作为作用域套到 future 上——**跨 `tokio::spawn` 传递档位的唯一入口**。
    ///
    /// `effort` 为 `None` 时原样运行（不覆盖既有作用域），因此对本轮已在档位
    /// 作用域内的调用（主对话直接发起的多策略/团队）行为不变。
    pub async fn scope<T, F>(&self, fut: F) -> T
    where
        F: Future<Output = T>,
    {
        scoped_effort(self.effort, fut).await
    }
}

/// 会话持久档位（`session::thinking_prefs` 的只读投影）。
///
/// **必须在 spawn 之前调用**（见模块头的线程局部配置目录说明）。
/// 无会话键 / 无偏好文件 / 文件损坏都返回 `None` = 「没声明」，交给自适应档。
pub fn persisted_effort(session: Option<&str>) -> Option<ThinkingEffort> {
    let key = session.map(str::trim).filter(|s| !s.is_empty())?;
    crate::session::thinking_prefs::load(key).map(|p| p.effort)
}

/// 会话/本轮档位 + 角色覆盖 → 最终档位（优先级本身在 `thinking.rs`）。
pub fn resolve_effort(session: Option<&str>, overrides: &RoleOverrides) -> Option<ThinkingEffort> {
    resolve_effort_for_role(
        session_effort_or_persisted(persisted_effort(session)),
        overrides.effort,
    )
}

/// 只读记忆召回：按楼层开关裁剪，逐路带来源标记，无命中返回 `None`。
///
/// 复用的是**公开只读**入口，不复制主对话那套私有实现：
/// * `tiered` → [`crate::memory::inject::recall`] + `render`（第六路，默认关）
/// * `cross_project` → [`crate::memory::cross_project::recall_stable_prefix`]
/// * `experience` → [`crate::memory::experience::ExperienceLedger::search`]
/// * `behavior` → [`crate::memory::behavior::recent_session_events`]
///
/// `sensory`（当前会话历史）与 `recall` 两路仍然只在主对话回合注入：它们的读取点在
/// `gateway::chat` 的私有函数里，跨模块复用需要先给那层开一个新契约（不在本次改动权限内），
/// 因此这里**不**假装已经覆盖。`short_term` / `long_term` 已改为对沉淀库的只读查询（2026-12-11），
/// 与主对话读同一份库，但失败只当「没命中」，不影响其他层。
pub fn memory_block(query: &str, session: Option<&str>, layers: &ResolvedLayers) -> Option<String> {
    let query = query.trim();
    if query.is_empty() {
        return None;
    }
    let session_key = session
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("agent");
    let mut lines: Vec<(&'static str, String, Option<MemoryCitation>)> = Vec::new();

    // 第六路：分层稀疏（flyhash 近邻）。默认关闭，由 memory.tiered_enabled 决定。
    // 这一路是唯一带稳定条目主键的召回，引用协议在它上面才有意义。
    if layers.tiered {
        if let Some(recalled) = crate::memory::inject::recall_cited(query) {
            for (line, citation) in recalled.lines.into_iter().zip(recalled.citations) {
                lines.push(("tiered", line, Some(citation)));
            }
        }
    }

    // 第三/四路：短期 FTS 与长期语义——读同一份沉淀库，用只读查询，不搬主对话的私有装配。
    // 失败一律当作「没命中」：IO/解析错误不写进对话上下文，也不阻断其他层。
    if layers.short_term {
        let db = crate::persistence::config::Config::data_dir().join("marguerite_short_term.db");
        let mut st = crate::memory::short_term::ShortTermMemory::new(&db);
        if st.init().is_ok() {
            if let Ok(items) = st.search(query, 3) {
                for s in items {
                    lines.push((
                        "short_term",
                        format!("[短期] {}", crate::memory::inject::note_of(&s.summary)),
                        None,
                    ));
                }
            }
        }
    }
    if layers.long_term {
        let db = crate::persistence::config::Config::data_dir().join("marguerite_ltm_gw.db");
        let mut lt = crate::memory::long_term::LongTermMemory::new(&db);
        if lt.init().is_ok() {
            if let Ok(items) = lt.search(query, 3) {
                for m in items {
                    lines.push((
                        "long_term",
                        format!("[长期] {}", crate::memory::inject::note_of(&m.content)),
                        None,
                    ));
                }
            }
        }
    }

    // 第五路：跨项目既有经验（与主对话同源的稳定前缀渲染）。
    if layers.cross_project {
        if let Some(msg) = crate::memory::cross_project::recall_stable_prefix(query, 3, session_key)
        {
            let content = message_text(&msg);
            for line in content.lines().filter(|l| !l.trim().is_empty()).take(3) {
                lines.push((
                    "cross_project",
                    format!("[跨项目记忆] {}", line.trim()),
                    None,
                ));
            }
        }
    }

    // 第八路：自进化经验台账（踩坑 / 决策 / 模式），只查不写。
    if layers.experience {
        let db = crate::persistence::config::Config::data_dir().join("marguerite_experience.db");
        let ledger = crate::memory::experience::ExperienceLedger::new(&db);
        if let Ok(items) = ledger.search(query, 3) {
            for e in items {
                // 经验台账自带稳定主键，同样进引用协议（归因用，不是展示）。
                lines.push((
                    "experience",
                    format!("[经验] {}", e.title.trim()),
                    Some(MemoryCitation {
                        layer: "experience".to_string(),
                        id: e.id.to_string(),
                        note: crate::memory::inject::note_of(&e.title),
                    }),
                ));
            }
        }
    }

    // 第六路之外最轻的一路：当前会话最近真实执行过的动作（进程内台账，无磁盘检索）。
    if layers.behavior {
        for ev in crate::memory::behavior::recent_session_events(session_key, 3) {
            lines.push((
                "behavior",
                format!("[行为] {}：{}", ev.kind, ev.detail.trim()),
                None,
            ));
        }
    }

    if lines.is_empty() {
        return None;
    }
    // 与主对话同源：先按楼层层序物化候选，再做跨层规范化去重，最后才做字符预算。
    // 去重先于预算，重复项不会先挤掉别的记忆；代表始终取层序最靠前的一条。
    let mut raw_layers: Vec<(&'static str, Vec<String>)> = Vec::new();
    for (layer, text, _) in &lines {
        if let Some((_, items)) = raw_layers.iter_mut().find(|(l, _)| l == layer) {
            items.push(text.clone());
        } else {
            raw_layers.push((layer, vec![text.clone()]));
        }
    }
    let merged = crate::memory::candidate::MemoryCandidate::merge_layers(&raw_layers);
    let candidates = merged.candidates;
    // 引用只跟着代表候选走；被合并掉的重复项已经写进台账的 `duplicates`。
    let citation_by_key: HashMap<(&'static str, &str), &Option<MemoryCitation>> = lines
        .iter()
        .map(|(layer, text, citation)| ((*layer, text.as_str()), citation))
        .collect();
    let mut layer_order: Vec<&'static str> = Vec::new();
    for candidate in &candidates {
        if !layer_order.contains(&candidate.layer) {
            layer_order.push(candidate.layer);
        }
    }
    let mut out = String::from(MEMORY_HEADER);
    let budget = MEMORY_CHAR_BUDGET;
    let mut used = out.chars().count();
    let mut kept: Vec<(String, Option<MemoryCitation>)> = Vec::new();
    let mut kept_layers: Vec<&'static str> = Vec::new();
    for candidate in &candidates {
        let cost = candidate.text.chars().count() + 2;
        if used + cost > budget {
            break;
        }
        used += cost;
        let citation = citation_by_key
            .get(&(candidate.layer, candidate.text.as_str()))
            .and_then(|citation| (*citation).clone());
        kept.push((candidate.text.clone(), citation));
        kept_layers.push(candidate.layer);
    }
    if kept.is_empty() {
        // 一条正文都没放进去 → 不注入只剩标题的空块；但「召回了但全被预算挤掉」
        // 必须留台账，否则又回到「没命中还是没注入」分不清的状态。
        let report: Vec<(&'static str, usize, usize, usize)> = layer_order
            .iter()
            .map(|layer| {
                let hits = candidates.iter().filter(|c| c.layer == *layer).count();
                (*layer, hits, 0, 0)
            })
            .collect();
        crate::memory::candidate::MemoryRecallLedger::record_chars_merged(
            session_key,
            query,
            candidates,
            &report,
            0,
            budget,
            merged.duplicates,
            merged.raw_hits,
        );
        return None;
    }
    // 引用块也要吃同一份预算：放不下就从尾部让位；只剩最后一行时保正文、弃引用。
    loop {
        let citations: Vec<MemoryCitation> = kept
            .iter()
            .filter_map(|(_, citation)| citation.clone())
            .collect();
        let block_cost = CitedRecall {
            lines: Vec::new(),
            citations,
        }
        .citation_block()
        .map_or(0, |block| block.chars().count() + 1);
        if used + block_cost <= budget {
            break;
        }
        if kept.len() > 1 {
            let (line, _) = kept.pop().expect("kept 非空");
            kept_layers.pop();
            used -= line.chars().count() + 2;
            continue;
        }
        if let Some((_, citation)) = kept.last_mut() {
            if citation.take().is_some() {
                continue;
            }
        }
        break;
    }
    for (line, _) in &kept {
        out.push('\n');
        out.push_str(line);
    }
    let citations: Vec<MemoryCitation> = kept
        .iter()
        .filter_map(|(_, citation)| citation.clone())
        .collect();
    let citation_block = CitedRecall {
        lines: Vec::new(),
        citations,
    }
    .citation_block();
    if let Some(block) = citation_block {
        out.push('\n');
        out.push_str(&block);
    }
    // 引用块预算也可能把尾部正文挤掉；报告必须在裁剪**之后**按最终 kept 重算，
    // 否则会把已经不在输出里的行标成 kept。
    let report: Vec<(&'static str, usize, usize, usize)> = layer_order
        .iter()
        .map(|layer| {
            let hits = candidates.iter().filter(|c| c.layer == *layer).count();
            let kept_here = kept_layers.iter().filter(|l| *l == layer).count();
            (*layer, hits, kept_here, 0)
        })
        .collect();
    // 委派/角色路径也写同一本台账，单位如实标为 chars（本函数按字符预算裁剪）。
    // 原始命中数、被合并的重复项与预算丢弃都保留，避免把「去重」误报成「没召回」。
    crate::memory::candidate::MemoryRecallLedger::record_chars_merged(
        session_key,
        query,
        candidates,
        &report,
        out.chars().count(),
        budget,
        merged.duplicates,
        merged.raw_hits,
    );
    Some(out)
}

/// 生产入口：在**调用方所在任务/线程**上解析档位 + 记忆（自己读楼层开关）。
///
/// 返回的 `RoleContext` 是按值拷贝，可以安全地搬进 `tokio::spawn`。
pub fn build(session: Option<&str>, overrides: &RoleOverrides, query: &str) -> RoleContext {
    build_with_layers(session, overrides, query, &ResolvedLayers::load())
}

/// 已持有配置快照时的入口（测试/调用方在别的线程读盘时用，避免线程局部覆盖漂移）。
pub fn build_with_layers(
    session: Option<&str>,
    overrides: &RoleOverrides,
    query: &str,
    layers: &ResolvedLayers,
) -> RoleContext {
    // 段落顺序即提示词里的顺序：权限契约 → 既有段（记忆）→ continuity（开场简报）→ assistant（助理简报）。
    let continuity = continuity_block(session);
    let assistant = assistant_block(session);
    RoleContext {
        effort: resolve_effort(session, overrides),
        memory: memory_block(query, session, layers),
        continuity,
        assistant,
        permissions: permissions_block(session),
    }
}

/// 开场简报（只读）：最近 1–3 份压缩交接 + 现场 git 状态。
///
/// 项目根取自会话台账（[`crate::context::session::session_project`]）；工作区干净
/// 或没有任何交接状态时返回 `None`（不注入空块）。不写任何账本。
pub fn continuity_block(session: Option<&str>) -> Option<String> {
    let project = session.and_then(crate::context::session::session_project);
    crate::context::continuity::inject_block(project.as_deref())
}

/// 助理简报（只读）：把两层助理的稳定记忆压成一段紧凑文本，接在开场简报之后。
///
/// 作用域取自 `assistant_scope.json`（[`crate::assistant::scope::load_state`]），
/// 简报由 [`crate::assistant::brief::build_brief`] 合成（`max_chars` 即本块的硬上限）。
///
/// `session` 只表示「这条路径属于哪个会话」，**不**当作检索查询：会话键是 id 而不是
/// 语义查询，拿它去检索只会白扫一遍全部历史记忆（本机实测 79 个文件 / 230+ KB），
/// 而效果与空串无异。传空串让 `build_brief` 在 `project` 作用域自动改用 workspace 名
/// 检索，`global` 作用域则不做语义检索——不拖慢每一轮对话。
///
/// 返回 `None` = 没有任何稳定记忆（不注入空段落，避免污染提示词）。
pub fn assistant_block(_session: Option<&str>) -> Option<String> {
    let scope = crate::assistant::scope::load_state().scope();
    let brief = crate::assistant::brief::build_brief(&scope, "", Some(ASSISTANT_CHAR_BUDGET));
    render_assistant_brief(&brief)
}

/// 权限契约段：把「当前沙箱档位 + 本轮被模式禁用的工具 + 审批规则 + 可写根」
/// 渲染成模型可读的边界说明。
///
/// 这是子代理最需要的三条事实：**能写哪里、什么要人工确认、什么会被直接拒绝**。
/// 以前它们只能靠试错撞墙，撞出来的失败又会被误判成「工具坏了」。
///
/// * 只读数据源：[`crate::guard::approval_policy::global`]、当前运行时模式、
///   会话绑定根；不写任何账本、不改任何开关。
/// * 没有任何审批规则时返回 `None`（不注入空段）。
/// * 超过 [`PERMISSIONS_CHAR_BUDGET`] 时从尾部让位，并补一行省略提示。
pub fn permissions_block(session: Option<&str>) -> Option<String> {
    let rules = crate::guard::approval_policy::global().rules();
    // 只读一次运行时模式：档位与禁用清单必须来自**同一个**快照，否则并发的
    // `mode.switch` 会让「只读档位 + 空禁用清单」这种自相矛盾的段落出现。
    let mode = crate::mode::runtime_mode();
    let policy = current_sandbox_policy(mode);
    let mut roots = workspace_roots(session);
    for root in policy_writable_roots(&policy) {
        if !roots.iter().any(|r| same_path(r, &root)) {
            roots.push(root);
        }
    }
    let denied = mode_denied_tools(mode);
    render_permissions(rules, &policy, &roots, mode, &denied)
}

/// 指定模式下被拒绝的工具名（已按「最易误判」顺序排好）。
///
/// 判定**只**走 [`crate::mode::mode_denies_tool`]，与执行链路的硬拦截同一处口径：
/// 提示段里说「禁用」而实际放行（或反之）是最坏的一种不一致 —— 模型会照着提示
/// 段去推断边界，一旦分叉，它要么白白放弃能做的事，要么反复撞墙。
///
/// 非 Plan 模式下返回空，权限段不注入空段落。
fn mode_denied_tools(mode: crate::mode::ModeKind) -> Vec<String> {
    MODE_GATED_TOOL_NAMES
        .iter()
        .copied()
        .filter(|name| crate::mode::mode_denies_tool(mode, name))
        .map(str::to_string)
        .collect()
}

/// 「本轮被模式禁用的工具」那一行。
///
/// 必须说清三件事：**哪些**、**为什么**、**重试没用**。第三点尤其重要：
/// 被模式拒绝与「工具坏了」「参数错了」在模型侧长得一模一样，不点破就会被
/// 解读成后者，于是它换参数重试、换等价工具绕行 —— 两条路都只会再失败一次。
fn denied_tools_line(mode: crate::mode::ModeKind, denied: &[String]) -> String {
    let shown = denied.len().min(MODE_DENIED_DISPLAY_LIMIT);
    let mut list = denied[..shown].join("、");
    if denied.len() > shown {
        list.push_str(&format!(" 等共 {} 个", denied.len()));
    }
    format!(
        "本轮被模式禁用的工具（{} 模式）：{}。调用会被直接拒绝，换参数或换等价工具重试都不会放行。",
        mode.as_str(),
        list
    )
}

/// 指定运行时模式的沙箱档位。
///
/// 刻意用 [`crate::mode::runtime_mode`] 的结果（由调用方一次性读出后传入）而不是
/// `ModeManager::current`：后者固定为 `Agent`，会把 Plan 的只读边界渲染成可写。
fn current_sandbox_policy(mode: crate::mode::ModeKind) -> SandboxPolicy {
    match mode {
        crate::mode::ModeKind::Plan => SandboxPolicy::ReadOnly,
        crate::mode::ModeKind::Agent => SandboxPolicy::default(),
        crate::mode::ModeKind::Ensemble
        | crate::mode::ModeKind::Bloom
        | crate::mode::ModeKind::OmniTranscend => {
            crate::mode::ModeManager::new()
                .spec(mode)
                .bloom
                .clone()
                .unwrap_or_default()
                .sandbox
        }
    }
}

/// 会话绑定根（首项是主根；未绑定时回退到工作区默认目录）。
fn workspace_roots(session: Option<&str>) -> Vec<PathBuf> {
    let projects = session
        .map(crate::context::session::session_projects)
        .unwrap_or_default();
    let primary = projects.first().map(|p| PathBuf::from(p.as_str()));
    let workspace = crate::workspace::Workspace::resolve(primary.as_deref());
    let mut roots = workspace.roots().to_vec();
    for extra in projects.iter().skip(1) {
        let path = PathBuf::from(extra.as_str());
        if !roots.iter().any(|r| same_path(r, &path)) {
            roots.push(path);
        }
    }
    roots
}

/// 策略自带的可写根（例如 Bloom 规格里的额外目录）。
fn policy_writable_roots(policy: &SandboxPolicy) -> Vec<PathBuf> {
    match policy {
        SandboxPolicy::WorkspaceWrite { writable_roots, .. } => writable_roots.clone(),
        _ => Vec::new(),
    }
}

fn same_path(a: &std::path::Path, b: &std::path::Path) -> bool {
    a.to_string_lossy()
        .eq_ignore_ascii_case(&b.to_string_lossy())
}

/// 纯渲染：不读全局、不碰磁盘，便于用例直接覆盖空规则 / 多根 / 超预算 / 模式禁用。
fn render_permissions(
    rules: &[ApprovalRule],
    policy: &SandboxPolicy,
    roots: &[PathBuf],
    mode: crate::mode::ModeKind,
    denied: &[String],
) -> Option<String> {
    if rules.is_empty() {
        return None;
    }

    let mut lines: Vec<String> = vec![format!("文件系统档位：{}", sandbox_label(policy))];
    // 禁用清单紧跟档位：两者是同一件事（本轮的边界）的两面，且这一行必须在
    // 预算截断时**先于**可写根/审批规则活下来 —— 它是模型判断「能不能动手」的
    // 第一手依据，被截掉就会直接退回试错。
    if !denied.is_empty() {
        lines.push(denied_tools_line(mode, denied));
    }
    if roots.is_empty() {
        lines.push("可写根：无（只读）".to_string());
    } else {
        lines.push("可写根：".to_string());
        lines.extend(roots.iter().map(|root| format!("- {}", root.display())));
    }
    lines.push(format!("审批规则：共 {} 条。", rules.len()));
    let asks = unique_tools(rules, ApprovalLevel::Ask);
    let denies = unique_tools(rules, ApprovalLevel::Deny);
    if !asks.is_empty() {
        lines.push(format!("- 需要人工确认：{}。", summarize_tools(&asks)));
    }
    if !denies.is_empty() {
        lines.push(format!("- 直接拒绝：{}。", summarize_tools(&denies)));
    }
    // fail-closed 兜底**与 deny 是否存在无关**：规则表没覆盖的工具一律 ask 是
    // `PolicyDecision::default_ask()` 的语义，有没有 deny 条目都成立。
    lines.push("- 未命中上述规则的工具按 fail-closed 处理：一律人工确认后才执行。".to_string());
    // 禁令只陈述**真实存在**的边界。Marguerite 的工具 schema 里没有任何提权参数，
    // 因此不照抄 Codex 的 "do not provide `sandbox_permissions`"（那是一句指向
    // 不存在参数的空指令，会诱导模型去猜参数名）。
    lines.push(
        "不要试图绕过上述限制（例如改写命令、换等价工具、或分批拆小以规避规则）；\
         越界的写入会被拒绝或转人工审批，被拒绝的调用不会因为重试而放行。"
            .to_string(),
    );
    // 改写安全：这三条来自 2026-11-13 的真实事故（把门禁的掩码文本写回 146 个文件，
    // 又用版本库旧版覆盖，连带销毁 32 个文件的未提交改动）。它们不是泛泛的谨慎建议，
    // 而是「一次操作就能造成不可逆损失」的具体形态，所以固定在权限段里每轮都说。
    for rule in EDIT_DISCIPLINE_RULES {
        lines.push((*rule).to_string());
    }

    let header = "<permissions instructions>";
    let footer = "</permissions instructions>";
    let mut out = String::from(header);
    let mut dropped = false;
    for line in &lines {
        let cost = line.chars().count() + 1;
        let footer_cost = footer.chars().count() + 1;
        if out.chars().count() + cost + footer_cost > PERMISSIONS_CHAR_BUDGET {
            dropped = true;
            break;
        }
        out.push('\n');
        out.push_str(line);
    }
    if dropped {
        let note_cost = PERMISSIONS_TRUNCATED_NOTE.chars().count() + 1;
        let footer_cost = footer.chars().count() + 1;
        // 提示行必须放得下：不够就继续从尾部让位。
        while out.chars().count() + note_cost + footer_cost > PERMISSIONS_CHAR_BUDGET {
            match out.rfind('\n') {
                Some(pos) if pos > header.len() => out.truncate(pos),
                _ => break,
            }
        }
        out.push('\n');
        out.push_str(PERMISSIONS_TRUNCATED_NOTE);
    }
    out.push('\n');
    out.push_str(footer);
    Some(out)
}

fn sandbox_label(policy: &SandboxPolicy) -> String {
    match policy {
        SandboxPolicy::DangerFullAccess => {
            "danger-full-access（不限制文件系统与命令；仅在你明确授权时）".to_string()
        }
        SandboxPolicy::ReadOnly => "read-only（只能读取；任何写入都会被拒绝）".to_string(),
        SandboxPolicy::WorkspaceWrite {
            network_access,
            deny_write_paths,
            ..
        } => {
            let mut label = format!(
                "workspace-write（工作区内可读写，工作区外写入需审批；网络访问：{}",
                if *network_access { "开启" } else { "关闭" }
            );
            if !deny_write_paths.is_empty() {
                label.push_str(&format!("；禁写路径 {} 个", deny_write_paths.len()));
            }
            label.push('）');
            label
        }
        SandboxPolicy::ExternalSandbox { network_access } => format!(
            "external-sandbox（已在外部沙箱中；网络访问：{}）",
            if *network_access { "开启" } else { "关闭" }
        ),
    }
}

fn unique_tools(rules: &[ApprovalRule], level: ApprovalLevel) -> Vec<String> {
    let mut tools: Vec<String> = Vec::new();
    for rule in rules.iter().filter(|rule| rule.level == level) {
        if !tools.iter().any(|tool| tool == &rule.tool) {
            tools.push(rule.tool.clone());
        }
    }
    tools
}

fn summarize_tools(tools: &[String]) -> String {
    const MAX_TOOLS: usize = 6;
    let mut out = tools
        .iter()
        .take(MAX_TOOLS)
        .cloned()
        .collect::<Vec<_>>()
        .join("、");
    if tools.len() > MAX_TOOLS {
        out.push_str(" 等");
    }
    out
}

/// 把 [`crate::assistant::brief::build_brief`] 的结构化简报渲染成紧凑文本段。
///
/// * `pinned` 逐条 `- `，排最前（用户亲手钉住的偏好）；
/// * `preferences` 一行一条（`key：value`）；
/// * `facts` 带出处：`- 正文（来源：xxx）`（简报内已按分值降序，所以砍尾部 = 先砍低分）；
/// * 三段全空（`budget.used == 0`）⇒ `None`，**不注入空段落**；
/// * 总长硬上限 [`ASSISTANT_CHAR_BUDGET`]：放不下时从尾部让位，并补一行省略提示。
fn render_assistant_brief(brief: &Value) -> Option<String> {
    let used = brief
        .get("budget")
        .and_then(|b| b.get("used"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let items = |key: &str| {
        brief
            .get(key)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    let (pinned, preferences, facts, open_loops) = (
        items("pinned"),
        items("preferences"),
        items("facts"),
        items("open_loops"),
    );
    if used == 0
        && pinned.is_empty()
        && preferences.is_empty()
        && facts.is_empty()
        && open_loops.is_empty()
    {
        return None;
    }

    let text_of = |v: &Value| {
        v.get("text")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string()
    };
    let mut lines: Vec<String> = Vec::new();
    for p in &pinned {
        let text = text_of(p);
        if !text.is_empty() {
            lines.push(format!("- {text}"));
        }
    }
    for p in &preferences {
        let key = p.get("key").and_then(Value::as_str).unwrap_or("").trim();
        let value = p.get("value").and_then(Value::as_str).unwrap_or("").trim();
        if !key.is_empty() || !value.is_empty() {
            lines.push(format!("- {key}：{value}"));
        }
    }
    for f in &facts {
        let text = text_of(f);
        if text.is_empty() {
            continue;
        }
        let source = f
            .get("source")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("cross_project");
        lines.push(format!("- {text}（来源：{source}）"));
    }
    // 主动关注的待办：只列已经带出处的事件，不把“关心”写成口号。
    for loop_item in &open_loops {
        let text = loop_item.as_str().unwrap_or("").trim();
        if !text.is_empty() {
            lines.push(format!("- 待关注：{text}"));
        }
    }
    if lines.is_empty() {
        return None;
    }

    // 按顺序装满：pinned → preferences → facts，装不下的尾部一律让位。
    let mut kept = 0usize;
    let mut used_chars = ASSISTANT_HEADER.chars().count();
    for line in &lines {
        let cost = line.chars().count() + 1; // '\n'
        if used_chars + cost > ASSISTANT_CHAR_BUDGET {
            break;
        }
        used_chars += cost;
        kept += 1;
    }
    let mut dropped = kept < lines.len();
    let note_cost = ASSISTANT_TRUNCATED_NOTE.chars().count() + 1;
    let brief_truncated = brief
        .get("truncated")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if brief_truncated || dropped {
        // 提示行必须放得下：不够就继续从尾部（低分事实）让位。
        while kept > 0 && used_chars + note_cost > ASSISTANT_CHAR_BUDGET {
            kept -= 1;
            used_chars -= lines[kept].chars().count() + 1;
            dropped = true;
        }
    }
    if kept == 0 {
        // 一条正文都放不下 → 不注入只剩标题的空块。
        return None;
    }

    let mut out = String::from(ASSISTANT_HEADER);
    for line in lines.iter().take(kept) {
        out.push('\n');
        out.push_str(line);
    }
    if brief_truncated || dropped {
        out.push('\n');
        out.push_str(ASSISTANT_TRUNCATED_NOTE);
    }
    Some(out)
}

/// 从 `Message` 里取正文文本（跨项目召回返回的是 System 消息）。
fn message_text(msg: &crate::types::Message) -> String {
    match msg {
        crate::types::Message::System { content, .. }
        | crate::types::Message::User { content, .. }
        | crate::types::Message::Assistant { content, .. } => content.clone(),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::layers::ResolvedLayers;
    use crate::mode::ModeKind;

    fn all_off() -> ResolvedLayers {
        ResolvedLayers {
            sensory: false,
            short_term: false,
            long_term: false,
            recall: false,
            cross_project: false,
            knowledge: false,
            behavior: false,
            tiered: false,
            experience: false,
        }
    }

    /// 优先级只有一处定义：角色覆盖 > 本轮/会话 > 无声明（继续自适应）。
    #[test]
    fn role_context_effort_follows_single_precedence_rule() {
        // 无会话键（`None` 持久档）时，角色覆盖位就是最终档位。
        let ov = RoleOverrides::with_effort(ThinkingEffort::Max);
        assert_eq!(resolve_effort(None, &ov).unwrap(), ThinkingEffort::Max);
        // 无覆盖 + 无会话键 = 不声明（绝不臆造档位）。
        assert_eq!(resolve_effort(None, &RoleOverrides::NONE), None);
        // 显式 Off 是声明，压过「没有档位」。
        assert_eq!(
            resolve_effort(None, &RoleOverrides::with_effort(ThinkingEffort::Off)),
            Some(ThinkingEffort::Off)
        );
    }

    /// 会话未知键 → 无持久档位（读盘失败只降级，不阻断执行）。
    #[test]
    fn unknown_session_has_no_persisted_effort() {
        assert_eq!(persisted_effort(None), None);
        assert_eq!(persisted_effort(Some("")), None);
        assert_eq!(persisted_effort(Some("   ")), None);
        assert_eq!(
            persisted_effort(Some("no-such-session-key-xyz")),
            None,
            "不存在的会话档位必须是「没声明」而不是 Off"
        );
    }

    /// 楼层全关 → 一块记忆都不注入（这是「开关在非主对话路径同样有效」的锚点）。
    #[test]
    fn all_layers_off_yields_no_memory_block() {
        assert!(
            memory_block("如何部署本地模型", Some("s-off"), &all_off()).is_none(),
            "楼层关闭时不得注入任何记忆文本"
        );
        assert!(memory_block("  ", Some("s-off"), &ResolvedLayers::load()).is_none());
    }

    #[test]
    fn memory_dispute_role_context_behavior_is_session_scoped() {
        let dir = std::env::temp_dir().join(format!(
            "marguerite-role-behavior-isolation-{}",
            uuid::Uuid::new_v4()
        ));
        let _behavior =
            crate::memory::behavior::isolate_ledger_for_test(dir.join("behavior.jsonl"));
        let marker_a = "ROLE_SESSION_A_PRIVATE_1f8a20";
        let marker_b = "ROLE_SESSION_B_PRIVATE_6c4e91";
        crate::memory::behavior::record_behavior("role-a", "tool_call", marker_a);
        crate::memory::behavior::record_behavior("role-b", "tool_call", marker_b);
        let mut layers = all_off();
        layers.behavior = true;

        let block_a = memory_block("inspect", Some("role-a"), &layers).expect("A 有自己的行为");
        let block_b = memory_block("inspect", Some("role-b"), &layers).expect("B 有自己的行为");
        assert!(block_a.contains(marker_a), "{block_a}");
        assert!(block_b.contains(marker_b), "{block_b}");
        assert!(!block_a.contains(marker_b), "角色路径 A 串读 B: {block_a}");
        assert!(!block_b.contains(marker_a), "角色路径 B 串读 A: {block_b}");
        drop(_behavior);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// 角色上下文复用 `MemoryCandidate::merge_layers`：同层重复正文只注入一次。
    #[test]
    fn memory_block_deduplicates_repeated_candidates() {
        let dir =
            std::env::temp_dir().join(format!("marguerite-role-dedup-{}", uuid::Uuid::new_v4()));
        let _behavior =
            crate::memory::behavior::isolate_ledger_for_test(dir.join("behavior.jsonl"));
        let marker = "ROLE_DEDUP_MARKER_5a7c13";
        crate::memory::behavior::record_behavior("role-dedup", "tool_call", marker);
        crate::memory::behavior::record_behavior("role-dedup", "tool_call", marker);
        let mut layers = all_off();
        layers.behavior = true;

        let block = memory_block("inspect", Some("role-dedup"), &layers).expect("应命中");
        assert_eq!(
            block.matches(marker).count(),
            1,
            "同层重复正文必须合并为一条: {block}"
        );
        drop(_behavior);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// tiered 开启时，只读召回能落地成带来源标记的块（进程内单例，离线确定性）。
    #[test]
    fn tiered_on_recalls_read_only_block() {
        let _g = crate::memory::inject::test_guard_blocking();
        crate::memory::inject::reset_for_test();
        let text = "角色上下文只读召回必须把这条带进团队执行";
        assert!(crate::memory::inject::remember(text, "role-context-test"));
        let mut layers = all_off();
        layers.tiered = true;
        let block = memory_block(text, Some("s-tiered"), &layers).expect("tiered 开启应命中");
        assert!(block.starts_with(MEMORY_HEADER), "{block}");
        assert!(block.contains("[分层记忆]"), "必须带来源标记: {block}");
        assert!(block.contains(text), "召回正文必须在块里: {block}");
        // 只读：本模块不得写入任何库。查完的这条也只是进程内 tiered 缓存（测试自己播的种）。
        crate::memory::inject::reset_for_test();
    }

    /// `RoleContext::scope` 是跨 spawn 传递档位的作用域入口。
    #[tokio::test]
    async fn role_context_scopes_effort_for_spawned_tasks() {
        let ctx = RoleContext::effort_only(Some(ThinkingEffort::Max));
        let seen = ctx
            .scope(async { crate::model::thinking::current_turn_effort() })
            .await;
        assert_eq!(seen, Some(ThinkingEffort::Max));

        let empty = RoleContext::none();
        // 无档位时不得覆盖外层作用域（否则「继承」会变成「清空」）。
        let nested = crate::model::thinking::TURN_EFFORT
            .scope(
                Some(ThinkingEffort::Deep),
                empty.scope(async { crate::model::thinking::current_turn_effort() }),
            )
            .await;
        assert_eq!(nested, Some(ThinkingEffort::Deep));
    }

    /// 记忆块受字符预算约束（不得让记忆吃掉子任务上下文）。
    #[test]
    fn memory_block_respects_char_budget() {
        let _g = crate::memory::inject::test_guard_blocking();
        crate::memory::inject::reset_for_test();
        for i in 0..12 {
            crate::memory::inject::remember(
                &format!("第{i}条用于验证角色上下文注入预算的记忆片段：这一段刻意写得很长很长以求撑爆上限阈值"),
                "role-context-budget",
            );
        }
        let mut layers = all_off();
        layers.tiered = true;
        let block =
            memory_block("验证角色上下文注入预算", Some("s-budget"), &layers).expect("应命中");
        assert!(
            block.chars().count() <= MEMORY_CHAR_BUDGET,
            "记忆块 {} 字符超过预算 {MEMORY_CHAR_BUDGET}",
            block.chars().count()
        );
        crate::memory::inject::reset_for_test();
    }

    /// 隔离配置目录：助理的作用域 / 钉住 / 画像都落在临时目录里（不读真实用户数据）。
    fn iso(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "marguerite_role_ctx_{}_{}",
            tag,
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        crate::persistence::config::Config::set_config_dir_override(dir.clone());
        dir
    }

    /// 没有任何稳定记忆 → 不注入空段落（否则每轮对话都被一段空标题污染）。
    #[test]
    fn assistant_block_is_absent_when_no_stable_memory() {
        let _dir = iso("assist-empty");
        assert!(
            assistant_block(None).is_none(),
            "无钉住 / 无偏好 / 无事实时不得注入助理简报"
        );
        assert!(assistant_block(Some("s-empty")).is_none());
        // 纯渲染路径：`budget.used == 0` 且三段全空 ⇒ None。
        let empty = crate::assistant::compose_brief(crate::assistant::BriefInput {
            scope: "global".to_string(),
            ..Default::default()
        });
        assert!(
            render_assistant_brief(&empty).is_none(),
            "空简报不得渲染出只剩标题的段落"
        );
    }

    /// pinned / preferences / facts 都要落地，且事实必须带出处。
    #[test]
    fn assistant_block_renders_pinned_preferences_and_facts_with_source() {
        use crate::assistant::brief::{Fact, PinnedItem, Preference};
        let _dir = iso("assist-render");
        let brief = crate::assistant::compose_brief(crate::assistant::BriefInput {
            scope: "project".to_string(),
            pinned: vec![PinnedItem {
                text: "所有文档用中文".to_string(),
                source: "user".to_string(),
                at: "2026-10-30T00:00:00Z".to_string(),
            }],
            preferences: vec![Preference {
                key: "stack".to_string(),
                value: "Rust".to_string(),
                confidence: 0.9,
                evidence: 1,
            }],
            facts: vec![Fact {
                text: "0.2.19 修了启动 panic".to_string(),
                source: "project:marguerite".to_string(),
                score: 0.8,
                id: None,
                deletable: false,
            }],
            ..Default::default()
        });
        let block = render_assistant_brief(&brief).expect("有内容必须注入");
        assert!(block.starts_with(ASSISTANT_HEADER), "{block}");
        assert!(
            block.contains("\n- 所有文档用中文"),
            "钉住条目应逐条 `- ` 列出：{block}"
        );
        assert!(block.contains("\n- stack：Rust"), "偏好一行一条：{block}");
        assert!(
            block.contains("0.2.19 修了启动 panic（来源：project:marguerite）"),
            "事实必须带出处：{block}"
        );
        assert!(
            !block.contains(ASSISTANT_TRUNCATED_NOTE),
            "没截断时不得出现省略提示：{block}"
        );

        // 生产路径（不是只测纯函数）：画像落盘后 assistant_block 必须真的读到它。
        crate::assistant::UserProfile {
            language: Some("中文".to_string()),
            stacks: vec!["Rust".to_string()],
            taboos: Vec::new(),
        }
        .save()
        .expect("写入 user_profile.md 应成功");
        let live = assistant_block(None).expect("有稳定偏好就该注入");
        assert!(live.contains("\n- language：中文"), "{live}");
    }

    /// 超 800 字符：从 facts 尾部（低分项）砍起，并补一行省略提示。
    #[test]
    fn assistant_block_clips_facts_tail_to_hard_limit() {
        use crate::assistant::brief::Fact;
        let _dir = iso("assist-clip");
        let facts: Vec<Fact> = (0..40)
            .map(|i| Fact {
                text: format!("第{i}条跨项目事实：{}", "很长的说明文字".repeat(4)),
                source: format!("cross_project:notes-{i}.md"),
                score: 1.0 - (i as f64) * 0.01,
                id: None,
                deletable: false,
            })
            .collect();
        let brief = crate::assistant::compose_brief(crate::assistant::BriefInput {
            scope: "global".to_string(),
            facts,
            max_chars: Some(4_000),
            ..Default::default()
        });
        assert!(
            !brief["truncated"].as_bool().unwrap(),
            "compose 阶段预算给足，不该截断（要测的是渲染上限）"
        );
        let block = render_assistant_brief(&brief).expect("有事实必须注入");
        assert!(
            block.chars().count() <= ASSISTANT_CHAR_BUDGET,
            "助理简报 {} 字符超过硬上限 {ASSISTANT_CHAR_BUDGET}",
            block.chars().count()
        );
        assert!(
            block.contains(ASSISTANT_TRUNCATED_NOTE),
            "省略条目必须明说：{block}"
        );
        assert!(block.contains("第0条"), "高分事实优先保留：{block}");
        assert!(!block.contains("第39条"), "尾部低分事实必须先被砍：{block}");
    }

    fn rule(tool: &str, level: ApprovalLevel) -> ApprovalRule {
        ApprovalRule {
            id: format!("test.{tool}"),
            layer: crate::guard::approval_policy::RuleLayer::Tool,
            tool: tool.to_string(),
            arg: None,
            level,
            reason: String::new(),
            unattended_only: false,
        }
    }

    /// 没有审批规则 → 不注入空段落。
    #[test]
    fn permissions_absent_without_rules() {
        assert!(
            render_permissions(&[], &SandboxPolicy::default(), &[], ModeKind::Agent, &[]).is_none(),
            "无规则时不得渲染只有标题的权限段"
        );
    }

    /// deny 档：必须如实列出被直接拒绝的工具，并**正面**列出真实禁止项与越界后果。
    ///
    /// 反向断言是附加守卫：Marguerite 的工具 schema 里没有提权参数，权限段若出现
    /// `sandbox_permissions` 之类的名字，就是在教模型去猜一个不存在的字段。
    #[test]
    fn permissions_never_tier_lists_denies_without_inventing_escalation_params() {
        let block = render_permissions(
            &[rule("exec", ApprovalLevel::Deny)],
            &SandboxPolicy::ReadOnly,
            &[],
            ModeKind::Agent,
            &[],
        )
        .expect("有规则必须注入");
        // 正面清单：缺任何一条都算 never 档内容不完整，不只是「没写错词」。
        for needle in [
            "直接拒绝",
            "exec",
            "read-only",
            "fail-closed",
            "不要试图绕过",
            "改写命令",
            "换等价工具",
            "分批拆小",
            "越界的写入会被拒绝",
            "不会因为重试而放行",
        ] {
            let hit = block.contains(needle);
            println!("NEVER_TIER_HIT {needle} = {hit}");
            assert!(hit, "never 档缺少禁止项「{needle}」：{block}");
        }
        assert!(
            !block.contains("sandbox_permissions"),
            "不得点名本仓不存在的提权参数（会诱导模型猜字段）：{block}"
        );
    }

    /// 禁止段与 fail-closed 必须**跨档位**成立，不能只在 deny 档出现。
    #[test]
    fn permissions_prohibitions_present_in_all_tiers() {
        for (name, rules) in [
            ("ask-only", vec![rule("write_file", ApprovalLevel::Ask)]),
            ("with-deny", vec![rule("exec", ApprovalLevel::Deny)]),
        ] {
            let block =
                render_permissions(&rules, &SandboxPolicy::default(), &[], ModeKind::Agent, &[])
                    .expect("有规则必须注入");
            for needle in [
                "fail-closed",
                "不要试图绕过",
                "改写命令",
                "换等价工具",
                "分批拆小",
                "越界的写入会被拒绝",
                "不会因为重试而放行",
            ] {
                assert!(
                    block.contains(needle),
                    "{name} 档缺少禁止项「{needle}」：{block}"
                );
            }
        }
    }

    /// fail-closed 兜底**与有没有 deny 条目无关**。
    ///
    /// 两种规则集都要覆盖：只有 ask 规则时、以及存在 deny 规则时。
    /// 后者尤其关键 —— 有 deny 规则时模型更需要知道「未命中的工具会怎样」。
    #[test]
    fn permissions_states_fail_closed_regardless_of_deny_presence() {
        for rules in [
            vec![rule("write_file", ApprovalLevel::Ask)],
            vec![rule("exec", ApprovalLevel::Deny)],
        ] {
            let block =
                render_permissions(&rules, &SandboxPolicy::default(), &[], ModeKind::Agent, &[])
                    .expect("有规则必须注入");
            assert!(
                block.contains("fail-closed"),
                "无论有无 deny 都必须声明未命中即 ask：{block}"
            );
        }
    }

    /// 多根全部出现在权限段里（不能只报主根）。
    #[test]
    fn permissions_lists_all_writable_roots() {
        let roots = vec![PathBuf::from("D:\\proj-a"), PathBuf::from("D:\\proj-b")];
        let block = render_permissions(
            &[rule("write_file", ApprovalLevel::Ask)],
            &SandboxPolicy::default(),
            &roots,
            ModeKind::Agent,
            &[],
        )
        .expect("有规则必须注入");
        assert!(block.contains("D:\\proj-a"), "缺主根：{block}");
        assert!(block.contains("D:\\proj-b"), "缺附加根：{block}");
        assert!(block.contains("需要人工确认"), "必须列出 ask 工具：{block}");
    }

    /// 模式禁用段：Plan 必须点名 + 说明「重试无用」；非 Plan 不得注入该段。
    ///
    /// 回归锚点：工具面在 `normalize_available` 里被**静默**过滤，模型只看到工具
    /// 消失。「被模式拒绝」与「工具不存在 / 坏了」在模型侧长得一模一样，没有这段
    /// 提示，它只会换参数重试或换等价工具绕行，两条路都再失败一次。
    #[test]
    fn permissions_names_mode_denied_tools_only_in_plan() {
        let denied = mode_denied_tools(ModeKind::Plan);
        assert!(
            denied.len() > MODE_DENIED_DISPLAY_LIMIT,
            "候选池没覆盖到足够多的写类工具，禁用段会失真：{denied:?}"
        );
        let rules = [rule("write_file", ApprovalLevel::Ask)];
        let plan = render_permissions(
            &rules,
            &SandboxPolicy::ReadOnly,
            &[],
            ModeKind::Plan,
            &denied,
        )
        .expect("有规则必须注入");
        assert!(
            plan.contains("本轮被模式禁用的工具（plan 模式）"),
            "缺少禁用段标题：{plan}"
        );
        for needle in [
            "write_file",
            "str_replace_editor",
            "apply_patch",
            "shell_exec",
            "terminal",
        ] {
            assert!(plan.contains(needle), "禁用段缺少「{needle}」：{plan}");
        }
        // 展示段有上限（只列前 N 项 + 「等共 X 个」），所以「必须被点名」的
        // 桌面控制类只能断言在**数据**里，而不是渲染文本里 —— 断言文本会让
        // 「候选池排序变化」误报成「工具没被禁用」。
        for needle in ["window_manage", "system_control", "clipboard"] {
            assert!(
                denied.iter().any(|name| name == needle),
                "Plan 禁用候选缺少「{needle}」：{denied:?}"
            );
        }
        assert!(
            plan.contains("重试都不会放行"),
            "禁用段缺少重试提示：{plan}"
        );
        // `computer_use` 刻意**不**出现在这一段：它是动作级混合工具，
        // `screenshot`/`perceive`/`locate`/`window_list` 是只读的（Plan 模式下仍要能
        // 看屏幕取证），改界面的动作由 `permission_matrix::decide_tool` 按 action 判
        // Deny、`approval_policy` 恒 Ask。整体列进禁用段会把只读截图一起拒掉。
        // 依据见 `mode::is_write_class` 的豁免注释；这里把它钉成契约，防止有人"顺手补上"。
        assert!(
            !plan.contains("computer_use"),
            "computer_use 是动作级混合工具，不得整条列为模式禁用：{plan}"
        );
        assert!(plan.contains("等共"), "超出展示上限时必须报总数：{plan}");
        // 只读工具不得被误列：把「能做的事」说成禁掉，比不说更坏。
        for read_only in ["read_file", "list_dir", "codebase_search", "web_search"] {
            assert!(
                !plan.contains(read_only),
                "只读工具被误列为禁用：{read_only}\n{plan}"
            );
        }

        let agent = render_permissions(
            &rules,
            &SandboxPolicy::default(),
            &[],
            ModeKind::Agent,
            &mode_denied_tools(ModeKind::Agent),
        )
        .expect("有规则必须注入");
        assert!(
            !agent.contains("本轮被模式禁用"),
            "非 Plan 档不该出现禁用段：{agent}"
        );
    }

    /// 改写纪律三条必须**每轮都在**：它们是 2026-11-13 事故的形态固化。
    ///
    /// 这条测试的意义不是「文案对不对」，而是防止以后有人为省预算把这三行删掉或
    /// 挪出权限段 —— 一旦删掉，同类不可逆损失会重新变成「模型自己看着办」。
    #[test]
    fn permissions_always_carry_edit_discipline_rules() {
        // 用最省的一档（只读沙箱 + 单条规则）确认纪律行不是「靠别的内容撑出来」的。
        let block = render_permissions(
            &[rule("write_file", ApprovalLevel::Ask)],
            &SandboxPolicy::default(),
            &[],
            ModeKind::Agent,
            &[],
        )
        .expect("有规则必须注入");
        for rule in EDIT_DISCIPLINE_RULES {
            assert!(
                block.contains(rule),
                "改写纪律缺失（不允许被预算挤掉）：{rule}\n---\n{block}"
            );
        }
        assert!(
            block.chars().count() <= PERMISSIONS_CHAR_BUDGET,
            "权限段 {} 字符超过预算 {PERMISSIONS_CHAR_BUDGET}",
            block.chars().count()
        );
    }

    /// 超预算时从尾部让位，并明说省略；成段长度不得越界。
    #[test]
    fn permissions_respects_char_budget_and_reports_omission() {
        let roots: Vec<PathBuf> = (0..60)
            .map(|i| PathBuf::from(format!("D:\\very-long-root-name-{i:02}-abcdefghijklmnop")))
            .collect();
        // 用 Plan 跑这一格：禁用清单是**最长**的那一行，预算门禁要在最坏情况下成立。
        let block = render_permissions(
            &[rule("write_file", ApprovalLevel::Ask)],
            &SandboxPolicy::ReadOnly,
            &roots,
            ModeKind::Plan,
            &mode_denied_tools(ModeKind::Plan),
        )
        .expect("有规则必须注入");
        assert!(
            block.chars().count() <= PERMISSIONS_CHAR_BUDGET,
            "权限段 {} 字符超过预算 {PERMISSIONS_CHAR_BUDGET}",
            block.chars().count()
        );
        assert!(
            block.contains(PERMISSIONS_TRUNCATED_NOTE),
            "省略条目必须明说：{block}"
        );
        assert!(
            block.contains("D:\\very-long-root-name-00"),
            "保留头部根：{block}"
        );
    }

    /// `none()` / `effort_only()` 不新增权限段，旧调用方输出形状不变。
    #[test]
    fn permissions_none_and_effort_only_keep_existing_shape() {
        let none = RoleContext::none();
        assert!(none.permissions.is_none());
        assert!(none.memory.is_none() && none.continuity.is_none() && none.assistant.is_none());
        assert!(RoleContext::effort_only(None).permissions.is_none());
        assert!(RoleContext::effort_only(Some(ThinkingEffort::Off))
            .permissions
            .is_none());
    }

    /// `build_with_layers()` 会把当前权限段装配进来，且不超过预算。
    #[test]
    fn permissions_build_with_layers_assembles_current_policy() {
        let _dir = iso("permissions-build");
        let ctx = build_with_layers(None, &RoleOverrides::NONE, "", &all_off());
        let block = ctx.permissions.expect("内置审批规则非空，必须注入权限段");
        assert!(
            block.chars().count() <= PERMISSIONS_CHAR_BUDGET,
            "装配后的权限段越界：{}",
            block.chars().count()
        );
        assert!(block.contains("<permissions instructions>"));
        println!("PERMISSIONS_BLOCK_CHARS={}", block.chars().count());
    }

    /// 引用块与记忆正文共用 1200 字符预算，且块恰好一个、可解析。
    #[test]
    fn memory_block_citations_share_budget_and_appear_once() {
        let _g = crate::memory::inject::test_guard_blocking();
        crate::memory::inject::reset_for_test();
        for i in 0..2 {
            crate::memory::inject::remember(
                &format!("第{i}条引用协议测试记忆：发布快照前先激活授权，并检查磁盘空间是否充足"),
                "role-citations",
            );
        }
        let mut layers = all_off();
        layers.tiered = true;
        let block =
            memory_block("发布快照 激活授权 磁盘空间", Some("s-cite"), &layers).expect("应命中");
        assert!(
            block.chars().count() <= 1_200,
            "含引用块的总长 {} 超过预算 1200",
            block.chars().count()
        );
        assert_eq!(
            block.matches(crate::memory::inject::CITATION_OPEN).count(),
            1,
            "引用块必须恰好一个：{block}"
        );
        let start = block
            .find(crate::memory::inject::CITATION_OPEN)
            .expect("有召回必须有引用块");
        let end = block
            .find(crate::memory::inject::CITATION_CLOSE)
            .expect("引用块必须闭合")
            + crate::memory::inject::CITATION_CLOSE.len();
        let parsed = crate::memory::inject::MemoryCitation::parse_block(&block[start..end]);
        assert!(!parsed.is_empty(), "引用块必须至少还原一条：{block}");
        println!(
            "MEMORY_BLOCK_CHARS={} MEMORY_CITATIONS={}",
            block.chars().count(),
            parsed.len()
        );
        assert!(
            parsed
                .iter()
                .all(|c| !c.id.is_empty() && !c.note.is_empty()),
            "每条引用都必须带 id 与 note：{parsed:?}"
        );
    }
}
