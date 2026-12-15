//! Marguerite 统一能力注册表
//!
//! 这是产品的「能力清单」唯一来源。TUI 与原生桌面 GUI 都从这里渲染能力树，
//! 因此 Marguerite 的能力叙事在 Rust 中只定义一次，且严格是 标准 AI 助手
//! 扁平工具列表的超集。
//!
//! 分级：
//! - `Baseline`：与 标准 AI 助手 等价的基线能力
//! - `Enhanced`：在其之上做了实质改进
//! - `Exclusive`：标准 AI 助手 中不存在的能力

use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

use super::CapabilityId;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CapabilityTier {
    Baseline,
    Enhanced,
    Exclusive,
}

impl CapabilityTier {
    pub fn label(&self) -> &'static str {
        match self {
            CapabilityTier::Baseline => "基线",
            CapabilityTier::Enhanced => "增强",
            CapabilityTier::Exclusive => "独家",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CapabilityGroup {
    CoreLoop,
    Orchestration,
    Tooling,
    Knowledge,
    Security,
    Automation,
    Multimodal,
    Research,
    Governance,
    Resilience,
    Model,
    Memory,
}

impl CapabilityGroup {
    pub fn label(&self) -> &'static str {
        match self {
            CapabilityGroup::CoreLoop => "核心编码循环",
            CapabilityGroup::Orchestration => "编排与协作",
            CapabilityGroup::Tooling => "工具集",
            CapabilityGroup::Knowledge => "知识与检索",
            CapabilityGroup::Security => "安全与沙箱",
            CapabilityGroup::Automation => "自动化与 RPA",
            CapabilityGroup::Multimodal => "多模态",
            CapabilityGroup::Research => "研究管线",
            CapabilityGroup::Governance => "治理与门禁",
            CapabilityGroup::Resilience => "韧性与恢复",
            CapabilityGroup::Model => "模型与后端",
            CapabilityGroup::Memory => "记忆系统",
        }
    }
}

/// 能力成熟度（机器可校验「叙事 vs 真货」）。
///
/// - `Real`：已实装且测试守护（✅）
/// - `Partial`：框架/核心实装但含桩或依赖运行环境（🟡）
/// - `Narrative`：纯叙事，依赖重型原生或 LLM 后端，当前零实现（⚪）
///
/// 派生 `is_implemented()` = `maturity != Narrative`，根除「宣称未落地」。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CapabilityMaturity {
    Real,
    Partial,
    Narrative,
}

impl CapabilityMaturity {
    pub fn label(&self) -> &'static str {
        match self {
            CapabilityMaturity::Real => "已实装",
            CapabilityMaturity::Partial => "部分实装",
            CapabilityMaturity::Narrative => "纯叙事",
        }
    }
    /// 是否为真实落地（非纯叙事）
    pub fn is_implemented(&self) -> bool {
        !matches!(self, CapabilityMaturity::Narrative)
    }
}

/// 一项能力。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Capability {
    pub id: CapabilityId,
    pub name: String,
    pub group: CapabilityGroup,
    pub tier: CapabilityTier,
    /// 成熟度：机器校验「叙事 vs 真货」
    #[serde(default = "default_maturity")]
    pub maturity: CapabilityMaturity,
    pub description: String,
    /// 取代的外部项目能力（用于追溯整合来源）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supersedes: Option<String>,
}

fn default_maturity() -> CapabilityMaturity {
    CapabilityMaturity::Narrative
}

