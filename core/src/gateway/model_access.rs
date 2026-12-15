//! 模型接入的真实顺序探针：文本硬前置，候选能力逐项最小请求，证据三态。

use std::time::{Duration, Instant};

use base64::Engine as _;
use futures_util::StreamExt;
use serde_json::{json, Value};

use crate::model::access::{
    ModelAccessRecord, ModelProbeReport, ProbeEvidence, ProbeFailure, ProbeObservation, ProbeState,
    ProbeUsage,
};
use crate::model::registry::ModelProfile;

const PROBE_VIDEO_FRAMES: u64 = 1;
const PROBE_VIDEO_DURATION_SECS: u64 = 1;
const PNG_SIDE: u32 = 32;
const PNG_CHANNELS: usize = 3;
const PNG_FILTER_BYTES: usize = 1;
const PNG_ROW_BYTES: usize = PNG_SIDE as usize * PNG_CHANNELS;
const WAV_HEADER_BYTES: usize = 44;
const WAV_RIFF_SIZE_BASE: u32 = 36;
const RIFF_CHUNK_OVERHEAD: usize = 9;

#[derive(Clone)]
enum ProbeBody {
    Json(Value),
    Multipart {
        content_type: String,
        bytes: Vec<u8>,
    },
}

struct ProbeRequest {
    url: String,
    body: ProbeBody,
    summary: String,
    sample: String,
    stream: bool,
    status_only: bool,
}

struct RawOutcome {
    state: ProbeState,
    failure: ProbeFailure,
    evidence: ProbeEvidence,
    detail: String,
    json: Option<Value>,
    events: Vec<Value>,
    first_token_ms: Option<u64>,
}

fn redact(secret: &str, text: &str) -> String {
    let clean = if secret.is_empty() {
        text.to_string()
    } else {
        text.replace(secret, "<redacted>")
    };
    clean.chars().take(240).collect()
}

fn provider_code(body: &str) -> Option<String> {
    let value = serde_json::from_str::<Value>(body).ok()?;
    value
        .get("error")
        .and_then(|error| error.get("code").or_else(|| error.get("type")))
        .or_else(|| value.get("code"))
        .and_then(|code| code.as_str().or_else(|| code.as_i64().map(|_| "")))
        .filter(|code| !code.is_empty())
        .map(str::to_string)
}

fn failure_for_status(status: u16, body: &str) -> (ProbeState, ProbeFailure) {
    let lower = body.to_ascii_lowercase();
    if matches!(status, 401 | 402 | 403 | 429) {
        return (ProbeState::Unverified, ProbeFailure::AuthOrQuota);
    }
    if status >= 500 {
        return (ProbeState::Unverified, ProbeFailure::NetworkOrGateway);
    }
    if matches!(status, 400 | 404 | 415 | 422)
        && [
            "not support",
            "unsupported",
            "does not support",
            "not supported",
            "unknown field",
            "unrecognized field",
            "invalid modality",
            "unknown modality",
        ]
        .iter()
        .any(|needle| lower.contains(needle))
    {
        return (ProbeState::Unsupported, ProbeFailure::ExplicitUnsupported);
    }
    (ProbeState::Unverified, ProbeFailure::InvalidResponse)
}

fn observation(outcome: &RawOutcome) -> ProbeObservation {
    ProbeObservation {
        state: outcome.state,
        failure: outcome.failure,
        evidence: outcome.evidence.clone(),
        detail: outcome.detail.clone(),
        accepted_value: None,
        usage: None,
        first_token_ms: outcome.first_token_ms,
        finish_reason: None,
    }
}

fn unmeasured(key: &str, detail: &str) -> ProbeObservation {
    ProbeObservation {
        state: ProbeState::Unverified,
        failure: ProbeFailure::Skipped,
        evidence: ProbeEvidence {
            probed_at_ms: crate::model::access::now_ms(),
            request_summary: format!("not_run:{detail}"),
            http_status: None,
            provider_code: None,
            duration_ms: None,
            sample: key.into(),
        },
        detail: detail.into(),
        ..Default::default()
    }
}

fn event_has_text(value: &Value) -> bool {
    value
        .pointer("/choices/0/delta/content")
        .and_then(Value::as_str)
        .is_some_and(|text| !text.is_empty())
        || value
            .get("delta")
            .and_then(|delta| delta.get("text"))
            .and_then(Value::as_str)
            .is_some_and(|text| !text.is_empty())
        || value
            .get("type")
            .and_then(Value::as_str)
            .is_some_and(|kind| kind == "response.output_text.delta")
}

fn sse_events(raw: &str) -> Vec<Value> {
    raw.lines()
        .filter_map(|line| line.trim().strip_prefix("data:"))
        .filter_map(|data| {
            let data = data.trim();
            if data.is_empty() || data == "[DONE]" {
                None
            } else {
                serde_json::from_str(data).ok()
            }
        })
        .collect()
}

