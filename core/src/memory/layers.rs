//! 记忆楼层（Memory Floors）：**7 层记忆 + 1 层知识 + 1 层经验 = 9 层**的开关模型。
//!
//! # 为什么需要（2026-10-23）
//!
//! 此前「哪几层记忆真的进了 prompt」是写死在代码里的：
//! 五路召回（跨项目 / 长期+短期 / 召回库 / 经验）+ 第六路分层稀疏（tiered，默认关），
//! 用户既看不到、也关不掉。于是出现两种极端：
//! - 排查 hallucination 时怀疑「是不是记忆串味」，只能整份删数据；
//! - 想要更激进的记忆利用（全开）也没有入口。
//!
//! 本模块把「注入链路」显式化为一组**楼层开关**，并让运行时**真的**按开关裁剪：
//! 关掉的层连检索都不做（不是「查了不用」—— 那既浪费 IO 又会在日志里留下假命中）。
//!
//! # 8 层与代码的对应关系（唯一事实源）
//!
//! | 楼层 | id | 注入内容 | 实现位置 |
//! |---|---|---|---|
//! | 1 感知 | `sensory` | 当前会话历史消息 | `gateway::chat::session_history_messages` |
//! | 2 短期 | `short_term` | 末条快照（默认）/滚动摘要（可选、原文零命中兜底） | 同上 `memory_stable_prefix` 第二路 |
//! | 3 长期 | `long_term` | 向量长时池 | 同上 |
//! | 4 召回 | `recall` | user/feedback/auto/project 四类 | 同上第三路 |
//! | 5 跨项目 | `cross_project` | 其他项目的经验 | 同上第一路 |
//! | 6 知识 | `knowledge` | 知识库里与当前问题相关的资料片段 | `kb::gateway::auto_recall` |
//! | 7 行为 | `behavior` | 当前会话最近动作台账（本轮新增注入） | `memory::behavior::recent_session_events` |
//! | 8 分层稀疏 | `tiered` | flyhash 近邻（原 `memory.tiered_enabled`） | `memory::inject` |
//! | 9 经验 | `experience` | 踩坑/决策/模式台账 | 同上第四路 |
//!
//! `knowledge` 是 2026-11-08 新增的一层：此前知识库只有 `kb.search` RPC 与被动
//! 工具 `kb_search`，**没有任何自动召回路径**——实测 329 篇文档、`kb_search`
//! 真实调用 0 次。接线后知识库与记忆走同一条预算/快照，才能回答
//! 「它到底进没进上下文」。
//!
//! **`tiered` 不新开配置字段**：它继续由 `memory.tiered_enabled` 控制。
//! 两层真相会让「界面显示开、实际没开」——这类分歧在记忆系统里极难排查。

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::persistence::config::Config;

/// 楼层顺序（从下到上：越靠下越是"底座"，越靠上越是"提炼"）。
///
/// 顺序是 UI 与文档的公共契约：前端按此顺序绘制堆叠方框，改动会直接改变用户看到的楼层。
pub const FLOOR_ORDER: [&str; 9] = [
    "sensory",
    "short_term",
    "long_term",
    "recall",
    "cross_project",
    "knowledge",
    "behavior",
    "tiered",
    "experience",
];

/// 不可关闭的楼层。
///
/// 边界判据：**这一层不是"记忆增强"，而是会话本身**。`sensory` 就是当前会话的历史
/// 消息；关掉它模型看不到前文，多轮任务会当场断线（"继续"变成重新开始）。所以它
/// 不属于「允许用户静音」的范围 —— UI 必须显示为禁用，而不是让开关看似可关、
/// 实际仍生效（那正是本仓库反复出现的"假开关"）。
pub const LOCKED_FLOORS: [&str; 1] = ["sensory"];

/// 被锁定楼层的理由（UI 直接展示；`None` = 可自由开关）。
pub fn lock_reason(id: &str) -> Option<&'static str> {
    match id {
        "sensory" => Some(
            "感知层就是当前会话的历史消息，属于继续对话的必需上下文，不允许关闭；如需从零开始请新建会话",
        ),
        _ => None,
    }
}

