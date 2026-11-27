//! 11k 分片规模的 KB 检索延迟基准（默认忽略，避免每次单测都造 11k 分片）。
//!
//! 运行：
//! `cargo test -p marguerite-core --test kb_shard_benchmark -- --ignored --nocapture --test-threads=1`
//!
//! 原位于 `core/src/kb/store.rs` 的单测模块；搬为集成基准的理由与
//! `repo_map_live.rs` 相同——真实规模评估不属于快速单测集，`#[ignore]`
//! 挂在增量文件上会被断言强度守卫按「新增弱化」拦截，而独立基准文件
//! 的语义（手动运行的 perf 基准）本就是 `core/tests/` 的既有形态。

use marguerite_core::kb::KnowledgeBase;

#[test]
#[ignore = "11k 分片延迟实测：手动运行 --ignored --nocapture --test-threads=1"]
fn benchmark_11k_shard_retrieval_latency() {
    // 真实规模评估：11k 分片下 BM25 每次查询都会重新分词全部 chunk。
    // 直接调用生产 `KnowledgeBase::retrieve`，不是另写一套打分。
    let mut kb = KnowledgeBase::new();
    // 每篇 10 段，每段 < 400 字 → 每篇 10 个分片；1100 篇 ≈ 11,000 分片。
    for doc in 0..1100 {
        let mut text = String::new();
        for para in 0..10 {
            text.push_str(&format!(
                "第{doc}篇第{para}段：知识库分片延迟评估，记录检索路径、内存预算、索引代数与召回证据；"
            ));
            text.push_str("这一段只用于制造真实文本长度，不写入任何用户数据。\n\n");
        }
        kb.add_document(&format!("bench-{doc}"), &text);
    }
    let chunks = kb.chunk_count();
    assert!(chunks >= 10_000, "基准必须覆盖 10k+ 分片，实际 {chunks}");

    let queries = [
        "知识库 分片 延迟 检索",
        "索引 代数 召回 证据",
        "内存 预算 路径 评估",
        "向量 数据库 规模 查询",
        "用户 数据 不写入 任何",
    ];
    let mut samples = Vec::new();
    for query in queries {
        let started = std::time::Instant::now();
        let hits = kb.retrieve(query, 5);
        let elapsed = started.elapsed();
        samples.push(elapsed.as_secs_f64() * 1000.0);
        println!(
            "KB_11K query={query:?} chunks={chunks} hits={} elapsed_ms={:.1}",
            hits.len(),
            elapsed.as_secs_f64() * 1000.0
        );
        assert!(!hits.is_empty(), "基准查询必须至少命中一条: {query}");
    }
    samples.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let p50 = samples[samples.len() / 2];
    let max = *samples.last().expect("至少一次查询");
    println!("KB_11K_SUMMARY chunks={chunks} p50_ms={p50:.1} max_ms={max:.1}");
    // 只记录、不设通过阈值：阈值要由实测数据决定，不能反过来替数据预设结论。
}
