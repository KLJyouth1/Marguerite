//! 前缀稳定化契约（设计册 §⑤.2，P8 的可执行版）。
//!
//! # 要修的结构根因
//!
//! 装配层自述静态四段只有 **122 token**（`gateway/chat.rs` 静态段口径），而所有 provider
//! 的最小可缓存长度都在 512/1024/2048/4096 档 —— 于是「命中率恒为 0」不是玄学，
//! 是**拿一段必然低于门槛的文本去判资格**。两条纪律合起来才修得掉：
//!
//! 1. **累计口径**：Anthropic 的前缀是 `tools → system → messages` 链式拼接，
//!    门槛按**断点前累计 token** 计（调研C [C-1]）。所以资格判定必须把
//!    **工具声明**与静态段一起算进冻结长度，而不是只数那四段文案。
//! 2. **门槛查表**：门槛值来自 [`crate::cache::capability`]，按声明/协议族取行，
//!    代码里不出现 `model_id.starts_with(...)` —— CacheLint 120 个缺陷里 37 个就是这么坏的。
//!
//! # 本模块负责什么
//!
//! - [`plan`]：把「哪些字节属于冻结前缀」算成一份可对账的 [`FrozenPrefixPlan`]
//!   （段清单 + 字节数 + token + 门槛比值 + 卫生检查结果 + 建议动作）；
//! - [`observe`]：同一份计划，并把累计冻结前缀长度登记进进程级对账台账
//!   （§⑤.3 的 miss 归因要靠这个数才知道「重付了多少」而不是「新增了多少」）；
//! - [`canonical_json`]：序列化规范化（对象键排序），封堵「非确定性序列化」这一类缺陷；
//! - [`scan_unbounded`]：无界取值扫描（时间戳 / UUID / 长十六进制 / trace id），
//!   这些东西进前缀 = 每轮必然重付，必须点名而不是静默降命中；
//! - [`tail_only_violations`]：动态内容（记忆召回 / 本轮观察）只准进尾部段的判定。
//!
//! # 边界（诚实）
//!
//! 本模块**不改写任何提示文本**，只做计算与登记。把工具声明并入冻结段是**计数口径**的修正
//! （工具定义本来就在请求里、本来就该计入累计门槛），不是把工具 JSON 拼进 system 文案。
//! 默认读数不影响任何既有行为：`observe` 只写台账观测量，不参与请求决策。

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::cache::capability::{self, CapabilitySource, MarkerShape};
use crate::model::llm::token_estimate;

/// 段的归属。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SegmentKind {
    /// 静态声明段（角色 / 约束 / 输出契约 / 验收条件 / 规则）。
    Static,
    /// 工具声明（OpenAI `tools` / Anthropic tools 块）：计入累计冻结长度。
    ToolDeclaration,
    /// 动态段（记忆召回 / 本轮观察 / 交接提示 / 用户输入）：**只能进尾部**。
    Dynamic,
}

impl SegmentKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Static => "static",
            Self::ToolDeclaration => "tool_declaration",
            Self::Dynamic => "dynamic",
        }
    }

    /// 是否属于冻结前缀（动态段永远不算）。
    #[must_use]
    pub const fn is_frozen(self) -> bool {
        matches!(self, Self::Static | Self::ToolDeclaration)
    }
}

/// 一段的读数（段清单 + 字节数 = §⑤.1c 要求的「组装构成可观测」）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrefixSegment {
    pub name: String,
    pub kind: SegmentKind,
    pub bytes: usize,
    pub chars: usize,
    pub tokens: u64,
    /// 该段里扫出的无界取值个数（>0 就说明这段进前缀会让命中归零）。
    pub volatile_hits: usize,
}