async fn execute(profile: &ModelProfile, api_key: &str, request: ProbeRequest) -> RawOutcome {
    let probed_at_ms = crate::model::access::now_ms();
    let started = Instant::now();
    let mut outcome = RawOutcome {
        state: ProbeState::Unverified,
        failure: ProbeFailure::NetworkOrGateway,
        evidence: ProbeEvidence {
            probed_at_ms,
            request_summary: request.summary.clone(),
            http_status: None,
            provider_code: None,
            duration_ms: None,
            sample: request.sample,
        },
        detail: String::new(),
        json: None,
        events: Vec::new(),
        first_token_ms: None,
    };
    if let Err(blocked) = crate::sandbox::policy_store::egress_guard::check() {
        outcome.detail = redact(api_key, &blocked.to_string());
        outcome.evidence.duration_ms = Some(started.elapsed().as_millis() as u64);
        outcome.evidence.provider_code = Some(blocked.code().into());
        return outcome;
    }
    let client = match reqwest::Client::builder()
        .timeout(Duration::from_secs(
            crate::gateway::_helpers::DEFAULT_HTTP_TIMEOUT_SECS,
        ))
        .build()
    {
        Ok(client) => client,
        Err(error) => {
            outcome.detail = redact(api_key, &error.to_string());
            outcome.evidence.duration_ms = Some(started.elapsed().as_millis() as u64);
            return outcome;
        }
    };
    let provider =
        crate::model::provider_protocol::provider_for_id(&profile.provider, &profile.base_url);
    let anthropic = provider.speaks_anthropic_messages();
    let mut call = client
        .post(&request.url)
        .header("Content-Type", "application/json");
    if !api_key.is_empty() {
        if anthropic && provider.anthropic_auth() == crate::model::llm::AnthropicAuth::XApiKey {
            call = call.header("x-api-key", api_key);
        } else {
            call = call.header("Authorization", format!("Bearer {api_key}"));
        }
    }
    if anthropic {
        call = call.header("anthropic-version", "2023-06-01");
    }
    call = match request.body {
        ProbeBody::Json(body) => call.json(&body),
        ProbeBody::Multipart {
            content_type,
            bytes,
        } => call.header("Content-Type", content_type).body(bytes),
    };
    let response = match call.send().await {
        Ok(response) => response,
        Err(error) => {
            outcome.detail = redact(api_key, &error.to_string());
            outcome.evidence.duration_ms = Some(started.elapsed().as_millis() as u64);
            return outcome;
        }
    };
    let status = response.status().as_u16();
    outcome.evidence.http_status = Some(status);
    if request.status_only && response.status().is_success() {
        outcome.state = ProbeState::Supported;
        outcome.failure = ProbeFailure::None;
        outcome.evidence.duration_ms = Some(started.elapsed().as_millis() as u64);
        return outcome;
    }
    if request.stream && response.status().is_success() {
        let mut raw = String::new();
        let mut processed = 0usize;
        let mut stream = response.bytes_stream();
        while let Some(chunk) = stream.next().await {
            match chunk {
                Ok(bytes) => {
                    raw.push_str(&String::from_utf8_lossy(&bytes));
                    outcome.events = sse_events(&raw);
                    for event in outcome.events.iter().skip(processed) {
                        if outcome.first_token_ms.is_none() && event_has_text(event) {
                            outcome.first_token_ms = Some(started.elapsed().as_millis() as u64);
                        }
                    }
                    processed = outcome.events.len();
                }
                Err(error) => {
                    outcome.detail = redact(api_key, &error.to_string());
                    outcome.evidence.duration_ms = Some(started.elapsed().as_millis() as u64);
                    return outcome;
                }
            }
        }
        if outcome.events.is_empty() {
            outcome.json = serde_json::from_str(&raw).ok();
        }
    } else {
        let body = response.text().await.unwrap_or_default();
        outcome.evidence.provider_code = provider_code(&body);
        outcome.detail = redact(api_key, &body);
        outcome.json = serde_json::from_str(&body).ok();
    }
    outcome.evidence.duration_ms = Some(started.elapsed().as_millis() as u64);
    if status >= 400 {
        let (state, failure) = failure_for_status(status, &outcome.detail);
        outcome.state = state;
        outcome.failure = failure;
        outcome.evidence.provider_code = outcome
            .evidence
            .provider_code
            .or_else(|| provider_code(&outcome.detail));
    } else {
        outcome.state = ProbeState::Supported;
        outcome.failure = ProbeFailure::None;
    }
    outcome
}

fn parse_usage(value: &Value) -> Option<ProbeUsage> {
    let usage = value.get("usage")?;
    if !usage.is_object() {
        return None;
    }
    let number = |keys: &[&str]| -> Option<u32> {
        keys.iter().find_map(|key| {
            usage
                .get(*key)
                .and_then(Value::as_u64)
                .map(|value| value as u32)
        })
    };
    Some(ProbeUsage {
        input_tokens: number(&["prompt_tokens", "input_tokens"]),
        output_tokens: number(&["completion_tokens", "output_tokens"]),
        total_tokens: number(&["total_tokens"]),
        cached_input_tokens: number(&[
            "cache_read_input_tokens",
            "prompt_cache_hit_tokens",
            "cache_creation_input_tokens",
        ])
        .or_else(|| {
            usage
                .pointer("/prompt_tokens_details/cached_tokens")
                .and_then(Value::as_u64)
                .map(|value| value as u32)
        })
        .or_else(|| {
            usage
                .pointer("/input_tokens_details/cached_tokens")
                .and_then(Value::as_u64)
                .map(|value| value as u32)
        }),
        reasoning_tokens: usage
            .pointer("/completion_tokens_details/reasoning_tokens")
            .or_else(|| usage.pointer("/output_tokens_details/reasoning_tokens"))
            .and_then(Value::as_u64)
            .map(|value| value as u32),
    })
}

fn finish_reason(value: &Value) -> Option<String> {
    value
        .pointer("/choices/0/finish_reason")
        .and_then(Value::as_str)
        .or_else(|| value.get("stop_reason").and_then(Value::as_str))
        .or_else(|| value.pointer("/response/status").and_then(Value::as_str))
        .or_else(|| value.get("status").and_then(Value::as_str))
        .map(str::to_string)
}

fn has_model_payload(value: &Value) -> bool {
    value.as_object().is_some_and(|object| {
        ["choices", "content", "output", "output_text"]
            .into_iter()
            .any(|key| object.get(key).is_some_and(|value| !value.is_null()))
    })
}

