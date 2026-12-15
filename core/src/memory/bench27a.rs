//! #27a 基准取证（只在 `cargo test` 里编译，且全部 `#[ignore]`）
//!
//! 设计册 ⑪.5 的纪律：**全部数字来自本次实测**，禁止沿用调研里作者的自测值
//! （调研A §3-6、调研B §6.5 都独立警示同一件事）。所以这里不是「跑得快就行」，
//! 而是要把 万级库的索引构建、检索时延分位、分词/嵌入单次成本 变成可复现的读数。
//!
//! 跑法（窄模块，退出码不经管道）：
//! ```text
//! MARGUERITE_BENCH_ROWS=10000 MARGUERITE_BENCH_JSONL=D:/temp/memory-upgrade/bench-27a.jsonl \
//!   cargo test -p marguerite-core --lib -- --ignored memory::bench27a --nocapture \
//!   > D:/temp/memory-upgrade/bench-27a.log 2>&1; echo EXIT=$?
//! ```
//!
//! 与离线回归 [`crate::memory::recall_probe`] 的分工：那个模块量的是**召回质量**
//! （命中集合对不对），本模块量的是**代价**（多少毫秒、多少字节）。

#![cfg(test)]

use std::collections::BTreeMap;
use std::io::Write;
use std::path::PathBuf;
use std::time::Instant;

use serde_json::json;

use crate::memory::importance::ImportanceSrc;
use crate::memory::memstore::{MemoryStore, NewMemory};
use crate::memory::retrieval::{search, SearchRequest};
use crate::memory::{migrate, segment, vector};

/// 默认库规模（万级；`MARGUERITE_BENCH_ROWS` 覆盖）。
const DEFAULT_ROWS: usize = 10_000;
/// 默认查询条数（`MARGUERITE_BENCH_QUERIES` 覆盖）。
const DEFAULT_QUERIES: usize = 200;

fn env_usize(name: &str, default: usize) -> usize {
    std::env::var(name)
        .ok()
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(default)
}

fn temp_db(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "marg-bench27a-{tag}-{}-{}",
        std::process::id(),
        uuid::Uuid::new_v4()
    ));
    std::fs::create_dir_all(&dir).expect("tempdir");
    dir.join("memory.db")
}

/// 语料：中文句子带真实词分布（jieba 切得开、trigram 有物料、哈希向量互不相同）。
///
/// 刻意用**同主题不同措辞**的句子：检索基准要是拿随机字符当文档，
/// p50 再低也说明不了任何事（命中集合是空的，快是应该的）。
fn corpus(i: usize) -> String {
    const TOPICS: [&str; 8] = [
        "数据库迁移需要双时态失效标记",
        "网关只监听回环地址不开放公网",
        "记忆检索用词法与向量两路召回",
        "中文分词修复后全文索引才可用",
        "遗忘曲线让会话片段按周退场",
        "嵌入模型版本戳记防止口径漂移",
        "冲突裁决只失效不删除记录",
        "关键词增强让专名查询走词法路",
    ];
    const TAILS: [&str; 8] = [
        "实测 p50 与 p95 都需要落盘",
        "预算每轮不超过两次模型调用",
        "回滚剧本必须可以核对",
        "索引里不留僵尸行",
        "画像与教训不参与衰减",
        "候选集内归一化避免量纲碾压",
        "降级原因要同时出现在响应与快照",
        "断点续跑不重放已完成部分",
    ];
    format!(
        "{base}，编号 {i}，补充说明：{tail}，用于第 {round} 轮检索基准验证。",
        base = TOPICS[i % TOPICS.len()],
        tail = TAILS[i % TAILS.len()],
        round = i / 7,
    )
}

fn probe_queries(count: usize) -> Vec<String> {
    (0..count)
        .map(|i| {
            [
                "中文分词修复后全文索引检索",
                "网关回环地址公网",
                "遗忘曲线 会话片段 退场",
                "嵌入模型版本戳记口径漂移",
            ][i % 4]
                .to_string()
        })
        .collect()
}

