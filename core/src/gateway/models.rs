//! 模型档案方法族（models.profiles.*）
//!
//! 管理用户与内置模型档案：列出、切换主模型、设置/关闭 Bloom 副模型、新增/删除自定义档案。
//! 持久化到 `models.json`（ModelSelector）。

use serde_json::{json, Value};

use crate::gateway::_helpers::{param_str, param_str_keys};

/// `models.list`：Rust 离线回退——模型档案目录 + 当前生效模型。
///
/// 此前该方法仅由 Python 侧车提供，侧车离线时返回 NOT_IMPLEMENTED，
/// 前端模型选择器为空。现在回退 Rust 实现：数据源与 `models.profiles.list`
/// 同一注册表（models.json），另附 config.yaml 生效的 provider/model_name。
pub fn models_list() -> Value {
    use crate::model::selector::ModelSelector;
    let cfg = crate::persistence::config::Config::load().ok();
    // 2026-11-02：`current` 必须与 `config.get.llm` / `system.status` 同一个事实源
    // （models.json 的 active 档案）。此前这里读 `config.yaml`，切换档案后会与
    // `config.get` 互相矛盾（真机顶栏出现 `deepseek` 与 `dsh` 两枚胶囊）。
    let model_source = if crate::persistence::config::Config::active_profile_identity().is_some() {
        "models.json:active"
    } else {
        "config.yaml"
    };
    let current = cfg.as_ref().map(|c| {
        let (provider, model, base_url) = crate::model::selector::effective_model_fields(c);
        let effective = crate::model::selector::apply_effective_model(c);
        json!({
            "provider": provider,
            "model": model,
            "baseUrl": base_url,
            "apiKeyConfigured": !effective.model.api_key.is_empty(),
            "source": model_source,
        })
    });
    let profiles: Vec<Value> = match ModelSelector::load() {
        Ok(sel) => sel
            .registry()
            .list()
            .iter()
            .map(|p| {
                json!({
                    "id": p.id,
                    "label": p.label,
                    "provider": p.provider,
                    "model": p.model,
                    "kind": format!("{:?}", p.kind),
                    "builtin": p.builtin,
                })
            })
            .collect(),
        Err(error) => {
            return json!({
                "ok": false,
                "source": "rust",
                "error": error.to_string(),
                "current": current,
                "models": [],
                "profiles": [],
            })
        }
    };
    json!({
        "ok": true,
        "source": "rust",
        "current": current,
        "models": profiles,
        "profiles": profiles,
    })
}

/// `models.config_path`：本地模型配置文件（`models.json`）的绝对路径。
///
/// 为什么由 Rust 给路径而不是前端自己拼：`models.json` 位于 `Config::config_dir()`，
/// 该目录取决于运行形态（用户级 `~/.marguerite` / 便携版 / 测试注入），只有 Rust 侧知道真值。
/// 前端拿到它之后，用**既有的** `artifacts.open_in_system { path }` 交给系统默认程序打开
/// —— 该 RPC 已支持裸 `path`（见 `gateway/artifacts.rs`），因此无需新增"打开文件"通道，
/// 也不用在前端硬编码任何绝对路径。
///
/// 只读、无副作用。文件不存在时如实回传 `exists=false`，不谎称"可打开"。
pub fn models_config_path() -> Value {
    let path = crate::persistence::config::Config::config_dir().join("models.json");
    json!({
        "ok": true,
        "path": path.display().to_string(),
        "exists": path.is_file(),
    })
}

/// `models.config_drift`：逐字段对账 `models.json` 的 active 档案与 `config.yaml`。
///
/// 运行时**只认 `models.json` 的 active 档案**（见 `model::selector::apply_effective_model`），
/// 它会静默覆盖 `config.yaml` 的 model 段。两者不一致时用户改了 `config.yaml` 却看不到任何
/// 反应 —— 本 RPC 把差异显式化，供模型切换面板的对账条展示，而不是继续静默覆盖。
///
/// 只比较激活路径会镜像的四个字段（provider / model / base_url / wire_api）：
/// - `temperature` / `max_tokens` 不被激活镜像覆盖，不参与比较；
/// - `api_key` 不落这两份文件（`skip_serializing`），只走 BYOK 解析，绝不回传。
pub fn models_config_drift() -> Value {
    let no_drift = |active: Value| {
        json!({
            "ok": true,
            "hasDrift": false,
            "authority": "models.json",
            "active": active,
            "fields": [],
        })
    };
    let models_file = crate::model::selector::models_path();
    if !models_file.is_file() {
        return no_drift(json!({ "id": "", "label": "" }));
    }
    let registry = match crate::model::registry::ModelRegistry::load(&models_file) {
        Ok(registry) => registry,
        Err(error) => {
            return json!({ "ok": false, "code": 1500, "error": format!("models.json 读取失败: {error}") })
        }
    };
    let Some(profile) = registry.active_profile() else {
        return no_drift(json!({ "id": "", "label": "" }));
    };
    let yaml = match load_config_yaml_for_drift() {
        Ok(yaml) => yaml,
        Err(error) => return json!({ "ok": false, "code": 1500, "error": error }),
    };
    // 与 `apply_effective_model` 的覆盖判据一致：provider 两侧都 trim 后比较，其余逐字比较。
    let candidates = [
        (
            "provider",
            profile.provider.trim().to_string(),
            yaml.model.provider.trim().to_string(),
        ),
        (
            "model",
            profile.model.clone(),
            yaml.model.model_name.clone(),
        ),
        (
            "baseUrl",
            profile.base_url.clone(),
            yaml.model.base_url.clone(),
        ),
        (
            "wireApi",
            profile.wire_api.as_key().to_string(),
            yaml.model.wire_api.as_key().to_string(),
        ),
    ];
    let fields: Vec<Value> = candidates
        .into_iter()
        .filter(|(_, models_value, yaml_value)| models_value != yaml_value)
        .map(|(field, models_value, yaml_value)| {
            json!({
                "field": field,
                "modelsJson": models_value,
                "configYaml": yaml_value,
                "effective": models_value,
                "effectiveSource": "models.json",
            })
        })
        .collect();
    json!({
        "ok": true,
        "hasDrift": !fields.is_empty(),
        "authority": "models.json",
        "active": { "id": profile.id, "label": profile.label },
        "fields": fields,
    })
}

/// `models.config_drift.resolve`：按用户**显式选择**的方向覆盖四个镜像字段。
///
/// 不做任何自动合并：调用方必须先展示 `models.config_drift` 的字段级差异，再由用户点选方向。
/// - `models_to_config`：以 models.json 为准，改写 `config.yaml` 的 model 段；
/// - `config_to_models`：以 `config.yaml` 为准，改写 models.json 当前 active 档案。
pub fn models_config_drift_resolve(params: &Value) -> Value {
    let direction = params
        .get("direction")
        .and_then(Value::as_str)
        .unwrap_or("");
    if direction != "models_to_config" && direction != "config_to_models" {
        return json!({
            "ok": false,
            "code": "models.invalid_drift_direction",
            "error": "direction 必须是 models_to_config 或 config_to_models",
        });
    }
    let mut selector = match crate::model::selector::ModelSelector::load() {
        Ok(selector) => selector,
        Err(error) => {
            return json!({ "ok": false, "code": 1500, "error": format!("models.json 读取失败: {error}") })
        }
    };
    let Some(existing) = selector.registry().active_profile().cloned() else {
        return json!({ "ok": false, "code": 1500, "error": "models.json 没有 active 档案，无法对齐" });
    };
    let mut yaml = match load_config_yaml_for_drift() {
        Ok(yaml) => yaml,
        Err(error) => return json!({ "ok": false, "code": 1500, "error": error }),
    };
    let profile = if direction == "models_to_config" {
        yaml.model.provider = existing.provider.clone();
        yaml.model.model_name = existing.model.clone();
        yaml.model.base_url = existing.base_url.clone();
        yaml.model.wire_api = existing.wire_api;
        if let Err(error) = yaml.save() {
            return json!({ "ok": false, "code": 1500, "error": format!("config.yaml 保存失败: {error}") });
        }
        existing
    } else {
        let mut updated = existing;
        updated.provider = yaml.model.provider.clone();
        updated.model = yaml.model.model_name.clone();
        updated.base_url = yaml.model.base_url.clone();
        updated.wire_api = yaml.model.wire_api;
        selector.registry_mut().upsert(updated.clone());
        if let Err(error) = selector.save() {
            return json!({ "ok": false, "code": 1500, "error": format!("models.json 保存失败: {error}") });
        }
        updated
    };
    // 发布真实运行时快照：密钥继续只走 BYOK 解析，绝不写进响应或模型文件。
    yaml.model.api_key = crate::model::byok::resolve_api_key(
        &profile.id,
        &profile.provider,
        &profile.base_url,
        &profile.api_key,
        &profile.api_key_env,
        None,
    );
    crate::gateway::chat::publish_effective_config(crate::model::selector::apply_effective_model(
        &yaml,
    ));
    crate::events::product::emit(
        "models.changed",
        "",
        json!({ "reason": "config_drift_resolved", "profile_id": profile.id, "direction": direction }),
    );
    json!({
        "ok": true,
        "resolved": true,
        "direction": direction,
        "drift": models_config_drift(),
    })
}

