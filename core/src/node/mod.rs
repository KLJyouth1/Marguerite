//! 局域网移动节点接入层（对标竞品「手机连上工作台」的第一段）。
//!
//! 这一片**只建闸门，不建门**：[`crate::gateway::server`] 至今把监听地址写死成
//! `("127.0.0.1", port)`（不变量 #1），本片不改它。它提供的是「将来真要放行局域网时，
//! 唯一合法的决策路径」——先有配对、再有可撤销令牌、才谈绑定。任何绕过
//! [`decide_bind`] 的 `bind()` 都是缺陷，而不是「还没做」。
//!
//! # 四条不可让的纪律（都落成断言，不写在注释里当装饰）
//!
//! 1. **配对码是一次性的**：`redeem()` 成功即置 `redeemed`，重复使用得
//!    [`PairingDeny::AlreadyRedeemed`]。5 分钟 TTL 之外还有一条 `ClockBehind`：
//!    系统时钟回跳不得把 TTL 变相拉长（`now < created` 直接拒）。
//! 2. **令牌每台设备一份，且只存哈希**：明文只在兑换当场返回一次（[`Grant`]）。
//!    台账落盘的是 SHA-256（[`hash_token`]）——`node_registry.json` 被同步盘/备份
//!    带走时，拿到的是一堆不可重放的摘要，而不是能直接驱动引擎的 bearer 凭据。
//!    网关主令牌（`gateway::auth`）是**整机一份、不可撤销**的，绝不能发给局域网：
//!    手机丢了要能单独吊销它那一台，这就是逐设备令牌存在的全部理由。
//! 3. **作用域不靠自觉**：新配对固定 [`DEFAULT_SCOPES`] = 只读观察；`Command`
//!    （能起任务）必须由已授权设备上的显式 [`NodeRegistry::upgrade`] 升上来，
//!    兑换路径无法一次性给到。
//! 4. **局域网绑定是三重与**：显式 opt-in ∧ 至少一台未撤销的已配对设备 ∧ 地址在
//!    RFC1918 之内（复用 [`crate::audit_store::airgap::is_private_lan`]，与 WP5
//!    外发白名单同一个真相源，避免「出向认 LAN、入向各说各话」）。`0.0.0.0` 与公网
//!    地址一律 [`BindError::NotPrivateLan`]。
//!
//! # 与渠道层的分工
//!
//! 微信/Telegram 等**外部 IM** 走 Python 侧车的 `opensquilla/channels/`（那里已有
//! 配对台账、@门控、`IngressProvenance` 认证血统）；这里是**自己的设备**——手机/平板
//! 经局域网直连本机网关，不经过任何第三方服务器。两条线不共享凭据，只在
//! `decide_bind` 与 `authorize` 这一层各自 fail-closed。

use std::collections::VecDeque;
use std::path::PathBuf;

use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub mod scope_map;

/// 配对码有效期（毫秒）。5 分钟够人在手机上抄完并输入，又短到不用考虑长期外泄。
pub const PAIRING_TTL_MILLIS: i64 = 5 * 60 * 1000;
/// 配对码长度。6 位 × 32 字母表 ≈ 10 亿组合；配合 [`MAX_PENDING_PAIRINGS`] 与一次性
/// 语义，在线猜中的期望值可以忽略。
pub const PAIRING_CODE_LEN: usize = 6;
/// 同时挂着的配对码上限（超了必须先把旧的用掉或等它过期，不再发新码）。
pub const MAX_PENDING_PAIRINGS: usize = 8;
/// 台账里最多保留的**未撤销**设备数。满员时新配对得先撤销一台旧设备。
pub const MAX_DEVICES: usize = 16;
/// 台账总行数硬上限（含已撤销行）。撤销行必须留着，才有「你是被踢的」与
/// 「令牌打错了」这两个可区分的拒绝理由；但它也不能无限长，超限时只淘汰
/// **最老的撤销行**，在用设备永不被挤掉。
pub const MAX_LEDGER_ROWS: usize = MAX_DEVICES * 2;
/// 内存事件账的环形上限。
pub const EVENT_CAP: usize = 64;

/// 字母表刻意去掉 `I O 0 1`：手抄到手机上时这四字符的误读率最高。
/// 长度 32 整除 256，所以 `随机字节 % 32` 是无偏取模（不需要拒绝采样）。
const CODE_ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

/// 设备能做什么。顺序即最小特权方向：`Observe` ⊂ `Interact` ⊂ `Command`。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NodeScope {
    /// 只读一屏快照（工牌/最近任务/工作产物）。
    Observe,
    /// 能与助理互动（投喂/回应搭话），不开起任务的口子。
    Interact,
    /// 能发起任务。局域网里默认拿不到这一档。
    Command,
}

/// 新配对的固定作用域：只读。升级必须走 [`NodeRegistry::upgrade`]。
pub const DEFAULT_SCOPES: [NodeScope; 1] = [NodeScope::Observe];

impl NodeScope {
    pub fn as_str(self) -> &'static str {
        match self {
            NodeScope::Observe => "observe",
            NodeScope::Interact => "interact",
            NodeScope::Command => "command",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "observe" => Some(NodeScope::Observe),
            "interact" => Some(NodeScope::Interact),
            "command" => Some(NodeScope::Command),
            _ => None,
        }
    }
}

/// 一次未兑换（或已兑换后留档）的配对码。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pairing {
    /// 配对码明文。它 5 分钟即失效且一次性，明文落盘只为跨重启仍拒绝重放；
    /// 过期行由 [`NodeRegistry::prune`] 清掉。
    pub code: String,
    /// 用户给这台设备起的名字（"李的四"），仅用于展示与审计。
    pub label: String,
    pub scopes: Vec<NodeScope>,
    pub created_ms: i64,
    pub expires_ms: i64,
    pub redeemed: bool,
}

