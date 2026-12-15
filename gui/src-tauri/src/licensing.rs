//! 桌面端商业授权：public 验签与离线状态机；internal 明确返回 NOT_APPLICABLE。

#[cfg(all(feature = "public", feature = "internal"))]
compile_error!("features `public` and `internal` are mutually exclusive");

/// 构建通道：唯一真源在 `edition::EDITION`，此处只做转发，避免两份口径漂移。
pub const BUILD_CHANNEL: &str = crate::edition::EDITION.channel();

#[cfg(feature = "public")]
use std::collections::{BTreeMap, BTreeSet};
#[cfg(feature = "public")]
use std::sync::{Arc, Mutex, MutexGuard};

#[cfg(feature = "public")]
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const OFFLINE_GRACE_SECONDS: i64 = 14 * 24 * 3600;
/// 站点根地址：默认指向本地开发站点。
///
/// 正式构建时通过 `MARGUERITE_SITE_BASE_URL=https://<official-domain>` 注入；
/// 地址在编译期写入，安装包与账号入口因此始终指向同一站点。
pub const SITE_BASE_URL: &str = match option_env!("MARGUERITE_SITE_BASE_URL") {
    Some(value) => value,
    None => "http://127.0.0.1:8790",
};

/// 拼接站点 API 路径；`/` 开头的 path 只会保留一个分隔符。
pub fn site_url(path: &str) -> String {
    format!("{}{}", SITE_BASE_URL.trim_end_matches('/'), path)
}
pub const UPGRADE_ENTRY: &str = "settings.runtime.license";

/// 「已登记、未实现」的服务能力键。
///
/// 这里必须把**签发**与**实现**分开看：
///
/// - **签发**：服务端档位 `feature_keys_json` 仍包含这些键（见
///   `server/db/seed.sql`），凭证照常把它们带过来。这样将来服务上线时，
///   已购用户的存量凭证无需重新签发即可生效。
/// - **实现**：对应服务端 API 并不存在 —— `support.commercial` 至今只有
///   GitHub issue 与本地诊断入口，没有工单 / SLA / 商业支持服务面。
///   因此客户端必须按「不可用」处理，绝不能因为键在凭证里就放行。
///
/// 启用某项服务时，只需把键从本数组删除：验签、离线状态机、`status()` 输出
/// 与前端都不需要改。
pub const DEFERRED_FEATURES: &[&str] = &["support.commercial"];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LicenseError {
    pub code: String,
    pub message: String,
    #[serde(rename = "upgradeRequired")]
    pub upgrade_required: bool,
    #[serde(rename = "upgradeEntry", skip_serializing_if = "Option::is_none")]
    pub upgrade_entry: Option<String>,
}

impl LicenseError {
    fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            upgrade_required: false,
            upgrade_entry: None,
        }
    }

    #[cfg(feature = "public")]
    fn upgrade(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            upgrade_required: true,
            upgrade_entry: Some(UPGRADE_ENTRY.into()),
        }
    }

    #[cfg(not(feature = "public"))]
    fn not_applicable() -> Self {
        Self::new("NOT_APPLICABLE", "内测版不包含商业授权命令")
    }
}

#[cfg(feature = "public")]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EntitlementSnapshot {
    pub kid: String,
    pub sub: String,
    pub tier: String,
    pub features: BTreeSet<String>,
    pub issued_at: i64,
    pub exp: i64,
    pub nonce: String,
    pub last_verified_at: i64,
    pub max_seen_unix: i64,
}

#[cfg(feature = "public")]
#[derive(Debug, Clone)]
struct VerifiedEntitlement {
    snapshot: EntitlementSnapshot,
    compact_jws: String,
}

#[cfg(feature = "public")]
#[derive(Debug, Clone, Deserialize)]
struct PublicKeyRecord {
    kid: String,
    public_key: String,
}

#[cfg(feature = "public")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Evaluation {
    Active,
    OfflineGrace,
    Restricted,
}

#[cfg(feature = "public")]
#[derive(Debug, Clone)]
struct HttpFailure {
    status: Option<u16>,
    transport: bool,
    body: Option<Value>,
}

#[cfg(feature = "public")]
impl HttpFailure {
    fn offline_eligible(&self) -> bool {
        self.transport || self.status.is_some_and(|status| status >= 500)
    }

    fn revoke(&self) -> bool {
        if self.status == Some(401) {
            return true;
        }
        self.status == Some(409)
            && self
                .body
                .as_ref()
                .and_then(|body| body.get("code"))
                .and_then(Value::as_str)
                .is_some_and(|code| matches!(code, "LICENSE_REVOKED" | "LICENSE_TIER_REVOKED"))
    }
}

#[cfg(feature = "public")]
#[derive(Clone, Default)]
pub struct LicenseManager {
    state: Arc<Mutex<LicenseState>>,
}

#[cfg(not(feature = "public"))]
#[derive(Clone, Default)]
pub struct LicenseManager;

#[cfg(not(feature = "public"))]
impl LicenseManager {
    pub fn new() -> Self {
        Self
    }
}

#[cfg(feature = "public")]
#[derive(Debug, Default)]
struct LicenseState {
    snapshot: Option<EntitlementSnapshot>,
    access_token: Option<String>,
    compact_jws: Option<String>,
    /// `/api/license/entitlement` 下发的未签名会员快照，仅供设置页展示；
    /// 判权仍以验签后的 snapshot.features 与服务端 tier_gate 为准。
    membership: Option<Value>,
    last_error: Option<LicenseError>,
    /// 本进程本次确实观察到传输失败或 5xx；不落盘，重启后必须重新观察。
    offline_failure_observed: bool,
}

#[cfg(feature = "public")]
#[derive(Debug, Serialize, Deserialize)]
struct StoredLicenseCredential {
    access_token: String,
    entitlement_token: String,
    snapshot: EntitlementSnapshot,
}

#[cfg(feature = "public")]
impl LicenseManager {
    pub fn new() -> Self {
        let manager = Self::empty();
        manager.load();
        manager
    }

    fn empty() -> Self {
        Self::default()
    }

