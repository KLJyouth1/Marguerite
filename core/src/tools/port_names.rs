//! 跨面工具命名桥接：Python 网关工具名 → 桌面端（Rust）真实注册工具。
//!
//! # 为什么需要这张表
//!
//! `pyengine/src/opensquilla/skills` 下的技能正文是**唯一真源**：网关（Python）
//! 与桌面代理（Rust，`tools/skill_tools.rs`）读的是同一批 `SKILL.md`。但两侧的
//! 工具注册名并不一致——`execute_code` vs `code_exec`、`exec_command` vs
//! `shell_exec`、`publish_artifact` vs `artifacts`……模型照着技能正文调用时，
//! 桌面端只会得到「工具不存在」，于是退回瞎试或声称无法完成。
//!
//! 本模块**只做解析**，不新增任何工具实现，也不改技能正文：
//!
//! - [`PortPlan::Alias`]：Py 名 → 已注册 Rust 工具，附带**最小**参数适配
//!   （补 `action` 之类默认值、改参数名、对无法等价执行的参数给出明确拒绝）；
//! - [`PortPlan::Unavailable`]：桌面端确实没有对应能力 → 明确报「不可用」并给出
//!   替代路径，而不是静默失败或让模型重复试错；
//! - 未登记的名字**保持**原有「工具不存在」语义，拼写错误不会被这张表吞掉。
//!
//! # 同名不等于同实
//!
//! `edit_file` / `memory_save` / `memory_search` / `read_file` 两侧同名，但参数
//! 方言不同（`old_text` vs `old_string`、`content` vs `body`、`offset` 桌面端不
//! 支持……）。只靠「名字存在」会静默按错误语义执行，因此这些名字也在这张表里
//! 登记：能机械等价改名的改名，改不了的**明确拒绝**并给出替代路径。
//!
//! # 降级必须留痕
//!
//! 少数筛选参数（`glob_search.path`、`grep_search.include` / `offset`）桌面端
//! 没有对应实现。拒绝会让技能直接断流，所以选择照常执行，但**每次命中都必须**
//! 把「哪个参数没生效、范围变成了什么」写进返回正文（见 [`IGNORED_ARGS`]）；
//! 否则模型会把「全工作区命中」当成「筛选后的结果」并据此下结论。
//!
//! # 边界
//!
//! 别名不会出现在 `list_tools` / 工具 schema 广告里：工具面仍只有一套 Rust 真名，
//! 别名只在派发侧兜底，避免同一能力被广告两次、污染前缀缓存。

use std::collections::HashMap;

/// 桌面端明确没有对应能力（工具名在桌面端不可用）。
pub const CODE_UNAVAILABLE: &str = "TOOL_UNAVAILABLE_ON_DESKTOP";
/// 工具名能映射，但调用方传了桌面端无法等价执行的参数。
pub const CODE_UNSUPPORTED_ARG: &str = "TOOL_ARG_UNSUPPORTED_ON_DESKTOP";
/// 别名表指向的目标没有注册（注册表装配不完整）。
pub const CODE_ALIAS_TARGET_MISSING: &str = "TOOL_ALIAS_TARGET_MISSING";

/// 一个 Python 工具名在桌面端的落地方式。
pub enum PortPlan {
    /// 映射到已注册的 Rust 工具。
    Alias {
        /// 目标工具名（必须是桌面端真实注册的工具）。
        target: &'static str,
        /// 目标工具要求、而技能正文不一定给出的默认参数（仅在缺省时补）。
        defaults: &'static [(&'static str, &'static str)],
        /// 参数改名（`旧名 -> 新名`；目标名已存在时不覆盖）。
        renames: &'static [(&'static str, &'static str)],
        /// 桌面端无法等价执行的参数（`参数名 -> 处理建议`），出现即明确拒绝。
        reject: &'static [(&'static str, &'static str)],
    },
    /// 桌面端无此能力：给出原因与替代路径。
    Unavailable {
        reason: &'static str,
        alternative: &'static str,
    },
}

/// 一条桥接记录。
pub struct PortEntry {
    pub python: &'static str,
    pub plan: PortPlan,
}

const fn alias(
    target: &'static str,
    defaults: &'static [(&'static str, &'static str)],
    renames: &'static [(&'static str, &'static str)],
    reject: &'static [(&'static str, &'static str)],
) -> PortPlan {
    PortPlan::Alias {
        target,
        defaults,
        renames,
        reject,
    }
}

const fn no_args() -> &'static [(&'static str, &'static str)] {
    &[]
}

/// 会**降级忽略**的参数（`Python 工具名, 参数名, 降级后范围说明`）。
///
/// 这些参数在桌面端没有对应实现，但拒绝会让技能直接断流，所以选择「照常执行」。
/// 代价是：筛选没生效却看起来像生效了。因此每次命中都要把「哪个参数没生效、
/// 范围变成了什么」写进返回给模型的内容里，由模型自己决定要不要换路径重查。
pub const IGNORED_ARGS: &[(&str, &str, &str)] = &[
    (
        "glob_search",
        "path",
        "基准目录 'path' 在桌面端未生效，检索范围变为整个工作区（全部登记根）",
    ),
    (
        "grep_search",
        "include",
        "文件过滤 'include' 在桌面端未生效，匹配范围变为 path 指向的目录（未指定则为整个工作区）",
    ),
    (
        "grep_search",
        "offset",
        "结果偏移 'offset' 在桌面端未生效，已从第 1 条命中开始返回",
    ),
];

