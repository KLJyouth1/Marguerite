//! 视觉方法族（modlens 文档分析）

use serde_json::{json, Value};

/// modlens.analyze：图片(base64) → 结构化 JSON 文档
///
/// 无视觉模型时降级为元数据兜底（source=metadata-fallback），绝不静默失败。
pub async fn modlens_analyze(params: &Value) -> Value {
    use base64::Engine as _;
    let b64 = params
        .get("imageBase64")
        .or_else(|| params.get("image_base64"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let hint = params.get("hint").and_then(Value::as_str).unwrap_or("");
    let bytes = match base64::engine::general_purpose::STANDARD.decode(b64.trim()) {
        Ok(b) => b,
        Err(e) => return json!({ "ok": false, "error": format!("图片 base64 解码失败: {e}") }),
    };
    if bytes.is_empty() {
        return json!({ "ok": false, "error": "图片数据为空" });
    }
    let doc = vision_singleton().analyze_document(&bytes, hint).await;
    match serde_json::from_str::<Value>(&doc.to_json()) {
        Ok(document) => json!({ "ok": true, "document": document }),
        Err(_) => json!({ "ok": false, "error": "视觉文档序列化失败" }),
    }
}

/// 进程级视觉能力单例（离线默认；后续可注入真实视觉模型 transport）
pub fn vision_singleton() -> &'static crate::vision::VisionCapability {
    static V: std::sync::OnceLock<crate::vision::VisionCapability> = std::sync::OnceLock::new();
    V.get_or_init(crate::vision::VisionCapability::offline_default)
}

/// 从 RPC 参数解析是否请求视觉 grounding（`vision: true` 或 `grounding: true`，值可为
/// 布尔或字符串 "true"/"1"）。纯函数，便于单测。
pub fn wants_vision_grounding(params: &Value) -> bool {
    fn truthy(v: Option<&Value>) -> bool {
        match v {
            Some(Value::Bool(b)) => *b,
            Some(Value::String(s)) => s == "true" || s == "1",
            Some(Value::Number(n)) => n.as_i64() == Some(1),
            _ => false,
        }
    }
    truthy(params.get("vision")) || truthy(params.get("grounding"))
}

/// 按配置构造计算机使用的视觉能力（`computer_use.action` 的 grounding 闭环）。
///
/// 复用仓库既有的 [`crate::vision::LlmVisionTransport`]（OpenAI 兼容多模态接口）。
///
/// 判据与 [`crate::orchestration::vision_from_config`] **必须一致**（2026-11-25 收口）：
/// 有凭证就注入，让上游回答「支不支持图片」；调用失败由 `describe_image` 转成明确的
/// 降级文本。此前这里复制了一份「模型名必须命中关键词」的门禁，与编排层各判一次，
/// 于是同一个模型可能「编排层有视觉、桌面操控层没视觉」——两套判据必然漂移。
pub fn computer_use_vision(
    config: &crate::persistence::config::Config,
) -> Option<std::sync::Arc<crate::vision::VisionCapability>> {
    use crate::model::llm::{LLMConfig, LLMProvider};
    let m = &config.model;
    if m.api_key.trim().is_empty() {
        return None;
    }
    let cap = std::sync::Arc::new(crate::vision::VisionCapability::offline_default());
    let llm = LLMConfig {
        provider: LLMProvider::Custom {
            base_url: m.base_url.clone(),
        },
        model: m.model_name.clone(),
        api_key: m.api_key.clone(),
        base_url: m.base_url.clone(),
        max_tokens: 2048,
        temperature: 0.2,
        timeout_secs: VISION_TIMEOUT_SECS,
        thinking: crate::model::thinking::ThinkingEffort::Off,
        context_window: crate::model::thinking::CONTEXT_WINDOW_DEFAULT,
        wire_api: m.wire_api,
        capability: Default::default(),
    };
    cap.set_transport(Box::new(crate::vision::LlmVisionTransport::new(llm)));
    cap.set_resolver(Box::new(VisionNameResolver(m.model_name.clone())));
    Some(cap)
}

/// 视觉模型解析器：声明当前配置模型具备视觉能力（与 transport 配对注入）。
struct VisionNameResolver(String);

#[async_trait::async_trait]
impl crate::vision::VisionProviderResolver for VisionNameResolver {
    async fn resolve_vision_model(&self) -> Option<String> {
        Some(self.0.clone())
    }
}


// MAGIC-NUMBERS: 以下常量替代原先散落在调用点的裸数字。
/// 视觉通道的默认超时（秒）。
use crate::timeouts::VISION_TIMEOUT_SECS;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::persistence::config::Config;

    fn cfg(model: &str, api_key: &str) -> Config {
        let mut c = Config::default();
        c.model.model_name = model.to_string();
        c.model.api_key = api_key.to_string();
        c
    }

    #[test]
    fn wants_vision_grounding_parses_flags() {
        assert!(wants_vision_grounding(&json!({ "vision": true })));
        assert!(wants_vision_grounding(&json!({ "grounding": true })));
        assert!(wants_vision_grounding(&json!({ "vision": "true" })));
        assert!(!wants_vision_grounding(&json!({ "vision": false })));
        assert!(!wants_vision_grounding(&json!({})));
    }

    #[test]
    fn computer_use_vision_requires_a_key_and_does_not_gate_on_model_name() {
        // 无 key → None（调用方据此软失败 VISION_UNAVAILABLE）
        assert!(computer_use_vision(&cfg("gpt-4o", "")).is_none());

        // 2026-11-25 判据变更：有 key 就注入，模型名不再做门禁。
        // 旧断言 `cfg("deepseek-chat","sk-x") → None` 把「词表外」当成「无视觉」，
        // 正是 `deepseek-v4.1-flash` 有视觉却被判无视觉、被迫走 OCR 的同一根因。
        // 上游若不支持图片，`describe` 会返回 Err → 明确降级文本，不会假装成功。
        assert!(
            computer_use_vision(&cfg("deepseek-chat", "sk-x")).is_some(),
            "有凭证时必须先试：模型名只影响日志提示，不决定是否注入视觉通道"
        );
        assert!(
            computer_use_vision(&cfg("totally-unknown-vendor-model", "sk-x")).is_some(),
            "未知模型同样先试再降级"
        );
    }

    #[tokio::test]
    async fn computer_use_vision_builds_for_vision_model_with_key() {
        // 构造期不发任何网络请求；仅验证注入了可用能力。
        let cap = computer_use_vision(&cfg("gpt-4o", "sk-x")).expect("应构造视觉能力");
        // 非法图片：在触碰 transport 之前即因格式未知返回 None（无任何网络请求）
        assert!(cap.locate(b"not-an-image", "按钮").await.is_none());
    }
}
