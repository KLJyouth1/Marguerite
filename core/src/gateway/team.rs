//! 专家团队方法族（team.* / experts.* / agent.profile.*）
//!
//! 管理专家团队组合的持久化，执行专家团队一键启动（Team::run），
//! 以及用户画像分析与自动抽取。

use std::sync::Arc;

use serde_json::{json, Value};

use crate::events::{Envelope, EventBus, EventType};
use crate::gateway::_helpers::param_str;
use crate::persistence::config::Config;

/// 长任务台账的心跳超时阈值（秒）。
///
/// 与下面的心跳循环周期（[`SWARM_HEARTBEAT_TICK_S`]）配对：60s = 允许连续丢 4 次
/// 心跳才判 stale。它只影响**台账/看板**的心跳健康度，不参与整轮超时预算
/// （后者由 `budget_policy::team_run_timeout` 按成员数推导）。
const SWARM_HEARTBEAT_INTERVAL_S: i64 = 60;
/// 心跳循环周期（秒）。
const SWARM_HEARTBEAT_TICK_S: u64 = 15;

/// detached 执行入口的思考档位解析（`team.run` / `team.run.background` /
/// `formation.run` / `orchestrate` 各形态 / `plans.parallel.run` 共用）。
///
/// 为什么必须在入口解析一次：`TURN_EFFORT` 是 task-local，RPC 分派任务与
/// `tokio::spawn` 出来的后台任务都拿不到调用方的档位；入口解析后按值带进执行体，
/// 成员与工具调用才与顶层同档。
///
/// 返回 `(档位, 来源)`：来源只用于日志，让「这一档从哪来」可核对——
/// - `session_persisted`：会话里有用户持久档位（`session.thinking.set` 落的）；
/// - `turn_scoped`：调用方本就在本轮显式档位作用域内（如对话回合发起编排）；
/// - `default_fallback`：两者都没有 → 显式回落 [`ThinkingEffort::Normal`]，
///   **不**交给自适应档（否则会被升到最高档，用户看到的就是「没选也极限思考」）。
///
/// **必须在 spawn 之前调用**：持久档位落盘路径由 `Config::data_dir()` 决定，
/// 而配置目录覆盖是线程局部的（见 `agent::role_context` 模块头）。
pub(crate) fn entry_effort(
    session: &str,
) -> (crate::model::thinking::ThinkingEffort, &'static str) {
    use crate::model::thinking::{
        current_turn_effort, session_effort_or_persisted, ThinkingEffort,
    };
    let persisted = crate::agent::role_context::persisted_effort(Some(session));
    let turn = current_turn_effort();
    match session_effort_or_persisted(persisted) {
        // 本轮显式档位优先于持久档位（优先级只在 `session_effort_or_persisted` 定义）。
        Some(effort) if turn.is_some() => (effort, "turn_scoped"),
        Some(effort) => (effort, "session_persisted"),
        None => (ThinkingEffort::Normal, "default_fallback"),
    }
}

// ── 专家团队持久化组合（data_dir/team_compositions.json）──

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Default, PartialEq)]
struct TeamCompositionMember {
    role: String,
    brief: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Default, PartialEq)]
struct TeamComposition {
    id: String,
    name: String,
    goal: String,
    members: Vec<TeamCompositionMember>,
}

fn team_compositions_path() -> std::path::PathBuf {
    Config::data_dir().join("team_compositions.json")
}

fn team_compositions_load() -> Result<Vec<TeamComposition>, String> {
    let path = team_compositions_path();
    match std::fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str(&text)
            .map_err(|error| format!("解析团队组合 {} 失败：{error}", path.display())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(format!("读取团队组合 {} 失败：{error}", path.display())),
    }
}

fn team_compositions_save_all(items: &[TeamComposition]) -> Result<(), String> {
    let path = team_compositions_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("创建团队组合目录失败 {}：{}", parent.display(), e))?;
    }
    let raw =
        serde_json::to_string_pretty(items).map_err(|e| format!("序列化团队组合失败：{e}"))?;
    crate::persistence::write_json_atomic(&path, &raw)
        .map_err(|e| format!("保存团队组合失败 {}：{}", path.display(), e))
}

/// 专家团名册：id 与 `workbench/backend/marguerite_workbench/expert_teams.py` 的
/// `TEAM_DEFS` 对齐；角色标签收敛到 Rust 内建八人设（`role_table_for_label`），
/// 这样团队模式能复用蒸馏后的完整专家提示，而不是一句泛化的「你是专家」。
///
/// 为什么名册要落到 Rust：输入框选中的团队此前**根本没有传进执行层**
/// （`orchestrate.run` 只转发 goal），团队模式仍按关键词自动检测角色 ——
/// 目标里没有「代码/测试」时只跑 1 个通用执行者，两个不同专家团产出完全雷同。
const EXPERT_ROSTERS: &[(&str, &[(&str, &str)])] = &[
    (
        "deck_craft",
        &[
            (
                "文档",
                "内容策略与叙事结构：明确受众、主线与每页主张，给出页面大纲与讲稿要点。",
            ),
            (
                "架构设计",
                "演示结构与信息层级：把大纲落成页序、每页版式与图表类型。",
            ),
            (
                "重构优化",
                "视觉与版式统一：检查配色、字号、留白与图表一致性，列出修改清单。",
            ),
        ],
    ),
    (
        "fullstack_craft",
        &[
            (
                "架构设计",
                "方案与接口设计：模块边界、数据模型、接口契约与失败路径。",
            ),
            (
                "编码实现",
                "前后端实现：给出可直接合并的代码改动与文件清单。",
            ),
            (
                "测试验证",
                "测试与验收：覆盖主路径、边界与回归，给出可复现命令。",
            ),
            ("安全", "安全审计：鉴权、注入、越权、密钥与依赖风险评估。"),
        ],
    ),
    (
        "strategy_council",
        &[
            ("调研", "市场与竞争事实：规模、玩家、政策与可核证数据。"),
            (
                "架构设计",
                "战略路径与取舍：给出 2-3 条路线及各自代价与前提。",
            ),
            ("文档", "决策备忘录：结论、证据、风险与下一步负责人。"),
        ],
    ),
    (
        "data_insight",
        &[
            ("调研", "数据口径与来源核验：指标定义、样本范围与偏差。"),
            ("编码实现", "分析与可视化脚本：可复现的查询/计算代码。"),
            ("测试验证", "口径校验：交叉验证关键数字，列出不一致项。"),
            ("文档", "结论报告：图表 + 解释 + 局限。"),
        ],
    ),
    (
        "legal_guard",
        &[
            ("调研", "法规与判例检索：适用条款、管辖与时效。"),
            ("安全", "合规风险评估：红线、灰区与缓释措施。"),
            ("文档", "合规意见书：结论分级（可做/需整改/不可做）与依据。"),
        ],
    ),
    (
        "invest_lab",
        &[
            ("调研", "基本面与行业事实：财务、竞争与周期位置。"),
            ("编码实现", "量化回测：数据、信号、成本与滑点假设。"),
            ("测试验证", "回测有效性：过拟合、幸存者偏差与样本外检验。"),
            ("文档", "投资备忘录：论点、估值区间、风险与跟踪指标。"),
        ],
    ),
    (
        "game_forge",
        &[
            (
                "架构设计",
                "玩法与系统设计：核心循环、数值与经济、关卡节奏。",
            ),
            ("编码实现", "原型实现：可运行的最小玩法闭环与资产清单。"),
            ("测试验证", "可玩性验证：操作、反馈、难度曲线与崩溃路径。"),
            ("重构优化", "性能与手感：帧率、输入延迟与资源体积优化项。"),
        ],
    ),
    (
        "product_craft",
        &[
            ("调研", "用户与场景：目标用户、关键任务、现有替代方案。"),
            ("架构设计", "信息架构与流程：主路径、状态与异常分支。"),
            ("文档", "PRD：范围、验收标准、埋点与非目标。"),
            ("测试验证", "验收核对：逐条验收标准与可复现步骤。"),
        ],
    ),
    // TRAE 官方最佳实践蒸馏的三支团队：角色名对齐 `agent::expertise::TRAE_SPECIALISTS`，
    // 由 `roster_specs` 按 label 命中完整专家人设（含 mindset / playbook）。
    (
        "trae_fullstack_delivery",
        &[
            (
                "前端架构",
                "组件边界与数据流：目录结构、状态归属、懒加载与性能预算。",
            ),
            (
                "后端架构",
                "接口契约与数据层：请求/响应/错误码、表结构与失败路径。",
            ),
            (
                "API 测试",
                "契约与边界：有效/无效/边界三类输入、错误码一致性、可复现命令。",
            ),
            (
                "DevOps",
                "发布与回滚：流水线阶段、灰度策略、监控阈值与运行手册。",
            ),
        ],
    ),
    (
        "trae_design_to_code",
        &[
            (
                "UI 设计",
                "组件与状态：变体/状态矩阵、设计 token、窄屏折叠与可访问性。",
            ),
            (
                "前端架构",
                "实现结构：token 落地、组件分层、响应式与交互状态。",
            ),
            (
                "性能优化",
                "前后对比：首屏与交互延迟基准、瓶颈定位、优化验证数据。",
            ),
        ],
    ),
    (
        "trae_ai_feature",
        &[
            (
                "AI 集成",
                "模型接入与编排：提示/工具最小集、评测集与通过门槛、成本与延迟。",
            ),
            (
                "后端架构",
                "服务侧落地：调用链、限流重试、缓存与失败降级路径。",
            ),
            (
                "合规审查",
                "数据与条款：收集类别、留存期限、第三方共享与风险分级。",
            ),
        ],
    ),
];

/// 解析团队 id → 名册 `(role, brief)`。
///
/// 静态专家团（[`EXPERT_ROSTERS`]）优先；未命中时查**交付团队契约**
/// （[`crate::agent::team_contract`]）。契约团队的 brief 由 `SeatContract` 渲染，
/// 因此「职责边界 / 不做什么 / 必须产出 / 验收门禁 / 升级路径」会随名册一起
/// 进入 `roster_specs` 的成员任务提示（不是只存在文档里）。
fn expert_roster(id: &str) -> Option<Vec<(String, String)>> {
    if let Some((_, roster)) = EXPERT_ROSTERS.iter().find(|(key, _)| *key == id) {
        return Some(
            roster
                .iter()
                .map(|(role, brief)| ((*role).to_string(), (*brief).to_string()))
                .collect(),
        );
    }
    crate::agent::team_contract::roster(id)
}

