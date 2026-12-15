//! 技能调用策略：把「谁能看到/调用这个技能」拆成两个正交开关。
//!
//! 借鉴 DSH `dsh-skill` 的四象限（2026-11 调研）：`modelInvocable` 与
//! `userInvocable` 互相独立，因此同一个技能可以「模型看得到、用户菜单里没有」，
//! 也可以反过来。此前常见的做法是只用一个 `enabled` 布尔，结果要么模型上下文
//! 被用户专用技能污染，要么用户看不到模型能用的技能。
//!
//! 本模块提供两件事：
//! 1. **四象限判定与过滤**：不读写技能存储、不改加载器；
//! 2. **复用前置检查**（2026-11-03 接线）：UI 生成 / 新建组件类技能执行前必须
//!    先检索复用清单（`reuse_search` / `code.reuse.search`）。查空才允许新建；
//!    有命中时默认必须复用，只有「用户明确要求新造 + 给出理由」才可豁免留痕。
//!
//! 纪律来自 Ponytail 的「生成前查已有组件」，但实现用仓库自有的 codeintel
//! SQLite 清单，不抄它的 2KB 正则地图（见 `docs/research/2026-11-03-github-top5.md`）。

use serde::{Deserialize, Serialize};

/// 技能类别：只有 UI 生成/新建组件类需要过复用前置检查，其余不打扰。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillClass {
    UiGeneration,
    Other,
}

/// ASCII 关键词按词边界匹配（避免 `ui` 命中 `build` 之类的子串误伤）。
const UI_ASCII_KEYWORDS: &[&str] = &[
    "ui",
    "frontend",
    "component",
    "components",
    "vue",
    "webui",
    "css",
    "stylesheet",
    "widget",
    "layout",
    "screen",
    "page",
];

/// 中文关键词按子串匹配（中文没有空格分词）。
const UI_CJK_KEYWORDS: &[&str] = &[
    "界面",
    "组件",
    "页面",
    "前端",
    "样式",
    "布局",
    "控件",
    "网页",
    "新建组件",
    "组件开发",
];

fn contains_ascii_word(haystack: &str, needle: &str) -> bool {
    haystack
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|word| word == needle)
}

/// 按名称 / 描述 / 触发词判定技能类别。
///
/// 误判方向刻意选「宁可多查一次」：把非 UI 技能误判成 UI 只会多一次检索，
/// 把 UI 技能漏判则会绕过复用纪律。
pub fn classify(name: &str, description: &str, triggers: &[String]) -> SkillClass {
    let haystack = format!(
        "{} {} {}",
        name.to_lowercase(),
        description.to_lowercase(),
        triggers.join(" ").to_lowercase()
    );
    if UI_ASCII_KEYWORDS
        .iter()
        .any(|keyword| contains_ascii_word(&haystack, keyword))
        || haystack.contains("front-end")
        || UI_CJK_KEYWORDS
            .iter()
            .any(|keyword| haystack.contains(keyword))
    {
        SkillClass::UiGeneration
    } else {
        SkillClass::Other
    }
}

/// 模型声明的处理方式：复用已有 / 新建。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReuseDecision {
    Reuse,
    New,
}

/// `reuse_search` 留下的检索证据（由 codeintel 审计表读取）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReuseEvidence {
    pub query: String,
    pub keywords: Vec<String>,
    pub hit_count: usize,
    pub top_hits: Vec<String>,
}

