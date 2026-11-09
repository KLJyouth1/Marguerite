use std::fs;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use marguerite_impact::{
    parse_source, render_report, ImpactIndex, Relation, ResidentIndex, SymbolKind,
};

fn names(report: &[marguerite_impact::Impact]) -> Vec<(&str, usize)> {
    report
        .iter()
        .map(|item| (item.symbol.name.as_str(), item.depth))
        .collect()
}

#[test]
fn extracts_rust_definitions_methods_and_imports() {
    let parsed = parse_source(
        "src/lib.rs",
        r#"
use crate::domain::{helper as h, Config};
pub struct Store;
pub trait Repository { fn load(&self) -> Config; }
pub fn run() { h(); }
"#,
    )
    .unwrap();

    assert!(parsed
        .symbols
        .iter()
        .any(|s| s.name == "Store" && s.kind == SymbolKind::Struct && s.public));
    assert!(parsed
        .symbols
        .iter()
        .any(|s| s.name == "Repository" && s.kind == SymbolKind::Trait));
    assert!(parsed.symbols.iter().any(|s| s.name == "load"
        && s.kind == SymbolKind::Method
        && s.container.as_deref() == Some("Repository")));
    assert!(parsed
        .symbols
        .iter()
        .any(|s| s.name == "run" && s.kind == SymbolKind::Function));
    assert!(parsed
        .imports
        .iter()
        .any(|i| i.source == "crate::domain" && i.imported == "helper" && i.local == "h"));
}

#[test]
fn extracts_typescript_interfaces_classes_and_arrow_functions() {
    let parsed = parse_source(
        "src/client.ts",
        r#"
import { helper as h } from './util';
export interface Api { load(): void; }
export class Client { start(): void { h(); } }
export const arrow = async () => { h(); };
"#,
    )
    .unwrap();

    assert!(parsed
        .symbols
        .iter()
        .any(|s| s.name == "Api" && s.kind == SymbolKind::Interface));
    assert!(parsed
        .symbols
        .iter()
        .any(|s| s.name == "Client" && s.kind == SymbolKind::Class));
    assert!(parsed
        .symbols
        .iter()
        .any(|s| s.name == "start" && s.kind == SymbolKind::Method));
    assert!(parsed
        .symbols
        .iter()
        .any(|s| s.name == "arrow" && s.kind == SymbolKind::Function && s.public));
    assert_eq!(parsed.imports[0].source, "./util");
    assert_eq!(parsed.imports[0].local, "h");
}

#[test]
fn extracts_vue_script_with_original_line_numbers() {
    let parsed = parse_source(
        "src/App.vue",
        r#"<template><button @click="load">load</button></template>
<script setup lang="ts">
import { helper } from './util'
const load = () => { helper() }
</script>
"#,
    )
    .unwrap();

    let load = parsed.symbols.iter().find(|s| s.name == "load").unwrap();
    assert_eq!(load.kind, SymbolKind::Function);
    assert_eq!(load.line, 4);
    assert_eq!(parsed.imports[0].source, "./util");
}

#[test]
fn extracts_python_classes_methods_and_relative_imports() {
    let parsed = parse_source(
        "pkg/service.py",
        r#"
from .util import helper as h
class Service:
    def run(self):
        return h()
def public_entry():
    return h()
def _private():
    pass
"#,
    )
    .unwrap();

    assert!(parsed
        .symbols
        .iter()
        .any(|s| s.name == "Service" && s.kind == SymbolKind::Class));
    assert!(parsed.symbols.iter().any(|s| s.name == "run"
        && s.kind == SymbolKind::Method
        && s.container.as_deref() == Some("Service")));
    assert!(parsed
        .symbols
        .iter()
        .any(|s| s.name == "public_entry" && s.public));
    assert!(parsed
        .symbols
        .iter()
        .any(|s| s.name == "_private" && !s.public));
    assert_eq!(parsed.imports[0].source, ".util");
}