    fn lock(&self) -> Result<MutexGuard<'_, LicenseState>, LicenseError> {
        self.state
            .lock()
            .map_err(|_| LicenseError::new("LICENSE_STATE_POISONED", "授权状态不可用"))
    }

    fn snapshot_path() -> std::path::PathBuf {
        marguerite_core::persistence::config::Config::config_dir().join("license-snapshot.json")
    }

    fn access_token_path() -> std::path::PathBuf {
        marguerite_core::persistence::config::Config::config_dir().join("license-access-token")
    }

    fn load(&self) {
        let store_present = Self::snapshot_path().exists() || Self::access_token_path().exists();
        let snapshot = std::fs::read_to_string(Self::snapshot_path())
            .ok()
            .and_then(|raw| serde_json::from_str::<EntitlementSnapshot>(&raw).ok());
        let credential = std::fs::read_to_string(Self::access_token_path())
            .ok()
            .and_then(|raw| marguerite_core::model::byok::decrypt_api_key(raw.trim()).ok())
            .and_then(|raw| serde_json::from_str::<StoredLicenseCredential>(&raw).ok());
        let loaded = snapshot.zip(credential).and_then(|(snapshot, credential)| {
            if credential.snapshot != snapshot
                || snapshot.last_verified_at < snapshot.issued_at
                || snapshot.max_seen_unix < snapshot.last_verified_at
            {
                return None;
            }
            // 在 token 的 issued_at 时点重验签名与稳定字段；是否过期/宽限交给
            // evaluate_snapshot，避免把合法离线宽限误当验签失败。
            let verified =
                verify_entitlement(&credential.entitlement_token, snapshot.issued_at).ok()?;
            if !same_entitlement(&verified.snapshot, &snapshot) {
                return None;
            }
            Some((snapshot, credential))
        });
        let loaded_valid = loaded.is_some();
        if let Ok(mut state) = self.lock() {
            if let Some((snapshot, credential)) = loaded {
                state.snapshot = Some(snapshot);
                state.access_token = Some(credential.access_token);
                state.compact_jws = Some(credential.entitlement_token);
            } else {
                state.snapshot = None;
                state.access_token = None;
                state.compact_jws = None;
            }
            // 会员快照不持久化：它可能已过期，每次启动必须向站点重新读取。
            state.membership = None;
            state.last_error = if !loaded_valid && store_present {
                Some(LicenseError::new(
                    "LICENSE_STORE_INVALID",
                    "本地授权快照不可读或校验失败，请重新激活",
                ))
            } else {
                None
            };
        }
    }

    fn persist(
        snapshot: &EntitlementSnapshot,
        access_token: &str,
        compact_jws: &str,
    ) -> Result<(), LicenseError> {
        let credential = StoredLicenseCredential {
            access_token: access_token.to_owned(),
            entitlement_token: compact_jws.to_owned(),
            snapshot: snapshot.clone(),
        };
        let plaintext = serde_json::to_string(&credential)
            .map_err(|error| LicenseError::new("TOKEN_SERIALIZE_FAILED", error.to_string()))?;
        let encrypted = marguerite_core::model::byok::encrypt_api_key(&plaintext)
            .map_err(|error| LicenseError::new("VAULT_UNAVAILABLE", error.to_string()))?;
        let snapshot_path = Self::snapshot_path();
        let raw = serde_json::to_string_pretty(snapshot)
            .map_err(|error| LicenseError::new("SNAPSHOT_SERIALIZE_FAILED", error.to_string()))?;
        marguerite_core::persistence::write_json_atomic(&snapshot_path, &raw)
            .map_err(|error| LicenseError::new("SNAPSHOT_WRITE_FAILED", error.to_string()))?;
        marguerite_core::persistence::harden_private_file(&snapshot_path)
            .map_err(|error| LicenseError::new("SNAPSHOT_PERMISSION_FAILED", error.to_string()))?;
        let token_path = Self::access_token_path();
        marguerite_core::persistence::write_json_atomic(&token_path, &encrypted)
            .map_err(|error| LicenseError::new("TOKEN_WRITE_FAILED", error.to_string()))?;
        marguerite_core::persistence::harden_private_file(&token_path)
            .map_err(|error| LicenseError::new("TOKEN_PERMISSION_FAILED", error.to_string()))?;
        Ok(())
    }

    fn persist_current(&self) -> Result<(), LicenseError> {
        let current = {
            let state = self.lock()?;
            match (&state.snapshot, &state.access_token, &state.compact_jws) {
                (Some(snapshot), Some(access_token), Some(compact_jws)) => {
                    Some((snapshot.clone(), access_token.clone(), compact_jws.clone()))
                }
                _ => None,
            }
        };
        if let Some((snapshot, access_token, compact_jws)) = current {
            Self::persist(&snapshot, &access_token, &compact_jws)?;
        }
        Ok(())
    }

    fn save_verified(
        &self,
        verified: VerifiedEntitlement,
        access_token: String,
    ) -> Result<(), LicenseError> {
        Self::persist(&verified.snapshot, &access_token, &verified.compact_jws)?;
        let mut state = self.lock()?;
        state.snapshot = Some(verified.snapshot);
        state.access_token = Some(access_token);
        state.compact_jws = Some(verified.compact_jws);
        state.membership = None;
        state.last_error = None;
        state.offline_failure_observed = false;
        Ok(())
    }

    fn save_membership(&self, response: &Value) -> Result<(), LicenseError> {
        let mut state = self.lock()?;
        state.membership = response.get("membership").cloned();
        Ok(())
    }

    fn clear_memory(&self) -> Result<(), LicenseError> {
        let mut state = self.lock()?;
        state.snapshot = None;
        state.access_token = None;
        state.compact_jws = None;
        state.membership = None;
        state.last_error = None;
        state.offline_failure_observed = false;
        Ok(())
    }

    fn clear(&self) -> Result<(), LicenseError> {
        self.clear_memory()?;
        for path in [Self::snapshot_path(), Self::access_token_path()] {
            if path.exists() {
                std::fs::remove_file(path).map_err(|error| {
                    LicenseError::new("LICENSE_CLEAR_FAILED", error.to_string())
                })?;
            }
        }
        Ok(())
    }

    fn status(&self) -> Result<Value, LicenseError> {
        let now = unix_now();
        let mut state = self.lock()?;
        let online = !state.offline_failure_observed;
        let membership = state.membership.clone();
        let (evaluation, features, kid, tier, exp, advanced) = match state.snapshot.as_mut() {
            Some(snapshot) => {
                let evaluation = evaluate_snapshot(snapshot, now, online);
                let advanced = now > snapshot.max_seen_unix;
                snapshot.max_seen_unix = snapshot.max_seen_unix.max(now);
                (
                    evaluation,
                    snapshot.features.clone(),
                    Some(snapshot.kid.clone()),
                    Some(snapshot.tier.clone()),
                    Some(snapshot.exp),
                    advanced,
                )
            }
            None => (
                Evaluation::Restricted,
                BTreeSet::new(),
                None,
                None,
                None,
                false,
            ),
        };
        let last_error = state.last_error.clone();
        drop(state);
        if advanced {
            self.persist_current()?;
        }
        Ok(json!({
            "buildChannel": BUILD_CHANNEL,
            "siteBaseUrl": SITE_BASE_URL.trim_end_matches('/'),
            "state": evaluation_name(evaluation),
            "features": features,
            "kid": kid,
            "tier": tier,
            "exp": exp,
            "membership": membership,
            "supportCommercial": if DEFERRED_FEATURES.contains(&"support.commercial") {
                "not_integrated"
            } else {
                "integrated"
            },
            "lastError": last_error,
        }))
    }

    fn has_feature(&self, required: &str) -> Result<bool, LicenseError> {
        // 签发 ≠ 实现：延期能力留在凭证里，但服务端还没有对应 API，
        // 因此恒按不可用处理（详见 DEFERRED_FEATURES 的文档注释）。
        if DEFERRED_FEATURES.contains(&required) {
            return Ok(false);
        }
        let now = unix_now();
        let mut state = self.lock()?;
        let online = !state.offline_failure_observed;
        let Some(snapshot) = state.snapshot.as_mut() else {
            return Ok(false);
        };
        let evaluation = evaluate_snapshot(snapshot, now, online);
        let advanced = now > snapshot.max_seen_unix;
        snapshot.max_seen_unix = snapshot.max_seen_unix.max(now);
        let allowed = matches!(evaluation, Evaluation::Active | Evaluation::OfflineGrace)
            && snapshot.features.contains(required);
        drop(state);
        if advanced {
            self.persist_current()?;
        }
        Ok(allowed)
    }

    fn require_feature(&self, required: &str) -> Result<(), LicenseError> {
        if self.has_feature(required)? {
            return Ok(());
        }
        Err(LicenseError::upgrade(
            "ENTITLEMENT_REQUIRED",
            format!("该私有服务需要 {required} 授权"),
        ))
    }

    fn effective_now(&self) -> Result<i64, LicenseError> {
        let state = self.lock()?;
        Ok(state
            .snapshot
            .as_ref()
            .map_or_else(unix_now, |snapshot| unix_now().max(snapshot.max_seen_unix)))
    }

    fn request_token(&self) -> Result<String, LicenseError> {
        self.lock()?.compact_jws.clone().ok_or_else(|| {
            LicenseError::new(
                "ENTITLEMENT_REFRESH_REQUIRED",
                "请先刷新授权，再访问私有资产",
            )
        })
    }

    fn activate_blocking(
        &self,
        email: String,
        password: Option<String>,
        invite_code: Option<String>,
    ) -> Result<Value, LicenseError> {
        if password.is_some() == invite_code.is_some() {
            return Err(LicenseError::new(
                "CREDENTIAL_REQUIRED",
                "密码和邀请码必须且只能提供一项",
            ));
        }
        let mut body = BTreeMap::new();
        body.insert("email", Value::String(email));
        if let Some(password) = password {
            body.insert("password", Value::String(password));
        }
        if let Some(invite_code) = invite_code {
            body.insert("invite_code", Value::String(invite_code));
        }
        let body = serde_json::to_string(&body)
            .map_err(|error| LicenseError::new("REQUEST_SERIALIZE_FAILED", error.to_string()))?;
        let response = match http_json("POST", &site_url("/api/license/activate"), None, Some(body))
        {
            Ok(response) => response,
            Err(failure) => return self.degrade(failure),
        };
        let compact = required_string(&response, "entitlement_token")?;
        let access_token = required_string(&response, "access_token")?;
        let verified = verify_entitlement(&compact, self.effective_now()?)?;
        self.save_verified(verified, access_token)?;
        self.save_membership(&response)?;
        let _ = self.heartbeat_blocking();
        self.status()
    }

    /// 向官网报告这台桌面的最近在线时间。
    ///
    /// 失败不改变本地授权状态：心跳只服务个人中心的「在线/最近活动」展示，
    /// 不能因为站点暂时不可达就降级已经验证过的授权快照。邮箱激活没有绑定
    /// desktop_devices 行时会得到 401，同样静默忽略。
    fn heartbeat_blocking(&self) -> Result<(), LicenseError> {
        let access_token = match self.lock()?.access_token.clone() {
            Some(token) => token,
            None => return Ok(()),
        };
        let body = json!({ "client_name": "Marguerite Desktop" }).to_string();
        let _ = http_json(
            "POST",
            &site_url("/api/license/desktop/heartbeat"),
            Some(&access_token),
            Some(body),
        );
        Ok(())
    }

    /// 后台在线标记入口。只上报，不刷新、不降级、不改写授权快照。
    pub fn report_presence(&self) {
        let _ = self.heartbeat_blocking();
    }

    fn device_start_blocking(&self) -> Result<Value, LicenseError> {
        let body = json!({ "client_name": "Marguerite Desktop" }).to_string();
        let response = http_json(
            "POST",
            &site_url("/api/license/device/start"),
            None,
            Some(body),
        )
        .map_err(device_failure)?;
        Ok(json!({
            "deviceCode": required_string(&response, "device_code")?,
            "userCode": required_string(&response, "user_code")?,
            "verificationUri": required_string(&response, "verification_uri_complete")?,
            "expiresIn": response.get("expires_in").and_then(Value::as_u64).unwrap_or(900),
            "interval": response.get("interval").and_then(Value::as_u64).unwrap_or(5),
        }))
    }

    fn device_poll_blocking(&self, device_code: String) -> Result<Value, LicenseError> {
        let body = json!({ "device_code": device_code }).to_string();
        let response = match http_json(
            "POST",
            &site_url("/api/license/device/poll"),
            None,
            Some(body),
        ) {
            Ok(response) => response,
            Err(failure) => {
                let code = failure
                    .body
                    .as_ref()
                    .and_then(|body| body.get("code"))
                    .and_then(Value::as_str)
                    .unwrap_or("DEVICE_LOGIN_FAILED");
                if code == "AUTHORIZATION_PENDING" {
                    return Ok(json!({
                        "state": "pending",
                        "buildChannel": BUILD_CHANNEL,
                        "siteBaseUrl": SITE_BASE_URL.trim_end_matches('/'),
                        "features": [],
                        "supportCommercial": "not_integrated",
                    }));
                }
                if failure.offline_eligible() {
                    return Err(LicenseError::new(
                        "NETWORK_UNAVAILABLE",
                        "授权服务暂时不可用，请稍后再试",
                    ));
                }
                return Err(LicenseError::new(code, device_error_message(code)));
            }
        };
        let compact = required_string(&response, "entitlement_token")?;
        let access_token = required_string(&response, "access_token")?;
        let verified = verify_entitlement(&compact, self.effective_now()?)?;
        self.save_verified(verified, access_token)?;
        self.save_membership(&response)?;
        let _ = self.heartbeat_blocking();
        self.status()
    }

    fn refresh_blocking(&self) -> Result<Value, LicenseError> {
        let access_token = self
            .lock()?
            .access_token
            .clone()
            .ok_or_else(|| LicenseError::new("NOT_ACTIVATED", "尚未激活授权"))?;
        let response = match http_json(
            "GET",
            &site_url("/api/license/entitlement"),
            Some(&access_token),
            None,
        ) {
            Ok(response) => response,
            Err(failure) => return self.degrade(failure),
        };
        let compact = required_string(&response, "entitlement_token")?;
        let verified = verify_entitlement(&compact, self.effective_now()?)?;
        self.save_verified(verified, access_token)?;
        self.save_membership(&response)?;
        let _ = self.heartbeat_blocking();
        self.status()
    }

    fn degrade(&self, failure: HttpFailure) -> Result<Value, LicenseError> {
        self.degrade_inner(failure, true)
    }

    fn degrade_inner(
        &self,
        failure: HttpFailure,
        remove_files: bool,
    ) -> Result<Value, LicenseError> {
        if failure.revoke() {
            if remove_files {
                self.clear()?;
            } else {
                self.clear_memory()?;
            }
            return Err(LicenseError::new("AUTH_REVOKED", "授权已失效，请重新激活"));
        }
        let offline_eligible = failure.offline_eligible();
        let error = if offline_eligible {
            LicenseError::new("NETWORK_UNAVAILABLE", "授权服务暂时不可用")
        } else {
            LicenseError::new("HTTP_REJECTED", "授权请求被服务端拒绝")
        };
        {
            let mut state = self.lock()?;
            state.offline_failure_observed = offline_eligible;
            state.last_error = Some(error.clone());
        }
        if offline_eligible {
            let status = self.status()?;
            let state = status
                .get("state")
                .and_then(Value::as_str)
                .unwrap_or("restricted");
            if matches!(state, "active" | "offline_grace") {
                return Ok(json!({
                    "buildChannel": BUILD_CHANNEL,
                    "siteBaseUrl": SITE_BASE_URL.trim_end_matches('/'),
                    "state": state,
                    "features": status.get("features").cloned().unwrap_or_else(|| json!([])),
                    // 离线回退不能丢掉上一次成功响应的会员快照；否则前端会用这份
                    // 不完整状态覆盖旧值，已展示的会员/赠送区域会突然消失。
                    "membership": status.get("membership").cloned().unwrap_or(Value::Null),
                    "supportCommercial": "not_integrated",
                    "lastError": LicenseError::new("NETWORK_UNAVAILABLE", "授权服务暂时不可用，使用已验证快照"),
                }));
            }
        }
        Err(error)
    }

    fn asset_error(&self, failure: HttpFailure) -> LicenseError {
        if failure.revoke() {
            return match self.clear() {
                Ok(()) => LicenseError::new("AUTH_REVOKED", "授权已失效，请重新激活"),
                Err(error) => error,
            };
        }
        if failure.offline_eligible() {
            return LicenseError::new("NETWORK_UNAVAILABLE", "私有资产服务不可用");
        }
        let server_code = failure
            .body
            .as_ref()
            .and_then(|body| body.get("code"))
            .and_then(Value::as_str);
        if server_code == Some("ASSET_TOO_LARGE") {
            return LicenseError::new("ASSET_TOO_LARGE", "私有资产超过 64 MiB，已拒绝不完整下载");
        }
        if failure.status == Some(403)
            || matches!(
                server_code,
                Some("ASSET_ENTITLEMENT_REQUIRED" | "ASSET_FEATURE_REQUIRED")
            )
        {
            return LicenseError::upgrade("ENTITLEMENT_REQUIRED", "私有资产授权不足");
        }
        LicenseError::new(
            server_code.unwrap_or("HTTP_REJECTED"),
            "私有资产请求被服务端拒绝",
        )
    }

    fn assets_blocking(&self) -> Result<Value, LicenseError> {
        self.require_feature("market.private.read")?;
        let token = self.request_token()?;
        http_json("GET", &site_url("/api/assets"), Some(&token), None)
            .map_err(|failure| self.asset_error(failure))
    }

    /// 已购生态商品（订阅之外的 market/eco 权益）。
    ///
    /// 与 `/api/eco/desktop/sync` 同一份数据，但用设备令牌鉴权：
    /// 桌面端不需要再走一次网站登录，也不会因为 cookie 过期拿不到自己的东西。
    fn access_token(&self) -> Result<String, LicenseError> {
        self.lock()?
            .access_token
            .clone()
            .ok_or_else(|| LicenseError::new("NOT_ACTIVATED", "请先登录桌面授权，再查看或购买套餐"))
    }

    fn store_blocking(&self) -> Result<Value, LicenseError> {
        let token = self.access_token()?;
        http_json(
            "GET",
            &site_url("/api/license/desktop/store"),
            Some(&token),
            None,
        )
        .map_err(purchase_failure)
    }

    fn order_blocking(
        &self,
        plan_code: String,
        idempotency_key: String,
    ) -> Result<Value, LicenseError> {
        if plan_code.trim().is_empty() {
            return Err(LicenseError::new("PLAN_CODE_REQUIRED", "请选择套餐"));
        }
        if idempotency_key.trim().len() < 8 {
            return Err(LicenseError::new(
                "IDEMPOTENCY_KEY_REQUIRED",
                "缺少幂等键，未提交订单",
            ));
        }
        let token = self.access_token()?;
        let body = json!({
            "plan_code": plan_code,
            "idempotency_key": idempotency_key,
            "method": "balance"
        })
        .to_string();
        http_json(
            "POST",
            &site_url("/api/license/desktop/orders"),
            Some(&token),
            Some(body),
        )
        .map_err(purchase_failure)
    }

    fn purchases_blocking(&self) -> Result<Value, LicenseError> {
        let token = self.request_token()?;
        match http_json(
            "GET",
            &site_url("/api/license/desktop/purchases"),
            Some(&token),
            None,
        ) {
            Ok(response) => Ok(response),
            Err(failure) => self.degrade(failure),
        }
    }

    fn asset_download_blocking(&self, asset_id: String) -> Result<Value, LicenseError> {
        if asset_id.trim().is_empty() || asset_id.contains(['/', '\\', '\0']) {
            return Err(LicenseError::new("ASSET_ID_INVALID", "资产 ID 非法"));
        }
        self.require_feature("market.private.read")?;
        let token = self.request_token()?;
        let detail = http_json(
            "GET",
            &site_url(&format!("/api/assets/{asset_id}")),
            Some(&token),
            None,
        )
        .map_err(|failure| self.asset_error(failure))?;
        let visibility = detail
            .get("visibility")
            .and_then(Value::as_str)
            .unwrap_or("private");
        self.require_feature("market.private.download")?;
        if visibility == "organization" {
            self.require_feature("organization.workspace")?;
        }
        let token = self.request_token()?;
        let bytes = http_bytes(
            "GET",
            &site_url(&format!("/api/assets/{asset_id}/download")),
            Some(&token),
        )
        .map_err(|failure| self.asset_error(failure))?;
        Ok(json!({
            "id": asset_id,
            "contentBase64": URL_SAFE_NO_PAD.encode(bytes),
        }))
    }
}

