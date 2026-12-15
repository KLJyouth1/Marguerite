//! `miniapp.diagnose` / `miniapp.fix`：小程序工程的确定性诊断与自动修复。
//!
//! # 五类规则（契约 §2，离线、纯文本、不联网）
//!
//! | rule | 含义 | fix 能否机械修 |
//! |---|---|---|
//! | `app-json-pages` | `app.json` 缺失 / 解析失败 / 缺 `pages` | 能（重建 pages + 补页面文件） |
//! | `missing-first-page` | 首页三件在磁盘上不存在 | 能（补三件） |
//! | `missing-appid` | 平台工程配置缺 `appid` 占位 | 能（写入占位值） |
//! | `empty-page-js` | 页面 js 存在但为空 | 能（写最小页面脚本） |
//! | `api-prefix-mismatch` | `wx.`/`tt.`/`my.` 与平台不符 | 能（词边界重写前缀） |
//! | `js-syntax-error` | `node --check` 失败（node 可用时） | **不能**（留 remaining + reason） |
//!
//! # fix 之后 issues 必须严格减少 —— 是算法定义，不是口号
//!
//! [`fix`] 的实现是「修完**重新诊断**」：`fixed = 修前条数 − 修后条数`，
//! `remaining` 就是修后还剩的问题（每条带 reason）。修不了的规则（语法错误）
//! 不做任何动作，自然会留在 remaining 里 —— 不静默吞、也不谎报修好。
//! 该性质由本模块单测 [`tests::fix_strictly_reduces_issue_count`] 钉死。

use serde_json::{json, Value};
use std::path::{Path, PathBuf};

use super::scaffold::{collect_js_files, err, node_available, ok_with_data, run_node_checks};

// ── 平台抽象 ────────────────────────────────────────────────────────────────

/// 三平台差异集中在这一个枚举：API 前缀、工程配置文件名、appid 占位、
/// 页面标记/样式扩展名。诊断与修复的**所有**平台分支都从这里取值，
/// 不允许在规则里散落 `if platform == "wechat"`。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    WeChat,
    Douyin,
    Alipay,
}

impl Platform {
    /// 平台正确的 API 前缀（含点）。
    pub fn api_prefix(self) -> &'static str {
        match self {
            Platform::WeChat => "wx.",
            Platform::Douyin => "tt.",
            Platform::Alipay => "my.",
        }
    }

    /// 与平台不符的 API 前缀（诊断命中 / 修复重写的目标）。
    pub fn wrong_prefixes(self) -> &'static [&'static str] {
        match self {
            Platform::WeChat => &["tt.", "my."],
            Platform::Douyin => &["wx.", "my."],
            Platform::Alipay => &["wx.", "tt."],
        }
    }

    /// 平台工程配置文件（appid 占位所在）。
    pub fn config_file(self) -> &'static str {
        match self {
            Platform::WeChat => "project.config.json",
            Platform::Douyin => "project.tt.json",
            Platform::Alipay => "mini.project.json",
        }
    }

    /// appid 占位值（fix 写入的就是它；三平台均为各 IDE 的游客/演示占位）。
    pub fn appid_placeholder(self) -> &'static str {
        match self {
            Platform::WeChat => "touristappid",
            Platform::Douyin => "ttdummyappid",
            Platform::Alipay => "2021000000000000",
        }
    }

    /// 页面标记文件扩展名（不带点）。
    pub fn markup_ext(self) -> &'static str {
        match self {
            Platform::WeChat => "wxml",
            Platform::Douyin => "ttml",
            Platform::Alipay => "axml",
        }
    }

    /// 页面样式文件扩展名（不带点）。
    pub fn style_ext(self) -> &'static str {
        match self {
            Platform::WeChat => "wxss",
            Platform::Douyin => "ttss",
            Platform::Alipay => "acss",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Platform::WeChat => "wechat",
            Platform::Douyin => "douyin",
            Platform::Alipay => "alipay",
        }
    }
}

