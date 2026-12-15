use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio::net::TcpStream;
use tokio::process::{Child, Command};
use tokio_tungstenite::{connect_async, tungstenite::Message, MaybeTlsStream, WebSocketStream};

const CHILD_ENV: &str = "MGT_PROCESS_TURN_RESUME_CHILD";

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

struct ChildGuard(Option<Child>);

impl ChildGuard {
    async fn stop(mut self) {
        if let Some(child) = self.0.as_mut() {
            let _ = child.kill().await;
            let _ = child.wait().await;
        }
        self.0 = None;
    }
}

impl Drop for ChildGuard {
    fn drop(&mut self) {
        if let Some(child) = self.0.as_mut() {
            let _ = child.start_kill();
        }
    }
}

fn spawn_gateway(root: &Path, port: u16, provider_url: &str, log_name: &str) -> ChildGuard {
    let log = std::fs::File::create(root.join(log_name)).expect("create gateway log");
    let log_err = log.try_clone().expect("clone gateway log");
    let child = Command::new(std::env::current_exe().expect("current test executable"))
        .args(["--exact", "process_turn_resume_child", "--nocapture"])
        .env(CHILD_ENV, "1")
        .env("MGT_PROCESS_PORT", port.to_string())
        .env("MGT_PROVIDER_URL", provider_url)
        .env("MARGUERITE_CONFIG_DIR", root.join("config"))
        .env("MARGUERITE_DATA_DIR", root.join("data"))
        .env(
            "MARGUERITE_TURN_CHECKPOINT_DB",
            root.join("turn-checkpoints.db"),
        )
        .env("MARGUERITE_NETWORK_RECOVERY_BASE_MS", "200")
        .env("MARGUERITE_NETWORK_RECOVERY_MAX_DELAY_MS", "400")
        .env("MARGUERITE_NETWORK_RECOVERY_MAX_WAIT_MS", "10000")
        .env("MARGUERITE_PYENGINE_SRC", root.join("no-python-sidecar"))
        .stdout(Stdio::from(log))
        .stderr(Stdio::from(log_err))
        .spawn()
        .expect("spawn gateway process");
    ChildGuard(Some(child))
}

fn spawn_gateway_default_policy(
    root: &Path,
    port: u16,
    provider_url: &str,
    log_name: &str,
) -> ChildGuard {
    let log = std::fs::File::create(root.join(log_name)).expect("create gateway log");
    let log_err = log.try_clone().expect("clone gateway log");
    let child = Command::new(std::env::current_exe().expect("current test executable"))
        .args(["--exact", "process_turn_resume_child", "--nocapture"])
        .env(CHILD_ENV, "1")
        .env("MGT_PROCESS_PORT", port.to_string())
        .env("MGT_PROVIDER_URL", provider_url)
        .env("MARGUERITE_CONFIG_DIR", root.join("config"))
        .env("MARGUERITE_DATA_DIR", root.join("data"))
        .env(
            "MARGUERITE_TURN_CHECKPOINT_DB",
            root.join("turn-checkpoints.db"),
        )
        .env("MARGUERITE_PYENGINE_SRC", root.join("no-python-sidecar"))
        .stdout(Stdio::from(log))
        .stderr(Stdio::from(log_err))
        .spawn()
        .expect("spawn gateway with default 8-attempt/120-second recovery policy");
    ChildGuard(Some(child))
}