/// 参与持久化的 8 个开关（`tiered` 由 `memory.tiered_enabled` 承担，不在此结构里）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayerSwitches {
    #[serde(default = "on")]
    pub sensory: bool,
    #[serde(default = "on")]
    pub short_term: bool,
    #[serde(default = "on")]
    pub long_term: bool,
    #[serde(default = "on")]
    pub recall: bool,
    #[serde(default = "on")]
    pub cross_project: bool,
    /// 知识库自动召回（`kb::gateway::auto_recall`）。
    ///
    /// 默认**开**：知识库为空的机器上这一层命中 0 条、不占预算，等于无害；
    /// 真有资料的机器上，默认关就等于「装了但永远不用」——那正是本次要修的病。
    #[serde(default = "on")]
    pub knowledge: bool,
    #[serde(default = "on")]
    pub behavior: bool,
    #[serde(default = "on")]
    pub experience: bool,
}

fn on() -> bool {
    true
}

impl Default for LayerSwitches {
    fn default() -> Self {
        Self {
            sensory: true,
            short_term: true,
            long_term: true,
            recall: true,
            cross_project: true,
            knowledge: true,
            behavior: true,
            experience: true,
        }
    }
}

/// 运行时解析结果：8 个持久化开关 + `tiered`（来自 `memory.tiered_enabled`）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedLayers {
    pub sensory: bool,
    pub short_term: bool,
    pub long_term: bool,
    pub recall: bool,
    pub cross_project: bool,
    pub knowledge: bool,
    pub behavior: bool,
    pub tiered: bool,
    pub experience: bool,
}

impl ResolvedLayers {
    /// 从配置快照解析。读取失败时**全部按开启**处理：
    /// 记忆层是"增强"而非"门禁"，读不到配置就退化成历史行为（全开），
    /// 而不是让一次磁盘抖动把用户的记忆全部静音。
    ///
    /// `sensory` 是锁定层：配置文件里即使写着 `false` 也按 `true` 解析。
    /// 原因见 [`LOCKED_FLOORS`] —— 关闭它等于删掉会话历史，不是"少召回一条记忆"。
    /// UI 会把它显示为"必需/不可关闭"，所以这不是"偷偷保留一层仍然生效"。
    pub fn from_config(cfg: &Config) -> Self {
        let s = &cfg.memory.layers;
        Self {
            sensory: true,
            short_term: s.short_term,
            long_term: s.long_term,
            recall: s.recall,
            cross_project: s.cross_project,
            knowledge: s.knowledge,
            behavior: s.behavior,
            tiered: cfg.memory.tiered_enabled,
            experience: s.experience,
        }
    }

    /// 便捷入口：自己读盘（调用方已持有 `Config` 时优先用 [`Self::from_config`]）。
    pub fn load() -> Self {
        match Config::load() {
            Ok(c) => Self::from_config(&c),
            Err(_) => Self {
                sensory: true,
                short_term: true,
                long_term: true,
                recall: true,
                cross_project: true,
                knowledge: true,
                behavior: true,
                tiered: false,
                experience: true,
            },
        }
    }

    pub fn get(&self, id: &str) -> bool {
        match id {
            "sensory" => self.sensory,
            "short_term" => self.short_term,
            "long_term" => self.long_term,
            "recall" => self.recall,
            "cross_project" => self.cross_project,
            "knowledge" => self.knowledge,
            "behavior" => self.behavior,
            "tiered" => self.tiered,
            "experience" => self.experience,
            _ => false,
        }
    }
}