/// 已配对的设备。`token_hash` 是台账里唯一的凭据形态。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceNode {
    pub id: String,
    pub label: String,
    /// `sha256(明文令牌)` 的十六进制小写。
    pub token_hash: String,
    pub scopes: Vec<NodeScope>,
    pub granted_ms: i64,
    /// 最后一次成功鉴权的时刻；`None` = 兑换后还没真正来过。
    pub last_seen_ms: Option<i64>,
    pub revoked: bool,
}

/// 兑换成功当场返回的一次性凭据（此后任何接口都读不到明文）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Grant {
    pub device: DeviceNode,
    pub token_plain: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PairingDeny {
    /// 码不在台账里（打错 / 已被清理）。
    Unknown,
    /// 超过 TTL。
    Expired,
    /// 已经兑换过 —— 与「打错」区分开，否则用户会以为还能再试。
    AlreadyRedeemed,
    /// 本次时刻早于签发时刻：时钟回跳，拒绝把 TTL 隐性拉长。
    ClockBehind,
    /// 待发码已满。
    QueueFull,
}

impl PairingDeny {
    pub fn as_str(self) -> &'static str {
        match self {
            PairingDeny::Unknown => "unknown",
            PairingDeny::Expired => "expired",
            PairingDeny::AlreadyRedeemed => "already_redeemed",
            PairingDeny::ClockBehind => "clock_behind",
            PairingDeny::QueueFull => "queue_full",
        }
    }

    pub fn explain(self) -> &'static str {
        match self {
            PairingDeny::Unknown => "配对码不存在（打错或已过期清理），请在电脑上重新生成",
            PairingDeny::Expired => "配对码已过期（超过 5 分钟），请重新生成",
            PairingDeny::AlreadyRedeemed => "该配对码已被使用，请重新生成一个新码",
            PairingDeny::ClockBehind => "本机时钟比配对码签发时刻更早，已按可疑处理并拒绝",
            PairingDeny::QueueFull => "待配对设备已满，请先撤销不再使用的设备",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccessDeny {
    /// 令牌哈希没有任何设备对应。
    UnknownToken,
    /// 命中设备但已被撤销。
    Revoked,
    /// 需要某个作用域，而该设备没有。
    ScopeMissing,
    /// 没给任何作用域要求（调用方写错，fail-closed 而不是默认放行）。
    NoScopeRequested,
}

impl AccessDeny {
    pub fn as_str(self) -> &'static str {
        match self {
            AccessDeny::UnknownToken => "unknown_token",
            AccessDeny::Revoked => "revoked",
            AccessDeny::ScopeMissing => "scope_missing",
            AccessDeny::NoScopeRequested => "no_scope_requested",
        }
    }
}

/// 节点侧事件种类。`as_str` 给的是**动作名**，审计方法名由
/// [`to_audit_record`] 统一加 `node.` 前缀（两边各管一半会拼出 `node.node.revoked`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NodeEventKind {
    PairingIssued,
    PairingRedeemed,
    PairingDenied,
    AccessGranted,
    AccessDenied,
    Revoked,
    Upgraded,
}

impl NodeEventKind {
    pub fn as_str(self) -> &'static str {
        match self {
            NodeEventKind::PairingIssued => "pairing.issued",
            NodeEventKind::PairingRedeemed => "pairing.redeemed",
            NodeEventKind::PairingDenied => "pairing.denied",
            NodeEventKind::AccessGranted => "access.granted",
            NodeEventKind::AccessDenied => "access.denied",
            NodeEventKind::Revoked => "revoked",
            NodeEventKind::Upgraded => "upgraded",
        }
    }
}

/// 有界环形事件账（落盘在同一份 JSON 里，重启后仍能看到"谁在什么时候被拒过"）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeEvent {
    pub at_ms: i64,
    pub kind: NodeEventKind,
    /// 设备名 / 配对码 / 令牌哈希前缀之一；绝不写完整令牌。
    pub target: String,
    pub detail: String,
}

/// 节点台账：配对码 + 设备 + 事件。纯数据，落盘由 [`save_registry`] 负责。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeRegistry {
    pub pairings: Vec<Pairing>,
    pub devices: Vec<DeviceNode>,
    pub events: VecDeque<NodeEvent>,
}

