//! 自省型提问的轻量直答路径（A1）。
//!
//! 真机缺陷：在 `/control/chat` 里问「请用一句话介绍你自己，并说明你当前使用的
//! 模型名称」，模型走了 20 步工具回路（214 秒、约 20 万 token），中途用
//! `netstat` / `Get-Process` 探测本机，还撞上高危审批 90 秒超时；答完仍然说不清
//! 自己用的是哪个模型。
//!
//! 根因有三层：
//! 1. 身份 / 模型名 / 能力说明属于**已有元信息**可以回答的问题，却挂在完整工具面上；
//! 2. 模型拿不到权威的模型名，只能靠 shell 探测本机来「找证据」；
//! 3. 探测被审批 fail-closed 拒绝后，结果只回了「未执行」，模型继续重试直到耗满回合。
//!
//! 本模块只做三件确定性的小事（全部纯函数，便于单测）：
//! - [`classify`]：识别「自我介绍 / 模型名 / 能力说明」这类自省提问；
//! - [`direct_answer_with`]：用**已配置元信息**直接拼出答案（不调模型、不挂工具）；
//! - [`self_probe_denial`]：直答轮里拒绝 `netstat` / `Get-Process` / `ps` 这类
//!   探测本机的 shell 命令，并明确要求模型直接作答而不是重试。
//!
//! 诚实边界：模型名取自**生效配置**（`Config::model.model_name` / `provider`，
//! 即本轮真正发请求的值），不是从模型自述或文件猜测。读不到就如实说读不到。

use crate::persistence::config::Config;

/// 自省提问的长度上限（字符）。超过即视为可能夹带真实任务，交回完整回路。
const MAX_INTROSPECTION_CHARS: usize = 160;

/// 身份类措辞。
const IDENTITY_PATTERNS: &[&str] = &[
    "介绍你自己",
    "介绍一下你自己",
    "自我介绍",
    "你是谁",
    "你叫什么",
    "你的名字",
    "who are you",
    "introduce yourself",
    "your name",
];

/// 模型身份类措辞。
const MODEL_PATTERNS: &[&str] = &[
    "模型名称",
    "什么模型",
    "哪个模型",
    "用的什么模型",
    "使用的模型",
    "当前模型",
    "模型名",
    "model name",
    "which model",
    "what model",
];

/// 能力说明类措辞。
const CAPABILITY_PATTERNS: &[&str] = &[
    "你能做什么",
    "你会什么",
    "你能干什么",
    "你有什么能力",
    "能做什么",
    "有什么能力",
    "能力范围",
    "功能有哪些",
    "what can you do",
    "capabilities",
];

/// 真实任务信号：命中任意一个就不走直答（宁可多给工具，也不吞掉用户的任务）。
///
/// 刻意**不**包含 `工具` / `技能` 这类词：`你能调用哪些工具` 仍属能力说明，
/// 可以用配置元信息回答，不该掉回工具回路。
const TASK_HINTS: &[&str] = &[
    "帮我做",
    "帮我写",
    "帮我查",
    "帮忙做",
    "帮我改",
    "做一个",
    "写一个",
    "生成一个",
    "创建",
    "修改",
    "重构",
    "运行",
    "执行",
    "搜索",
    "检索",
    "查一下",
    "查找",
    "下载",
    "安装",
    "部署",
    "翻译",
    "画一个",
    "设计",
    "测试",
    "编译",
    "构建",
    "提交",
    "发送",
    "文件",
    "目录",
];

/// 自省提问的类别（可同时命中多类）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct IntrospectionKind {
    /// 自我介绍 / 身份
    pub identity: bool,
    /// 当前模型名称
    pub model: bool,
    /// 能力说明
    pub capability: bool,
}

impl IntrospectionKind {
    /// 是否至少命中一类。
    pub fn any(self) -> bool {
        self.identity || self.model || self.capability
    }
}

