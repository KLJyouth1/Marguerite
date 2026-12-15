//! BYOK 密钥管理（Phase H3）— AES-256-GCM 加密 + 环境变量回退链 + 0600 落盘
//!
//! 设计原则（用户 2026-08-05 决议 D-03：本地模型仅 custom 接入点，不预内置）：
//! - API Key 默认**不落盘明文**；优先走环境变量 `MARGUERITE_API_KEY`（按档案 ID 优先）。
//! - 确需持久化时，用 AES-256-GCM 令牌（Fernet 风格：随机 12 字节 nonce + 密文，base64url）加密后存 `models.json`；
//!   主密钥单独落 `model.key`（0600）。
//! - 采用纯 Rust `aes-gcm`（RustCrypto），无 openssl/C 依赖，Windows MSVC 可直接编译。
//! - 解密失败（密钥不匹配 / token 损坏）明确报错，绝不静默回退为空。

use std::path::Path;

use anyhow::{anyhow, Result};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use rand::rngs::OsRng;
use rand::RngCore;

use aes_gcm::aead::Aead;
use aes_gcm::aead::KeyInit;
use aes_gcm::{Aes256Gcm, Key, Nonce};

use crate::persistence::config::Config;

/// 令牌前缀（用于判定一个字符串是否已是加密令牌）
const TOKEN_PREFIX: &str = "mg1:";
/// nonce 长度（AES-GCM 标准 96-bit）
const NONCE_LEN: usize = 12;
/// 主密钥长度（AES-256）
const KEY_LEN: usize = 32;

/// 主密钥文件路径（`~/.marguerite/model.key`，0600）
pub fn key_path() -> std::path::PathBuf {
    crate::persistence::config::Config::config_dir().join("model.key")
}

/// 生成新的主密钥（base64url 编码的 32 字节）
pub fn generate_key() -> String {
    let mut raw = [0u8; KEY_LEN];
    OsRng.fill_bytes(&mut raw);
    URL_SAFE_NO_PAD.encode(raw)
}

/// 用显式密钥加密（供测试与显式调用）。输出 `mg1:<base64url(nonce||ciphertext)>`
pub fn encrypt_with_key(plain: &str, key_b64: &str) -> Result<String> {
    if plain.is_empty() {
        return Ok(String::new());
    }
    let raw = decode_key(key_b64)?;
    let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&raw));
    let mut nonce_bytes = [0u8; NONCE_LEN];
    OsRng.fill_bytes(&mut nonce_bytes);
    let nonce = Nonce::from_slice(&nonce_bytes);
    let ct = cipher
        .encrypt(nonce, plain.as_bytes())
        .map_err(|_| anyhow!("AES-GCM 加密失败"))?;
    let mut blob = Vec::with_capacity(NONCE_LEN + ct.len());
    blob.extend_from_slice(&nonce_bytes);
    blob.extend_from_slice(&ct);
    Ok(format!("{TOKEN_PREFIX}{}", URL_SAFE_NO_PAD.encode(blob)))
}

/// 用显式密钥解密（供测试与显式调用）
pub fn decrypt_with_key(token: &str, key_b64: &str) -> Result<String> {
    if token.is_empty() {
        return Ok(String::new());
    }
    if !is_encrypted(token) {
        // 明文直通（兼容未加密的存量字段）
        return Ok(token.to_string());
    }
    let raw = decode_key(key_b64)?;
    let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&raw));
    let blob = URL_SAFE_NO_PAD
        .decode(token.strip_prefix(TOKEN_PREFIX).unwrap())
        .map_err(|_| anyhow!("api_key token 解码失败（格式损坏）"))?;
    if blob.len() < NONCE_LEN {
        return Err(anyhow!("api_key token 长度不足"));
    }
    let (nonce_b, ct) = blob.split_at(NONCE_LEN);
    let nonce = Nonce::from_slice(nonce_b);
    let plain = cipher
        .decrypt(nonce, ct)
        .map_err(|_| anyhow!("api_key 解密失败（密钥不匹配或 token 损坏）"))?;
    String::from_utf8(plain).map_err(|_| anyhow!("api_key 解密后非 UTF-8"))
}

