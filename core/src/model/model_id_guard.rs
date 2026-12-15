//! 模型 id 改写闸门。
//!
//! # 背景
//!
//! 本地路由/档位规则会把用户选定的模型改写成规则表里的另一个 id。真实现场：
//! `glm-5.3-flash`（配置正确）被改写成 `deepseek/deepseek-v4-flash` 发往同一
//! 自定义网关，上游没有该 id，直接 400（`SOLO business code 4001`）。
//!
//! 规则表里的 id 只在**它所属的 provider** 里有意义。跨 provider 套用时，
//! 唯一可靠的判据是「目标 provider 的真实模型清单里是否有这个 id」。
//!
//! # 硬规则
//!
//! 1. 清单里**有** → 允许改写，并记下依据与来源；
//! 2. 清单里**没有** → 不改写，原样发出（让上游报出真实错误，而不是猜一个名字）；
//! 3. 清单**取不到** → 同样不改写。宁可原样发出去报错，也不引入不可解释的改写。
//!
//! 清单来源是 `GET {base_url}/models` 的真实返回（由 preflight 探测后写入本模块
//! 的进程级目录）。没有探测过就视为「取不到」，不做改写。

use std::collections::{HashMap, HashSet};
use std::sync::{OnceLock, RwLock};

/// 目标 provider 的清单查询结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatalogLookup {
    /// 清单已取到，且包含目标 id。
    Present,
    /// 清单已取到，但不包含目标 id。
    Absent,
    /// 清单未取到（未探测 / 探测失败）。
    Unavailable,
}

/// 一次改写的裁决结果（可日志化、可单测）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RewriteDecision {
    /// 允许改写。
    Rewrite {
        from: String,
        to: String,
        /// 清单来源（如 `GET /models`）。
        evidence: String,
    },
    /// 保持原 id（拒绝改写）。
    Keep {
        from: String,
        attempted: String,
        /// 稳定原因：`not_in_catalog` / `catalog_unavailable` / `same_model`。
        reason: &'static str,
        evidence: String,
    },
}

impl RewriteDecision {
    pub fn applied(&self) -> bool {
        matches!(self, Self::Rewrite { .. })
    }

    /// 目标 id（无论是否改写）。
    pub fn effective_model(&self) -> &str {
        match self {
            Self::Rewrite { to, .. } => to,
            Self::Keep { from, .. } => from,
        }
    }
}

/// 纯判定：不访问全局状态，便于三条例测直接单跑。
pub fn decide(from: &str, to: &str, lookup: CatalogLookup, evidence: &str) -> RewriteDecision {
    if from == to {
        return RewriteDecision::Keep {
            from: from.to_string(),
            attempted: to.to_string(),
            reason: "same_model",
            evidence: evidence.to_string(),
        };
    }
    match lookup {
        CatalogLookup::Present => RewriteDecision::Rewrite {
            from: from.to_string(),
            to: to.to_string(),
            evidence: evidence.to_string(),
        },
        CatalogLookup::Absent => RewriteDecision::Keep {
            from: from.to_string(),
            attempted: to.to_string(),
            reason: "not_in_catalog",
            evidence: evidence.to_string(),
        },
        CatalogLookup::Unavailable => RewriteDecision::Keep {
            from: from.to_string(),
            attempted: to.to_string(),
            reason: "catalog_unavailable",
            evidence: evidence.to_string(),
        },
    }
}

/// 目录键：同一 base_url 视为同一上游（大小写与尾斜杠不敏感）。
pub fn endpoint_key(base_url: &str) -> String {
    base_url.trim().trim_end_matches('/').to_ascii_lowercase()
}

/// 归一化模型 id（大小写与首尾空白不敏感；不做前缀猜测）。
pub fn normalize_model_id(model: &str) -> String {
    model.trim().to_ascii_lowercase()
}

#[derive(Debug, Clone)]
struct CatalogEntry {
    ids: HashSet<String>,
    source: String,
}