#[cfg(feature = "public")]
fn same_entitlement(left: &EntitlementSnapshot, right: &EntitlementSnapshot) -> bool {
    left.kid == right.kid
        && left.sub == right.sub
        && left.tier == right.tier
        && left.features == right.features
        && left.issued_at == right.issued_at
        && left.exp == right.exp
        && left.nonce == right.nonce
}

#[cfg(feature = "public")]
#[cfg(feature = "public")]
fn device_error_message(code: &str) -> &'static str {
    match code {
        "DEVICE_CODE_EXPIRED" => "设备码已过期，请重新生成",
        "ACCESS_DENIED" => "账户已拒绝这台设备",
        "DEVICE_CODE_CONSUMED" => "设备码已被使用，请重新生成",
        "DEVICE_CODE_RATE_LIMITED" => "设备码申请过于频繁，请稍后再试",
        "LICENSE_REVOKED" => "桌面授权已吊销",
        "LICENSE_TIER_REVOKED" => "授权档位已吊销",
        "ORG_ADMIN_REQUIRED" => "请使用组织所有者或管理员账号授权",
        _ => "设备码登录未完成",
    }
}

#[cfg(feature = "public")]
fn device_failure(failure: HttpFailure) -> LicenseError {
    if failure.offline_eligible() {
        return LicenseError::new("NETWORK_UNAVAILABLE", "授权服务暂时不可用，请稍后再试");
    }
    let code = failure
        .body
        .as_ref()
        .and_then(|body| body.get("code"))
        .and_then(Value::as_str)
        .unwrap_or("DEVICE_LOGIN_FAILED");
    LicenseError::new(code, device_error_message(code))
}