/// 加载主密钥（P0-2 起为「用户主口令 + PBKDF2 派生的 32 字节密钥」，经 [`crate::vault`]）。
///
/// 兼容旧签名保留函数名，但语义从「加载或随机生成」改为「**仅加载**」：
/// Vault 未初始化（无 `vault.json`）时返回明确可诊断错误——**绝不静默回退为空密钥**。
/// 首启须先经 `vault::set_master_passphrase` 显式设置主口令。
pub fn load_or_create_master_key() -> Result<String> {
    crate::vault::load_master_key()
}

/// 加密 API Key（使用主密钥，结果可直接存 `models.json`）
pub fn encrypt_api_key(plain: &str) -> Result<String> {
    if plain.is_empty() {
        return Ok(String::new());
    }
    let key = load_or_create_master_key()?;
    encrypt_with_key(plain, &key)
}

/// 解密 API Key（使用主密钥；明文直通）
pub fn decrypt_api_key(token: &str) -> Result<String> {
    if token.is_empty() || !is_encrypted(token) {
        return Ok(token.to_string());
    }
    let key = load_or_create_master_key()?;
    decrypt_with_key(token, &key)
}

/// 判定字符串是否为加密令牌
pub fn is_encrypted(s: &str) -> bool {
    s.starts_with(TOKEN_PREFIX)
}

/// 文件权限收紧为 0600（仅属主读写）。
/// Unix 直接 chmod；Windows 无等价 owner-only ACL，尽力保留文件存在态。
pub fn chmod_0600(path: &Path) -> Result<()> {
    // 唯一实现放在 `persistence`：令牌 / `.env` / 凭据台账与之共用同一口径，
    // 免得两处各自维护一份「什么算 0600」而在某个平台悄悄漂移。
    crate::persistence::harden_private_file(path)
        .map_err(|e| anyhow!("chmod 0600 {}: {}", path.display(), e))
}

/// 该端点是否**不需要 API Key**（本地推理服务：Ollama / LM Studio / vLLM 回环）。
///
/// # 为什么必须是一个共享判据（2026-10-21 修）
///
/// 「没有密钥」曾被四处当成「没配置」的代理判据，于是本地模型被系统性误判：
/// · `doctor::connectivity` → `model_api` 恒 DEGRADED；
/// · `onboarding_status` → `llmConfigured=false` → 设置页横幅「需要配置」；
/// · `chat::api_key_gate` → 拒发消息（这一处早已豁免，其余三处没跟上）；
/// · `llm_profile` 建档案时 → kind 被记成 `cloud`（需要密钥的云服务）。
/// 用户视角就是「本地模型明明就绪，却一直让我配置服务商」。
///
/// 判据（2026-10-22 修正后的窄口径）：
///
/// 1. 本地推理运行时（`ollama` / `lmstudio` / `llama.cpp` …）→ 免密钥，与地址无关；
/// 2. **已知云厂商**（`deepseek` / `openai` …，**不含 `custom`**）→ 一律需要密钥，
///    即使 `base_url` 指向回环 —— 那通常是企业出口代理、本地反向代理、缓存代理
///    或测试 mock，它们后面仍然要鉴权；
/// 3. 其余（含 `custom` 与空 provider）→ 回环即视为本地服务器（免密钥）。
///
/// **新增任何「是否需要凭据」的判断都必须调用本函数**，不得再抄一份 host 列表。
///
/// # 为什么不是直接复用 `router::is_local_model_endpoint`
///
/// 试过，且**被测试抓回来了**：`keyless_endpoint_table` 断言
/// `custom + http://127.0.0.1:1234/v1` 必须免密钥 —— 那是 LM Studio / llama.cpp
/// 的典型配置。而 `is_local_model_endpoint` 把 `custom` 归为云端（路由侧刻意如此，
/// 避免把用户自定义端点钉住不被静态路由改写）。两个判据**语义本就不同**，
/// 强行合并会一边修好、另一边回归。
///
/// # 旧实现的问题（本次修正的对象）
///
/// 旧实现是 `provider == "ollama" || is_loopback_endpoint(base_url)` ——
/// 它把「回环」直接等同于「免密钥」，于是 `deepseek` 指向 `127.0.0.1`（代理 / mock）
/// 也被判成免密钥，深度检查被跳过。实测后果：`doctor::tests` 里
/// `check_model_api_probe_on_valid_key_is_ok` 与
/// `check_model_api_probe_on_rejects_bad_key_without_leaking_it` 两条**一直失败**
/// （mock 只能绑回环），而 clippy 长期是红的、测试套件没人跑完，失败长期无人发现。
/// 是否为**具名本地推理运行时**（`ollama` / `lmstudio` / `llama.cpp` …）。
///
/// 与 [`is_keyless_endpoint`] 的关键区别：后者还把 `custom + 回环` 判为免密钥，
/// 但那可能是云端出口代理（S2 泄露场景），需要 `api_key_gate` 的「未绑定全局 key」
/// fail-closed 守卫兜底；而本函数命中的是**具名本地运行时**，其后绝无云端鉴权，
/// 一把未绑定的全局云 key 与它无关。因此 gate 必须豁免它们，否则「配过云 key
/// 再切本地 ollama」会被误拦，且错误给出的绑定路径反而会把云 key 泄给本地端点。
///
/// host 列表的**单一真源**：[`is_keyless_endpoint`] 复用本函数，禁止再抄一份。
pub fn is_local_runtime(provider: &str) -> bool {
    matches!(
        provider.trim().to_ascii_lowercase().as_str(),
        "ollama"
            | "llamacpp"
            | "llama.cpp"
            | "llama_cpp"
            | "lmstudio"
            | "koboldcpp"
            | "local"
            | "ggml"
            | "opencode"
            | "tabby"
    )
}

