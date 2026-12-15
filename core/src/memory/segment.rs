//! 记忆域的**中文分词**与 FTS5 查询组装（工单 #27a · 设计册 ④.1）
//!
//! # 为什么必须自己分词
//!
//! FTS5 的 `unicode61` 把「连续的字母/数字字符」合成**一个** token（SQLite 官方文档
//! §4.3.1）。汉字属 Unicode Lo 类，于是「我的记忆库用的sqlite分词」在没有空格的
//! 情况下会被切成**一个巨型 token**——`MATCH '记忆'` 永远命中不了它。
//! 这不是性能问题，是**中文全文检索在结构上不可用**。
//!
//! 对策（设计册裁决路线 A）：写入侧用 jieba 把原文切成词、空格拼接后进
//! `memory_fts(seg_text)`，查询侧用**同一词典同一版本**切词后组装 MATCH。
//! 原句逐字保留在 `memory.text`，`memory_trig`（trigram）与 LIKE 扫描做兜底，
//! 所以「分词口径换代」从来不会让原文取证能力受损。
//!
//! # 与 `memory/lexical.rs` 的分工（不是重复建设）
//!
//! [`crate::memory::lexical`] 是**嵌入侧**的口径（特征哈希词元，刻意零外部词典依赖）。
//! 本模块是**索引侧**的口径（FTS5 词法路），依赖 jieba 的真实词边界。
//! 两者各有各的版本号：`lexical::TOKENIZER_VERSION` 钉向量，
//! [`segmenter_version`] 钉 `memory_fts`。混用会让「换分词」这类事故只在一侧显形。
//!
//! # 口径一致性怎么保证
//!
//! [`segmenter_version`] 进 `meta.segment_version`。库里记录的版本 ≠ 当前版本时，
//! **必须由 Rust 侧逐行重算 `seg_text`**（见 [`crate::memory::migrate::rebuild_indexes`]）——
//! FTS5 的 `'rebuild'` 只照抄列值，造不出分词结果。这条教训原样来自
//! `memory/short_term.rs:669-673` 的注释。

use std::sync::OnceLock;

use jieba_rs::{Jieba, KeywordExtract, TfIdf};

/// jieba 内嵌词典 + 本模块自定义词表的组合指纹。
///
/// 改动词典加载逻辑（例如接用户自定义词）**或改动词元组装规则**都必须同时改这里，
/// 否则旧索引会被静默当作同口径继续参与 BM25。`v1 → v2` 变的是 [`cut`] 的组装：
/// 自定义整词补细粒度子词 + 标点并入前一个词元，两者都会改变落进 `seg_text` 的词元集合。
const DICT_TAG: &str = "jieba-0.7-default-dict+marguerite-user-lexicon-v2";

/// 记忆域专用的人名/术语兜底词。
///
/// 只加「默认词典切错、且切错会直接伤检索」的词，不做通用词库扩充：
/// 每加一个词都会改变**已建索引**的口径，代价是整库重算 `seg_text`。
const USER_WORDS: &[&str] = &[
    "记忆库",
    "记忆升级",
    "分词器",
    "向量检索",
    "全文检索",
    "重排",
    "召回率",
    "失效标记",
    "双时态",
    "遗忘曲线",
];

/// 进程级 jieba 实例（词典加载一次约 4ms，实测）。
fn jieba() -> &'static Jieba {
    static J: OnceLock<Jieba> = OnceLock::new();
    J.get_or_init(|| {
        let mut j = Jieba::new();
        for w in USER_WORDS {
            // add_word 返回词频；重复添加幂等，不需要先查 has_word。
            // 词性给普通名词 `n` 而**不是**专名 `nz`：本仓术语进专名桶会让
            // 「我在做记忆库」这类句子被 [`crate::memory::importance`] 当成
            // 含人名/项目名，白白给闲聊加 0.15 分，把门控抬平。
            j.add_word(w, Some(20), Some("n"));
        }
        j
    })
}

