//! 桌面回执的**像素证据轨**（observe→act→verify 的像素侧）。
//!
//! # 为什么要单独一条轨
//!
//! 结构化轨（[`crate::desktop_automation::driver::observe_effect`]）比较的是**控件节点摘要**，
//! 它能说「值变了」「节点没了」，但说不出「屏幕上到底哪儿动了」。审计里原本有两个键
//! `before_snapshot` / `after_snapshot`，语义是屏幕快照，实际**恒为 `null`** ——
//! 于是「采集失败」「没采集」「采集成功但画面无变化」三件完全不同的事被抹成同一个 `null`。
//! 本模块把三者拆开，并把 [`crate::vision::diff::pixel_diff`] 真实接进桌面回执：
//!
//! - **动作前后各采一帧**（RGBA8 行优先缓冲，[`Frame`]）；
//! - 两帧算 `pixel_diff` → [`DiffRegion`] 列表，并把**帧哈希**（SHA-256，非原始字节）写进回执；
//! - 采不到就**显式记录 `code` + `reason`**，绝不写 `null` 冒充「已采集」，也绝不写
//!   「无变化」冒充「采到了」。
//!
//! # 语义不变量（与结构化轨的关系）
//!
//! 1. 像素轨**不推翻**结构化轨：`ActionReceipt.verified` / `effect` 仍只由节点摘要决定，
//!    `no_observable_change` 依旧**不算**已验证（即便像素区一片花）。
//! 2. 「采集成功但两帧哈希相同」= `unchanged`；「哈希不同但没有像素越过阈值」= `below_threshold`；
//!    「两帧尺寸不一致」= `incomparable`；「任一帧采不到」= `capture_failed`。四者是不同事实，
//!    分别有各自的 `status`，不许互相冒充。
//! 3. 审计与回执里**只存哈希与区域**，不存屏幕字节（隐私 + 体积）。`path` 键保留但显式为
//!    `null`，并用 `retention: "hash_only"` 说明「刻意不落盘」，而不是「忘了落盘」。
//!
//! # 可注入性（测试必须能在无显示器 / 无权限 / CI 上跑）
//!
//! 帧来源是 [`FrameSource`] trait（也接受闭包，见 [`source_from_fn`]），解析顺序：
//! 线程局部覆盖（[`set_source_override`]，单测用）→ 进程级全局后端
//! （[`set_global_source`]，生产接线用）→ [`NoCaptureFrameSource`]。
//! 最后一个是**默认值**：它永远返回 [`CaptureError::Unsupported`]，回执里就会出现
//! 明确的 `capture_failed` + `platform_unsupported`。这是刻意的诚实缺省 ——
//! 真实桌面截图后端需要额外的 Win32 GDI 绑定（见模块头下方「生产接线」），
//! **注册了才有像素，没注册就明说没注册**，不允许拿假帧冒充真屏幕。
//!
//! # 生产接线（尚未接通，如实登记）
//!
//! `windows` crate 当前只启用了 COM/UIA/Shell/Job 等 feature，**没有** `Win32_Graphics_Gdi`，
//! 因此本模块不内联 GDI 截屏实现（`GetDC`/`CreateCompatibleDC`/`BitBlt`/`GetDIBits` 全都编不进来）。
//! 接线方式：在 `core/Cargo.toml` 的 `[target.'cfg(windows)'.dependencies] windows.features`
//! 追加 `"Win32_Graphics_Gdi"`，实现一个 `GdiFrameSource: FrameSource`（返回 RGBA8 `Frame`，
//! 采不到时按真实错误映射为 [`CaptureError::PermissionDenied`] / [`CaptureError::Failed`]），
//! 然后在 `desktop_automation::registry::AppRegistry::global()` 里
//! `pixel_evidence::set_global_source(Arc::new(GdiFrameSource))`。调用点无需改动。
//!
//! ⚠️ 帧来源**不得 panic**：`capture` 的返回值就是唯一的事实通道，panic 会把整条
//! `desktop.action` 打挂（与 `windows_uia` 的「超时可控、不挂调用方」同一纪律）。

use std::cell::RefCell;
use std::sync::{Arc, Mutex, OnceLock};

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::vision::diff::{pixel_diff, DiffRegion};

/// 单帧像素缓冲的上限（128 MiB）：覆盖 8K 单屏 RGBA（≈132 MB 会被拒），
/// 超过即判为「采集结果不可信」，宁缺毋假。
pub const MAX_FRAME_BYTES: usize = 128 * 1024 * 1024;

/// 单边最大像素数（16384）：拦住「尺寸声明合理但总字节超限」之外的异常元数据。
pub const MAX_FRAME_EDGE: u32 = 16384;

/// 未注册后端时的固定理由（会原样出现在回执的 `reason` 里）。
pub const NO_BACKEND_REASON: &str =
    "未注册像素帧采集后端（真实桌面截图需 Win32 GDI 绑定，调用 pixel_evidence::set_global_source 接线后才有像素证据）";

// ────────────────────────────── 帧 ──────────────────────────────