async fn wait_health(port: u16) {
    let client = reqwest::Client::new();
    for _ in 0..200 {
        if let Ok(response) = client
            .get(format!("http://127.0.0.1:{port}/api/health"))
            .send()
            .await
        {
            if response.status().is_success() {
                return;
            }
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("gateway {port} did not become healthy");
}

async fn recv_json(ws: &mut Ws) -> Value {
    loop {
        let frame = ws
            .next()
            .await
            .expect("websocket closed")
            .expect("websocket error");
        match frame {
            Message::Text(text) => {
                return serde_json::from_str(text.as_str()).expect("JSON websocket frame")
            }
            Message::Ping(payload) => {
                ws.send(Message::Pong(payload)).await.expect("pong");
            }
            Message::Close(_) => panic!("websocket closed by gateway"),
            _ => {}
        }
    }
}

async fn call(ws: &mut Ws, id: &str, method: &str, params: Value) -> Value {
    ws.send(Message::Text(
        json!({"type":"req","id":id,"method":method,"params":params}).to_string(),
    ))
    .await
    .expect("send RPC request");
    loop {
        let frame = recv_json(ws).await;
        if frame.get("type").and_then(Value::as_str) == Some("res")
            && frame.get("id").and_then(Value::as_str) == Some(id)
        {
            return frame;
        }
    }
}

async fn connect_rpc(port: u16, token: &str) -> Ws {
    let (mut ws, _) = connect_async(format!("ws://127.0.0.1:{port}/ws"))
        .await
        .expect("connect websocket");
    let challenge = recv_json(&mut ws).await;
    assert_eq!(
        challenge.get("event").and_then(Value::as_str),
        Some("connect.challenge")
    );
    let hello = call(
        &mut ws,
        "connect-1",
        "connect",
        json!({"minProtocol":3,"maxProtocol":3,"auth":{"token":token}}),
    )
    .await;
    assert_eq!(
        hello.get("ok").and_then(Value::as_bool),
        Some(true),
        "{hello}"
    );
    ws
}

async fn wait_event(ws: &mut Ws, predicate: impl Fn(&Value) -> bool) -> Value {
    tokio::time::timeout(Duration::from_secs(15), async {
        loop {
            let frame = recv_json(ws).await;
            if predicate(&frame) {
                return frame;
            }
        }
    })
    .await
    .expect("event wait timed out")
}

fn checkpoint_row(db: &Path, session: &str) -> (String, String, u32) {
    let conn = rusqlite::Connection::open(db).expect("open checkpoint db");
    conn.query_row(
        "SELECT status, messages_json, round FROM turn_checkpoints WHERE session_id = ?1",
        rusqlite::params![session],
        |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, u32>(2)?,
            ))
        },
    )
    .expect("checkpoint row must survive process restart")
}

#[tokio::test]
async fn process_turn_resume_child() {
    if std::env::var(CHILD_ENV).ok().as_deref() != Some("1") {
        return;
    }
    let port = std::env::var("MGT_PROCESS_PORT")
        .expect("child port")
        .parse::<u16>()
        .expect("numeric child port");
    let provider_url = std::env::var("MGT_PROVIDER_URL").expect("child provider URL");
    let mut config = marguerite_core::persistence::config::Config::default();
    config.model.provider = "deepseek".into();
    config.model.model_name = "process-resume-fake-provider".into();
    config.model.api_key = "not-a-real-secret".into();
    config.model.base_url = provider_url;
    config.model.timeout_secs = 2;
    let state = Arc::new(
        marguerite_core::gateway::server::GatewayState::new(config, None)
            .expect("create gateway state"),
    );
    marguerite_core::gateway::server::run(state, port)
        .await
        .expect("gateway child runs until killed");
}

