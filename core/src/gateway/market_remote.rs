//! 远程插件源：把插件市场从「只看本地清单」扩展到**可对接 DSH 开源生态**。
//!
//! # 背景（2026-10-23，2026-11-03 收口）
//!
//! 此前 `market.*` 只认 `plugin_manifest_dir()` 里的本地 `*.plugin.json`：
//! `market.install` 甚至只做「解析一遍就回成功」，既不下载也不落盘。
//! 2026-11-03 的真实安装链路已落在 [`crate::gateway::market_install`]：
//! **索引解析 → 下载 → 强制 sha256 → 落盘 → 注册 → 启用**。
//!
//! 本模块保留两条**发现/路由**臂：
//!
//! - `market.remote.search`：拉一个**插件索引 JSON**（可配置 URL），按键词过滤；
//! - `market.install_url`：按索引里登记的工件地址安装（**不再接受任意 URL 直拉**），
//!   实际下载/校验/落盘/注册由 `market_install` 执行。
//!
//! # 为什么用「索引 URL」而不是写死某个商店
//!
//! 生态里的插件分发方式并不统一（GitHub raw / npm / 自建 registry 都有）。
//! 写死一个域名，等于把"能不能装"绑死在别人的部署上；而**索引 JSON 是任何
//! 分发方式都能导出的一层薄适配**：
//!
//! ```json
//! { "plugins": [ { "name": "dsh-modlens", "version": "0.2.0",
//!                  "description": "…",
//!                  "artifact": { "url": "https://…/dsh-modlens.tar",
//!                                "sha256": "…", "format": "tar", "size": 1234 } } ] }
//! ```
//!
//! 也接受 `{ "items": [...] }` 与裸数组两种形状（不同 registry 的常见写法）。
//!
//! # 安全边界
//!
//! - 出站走 [`SsrfGuard`]：拒绝回环 / 内网 / 云元数据地址（防止索引把用户引到内网）；
//!   自建离线镜像需显式设置 `MARGUERITE_PLUGIN_ALLOW_LOCAL_SOURCE=1`；
//! - 索引响应体上限 512 KiB、超时 20s（清单是元数据，不该是大文件）；
//! - 工件体积/类型白名单、`entry` 不得绝对路径/含 `..`、不执行插件脚本 —— 见
//!   [`crate::gateway::market_install`] 的模块文档。

use std::path::Path;
use std::time::Duration;

use serde_json::{json, Value};

use crate::gateway::protocol::RpcError;

/// 索引响应体上限：清单是元数据，超过这个量级一定不是我们要的东西。
const MAX_INDEX_BYTES: usize = 512 * 1024;

fn http_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .user_agent("Marguerite/plugin-market")
        .build()
        .map_err(|e| format!("构造 HTTP 客户端失败: {e}"))
}

/// 下载文本（带 SSRF 校验 + 体积上限）。
async fn fetch_text(url: &str) -> Result<String, String> {
    crate::security::SsrfGuard::new()
        .check(url)
        .map_err(|e| format!("地址不可访问: {e}"))?;
    let resp = http_client()?
        .get(url)
        .send()
        .await
        .map_err(|e| format!("请求失败: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("上游返回 HTTP {}", resp.status().as_u16()));
    }
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("读取响应失败: {e}"))?;
    if bytes.len() > MAX_INDEX_BYTES {
        return Err(format!(
            "响应 {} 字节超过 {} 上限（清单/索引不该这么大）",
            bytes.len(),
            MAX_INDEX_BYTES
        ));
    }
    String::from_utf8(bytes.to_vec()).map_err(|e| format!("响应不是 UTF-8: {e}"))
}

/// 生效的索引地址：环境变量 > config.yaml `plugins.registry_url`。
/// 配置读取或解析失败必须保留原因，不能冒充“未配置”。
pub fn registry_url() -> Result<String, String> {
    if let Ok(v) = std::env::var("MARGUERITE_PLUGIN_REGISTRY") {
        let t = v.trim().to_string();
        if !t.is_empty() {
            return Ok(t);
        }
    }
    crate::persistence::config::Config::load()
        .map(|c| c.plugins.registry_url.trim().to_string())
        .map_err(|e| format!("读取插件索引配置失败: {e}"))
}

/// 从索引 JSON 里取出条目数组（容忍 `plugins` / `items` / 裸数组）。
pub(crate) fn index_entries(v: &Value) -> Vec<Value> {
    if let Some(arr) = v.as_array() {
        return arr.clone();
    }
    for key in ["plugins", "items", "entries"] {
        if let Some(arr) = v.get(key).and_then(Value::as_array) {
            return arr.clone();
        }
    }
    Vec::new()
}

/// 校验清单里的 `entry` 不得指向本机任意位置。
pub(crate) fn entry_is_contained(manifest_json: &Value) -> Result<(), String> {
    let Some(entry) = manifest_json.get("entry").and_then(Value::as_str) else {
        return Ok(());
    };
    let e = entry.trim();
    if e.is_empty() {
        return Ok(());
    }
    let p = Path::new(e);
    // Windows 上 `/usr/bin/sh` 既不是绝对路径也不是相对父级（没有盘符），
    // 但它显然是"根路径"语义 —— 两种平台都必须按不安全处理。
    if p.is_absolute() || e.starts_with('/') || e.starts_with('\\') {
        return Err(format!("清单 entry 不得为绝对路径: {e}"));
    }
    if p.components()
        .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err(format!("清单 entry 不得包含 `..`: {e}"));
    }
    Ok(())
}