/// 内建专家团目录（`id` + 角色标签），供对话产线的名册候选使用。
///
/// 为什么导出而不是让产线自己列一份：名册一旦有两份，就会出现「UI 能选、执行不认识」
/// 的漂移（DEF-10 同族）。这里返回 `&'static str`，调用方不可能改写它。
pub fn builtin_rosters() -> Vec<(&'static str, Vec<String>)> {
    let mut out: Vec<(&'static str, Vec<String>)> = EXPERT_ROSTERS
        .iter()
        .map(|(id, roster)| {
            (
                *id,
                roster.iter().map(|(role, _)| (*role).to_string()).collect(),
            )
        })
        .collect();
    // 契约团队与静态名册同源进入目录：`line.catalog` / `line run` 的可解析性校验
    // 因此能认识 `delivery_squad`，不会把它判成「团队 id 不存在」。
    for c in crate::agent::team_contract::contracts() {
        out.push((
            c.id.as_str(),
            c.seats.iter().map(|s| s.role.clone()).collect(),
        ));
    }
    out
}

/// 内建角色标签全集（去重、保序）——产线 `fanout`/`relay` 阶段的候选名册。
pub fn builtin_role_labels() -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for entry in EXPERT_ROSTERS {
        for (role, _) in entry.1 {
            if !out.iter().any(|r| r == role) {
                out.push((*role).to_string());
            }
        }
    }
    for c in crate::agent::team_contract::contracts() {
        for s in &c.seats {
            if !out.iter().any(|r| r == &s.role) {
                out.push(s.role.clone());
            }
        }
    }
    out
}

// ── 开工前澄清问卷（团队启动前；由 gateway/clarify.rs 装载进 QuestionQueue）──

/// deck_craft 开工问卷导语。必须如实写明「会员状态未自动探测」，
/// 否则用户会以为选项里的「可用/不可用」是引擎探测出来的事实。
const DECK_CRAFT_KICKOFF_INTRO: &str =
    "PPT 专家团队（deck_craft）开工前先对齐：生成方式（操控软件 / 脚本生成 / 其他自填）、\
     大纲确认与图片来源。选择「操控电脑」后会追问所用软件及其会员素材库可用性 ——\
     会员状态当前由引擎标记为未探测，请以你本机的真实情况回答，引擎不会替你假定。";

/// 会员/素材库探测的三态（诚实口径：探测到可用 / 探测到不可用 / 未探测）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MembershipProbe {
    /// 探测到可用：素材库/模板/字体经感知层确认真实可达
    Available,
    /// 探测到不可用：确认无会员或素材库不可用
    Unavailable,
    /// 未探测：没有（或无法）完成自动探测
    NotProbed,
}

impl MembershipProbe {
    /// 机器可读值（写进问卷字段/回执，供后续接线时不改形状）
    pub fn as_str(self) -> &'static str {
        match self {
            MembershipProbe::Available => "available",
            MembershipProbe::Unavailable => "unavailable",
            MembershipProbe::NotProbed => "not_probed",
        }
    }

    /// 面向用户的文案 —— 直接进问题标题，避免「看起来像探测过」的错觉。
    pub fn label(self) -> &'static str {
        match self {
            MembershipProbe::Available => "探测到可用",
            MembershipProbe::Unavailable => "探测到不可用",
            MembershipProbe::NotProbed => "未探测",
        }
    }
}

/// 会员/素材库的当前探测态。
///
/// 诚实默认：自动探测需要 computer-use 感知层的多步 GUI 作业
/// （`tools::computer_use::dispatch` 先要求配置 VLMM，否则 VISION_UNAVAILABLE），
/// 而问卷开启这条 RPC 链路没有可同步完成的探测目标 —— 因此这里**不新写屏幕抓取、
/// 不假定任何软件有会员**，如实返回 `NotProbed`。接线探测属于执行期能力，见模块汇报。
pub fn current_membership_probe() -> MembershipProbe {
    MembershipProbe::NotProbed
}

fn choice(label: &str, description: &str) -> crate::mode::ask::QuestionOption {
    crate::mode::ask::QuestionOption {
        label: label.to_string(),
        description: Some(description.to_string()),
    }
}

/// 可复用问卷片段：图片来源（A 网络 / B 自动生成 / C 指定目录 + 「其他」自填走 allow_other）。
///
/// 复用落点：任何需要图源决策的团队都直接调用本函数，再按需覆盖 `depends_on`。
pub fn image_source_question() -> crate::mode::ask::Question {
    crate::mode::ask::Question {
        id: "deck_image_source".into(),
        header: Some("图片来源".into()),
        question: "PPT 使用的图片来源？".into(),
        options: vec![
            choice("网络获取图片", "联网检索/获取图片，需要出网且注意素材授权"),
            choice("自动生成图片", "由程序生成图表/示意，不外网取图"),
            choice(
                "指定目录图片",
                "使用本机目录中的现有图片；请在「其他」补充目录路径",
            ),
        ],
        multi_select: false,
        allow_other: true,
        depends_on: None,
    }
}

/// 可复用问卷片段：大纲确认（交付前必须对齐页面大纲）。
pub fn outline_confirmation_question() -> crate::mode::ask::Question {
    crate::mode::ask::Question {
        id: "deck_outline".into(),
        header: Some("大纲确认".into()),
        question: "页面大纲如何确认？团队成员会按这条回答直接落结构。".into(),
        options: vec![
            choice("按需求中的大纲执行", "需求描述里已给出大纲，原样使用"),
            choice("先生成大纲再逐项确认", "团队先出大纲草案，再回到这里复核"),
        ],
        multi_select: false,
        allow_other: true,
        depends_on: None,
    }
}

/// 团队专属开工问卷登记表：目前只有 deck_craft（首例）。
///
/// 返回 `(导语, 问题集)`；问题集带分支依赖，由 clarify.rs 装载进
/// [`crate::mode::ask::QuestionQueue`] 并按批派发卡。
pub fn kickoff_questionnaire_for(
    team_id: &str,
) -> Option<(&'static str, Vec<crate::mode::ask::Question>)> {
    match team_id {
        "deck_craft" => Some((DECK_CRAFT_KICKOFF_INTRO, deck_craft_kickoff_questions())),
        _ => None,
    }
}

fn deck_craft_kickoff_questions() -> Vec<crate::mode::ask::Question> {
    use crate::mode::ask::{Question, QuestionDependency};
    let probe = current_membership_probe();
    let gate_operate = QuestionDependency {
        question: "deck_form".into(),
        answer: Some("操控电脑".into()),
    };
    let gate_any_form = QuestionDependency {
        question: "deck_form".into(),
        answer: None,
    };
    vec![
        Question {
            id: "deck_form".into(),
            header: Some("生成方式".into()),
            question: "这份 PPT 希望怎样生成？".into(),
            options: vec![
                choice("操控电脑", "真实驱动本机安装的演示软件（如 WPS）生成页面"),
                choice(
                    "脚本生成",
                    "由脚本/程序直接产出大纲与 PPT 结构，不驱动本机软件",
                ),
            ],
            multi_select: false,
            // C 分支：自由描述生成方式（自定义答案不会解锁 A 分支专属追问，见 ready_batch 口径）
            allow_other: true,
            depends_on: None,
        },
        Question {
            id: "deck_software".into(),
            header: Some("演示软件".into()),
            question: "准备操控哪款演示软件？引擎不代为检测本机软件，请按实际填写。".into(),
            options: vec![
                choice("WPS", "WPS 演示（随 WPS Office 安装）"),
                choice("Microsoft Office", "PowerPoint"),
            ],
            multi_select: false,
            allow_other: true,
            depends_on: Some(gate_operate.clone()),
        },
        Question {
            id: "deck_membership".into(),
            header: Some(format!("会员与素材库 · {}", probe.label())),
            question: format!(
                "该软件的账号是否能使用会员素材库/模板/字体？当前引擎探测状态：{}。\
                     请勿默认「可用」，不确定就选「无法确定」，开工后以本机实际为准。",
                probe.label()
            ),
            options: vec![
                choice("可用", "确认账号为会员且素材库/模板/字体可用"),
                choice("不可用", "无会员或素材库不可用"),
                choice("无法确定", "开工后由成员在执行现场确认，勿凭空假定"),
            ],
            multi_select: false,
            allow_other: true,
            depends_on: Some(gate_operate),
        },
        Question {
            depends_on: Some(gate_any_form.clone()),
            ..outline_confirmation_question()
        },
        Question {
            depends_on: Some(gate_any_form),
            ..image_source_question()
        },
    ]
}

/// 读取调用方请求的并行规模（0 = 未指定，按自动检测）。
///
/// 这里是数量上限的**唯一来源**：不再 `.min(16)`。用户选多少就执行多少，
/// 超出物理并发时由 `SubAgentConfig::max_concurrent` 闸门排队（并发控制 ≠ 数量截断）。
fn requested_members(params: &Value) -> usize {
    params
        .get("members")
        .and_then(Value::as_u64)
        .map(|n| n as usize)
        .unwrap_or(0)
}

/// 解析调用方选择的团队 id → 合并后的名册。
///
/// 支持 `teams` 数组（多选）与旧的 `team` 单值；自定义组合按 id 或 name 匹配。
/// 多选时角色会重叠，按角色去重（同一角色只保留首次出现）；**不限制人数**
/// （旧的 `.truncate(8)` 会静默丢掉用户勾选的专家）。
fn selected_rosters_checked(params: &Value) -> Result<Vec<(String, String)>, String> {
    let mut ids: Vec<String> = params
        .get("teams")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    if ids.is_empty() {
        if let Some(single) = params
            .get("team")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            ids.push(single.to_string());
        }
    }
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let custom = team_compositions_load()?;
    let mut out: Vec<(String, String)> = Vec::new();
    let mut unknown = Vec::new();
    for id in ids {
        if let Some(c) = custom.iter().find(|c| c.id == id || c.name == id) {
            for m in &c.members {
                out.push((m.role.clone(), m.brief.clone()));
            }
            continue;
        }
        if let Some(roster) = expert_roster(&id) {
            out.extend(roster);
            continue;
        }
        unknown.push(id);
    }
    if !unknown.is_empty() {
        return Err(format!(
            "团队 id 不存在：{}；拒绝静默降级为自动角色检测",
            unknown.join(", ")
        ));
    }
    let mut seen = std::collections::HashSet::new();
    out.retain(|(role, _)| seen.insert(role.clone()));
    // 不再 `truncate(8)`：多选几个专家团是用户的显式选择，执行侧不静默砍成员。
    // 合并语义（同角色只保留首次出现）保留，避免同名专家在多团里重复占席位。
    Ok(out)
}

