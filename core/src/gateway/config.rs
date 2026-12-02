//! Config 方法族（从 methods.rs 分治迁出）
//!
//! 覆盖 `config.*` 方法：读取配置 / 补丁更新。侧车在线时代理 Python，离线时由本模块
//! 提供最小可用实现，保证设置页「写→读」闭环一致，不出现开关保存后回弹。

use std::cell::Cell;
use std::collections::BTreeMap;
use std::sync::Mutex;

use serde_json::{json, Value};

use crate::gateway::methods::GatewayContext;
use crate::persistence::config::Config;

/// 配置写入**进程级串行锁**。
///
/// 所有写路径都是「`Config::load()` → 改内存 → `save()`」的读改写序列。并发两次写各自基于
/// 同一份快照落盘 → 后写整份覆盖先写，而两边都回 `ok: true`（真机实测：两条并行
/// `config.patch.safe` 均返回 ok，但只有一条落地 = **静默丢更新**）。加锁后写请求串行，
/// 后者能看到前者的结果，不再互相覆盖。
static CONFIG_WRITE_LOCK: Mutex<()> = Mutex::new(());

fn persist_api_key_patch(provider: &str, base_url: &str, value: &str) -> Result<(), String> {
    if !value.is_empty() {
        return Config::write_env_key_for_active(provider, base_url, value)
            .map(|_| ())
            .ok_or_else(|| "API Key 写入 .env 失败，配置未保存".to_string());
    }

    let active = Config::active_profile_identity().filter(|(_, active_provider, _, _)| {
        active_provider.eq_ignore_ascii_case(provider.trim())
    });
    let (slot, existed, removed) = if let Some((id, _, _, _)) = active {
        let slot = Config::env_slot_name(&id);
        let existed = Config::read_env_vars()
            .get(&slot)
            .is_some_and(|value| !value.is_empty());
        let removed = Config::remove_env_key_slot(&id);
        (slot, existed, removed)
    } else {
        let slot = "MARGUERITE_API_KEY".to_string();
        let existed = Config::read_env_vars()
            .get(&slot)
            .is_some_and(|value| !value.is_empty());
        let removed = Config::remove_env_key();
        (slot, existed, removed)
    };
    if existed && !removed {
        return Err(format!("API Key 从 .env 的 {slot} 槽删除失败，配置未保存"));
    }
    Ok(())
}

/// 改写**进程级全局**配置目录的用例必须串行。
///
/// `Config::set_config_dir_override` 是全局状态，而 libtest 默认多线程并行：
/// 本文件有 8 个用例都会调它，互相覆盖后 `config_get()` 读到的是**别人的**目录，
/// 于是 `api_key_configured` 在 Linux 上恒为 false（Windows 上碰巧调度顺序合适）。
/// 这类失败是测试隔离缺陷，不是产品缺陷 —— 用一把锁让它确定。
#[cfg(test)]
static CONFIG_DIR_TEST_LOCK: Mutex<()> = Mutex::new(());

#[cfg(test)]
fn lock_config_dir_for_test() -> std::sync::MutexGuard<'static, ()> {
    CONFIG_DIR_TEST_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

/// 超时值的健壮解析：前端可能发 number，也可能发表单字符串（`"120"`）。
///
/// 非正数/无法解析一律返回 `None`（不改配置），绝不用 0 表示「无超时」——
/// 执行侧 `model::llm` 里 0 表示走默认值，用户显式清空不应被误读成无限等待。
fn parse_timeout_secs(raw: &Value) -> Option<u64> {
    let secs = raw
        .as_u64()
        .or_else(|| raw.as_str().and_then(|s| s.trim().parse::<u64>().ok()))?;
    (secs > 0).then_some(secs)
}

/// 补丁叶子的期望类型（与 `RECOGNIZED_PATCHES` 表一一对应）。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum PatchKind {
    Bool,
    Str,
    StrOrNull,
    UInt,
    Int,
    Float,
    Array,
    /// 数字或数字字符串（`parse_timeout_secs` 同时接受两种）
    Duration,
}

impl PatchKind {
    fn expected_label(self) -> &'static str {
        match self {
            PatchKind::Bool => "boolean",
            PatchKind::Str => "string",
            PatchKind::StrOrNull => "string|null",
            PatchKind::UInt => "unsigned integer",
            PatchKind::Int => "integer",
            PatchKind::Float => "number",
            PatchKind::Array => "array",
            PatchKind::Duration => "number|numeric string",
        }
    }
}