/// SHA-256 十六进制小写。只用于令牌摘要，不承担加密强度以外的职责。
pub fn hash_token(token: &str) -> String {
    let mut h = Sha256::new();
    h.update(token.as_bytes());
    let out = h.finalize();
    let mut s = String::with_capacity(NODE_ID_BUFFER_BYTES);
    for b in out {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

/// 生成一次性配对码（6 位，去易混字符）。
pub fn generate_pairing_code() -> String {
    let mut bytes = [0u8; PAIRING_CODE_LEN];
    rand::thread_rng().fill_bytes(&mut bytes);
    // 32 整除 256 ⇒ 取模无偏，不需要拒绝采样。
    bytes
        .iter()
        .map(|b| CODE_ALPHABET[(*b as usize) % CODE_ALPHABET.len()] as char)
        .collect()
}

/// 设备令牌：直接复用网关的 32 字节 base64url 生成器，不另造一套强度。
pub fn generate_device_token() -> String {
    crate::gateway::auth::generate_token()
}

/// 令牌比对沿用 [`crate::gateway::auth::verify`] 的恒定时间实现。
/// 这里比的是 SHA-256 十六进制串，长度固定，不会因前缀相同而早退。
fn token_matches(presented: &str, stored_hash: &str) -> bool {
    crate::gateway::auth::verify(&hash_token(presented), stored_hash)
}

/// 只暴露哈希前缀的审计目标串（完整凭据绝不进事件账/审计）。
fn hash_hint(hash: &str) -> String {
    hash.chars().take(8).collect()
}

impl NodeRegistry {
    /// 签发配对码。返回码明文（供展示/生成二维码），满额则拒绝。
    pub fn issue_pairing(&mut self, label: &str, now_ms: i64) -> Result<String, PairingDeny> {
        self.issue_pairing_with_scopes(label, &DEFAULT_SCOPES, now_ms)
    }

    /// 签发配对码并指定兑换后拿到的作用域。
    ///
    /// 与 [`NodeRegistry::issue_pairing`] 的唯一差别是作用域；`issue_pairing` 保留
    /// 原签名以免动既有调用方与测试。作用域在**签发时**就定死，兑换路径无法改它
    /// （纪律 3：作用域不靠自觉）—— 事后调整只能走 [`NodeRegistry::upgrade`]，
    /// 而 `upgrade` 只对**已配对**设备生效、且只能由桌面主令牌发起。
    ///
    /// `Observe` 会被强制补上：没有只读底座的设备等于被锁在门外（与 `upgrade` 同一条理由）。
    pub fn issue_pairing_with_scopes(
        &mut self,
        label: &str,
        scopes: &[NodeScope],
        now_ms: i64,
    ) -> Result<String, PairingDeny> {
        self.prune(now_ms);
        if self
            .pairings
            .iter()
            .filter(|p| !p.redeemed && p.expires_ms > now_ms)
            .count()
            >= MAX_PENDING_PAIRINGS
        {
            self.push_event(now_ms, NodeEventKind::PairingDenied, label, "queue_full");
            return Err(PairingDeny::QueueFull);
        }
        let mut uniq: Vec<NodeScope> = Vec::new();
        for s in scopes {
            if !uniq.contains(s) {
                uniq.push(*s);
            }
        }
        if !uniq.contains(&NodeScope::Observe) {
            uniq.push(NodeScope::Observe);
        }
        let code = generate_pairing_code();
        self.pairings.push(Pairing {
            code: code.clone(),
            label: label.to_string(),
            scopes: uniq,
            created_ms: now_ms,
            expires_ms: now_ms + PAIRING_TTL_MILLIS,
            redeemed: false,
        });
        self.push_event(now_ms, NodeEventKind::PairingIssued, &code, label);
        Ok(code)
    }

    /// 兑换配对码 ⇒ 一次性明文令牌 + 设备行。码即用即废。
    ///
    /// `presented` 允许与签发时的标签不同（手机上自带机型名），落库以 `presented` 为准，
    /// 因为审计要看的是"实际接入的那台设备"。
    pub fn redeem(
        &mut self,
        code: &str,
        presented: &str,
        now_ms: i64,
    ) -> Result<Grant, PairingDeny> {
        let idx = match self
            .pairings
            .iter()
            .position(|p| crate::gateway::auth::verify(code, &p.code))
        {
            Some(i) => i,
            None => {
                self.push_event(now_ms, NodeEventKind::PairingDenied, code, "unknown");
                return Err(PairingDeny::Unknown);
            }
        };
        // 先把需要的字段拷出来。直接 `let p = &self.pairings[idx]` 再调
        // `self.push_event(.., &p.code, ..)` 是 E0502：共享借用的同时又要可变借用。
        let p = self.pairings[idx].clone();
        if now_ms < p.created_ms {
            self.push_event(
                now_ms,
                NodeEventKind::PairingDenied,
                &p.code,
                "clock_behind",
            );
            return Err(PairingDeny::ClockBehind);
        }
        if p.redeemed {
            self.push_event(
                now_ms,
                NodeEventKind::PairingDenied,
                &p.code,
                "already_redeemed",
            );
            return Err(PairingDeny::AlreadyRedeemed);
        }
        if now_ms >= p.expires_ms {
            self.push_event(now_ms, NodeEventKind::PairingDenied, &p.code, "expired");
            return Err(PairingDeny::Expired);
        }
        // 在用设备满员 ⇒ 拒发（先撤销一台，而不是无声挤掉谁）。
        if self.active_device_count() >= MAX_DEVICES {
            self.push_event(now_ms, NodeEventKind::PairingDenied, &p.code, "device_cap");
            return Err(PairingDeny::QueueFull);
        }
        // 撤销行是历史，不是名额：总行数触顶时淘汰最老的一条撤销行。
        // 走到这里 active < MAX_DEVICES，所以触顶必然意味着存在撤销行；
        // 若一条都没有，devices.push 也只会多出一行，不会挤掉在用设备。
        if self.devices.len() >= MAX_LEDGER_ROWS {
            if let Some(i) = self.devices.iter().position(|d| d.revoked) {
                self.devices.remove(i);
            }
        }
        self.pairings[idx].redeemed = true;

        let label = if presented.trim().is_empty() {
            p.label.clone()
        } else {
            presented.trim().to_string()
        };
        let token_plain = generate_device_token();
        let device = DeviceNode {
            id: format!("node-{}", uuid::Uuid::new_v4()),
            label,
            token_hash: hash_token(&token_plain),
            scopes: p.scopes.clone(),
            granted_ms: now_ms,
            last_seen_ms: None,
            revoked: false,
        };
        self.devices.push(device.clone());
        self.push_event(
            now_ms,
            NodeEventKind::PairingRedeemed,
            &device.id,
            &device.label,
        );
        Ok(Grant {
            device,
            token_plain,
        })
    }

    /// 鉴权并顺手刷新 `last_seen_ms`。要求的作用域必须**全部**具备。
    pub fn authorize(
        &mut self,
        token: &str,
        need: NodeScope,
        now_ms: i64,
    ) -> Result<DeviceNode, AccessDeny> {
        if token.is_empty() {
            self.push_event(now_ms, NodeEventKind::AccessDenied, "", "empty_token");
            return Err(AccessDeny::UnknownToken);
        }
        let idx = match self
            .devices
            .iter()
            .position(|d| token_matches(token, &d.token_hash))
        {
            Some(i) => i,
            None => {
                let hint = hash_hint(&hash_token(token));
                self.push_event(now_ms, NodeEventKind::AccessDenied, &hint, need.as_str());
                return Err(AccessDeny::UnknownToken);
            }
        };
        // 拒绝路径要写事件（`&mut self`），所以先把设备 id 拷出来再调用。
        if self.devices[idx].revoked {
            let id = self.devices[idx].id.clone();
            self.push_event(now_ms, NodeEventKind::AccessDenied, &id, "revoked");
            return Err(AccessDeny::Revoked);
        }
        if !self.devices[idx].scopes.contains(&need) {
            let id = self.devices[idx].id.clone();
            self.push_event(
                now_ms,
                NodeEventKind::AccessDenied,
                &id,
                &format!("scope_missing:{}", need.as_str()),
            );
            return Err(AccessDeny::ScopeMissing);
        }
        self.devices[idx].last_seen_ms = Some(now_ms);
        let d = self.devices[idx].clone();
        self.push_event(now_ms, NodeEventKind::AccessGranted, &d.id, need.as_str());
        Ok(d)
    }

    /// 按设备 id 鉴权并刷新 `last_seen_ms`（供 `/ws` 的逐方法判定使用）。
    ///
    /// 与 [`NodeRegistry::authorize`] 的差别只在**凭据形态**：那条按令牌哈希查，
    /// 这条按 id 查 —— 握手阶段已经把令牌换成连接身份，方法级判定不该再拿明文令牌
    /// 重新比对一遍（多一次哈希比对，且让明文在请求路径上多活一段）。
    ///
    /// 语义与 `authorize` 一致：不存在 / 已撤销 / 作用域不足都 fail-closed，
    /// 且拒绝路径**写事件**。返回是否放行。
    pub fn authorize_device_by_id(
        &mut self,
        device_id: &str,
        need: NodeScope,
        now_ms: i64,
    ) -> bool {
        let idx = match self.devices.iter().position(|d| d.id == device_id) {
            Some(i) => i,
            None => {
                self.push_event(
                    now_ms,
                    NodeEventKind::AccessDenied,
                    device_id,
                    "unknown_device",
                );
                return false;
            }
        };
        if self.devices[idx].revoked {
            let id = self.devices[idx].id.clone();
            self.push_event(now_ms, NodeEventKind::AccessDenied, &id, "revoked");
            return false;
        }
        if !crate::node::scope_map::scope_satisfies(&self.devices[idx].scopes, need) {
            let id = self.devices[idx].id.clone();
            self.push_event(
                now_ms,
                NodeEventKind::AccessDenied,
                &id,
                &format!("scope_missing:{}", need.as_str()),
            );
            return false;
        }
        self.devices[idx].last_seen_ms = Some(now_ms);
        let d = self.devices[idx].clone();
        self.push_event(now_ms, NodeEventKind::AccessGranted, &d.id, need.as_str());
        true
    }

    /// 撤销一台设备。返回是否真的撤销过（重复撤销返回 false，便于 UI 如实提示）。
    pub fn revoke(&mut self, device_id: &str, now_ms: i64) -> bool {
        let idx = self
            .devices
            .iter()
            .position(|d| d.id == device_id && !d.revoked);
        match idx {
            Some(i) => {
                self.devices[i].revoked = true;
                let (id, label) = (self.devices[i].id.clone(), self.devices[i].label.clone());
                self.push_event(now_ms, NodeEventKind::Revoked, &id, &label);
                true
            }
            None => false,
        }
    }

    /// 按设备令牌查台账行（**无论是否已撤销**）；不刷新 `last_seen`、不写事件。
    ///
    /// 这是为 `/api/phone/revoke` 的**幂等撤销**准备的：`authorize` 对已撤销设备
    /// fail-closed 报 `AccessDeny::Revoked`——这对「读取进度」这类访问入口是对的；
    /// 但「撤销本机配对」的语义里，「早已撤销」本身就是成功终态，若只能走
    /// `authorize` 就会让手机上第二次点「解除配对」得到 401 +「授权已失效」的
    /// 误导提示（Net.kt `revoke()` 要的是 200 + `revoked:true`）。
    pub fn device_by_token(&self, token: &str) -> Option<&DeviceNode> {
        if token.is_empty() {
            return None;
        }
        self.devices
            .iter()
            .find(|d| token_matches(token, &d.token_hash))
    }

    /// 升/降作用域。**只能由已鉴权的本机操作发起**（调用方负责先过 authorize 或本地 UI），
    /// 兑换路径拿不到这个函数，所以「一贴码就拿到 Command」在类型上不成立。
    pub fn upgrade(&mut self, device_id: &str, scopes: &[NodeScope], now_ms: i64) -> bool {
        let mut uniq: Vec<NodeScope> = Vec::new();
        for s in scopes {
            if !uniq.contains(s) {
                uniq.push(*s);
            }
        }
        // 只读观察是所有设备的底座，不允许被误操作清空后把设备锁死在门外。
        if !uniq.contains(&NodeScope::Observe) {
            uniq.push(NodeScope::Observe);
        }
        match self
            .devices
            .iter()
            .position(|d| d.id == device_id && !d.revoked)
        {
            Some(i) => {
                self.devices[i].scopes = uniq;
                // 先把 detail 变成 owned String：`names` 借用了 self.devices[i]，
                // 若活到 push_event(&mut self) 的实参位置就是 E0502。
                let detail = self.devices[i]
                    .scopes
                    .iter()
                    .map(|s| s.as_str())
                    .collect::<Vec<&str>>()
                    .join(",");
                let id = self.devices[i].id.clone();
                self.push_event(now_ms, NodeEventKind::Upgraded, &id, &detail);
                true
            }
            None => false,
        }
    }

    pub fn devices(&self) -> &[DeviceNode] {
        &self.devices
    }

    /// 未撤销且已配对的设备数 —— [`decide_bind`] 的第二个条件就数这个。
    pub fn active_device_count(&self) -> usize {
        self.devices.iter().filter(|d| !d.revoked).count()
    }

    /// 清掉过期且未兑换的码（已兑换的行留着，它承担"这个码用过了"的记忆）。
    /// 返回删除条数。
    pub fn prune(&mut self, now_ms: i64) -> usize {
        let before = self.pairings.len();
        self.pairings
            .retain(|p| p.redeemed || p.expires_ms > now_ms);
        before - self.pairings.len()
    }

    fn push_event(&mut self, at_ms: i64, kind: NodeEventKind, target: &str, detail: &str) {
        if self.events.len() >= EVENT_CAP {
            self.events.pop_front();
        }
        self.events.push_back(NodeEvent {
            at_ms,
            kind,
            target: target.to_string(),
            detail: detail.to_string(),
        });
    }
}

/// 绑定地址的判定结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BindDecision {
    /// 回环：本机默认形态，永远允许。
    Loopback,
    /// 局域网：三个条件同时成立才走到这里，调用方据此**才**可以 bind。
    PrivateLan,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BindError {
    /// 用户没有显式打开局域网开关（默认状态）。
    NotOptedIn,
    /// 打开了开关但一台设备都没配对：纯粹多开一个口子，没有收益。
    NoPairedDevice,
    /// 地址不在 RFC1918（含 `0.0.0.0`、公网 IP、非法字面量）。
    NotPrivateLan,
}

impl BindError {
    pub fn as_str(self) -> &'static str {
        match self {
            BindError::NotOptedIn => "not_opted_in",
            BindError::NoPairedDevice => "no_paired_device",
            BindError::NotPrivateLan => "not_private_lan",
        }
    }

    pub fn explain(self) -> &'static str {
        match self {
            BindError::NotOptedIn => "局域网访问未开启（默认关闭）。请先在设置里显式放行。",
            BindError::NoPairedDevice => {
                "已开启局域网但没有任何已配对设备：不会绑定，请先配对一台手机。"
            }
            BindError::NotPrivateLan => {
                "只允许绑定 RFC1918 内网地址；公网地址与 0.0.0.0 一律拒绝。"
            }
        }
    }
}

