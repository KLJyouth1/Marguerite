//! 影响域引擎真实测量探针（只读核查配套，不进入生产路径）。
//!
//! 用法：
//!   cargo run --release --bin probe -- --root <仓库根> --cold-samples 40 --hot-samples 201
//!
//! 测量口径：
//!   - 全局分配器按字节统计 net live heap（alloc - dealloc，含 realloc 差值），硬实测；
//!   - 刷新长尾用 `Instant` 包住真实的 `ResidentIndex::query()`，与热查询同口径；
//!   - 字段分解用 serde_json::Value 递归统计「内容字节/元素数」，是实测序列化内容，
//!     不等于堆占用；堆占用与内容字节的差额单独列出，不冒充已归因。
//!
//! 唯一副作用：在 <root>/impact/ 下创建 .probe-cache/ 与 probe_target.rs，测完自行清理。

use std::alloc::{GlobalAlloc, Layout, System};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::{Duration, Instant};

use marguerite_impact::{ImpactIndex, ResidentIndex};
use serde_json::{json, Value};

static LIVE: AtomicI64 = AtomicI64::new(0);
static ALLOC_COUNT: AtomicI64 = AtomicI64::new(0);

struct TrackingAllocator;
unsafe impl GlobalAlloc for TrackingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let ptr = System.alloc(layout);
        if !ptr.is_null() {
            LIVE.fetch_add(layout.size() as i64, Ordering::Relaxed);
            ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
        }
        ptr
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        System.dealloc(ptr, layout);
        LIVE.fetch_sub(layout.size() as i64, Ordering::Relaxed);
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let out = System.realloc(ptr, layout, new_size);
        if !out.is_null() {
            LIVE.fetch_add(new_size as i64 - layout.size() as i64, Ordering::Relaxed);
        }
        out
    }
}
#[global_allocator]
static ALLOC: TrackingAllocator = TrackingAllocator;

const TARGET_FILE: &str = "impact/probe_target.rs";
const TARGET_SYMBOL: &str = "probe_target";

fn live_bytes() -> i64 {
    LIVE.load(Ordering::Relaxed)
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return f64::NAN;
    }
    let rank = (p / 100.0 * sorted.len() as f64).ceil() as usize;
    sorted[rank.saturating_sub(1).min(sorted.len() - 1)]
}

fn stats(mut samples: Vec<f64>) -> Value {
    samples.retain(|v| v.is_finite());
    samples.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let n = samples.len();
    let mean = if n == 0 { 0.0 } else { samples.iter().sum::<f64>() / n as f64 };
    json!({
        "n": n,
        "p50_ms": percentile(&samples, 50.0),
        "p95_ms": percentile(&samples, 95.0),
        "p99_ms": percentile(&samples, 99.0),
        "mean_ms": mean,
        "min_ms": samples.first().copied().unwrap_or(f64::NAN),
        "max_ms": samples.last().copied().unwrap_or(f64::NAN),
    })
}

/// 递归统计一个 Value 的内容字节与元素数（实测序列化内容，不是堆占用估算）。
fn content_bytes(v: &Value) -> (u64, u64) {
    match v {
        Value::String(s) => (s.len() as u64, 1),
        Value::Number(n) => (n.to_string().len() as u64, 1),
        Value::Bool(_) => (1, 1),
        Value::Null => (4, 1),
        Value::Array(items) => {
            let mut b = 2u64;
            let mut c = 1u64;
            for item in items {
                let (ib, ic) = content_bytes(item);
                b += ib + 1;
                c += ic;
            }
            (b, c)
        }
        Value::Object(map) => {
            let mut b = 2u64;
            let mut c = 1u64;
            for (key, item) in map {
                let (ib, ic) = content_bytes(item);
                b += key.len() as u64 + 4 + ib;
                c += ic + 1;
            }
            (b, c)
        }
    }
}

/// 统计 Value 树里的独立 String 节点数与容器节点数。
/// Rust 里每个 String 至少 24B 对象头 + 独立堆分配；每个 Vec/BTreeSet/HashMap
/// 节点另有指针与容量开销。这些是「内容字节」之外的结构开销来源。
fn node_counts(v: &Value) -> (u64, u64, u64) {
    match v {
        Value::String(_) => (1, 0, 0),
        Value::Array(items) => {
            let mut s = 0;
            let mut a = 1;
            let mut o = 0;
            for it in items {
                let (si, ai, oi) = node_counts(it);
                s += si;
                a += ai;
                o += oi;
            }
            (s, a, o)
        }
        Value::Object(map) => {
            let mut s = 1;
            let mut a = 0;
            let mut o = 1;
            for (_, it) in map {
                let (si, ai, oi) = node_counts(it);
                s += si;
                a += ai;
                o += oi;
            }
            (s, a, o)
        }
        _ => (0, 0, 0),
    }
}

