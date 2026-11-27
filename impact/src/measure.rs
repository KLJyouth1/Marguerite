use std::alloc::{GlobalAlloc, Layout, System};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::mem::size_of;
use std::path::Path;
use std::sync::atomic::{AtomicI64, Ordering};

use serde::Serialize;

use crate::cache::{self, FileMetadata};
use crate::graph::{ImpactIndex, ResolvedImport};
use crate::{Import, IndexStats, Symbol};

/// 只在本文件（cfg(test)）生效的跟踪分配器：net live = alloc - dealloc（含 realloc 差值）。
/// 用途是按字段真实释放量归因堆占用，不是序列化内容估算。
static LIVE: AtomicI64 = AtomicI64::new(0);
static LIVE_ALLOCS: AtomicI64 = AtomicI64::new(0);

struct TrackingAllocator;

unsafe impl GlobalAlloc for TrackingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let ptr = System.alloc(layout);
        if !ptr.is_null() {
            LIVE.fetch_add(layout.size() as i64, Ordering::Relaxed);
            LIVE_ALLOCS.fetch_add(1, Ordering::Relaxed);
        }
        ptr
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        System.dealloc(ptr, layout);
        LIVE.fetch_sub(layout.size() as i64, Ordering::Relaxed);
        LIVE_ALLOCS.fetch_sub(1, Ordering::Relaxed);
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
static HEAP: TrackingAllocator = TrackingAllocator;

fn live_bytes() -> i64 {
    LIVE.load(Ordering::Relaxed)
}

fn live_allocs() -> i64 {
    LIVE_ALLOCS.load(Ordering::Relaxed)
}

#[derive(Default, Serialize)]
struct StringAccount {
    count: usize,
    len_bytes: usize,
    capacity_bytes: usize,
}

impl StringAccount {
    fn add(&mut self, value: &String) {
        self.count += 1;
        self.len_bytes += value.len();
        self.capacity_bytes += value.capacity();
    }
}

fn map_buckets(capacity: usize) -> usize {
    if capacity == 0 {
        return 0;
    }
    let mut buckets = 1usize;
    loop {
        let offered = if buckets < 8 {
            buckets - 1
        } else {
            buckets / 8 * 7
        };
        if offered >= capacity {
            return buckets;
        }
        buckets <<= 1;
    }
}

fn map_array_bytes<K, V>(map: &HashMap<K, V>) -> usize {
    let buckets = map_buckets(map.capacity());
    buckets * size_of::<(K, V)>() + buckets + 16
}

fn vec_array_bytes<T>(vec: &Vec<T>) -> usize {
    vec.capacity() * size_of::<T>()
}

#[repr(C)]
struct ProcessMemoryCountersEx {
    cb: u32,
    page_fault_count: u32,
    peak_working_set_size: usize,
    working_set_size: usize,
    quota_peak_paged_pool_usage: usize,
    quota_paged_pool_usage: usize,
    quota_peak_non_paged_pool_usage: usize,
    quota_non_paged_pool_usage: usize,
    pagefile_usage: usize,
    peak_pagefile_usage: usize,
    private_usage: usize,
}

extern "system" {
    fn GetCurrentProcess() -> isize;
    fn K32GetProcessMemoryInfo(
        process: isize,
        counters: *mut ProcessMemoryCountersEx,
        cb: u32,
    ) -> i32;
}

fn process_rss() -> serde_json::Value {
    let mut counters: ProcessMemoryCountersEx = unsafe { std::mem::zeroed() };
    counters.cb = size_of::<ProcessMemoryCountersEx>() as u32;
    let ok = unsafe {
        K32GetProcessMemoryInfo(
            GetCurrentProcess(),
            &mut counters,
            counters.cb,
        )
    };
    if ok == 0 {
        return serde_json::Value::Null;
    }
    serde_json::json!({
        "working_set": counters.working_set_size,
        "private": counters.private_usage,
        "peak_working_set": counters.peak_working_set_size,
    })
}

