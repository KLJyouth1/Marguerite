//! 前缀缓存友好度审计：定位「这次请求装配把哪一段改了」。
//!
//! 借鉴 DSH 包文档体系里的 KV Cache 纪律（2026-11 调研）：每个会影响提示词的
//! 包都必须回答「这次变更从哪个 token 起让提供方前缀缓存失效」。本模块把这条
//! 纪律变成可执行判定：对两次装配的**分段快照**做逐段比较，给出
//!
//! - 是否仍可复用稳定前缀；
//! - 首个差异段（`PromptSegmentKind`）；
//! - 是否只是尾部追加（只追加永远不破坏既有前缀）；
//! - 一个稳定的判定标签，供日志/诊断复用。
//!
//! 与 `model::prompt_layout` 的分工：那边负责**装配**（固定顺序 + 指纹），
//! 这边负责**诊断**（两次装配之间差在哪）。不重复计算指纹。
//!
//! WIRING_STATE: wired
//!
//! **接线状态：声明面已对账**（2026-11-06 复核更正；**运行时生效未证实**）。本模块的
//! 判定由 `model::prompt_contract::PromptAssembly::diff()` 消费，产出 `CacheDiffReport` 的
//! `audit_verdict` / `audit_first_divergence` / `prefix_reusable`。装配链路的灰度开关常量
//! 见 `model::prompt_contract::FEATURE_ENV`，由 `gateway/chat.rs` 读取且**默认关闭**。
//!
//! 本模块**自身仍是纯诊断函数**：不持有开关、不参与提示装配、不改变运行时行为，
//! 因此这里依然不存在「设了环境变量就改变本模块行为」的假承诺。开关属于装配层，
//! 不属于诊断层，这层分工不要因为接线而抹掉。
//!
//! **边界（独立评审回修）**：`WIRING_STATE: wired` 只表示「存在生产引用点」，
//! **不等于运行时已生效** —— 灰度默认关、开启率无遥测、未实测分桶命中。
//! 这条注释由 `scripts/check_wiring_claims.py` 对账；历史漂移与剩余候选见
//! `docs/audit/2026-11-06-measurement-gap-register.md` G6 / G8。

use crate::model::prompt_layout::PromptSegmentKind;

/// 一次装配中的单个分段快照。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SegmentSnapshot<'a> {
    pub kind: PromptSegmentKind,
    pub content: &'a str,
}

impl<'a> SegmentSnapshot<'a> {
    pub const fn new(kind: PromptSegmentKind, content: &'a str) -> Self {
        Self { kind, content }
    }
}

/// 判定标签。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CacheVerdict {
    /// 两次装配逐段完全一致。
    Identical,
    /// 旧装配是新装配的严格前缀（只有尾部新增）。
    AppendOnly,
    /// 差异只发生在不进入稳定前缀的段，稳定前缀仍可复用。
    StablePrefixReusable,
    /// 稳定前缀被改动，缓存从首个差异段起失效。
    CacheInvalidated,
}

impl CacheVerdict {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Identical => "identical",
            Self::AppendOnly => "append_only",
            Self::StablePrefixReusable => "stable_prefix_reusable",
            Self::CacheInvalidated => "cache_invalidated",
        }
    }
}

/// 审计结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CacheAudit {
    pub verdict: CacheVerdict,
    /// 稳定前缀是否仍可复用。
    pub prefix_reusable: bool,
    /// 旧装配是否只是被追加。
    pub appended_only: bool,
    /// 首个差异段；完全一致时为 `None`。
    pub first_divergence: Option<PromptSegmentKind>,
    /// 参与比较的段数（取两次装配长度的较小值）。
    pub compared_segments: usize,
}

/// 该段是否属于「稳定前缀」（对话与易变段之后的内容不应影响更早前缀的判断）。
///
/// 与 `PromptLayout::render` 的稳定段集合保持一致；本函数是公开判定，
/// 避免下游复制一份容易漂移的名单。
pub const fn is_cache_stable(kind: PromptSegmentKind) -> bool {
    !matches!(
        kind,
        PromptSegmentKind::Conversation | PromptSegmentKind::Volatile
    )
}

