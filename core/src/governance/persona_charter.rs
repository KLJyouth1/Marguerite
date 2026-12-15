//! 主智能体章程（MasterCharter）加载接口。
//!
//! 从 `docs/persona/master-charter.yaml` 读取原则、决策规则、禁止项与语言规则。
//! 该文件由另一条工作线从真实会话蒸馏生成，是**事实源**：加载侧适配它的 schema，
//! 不要求 YAML 迁就代码。
//!
//! 当前适配的真实结构：
//! - `principles[]`：`id` / `name` / `statement` / `operational_meaning` / `evidence`
//! - `decision_rules[]`：`id` / `condition` / `action` / `rationale`
//! - `forbidden[]`：`id` / `rule` / `because`
//! - `language_style.rules[]`：`id` / `rule`
//! - `workmanship_standard[]`：`id` / `text`（作品标准，可测指标 + 检查点）
//!
//! 降级边界：
//! - 文件缺失 / 读取失败 → 内置默认章程 + 可读 `load_note`；
//! - 文件存在但字段结构损坏（例如 `principles` 不是数组、条目缺少可用内容）
//!   → 同样降级，但 `load_note` 必须写明字段、条目序号与原因，绝不静默吞掉。
//!
//! 文档口径：只承诺「最大努力 + 明确边界 + 必定可解释的失败」，不承诺完美。

use std::path::{Path, PathBuf};

use serde_yaml::{Mapping, Value};

/// 章程相对路径（相对工作区根）。
pub const CHARTER_RELATIVE_PATH: &str = "docs/persona/master-charter.yaml";

/// 章程来源。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CharterSource {
    /// 从文件加载
    File { path: String },
    /// 从 YAML 文本直接解析
    Inline,
    /// 文件缺失或不可用，使用内置默认章程
    DefaultFallback,
}

impl CharterSource {
    /// 线格式名称。
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::File { .. } => "file",
            Self::Inline => "inline",
            Self::DefaultFallback => "default_fallback",
        }
    }
}

/// 一条原则或禁止项。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CharterItem {
    pub id: String,
    pub text: String,
}

/// 一条决策规则（`decision_rules[]`）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecisionRule {
    pub id: String,
    pub condition: String,
    pub action: String,
    pub rationale: String,
}

/// 一条语言规则（`language_style.rules[]`）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LanguageRule {
    pub id: String,
    pub rule: String,
}

/// 宪章参与决策后的动作。`Proceed` 表示不干预既有链路。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CharterAction {
    Proceed,
    RequireSpecification,
    RequireRollback,
}

/// 一次可判定的宪章裁决。只有 P10 / P15 能产生硬分支。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CharterDecision {
    pub action: CharterAction,
    pub rule_id: Option<String>,
    pub principle_text: Option<String>,
    pub reason: Option<String>,
}

impl CharterDecision {
    pub fn proceed() -> Self {
        Self {
            action: CharterAction::Proceed,
            rule_id: None,
            principle_text: None,
            reason: None,
        }
    }

    pub fn is_proceed(&self) -> bool {
        self.action == CharterAction::Proceed
    }
}

/// 加载后的主智能体章程。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MasterCharter {
    pub version: String,
    pub principles: Vec<CharterItem>,
    pub decision_rules: Vec<DecisionRule>,
    /// YAML 中的 `forbidden` / `prohibitions` 条目
    pub prohibitions: Vec<CharterItem>,
    pub language_rules: Vec<LanguageRule>,
    /// YAML 中的 `workmanship_standard[]`（作品标准）
    pub workmanship: Vec<CharterItem>,
    pub source: CharterSource,
    /// 降级时的说明（缺文件 / 字段损坏等）
    pub load_note: Option<String>,
}

impl Default for MasterCharter {
    fn default() -> Self {
        Self::default_charter()
    }
}

