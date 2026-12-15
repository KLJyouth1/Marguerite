//! DSH persona 组合渲染移植（上游 persona 包语义）
//!
//! - 组合式部署段落：有序 `PersonaSection` 拼接；带 `complete` 标记的段**阻断**
//!   其后所有段的追加（对齐上游「complete 阻断后续 prompt 追加」）；
//! - 模板解析：`{{model}}` / `{{cwd}}` 在渲染时替换；未知变量**原样保留**，
//!   不再静默替换为空串（旧行为会让人设"少一段"且无从排查）。
//!   写入侧必须用 [`validate_template_vars`] 显式拒绝拼错的变量名。
//!
//! 纯逻辑、离线可测；与红线 #1（仅追加、不重写历史）兼容——本层只渲染
//! 静态前缀文本，不触碰会话历史。

use std::collections::BTreeMap;

pub mod dynamic;
#[cfg(test)]
mod love_cases;

/// 人设组合的一个段落。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersonaSection {
    /// 段标识（诊断用）
    pub id: String,
    /// 段落文本
    pub content: String,
    /// complete 标记：true = 本段之后的所有段被阻断（不追加）
    pub complete: bool,
}

impl PersonaSection {
    pub fn new(id: &str, content: &str) -> Self {
        Self {
            id: id.to_string(),
            content: content.to_string(),
            complete: false,
        }
    }
}

/// 段内 complete 标记行（出现在任一段的独立行时：剥除标记、该段 complete=true，
/// 其后各段全部阻断——对齐上游 persona `complete` 语义）。
pub const COMPLETE_MARKER: &str = "<!--persona-complete-->";

/// 把原始段文本拆成 (content, complete)：含独立 `COMPLETE_MARKER` 行时剥除并置 complete。
pub fn strip_complete_marker(content: &str) -> (String, bool) {
    let lines: Vec<&str> = content.lines().collect();
    let complete = lines.iter().any(|l| l.trim() == COMPLETE_MARKER);
    if !complete {
        return (content.to_string(), false);
    }
    let stripped: Vec<&str> = lines
        .iter()
        .filter(|l| l.trim() != COMPLETE_MARKER)
        .copied()
        .collect();
    (stripped.join("\n"), true)
}

/// 渲染有序段：依序拼接；遇 `complete` 段后阻断后续段；
/// 每段文本先过 [`resolve_template`] 模板解析。
pub fn render_sections(sections: &[PersonaSection], vars: &BTreeMap<String, String>) -> String {
    let mut out: Vec<String> = Vec::new();
    for section in sections {
        let text = resolve_template(&section.content, vars);
        if !text.trim().is_empty() {
            out.push(text);
        }
        if section.complete {
            break;
        }
    }
    out.join("\n")
}

/// 人设模板允许的变量名（与对话注入侧提供的变量一致）。
///
/// 注入侧目前只提供 `model` 与 `cwd`；新增变量必须同时改这里与注入侧，
/// 否则写入校验与渲染会各说各话。
pub const PERSONA_TEMPLATE_VARS: &[&str] = &["model", "cwd"];

/// 模板变量错误：变量名不在允许集合内。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateError {
    /// 出错的变量名（已 trim）
    pub variable: String,
    /// 允许的变量名
    pub allowed: Vec<String>,
}

impl TemplateError {
    fn new(variable: &str, allowed: Vec<String>) -> Self {
        Self {
            variable: variable.to_string(),
            allowed,
        }
    }

    /// `{{name}}` 形式的原始占位符，用于错误信息与诊断。
    pub fn token(&self) -> String {
        ["{{", self.variable.as_str(), "}}"].concat()
    }
}

impl std::fmt::Display for TemplateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let allowed = if self.allowed.is_empty() {
            "无".to_string()
        } else {
            self.allowed.join("、")
        };
        write!(
            f,
            "模板变量 {} 未定义（可用：{}）。未知变量不会被静默替换为空串，请修正拼写。",
            self.token(),
            allowed
        )
    }
}

impl std::error::Error for TemplateError {}