/// 全量能力清单（超集）。标准 AI 助手 仅覆盖 `CoreLoop` + 部分 `Tooling(Baseline)`。
fn build_capabilities() -> Vec<Capability> {
    use CapabilityMaturity::*;
    macro_rules! cap {
        ($id:expr, $name:expr, $group:expr, $tier:expr, $desc:expr, $mat:expr) => {
            Capability {
                id: CapabilityId($id.to_string()),
                name: $name.to_string(),
                group: $group,
                tier: $tier,
                maturity: $mat,
                description: $desc.to_string(),
                supersedes: None,
            }
        };
        ($id:expr, $name:expr, $group:expr, $tier:expr, $desc:expr, $mat:expr, $from:expr) => {
            Capability {
                id: CapabilityId($id.to_string()),
                name: $name.to_string(),
                group: $group,
                tier: $tier,
                maturity: $mat,
                description: $desc.to_string(),
                supersedes: Some($from.to_string()),
            }
        };
    }

    vec![
        // ── 核心编码循环（基线 + 增强）──
        cap!("core.chat", "自然语言编码对话", CapabilityGroup::CoreLoop, CapabilityTier::Baseline, "用对话完成读/写/重构/调试，等价 标准 AI 助手 的编辑循环", Real),
        cap!("core.tool_cycle", "工具驱动循环", CapabilityGroup::CoreLoop, CapabilityTier::Enhanced, "Agent 自主调用工具并基于结果迭代，带自检与回退", Real, "nexustar agent_runtime"),
        cap!("core.diff", "结构化差异预览", CapabilityGroup::CoreLoop, CapabilityTier::Enhanced, "行级 diff 预览（diff_lines LCS）+ apply_patch 统一 diff 接受（hunk 应用）", Real),
        cap!("core.apply", "安全应用改动", CapabilityGroup::CoreLoop, CapabilityTier::Enhanced, "改动经护栏校验后才落盘，等价但不止于 Cursor 的 apply", Real),

        // ── 编排与协作（独家，超越项）──
        cap!("orch.dual_leader", "MAX 双带队", CapabilityGroup::Orchestration, CapabilityTier::Exclusive, "规划(Flash)与执行(Pro)双轨分离，顺序两阶段执行（dual_leader_specs/AgentMode::DualLeader，planner 先 executor 后）", Real, "nexustar max_orchestrator"),
        cap!("orch.expert_team", "专家团队", CapabilityGroup::Orchestration, CapabilityTier::Exclusive, "角色专精子 Agent 按 spawn 模型协作，真实并行执行 + lead 综合（agent::team::Team 原语）", Real, "nexustar expert_team_orchestrator"),
        cap!("orch.cluster", "集群调度", CapabilityGroup::Orchestration, CapabilityTier::Exclusive, "fan-out 多 Worker 并行 spawn + 聚合（cluster_specs/dispatch Cluster 分支；非完整 allocator）", Real, "nexustar cluster/allocator"),
        cap!("orch.swarm", "swarm 有向无环图", CapabilityGroup::Orchestration, CapabilityTier::Exclusive, "DAG 依赖驱动并行执行（dispatch_bloom_swarm + orchestration/dag.rs，含拓扑/环检测单测）+ Bloom 蜂群计划生成器", Real),

        // ── 工具集（46 工具原生实现，统一 ToolExecutor）──
        cap!("tool.exec", "命令执行", CapabilityGroup::Tooling, CapabilityTier::Baseline, "在 OS 沙箱内执行 shell 命令", Real, "nexustar tools/exec"),
        cap!("tool.file", "文件读写", CapabilityGroup::Tooling, CapabilityTier::Baseline, "读/写/搜索/批量重命名", Real, "nexustar tools/file"),
        cap!("tool.terminal", "终端操控", CapabilityGroup::Tooling, CapabilityTier::Enhanced, "原生终端会话管理：行模式命令执行器（ANSI 安全剥离）+ Windows ConPTY 交互式（彩色/TUI/光标，vt100 渲染）；行模式跨平台，PTY 限 Windows 10 1809+", Real, "nexustar tools/terminal"),
        cap!("tool.browser", "浏览器自动化", CapabilityGroup::Tooling, CapabilityTier::Enhanced, "页面导航/截图/抽取（CdpSession：CDP 客户端 connect/navigate/evaluate/screenshot_png/a11y_nodes，需本机 Chromium 远程调试端）", Real, "nexustar tools/browser"),
        cap!("tool.git", "版本控制", CapabilityGroup::Tooling, CapabilityTier::Baseline, "commit/PR/blame/二分调试（真实 git CLI 桥，白名单+工作区守卫）", Real),
        cap!("tool.fs_watch", "文件监听", CapabilityGroup::Tooling, CapabilityTier::Enhanced, "工作区 notify 递归监听：新增/修改/删除事件经事件总线发布（workspace_watcher，忽略 git 目录）", Real, "nexustar notify"),
        cap!("tool.rollback", "快照回滚", CapabilityGroup::Tooling, CapabilityTier::Exclusive, "增量 tar 快照 + sha256，随时回退", Real, "nexustar recovery"),
        cap!("tool.mcp_bridge", "MCP 工具桥", CapabilityGroup::Tooling, CapabilityTier::Enhanced, "将任意 MCP server 工具暴露为原生工具（McpClient HTTP JSON-RPC + ToolRegistry::add_mcp_client + describe_mcp_tools + 缓存执行 + 编排接线）", Real, "nexustar mcp"),
        cap!("tool.baota", "宝塔面板运维工具箱", CapabilityGroup::Tooling, CapabilityTier::Enhanced, "宝塔 Linux 面板 7.x/8.x 的站点/数据库/SSL/文件/计划任务管理：API key 优先、面板 CA 证书兜底；批量建站、一键下发 SSL、端口放行、容器/运行时管理、日志抽取、备份迁移", Real, "marguerite tools/baota"),
        cap!("tool.desktop_control", "桌面级 Computer Use（键鼠屏幕）", CapabilityGroup::Tooling, CapabilityTier::Exclusive, "Windows user32/SendInput 原生系统调用：mouse_move(贝塞尔拟人化轨迹)/mouse_click/mouse_scroll/mouse_pos/screen_size/key_press/type_text；支持多显示器，可被 FPS 助手/跨应用 RPA/录放回放直接消费", Real, "marguerite tools/system_control"),
        cap!("tool.fps_assistant", "FPS 第一人称射击操作助手", CapabilityGroup::Automation, CapabilityTier::Exclusive, "**生产实现缺失**：视觉循环 `computer_use_loop::VisualLoop` 只存在于测试（`ScriptedBackend`），树内没有任何生产 `LoopBackend` 实现，也没有注册成工具；当前真实可用的是 `system_control` 的 user32 键鼠注入与 `skills/fps` 说明，尚无可闭环的射击操作代理。", Narrative, "marguerite tools/computer_use_loop (test-only)"),
        cap!("auto.uia", "UIA 跨应用桥", CapabilityGroup::Automation, CapabilityTier::Exclusive, "已实装两条真实路径：① WPS Presentation（desktop_automation/com.rs：cfg(windows) COM/OLE，CoCreateInstance(Kwpp.Application)/IDispatch/VARIANT 生成 .pptx）；② 通用跨应用 UIA（desktop_automation/windows_uia.rs 真实 COM 后端 + uia_driver.rs 占 AppKind::Generic：snapshot 读前台窗口控件树、click 按 ref_id/name 走 Invoke/Toggle/Select/SetFocus）。仍未接通：非前台窗口、Browser/Jianying/ThreeD 专属驱动未注册；键鼠级兜底另走 tool.desktop_control，且 UIA 效果取决于目标程序是否暴露控件树", Partial),

        // ── 知识与检索（独家）──
        cap!("kb.rag", "RAG 检索", CapabilityGroup::Knowledge, CapabilityTier::Exclusive, "本地知识库支持 BM25 检索（`kb.search` RPC / `kb_search` 工具）、聊天主链路自动召回（`auto_recall`），以及 BM25 + 向量 RRF 融合检索（`search_hybrid` / `kb.search.hybrid`）：默认使用 256 维特征哈希离线向量，配置 model 且启用 real-embed 时才使用真实向量模型；语料超过 2000 块时降级为纯 BM25。未接入独立 cross-encoder 重排模型，RRF 只做名次融合", Real, "nexustar kb_rag"),
        cap!("kb.graph", "知识图谱", CapabilityGroup::Knowledge, CapabilityTier::Exclusive, "实体关系图谱，支撑跨文件推理", Real, "nexustar knowledge_graph"),
        cap!("kb.denoiser", "去噪层", CapabilityGroup::Knowledge, CapabilityTier::Exclusive, "实体关系去噪 + Jaccard 去重（本会话实装，已补登记）", Real),
        cap!("kb.integrity", "完整性审计", CapabilityGroup::Knowledge, CapabilityTier::Exclusive, "知识入库完整性审计（本会话实装，已补登记）", Real),
        cap!("kb.ima", "私有知识库", CapabilityGroup::Knowledge, CapabilityTier::Exclusive, "本地 RAG（kb ingest/search BM25+向量）+ cross_project 跨项目记忆 + 画像导入（memory.import.*）可接用户私有文档（CSV/MD/文本）；批量导入 Wizard 后续补", Real),

        // ── 安全与沙箱（独家，OS 级）──
        cap!("sec.os_sandbox", "OS 级沙箱", CapabilityGroup::Security, CapabilityTier::Exclusive, "Landlock(Linux)/Seatbelt(macOS) 内核级隔离；Windows 显式 Unsupported，命令级 sandbox/ 兜底", Partial, "TUI 工作台 sandbox"),
        cap!("sec.malware", "恶意代码扫描", CapabilityGroup::Security, CapabilityTier::Exclusive, "YARA/正则扫描生成与执行的代码", Real, "nexustar malicious_code_scanner"),
        cap!("sec.ssrf", "SSRF 守卫", CapabilityGroup::Security, CapabilityTier::Exclusive, "拦截内网/元数据端点请求", Real, "nexustar ssrf_guard"),
        cap!("sec.guardrail", "操作护栏", CapabilityGroup::Security, CapabilityTier::Enhanced, "危险操作需审批门", Real, "外部参考 exec 审批门"),

        // ── 自动化与 RPA（独家）──
        cap!("auto.record", "操作录制", CapabilityGroup::Automation, CapabilityTier::Exclusive, "录制用户真实键鼠操作：`AutoRecordTool` 起后台 PowerShell 进程，经 Add-Type 内联 C#（`build_record_script`）安装 WH_MOUSE_LL/WH_KEYBOARD_LL 全局低级钩子，事件降采样（40ms + 4px 双阈值）后写成 JSONL（含窗口标题），停止用哨兵文件跨进程通知；工具 auto_record（start/stop/status/list）", Real, "nexustar automations"),
        cap!("auto.replay", "回放与编排", CapabilityGroup::Automation, CapabilityTier::Exclusive, "按录制时间轴重放宏：JSONL 编译成临时 .ps1（SetCursorPos + mouse_event + keybd_event，含变速/循环/AppActivate 聚焦），走脚本文件而非 -Command 以突破 32K 命令行上限；工具 auto_replay（run/dry_run/show）。边界：键盘按虚拟键码复现（快捷键可复现，IME 上屏的中文不逐字重现）", Real, "nexustar control_tool"),
        cap!("auto.fix", "自动修复", CapabilityGroup::Automation, CapabilityTier::Exclusive, "基于 LLM 后端对错误/测试失败生成修复并安全落盘（依赖 model.cloud 运行期出真回复）", Partial, "hermes self-healing"),
        // 注：auto.uia 使用上方「UIA 跨应用桥」条目（Partial：仅 WPS COM 为真），不得重复登记同一 ID。
        // auto.record / auto.replay 已于 2026-10-23 落地为真实录放（tools/macros.rs），故升为 Real。

        // ── 多模态（独家）──
        cap!("vis.image", "图像理解", CapabilityGroup::Multimodal, CapabilityTier::Exclusive, "看图/截图/设计稿理解", Real, "nexustar vision"),
        cap!("vis.image_gen", "图像生成", CapabilityGroup::Multimodal, CapabilityTier::Exclusive, "文本生成图片：按档案声明的「图像输出」能力调用 OpenAI 兼容 /v1/images/generations（可用 *Endpoint 覆盖路径、*Params 追加参数），结果落盘到工作区并登记产物；工具 image_generate。未声明能力时明确报错并给出配置指引，不假装生成", Real, "marguerite tools/image_gen"),
        cap!("vis.video_gen", "视频生成", CapabilityGroup::Multimodal, CapabilityTier::Exclusive, "文本/图片生成视频：按档案声明的「视频输出」能力调用 OpenAI 兼容 /v1/videos/generations（可用 *Endpoint 覆盖路径、*Params 追加参数），兼容 data[].url / data[].b64_json / video_url / output.video_url 四种同步返回形状；返回 task_id 时按 status_url 模板（默认把 /generations 换成 /{id}）轮询到 completed 再取片；结果落盘到工作区并登记产物；工具 video_generate。未声明能力时明确报错并给出配置指引，不假装生成", Real, "marguerite tools/video_gen"),
        cap!("vis.code_video", "代码生视频", CapabilityGroup::Multimodal, CapabilityTier::Exclusive, "把源码渲染成「打字动画」mp4：ab_glyph 栅格化字形 → PPM 帧序列 → 内置 ffmpeg 编码 H.264。支持 Rust/Python/JS/TS/Go/Shell/JSON 启发式高亮、逐字符打出、光标闪烁、行号与自动滚动；零联网、零 token；工具 code_video", Real, "marguerite tools/code_video"),
        cap!("vis.web_video", "网页动效视频", CapabilityGroup::Multimodal, CapabilityTier::Exclusive, "给 HTML/CSS/JS，用本机 Chrome 无头 + CDP 逐帧截图 → 内置 ffmpeg 编码 mp4；`compose_html` 注入 __mqSeek(ms) 帧时钟钩子，未定义时退回 CSS 变量 --mq-t 与 mq-frame 事件。只有画面没有音轨；Chrome 缺失时明确报错并给安装指引；工具 web_video", Partial, "marguerite tools/web_video"),
        cap!("vis.manim_video", "Manim 动画", CapabilityGroup::Multimodal, CapabilityTier::Exclusive, "调用本机 Python 的 Manim 渲染场景代码为 mp4（-ql/-qm/-qh/-qk 四档），自动识别 Scene/ThreeDScene/MovingCameraScene 子类；Python 或 manim 缺失时明确报错并给 pip 安装指引，不假装渲染；工具 manim_video", Partial, "marguerite tools/manim_video"),
        cap!("vis.audio", "音频理解", CapabilityGroup::Multimodal, CapabilityTier::Exclusive, "音频转文字三条真实路径：①档案声明「音频输入」→ 云端 OpenAI 兼容 /v1/audio/transcriptions（手工 multipart，25MB 上限校验）；②PATH 有 whisper-cli 且设置 MARGUERITE_WHISPER_MODEL → 本地转写；③Windows 系统语音识别（SAPI，仅 WAV）。工具 audio_transcribe。质量取决于语音包/权重，故为 Partial", Partial),
        cap!("vis.speech", "语音合成", CapabilityGroup::Multimodal, CapabilityTier::Exclusive, "文本转语音：①档案声明「语音输出」→ 云端 OpenAI 兼容 /v1/audio/speech；②Windows SAPI（离线，System.Speech → WAV）。工具 audio_speak，结果落盘并登记产物", Partial),

        // ── 研究管线（独家）──
        cap!("rs.pipeline", "研究管线", CapabilityGroup::Research, CapabilityTier::Exclusive, "多步检索-综合-引用", Real, "nexustar research"),
        cap!("rs.codebase", "代码库检索", CapabilityGroup::Research, CapabilityTier::Exclusive, "语义级跨仓代码检索", Real, "nexustar codebase_search"),

        // ── 治理与门禁（独家）──
        cap!("gov.plan_gate", "计划门禁", CapabilityGroup::Governance, CapabilityTier::Exclusive, "执行前计划需通过门禁", Real, "nexustar plan_gate"),
        cap!("gov.constitution", "宪法约束", CapabilityGroup::Governance, CapabilityTier::Exclusive, "不可违背的顶层规则", Real, "hermes constitution"),
        cap!("gov.decision", "决策协议", CapabilityGroup::Governance, CapabilityTier::Exclusive, "结构化裁决与日志", Real, "nexustar decision_protocol"),
        cap!("gov.review", "自动评审", CapabilityGroup::Governance, CapabilityTier::Exclusive, "对 diff 产出结构化评审裁决（blocking/advisory + 证据，依赖 model.cloud）", Partial, "hermes code-review"),
        cap!("gov.verifier", "验证器", CapabilityGroup::Governance, CapabilityTier::Exclusive, "按验收标准 + 可选校验命令判定变更是否达标（依赖 model.cloud）", Partial, "hermes verifier"),

        // ── 韧性与恢复（独家）──
        cap!("res.snapshot", "会话快照", CapabilityGroup::Resilience, CapabilityTier::Exclusive, "随时保存/恢复完整会话", Real, "nexustar session_restorer"),
        cap!("res.self_heal", "自进化闭环", CapabilityGroup::Resilience, CapabilityTier::Exclusive, "踩坑→记录→验证→升格为决策（harness/distill.rs run_self_evolve + EvolutionGate + memory SelfEvolution/ExperienceLedger）", Real, "hermes self-improving"),
        cap!("res.meta_agent", "元智能体自迭代闭环", CapabilityGroup::Resilience, CapabilityTier::Exclusive, "监控(行为台账抽取失败信号)→根因裁决(规划/工具参数/工具脚本/能力缺口)→白名单改进规划(6 类目标，结构上不含核心源码)→沙箱回放四闸裁决(无回退/成功率/token 涨幅/时延涨幅)→版本快照+灰度+回滚；默认 auto_apply=false，提案须人工批准（harness/meta.rs + selfevolve.* RPC）", Real, "AI Agent 自迭代方案五层架构"),

        // ── 模型与后端（双栈，独家）──
        cap!("model.cloud", "云端模型", CapabilityGroup::Model, CapabilityTier::Baseline, "接入主流云端 LLM API（已真接 DeepSeek，需 API Key 出真回复）", Real),
        cap!("model.local", "本地量化模型", CapabilityGroup::Model, CapabilityTier::Exclusive, "本地运行量化模型，离线可用", Narrative, "nexustar local_model_loader"),
        cap!("model.dual", "双模型配对", CapabilityGroup::Model, CapabilityTier::Exclusive, "主模型 + Bloom 副模型配对**真的进请求链**：`model copilot <id>` / `llmProfile.setCopilot` 落的档案由 apply_effective_model 经 effective_copilot_at 叠成 config.model.copilot_model，编排器 run_dual_model_tools 与 Bloom 据此构造副模型客户端做提案/审校；跨 provider 时不借用主模型密钥。两处都没配副模型时退化为单 Captain（不冒充双模型）", Real, "nexustar dual_model"),
        cap!("model.router", "智能路由", CapabilityGroup::Model, CapabilityTier::Enhanced, "按任务复杂度选模型", Real, "nexustar model_router"),
        cap!("model.deepseek_recipe", "DeepSeek 协议渲染", CapabilityGroup::Model, CapabilityTier::Exclusive, "接入 DeepSeek 官方 deepseek-recipe（crates.io v0.2，MIT）：把 Messages/Chat Completions 按 V4/V4.1 规范渲染成真实 prompt（RPC model.deepseek.render），用于自托管 DeepInfer 服务的接入校验与提示词漂移排查。DeepInfer 本身是 Linux+GPU/昇腾的在线推理引擎，不内嵌进桌面端，客户端经其 OpenAI 兼容面接入", Real, "deepseek-ai/deepseek-recipe + deepseek-ai/DeepInfer"),

        // ── 记忆系统（5 层，独家）──
        cap!("mem.working", "工作记忆", CapabilityGroup::Memory, CapabilityTier::Baseline, "当前上下文窗口管理", Real),
        cap!("mem.episodic", "情景记忆", CapabilityGroup::Memory, CapabilityTier::Enhanced, "历史对话检索", Real, "hermes episodic"),
        cap!("mem.semantic", "语义记忆", CapabilityGroup::Memory, CapabilityTier::Enhanced, "提炼的知识片段：embedding 向量随正文落库，检索排序走 scoring::lexical_first（先比有没有词面证据、再比余弦幅度）+ scoring::keeps 正证据 P60 分位截断，命中经 as_stable_prefix 注入稳定前缀（含余弦/重排单测）", Real, "hermes semantic"),
        cap!("mem.project", "项目记忆", CapabilityGroup::Memory, CapabilityTier::Exclusive, "项目级长期约定", Real, "nexustar project_memory"),
        cap!("mem.evolutionary", "自进化记忆", CapabilityGroup::Memory, CapabilityTier::Exclusive, "从经验中沉淀可复用策略", Partial, "hermes evolutionary"),
        cap!("mem.persistent", "跨会话记忆持久化", CapabilityGroup::Memory, CapabilityTier::Enhanced, "User/Feedback/Auto 三类记忆 JSON 落盘，跨会话沉淀", Real, "claude-mem cross-session"),

        // ── DSH 二创融合能力（台账口径：按「进了能力清单的族」记账，不是盘上清单数；NFR1 强制登记）──
        // 8 个族贡献合计 34 条。盘上 `plugins/manifests/` 现有 19 份清单——除下表 8 份外，
        // dsh-code-review / dsh-compaction / dsh-goal-round-driver / dsh-miniapp / dsh-plan-mode /
        // dsh-presets / dsh-schedule / dsh-session-projection / dsh-skill-registry /
        // dsh-workflow-ralph 与 echo-mcp 这 11 份
        // **不贡献 dsh.* 行**（它们只走 `market.*` 清单面与技能桥），所以「8 ≠ 19」是事实而非漏记；
        // 门禁核的是下表与每节自称的算术自洽，不是清单文件数。
        // Router 族 2026-11-06 从 3 条撤到 1 条：`dsh.router.set_mode` / `dsh.router.query` 两行已移出清单
        // （撤下前两行自述「路由档位 profile 只有单测与端到端夹具消费，真实请求链不读」），合计随之 36 → 34。
        // | 来源插件               | 条数 |
        // |---|---|
        // | dsh-harness-core       |  4   |
        // | dsh-modlens            |  4   |
        // | dsh-market             |  5   |
        // | dsh-better-sidebar     |  4   |
        // | dsh-router-standard    |  1   |
        // | dsh-usage              |  6   |
        // | dsh-pet-whale          |  5   |
        // | dsh-minigames          |  5   |
        // | 合计                   | 34   |

        // ··· harness-core 锚点（4）
        cap!("dsh.runtime.version",  "DSH 版本查询",        CapabilityGroup::Governance, CapabilityTier::Enhanced, "查询集成的 DSH 版本号：当前零实现（树内没有版本常量、网关没有对应臂）；旧文案印的外部版本号无法核对——vendored 上游目录被 .gitignore 忽略，不随 clone 发布", Narrative, "DeepSeek Harness core"),
        cap!("dsh.runtime.ping",     "DSH 运行时探测",      CapabilityGroup::Governance, CapabilityTier::Enhanced, "探测 DSH Bridge 就绪与 bundle 加载状态：当前零实现；harness 自身可读状态由 `harness_status` 快照给出", Narrative, "DeepSeek Harness core"),
        cap!("dsh.runtime.list_plugins","DSH 插件清单枚举", CapabilityGroup::Governance, CapabilityTier::Enhanced, "枚举 manifest 化插件目录（`market_list` 走 `resolve_plugins_dir` 的四条候选路径）；宣称的「运行期已加载」不成立——本构建不加载原生插件", Partial, "DeepSeek Harness core"),
        cap!("dsh.bundle.topo_order","DSH Bundle 拓扑加载", CapabilityGroup::Orchestration, CapabilityTier::Enhanced, "依据 dependencies 做 Kahn 拓扑排序（registry_topological_order：入度队列+环检测），弱依赖先注册", Real, "DeepSeek Harness core"),

        // ··· Modlens 视觉（4）
        cap!("dsh.vision.img2txt",     "Modlens 图文问答",    CapabilityGroup::Multimodal, CapabilityTier::Enhanced, "图片→自然语言描述：复用 `modlens_analyze` 臂（vision/modlens 版面 + OCR 链路）；DSH 侧「钩子自动注入」那条路未接进生产链路", Real, "DSH plugin: modlens (image-to-text)"),
        cap!("dsh.vision.ocr",         "Modlens 文字 OCR",    CapabilityGroup::Multimodal, CapabilityTier::Enhanced, "图片文字识别（中英混排、版面顺序保留），输出纯文本", Real, "DSH plugin: modlens (OCR)"),
        cap!("dsh.vision.layout",      "Modlens 版面分析",    CapabilityGroup::Multimodal, CapabilityTier::Enhanced, "图片版面分割：VisionDocument.layout(columns/regions)，analyze 产出、extract_json 解析供消费", Real, "DSH plugin: modlens (layout)"),
        cap!("dsh.vision.extract_json","Modlens JSON 抽取",   CapabilityGroup::Multimodal, CapabilityTier::Exclusive,"基于版面 + OCR 产出结构化 JSON：键值表、列表、表格行；偏好模型 opus", Real, "DSH plugin: modlens (extract JSON)"),

        // ··· Market 插件市场（5）
        cap!("dsh.market.list",    "Market 插件浏览",    CapabilityGroup::Tooling, CapabilityTier::Enhanced, "本地 manifest 目录浏览已安装 DSH 插件及其版本、capabilities", Real, "DSH plugin: market (list)"),
        cap!("dsh.market.search",  "Market 关键词搜索",  CapabilityGroup::Tooling, CapabilityTier::Enhanced, "在本地 manifests 与内置 catalog.json 中按关键词模糊搜索", Real, "DSH plugin: market (search)"),
        cap!("dsh.market.install", "Market 插件安装",    CapabilityGroup::Tooling, CapabilityTier::Enhanced, "按名从**已登记索引**真实安装：解析条目→下载工件→强制 sha256 校验→落盘到 plugins/managed/<name>→写 registry.json 并启用；不执行插件脚本。同名同版本幂等（ALREADY_INSTALLED noop），错误按来源/哈希/版本/磁盘分码", Real, "DSH plugin: market (install)"),
        cap!("dsh.market.remote", "Market 远程源",      CapabilityGroup::Tooling, CapabilityTier::Exclusive,"接 DSH 开源生态：market.remote.search 拉取可配置的插件索引 JSON（plugins/items/裸数组三形状兼容）；market.install_url 只接受**索引里登记的工件地址**（任意 URL 直拉返回 SOURCE_NOT_REGISTERED），并复用真实安装链路（sha256 强制 + SSRF 守卫 + 体积/类型白名单 + 不执行插件脚本）", Real, "DSH plugin: market (remote registry)"),
        cap!("dsh.market.upgrade", "Market 插件升级",    CapabilityGroup::Tooling, CapabilityTier::Enhanced, "同插件新版本 manifest 原子替换（semver 升序校验 + tmp/rename，版本未升据实失败）", Real, "DSH plugin: market (upgrade)"),

        // ··· Better Sidebar 工作台（4）
        cap!("dsh.sidebar.list",      "Better Sidebar 列举",   CapabilityGroup::CoreLoop, CapabilityTier::Enhanced, "侧边栏三栏（文件树/浏览器/编辑器）内容列举与切换", Real, "DSH plugin: better-sidebar"),
        cap!("dsh.sidebar.pin_slot",  "Better Sidebar 固定槽", CapabilityGroup::CoreLoop, CapabilityTier::Enhanced, "按 SlotId 把面板固定到侧边栏：注册表 API 在（`SlotRegistry`），但只有 5 个内置区域槽被 `register_builtins` 挂载，DSH 的 6 个侧栏渲染器从未注册，也没有 runtime 切换", Partial, "DSH plugin: better-sidebar"),
        cap!("dsh.sidebar.refresh",   "Better Sidebar 刷新",   CapabilityGroup::CoreLoop, CapabilityTier::Enhanced, "刷新工作区视图：文件树重新枚举 + FS watcher merge", Real, "DSH plugin: better-sidebar"),
        cap!("dsh.sidebar.open_path", "Better Sidebar 打开路径",CapabilityGroup::CoreLoop, CapabilityTier::Enhanced, "/open 切到文件树并记下目标 path：字段 sidebar_open_path 由 dispatch 写入，当前没有任何渲染消费者（只有单测读它），故「聚焦并展开节点」尚未成立", Partial, "DSH plugin: better-sidebar"),

        // ··· Router 路由套件（1）
        cap!("dsh.router.auto_route", "Router 自动路由",   CapabilityGroup::Orchestration, CapabilityTier::Exclusive,"基于意图×复杂度启发式选 plan/execute/weak profile（resolve_model：IntentType×Complexity 规则+平局确定性）", Real, "DSH plugin: dsh-routing-suite"),

        // ··· Daily Usage 消费统计（6）
        cap!("dsh.usage.query_day",   "Usage 日维度统计",  CapabilityGroup::Governance, CapabilityTier::Enhanced, "按日聚合 TOKEN 消耗（prompt/cache_write/cache_read/completion 分项）+ SQLite 持久化；CLI `/usage [day]` 与 RPC `usage.query` 读同一条 `query_contract`", Real, "DSH plugin: dsh-daily-usage"),
        cap!("dsh.usage.query_week",  "Usage 周维度统计",  CapabilityGroup::Governance, CapabilityTier::Enhanced, "最近 7 天聚合；含模型分布 breakdown；CLI `/usage week` 走 `range_from_ms(\"last_7_calendar_days\")` 同一口径", Real, "DSH plugin: dsh-daily-usage"),
        cap!("dsh.usage.query_month", "Usage 月维度统计",  CapabilityGroup::Governance, CapabilityTier::Enhanced, "月度开销累计 + 日均 + 预估月末；支持 budget ratio 计算；CLI `/usage month` 取 `last_30_calendar_days`", Real, "DSH plugin: dsh-daily-usage"),
        cap!("dsh.usage.balance",     "Usage 余额查询",    CapabilityGroup::Governance, CapabilityTier::Enhanced, "本仓没有上游账户接口，所以 CLI 的余额档只给 `usage::tightest_budget_snapshot` 的实测预算剩余（tokens / usd 双口径取更紧者），并明说账户余额需另接系统；无预算配置时不印任何金额", Partial, "DSH plugin: dsh-daily-usage"),
        cap!("dsh.usage.heatmap",     "Usage 热力图渲染",  CapabilityGroup::Governance, CapabilityTier::Enhanced, "日 TOKEN 密度热力图，数据出自 `usage.daily(90)`：WebUI 由网格组件渲染，CLI `/usage heatmap` 由 `schedule::heatmap_text` 现算 13 周 × 7 天 4 级字符图（UTC 日界；`.`=无记录、空格=今天之后）；「供 TUI Slot 直接渲染」那条插槽从未注册", Real, "DSH plugin: dsh-daily-usage"),
        cap!("dsh.usage.accumulate",  "Usage 累计钩子",    CapabilityGroup::Governance, CapabilityTier::Enhanced, "每轮 LLM 用量经 `record` 累计进 SQLite 台账（调用点在 model/llm.rs 的响应解析处）并做 budget 阈值告警；DSH 那条 PostToolUse 钩子未接进生产链路", Real, "DSH plugin: dsh-daily-usage"),

        // ··· 鲸鱼娘桌宠（5）
        cap!("dsh.pet.status", "Pet 当前状态查询",       CapabilityGroup::CoreLoop, CapabilityTier::Enhanced, "查询桌宠当前 6 态（idle/thinking/running/sleeping/eating/petted）+ ASCII 精灵", Real, "DSH plugin: dsh-harness-pet"),
        cap!("dsh.pet.pet",    "Pet 摸头互动",          CapabilityGroup::CoreLoop, CapabilityTier::Enhanced, "触发摸头动作：状态 petted +15s，affinity +2（溢出 clamp 100）", Real, "DSH plugin: dsh-harness-pet"),
        cap!("dsh.pet.feed",   "Pet 投喂小鱼干",        CapabilityGroup::CoreLoop, CapabilityTier::Enhanced, "投喂小鱼干：eating 态 +10s，affinity +5，饱食度上限避免爆饲", Real, "DSH plugin: dsh-harness-pet"),
        cap!("dsh.pet.save",   "Pet 状态持久化保存",    CapabilityGroup::Memory,   CapabilityTier::Enhanced, "保存 PetV2 (affinity, mood, last_state, last_fed_at) 到会话配置目录 JSON", Real, "DSH plugin: dsh-harness-pet"),
        cap!("dsh.pet.load",   "Pet 状态持久化加载",    CapabilityGroup::Memory,   CapabilityTier::Enhanced, "从 JSON 还原 PetV2 状态（首次启动自动创建默认 id=0,affinity=0, mood=Happy）", Real, "DSH plugin: dsh-harness-pet"),

        // ··· Mini Games 小游戏（5）
        cap!("dsh.games.list",      "Games 列表",           CapabilityGroup::CoreLoop, CapabilityTier::Baseline, "列出可用游戏（锚点 3 款：2048/TicTacToe/Snake；其余 15 款 P3 待补）", Real, "DSH plugin: mini-games"),
        cap!("dsh.games.play",      "Games 启动入口",       CapabilityGroup::CoreLoop, CapabilityTier::Baseline, "按 game_id 运行引擎并渲染结果：`/games play <id> <动作...>` 经 `schedule::execute_slash` → `games::run_game`；尾参存进 `GamesCmd::Play.moves` 透传（此前解析层只有 game_id，动作串等于没输入）", Real, "DSH plugin: mini-games"),
        cap!("dsh.games.2048",      "2048 数字合成",        CapabilityGroup::CoreLoop, CapabilityTier::Baseline, "2048（Rust 引擎）：4×4 棋盘、方向键滑动合并、计分、结束判定；规则全量单测覆盖", Real, "DSH plugin: mini-games (2048)"),
        cap!("dsh.games.tictactoe", "井字棋 TicTacToe",     CapabilityGroup::CoreLoop, CapabilityTier::Baseline, "双人井字棋（Rust 引擎）：落子、胜负判定、悔棋一步；引擎规则全量单测覆盖", Real, "DSH plugin: mini-games (tictactoe)"),
        cap!("dsh.games.snake",     "贪吃蛇 Snake",         CapabilityGroup::CoreLoop, CapabilityTier::Baseline, "贪吃蛇（Rust 引擎）：蛇身移动、转向、食物增长、碰撞/计分；规则全量单测覆盖", Real, "DSH plugin: mini-games (snake)"),
    ]
}