pub fn is_keyless_endpoint(provider: &str, base_url: &str) -> bool {
    let p = provider.trim().to_ascii_lowercase();
    // 1) 本地推理运行时：与地址无关
    if is_local_runtime(&p) {
        return true;
    }
    // 2) 已知云厂商（custom 除外）：即使在回环也要鉴权
    if p != "custom" && crate::model::router::is_known_cloud_provider(&p) {
        return false;
    }
    // 3) 其余：回环即本地服务器
    crate::model::router::is_loopback_endpoint(base_url)
}

/// 把端点 URL 归一化成可比较的身份串（去掉首尾空白与尾部 `/`，统一小写）。
///
/// 只用于**归属比较**，不参与实际请求 URL 的拼接。
pub fn normalize_endpoint(base_url: &str) -> String {
    base_url.trim().trim_end_matches('/').to_ascii_lowercase()
}

/// 档案归属标记：`profile:<档案 id>`。
pub fn binding_token_for_profile(profile_id: &str) -> String {
    format!("profile:{}", profile_id.trim())
}

/// 端点归属标记：`endpoint:<归一化 base_url>`，仅无档案的 config-only 场景使用。
pub fn binding_token_for_endpoint(base_url: &str) -> String {
    format!("endpoint:{}", normalize_endpoint(base_url))
}

/// 密钥解析过程中发现的可诊断问题。
///
/// 这里只描述事实与修复路径，不在这里决定 RPC 错误码映射之外的任何行为；
/// 网关层按 [`KeyIssue::code`] 返回给客户端。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyIssue {
    /// 存在全局密钥 `MARGUERITE_API_KEY`，但它没有绑定到当前档案/端点（或绑定在别处）。
    /// 按 fail-closed 处理：不得把这把 key 发给未绑定的端点。
    UnboundGlobalKey {
        profile_id: String,
        base_url: String,
        binding: Option<String>,
        legacy_provider_marker: Option<String>,
    },
}

impl KeyIssue {
    /// 明确错误码：客户端据此提示「去绑定」而不是笼统的“没配置”。
    pub const CODE: &'static str = "API_KEY_UNBOUND";

