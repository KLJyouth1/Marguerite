//! `miniapp.scaffold`：一句话需求 → 三平台最小可运行工程。
//!
//! 模板经 `include_str!` 在编译期内嵌（路径以 `CARGO_MANIFEST_DIR` 为基准，
//! **不假设 cwd**，单测直接断言生成产物存在）。出参同时给**顶层字段**与
//! `data` 别名（同一 `Value` 的克隆，不是二次计算）—— 与线 A `review.diff`
//! 的扁平下发口径一致，消费方不必猜。

use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// 支持的平台（契约 §2 只许这三个值，其他一律 `INVALID_REQUEST`）。
pub const PLATFORMS: &[&str] = &["wechat", "douyin", "alipay"];

// ── 模板（编译期内嵌，路径以 CARGO_MANIFEST_DIR 为基准，不依赖 cwd）──────────

/// 微信平台模板：入口三件套（app.json / app.js / project.config.json）
/// + 首页三件 + sitemap。
static WECHAT_TEMPLATES: &[(&str, &str)] = &[
    (
        "app.json",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../templates/miniapp/wechat/app.json"
        )),
    ),
    (
        "app.js",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../templates/miniapp/wechat/app.js"
        )),
    ),
    (
        "project.config.json",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../templates/miniapp/wechat/project.config.json"
        )),
    ),
    (
        "sitemap.json",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../templates/miniapp/wechat/sitemap.json"
        )),
    ),
    (
        "pages/index/index.js",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../templates/miniapp/wechat/pages/index/index.js"
        )),
    ),
    (
        "pages/index/index.wxml",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../templates/miniapp/wechat/pages/index/index.wxml"
        )),
    ),
    (
        "pages/index/index.wxss",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../templates/miniapp/wechat/pages/index/index.wxss"
        )),
    ),
];

/// 抖音平台模板：`tt.` 前缀 + `project.tt.json` + `.ttml`/`.ttss`。
static DOUYIN_TEMPLATES: &[(&str, &str)] = &[
    (
        "app.json",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../templates/miniapp/douyin/app.json"
        )),
    ),
    (
        "app.js",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../templates/miniapp/douyin/app.js"
        )),
    ),
    (
        "project.tt.json",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../templates/miniapp/douyin/project.tt.json"
        )),
    ),
    (
        "pages/index/index.js",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../templates/miniapp/douyin/pages/index/index.js"
        )),
    ),
    (
        "pages/index/index.ttml",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../templates/miniapp/douyin/pages/index/index.ttml"
        )),
    ),
    (
        "pages/index/index.ttss",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../templates/miniapp/douyin/pages/index/index.ttss"
        )),
    ),
];

/// 支付宝平台模板：`my.` 前缀 + `mini.project.json` + `.axml`/`.acss`。
static ALIPAY_TEMPLATES: &[(&str, &str)] = &[
    (
        "mini.project.json",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../templates/miniapp/alipay/mini.project.json"
        )),
    ),
    (
        "app.json",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../templates/miniapp/alipay/app.json"
        )),
    ),
    (
        "app.js",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../templates/miniapp/alipay/app.js"
        )),
    ),
    (
        "pages/index/index.js",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../templates/miniapp/alipay/pages/index/index.js"
        )),
    ),
    (
        "pages/index/index.axml",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../templates/miniapp/alipay/pages/index/index.axml"
        )),
    ),
    (
        "pages/index/index.acss",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../templates/miniapp/alipay/pages/index/index.acss"
        )),
    ),
];

/// 平台 → 模板表（相对路径 + 编译期内嵌正文）。
pub fn template_files(platform: &str) -> &'static [(&'static str, &'static str)] {
    match platform {
        "douyin" => DOUYIN_TEMPLATES,
        "alipay" => ALIPAY_TEMPLATES,
        _ => WECHAT_TEMPLATES,
    }
}

// ── 出参封装（与线 A 同款：顶层扁平 + data 别名）────────────────────────────

/// 失败出参：`ok:false` + 契约四错误码之一。
pub(crate) fn err(code: &str, msg: impl Into<String>) -> Value {
    json!({ "ok": false, "code": code, "error": msg.into() })
}