/// 一帧已解码的 RGBA8 行优先屏幕缓冲。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Frame {
    /// 构造并校验：`rgba.len()` 必须恰为 `width * height * 4`，尺寸与总字节须在上限内。
    ///
    /// 校验放在构造点，是为了让下游的 `pixel_diff` 返回空**只可能是**「两图一致」
    /// （该函数对「长度不符 / 尺寸为 0」也返回空，混在缓冲里就无法区分了）。
    pub fn new(width: u32, height: u32, rgba: Vec<u8>) -> Result<Self, CaptureError> {
        if width == 0 || height == 0 {
            return Err(CaptureError::Failed(format!(
                "帧尺寸非法（{width}x{height}），零面积无法比较像素"
            )));
        }
        if width > MAX_FRAME_EDGE || height > MAX_FRAME_EDGE {
            return Err(CaptureError::Failed(format!(
                "帧尺寸超出上限（{width}x{height}，单边最多 {MAX_FRAME_EDGE}）"
            )));
        }
        let expected = (width as usize)
            .saturating_mul(height as usize)
            .saturating_mul(4);
        if rgba.len() != expected {
            return Err(CaptureError::Failed(format!(
                "帧缓冲长度不符：声明 {width}x{height} 需要 {expected} 字节，实得 {}",
                rgba.len()
            )));
        }
        if rgba.len() > MAX_FRAME_BYTES {
            return Err(CaptureError::Failed(format!(
                "帧缓冲超出上限：{} 字节 > {MAX_FRAME_BYTES}",
                rgba.len()
            )));
        }
        Ok(Frame {
            width,
            height,
            rgba,
        })
    }

    /// 纯色帧（单测 / 夹具用；**不**代表任何真实屏幕内容）。
    ///
    /// 绕过 [`Frame::new`] 的校验以保持签名简单，因此只应在测试里用；
    /// `width`/`height` 为 0 时 [`PixelEvidence::from_captures`] 会判为不可比较，不会 panic。
    pub fn solid(width: u32, height: u32, pixel: [u8; 4]) -> Self {
        let n = (width as usize)
            .saturating_mul(height as usize)
            .saturating_mul(4);
        let mut rgba = Vec::with_capacity(n);
        for _ in 0..n / 4 {
            rgba.extend_from_slice(&pixel);
        }
        Frame {
            width,
            height,
            rgba,
        }
    }

    /// 帧内容指纹：SHA-256(宽 ‖ 高 ‖ 像素字节)，小写十六进制（64 字符）。
    ///
    /// 只输出哈希，**绝不**把屏幕字节写进审计（隐私 + 体积）。尺寸进哈希是为了让
    /// 「1920x1080 的空图」与「800x600 的空图」不可能撞哈希。
    pub fn hash(&self) -> String {
        let mut h = Sha256::new();
        h.update(self.width.to_le_bytes());
        h.update(self.height.to_le_bytes());
        h.update(&self.rgba);
        format!("{:x}", h.finalize())
    }

    /// 派生指纹摘要（回执/审计里实际落盘的东西）。
    pub fn digest(&self) -> FrameDigest {
        FrameDigest {
            hash: self.hash(),
            width: self.width,
            height: self.height,
            bytes: self.rgba.len(),
        }
    }
}

/// 一帧的落盘形态（哈希 + 几何，无像素）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameDigest {
    pub hash: String,
    pub width: u32,
    pub height: u32,
    pub bytes: usize,
}

// ────────────────────────────── 采集错误 ──────────────────────────────

/// 采不到帧的三种真实原因。**都必须落到回执里看得见**，不许变成 `null`。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CaptureError {
    /// 平台/后端根本不支持（含「未注册采集后端」这一默认状态）。
    Unsupported(String),
    /// 权限被拒（无桌面会话、屏幕录制权限未授予、安全桌面等）。
    PermissionDenied(String),
    /// 通道在、但这一次没采到（GDI 调用失败、超时、缓冲损坏）。
    Failed(String),
}

impl CaptureError {
    /// 稳定的机器可读码（消费方按它分支，不要按中文文案分支）。
    pub fn code(&self) -> &'static str {
        match self {
            CaptureError::Unsupported(_) => "platform_unsupported",
            CaptureError::PermissionDenied(_) => "permission_denied",
            CaptureError::Failed(_) => "capture_failed",
        }
    }

    pub fn reason(&self) -> &str {
        match self {
            CaptureError::Unsupported(s)
            | CaptureError::PermissionDenied(s)
            | CaptureError::Failed(s) => s,
        }
    }
}

impl std::fmt::Display for CaptureError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code(), self.reason())
    }
}

impl std::error::Error for CaptureError {}

// ────────────────────────────── 帧来源 ──────────────────────────────

/// 像素帧来源：真实后端 / 测试注入的闭包都实现它。
///
/// 契约：`capture` **不得 panic**；采不到就返回 [`CaptureError`]（三种失败各有其义）。
/// 每次调用都必须返回「当下这一帧」，因此调用方（驱动）会在动作前后各调一次。
pub trait FrameSource: Send + Sync {
    fn capture(&self) -> Result<Frame, CaptureError>;
}

/// 闭包型来源（单测与临时后端的最小适配）。
pub struct FnFrameSource<F: Fn() -> Result<Frame, CaptureError> + Send + Sync>(pub F);

