//! 统一媒体工作流契约（media workflow）：节点契约 + DAG 校验 + 断点续跑 + 运行证据门禁 + 超分通道。
//!
//! PRD：`docs/prd/2026-11-17-media-workflow-pipeline.md`（F1/F5/F8）。三条硬约束在这里
//! 成为类型与函数，而不是交付话术：
//!
//! - **契约**（F1 规则 1）：输入 schema → 动作 → 输出 schema → 失败分支；连线时校验
//!   上一跳输出覆盖下一跳必需输入，不满足即拒（AC-02）；
//! - **DAG 禁环 + 拓扑执行序**（Kahn 算法，有环报出环内节点）；失败三级（F1 规则 4）：
//!   重试 N → 降级 → 人工接管，三级至少要有降级或人工接管一条出路；
//! - **幂等断点续跑**（F1 规则 5 / AC-04）：已成功节点恢复时跳过，重跑数 = 0；
//! - **运行报告证据门禁**（F8）：动作类节点（run/start/launch/exec/download/stop 语义）
//!   成功路径必须带外部副作用证据 token——回读不能证明进程真起来（对齐
//!   `scripts/check_action_evidence` 门禁）；
//! - **超分三档显式通道**（F5）：真超分 / AI 放大 / 插值放大，无 GPU 必须落插值档并
//!   100% 标注「插值放大，非超分」；验收不靠目测，靠 ffprobe + Laplacian 方差 + 音轨 +
//!   体积膨胀倍数（AC-08/AC-09）。
//!
//! 边界：画布是编排层不是第五个执行引擎（F1 规则 6）——节点动作调用既有工具面
//! （screenplay_tool / video_gen / ffmpeg / realesrgan / asset_index / psd_layerize），
//! 本模块只做契约、校验、调度序与证据台账，不实现任何媒体处理本身。
use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// 动作语义 class_type 前缀（对齐 `scripts/check_action_evidence` 的动作类清单）。
pub const ACTION_EVIDENCE_CLASS_TYPES: [&str; 6] =
    ["run", "start", "launch", "exec", "download", "stop"];

/// 判断 class_type 是否动作语义（成功路径必须带外部副作用证据 token）。
///
/// 形如 `exec.render` 的点分入口按前缀归入动作语义；`screenplay.export` 这类纯产出
/// 动作不在此列（其成功证据是产物 sha256 本身）。
pub fn requires_action_evidence(class_type: &str) -> bool {
    ACTION_EVIDENCE_CLASS_TYPES.iter().any(|prefix| {
        class_type == *prefix
            || class_type
                .strip_prefix(prefix)
                .is_some_and(|rest| rest.starts_with('.'))
    })
}

/// 节点契约（PRD F1 规则 1）：输入 schema → 动作 → 输出 schema → 失败分支。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeContract {
    pub id: String,
    /// 动作：既有工具面的一个入口（如 `screenplay.export`、`ffmpeg.render`、`exec.render`）。
    pub class_type: String,
    /// 必需输入：字段名 → 是否必需。
    #[serde(default)]
    pub inputs: BTreeMap<String, bool>,
    /// 产出字段声明（连线覆盖校验的来源）。
    #[serde(default)]
    pub outputs: BTreeSet<String>,
    /// 失败分支（一级重试 → 二级降级 → 三级人工接管）。
    pub failure: FailurePolicy,
}

impl NodeContract {
    /// 便捷构造：无输入产出、失败分支走人工接管的最小契约。
    pub fn leaf(id: impl Into<String>, class_type: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            class_type: class_type.into(),
            inputs: BTreeMap::new(),
            outputs: BTreeSet::new(),
            failure: FailurePolicy::manual_only(),
        }
    }
}

/// 失败分支（PRD F1 规则 4）：重试 N → 降级 → 人工接管。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FailurePolicy {
    /// 一级：重试次数（0 表示不重试，直接进降级）。
    pub max_retries: u32,
    /// 二级：降级通道的 class_type（如额度耗尽走「最小可交付」出口）。
    pub fallback_class_type: Option<String>,
    /// 三级：人工接管队列。
    pub manual_takeover: bool,
}