/// Python 工具名 → 桌面端落地方式。
///
/// 只登记「技能正文真的会写出来」而且两侧**能力对应关系可判定**的名字：
/// 能等价的才进 `Alias`，不能等价的进 `Unavailable`，二者都不留空档。
pub const PORT_TABLE: &[PortEntry] = &[
    // ── 代码 / 命令执行 ────────────────────────────────────────────────
    PortEntry {
        python: "execute_code",
        plan: alias(
            "code_exec",
            no_args(),
            &[("timeout", "timeout_sec")],
            // sandbox_permissions / justification / prefix_rule 是网关的提权声明，
            // 桌面端 code_exec 走高危调用静态扫描 + fail-closed，没有等价开关；
            // 忽略它们不会改变执行结果，也不会放宽限制。
            no_args(),
        ),
    },
    PortEntry {
        python: "exec_command",
        plan: alias(
            "shell_exec",
            no_args(),
            &[("workdir", "cwd"), ("timeout", "timeout_sec")],
            &[
                ("env", "桌面端 shell_exec 不接受环境变量覆盖；请把变量写进命令本身（如 PowerShell 的 `$env:NAME='v'; ...`）"),
                ("stdin", "桌面端 shell_exec 不接受 stdin；请改用管道/here-string 把输入写进命令"),
            ],
        ),
    },
    PortEntry {
        python: "background_process",
        plan: PortPlan::Unavailable {
            reason: "桌面端没有后台进程工具（网关的 session_id 轮询模型无对应实现）",
            alternative: "长驻交互用 `terminal`（真 PTY 会话，可连续发命令并读增量输出）；一次性命令用 `shell_exec`",
        },
    },
    PortEntry {
        python: "pdf",
        plan: PortPlan::Unavailable {
            reason: "桌面端没有可调用的 `pdf` 工具：PDF 只作为产物类型被校验（ooxml::validate_pdf_container），未暴露成工具",
            alternative: "用脚本或文档插件生成 PDF；Office 文档可用 `office_automation` 另存为 PDF",
        },
    },
    PortEntry {
        python: "process",
        plan: PortPlan::Unavailable {
            reason: "桌面端没有 `process`（后台会话轮询/写入）工具",
            alternative: "用 `terminal` 的会话动作读写同一终端；进程列表用 `process_manage`（action=list）",
        },
    },
    PortEntry {
        python: "submit",
        plan: PortPlan::Unavailable {
            reason: "桌面端没有提交确认工具（网关用它给 tmux 会话送回车/提交计划）",
            alternative: "直接给出最终答复；需要定时/无人值守收尾时用 `workbench_task`",
        },
    },

    // ── 文件 ──────────────────────────────────────────────────────────
    PortEntry {
        python: "write_scratch",
        plan: alias("write_file", no_args(), no_args(), no_args()),
    },
    PortEntry {
        python: "glob_search",
        plan: alias("glob_file_search", no_args(), no_args(), no_args()),
    },
    PortEntry {
        python: "grep_search",
        plan: alias(
            "grep",
            no_args(),
            &[("max_results", "max")],
            no_args(),
        ),
    },
    PortEntry {
        // 同名不同参：Python 用 old_text/new_text，桌面端用 old_string/new_string。
        python: "edit_file",
        plan: alias(
            "edit_file",
            no_args(),
            &[("old_text", "old_string"), ("new_text", "new_string")],
            &[(
                "edits",
                "桌面端 edit_file 不支持一次多处替换（edits[]）；请对每处改动单独调用一次 edit_file，或改用 `apply_patch`（unified diff）",
            )],
        ),
    },
    PortEntry {
        // 同名不同参：Python read_file 支持 offset，桌面端只支持 limit/force。
        // 静默忽略 offset 会让模型读到错误的行区间，必须明确拒绝。
        python: "read_file",
        plan: alias(
            "read_file",
            no_args(),
            no_args(),
            &[(
                "offset",
                "桌面端 read_file 不支持 offset；请用 `grep`/`find_files` 定位行号，或读全文（用 limit 限行数）后再精确修改",
            )],
        ),
    },

    // ── 产物交付 ──────────────────────────────────────────────────────
    PortEntry {
        // Python 的 publish_artifact 语义就是「把工作区里已有文件登记为交付产物」，
        // 桌面端对应 `artifacts` 的 register 动作（产物面板同一份台账）。
        python: "publish_artifact",
        plan: alias(
            "artifacts",
            &[("action", "register")],
            no_args(),
            no_args(),
        ),
    },
    PortEntry {
        python: "create_pptx",
        plan: PortPlan::Unavailable {
            reason: "桌面端没有 create_pptx（结构化 slides 生成器）；office_automation 只能按纯文本创建 PPT，参数形状不同，无法等价映射",
            alternative: "用 `code_exec` 以 python-pptx 生成，或用 `office_automation`（action=create_ppt, path, content）创建后再用 `apply_patch`/脚本补内容",
        },
    },
    PortEntry {
        python: "create_xlsx",
        plan: PortPlan::Unavailable {
            reason: "桌面端没有 create_xlsx（结构化表格生成器）",
            alternative: "用 `code_exec` 以 openpyxl/xlsxwriter 生成，或用 `office_automation`（action=create_excel, path, data）",
        },
    },
    PortEntry {
        python: "create_csv",
        plan: PortPlan::Unavailable {
            reason: "桌面端没有 create_csv 结构化生成器",
            alternative: "CSV 是纯文本：直接用 `write_file` 写（注意引号/转义），或用 `execute_code` 生成",
        },
    },
    PortEntry {
        python: "create_pdf_report",
        plan: PortPlan::Unavailable {
            reason: "桌面端没有 create_pdf_report 生成器",
            alternative: "用 `code_exec`（reportlab/weasyprint）生成，或先写 HTML 再用 `office_automation`/浏览器打印导出 PDF",
        },
    },
    PortEntry {
        python: "read_spreadsheet",
        plan: PortPlan::Unavailable {
            reason: "桌面端没有表格读取工具（网关的 read_spreadsheet 支持 CSV/TSV/XLSX 分表分页）",
            alternative: "用 `execute_code` 以 openpyxl/pandas 读取并打印需要的行列；纯 CSV/TSV 可直接 `read_file`",
        },
    },

    // ── 记忆 ──────────────────────────────────────────────────────────
    PortEntry {
        // 同名不同实：Python 写 MEMORY.md/memory/*.md，桌面端写 SQLite 经验台账。
        python: "memory_save",
        plan: alias(
            "memory_save",
            no_args(),
            &[("content", "body")],
            &[
                ("path", "桌面端记忆是 SQLite 台账，没有 MEMORY.md/memory/*.md 文件路径概念；要写文件记忆请直接用 `write_file` 写 MEMORY.md"),
                ("mode", "桌面端记忆按 signature 幂等更新，没有 append/replace 模式；如需追加请把内容合并进 body 后保存"),
            ],
        ),
    },
    PortEntry {
        python: "memory_search",
        plan: alias(
            "memory_search",
            no_args(),
            &[("max_results", "limit")],
            &[(
                "source",
                "桌面端记忆库只有单一来源（SQLite 经验台账），没有 memory/sessions/all 之分；会话历史请用 `workbench_session`",
            )],
        ),
    },
    PortEntry {
        python: "memory_get",
        plan: PortPlan::Unavailable {
            reason: "桌面端记忆工具集只有 save/search/list，没有按 id 取单条",
            alternative: "用 `memory_search` 按关键词检索，或用 `memory_list`（kind=pattern|decision|pitfall）列出",
        },
    },
    PortEntry {
        python: "memory_delete",
        plan: PortPlan::Unavailable {
            reason: "桌面端记忆工具集没有删除动作",
            alternative: "用同 signature 的 `memory_save` 覆盖旧条目（幂等更新）",
        },
    },

    // ── 版本控制 ──────────────────────────────────────────────────────
    PortEntry {
        python: "git_status",
        plan: PortPlan::Unavailable {
            reason: "桌面端只有聚合工具 `git`（op + path + extra + message），没有 git_status 专用工具",
            alternative: "用 `git`（op=status）",
        },
    },
    PortEntry {
        python: "git_diff",
        plan: PortPlan::Unavailable {
            reason: "桌面端没有 git_diff 专用工具；staged 语义需要显式 --cached，不能静默忽略",
            alternative: "用 `git`（op=diff；只看已暂存改动时传 extra=\"--cached\"）",
        },
    },
    PortEntry {
        python: "git_log",
        plan: PortPlan::Unavailable {
            reason: "桌面端没有 git_log 专用工具",
            alternative: "用 `git`（op=log，条数等选项放 extra，如 extra=\"-n 5\"）",
        },
    },
    PortEntry {
        python: "git_commit",
        plan: PortPlan::Unavailable {
            reason: "桌面端没有 git_commit 专用工具；Python 版本会先按 files 暂存，桌面端 `git` 不代做暂存",
            alternative: "先 `git`（op=add, extra=\"-- <files>\"）暂存，再 `git`（op=commit, message=...）",
        },
    },

    // ── 语音 / 音乐 / 配音（网关供应商专有） ──────────────────────────
    PortEntry {
        python: "tts",
        plan: alias(
            "audio_speak",
            no_args(),
            &[("output_path", "out")],
            no_args(),
        ),
    },
    PortEntry {
        python: "audio_provider_capabilities",
        plan: PortPlan::Unavailable {
            reason: "桌面端没有供应商能力查询工具（网关用它列 TTS/配音可用性）",
            alternative: "直接调用 `audio_speak`/`audio_transcribe`：未配置供应商时会返回明确的未配置错误，不会假成功",
        },
    },
    PortEntry {
        python: "dubbing_generate",
        plan: PortPlan::Unavailable {
            reason: "桌面端没有多语言配音（dubbing）能力",
            alternative: "分步做：`audio_transcribe` 转写 → 翻译 → `audio_speak` 合成；或改用 `video_generate`/`media` 流程",
        },
    },
    PortEntry {
        python: "dubbing_status",
        plan: PortPlan::Unavailable {
            reason: "桌面端没有配音任务状态查询（无 dubbing 作业模型）",
            alternative: "同上：桌面端没有可轮询的配音作业",
        },
    },
    PortEntry {
        python: "dubbing_download",
        plan: PortPlan::Unavailable {
            reason: "桌面端没有配音产物下载（无 dubbing 作业模型）",
            alternative: "同上：桌面端没有可下载的配音作业",
        },
    },
    PortEntry {
        python: "voice_clone",
        plan: PortPlan::Unavailable {
            reason: "桌面端没有声纹克隆能力（无克隆供应商协议实现）",
            alternative: "只能用 `audio_speak` 选择供应商已提供的音色；克隆需在网关侧完成",
        },
    },
    PortEntry {
        python: "voice_convert",
        plan: PortPlan::Unavailable {
            reason: "桌面端没有音色转换能力",
            alternative: "用 `audio_speak` 重新合成目标音色；原音频处理可用 `media`（ffmpeg）",
        },
    },
    PortEntry {
        python: "voice_search",
        plan: PortPlan::Unavailable {
            reason: "桌面端没有音色检索工具",
            alternative: "`audio_speak` 支持直接传 `voice` 名（如 alloy/echo/nova）",
        },
    },
    PortEntry {
        python: "music_generate",
        plan: PortPlan::Unavailable {
            reason: "桌面端没有音乐生成能力（未接音乐供应商）",
            alternative: "已有音频可用 `media` 做拼接/混流；生成音乐需在网关侧完成",
        },
    },
    PortEntry {
        python: "song_generate",
        plan: PortPlan::Unavailable {
            reason: "桌面端没有歌曲生成能力（未接音乐/歌唱供应商）",
            alternative: "同上：人声合成可用 `audio_speak`，歌唱生成需在网关侧完成",
        },
    },

    // ── 调度 / 协作 / 管理面 ──────────────────────────────────────────
    PortEntry {
        python: "cron",
        plan: PortPlan::Unavailable {
            reason: "桌面端的定时任务由 `workbench_schedule` 承载，参数与网关 cron（schedule 对象 + job_kind/session_target）不同，不能按名字直通",
            alternative: "用 `workbench_schedule`：action=cron_list|cron_create|cron_update|cron_remove|cron_run",
        },
    },
    PortEntry {
        python: "subagents",
        plan: PortPlan::Unavailable {
            reason: "桌面端子代理由编排器/工作台团队调度，不作为本地工具暴露",
            alternative: "用 `team_board`（action=members|compositions）查看编队；任务编排走 `workbench_task`",
        },
    },
    PortEntry {
        python: "agents_list",
        plan: PortPlan::Unavailable {
            reason: "桌面端没有 agents_list 工具（代理清单在网关侧）",
            alternative: "用 `team_board`（action=members）查看当前团队",
        },
    },
    PortEntry {
        python: "gateway",
        plan: PortPlan::Unavailable {
            reason: "桌面端没有 gateway 管理工具",
            alternative: "插件/MCP/工具面用 `workbench_registry`；审批与治理用 `workbench_govern`",
        },
    },
    PortEntry {
        python: "meta_invoke",
        plan: PortPlan::Unavailable {
            reason: "桌面端没有 meta-skill 编排调用工具（meta DAG 执行器在网关侧）",
            alternative: "直接 `use_skill` 加载对应技能，按其正文步骤执行",
        },
    },
    PortEntry {
        python: "skill_exec",
        plan: PortPlan::Unavailable {
            reason: "`skill_exec` 是网关 meta-skill DAG 的步骤类型，不是桌面端工具",
            alternative: "用 `use_skill(name=...)` 加载该技能正文并按其步骤执行",
        },
    },
];