/// 唯一合法的「要不要开局域网监听」判据。
///
/// 按**成本从低到高**短路：先看开关，再看有没有设备，最后才做地址解析。
/// 顺序是有意义的 —— 前两条是布尔/计数，第三条要解析 IP；更重要的是，
/// 「开了开关但没设备」不该把地址合法性拿来做借口。
pub fn decide_bind(
    host: &str,
    opted_in: bool,
    active_devices: usize,
) -> Result<BindDecision, BindError> {
    if crate::audit_store::airgap::is_loopback(host) {
        return Ok(BindDecision::Loopback);
    }
    if !opted_in {
        return Err(BindError::NotOptedIn);
    }
    if active_devices == 0 {
        return Err(BindError::NoPairedDevice);
    }
    if crate::audit_store::airgap::is_private_lan(host) {
        Ok(BindDecision::PrivateLan)
    } else {
        Err(BindError::NotPrivateLan)
    }
}

// ───────────────────────────── 落盘 ─────────────────────────────

fn config_path(file: &str) -> PathBuf {
    crate::persistence::config::Config::config_dir().join(file)
}

fn registry_path() -> PathBuf {
    config_path("node_registry.json")
}

/// 读台账。**解析失败回落空台账**而不是沿用上次内存值：
/// 半截文件里可能留着一个"看起来还没兑换"的配对码，把它当有效凭据读回来等于
/// 让一次崩溃换来一个可被他人重放的窗口。空台账的代价只是"再配一次"。
pub fn load_registry() -> NodeRegistry {
    match std::fs::read_to_string(registry_path()) {
        Ok(raw) => serde_json::from_str(&raw).unwrap_or_default(),
        Err(_) => NodeRegistry::default(),
    }
}