/// 前置检查裁决
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReuseVerdict {
    /// 非 UI 生成类技能，原行为不变
    NotRequired,
    /// 允许执行；`mode` = reuse | new；`exemption` 留痕
    Allowed {
        mode: &'static str,
        exemption: &'static str,
        detail: String,
    },
    /// 拦截；`code` 直接作为工具错误码
    Blocked { code: &'static str, message: String },
}

impl ReuseVerdict {
    pub fn is_blocked(&self) -> bool {
        matches!(self, Self::Blocked { .. })
    }

    /// 审计三元组：decision / exemption / reason。
    pub fn audit_fields(&self) -> (&'static str, &'static str, String) {
        match self {
            Self::NotRequired => ("not_required", "none", String::new()),
            Self::Allowed {
                mode,
                exemption,
                detail,
            } => (mode, exemption, detail.clone()),
            Self::Blocked { code, message } => ("blocked", "none", format!("{code}: {message}")),
        }
    }
}

fn hits_preview(top_hits: &[String]) -> String {
    if top_hits.is_empty() {
        "（无）".to_string()
    } else {
        top_hits.join(", ")
    }
}

/// 复用前置检查：`catalog_entries` 是清单真实条目数，`evidence` 是 15 分钟内的检索记录。
///
/// 规则（按顺序）：
/// 1. 非 UI 类 → 不拦；
/// 2. 清单为空 → 放行（`catalog_empty`，没有可复用对象，但仍要留痕）；
/// 3. 没有检索证据 → 拦（必须先查）；
/// 4. 检索命中 0 条 → 允许新建（`search_empty`，关键词与空结果进审计）；
/// 5. 有命中：
///    - `reuse` → 允许（`none`）；
///    - `new` + 非空理由 + 用户明确要求 → 允许（`user_request`）；
///    - `new` + 非空理由但无用户要求 → 拦（默认必须复用）；
///    - `new` 无理由 → 拦（新建必须解释）；
///    - 未声明 → 拦（先选复用或说明为什么新建）。
pub fn evaluate_reuse(
    class: SkillClass,
    catalog_entries: usize,
    evidence: Option<&ReuseEvidence>,
    decision: Option<ReuseDecision>,
    reason: Option<&str>,
    user_requested_new: bool,
) -> ReuseVerdict {
    if class == SkillClass::Other {
        return ReuseVerdict::NotRequired;
    }
    if catalog_entries == 0 {
        return ReuseVerdict::Allowed {
            mode: "new",
            exemption: "catalog_empty",
            detail: "复用清单为空（扫描根下没有可复用对象），允许新建并留痕".to_string(),
        };
    }
    let Some(evidence) = evidence else {
        return ReuseVerdict::Blocked {
            code: "REUSE_SEARCH_REQUIRED",
            message: "这是 UI 生成/新建组件类技能：先调用 reuse_search（或 code.reuse.search）\
                      检索已有组件/token/函数/RPC；检索关键词与命中结果会写入审计。"
                .to_string(),
        };
    };
    let keyword_note = if evidence.keywords.is_empty() {
        evidence.query.clone()
    } else {
        evidence.keywords.join(", ")
    };
    if evidence.hit_count == 0 {
        return ReuseVerdict::Allowed {
            mode: "new",
            exemption: "search_empty",
            detail: format!("检索关键词 [{keyword_note}] 命中 0 条，允许新建（检索已留痕）"),
        };
    }
    let hit_note = format!(
        "检索关键词 [{keyword_note}] 命中 {} 条：{}",
        evidence.hit_count,
        hits_preview(&evidence.top_hits)
    );
    match decision {
        Some(ReuseDecision::Reuse) => ReuseVerdict::Allowed {
            mode: "reuse",
            exemption: "none",
            detail: format!("选择复用已有实现；{hit_note}"),
        },
        Some(ReuseDecision::New) => {
            let reason = reason.map(str::trim).filter(|r| !r.is_empty());
            let Some(reason) = reason else {
                return ReuseVerdict::Blocked {
                    code: "REUSE_REASON_REQUIRED",
                    message: format!(
                        "{hit_note}。新建必须给出 reuse_reason（为什么命中项不适合当前场景）。"
                    ),
                };
            };
            if !user_requested_new {
                return ReuseVerdict::Blocked {
                    code: "REUSE_NEW_WITHOUT_USER_REQUEST",
                    message: format!(
                        "{hit_note}。清单已有命中，默认必须复用；只有用户明确要求新造\
                         （reuse_user_request=true）才可豁免，并会记录理由：{reason}"
                    ),
                };
            }
            ReuseVerdict::Allowed {
                mode: "new",
                exemption: "user_request",
                detail: format!("用户明确要求新造，豁免复用；{hit_note}；理由：{reason}"),
            }
        }
        None => ReuseVerdict::Blocked {
            code: "REUSE_DECISION_REQUIRED",
            message: format!(
                "{hit_note}。请选择：复用（reuse_decision=reuse）或新建\
                 （reuse_decision=new + reuse_reason；用户明确要求时再加 reuse_user_request=true）。"
            ),
        },
    }
}

/// 技能被消费的两个接口面。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkillSurface {
    /// 面向模型的目录与 `skill` 工具。
    Model,
    /// 面向用户的命令/菜单。
    User,
}

