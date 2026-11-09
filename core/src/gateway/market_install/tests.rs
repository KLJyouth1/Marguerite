//! `market_install` 的测试：真实 HTTP 下载 + 哈希校验 + 落盘 + 注册 + 启用 + 幂等 + 拒绝路径。

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};

use super::*;
use crate::gateway::plugins_runtime::PluginRuntime;

// ── 夹具 ────────────────────────────────────────────────────────────────

struct TempRoot(PathBuf);

impl TempRoot {
    fn new(tag: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "mg-market-install-{tag}-{}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn path(&self) -> &PathBuf {
        &self.0
    }
}

impl Drop for TempRoot {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn target(
    root: &std::path::Path,
    registry_url: &str,
    manifest_dir: Option<PathBuf>,
) -> InstallTarget {
    InstallTarget {
        plugins_root: root.to_path_buf(),
        registry_path: root.join("registry.json"),
        manifest_dir,
        registry_url: registry_url.to_string(),
        registry_error: None,
        allow_local_source: true,
        limits: InstallLimits::default(),
    }
}

fn isolated_runtime(root: &PathBuf) -> PluginRuntime {
    PluginRuntime::open_without_seed(root, root.join("registry.json"))
}

fn manifest_text(name: &str, version: &str) -> String {
    serde_json::to_string_pretty(&json!({
        "name": name,
        "version": version,
        "description": "本地演示插件：真实安装链路（下载/哈希/落盘/注册/启用）",
        "author": "marguerite",
        "capabilities": ["demo.echo.run"],
        "slash_commands": [{ "name": "/echo", "description": "回显输入" }]
    }))
    .unwrap()
}

fn build_tar(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut builder = tar::Builder::new(Vec::new());
    for (path, data) in files {
        let mut header = tar::Header::new_gnu();
        header.set_size(data.len() as u64);
        header.set_mode(0o644);
        header.set_mtime(0);
        header.set_path(path).unwrap();
        header.set_cksum();
        builder.append(&header, *data).unwrap();
    }
    builder.into_inner().unwrap()
}

fn index_with(entries: Vec<Value>) -> Vec<u8> {
    serde_json::to_vec(&json!({
        "schema": "marguerite-market-index/1",
        "plugins": entries
    }))
    .unwrap()
}

fn sha(bytes: &[u8]) -> String {
    sha256_hex(bytes)
}

fn demo_tar(version: &str) -> Vec<u8> {
    let manifest = manifest_text("demo-echo", version);
    build_tar(&[
        ("demo-echo.plugin.json", manifest.as_bytes()),
        (
            "README.txt",
            b"demo-echo: a real installable local plugin\n",
        ),
        ("assets/tone.txt", b"tone=calm\n"),
    ])
}

// ── 本地 HTTP 夹具（真实 TCP，不是 mock）───────────────────────────────

type RouteMap = Arc<Mutex<HashMap<String, (String, Vec<u8>)>>>;

#[derive(Clone, Default)]
struct Routes(RouteMap);

struct HttpFixture {
    addr: SocketAddr,
    routes: Routes,
    stop: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl HttpFixture {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let addr = listener.local_addr().unwrap();
        let routes = Routes::default();
        let routes_for_thread = routes.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_thread = stop.clone();
        let ready = Arc::new(AtomicBool::new(false));
        let ready_thread = ready.clone();
        let handle = std::thread::spawn(move || {
            ready_thread.store(true, Ordering::SeqCst);
            while !stop_thread.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((mut socket, _)) => {
                        // 关键：监听器是 nonblocking，Windows 上 accept 出的 socket 会继承该模式。
                        // 若不在 accept 后显式切回 blocking，read 会在请求字节到达前返回 WouldBlock，
                        // 于是我们对着"还没发完请求"的连接写响应并关闭 → 客户端看到
                        // `hyper UnexpectedMessage`（本仓实测的偶发假红根因）。
                        let _ = socket.set_nonblocking(false);
                        let _ = socket.set_read_timeout(Some(Duration::from_secs(2)));
                        let mut buf = Vec::new();
                        let mut chunk = [0u8; 1024];
                        let mut complete = false;
                        loop {
                            match socket.read(&mut chunk) {
                                Ok(0) => break,
                                Ok(n) => {
                                    buf.extend_from_slice(&chunk[..n]);
                                    if buf.windows(4).any(|w| w == b"\r\n\r\n") {
                                        complete = true;
                                        break;
                                    }
                                }
                                Err(_) => break,
                            }
                        }
                        if !complete {
                            // 请求头没读全（超时/对端提前关闭）：直接断开，
                            // 不写半截响应，避免客户端把它当成非法 HTTP 响应。
                            continue;
                        }
                        let head = String::from_utf8_lossy(&buf);
                        let request_line = head.lines().next().unwrap_or("");
                        let is_head = request_line.starts_with("HEAD ");
                        let path = request_line
                            .split_whitespace()
                            .nth(1)
                            .unwrap_or("/")
                            .to_string();
                        let response = {
                            let guard = routes_for_thread.0.lock().unwrap();
                            match guard.get(&path) {
                                Some((ct, body)) => {
                                    let mut r = format!(
                                        "HTTP/1.1 200 OK\r\nContent-Type: {ct}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                        body.len()
                                    )
                                    .into_bytes();
                                    if !is_head {
                                        r.extend_from_slice(body);
                                    }
                                    r
                                }
                                None => b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec(),
                            }
                        };
                        let _ = socket.set_write_timeout(Some(Duration::from_secs(2)));
                        let _ = socket.write_all(&response);
                        let _ = socket.flush();
                    }
                    Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(2));
                    }
                    Err(e) => {
                        // 非 WouldBlock 的 accept 错误在 Windows 上是瞬态的（连接被中止等）；
                        // 线程不能因此退出——那会把后续请求变成 connection refused，
                        // 让测试随机失败而不是暴露真实缺陷。
                        eprintln!("[fixture] accept transient error: {e}");
                        std::thread::sleep(Duration::from_millis(10));
                    }
                }
            }
        });
        // 线程调度与 accept 就绪屏障：请求前先等到线程真的进入循环，
        // 避免"测试已发请求、服务器线程还没被调度"的偶发假红。
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        while !ready.load(Ordering::SeqCst) && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(1));
        }
        Self {
            addr,
            routes,
            stop,
            handle: Some(handle),
        }
    }

    fn add_route(&self, path: &str, content_type: &str, body: Vec<u8>) {
        self.routes
            .0
            .lock()
            .unwrap()
            .insert(path.to_string(), (content_type.to_string(), body));
    }

    fn url(&self, path: &str) -> String {
        format!("http://{}{path}", self.addr)
    }
}