#[test]
#[ignore = "测量工具：需设置 IMPACT_MEASURE_CACHE 与 IMPACT_MEASURE_ROOT"]
fn memory_breakdown() {
    let cache_path = std::env::var("IMPACT_MEASURE_CACHE").expect("IMPACT_MEASURE_CACHE");
    let root = std::env::var("IMPACT_MEASURE_ROOT").expect("IMPACT_MEASURE_ROOT");
    let root = Path::new(&root).canonicalize().expect("canonicalize root");
    let rss_before = process_rss();
    let index = cache::load(Path::new(&cache_path), &root)
        .expect("load cache")
        .expect("cache exists");
    let rss_after_load = process_rss();
    let fingerprint = index.graph_fingerprint();
    let rss_after_fingerprint = process_rss();
    let mut report = account(&index);
    let report_bytes = serde_json::to_vec(&report).expect("serialize report").len();
    drop(index);
    let rss_after_drop = process_rss();
    report["rss"] = serde_json::json!({
        "before_load": rss_before,
        "after_load": rss_after_load,
        "after_fingerprint": rss_after_fingerprint,
        "after_drop": rss_after_drop,
    });
    report["fingerprint"] = serde_json::json!(fingerprint);
    report["report_serialize_bytes"] = serde_json::json!(report_bytes);
    println!(
        "IMPACT_MEMORY_JSON={}",
        serde_json::to_string(&report).expect("serialize report")
    );
}

#[test]
#[ignore = "测量工具：需设置 IMPACT_MEASURE_CACHE 与 IMPACT_MEASURE_ROOT"]
fn refresh_breakdown() {
    let cache_path = std::env::var("IMPACT_MEASURE_CACHE").expect("IMPACT_MEASURE_CACHE");
    let root = std::env::var("IMPACT_MEASURE_ROOT").expect("IMPACT_MEASURE_ROOT");
    let root = Path::new(&root).canonicalize().expect("canonicalize root");
    let cache_path = Path::new(&cache_path);
    let probe = root.join("impact/measure/probe.rs");
    let mut index = cache::load(cache_path, &root)
        .expect("load cache")
        .expect("cache exists");

    let mut nochange_ms = Vec::new();
    for _ in 0..5 {
        let started = std::time::Instant::now();
        index.refresh_from_disk(&root, cache_path).expect("refresh");
        nochange_ms.push(started.elapsed().as_millis() as u64);
    }

    let mut changed_ms = Vec::new();
    let mut fingerprint_ms = Vec::new();
    for trial in 0..5 {
        std::fs::write(
            &probe,
            format!("// impact measure probe trial {trial}\npub fn measure_probe() -> usize {{ {trial} }}\n"),
        )
        .expect("write probe");
        let started = std::time::Instant::now();
        index.refresh_from_disk(&root, cache_path).expect("refresh");
        changed_ms.push(started.elapsed().as_millis() as u64);
        let started = std::time::Instant::now();
        let _ = index.graph_fingerprint();
        fingerprint_ms.push(started.elapsed().as_millis() as u64);
    }

    let scratch = cache_path.with_extension("save-timing.json");
    let mut save_ms = Vec::new();
    for _ in 0..3 {
        let started = std::time::Instant::now();
        cache::save(&scratch, &root, &index).expect("save");
        save_ms.push(started.elapsed().as_millis() as u64);
    }
    let save_bytes = std::fs::metadata(&scratch).expect("scratch metadata").len();
    std::fs::remove_file(&scratch).expect("remove scratch");

    println!(
        "IMPACT_REFRESH_JSON={}",
        serde_json::json!({
            "nochange_refresh_ms": nochange_ms,
            "changed_refresh_ms": changed_ms,
            "fingerprint_after_change_ms": fingerprint_ms,
            "save_only_ms": save_ms,
            "save_bytes": save_bytes,
        })
    );
}