/// 查表：Python 工具名对应的落地方式。
pub fn port_entry(name: &str) -> Option<&'static PortEntry> {
    PORT_TABLE.iter().find(|e| e.python == name)
}

/// 派发裁决。
pub enum PortDecision {
    /// 派发到目标工具（`target` 已按桥接表改好参数）。
    Dispatch {
        target: &'static str,
        args: HashMap<String, String>,
        /// 本次调用中被降级忽略的参数说明；空表示没有任何参数被吞掉。
        /// 必须随结果回传给模型，否则「筛选没生效」会被误读成「筛选后没有更多」。
        notes: Vec<String>,
    },
    /// 桌面端不可用：`message` 已是给模型看的完整说明。
    Unavailable { message: String },
    /// 参数无法等价执行：`message` 已是给模型看的完整说明。
    UnsupportedArg { message: String },
}

/// 解析一次调用：未登记的名字返回 `None`（保持「工具不存在」语义）。
pub fn decide(name: &str, args: &HashMap<String, String>) -> Option<PortDecision> {
    let entry = port_entry(name)?;
    match &entry.plan {
        PortPlan::Unavailable {
            reason,
            alternative,
        } => Some(PortDecision::Unavailable {
            message: format!(
                "工具 '{name}' 在桌面端不可用：{reason}。替代路径：{alternative}。\
                 请不要重复调用该工具名。"
            ),
        }),
        PortPlan::Alias {
            target,
            defaults,
            renames,
            reject,
        } => {
            // 先判拒绝：无法等价执行的参数必须在执行前刹车，不能静默丢弃。
            for (key, guidance) in *reject {
                if args.contains_key(*key) {
                    return Some(PortDecision::UnsupportedArg {
                        message: format!(
                            "工具 '{name}' 的参数 '{key}' 在桌面端无法等价执行：{guidance}。\
                             请去掉该参数后重试，或按上述替代路径执行。"
                        ),
                    });
                }
            }
            let mut resolved: HashMap<String, String> = args.clone();
            for (from, to) in *renames {
                if let Some(value) = resolved.remove(*from) {
                    resolved.entry((*to).to_string()).or_insert(value);
                }
            }
            for (key, value) in *defaults {
                resolved
                    .entry((*key).to_string())
                    .or_insert_with(|| (*value).to_string());
            }
            // 降级忽略的参数必须留痕：模型要能知道「这个筛选条件没生效」，
            // 而不是把「全工作区命中」当成「筛选后的结果」。
            let notes = IGNORED_ARGS
                .iter()
                .filter(|(tool, arg, _)| *tool == name && args.contains_key(*arg))
                .map(|(_, _, note)| (*note).to_string())
                .collect();
            Some(PortDecision::Dispatch {
                target,
                args: resolved,
                notes,
            })
        }
    }
}

