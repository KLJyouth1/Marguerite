//! 插件技能桥接：把 `PluginManifest.skills` 声明的技能并入技能系统。
//!
//! ## 为什么需要
//!
//! `PluginManifest` 早就有 `skills: Vec<SkillRef>` 字段，`PluginSlot` 也会把
//! skill 槽装配进统一槽位；但 `SkillLoader` 只扫技能目录 —— 于是**插件声明的技能
//! 在 `/skills` 页面完全不可见**，两条技能通道各自为政。
//!
//! ## 诚实边界（重要）
//!
//! - `SkillRef` 只有 `{ name, from }`，**没有 prompt 正文**。
//! - 若 `from` 指向一个真实文件/目录（相对清单所在目录），我们复用
//!   [`parse_skill_md`] 解析出完整技能（`resolved = true`）。
//! - 否则只能登记为**引用**：`prompt_template` 为空，描述里明确写「仅引用」。
//!   前端/网关不得把这种条目描述成「可直接执行的技能」。
//! - `from` 拒绝绝对路径与 `..`（防止清单把加载范围引到技能根之外）。

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde_json::json;

use crate::skills::loader::{parse_skill_md, parse_skill_yaml};
use crate::skills::registry::{ranks, Skill, SkillSource};

/// 一条已桥接的插件技能。
#[derive(Debug, Clone)]
pub struct BridgedSkill {
    /// 归一到技能系统的定义（引用型条目 prompt 为空）
    pub skill: Skill,
    /// 声明它的插件名
    pub plugin: String,
    /// 是否从 `from` 解析出了真实正文
    pub resolved: bool,
    /// 清单里的原始 `from`（相对路径）
    pub from: Option<String>,
}

/// 单条插件技能引用的解析轨迹（`skills.coverage.plugins.refs` 逐条展示）。
///
/// 只有聚合数字时，「10 条引用 0 条解析」看不出是**写法不被接受**还是
/// **文件根本没进产物**；这里把原始 `from`、命中的锚点、目标路径、存在与否
/// 全部落成结构化字段，页面/排障脚本不必再猜。
#[derive(Debug, Clone)]
pub struct RefTrace {
    /// 声明它的插件名
    pub plugin: String,
    /// 清单里声明的技能名
    pub name: String,
    /// 清单里的原始 `from`（未做任何归一）
    pub from: Option<String>,
    /// 命中的解析锚点：`manifest-dir` / `plugin-root` / `workspace-root`；
    /// 未命中为 `None`
    pub rule: Option<&'static str>,
    /// 命中的技能文件；未命中时是最先尝试的目标路径
    pub target: Option<PathBuf>,
    /// [`RefTrace::target`] 是否真实存在
    pub target_exists: bool,
    /// 是否解析出了真实正文
    pub resolved: bool,
    /// 未解析时的原因（与 `skipped` 里同一份字符串）
    pub reason: Option<String>,
}

/// 桥接报告（供 `skills.coverage` 如实展示）。
#[derive(Debug, Clone, Default)]
pub struct BridgeReport {
    pub manifests_scanned: usize,
    pub refs_total: usize,
    pub resolved: usize,
    pub unresolved: usize,
    /// (来源, 原因)：来源是 `<plugin>/<skill>` 或清单文件名
    pub skipped: Vec<(String, String)>,
    /// 每条引用的解析轨迹（与 `refs_total` 等长）
    pub refs: Vec<RefTrace>,
}

/// `from` 的解析锚点（按顺序尝试）。
///
/// 1. `manifest-dir`：清单所在目录（传统布局 `manifests/x.plugin.json` + `../skills/...`）；
/// 2. `plugin-root`：`manifests/` 的父目录（插件自身根）；
/// 3. `workspace-root`：`plugins/` 的父目录（仓库根；安装版是 `resources/`）——
///    `third_party/skills` 这类「仓库级技能提供方目录」只有在这一层才找得到；
/// 4. `skills-root`（调用方传入）：应用真正加载技能的目录的父目录。
///    安装版把 `skills/` 放在 exe 同级、清单在 `resources/plugins/manifests`，
///    只靠前三个锚点找不到 `from: "skills"`。
///
/// 清单只声明引用、没给 `from` 时的原因码。
const NO_FROM: &str = "no-from: 清单只声明技能引用、未给出 from（无可解析正文）";

