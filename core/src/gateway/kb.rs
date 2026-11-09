//! 知识图谱 RPC：全量图谱 / 相关节点 / 项目级图谱。
//!
//! 为前端「知识图谱」与「项目图谱」面板提供只读视图。
//! 图谱在返回前会自动从经验台账增量索引进图（幂等，按 doc_id 去重）。

use serde_json::{json, Value};

use crate::gateway::_helpers::param_str;
use crate::memory::ExperienceLedger;
use crate::persistence::config::Config;

/// `kb.graph.view`：返回全量图谱（含节点度、边、统计）。
pub fn kb_graph_view() -> Value {
    // 关系图谱自动化：从经验台账（历史记忆）自动抽取实体-关系索引进图，
    // 使图谱反映历史记录/上下文/会话沉淀，而非仅手动灌入。
    if let Err(error) = auto_index_experience_graph() {
        return json!({
            "ok": false,
            "code": "KB_AUTO_INDEX_FAILED",
            "error": error,
            "nodes": [],
            "edges": [],
        });
    }

    let graph = match crate::kb::graph::global_graph().lock() {
        Ok(g) => g,
        Err(_) => return json!({ "ok": false, "error": "图谱锁获取失败" }),
    };
    let mut degree: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for e in graph.edges() {
        *degree.entry(e.from.clone()).or_insert(0) += 1;
        *degree.entry(e.to.clone()).or_insert(0) += 1;
    }
    let nodes: Vec<Value> = graph
        .entities()
        .into_iter()
        .map(|id| json!({ "id": id, "degree": degree.get(id).copied().unwrap_or(0) }))
        .collect();
    let edges: Vec<Value> = graph
        .edges()
        .iter()
        .map(|e| json!({ "from": e.from, "to": e.to, "kind": e.kind.label(), "weight": e.weight }))
        .collect();
    json!({ "ok": true, "nodes": nodes, "edges": edges, "entity_count": graph.entity_count(), "edge_count": graph.edge_count() })
}

/// 把经验台账（历史记忆）的最近经验自动索引进全局图谱（幂等，按 doc_id 去重）。
pub fn auto_index_experience_graph() -> Result<(), String> {
    auto_index_experience_graph_at(&Config::data_dir().join("marguerite_experience.db"))
}

fn auto_index_experience_graph_at(db_path: &std::path::Path) -> Result<(), String> {
    if !db_path.exists() {
        return Ok(());
    }
    let mut ledger = ExperienceLedger::new(db_path);
    ledger
        .init()
        .map_err(|e| format!("打开经验台账 {} 失败: {e}", db_path.display()))?;
    let exps = ledger
        .list_recent(100)
        .map_err(|e| format!("读取经验台账 {} 失败: {e}", db_path.display()))?;
    let mut graph = crate::kb::graph::global_graph()
        .lock()
        .map_err(|_| "图谱锁获取失败".to_string())?;
    for e in &exps {
        let doc_id = format!("exp:{}", e.id);
        if graph.entities_in_document(&doc_id).is_empty() {
            let text = format!("{} {}", e.title, e.body);
            graph.index_document(&doc_id, &text);
        }
    }
    Ok(())
}

/// `kb.graph.related`：查询某实体的相关节点。
pub fn kb_graph_related(params: &Value) -> Value {
    let entity = param_str(params, "entity", "entity", "");
    let graph = match crate::kb::graph::global_graph().lock() {
        Ok(g) => g,
        Err(_) => return json!({ "ok": false, "error": "图谱锁获取失败" }),
    };
    json!({ "entity": entity, "related": graph.neighbors(entity) })
}

/// `graph.project.list`：列出所有项目级图谱。
pub fn graph_project_list() -> Value {
    let items: Vec<Value> = crate::kb::project_graph::list()
        .into_iter()
        .map(|(key, project, nodes, edges)| json!({ "key": key, "project": project, "nodes": nodes, "edges": edges }))
        .collect();
    json!({ "items": items, "total": items.len() })
}

/// `graph.project.view`：查看某项目的图谱。
pub fn graph_project_view(params: &Value) -> Value {
    let project = param_str(params, "project", "project", "");
    if project.is_empty() {
        return json!({ "ok": false, "error": "graph.project.view 需要 project（项目文件夹绝对路径）" });
    }
    match crate::kb::project_graph::load(project) {
        Ok(g) => serde_json::to_value(g).unwrap_or(json!({ "ok": false, "error": "序列化失败" })),
        Err(e) => json!({ "ok": false, "error": e }),
    }
}