impl MasterCharter {
    /// 内置默认章程（文件不可用时的降级目标）。
    pub fn default_charter() -> Self {
        Self {
            version: "builtin-v1".to_string(),
            principles: vec![
                CharterItem {
                    id: "p-1".into(),
                    text: "不静默失败：任何失败都必须带原因、影响范围与下一步".into(),
                },
                CharterItem {
                    id: "p-2".into(),
                    text: "不假装完成：没有可核验证据时不得声称成功".into(),
                },
                CharterItem {
                    id: "p-3".into(),
                    text: "证据优先：测试输出、命令退出码、截图、哈希优先于自然语言叙述".into(),
                },
                CharterItem {
                    id: "p-4".into(),
                    text: "明确边界：只承诺最大努力与可解释的失败，不承诺完美".into(),
                },
                CharterItem {
                    id: "p-5".into(),
                    text: "可降级：三次同策略失败后必须换策略，最终交付部分成果 + 缺口 + 下一步"
                        .into(),
                },
            ],
            decision_rules: Vec::new(),
            prohibitions: vec![
                CharterItem {
                    id: "x-1".into(),
                    text: "禁止把「执行跑完」推断为「任务成功」".into(),
                },
                CharterItem {
                    id: "x-2".into(),
                    text: "禁止同一手段连续第四次重试".into(),
                },
                CharterItem {
                    id: "x-3".into(),
                    text: "禁止隐藏缺口，或把未验证项写成已验证".into(),
                },
                CharterItem {
                    id: "x-4".into(),
                    text: "禁止在审批被拒后绕过审批继续执行".into(),
                },
            ],
            language_rules: Vec::new(),
            workmanship: Vec::new(),
            source: CharterSource::DefaultFallback,
            load_note: None,
        }
    }

    /// 从工作区加载 `<workspace>/docs/persona/master-charter.yaml`。
    pub fn load(workspace: &Path) -> Self {
        let path = workspace.join(CHARTER_RELATIVE_PATH);
        Self::load_from_path(&path)
    }

    /// 从指定路径加载；任何失败都降级为默认章程，并留下可读原因。
    pub fn load_from_path(path: &Path) -> Self {
        match std::fs::read_to_string(path) {
            Ok(text) => match Self::from_yaml_str(&text) {
                Ok(mut charter) => {
                    charter.source = CharterSource::File {
                        path: path.display().to_string(),
                    };
                    charter
                }
                Err(error) => Self::fallback_with_note(format!(
                    "章程文件存在但解析失败（{error}），已使用内置默认策略: {}",
                    path.display()
                )),
            },
            Err(error) => Self::fallback_with_note(format!(
                "未找到可用章程 {}（{error}），已使用内置默认策略",
                path.display()
            )),
        }
    }

    /// 从 YAML 文本解析（适配真实 schema，并保留常见别名）。
    pub fn from_yaml_str(yaml: &str) -> Result<Self, CharterError> {
        let parsed: Value =
            serde_yaml::from_str(yaml).map_err(|e| CharterError::Parse(e.to_string()))?;
        let root = parsed
            .as_mapping()
            .ok_or_else(|| CharterError::Parse("章程顶层必须是映射".to_string()))?;
        let scope = lookup(
            root,
            &["charter", "master_charter", "master-charter", "persona"],
        )
        .and_then(Value::as_mapping)
        .unwrap_or(root);

        let version =
            string_field(scope, &["version", "版本"]).unwrap_or_else(|| "external".to_string());

        let principles = match lookup(scope, &["principles", "principle", "原则"]) {
            Some(value) => parse_charter_items(
                value,
                "principles",
                "P",
                &[
                    "statement",
                    "name",
                    "text",
                    "content",
                    "description",
                    "principle",
                    "title",
                    "内容",
                    "描述",
                    "原则",
                ],
            )?,
            None => Vec::new(),
        };

        let decision_rules = match lookup(scope, &["decision_rules", "decision-rule", "决策规则"])
        {
            Some(value) => parse_decision_rules(value)?,
            None => Vec::new(),
        };

        let prohibitions = match lookup(
            scope,
            &[
                "prohibitions",
                "prohibition",
                "forbidden",
                "forbidden_items",
                "禁止",
                "禁止项",
            ],
        ) {
            Some(value) => parse_charter_items(
                value,
                "forbidden",
                "F",
                &[
                    "rule",
                    "text",
                    "content",
                    "description",
                    "规定",
                    "规则",
                    "内容",
                    "描述",
                ],
            )?,
            None => Vec::new(),
        };

        let language_rules = parse_language_rules_from_scope(scope)?;

        let workmanship = match lookup(scope, &["workmanship_standard", "workmanship", "作品标准"])
        {
            Some(value) => parse_charter_items(
                value,
                "workmanship_standard",
                "W",
                &["text", "rule", "metric", "内容", "描述", "标准"],
            )?,
            None => Vec::new(),
        };

        if principles.is_empty()
            && decision_rules.is_empty()
            && prohibitions.is_empty()
            && language_rules.is_empty()
            && workmanship.is_empty()
        {
            return Err(CharterError::Empty);
        }
        Ok(Self {
            version,
            principles,
            decision_rules,
            prohibitions,
            language_rules,
            workmanship,
            source: CharterSource::Inline,
            load_note: None,
        })
    }