fn got_label(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

fn patch_value_matches(kind: PatchKind, value: &Value) -> bool {
    match kind {
        PatchKind::Bool => value.is_boolean(),
        PatchKind::Str => value.is_string(),
        PatchKind::StrOrNull => value.is_null() || value.is_string(),
        PatchKind::UInt => value.as_u64().is_some(),
        PatchKind::Int => value.as_i64().is_some(),
        PatchKind::Float => value.as_f64().is_some(),
        PatchKind::Array => value.is_array(),
        PatchKind::Duration => parse_timeout_secs(value).is_some(),
    }
}

/// Rust 侧**真正认识**的补丁叶子键（点路径）与期望类型。
///
/// 类型表同时服务三件事：白名单判定、`ignoredKeys` 的诚实回报、以及
/// 「认识但类型不符」的显式点名。新增接收分支时必须同步这里，
/// 否则会把已生效的键误报为忽略（宁缺勿滥：只列确定没认的）。
const RECOGNIZED_PATCHES: &[(&str, PatchKind)] = &[
    ("naming.enabled", PatchKind::Bool),
    (
        "privacy.disable_network_observability",
        PatchKind::Bool,
    ),
    ("memory.auto_capture_enabled", PatchKind::Bool),
    ("memory.dream.enabled", PatchKind::Bool),
    ("memory.dream.auto_schedule", PatchKind::Bool),
    ("memory.embedding.backend", PatchKind::Str),
    ("memory.embedding.model", PatchKind::StrOrNull),
    ("context.compaction.enabled", PatchKind::Bool),
    ("context.compaction.auto", PatchKind::Bool),
    ("context.compaction.threshold_ratio", PatchKind::Float),
    ("context.compaction.headroom_tokens", PatchKind::UInt),
    ("context.compaction.retain_ratio", PatchKind::Float),
    (
        "context.compaction.output_reserve_tokens",
        PatchKind::UInt,
    ),
    ("context.handoff.enabled", PatchKind::Bool),
    ("context.handoff.new_session_inject", PatchKind::Bool),
    ("context.handoff.ratio", PatchKind::Float),
    ("squilla_router.enabled", PatchKind::Bool),
    ("squilla_router.visual_mode", PatchKind::Str),
    (
        "squilla_router.self_learning.enabled",
        PatchKind::Bool,
    ),
    ("model.provider", PatchKind::Str),
    ("model.model_name", PatchKind::Str),
    ("model.base_url", PatchKind::Str),
    ("model.api_key", PatchKind::Str),
    ("model.timeout_secs", PatchKind::Duration),
    ("guard.syntax", PatchKind::Bool),
    ("guard.semantic", PatchKind::Bool),
    ("guard.fact", PatchKind::Bool),
    ("guard.contract", PatchKind::Bool),
    ("bloom.parallel_enabled", PatchKind::Bool),
    ("plan.auto_decompose", PatchKind::Bool),
    ("plan.require_approval", PatchKind::Bool),
    ("plan.max_steps", PatchKind::UInt),
    ("plan.checkpoint_interval_steps", PatchKind::UInt),
    ("plan.heartbeat_interval_s", PatchKind::Int),
    ("plan.step_timeout_secs", PatchKind::UInt),
    ("model_routing.mode", PatchKind::Str),
    ("model_routing.fusionModel", PatchKind::Str),
    ("model_routing.fusion_model", PatchKind::Str),
    ("model_routing.crossProviderTiers", PatchKind::Bool),
    ("model_routing.cross_provider_tiers", PatchKind::Bool),
    ("model_routing.candidateModels", PatchKind::Array),
    ("model_routing.candidate_models", PatchKind::Array),
    ("log.level", PatchKind::Str),
    ("control_ui.default_locale", PatchKind::Str),
    ("permissions.default_mode", PatchKind::Str),
    ("skills.coding_mode", PatchKind::Bool),
    ("llm_request_timeout_seconds", PatchKind::Duration),
];

fn recognized_patch_kind(path: &str) -> Option<PatchKind> {
    RECOGNIZED_PATCHES
        .iter()
        .find(|(key, _)| *key == path)
        .map(|(_, kind)| *kind)
}

/// 把嵌套补丁对象摊平成点路径叶子（`{a:{b:1}}` → `[("a.b", 1)]`）。
fn collect_patch_leaves<'a>(
    patches: &'a serde_json::Map<String, Value>,
    prefix: &str,
    out: &mut Vec<(String, &'a Value)>,
) {
    for (key, value) in patches {
        let path = if prefix.is_empty() {
            key.clone()
        } else {
            format!("{prefix}.{key}")
        };
        match value {
            Value::Object(map) if !map.is_empty() => collect_patch_leaves(map, &path, out),
            _ => out.push((path, value)),
        }
    }
}

/// 对每个补丁叶子分类：不认识 / 认识但类型不符 / 正常。
///
/// 返回 `(ignored_keys, ignored_details)`：
/// - `ignored_keys` 含两类键，旧消费方（只看这个字段）也不会把「被丢弃」
///   误读成「已落地」；
/// - `ignored_details` 用 `reason` 区分 `unrecognized_key` 与 `type_mismatch`，
///   后者带 `expected`/`got`，供界面点名到具体字段。
fn classify_patch_keys(
    patches: &serde_json::Map<String, Value>,
) -> (Vec<String>, Vec<Value>) {
    let mut leaves = Vec::new();
    collect_patch_leaves(patches, "", &mut leaves);
    let mut seen = std::collections::HashSet::new();
    let mut ignored_keys = Vec::new();
    let mut details = Vec::new();
    for (path, value) in leaves {
        if !seen.insert(path.clone()) {
            continue;
        }
        match recognized_patch_kind(&path) {
            None => {
                ignored_keys.push(path.clone());
                details.push(json!({
                    "key": path,
                    "reason": "unrecognized_key",
                }));
            }
            Some(kind) if !patch_value_matches(kind, value) => {
                // 数字/数字字符串都算「类型对」；`0`、`"abc"` 这类能对上类型
                // 但解析不出正整数的，单独标 `invalid_value`，避免出现
                // 「期望 number，收到 number」这种自相矛盾的点名。
                let (reason, expected) = if kind == PatchKind::Duration
                    && (value.is_number() || value.is_string())
                {
                    ("invalid_value", "positive integer|numeric string")
                } else {
                    ("type_mismatch", kind.expected_label())
                };
                ignored_keys.push(path.clone());
                details.push(json!({
                    "key": path,
                    "reason": reason,
                    "expected": expected,
                    "got": got_label(value),
                }));
            }
            Some(_) => {}
        }
    }
    (ignored_keys, details)
}

/// `llm_profiles[provider]` 槽位的写入规则（纯函数，便于表驱动回归）。
///
/// - 生效档案永远可写（它是唯一权威）；
/// - 槽位已被生效档案占用时，非生效档案不得覆盖；
/// - 槽位为空时首次写入（`list()` 按 id 排序，结果确定）。
fn should_insert_profile_entry(
    has_entry: bool,
    slot_is_active: bool,
    incoming_is_active: bool,
) -> bool {
    if incoming_is_active {
        return true;
    }
    !has_entry && !slot_is_active
}

/// `config.get`（Rust 离线回退）：返回当前配置快照。
///
/// 每次读取都从磁盘重载，保证 `config.patch.safe` 落盘后立即可见。
pub(crate) fn config_get(ctx: &GatewayContext) -> Value {
    let cfg = Config::load().unwrap_or_else(|_| ctx.config.clone());
    let mut effective = crate::model::selector::apply_effective_model(&cfg);
    if Config::active_profile_identity().is_some() {
        if let Ok(selector) = crate::model::selector::ModelSelector::load() {
            if let Some(profile) = selector.registry().active_profile() {
                effective.model.wire_api = profile.wire_api;
            }
        }
    }
    // 生效模型以 models.json 的 active 档案为准（与 `ModelRouter` 同一口径）：
    // 否则控制台显示的是 config.yaml 里的旧模型，用户切完看到「没变化」。
    let (eff_provider, eff_model, eff_base_url) =
        crate::model::selector::effective_model_fields(&cfg);
    let llm_profile = json!({
        "model": eff_model,
        "base_url": eff_base_url,
    });
    let (llm_profiles, llm_profile_rows) = {
        // v3.1：合并 models.json 用户档案 + 当前主 provider。
        // webui 的 storedProfileIds 依赖该映射判定「已保存的服务商」；
        // 此前只有单一主 provider 条目，保存的档案在设置页不可见（空状态）。
        let mut m = serde_json::Map::new();
        let mut rows: Vec<Value> = Vec::new();
        // 同 provider 多档案时，`llm_profiles`（provider→档案）只能保留一份。
        // 旧实现无条件 insert：内置种子与用户自建的同名档案并存时，留下的是
        // id 排序靠后的那份，与 `active` 无关 —— 设置页显示 A、引擎实际跑 B，
        // 就是用户看到的「模型漂移」。规则：生效档案优先，非生效档案不得覆盖。
        let mut active_slots: std::collections::HashSet<String> = std::collections::HashSet::new();
        if let Ok(sel) = crate::model::selector::ModelSelector::load() {
            let active_id = sel.registry().active.clone();
            for p in sel.registry().list() {
                // 内置无凭据模板（且非当前激活）不视为「已保存的服务商」
                let skip = p.builtin && p.api_key.is_empty() && p.id != active_id;
                if skip {
                    continue;
                }
                let is_active = p.id == active_id;
                let entry = json!({
                    "model": p.model,
                    "base_url": p.base_url,
                    "profileId": p.id,
                    "label": p.label,
                    // 档案级协议：同一个人可能既有 chat 的本地端点，
                    // 也有 responses 的云端服务商，列表必须能分辨。
                    "wire_api": p.wire_api.as_key(),
                });
                let occupied = m.contains_key(&p.provider);
                let slot_is_active = active_slots.contains(&p.provider);
                if should_insert_profile_entry(occupied, slot_is_active, is_active) {
                    m.insert(p.provider.clone(), entry);
                }
                if is_active {
                    active_slots.insert(p.provider.clone());
                }
                // 追加「按档案 id 列的数组」——与上面的 provider→档案 映射**并存**。
                //
                // 为什么必须另开一个字段（而不是复用 `llm_profiles`）：那个映射以
                // provider 为 key，同一 provider 的多份档案会**互相覆盖**。本机实测：
                // 用户有 5 份 Ollama 档案（qwen3:4b / llama3.2:1b / omnipilot…），
                // 前端只能看到最后一份，于是聊天输入框根本无法提供「云端厂商 /
                // 自定义 / 本地模型」三档选择。`kind` 是分档的唯一依据，
                // 此前也从未回传前端（序列化为 cloud/local/custom）。
                // 有效契约：与 `ModelRouter::build_template_config` 共用同一解析口径。
                // 同一 provider+model+base_url 可能有多份档案（用户自建 + 内置种子），
                // 直接回传档案自身的 `capability` 会让前端与真实请求体看到不同契约。
                let effective_capability = crate::model::selector::resolve_declared_capability_in(
                    sel.registry(),
                    &p.provider,
                    &p.model,
                    &p.base_url,
                )
                .unwrap_or_else(|| p.capability.clone());
                rows.push(json!({
                    "id": p.id,
                    "provider": p.provider,
                    "model": p.model,
                    "base_url": p.base_url,
                    "label": p.label,
                    "kind": p.kind,
                    "wire_api": p.wire_api.as_key(),
                    "capability": effective_capability,
                    "builtin": p.builtin,
                    "active": p.id == active_id,
                    // 官方下线标注（只读）：前端据此置灰并给出原因，
                    // 不把已下线模型当作正常可选项。
                    "deprecated": p.deprecated,
                }));
            }
        }
        // 主 provider 始终可见（即使无档案行）
        m.entry(eff_provider.clone())
            .or_insert_with(|| llm_profile.clone());
        (m, rows)
    };
    json!({
        "model": {
            "provider": eff_provider,
            "model_name": eff_model,
            "base_url": eff_base_url,
            "api_key_configured": !effective.model.api_key.is_empty(),
        },
        "llm": {
            "provider": eff_provider,
            "model": eff_model,
            "base_url": eff_base_url,
            // 密钥绝不回传前端：仅暴露是否已配置（E3/K1 凭证护栏）
            "api_key": "",
            "api_key_configured": !effective.model.api_key.is_empty(),
            // 当前请求协议（`chat` / `responses`）。前端与 doctor 据此解释
            // "为什么请求打到了 /v1/responses"；不暴露它就只能靠翻配置文件。
            "wire_api": effective.model.wire_api.as_key(),
        },
        "llm_profiles": llm_profiles,
        // 附加（非破坏性）：按档案 id 列的完整清单，供聊天输入框的模型选择器分档。
        "llm_profile_rows": llm_profile_rows,
        // 实际生效的请求超时（而非写死的 60）：本地模型在 CPU 上处理 7k+ 提示词
        // 会显著超过 60s（实测 67s），前端/doctor 拿这个值才能解释"为什么等待很久"。
        "llm_request_timeout_seconds": if cfg.model.timeout_secs > 0 {
            cfg.model.timeout_secs
        } else {
            crate::model::llm::default_timeout_secs()
        },
        "mcp": {
            "servers": cfg.mcp.servers.iter().map(|s| json!({
                "name": s.name,
                "command": s.command,
                "args": s.args,
                "url": s.url,
                "enabled": s.enabled,
            })).collect::<Vec<_>>(),
        },
        "memory": {
            "sensory_path": cfg.memory.sensory_path,
            "short_term_path": cfg.memory.short_term_path,
            "auto_capture_enabled": cfg.memory.auto_capture_enabled,
            "dream": {
                "enabled": cfg.dream.enabled,
                "auto_schedule": cfg.dream.auto_schedule,
            },
            // 前端写的是 `memory.embedding.backend/model`（useSetupCapabilitiesForm），
            // 而引擎读的是 `embeddings.backend/model`（kb::gateway / memory::embedding）。
            // 这里给一个**只读镜像**，让前端读到的一定等于自己写进去的，不再两套名字永不同源。
            "embedding": {
                "backend": cfg.embeddings.backend,
                "model": cfg.embeddings.model,
            },
        },
        // 顶层 dream 与 memory.dream 并存：两处都给，避免前端读哪个键的行为分叉。
        "dream": {
            "enabled": cfg.dream.enabled,
            "auto_schedule": cfg.dream.auto_schedule,
        },
        "squilla_router": {
            "self_learning": {
                "enabled": cfg.squilla_router.self_learning.enabled,
            },
            "enabled": cfg.squilla_router.enabled,
            // preset_binding / default_tier / tiers 的所有权在侧车，Rust 没有
            // 对应字段。离线回退**不伪造**默认值（旧实现固定回
            // `preset_binding: "follow_primary"`，会把用户的自定义路由在
            // 离线时静默显示成 recommended）；缺键时前端自己的保守回退
            // （legacy / balanced / 空 tiers）生效。
            // 回读真实写入值（此前硬编码 ""，前端保存后重载永远是空串）。
            "visual_mode": cfg.squilla_router.visual_mode,
            // 离线回退必须回读自己写入的镜像值，否则设置页保存后重载会回弹为 false。
            "cross_provider_tiers": cfg.model_routing.cross_provider_tiers,
        },
        "llm_ensemble": {
            // 离线回退：Rust 没有 `llm_ensemble` 配置段，镜像值存在 `bloom.*`。
            // 在线时本段由侧车的 `config.get` 原样提供（侧车消费它），此处只服务离线。
            "enabled": cfg.bloom.parallel_enabled,
            "selection_mode": cfg.bloom.selection_mode,
            "all_failed_policy": cfg.bloom.all_failed_policy,
            "candidates": cfg.bloom.candidates,
            "model_options": Vec::<String>::new(),
        },
        "skills": {
            "skills_dir": cfg.skills.skills_dir,
            "coding_mode": cfg.skills.coding_mode,
        },
        "log": {
            "level": cfg.log.level,
            "file": cfg.log.file,
        },
        "naming": {
            "enabled": cfg.naming.enabled,
        },
        "control_ui": {
            // 首屏语言（与 pyengine `[control_ui] default_locale` 同语义）：
            // webui 设置页写入，网关托管 index.html 时据此渲染 data-locale / <html lang>
            "default_locale": cfg.control_ui.default_locale,
        },
        "privacy": {
            "disable_network_observability": cfg.privacy.disable_network_observability,
            "network_observability_disabled_effective": cfg.privacy.disable_network_observability,
        },
        "guard": {
            "syntax": cfg.guard.syntax,
            "semantic": cfg.guard.semantic,
            "fact": cfg.guard.fact,
            "contract": cfg.guard.contract,
        },
        "bloom": {
            "parallel_enabled": cfg.bloom.parallel_enabled,
        },
        // 模型路由模式（direct/router/ensemble/bloom）。侧车在线时由
        // `overlay_engine_owned_sections` 覆盖回响应；但侧车**离线**时 `config.get`
        // 走本 Rust 回退实现，旧实现漏掉本段 → 设置页「模型路由」永远空白
        // （用户口径「模型路由没有显示」）。这里补齐离线回退的同源输出，
        // 两种形态（snake/camel）都给，前端无论读哪个键都看得到。
        "model_routing": {
            "mode": cfg.model_routing.mode,
            "fusionModel": cfg.model_routing.fusion_model,
            "fusion_model": cfg.model_routing.fusion_model,
            "candidateModels": cfg.model_routing.candidate_models,
            "candidate_models": cfg.model_routing.candidate_models,
            "crossProviderTiers": cfg.model_routing.cross_provider_tiers,
            "cross_provider_tiers": cfg.model_routing.cross_provider_tiers,
        },
        "modelRouting": {
            "mode": cfg.model_routing.mode,
            "fusionModel": cfg.model_routing.fusion_model,
            "candidateModels": cfg.model_routing.candidate_models,
            "crossProviderTiers": cfg.model_routing.cross_provider_tiers,
        },
        // 权限档位（前端「完全权限」开关写 `permissions.default_mode`）。
        // 此前 config.get 完全没有这段投影 → 前端读不回、只能靠默认值假装成功。
        "permissions": {
            "default_mode": cfg.permissions.default_mode,
        },
        // 以下段此前只有写侧/patch 侧认识，config.get 的 json! 投影整段缺失，
        // 设置页读到的永远是 undefined（保存后重载回弹的根因之一）。
        // 直接复用结构体自身的 Serialize，避免手写投影再次漂移。
        "context": serde_json::to_value(&cfg.context).unwrap_or(Value::Null),
        "embeddings": serde_json::to_value(&cfg.embeddings).unwrap_or(Value::Null),
        "gateway": serde_json::to_value(&cfg.gateway).unwrap_or(Value::Null),
        "plugins": serde_json::to_value(&cfg.plugins).unwrap_or(Value::Null),
        // 计划执行配置（WebUI 设置页「计划与审批」据此渲染；`require_approval`
        // 是计划执行前的硬审批闸门开关，见 `core/src/plan/runner.rs`）
        "plan": plan_json(&cfg),
    })
}

/// 计划配置的 JSON 投影（`config.get` 与 `config.plan.get` 共用同一份形状，避免两处漂移）。
pub(crate) fn plan_json(cfg: &Config) -> Value {
    json!({
        "auto_decompose": cfg.plan.auto_decompose,
        "require_approval": cfg.plan.require_approval,
        "max_steps": cfg.plan.max_steps,
        "checkpoint_interval_steps": cfg.plan.checkpoint_interval_steps,
        "heartbeat_interval_s": cfg.plan.heartbeat_interval_s,
        "step_timeout_secs": cfg.plan.step_timeout_secs,
    })
}

/// 角色路由表视图（W3 `agent.roles.get`）：内置表 + 配置覆盖 + 当前生效值，
/// 全只读投影；前端 `RoleRouteTable.vue` 据此渲染，不需要理解归一化规则。
fn agent_roles_json(cfg: &Config) -> Value {
    let builtin: Vec<Value> = crate::agent::multi_strategy::builtin_role_route_table()
        .iter()
        .map(|(role, model)| json!({ "role": role, "model": model }))
        .collect();
    let configured: BTreeMap<String, String> = cfg
        .agent
        .roles
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    // 生效表 = 内置表 ∪ 覆盖表（覆盖优先）；再对每个角色名给出 resolve 结果样例。
    let mut effective: BTreeMap<String, String> = builtin
        .iter()
        .filter_map(|row| {
            Some((
                row["role"].as_str()?.to_string(),
                row["model"].as_str()?.to_string(),
            ))
        })
        .collect();
    for (role, model) in crate::agent::multi_strategy::role_model_overrides() {
        effective.insert(role, model);
    }
    let effective_rows: Vec<Value> = effective
        .iter()
        .map(|(role, model)| json!({ "role": role, "model": model }))
        .collect();
    json!({
        "builtin": builtin,
        "configured": configured,
        "effective": effective_rows,
        "source": "config.yaml + builtin role table",
    })
}

/// 确保进程内覆盖表与 `config.yaml` 的 `agent.roles` 同步（幂等；
/// 每次读写 RPC 前调用，进程首次用到角色路由时自动拾取已持久化的配置）。
fn ensure_agent_role_overrides_loaded() {
    static LOADED: std::sync::OnceLock<()> = std::sync::OnceLock::new();
    if LOADED.get().is_some() {
        return;
    }
    if let Ok(cfg) = Config::load() {
        crate::agent::multi_strategy::set_role_model_overrides(&cfg.agent.roles);
    }
    let _ = LOADED.set(());
}

/// `agent.roles.get`（W3，只读）：内置角色路由表 + 用户覆盖 + 生效表。
pub(crate) fn agent_roles_get(_ctx: &GatewayContext) -> Value {
    ensure_agent_role_overrides_loaded();
    match Config::load() {
        Ok(cfg) => json!({ "ok": true, "roles": agent_roles_json(&cfg) }),
        Err(error) => json!({
            "ok": false,
            "error": format!("角色路由配置读取失败: {error}"),
        }),
    }
}

/// `agent.roles.set`（W3）：整体替换 `agent.roles` 覆盖表。
///
/// 写入三同步：① 持久化到 `config.yaml`（`CONFIG_WRITE_LOCK` 下整段读改写）；
/// ② 同步进程内覆盖表（下一句 `resolve_role_model` 立即生效，无需重启）；
/// ③ 返回写入后的只读视图（与 get 同一形状，避免「改完不知道生效了没」）。
pub(crate) fn agent_roles_set(_ctx: &GatewayContext, params: &Value) -> Value {
    let Some(roles) = params.get("roles").and_then(Value::as_object) else {
        return json!({
            "ok": false,
            "error": "roles 必填且必须是对象：{ \"reviewer\": \"模型名\", … }",
        });
    };
    // 全员字符串校验：非字符串值拒绝（配置面不做静默类型转换）。
    for (role, model) in roles {
        if role.trim().is_empty() || model.as_str().map(str::trim).unwrap_or("").is_empty() {
            return json!({
                "ok": false,
                "error": format!("角色路由 `{role}` 的模型名必须是非空字符串"),
            });
        }
    }
    let parsed: BTreeMap<String, String> = roles
        .iter()
        .map(|(k, v)| (k.clone(), v.as_str().unwrap_or_default().to_string()))
        .collect();
    let _guard = CONFIG_WRITE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut cfg = match Config::load() {
        Ok(cfg) => cfg,
        Err(error) => {
            return json!({
                "ok": false,
                "error": format!("配置读取失败，未应用角色路由: {error}"),
            })
        }
    };
    cfg.agent.roles = parsed;
    if let Err(error) = cfg.save() {
        return json!({
            "ok": false,
            "error": format!("角色路由保存失败: {error}"),
        });
    }
    drop(_guard);
    // 落盘成功后再同步进程内覆盖表（下一句 resolve_role_model 立即生效）。
    crate::agent::multi_strategy::set_role_model_overrides(&cfg.agent.roles);
    json!({
        "ok": true,
        "roles": agent_roles_json(&cfg),
    })
}

/// `config.plan.get`：把计划执行配置单独暴露成 **Rust-first** 方法。
///
/// 为什么不复用 `config.get`：`config.get` 是 PY_FIRST —— 侧车在线时它返回的是
/// Python 侧 `config.toml` 的内容，而**计划执行器（`plan/runner.rs`）读的是
/// `~/.marguerite/config.yaml`**。两者不是同一个文件，于是设置页会「读到 A、改到 B」，
/// 开关看起来生效、引擎毫无变化。这里给出一对**同源**的 Rust 读写口。
pub(crate) fn config_plan_get(_ctx: &GatewayContext) -> Value {
    match Config::load() {
        Ok(cfg) => json!({ "ok": true, "plan": plan_json(&cfg), "source": "config.yaml" }),
        Err(error) => json!({
            "ok": false,
            "error": format!("计划配置读取失败: {error}"),
            "source": "config.yaml",
        }),
    }
}

/// `config.plan.set`：写计划执行配置到 `~/.marguerite/config.yaml`（Rust-first）。
///
/// 复用 `config_patch_local`（写锁 + 落盘 + `changed`/`restartRequired` 语义全在那一处），
/// 只是把载荷包装成它认识的 `{ patches: { plan: … } }` 形态 —— 避免两条写路径各自
/// 演化出不同的「改没改」判定。
pub(crate) fn config_plan_set(ctx: &GatewayContext, params: &Value) -> Value {
    let mut out = config_patch_local(ctx, &json!({ "patches": { "plan": params } }));
    match Config::load() {
        Ok(cfg) => {
            if let Some(obj) = out.as_object_mut() {
                obj.insert("plan".to_string(), plan_json(&cfg));
            }
        }
        Err(error) => {
            if let Some(obj) = out.as_object_mut() {
                obj.insert("planReadError".to_string(), json!(error.to_string()));
                if obj.get("ok").and_then(Value::as_bool) == Some(true) {
                    obj.insert("ok".to_string(), json!(false));
                    obj.insert(
                        "error".to_string(),
                        json!(format!("配置已保存，但计划配置回读失败: {error}")),
                    );
                }
            }
        }
    }
    out
}

/// `config.patch` / `config.patch.safe` 的 Rust 本地实现。
///
/// 将 dot-path 补丁落到内存 Config 并持久化到 `config.yaml`。
pub(crate) fn config_patch_local(_ctx: &GatewayContext, params: &Value) -> Value {
    // 写锁必须先于 `Config::load()`：整段读改写（load → 改 → save）串行化后，
    // 后到的写能看到前一个写的落盘结果，不再互相整份覆盖。
    let _guard = CONFIG_WRITE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut cfg = match Config::load() {
        Ok(cfg) => cfg,
        Err(error) => {
            return json!({
                "ok": false,
                "error": format!("配置读取失败，未应用补丁: {error}"),
            })
        }
    };
    let changed = Cell::new(false);
    let mut linked: Vec<String> = Vec::new();
    let mut restart_required = false;

    let apply_bool = |patches: &serde_json::Map<String, Value>, key: &str, slot: &mut bool| {
        if let Some(v) = patches.get(key).and_then(Value::as_bool) {
            if *slot != v {
                *slot = v;
                changed.set(true);
            }
        }
    };
    let apply_str = |patches: &serde_json::Map<String, Value>, key: &str, slot: &mut String| {
        if let Some(v) = patches.get(key).and_then(Value::as_str) {
            if *slot != v {
                *slot = v.to_string();
                changed.set(true);
            }
        }
    };
    // 数值型补丁（plan.* 用；布尔/字符串之外的第三个类型）
    let apply_usize = |patches: &serde_json::Map<String, Value>, key: &str, slot: &mut usize| {
        if let Some(v) = patches.get(key).and_then(Value::as_u64) {
            let v = v as usize;
            if *slot != v {
                *slot = v;
                changed.set(true);
            }
        }
    };
    let apply_u64 = |patches: &serde_json::Map<String, Value>, key: &str, slot: &mut u64| {
        if let Some(v) = patches.get(key).and_then(Value::as_u64) {
            if *slot != v {
                *slot = v;
                changed.set(true);
            }
        }
    };
    let apply_f64 = |patches: &serde_json::Map<String, Value>, key: &str, slot: &mut f64| {
        if let Some(v) = patches.get(key).and_then(Value::as_f64) {
            if *slot != v {
                *slot = v;
                changed.set(true);
            }
        }
    };
    // plan.heartbeat_interval_s 是 i64（其余数值字段是 usize/u64），单独一个闭包
    let apply_i64 = |patches: &serde_json::Map<String, Value>, key: &str, slot: &mut i64| {
        if let Some(v) = patches.get(key).and_then(Value::as_i64) {
            if *slot != v {
                *slot = v;
                changed.set(true);
            }
        }
    };

    let patches = params
        .get("patches")
        .or_else(|| params.get("patch"))
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();

    if let Some(naming) = patches.get("naming").and_then(Value::as_object) {
        apply_bool(naming, "enabled", &mut cfg.naming.enabled);
    }
    if let Some(privacy) = patches.get("privacy").and_then(Value::as_object) {
        apply_bool(
            privacy,
            "disable_network_observability",
            &mut cfg.privacy.disable_network_observability,
        );
    }
    if let Some(memory) = patches.get("memory").and_then(Value::as_object) {
        apply_bool(
            memory,
            "auto_capture_enabled",
            &mut cfg.memory.auto_capture_enabled,
        );
        if let Some(dream) = memory.get("dream").and_then(Value::as_object) {
            apply_bool(dream, "enabled", &mut cfg.dream.enabled);
            apply_bool(dream, "auto_schedule", &mut cfg.dream.auto_schedule);
        }
        // 前端契约名 `memory.embedding.*` → 引擎真源 `embeddings.*`（两套名字必须同源）。
        if let Some(embedding) = memory.get("embedding").and_then(Value::as_object) {
            apply_str(embedding, "backend", &mut cfg.embeddings.backend);
            if let Some(v) = embedding.get("model") {
                let next = match v {
                    Value::Null => Some(None),
                    Value::String(s) if s.trim().is_empty() => Some(None),
                    Value::String(s) => Some(Some(s.clone())),
                    _ => None,
                };
                if let Some(next) = next {
                    if cfg.embeddings.model != next {
                        cfg.embeddings.model = next;
                        changed.set(true);
                    }
                }
            }
        }
    }
    // 上下文压缩/交接（`context.compaction.*` / `context.handoff.*`）。
    // 阈值全部是**窗口比例**，不写固定 token 数：固定硬数会扼杀长上下文模型。
    if let Some(context) = patches.get("context").and_then(Value::as_object) {
        if let Some(compaction) = context.get("compaction").and_then(Value::as_object) {
            apply_bool(compaction, "enabled", &mut cfg.context.compaction.enabled);
            apply_bool(compaction, "auto", &mut cfg.context.compaction.auto);
            apply_f64(
                compaction,
                "threshold_ratio",
                &mut cfg.context.compaction.threshold_ratio,
            );
            apply_u64(
                compaction,
                "headroom_tokens",
                &mut cfg.context.compaction.headroom_tokens,
            );
            apply_f64(
                compaction,
                "retain_ratio",
                &mut cfg.context.compaction.retain_ratio,
            );
            apply_u64(
                compaction,
                "output_reserve_tokens",
                &mut cfg.context.compaction.output_reserve_tokens,
            );
        }
        if let Some(handoff) = context.get("handoff").and_then(Value::as_object) {
            apply_bool(handoff, "enabled", &mut cfg.context.handoff.enabled);
            apply_bool(
                handoff,
                "new_session_inject",
                &mut cfg.context.handoff.new_session_inject,
            );
            apply_f64(handoff, "ratio", &mut cfg.context.handoff.ratio);
        }
    }
    if let Some(router) = patches.get("squilla_router").and_then(Value::as_object) {
        // 顶层 `enabled` 与 `self_learning.enabled` 是两条独立轴：各自写各自的槽，
        // 老 YAML（只有 enabled）与新前端（只写 self_learning）都能读回自己那份。
        apply_bool(router, "enabled", &mut cfg.squilla_router.enabled);
        apply_str(router, "visual_mode", &mut cfg.squilla_router.visual_mode);
        if let Some(sl) = router.get("self_learning").and_then(Value::as_object) {
            let prev = cfg.squilla_router.self_learning.enabled;
            apply_bool(sl, "enabled", &mut cfg.squilla_router.self_learning.enabled);
            if !prev && cfg.squilla_router.self_learning.enabled {
                if !cfg.dream.enabled {
                    cfg.dream.enabled = true;
                    changed.set(true);
                    linked.push("memory.dream.enabled".to_string());
                }
                if !cfg.dream.auto_schedule {
                    cfg.dream.auto_schedule = true;
                    changed.set(true);
                    linked.push("memory.dream.auto_schedule".to_string());
                }
                restart_required = true;
            }
        }
    }
    if let Some(model) = patches.get("model").and_then(Value::as_object) {
        // ⚠️ 注意（2026-10-21 实测）：这里写的是 `config.yaml` 的 model 段，
        // 而请求侧 `apply_effective_model()` 会用 `models.json.active` 档案的
        // provider/model/base_url **覆盖**它。也就是说：从本入口改「服务商/模型」
        // 在 models.json 存在时**不会生效**（只改了镜像文件）。
        // 需要真正切换模型请走 `onboarding.provider.configure`（现已档案优先）
        // 或 `onboarding.llmProfile.activate`。本段仅保留给「改 timeout / copilot
        // 等非三要素字段」以及无 models.json 的极简部署使用。
        apply_str(model, "provider", &mut cfg.model.provider);
        apply_str(model, "model_name", &mut cfg.model.model_name);
        apply_str(model, "base_url", &mut cfg.model.base_url);
        // api_key 特殊处理：转写 ~/.marguerite/.env（E3/K1 护栏），YAML 不落钥。
        // 用 write_env_key_for_active：有 active 档案时写该档案**分槽**，
        // 否则写带归属标记的全局槽；单槽写入会让第二家 provider 覆盖第一家。
        if let Some(v) = model.get("api_key").and_then(Value::as_str) {
            if cfg.model.api_key != v {
                if let Err(error) =
                    persist_api_key_patch(&cfg.model.provider, &cfg.model.base_url, v)
                {
                    return json!({ "ok": false, "error": error });
                }
                cfg.model.api_key = v.to_string();
                changed.set(true);
            }
        }
        if let Some(raw) = model.get("timeout_secs") {
            if let Some(secs) = parse_timeout_secs(raw) {
                if cfg.model.timeout_secs != secs {
                    cfg.model.timeout_secs = secs;
                    changed.set(true);
                }
            }
        }
    }
    if let Some(guard) = patches.get("guard").and_then(Value::as_object) {
        apply_bool(guard, "syntax", &mut cfg.guard.syntax);
        apply_bool(guard, "semantic", &mut cfg.guard.semantic);
        apply_bool(guard, "fact", &mut cfg.guard.fact);
        apply_bool(guard, "contract", &mut cfg.guard.contract);
    }
    if let Some(bloom) = patches.get("bloom").and_then(Value::as_object) {
        apply_bool(bloom, "parallel_enabled", &mut cfg.bloom.parallel_enabled);
    }
    // 计划执行配置（`plan.*`）：其中 `require_approval` 就是 Phase 1 接上的
    // 「计划执行前硬审批闸门」开关。此前这一段**没有任何键接收**，所以计划参数
    // 只能手改 YAML / CLI，WebUI 完全不可见也不可改。
    //
    // 注意：`plan/runner.rs` 的 `cached_plan_config()` 是**进程级 OnceLock**，
    // 首步执行后即冻结 —— 运行时改这些值不会影响已缓存的执行器，因此必须
    // 标 `restart_required`，否则用户会看到「改了没生效」这种假承诺。
    if let Some(plan) = patches.get("plan").and_then(Value::as_object) {
        let before = changed.get();
        apply_bool(plan, "auto_decompose", &mut cfg.plan.auto_decompose);
        apply_bool(plan, "require_approval", &mut cfg.plan.require_approval);
        apply_usize(plan, "max_steps", &mut cfg.plan.max_steps);
        apply_usize(
            plan,
            "checkpoint_interval_steps",
            &mut cfg.plan.checkpoint_interval_steps,
        );
        apply_i64(
            plan,
            "heartbeat_interval_s",
            &mut cfg.plan.heartbeat_interval_s,
        );
        apply_u64(plan, "step_timeout_secs", &mut cfg.plan.step_timeout_secs);
        if changed.get() != before {
            restart_required = true;
        }
    }
    if let Some(routing) = patches.get("model_routing").and_then(Value::as_object) {
        apply_str(routing, "mode", &mut cfg.model_routing.mode);
        apply_str(routing, "fusionModel", &mut cfg.model_routing.fusion_model);
        apply_str(routing, "fusion_model", &mut cfg.model_routing.fusion_model);
        apply_bool(
            routing,
            "crossProviderTiers",
            &mut cfg.model_routing.cross_provider_tiers,
        );
        apply_bool(
            routing,
            "cross_provider_tiers",
            &mut cfg.model_routing.cross_provider_tiers,
        );
        for key in ["candidateModels", "candidate_models"] {
            if let Some(candidates) = routing.get(key).and_then(Value::as_array) {
                let v: Vec<String> = candidates
                    .iter()
                    .filter_map(|x| x.as_str().map(|s| s.to_string()))
                    .collect();
                if cfg.model_routing.candidate_models != v {
                    cfg.model_routing.candidate_models = v;
                    changed.set(true);
                }
            }
        }
    }
    if let Some(log) = patches.get("log").and_then(Value::as_object) {
        apply_str(log, "level", &mut cfg.log.level);
    }
    // 控制台首屏语言：webui 设置页切换语言时同步到这里（`control_ui.default_locale`）。
    // 此前该键**没有任何分支接收** → 切语言只落 localStorage、网关级设置写而不存，
    // 换浏览器/清缓存后首屏语言仍由硬编码值决定（与 pyengine 同键契约不一致）。
    if let Some(ui) = patches.get("control_ui").and_then(Value::as_object) {
        apply_str(ui, "default_locale", &mut cfg.control_ui.default_locale);
    }
    // 权限档位（前端「完全权限」开关）：此前完全没有接收分支，patch 命中
    // changed=false 早退 —— 接口回 ok，但什么也没写（2026-11-08 真机）。
    if let Some(perms) = patches.get("permissions").and_then(Value::as_object) {
        apply_str(
            perms,
            "default_mode",
            &mut cfg.permissions.default_mode,
        );
    }
    if let Some(skills) = patches.get("skills").and_then(Value::as_object) {
        apply_bool(skills, "coding_mode", &mut cfg.skills.coding_mode);
    }
    // 前端 `llm_request_timeout_seconds` → 执行侧真源 `model.timeout_secs`。
    // 前端既可能发 number 也可能发字符串（表单输入），两种都要认。
    if let Some(raw) = patches.get("llm_request_timeout_seconds") {
        if let Some(secs) = parse_timeout_secs(raw) {
            if cfg.model.timeout_secs != secs {
                cfg.model.timeout_secs = secs;
                changed.set(true);
            }
        }
    }

    // dot-path 形态
    apply_bool(&patches, "naming.enabled", &mut cfg.naming.enabled);
    apply_bool(
        &patches,
        "context.compaction.enabled",
        &mut cfg.context.compaction.enabled,
    );
    apply_bool(
        &patches,
        "context.handoff.enabled",
        &mut cfg.context.handoff.enabled,
    );
    apply_bool(
        &patches,
        "context.handoff.new_session_inject",
        &mut cfg.context.handoff.new_session_inject,
    );
    apply_bool(
        &patches,
        "privacy.disable_network_observability",
        &mut cfg.privacy.disable_network_observability,
    );
    apply_bool(
        &patches,
        "memory.auto_capture_enabled",
        &mut cfg.memory.auto_capture_enabled,
    );
    apply_bool(&patches, "memory.dream.enabled", &mut cfg.dream.enabled);
    apply_bool(
        &patches,
        "memory.dream.auto_schedule",
        &mut cfg.dream.auto_schedule,
    );
    apply_str(&patches, "model.provider", &mut cfg.model.provider);
    apply_str(&patches, "model.model_name", &mut cfg.model.model_name);
    apply_str(&patches, "model.base_url", &mut cfg.model.base_url);
    // dot-path 形态的 api_key 同样转写 .env（E3/K1 护栏），YAML 不落钥。
    // provider 已在上面先行应用，这里能正确判定 active 档案归属并写分槽。
    if let Some(v) = patches.get("model.api_key").and_then(Value::as_str) {
        if cfg.model.api_key != v {
            cfg.model.api_key = v.to_string();
            changed.set(true);
            Config::write_env_key_for_active(&cfg.model.provider, &cfg.model.base_url, v);
        }
    }
    apply_bool(&patches, "guard.syntax", &mut cfg.guard.syntax);
    apply_bool(&patches, "guard.semantic", &mut cfg.guard.semantic);
    apply_bool(&patches, "guard.fact", &mut cfg.guard.fact);
    apply_bool(&patches, "guard.contract", &mut cfg.guard.contract);
    apply_bool(
        &patches,
        "bloom.parallel_enabled",
        &mut cfg.bloom.parallel_enabled,
    );
    apply_str(&patches, "model_routing.mode", &mut cfg.model_routing.mode);
    apply_str(
        &patches,
        "model_routing.fusionModel",
        &mut cfg.model_routing.fusion_model,
    );
    apply_bool(
        &patches,
        "model_routing.crossProviderTiers",
        &mut cfg.model_routing.cross_provider_tiers,
    );
    apply_str(&patches, "log.level", &mut cfg.log.level);
    apply_str(
        &patches,
        "control_ui.default_locale",
        &mut cfg.control_ui.default_locale,
    );
    apply_str(
        &patches,
        "permissions.default_mode",
        &mut cfg.permissions.default_mode,
    );
    apply_bool(&patches, "skills.coding_mode", &mut cfg.skills.coding_mode);
    apply_str(
        &patches,
        "squilla_router.visual_mode",
        &mut cfg.squilla_router.visual_mode,
    );
    apply_bool(
        &patches,
        "squilla_router.enabled",
        &mut cfg.squilla_router.enabled,
    );
    apply_str(
        &patches,
        "memory.embedding.backend",
        &mut cfg.embeddings.backend,
    );
    if let Some(v) = patches.get("memory.embedding.model") {
        let next = match v {
            Value::Null => Some(None),
            Value::String(s) if s.trim().is_empty() => Some(None),
            Value::String(s) => Some(Some(s.clone())),
            _ => None,
        };
        if let Some(next) = next {
            if cfg.embeddings.model != next {
                cfg.embeddings.model = next;
                changed.set(true);
            }
        }
    }
    // 执行侧也接受 `model.timeout_secs`（含字符串形态），与前端别名同源。
    if let Some(raw) = patches.get("model.timeout_secs") {
        if let Some(secs) = parse_timeout_secs(raw) {
            if cfg.model.timeout_secs != secs {
                cfg.model.timeout_secs = secs;
                changed.set(true);
            }
        }
    }

    // plan.* 的 dot-path 形态（前端既可能发嵌套对象，也可能发扁平点路径）
    {
        let before = changed.get();
        apply_bool(
            &patches,
            "plan.auto_decompose",
            &mut cfg.plan.auto_decompose,
        );
        apply_bool(
            &patches,
            "plan.require_approval",
            &mut cfg.plan.require_approval,
        );
        apply_usize(&patches, "plan.max_steps", &mut cfg.plan.max_steps);
        apply_usize(
            &patches,
            "plan.checkpoint_interval_steps",
            &mut cfg.plan.checkpoint_interval_steps,
        );
        apply_i64(
            &patches,
            "plan.heartbeat_interval_s",
            &mut cfg.plan.heartbeat_interval_s,
        );
        apply_u64(
            &patches,
            "plan.step_timeout_secs",
            &mut cfg.plan.step_timeout_secs,
        );
        if changed.get() != before {
            restart_required = true;
        }
    }

    {
        let prev = cfg.squilla_router.self_learning.enabled;
        apply_bool(
            &patches,
            "squilla_router.self_learning.enabled",
            &mut cfg.squilla_router.self_learning.enabled,
        );
        if !prev && cfg.squilla_router.self_learning.enabled {
            if !cfg.dream.enabled {
                cfg.dream.enabled = true;
                changed.set(true);
                linked.push("memory.dream.enabled".to_string());
            }
            if !cfg.dream.auto_schedule {
                cfg.dream.auto_schedule = true;
                changed.set(true);
                linked.push("memory.dream.auto_schedule".to_string());
            }
            restart_required = true;
        }
    }

    let (ignored_keys, ignored_details) = classify_patch_keys(&patches);

    if !changed.get() {
        // `changed=false` 不等于「全部落地」：前端可能发来 Rust 根本没认的键，
        // 或认识但类型不对（如布尔位传了字符串）。两类都必须点名，
        // 否则界面会把「被丢弃」渲染成保存成功。
        return json!({
            "ok": true,
            "restartRequired": false,
            "changed": false,
            "linked": [],
            "ignoredKeys": ignored_keys,
            "ignoredDetails": ignored_details,
        });
    }

    match cfg.save() {
        Ok(()) => {
            // 保存即生效（2026-10-21 修）：此前这里只 `cfg.save()` 落盘，**从不发布**
            // 进程级生效快照 —— 而 `chat.send` 读的是 `effective_config()`（未播种时
            // 回退启动快照 `ctx.config`），于是「行为 / 隐私 / 计划 / 命名 / 记忆学习」
            // 这些走 `config.patch.safe` 的设置全部表现为「保存成功、重启才生效」。
            // 与 `onboarding.*` / `models.routing.set` 保持同一纪律：写盘 + 发布。
            crate::gateway::chat::publish_effective_config(cfg.clone());
            // 权限档位不能等「下一轮 chat.send」：提权台账是按需读取的，这里同步
            // 刷新全局默认档位，否则改完权限仍需重启网关才生效。仅当本次补丁确实
            // 涉及 permissions 时刷新，避免无关写入清掉已有档位。
            if patches.contains_key("permissions")
                || patches.contains_key("permissions.default_mode")
            {
                let raw = cfg.permissions.default_mode.trim().to_string();
                crate::guard::elevated::global()
                    .set_default_mode(if raw.is_empty() { None } else { Some(raw) });
            }
            let mut res = json!({
                "ok": true,
                "restartRequired": restart_required,
                "changed": true,
                // 关键：同批有合法键成功也**不能**省掉被丢弃的键。
                // 否则「一个键成功」会掩盖另一个键的类型错误。
                "ignoredKeys": ignored_keys,
                "ignoredDetails": ignored_details,
            });
            if !linked.is_empty() {
                res["linked"] = json!(linked);
                res["linkedLive"] = json!(!restart_required);
            }
            res
        }
        Err(e) => json!({ "ok": false, "error": format!("配置保存失败: {e}") }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::EventBus;
    use crate::gateway::methods::GatewayContext;
    use std::sync::Arc;
    use std::time::Instant;

    fn test_ctx() -> GatewayContext {
        GatewayContext {
            config: Config::default(),
            token: "test-token".to_string(),
            started_at: Instant::now(),
            bus: Arc::new(EventBus::default()),
        }
    }

    /// 同一 provider 下多份档案时，`llm_profiles` 槽位必须让生效档案胜出。
    ///
    /// 真机缺陷：内置种子与用户自建的同名档案并存，旧实现无条件 insert，
    /// 留下的是 id 排序靠后的那份 → 设置页显示的不是引擎实际在跑的那份。
    #[test]
    fn profile_map_keeps_the_active_entry_for_duplicate_providers() {
        // 空槽位：非生效可先写入（确定性首次写入）。
        assert!(should_insert_profile_entry(false, false, false));
        // 槽位已被生效档案占用：任何非生效档案都不得覆盖。
        assert!(!should_insert_profile_entry(true, true, false));
        // 槽位已有非生效条目：保持首次写入（list 按 id 排序，结果稳定），
        // 不允许后来的同 provider 档案把它换掉 —— 否则设置页的展示会随
        // 档案新增而跳变，用户同样会感知为「漂移」。
        assert!(!should_insert_profile_entry(true, false, false));
        // 生效档案永远可写（含覆盖先写入的非生效条目）。
        assert!(should_insert_profile_entry(true, false, true));
        // 极端顺序：生效先到、槽位标记已生效，后到的非生效必须被挡住。
        assert!(!should_insert_profile_entry(true, true, false));
    }

    /// E3/K1 凭证护栏回归（P0-2）：config.get 响应**任何位置**都不得出现
    /// 明文 API Key；只能暴露 `api_key_configured` 布尔。
    #[test]
    fn test_config_get_never_returns_api_key() {
        // 配置目录隔离：config_get 先 `Config::load()` 读盘，本机已有真实
        // ~/.marguerite/config.yaml（Ollama 无 key）时会盖掉 ctx.config，
        // 使 api_key_configured 恒 false。同文件其它用例统一用 set_config_dir_override。
        let tmp_dir = std::env::temp_dir().join(format!("mgt_get_sec_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&tmp_dir).unwrap();
        let _cfg_dir_guard = lock_config_dir_for_test();
        Config::set_config_dir_override(tmp_dir.clone());

        // 必须在**磁盘上**放一份带 key 的 config.yaml：`config_get` 的口径是
        // `Config::load().unwrap_or_else(|_| ctx.config.clone())`，而 `Config::load()`
        // 在「目录存在但无 config.yaml」时返回 `Ok(default)`（不是 Err）—— 那样它根本
        // 不会回退到 `ctx.config`，`api_key_configured` 恒 false。
        // 旧写法只设 `ctx.config.model.api_key`，在 Windows 上碰巧过、Linux 上红：
        // 根因是它依赖了 load() 的错误分支，与平台无关。
        std::fs::write(
            tmp_dir.join("config.yaml"),
            "model:\n  api_key: sk-secret-p0test-abcdef123456\n",
        )
        .expect("写测试用 config.yaml");

        let mut ctx = test_ctx();
        ctx.config.model.api_key = "sk-secret-p0test-abcdef123456".to_string();

        let v = config_get(&ctx);
        let s = serde_json::to_string(&v).unwrap();
        assert!(
            !s.contains("sk-secret-p0test"),
            "config.get 响应泄露明文密钥: {s}"
        );
        // llm 对象必须保留「是否已配置」布尔（前端设置页依赖）
        assert_eq!(v["llm"]["api_key"], "");
        assert_eq!(v["llm"]["api_key_configured"], true);
        assert_eq!(v["model"]["api_key_configured"], true);

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    /// P0-1 配套回归：config.patch.safe 收到 model.api_key 时，
    /// ①内存生效（api_key_configured=true）②响应不含明文 ③YAML 不落钥。
    #[test]
    fn test_config_patch_api_key_goes_to_env_not_yaml() {
        let tmp_dir = std::env::temp_dir().join(format!("mgt_patch_sec_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&tmp_dir).unwrap();
        let _cfg_dir_guard = lock_config_dir_for_test();
        Config::set_config_dir_override(tmp_dir.clone());

        let ctx = test_ctx();
        let params = json!({
            "patches": { "model": { "api_key": "sk-patch-test-key-9876" } }
        });
        let res = config_patch_local(&ctx, &params);
        assert_eq!(res["ok"], true, "{res}");

        // YAML 落盘后不含密钥
        let yaml_path = tmp_dir.join("config.yaml");
        if yaml_path.exists() {
            let content = std::fs::read_to_string(&yaml_path).unwrap();
            assert!(
                !content.contains("sk-patch-test-key"),
                "patch 后 config.yaml 不得含明文密钥"
            );
        }

        // config.get 回读：配置生效但密钥不回传
        let v = config_get(&ctx);
        let s = serde_json::to_string(&v).unwrap();
        assert!(!s.contains("sk-patch-test-key"), "回读泄露: {s}");
        assert_eq!(v["model"]["api_key_configured"], true);

        let cleared = config_patch_local(
            &ctx,
            &json!({ "patches": { "model": { "api_key": "" } } }),
        );
        assert_eq!(cleared["ok"], true, "{cleared}");
        let env = std::fs::read_to_string(tmp_dir.join(".env")).unwrap_or_default();
        assert!(!env.contains("sk-patch-test-key"), "清空后 .env 仍保留旧密钥");
        assert_eq!(config_get(&ctx)["model"]["api_key_configured"], false);

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    /// `control_ui.default_locale` 必须**真落盘并被读回**。
    ///
    /// 此前该键没有任何接收分支：webui 切语言只写 localStorage，网关级设置写而不存
    /// （换浏览器/清缓存后首屏语言与用户所选不一致），与 pyengine 同键契约断裂。
    #[test]
    fn test_config_patch_persists_control_ui_default_locale() {
        let tmp_dir = std::env::temp_dir().join(format!("mgt_patch_loc_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&tmp_dir).unwrap();
        let _cfg_dir_guard = lock_config_dir_for_test();
        Config::set_config_dir_override(tmp_dir.clone());

        let ctx = test_ctx();
        // webui 的写法：dot-path
        let res = config_patch_local(
            &ctx,
            &json!({ "patches": { "control_ui.default_locale": "zh-Hans" } }),
        );
        assert_eq!(res["ok"], true, "{res}");
        assert_eq!(res["changed"], true, "首写应视为变更: {res}");

        // 落盘 + 回读（config_get 每次从磁盘重载）
        let yaml = std::fs::read_to_string(tmp_dir.join("config.yaml")).unwrap();
        assert!(
            yaml.contains("default_locale: zh-Hans"),
            "YAML 未落盘: {yaml}"
        );
        let v = config_get(&ctx);
        assert_eq!(v["control_ui"]["default_locale"], "zh-Hans", "{v}");

        // 嵌套写法同样接受（设置页两种载荷形态都可能出现）
        let res = config_patch_local(
            &ctx,
            &json!({ "patches": { "control_ui": { "default_locale": "ja" } } }),
        );
        assert_eq!(res["changed"], true, "{res}");
        assert_eq!(config_get(&ctx)["control_ui"]["default_locale"], "ja");

        // 同值重复写 → 无变更（不产生无意义的落盘）
        let res = config_patch_local(
            &ctx,
            &json!({ "patches": { "control_ui.default_locale": "ja" } }),
        );
        assert_eq!(res["changed"], false, "同值不应报变更: {res}");

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    /// `plan.*` 补丁必须能落盘、能回读，并且**如实标记 restartRequired**。
    ///
    /// 为什么必须标 restart：`plan/runner.rs` 的 `cached_plan_config()` 是进程级
    /// OnceLock（首步执行后即冻结），运行时改这些值不会影响已缓存的执行器 ——
    /// 不标 restart 就是「改了没生效」的假承诺。此前 `plan.*` 段**没有任何接收分支**，
    /// 计划参数（含 Phase 1 新增的 `require_approval` 审批闸门）只能手改 YAML/CLI。
    #[test]
    fn test_config_patch_persists_plan_section() {
        let tmp_dir = std::env::temp_dir().join(format!("mgt_patch_plan_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&tmp_dir).unwrap();
        let _cfg_dir_guard = lock_config_dir_for_test();
        Config::set_config_dir_override(tmp_dir.clone());

        let ctx = test_ctx();
        // 计划审批闸门开关（嵌套对象形态）
        let res = config_patch_local(
            &ctx,
            &json!({ "patches": { "plan": { "require_approval": true } } }),
        );
        assert_eq!(res["ok"], true, "{res}");
        assert_eq!(res["changed"], true, "首写应视为变更: {res}");
        assert_eq!(
            res["restartRequired"], true,
            "执行器配置是进程级缓存，必须要求重启: {res}"
        );
        assert_eq!(
            config_get(&ctx)["plan"]["require_approval"],
            true,
            "config_get 必须暴露 plan 段，否则设置页读不到"
        );
        let yaml = std::fs::read_to_string(tmp_dir.join("config.yaml")).unwrap();
        assert!(
            yaml.contains("require_approval: true"),
            "YAML 未落盘: {yaml}"
        );

        // dot-path 形态同样接受 + 数值字段
        let res = config_patch_local(
            &ctx,
            &json!({ "patches": { "plan.max_steps": 24, "plan.step_timeout_secs": 180 } }),
        );
        assert_eq!(res["changed"], true, "{res}");
        assert_eq!(config_get(&ctx)["plan"]["max_steps"], 24);
        assert_eq!(config_get(&ctx)["plan"]["step_timeout_secs"], 180);

        // 同值重复写 → 无变更（不得因「部分字段没变」而误报变更）
        let res = config_patch_local(
            &ctx,
            &json!({ "patches": { "plan": { "require_approval": true } } }),
        );
        assert_eq!(res["changed"], false, "同值不应报变更: {res}");

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    /// Rust-first 的 `config.plan.get` / `config.plan.set` 必须**与 config.yaml 同源**。
    ///
    /// 存在理由：`config.get / config.patch` 是 PY_FIRST —— 侧车在线时它们读写 Python 的
    /// `config.toml`，而**计划执行器（`plan/runner.rs`）读的是 `~/.marguerite/config.yaml`**。
    /// 若设置页用 `config.patch` 写 plan，就会出现「开关已开启、执行时没有闸门」的静默失效
    /// （正是本次 Phase 1 要根除的那类缺陷）。这一对方法必须自证只碰 config.yaml。
    #[test]
    fn test_config_plan_get_set_roundtrip_is_rust_first() {
        let tmp_dir = std::env::temp_dir().join(format!("mgt_plan_rpc_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&tmp_dir).unwrap();
        let _cfg_dir_guard = lock_config_dir_for_test();
        Config::set_config_dir_override(tmp_dir.clone());

        let ctx = test_ctx();
        // 初始读取：默认不开审批闸门（与 PlanConfig::default 一致）
        let v = config_plan_get(&ctx);
        assert_eq!(v["ok"], true, "{v}");
        assert_eq!(v["source"], "config.yaml", "{v}");
        assert_eq!(v["plan"]["require_approval"], false, "{v}");

        // 打开审批闸门 → 落盘 + 回读 true + 如实标 restartRequired
        let res = config_plan_set(&ctx, &json!({ "require_approval": true }));
        assert_eq!(res["ok"], true, "{res}");
        assert_eq!(res["changed"], true, "{res}");
        assert_eq!(
            res["restartRequired"], true,
            "执行器配置是进程级缓存，必须要求重启: {res}"
        );
        assert_eq!(res["plan"]["require_approval"], true, "{res}");
        assert_eq!(
            config_plan_get(&ctx)["plan"]["require_approval"],
            true,
            "回读必须反映刚落盘的值"
        );
        let yaml = std::fs::read_to_string(tmp_dir.join("config.yaml")).unwrap();
        assert!(
            yaml.contains("require_approval: true"),
            "YAML 未落盘: {yaml}"
        );
        // 同一份投影也出现在 config.get 的 plan 段（形状不允许两处漂移）
        assert_eq!(config_get(&ctx)["plan"]["require_approval"], true);

        // 非法载荷（非对象）不得改坏配置
        let res = config_plan_set(&ctx, &json!("not-an-object"));
        assert_eq!(res["changed"], false, "非法载荷应视为无变更: {res}");
        assert_eq!(config_plan_get(&ctx)["plan"]["require_approval"], true);

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    /// 并发写配置**不得静默丢更新**（R52 回归）。
    ///
    /// 每个写路径都是「`Config::load()` → 改内存 → `save()`」的读改写序列：无写锁时两条
    /// 并行写各自基于同一份快照落盘，后者整份覆盖前者，而两边都回 `ok: true`（真机实测
    /// 两条并行 `config.patch.safe` 只有一条落地）。此测试用栅栏把两线程同时推入读改写
    /// 窗口，重复多轮并断言**两边的键都落盘**。
    #[test]
    fn test_concurrent_config_patch_keeps_both_writes() {
        use std::sync::{Arc, Barrier};

        // 线程内的配置目录覆盖是 thread-local，故每个线程各自注入同一临时目录。
        fn in_dir<T>(dir: &std::path::Path, f: impl FnOnce() -> T) -> T {
            Config::set_config_dir_override(dir.to_path_buf());
            f()
        }

        let tmp_dir = std::env::temp_dir().join(format!("mgt_patch_race_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&tmp_dir).unwrap();
        let dir = tmp_dir.clone();

        let ctx = Arc::new(test_ctx());
        let rounds = 20usize;

        for round in 0..rounds {
            // 每轮回到「两键皆 false」的已知初态（顺序写，无竞争）
            in_dir(&dir, || {
                let reset = json!({
                    "patches": {
                        "naming.enabled": false,
                        "privacy.disable_network_observability": false,
                    }
                });
                assert_eq!(config_patch_local(&ctx, &reset)["ok"], true, "初态复位失败");
            });

            let barrier = Arc::new(Barrier::new(2));
            let (d1, d2) = (dir.clone(), dir.clone());
            let (c1, c2) = (ctx.clone(), ctx.clone());
            let (b1, b2) = (barrier.clone(), barrier.clone());

            let h1 = std::thread::spawn(move || {
                b1.wait();
                in_dir(&d1, || {
                    config_patch_local(&c1, &json!({ "patches": { "naming.enabled": true } }))
                })
            });
            let h2 = std::thread::spawn(move || {
                b2.wait();
                in_dir(&d2, || {
                    config_patch_local(
                        &c2,
                        &json!({ "patches": { "privacy.disable_network_observability": true } }),
                    )
                })
            });
            let r1 = h1.join().expect("线程 1 panic");
            let r2 = h2.join().expect("线程 2 panic");
            assert_eq!(r1["ok"], true, "第 {round} 轮写 1 未成功: {r1}");
            assert_eq!(r2["ok"], true, "第 {round} 轮写 2 未成功: {r2}");

            let snapshot = in_dir(&dir, || config_get(&ctx));
            assert_eq!(
                snapshot["naming"]["enabled"], true,
                "第 {round} 轮：写 1（naming.enabled）被并行写覆盖（静默丢更新）: {r1} / {r2}"
            );
            assert_eq!(
                snapshot["privacy"]["disable_network_observability"], true,
                "第 {round} 轮：写 2（privacy.disable_network_observability）被并行写覆盖（静默丢更新）: {r1} / {r2}"
            );
        }

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }
    /// 「保存即生效」契约：`config.patch.safe`（行为 / 隐私 / 计划 / 命名 / 记忆学习
    /// 等所有设置页）写盘后**必须**发布进程级生效快照。
    ///
    /// 缺陷背景：此前该函数只 `cfg.save()`，而 `chat.send` 读的是
    /// `effective_config()`（未播种时回退启动快照 `ctx.config`）—— 于是这些设置
    /// 全部表现为「保存成功、重启才生效」，与用户口径「配置了但没变」完全一致。
    #[test]
    fn config_patch_publishes_effective_snapshot_so_settings_apply_without_restart() {
        let _g = crate::gateway::chat::effective_config_test_lock();
        crate::gateway::chat::clear_effective_config();
        let dir = std::env::temp_dir().join(format!(
            "mgt-config-publish-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        let _ = std::fs::create_dir_all(&dir);
        let _cfg_dir_guard = lock_config_dir_for_test();
        crate::persistence::config::Config::set_config_dir_override(dir.clone());
        let ctx = GatewayContext {
            config: crate::persistence::config::Config::default(),
            token: "t".into(),
            started_at: std::time::Instant::now(),
            bus: std::sync::Arc::new(crate::events::EventBus::default()),
        };

        assert!(
            crate::gateway::chat::effective_config().is_none(),
            "前置：快照应为空（否则本用例证明不了「发布」这一步）"
        );

        let res = config_patch_local(
            &ctx,
            &json!({ "patches": { "naming": { "enabled": false } } }),
        );
        assert_eq!(res["ok"], true, "{res}");
        assert_eq!(res["changed"], true, "{res}");

        // ① 落盘
        let saved = crate::persistence::config::Config::load().expect("config");
        assert!(!saved.naming.enabled, "naming.enabled 应已写盘");
        // ② 发布（关键）：引擎下一轮就能看到，无需重启。
        //
        // 快照已按配置目录分键（`chat::effective_config_key`），本用例用的是自己
        // 的临时目录，因此可以安全断言**值**——这才真正证明「发布的是刚保存的那份」。
        let published = crate::gateway::chat::effective_config()
            .expect("config.patch.safe 必须发布生效快照，否则设置要重启才生效");
        assert!(!published.naming.enabled, "生效快照未反映本次修改");

        crate::gateway::chat::clear_effective_config();
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 每个用例独立的配置目录（避免读写真实 `~/.marguerite`）。
    fn isolated_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "mgt-{tag}-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// `permissions.default_mode`：patch 必须真落盘、config_get 必须读回。
    ///
    /// 缺陷背景：`PermissionsConfig` 已存在，但 `config_patch_local` 没有 permissions
    /// 分支 → patch 命中 `changed=false` 早退，返回 ok 却什么都没写。
    #[test]
    fn permissions_default_mode_patch_then_get() {
        // 本用例会经 config_patch_local 改**进程级**提权全局默认档位（bypass/full）。
        // 只持 CONFIG_DIR_TEST_LOCK 时，team_kernel_e2e 与提权端点用例读到的
        // skips_approval_for(...) 会临时变 true（2026-11-09 快闸实测 3 个失败）。
        let _serial = crate::tests::test_serialization::lock_blocking();
        let dir = isolated_dir("perm");
        let _g = lock_config_dir_for_test();
        Config::set_config_dir_override(dir.clone());
        let ctx = test_ctx();

        // dot-path 形态（前端实际写法）
        let res = config_patch_local(
            &ctx,
            &json!({ "patches": { "permissions.default_mode": "bypass" } }),
        );
        assert_eq!(res["ok"], true, "{res}");
        assert_eq!(res["changed"], true, "之前这里永远是 false（无接收分支）: {res}");
        assert_eq!(
            config_get(&ctx)["permissions"]["default_mode"],
            "bypass",
            "config_get 必须投影 permissions 段"
        );
        let yaml = std::fs::read_to_string(dir.join("config.yaml")).unwrap();
        assert!(yaml.contains("default_mode: bypass"), "未落盘: {yaml}");

        // 嵌套对象形态
        let res = config_patch_local(
            &ctx,
            &json!({ "patches": { "permissions": { "default_mode": "full" } } }),
        );
        assert_eq!(res["changed"], true, "{res}");
        assert_eq!(config_get(&ctx)["permissions"]["default_mode"], "full");

        // 同值重复写 → 无变更
        let res = config_patch_local(
            &ctx,
            &json!({ "patches": { "permissions.default_mode": "full" } }),
        );
        assert_eq!(res["changed"], false, "{res}");

        // 复位全局单例：不清掉 full，后续持闸用例会读到「默认放行」。
        crate::guard::elevated::global().set_default_mode(None);
        assert_eq!(crate::guard::elevated::global().default_mode(), None);

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 权限档位必须**保存即生效**：patch 后提权台账的全局默认档位同步刷新，
    /// 而不是等网关重启（旧实现只在进程启动时读一次 Config）。
    #[test]
    fn elevated_default_mode_applies_after_patch() {
        // 与 permissions_default_mode_patch_then_get 一样写进程级提权默认档位：
        // 不持串行闸时，「置 full → 断言 → 复位」这段窗口会泄漏给并发用例。
        let _serial = crate::tests::test_serialization::lock_blocking();
        let dir = isolated_dir("perm-live");
        let _g = lock_config_dir_for_test();
        Config::set_config_dir_override(dir.clone());
        let ctx = test_ctx();

        let res = config_patch_local(
            &ctx,
            &json!({ "patches": { "permissions.default_mode": "full" } }),
        );
        assert_eq!(res["ok"], true, "{res}");
        assert_eq!(
            crate::guard::elevated::global().default_mode().as_deref(),
            Some("full"),
            "patch 后提权默认档位必须立即生效"
        );
        assert!(
            crate::guard::elevated::global().skips_approval_for(Some("no-explicit-mode")),
            "全局默认 full 应让无显式档位的会话跳过审批"
        );

        // 复位全局单例（进程级，避免污染其它用例）
        let _ = config_patch_local(
            &ctx,
            &json!({ "patches": { "permissions.default_mode": "" } }),
        );
        assert_eq!(crate::guard::elevated::global().default_mode(), None);

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `skills.coding_mode`：前端写入必须能存能读。
    #[test]
    fn skills_coding_mode_patch_then_get() {
        let dir = isolated_dir("skills");
        let _g = lock_config_dir_for_test();
        Config::set_config_dir_override(dir.clone());
        let ctx = test_ctx();

        let res = config_patch_local(
            &ctx,
            &json!({ "patches": { "skills.coding_mode": true } }),
        );
        assert_eq!(res["ok"], true, "{res}");
        assert_eq!(res["changed"], true, "{res}");
        assert_eq!(config_get(&ctx)["skills"]["coding_mode"], true);
        assert_eq!(
            config_get(&ctx)["skills"]["skills_dir"],
            "skills",
            "既有字段不得被新增字段挤掉"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `squilla_router.visual_mode` 不得再硬编码成 ""；self_learning 与顶层
    /// `enabled` 是两条独立轴，patch 一条不得改写另一条。
    #[test]
    fn squilla_router_visual_mode_and_self_learning_are_independent() {
        let dir = isolated_dir("router");
        let _g = lock_config_dir_for_test();
        Config::set_config_dir_override(dir.clone());
        let ctx = test_ctx();

        let res = config_patch_local(
            &ctx,
            &json!({ "patches": { "squilla_router": { "visual_mode": "graph" } } }),
        );
        assert_eq!(res["changed"], true, "{res}");
        assert_eq!(
            config_get(&ctx)["squilla_router"]["visual_mode"],
            "graph",
            "visual_mode 必须回读真实值（此前恒为空串）"
        );

        // 打开 self_learning，顶层 enabled 不得被连带改写
        let res = config_patch_local(
            &ctx,
            &json!({ "patches": { "squilla_router.self_learning.enabled": true } }),
        );
        assert_eq!(res["changed"], true, "{res}");
        let snapshot = config_get(&ctx);
        assert_eq!(
            snapshot["squilla_router"]["self_learning"]["enabled"], true,
            "{snapshot}"
        );
        assert_eq!(
            snapshot["squilla_router"]["enabled"], false,
            "self_learning 不得覆盖顶层 enabled（不同轴）: {snapshot}"
        );

        // 老键单独写，不得连带改写 self_learning
        let res = config_patch_local(
            &ctx,
            &json!({ "patches": { "squilla_router.enabled": true } }),
        );
        assert_eq!(res["changed"], true, "{res}");
        let snapshot = config_get(&ctx);
        assert_eq!(snapshot["squilla_router"]["enabled"], true, "{snapshot}");
        assert_eq!(
            snapshot["squilla_router"]["self_learning"]["enabled"], true,
            "{snapshot}"
        );
        assert_eq!(snapshot["squilla_router"]["visual_mode"], "graph");

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `llm_request_timeout_seconds` 必须写进执行侧真源 `model.timeout_secs`，
    /// 且 number / string 两种载荷都认。
    #[test]
    fn llm_request_timeout_alias_patches_model_timeout() {
        let dir = isolated_dir("timeout");
        let _g = lock_config_dir_for_test();
        Config::set_config_dir_override(dir.clone());
        let ctx = test_ctx();

        let res = config_patch_local(
            &ctx,
            &json!({ "patches": { "llm_request_timeout_seconds": 150 } }),
        );
        assert_eq!(res["changed"], true, "{res}");
        assert_eq!(config_get(&ctx)["llm_request_timeout_seconds"], 150);

        // 字符串形态（表单输入）
        let res = config_patch_local(
            &ctx,
            &json!({ "patches": { "llm_request_timeout_seconds": "240" } }),
        );
        assert_eq!(res["changed"], true, "{res}");
        assert_eq!(config_get(&ctx)["llm_request_timeout_seconds"], 240);
        assert_eq!(
            Config::load().unwrap().model.timeout_secs,
            240,
            "必须写到 model.timeout_secs（执行侧唯一真源）"
        );

        // 非法值（0 / 非数字）不得改配置
        let res = config_patch_local(
            &ctx,
            &json!({ "patches": { "llm_request_timeout_seconds": "abc" } }),
        );
        assert_eq!(res["changed"], false, "{res}");
        assert_eq!(config_get(&ctx)["llm_request_timeout_seconds"], 240);

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 前端 `memory.embedding.*` 必须与引擎真源 `embeddings.*` 同源。
    #[test]
    fn memory_embedding_alias_patches_embeddings_section() {
        let dir = isolated_dir("embed");
        let _g = lock_config_dir_for_test();
        Config::set_config_dir_override(dir.clone());
        let ctx = test_ctx();

        let res = config_patch_local(
            &ctx,
            &json!({ "patches": {
                "memory.embedding.backend": "model",
                "memory.embedding.model": "all-minilm-l6-v2",
            } }),
        );
        assert_eq!(res["ok"], true, "{res}");
        assert_eq!(res["changed"], true, "{res}");
        let snapshot = config_get(&ctx);
        assert_eq!(snapshot["embeddings"]["backend"], "model", "{snapshot}");
        assert_eq!(
            snapshot["embeddings"]["model"], "all-minilm-l6-v2",
            "{snapshot}"
        );
        // 只读镜像：前端读自己写的那套名字也拿到同一份值
        assert_eq!(
            snapshot["memory"]["embedding"]["backend"], "model",
            "{snapshot}"
        );
        assert_eq!(
            snapshot["memory"]["embedding"]["model"], "all-minilm-l6-v2",
            "{snapshot}"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// config_get 必须补上此前整段缺失的投影：permissions/context/embeddings/
    /// gateway/plugins/顶层 dream（否则设置页读不到 = 保存后回弹）。
    #[test]
    fn config_get_projects_previously_missing_sections() {
        let dir = isolated_dir("sections");
        let _g = lock_config_dir_for_test();
        Config::set_config_dir_override(dir.clone());

        let mut cfg = Config::default();
        cfg.permissions.default_mode = "on".to_string();
        cfg.context.compaction.enabled = false;
        cfg.embeddings.backend = "model".to_string();
        cfg.embeddings.model = Some("m1".to_string());
        cfg.gateway.origin_allowlist = vec!["app://custom".to_string()];
        cfg.plugins.registry_url = "https://example.invalid/index.json".to_string();
        cfg.dream.enabled = true;
        cfg.save().unwrap();

        let v = config_get(&test_ctx());
        assert_eq!(v["permissions"]["default_mode"], "on", "{v}");
        assert_eq!(v["context"]["compaction"]["enabled"], false, "{v}");
        assert!(
            v["context"]["ladder"].is_array(),
            "context.ladder 应原样序列化: {v}"
        );
        assert_eq!(v["embeddings"]["backend"], "model", "{v}");
        assert_eq!(
            v["gateway"]["origin_allowlist"][0], "app://custom",
            "{v}"
        );
        assert_eq!(
            v["plugins"]["registry_url"], "https://example.invalid/index.json",
            "{v}"
        );
        assert_eq!(v["dream"]["enabled"], true, "顶层 dream 必须提供: {v}");
        assert_eq!(
            v["memory"]["dream"]["enabled"], true,
            "memory.dream 镜像保留: {v}"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `changed=false` 时必须如实列出 Rust 没认的键（上层据此区分「已落地」与「被忽略」）。
    #[test]
    fn ignored_patch_keys_are_reported_when_nothing_changes() {
        let dir = isolated_dir("ignored");
        let _g = lock_config_dir_for_test();
        Config::set_config_dir_override(dir.clone());
        let ctx = test_ctx();

        let res = config_patch_local(
            &ctx,
            &json!({ "patches": {
                "ui": { "theme": "dark" },
                "audio.tts.enabled": true,
            } }),
        );
        assert_eq!(res["changed"], false, "{res}");
        let ignored: Vec<&str> = res["ignoredKeys"]
            .as_array()
            .expect("changed=false 必须带 ignoredKeys")
            .iter()
            .filter_map(Value::as_str)
            .collect();
        assert!(ignored.contains(&"ui.theme"), "{ignored:?}");
        assert!(ignored.contains(&"audio.tts.enabled"), "{ignored:?}");

        // 未识别键不得被当成「已变更」写入
        assert!(
            !dir.join("config.yaml").exists() || !Config::load().unwrap().extra.contains_key("ui"),
            "忽略键不得被静默写进配置"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 负控：布尔位传字符串必须被点名，且绝不能变成 `changed:true`。
    #[test]
    fn type_mismatch_is_named_and_never_reported_as_changed() {
        let dir = isolated_dir("type-mismatch");
        let _g = lock_config_dir_for_test();
        Config::set_config_dir_override(dir.clone());
        let ctx = test_ctx();

        let res = config_patch_local(
            &ctx,
            &json!({ "patches": { "guard.syntax": "true" } }),
        );
        assert_eq!(
            res["changed"], false,
            "布尔位传字符串不得被当成变更: {res}"
        );
        let ignored: Vec<&str> = res["ignoredKeys"]
            .as_array()
            .expect("必须带 ignoredKeys")
            .iter()
            .filter_map(Value::as_str)
            .collect();
        assert!(ignored.contains(&"guard.syntax"), "{ignored:?}");

        let details = res["ignoredDetails"]
            .as_array()
            .expect("必须带 ignoredDetails");
        let detail = details
            .iter()
            .find(|d| d["key"] == "guard.syntax")
            .expect("类型不符必须逐键带原因");
        assert_eq!(detail["reason"], "type_mismatch", "{detail}");
        assert_eq!(detail["expected"], "boolean", "{detail}");
        assert_eq!(detail["got"], "string", "{detail}");

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 同批里有合法键成功时，被丢弃的类型错误键也必须在回包里点名。
    #[test]
    fn type_mismatch_survives_a_successful_sibling_key() {
        let dir = isolated_dir("type-mismatch-mixed");
        let _g = lock_config_dir_for_test();
        Config::set_config_dir_override(dir.clone());
        let ctx = test_ctx();

        let before_naming = Config::load().unwrap().naming.enabled;
        let res = config_patch_local(
            &ctx,
            &json!({ "patches": {
                "naming.enabled": !before_naming,
                "guard.syntax": "true",
            } }),
        );
        assert_eq!(res["ok"], true, "{res}");
        assert_eq!(res["changed"], true, "合法键应正常生效: {res}");
        assert_eq!(
            Config::load().unwrap().naming.enabled,
            !before_naming,
            "合法键必须真的落盘"
        );

        let ignored: Vec<&str> = res["ignoredKeys"]
            .as_array()
            .expect("changed=true 也必须带 ignoredKeys")
            .iter()
            .filter_map(Value::as_str)
            .collect();
        assert!(
            ignored.contains(&"guard.syntax"),
            "一个键成功不得掩盖另一个键的类型错误: {ignored:?}"
        );
        assert!(
            !ignored.contains(&"naming.enabled"),
            "正常生效的键不得被误报: {ignored:?}"
        );
        let detail = res["ignoredDetails"]
            .as_array()
            .expect("changed=true 也必须带 ignoredDetails")
            .iter()
            .find(|d| d["key"] == "guard.syntax")
            .expect("类型错误必须带原因");
        assert_eq!(detail["reason"], "type_mismatch", "{detail}");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
