//! 可复现的 KB 证据检索夹具：输出真实 `KnowledgeBase` 的 top1/citation。
//!
//! 运行：cargo run -p marguerite-core --bin kb_evidence_eval --quiet > results.json
//! 然后取 `KB_EVAL_JSON:` 后的 JSON 交给 scripts/eval-kb-evidence.py --results。
//! 这是合成 smoke fixture，不是 MultiHop-RAG / FRAMES，也不衡量多跳推理。

use marguerite_core::kb::store::KnowledgeBase;

/// 合成夹具内嵌在源码里：不再 `include_str!` gitignore 的 `artifacts/` 文件，
/// 干净 clone 也能 `cargo build --workspace`。夹具本身仍标注 synthetic。
const FIXTURE: &str = r#"{"case_id":"c01","query_token":"zqxvev0001","doc_id":"doc_0","chunk_index":1,"source":"synthetic","note":"唯一证据词，仅用于检索定位，不是公开 benchmark"}
{"case_id":"c02","query_token":"zqxvev0002","doc_id":"doc_1","chunk_index":1,"source":"synthetic","note":"唯一证据词，仅用于检索定位，不是公开 benchmark"}
{"case_id":"c03","query_token":"zqxvev0003","doc_id":"doc_2","chunk_index":1,"source":"synthetic","note":"唯一证据词，仅用于检索定位，不是公开 benchmark"}
{"case_id":"c04","query_token":"zqxvev0004","doc_id":"doc_3","chunk_index":1,"source":"synthetic","note":"唯一证据词，仅用于检索定位，不是公开 benchmark"}
"#;

fn main() {
    let fixture = FIXTURE;
    let mut kb = KnowledgeBase::new();
    let mut cases = serde_json::Map::new();
    for line in fixture.lines().filter(|line| !line.trim().is_empty()) {
        let row: serde_json::Value = serde_json::from_str(line).expect("valid fixture");
        let case_id = row["case_id"]
            .as_str()
            .expect("fixture row.case_id 必须是字符串");
        let token = row["query_token"]
            .as_str()
            .expect("fixture row.query_token 必须是字符串");
        let expected_doc = row["doc_id"]
            .as_str()
            .expect("fixture row.doc_id 必须是字符串");
        let actual_doc = kb.add_document(
            &format!("synthetic-{case_id}"),
            &format!("背景段落 {case_id}。\n\n唯一证据标记 {token} 位于第二块。"),
        );
        assert_eq!(
            actual_doc, expected_doc,
            "fixture doc ids must follow insertion order"
        );
        let hits = kb.retrieve(token, 5);
        let items: Vec<serde_json::Value> = hits
            .into_iter()
            .map(|hit| {
                serde_json::json!({
                    "doc_id": hit.doc_id,
                    "chunk_index": hit.chunk_index,
                    "citation": hit.citation,
                    "chunk": hit.chunk,
                })
            })
            .collect();
        cases.insert(case_id.to_string(), serde_json::json!({ "items": items }));
    }
    println!("KB_EVAL_JSON:{}", serde_json::json!({ "cases": cases }));
}