    pub fn code(&self) -> &'static str {
        Self::CODE
    }

    /// 面向用户的诊断文本：说明拒绝了什么、为什么、以及**绑到哪个档案**。
    pub fn message(&self) -> String {
        match self {
            KeyIssue::UnboundGlobalKey {
                profile_id,
                base_url,
                binding,
                legacy_provider_marker,
            } => {
                let target = if profile_id.trim().is_empty() {
                    format!("端点 {}（当前没有生效档案）", base_url)
                } else {
                    format!("档案 '{}'（端点 {}）", profile_id, base_url)
                };
                let profile_token = if profile_id.trim().is_empty() {
                    String::new()
                } else {
                    binding_token_for_profile(profile_id)
                };
                let endpoint_token = binding_token_for_endpoint(base_url);
                let mut msg = format!(
                    "检测到全局密钥 MARGUERITE_API_KEY，但它没有绑定到当前{target}。\
为避免把别家 provider 的密钥发到该端点，本次请求已按 fail-closed 拒绝。\
绑定方式（任选其一）：① 在桌面端设置页把密钥保存到该档案（会写入分槽 {}）；\
② 在 .env 写入 MARGUERITE_API_KEY_BINDING={}；\
③ 单端点场景可写 MARGUERITE_API_KEY_BINDING={}",
                    if profile_id.trim().is_empty() {
                        "MARGUERITE_API_KEY_<档案ID>".to_string()
                    } else {
                        Config::env_slot_name(profile_id)
                    },
                    if profile_token.is_empty() {
                        "<profile:档案ID>"
                    } else {
                        profile_token.as_str()
                    },
                    endpoint_token,
                );
                if let Some(legacy) = legacy_provider_marker {
                    if !legacy.trim().is_empty() {
                        msg.push_str(&format!(
                            "。注意：检测到旧标记 MARGUERITE_API_KEY_PROVIDER={}，\
该标记按 provider 标签判定、无法区分同标签的不同端点，已停用",
                            legacy.trim()
                        ));
                    }
                }
                if let Some(b) = binding {
                    if !b.trim().is_empty() {
                        msg.push_str(&format!("（当前 MARGUERITE_API_KEY_BINDING={}）", b.trim()));
                    }
                }
                msg
            }
        }
    }
}

/// 一次密钥解析的完整结果（key + 来源 + 可诊断问题）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyResolution {
    pub key: String,
    pub source: String,
    pub issue: Option<KeyIssue>,
}

fn resolved(key: String, source: &str) -> KeyResolution {
    KeyResolution {
        key,
        source: source.to_string(),
        issue: None,
    }
}

/// **唯一**的密钥解析实现（配置层与会话层都必须调用它，禁止再复制判定逻辑）。
///
/// 优先级：
/// 1. 调用方显式传入；
/// 2. 档案声明的 `api_key_env`；
/// 3. 档案专属槽 `MARGUERITE_API_KEY_<档案ID>`；
/// 4. 全局槽 `MARGUERITE_API_KEY`——**仅当** `MARGUERITE_API_KEY_BINDING` 精确绑定到
///    当前 `profile:<id>` 或当前 `endpoint:<base_url>` 时才可用；
/// 5. 档案内密文/明文回退。
///
/// 全局槽未绑定（含升级前只有全局 key、没有标记的形态）→ **fail-closed**：
/// 返回空 key + [`KeyIssue::UnboundGlobalKey`]，由网关回 `API_KEY_UNBOUND` 并给出绑定路径。
pub fn resolve_api_key_checked(
    profile_id: &str,
    _provider: &str,
    base_url: &str,
    stored: &str,
    stored_env: &str,
    explicit: Option<&str>,
) -> KeyResolution {
    if let Some(e) = explicit {
        if !e.is_empty() {
            return resolved(e.to_string(), "explicit");
        }
    }
    let dotenv = Config::read_env_vars();
    let lookup = |name: &str| -> Option<String> {
        if let Ok(v) = std::env::var(name) {
            if !v.is_empty() {
                return Some(v);
            }
        }
        dotenv.get(name).filter(|v| !v.is_empty()).cloned()
    };

    // 0) 档案声明的环境变量名：用户显式选择的来源，必须压过残留的分槽值，
    //    否则「从手填密钥切到环境变量引用」后旧分槽会继续生效（切了等于没切）。
    let declared_env = stored_env.trim();
    if !declared_env.is_empty() {
        if let Some(v) = lookup(declared_env) {
            return resolved(v, declared_env);
        }
    }

    // 1) 档案专属槽：多 provider 共存的关键，永远优先于全局槽。
    //    无档案 id 时不拼槽名（否则会撞上 `MARGUERITE_API_KEY_` 这种空后缀键）。
    if !profile_id.trim().is_empty() {
        let slot = Config::env_slot_name(profile_id);
        if let Some(v) = lookup(&slot) {
            return resolved(v, &slot);
        }
    }

    // 2) 全局槽：必须精确绑定到档案 id 或端点。
    //    不再用 provider 标签判定——`custom` 是大量第三方端点的共用标签，
    //    标签相同不代表密钥同源（会把 A 家 key 发到 B 家端点）。
    let binding = lookup(Config::ENV_KEY_BINDING)
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty());
    let global = lookup("MARGUERITE_API_KEY");
    let mut issue = None;
    if let Some(key) = global {
        let profile_token = if profile_id.trim().is_empty() {
            None
        } else {
            Some(binding_token_for_profile(profile_id))
        };
        let endpoint_token = if base_url.trim().is_empty() {
            None
        } else {
            Some(binding_token_for_endpoint(base_url))
        };
        let bound = match binding.as_deref() {
            Some(b) if profile_token.as_deref() == Some(b) => true,
            Some(b) if endpoint_token.as_deref() == Some(b) => true,
            _ => false,
        };
        if bound {
            return resolved(key, "MARGUERITE_API_KEY");
        }
        issue = Some(KeyIssue::UnboundGlobalKey {
            profile_id: profile_id.trim().to_string(),
            base_url: base_url.trim().to_string(),
            binding,
            legacy_provider_marker: lookup(Config::ENV_KEY_PROVIDER_MARKER),
        });
    }

    if is_encrypted(stored) {
        if let Ok(p) = decrypt_api_key(stored) {
            return resolved(p, "stored");
        }
    }
    if !stored.is_empty() {
        return resolved(stored.to_string(), "stored");
    }
    KeyResolution {
        key: String::new(),
        source: String::new(),
        issue,
    }
}