fn text_result(
    profile: &ModelProfile,
    outcome: &RawOutcome,
) -> (ProbeObservation, Option<String>, Option<bool>) {
    let mut result = observation(outcome);
    let mut actual_model = None;
    let mut valid = false;
    for value in outcome.events.iter().chain(outcome.json.iter()) {
        valid |= has_model_payload(value);
        if let Some(model) = value.get("model").and_then(Value::as_str) {
            actual_model = Some(model.to_string());
        }
        if let Some(reason) = finish_reason(value) {
            result.finish_reason = Some(reason);
        }
        if let Some(usage) = parse_usage(value) {
            result.usage = Some(usage);
        }
    }
    if outcome.state == ProbeState::Supported && !valid {
        result.state = ProbeState::Unverified;
        result.failure = ProbeFailure::InvalidResponse;
        result.detail = "HTTP 成功但响应不是可识别的模型结果".into();
    }
    let routed = actual_model.as_ref().map(|actual| actual != &profile.model);
    (result, actual_model, routed)
}

fn base_body(profile: &ModelProfile, stream: bool, max_tokens: u32) -> Value {
    let provider =
        crate::model::provider_protocol::provider_for_id(&profile.provider, &profile.base_url);
    if provider.speaks_anthropic_messages() {
        json!({
            "model": profile.model,
            "messages": [{ "role": "user", "content": "hi" }],
            "max_tokens": max_tokens,
            "stream": stream,
        })
    } else if matches!(profile.wire_api, crate::model::wire::WireApi::Responses) {
        json!({
            "model": profile.model,
            "input": "hi",
            "max_output_tokens": max_tokens,
            "stream": stream,
        })
    } else {
        let mut body = json!({
            "model": profile.model,
            "messages": [{ "role": "user", "content": "hi" }],
            "max_tokens": max_tokens,
            "stream": stream,
        });
        if stream {
            body["stream_options"] = json!({ "include_usage": true });
        }
        body
    }
}

fn chat_url(profile: &ModelProfile) -> String {
    let provider =
        crate::model::provider_protocol::provider_for_id(&profile.provider, &profile.base_url);
    if provider.speaks_anthropic_messages() {
        crate::model::llm::build_chat_url(&profile.base_url, true)
    } else if matches!(profile.wire_api, crate::model::wire::WireApi::Responses) {
        crate::model::wire::responses_url(&profile.base_url)
    } else {
        crate::model::llm::build_chat_url(&profile.base_url, false)
    }
}

fn media_url(base: &str, override_url: Option<&str>, default_path: &str) -> String {
    let path = override_url.unwrap_or(default_path).trim();
    if path.starts_with("http://") || path.starts_with("https://") {
        return path.into();
    }
    let base = base.trim().trim_end_matches('/');
    let path = path.trim_start_matches('/');
    if base.ends_with("/v1") && path.starts_with("v1/") {
        format!("{base}/{}", &path[3..])
    } else {
        format!("{base}/{path}")
    }
}

fn merge_params(body: &mut Value, params: Option<&Value>) {
    if let Some(values) = params.and_then(Value::as_object) {
        for (key, value) in values {
            body[key] = value.clone();
        }
    }
}

fn tool_spec(profile: &ModelProfile, name: &str) -> Value {
    let provider =
        crate::model::provider_protocol::provider_for_id(&profile.provider, &profile.base_url);
    if provider.speaks_anthropic_messages() {
        json!({ "name": name, "description": "Return ok", "input_schema": { "type": "object", "properties": {} } })
    } else if matches!(profile.wire_api, crate::model::wire::WireApi::Responses) {
        json!({ "type": "function", "name": name, "description": "Return ok", "parameters": { "type": "object", "properties": {} } })
    } else {
        json!({ "type": "function", "function": { "name": name, "description": "Return ok", "parameters": { "type": "object", "properties": {} } } })
    }
}