impl FailurePolicy {
    /// 失败分支齐备：降级与人工接管至少要有一条出路。
    pub fn has_escape(&self) -> bool {
        self.fallback_class_type.is_some() || self.manual_takeover
    }

    /// 只保留人工接管的最小失败分支（其余出口待补）。
    pub fn manual_only() -> Self {
        Self { max_retries: 0, fallback_class_type: None, manual_takeover: true }
    }
}

/// 有向边：from 的产出接 to 的输入。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Edge {
    pub from: String,
    pub to: String,
}

/// 图校验失败原因（AC-02：拒绝执行并精确定位到节点/连线/字段，0 静默失败）。
#[derive(Debug, Error, PartialEq)]
pub enum GraphError {
    #[error("边引用了不存在的节点：{0}")]
    UnknownNode(String),
    #[error("节点 id 重复：{0}")]
    DuplicateNodeId(String),
    #[error("class_type {0} 无执行器（缺依赖或未注册），节点应置不可用态")]
    UnregisteredExecutor(String),
    #[error("节点 {0} 缺失败分支：重试后既无降级也无人工接管")]
    MissingFailureBranch(String),
    #[error("节点 {from} 的输出缺节点 {to} 必需字段 {field}")]
    UncoveredInput {
        from: String,
        to: String,
        field: String,
    },
    #[error("工作流存在环，环内节点：{0}")]
    Cycle(String),
}

/// 图校验（AC-02）：未知节点 / 重复 id / 执行器注册 / 失败分支 / schema 覆盖 / 禁环。
/// 全部通过时返回拓扑执行序（Kahn 稳定序，id 字典序入队）。
///
/// `known_class_types` 是执行器注册表（既有工具面的入口清单）；未注册的 class_type
/// 按契约置不可用态而非静默执行。
pub fn validate_graph(
    nodes: &[NodeContract],
    edges: &[Edge],
    known_class_types: &BTreeSet<String>,
) -> Result<Vec<String>, GraphError> {
    let mut seen_ids = BTreeSet::new();
    for node in nodes {
        if !seen_ids.insert(node.id.as_str()) {
            return Err(GraphError::DuplicateNodeId(node.id.clone()));
        }
    }
    let by_id: BTreeMap<&str, &NodeContract> =
        nodes.iter().map(|node| (node.id.as_str(), node)).collect();
    for edge in edges {
        if !by_id.contains_key(edge.from.as_str()) {
            return Err(GraphError::UnknownNode(edge.from.clone()));
        }
        if !by_id.contains_key(edge.to.as_str()) {
            return Err(GraphError::UnknownNode(edge.to.clone()));
        }
    }
    for node in nodes {
        if !known_class_types.contains(&node.class_type) {
            return Err(GraphError::UnregisteredExecutor(node.class_type.clone()));
        }
        if !node.failure.has_escape() {
            return Err(GraphError::MissingFailureBranch(node.id.clone()));
        }
    }
    // schema 覆盖：to 的每个必需输入必须被 from 的产出声明覆盖（PRD F1 规则 1）。
    for edge in edges {
        let from = by_id[edge.from.as_str()];
        let to = by_id[edge.to.as_str()];
        for (field, required) in &to.inputs {
            if *required && !from.outputs.contains(field) {
                return Err(GraphError::UncoveredInput {
                    from: edge.from.clone(),
                    to: edge.to.clone(),
                    field: field.clone(),
                });
            }
        }
    }
    execution_order(nodes, edges)
}