/// 冻结前缀计划。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FrozenPrefixPlan {
    /// 按发送顺序排列的段清单。
    pub segments: Vec<PrefixSegment>,
    /// 静态段 token 合计。
    pub static_tokens: u64,
    /// 工具声明 token 合计（计入**累计**门槛，调研C [C-1]）。
    pub tool_tokens: u64,
    /// 累计冻结长度 = 静态段 + 工具声明。
    pub frozen_tokens: u64,
    /// 尾部动态段 token 合计。
    pub tail_tokens: u64,
    /// 尾部动态段字节数。
    pub tail_bytes: usize,
    pub threshold_tokens: u64,
    /// `frozen / threshold`（`context.inspect` 显示的那个比值）。
    pub ratio: f64,
    pub attained: bool,
    pub shortfall_tokens: u64,
    pub marker_shape: MarkerShape,
    /// 门槛来源：`operator` / `declared` / `conservative_default`。
    pub threshold_source: &'static str,
    /// 能力表版本日期（运营行可以带自己的日期）。
    pub table_dated: String,
    /// 冻结前缀指纹（FNV，与 `cache::hash_text` 同口径，供逐字节稳定性断言）。
    pub fingerprint: String,
    /// 动态段被排在冻结段之前等违规。
    pub violations: Vec<String>,
    /// 建议动作。
    pub action: PrefixAction,
}

/// 门槛未达标时该怎么办（§⑤.2「一次性调用关缓存」也落在这里）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PrefixAction {
    /// 冻结段已达标：正常打标记 / 期待命中。
    CacheEligible,
    /// 未达标：把可静态化的段并入冻结集（首选是工具声明，已在累计口径里算过还差就是文案短）。
    ExtendFrozenSet,
    /// 该模型声明为不缓存：不要打显式断点（GPT-5.6+ 会白付 1.25× 写费）。
    DropBreakpoints,
}

impl PrefixAction {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::CacheEligible => "cache_eligible",
            Self::ExtendFrozenSet => "extend_frozen_set",
            Self::DropBreakpoints => "drop_breakpoints",
        }
    }
}

/// 计划输入。
#[derive(Debug, Clone, Copy)]
pub struct PrefixInput<'a> {
    /// 静态前缀正文（leading run 拼接结果，口径见 `context::optimize::stable_prefix_text`）。
    pub static_text: &'a str,
    /// 工具声明的序列化文本（已按 [`canonical_tool_order`] 规范化）；无工具传 `None`。
    pub tool_declaration_text: Option<&'a str>,
    /// 尾部动态段文本（记忆召回 / 本轮观察等）；没有传 `None`。
    pub dynamic_tail_text: Option<&'a str>,
    pub model_id: &'a str,
    /// 协议族事实（Anthropic Messages 与否），来自 `model::provider_protocol`。
    pub anthropic: bool,
    /// token 估算系数（`model::llm::model_family` 的产物），与请求路径同一口径。
    pub token_family: f64,
    /// 档案声明的缓存语义换算出的标记形状（`None` = 未声明，不猜）。
    pub declared_marker: Option<MarkerShape>,
}

/// 把档案声明的缓存语义换算成标记形状（唯一换算点）。
///
/// `Unknown` 必须返回 `None` 而不是猜一个 —— `model/capability_contract.rs` 的纪律是
/// 「只消费档案显式声明，不按模型名推断协议能力」，CacheLint 的 37/120 缺陷就是反例。
#[must_use]
pub fn marker_from_semantics(
    semantics: crate::model::capability_contract::CacheSemantics,
) -> Option<MarkerShape> {
    use crate::model::capability_contract::CacheSemantics as S;
    match semantics {
        S::Automatic => Some(MarkerShape::AutomaticPrefix),
        S::ExplicitBreakpoints => Some(MarkerShape::ExplicitBreakpoints),
        S::Disabled => Some(MarkerShape::None),
        S::Unknown => None,
    }
}

#[must_use]
pub fn tokens_of(text: &str, family: f64) -> u64 {
    if text.is_empty() {
        0
    } else {
        // `token_estimate` 用 `usize` 记账，本模块的读数口径是 `u64`（与台账列同宽）。
        u64::try_from(token_estimate(text, family)).unwrap_or(u64::MAX)
    }
}