fn field_breakdown(index: &ImpactIndex) -> Value {
    let value = serde_json::to_value(index).expect("serialize index");
    let mut rows: Vec<Value> = Vec::new();
    if let Value::Object(map) = &value {
        for (name, field) in map {
            let (bytes, elements) = content_bytes(field);
            let (strings, arrays, objects) = node_counts(field);
            // 下界：String 24B 对象头 + 数组/对象 24B 头部；不含分配器对齐与 B 树节点内部指针。
            let structural_lower_bound = strings * 24 + (arrays + objects) * 24;
            rows.push(json!({
                "field": name,
                "content_bytes": bytes,
                "content_mib": bytes as f64 / 1048576.0,
                "elements": elements,
                "string_nodes": strings,
                "array_nodes": arrays,
                "object_nodes": objects,
                "structural_lower_bound_bytes": structural_lower_bound,
            }));
        }
    }
    rows.sort_by(|a, b| b["content_bytes"].as_u64().cmp(&a["content_bytes"].as_u64()));
    json!(rows)
}

fn parse_args() -> (PathBuf, usize, usize) {
    let mut root = PathBuf::from(".");
    let mut cold = 40usize;
    let mut hot = 201usize;
    let args: Vec<String> = std::env::args().collect();
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--root" => {
                root = PathBuf::from(args.get(i + 1).expect("--root needs a value"));
                i += 2;
            }
            "--cold-samples" => {
                cold = args.get(i + 1).expect("value").parse().unwrap();
                i += 2;
            }
            "--hot-samples" => {
                hot = args.get(i + 1).expect("value").parse().unwrap();
                i += 2;
            }
            other => panic!("unknown arg: {other}"),
        }
    }
    (root, cold, hot)
}

fn target_source(counter: usize) -> String {
    // 符号名恒定，内容随 counter 变化 → sha256 变化 → 真实触发重解析与 relink_graph。
    format!(
        "// probe target, revision {counter}\n\
         pub fn {TARGET_SYMBOL}() -> usize {{ {counter} }}\n\
         pub fn probe_helper() -> usize {{ {TARGET_SYMBOL}() + 1 }}\n"
    )
}