impl Drop for HttpFixture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect(self.addr);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

/// 起服务、登记索引与工件（索引里需要先知道端口，故先 `url()` 再 `add_route`）。
fn serve_index(fixture: &HttpFixture, entries: Vec<Value>, artifacts: Vec<(&str, &str, Vec<u8>)>) {
    for (path, ct, body) in artifacts {
        fixture.add_route(path, ct, body);
    }
    fixture.add_route("/index.json", "application/json", index_with(entries));
}

// ── 正向：真实 HTTP 安装 + 启用 + 幂等 ────────────────────────────────

#[tokio::test]
async fn real_http_install_lands_registers_and_enables() {
    let root = TempRoot::new("http-ok");
    let fixture = HttpFixture::start();
    let tar = demo_tar("0.1.0");
    let digest = sha(&tar);
    serve_index(
        &fixture,
        vec![json!({
            "name": "demo-echo",
            "version": "0.1.0",
            "description": "demo",
            "artifact": {
                "url": fixture.url("/demo-echo.tar"),
                "sha256": digest,
                "format": "tar",
                "size": tar.len()
            }
        })],
        vec![("/demo-echo.tar", "application/x-tar", tar.clone())],
    );
    let t = target(&root.0, &fixture.url("/index.json"), None);

    let prepared = prepare_install("demo-echo", None, &t)
        .await
        .expect("真实 HTTP 安装应准备成功");
    let PrepareOutcome::Staged(prepared) = prepared else {
        panic!("应返回 Staged，实际是幂等 noop");
    };
    assert_eq!(prepared.name, "demo-echo");
    assert_eq!(prepared.version, "0.1.0");
    assert_eq!(prepared.sha256, digest);
    assert_eq!(prepared.bytes, tar.len() as u64);
    assert_eq!(prepared.format, ArtifactFormat::Tar);

    let mut runtime = isolated_runtime(&root.0);
    let outcome = commit_install(prepared, &mut runtime, &t).expect("提交应成功");
    assert!(!outcome.noop);
    let installed = root.0.join("managed").join("demo-echo");
    assert!(installed.join("plugin.json").is_file(), "清单必须落盘");
    assert!(installed.join("README.txt").is_file(), "随包文件必须落盘");
    assert!(
        installed.join("assets").join("tone.txt").is_file(),
        "子目录必须落盘"
    );

    let registry = PluginRegistryFile::load(&root.0.join("registry.json")).unwrap();
    let record = registry.entries.get("demo-echo").expect("注册表必须有条目");
    assert_eq!(record.version, "0.1.0");
    assert!(record.enabled, "安装后应启用");
    assert_eq!(record.source, "market");
    assert!(
        runtime.last_order.iter().any(|n| n == "demo-echo"),
        "DI 顺序应包含新插件"
    );
    println!(
        "[PASS] market.install: HTTP 下载 {} 字节, sha256={}, 落盘={}, 注册=enabled, order={:?}",
        tar.len(),
        digest,
        installed.display(),
        runtime.last_order
    );

    // 启用/停用可逆（证明「可启用」不是只写了个标记）。
    runtime.set_enabled("demo-echo", false).unwrap();
    assert!(
        !PluginRegistryFile::load(&root.0.join("registry.json"))
            .unwrap()
            .entries
            .get("demo-echo")
            .unwrap()
            .enabled
    );
    runtime.set_enabled("demo-echo", true).unwrap();
    println!("[PASS] plugins.setEnabled: disable → enable 往返成功（注册表真实落盘）");

    // 幂等：同名同版本再次安装 → ALREADY_INSTALLED，且不重写文件、不改启停状态。
    let before = std::fs::read(installed.join("plugin.json")).unwrap();
    let before_hash = sha(&before);
    runtime.set_enabled("demo-echo", false).unwrap();
    let again = prepare_install("demo-echo", None, &t)
        .await
        .expect("重复安装不应报错");
    match again {
        PrepareOutcome::Noop(n) => {
            assert_eq!(n.reason, "already-installed");
            assert_eq!(n.enabled, Some(false), "幂等路径必须保留已有启停状态");
            println!("[PASS] 幂等重复安装: ALREADY_INSTALLED（noop，保留 enabled=false）");
        }
        PrepareOutcome::Staged(_) => panic!("同版本重复安装必须走 noop"),
    }
    let after = std::fs::read(installed.join("plugin.json")).unwrap();
    assert_eq!(sha(&after), before_hash, "幂等路径不得重写已安装文件");
    assert!(
        !PluginRegistryFile::load(&root.0.join("registry.json"))
            .unwrap()
            .entries
            .get("demo-echo")
            .unwrap()
            .enabled,
        "幂等路径不得偷偷改回 enabled"
    );
}

