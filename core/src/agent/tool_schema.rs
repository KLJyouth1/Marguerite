//! 按需暴露工具 schema：首轮只发送常用工具，按需发现并加载其余完整 schema。
//!
//! 所有工具仍保留在本轮的本地目录里。`marguerite_discover_tools` 只负责发现能力，
//! 找到后会把工具的原始参数 schema 加入后续模型请求；它不执行工具，也不改变权限。
//!
//! ## W4.2：会话级稳定工具面
//!
//! 同一会话内模型可见的工具数组按工具名排序返回确定性数组；发现只增不减，
//! 但目录热插拔后已不存在的工具必须移除，避免放行失效调用。
//! 工具面由 [`SessionToolFace`] 持有（`AgentRuntime` 按会话键保存），
//! 不再随每轮用户文本重选——工具数组逐轮变化会让服务端 KV 前缀从 `tools` 处失配。
//! [`ToolDisclosure`] 只是这一轮的操作句柄：`discover()` / `permits()` 读写同一个面。
//!
//! ## W5.3：工具面变化的归因
//!
//! 面一旦真的变化（`discover()` 追加、`reconcile()` 见到 `tools.patch` / MCP 热插拔 /
//! 技能目录带来的目录增减、发现器开关翻转），就写一条 `face_changed` 日志
//! （field `scope = "agent.tool_face"` + `source` + `added`/`removed`）。
//! 它与 `cache.status` 的 `stable_prefix_drift_by_scope["agent.stable_half"]` 对齐：
//! 漂移是结果，`face_changed` 是原因，排障时不必再靠猜。

use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

use crate::mode::ModeKind;
use crate::model::llm::ToolDef;

/// 模型可调用的内部发现工具（不注册进可执行工具表）。
pub const DISCOVER_TOOLS_NAME: &str = "_marguerite_discover_tools";
/// 工具回路的默认上下文窗口估计。与 `TaskKind::Tool` 的 profile 对齐。
pub const TOOL_SCHEMA_CONTEXT_WINDOW: usize = 128 * 1024;
/// 目标：首轮工具 schema 占用不超过工具回路上下文的四分之一。
pub const TOOL_SCHEMA_BUDGET_FRACTION: usize = 4;

/// 预算分数的实验覆盖：`MARGUERITE_TOOL_SCHEMA_BUDGET_FRACTION`。
///
/// 真实评测（`docs/design/harnessmm/04-bench/real-results/real-deepseek-v2`）显示
/// 首轮 schema 底座占每轮 prompt 的约 80%：21 个暴露工具的 schema 估算 10,750 token，
/// 而一次本地文件任务实际只调用 4 个（read_file / list_dir / write_file / shell_exec）。
/// 预算 16,384 高于实际占用，因此 `fit_budget` 从未触发压缩。
///
/// 该变量只用于成本比 A/B：调大分数会压低预算，触发非常驻工具裁剪与常驻描述收敛。
/// 默认沿用常量，未设置时行为逐字节不变。
pub fn budget_fraction() -> usize {
    std::env::var("MARGUERITE_TOOL_SCHEMA_BUDGET_FRACTION")
        .ok()
        .and_then(|raw| raw.trim().parse::<usize>().ok())
        .filter(|value| *value >= 1)
        .unwrap_or(TOOL_SCHEMA_BUDGET_FRACTION)
}
/// 首轮至多暴露的真实工具数（另加一个轻量发现工具）。
///
/// W4.3：固定高频面（不再按本轮请求词预热）——工具面逐轮变化会破坏 KV 前缀，
/// 也让模型无法形成稳定的「我有哪些工具」心智模型。
///
/// 22 = 原 20 件高频面 + `tool_output_retrieve` + `append_file`。两者都是
/// **系统提示点名要求**的入口：截断提示让模型调 `tool_output_retrieve` 取回全文，
/// 长产物写作提示让模型先 `write_file` 再 `append_file` 分块续写。被提示点名却不在
/// 首轮可见面时，模型只能拿到 `TOOL_SCHEMA_NOT_LOADED`（或误以为工具不存在而
/// 一次性硬写、被输出上限截断）——提示与可见面互相矛盾。
const MAX_INITIAL_TOOLS: usize = 22;

/// 固定高频面（W4.3）：按「用户最常要求、最能减少脚本」排序。
///
/// 全部是**已注册且模式允许**的真实工具名；不在当前模式内的会在 `new` 里被过滤。
/// `desktop_launch`/`desktop_attach` 与 `desktop_action` 成对出现：动作需要
/// launch/attach 返回的 handle（W6.2 起也可以省略 handle、按 window 附着）。
pub const FIXED_FACE: &[&str] = &[
    "read_file",
    "list_dir",
    "str_replace_editor",
    "write_file",
    "append_file",
    "apply_patch",
    "grep",
    "web_search",
    "web_fetch",
    "browser",
    "memory_search",
    "kb_search",
    "list_skills",
    "use_skill",
    // 复用前置检查的检索入口：必须在首轮可见，否则被 use_skill 拦下后
    // 模型看不到可用的补救工具（只能靠 discover_tools 二次发现）。
    "reuse_search",
    "desktop_launch",
    "desktop_attach",
    "desktop_action",
    "computer_use",
    "shell_exec",
    "code_exec",
    // 截断提示（`context::middle_truncate`）会明确要求模型调用它取回全文；
    // 被系统提示点名的工具必须首轮可见，否则提示与可见面互相矛盾。
    "tool_output_retrieve",
];

// 常量级防漂移：固定面长度必须与首轮上限一致（否则多出的工具永远不可见）。
const _: () = assert!(FIXED_FACE.len() <= MAX_INITIAL_TOOLS);
/// 单次发现最多加入的 schema 数，防止一次模糊查询重新塞回整个目录。
const MAX_DISCOVERED_TOOLS: usize = 8;
/// 常驻工具 description 被硬预算收敛时的最小保留字符数（避免截空、保住语义轮廓）。
const RESIDENT_DESC_FLOOR: usize = 16;

/// 会话级稳定工具面（W4.2）。
///
/// 契约（违反即缺陷）：
/// 1. **发现只增不减**：同一会话内 [`SessionToolFace::active_tools`] 返回的工具名集合
///    只在发现/目录扩展时增长；目录热插拔后已消失的工具例外，必须撤回。
///    既有工具的相对顺序由「按名字排序」天然保持。
/// 2. **确定性**：数组按工具名排序，同一面无论查询多少次都逐字节相同。
/// 3. **会话边界**：面只在首次 turn、会话切换、`AgentRuntime::reset()` /
///    模式切换时重建；重建后从头开始（不携带上一会话的发现结果）。
///
/// 首轮面 = 固定高频面（[`FIXED_FACE`]，已按模式过滤）∩ 当前可用工具；
/// 宽目录（> [`MAX_INITIAL_TOOLS`]）才启用按需发现，与既有语义一致。
#[derive(Debug, Clone)]
pub struct SessionToolFace {
    /// 全会话可用工具（已按模式过滤、按名字排序）。
    available: Vec<ToolDef>,
    /// 已暴露的工具名。
    visible: HashSet<String>,
    /// 是否启用按需发现（宽目录 + 无保留名冲突）。
    discovery_enabled: bool,
    /// 首轮可见面被调用方显式收窄（Bloom 锚定）。
    ///
    /// `available` 仍是**全量目录**，`visible` 只由收窄集合 + 发现结果决定；
    /// `reconcile` 因此不得再补常驻面，否则锚定会被静默绕过。
    pinned: bool,
}

impl SessionToolFace {
    /// 为新会话创建工具面：固定高频面 + 模式允许的工具（不再按请求文本裁剪）。
    pub fn bootstrap(available: Vec<ToolDef>, mode: ModeKind) -> Self {
        let mut face = Self {
            available: normalize_available(available, mode),
            visible: HashSet::new(),
            discovery_enabled: false,
            pinned: false,
        };
        face.discovery_enabled = face.catalog_needs_discovery();
        if face.discovery_enabled {
            for name in FIXED_FACE.iter().copied() {
                if face.available.iter().any(|tool| tool.name == name) {
                    face.visible.insert(name.to_string());
                }
            }
            // 硬性预算守卫：单个超大 schema（如 140KB 的工具）不得把首轮撑爆；
            // 超预算时按「schema 最大优先」确定性地剔除，直到落回预算内。
            face.fit_budget();
        } else {
            // 窄目录直接全量暴露（与旧行为一致：小工具面不值得引入发现器）。
            face.visible = face
                .available
                .iter()
                .map(|tool| tool.name.clone())
                .collect();
        }
        face
    }