/// 读取 `config.yaml` 的**磁盘原值**，供漂移对账使用。
///
/// 为什么不复用 `Config::load()`：它会叠加环境变量。对账条要区分「文件里写了什么」与
/// 「运行时生效什么」，若把 env 覆盖算进来，会把环境变量造成的差异误报成两份文件的漂移。
fn load_config_yaml_for_drift() -> Result<crate::persistence::config::Config, String> {
    let path = crate::persistence::config::Config::config_path();
    let raw = match std::fs::read_to_string(&path) {
        Ok(raw) => raw,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(crate::persistence::config::Config::default())
        }
        Err(error) => return Err(format!("config.yaml 读取失败: {error}")),
    };
    if raw.trim().is_empty() {
        return Ok(crate::persistence::config::Config::default());
    }
    serde_yaml::from_str(&raw).map_err(|error| format!("config.yaml 解析失败: {error}"))
}

/// `models.profiles.list`：列出 Rust 模型档案（ModelSelector/models.json），WebUI 可视。
///
/// 每条档案回传两组能力：
/// - `capabilities`：用户声明的原始值（`declared=false` 时全 false，前端据此回填勾选框为「未声明」）；
/// - `effectiveCapabilities`：真正生效的能力（声明优先，否则按模型名识别）。
///
/// 只给一组都会让前端"想显示自动识别结果，却把识别结果当成用户已声明"而写回磁盘。
pub fn models_profiles_list() -> Value {
    use crate::model::registry::ProfileKind;
    use crate::model::selector::ModelSelector;
    match ModelSelector::load() {
        Ok(sel) => {
            let reg = sel.registry();
            let access_store = crate::model::access::ModelAccessStore::load_from(
                &crate::model::access::store_path(),
            )
            .unwrap_or_default();
            let now_ms = crate::model::access::now_ms();
            let profiles: Vec<Value> = reg
                .list()
                .iter()
                .map(|p| {
                    let access = access_store.profiles.get(&p.id);
                    json!({
                        "id": p.id,
                        "label": p.label,
                        "provider": p.provider,
                        "model": p.model,
                        "kind": format!("{:?}", p.kind),
                        "source": if p.kind == ProfileKind::Local { "local" } else { "cloud" },
                        "builtin": p.builtin,
                        "active": reg.active == p.id,
                        "copilot": reg.copilot.as_deref() == Some(&p.id),
                        "capabilities": p.capabilities,
                        "capability": p.capability,
                        "effectiveCapabilities": p.effective_capabilities(),
                        "access": access,
                        "accessConnected": access.is_some_and(|record| record.connected(p, now_ms)),
                        // 官方下线标注（只读）：能力面板据此禁用编辑并标注「已下线」。
                        "deprecated": p.deprecated,
                    })
                })
                .collect();
            json!({
                "ok": true,
                "active": reg.active,
                "copilot": reg.copilot,
                "profiles": profiles,
            })
        }
        Err(e) => json!({ "ok": false, "error": e.to_string(), "profiles": [] }),
    }
}

/// models.profiles.set_capabilities：保存某个档案的多模态能力声明（含端点覆盖与自定义参数）。
///
/// 单独一条 RPC 而不是复用 `onboarding.llmProfile.upsert`：后者要求同时提供
/// provider/model/baseUrl，会让「只想改一个勾选框」的前端被迫重发整份档案，
/// 任何一项取值漂移都会顺带改写凭据与端点。这条只动 `capabilities` 一个字段。
///
/// `reset=true` → 清除声明，回到自动识别（写 `declared=false` 的空结构）。
pub fn models_profiles_set_capabilities(params: &Value) -> Value {
    use crate::model::registry::ModelCapabilities;
    use crate::model::selector::ModelSelector;

    let id = param_str(params, "id", "id", "").trim().to_string();
    if id.is_empty() {
        return json!({ "ok": false, "error": "缺少 id" });
    }
    let reset = params
        .get("reset")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let caps = if reset {
        ModelCapabilities::default()
    } else {
        match params.get("capabilities") {
            Some(v) => ModelCapabilities::from_json(v),
            None => return json!({ "ok": false, "error": "缺少 capabilities（或传 reset=true）" }),
        }
    };

    let mut selector = match ModelSelector::load() {
        Ok(s) => s,
        Err(e) => return json!({ "ok": false, "error": e.to_string() }),
    };
    let Some(mut profile) = selector.registry().get(&id).cloned() else {
        return json!({ "ok": false, "error": format!("档案不存在: {id}") });
    };
    profile.capabilities = caps;
    selector.registry_mut().upsert(profile);
    if let Err(e) = selector.save() {
        return json!({ "ok": false, "error": e.to_string() });
    }
    crate::events::product::emit(
        "models.changed",
        "",
        json!({ "reason": "profile_capabilities", "profile_id": id }),
    );
    models_profiles_list()
}

/// `model.deepseek.render`：把一段对话按 DeepSeek 官方 recipe 渲染成 V4.1 prompt。
///
/// 用途是**诊断与自托管校验**（DeepInfer 服务接进来后，模型到底收到什么 prompt
/// 此前是黑盒）。不发请求、不碰磁盘，纯函数。
///
/// params: `{ messages: [{role, content}...], model?: string }`
///
/// 返回体里的 `tokensEstimate` 是**估算**（复用 `context::session` 的既有口径），
/// 刻意不命名为 `tokens`，避免被误读成精确计数。
pub fn deepseek_render_prompt(params: &Value) -> Value {
    let messages = params.get("messages").cloned().unwrap_or(Value::Null);
    let model = params
        .get("model")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    match crate::model::deepseek_recipe::render_v41_prompt(&messages, model) {
        Ok(prompt) => {
            let (exact, exact_err) = match crate::model::tokenizer::count_exact(&prompt) {
                Ok(n) => (json!(n), Value::Null),
                Err(e) => (Value::Null, json!(e)),
            };
            json!({
                "ok": true,
                "model": model.unwrap_or("DeepSeek-V4.1-Flash"),
                "chars": prompt.chars().count(),
                "tokensEstimate": crate::model::deepseek_recipe::estimate_tokens(&prompt),
                "tokensExact": exact,
                "tokensExactError": exact_err,
                "prompt": prompt,
            })
        }
        Err(e) => json!({ "ok": false, "error": e }),
    }
}

/// `model.deepseek.parse`：把模型返回的 DeepSeek V4 / V4.1 原始输出解析成结构化 JSON。
///
/// 与 `model.deepseek.render` 成对：render 看「发出去的 prompt」，parse 看
/// 「收回来的原始输出」，用途是自托管 DeepInfer / 量化评测时核对模板对齐。
/// **不参与正常对话链路**（对话链路的解析由上游 OpenAI 兼容层负责）。
///
/// params: `{ raw: string }`
pub fn deepseek_parse_response(params: &Value) -> Value {
    let raw = match params.get("raw") {
        Some(Value::String(s)) => s,
        Some(_) => return json!({ "ok": false, "error": "raw 必须是字符串" }),
        None => return json!({ "ok": false, "error": "缺少 raw" }),
    };
    if raw.trim().is_empty() {
        return json!({ "ok": false, "error": "raw 不能为空" });
    }
    match crate::model::deepseek_recipe::parse_v41_response(raw) {
        Ok(mut parsed) => {
            if let Some(obj) = parsed.as_object_mut() {
                obj.insert("ok".to_string(), json!(true));
                obj.insert(
                    "tokensEstimate".to_string(),
                    json!(crate::model::deepseek_recipe::estimate_tokens(raw)),
                );
                match crate::model::tokenizer::count_exact(raw) {
                    Ok(n) => {
                        obj.insert("tokensExact".to_string(), json!(n));
                        obj.insert("tokensExactError".to_string(), Value::Null);
                    }
                    Err(e) => {
                        obj.insert("tokensExact".to_string(), Value::Null);
                        obj.insert("tokensExactError".to_string(), json!(e));
                    }
                }
            }
            parsed
        }
        Err(e) => json!({ "ok": false, "error": e }),
    }
}