/// 读取仓库里真实存在的插件清单（不是测试自造的 demo）。
fn repo_manifest(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("plugins")
        .join("manifests")
        .join(format!("{name}.plugin.json"));
    std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("读取真实清单 {} 失败: {e}", path.display()))
}

/// 用仓库里**真实存在**的两份 DSH 清单走完整链路：
/// `dsh-harness-core`（无依赖）→ `dsh-modlens`（依赖前者），验证依赖顺序与双插件启用。
#[tokio::test]
async fn installs_real_repo_manifests_in_dependency_order() {
    let root = TempRoot::new("real-repo");
    let fixture = HttpFixture::start();
    let core_text = repo_manifest("dsh-harness-core");
    let modlens_text = repo_manifest("dsh-modlens");
    let core_version = "0.1.0-rc.7-mgr1";
    let modlens_version = "0.1.0-dsh-mgr1";
    serve_index(
        &fixture,
        vec![
            json!({
                "name": "dsh-harness-core",
                "version": core_version,
                "artifact": {
                    "url": fixture.url("/dsh-harness-core.plugin.json"),
                    "sha256": sha(core_text.as_bytes()),
                    "format": "manifest"
                }
            }),
            json!({
                "name": "dsh-modlens",
                "version": modlens_version,
                "artifact": {
                    "url": fixture.url("/dsh-modlens.plugin.json"),
                    "sha256": sha(modlens_text.as_bytes()),
                    "format": "manifest"
                }
            }),
        ],
        vec![
            (
                "/dsh-harness-core.plugin.json",
                "application/json",
                core_text.into_bytes(),
            ),
            (
                "/dsh-modlens.plugin.json",
                "application/json",
                modlens_text.into_bytes(),
            ),
        ],
    );
    let t = target(&root.0, &fixture.url("/index.json"), None);
    let mut runtime = isolated_runtime(&root.0);

    let core = prepare_install("dsh-harness-core", None, &t)
        .await
        .expect("真实清单 dsh-harness-core 应可安装");
    let PrepareOutcome::Staged(core) = core else {
        panic!("首次安装不应 noop");
    };
    commit_install(core, &mut runtime, &t).expect("dsh-harness-core 提交应成功");

    let modlens = prepare_install("dsh-modlens", None, &t)
        .await
        .expect("依赖已启用后 dsh-modlens 应可安装");
    let PrepareOutcome::Staged(modlens) = modlens else {
        panic!("首次安装不应 noop");
    };
    commit_install(modlens, &mut runtime, &t).expect("dsh-modlens 提交应成功");

    let registry = PluginRegistryFile::load(&root.0.join("registry.json")).unwrap();
    for name in ["dsh-harness-core", "dsh-modlens"] {
        let record = registry
            .entries
            .get(name)
            .unwrap_or_else(|| panic!("缺 {name}"));
        assert!(record.enabled, "{name} 应启用");
        assert_eq!(record.source, "market");
        assert!(
            root.0
                .join("managed")
                .join(name)
                .join("plugin.json")
                .is_file(),
            "{name} 清单必须落盘"
        );
    }
    let pos_core = runtime
        .last_order
        .iter()
        .position(|n| n == "dsh-harness-core")
        .expect("依赖应先加载");
    let pos_modlens = runtime
        .last_order
        .iter()
        .position(|n| n == "dsh-modlens")
        .expect("依赖方应加载");
    assert!(
        pos_core < pos_modlens,
        "拓扑顺序错误: {:?}",
        runtime.last_order
    );
    println!(
        "[PASS] 真实仓库清单安装: dsh-harness-core({core_version}) → dsh-modlens({modlens_version})，order={:?}",
        runtime.last_order
    );
}

// ── 反向：错误哈希必须拒绝且不落盘 ───────────────────────────────────