/// 平台名字符串 → 枚举（契约只许三个值）。
pub fn platform_from_str(s: &str) -> Option<Platform> {
    match s {
        "wechat" => Some(Platform::WeChat),
        "douyin" => Some(Platform::Douyin),
        "alipay" => Some(Platform::Alipay),
        _ => None,
    }
}

/// 由工程目录推断平台：先看工程配置文件（最权威），都没有再按 JS 里的
/// API 前缀投票，投不出来按微信默认（三个平台里约定最常见的一个）。
pub fn detect_platform(root: &Path) -> Platform {
    if root.join("mini.project.json").is_file() {
        return Platform::Alipay;
    }
    if root.join("project.tt.json").is_file() {
        return Platform::Douyin;
    }
    if root.join("project.config.json").is_file() {
        return Platform::WeChat;
    }
    // 配置文件都缺：按「谁的正确 API 前缀在 JS 里出现得最多」投票，
    // 平票（含全零）按微信默认（三个平台里约定最常见的一个）。
    let mut votes: Vec<(Platform, usize)> = vec![
        (Platform::WeChat, 0),
        (Platform::Douyin, 0),
        (Platform::Alipay, 0),
    ];
    for rel in collect_js_files(root) {
        let Ok(text) = std::fs::read_to_string(root.join(rel)) else {
            continue;
        };
        for line in text.lines() {
            for (p, n) in votes.iter_mut() {
                // 复用词边界判定：把「该平台的正确前缀」当作待检前缀查出现次数
                if line_has_wrong_prefix(line, &[p.api_prefix()]) {
                    *n += 1;
                }
            }
        }
    }
    votes.sort_by_key(|v| std::cmp::Reverse(v.1));
    votes[0].0
}

// ── 诊断数据结构 ────────────────────────────────────────────────────────────

/// 一条诊断命中（契约 §2 线格式：file / line / rule / message）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MiniIssue {
    pub file: String,
    pub line: usize,
    pub rule: &'static str,
    pub message: String,
}

impl MiniIssue {
    fn to_json(&self) -> Value {
        json!({
            "file": self.file,
            "line": self.line,
            "rule": self.rule,
            "message": self.message,
        })
    }
}

// ── 文本工具 ────────────────────────────────────────────────────────────────

/// 行内是否出现**词边界外**的错误 API 前缀（`myVar.` 不算、` my.` 算；
/// 前导字符是字母/数字/`_`/`$`/`.` 时视为属性链，不命中）。注释行跳过。
pub fn line_has_wrong_prefix(line: &str, wrong: &[&str]) -> bool {
    if wrong.is_empty() {
        return false;
    }
    let trimmed = line.trim_start();
    if trimmed.starts_with("//") || trimmed.starts_with('*') {
        return false;
    }
    let bytes = trimmed.as_bytes();
    for &p in wrong {
        let mut from = 0usize;
        while let Some(pos) = trimmed[from..].find(p) {
            let abs = from + pos;
            let boundary = abs == 0 || {
                let b = bytes[abs - 1] as char;
                !(b.is_ascii_alphanumeric() || b == '_' || b == '$' || b == '.')
            };
            if boundary {
                return true;
            }
            from = abs + p.len();
            if from >= trimmed.len() {
                break;
            }
        }
    }
    false
}

