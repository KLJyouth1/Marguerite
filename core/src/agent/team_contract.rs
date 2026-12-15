//! 交付团队契约（机器可读）——「产品研发 + 全栈落地交付」团队的真实定义。
//!
//! 与 [`crate::agent::expertise`] 的分工：
//! - `expertise` 管**单个席位的人设**（方法论出处 / 思维模型 / playbook）；
//! - 本模块管**席位之间的契约**（职责边界、不做什么、工具面、必须产出、
//!   验收门禁、失败与升级路径）。
//!
//! 单一事实源是 `core/src/agent/contracts/*.json`（`include_str!` 编进二进制，
//! 不依赖运行时工作目录）。消费路径是真实的：
//! 1. `gateway::team::selected_rosters_checked` 解析团队 id 时，
//!    名册来自 [`roster`]（brief 由 [`SeatContract::roster_brief`] 渲染）；
//! 2. `orchestration::roster_specs` 把 brief 拼进每个成员的**任务提示**，
//!    契约因此会真正到达子智能体，而不是停在文档里；
//! 3. `teams.contracts.list` RPC 原样序列化本结构，供前端/外部核对。
//!
//! 诚实边界：契约里的 `tools` 是**声明面**（写进提示，要求成员只用这些工具），
//! 真正的工具权限仍由工具注册表与信任档位执行；本模块不声称自己做了权限拦截。

use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// 一个交付团队的完整契约。
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct TeamContract {
    /// 稳定 id（对话页 `teams: [id]` 与 RPC 引用）
    pub id: String,
    /// 展示名
    pub name: String,
    /// 交付模式（本团队为 FDE/ADP：人到现场、贴客户环境交付）
    pub mode: String,
    /// 团队目标（一句话）
    pub goal: String,
    /// 团队级验收门禁：谁能判通过、判据是什么
    pub gate: ContractGate,
    /// 席位清单（顺序即建议的执行顺序）
    pub seats: Vec<SeatContract>,
}

/// 团队级验收门禁。
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct ContractGate {
    /// 判定主体（须能对应到真实执行体：完成门禁 / lead / 某个席位 / 用户）
    pub judge: String,
    /// 判据（必须可被命令、文件或界面操作核对）
    pub criteria: Vec<String>,
}

/// 单个席位的契约。
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct SeatContract {
    /// 席位名（必须能命中专家档案 label，否则会退化为通用人设）
    pub role: String,
    /// 职责一句话
    pub mission: String,
    /// 明确不做什么（防止越界与重复劳动）
    pub not_doing: Vec<String>,
    /// 声明可用工具（写入提示；实际权限由工具注册表/信任档位决定）
    pub tools: Vec<String>,
    /// 必须产出的交付物
    pub deliverables: Vec<String>,
    /// 席位级验收：判定人 + 判据
    pub acceptance: SeatAcceptance,
    /// 失败与升级路径
    pub escalation: SeatEscalation,
}

/// 席位级验收门禁。
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct SeatAcceptance {
    /// 谁能判这个席位通过
    pub judge: String,
    /// 判据
    pub criteria: Vec<String>,
}

/// 失败与升级路径。
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct SeatEscalation {
    /// 默认接手角色（团队内）
    pub owner: String,
    /// 触发升级的条件
    pub triggers: Vec<String>,
    /// 必须上报给人（用户）的决策点
    pub to_human: Vec<String>,
}

/// 编进二进制的契约源（数组：允许后续追加更多交付团队）。
const CONTRACT_SOURCES: &[&str] = &[include_str!("contracts/delivery_squad.json")];

fn load() -> &'static Vec<TeamContract> {
    static CONTRACTS: OnceLock<Vec<TeamContract>> = OnceLock::new();
    CONTRACTS.get_or_init(|| {
        let mut out: Vec<TeamContract> = Vec::new();
        for raw in CONTRACT_SOURCES {
            let mut parsed: Vec<TeamContract> = serde_json::from_str(raw)
                .expect("内置团队契约 JSON 非法（core/src/agent/contracts/*.json）");
            out.append(&mut parsed);
        }
        out
    })
}

/// 全部交付团队契约。
pub fn contracts() -> &'static [TeamContract] {
    load().as_slice()
}

/// 按 id 取契约（团队 id 的唯一解析点）。
pub fn contract(id: &str) -> Option<&'static TeamContract> {
    let id = id.trim();
    contracts().iter().find(|c| c.id == id)
}

/// 契约 id 全集（供 `builtin_rosters` 等目录合并）。
pub fn contract_ids() -> Vec<&'static str> {
    contracts().iter().map(|c| c.id.as_str()).collect()
}

/// 契约 → 执行名册 `(role, brief)`，与 `EXPERT_ROSTERS` 同形。
///
/// 返回 `None` 表示「这个 id 不是契约团队」，调用方继续走既有静态名册。
pub fn roster(id: &str) -> Option<Vec<(String, String)>> {
    contract(id).map(|c| {
        c.seats
            .iter()
            .map(|s| (s.role.clone(), s.roster_brief()))
            .collect()
    })
}