impl<F: Fn() -> Result<Frame, CaptureError> + Send + Sync> FrameSource for FnFrameSource<F> {
    fn capture(&self) -> Result<Frame, CaptureError> {
        (self.0)()
    }
}

/// 把闭包装箱成 `Arc<dyn FrameSource>`（单测常用）。
pub fn source_from_fn<F>(f: F) -> Arc<dyn FrameSource>
where
    F: Fn() -> Result<Frame, CaptureError> + Send + Sync + 'static,
{
    Arc::new(FnFrameSource(f))
}

/// 默认来源：**什么都不采**，永远如实返回「没有后端」。
///
/// 存在它的唯一理由是诚实：在真实 GDI 后端接线之前，回执必须写
/// `capture_failed` + `platform_unsupported`，而不是 `null` 或「画面无变化」。
pub struct NoCaptureFrameSource;

impl FrameSource for NoCaptureFrameSource {
    fn capture(&self) -> Result<Frame, CaptureError> {
        Err(CaptureError::Unsupported(NO_BACKEND_REASON.to_string()))
    }
}

thread_local! {
    /// 线程局部的帧来源覆盖（单测必须走这条，避免并行用例互相踩）。
    static SOURCE_OVERRIDE: RefCell<Option<Arc<dyn FrameSource>>> = const { RefCell::new(None) };
}

static GLOBAL_SOURCE: OnceLock<Mutex<Option<Arc<dyn FrameSource>>>> = OnceLock::new();

fn global_slot() -> &'static Mutex<Option<Arc<dyn FrameSource>>> {
    GLOBAL_SOURCE.get_or_init(|| Mutex::new(None))
}

/// 覆盖当前线程的帧来源（`None` 恢复）。**只影响当前线程**，单测隔离用。
pub fn set_source_override(source: Option<Arc<dyn FrameSource>>) {
    SOURCE_OVERRIDE.with(|s| *s.borrow_mut() = source);
}

/// 注册进程级真实后端（生产接线；见模块头「生产接线」）。
pub fn set_global_source(source: Arc<dyn FrameSource>) {
    let mut guard = global_slot().lock().unwrap_or_else(|e| e.into_inner());
    *guard = Some(source);
}

/// 当前进程级后端（未注册则为 `None`）。
pub fn global_source() -> Option<Arc<dyn FrameSource>> {
    global_slot()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

/// 是否已经有人注册过真实后端（诊断 / 能力声明对账用）。
pub fn has_registered_backend() -> bool {
    global_source().is_some()
}

/// 解析当前生效的帧来源：线程局部覆盖 → 进程级后端 → [`NoCaptureFrameSource`]。
pub fn current_source() -> Arc<dyn FrameSource> {
    if let Some(s) = SOURCE_OVERRIDE.with(|s| s.borrow().clone()) {
        return s;
    }
    global_source().unwrap_or_else(|| Arc::new(NoCaptureFrameSource))
}

/// 采一帧（走 [`current_source`]；驱动侧一般用 `UiaDriver::capture_frame` 以便注入）。
pub fn capture_frame() -> Result<Frame, CaptureError> {
    current_source().capture()
}

// ────────────────────────────── 证据 ──────────────────────────────

/// 像素轨的六种结论，**互不冒充**（这是本模块存在的意义）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PixelStatus {
    /// 采到两帧且检出了越过阈值的像素区域。
    Changed,
    /// 采到两帧且**逐字节相同**（哈希一致）：真的没有像素变化。
    Unchanged,
    /// 采到两帧、哈希不同、但没有任何像素越过 `pixel_diff` 的阈值：亚阈值差异。
    BelowThreshold,
    /// 采到两帧但尺寸不一致（窗口/显示器变了）：无法逐像素比较。
    Incomparable,
    /// 至少一帧没采到（不支持 / 无权限 / 失败）。
    CaptureFailed,
    /// 本次动作**没有启动**像素轨（只读动作、COM 序列审计）。
    NotAttempted,
}

impl PixelStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            PixelStatus::Changed => "changed",
            PixelStatus::Unchanged => "unchanged",
            PixelStatus::BelowThreshold => "below_threshold",
            PixelStatus::Incomparable => "incomparable",
            PixelStatus::CaptureFailed => "capture_failed",
            PixelStatus::NotAttempted => "not_attempted",
        }
    }

    /// 「像素上确实看到了变化」——只有 `changed` 算。
    ///
    /// ⚠️ 本模块**不**用它去翻 `ActionReceipt.verified`：结构化轨才是 `verified` 的唯一事实源，
    /// 否则「无像素变化 ≠ 已验证」这条既有语义会被像素侧悄悄推翻。
    pub fn pixels_verified(&self) -> bool {
        matches!(self, PixelStatus::Changed)
    }
}

/// 证据槽位（`before_snapshot` / `after_snapshot` 分别取哪一帧）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameSlot {
    Before,
    After,
}

