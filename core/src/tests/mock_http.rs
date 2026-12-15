//! 测试用原始 HTTP mock 基建（加固版）。
//!
//! 背景：既有的各测试模块手写 mock 服务器「单次 `read` 即应答」——只消费第一个
//! TCP 段。当请求头与请求体分段到达（宿主重启后网络栈/安全软件干预下必现）时，
//! 服务器在客户端尚未写完请求体前就应答并关闭，客户端报「error reading a body
//! from connection / end of file before message length reached」等随机失败。
//!
//! 修复：完整读完请求（头 + Content-Length 指定的体）后再应答。所有 mock 站点
//! 统一调用本模块，消除同一隐雷的 12 处复制。

use tokio::io::AsyncReadExt;

/// 完整读取一条 HTTP/1.x 请求（头 + Content-Length 指定的体），返回原始字节。
/// 读不到任何字节（对端提前关闭）或出错时返回已读部分，调用方按既有
/// best-effort 语义处理（不 panic、不重试）。
pub(crate) async fn read_request_full(socket: &mut tokio::net::TcpStream) -> Vec<u8> {
    let mut buf: Vec<u8> = Vec::with_capacity(4096);
    let mut tmp = [0u8; 4096];
    // 1) 读到 "\r\n\r\n" 头结束
    let header_end = loop {
        if let Some(pos) = find_subsequence(&buf, b"\r\n\r\n") {
            break pos + 4;
        }
        match socket.read(&mut tmp).await {
            Ok(0) | Err(_) => return buf,
            Ok(n) => buf.extend_from_slice(&tmp[..n]),
        }
    };
    // 2) 解析 Content-Length，继续读体（无该头时视为 0）
    let content_len = content_length(&buf[..header_end]).unwrap_or(0);
    while buf.len() < header_end + content_len {
        match socket.read(&mut tmp).await {
            Ok(0) | Err(_) => break,
            Ok(n) => buf.extend_from_slice(&tmp[..n]),
        }
    }
    buf
}

fn find_subsequence(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    (0..=(haystack.len() - needle.len())).find(|&i| &haystack[i..i + needle.len()] == needle)
}

/// keep-alive 安全的请求读取：从 `buf`（跨请求持久）中解析出「一条完整 HTTP/1.x 请求」，
/// 返回 `(该请求字节, 剩余未消费字节)`。剩余字节会被下一次调用继续消费，避免多请求共用
/// 一个连接时「多读出的下一条请求字节被丢弃 → 连接错位卡死」。
///
/// `buf` 必须由调用方在多次调用间保持并持续追加（`socket.read` 的数据）。本函数只在
/// 确实凑齐一条请求时才返回 `Some`，否则继续从 socket 读，直到对端关闭（`None`）。
pub(crate) async fn read_request_keepalive(
    socket: &mut tokio::net::TcpStream,
    buf: &mut Vec<u8>,
) -> Option<Vec<u8>> {
    let mut tmp = [0u8; 4096];
    loop {
        // 头结束
        let header_end = match find_subsequence(buf, b"\r\n\r\n") {
            Some(pos) => pos + 4,
            None => {
                match socket.read(&mut tmp).await {
                    Ok(0) | Err(_) => return None,
                    Ok(n) => buf.extend_from_slice(&tmp[..n]),
                }
                continue;
            }
        };
        // 体长度
        let content_len = content_length(&buf[..header_end]).unwrap_or(0);
        if buf.len() < header_end + content_len {
            match socket.read(&mut tmp).await {
                Ok(0) | Err(_) => return None,
                Ok(n) => buf.extend_from_slice(&tmp[..n]),
            }
            continue;
        }
        // 恰好一条完整请求：切出，剩余留在 buf 供下一请求
        let req_end = header_end + content_len;
        let req: Vec<u8> = buf[..req_end].to_vec();
        let rest: Vec<u8> = buf[req_end..].to_vec();
        buf.clear();
        buf.extend_from_slice(&rest);
        return Some(req);
    }
}

/// 大小写不敏感地解析 Content-Length 头（无则 None）。
fn content_length(headers: &[u8]) -> Option<usize> {
    let text = String::from_utf8_lossy(headers).to_ascii_lowercase();
    let key = "content-length:";
    let pos = text.find(key)?;
    let rest = &text[pos + key.len()..];
    rest.trim_start()
        .split(['\r', '\n', ' ', '\t'])
        .next()?
        .parse::<usize>()
        .ok()
}