/// 拓扑执行序（Kahn）；有环时报出环内一个节点。
pub fn execution_order(nodes: &[NodeContract], edges: &[Edge]) -> Result<Vec<String>, GraphError> {
    let index: BTreeMap<&str, usize> =
        nodes.iter().enumerate().map(|(idx, node)| (node.id.as_str(), idx)).collect();
    let mut indegree = vec![0usize; nodes.len()];
    let mut adjacency: Vec<Vec<usize>> = vec![Vec::new(); nodes.len()];
    for edge in edges {
        let from = index[edge.from.as_str()];
        let to = index[edge.to.as_str()];
        adjacency[from].push(to);
        indegree[to] += 1;
    }
    let mut ready: VecDeque<usize> =
        (0..nodes.len()).filter(|&idx| indegree[idx] == 0).collect();
    let mut order = Vec::with_capacity(nodes.len());
    while let Some(idx) = ready.pop_front() {
        order.push(idx);
        for &next in &adjacency[idx] {
            indegree[next] -= 1;
            if indegree[next] == 0 {
                ready.push_back(next);
            }
        }
    }
    if order.len() != nodes.len() {
        let placed: BTreeSet<usize> = order.iter().copied().collect();
        let stuck = nodes
            .iter()
            .enumerate()
            .find(|(idx, _)| !placed.contains(idx))
            .map(|(_, node)| node.id.clone())
            .unwrap_or_default();
        return Err(GraphError::Cycle(stuck));
    }
    Ok(order.into_iter().map(|idx| nodes[idx].id.clone()).collect())
}

/// 节点运行态（AC-03 失败分支迁移 / AC-04 断点落盘的载体）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum NodeStatus {
    Pending,
    /// 成功必须落外部证据：动作类节点证据 token 缺失会在运行报告门禁判红。
    Succeeded {
        evidence_token: Option<String>,
        artifact_sha256: Option<String>,
    },
    /// 失败于第 N 次尝试（含重试计数）。
    Failed { attempt: u32 },
    /// 降级完成：记录实际走的降级通道。
    Degraded { via_class_type: String },
    /// 人工接管队列。
    ManualTakeover,
}

/// 一次运行：契约 + 各节点状态（断点落盘的最小载体，同输入重跑不产生新副作用）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkflowRun {
    pub run_id: String,
    pub nodes: Vec<NodeContract>,
    pub states: BTreeMap<String, NodeStatus>,
}

impl WorkflowRun {
    pub fn new(run_id: impl Into<String>, nodes: Vec<NodeContract>) -> Self {
        let states =
            nodes.iter().map(|node| (node.id.clone(), NodeStatus::Pending)).collect();
        Self { run_id: run_id.into(), nodes, states }
    }

    /// 断点续跑（AC-04）：按拓扑序返回仍需执行的节点；已成功节点不重跑（重跑数 = 0）。
    pub fn resume_plan(&self, order: &[String]) -> Vec<String> {
        order
            .iter()
            .filter(|id| !matches!(self.states.get(*id), Some(NodeStatus::Succeeded { .. })))
            .cloned()
            .collect()
    }

    pub fn record_success(
        &mut self,
        node_id: &str,
        evidence_token: Option<String>,
        artifact_sha256: Option<String>,
    ) {
        self.states.insert(
            node_id.to_owned(),
            NodeStatus::Succeeded { evidence_token, artifact_sha256 },
        );
    }

    pub fn record_failure(&mut self, node_id: &str, attempt: u32) {
        self.states.insert(node_id.to_owned(), NodeStatus::Failed { attempt });
    }

    pub fn record_degraded(&mut self, node_id: &str, via_class_type: String) {
        self.states
            .insert(node_id.to_owned(), NodeStatus::Degraded { via_class_type });
    }

    pub fn record_manual_takeover(&mut self, node_id: &str) {
        self.states.insert(node_id.to_owned(), NodeStatus::ManualTakeover);
    }
}

/// 运行报告单行（PRD F8）：编号|动作|状态|证据 token|产物 SHA|耗时。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReportRow {
    pub node_id: String,
    pub class_type: String,
    pub status: NodeStatus,
    pub evidence_token: Option<String>,
    pub artifact_sha256: Option<String>,
    pub elapsed_ms: u64,
}

/// 运行报告（PRD F8：落盘可回看，运行历史进项目；动作节点证据门禁在此判定）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunReport {
    pub run_id: String,
    pub rows: Vec<ReportRow>,
}