/// 原子写（同 [`crate::persistence::write_json_atomic`]：先临时文件再 rename）。
pub fn save_registry(reg: &NodeRegistry) -> Result<(), String> {
    let json = serde_json::to_string_pretty(reg).map_err(|e| format!("序列化失败: {e}"))?;
    crate::persistence::write_json_atomic(&registry_path(), &json)
        .map_err(|e| format!("写入失败: {e}"))
}

/// 把一条节点事件转成治理审计记录（`audit_store` 的哈希链里留下第三方不可抵赖的一行）。
pub fn to_audit_record(e: &NodeEvent) -> crate::audit_store::AuditRecord {
    let ts = chrono::DateTime::from_timestamp_millis(e.at_ms)
        .map(|t| t.to_rfc3339())
        .unwrap_or_else(|| e.at_ms.to_string());
    crate::audit_store::AuditRecord::new(
        ts,
        "node",
        format!("node.{}", e.kind.as_str()),
        &e.target,
        &e.detail,
    )
}

// MAGIC-NUMBERS: 以下常量替代原先散落在调用点的裸数字。
/// 节点标识渲染的预分配容量。
const NODE_ID_BUFFER_BYTES: usize = 64;

#[cfg(test)]
mod tests {
    use super::*;

    const T0: i64 = 1_700_000_000_000;

    /// 逐字符断言字母表，而不是"看起来差不多"：I/O/0/1 混进来，用户手抄就会撞
    /// Unknown（码不存在），而报错信息并不会说"你抄错了"。
    #[test]
    fn pairing_code_alphabet_excludes_lookalikes() {
        assert_eq!(CODE_ALPHABET.len(), 32);
        for ch in ['I', 'O', '0', '1'] {
            assert!(
                !CODE_ALPHABET.iter().any(|b| *b as char == ch),
                "字母表必须去掉易混字符 {ch}"
            );
        }
        let c = generate_pairing_code();
        assert_eq!(c.len(), PAIRING_CODE_LEN);
        assert!(
            c.chars()
                .all(|ch| CODE_ALPHABET.iter().any(|b| *b as char == ch)),
            "生成的码必须全取自字母表：{c}"
        );
        assert_ne!(
            generate_pairing_code(),
            generate_pairing_code(),
            "连续两次不应相同"
        );
    }