fn candidate_request(profile: &ModelProfile, key: &str) -> Option<ProbeRequest> {
    let provider =
        crate::model::provider_protocol::provider_for_id(&profile.provider, &profile.base_url);
    let anthropic = provider.speaks_anthropic_messages();
    let responses = matches!(profile.wire_api, crate::model::wire::WireApi::Responses);
    let caps = &profile.capabilities;
    let mut body = base_body(profile, false, 8);
    let status_only = matches!(key, "image_output" | "audio_output" | "video_output");
    match key {
        "tool_calls" | "parallel_tool_calls" => {
            let names = if key == "parallel_tool_calls" {
                vec!["probe_one", "probe_two"]
            } else {
                vec!["probe_noop"]
            };
            body["tools"] = json!(names
                .iter()
                .map(|name| tool_spec(profile, name))
                .collect::<Vec<_>>());
            body["tool_choice"] = if anthropic {
                json!({ "type": "tool", "name": names[0] })
            } else {
                json!("required")
            };
            if key == "parallel_tool_calls" && !anthropic {
                body["parallel_tool_calls"] = json!(true);
            }
        }
        "strict_schema" => {
            if anthropic {
                return None;
            }
            let schema = json!({
                "name": "probe_result",
                "strict": true,
                "schema": {
                    "type": "object",
                    "properties": { "ok": { "type": "boolean", "const": true } },
                    "required": ["ok"],
                    "additionalProperties": false
                }
            });
            if responses {
                body["text"] =
                    json!({ "format": json!({ "type": "json_schema", "json_schema": schema }) });
            } else {
                body["response_format"] = json!({ "type": "json_schema", "json_schema": schema });
            }
        }
        "cache_breakpoints" => {
            if !anthropic {
                return None;
            }
            body["system"] = json!([{ "type": "text", "text": "stable", "cache_control": { "type": "ephemeral" } }]);
            body["messages"][0]["content"] =
                json!([{ "type": "text", "text": "hi", "cache_control": { "type": "ephemeral" } }]);
        }
        "image_input" => {
            let encoded = base64::engine::general_purpose::STANDARD.encode(minimal_png_32());
            if anthropic {
                body["messages"][0]["content"] = json!([
                    { "type": "text", "text": "Describe this pixel." },
                    { "type": "image", "source": { "type": "base64", "media_type": "image/png", "data": encoded } }
                ]);
            } else if responses {
                body["input"] = json!([{ "role": "user", "content": [
                    { "type": "input_text", "text": "Describe this pixel." },
                    { "type": "input_image", "image_url": format!("data:image/png;base64,{encoded}") }
                ] }]);
            } else {
                body["messages"][0]["content"] = json!([
                    { "type": "text", "text": "Describe this pixel." },
                    { "type": "image_url", "image_url": { "url": format!("data:image/png;base64,{encoded}") } }
                ]);
            }
        }
        "video_input" => {
            if anthropic {
                return None;
            }
            let encoded =
                base64::engine::general_purpose::STANDARD.encode(minimal_avi_single_frame());
            if responses {
                body["input"] = json!([{ "role": "user", "content": [
                    { "type": "input_text", "text": "Inspect one frame." },
                    { "type": "input_video", "video_url": format!("data:video/avi;base64,{encoded}") }
                ] }]);
            } else {
                body["messages"][0]["content"] = json!([
                    { "type": "text", "text": "Inspect one frame." },
                    { "type": "video_url", "video_url": { "url": format!("data:video/avi;base64,{encoded}") } }
                ]);
            }
        }
        "audio_input" => {
            if anthropic {
                return None;
            }
            let wav = minimal_wav_1s();
            let boundary = "marguerite-probe-boundary";
            let mut bytes = Vec::new();
            bytes.extend_from_slice(
                format!(
                    "--{boundary}\r\nContent-Disposition: form-data; name=\"model\"\r\n\r\n{}\r\n",
                    profile.model
                )
                .as_bytes(),
            );
            bytes.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"one-second.wav\"\r\nContent-Type: audio/wav\r\n\r\n").as_bytes());
            bytes.extend_from_slice(&wav);
            bytes.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
            return Some(ProbeRequest {
                url: media_url(
                    &profile.base_url,
                    caps.audio_endpoint.as_deref(),
                    "/v1/audio/transcriptions",
                ),
                body: ProbeBody::Multipart {
                    content_type: format!("multipart/form-data; boundary={boundary}"),
                    bytes,
                },
                summary: "POST /audio/transcriptions 1s WAV".into(),
                sample: "1 second, 8kHz, mono, 16-bit PCM WAV".into(),
                stream: false,
                status_only: false,
            });
        }
        "image_output" => {
            body =
                json!({ "model": profile.model, "prompt": "one pixel", "size": "32x32", "n": 1 });
            merge_params(&mut body, caps.image_params.as_ref());
        }
        "audio_output" => {
            body = json!({ "model": profile.model, "input": "A", "voice": "alloy", "response_format": "wav" });
            merge_params(&mut body, caps.audio_params.as_ref());
        }
        "video_output" => {
            body = json!({ "model": profile.model, "prompt": "one frame", "frames": PROBE_VIDEO_FRAMES, "duration": PROBE_VIDEO_DURATION_SECS });
            merge_params(&mut body, caps.video_params.as_ref());
        }
        _ => return None,
    }
    let path = match key {
        "image_output" => "/v1/images/generations",
        "audio_output" => "/v1/audio/speech",
        "video_output" => "/v1/videos/generations",
        _ => "",
    };
    let url = match key {
        "image_output" => media_url(&profile.base_url, caps.image_endpoint.as_deref(), path),
        "audio_output" | "video_output" => {
            let endpoint = if key == "audio_output" {
                caps.audio_endpoint.as_deref()
            } else {
                caps.video_endpoint.as_deref()
            };
            media_url(&profile.base_url, endpoint, path)
        }
        _ => chat_url(profile),
    };
    Some(ProbeRequest {
        url,
        body: ProbeBody::Json(body),
        summary: format!("POST {key} minimal"),
        sample: match key {
            "image_input" | "image_output" => "32x32 PNG",
            "video_input" | "video_output" => "single-frame AVI",
            "audio_output" => "one-character speech, response not downloaded",
            _ => "minimal JSON request",
        }
        .into(),
        stream: false,
        status_only,
    })
}

fn thinking_request(profile: &ModelProfile, effort: &str) -> Option<ProbeRequest> {
    let effort = crate::model::thinking::ThinkingEffort::from_key(effort)?;
    let provider =
        crate::model::provider_protocol::provider_for_id(&profile.provider, &profile.base_url);
    let anthropic = provider.speaks_anthropic_messages();
    let responses = matches!(profile.wire_api, crate::model::wire::WireApi::Responses);
    let mut body = base_body(profile, false, 8);
    let outcome = crate::model::capability_contract::apply_declared_thinking(
        &mut body,
        &profile.capability,
        effort,
        responses,
        anthropic,
    );
    if !outcome.supported {
        return None;
    }
    Some(ProbeRequest {
        url: chat_url(profile),
        body: ProbeBody::Json(body),
        summary: format!("POST thinking.{} minimal", effort.as_key()),
        sample: "minimal declared thinking effort".into(),
        stream: false,
        status_only: false,
    })
}

fn tool_call_count(value: &Value) -> usize {
    value
        .pointer("/choices/0/message/tool_calls")
        .and_then(Value::as_array)
        .map(Vec::len)
        .or_else(|| {
            value
                .get("content")
                .and_then(Value::as_array)
                .map(|blocks| {
                    blocks
                        .iter()
                        .filter(|block| block["type"] == "tool_use")
                        .count()
                })
        })
        .or_else(|| {
            value.get("output").and_then(Value::as_array).map(|items| {
                items
                    .iter()
                    .filter(|item| item["type"] == "function_call")
                    .count()
            })
        })
        .unwrap_or(0)
}

