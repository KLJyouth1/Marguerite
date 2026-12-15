//! 沙箱策略分层（二次升级：吸收 TUI 工作台 SandboxPolicy 分层模型，Rust 化）
//!
//! 对齐 TUI 工作台 `crates/tui/src/sandbox/policy.rs` 的四层策略：
//! - [`SandboxPolicy::DangerFullAccess`]    → 无任何限制（配合快照安全网使用）
//! - [`SandboxPolicy::ReadOnly`]            → 全局只读
//! - [`SandboxPolicy::WorkspaceWrite`]      → 工作区可写 + 可选网络（默认/推荐）
//! - [`SandboxPolicy::ExternalSandbox`]     → 已在外部沙箱中运行，避免双重沙箱
//!
//! 与 [`crate::mode`] 的对应：
//! - plan  → `ReadOnly`
//! - agent → `WorkspaceWrite { network: false }`（写需审批）
//! - bloom → `WorkspaceWrite { network: true }` + 快照安全网（YOLO 语义）
//!
//! # 这一层现在**真的**被执行消费（2026-11 改造）
//!
//! 改造前：本枚举只有 `mode/mod.rs::sandbox_policy()` 生产它，`security/exec.rs` 从不看它，
//! `sandbox/policy_store.rs` 持久化的是另一套 JSON（files/commands/network/runtimes），
//! 界面上的 `blockAllNetwork` / `customDenyWritePaths` 开关是**装饰**。
//!
//! 改造后：
//! - [`EffectiveSandboxPolicy`] 是「模式上限 + UI 收紧项」的**唯一**执行真相。
//!   `security::exec_policy::check` 在每次 `exec_with` / `exec_with_scoped`
//!   spawn **之前**按它判定**两项可在命令边界确定性判定**的收紧项：
//!   需审批前缀（[`EffectiveSandboxPolicy::approval_prefix_hit`]）与
//!   被禁运行时（[`EffectiveSandboxPolicy::disabled_runtime_hit`]）。
//! - **禁写路径（[`EffectiveSandboxPolicy::path_denied_for_write`]）刻意不在命令层接线**：
//!   扫命令串挡不住 `$(...)` / 变量展开 / 编码变形 / 解释器内写文件，
//!   真正的两道是 `security::os_sandbox`（内核层 roots / Seatbelt）与文件类工具
//!   （拿到真实 `Path` 后做规范化包含判定）。详见 `security::exec_policy` 模块文档。
//! - `sandbox::policy_store` 把持久化 JSON **反序列化成同一个 `SandboxPolicy`**
//!   （见 `policy_store::to_typed` / `from_typed`），不再有两套真相。
//! - `security::os_sandbox` 的 roots / Seatbelt profile 全部由本模块的 [`SandboxPolicy`] 生成
//!   （`os_sandbox::sandbox_roots` / `os_sandbox::seatbelt_profile`），不再硬编码。
//!
//! **诚实边界**：`SandboxTightening` 只能收紧、不能放宽（模式是上限）。
//! 因此 `commands.autoAllowPrefixes`（会放宽护栏）**故意不接线**，见
//! [`SandboxTightening`] 文档与报告；`block_all_network` 由
//! `policy_store::egress_guard::check` 在真实出网前 fail-closed 拦截；
//! 模式档位的 `network_access: false` 语义是「出网类工具走审批门」
//! （由 `mode::gate` 落地），不等于「shell 出网一律拒绝」，避免把 `git fetch` /
//! `npm install` 这类正常开发命令打成死路。

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// OS 级沙箱对某个根的处理方式（供 `security::os_sandbox` 构造规则/profile）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RootAccess {
    /// 只读（+ 可执行）
    ReadOnly,
    /// 读写
    ReadWrite,
}

/// 命令执行沙箱策略
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum SandboxPolicy {
    /// 无任何限制（配合快照安全网使用；对齐 danger-full-access）
    DangerFullAccess,
    /// 全局只读
    ReadOnly,
    /// 工作区可写 + 可选额外根目录 + 可选网络 + 可选禁写路径
    WorkspaceWrite {
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        writable_roots: Vec<PathBuf>,
        #[serde(default)]
        network_access: bool,
        #[serde(default)]
        exclude_tmpdir: bool,
        /// 写入被拒绝的路径（与 webui `files.customDenyWritePaths` 同源）。
        ///
        /// **不在命令层接线**：命令串扫描挡不住 `$(...)` / 变量展开 / 编码变形 /
        /// 解释器内写文件。由 `security::os_sandbox`（内核层 roots / Seatbelt）
        /// 与文件类工具（拿到真实 `Path`）各自负责，见 `security::exec_policy` 模块文档。
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        deny_write_paths: Vec<PathBuf>,
    },
    /// 已在外部沙箱中运行（避免双重沙箱）
    ExternalSandbox { network_access: bool },
}

