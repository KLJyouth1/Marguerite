use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use marguerite_core::credentials::{CredentialKey, CredentialRecord, CredentialsStore};
use marguerite_core::gateway::devices::{devices_call, devices_status};
use marguerite_core::gateway::methods::GatewayContext;
use marguerite_core::guard::approval_registry::{global_registry, DecisionResult};
use marguerite_core::guard::device_perms::{DevicePermissionPolicy, PermissionTier};
use marguerite_core::guard::gateway::ApprovalOutcome;
use marguerite_core::persistence::config::Config;
use serde_json::{json, Value};

struct TestHttpServer {
    addr: std::net::SocketAddr,
    hits: Arc<AtomicUsize>,
    shutdown: Arc<AtomicBool>,
    task: Option<std::thread::JoinHandle<()>>,
}

impl TestHttpServer {
    fn start(status: u16, body: &'static str) -> Self {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("绑定设备 HTTP 桩");
        let addr = listener.local_addr().expect("读取设备 HTTP 桩地址");
        listener.set_nonblocking(true).expect("设置非阻塞监听");
        let hits = Arc::new(AtomicUsize::new(0));
        let shutdown = Arc::new(AtomicBool::new(false));
        let server_hits = hits.clone();
        let server_shutdown = shutdown.clone();
        let task = std::thread::spawn(move || {
            while !server_shutdown.load(Ordering::Relaxed) {
                let (mut socket, _) = match listener.accept() {
                    Ok(connection) => connection,
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                        continue;
                    }
                    Err(_) => break,
                };
                let _ = socket.set_read_timeout(Some(Duration::from_secs(2)));
                let mut request = Vec::new();
                let mut chunk = [0u8; 4096];
                let mut expected_len = None;
                while let Ok(read) = socket.read(&mut chunk) {
                    if read == 0 {
                        break;
                    }
                    request.extend_from_slice(&chunk[..read]);
                    if expected_len.is_none() {
                        if let Some(header_end) = request
                            .windows(4)
                            .position(|window| window == b"\r\n\r\n")
                            .map(|position| position + 4)
                        {
                            let headers = String::from_utf8_lossy(&request[..header_end]);
                            let content_len = headers
                                .lines()
                                .find_map(|line| {
                                    let (name, value) = line.split_once(':')?;
                                    name.eq_ignore_ascii_case("content-length")
                                        .then(|| value.trim().parse::<usize>().ok())?
                                })
                                .unwrap_or(0);
                            expected_len = Some(header_end + content_len);
                        }
                    }
                    if expected_len.is_some_and(|expected| request.len() >= expected) {
                        break;
                    }
                }
                server_hits.fetch_add(1, Ordering::Relaxed);
                let reason = if status == 200 { "OK" } else { "ERROR" };
                let head = format!(
                    "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let mut response = head.into_bytes();
                response.extend_from_slice(body.as_bytes());
                let _ = socket.write_all(&response);
                let _ = socket.flush();
                let _ = socket.shutdown(std::net::Shutdown::Write);
            }
        });
        Self {
            addr,
            hits,
            shutdown,
            task: Some(task),
        }
    }

    fn url(&self) -> String {
        format!("http://{}", self.addr)
    }

    fn hits(&self) -> usize {
        self.hits.load(Ordering::Relaxed)
    }
}

impl Drop for TestHttpServer {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Relaxed);
        if let Some(task) = self.task.take() {
            let _ = task.join();
        }
    }
}

struct EnvVarGuard {
    key: &'static str,
    previous: Option<OsString>,
}

impl EnvVarGuard {
    fn set(key: &'static str, value: impl AsRef<std::ffi::OsStr>) -> Self {
        let previous = std::env::var_os(key);
        std::env::set_var(key, value);
        Self { key, previous }
    }
}

impl Drop for EnvVarGuard {
    fn drop(&mut self) {
        if let Some(previous) = &self.previous {
            std::env::set_var(self.key, previous);
        } else {
            std::env::remove_var(self.key);
        }
    }
}

static TEST_LOCK: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();
static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(0);

fn test_lock() -> &'static tokio::sync::Mutex<()> {
    TEST_LOCK.get_or_init(|| tokio::sync::Mutex::new(()))
}

fn unique_temp_path() -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("系统时钟必须晚于 Unix epoch")
        .as_nanos();
    let sequence = TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "marguerite-device-authz-{}-{nanos}-{sequence}",
        std::process::id()
    ))
}

struct DeviceFixture {
    root: PathBuf,
    _data_dir: EnvVarGuard,
    _config_dir: EnvVarGuard,
    _lock: tokio::sync::MutexGuard<'static, ()>,
}

impl DeviceFixture {
    async fn new(base_url: String, policy: Option<DevicePermissionPolicy>) -> Self {
        let lock = test_lock().lock().await;
        let root = unique_temp_path();
        std::fs::create_dir_all(root.join("config")).expect("创建隔离配置目录");
        let data_dir = EnvVarGuard::set("MARGUERITE_DATA_DIR", &root);
        let config_dir = EnvVarGuard::set("MARGUERITE_CONFIG_DIR", root.join("config"));
        std::fs::write(
            root.join("devices.json"),
            serde_json::to_vec_pretty(&json!({
                "home_assistant": { "base_url": base_url, "airgap": false }
            }))
            .unwrap(),
        )
        .expect("写入隔离设备配置");
        if let Some(policy) = policy {
            std::fs::write(
                root.join("device-permissions.json"),
                serde_json::to_vec_pretty(&policy).expect("序列化设备策略"),
            )
            .expect("写入隔离设备策略");
        }
        marguerite_core::vault::set_master_passphrase("device-test-pass")
            .expect("初始化隔离 Vault");
        CredentialsStore::open_default()
            .set_record(
                &CredentialKey::new("devices", "home_assistant_token"),
                CredentialRecord::api_key("device-test-token"),
            )
            .expect("写入隔离设备令牌");
        Self {
            root,
            _data_dir: data_dir,
            _config_dir: config_dir,
            _lock: lock,
        }
    }