fn project_graph_from_params(
    params: &Value,
    project: &str,
) -> Result<crate::kb::project_graph::ProjectGraph, String> {
    let mut graph = crate::kb::project_graph::ProjectGraph {
        project: project.to_string(),
        ..Default::default()
    };
    match params.get("nodes") {
        None | Some(Value::Null) => {}
        Some(Value::Array(nodes)) => {
            for (index, node) in nodes.iter().enumerate() {
                let id = node.get("id").and_then(Value::as_str).unwrap_or("").trim();
                let kind = node
                    .get("kind")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                if id.is_empty() || kind.is_empty() {
                    return Err(format!("nodes[{index}] 的 id/kind 不可为空"));
                }
                graph.nodes.push(crate::kb::project_graph::GraphNode {
                    id: id.to_string(),
                    kind: kind.to_string(),
                    label: node
                        .get("label")
                        .and_then(Value::as_str)
                        .map(String::from),
                });
            }
        }
        Some(_) => return Err("nodes 必须是数组".to_string()),
    }
    match params.get("edges") {
        None | Some(Value::Null) => {}
        Some(Value::Array(edges)) => {
            for (index, edge) in edges.iter().enumerate() {
                let from = edge
                    .get("from")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                let to = edge.get("to").and_then(Value::as_str).unwrap_or("").trim();
                if from.is_empty() || to.is_empty() {
                    return Err(format!("edges[{index}] 的 from/to 不可为空"));
                }
                graph.edges.push(crate::kb::project_graph::GraphEdge {
                    from: from.to_string(),
                    to: to.to_string(),
                    kind: edge
                        .get("kind")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                });
            }
        }
        Some(_) => return Err("edges 必须是数组".to_string()),
    }
    graph.summary = format!(
        "手工保存：{} 节点 / {} 边（一项目一图）",
        graph.nodes.len(),
        graph.edges.len()
    );
    Ok(graph)
}

/// `graph.project.save`：保存某项目的图谱（前端手工编辑后回写）。
pub fn graph_project_save(params: &Value) -> Value {
    let project = param_str(params, "project", "project", "").trim();
    if project.is_empty() {
        return json!({ "ok": false, "error": "graph.project.save 需要 project" });
    }
    let graph = match project_graph_from_params(params, project) {
        Ok(graph) => graph,
        Err(error) => {
            return json!({ "ok": false, "code": "GRAPH_INVALID_PARAMS", "error": error })
        }
    };
    match crate::kb::project_graph::save(&graph) {
        Ok(()) => json!({ "ok": true, "nodes": graph.nodes.len(), "edges": graph.edges.len() }),
        Err(e) => json!({ "ok": false, "error": e }),
    }
}

/// `graph.project.delete`：删除某项目的图谱记录。
pub fn graph_project_delete(params: &Value) -> Value {
    let project = param_str(params, "project", "project", "");
    if project.is_empty() {
        return json!({ "ok": false, "error": "缺少 project" });
    }
    match crate::kb::project_graph::delete(project) {
        Ok(()) => json!({ "ok": true }),
        Err(e) => json!({ "ok": false, "error": e }),
    }
}

/// `graph.project.analyze`：对项目目录做图分析并自动建图。
pub fn graph_project_analyze(params: &Value) -> Value {
    let project = param_str(params, "project", "project", "");
    if project.is_empty() {
        return json!({ "ok": false, "error": "缺少 project" });
    }
    let max_files =
        crate::gateway::_helpers::param_i64(params, "maxFiles", "max_files", 200) as usize;
    match crate::kb::project_graph::analyze(project, max_files) {
        Ok(g) => serde_json::to_value(g).unwrap_or(json!({ "ok": false, "error": "序列化失败" })),
        Err(e) => json!({ "ok": false, "error": e }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_index_reports_a_corrupt_experience_database() {
        let dir = crate::tests::test_serialization::unique_temp_path("kb-corrupt-experience");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("experience.db");
        std::fs::write(&path, "not-a-sqlite-database").unwrap();
        let error = auto_index_experience_graph_at(&path).unwrap_err();
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(error.contains("打开经验台账"), "{error}");
    }

    #[test]
    fn project_graph_validation_rejects_invalid_items_instead_of_skipping() {
        let bad_node = json!({
            "nodes": [
                {"id": "valid", "kind": "module"},
                {"id": "", "kind": "module"},
            ],
        });
        assert!(project_graph_from_params(&bad_node, "project").is_err());
        let bad_edge = json!({
            "nodes": [{"id": "valid", "kind": "module"}],
            "edges": [{"from": "valid", "to": "", "kind": "uses"}],
        });
        assert!(project_graph_from_params(&bad_edge, "project").is_err());
        assert!(project_graph_from_params(&json!({"nodes": {}}), "project").is_err());
    }
}
