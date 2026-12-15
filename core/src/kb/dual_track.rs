//! 知识库双轨标注与「库里没有就说没有」（板块 5 §6.4 缺口三 + §6.6）。
//!
//! 知识库里有两类内容混在一起，处理方式必须不同：
//!
//! | 轨道 | 内容 | 允许联网 | 标注要求 |
//! |---|---|---|---|
//! | [`Track::GeneralKnowledge`] | 公开常识、技术文档、百科 | 允许 | **必须**带来源（本地锚点或 URL） |
//! | [`Track::BusinessData`] | 客户、订单、持仓、内部文档 | **禁止** | **必须**带 `kb://` 本地锚点 |
//!
//! 把业务数据发到公网检索是数据外泄；把通用知识硬说成「本地库里有」是编造。
//! 本模块用纯函数把这两条纪律写成可单测的校验，不做任何 IO。
//!
//! ## 三处既有诚实口径（复用，不新造）
//!
//! 1. `kb/hybrid.rs`：citation 为空**不得**伪造 `kb://` —— 这里等价于
//!    [`Violation::UnsourcedClaim`]。
//! 2. `webui/src/stores/vm.ts` 的 absent 态范式 —— 这里等价于
//!    [`Verdict::Absent`]：查不到就明说查不到，不返回空数组让人以为「没有匹配」。
//! 3. `check-mcp-honesty.py` 的「声称就绪必须有证据」 —— 这里等价于
//!    [`SourcedClaim::is_sourced`]。
//!
//! ## 云端整理是显式选择
//!
//! 用户已授权云端，但**产品默认必须是本地**（[`CloudChoice::default`]）。
//! 每一次云端整理都是用户显式选择的结果，且该选择本身要落成证据
//! （[`CloudDecision::evidence`]），不能悄悄发生。

use std::fmt;

/// 内容所属的轨道。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Track {
    /// 通用知识：可以联网补充，但每条都必须带来源。
    GeneralKnowledge,
    /// 业务数据：**强制**走本地库，任何外链都算违规。
    BusinessData,
}

impl Track {
    /// 面向界面的中文标签。
    pub fn label(&self) -> &'static str {
        match self {
            Track::GeneralKnowledge => "通用知识",
            Track::BusinessData => "业务数据",
        }
    }

    /// 该轨道是否允许联网来源。
    pub fn allows_network(&self) -> bool {
        matches!(self, Track::GeneralKnowledge)
    }
}

impl fmt::Display for Track {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// 一条来源。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Citation {
    /// 本地知识库锚点：`kb://<doc_id>/chunk/<index>`。
    Local { anchor: String, at_ms: u64 },
    /// 联网来源。
    Network { url: String, at_ms: u64 },
}

impl Citation {
    /// 锚点地址前缀（与 `kb::store::chunk_citation` 同口径）。
    const LOCAL_PREFIX: &'static str = "kb://";
    /// 网络来源允许的协议。
    const NETWORK_PREFIXES: [&'static str; 2] = ["https://", "http://"];

    /// 是否为本地锚点。
    pub fn is_local(&self) -> bool {
        matches!(self, Citation::Local { .. })
    }

    /// 是否为联网来源。
    pub fn is_network(&self) -> bool {
        matches!(self, Citation::Network { .. })
    }

    /// 形态是否合法（本地必须 `kb://`，联网必须是 http(s)）。
    pub fn is_well_formed(&self) -> bool {
        match self {
            Citation::Local { anchor, .. } => anchor.starts_with(Self::LOCAL_PREFIX),
            Citation::Network { url, .. } => {
                Self::NETWORK_PREFIXES.iter().any(|p| url.starts_with(p))
            }
        }
    }

    /// 面向界面的引用串。
    pub fn render(&self) -> String {
        match self {
            Citation::Local { anchor, .. } => anchor.clone(),
            Citation::Network { url, .. } => url.clone(),
        }
    }
}

/// 一条带来源的断言。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourcedClaim {
    pub text: String,
    pub track: Track,
    pub citations: Vec<Citation>,
}

impl SourcedClaim {
    /// 构造一条断言。
    pub fn new(text: impl Into<String>, track: Track, citations: Vec<Citation>) -> Self {
        Self {
            text: text.into(),
            track,
            citations,
        }
    }

    /// 是否有至少一条合法来源（`check-mcp-honesty` 的「声称必须有证据」口径）。
    pub fn is_sourced(&self) -> bool {
        self.citations.iter().any(Citation::is_well_formed)
    }

    /// 校验这一条断言，返回全部违规。
    pub fn violations(&self) -> Vec<Violation> {
        let mut out = Vec::new();
        if self.text.trim().is_empty() {
            out.push(Violation::EmptyClaim);
        }
        if !self.is_sourced() {
            out.push(Violation::UnsourcedClaim {
                track: self.track,
                text: self.text.clone(),
            });
        }
        for citation in &self.citations {
            if !citation.is_well_formed() {
                out.push(Violation::MalformedCitation {
                    track: self.track,
                    citation: citation.render(),
                });
            }
            if citation.is_network() && !self.track.allows_network() {
                out.push(Violation::NetworkLeak {
                    track: self.track,
                    citation: citation.render(),
                });
            }
        }
        out
    }
}

