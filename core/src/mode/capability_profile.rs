//! 模式能力画像（`ModeCapabilityProfile`）——把「这个模式能干什么」
//! 从 UI 偏好升级为**可检查的一等声明**。
//!
//! ⚠️ 这是**投影，不是新策略**：真正的运行时硬门控仍在
//! [`crate::mode::mode_denies_tool`]（当前只有 `Plan` 拒绝写类工具）。
//! 本模块只把既有门控「翻译」成按工具组的能力矩阵，并把无法用组粒度表达的
//! 真实差异写进 [`ModeCapabilityProfile::mismatch`]，**绝不修改运行时行为**。
//!
//! 为什么按组而不是按工具：用户看到的是「文件 / 命令 / Office / 媒体 …」这类
//! 能力面，而不是几百个工具名。组级画像是给人看的；逐工具门控仍是执行真相。
//! 二者的一致性由 `projection_agrees_with_runtime_denies_tool` 用例钉住——
//! 一旦 `classify_tool` 或 plan.yaml 的 deny-list 变化，画像必须同步更新，否则测试变红。

use serde_json::{json, Value};

use super::ModeKind;

/// 工具能力组（能力画像的「列」）。
///
/// 组的划分对齐 [`crate::tools::builtin`] 的注册域，而不是另造一套分类法。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ToolGroup {
    /// 工作区文件读写 / 检索 / 补丁
    Files,
    /// 命令与代码执行（shell / terminal / code_exec / 测试）
    Shell,
    /// Office 文档驱动（`office_automation`）
    Office,
    /// 多媒体处理与生成（ffmpeg / 生图 / 生视频 / 语音）
    Media,
    /// Blender 无头 3D
    Blender3D,
    /// 网络检索与浏览器（含内置 Chromium 桥）
    Browser,
    /// 桌面/系统级控制（键鼠 / 窗口 / 剪贴板 / computer_use）
    ComputerUse,
    /// 多智能体协作（深度研究 / 战术推演）
    MultiAgent,
}

impl ToolGroup {
    /// 全部工具组（顺序稳定，供确定性输出与逐组对账）。
    pub const ALL: &'static [ToolGroup] = &[
        ToolGroup::Files,
        ToolGroup::Shell,
        ToolGroup::Office,
        ToolGroup::Media,
        ToolGroup::Blender3D,
        ToolGroup::Browser,
        ToolGroup::ComputerUse,
        ToolGroup::MultiAgent,
    ];

    /// 线上名称（RPC / 前端 i18n 用，稳定 machine code）。
    pub fn as_str(&self) -> &'static str {
        match self {
            ToolGroup::Files => "files",
            ToolGroup::Shell => "shell",
            ToolGroup::Office => "office",
            ToolGroup::Media => "media",
            ToolGroup::Blender3D => "blender3d",
            ToolGroup::Browser => "browser",
            ToolGroup::ComputerUse => "computer_use",
            ToolGroup::MultiAgent => "multi_agent",
        }
    }

    /// 该组在本仓**真实注册表**里的代表工具名（`register_builtin_tools_with_roots`
    /// 的注册名，非历史别名）。
    ///
    /// 用途：把组级画像与逐工具的 [`crate::mode::mode_denies_tool`] 对齐。
    /// 每个组至少含一个「只读」工具与一个「写/执行」工具（若该组有的话），
    /// 这样组是否「至少有一个工具仍可达」可被精确判定。
    pub fn representative_tools(&self) -> &'static [&'static str] {
        match self {
            ToolGroup::Files => &[
                "read_file",
                "write_file",
                "edit_file",
                "list_dir",
                "apply_patch",
            ],
            ToolGroup::Shell => &[
                "shell_exec",
                "terminal",
                "code_exec",
                "run_tests",
                "process_manage",
            ],
            ToolGroup::Office => &["office_automation"],
            ToolGroup::Media => &[
                "media",
                "image_generate",
                "video_generate",
                "audio_transcribe",
            ],
            ToolGroup::Blender3D => &["blender"],
            ToolGroup::Browser => &["web_fetch", "web_search", "http_request", "browser"],
            ToolGroup::ComputerUse => &[
                "computer_use",
                "system_control",
                "window_manage",
                "clipboard",
            ],
            ToolGroup::MultiAgent => &["research", "tactics"],
        }
    }
}