/// 本轮消息里**真正属于冻结前缀**的那段 token 数（只取开头连续 System 段）。
///
/// 口径与 [`crate::context::optimize::stable_prefix_text`] 完全一致：首个非 System
/// 之后的 System 段是逐轮变化的记忆召回，不进冻结段。装配层用它 + 工具声明 token
/// 得到累计长度，再交给能力表判达标（§⑤.2）。
#[must_use]
pub fn leading_frozen_tokens(messages: &[crate::types::Message]) -> u64 {
    let text = crate::context::optimize::stable_prefix_text(messages);
    tokens_of(&text, 1.0)
}

/// 工具声明的规范化文本（键排序 + 名称定序），用于累计长度与指纹。
#[must_use]
pub fn canonical_tool_text(tools: &[crate::model::llm::ToolDef]) -> String {
    let items: Vec<Value> = tools
        .iter()
        .map(|t| {
            serde_json::json!({
                "name": t.name,
                "description": t.description,
                "input_schema": canonical_json(&t.parameters),
            })
        })
        .collect();
    canonical_tool_order(&items)
        .iter()
        .map(|v| serde_json::to_string(v).unwrap_or_default())
        .collect::<Vec<_>>()
        .join(",")
}

/// 计算冻结前缀计划（纯函数，不登记）。
#[must_use]
pub fn plan(input: &PrefixInput<'_>) -> FrozenPrefixPlan {
    let row = capability::capability_for(input.model_id, input.anthropic, input.declared_marker);
    let family = input.token_family;

    let static_hits = scan_unbounded(input.static_text).len();
    let mut segments = Vec::new();
    if !input.static_text.trim().is_empty() {
        segments.push(PrefixSegment {
            name: "static_system".to_string(),
            kind: SegmentKind::Static,
            bytes: input.static_text.len(),
            chars: input.static_text.chars().count(),
            tokens: tokens_of(input.static_text, family),
            volatile_hits: static_hits,
        });
    }
    let tool_text = input.tool_declaration_text.unwrap_or("");
    let tool_tokens = tokens_of(tool_text, family);
    if !tool_text.trim().is_empty() {
        segments.push(PrefixSegment {
            name: "tool_declaration".to_string(),
            kind: SegmentKind::ToolDeclaration,
            bytes: tool_text.len(),
            chars: tool_text.chars().count(),
            tokens: tool_tokens,
            volatile_hits: scan_unbounded(tool_text).len(),
        });
    }
    let tail_text = input.dynamic_tail_text.unwrap_or("");
    let tail_tokens = tokens_of(tail_text, family);
    if !tail_text.trim().is_empty() {
        segments.push(PrefixSegment {
            name: "dynamic_tail".to_string(),
            kind: SegmentKind::Dynamic,
            bytes: tail_text.len(),
            chars: tail_text.chars().count(),
            tokens: tail_tokens,
            volatile_hits: scan_unbounded(tail_text).len(),
        });
    }

    let static_tokens: u64 = segments
        .iter()
        .filter(|s| s.kind == SegmentKind::Static)
        .map(|s| s.tokens)
        .fold(0u64, u64::saturating_add);
    let frozen_tokens = static_tokens.saturating_add(tool_tokens);

    let verdict = capability::gate(frozen_tokens, &row);
    let mut violations = Vec::new();
    if segments
        .iter()
        .any(|s| s.kind == SegmentKind::Static && s.volatile_hits > 0)
    {
        violations.push(
            "静态段里扫到无界取值（时间戳/UUID/trace id）：每轮都会重算前缀，命中归零".to_string(),
        );
    }
    if segments
        .iter()
        .any(|s| s.kind == SegmentKind::ToolDeclaration && s.volatile_hits > 0)
    {
        violations.push("工具声明里扫到无界取值：schema 必须与请求无关地稳定".to_string());
    }
    let action = if row.marker_shape == MarkerShape::None {
        PrefixAction::DropBreakpoints
    } else if verdict.attained {
        PrefixAction::CacheEligible
    } else {
        PrefixAction::ExtendFrozenSet
    };

    // 指纹覆盖冻结段（不含动态尾部）：与 `cache::hash_text` 同口径。
    let frozen_text = frozen_text_of(input.static_text, tool_text);
    let fingerprint = crate::cache::hash_text(&frozen_text).to_string();

    FrozenPrefixPlan {
        segments,
        static_tokens,
        tool_tokens,
        frozen_tokens,
        tail_tokens,
        tail_bytes: tail_text.len(),
        threshold_tokens: verdict.threshold_tokens,
        ratio: verdict.ratio,
        attained: verdict.attained,
        shortfall_tokens: verdict.shortfall_tokens,
        marker_shape: row.marker_shape,
        threshold_source: source_label(row.source),
        table_dated: row.dated.clone(),
        fingerprint,
        violations,
        action,
    }
}