fn percentile_us(xs: &[u128], p: f64) -> u128 {
    if xs.is_empty() {
        return 0;
    }
    let mut v = xs.to_vec();
    v.sort_unstable();
    let idx = (((v.len() - 1) as f64) * p).round() as usize;
    v[idx]
}

/// 打印 + 可选落盘（JSONL，一行一个用例）。
fn report(name: &str, body: serde_json::Value) {
    println!("BENCH {name}: {body}");
    if let Ok(out) = std::env::var("MARGUERITE_BENCH_JSONL") {
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&out)
        {
            let _ = writeln!(f, "{}", json!({ "case": name, "data": body }));
        }
    }
}

/// **不带 M2 影子导入**的文件库（写入与检索成本的归因口径）。
///
/// 为什么不用 [`MemoryStore::open`]：那是生产入口，会从本机真实旧记忆库导入历史行
/// （实测 1 646 条），于是「10 000 行基准」的库实际是 11 646 行——
/// 行数、体积、p50 全都对不上账，而这三项正是本模块要交付的数字。
/// 生产入口的顺序契约由 [`vector_distance_tiers`] 单独取证（它必须走 `open`）。
///
/// 注册扩展必须早于 `Connection::open`（`sqlite3_auto_extension` 追认不了已打开的连接），
/// 这也是本轮修的那个缺陷的正面写法。
fn isolated_store(tag: &str) -> (PathBuf, MemoryStore) {
    let path = temp_db(tag);
    vector::ensure_extension_registered();
    let c = rusqlite::Connection::open(&path).expect("open file db");
    crate::memory::tune_connection(&c).expect("pragma");
    let store = MemoryStore::from_connection(c).expect("bootstrap");
    (path, store)
}

/// 索引构建（写入管线：分词 + 两份 FTS 副本 + 向量 + 台账）与检索时延分位。
#[test]
#[ignore = "万级库基准，显式运行"]
fn index_build_and_search_latency() {
    vector::reset_embedder();
    let rows = env_usize("MARGUERITE_BENCH_ROWS", DEFAULT_ROWS);
    let (path, store) = isolated_store("build");

    let t0 = Instant::now();
    for i in 0..rows {
        store
            .write_at(
                &NewMemory {
                    kind: if i % 3 == 0 { "fact" } else { "session" }.to_string(),
                    text: corpus(i),
                    importance: Some(0.75),
                    importance_src: ImportanceSrc::Rule,
                    session_key: format!("bench-session-{}", i / 50),
                    ..Default::default()
                },
                None,
                1_700_000_000_000 + i as i64,
            )
            .expect("write");
    }
    let build_ms = t0.elapsed().as_millis();
    let st = store.stats().expect("stats");

    let probes = probe_queries(env_usize("MARGUERITE_BENCH_QUERIES", DEFAULT_QUERIES));
    let mut lat: Vec<u128> = Vec::with_capacity(probes.len());
    let mut modes: BTreeMap<String, usize> = BTreeMap::new();
    let mut hits_total = 0usize;
    let t1 = Instant::now();
    for q in &probes {
        let req = SearchRequest::new(q);
        let out = search(store.conn(), &req, 1_760_000_000_000).expect("search");
        lat.push(out.elapsed_us);
        *modes.entry(out.mode.as_str().to_string()).or_insert(0) += 1;
        hits_total += out.hits.len();
    }
    let search_total_ms = t1.elapsed().as_millis();

    // 两路各自的单独代价（判断「向量路值不值这几毫秒」的直接证据）
    let t2 = Instant::now();
    for q in probes.iter().take(50) {
        let req = SearchRequest {
            allow_vector: false,
            ..SearchRequest::new(q)
        };
        let _ = search(store.conn(), &req, 1_760_000_000_000).expect("lexical");
    }
    let lexical_ms50 = t2.elapsed().as_millis();
    let t3 = Instant::now();
    for q in probes.iter().take(50) {
        let req = SearchRequest::new(q);
        let _ = search(store.conn(), &req, 1_760_000_000_000).expect("hybrid");
    }
    let hybrid_ms50 = t3.elapsed().as_millis();

    let db_bytes = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    // 行数对账走集合差而不是计数相等（`IndexIntegrity` 的口径）：
    // 「一边少一条、另一边多一条」用 COUNT(*) 是看不出来的。
    let integrity = store.index_integrity().expect("integrity");
    report(
        "index_build_and_search_latency",
        json!({
            "rows": rows,
            "rowsTotal": st.rows_total,
            "rowsActive": st.rows_active,
            "rowsInvalid": st.rows_invalid,
            "indexBuildMs": build_ms,
            "writePerRowUs": build_ms * 1000 / rows.max(1) as u128,
            "ftsRows": st.fts_rows,
            "trigramRows": st.trigram_rows,
            "vectorRows": st.vector_rows,
            "ledgerRows": st.ledger_rows,
            "ftsOrphans": integrity.fts_orphans,
            "trigramOrphans": integrity.trigram_orphans,
            "missingFromFts": integrity.missing_from_fts,
            "rawMatchProbeOk": integrity.raw_match_probe_ok,
            "dbBytes": db_bytes,
            "bytesPerRow": db_bytes / rows.max(1) as u64,
            "queries": probes.len(),
            "searchTotalMs": search_total_ms,
            "searchP50Us": percentile_us(&lat, 0.50),
            "searchP95Us": percentile_us(&lat, 0.95),
            "searchP99Us": percentile_us(&lat, 0.99),
            "avgHitsPerQuery": hits_total as f64 / probes.len() as f64,
            "modes": modes,
            "lexicalOnlyMs50": lexical_ms50,
            "hybridMs50": hybrid_ms50,
            "semantic": st.embedding_semantic,
            "embeddingModel": st.embedding_model,
            "vectorState": st.vector_state,
        }),
    );
    cleanup(&path);
}