pub fn resolve_api_key(
    profile_id: &str,
    provider: &str,
    base_url: &str,
    stored: &str,
    stored_env: &str,
    explicit: Option<&str>,
) -> String {
    resolve_api_key_checked(profile_id, provider, base_url, stored, stored_env, explicit).key
}

/// [`resolve_api_key`] 的带来源版本：返回 `(密钥, 来源)`。
///
/// 来源取值：`"explicit"`（调用方显式传入）、实际命中的**环境变量名**
/// （档案声明名 / 分槽名 / `MARGUERITE_API_KEY`）、`"stored"`（密文或明文回退）、
/// 空串（完全无凭据）。
///
/// 设置页需要如实告诉用户「读的是哪个变量」。若在调用方另写一份判定逻辑，
/// 迟早会与解析链分叉（UI 说读 A、引擎实际读 B）；因此来源信息必须由
/// **同一条解析链**产出。
pub fn resolve_api_key_with_source(
    profile_id: &str,
    provider: &str,
    base_url: &str,
    stored: &str,
    stored_env: &str,
    explicit: Option<&str>,
) -> (String, String) {
    let r = resolve_api_key_checked(profile_id, provider, base_url, stored, stored_env, explicit);
    (r.key, r.source)
}

/// 只做诊断：当前档案/端点是否存在「全局 key 未绑定」的问题。
///
/// 网关的 api_key_gate 用它把“静默无 Authorization”变成 `API_KEY_UNBOUND` + 绑定路径。
pub fn diagnose_key_issue(profile_id: &str, provider: &str, base_url: &str) -> Option<KeyIssue> {
    resolve_api_key_checked(profile_id, provider, base_url, "", "", None).issue
}