/// 识别自省提问；不属于自省时返回 `None`。
pub fn classify(request: &str) -> Option<IntrospectionKind> {
    let text = request.trim();
    if text.is_empty() || text.chars().count() > MAX_INTROSPECTION_CHARS {
        return None;
    }
    let lowered = text.to_lowercase();
    if TASK_HINTS.iter().any(|hint| lowered.contains(hint)) {
        return None;
    }
    let kind = IntrospectionKind {
        identity: IDENTITY_PATTERNS.iter().any(|p| lowered.contains(p)),
        model: MODEL_PATTERNS.iter().any(|p| lowered.contains(p)),
        capability: CAPABILITY_PATTERNS.iter().any(|p| lowered.contains(p)),
    };
    kind.any().then_some(kind)
}

/// 是否是自省型提问（供工具回路做探测命令守卫）。
pub fn is_self_introspection_request(request: &str) -> bool {
    classify(request).is_some()
}

/// 直答所需的事实（从生效配置读取，纯数据，便于单测注入）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntrospectionFacts {
    /// 生效模型名（`Config::model.model_name`）
    pub model: String,
    /// 生效提供商（`Config::model.provider`）
    pub provider: String,
    /// 模型名来源（`config.yaml` / `模型档案 <id>` / `环境变量 MARGUERITE_MODEL`）
    pub model_source: String,
}

impl IntrospectionFacts {
    /// 从生效配置读取。模型名为空时如实返回空，不编造默认值。
    pub fn from_config(config: &Config) -> Self {
        let model = config.model.model_name.trim().to_string();
        let provider = config.model.provider.trim().to_string();
        let model_source = model_source();
        Self {
            model,
            provider,
            model_source,
        }
    }
}

/// 模型名的真实来源（只读判断，不猜）。
fn model_source() -> String {
    if std::env::var("MARGUERITE_MODEL")
        .map(|v| !v.trim().is_empty())
        .unwrap_or(false)
    {
        return "环境变量 MARGUERITE_MODEL".to_string();
    }
    match Config::active_profile_identity() {
        Some((id, _, _, _)) if !id.trim().is_empty() => format!("模型档案 {id}"),
        _ => "config.yaml".to_string(),
    }
}

/// 生成直答文本；不属于自省提问时返回 `None`。
///
/// 生产入口：[`direct_answer`]（读配置后调用本函数）。
pub fn direct_answer_with(
    request: &str,
    facts: &IntrospectionFacts,
    tool_names: &[String],
    skills: usize,
    mcp: usize,
) -> Option<String> {
    let kind = classify(request)?;
    let wants_one_sentence = request.contains("一句话");
    let model_text = if facts.model.is_empty() {
        "当前没有配置可用的模型名（配置项 `model.model_name` 为空）".to_string()
    } else if facts.provider.is_empty() {
        format!("当前使用的模型是 `{}`", facts.model)
    } else {
        format!(
            "当前使用的模型是 `{}`（提供商：{}；来源：{}）",
            facts.model, facts.provider, facts.model_source
        )
    };

    let capability_text = || {
        let labels = surface_labels(tool_names);
        let label_text = if labels.is_empty() {
            "没有暴露任何工具".to_string()
        } else {
            labels.join("、")
        };
        let mut line = format!(
            "当前会话可调用的工具 {} 个（{}）；技能 {} 个；MCP 配置 {} 个。",
            tool_names.len(),
            label_text,
            skills,
            mcp
        );
        if labels.is_empty() {
            line.push_str("此时只能基于已有知识回答；需要外部动作时请明确说明。");
        }
        line
    };

    if kind.identity || kind.model {
        let intro = if kind.identity {
            "我是 Marguerite（玛格丽特）智能体工作台里的 AI 助手，负责理解目标、编排工具并交付可验证的结果"
        } else {
            "我是 Marguerite（玛格丽特）智能体工作台里的 AI 助手"
        };
        if kind.capability {
            return Some(if wants_one_sentence {
                format!("{intro}；{model_text}；{}", capability_text())
            } else {
                format!("{intro}。\n\n{model_text}。\n\n{}", capability_text())
            });
        }
        return Some(if wants_one_sentence {
            format!("{intro}；{model_text}。")
        } else {
            format!("{intro}。\n\n{model_text}。")
        });
    }

    // 只剩能力说明。
    Some(capability_text())
}