/// 进程级模型清单目录：preflight 探测成功后写入，路由改写前查询。
#[derive(Default)]
pub struct ModelCatalog {
    entries: RwLock<HashMap<String, CatalogEntry>>,
}

impl ModelCatalog {
    /// 记录某上游的模型清单。
    pub fn record(&self, endpoint: &str, ids: Vec<String>, source: &str) {
        let ids = ids.into_iter().map(|id| normalize_model_id(&id)).collect();
        if let Ok(mut guard) = self.entries.write() {
            guard.insert(
                endpoint_key(endpoint),
                CatalogEntry {
                    ids,
                    source: source.to_string(),
                },
            );
        }
    }

    /// 查询某个 id 是否在该上游清单中。
    pub fn lookup(&self, endpoint: &str, model: &str) -> CatalogLookup {
        let Ok(guard) = self.entries.read() else {
            return CatalogLookup::Unavailable;
        };
        let Some(entry) = guard.get(&endpoint_key(endpoint)) else {
            return CatalogLookup::Unavailable;
        };
        if entry.ids.contains(&normalize_model_id(model)) {
            CatalogLookup::Present
        } else {
            CatalogLookup::Absent
        }
    }

    /// 清单来源（用于日志）；未取到返回 `None`。
    pub fn source_of(&self, endpoint: &str) -> Option<String> {
        self.entries
            .read()
            .ok()
            .and_then(|guard| guard.get(&endpoint_key(endpoint)).map(|e| e.source.clone()))
    }

    pub fn clear(&self) {
        if let Ok(mut guard) = self.entries.write() {
            guard.clear();
        }
    }
}

/// 全局目录（进程级）。
pub fn global() -> &'static ModelCatalog {
    static CATALOG: OnceLock<ModelCatalog> = OnceLock::new();
    CATALOG.get_or_init(ModelCatalog::default)
}

/// 单测支撑：显式声明「该上游的模型清单已探测到」。
///
/// 为什么需要它：`guard_model_rewrite` 是 fail-closed —— 清单未探测到就**拒绝改写**。
/// 生产上清单由 `marguerite model check` 的 `GET /models` 写入；单测不联网，
/// 所以任何「期望改写生效」的断言，必须先声明前置条件，否则测的是一个
/// 永远不会发生的改写。**这不是放宽守卫**：`decide` 的三态语义一字未改。
#[cfg(test)]
pub(crate) mod test_support {
    use super::{endpoint_key, global};
    use std::collections::{HashMap, HashSet};
    use std::sync::Mutex;

    /// 路由表 + 故障转移拓扑里出现的全部**上游模型 id**。
    ///
    /// 注意这里是 `profile.model` 那一层（发给上游的 id），不是 `profile.id`
    /// （档案名）。两者不是一回事：`deepseek-v4-flash` 档案的 `model` 是
    /// `deepseek-flash`。`effective_model_fields_at` 写进 `model_name` 的也是
    /// 前者，所以断言里出现的名字必须是这一层。
    pub const BASE_MODEL_IDS: &[&str] = &[
        "claude-haiku-4",
        "claude-opus-4",
        "claude-sonnet-4",
        "deepseek-flash",
        "deepseek-v4-pro",
        "gpt-4o",
        "gpt-4o-mini",
    ];