/// 按字段实测释放量归因常驻索引的堆占用。
///
/// 做法：加载缓存后逐字段「清空并释放背后的堆」，用跟踪分配器记录每一步的净释放字节。
/// 因此每个组件数字是该结构真实占用（含 B 树节点、字符串堆、Vec/HashMap 表），
/// 不是按 size_of 或序列化内容推算的估算值。
#[test]
#[ignore = "测量工具：需设置 IMPACT_MEASURE_CACHE 与 IMPACT_MEASURE_ROOT"]
fn heap_attribution() {
    let cache_path = std::env::var("IMPACT_MEASURE_CACHE").expect("IMPACT_MEASURE_CACHE");
    let root = std::env::var("IMPACT_MEASURE_ROOT").expect("IMPACT_MEASURE_ROOT");
    let root = Path::new(&root).canonicalize().expect("canonicalize root");

    let baseline_live = live_bytes();
    let baseline_allocs = live_allocs();
    let rss_before = process_rss();
    let mut index = cache::load(Path::new(&cache_path), &root)
        .expect("load cache")
        .expect("cache exists");
    let loaded_live = live_bytes();
    let loaded_allocs = live_allocs();
    let rss_after_load = process_rss();

    let mut rows: Vec<serde_json::Value> = Vec::new();
    let mut reference_names: std::collections::HashSet<&str> = std::collections::HashSet::new();
    let mut files_seen: std::collections::HashSet<&str> = std::collections::HashSet::new();
    let mut total_references = 0usize;
    let mut total_reference_bytes = 0usize;
    let mut symbol_file_bytes = 0usize;
    for slot in &index.symbols {
        if let Some(symbol) = slot {
            symbol_file_bytes += symbol.file.len();
            files_seen.insert(symbol.file.as_str());
            for reference in &symbol.references {
                total_references += 1;
                total_reference_bytes += reference.len();
                reference_names.insert(reference.as_str());
            }
        }
    }
    let distinct_reference_bytes: usize = reference_names.iter().map(|name| name.len()).sum();
    let distinct_file_bytes: usize = files_seen.iter().map(|file| file.len()).sum();
    let string_pool_stats = serde_json::json!({
        "references_total": total_references,
        "references_distinct": reference_names.len(),
        "reference_bytes_total": total_reference_bytes,
        "reference_bytes_distinct": distinct_reference_bytes,
        "symbol_files_total_bytes": symbol_file_bytes,
        "symbol_files_distinct": files_seen.len(),
        "symbol_files_distinct_bytes": distinct_file_bytes,
    });
    drop(reference_names);
    drop(files_seen);
    macro_rules! measure {
        ($name:expr, $body:block) => {{
            let before = live_bytes();
            $body;
            let after = live_bytes();
            let freed = before - after;
            rows.push(serde_json::json!({
                "component": $name,
                "freed_bytes": freed,
                "freed_mib": freed as f64 / 1048576.0,
            }));
        }};
    }

    measure!("symbol.references (BTreeSet<String>)", {
        for slot in index.symbols.iter_mut() {
            if let Some(symbol) = slot {
                symbol.references.clear();
            }
        }
    });
    measure!("adjacency.outgoing sets", {
        for set in index.outgoing.iter_mut() {
            set.clear();
        }
    });
    measure!("adjacency.outgoing array", {
        index.outgoing = Vec::new();
    });
    measure!("adjacency.incoming sets", {
        for set in index.incoming.iter_mut() {
            set.clear();
        }
    });
    measure!("adjacency.incoming array", {
        index.incoming = Vec::new();
    });
    measure!("by_key id arrays", {
        for ids in index.by_key.values_mut() {
            ids.clear();
            ids.shrink_to_fit();
        }
    });
    measure!("by_key table + key strings", {
        index.by_key = HashMap::new();
    });
    measure!("by_file id arrays", {
        for ids in index.by_file.values_mut() {
            ids.clear();
            ids.shrink_to_fit();
        }
    });
    measure!("by_file table + key strings", {
        index.by_file = HashMap::new();
    });
    measure!("file_imports content", {
        for imports in index.file_imports.values_mut() {
            imports.clear();
            imports.shrink_to_fit();
        }
    });
    measure!("file_imports table + keys", {
        index.file_imports = HashMap::new();
    });
    measure!("resolved_imports content", {
        for imports in index.resolved_imports.values_mut() {
            for import in imports.iter_mut() {
                import.target_files.clear();
                import.target_files.shrink_to_fit();
            }
            imports.clear();
            imports.shrink_to_fit();
        }
    });
    measure!("resolved_imports table + keys", {
        index.resolved_imports = HashMap::new();
    });
    measure!("file_metadata values", {
        index.file_metadata.clear();
    });
    measure!("file_metadata table", {
        index.file_metadata = HashMap::new();
    });
    measure!("files (BTreeSet<String>)", {
        index.files.clear();
    });
    measure!("failed_files", {
        index.failed_files = BTreeMap::new();
    });
    measure!("diagnostics", {
        index.diagnostics.clear();
        index.diagnostics.shrink_to_fit();
    });
    measure!("symbols array + strings", {
        index.symbols = Vec::new();
    });

    let residual_live = live_bytes();
    let rss_after_drop = process_rss();
    let total_heap = loaded_live - baseline_live;
    for row in rows.iter_mut() {
        let freed = row["freed_bytes"].as_i64().unwrap_or(0);
        row["share_of_live_heap"] = serde_json::json!(if total_heap > 0 {
            freed as f64 / total_heap as f64
        } else {
            0.0
        });
    }
    let accounted: i64 = rows
        .iter()
        .map(|row| row["freed_bytes"].as_i64().unwrap_or(0))
        .sum();
    println!(
        "IMPACT_HEAP_JSON={}",
        serde_json::json!({
            "baseline_live_bytes": baseline_live,
            "loaded_live_bytes": loaded_live,
            "total_heap_bytes": total_heap,
            "total_heap_mib": total_heap as f64 / 1048576.0,
            "live_allocations": loaded_allocs - baseline_allocs,
            "accounted_bytes": accounted,
            "accounted_mib": accounted as f64 / 1048576.0,
            "residual_live_bytes": residual_live - baseline_live,
            "string_pool_stats": string_pool_stats,
            "components": rows,
            "rss": {
                "before_load": rss_before,
                "after_load": rss_after_load,
                "after_drop": rss_after_drop,
            },
            "note": "每个 component 是其真实净释放字节（含 B 树节点/字符串堆/表数组），非估算"
        })
    );
}