impl Default for SandboxPolicy {
    fn default() -> Self {
        SandboxPolicy::WorkspaceWrite {
            writable_roots: vec![],
            network_access: false,
            exclude_tmpdir: false,
            deny_write_paths: vec![],
        }
    }
}

impl SandboxPolicy {
    /// 工作区可写 + 网络（Bloom 默认）
    pub fn workspace_with_network() -> Self {
        SandboxPolicy::WorkspaceWrite {
            writable_roots: vec![],
            network_access: true,
            exclude_tmpdir: false,
            deny_write_paths: vec![],
        }
    }

    /// 是否允许全盘写
    pub fn has_full_disk_write_access(&self) -> bool {
        matches!(
            self,
            SandboxPolicy::DangerFullAccess | SandboxPolicy::ExternalSandbox { .. }
        )
    }

    /// 是否允许出网
    pub fn has_network_access(&self) -> bool {
        match self {
            SandboxPolicy::DangerFullAccess => true,
            SandboxPolicy::ReadOnly => false,
            SandboxPolicy::WorkspaceWrite { network_access, .. } => *network_access,
            SandboxPolicy::ExternalSandbox { network_access } => *network_access,
        }
    }

    /// 是否为只读策略
    pub fn is_read_only(&self) -> bool {
        matches!(self, SandboxPolicy::ReadOnly)
    }

    /// 档位标识（`sandbox-policy.json` 的 `execution.tier`，也是 serde tag 的值）
    pub fn tier_id(&self) -> &'static str {
        match self {
            SandboxPolicy::DangerFullAccess => "danger-full-access",
            SandboxPolicy::ReadOnly => "read-only",
            SandboxPolicy::WorkspaceWrite { .. } => "workspace-write",
            SandboxPolicy::ExternalSandbox { .. } => "external-sandbox",
        }
    }

    /// 由档位标识还原（网络/根等细节由调用方补齐；未知 id → `None`，不静默回落）。
    pub fn from_tier_id(id: &str) -> Option<Self> {
        match id.trim().to_ascii_lowercase().as_str() {
            "danger-full-access" => Some(SandboxPolicy::DangerFullAccess),
            "read-only" => Some(SandboxPolicy::ReadOnly),
            "workspace-write" => Some(SandboxPolicy::default()),
            "external-sandbox" => Some(SandboxPolicy::ExternalSandbox {
                network_access: true,
            }),
            _ => None,
        }
    }

    /// 本档位声明的可写根（`ReadOnly` / 全放开档位返回空表，由调用方按语义处理）。
    pub fn writable_roots(&self) -> Vec<PathBuf> {
        match self {
            SandboxPolicy::WorkspaceWrite { writable_roots, .. } => writable_roots.clone(),
            _ => Vec::new(),
        }
    }

    /// 本档位声明的禁写路径。
    pub fn deny_write_paths(&self) -> Vec<PathBuf> {
        match self {
            SandboxPolicy::WorkspaceWrite {
                deny_write_paths, ..
            } => deny_write_paths.clone(),
            _ => Vec::new(),
        }
    }

    /// **收窄（meet）**：两个策略叠加取「更严」的那个——模式是上限，
    /// UI/技能/会话只能在此之上收紧，绝不放宽。
    ///
    /// 规则（可预测、可测）：
    /// - 网络：两侧都允许才允许。
    /// - 禁写路径：并集。
    /// - 可写根：交集；任一侧「未声明根」（空表 = 跟随工作区）时取另一侧。
    /// - 档位：`ReadOnly` 压过一切；`DangerFullAccess` 被任何更严档位压过；
    ///   两侧同为 `ExternalSandbox` 时保持外部沙箱语义（仅并网络/禁写）。
    pub fn meet(a: &SandboxPolicy, b: &SandboxPolicy) -> SandboxPolicy {
        use SandboxPolicy as P;
        let network = a.has_network_access() && b.has_network_access();
        let deny = union_paths(&a.deny_write_paths(), &b.deny_write_paths());
        let roots = intersect_roots(&a.writable_roots(), &b.writable_roots());

        match (a, b) {
            (P::ReadOnly, _) | (_, P::ReadOnly) => P::ReadOnly,
            (P::WorkspaceWrite { .. }, P::WorkspaceWrite { .. })
            | (P::WorkspaceWrite { .. }, P::DangerFullAccess)
            | (P::DangerFullAccess, P::WorkspaceWrite { .. }) => P::WorkspaceWrite {
                writable_roots: roots,
                network_access: network,
                exclude_tmpdir: false,
                deny_write_paths: deny,
            },
            // 外部沙箱：保持「不再套一层沙箱」语义，只并入更严的网络判定
            (P::ExternalSandbox { .. }, _) | (_, P::ExternalSandbox { .. }) => P::ExternalSandbox {
                network_access: network,
            },
            // 两侧都是全放开档位（或全放开 × 未知组合）：网络取与
            (P::DangerFullAccess, P::DangerFullAccess) => {
                if network {
                    P::DangerFullAccess
                } else {
                    P::WorkspaceWrite {
                        writable_roots: vec![],
                        network_access: false,
                        exclude_tmpdir: false,
                        deny_write_paths: deny,
                    }
                }
            }
        }
    }
}

