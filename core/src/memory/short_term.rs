//! 短期记忆：跨会话的全文搜索
//!
//! 使用 SQLite FTS5 实现跨会话的全文搜索能力。
//! 借鉴 混合检索引擎 sessionDB 设计。
//!
//! Schema 对齐说明（R6 单一权威来源）：
//! 本表的权威 schema 定义在 `persistence/session.rs` 的 `sessions` 表。
//! 此处使用 `short_term_sessions` 表名（而非 `sessions`）以避免
//! 跨数据库文件的同名表 schema 漂移。列 `state` / `tokens_used`
//! 与权威定义保持一致，供 FTS5 搜索结果过滤使用。

use std::path::{Path, PathBuf};

use anyhow::Result;
use chrono::Utc;
use rusqlite::{Connection, OptionalExtension};

use crate::memory::lexical;
use crate::persistence::config::Config;
use crate::types::Message;

/// 会话检索快照/滚动摘要（结构名与 `summary` 字段为兼容既有 RPC/库 schema 而保留）
#[derive(Debug, Clone)]
pub struct SessionSummary {
    /// 会话 ID
    pub session_id: String,
    /// 默认是调用方传入的末条快照；显式开启滚动摘要后为带来源 ref 的 v1 文本
    pub summary: String,
    /// 消息数量
    pub message_count: usize,
    /// 创建时间
    pub created_at: String,
    /// 更新时间
    pub updated_at: String,
    /// FTS5 搜索排名
    pub rank: Option<f64>,
}

/// 默认留存上限（配置项 `memory.short_term_max_sessions` 缺席时的回落值）。
///
/// 旧值 **50** 意味着每轮沉淀占一个槽位、第 51 场会话起最早的会话连内容带索引一起消失 ——
/// 「跑两周就把自己检索不回来了」，而且消失是静默的（检索只会回「没有」）。
pub const DEFAULT_MAX_SESSIONS: usize = 2000;

/// FTS5 的运算符词元。
///
/// 它们出现在**查询**里时不是数据而是语法。⚠️ 实测 SQLite 对此**一个错误都不抛**，
/// 只是静默改语义（未加引号的 `session_id:s1` 会当成**列选择器**生效），所以调用方看到的
/// 是一次「正常但不符合预期」的检索，谁也不会怀疑查询语法 —— 见
/// `user_text_never_reaches_the_fts_query_parser`。逐词元加引号后这些词本身已经退化成普通
/// 词元，仍然剔除它们，是因为它们作为**数据**也只贡献噪声：`and/or/not` 本就是停用词
/// （`content_words` 已滤），`near` 则是这四个里唯一不是停用词的那个语法词，留着它等于
/// 允许一次「文档里恰好写着 near」的假命中。
const FTS_OPERATOR_WORDS: &[&str] = &["and", "or", "not", "near"];

/// 单条查询最多编译多少个词元。
///
/// 表达式的项数受 SQLite 约束，超限是**报错**而不是降级；截断只会放宽条件
/// （OR 链少几个尾部词元），不会静默改语义。
const MAX_QUERY_TERMS: usize = 32;

/// 索引用的归一化副本：写入的是**空格分隔的词元流**，与查询侧同一个分词器。
///
/// FTS5 的 unicode61 把一整段没有空格的中文当成**一个** token，所以旧 schema 下
/// 中文摘要对中文查询 0 命中（实测 fts5 hit@5 = **0.0%**）。把分词结果落成文本再索引，
/// 中文才第一次进得了全文检索。原始 `summary` 列一字不改，展示字段不受影响。
fn normalize_for_index(text: &str) -> String {
    lexical::tokens(text).join(" ")
}

/// 丢掉「非 ascii 单字」词元：中文双字以上才带区分度，单字（技/术/方）在 bm25 里是噪声源。
/// 拉丁单字符词元（a、i）本来就是真实词，留着。
pub(crate) fn drop_cjk_unigrams(terms: &[String]) -> Vec<String> {
    terms
        .iter()
        .filter(|t| t.is_ascii() || t.chars().count() > 1)
        .cloned()
        .collect()
}

/// 剔除运算符词、去重、截断到 `MAX_QUERY_TERMS`。
///
/// 两条词元管道（[`query_terms`] / [`content_terms`]）共用同一次过滤，
/// 「测的」与「跑的」因此不可能各走各的口径。
fn compile(ts: Vec<String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    ts.into_iter()
        .filter(|t| !FTS_OPERATOR_WORDS.contains(&t.as_str()))
        .filter(|t| seen.insert(t.clone()))
        .take(MAX_QUERY_TERMS)
        .collect()
}

/// **全词元**口径：不过停用词，只剔运算符/去重/截断。
///
/// 单独列出来是为了让探针能把它和实词口径并排测 —— 实测它做 AND 全库 0 命中、
/// 做 OR 精度只有 0.409（停用词碰撞），所以**不是**生产口径。
pub(crate) fn query_terms(query: &str) -> Vec<String> {
    compile(lexical::tokens(query))
}

/// **实词**口径：去停用词、去纯数字、去单拉丁字母，可选是否保留中文单字。
pub(crate) fn content_terms(query: &str, keep_cjk_unigrams: bool) -> Vec<String> {
    let words = lexical::content_words(query);
    compile(if keep_cjk_unigrams {
        words
    } else {
        drop_cjk_unigrams(&words)
    })
}

/// 词元 → FTS5 表达式：逐词元加引号后用 `join` 连接。
///
/// 不引号时 `and/or/not/near`、`:`、`*`、`"` 会被 FTS5 当语法解析，而 SQLite 对语义被
/// 静默改写**一个错误都不抛**（见 [`FTS_OPERATOR_WORDS`] 上方注释）。逐词元加引号后它们
/// 一律只是数据。
/// ⚠️ 词元里永远不会有裸 `"` —— `tokens()` 只产出拉丁字母数字与非 ascii 字母。
pub(crate) fn to_expression(terms: &[String], join: &str) -> String {
    terms
        .iter()
        .map(|t| format!("\"{t}\""))
        .collect::<Vec<_>>()
        .join(join)
}

/// 把用户文本编译成 FTS5 表达式；**没有词元时返回 `None`**（调用方如实返回空结果，
/// 绝不退化成「匹配全部」）。
///
/// # 口径（四个自由度，全部由实测选定，见 `docs/prd/2026-10-29-memory-substrate-retrieval-fix.md` §D4）
///
/// 夹具 75 条语料 / 45 条查询 / K=5 的并排测量（`memory::recall_probe` 的 FTS 档常驻复现，
/// 「探针档位」那一列就是报告 `d4_fts_join_modes.txt` 里的段名；只有 `production` 那行
/// 由 `d4_fts_join_mode_measurement` 末尾的棘轮断言钉住，其余四行是参照系）：
///
/// | 口径 | 探针档位 | hit@5 | 饿死 | 注入精度 p |
/// |---|---|---|---|---|
/// | **AND + 全词元**（首版拍的） | `and` | **0.0%** | 45 | 0.000 |
/// | OR + 全词元 | `or` | 88.9% | 0 | 0.409 |
/// | AND 不中再 OR | `and_then_or` | 88.9% | 0 | 0.409（与 `or` **逐档相同**：AND 从不命中，白跑一次查询） |
/// | OR + 实词（含中文单字） | `or_content` | 77.8% | 5 | 0.547 |
/// | **OR + 实词 + 去中文单字**（本函数） | `production` | 75.6% | 6 | **0.663** |
/// | 参照：`loose` 关键词基线 | — | 77.8% | 5 | 0.557 |
/// | 参照：`tiered` 分层通路 | — | 77.8% | 5 | 0.655 |
///
/// - **连接符只能是 OR。** AND 在**中英文都是 0 命中**：它要求每个词元都出现，而查询是疑问句
///   （`why does the …`）、语料是陈述句，`why/does` 根本不在文档里。中文那边同理 ——
///   双字分词让「技术方案设计」的 AND 链要求 `案设` 相邻出现，多带一个词就全丢。
///   首版只在真实库上探过 `配置`、`技术方案` 这类**两词查询**，正好落在 AND 还能命中的区间里，
///   于是把 0/45 的口径当成了可用口径 —— 这是「单点测量给结论」的代价。
/// - **词元只取实词。** 全词元 OR 的「命中」里有一批是停用词碰撞：`hard·paraphrase` 档显示
///   62.5% 命中、精度 **0.125**（每投十行错八行），而那档的查询与同族语料**零实词重合**（夹具自证）。
/// - **中文单字不进查询。** 「本地全绿但干净构建其实是坏的」这条与 `zh-gate` 族只共享
///   `坏`、`全` 两个单字，去掉后它如实饿死 —— 与 P0 从 `tiered` 拆掉「凑数注入」是同一条原则。
///   代价是全库 hit@5 少 2.2 个百分点，且少掉的正是那条假命中。
/// - **只有摘要参与匹配。** 虚表把 `session_id` 声明成 `UNINDEXED`：id 形如
///   `agent:main:webchat:…`，一旦进索引，`agent`/`main` 这类词就能靠 **id** 命中整表，
///   查询与摘要写的是什么毫无关系。旧 AND 口径把它藏住了（要求所有词元同现），
///   换 OR 之后 `session_id:s1` 立刻回 `["s1"]` —— 由测试
///   `session_id_is_not_a_searchable_column` 与 `init_rebuilds_an_fts_table_that_indexes_the_session_id`
///   各钉一次。
///
/// 回落分支（实词被滤空时退回全词元）留给「单字查询」：`坏` 这类一条实词都没有，
/// 但不该因此什么都搜不到。
pub(crate) fn match_expression(query: &str) -> Option<String> {
    let mut terms = content_terms(query, false);
    if terms.is_empty() {
        terms = query_terms(query);
    }
    (!terms.is_empty()).then(|| to_expression(&terms, " OR "))
}

/// 表里是否有某列。对 FTS5 **虚表同样有效**（实测 `pragma_table_info` 会列出虚表声明的列），
/// 所以虚表的列名可以直接当作「索引的是哪一列」的判据。
fn column_exists(db: &Connection, table: &str, column: &str) -> Result<bool> {
    Ok(db
        .prepare("SELECT 1 FROM pragma_table_info(?1) WHERE name = ?2 LIMIT 1")?
        .exists(rusqlite::params![table, column])?)
}

/// 留存上限（配置项 `memory.short_term_max_sessions`）。
///
/// 放在**构造点**而不是 `new()` 里：单元测试因此不会读到真实用户配置
/// （AGENTS.md §4：配置目录与凭据目录同源，测试碰它就是未定义行为）。
pub fn max_sessions_from_config() -> usize {
    Config::load()
        .map(|c| c.memory.short_term_max_sessions)
        .unwrap_or(DEFAULT_MAX_SESSIONS)
        .max(1)
}

/// 滚动摘要格式版本与输出上限。格式只承载抽取原文与来源 ref，不生成无法核对的新事实。
const ROLLING_SUMMARY_HEADER: &str = "## 短期滚动摘要 v1";
const ROLLING_SUMMARY_MAX_CHARS: usize = 6000;
const ROLLING_SUMMARY_BOUNDED_CHARS: usize = 600;
const ROLLING_MESSAGE_HEAD: usize = 400;
const ROLLING_MESSAGE_TAIL: usize = 200;

#[derive(Debug, Clone)]
struct RollingItem {
    section: String,
    reference: String,
    text: String,
}

fn rolling_message_parts(message: &Message) -> (&'static str, String) {
    match message {
        Message::User { content, .. } => ("user", content.clone()),
        Message::Assistant { content, .. } => ("assistant", content.clone()),
        Message::System { content, .. } => ("system", content.clone()),
        Message::Tool { name, output, .. } => ("tool", format!("[{name}] {output}")),
    }
}

fn rolling_snip(text: &str) -> String {
    // v1 是逐行结构：先把原始消息折成一行，避免下一轮解析丢掉换行后的头尾证据。
    let normalized = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let chars: Vec<char> = normalized.chars().collect();
    if chars.len() <= ROLLING_MESSAGE_HEAD + ROLLING_MESSAGE_TAIL {
        return normalized;
    }
    let head: String = chars[..ROLLING_MESSAGE_HEAD].iter().collect();
    let tail: String = chars[chars.len() - ROLLING_MESSAGE_TAIL..].iter().collect();
    format!(
        "{head} …[省略 {} 字符]… {tail}",
        chars.len() - ROLLING_MESSAGE_HEAD - ROLLING_MESSAGE_TAIL
    )
}

fn rolling_contains_any(text: &str, needles: &[&str]) -> bool {
    needles.iter().any(|needle| text.contains(needle))
}

/// 有界模式先丢低信号文本；包含决策、未完成事项或失败信号时，即使短也保留。
fn rolling_is_low_signal(text: &str) -> bool {
    let trimmed = text.trim();
    if rolling_contains_any(
        trimmed,
        &[
            "决定",
            "方案",
            "下一步",
            "待办",
            "失败",
            "错误",
            "阻塞",
            "报错",
            "failed",
            "error",
            "blocked",
            "TODO",
        ],
    ) {
        return false;
    }
    let courtesy = ["好的", "谢谢", "收到", "确认", "ok", "thanks"];
    let status = [
        "已完成",
        "已保存",
        "已记录",
        "已更新",
        "正在运行",
        "准备执行",
        "目前",
    ];
    courtesy.iter().any(|word| trimmed.contains(word))
        || status.iter().any(|word| trimmed.contains(word))
        || trimmed.chars().count() <= 3
}

fn rolling_bounded_text(text: &str) -> String {
    let normalized = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let chars: Vec<char> = normalized.chars().collect();
    if chars.len() <= 140 {
        return normalized;
    }
    format!("{}…", chars[..140].iter().collect::<String>())
}

fn rolling_ref_is_valid(session_id: &str, reference: &str) -> bool {
    if reference == "legacy-snapshot" {
        return true;
    }
    reference
        .strip_prefix(&format!("{session_id}#m"))
        .and_then(|n| n.parse::<usize>().ok())
        .is_some_and(|n| n > 0)
}

/// 读取上一份 v1 摘要的结构化条目。任何来源不明或伪造 ref 都使本次生成失败，
/// 由调用方逐字回退到旧快照，而不是把不可核对的内容继续滚动下去。
fn parse_rolling_items(session_id: &str, summary: &str) -> Result<Vec<RollingItem>> {
    let mut section = String::new();
    let mut items = Vec::new();
    for line in summary.lines().skip(1) {
        if let Some(next) = line.strip_prefix("## ") {
            section = next.trim().to_string();
            continue;
        }
        let Some(rest) = line.strip_prefix("- [") else {
            continue;
        };
        let Some((reference, text)) = rest.split_once("] ") else {
            return Err(anyhow::anyhow!("滚动摘要条目缺少 ref 分隔符"));
        };
        if !rolling_ref_is_valid(session_id, reference) {
            return Err(anyhow::anyhow!("滚动摘要包含无法核对的 ref"));
        }
        items.push(RollingItem {
            section: section.clone(),
            reference: reference.to_string(),
            text: text.to_string(),
        });
    }
    if items.is_empty() {
        return Err(anyhow::anyhow!("滚动摘要没有可验证条目"));
    }
    Ok(items)
}