fn skip(report: &mut BridgeReport, source: impl Into<String>, reason: impl Into<String>) {
    report.skipped.push((source.into(), reason.into()));
}

/// 展示用路径：去掉 Windows `canonicalize` 带上的 `\\?\` 前缀。
///
/// 只影响**展示**（`skipped` / `refs`），不影响边界比较 —— 比较仍用 canonical 形式。
fn display_path(path: &Path) -> String {
    let text = path.display().to_string();
    text.strip_prefix(r"\\?\").unwrap_or(&text).to_string()
}

/// 扫描清单目录，收集全部插件技能。
///
/// `manifests_dir = None` → 返回空（调用方如未配置插件目录时不报错）。
pub fn collect(manifests_dir: Option<&Path>) -> (Vec<BridgedSkill>, BridgeReport) {
    collect_with_roots(manifests_dir, &[])
}

/// 同 [`collect`]，额外给出「应用自己的技能根目录」。
///
/// 安装版把 `skills/` 放在 exe 同级、清单放在 `resources/plugins/manifests`，
/// 只在 `resources/` 下找会漏掉 `from: "skills"`；把真实技能根作为额外锚点与
/// 边界，dev / 安装版才用同一份清单走同一条规则。
pub fn collect_with_roots(
    manifests_dir: Option<&Path>,
    extra_roots: &[PathBuf],
) -> (Vec<BridgedSkill>, BridgeReport) {
    let mut report = BridgeReport::default();
    let Some(dir) = manifests_dir else {
        return (Vec::new(), report);
    };
    let Ok(entries) = std::fs::read_dir(dir) else {
        skip(
            &mut report,
            dir.display().to_string(),
            "manifests-dir-unreadable",
        );
        return (Vec::new(), report);
    };

    let mut out: Vec<BridgedSkill> = Vec::new();
    let mut names: HashSet<String> = HashSet::new();
    let mut manifest_paths: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.ends_with(".plugin.json"))
                .unwrap_or(false)
        })
        .collect();
    manifest_paths.sort();

    for path in manifest_paths {
        report.manifests_scanned += 1;
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) => {
                skip(
                    &mut report,
                    path.display().to_string(),
                    format!("read-failed: {e}"),
                );
                continue;
            }
        };
        let manifest: crate::plugins::manifest::PluginManifest = match serde_json::from_str(&text) {
            Ok(m) => m,
            Err(e) => {
                skip(
                    &mut report,
                    path.display().to_string(),
                    format!("invalid-manifest: {e}"),
                );
                continue;
            }
        };
        for reference in &manifest.skills {
            let name = reference.name.trim();
            if name.is_empty() {
                skip(&mut report, manifest.name.clone(), "empty-skill-name");
                continue;
            }
            report.refs_total += 1;
            let tag = format!("{}/{}", manifest.name, name);
            let mut trace = RefTrace {
                plugin: manifest.name.clone(),
                name: name.to_string(),
                from: reference.from.clone(),
                rule: None,
                target: None,
                target_exists: false,
                resolved: false,
                reason: None,
            };
            let outcome: Result<(Skill, Option<String>), String> =
                if !names.insert(name.to_string()) {
                    // 重名不产生第二条登记（先到先得），但轨迹里要留下原因。
                    trace.reason = Some("duplicate-name".to_string());
                    skip(&mut report, tag, "duplicate-name");
                    report.refs.push(trace);
                    continue;
                } else {
                    match reference.from.as_deref() {
                        None => Err(NO_FROM.to_string()),
                        Some(from) => resolve_from(dir, &path, from, name, &mut trace, extra_roots),
                    }
                };

            match outcome {
                Ok((skill, warn)) => {
                    report.resolved += 1;
                    trace.resolved = true;
                    if let Some(reason) = warn {
                        skip(&mut report, tag, reason);
                    }
                    out.push(BridgedSkill {
                        skill,
                        plugin: manifest.name.clone(),
                        resolved: true,
                        from: reference.from.clone(),
                    });
                }
                Err(reason) => {
                    report.unresolved += 1;
                    trace.reason = Some(reason.clone());
                    skip(&mut report, tag, reason);
                    out.push(BridgedSkill {
                        skill: reference_skill(&manifest, name, &path),
                        plugin: manifest.name.clone(),
                        resolved: false,
                        from: reference.from.clone(),
                    });
                }
            }
            report.refs.push(trace);
        }
    }
    (out, report)
}