#[cfg(test)]
fn selected_rosters(params: &Value) -> Vec<(String, String)> {
    selected_rosters_checked(params).unwrap_or_default()
}

/// `team.compositions.list`：已保存的专家团队组合。
pub fn team_compositions_list() -> Value {
    let compositions = match team_compositions_load() {
        Ok(compositions) => compositions,
        Err(error) => {
            return json!({
                "ok": false,
                "code": "TEAM_COMPOSITIONS_LOAD_FAILED",
                "error": error,
            })
        }
    };
    let items: Vec<Value> = compositions
        .into_iter()
        .map(|c| {
            json!({
                "id": c.id,
                "name": c.name,
                "goal": c.goal,
                "members": c.members.iter().map(|m| json!({ "role": m.role, "brief": m.brief })).collect::<Vec<_>>(),
            })
        })
        .collect();
    json!({ "ok": true, "items": items, "total": items.len() })
}

/// `team.compositions.save`：保存/覆盖团队组合（name 唯一，成员数组 [{role,brief}]）。
pub fn team_compositions_save(params: &Value) -> Value {
    let name = param_str(params, "name", "name", "").trim().to_string();
    if name.is_empty() {
        return json!({ "ok": false, "error": "team.compositions.save 需要 name" });
    }
    let goal = param_str(params, "goal", "goal", "").trim().to_string();
    let mut members = Vec::new();
    if let Some(arr) = params.get("members").and_then(Value::as_array) {
        for m in arr {
            let role = m
                .get("role")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            let brief = m
                .get("brief")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            if role.is_empty() {
                continue;
            }
            members.push(TeamCompositionMember { role, brief });
        }
    }
    let mut items = match team_compositions_load() {
        Ok(items) => items,
        Err(error) => {
            return json!({
                "ok": false,
                "code": "TEAM_COMPOSITIONS_LOAD_FAILED",
                "error": error,
            })
        }
    };
    items.retain(|c| c.name != name);
    let id = format!("team-{}", name.replace(" ", "-"));
    items.push(TeamComposition {
        id,
        name,
        goal,
        members,
    });
    if let Err(error) = team_compositions_save_all(&items) {
        return json!({
            "ok": false,
            "code": "TEAM_COMPOSITIONS_SAVE_FAILED",
            "error": error,
        });
    }
    team_compositions_list()
}

/// `team.compositions.remove`：删除团队组合。
pub fn team_compositions_remove(params: &Value) -> Value {
    let name = param_str(params, "name", "name", "").trim();
    if name.is_empty() {
        return json!({ "ok": false, "error": "team.compositions.remove 需要 name" });
    }
    let mut items = match team_compositions_load() {
        Ok(items) => items,
        Err(error) => {
            return json!({
                "ok": false,
                "code": "TEAM_COMPOSITIONS_LOAD_FAILED",
                "error": error,
            })
        }
    };
    items.retain(|c| c.name != name);
    if let Err(error) = team_compositions_save_all(&items) {
        return json!({
            "ok": false,
            "code": "TEAM_COMPOSITIONS_SAVE_FAILED",
            "error": error,
        });
    }
    team_compositions_list()
}

/// 失败归因分类：`run_failed` 帧与进度回写用它区分「成员级」与「编排级」失败，
/// 让前端能按成因分别提示（成员超时 / 完成门禁拦截 / 编排层错误），而非一律「整轮失败」。
const ATTR_MEMBER_TIMEOUT: &str = "member_timeout";
const ATTR_MEMBER_GATE_BLOCKED: &str = "member_gate_blocked";
const ATTR_ORCHESTRATION_ERROR: &str = "orchestration_error";

/// 单个成员的执行归因（从 `member_results` 的失败占位前缀判定）。
#[derive(Clone)]
struct MemberOutcome {
    id: String,
    /// "succeeded" | "failed"
    status: &'static str,
    reason: Option<String>,
}

/// 把 `subagent_summaries` 的每条结论归类为成功/失败，并给出失败原因。
///
/// 失败前缀与 `agent/team.rs`（`[子专家…]` / `[成员 spawn 失败…]` / `[依赖…]`）
/// 及 `orchestration` 执行器保持一致：成员真失败时结论不是「产物」而是失败占位串。
fn classify_member_summary(summary: &str) -> (&'static str, Option<String>) {
    let s = summary.trim_start();
    const FAIL_MARKERS: &[(&str, &str)] = &[
        ("[子专家执行失败]", "member_error"),
        ("[子专家执行超时]", "member_timeout"),
        ("[子专家未完成]", "member_incomplete"),
        ("[子专家无结果返回]", "member_no_result"),
        ("[成员 spawn 失败", "member_spawn_failed"),
        ("[依赖失败：", "member_dependency_failed"),
        ("[依赖环：", "member_dependency_cycle"),
    ];
    for (marker, kind) in FAIL_MARKERS {
        if let Some(rest) = s.strip_prefix(marker) {
            let reason = rest
                .trim()
                .trim_matches(|c| c == ']' || c == '：' || c == ':')
                .trim();
            let reason = if reason.is_empty() {
                (*kind).to_string()
            } else {
                reason.to_string()
            };
            return ("failed", Some(reason));
        }
    }
    ("succeeded", None)
}

/// 按成员聚合本轮结果：全部成员失败才判整轮失败；部分失败标 `partial`。
struct TeamMemberAggregate {
    details: Vec<MemberOutcome>,
    total: usize,
    succeeded: usize,
    failed: usize,
    all_failed: bool,
    partial: bool,
    ok: bool,
}

fn aggregate_team_members(out: &crate::orchestration::OrchestrationOutcome) -> TeamMemberAggregate {
    let details: Vec<MemberOutcome> = out
        .subagent_summaries
        .iter()
        .enumerate()
        .map(|(index, summary)| {
            let (status, reason) = classify_member_summary(summary);
            MemberOutcome {
                id: format!("member-{}", index + 1),
                status,
                reason,
            }
        })
        .collect();
    let total = details.len();
    let failed = details.iter().filter(|d| d.status == "failed").count();
    let succeeded = total - failed;
    let all_failed = total > 0 && succeeded == 0;
    let partial = total > 0 && failed > 0 && succeeded > 0;
    // 无成员时回落到全局完成门禁裁决（保持旧语义）；有成员时按成员聚合：
    // - 全部成员失败 → 整轮失败；
    // - 部分成功 → ok（前端显示「N 成功 / M 失败」，不因单个成员未达标整轮红）；
    // - 全部成员成功 → 仍尊重全局完成门禁（防幻觉/敷衍等整体裁决不放水）。
    let ok = if total == 0 {
        out.completion_verdict.allowed
    } else if all_failed {
        false
    } else if partial {
        true
    } else {
        out.completion_verdict.allowed
    };
    TeamMemberAggregate {
        details,
        total,
        succeeded,
        failed,
        all_failed,
        partial,
        ok,
    }
}

fn member_details_json(agg: &TeamMemberAggregate) -> Value {
    json!(agg
        .details
        .iter()
        .map(|d| json!({ "id": d.id, "status": d.status, "reason": d.reason }))
        .collect::<Vec<_>>())
}

/// 本轮失败归因（用于 `run_failed` 帧的 `failureKind` 字段）：
/// 全部成员失败 → `member_gate_blocked`；其余（编排层异常/超时）→ `orchestration_error`。
fn failure_kind(agg: Option<&TeamMemberAggregate>) -> &'static str {
    match agg {
        Some(a) if a.all_failed => ATTR_MEMBER_GATE_BLOCKED,
        _ => ATTR_ORCHESTRATION_ERROR,
    }
}

/// 团队 / 蜂群收尾写回项目进度文档（成员数 + 是否成功 + 失败归因）。
///
/// 未绑定项目时回落默认工作区（见 [`crate::gateway::chat::project_doc_roots`]）；
/// 失败仅记日志，绝不影响编排结果。
fn write_team_progress(session: &str, members: usize, ok: bool, failure_kind: Option<&str>) {
    // 单测不得写真实用户目录（与 chat 路径同一约定）。
    if cfg!(test) {
        return;
    }
    // 用 `project_doc_roots`（未绑定项目时回落默认工作区）：此前用仅返回绑定项目的
    // `session_project_roots`，桌面端默认（未绑定）时恒为空 → 规则静默失效。
    let roots = crate::gateway::chat::project_doc_roots(session);
    if roots.is_empty() {
        return;
    }
    let summary = match (ok, failure_kind) {
        (true, _) => format!("团队/蜂群收尾：{members} 名成员，成功"),
        (false, Some(kind)) => format!("团队/蜂群收尾：{members} 名成员，失败（{kind}）"),
        (false, None) => format!("团队/蜂群收尾：{members} 名成员，失败"),
    };
    if let Err(e) = crate::context::project_docs::append_progress(&roots, session, "main", &summary)
    {
        tracing::warn!(err = %e, session = %session, "团队进度写回失败（不影响回合结果）");
    }
}

/// `team.run`：专家团队一键启动（Team::run 真实并行 spawn：自动角色检测 → 成员并行 → lead 综合）。
/// 未配置 API Key 时成员真实启动但 LLM 调用失败——如实回报错误，不做假成功。
pub async fn team_run(params: &Value) -> Value {
    team_run_with(params, None).await
}