/// 根集合交集（任一侧为空 = 未声明 = 取另一侧）
fn intersect_roots(a: &[PathBuf], b: &[PathBuf]) -> Vec<PathBuf> {
    if a.is_empty() {
        return b.to_vec();
    }
    if b.is_empty() {
        return a.to_vec();
    }
    a.iter().filter(|p| b.contains(p)).cloned().collect()
}

/// 路径并集（去重、保序）
fn union_paths(a: &[PathBuf], b: &[PathBuf]) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::with_capacity(a.len() + b.len());
    for p in a.iter().chain(b.iter()) {
        if !out.contains(p) {
            out.push(p.clone());
        }
    }
    out
}

/// UI / 配置文件侧的**收紧项**（`sandbox-policy.json` 的类型化视图）。
///
/// 这些字段只能把边界收紧。刻意**不接线**的两项（放宽类开关，接线即违反「模式是上限」）：
/// - `commands.autoAllowPrefixes`：会绕过 `CommandGuard` 的拒绝面 —— 不实现。
/// - `files.recursiveDeleteBackupEnabled` / `backupQuotaBytes`：属于备份子系统，
///   与执行边界无关，本模块不消费。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SandboxTightening {
    /// webui `network.blockAllNetwork`：为 true 时**执行层**拒绝出网命令。
    pub block_all_network: bool,
    /// webui `files.customDenyWritePaths`：写入这些路径（或其子树）一律拒绝。
    pub deny_write_paths: Vec<PathBuf>,
    /// 额外可写根（会话/项目声明；与模式档位根并集）。
    pub extra_writable_roots: Vec<PathBuf>,
    /// webui `commands.requireApprovalPrefixes`：命中即在执行层拒绝
    /// （执行层没有审批通道 → fail-closed 拒绝，审批仍由 `mode::gate` / `guard::ApprovalGate`
    /// 在工具链路上完成；这里是第二道闸）。
    ///
    /// **已接线**：`security::exec_policy::check` 在 `exec_with` / `exec_with_scoped`
    /// spawn 之前对整串与每个命令段判定。
    pub require_approval_prefixes: Vec<String>,
    /// webui `runtimes.*`：被关掉的解释器/工具链（`python` / `node` / `gitBash`）。
    ///
    /// **已接线**：`security::exec_policy::check` 只判**命令起始位置**的程序名
    /// （串首与 `;` / `&&` / `||` / `|` / 换行之后），故 `echo node` 不误拒。
    pub disabled_runtimes: Vec<String>,
}

