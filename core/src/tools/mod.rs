//! 工具模块：文件级版本快照 + 路径安全 + 内置原生工具集

pub mod baota;
pub mod blender;
pub mod baota_guard;
pub mod builtin;
pub mod audio;
pub mod cli_anything;
pub mod code;
pub mod code2video;
pub mod code_video;
pub mod computer_use;
pub mod computer_use_loop;
pub mod detectorscope;
pub mod error_codes;
pub mod file_change;
/// 截图像素比对（pixelmatch 式）：只回答「界面真的变了吗」。
pub mod frame_diff;
pub mod ffmpeg_bin;
pub mod fs_path;
pub mod git;
pub mod image_gen;
pub mod macros;
pub mod manim_video;
/// 分层图像编辑契约（layered）：spec 校验 + 三件套命名 + sha256 台账 + 背景字节级门禁。
/// 像素管线在 scripts/psd_layerize.py（pytoshop 路线），这里只做编排与门禁。
pub mod layered;
pub mod media;
pub mod media_edit;
/// 统一媒体工作流契约：节点契约 + DAG 禁环/schema 覆盖 + 三级失败分支 + 断点续跑
/// + 运行证据门禁 + 超分三档诚实标注（画布是编排层，不是第五个执行引擎）。
pub mod media_workflow;
pub mod ooxml;
/// 图片 OCR 工具（`ocr_image` / `ocr_screen`）：引擎在 `vision::system_ocr`，
/// 这里只做工具面包装与路径收敛。
pub mod ocr_tool;
/// 只读运维巡检工具（`ops_*`）：薄包装 `gateway::ops_dispatch`，不新增命令拼接。
pub mod ops_tools;
pub mod patch;
/// 跨面工具命名桥接（Python 网关工具名 → 桌面端真实注册工具）。
///
/// 技能正文是两侧共用的唯一真源，但注册名不同；这里只做解析与明确裁决，
/// 不新增工具实现，也不改技能正文。
pub mod port_names;
pub mod reliability;
pub mod skill_tools;
pub mod ssh;
pub mod structured_output;
/// 协作战术推演工具（tactics）：与 `tactics.*` RPC 同一批处理函数，不写第二套逻辑。
pub mod tactics_tool;
pub mod terminal;
pub mod terminal_backend;
pub mod timeout_policy;
pub mod trash;
pub mod versions;
pub mod video_gen;
/// 工作台面板薄工具（P0-1b）：只包既有 gateway RPC，不新增后端契约。
pub mod workbench;
/// 工作台控制面聚合工具（第一批）：会话/项目/任务/定时/注册表/治理，一工具一 action。
pub mod workbench_control;
pub mod web_video;

pub use baota::register_baota_tools;
pub use builtin::{make_local_tool, register_builtin_tools, register_builtin_tools_with_roots};
pub use computer_use::register_computer_use_tools;
pub use computer_use_loop::{
    ui_action_to_dispatch_args, ActOutcome, Delayer, HumanizedTiming, LoopBackend, LoopPolicy,
    LoopReport, ObserveSnapshot, RealDelayer, RecordingDelayer, StepReport, UiAction, VisualLoop,
};
pub use file_change::{list_file_changes, record_file_change};
pub use fs_path::safe_resolve;
#[cfg(any(test, feature = "test-utils"))]
pub use git::RecordingGitRunner;
pub use git::{
    git_tool, GitRunner, SystemGitRunner,
};
pub use blender::{discover_blender_binary, BlenderRunner, BlenderTool, SystemBlenderRunner};
pub use media::{MediaRunner, MediaTool, SystemMediaRunner};
pub use ops_tools::register_ops_tools;
pub use skill_tools::register_skill_tools;
pub use ssh::register_ssh_tools;

use crate::mcp::registry::ToolRegistry;
use crate::persistence::config::Config;

/// 主机执行面（SSH 台账/探测/执行 + 只读 ops 巡检）的统一注册入口。
///
/// 编排器、CLI 单发/REPL、ACP 服务必须**同源**注册：否则同一句“先探再跑”，
/// 在工作台里能做、在 `marguerite -p --tools` 与 ACP 会话里却成了“工具不存在”。
/// 依赖主配置（`config.ops.hosts` 是唯一主机来源），所以调用方必须显式传入 Config——
/// 不允许这里偷偷 `Config::load()`，否则三处入口读到的是不同快照。
pub fn register_host_tools(registry: &mut ToolRegistry, config: &Config) {
    register_ssh_tools(registry);
    register_ops_tools(registry, config.clone());
}