/// 带事件总线的同步团队执行：成员 / 工具 / 综合阶段都会回流到 `sessionKey` 对话。
///
/// 为什么同步路径也要总线：`orchestrate.run` 的 team / expert 形态走的是这条路径，
/// 若只透传 goal，前端泳道永远空白 —— 与蜂群同样的黑盒问题。
pub async fn team_run_with(params: &Value, bus: Option<Arc<EventBus>>) -> Value {
    let goal = param_str(params, "goal", "goal", "");
    if goal.trim().is_empty() {
        return json!({ "ok": false, "error": "team.run 需要 goal（目标描述）" });
    }
    let session_key = param_str(params, "sessionKey", "sessionKey", "");
    let members = requested_members(params);
    // 用户选定的团队名册（可多选合并）；只有未选择时才退回自动角色检测。
    let roster = match selected_rosters_checked(params) {
        Ok(roster) => roster,
        Err(error) => {
            return json!({
                "ok": false,
                "code": "TEAM_ROSTER_INVALID",
                "error": error,
            })
        }
    };
    // 卡片形态标签：expert 必须显示「专家团队」，不能因为走了同一条执行路径而降级成「团队」。
    let form_hint = param_str(params, "form", "form", "team");
    let cfg = match effective_model_config() {
        Ok(cfg) => cfg,
        Err(error) => {
            return json!({
                "ok": false,
                "code": "MODEL_CONFIG_LOAD_FAILED",
                "error": error,
            })
        }
    };
    let mut orch = crate::orchestration::Orchestrator::new(cfg);
    let session = if session_key.trim().is_empty() {
        format!("ws.{}", uuid::Uuid::new_v4())
    } else {
        session_key.trim().to_string()
    };
    let bus_for_watch = bus.clone();
    // 无前端总线时也必须注册取消句柄；否则 team.run 的离线/内部调用超时无法停成员。
    let orchestration_bus = bus.unwrap_or_else(|| Arc::new(EventBus::default()));
    orch.set_event_bus(orchestration_bus, session.clone());
    // 看门狗：成员任务 panic 时 `Team::run_p2p → wait_all` 会永远等下去
    // （完成信号发不出来），同步路径此前没有任何超时 —— 卡片与 HTTP 调用一起挂死。
    // 超时按目标体量 × 成员规模自适应（成员越多、分波越多，整轮预算越大；
    // 硬护栏仍是 2 小时，防止无界挂死），`MARGUERITE_TEAM_RUN_TIMEOUT_SECS` 可覆盖。
    let planned_members = roster.len().max(members);
    let run_timeout = crate::agent::budget_policy::team_run_timeout(goal, planned_members);
    // 用量/产物归属：RPC/tokio 任务不继承 `usage::SESSION`（task-local）。
    // lead 自身的模型调用与工具产物同样要归到本会话（成员由子代理 spawn 自行带）。
    let usage_session = session.clone();
    // run 树锚点：RPC 任务不继承调用方的 `RUN_ID`。没有现成 run 时给本轮团队
    // 建一条真实台账行（可查询、可收尾），成员行的 parent_run_id 因此不再落空
    // （桌面端复盘 2026-12-11：parent_run_id 全空、成员用量无法归集到父轮）。
    let inherited_run = crate::usage::current_run();
    let team_run_id = inherited_run.clone().unwrap_or_else(|| {
        format!(
            "team-{}-{}",
            uuid::Uuid::new_v4().simple(),
            chrono::Utc::now().timestamp_millis()
        )
    });
    let owned_team_run = inherited_run.is_none();
    if owned_team_run {
        if let Some(ledger) = crate::harness::ledger::global() {
            if let Err(error) = ledger.register_run(&crate::harness::ledger::RunRegistration {
                run_id: &team_run_id,
                session_id: &session,
                target: goal,
                run_kind: "chat_turn",
                parent_run_id: None,
                lease_owner: Some("turn"),
                state: "running",
                model: "",
                policy: "",
                contract_hash: None,
            }) {
                tracing::debug!(%error, "团队 run 登记写入台账失败（best-effort）");
            }
        }
    }
    // 思考档位同理：入口解析一次并记录来源（用户持久值 / 本轮显式值 / 默认回落）。
    let (effort, effort_source) = entry_effort(&session);
    tracing::info!(
        session = %session,
        effort = effort.as_key(),
        source = effort_source,
        "team.run 入口思考档位"
    );
    let outcome = crate::model::thinking::scoped_effort(
        Some(effort),
        crate::usage::SESSION.scope(
            usage_session,
            crate::usage::RUN_ID.scope(team_run_id.clone(), async {
                tokio::time::timeout(run_timeout, async {
                    if roster.is_empty() {
                        orch.dispatch_team_sized(goal, members).await
                    } else {
                        orch.dispatch_team_with_roster(goal, &roster, members, form_hint)
                            .await
                    }
                })
                .await
            }),
        ),
    )
    .await;
    if outcome.is_err() {
        let cancelled = crate::orchestration::cancel::cancel_session(&session);
        match tokio::time::timeout(
            std::time::Duration::from_secs(TEAM_DB_TIMEOUT_SECS),
            orch.wait_for_members(),
        )
        .await
        {
            Ok(_) => tracing::warn!(session = %session, cancelled, "团队超时：成员已取消并收口"),
            Err(_) => {
                tracing::warn!(session = %session, cancelled, "团队超时：成员取消等待超过 5 秒，按超时终态返回")
            }
        }
    }
    // 收尾写回项目进度（同步团队路径）：按成员聚合结果 + 失败归因。
    let aggregate = match &outcome {
        Ok(Ok(out)) => Some(aggregate_team_members(out)),
        _ => None,
    };
    let (team_ok, team_members) = match &aggregate {
        Some(agg) => (agg.ok, agg.total),
        None => (false, 0),
    };
    // 收尾本入口自建的 run 行：用量取 `usage_events` 里以该 run 归因的真实调用
    // （lead 综合与工具调用都在 RUN_ID 作用域内），查不到时如实 0/""。
    if owned_team_run {
        if let Some(ledger) = crate::harness::ledger::global() {
            let (pt, ot, model) = crate::usage::run_totals(&team_run_id)
                .map(|t| (t.prompt_tokens, t.completion_tokens, t.model))
                .unwrap_or((0, 0, String::new()));
            let code = if team_ok {
                None
            } else {
                Some("TEAM_RUN_FAILED")
            };
            if let Err(error) = ledger.record_run_finish(
                &team_run_id,
                if team_ok { "ok" } else { "failed" },
                pt,
                ot,
                &model,
                code,
            ) {
                tracing::debug!(%error, "团队 run 收尾写台账失败（best-effort）");
            }
        }
    }
    let team_failure_kind = failure_kind(aggregate.as_ref());
    write_team_progress(
        &session,
        team_members,
        team_ok,
        (!team_ok).then_some(team_failure_kind),
    );
    match outcome {
        Ok(Ok(out)) => {
            let agg = aggregate_team_members(&out);
            let allowed = out.completion_verdict.allowed;
            let gate_error = (!allowed).then(|| {
                if out.completion_verdict.warnings.is_empty() {
                    "完成门禁未通过".to_string()
                } else {
                    format!(
                        "完成门禁未通过：{}",
                        out.completion_verdict.warnings.join("；")
                    )
                }
            });
            // 有成员时以成员聚合为准（全部失败 / 部分失败 / 全成功）；
            // 无成员时回落到全局完成门禁（保持旧语义）。
            // 全部成员失败 → TEAM_ALL_MEMBERS_FAILED；其余未通过（全成功但全局门禁拦截 /
            // 无成员门禁拦截）→ COMPLETION_GATE_BLOCKED；通过 → None。
            let code = if agg.all_failed {
                Some("TEAM_ALL_MEMBERS_FAILED")
            } else if !agg.ok {
                Some("COMPLETION_GATE_BLOCKED")
            } else {
                None
            };
            let error_value = if agg.ok {
                Value::Null
            } else {
                Value::String(
                    gate_error
                        .clone()
                        .unwrap_or_else(|| "团队执行未全部成功".to_string()),
                )
            };
            json!({
                "ok": agg.ok,
                "code": code,
                "error": error_value,
                "partial": agg.partial,
                "verificationStatus": if allowed { "passed" } else { "blocked" },
                "completionAllowed": allowed,
                "gateWarnings": out.completion_verdict.warnings,
                "strategy": out.strategy.label(),
                "members": agg.total,
                "memberCount": agg.total,
                "successCount": agg.succeeded,
                "failedCount": agg.failed,
                "memberDetails": member_details_json(&agg),
                "requestedMembers": members,
                "rosterSize": roster.len(),
                "summaries": out.subagent_summaries,
                "lead_reply": out.lead_reply,
            })
        }
        Ok(Err(e)) => json!({
            "ok": false,
            "code": "TEAM_ORCHESTRATION_FAILED",
            "failureKind": ATTR_ORCHESTRATION_ERROR,
            "error": format!("团队编排失败: {e}"),
        }),
        Err(_) => {
            let msg = format!("团队编排超时（{}s）", run_timeout.as_secs());
            if let (Some(bus), Some(run_id)) = (bus_for_watch, orch.last_run_id()) {
                bus.publish(Envelope::new(
                    EventType::Progress,
                    json!({
                        "kind": "orchestration",
                        "phase": "run_failed",
                        "runId": run_id,
                        "failureKind": ATTR_MEMBER_TIMEOUT,
                        "error": msg.clone(),
                    }),
                    session,
                ));
            }
            json!({
                "ok": false,
                "code": "TEAM_TIMEOUT",
                "failureKind": ATTR_MEMBER_TIMEOUT,
                "error": msg,
                "timedOut": true,
            })
        }
    }
}

/// 编排入口的配置必须与对话页**同源**：`apply_effective_model` 把 `models.json`
/// 的 active 档案叠加进 config。
///
/// 为什么不能直接用 `Config::load()`：两者会不一致（真机 2026-10-23 实测）。
/// `config.yaml` 里写 `provider=deepseek`，而 active 档案是本地 `ollama-omnipilot17`；
/// 密钥分槽只给 `MARGUERITE_API_KEY_DEEPSEEK_PRIMARY`，且归属标记不允许把它发给
/// 别的 provider —— 于是 `config.model.api_key` 为空，团队/蜂群的每一次模型调用
/// 都以 401 失败（`AUTH_FAILED`），而对话页因为先做了同样的叠加所以正常。
fn effective_model_config() -> Result<Config, String> {
    Config::load()
        .map(|cfg| crate::model::selector::apply_effective_model(&cfg))
        .map_err(|error| format!("加载模型配置失败：{error}"))
}