fn response_text(value: &Value) -> Option<String> {
    value
        .pointer("/choices/0/message/content")
        .and_then(Value::as_str)
        .or_else(|| value.get("output_text").and_then(Value::as_str))
        .or_else(|| {
            value
                .get("content")
                .and_then(Value::as_array)
                .and_then(|blocks| blocks.iter().find(|block| block["type"] == "text"))
                .and_then(|block| block.get("text"))
                .and_then(Value::as_str)
        })
        .map(str::to_string)
}

fn candidate_result(key: &str, outcome: &RawOutcome) -> ProbeObservation {
    let mut result = observation(outcome);
    if outcome.state != ProbeState::Supported {
        return result;
    }
    let payloads: Vec<&Value> = outcome.events.iter().chain(outcome.json.iter()).collect();
    let valid = payloads.iter().any(|value| has_model_payload(value));
    let calls = payloads
        .iter()
        .map(|value| tool_call_count(value))
        .max()
        .unwrap_or(0);
    let cache_usage = payloads
        .iter()
        .filter_map(|value| value.get("usage"))
        .any(|usage| {
            ["cache_read_input_tokens", "cache_creation_input_tokens"]
                .iter()
                .filter_map(|key| usage.get(*key).and_then(Value::as_u64))
                .any(|tokens| tokens > 0)
        });
    let supported = match key {
        "tool_calls" => calls >= 1,
        "parallel_tool_calls" => calls >= 2,
        "strict_schema" => payloads
            .iter()
            .filter_map(|value| response_text(value))
            .any(|text| {
                serde_json::from_str::<Value>(&text)
                    .ok()
                    .is_some_and(|json| json.get("ok") == Some(&Value::Bool(true)))
            }),
        "cache_breakpoints" => cache_usage,
        "image_output" | "audio_output" | "video_output" => true,
        _ => valid,
    };
    if !supported {
        result.state = ProbeState::Unverified;
        result.failure = ProbeFailure::InvalidResponse;
        result.detail = "HTTP 成功，但响应不能证明该能力".into();
    }
    result.usage = payloads.iter().find_map(|value| parse_usage(value));
    result.finish_reason = payloads.iter().find_map(|value| finish_reason(value));
    result
}

fn selected_candidates(profile: &ModelProfile, access: &ModelAccessRecord) -> Vec<String> {
    const ORDER: &[&str] = &[
        "tool_calls",
        "parallel_tool_calls",
        "strict_schema",
        "cache_breakpoints",
        "thinking",
        "image_input",
        "audio_input",
        "video_input",
        "image_output",
        "audio_output",
        "video_output",
    ];
    ORDER
        .iter()
        .filter(|key| {
            if access.probe_candidates.contains(**key) {
                return true;
            }
            if !profile.capabilities.declared {
                return false;
            }
            match **key {
                "image_input" => profile.capabilities.image_input,
                "image_output" => profile.capabilities.image_output,
                "audio_input" => profile.capabilities.audio_input,
                "audio_output" => profile.capabilities.audio_output,
                "video_output" => profile.capabilities.video_output,
                _ => false,
            }
        })
        .map(|key| (*key).to_string())
        .collect()
}

pub async fn probe_profile(
    profile: &ModelProfile,
    access: &ModelAccessRecord,
    api_key: &str,
) -> ModelProbeReport {
    let mut report = ModelProbeReport {
        fingerprint: crate::model::access::access_fingerprint(profile, access),
        requested_model: profile.model.clone(),
        ..Default::default()
    };
    let candidates = selected_candidates(profile, access);
    let text_request = ProbeRequest {
        url: chat_url(profile),
        body: ProbeBody::Json(base_body(profile, true, 1)),
        summary: "POST minimal text stream max_tokens=1".into(),
        sample: "text max_tokens=1".into(),
        stream: true,
        status_only: false,
    };
    let raw = execute(profile, api_key, text_request).await;
    let (text, actual_model, routed) = text_result(profile, &raw);
    report.text = text;
    report.actual_model = actual_model;
    report.routed_to_other_model = routed;
    if report.text.state != ProbeState::Supported {
        for key in candidates {
            if key == "thinking" {
                for effort in profile.capability.thinking.efforts.keys() {
                    report.capabilities.insert(
                        format!("thinking.{effort}"),
                        unmeasured(&format!("thinking.{effort}"), "text_prerequisite_failed"),
                    );
                }
            } else {
                report
                    .capabilities
                    .insert(key.clone(), unmeasured(&key, "text_prerequisite_failed"));
            }
        }
        return report;
    }
    for key in candidates {
        if key == "thinking" {
            for (effort, mapping) in &profile.capability.thinking.efforts {
                let capability_key = format!("thinking.{effort}");
                let Some(request) = thinking_request(profile, effort) else {
                    report.capabilities.insert(
                        capability_key.clone(),
                        unmeasured(&capability_key, "no_adapter_or_undeclared_effort"),
                    );
                    continue;
                };
                let raw = execute(profile, api_key, request).await;
                let mut result = candidate_result("thinking", &raw);
                if result.state == ProbeState::Supported {
                    result.accepted_value = mapping
                        .effort
                        .clone()
                        .or_else(|| mapping.budget_tokens.map(|budget| budget.to_string()));
                }
                report.capabilities.insert(capability_key, result);
            }
            continue;
        }
        let Some(request) = candidate_request(profile, &key) else {
            report
                .capabilities
                .insert(key.clone(), unmeasured(&key, "no_adapter"));
            continue;
        };
        let raw = execute(profile, api_key, request).await;
        report
            .capabilities
            .insert(key.clone(), candidate_result(&key, &raw));
    }
    report
}