/// `pyengine` 工具注册表里出现过的工具名快照（`@tool(name=...)`）。
///
/// 用途只有一个：让「技能正文里的工具名覆盖测试」能区分**工具名**与正文里的
/// 普通标识符（参数名、库名、状态字段）。散文里出现 `process`/`image` 这类同名
/// 英文单词不算工具引用，靠这份名单把噪声挡在外面。
pub const PYTHON_TOOL_NAMES: &[&str] = &[
    "agents_list",
    "apply_patch",
    "audio_config",
    "audio_provider_capabilities",
    "background_process",
    "canvas",
    "create_csv",
    "create_pdf_report",
    "create_pptx",
    "create_source",
    "create_xlsx",
    "cron",
    "dubbing_download",
    "dubbing_generate",
    "dubbing_status",
    "edit_file",
    "edit_source",
    "exec_command",
    "execute_code",
    "gateway",
    "git_commit",
    "git_diff",
    "git_log",
    "git_status",
    "glob_search",
    "grep_search",
    "http_request",
    "image",
    "image_generate",
    "install_skill_deps",
    "list_dir",
    "memory_delete",
    "memory_get",
    "memory_save",
    "memory_search",
    "message",
    "meta_invoke",
    "music_generate",
    "nodes",
    "pdf",
    "plan_run_checkpoint",
    "process",
    "publish_artifact",
    "read_file",
    "read_source",
    "read_spreadsheet",
    "request_user_input",
    "retrieve_tool_result",
    "router_control",
    "session_search",
    "session_status",
    "sessions_history",
    "sessions_list",
    "sessions_send",
    "sessions_spawn",
    "sessions_yield",
    "skill_create",
    "skill_delete",
    "skill_edit",
    "skill_install_community",
    "skill_list",
    "skill_search_community",
    "skill_view",
    "song_generate",
    "source_symbols",
    "subagents",
    "submit",
    "submit_plan",
    "tts",
    "voice_clone",
    "voice_convert",
    "voice_search",
    "web_discover",
    "web_fetch",
    "web_search",
    "write_file",
    "write_scratch",
    // 网关 meta-skill DAG 的步骤类型，技能正文会当成工具写出来（“run this skill
    // as `skill_exec`”），所以按工具名对待。
    "skill_exec",
];