/// `team.run.background`：蜂群后台化——注册 long_running 台账（心跳/检查点/完成态），
/// 立即返回 taskId；执行体在后台 tokio 任务中运行 dispatch_team，结果写入检查点。
///
/// 无事件总线时保持旧行为（只写台账），供内部调用方使用；
/// 对话入口请用 [`team_run_background_with`] 带上总线与会话键。
pub async fn team_run_background(params: &Value) -> Value {
    team_run_background_with(params, None).await
}

/// 带事件总线的后台蜂群：执行过程与最终结论都会回流到 `sessionKey` 对应的对话。
///
/// 关键点（黑盒根因）：
/// 1. `Orchestrator` 必须 `set_event_bus`，否则子代理进度无处发布；
/// 2. 终态必须 `record_turn_persisted`，否则回复只存在于台账，用户刷新对话就看不到；
/// 3. `sessionKey` 必须由调用方传入，缺省才回退到临时 `ws.*`。
pub async fn team_run_background_with(params: &Value, bus: Option<Arc<EventBus>>) -> Value {
    let goal = param_str(params, "goal", "goal", "");
    if goal.trim().is_empty() {
        return json!({ "ok": false, "error": "team.run.background 需要 goal" });
    }
    let goal = goal.trim().to_string();
    // 用户选定的并行规模（0/1 = 按自动角色检测决定）。输入框的「并行规模」必须是
    // 真旋钮：此前它只改一句提示文案，后端仍按检测结果决定成员数。
    let members = requested_members(params);
    // 团队名册必须随后台任务一起移动：蜂群/团队多选同样要按名册执行。
    let roster_for_task = match selected_rosters_checked(params) {
        Ok(roster) => roster,
        Err(error) => {
            return json!({
                "ok": false,
                "code": "TEAM_ROSTER_INVALID",
                "error": error,
            })
        }
    };
    let form_hint_for_task = param_str(params, "form", "form", "swarm").to_string();
    let session_key = param_str(params, "sessionKey", "sessionKey", "");
    let session = if session_key.trim().is_empty() {
        format!("ws.{}", uuid::Uuid::new_v4())
    } else {
        session_key.trim().to_string()
    };
    // 思考档位在 spawn 前解析（持久档位读取依赖线程局部配置目录），并记录来源。
    let (effort_for_task, effort_source) = entry_effort(&session);
    tracing::info!(
        session = %session,
        effort = effort_for_task.as_key(),
        source = effort_source,
        "team.run.background 入口思考档位"
    );
    // 整轮看门狗用 `budget_policy::team_run_timeout`：按成员数分波放大
    // （env 可覆盖、有硬护栏），不再统一写死 1 小时。
    let run_timeout =
        crate::agent::budget_policy::team_run_timeout(&goal, roster_for_task.len().max(members));
    let cfg = match effective_model_config() {
        Ok(cfg) => cfg,
        Err(error) => {
            return json!({
                "ok": false,
                "code": "MODEL_CONFIG_LOAD_FAILED",
                "error": error,
            })
        }
    };
    // 台账登记是同步 SQLite 写（行数多时是毫秒级磁盘 IO），放到 blocking 线程池：
    // RPC dispatch 只有 2 个 worker（网关 slow runtime），请求路径上任何同步磁盘 IO
    // 都会把在线请求一起拖住，用户侧表现为「发送后没有任何反应」。
    let goal_for_reg = goal.clone();
    let task_id = match tokio::task::spawn_blocking(move || {
        let mut reg = crate::automation::long_running::global()
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        reg.register(
            &format!("[蜂群] {goal_for_reg}"),
            SWARM_HEARTBEAT_INTERVAL_S,
        )
    })
    .await
    {
        Ok(id) => id,
        Err(e) => {
            return json!({ "ok": false, "error": format!("长任务台账登记失败: {e}") });
        }
    };
    let goal2 = goal.clone();
    let tid = task_id.clone();
    // 心跳循环：任务存续期每 15s 打点（complete/fail 后 heartbeat 返回 Err → 自动退出）
    tokio::spawn(async move {
        let mut tick =
            tokio::time::interval(std::time::Duration::from_secs(SWARM_HEARTBEAT_TICK_S));
        loop {
            tick.tick().await;
            let mut reg = crate::automation::long_running::global()
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if reg.heartbeat(&tid).is_err() {
                break;
            }
        }
    });
    let tid2 = task_id.clone();
    let session_for_task = session.clone();
    let bus_for_task = bus.clone();
    // 用量/产物归属：spawn 出来的任务不继承 `usage::SESSION`（task-local）。
    // 蜂群 lead 自己的模型调用与工具产物同样要归到本会话（成员由子代理 spawn 自行带）。
    let usage_session = session_for_task.clone();
    // 名册随后台任务 move 走；响应体还需要它的规模，先取一份长度。
    let roster_size_for_reply = roster_for_task.len();
    let handle = tokio::spawn(async move {
        // 配置已在登记台账前加载；损坏配置不会先回一个“已启动”再在后台失败。
        let mut orch = crate::orchestration::Orchestrator::new(cfg);
        // run 树锚点（同同步路径）：spawn 后拿不到调用方 RUN_ID；无现成 run 时
        // 本任务自建一行并收尾，成员行的 parent_run_id 才能指向真实父轮。
        // 登记是同步 SQLite 写，放在本任务内做，不占用 RPC dispatch worker。
        let inherited_run = crate::usage::current_run();
        let owned_team_run = inherited_run.is_none();
        let team_run_id = inherited_run.clone().unwrap_or_else(|| {
            format!(
                "team-bg-{}-{}",
                uuid::Uuid::new_v4().simple(),
                chrono::Utc::now().timestamp_millis()
            )
        });
        if owned_team_run {
            if let Some(ledger) = crate::harness::ledger::global() {
                if let Err(error) = ledger.register_run(&crate::harness::ledger::RunRegistration {
                    run_id: &team_run_id,
                    session_id: &session_for_task,
                    target: &goal2,
                    run_kind: "chat_turn",
                    parent_run_id: None,
                    lease_owner: Some("daemon"),
                    state: "running",
                    model: "",
                    policy: "",
                    contract_hash: None,
                }) {
                    tracing::debug!(%error, "后台团队 run 登记写入台账失败（best-effort）");
                }
            }
        }
        // 关键：把总线与会话键交给编排器；无前端总线也用本地总线注册取消信号。
        let orchestration_bus = bus_for_task
            .clone()
            .unwrap_or_else(|| Arc::new(crate::events::EventBus::default()));
        orch.set_event_bus(orchestration_bus, session_for_task.clone());
        // 整轮预算已在登记台账时算好（按成员数分波放大），这里直接复用。
        let result = crate::model::thinking::scoped_effort(
            Some(effort_for_task),
            crate::usage::SESSION.scope(
                usage_session,
                crate::usage::RUN_ID.scope(team_run_id.clone(), async {
                    tokio::time::timeout(run_timeout, async {
                        if roster_for_task.is_empty() {
                            orch.dispatch_team_sized(&goal2, members).await
                        } else {
                            orch.dispatch_team_with_roster(
                                &goal2,
                                &roster_for_task,
                                members,
                                &form_hint_for_task,
                            )
                            .await
                        }
                    })
                    .await
                }),
            ),
        )
        .await;
        if result.is_err() {
            let cancelled = crate::orchestration::cancel::cancel_session(&session_for_task);
            match tokio::time::timeout(
                std::time::Duration::from_secs(TEAM_DB_TIMEOUT_SECS),
                orch.wait_for_members(),
            )
            .await
            {
                Ok(_) => {
                    tracing::warn!(session = %session_for_task, cancelled, "后台蜂群超时：成员已取消并收口")
                }
                Err(_) => {
                    tracing::warn!(session = %session_for_task, cancelled, "后台蜂群超时：成员取消等待超过 5 秒，按超时终态返回")
                }
            }
        }

        // 收尾写回项目进度（后台蜂群路径）：按成员聚合结果 + 失败归因。
        let aggregate = match &result {
            Ok(Ok(out)) => Some(aggregate_team_members(out)),
            _ => None,
        };
        let (team_ok, team_members) = match &aggregate {
            Some(agg) => (agg.ok, agg.total),
            None => (false, 0),
        };
        // 收尾本入口自建的 run 行（真实用量来自 usage_events；查不到就 0/""）。
        if owned_team_run {
            if let Some(ledger) = crate::harness::ledger::global() {
                let (pt, ot, model) = crate::usage::run_totals(&team_run_id)
                    .map(|t| (t.prompt_tokens, t.completion_tokens, t.model))
                    .unwrap_or((0, 0, String::new()));
                let code = if team_ok {
                    None
                } else {
                    Some("TEAM_RUN_FAILED")
                };
                if let Err(error) = ledger.record_run_finish(
                    &team_run_id,
                    if team_ok { "ok" } else { "failed" },
                    pt,
                    ot,
                    &model,
                    code,
                ) {
                    tracing::debug!(%error, "后台团队 run 收尾写台账失败（best-effort）");
                }
            }
        }
        let team_failure_kind = failure_kind(aggregate.as_ref());
        write_team_progress(
            &session_for_task,
            team_members,
            team_ok,
            (!team_ok).then_some(team_failure_kind),
        );

        // 先把最终答复写回对话（`record_turn_persisted` 同时落 context 台账与 sessions.db），
        // 再更新长任务台账：这样用户刷新页面也能在历史里看到蜂群结论，而不是只有一个 taskId。
        let checkpoint = match &result {
            Ok(Ok(out)) => {
                crate::gateway::chat::record_turn_persisted(
                    &session_for_task,
                    "assistant",
                    &out.lead_reply,
                );
                crate::gateway::chat::persist_session(&session_for_task);
                let agg = aggregate_team_members(out);
                let allowed = out.completion_verdict.allowed;
                // 全部成员失败 → TEAM_ALL_MEMBERS_FAILED；其余未通过（全成功但全局门禁拦截 /
                // 无成员门禁拦截）→ COMPLETION_GATE_BLOCKED；通过 → None。
                let code = if agg.all_failed {
                    Some("TEAM_ALL_MEMBERS_FAILED")
                } else if !agg.ok {
                    Some("COMPLETION_GATE_BLOCKED")
                } else {
                    None
                };
                json!({
                    "ok": agg.ok,
                    "code": code,
                    "partial": agg.partial,
                    "verificationStatus": if allowed { "passed" } else { "blocked" },
                    "completionAllowed": allowed,
                    "gateWarnings": out.completion_verdict.warnings,
                    "lead_reply": out.lead_reply,
                    "summaries": out.subagent_summaries,
                    "strategy": out.strategy.label(),
                    "members": agg.total,
                    "memberCount": agg.total,
                    "successCount": agg.succeeded,
                    "failedCount": agg.failed,
                    "memberDetails": member_details_json(&agg),
                    "requestedMembers": members,
                    "rosterSize": roster_for_task.len(),
                })
            }
            Ok(Err(e)) => json!({
                "ok": false,
                "code": "TEAM_ORCHESTRATION_FAILED",
                "failureKind": ATTR_ORCHESTRATION_ERROR,
                "error": e.to_string(),
            }),
            Err(_) => json!({
                "ok": false,
                "code": "TEAM_TIMEOUT",
                "failureKind": ATTR_MEMBER_TIMEOUT,
                "error": format!("后台蜂群执行超时（{}s）", run_timeout.as_secs()),
            }),
        };
        // 兜底终态帧复用编排 reporter 的真实 runId；未真正进入编排时退回 taskId（保持旧行为）。
        let run_id_for_fallback = orch.last_run_id().unwrap_or_else(|| tid2.clone());
        // 超时/调度失败时补一条终态事件：dispatch_team 内部只会覆盖「综合阶段」失败，
        // 外层超时没有机会发布，用户会看到泳道永远停在运行中。
        //
        // runId 必须复用编排 reporter 的真实 id（`orch-*`）。此前这里误用 long_running
        // 的 taskId —— 前端 `findRun(runId)` 永远匹配不上，**失败场景的卡片必然永久
        // 停在「运行中」**（真机 2026-10-24 复现）。taskId 作为附加字段保留，便于对账。
        // 用户主动取消时，`dispatch_team_sized` 已经发过 `run_failed("已取消")`；
        // 再补一条「蜂群执行失败」只会把用户看得懂的原因覆盖掉。
        // 只有「全部成员失败」才补终态失败帧；部分失败是 ok:true（泳道应显示部分完成），
        // 不再因单个成员未达标把整轮标红。
        let all_failed = matches!(&aggregate, Some(agg) if agg.all_failed);
        // 终态帧的失败归因：全部成员失败 → 门禁拦截；超时 → 成员超时；其余 → 编排层错误。
        let frame_failure_kind = match &result {
            Ok(Ok(_)) => ATTR_MEMBER_GATE_BLOCKED,
            Ok(Err(_)) => ATTR_ORCHESTRATION_ERROR,
            Err(_) => ATTR_MEMBER_TIMEOUT,
        };
        if (!matches!(&result, Ok(Ok(_))) || all_failed) && !orch.is_cancelled() {
            if let Some(bus) = bus_for_task {
                bus.publish(crate::events::Envelope::new(
                    crate::events::EventType::Progress,
                    json!({
                        "kind": "orchestration",
                        "phase": "run_failed",
                        "runId": run_id_for_fallback,
                        "taskId": tid2,
                        "failureKind": frame_failure_kind,
                        "error": checkpoint.get("error").cloned().unwrap_or(json!("蜂群执行失败")),
                    }),
                    session_for_task.clone(),
                ));
            }
        }
        let mut reg = crate::automation::long_running::global()
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Err(error) = reg.save_checkpoint(
            &tid2,
            crate::automation::long_running::Stage::Execute,
            checkpoint,
        ) {
            tracing::warn!(task_id = %tid2, %error, "蜂群检查点写入失败");
        }
        // 部分失败（partial）仍算完成，只有全部成员失败 / 超时 / 编排错误才标 fail。
        let round_succeeded = matches!(&aggregate, Some(agg) if agg.ok);
        let terminal = if round_succeeded {
            reg.complete(&tid2)
        } else {
            reg.fail(&tid2)
        };
        if let Err(error) = terminal {
            tracing::warn!(task_id = %tid2, %error, "蜂群终态写入失败");
        }
        if let Err(error) = reg.persist() {
            tracing::warn!(task_id = %tid2, %error, "蜂群台账持久化失败");
        }
    });
    // 监工：后台任务 panic / 被 abort 时，闭包里的兜底终态帧与台账 fail **都不会执行**
    // （语句没机会跑到），前端泳道就永久停在「运行中」，连心跳都会打到超时才停。
    // 这里单独盯 JoinHandle，异常退出时补一条 run_failed 并收口台账。
    let bus_for_watch = bus.clone();
    let session_for_watch = session.clone();
    let tid_for_watch = task_id.clone();
    tokio::spawn(async move {
        let Err(join_err) = handle.await else {
            return;
        };
        // 任务已 panic，`Orchestrator` 随闭包一起销毁，只能从总线历史里找回本轮 runId。
        let run_id = bus_for_watch
            .as_ref()
            .and_then(|b| latest_orchestration_run_id(b, &session_for_watch))
            .unwrap_or_else(|| tid_for_watch.clone());
        if let Some(bus) = bus_for_watch {
            bus.publish(Envelope::new(
                EventType::Progress,
                json!({
                    "kind": "orchestration",
                    "phase": "run_failed",
                    "runId": run_id,
                    "taskId": tid_for_watch,
                    "failureKind": ATTR_ORCHESTRATION_ERROR,
                    "error": format!("后台任务异常终止: {join_err}"),
                }),
                session_for_watch,
            ));
        }
        let mut reg = crate::automation::long_running::global()
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Err(error) = reg.fail(&tid_for_watch) {
            tracing::warn!(task_id = %tid_for_watch, %error, "异常蜂群终态写入失败");
        }
        if let Err(error) = reg.persist() {
            tracing::warn!(task_id = %tid_for_watch, %error, "异常蜂群台账持久化失败");
        }
    });
    json!({
        "ok": true,
        "taskId": task_id,
        "sessionKey": session,
        "requestedMembers": members,
        "rosterSize": roster_size_for_reply,
        // 后台任务还在跑，真实成员数由编排终态帧 / 检查点回报；这里只回显请求规模。
        "memberCount": Value::Null,
        "message": "蜂群已后台启动（long_running 台账可见心跳/检查点/完成态）"
    })
}