/// models.profiles.set_active：切换主模型，镜像 config.yaml 并发布生效快照后回读列表。
pub fn models_profiles_set_active(params: &Value) -> Value {
    let id = params.get("id").and_then(Value::as_str).unwrap_or("");
    if id.is_empty() {
        return json!({ "ok": false, "error": "缺少 id" });
    }
    let mut selector = match crate::model::selector::ModelSelector::load() {
        Ok(selector) => selector,
        Err(error) => {
            let msg = error.to_string();
            return json!({
                "ok": false,
                "error": if msg.contains("missing field") {
                    format!("models.json 存在字段残缺的档案（{msg}），拒绝激活；请修复或删除该档案")
                } else {
                    msg
                },
            });
        }
    };
    let previous_active = selector.registry().active.clone();
    let Some(profile) = selector.registry().get(id).cloned() else {
        return json!({ "ok": false, "error": format!("档案不存在: {id}") });
    };
    // 保存阶段拦截：残缺档案（id/label/model 缺失，如手改 models.json）不得激活，
    // 否则镜像会把空 model 写进 config.yaml，之后每次加载都失败（nous-free 实测）。
    if profile.id.trim().is_empty()
        || profile.label.trim().is_empty()
        || profile.model.trim().is_empty()
    {
        return json!({
            "ok": false,
            "error": format!("档案 {id} 字段残缺（id/label/model 必填），拒绝激活；请修复或删除 models.json 中该档案"),
        });
    }
    if let Err(error) = selector.use_active(id) {
        return json!({ "ok": false, "error": error.to_string() });
    }

    let mirrored = (|| -> Result<crate::persistence::config::Config, String> {
        let mut cfg =
            crate::persistence::config::Config::load().map_err(|e| format!("配置读取失败: {e}"))?;
        cfg.model.provider = profile.provider.clone();
        cfg.model.model_name = profile.model.clone();
        cfg.model.base_url = profile.base_url.clone();
        cfg.model.wire_api = profile.wire_api;
        cfg.model.api_key = crate::model::byok::resolve_api_key(
            &profile.id,
            &profile.provider,
            &profile.base_url,
            &profile.api_key,
            &profile.api_key_env,
            None,
        );
        cfg.save().map_err(|e| format!("配置保存失败: {e}"))?;
        Ok(cfg)
    })();
    match mirrored {
        Ok(cfg) => crate::gateway::chat::publish_effective_config(cfg),
        Err(error) => {
            let rollback = crate::model::selector::ModelSelector::load()
                .and_then(|mut selector| selector.use_active(&previous_active))
                .err();
            return json!({
                "ok": false,
                "error": match rollback {
                    Some(rollback) => format!("{error}；恢复原主档案失败: {rollback}"),
                    None => format!("{error}；已恢复原主档案"),
                },
            });
        }
    }
    crate::events::product::emit(
        "models.changed",
        "",
        json!({ "reason": "profile_activate", "profile_id": id }),
    );
    models_profiles_list()
}

/// models.profiles.set_copilot：设置 / 关闭 Bloom 副模型（id 缺省/空 = 关闭）。
pub fn models_profiles_set_copilot(params: &Value) -> Value {
    let id = params
        .get("id")
        .and_then(Value::as_str)
        .map(String::from)
        .filter(|s| !s.is_empty());
    match crate::model::selector::ModelSelector::load().and_then(|mut s| {
        s.use_copilot(id.clone())?;
        Ok(())
    }) {
        Ok(()) => {
            crate::events::product::emit(
                "models.changed",
                "",
                json!({ "reason": "profile_copilot", "profile_id": id }),
            );
            models_profiles_list()
        }
        Err(e) => json!({ "ok": false, "error": e.to_string() }),
    }
}

/// 解析「新增档案」是否命中 shipped gate（纯函数，不含文件 IO，便于单测）。
///
/// 仅当档案指向一个「已声明权重的本地/第三方模型」时才返回放行报告：
/// - 显式 `catalogId` 命中聚合目录 `LocalModelEntry`；
/// - 或 `kind=Local` 且 `id`/`model` 命中目录项的 `id`/`ollama_tag`/`hf_repo`/`msc_repo`。
///
/// 返回 `None` 表示不涉及 gate（纯云 API 端点，无权重声明，无法诚实评估）。
/// 命中时返回 `{ passed, blocking, findings }` 报告，放行/阻断由调用方据
/// `requireGate`/`force` 决定（本函数只诚实计算结论）。
pub(crate) fn eval_profile_gate(
    id: &str,
    model: &str,
    kind: crate::model::registry::ProfileKind,
    params: &Value,
) -> Option<Value> {
    let cat = crate::gateway::local_models::local_catalog();
    let entry = if let Some(cid) = params.get("catalogId").and_then(Value::as_str) {
        cat.into_iter().find(|e| e.id == cid)
    } else if kind == crate::model::registry::ProfileKind::Local {
        cat.into_iter().find(|e| {
            e.id == id || e.ollama_tag == model || e.hf_repo == model || e.msc_repo == model
        })
    } else {
        return None;
    }?;
    let weights_present = params
        .get("weightsPresent")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let runtime_supports = params
        .get("runtimeSupports")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let gate =
        crate::gateway::shipped_gate::gate_local_model(&entry, weights_present, runtime_supports);
    Some(json!({
        "passed": gate.passed,
        "blocking": gate.blocking.iter().map(|e| e.name()).collect::<Vec<_>>(),
        "findings": gate.findings.iter().map(|f| json!({
            "element": f.element.name(),
            "verdict": f.verdict.as_str(),
            "detail": f.detail,
        })).collect::<Vec<_>>(),
    }))
}

/// 解析 `base_url`：按别名 `baseUrl` / `baseUri` / `base_url` 依次取（首命中优先），
/// 内置 provider 有默认兜底；其余情况缺失返回 `None`（调用方据此报「缺少 base_url」）。
///
/// 纯函数（无 IO），专为解决历史命名不一致——前端发 camelCase `baseUrl`、
/// 早期调用方发 `baseUri`、持久化用 `base_url`，三者都必须被接受。
pub(crate) fn resolve_base_url(provider: &str, params: &Value) -> Option<String> {
    let explicit = param_str_keys(params, &["baseUrl", "baseUri", "base_url"], "")
        .trim()
        .to_string();
    if !explicit.is_empty() {
        return Some(explicit);
    }
    // 内置 provider 默认值兜底；custom / 其它无默认，缺失即返回 None。
    match provider {
        "openai" => Some("https://api.openai.com/v1".to_string()),
        "deepseek" => Some("https://api.deepseek.com".to_string()),
        "anthropic" => Some("https://api.anthropic.com".to_string()),
        "ollama" => Some("http://localhost:11434/v1".to_string()),
        _ => None,
    }
}