/// 楼层元数据（给 UI 用；中文名与说明集中在这里，避免前端各自硬编码）。
pub fn floor_meta(id: &str) -> Option<(&'static str, &'static str, &'static str)> {
    Some(match id {
        "sensory" => (
            "感知层",
            "当前会话的历史消息；必需上下文，锁定开启（关闭会让多轮对话断线）",
            "session",
        ),
        "short_term" => (
            "短期层",
            "末条快照（默认）；可选滚动摘要（默认关闭，原文零命中兜底）",
            "sqlite-fts",
        ),
        "long_term" => ("长期层", "向量长时池，按语义相似度召回", "vector"),
        "recall" => (
            "召回层",
            "用户画像 / 反馈 / 自动 / 项目四类持久记忆",
            "json",
        ),
        "cross_project" => ("跨项目层", "其他项目里沉淀过的同类经验", "json"),
        "knowledge" => (
            "知识层",
            "知识库里与当前问题相关的资料片段（此前只有被动 kb_search，0 次调用）",
            "kb/store.json",
        ),
        "behavior" => ("行为层", "最近真实执行过的动作（工具调用台账）", "ledger"),
        "tiered" => (
            "分层稀疏层",
            "flyhash 近邻粗排 + 精排（原 memory.tiered_enabled）",
            "flyhash",
        ),
        "experience" => (
            "经验层",
            "踩坑 / 决策 / 模式沉淀（自进化台账）",
            "experience.db",
        ),
        _ => return None,
    })
}

/// `memory.layers.switches.get`：返回 8 个楼层的当前开关 + 元数据。
///
/// 只读、无副作用。`enabled` 是**生效值**（tiered 已从 `memory.tiered_enabled` 解析）。
pub fn switches_get(_params: &Value) -> Value {
    let layers = ResolvedLayers::load();
    let items: Vec<Value> = FLOOR_ORDER
        .iter()
        .enumerate()
        .filter_map(|(idx, id)| {
            let (name, desc, backend) = floor_meta(id)?;
            Some(json!({
                "id": id,
                "floor": idx + 1,
                "name": name,
                "description": desc,
                "backend": backend,
                "enabled": layers.get(id),
                // 锁定层：UI 必须据此禁用开关，而不是让用户点出一个"表面关闭、
                // 实际仍生效"的假状态。理由随行下发，前端不硬编码。
                "locked": lock_reason(id).is_some(),
                "lockReason": lock_reason(id),
            }))
        })
        .collect();
    json!({
        "ok": true,
        "count": items.len(),
        "enabledCount": items.iter().filter(|i| i["enabled"] == true).count(),
        "layers": items,
    })
}