/// 是否是 Python 侧工具名。
pub fn is_python_tool(name: &str) -> bool {
    PYTHON_TOOL_NAMES.contains(&name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet, HashMap};
    use std::path::{Path, PathBuf};

    fn desktop_registry() -> (crate::mcp::registry::ToolRegistry, PathBuf) {
        let dir = std::env::temp_dir().join(format!("mgt-port-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut reg = crate::mcp::registry::ToolRegistry::new();
        crate::tools::register_builtin_tools(&mut reg, &dir, None, None, None).unwrap();
        crate::tools::register_skill_tools(&mut reg, dir.join("skills"));
        (reg, dir)
    }

    /// 桌面端**本地真实注册**的工具名（不含桥接别名）。
    ///
    /// 覆盖率断言必须用这个口径：`has_tool` 也认桥接表，拿它当「真的注册了」
    /// 会把别名自证成注册，测试就失去意义。
    fn local_tool_names(reg: &crate::mcp::registry::ToolRegistry) -> BTreeSet<String> {
        reg.describe_local_tools()
            .into_iter()
            .map(|(name, _, _)| name)
            .collect()
    }

    fn args(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
            .collect()
    }

    /// 表本身的完整性：名字不重复、必须是已知 Python 工具名、目标必须真的注册。
    ///
    /// 这条是「不许写空壳」的硬约束：别名指向一个没注册的工具，等于把
    /// 「工具不存在」从技能正文搬进了桥接表，仍然是坏体验。
    #[test]
    fn port_table_is_internally_consistent_and_targets_are_registered() {
        let (reg, dir) = desktop_registry();
        let local = local_tool_names(&reg);
        let mut seen = BTreeSet::new();
        for entry in PORT_TABLE {
            assert!(
                is_python_tool(entry.python),
                "桥接表登记了未知的 Python 工具名 {}（不在 pyengine 工具快照里）",
                entry.python
            );
            assert!(
                seen.insert(entry.python),
                "桥接表重复登记 {}：同一条派发规则只能有一份",
                entry.python
            );
            if let PortPlan::Alias { target, .. } = &entry.plan {
                // 用「本地真实注册」而不是 has_tool：后者也认桥接表，
                // 拿它校验别名目标会把「目标没注册」掩盖成通过。
                assert!(
                    local.contains(*target),
                    "别名 {} 指向的 {} 未在桌面端注册",
                    entry.python,
                    target
                );
            }
        }
        // 降级参数必须挂在真实存在的别名上，否则那段「没生效」的说明永远不会被触发。
        for (tool, arg, note) in IGNORED_ARGS {
            assert!(
                matches!(
                    port_entry(tool).map(|e| &e.plan),
                    Some(PortPlan::Alias { .. })
                ),
                "降级参数 {tool}.{arg} 指向了不存在的别名"
            );
            assert!(
                note.contains("未生效"),
                "降级说明必须点明哪个参数没生效：{note}"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 技能正文里的每个工具名都必须有归宿：要么桌面端真有同名工具，要么在别名表里
    /// 能派发到真实工具，要么在「桌面端不可用」清单里有名有据。
    ///
    /// 数据来自仓库内真实技能语料（与 `use_skill` 读的是同一批文件），不是手写样本。
    #[test]
    fn every_tool_name_used_by_skills_is_mapped_or_explicitly_unavailable() {
        let (reg, dir) = desktop_registry();
        let local = local_tool_names(&reg);
        let corpus = crate::tools::skill_tools::resolve_shipped_skills_dir()
            .expect("仓库内应存在随包技能根（gui/src-tauri/resources/pyengine/.../skills）");

        let mut files: Vec<PathBuf> = Vec::new();
        collect_skill_files(&corpus, &mut files);
        assert!(
            files.len() >= 100,
            "技能语料应至少有 100 个 SKILL.md，实际 {}",
            files.len()
        );

        // 名字 -> 出处（同一个名字可能被多个技能引用，报告里要能定位）
        let mut referenced: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for file in &files {
            let text = std::fs::read_to_string(file).unwrap();
            let skill = file
                .parent()
                .and_then(|p| p.file_name())
                .and_then(|n| n.to_str())
                .unwrap_or("?")
                .to_string();
            for name in declared_requires_tools(&text) {
                referenced.entry(name).or_default().insert(skill.clone());
            }
            for name in backticked_tokens(&text) {
                if is_python_tool(&name) || local.contains(&name) {
                    referenced.entry(name).or_default().insert(skill.clone());
                }
            }
        }

        let mut violations: Vec<String> = Vec::new();
        for (name, skills) in &referenced {
            let registered = local.contains(name);
            let mapped = port_entry(name).is_some();
            if !registered && !mapped {
                violations.push(format!("{name}（出现在 {:?}）", skills));
            }
        }
        assert!(
            violations.is_empty(),
            "以下技能正文工具名在桌面端既没有真实注册、也不在桥接表里（{} 条）:\n{}",
            violations.len(),
            violations.join("\n")
        );

        // 负控：语料里确实存在只能在桥接表里解释的名字，否则这条测试可能因为
        // 抽取规则空转而假绿。
        assert!(
            referenced
                .keys()
                .any(|n| !local.contains(n) && port_entry(n).is_some()),
            "覆盖率测试没有命中任何「仅靠桥接表可解释」的名字，抽取规则可能失效"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 负向用例：桥接表里登记为「桌面端不可用」的名字，必须给出**可执行裁决**，
    /// 而不是返回一个含糊的「工具不存在」。
    #[tokio::test]
    async fn unavailable_tool_returns_clear_desktop_verdict() {
        let (reg, dir) = desktop_registry();
        assert!(reg.has_tool("voice_clone"), "不可用名也应进入派发裁决");
        let result = reg
            .execute_local_tool("voice_clone", &args(&[("source", "a.wav")]))
            .await
            .unwrap();
        match result {
            crate::agent::tool_cycle::ToolResult::Error { message, code } => {
                assert_eq!(code, CODE_UNAVAILABLE, "{message}");
                assert!(message.contains("voice_clone"), "必须点名工具: {message}");
                assert!(message.contains("桌面端"), "必须说明桌面端: {message}");
                assert!(
                    message.contains("替代路径"),
                    "必须给替代路径而不是让模型瞎试: {message}"
                );
            }
            other => panic!("不可用工具必须返回结构化错误，实际 {other:?}"),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 负向用例：完全没登记的名字仍然是「工具不存在」——桥接表不能把拼写错误
    /// 静默吞掉（否则真正的 bug 会被掩盖）。
    #[tokio::test]
    async fn unknown_tool_name_still_fails_loudly() {
        let (reg, dir) = desktop_registry();
        assert!(!reg.has_tool("totally_unknown_tool"));
        let err = reg
            .execute_local_tool("totally_unknown_tool", &HashMap::new())
            .await
            .expect_err("未登记的名字必须报错，不能被桥接表兜底");
        assert!(
            err.to_string().contains("totally_unknown_tool"),
            "错误信息必须点名工具: {err}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 能等价映射的名字必须**真的执行到**目标工具，而不只是名字解析成功。
    #[tokio::test]
    async fn aliased_tool_really_executes_on_desktop() {
        let (reg, dir) = desktop_registry();
        std::fs::write(dir.join("needle.txt"), "alpha\nneedle-line\nomega\n").unwrap();

        // glob_search → glob_file_search（参数 pattern 同名）
        let hit = reg
            .execute_local_tool("glob_search", &args(&[("pattern", "*.txt")]))
            .await
            .unwrap();
        match hit {
            crate::agent::tool_cycle::ToolResult::Success { data, .. } => {
                assert!(data.contains("needle.txt"), "{data}")
            }
            other => panic!("glob_search 应派发成功: {other:?}"),
        }

        // grep_search → grep（pattern 同名、max_results 改名 max）
        let hit = reg
            .execute_local_tool(
                "grep_search",
                &args(&[("pattern", "needle"), ("max_results", "5")]),
            )
            .await
            .unwrap();
        match hit {
            crate::agent::tool_cycle::ToolResult::Success { data, .. } => {
                assert!(data.contains("needle-line"), "{data}")
            }
            other => panic!("grep_search 应派发成功: {other:?}"),
        }

        // edit_file：old_text/new_text → old_string/new_string
        let edited = reg
            .execute_local_tool(
                "edit_file",
                &args(&[
                    ("path", "needle.txt"),
                    ("old_text", "needle-line"),
                    ("new_text", "replaced-line"),
                ]),
            )
            .await
            .unwrap();
        assert!(
            matches!(edited, crate::agent::tool_cycle::ToolResult::Success { .. }),
            "{edited:?}"
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("needle.txt")).unwrap(),
            "alpha\nreplaced-line\nomega\n"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 参数无法等价执行时必须**在执行前**拒绝，且拒绝信息给出可执行替代；
    /// 不能静默丢弃参数后按不同语义执行（那会变成“看起来成功”的错结果）。
    #[tokio::test]
    async fn unsupported_arg_is_rejected_before_execution() {
        let (reg, dir) = desktop_registry();

        // exec_command 的 env 覆盖在桌面端无等价物
        let res = reg
            .execute_local_tool(
                "exec_command",
                &args(&[("command", "echo hi"), ("env", "{\"A\":\"1\"}")]),
            )
            .await
            .unwrap();
        match res {
            crate::agent::tool_cycle::ToolResult::Error { message, code } => {
                assert_eq!(code, CODE_UNSUPPORTED_ARG, "{message}");
                assert!(message.contains("env"), "{message}");
            }
            other => panic!("不稳定参数必须被拒绝，实际 {other:?}"),
        }

        // read_file 的 offset：桌面端不支持，静默忽略会读到错误行区间
        std::fs::write(dir.join("big.txt"), "1\n2\n3\n").unwrap();
        let res = reg
            .execute_local_tool("read_file", &args(&[("path", "big.txt"), ("offset", "2")]))
            .await
            .unwrap();
        match res {
            crate::agent::tool_cycle::ToolResult::Error { message, code } => {
                assert_eq!(code, CODE_UNSUPPORTED_ARG, "{message}");
                assert!(message.contains("offset"), "{message}");
            }
            other => panic!("offset 必须被明确拒绝，实际 {other:?}"),
        }

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 降级忽略的筛选参数必须在结果里留痕：模型要能读到「哪个参数没生效、
    /// 范围变成了什么」，否则会把「全工作区命中」当成「筛选后的结果」。
    /// 反过来，没有参数被忽略时不得多出任何提示（避免噪音提示淹没真实错误）。
    #[tokio::test]
    async fn ignored_filter_args_are_disclosed_in_result() {
        let (reg, dir) = desktop_registry();
        std::fs::write(dir.join("keep.rs"), "needle\n").unwrap();
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("sub/other.py"), "needle\n").unwrap();

        // 对照：没有参数被忽略 → 结果里不得出现提示
        let (clean, meta) = success_parts(
            reg.execute_local_tool("glob_search", &args(&[("pattern", "*.rs")]))
                .await
                .unwrap(),
        );
        assert!(!clean.contains("[note]"), "未降级时不得有提示: {clean}");
        assert!(!clean.contains("未生效"), "未降级时不得有提示: {clean}");
        assert!(
            !meta.contains_key("port_notes"),
            "未降级时不得写元数据: {meta:?}"
        );

        // glob_search.path 被忽略：必须说清 path 没生效 + 范围变成整个工作区
        let (degraded, meta) = success_parts(
            reg.execute_local_tool(
                "glob_search",
                &args(&[("pattern", "*.rs"), ("path", "sub")]),
            )
            .await
            .unwrap(),
        );
        assert!(degraded.contains("[note]"), "降级必须有提示: {degraded}");
        assert!(degraded.contains("'path'"), "必须点名参数: {degraded}");
        assert!(degraded.contains("未生效"), "必须说明没生效: {degraded}");
        assert!(
            degraded.contains("整个工作区"),
            "必须说明范围变成了什么: {degraded}"
        );
        // path 没生效的实证：sub/ 以外的文件也进了结果
        assert!(
            degraded.contains("keep.rs"),
            "范围应扩大到全工作区: {degraded}"
        );
        assert!(
            meta.get("port_notes").is_some_and(|n| n.contains("'path'")),
            "元数据也要能结构化取到降级说明: {meta:?}"
        );

        // grep_search.include / offset 被忽略：各自都要点名
        let (degraded, _) = success_parts(
            reg.execute_local_tool(
                "grep_search",
                &args(&[("pattern", "needle"), ("include", "*.rs")]),
            )
            .await
            .unwrap(),
        );
        assert!(degraded.contains("'include'"), "{degraded}");
        assert!(degraded.contains("未生效"), "{degraded}");
        assert!(
            degraded.contains("sub/other.py"),
            "include 没生效，跨类型文件也应命中: {degraded}"
        );

        let (degraded, _) = success_parts(
            reg.execute_local_tool(
                "grep_search",
                &args(&[("pattern", "needle"), ("offset", "1")]),
            )
            .await
            .unwrap(),
        );
        assert!(degraded.contains("'offset'"), "{degraded}");
        assert!(
            degraded.contains("第 1 条"),
            "必须说明分页起点回到了开头: {degraded}"
        );

        // 对照：grep 不带被忽略参数 → 不得有提示
        let (clean, _) = success_parts(
            reg.execute_local_tool("grep_search", &args(&[("pattern", "needle")]))
                .await
                .unwrap(),
        );
        assert!(!clean.contains("[note]"), "未降级时不得有提示: {clean}");

        let _ = std::fs::remove_dir_all(&dir);
    }

    fn success_parts(
        result: crate::agent::tool_cycle::ToolResult,
    ) -> (String, HashMap<String, String>) {
        match result {
            crate::agent::tool_cycle::ToolResult::Success { data, metadata } => (data, metadata),
            other => panic!("应执行成功: {other:?}"),
        }
    }

    /// publish_artifact 的语义（把已有文件登记进产物面板）在桌面端由
    /// `artifacts(action=register)` 承载：默认值必须补上，而不是让必填 action 缺失。
    #[test]
    fn publish_artifact_fills_artifact_register_action() {
        let decision = decide("publish_artifact", &args(&[("path", "out/report.pdf")]))
            .expect("publish_artifact 必须有桥接记录");
        match decision {
            PortDecision::Dispatch {
                target,
                args,
                notes,
            } => {
                assert_eq!(target, "artifacts");
                assert_eq!(
                    args.get("action").map(String::as_str),
                    Some("register"),
                    "必须补上 register 动作"
                );
                assert_eq!(args.get("path").map(String::as_str), Some("out/report.pdf"));
                assert!(notes.is_empty(), "没有参数被忽略时不得产生提示: {notes:?}");
            }
            _ => panic!("publish_artifact 应派发到 artifacts"),
        }
        // 调用方显式给出的 action 不得被默认值覆盖
        let decision = decide(
            "publish_artifact",
            &args(&[("path", "a.html"), ("action", "list")]),
        )
        .unwrap();
        match decision {
            PortDecision::Dispatch { args, .. } => {
                assert_eq!(args.get("action").map(String::as_str), Some("list"))
            }
            _ => panic!("应派发"),
        }
    }

    // ── 语料抽取（纯函数，便于单测） ────────────────────────────────

    fn collect_skill_files(root: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(root) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                collect_skill_files(&path, out);
            } else if path.file_name().and_then(|n| n.to_str()) == Some("SKILL.md") {
                out.push(path);
            }
        }
    }

    /// frontmatter 里的 `requires_tools:` 清单（缩进的 `- name` 行）。
    fn declared_requires_tools(text: &str) -> Vec<String> {
        let mut names = Vec::new();
        let mut in_block = false;
        let mut opened = false;
        for line in text.lines() {
            if line.trim() == "---" {
                if opened {
                    break; // frontmatter 结束
                }
                opened = true;
                continue;
            }
            if !opened {
                continue;
            }
            let trimmed = line.trim();
            if trimmed == "requires_tools:" {
                in_block = true;
                continue;
            }
            if in_block {
                if let Some(rest) = trimmed.strip_prefix("- ") {
                    let name = rest.trim().trim_matches('"').trim_matches('\'').trim();
                    if !name.is_empty() {
                        names.push(name.to_string());
                    }
                    continue;
                }
                // 缩进块结束（遇到别的 key 或 frontmatter 结束）
                if !trimmed.is_empty() {
                    in_block = false;
                }
            }
        }
        names
    }

    /// 反引号里的标识符（`execute_code` 这种），只保留 snake_case 形状。
    fn backticked_tokens(text: &str) -> Vec<String> {
        let mut out = Vec::new();
        for line in text.lines() {
            let parts: Vec<&str> = line.split('`').collect();
            for (index, part) in parts.iter().enumerate() {
                if index % 2 == 0 {
                    continue;
                }
                let token = part.trim();
                let mut chars = token.chars();
                let Some(first) = chars.next() else { continue };
                if !first.is_ascii_lowercase() {
                    continue;
                }
                if token.len() < 3 || token.len() > 40 {
                    continue;
                }
                if !token
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
                {
                    continue;
                }
                out.push(token.to_string());
            }
        }
        out
    }
}