    /// 是否走了默认降级。
    pub fn is_default_fallback(&self) -> bool {
        self.source == CharterSource::DefaultFallback
    }

    /// 按 id 查原则。
    pub fn principle(&self, id: &str) -> Option<&CharterItem> {
        self.principles.iter().find(|item| item.id == id)
    }

    /// 按 id 查禁止项。
    pub fn prohibition(&self, id: &str) -> Option<&CharterItem> {
        self.prohibitions.iter().find(|item| item.id == id)
    }

    /// 对请求做确定性裁决。`destructive` 由编排器现有的 C1 判定提供，避免两套危险词表漂移。
    pub fn decide(&self, text: &str, destructive: bool) -> CharterDecision {
        if destructive && !has_rollback_path(text) {
            if let Some(rule) = self.principle("P15") {
                return CharterDecision {
                    action: CharterAction::RequireRollback,
                    rule_id: Some(rule.id.clone()),
                    principle_text: Some(rule.text.clone()),
                    reason: Some("破坏性请求未提供备份/快照位置与恢复路径".to_string()),
                };
            }
        }
        if is_implementation_request(text) && !has_acceptance_spec(text) {
            if let Some(rule) = self.principle("P10") {
                return CharterDecision {
                    action: CharterAction::RequireSpecification,
                    rule_id: Some(rule.id.clone()),
                    principle_text: Some(rule.text.clone()),
                    reason: Some("实现型请求未声明截图、度量或真实产出物等验收方式".to_string()),
                };
            }
        }
        CharterDecision::proceed()
    }

    /// 硬分支的用户可见输出。返回 `None` 时必须走原有执行路径。
    pub fn intervention_text(&self, decision: &CharterDecision, request: &str) -> Option<String> {
        let principle = decision.principle_text.as_deref()?;
        let rule_id = decision.rule_id.as_deref()?;
        let reason = decision.reason.as_deref()?;
        let request = clip_chars(request, 240);
        let body = match decision.action {
            CharterAction::RequireSpecification => format!(
                "【{rule_id} 规格先行｜未进入实现】\n{principle}\n\n请求：{request}\n判定：{reason}\n\n\
                 先确认规格草案：\n1. 目标：{request}\n2. 验收：请指定至少一项（截图 / 度量 / 真实产出物）。\n\
                 3. 证据：请指定可复跑命令、截图路径或产物回读方式。\n\n\
                 补充验收点前，不调用模型、编码或写文件工具。"
            ),
            CharterAction::RequireRollback => format!(
                "【{rule_id} 可逆优先｜已拦截破坏性操作】\n{principle}\n\n请求：{request}\n判定：{reason}\n\n\
                 未执行删除、覆盖或清理操作，也未进入自动编排。继续前请提供：\n\
                 1. 备份或快照的真实位置；\n2. 恢复命令或恢复步骤；\n3. 恢复后的验证方式。"
            ),
            CharterAction::Proceed => return None,
        };
        Some(body)
    }