/// 一次动作的像素证据（进审计 + 进 `ActionReceipt.pixel_evidence`）。
#[derive(Debug, Clone, PartialEq)]
pub struct PixelEvidence {
    pub status: PixelStatus,
    /// 本次是否真的尝试过采集（`false` = `not_attempted`，与「试了但失败」区分开）。
    pub attempted: bool,
    pub before: Option<FrameDigest>,
    pub after: Option<FrameDigest>,
    /// 来自 [`pixel_diff`] 的变化区域（仅 `changed` 时非空）。
    pub regions: Vec<DiffRegion>,
    /// 机器可读失败码（成功路径为 `None`）。
    pub code: Option<&'static str>,
    /// 人类可读失败/补充原因。
    pub reason: Option<String>,
}

impl PixelEvidence {
    /// 没有像素轨（只读动作 / 非 observe→act→verify 的审计）。
    pub fn not_attempted() -> Self {
        PixelEvidence {
            status: PixelStatus::NotAttempted,
            attempted: false,
            before: None,
            after: None,
            regions: Vec::new(),
            code: Some("not_attempted"),
            reason: Some("本次动作未启动像素轨（只读动作或不属于 observe→act→verify 范围）".into()),
        }
    }

    /// 显式失败（调用方已有真实原因时用这个，别拿 `unchanged` 顶包）。
    pub fn capture_failed(code: &'static str, reason: impl Into<String>) -> Self {
        PixelEvidence {
            status: PixelStatus::CaptureFailed,
            attempted: true,
            before: None,
            after: None,
            regions: Vec::new(),
            code: Some(code),
            reason: Some(reason.into()),
        }
    }

    /// 由「动作前一帧 / 动作后一帧」的两个结果合成证据。
    ///
    /// 这是唯一会把 [`pixel_diff`] 真正算出来的入口。失败路径保留**已采到的那一帧**的哈希，
    /// 这样「前帧采到、后帧炸了」与「两帧都炸」在回执里也是两个可区分的事实。
    pub fn from_captures(
        before: Result<Frame, CaptureError>,
        after: Result<Frame, CaptureError>,
    ) -> Self {
        let (fb, eb) = match before {
            Ok(f) => (Some(f), None),
            Err(e) => (None, Some(e)),
        };
        let (fa, ea) = match after {
            Ok(f) => (Some(f), None),
            Err(e) => (None, Some(e)),
        };

        if let (Some(b), Some(a)) = (&fb, &fa) {
            let (db, da) = (b.digest(), a.digest());
            // 尺寸变了：pixel_diff 会静默返回空，绝不能读成「无变化」。
            if b.width != a.width || b.height != a.height {
                return PixelEvidence {
                    status: PixelStatus::Incomparable,
                    attempted: true,
                    before: Some(db),
                    after: Some(da),
                    regions: Vec::new(),
                    code: Some("frame_geometry_changed"),
                    reason: Some(format!(
                        "动作前后帧尺寸不一致（{}x{} → {}x{}），无法逐像素比较",
                        b.width, b.height, a.width, a.height
                    )),
                };
            }
            // 夹具绕过 [`Frame::new`] 校验（`Frame::solid`）时才可能走到这里：
            // 缓冲与声明不符 / 零面积 → 是「采得不明」，绝不能读成「无变化」。
            let expect = (b.width as usize)
                .saturating_mul(b.height as usize)
                .saturating_mul(4);
            if b.width == 0 || b.height == 0 || b.rgba.len() != expect || a.rgba.len() != expect {
                return PixelEvidence {
                    status: PixelStatus::CaptureFailed,
                    attempted: true,
                    before: Some(db),
                    after: Some(da),
                    regions: Vec::new(),
                    code: Some("capture_failed"),
                    reason: Some(format!(
                        "帧几何与缓冲不符（声明 {}x{} 应为 {expect} 字节，实得前 {} / 后 {} 字节），像素比较结果不可信",
                        b.width, b.height, b.rgba.len(), a.rgba.len()
                    )),
                };
            }
            let regions = pixel_diff(&b.rgba, &a.rgba, b.width, b.height);
            let status = if !regions.is_empty() {
                PixelStatus::Changed
            } else if db.hash == da.hash {
                PixelStatus::Unchanged
            } else {
                PixelStatus::BelowThreshold
            };
            let reason = match status {
                PixelStatus::Changed => None,
                PixelStatus::Unchanged => Some("动作前后两帧逐字节相同：像素上没有可指认的变化".into()),
                PixelStatus::BelowThreshold => Some(
                    "两帧哈希不同但没有任何像素越过 pixel_diff 阈值（四通道差之和 ≤ 30）：亚像素差异，不算已验证"
                        .into(),
                ),
                _ => None,
            };
            return PixelEvidence {
                status,
                attempted: true,
                before: Some(db),
                after: Some(da),
                regions,
                code: None,
                reason,
            };
        }

        // 至少一帧采不到：合并两侧原因，code 以「前一帧」为准（前一帧失败就没得比）。
        let mut code = "capture_failed";
        let mut parts: Vec<String> = Vec::new();
        if let Some(e) = &eb {
            code = e.code();
            parts.push(format!("动作前帧: {e}"));
        }
        if let Some(e) = &ea {
            if eb.is_none() {
                code = e.code();
            }
            parts.push(format!("动作后帧: {e}"));
        }
        let mut before = fb.as_ref().map(Frame::digest);
        let mut after = fa.as_ref().map(Frame::digest);
        // 缓冲不合法的帧（`Frame::solid(0, ..)` 之类的夹具）也归到失败，不给假哈希。
        if before.as_ref().map(|d| d.bytes).unwrap_or(0) == 0 {
            before = None;
        }
        if after.as_ref().map(|d| d.bytes).unwrap_or(0) == 0 {
            after = None;
        }
        PixelEvidence {
            status: PixelStatus::CaptureFailed,
            attempted: true,
            before,
            after,
            regions: Vec::new(),
            code: Some(code),
            reason: Some(if parts.is_empty() {
                "未采到像素帧".to_string()
            } else {
                parts.join("；")
            }),
        }
    }

