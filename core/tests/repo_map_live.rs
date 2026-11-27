//! 真实仓库上的 repo map 冒烟（默认忽略，避免每次单测都扫 700+ 文件）。
//!
//! 运行：
//! `cargo test -p marguerite-core --test repo_map_live -- --ignored --nocapture`

use std::path::PathBuf;

use marguerite_core::codeintel::index::ProjectIndex;
use marguerite_core::codeintel::repo_map;

#[test]
#[ignore = "真实索引 core/，手动运行：--ignored --nocapture"]
fn core_repo_map_has_files_symbols_and_respects_budget() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let db = std::env::temp_dir().join(format!(
        "marguerite-repo-map-live-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let idx = ProjectIndex::open(&root, &db).expect("打开真实 core 索引");
    let report = idx.refresh().expect("索引 core");
    let map = repo_map::build(&idx, "agent runtime tool", 1024).expect("生成 repo map");
    println!(
        "REPORT files={} symbols={} map_files={} total_symbols={} tokens={} truncated={} elapsed_ms={}",
        report.files_total,
        report.symbols_total,
        map.files.len(),
        map.total_symbols,
        map.estimated_tokens,
        map.truncated,
        map.elapsed_ms
    );
    for file in map.files.iter().take(8) {
        println!("FILE rank={:.6} path={}", file.rank, file.path);
    }
    assert!(map.total_files > 100, "core/ 应有大量文件");
    assert!(map.total_symbols > 1000, "core/ 应有大量符号");
    assert!(!map.text.is_empty());
    assert!(map.estimated_tokens <= map.budget_tokens);
    assert!(map
        .files
        .iter()
        .any(|f| f.path.contains("agent/runtime.rs")));
    let _ = std::fs::remove_dir_all(db);
}