/// 一条断言违反双轨纪律的原因。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Violation {
    /// 断言本身为空。
    EmptyClaim,
    /// 有结论没来源 —— 等价于「编造」。
    UnsourcedClaim { track: Track, text: String },
    /// 来源形态不合法（本地不是 `kb://`，联网不是 http(s)）。
    MalformedCitation { track: Track, citation: String },
    /// 业务数据带外链 —— 数据外泄。
    NetworkLeak { track: Track, citation: String },
}

impl fmt::Display for Violation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Violation::EmptyClaim => f.write_str("断言为空"),
            Violation::UnsourcedClaim { track, text } => write!(
                f,
                "{track}断言「{text}」没有任何可核实的来源；库里没有就应当说没有"
            ),
            Violation::MalformedCitation { track, citation } => {
                write!(f, "{track}断言的来源「{citation}」形态不合法")
            }
            Violation::NetworkLeak { track, citation } => write!(
                f,
                "{track}断言引用了联网来源「{citation}」；业务数据强制走本地库"
            ),
        }
    }
}

/// 整份回答的裁决。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// 全部断言都有合法来源且未越轨。
    Answered { claims: usize },
    /// 存在违规；答案不可发布，附带全部违规。
    Rejected { violations: Vec<Violation> },
    /// 库里没有可锚定的内容 —— 如实说没有（`vm.ts` 的 absent 态范式）。
    Absent { reason: String },
}

impl Verdict {
    /// 是否可以对外发布。
    pub fn is_publishable(&self) -> bool {
        matches!(self, Verdict::Answered { .. })
    }
}

/// 校验一份回答。
///
/// 空输入返回 [`Verdict::Absent`] 而**不是**「0 条断言」—— 前者让界面显示
/// 「没有查到」，后者会让人误以为「查到了但没有结论」。
pub fn verify(claims: &[SourcedClaim]) -> Verdict {
    if claims.is_empty() {
        return Verdict::Absent {
            reason: "知识库里没有可锚定的内容".to_string(),
        };
    }
    let violations: Vec<Violation> = claims.iter().flat_map(SourcedClaim::violations).collect();
    if violations.is_empty() {
        Verdict::Answered {
            claims: claims.len(),
        }
    } else {
        Verdict::Rejected { violations }
    }
}

/// 用户对「这一批内容要不要云端整理」的显式选择。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum CloudChoice {
    /// 本地整理（**默认**）。
    #[default]
    Local,
    /// 云端整理（用户显式同意）。
    Cloud,
}

impl CloudChoice {
    /// 面向界面的中文标签。
    pub fn label(&self) -> &'static str {
        match self {
            CloudChoice::Local => "本地整理",
            CloudChoice::Cloud => "云端整理",
        }
    }
}

/// 云端整理的裁决结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CloudDecision {
    /// 走本地。
    Local { evidence: String },
    /// 走云端（业务数据**永不**走到这里）。
    Cloud { evidence: String },
}

impl CloudDecision {
    /// 是否真的会上云。
    pub fn uploads(&self) -> bool {
        matches!(self, CloudDecision::Cloud { .. })
    }

    /// 落成证据的字符串（记录「谁在什么时候选了哪条路」）。
    pub fn evidence(&self) -> &str {
        match self {
            CloudDecision::Local { evidence } | CloudDecision::Cloud { evidence } => evidence,
        }
    }
}