/// 把 `from` 解析为真实技能；失败返回原因字符串（由调用方登记）。
///
/// 解析规则（按 [`ANCHORS`] 顺序，命中即停）：
/// - 绝对路径一律拒绝；
/// - `目标 = 锚点 / from`；目标可以是
///   ① 技能文件（`SKILL.md`、`*.yaml`、`*.yml`），
///   ② 技能目录（内含 `SKILL.md`），
///   ③ **技能提供方目录**（内含 `<声明名>.yaml|yml` 或 `<声明名>/SKILL.md`，
///   对应 `dsh-skill-registry` 的 `from: "third_party/skills"` + 5 个声明名）；
/// - 安全边界：目标文件 canonicalize 后必须仍在**工作区根**（`plugins/` 的父目录）
///   或调用方给定的**应用技能根**之内，否则 `from-escapes-skill-root`。单看 `from`
///   可以带 `..`，但逃不出这些根，且只读取技能文件（`from-not-skill-file` 拒绝把任意文件当技能读）。
fn resolve_from(
    manifests_dir: &Path,
    manifest_path: &Path,
    from: &str,
    declared_name: &str,
    trace: &mut RefTrace,
    extra_roots: &[PathBuf],
) -> Result<(Skill, Option<String>), String> {
    let rel = Path::new(from);
    if rel.is_absolute() {
        return Err("absolute-from-rejected".to_string());
    }
    if declared_name.contains('/') || declared_name.contains('\\') || declared_name == ".." {
        return Err(format!("invalid-skill-name: {declared_name}"));
    }

    let manifest_dir = manifest_path.parent().unwrap_or(manifests_dir);
    let plugin_root = manifests_dir.parent().unwrap_or(manifests_dir);
    let workspace_root = plugin_root.parent().unwrap_or(plugin_root);

    let mut anchors: Vec<(&'static str, PathBuf)> = vec![
        ("manifest-dir", manifest_dir.to_path_buf()),
        ("plugin-root", plugin_root.to_path_buf()),
        ("workspace-root", workspace_root.to_path_buf()),
    ];
    for root in extra_roots {
        if !anchors.iter().any(|(_, p)| p == root) {
            anchors.push(("skills-root", root.clone()));
        }
    }

    let mut allowed: Vec<PathBuf> = Vec::with_capacity(PLUGIN_ROOT_HEADROOM + extra_roots.len());
    for root in std::iter::once(workspace_root).chain(extra_roots.iter().map(PathBuf::as_path)) {
        match root.canonicalize() {
            Ok(p) => allowed.push(p),
            Err(e) => {
                return Err(format!(
                    "from-unresolvable: 技能根不可解析（{}）: {e}",
                    root.display()
                ))
            }
        }
    }
    let inside = |p: &Path| allowed.iter().any(|root| p.starts_with(root));

    // 未命中时报告「最后尝试的那条路径」（技能根那条最贴近真实意图），
    // 让「文件缺失」有具体路径可查。
    for (rule, anchor) in &anchors {
        let target = anchor.join(rel);
        trace.target = Some(target.clone());
        trace.target_exists = target.exists();
        if !trace.target_exists {
            continue;
        }
        let Ok(canon_target) = target.canonicalize() else {
            return Err(format!("from-unresolvable: {}", display_path(&target)));
        };
        trace.target = Some(canon_target.clone());
        if !inside(&canon_target) {
            return Err(format!(
                "from-escapes-skill-root: {}",
                display_path(&target)
            ));
        }
        trace.rule = Some(rule);
        let (file, root) = pick_skill_file(&canon_target, declared_name)?;
        let Ok(canon_file) = file.canonicalize() else {
            return Err(format!("from-unresolvable: {}", display_path(&file)));
        };
        if !inside(&canon_file) {
            return Err(format!(
                "from-escapes-skill-root: {}",
                display_path(&canon_file)
            ));
        }
        let content = match std::fs::read_to_string(&file) {
            Ok(c) => c,
            Err(e) => return Err(format!("from-read-failed: {e}")),
        };
        let is_md = file.file_name().is_some_and(|n| n == "SKILL.md");
        let mut skill = if is_md {
            parse_skill_md(&file, &content, &root).map_err(|e| format!("from-parse-failed: {e}"))?
        } else {
            parse_skill_yaml(
                &file,
                &content,
                SkillSource::Local { path: file.clone() },
                ranks::USER,
            )
            .map_err(|e| format!("from-parse-failed: {e}"))?
        };
        // 来源统一落到真实技能文件（`skill_view` 的 kind/file_path 由此得来）：
        // `parse_skill_md` 默认返回 Builtin，不覆盖会让页面把已解析的技能显示成「引用」。
        skill.source = SkillSource::Local {
            path: PathBuf::from(display_path(&file)),
        };
        // 插件提供的技能属于用户层内容，不冒充系统内置。
        skill.rank = ranks::USER;
        // 插件契约以声明的 name 为准（`skill.get` 按声明名查找）；
        // 解析出的名字仅用于日志，不静默改名。
        let warn = if skill.name != declared_name {
            Some(format!("resolved-name-differs: {}", skill.name))
        } else {
            None
        };
        skill.name = declared_name.to_string();
        trace.target = Some(file);
        trace.target_exists = true;
        return Ok((skill, warn));
    }

    // 一条都没命中：把「尝试过哪些锚点」写进原因，避免只看到半截路径。
    let tried: Vec<&str> = anchors.iter().map(|(rule, _)| *rule).collect();
    Err(format!(
        "from-not-found: {}（已尝试锚点: {}）",
        trace
            .target
            .as_deref()
            .map(display_path)
            .unwrap_or_else(|| from.to_string()),
        tried.join(", ")
    ))
}