/// 单个模式的能力画像（只读声明）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModeCapabilityProfile {
    /// 所属模式
    pub mode: ModeKind,
    /// 该模式仍可触达的工具组（至少含一个未被 `mode_denies_tool` 拒绝的工具）
    pub enabled_tool_groups: &'static [ToolGroup],
    /// 该模式默认注入的技能。
    ///
    /// 当前生产**没有**按模式注入技能（技能经技能目录按需加载），因此全部为空——
    /// 这是如实投影，不是遗漏。若将来引入按模式默认技能，在此处登记即可。
    pub default_skills: &'static [&'static str],
    /// 不可逆、需要人工确认的工具组（由各模式 `approval_policy` 派生）。
    pub requires_confirmation: &'static [ToolGroup],
    /// 为什么这个模式开放这些组。
    pub notes: &'static str,
    /// 声明画像与真实逐工具门控**无法用组粒度表达**的差异，如实记录。
    pub mismatch: Option<&'static str>,
}

// ── 画像常量（与 `mode_denies_tool` 手工对齐；由一致性用例守护）──

const PLAN_ENABLED: &[ToolGroup] = &[
    ToolGroup::Files,
    ToolGroup::Media,
    ToolGroup::Blender3D,
    ToolGroup::Browser,
    ToolGroup::ComputerUse,
    ToolGroup::MultiAgent,
];

const ALL_ENABLED: &[ToolGroup] = ToolGroup::ALL;

const PLAN_CONFIRM: &[ToolGroup] = &[];
const AGENT_CONFIRM: &[ToolGroup] = &[
    ToolGroup::Files,
    ToolGroup::Shell,
    ToolGroup::Office,
    ToolGroup::Media,
    ToolGroup::Browser,
    ToolGroup::ComputerUse,
];
const BLOOM_CONFIRM: &[ToolGroup] = &[ToolGroup::Office, ToolGroup::ComputerUse];

impl ModeCapabilityProfile {
    /// 取某模式的能力画像。
    pub fn for_mode(mode: ModeKind) -> Self {
        match mode {
            ModeKind::Plan => Self {
                mode,
                enabled_tool_groups: PLAN_ENABLED,
                default_skills: &[],
                requires_confirmation: PLAN_CONFIRM,
                notes: "只读探索：写类 / 执行 / 桌面工具由 mode_denies_tool 硬拒；此处只列仍可达的工具组。",
                mismatch: Some(
                    "真实门控按**工具**（classify_tool）拒绝写类，不是按组；且 media / blender \
                     未列入 classify_tool，默认归只读 → 只读 Plan 仍能调用它们并落盘。这里如实标为 \
                     enabled，不去「修」运行时行为。",
                ),
            },
            ModeKind::Agent => Self {
                mode,
                enabled_tool_groups: ALL_ENABLED,
                default_skills: &[],
                requires_confirmation: AGENT_CONFIRM,
                notes: "默认交互审批：只读自由；写 / 执行 / 出网 / 桌面动作走 Confirm。",
                mismatch: Some(
                    "运行时 deny 层不拒绝任何工具（mode_denies_tool 恒 false）；本模式的实际限制是 \
                     ApprovalGate 的 Confirm，而非工具可用性。",
                ),
            },
            ModeKind::Ensemble => Self {
                mode,
                enabled_tool_groups: ALL_ENABLED,
                default_skills: &[],
                requires_confirmation: BLOOM_CONFIRM,
                notes: "扁平强编排：auto_approve 全开（写 / 执行 / 出网免确认），仅桌面与 Office 驱动仍确认（skip_permissions=false）。",
                mismatch: Some(
                    "运行时 deny 层不拒绝任何工具；与 Bloom 的实质差异只在 anchoring，不在工具可用性。",
                ),
            },
            ModeKind::Bloom => Self {
                mode,
                enabled_tool_groups: ALL_ENABLED,
                default_skills: &[],
                requires_confirmation: BLOOM_CONFIRM,
                notes: "锚定强编排：auto_approve 全开；仅桌面与 Office 驱动仍确认（skip_permissions=false）。",
                mismatch: Some(
                    "运行时 deny 层不拒绝任何工具；锚定期的「最小工具面」在工具选择阶段收窄，属会话内动态，不在静态 deny 层。",
                ),
            },
            ModeKind::OmniTranscend => Self {
                mode,
                enabled_tool_groups: ALL_ENABLED,
                default_skills: &[],
                requires_confirmation: BLOOM_CONFIRM,
                notes: "全谱超模：auto_approve 全开；仅桌面与 Office 驱动仍确认（skip_permissions=false）。",
                mismatch: Some(
                    "运行时 deny 层不拒绝任何工具；S1→S5 的工具面「单调扩展」是会话内阶段，不在静态 deny 层。",
                ),
            },
        }
    }