/// 口径换代的索引重建耗时（设计册 M3 的代价账）。
#[test]
#[ignore = "万级库基准，显式运行"]
fn rebuild_indexes_latency() {
    vector::reset_embedder();
    let rows = env_usize("MARGUERITE_BENCH_ROWS", DEFAULT_ROWS).min(10_000);
    let (path, store) = isolated_store("rebuild");
    for i in 0..rows {
        store
            .write_at(
                &NewMemory {
                    kind: "fact".to_string(),
                    text: corpus(i),
                    importance: Some(0.75),
                    ..Default::default()
                },
                None,
                1_700_000_000_000 + i as i64,
            )
            .expect("write");
    }
    // 造出口径换代：把库里的 segment_version 改成一个旧值
    store
        .conn()
        .execute(
            "INSERT INTO meta (key, value) VALUES ('segment_version','stale-v0')
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            [],
        )
        .unwrap();
    let t = Instant::now();
    let r = migrate::rebuild_indexes(store.conn(), 1_760_000_000_000).expect("rebuild");
    let ms = t.elapsed().as_millis();
    report(
        "rebuild_indexes_latency",
        json!({
            "rows": rows,
            "rebuildMs": ms,
            "perRowUs": ms * 1000 / rows.max(1) as u128,
            "ftsRows": r.fts_rows,
            "trigramRows": r.trigram_rows,
            "vectorRows": r.vector_rows,
            "vectorEmbedded": r.vector_embedded,
            "vectorFailed": r.vector_failed,
            "tokenizerWasStale": r.tokenizer_was_stale,
            "chineseTokenizationOk": r.chinese_tokenization_ok,
            "probeQueries": r.probe_queries,
            "probeHits": r.probe_hits,
            "vectorState": r.vector_state,
        }),
    );
    cleanup(&path);
}