/// 把解析到的目标归一成「技能文件 + 技能根」。
///
/// 目标为目录时先看它是不是技能目录（`SKILL.md`），再看是不是**提供方目录**
/// （`<声明名>.yaml|yml` 或 `<声明名>/SKILL.md`）。三者都没有 → `from-has-no-skill-body`，
/// 报出目录本身而不是含糊的「找不到」。
fn pick_skill_file(target: &Path, declared_name: &str) -> Result<(PathBuf, PathBuf), String> {
    if target.is_file() {
        let is_skill_md = target.file_name().is_some_and(|n| n == "SKILL.md");
        let is_yaml = matches!(
            target.extension().and_then(|e| e.to_str()),
            Some("yaml") | Some("yml")
        );
        if !is_skill_md && !is_yaml {
            return Err(format!("from-not-skill-file: {}", display_path(target)));
        }
        let root = target.parent().unwrap_or(target).to_path_buf();
        return Ok((target.to_path_buf(), root));
    }
    let dir_skill = target.join("SKILL.md");
    if dir_skill.is_file() {
        return Ok((dir_skill, target.to_path_buf()));
    }
    for ext in ["yaml", "yml"] {
        let candidate = target.join(format!("{declared_name}.{ext}"));
        if candidate.is_file() {
            return Ok((candidate, target.to_path_buf()));
        }
    }
    let nested = target.join(declared_name).join("SKILL.md");
    if nested.is_file() {
        return Ok((nested, target.join(declared_name)));
    }
    Err(format!("from-has-no-skill-body: {}", display_path(target)))
}

/// 构造「仅引用」条目：没有 prompt 正文，描述如实标注。
fn reference_skill(
    manifest: &crate::plugins::manifest::PluginManifest,
    name: &str,
    manifest_path: &Path,
) -> Skill {
    Skill {
        name: name.to_string(),
        description: format!(
            "由插件 {} 声明的技能引用（清单未内联 prompt；如需执行请在技能目录提供同名实现）",
            manifest.name
        ),
        version: manifest.version.clone(),
        author: manifest.author.clone(),
        intent: Vec::new(),
        tools: Vec::new(),
        prompt_template: String::new(),
        dependencies: Vec::new(),
        source: SkillSource::Local {
            path: manifest_path.to_path_buf(),
        },
        rating: 0.0,
        uses: 0,
        rank: crate::skills::registry::ranks::DEFAULT,
    }
}