pub async fn model_access_probe(params: &Value) -> Value {
    let profile: ModelProfile = match serde_json::from_value(
        params.get("profile").cloned().unwrap_or(Value::Null),
    ) {
        Ok(profile) => profile,
        Err(error) => {
            return json!({ "ok": false, "code": "model_access.invalid_profile", "error": format!("profile 语法错误：{error}") })
        }
    };
    let access: ModelAccessRecord = match serde_json::from_value(
        params.get("access").cloned().unwrap_or(Value::Null),
    ) {
        Ok(access) => access,
        Err(error) => {
            return json!({ "ok": false, "code": "model_access.invalid_access", "error": format!("access 语法错误：{error}") })
        }
    };
    let issues = crate::model::access::validate_profile(&profile, &access);
    if !issues.is_empty() {
        return json!({ "ok": false, "code": "model_access.invalid", "error": "本地校验失败，未发送探针", "issues": issues, "connected": false });
    }
    let explicit = params
        .get("apiKey")
        .or_else(|| params.get("api_key"))
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    let resolved;
    let api_key = if explicit.is_empty() {
        resolved = crate::model::byok::resolve_api_key(
            &profile.id,
            &profile.provider,
            &profile.base_url,
            &profile.api_key,
            &profile.api_key_env,
            None,
        );
        resolved.as_str()
    } else {
        explicit
    };
    let report = probe_profile(&profile, &access, api_key).await;
    let connected = report.text.state == ProbeState::Supported;
    json!({
        "ok": true,
        "connected": connected,
        "status": if connected { "connected" } else { "failed" },
        "report": report,
    })
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for byte in bytes {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

fn adler32(bytes: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for byte in bytes {
        a = (a + u32::from(*byte)) % 65_521;
        b = (b + a) % 65_521;
    }
    (b << 16) | a
}

fn png_chunk(out: &mut Vec<u8>, name: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(name);
    out.extend_from_slice(data);
    let mut crc_input = name.to_vec();
    crc_input.extend_from_slice(data);
    out.extend_from_slice(&crc32(&crc_input).to_be_bytes());
}

fn minimal_png_32() -> Vec<u8> {
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&PNG_SIDE.to_be_bytes());
    ihdr.extend_from_slice(&PNG_SIDE.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    png_chunk(&mut png, b"IHDR", &ihdr);
    let mut scanlines = Vec::with_capacity((PNG_ROW_BYTES + PNG_FILTER_BYTES) * PNG_SIDE as usize);
    for _ in 0..PNG_SIDE {
        scanlines.push(0);
        scanlines.extend_from_slice(&[0; PNG_ROW_BYTES]);
    }
    let mut zlib = vec![0x78, 0x01, 0x01];
    zlib.extend_from_slice(&(scanlines.len() as u16).to_le_bytes());
    zlib.extend_from_slice(&(!(scanlines.len() as u16)).to_le_bytes());
    zlib.extend_from_slice(&scanlines);
    zlib.extend_from_slice(&adler32(&scanlines).to_be_bytes());
    png_chunk(&mut png, b"IDAT", &zlib);
    png_chunk(&mut png, b"IEND", &[]);
    png
}

fn minimal_wav_1s() -> Vec<u8> {
    let data_len = 16_000u32;
    let mut wav = Vec::with_capacity(data_len as usize + WAV_HEADER_BYTES);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(WAV_RIFF_SIZE_BASE + data_len).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&8_000u32.to_le_bytes());
    wav.extend_from_slice(&16_000u32.to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_len.to_le_bytes());
    wav.resize(data_len as usize + WAV_HEADER_BYTES, 0);
    wav
}

fn riff_chunk(name: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + RIFF_CHUNK_OVERHEAD);
    out.extend_from_slice(name);
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(data);
    if data.len() % 2 == 1 {
        out.push(0);
    }
    out
}

fn riff_list(kind: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut data = kind.to_vec();
    data.extend_from_slice(payload);
    riff_chunk(b"LIST", &data)
}