#[cfg(feature = "public")]
fn required_string(body: &Value, field: &str) -> Result<String, LicenseError> {
    body.get(field)
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .map(ToOwned::to_owned)
        .ok_or_else(|| LicenseError::new("RESPONSE_INVALID", format!("响应缺少 {field}")))
}

#[cfg(feature = "public")]
fn http_agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout(std::time::Duration::from_secs(20))
        .redirects(0)
        .user_agent("Marguerite/license")
        .build()
}

#[cfg(feature = "public")]
fn http_json(
    method: &str,
    url: &str,
    bearer: Option<&str>,
    body: Option<String>,
) -> Result<Value, HttpFailure> {
    let agent = http_agent();
    let mut request = match method {
        "GET" => agent.get(url),
        "POST" => agent.post(url),
        _ => {
            return Err(HttpFailure {
                status: None,
                transport: true,
                body: None,
            })
        }
    };
    if let Some(token) = bearer {
        request = request.set("Authorization", &format!("Bearer {token}"));
    }
    let response = if let Some(body) = body {
        request
            .set("Content-Type", "application/json")
            .send_string(&body)
    } else {
        request.call()
    };
    match response {
        Ok(response) => {
            let status = response.status();
            let body = response.into_string().map_err(|_| HttpFailure {
                status: Some(status),
                transport: false,
                body: None,
            })?;
            serde_json::from_str(&body).map_err(|_| HttpFailure {
                status: Some(status),
                transport: false,
                body: None,
            })
        }
        Err(ureq::Error::Status(status, response)) => {
            let body = response
                .into_string()
                .ok()
                .and_then(|raw| serde_json::from_str(&raw).ok());
            Err(HttpFailure {
                status: Some(status),
                transport: false,
                body,
            })
        }
        Err(ureq::Error::Transport(_)) => Err(HttpFailure {
            status: None,
            transport: true,
            body: None,
        }),
    }
}

#[cfg(feature = "public")]
fn http_bytes(method: &str, url: &str, bearer: Option<&str>) -> Result<Vec<u8>, HttpFailure> {
    use std::io::Read;
    let mut request = match method {
        "GET" => http_agent().get(url),
        _ => {
            return Err(HttpFailure {
                status: None,
                transport: true,
                body: None,
            })
        }
    };
    if let Some(token) = bearer {
        request = request.set("Authorization", &format!("Bearer {token}"));
    }
    match request.call() {
        Ok(response) => {
            let mut bytes = Vec::new();
            response
                .into_reader()
                .take(64 * 1024 * 1024 + 1)
                .read_to_end(&mut bytes)
                .map_err(|_| HttpFailure {
                    status: None,
                    transport: true,
                    body: None,
                })?;
            if bytes.len() > 64 * 1024 * 1024 {
                return Err(HttpFailure {
                    status: None,
                    transport: false,
                    body: Some(json!({ "code": "ASSET_TOO_LARGE" })),
                });
            }
            Ok(bytes)
        }
        Err(ureq::Error::Status(status, response)) => {
            let body = response
                .into_string()
                .ok()
                .and_then(|raw| serde_json::from_str(&raw).ok());
            Err(HttpFailure {
                status: Some(status),
                transport: false,
                body,
            })
        }
        Err(ureq::Error::Transport(_)) => Err(HttpFailure {
            status: None,
            transport: true,
            body: None,
        }),
    }
}

#[cfg(feature = "public")]
fn public_keys() -> Result<BTreeMap<String, Vec<u8>>, LicenseError> {
    let records: Vec<PublicKeyRecord> =
        serde_json::from_str(include_str!("../entitlement-public-keys.json"))
            .map_err(|error| LicenseError::new("TRUST_ROOT_INVALID", error.to_string()))?;
    let mut keys = BTreeMap::new();
    for record in records {
        let bytes = URL_SAFE_NO_PAD
            .decode(&record.public_key)
            .map_err(|_| LicenseError::new("TRUST_ROOT_INVALID", "公钥不是合法 Base64URL"))?;
        if bytes.len() != 32 || record.kid.trim().is_empty() || keys.contains_key(&record.kid) {
            return Err(LicenseError::new(
                "TRUST_ROOT_INVALID",
                "公钥长度或 kid 非法",
            ));
        }
        keys.insert(record.kid, bytes);
    }
    Ok(keys)
}