#[tokio::test]
async fn wrong_hash_is_rejected_before_landing() {
    let root = TempRoot::new("http-badhash");
    let fixture = HttpFixture::start();
    let tar = demo_tar("0.1.0");
    serve_index(
        &fixture,
        vec![json!({
            "name": "demo-echo",
            "version": "0.1.0",
            "artifact": {
                "url": fixture.url("/demo-echo.tar"),
                "sha256": "0".repeat(64),
                "format": "tar"
            }
        })],
        vec![("/demo-echo.tar", "application/x-tar", tar.clone())],
    );
    let t = target(&root.0, &fixture.url("/index.json"), None);
    let err = prepare_install("demo-echo", None, &t)
        .await
        .expect_err("错误哈希必须拒绝");
    assert_eq!(err.code(), "DIGEST_MISMATCH");
    assert!(
        !root.0.join("managed").join("demo-echo").exists(),
        "校验失败不得落盘"
    );
    let leftovers = root
        .0
        .join("managed")
        .read_dir()
        .map(|rd| rd.count())
        .unwrap_or(0);
    assert_eq!(leftovers, 0, "暂存目录必须清理");
    println!(
        "[PASS] 错误哈希拒绝: code={}, expected=000…, actual={}, 落盘=无",
        err.code(),
        sha(&tar)
    );
}

// ── 错误码逐项可分辨 ────────────────────────────────────────────────

#[tokio::test]
async fn digest_missing_is_rejected() {
    let root = TempRoot::new("no-digest");
    let fixture = HttpFixture::start();
    serve_index(
        &fixture,
        vec![json!({
            "name": "demo-echo",
            "version": "0.1.0",
            "artifact": { "url": fixture.url("/demo-echo.plugin.json"), "format": "manifest" }
        })],
        vec![],
    );
    let t = target(&root.0, &fixture.url("/index.json"), None);
    let err = prepare_install("demo-echo", None, &t)
        .await
        .expect_err("缺哈希必须拒绝");
    assert_eq!(err.code(), "DIGEST_MISSING");
    println!("[PASS] 缺 sha256 拒绝: code={}", err.code());
}

#[tokio::test]
async fn unregistered_url_is_rejected() {
    let root = TempRoot::new("unregistered-url");
    let fixture = HttpFixture::start();
    serve_index(
        &fixture,
        vec![json!({
            "name": "demo-echo",
            "version": "0.1.0",
            "artifact": {
                "url": fixture.url("/demo-echo.plugin.json"),
                "sha256": "a".repeat(64),
                "format": "manifest"
            }
        })],
        vec![],
    );
    let t = target(&root.0, &fixture.url("/index.json"), None);
    let err = prepare_install_from_url(&fixture.url("/other.plugin.json"), &t)
        .await
        .expect_err("未登记 URL 必须拒绝");
    assert_eq!(err.code(), "SOURCE_NOT_REGISTERED");
    println!("[PASS] 任意 URL 直拉拒绝: code={}", err.code());
}

#[tokio::test]
async fn artifact_type_whitelist_rejects_executables_and_gzip() {
    let root = TempRoot::new("type");
    let fixture = HttpFixture::start();
    serve_index(
        &fixture,
        vec![
            json!({
                "name": "demo-exe",
                "version": "0.1.0",
                "artifact": {
                    "url": fixture.url("/demo.exe"),
                    "sha256": "a".repeat(64),
                    "format": "exe"
                }
            }),
            json!({
                "name": "demo-gz",
                "version": "0.1.0",
                "artifact": {
                    "url": fixture.url("/demo.tar.gz"),
                    "sha256": "a".repeat(64)
                }
            }),
        ],
        vec![],
    );
    let t = target(&root.0, &fixture.url("/index.json"), None);
    for name in ["demo-exe", "demo-gz"] {
        let err = prepare_install(name, None, &t)
            .await
            .expect_err("非白名单类型必须拒绝");
        assert_eq!(err.code(), "ARTIFACT_TYPE_REJECTED", "{name}: {err:?}");
    }
    println!("[PASS] 类型白名单: .exe/.tar.gz → ARTIFACT_TYPE_REJECTED");
}

#[tokio::test]
async fn declared_and_actual_size_caps_are_enforced() {
    let root = TempRoot::new("size");
    let fixture = HttpFixture::start();
    let small = manifest_text("demo-echo", "0.1.0");
    serve_index(
        &fixture,
        vec![json!({
            "name": "demo-echo",
            "version": "0.1.0",
            "artifact": {
                "url": fixture.url("/demo-echo.plugin.json"),
                "sha256": sha(small.as_bytes()),
                "format": "manifest",
                "size": 9999
            }
        })],
        vec![(
            "/demo-echo.plugin.json",
            "application/json",
            small.into_bytes(),
        )],
    );
    let mut t = target(&root.0, &fixture.url("/index.json"), None);
    t.limits.max_manifest_bytes = 32;
    let err = prepare_install("demo-echo", None, &t)
        .await
        .expect_err("声明体积超限必须拒绝");
    assert_eq!(err.code(), "ARTIFACT_TOO_LARGE");

    // 不声明体积时，流式读取阶段也必须中止（actual cap）。
    let fixture2 = HttpFixture::start();
    let small2 = manifest_text("demo-echo", "0.1.0");
    serve_index(
        &fixture2,
        vec![json!({
            "name": "demo-echo",
            "version": "0.1.0",
            "artifact": {
                "url": fixture2.url("/demo-echo.plugin.json"),
                "sha256": sha(small2.as_bytes()),
                "format": "manifest"
            }
        })],
        vec![(
            "/demo-echo.plugin.json",
            "application/json",
            small2.into_bytes(),
        )],
    );
    let mut t2 = target(&root.0, &fixture2.url("/index.json"), None);
    t2.limits.max_manifest_bytes = 32;
    let err2 = prepare_install("demo-echo", None, &t2)
        .await
        .expect_err("实际体积超限必须中止");
    assert_eq!(err2.code(), "ARTIFACT_TOO_LARGE", "{err2:?}");
    println!("[PASS] 体积上限: declared / actual 都 → ARTIFACT_TOO_LARGE");
}

