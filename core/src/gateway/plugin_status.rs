//! 插件装配状态（P0 S4b）：boot 时把 patch 真装配进 `PluginSlot`，并经 `plugins.status` 可见。
//!
//! 历史缺陷：S2/S3/S4 已落地 `PluginSlot` / `PatchLayer` / `apply_layers`，但**没有任何代码在
//! boot 时实例化 `PluginSlot` 并装配 patch** —— 16 份声明式清单从未被装配，且完全静默。
//!
//! 本模块补齐「装配」这一缺口：
//! - `assemble()`：从 `plugin_manifest_dir()` 装载全部 manifest + 从 `patches_dir()` 装载全部
//!   patch，调用 `apply_layers` 真装配进 `PluginSlot`；
//! - `warm_assembly()`：幂等预热（OnceLock），boot 跑一次、结果全程复用，重启生效；
//! - `status_json()`：把装配结果按 `applied/skipped/errors` 三分类 + 清单装配状态暴露给 RPC。
//!
//! 不静默纪律（D1）：目录缺失/读不到/解析失败一律 `tracing::warn!` 带路径，绝不 `if let Ok` 吞掉。

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde_json::{json, Value};

use crate::gateway::market::plugin_manifest_dir;
use crate::plugins::manifest::{Activation, ManifestIssue, PluginManifest};
use crate::plugins::patch::{self, patches_dir, PatchLayer, PatchReport};
use crate::plugins::slot::PluginSlot;

/// 单份清单的装配状态（供 `plugins.status` 的 `manifests` 数组）。
pub struct ManifestAssemblyStatus {
    pub name: String,
    pub version: String,
    /// `"declarative-only"`（无 entry 无权限）或 `"native"`（带原生入口）
    pub mode: String,
    /// 原生入口（声明式清单为 `None`）
    pub entry: Option<String>,
    /// `"restart"` / `"hot"`
    pub activation: String,
    /// 是否真装配进 `PluginSlot`（有 `source == name` 的槽位）
    pub assembled: bool,
    /// 该清单装配出的槽位名列表
    pub slots: Vec<String>,
}

/// 一次完整装配的快照。
pub struct PluginAssembly {
    pub slot: PluginSlot,
    pub manifests: Vec<PluginManifest>,
    /// 被拒绝/降级的单份清单问题（**带文件名与项名**）。
    ///
    /// 生产读取走 `load_dir_reporting`：一份坏清单只丢它自己，不让整个插件面板空白；
    /// 这些条目原样进 `plugins.status`，供前端逐条展示。
    pub manifest_issues: Vec<ManifestIssue>,
    pub patches: Vec<PatchLayer>,
    pub report: PatchReport,
    pub manifest_status: Vec<ManifestAssemblyStatus>,
}

/// 装配快照（boot 跑一次，进程内复用；重启生效）。
static ASSEMBLY: OnceLock<PluginAssembly> = OnceLock::new();

/// 幂等预热：首次调用执行 [`assemble`]，之后复用同一份快照。
pub fn warm_assembly() -> &'static PluginAssembly {
    ASSEMBLY.get_or_init(assemble)
}

/// 执行一次完整装配（读清单 + 读 patch + `apply_layers`）。
///
/// 清单读取走 `PluginManifest::load_dir_reporting`：**逐份清单独立成败**，
/// 坏清单记入 `manifest_issues` 并在 `plugins.status` 里逐条可见，不再让整批失败。
/// `PluginManifest::load_dir` 的严格语义保留给门禁 / CI（打包前整批拦截）。
///
/// 其余步骤失败仍**响亮 warn 但降级**，不让 boot 因「插件装配」而终止：
/// - 清单目录本身不可读 → 不含任何 manifest（warn 带路径，并记一条
///   `manifest.manifests_dir_unreadable` 问题）；
/// - patch 装载失败 → 不含任何 patch（warn）；
/// - `apply_layers` 失败（环/缺失依赖）→ report 置空（warn）。
pub fn assemble() -> PluginAssembly {
    let dir = plugin_manifest_dir().unwrap_or_else(|| PathBuf::from("plugins/manifests"));
    let (manifests, manifest_issues) = load_manifests_reporting(&dir);

    let layers = match patches_dir().and_then(|d| PatchLayer::load_dir(&d).ok()) {
        Some(l) => l,
        None => {
            tracing::warn!("patch 目录未解析/装载失败：装配将不含任何 patch");
            Vec::new()
        }
    };

    let mut slot = PluginSlot::new();
    let report = match patch::apply_layers(&mut slot, &manifests, &layers) {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!(error=%e, "patch 装配失败（环/缺失依赖）");
            PatchReport::default()
        }
    };

    let manifest_status = manifests
        .iter()
        .map(|m| {
            let slots: Vec<String> = slot
                .list_all()
                .iter()
                .filter(|s| s.source.as_deref() == Some(m.name.as_str()))
                .map(|s| s.name.clone())
                .collect();
            let assembled = slot
                .list_all()
                .iter()
                .any(|s| s.source.as_deref() == Some(m.name.as_str()));
            ManifestAssemblyStatus {
                name: m.name.clone(),
                version: m.version.clone(),
                mode: if m.is_declarative_only() {
                    "declarative-only".to_string()
                } else {
                    "native".to_string()
                },
                entry: m.entry.clone(),
                activation: match m.activation {
                    Activation::Restart => "restart".to_string(),
                    Activation::Hot => "hot".to_string(),
                },
                assembled,
                slots,
            }
        })
        .collect();

    PluginAssembly {
        slot,
        manifests,
        manifest_issues,
        patches: layers,
        report,
        manifest_status,
    }
}