    #[test]
    fn redeem_is_single_use_and_returns_plaintext_once() {
        let mut r = NodeRegistry::default();
        let code = r.issue_pairing("我的手机", T0).unwrap();
        let grant = r.redeem(&code, "iPhone 15", T0 + 1000).unwrap();
        assert_eq!(grant.device.label, "iPhone 15");
        assert_eq!(grant.device.last_seen_ms, None, "兑换≠来过");
        assert_eq!(grant.device.scopes, DEFAULT_SCOPES.to_vec());
        assert_eq!(grant.token_plain.len(), 43, "网关同款 32 字节 base64url");

        // 重放同一个码必须被拒，且理由不是"打错"。
        assert_eq!(
            r.redeem(&code, "别的设备", T0 + 2000),
            Err(PairingDeny::AlreadyRedeemed)
        );
        // 台账里存的必须是摘要：明文令牌不得出现在任何可回读字段上。
        let dumped = serde_json::to_string(&r).unwrap();
        assert!(
            !dumped.contains(&grant.token_plain),
            "落盘 JSON 里绝不能出现明文设备令牌"
        );
        assert!(dumped.contains(&hash_token(&grant.token_plain)));
    }

    #[test]
    fn expired_and_clock_behind_and_unknown_are_distinct_denials() {
        let mut r = NodeRegistry::default();
        let code = r.issue_pairing("pad", T0).unwrap();
        assert_eq!(
            r.redeem(&code, "pad", T0 + PAIRING_TTL_MILLIS),
            Err(PairingDeny::Expired),
            "恰好在到期时刻即失效（>= 而非 >）"
        );

        let mut r2 = NodeRegistry::default();
        let c2 = r2.issue_pairing("pad", T0).unwrap();
        assert_eq!(
            r2.redeem(&c2, "pad", T0 - 1),
            Err(PairingDeny::ClockBehind),
            "时钟回跳不得被当成「还没过期」"
        );

        let mut r3 = NodeRegistry::default();
        r3.issue_pairing("pad", T0).unwrap();
        assert_eq!(
            r3.redeem("ZZZZZZ", "pad", T0 + 1),
            Err(PairingDeny::Unknown)
        );
    }

    #[test]
    fn pending_pairing_queue_is_bounded() {
        let mut r = NodeRegistry::default();
        for i in 0..MAX_PENDING_PAIRINGS {
            assert!(r.issue_pairing(&format!("dev{i}"), T0).is_ok());
        }
        assert_eq!(
            r.issue_pairing("one too many", T0 + 1),
            Err(PairingDeny::QueueFull)
        );
        // 过期后腾出的位置可以复用（而不是永久堵死）。
        let pruned = r.prune(T0 + PAIRING_TTL_MILLIS + 1);
        assert_eq!(pruned, MAX_PENDING_PAIRINGS);
        assert!(r
            .issue_pairing("fresh", T0 + PAIRING_TTL_MILLIS + 2)
            .is_ok());
    }

    #[test]
    fn authorize_checks_token_revocation_and_scope() {
        let mut r = NodeRegistry::default();
        let code = r.issue_pairing("手机", T0).unwrap();
        let g = r.redeem(&code, "手机", T0).unwrap();
        let tok = g.token_plain.clone();

        let seen = r.authorize(&tok, NodeScope::Observe, T0 + 5000).unwrap();
        assert_eq!(
            seen.last_seen_ms,
            Some(T0 + 5000),
            "成功鉴权必须刷新在网时刻"
        );

        // 默认作用域只有 Observe：Command 在兑换路径上拿不到。
        assert_eq!(
            r.authorize(&tok, NodeScope::Command, T0 + 6000),
            Err(AccessDeny::ScopeMissing)
        );
        assert_eq!(
            r.authorize("totally-wrong", NodeScope::Observe, T0 + 6000),
            Err(AccessDeny::UnknownToken)
        );
        assert_eq!(
            r.authorize("", NodeScope::Observe, T0 + 6000),
            Err(AccessDeny::UnknownToken),
            "空令牌不得命中任何设备"
        );

        // 撤销即时生效，且撤销理由与"令牌不对"可区分（用户要知道是被踢了，不是打错）。
        assert!(r.revoke(&g.device.id, T0 + 7000));
        assert_eq!(
            r.authorize(&tok, NodeScope::Observe, T0 + 8000),
            Err(AccessDeny::Revoked)
        );
        assert!(!r.revoke(&g.device.id, T0 + 9000), "重复撤销返回 false");
        assert_eq!(r.active_device_count(), 0);
    }

    #[test]
    fn upgrade_adds_scope_but_never_strips_observe() {
        let mut r = NodeRegistry::default();
        let code = r.issue_pairing("手机", T0).unwrap();
        let g = r.redeem(&code, "手机", T0).unwrap();
        let id = g.device.id.clone();

        assert!(r.upgrade(&id, &[NodeScope::Command], T0 + 1));
        let d = &r.devices()[0];
        assert!(d.scopes.contains(&NodeScope::Command));
        assert!(
            d.scopes.contains(&NodeScope::Observe),
            "升级不得把只读底座清空"
        );
        assert_eq!(d.scopes.len(), 2, "重复作用域不得堆叠");
        // 已撤销的设备升不动。
        r.revoke(&id, T0 + 2);
        assert!(!r.upgrade(&id, &[NodeScope::Interact], T0 + 3));
    }

    #[test]
    fn bind_decision_is_opt_in_and_devices_and_rfc1918() {
        // 回环永远允许，且不需要开关（默认形态不得因为新增判据而变红）。
        for h in ["127.0.0.1", "localhost", "::1"] {
            assert_eq!(decide_bind(h, false, 0), Ok(BindDecision::Loopback), "{h}");
        }
        assert_eq!(
            decide_bind("192.168.1.10", false, 3),
            Err(BindError::NotOptedIn)
        );
        assert_eq!(
            decide_bind("192.168.1.10", true, 0),
            Err(BindError::NoPairedDevice),
            "开了开关但没设备 = 白开门，拒"
        );
        assert_eq!(
            decide_bind("192.168.1.10", true, 1),
            Ok(BindDecision::PrivateLan)
        );
        for h in ["0.0.0.0", "8.8.8.8", "179.96.0.9", "not-an-host", ""] {
            assert_eq!(
                decide_bind(h, true, 1),
                Err(BindError::NotPrivateLan),
                "{h}"
            );
        }
        // 172.16/12 只在 16..=31 段内算内网
        assert_eq!(
            decide_bind("172.15.0.1", true, 1),
            Err(BindError::NotPrivateLan)
        );
        assert_eq!(
            decide_bind("172.32.0.1", true, 1),
            Err(BindError::NotPrivateLan)
        );
        assert_eq!(
            decide_bind("172.20.0.1", true, 1),
            Ok(BindDecision::PrivateLan)
        );
        assert_eq!(
            decide_bind("10.1.2.3", true, 1),
            Ok(BindDecision::PrivateLan)
        );
    }