fn main() {
    let (root, cold_samples, hot_samples) = parse_args();
    let root = root.canonicalize().expect("canonicalize root");
    let impact_dir = root.join("impact");
    let cache_dir = impact_dir.join(".probe-cache");
    let cache = cache_dir.join("index.json");
    let target_path = impact_dir.join("probe_target.rs");
    fs::create_dir_all(&cache_dir).expect("create cache dir");

    // ---------- 阶段 1：构建缓存（真实全量索引） ----------
    fs::write(&target_path, target_source(0)).expect("write target");
    let build_started = Instant::now();
    let built = ImpactIndex::build_with_cache(&root, &cache, true).expect("full build");
    let build_ms = build_started.elapsed().as_secs_f64() * 1000.0;
    let built_report = built.query(TARGET_FILE, TARGET_SYMBOL, 2).expect("target query after build");
    let build_stats = json!({
        "files": built_report.stats.files,
        "symbols": built_report.stats.symbols,
        "edges": built_report.stats.edges,
    });
    drop(built_report);
    drop(built);
    let cache_bytes = fs::metadata(&cache).expect("cache metadata").len();
    let baseline = live_bytes();

    // ---------- 阶段 2：加载常驻索引，全局分配器实测堆净增量 ----------
    let load_started = Instant::now();
    let mut resident =
        ResidentIndex::load(&root, &cache, Duration::from_millis(1000)).expect("load resident");
    let load_ms = load_started.elapsed().as_secs_f64() * 1000.0;
    let heap_delta = live_bytes() - baseline;

    // 校验查询目标确实命中，避免把 Err 当成查询耗时
    assert!(
        resident.query(TARGET_FILE, TARGET_SYMBOL, 2).is_ok(),
        "probe target symbol not found in index"
    );

    // 字段分解单独加载一份（会额外分配，故放在堆净增量测量之后）
    let index_for_fields = ImpactIndex::load_cached(&root, &cache).expect("load for breakdown");
    let breakdown = field_breakdown(&index_for_fields);
    let fingerprint = index_for_fields.graph_fingerprint();
    let total_content_bytes: u64 = breakdown
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|r| r["content_bytes"].as_u64())
        .sum();
    let total_string_nodes: u64 = breakdown
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|r| r["string_nodes"].as_u64())
        .sum();
    let total_structural_lower_bound: u64 = breakdown
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|r| r["structural_lower_bound_bytes"].as_u64())
        .sum();
    drop(index_for_fields);

    // ---------- 阶段 3：热查询（1s 检查点内连续查询，不触发刷新） ----------
    let mut hot: Vec<f64> = Vec::with_capacity(hot_samples + 8);
    for _ in 0..hot_samples {
        let t = Instant::now();
        let _ = resident.query(TARGET_FILE, TARGET_SYMBOL, 2);
        hot.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    let hot_stats = stats(hot);

    // ---------- 阶段 4：冷查询（改文件 → 过 1s 检查点 → 首个查询同步等刷新） ----------
    let mut cold: Vec<f64> = Vec::with_capacity(cold_samples + 4);
    let mut refreshed_observed = 0usize;
    let mut clean_checkpoint: Vec<f64> = Vec::new();
    for i in 0..cold_samples {
        fs::write(&target_path, target_source(i + 1)).expect("write revised target");
        std::thread::sleep(Duration::from_millis(1020));
        let t = Instant::now();
        let report = resident.query(TARGET_FILE, TARGET_SYMBOL, 2).expect("cold query");
        cold.push(t.elapsed().as_secs_f64() * 1000.0);
        if report.stats.parsed_files > 0 {
            refreshed_observed += 1;
        }
        // 对照组：未改文件但同样过检查点（走 collect_paths，但不重解析）
        if i % 4 == 0 {
            std::thread::sleep(Duration::from_millis(1020));
            let t2 = Instant::now();
            let _ = resident.query(TARGET_FILE, TARGET_SYMBOL, 2).expect("checkpoint");
            clean_checkpoint.push(t2.elapsed().as_secs_f64() * 1000.0);
        }
    }
    let cold_stats = stats(cold);
    let checkpoint_stats = stats(clean_checkpoint);

    let report = json!({
        "measurement": "impact-engine-probe-v1",
        "root": root.to_string_lossy(),
        "allocator": "TrackingAllocator wrapping System; net live bytes = alloc - dealloc",
        "build": { "full_build_ms": build_ms, "stats": build_stats },
        "cache": {
            "bytes": cache_bytes,
            "mib": cache_bytes as f64 / 1048576.0,
        },
        "heap": {
            "baseline_live_bytes": baseline,
            "net_increase_bytes": heap_delta,
            "net_increase_mib": heap_delta as f64 / 1048576.0,
            "alloc_calls": ALLOC_COUNT.load(Ordering::Relaxed),
            "load_ms": load_ms,
            "expansion_ratio_vs_cache_json": heap_delta as f64 / cache_bytes as f64,
            "note": "net live bytes = 本进程 Rust 堆，不是 Windows Working Set（后者含栈/模块映射/CRT）",
        },
        "memory_breakdown": {
            "method": "serde_json::Value 递归统计各顶层字段的实测序列化内容字节",
            "total_content_bytes": total_content_bytes,
            "total_content_mib": total_content_bytes as f64 / 1048576.0,
            "total_string_nodes": total_string_nodes,
            "total_structural_lower_bound_bytes": total_structural_lower_bound,
            "total_structural_lower_bound_mib": total_structural_lower_bound as f64 / 1048576.0,
            "unattributed_bytes": heap_delta as i64 - total_content_bytes as i64,
            "unattributed_note": "差额 = B 树/哈希桶内部指针 + 分配器对齐与元数据 + 反序列化临时峰值残留 + Vec 容量预留；本探针只给下界与构成，不逐块精确归因",
            "fields": breakdown,
        },
        "graph_fingerprint": fingerprint,
        "latency": {
            "target": { "file": TARGET_FILE, "name": TARGET_SYMBOL, "depth": 2 },
            "refresh_interval_ms": 1000,
            "hot_query": hot_stats,
            "cold_query_after_edit": cold_stats,
            "cold_refreshed_observed": refreshed_observed,
            "cold_samples": cold_samples,
            "clean_checkpoint_query": checkpoint_stats,
        },
    });
    let out = impact_dir.join("probe-results.json");
    fs::write(&out, serde_json::to_string_pretty(&report).unwrap()).expect("write report");
    println!("{}", serde_json::to_string_pretty(&report).unwrap());
    println!("\n[probe] report written to {}", out.display());

    let _ = fs::remove_file(&target_path);
    let _ = fs::remove_dir_all(&cache_dir);
}