#[tokio::test]
async fn process_restart_preserves_checkpoint_and_real_chat_retry_finishes_turn() {
    let root = std::env::var_os("MGT_PROCESS_EVIDENCE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::temp_dir().join(format!(
                "mgt-process-turn-resume-{}-{}",
                std::process::id(),
                marguerite_core::agent::task_checkpoint::now_ms()
            ))
        });
    std::fs::create_dir_all(&root).expect("create process evidence dir");
    let reservation = std::net::TcpListener::bind("127.0.0.1:0").expect("reserve gateway port");
    let gateway_port = reservation.local_addr().unwrap().port();
    drop(reservation);
    let provider_reservation = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("reserve provider port");
    let provider_addr = provider_reservation.local_addr().unwrap();
    drop(provider_reservation);
    let provider_url = format!("http://{provider_addr}");
    let session = format!("agent:main:webchat:process-resume-{}", std::process::id());

    let first = spawn_gateway(&root, gateway_port, &provider_url, "gateway-first.log");
    wait_health(gateway_port).await;
    let token = std::fs::read_to_string(root.join("data/gateway-token"))
        .expect("read isolated gateway token")
        .trim()
        .to_string();
    let mut first_rpc = connect_rpc(gateway_port, &token).await;
    let sent = call(
        &mut first_rpc,
        "send-1",
        "chat.send",
        json!({
            "sessionKey": session,
            "message": "process-resume-context",
            "clientRequestId": "process-resume-request-1",
            "clientMessageId": "process-resume-message-1"
        }),
    )
    .await;
    assert_eq!(
        sent.get("ok").and_then(Value::as_bool),
        Some(true),
        "{sent}"
    );
    let waiting = wait_event(&mut first_rpc, |frame| {
        frame.get("event").and_then(Value::as_str) == Some("session.event.status")
            && frame.pointer("/payload/kind").and_then(Value::as_str) == Some("retry_scheduled")
            && frame.pointer("/payload/phase").and_then(Value::as_str) == Some("waiting_network")
    })
    .await;
    println!(
        "PROCESS_WAITING_NETWORK={}",
        waiting.pointer("/payload/waiting_at_ms").unwrap()
    );
    first.stop().await; // 等价于工作台在断网等待中被强制关闭。
    let (status, messages, _) = checkpoint_row(&root.join("turn-checkpoints.db"), &session);
    assert_eq!(status, "running");
    assert!(messages.contains("process-resume-context"), "{messages}");
    println!("PROCESS_KILLED_CHECKPOINT_STATUS={status} MESSAGES={messages}");

    // 网络在第二进程启动前恢复：同一端口现在真正开始监听。
    let provider = tokio::spawn(async move {
        let listener = tokio::net::TcpListener::bind(provider_addr)
            .await
            .expect("start recovered provider");
        println!(
            "PROCESS_PROVIDER_LISTENING={}",
            marguerite_core::agent::task_checkpoint::now_ms()
        );
        loop {
            let (mut socket, _) = listener.accept().await.expect("accept provider request");
            tokio::spawn(async move {
                use tokio::io::{AsyncReadExt, AsyncWriteExt};
                let mut buf = [0u8; 16384];
                let read = socket.read(&mut buf).await.expect("read provider request");
                let request = String::from_utf8_lossy(&buf[..read]);
                if request.starts_with("HEAD ") {
                    socket
                        .write_all(
                            b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                        )
                        .await
                        .expect("HEAD response");
                    return;
                }
                assert!(
                    request.starts_with("POST /v1/chat/completions "),
                    "{request}"
                );
                let body = concat!(
                    "data: {\"choices\":[{\"delta\":{\"content\":\"process-resume-success\"},\"finish_reason\":null}]}\n\n",
                    "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
                    "data: [DONE]\n\n"
                );
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                socket
                    .write_all(response.as_bytes())
                    .await
                    .expect("SSE response");
            });
        }
    });

    let second = spawn_gateway(&root, gateway_port, &provider_url, "gateway-second.log");
    wait_health(gateway_port).await;
    let mut second_rpc = connect_rpc(gateway_port, &token).await;
    let listed = call(
        &mut second_rpc,
        "checkpoint-list-1",
        "tasks.checkpoint.list",
        json!({}),
    )
    .await;
    let checkpoints = listed
        .pointer("/payload/turn_checkpoints")
        .and_then(Value::as_array)
        .expect("turn_checkpoints must be exposed after restart");
    let pending = checkpoints
        .iter()
        .find(|cp| cp.get("session").and_then(Value::as_str) == Some(session.as_str()))
        .expect("restarted session must expose a resumable checkpoint");
    assert_eq!(
        pending.get("status").and_then(Value::as_str),
        Some("running")
    );
    assert_eq!(
        pending.get("context_preserved").and_then(Value::as_bool),
        Some(true)
    );
    println!("PROCESS_RESTART_BUTTON_MODEL={pending}");
    if std::env::var("MGT_PROCESS_UI_PAUSE").ok().as_deref() == Some("1") {
        println!("PROCESS_UI_GATEWAY_PORT={gateway_port} PROCESS_UI_SESSION={session}");
        loop {
            tokio::time::sleep(Duration::from_secs(60)).await;
        }
    }

    let retried = call(
        &mut second_rpc,
        "retry-1",
        "chat.retry",
        json!({"sessionKey":session}),
    )
    .await;
    assert_eq!(
        retried.get("ok").and_then(Value::as_bool),
        Some(true),
        "{retried}"
    );
    let retry_started_at = marguerite_core::agent::task_checkpoint::now_ms();
    let done = wait_event(&mut second_rpc, |frame| {
        if frame.get("event").and_then(Value::as_str) != Some("session.event.done") {
            return false;
        }
        ["text_snapshot", "text", "summary"].iter().any(|key| {
            frame
                .pointer(&format!("/payload/{key}"))
                .and_then(Value::as_str)
                .is_some_and(|text| text.contains("process-resume-success"))
        })
    })
    .await;
    println!("PROCESS_RETRY_STARTED_AT={retry_started_at} PROCESS_DONE={done}");
    let (completed, final_messages, _) =
        checkpoint_row(&root.join("turn-checkpoints.db"), &session);
    assert_eq!(completed, "completed");
    assert!(final_messages.contains("process-resume-context"));
    assert!(final_messages.contains("process-resume-success"));
    println!("PROCESS_FINAL_CONTEXT_PRESERVED=true");

    second.stop().await;
    provider.abort();
}