/// 从总线历史里取该会话**最后一条**编排帧的 runId。
///
/// 只给后台任务的监工用：任务 panic 后 `Orchestrator` 已随闭包销毁，
/// 拿不到 `last_run_id()`；而 `run_started` 早已发布在总线里，可据此找回
/// 前端认领用的 id（否则兜底 `run_failed` 只能用 taskId，卡片永远对不上）。
fn latest_orchestration_run_id(bus: &EventBus, session: &str) -> Option<String> {
    // 与 `orchestration.status` 同口径：整段缓冲 + 墙钟过滤，不用 `Instant` 减法
    // （Windows 上开机不足窗口时长时会下溢成空集）。
    let cutoff = chrono::Utc::now() - chrono::Duration::hours(ACTIVE_WINDOW_HOURS);
    bus.history_all()
        .into_iter()
        .filter(|env| {
            env.ts >= cutoff && env.r#type == EventType::Progress && env.session == session
        })
        .filter_map(|env| {
            let obj = env.payload.as_object()?;
            if obj.get("kind")?.as_str()? != "orchestration" {
                return None;
            }
            obj.get("runId")?.as_str().map(str::to_string)
        })
        .next_back()
}

/// `teams.contracts.list`：交付团队契约（机器可读定义原样返回）。
///
/// 契约不是说明文档的副本：它同时被 `selected_rosters_checked` 消费来生成
/// 成员名册与任务简报（见 [`expert_roster`]），这里只是把同一份结构暴露给
/// 前端与外部审计，避免「文档一套、执行一套」。
pub fn team_contracts_list(_params: &Value) -> Value {
    crate::agent::team_contract::contracts_json()
}

/// `experts.list`：列出行业领军人经验蒸馏的专家档案库。
pub fn experts_list(_params: &Value) -> Value {
    let experts: Vec<Value> = crate::agent::expertise::experts_list()
        .into_iter()
        .map(|e| {
            json!({
                "id": e.id,
                "label": e.label,
                "lineage": e.lineage,
                "mindset": e.mindset,
                "expertise": e.expertise,
                "skills": e.skills,
                "playbook": e.playbook,
            })
        })
        .collect();
    json!({ "experts": experts })
}

/// `agent.profile.analyze`：从对话历史确定性抽取用户画像。
pub fn agent_profile_analyze(params: &Value) -> Value {
    let Some(messages) = params.get("messages").and_then(Value::as_array) else {
        return json!({ "error": "missing 'messages'", "code": "invalid_params" });
    };
    let history: Vec<crate::domain::Message> = messages
        .iter()
        .filter_map(|m| {
            let role = match m.get("role").and_then(Value::as_str).unwrap_or("") {
                "user" => crate::domain::Role::User,
                "assistant" => crate::domain::Role::Assistant,
                "system" => crate::domain::Role::System,
                _ => return None,
            };
            let content = m.get("content").and_then(Value::as_str).unwrap_or("");
            Some(crate::domain::Message {
                role,
                content: content.to_string(),
                meta: None,
            })
        })
        .collect();
    let persona = crate::agent::profile::auto_profile(&history);
    json!({
        "role": persona.role,
        "tone": persona.tone,
        "expertise": persona.expertise,
    })
}

/// `agent.profile.auto`：自动从记忆与会话历史中抽取用户画像，无需手动粘贴。
pub fn agent_profile_auto() -> Value {
    let mut all_entries = Vec::new();
    // 从上下文台账取最近会话的条目
    for cs in crate::context::session::context_sessions()
        .into_iter()
        .take(20)
    {
        let entries = crate::context::session::context_entries(&cs.session);
        all_entries.extend(entries.into_iter().take(20));
    }
    if all_entries.is_empty() {
        return json!({
            "role": "通用用户",
            "tone": "自然",
            "expertise": "暂无足够数据生成画像，多对话后自动更新",
            "auto": true,
            "source_count": 0,
        });
    }
    let history: Vec<crate::domain::Message> = all_entries
        .iter()
        .map(|e| {
            let role = match e.role.as_str() {
                "user" => crate::domain::Role::User,
                "assistant" => crate::domain::Role::Assistant,
                _ => crate::domain::Role::User,
            };
            crate::domain::Message {
                role,
                content: e.text.clone(),
                meta: None,
            }
        })
        .collect();
    let persona = crate::agent::profile::auto_profile(&history);
    json!({
        "role": persona.role,
        "tone": persona.tone,
        "expertise": persona.expertise,
        "auto": true,
        "source_count": all_entries.len(),
    })
}