    /// 变化区域里的最大占比（无区域为 0.0）。
    pub fn max_changed_ratio(&self) -> f64 {
        self.regions
            .iter()
            .map(|r| r.changed_ratio)
            .fold(0.0f64, f64::max)
    }

    /// 两帧是否不同（任一侧缺失则 `false`，并由 `status` 说明为什么）。
    pub fn frames_differ(&self) -> bool {
        match (&self.before, &self.after) {
            (Some(b), Some(a)) => b.hash != a.hash,
            _ => false,
        }
    }

    pub fn regions_json(&self) -> Vec<Value> {
        self.regions
            .iter()
            .map(|r| {
                json!({
                    // 归一化包围盒 [x_min, y_min, x_max, y_max]，坐标域 [0,1]×[0,1]。
                    "bbox": [r.bbox[0], r.bbox[1], r.bbox[2], r.bbox[3]],
                    "changed_ratio": r.changed_ratio,
                })
            })
            .collect()
    }

    /// 整份证据（新键 `pixel_evidence`；旧消费方看不到它也不受影响）。
    pub fn to_json(&self) -> Value {
        json!({
            "status": self.status.as_str(),
            "attempted": self.attempted,
            "pixels_verified": self.status.pixels_verified(),
            "frames_differ": self.frames_differ(),
            "before": self.before.as_ref().map(digest_json),
            "after": self.after.as_ref().map(digest_json),
            "regions": self.regions_json(),
            "max_changed_ratio": self.max_changed_ratio(),
            "code": self.code,
            "reason": self.reason,
        })
    }

    /// 某一槽位的「屏幕快照」载荷，填审计的 `before_snapshot` / `after_snapshot`。
    ///
    /// **永不为 `null`**：要么是可指认的帧（哈希 + 几何），要么是带 `code`/`reason` 的失败标记。
    pub fn frame_json(&self, slot: FrameSlot) -> Value {
        let digest = match slot {
            FrameSlot::Before => self.before.as_ref(),
            FrameSlot::After => self.after.as_ref(),
        };
        match digest {
            Some(d) => {
                let mut v = digest_json(d);
                v["captured"] = json!(true);
                v["kind"] = json!("pixel_frame");
                v["slot"] = json!(slot.as_str());
                v
            }
            None => json!({
                "captured": false,
                "kind": "pixel_frame",
                "slot": slot.as_str(),
                // 历史语义：这两键曾是屏幕快照文件路径。当前刻意不落盘，写 null 并说明。
                "path": Value::Null,
                "retention": "no_frame_retained",
                "code": self.code.unwrap_or(match self.status {
                    PixelStatus::NotAttempted => "not_attempted",
                    _ => "capture_failed",
                }),
                "reason": self
                    .reason
                    .clone()
                    .unwrap_or_else(|| "未采到像素帧（原因未提供）".to_string()),
            }),
        }
    }
}

impl FrameSlot {
    pub fn as_str(&self) -> &'static str {
        match self {
            FrameSlot::Before => "before",
            FrameSlot::After => "after",
        }
    }
}

fn digest_json(d: &FrameDigest) -> Value {
    json!({
        "frame_hash": d.hash,
        "width": d.width,
        "height": d.height,
        "bytes": d.bytes,
        // 刻意不落盘原始屏幕字节（隐私/体积）；保留键名以兼容「按 path 读」的旧心智。
        "path": Value::Null,
        "retention": "hash_only",
    })
}