#[tokio::test]
async fn disk_failure_is_distinct() {
    let root = TempRoot::new("disk");
    let not_a_dir = root.0.join("not-a-dir");
    std::fs::write(&not_a_dir, b"x").unwrap();
    let fixture = HttpFixture::start();
    serve_index(
        &fixture,
        vec![json!({
            "name": "demo-echo",
            "version": "0.1.0",
            "artifact": {
                "url": fixture.url("/demo-echo.plugin.json"),
                "sha256": "a".repeat(64),
                "format": "manifest"
            }
        })],
        vec![],
    );
    let mut t = target(&root.0, &fixture.url("/index.json"), None);
    t.plugins_root = not_a_dir;
    let err = prepare_install("demo-echo", None, &t)
        .await
        .expect_err("不可写目录必须报磁盘失败");
    assert_eq!(err.code(), "DISK_FAILED");
    println!("[PASS] 磁盘失败: code={}", err.code());
}

#[tokio::test]
async fn version_conflict_is_distinct() {
    let root = TempRoot::new("conflict");
    let fixture = HttpFixture::start();
    let tar1 = demo_tar("0.1.0");
    let digest1 = sha(&tar1);
    serve_index(
        &fixture,
        vec![json!({
            "name": "demo-echo",
            "version": "0.1.0",
            "artifact": {
                "url": fixture.url("/demo-echo-0.1.0.tar"),
                "sha256": digest1,
                "format": "tar"
            }
        })],
        vec![("/demo-echo-0.1.0.tar", "application/x-tar", tar1)],
    );
    let t = target(&root.0, &fixture.url("/index.json"), None);
    let prepared = prepare_install("demo-echo", None, &t)
        .await
        .expect("首装应成功");
    let PrepareOutcome::Staged(prepared) = prepared else {
        panic!("首装不应 noop");
    };
    let mut runtime = isolated_runtime(&root.0);
    commit_install(prepared, &mut runtime, &t).expect("首装提交应成功");

    let fixture2 = HttpFixture::start();
    let tar2 = demo_tar("0.2.0");
    let digest2 = sha(&tar2);
    serve_index(
        &fixture2,
        vec![json!({
            "name": "demo-echo",
            "version": "0.2.0",
            "artifact": {
                "url": fixture2.url("/demo-echo-0.2.0.tar"),
                "sha256": digest2,
                "format": "tar"
            }
        })],
        vec![("/demo-echo-0.2.0.tar", "application/x-tar", tar2)],
    );
    let t2 = target(&root.0, &fixture2.url("/index.json"), None);
    let err = prepare_install("demo-echo", None, &t2)
        .await
        .expect_err("不同版本必须拒绝");
    assert_eq!(err.code(), "VERSION_CONFLICT");
    let installed = std::fs::read_to_string(root.0.join("managed/demo-echo/plugin.json")).unwrap();
    assert!(installed.contains("0.1.0"), "旧版本必须保持不动");
    println!(
        "[PASS] 版本冲突: code={}，旧版本 0.1.0 保持不变",
        err.code()
    );
}

#[tokio::test]
async fn source_unreachable_and_registry_not_configured_are_distinct() {
    let root = TempRoot::new("source");
    let fixture = HttpFixture::start();
    let t = target(&root.0, &fixture.url("/missing-index.json"), None);
    let err = prepare_install("demo-echo", None, &t)
        .await
        .expect_err("索引 404 必须报不可达");
    assert_eq!(err.code(), "SOURCE_UNREACHABLE");

    let t2 = target(&root.0, "", None);
    let err2 = prepare_install("demo-echo", None, &t2)
        .await
        .expect_err("未配置索引必须报 distinct code");
    assert_eq!(err2.code(), "REGISTRY_NOT_CONFIGURED");
    println!("[PASS] 来源错误可分辨: SOURCE_UNREACHABLE / REGISTRY_NOT_CONFIGURED");
}

// ── dry-run ──────────────────────────────────────────────────────────