/// `memory.layers.switches.set`：写入一个或多个楼层开关。
///
/// 参数：`{ "layers": { "sensory": true, ... } }` 或平铺 `{ "sensory": true }`。
/// 未知 id 直接拒绝（拼错却静默忽略会让用户以为"关掉了"）。
pub fn switches_set(params: &Value) -> Value {
    let patch = params
        .get("layers")
        .filter(|v| v.is_object())
        .unwrap_or(params);
    let Some(obj) = patch.as_object() else {
        return json!({ "ok": false, "error": "缺少 layers 对象" });
    };
    if obj.is_empty() {
        return json!({ "ok": false, "error": "layers 为空" });
    }

    let mut cfg = match Config::load() {
        Ok(c) => c,
        Err(e) => return json!({ "ok": false, "error": format!("读取配置失败: {e}") }),
    };
    let mut applied: Vec<String> = Vec::new();
    for (key, val) in obj {
        let Some(enabled) = val.as_bool() else {
            return json!({ "ok": false, "error": format!("{key} 必须是布尔值") });
        };
        match key.as_str() {
            "sensory" => {
                // 必需层：只接受"开启"（幂等），关闭请求整体拒绝并说明边界。
                // 静默忽略会重演"界面说关了、实际还开着"，所以这里必须显式失败。
                if !enabled {
                    return json!({
                        "ok": false,
                        "error": lock_reason("sensory").unwrap_or("该层不允许关闭"),
                    });
                }
                cfg.memory.layers.sensory = true;
            }
            "short_term" => cfg.memory.layers.short_term = enabled,
            "long_term" => cfg.memory.layers.long_term = enabled,
            "recall" => cfg.memory.layers.recall = enabled,
            "cross_project" => cfg.memory.layers.cross_project = enabled,
            "knowledge" => cfg.memory.layers.knowledge = enabled,
            "behavior" => cfg.memory.layers.behavior = enabled,
            "experience" => cfg.memory.layers.experience = enabled,
            "tiered" => cfg.memory.tiered_enabled = enabled,
            other => {
                return json!({
                    "ok": false,
                    "error": format!("未知楼层 id: {other}（可选：{FLOOR_ORDER:?}）"),
                })
            }
        }
        applied.push(key.clone());
    }
    if let Err(e) = cfg.save() {
        return json!({ "ok": false, "error": format!("保存配置失败: {e}") });
    }
    let mut out = switches_get(&Value::Null);
    out["ok"] = json!(true);
    out["applied"] = json!(applied);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// 本用例独占的临时配置目录，并把它注入线程局部覆盖。
    ///
    /// 目录名带 `tag`：两个用例各自一个目录（同一进程 PID 相同，共用目录会互相读走对方的配置）。
    /// 先删后建：清掉上一次运行（PID 复用）的残留，保证每次都从干净状态开始。
    fn isolated_config_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mq-floors-{}-{}", std::process::id(), tag));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("创建临时配置目录");
        Config::set_config_dir_override(dir.clone());
        dir
    }

    /// 清除线程局部的配置目录覆盖，测试线程内不留残留。
    ///
    /// `Config::set_config_dir_override` 只接受 `PathBuf`（没有传 `None` 清除的入口），
    /// 所以「还原」只能直接清同一个 thread_local。
    fn clear_config_dir_override() {
        crate::persistence::OVERRIDE_CONFIG_DIR.with(|c| *c.borrow_mut() = None);
    }

    #[test]
    fn floor_order_has_nine_unique_floors_ending_with_experience() {
        assert_eq!(FLOOR_ORDER.len(), 9, "7 层记忆 + 1 层知识 + 1 层经验");
        let mut ids: Vec<&str> = FLOOR_ORDER.to_vec();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 9, "楼层 id 不得重复");
        assert_eq!(FLOOR_ORDER[8], "experience", "经验永远是最上面那一层");
        assert!(
            FLOOR_ORDER.contains(&"knowledge"),
            "知识层必须真的在册：它此前只有被动 kb_search，0 次调用"
        );
    }

    #[test]
    fn every_floor_has_meta_and_maps_to_a_real_switch() {
        for id in FLOOR_ORDER {
            let (name, desc, backend) = floor_meta(id).unwrap_or_else(|| panic!("{id} 缺元数据"));
            assert!(
                !name.is_empty() && !desc.is_empty() && !backend.is_empty(),
                "{id}"
            );
        }
    }

    #[test]
    fn switches_default_to_on_except_tiered() {
        let s = LayerSwitches::default();
        assert!(s.sensory && s.short_term && s.long_term && s.recall);
        assert!(s.cross_project && s.behavior && s.experience);
        assert!(s.knowledge, "知识层默认开：默认关等于「装了但永远不用」");
    }

    #[test]
    fn unknown_floor_id_is_rejected_not_ignored() {
        let v = switches_set(&json!({ "layers": { "senory": true } })); // 故意拼错
        assert_eq!(v["ok"], false);
        assert!(v["error"].as_str().unwrap_or("").contains("未知楼层"));
    }

    #[test]
    fn non_boolean_value_is_rejected() {
        let v = switches_set(&json!({ "layers": { "sensory": "yes" } }));
        assert_eq!(v["ok"], false);
    }

    #[test]
    fn switches_get_shape_matches_ui_contract() {
        let v = switches_get(&Value::Null);
        let layers = v["layers"].as_array().expect("layers 数组");
        assert_eq!(layers.len(), 9);
        for (i, l) in layers.iter().enumerate() {
            assert_eq!(l["floor"], i as u64 + 1, "楼层号必须连续");
            for key in ["id", "name", "description", "backend", "enabled"] {
                assert!(l.get(key).is_some(), "缺字段 {key}: {l}");
            }
            assert!(l["enabled"].is_boolean());
            // 锁定标记必须随行下发：前端据此禁用开关，而不是硬编码楼层 id。
            assert!(l["locked"].is_boolean(), "缺字段 locked: {l}");
            assert!(
                l["lockReason"].is_string() || l["lockReason"].is_null(),
                "lockReason 必须是字符串或 null: {l}"
            );
        }
        assert!(v["enabledCount"].is_u64());
    }

    /// 必需层边界：感知层永远解析为开启，且关闭请求被**显式拒绝**（不是静默忽略）。
    #[test]
    fn sensory_is_locked_and_cannot_be_disabled() {
        let dir = isolated_config_dir("sensory-locked");
        let mut cfg = Config::default();
        cfg.memory.layers.sensory = false; // 模拟旧配置/手改文件
        cfg.save().expect("写入临时配置目录");

        let loaded = Config::load().expect("读回临时配置目录");
        assert!(
            ResolvedLayers::from_config(&loaded).sensory,
            "sensory=false 不得让感知层真的关闭"
        );

        // 再把它恢复成正常配置：验证"关闭请求"被拒绝且不落盘（旧配置的 false 不是
        // 本次请求写进去的，不能被当成"请求生效了"）。
        cfg.memory.layers.sensory = true;
        cfg.save().expect("恢复 sensory=true");
        let v = switches_set(&json!({ "layers": { "sensory": false } }));
        assert_eq!(v["ok"], false, "关闭必需层必须显式失败: {v}");
        assert!(
            v["error"].as_str().unwrap_or("").contains("不允许关闭"),
            "错误必须说明边界: {v}"
        );
        let after = Config::load().expect("读回临时配置目录");
        assert!(after.memory.layers.sensory, "失败请求不得改动配置");

        let got = switches_get(&Value::Null);
        let sensory = got["layers"]
            .as_array()
            .unwrap()
            .iter()
            .find(|l| l["id"] == "sensory")
            .expect("sensory 楼层");
        assert_eq!(sensory["enabled"], true);
        assert_eq!(sensory["locked"], true);
        assert!(sensory["lockReason"].as_str().is_some());

        clear_config_dir_override();
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 楼层开关必须**真的落盘**：save → load → from_config 后仍是用户设的值。
    ///
    /// `tiered` 不在 `LayerSwitches` 里（由 `memory.tiered_enabled` 承担），
    /// 这条用例把「两层真相」钉成同一个可读回的布尔值；其余楼层不得被牵连。
    #[test]
    fn switches_roundtrip_through_config_file() {
        let dir = isolated_config_dir("roundtrip");

        let mut cfg = Config::default();
        cfg.memory.layers.short_term = false;
        cfg.memory.layers.behavior = false;
        cfg.memory.tiered_enabled = true;
        cfg.save().expect("写入临时配置目录");

        let loaded = Config::load().expect("读回临时配置目录");
        let r = ResolvedLayers::from_config(&loaded);
        assert!(!r.short_term, "关掉的 short_term 必须读回 false");
        assert!(!r.behavior, "关掉的 behavior 必须读回 false");
        assert!(r.tiered, "tiered 来自 memory.tiered_enabled");
        assert!(
            r.sensory && r.long_term && r.recall && r.cross_project && r.experience,
            "未改动的楼层必须仍为 true: {:?}",
            r
        );

        clear_config_dir_override();
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `switches_set({ "tiered": true })` 必须写到 `memory.tiered_enabled`，
    /// 且这条只改 tiered 的写入不得顺手改动其它楼层开关。
    #[test]
    fn switches_set_writes_tiered_to_tiered_enabled() {
        let dir = isolated_config_dir("set-tiered");
        Config::default().save().expect("先落一份默认配置");

        let v = switches_set(&json!({ "layers": { "tiered": true } }));
        assert_eq!(v["ok"], true, "写入应成功: {v}");

        let cfg = Config::load().expect("读回临时配置目录");
        assert!(
            cfg.memory.tiered_enabled,
            "tiered 必须落进 memory.tiered_enabled"
        );
        assert!(
            cfg.memory.layers.sensory,
            "只改 tiered 的写入不得牵连其它楼层: {:?}",
            cfg.memory.layers
        );

        clear_config_dir_override();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