    /// 稀疏激活版新会话工具面：常驻核心 + 本轮 top-k，其余按需发现。
    ///
    /// 只在会话开场调用一次（`AgentRuntime` 的会话槽位负责冻结），因此工具数组
    /// 不会逐轮变化。核心工具在 [`crate::agent::sparse_activation::CORE_TOOL_NAMES`]
    /// 里，永远先于 top-k 进入可见面；硬预算安全阀会优先剔除**非核心**，
    /// 只有只剩核心且仍超预算时才动核心（“核心不可被 top-k 挤掉”不等于
    /// “核心永不受预算约束”，但核心要排在最后被牺牲）。
    pub fn bootstrap_scoped(
        available: Vec<ToolDef>,
        mode: ModeKind,
        session: &str,
        task_text: &str,
        skills: &[(String, String)],
    ) -> Self {
        use crate::agent::sparse_activation::{
            Candidate, CORE_TOOL_NAMES, TOP_K_SKILLS, TOP_K_TOOLS,
        };

        if !crate::agent::sparse_activation::enabled() {
            return Self::bootstrap(available, mode);
        }
        let mut face = Self {
            available: normalize_available(available, mode),
            visible: HashSet::new(),
            discovery_enabled: false,
            pinned: false,
        };
        face.discovery_enabled = face.catalog_needs_discovery();
        if !face.discovery_enabled {
            // 窄目录不值得引入发现器：全量暴露与 legacy 行为一致。
            face.visible = face
                .available
                .iter()
                .map(|tool| tool.name.clone())
                .collect();
            return face;
        }

        let tool_candidates: Vec<Candidate> = face
            .available
            .iter()
            .map(|tool| Candidate::tool(&tool.name, &tool.description))
            .collect();
        let skill_candidates: Vec<Candidate> = skills
            .iter()
            .map(|(name, desc)| Candidate::skill(name, desc))
            .collect();
        // 单决策：同一次 route_mixed 同时给出工具与技能；技能目录后续只读
        // `CapabilityRouter::activation`，不再跑 `session#tools` 第二次 route。
        let activation = crate::agent::sparse_activation::CapabilityRouter::global().route_mixed(
            session,
            task_text,
            &tool_candidates,
            &skill_candidates,
            TOP_K_TOOLS,
            TOP_K_SKILLS,
        );
        for name in &activation.selected_tools {
            if face.available.iter().any(|tool| &tool.name == name) {
                face.visible.insert(name.clone());
            }
        }
        // 防御性兜底：即使路由实现出错，核心工具也必须可见。
        for name in CORE_TOOL_NAMES.iter().copied() {
            if face.available.iter().any(|tool| tool.name == name) {
                face.visible.insert(name.to_string());
            }
        }
        face.fit_budget();
        face
    }

    /// 收窄首轮面的新会话工具面（Bloom 锚定）。
    ///
    /// `catalog` 是**全量目录**（发现器据此加载任意未暴露工具），`visible` 是锚定态允许
    /// 首轮可见的少量工具。区别只在可见面：目录不随之缩小，否则 `discovery_enabled`
    /// 会被误判为 false，发现器与所有惰性工具一起变成 `TOOL_SCHEMA_NOT_LOADED`。
    ///
    /// **常驻集合优先**：锚定只负责“少暴露非常驻工具”，不得把
    /// `CORE_TOOL_NAMES ∩ available`（读写/终端/技能发现等）裁出首轮面。
    /// 曾经 Bloom 冷启动只暴露 `shell_exec` + `str_replace_editor` 两件，
    /// 模型因此自述“没有 read_file / use_skill”，只能先花一轮去发现。
    pub fn bootstrap_narrowed(catalog: Vec<ToolDef>, visible: &[ToolDef], mode: ModeKind) -> Self {
        let mut face = Self {
            // 关键：目录保持全量。收窄只作用于首轮可见面，发现器才有东西可加载。
            available: normalize_available(catalog, mode),
            visible: HashSet::new(),
            discovery_enabled: false,
            pinned: true,
        };
        face.discovery_enabled = face.catalog_needs_discovery();
        if !face.discovery_enabled {
            // 目录本来就窄：收窄没有意义，全量暴露与旧行为一致。
            face.visible = face
                .available
                .iter()
                .map(|tool| tool.name.clone())
                .collect();
            return face;
        }
        for tool in visible {
            if face
                .available
                .iter()
                .any(|candidate| candidate.name == tool.name)
            {
                face.visible.insert(tool.name.clone());
            }
        }
        // 常驻集合优先：锚定/收窄只能决定“非常驻工具是否首轮可见”，
        // 不能把核心读写与技能发现工具挡在首轮之外（见函数文档的历史缺陷）。
        face.insert_resident_face();
        face.fit_budget();
        face
    }

    /// 把常驻集合（`CORE_TOOL_NAMES`/`FIXED_FACE` 中当前目录里存在的工具）加入可见面。
    ///
    /// 只在目录确实包含该工具时插入；不存在的名字静默跳过（工具面由注册表决定）。
    fn insert_resident_face(&mut self) {
        let preferred: &[&str] = if crate::agent::sparse_activation::enabled() {
            crate::agent::sparse_activation::CORE_TOOL_NAMES
        } else {
            FIXED_FACE
        };
        for name in preferred.iter().copied() {
            if self.available.iter().any(|tool| tool.name == name) {
                self.visible.insert(name.to_string());
            }
        }
    }

    /// 会话内阶段边界（任务类型切换/失败重规划）时，按路由结果**只增不减**地
    /// 补充本轮相关工具。
    ///
    /// 路由在会话内冻结，所以同一阶段不会反复扩展；真正扩展只发生在阶段边界，
    /// 与“工具数组只增不减”的 W4.2 契约一致（不撤回已暴露的工具）。
    pub fn extend_scoped(&mut self, session: &str, task_text: &str, skills: &[(String, String)]) {
        use crate::agent::sparse_activation::{Candidate, TOP_K_SKILLS, TOP_K_TOOLS};

        if !self.discovery_enabled || !crate::agent::sparse_activation::enabled() {
            return;
        }
        let tool_candidates: Vec<Candidate> = self
            .available
            .iter()
            .map(|tool| Candidate::tool(&tool.name, &tool.description))
            .collect();
        let skill_candidates: Vec<Candidate> = skills
            .iter()
            .map(|(name, desc)| Candidate::skill(name, desc))
            .collect();
        let activation = crate::agent::sparse_activation::CapabilityRouter::global().route_mixed(
            session,
            task_text,
            &tool_candidates,
            &skill_candidates,
            TOP_K_TOOLS,
            TOP_K_SKILLS,
        );
        self.extend(&activation.selected_tools);
    }

    /// 当前模型可见的工具定义（按工具名排序，确定性；含轻量发现工具）。
    pub fn active_tools(&self) -> Vec<ToolDef> {
        let mut tools: Vec<ToolDef> = self
            .available
            .iter()
            .filter(|tool| self.visible.contains(&tool.name))
            .cloned()
            .collect();
        if self.discovery_enabled {
            // 渐进披露：非常驻工具以「名字｜一行描述」常驻在发现器描述里，
            // 完整 schema 只在发现后进入下一轮。这样既不撑爆首轮预算，
            // 也不让模型误以为“工具不存在”。
            tools.push(discover_tool_def_with_index(&self.hidden_tool_index()));
        }
        tools.sort_by(|a, b| a.name.cmp(&b.name));
        tools
    }

    /// 未暴露工具的轻量索引（名字 + 一行描述，按名字排序，确定性）。
    fn hidden_tool_index(&self) -> Vec<(String, String)> {
        let mut items: Vec<(String, String)> = self
            .available
            .iter()
            .filter(|tool| !self.visible.contains(&tool.name))
            .map(|tool| {
                let line = tool
                    .description
                    .lines()
                    .find(|line| !line.trim().is_empty())
                    .unwrap_or("")
                    .trim();
                let line: String = line.chars().take(48).collect();
                (tool.name.clone(), line)
            })
            .collect();
        items.sort_by(|a, b| a.0.cmp(&b.0));
        items
    }

    /// 追加暴露工具：只增不减；不存在于当前目录的名字被忽略（不报错）。
    pub fn extend(&mut self, names: &[String]) {
        let mut added: Vec<String> = Vec::new();
        for name in names {
            // `insert` 返回 true 才是「本次真的新增」——重复发现不重复记账。
            if self.available.iter().any(|tool| &tool.name == name)
                && self.visible.insert(name.clone())
            {
                added.push(name.clone());
            }
        }
        if !added.is_empty() {
            added.sort();
            // W5.3：工具面变化是稳定前缀漂移的**原因**，必须留下可归因的现场。
            tracing::info!(
                event = "face_changed",
                scope = "agent.tool_face",
                source = "discovery",
                added = ?added,
                visible = self.visible.len(),
                "会话工具面经发现扩展（只增不减）"
            );
        }
    }