impl SeatContract {
    /// 渲染成会进入子智能体**任务提示**的席位简报。
    ///
    /// 为什么要带「不做什么 / 验收门禁 / 升级路径」：没有这些，成员只会输出
    /// 一段泛泛的专家建议；带上后，交付物与判定标准同时进入上下文。
    pub fn roster_brief(&self) -> String {
        let mut out = String::new();
        out.push_str("【职责】");
        out.push_str(self.mission.trim());
        out.push('\n');
        if !self.not_doing.is_empty() {
            out.push_str("【不做什么】");
            out.push_str(&self.not_doing.join("；"));
            out.push('\n');
        }
        if !self.tools.is_empty() {
            out.push_str("【声明工具（须在工具注册表可用）】");
            out.push_str(&self.tools.join("、"));
            out.push('\n');
        }
        if !self.deliverables.is_empty() {
            out.push_str("【必须产出】");
            for (i, d) in self.deliverables.iter().enumerate() {
                out.push_str(&format!("{}. {}；", i + 1, d));
            }
            out.push('\n');
        }
        out.push_str(&format!("【验收门禁 · 判定人：{}】", self.acceptance.judge));
        out.push_str(&self.acceptance.criteria.join("；"));
        out.push('\n');
        out.push_str(&format!(
            "【失败与升级】触发：{} → 默认接手：{}；需人拍板：{}",
            self.escalation.triggers.join("；"),
            self.escalation.owner,
            self.escalation.to_human.join("；")
        ));
        out
    }
}

/// `teams.contracts.list` 的响应体（原样序列化契约，前端/审计可直接核对）。
pub fn contracts_json() -> Value {
    json!({
        "ok": true,
        "items": contracts(),
        "total": contracts().len(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delivery_squad_loads_with_expected_seats() {
        let c = contract("delivery_squad").expect("delivery_squad 契约必须存在");
        let roles: Vec<&str> = c.seats.iter().map(|s| s.role.as_str()).collect();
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
            "席位覆盖：产品/架构/前端/后端/数据/测试/交付/安全合规"
        );
        assert!(!c.mode.is_empty() && c.mode.contains("FDE"));
        assert!(!c.gate.criteria.is_empty());
    }

    /// 每个席位必须真的写清边界、产出、门禁、升级 —— 缺一项就是空壳契约。
    #[test]
    fn every_seat_declares_boundary_outputs_gate_and_escalation() {
        for c in contracts() {
            for s in &c.seats {
                assert!(!s.mission.trim().is_empty(), "{} 缺 mission", s.role);
                assert!(!s.not_doing.is_empty(), "{} 缺 not_doing", s.role);
                assert!(!s.tools.is_empty(), "{} 缺 tools", s.role);
                assert!(!s.deliverables.is_empty(), "{} 缺 deliverables", s.role);
                assert!(
                    !s.acceptance.judge.trim().is_empty(),
                    "{} 缺验收判定人",
                    s.role
                );
                assert!(!s.acceptance.criteria.is_empty(), "{} 缺验收判据", s.role);
                assert!(
                    !s.escalation.owner.trim().is_empty(),
                    "{} 缺升级接手人",
                    s.role
                );
                assert!(
                    !s.escalation.triggers.is_empty(),
                    "{} 缺升级触发条件",
                    s.role
                );
                assert!(
                    !s.escalation.to_human.is_empty(),
                    "{} 缺上报人决策点",
                    s.role
                );
            }
        }
    }

    /// 席位名必须命中专家档案：否则 `roster_specs` 只会造通用「执行者」人设，
    /// 契约里的方法论与 playbook 全部丢失。
    #[test]
    fn every_seat_role_resolves_to_expert_profile() {
        for c in contracts() {
            for s in &c.seats {
                assert!(
                    crate::agent::expertise::expert_by_label(&s.role).is_some(),
                    "席位「{}」没有对应专家档案（label 必须与 expertise.rs 对齐）",
                    s.role
                );
            }
        }
    }

    #[test]
    fn contract_ids_are_unique_and_resolvable() {
        let mut seen = std::collections::HashSet::new();
        for c in contracts() {
            assert!(seen.insert(c.id.clone()), "契约 id 重复：{}", c.id);
            assert!(contract(&c.id).is_some());
            assert!(
                roster(&c.id).is_some_and(|r| r.len() == c.seats.len()),
                "{} 的名册渲染丢失席位",
                c.id
            );
        }
    }

    #[test]
    fn roster_brief_carries_contract_sections() {
        let c = contract("delivery_squad").unwrap();
        let brief = c.seats[6].roster_brief();
        assert!(brief.contains("【职责】"));
        assert!(brief.contains("【不做什么】"));
        assert!(brief.contains("【必须产出】"));
        assert!(brief.contains("【验收门禁 · 判定人："));
        assert!(brief.contains("【失败与升级】"));
        assert!(brief.contains("FDE") || brief.contains("真实环境"));
    }
}