/// 默认预算的真实耗尽路径：始终 500，首轮 + 8 次续跑后必须报 Error，
/// 随后恢复 provider，人工 chat.retry 必须仍可使用同一断点成功。
#[tokio::test]
async fn default_budget_exhaustion_exposes_error_and_manual_retry() {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    let root = std::env::var_os("MGT_EXHAUSTION_EVIDENCE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::temp_dir().join(format!(
                "mgt-budget-exhaustion-{}-{}",
                std::process::id(),
                marguerite_core::agent::task_checkpoint::now_ms()
            ))
        });
    std::fs::create_dir_all(&root).expect("create exhaustion evidence dir");
    let reservation = std::net::TcpListener::bind("127.0.0.1:0").expect("reserve gateway port");
    let gateway_port = reservation.local_addr().unwrap().port();
    drop(reservation);
    let provider_reservation = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("reserve provider port");
    let provider_addr = provider_reservation.local_addr().unwrap();
    drop(provider_reservation);
    let provider_url = format!("http://{provider_addr}");
    let session = format!(
        "agent:main:webchat:budget-exhaustion-{}",
        std::process::id()
    );
    let posts = Arc::new(AtomicUsize::new(0));
    let posts_server = posts.clone();
    let recovered = Arc::new(AtomicBool::new(false));
    let recovered_server = recovered.clone();
    let provider = tokio::spawn(async move {
        let listener = tokio::net::TcpListener::bind(provider_addr)
            .await
            .expect("start always-500 provider");
        loop {
            let (socket, _) = listener.accept().await.expect("accept provider request");
            let posts = posts_server.clone();
            let recovered = recovered_server.clone();
            tokio::spawn(async move {
                use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt};
                let mut reader = tokio::io::BufReader::new(socket);
                loop {
                    let mut headers = String::new();
                    loop {
                        let mut line = String::new();
                        match reader.read_line(&mut line).await {
                            Ok(0) | Err(_) => return,
                            Ok(_) if line == "\r\n" => break,
                            Ok(_) => headers.push_str(&line),
                        }
                    }
                    let content_length = headers
                        .lines()
                        .find_map(|line| {
                            let (name, value) = line.split_once(':')?;
                            name.eq_ignore_ascii_case("content-length")
                                .then(|| value.trim().parse::<usize>().ok())?
                        })
                        .unwrap_or(0);
                    let mut body = vec![0u8; content_length];
                    if reader.read_exact(&mut body).await.is_err() {
                        return;
                    }
                    let request_line = headers.lines().next().unwrap_or("");
                    if request_line.starts_with("HEAD ") {
                        reader
                            .get_mut()
                            .write_all(b"HTTP/1.1 500 Server Error\r\nContent-Length: 0\r\nConnection: keep-alive\r\n\r\n")
                            .await
                            .expect("HEAD response");
                        continue;
                    }
                    let attempt = posts.fetch_add(1, Ordering::SeqCst) + 1;
                    if recovered.load(Ordering::SeqCst) {
                        println!("BUDGET_RECOVERED_POST={attempt}");
                        let body = concat!(
                            "data: {\"choices\":[{\"delta\":{\"content\":\"budget-retry-success\"},\"finish_reason\":null}]}\n\n",
                            "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
                            "data: [DONE]\n\n"
                        );
                        let response = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: keep-alive\r\n\r\n{}",
                            body.len(),
                            body
                        );
                        reader
                            .get_mut()
                            .write_all(response.as_bytes())
                            .await
                            .expect("SSE response");
                    } else {
                        println!("BUDGET_ALWAYS_500_POST={attempt}");
                        let body = r#"{"error":{"message":"upstream exploded"}}"#;
                        let response = format!(
                            "HTTP/1.1 500 Server Error\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: keep-alive\r\n\r\n{}",
                            body.len(),
                            body
                        );
                        reader
                            .get_mut()
                            .write_all(response.as_bytes())
                            .await
                            .expect("500 response");
                    }
                }
            });
        }
    });

    let gateway =
        spawn_gateway_default_policy(&root, gateway_port, &provider_url, "gateway-exhaustion.log");
    wait_health(gateway_port).await;
    let token = std::fs::read_to_string(root.join("data/gateway-token"))
        .expect("read isolated gateway token")
        .trim()
        .to_string();
    let mut rpc = connect_rpc(gateway_port, &token).await;
    if std::env::var("MGT_EXHAUSTION_UI_DRIVER").ok().as_deref() == Some("1") {
        println!("EXHAUSTION_UI_GATEWAY_PORT={gateway_port} EXHAUSTION_UI_SESSION={session}");
        loop {
            tokio::time::sleep(Duration::from_secs(60)).await;
        }
    }
    let sent = call(
        &mut rpc,
        "send-exhaustion",
        "chat.send",
        json!({
            "sessionKey": session,
            "message": "budget-exhaustion-context",
            "clientRequestId": "budget-exhaustion-request",
            "clientMessageId": "budget-exhaustion-message"
        }),
    )
    .await;
    assert_eq!(
        sent.get("ok").and_then(Value::as_bool),
        Some(true),
        "{sent}"
    );

    let started = std::time::Instant::now();
    let (waiting_attempts, final_error) = tokio::time::timeout(Duration::from_secs(150), async {
        let mut waiting = Vec::new();
        loop {
            let frame = recv_json(&mut rpc).await;
            if frame.get("event").and_then(Value::as_str) == Some("session.event.status")
                && frame.pointer("/payload/phase").and_then(Value::as_str)
                    == Some("waiting_network")
            {
                waiting.push((
                    frame
                        .pointer("/payload/attempt")
                        .and_then(Value::as_u64)
                        .unwrap_or(0),
                    frame
                        .pointer("/payload/code")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                ));
                if waiting.len() == 1
                    && std::env::var("MGT_EXHAUSTION_UI_PAUSE").ok().as_deref() == Some("1")
                {
                    println!(
                        "EXHAUSTION_UI_GATEWAY_PORT={gateway_port} EXHAUSTION_UI_SESSION={session}"
                    );
                }
            }
            if frame.get("event").and_then(Value::as_str) == Some("session.event.error") {
                println!("BUDGET_ERROR_FRAME={frame}");
                if frame.pointer("/payload/attempt").and_then(Value::as_u64) == Some(1) {
                    return (waiting, frame);
                }
            }
        }
    })
    .await
    .expect("default budget must terminate with Error, never spin forever");
    println!("BUDGET_WAITING_CODES={waiting_attempts:?}");
    assert_eq!(
        waiting_attempts
            .iter()
            .map(|(attempt, _)| *attempt)
            .collect::<Vec<_>>(),
        vec![1, 2, 3, 4, 5, 6, 7, 8]
    );
    assert_eq!(
        final_error
            .pointer("/payload/attempt")
            .and_then(Value::as_u64),
        Some(1)
    );
    assert_eq!(
        final_error.pointer("/payload/code").and_then(Value::as_str),
        Some("SERVER")
    );
    assert_eq!(
        posts.load(Ordering::SeqCst),
        9,
        "首轮 + 8 次续跑 = 9 次 POST"
    );
    println!(
        "BUDGET_FINAL_STATE=Error BUDGET_WAITING_ATTEMPTS={waiting_attempts:?} BUDGET_POSTS=9 BUDGET_ELAPSED_MS={} BUDGET_ERROR={final_error}",
        started.elapsed().as_millis()
    );

    let listed = call(
        &mut rpc,
        "checkpoint-exhaustion",
        "tasks.checkpoint.list",
        json!({}),
    )
    .await;
    let pending = listed
        .pointer("/payload/turn_checkpoints")
        .and_then(Value::as_array)
        .and_then(|items| {
            items
                .iter()
                .find(|cp| cp.get("session").and_then(Value::as_str) == Some(session.as_str()))
        })
        .cloned()
        .expect("failed turn must retain a manual-resume checkpoint");
    assert_eq!(
        pending.get("status").and_then(Value::as_str),
        Some("running")
    );
    assert_eq!(
        pending.get("resume_method").and_then(Value::as_str),
        Some("chat.retry")
    );
    println!("BUDGET_MANUAL_RETRY_MODEL={pending}");

    // 真机截图模式：保持错误卡与「继续」按钮；非截图模式再恢复 provider 验证人工续跑。
    if std::env::var("MGT_EXHAUSTION_UI_PAUSE").ok().as_deref() == Some("1") {
        println!("EXHAUSTION_UI_GATEWAY_PORT={gateway_port} EXHAUSTION_UI_SESSION={session}");
        loop {
            tokio::time::sleep(Duration::from_secs(60)).await;
        }
    }
    recovered.store(true, Ordering::SeqCst);

    let retried = call(
        &mut rpc,
        "retry-exhaustion",
        "chat.retry",
        json!({"sessionKey":session}),
    )
    .await;
    assert_eq!(
        retried.get("ok").and_then(Value::as_bool),
        Some(true),
        "{retried}"
    );
    let done = wait_event(&mut rpc, |frame| {
        frame.get("event").and_then(Value::as_str) == Some("session.event.done")
            && frame.pointer("/payload/attempt").and_then(Value::as_u64) == Some(2)
            && frame
                .pointer("/payload/text_snapshot")
                .and_then(Value::as_str)
                == Some("budget-retry-success")
    })
    .await;
    println!("BUDGET_MANUAL_RETRY_DONE={done}");
    let (completed, final_messages, _) =
        checkpoint_row(&root.join("turn-checkpoints.db"), &session);
    assert_eq!(completed, "completed");
    assert!(final_messages.contains("budget-exhaustion-context"));
    assert!(final_messages.contains("budget-retry-success"));

    gateway.stop().await;
    provider.abort();
}