/// 成功出参：`data` 的每个键同时提升到顶层（别名，不是二次计算）。
pub(crate) fn ok_with_data(data: Value) -> Value {
    let mut out = json!({ "ok": true });
    if let (Some(dst), Some(src)) = (out.as_object_mut(), data.as_object()) {
        for (k, v) in src {
            dst.insert(k.clone(), v.clone());
        }
        dst.insert("data".to_string(), data);
    }
    out
}

// ── slug 与默认落点 ─────────────────────────────────────────────────────────

/// 由 brief 推目录 slug：只保留 ASCII 字母数字、小写化、`-` 连接、截 24 字符。
///
/// brief 是用户的任意一句话，CJK / 标点都会被剥掉；剥完为空（纯中文 brief）
/// 时落回 `"app"`。确定性：同一 brief 永远得到同一 slug，重跑才会命中同一目录。
pub fn slug_of(brief: &str) -> String {
    let mut parts: Vec<String> = Vec::new();
    let mut cur = String::new();
    for ch in brief.chars() {
        if ch.is_ascii_alphanumeric() {
            cur.push(ch.to_ascii_lowercase());
        } else if !cur.is_empty() {
            parts.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        parts.push(cur);
    }
    let joined: String = parts.join("-").chars().take(24).collect();
    if joined.is_empty() {
        "app".to_string()
    } else {
        joined
    }
}

/// 缺省落点：`workspace_root/generated/miniapp/<platform>-<slug>/`
/// （workspace_root 沿用线 A 的解析口径：环境变量 → 会话台账 → cwd）。
pub fn default_root(platform: &str, slug: &str) -> PathBuf {
    crate::review::workspace_root("")
        .join("generated")
        .join("miniapp")
        .join(format!("{platform}-{slug}"))
}

// ── node --check ────────────────────────────────────────────────────────────

/// PATH 上是否有可用的 node（探测一次只做一次进程 spawn，结果按调用缓存没有必要：
/// scaffold 一次调用最多探两次，代价可忽略）。
pub fn node_available() -> bool {
    std::process::Command::new("node")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// 递归收集 root 下所有 `.js`（相对路径、正斜杠、跳过隐藏与第三方目录）。
pub(crate) fn collect_js_files(root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    collect_js_into(root, root, &mut out);
    out.sort();
    out
}

fn collect_js_into(base: &Path, dir: &Path, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for ent in entries.flatten() {
        let path = ent.path();
        let name = ent.file_name().to_string_lossy().to_string();
        if name.starts_with('.') || name == "node_modules" || name == "miniprogram_npm" {
            continue;
        }
        if path.is_dir() {
            collect_js_into(base, &path, out);
        } else if name.ends_with(".js") {
            let rel = path
                .strip_prefix(base)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            out.push(rel);
        }
    }
}

/// 对 root 下全部 `.js` 跑 `node --check`。
///
/// 返回 `(checked, checks)`：node 不存在时 `checked=false` 且 checks 为空 ——
/// **不谎报通过**；node 存在时逐文件回传 ok / stderr。
pub fn run_node_checks(root: &Path) -> (bool, Vec<Value>) {
    if !node_available() {
        return (false, Vec::new());
    }
    let mut all_ok = true;
    let mut checks = Vec::new();
    for rel in collect_js_files(root) {
        let full = root.join(&rel);
        let output = std::process::Command::new("node")
            .arg("--check")
            .arg(&full)
            .output();
        let ok = output.as_ref().map(|o| o.status.success()).unwrap_or(false);
        if !ok {
            all_ok = false;
        }
        let stderr = output
            .map(|o| String::from_utf8_lossy(&o.stderr).trim().to_string())
            .unwrap_or_default();
        checks.push(json!({ "file": rel, "ok": ok, "stderr": stderr }));
    }
    (all_ok, checks)
}

// ── RPC 入口 ────────────────────────────────────────────────────────────────

/// `miniapp.scaffold`：把平台模板落到 `root`（缺省 generated/miniapp/<platform>-<slug>）。
///
/// 硬规则：
/// - brief 空 / platform 非法 → `INVALID_REQUEST`；
/// - 已存在的文件**一律跳过**，`overwritten` 恒空，已在 `skipped_existing` 列出；
/// - 生成后对 root 递归跑 `node --check`（有 node 才跑，结果如实回传）。
pub fn scaffold(params: &Value) -> Value {
    let platform = params
        .get("platform")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let brief = params
        .get("brief")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();

    if !PLATFORMS.contains(&platform.as_str()) {
        return err(
            "INVALID_REQUEST",
            "platform 必须是 wechat | douyin | alipay 之一",
        );
    }
    if brief.is_empty() {
        return err(
            "INVALID_REQUEST",
            "brief 不能为空：一句话需求是目录命名与工程落点的唯一输入",
        );
    }

    let root: PathBuf = match params
        .get("root")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(r) => PathBuf::from(r),
        None => default_root(&platform, &slug_of(&brief)),
    };

    // 绝不覆盖：已存在的一律跳过（契约 §2 的硬验收，overwritten 恒空）。
    let mut files: Vec<String> = Vec::new();
    let mut skipped_existing: Vec<String> = Vec::new();
    for (rel, content) in template_files(&platform) {
        let full = root.join(rel);
        if full.exists() {
            skipped_existing.push((*rel).to_string());
            continue;
        }
        if let Some(parent) = full.parent() {
            if let Err(e) = std::fs::create_dir_all(parent) {
                return err(
                    "INTERNAL",
                    format!("创建目录 {} 失败: {e}", parent.display()),
                );
            }
        }
        if let Err(e) = std::fs::write(&full, content) {
            return err("INTERNAL", format!("写文件 {rel} 失败: {e}"));
        }
        files.push((*rel).to_string());
    }

    let (checked, checks) = run_node_checks(&root);
    let data = json!({
        "root": root.to_string_lossy(),
        "platform": platform,
        "files": files,
        "overwritten": [],
        "skipped_existing": skipped_existing,
        "checked": checked,
        "checks": checks,
    });
    ok_with_data(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "mgt-miniapp-{tag}-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("创建临时目录失败");
        dir
    }

    fn scaffold_at(tag: &str, platform: &str, brief: &str) -> (PathBuf, Value) {
        let root = temp_root(tag);
        let v = scaffold(&json!({
            "platform": platform,
            "brief": brief,
            "root": root.to_string_lossy(),
        }));
        (root, v)
    }

    // ── 三平台生成 ──────────────────────────────────────────────────────────

    #[test]
    fn wechat_scaffold_writes_entry_trio_and_index_page() {
        let (root, v) = scaffold_at("wx", "wechat", "记一笔账的小工具");
        assert_eq!(v["ok"], true, "{v}");
        assert_eq!(v["platform"], "wechat");
        let files = v["files"].as_array().unwrap();
        // 平台入口三件套 + 首页三件（契约 §2 必含项）
        for rel in [
            "app.json",
            "app.js",
            "project.config.json",
            "pages/index/index.js",
            "pages/index/index.wxml",
            "pages/index/index.wxss",
        ] {
            assert!(files.iter().any(|f| f == rel), "缺 {rel}: {v}");
            assert!(root.join(rel).is_file(), "磁盘上缺 {rel}");
        }
        assert!(v["overwritten"].as_array().unwrap().is_empty());
        assert!(v["skipped_existing"].as_array().unwrap().is_empty());
    }

    #[test]
    fn douyin_scaffold_uses_tt_conventions() {
        let (root, v) = scaffold_at("tt", "douyin", "douyin demo");
        assert_eq!(v["ok"], true, "{v}");
        assert!(root.join("project.tt.json").is_file(), "{v}");
        assert!(root.join("pages/index/index.ttml").is_file());
        assert!(root.join("pages/index/index.ttss").is_file());
        let js = std::fs::read_to_string(root.join("pages/index/index.js")).unwrap();
        assert!(js.contains("tt."), "抖音模板必须用 tt. API 前缀");
        let _ = v;
    }

    #[test]
    fn alipay_scaffold_uses_mini_project_json_and_my_prefix() {
        let (root, v) = scaffold_at("my", "alipay", "alipay demo");
        assert_eq!(v["ok"], true, "{v}");
        assert!(root.join("mini.project.json").is_file(), "{v}");
        assert!(root.join("pages/index/index.axml").is_file());
        assert!(root.join("pages/index/index.acss").is_file());
        let js = std::fs::read_to_string(root.join("pages/index/index.js")).unwrap();
        assert!(js.contains("my."), "支付宝模板必须用 my. API 前缀");
        let _ = v;
    }

    // ── 幂等：重跑同 root 永不覆盖 ──────────────────────────────────────────

    #[test]
    fn scaffold_rerun_same_root_never_overwrites() {
        let (root, first) = scaffold_at("idem", "wechat", "rerun me");
        assert_eq!(first["ok"], true, "{first}");
        // 用户手工改了生成的文件 —— 第二次生成绝不能抹掉
        let touched = root.join("pages/index/index.js");
        std::fs::write(&touched, "// 我的手工修改\n").expect("写入手工修改失败");
        let second = scaffold(&json!({
            "platform": "wechat",
            "brief": "rerun me",
            "root": root.to_string_lossy(),
        }));
        assert_eq!(second["ok"], true, "{second}");
        assert!(
            second["overwritten"].as_array().unwrap().is_empty(),
            "overwritten 恒空（契约 §2）: {second}"
        );
        let skipped = second["skipped_existing"].as_array().unwrap();
        assert!(!skipped.is_empty(), "已存在的文件必须列入 skipped_existing");
        assert_eq!(
            std::fs::read_to_string(&touched).unwrap(),
            "// 我的手工修改\n",
            "重跑绝不能覆盖用户的手工修改"
        );
    }

    // ── 校验：INVALID_REQUEST ──────────────────────────────────────────────

    #[test]
    fn scaffold_rejects_empty_brief_and_bad_platform() {
        let v = scaffold(&json!({ "platform": "wechat", "brief": "   " }));
        assert_eq!(v["ok"], false, "{v}");
        assert_eq!(v["code"], "INVALID_REQUEST", "{v}");

        let v = scaffold(&json!({ "platform": "harmonyos", "brief": "x" }));
        assert_eq!(v["ok"], false, "{v}");
        assert_eq!(v["code"], "INVALID_REQUEST", "{v}");

        let v = scaffold(&json!({ "brief": "x" }));
        assert_eq!(v["code"], "INVALID_REQUEST", "{v}");
    }

    #[test]
    fn scaffold_default_root_lands_under_generated_miniapp() {
        let v = scaffold(&json!({ "platform": "douyin", "brief": "my cool app" }));
        assert_eq!(v["ok"], true, "{v}");
        let root = v["root"].as_str().unwrap().replace('\\', "/");
        assert!(
            root.contains("generated/miniapp/douyin-my-cool-app"),
            "缺省落点必须是 generated/miniapp/<platform>-<slug>: {root}"
        );
        let _ = std::fs::remove_dir_all(v["root"].as_str().unwrap());
    }

    // ── node --check：有则真查、无则如实 ───────────────────────────────────

    #[test]
    fn scaffold_node_check_never_lies() {
        let (_, v) = scaffold_at("node", "wechat", "node check");
        assert_eq!(v["ok"], true, "{v}");
        let checked = v["checked"].as_bool().unwrap();
        assert_eq!(
            checked,
            node_available(),
            "checked 必须与 node 的真实可用性一致（不谎报）: {v}"
        );
        if checked {
            for c in v["checks"].as_array().unwrap() {
                assert_eq!(c["ok"], true, "模板 JS 必须语法自洽: {c}");
            }
            assert!(
                !v["checks"].as_array().unwrap().is_empty(),
                "checked=true 时必须给出逐文件结果"
            );
        } else {
            assert!(v["checks"].as_array().unwrap().is_empty());
        }
    }

    // ── slug 与模板表 ───────────────────────────────────────────────────────

    #[test]
    fn slug_is_deterministic_and_ascii_only() {
        assert_eq!(slug_of("Hello World 42"), "hello-world-42");
        assert_eq!(slug_of("你好，世界"), "app", "纯 CJK brief 落回 app");
        assert_eq!(slug_of("同一段话"), slug_of("同一段话"), "确定性");
        assert!(slug_of("THIS_IS_a_very_long_brief_indeed_yes").len() <= 24);
    }

    #[test]
    fn templates_are_embedded_at_compile_time() {
        // include_str! 的路径以 CARGO_MANIFEST_DIR 为基准，本用例只断言
        // 内嵌内容非空且能对上平台特征（不依赖 cwd）。
        assert!(WECHAT_TEMPLATES
            .iter()
            .any(|(r, c)| *r == "app.json" && !c.is_empty()));
        assert!(DOUYIN_TEMPLATES
            .iter()
            .any(|(r, c)| *r == "project.tt.json" && c.contains("appid")));
        assert!(ALIPAY_TEMPLATES
            .iter()
            .any(|(r, c)| *r == "mini.project.json" && c.contains("appid")));
        assert!(template_files("unknown").len() == WECHAT_TEMPLATES.len());
    }
}