/// 执行边界的**单一真相**：模式上限档位 + UI 收紧项 + 已绑定的工作区根。
///
/// `workspace` 为 `None` 时**不做根包含检查**（进程级回退策略即为此形态，
/// 以免多根会话被单根判定误伤）。根包含检查由 `security::os_sandbox` 在构造
/// roots / Seatbelt profile 时消费本结构，**不是**命令串扫描。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EffectiveSandboxPolicy {
    /// 模式给出的上限档位
    pub tier: SandboxPolicy,
    /// UI/配置侧收紧项
    pub tightening: SandboxTightening,
    /// 绑定的工作区根（主根）
    pub workspace: Option<PathBuf>,
    /// 是否跟随运行时模式自动重算 `tier`（`set_runtime_mode` 触发）。
    ///
    /// 默认 `false`：未显式开启时不动既有行为，避免单测里并发改写全局模式
    /// 把无关命令判成越界。**注意**：目前没有任何生产代码写这个字段
    /// （`security::exec_policy` 恒置 `false`），不要当成已接线的开关。
    pub mode_tracked: bool,
}

impl Default for EffectiveSandboxPolicy {
    /// 保守但**不改变既有行为**的回退形态：可写、允许出网（未勾选阻断开关）、未绑定根。
    fn default() -> Self {
        Self {
            tier: SandboxPolicy::workspace_with_network(),
            tightening: SandboxTightening::default(),
            workspace: None,
            mode_tracked: false,
        }
    }
}

impl EffectiveSandboxPolicy {
    /// 由模式档位构造（收紧项为空）。
    pub fn from_mode(tier: SandboxPolicy) -> Self {
        Self {
            tier,
            ..Self::default()
        }
    }

    /// 行为中性回退（未安装策略时使用）
    pub fn permissive() -> Self {
        Self::default()
    }

    /// 绑定工作区根（链式）
    pub fn with_workspace(mut self, workspace: impl Into<PathBuf>) -> Self {
        self.workspace = Some(workspace.into());
        self
    }

    /// 打开「跟随运行时模式」
    pub fn with_mode_tracking(mut self, track: bool) -> Self {
        self.mode_tracked = track;
        self
    }

    /// 归一为**单个** `SandboxPolicy`（OS 沙箱构造 / profile 生成用）。
    ///
    /// 这是「模式档位 + UI 收紧项」折叠后的唯一视图：`security::os_sandbox` 的
    /// roots / Seatbelt profile 只认它，不再各自读 JSON。
    ///
    /// 注意：`DangerFullAccess` + 任一实际收紧项（禁写路径 / 勾选阻断出网 / 绑定了根）
    /// 会**降级为 `WorkspaceWrite`** —— 勾选禁写路径即放弃「全放开」语义，
    /// 这是收紧方向上唯一能表达该约束的形态。
    pub fn sandbox_policy(&self) -> SandboxPolicy {
        use SandboxPolicy as P;
        let network = self.os_network_allowed();
        match &self.tier {
            P::ReadOnly => P::ReadOnly,
            P::ExternalSandbox { .. } => P::ExternalSandbox {
                network_access: network,
            },
            P::DangerFullAccess => {
                // 全放开 + 无收紧项 = 保持全放开；一旦被收紧就落到唯一能表达
                // 「根集合 + 禁写路径」的 WorkspaceWrite 形态。
                if network && self.denied_write_paths().is_empty() && self.roots().is_empty() {
                    P::DangerFullAccess
                } else {
                    P::WorkspaceWrite {
                        writable_roots: self.roots(),
                        network_access: network,
                        exclude_tmpdir: false,
                        deny_write_paths: self.denied_write_paths(),
                    }
                }
            }
            P::WorkspaceWrite { exclude_tmpdir, .. } => P::WorkspaceWrite {
                writable_roots: self.roots(),
                network_access: network,
                exclude_tmpdir: *exclude_tmpdir,
                deny_write_paths: self.denied_write_paths(),
            },
        }
    }

    /// 生效的可写根：绑定的工作区 + 档位声明 + UI 额外根。
    pub fn roots(&self) -> Vec<PathBuf> {
        let mut out: Vec<PathBuf> = Vec::new();
        let push = |p: &PathBuf, out: &mut Vec<PathBuf>| {
            if !out.contains(p) {
                out.push(p.clone());
            }
        };
        if let Some(ws) = &self.workspace {
            push(ws, &mut out);
        }
        for r in self.tier.writable_roots() {
            push(&r, &mut out);
        }
        for r in &self.tightening.extra_writable_roots {
            push(r, &mut out);
        }
        out
    }