fn source_label(source: CapabilitySource) -> &'static str {
    match source {
        CapabilitySource::Operator => "operator",
        CapabilitySource::Declared => "declared",
        CapabilitySource::ConservativeDefault => "conservative_default",
    }
}

/// 冻结前缀正文（静态段 + 工具声明，按发送顺序）。
#[must_use]
pub fn frozen_text_of(static_text: &str, tool_declaration_text: &str) -> String {
    let mut out = String::with_capacity(static_text.len() + tool_declaration_text.len() + 1);
    if !static_text.is_empty() {
        out.push_str(static_text);
    }
    if !tool_declaration_text.is_empty() {
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(tool_declaration_text);
    }
    out
}

/// 计算 + 登记：把累计冻结长度写进对账台账（§⑤.3 归因与 §⑤.2 比值共用这一个数）。
#[must_use]
pub fn observe(input: &PrefixInput<'_>) -> FrozenPrefixPlan {
    let plan = plan(input);
    crate::cache::prefix_cache_tracker().note_frozen_prefix(plan.frozen_tokens);
    plan
}

/// 对象键排序的规范化 JSON（递归）。
///
/// 存在的理由：CacheLint 的「非确定性序列化」缺陷类（同一份配置在不同实例键序不同 →
/// 前缀逐字节不同 → 永不命中）。Rust 侧 `serde_json::Value` 默认已是 BTreeMap 序，
/// 但**从外部反序列化再序列化**的文本不保证，故规范化必须显式做一遍。
#[must_use]
pub fn canonical_json(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut entries: Vec<(&String, &Value)> = map.iter().collect();
            entries.sort_by(|a, b| a.0.cmp(b.0));
            let mut out = serde_json::Map::new();
            for (key, val) in entries {
                out.insert(key.clone(), canonical_json(val));
            }
            Value::Object(out)
        }
        Value::Array(items) => Value::Array(items.iter().map(canonical_json).collect()),
        other => other.clone(),
    }
}

/// 工具声明的规范化文本：顺序固定 + 键排序。
///
/// 「顺序固定」取**声明顺序**（调用方的工具面顺序由 `agent::capability_face` 固定），
/// 这里只做两件事：把每个工具对象内部键排序、按 `name` 做稳定次序，
/// 使同一工具集在不同实例/不同 HashMap 遍历序下逐字节一致。
#[must_use]
pub fn canonical_tool_order(tools: &[Value]) -> Vec<Value> {
    let mut items: Vec<Value> = tools.iter().map(canonical_json).collect();
    items.sort_by(|a, b| {
        let name = |v: &Value| {
            v.get("name")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string()
        };
        name(a).cmp(&name(b))
    });
    items
}

/// 一处无界取值。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnboundedValue {
    /// `iso8601` / `epoch_ms` / `uuid` / `long_hex` / `trace_key` / `clock_time`
    pub kind: &'static str,
    /// 命中的原文片段（截断，只为定位，不含凭据）。
    pub sample: String,
}