    /// 声明某 endpoint 的清单已探测到；`extra` 用于测试里自造的模型名。
    ///
    /// 并发安全：全局目录是进程级共享的，而 `record` 是**覆盖**语义（生产上必须
    /// 覆盖，否则上游已下架的 id 会残留在清单里、把守卫架空）。所以这里按
    /// endpoint 累积并集，并在同一把锁内完成「读旧并集 → 写新并集」，
    /// 避免并行用例互相抹掉对方的 seed。
    pub fn seed_catalog_for(endpoint: &str, extra: &[&str]) {
        static ACC: Mutex<Option<HashMap<String, HashSet<String>>>> = Mutex::new(None);
        let mut acc = ACC.lock().unwrap_or_else(|poison| poison.into_inner());
        let map = acc.get_or_insert_with(HashMap::new);
        let entry = map.entry(endpoint_key(endpoint)).or_default();
        for id in BASE_MODEL_IDS.iter().chain(extra.iter()) {
            entry.insert((*id).to_string());
        }
        let ids: Vec<String> = entry.iter().cloned().collect();
        global().record(endpoint, ids, "test-seed:catalog-declared");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ① 清单里有 → 改写并记录依据。
    #[test]
    fn applies_rewrite_when_target_exists_in_catalog() {
        let decision = decide(
            "glm-5.3-flash",
            "glm-5.3",
            CatalogLookup::Present,
            "GET /models",
        );
        assert!(decision.applied());
        assert_eq!(decision.effective_model(), "glm-5.3");
        match decision {
            RewriteDecision::Rewrite { from, to, evidence } => {
                assert_eq!(from, "glm-5.3-flash");
                assert_eq!(to, "glm-5.3");
                assert_eq!(evidence, "GET /models");
            }
            other => panic!("应允许改写，实际 {other:?}"),
        }
    }

    /// ② 清单里没有 → 不改写，并留下拒绝记录。
    #[test]
    fn rejects_rewrite_when_target_absent_from_catalog() {
        let decision = decide(
            "glm-5.3-flash",
            "deepseek/deepseek-v4-flash",
            CatalogLookup::Absent,
            "GET /models",
        );
        assert!(!decision.applied());
        assert_eq!(decision.effective_model(), "glm-5.3-flash");
        match decision {
            RewriteDecision::Keep {
                from,
                attempted,
                reason,
                evidence,
            } => {
                assert_eq!(from, "glm-5.3-flash");
                assert_eq!(attempted, "deepseek/deepseek-v4-flash");
                assert_eq!(reason, "not_in_catalog");
                assert_eq!(evidence, "GET /models");
            }
            other => panic!("应拒绝改写，实际 {other:?}"),
        }
    }

    /// ③ 清单取不到 → 不改写（宁可按原 id 报错，也不猜）。
    #[test]
    fn rejects_rewrite_when_catalog_unavailable() {
        let decision = decide(
            "glm-5.3-flash",
            "deepseek-flash",
            CatalogLookup::Unavailable,
            "n/a",
        );
        assert!(!decision.applied());
        match decision {
            RewriteDecision::Keep { reason, .. } => assert_eq!(reason, "catalog_unavailable"),
            other => panic!("应拒绝改写，实际 {other:?}"),
        }
    }

    #[test]
    fn same_model_is_a_noop_without_catalog_noise() {
        let decision = decide(
            "glm-5.3-flash",
            "glm-5.3-flash",
            CatalogLookup::Unavailable,
            "n/a",
        );
        assert!(!decision.applied());
        match decision {
            RewriteDecision::Keep { reason, .. } => assert_eq!(reason, "same_model"),
            other => panic!("应视为无需改写，实际 {other:?}"),
        }
    }

    #[test]
    fn catalog_matches_case_insensitively_and_ignores_trailing_slash() {
        let catalog = ModelCatalog::default();
        catalog.record(
            "HTTPS://API.Example.com/v1/",
            vec!["GLM-5.3".into()],
            "GET /models",
        );
        assert_eq!(
            catalog.lookup("https://api.example.com/v1", "glm-5.3"),
            CatalogLookup::Present
        );
        assert_eq!(
            catalog.lookup("https://api.example.com/v1", "deepseek-flash"),
            CatalogLookup::Absent
        );
        assert_eq!(
            catalog.lookup("https://other.example.com/v1", "glm-5.3"),
            CatalogLookup::Unavailable
        );
        assert_eq!(
            catalog.source_of("https://api.example.com/v1"),
            Some("GET /models".to_string())
        );
    }
}