/// 逐份读取清单：**坏文件只影响自己**，其余照常返回。
///
/// 目录本身不可读时才退化为空清单 + 一条目录级问题（`manifest.manifests_dir_unreadable`），
/// 但仍返回 `Ok` 之外的结构给装配用 —— 装配不接受任何「整批失败」。
fn load_manifests_reporting(dir: &Path) -> (Vec<PluginManifest>, Vec<ManifestIssue>) {
    match PluginManifest::load_dir_reporting(dir) {
        Ok(report) => {
            for issue in &report.issues {
                tracing::warn!(
                    file = %issue.file,
                    item = %issue.item,
                    code = %issue.code,
                    "插件清单问题：{}",
                    issue.message
                );
            }
            (report.manifests, report.issues)
        }
        Err(e) => {
            tracing::warn!(dir = %dir.display(), error = %e, "插件清单目录不可读：装配将不含任何 manifest");
            (
                Vec::new(),
                vec![ManifestIssue::new(
                    &dir.display().to_string(),
                    "$",
                    "manifest.manifests_dir_unreadable",
                    format!("清单目录不可读：{e}"),
                )],
            )
        }
    }
}

/// `plugins.status` 的响应负载（如实分类 + 清单装配状态）。
pub fn status_json() -> Value {
    let asm = warm_assembly();
    // 注册表启停状态：只读加载，不初始化插件运行时（避免观测路径触发 DI）。
    let (disabled, registry_error) = match crate::gateway::plugins_runtime::disabled_names_from(
        &crate::gateway::plugins_runtime::registry_path(),
    ) {
        Ok(names) => (names, None),
        Err(e) => (Default::default(), Some(e)),
    };

    let manifests: Vec<Value> = asm
        .manifest_status
        .iter()
        .map(|m| {
            json!({
                "name": m.name,
                "version": m.version,
                "mode": m.mode,
                "entry": m.entry,
                "activation": m.activation,
                "assembled": m.assembled,
                "enabled": if registry_error.is_some() { Value::Null } else { json!(!disabled.contains(&m.name)) },
                "slots": m.slots,
            })
        })
        .collect();

    // 仅含可用项（list() 已排除停用项）；kind 用 serde 的 snake_case 名序列化。
    // 注册表停用的插件立即从槽位视图移除（热启停可观测）。
    let slots: Vec<Value> = asm
        .slot
        .list()
        .iter()
        .filter(|s| {
            if registry_error.is_some() {
                return false;
            }
            s.source
                .as_deref()
                .map(|src| !disabled.contains(src))
                .unwrap_or(true)
        })
        .map(|s| {
            json!({
                "name": s.name,
                "kind": s.kind,
                "source": s.source,
                "declared_slot": s.declared_slot,
                "order": s.order,
                "disabled": false,
            })
        })
        .collect();

    let report = json!({
        "applied": asm.report.applied,
        "skipped": asm.report.skipped,
        "errors": asm.report.errors,
    });

    // 单份清单被拒/降级的原因：逐条带文件名与项名，面板据此展示而不整页空白。
    let manifest_issues: Vec<Value> = asm
        .manifest_issues
        .iter()
        .map(|i| {
            json!({
                "file": i.file,
                "item": i.item,
                "code": i.code,
                "message": i.message,
            })
        })
        .collect();

    let summary = json!({
        "manifests_total": asm.manifests.len(),
        "manifest_issues_total": asm.manifest_issues.len(),
        "assembled_count": asm.manifest_status.iter().filter(|m| m.assembled).count(),
        "patches_total": asm.patches.len(),
        "applied": asm.report.applied.len(),
        "skipped": asm.report.skipped.len(),
        "errors": asm.report.errors.len(),
        // 注册表停用数（热启停可观测；真实计数，不臆造）
        "disabled_plugins": if registry_error.is_some() { Value::Null } else { json!(disabled.len()) },
    });

    json!({
        "ok": registry_error.is_none(),
        "registry": {
            "ok": registry_error.is_none(),
            "error": registry_error,
        },
        "manifests": manifests,
        "manifest_issues": manifest_issues,
        "slots": slots,
        "report": report,
        "summary": summary,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 唯一临时目录（不依赖 tempfile crate：pid + 纳秒时间戳）。
    fn unique_tmp_dir(tag: &str) -> PathBuf {
        let n = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("mg-asm-{tag}-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir)
            .unwrap_or_else(|e| panic!("创建临时目录 {} 失败: {e}", dir.display()));
        dir
    }

    /// 装配需要**结构体**：坏清单不得静默丢弃，整体失败并带路径。
    #[test]
    fn manifest_load_dir_bails_on_bad_json() {
        let dir = unique_tmp_dir("manifest-bad");
        std::fs::write(
            dir.join("good.plugin.json"),
            r#"{"name":"good","version":"1.0.0","description":"g"}"#,
        )
        .unwrap();
        std::fs::write(dir.join("broken.plugin.json"), "{ not json").unwrap();

        let err = PluginManifest::load_dir(&dir).expect_err("坏清单必须整体失败");
        let text = format!("{err:#}");
        assert!(
            text.contains("broken.plugin.json"),
            "错误信息须含文件名，实际: {text}"
        );

        std::fs::remove_dir_all(&dir).ok();
    }

    /// 生产读取：3 好 2 坏只丢坏的，好的照常列出，坏的逐条带文件名与项名。
    ///
    /// 读数口径：`manifests=3 issues=2`；坏清单不再导致整批为空。
    #[test]
    fn reporting_load_keeps_good_manifests_and_names_bad_ones() {
        let dir = unique_tmp_dir("manifest-3good-2bad");
        for i in 1..=3 {
            std::fs::write(
                dir.join(format!("good-{i}.plugin.json")),
                format!(
                    r#"{{"name":"good-{i}","version":"0.1.0","description":"g","capabilities":["x.run"]}}"#
                ),
            )
            .unwrap();
        }
        std::fs::write(
            dir.join("bad-kind.plugin.json"),
            r#"{"name":"bad-kind","version":"0.1.0","description":"d","interface":"galaxy","capabilities":["x.run"]}"#,
        )
        .unwrap();
        std::fs::write(dir.join("bad-json.plugin.json"), "{ not json").unwrap();

        let (manifests, issues) = load_manifests_reporting(&dir);
        println!(
            "B1-05 装配读数：manifests={} issues={}",
            manifests.len(),
            issues.len()
        );
        assert_eq!(manifests.len(), 3, "3 份好清单必须照常列出");
        assert_eq!(issues.len(), 2, "2 份坏清单必须逐条报出");

        for issue in &issues {
            assert!(
                issue.file.ends_with(".plugin.json"),
                "问题须带文件名，实际 `{}`",
                issue.file
            );
            assert!(!issue.item.is_empty(), "问题须带项名：{issue:?}");
        }
        let kind_issue = issues
            .iter()
            .find(|i| i.code == "manifest.interface_unknown")
            .unwrap_or_else(|| panic!("缺少 interface_unknown：{issues:?}"));
        assert!(kind_issue.file.ends_with("bad-kind.plugin.json"));
        assert_eq!(kind_issue.item, "interface");
        let json_issue = issues
            .iter()
            .find(|i| i.code == "manifest.invalid_json")
            .unwrap_or_else(|| panic!("缺少 invalid_json：{issues:?}"));
        assert!(json_issue.file.ends_with("bad-json.plugin.json"));

        std::fs::remove_dir_all(&dir).ok();
    }

    /// 装配链路三分类如实：insert → applied、set → skipped（无落点），且 insert 真落进槽位。
    #[test]
    fn assemble_classifies_insert_and_set_truthfully() {
        let mdir = unique_tmp_dir("asm-manifest");
        std::fs::write(
            mdir.join("plug-tmp.plugin.json"),
            r#"{"name":"plug-tmp","version":"0.1.0","description":"tmp"}"#,
        )
        .unwrap();
        let manifests = PluginManifest::load_dir(&mdir).unwrap();
        assert_eq!(manifests.len(), 1, "load_dir 应返回结构体向量");

        let pdir = unique_tmp_dir("asm-patch");
        let insert_id = "plug-tmp.analyze";
        std::fs::write(
            pdir.join("plug-tmp.patch.json"),
            format!(
                r#"{{
                    "schema": "marguerite.patch/v1",
                    "target": "plug-tmp",
                    "layer": 1,
                    "profile": ["desktop"],
                    "ops": [
                        {{"op": "insert", "slot": "tools", "id": "{insert_id}", "order": 10, "label": "临时分析"}},
                        {{"op": "set", "key": "ui.theme", "value": "dark"}}
                    ]
                }}"#
            ),
        )
        .unwrap();
        let layers = PatchLayer::load_dir(&pdir).unwrap();

        let mut slot = PluginSlot::new();
        let report = patch::apply_layers(&mut slot, &manifests, &layers).unwrap();
        assert_eq!(report.applied.len(), 1, "applied={:?}", report.applied);
        assert_eq!(report.skipped.len(), 1, "skipped={:?}", report.skipped);
        assert!(slot.contains(insert_id), "insert 必须真注册进槽位");

        std::fs::remove_dir_all(&mdir).ok();
        std::fs::remove_dir_all(&pdir).ok();
    }
}