#[test]
fn walks_forward_and_reverse_edges_for_exactly_two_levels() {
    let index = ImpactIndex::from_sources(&[
        ("src/api.ts", "export function base() { return 1; }"),
        (
            "src/middle.ts",
            "import { base } from './api'; export function middle() { return base(); }",
        ),
        (
            "src/entry.ts",
            "import { middle } from './middle'; export function entry() { return middle(); }",
        ),
        ("src/other.ts", "export function base() { return 99; }"),
    ])
    .unwrap();

    let reverse = index.query("src/api.ts", "base", 2).unwrap();
    assert_eq!(
        names(&reverse.dependents),
        vec![("middle", 1), ("entry", 2)]
    );
    assert_eq!(reverse.files[0].relation, Relation::Modified);
    assert!(reverse
        .files
        .iter()
        .any(|f| f.file == "src/middle.ts" && f.relation == Relation::Direct));
    assert!(reverse
        .files
        .iter()
        .any(|f| f.file == "src/entry.ts" && f.relation == Relation::Indirect));
    assert!(!reverse
        .dependents
        .iter()
        .any(|i| i.symbol.file == "src/other.ts"));

    let forward = index.query("src/entry.ts", "entry", 2).unwrap();
    assert_eq!(
        names(&forward.dependencies),
        vec![("middle", 1), ("base", 2)]
    );
}

#[test]
fn resolves_rust_use_and_python_relative_imports() {
    let rust = ImpactIndex::from_sources(&[
        ("src/lib.rs", "mod util; pub fn run() { util::base(); }"),
        ("src/util.rs", "pub fn base() {}"),
    ])
    .unwrap();
    let rust_report = rust.query("src/util.rs", "base", 2).unwrap();
    assert!(rust_report
        .dependents
        .iter()
        .any(|i| i.symbol.name == "run"));

    let python = ImpactIndex::from_sources(&[
        ("pkg/util.py", "def base():\n    return 1\n"),
        (
            "pkg/service.py",
            "from .util import base\ndef run():\n    return base()\n",
        ),
    ])
    .unwrap();
    let python_report = python.query("pkg/util.py", "base", 2).unwrap();
    assert!(python_report
        .dependents
        .iter()
        .any(|i| i.symbol.name == "run"));
}

#[test]
fn qualified_rust_calls_do_not_collapse_to_same_named_local_methods() {
    let index = ImpactIndex::from_sources(&[
        ("src/search.rs", "pub fn search() {}"),
        ("src/reuse.rs", "pub fn search() {}"),
        (
            "src/mod.rs",
            r#"
pub mod search;
pub mod reuse;
use crate::search::{search as hybrid_search};
pub struct CodeIntel;
impl CodeIntel {
    pub fn search() { hybrid_search() }
    pub fn reuse_search() { reuse::search() }
}
"#,
        ),
    ])
    .unwrap();

    let direct = index.query("src/search.rs", "search", 2).unwrap();
    assert!(direct
        .dependents
        .iter()
        .any(|impact| impact.symbol.name == "search" && impact.symbol.file == "src/mod.rs"));
    assert!(!direct
        .dependents
        .iter()
        .any(|impact| impact.symbol.name == "reuse_search"));

    let reused = index.query("src/reuse.rs", "search", 2).unwrap();
    assert!(reused
        .dependents
        .iter()
        .any(|impact| impact.symbol.name == "reuse_search"));
}

#[test]
fn resolves_typescript_default_and_namespace_imports() {
    let index = ImpactIndex::from_sources(&[
        (
            "src/util.ts",
            "export default function helper() {}\nexport function named() {}",
        ),
        (
            "src/entry.ts",
            "import helper from './util';\nimport * as util from './util';\nfunction run() { helper(); util.named(); }",
        ),
    ])
    .unwrap();

    assert!(index
        .query("src/util.ts", "helper", 2)
        .unwrap()
        .dependents
        .iter()
        .any(|impact| impact.symbol.name == "run"));
    assert!(index
        .query("src/util.ts", "named", 2)
        .unwrap()
        .dependents
        .iter()
        .any(|impact| impact.symbol.name == "run"));
}