    /// 在用设备封顶：满员时拒发新配对；撤销行留在台账（占历史不占名额），
    /// 所以被踢的那台报的是 Revoked 而不是「令牌不认识」。
    #[test]
    fn device_ledger_is_capped_without_forgetting_revocations() {
        let mut r = NodeRegistry::default();
        let mut tokens = Vec::new();
        for i in 0..MAX_DEVICES {
            let code = r.issue_pairing(&format!("d{i}"), T0 + i as i64).unwrap();
            let g = r.redeem(&code, "x", T0 + i as i64).unwrap();
            tokens.push(g.token_plain);
        }
        assert_eq!(r.devices.len(), MAX_DEVICES);
        assert_eq!(r.active_device_count(), MAX_DEVICES);

        let over = r.issue_pairing("overflow", T0 + 100).unwrap();
        assert_eq!(
            r.redeem(&over, "x", T0 + 100),
            Err(PairingDeny::QueueFull),
            "满员时必须拒发，而不是无声挤掉一台在用设备"
        );

        // 撤销一台 ⇒ 名额回来了，撤销行本身仍然查得到。
        let first_id = r.devices()[0].id.clone();
        let first_token = tokens[0].clone();
        assert!(r.revoke(&first_id, T0 + 200));
        let code = r.issue_pairing("next", T0 + 300).unwrap();
        assert!(r.redeem(&code, "x", T0 + 300).is_ok());
        assert_eq!(
            r.devices().len(),
            MAX_DEVICES + 1,
            "撤销行不占在用名额，也不得被立刻清掉"
        );
        assert!(r.devices().iter().any(|d| d.id == first_id && d.revoked));
        assert_eq!(
            r.authorize(&first_token, NodeScope::Observe, T0 + 400),
            Err(AccessDeny::Revoked),
            "被撤销的设备要报 Revoked，不得退化成 UnknownToken（用户要知道是被踢了）"
        );
    }

    /// 总行数触顶时只淘汰最老的撤销行，在用设备一行都不能少。
    #[test]
    fn ledger_row_cap_evicts_oldest_revocation_only() {
        fn pair(r: &mut NodeRegistry, i: i64) -> String {
            let code = r.issue_pairing(&format!("d{i}"), T0 + i).unwrap();
            r.redeem(&code, "x", T0 + i).unwrap().device.id
        }
        let mut r = NodeRegistry::default();
        // 铺满一轮再全部撤销：撤销行是历史，不占在用名额。
        let round1: Vec<String> = (0..MAX_DEVICES as i64).map(|i| pair(&mut r, i)).collect();
        for id in &round1 {
            assert!(r.revoke(id, T0));
        }
        assert_eq!(r.active_device_count(), 0, "撤销后一个都不该算在用");
        // 再铺满一轮 ⇒ 行数正好触顶（16 条撤销历史 + 16 条在用）。
        let round2: Vec<String> = (0..MAX_DEVICES as i64)
            .map(|i| pair(&mut r, 200 + i))
            .collect();
        assert_eq!(r.devices().len(), MAX_LEDGER_ROWS);
        assert_eq!(r.active_device_count(), MAX_DEVICES);

        // 触顶后再配一台：淘汰的必须是撤销行，在用的一行都不能少。
        assert!(r.revoke(&round2[0], T0 + 300));
        assert!(r.revoke(&round2[1], T0 + 300));
        let kept = round2[2].clone();
        let new_id = pair(&mut r, 400);
        assert_eq!(r.devices().len(), MAX_LEDGER_ROWS, "总行数不得越过硬上限");
        assert_eq!(r.active_device_count(), MAX_DEVICES - 2 + 1);
        assert!(
            r.devices().iter().any(|d| d.id == kept && !d.revoked),
            "在用设备被挤掉了 —— 淘汰只准动撤销行"
        );
        assert!(r.devices().iter().any(|d| d.id == new_id && !d.revoked));
    }

    #[test]
    fn event_ledger_is_bounded_and_never_carries_a_credential() {
        let mut r = NodeRegistry::default();
        let code = r.issue_pairing("手机", T0).unwrap();
        let g = r.redeem(&code, "手机", T0).unwrap();
        for i in 0..(EVENT_CAP * 2) as i64 {
            // 成功与失败交错，把事件账顶过上限，验证环形淘汰留的是最新一批
            r.authorize(&g.token_plain, NodeScope::Observe, T0 + 1000 + i)
                .ok();
            r.authorize("bogus-token", NodeScope::Observe, T0 + 1000 + i)
                .ok();
        }
        assert!(
            r.events.len() <= EVENT_CAP,
            "事件账必须封顶：{}",
            r.events.len()
        );
        assert_eq!(r.events.back().unwrap().kind, NodeEventKind::AccessDenied);
        let dumped = serde_json::to_string(&r.events).unwrap();
        assert!(
            !dumped.contains(&g.token_plain),
            "事件里不得出现明文设备令牌"
        );
        assert!(
            !dumped.contains(&g.device.token_hash),
            "事件里连完整令牌哈希都不该出现（只留 8 位前缀做线索）"
        );
    }