#[cfg(feature = "public")]
fn verify_entitlement(compact: &str, now: i64) -> Result<VerifiedEntitlement, LicenseError> {
    if compact.len() > 32 * 1024 {
        return Err(LicenseError::new("TOKEN_MALFORMED", "授权令牌过长"));
    }
    let mut segments = compact.split('.');
    let (Some(header_segment), Some(payload_segment), Some(signature_segment), None) = (
        segments.next(),
        segments.next(),
        segments.next(),
        segments.next(),
    ) else {
        return Err(LicenseError::new("TOKEN_MALFORMED", "授权令牌必须恰好三段"));
    };
    if header_segment.is_empty() || payload_segment.is_empty() || signature_segment.is_empty() {
        return Err(LicenseError::new("TOKEN_MALFORMED", "授权令牌存在空段"));
    }
    let header_bytes = URL_SAFE_NO_PAD
        .decode(header_segment)
        .map_err(|_| LicenseError::new("TOKEN_MALFORMED", "header 不是合法 Base64URL"))?;
    let payload_bytes = URL_SAFE_NO_PAD
        .decode(payload_segment)
        .map_err(|_| LicenseError::new("TOKEN_MALFORMED", "payload 不是合法 Base64URL"))?;
    let signature_bytes = URL_SAFE_NO_PAD
        .decode(signature_segment)
        .map_err(|_| LicenseError::new("TOKEN_MALFORMED", "签名不是合法 Base64URL"))?;
    let header: Value = serde_json::from_slice(&header_bytes)
        .map_err(|_| LicenseError::new("TOKEN_MALFORMED", "header 不是合法 JSON"))?;
    let payload: Value = serde_json::from_slice(&payload_bytes)
        .map_err(|_| LicenseError::new("TOKEN_MALFORMED", "payload 不是合法 JSON"))?;
    if !header.is_object() || !payload.is_object() {
        return Err(LicenseError::new(
            "TOKEN_MALFORMED",
            "header/payload 必须是对象",
        ));
    }
    if header.get("alg").and_then(Value::as_str) != Some("EdDSA") {
        return Err(LicenseError::new(
            "TOKEN_ALG_INVALID",
            "授权算法必须为 EdDSA",
        ));
    }
    if header.get("typ").and_then(Value::as_str) != Some("JWT") {
        return Err(LicenseError::new("TOKEN_TYP_INVALID", "授权类型必须为 JWT"));
    }
    let kid = header
        .get("kid")
        .and_then(Value::as_str)
        .filter(|kid| !kid.trim().is_empty())
        .ok_or_else(|| LicenseError::new("TOKEN_MALFORMED", "缺少 kid"))?;
    if payload.get("kid").and_then(Value::as_str) != Some(kid) {
        return Err(LicenseError::new(
            "TOKEN_KEY_UNKNOWN",
            "header 与 payload 的 kid 不一致",
        ));
    }
    let public_key = public_keys()?
        .remove(kid)
        .ok_or_else(|| LicenseError::new("TOKEN_KEY_UNKNOWN", "未知授权公钥 kid"))?;

    // 只对原始两段字节验签；绝不先反序列化再拼接/重排。
    let signing_input = format!("{header_segment}.{payload_segment}");
    ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, public_key)
        .verify(signing_input.as_bytes(), &signature_bytes)
        .map_err(|_| LicenseError::new("TOKEN_SIGNATURE_INVALID", "授权签名无效"))?;

    let sub = required_nonempty_string(&payload, "sub")?;
    let tier = required_nonempty_string(&payload, "tier")?;
    let nonce = required_nonempty_string(&payload, "nonce")?;
    let issued_at = payload
        .get("issued_at")
        .and_then(Value::as_i64)
        .ok_or_else(|| LicenseError::new("TOKEN_MALFORMED", "issued_at 必须为整数"))?;
    let exp = payload
        .get("exp")
        .and_then(Value::as_i64)
        .ok_or_else(|| LicenseError::new("TOKEN_MALFORMED", "exp 必须为整数"))?;
    if exp <= issued_at {
        return Err(LicenseError::new(
            "TOKEN_MALFORMED",
            "exp 必须晚于 issued_at",
        ));
    }
    if issued_at > now {
        return Err(LicenseError::new(
            "TOKEN_ISSUED_AT_FUTURE",
            "授权签发时间在未来",
        ));
    }
    if now >= exp {
        return Err(LicenseError::new("TOKEN_EXPIRED", "授权已过期"));
    }
    let features = payload
        .get("features")
        .and_then(Value::as_array)
        .ok_or_else(|| LicenseError::new("TOKEN_FEATURES_MISSING", "缺少 features 数组"))?;
    let mut normalized = BTreeSet::new();
    for feature in features {
        let feature = feature
            .as_str()
            .filter(|feature| !feature.trim().is_empty())
            .ok_or_else(|| LicenseError::new("TOKEN_MALFORMED", "features 含空值"))?;
        if feature == "*" {
            return Err(LicenseError::new(
                "TOKEN_FEATURE_WILDCARD",
                "public 禁止通配授权",
            ));
        }
        normalized.insert(feature.to_owned());
    }
    Ok(VerifiedEntitlement {
        snapshot: EntitlementSnapshot {
            kid: kid.to_owned(),
            sub,
            tier,
            features: normalized,
            issued_at,
            exp,
            nonce,
            last_verified_at: now,
            max_seen_unix: now,
        },
        compact_jws: compact.to_owned(),
    })
}

#[cfg(feature = "public")]
fn required_nonempty_string(payload: &Value, field: &str) -> Result<String, LicenseError> {
    payload
        .get(field)
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .map(ToOwned::to_owned)
        .ok_or_else(|| LicenseError::new("TOKEN_MALFORMED", format!("{field} 必须为非空字符串")))
}

#[cfg(feature = "public")]
fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

#[cfg(feature = "public")]
fn evaluate_snapshot(snapshot: &EntitlementSnapshot, system_now: i64, online: bool) -> Evaluation {
    let effective_now = system_now.max(snapshot.max_seen_unix);
    if effective_now < snapshot.issued_at {
        return Evaluation::Restricted;
    }
    if effective_now < snapshot.exp {
        return Evaluation::Active;
    }
    if online {
        return Evaluation::Restricted;
    }
    if effective_now < snapshot.exp + OFFLINE_GRACE_SECONDS {
        return Evaluation::OfflineGrace;
    }
    Evaluation::Restricted
}

#[cfg(feature = "public")]
fn evaluation_name(evaluation: Evaluation) -> &'static str {
    match evaluation {
        Evaluation::Active => "active",
        Evaluation::OfflineGrace => "offline_grace",
        Evaluation::Restricted => "restricted",
    }
}

#[cfg(feature = "public")]
#[tauri::command]
pub fn license_status(manager: tauri::State<'_, LicenseManager>) -> Result<Value, LicenseError> {
    manager.status()
}

#[cfg(not(feature = "public"))]
#[tauri::command]
pub fn license_status() -> Value {
    json!({
        "buildChannel": BUILD_CHANNEL,
        "state": "internal_unrestricted",
        // 刻意留空：内测版没有可签发的 entitlement，伪造一份会污染正式版的判权逻辑，
        // 也会让「买了一档」与「内测放行」在日志里无法区分。
        // 需要判「是否不受限」的调用方请读 `unrestricted`，不要读 `features`。
        "features": [],
        "unrestricted": true,
        "supportCommercial": "not_integrated",
        "lastError": null,
    })
}

#[cfg(feature = "public")]
#[tauri::command]
pub async fn license_activate(
    manager: tauri::State<'_, LicenseManager>,
    email: String,
    password: Option<String>,
    invite_code: Option<String>,
) -> Result<Value, LicenseError> {
    let manager = manager.inner().clone();
    tokio::task::spawn_blocking(move || manager.activate_blocking(email, password, invite_code))
        .await
        .map_err(|error| LicenseError::new("LICENSE_TASK_FAILED", error.to_string()))?
}

#[cfg(not(feature = "public"))]
#[tauri::command]
pub async fn license_activate() -> Result<Value, LicenseError> {
    Err(LicenseError::not_applicable())
}

#[cfg(feature = "public")]
#[tauri::command]
pub async fn license_device_start(
    manager: tauri::State<'_, LicenseManager>,
) -> Result<Value, LicenseError> {
    let manager = manager.inner().clone();
    tokio::task::spawn_blocking(move || manager.device_start_blocking())
        .await
        .map_err(|error| LicenseError::new("LICENSE_TASK_FAILED", error.to_string()))?
}