#[cfg(test)]
mod terminal_tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Mutex;
    use tokio::io::AsyncWriteExt;
    use tokio::task::JoinHandle;

    const MOCK_BIND_ADDR: &str = "127.0.0.1:0";
    const MOCK_BASE_URL_TEMPLATE: &str = "http://{addr}";

    async fn mock_response(body: &str) -> (String, JoinHandle<()>) {
        let listener = tokio::net::TcpListener::bind(MOCK_BIND_ADDR)
            .await
            .expect("bind mock provider");
        let addr = listener.local_addr().expect("mock provider addr");
        let body = body.to_string();
        let task = tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    break;
                };
                let _ = crate::tests::mock_http::read_request_full(&mut socket).await;
                let header = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = socket.write_all(header.as_bytes()).await;
                let _ = socket.write_all(body.as_bytes()).await;
                let _ = socket.flush().await;
            }
        });
        (
            MOCK_BASE_URL_TEMPLATE.replace("{addr}", &addr.to_string()),
            task,
        )
    }

    struct ActiveConnection(Arc<AtomicUsize>);

    impl Drop for ActiveConnection {
        fn drop(&mut self) {
            self.0.fetch_sub(1, Ordering::SeqCst);
        }
    }

    async fn hanging_provider() -> (
        String,
        Arc<AtomicUsize>,
        Arc<Mutex<Vec<JoinHandle<()>>>>,
        JoinHandle<()>,
    ) {
        let listener = tokio::net::TcpListener::bind(MOCK_BIND_ADDR)
            .await
            .expect("bind hanging provider");
        let addr = listener.local_addr().expect("hanging provider addr");
        let active = Arc::new(AtomicUsize::new(0));
        let connections = Arc::new(Mutex::new(Vec::new()));
        let active_server = active.clone();
        let connections_server = connections.clone();
        let server = tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    break;
                };
                active_server.fetch_add(1, Ordering::SeqCst);
                let guard = ActiveConnection(active_server.clone());
                let connection = tokio::spawn(async move {
                    let _guard = guard;
                    let _ = crate::tests::mock_http::read_request_full(&mut socket).await;
                    // 读满请求后**不返回响应**，但要能察觉对端断开：客户端超时后必须
                    // 关闭这条执行连接，否则「超时是否真的关掉了挂起的请求」永远测
                    // 不出来（旧实现 `pending()` 永不结束，计数恒为 1，断言必然失败）。
                    use tokio::io::AsyncReadExt;
                    let mut buf = [0u8; 256];
                    loop {
                        match socket.read(&mut buf).await {
                            Ok(0) | Err(_) => break, // 对端 FIN / 连接重置
                            Ok(_) => continue,       // keep-alive 上的噪声字节，忽略
                        }
                    }
                });
                connections_server.lock().unwrap().push(connection);
            }
        });
        (
            MOCK_BASE_URL_TEMPLATE.replace("{addr}", &addr.to_string()),
            active,
            connections,
            server,
        )
    }

    fn configure_provider(dir: &std::path::Path, base_url: &str) {
        let mut config = Config::default();
        config.model.provider = "custom".to_string();
        config.model.model_name = "terminal-test-model".to_string();
        config.model.api_key = "terminal-test-key".to_string();
        config.model.base_url = base_url.to_string();
        config.model.timeout_secs = 120;
        Config::set_config_dir_override(dir.to_path_buf());
        config.save().expect("save isolated model config");
    }

    #[tokio::test]
    async fn team_run_timeout_cancels_registered_members_and_closes_execution() {
        let _serial = crate::tests::test_serialization::lock().await;
        let (url, active, connections, server) = hanging_provider().await;
        let dir = crate::tests::test_serialization::unique_temp_path("team-timeout-cancel");
        std::fs::create_dir_all(&dir).unwrap();
        let previous = crate::persistence::OVERRIDE_CONFIG_DIR.with(|c| c.borrow().clone());
        configure_provider(&dir, &url);
        let _timeout = crate::tests::test_serialization::EnvVarGuard::set(
            "MARGUERITE_TEAM_RUN_TIMEOUT_SECS",
            "30",
        );
        // `team_run_with` 在 spawn_blocking 里 `long_running::global().register(...)` 落库；
        // blocking 线程不继承线程本地的 OVERRIDE_CONFIG_DIR，只认进程环境变量 —— 不设这条
        // 就会把「[蜂群] 实现登录功能」等夹具任务写进真实 `~/.marguerite/long_running.db`。
        let _lrt_db = crate::tests::test_serialization::EnvVarGuard::set(
            "MARGUERITE_LONG_RUNNING_DB",
            dir.join("long_running.db").as_os_str(),
        );
        let session = format!("terminal-timeout-{}", uuid::Uuid::new_v4());
        let registered = crate::orchestration::cancel::register(&session, "external-observer");

        let result = team_run_with(
            &json!({"goal": "实现登录功能", "sessionKey": session, "members": 1}),
            None,
        )
        .await;
        let cancelled = registered.signal().is_cancelled();
        // 判据换成「超时之后不再冒出**新**连接」，而不是「此时 socket 数必须为 0」。
        //
        // 后者测的是 hyper 的连接池回收时序，不是我们的行为：成员命中取消、请求
        // future 已被丢弃（2026-11-08 用临时探针实测确认），socket 仍可能留在池里
        // 等空闲回收 → 断言恒为 1，长期假红。真正该守住的是「取消之后不许再发起
        // 新请求」（新连接 = 取消没生效、还在重试或续跑）。
        let accepted_before = connections.lock().unwrap().len();
        tokio::time::sleep(std::time::Duration::from_millis(600)).await;
        let accepted_after = connections.lock().unwrap().len();
        let active_after_return = active.load(Ordering::SeqCst);

        server.abort();
        for connection in connections.lock().unwrap().drain(..) {
            connection.abort();
        }
        crate::persistence::OVERRIDE_CONFIG_DIR.with(|c| *c.borrow_mut() = previous);
        std::fs::remove_dir_all(&dir).unwrap();

        assert_eq!(result["timedOut"], true, "前置：必须走到外层超时：{result}");
        assert!(cancelled, "外层超时必须取消会话内成员执行体：{result}");
        assert_eq!(
            accepted_after, accepted_before,
            "超时后仍发起新请求 ⇒ 取消未生效（残留 {active_after_return} 条连接）：{result}"
        );
    }

    #[tokio::test]
    async fn blocked_completion_verdict_is_not_returned_as_ok() {
        let _serial = crate::tests::test_serialization::lock().await;
        let body = r#"{"choices":[{"message":{"content":"已修复问题，请查看。"},"finish_reason":"stop"}],"usage":{"prompt_tokens":1,"completion_tokens":1,"total_tokens":2}}"#;
        let (url, server) = mock_response(body).await;
        let dir = crate::tests::test_serialization::unique_temp_path("team-gate-truth");
        std::fs::create_dir_all(&dir).unwrap();
        let previous = crate::persistence::OVERRIDE_CONFIG_DIR.with(|c| c.borrow().clone());
        configure_provider(&dir, &url);
        // 同上：team_run_with 的台账登记走 spawn_blocking，必须用进程环境变量隔离库路径。
        let _lrt_db = crate::tests::test_serialization::EnvVarGuard::set(
            "MARGUERITE_LONG_RUNNING_DB",
            dir.join("long_running.db").as_os_str(),
        );
        let session = format!("terminal-gate-{}", uuid::Uuid::new_v4());

        let result = team_run_with(
            &json!({"goal": "修复登录 bug", "sessionKey": session, "members": 1}),
            None,
        )
        .await;

        server.abort();
        crate::persistence::OVERRIDE_CONFIG_DIR.with(|c| *c.borrow_mut() = previous);
        std::fs::remove_dir_all(&dir).unwrap();

        assert_eq!(
            result["ok"], false,
            "CompletionGate 拦截时不得返回 ok:true：{result}"
        );
        assert_eq!(result["code"], "COMPLETION_GATE_BLOCKED", "{result}");
    }
}