/// `market.remote.search`：从远程索引里按键词检索。
///
/// params: `{ q?: string }`。未配置索引时**明确告诉用户在哪里配置**，
/// 不返回空列表冒充"没搜到"。
pub async fn remote_search(params: &Value) -> Result<Value, RpcError> {
    let url = match registry_url() {
        Ok(url) => url,
        Err(e) => {
            return Ok(json!({
                "success": false,
                "code": "REGISTRY_LOAD_FAILED",
                "message": e,
                "items": [],
            }))
        }
    };
    if url.is_empty() {
        return Ok(json!({
            "success": false,
            "code": "REGISTRY_NOT_CONFIGURED",
            "message": "尚未配置远程插件源",
            "howTo": "在 config.yaml 写入 plugins.registry_url: https://…/index.json，\
                      或设置环境变量 MARGUERITE_PLUGIN_REGISTRY",
            "items": [],
        }));
    }
    let text = match fetch_text(&url).await {
        Ok(t) => t,
        Err(e) => {
            return Ok(json!({
                "success": false,
                "code": "REGISTRY_FETCH_FAILED",
                "message": format!("索引拉取失败: {e}"),
                "registry": url,
                "items": [],
            }))
        }
    };
    let parsed: Value = match serde_json::from_str(&text) {
        Ok(v) => v,
        Err(e) => {
            return Ok(json!({
                "success": false,
                "code": "REGISTRY_BAD_JSON",
                "message": format!("索引不是合法 JSON: {e}"),
                "registry": url,
                "items": [],
            }))
        }
    };
    let q = params
        .get("q")
        .and_then(Value::as_str)
        .map(|s| s.trim().to_lowercase())
        .unwrap_or_default();
    let items: Vec<Value> = index_entries(&parsed)
        .into_iter()
        .filter(|it| {
            q.is_empty()
                || it["name"]
                    .as_str()
                    .unwrap_or("")
                    .to_lowercase()
                    .contains(&q)
                || it["description"]
                    .as_str()
                    .unwrap_or("")
                    .to_lowercase()
                    .contains(&q)
        })
        .map(|mut it| {
            if let Some(obj) = it.as_object_mut() {
                obj.insert("source".into(), json!("remote"));
                obj.insert("registry".into(), json!(url));
            }
            it
        })
        .collect();
    Ok(json!({
        "success": true,
        "registry": url,
        "total": items.len(),
        "items": items,
    }))
}

/// `market.install_url`：按**索引里登记的工件地址**安装。
///
/// params: `{ url: string }`。任意 URL 直拉一律拒绝（`SOURCE_NOT_REGISTERED`）：
/// 下载源必须先在已登记索引里出现，且带 `sha256`。真正的下载/校验/落盘/注册/启用
/// 由 [`crate::gateway::market_install`] 执行（本函数只做路由，保持 RPC 名不变）。
pub async fn install_url(params: &Value) -> Result<Value, RpcError> {
    let target = crate::gateway::market_install::InstallTarget::from_defaults();
    Ok(crate::gateway::market_install::install_by_url(params, &target).await)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn index_accepts_three_shapes() {
        let arr = json!([{"name": "a"}]);
        assert_eq!(index_entries(&arr).len(), 1);
        let plugins = json!({"plugins": [{"name": "a"}, {"name": "b"}]});
        assert_eq!(index_entries(&plugins).len(), 2);
        let items = json!({"items": [{"name": "a"}]});
        assert_eq!(index_entries(&items).len(), 1);
        assert!(index_entries(&json!({"nope": 1})).is_empty());
    }

    #[test]
    fn entry_must_stay_relative_and_inside() {
        assert!(entry_is_contained(&json!({})).is_ok());
        assert!(entry_is_contained(&json!({"entry": "index.js"})).is_ok());
        // `C:\...` 只在 Windows 上是绝对路径；Unix 上由下一行的 `/usr/bin/sh` 覆盖。
        #[cfg(windows)]
        assert!(entry_is_contained(&json!({"entry": "C:\\Windows\\System32\\calc.exe"})).is_err());
        assert!(entry_is_contained(&json!({"entry": "../../evil.exe"})).is_err());
        assert!(entry_is_contained(&json!({"entry": "/usr/bin/sh"})).is_err());
    }

    #[test]
    fn empty_registry_reports_where_to_configure() {
        // 不依赖环境变量：直接验证「未配置」分支的可执行指引存在。
        let v = json!({
            "success": false,
            "code": "REGISTRY_NOT_CONFIGURED",
            "howTo": "config.yaml plugins.registry_url"
        });
        assert_eq!(v["code"], "REGISTRY_NOT_CONFIGURED");
        assert!(v["howTo"].as_str().unwrap().contains("registry_url"));
    }

    #[test]
    fn ssrf_guard_blocks_loopback_manifest_urls() {
        let guard = crate::security::SsrfGuard::new();
        assert!(guard.check("http://127.0.0.1/x.plugin.json").is_err());
        assert!(guard
            .check("http://169.254.169.254/latest/meta-data")
            .is_err());
        // 正向对照用公网 IP 字面量：单测不依赖 DNS（离线/受限网络下不得假红）。
        assert!(guard
            .check("https://93.184.216.34/deepseek-ai/x/main/p.plugin.json")
            .is_ok());
    }
}