/// models.profiles.add：新增自定义模型档案（WebUI 表单；API Key 不随 RPC 回传）。
pub fn models_profiles_add(params: &Value) -> Value {
    use crate::model::registry::{ModelProfile, ProfileKind};
    let id = param_str(params, "id", "id", "").trim().to_string();
    if id.is_empty() {
        return json!({ "ok": false, "error": "缺少 id" });
    }
    let provider = param_str(params, "provider", "provider", "custom")
        .trim()
        .to_string();
    let model = param_str(params, "model", "model", "").trim().to_string();
    if model.is_empty() {
        return json!({ "ok": false, "error": "缺少 model" });
    }
    let base_url = match resolve_base_url(&provider, params) {
        Some(u) => u,
        None => return json!({ "ok": false, "error": "缺少 base_url（或使用内置 provider）" }),
    };
    let label = param_str(params, "label", "label", id.as_str()).to_string();
    let kind = match param_str(params, "kind", "kind", "cloud").trim() {
        "local" => ProfileKind::Local,
        "custom" => ProfileKind::Custom,
        _ => ProfileKind::Cloud,
    };

    // ── shipped gate 前移（蓝图纪律：第三方模型接入路由前须过 gate）──
    // 仅当档案指向一个「已声明权重的本地/第三方模型」时才校验：显式 `catalogId`，
    // 或 `kind=Local` 且 `model`/标签命中聚合目录条目。「纯云 API 端点」（无权重声明）
    // 不参与 gate——我们无法诚实评估其「权重是否实际落地」（宣布 ≠ 可部署）。
    // `eval_profile_gate` 为纯函数（无文件 IO），命中目录时返回放行报告，否则 `None`。
    let gate_payload: Option<Value> = eval_profile_gate(&id, &model, kind, params);
    if let Some(gp) = &gate_payload {
        let require_gate = params
            .get("requireGate")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        let force = params
            .get("force")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let passed = gp.get("passed").and_then(Value::as_bool).unwrap_or(false);
        if !passed && require_gate && !force {
            // 阻断性要素（如权重宣布但未实际下载）→ 拒绝注册到路由。
            return json!({
                "ok": false,
                "error": "未通过 shipped gate，禁止注册到路由（宣布 ≠ 可部署）",
                "code": "gate.blocked",
                "gate": gp.clone(),
            });
        }
    }

    let profile = ModelProfile {
        id: id.clone(),
        label,
        provider,
        base_url,
        api_key: String::new(),
        api_key_env: String::new(),
        model,
        kind,
        builtin: false,
        temperature: 0.7,
        max_tokens: 4096,
        tier: crate::model::tier::ModelTier::Balanced,
        tier_caps: crate::model::tier::TierCaps::default(),
        tier_caps_declared: false,
        // 目录部署路径（本地权重）：只走 Chat Completions。
        wire_api: crate::model::wire::WireApi::Chat,
        // 自定义接入模型时用户可勾选/填写多模态能力；未填 → 走名字自动识别。
        capabilities: match params.get("capabilities") {
            Some(v) => crate::model::registry::ModelCapabilities::from_json(v),
            None => Default::default(),
        },
        capability: Default::default(),
        deprecated: None,
    };
    match crate::model::selector::ModelSelector::load().and_then(|mut s| {
        s.add(profile)?;
        Ok(())
    }) {
        Ok(()) => {
            crate::events::product::emit(
                "models.changed",
                "",
                json!({ "reason": "profile_add", "profile_id": id }),
            );
            let mut out = models_profiles_list();
            // 命中目录项时把 gate 校验结论一并回传，前端可透明展示放行状态。
            if let Some(gp) = &gate_payload {
                out["gate"] = gp.clone();
            }
            out
        }
        Err(e) => json!({ "ok": false, "error": e.to_string() }),
    }
}

/// models.profiles.probe：对指定档案做一次联网预检（与 CLI `marguerite model check` 同一套判定）。
///
/// 背景（2026-11-27，用户反复抱怨「接入的模型不能自动连接快速测试声明模型能力」）：
/// preflight 只在 CLI 有调用点，webui 添加档案后没有任何探测入口 —— 档案加了、
/// `capability` 永远是 `Default::default()`，要等真实对话撞上 402/400 才知道配置不通。
/// 本方法把 `preflight::run` 暴露成 RPC：按 id 找档案，用档案自身的
/// provider / model / base_url（密钥按 档案自带 → 档案声明的环境变量 → config.yaml 现值
/// 回落，与 `apiKeyConfigured` 口径一致）发 GET /models + 一次 max_tokens=1 请求，
/// 逐项判定并回传报告。纪律：preflight 报告绝不含密钥明文（模块自带约束）；
/// 本方法只读，不改任何凭据、不写任何状态；能力回写由前端在探测通过后
/// 显式调 `models.profiles.set_capabilities` 完成（不覆盖已声明能力）。
/// 阻塞纪律：本函数秒级阻塞（联网），只能经 `dispatch_inner` 的 spawn_blocking 分支调用，
/// 与 `packs.execute` 同一范式；不要加入 async dispatch 的直调路径。
pub fn models_profiles_probe(params: &Value) -> Value {
    use crate::model::selector::ModelSelector;

    let id = param_str(params, "id", "id", "").trim().to_string();
    if id.is_empty() {
        return json!({ "ok": false, "error": "缺少 id" });
    }
    let selector = match ModelSelector::load() {
        Ok(s) => s,
        Err(e) => return json!({ "ok": false, "error": e.to_string() }),
    };
    let Some(profile) = selector.registry().get(&id).cloned() else {
        return json!({ "ok": false, "error": format!("档案不存在: {id}") });
    };
    let mut cfg = match crate::persistence::config::Config::load() {
        Ok(c) => c,
        Err(e) => return json!({ "ok": false, "error": format!("读取 config 失败: {e}") }),
    };
    cfg.model.provider = profile.provider.clone();
    cfg.model.model_name = profile.model.clone();
    cfg.model.base_url = profile.base_url.clone();
    if !profile.api_key.is_empty() {
        cfg.model.api_key = profile.api_key.clone();
    } else if !profile.api_key_env.is_empty() {
        if let Ok(key) = std::env::var(&profile.api_key_env) {
            cfg.model.api_key = key;
        }
    }

    let report =
        crate::model::preflight::run(&cfg, crate::model::preflight::Options { network: true });
    let checks = serde_json::to_value(&report.checks).unwrap_or_default();
    json!({
        "ok": true,
        "id": profile.id,
        "label": profile.label,
        "usable": report.usable,
        "summary": report.summary,
        "provider": report.provider,
        "model": report.model,
        "baseUrl": report.base_url,
        "checks": checks,
    })
}

/// models.profiles.remove：删除用户档案（内置档案受 registry 最少保留保护）。
pub fn models_profiles_remove(params: &Value) -> Value {
    let id = param_str(params, "id", "id", "").trim();
    if id.is_empty() {
        return json!({ "ok": false, "error": "缺少 id" });
    }
    let mut selector = match crate::model::selector::ModelSelector::load() {
        Ok(selector) => selector,
        Err(error) => return json!({ "ok": false, "error": error.to_string() }),
    };
    let removed_active = selector.registry().active == id;
    if let Err(error) = selector.remove(id) {
        return json!({ "ok": false, "error": error.to_string() });
    }
    if removed_active {
        let next_active = selector.registry().active.clone();
        let mut out = models_profiles_set_active(&json!({ "id": next_active }));
        if out["ok"] != true {
            let detail = out["error"].as_str().unwrap_or("未知错误").to_string();
            out["error"] = json!(format!("档案已删除，但新主模型配置发布失败: {detail}"));
        }
        return out;
    }
    crate::events::product::emit(
        "models.changed",
        "",
        json!({ "reason": "profile_remove", "profile_id": id }),
    );
    models_profiles_list()
}

fn parse_access_input(
    params: &Value,
) -> Result<
    (
        crate::model::registry::ModelProfile,
        crate::model::access::ModelAccessRecord,
    ),
    Value,
> {
    let profile = serde_json::from_value(params.get("profile").cloned().unwrap_or(Value::Null))
        .map_err(|error| {
            json!({
                "ok": false,
                "code": "model_access.invalid_profile",
                "error": format!("profile 语法错误：{error}"),
            })
        })?;
    let access = serde_json::from_value(params.get("access").cloned().unwrap_or(Value::Null))
        .map_err(|error| {
            json!({
                "ok": false,
                "code": "model_access.invalid_access",
                "error": format!("access 语法错误：{error}"),
            })
        })?;
    Ok((profile, access))
}

/// `models.access.validate`：只做本地语法/必填校验，不发起网络请求。
pub fn models_access_validate(params: &Value) -> Value {
    let (profile, access) = match parse_access_input(params) {
        Ok(input) => input,
        Err(error) => return error,
    };
    let issues = crate::model::access::validate_profile(&profile, &access);
    let connected = issues.is_empty() && access.connected(&profile, crate::model::access::now_ms());
    json!({
        "ok": true,
        "valid": issues.is_empty(),
        "issues": issues,
        "connected": connected,
        "status": if connected { "connected" } else { "unverified" },
    })
}