fn minimal_avi_single_frame() -> Vec<u8> {
    let frame_len = 32 * 32 * 4usize;
    let mut avih = Vec::new();
    for value in [
        1_000_000u32,
        frame_len as u32,
        0,
        0x10,
        1,
        0,
        1,
        frame_len as u32,
        32,
        32,
        0,
        0,
        0,
        0,
    ] {
        avih.extend_from_slice(&value.to_le_bytes());
    }
    let mut strh = Vec::new();
    strh.extend_from_slice(b"vidsDIB ");
    strh.extend_from_slice(&0u32.to_le_bytes());
    strh.extend_from_slice(&0u16.to_le_bytes());
    strh.extend_from_slice(&0u16.to_le_bytes());
    for value in [0u32, 1, 1, 0, 1, frame_len as u32, u32::MAX, 0] {
        strh.extend_from_slice(&value.to_le_bytes());
    }
    for value in [0i16, 0, 32, 32] {
        strh.extend_from_slice(&value.to_le_bytes());
    }
    let mut strf = Vec::new();
    strf.extend_from_slice(&40u32.to_le_bytes());
    strf.extend_from_slice(&32i32.to_le_bytes());
    strf.extend_from_slice(&32i32.to_le_bytes());
    strf.extend_from_slice(&1u16.to_le_bytes());
    strf.extend_from_slice(&32u16.to_le_bytes());
    strf.extend_from_slice(&0u32.to_le_bytes());
    strf.extend_from_slice(&(frame_len as u32).to_le_bytes());
    strf.extend_from_slice(&0i32.to_le_bytes());
    strf.extend_from_slice(&0i32.to_le_bytes());
    strf.extend_from_slice(&0u32.to_le_bytes());
    strf.extend_from_slice(&0u32.to_le_bytes());
    let stream = riff_list(
        b"strl",
        &[riff_chunk(b"strh", &strh), riff_chunk(b"strf", &strf)].concat(),
    );
    let hdrl = riff_list(b"hdrl", &[riff_chunk(b"avih", &avih), stream].concat());
    let movi = riff_list(b"movi", &riff_chunk(b"00db", &vec![0; frame_len]));
    riff_chunk(b"RIFF", &[b"AVI ".as_slice(), &hdrl, &movi].concat())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::access::{ModelAccessRecord, MODEL_ACCESS_SCHEMA_VERSION};

    const MOCK_BIND_ADDR: &str = "127.0.0.1:0";
    const MOCK_BASE_URL_TEMPLATE: &str = "http://{addr}";
    use crate::model::capability_contract::ModelCapabilityContract;
    use crate::model::registry::{ModelCapabilities, ModelProfile, ProfileKind};
    use crate::model::tier::{ModelTier, TierCaps};
    use crate::model::wire::WireApi;
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex};
    use tokio::io::AsyncWriteExt;

    fn profile() -> ModelProfile {
        ModelProfile {
            id: "probe-profile".into(),
            label: "Probe".into(),
            provider: "custom".into(),
            base_url: String::new(),
            api_key: String::new(),
            api_key_env: String::new(),
            model: "deepseek-v4-pro".into(),
            kind: ProfileKind::Custom,
            builtin: false,
            temperature: 0.0,
            max_tokens: 1,
            tier: ModelTier::Balanced,
            tier_caps: TierCaps::default(),
            tier_caps_declared: false,
            wire_api: WireApi::Chat,
            capabilities: ModelCapabilities {
                declared: true,
                text: true,
                image_input: true,
                ..Default::default()
            },
            capability: ModelCapabilityContract {
                context: crate::model::capability_contract::ContextCapability {
                    default_tokens: 4096,
                    max_tokens: 4096,
                    max_output_tokens: 32,
                    ..Default::default()
                },
                ..Default::default()
            },
            deprecated: None,
        }
    }

    fn access() -> ModelAccessRecord {
        ModelAccessRecord {
            schema_version: MODEL_ACCESS_SCHEMA_VERSION,
            revision: "provider:2026-11-08".into(),
            quantization: "provider-managed".into(),
            probe_ttl_secs: 3600,
            ..Default::default()
        }
    }

    #[derive(Clone)]
    struct Reply {
        status: u16,
        content_type: &'static str,
        body: String,
    }

    struct ScriptedServer {
        base: String,
        requests: Arc<Mutex<Vec<String>>>,
        task: tokio::task::JoinHandle<()>,
    }

    impl ScriptedServer {
        async fn start(replies: Vec<Reply>) -> Self {
            let listener = tokio::net::TcpListener::bind(MOCK_BIND_ADDR).await.unwrap();
            let addr = listener.local_addr().unwrap();
            let replies = Arc::new(Mutex::new(replies));
            let requests = Arc::new(Mutex::new(Vec::new()));
            let server_replies = replies.clone();
            let server_requests = requests.clone();
            let task = tokio::spawn(async move {
                loop {
                    let Ok((mut socket, _)) = listener.accept().await else {
                        break;
                    };
                    let request = crate::tests::mock_http::read_request_full(&mut socket).await;
                    if request.is_empty() {
                        continue;
                    }
                    server_requests
                        .lock()
                        .unwrap()
                        .push(String::from_utf8_lossy(&request).into_owned());
                    let reply = {
                        let mut replies = server_replies.lock().unwrap();
                        if replies.is_empty() {
                            None
                        } else {
                            Some(replies.remove(0))
                        }
                    };
                    let Some(reply) = reply else { break };
                    let head = format!(
                        "HTTP/1.1 {} OK\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        reply.status,
                        reply.content_type,
                        reply.body.len(),
                    );
                    let _ = socket.write_all(head.as_bytes()).await;
                    let _ = socket.write_all(reply.body.as_bytes()).await;
                    let _ = socket.flush().await;
                }
            });
            Self {
                base: MOCK_BASE_URL_TEMPLATE.replace("{addr}", &addr.to_string()),
                requests,
                task,
            }
        }

        fn hits(&self) -> usize {
            self.requests.lock().unwrap().len()
        }
        fn requests(&self) -> Vec<String> {
            self.requests.lock().unwrap().clone()
        }
    }

    impl Drop for ScriptedServer {
        fn drop(&mut self) {
            self.task.abort();
        }
    }

    fn sse() -> String {
        concat!(
            "data: {\"model\":\"router-m\",\"choices\":[{\"delta\":{\"content\":\"o\"},\"finish_reason\":null}]}\n\n",
            "data: {\"model\":\"router-m\",\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}],\"usage\":{\"prompt_tokens\":4,\"completion_tokens\":1,\"total_tokens\":5}}\n\n",
            "data: [DONE]\n\n"
        ).into()
    }

    fn reply(status: u16, body: &str) -> Reply {
        Reply {
            status,
            content_type: "application/json",
            body: body.into(),
        }
    }

    fn stream_reply() -> Reply {
        Reply {
            status: 200,
            content_type: "text/event-stream",
            body: sse(),
        }
    }

    fn params(profile: &ModelProfile, access: &ModelAccessRecord) -> Value {
        json!({ "profile": profile, "access": access, "apiKey": "sk-probe-secret" })
    }

    /// 让 egress_guard 读本线程独占的空策略目录，避免并行用例临时把
    /// `MARGUERITE_DATA_DIR` 指向 `blockAllNetwork=true` 的策略时，本用例
    /// 还没发请求就被失败关闭拦下（表现为 server.hits()==0）。
    struct EgressIsolation {
        dir: PathBuf,
        previous: Option<PathBuf>,
    }

    impl EgressIsolation {
        fn new() -> Self {
            let dir = crate::tests::test_serialization::unique_temp_path("model-access-egress");
            std::fs::create_dir_all(&dir).expect("创建隔离策略目录");
            let previous = crate::sandbox::policy_store::egress_guard::set_data_dir_for_test(Some(
                dir.clone(),
            ));
            Self { dir, previous }
        }
    }

    impl Drop for EgressIsolation {
        fn drop(&mut self) {
            crate::sandbox::policy_store::egress_guard::set_data_dir_for_test(self.previous.take());
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    #[tokio::test]
    async fn text_auth_failure_stops_all_paid_probes_and_redacts_secret() {
        let _egress = EgressIsolation::new();
        let server = ScriptedServer::start(vec![reply(
            401,
            r#"{"error":{"code":"bad_key","message":"sk-probe-secret denied"}}"#,
        )])
        .await;
        let mut p = profile();
        p.base_url = server.base.clone();
        let mut a = access();
        a.probe_candidates.insert("tool_calls".into());
        let result = model_access_probe(&params(&p, &a)).await;
        assert_eq!(result["ok"], true);
        assert_eq!(result["connected"], false);
        assert_eq!(
            server.hits(),
            1,
            "文本失败后不得继续探测：{:?}",
            server.requests()
        );
        let report = &result["report"];
        assert_eq!(report["text"]["failure"], "auth_or_quota");
        assert_eq!(report["capabilities"]["image_input"]["state"], "unverified");
        assert_eq!(report["capabilities"]["image_input"]["failure"], "skipped");
        assert_eq!(report["capabilities"]["tool_calls"]["state"], "unverified");
        assert!(!result.to_string().contains("sk-probe-secret"));
    }

    #[tokio::test]
    async fn gateway_failure_is_unverified_not_unsupported() {
        let _egress = EgressIsolation::new();
        let server = ScriptedServer::start(vec![
            stream_reply(),
            reply(502, r#"{"error":"bad gateway"}"#),
        ])
        .await;
        let mut p = profile();
        p.base_url = server.base.clone();
        let a = access();
        let result = model_access_probe(&params(&p, &a)).await;
        assert_eq!(server.hits(), 2);
        assert_eq!(result["report"]["text"]["state"], "supported");
        // 实际模型挂在 report 顶层（`ModelProbeReport.actual_model`，前端
        // `ModelAccessEditor.vue` 读的就是 `probe.actual_model`），不在 text 观测里。
        assert_eq!(result["report"]["actual_model"], "router-m");
        assert_eq!(result["report"]["routed_to_other_model"], true);
        assert_eq!(result["report"]["text"]["usage"]["total_tokens"], 5);
        assert_eq!(result["report"]["text"]["finish_reason"], "stop");
        assert!(result["report"]["text"]["first_token_ms"].is_number());
        assert_eq!(
            result["report"]["capabilities"]["image_input"]["state"],
            "unverified"
        );
        assert_eq!(
            result["report"]["capabilities"]["image_input"]["failure"],
            "network_or_gateway"
        );
    }

    #[tokio::test]
    async fn only_declared_candidates_run_and_tool_result_is_checked() {
        let _egress = EgressIsolation::new();
        let tool = r#"{"model":"m","choices":[{"message":{"content":null,"tool_calls":[{"id":"c1","function":{"name":"probe_noop","arguments":"{}"}}]},"finish_reason":"tool_calls"}],"usage":{"prompt_tokens":3,"completion_tokens":1,"total_tokens":4}}"#;
        let server = ScriptedServer::start(vec![stream_reply(), reply(200, tool)]).await;
        let mut p = profile();
        p.base_url = server.base.clone();
        p.capabilities.image_input = false;
        let mut a = access();
        a.probe_candidates.insert("tool_calls".into());
        let result = model_access_probe(&params(&p, &a)).await;
        assert_eq!(server.hits(), 2, "未声明候选不得发请求");
        assert_eq!(
            result["report"]["capabilities"]["tool_calls"]["state"],
            "supported"
        );
        let requests = server.requests();
        assert!(requests[0].contains("/chat/completions"));
        assert!(requests[1].contains("probe_noop"));
        assert!(result["report"]["capabilities"]
            .get("image_input")
            .is_none());
    }

    #[tokio::test]
    async fn thinking_uses_declared_mapping_not_model_name() {
        let _egress = EgressIsolation::new();
        let server = ScriptedServer::start(vec![
            stream_reply(),
            reply(
                200,
                r#"{"model":"m","choices":[{"message":{"content":"o"},"finish_reason":"stop"}]}"#,
            ),
        ])
        .await;
        let mut p = profile();
        p.base_url = server.base.clone();
        p.capabilities.image_input = false;
        p.capability.thinking.protocol =
            crate::model::capability_contract::ThinkingProtocol::ReasoningEffort;
        p.capability.thinking.efforts.insert(
            "normal".into(),
            crate::model::capability_contract::ThinkingEffortMapping {
                effort: Some("low".into()),
                budget_tokens: None,
            },
        );
        let mut a = access();
        a.probe_candidates.insert("thinking".into());
        let result = model_access_probe(&params(&p, &a)).await;
        assert_eq!(server.hits(), 2);
        assert!(server.requests()[1].contains("reasoning_effort"));
        assert!(server.requests()[1].contains("low"));
        assert_eq!(
            result["report"]["capabilities"]["thinking.normal"]["state"],
            "supported"
        );
        assert_eq!(
            result["report"]["capabilities"]["thinking.normal"]["accepted_value"],
            "low"
        );
    }

    #[test]
    fn minimal_samples_have_exact_dimensions_and_duration() {
        let png = minimal_png_32();
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(u32::from_be_bytes(png[16..20].try_into().unwrap()), 32);
        assert_eq!(u32::from_be_bytes(png[20..24].try_into().unwrap()), 32);
        let wav = minimal_wav_1s();
        assert_eq!(&wav[..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(u16::from_le_bytes(wav[22..24].try_into().unwrap()), 1);
        assert_eq!(u32::from_le_bytes(wav[24..28].try_into().unwrap()), 8000);
        assert_eq!(u16::from_le_bytes(wav[34..36].try_into().unwrap()), 16);
        assert_eq!(u32::from_le_bytes(wav[40..44].try_into().unwrap()), 16_000);
        assert_eq!(wav.len(), 16_044);
    }
}
