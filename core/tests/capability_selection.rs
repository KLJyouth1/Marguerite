//! 真实 `chat.send` 的能力选择回归：装配 MCP 之后，本轮确实产生了可解释的选择。
//!
//! # 原断言错在哪（供事后复核，不是辩解）
//!
//! 原用例要求网关发出 `capability.selection` 事件，并断言六样东西：
//! `cost.{tier,basis,execution}`、`hit_rate_basis`、`task_receipt`、
//! `excluded[].selected_instead`、`knowledge` 能力族、`kb:kb_search`。
//! 复核证据：
//!
//! - 全仓 grep `capability[._]selection` 只命中本测试与设计稿，生产代码**没有发布点**；
//! - `prompt_schema_estimate` / `hit_rate_basis` / `selected_instead` /
//!   `task_receipt` / `tool_execution_only` 在全仓**零命中**；
//! - `CapabilityKind` 只有 Skill/Tool/Mcp/Expert，**没有 `knowledge`**；
//!   路由也没有 `kb:` 候选（MCP 工具以 `tool:<name>` 进入候选）。
//!
//! 这些字段与能力族既没实现、设计稿也没定义，是测试单方面发明的规格。
//! 为让测试变绿而在生产代码里补这些字段，等于让实现迁就测试。
//!
//! # 现在验什么（只用生产代码真实存在的语义）
//!
//! 1. MCP 服务确实被接入（mock 收到过 POST）——装配失败要能与“没选择”区分开；
//! 2. 本轮 `route_mixed` 确实留下了决策（`CapabilityRouter::activation`）；
//! 3. 选中项非空、每项都有非空 `reason`，且已接入的 `kb_lookup` 在选中集合里；
//! 4. 排除项与选中项不重叠，排除理由非空。
//!
//! 依据均为 [`RouteDecision`] 现成的 `selected` / `excluded` 字段。

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use marguerite_core::agent::sparse_activation::CapabilityRouter;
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
        let Ok(Ok(read)) =
            tokio::time::timeout(Duration::from_millis(100), socket.read(&mut chunk)).await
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