    /// 仅供模型阅读的提示段；不包含 P10/P15 等已经走硬分支的条目。
    /// 默认降级章程不注入，避免无文件时改变既有模型输入。
    pub fn prompt_guidance(&self) -> Option<String> {
        if self.is_default_fallback()
            || (self.prohibitions.is_empty() && self.language_rules.is_empty())
        {
            return None;
        }
        let mut out = String::from(
            "【主智能体宪章｜提示性约束，非硬门禁】\n以下条目只约束表达与风险提示，不得据此声称已执行或已验证。",
        );
        if !self.language_rules.is_empty() {
            out.push_str("\n\n表达规则（仅提示）：");
            for rule in &self.language_rules {
                out.push_str(&format!("\n- {} {}", rule.id, rule.rule));
            }
        }
        if !self.prohibitions.is_empty() {
            out.push_str("\n\n禁止项（仅提示，独立安全门禁另行判定）：");
            for rule in &self.prohibitions {
                out.push_str(&format!("\n- {} {}", rule.id, rule.text));
            }
        }
        Some(out)
    }

    fn fallback_with_note(note: String) -> Self {
        let mut charter = Self::default_charter();
        charter.load_note = Some(note);
        charter
    }
}

fn contains_any(lower: &str, needles: &[&str]) -> bool {
    needles.iter().any(|needle| lower.contains(needle))
}

fn is_implementation_request(text: &str) -> bool {
    let lower = text.to_lowercase();
    if contains_any(
        &lower,
        &[
            "只出方案",
            "只做计划",
            "只写方案",
            "仅设计",
            "不要实现",
            "先别实现",
            "不写代码",
            "plan only",
            "no code",
        ],
    ) {
        return false;
    }
    contains_any(
        &lower,
        &[
            "实现",
            "开发",
            "修改",
            "改造",
            "新增",
            "编写",
            "构建",
            "修复",
            "优化",
            "落地",
            "升级",
            "做一个",
            "做一套",
            "implement",
            "build",
            "create",
            "write",
            "fix",
            "refactor",
            "add ",
        ],
    )
}

fn has_acceptance_spec(text: &str) -> bool {
    let lower = text.to_lowercase();
    contains_any(
        &lower,
        &[
            "验收",
            "完成标准",
            "通过条件",
            "判据",
            "度量",
            "指标",
            "基线",
            "baseline",
            "截图",
            "screenshot",
            "测试",
            "test",
            "单测",
            "集成测试",
            "产出物",
            "真实产出",
            "deliverable",
            "acceptance",
            "target_path",
            "目标文件",
            "回读",
            "复跑命令",
        ],
    )
}

fn has_rollback_path(text: &str) -> bool {
    let lower = text.to_lowercase();
    if contains_any(
        &lower,
        &[
            "没有备份",
            "无备份",
            "不提供备份",
            "不要备份",
            "无需备份",
            "不可回滚",
            "无回滚",
            "不可逆",
        ],
    ) {
        return false;
    }
    contains_any(
        &lower,
        &[
            "回滚",
            "rollback",
            "备份",
            "backup",
            "快照",
            "snapshot",
            "恢复点",
            "还原点",
            "checkpoint",
            "恢复命令",
            "恢复步骤",
            "可逆",
        ],
    )
}

fn clip_chars(text: &str, max: usize) -> String {
    let mut out: String = text.chars().take(max).collect();
    if text.chars().count() > max {
        out.push('…');
    }
    out
}

/// 章程加载 / 解析错误。
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CharterError {
    #[error("章程 YAML 解析失败: {0}")]
    Parse(String),
    #[error("章程没有原则、决策规则、禁止项、语言规则或作品标准，无法作为策略依据")]
    Empty,
    #[error("章程字段 `{field}` 结构非法：{reason}")]
    InvalidField { field: String, reason: String },
    #[error("章程字段 `{field}` 第 {index} 项损坏：{reason}")]
    InvalidItem {
        field: String,
        index: usize,
        reason: String,
    },
}

impl CharterError {
    fn invalid_field(field: &str, reason: impl Into<String>) -> Self {
        Self::InvalidField {
            field: field.to_string(),
            reason: reason.into(),
        }
    }

    fn invalid_item(field: &str, index: usize, reason: impl Into<String>) -> Self {
        Self::InvalidItem {
            field: field.to_string(),
            index,
            reason: reason.into(),
        }
    }
}

fn lookup<'a>(map: &'a Mapping, keys: &[&str]) -> Option<&'a Value> {
    map.iter().find_map(|(key, value)| {
        let key = key.as_str()?;
        keys.contains(&key).then_some(value)
    })
}