/// 进程级 TF-IDF 抽取器（`idf` 语料表内嵌，构造需解压约 2ms，之后每次抽取 ~0.2ms）。
fn tfidf() -> &'static TfIdf {
    static T: OnceLock<TfIdf> = OnceLock::new();
    T.get_or_init(TfIdf::default)
}

/// 当前分词口径（写进 `meta.segment_version`，也是索引重建的触发条件）。
///
/// 若运行环境提供了用户词表（`MARGUERITE_MEMORY_USER_DICT` 指向一个 jieba 格式
/// `word freq tag` 文件），指纹里会带上它的**文件大小与 mtime**——否则「加了几个词」
/// 这种变化在库里完全看不出来，旧索引就会冒充新口径。
pub fn segmenter_version() -> &'static str {
    static V: OnceLock<String> = OnceLock::new();
    V.get_or_init(|| match user_dict_stamp() {
        Some(extra) => format!("{DICT_TAG}+user[{extra}]"),
        None => DICT_TAG.to_string(),
    })
    .as_str()
}

fn user_dict_stamp() -> Option<String> {
    let path = std::env::var_os("MARGUERITE_MEMORY_USER_DICT").map(std::path::PathBuf::from)?;
    let meta = std::fs::metadata(&path).ok()?;
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    Some(format!("{}:{mtime}", meta.len()))
}

/// 把原文切成词（保持 jieba 的词序，不去重：BM25 需要词频）。
///
/// `hmm = true`：新词发现依赖 HMM 模型，关掉它「记忆库」这类未登录词会被硬拆。
///
/// 两条本仓自己的口径，都直接影响「中文能不能查到」：
///
/// 1. **自定义词补细粒度子词**。`USER_WORDS` 把「记忆库」钉成一个词，是为了不再出现
///    默认词典那种「记忆/库用」的错切（实测 `Jieba::new().cut("我的记忆库用的是本地分词")`
///    = 我/的/记忆/**库用**/的/是/本地/分词）。但钉死整词会把「记忆」这种通用查询一起钉死——
///    所以整词和它的自然子词**同时**进索引：查「记忆库」走整词、查「记忆」走子词，两条都命中。
///    索引侧多几个词元不伤精度（MATCH 是 AND/OR 语义），只让 BM25 字段略长。
/// 2. **标点并入前一个词元**，而不是丢掉。索引侧无害（`unicode61` 建索引时本来就会把
///    这些符号再切开），但它让 `放("引号")` 这类字面量在查询串里以带引号的词元出现，
///    于是 [`build_match`] 的 `"` 翻倍转义**真的被走到**——否则转义分支永远不执行，
///    「FTS5 注入的唯一防线是引号」这句话就只是一句注释。
pub fn cut(text: &str) -> Vec<String> {
    let fine = fine_grained();
    let mut out = Vec::new();
    for token in jieba().cut(text, true) {
        let token = token.trim();
        if token.is_empty() {
            continue;
        }
        if token.chars().any(|c| c.is_alphanumeric()) {
            out.push(token.to_lowercase());
            out.extend(fine.get(token).into_iter().flatten().cloned());
        } else if let Some(prev) = out.last_mut() {
            prev.push_str(token);
        }
    }
    out
}

/// `自定义整词 → 默认词典下的自然子词` 的映射（进程内算一次）。
///
/// 用**没注入本仓术语**的那份词典求子词：拿同一份加了词的词典去切「记忆库」
/// 只会得到它自己，子词永远出不来。
fn fine_grained() -> &'static std::collections::HashMap<&'static str, Vec<String>> {
    static M: OnceLock<std::collections::HashMap<&'static str, Vec<String>>> = OnceLock::new();
    M.get_or_init(|| {
        let base = Jieba::new();
        USER_WORDS
            .iter()
            .map(|w| {
                let subs = base
                    .cut(w, true)
                    .into_iter()
                    .map(str::trim)
                    .filter(|t| !t.is_empty() && t.chars().any(|c| c.is_alphanumeric()))
                    .map(|t| t.to_lowercase())
                    .filter(|t| t != *w)
                    .collect();
                (*w, subs)
            })
            .filter(|(_, subs): &(&str, Vec<String>)| !subs.is_empty())
            .collect()
    })
}