/// 用「上一份 v1 摘要 + 当前完整消息窗口」生成下一份摘要。
/// 返回 `(文本, 已编号消息总数)`；旧非 v1 快照只以 `legacy-snapshot` 保留，
/// 不参与编号，避免为无法确认原位置的旧数据伪造 m1/m2。
fn build_rolling_summary(
    session_id: &str,
    previous: Option<(&str, usize)>,
    messages: &[Message],
    max_chars: usize,
) -> Result<(String, usize)> {
    let bounded = max_chars < ROLLING_SUMMARY_MAX_CHARS;
    let mut base = 0usize;
    let mut items = match previous {
        Some((text, count)) if text.starts_with(ROLLING_SUMMARY_HEADER) => {
            if count == 0 {
                return Err(anyhow::anyhow!("滚动摘要计数与来源范围不一致"));
            }
            base = count;
            parse_rolling_items(session_id, text)?
        }
        Some((text, _)) if !text.trim().is_empty() => vec![RollingItem {
            section: "旧快照".to_string(),
            reference: "legacy-snapshot".to_string(),
            text: rolling_snip(text),
        }],
        _ => Vec::new(),
    };

    let has_goal = items.iter().any(|item| item.section == "目标");
    let mut goal_added = has_goal;
    let mut role_counts = [0usize; 4];
    for (index, message) in messages.iter().enumerate() {
        let (role, raw) = rolling_message_parts(message);
        let text = raw.trim();
        role_counts[match role {
            "user" => 0,
            "assistant" => 1,
            "tool" => 2,
            _ => 3,
        }] += 1;
        if text.is_empty() {
            continue;
        }
        let reference = format!("{session_id}#m{}", base + index + 1);
        let add = |items: &mut Vec<RollingItem>, section: &str| {
            items.push(RollingItem {
                section: section.to_string(),
                reference: reference.clone(),
                text: rolling_snip(text),
            });
        };
        if !goal_added && role == "user" && (!bounded || !rolling_is_low_signal(text)) {
            add(&mut items, "目标");
            goal_added = true;
        }
        if rolling_contains_any(text, &["决定", "方案", "选择", "采用", "decided", "choose"])
        {
            add(&mut items, "关键决策");
        }
        if rolling_contains_any(text, &["接下来", "下一步", "待办", "需要", "Next", "TODO"])
        {
            add(&mut items, "下一步");
        }
        if role == "tool" {
            add(&mut items, "工具与文件");
        }
        if bounded
            && rolling_contains_any(
                text,
                &["失败", "错误", "阻塞", "报错", "failed", "error", "blocked"],
            )
        {
            add(&mut items, "失败与阻塞");
        }
        if (role == "user" || role == "assistant") && (!bounded || !rolling_is_low_signal(text)) {
            add(&mut items, "进展");
        }
    }
    if items.is_empty() {
        return Err(anyhow::anyhow!("窗口没有可摘要内容"));
    }

    let mut seen = std::collections::HashSet::new();
    items.retain(|item| {
        seen.insert((
            item.section.clone(),
            item.reference.clone(),
            item.text.clone(),
        ))
    });
    let total = base + messages.len();
    let legacy_prefix = if items.iter().any(|item| item.reference == "legacy-snapshot") {
        "legacy-snapshot + "
    } else {
        ""
    };
    let mut out = if bounded {
        format!(
            "{ROLLING_SUMMARY_HEADER}\n- 覆盖: {legacy_prefix}{session_id}#m1-m{total}；本轮 {} 条\n",
            messages.len()
        )
    } else {
        format!(
            "{ROLLING_SUMMARY_HEADER}\n- 覆盖: {legacy_prefix}{session_id}#m1-m{total}；本轮 {} 条（user={} assistant={} tool={} system={}）\n",
            messages.len(), role_counts[0], role_counts[1], role_counts[2], role_counts[3]
        )
    };
    if out.chars().count() > max_chars {
        return Err(anyhow::anyhow!("滚动摘要来源元数据超过输出预算"));
    }
    let sections: Vec<(&str, usize, bool)> = if bounded {
        vec![
            ("目标", 1, true),
            ("关键决策", 4, false),
            ("下一步", 4, false),
            ("失败与阻塞", 4, false),
            ("进展", 8, false),
            ("工具与文件", 2, false),
            ("旧快照", 1, true),
        ]
    } else {
        vec![
            ("目标", 1, true),
            ("进展", 8, false),
            ("关键决策", 8, false),
            ("下一步", 8, false),
            ("工具与文件", 8, false),
            ("旧快照", 1, true),
        ]
    };
    const TRUNCATED_NOTE: &str = "- 其余条目因输出预算省略\n";
    'sections: for (section, cap, keep_first) in sections {
        let selected: Vec<RollingItem> = items
            .iter()
            .filter(|item| item.section == section)
            .cloned()
            .collect();
        if selected.is_empty() {
            continue;
        }
        let start = if keep_first {
            0
        } else {
            selected.len().saturating_sub(cap)
        };
        out.push_str(&format!("## {section}\n"));
        for item in selected.into_iter().skip(start).take(cap) {
            let text = if bounded {
                rolling_bounded_text(&item.text)
            } else {
                item.text
            };
            let line = format!("- [{}] {}\n", item.reference, text);
            if out.chars().count() + line.chars().count() + TRUNCATED_NOTE.chars().count()
                > max_chars
            {
                out.push_str(TRUNCATED_NOTE);
                break 'sections;
            }
            out.push_str(&line);
        }
    }
    // 输出也必须重新过来源校验：后续窗口只消费通过这道闸的摘要。
    parse_rolling_items(session_id, &out)?;
    Ok((out, total))
}

/// 短期滚动摘要开关（生产构造点注入；配置读取失败时保持质量门槛选定的默认关闭）。
pub fn rolling_summary_from_config() -> bool {
    Config::load()
        .map(|c| c.memory.short_term_rolling_summary_enabled)
        .unwrap_or(false)
}

/// 短期记忆
///
/// 跨会话的全文搜索，使用 SQLite FTS5 实现。
/// 借鉴 混合检索引擎 sessionDB 设计。
pub struct ShortTermMemory {
    db_path: PathBuf,
    db: Option<Connection>,
    max_sessions: usize,
    rolling_summary: bool,
    rolling_summary_max_chars: usize,
    rolling_fallback: bool,
}

impl ShortTermMemory {
    /// 创建短期记忆（默认旧末条快照；滚动摘要需由配置或测试显式开启）。
    pub fn new(path: &Path) -> Self {
        Self {
            db_path: path.to_path_buf(),
            db: None,
            max_sessions: DEFAULT_MAX_SESSIONS,
            rolling_summary: false,
            rolling_summary_max_chars: ROLLING_SUMMARY_BOUNDED_CHARS,
            rolling_fallback: true,
        }
    }

    /// 显式选择滚动摘要或旧末条快照；关闭后写入字段与升级前完全一致。
    pub fn with_rolling_summary(mut self, enabled: bool) -> Self {
        self.rolling_summary = enabled;
        self
    }

    /// 测量对照：生产开启路径固定为仅兜底；仅测试可复现旧的额外候选策略。
    #[cfg(test)]
    fn with_rolling_fallback(mut self, fallback: bool) -> Self {
        self.rolling_fallback = fallback;
        self
    }

    /// 测量与回归专用：保留无界 v1 对照，同时让生产开启路径使用 600 字符硬上限。
    #[cfg(test)]
    fn with_rolling_summary_budget_chars(mut self, max_chars: usize) -> Self {
        self.rolling_summary_max_chars = max_chars.max(200);
        self
    }

    /// 覆盖留存上限（配置项 `memory.short_term_max_sessions` 的注入点）。
    pub fn with_max_sessions(mut self, max_sessions: usize) -> Self {
        self.max_sessions = max_sessions.max(1);
        self
    }

    /// 初始化数据库和 FTS5 索引
    ///
    /// 三段迁移必须都在这里，且**幂等**：磁盘上躺着的是真实用户机器上的旧库
    /// （`sessions` 表 / 无 `search_text` 列 / FTS 索引的是原始 `summary`）。
    pub fn init(&mut self) -> Result<()> {
        let db = Connection::open(&self.db_path)?;
        // 跨进程并发前置条件（WAL + 等锁 5s）：详见 [`crate::memory::tune_connection`]。
        // 写滚动摘要时会同时动主表与两张 FTS 虚表，rollback journal 下是库级排他锁，
        // 与网关/侧车并发时极易撞出 SQLITE_BUSY。
        crate::memory::tune_connection(&db)?;
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS short_term_sessions (
                session_id TEXT PRIMARY KEY,
                summary TEXT NOT NULL,
                state TEXT NOT NULL DEFAULT 'Ready',
                message_count INTEGER DEFAULT 0,
                tokens_used INTEGER DEFAULT 0,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                search_text TEXT NOT NULL DEFAULT ''
            );
            CREATE TABLE IF NOT EXISTS short_term_meta (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );",
        )?;
        // 归属迁移（2026-11-03）：只增列，NULL = 无 bot 的旧摘要。幂等。
        // FTS 虚表只索引 session_id/search_text，不需要跟着改。
        crate::bot::migration::ensure_column(
            &db,
            "marguerite_short_term.db",
            "short_term_sessions",
            "agent_id",
            "TEXT",
        )
        .map_err(|e| anyhow::anyhow!(e))?;
        db.execute_batch(
            "CREATE INDEX IF NOT EXISTS idx_sts_agent ON short_term_sessions(agent_id);",
        )?;
        // 原文与滚动摘要双轨：原 `summary/search_text` 永远保留末条快照，
        // 新列只承载可选摘要，检索因此可以先原文、零命中再兜底，而不扩大候选集。
        crate::bot::migration::ensure_column(
            &db,
            "marguerite_short_term.db",
            "short_term_sessions",
            "rolling_summary",
            "TEXT NOT NULL DEFAULT ''",
        )
        .map_err(|e| anyhow::anyhow!(e))?;
        crate::bot::migration::ensure_column(
            &db,
            "marguerite_short_term.db",
            "short_term_sessions",
            "rolling_search_text",
            "TEXT NOT NULL DEFAULT ''",
        )
        .map_err(|e| anyhow::anyhow!(e))?;

        // 迁移 ①：旧库的 `sessions` 表 → `short_term_sessions`（schema 漂移修复，幂等）。
        //
        // ⚠️ 列必须**逐个探测**：真实用户机器上的 `sessions` 比 `persistence/session.rs`
        // 的权威形状还要老，只有 5 列（没有 `state`，也没有 `tokens_used`）。照抄列名写死
        // SELECT 就是 `no such column: state` —— 而 init() 一报错，`gateway/chat.rs` 的
        // `memory_stack` 直接 `return None`，整个短期记忆功能**静默消失**（实测踩在真实库上）。
        // 这里**不再**往 FTS 里灌数据：索引列已经换成 `search_text`，直接 `INSERT … summary`
        // 会指着一个不存在的虚表列；内容由迁移 ②③ 的回填 + rebuild 负责。
        let has_old_table: bool = db
            .prepare("SELECT name FROM sqlite_master WHERE type='table' AND name='sessions'")
            .map(|mut stmt| stmt.exists([]).unwrap_or(false))
            .unwrap_or(false);
        let old_row_is_a_memory = column_exists(&db, "sessions", "session_id")?
            && column_exists(&db, "sessions", "summary")?;
        if has_old_table && old_row_is_a_memory {
            let state = if column_exists(&db, "sessions", "state")? {
                "COALESCE(state, 'Ready')"
            } else {
                "'Ready'"
            };
            let message_count = if column_exists(&db, "sessions", "message_count")? {
                "COALESCE(message_count, 0)"
            } else {
                "0"
            };
            let tokens_used = if column_exists(&db, "sessions", "tokens_used")? {
                "COALESCE(tokens_used, 0)"
            } else {
                "0"
            };
            let created_at = if column_exists(&db, "sessions", "created_at")? {
                "created_at"
            } else {
                "''"
            };
            let updated_at = if column_exists(&db, "sessions", "updated_at")? {
                "updated_at"
            } else {
                "''"
            };
            // 拼进 SQL 的只有上面这组**常量分支**，没有一个来自用户数据。
            db.execute_batch(&format!(
                "INSERT OR IGNORE INTO short_term_sessions
                    (session_id, summary, state, message_count, tokens_used, created_at, updated_at)
                 SELECT session_id, summary, {state}, {message_count}, {tokens_used}, {created_at}, {updated_at}
                 FROM sessions;
                 DROP TABLE IF EXISTS sessions_fts;
                 DROP TABLE sessions;",
            ))?;
        }

        // 迁移 ②：内容表补 `search_text`（老库里没有这一列，ALTER 后所有既有行为 ''）。
        if !column_exists(&db, "short_term_sessions", "search_text")? {
            db.execute(
                "ALTER TABLE short_term_sessions ADD COLUMN search_text TEXT NOT NULL DEFAULT ''",
                [],
            )?;
        }