    /// 生效的禁写路径（档位 + UI 并集）。
    pub fn denied_write_paths(&self) -> Vec<PathBuf> {
        union_paths(
            &self.tier.deny_write_paths(),
            &self.tightening.deny_write_paths,
        )
    }

    /// 是否执行根包含检查（DangerFullAccess 不检查；未绑定根不检查）。
    pub fn enforces_roots(&self) -> bool {
        !matches!(self.tier, SandboxPolicy::DangerFullAccess)
            && (self.workspace.is_some() || !self.tier.writable_roots().is_empty())
    }

    /// 路径是否落在可写根之内。
    pub fn path_in_writable_roots(&self, path: &Path) -> bool {
        self.roots().iter().any(|root| path_is_within(path, root))
    }

    /// 路径是否命中禁写清单（或其子树）。
    pub fn path_denied_for_write(&self, path: &Path) -> bool {
        self.denied_write_paths()
            .iter()
            .any(|denied| path_is_within(path, denied))
    }

    /// 执行层是否阻断出网（**只由 UI 的 `blockAllNetwork` 决定**，见模块文档）。
    pub fn blocks_egress(&self) -> bool {
        self.tightening.block_all_network
    }

    /// OS 级沙箱（Landlock/Seatbelt profile）是否放开网络。
    pub fn os_network_allowed(&self) -> bool {
        self.tier.has_network_access() && !self.tightening.block_all_network
    }

    /// 命令是否落入「需审批前缀」清单（返回命中的前缀）。
    pub fn approval_prefix_hit(&self, cmd: &str) -> Option<String> {
        let trimmed = cmd.trim();
        self.tightening
            .require_approval_prefixes
            .iter()
            .map(|p| p.trim())
            .filter(|p| !p.is_empty())
            .find(|p| trimmed.starts_with(p))
            .map(str::to_string)
    }

    /// 命令是否使用了被禁用的运行时（返回命中的解释器名）。
    pub fn disabled_runtime_hit(&self, program: &str) -> Option<String> {
        let base = program
            .rsplit_once(std::path::MAIN_SEPARATOR)
            .map(|(_, b)| b)
            .unwrap_or(program)
            .to_ascii_lowercase();
        let base = base.trim_end_matches(".exe");
        self.tightening
            .disabled_runtimes
            .iter()
            .map(|r| r.trim().to_ascii_lowercase())
            .find(|r| {
                !r.is_empty()
                    && (base == *r
                        || base == format!("{r}.exe")
                        || (r == "gitbash" && matches!(base, "bash" | "sh")))
            })
    }
}