/// `{{name}}` 模板解析（无损版）：命中变量表替换其值，未知变量**原样保留**。
///
/// 该函数保持 `String` 返回值，仅为兼容唯一的历史调用点；新代码应使用
/// [`resolve_template_checked`]。原样保留而非替换为空串，是为了让"变量名写错"
/// 变成可见的 `{{modle}}`，而不是让整段人设静默消失。
pub fn resolve_template(text: &str, vars: &BTreeMap<String, String>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        match after.find("}}") {
            Some(end) => {
                let name = after[..end].trim();
                match vars.get(name) {
                    Some(value) => out.push_str(value),
                    None => out.push_str(&["{{", name, "}}"].concat()),
                }
                rest = &after[end + 2..];
            }
            None => {
                // 未闭合：原样保留，结束解析（与上游语义一致，不视为变量）
                out.push_str(&rest[start..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

/// `{{name}}` 模板解析（严格版）：未知变量返回 [`TemplateError`]，不产出半截文本。
pub fn resolve_template_checked(
    text: &str,
    vars: &BTreeMap<String, String>,
) -> Result<String, TemplateError> {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        match after.find("}}") {
            Some(end) => {
                let name = after[..end].trim();
                let Some(value) = vars.get(name) else {
                    return Err(TemplateError::new(name, vars.keys().cloned().collect()));
                };
                out.push_str(value);
                rest = &after[end + 2..];
            }
            None => {
                out.push_str(&rest[start..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    Ok(out)
}

/// 写入侧校验：文本中出现的每个 `{{name}}` 都必须在 `allowed` 内。
///
/// 只校验闭合的占位符；未闭合的 `{{` 按字面量处理（与渲染一致），
/// 否则正文里的代码示例会被误判。
pub fn validate_template_vars(text: &str, allowed: &[&str]) -> Result<(), TemplateError> {
    let mut rest = text;
    while let Some(start) = rest.find("{{") {
        let after = &rest[start + 2..];
        match after.find("}}") {
            Some(end) => {
                let name = after[..end].trim();
                if !allowed.contains(&name) {
                    return Err(TemplateError::new(
                        name,
                        allowed.iter().map(|s| (*s).to_string()).collect(),
                    ));
                }
                rest = &after[end + 2..];
            }
            None => break,
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars(model: &str, cwd: &str) -> BTreeMap<String, String> {
        let mut m = BTreeMap::new();
        m.insert("model".to_string(), model.to_string());
        m.insert("cwd".to_string(), cwd.to_string());
        m
    }

    #[test]
    fn template_resolves_model_and_cwd() {
        let text = "模型：{{model}}；工作目录：{{cwd}}。";
        let out = resolve_template(text, &vars("deepseek-v4-pro", "D:/ws"));
        assert_eq!(out, "模型：deepseek-v4-pro；工作目录：D:/ws。");
    }

    /// 负控 1：未知变量**原样保留**，绝不替换为空串（旧行为会让人设静默少一段）。
    #[test]
    fn template_unknown_variable_is_preserved_verbatim() {
        let out = resolve_template("值={{unknown}}。", &vars("m", "c"));
        assert_eq!(out, "值={{unknown}}。");
    }

    /// 负控 2：严格版必须明确失败，且错误里点名拼错的变量。
    #[test]
    fn template_checked_rejects_unknown_variable() {
        let err = resolve_template_checked("值={{modle}}。", &vars("m", "c"))
            .expect_err("未知变量必须报错，不得静默通过");
        assert_eq!(err.variable, "modle");
        assert!(
            err.to_string().contains("{{modle}}"),
            "错误应点名变量：{err}"
        );
        assert!(
            err.to_string().contains("model"),
            "错误应列出可用变量：{err}"
        );
    }

    /// 写入侧校验：已知变量放行，拼错即拒绝；未闭合 `{{` 不当变量。
    #[test]
    fn validate_template_vars_rejects_typos() {
        assert!(
            validate_template_vars("我是 {{model}}，目录 {{cwd}}", PERSONA_TEMPLATE_VARS).is_ok()
        );
        let err = validate_template_vars("我是 {{modle}}", PERSONA_TEMPLATE_VARS)
            .expect_err("拼错的变量名必须被拒绝");
        assert_eq!(err.variable, "modle");
        assert!(validate_template_vars("代码示例：{{ 未闭合", PERSONA_TEMPLATE_VARS).is_ok());
    }

    /// 两阶段渲染：先空变量表组合段（保留占位），再由注入侧代入真实值。
    /// 旧实现会在第一阶段就把 `{{model}}` 删掉，导致文档承诺的替换是死代码。
    #[test]
    fn two_stage_render_preserves_then_substitutes() {
        let sections = vec![PersonaSection::new("core", "我是 {{model}} 助手")];
        let stage1 = render_sections(&sections, &BTreeMap::new());
        assert_eq!(stage1, "我是 {{model}} 助手");
        let out = resolve_template_checked(&stage1, &vars("deepseek-v4-pro", "/"))
            .expect("已知变量应解析成功");
        assert_eq!(out, "我是 deepseek-v4-pro 助手");
    }

    #[test]
    fn template_unclosed_brace_preserved_literally() {
        let out = resolve_template("前{{unclosed 后", &vars("m", "c"));
        assert_eq!(out, "前{{unclosed 后");
    }

    #[test]
    fn complete_section_blocks_later_sections() {
        let sections = vec![
            PersonaSection::new("a", "段A"),
            PersonaSection {
                id: "b".into(),
                content: "段B".into(),
                complete: true,
            },
            PersonaSection::new("c", "段C（应被阻断）"),
        ];
        let out = render_sections(&sections, &BTreeMap::new());
        assert_eq!(out, "段A\n段B");
        assert!(!out.contains("段C"));
    }

    #[test]
    fn strip_complete_marker_removes_line_and_flags() {
        let (text, complete) = strip_complete_marker("人设内容\n<!--persona-complete-->\n尾部");
        assert!(complete);
        assert_eq!(text, "人设内容\n尾部");
        let (text2, complete2) = strip_complete_marker("普通人设");
        assert!(!complete2);
        assert_eq!(text2, "普通人设");
    }

    #[test]
    fn render_empty_sections_gives_empty() {
        let sections = vec![PersonaSection::new("a", "   ")];
        assert_eq!(render_sections(&sections, &BTreeMap::new()), "");
    }

    #[test]
    fn render_resolves_templates_per_section() {
        let sections = vec![PersonaSection::new("core", "我是 {{model}} 助手")];
        let out = render_sections(&sections, &vars("deepseek-v4-pro", "/"));
        assert_eq!(out, "我是 deepseek-v4-pro 助手");
    }
}