#[cfg(test)]
mod roster_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn merges_multiple_expert_rosters_and_dedupes_roles() {
        let roster = selected_rosters(&json!({
            "teams": ["fullstack_craft", "legal_guard"],
        }));
        let roles: Vec<&str> = roster.iter().map(|(role, _)| role.as_str()).collect();
        // fullstack 4 人 + legal 3 人，其中「安全」重复 → 6 人。
        assert_eq!(roles.len(), 6, "实际名册：{roles:?}");
        assert_eq!(roles[0], "架构设计");
        assert!(roles.contains(&"调研"));
        assert!(!roles.contains(&"生产环境"));
        assert_eq!(
            roles.iter().filter(|role| **role == "安全").count(),
            1,
            "同一角色只能出现一次：{roles:?}"
        );
    }

    #[test]
    fn accepts_legacy_single_team_and_ignores_unknown_ids() {
        let roster = selected_rosters(&json!({ "team": "deck_craft" }));
        assert_eq!(roster.len(), 3);
        assert_eq!(roster[0].0, "文档");

        let empty = selected_rosters(&json!({ "teams": ["no-such-team"] }));
        assert!(empty.is_empty());
    }

    #[test]
    fn production_roster_resolution_rejects_unknown_ids() {
        let unknown = format!("no-such-team-{}", uuid::Uuid::new_v4());
        let error = selected_rosters_checked(&json!({ "teams": [unknown] }))
            .expect_err("执行路径不得静默忽略未知名册");
        assert!(error.contains("拒绝静默降级"));
    }

    #[test]
    fn invalid_model_config_is_an_error_instead_of_a_default_config() {
        let _serial = crate::tests::test_serialization::lock_blocking();
        let dir = crate::tests::test_serialization::unique_temp_path("team-invalid-config");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("config.yaml"), "model: [not-a-mapping").unwrap();
        let previous = crate::persistence::OVERRIDE_CONFIG_DIR.with(|c| c.borrow().clone());
        Config::set_config_dir_override(dir.clone());
        let result = effective_model_config();
        crate::persistence::OVERRIDE_CONFIG_DIR.with(|c| *c.borrow_mut() = previous);
        std::fs::remove_dir_all(&dir).unwrap();

        let error = result.expect_err("损坏配置必须显式失败，不得回落默认配置");
        assert!(error.contains("加载模型配置失败"), "{error}");
    }

    #[test]
    fn composition_save_failure_is_not_returned_as_a_saved_list() {
        let _serial = crate::tests::test_serialization::lock_blocking();
        let dir = crate::tests::test_serialization::unique_temp_path("team-composition-save");
        std::fs::create_dir_all(&dir).unwrap();
        let data_dir =
            crate::tests::test_serialization::EnvVarGuard::set("MARGUERITE_DATA_DIR", &dir);
        // 旧文件必须能正常读取；让原子写的临时路径成为目录，才能精确打到保存失败，
        // 而不是在 load 阶段就提前返回 LOAD_FAILED。
        std::fs::write(dir.join("team_compositions.json"), "[]").unwrap();
        std::fs::create_dir_all(dir.join("team_compositions.json.tmp")).unwrap();
        let result = team_compositions_save(&json!({
            "name": "honest-team",
            "goal": "verify persistence",
            "members": [{"role": "架构设计", "brief": "test"}]
        }));
        drop(data_dir);
        std::fs::remove_dir_all(&dir).unwrap();

        assert_eq!(result["ok"], false, "保存失败不得返回正常列表：{result}");
        assert_eq!(result["code"], "TEAM_COMPOSITIONS_SAVE_FAILED");
        assert!(result.get("items").is_none());
    }

    #[test]
    fn delivery_squad_contract_is_the_executable_roster() {
        // 对话页 `teams: ["delivery_squad"]` 走的就是这条解析路径：
        // 名册必须来自契约，且 brief 必须带边界/产出/门禁/升级四段。
        let roster = selected_rosters(&json!({ "teams": ["delivery_squad"] }));
        let roles: Vec<&str> = roster.iter().map(|(role, _)| role.as_str()).collect();
        assert_eq!(
            roles,
            vec![
                "需求分析",
                "架构设计",
                "前端架构",
                "后端架构",
                "数据集成",
                "测试",
                "交付上线",
                "合规审查"
            ],
            "交付团队名册必须与契约席位一一对应"
        );
        for (role, brief) in &roster {
            assert!(brief.contains("【必须产出】"), "{role} 缺产出声明");
            assert!(brief.contains("【验收门禁 · 判定人："), "{role} 缺门禁");
            assert!(brief.contains("【失败与升级】"), "{role} 缺升级路径");
        }
        // 目录里也要认识它（否则 line catalog / 可解析性校验会判「团队不存在」）。
        assert!(builtin_rosters()
            .iter()
            .any(|(id, _)| *id == "delivery_squad"));
        assert!(builtin_role_labels().iter().any(|r| r == "交付上线"));
    }

    #[test]
    fn delivery_squad_contract_rpc_exposes_the_same_definition() {
        let listed = team_contracts_list(&json!({}));
        assert_eq!(listed["ok"], true);
        let items = listed["items"].as_array().expect("items 必须是数组");
        let squad = items
            .iter()
            .find(|c| c["id"] == "delivery_squad")
            .expect("RPC 必须返回 delivery_squad");
        assert_eq!(
            squad["seats"].as_array().map(Vec::len),
            Some(8),
            "席位数量必须与执行名册一致"
        );
        // 契约的 gate 判定人必须写清是哪个真实执行体，不能只写「审核通过」。
        assert!(squad["gate"]["judge"]
            .as_str()
            .unwrap_or_default()
            .contains("CompletionGate"));
    }
}

/// deck_craft 开工问卷的形状与分支流（纯 Rust，离线可测；不触网不抓屏）。
#[cfg(test)]
mod kickoff_questionnaire_tests {
    use super::*;
    use crate::mode::ask::{Answer, QuestionQueue};

    fn ids(qs: &[crate::mode::ask::Question]) -> Vec<String> {
        qs.iter().map(|q| q.id.clone()).collect()
    }

    #[test]
    fn deck_craft_questionnaire_has_the_product_shape() {
        let (intro, qs) = kickoff_questionnaire_for("deck_craft").expect("deck_craft 应有开工问卷");
        assert!(
            intro.contains("未探测"),
            "导语必须如实声明会员探测未接线: {intro}"
        );
        assert_eq!(
            ids(&qs),
            vec![
                "deck_form",
                "deck_software",
                "deck_membership",
                "deck_outline",
                "deck_image_source"
            ]
        );
        let form = &qs[0];
        assert!(form.allow_other, "C 分支（其他自填）靠 allow_other 表达");
        assert_eq!(form.depends_on, None, "gate 本身必须无条件就绪");
        // 分支表达：软件与会员追问仅在「操控电脑」后出现
        use crate::mode::ask::QuestionDependency;
        assert_eq!(
            qs[1].depends_on,
            Some(QuestionDependency {
                question: "deck_form".into(),
                answer: Some("操控电脑".into())
            })
        );
        assert_eq!(
            qs[2].depends_on.as_ref().map(|d| d.question.as_str()),
            Some("deck_form")
        );
        // 大纲与图片来源：两条分支都要确认（gate 已答即就绪，不限选项）
        assert_eq!(
            qs[3].depends_on,
            Some(QuestionDependency {
                question: "deck_form".into(),
                answer: None
            })
        );
        assert_eq!(
            qs[4].depends_on,
            Some(QuestionDependency {
                question: "deck_form".into(),
                answer: None
            })
        );
        // 图片来源 = 三选项 + 其他自填（第四路），与产品口径一致
        let labels: Vec<&str> = qs[4].options.iter().map(|o| o.label.as_str()).collect();
        assert_eq!(labels, vec!["网络获取图片", "自动生成图片", "指定目录图片"]);
        assert!(qs[4].allow_other, "图片来源必须保留「其他-自填」入口");
        // 会员题面：探测态如实写进标题/题面，绝无「WPS 有会员」式假定
        assert!(qs[2].header.as_deref().unwrap_or("").contains("未探测"));
        assert!(qs[2].question.contains("未探测"));
        assert!(
            kickoff_questionnaire_for("fullstack_craft").is_none(),
            "目前只有 deck_craft 首例；其它团队不得被凭空弹出问卷"
        );
    }

    #[test]
    fn computer_branch_asks_software_and_membership() {
        let (_, qs) = kickoff_questionnaire_for("deck_craft").unwrap();
        let mut queue = QuestionQueue::new();
        queue.ask_many(qs);
        assert_eq!(ids(&queue.ready_batch()), vec!["deck_form"]);
        assert!(queue.answer(Answer {
            id: "deck_form".into(),
            selected: vec!["操控电脑".into()],
            custom: None,
        }));
        let stage2 = ids(&queue.ready_batch());
        assert_eq!(
            stage2,
            vec![
                "deck_software",
                "deck_membership",
                "deck_outline",
                "deck_image_source"
            ],
            "A 分支追问软件与会员，且仍要确认大纲/图源"
        );
    }

    #[test]
    fn script_branch_completes_without_computer_questions() {
        let (_, qs) = kickoff_questionnaire_for("deck_craft").unwrap();
        let mut queue = QuestionQueue::new();
        queue.ask_many(qs);
        queue.answer(Answer {
            id: "deck_form".into(),
            selected: vec!["脚本生成".into()],
            custom: None,
        });
        assert_eq!(
            ids(&queue.ready_batch()),
            vec!["deck_outline", "deck_image_source"],
            "B 分支不得追问软件/会员（不可达题被丢弃而非伪造回答）"
        );
        queue.answer(Answer {
            id: "deck_outline".into(),
            selected: vec!["按需求中的大纲执行".into()],
            custom: None,
        });
        queue.answer(Answer {
            id: "deck_image_source".into(),
            selected: vec![],
            custom: Some("用我自己的图库".into()),
        });
        assert!(queue.is_empty());
    }
}

/// detached 入口的档位来源口径（`team.run` / `team.run.background` /
/// `formation.run` / orchestrate 各形态 / `plans.parallel.run` 共用同一个解析函数）。
#[cfg(test)]
mod entry_effort_tests {
    use super::*;

    /// 会话有持久档位时必须读到它；没有时必须回落 `Normal`（不是最高档），
    /// 且两种情况的来源都要可区分——否则线上排查「这档从哪来」又是一笔糊涂账。
    #[test]
    fn entry_effort_reads_persisted_effort_and_falls_back_to_normal() {
        use crate::model::thinking::ThinkingEffort;
        use crate::session::thinking_prefs::{self, EffortSource};

        // 进程级互斥 + 固定临时数据目录：避免与其它 thinking_prefs 用例竞态。
        let _guard = thinking_prefs::test_guard();
        thinking_prefs::ensure_test_dir();
        let session = format!("entry-effort-{}", uuid::Uuid::new_v4());

        // 无持久档位 / 无本轮显式档位 → 显式回落 Normal，绝不升到 Max。
        let (effort, source) = entry_effort(&session);
        assert_eq!(
            effort,
            ThinkingEffort::Normal,
            "会话没有持久档位时入口必须回落到 Normal，而不是最高档"
        );
        assert_eq!(source, "default_fallback", "来源必须可区分");

        // 写入用户持久档位后，入口必须读到它并标明来源。
        thinking_prefs::set_effort(
            &session,
            ThinkingEffort::Max,
            EffortSource::Session,
            "entry-effort-test",
        )
        .unwrap();
        let (effort, source) = entry_effort(&session);
        assert_eq!(
            effort,
            ThinkingEffort::Max,
            "detached 入口必须读到会话持久档位"
        );
        assert_eq!(source, "session_persisted", "来源必须标明用户持久值");

        thinking_prefs::clear(&session).unwrap();
    }
}

// MAGIC-NUMBERS: 以下常量替代原先散落在调用点的裸数字。
/// 团队共享库的锁等待（秒）与活跃窗口（小时）。
const TEAM_DB_TIMEOUT_SECS: u64 = 5;
const ACTIVE_WINDOW_HOURS: i64 = 6;