/// 解码 base64url 主密钥并校验长度
fn decode_key(key_b64: &str) -> Result<Vec<u8>> {
    let raw = URL_SAFE_NO_PAD
        .decode(key_b64.trim())
        .map_err(|_| anyhow!("主密钥格式无效（非 base64url）"))?;
    if raw.len() != KEY_LEN {
        return Err(anyhow!("主密钥长度无效（应为 32 字节）"));
    }
    Ok(raw)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::test_serialization::{lock_blocking, unique_temp_path, EnvVarGuard};

    /// 串行化所有会读写进程级环境变量（`MARGUERITE_API_KEY*`）的测试。
    fn lock_tests() -> tokio::sync::MutexGuard<'static, ()> {
        lock_blocking()
    }

    #[test]
    fn test_encrypt_decrypt_roundtrip() {
        let key = generate_key();
        let token = encrypt_with_key("sk-secret-123", &key).unwrap();
        assert!(is_encrypted(&token));
        let plain = decrypt_with_key(&token, &key).unwrap();
        assert_eq!(plain, "sk-secret-123");
    }

    #[test]
    fn test_decrypt_wrong_key_fails() {
        let k1 = generate_key();
        let k2 = generate_key();
        let token = encrypt_with_key("topsecret", &k1).unwrap();
        assert!(decrypt_with_key(&token, &k2).is_err());
    }

    #[test]
    fn test_empty_passthrough() {
        let k = generate_key();
        assert_eq!(encrypt_with_key("", &k).unwrap(), "");
        assert_eq!(decrypt_with_key("", &k).unwrap(), "");
    }

    #[test]
    fn test_plaintext_decrypt_passthrough() {
        // 非令牌字符串解密时直通，不报错
        let k = generate_key();
        assert_eq!(decrypt_with_key("plain-k", &k).unwrap(), "plain-k");
    }

    #[test]
    fn test_resolve_prefers_explicit() {
        let _guard = lock_tests();
        let _env = EnvVarGuard::set("MARGUERITE_API_KEY", "env-global");
        let r = resolve_api_key(
            "deepseek-chat",
            "deepseek",
            "",
            "stored",
            "",
            Some("explicit-k"),
        );
        assert_eq!(r, "explicit-k");
    }

    #[test]
    fn test_resolve_env_fallback() {
        let _guard = lock_tests();
        let _env = EnvVarGuard::set("MARGUERITE_API_KEY_MY_MODEL", "env-per-profile");
        let r = resolve_api_key("my-model", "custom", "", "stored", "", None);
        assert_eq!(r, "env-per-profile");
    }

    /// 每个用例独立的配置目录（thread-local override），避免读写真实 `~/.marguerite`。
    fn isolated_dir() -> std::path::PathBuf {
        let dir = unique_temp_path("byok");
        std::fs::create_dir_all(&dir).unwrap();
        Config::set_config_dir_override(dir.clone());
        dir
    }

    /// 清空可能存在的进程级密钥键，确保断言只反映 `.env` 的内容。
    fn clear_process_env() -> Vec<EnvVarGuard> {
        [
            "MARGUERITE_API_KEY",
            "MARGUERITE_API_KEY_PROVIDER",
            "MARGUERITE_API_KEY_BINDING",
            "MARGUERITE_API_KEY_X",
            "MARGUERITE_API_KEY_DEEPSEEK_PRIMARY",
            "MARGUERITE_API_KEY_OPENAI_PRIMARY",
            "MARGUERITE_TEST_DECLARED_KEY",
        ]
        .into_iter()
        .map(EnvVarGuard::remove)
        .collect()
    }

    #[test]
    fn test_resolve_stored_plaintext() {
        let _guard = lock_tests();
        let dir = isolated_dir();
        let _env = clear_process_env();
        // cwd 下的 `core/.env` 可能带真实全局密钥：写入不匹配的归属标记，
        // 明确验证「无槽可用时回退 stored 明文」而不是被环境污染。
        Config::write_env_key_for("__other__", "sk-from-other-provider");
        let r = resolve_api_key("x", "x", "", "stored-plain", "", None);
        assert_eq!(r, "stored-plain");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// 根因回归：写入 `.env` 的档案分槽必须能被解析出来（旧实现只读进程环境变量）。
    #[test]
    fn test_resolve_reads_slot_written_to_dotenv() {
        let _guard = lock_tests();
        let dir = isolated_dir();
        let _env = clear_process_env();
        assert!(Config::write_env_key_slot("deepseek-primary", "sk-deepseek-file").is_some());
        assert_eq!(
            resolve_api_key("deepseek-primary", "deepseek", "", "", "", None),
            "sk-deepseek-file"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    /// 多 provider 并存：两家密钥互不覆盖，删一家不影响另一家。
    #[test]
    fn test_two_providers_keep_their_own_keys() {
        let _guard = lock_tests();
        let dir = isolated_dir();
        let _env = clear_process_env();

        assert!(Config::write_env_key_slot("deepseek-primary", "sk-ds").is_some());
        assert!(Config::write_env_key_slot("openai-primary", "sk-oa").is_some());
        // 全局槽写入旧式 provider 标记：新解析链把它视为“未绑定”，
        // 用于验证删除 DeepSeek 分槽后不会串用别家密钥。
        assert!(Config::write_env_key_for("openai", "sk-global-oa").is_some());

        assert_eq!(
            resolve_api_key("deepseek-primary", "deepseek", "", "", "", None),
            "sk-ds"
        );
        assert_eq!(
            resolve_api_key("openai-primary", "openai", "", "", "", None),
            "sk-oa"
        );

        // 删掉 DeepSeek 的分槽：OpenAI 的分槽必须原样保留
        assert!(Config::remove_env_key_slot("deepseek-primary"));
        assert_eq!(
            resolve_api_key("openai-primary", "openai", "", "", "", None),
            "sk-oa"
        );
        // DeepSeek 此时无可用密钥（全局槽未绑定到任何档案，必须拒绝复用）
        assert_eq!(
            resolve_api_key("deepseek-primary", "deepseek", "", "", "", None),
            ""
        );

        let content = std::fs::read_to_string(dir.join(".env")).unwrap();
        assert!(
            content.contains("MARGUERITE_API_KEY_OPENAI_PRIMARY=sk-oa"),
            "{content}"
        );
        assert!(
            content.contains("MARGUERITE_API_KEY_PROVIDER=openai"),
            "{content}"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    /// 跨域泄漏护栏（修复后口径）：全局密钥只能被 `MARGUERITE_API_KEY_BINDING`
    /// 精确绑定到的档案/端点使用；provider 标签不再具备任何放行能力。
    #[test]
    fn test_global_key_requires_explicit_binding() {
        let _guard = lock_tests();
        let dir = isolated_dir();
        let _env = clear_process_env();
        let env_path = dir.join(".env");

        // 旧式 provider 标记：不再放行（两家都拿不到）。
        assert!(Config::write_env_key_for("deepseek", "sk-global-ds").is_some());
        assert_eq!(
            resolve_api_key("deepseek-primary", "deepseek", "", "", "", None),
            "",
            "旧式 provider 标记不足以证明密钥归属"
        );
        assert_eq!(
            resolve_api_key("openai-primary", "openai", "", "", "", None),
            "",
            "A 家的全局密钥不得发给 B 家"
        );

        // 精确绑定到档案：只有该档案能拿到。
        assert!(Config::write_env_var_to(
            &env_path,
            Config::ENV_KEY_BINDING,
            &binding_token_for_profile("deepseek-primary")
        )
        .is_some());
        assert_eq!(
            resolve_api_key("deepseek-primary", "deepseek", "", "", "", None),
            "sk-global-ds"
        );
        assert_eq!(
            resolve_api_key("openai-primary", "openai", "", "", "", None),
            ""
        );

        // 端点绑定（无档案的 config-only 场景）：尾部斜杠归一化后仍匹配。
        assert!(Config::write_env_var_to(
            &env_path,
            Config::ENV_KEY_BINDING,
            &binding_token_for_endpoint("https://api.example.com/v1")
        )
        .is_some());
        assert_eq!(
            resolve_api_key("", "custom", "https://api.example.com/v1/", "", "", None),
            "sk-global-ds"
        );
        assert_eq!(
            resolve_api_key("", "custom", "https://api.other.com/v1", "", "", None),
            ""
        );

        let _ = std::fs::remove_dir_all(dir);
    }

    /// 回归护栏（2026-11-16 修复）：升级前的 `.env` 只有全局槽 `MARGUERITE_API_KEY`、
    /// 没有 `MARGUERITE_API_KEY_BINDING` 时，必须 **fail-closed**：
    /// 任何档案/端点都解析不到这把 key，并返回可诊断的 `API_KEY_UNBOUND`。
    ///
    /// 修复前行为（已由抓包证实）：`MARGUERITE_API_KEY=CANARY…`、active 档案
    /// `b-custom(provider=custom)` 时，B 的端点收到 `Authorization: Bearer CANARY…`。
    #[test]
    fn global_key_without_owner_marker_must_not_leak_to_other_provider() {
        let _guard = lock_tests();
        let dir = isolated_dir();
        let _env = clear_process_env();
        // 模拟升级前的真实 `.env` 形态：只有一把全局密钥，没有任何归属标记。
        assert!(Config::write_env_var_to(
            &dir.join(".env"),
            "MARGUERITE_API_KEY",
            "CANARY-NOT-A-REAL-KEY"
        )
        .is_some());

        let r = resolve_api_key_checked(
            "b-custom",
            "custom",
            "http://127.0.0.1:8799/v1",
            "",
            "",
            None,
        );
        assert!(
            r.key.is_empty(),
            "无归属标记的全局密钥不能被任意 provider 复用（A 家 key 发给 B 家）"
        );
        let issue = r.issue.expect("必须显式报告未绑定，不能静默继续");
        assert_eq!(issue.code(), "API_KEY_UNBOUND");
        let msg = issue.message();
        assert!(
            msg.contains("b-custom"),
            "错误里必须指出该绑哪个档案：{msg}"
        );
        assert!(
            msg.contains("MARGUERITE_API_KEY_BINDING"),
            "错误里必须给出绑定路径：{msg}"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    /// 回归护栏（2026-11-16 修复）：两家服务商都用 `provider=custom` 时，
    /// 旧实现会按标签放行；修复后 provider 标签不再参与判定，
    /// 未绑定档案/端点的全局密钥一律拒绝，并提示旧标记已停用。
    #[test]
    fn same_provider_label_must_not_share_one_global_key() {
        let _guard = lock_tests();
        let dir = isolated_dir();
        let _env = clear_process_env();
        let env_path = dir.join(".env");
        assert!(
            Config::write_env_var_to(&env_path, "MARGUERITE_API_KEY", "CANARY-NOT-A-REAL-KEY")
                .is_some()
        );
        assert!(
            Config::write_env_var_to(&env_path, "MARGUERITE_API_KEY_PROVIDER", "custom").is_some()
        );

        let r = resolve_api_key_checked(
            "b-custom",
            "custom",
            "http://127.0.0.1:8799/v1",
            "",
            "",
            None,
        );
        assert!(
            r.key.is_empty(),
            "provider 标签相同不代表密钥同源；全局槽不能按标签放行给其它 custom 档案"
        );
        let msg = r.issue.expect("必须报告未绑定").message();
        assert!(msg.contains("旧标记"), "应提示旧标记已停用：{msg}");

        // 显式绑定到端点后，同一把 key 才可用（证明“绑了就能用”，不是死锁）。
        assert!(Config::write_env_var_to(
            &env_path,
            Config::ENV_KEY_BINDING,
            &binding_token_for_endpoint("http://127.0.0.1:8799/v1")
        )
        .is_some());
        assert_eq!(
            resolve_api_key(
                "b-custom",
                "custom",
                "http://127.0.0.1:8799/v1",
                "",
                "",
                None
            ),
            "CANARY-NOT-A-REAL-KEY"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    /// 档案声明 `api_key_env`（设置页「使用环境变量」）时：
    /// 1) 该变量必须能被解析出来（`.env` 写进去也算）；
    /// 2) 它必须压过残留的档案分槽，否则「从手填切到环境变量」等于没切；
    /// 3) 变量缺失时才回落到分槽。
    #[test]
    fn test_declared_env_beats_stale_slot() {
        let _guard = lock_tests();
        let dir = isolated_dir();
        let _env = clear_process_env();
        assert!(Config::write_env_key_slot("deepseek-primary", "sk-stale-slot").is_some());
        assert!(Config::write_env_var_to(
            &dir.join(".env"),
            "MARGUERITE_TEST_DECLARED_KEY",
            "sk-declared-env"
        )
        .is_some());

        assert_eq!(
            resolve_api_key(
                "deepseek-primary",
                "deepseek",
                "",
                "",
                "MARGUERITE_TEST_DECLARED_KEY",
                None
            ),
            "sk-declared-env",
            "档案声明的环境变量必须优先于残留分槽"
        );
        // 变量不存在 → 回落到分槽（明确、可解释）
        assert_eq!(
            resolve_api_key(
                "deepseek-primary",
                "deepseek",
                "",
                "",
                "MARGUERITE_UNSET_KEY",
                None
            ),
            "sk-stale-slot"
        );

        let _ = std::fs::remove_dir_all(dir);
    }
    #[test]
    fn keyless_endpoint_table() {
        // 本地推理：provider 或回环端点任一成立即免密钥
        assert!(is_keyless_endpoint("ollama", "http://localhost:11434"));
        assert!(is_keyless_endpoint("ollama", ""));
        assert!(is_keyless_endpoint("custom", "http://127.0.0.1:1234/v1"));
        assert!(is_keyless_endpoint("custom", "http://[::1]:8080"));
        assert!(is_keyless_endpoint("lmstudio", "http://0.0.0.0:1234"));
        // 云端：必须配置密钥
        assert!(!is_keyless_endpoint("deepseek", "https://api.deepseek.com"));
        assert!(!is_keyless_endpoint("openai", "https://api.openai.com/v1"));
        assert!(!is_keyless_endpoint("custom", ""));
    }
}