/// 把文本里词边界外的错误前缀重写为平台正确前缀（fix 用）。
pub fn rewrite_prefixes(text: &str, wrong: &[&str], correct: &str) -> String {
    if wrong.is_empty() {
        return text.to_string();
    }
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0usize;
    while i < bytes.len() {
        let mut replaced = false;
        for p in wrong {
            if text[i..].starts_with(p) {
                let boundary = i == 0 || {
                    let b = bytes[i - 1] as char;
                    !(b.is_ascii_alphanumeric() || b == '_' || b == '$' || b == '.')
                };
                if boundary {
                    out.push_str(correct);
                    i += p.len();
                    replaced = true;
                    break;
                }
            }
        }
        if !replaced {
            let ch = text[i..].chars().next().unwrap_or('\u{0}');
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

/// JSON 文本里 `"appid"` 键所在行号（1 起，找不到回 1 —— 用于 issue 定位）。
fn appid_line(text: &str) -> usize {
    for (idx, line) in text.lines().enumerate() {
        if line.contains("\"appid\"") {
            return idx + 1;
        }
    }
    1
}

// ── 诊断本体 ────────────────────────────────────────────────────────────────

/// 读 `app.json` 的 pages：`None` = 文件缺失，`Err` = 解析失败，
/// `Ok(vec![])` = 存在但 pages 缺失/为空。
fn app_pages(root: &Path) -> Option<Result<Vec<String>, String>> {
    let path = root.join("app.json");
    let text = std::fs::read_to_string(path).ok()?;
    let parsed: Result<Value, _> = serde_json::from_str(&text);
    match parsed {
        Err(e) => Some(Err(format!("app.json 不是合法 JSON: {e}"))),
        Ok(v) => {
            let pages = v
                .get("pages")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .filter(|s| !s.trim().is_empty())
                        .map(|s| s.trim().trim_matches('/').to_string())
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            Some(Ok(pages))
        }
    }
}

/// 对一个工程目录跑全部规则（纯文件系统 + 纯文本，不联网）。
pub fn diagnose_root(root: &Path, platform: Platform) -> Vec<MiniIssue> {
    let mut issues: Vec<MiniIssue> = Vec::new();

    // 规则 1：app.json 缺失 / 解析失败 / 缺 pages / 首页不存在
    let pages = match app_pages(root) {
        None => {
            issues.push(MiniIssue {
                file: "app.json".to_string(),
                line: 1,
                rule: "app-json-pages",
                message: "app.json 缺失：小程序没有任何页面注册，无法启动".to_string(),
            });
            Vec::new()
        }
        Some(Err(msg)) => {
            issues.push(MiniIssue {
                file: "app.json".to_string(),
                line: 1,
                rule: "app-json-pages",
                message: msg,
            });
            Vec::new()
        }
        Some(Ok(p)) if p.is_empty() => {
            issues.push(MiniIssue {
                file: "app.json".to_string(),
                line: 1,
                rule: "app-json-pages",
                message: "app.json 缺 pages 或 pages 为空：至少要注册 pages/index/index"
                    .to_string(),
            });
            Vec::new()
        }
        Some(Ok(p)) => p,
    };

    if let Some(first) = pages.first() {
        let js = root.join(format!("{first}.js"));
        if !js.is_file() {
            issues.push(MiniIssue {
                file: format!("{first}.js"),
                line: 1,
                rule: "missing-first-page",
                message: format!("首页 {first}.js 不存在：app.json 注册的页面必须真实落盘"),
            });
        }
    }

    // 规则 2：平台工程配置缺 appid 占位
    let config_path = root.join(platform.config_file());
    match std::fs::read_to_string(&config_path) {
        Err(_) => {
            issues.push(MiniIssue {
                file: platform.config_file().to_string(),
                line: 1,
                rule: "missing-appid",
                message: format!(
                    "{} 缺失：工程配置与 appid 占位都没有，IDE 打不开",
                    platform.config_file()
                ),
            });
        }
        Ok(text) => {
            let missing = match serde_json::from_str::<Value>(&text) {
                Err(_) => true, // 配置解析失败也按缺占位报（修复会重建）
                Ok(v) => v
                    .get("appid")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .map(str::is_empty)
                    .unwrap_or(true),
            };
            if missing {
                issues.push(MiniIssue {
                    file: platform.config_file().to_string(),
                    line: appid_line(&text),
                    rule: "missing-appid",
                    message: format!(
                        "{} 缺 appid 占位：填 {}（游客占位）即可通过 IDE 校验",
                        platform.config_file(),
                        platform.appid_placeholder()
                    ),
                });
            }
        }
    }

    // 规则 3：页面 js 为空（已注册的每个页面）
    for page in &pages {
        let rel = format!("{page}.js");
        let full = root.join(&rel);
        if let Ok(text) = std::fs::read_to_string(&full) {
            if text.trim().is_empty() {
                let message = format!("页面脚本 {rel} 是空的：页面不会有任何行为");
                issues.push(MiniIssue {
                    file: rel,
                    line: 1,
                    rule: "empty-page-js",
                    message,
                });
            }
        }
    }

    // 规则 4：API 前缀与平台不符（每个 js 文件报一次，报首个命中行）
    for rel in collect_js_files(root) {
        let Ok(text) = std::fs::read_to_string(root.join(&rel)) else {
            continue;
        };
        if let Some((line_no, bad)) = first_prefix_hit(&text, platform.wrong_prefixes()) {
            issues.push(MiniIssue {
                file: rel,
                line: line_no,
                rule: "api-prefix-mismatch",
                message: format!(
                    "用了别的平台的 API 前缀（{bad}），本平台应使用 {}",
                    platform.api_prefix()
                ),
            });
        }
    }

    // 规则 5：js 语法错误（node 可用时才查，查不到不等于没问题）
    if node_available() {
        let (_, checks) = run_node_checks(root);
        for c in checks {
            if c["ok"].as_bool() == Some(false) {
                issues.push(MiniIssue {
                    file: c["file"].as_str().unwrap_or("").to_string(),
                    line: 1,
                    rule: "js-syntax-error",
                    message: format!(
                        "js 语法检查未通过: {}",
                        c["stderr"].as_str().unwrap_or("node --check 失败")
                    ),
                });
            }
        }
    }

    issues.sort_by(|a, b| a.file.cmp(&b.file).then_with(|| a.line.cmp(&b.line)));
    issues
}

/// 首个错误前缀命中的（行号, 前缀）。
fn first_prefix_hit(text: &str, wrong: &[&str]) -> Option<(usize, String)> {
    for (idx, line) in text.lines().enumerate() {
        if line_has_wrong_prefix(line, wrong) {
            let bad = wrong
                .iter()
                .find(|p| line.contains(**p))
                .unwrap_or(&wrong[0])
                .to_string();
            return Some((idx + 1, bad));
        }
    }
    None
}

// ── RPC 入口 ────────────────────────────────────────────────────────────────

/// 解析 diagnose/fix 的 root 入参：缺 → INVALID_REQUEST，不存在 → NOT_FOUND。
fn resolve_root(params: &Value) -> Result<(PathBuf, Platform), Value> {
    let raw = params
        .get("root")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    if raw.is_empty() {
        return Err(err(
            "INVALID_REQUEST",
            "diagnose/fix 需要 root（工程目录绝对路径）",
        ));
    }
    let root = PathBuf::from(raw);
    if !root.is_dir() {
        return Err(err("NOT_FOUND", format!("root 不是存在的目录: {raw}")));
    }
    Ok((root.clone(), detect_platform(&root)))
}

/// `miniapp.diagnose`：五类规则全量体检。
///
/// 出参 `{ ok, root, platform, issues, data }`；空 issues 是 `ok:true` + 空数组
/// （契约 §1：语义性空结果不是错误）。
pub fn diagnose(params: &Value) -> Value {
    let (root, platform) = match resolve_root(params) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let issues = diagnose_root(&root, platform);
    let data = json!({
        "root": root.to_string_lossy(),
        "platform": platform.as_str(),
        "issues": issues.iter().map(MiniIssue::to_json).collect::<Vec<_>>(),
    });
    ok_with_data(data)
}

// ── 修复 ────────────────────────────────────────────────────────────────────

/// 补一个页面三件（js / 标记 / 样式）：缺哪件补哪件，已存在的绝不覆盖。
fn ensure_page_files(root: &Path, page: &str, platform: Platform) {
    let js = root.join(format!("{page}.js"));
    if !js.is_file()
        || std::fs::read_to_string(&js)
            .map(|t| t.trim().is_empty())
            .unwrap_or(false)
    {
        let _ = std::fs::write(&js, page_js_source(platform));
    }
    let markup = root.join(format!("{}.{}", page, platform.markup_ext()));
    if !markup.is_file() {
        let _ = std::fs::write(&markup, page_markup_source());
    }
    let style = root.join(format!("{}.{}", page, platform.style_ext()));
    if !style.is_file() {
        let _ = std::fs::write(&style, page_style_source());
    }
}

/// 最小页面脚本（三平台同为 `Page()` 形态，只差 API 前缀）。
fn page_js_source(platform: Platform) -> String {
    format!(
        "// 由 Marguerite miniapp.fix 补齐的最小页面脚本。\nPage({{\n  data: {{}},\n  onLoad() {{\n    {}showToast({{ title: 'Hello Marguerite' }})\n  }},\n}})\n",
        platform.api_prefix()
    )
}

fn page_markup_source() -> &'static str {
    "<view class=\"page\">\n  <text class=\"title\">Hello Marguerite</text>\n</view>\n"
}

fn page_style_source() -> &'static str {
    ".page {\n  padding: 48rpx 32rpx;\n}\n\n.title {\n  font-size: 44rpx;\n  font-weight: 600;\n}\n"
}

/// 对单条 issue 应用机械修复；`js-syntax-error` 刻意不修（见模块头）。
fn apply_fix(root: &Path, platform: Platform, issue: &MiniIssue) {
    match issue.rule {
        "app-json-pages" => {
            // pages 重建：优先沿用已有注册，空/缺则落回默认首页
            let existing = match app_pages(root) {
                Some(Ok(p)) => p,
                _ => Vec::new(),
            };
            let pages: Vec<String> = if existing.is_empty() {
                vec!["pages/index/index".to_string()]
            } else {
                existing
            };
            let doc = json!({
                "pages": pages,
                "window": {
                    "navigationBarTitleText": "Marguerite Mini App",
                },
            });
            let _ = std::fs::write(
                root.join("app.json"),
                serde_json::to_string_pretty(&doc).unwrap_or_default() + "\n",
            );
            if let Some(first) = pages.first() {
                ensure_page_files(root, first, platform);
            }
        }
        "missing-first-page" => {
            let page = issue.file.trim_end_matches(".js").to_string();
            ensure_page_files(root, &page, platform);
        }
        "missing-appid" => {
            let path = root.join(platform.config_file());
            let mut doc = std::fs::read_to_string(&path)
                .ok()
                .and_then(|t| serde_json::from_str::<Value>(&t).ok())
                .unwrap_or_else(|| {
                    json!({
                        "compileType": "miniprogram",
                        "projectname": "marguerite-miniapp",
                    })
                });
            if let Some(obj) = doc.as_object_mut() {
                obj.insert(
                    "appid".to_string(),
                    Value::String(platform.appid_placeholder().to_string()),
                );
            }
            let _ = std::fs::write(
                &path,
                serde_json::to_string_pretty(&doc).unwrap_or_default() + "\n",
            );
        }
        "empty-page-js" => {
            let path = root.join(&issue.file);
            let _ = std::fs::write(&path, page_js_source(platform));
        }
        "api-prefix-mismatch" => {
            let path = root.join(&issue.file);
            if let Ok(text) = std::fs::read_to_string(&path) {
                let fixed =
                    rewrite_prefixes(&text, platform.wrong_prefixes(), platform.api_prefix());
                let _ = std::fs::write(&path, fixed);
            }
        }
        _ => {
            // js-syntax-error：无机械改法，留给 remaining（fix 后重新诊断会如实报出）
        }
    }
}

/// `miniapp.fix`：机械修复 + **重新诊断**对账。
///
/// 出参 `{ ok, fixed, remaining, remaining_items, root, platform, data }`：
/// - `fixed` = 修前条数 − 修后条数（修完没消失的不计入，不谎报）；
/// - `remaining_items` 每条带 `reason`（修不了的必须留痕，不许静默吞）。
pub fn fix(params: &Value) -> Value {
    let (root, platform) = match resolve_root(params) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let before = diagnose_root(&root, platform);
    for issue in &before {
        apply_fix(&root, platform, issue);
    }
    // 硬验收的算法化：修完必须重新诊断，以「修后还剩什么」为准
    let after = diagnose_root(&root, platform);
    let fixed = before.len().saturating_sub(after.len());
    let remaining_items: Vec<Value> = after
        .iter()
        .map(|i| {
            json!({
                "file": i.file,
                "line": i.line,
                "rule": i.rule,
                "reason": i.message,
            })
        })
        .collect();
    let data = json!({
        "root": root.to_string_lossy(),
        "platform": platform.as_str(),
        "fixed": fixed,
        "remaining": after.len(),
        "remaining_items": remaining_items,
    });
    ok_with_data(data)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::miniapp::scaffold::scaffold;

    fn temp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "mgt-miniapp-dx-{tag}-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("创建临时目录失败");
        dir
    }

    fn write(root: &Path, rel: &str, body: &str) {
        let full = root.join(rel);
        if let Some(parent) = full.parent() {
            std::fs::create_dir_all(parent).expect("建父目录失败");
        }
        std::fs::write(full, body).expect("写文件失败");
    }

    /// 手工搭一个「三毒俱全」的坏工程：页面已注册但 js 为空、无 appid 占位、
    /// 跨平台前缀；（可选，node 可用时）语法错误。
    fn broken_project(tag: &str, with_syntax_error: bool) -> PathBuf {
        let root = temp_root(tag);
        write(
            &root,
            "app.json",
            "{\n  \"pages\": [\"pages/index/index\"]\n}\n",
        );
        write(
            &root,
            "project.config.json",
            "{\n  \"projectname\": \"broken\"\n}\n",
        );
        write(&root, "pages/index/index.js", "");
        write(&root, "pages/index/index.wxml", "<view />");
        // my. 前缀在微信工程里必然命中 api-prefix-mismatch
        write(
            &root,
            "pages/other/other.js",
            "my.showToast({ title: 'x' })\n",
        );
        if with_syntax_error {
            write(&root, "pages/broken/broken.js", "Page({ data: (})\n");
        }
        root
    }

    // ── 干净工程的零命中 ───────────────────────────────────────────────────

    #[test]
    fn clean_scaffold_diagnoses_zero_issues_on_all_platforms() {
        for (tag, platform) in [
            ("clean-wx", Platform::WeChat),
            ("clean-tt", Platform::Douyin),
            ("clean-my", Platform::Alipay),
        ] {
            let root = temp_root(tag);
            let v = scaffold(&json!({
                "platform": platform.as_str(),
                "brief": "clean",
                "root": root.to_string_lossy(),
            }));
            assert_eq!(v["ok"], true, "{v}");
            let issues = diagnose_root(&root, platform);
            assert!(
                issues.is_empty(),
                "{platform:?} 的干净模板不该有任何命中: {issues:?}"
            );
        }
    }

    // ── 五类规则逐条命中 ───────────────────────────────────────────────────

    #[test]
    fn diagnose_flags_pages_appid_empty_js_and_prefix_mismatch() {
        let root = broken_project("five", false);
        let issues = diagnose_root(&root, Platform::WeChat);
        let rules: Vec<&str> = issues.iter().map(|i| i.rule).collect();
        assert!(rules.contains(&"missing-appid"), "{issues:?}");
        assert!(rules.contains(&"empty-page-js"), "{issues:?}");
        assert!(rules.contains(&"api-prefix-mismatch"), "{issues:?}");
        // 另一个场景：pages 缺失/为空 → app-json-pages 单独命中
        let empty_pages = temp_root("pages-empty");
        write(&empty_pages, "app.json", "{\n  \"pages\": []\n}\n");
        let issues2 = diagnose_root(&empty_pages, Platform::WeChat);
        assert!(
            issues2.iter().any(|i| i.rule == "app-json-pages"),
            "{issues2:?}"
        );
        // 线格式：file/line/rule/message 四键齐
        for i in issues.iter().chain(issues2.iter()) {
            let j = i.to_json();
            assert!(!j["file"].as_str().unwrap().is_empty());
            assert!(j["line"].as_u64().unwrap() >= 1);
            assert!(!j["message"].as_str().unwrap().is_empty());
        }
    }

    #[test]
    fn diagnose_prefix_rule_knows_each_platform() {
        // 同一段 wx. 代码：微信不报、抖音/支付宝报
        let text = "wx.showToast({})\n";
        assert!(!line_has_wrong_prefix(
            "wx.showToast({})",
            Platform::WeChat.wrong_prefixes()
        ));
        assert!(line_has_wrong_prefix(
            text,
            Platform::Douyin.wrong_prefixes()
        ));
        assert!(line_has_wrong_prefix(
            text,
            Platform::Alipay.wrong_prefixes()
        ));
        // 属性链里的 myValue. 不算命中
        assert!(!line_has_wrong_prefix(
            "const v = env.myValue.name",
            Platform::WeChat.wrong_prefixes()
        ));
        // 注释不报
        assert!(!line_has_wrong_prefix(
            "// wx.showToast 示例",
            Platform::Douyin.wrong_prefixes()
        ));
    }

    #[test]
    fn diagnose_reports_syntax_errors_only_when_node_is_available() {
        let root = broken_project("syntax", true);
        let issues = diagnose_root(&root, Platform::WeChat);
        let has_syntax = issues.iter().any(|i| i.rule == "js-syntax-error");
        assert_eq!(
            has_syntax,
            node_available(),
            "有 node 才报语法错误；没有就 checked 如实缺省，不谎报: {issues:?}"
        );
    }

    #[test]
    fn detect_platform_prefers_config_files_then_prefix_votes() {
        let root = temp_root("detect");
        write(&root, "project.tt.json", "{}\n");
        assert_eq!(detect_platform(&root), Platform::Douyin);
        let _ = std::fs::remove_file(root.join("project.tt.json"));
        write(&root, "mini.project.json", "{}\n");
        assert_eq!(detect_platform(&root), Platform::Alipay);
        let _ = std::fs::remove_file(root.join("mini.project.json"));
        write(&root, "project.config.json", "{}\n");
        assert_eq!(detect_platform(&root), Platform::WeChat);
        assert_eq!(platform_from_str("douyin"), Some(Platform::Douyin));
        assert_eq!(platform_from_str("harmonyos"), None);
    }

    // ── fix：硬验收（修完严格减）────────────────────────────────────────────

    #[test]
    fn fix_strictly_reduces_issue_count() {
        let root = broken_project("fix", false);
        let before = diagnose_root(&root, Platform::WeChat);
        assert!(!before.is_empty(), "坏工程必须先有命中");

        let v = fix(&json!({ "root": root.to_string_lossy() }));
        assert_eq!(v["ok"], true, "{v}");

        let after = diagnose_root(&root, Platform::WeChat);
        assert!(
            after.len() < before.len(),
            "硬验收：fix 之后 issues.len() 必须严格减少（修前 {} 条 → 修后 {} 条）: {after:?}",
            before.len(),
            after.len()
        );
        assert_eq!(
            v["fixed"].as_u64().unwrap() as usize,
            before.len() - after.len(),
            "fixed 必须等于修前减修后（不谎报修好）: {v}"
        );
        if after.is_empty() {
            assert_eq!(v["remaining"], 0, "{v}");
            assert!(v["remaining_items"].as_array().unwrap().is_empty());
        }
    }

    #[test]
    fn fix_leaves_unfixable_syntax_error_in_remaining_with_reason() {
        if !node_available() {
            return; // 没有 node 就没有语法规则，用例无事可做（不谎报）
        }
        let root = broken_project("remaining", true);
        let v = fix(&json!({ "root": root.to_string_lossy() }));
        assert_eq!(v["ok"], true, "{v}");
        let remaining = v["remaining"].as_u64().unwrap() as usize;
        assert!(remaining >= 1, "语法错误修不了，必须留在 remaining: {v}");
        let items = v["remaining_items"].as_array().unwrap();
        let syntax = items
            .iter()
            .find(|i| i["rule"] == "js-syntax-error")
            .expect("remaining 里必须有语法错误条目");
        assert!(
            !syntax["reason"].as_str().unwrap().is_empty(),
            "remaining 必须给 reason（不许静默吞）: {syntax}"
        );
    }

    #[test]
    fn fix_on_clean_project_is_a_noop() {
        let root = temp_root("noop");
        let v = scaffold(&json!({
            "platform": "alipay",
            "brief": "noop",
            "root": root.to_string_lossy(),
        }));
        assert_eq!(v["ok"], true, "{v}");
        let v = fix(&json!({ "root": root.to_string_lossy() }));
        assert_eq!(v["ok"], true, "{v}");
        assert_eq!(v["fixed"], 0, "{v}");
        assert_eq!(v["remaining"], 0, "{v}");
    }

    #[test]
    fn fix_rewrites_cross_platform_prefixes_in_place() {
        let root = temp_root("prefix");
        write(
            &root,
            "app.json",
            "{\n  \"pages\": [\"pages/index/index\"]\n}\n",
        );
        // mini.project.json 让 detect_platform 判为支付宝 → wx. 全部应为 my.
        write(
            &root,
            "mini.project.json",
            "{\n  \"appid\": \"2021000000000000\"\n}\n",
        );
        write(&root, "pages/index/index.js", "wx.showToast({})\n");
        write(&root, "pages/index/index.axml", "<view />");
        write(&root, "pages/index/index.acss", ".page {}\n");
        let v = fix(&json!({ "root": root.to_string_lossy() }));
        assert_eq!(v["ok"], true, "{v}");
        assert_eq!(v["platform"], "alipay", "{v}");
        let js = std::fs::read_to_string(root.join("pages/index/index.js")).unwrap();
        assert!(js.contains("my."), "支付宝平台应把 wx. 重写为 my.: {js}");
        assert!(!js.contains("wx."), "旧的 wx. 前缀必须被清掉: {js}");
        // 修完该文件不再命中
        let issues = diagnose_root(&root, Platform::Alipay);
        assert!(
            issues.iter().all(|i| i.rule != "api-prefix-mismatch"),
            "{issues:?}"
        );
    }

    // ── RPC 面校验 ─────────────────────────────────────────────────────────

    #[test]
    fn diagnose_and_fix_use_only_contract_error_codes() {
        // 缺 root → INVALID_REQUEST
        let v = diagnose(&json!({}));
        assert_eq!(v["ok"], false, "{v}");
        assert_eq!(v["code"], "INVALID_REQUEST", "{v}");
        // root 不存在 → NOT_FOUND
        let v = fix(&json!({ "root": "Z:/definitely/not/here/mgt" }));
        assert_eq!(v["ok"], false, "{v}");
        assert_eq!(v["code"], "NOT_FOUND", "{v}");
    }
}