/// 运行报告门禁失败（对齐 `check_action_evidence`：成功路径必须带外部副作用证据）。
#[derive(Debug, Error, PartialEq)]
pub enum EvidenceGap {
    #[error("动作节点 {0} 成功路径缺外部副作用证据 token（回读不能证明进程真起来）")]
    MissingActionEvidence(String),
}

impl RunReport {
    /// 从运行态汇总报告行；耗时缺失按 0 记（不影响证据判定）。
    pub fn collect(run: &WorkflowRun, elapsed_ms: &BTreeMap<String, u64>) -> Self {
        let rows = run
            .nodes
            .iter()
            .map(|node| {
                let status =
                    run.states.get(&node.id).cloned().unwrap_or(NodeStatus::Pending);
                let (evidence_token, artifact_sha256) = match &status {
                    NodeStatus::Succeeded { evidence_token, artifact_sha256 } => {
                        (evidence_token.clone(), artifact_sha256.clone())
                    }
                    _ => (None, None),
                };
                ReportRow {
                    node_id: node.id.clone(),
                    class_type: node.class_type.clone(),
                    status,
                    evidence_token,
                    artifact_sha256,
                    elapsed_ms: elapsed_ms.get(&node.id).copied().unwrap_or(0),
                }
            })
            .collect();
        Self { run_id: run.run_id.clone(), rows }
    }

    /// 运行报告门禁：动作类节点成功路径必须带外部副作用证据 token。
    pub fn is_acceptable(&self) -> Result<(), EvidenceGap> {
        for row in &self.rows {
            if matches!(row.status, NodeStatus::Succeeded { .. })
                && requires_action_evidence(&row.class_type)
                && row.evidence_token.is_none()
            {
                return Err(EvidenceGap::MissingActionEvidence(row.node_id.clone()));
            }
        }
        Ok(())
    }
}

/// 插值档诚实标注（PRD F5 规则 2）：无 GPU 落插值档时，产物与交付话术 100% 覆盖此标注。
pub const INTERPOLATION_LABEL: &str = "插值放大，非超分";

/// 丢帧/变时长判定容差（秒）：ffprobe 读数在容差内视为一致（AC-08：丢帧/变时长 = 0）。
pub const DURATION_DRIFT_TOLERANCE_SEC: f64 = 0.05;

/// 超分三档显式通道（PRD F5 规则 1）：选择必须显式，交付必须带通道自身的诚实标签。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum UpscaleChannel {
    /// 真超分：Real-ESRGAN ncnn-vulkan（本机 Vulkan GPU）。
    RealEsrganNcnnVulkan,
    /// AI 放大节点：ComfyUI Upscale（本机 GPU + ComfyUI）。
    ComfyUpscale,
    /// 插值放大：ffmpeg lanczos+unsharp，只能救压缩糊不能造细节。
    LanczosInterpolation,
}

impl UpscaleChannel {
    /// 通道路由：真超分与 ComfyUI 放大都要 Vulkan GPU；无 GPU **必须**落插值档（AC-09）。
    pub fn route(vulkan_gpu: bool, realesrgan_available: bool, comfy_available: bool) -> Self {
        if vulkan_gpu && realesrgan_available {
            Self::RealEsrganNcnnVulkan
        } else if vulkan_gpu && comfy_available {
            Self::ComfyUpscale
        } else {
            Self::LanczosInterpolation
        }
    }

    /// 通道自身的诚实标签（交付话术以此为准，不许把插值包装成超分）。
    pub fn honest_label(self) -> &'static str {
        match self {
            Self::RealEsrganNcnnVulkan => "真超分：Real-ESRGAN（本机 Vulkan GPU）",
            Self::ComfyUpscale => "AI 放大：ComfyUI Upscale（本机 GPU）",
            Self::LanczosInterpolation => INTERPOLATION_LABEL,
        }
    }

    pub fn is_interpolation(self) -> bool {
        matches!(self, Self::LanczosInterpolation)
    }
}