/// 覆盖报告视图（`skills.coverage.plugins`）。
pub fn report_json(report: &BridgeReport) -> serde_json::Value {
    let skipped: Vec<serde_json::Value> = report
        .skipped
        .iter()
        .take(30)
        .map(|(source, reason)| json!({ "source": source, "reason": reason }))
        .collect();
    // 逐条引用：10 条引用 0 条解析时，页面能直接看出是「写法不被接受」
    // 还是「文件没进产物」（target 存在与否 + 命中的锚点 + 原始 from）。
    let refs: Vec<serde_json::Value> = report
        .refs
        .iter()
        .take(50)
        .map(|r| {
            json!({
                "plugin": r.plugin,
                "name": r.name,
                "from": r.from,
                "rule": r.rule,
                "target": r.target.as_deref().map(display_path),
                "targetExists": r.target_exists,
                "resolved": r.resolved,
                "reason": r.reason,
            })
        })
        .collect();
    json!({
        "manifestsScanned": report.manifests_scanned,
        "refsTotal": report.refs_total,
        "resolved": report.resolved,
        "unresolved": report.unresolved,
        "skipped": skipped,
        "skippedTotal": report.skipped.len(),
        "refs": refs,
        "refsShown": refs.len(),
    })
}

// MAGIC-NUMBERS: 以下常量替代原先散落在调用点的裸数字。
/// 允许目录预分配：多留 1 个槽位给插件目录。
const PLUGIN_ROOT_HEADROOM: usize = 1;

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "marguerite_plugin_bridge_{tag}_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("manifests")).unwrap();
        dir
    }

    /// 复刻仓库布局：`<root>/plugins/manifests`（清单）+ `<root>/third_party/skills`（提供方）。
    fn repo(tag: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "marguerite_plugin_bridge_repo_{tag}_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("plugins/manifests")).unwrap();
        root
    }

    #[test]
    fn ref_without_from_is_honest_reference() {
        let dir = temp("ref");
        std::fs::write(
            dir.join("manifests/p.plugin.json"),
            r#"{"name":"p","version":"1.2.3","description":"d","skills":[{"name":"ghost-skill"}]}"#,
        )
        .unwrap();
        let (skills, report) = collect(Some(&dir.join("manifests")));
        assert_eq!(skills.len(), 1);
        assert!(!skills[0].resolved);
        assert!(
            skills[0].skill.prompt_template.is_empty(),
            "引用型不得伪造 prompt"
        );
        assert!(skills[0].skill.description.contains("技能引用"));
        assert_eq!(report.unresolved, 1);
        assert_eq!(report.resolved, 0);
        // 「没写 from」必须留下原因：此前 unresolved=1 但 skipped=0，页面只看得到数字。
        assert!(
            report.skipped.iter().any(|(_, r)| r.starts_with("no-from")),
            "缺 from 必须记原因: {:?}",
            report.skipped
        );
        assert_eq!(report.refs.len(), 1);
        assert!(report.refs[0]
            .reason
            .as_deref()
            .is_some_and(|r| r.starts_with("no-from")));
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn ref_with_from_resolves_real_skill_md() {
        let dir = temp("resolve");
        let skill_dir = dir.join("my-skill");
        std::fs::create_dir_all(&skill_dir).unwrap();
        std::fs::write(
            skill_dir.join("SKILL.md"),
            "---\nname: real-skill\ndescription: 真实技能\nversion: 9.9.9\n---\n\n正文内容\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("manifests/p.plugin.json"),
            r#"{"name":"p","version":"1.0.0","description":"d","skills":[{"name":"alias","from":"../my-skill"}]}"#,
        )
        .unwrap();
        let (skills, report) = collect(Some(&dir.join("manifests")));
        assert_eq!(skills.len(), 1);
        assert!(skills[0].resolved);
        assert_eq!(skills[0].skill.name, "alias", "以插件声明名为准");
        assert!(skills[0].skill.prompt_template.contains("正文内容"));
        assert_eq!(report.resolved, 1);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn traversal_from_is_rejected() {
        // 工作区根 = dir/workspace；越界技能 = dir/outside（真实存在，才能命中逃逸校验
        // 而不是 from-not-found）。`../../../outside` 从清单目录出发正好落在工作区根外。
        let dir = temp("traversal");
        let workspace = dir.join("workspace");
        std::fs::create_dir_all(workspace.join("plugins/manifests")).unwrap();
        let outside = dir.join("outside");
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(
            outside.join("SKILL.md"),
            "---\nname: outside\ndescription: 越界\n---\n正文\n",
        )
        .unwrap();
        std::fs::write(
            workspace.join("plugins/manifests/p.plugin.json"),
            r#"{"name":"p","version":"1.0.0","description":"d","skills":[{"name":"evil","from":"../../../outside"}]}"#,
        )
        .unwrap();
        let (skills, report) = collect(Some(&workspace.join("plugins/manifests")));
        assert_eq!(skills.len(), 1);
        assert!(!skills[0].resolved, "越界技能必须退化为引用");
        assert!(
            report
                .skipped
                .iter()
                .any(|(_, r)| r.contains("from-escapes-skill-root")),
            "越过工作区根必须如实拒绝: {:?}",
            report.skipped
        );
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn absolute_from_is_rejected() {
        let dir = temp("absolute");
        let abs = dir.join("my-skill").join("SKILL.md");
        std::fs::create_dir_all(abs.parent().unwrap()).unwrap();
        std::fs::write(&abs, "---\nname: abs\ndescription: d\n---\n正文\n").unwrap();
        let json = serde_json::json!({
            "name": "p", "version": "1", "description": "d",
            "skills": [{ "name": "abs", "from": abs.display().to_string() }],
        });
        std::fs::write(dir.join("manifests/p.plugin.json"), json.to_string()).unwrap();
        let (_, report) = collect(Some(&dir.join("manifests")));
        assert!(report
            .skipped
            .iter()
            .any(|(_, r)| r == "absolute-from-rejected"));
        std::fs::remove_dir_all(dir).ok();
    }

    /// `from` 指向**提供方目录**（内含 `<声明名>.yaml`），且该目录在**工作区根**下：
    /// 这正是 `dsh-skill-registry` 的 5 条 `from: "third_party/skills"` 的写法。
    #[test]
    fn provider_dir_yaml_resolves_by_declared_name() {
        let root = repo("provider");
        let provider = root.join("third_party/skills");
        std::fs::create_dir_all(&provider).unwrap();
        std::fs::write(
            provider.join("tdd.yaml"),
            "name: tdd-discipline\ndescription: 测试先行\nversion: \"1.0.0\"\nprompt_template: \"先写失败用例\"\n",
        )
        .unwrap();
        std::fs::write(
            root.join("plugins/manifests/p.plugin.json"),
            r#"{"name":"p","version":"1.0.0","description":"d","skills":[{"name":"tdd","from":"third_party/skills"}]}"#,
        )
        .unwrap();
        let (skills, report) = collect(Some(&root.join("plugins/manifests")));
        assert_eq!(
            report.resolved, 1,
            "提供方目录 + 声明名 必须能解析: {:?}",
            report.skipped
        );
        assert_eq!(skills[0].skill.name, "tdd", "以插件声明名为准");
        assert!(skills[0].skill.prompt_template.contains("先写失败用例"));
        assert_eq!(report.refs[0].rule, Some("workspace-root"));
        assert!(report.refs[0].target_exists);
        std::fs::remove_dir_all(root).ok();
    }

    /// 安装版布局：清单在 `<install>/resources/plugins/manifests`，技能在 `<install>/skills`，
    /// 两者不在同一棵树。只有把「应用技能根」传进来才解析得到。
    #[test]
    fn installed_layout_resolves_from_skills_root() {
        let base = temp("installed");
        let install = base.join("install");
        std::fs::create_dir_all(install.join("resources/plugins/manifests")).unwrap();
        std::fs::create_dir_all(install.join("skills")).unwrap();
        std::fs::write(
            install.join("skills/dsh-market-list.yaml"),
            "name: dsh-market-list\ndescription: d\nversion: \"1\"\nprompt_template: \"正文\"\n",
        )
        .unwrap();
        std::fs::write(
            install.join("resources/plugins/manifests/p.plugin.json"),
            r#"{"name":"dsh-market","version":"1","description":"d","skills":[{"name":"dsh-market-list","from":"skills"}]}"#,
        )
        .unwrap();
        let manifests = install.join("resources/plugins/manifests");

        // 不给额外根：安装版布局下必然解析不到，证明这个锚点不是摆设。
        let (_, bare) = collect(Some(&manifests));
        assert_eq!(bare.resolved, 0);
        assert!(bare.refs[0]
            .reason
            .as_deref()
            .is_some_and(|r| r.starts_with("from-not-found")));

        let (skills, report) = collect_with_roots(Some(&manifests), std::slice::from_ref(&install));
        assert_eq!(report.resolved, 1);
        assert_eq!(report.refs[0].rule, Some("skills-root"));
        assert!(!skills[0].skill.prompt_template.is_empty());
        std::fs::remove_dir_all(base).ok();
    }

    /// `from` 指向一个真实存在的目录，但里面没有该名字的技能正文：
    /// 原因必须报出这个目录，而不是含糊的「not-found」。
    #[test]
    fn existing_dir_without_skill_body_reports_the_dir() {
        let root = repo("nobody");
        std::fs::write(
            root.join("plugins/manifests/p.plugin.json"),
            r#"{"name":"p","version":"1.0.0","description":"d","skills":[{"name":"nope","from":".."}]}"#,
        )
        .unwrap();
        let (_, report) = collect(Some(&root.join("plugins/manifests")));
        assert_eq!(report.unresolved, 1);
        let reason = &report.refs[0].reason.as_deref().unwrap();
        assert!(
            reason.starts_with("from-has-no-skill-body: "),
            "必须点名存在但无正文的目录: {reason}"
        );
        // Windows canonicalize 会带 `\\?\` 前缀，比较前剥掉。
        let plain = reason.trim_start_matches(r"\\?\");
        assert!(
            plain.contains(&root.join("plugins").display().to_string()),
            "{reason}"
        );
        assert!(report.refs[0].target_exists);
        std::fs::remove_dir_all(root).ok();
    }

    /// 目标完全不存在：原因里必须有**具体路径**（可据此判断是打包漏拷）。
    #[test]
    fn missing_target_reports_concrete_path() {
        let root = repo("missing");
        std::fs::write(
            root.join("plugins/manifests/p.plugin.json"),
            r#"{"name":"p","version":"1.0.0","description":"d","skills":[{"name":"ghost","from":"third_party/skills"}]}"#,
        )
        .unwrap();
        let (_, report) = collect(Some(&root.join("plugins/manifests")));
        let expected = root.join("third_party/skills");
        let reason = report.refs[0].reason.as_deref().unwrap();
        assert!(reason.starts_with("from-not-found: "), "{reason}");
        assert!(
            reason.contains(&expected.display().to_string()),
            "缺失路径必须可见（期望含 {}）: {reason}",
            expected.display()
        );
        assert!(!report.refs[0].target_exists);
        std::fs::remove_dir_all(root).ok();
    }

    /// 复刻仓库当前形态的 9 条引用：5 条 `third_party/skills` + 4 条 `skills`。
    /// （`echo` 的类别错位声明已移除，不再进入分母。）
    #[test]
    fn repo_shaped_refs_resolve_all_provider_skills() {
        let root = repo("tenrefs");
        let provider = root.join("third_party/skills");
        std::fs::create_dir_all(&provider).unwrap();
        for name in [
            "engineering-discipline",
            "tdd",
            "systematic-debugging",
            "verification-before-completion",
            "write-plan-first",
        ] {
            std::fs::write(
                provider.join(format!("{name}.yaml")),
                format!("name: {name}\ndescription: d\nversion: \"1\"\nprompt_template: \"{name} 正文\"\n"),
            )
            .unwrap();
        }
        // `dsh-market` 的正文住在技能目录（`from: "skills"`），不在清单目录。
        let skills_dir = root.join("skills");
        std::fs::create_dir_all(&skills_dir).unwrap();
        for name in [
            "dsh-market-list",
            "dsh-market-search",
            "dsh-market-install",
            "dsh-market-upgrade",
        ] {
            std::fs::write(
                skills_dir.join(format!("{name}.yaml")),
                format!("name: {name}\ndescription: d\nversion: \"1\"\nprompt_template: \"{name} 正文\"\n"),
            )
            .unwrap();
        }
        let registry = serde_json::json!({
            "name": "dsh-skill-registry", "version": "0.1.0", "description": "d",
            "skills": [
                {"name":"engineering-discipline","from":"third_party/skills"},
                {"name":"tdd","from":"third_party/skills"},
                {"name":"systematic-debugging","from":"third_party/skills"},
                {"name":"verification-before-completion","from":"third_party/skills"},
                {"name":"write-plan-first","from":"third_party/skills"},
            ],
        });
        std::fs::write(
            root.join("plugins/manifests/dsh-skill-registry.plugin.json"),
            registry.to_string(),
        )
        .unwrap();
        std::fs::write(
            root.join("plugins/manifests/dsh-market.plugin.json"),
            serde_json::json!({
                "name": "dsh-market", "version": "0.1.0", "description": "d",
                "skills": [
                    {"name":"dsh-market-list","from":"skills"},
                    {"name":"dsh-market-search","from":"skills"},
                    {"name":"dsh-market-install","from":"skills"},
                    {"name":"dsh-market-upgrade","from":"skills"},
                ],
            })
            .to_string(),
        )
        .unwrap();
        // `echo` 是 MCP 工具不是技能：清单保留插件、但不再声明 skills。
        std::fs::write(
            root.join("plugins/manifests/echo-mcp.plugin.json"),
            r#"{"name":"echo-mcp","version":"0.1.0","description":"d","mcp":{"command":"python","args":["server.py"]}}"#,
        )
        .unwrap();

        let (skills, report) = collect(Some(&root.join("plugins/manifests")));
        assert_eq!(report.manifests_scanned, 3);
        assert_eq!(report.refs_total, 9, "与页面读数同口径");
        assert_eq!(report.refs.len(), 9, "每条引用都要有轨迹");
        assert_eq!(
            report.resolved, 9,
            "5 条 third_party + 4 条 skills 必须全部解析"
        );
        assert_eq!(report.unresolved, 0);
        assert!(
            report.skipped.is_empty(),
            "不应再有措辞含糊的跳过: {:?}",
            report.skipped
        );
        let resolved_prompts = skills
            .iter()
            .filter(|s| s.resolved)
            .filter(|s| !s.skill.prompt_template.is_empty())
            .count();
        assert_eq!(resolved_prompts, 9);
        // 逐条轨迹必须能说清「按哪个锚点、落到哪个文件」。
        assert!(report
            .refs
            .iter()
            .all(|r| r.resolved && r.reason.is_none() && r.rule == Some("workspace-root")));
        // JSON 视图（页面消费的形状）必须带 refs 且逐条可读。
        let view = report_json(&report);
        assert_eq!(view["refsTotal"], 9);
        assert_eq!(view["resolved"], 9);
        assert_eq!(view["refsShown"], 9);
        assert!(view["refs"][0]["from"].is_string());
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn duplicate_names_keep_first() {
        let dir = temp("dup");
        std::fs::write(
            dir.join("manifests/a.plugin.json"),
            r#"{"name":"a","version":"1","description":"d","skills":[{"name":"same"}]}"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("manifests/b.plugin.json"),
            r#"{"name":"b","version":"1","description":"d","skills":[{"name":"same"}]}"#,
        )
        .unwrap();
        let (skills, report) = collect(Some(&dir.join("manifests")));
        assert_eq!(skills.len(), 1);
        assert_eq!(skills[0].plugin, "a");
        assert!(report.skipped.iter().any(|(_, r)| r == "duplicate-name"));
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn missing_manifests_dir_is_empty_not_error() {
        let (skills, report) = collect(None);
        assert!(skills.is_empty());
        assert_eq!(report.refs_total, 0);
        let (skills, report) = collect(Some(Path::new("Z:/definitely/not/here")));
        assert!(skills.is_empty());
        assert_eq!(report.skipped.len(), 1);
    }

    /// 真实仓库清单（git 里随 `plugins/` 发布）：每条引用都必须有轨迹；
    /// 本机存在 `third_party/skills` 时，5 条提供方引用必须全部落地。
    /// 干净检出（third_party 被 .gitignore 排除）只校验「轨迹完整」。
    #[test]
    fn repo_manifests_have_a_trace_for_every_ref() {
        let manifests = Path::new(env!("CARGO_MANIFEST_DIR")).join("../plugins/manifests");
        if !manifests.is_dir() {
            return;
        }
        let (_, report) = collect(Some(&manifests));
        assert_eq!(report.refs.len(), report.refs_total);
        assert_eq!(report.resolved + report.unresolved, report.refs_total);
        if manifests.join("../../third_party/skills").is_dir()
            && manifests.join("../../skills").is_dir()
        {
            assert_eq!(
                report.resolved, report.refs_total,
                "仓库布局下 9 条引用必须全部解析: {:?}",
                report.skipped
            );
        }
    }
}