// ───────────────────────────────────────────────────────────────────────────
// 网络禁用真实对照：TCP 计数服务器 + 线程局部策略目录。
// ───────────────────────────────────────────────────────────────────────────

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tokio::io::AsyncWriteExt;

#[derive(Debug)]
struct CountingResponse {
    status: u16,
    body: String,
    content_type: String,
}

#[derive(Debug, Default)]
struct CountingState {
    hits: usize,
    request_lines: Vec<String>,
    response: Option<CountingResponse>,
}

/// 真实 TCP HTTP 服务器：每个完整请求计数并记录请求行，响应可随测试阶段切换。
pub(crate) struct CountingHttpServer {
    addr: std::net::SocketAddr,
    state: Arc<Mutex<CountingState>>,
    accept_task: tokio::task::JoinHandle<()>,
}

impl CountingHttpServer {
    pub(crate) async fn start(status: u16, body: &str, content_type: &str) -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("绑定真实计数服务器");
        let addr = listener.local_addr().expect("读取计数服务器地址");
        let state = Arc::new(Mutex::new(CountingState {
            hits: 0,
            request_lines: Vec::new(),
            response: Some(CountingResponse {
                status,
                body: body.to_string(),
                content_type: content_type.to_string(),
            }),
        }));
        let server_state = state.clone();
        let accept_task = tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    break;
                };
                let connection_state = server_state.clone();
                tokio::spawn(async move {
                    let request = read_request_full(&mut socket).await;
                    if request.is_empty() {
                        return;
                    }
                    let request_line = String::from_utf8_lossy(&request)
                        .lines()
                        .next()
                        .unwrap_or("<invalid request>")
                        .to_string();
                    let response = {
                        let mut state = connection_state.lock().unwrap_or_else(|e| e.into_inner());
                        state.hits += 1;
                        state.request_lines.push(request_line.clone());
                        state
                            .response
                            .as_ref()
                            .map(|r| (r.status, r.body.clone(), r.content_type.clone()))
                    };
                    let Some((status, body, content_type)) = response else {
                        return;
                    };
                    let reason = if status == 200 { "OK" } else { "I'm Teapot" };
                    let head = format!(
                        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = socket.write_all(head.as_bytes()).await;
                    let _ = socket.write_all(body.as_bytes()).await;
                    let _ = socket.flush().await;
                    println!("EGRESS_SERVER hit request={request_line} status={status}");
                });
            }
        });
        Self {
            addr,
            state,
            accept_task,
        }
    }

    pub(crate) fn addr(&self) -> std::net::SocketAddr {
        self.addr
    }

    pub(crate) fn url(&self, path: &str) -> String {
        format!("http://{}{}", self.addr, path)
    }

    pub(crate) fn hits(&self) -> usize {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).hits
    }

    pub(crate) fn request_lines(&self) -> Vec<String> {
        self.state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .request_lines
            .clone()
    }

    pub(crate) fn set_response(&self, status: u16, body: &str, content_type: &str) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.response = Some(CountingResponse {
            status,
            body: body.to_string(),
            content_type: content_type.to_string(),
        });
    }
}

impl Drop for CountingHttpServer {
    fn drop(&mut self) {
        self.accept_task.abort();
    }
}

/// 独立策略目录与线程局部覆盖恢复；串行持有，避免五类测试互相覆盖开关。
pub(crate) struct EgressPolicyGuard {
    dir: PathBuf,
    previous_data_dir: Option<PathBuf>,
    _lock: std::sync::MutexGuard<'static, ()>,
}

static EGRESS_ENV_LOCK: Mutex<()> = Mutex::new(());

impl EgressPolicyGuard {
    pub(crate) fn new(enabled: bool) -> Self {
        let lock = EGRESS_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!(
            "mgt-egress-policy-{}",
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::create_dir_all(&dir).expect("创建隔离策略目录");
        let previous_data_dir =
            crate::sandbox::policy_store::egress_guard::set_data_dir_for_test(Some(dir.clone()));
        let guard = Self {
            dir,
            previous_data_dir,
            _lock: lock,
        };
        guard.set(enabled);
        guard
    }

    pub(crate) fn set(&self, enabled: bool) {
        let store = crate::sandbox::policy_store::SandboxPolicyStore::new(&self.dir);
        let mut policy = store.read();
        policy["network"]["blockAllNetwork"] = serde_json::Value::Bool(enabled);
        store.save_policy(policy).expect("测试沙箱策略必须落盘");
    }
}

impl Drop for EgressPolicyGuard {
    fn drop(&mut self) {
        crate::sandbox::policy_store::egress_guard::set_data_dir_for_test(
            self.previous_data_dir.clone(),
        );
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}