/// 超分验收失败原因（AC-08/AC-09 口径，逐项核对，任何一项不符即失败）。
#[derive(Debug, Error, PartialEq)]
pub enum UpscaleDefect {
    #[error("分辨率不符：期望 {expected_width}x{expected_height}，实测 {actual_width}x{actual_height}")]
    ResolutionMismatch {
        expected_width: u32,
        expected_height: u32,
        actual_width: u32,
        actual_height: u32,
    },
    #[error("丢帧或变时长：超分前后帧率/时长读数不一致（容差 {tolerance_sec} 秒）")]
    FrameLossOrDurationDrift { tolerance_sec: f64 },
    #[error("清晰度未上升：同帧 Laplacian 方差未升高（源 {src} → 产物 {dst}）")]
    SharpnessNotImproved { src: f64, dst: f64 },
    #[error("音轨丢失：源带音轨但产物未保留（帧序列路线需显式 map）")]
    AudioLost,
    #[error("插值档未标注「{0}」——标注覆盖率必须 100%")]
    InterpolationUnlabeled(&'static str),
}

/// 超分验收量具（PRD F5 规则 3）：ffprobe 三件套 + Laplacian 方差 + 音轨 + 体积 + 标注覆盖。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UpscaleAcceptance {
    pub channel: UpscaleChannel,
    pub scale: u32,
    pub src_width: u32,
    pub src_height: u32,
    pub actual_width: u32,
    pub actual_height: u32,
    pub src_fps: f64,
    pub actual_fps: f64,
    pub src_duration_sec: f64,
    pub actual_duration_sec: f64,
    /// 源同帧 Laplacian 方差。
    pub laplacian_src: f64,
    /// 产物同帧 Laplacian 方差（应上升，AC-08）。
    pub laplacian_dst: f64,
    /// 有参考帧时的 SSIM；无参考留 None，不编造。
    pub ssim: Option<f64>,
    pub src_has_audio: bool,
    pub audio_kept: bool,
    pub src_size_bytes: u64,
    pub actual_size_bytes: u64,
    /// 插值档产物与话术是否已标注（AC-09：100% 覆盖）。
    pub interpolation_labeled: bool,
}

impl UpscaleAcceptance {
    /// 体积膨胀倍数（如实报告，不评价好坏）。
    pub fn size_inflation(&self) -> f64 {
        if self.src_size_bytes == 0 {
            return 1.0;
        }
        self.actual_size_bytes as f64 / self.src_size_bytes as f64
    }