#[cfg(not(feature = "public"))]
#[tauri::command]
pub async fn license_device_start() -> Result<Value, LicenseError> {
    Err(LicenseError::not_applicable())
}

#[cfg(feature = "public")]
#[tauri::command]
pub async fn license_device_poll(
    manager: tauri::State<'_, LicenseManager>,
    device_code: String,
) -> Result<Value, LicenseError> {
    let manager = manager.inner().clone();
    tokio::task::spawn_blocking(move || manager.device_poll_blocking(device_code))
        .await
        .map_err(|error| LicenseError::new("LICENSE_TASK_FAILED", error.to_string()))?
}

#[cfg(not(feature = "public"))]
#[tauri::command]
pub async fn license_device_poll(_device_code: String) -> Result<Value, LicenseError> {
    Err(LicenseError::not_applicable())
}

#[cfg(feature = "public")]
#[tauri::command]
pub async fn license_refresh(
    manager: tauri::State<'_, LicenseManager>,
) -> Result<Value, LicenseError> {
    let manager = manager.inner().clone();
    tokio::task::spawn_blocking(move || manager.refresh_blocking())
        .await
        .map_err(|error| LicenseError::new("LICENSE_TASK_FAILED", error.to_string()))?
}

#[cfg(not(feature = "public"))]
#[tauri::command]
pub async fn license_refresh() -> Result<Value, LicenseError> {
    Err(LicenseError::not_applicable())
}

#[cfg(feature = "public")]
#[tauri::command]
pub fn license_logout(manager: tauri::State<'_, LicenseManager>) -> Result<Value, LicenseError> {
    manager.clear()?;
    manager.status()
}

#[cfg(not(feature = "public"))]
#[tauri::command]
pub fn license_logout() -> Result<Value, LicenseError> {
    Err(LicenseError::not_applicable())
}

#[cfg(feature = "public")]
#[tauri::command]
pub async fn license_assets_list(
    manager: tauri::State<'_, LicenseManager>,
) -> Result<Value, LicenseError> {
    let manager = manager.inner().clone();
    tokio::task::spawn_blocking(move || manager.assets_blocking())
        .await
        .map_err(|error| LicenseError::new("LICENSE_TASK_FAILED", error.to_string()))?
}

#[cfg(not(feature = "public"))]
#[tauri::command]
pub async fn license_assets_list() -> Result<Value, LicenseError> {
    Err(LicenseError::not_applicable())
}

#[cfg(feature = "public")]
fn purchase_failure(failure: HttpFailure) -> LicenseError {
    if failure.offline_eligible() {
        return LicenseError::new("NETWORK_UNAVAILABLE", "站点暂时不可用，请稍后重试");
    }
    let body = failure.body.as_ref();
    let code = body
        .and_then(|value| value.get("code"))
        .and_then(Value::as_str)
        .unwrap_or("PURCHASE_REJECTED");
    let message = body
        .and_then(|value| value.get("message").or_else(|| value.get("detail")))
        .and_then(Value::as_str)
        .unwrap_or("购买请求被服务端拒绝");
    LicenseError::new(code, message)
}

#[cfg(feature = "public")]
#[tauri::command]
pub async fn license_store(
    manager: tauri::State<'_, LicenseManager>,
) -> Result<Value, LicenseError> {
    let manager = manager.inner().clone();
    tokio::task::spawn_blocking(move || manager.store_blocking())
        .await
        .map_err(|error| LicenseError::new("LICENSE_TASK_FAILED", error.to_string()))?
}

#[cfg(not(feature = "public"))]
#[tauri::command]
pub async fn license_store() -> Result<Value, LicenseError> {
    Err(LicenseError::not_applicable())
}

#[cfg(feature = "public")]
#[tauri::command]
pub async fn license_order(
    manager: tauri::State<'_, LicenseManager>,
    plan_code: String,
    idempotency_key: String,
) -> Result<Value, LicenseError> {
    let manager = manager.inner().clone();
    tokio::task::spawn_blocking(move || manager.order_blocking(plan_code, idempotency_key))
        .await
        .map_err(|error| LicenseError::new("LICENSE_TASK_FAILED", error.to_string()))?
}

#[cfg(not(feature = "public"))]
#[tauri::command]
pub async fn license_order(
    _plan_code: String,
    _idempotency_key: String,
) -> Result<Value, LicenseError> {
    Err(LicenseError::not_applicable())
}

#[cfg(feature = "public")]
#[tauri::command]
pub async fn license_purchases(
    manager: tauri::State<'_, LicenseManager>,
) -> Result<Value, LicenseError> {
    let manager = manager.inner().clone();
    tokio::task::spawn_blocking(move || manager.purchases_blocking())
        .await
        .map_err(|error| LicenseError::new("LICENSE_TASK_FAILED", error.to_string()))?
}

#[cfg(not(feature = "public"))]
#[tauri::command]
pub async fn license_purchases() -> Result<Value, LicenseError> {
    Err(LicenseError::not_applicable())
}

#[cfg(feature = "public")]
#[tauri::command]
pub async fn license_asset_download(
    manager: tauri::State<'_, LicenseManager>,
    asset_id: String,
) -> Result<Value, LicenseError> {
    let manager = manager.inner().clone();
    tokio::task::spawn_blocking(move || manager.asset_download_blocking(asset_id))
        .await
        .map_err(|error| LicenseError::new("LICENSE_TASK_FAILED", error.to_string()))?
}

#[cfg(not(feature = "public"))]
#[tauri::command]
pub async fn license_asset_download() -> Result<Value, LicenseError> {
    Err(LicenseError::not_applicable())
}

#[cfg(all(test, feature = "public"))]
mod tests {
    use super::*;