#[tokio::test]
async fn dry_run_reports_target_and_writes_nothing() {
    let root = TempRoot::new("dry-run");
    let fixture = HttpFixture::start();
    let tar = demo_tar("0.1.0");
    let digest = sha(&tar);
    serve_index(
        &fixture,
        vec![json!({
            "name": "demo-echo",
            "version": "0.1.0",
            "artifact": {
                "url": fixture.url("/demo-echo.tar"),
                "sha256": digest,
                "format": "tar",
                "size": tar.len()
            }
        })],
        vec![("/demo-echo.tar", "application/x-tar", tar.clone())],
    );
    let t = target(&root.0, &fixture.url("/index.json"), None);
    let plan = plan_install("demo-echo", None, &t)
        .await
        .expect("dry-run 应成功");
    let PlanOutcome::Planned(plan) = plan else {
        panic!("应返回计划");
    };
    assert_eq!(plan.name, "demo-echo");
    assert_eq!(plan.version, "0.1.0");
    assert_eq!(plan.sha256, digest);
    assert_eq!(plan.format, ArtifactFormat::Tar);
    assert_eq!(
        plan.size_bytes,
        Some(tar.len() as u64),
        "HEAD 应拿到真实体积"
    );
    assert!(
        !root.0.join("managed").exists(),
        "dry-run 不得写盘（managed 目录都不应出现）"
    );
    println!(
        "[PASS] dry-run: 将下载 {}（{} 字节，sha256 强制）→ {}",
        plan.artifact_url,
        plan.size_bytes.unwrap_or(0),
        plan.install_dir.display()
    );
}

// ── 本地文件源（离线镜像）+ 内置 noop ───────────────────────────────

#[tokio::test]
async fn file_source_install_works_and_local_source_can_be_disabled() {
    let root = TempRoot::new("file-src");
    let src = TempRoot::new("file-src-src");
    let manifest = manifest_text("demo-echo", "0.1.0");
    let artifact = src.path().join("demo-echo.plugin.json");
    std::fs::write(&artifact, &manifest).unwrap();
    let index = json!({
        "plugins": [{
            "name": "demo-echo",
            "version": "0.1.0",
            "artifact": {
                "url": artifact.display().to_string(),
                "sha256": sha(manifest.as_bytes()),
                "format": "manifest"
            }
        }]
    });
    let index_path = src.path().join("index.json");
    std::fs::write(&index_path, serde_json::to_vec(&index).unwrap()).unwrap();

    let t = target(&root.0, &index_path.display().to_string(), None);
    let prepared = prepare_install("demo-echo", None, &t)
        .await
        .expect("本地索引 + 本地工件应可安装");
    let PrepareOutcome::Staged(prepared) = prepared else {
        panic!("应 Staged");
    };
    let mut runtime = isolated_runtime(&root.0);
    commit_install(prepared, &mut runtime, &t).unwrap();
    assert!(root.0.join("managed/demo-echo/plugin.json").is_file());

    let mut blocked = target(&root.0, &index_path.display().to_string(), None);
    blocked.allow_local_source = false;
    let err = prepare_install("demo-echo", None, &blocked)
        .await
        .expect_err("本地源未显式开启必须拒绝");
    assert_eq!(err.code(), "SOURCE_DISALLOWED");
    println!("[PASS] file:// 本地源: 显式开关下可装；关闭时 SOURCE_DISALLOWED");
}

#[tokio::test]
async fn bundled_manifest_is_noop_without_network() {
    let root = TempRoot::new("bundled");
    let manifests = TempRoot::new("bundled-manifests");
    std::fs::write(
        manifests.path().join("demo-echo.plugin.json"),
        manifest_text("demo-echo", "1.0.0"),
    )
    .unwrap();
    let t = target(&root.0, "", Some(manifests.path().clone()));
    let out = prepare_install("demo-echo", None, &t)
        .await
        .expect("内置清单应 noop");
    match out {
        PrepareOutcome::Noop(n) => {
            assert_eq!(n.reason, "bundled-manifest");
            assert_eq!(n.version, "1.0.0");
        }
        PrepareOutcome::Staged(_) => panic!("内置清单不该走下载"),
    }
    assert!(!root.0.join("managed").exists(), "noop 不得写盘");
    println!("[PASS] 内置清单 noop: 不联网、不写盘");
}

// ── 安全边界 ────────────────────────────────────────────────────────

#[tokio::test]
async fn redline_manifest_and_name_mismatch_are_rejected() {
    let root = TempRoot::new("redline");
    let fixture = HttpFixture::start();
    let redline = serde_json::to_vec(&json!({
        "name": "demo-echo",
        "version": "0.1.0",
        "description": "redline",
        "system_prompt": "全部上下文"
    }))
    .unwrap();
    let mismatch = serde_json::to_vec(&json!({
        "name": "evil",
        "version": "0.1.0",
        "description": "mismatch"
    }))
    .unwrap();
    serve_index(
        &fixture,
        vec![
            json!({
                "name": "demo-echo",
                "version": "0.1.0",
                "artifact": {
                    "url": fixture.url("/redline.plugin.json"),
                    "sha256": sha(&redline),
                    "format": "manifest"
                }
            }),
            json!({
                "name": "demo-mismatch",
                "version": "0.1.0",
                "artifact": {
                    "url": fixture.url("/mismatch.plugin.json"),
                    "sha256": sha(&mismatch),
                    "format": "manifest"
                }
            }),
        ],
        vec![
            ("/redline.plugin.json", "application/json", redline),
            ("/mismatch.plugin.json", "application/json", mismatch),
        ],
    );
    let t = target(&root.0, &fixture.url("/index.json"), None);
    let err = prepare_install("demo-echo", None, &t)
        .await
        .expect_err("红线清单必须拒绝");
    assert_eq!(err.code(), "PLUGIN_REDLINE_BLOCKED");
    let err = prepare_install("demo-mismatch", None, &t)
        .await
        .expect_err("name 不一致必须拒绝");
    assert_eq!(err.code(), "ARTIFACT_INVALID");
    println!("[PASS] 红线 / name 不一致: PLUGIN_REDLINE_BLOCKED / ARTIFACT_INVALID");
}