/// 决定这一批内容走本地还是云端。
///
/// 规则：
/// 1. **业务数据永不外传**，即使用户选了云端也强制本地，并在证据里写明原因；
/// 2. 默认本地（[`CloudChoice::default`]）；
/// 3. 选择本身落成证据文本，供审计。
pub fn decide_cloud(choice: CloudChoice, track: Track, at_ms: u64) -> CloudDecision {
    if !track.allows_network() {
        return CloudDecision::Local {
            evidence: format!(
                "at_ms={at_ms} track={} user_choice={} → 强制本地（业务数据不外传）",
                track.label(),
                choice.label()
            ),
        };
    }
    match choice {
        CloudChoice::Local => CloudDecision::Local {
            evidence: format!("at_ms={at_ms} track={} user_choice=本地整理", track.label()),
        },
        CloudChoice::Cloud => CloudDecision::Cloud {
            evidence: format!(
                "at_ms={at_ms} track={} user_choice=云端整理（用户显式选择）",
                track.label()
            ),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn local(anchor: &str) -> Citation {
        Citation::Local {
            anchor: anchor.to_string(),
            at_ms: 1_000,
        }
    }

    fn network(url: &str) -> Citation {
        Citation::Network {
            url: url.to_string(),
            at_ms: 1_000,
        }
    }

    #[test]
    fn general_knowledge_may_use_the_network_but_must_cite() {
        let claim = SourcedClaim::new(
            "Rust 2024 edition 让 set_var 变成 unsafe",
            Track::GeneralKnowledge,
            vec![network("https://doc.rust-lang.org/edition-guide/")],
        );
        assert!(claim.is_sourced());
        assert!(claim.violations().is_empty());
    }

    #[test]
    fn general_knowledge_without_any_source_is_rejected() {
        let claim = SourcedClaim::new("某项指标提升了", Track::GeneralKnowledge, vec![]);
        let violations = claim.violations();
        assert!(
            violations
                .iter()
                .any(|v| matches!(v, Violation::UnsourcedClaim { .. })),
            "{violations:?}"
        );
    }

    #[test]
    fn business_data_with_a_network_citation_is_a_leak() {
        let claim = SourcedClaim::new(
            "客户 A 的持仓成本为 12.34",
            Track::BusinessData,
            vec![
                local("kb://crm/chunk/7"),
                network("https://example.com/quote"),
            ],
        );
        let violations = claim.violations();
        assert!(
            violations
                .iter()
                .any(|v| matches!(v, Violation::NetworkLeak { .. })),
            "业务数据带外链必须判为外泄：{violations:?}"
        );
    }

    #[test]
    fn business_data_with_local_anchors_only_is_clean() {
        let claim = SourcedClaim::new(
            "客户 A 的持仓成本为 12.34",
            Track::BusinessData,
            vec![local("kb://crm/chunk/7")],
        );
        assert!(claim.violations().is_empty(), "{:?}", claim.violations());
    }

    #[test]
    fn malformed_citations_are_caught_on_both_tracks() {
        let bad_local = SourcedClaim::new(
            "结论",
            Track::BusinessData,
            vec![local("docs/runbook.md#§2")],
        );
        assert!(bad_local
            .violations()
            .iter()
            .any(|v| matches!(v, Violation::MalformedCitation { .. })));

        let bad_network = SourcedClaim::new(
            "结论",
            Track::GeneralKnowledge,
            vec![network("ftp://example.com")],
        );
        assert!(bad_network
            .violations()
            .iter()
            .any(|v| matches!(v, Violation::MalformedCitation { .. })));
    }

    #[test]
    fn empty_claim_text_is_rejected_even_with_a_citation() {
        let claim = SourcedClaim::new(
            "   ",
            Track::GeneralKnowledge,
            vec![local("kb://a/chunk/0")],
        );
        assert!(claim
            .violations()
            .iter()
            .any(|v| matches!(v, Violation::EmptyClaim)));
    }

    #[test]
    fn empty_answer_is_absent_not_zero_claims() {
        let verdict = verify(&[]);
        assert!(
            matches!(verdict, Verdict::Absent { .. }),
            "空输入必须如实说「没有查到」，而不是返回 0 条断言：{verdict:?}"
        );
        assert!(!verdict.is_publishable());
    }

    #[test]
    fn verify_publishes_only_fully_sourced_answers() {
        let good = vec![SourcedClaim::new(
            "结论",
            Track::GeneralKnowledge,
            vec![network("https://example.com/a")],
        )];
        assert_eq!(verify(&good), Verdict::Answered { claims: 1 });

        let bad = vec![
            SourcedClaim::new(
                "有来源",
                Track::GeneralKnowledge,
                vec![local("kb://a/chunk/0")],
            ),
            SourcedClaim::new("没来源", Track::BusinessData, vec![]),
        ];
        let verdict = verify(&bad);
        assert!(matches!(verdict, Verdict::Rejected { .. }));
        assert!(!verdict.is_publishable());
    }

    #[test]
    fn cloud_choice_defaults_to_local() {
        assert_eq!(CloudChoice::default(), CloudChoice::Local);
        let decision = decide_cloud(CloudChoice::default(), Track::GeneralKnowledge, 42);
        assert!(!decision.uploads(), "产品默认必须本地");
    }

    #[test]
    fn business_data_never_uploads_even_when_the_user_picks_cloud() {
        let decision = decide_cloud(CloudChoice::Cloud, Track::BusinessData, 42);
        assert!(!decision.uploads(), "业务数据永不上云");
        assert!(
            decision.evidence().contains("强制本地"),
            "证据必须写明为何没听用户的：{}",
            decision.evidence()
        );
    }

    #[test]
    fn general_knowledge_uploads_only_on_explicit_choice_and_records_it() {
        let decision = decide_cloud(CloudChoice::Cloud, Track::GeneralKnowledge, 42);
        assert!(decision.uploads());
        assert!(
            decision.evidence().contains("显式选择"),
            "{}",
            decision.evidence()
        );
    }

    #[test]
    fn violation_messages_are_human_readable() {
        let leak = Violation::NetworkLeak {
            track: Track::BusinessData,
            citation: "https://example.com".to_string(),
        };
        let text = leak.to_string();
        assert!(text.contains("业务数据"), "{text}");
        assert!(text.contains("强制走本地库"), "{text}");
    }
}