static REGISTRY: OnceLock<Vec<Capability>> = OnceLock::new();

/// 获取全量能力清单（进程级单例）。
pub fn registry() -> &'static [Capability] {
    REGISTRY.get_or_init(build_capabilities)
}

/// 按组聚合能力，供前端渲染能力树。
pub fn by_group() -> Vec<(CapabilityGroup, Vec<&'static Capability>)> {
    use std::collections::BTreeMap;
    let mut map: BTreeMap<CapabilityGroup, Vec<&'static Capability>> = BTreeMap::new();
    for c in registry() {
        map.entry(c.group).or_default().push(c);
    }
    map.into_iter().collect()
}

/// 能力统计：用于直观展示「超集」规模与「真货占比」。
#[derive(Debug, Clone, Copy)]
pub struct CapabilityStats {
    pub total: usize,
    pub exclusive: usize,
    pub enhanced: usize,
    pub baseline: usize,
    /// 真货：完整实现（Real）
    pub real: usize,
    /// 部分实装（Partial，框架/核心在但依赖运行环境）
    pub partial: usize,
    /// 已实装（Real + Partial）
    pub implemented: usize,
    /// 纯叙事（Narrative）
    pub narrative: usize,
}

pub fn stats() -> CapabilityStats {
    let mut s = CapabilityStats {
        total: 0,
        exclusive: 0,
        enhanced: 0,
        baseline: 0,
        real: 0,
        partial: 0,
        implemented: 0,
        narrative: 0,
    };
    for c in registry() {
        s.total += 1;
        match c.tier {
            CapabilityTier::Exclusive => s.exclusive += 1,
            CapabilityTier::Enhanced => s.enhanced += 1,
            CapabilityTier::Baseline => s.baseline += 1,
        }
        match c.maturity {
            CapabilityMaturity::Real => {
                s.real += 1;
                s.implemented += 1;
            }
            CapabilityMaturity::Partial => {
                s.partial += 1;
                s.implemented += 1;
            }
            CapabilityMaturity::Narrative => s.narrative += 1,
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    /// 能力 ID 是机器可校验契约：必须全局唯一、稳定。
    /// （修复：auto.uia 曾重复登记「UIA 桥」纯叙事条目 → 总数虚高、自检自相矛盾。）
    #[test]
    fn test_capability_ids_unique() {
        let ids: Vec<&str> = registry().iter().map(|c| c.id.0.as_str()).collect();
        let unique: HashSet<&str> = ids.iter().copied().collect();
        assert_eq!(
            ids.len(),
            unique.len(),
            "能力清单存在重复 ID：{:?}",
            ids.iter()
                .enumerate()
                .filter(|(i, id)| ids[..*i].contains(id))
                .map(|(_, id)| *id)
                .collect::<Vec<_>>()
        );
        // auto.uia 只允许一条（Partial 详案），不得再以纯叙事重复登记
        assert_eq!(
            registry().iter().filter(|c| c.id.0 == "auto.uia").count(),
            1,
            "auto.uia 应只登记一次"
        );
    }

    /// 统计自洽：全量 = 已实装 + 纯叙事；已实装 = 真货 + 部分实装。
    #[test]
    fn test_stats_consistent() {
        let s = stats();
        assert_eq!(s.total, s.implemented + s.narrative);
        assert_eq!(s.implemented, s.real + s.partial);
        assert!(s.total > 0);
        assert!(
            s.real >= s.partial,
            "真货数不应少于部分实装数（当前清单应如实）"
        );
    }

    /// 数字漂移防线：README 中 capabilities 输出示例的
    /// 「total | implemented (real + partial) | narrative」必须与运行时统计一致。
    /// 新增/改动能力清单时**同步更新 README.md**，否则此测失败（防止宣传与实现脱节回潮）。
    /// ⚠️ 这个字面量**刻意**不从 `stats()` 推导 —— 推导了就永远为真、等于没有门禁。
    ///    代价是改一次成熟度要同步四处：本行、`README.md` 与 `README.zh-Hans.md` 的自检行、
    ///    以及 `test_narrative_ids_are_honest_minimal` 的清单（2026-11-01 把 `dsh.runtime.version`
    ///    / `dsh.runtime.ping` 降为 Narrative 时，就是漏改这里让 `cargo test --lib` 红的）。
    #[test]
    fn test_stats_match_readme_claim() {
        let s = stats();
        assert_eq!(
            (s.total, s.implemented, s.real, s.partial, s.narrative),
            (95, 91, 77, 14, 4),
            "能力统计与 README 宣传不一致：请同步 README.md 的 capabilities 输出示例"
        );
    }

    /// 纯叙事清单：依赖重型运行时的后端大件（本地量化模型），加上 DSH 融合里
    /// **树内零实现**的两条运行时探针 —— `dsh.runtime.version`（没有版本常量、网关没有对应臂，
    /// 旧文案印的外部版本号无法核对：vendored 上游目录被 .gitignore 忽略，不随 clone 发布）与
    /// `dsh.runtime.ping`（无对应臂；harness 自身可读状态由 `harness_status` 快照给出）。
    /// 若未来新增纯叙事项请同步此处；这也防止「能力与实现脱节」悄然回潮。
    #[test]
    fn test_narrative_ids_are_honest_minimal() {
        let mut narrative: Vec<String> = registry()
            .iter()
            .filter(|c| c.maturity == CapabilityMaturity::Narrative)
            .map(|c| c.id.0.clone())
            .collect();
        narrative.sort();
        assert_eq!(
            narrative,
            vec![
                "dsh.runtime.ping".to_string(),
                "dsh.runtime.version".to_string(),
                "model.local".to_string(),
                "tool.fps_assistant".to_string(),
            ],
            "纯叙事能力应为真实立项清单（本地量化模型 + 两条零实现的 DSH 运行时探针 + 只有测试实现的 FPS 视觉循环）"
        );
    }

    /// `kb.rag` 的文案必须区分 BM25、向量 RRF 与独立重排模型。
    ///
    /// 旧文案「本地向量检索 + 重排，零外部依赖」会让人以为聊天主链路已经使用
    /// 向量检索和重排模型；实际主链路 `auto_recall` 是 BM25，向量融合由
    /// `search_hybrid` 的独立 RPC/页面提供，RRF 也不是 cross-encoder 重排。
    #[test]
    fn kb_rag_claims_only_the_real_retrieval_paths() {
        let cap = registry()
            .iter()
            .find(|c| c.id.0 == "kb.rag")
            .expect("kb.rag 应登记一次");
        assert_eq!(cap.maturity, CapabilityMaturity::Real);
        for path in ["auto_recall", "search_hybrid", "kb.search.hybrid"] {
            assert!(
                cap.description.contains(path),
                "kb.rag 必须点名真实调用路径 {path}: {}",
                cap.description
            );
        }
        assert!(
            cap.description
                .contains("未接入独立 cross-encoder 重排模型"),
            "kb.rag 必须明确没有独立重排模型: {}",
            cap.description
        );
        assert!(
            !cap.description.contains("本地向量检索 + 重排"),
            "kb.rag 不得再宣称未接入的默认向量检索与重排: {}",
            cap.description
        );
    }

    /// `auto.uia` 只许宣称真实存在的东西。
    /// （修复：曾登记为 Real，暗示任意应用元素级操作可用——实际只有 WPS。）
    /// （2026-10-15：通用跨应用 UIA 已真实接通，故断言从「必须说未接通」反转为
    /// 「必须点名两条真实路径 + 必须继续如实列出残余缺口」。）
    #[test]
    fn auto_uia_claims_only_the_real_paths() {
        let cap = registry()
            .iter()
            .find(|c| c.id.0 == "auto.uia")
            .expect("auto.uia 应登记一次");
        assert_eq!(
            cap.maturity,
            CapabilityMaturity::Partial,
            "auto.uia 依赖运行环境（桌面会话/目标程序是否暴露 UIA），必须是 Partial"
        );
        assert!(
            cap.description.contains("com.rs") && cap.description.contains("WPS"),
            "auto.uia 描述必须点名 WPS COM 真实路径（com.rs）: {}",
            cap.description
        );
        assert!(
            cap.description.contains("windows_uia.rs") && cap.description.contains("uia_driver.rs"),
            "auto.uia 描述必须点名通用 UIA 真实路径（windows_uia.rs / uia_driver.rs）: {}",
            cap.description
        );
        assert!(
            cap.description.contains("仍未接通"),
            "auto.uia 描述必须继续如实列出残余未接通项，不得只报喜: {}",
            cap.description
        );
        assert!(
            !cap.description.contains("Win32_UI_Accessibility"),
            "auto.uia 描述不得再出现「windows crate 未启用 Win32_UI_Accessibility」这类过时结论: {}",
            cap.description
        );
    }
}