    /// 验收判定：逐项核对 ffprobe 三件套、Laplacian、音轨与插值标注。
    pub fn verdict(&self) -> Result<(), UpscaleDefect> {
        let (expected_w, expected_h) = (self.src_width * self.scale, self.src_height * self.scale);
        if self.actual_width != expected_w || self.actual_height != expected_h {
            return Err(UpscaleDefect::ResolutionMismatch {
                expected_width: expected_w,
                expected_height: expected_h,
                actual_width: self.actual_width,
                actual_height: self.actual_height,
            });
        }
        let fps_match = (self.src_fps - self.actual_fps).abs() <= f64::EPSILON;
        let duration_match = (self.src_duration_sec - self.actual_duration_sec).abs()
            <= DURATION_DRIFT_TOLERANCE_SEC;
        if !fps_match || !duration_match {
            return Err(UpscaleDefect::FrameLossOrDurationDrift {
                tolerance_sec: DURATION_DRIFT_TOLERANCE_SEC,
            });
        }
        if self.laplacian_dst <= self.laplacian_src {
            return Err(UpscaleDefect::SharpnessNotImproved {
                src: self.laplacian_src,
                dst: self.laplacian_dst,
            });
        }
        if self.src_has_audio && !self.audio_kept {
            return Err(UpscaleDefect::AudioLost);
        }
        if self.channel.is_interpolation() && !self.interpolation_labeled {
            return Err(UpscaleDefect::InterpolationUnlabeled(INTERPOLATION_LABEL));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contract(id: &str, class_type: &str, inputs: &[(&str, bool)], outputs: &[&str]) -> NodeContract {
        NodeContract {
            id: id.to_owned(),
            class_type: class_type.to_owned(),
            inputs: inputs
                .iter()
                .map(|(field, required)| ((*field).to_owned(), *required))
                .collect(),
            outputs: outputs.iter().map(|field| (*field).to_owned()).collect(),
            failure: FailurePolicy::manual_only(),
        }
    }

    fn known(class_types: &[&str]) -> BTreeSet<String> {
        class_types.iter().map(|ct| (*ct).to_owned()).collect()
    }

    #[test]
    fn action_evidence_semantics() {
        assert!(requires_action_evidence("run"));
        assert!(requires_action_evidence("exec.render"));
        assert!(requires_action_evidence("download.model"));
        assert!(!requires_action_evidence("screenplay.export"));
        assert!(!requires_action_evidence("executive"));
    }

    #[test]
    fn chain_validates_and_orders() {
        let nodes = vec![
            contract("b", "prompt.build", &[("script", true)], &["prompt"]),
            contract("a", "screenplay.export", &[], &["script"]),
            contract("c", "ffmpeg.render", &[("prompt", true)], &["clip"]),
        ];
        let edges = vec![
            Edge { from: "a".into(), to: "b".into() },
            Edge { from: "b".into(), to: "c".into() },
        ];
        let known_types = known(&["screenplay.export", "prompt.build", "ffmpeg.render"]);
        assert_eq!(
            validate_graph(&nodes, &edges, &known_types),
            Ok(vec!["a".to_owned(), "b".to_owned(), "c".to_owned()])
        );
    }

    #[test]
    fn cycle_is_rejected_with_node_name() {
        let nodes = vec![
            contract("a", "exec.render", &[], &["x"]),
            contract("b", "run.model", &[("x", true)], &["y"]),
        ];
        let edges = vec![
            Edge { from: "a".into(), to: "b".into() },
            Edge { from: "b".into(), to: "a".into() },
        ];
        let known_types = known(&["exec.render", "run.model"]);
        assert!(matches!(
            validate_graph(&nodes, &edges, &known_types),
            Err(GraphError::Cycle(_))
        ));
    }

    #[test]
    fn uncovered_input_and_missing_branch_are_rejected() {
        // b 需要 `script`，a 不产出 → 标红具体连线/字段（AC-02）。
        let nodes = vec![
            contract("a", "screenplay.export", &[], &["beats"]),
            contract("b", "prompt.build", &[("script", true)], &[]),
        ];
        let edges = vec![Edge { from: "a".into(), to: "b".into() }];
        let known_types = known(&["screenplay.export", "prompt.build"]);
        assert_eq!(
            validate_graph(&nodes, &edges, &known_types),
            Err(GraphError::UncoveredInput {
                from: "a".to_owned(),
                to: "b".to_owned(),
                field: "script".to_owned()
            })
        );

        // 无降级也无人工接管 = 缺失败分支。
        let mut bare = contract("solo", "ffmpeg.render", &[], &[]);
        bare.failure = FailurePolicy { max_retries: 2, fallback_class_type: None, manual_takeover: false };
        assert_eq!(
            validate_graph(&[bare], &[], &known(&["ffmpeg.render"])),
            Err(GraphError::MissingFailureBranch("solo".to_owned()))
        );
    }

    #[test]
    fn unregistered_executor_is_rejected() {
        let nodes = vec![contract("x", "realesrgan.upscale", &[], &[])];
        assert!(matches!(
            validate_graph(&nodes, &[], &known(&["ffmpeg.render"])),
            Err(GraphError::UnregisteredExecutor(_))
        ));
    }

    #[test]
    fn resume_plan_skips_succeeded_nodes() {
        let nodes = vec![
            contract("a", "screenplay.export", &[], &["script"]),
            contract("b", "prompt.build", &[("script", true)], &["prompt"]),
        ];
        let mut run = WorkflowRun::new("run-1", nodes);
        run.record_success("a", None, Some("deadbeef".to_owned()));
        run.record_failure("b", 2);
        let plan = run.resume_plan(&["a".to_owned(), "b".to_owned()]);
        assert_eq!(plan, vec!["b".to_owned()]);
    }

    #[test]
    fn report_gate_requires_action_evidence() {
        let mut run = WorkflowRun::new(
            "run-2",
            vec![contract("gen", "run.model", &[], &["clip"]), contract("cut", "ffmpeg.render", &[("clip", true)], &[])],
        );
        run.record_success("gen", None, Some("aa".to_owned()));
        run.record_success("cut", Some("evidence-1".to_owned()), Some("bb".to_owned()));
        let report = RunReport::collect(&run, &BTreeMap::new());
        assert_eq!(
            report.is_acceptable(),
            Err(EvidenceGap::MissingActionEvidence("gen".to_owned()))
        );

        run.record_success("gen", Some("evidence-2".to_owned()), Some("aa".to_owned()));
        let report = RunReport::collect(&run, &BTreeMap::new());
        assert_eq!(report.is_acceptable(), Ok(()));
    }

    #[test]
    fn upscale_routes_interpolation_without_gpu() {
        assert_eq!(
            UpscaleChannel::route(false, true, true),
            UpscaleChannel::LanczosInterpolation
        );
        assert_eq!(
            UpscaleChannel::route(true, true, false),
            UpscaleChannel::RealEsrganNcnnVulkan
        );
        assert_eq!(
            UpscaleChannel::route(true, false, true),
            UpscaleChannel::ComfyUpscale
        );
    }

    #[test]
    fn upscale_verdict_checks_all_gates() {
        let base = UpscaleAcceptance {
            channel: UpscaleChannel::LanczosInterpolation,
            scale: 2,
            src_width: 1280,
            src_height: 720,
            actual_width: 2560,
            actual_height: 1440,
            src_fps: 30.0,
            actual_fps: 30.0,
            src_duration_sec: 10.0,
            actual_duration_sec: 10.0,
            laplacian_src: 100.0,
            laplacian_dst: 120.0,
            ssim: None,
            src_has_audio: true,
            audio_kept: true,
            src_size_bytes: 1_000,
            actual_size_bytes: 2_500,
            interpolation_labeled: true,
        };
        assert_eq!(base.verdict(), Ok(()));
        assert!((base.size_inflation() - 2.5).abs() < 1e-9);

        // 插值档未标注 → 判红（AC-09：100% 覆盖）。
        let mut unlabeled = base.clone();
        unlabeled.interpolation_labeled = false;
        assert_eq!(
            unlabeled.verdict(),
            Err(UpscaleDefect::InterpolationUnlabeled(INTERPOLATION_LABEL))
        );

        // 分辨率不符。
        let mut wrong_res = base.clone();
        wrong_res.actual_width = 1920;
        assert!(matches!(
            wrong_res.verdict(),
            Err(UpscaleDefect::ResolutionMismatch { .. })
        ));

        // 变时长。
        let mut drifted = base.clone();
        drifted.actual_duration_sec = 10.2;
        assert!(matches!(
            drifted.verdict(),
            Err(UpscaleDefect::FrameLossOrDurationDrift { .. })
        ));

        // Laplacian 未上升。
        let mut blurry = base.clone();
        blurry.laplacian_dst = 90.0;
        assert!(matches!(
            blurry.verdict(),
            Err(UpscaleDefect::SharpnessNotImproved { .. })
        ));

        // 音轨丢失。
        let mut silent = base;
        silent.audio_kept = false;
        assert_eq!(silent.verdict(), Err(UpscaleDefect::AudioLost));
    }

    #[test]
    fn interpolation_is_honestly_labeled() {
        assert_eq!(
            UpscaleChannel::LanczosInterpolation.honest_label(),
            "插值放大，非超分"
        );
        assert!(UpscaleChannel::LanczosInterpolation.is_interpolation());
        assert!(!UpscaleChannel::RealEsrganNcnnVulkan.is_interpolation());
    }
}