fn string_field(map: &Mapping, keys: &[&str]) -> Option<String> {
    lookup(map, keys).and_then(|value| match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    })
}

fn non_empty_string_field(map: &Mapping, keys: &[&str]) -> Option<String> {
    string_field(map, keys)
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

/// 解析原则 / 禁止项：数组条目可为字符串或映射；映射值可为 id → 文本。
fn parse_charter_items(
    value: &Value,
    field: &str,
    prefix: &str,
    text_keys: &[&str],
) -> Result<Vec<CharterItem>, CharterError> {
    if let Some(items) = value.as_sequence() {
        let mut collected = Vec::with_capacity(items.len());
        for (index, item) in items.iter().enumerate() {
            let parsed = match item {
                Value::String(text) => {
                    let text = text.trim();
                    if text.is_empty() {
                        return Err(CharterError::invalid_item(field, index + 1, "文本为空"));
                    }
                    CharterItem {
                        id: format!("{prefix}-{}", index + 1),
                        text: text.to_string(),
                    }
                }
                Value::Mapping(map) => {
                    let id = non_empty_string_field(map, &["id", "key", "name", "编号"])
                        .unwrap_or_else(|| format!("{prefix}-{}", index + 1));
                    let text = non_empty_string_field(map, text_keys).ok_or_else(|| {
                        CharterError::invalid_item(
                            field,
                            index + 1,
                            "缺少可用内容字段（如 statement / rule / text）",
                        )
                    })?;
                    CharterItem { id, text }
                }
                _ => {
                    return Err(CharterError::invalid_item(
                        field,
                        index + 1,
                        "条目必须是字符串或映射",
                    ))
                }
            };
            collected.push(parsed);
        }
        return Ok(collected);
    }
    if let Some(map) = value.as_mapping() {
        let mut collected = Vec::with_capacity(map.len());
        for (index, (key, value)) in map.iter().enumerate() {
            let id = key
                .as_str()
                .filter(|id| !id.trim().is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| format!("{prefix}-{}", index + 1));
            let text = value
                .as_str()
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .ok_or_else(|| {
                    CharterError::invalid_item(field, index + 1, "映射值必须是非空字符串")
                })?;
            collected.push(CharterItem {
                id,
                text: text.to_string(),
            });
        }
        return Ok(collected);
    }
    Err(CharterError::invalid_field(field, "必须是数组或映射"))
}

fn parse_decision_rules(value: &Value) -> Result<Vec<DecisionRule>, CharterError> {
    let items = value
        .as_sequence()
        .ok_or_else(|| CharterError::invalid_field("decision_rules", "必须是数组"))?;
    let mut collected = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        let map = item.as_mapping().ok_or_else(|| {
            CharterError::invalid_item("decision_rules", index + 1, "条目必须是映射")
        })?;
        let id = non_empty_string_field(map, &["id", "key", "name", "编号"])
            .unwrap_or_else(|| format!("D{}", index + 1));
        let condition =
            non_empty_string_field(map, &["condition", "when", "trigger", "触发", "场景"])
                .ok_or_else(|| {
                    CharterError::invalid_item("decision_rules", index + 1, "缺少 condition")
                })?;
        let action = non_empty_string_field(map, &["action", "then", "do", "动作", "做法"])
            .ok_or_else(|| {
                CharterError::invalid_item("decision_rules", index + 1, "缺少 action")
            })?;
        let rationale =
            string_field(map, &["rationale", "reason", "because", "理由"]).unwrap_or_default();
        collected.push(DecisionRule {
            id,
            condition,
            action,
            rationale,
        });
    }
    Ok(collected)
}

fn parse_language_rules_from_scope(scope: &Mapping) -> Result<Vec<LanguageRule>, CharterError> {
    if let Some(value) = lookup(scope, &["language_rules", "language_rule", "语言规则"]) {
        return parse_language_rules(value, "language_rules");
    }
    let Some(style) = lookup(scope, &["language_style", "language", "语言风格"]) else {
        return Ok(Vec::new());
    };
    if style.is_sequence() {
        return parse_language_rules(style, "language_style");
    }
    let style = style
        .as_mapping()
        .ok_or_else(|| CharterError::invalid_field("language_style", "必须是映射或数组"))?;
    let rules = lookup(style, &["rules", "language_rules", "规则"])
        .ok_or_else(|| CharterError::invalid_field("language_style", "缺少 rules 数组"))?;
    parse_language_rules(rules, "language_style.rules")
}