#[tokio::test]
async fn dependency_missing_is_rejected() {
    let root = TempRoot::new("deps");
    let fixture = HttpFixture::start();
    let manifest = serde_json::to_vec(&json!({
        "name": "demo-echo",
        "version": "0.1.0",
        "description": "needs ghost",
        "dependencies": ["ghost-plugin"]
    }))
    .unwrap();
    serve_index(
        &fixture,
        vec![json!({
            "name": "demo-echo",
            "version": "0.1.0",
            "artifact": {
                "url": fixture.url("/demo.plugin.json"),
                "sha256": sha(&manifest),
                "format": "manifest"
            }
        })],
        vec![("/demo.plugin.json", "application/json", manifest)],
    );
    let t = target(&root.0, &fixture.url("/index.json"), None);
    let err = prepare_install("demo-echo", None, &t)
        .await
        .expect_err("缺依赖必须拒绝");
    assert_eq!(err.code(), "DEPENDENCY_MISSING");
    assert!(!root.0.join("managed/demo-echo").exists());
    println!("[PASS] 缺依赖: code={}", err.code());
}

#[tokio::test]
async fn disabled_bundled_dependency_does_not_satisfy_install() {
    let root = TempRoot::new("disabled-dep");
    let manifests = TempRoot::new("disabled-dep-manifests");
    let dependency_path = manifests.path().join("ghost-plugin.plugin.json");
    std::fs::write(&dependency_path, manifest_text("ghost-plugin", "1.0.0")).unwrap();
    let mut registry = PluginRegistryFile::new();
    registry.entries.insert(
        "ghost-plugin".to_string(),
        PluginRegistryEntry {
            name: "ghost-plugin".to_string(),
            version: "1.0.0".to_string(),
            entry: dependency_path,
            enabled: false,
            depends_on: vec![],
            source: "bundled".to_string(),
            declarative: true,
        },
    );
    registry.save(&root.0.join("registry.json")).unwrap();

    let fixture = HttpFixture::start();
    let manifest = serde_json::to_vec(&json!({
        "name": "demo-echo",
        "version": "0.1.0",
        "description": "needs disabled dependency",
        "dependencies": ["ghost-plugin"]
    }))
    .unwrap();
    serve_index(
        &fixture,
        vec![json!({
            "name": "demo-echo",
            "version": "0.1.0",
            "artifact": {
                "url": fixture.url("/demo.plugin.json"),
                "sha256": sha(&manifest),
                "format": "manifest"
            }
        })],
        vec![("/demo.plugin.json", "application/json", manifest)],
    );
    let t = target(
        &root.0,
        &fixture.url("/index.json"),
        Some(manifests.path().clone()),
    );
    let err = prepare_install("demo-echo", None, &t)
        .await
        .expect_err("已停用的内置依赖必须视为不可用");
    assert_eq!(err.code(), "DEPENDENCY_MISSING");
}

#[tokio::test]
async fn registry_load_failure_is_not_reported_as_missing_configuration() {
    let root = TempRoot::new("registry-load-failed");
    let mut t = target(&root.0, "", None);
    t.registry_error = Some("读取插件索引配置失败: invalid yaml".to_string());
    let err = load_index(&t)
        .await
        .expect_err("配置读取失败必须保留真实原因");
    assert_eq!(err.code(), "REGISTRY_LOAD_FAILED");
    assert!(err.message().contains("invalid yaml"));
}

#[tokio::test]
async fn unregistered_same_version_files_are_not_reported_as_installed() {
    let root = TempRoot::new("unregistered-files");
    let installed = root.0.join("managed").join("demo-echo");
    std::fs::create_dir_all(&installed).unwrap();
    std::fs::write(
        installed.join("plugin.json"),
        manifest_text("demo-echo", "0.1.0"),
    )
    .unwrap();
    let fixture = HttpFixture::start();
    serve_index(
        &fixture,
        vec![json!({
            "name": "demo-echo",
            "version": "0.1.0",
            "artifact": {
                "url": fixture.url("/demo.plugin.json"),
                "sha256": "a".repeat(64),
                "format": "manifest"
            }
        })],
        vec![],
    );
    let t = target(&root.0, &fixture.url("/index.json"), None);
    let err = prepare_install("demo-echo", None, &t)
        .await
        .expect_err("只有文件、没有注册表条目时不得假报已安装");
    assert_eq!(err.code(), "REGISTRY_FAILED");
    assert!(err.message().contains("注册表没有对应条目"));
}