fn account(index: &ImpactIndex) -> serde_json::Value {
    let mut accounted = 0usize;

    let mut files = StringAccount::default();
    for file in &index.files {
        files.add(file);
    }
    accounted += files.capacity_bytes;

    let mut symbol_strings = StringAccount::default();
    let mut reference_strings = StringAccount::default();
    let mut references = 0usize;
    let mut tombstones = 0usize;
    for slot in &index.symbols {
        let Some(symbol) = slot else {
            tombstones += 1;
            continue;
        };
        symbol_strings.add(&symbol.file);
        symbol_strings.add(&symbol.name);
        if let Some(container) = &symbol.container {
            symbol_strings.add(container);
        }
        references += symbol.references.len();
        for reference in &symbol.references {
            reference_strings.add(reference);
        }
    }
    let symbols_array = vec_array_bytes(&index.symbols);
    accounted += symbols_array + symbol_strings.capacity_bytes + reference_strings.capacity_bytes;

    let mut by_key_strings = StringAccount::default();
    let mut by_key_vec_bytes = 0usize;
    let mut by_key_ids = 0usize;
    for ((file, name), ids) in &index.by_key {
        by_key_strings.add(file);
        by_key_strings.add(name);
        by_key_vec_bytes += vec_array_bytes(ids);
        by_key_ids += ids.len();
    }
    let by_key_array = map_array_bytes(&index.by_key);
    accounted += by_key_array + by_key_strings.capacity_bytes + by_key_vec_bytes;

    let mut by_file_strings = StringAccount::default();
    let mut by_file_vec_bytes = 0usize;
    for (file, ids) in &index.by_file {
        by_file_strings.add(file);
        by_file_vec_bytes += vec_array_bytes(ids);
    }
    let by_file_array = map_array_bytes(&index.by_file);
    accounted += by_file_array + by_file_strings.capacity_bytes + by_file_vec_bytes;

    let edges_out: usize = index.outgoing.iter().map(BTreeSet::len).sum();
    let edges_in: usize = index.incoming.iter().map(BTreeSet::len).sum();
    let outgoing_array = vec_array_bytes(&index.outgoing);
    let incoming_array = vec_array_bytes(&index.incoming);
    let edge_payload = (edges_out + edges_in) * size_of::<usize>();
    accounted += outgoing_array + incoming_array + edge_payload;

    let mut resolved_strings = StringAccount::default();
    let mut resolved_vec_bytes = 0usize;
    let mut resolved_target_vec_bytes = 0usize;
    let mut resolved_count = 0usize;
    let mut resolved_target_count = 0usize;
    for (file, imports) in &index.resolved_imports {
        resolved_strings.add(file);
        resolved_vec_bytes += vec_array_bytes(imports);
        resolved_count += imports.len();
        for import in imports {
            resolved_strings.add(&import.imported);
            resolved_strings.add(&import.local);
            resolved_target_vec_bytes += vec_array_bytes(&import.target_files);
            resolved_target_count += import.target_files.len();
            for target in &import.target_files {
                resolved_strings.add(target);
            }
        }
    }
    let resolved_array = map_array_bytes(&index.resolved_imports);
    accounted += resolved_array
        + resolved_strings.capacity_bytes
        + resolved_vec_bytes
        + resolved_target_vec_bytes;

    let mut file_import_strings = StringAccount::default();
    let mut file_import_vec_bytes = 0usize;
    let mut file_import_count = 0usize;
    for (file, imports) in &index.file_imports {
        file_import_strings.add(file);
        file_import_vec_bytes += vec_array_bytes(imports);
        file_import_count += imports.len();
        for import in imports {
            file_import_strings.add(&import.source);
            file_import_strings.add(&import.imported);
            file_import_strings.add(&import.local);
        }
    }
    let file_imports_array = map_array_bytes(&index.file_imports);
    accounted += file_imports_array + file_import_strings.capacity_bytes + file_import_vec_bytes;

    let mut metadata_strings = StringAccount::default();
    for (path, meta) in &index.file_metadata {
        metadata_strings.add(path);
        metadata_strings.add(&meta.sha256);
    }
    let metadata_array = map_array_bytes(&index.file_metadata);
    accounted += metadata_array + metadata_strings.capacity_bytes;

    let mut failed_strings = StringAccount::default();
    for (path, failure) in &index.failed_files {
        failed_strings.add(path);
        failed_strings.add(&failure.error);
        failed_strings.add(&failure.metadata.sha256);
    }
    accounted += failed_strings.capacity_bytes;

    let mut diagnostic_strings = StringAccount::default();
    for diagnostic in &index.diagnostics {
        diagnostic_strings.add(diagnostic);
    }
    let diagnostics_array = vec_array_bytes(&index.diagnostics);
    accounted += diagnostics_array + diagnostic_strings.capacity_bytes;

    serde_json::json!({
        "stats": index.stats,
        "struct_sizes": {
            "Symbol": size_of::<Symbol>(),
            "Option<Symbol>": size_of::<Option<Symbol>>(),
            "String": size_of::<String>(),
            "BTreeSet<usize>": size_of::<BTreeSet<usize>>(),
            "Import": size_of::<Import>(),
            "ResolvedImport": size_of::<ResolvedImport>(),
            "FileMetadata": size_of::<FileMetadata>(),
            "IndexStats": size_of::<IndexStats>(),
        },
        "files": { "strings": files },
        "symbols": {
            "vec_len": index.symbols.len(),
            "vec_capacity": index.symbols.capacity(),
            "array_bytes": symbols_array,
            "tombstones": tombstones,
            "strings": symbol_strings,
            "references_count": references,
            "reference_strings": reference_strings,
        },
        "by_key": {
            "len": index.by_key.len(),
            "capacity": index.by_key.capacity(),
            "buckets": map_buckets(index.by_key.capacity()),
            "array_bytes": by_key_array,
            "strings": by_key_strings,
            "ids": by_key_ids,
            "vec_bytes": by_key_vec_bytes,
        },
        "by_file": {
            "len": index.by_file.len(),
            "capacity": index.by_file.capacity(),
            "array_bytes": by_file_array,
            "strings": by_file_strings,
            "vec_bytes": by_file_vec_bytes,
        },
        "adjacency": {
            "outgoing_len": index.outgoing.len(),
            "outgoing_array_bytes": outgoing_array,
            "incoming_array_bytes": incoming_array,
            "edges_out": edges_out,
            "edges_in": edges_in,
            "edge_payload_bytes": edge_payload,
            "empty_outgoing_sets": index.outgoing.iter().filter(|set| set.is_empty()).count(),
        },
        "resolved_imports": {
            "len": index.resolved_imports.len(),
            "capacity": index.resolved_imports.capacity(),
            "array_bytes": resolved_array,
            "imports": resolved_count,
            "targets": resolved_target_count,
            "strings": resolved_strings,
            "vec_bytes": resolved_vec_bytes,
            "target_vec_bytes": resolved_target_vec_bytes,
        },
        "file_imports": {
            "len": index.file_imports.len(),
            "capacity": index.file_imports.capacity(),
            "array_bytes": file_imports_array,
            "imports": file_import_count,
            "strings": file_import_strings,
            "vec_bytes": file_import_vec_bytes,
        },
        "file_metadata": {
            "len": index.file_metadata.len(),
            "capacity": index.file_metadata.capacity(),
            "array_bytes": metadata_array,
            "strings": metadata_strings,
        },
        "failed_files": { "len": index.failed_files.len(), "strings": failed_strings },
        "diagnostics": {
            "len": index.diagnostics.len(),
            "array_bytes": diagnostics_array,
            "strings": diagnostic_strings,
        },
        "accounted_bytes": accounted,
        "remainder_note": "进程 RSS 减去 accounted_bytes 的差额 = BTreeSet/BTreeMap 内部节点开销 + 分配器元数据/碎片 + 解析临时峰值未归还部分",
    })
}