/// 分词 / 关键词 / 嵌入的单次成本（决定写入管线能不能默认开）。
#[test]
#[ignore = "微基准，显式运行"]
fn segmenter_and_embedder_unit_cost() {
    vector::reset_embedder();
    let iterations = env_usize("MARGUERITE_BENCH_ITERS", 5_000);
    let mut checksum = 0usize;

    let t = Instant::now();
    for i in 0..iterations {
        checksum += segment::segment(&corpus(i)).split(' ').count();
    }
    let segment_us = t.elapsed().as_micros() as f64 / iterations as f64;

    let t = Instant::now();
    for i in 0..iterations {
        checksum += segment::keywords(&corpus(i), 8).len();
    }
    let keywords_us = t.elapsed().as_micros() as f64 / iterations as f64;

    let emb = vector::current_embedder();
    let t = Instant::now();
    for i in 0..iterations {
        checksum += emb.embed(&corpus(i)).map(|v| v.len()).unwrap_or(0);
    }
    let embed_us = t.elapsed().as_micros() as f64 / iterations as f64;

    let t = Instant::now();
    for i in 0..iterations {
        checksum += crate::memory::importance::rule_score(&corpus(i))
            .signals
            .len();
    }
    let score_us = t.elapsed().as_micros() as f64 / iterations as f64;

    report(
        "segmenter_and_embedder_unit_cost",
        json!({
            "iterations": iterations,
            "segmentUsPerDoc": segment_us,
            "keywordsUsPerDoc": keywords_us,
            "embed512UsPerDoc": embed_us,
            "ruleScoreUsPerDoc": score_us,
            "checksum": checksum,
        }),
    );
}

/// vec0 KNN 单独时延（把「融合前的那一路」拆出来测，免得把 SQL 开销算给向量）。
#[test]
#[ignore = "万级库基准，显式运行"]
fn vector_knn_latency() {
    vector::reset_embedder();
    let rows = env_usize("MARGUERITE_BENCH_ROWS", DEFAULT_ROWS).min(10_000);
    let (path, store) = isolated_store("knn");
    for i in 0..rows {
        store
            .write_at(
                &NewMemory {
                    kind: "fact".to_string(),
                    text: corpus(i),
                    importance: Some(0.75),
                    ..Default::default()
                },
                None,
                1_700_000_000_000 + i as i64,
            )
            .expect("write");
    }
    let probes = probe_queries(200);
    let mut lat: Vec<u128> = Vec::new();
    for q in &probes {
        let v = vector::current_embedder().embed(q).expect("embed");
        let t = Instant::now();
        let hits = vector::search_knn(
            store.conn(),
            &v,
            crate::memory::retrieval::ROUTE_TOP_K,
            None,
        )
        .expect("knn");
        lat.push(t.elapsed().as_micros());
        assert!(!hits.is_empty(), "万级库上 top-50 KNN 不得为空");
    }
    report(
        "vector_knn_latency",
        json!({
            "rows": rows,
            "dim": vector::DEFAULT_VEC_DIM,
            "k": crate::memory::retrieval::ROUTE_TOP_K,
            "queries": probes.len(),
            "p50Us": percentile_us(&lat, 0.50),
            "p95Us": percentile_us(&lat, 0.95),
            "p99Us": percentile_us(&lat, 0.99),
        }),
    );
    cleanup(&path);
}

