//! 更新链路无头探针：在不起 WebView 的前提下执行壳里的真实更新命令。
//!
//! 为什么需要它：`update_preflight` / `download_update` / `install_downloaded_update`
//! 都是 `#[tauri::command]`，只能拿到 Tauri 运行时注入的 `AppHandle`。为了在
//! 自动化里真实验证「渠道不可达 / 清单坏 / 断网 / 安装失败 / 重启恢复」，这里
//! 构造一个**最小的 Tauri App**（只装 updater 插件、不创建窗口），把同一个
//! `AppHandle` 交给 `marguerite_gui_lib::update_probe_dispatch`，走的就是生产代码。
//!
//! 运行时的测试配置（仅本进程，不改 tauri.conf.json）：
//! - `MARGUERITE_UPDATE_PROBE_ENDPOINT`：覆盖更新清单地址（测试用本地 HTTP 渠道）
//! - `MARGUERITE_UPDATE_PROBE_PUBKEY`：覆盖验签公钥（测试渠道用自己的 minisign 密钥）
//! - `MARGUERITE_UPDATE_PROBE_INSECURE=1`：允许 http 端点（tauri 插件默认只允许 https）
//! - `MARGUERITE_UPDATE_PROBE_INSTALLER_ARGS_JSON`：追加给安装器的参数数组（JSON 字符串）
//!
//! 用法：`cargo run -p marguerite-gui --example update_probe -- <action>`
//! action ∈ check / preflight / download / install / recovery / rollback / dismiss

use serde_json::json;

/// `rollback_update` 会用 `start` 启动上一版本副本，不带参数。
/// 默认动作因此是「心跳」：真实进程起来后写一份可核对的心跳文件并存活数秒，
/// 用于证明回滚后的旧版本确实能启动，而不是只看到一个被 spawn 的 PID。
fn write_heartbeat_and_run() {
    let path = std::env::var("MARGUERITE_UPDATE_PROBE_HEARTBEAT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir().join("marguerite-update-probe-heartbeat.json"));
    let exe = std::env::current_exe()
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    let body = serde_json::json!({
        "ok": true,
        "kind": "heartbeat",
        "version": env!("CARGO_PKG_VERSION"),
        "pid": std::process::id(),
        "exe": exe,
        "startedAtMs": std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0),
    });
    let write_result = (|| -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("创建心跳目录失败: {error}"))?;
        }
        let text = serde_json::to_string_pretty(&body)
            .map_err(|error| format!("序列化心跳失败: {error}"))?;
        std::fs::write(&path, text).map_err(|error| format!("写入心跳文件失败: {error}"))
    })();
    match write_result {
        Ok(()) => println!(
            "{}",
            serde_json::to_string_pretty(&body).unwrap_or_default()
        ),
        Err(error) => println!(
            "{}",
            serde_json::json!({
                "ok": false,
                "kind": "heartbeat",
                "code": "heartbeat_write_failed",
                "error": error,
                "path": path.display().to_string(),
            })
        ),
    }
    // 保持存活 5 秒：启动器/回滚脚本有机会在线程表里看到这个进程。
    std::thread::sleep(std::time::Duration::from_secs(5));
}

fn main() {
    let action = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "heartbeat".to_string());
    if action == "heartbeat" {
        write_heartbeat_and_run();
        return;
    }
    let mut context = tauri::generate_context!();

    {
        let config = context.config_mut();
        let plugin = config
            .plugins
            .0
            .entry("updater".to_string())
            .or_insert_with(|| json!({}));
        if let Ok(endpoint) = std::env::var("MARGUERITE_UPDATE_PROBE_ENDPOINT") {
            plugin["endpoints"] = json!([endpoint]);
            eprintln!("[probe] endpoint override: {plugin}");
        }
        if let Ok(pubkey) = std::env::var("MARGUERITE_UPDATE_PROBE_PUBKEY") {
            plugin["pubkey"] = json!(pubkey);
        }
        if std::env::var("MARGUERITE_UPDATE_PROBE_INSECURE").as_deref() == Ok("1") {
            plugin["dangerousInsecureTransportProtocol"] = json!(true);
        }
        if let Ok(raw) = std::env::var("MARGUERITE_UPDATE_PROBE_INSTALLER_ARGS_JSON") {
            let args = match serde_json::from_str::<Vec<String>>(&raw) {
                Ok(args) => args,
                Err(error) => {
                    eprintln!("[probe] MARGUERITE_UPDATE_PROBE_INSTALLER_ARGS_JSON 无效: {error}");
                    std::process::exit(2);
                }
            };
            if let Some(obj) = plugin.as_object_mut() {
                let windows = obj
                    .entry("windows".to_string())
                    .or_insert_with(|| json!({}));
                if let Some(windows) = windows.as_object_mut() {
                    windows.insert("installerArgs".to_string(), json!(args));
                }
            }
        }
    }

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .build(context)
        .expect("构建探针 Tauri App 失败");
    let handle = app.handle().clone();

    let result =
        tauri::async_runtime::block_on(marguerite_gui_lib::update_probe_dispatch(handle, &action));
    println!(
        "{}",
        serde_json::to_string_pretty(&result).unwrap_or_else(|e| {
            format!("{{\"ok\":false,\"code\":\"serialize_failed\",\"error\":{e:?}}}")
        })
    );
    // 探针是一次性的：打印完结果立即退出，不进入事件循环。
    std::process::exit(0);
}