/// 路径包含判定（组件级前缀匹配，Windows 大小写不敏感）。
///
/// 两侧都能 `canonicalize` 时走规范路径（消解符号链接/`..`）；否则**两侧**统一退回
/// 词法归一（`/` 与 `\\` 同视、去尾分隔符）。退化的目标是「混合规范/词法路径」
/// ——那会让 `C:\Secrets` 与 `\\?\C:\Secrets` 比不相等，把该拦的放过去。
pub fn path_is_within(child: &Path, parent: &Path) -> bool {
    let key = |p: &Path| -> String {
        let s = p.to_string_lossy().replace('\\', "/");
        let s = s.trim_end_matches('/');
        if cfg!(windows) {
            s.to_ascii_lowercase()
        } else {
            s.to_string()
        }
    };
    let (c, p) = match (std::fs::canonicalize(child), std::fs::canonicalize(parent)) {
        (Ok(c), Ok(p)) => (c, p),
        _ => (child.to_path_buf(), parent.to_path_buf()),
    };
    let (ck, pk) = (key(&c), key(&p));
    if pk.is_empty() {
        return false;
    }
    ck == pk || ck.starts_with(&format!("{pk}/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_is_workspace_write_no_network() {
        let p = SandboxPolicy::default();
        assert!(matches!(
            p,
            SandboxPolicy::WorkspaceWrite {
                network_access: false,
                ..
            }
        ));
        assert!(!p.has_network_access());
        assert!(!p.is_read_only());
    }

    #[test]
    fn test_workspace_with_network() {
        let p = SandboxPolicy::workspace_with_network();
        assert!(p.has_network_access());
        assert!(!p.has_full_disk_write_access());
    }

    #[test]
    fn test_danger_and_readonly() {
        assert!(SandboxPolicy::DangerFullAccess.has_full_disk_write_access());
        assert!(SandboxPolicy::DangerFullAccess.has_network_access());
        assert!(SandboxPolicy::ReadOnly.is_read_only());
        assert!(!SandboxPolicy::ReadOnly.has_network_access());
    }

    #[test]
    fn test_external_sandbox_passthrough() {
        let p = SandboxPolicy::ExternalSandbox {
            network_access: true,
        };
        assert!(p.has_full_disk_write_access());
        assert!(p.has_network_access());
    }

    /// 档位标识 ↔ 还原（`sandbox-policy.json` 的 `execution.tier` 依赖它）。
    #[test]
    fn tier_id_roundtrips() {
        for p in [
            SandboxPolicy::DangerFullAccess,
            SandboxPolicy::ReadOnly,
            SandboxPolicy::default(),
            SandboxPolicy::ExternalSandbox {
                network_access: false,
            },
        ] {
            let id = p.tier_id();
            let back = SandboxPolicy::from_tier_id(id).expect("已知档位必须还原");
            assert_eq!(back.tier_id(), id, "{id} 档位回环失败");
        }
        assert!(
            SandboxPolicy::from_tier_id("nonsense").is_none(),
            "未知档位不得静默回落"
        );
    }

    /// `meet` 只能收紧：网络取与、禁写取并、档位取严。
    #[test]
    fn meet_never_widens() {
        let mode = SandboxPolicy::workspace_with_network();
        let ui = SandboxPolicy::WorkspaceWrite {
            writable_roots: vec![],
            network_access: true,
            exclude_tmpdir: false,
            deny_write_paths: vec![PathBuf::from("/secret")],
        };
        let m = SandboxPolicy::meet(&mode, &ui);
        assert!(m.has_network_access(), "两侧都放开时网络应保持放开");
        assert_eq!(m.deny_write_paths(), vec![PathBuf::from("/secret")]);

        // 模式关网络（agent 档）：UI 说放开也不得放宽
        let tight = SandboxPolicy::meet(&SandboxPolicy::default(), &ui);
        assert!(!tight.has_network_access(), "模式上限禁止出网时不得被放宽");

        // 只读压过写
        let ro = SandboxPolicy::meet(&SandboxPolicy::ReadOnly, &ui);
        assert!(ro.is_read_only());
    }

    /// 可写根交集语义：任一侧未声明（空）取另一侧，两侧都声明时取交集。
    #[test]
    fn meet_intersects_roots() {
        let a = SandboxPolicy::WorkspaceWrite {
            writable_roots: vec![PathBuf::from("/x"), PathBuf::from("/y")],
            network_access: true,
            exclude_tmpdir: false,
            deny_write_paths: vec![],
        };
        let b = SandboxPolicy::WorkspaceWrite {
            writable_roots: vec![PathBuf::from("/y")],
            network_access: true,
            exclude_tmpdir: false,
            deny_write_paths: vec![],
        };
        let m = SandboxPolicy::meet(&a, &b);
        assert_eq!(m.writable_roots(), vec![PathBuf::from("/y")]);
    }

    #[test]
    fn serde_shape_stays_backward_compatible() {
        // modes/*.yaml 里的既有写法（type + network_access）必须继续解析。
        let yaml = "type: workspace-write\nnetwork_access: true\n";
        let p: SandboxPolicy = serde_yaml::from_str(yaml).unwrap();
        assert!(p.has_network_access());
        assert!(p.deny_write_paths().is_empty());
        // 新增字段可写出并读回
        let with_deny = SandboxPolicy::WorkspaceWrite {
            writable_roots: vec![],
            network_access: false,
            exclude_tmpdir: false,
            deny_write_paths: vec![PathBuf::from("/nope")],
        };
        let yaml2 = serde_yaml::to_string(&with_deny).unwrap();
        let back: SandboxPolicy = serde_yaml::from_str(&yaml2).unwrap();
        assert_eq!(back, with_deny);
    }

    /// 路径包含判定：子树命中、兄弟前缀不误命中（`/workspace-evil` 不得算 `/workspace` 之内）。
    #[test]
    fn path_is_within_is_componentwise() {
        let base = std::env::temp_dir().join(format!("mgt-pol-{}", uuid::Uuid::new_v4()));
        let ws = base.join("workspace");
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::create_dir_all(base.join("workspace-evil")).unwrap();
        assert!(path_is_within(&ws.join("src/main.rs"), &ws));
        assert!(path_is_within(&ws, &ws));
        assert!(!path_is_within(&base.join("workspace-evil"), &ws));
        let _ = std::fs::remove_dir_all(&base);
    }

    /// `EffectiveSandboxPolicy`：blockAllNetwork 只影响执行层出网判定，
    /// OS profile 的网络取「档位 ∧ !blockAll」。
    #[test]
    fn effective_policy_network_semantics() {
        let mut eff = EffectiveSandboxPolicy::from_mode(SandboxPolicy::workspace_with_network());
        assert!(!eff.blocks_egress());
        assert!(eff.os_network_allowed());
        eff.tightening.block_all_network = true;
        assert!(eff.blocks_egress(), "UI 开关必须让执行层进入阻断态");
        assert!(!eff.os_network_allowed());
        // 归一后的单一 SandboxPolicy 必须带上禁写路径与收紧后的网络
        let folded = eff.sandbox_policy();
        assert!(!folded.has_network_access());
    }

    /// 归一形态把 UI 禁写路径并进同一个 SandboxPolicy（供 OS 沙箱构造）。
    #[test]
    fn effective_policy_folds_ui_tightening_into_single_policy() {
        let eff = EffectiveSandboxPolicy {
            tier: SandboxPolicy::WorkspaceWrite {
                writable_roots: vec![],
                network_access: true,
                exclude_tmpdir: false,
                deny_write_paths: vec![PathBuf::from("/builtin-deny")],
            },
            tightening: SandboxTightening {
                block_all_network: true,
                deny_write_paths: vec![PathBuf::from("/custom-deny")],
                extra_writable_roots: vec![PathBuf::from("/extra")],
                require_approval_prefixes: vec![],
                disabled_runtimes: vec![],
            },
            workspace: Some(PathBuf::from("/ws")),
            mode_tracked: false,
        };
        let folded = eff.sandbox_policy();
        assert_eq!(
            folded.deny_write_paths(),
            vec![
                PathBuf::from("/builtin-deny"),
                PathBuf::from("/custom-deny")
            ]
        );
        assert!(folded.writable_roots().contains(&PathBuf::from("/extra")));
        assert!(folded.writable_roots().contains(&PathBuf::from("/ws")));
        assert!(!folded.has_network_access());
    }

    /// 未绑定工作区时不做根包含检查（进程级回退形态不得误伤多根会话）。
    #[test]
    fn roots_check_off_until_bound() {
        let unbound = EffectiveSandboxPolicy::permissive();
        assert!(!unbound.enforces_roots());
        assert!(unbound.roots().is_empty());
        let bound = unbound.clone().with_workspace(Path::new("/ws"));
        assert!(bound.enforces_roots());
        assert_eq!(bound.roots(), vec![PathBuf::from("/ws")]);
        // DangerFullAccess 永远不做根检查
        let danger = EffectiveSandboxPolicy::from_mode(SandboxPolicy::DangerFullAccess)
            .with_workspace(Path::new("/ws"));
        assert!(!danger.enforces_roots(), "全放开档位不得做根包含检查");
    }

    /// 审批前缀 / 被禁运行时：命中即返回，未配置不得误报。
    #[test]
    fn tightening_prefix_and_runtime_matchers() {
        let eff = EffectiveSandboxPolicy {
            tier: SandboxPolicy::default(),
            tightening: SandboxTightening {
                block_all_network: false,
                deny_write_paths: vec![],
                extra_writable_roots: vec![],
                require_approval_prefixes: vec!["npm publish".into()],
                disabled_runtimes: vec!["python".into()],
            },
            workspace: None,
            mode_tracked: false,
        };
        assert_eq!(
            eff.approval_prefix_hit("npm publish --tag next").as_deref(),
            Some("npm publish")
        );
        assert_eq!(
            eff.disabled_runtime_hit("python"),
            Some("python".to_string())
        );
        assert_eq!(
            eff.disabled_runtime_hit("Python.EXE"),
            Some("python".to_string()),
            "运行时名大小写/后缀须归一"
        );
        assert_eq!(eff.disabled_runtime_hit("node"), None);
        assert_eq!(eff.approval_prefix_hit("npm install"), None);
    }
}