/// 生产入口：读生效配置后生成直答文本。
pub fn direct_answer(
    request: &str,
    config: &Config,
    tool_names: &[String],
    skills: usize,
    mcp: usize,
) -> Option<String> {
    classify(request)?;
    let facts = IntrospectionFacts::from_config(config);
    direct_answer_with(request, &facts, tool_names, skills, mcp)
}

/// 从真实工具名推导能力标签（只列**当前真的能调用**的面）。
fn surface_labels(names: &[String]) -> Vec<&'static str> {
    let has = |needle: &str| names.iter().any(|n| n.contains(needle));
    let mut out: Vec<&'static str> = Vec::new();
    if names.iter().any(|n| n.starts_with("browser")) {
        out.push("浏览器操作");
    }
    if has("computer_use") {
        out.push("桌面操控");
    }
    if has("shell_exec") || has("terminal") {
        out.push("终端命令");
    }
    if has("write_file") || has("read_file") || has("edit_file") || has("apply_patch") {
        out.push("文件读写");
    }
    if has("web_search") || has("web_fetch") {
        out.push("联网检索");
    }
    if has("office_automation") {
        out.push("Office 文档");
    }
    if has("image_generate") || has("video_generate") {
        out.push("图像/视频生成");
    }
    if has("kb_search") || has("kb_ingest") {
        out.push("本地知识库");
    }
    if has("list_skills") || has("use_skill") {
        out.push("技能调用");
    }
    out
}

/// 会被视为「探测本机来回答自身问题」的 shell 命令特征。
///
/// 只针对进程 / 端口枚举这一类 —— 它们对任务本身通常也有用，所以只在
/// **直答轮**（自省提问 / 寒暄直答）拦截，不改变普通任务的执行口径。
const SELF_PROBE_PATTERNS: &[&str] = &[
    "netstat",
    "get-process",
    "get-nettcpconnection",
    "net-tcpconnection",
    "tasklist",
    "lsof",
    "ps aux",
    "ps -ef",
    "ps -",
    "pgrep",
    "wmic process",
    "processlist",
];