/// 扫描会摧毁前缀复用的无界取值。
///
/// 口径：只认**结构性**特征（日期形态 / UUID 形态 / 长十六进制 / 显式 id 键名），
/// 不做语义猜测；宁可漏报也不误报成「你有 bug」——但漏报的方向是保守的：
/// 这些命中只出现在观测面，不改变请求。
#[must_use]
pub fn scan_unbounded(text: &str) -> Vec<UnboundedValue> {
    if text.is_empty() {
        return Vec::new();
    }
    let mut hits: Vec<UnboundedValue> = Vec::new();
    let bytes = text.as_bytes();

    /// 去重登记：同一形态同一片段只记一次（`char_indices` 会对同一位置重复命中）。
    fn push(hits: &mut Vec<UnboundedValue>, kind: &'static str, sample: String) {
        let sample: String = sample.chars().take(48).collect();
        if !hits.iter().any(|h| h.kind == kind && h.sample == sample) {
            hits.push(UnboundedValue { kind, sample });
        }
    }

    // 1) 日期形态 YYYY-MM-DD / YYYY/MM/DD
    let mut i = 0usize;
    while i + 10 <= bytes.len() {
        let w = &bytes[i..i + 10];
        let sep_ok = |b: u8| b == b'-' || b == b'/';
        if w[0].is_ascii_digit()
            && w[1].is_ascii_digit()
            && w[2].is_ascii_digit()
            && w[3].is_ascii_digit()
            && sep_ok(w[4])
            && w[5].is_ascii_digit()
            && w[6].is_ascii_digit()
            && sep_ok(w[7])
            && w[8].is_ascii_digit()
            && w[9].is_ascii_digit()
        {
            push(&mut hits, "iso8601", text[i..i + 10].to_string());
            i += 10;
            continue;
        }
        i += 1;
    }

    // 2) 时钟形态 HH:MM:SS
    i = 0;
    while i + 8 <= bytes.len() {
        let w = &bytes[i..i + 8];
        if w[0].is_ascii_digit()
            && w[1].is_ascii_digit()
            && w[2] == b':'
            && w[3].is_ascii_digit()
            && w[4].is_ascii_digit()
            && w[5] == b':'
            && w[6].is_ascii_digit()
            && w[7].is_ascii_digit()
        {
            push(&mut hits, "clock_time", text[i..i + 8].to_string());
            i += 8;
            continue;
        }
        i += 1;
    }

    // 3) 长数字串（epoch 毫秒级：≥13 位连续数字）
    let mut run: Option<(usize, usize)> = None;
    for (idx, ch) in text.char_indices() {
        if ch.is_ascii_digit() {
            match run {
                Some((start, _)) => run = Some((start, idx + ch.len_utf8())),
                None => run = Some((idx, idx + ch.len_utf8())),
            }
        } else if let Some((start, end)) = run.take() {
            if end - start >= 13 {
                push(&mut hits, "epoch_ms", text[start..end].to_string());
            }
        }
    }
    if let Some((start, end)) = run.take() {
        if end - start >= 13 {
            push(&mut hits, "epoch_ms", text[start..end].to_string());
        }
    }

    // 4) 长十六进制串（≥24 位：sha / uuid 去掉连字符后的形态）
    let mut hex: Option<(usize, usize)> = None;
    for (idx, ch) in text.char_indices() {
        if ch.is_ascii_hexdigit() {
            match hex {
                Some((start, _)) => hex = Some((start, idx + ch.len_utf8())),
                None => hex = Some((idx, idx + ch.len_utf8())),
            }
        } else if let Some((start, end)) = hex.take() {
            if end - start >= 24 {
                push(&mut hits, "long_hex", text[start..end].to_string());
            }
        }
    }
    if let Some((start, end)) = hex.take() {
        if end - start >= 24 {
            push(&mut hits, "long_hex", text[start..end].to_string());
        }
    }

    // 5) 显式的无界键名（这些字段进前缀 = 每轮必然重付）
    for key in [
        "trace_id",
        "traceId",
        "request_id",
        "requestId",
        "span_id",
        "nonce",
    ] {
        if let Some(pos) = text.find(key) {
            // 取样窗口必须回退到 UTF-8 字符边界：键后 8 字节可能切进多字节汉字
            // （中文前缀里 `trace_id=… 请求号` 形态实测 panic 过）。
            let mut end = (pos + key.len() + 8).min(text.len());
            while end > pos && !text.is_char_boundary(end) {
                end -= 1;
            }
            push(&mut hits, "trace_key", text[pos..end].to_string());
        }
    }

    // 6) UUID 形态（8-4-4-4-12）。
    if bytes.len() >= 36 {
        for (pos, w) in bytes.windows(36).enumerate() {
            let hex_at = |i: usize| w[i].is_ascii_hexdigit();
            let dash_at = |i: usize| w[i] == b'-';
            let shape = (0..36).all(|i| match i {
                8 | 13 | 18 | 23 => dash_at(i),
                _ => hex_at(i),
            });
            if shape {
                push(&mut hits, "uuid", text[pos..pos + 36].to_string());
                break;
            }
        }
    }

    hits
}