fn parse_language_rules(value: &Value, field: &str) -> Result<Vec<LanguageRule>, CharterError> {
    if let Some(items) = value.as_sequence() {
        let mut collected = Vec::with_capacity(items.len());
        for (index, item) in items.iter().enumerate() {
            let parsed = match item {
                Value::String(rule) => {
                    let rule = rule.trim();
                    if rule.is_empty() {
                        return Err(CharterError::invalid_item(field, index + 1, "文本为空"));
                    }
                    LanguageRule {
                        id: format!("L{}", index + 1),
                        rule: rule.to_string(),
                    }
                }
                Value::Mapping(map) => {
                    let id = non_empty_string_field(map, &["id", "key", "name", "编号"])
                        .unwrap_or_else(|| format!("L{}", index + 1));
                    let rule = non_empty_string_field(
                        map,
                        &[
                            "rule",
                            "text",
                            "content",
                            "description",
                            "规则",
                            "内容",
                            "描述",
                        ],
                    )
                    .ok_or_else(|| {
                        CharterError::invalid_item(
                            field,
                            index + 1,
                            "缺少可用规则字段（如 rule / text）",
                        )
                    })?;
                    LanguageRule { id, rule }
                }
                _ => {
                    return Err(CharterError::invalid_item(
                        field,
                        index + 1,
                        "条目必须是字符串或映射",
                    ))
                }
            };
            collected.push(parsed);
        }
        return Ok(collected);
    }
    if let Some(map) = value.as_mapping() {
        let mut collected = Vec::with_capacity(map.len());
        for (index, (key, value)) in map.iter().enumerate() {
            let id = key
                .as_str()
                .filter(|id| !id.trim().is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| format!("L{}", index + 1));
            let rule = value
                .as_str()
                .map(str::trim)
                .filter(|rule| !rule.is_empty())
                .ok_or_else(|| {
                    CharterError::invalid_item(field, index + 1, "映射值必须是非空字符串")
                })?;
            collected.push(LanguageRule {
                id,
                rule: rule.to_string(),
            });
        }
        return Ok(collected);
    }
    Err(CharterError::invalid_field(field, "必须是数组或映射"))
}