        // 迁移 ③：FTS 虚表必须索引 `search_text` 而不是 `summary`。虚表定义不能 ALTER，
        // 只能删了重建 —— 删虚表**不碰内容表**，数据一条不少。
        // 迁移 ④：`session_id` 必须是 **UNINDEXED** 列（同一次重建里一起解决）。
        //
        // 会话 id 本身被索引时，它就成了一第二个可查询的「内容面」：id 形如
        // `agent:main:webchat:…`，unicode61 把它切成 `agent`/`main`/`webchat`，于是任何
        // 含这些词的查询都能靠 **id** 命中**全部**行，摘要写的是什么根本不重要。
        // 旧的 AND 口径把这件事藏住了（要求所有词元同现），改成 OR 之后它立刻显形。
        let fts_sql: Option<String> = db
            .query_row(
                "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'short_term_sessions_fts'",
                [],
                |row| row.get(0),
            )
            .optional()?;
        let session_id_is_indexed = fts_sql
            .map(|sql| !sql.contains("UNINDEXED"))
            .unwrap_or(true);
        if session_id_is_indexed || !column_exists(&db, "short_term_sessions_fts", "search_text")? {
            db.execute_batch("DROP TABLE IF EXISTS short_term_sessions_fts;")?;
        }
        db.execute_batch(
            "CREATE VIRTUAL TABLE IF NOT EXISTS short_term_sessions_fts USING fts5(
                session_id UNINDEXED, search_text,
                content='short_term_sessions', content_rowid='rowid'
            );",
        )?;

        // 分词口径换代 → 回填索引副本。
        // ⚠️ `'rebuild'` 只会照抄内容表的列值，**造不出** `search_text` —— 必须由 Rust 侧
        // 用当前分词器逐行算一遍，否则老库升完 schema 仍是一份空索引（中文照旧搜不到）。
        let indexed_with: Option<String> = db
            .query_row(
                "SELECT value FROM short_term_meta WHERE key = 'tokenizer_version'",
                [],
                |row| row.get(0),
            )
            .optional()?;
        if indexed_with.as_deref() != Some(lexical::TOKENIZER_VERSION) {
            let rows: Vec<(i64, String)> = db
                .prepare("SELECT rowid, summary FROM short_term_sessions")?
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            {
                let mut stmt =
                    db.prepare("UPDATE short_term_sessions SET search_text = ?1 WHERE rowid = ?2")?;
                for (rowid, summary) in &rows {
                    stmt.execute(rusqlite::params![normalize_for_index(summary), rowid])?;
                }
            }
            db.execute(
                "INSERT OR REPLACE INTO short_term_meta (key, value) VALUES ('tokenizer_version', ?1)",
                rusqlite::params![lexical::TOKENIZER_VERSION],
            )?;
        }

        // 一次性重建外部内容 FTS 索引，清理历史遗留的孤儿 FTS 行。
        // 旧实现在 REPLACE 时只 INSERT 不 DELETE，每轮沉淀都孤儿一行、无限增长；
        // `'rebuild'` 是外部内容 FTS5 官方指令，按内容表整体重建，幂等且能自愈。
        db.execute_batch(
            "INSERT INTO short_term_sessions_fts(short_term_sessions_fts) VALUES('rebuild');",
        )?;
        db.execute_batch(
            "CREATE VIRTUAL TABLE IF NOT EXISTS short_term_rolling_fts USING fts5(
                session_id UNINDEXED, rolling_search_text,
                content='short_term_sessions', content_rowid='rowid'
            );
            INSERT INTO short_term_rolling_fts(short_term_rolling_fts) VALUES('rebuild');",
        )?;

        self.db = Some(db);
        Ok(())
    }

    /// 获取数据库连接引用
    fn db(&self) -> Result<&Connection> {
        self.db
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("Database not initialized"))
    }

    /// 存储调用方提供的会话快照；`messages` 只贡献消息数量，不全文落盘
    pub fn store_session(
        &mut self,
        session_id: &str,
        summary: &str,
        messages: &[Message],
    ) -> Result<()> {
        self.store_session_scoped(session_id, summary, messages, None)
    }

    /// 存储会话快照并写入 bot 归属（`None` = 旧共享语义）。
    pub fn store_session_scoped(
        &mut self,
        session_id: &str,
        summary: &str,
        messages: &[Message],
        agent_id: Option<&str>,
    ) -> Result<()> {
        let agent_id = agent_id.map(str::trim).filter(|s| !s.is_empty());
        let db = self.db()?;
        let now = Utc::now().to_rfc3339();
        let previous = if self.rolling_summary {
            db.query_row(
                "SELECT summary, rolling_summary, rolling_search_text, message_count FROM short_term_sessions WHERE session_id = ?1",
                rusqlite::params![session_id],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, i64>(3)?,
                    ))
                },
            )
            .optional()?
        } else {
            None
        };
        let (stored_rolling, message_count) = if self.rolling_summary {
            let previous_view = previous.as_ref().map(|(original, rolling, _, count)| {
                if rolling.is_empty() {
                    (original.as_str(), 0usize)
                } else {
                    (rolling.as_str(), (*count).max(0) as usize)
                }
            });
            match build_rolling_summary(
                session_id,
                previous_view,
                messages,
                self.rolling_summary_max_chars,
            ) {
                Ok((text, count)) => (text, count),
                Err(error) => {
                    tracing::warn!(%error, session = %session_id, "滚动摘要生成或来源校验失败，仅保留末条快照");
                    (String::new(), messages.len())
                }
            }
        } else {
            (String::new(), messages.len())
        };
        // 原文字段永远不改成摘要：关闭时逐字保持旧行为，开启时也让原文优先检索。
        let stored_summary = summary.to_string();
        let search_text = normalize_for_index(&stored_summary);
        let rolling_search_text = if stored_rolling.is_empty() {
            String::new()
        } else {
            normalize_for_index(&stored_rolling)
        };
        let tx = db.unchecked_transaction()?;

        // 先撤销旧行的 FTS 条目。外部内容 FTS5 **必须**用 `'delete'` 指令，直接
        // `DELETE`/`UPDATE` 不被支持。⚠️ 该指令要求的是**当前索引里的列值**，所以传的是
        // 旧的 `search_text`（不是新算出来的那个），列也必须与虚表定义逐一对应。
        // 历史缺陷：只 INSERT 不 DELETE —— session_id 是文本主键，`INSERT OR REPLACE`
        // 会换掉 rowid，旧 FTS 行遂成孤儿，每次沉淀泄漏一行、永不回收（跨轮无限增长）。
        if let Some((old_rowid, old_search_text, old_rolling_search_text)) = tx
            .query_row(
                "SELECT rowid, search_text, rolling_search_text FROM short_term_sessions WHERE session_id = ?1",
                rusqlite::params![session_id],
                |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                    ))
                },
            )
            .optional()?
        {
            tx.execute(
                "INSERT INTO short_term_sessions_fts(short_term_sessions_fts, rowid, session_id, search_text)
                 VALUES('delete', ?1, ?2, ?3)",
                rusqlite::params![old_rowid, session_id, old_search_text],
            )?;
            if !old_rolling_search_text.is_empty() {
                tx.execute(
                    "INSERT INTO short_term_rolling_fts(short_term_rolling_fts, rowid, session_id, rolling_search_text)
                     VALUES('delete', ?1, ?2, ?3)",
                    rusqlite::params![old_rowid, session_id, old_rolling_search_text],
                )?;
            }
        }

        tx.execute(
            "INSERT OR REPLACE INTO short_term_sessions (session_id, summary, search_text, message_count, created_at, updated_at, agent_id, rolling_summary, rolling_search_text)
             VALUES (?1, ?2, ?3, ?4, COALESCE((SELECT created_at FROM short_term_sessions WHERE session_id = ?1), ?5), ?5, ?6, ?7, ?8)",
            rusqlite::params![session_id, stored_summary, search_text, message_count as i32, now, agent_id, stored_rolling, rolling_search_text],
        )?;

        // 同步 FTS 索引（新行）
        tx.execute(
            "INSERT INTO short_term_sessions_fts (rowid, session_id, search_text)
             VALUES ((SELECT rowid FROM short_term_sessions WHERE session_id = ?1), ?1, ?2)",
            rusqlite::params![session_id, search_text],
        )?;
        if !rolling_search_text.is_empty() {
            tx.execute(
                "INSERT INTO short_term_rolling_fts (rowid, session_id, rolling_search_text)
                 VALUES ((SELECT rowid FROM short_term_sessions WHERE session_id = ?1), ?1, ?2)",
                rusqlite::params![session_id, rolling_search_text],
            )?;
        }

        // 内容、索引与淘汰必须作为一次提交；任一步失败由事务回滚。
        Self::enforce_max_sessions(&tx, self.max_sessions)?;
        tx.commit()?;

        Ok(())
    }

    /// FTS5 全文搜索
    ///
    /// 用户文本先过 [`match_expression`] 编译成 FTS5 表达式：原始串直接进 `MATCH` 等于
    /// 把查询语法暴露给用户（实测 `session_id:s1` 会当成**列选择器**生效）。
    pub fn search(&self, query: &str, limit: usize) -> Result<Vec<SessionSummary>> {
        self.search_scoped(query, limit, crate::bot::RecallScope::Legacy)
    }

    /// 按 bot 归属检索：`Legacy` 只命中 `agent_id IS NULL`（迁移前全部行），
    /// `Bot(id)` 命中 `NULL + 本 bot`，**永不命中其他 bot 的摘要**。
    /// 滚动摘要开启时固定先查原文；只有原文零命中才查摘要，不在同一查询中合并两套候选。
    pub fn search_scoped(
        &self,
        query: &str,
        limit: usize,
        scope: crate::bot::RecallScope<'_>,
    ) -> Result<Vec<SessionSummary>> {
        let Some(expression) = match_expression(query) else {
            // 一个词元都没有 = 没有条件。如实返回空，绝不退化成「匹配全部」。
            return Ok(Vec::new());
        };
        if self.rolling_summary && self.rolling_fallback {
            let original = self.search_match_scoped(&expression, limit, scope)?;
            if !original.is_empty() {
                return Ok(original);
            }
            return self.search_rolling_match_scoped(&expression, limit, scope);
        }
        if self.rolling_summary {
            return self.search_rolling_match_scoped(&expression, limit, scope);
        }
        self.search_match_scoped(&expression, limit, scope)
    }

    /// 按**已编译的 FTS5 表达式**检索（[`search`] 的底层实现）。
    ///
    /// 单独开出来是给 `recall_probe` 当注入点：探针要把不同连接语义（AND / OR / 实词口径）
    /// 各编成表达式后并排测，只有走同一条 SQL，才能证明「差的只是口径，不是查询路径」。
    #[cfg(test)]
    pub(crate) fn search_match(
        &self,
        expression: &str,
        limit: usize,
    ) -> Result<Vec<SessionSummary>> {
        self.search_match_scoped(expression, limit, crate::bot::RecallScope::Legacy)
    }

    /// 按已编译表达式的**作用域**检索（与 [`Self::search_scoped`] 同一条 SQL）。
    ///
    /// 归属过滤放在 SQL 里而不是取回后过滤：SQLite 侧先缩小候选集，
    /// 否则被过滤掉的行会白占 FTS 的 top-K 名额（与淘汰 ghost 同一类问题）。
    pub(crate) fn search_match_scoped(
        &self,
        expression: &str,
        limit: usize,
        scope: crate::bot::RecallScope<'_>,
    ) -> Result<Vec<SessionSummary>> {
        let db = self.db()?;
        let scope_owner = scope.owner();
        let mut stmt = db.prepare(
            "SELECT s.session_id, s.summary, s.message_count, s.created_at, s.updated_at, fts.rank
             FROM short_term_sessions_fts fts
             JOIN short_term_sessions s ON s.rowid = fts.rowid
             WHERE short_term_sessions_fts MATCH ?1
               AND ((?2 IS NULL AND s.agent_id IS NULL)
                    OR (?2 IS NOT NULL AND (s.agent_id IS NULL OR s.agent_id = ?2)))
             ORDER BY rank
             LIMIT ?3",
        )?;

        let results = stmt
            .query_map(
                rusqlite::params![expression, scope_owner, limit as i64],
                |row| {
                    Ok(SessionSummary {
                        session_id: row.get(0)?,
                        summary: row.get(1)?,
                        message_count: row.get::<_, i32>(2)? as usize,
                        created_at: row.get(3)?,
                        updated_at: row.get(4)?,
                        rank: Some(row.get::<_, f64>(5)?),
                    })
                },
            )?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        Ok(results)
    }

    /// 滚动摘要检索：仅由“额外候选对照”或“原文零命中后的兜底”调用。
    fn search_rolling_match_scoped(
        &self,
        expression: &str,
        limit: usize,
        scope: crate::bot::RecallScope<'_>,
    ) -> Result<Vec<SessionSummary>> {
        let db = self.db()?;
        let scope_owner = scope.owner();
        let mut stmt = db.prepare(
            "SELECT s.session_id, COALESCE(NULLIF(s.rolling_summary, ''), s.summary), s.message_count, s.created_at, s.updated_at, fts.rank
             FROM short_term_rolling_fts fts
             JOIN short_term_sessions s ON s.rowid = fts.rowid
             WHERE short_term_rolling_fts MATCH ?1
               AND ((?2 IS NULL AND s.agent_id IS NULL)
                    OR (?2 IS NOT NULL AND (s.agent_id IS NULL OR s.agent_id = ?2)))
             ORDER BY rank
             LIMIT ?3",
        )?;
        let results = stmt
            .query_map(
                rusqlite::params![expression, scope_owner, limit as i64],
                |row| {
                    Ok(SessionSummary {
                        session_id: row.get(0)?,
                        summary: row.get(1)?,
                        message_count: row.get::<_, i32>(2)? as usize,
                        created_at: row.get(3)?,
                        updated_at: row.get(4)?,
                        rank: Some(row.get::<_, f64>(5)?),
                    })
                },
            )?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(results)
    }

    /// 获取最近 N 个会话
    pub fn get_recent_sessions(&self, n: usize) -> Result<Vec<SessionSummary>> {
        let db = self.db()?;
        let mut stmt = db.prepare(
            "SELECT session_id, COALESCE(NULLIF(rolling_summary, ''), summary), message_count, created_at, updated_at
             FROM short_term_sessions ORDER BY updated_at DESC LIMIT ?1",
        )?;

        let results = stmt
            .query_map(rusqlite::params![n as i64], |row| {
                Ok(SessionSummary {
                    session_id: row.get(0)?,
                    summary: row.get(1)?,
                    message_count: row.get::<_, i32>(2)? as usize,
                    created_at: row.get(3)?,
                    updated_at: row.get(4)?,
                    rank: None,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        Ok(results)
    }

    /// 删除会话
    pub fn delete_session(&self, session_id: &str) -> Result<()> {
        let db = self.db()?;
        let tx = db.unchecked_transaction()?;
        // 外部内容 FTS5：先用 `'delete'` 指令撤销索引条目（直接 DELETE 不被支持），
        // 再删内容行 —— 顺序不能反，否则取不到旧 rowid 与**索引里的那份列值**。
        if let Some((rowid, search_text, rolling_search_text)) = tx
            .query_row(
                "SELECT rowid, search_text, rolling_search_text FROM short_term_sessions WHERE session_id = ?1",
                rusqlite::params![session_id],
                |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                    ))
                },
            )
            .optional()?
        {
            tx.execute(
                "INSERT INTO short_term_sessions_fts(short_term_sessions_fts, rowid, session_id, search_text)
                 VALUES('delete', ?1, ?2, ?3)",
                rusqlite::params![rowid, session_id, search_text],
            )?;
            if !rolling_search_text.is_empty() {
                tx.execute(
                    "INSERT INTO short_term_rolling_fts(short_term_rolling_fts, rowid, session_id, rolling_search_text)
                     VALUES('delete', ?1, ?2, ?3)",
                    rusqlite::params![rowid, session_id, rolling_search_text],
                )?;
            }
        }
        tx.execute(
            "DELETE FROM short_term_sessions WHERE session_id = ?1",
            rusqlite::params![session_id],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// 会话数量
    pub fn session_count(&self) -> Result<usize> {
        let db = self.db()?;
        let count: i32 = db.query_row("SELECT COUNT(*) FROM short_term_sessions", [], |row| {
            row.get(0)
        })?;
        Ok(count as usize)
    }

    /// 强制最大会话数限制
    ///
    /// 淘汰按 `updated_at`（最旧的先走），不是插入序。
    ///
    /// ⚠️ 撤索引条目逐行走 `'delete'`，**不用**全表 `'rebuild'`。rebuild 语义上没问题，
    /// 但成本是 O(留存上限)：实测（debug 档，2000/500/50 行三档）整表 rebuild 分别是
    /// **11.97 / 6.78 / 3.54 ms 每次**，而逐行 `'delete'` + 删内容行是 **~7.2 ms 每行**、
    /// 与留存上限无关（每轮沉淀只淘汰一两行）。把上限从旧的 50 提到 2000 时，
    /// rebuild 口径的每轮代价会跟着涨 3.4 倍，逐行口径一点不涨 —— 而上限本身是可配项
    /// （`memory.short_term_max_sessions`），调大它不该让每轮对话越写越慢。
    /// 顺序与 [`delete_session`] 一致：先撤索引条目（`'delete'` 要的是**索引里那份列值**），
    /// 再删内容行。
    fn enforce_max_sessions(db: &Connection, max_sessions: usize) -> Result<()> {
        let count: i64 = db.query_row("SELECT COUNT(*) FROM short_term_sessions", [], |row| {
            row.get(0)
        })?;
        if count <= max_sessions as i64 {
            return Ok(());
        }
        // 故障演练点：轮转的 DELETE 失败必须让整个 store_session 事务回滚，
        // 不许「新会话已写入、旧会话删一半」的中间态。
        crate::persistence::fault_inject::check(
            crate::persistence::fault_inject::FaultPoint::RetentionEvict,
        )?;
        let victims: Vec<(i64, String, String, String)> = db
            .prepare(
                "SELECT rowid, session_id, search_text, rolling_search_text FROM short_term_sessions
                 ORDER BY updated_at ASC LIMIT ?1",
            )?
            .query_map(rusqlite::params![count - max_sessions as i64], |r| {
                const ROLLING_SEARCH_TEXT_COL: usize = 3;
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(ROLLING_SEARCH_TEXT_COL)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for (rowid, session_id, search_text, rolling_search_text) in &victims {
            db.execute(
                "INSERT INTO short_term_sessions_fts(short_term_sessions_fts, rowid, session_id, search_text)
                 VALUES('delete', ?1, ?2, ?3)",
                rusqlite::params![rowid, session_id, search_text],
            )?;
            if !rolling_search_text.is_empty() {
                db.execute(
                    "INSERT INTO short_term_rolling_fts(short_term_rolling_fts, rowid, session_id, rolling_search_text)
                     VALUES('delete', ?1, ?2, ?3)",
                    rusqlite::params![rowid, session_id, rolling_search_text],
                )?;
            }
            db.execute(
                "DELETE FROM short_term_sessions WHERE rowid = ?1",
                rusqlite::params![rowid],
            )?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::Message;
    use chrono::Utc;
    use serde_json::json;

    fn setup_memory_with_mode(name: &str, rolling: bool) -> (ShortTermMemory, PathBuf) {
        let tmp_dir = crate::tests::test_serialization::unique_temp_path(name);
        std::fs::create_dir_all(&tmp_dir).unwrap();
        let db_path = tmp_dir.join("short_term.db");
        // 删除已有数据库文件，确保测试隔离
        let _ = std::fs::remove_file(&db_path);
        let mut memory = ShortTermMemory::new(&db_path).with_rolling_summary(rolling);
        memory.init().unwrap();
        (memory, tmp_dir)
    }

    fn setup_memory(name: &str) -> (ShortTermMemory, PathBuf) {
        setup_memory_with_mode(name, false)
    }

    fn setup_rolling_memory(name: &str) -> (ShortTermMemory, PathBuf) {
        let (memory, dir) = setup_memory_with_mode(name, true);
        (
            memory.with_rolling_summary_budget_chars(ROLLING_SUMMARY_MAX_CHARS),
            dir,
        )
    }

    fn setup_bounded_memory(name: &str) -> (ShortTermMemory, PathBuf) {
        let (memory, dir) = setup_memory_with_mode(name, true);
        (
            memory.with_rolling_summary_budget_chars(ROLLING_SUMMARY_BOUNDED_CHARS),
            dir,
        )
    }

    #[test]
    fn test_short_term_init() {
        let (memory, tmp_dir) = setup_memory("st_init");
        assert_eq!(memory.session_count().unwrap(), 0);
        std::fs::remove_dir_all(&tmp_dir).unwrap_or(());
    }

    /// 非对称组合 1：`rolling_summary = true`、`rolling_fallback = false`。
    ///
    /// 回退**关闭**时，检索只许看滚动索引；原文索引里的命中不得被当成结果返回。
    /// 变异体 `short_term.rs:878:33`（`&&` → `||`）会让这个配置误入回退分支，
    /// 于是「原文命中、滚动未命中」的会话会被错误地捞回来 —— 本用例断言必须为空。
    #[test]
    fn rolling_summary_without_fallback_does_not_return_legacy_hits() {
        let (memory, tmp_dir) = setup_memory_with_mode("st_rolling_no_fallback", true);
        let mut memory = memory.with_rolling_fallback(false);
        let now = Utc::now();
        // 令牌只出现在原文快照里，消息正文里没有 —— 所以滚动索引不会命中它。
        let msgs = vec![
            Message::User {
                content: "unrelated body text".to_string(),
                timestamp: now,
            },
            Message::Assistant {
                content: "unrelated answer text".to_string(),
                timestamp: now,
                thinking: None,
            },
        ];
        memory
            .store_session(
                "sess-rolling-no-fallback",
                "quasarlegacy summary only",
                &msgs,
            )
            .unwrap();

        let hits = memory.search("quasarlegacy", 5).unwrap();
        assert!(
            hits.is_empty(),
            "回退关闭时不得返回原文索引命中，实际返回 {} 条",
            hits.len()
        );
        std::fs::remove_dir_all(&tmp_dir).unwrap_or(());
    }

    /// 非对称组合 2：`rolling_summary = false`、`rolling_fallback = true`。
    ///
    /// 滚动摘要关闭时，回退开关不得改变检索路径，仍走原文索引。
    /// 同一变异体在这条组合下行为不变（滚动索引此时内容恒为空，两条分支退化为同一条 SQL），
    /// 保留本用例是为了把「开关组合」补齐，避免下次改动只测其中一个方向。
    #[test]
    fn fallback_switch_without_rolling_summary_still_searches_legacy_index() {
        let (memory, tmp_dir) = setup_memory_with_mode("st_fallback_no_rolling", false);
        let mut memory = memory.with_rolling_fallback(true);
        memory
            .store_session("sess-fallback-no-rolling", "pulsarlegacy summary only", &[])
            .unwrap();

        let hits = memory.search("pulsarlegacy", 5).unwrap();
        assert_eq!(
            hits.len(),
            1,
            "滚动摘要关闭时回退开关不得改变检索路径，应仍命中原文索引"
        );
        std::fs::remove_dir_all(&tmp_dir).unwrap_or(());
    }

    #[test]
    fn memory_dispute_short_term_stores_snapshot_not_history() {
        let (mut memory, tmp_dir) = setup_memory("st_snapshot_not_history");
        let now = Utc::now();
        let earlier = "earlierzephyr must not be indexed";
        let latest = "latestquasar is the stored snapshot";
        let msgs = vec![
            Message::User {
                content: earlier.to_string(),
                timestamp: now,
            },
            Message::Assistant {
                content: latest.to_string(),
                timestamp: now,
                thinking: None,
            },
        ];
        memory
            .store_session("snapshot-session", latest, &msgs)
            .unwrap();

        let rows = memory.get_recent_sessions(1).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].summary, latest, "保存的是调用方给的快照文本");
        assert_eq!(rows[0].message_count, 2, "完整消息只贡献数量");
        assert!(
            memory.search("latestquasar", 5).unwrap().len() == 1,
            "快照文本必须真实进入 FTS"
        );
        assert!(
            memory.search("earlierzephyr", 5).unwrap().is_empty(),
            "未传入 summary 的历史消息不得被暗中索引"
        );
        std::fs::remove_dir_all(&tmp_dir).unwrap_or(());
    }

    #[test]
    fn rolling_summary_covers_window_with_traceable_refs() {
        let (mut memory, tmp_dir) = setup_rolling_memory("st_rolling_window");
        let now = Utc::now();
        let msgs = vec![
            Message::User {
                content: "目标：修复分层记忆检索".to_string(),
                timestamp: now,
            },
            Message::Assistant {
                content: "方案决定：采用 SQLite FTS5，保留旧快照回退".to_string(),
                timestamp: now,
                thinking: None,
            },
            Message::User {
                content: "下一步：运行45条prompt并报告hit@5".to_string(),
                timestamp: now,
            },
            Message::Assistant {
                content: "进展：已完成窗口索引，准备执行回归".to_string(),
                timestamp: now,
                thinking: None,
            },
        ];
        let snapshot = "进展：已完成窗口索引，准备执行回归";
        memory
            .store_session("rolling-window", snapshot, &msgs)
            .unwrap();

        let rows = memory.get_recent_sessions(1).unwrap();
        let text = &rows[0].summary;
        assert!(
            text.contains("短期滚动摘要"),
            "必须生成滚动摘要而非末条原文: {text}"
        );
        assert!(text.contains("SQLite FTS5"), "窗口中部决策不得丢失: {text}");
        assert!(text.contains("下一步"), "窗口尾部计划不得丢失: {text}");
        assert!(
            text.contains("rolling-window#m2"),
            "决策必须带原消息 ref: {text}"
        );
        assert!(
            text.contains("rolling-window#m4"),
            "进展必须带原消息 ref: {text}"
        );
        assert_eq!(rows[0].message_count, 4);
        assert_eq!(
            memory.search("SQLite", 5).unwrap().len(),
            1,
            "早期决策必须可检索"
        );
        std::fs::remove_dir_all(&tmp_dir).unwrap_or(());
    }

    #[test]
    fn rolling_summary_second_window_preserves_prior_refs() {
        let (mut memory, tmp_dir) = setup_rolling_memory("st_rolling_twice");
        let now = Utc::now();
        let first = vec![
            Message::User {
                content: "决策：保留alpha早期决策".to_string(),
                timestamp: now,
            },
            Message::Assistant {
                content: "已记录alpha".to_string(),
                timestamp: now,
                thinking: None,
            },
        ];
        memory
            .store_session("rolling-twice", "已记录alpha", &first)
            .unwrap();
        let second = vec![
            Message::User {
                content: "下一步：验证beta后续进展".to_string(),
                timestamp: now,
            },
            Message::Assistant {
                content: "beta已完成".to_string(),
                timestamp: now,
                thinking: None,
            },
        ];
        memory
            .store_session("rolling-twice", "beta已完成", &second)
            .unwrap();

        let rows = memory.get_recent_sessions(1).unwrap();
        let text = &rows[0].summary;
        assert!(
            text.contains("alpha早期决策"),
            "第二轮不得覆盖第一轮决策: {text}"
        );
        assert!(
            text.contains("beta后续进展"),
            "第二轮新窗口必须进入摘要: {text}"
        );
        assert!(
            text.contains("rolling-twice#m1"),
            "第一轮 ref 必须保留: {text}"
        );
        assert!(
            text.contains("rolling-twice#m3"),
            "第二轮 ref 必须连续编号: {text}"
        );
        assert_eq!(rows[0].message_count, 4, "滚动模式必须累计两轮消息数");
        std::fs::remove_dir_all(&tmp_dir).unwrap_or(());
    }

    #[test]
    fn rolling_summary_disabled_preserves_legacy_fields_exactly() {
        let (mut memory, tmp_dir) = setup_memory("st_rolling_off");
        let now = Utc::now();
        let msgs = vec![Message::User {
            content: "完整窗口内容不应覆盖旧快照".to_string(),
            timestamp: now,
        }];
        memory
            .store_session("rolling-off", "LEGACY_SNAPSHOT_EXACT", &msgs)
            .unwrap();
        let (summary, search_text, count): (String, String, i64) = memory
            .db()
            .unwrap()
            .query_row(
                "SELECT summary, search_text, message_count FROM short_term_sessions WHERE session_id = 'rolling-off'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        assert_eq!(summary, "LEGACY_SNAPSHOT_EXACT");
        assert_eq!(search_text, normalize_for_index("LEGACY_SNAPSHOT_EXACT"));
        assert_eq!(count, 1);
        std::fs::remove_dir_all(&tmp_dir).unwrap_or(());
    }

    #[test]
    fn rolling_summary_empty_input_falls_back_to_snapshot_verbatim() {
        let (mut memory, tmp_dir) = setup_rolling_memory("st_rolling_empty_fallback");
        let now = Utc::now();
        let msgs = vec![Message::User {
            content: "   \n\t".to_string(),
            timestamp: now,
        }];
        memory
            .store_session("rolling-empty", "LAST-SNAPSHOT-FALLBACK", &msgs)
            .unwrap();
        let rows = memory.get_recent_sessions(1).unwrap();
        assert_eq!(rows[0].summary, "LAST-SNAPSHOT-FALLBACK");
        std::fs::remove_dir_all(&tmp_dir).unwrap_or(());
    }

    #[test]
    fn rolling_summary_marks_legacy_snapshot_without_inventing_ref() {
        let (mut memory, tmp_dir) = setup_rolling_memory("st_rolling_legacy");
        let now = Utc::now();
        let old = vec![Message::User {
            content: "旧消息原文".to_string(),
            timestamp: now,
        }];
        memory.rolling_summary = false;
        memory
            .store_session("rolling-legacy", "旧末条快照：legacy-only", &old)
            .unwrap();
        memory.rolling_summary = true;
        let current = vec![
            Message::User {
                content: "决策：新窗口保留旧快照来源边界".to_string(),
                timestamp: now,
            },
            Message::Assistant {
                content: "新窗口进展已经落盘".to_string(),
                timestamp: now,
                thinking: None,
            },
        ];
        memory
            .store_session("rolling-legacy", "新窗口进展已经落盘", &current)
            .unwrap();
        let rows = memory.get_recent_sessions(1).unwrap();
        let text = &rows[0].summary;
        assert!(
            text.contains("[legacy-snapshot]"),
            "旧快照必须显式标为无法补编号: {text}"
        );
        assert!(
            text.contains("legacy-only"),
            "旧快照正文不得被静默删除: {text}"
        );
        assert!(
            !text.contains("[rolling-legacy#m1] 旧末条快照"),
            "不得给无法确认位置的旧快照伪造 m1: {text}"
        );
        assert!(
            text.contains("rolling-legacy#m1"),
            "新窗口仍使用真实窗口内 ref: {text}"
        );
        std::fs::remove_dir_all(&tmp_dir).unwrap_or(());
    }

    #[test]
    fn rolling_summary_invalid_previous_falls_back_to_snapshot_verbatim() {
        let (mut memory, tmp_dir) = setup_rolling_memory("st_rolling_invalid_previous");
        let now = Utc::now();
        let old = vec![Message::User {
            content: "旧消息".to_string(),
            timestamp: now,
        }];
        memory.rolling_summary = false;
        memory
            .store_session(
                "rolling-invalid",
                "## 短期滚动摘要 v1\n- 没有来源条目",
                &old,
            )
            .unwrap();
        memory.rolling_summary = true;
        let current = vec![Message::Assistant {
            content: "新消息".to_string(),
            timestamp: now,
            thinking: None,
        }];
        memory
            .store_session("rolling-invalid", "CORRUPT_PREVIOUS_FALLBACK", &current)
            .unwrap();
        let rows = memory.get_recent_sessions(1).unwrap();
        assert_eq!(rows[0].summary, "CORRUPT_PREVIOUS_FALLBACK");
        std::fs::remove_dir_all(&tmp_dir).unwrap_or(());
    }

    #[test]
    fn rolling_summary_long_multiline_snippet_survives_next_window() {
        let (mut memory, tmp_dir) = setup_rolling_memory("st_rolling_long_multiline");
        let now = Utc::now();
        let long = format!("决策：{}\n中段换行\n{}", "头".repeat(450), "尾".repeat(250));
        let first = vec![Message::User {
            content: long,
            timestamp: now,
        }];
        memory
            .store_session("rolling-long", "旧快照", &first)
            .unwrap();
        let second = vec![Message::Assistant {
            content: "第二轮进展".to_string(),
            timestamp: now,
            thinking: None,
        }];
        memory
            .store_session("rolling-long", "第二轮进展", &second)
            .unwrap();
        let rows = memory.get_recent_sessions(1).unwrap();
        let text = &rows[0].summary;
        assert!(
            text.chars().count() <= ROLLING_SUMMARY_MAX_CHARS,
            "摘要必须有输出上限"
        );
        assert!(text.contains("省略"), "超长消息必须显式标记截断: {text}");
        assert!(
            text.contains(&"尾".repeat(200)),
            "下一轮不得丢掉上一份摘要的尾部证据"
        );
        std::fs::remove_dir_all(&tmp_dir).unwrap_or(());
    }

    #[test]
    fn fallback_summary_never_expands_original_hits() {
        let (mut memory, tmp_dir) = setup_rolling_memory("st_fallback_no_expansion");
        let now = Utc::now();
        let msgs = vec![
            Message::User {
                content: "ROLLING_ONLY_DECISION 决定采用仅兜底摘要".to_string(),
                timestamp: now,
            },
            Message::Assistant {
                content: "普通最后消息".to_string(),
                timestamp: now,
                thinking: None,
            },
        ];
        memory
            .store_session("fallback-only", "ORIGINAL_ONLY_SNAPSHOT", &msgs)
            .unwrap();

        let original = memory.search("ORIGINAL_ONLY_SNAPSHOT", 5).unwrap();
        assert_eq!(
            original.len(),
            1,
            "原文有命中时必须直接返回原文: {original:?}"
        );
        assert_eq!(original[0].summary, "ORIGINAL_ONLY_SNAPSHOT");
        let fallback = memory.search("ROLLING_ONLY_DECISION", 5).unwrap();
        assert_eq!(
            fallback.len(),
            1,
            "原文零命中时才允许摘要补位: {fallback:?}"
        );
        assert!(fallback[0].summary.contains(ROLLING_SUMMARY_HEADER));
        assert!(fallback[0].summary.contains("fallback-only#m1"));
        assert_ne!(
            original[0].summary, fallback[0].summary,
            "两个查询不得互相稀释候选"
        );
        std::fs::remove_dir_all(&tmp_dir).unwrap_or(());
    }

    #[test]
    fn bounded_summary_drops_low_signal_and_keeps_salient_refs() {
        let (mut memory, tmp_dir) = setup_bounded_memory("st_bounded_salience");
        let now = Utc::now();
        let msgs = vec![
            Message::User {
                content: "好的，谢谢，确认收到".to_string(),
                timestamp: now,
            },
            Message::Assistant {
                content: "决策：采用有界摘要，必须保留决策来源".to_string(),
                timestamp: now,
                thinking: None,
            },
            Message::User {
                content: "下一步：修复阻塞发布的失败测试".to_string(),
                timestamp: now,
            },
            Message::Assistant {
                content: "已完成，已保存".to_string(),
                timestamp: now,
                thinking: None,
            },
        ];
        memory
            .store_session("bounded-salience", "已完成，已保存", &msgs)
            .unwrap();
        let rows = memory.get_recent_sessions(1).unwrap();
        let text = &rows[0].summary;
        assert!(
            text.chars().count() <= 600,
            "有界摘要不得超过600字符: {}",
            text.chars().count()
        );
        assert!(!text.contains("好的，谢谢"), "寒暄应在有界模式丢弃: {text}");
        assert!(
            !text.contains("已完成，已保存"),
            "纯状态确认应在有界模式丢弃: {text}"
        );
        assert!(
            text.contains("bounded-salience#m2"),
            "决策 ref 必须保留: {text}"
        );
        assert!(
            text.contains("bounded-salience#m3"),
            "未完成下一步/阻塞 ref 必须保留: {text}"
        );
        std::fs::remove_dir_all(&tmp_dir).unwrap_or(());
    }

    #[test]
    fn bounded_summary_hard_cap_keeps_all_output_lines_traceable() {
        let (mut memory, tmp_dir) = setup_bounded_memory("st_bounded_hard_cap");
        let now = Utc::now();
        let msgs = (0..12)
            .map(|index| Message::User {
                content: format!("决策：第{index}条{}", "长".repeat(700)),
                timestamp: now,
            })
            .collect::<Vec<_>>();
        memory
            .store_session("bounded-cap", "末条快照", &msgs)
            .unwrap();
        let rows = memory.get_recent_sessions(1).unwrap();
        let text = &rows[0].summary;
        assert!(
            text.chars().count() <= 600,
            "有界摘要硬上限被突破: {}",
            text.chars().count()
        );
        parse_rolling_items("bounded-cap", text).expect("截断后每个保留句子仍须有合法 ref");
        eprintln!(
            "BOUNDED_CAP_EXAMPLE chars={} tokens={} text={}",
            text.chars().count(),
            crate::context::session::estimate_tokens(text),
            text
        );
        std::fs::remove_dir_all(&tmp_dir).unwrap_or(());
    }

    #[test]
    fn rolling_summary_output_never_exceeds_budget() {
        let (mut memory, tmp_dir) = setup_rolling_memory("st_rolling_output_budget");
        let now = Utc::now();
        let msgs = (0..12)
            .map(|index| Message::User {
                content: format!("决策：第{index}条{}", "长".repeat(700)),
                timestamp: now,
            })
            .collect::<Vec<_>>();
        memory
            .store_session("rolling-budget", "末条快照", &msgs)
            .unwrap();
        let rows = memory.get_recent_sessions(1).unwrap();
        let text = &rows[0].summary;
        assert!(
            text.chars().count() <= ROLLING_SUMMARY_MAX_CHARS,
            "连省略提示在内也不得超过上限: {}",
            text.chars().count()
        );
        assert!(text.contains("省略"));
        std::fs::remove_dir_all(&tmp_dir).unwrap_or(());
    }

    #[test]
    fn rolling_summary_retains_plain_middle_messages() {
        let (mut memory, tmp_dir) = setup_rolling_memory("st_rolling_plain_middle");
        let now = Utc::now();
        let msgs = [
            "第一条普通背景",
            "第二条无关键词事实",
            "第三条普通补充",
            "第四条最近回复",
        ]
        .into_iter()
        .map(|content| Message::User {
            content: content.to_string(),
            timestamp: now,
        })
        .collect::<Vec<_>>();
        memory
            .store_session("rolling-middle", "第四条最近回复", &msgs)
            .unwrap();
        let rows = memory.get_recent_sessions(1).unwrap();
        let text = &rows[0].summary;
        assert!(
            text.contains("第二条无关键词事实"),
            "普通中间消息不得被首尾策略吞掉: {text}"
        );
        assert!(
            text.contains("rolling-middle#m2"),
            "中间消息必须保留可追溯 ref: {text}"
        );
        std::fs::remove_dir_all(&tmp_dir).unwrap_or(());
    }

    #[test]
    fn rolling_summary_default_is_off_after_quality_regression() {
        assert!(!Config::default().memory.short_term_rolling_summary_enabled);
        let legacy: crate::persistence::config::MemoryConfig = serde_json::from_str("{}").unwrap();
        assert!(
            !legacy.short_term_rolling_summary_enabled,
            "旧配置缺字段时必须保持旧行为"
        );
        assert!(!ShortTermMemory::new(Path::new("unused.db")).rolling_summary);
    }

    #[derive(serde::Deserialize)]
    struct RollingBenchFixture {
        families: Vec<RollingBenchFamily>,
    }

    #[derive(serde::Deserialize)]
    struct RollingBenchFamily {
        id: String,
        corpus: Vec<String>,
        queries: Vec<RollingBenchQuery>,
    }

    #[derive(serde::Deserialize)]
    struct RollingBenchQuery {
        text: String,
    }

    #[derive(Default, Debug)]
    struct RollingBenchCell {
        hit: usize,
        returned: usize,
        correct: usize,
        precision_sum: f64,
        scored: usize,
        negative_prompts: usize,
        negative_rows: usize,
        result_chars: usize,
        result_tokens: u64,
    }

    impl RollingBenchCell {
        fn precision(&self) -> f64 {
            self.precision_sum / self.scored.max(1) as f64
        }

        fn observe(&mut self, rows: &[SessionSummary]) {
            self.result_chars += rows
                .iter()
                .map(|row| row.summary.chars().count())
                .sum::<usize>();
            self.result_tokens += rows
                .iter()
                .map(|row| crate::context::session::estimate_tokens(&row.summary))
                .sum::<u64>();
        }
    }

    #[test]
    fn print_rolling_summary_prompt_ab() {
        // 用户预先批准的默认开启门槛：三项必须同时满足，禁止为凑结果改阈值。
        const DEFAULT_ON_MIN_PRECISION: f64 = 0.7083;
        const DEFAULT_ON_MAX_NEGATIVE: usize = 2;
        const DEFAULT_ON_HIT_EXCLUSIVE: usize = 18;
        const NEGATIVES: &[&str] = &[
            "How do I center a flex item in CSS",
            "Write a SQL query for the top ten customers",
            "Why is my React component re-rendering",
            "How to reverse a linked list in Rust",
            "Explain gradient descent learning rate",
            "How do I bake sourdough bread",
            "What is the capital of Norway",
            "Translate good morning into Japanese",
            "How to configure a printer on macOS",
            "Best exercises for lower back mobility",
            "怎么做红烧肉",
            "解释光合作用",
        ];
        let fixture: RollingBenchFixture =
            serde_json::from_str(crate::memory::recall_probe::FIXTURE)
                .expect("滚动摘要基准夹具必须可解析");
        assert_eq!(fixture.families.len(), 15);
        let tmp_dir = crate::tests::test_serialization::unique_temp_path("st_rolling_ab");
        std::fs::create_dir_all(&tmp_dir).unwrap();
        let mut old = ShortTermMemory::new(&tmp_dir.join("old.db")).with_rolling_summary(false);
        let mut unbounded = ShortTermMemory::new(&tmp_dir.join("unbounded.db"))
            .with_rolling_summary(true)
            .with_rolling_summary_budget_chars(ROLLING_SUMMARY_MAX_CHARS)
            .with_rolling_fallback(false);
        let mut bounded = ShortTermMemory::new(&tmp_dir.join("bounded.db"))
            .with_rolling_summary(true)
            .with_rolling_summary_budget_chars(ROLLING_SUMMARY_BOUNDED_CHARS)
            .with_rolling_fallback(false);
        let mut fallback = ShortTermMemory::new(&tmp_dir.join("fallback.db"))
            .with_rolling_summary(true)
            .with_rolling_summary_budget_chars(ROLLING_SUMMARY_BOUNDED_CHARS);
        old.init().unwrap();
        unbounded.init().unwrap();
        bounded.init().unwrap();
        fallback.init().unwrap();
        let now = Utc::now();
        for (family_index, family) in fixture.families.iter().enumerate() {
            let messages: Vec<Message> = family
                .corpus
                .iter()
                .enumerate()
                .map(|(index, text)| {
                    if index % 2 == 0 {
                        Message::User {
                            content: text.clone(),
                            timestamp: now,
                        }
                    } else {
                        Message::Assistant {
                            content: text.clone(),
                            timestamp: now,
                            thinking: None,
                        }
                    }
                })
                .collect();
            let snapshot = family.corpus.last().expect("每族至少一条语料");
            for memory in [&mut old, &mut unbounded, &mut bounded, &mut fallback] {
                memory
                    .store_session(&format!("bench-{family_index}"), snapshot, &messages)
                    .unwrap();
            }
        }
        let old_rows = old.get_recent_sessions(20).unwrap();
        let unbounded_rows = unbounded.get_recent_sessions(20).unwrap();
        let bounded_rows = bounded.get_recent_sessions(20).unwrap();
        let fallback_rows = fallback.get_recent_sessions(20).unwrap();
        assert!(old_rows
            .iter()
            .all(|row| !row.summary.contains(ROLLING_SUMMARY_HEADER)));
        assert!(unbounded_rows
            .iter()
            .all(|row| row.summary.contains(ROLLING_SUMMARY_HEADER)));
        assert!(bounded_rows
            .iter()
            .all(|row| row.summary.contains(ROLLING_SUMMARY_HEADER)));
        assert!(fallback_rows
            .iter()
            .all(|row| row.summary.contains(ROLLING_SUMMARY_HEADER)));
        assert!(bounded_rows
            .iter()
            .all(|row| row.summary.chars().count() <= ROLLING_SUMMARY_BOUNDED_CHARS));
        assert!(fallback_rows
            .iter()
            .all(|row| row.summary.chars().count() <= ROLLING_SUMMARY_BOUNDED_CHARS));
        let tokens = |rows: &[SessionSummary]| {
            rows.iter()
                .map(|row| crate::context::session::estimate_tokens(&row.summary))
                .sum::<u64>()
        };
        let old_tokens = tokens(&old_rows);
        let unbounded_tokens = tokens(&unbounded_rows);
        let bounded_tokens = tokens(&bounded_rows);
        let fallback_tokens = tokens(&fallback_rows);

        let mut old_cell = RollingBenchCell::default();
        let mut unbounded_cell = RollingBenchCell::default();
        let mut bounded_cell = RollingBenchCell::default();
        let mut fallback_cell = RollingBenchCell::default();
        let mut query_count = 0usize;
        for (family_index, family) in fixture.families.iter().enumerate() {
            for query in &family.queries {
                query_count += 1;
                for (memory, cell) in [
                    (&old, &mut old_cell),
                    (&unbounded, &mut unbounded_cell),
                    (&bounded, &mut bounded_cell),
                    (&fallback, &mut fallback_cell),
                ] {
                    let rows = memory.search(&query.text, 5).unwrap();
                    cell.observe(&rows);
                    let correct = rows
                        .iter()
                        .filter(|row| row.session_id == format!("bench-{family_index}"))
                        .count();
                    if correct > 0 {
                        cell.hit += 1;
                    }
                    cell.returned += rows.len();
                    cell.correct += correct;
                    if !rows.is_empty() {
                        cell.precision_sum += correct as f64 / rows.len() as f64;
                        cell.scored += 1;
                    }
                }
            }
        }
        assert_eq!(query_count, 45);
        for query in NEGATIVES {
            for (memory, cell) in [
                (&old, &mut old_cell),
                (&unbounded, &mut unbounded_cell),
                (&bounded, &mut bounded_cell),
                (&fallback, &mut fallback_cell),
            ] {
                let rows = memory.search(query, 5).unwrap();
                cell.observe(&rows);
                if !rows.is_empty() {
                    cell.negative_prompts += 1;
                    cell.negative_rows += rows.len();
                }
            }
        }
        let report = |name: &str, cell: &RollingBenchCell, tokens: u64| {
            json!({
                "mode": name,
                "hit_at_5": cell.hit,
                "hit_rate": cell.hit as f64 / query_count as f64,
                "true_hit_prompts": cell.hit,
                "injected_rows": cell.returned,
                "correct_rows": cell.correct,
                "macro_precision": cell.precision(),
                "micro_precision": cell.correct as f64 / cell.returned.max(1) as f64,
                "negative_prompts": NEGATIVES.len(),
                "negative_false_prompts": cell.negative_prompts,
                "negative_false_rows": cell.negative_rows,
                "summary_tokens_estimate_total_15_stored": tokens,
                "result_chars_total": cell.result_chars,
                "result_tokens_estimate_total": cell.result_tokens,
            })
        };
        let old_report = report("legacy_last_snapshot", &old_cell, old_tokens);
        let unbounded_report = report(
            "rolling_unbounded_6000_chars",
            &unbounded_cell,
            unbounded_tokens,
        );
        let bounded_report = report("rolling_bounded_600_chars", &bounded_cell, bounded_tokens);
        let fallback_report = report(
            "rolling_fallback_600_chars",
            &fallback_cell,
            fallback_tokens,
        );
        let default_on_allowed = fallback_cell.precision() >= DEFAULT_ON_MIN_PRECISION
            && fallback_cell.negative_prompts <= DEFAULT_ON_MAX_NEGATIVE
            && fallback_cell.hit > DEFAULT_ON_HIT_EXCLUSIVE;
        eprintln!(
            "SHORT_TERM_ROLLING_AB {}",
            json!({
                "queries": query_count,
                "top_k": 5,
                "negative_prompts": NEGATIVES.len(),
                "gate": {
                    "min_macro_precision": DEFAULT_ON_MIN_PRECISION,
                    "max_negative_false_prompts": DEFAULT_ON_MAX_NEGATIVE,
                    "hit_at_5_greater_than": DEFAULT_ON_HIT_EXCLUSIVE,
                    "fallback_default_on_allowed": default_on_allowed,
                },
                "old": old_report,
                "unbounded": unbounded_report,
                "bounded": bounded_report,
                "fallback": fallback_report,
            })
        );
        std::fs::remove_dir_all(&tmp_dir).unwrap_or(());
    }

    #[test]
    fn diagnose_bounded_injection_sizes() {
        let fixture: RollingBenchFixture =
            serde_json::from_str(crate::memory::recall_probe::FIXTURE).expect("诊断夹具必须可解析");
        let tmp_dir = crate::tests::test_serialization::unique_temp_path("st_bounded_size_probe");
        std::fs::create_dir_all(&tmp_dir).unwrap();
        let mut old = ShortTermMemory::new(&tmp_dir.join("old.db")).with_rolling_summary(false);
        let mut unbounded = ShortTermMemory::new(&tmp_dir.join("unbounded.db"))
            .with_rolling_summary(true)
            .with_rolling_summary_budget_chars(ROLLING_SUMMARY_MAX_CHARS)
            .with_rolling_fallback(false);
        let mut bounded = ShortTermMemory::new(&tmp_dir.join("bounded.db"))
            .with_rolling_summary(true)
            .with_rolling_summary_budget_chars(ROLLING_SUMMARY_BOUNDED_CHARS)
            .with_rolling_fallback(false);
        old.init().unwrap();
        unbounded.init().unwrap();
        bounded.init().unwrap();
        let now = Utc::now();
        for (family_index, family) in fixture.families.iter().enumerate() {
            let messages: Vec<Message> = family
                .corpus
                .iter()
                .enumerate()
                .map(|(index, text)| {
                    if index % 2 == 0 {
                        Message::User {
                            content: text.clone(),
                            timestamp: now,
                        }
                    } else {
                        Message::Assistant {
                            content: text.clone(),
                            timestamp: now,
                            thinking: None,
                        }
                    }
                })
                .collect();
            let snapshot = family.corpus.last().unwrap();
            for memory in [&mut old, &mut unbounded, &mut bounded] {
                memory
                    .store_session(&format!("bench-{family_index}"), snapshot, &messages)
                    .unwrap();
            }
        }
        let (family_index, family) = fixture
            .families
            .iter()
            .enumerate()
            .find(|(_, family)| family.id == "en-fts5-delete")
            .unwrap();
        let cases = [
            (family.queries[1].text.as_str(), Some(family_index)),
            ("How to reverse a linked list in Rust", None),
            ("Write a SQL query for the top ten customers", None),
        ];
        for (query, expected) in cases {
            for (mode, memory) in [
                ("legacy", &old),
                ("unbounded", &unbounded),
                ("bounded", &bounded),
            ] {
                let rows = memory.search(query, 5).unwrap();
                let items: Vec<_> = rows
                    .iter()
                    .map(|row| {
                        let correct = expected
                            .map(|index| row.session_id == format!("bench-{index}"))
                            .unwrap_or(false);
                        json!({
                            "session": row.session_id,
                            "correct": correct,
                            "chars": row.summary.chars().count(),
                            "tokens": crate::context::session::estimate_tokens(&row.summary),
                            "preview": row.summary.chars().take(180).collect::<String>(),
                        })
                    })
                    .collect();
                let total_chars: usize = rows.iter().map(|row| row.summary.chars().count()).sum();
                let total_tokens: u64 = rows
                    .iter()
                    .map(|row| crate::context::session::estimate_tokens(&row.summary))
                    .sum();
                eprintln!(
                    "INJECTION_SIZE_EXAMPLE {}",
                    json!({
                        "mode": mode,
                        "query": query,
                        "expected_family": expected,
                        "row_count": rows.len(),
                        "total_chars": total_chars,
                        "total_tokens_estimate": total_tokens,
                        "rows": items,
                    })
                );
            }
        }
        std::fs::remove_dir_all(&tmp_dir).unwrap_or(());
    }

    #[test]
    fn test_short_term_store_and_search() {
        let (mut memory, tmp_dir) = setup_memory("st_search");
        let now = Utc::now();

        let msgs = vec![
            Message::User {
                content: "What is Rust?".to_string(),
                timestamp: now,
            },
            Message::Assistant {
                content: "Rust is a systems programming language.".to_string(),
                timestamp: now,
                thinking: None,
            },
        ];
        memory
            .store_session(
                "session-1",
                "Discussion about Rust programming language",
                &msgs,
            )
            .unwrap();

        let msgs2 = vec![
            Message::User {
                content: "Tell me about Python.".to_string(),
                timestamp: now,
            },
            Message::Assistant {
                content: "Python is a high-level programming language.".to_string(),
                timestamp: now,
                thinking: None,
            },
        ];
        memory
            .store_session("session-2", "Discussion about Python", &msgs2)
            .unwrap();

        // Search for Rust
        let results = memory.search("Rust", 10).unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].session_id, "session-1");

        // Search for programming (only in session-1's summary)
        let results = memory.search("programming", 10).unwrap();
        assert_eq!(results.len(), 1);

        // Search for Python
        let results = memory.search("Python", 10).unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].session_id, "session-2");

        std::fs::remove_dir_all(&tmp_dir).unwrap_or(());
    }

    #[test]
    fn test_short_term_recent_sessions() {
        let (mut memory, tmp_dir) = setup_memory("st_recent");
        let now = Utc::now();

        for i in 0..5 {
            let msgs = vec![Message::User {
                content: format!("msg {}", i),
                timestamp: now,
            }];
            memory
                .store_session(&format!("session-{}", i), &format!("Session {}", i), &msgs)
                .unwrap();
        }

        let recent = memory.get_recent_sessions(3).unwrap();
        assert_eq!(recent.len(), 3);
        // 最新的在前
        assert_eq!(recent[0].session_id, "session-4");

        std::fs::remove_dir_all(&tmp_dir).unwrap_or(());
    }

    #[test]
    fn test_short_term_delete_session() {
        let (mut memory, tmp_dir) = setup_memory("st_delete");
        let now = Utc::now();

        let msgs = vec![Message::User {
            content: "hello".to_string(),
            timestamp: now,
        }];
        memory
            .store_session("session-1", "Test session", &msgs)
            .unwrap();
        assert_eq!(memory.session_count().unwrap(), 1);

        memory.delete_session("session-1").unwrap();
        assert_eq!(memory.session_count().unwrap(), 0);

        std::fs::remove_dir_all(&tmp_dir).unwrap_or(());
    }

    /// 回归守卫：重复沉淀同一会话不得产生孤儿 FTS 行。
    ///
    /// 旧实现 REPLACE 内容行却不撤销旧 FTS 条目，每次沉淀泄漏一行、跨轮无限增长。
    #[test]
    fn test_short_term_repeated_store_does_not_orphan_fts() {
        let (mut memory, tmp_dir) = setup_memory("st_no_orphan");
        let now = Utc::now();
        let msgs = vec![Message::User {
            content: "hello".to_string(),
            timestamp: now,
        }];
        for i in 0..5 {
            memory
                .store_session("s1", &format!("summary {i}"), &msgs)
                .unwrap();
        }
        assert_eq!(memory.session_count().unwrap(), 1, "内容表应只有 1 行");
        let db = memory.db().unwrap();
        let fts_rows: i64 = db
            .query_row("SELECT COUNT(*) FROM short_term_sessions_fts", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(fts_rows, 1, "FTS 索引不得残留孤儿行（旧实现会留 4 行）");
        let hits = memory.search("summary", 10).unwrap();
        assert_eq!(hits.len(), 1, "同一会话只应命中一次");

        std::fs::remove_dir_all(&tmp_dir).unwrap_or(());
    }

    #[test]
    fn test_short_term_session_count() {
        let (mut memory, tmp_dir) = setup_memory("st_count");
        let now = Utc::now();

        assert_eq!(memory.session_count().unwrap(), 0);

        for i in 0..3 {
            let msgs = vec![Message::User {
                content: format!("msg {}", i),
                timestamp: now,
            }];
            memory
                .store_session(&format!("session-{}", i), &format!("Session {}", i), &msgs)
                .unwrap();
        }
        assert_eq!(memory.session_count().unwrap(), 3);

        std::fs::remove_dir_all(&tmp_dir).unwrap_or(());
    }

    // ── D4：FTS5 中文可用 + 上限可配 + 查询语法不得暴露 ──────────────────────

    fn one_msg(now: chrono::DateTime<Utc>) -> Vec<Message> {
        vec![Message::User {
            content: "x".into(),
            timestamp: now,
        }]
    }

    /// D4 判据（spec §D4）：**中文摘要必须能被中文查询检索到**。
    ///
    /// 旧 schema 让 FTS5 直接索引原始 `summary`，而 unicode61 把一整段没有空格的中文
    /// 当成**一个** token ——「审批卡片」匹配不到「审批卡片在重连以后自己折叠了」，
    /// 实测 fts5 hit@5 = **0.0%**（这正是 S1 探针判「先修地基」的直接原因）。
    #[test]
    fn chinese_summaries_are_found_by_chinese_queries() {
        let (mut memory, tmp_dir) = setup_memory("st_cjk");
        let now = Utc::now();
        memory
            .store_session("s1", "审批卡片在重连以后自己折叠了", &one_msg(now))
            .unwrap();
        memory
            .store_session("s2", "侧栏会话列表的删除确认框文案", &one_msg(now))
            .unwrap();
        memory
            .store_session("s3", "打包脚本漏掉了 migrations 目录", &one_msg(now))
            .unwrap();
        memory
            .store_session(
                "s4",
                "Discussion about Rust programming language",
                &one_msg(now),
            )
            .unwrap();

        for (query, expect) in [
            ("审批卡片", "s1"),
            ("折叠", "s1"),
            ("删除确认", "s2"),
            ("打包脚本", "s3"),
            ("migrations", "s3"),
            ("Rust", "s4"),
        ] {
            let hits = memory.search(query, 5).unwrap();
            assert!(
                hits.iter().any(|h| h.session_id == expect),
                "查询 {query:?} 应命中 {expect}，实得 {hits:?}"
            );
        }

        // 精确度否定面：中文查询不得把英文会话一起捞上来
        let hits = memory.search("审批卡片", 5).unwrap();
        assert_eq!(hits.len(), 1, "中文查询应只命中一条，实得 {hits:?}");

        std::fs::remove_dir_all(&tmp_dir).unwrap_or(());
    }

    /// D3：写入索引与查询编译必须复用同一个分词器，且同段中文逐 token 相等。
    #[test]
    fn cjk_index_and_query_tokenization_are_token_for_token_identical() {
        let text = "审批卡片重连";
        let indexed = normalize_for_index(text);
        let query = query_terms(text);
        assert_eq!(lexical::tokens(text), query, "写入侧与查询侧分词漂移");
        assert_eq!(indexed, query.join(" "), "落盘索引不是查询侧同一组词元");
    }

    /// 检索用的归一化副本**不得**污染展示字段：返回的 `summary` 必须与写入时逐字相同。
    #[test]
    fn search_returns_the_original_summary_unchanged() {
        let (mut memory, tmp_dir) = setup_memory("st_display_copy");
        let now = Utc::now();
        let original = "审批卡片在重连以后自己折叠了";
        memory.store_session("s1", original, &one_msg(now)).unwrap();

        let hits = memory.search("审批", 5).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].summary, original, "展示文案不得带上分词插入的空格");

        std::fs::remove_dir_all(&tmp_dir).unwrap_or(());
    }

    /// `match_expression` 的四条口径**各自**都得有牙。
    ///
    /// ⚠️ 为什么不能只靠下面那条行为用例：实测把引号那层摘掉（`.map(|t| t)`）后，
    /// 本模块 12 条行为用例**全绿** —— 因为分词器早就吃掉了 `:` `*` `(` `-` 这些标点，
    /// 运算符词又被另一道防线剔除，两道防线盖的是同一块面，行为测试看不见其中任何一层。
    /// 所以直接把编译结果钉住（同 AGENTS.md §4「单点采样 = 恒绿的守卫」那条教训）。
    ///
    /// 连接符与词元口径都写在断言里，不是形式主义：`recall_probe` 的并排测量给出
    /// AND + 全词元 = **0/45 命中**、OR + 全词元 = 精度 0.409（停用词碰撞），
    /// 这两个数只有钉在字符串上才拦得住「改回 AND」或「顺手去掉实词过滤」。
    #[test]
    fn match_expression_compiles_user_text_into_data() {
        // ① 运算符词元被剔除，其余逐词元加引号、以 OR 连接
        assert_eq!(match_expression("Rust AND").as_deref(), Some("\"rust\""));
        assert_eq!(match_expression("NOT Rust").as_deref(), Some("\"rust\""));
        assert_eq!(
            match_expression("审批 OR 卡片").as_deref(),
            Some("\"审批\" OR \"卡片\""),
            "中文只留二字以上的词元：单字 审/批/卡/片 是 bm25 噪声源（实测精度 0.547 → 0.663）"
        );
        // ② 语法字符永远进不了表达式：`:` 不成列选择器、`*` 不成前缀、`"` 不闭合引号
        assert_eq!(
            match_expression("session_id:s1 (审批*) \" NOT").as_deref(),
            Some("\"session\" OR \"id\" OR \"s1\" OR \"审批\""),
            "去重 + 剔除运算符 + 逐词元引号，三者同时生效"
        );
        // ③ 停用词与纯数字不进表达式（否则「why does the …」会去匹配恰好写着 the 的文档）
        assert_eq!(
            match_expression("why does the gateway return 501").as_deref(),
            Some("\"gateway\" OR \"return\"")
        );
        // ④ 实词被滤空时回落到全词元：单字查询不该什么都搜不到
        assert_eq!(match_expression("坏").as_deref(), Some("\"坏\""));

        // 没有词元 = 没有条件，绝不能退化成「匹配全部」
        assert_eq!(match_expression(""), None);
        assert_eq!(match_expression("and or not near"), None);
        assert_eq!(match_expression("！！！，。，"), None);

        // 表达式有长度上限（超限是 SQLite 报错，不是降级）：截断只放宽条件
        let long: String = (0..40).map(|i| format!("w{i} ")).collect();
        assert_eq!(match_expression(&long).unwrap().split(" OR ").count(), 32);
    }

    /// 反向自证：**两个词都真实存在、但从不共现**的查询必须仍能召回。
    ///
    /// 这条是「连接符 = OR」的行为级证据。首版用 AND，实测全库 hit@5 = **0.0%**（45 条查询
    /// 全饿死），而当时的真实库探针只试了 `配置`、`技术方案` 这种两词查询，恰好落在 AND
    /// 还能命中的区间，于是把坏口径当成可用口径放行了。
    #[test]
    fn terms_that_never_co_occur_still_recall_their_own_rows() {
        let (mut memory, tmp_dir) = setup_memory("st_or_not_and");
        let now = Utc::now();
        memory
            .store_session("s1", "审批卡片的队列转发", &one_msg(now))
            .unwrap();
        memory
            .store_session("s2", "限流键采信了调用方的头", &one_msg(now))
            .unwrap();

        // 「审批」只在 s1、「限流」只在 s2：AND 语义下这条查询必然 0 命中
        let ids: Vec<String> = memory
            .search("审批 限流", 5)
            .unwrap()
            .into_iter()
            .map(|h| h.session_id)
            .collect();
        assert_eq!(ids, ["s1", "s2"], "OR 口径下两个词各回自己的行");

        std::fs::remove_dir_all(&tmp_dir).unwrap_or(());
    }

    /// 用户文本永远是**数据**，不是 FTS5 查询语法。
    ///
    /// 旧实现把原始串直接塞进 `MATCH ?1`。实测（修前先探了一遍，结论和直觉不一样）：
    /// **一个错误都不抛，全部静默改语义** —— 这比报错更糟，因为调用方看到的是一次
    /// 「正常但空」的检索，谁也不会怀疑查询语法：
    /// - `"Rust AND"` → 0 条（`Rust` 单独查是 1 条）；`"NOT Rust"` → 0 条
    /// - `"审批 OR Rust"` → **只回英文那条**（`OR` 当了运算符）
    /// - `"审批*"` → 前缀匹配生效；`"NEAR 审批 卡片"` → 邻近运算符生效
    /// - `"session_id:s1"` → 列选择器生效，命中 s1（内部列名成了一个可注入的查询面）
    /// - `"\\""` / `"("` → 被吞掉，0 条
    ///
    /// 逐词元加引号后，它们一律只是词元。
    ///
    /// ⚠️ 第二条防线在 [`session_id_is_not_a_searchable_column`] 里：改成 OR 之后，
    /// 光靠「不成列选择器」不够 —— `session_id` 这一列**本身被索引**时，
    /// `"session"` / `"s1"` 这些词元照样能靠 id 命中整行。
    #[test]
    fn user_text_never_reaches_the_fts_query_parser() {
        let (mut memory, tmp_dir) = setup_memory("st_match_escape");
        let now = Utc::now();
        memory
            .store_session("s1", "审批卡片在重连以后自己折叠了", &one_msg(now))
            .unwrap();
        memory
            .store_session("s2", "Discussion about Rust programming", &one_msg(now))
            .unwrap();

        for hostile in [
            "Rust AND",
            "Rust OR",
            "\"",
            "-审批",
            "(审批",
            ")审批(",
            "审批*",
            "NEAR 审批 卡片",
            "NEAR(审批 卡片)",
            "*",
            ":",
            "OR",
            "审批 \" 卡片",
            "审批:(OR NEAR) \"*\"",
            "session_id:s1",
        ] {
            let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                memory.search(hostile, 5)
            }));
            let (exit, detail) = match outcome {
                Ok(Ok(_)) => (0, String::new()),
                Ok(Err(e)) => (1, e.to_string()),
                Err(_) => (101, "panic".to_string()),
            };
            eprintln!("FTS_INJECTION query={hostile:?} exit={exit} {detail}");
            assert_eq!(
                exit, 0,
                "查询 {hostile:?} 不得 panic 或抛 SQL 语法错：{detail}"
            );
        }

        let ids = |q: &str| -> Vec<String> {
            memory
                .search(q, 5)
                .unwrap()
                .into_iter()
                .map(|h| h.session_id)
                .collect()
        };
        // 运算符词是**剔除**，不是「文档里必须有 or 这个词」的硬要求（那等于又造一个绝对门）
        assert_eq!(ids("审批 OR 卡片"), ["s1"], "旧行为：只回英文那条");
        assert_eq!(ids("Rust AND"), ["s2"], "旧行为：谁都不回（0 条）");
        assert_eq!(ids("NOT Rust"), ["s2"], "旧行为：0 条");
        assert_eq!(ids("(审批"), ["s1"], "旧行为：0 条");
        assert_eq!(ids("审批*"), ["s1"], "前缀运算符不再参与，只按词元匹配");
        // 列名不再被当成列选择器：那几个拉丁词在中文摘要里根本不存在
        assert!(
            ids("session_id:s1").is_empty(),
            "列选择器不得生效，实得 {:?}",
            ids("session_id:s1")
        );

        // 空查询：没有词元就没有条件，如实返回空，绝不退化成「匹配全部」
        assert!(ids("").is_empty());
        assert!(ids("！！！，。，").is_empty());
        assert!(
            ids("and or not").is_empty(),
            "整条查询全是运算符时也不得匹配全部"
        );

        std::fs::remove_dir_all(&tmp_dir).unwrap_or(());
    }

    /// 会话 id 是**标识符**，不是内容：它一旦进了 FTS 索引，任何含 id 片段的查询都会靠
    /// id 命中「全部」会话。
    ///
    /// 真实 id 形如 `agent:main:webchat:1730…`，unicode61 把它切成 `agent`/`main`/`webchat`，
    /// 于是「how does the agent loop work」这类查询的命中与摘要写的是什么**完全无关**
    /// （而且 bm25 会把这些行一起排进 top-K）。
    ///
    /// ⚠️ 旧的 AND 口径把这条藏住了 —— 它要求每个词元同现，而 `session`/`id` 几乎不与
    /// 摘要同现。把连接符改成 OR 之后，上面那条 `session_id:s1` 断言**当场变红**（实测
    /// 返回 `["s1"]`），这条才显形。所以修法不是「别把 `:` 当语法」，而是**这一列根本
    /// 不该参与匹配**。
    #[test]
    fn session_id_is_not_a_searchable_column() {
        let (mut memory, tmp_dir) = setup_memory("st_id_not_indexed");
        let now = Utc::now();
        // id 里带一个拉丁词，摘要里一次都不出现。
        memory
            .store_session(
                "agent:main:zebra:1",
                "审批卡片在重连以后自己折叠了",
                &one_msg(now),
            )
            .unwrap();
        memory
            .store_session("s2", "Discussion about Rust programming", &one_msg(now))
            .unwrap();

        let ids = |q: &str| -> Vec<String> {
            memory
                .search(q, 5)
                .unwrap()
                .into_iter()
                .map(|h| h.session_id)
                .collect()
        };
        // 正向自证：索引没坏、摘要照常可检索（否则下面三条会因为「整个索引是空的」而恒绿）。
        assert_eq!(ids("审批卡片"), ["agent:main:zebra:1"]);
        assert_eq!(ids("Rust"), ["s2"]);
        // 只出现在 id 里的词必须什么都搜不到（旧 schema 下它命中整表）。
        assert!(
            ids("zebra").is_empty(),
            "id 片段不得成为匹配来源，实得 {:?}",
            ids("zebra")
        );
        assert!(
            ids("agent").is_empty(),
            "真实 id 前缀不得成为匹配来源，实得 {:?}",
            ids("agent")
        );
        assert!(ids("main").is_empty(), "实得 {:?}", ids("main"));

        // schema 层再钉一次：行为断言只证明「这一列不匹配」，DDL 才证明「它为什么不匹配」。
        let sql: String = memory
            .db()
            .unwrap()
            .query_row(
                "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'short_term_sessions_fts'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(
            sql.contains("session_id UNINDEXED"),
            "虚表定义没把 id 排除出索引：{sql}"
        );

        std::fs::remove_dir_all(&tmp_dir).unwrap_or(());
    }

    /// 机器上躺着的是**已索引 id 的那一版虚表**，而 `CREATE VIRTUAL TABLE IF NOT EXISTS`
    /// 对它是个 no-op —— 所以迁移必须能认出「定义存在、口径不对」并重建。
    ///
    /// 少了这一步，修 DDL 只对新建库生效，真实用户的库带着旧定义继续把 id 当内容匹配。
    #[test]
    fn init_rebuilds_an_fts_table_that_indexes_the_session_id() {
        let tmp_dir = crate::tests::test_serialization::unique_temp_path("st_id_migration");
        std::fs::create_dir_all(&tmp_dir).unwrap();
        let db_path = tmp_dir.join("short_term.db");
        let _ = std::fs::remove_file(&db_path);

        {
            let old = Connection::open(&db_path).unwrap();
            old.execute_batch(
                "CREATE TABLE short_term_sessions (
                    session_id TEXT PRIMARY KEY,
                    summary TEXT NOT NULL,
                    state TEXT NOT NULL DEFAULT 'Ready',
                    message_count INTEGER DEFAULT 0,
                    tokens_used INTEGER DEFAULT 0,
                    created_at TEXT NOT NULL,
                    updated_at TEXT NOT NULL,
                    search_text TEXT NOT NULL DEFAULT ''
                );
                CREATE VIRTUAL TABLE short_term_sessions_fts USING fts5(
                    session_id, search_text, content='short_term_sessions', content_rowid='rowid'
                );
                INSERT INTO short_term_sessions (session_id, summary, created_at, updated_at, search_text)
                    VALUES ('agent:main:zebra:1', '审批卡片在重连以后自己折叠了',
                            '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z', '审 批 审批 卡 片 卡片');
                -- 外部内容虚表不会自动同步，旧库是靠这一句把 id 写进索引的。
                INSERT INTO short_term_sessions_fts (rowid, session_id, search_text)
                    SELECT rowid, session_id, search_text FROM short_term_sessions;",
            )
            .unwrap();
            // 旧库的索引里确实带着 id 列的词元 —— 先把「缺陷现场」造出来。
            let hit: i64 = old
                .query_row(
                    "SELECT count(*) FROM short_term_sessions_fts WHERE short_term_sessions_fts MATCH '\"zebra\"'",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(
                hit, 1,
                "夹具没造出旧 schema 的 id 命中，这条测试将什么都证明不了"
            );
        }

        let mut memory = ShortTermMemory::new(&db_path);
        memory.init().unwrap();
        assert_eq!(memory.session_count().unwrap(), 1, "重建虚表不许丢数据");
        assert!(
            memory
                .search("审批卡片", 5)
                .unwrap()
                .iter()
                .any(|h| h.session_id == "agent:main:zebra:1"),
            "旧库升完必须照常可检索"
        );
        assert!(
            memory.search("zebra", 5).unwrap().is_empty(),
            "升级后 id 片段仍不得命中：实得 {:?}",
            memory.search("zebra", 5).unwrap()
        );

        std::fs::remove_dir_all(&tmp_dir).unwrap_or(());
    }
    /// 默认留存上限必须容纳真实工作量：旧值 50 意味着**跑两周就把自己检索不回来了**。
    #[test]
    fn default_retention_keeps_far_more_than_fifty_sessions() {
        let (mut memory, tmp_dir) = setup_memory("st_retention");
        let now = Utc::now();
        for i in 0..600 {
            memory
                .store_session(
                    &format!("session-{i:04}"),
                    &format!("第 {i} 场会话的中文摘要 · 关于审批卡片"),
                    &one_msg(now),
                )
                .unwrap();
        }
        assert_eq!(
            memory.session_count().unwrap(),
            600,
            "600 条写入后必须全部留存"
        );

        let hits = memory.search("审批卡片", 5).unwrap();
        assert_eq!(hits.len(), 5, "检索应照常工作（limit 生效，不是全表）");

        std::fs::remove_dir_all(&tmp_dir).unwrap_or(());
    }

    /// 上限**可配**，且淘汰仍然真实发生（外部内容 FTS 不得留下孤儿行）。
    #[test]
    fn max_sessions_is_configurable_and_eviction_stays_consistent() {
        let tmp_dir = crate::tests::test_serialization::unique_temp_path("st_cap");
        std::fs::create_dir_all(&tmp_dir).unwrap();
        let db_path = tmp_dir.join("short_term.db");
        let _ = std::fs::remove_file(&db_path);
        let mut memory = ShortTermMemory::new(&db_path).with_max_sessions(3);
        memory.init().unwrap();
        let now = Utc::now();
        for i in 0..5 {
            memory
                .store_session(&format!("s{i}"), &format!("会话 {i} 的摘要"), &one_msg(now))
                .unwrap();
        }
        assert_eq!(memory.session_count().unwrap(), 3);

        let db = memory.db().unwrap();
        let fts_rows: i64 = db
            .query_row("SELECT COUNT(*) FROM short_term_sessions_fts", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(
            fts_rows, 3,
            "内容行与 FTS 行必须一一对应（孤儿行是历史缺陷）"
        );
        let orphans: i64 = db
            .query_row(
                "SELECT COUNT(*) FROM short_term_sessions_fts f
                 WHERE NOT EXISTS (SELECT 1 FROM short_term_sessions s WHERE s.rowid = f.rowid)",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            orphans, 0,
            "FTS 里不得有指向已删除会话的行",
            // ⚠️ 这两条**都看不见 ghost**：无 MATCH 的扫描取不出词项索引里的残留条目。
            // 淘汰真正留下的 ghost 由 `evicted_sessions_stop_matching_survivors_keep_matching`
            // 用原始 MATCH 往返钉住（那里附了变异前后的实测对照表）。
        );

        std::fs::remove_dir_all(&tmp_dir).unwrap_or(());
    }

    /// 磁盘满（ENOSPC）必须显式失败并整体回滚：不得静默成功，也不得写半截。
    #[test]
    fn enospc_during_retention_fails_explicitly_and_rolls_back() {
        let tmp_dir = crate::tests::test_serialization::unique_temp_path("st_enospc");
        std::fs::create_dir_all(&tmp_dir).unwrap();
        let db_path = tmp_dir.join("short_term.db");
        let _ = std::fs::remove_file(&db_path);
        let mut memory = ShortTermMemory::new(&db_path).with_max_sessions(2);
        memory.init().unwrap();
        let now = Utc::now();
        memory
            .store_session("s0", "会话 0 摘要", &one_msg(now))
            .unwrap();
        memory
            .store_session("s1", "会话 1 摘要", &one_msg(now))
            .unwrap();

        {
            let _guard = crate::persistence::fault_inject::arm(
                crate::persistence::fault_inject::FaultPoint::RetentionEvict,
            );
            let error = memory
                .store_session("s2", "会话 2 摘要", &one_msg(now))
                .expect_err("磁盘满不得静默成功");
            assert!(error.to_string().contains("ENOSPC"), "{error}");
            assert!(
                error.to_string().contains("retention_evict"),
                "错误必须可归因到注入点：{error}"
            );
        }

        // 事务回滚：新会话、旧会话、FTS 索引三者都保持失败前的状态。
        assert_eq!(memory.session_count().unwrap(), 2, "失败必须整体回滚");
        let recent = memory.get_recent_sessions(10).unwrap();
        assert!(
            recent.iter().all(|s| s.session_id != "s2"),
            "失败的新会话不得留下内容行"
        );
        let db = memory.db().unwrap();
        let fts_rows: i64 = db
            .query_row("SELECT COUNT(*) FROM short_term_sessions_fts", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(fts_rows, 2, "失败的新会话不得留下 FTS 条目");

        // 解除注入后同一条写入必须成功 —— 证明失败来自注入而非夹具本身。
        memory
            .store_session("s2", "会话 2 摘要", &one_msg(now))
            .unwrap();
        assert_eq!(memory.session_count().unwrap(), 2);
        assert!(
            memory
                .get_recent_sessions(10)
                .unwrap()
                .iter()
                .any(|s| s.session_id == "s2"),
            "解除注入后新会话应正常写入（并正常淘汰最旧会话）"
        );
        std::fs::remove_dir_all(&tmp_dir).unwrap_or(());
    }

    /// 淘汰的**用户可见契约**：被赶走的会话再也搜不到，留下的照旧搜得到。
    ///
    /// ⚠️ 判据必须是**原始 MATCH 往返**，不能是 `COUNT(*)` / rowid 扫描 / 「索引行 JOIN 内容行」。
    /// 实测（同一夹具 6 存 3 留，两列分别对应「逐行 delete」与「把逐行 delete 摘掉的变异」）：
    ///
    /// | 观测 | 逐行 `'delete'` | 摘掉 `'delete'` |
    /// |---|---|---|
    /// | `COUNT(*) FROM …_fts` | 3 | 3 |
    /// | `SELECT rowid FROM …_fts`（无 MATCH） | `[4,5,6]` | `[4,5,6]` |
    /// | 无 MATCH 扫描下的孤儿行数 | 0 | 0 |
    /// | `MATCH '"alpha0"'` 的 rowid | **空** | **`[1]`** ← 只有这里看得见 |
    ///
    /// 外部内容表的 ghost 条目躺在**词项索引**里：不 MATCH 就取不出来，一 MATCH 就还一个
    /// 内容表里已经不存在的 docid。而 [`search_match`] 末尾那个 `JOIN short_term_sessions`
    /// 会把 ghost **静默丢掉**，所以「检索结果里没有它」同样证明不了索引干净 ——
    /// 它真正的代价是 bm25 把这些 ghost 一起排进候选、**白占 top-K 的名额**，
    /// 幸存的会话因此被挤出窗口（这正是 2026 年那次「每次沉淀泄漏一行、永不回收」的形态）。
    #[test]
    fn evicted_sessions_stop_matching_survivors_keep_matching() {
        let tmp_dir = crate::tests::test_serialization::unique_temp_path("st_evict_match");
        std::fs::create_dir_all(&tmp_dir).unwrap();
        let db_path = tmp_dir.join("short_term.db");
        let _ = std::fs::remove_file(&db_path);
        let mut memory = ShortTermMemory::new(&db_path).with_max_sessions(3);
        memory.init().unwrap();
        let now = Utc::now();
        for i in 0..6 {
            memory
                .store_session(
                    &format!("s{i}"),
                    &format!("alpha{i} 会话摘要"),
                    &one_msg(now),
                )
                .unwrap();
        }

        let retained: Vec<String> = memory
            .get_recent_sessions(10)
            .unwrap()
            .into_iter()
            .map(|s| s.session_id)
            .collect();
        assert_eq!(retained.len(), 3, "上限 3 就该只剩 3 场");

        let db = memory.db().unwrap();
        let indexed_hits = |term: &str| -> Vec<i64> {
            db.prepare(
                "SELECT rowid FROM short_term_sessions_fts WHERE short_term_sessions_fts MATCH ?1",
            )
            .unwrap()
            .query_map([format!("\"{term}\"")], |r| r.get(0))
            .unwrap()
            .filter_map(|r| r.ok())
            .collect()
        };

        // 哪几条被淘汰由 `updated_at` 决定，所以不断言具体编号，只断言
        // 「索引里的集合 == 内容表里的集合」——夹具里时间戳打平也不会偶发。
        for i in 0..6 {
            let id = format!("s{i}");
            let term = format!("alpha{i}");
            let in_index = indexed_hits(&term);
            if retained.contains(&id) {
                assert_eq!(
                    in_index.len(),
                    1,
                    "留存的 {id} 必须在索引里恰好一条：{in_index:?}"
                );
                assert_eq!(
                    memory.search(&term, 5).unwrap().len(),
                    1,
                    "留存的 {id} 必须还能按自己的摘要词搜到"
                );
            } else {
                assert!(
                    in_index.is_empty(),
                    "已淘汰的 {id} 在索引里还剩 {in_index:?} 条 ghost——它们不参与返回，\
                     但会占住 bm25 的 top-K 名额，把幸存会话挤出窗口"
                );
                assert!(
                    memory.search(&term, 5).unwrap().is_empty(),
                    "已淘汰的 {id} 仍被检索返回"
                );
            }
        }
        std::fs::remove_dir_all(&tmp_dir).unwrap_or(());
    }

    /// 淘汰**不许**改回全表 `'rebuild'`。
    ///
    /// 这条是静态守卫而不是行为用例，因为 rebuild 语义完全正确，唯一的问题是成本：
    /// 它是 O(留存上限) 的**每轮写入**代价。实测（debug 档，同一台机器；绝对值会随机型变，
    /// 要看的是**随行数涨 vs 不涨**这个形状）整表 rebuild 每次 **3.54 / 6.78 / 11.97 ms**
    /// 对应 **50 / 500 / 2000** 行，逐行 `'delete'` + 删内容行恒定 **~7.2 ms/行**、每轮只淘汰一两行。
    /// 留存上限是可配项（`memory.short_term_max_sessions`），调大它只会让 rebuild 口径「越写越慢」。
    /// 所以这里钉的是形状：`'rebuild'` 只允许躺在 `init()` 的分词换代回填里。
    ///
    /// ⚠️ 两个「守卫自己造盲区」的坑都绕开了：
    /// - **被检字符串不许在本文件里字面出现**，否则守卫会数到自己。首版就是这么写的，
    ///   于是「全文件只有一处 rebuild」当场判红（left=3：真的一处 + 守卫自己的两处）。
    ///   needle 一律 `format!` 拼出来。
    /// - **范围必须收窄到函数体**，不能用 `&src[i..]` 一路看到文件尾 —— 尾部的测试模块里
    ///   本来就写着同样的 SQL 字面量，那样「淘汰里有 delete」会恒真。
    #[test]
    fn eviction_never_rebuilds_the_whole_index() {
        let src = include_str!("./short_term.rs");
        let rebuild_cmd = format!("VALUES('{}')", "rebuild");
        let delete_cmd = format!("VALUES('{}'", "delete");

        let eviction = src
            .find("fn enforce_max_sessions(")
            .expect("淘汰函数必须还在");
        // 方法缩进 4 格，函数体内不会出现列 0 的 `}`；下一个列 0 的 `}` 就是 impl 收尾。
        let body = &src[eviction..eviction + src[eviction..].find("\n}").unwrap() + 2];
        assert!(
            body.contains(&delete_cmd),
            "淘汰必须逐行撤索引条目，否则内容行删了、索引还留着"
        );
        assert_eq!(
            body.matches(&rebuild_cmd).count(),
            0,
            "enforce_max_sessions 里出现了全表 rebuild：每次沉淀都会重建整份索引"
        );
        assert_eq!(
            src.matches(&rebuild_cmd).count(),
            2,
            "init() 应分别回填原文与滚动摘要两个索引；此外不得出现 rebuild"
        );
    }

    /// 迁移：磁盘上**已经存在**的就是旧 schema（无 `search_text` 列 + FTS 索引原始 summary）。
    ///
    /// 这条用例模拟真实用户机器：旧库里有数据，`init()` 必须把它升到新 schema 并**回填**
    /// 索引，而不是静默留下一份「中文搜不到、英文也搜不到」的空索引。
    #[test]
    fn init_migrates_a_legacy_database_and_backfills_the_index() {
        let tmp_dir = crate::tests::test_serialization::unique_temp_path("st_legacy");
        std::fs::create_dir_all(&tmp_dir).unwrap();
        let db_path = tmp_dir.join("short_term.db");
        let _ = std::fs::remove_file(&db_path);

        {
            let legacy = Connection::open(&db_path).unwrap();
            legacy
                .execute_batch(
                    "CREATE TABLE short_term_sessions (
                        session_id TEXT PRIMARY KEY,
                        summary TEXT NOT NULL,
                        state TEXT NOT NULL DEFAULT 'Ready',
                        message_count INTEGER DEFAULT 0,
                        tokens_used INTEGER DEFAULT 0,
                        created_at TEXT NOT NULL,
                        updated_at TEXT NOT NULL
                    );
                    CREATE VIRTUAL TABLE short_term_sessions_fts USING fts5(
                        session_id, summary, content='short_term_sessions', content_rowid='rowid'
                    );
                    INSERT INTO short_term_sessions (session_id, summary, created_at, updated_at)
                        VALUES ('old-1', '审批卡片在重连以后自己折叠了', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z'),
                               ('old-2', 'Discussion about Rust programming', '2026-01-02T00:00:00Z', '2026-01-02T00:00:00Z');
                    INSERT INTO short_term_sessions_fts (rowid, session_id, summary)
                        SELECT rowid, session_id, summary FROM short_term_sessions;",
                )
                .unwrap();
        }

        let mut memory = ShortTermMemory::new(&db_path);
        memory.init().unwrap();
        assert_eq!(memory.session_count().unwrap(), 2, "旧数据一条不许丢");

        let zh = memory.search("审批卡片", 5).unwrap();
        assert!(
            zh.iter().any(|h| h.session_id == "old-1"),
            "旧库中文行迁移后必须可检索，实得 {zh:?}"
        );
        let en = memory.search("Rust", 5).unwrap();
        assert!(
            en.iter().any(|h| h.session_id == "old-2"),
            "旧库英文行迁移后必须可检索，实得 {en:?}"
        );

        // 幂等：第二次 init 不得把索引搞坏，也不得把行数搞变
        drop(memory);
        let mut again = ShortTermMemory::new(&db_path);
        again.init().unwrap();
        assert_eq!(again.session_count().unwrap(), 2);
        assert!(again
            .search("审批卡片", 5)
            .unwrap()
            .iter()
            .any(|h| h.session_id == "old-1"));

        std::fs::remove_dir_all(&tmp_dir).unwrap_or(());
    }

    /// 真实机器上最老的那一种形状：`sessions` **只有 5 列**（没有 `state` / `tokens_used`）。
    ///
    /// 这条不是假想敌 —— DDL 是从作者本机 `marguerite_short_term.db`（2026-09-04 停写）里
    /// `SELECT sql FROM sqlite_master` 抄下来的。写死列名的迁移在这份库上直接
    /// `no such column: state`，而 `init()` 一报错，`gateway/chat.rs::memory_stack` 就
    /// `return None`：**整个短期记忆静默消失**，用户看到的只是「什么都搜不到」。
    #[test]
    fn init_migrates_the_oldest_five_column_sessions_table() {
        let tmp_dir = crate::tests::test_serialization::unique_temp_path("st_oldest");
        std::fs::create_dir_all(&tmp_dir).unwrap();
        let db_path = tmp_dir.join("short_term.db");
        let _ = std::fs::remove_file(&db_path);

        {
            let legacy = Connection::open(&db_path).unwrap();
            legacy
                .execute_batch(
                    "CREATE TABLE sessions (
                        session_id TEXT PRIMARY KEY,
                        summary TEXT NOT NULL,
                        message_count INTEGER DEFAULT 0,
                        created_at TEXT NOT NULL,
                        updated_at TEXT NOT NULL
                    );
                    INSERT INTO sessions (session_id, summary, message_count, created_at, updated_at)
                        VALUES ('s1', '审批卡片在重连以后自己折叠了', 3, '2026-08-25T12:40:51Z', '2026-08-25T12:40:51Z'),
                               ('s2', 'Discussion about Rust programming', 2, '2026-09-04T11:38:43Z', '2026-09-04T11:38:43Z');",
                )
                .unwrap();
        }

        let mut memory = ShortTermMemory::new(&db_path);
        memory
            .init()
            .expect("5 列旧库必须能迁移，不能让 init() 报错");
        assert_eq!(
            memory.session_count().unwrap(),
            2,
            "50 行真实数据一条不许丢（这里是 2 行夹具）"
        );
        assert!(memory
            .search("审批卡片", 5)
            .unwrap()
            .iter()
            .any(|h| h.session_id == "s1"));
        assert!(memory
            .search("Rust", 5)
            .unwrap()
            .iter()
            .any(|h| h.session_id == "s2"));

        // 旧表已经搬走并删除，`state` 落的是默认值
        let db = memory.db().unwrap();
        let old_still_there: bool = db
            .prepare("SELECT 1 FROM sqlite_master WHERE type='table' AND name='sessions'")
            .unwrap()
            .exists([])
            .unwrap();
        assert!(
            !old_still_there,
            "迁移完成后旧表不得残留（否则下次 init 会重复搬）"
        );
        let state: String = db
            .query_row(
                "SELECT state FROM short_term_sessions WHERE session_id='s1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(state, "Ready");

        std::fs::remove_dir_all(&tmp_dir).unwrap_or(());
    }

    /// bot 归属：A 的检索不得命中 B 的摘要（正反两向），旧 NULL 行继续共享。
    #[test]
    fn scoped_search_never_crosses_bots() {
        let (mut memory, tmp_dir) = setup_memory("st_bot_scope");
        let now = Utc::now();
        memory
            .store_session_scoped(
                "legacy-s",
                "alpha 旧共享摘要：无 bot 归属",
                &one_msg(now),
                None,
            )
            .unwrap();
        memory
            .store_session_scoped(
                "a-s",
                "alpha 是 bot-a 的私有摘要",
                &one_msg(now),
                Some("bot-a"),
            )
            .unwrap();
        memory
            .store_session_scoped(
                "b-s",
                "alpha 是 bot-b 的私有摘要",
                &one_msg(now),
                Some("bot-b"),
            )
            .unwrap();

        let a_hits = memory
            .search_scoped("alpha", 10, crate::bot::RecallScope::Bot("bot-a"))
            .unwrap();
        let b_hits = memory
            .search_scoped("alpha", 10, crate::bot::RecallScope::Bot("bot-b"))
            .unwrap();
        let legacy = memory.search("alpha", 10).unwrap();
        println!(
            "CROSS_HIT short_term A_HITS={:?} B_HITS={:?} LEGACY_HITS={:?}",
            a_hits
                .iter()
                .map(|h| h.session_id.as_str())
                .collect::<Vec<_>>(),
            b_hits
                .iter()
                .map(|h| h.session_id.as_str())
                .collect::<Vec<_>>(),
            legacy
                .iter()
                .map(|h| h.session_id.as_str())
                .collect::<Vec<_>>()
        );
        assert!(
            !a_hits.iter().any(|h| h.session_id == "b-s"),
            "bot A 命中了 bot B 的摘要：{a_hits:?}"
        );
        assert!(a_hits.iter().any(|h| h.session_id == "a-s"));
        assert!(a_hits.iter().any(|h| h.session_id == "legacy-s"));

        assert!(
            !b_hits.iter().any(|h| h.session_id == "a-s"),
            "bot B 命中了 bot A 的摘要：{b_hits:?}"
        );
        assert!(b_hits.iter().any(|h| h.session_id == "b-s"));

        // 旧会话（Legacy）检索结果 = 迁移前的行集合：只有 NULL 那条。
        assert_eq!(legacy.len(), 1, "Legacy 只能看到旧共享行: {legacy:?}");
        assert_eq!(legacy[0].session_id, "legacy-s");

        std::fs::remove_dir_all(&tmp_dir).unwrap_or(());
    }

    /// 重启后每个 bot 的摘要仍在，数量正确。
    #[test]
    fn scoped_rows_survive_reopen_with_correct_counts() {
        let (mut memory, tmp_dir) = setup_memory("st_bot_reopen");
        let now = Utc::now();
        memory
            .store_session_scoped("a-1", "bot-a 摘要一", &one_msg(now), Some("bot-a"))
            .unwrap();
        memory
            .store_session_scoped("a-2", "bot-a 摘要二", &one_msg(now), Some("bot-a"))
            .unwrap();
        memory
            .store_session_scoped("b-1", "bot-b 摘要一", &one_msg(now), Some("bot-b"))
            .unwrap();
        drop(memory);

        let mut reopened = ShortTermMemory::new(&tmp_dir.join("short_term.db"));
        reopened.init().unwrap();
        assert_eq!(reopened.session_count().unwrap(), 3, "总行数必须保持 3");
        let a = reopened
            .search_scoped("摘要", 10, crate::bot::RecallScope::Bot("bot-a"))
            .unwrap();
        assert_eq!(
            a.iter().filter(|h| h.session_id.starts_with("a-")).count(),
            2,
            "bot-a 的两条摘要必须在: {a:?}"
        );
        assert!(a.iter().all(|h| !h.session_id.starts_with("b-")));
        let b = reopened
            .search_scoped("摘要", 10, crate::bot::RecallScope::Bot("bot-b"))
            .unwrap();
        println!(
            "MEMORY_REOPEN short_term total={} a_own={} b_own={}",
            reopened.session_count().unwrap(),
            a.iter().filter(|h| h.session_id.starts_with("a-")).count(),
            b.iter().filter(|h| h.session_id.starts_with("b-")).count()
        );
        assert_eq!(
            b.iter().filter(|h| h.session_id.starts_with("b-")).count(),
            1
        );

        std::fs::remove_dir_all(&tmp_dir).unwrap_or(());
    }
}