    fn context(&self) -> GatewayContext {
        GatewayContext {
            config: Config::default(),
            token: String::new(),
            started_at: std::time::Instant::now(),
            bus: Arc::new(marguerite_core::events::EventBus::default()),
        }
    }
}

impl Drop for DeviceFixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn call_params(entity_id: &str, action: &str) -> Value {
    json!({"entity_id": entity_id, "action": action})
}

fn approve(id: &str) {
    assert!(matches!(
        global_registry().decide(id, true),
        DecisionResult::Decided(ApprovalOutcome::Approved)
    ));
}

async fn wait_for_receipt(ctx: &GatewayContext, approval_id: &str) -> Value {
    for _ in 0..100 {
        let status = devices_status(ctx);
        if let Some(receipt) = status
            .get("receipts")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .find(|receipt| receipt["approval_id"] == approval_id)
        {
            return receipt.clone();
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("审批 {approval_id} 的执行回执必须可查询");
}

#[tokio::test]
async fn missing_policy_denies_before_service_call_and_exposes_reason() {
    let server = TestHttpServer::start(200, "{}");
    let fixture = DeviceFixture::new(server.url(), None).await;
    let error = devices_call(
        &fixture.context(),
        &call_params("light.living_room", "turn_on"),
    )
    .await
    .expect_err("无实体策略必须 fail-closed");

    assert_eq!(error.code, "DEVICE_POLICY_MISSING");
    assert!(error.message.contains("light.living_room"));
    assert!(error.message.contains("turn_on"));
    assert_eq!(server.hits(), 0, "拒绝前不得触达设备服务");
}

#[tokio::test]
async fn read_only_policy_denies_write_before_service_call() {
    let server = TestHttpServer::start(200, "{}");
    let mut policy = DevicePermissionPolicy::new();
    policy.grant("light.living_room", PermissionTier::ReadOnly);
    let fixture = DeviceFixture::new(server.url(), Some(policy)).await;
    let error = devices_call(
        &fixture.context(),
        &call_params("light.living_room", "turn_on"),
    )
    .await
    .expect_err("只读策略不得放行写服务");

    assert_eq!(error.code, "DEVICE_READ_ONLY_VIOLATION");
    assert!(error.message.contains("只读"));
    assert_eq!(server.hits(), 0);
}

#[tokio::test]
async fn approval_policy_pends_without_executing_service() {
    let server = TestHttpServer::start(200, "{}");
    let mut policy = DevicePermissionPolicy::new();
    policy.grant("light.living_room", PermissionTier::ApprovalRequired);
    let fixture = DeviceFixture::new(server.url(), Some(policy)).await;
    let pending = devices_call(
        &fixture.context(),
        &call_params("light.living_room", "turn_on"),
    )
    .await
    .expect("需审批策略应进入 pending");

    assert_eq!(pending["status"], "pending");
    let approval_id = pending["approval_id"].as_str().expect("审批 ID");
    assert!(global_registry()
        .pending_snapshots()
        .iter()
        .any(|item| item.id == approval_id));
    tokio::task::yield_now().await;
    assert_eq!(server.hits(), 0, "批准前不得执行");
    global_registry().decide(approval_id, false);
}

#[tokio::test]
async fn approved_service_failure_has_failed_queryable_receipt() {
    let server = TestHttpServer::start(500, "{}");
    let mut policy = DevicePermissionPolicy::new();
    policy.grant("climate.bedroom", PermissionTier::ApprovalRequired);
    let fixture = DeviceFixture::new(server.url(), Some(policy)).await;
    let ctx = fixture.context();
    let pending = devices_call(&ctx, &call_params("climate.bedroom", "set_temperature"))
        .await
        .expect("进入审批");
    let approval_id = pending["approval_id"].as_str().expect("审批 ID");
    approve(approval_id);

    let receipt = wait_for_receipt(&ctx, approval_id).await;
    assert_eq!(receipt["status"], "failed");
    assert!(receipt["error"]
        .as_str()
        .is_some_and(|error| !error.is_empty()));
    assert_eq!(server.hits(), 1);
}

#[tokio::test]
async fn approved_service_success_has_succeeded_queryable_receipt() {
    let server = TestHttpServer::start(200, "{\"ok\":true}");
    let mut policy = DevicePermissionPolicy::new();
    policy.grant("climate.bedroom", PermissionTier::ApprovalRequired);
    let fixture = DeviceFixture::new(server.url(), Some(policy)).await;
    let ctx = fixture.context();
    let pending = devices_call(&ctx, &call_params("climate.bedroom", "set_temperature"))
        .await
        .expect("进入审批");
    let approval_id = pending["approval_id"].as_str().expect("审批 ID");
    approve(approval_id);

    let receipt = wait_for_receipt(&ctx, approval_id).await;
    assert_eq!(receipt["status"], "succeeded", "{receipt}");
    assert_eq!(receipt["response"]["ok"], true);
    assert_eq!(server.hits(), 1);
}