#[test]
fn repository_build_skips_hidden_and_third_party_trees() {
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root =
        std::env::temp_dir().join(format!("marguerite-impact-{}-{unique}", std::process::id()));
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("src/included.ts"), "export function visible() {}").unwrap();
    for directory in [
        ".hidden",
        "third_party",
        "target-verify",
        "marguerite_build_target",
        "_archive",
        "resources",
        "deliverables",
    ] {
        fs::create_dir_all(root.join(directory)).unwrap();
        fs::write(
            root.join(directory).join("ignored.ts"),
            "export function ignored() {}",
        )
        .unwrap();
    }

    let index = ImpactIndex::build(&root).unwrap();
    let report = index.query("src/included.ts", "visible", 1).unwrap();
    assert_eq!(report.stats.files, 1);
    fs::remove_dir_all(root).unwrap();
}

fn cache_test_root(label: &str) -> std::path::PathBuf {
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!(
        "marguerite-impact-cache-{label}-{}-{unique}",
        std::process::id()
    ))
}

#[test]
fn cache_restart_restores_graph_without_reparsing() {
    let root = cache_test_root("restart");
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("src/util.ts"), "export function base() {}").unwrap();
    fs::write(
        root.join("src/entry.ts"),
        "import { base } from './util'; export function run() { base(); }",
    )
    .unwrap();
    let cache = root.join(".cache/index.json");

    let first = ImpactIndex::build_with_cache(&root, &cache, false).unwrap();
    let first_stats = first.query("src/util.ts", "base", 2).unwrap().stats;
    assert!(!first_stats.cache_hit);
    assert_eq!(first_stats.parsed_files, 2);
    let fingerprint = first.graph_fingerprint();

    let reopened = ImpactIndex::build_with_cache(&root, &cache, false).unwrap();
    let report = reopened.query("src/util.ts", "base", 2).unwrap();
    assert!(report.stats.cache_hit);
    assert_eq!(report.stats.parsed_files, 0);
    assert_eq!(report.stats.reused_files, 2);
    assert_eq!(report.dependents.len(), 1);
    assert_eq!(reopened.graph_fingerprint(), fingerprint);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn incremental_change_and_delete_match_clean_full_graph() {
    let root = cache_test_root("change-delete");
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(
        root.join("src/util.ts"),
        "export function base() {}\nexport function other() {}",
    )
    .unwrap();
    fs::write(
        root.join("src/entry.ts"),
        "import { base } from './util'; export function run() { base(); }",
    )
    .unwrap();
    let cache = root.join(".cache/index.json");
    let full_cache = root.join(".full/index.json");
    ImpactIndex::build_with_cache(&root, &cache, false).unwrap();

    fs::write(
        root.join("src/entry.ts"),
        "import { other } from './util'; export function run() { other(); }",
    )
    .unwrap();
    let changed = ImpactIndex::build_with_cache(&root, &cache, false).unwrap();
    let changed_stats = changed.query("src/util.ts", "other", 2).unwrap().stats;
    assert!(changed_stats.cache_hit);
    assert_eq!(changed_stats.parsed_files, 1);
    assert_eq!(changed_stats.reused_files, 1);
    let full_after_change = ImpactIndex::build_with_cache(&root, &full_cache, true).unwrap();
    assert_eq!(
        changed.graph_fingerprint(),
        full_after_change.graph_fingerprint()
    );

    fs::remove_file(root.join("src/entry.ts")).unwrap();
    let deleted = ImpactIndex::build_with_cache(&root, &cache, false).unwrap();
    let deleted_stats = deleted.query("src/util.ts", "other", 2).unwrap().stats;
    assert_eq!(deleted_stats.removed_files, 1);
    assert_eq!(deleted_stats.parsed_files, 0);
    let full_after_delete = ImpactIndex::build_with_cache(&root, &full_cache, true).unwrap();
    assert_eq!(
        deleted.graph_fingerprint(),
        full_after_delete.graph_fingerprint()
    );
    assert!(deleted.query("src/entry.ts", "run", 2).is_err());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn changed_target_relinks_unmodified_importers() {
    let root = cache_test_root("relink");
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("src/util.ts"), "export function base() {}").unwrap();
    fs::write(
        root.join("src/entry.ts"),
        "import { base } from './util'; export function run() { base(); }",
    )
    .unwrap();
    let cache = root.join(".cache/index.json");
    ImpactIndex::build_with_cache(&root, &cache, false).unwrap();

    fs::write(root.join("src/util.ts"), "export function renamed() {}").unwrap();
    let changed = ImpactIndex::build_with_cache(&root, &cache, false).unwrap();
    assert!(changed
        .query("src/entry.ts", "run", 2)
        .unwrap()
        .dependencies
        .is_empty());
    let full = ImpactIndex::build_with_cache(&root, &root.join(".full/index.json"), true).unwrap();
    assert_eq!(changed.graph_fingerprint(), full.graph_fingerprint());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn same_content_with_new_mtime_is_reused_without_parsing() {
    let root = cache_test_root("fingerprint");
    fs::create_dir_all(root.join("src")).unwrap();
    let source = root.join("src/util.ts");
    fs::write(&source, "export function base() {}").unwrap();
    let cache = root.join(".cache/index.json");
    let first = ImpactIndex::build_with_cache(&root, &cache, false).unwrap();
    let fingerprint = first.graph_fingerprint();

    let file = fs::OpenOptions::new().write(true).open(&source).unwrap();
    file.set_modified(SystemTime::now() + Duration::from_secs(5))
        .unwrap();
    let reopened = ImpactIndex::build_with_cache(&root, &cache, false).unwrap();
    let stats = reopened.query("src/util.ts", "base", 1).unwrap().stats;
    assert_eq!(stats.parsed_files, 0);
    assert_eq!(stats.reused_files, 1);
    assert_eq!(reopened.graph_fingerprint(), fingerprint);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn resident_reuses_one_cache_load_and_lazily_refreshes_changes() {
    let root = cache_test_root("resident");
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(
        root.join("src/util.ts"),
        "export function base() {}\nexport function other() {}",
    )
    .unwrap();
    fs::write(
        root.join("src/entry.ts"),
        "import { base } from './util'; export function run() { base(); }",
    )
    .unwrap();
    let cache = root.join(".cache/index.json");
    ImpactIndex::build_with_cache(&root, &cache, false).unwrap();

    let mut resident = ResidentIndex::load(&root, &cache, Duration::ZERO).unwrap();
    let initial = resident.query("src/util.ts", "base", 2).unwrap();
    assert_eq!(initial.dependents.len(), 1);
    assert_eq!(resident.cache_load_count(), 1);

    fs::write(
        root.join("src/entry.ts"),
        "import { other } from './util'; export function run() { other(); }",
    )
    .unwrap();
    let changed = resident.query("src/util.ts", "other", 2).unwrap();
    assert_eq!(changed.dependents.len(), 1);
    assert_eq!(changed.stats.parsed_files, 1);
    assert_eq!(resident.cache_load_count(), 1);

    let full = ImpactIndex::build_with_cache(&root, &root.join(".full/index.json"), true).unwrap();
    assert_eq!(resident.graph_fingerprint(), full.graph_fingerprint());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn report_marks_direct_indirect_public_api_and_cross_module_risk() {
    let index = ImpactIndex::from_sources(&[
        ("src/api/util.ts", "export function base() {}"),
        (
            "src/ui/middle.ts",
            "import { base } from '../api/util'; export function middle() { base(); }",
        ),
        (
            "src/jobs/entry.ts",
            "import { middle } from '../ui/middle'; function entry() { middle(); }",
        ),
    ])
    .unwrap();

    let report = index.query("src/api/util.ts", "base", 2).unwrap();
    assert!(report.dependents[0].high_risk);
    assert!(report.dependents[0]
        .reasons
        .iter()
        .any(|r| r.contains("跨模块")));
    let text = render_report(&report);
    assert!(text.contains("直接修改"));
    assert!(text.contains("直接受影响"));
    assert!(text.contains("间接关联"));
    assert!(text.contains("高风险"));
    assert!(text.contains("公开 API"));
    assert!(text.contains("src/jobs/entry.ts"));
}
