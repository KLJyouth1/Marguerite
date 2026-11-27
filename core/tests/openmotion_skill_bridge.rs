//! OpenMotion 适配的装配门禁：清单声明的技能必须真的能从仓库 `skills/` 解析出正文。
//!
//! 只验证“接线”，不验证审片质量；脚本行为由
//! `skills/openmotion-director/scripts/test_openmotion.py` 覆盖。

use std::path::PathBuf;

use marguerite_core::skills::plugin_bridge;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("core 的父目录是仓库根")
        .to_path_buf()
}

#[test]
fn openmotion_manifest_resolves_its_skill_body() {
    let root = repo_root();
    let manifests = root.join("plugins").join("manifests");
    let (bridged, report) =
        plugin_bridge::collect_with_roots(Some(&manifests), std::slice::from_ref(&root));

    let entry = bridged
        .iter()
        .find(|b| b.skill.name == "openmotion-director")
        .unwrap_or_else(|| {
            panic!(
                "清单未桥接出 openmotion-director；skipped={:?}",
                report.skipped
            )
        });
    assert!(
        entry.resolved,
        "openmotion-director 只登记成引用、没有解析正文；skipped={:?}",
        report.skipped
    );
    assert_eq!(entry.plugin, "openmotion-director");
    assert!(
        entry.skill.prompt_template.contains("OpenMotion"),
        "技能正文没被读入：{}",
        entry
            .skill
            .prompt_template
            .chars()
            .take(120)
            .collect::<String>()
    );
    assert!(
        entry.skill.prompt_template.contains("openmotion.py")
            || entry.skill.prompt_template.contains("motion_audit"),
        "技能正文应指向可执行审片脚本"
    );
    assert!(
        report.resolved >= 1,
        "bridge report 应至少有 1 条 resolved：{report:?}"
    );
}