/// 「动态内容只进尾部」判定：给定段序，返回违规说明。
///
/// 违规只有一种形状：**动态段之后又出现了冻结段**（静态段或工具声明）。
/// 这正对应 legacy 路径的反面教材——把逐轮变化的记忆召回留在原位，
/// 于是它后面所有字节都失去复用资格（调研C §1.3 [C-1][C-2]）。
#[must_use]
pub fn tail_only_violations(order: &[SegmentKind]) -> Vec<String> {
    let Some(first_dynamic) = order.iter().position(|k| *k == SegmentKind::Dynamic) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (index, kind) in order.iter().enumerate().skip(first_dynamic + 1) {
        if kind.is_frozen() {
            out.push(format!(
                "第 {index} 段是{}，却排在第 {first_dynamic} 段的动态内容之后：冻结段必须整体在前，动态内容只进尾部段",
                kind.as_str()
            ));
        }
    }
    out
}

impl FrozenPrefixPlan {
    /// 观测面 JSON（`context.inspect` / `context.status` 的 `prefix_gate` 子对象）。
    #[must_use]
    pub fn to_json(&self) -> Value {
        serde_json::json!({
            "segments": self.segments.iter().map(|s| serde_json::json!({
                "name": s.name,
                "kind": s.kind.as_str(),
                "bytes": s.bytes,
                "chars": s.chars,
                "tokens": s.tokens,
                "volatile_hits": s.volatile_hits,
            })).collect::<Vec<_>>(),
            "static_tokens": self.static_tokens,
            "tool_tokens": self.tool_tokens,
            "frozen_tokens": self.frozen_tokens,
            "tail_tokens": self.tail_tokens,
            "tail_bytes": self.tail_bytes,
            "threshold_tokens": self.threshold_tokens,
            "ratio": self.ratio,
            "attained": self.attained,
            "shortfall_tokens": self.shortfall_tokens,
            "marker_shape": self.marker_shape.as_str(),
            "threshold_source": self.threshold_source,
            "table_dated": self.table_dated,
            "fingerprint": self.fingerprint,
            "violations": self.violations,
            "action": self.action.as_str(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input<'a>(
        static_text: &'a str,
        tools: Option<&'a str>,
        tail: Option<&'a str>,
    ) -> PrefixInput<'a> {
        PrefixInput {
            static_text,
            tool_declaration_text: tools,
            dynamic_tail_text: tail,
            model_id: "unit-test-model",
            anthropic: true,
            token_family: 1.0,
            declared_marker: None,
        }
    }

    #[test]
    fn identical_bytes_produce_identical_fingerprint() {
        // 逐字节稳定：同一份静态段 + 同一份工具声明 → 指纹必须相同（含多次调用）。
        let a = plan(&input(
            "角色与规则",
            Some(r#"[{"name":"read","schema":{"a":1}}]"#),
            None,
        ));
        for _ in 0..5 {
            let again = plan(&input(
                "角色与规则",
                Some(r#"[{"name":"read","schema":{"a":1}}]"#),
                None,
            ));
            assert_eq!(a.fingerprint, again.fingerprint);
        }
    }

    #[test]
    fn changing_dynamic_tail_does_not_move_the_frozen_fingerprint() {
        // §⑤.2 核心断言：记忆/观察只进尾部 → 换召回内容不得改冻结前缀指纹。
        let with_a = plan(&input("静态规则", Some("tools"), Some("记忆召回：A 片段")));
        let with_b = plan(&input(
            "静态规则",
            Some("tools"),
            Some("记忆召回：完全不同的一批 B"),
        ));
        assert_eq!(
            with_a.fingerprint, with_b.fingerprint,
            "尾部变化不得污染冻结段"
        );
        assert_eq!(with_a.frozen_tokens, with_b.frozen_tokens);
        assert_ne!(with_a.tail_tokens, with_b.tail_tokens);
    }

    #[test]
    fn tools_are_counted_into_the_cumulative_threshold() {
        // 结构根因回归：只数静态四段 → 122 token 恒低于门槛；并入工具声明后才可能达标。
        let static_only = "x".repeat(400); // ≈100 token 量级的静态文案
        let short = plan(&input(&static_only, None, None));
        assert!(
            !short.attained,
            "只有静态段时门槛不达标（现状缺陷的真实形态）"
        );
        assert!(short.shortfall_tokens > 0);

        let big_tools = "y".repeat(8_000); // 工具声明按 1/4 token 估 ≈2000 token
        let with_tools = plan(&input(&static_only, Some(&big_tools), None));
        assert!(
            with_tools.attained,
            "累计口径（静态段 + 工具声明）必须达标：{} < {}",
            with_tools.frozen_tokens, with_tools.threshold_tokens
        );
        assert!(with_tools.frozen_tokens > with_tools.static_tokens);
        assert!(with_tools.ratio >= 1.0);
    }

    #[test]
    fn threshold_comes_from_the_table_not_a_name_check() {
        let _serial = capability::table_test_lock();
        let base = input("静态规则内容", Some("tools"), None);
        let before = plan(&base);
        assert_eq!(before.threshold_source, "conservative_default");
        // 运营声明行把门槛抬到 4096 → 同一份文本当场不达标，且来源如实变成 operator。
        capability::install_rows(vec![capability::CapabilityRowSpec {
            match_model: "unit-test-model".into(),
            min_cache_tokens: Some(4096),
            marker_shape: Some("explicit".into()),
            read_multiplier: None,
            dated: Some("2026-12-03".into()),
        }]);
        let after = plan(&base);
        assert_eq!(after.threshold_tokens, 4096);
        assert_eq!(after.threshold_source, "operator");
        capability::clear_rows();
        let back = plan(&base);
        assert_eq!(back.threshold_source, "conservative_default");
    }

    #[test]
    fn unbounded_values_are_named_in_the_frozen_segments() {
        let dirty = plan(&input(
            "现在是 2026-12-03 10:20:30，trace_id=9f3a 请求号 1764998400000",
            None,
            None,
        ));
        assert!(
            dirty.segments.iter().any(|s| s.volatile_hits > 0),
            "无界取值必须被点名"
        );
        assert!(
            dirty.violations.iter().any(|v| v.contains("无界取值")),
            "{:?}",
            dirty.violations
        );

        let clean = plan(&input("本助手遵循固定的角色与输出契约", None, None));
        assert!(clean.violations.is_empty(), "{:?}", clean.violations);
    }

    #[test]
    fn scanner_recognises_the_four_shapes() {
        assert!(scan_unbounded("date 2026-12-03 ok")
            .iter()
            .any(|h| h.kind == "iso8601"));
        assert!(scan_unbounded("at 09:15:59 done")
            .iter()
            .any(|h| h.kind == "clock_time"));
        assert!(scan_unbounded("ts=1764998400000")
            .iter()
            .any(|h| h.kind == "epoch_ms"));
        assert!(scan_unbounded("id=0123456789abcdef0123456789abcdef")
            .iter()
            .any(|h| h.kind == "long_hex"));
        assert!(scan_unbounded("trace_id=abc")
            .iter()
            .any(|h| h.kind == "trace_key"));
        assert!(scan_unbounded("纯中文静态规则，没有任何无界取值").is_empty());
    }

    #[test]
    fn canonical_json_sorts_keys_recursively() {
        let left: Value =
            serde_json::from_str(r#"{"b":1,"a":{"d":2,"c":[{"z":1,"y":2}]}}"#).unwrap();
        let right: Value =
            serde_json::from_str(r#"{"a":{"c":[{"y":2,"z":1}],"d":2},"b":1}"#).unwrap();
        let l = canonical_json(&left);
        let r = canonical_json(&right);
        assert_eq!(
            serde_json::to_string(&l).unwrap(),
            serde_json::to_string(&r).unwrap()
        );
    }

    #[test]
    fn canonical_tool_order_is_input_order_independent() {
        let tools: Vec<Value> = serde_json::from_str(
            r#"[{"name":"write","schema":{"b":1,"a":2}},{"name":"read","schema":{"y":1}}]"#,
        )
        .unwrap();
        let mut swapped = tools.clone();
        swapped.reverse();
        assert_eq!(canonical_tool_order(&tools), canonical_tool_order(&swapped));
        let names: Vec<String> = canonical_tool_order(&tools)
            .iter()
            .map(|t| t["name"].as_str().unwrap_or_default().to_string())
            .collect();
        assert_eq!(names, vec!["read".to_string(), "write".to_string()]);
    }

    #[test]
    fn tail_only_discipline_flags_dynamic_before_static() {
        assert!(tail_only_violations(&[
            SegmentKind::Static,
            SegmentKind::ToolDeclaration,
            SegmentKind::Dynamic
        ])
        .is_empty());
        let bad = tail_only_violations(&[SegmentKind::Dynamic, SegmentKind::Static]);
        assert_eq!(bad.len(), 1, "静态段排在动态段之后就是违规：{bad:?}");
        assert_eq!(
            tail_only_violations(&[
                SegmentKind::Static,
                SegmentKind::Dynamic,
                SegmentKind::ToolDeclaration
            ])
            .len(),
            1,
            "工具声明掉到召回之后同样是违规"
        );
        assert!(tail_only_violations(&[SegmentKind::Static]).is_empty());
    }

    #[test]
    fn none_marker_shape_says_drop_breakpoints() {
        let _serial = capability::table_test_lock();
        capability::install_rows(vec![capability::CapabilityRowSpec {
            match_model: "unit-test-model".into(),
            min_cache_tokens: None,
            marker_shape: Some("none".into()),
            read_multiplier: None,
            dated: None,
        }]);
        let p = plan(&input("静态规则", Some("tools"), None));
        assert_eq!(
            p.action,
            PrefixAction::DropBreakpoints,
            "声明不缓存时不得打断点（白付写费）"
        );
        assert!(!p.attained);
        capability::clear_rows();
    }

    #[test]
    fn observe_registers_the_cumulative_length_for_reconciliation() {
        let p = observe(&input(
            "足够长的静态规则用于登记读数",
            Some(&"z".repeat(6_000)),
            None,
        ));
        let tracker = crate::cache::prefix_cache_tracker();
        let stats = tracker.stats();
        assert_eq!(stats.frozen_prefix_tokens, p.frozen_tokens);
        assert!(p.frozen_tokens >= p.threshold_tokens, "{p:?}");
        assert_ne!(p.fingerprint, String::new());
    }

    #[test]
    fn empty_inputs_do_not_fabricate_length() {
        let p = plan(&input("", None, None));
        assert_eq!(p.static_tokens, 0);
        assert_eq!(p.frozen_tokens, 0);
        assert!(!p.attained, "没有冻结段就不能宣称可缓存");
        assert_eq!(p.action, PrefixAction::ExtendFrozenSet);
        assert!(p.segments.iter().all(|s| s.kind != SegmentKind::Static));
    }

    #[test]
    fn json_view_carries_the_contract_fields() {
        let p = plan(&input("静态规则", Some("tools"), Some("记忆召回片段")));
        let view = p.to_json();
        for field in [
            "segments",
            "frozen_tokens",
            "threshold_tokens",
            "ratio",
            "attained",
            "shortfall_tokens",
            "marker_shape",
            "threshold_source",
            "table_dated",
            "violations",
            "action",
        ] {
            assert!(view.get(field).is_some(), "缺字段 {field}");
        }
        assert!(view["segments"].as_array().unwrap().len() >= 2);
        assert!(!view["table_dated"].as_str().unwrap().is_empty());
    }
}