/// 向量距离分档（`VEC_MAX_COSINE_DISTANCE = 0.70` 这个阈值的取证表）。
///
/// 为什么单独立一个用例：`retrieval.rs` 把 0.70 写成了契约，注释里引用本报告的
/// 「向量距离分档」表。阈值没有自己的读数，就等于又造了一个没人量过的魔数
/// （`tiered.rs:7-13` 那次「三系数从未被测量」的教训，本册不得重犯）。
///
/// 分档口径：
/// - `same_topic`：同主题、不同措辞的改述对（8 主题 × 8 尾巴 = 64 行，两两有序对）；
/// - `cross_topic`：不同主题的对（阈值该挡住的那一类）；
/// - `unrelated_vs_single`：一句完全不相干的话，撞「库里只有唯一一条」——
///   KNN 永远会返回它，这正是旧阈值 0.85 兜不住、必须收紧的直接动因；
/// - `long_vs_short`：8 字查询 vs 45 字文档的同主题对（哈希后端按词元重叠算相似度，
///   长文档稀释狠，这类改述本来就归词法路，阈值挡它是预期行为不是漏检）。
///
/// 距离口径：**阈值作用在 vec0 自报的 `distance` 上**（`distance_metric=cosine` 下即 `1 − cos θ`），
/// 所以先用 `search_knn` 抽查若干对，与 Rust 侧 `1 − dot` 逐条核对偏差并落盘（`agreementSampled` /
/// `agreementMaxDev`）；核对通过后，2 016 个两两对用 `1 − dot` 算——同一进程里开 64 次 KNN 只为
/// 拿同一批距离，慢且没有额外信息量。不相干句与长短悬殊两档**必须**走真实 `search_knn`
/// （它们要证明的正是「KNN 永远会返回点什么」）。
#[test]
#[ignore = "万级库基准，显式运行"]
fn vector_distance_tiers() {
    vector::reset_embedder();
    // 本用例同时是「open 之前必须注册扩展」这条顺序契约的取证点：
    // 单独跑（`--exact`）时它就是全进程第一个 memory.db，状态若是 `init-failed`
    // 说明注册顺序又被人改回 open 之后了。
    let path = temp_db("tiers");
    let store = MemoryStore::open(&path).expect("open");
    let fresh_state = vector::vector_state(store.conn());

    const TOPICS: [&str; 8] = [
        "数据库迁移需要双时态失效标记",
        "网关只监听回环地址不开放公网",
        "记忆检索用词法与向量两路召回",
        "中文分词修复后全文索引才可用",
        "遗忘曲线让会话片段按周退场",
        "嵌入模型版本戳记防止口径漂移",
        "冲突裁决只失效不删除记录",
        "关键词增强让专名查询走词法路",
    ];
    const TAILS: [&str; 8] = [
        "实测 p50 与 p95 都需要落盘",
        "预算每轮不超过两次模型调用",
        "回滚剧本必须可以核对",
        "索引里不留僵尸行",
        "画像与教训不参与衰减",
        "候选集内归一化避免量纲碾压",
        "降级原因要同时出现在响应与快照",
        "断点续跑不重放已完成部分",
    ];

    let embedder = vector::current_embedder();
    // (topic, tail, id, vector)
    let mut rows: Vec<(usize, usize, i64, Vec<f32>)> = Vec::new();
    for (t, topic) in TOPICS.iter().enumerate() {
        for (k, tail) in TAILS.iter().enumerate() {
            let text = format!("{}｜{}｜编号 {}-{}", topic, tail, t, k);
            let w = store
                .write_at(
                    &NewMemory {
                        kind: "fact".to_string(),
                        text: text.clone(),
                        importance: Some(0.75),
                        ..Default::default()
                    },
                    None,
                    1_700_000_000_000 + (t * 8 + k) as i64,
                )
                .expect("write");
            let v = embedder.embed(&text).expect("embed");
            rows.push((t, k, w.id, v));
        }
    }
    let vec_rows = vector::count(store.conn());

    // 1) 与 vec0 自报距离的一致性抽查（走真实 KNN 路径，含分区/非分区形态）
    let mut agreement: f64 = 0.0;
    let mut sampled = 0usize;
    for v in rows.iter().take(6).map(|r| &r.3) {
        let hits = vector::search_knn(store.conn(), v, 5, None).expect("knn");
        for (id, d0) in &hits {
            if let Some((_, _, _, other)) = rows.iter().find(|r| &r.2 == id) {
                let dot: f64 = v
                    .iter()
                    .zip(other.iter())
                    .map(|(a, b)| (a * b) as f64)
                    .sum();
                agreement = agreement.max((d0 - (1.0 - dot)).abs());
                sampled += 1;
            }
        }
    }

    // 2) 两两分档（64 行 → 2016 有序对，够用且不糊）
    let (mut same, mut cross) = (Vec::new(), Vec::new());
    for a in rows.iter() {
        for b in rows.iter() {
            if a.2 == b.2 {
                continue;
            }
            let dot: f64 =
                a.3.iter()
                    .zip(b.3.iter())
                    .map(|(x, y)| (*x as f64) * (*y as f64))
                    .sum();
            let d = 1.0 - dot;
            if a.0 == b.0 && a.1 != b.1 {
                same.push((d * 1000.0).round() / 1000.0);
            } else if a.0 != b.0 {
                cross.push((d * 1000.0).round() / 1000.0);
            }
        }
    }
    let over = |xs: &[f64]| {
        xs.iter()
            .filter(|x| **x > crate::memory::retrieval::VEC_MAX_COSINE_DISTANCE)
            .count()
    };
    let us: Vec<u128> = same.iter().map(|x| (x * 1000.0) as u128).collect();
    let uc: Vec<u128> = cross.iter().map(|x| (x * 1000.0) as u128).collect();
    let same_p50 = percentile_us(&us, 0.50) as f64 / 1000.0;
    let cross_p50 = percentile_us(&uc, 0.50) as f64 / 1000.0;

    // 3) 不相干句 vs 单行库（阈值必须挡住的那条噪声）。
    // 用隔离库而不是 `MemoryStore::open`：生产入口会先做 M2 影子导入，
    // 那会让「库里只有唯一一条」这个前提不成立（本机实测多 1 646 行）。
    let (solo_path, solo) = isolated_store("solo");
    solo.write_at(
        &NewMemory {
            kind: "fact".to_string(),
            text: "记忆库的重建批次限制为每批五百行".to_string(),
            importance: Some(0.75),
            ..Default::default()
        },
        None,
        1_700_000_001_000,
    )
    .expect("write solo");
    let unrelated = embedder
        .embed("今天下午去超市买牛奶和全麦面包")
        .expect("embed");
    let solo_hits = vector::search_knn(solo.conn(), &unrelated, 3, None).expect("knn solo");
    let unrelated_dist = solo_hits.first().map(|(_, d)| *d).unwrap_or(-1.0);
    cleanup(&solo_path);

    // 4) 长短悬殊的同主题（词法路负责的那一类）
    let short = embedder.embed("中文分词修复").expect("embed");
    let long_doc = format!(
        "{}，补充说明：{}，用于长短悬殊的检索基准验证。",
        TOPICS[3], TAILS[0]
    );
    let long = embedder.embed(&long_doc).expect("embed");
    let long_dot: f64 = short
        .iter()
        .zip(long.iter())
        .map(|(a, b)| (*a as f64) * (*b as f64))
        .sum();

    report(
        "vector_distance_tiers",
        json!({
            "threshold": crate::memory::retrieval::VEC_MAX_COSINE_DISTANCE,
            "rows": rows.len(),
            "storeOpenMode": "MemoryStore::open（含 M2 影子导入，故 vectorRowsInDb > rows）",
            "vectorRowsInDb": vec_rows,
            "freshOpenVectorState": fresh_state.label(),
            "agreementSampled": sampled,
            "agreementMaxDev": agreement,
            "sameTopicPairs": same.len(),
            "sameTopicMin": same.iter().cloned().fold(f64::INFINITY, f64::min),
            "sameTopicP50": same_p50,
            "sameTopicMax": same.iter().cloned().fold(f64::MIN, f64::max),
            "sameTopicOverThreshold": over(&same),
            "crossTopicPairs": cross.len(),
            "crossTopicMin": cross.iter().cloned().fold(f64::INFINITY, f64::min),
            "crossTopicP50": cross_p50,
            "crossTopicMax": cross.iter().cloned().fold(f64::MIN, f64::max),
            "crossTopicOverThreshold": over(&cross),
            "unrelatedVsSingleRow": unrelated_dist,
            "soloKnnHits": solo_hits.len(),
            "longVsShortSameTopic": 1.0 - long_dot,
            "semantic": embedder.model().semantic,
            "model": embedder.model().model_id,
        }),
    );
    cleanup(&path);
}

fn cleanup(path: &std::path::Path) {
    if let Some(dir) = path.parent() {
        if let Err(e) = std::fs::remove_dir_all(dir) {
            eprintln!("基准临时目录清理失败（不影响结论）: {e}");
        }
    }
}