/// 索引列文本：词之间用空格连接，交给 `unicode61` 按空白切 token。
pub fn segment(text: &str) -> String {
    cut(text).join(" ")
}

/// 关键证据：**中文不再整句成单 token**（设计册 27-A 验收项）。
///
/// 拿一条「无空格纯中文」的句子验证切分结果 > 1 个词元。真出现单 token
/// 说明词典没加载成功（`default-dict` feature 被摘掉），此时 FTS 中文路等于不存在，
/// 必须让上层可见而不是继续假装能搜。
pub fn sanity_check() -> bool {
    cut("我的记忆库用的是本地分词").len() > 1
}

/// 抽取 top-k 关键词（写进 `memory.keywords`，同时进 FTS 加权与 UI 展示）。
pub fn keywords(text: &str, top_k: usize) -> Vec<String> {
    if top_k == 0 || text.trim().is_empty() {
        return Vec::new();
    }
    tfidf()
        .extract_keywords(jieba(), text, top_k, Vec::new())
        .into_iter()
        .map(|k| k.keyword.to_lowercase())
        .filter(|k| k.chars().count() > 1 || k.chars().all(|c| c.is_ascii_digit()))
        .collect()
}

/// 查询侧虚词表。
///
/// **只作用于查询组装，不作用于索引**：把「的/了/是」从索引里删掉要重算整库 `seg_text`
/// （口径换代），而从查询里删掉它们零代价，效果却正是设计册 ④.1 要的精度——
/// 一个「的」就能让任意长查询命中任意一条记忆，OR 兜底路会被它整个带偏。
const QUERY_STOPWORDS: &[&str] = &[
    "的", "了", "着", "是", "在", "和", "也", "都", "就", "而", "及", "与", "或", "把", "被", "让",
    "给", "从", "到", "对", "为", "于", "之", "其", "这", "那", "们", "个", "么", "吗", "呢", "吧",
    "啊", "呀", "啦", "哦", "嗯", "我", "你", "他", "她", "它", "很", "太", "再", "还", "只", "才",
    "不", "没", "有", "要", "会", "能", "可以", "已经", "一个", "什么", "怎么", "这样", "那样",
    "然后", "因为", "所以", "但是", "如果", "一下", "一点", "感觉", "应该",
];

/// 参与 MATCH 的词元：去虚词、去单字（单个汉字几乎总是词根碎片或虚词）。
///
/// 全被滤掉时**回退到原始词元**——「猫」这种一字查询也是合法查询，
/// 不能因为表里没收这个字就直接判定「无词可查」。
pub fn searchable_terms(query: &str) -> Vec<String> {
    let all = cut(query);
    let kept: Vec<String> = all
        .into_iter()
        .filter(|t| !QUERY_STOPWORDS.contains(&t.as_str()))
        .filter(|t| t.chars().count() > 1 || t.chars().all(|c| c.is_ascii_alphanumeric()))
        .collect();
    if kept.is_empty() {
        cut(query)
    } else {
        kept
    }
}