/// `posts` 只统计非 GET 请求：MCP 客户端真正做 initialize / tools/list 时才会增加，
/// 用于把「装配失败」与「选择未发生」区分开。
async fn mock_mcp(posts: Arc<AtomicUsize>) -> (String, JoinHandle<()>) {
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
            posts.fetch_add(1, Ordering::SeqCst);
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
async fn real_chat_send_selects_explainably_after_mcp_is_assembled() {
    let root = temp_root();
    std::fs::create_dir_all(&root).unwrap();
    let (llm_url, llm) = mock_llm().await;
    let mcp_posts = Arc::new(AtomicUsize::new(0));
    let (mcp_url, mcp) = mock_mcp(mcp_posts.clone()).await;
    let bus = Arc::new(EventBus::default());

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
        // 该用例的 KB 服务是纯 HTTP mock：无数据库 DSN，也不注入宿主密钥。
        dsn: None,
        secret_env: Vec::new(),
        bearer_token_env: None,
        bearer_token_ref: None,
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
    let message = "用 kb_lookup 查询项目知识库中的 Rust 资料";
    // 订阅必须先于 send：`chat.send` 只登记后台回合就返回，终态可能在它返回前后
    // 任意时刻发布；先订阅才不会漏掉 Done/Error。
    let mut rx = bus.subscribe("**");
    send(
        &ctx,
        &json!({
            "sessionKey": session,
            "message": message
        }),
    )
    .await
    .expect("chat.send must accept the selection turn");

    // 等本轮真正收口再读观测点：回合还在后台跑时关掉 mock，会把「装配/选择还没
    // 发生」误判成「装配失败」，这正是先前 0 次 POST 的来源。
    let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
    let terminal = loop {
        match tokio::time::timeout_at(deadline, rx.recv()).await {
            Ok(Some(event)) => {
                if matches!(event.r#type, EventType::Done | EventType::Error) {
                    break Some(event);
                }
            }
            Ok(None) | Err(_) => break None,
        }
    };
    match terminal {
        None => {
            panic!("30s 内未收到本轮终态（Done/Error）：后台回合仍在运行或事件未桥接到 ctx.bus")
        }
        Some(event) if event.r#type == EventType::Error => {
            panic!("回合以 Error 终态结束（不是选择问题）：{}", event.payload)
        }
        Some(_) => {}
    }

    let posts = mcp_posts.load(Ordering::SeqCst);
    llm.abort();
    mcp.abort();
    let _ = std::fs::remove_dir_all(&root);

    // 1) 先证明装配成功：mock 一次 POST 都没收到，就不是“选择没发生”，而是根本没接上。
    assert!(
        posts > 0,
        "MCP 未接入：mock 收到 0 次 POST，后续选择断言无从谈起（装配失败，不是选择失败）"
    );

    // 2) 再看本轮是否真的留下了路由决策（生产侧 `route_mixed` 的只读出口）。
    let activation = CapabilityRouter::global()
        .activation(&session, message)
        .unwrap_or_else(|| {
            panic!("本轮未产生能力选择决策：会话 {session} 没有 route_mixed 结果（选择未发生）")
        });
    let decision = activation.decision;

    // 决策完整性不变量：归属、计数核算、token 预算、评分有限性、选中 id 唯一。
    assert_eq!(
        decision.session, session,
        "路由决策必须归属本轮会话，不能串到别的 session"
    );
    assert!(
        decision.candidate_count >= decision.selected.len() + decision.excluded.len(),
        "候选总数 {} 小于选中 {} + 排除 {} 之和，计数核算不自洽",
        decision.candidate_count,
        decision.selected.len(),
        decision.excluded.len()
    );
    assert!(
        decision.selected_tokens <= decision.available_tokens,
        "选中 token {} 超过可用预算 {}，预算不变量被破坏",
        decision.selected_tokens,
        decision.available_tokens
    );
    assert!(
        decision
            .selected
            .iter()
            .all(|i| i.score.is_finite() && i.relevance.is_finite()),
        "选中项评分/相关度必须是有限实数：{:?}",
        decision.selected
    );
    {
        let mut ids: Vec<&str> = decision.selected.iter().map(|i| i.id.as_str()).collect();
        let before = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), before, "选中集合出现重复 id，决策自相矛盾");
    }

    // 3) 选中项：非空、有理由、且已接入的 kb_lookup 在其中。
    assert!(
        !decision.selected.is_empty(),
        "选中集合为空，但目录里至少有 MCP 工具与核心工具：{decision:?}"
    );
    for item in &decision.selected {
        assert!(
            !item.reason.trim().is_empty(),
            "选中项 {} 没有理由，无法解释本轮为什么选它",
            item.id
        );
    }
    // MCP 工具以 `tool:<name>` 进入候选（路由没有 `mcp:` 前缀的候选构造）。
    let kb = decision
        .selected
        .iter()
        .find(|item| item.id.ends_with(":kb_lookup"))
        .unwrap_or_else(|| {
            panic!(
                "MCP 已接入（POST 次数 {posts}），但 kb_lookup 未进入选中集合：{:?}",
                decision
                    .selected
                    .iter()
                    .map(|item| item.id.as_str())
                    .collect::<Vec<_>>()
            )
        });
    assert!(
        !kb.reason.trim().is_empty(),
        "kb_lookup 被选中但没有理由：{kb:?}"
    );

    // 4) 排除项：与选中项不重叠，且每项都有非空理由（真实取值 low_relevance / top_k_cut）。
    assert!(
        !decision.excluded.is_empty(),
        "本轮没有排除任何候选：候选数 {}、选中 {}，目录远大于 top_k，理应存在排除项",
        decision.candidate_count,
        decision.selected.len()
    );
    for item in &decision.excluded {
        assert!(
            !item.reason.trim().is_empty(),
            "排除项 {} 没有理由，无法解释为什么没选它",
            item.id
        );
        assert!(
            !decision.selected.iter().any(|chosen| chosen.id == item.id),
            "能力 {} 同时出现在选中与排除集合，决策自相矛盾",
            item.id
        );
    }
}