/// 调用策略（四象限）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct InvocationPolicy {
    /// 模型可通过目录/工具发现并加载。
    pub model_invocable: bool,
    /// 用户可通过命令/菜单调用。
    pub user_invocable: bool,
}

impl Default for InvocationPolicy {
    /// 缺省双向可见：与「没有声明策略」时的既有行为一致，避免静默隐藏。
    fn default() -> Self {
        Self {
            model_invocable: true,
            user_invocable: true,
        }
    }
}

impl InvocationPolicy {
    pub const fn allows(self, surface: SkillSurface) -> bool {
        match surface {
            SkillSurface::Model => self.model_invocable,
            SkillSurface::User => self.user_invocable,
        }
    }

    /// 稳定的四象限标签，供日志与 UI 复用（不要在前端另造一套字符串）。
    pub const fn label(self) -> &'static str {
        match (self.model_invocable, self.user_invocable) {
            (true, true) => "model+user",
            (true, false) => "model-only",
            (false, true) => "user-only",
            (false, false) => "hidden",
        }
    }
}

/// 按接口面过滤条目。策略由调用方提供，避免把本模块耦合到具体技能类型。
pub fn filter<T, F>(items: &[T], surface: SkillSurface, policy: F) -> Vec<&T>
where
    F: Fn(&T) -> InvocationPolicy,
{
    items
        .iter()
        .filter(|item| policy(item).allows(surface))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug)]
    struct Item {
        name: &'static str,
        policy: InvocationPolicy,
    }

    fn item(name: &'static str, model: bool, user: bool) -> Item {
        Item {
            name,
            policy: InvocationPolicy {
                model_invocable: model,
                user_invocable: user,
            },
        }
    }

    #[test]
    fn four_quadrants_are_independent() {
        let cases = [
            (true, true, "model+user"),
            (true, false, "model-only"),
            (false, true, "user-only"),
            (false, false, "hidden"),
        ];
        for (model, user, label) in cases {
            let policy = InvocationPolicy {
                model_invocable: model,
                user_invocable: user,
            };
            assert_eq!(policy.allows(SkillSurface::Model), model);
            assert_eq!(policy.allows(SkillSurface::User), user);
            assert_eq!(policy.label(), label);
        }
    }

    #[test]
    fn default_policy_is_visible_on_both_surfaces() {
        let policy = InvocationPolicy::default();
        assert!(policy.allows(SkillSurface::Model));
        assert!(policy.allows(SkillSurface::User));
    }

    #[test]
    fn filter_excludes_the_other_surface() {
        let items = [
            item("both", true, true),
            item("model-only", true, false),
            item("user-only", false, true),
            item("hidden", false, false),
        ];

        let model = filter(&items, SkillSurface::Model, |i| i.policy);
        let model_names: Vec<&str> = model.iter().map(|i| i.name).collect();
        assert_eq!(model_names, vec!["both", "model-only"]);

        let user = filter(&items, SkillSurface::User, |i| i.policy);
        let user_names: Vec<&str> = user.iter().map(|i| i.name).collect();
        assert_eq!(user_names, vec!["both", "user-only"]);
    }

    #[test]
    fn hidden_skill_is_absent_everywhere() {
        let items = [item("hidden", false, false)];
        assert!(filter(&items, SkillSurface::Model, |i| i.policy).is_empty());
        assert!(filter(&items, SkillSurface::User, |i| i.policy).is_empty());
    }

    #[test]
    fn serialized_shape_is_stable() {
        let policy = InvocationPolicy {
            model_invocable: true,
            user_invocable: false,
        };
        let json = serde_json::to_value(policy).expect("策略应可序列化");
        assert_eq!(json["model_invocable"], serde_json::json!(true));
        assert_eq!(json["user_invocable"], serde_json::json!(false));
    }

    fn evidence(hit_count: usize) -> ReuseEvidence {
        ReuseEvidence {
            query: "button".to_string(),
            keywords: vec!["button".to_string()],
            hit_count,
            top_hits: if hit_count == 0 {
                Vec::new()
            } else {
                vec!["Button".to_string()]
            },
        }
    }

    #[test]
    fn ui_skills_are_classified_without_substring_false_positives() {
        for name in ["new-vue-component", "frontend-design", "web-ui-builder"] {
            assert_eq!(classify(name, "", &[]), SkillClass::UiGeneration, "{name}");
        }
        assert_eq!(
            classify("新建组件技能", "创建一个 Vue 组件", &[]),
            SkillClass::UiGeneration
        );
        assert_eq!(
            classify("build-helper", "编译辅助", &[]),
            SkillClass::Other,
            "build 里的 ui 子串不得命中"
        );
        assert_eq!(
            classify("commit", "生成 Git 提交信息", &[]),
            SkillClass::Other
        );
    }

    #[test]
    fn non_ui_skill_is_never_blocked() {
        let verdict = evaluate_reuse(SkillClass::Other, 100, None, None, None, false);
        assert_eq!(verdict, ReuseVerdict::NotRequired);
    }

    #[test]
    fn without_search_is_blocked_with_actionable_code() {
        let verdict = evaluate_reuse(SkillClass::UiGeneration, 100, None, None, None, false);
        match verdict {
            ReuseVerdict::Blocked { code, message } => {
                assert_eq!(code, "REUSE_SEARCH_REQUIRED");
                assert!(message.contains("reuse_search"));
            }
            other => panic!("应拦截未检索的 UI 技能，实际 {other:?}"),
        }
    }

    #[test]
    fn empty_search_allows_new_and_records_exemption() {
        let verdict = evaluate_reuse(
            SkillClass::UiGeneration,
            100,
            Some(&evidence(0)),
            None,
            None,
            false,
        );
        assert_eq!(
            verdict,
            ReuseVerdict::Allowed {
                mode: "new",
                exemption: "search_empty",
                detail: "检索关键词 [button] 命中 0 条，允许新建（检索已留痕）".to_string(),
            }
        );
    }

    #[test]
    fn existing_hits_require_reuse_or_explicit_user_exemption() {
        let hits = evaluate_reuse(
            SkillClass::UiGeneration,
            100,
            Some(&evidence(3)),
            None,
            None,
            false,
        );
        assert!(matches!(
            hits,
            ReuseVerdict::Blocked {
                code: "REUSE_DECISION_REQUIRED",
                ..
            }
        ));

        let reuse = evaluate_reuse(
            SkillClass::UiGeneration,
            100,
            Some(&evidence(3)),
            Some(ReuseDecision::Reuse),
            None,
            false,
        );
        assert!(matches!(
            reuse,
            ReuseVerdict::Allowed {
                mode: "reuse",
                exemption: "none",
                ..
            }
        ));

        let new_no_reason = evaluate_reuse(
            SkillClass::UiGeneration,
            100,
            Some(&evidence(3)),
            Some(ReuseDecision::New),
            None,
            true,
        );
        assert!(matches!(
            new_no_reason,
            ReuseVerdict::Blocked {
                code: "REUSE_REASON_REQUIRED",
                ..
            }
        ));

        let new_no_user = evaluate_reuse(
            SkillClass::UiGeneration,
            100,
            Some(&evidence(3)),
            Some(ReuseDecision::New),
            Some("现有 Button 不满足新交互"),
            false,
        );
        assert!(matches!(
            new_no_user,
            ReuseVerdict::Blocked {
                code: "REUSE_NEW_WITHOUT_USER_REQUEST",
                ..
            }
        ));

        let new_user = evaluate_reuse(
            SkillClass::UiGeneration,
            100,
            Some(&evidence(3)),
            Some(ReuseDecision::New),
            Some("用户要求做一套全新视觉"),
            true,
        );
        assert!(matches!(
            new_user,
            ReuseVerdict::Allowed {
                mode: "new",
                exemption: "user_request",
                ..
            }
        ));
    }

    #[test]
    fn empty_catalog_is_an_explicit_exemption_with_trace() {
        let verdict = evaluate_reuse(SkillClass::UiGeneration, 0, None, None, None, false);
        assert!(matches!(
            verdict,
            ReuseVerdict::Allowed {
                exemption: "catalog_empty",
                ..
            }
        ));
    }
}