/// 比较两次装配。
pub fn audit(previous: &[SegmentSnapshot<'_>], next: &[SegmentSnapshot<'_>]) -> CacheAudit {
    let compared = previous.len().min(next.len());
    let first_changed = (0..compared)
        .find(|&i| previous[i].kind != next[i].kind || previous[i].content != next[i].content);

    let appended_only = first_changed.is_none() && next.len() > previous.len();
    let identical = first_changed.is_none() && next.len() == previous.len();

    let first_divergence = match first_changed {
        Some(i) => Some(if i < next.len() {
            next[i].kind
        } else {
            previous[i].kind
        }),
        // 前 `compared` 段全同但长度不同：差异起点就是较短一侧的末尾。
        None if !identical && !appended_only => Some(if compared < next.len() {
            next[compared].kind
        } else {
            previous[compared].kind
        }),
        None => None,
    };

    let prefix_reusable = match first_changed {
        // 逐段全同，但新装配更短：被删掉的尾部若含稳定段，旧前缀不再完整。
        None => {
            if next.len() < previous.len() {
                !previous[next.len()..]
                    .iter()
                    .any(|s| is_cache_stable(s.kind))
            } else {
                true
            }
        }
        Some(i) => {
            let changed_kind = if i < next.len() {
                next[i].kind
            } else {
                previous[i].kind
            };
            // 差异段本身不是稳定段，且它之后（两侧）都没有稳定段，
            // 才算「稳定前缀仍可复用」。
            !is_cache_stable(changed_kind)
                && !previous
                    .get(i + 1..)
                    .unwrap_or(&[])
                    .iter()
                    .any(|s| is_cache_stable(s.kind))
                && !next
                    .get(i + 1..)
                    .unwrap_or(&[])
                    .iter()
                    .any(|s| is_cache_stable(s.kind))
        }
    };

    let verdict = if !prefix_reusable {
        CacheVerdict::CacheInvalidated
    } else if identical {
        CacheVerdict::Identical
    } else if appended_only {
        CacheVerdict::AppendOnly
    } else {
        CacheVerdict::StablePrefixReusable
    };

    CacheAudit {
        verdict,
        prefix_reusable,
        appended_only,
        first_divergence,
        compared_segments: compared,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stable_system(content: &str) -> SegmentSnapshot<'_> {
        SegmentSnapshot::new(PromptSegmentKind::StableSystem, content)
    }

    fn tool_schema(content: &str) -> SegmentSnapshot<'_> {
        SegmentSnapshot::new(PromptSegmentKind::ToolSchema, content)
    }

    fn conversation(content: &str) -> SegmentSnapshot<'_> {
        SegmentSnapshot::new(PromptSegmentKind::Conversation, content)
    }

    fn volatile(content: &str) -> SegmentSnapshot<'_> {
        SegmentSnapshot::new(PromptSegmentKind::Volatile, content)
    }

    #[test]
    fn identical_layouts_are_identical() {
        let previous = [stable_system("sys"), conversation("q1")];
        let next = [stable_system("sys"), conversation("q1")];
        let result = audit(&previous, &next);
        assert_eq!(result.verdict, CacheVerdict::Identical);
        assert!(result.prefix_reusable);
        assert!(!result.appended_only);
        assert_eq!(result.first_divergence, None);
        assert_eq!(result.compared_segments, 2);
    }

    #[test]
    fn conversation_change_keeps_stable_prefix() {
        let previous = [
            stable_system("sys"),
            tool_schema("tools"),
            conversation("q1"),
        ];
        let next = [
            stable_system("sys"),
            tool_schema("tools"),
            conversation("q2"),
        ];
        let result = audit(&previous, &next);
        assert_eq!(result.verdict, CacheVerdict::StablePrefixReusable);
        assert!(result.prefix_reusable);
        assert_eq!(
            result.first_divergence,
            Some(PromptSegmentKind::Conversation)
        );
    }

    #[test]
    fn volatile_change_keeps_stable_prefix() {
        let previous = [stable_system("sys"), volatile("time=10:00")];
        let next = [stable_system("sys"), volatile("time=10:01")];
        let result = audit(&previous, &next);
        assert!(result.prefix_reusable);
        assert_eq!(result.verdict, CacheVerdict::StablePrefixReusable);
    }

    #[test]
    fn system_change_invalidates_cache() {
        let previous = [stable_system("sys-v1"), tool_schema("tools")];
        let next = [stable_system("sys-v2"), tool_schema("tools")];
        let result = audit(&previous, &next);
        assert!(!result.prefix_reusable);
        assert_eq!(result.verdict, CacheVerdict::CacheInvalidated);
        assert_eq!(
            result.first_divergence,
            Some(PromptSegmentKind::StableSystem)
        );
    }

    #[test]
    fn tool_schema_change_invalidates_from_that_segment() {
        let previous = [
            stable_system("sys"),
            tool_schema("tools-v1"),
            conversation("q"),
        ];
        let next = [
            stable_system("sys"),
            tool_schema("tools-v2"),
            conversation("q"),
        ];
        let result = audit(&previous, &next);
        assert_eq!(result.first_divergence, Some(PromptSegmentKind::ToolSchema));
        assert!(!result.prefix_reusable);
    }

    #[test]
    fn appending_a_segment_is_not_invalidation() {
        let previous = [stable_system("sys"), conversation("q")];
        let next = [stable_system("sys"), conversation("q"), volatile("fresh")];
        let result = audit(&previous, &next);
        assert_eq!(result.verdict, CacheVerdict::AppendOnly);
        assert!(result.prefix_reusable);
        assert_eq!(result.first_divergence, None);
    }

    #[test]
    fn removing_a_volatile_tail_keeps_stable_prefix() {
        let previous = [stable_system("sys"), volatile("time")];
        let next = [stable_system("sys")];
        let result = audit(&previous, &next);
        assert!(result.prefix_reusable);
        assert_eq!(result.verdict, CacheVerdict::StablePrefixReusable);
        assert_eq!(result.first_divergence, Some(PromptSegmentKind::Volatile));
    }

    #[test]
    fn removing_a_stable_segment_invalidates() {
        let previous = [stable_system("sys"), tool_schema("tools")];
        let next = [stable_system("sys")];
        let result = audit(&previous, &next);
        assert!(!result.prefix_reusable);
        assert_eq!(result.verdict, CacheVerdict::CacheInvalidated);
        assert_eq!(result.first_divergence, Some(PromptSegmentKind::ToolSchema));
    }

    #[test]
    fn verdict_labels_are_stable() {
        assert_eq!(CacheVerdict::Identical.as_str(), "identical");
        assert_eq!(CacheVerdict::AppendOnly.as_str(), "append_only");
        assert_eq!(
            CacheVerdict::StablePrefixReusable.as_str(),
            "stable_prefix_reusable"
        );
        assert_eq!(CacheVerdict::CacheInvalidated.as_str(), "cache_invalidated");
    }
}