/// 组装 FTS5 MATCH 表达式。
///
/// - 词元取自 [`searchable_terms`]（虚词与单字不进查询，见那里的注释）；
/// - 每个词元都用双引号包起、内部 `"` 翻倍转义：这样 `-`、`*`、`(`、`^`、`NEAR`
///   这些 FTS5 语法字符**只能当字面量**，用户输入不会变成查询语法（FTS5 注入的
///   唯一防线就是引号，`fts5` 会把未加引号的 `"` 直接判语法错误）。
/// - [`MatchMode::And`] 保精度（所有词都要出现），[`MatchMode::Or`] 保召回。
///   调用策略由检索层决定：先 AND，0 命中再 OR（设计册 ④.1「AND/OR 按召回策略」）。
pub fn build_match(query: &str, mode: MatchMode) -> Option<String> {
    let terms = searchable_terms(query);
    if terms.is_empty() {
        return None;
    }
    let joiner = match mode {
        MatchMode::And => " AND ",
        MatchMode::Or => " OR ",
    };
    Some(
        terms
            .iter()
            .map(|t| format!("\"{}\"", t.replace('"', "\"\"")))
            .collect::<Vec<_>>()
            .join(joiner),
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchMode {
    And,
    Or,
}

/// 词元数（用于「查询太短、trigram 也救不了」的判定）。
pub fn term_count(query: &str) -> usize {
    cut(query).len()
}

/// 常见姓氏表（百家姓为主）。只用来给**未登录词**判人名，不做分词依据。
const SURNAME_INITIALS: &str = "赵钱孙李周吴郑王冯陈褚卫蒋沈韩杨朱秦尤许何吕施张孔曹严华金魏陶姜\
戚谢邹喻柏水窦章云苏潘葛奚范彭郎鲁韦昌马苗凤花方俞任袁柳鲍史唐费廉岑薛雷贺倪汤滕殷罗毕郝邬安常\
乐于时傅皮齐康伍余元卜顾孟平黄和穆萧尹姚邵湛汪祁毛禹狄米贝明臧计伏成戴谈宋茅庞熊纪舒屈项祝董梁\
杜阮蓝闵季贾路娄危江童颜郭梅盛林刁钟徐邱骆高夏蔡田樊胡凌霍虞万支柯管卢莫房裘缪干解应宗丁宣郁单\
杭洪包诸左石崔吉钮龚程嵇邢裴陆荣翁荀羊惠甄封芮储靳邴松井富乌焦巴弓牧隗山谷车侯宓蓬全郗班仰秋仲\
伊宫宁仇栾暴甘钜厉";

/// 句子里是否出现**专名**（人名 `nr` / 地名 `ns` / 机构 `nt` / 其他专名 `nz`）。
///
/// 为什么用词性标注而不是「两字中文就算人名」：后者会把「我们/现在/这个」算成专名，
/// 让每条闲聊都拿到重要度加分，门控形同虚设。本仓术语刻意登记为普通名词 `n`
/// （见 [`jieba`]），不会误触发。
///
/// 但**只靠 tag 会漏**——实测 jieba-rs 0.7 默认词典把「张三」标成 `x`（未登录），
/// 于是补两条同样保守、同样可单测的判据：
/// - `x` 词元 + 首字 ∈ [`SURNAME_INITIALS`] + 纯汉字 2–3 字 → 人名（词典判据，不是长度猜测）；
/// - 首字母大写的混排拉丁词（≥3 字母）→ 项目名/品牌名（`Marguerite`、`SQLite` 这一类）。
///
/// 第三条兜底见 [`cued_person_name`]：jieba 会把「应该是张三负责」切成 `张:q` + `三:m`
/// （张被当成量词、三被当成数词），此时**没有任何单字 token 带 `x` 标签**，
/// 只靠上面两条判据会漏掉一个明确的人名，重要度就少一档 +0.15（⑥.1 的五条并列信号）。
pub fn tagged_entity_present(text: &str) -> bool {
    if text.trim().is_empty() {
        return false;
    }
    let tokens: Vec<(String, String)> = jieba()
        .tag(text, true)
        .into_iter()
        .map(|t| (t.word.to_string(), t.tag.to_string()))
        .collect();
    tokens.iter().any(|(w, tg)| is_entity_token(w, tg)) || cued_person_name(&tokens)
}

/// 系词/使役线索：只有紧跟在这些词元**后面**的单字姓才算人名。
///
/// 为什么必须有线索：没有线索时，「下周五」「三个」「和平」这类数量/并列结构
/// 的首字（周、三、平）都在 [`SURNAME_INITIALS`] 里，会把每条闲聊抬到 +0.15，
/// 正是本模块头部明令避免的「长度猜测」病。
const NAME_CUES: &[&str] = &[
    "是", "为", "由", "系", "叫", "请", "让", "找", "委托", "指派",
];

/// 线索词 + 「单字姓」+ 后续 1–2 个汉字 → 判定为人名（2–3 字姓名）。
fn cued_person_name(tokens: &[(String, String)]) -> bool {
    for i in 1..tokens.len() {
        if !NAME_CUES.contains(&tokens[i - 1].0.trim()) {
            continue;
        }
        let head: Vec<char> = tokens[i].0.trim().chars().collect();
        // 姓必须是**单独一个词元**的汉字，且是姓氏（词典判据）。
        if head.len() != 1 || !SURNAME_INITIALS.contains(head[0]) {
            continue;
        }
        // 名字部分取紧随其后的汉字词元，累计到 2–3 字即成立；超界或不以汉字开头即止。
        let mut name_len = 1usize;
        for t in tokens.iter().skip(i + 1).take(2) {
            let w: Vec<char> = t.0.trim().chars().collect();
            if w.is_empty() || !w.iter().all(|c| !c.is_ascii()) {
                break;
            }
            name_len += w.len();
            if name_len > 3 {
                break;
            }
            if name_len >= 2 {
                return true;
            }
        }
    }
    false
}

fn is_entity_token(word: &str, tag: &str) -> bool {
    let w = word.trim();
    if w.is_empty() {
        return false;
    }
    if matches!(tag, "nr" | "ns" | "nt" | "nz") {
        return true;
    }
    let chars: Vec<char> = w.chars().collect();
    if tag == "x" && (2..=3).contains(&chars.len()) && chars.iter().all(|c| !c.is_ascii()) {
        return SURNAME_INITIALS.contains(chars[0]);
    }
    // 拉丁专名：首字母大写、其余不全大写（`HTTP`/`OK` 这种缩写不算名字）。
    if tag == "eng" && chars.len() >= 3 && chars.iter().all(|c| c.is_ascii_alphabetic()) {
        let upper = chars.iter().filter(|c| c.is_uppercase()).count();
        return chars[0].is_uppercase() && upper < chars.len();
    }
    false
}

/// 字符数（不是字节数）：trigram 的「<3 字符不命中」判定必须按字符算，
/// 中文一字在 UTF-8 里占 3 字节，按字节会把「猫」误判成可用 trigram。
pub fn char_count(s: &str) -> usize {
    s.chars().filter(|c| !c.is_whitespace()).count()
}

/// trigram 兜底能不能用（实测：2 字查询在 trigram 表上恒不命中）。
pub fn trigram_can_serve(query: &str) -> bool {
    char_count(query) >= 3
}

/// 把查询变成 `LIKE` 可用的模式串（L-like 兜底路）。
///
/// `%` 与 `_` 必须转义：它们是 LIKE 的通配符，用户打的百分号不该变成通配。
/// 转义符由调用方在 SQL 里配（`ESCAPE '\'`）。
pub fn like_pattern(query: &str) -> String {
    let trimmed = query.trim();
    let mut out = String::with_capacity(trimmed.len() + 2);
    out.push('%');
    for ch in trimmed.chars() {
        match ch {
            '%' | '_' | '\\' => {
                out.push('\\');
                out.push(ch);
            }
            c => out.push(c),
        }
    }
    out.push('%');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chinese_is_not_one_giant_token() {
        // 设计册 27-A 的硬断言：unicode61 的「整句成单 token」缺陷必须被分词修掉。
        assert!(sanity_check());
        let parts = cut("我的记忆库用的是本地分词");
        assert!(parts.len() > 3, "实际切分 = {parts:?}");
        assert!(
            parts.iter().any(|p| p == "记忆"),
            "「记忆」应作为独立词元出现：{parts:?}"
        );
    }

    #[test]
    fn fts_roundtrip_matches_a_reworded_chinese_query() {
        // 写入侧与查询侧同口径 → 改述词也能命中（这是词法路的最小闭环证明）。
        let db = rusqlite::Connection::open_in_memory().unwrap();
        db.execute_batch(
            "CREATE VIRTUAL TABLE memory_fts USING fts5(memory_id UNINDEXED, kind UNINDEXED, seg_text, tokenize='unicode61');",
        )
        .unwrap();
        let text = "项目数据库改用 SQLite FTS5 做中文全文检索";
        db.execute(
            "INSERT INTO memory_fts(memory_id, kind, seg_text) VALUES (1,'fact',?1)",
            rusqlite::params![segment(text)],
        )
        .unwrap();
        let m = build_match("中文全文检索", MatchMode::And).expect("非空查询");
        let hit = db.query_row(
            "SELECT memory_id FROM memory_fts WHERE memory_fts MATCH ?1",
            [m.clone()],
            |r| r.get::<_, i64>(0),
        );
        assert_eq!(hit.unwrap(), 1, "MATCH = {m}");
    }

    #[test]
    fn match_expression_neutralizes_fts5_operators() {
        // 未加引号时 `-` 是「非」、`*` 是前缀、裸 `"` 直接语法错误。
        let hostile = "记忆库 -sqlite * 放(\"引号\") NEAR(两)";
        let m = build_match(hostile, MatchMode::Or).expect("有词元");
        assert!(m.starts_with('"') && m.contains("\"\""), "转义缺失：{m}");
        let db = rusqlite::Connection::open_in_memory().unwrap();
        db.execute_batch(
            "CREATE VIRTUAL TABLE t USING fts5(memory_id UNINDEXED, seg_text, tokenize='unicode61');",
        )
        .unwrap();
        db.execute(
            "INSERT INTO t(memory_id, seg_text) VALUES (1, ?1)",
            rusqlite::params![segment(hostile)],
        )
        .unwrap();
        // 关键：这条查询必须**能执行**（不报 syntax error）且命中自己。
        let hit = db.query_row("SELECT memory_id FROM t WHERE t MATCH ?1", [m], |r| {
            r.get::<_, i64>(0)
        });
        assert_eq!(hit.unwrap(), 1);
    }

    #[test]
    fn empty_and_punctuation_only_queries_yield_no_match() {
        assert!(build_match("   ", MatchMode::Or).is_none());
        assert!(build_match("！！！？？", MatchMode::And).is_none());
    }

    #[test]
    fn keywords_are_content_bearing() {
        let kw = keywords(
            "SQLite FTS5 中文分词对记忆检索很关键，记忆检索需要关键词与向量双路召回",
            5,
        );
        assert!(!kw.is_empty());
        assert!(
            kw.iter().any(|k| k.contains("记忆") || k.contains("检索")),
            "关键词应落在主题词上：{kw:?}"
        );
        assert!(keywords("", 5).is_empty());
        assert!(keywords("记忆", 0).is_empty());
    }

    #[test]
    fn trigram_gate_and_like_pattern_follow_measured_behavior() {
        // 实测：2 字查询在 trigram 虚表上恒不命中，必须放行到 LIKE 兜底。
        assert!(!trigram_can_serve("猫"));
        assert!(!trigram_can_serve("搁浅"));
        assert!(trigram_can_serve("搁浅很"));
        assert_eq!(like_pattern("50%"), "%50\\%%");
        assert_eq!(like_pattern("a_b"), "%a\\_b%");
        // 百分号不能变成通配：转义后的模式只匹配字面量。
        let db = rusqlite::Connection::open_in_memory().unwrap();
        db.execute("CREATE TABLE t(text TEXT)", []).unwrap();
        db.execute("INSERT INTO t VALUES ('100 元'),('50% 折扣')", [])
            .unwrap();
        let hits: Vec<String> = db
            .prepare("SELECT text FROM t WHERE text LIKE ?1 ESCAPE '\\'")
            .unwrap()
            .query_map([like_pattern("50%")], |r| r.get(0))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(hits, vec!["50% 折扣".to_string()]);
    }

    #[test]
    fn segmenter_version_is_stable_and_carries_the_dict_tag() {
        let v = segmenter_version();
        assert_eq!(v, segmenter_version(), "同一进程内口径必须稳定");
        assert!(v.contains("jieba-0.7"), "版本指纹 = {v}");
    }
}