    /// 全部模式画像（顺序对齐 [`ModeKind::ALL`]）。
    pub fn all() -> Vec<Self> {
        ModeKind::ALL.iter().copied().map(Self::for_mode).collect()
    }

    /// 该模式是否声明开放某工具组。
    pub fn permits(&self, group: ToolGroup) -> bool {
        self.enabled_tool_groups.contains(&group)
    }

    /// 序列化为 RPC 视图。
    pub fn to_json(&self) -> Value {
        json!({
            "mode": self.mode.as_str(),
            "label": self.mode.label(),
            "enabledToolGroups": groups_json(self.enabled_tool_groups),
            "defaultSkills": self.default_skills,
            "requiresConfirmation": groups_json(self.requires_confirmation),
            "notes": self.notes,
            "mismatch": self.mismatch,
        })
    }
}

fn groups_json(groups: &[ToolGroup]) -> Value {
    Value::Array(
        groups
            .iter()
            .map(|g| Value::String(g.as_str().to_string()))
            .collect(),
    )
}

/// `mode.capabilities` RPC：只读返回能力画像。
///
/// - 无 `mode` 参数 → 返回全部模式（`modes` 数组）；
/// - `mode` 指定 → 只返回该模式（`profile`）；
/// - 未知模式 → 显式失败（`ok:false` + `available`），不伪成功。
///
/// `source` 固定为 `"projection"`，提醒调用方：这是投影，不是可写配置。
pub fn rpc_mode_capabilities(params: &Value) -> Value {
    let current = crate::mode::runtime_mode();
    match params
        .get("mode")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    {
        None => json!({
            "source": "projection",
            "current": current.as_str(),
            "modes": ModeCapabilityProfile::all()
                .iter()
                .map(ModeCapabilityProfile::to_json)
                .collect::<Vec<_>>(),
        }),
        Some(raw) => match ModeKind::from_name(raw) {
            Some(kind) => json!({
                "source": "projection",
                "current": current.as_str(),
                "requested": kind.as_str(),
                "profile": ModeCapabilityProfile::for_mode(kind).to_json(),
            }),
            None => json!({
                "ok": false,
                "error": "INVALID_REQUEST",
                "message": format!("未知模式: {raw}"),
                "available": ModeKind::all_names(),
            }),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn enabled_names(mode: ModeKind) -> Vec<&'static str> {
        ModeCapabilityProfile::for_mode(mode)
            .enabled_tool_groups
            .iter()
            .map(|g| g.as_str())
            .collect()
    }

    fn all_group_names() -> Vec<&'static str> {
        ToolGroup::ALL.iter().map(|g| g.as_str()).collect()
    }

    #[test]
    fn plan_profile_groups() {
        // 只读：命令执行组被 deny（含 plan.yaml 的 run_tests）；Office 驱动属桌面类被 deny。
        assert_eq!(
            enabled_names(ModeKind::Plan),
            vec![
                "files",
                "media",
                "blender3d",
                "browser",
                "computer_use",
                "multi_agent"
            ]
        );
        assert!(!ModeCapabilityProfile::for_mode(ModeKind::Plan).permits(ToolGroup::Shell));
        assert!(!ModeCapabilityProfile::for_mode(ModeKind::Plan).permits(ToolGroup::Office));
        // Plan 用「拒绝」而非「确认」表达不可逆动作
        assert!(ModeCapabilityProfile::for_mode(ModeKind::Plan)
            .requires_confirmation
            .is_empty());
    }

    #[test]
    fn agent_profile_groups() {
        assert_eq!(enabled_names(ModeKind::Agent), all_group_names());
    }

    #[test]
    fn ensemble_profile_groups() {
        assert_eq!(enabled_names(ModeKind::Ensemble), all_group_names());
        assert_eq!(
            ModeCapabilityProfile::for_mode(ModeKind::Ensemble).requires_confirmation,
            BLOOM_CONFIRM
        );
    }

    #[test]
    fn bloom_profile_groups() {
        assert_eq!(enabled_names(ModeKind::Bloom), all_group_names());
        assert_eq!(
            ModeCapabilityProfile::for_mode(ModeKind::Bloom).requires_confirmation,
            BLOOM_CONFIRM
        );
    }

    #[test]
    fn omni_transcend_profile_groups() {
        assert_eq!(enabled_names(ModeKind::OmniTranscend), all_group_names());
        assert_eq!(
            ModeCapabilityProfile::for_mode(ModeKind::OmniTranscend).requires_confirmation,
            BLOOM_CONFIRM
        );
    }

    /// 每个工具组最多出现一次，避免画像里出现重复项让「enabled」判定失去意义。
    #[test]
    fn profile_has_no_duplicate_groups() {
        for profile in ModeCapabilityProfile::all() {
            for group in ToolGroup::ALL {
                let hits = profile
                    .enabled_tool_groups
                    .iter()
                    .filter(|g| *g == group)
                    .count();
                assert!(
                    hits <= 1,
                    "{} 重复声明组 {}",
                    profile.mode.as_str(),
                    group.as_str()
                );
            }
        }
    }

    /// 核心对账：组级画像必须与 `mode_denies_tool` 的逐工具门控一致。
    ///
    /// 判定口径：组「启用」⟺ 组内**至少一个**代表工具未被 `mode_denies_tool` 拒绝。
    /// 这是纯反演（deny-list → 可用集），不引入第二套策略。若 `classify_tool` /
    /// plan.yaml 变化，此用例先红，强迫画像同步。
    #[test]
    fn projection_agrees_with_runtime_denies_tool() {
        for mode in ModeKind::ALL {
            let profile = ModeCapabilityProfile::for_mode(*mode);
            for group in ToolGroup::ALL {
                let declared = profile.permits(*group);
                let runtime = group
                    .representative_tools()
                    .iter()
                    .any(|tool| !crate::mode::mode_denies_tool(*mode, tool));
                assert_eq!(
                    declared,
                    runtime,
                    "模式 {} 的组 {}：画像 enabled={declared}，真实门控 enabled={runtime}",
                    mode.as_str(),
                    group.as_str()
                );
            }
        }
    }

    /// RPC 无参必须覆盖每一个 `ModeKind`（不得漏模式或写死子集）。
    #[test]
    fn rpc_without_params_returns_every_mode_kind() {
        let v = rpc_mode_capabilities(&json!({}));
        assert_eq!(v["source"], "projection");
        let modes = v["modes"].as_array().expect("modes 必须是数组");
        assert_eq!(modes.len(), ModeKind::ALL.len());
        for kind in ModeKind::ALL {
            assert!(
                modes.iter().any(|p| p["mode"] == kind.as_str()),
                "RPC 缺少模式 {}",
                kind.as_str()
            );
        }
    }

    /// 带 `mode` 参数返回单一画像；未知模式必须显式失败。
    #[test]
    fn rpc_single_mode_and_unknown_mode() {
        let one = rpc_mode_capabilities(&json!({ "mode": "plan" }));
        assert_eq!(one["profile"]["mode"], "plan");
        assert!(one["profile"]["enabledToolGroups"].is_array());

        // 下划线/大小写归一化沿用 ModeKind::from_name
        let aliased = rpc_mode_capabilities(&json!({ "mode": "OMNI_TRANSCEND" }));
        assert_eq!(aliased["profile"]["mode"], "omni-transcend");

        let bad = rpc_mode_capabilities(&json!({ "mode": "code" }));
        assert_eq!(bad["ok"], false);
        assert_eq!(bad["error"], "INVALID_REQUEST");
        assert!(bad["available"]
            .as_array()
            .is_some_and(|a| a.len() == ModeKind::ALL.len()));
    }

    /// 确定性：同一输入必须产生逐字节一致的输出。
    #[test]
    fn rpc_is_deterministic() {
        assert_eq!(
            rpc_mode_capabilities(&json!({})),
            rpc_mode_capabilities(&json!({}))
        );
        assert_eq!(
            rpc_mode_capabilities(&json!({ "mode": "bloom" })),
            rpc_mode_capabilities(&json!({ "mode": "bloom" }))
        );
    }
}