/// `models.access.save`：保存档案与版本化接入证据；未验证也允许保存。
pub fn models_access_save(params: &Value) -> Value {
    let (mut profile, access) = match parse_access_input(params) {
        Ok(input) => input,
        Err(error) => return error,
    };
    let issues = crate::model::access::validate_profile(&profile, &access);
    if !issues.is_empty() {
        return json!({
            "ok": false,
            "saved": false,
            "code": "model_access.invalid",
            "error": "接入档案校验失败",
            "issues": issues,
            "connected": false,
            "status": "unverified",
        });
    }
    let mut selector = match crate::model::selector::ModelSelector::load() {
        Ok(selector) => selector,
        Err(error) => {
            return json!({ "ok": false, "saved": false, "code": "model_access.load_failed", "error": error.to_string() })
        }
    };
    let mut access_store = match crate::model::access::ModelAccessStore::load_from(
        &crate::model::access::store_path(),
    ) {
        Ok(store) => store,
        Err(error) => {
            return json!({ "ok": false, "saved": false, "code": "model_access.load_failed", "error": error })
        }
    };
    let models_path = crate::model::selector::models_path();
    let access_path = crate::model::access::store_path();
    let snapshot = |path: &std::path::Path| -> Result<Option<Vec<u8>>, String> {
        match std::fs::read(path) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(format!("读取保存前快照 {} 失败：{error}", path.display())),
        }
    };
    let snapshots = match (snapshot(&models_path), snapshot(&access_path)) {
        (Ok(models), Ok(access)) => (models, access),
        (Err(error), _) | (_, Err(error)) => {
            return json!({ "ok": false, "saved": false, "code": "model_access.snapshot_failed", "error": error });
        }
    };
    let rollback = || -> Result<(), String> {
        for (path, bytes) in [(&models_path, &snapshots.0), (&access_path, &snapshots.1)] {
            match bytes {
                Some(bytes) => std::fs::write(path, bytes)
                    .map_err(|error| format!("回滚 {} 失败：{error}", path.display()))?,
                None if path.exists() => std::fs::remove_file(path)
                    .map_err(|error| format!("回滚删除 {} 失败：{error}", path.display()))?,
                None => {}
            }
        }
        Ok(())
    };
    let fail = |code: &str, error: String| -> Value {
        match rollback() {
            Ok(()) => {
                json!({ "ok": false, "saved": false, "code": code, "error": error, "status": "unverified" })
            }
            Err(rollback_error) => json!({
                "ok": false,
                "saved": false,
                "code": code,
                "error": format!("{error}；{rollback_error}"),
                "rollback_error": rollback_error,
                "status": "unverified",
            }),
        }
    };

    let previous = selector.registry().get(&profile.id).cloned();
    let explicit_key = params
        .get("apiKey")
        .or_else(|| params.get("api_key"))
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    if explicit_key.is_empty()
        && params
            .get("keepCurrentSecret")
            .and_then(Value::as_bool)
            .unwrap_or(true)
    {
        if let Some(previous) = previous {
            profile.api_key = previous.api_key;
            if profile.api_key_env.is_empty() {
                profile.api_key_env = previous.api_key_env;
            }
        }
    } else {
        profile.api_key = explicit_key.to_string();
    }

    selector.registry_mut().upsert(profile.clone());
    if let Err(error) = selector.save() {
        return fail("model_access.profile_save_failed", error.to_string());
    }
    access_store
        .profiles
        .insert(profile.id.clone(), access.clone());
    if let Err(error) = access_store.save_to(&access_path) {
        return fail("model_access.evidence_save_failed", error);
    }
    if !explicit_key.is_empty()
        && crate::persistence::config::Config::write_env_key_slot(&profile.id, explicit_key)
            .is_none()
    {
        return fail(
            "model_access.credential_save_failed",
            "API Key 写入 .env 失败，档案与证据已回滚".into(),
        );
    }

    let connected = access.connected(&profile, crate::model::access::now_ms());
    crate::events::product::emit(
        "models.changed",
        "",
        json!({ "reason": "model_access_save", "profile_id": profile.id, "connected": connected }),
    );
    let mut public_profile = profile;
    public_profile.api_key.clear();
    json!({
        "ok": true,
        "saved": true,
        "connected": connected,
        "status": if connected { "connected" } else { "unverified" },
        "profile": public_profile,
        "access": access,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::registry::ProfileKind;

    const MOCK_BASE_URL: &str = "http://localhost:18080/v1";

    fn access_save_params(id: &str) -> Value {
        json!({
            "profile": {
                "id": id,
                "label": "接入测试",
                "provider": "custom",
                "base_url": MOCK_BASE_URL,
                "model": "m",
                "capability": {
                    "context": {
                        "default_tokens": 4096,
                        "max_tokens": 4096,
                        "max_output_tokens": 128,
                        "activation": { "kind": "automatic" }
                    }
                }
            },
            "access": {
                "schema_version": crate::model::access::MODEL_ACCESS_SCHEMA_VERSION,
                "revision": "provider:2026-11-08",
                "quantization": "provider-managed",
                "probe_ttl_secs": 3600
            },
            "apiKey": "sk-access-test-secret"
        })
    }

    #[test]
    fn access_validate_rejects_invalid_without_network_or_files() {
        let dir =
            std::env::temp_dir().join(format!("mgt-access-validate-{}", uuid::Uuid::new_v4()));
        crate::persistence::config::Config::set_config_dir_override(dir.clone());
        let mut params = access_save_params("invalid");
        params["access"]["revision"] = json!("");
        let result = models_access_validate(&params);
        assert_eq!(result["ok"], true);
        assert_eq!(result["valid"], false);
        assert!(result["issues"]
            .as_array()
            .unwrap()
            .iter()
            .any(|issue| issue["field"] == "revision"));
        assert!(!dir.join("models.json").exists());
        assert!(!dir.join("model_access.json").exists());
    }

    #[test]
    fn access_save_allows_unverified_and_persists_versioned_metadata_without_secret() {
        let dir = std::env::temp_dir().join(format!("mgt-access-save-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        crate::persistence::config::Config::set_config_dir_override(dir.clone());
        let result = models_access_save(&access_save_params("saved"));
        assert_eq!(result["ok"], true, "{result}");
        assert_eq!(result["saved"], true);
        assert_eq!(result["connected"], false);
        assert_eq!(result["status"], "unverified");
        let access_raw = std::fs::read_to_string(dir.join("model_access.json")).unwrap();
        assert!(access_raw.contains("provider:2026-11-08"));
        assert!(access_raw.contains("provider-managed"));
        let models_raw = std::fs::read_to_string(dir.join("models.json")).unwrap();
        assert!(!models_raw.contains("sk-access-test-secret"));
        assert!(!access_raw.contains("sk-access-test-secret"));
        let listed = models_profiles_list();
        let row = listed["profiles"]
            .as_array()
            .unwrap()
            .iter()
            .find(|profile| profile["id"] == "saved")
            .unwrap();
        assert_eq!(row["access"]["revision"], "provider:2026-11-08");
        assert_eq!(row["accessConnected"], false);
    }

    #[test]
    fn item10_chain_config_path_then_open_in_system() {
        // item 10 能力链窄指令验证（集成测试级证据）：
        // models.config_path →（拿到真实路径）→ artifacts.open_in_system {path}
        // 直接调 RPC handler（dispatch 同源实现），不起网络。
        use crate::persistence::config::Config;

        // 隔离配置目录：每个用例独立目录，避免并行串扰（同 methods.rs ctx() 模式）
        let dir = std::env::temp_dir().join(format!("item10-chain-{}", uuid::Uuid::new_v4()));
        let _ = std::fs::create_dir_all(&dir);
        Config::set_config_dir_override(dir.clone());

        // ① models.config_path：路径必须落在隔离配置目录内，存在性如实回传
        let cfg = models_config_path();
        assert_eq!(cfg["ok"], true, "config_path 应 ok: {cfg}");
        let path = cfg["path"].as_str().expect("path 应为字符串");
        let expected = dir.join("models.json");
        assert_eq!(
            std::path::Path::new(path),
            expected.as_path(),
            "config_path 必须指向 config_dir/models.json"
        );
        assert_eq!(
            cfg["exists"],
            expected.is_file(),
            "exists 字段必须如实反映磁盘状态"
        );

        // ② 直接落地 models.json（ModelSelector 写路径），让 open 有真实目标
        let _ = crate::model::registry::ModelRegistry::save(
            &crate::model::registry::ModelRegistry::with_seeds(),
            &expected,
        );
        assert!(expected.is_file(), "models.json 应已落盘");

        // ③ artifacts.open_in_system {path}：W3.2 之后裸路径只允许工作区内的文件。
        //    配置目录在 %TEMP%（工作区之外）→ 必须拒绝，且**不得**真的启动系统程序。
        let res = crate::gateway::artifacts::artifacts_open_in_system(&json!({ "path": path }));
        assert_eq!(res["code"], 1403, "工作区外的裸路径应拒 1403: {res}");
        assert!(
            res["message"]
                .as_str()
                .unwrap_or("")
                .contains("PATH_NOT_ALLOWED_FOR_OPEN"),
            "错误信息必须带稳定可识别的码: {res}"
        );

        // ③b 已登记产物（有 id）允许在台账目录（即使在工作区外），但仍受可执行拦截。
        //     这里不真的打开：用一个不存在的 id 验证「未登记 → 1404」，避免测试拉起 GUI。
        let unknown = crate::gateway::artifacts::artifacts_open_in_system(
            &json!({ "id": "artifact:probe:missing" }),
        );
        assert_eq!(unknown["code"], 1404, "未登记产物应拒 1404: {unknown}");

        // ④ 路径校验反例：不存在的路径必须被拒（1404，不落 OS 打开）
        let bad = crate::gateway::artifacts::artifacts_open_in_system(
            &json!({ "path": dir.join("__item10_not_exist__.txt").display().to_string() }),
        );
        assert_eq!(bad["code"], 1404, "不存在路径应拒 1404: {bad}");

        // ⑤ 缺参反例：id/path 全空必须被拒（1401）
        let none = crate::gateway::artifacts::artifacts_open_in_system(&json!({}));
        assert_eq!(none["code"], 1401, "缺参应拒 1401: {none}");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn eval_gate_skips_pure_cloud_profile() {
        // 纯云 API 端点（无权重声明）不涉及 gate。
        let p = json!({ "provider": "openai", "model": "gpt-4o" });
        assert!(
            eval_profile_gate("cloud-1", "gpt-4o", ProfileKind::Cloud, &p).is_none(),
            "纯云档案不应触发 gate"
        );
    }

    #[test]
    fn eval_gate_blocks_local_without_weights() {
        // kind=Local 且 model 命中目录 ollama_tag；权重未实际下载 → 阻断（宣布 ≠ 可部署）。
        let p = json!({ "model": "qwen3.8:27b" });
        let g = eval_profile_gate("local-qwen3", "qwen3.8:27b", ProfileKind::Local, &p)
            .expect("应命中聚合目录");
        assert_eq!(g["passed"], false, "权重宣布但未就位应判阻断: {g}");
        assert!(g["blocking"]
            .as_array()
            .unwrap()
            .iter()
            .any(|b| b == "权重"));
    }

    #[test]
    fn eval_gate_passes_local_with_weights_present() {
        // 权重已实际落地 + 运行时支持 → 过 gate。
        let p = json!({ "model": "qwen3.8:27b", "weightsPresent": true, "runtimeSupports": true });
        let g = eval_profile_gate("local-qwen3", "qwen3.8:27b", ProfileKind::Local, &p)
            .expect("应命中聚合目录");
        assert_eq!(g["passed"], true, "权重就位应过 gate: {g}");
    }

    #[test]
    fn eval_gate_reports_blocked_when_force_later() {
        // force 由调用方决定放行；这里确认报告本身仍为 blocked，便于前端透明展示。
        let p = json!({ "model": "qwen3.8:27b", "weightsPresent": false });
        let g = eval_profile_gate("local-qwen3", "qwen3.8:27b", ProfileKind::Local, &p)
            .expect("应命中聚合目录");
        assert_eq!(g["passed"], false);
    }

    #[test]
    fn profiles_add_rejects_local_without_weights() {
        // 集成验证：models.profiles.add 在写入前即阻断（返回早，无文件 IO）。
        let r = models_profiles_add(&json!({
            "id": "local-qwen3",
            "provider": "ollama",
            "model": "qwen3.8:27b",
            "baseUri": "http://localhost:11434/v1",
            "kind": "local",
        }));
        assert_eq!(r["ok"], false, "未过 gate 应拒绝注册: {r}");
        assert_eq!(r["code"], "gate.blocked");
        assert_eq!(r["gate"]["passed"], false);
        assert!(r["gate"]["blocking"]
            .as_array()
            .unwrap()
            .iter()
            .any(|b| b == "权重"));
    }

    // ── resolve_base_url：修复「baseUrl 别名不被接受」的潜伏 bug ──

    #[test]
    fn resolve_base_url_accepts_frontend_base_url_alias() {
        // 关键修复：前端发 camelCase `baseUrl`，后端须兼容，否则 provider=custom 时恒报「缺少 base_url」。
        assert_eq!(
            resolve_base_url("custom", &json!({ "baseUrl": "http://localhost:9999/v1" })),
            Some("http://localhost:9999/v1".to_string())
        );
        // 旧调用方发 baseUri / 持久化 base_url 仍须生效。
        assert_eq!(
            resolve_base_url("custom", &json!({ "baseUri": "http://x/v1" })),
            Some("http://x/v1".to_string())
        );
        assert_eq!(
            resolve_base_url("custom", &json!({ "base_url": "http://y/v1" })),
            Some("http://y/v1".to_string())
        );
    }

    #[test]
    fn resolve_base_url_falls_back_to_builtin_provider() {
        // 内置 provider 有默认兜底，缺省也可注册。
        assert_eq!(
            resolve_base_url("openai", &json!({})),
            Some("https://api.openai.com/v1".to_string())
        );
        assert_eq!(
            resolve_base_url("ollama", &json!({})),
            Some("http://localhost:11434/v1".to_string())
        );
    }

    #[test]
    fn resolve_base_url_missing_for_custom() {
        // 非内置 provider 且无显式 url → 返回 None（调用方据此报「缺少 base_url」）。
        assert_eq!(resolve_base_url("custom", &json!({})), None);
        assert_eq!(resolve_base_url("unknown", &json!({})), None);
    }

    #[test]
    fn profiles_set_active_mirrors_config_and_publishes_wire_api() {
        let _guard = crate::gateway::chat::effective_config_test_lock();
        crate::gateway::chat::clear_effective_config();
        let dir = std::env::temp_dir().join(format!("mgt-models-active-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        crate::persistence::config::Config::set_config_dir_override(dir.clone());

        let mut stale = crate::persistence::config::Config::default();
        stale.model.provider = "stale".to_string();
        stale.model.model_name = "stale-model".to_string();
        stale.model.base_url = "https://stale.example.test".to_string();
        stale.save().unwrap();
        let models = json!({
            "active": "old",
            "profiles": {
                "old": {
                    "id": "old",
                    "label": "Old",
                    "provider": "deepseek",
                    "base_url": "https://api.deepseek.com",
                    "model": "deepseek-chat"
                },
                "new": {
                    "id": "new",
                    "label": "New",
                    "provider": "custom",
                    "base_url": "https://gateway.example.test/v1",
                    "model": "gpt-4o",
                    "wire_api": "responses"
                }
            }
        });
        std::fs::write(
            dir.join("models.json"),
            serde_json::to_vec_pretty(&models).unwrap(),
        )
        .unwrap();

        let result = models_profiles_set_active(&json!({ "id": "new" }));
        assert_eq!(result["ok"], true, "{result}");
        let yaml = std::fs::read_to_string(dir.join("config.yaml")).unwrap();
        let mirrored: crate::persistence::config::Config = serde_yaml::from_str(&yaml).unwrap();
        assert_eq!(mirrored.model.provider, "custom");
        assert_eq!(mirrored.model.model_name, "gpt-4o");
        assert_eq!(mirrored.model.base_url, "https://gateway.example.test/v1");
        assert_eq!(
            mirrored.model.wire_api,
            crate::model::wire::WireApi::Responses
        );
        let published = crate::gateway::chat::effective_config().expect("必须发布生效快照");
        assert_eq!(published.model.provider, "custom");
        assert_eq!(
            published.model.wire_api,
            crate::model::wire::WireApi::Responses
        );

        let _fail_save = crate::persistence::config::fail_config_save_after_successes_for_test(0);
        let failed = models_profiles_set_active(&json!({ "id": "old" }));
        assert_eq!(failed["ok"], false, "{failed}");
        let registry =
            crate::model::registry::ModelRegistry::load(&dir.join("models.json")).unwrap();
        assert_eq!(registry.active, "new", "镜像失败后必须恢复原 active");
        let published = crate::gateway::chat::effective_config().expect("失败不得清空既有快照");
        assert_eq!(
            published.model.provider, "custom",
            "失败不得发布未激活的配置"
        );

        crate::gateway::chat::clear_effective_config();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn profiles_set_active_rejects_incomplete_profile_at_save_stage() {
        let _guard = crate::gateway::chat::effective_config_test_lock();
        crate::gateway::chat::clear_effective_config();
        let dir = std::env::temp_dir().join(format!("mgt-models-broken-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        crate::persistence::config::Config::set_config_dir_override(dir.clone());
        let mut cfg = crate::persistence::config::Config::default();
        cfg.model.provider = "deepseek".to_string();
        cfg.model.model_name = "deepseek-chat".to_string();
        cfg.save().unwrap();
        let models = json!({
            "active": "good",
            "profiles": {
                "good": {
                    "id": "good",
                    "label": "Good",
                    "provider": "deepseek",
                    "base_url": "https://api.deepseek.com",
                    "model": "deepseek-chat"
                },
                "nous-free": {
                    "id": "nous-free",
                    "label": "",
                    "provider": "custom",
                    "base_url": "https://x.example.test/v1",
                    "model": ""
                }
            }
        });
        std::fs::write(
            dir.join("models.json"),
            serde_json::to_vec_pretty(&models).unwrap(),
        )
        .unwrap();
        let result = models_profiles_set_active(&json!({ "id": "nous-free" }));
        assert_eq!(result["ok"], false, "{result}");
        assert!(
            result["error"].as_str().unwrap_or("").contains("字段残缺"),
            "应给出残缺档案的可读报错: {result}"
        );
        let raw: Value =
            serde_json::from_str(&std::fs::read_to_string(dir.join("models.json")).unwrap())
                .unwrap();
        assert_eq!(raw["active"], "good", "拒绝激活不得改动 active");

        // 缺字段（serde 无默认值）→ 整个 registry 加载被拒，同样不得保存/激活。
        let broken = json!({
            "active": "good",
            "profiles": {
                "good": {
                    "id": "good",
                    "label": "Good",
                    "provider": "deepseek",
                    "base_url": "https://api.deepseek.com",
                    "model": "deepseek-chat"
                },
                "nous-free": { "provider": "custom", "base_url": "https://x.example.test/v1" }
            }
        });
        std::fs::write(
            dir.join("models.json"),
            serde_json::to_vec_pretty(&broken).unwrap(),
        )
        .unwrap();
        let missing = models_profiles_set_active(&json!({ "id": "nous-free" }));
        assert_eq!(missing["ok"], false, "{missing}");
        let raw: Value =
            serde_json::from_str(&std::fs::read_to_string(dir.join("models.json")).unwrap())
                .unwrap();
        assert_eq!(raw["active"], "good", "加载被拒不得改动 active");
        crate::gateway::chat::clear_effective_config();
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 构造真实漂移夹具：config.yaml 留旧模型，models.json active 指向另一组字段。
    fn write_drift_fixture(dir: &std::path::Path) {
        let mut yaml = crate::persistence::config::Config::default();
        yaml.model.provider = "yaml-provider".to_string();
        yaml.model.model_name = "yaml-model".to_string();
        yaml.model.base_url = "https://yaml.example.test/v1".to_string();
        yaml.model.wire_api = crate::model::wire::WireApi::Chat;
        yaml.naming.enabled = false;
        yaml.save_to(&dir.join("config.yaml")).unwrap();
        let models = json!({
            "active": "json-active",
            "profiles": {
                "json-active": {
                    "id": "json-active",
                    "label": "JSON active",
                    "provider": "custom",
                    "base_url": "https://json.example.test/v1",
                    "model": "json-model",
                    "wire_api": "responses"
                }
            }
        });
        std::fs::write(
            dir.join("models.json"),
            serde_json::to_vec_pretty(&models).unwrap(),
        )
        .unwrap();
    }

    #[test]
    fn config_drift_reports_field_values_and_models_json_authority() {
        let _guard = crate::gateway::chat::effective_config_test_lock();
        let dir = std::env::temp_dir().join(format!("mgt-drift-read-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        crate::persistence::config::Config::set_config_dir_override(dir.clone());
        write_drift_fixture(&dir);

        let result = models_config_drift();
        assert_eq!(result["ok"], true, "{result}");
        assert_eq!(result["hasDrift"], true, "{result}");
        assert_eq!(result["authority"], "models.json");
        assert_eq!(result["active"]["id"], "json-active");
        let fields = result["fields"].as_array().unwrap();
        assert_eq!(fields.len(), 4, "只比较激活镜像维护的四个字段: {result}");
        let model = fields
            .iter()
            .find(|field| field["field"] == "model")
            .unwrap();
        assert_eq!(model["modelsJson"], "json-model");
        assert_eq!(model["configYaml"], "yaml-model");
        assert_eq!(model["effective"], "json-model");
        assert_eq!(model["effectiveSource"], "models.json");
        let wire = fields
            .iter()
            .find(|field| field["field"] == "wireApi")
            .unwrap();
        assert_eq!(wire["modelsJson"], "responses");
        assert_eq!(wire["configYaml"], "chat");
        assert!(
            !result.to_string().contains("apiKey"),
            "响应不得暴露密钥字段: {result}"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn config_drift_resolve_models_to_config_preserves_unrelated_yaml() {
        let _guard = crate::gateway::chat::effective_config_test_lock();
        crate::gateway::chat::clear_effective_config();
        let dir = std::env::temp_dir().join(format!("mgt-drift-to-yaml-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        crate::persistence::config::Config::set_config_dir_override(dir.clone());
        write_drift_fixture(&dir);

        let result = models_config_drift_resolve(&json!({ "direction": "models_to_config" }));
        assert_eq!(result["ok"], true, "{result}");
        assert_eq!(
            result["drift"]["hasDrift"], false,
            "覆盖后差异必须消失: {result}"
        );
        let yaml: crate::persistence::config::Config =
            serde_yaml::from_str(&std::fs::read_to_string(dir.join("config.yaml")).unwrap())
                .unwrap();
        assert_eq!(yaml.model.provider, "custom");
        assert_eq!(yaml.model.model_name, "json-model");
        assert_eq!(yaml.model.base_url, "https://json.example.test/v1");
        assert_eq!(yaml.model.wire_api, crate::model::wire::WireApi::Responses);
        assert!(!yaml.naming.enabled, "不得顺手改动无关配置");
        let published = crate::gateway::chat::effective_config().expect("覆盖后必须发布生效快照");
        assert_eq!(published.model.model_name, "json-model");

        crate::gateway::chat::clear_effective_config();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn config_drift_resolve_config_to_models_rewrites_active_profile() {
        let _guard = crate::gateway::chat::effective_config_test_lock();
        crate::gateway::chat::clear_effective_config();
        let dir = std::env::temp_dir().join(format!("mgt-drift-to-json-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        crate::persistence::config::Config::set_config_dir_override(dir.clone());
        write_drift_fixture(&dir);

        let result = models_config_drift_resolve(&json!({ "direction": "config_to_models" }));
        assert_eq!(result["ok"], true, "{result}");
        assert_eq!(
            result["drift"]["hasDrift"], false,
            "覆盖后差异必须消失: {result}"
        );
        let registry =
            crate::model::registry::ModelRegistry::load(&dir.join("models.json")).unwrap();
        let active = registry.active_profile().unwrap();
        assert_eq!(active.provider, "yaml-provider");
        assert_eq!(active.model, "yaml-model");
        assert_eq!(active.base_url, "https://yaml.example.test/v1");
        assert_eq!(active.wire_api, crate::model::wire::WireApi::Chat);
        let published = crate::gateway::chat::effective_config().expect("覆盖后必须发布生效快照");
        assert_eq!(published.model.provider, "yaml-provider");
        assert_eq!(published.model.model_name, "yaml-model");

        crate::gateway::chat::clear_effective_config();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn config_drift_resolve_rejects_unknown_direction_without_writing() {
        let _guard = crate::gateway::chat::effective_config_test_lock();
        let dir = std::env::temp_dir().join(format!("mgt-drift-reject-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        crate::persistence::config::Config::set_config_dir_override(dir.clone());
        write_drift_fixture(&dir);
        let before_models = std::fs::read(dir.join("models.json")).unwrap();
        let before_yaml = std::fs::read(dir.join("config.yaml")).unwrap();

        let result = models_config_drift_resolve(&json!({ "direction": "auto" }));
        assert_eq!(result["ok"], false, "{result}");
        assert_eq!(result["code"], "models.invalid_drift_direction");
        assert_eq!(
            std::fs::read(dir.join("models.json")).unwrap(),
            before_models
        );
        assert_eq!(std::fs::read(dir.join("config.yaml")).unwrap(), before_yaml);

        let _ = std::fs::remove_dir_all(&dir);
    }
}

// ---------------------------------------------------------------------------
// 本地模型存在性校验（2026-10-22）
// ---------------------------------------------------------------------------

/// provider 是否属于「本地推理运行时」（只有这些才需要查 Ollama 的 tag 列表）。
fn is_ollama_like(provider: &str) -> bool {
    matches!(
        provider.trim().to_ascii_lowercase().as_str(),
        "ollama"
            | "llamacpp"
            | "llama.cpp"
            | "llama_cpp"
            | "lmstudio"
            | "koboldcpp"
            | "local"
            | "ggml"
    )
}

/// 把档案里的 `base_url` 归一成 Ollama 的根地址。
///
/// 档案里常见两种写法：`http://localhost:11434` 与 `http://localhost:11434/v1`
/// （后者是 OpenAI 兼容路径）。`fetch_ollama_tags` 会拼 `/api/tags`，
/// 若不剥掉 `/v1` 就会请求 `/v1/api/tags` —— 404，于是"探测失败"被误读成"模型不存在"。
fn normalize_ollama_root(base_url: &str) -> String {
    let s = base_url.trim().trim_end_matches('/');
    let s = s.strip_suffix("/v1").unwrap_or(s);
    let s = s.trim_end_matches('/');
    if s.is_empty() {
        "http://localhost:11434".to_string()
    } else {
        s.to_string()
    }
}

/// 目标模型名是否在 Ollama 的 tag 列表里。
///
/// Ollama 会把无 tag 的模型名补成 `:latest`（`omnipilot` ≡ `omnipilot:latest`），
/// 所以两侧都做一次 `:latest` 归一，避免"用户填 omnipilot、列表里是 omnipilot:latest"
/// 被误判为不存在。
fn local_model_exists(want: &str, available: &[String]) -> bool {
    let w = want.trim();
    if w.is_empty() {
        return true;
    }
    available.iter().any(|a| {
        let a = a.trim();
        a == w || a.strip_suffix(":latest") == Some(w) || w.strip_suffix(":latest") == Some(a)
    })
}

/// 保存 / 激活本地模型前的存在性校验。
///
/// 返回 `Some(Value)` = **应当拒绝本次调用**（值即 RPC 响应体，`ok:false` + 可操作提示）。
/// 返回 `None` = 放行。
///
/// # 为什么需要它（2026-10-22 实测）
///
/// 用户把 `qwen3.8:27b` 加进路由候选并保存成功，但该模型**在 Ollama 里根本不存在**
/// （`/api/tags` 只有 16 个模型，没有它）。应用照收不误，用户以为配好了，
/// 之后怎么都"接不上"—— 因为任何路由都不可能选中一个不存在的模型。
///
/// 保存时校验一次，就能把这类"静默假成功"变成一句可操作的报错。
///
/// # 三态判据（不许默认成功，也不许默认失败）
///
/// | 探测结果 | 处置 | 理由 |
/// |---|---|---|
/// | Ollama 可达且模型存在 | 放行 | — |
/// | Ollama 可达但模型不存在 | **拒绝** | 有确定证据，必须拦 |
/// | Ollama 不可达 | 放行 | 拿不到"确定不存在"的证据。用户可能先存档案、稍后再启动 Ollama |
pub async fn precheck_local_model(method: &str, params: &Value) -> Option<Value> {
    let (provider, model, base_url) = match method {
        "models.profiles.add" => (
            param_str(params, "provider", "provider", "custom")
                .trim()
                .to_string(),
            param_str(params, "model", "model", "").trim().to_string(),
            param_str_keys(params, &["baseUrl", "baseUri", "base_url"], "")
                .trim()
                .to_string(),
        ),
        "models.profiles.set_active" => {
            let id = param_str(params, "id", "id", "").trim().to_string();
            if id.is_empty() {
                return None;
            }
            let Ok(sel) = crate::model::selector::ModelSelector::load() else {
                return None;
            };
            let p = sel.registry().get(&id).cloned()?;
            (
                p.provider.trim().to_string(),
                p.model.trim().to_string(),
                p.base_url.trim().to_string(),
            )
        }
        _ => return None,
    };

    if !is_ollama_like(&provider) || model.is_empty() {
        return None;
    }
    let root = normalize_ollama_root(if base_url.is_empty() {
        "http://localhost:11434"
    } else {
        &base_url
    });

    let tags = match crate::gateway::local_models::fetch_ollama_tags(&root).await {
        Ok(t) => t,
        // Ollama 不可达：放行（见函数文档的三态判据）。
        Err(_) => return None,
    };
    let names: Vec<String> = tags
        .iter()
        .filter_map(|t| {
            t.get("name")
                .or_else(|| t.get("model"))
                .and_then(Value::as_str)
                .map(|s| s.trim().to_string())
        })
        .collect();
    if local_model_exists(&model, &names) {
        return None;
    }
    Some(json!({
        "ok": false,
        "code": "local_model.not_found",
        "error": format!(
            "本地模型 `{model}` 不在 Ollama 里（{root}）。已安装的：{}",
            if names.is_empty() { "（无）".to_string() } else { names.join("、") }
        ),
        "hint": "先 `ollama pull <模型>`，或改用上面已存在的模型名。",
        "available": names,
    }))
}

#[cfg(test)]
mod precheck_tests {
    use super::*;

    #[test]
    fn ollama_root_normalization_strips_v1_and_trailing_slash() {
        assert_eq!(
            normalize_ollama_root("http://localhost:11434"),
            "http://localhost:11434"
        );
        assert_eq!(
            normalize_ollama_root("http://localhost:11434/"),
            "http://localhost:11434"
        );
        // 档案里最常见的写法：OpenAI 兼容路径
        assert_eq!(
            normalize_ollama_root("http://localhost:11434/v1"),
            "http://localhost:11434"
        );
        assert_eq!(
            normalize_ollama_root("http://localhost:11434/v1/"),
            "http://localhost:11434"
        );
        // 空值回落到默认端口
        assert_eq!(normalize_ollama_root(""), "http://localhost:11434");
        assert_eq!(normalize_ollama_root("   "), "http://localhost:11434");
    }

    #[test]
    fn model_existence_treats_latest_as_equivalent() {
        let avail = vec!["omnipilot:latest".to_string(), "qwen3:4b".to_string()];
        assert!(local_model_exists("omnipilot:latest", &avail));
        assert!(local_model_exists("omnipilot", &avail));
        assert!(local_model_exists("qwen3:4b", &avail));
        // 这正是用户踩到的那个：配了不存在的大模型
        assert!(!local_model_exists("qwen3.8:27b", &avail));
        // 前缀相同但 tag 不同，不能算命中
        assert!(!local_model_exists("qwen3:0.6b", &avail));
        // 空名字不拦（交给上层报"缺少 model"）
        assert!(local_model_exists("", &avail));
    }

    #[test]
    fn only_local_runtimes_are_checked() {
        assert!(is_ollama_like("ollama"));
        assert!(is_ollama_like("OLLAMA"));
        assert!(is_ollama_like("lmstudio"));
        // 云厂商不该走 Ollama 探测
        assert!(!is_ollama_like("deepseek"));
        assert!(!is_ollama_like("openai"));
        assert!(!is_ollama_like("custom"));
    }
}
