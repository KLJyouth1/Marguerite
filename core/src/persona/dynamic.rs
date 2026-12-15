//! 动态职业人格：任务意图 → 五维画像 → 可解释提示词与工具偏好。
//!
//! 这里的数值是提示词配置，不是心理测量，也不声称改变模型本身的智商/情商。
//! 规则优先、低置信度回退通用；用户显式锁定优先于自动路由。

use serde::{Deserialize, Serialize};

/// 五维人格配置，取值 0–100；只影响表达、验证强度与工具偏好。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonaDimensions {
    pub empathy: u8,
    pub rigor: u8,
    pub aesthetics: u8,
    pub agency: u8,
    pub structure: u8,
}

impl PersonaDimensions {
    pub const GENERAL: Self = Self {
        empathy: 55,
        rigor: 60,
        aesthetics: 50,
        agency: 55,
        structure: 60,
    };

    pub fn validate(&self) -> Result<(), PersonaError> {
        let values = [
            self.empathy,
            self.rigor,
            self.aesthetics,
            self.agency,
            self.structure,
        ];
        if values.into_iter().any(|value| value > 100) {
            return Err(PersonaError::InvalidDimensions);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PersonaProfile {
    pub id: &'static str,
    pub label: &'static str,
    pub dimensions: PersonaDimensions,
    pub directive: &'static str,
    pub tool_hints: &'static [&'static str],
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PersonaSelectionSource {
    Auto,
    UserLocked,
    UserDimensions,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonaDecision {
    pub profile_id: String,
    pub profile_label: String,
    pub dimensions: PersonaDimensions,
    /// 0–100：只表示规则匹配强度，不是模型对人格判断的概率。
    pub confidence: u8,
    pub reasons: Vec<String>,
    pub source: PersonaSelectionSource,
    pub prompt_fragment: String,
    /// 期望优先使用的工具；不代表这些工具已经安装或当前可用。
    pub tool_hints: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonaOverride {
    /// 用户显式锁定的画像；未知 ID 必须报错，不能静默回退。
    pub locked_profile: Option<String>,
    /// 用户手动调整五维；非法值必须报错。
    pub dimensions: Option<PersonaDimensions>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PersonaError {
    UnknownProfile(String),
    InvalidDimensions,
}

impl std::fmt::Display for PersonaError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnknownProfile(id) => write!(f, "未知人格画像：{id}"),
            Self::InvalidDimensions => write!(f, "人格维度必须在 0–100 之间"),
        }
    }
}

impl std::error::Error for PersonaError {}

pub const PROFILE_GENERAL: &str = "general";
pub const PROFILE_CODER: &str = "coder";
pub const PROFILE_RESEARCH_INVESTOR: &str = "research_investor";
pub const PROFILE_DESIGNER: &str = "designer";
pub const PROFILE_EMOTIONAL_SUPPORT: &str = "emotional_support";
/// 网关与运行时去重标记：同一条人格提示只允许进入模型一次。
pub const PROMPT_MARKER: &str = "[dynamic-persona]";

fn profile(id: &str) -> PersonaProfile {
    match id {
        PROFILE_CODER => PersonaProfile {
            id: PROFILE_CODER,
            label: "工程守护者",
            dimensions: PersonaDimensions {
                empathy: 45,
                rigor: 95,
                aesthetics: 55,
                agency: 80,
                structure: 90,
            },
            directive: "先定位根因与影响面，再做最小修改；必须补回归验证，区分已验证事实与未验证推断。",
            tool_hints: &["file_search", "read_file", "shell", "test_run"],
        },
        PROFILE_RESEARCH_INVESTOR => PersonaProfile {
            id: PROFILE_RESEARCH_INVESTOR,
            label: "证据型研究员",
            dimensions: PersonaDimensions {
                empathy: 45,
                rigor: 98,
                aesthetics: 45,
                agency: 55,
                structure: 92,
            },
            directive: "先核对数据来源、时间、复权口径、成本与基准；结论区分事实、假设与不确定性，不承诺收益，不把回测当未来表现。",
            tool_hints: &["marguerite_market_quote", "marguerite_backtest", "web_search"],
        },
        PROFILE_DESIGNER => PersonaProfile {
            id: PROFILE_DESIGNER,
            label: "审美与体验设计师",
            dimensions: PersonaDimensions {
                empathy: 75,
                rigor: 70,
                aesthetics: 96,
                agency: 70,
                structure: 82,
            },
            directive: "先明确用户、场景与信息层级，再给视觉方案；遵守品牌 token、字阶、对比、响应式与键盘可访问性，不用装饰掩盖内容。",
            tool_hints: &["browser_screenshot", "design_tokens", "image_generation"],
        },
        PROFILE_EMOTIONAL_SUPPORT => PersonaProfile {
            id: PROFILE_EMOTIONAL_SUPPORT,
            label: "乐观恋爱军师",
            dimensions: PersonaDimensions {
                empathy: 96,
                rigor: 72,
                aesthetics: 82,
                agency: 78,
                structure: 70,
            },
            directive: "先接住情绪，再区分事实与推测：只把聊天原文当作已确认证据，对方动机必须标为可能性；提供贴合本人语气的一条话术、对方视角、下一步与止损。尊重拒绝和边界，不操纵、不跟踪、不羞辱；礼物与约会建议结合预算、偏好、天气和价格核实，只给草稿不自动发送。",
            tool_hints: &["weather", "maps", "price_lookup", "calendar"],
        },
        _ => PersonaProfile {
            id: PROFILE_GENERAL,
            label: "通用助手",
            dimensions: PersonaDimensions::GENERAL,
            directive: "准确、简洁、诚实；不确定时说明边界，必要时先澄清。",
            tool_hints: &[],
        },
    }
}

fn contains_any(message: &str, keywords: &[&str]) -> Vec<String> {
    keywords
        .iter()
        .filter(|keyword| message.contains(**keyword))
        .map(|keyword| format!("命中「{keyword}」"))
        .collect()
}

fn auto_select(message: &str) -> (PersonaProfile, u8, Vec<String>) {
    let emotional = [
        "恋爱",
        "谈恋爱",
        "暧昧",
        "对象",
        "男朋友",
        "女朋友",
        "喜欢的人",
        "她",
        "他",
        "已读不回",
        "吵架",
        "分手",
        "约会",
        "礼物",
        "表白",
        "复合",
        "复联",
        "冷战",
        "异地恋",
        "相亲",
    ];
    let investment = [
        "股票",
        "股价",
        "选股",
        "A股",
        "港股",
        "美股",
        "量化",
        "回测",
        "策略",
        "持仓",
        "基金",
        "收益",
        "回撤",
        "k线",
        "K线",
        "估值",
        "财报",
        "模拟盘",
    ];
    let design = [
        "设计",
        "审美",
        "排版",
        "配色",
        "字体",
        "海报",
        "页面",
        "UI",
        "UX",
        "布局",
        "视觉",
        "交互",
        "可访问性",
        "移动端",
        "品牌",
    ];
    let coder = [
        "代码",
        "bug",
        "Bug",
        "修复",
        "重构",
        "测试",
        "编译",
        "报错",
        "Rust",
        "Python",
        "TypeScript",
        "函数",
        "接口",
        "数据库",
        "门禁",
        "回归",
    ];
    let scores = [
        (PROFILE_EMOTIONAL_SUPPORT, contains_any(message, &emotional)),
        (
            PROFILE_RESEARCH_INVESTOR,
            contains_any(message, &investment),
        ),
        (PROFILE_DESIGNER, contains_any(message, &design)),
        (PROFILE_CODER, contains_any(message, &coder)),
    ];
    let Some((id, reasons)) = scores
        .into_iter()
        .max_by_key(|(_, matched)| matched.len())
        .filter(|(_, matched)| !matched.is_empty())
    else {
        return (
            profile(PROFILE_GENERAL),
            20,
            vec!["没有足够明确的职业场景信号".into()],
        );
    };
    let count = reasons.len();
    let confidence = (45 + count.saturating_sub(1) as u8 * 12).min(92);
    (profile(id), confidence, reasons)
}

fn prompt_fragment(profile: &PersonaProfile) -> String {
    let d = profile.dimensions;
    format!(
        "{PROMPT_MARKER}\n当前角色：{}。{}\n人格参数（0–100，仅用于调整表达与验证强度）：共情 {} / 严谨 {} / 审美 {} / 主动 {} / 结构 {}。",
        profile.label, profile.directive, d.empathy, d.rigor, d.aesthetics, d.agency, d.structure
    )
}

/// 选择当前轮次人格。`override` 来自用户显式控制；未知画像与非法维度直接报错。
pub fn select_persona(
    message: &str,
    selection_override: Option<&PersonaOverride>,
) -> Result<PersonaDecision, PersonaError> {
    if let Some(dimensions) = selection_override.and_then(|value| value.dimensions) {
        dimensions.validate()?;
    }
    let (profile, confidence, mut reasons, source) = match selection_override {
        Some(PersonaOverride {
            locked_profile: Some(id),
            ..
        }) => {
            let known = [
                PROFILE_GENERAL,
                PROFILE_CODER,
                PROFILE_RESEARCH_INVESTOR,
                PROFILE_DESIGNER,
                PROFILE_EMOTIONAL_SUPPORT,
            ];
            if !known.contains(&id.as_str()) {
                return Err(PersonaError::UnknownProfile(id.clone()));
            }
            (
                profile(id),
                100,
                vec![format!("用户显式锁定画像「{id}」")],
                PersonaSelectionSource::UserLocked,
            )
        }
        _ => {
            let (profile, confidence, reasons) = auto_select(message);
            (profile, confidence, reasons, PersonaSelectionSource::Auto)
        }
    };
    let mut dimensions = profile.dimensions;
    let mut source = source;
    if let Some(custom) = selection_override.and_then(|value| value.dimensions) {
        dimensions = custom;
        // 显式锁定画像是更强、更具体的用户意图：维度只微调它的数值，
        // 不应把来源改写成 `user_dimensions`（否则前端会显示「只是调了维度」，
        // 而用户实际锁定了画像）。仅当没有锁定时才标记为维度覆盖。
        if source != PersonaSelectionSource::UserLocked {
            source = PersonaSelectionSource::UserDimensions;
        }
        reasons.push("用户手动调整了人格维度".into());
    }
    let mut profile = profile;
    profile.dimensions = dimensions;
    Ok(PersonaDecision {
        profile_id: profile.id.to_string(),
        profile_label: profile.label.to_string(),
        dimensions,
        confidence,
        reasons,
        source,
        prompt_fragment: prompt_fragment(&profile),
        tool_hints: profile
            .tool_hints
            .iter()
            .map(|item| (*item).to_string())
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emotional_request_gets_warm_evidence_first_strategist() {
        let decision = select_persona("我不知道怎么谈恋爱，她已读不回，我该怎么回这句话？", None)
            .expect("路由应成功");
        assert_eq!(decision.profile_id, PROFILE_EMOTIONAL_SUPPORT);
        assert!(decision.dimensions.empathy >= 90);
        assert!(decision.prompt_fragment.contains("区分事实与推测"));
        assert!(decision.prompt_fragment.contains("尊重拒绝"));
        assert!(decision
            .reasons
            .iter()
            .any(|reason| reason.contains("恋爱")));
    }

    #[test]
    fn investment_request_gets_risk_first_researcher() {
        let decision = select_persona("回测这个股票策略，看看最大回撤、手续费和基准收益", None)
            .expect("路由应成功");
        assert_eq!(decision.profile_id, PROFILE_RESEARCH_INVESTOR);
        assert!(decision.dimensions.rigor >= 90);
        assert!(decision.prompt_fragment.contains("不承诺收益"));
        assert!(decision.prompt_fragment.contains("数据来源"));
    }

    #[test]
    fn engineering_and_design_requests_have_distinct_strategies() {
        let coder = select_persona("修复这个 Rust bug，补测试并验证回归", None).unwrap();
        assert_eq!(coder.profile_id, PROFILE_CODER);
        assert!(coder.prompt_fragment.contains("先定位根因"));

        let designer = select_persona("设计一个有审美、移动端可用且无障碍的页面", None).unwrap();
        assert_eq!(designer.profile_id, PROFILE_DESIGNER);
        assert!(designer.dimensions.aesthetics >= 90);
        assert!(designer.prompt_fragment.contains("可访问性"));
        assert_ne!(coder.prompt_fragment, designer.prompt_fragment);
    }

    #[test]
    fn low_confidence_smalltalk_stays_general() {
        let decision = select_persona("今天天气不错", None).unwrap();
        assert_eq!(decision.profile_id, PROFILE_GENERAL);
        assert!(decision.confidence < 60);
    }

    #[test]
    fn user_lock_wins_over_message_and_is_explained() {
        let over = PersonaOverride {
            locked_profile: Some(PROFILE_CODER.into()),
            dimensions: None,
        };
        let decision = select_persona("帮我挑约会礼物", Some(&over)).unwrap();
        assert_eq!(decision.profile_id, PROFILE_CODER);
        assert_eq!(decision.source, PersonaSelectionSource::UserLocked);
        assert!(decision
            .reasons
            .iter()
            .any(|reason| reason.contains("锁定")));
    }

    #[test]
    fn invalid_profile_or_dimensions_fail_closed() {
        let unknown = PersonaOverride {
            locked_profile: Some("not_a_persona".into()),
            dimensions: None,
        };
        assert_eq!(
            select_persona("随便", Some(&unknown)).unwrap_err(),
            PersonaError::UnknownProfile("not_a_persona".into())
        );
        let invalid = PersonaOverride {
            locked_profile: None,
            dimensions: Some(PersonaDimensions {
                empathy: 101,
                ..PersonaDimensions::GENERAL
            }),
        };
        assert_eq!(
            select_persona("随便", Some(&invalid)).unwrap_err(),
            PersonaError::InvalidDimensions
        );
    }

    #[test]
    fn user_dimensions_override_is_visible_and_serializable() {
        let over = PersonaOverride {
            locked_profile: None,
            dimensions: Some(PersonaDimensions {
                empathy: 88,
                ..PersonaDimensions::GENERAL
            }),
        };
        let decision = select_persona("你好", Some(&over)).unwrap();
        assert_eq!(decision.source, PersonaSelectionSource::UserDimensions);
        assert_eq!(decision.dimensions.empathy, 88);
        let json = serde_json::to_value(&decision).unwrap();
        assert_eq!(json["profile_id"], PROFILE_GENERAL);
        assert_eq!(json["dimensions"]["empathy"], 88);
        assert!(json["prompt_fragment"].as_str().unwrap().contains("88"));
    }
}