    const NOW: i64 = 1_700_000_100;
    const VALID: &str = "eyJhbGciOiJFZERTQSIsImtpZCI6ImRldi1tYXJndWVyaXRlLTIwMjYtMTEiLCJ0eXAiOiJKV1QifQ.eyJleHAiOjE3MDEyMDk2MDAsImZlYXR1cmVzIjpbIm1hcmtldC5wcml2YXRlLnJlYWQiLCJtYXJrZXQucHJpdmF0ZS5kb3dubG9hZCIsIm9yZ2FuaXphdGlvbi53b3Jrc3BhY2UiLCJzdXBwb3J0LmNvbW1lcmNpYWwiXSwiaXNzdWVkX2F0IjoxNzAwMDAwMDAwLCJraWQiOiJkZXYtbWFyZ3Vlcml0ZS0yMDI2LTExIiwibm9uY2UiOiIzX1hLYmJXSUJXNHF5OWVoM0NoLUl4OFAiLCJzdWIiOiJkZXYtdXNlciIsInRpZXIiOiJwZXJzb25hbF9jb21tZXJjaWFsIn0.6injschA5Jz2WzHE1HbZseulGX9mp561yyVKFG-SEgtDerjqUifGhYx4yCQHfMMnkGuCmM0QSERcWbdlBx4cDQ";
    const UNKNOWN_KID: &str = "eyJhbGciOiJFZERTQSIsImtpZCI6InVua25vd24ta2lkIiwidHlwIjoiSldUIn0.eyJleHAiOjE3MDEyMDk2MDAsImZlYXR1cmVzIjpbIm1hcmtldC5wcml2YXRlLnJlYWQiLCJtYXJrZXQucHJpdmF0ZS5kb3dubG9hZCIsIm9yZ2FuaXphdGlvbi53b3Jrc3BhY2UiLCJzdXBwb3J0LmNvbW1lcmNpYWwiXSwiaXNzdWVkX2F0IjoxNzAwMDAwMDAwLCJraWQiOiJ1bmtub3duLWtpZCIsIm5vbmNlIjoiSDl5bDJGS24xRnVXUWg1MDdma2g3OGw1Iiwic3ViIjoiZGV2LXVzZXIiLCJ0aWVyIjoicGVyc29uYWxfY29tbWVyY2lhbCJ9._9Uq9XkE42dXT8hNbDIkn46lAutxDOUAVWe9Lhd9eVRUBwC1ppWuJqznGQurTYKTwwuyjH87wMJwERuDtQK2Cg";
    const FUTURE: &str = "eyJhbGciOiJFZERTQSIsImtpZCI6ImRldi1tYXJndWVyaXRlLTIwMjYtMTEiLCJ0eXAiOiJKV1QifQ.eyJleHAiOjE3MDEyMTA3MDAsImZlYXR1cmVzIjpbIm1hcmtldC5wcml2YXRlLnJlYWQiLCJtYXJrZXQucHJpdmF0ZS5kb3dubG9hZCIsIm9yZ2FuaXphdGlvbi53b3Jrc3BhY2UiLCJzdXBwb3J0LmNvbW1lcmNpYWwiXSwiaXNzdWVkX2F0IjoxNzAwMDAxMTAwLCJraWQiOiJkZXYtbWFyZ3Vlcml0ZS0yMDI2LTExIiwibm9uY2UiOiJaOTJENDFUZ3FSM2F1R05oVWZaUURRLTciLCJzdWIiOiJkZXYtdXNlciIsInRpZXIiOiJwZXJzb25hbF9jb21tZXJjaWFsIn0.dsOP9pAuDD_xAILNQ_5iw8DjJKW0jzZu9IbKijTQaylD7J9AQF5VvrgXmd-yHNNnqq3oJ7L17pxDHj_kqWmzCg";
    const EMPTY_FEATURES: &str = "eyJhbGciOiJFZERTQSIsImtpZCI6ImRldi1tYXJndWVyaXRlLTIwMjYtMTEiLCJ0eXAiOiJKV1QifQ.eyJleHAiOjE3MDEyMDk2MDAsImZlYXR1cmVzIjpbXSwiaXNzdWVkX2F0IjoxNzAwMDAwMDAwLCJraWQiOiJkZXYtbWFyZ3Vlcml0ZS0yMDI2LTExIiwibm9uY2UiOiJBRWZqeFhmRmRPUDdXYjBRM0xCdk1UWkoiLCJzdWIiOiJkZXYtdXNlciIsInRpZXIiOiJwZXJzb25hbF9ub25jb21tZXJjaWFsIn0.hsmLaQZ35KCdvM58RHnABlDc20xc91J6Jdetv-TGD8FHiPhMoaSGncJYiiDb4OST_toKvbcPoanBMUNwuYDIDA";
    const ALG_INVALID: &str = "eyJhbGciOiJub25lIiwia2lkIjoiZGV2LW1hcmd1ZXJpdGUtMjAyNi0xMSIsInR5cCI6IkpXVCJ9.eyJleHAiOjE3MDEyMDk2MDAsImZlYXR1cmVzIjpbIm1hcmtldC5wcml2YXRlLnJlYWQiLCJtYXJrZXQucHJpdmF0ZS5kb3dubG9hZCIsIm9yZ2FuaXphdGlvbi53b3Jrc3BhY2UiLCJzdXBwb3J0LmNvbW1lcmNpYWwiXSwiaXNzdWVkX2F0IjoxNzAwMDAwMDAwLCJraWQiOiJkZXYtbWFyZ3Vlcml0ZS0yMDI2LTExIiwibm9uY2UiOiJkZXYtYWxnIiwic3ViIjoiZGV2LXVzZXIiLCJ0aWVyIjoicGVyc29uYWxfY29tbWVyY2lhbCJ9.sRhxAHGjmM6bX84bF_Ne_gus0DfRalG_YetIK-Bi7_D6Qg64qR1a0PLH4zOa7gu_8W9JlylN9BUrXgOcU2K2CA";
    const TYP_INVALID: &str = "eyJhbGciOiJFZERTQSIsImtpZCI6ImRldi1tYXJndWVyaXRlLTIwMjYtMTEiLCJ0eXAiOiJKV1MifQ.eyJleHAiOjE3MDEyMDk2MDAsImZlYXR1cmVzIjpbIm1hcmtldC5wcml2YXRlLnJlYWQiLCJtYXJrZXQucHJpdmF0ZS5kb3dubG9hZCIsIm9yZ2FuaXphdGlvbi53b3Jrc3BhY2UiLCJzdXBwb3J0LmNvbW1lcmNpYWwiXSwiaXNzdWVkX2F0IjoxNzAwMDAwMDAwLCJraWQiOiJkZXYtbWFyZ3Vlcml0ZS0yMDI2LTExIiwibm9uY2UiOiJkZXYtdHlwIiwic3ViIjoiZGV2LXVzZXIiLCJ0aWVyIjoicGVyc29uYWxfY29tbWVyY2lhbCJ9.xnJhZsNnLv2n9lh822uOSqUf-uXAgEyE2tJETPcb9wOLIs5b1AB250zr7qevPHIFSpWHVb5rkF2jkwr8VMufCA";
    const FEATURES_MISSING: &str = "eyJhbGciOiJFZERTQSIsImtpZCI6ImRldi1tYXJndWVyaXRlLTIwMjYtMTEiLCJ0eXAiOiJKV1QifQ.eyJleHAiOjE3MDEyMDk2MDAsImlzc3VlZF9hdCI6MTcwMDAwMDAwMCwia2lkIjoiZGV2LW1hcmd1ZXJpdGUtMjAyNi0xMSIsIm5vbmNlIjoiZGV2LW1pc3NpbmciLCJzdWIiOiJkZXYtdXNlciIsInRpZXIiOiJwZXJzb25hbF9jb21tZXJjaWFsIn0.h6DzqOls_cQufdb9FFtC3yCNy7YpyzXR-fG-Zmcn-3kPQdhACMw4s3SAeQXKH5mbTugVSxbnj1mgY2P8j80nCg";

    fn snapshot() -> EntitlementSnapshot {
        EntitlementSnapshot {
            kid: "dev-marguerite-2026-11".into(),
            sub: "dev-user".into(),
            tier: "personal_commercial".into(),
            features: BTreeSet::from([
                "market.private.read".into(),
                "market.private.download".into(),
                "organization.workspace".into(),
            ]),
            issued_at: 1_700_000_000,
            exp: 1_701_209_600,
            nonce: "dev-nonce".into(),
            last_verified_at: NOW,
            max_seen_unix: NOW,
        }
    }

    #[cfg(feature = "public")]
    #[test]
    fn verifies_original_segments_and_features() {
        let verified = verify_entitlement(VALID, NOW).expect("valid dev token");
        assert!(verified.snapshot.features.contains("market.private.read"));
        assert!(verified
            .snapshot
            .features
            .contains("organization.workspace"));
        assert_eq!(verified.compact_jws, VALID);
        let mut parts = VALID.split('.');
        let header = parts.next().unwrap();
        let payload = parts.next().unwrap();
        let signature = parts.next().unwrap();
        let payload_text = String::from_utf8(URL_SAFE_NO_PAD.decode(payload).unwrap()).unwrap();
        let tampered_text = payload_text.replacen("dev-user", "dev-useR", 1);
        let tampered_payload = URL_SAFE_NO_PAD.encode(tampered_text.as_bytes());
        let tampered = format!("{header}.{tampered_payload}.{signature}");
        assert_eq!(
            verify_entitlement(&tampered, NOW).unwrap_err().code,
            "TOKEN_SIGNATURE_INVALID"
        );
    }

    #[cfg(feature = "public")]
    #[test]
    fn rejects_unknown_kid_alg_typ_future_and_bad_signature() {
        assert_eq!(
            verify_entitlement(UNKNOWN_KID, NOW).unwrap_err().code,
            "TOKEN_KEY_UNKNOWN"
        );
        assert_eq!(
            verify_entitlement(ALG_INVALID, NOW).unwrap_err().code,
            "TOKEN_ALG_INVALID"
        );
        assert_eq!(
            verify_entitlement(TYP_INVALID, NOW).unwrap_err().code,
            "TOKEN_TYP_INVALID"
        );
        assert_eq!(
            verify_entitlement(FUTURE, NOW).unwrap_err().code,
            "TOKEN_ISSUED_AT_FUTURE"
        );
        let bad = format!("{}A", &VALID[..VALID.len() - 1]);
        assert_eq!(
            verify_entitlement(&bad, NOW).unwrap_err().code,
            "TOKEN_SIGNATURE_INVALID"
        );
    }

