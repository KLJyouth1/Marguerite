use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use marguerite_core::events::{EventBus, EventType};
use marguerite_core::gateway::chat::send;
use marguerite_core::gateway::methods::GatewayContext;
use marguerite_core::persistence::config::{Config, McpServerConfig};
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::task::JoinHandle;

async fn read_request(socket: &mut tokio::net::TcpStream) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut chunk = [0u8; 4096];
    for _ in 0..16 {
        let Ok(Ok(read)) = tokio::time::timeout(
            Duration::from_millis(100),
            socket.read(&mut chunk),
        )
        .await
        else {
            break;
        };
        if read == 0 {
            break;
        }
        bytes.extend_from_slice(&chunk[..read]);
        if let Some(split) = bytes.windows(4).position(|w| w == b"\r\n\r\n") {
            let header = String::from_utf8_lossy(&bytes[..split + 4]);
            let content_length = header
                .lines()
                .find_map(|line| {
                    let (name, value) = line.split_once(':')?;
                    name.eq_ignore_ascii_case("content-length")
                        .then(|| value.trim().parse::<usize>().ok())?
                })
                .unwrap_or(0);
            if bytes.len() >= split + 4 + content_length {
                break;
            }
        }
    }
    bytes
}

async fn write_json(socket: &mut tokio::net::TcpStream, body: &Value) {
    let body = body.to_string();
    let header = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = socket.write_all(header.as_bytes()).await;
    let _ = socket.write_all(body.as_bytes()).await;
    let _ = socket.flush().await;
}

async fn mock_llm() -> (String, JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind mock LLM");
    let addr = listener.local_addr().expect("mock LLM addr");
    let task = tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                break;
            };
            let _ = read_request(&mut socket).await;
            write_json(
                &mut socket,
                &json!({
                    "choices": [{"message": {"content": "已完成资料查阅。"}, "finish_reason": "stop"}],
                    "usage": {"prompt_tokens": 8, "completion_tokens": 2, "total_tokens": 10}
                }),
            )
            .await;
        }
    });
    (format!("http://{addr}"), task)
}

async fn mock_mcp() -> (String, JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind mock MCP");
    let addr = listener.local_addr().expect("mock MCP addr");
    let task = tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                break;
            };
            let request = read_request(&mut socket).await;
            if request.starts_with(b"GET ") {
                let _ = socket
                    .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                    .await;
                continue;
            }
            write_json(
                &mut socket,
                &json!({
                    "jsonrpc": "2.0",
                    "id": 1,
                    "result": {
                        "tools": [{
                            "name": "kb_lookup",
                            "description": "kb_lookup：查询项目知识库与 Rust 资料",
                            "input_schema": {"type": "object", "properties": {}}
                        }]
                    }
                }),
            )
            .await;
        }
    });
    (format!("http://{addr}"), task)
}

fn temp_root() -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    std::env::temp_dir().join(format!(
        "marguerite-capability-selection-{}-{nanos}",
        std::process::id()
    ))
}

#[tokio::test]
async fn real_chat_send_emits_explainable_mcp_and_kb_selection() {
    let root = temp_root();
    std::fs::create_dir_all(&root).unwrap();
    let (llm_url, llm) = mock_llm().await;
    let (mcp_url, mcp) = mock_mcp().await;
    let bus = Arc::new(EventBus::default());
    let mut rx = bus.subscribe("**");

    let mut config = Config::default();
    config.model.provider = "custom".to_string();
    config.model.model_name = "selection-test-model".to_string();
    config.model.api_key = "selection-test-key".to_string();
    config.model.base_url = llm_url;
    config.model.timeout_secs = 15;
    config.plan.auto_decompose = false;
    config.mcp.servers.push(McpServerConfig {
        name: "selection-kb-server".to_string(),
        command: String::new(),
        args: Vec::new(),
        env: Default::default(),
        url: Some(mcp_url),
        enabled: true,
    });
    Config::set_config_dir_override(root.clone());
    config.save().expect("save isolated selection config");
    let ctx = GatewayContext {
        config,
        token: "selection-test-token".to_string(),
        started_at: std::time::Instant::now(),
        bus: bus.clone(),
    };
    let session = format!("selection-{}", uuid::Uuid::new_v4());
    send(
        &ctx,
        &json!({
            "sessionKey": session,
            "message": "用 kb_lookup 查询项目知识库中的 Rust 资料"
        }),
    )
    .await
    .expect("chat.send must accept the selection turn");

    let mut selection = None;
    let mut terminal = false;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
    while !terminal && tokio::time::Instant::now() < deadline {
        let Ok(event) = tokio::time::timeout_at(deadline, rx.recv()).await else {
            break;
        };
        let Some(event) = event else {
            break;
        };
        if event.r#type == EventType::Status
            && event.payload["kind"] == "capability.selection"
        {
            selection = Some(event.payload);
        }
        terminal = matches!(event.r#type, EventType::Done | EventType::Error);
    }

    llm.abort();
    mcp.abort();
    let _ = std::fs::remove_dir_all(&root);

    let selection = selection.expect("真实 chat.send 必须产生 capability.selection 事件");
    let selected = selection["selected"].as_array().expect("selected array");
    let excluded = selection["excluded"].as_array().expect("excluded array");
    assert!(!selected.is_empty(), "必须有选中能力：{selection}");
    assert!(!excluded.is_empty(), "必须有排除能力及理由：{selection}");

    let kb = selected
        .iter()
        .find(|item| item["id"] == "kb:kb_search")
        .expect("KB 必须进入同一候选决策");
    assert_eq!(kb["kind"], "knowledge");
    let mcp = selected
        .iter()
        .find(|item| item["id"] == "mcp:kb_lookup")
        .expect("真实 MCP 工具必须进入同一候选决策");
    assert_eq!(mcp["kind"], "mcp");

    for item in selected.iter().chain(excluded.iter()) {
        assert!(item["reason"].is_string(), "候选必须有理由：{item}");
        assert!(item["cost"]["tier"].is_string(), "候选必须有成本档位：{item}");
        assert_eq!(item["cost"]["basis"], "prompt_schema_estimate");
        assert_eq!(item["cost"]["execution"], "unknown");
    }
    assert!(
        excluded.iter().any(|item| item["selected_instead"].is_string()),
        "排除项必须指出选择了谁作为替代：{selection}"
    );
    assert_eq!(selection["hit_rate_basis"], "tool_execution_only");
    assert_eq!(selection["task_receipt"]["used"], false);
}