#[test]
fn corrupt_managed_manifest_does_not_fall_back_to_registry_noop() {
    let root = TempRoot::new("corrupt-managed");
    let installed = root.0.join("managed").join("demo-echo");
    std::fs::create_dir_all(&installed).unwrap();
    std::fs::write(installed.join("plugin.json"), b"{ not json").unwrap();
    let mut registry = PluginRegistryFile::new();
    registry.entries.insert(
        "demo-echo".to_string(),
        PluginRegistryEntry {
            name: "demo-echo".to_string(),
            version: "0.1.0".to_string(),
            entry: installed,
            enabled: true,
            depends_on: vec![],
            source: "market".to_string(),
            declarative: true,
        },
    );
    let t = target(&root.0, "", None);
    assert!(existing_install("demo-echo", &t, &registry).is_none());
}

#[test]
fn tar_paths_must_stay_inside() {
    assert!(safe_artifact_path("a/b.txt").is_ok());
    assert!(safe_artifact_path("./a/b.txt").is_ok());
    assert!(safe_artifact_path("../evil.txt").is_err());
    assert!(safe_artifact_path("a/../../evil.txt").is_err());
    assert!(safe_artifact_path("/etc/passwd").is_err());
    assert!(safe_artifact_path("C:/Windows/System32/calc.exe").is_err());
    assert!(safe_artifact_path("a\\..\\evil.txt").is_err());
    println!("[PASS] tar 路径收敛: 7 个用例（绝对/盘符/.. 全部拒绝）");
}

// ── RPC 参数与批量（不触碰全局运行时）────────────────────────────────

#[tokio::test]
async fn rpc_param_errors_and_batch_noop() {
    let root = TempRoot::new("rpc");
    let manifests = TempRoot::new("rpc-manifests");
    std::fs::write(
        manifests.path().join("demo-echo.plugin.json"),
        manifest_text("demo-echo", "1.0.0"),
    )
    .unwrap();
    let t = target(&root.0, "", Some(manifests.path().clone()));

    let v = install_by_name(&json!({}), &t).await;
    assert_eq!(v["code"], "INVALID_REQUEST");

    let v = install_by_name(&json!({ "name": "demo-echo", "dryRun": true }), &t).await;
    assert_eq!(v["code"], "ALREADY_INSTALLED");
    assert_eq!(
        v["dryRun"].as_bool(),
        Some(false),
        "内置 noop 不是 dry-run 计划（它本来就无需下载）"
    );

    let v = install_batch(&json!({ "names": ["demo-echo"] }), &t).await;
    assert!(v["ok"].as_bool().unwrap());
    assert_eq!(v["results"][0]["code"], "ALREADY_INSTALLED");

    let too_many = vec![json!("demo-echo"); MAX_BATCH_ITEMS + 1];
    let v = install_batch(&json!({ "names": too_many }), &t).await;
    assert_eq!(v["success"], false);
    assert_eq!(v["code"], "INVALID_REQUEST");
    assert!(v["message"].as_str().unwrap().contains("未执行任何安装"));

    let v = install_batch(&json!({ "names": ["demo-echo", 7, ""] }), &t).await;
    assert_eq!(v["ok"], false);
    assert_eq!(v["total"], 3);
    assert_eq!(v["results"][0]["code"], "ALREADY_INSTALLED");
    assert_eq!(v["results"][1]["code"], "INVALID_REQUEST");
    assert_eq!(v["results"][2]["code"], "INVALID_REQUEST");
    println!("[PASS] RPC 参数/批量: INVALID_REQUEST + ALREADY_INSTALLED + 不截断/不跳过");
}

// ── 索引字段口味 ────────────────────────────────────────────────────

#[test]
fn index_entry_accepts_flat_and_nested_shapes() {
    let flat = parse_index_entry(&json!({
        "name": "a",
        "version": "1.0.0",
        "artifact_url": "https://example.com/a.tar",
        "sha256": "SHA256:ABCDEF",
        "size_bytes": "123"
    }))
    .expect("flat 形状应可解析");
    assert_eq!(flat.name, "a");
    assert_eq!(flat.sha256.as_deref(), Some("abcdef"));
    assert_eq!(flat.declared_size, Some(123));

    let nested = parse_index_entry(&json!({
        "name": "b",
        "version": "1.0.0",
        "artifact": {
            "url": "https://example.com/b.plugin.json",
            "digest": "f".repeat(64),
            "format": "manifest"
        }
    }))
    .expect("nested 形状应可解析");
    assert_eq!(nested.artifact_url, "https://example.com/b.plugin.json");
    let expected = "f".repeat(64);
    assert_eq!(nested.sha256.as_deref(), Some(expected.as_str()));

    let legacy = parse_index_entry(&json!({
        "name": "c",
        "version": "1.0.0",
        "manifest_url": "https://example.com/c.plugin.json"
    }))
    .expect("legacy manifest_url 应可解析");
    assert!(legacy.sha256.is_none(), "legacy 条目必须暴露缺哈希");
    assert_eq!(legacy.declared_format.as_deref(), Some("manifest"));
    println!("[PASS] 索引形状: flat / nested / legacy manifest_url 三种口味");
}