/// 便捷包装：**同一来源连采两帧**并合成证据。
///
/// 用途是「两帧之间没有动作」的场景（单测、探针、基线自检）。真实写动作请用分段形式
/// （动作前 `source.capture()` → 执行 → 动作后 `source.capture()` →
/// [`PixelEvidence::from_captures`]），见 `uia_driver::observed_action`。
/// 这里不做任何 sleep/settle：需要等界面稳定的后端应在自己的 `capture` 里处理，
/// 否则单测会被隐式延时拖住。
pub fn evidence_from_source(source: &Arc<dyn FrameSource>) -> PixelEvidence {
    let before = source.capture();
    let after = source.capture();
    PixelEvidence::from_captures(before, after)
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: u32 = 8;
    const H: u32 = 8;

    /// 把某个像素改到「必然越过阈值」的程度（全通道翻转）。
    fn bumped(w: u32, h: u32, x: usize, y: usize) -> Frame {
        let mut f = Frame::solid(w, h, [10, 20, 30, 255]);
        let idx = (y * w as usize + x) * 4;
        f.rgba[idx..idx + 4].copy_from_slice(&[220, 220, 220, 255]);
        f
    }

    fn ok(f: Frame) -> Result<Frame, CaptureError> {
        Ok(f)
    }

    #[test]
    fn frame_new_validates_buffer_length_and_dims() {
        assert!(Frame::new(2, 2, vec![0u8; 16]).is_ok());
        let err = Frame::new(2, 2, vec![0u8; 15]).expect_err("长度不符必须拒绝");
        assert_eq!(err.code(), "capture_failed");
        let zero = Frame::new(0, 4, Vec::new()).expect_err("零尺寸必须拒绝");
        assert!(zero.reason().contains("零面积"));
        let huge = Frame::new(20000, 1, vec![0u8; 20000 * 4]).expect_err("超单边上限必须拒绝");
        assert_eq!(huge.code(), "capture_failed");
    }

    #[test]
    fn frame_hash_is_deterministic_and_content_sensitive() {
        let a = Frame::solid(W, H, [1, 2, 3, 255]);
        let b = Frame::solid(W, H, [1, 2, 3, 255]);
        let c = Frame::solid(W, H, [9, 2, 3, 255]);
        assert_eq!(a.hash(), b.hash(), "同内容必须同哈希");
        assert_ne!(a.hash(), c.hash(), "差一个通道就必须换哈希");
        assert_eq!(a.hash().len(), 64, "SHA-256 十六进制应 64 字符");
        assert!(a.hash().chars().all(|ch| ch.is_ascii_hexdigit()));
    }

    /// 尺寸也要进哈希：同样的字节、不同的声明形状，不许撞哈希（否则「显示器换了」会被读成没变）。
    #[test]
    fn frame_hash_binds_the_geometry() {
        let mut reshaped = Frame::solid(4, 4, [0, 0, 0, 255]);
        reshaped.width = 8;
        reshaped.height = 2;
        let same_bytes = Frame::solid(4, 4, [0, 0, 0, 255]);
        assert_eq!(
            same_bytes.rgba.len(),
            reshaped.rgba.len(),
            "夹具前提：字节数相同"
        );
        assert_ne!(same_bytes.hash(), reshaped.hash());
    }

    #[test]
    fn two_different_frames_yield_region_and_non_empty_hashes() {
        let ev = PixelEvidence::from_captures(
            ok(Frame::solid(W, H, [10, 20, 30, 255])),
            ok(bumped(W, H, 3, 0)),
        );
        assert_eq!(ev.status, PixelStatus::Changed);
        assert!(ev.status.pixels_verified());
        assert!(ev.attempted);
        assert_eq!(ev.regions.len(), 1, "单像素变化应聚合出一个区域");
        let r = &ev.regions[0];
        assert!((r.bbox[0] - 3.0 / 8.0).abs() < 1e-9, "bbox 应定位到变化列");
        assert!(r.changed_ratio > 0.0 && r.changed_ratio < 0.1);
        assert!(ev.max_changed_ratio() > 0.0);
        assert!(ev.frames_differ());
        let before_hash = ev.before.as_ref().expect("前帧哈希必须在").hash.clone();
        let after_hash = ev.after.as_ref().expect("后帧哈希必须在").hash.clone();
        assert!(!before_hash.is_empty() && !after_hash.is_empty());
        assert_ne!(before_hash, after_hash);
        assert!(ev.code.is_none(), "成功路径不该带失败码");

        let j = ev.to_json();
        assert_eq!(j["status"], "changed");
        assert_eq!(j["pixels_verified"], true);
        assert_eq!(j["regions"].as_array().unwrap().len(), 1);
        assert!(j["regions"][0]["bbox"].is_array());
        // 两个恒 Null 的键现在都是真对象。
        let snap = ev.frame_json(FrameSlot::Before);
        assert_eq!(snap["captured"], true);
        assert_eq!(snap["frame_hash"], before_hash);
        assert_eq!(snap["kind"], "pixel_frame");
        assert_eq!(snap["slot"], "before");
        assert_eq!(snap["width"], W);
        assert_eq!(ev.frame_json(FrameSlot::After)["frame_hash"], after_hash);
    }

    #[test]
    fn identical_frames_are_explicitly_unchanged_and_never_verified() {
        let f = Frame::solid(W, H, [7, 7, 7, 255]);
        let ev = PixelEvidence::from_captures(ok(f.clone()), ok(f));
        assert_eq!(ev.status, PixelStatus::Unchanged);
        assert!(!ev.status.pixels_verified(), "无像素变化 ≠ 已验证");
        assert!(!ev.frames_differ());
        assert!(ev.regions.is_empty());
        assert!(ev.attempted, "采到了两帧，只是没变");
        assert!(ev.code.is_none(), "无变化不是失败，不该有失败码");

        let j = ev.to_json();
        assert_eq!(j["status"], "unchanged");
        assert_eq!(j["pixels_verified"], false);
        // 「采到但没变」与「采不到」必须是两个不同形状 —— 这是本任务要修的病。
        assert_eq!(ev.frame_json(FrameSlot::Before)["captured"], true);
        assert!(ev.frame_json(FrameSlot::Before)["frame_hash"].is_string());
    }

    #[test]
    fn sub_threshold_difference_is_its_own_status_not_unchanged() {
        let a = Frame::solid(W, H, [10, 10, 10, 255]);
        let mut b = a.clone();
        // 单通道 ±1：哈希变了，但 pixel_diff 阈值（30）不会命中。
        b.rgba[0] = 11;
        let ev = PixelEvidence::from_captures(ok(a), ok(b));
        assert_eq!(ev.status, PixelStatus::BelowThreshold);
        assert!(!ev.status.pixels_verified());
        assert!(ev.frames_differ(), "哈希确实不同");
        assert!(ev.regions.is_empty());
        assert!(ev.to_json()["reason"]
            .as_str()
            .unwrap()
            .contains("亚像素差异"));
    }

    #[test]
    fn geometry_change_is_incomparable_not_unchanged() {
        let ev = PixelEvidence::from_captures(
            ok(Frame::solid(W, H, [1, 1, 1, 255])),
            ok(Frame::solid(4, 4, [1, 1, 1, 255])),
        );
        assert_eq!(ev.status, PixelStatus::Incomparable);
        assert_eq!(ev.code, Some("frame_geometry_changed"));
        assert!(!ev.status.pixels_verified());
        assert!(ev.regions.is_empty(), "不可比较时不得凭空造区域");
        assert!(
            ev.before.is_some() && ev.after.is_some(),
            "两帧哈希都要留着"
        );
        assert_eq!(ev.to_json()["status"], "incomparable");
        // 与「采到了但没变」严格区分：状态、码、reason 三处都不同。
        let unchanged = PixelEvidence::from_captures(
            ok(Frame::solid(W, H, [1, 1, 1, 255])),
            ok(Frame::solid(W, H, [1, 1, 1, 255])),
        );
        assert_eq!(unchanged.status, PixelStatus::Unchanged);
        assert_ne!(ev.to_json()["status"], unchanged.to_json()["status"]);
    }

    #[test]
    fn capture_failure_carries_code_and_reason_and_is_never_null() {
        let ev = PixelEvidence::from_captures(
            Err(CaptureError::PermissionDenied("屏幕录制权限未授予".into())),
            Ok(Frame::solid(W, H, [1, 1, 1, 255])),
        );
        assert_eq!(ev.status, PixelStatus::CaptureFailed);
        assert_eq!(ev.code, Some("permission_denied"));
        assert!(ev.attempted, "试过了才算失败，与 not_attempted 区分");
        let reason = ev.reason.clone().expect("必须有原因");
        assert!(reason.contains("动作前帧"), "实际: {reason}");
        assert!(reason.contains("屏幕录制权限未授予"));
        // 失败侧无帧、成功侧留哈希：两条路径可区分。
        assert!(ev.before.is_none());
        assert!(ev.after.is_some());

        let before_snap = ev.frame_json(FrameSlot::Before);
        assert_eq!(before_snap["captured"], false);
        assert_eq!(before_snap["code"], "permission_denied");
        assert!(before_snap["reason"]
            .as_str()
            .unwrap()
            .contains("屏幕录制权限未授予"));
        assert!(!before_snap.is_null(), "失败绝不能写成 null");
        // 成功的那一帧仍带哈希。
        assert_eq!(ev.frame_json(FrameSlot::After)["captured"], true);

        let j = ev.to_json();
        assert_eq!(j["status"], "capture_failed");
        assert_eq!(j["pixels_verified"], false);
        assert_eq!(j["code"], "permission_denied");
        assert!(j["regions"].as_array().unwrap().is_empty());
    }

    #[test]
    fn both_frames_failing_keeps_the_before_code_and_lists_both_stages() {
        let ev = PixelEvidence::from_captures(
            Err(CaptureError::Unsupported("非 Windows 无 GDI".into())),
            Err(CaptureError::Failed("BitBlt 返回 0".into())),
        );
        assert_eq!(ev.code, Some("platform_unsupported"), "以前一帧为准");
        let reason = ev.reason.unwrap();
        assert!(
            reason.contains("动作前帧") && reason.contains("动作后帧"),
            "实际: {reason}"
        );
        assert!(ev.before.is_none() && ev.after.is_none());
    }

    #[test]
    fn not_attempted_is_distinguishable_from_capture_failed() {
        let ev = PixelEvidence::not_attempted();
        assert_eq!(ev.status, PixelStatus::NotAttempted);
        assert!(!ev.attempted, "没试过");
        assert_eq!(ev.code, Some("not_attempted"));
        assert_eq!(ev.to_json()["status"], "not_attempted");
        let snap = ev.frame_json(FrameSlot::Before);
        assert_eq!(snap["captured"], false);
        assert_eq!(snap["code"], "not_attempted");
        // 与「试了但失败」不同码 —— 两者都不得渲染成 null。
        let failed = PixelEvidence::capture_failed("capture_failed", "通道炸了");
        assert_ne!(
            ev.frame_json(FrameSlot::Before)["code"],
            failed.frame_json(FrameSlot::Before)["code"]
        );
    }

    /// 默认来源（未接线时）必须**明说**「没有采集后端」，而不是给个 `null` 或「无变化」。
    #[test]
    fn default_source_honestly_reports_no_backend() {
        let err = NoCaptureFrameSource
            .capture()
            .expect_err("默认来源必须失败");
        assert_eq!(err.code(), "platform_unsupported");
        assert!(err.reason().contains("set_global_source"));
        let ev = PixelEvidence::from_captures(Err(err), NoCaptureFrameSource.capture());
        assert_eq!(ev.status, PixelStatus::CaptureFailed);
        assert_eq!(ev.code, Some("platform_unsupported"));
        assert!(ev.attempted, "试过了才算失败");
        assert_eq!(ev.to_json()["pixels_verified"], false);
        assert_eq!(ev.frame_json(FrameSlot::Before)["captured"], false);
    }

    /// 非法帧（零面积 / 缓冲与声明不符）判为失败，**不许**被读成「两帧相同」。
    #[test]
    fn invalid_frame_is_failure_not_unchanged() {
        let ev = PixelEvidence::from_captures(
            Ok(Frame::solid(0, 0, [0, 0, 0, 255])),
            Ok(Frame::solid(0, 0, [0, 0, 0, 255])),
        );
        assert_eq!(ev.status, PixelStatus::CaptureFailed);
        assert_eq!(ev.code, Some("capture_failed"));
        assert_ne!(
            ev.status,
            PixelStatus::Unchanged,
            "零面积帧不得冒充「画面无变化」"
        );
    }

    #[test]
    fn thread_local_override_wins_and_can_be_cleared() {
        let injected = source_from_fn(|| Ok(Frame::solid(2, 2, [1, 2, 3, 255])));
        set_source_override(Some(injected));
        let f = capture_frame().expect("线程局部覆盖必须生效");
        assert_eq!((f.width, f.height), (2, 2));
        set_source_override(None);
        // 清空覆盖后回落到「进程级后端（若已注册）或默认无后端」；两条路都不许 panic。
        let back = capture_frame();
        if !has_registered_backend() {
            assert!(
                matches!(back, Err(CaptureError::Unsupported(_))),
                "未注册后端时必须显式 Unsupported，实际: {back:?}"
            );
        }
    }

    /// 覆盖是**线程局部**的：另一条线程不应看到本用例注入的帧源。
    #[test]
    fn source_override_is_thread_local() {
        set_source_override(Some(source_from_fn(|| {
            Ok(Frame::solid(3, 3, [1, 1, 1, 255]))
        })));
        let other = std::thread::spawn(|| capture_frame().map(|f| (f.width, f.height)));
        let seen = other.join().expect("子线程不应 panic");
        set_source_override(None);
        assert!(
            !matches!(seen, Ok((3, 3))),
            "子线程绝不该看到父线程注入的帧源，实际: {seen:?}"
        );
    }

    #[test]
    fn closure_source_can_inject_a_changing_pair_without_any_desktop() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static TICK: AtomicUsize = AtomicUsize::new(0);
        TICK.store(0, Ordering::SeqCst);
        let src = source_from_fn(|| {
            let n = TICK.fetch_add(1, Ordering::SeqCst);
            if n == 0 {
                Ok(Frame::solid(W, H, [0, 0, 0, 255]))
            } else {
                Ok(Frame::solid(W, H, [255, 255, 255, 255]))
            }
        });
        let ev = evidence_from_source(&src);
        assert_eq!(ev.status, PixelStatus::Changed);
        assert_eq!(ev.regions.len(), 1);
        assert!(
            (ev.max_changed_ratio() - 1.0).abs() < 1e-9,
            "全图翻转应占比 1.0"
        );
    }

    /// 向后兼容：`pixel_evidence` 是**新增键**，旧读端按「未知键忽略」处理即可；
    /// 帧槽位载荷从 `null` 变成对象是唯一的行为变化，而旧代码里没有任何消费方读它。
    #[test]
    fn evidence_json_shape_is_stable_and_self_describing() {
        let ev = PixelEvidence::from_captures(
            Ok(Frame::solid(W, H, [0, 0, 0, 255])),
            Ok(Frame::solid(W, H, [255, 0, 0, 255])),
        );
        let j = ev.to_json();
        for key in [
            "status",
            "attempted",
            "pixels_verified",
            "frames_differ",
            "before",
            "after",
            "regions",
            "max_changed_ratio",
            "code",
            "reason",
        ] {
            assert!(j.get(key).is_some(), "缺键 {key}: {j}");
        }
        let snap = ev.frame_json(FrameSlot::After);
        for key in [
            "captured",
            "kind",
            "slot",
            "frame_hash",
            "width",
            "height",
            "bytes",
        ] {
            assert!(snap.get(key).is_some(), "快照载荷缺键 {key}: {snap}");
        }
        assert_eq!(snap["path"], Value::Null, "刻意不落盘，但键必须在");
        assert_eq!(snap["retention"], "hash_only");
        // 原始屏幕字节绝不进回执：只许有哈希与区域，因此序列化结果必须远小于帧本身。
        assert!(j.get("pixels").is_none() && j.get("rgba").is_none());
        let serialized = j.to_string();
        assert!(
            serialized.len() < 4096,
            "回执必须只带哈希/区域，疑似内嵌了屏幕字节（{} 字节）",
            serialized.len()
        );
    }
}