    #[test]
    fn registry_round_trips_under_injected_dir() {
        let dir = isolated_dir();
        crate::persistence::config::Config::set_config_dir_override(dir.clone());
        let mut r = NodeRegistry::default();
        let code = r.issue_pairing("手机", T0).unwrap();
        let g = r.redeem(&code, "手机", T0).unwrap();
        save_registry(&r).unwrap();

        let back = load_registry();
        assert_eq!(back.devices, r.devices);
        assert_eq!(back.pairings, r.pairings);
        assert_eq!(back.active_device_count(), 1);
        // 重启后仍然认得"这个码用过了"，重放依旧被拒。
        assert!(back.pairings[0].redeemed);
        assert!(!code.is_empty() && g.device.id.starts_with("node-"));

        // 鉴权在重启后照常可用（凭据不依赖进程内状态）。
        let mut back2 = back;
        assert!(back2
            .authorize(&g.token_plain, NodeScope::Observe, T0 + 1)
            .is_ok());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn corrupt_registry_fails_closed_to_empty() {
        let dir = isolated_dir();
        crate::persistence::config::Config::set_config_dir_override(dir.clone());
        std::fs::write(registry_path(), b"{ this is not json").unwrap();
        let r = load_registry();
        assert!(r.devices.is_empty(), "坏文件必须回落空台账，不得凭空有设备");
        assert!(r.pairings.is_empty(), "坏文件里的配对码一律当不存在");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn audit_records_name_the_node_face() {
        let e = NodeEvent {
            at_ms: T0,
            kind: NodeEventKind::Revoked,
            target: "node-x".into(),
            detail: "我的手机".into(),
        };
        let rec = to_audit_record(&e);
        assert_eq!(rec.actor, "node");
        assert_eq!(rec.method, "node.revoked");
        assert_eq!(rec.target, "node-x");
        assert_eq!(rec.result, "我的手机");
        assert!(
            rec.timestamp.ends_with("Z") || rec.timestamp.contains('+'),
            "应为 RFC3339: {}",
            rec.timestamp
        );
    }

    /// `device_by_token` 是撤销端点的定位入口：命中**含已撤销行**（幂等撤销的前提），
    /// 且不产生任何副作用（不刷 last_seen、不写事件账）。
    #[test]
    fn device_by_token_finds_revoked_rows_without_side_effects() {
        let mut r = NodeRegistry::default();
        let code = r.issue_pairing("手机", T0).unwrap();
        let g = r.redeem(&code, "手机", T0).unwrap();
        let tok = g.token_plain.clone();

        let found = r.device_by_token(&tok).expect("兑换后必须查得到");
        assert_eq!(found.id, g.device.id);
        assert_eq!(found.last_seen_ms, None, "定位查询不得刷新在网时刻");
        assert!(!found.revoked);

        r.revoke(&g.device.id, T0 + 1);
        let found = r
            .device_by_token(&tok)
            .expect("撤销行仍须可定位（幂等撤销）");
        assert!(found.revoked);

        assert!(r.device_by_token("").is_none(), "空令牌不得命中");
        assert!(r.device_by_token("bogus").is_none());
    }

    fn isolated_dir() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("marguerite-node-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// `decide_bind` 的三条否定判据必须逐条钉死——监听地址是整个远程控制面的
    /// 第一道闸，判据只能靠测试守着，不能靠「读代码看起来对」。
    ///
    /// 三重与（显式 opt-in ∧ 至少一台未撤销设备 ∧ RFC1918）缺一条就必须拒绝，
    /// 而回环永远放行（否则桌面端本身起不来）。
    #[test]
    fn p0_decide_bind_rejects_public_and_unopted_and_deviceless() {
        // 回环：无论开关与设备数如何都放行，且归一化成 Loopback。
        for host in ["127.0.0.1", "127.0.0.2", "::1", "localhost"] {
            assert_eq!(
                decide_bind(host, false, 0).unwrap(),
                BindDecision::Loopback,
                "回环地址 {host} 必须无条件放行"
            );
            assert_eq!(
                decide_bind(host, true, 3).unwrap(),
                BindDecision::Loopback,
                "回环地址 {host} 即使开了开关也仍按回环处理"
            );
        }

        // 判据一：没开开关 → 拒绝，哪怕地址是私网且已配对。
        assert!(
            matches!(
                decide_bind("192.168.1.10", false, 2),
                Err(BindError::NotOptedIn)
            ),
            "未显式 opt-in 必须拒绝，不能因为「地址是私网且有设备」就放行"
        );

        // 判据二：开了开关但零设备 → 拒绝（纯多开一个口子，没有收益）。
        assert!(
            matches!(
                decide_bind("192.168.1.10", true, 0),
                Err(BindError::NoPairedDevice)
            ),
            "零未撤销设备必须拒绝"
        );

        // 判据三：开关 ∧ 设备都有，但地址不是 RFC1918 → 拒绝。
        // `0.0.0.0` 是「所有网卡」，一旦放行等于把回环之外的口子全开，必须判红。
        for host in ["0.0.0.0", "8.8.8.8", "203.0.113.7", "not-an-ip"] {
            assert!(
                matches!(decide_bind(host, true, 2), Err(BindError::NotPrivateLan)),
                "{host} 不在 RFC1918 内，必须拒绝"
            );
        }

        // 三条同时成立才放行，且返回 PrivateLan（调用方据此保留用户请求的地址）。
        for host in ["10.0.0.5", "172.16.4.9", "172.31.255.254", "192.168.1.10"] {
            assert_eq!(
                decide_bind(host, true, 1).unwrap(),
                BindDecision::PrivateLan,
                "{host} 属于 RFC1918 且三条判据齐备，必须放行"
            );
        }

        // 边界：172.15/172.32 不在 172.16.0.0/12 内，必须拒绝（防「看着像私网」误放）。
        for host in ["172.15.0.1", "172.32.0.1"] {
            assert!(
                matches!(decide_bind(host, true, 1), Err(BindError::NotPrivateLan)),
                "{host} 不属于 172.16.0.0/12，必须拒绝"
            );
        }
    }

    /// `BindError` 的两个出口都必须能给出**可读**原因：日志里只写枚举名等于没写。
    #[test]
    fn p0_bind_error_reasons_are_human_readable() {
        for err in [
            BindError::NotOptedIn,
            BindError::NoPairedDevice,
            BindError::NotPrivateLan,
        ] {
            assert!(!err.as_str().is_empty());
            assert!(
                err.explain().chars().count() > 10,
                "{err:?} 的 explain 必须是一句人能读懂的话"
            );
        }
    }
}