    #[cfg(feature = "public")]
    #[test]
    fn missing_or_empty_features_never_unlock() {
        assert_eq!(
            verify_entitlement(FEATURES_MISSING, NOW).unwrap_err().code,
            "TOKEN_FEATURES_MISSING"
        );
        let manager = LicenseManager::empty();
        let verified = verify_entitlement(EMPTY_FEATURES, NOW).expect("valid empty token");
        manager.lock().unwrap().snapshot = Some(verified.snapshot);
        assert!(!manager.has_feature("market.private.read").unwrap());
    }

    #[test]
    fn effective_now_prevents_clock_rollback_from_extending_grace() {
        let mut value = snapshot();
        value.exp = NOW + 100;
        value.max_seen_unix = NOW + 50;
        assert_eq!(
            evaluate_snapshot(&value, NOW - 10_000, false),
            Evaluation::Active
        );
        value.max_seen_unix = value.exp + OFFLINE_GRACE_SECONDS;
        assert_eq!(
            evaluate_snapshot(&value, NOW - 10_000, false),
            Evaluation::Restricted
        );
    }

    #[test]
    fn online_expiry_is_restricted_even_inside_grace_window() {
        let mut value = snapshot();
        value.exp = NOW - 1;
        assert_eq!(evaluate_snapshot(&value, NOW, true), Evaluation::Restricted);
    }

    #[cfg(feature = "public")]
    #[test]
    fn unauthorized_and_revoke_clear_snapshot() {
        for (status, code) in [(401, None), (409, Some("LICENSE_REVOKED"))] {
            let manager = LicenseManager::empty();
            manager.lock().unwrap().snapshot = Some(snapshot());
            let failure = HttpFailure {
                status: Some(status),
                transport: false,
                body: code.map(|code| json!({"code": code})),
            };
            assert!(failure.revoke());
            let _ = manager.degrade_inner(failure, false);
            assert!(manager.lock().unwrap().snapshot.is_none());
        }
    }

    #[test]
    fn offline_without_previous_valid_snapshot_never_unlocks() {
        let mut value = snapshot();
        value.exp = NOW - 1;
        assert_eq!(
            evaluate_snapshot(&value, NOW, false),
            Evaluation::OfflineGrace
        );
        value.exp = NOW - OFFLINE_GRACE_SECONDS;
        assert_eq!(
            evaluate_snapshot(&value, NOW, false),
            Evaluation::Restricted
        );
    }

    #[test]
    fn offline_grace_boundaries_are_exact() {
        let mut value = snapshot();
        value.exp = NOW;
        value.max_seen_unix = NOW - 1;
        assert_eq!(
            evaluate_snapshot(&value, NOW - 1, false),
            Evaluation::Active
        );
        assert_eq!(
            evaluate_snapshot(&value, NOW, false),
            Evaluation::OfflineGrace
        );
        assert_eq!(
            evaluate_snapshot(&value, NOW + OFFLINE_GRACE_SECONDS - 1, false),
            Evaluation::OfflineGrace,
        );
        assert_eq!(
            evaluate_snapshot(&value, NOW + OFFLINE_GRACE_SECONDS, false),
            Evaluation::Restricted,
        );
    }

    #[test]
    fn snapshot_without_observed_offline_failure_never_enters_grace() {
        let manager = LicenseManager::empty();
        let now = unix_now();
        let mut value = snapshot();
        value.exp = now - 1;
        value.max_seen_unix = now;
        manager.lock().unwrap().snapshot = Some(value);

        assert_eq!(manager.status().unwrap()["state"], "restricted");
        assert!(!manager.has_feature("market.private.read").unwrap());
    }

    #[test]
    fn observed_transport_failure_enters_grace_only_within_fourteen_days() {
        for elapsed_days in [13, 14] {
            let manager = LicenseManager::empty();
            let now = unix_now();
            let expected_exp = now - elapsed_days * 24 * 3600;
            let mut value = snapshot();
            value.exp = expected_exp;
            value.max_seen_unix = now;
            manager.lock().unwrap().snapshot = Some(value);
            let failure = HttpFailure {
                status: None,
                transport: true,
                body: None,
            };

            let result = manager.degrade_inner(failure, false);
            if elapsed_days < 14 {
                let status = result.expect("第 13 天仍应处于离线宽限");
                assert_eq!(status["state"], "offline_grace");
                assert_eq!(
                    manager.status().unwrap()["exp"].as_i64(),
                    Some(expected_exp)
                );
            } else {
                assert_eq!(result.unwrap_err().code, "NETWORK_UNAVAILABLE");
                assert_eq!(manager.status().unwrap()["state"], "restricted");
            }
        }
    }

    #[test]
    fn offline_degrade_preserves_membership_snapshot() {
        let manager = LicenseManager::empty();
        let now = unix_now();
        let mut value = snapshot();
        value.exp = now + 3600;
        value.max_seen_unix = now;
        manager.lock().unwrap().snapshot = Some(value);
        let membership = json!({
            "user_id": "u-membership",
            "orgs": [{"org_id": "org-membership", "grants": []}]
        });
        manager.lock().unwrap().membership = Some(membership.clone());
        let failure = HttpFailure {
            status: None,
            transport: true,
            body: None,
        };

        let degraded = manager
            .degrade_inner(failure, false)
            .expect("有效快照可离线使用");
        assert_eq!(degraded["state"], "active");
        assert_eq!(degraded["membership"], membership);
        assert_eq!(manager.status().unwrap()["membership"], membership);
    }

    #[test]
    fn transport_failure_without_snapshot_is_rejected() {
        let manager = LicenseManager::empty();
        let failure = HttpFailure {
            status: None,
            transport: true,
            body: None,
        };

        assert_eq!(
            manager.degrade_inner(failure, false).unwrap_err().code,
            "NETWORK_UNAVAILABLE"
        );
        assert_eq!(manager.status().unwrap()["state"], "restricted");
    }

    #[test]
    fn observed_failure_with_clock_rollback_never_extends_grace() {
        let manager = LicenseManager::empty();
        let now = unix_now();
        let mut value = snapshot();
        value.exp = now - 3600;
        value.max_seen_unix = value.exp + OFFLINE_GRACE_SECONDS;
        manager.lock().unwrap().snapshot = Some(value);
        let failure = HttpFailure {
            status: None,
            transport: true,
            body: None,
        };

        assert_eq!(
            manager.degrade_inner(failure, false).unwrap_err().code,
            "NETWORK_UNAVAILABLE"
        );
        assert_eq!(manager.status().unwrap()["state"], "restricted");
    }

    #[test]
    fn snapshot_feature_tampering_does_not_match_signed_token() {
        let verified = verify_entitlement(VALID, NOW).expect("valid dev token");
        let mut tampered = verified.snapshot.clone();
        tampered.features.insert("organization.admin".into());
        assert!(!same_entitlement(&verified.snapshot, &tampered));
    }

    #[cfg(feature = "public")]
    #[test]
    fn commercial_support_is_signed_but_deferred() {
        // 键仍在档位里签发（server/db/seed.sql 的 feature_keys_json 含它），
        // 但服务端没有对应 API，客户端必须按不可用处理。启用时只需把键从
        // DEFERRED_FEATURES 删除，本测试随即失败并提醒同步更新 status 输出。
        assert!(DEFERRED_FEATURES.contains(&"support.commercial"));
        let manager = LicenseManager::empty();
        assert!(!manager.has_feature("support.commercial").unwrap());
        assert_eq!(
            manager.status().unwrap().get("supportCommercial").unwrap(),
            "not_integrated"
        );
    }

    #[test]
    fn public_channel_is_explicit() {
        assert_eq!(BUILD_CHANNEL, "public");
    }
}

#[cfg(all(test, not(feature = "public")))]
mod internal_tests {
    use super::*;

    #[tokio::test]
    async fn internal_channel_is_explicit_and_commands_not_applicable() {
        assert_eq!(BUILD_CHANNEL, "internal");
        assert_eq!(
            license_status().get("state").unwrap(),
            "internal_unrestricted"
        );
        assert_eq!(license_activate().await.unwrap_err().code, "NOT_APPLICABLE");
        assert_eq!(license_refresh().await.unwrap_err().code, "NOT_APPLICABLE");
        assert_eq!(license_logout().unwrap_err().code, "NOT_APPLICABLE");
        assert_eq!(
            license_assets_list().await.unwrap_err().code,
            "NOT_APPLICABLE"
        );
        assert_eq!(
            license_asset_download().await.unwrap_err().code,
            "NOT_APPLICABLE"
        );
    }
}