    /// 已暴露的工具数（不含发现工具）。
    pub fn visible_len(&self) -> usize {
        self.visible.len()
    }

    /// 当前工具面是否包含某个真实工具（不含发现工具）。
    pub fn exposes(&self, tool_name: &str) -> bool {
        self.visible.contains(tool_name) && self.available.iter().any(|tool| tool.name == tool_name)
    }

    /// 调用是否命中内部发现器（不是恰巧同名的 MCP/本地工具）。
    pub fn is_discovery_tool(&self, tool_name: &str) -> bool {
        self.discovery_enabled
            && tool_name == DISCOVER_TOOLS_NAME
            && !self
                .available
                .iter()
                .any(|tool| tool.name == DISCOVER_TOOLS_NAME)
    }

    /// 是否启用了延迟目录与 discovery 工具。
    pub fn discovery_enabled(&self) -> bool {
        self.discovery_enabled
    }

    /// 当前可用目录（只读）。
    pub fn available(&self) -> &[ToolDef] {
        &self.available
    }

    /// 用最新工具目录/模式对齐可用面（同一会话内调用）。
    ///
    /// 只做两件事：① 目录里消失的工具从可见面移除（否则 `permits` 会放行不存在的工具）；
    /// ② 目录里新出现的**固定面**工具追加进可见面。目录仍存在的已暴露工具绝不撤回，
    /// 避免无谓的数组缩短与 KV 前缀漂移。预算守卫只在 `bootstrap` 做一次。
    pub(crate) fn reconcile(&mut self, available: Vec<ToolDef>, mode: ModeKind) {
        let previously_discovery = self.discovery_enabled;
        let before = self.visible.clone();
        self.available = normalize_available(available, mode);
        self.discovery_enabled = self.catalog_needs_discovery();
        self.visible
            .retain(|name| self.available.iter().any(|tool| &tool.name == name));
        if !self.discovery_enabled {
            // 目录缩到阈值以下：全量暴露（仍是「只增不减」方向）。
            self.visible = self
                .available
                .iter()
                .map(|tool| tool.name.clone())
                .collect();
        } else if !self.pinned {
            // 稀疏激活只补核心工具；legacy 路径补固定高频面。两条路径都要覆盖
            // 「目录后新增的固定工具」，否则它们会被发现器意外隐藏。
            //
            // `pinned`（Bloom 锚定）跳过这一步：可见面由锚定集合 + 发现结果决定，
            // 补常驻面等于静默绕过锚定。
            let preferred: &[&str] = if crate::agent::sparse_activation::enabled() {
                crate::agent::sparse_activation::CORE_TOOL_NAMES
            } else {
                FIXED_FACE
            };
            for name in preferred.iter().copied() {
                if self.available.iter().any(|tool| tool.name == name) {
                    self.visible.insert(name.to_string());
                }
            }
        }

        // W5.3：`tools.patch` / MCP 热插拔 / 技能目录变化最终都表现为「目录变了」。
        // 只在可见面真的变化时留一条 `face_changed`（稳态轮次零噪声），
        // 这样 `cache.status` 里 `agent.stable_half` 的漂移就有明确归因。
        let mut added: Vec<String> = self.visible.difference(&before).cloned().collect();
        let mut removed: Vec<String> = before.difference(&self.visible).cloned().collect();
        // 发现器开关翻转同样改变工具数组（轻量发现工具出现/消失），必须计入。
        let discovery_flipped = previously_discovery != self.discovery_enabled;
        if !added.is_empty() || !removed.is_empty() || discovery_flipped {
            added.sort();
            removed.sort();
            tracing::info!(
                event = "face_changed",
                scope = "agent.tool_face",
                source = "registry_reconcile",
                added = ?added,
                removed = ?removed,
                discovery_enabled = self.discovery_enabled,
                visible = self.visible.len(),
                "会话工具面随目录变化（tools.patch / MCP 热插拔 / 技能目录）"
            );
        }
    }

    fn catalog_needs_discovery(&self) -> bool {
        self.available.len() > MAX_INITIAL_TOOLS
            && !self
                .available
                .iter()
                .any(|tool| tool.name == DISCOVER_TOOLS_NAME)
    }

    /// 首轮 schema 不得超出本轮实际上下文预算（含发现工具）。
    ///
    /// **常驻集合不可裁剪**：预算不足时只剔非常驻工具（同组内 schema 最大优先），
    /// 非常驻剔完仍超预算就停手并告警——宁可少暴露非常驻工具，也不让
    /// read_file / write_file / use_skill 之类核心能力在首轮消失。
    /// 每次裁剪都留一条 `tool_face_budget_trim` 告警（裁了谁、剩多少预算），
    /// 不做静默截断。
    fn fit_budget(&mut self) {
        let budget =
            crate::agent::turn_budget::context_window_tokens() as usize / budget_fraction();
        let mut trimmed: Vec<String> = Vec::new();
        loop {
            let used = estimate_tool_schema_tokens(&self.active_tools());
            if used <= budget {
                break;
            }
            let mut ranked: Vec<(usize, String)> = self
                .visible
                .iter()
                .filter(|name| !self.is_resident_tool(name))
                .filter_map(|name| {
                    self.available
                        .iter()
                        .find(|tool| &tool.name == name)
                        .map(|tool| {
                            (
                                estimate_tool_schema_tokens(std::slice::from_ref(tool)),
                                name.clone(),
                            )
                        })
                })
                .collect();
            ranked.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
            match ranked.first() {
                Some((_, name)) => {
                    if self.visible.remove(name) {
                        trimmed.push(name.clone());
                    }
                }
                None => {
                    // 只剩常驻集合仍超预算：常驻工具不许从可见面剔除，但单个超大 schema
                    // （如 140KB description 的 read_file）仍必须被收敛——否则"首轮
                    // 不得超预算"的硬约束形同虚设。只截 description，保住 name /
                    // parameters / 可见性，核心能力首轮依旧可调用。截断后重新估算，
                    // 确保落回与 metrics 相同的预算口径。
                    self.shrink_resident_descriptions_to_budget(budget);
                    let used_after = estimate_tool_schema_tokens(&self.active_tools());
                    if used_after > budget {
                        // 描述已压到下限仍超预算：如实告警，不再继续裁核心工具。
                        tracing::warn!(
                            event = "tool_face_budget_exceeded",
                            used_tokens = used_after,
                            budget_tokens = budget,
                            resident_tools = self.visible.len(),
                            "常驻工具 schema 已超预算，description 收敛到下限后仍无法满足预算"
                        );
                    }
                    break;
                }
            }
        }
        if !trimmed.is_empty() {
            trimmed.sort();
            tracing::warn!(
                event = "tool_face_budget_trim",
                removed = ?trimmed,
                removed_count = trimmed.len(),
                visible_tools = self.visible.len(),
                used_tokens = estimate_tool_schema_tokens(&self.active_tools()),
                budget_tokens = budget,
                "首轮工具 schema 超预算：已按“非常驻优先”裁剪，常驻集合保持可见"
            );
        }
    }

    /// 把可见常驻工具的 description 折半收敛，直到首轮估算落回预算内。
    ///
    /// 触发条件：`fit_budget` 已剔完所有非常驻工具，但单个常驻工具的 schema
    /// 仍超预算——此时无法靠"剔除"解决，因为常驻集合必须保持可见。只动
    /// description：保留 name / parameters / visible，核心能力不会被移除。
    ///
    /// 每轮挑"可见 + 常驻 + description 最长"的工具折半，用重新估算（而非推算）
    /// 对齐 [`estimate_tool_schema_tokens`] 的 JSON 转义口径；按字符截断保证 UTF-8
    /// 安全，真被截短时补省略号表示内容已收敛。`RESIDENT_DESC_FLOOR` 防止截空，
    /// 到达下限即停手，绝不把工具从可见面摘掉。
    fn shrink_resident_descriptions_to_budget(&mut self, budget: usize) {
        // 折半收敛至多 32 轮足矣（140k 字符约 13 轮落回预算）；上限兜底防意外死循环。
        for _ in 0..32 {
            if estimate_tool_schema_tokens(&self.active_tools()) <= budget {
                return;
            }
            let victim = self
                .available
                .iter()
                .filter(|tool| {
                    self.visible.contains(&tool.name)
                        && self.is_resident_tool(&tool.name)
                        && tool.description.chars().count() > RESIDENT_DESC_FLOOR
                })
                .max_by_key(|tool| tool.description.chars().count())
                .map(|tool| tool.name.clone());
            let Some(name) = victim else {
                return; // 没有可再收敛的常驻工具
            };
            if let Some(tool) = self.available.iter_mut().find(|tool| tool.name == name) {
                let count = tool.description.chars().count();
                let keep = (count / 2).max(RESIDENT_DESC_FLOOR);
                let shortened: String = tool.description.chars().take(keep).collect();
                tool.description = if keep < count {
                    format!("{shortened}…")
                } else {
                    shortened
                };
            }
        }
    }