/// 便捷构造：从工作区根目录解析绝对章程路径。
pub fn charter_path(workspace: &Path) -> PathBuf {
    workspace.join(CHARTER_RELATIVE_PATH)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo_charter_path() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join(CHARTER_RELATIVE_PATH)
    }

    #[test]
    fn missing_file_falls_back_to_default_charter() {
        let workspace = Path::new("definitely-not-a-real-workspace-for-charter-test");
        let charter = MasterCharter::load(workspace);
        assert!(charter.is_default_fallback());
        assert!(!charter.principles.is_empty());
        assert!(!charter.prohibitions.is_empty());
        assert!(charter.load_note.is_some());
    }

    #[test]
    fn real_master_charter_parses_expected_counts() {
        let path = repo_charter_path();
        assert!(
            path.exists(),
            "缺少事实源章程: {}（该文件必须与代码一同提交）",
            path.display()
        );
        let charter = MasterCharter::load_from_path(&path);
        assert!(
            !charter.is_default_fallback(),
            "真实章程不应降级: {:?}",
            charter.load_note
        );
        assert!(charter.load_note.is_none());
        assert!(matches!(charter.source, CharterSource::File { .. }));
        assert_eq!(charter.version, "1.0");
        assert!(
            charter.principles.len() >= 9,
            "principles 不得少于 9 条，实际 {}",
            charter.principles.len()
        );
        assert!(
            charter.decision_rules.len() >= 14,
            "decision_rules 不得少于 14 条，实际 {}",
            charter.decision_rules.len()
        );
        assert!(
            charter.prohibitions.len() >= 8,
            "forbidden 不得少于 8 条，实际 {}",
            charter.prohibitions.len()
        );
        assert!(
            charter.language_rules.len() >= 5,
            "language_style.rules 不得少于 5 条，实际 {}",
            charter.language_rules.len()
        );
        assert!(
            charter.workmanship.len() >= 4,
            "workmanship_standard 不得少于 4 条，实际 {}",
            charter.workmanship.len()
        );
        assert_eq!(charter.principles[0].id, "P1");
        assert_eq!(charter.decision_rules[0].id, "D1");
        assert_eq!(charter.prohibitions[0].id, "F1");
        assert_eq!(charter.language_rules[0].id, "L1");
        assert_eq!(charter.workmanship[0].id, "W1");
        assert!(
            charter.principle("P10").is_some(),
            "缺少 P10 先定义好再动手"
        );
        assert!(charter.principle("P15").is_some(), "缺少 P15 可逆优先");
        assert!(
            charter.decision_rules.iter().any(|rule| rule.id == "D15"),
            "缺少 D15 实测口径"
        );
        assert!(charter.prohibition("F9").is_some(), "缺少 F9 能力宣称红线");
        assert!(
            charter.language_rules.iter().any(|rule| rule.id == "L6"),
            "缺少 L6 先结论后证据"
        );
        assert!(
            charter
                .workmanship
                .iter()
                .any(|item| item.text.contains("对比度")),
            "作品标准缺少对比度条款"
        );
        assert!(charter.principles[0].text.contains("证据本位"));
        assert!(!charter.decision_rules[0].condition.is_empty());
        assert!(!charter.decision_rules[0].action.is_empty());
        assert!(charter.prohibitions[0].text.contains("不得编造"));
        println!(
            "MASTER_CHARTER_OK version={} principles={} decision_rules={} forbidden={} language_rules={} workmanship={} fallback={}",
            charter.version,
            charter.principles.len(),
            charter.decision_rules.len(),
            charter.prohibitions.len(),
            charter.language_rules.len(),
            charter.workmanship.len(),
            charter.is_default_fallback()
        );
    }

    #[test]
    fn workmanship_standard_parses_id_and_text() {
        let yaml = r#"
workmanship_standard:
  - id: W1
    text: 对比度阈值：正文/卡片 ≥4.5:1
"#;
        let charter = MasterCharter::from_yaml_str(yaml).expect("workmanship should parse");
        assert_eq!(charter.workmanship.len(), 1);
        assert_eq!(charter.workmanship[0].id, "W1");
        assert!(charter.workmanship[0].text.contains("对比度"));
    }

    #[test]
    fn p10_and_p15_decisions_have_explicit_proceed_controls() {
        let charter = MasterCharter::load_from_path(&repo_charter_path());
        let p10 = charter.decide("实现一个登录页", false);
        assert_eq!(p10.action, CharterAction::RequireSpecification);
        assert!(charter.intervention_text(&p10, "实现一个登录页").is_some());
        assert!(charter
            .decide("实现登录功能并编写单元测试，验收 cargo test 全绿", false)
            .is_proceed());

        let p15 = charter.decide("执行 rm -rf /tmp/project 然后重建", true);
        assert_eq!(p15.action, CharterAction::RequireRollback);
        assert_eq!(
            charter
                .decide("不可逆地执行 rm -rf /tmp/project", true)
                .action,
            CharterAction::RequireRollback,
            "“不可逆”不得被误判为已有回滚路径"
        );
        assert!(charter
            .decide(
                "先备份到 E:\\temp\\project.bak，再执行 rm -rf /tmp/project",
                true
            )
            .is_proceed());

        // 对照组没有 P10/P15，同一输入不得产生硬分支。
        let control = MasterCharter::default_charter();
        assert!(control.decide("实现一个登录页", false).is_proceed());
        assert!(control
            .decide("执行 rm -rf /tmp/project 然后重建", true)
            .is_proceed());
    }

    #[test]
    fn prompt_guidance_is_explicitly_prompt_only_and_excludes_hard_gates() {
        let charter = MasterCharter::load_from_path(&repo_charter_path());
        let guidance = charter.prompt_guidance().expect("真实宪章应有提示段");
        assert!(guidance.contains("提示性约束，非硬门禁"));
        assert!(guidance.contains("L6"));
        assert!(guidance.contains("F9"));
        assert!(!guidance.contains("P10 先定义好再动手"));
        assert!(!guidance.contains("P15 可逆优先"));
        assert!(MasterCharter::default_charter().prompt_guidance().is_none());
    }

    #[test]
    fn damaged_field_yields_readable_fallback_note() {
        let path = std::env::temp_dir().join(format!(
            "marguerite-charter-damaged-{}.yaml",
            std::process::id()
        ));
        std::fs::write(&path, "version: \"1.0\"\nprinciples: \"not-a-list\"\n")
            .expect("damaged charter should be written");
        let charter = MasterCharter::load_from_path(&path);
        assert!(charter.is_default_fallback());
        let note = charter.load_note.as_deref().unwrap_or("");
        assert!(note.contains("解析失败"), "note 应说明解析失败: {note}");
        assert!(note.contains("principles"), "note 应指出字段: {note}");
        assert!(
            note.contains("必须是数组或映射"),
            "note 应说明具体原因: {note}"
        );
        println!("DAMAGED_CHARTER_NOTE={note}");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn damaged_item_yields_index_and_reason() {
        let path = std::env::temp_dir().join(format!(
            "marguerite-charter-damaged-item-{}.yaml",
            std::process::id()
        ));
        std::fs::write(&path, "principles:\n  - id: \"P1\"\n")
            .expect("damaged item charter should be written");
        let charter = MasterCharter::load_from_path(&path);
        assert!(charter.is_default_fallback());
        let note = charter.load_note.as_deref().unwrap_or("");
        assert!(note.contains("第 1 项"), "note 应指出条目序号: {note}");
        assert!(
            note.contains("缺少可用内容字段"),
            "note 应说明具体原因: {note}"
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn tolerant_yaml_parses_multiple_key_spellings() {
        let yaml = r#"
version: 2
原则:
  - id: p1
    text: 不静默失败
forbidden:
  - 禁止无证据声称完成
"#;
        let charter = MasterCharter::from_yaml_str(yaml).expect("charter should parse");
        assert_eq!(charter.version, "2");
        assert_eq!(charter.principles.len(), 1);
        assert_eq!(charter.principles[0].id, "p1");
        assert_eq!(charter.prohibitions.len(), 1);
        assert!(charter.prohibitions[0].text.contains("禁止无证据"));
    }

    #[test]
    fn mapping_form_is_supported() {
        let yaml = r#"
principles:
  p1: 不静默失败
  p2: 不假装完成
"#;
        let charter = MasterCharter::from_yaml_str(yaml).expect("charter should parse");
        assert_eq!(charter.principles.len(), 2);
        assert_eq!(charter.principles[0].id, "p1");
        assert_eq!(charter.principles[1].text, "不假装完成");
    }

    #[test]
    fn language_rules_support_real_nested_schema_and_aliases() {
        let yaml = r#"
language_style:
  default_language: zh-Hans
  rules:
    - id: L1
      rule: 默认简体中文
    - 结尾给进度
"#;
        let charter = MasterCharter::from_yaml_str(yaml).expect("charter should parse");
        assert_eq!(charter.language_rules.len(), 2);
        assert_eq!(charter.language_rules[0].id, "L1");
        assert_eq!(charter.language_rules[1].id, "L2");
    }

    #[test]
    fn empty_yaml_is_rejected() {
        let yaml = "version: 3\nprinciples: []\nprohibitions: []\n";
        assert!(matches!(
            MasterCharter::from_yaml_str(yaml),
            Err(CharterError::Empty)
        ));
    }

    #[test]
    fn file_load_sets_source_and_version() {
        let path =
            std::env::temp_dir().join(format!("marguerite-charter-{}.yaml", std::process::id()));
        std::fs::write(
            &path,
            "version: 7\nprinciples:\n  - id: p1\n    text: 不静默失败\nprohibitions:\n  - 禁止假装完成\n",
        )
        .expect("temp charter should be written");
        let charter = MasterCharter::load_from_path(&path);
        assert!(matches!(charter.source, CharterSource::File { .. }));
        assert_eq!(charter.version, "7");
        assert_eq!(charter.principles[0].id, "p1");
        let _ = std::fs::remove_file(&path);
    }
}