/// 直答轮里的自省探测命令守卫。
///
/// 返回 `Some((code, message))` 表示拒绝执行；`message` 会作为工具结果回灌模型，
/// 明确要求它直接作答，避免「被拒绝 → 换个命令重试」的死循环。
pub fn self_probe_denial(request: &str, tool: &str, arguments: &str) -> Option<(String, String)> {
    let lower_tool = tool.to_lowercase();
    if !(lower_tool.contains("shell") || lower_tool.contains("terminal")) {
        return None;
    }
    let direct_turn = is_self_introspection_request(request)
        || crate::agent::tool_schema::is_direct_answer_request(request);
    if !direct_turn {
        return None;
    }
    let haystack = arguments.to_lowercase();
    if !SELF_PROBE_PATTERNS.iter().any(|p| haystack.contains(p)) {
        return None;
    }
    Some((
        "SELF_PROBE_DENIED".to_string(),
        "已拒绝：本轮是自省型直答，禁止用 shell 探测本机（netstat / Get-Process / ps 等）。\
模型名与能力信息由生效配置提供；请直接作答，不要重试同类命令，也不要再尝试其它探测方式。"
            .to_string(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts() -> IntrospectionFacts {
        IntrospectionFacts {
            model: "deepseek-v4-flash".to_string(),
            provider: "deepseek".to_string(),
            model_source: "config.yaml".to_string(),
        }
    }

    fn names(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn classifies_the_reported_self_intro_question() {
        let text = "请用一句话介绍你自己，并说明你当前使用的模型名称";
        let kind = classify(text).expect("实测失败提问必须命中山省直答");
        assert!(kind.identity);
        assert!(kind.model);
        assert!(!kind.capability);
    }

    #[test]
    fn classifies_model_and_capability_questions() {
        assert!(classify("你现在用的是什么模型？").unwrap().model);
        assert!(classify("你是什么模型").unwrap().model);
        assert!(classify("你能做什么？").unwrap().capability);
        assert!(classify("介绍一下你的能力范围").unwrap().capability);
        assert!(classify("what can you do?").unwrap().capability);
        assert!(classify("which model are you using").unwrap().model);
    }

    #[test]
    fn real_tasks_are_never_direct_answered() {
        for text in [
            "帮我写一个自我介绍页面",
            "帮我查一下今天桂林的天气",
            "请介绍你自己并写一份 Markdown 文件",
            "你能做什么？帮我做一个 PPT",
            "介绍一下这个仓库的结构",
        ] {
            assert!(classify(text).is_none(), "真实任务不得走直答：{text}");
        }
        assert!(classify("").is_none());
        let long = format!("介绍一下你自己。{}", "补充说明".repeat(50));
        assert!(classify(&long).is_none(), "超长请求必须保留完整回路");
    }

    #[test]
    fn identity_answer_uses_configured_model_not_model_self_report() {
        let answer = direct_answer_with(
            "请用一句话介绍你自己，并说明你当前使用的模型名称",
            &facts(),
            &names(&["read_file", "shell_exec"]),
            12,
            2,
        )
        .expect("必须给出直答");
        assert!(answer.contains("deepseek-v4-flash"), "{answer}");
        assert!(answer.contains("deepseek"), "{answer}");
        assert!(answer.contains("config.yaml"), "{answer}");
        // 「一句话」请求 → 单行，不展开成多段。
        assert!(!answer.contains('\n'), "一句话请求不应输出多段：{answer}");
    }

    #[test]
    fn capability_answer_lists_only_real_surfaces_and_counts() {
        let answer = direct_answer_with(
            "你能做什么？",
            &facts(),
            &names(&["read_file", "write_file", "shell_exec", "web_search"]),
            3,
            1,
        )
        .unwrap();
        assert!(answer.contains('4'), "{answer}");
        assert!(answer.contains("文件读写"));
        assert!(answer.contains("终端命令"));
        assert!(answer.contains("联网检索"));
        assert!(
            !answer.contains("桌面操控"),
            "未暴露的能力不得声称：{answer}"
        );
    }

    #[test]
    fn empty_tool_face_is_reported_honestly() {
        let answer = direct_answer_with("你能做什么？", &facts(), &[], 0, 0).unwrap();
        assert!(answer.contains("没有暴露任何工具"), "{answer}");
        assert!(answer.contains('0'));
    }

    #[test]
    fn empty_model_name_is_reported_as_missing_not_invented() {
        let mut empty = facts();
        empty.model.clear();
        let answer = direct_answer_with("你当前使用的模型名称是什么", &empty, &[], 0, 0).unwrap();
        assert!(answer.contains("没有配置可用的模型名"), "{answer}");
    }

    #[test]
    fn rejects_self_probe_commands_in_direct_answer_turns() {
        for cmd in [
            r#"{"command":"netstat -ano | findstr 18790"}"#,
            r#"{"command":"Get-Process marguerite-gui"}"#,
            r#"{"command":"Get-NetTCPConnection -State Listen"}"#,
            r#"{"command":"ps aux | grep marguerite"}"#,
            r#"{"command":"tasklist /v"}"#,
        ] {
            assert!(
                self_probe_denial(
                    "请用一句话介绍你自己，并说明你当前使用的模型名称",
                    "shell_exec",
                    cmd
                )
                .is_some(),
                "自省直答轮的探测命令必须拒绝：{cmd}"
            );
        }
        // 普通任务里的同一条命令不拦（口径只作用于直答轮）。
        assert!(
            self_probe_denial("帮我检查 18790 端口占用", "shell_exec", "netstat -ano").is_none()
        );
        // 非探测命令即使在直答轮也放行（不会误杀）。
        assert!(self_probe_denial("你好", "shell_exec", "echo hi").is_none());
        // 非 shell 工具不受影响。
        assert!(self_probe_denial("你是谁", "read_file", "netstat.log").is_none());
    }
}