    /// 是否为常驻集合成员（`CORE_TOOL_NAMES`；稀疏路由关闭时用 `FIXED_FACE`）。
    fn is_resident_tool(&self, name: &str) -> bool {
        if crate::agent::sparse_activation::enabled() {
            crate::agent::sparse_activation::is_core_tool(name)
        } else {
            FIXED_FACE.contains(&name)
        }
    }
}

/// 过滤掉当前模式禁止的工具，并按工具名排序（确定性数组的前提）。
fn normalize_available(available: Vec<ToolDef>, mode: ModeKind) -> Vec<ToolDef> {
    let mut tools: Vec<ToolDef> = available
        .into_iter()
        .filter(|tool| !crate::mode::mode_denies_tool(mode, &tool.name))
        .collect();
    tools.sort_by(|a, b| a.name.cmp(&b.name));
    tools
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolSchemaMetrics {
    pub available_tools: usize,
    pub initially_exposed_tools: usize,
    pub full_estimated_tokens: usize,
    pub initial_estimated_tokens: usize,
    pub budget_tokens: usize,
    /// 本轮请求被判定为「直答」（W4.2 起**仅观测**：不再改变工具面）。
    pub direct_answer: bool,
}

/// 直答判定的长度上限（字符数）。超过即视为可能含真实任务，维持完整工具面。
const DIRECT_ANSWER_MAX_CHARS: usize = 40;

/// 寒暄 / 主观评价 / 身份类措辞：这类请求没有可执行的外部动作。
const CHAT_PATTERNS: &[&str] = &[
    "你好",
    "您好",
    "hi",
    "hello",
    "在吗",
    "谢谢",
    "感谢",
    "辛苦了",
    "你是谁",
    "你叫什么",
    "你多大",
    "你能做什么",
    "你会什么",
    "你觉得",
    "你认为",
    "你看",
    "好看",
    "漂亮",
    "可爱",
    "喜不喜欢",
    "开心",
    "难过",
    "累了吗",
    "晚安",
    "早安",
    "早上好",
    "下午好",
    "晚上好",
    "怎么样",
    "好不好",
    "行不行",
    "可以吗",
    "是不是",
];

/// 动作 / 产物 / 实时信息词：命中任意一个都**不允许**走直答（宁多给工具）。
const ACTION_HINTS: &[&str] = &[
    "查",
    "搜",
    "检索",
    "查找",
    "找一下",
    "导航",
    "打开",
    "运行",
    "执行",
    "创建",
    "新建",
    "生成",
    "写",
    "改",
    "修",
    "重构",
    "构建",
    "编译",
    "部署",
    "安装",
    "下载",
    "上传",
    "读取",
    "文件",
    "目录",
    "代码",
    "仓库",
    "项目",
    "报错",
    "错误",
    "异常",
    "测试",
    "日志",
    "网页",
    "网站",
    "浏览器",
    "截图",
    "表格",
    "文档",
    "ppt",
    "幻灯片",
    "excel",
    "word",
    "pdf",
    "天气",
    "气温",
    "下雨",
    "降雨",
    "预报",
    "新闻",
    "最新",
    "实时",
    "汇率",
    "股价",
    "价格",
    "邮件",
    "日程",
    "提醒",
    "翻译",
    "画",
    "设计",
    "做一个",
    "帮我做",
    "建模",
    "视频",
    "音频",
    "mcp",
    "技能",
    "工具",
];

/// 判定这轮请求是否可以**按直答处理**。
///
/// 采用白名单式保守判定，必须同时满足三条：
/// 1. 去空白后字符数 ≤ [`DIRECT_ANSWER_MAX_CHARS`]；
/// 2. 命中至少一个 [`CHAT_PATTERNS`]（寒暄 / 主观评价 / 身份询问）；
/// 3. 不命中任何 [`ACTION_HINTS`]（动作、产物、实时信息）。
///
/// 任一条件不满足就返回 false —— 也就是说「拿不准就给工具」。
/// ⚠️ W4.2 起该判定**不再改变工具数组**（同一会话的工具面必须逐字节稳定）：
/// 它只作为观测指标与动态尾部提示的输入；模型仍能看到完整会话工具面。
pub fn is_direct_answer_request(request: &str) -> bool {
    let text = request.trim();
    if text.is_empty() || text.chars().count() > DIRECT_ANSWER_MAX_CHARS {
        return false;
    }
    let lowered = text.to_lowercase();
    let has_chat_pattern = CHAT_PATTERNS.iter().any(|p| lowered.contains(p));
    if !has_chat_pattern {
        return false;
    }
    !ACTION_HINTS.iter().any(|hint| lowered.contains(hint))
}

/// 一轮工具回路内的工具 schema 暴露句柄。
///
/// W4.2：真正的可见面由 [`SessionToolFace`] 持有——**会话级、跨轮复用、只增不减**。
/// 本结构只是这一轮的操作句柄：`discover()` 扩展的是会话面，因此下一次 turn
/// 仍能看到已发现的工具，工具数组不会缩回去；`active_tools()` 直接委托给会话面。
#[derive(Debug, Clone)]
pub struct ToolDisclosure {
    mode: ModeKind,
    enabled: bool,
    metrics: ToolSchemaMetrics,
    face: Arc<Mutex<SessionToolFace>>,
}

impl ToolDisclosure {
    /// 为当前请求创建按需暴露策略（独立会话面：仅用于一次性调用方/单测）。
    ///
    /// 即使一轮开始时只发少量 schema，未暴露工具也不会被永久隐藏：模型可调用
    /// `marguerite_discover_tools`，匹配到的完整原始 schema 会加入下一轮请求。
    pub fn new(all_tools: &[ToolDef], request: &str, mode: ModeKind) -> Self {
        let face = Arc::new(Mutex::new(SessionToolFace::bootstrap(
            all_tools.to_vec(),
            mode,
        )));
        Self::assemble(face, request, mode)
    }

    /// 复用会话级工具面（W4.2）：`AgentRuntime` 按会话键持有，首次 turn 创建。
    ///
    /// 每轮只做「目录对齐」（新增的固定面工具追加、消失的工具移除），
    /// 不会因为本轮用户文本改变已暴露集合。
    pub fn with_face(
        all_tools: &[ToolDef],
        request: &str,
        mode: ModeKind,
        face: Arc<Mutex<SessionToolFace>>,
    ) -> Self {
        {
            let mut guard = face.lock().unwrap_or_else(|e| e.into_inner());
            guard.reconcile(all_tools.to_vec(), mode);
        }
        Self::assemble(face, request, mode)
    }

    /// 收窄面 + 全量目录（Bloom 锚定）：目录对齐用 `catalog`，可见面保持锚定收窄。
    ///
    /// `visible` 只用于可读性与断言（面在创建时已按它收窄），`reconcile` 因 `pinned`
    /// 不会再补常驻工具；发现器仍可把任意未暴露工具真正加载进可见面。
    pub fn with_face_narrowed(
        catalog: &[ToolDef],
        _visible: &[ToolDef],
        request: &str,
        mode: ModeKind,
        face: Arc<Mutex<SessionToolFace>>,
    ) -> Self {
        {
            // 目录对齐用全量目录；`pinned` 面不会因此补常驻工具。
            let mut guard = face.lock().unwrap_or_else(|e| e.into_inner());
            guard.reconcile(catalog.to_vec(), mode);
        }
        Self::assemble(face, request, mode)
    }

    /// 本轮的会话面（供运行时/测试观察；扩展结果跨轮保留）。
    pub fn face(&self) -> Arc<Mutex<SessionToolFace>> {
        Arc::clone(&self.face)
    }

    fn assemble(face: Arc<Mutex<SessionToolFace>>, request: &str, mode: ModeKind) -> Self {
        let (active, available, exposed, enabled) = {
            let guard = face.lock().unwrap_or_else(|e| e.into_inner());
            (
                guard.active_tools(),
                guard.available().to_vec(),
                guard.visible_len(),
                guard.discovery_enabled(),
            )
        };
        // W4.2：直答判定只保留为观测（日志/指标）。工具数组必须整个会话稳定，
        // 不能因为一句寒暄就清空——那会让服务端 KV 前缀在 `tools` 处整段失配。
        let direct_answer = is_direct_answer_request(request) && !active.is_empty();
        let metrics = ToolSchemaMetrics {
            available_tools: available.len(),
            initially_exposed_tools: exposed,
            full_estimated_tokens: estimate_tool_schema_tokens(&available),
            initial_estimated_tokens: estimate_tool_schema_tokens(&active),
            budget_tokens: crate::agent::turn_budget::context_window_tokens() as usize
                / budget_fraction(),
            direct_answer,
        };

        tracing::info!(
            available_tools = metrics.available_tools,
            initially_exposed_tools = metrics.initially_exposed_tools,
            full_schema_estimated_tokens = metrics.full_estimated_tokens,
            initially_schema_estimated_tokens = metrics.initial_estimated_tokens,
            schema_budget_tokens = metrics.budget_tokens,
            direct_answer,
            "按需暴露工具 schema（会话级稳定面）"
        );

        Self {
            mode,
            enabled,
            metrics,
            face,
        }
    }

    /// 当前模型请求可见的完整工具定义（含轻量发现工具；按名字排序）。
    pub fn active_tools(&self) -> Vec<ToolDef> {
        self.face
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .active_tools()
    }

    pub fn metrics(&self) -> &ToolSchemaMetrics {
        &self.metrics
    }

    /// 根据自然语言或工具名加载最多 8 个完整 schema；返回模型可读的发现结果。
    ///
    /// 扩展落在**会话面**上：本轮结束后该面仍包含新工具，下一轮继续可见。
    pub fn discover(&mut self, query: &str) -> String {
        let mut face = self.face.lock().unwrap_or_else(|e| e.into_inner());
        if !face.discovery_enabled() {
            return "当前工具目录较小，已直接暴露全部可用工具；无需再发现。".to_string();
        }
        let query = query.trim();
        if query.is_empty() {
            return "请在 query 中描述需要的能力或工具名；例如：浏览网页、操作 Excel、查看 Git 差异。"
                .to_string();
        }

        let mut ranked: Vec<(u8, &ToolDef)> = face
            .available()
            .iter()
            .filter(|tool| !face.exposes(&tool.name))
            .filter_map(|tool| {
                let score = relevance_score(query, &tool.name, &tool.description);
                (score > 0).then_some((score, tool))
            })
            .collect();
        ranked.sort_by(|(score_a, tool_a), (score_b, tool_b)| {
            score_b
                .cmp(score_a)
                .then_with(|| tool_a.name.cmp(&tool_b.name))
        });

        if ranked.is_empty() {
            let mut suggestions: Vec<&str> = face
                .available()
                .iter()
                .map(|tool| tool.name.as_str())
                .collect();
            suggestions.sort_unstable();
            suggestions.dedup();
            let names = suggestions
                .into_iter()
                .take(24)
                .collect::<Vec<_>>()
                .join(", ");
            return format!(
                "未找到与「{query}」匹配的未加载工具。可尝试更具体的能力描述或工具名。可用目录（节选）：{names}。"
            );
        }

        let matches: Vec<ToolDef> = ranked
            .into_iter()
            .take(MAX_DISCOVERED_TOOLS)
            .map(|(_, tool)| tool.clone())
            .collect();
        let names: Vec<String> = matches.iter().map(|tool| tool.name.clone()).collect();
        // W4.2：只追加、绝不删除；本会话内已暴露的工具永不撤回。
        face.extend(&names);
        let listing = matches
            .iter()
            .map(|tool| format!("- {}：{}", tool.name, short_description(&tool.description)))
            .collect::<Vec<_>>()
            .join("\n");
        format!(
            "已按需加载以下工具的完整参数 schema，可在下一轮直接调用：\n{listing}\n若仍缺少能力，可再次调用发现工具并描述缺少的能力。"
        )
    }

    /// 本模式下若调用方绕过 schema 过滤，仍把内部发现工具限制在可用目录内。
    pub fn permits(&self, tool_name: &str) -> bool {
        let face = self.face.lock().unwrap_or_else(|e| e.into_inner());
        if face.is_discovery_tool(tool_name) {
            return true;
        }
        face.exposes(tool_name) && !crate::mode::mode_denies_tool(self.mode, tool_name)
    }

    /// 判断调用是否命中本轮内部发现器（不是恰巧同名的 MCP/本地工具）。
    pub fn is_discovery_tool(&self, tool_name: &str) -> bool {
        self.face
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_discovery_tool(tool_name)
    }

    /// 是否启用了延迟目录与 discovery 工具。
    pub fn is_enabled(&self) -> bool {
        self.enabled
    }
}

/// 渐进披露索引最多列出的工具条数（其余靠 query 精确检索）。
const MAX_INDEX_ITEMS: usize = 80;

/// 构造发现工具的 schema；仅作 function calling 描述，不执行外部动作。
pub fn discover_tool_def() -> ToolDef {
    discover_tool_def_with_index(&[])
}

/// 带「未展开工具索引」的发现工具 schema。
///
/// `index` 是当前未暴露工具的 (名字, 一行描述)。索引常驻在描述里，让模型在首轮
/// 就知道哪些能力存在、需要时用 `_marguerite_discover_tools` 展开完整 schema。
pub fn discover_tool_def_with_index(index: &[(String, String)]) -> ToolDef {
    let mut description = String::from(
        "按需查找当前未加载的工具。输入自然语言能力或工具名；系统会将匹配工具的完整参数 schema 加入下一轮，随后即可直接调用。它只发现工具，不执行操作。",
    );
    if !index.is_empty() {
        description.push_str("\n\n未展开工具（名字｜一句描述，完整 schema 需调用本工具发现）：\n");
        for (name, line) in index.iter().take(MAX_INDEX_ITEMS) {
            if line.is_empty() {
                description.push_str(&format!("- {name}\n"));
            } else {
                description.push_str(&format!("- {name}｜{line}\n"));
            }
        }
        if index.len() > MAX_INDEX_ITEMS {
            description.push_str(&format!(
                "……另有 {} 个未列出；请用 query 精确检索。\n",
                index.len() - MAX_INDEX_ITEMS
            ));
        }
    }
    ToolDef {
        name: DISCOVER_TOOLS_NAME.to_string(),
        description,
        parameters: json!({
            "type": "object",
            "properties": {
                "query": {
                    "type": "string",
                    "description": "需要的能力或工具名，例如：操作 Excel、浏览器截图、Git 差异、知识库检索"
                }
            },
            "required": ["query"],
            "additionalProperties": false
        }),
    }
}

/// 估算 JSON function schemas 的 token 占用：保守按 ASCII 每 3 字符/token、非 ASCII 每字符/token。
///
/// 这是跨模型的工程估算，不代替 provider 返回的真实 prompt_tokens；结果用于限制首轮面，
/// 实际账单/上下文用量仍以 provider 回传 usage 为准。
pub fn estimate_tool_schema_tokens(tools: &[ToolDef]) -> usize {
    let serialized = serde_json::to_string(tools).unwrap_or_default();
    let mut tokens = 0usize;
    let mut ascii_run = 0usize;
    for ch in serialized.chars() {
        if ch.is_ascii() {
            ascii_run += 1;
        } else {
            tokens += ascii_run.div_ceil(3);
            ascii_run = 0;
            if !ch.is_whitespace() {
                tokens += 1;
            }
        }
    }
    tokens + ascii_run.div_ceil(3) + tools.len() * 6
}

fn short_description(description: &str) -> String {
    let mut chars = description.chars();
    let short: String = chars.by_ref().take(220).collect();
    if chars.next().is_some() {
        format!("{short}…")
    } else {
        short
    }
}

fn relevance_score(query: &str, name: &str, description: &str) -> u8 {
    let query_lower = query.to_lowercase();
    let name_lower = name.to_lowercase();
    let desc_lower = description.to_lowercase();
    let mut score = 0u8;

    // 英文词项和工具名权重高，避免只凭泛化语义把很多工具塞进首轮。
    for term in query_lower.split(|ch: char| !ch.is_ascii_alphanumeric()) {
        if term.len() < 3 {
            continue;
        }
        if name_lower.split('_').any(|part| part == term) {
            score = score.saturating_add(6);
        } else if desc_lower.contains(term) {
            score = score.saturating_add(3);
        }
    }

    // 中文能力词表兼顾首轮预热与用户自然语言发现。泛词（如「工具」「文件」）不纳入，
    // 以免普通输入把全工具面重新带回首轮。
    const CUES: &[&str] = &[
        "网页",
        "浏览器",
        "截图",
        "屏幕",
        "窗口",
        "剪贴板",
        "进程",
        "桌面",
        "表格",
        "工作簿",
        "电子表格",
        "excel",
        "xlsx",
        "word",
        "docx",
        "幻灯片",
        "演示文稿",
        "ppt",
        "pdf",
        "git",
        "提交",
        "版本差异",
        "版本控制",
        "知识库",
        "记忆",
        "研究",
        "调研",
        "视觉",
        "图像",
        "自动化",
        "json",
        "csv",
        "差异",
        "补丁",
        "删除文件",
        "复制文件",
        "移动文件",
        "终端",
        "命令",
        "shell",
        "http",
        "url",
        "搜索",
        "测试",
        "编译",
        "构建",
        "重构",
        "代码",
        "文件编辑",
    ];
    for cue in CUES {
        if query_lower.contains(cue) {
            if name_lower.contains(cue) {
                score = score.saturating_add(8);
            } else if desc_lower.contains(cue) {
                score = score.saturating_add(4);
            }
        }
    }

    // 明确的能力同义词映射，解决用户自然语言与工具命名不一致的问题。
    for (terms, needles) in [
        (
            &["写文件", "保存文件", "生成文件", "创建文件"][..],
            &["write_file", "str_replace_editor"][..],
        ),
        (
            &["读文件", "读取文件", "查看文件"][..],
            &["read_file", "file_info"][..],
        ),
        (
            &["打开网页", "网页操作", "网页点击"][..],
            &["browser", "web_fetch"][..],
        ),
        (
            &["电脑操作", "桌面操作", "鼠标", "键盘"][..],
            &["computer", "system_control", "window", "clipboard"][..],
        ),
        (
            &["Git 差异", "git diff", "代码仓库"][..],
            &["git", "code_intel"][..],
        ),
        (
            &["知识检索", "经验记忆", "长期记忆"][..],
            &["memory", "research"][..],
        ),
        // 多模态与 RPA（2026-10-23）：用户的自然语言几乎不会直接说工具名。
        (
            &["生图", "画图", "生成图片", "配图", "出图", "设计一张图"][..],
            &["image_generate", "图片", "图像生成"][..],
        ),
        (
            &["生视频", "生成视频", "做视频", "文生视频", "图生视频"][..],
            &["video_generate", "视频生成"][..],
        ),
        // 本地生视频（2026-10-24）：三种渲染路径各自有明确的口语说法，
        // 避免「动画」这种泛词把用户导到需要云端模型的 video_generate。
        (
            &[
                "代码动画",
                "代码视频",
                "打字动画",
                "敲代码",
                "程序员浪漫",
                "代码生视频",
            ][..],
            &["code_video", "代码打字"][..],
        ),
        (
            &[
                "网页视频",
                "html 视频",
                "css 动画",
                "动效视频",
                "数据动效",
                "网页动效",
            ][..],
            &["web_video", "网页逐帧"][..],
        ),
        (
            &["manim", "数学动画", "算法动画", "公式动画", "推导动画"][..],
            &["manim_video", "manim"][..],
        ),
        (
            &["转写", "录音", "语音转文字", "听写", "音频"][..],
            &["audio_transcribe", "转写"][..],
        ),
        (
            &["朗读", "配音", "语音合成", "读出来", "念一遍"][..],
            &["audio_speak", "语音合成"][..],
        ),
        (
            &["录制", "录一遍", "回放", "照做", "重放", "宏"][..],
            &["auto_record", "auto_replay", "录制", "回放"][..],
        ),
    ] {
        if terms.iter().any(|term| query_lower.contains(term))
            && needles
                .iter()
                .any(|needle| name_lower.contains(needle) || desc_lower.contains(needle))
        {
            score = score.saturating_add(5);
        }
    }
    score
}

/// 查找发现工具调用的 query 参数；兼容模型把 query 编码为 JSON 字符串的形式。
pub fn discovery_query(arguments: &Value) -> Option<&str> {
    arguments.get("query").and_then(Value::as_str)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool(name: &str, description: &str) -> ToolDef {
        ToolDef {
            name: name.to_string(),
            description: description.to_string(),
            parameters: json!({
                "type": "object",
                "properties": {"path": {"type": "string"}},
                "required": ["path"]
            }),
        }
    }

    #[test]
    fn initial_surface_is_small_but_discovery_preserves_specialized_access() {
        let mut tools = vec![
            tool("read_file", "读取工作区文件"),
            tool("list_dir", "列出目录内容"),
            tool("write_file", "写入文件"),
            tool("office_automation", "生成 Excel 工作簿和 Word 文档"),
            tool("browser", "浏览器网页交互与截图"),
            tool("git_diff", "读取 Git 工作区差异"),
        ];
        tools.extend((0..24).map(|i| tool(&format!("special_{i}"), "专用能力")));
        let mut disclosure = ToolDisclosure::new(&tools, "解释一下这个功能", ModeKind::Agent);
        let first = disclosure.active_tools();
        assert!(first
            .iter()
            .any(|tool| tool.name == "_marguerite_discover_tools"));
        assert!(first.iter().any(|tool| tool.name == "read_file"));
        assert!(!first.iter().any(|tool| tool.name == "office_automation"));
        assert!(
            disclosure.metrics().initially_exposed_tools < disclosure.metrics().available_tools
        );

        let output = disclosure.discover("操作 Excel 表格");
        assert!(output.contains("office_automation"), "{output}");
        assert!(disclosure
            .active_tools()
            .iter()
            .any(|tool| tool.name == "office_automation"));
    }

    /// 不变量：首轮可见面必须包含 `CORE_TOOL_NAMES ∩ available`，
    /// 即使非常驻工具的 schema 把预算撑爆也不得裁掉常驻集合。
    #[test]
    fn initial_face_keeps_resident_core_under_budget_pressure() {
        let core = [
            "read_file",
            "write_file",
            "str_replace_editor",
            "list_dir",
            "shell_exec",
            "list_skills",
            "use_skill",
        ];
        let mut tools: Vec<ToolDef> = core
            .iter()
            .map(|name| {
                // read_file 故意给一个超大 schema：常驻集合即使超预算也不得被裁。
                let desc = if *name == "read_file" {
                    "x".repeat(2_000_000)
                } else {
                    "核心工具".to_string()
                };
                tool(name, &desc)
            })
            .collect();
        // 目录必须 > MAX_INITIAL_TOOLS 才会启用发现器（否则窄目录全量暴露）。
        for i in 0..30 {
            tools.push(tool(&format!("filler_{i}"), "普通工具"));
        }
        // 非常驻工具用超大 schema 撑爆任何合理预算（8MB ASCII ≈ 2.7M tokens，
        // 即使上下文窗口按 1M 计算也会触发裁剪）。
        tools.push(tool("giant_0", &"x".repeat(8_000_000)));
        for i in 1..4 {
            tools.push(tool(&format!("giant_{i}"), "普通非常驻工具"));
        }
        let disclosure = ToolDisclosure::new(&tools, "读一个文件", ModeKind::Agent);
        let names: Vec<String> = disclosure
            .active_tools()
            .into_iter()
            .map(|tool| tool.name)
            .collect();
        for required in core {
            assert!(
                names.iter().any(|name| name == required),
                "预算裁剪不得移除常驻工具 {required}：{names:?}"
            );
        }
        // 非常驻的超大 schema 被裁掉，但名字仍留在发现器索引里。
        assert!(!names.iter().any(|name| name == "giant_0"), "{names:?}");
        let discover = disclosure
            .active_tools()
            .into_iter()
            .find(|tool| tool.name == DISCOVER_TOOLS_NAME)
            .expect("宽目录应启用发现器");
        assert!(
            discover.description.contains("giant_0"),
            "未展开工具必须留在索引里：{}",
            discover.description
        );
        let available = disclosure.metrics().available_tools;
        assert!(
            disclosure.metrics().initially_exposed_tools >= core.len().min(available),
            "initially_exposed 必须覆盖常驻集合"
        );
    }

    /// 回归锁：Bloom 锚定冷启动只给 shell_exec/str_replace_editor 时，
    /// 常驻读写与技能发现工具仍必须首轮可见（历史缺陷：模型自述“没有 read_file”）。
    #[test]
    fn anchored_narrowed_face_still_exposes_resident_core() {
        let catalog = vec![
            tool("read_file", "读取文件"),
            tool("write_file", "写入文件"),
            tool("str_replace_editor", "编辑文件"),
            tool("shell_exec", "执行命令"),
            tool("list_skills", "列出技能"),
            tool("use_skill", "加载技能"),
            tool("office_automation", "生成 Office 文档"),
        ];
        let anchored = vec![
            tool("shell_exec", "执行命令"),
            tool("str_replace_editor", "编辑文件"),
        ];
        let face = SessionToolFace::bootstrap_narrowed(catalog, &anchored, ModeKind::Agent);
        let names: Vec<String> = face
            .active_tools()
            .into_iter()
            .map(|tool| tool.name)
            .collect();
        for required in ["read_file", "write_file", "list_skills", "use_skill"] {
            assert!(
                names.iter().any(|name| name == required),
                "锚定收窄不得移除常驻工具 {required}：{names:?}"
            );
        }
    }

    #[test]
    fn ask_mode_does_not_advertise_or_discover_denied_write_tools() {
        let tools = vec![
            tool("read_file", "读取文件"),
            tool("write_file", "写文件"),
            tool("office_automation", "生成并编辑 Excel 工作簿"),
        ];
        let mut disclosure = ToolDisclosure::new(&tools, "生成 Excel 表格", ModeKind::Plan);
        let first = disclosure.active_tools();
        assert!(!first.iter().any(|tool| tool.name == "write_file"));
        assert!(!first.iter().any(|tool| tool.name == "office_automation"));
        let result = disclosure.discover("Excel 工作簿");
        assert!(!result.contains("已按需加载以下工具"));
        assert!(!disclosure
            .active_tools()
            .iter()
            .any(|tool| tool.name == "office_automation"));
    }

    #[test]
    fn fixed_face_is_exposed_verbatim_and_covers_six_capability_families() {
        let tools: Vec<ToolDef> = FIXED_FACE
            .iter()
            .map(|name| tool(name, "x"))
            .chain((0..10).map(|i| tool(&format!("special_{i}"), "专用能力")))
            .collect();
        let disclosure = ToolDisclosure::new(&tools, "随便什么请求", ModeKind::Agent);
        let names: Vec<String> = disclosure
            .active_tools()
            .into_iter()
            .map(|tool| tool.name)
            .collect();
        for required in FIXED_FACE {
            assert!(
                names.iter().any(|name| name == required),
                "固定面缺少 {required}"
            );
        }
        // 六个能力族（文件/浏览器/记忆/知识/技能/桌面/脚本）必须首轮可见。
        for family in [
            "read_file",
            "browser",
            "memory_search",
            "kb_search",
            "use_skill",
            "desktop_action",
            "computer_use",
            "shell_exec",
        ] {
            assert!(
                names.iter().any(|name| name == family),
                "能力族缺失：{family}"
            );
        }
        // 故意不按请求词裁剪：同一工具面在不同请求下逐字节一致。
        let other = ToolDisclosure::new(&tools, "帮我点一下记事本", ModeKind::Agent);
        let other_names: Vec<String> = other
            .active_tools()
            .into_iter()
            .map(|tool| tool.name)
            .collect();
        assert_eq!(names, other_names, "首轮工具面不得随用户文本变化");
    }

    #[test]
    fn initial_schema_budget_is_one_quarter_of_tool_context() {
        let tools: Vec<ToolDef> = (0..40)
            .map(|i| {
                tool(
                    &format!("special_tool_{i}"),
                    "专用能力的详细说明。用于处理用户明确提出的领域任务，并保留完整操作边界。",
                )
            })
            .collect();
        let disclosure = ToolDisclosure::new(&tools, "解释概念", ModeKind::Agent);
        assert!(
            disclosure.metrics().initial_estimated_tokens <= disclosure.metrics().budget_tokens,
            "首轮估算 {} 超过预算 {}",
            disclosure.metrics().initial_estimated_tokens,
            disclosure.metrics().budget_tokens
        );
        assert_eq!(disclosure.metrics().available_tools, 40);
        assert!(disclosure
            .active_tools()
            .iter()
            .any(|tool| tool.name == DISCOVER_TOOLS_NAME));
    }

    #[test]
    fn oversized_schema_is_removed_to_respect_the_hard_initial_budget() {
        // 目录必须严格超过 MAX_INITIAL_TOOLS（22）才会启用发现器；
        // 正好 22 件会被当作窄目录全量暴露，这条预算守卫根本没被触发。
        let mut tools: Vec<ToolDef> = (0..22)
            .map(|i| tool(&format!("special_tool_{i}"), "专用能力"))
            .collect();
        tools.push(tool("read_file", &"x".repeat(140_000)));
        let disclosure = ToolDisclosure::new(&tools, "读取文件", ModeKind::Agent);
        assert!(
            disclosure.metrics().initial_estimated_tokens <= disclosure.metrics().budget_tokens,
            "大 schema 必须被硬预算收敛"
        );
        assert!(disclosure
            .active_tools()
            .iter()
            .any(|tool| tool.name == DISCOVER_TOOLS_NAME));
    }

    #[test]
    fn reserved_name_collision_keeps_the_registered_tool_callable() {
        let mut tools = vec![tool(DISCOVER_TOOLS_NAME, "MCP 用户工具，负责调用另一系统")];
        tools.extend((0..20).map(|i| tool(&format!("special_{i}"), "专用能力")));
        let disclosure = ToolDisclosure::new(&tools, "查看信息", ModeKind::Agent);
        assert!(!disclosure.is_enabled(), "同名冲突时关闭内部发现器");
        assert!(!disclosure.is_discovery_tool(DISCOVER_TOOLS_NAME));
        assert!(disclosure.permits(DISCOVER_TOOLS_NAME));
        assert!(disclosure
            .active_tools()
            .iter()
            .any(|tool| tool.name == DISCOVER_TOOLS_NAME
                && tool.description.contains("MCP 用户工具")));
    }

    #[test]
    fn discovery_query_requires_a_string_field() {
        assert_eq!(
            discovery_query(&json!({"query": "browser"})),
            Some("browser")
        );
        assert_eq!(discovery_query(&json!({"query": 1})), None);
    }

    fn wide_tools() -> Vec<ToolDef> {
        let mut tools = vec![
            tool("read_file", "读取工作区文件"),
            tool("web_search", "联网搜索实时信息"),
            tool("shell_exec", "执行命令"),
        ];
        tools.extend((0..12).map(|i| tool(&format!("special_{i}"), "专用能力")));
        tools
    }

    /// 宽目录：固定高频面全部存在 + 专用工具，保证发现器启用。
    fn wide_catalog() -> Vec<ToolDef> {
        let mut tools: Vec<ToolDef> = FIXED_FACE
            .iter()
            .map(|name| tool(name, "固定高频面工具"))
            .collect();
        tools.push(tool("web_research", "联网研究网页资料并汇总来源"));
        tools.push(tool("office_automation", "生成 Excel 工作簿和 Word 文档"));
        tools.extend((0..8).map(|i| tool(&format!("special_{i}"), "专用能力")));
        tools
    }

    fn names(tools: &[ToolDef]) -> Vec<String> {
        tools.iter().map(|tool| tool.name.clone()).collect()
    }

    #[test]
    fn session_face_is_byte_stable_across_turns() {
        // W4.2 契约：同一会话内工具数组逐字节相同，不随用户文本变化。
        // 变异说明：把 `with_face` 换回「每轮 ToolDisclosure::new 后取 active」
        // 的旧按需预热实现，本用例立刻变红。
        let tools = wide_catalog();
        let face = Arc::new(Mutex::new(SessionToolFace::bootstrap(
            tools.clone(),
            ModeKind::Agent,
        )));
        let requests = [
            "你好",
            "你觉得这个方案怎么样",
            "谢谢！",
            "在吗",
            "今天天气不错",
        ];
        let first = names(
            &ToolDisclosure::with_face(&tools, requests[0], ModeKind::Agent, Arc::clone(&face))
                .active_tools(),
        );
        assert!(!first.is_empty());
        for request in &requests[1..] {
            let turn =
                ToolDisclosure::with_face(&tools, request, ModeKind::Agent, Arc::clone(&face));
            assert_eq!(
                names(&turn.active_tools()),
                first,
                "会话工具面不得随用户文本变化：{request}"
            );
        }
    }

    #[test]
    fn bloom_narrow_face_deadlock_repro() {
        let catalog = wide_catalog();
        let anchor = crate::mode::anchoring::AnchorState::new();
        let narrowed = crate::orchestration::bloom_anchor_tools(&anchor, &catalog);
        assert_eq!(narrowed.len(), 2, "Anchored 阶段只允许 2 件工具");

        let face = Arc::new(Mutex::new(SessionToolFace::bootstrap_narrowed(
            catalog.clone(),
            &narrowed,
            ModeKind::Bloom,
        )));
        let mut disclosure = ToolDisclosure::with_face_narrowed(
            &catalog,
            &narrowed,
            "帮我截个图",
            ModeKind::Bloom,
            face,
        );

        assert!(
            disclosure.is_discovery_tool(DISCOVER_TOOLS_NAME),
            "Bloom 收窄面必须仍带发现器；否则发现器自身也会同码 TOOL_SCHEMA_NOT_LOADED"
        );
        // 常驻集合（CORE_TOOL_NAMES）在锚定态也必须首轮可见：
        // 历史缺陷是 Bloom 冷启动只给 2 件工具，模型因此自述“没有 computer_use/read_file”。
        assert!(
            disclosure.permits("computer_use"),
            "常驻集合不得被锚定收窄裁掉"
        );
        assert!(disclosure.permits("shell_exec"), "锚定工具必须可用");
        assert!(
            !disclosure.permits("special_0"),
            "非常驻工具仍应由发现器按需展开"
        );

        let output = disclosure.discover("special_0");
        assert!(
            disclosure.permits("special_0"),
            "发现后必须真正把 schema 装上：{output}"
        );
        assert!(
            disclosure
                .active_tools()
                .iter()
                .any(|tool| tool.name == "special_0"),
            "下一轮请求必须包含 special_0"
        );
        assert!(!disclosure.permits("__not_a_tool"), "目录外工具不得被放行");
    }

    /// 截断提示点名的 `tool_output_retrieve` 必须在首轮可见。
    ///
    /// 修复前：它只在目录里、不在固定面，宽目录下首轮不可见 → 模型照提示调用
    /// 直接拿到 `TOOL_SCHEMA_NOT_LOADED`。修复后：常驻首轮面。
    #[test]
    fn tool_output_retrieve_is_in_the_first_round_face() {
        let mut catalog = wide_catalog();
        catalog.push(tool(
            "tool_output_retrieve",
            "取回被截断的工具输出全文（按指纹）",
        ));
        let face = SessionToolFace::bootstrap(catalog, ModeKind::Agent);
        assert!(face.discovery_enabled, "宽目录应启用按需发现");
        assert!(
            face.exposes("tool_output_retrieve"),
            "截断提示点名的工具必须首轮可见，否则模型调用直接 TOOL_SCHEMA_NOT_LOADED"
        );
    }

    #[test]
    fn discover_only_appends_and_keeps_sorted_order() {
        let tools = wide_catalog();
        let face = Arc::new(Mutex::new(SessionToolFace::bootstrap(
            tools.clone(),
            ModeKind::Agent,
        )));
        let mut turn =
            ToolDisclosure::with_face(&tools, "解释一下", ModeKind::Agent, Arc::clone(&face));
        let before = names(&turn.active_tools());
        assert!(turn.is_enabled(), "宽目录应启用发现器");
        assert!(!before.contains(&"web_research".to_string()));

        let output = turn.discover("web");
        assert!(output.contains("web_research"), "{output}");
        let after = names(&turn.active_tools());
        for name in &before {
            assert!(after.contains(name), "发现不得删除既有工具：{name}");
        }
        assert!(after.contains(&"web_research".to_string()));
        assert!(
            after.windows(2).all(|pair| pair[0] < pair[1]),
            "工具面必须按名字排序：{after:?}"
        );

        // 下一轮复用同一会话面：数组不变（只追加、不回退）。
        let next =
            ToolDisclosure::with_face(&tools, "换个话题", ModeKind::Agent, Arc::clone(&face));
        assert_eq!(names(&next.active_tools()), after);
        assert_eq!(next.metrics().initially_exposed_tools, after.len() - 1);

        // 再次发现同一查询：没有新工具可加，数组逐字节不变。
        let mut again =
            ToolDisclosure::with_face(&tools, "继续", ModeKind::Agent, Arc::clone(&face));
        let text = again.discover("web");
        assert!(text.contains("未找到"), "{text}");
        assert_eq!(names(&again.active_tools()), after);
    }

    #[test]
    fn session_face_bootstrap_is_order_independent_and_mode_filtered() {
        let mut tools = wide_catalog();
        let first =
            names(&SessionToolFace::bootstrap(tools.clone(), ModeKind::Agent).active_tools());
        tools.reverse();
        let second = names(&SessionToolFace::bootstrap(tools, ModeKind::Agent).active_tools());
        assert_eq!(first, second, "工具面不得依赖目录输入顺序");

        let plan = SessionToolFace::bootstrap(wide_catalog(), ModeKind::Plan);
        let plan_names = names(&plan.active_tools());
        assert!(
            !plan_names.contains(&"write_file".to_string()),
            "Plan 模式不得暴露写工具：{plan_names:?}"
        );
        assert!(plan_names.contains(&"read_file".to_string()));
    }

    #[test]
    fn separate_sessions_do_not_share_discovery_results() {
        // 会话切换 = 新面：上一会话的发现结果不会被带过去。
        let tools = wide_catalog();
        let mut first = ToolDisclosure::new(&tools, "解释一下", ModeKind::Agent);
        let second = ToolDisclosure::new(&tools, "解释一下", ModeKind::Agent);
        assert!(first.discover("web").contains("web_research"));
        assert!(!names(&second.active_tools()).contains(&"web_research".to_string()));
    }

    #[test]
    fn direct_answer_request_does_not_resize_the_session_face() {
        // W4.2：直答判定不再裁剪工具数组（只作为观测/尾部提示输入）。
        let tools = wide_tools();
        let direct = ToolDisclosure::new(&tools, "你觉得今天桂林好看吗", ModeKind::Agent);
        assert!(direct.metrics().direct_answer, "主观评价短句应判定为直答");
        let task = ToolDisclosure::new(&tools, "帮我重构这个模块", ModeKind::Agent);
        assert!(!task.metrics().direct_answer);
        assert_eq!(
            names(&direct.active_tools()),
            names(&task.active_tools()),
            "直答轮与任务轮的工具数组必须一致"
        );
        assert!(!direct.active_tools().is_empty());
    }

    #[test]
    fn realtime_weather_question_keeps_the_full_surface() {
        let tools = wide_tools();
        let disclosure = ToolDisclosure::new(&tools, "你觉得桂林明天会不会下雨", ModeKind::Agent);
        assert!(!disclosure.metrics().direct_answer, "实时天气不得走直答");
        assert!(!disclosure.active_tools().is_empty());
    }

    #[test]
    fn action_requests_are_never_direct_answer() {
        for request in [
            "你好，帮我查一下今天的汇率",
            "你觉得这个代码怎么样",
            "谢谢，顺便生成一个 Excel",
            "画一棵树",
            "在吗？打开浏览器搜资料",
        ] {
            assert!(
                !is_direct_answer_request(request),
                "动作意图不得判为直答：{request}"
            );
        }
    }

    #[test]
    fn long_conversational_text_is_not_direct_answer() {
        let long = "你觉得这个方案里关于多智能体协同和上下文压缩的设计在长期运行下是否还站得住脚，我担心扩展性";
        assert!(!is_direct_answer_request(long), "超长请求必须保留工具面");
        assert!(is_direct_answer_request("你好"));
        assert!(is_direct_answer_request("谢谢！"));
        assert!(!is_direct_answer_request(""));
    }

    #[test]
    fn scoped_fifteen_tools_have_stable_hash_for_three_rounds() {
        use sha2::{Digest, Sha256};

        fn hash_names(items: &[String]) -> String {
            let mut hasher = Sha256::new();
            for name in items {
                hasher.update(name.as_bytes());
                hasher.update(b"\n");
            }
            format!("{:x}", hasher.finalize())
        }

        let task = "重构登录模块并添加单元测试";
        let mut tools = vec![
            tool("read_file", "读取登录模块源码"),
            tool("write_file", "写入登录模块文件"),
            tool("str_replace_editor", "重构登录模块并替换内容"),
            tool("list_dir", "列出登录模块目录"),
            tool("shell_exec", "运行登录模块单元测试"),
            tool("list_skills", "列出测试技能"),
            tool("search_skills", "检索重构测试技能"),
            tool("use_skill", "加载单元测试技能"),
            tool("apply_patch", "给登录模块应用重构补丁"),
            tool("grep", "搜索登录模块的单元测试"),
            tool("code_exec", "执行登录模块单元测试代码"),
            tool("codebase_search", "搜索登录模块代码库"),
            tool("find_files", "查找登录模块相关文件"),
            tool("git", "登录模块版本控制"),
        ];
        tools.extend((0..12).map(|i| tool(&format!("noise_{i}"), "无关专用工具")));
        let skills: Vec<(String, String)> = Vec::new();
        let mut face = SessionToolFace::bootstrap_scoped(
            tools.clone(),
            ModeKind::Agent,
            "test-hash-15",
            task,
            &skills,
        );
        let first_names = names(&face.active_tools());
        assert_eq!(
            first_names.len(),
            15,
            "首轮必须是 8 核心 + 6 top-k + 1 发现器"
        );
        let first_hash = hash_names(&first_names);

        for round in 2..=3 {
            face.extend_scoped("test-hash-15", task, &skills);
            let names_now = names(&face.active_tools());
            assert_eq!(names_now, first_names, "第 {round} 轮工具集发生变化");
            assert_eq!(
                hash_names(&names_now),
                first_hash,
                "第 {round} 轮 hash 抖动"
            );
        }
        println!("tool_hash_15={first_hash}");
    }
}
