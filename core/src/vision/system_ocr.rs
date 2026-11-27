//! 内置图片 OCR：Windows 系统自带 `Windows.Media.Ocr`（WinRT）。
//!
//! # 为什么走系统 API，而不是外挂 tesseract / 云 OCR
//!
//! 盘点「依赖本机已装」的能力时，图片文字识别是唯一**能内置却零实现**的缺口：
//! 附件里拖进一张截图，模型此前只拿到路径和一句「该类型未提供内容抽取」，
//! 于是要么不读、要么凭文件名编内容。而 Windows 10/11 自带 OCR 引擎：
//!
//! - **零安装**：`Windows.Media.Ocr` 是系统组件，不需要用户再装 tesseract；
//! - **离线**：不联网、不进云端，图片不出本机；
//! - **零新增下载**：所需命名空间都在已在 lockfile 内的 `windows` crate 里。
//!
//! 识别质量取决于系统已装的语言包与图片清晰度。引擎不可用时本模块**如实报错**
//! （[`OcrError::NoLanguagePack`] 附带安装指引），绝不返回空字符串冒充成功。
//!
//! # 调用姿势
//!
//! - [`recognize_file`]：同步调用，内部初始化 COM 公寓（MTA），适合测试与非异步上下文；
//! - [`recognize_file_with_timeout`]：起独立线程并限时等待，供附件渲染这类**不能卡住网关**
//!   的路径使用；超时返回 [`OcrError::Timeout`]，调用方必须把原因写进模型输入。
//!
//! 关闭开关：环境变量 `MARGUERITE_OCR=0|off|false|no`（默认开启）。

use std::path::Path;
use std::time::Duration;

/// 一行识别结果。
#[derive(Debug, Clone, PartialEq)]
pub struct OcrLine {
    pub text: String,
    /// 外接矩形（图片像素坐标）。`None` = 系统未给出几何，调用方**不得猜坐标**。
    pub bbox: Option<BBox>,
}

/// 识别框：左上角 + 宽高（图片像素）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BBox {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// 一次识别的完整结果。
#[derive(Debug, Clone, PartialEq)]
pub struct OcrOutput {
    /// 整段文本（系统按行拼接，行间以 `\n` 分隔）。
    pub text: String,
    /// 逐行结果，含几何（可交给键鼠工具点击屏幕上的字）。
    pub lines: Vec<OcrLine>,
    /// 实际使用的识别语言标签（如 `zh-Hans-CN`）；取不到时为空串。
    pub language: String,
    /// 解码后的图片宽度（像素）。
    pub image_width: u32,
    /// 解码后的图片高度（像素）。
    pub image_height: u32,
}

/// OCR 失败原因。每个分支都对应一个稳定的错误码，便于工具层与前端直接判读。
#[derive(Debug, Clone, PartialEq)]
pub enum OcrError {
    /// 用户通过 `MARGUERITE_OCR=0` 关闭了 OCR。
    Disabled,
    /// 非 Windows 平台：系统 OCR 不存在，需要视觉模型兜底。
    UnsupportedPlatform,
    /// 系统没有任何 OCR 语言包（`available` = 可用语言数量，恒为 0）。
    NoLanguagePack { available: usize },
    /// 图片超过引擎允许的最大边长（引擎上限见 [`max_image_dimension`]）。
    ImageTooLarge { width: u32, height: u32, max: u32 },
    /// 文件读不出来（不存在 / 无权限 / 空文件）。
    ReadFailed(String),
    /// 图片字节解码失败（不是图片，或格式不被系统解码器支持）。
    DecodeFailed(String),
    /// 引擎创建或识别过程失败（系统组件异常）。
    RecognizeFailed(String),
    /// 超过调用方给定的时限（秒）。
    Timeout(u64),
}

impl OcrError {
    /// 稳定错误码（工具层原样透出，前端可据此给修复入口）。
    pub fn code(&self) -> &'static str {
        match self {
            Self::Disabled => "OCR_DISABLED",
            Self::UnsupportedPlatform => "OCR_UNSUPPORTED_PLATFORM",
            Self::NoLanguagePack { .. } => "OCR_NO_LANGUAGE_PACK",
            Self::ImageTooLarge { .. } => "OCR_IMAGE_TOO_LARGE",
            Self::ReadFailed(_) => "OCR_READ_FAILED",
            Self::DecodeFailed(_) => "OCR_DECODE_FAILED",
            Self::RecognizeFailed(_) => "OCR_RECOGNIZE_FAILED",
            Self::Timeout(_) => "OCR_TIMEOUT",
        }
    }

    /// 用户可读说明：必须带上「为什么」与「怎么修」，不得只说一句失败。
    pub fn message(&self) -> String {
        match self {
            Self::Disabled => {
                "OCR 已被环境变量 MARGUERITE_OCR 关闭。需要图片文字识别时，删除该变量或设为 1 后重试。"
                    .to_string()
            }
            Self::UnsupportedPlatform => {
                "当前平台没有内置 OCR（Windows 10/11 自带 Windows.Media.Ocr）。\
                 其他平台请配置具备视觉能力的模型，或安装本地 OCR 后按图片路径读取。"
                    .to_string()
            }
            Self::NoLanguagePack { available } => format!(
                "系统没有可用的 OCR 语言包（可用语言 {available} 个）。\
                 修复：设置 → 时间和语言 → 语言和区域 → 对应语言 → 语言选项 → \
                 可选功能里安装「光学字符识别」；安装后无需重启本应用。"
            ),
            Self::ImageTooLarge {
                width,
                height,
                max,
            } => format!(
                "图片 {width}×{height} 超过 OCR 引擎上限 {max}×{max}，未做静默降采样。\
                 请先缩小图片（例如 ffmpeg 缩放）后重试。"
            ),
            Self::ReadFailed(reason) => format!("读取图片失败：{reason}"),
            Self::DecodeFailed(reason) => {
                format!("图片解码失败（可能不是图片，或系统解码器不支持该格式）：{reason}")
            }
            Self::RecognizeFailed(reason) => format!("系统 OCR 识别失败：{reason}"),
            Self::Timeout(secs) => format!(
                "OCR 超过 {secs}s 未返回，已放弃本次识别（图片过大或系统组件繁忙）。\
                 可先缩小图片，或调大调用方超时后重试。"
            ),
        }
    }
}

/// OCR 是否启用（默认启用；`MARGUERITE_OCR=0/off/false/no` 关闭）。
pub fn enabled() -> bool {
    enabled_from(std::env::var("MARGUERITE_OCR").ok().as_deref())
}

/// 纯函数版开关解析（便于单测，不触碰进程环境）。
pub fn enabled_from(raw: Option<&str>) -> bool {
    match raw.map(str::trim) {
        None => true,
        Some("") => true,
        Some(v) => !matches!(
            v.to_ascii_lowercase().as_str(),
            "0" | "off" | "false" | "no" | "disable" | "disabled"
        ),
    }
}

/// 诊断用：说明当前机器 OCR 是否可用、可用语言有哪些。
///
/// 工具层失败时把这句话附在错误里，用户不必猜「为什么不能 OCR」。
pub fn availability() -> String {
    if !enabled() {
        return OcrError::Disabled.message();
    }
    run_on_worker(platform::describe, DIAGNOSTIC_TIMEOUT)
        .unwrap_or_else(|e| format!("OCR 诊断失败（{}）：{}", e.code(), e.message()))
}

/// 引擎允许的最大图片边长（像素）。非 Windows 返回 0。
pub fn max_image_dimension() -> u32 {
    run_on_worker(platform::max_image_dimension, DIAGNOSTIC_TIMEOUT).unwrap_or(NO_DIAGNOSTIC)
}

/// 不带超时的同步识别：内部仍走同一个工作线程，只用一个很宽的上限兜底，
/// 保证进程不会因为系统组件卡死而永久挂住。
pub fn recognize_file(path: &Path) -> Result<OcrOutput, OcrError> {
    recognize_file_with_timeout(path, SYNC_TIMEOUT)
}

/// 限时识别：把任务交给**常驻 OCR 工作线程**，超过 `timeout` 返回 [`OcrError::Timeout`]。
///
/// 为什么必须是常驻线程而不是每次 spawn：WinRT 的激活工厂按公寓缓存，
/// 若每个临时线程各自 `RoInitialize` 后在退出时把公寓拆掉，后续线程复用到的
/// 缓存指针会悬空 —— 实测表现为 `STATUS_ACCESS_VIOLATION`（0xc0000005）。
/// 常驻线程只初始化一次 MTA，所有识别对象都在同一公寓里创建与释放。
///
/// 诚实边界：超时后任务仍会在工作线程上跑完（WinRT 异步操作没有取消入口），
/// 调用方拿到的是明确的 `OCR_TIMEOUT`，不会被伪装成成功。
pub fn recognize_file_with_timeout(
    path: &Path,
    timeout: Duration,
) -> Result<OcrOutput, OcrError> {
    if !enabled() {
        return Err(OcrError::Disabled);
    }
    let owned = path.to_path_buf();
    run_on_worker(move || platform::recognize_file(&owned), timeout).and_then(|inner| inner)
}

/// 诊断类调用的上限：只是读语言列表，不该等太久。
const DIAGNOSTIC_TIMEOUT: Duration = Duration::from_secs(10);
/// 同步 API 的兜底上限：正常识别远小于此值，仅用于防止系统组件永久卡死。
const SYNC_TIMEOUT: Duration = Duration::from_secs(120);

type Job = Box<dyn FnOnce() + Send + 'static>;

/// 常驻工作线程的句柄；`None` 表示线程没起来（此时退化为调用线程直接执行）。
static WORKER: std::sync::OnceLock<Option<std::sync::mpsc::Sender<Job>>> = std::sync::OnceLock::new();

fn worker_sender() -> Option<&'static std::sync::mpsc::Sender<Job>> {
    WORKER
        .get_or_init(|| {
            let (tx, rx) = std::sync::mpsc::channel::<Job>();
            let spawned = std::thread::Builder::new()
                .name("marguerite-ocr".to_string())
                .spawn(move || {
                    // 公寓只在这里初始化一次；线程存活到进程结束。
                    platform::prepare_thread();
                    while let Ok(job) = rx.recv() {
                        job();
                    }
                });
            match spawned {
                Ok(_) => Some(tx),
                Err(e) => {
                    tracing::warn!(err = %e, "OCR 工作线程启动失败，退化为调用线程直接识别");
                    None
                }
            }
        })
        .as_ref()
}

/// 在 OCR 工作线程上执行 `f` 并限时等待结果。
fn run_on_worker<T, F>(f: F, timeout: Duration) -> Result<T, OcrError>
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
{
    let Some(sender) = worker_sender() else {
        // 线程起不来时仍要给结果：直接在当前线程执行（每次会重建公寓，仅此降级路径）。
        return Ok(f());
    };
    let (tx, rx) = std::sync::mpsc::channel();
    sender
        .send(Box::new(move || {
            let _ = tx.send(f());
        }))
        .map_err(|e| OcrError::RecognizeFailed(format!("OCR 工作线程已退出：{e}")))?;
    match rx.recv_timeout(timeout) {
        Ok(value) => Ok(value),
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
            Err(OcrError::Timeout(timeout.as_secs().max(1)))
        }
        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => Err(OcrError::RecognizeFailed(
            "OCR 工作线程异常退出，未返回任何结果".to_string(),
        )),
    }
}

// ---------------------------------------------------------------------------
// Windows 实现：Windows.Media.Ocr（WinRT）
// ---------------------------------------------------------------------------

#[cfg(windows)]
mod platform {
    use super::{BBox, OcrError, OcrLine, OcrOutput};
    use std::path::Path;

    use windows::core::HSTRING;
    use windows::Globalization::Language;
    use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapDecoder, BitmapPixelFormat};
    use windows::Media::Ocr::OcrEngine;
    use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream};
    use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};

    // 说明：`IAsyncOperation::join()` 是 windows-future 的固有方法（阻塞等待完成），
    // 不需要导入 trait —— 其 `Async` trait 在该 crate 里是私有模块，无法 `use`。

    /// 依次尝试的识别语言：用户配置优先，其次常见中文/日文/英文语言包。
    const LANGUAGE_FALLBACKS: [&str; 4] = ["zh-Hans-CN", "zh-Hant-TW", "ja-JP", "en-US"];

    /// 由常驻工作线程调用一次：建立 MTA 公寓，之后所有识别都在该线程完成。
    pub fn prepare_thread() {
        init_apartment();
    }

    pub fn max_image_dimension() -> u32 {
        init_apartment();
        OcrEngine::MaxImageDimension().unwrap_or(0)
    }

    pub fn describe() -> String {
        init_apartment();
        match create_engine() {
            Ok(engine) => {
                let tag = engine
                    .RecognizerLanguage()
                    .ok()
                    .and_then(|l| l.LanguageTag().ok())
                    .map(|h| h.to_string())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| "未知".to_string());
                format!("Windows 系统 OCR 可用（识别语言：{tag}）")
            }
            Err(e) => e.message(),
        }
    }

    pub fn recognize_file(path: &Path) -> Result<OcrOutput, OcrError> {
        let bytes = std::fs::read(path)
            .map_err(|e| OcrError::ReadFailed(format!("{}：{e}", path.display())))?;
        if bytes.is_empty() {
            return Err(OcrError::ReadFailed(format!("{}：文件为空", path.display())));
        }
        init_apartment();
        let engine = create_engine()?;
        let language = engine
            .RecognizerLanguage()
            .ok()
            .and_then(|l| l.LanguageTag().ok())
            .map(|h| h.to_string())
            .unwrap_or_default();

        // 字节 → InMemoryRandomAccessStream。不落临时文件：图片内容不额外写盘。
        let stream = InMemoryRandomAccessStream::new()
            .map_err(|e| OcrError::DecodeFailed(format!("创建内存流失败：{e}")))?;
        let writer = DataWriter::new()
            .map_err(|e| OcrError::DecodeFailed(format!("创建写入器失败：{e}")))?;
        writer
            .WriteBytes(&bytes)
            .map_err(|e| OcrError::DecodeFailed(format!("写入内存流失败：{e}")))?;
        let buffer = writer
            .DetachBuffer()
            .map_err(|e| OcrError::DecodeFailed(format!("取内存缓冲区失败：{e}")))?;
        stream
            .WriteAsync(&buffer)
            .and_then(|op| op.join())
            .map_err(|e| OcrError::DecodeFailed(format!("写入流异步失败：{e}")))?;
        stream
            .Seek(0)
            .map_err(|e| OcrError::DecodeFailed(format!("流回绕失败：{e}")))?;

        let decoder = BitmapDecoder::CreateAsync(&stream)
            .and_then(|op| op.join())
            .map_err(|e| OcrError::DecodeFailed(format!("不是可解码的图片：{e}")))?;
        let width = decoder.PixelWidth().unwrap_or(0);
        let height = decoder.PixelHeight().unwrap_or(0);
        let max = OcrEngine::MaxImageDimension().unwrap_or(0);
        if max > 0 && (width > max || height > max) {
            return Err(OcrError::ImageTooLarge {
                width,
                height,
                max,
            });
        }

        // OCR 要求 Bgra8；显式转换，避免 PNG（Rgba8 等）在 RecognizeAsync 处被拒。
        let bitmap = decoder
            .GetSoftwareBitmapConvertedAsync(BitmapPixelFormat::Bgra8, BitmapAlphaMode::Premultiplied)
            .and_then(|op| op.join())
            .map_err(|e| OcrError::DecodeFailed(format!("软件位图转换失败：{e}")))?;

        let result = engine
            .RecognizeAsync(&bitmap)
            .and_then(|op| op.join())
            .map_err(|e| OcrError::RecognizeFailed(e.to_string()))?;
        let text = result
            .Text()
            .map(|h| h.to_string())
            .map_err(|e| OcrError::RecognizeFailed(format!("读取识别文本失败：{e}")))?;

        let mut lines = Vec::new();
        if let Ok(list) = result.Lines() {
            let count = list.Size().unwrap_or(0);
            for index in 0..count {
                let Ok(line) = list.GetAt(index) else {
                    continue;
                };
                let line_text = line
                    .Text()
                    .map(|h| h.to_string())
                    .unwrap_or_default();
                let bbox = line_bbox(&line);
                if !line_text.is_empty() || bbox.is_some() {
                    lines.push(OcrLine {
                        text: line_text,
                        bbox,
                    });
                }
            }
        }

        Ok(OcrOutput {
            text,
            lines,
            language,
            image_width: width,
            image_height: height,
        })
    }

    /// 一行的外接矩形：由该行所有词的 `BoundingRect` 聚合。
    ///
    /// 拿不到任何词时返回 `None` —— 几何缺失必须显式，绝不用 `(0,0,0,0)` 冒充。
    fn line_bbox(line: &windows::Media::Ocr::OcrLine) -> Option<BBox> {
        let words = line.Words().ok()?;
        let count = words.Size().ok()?;
        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        let mut found = false;
        for index in 0..count {
            let Ok(word) = words.GetAt(index) else {
                continue;
            };
            let Ok(rect) = word.BoundingRect() else {
                continue;
            };
            found = true;
            min_x = min_x.min(rect.X);
            min_y = min_y.min(rect.Y);
            max_x = max_x.max(rect.X + rect.Width);
            max_y = max_y.max(rect.Y + rect.Height);
        }
        if !found {
            return None;
        }
        Some(BBox {
            x: min_x,
            y: min_y,
            w: (max_x - min_x).max(0.0),
            h: (max_y - min_y).max(0.0),
        })
    }

    /// 创建识别引擎：先用户配置语言，再按常见语言包逐个尝试。
    ///
    /// 全失败时报告**可用语言数量**（通常为 0），让用户知道是语言包问题而非代码问题。
    fn create_engine() -> Result<OcrEngine, OcrError> {
        if let Ok(engine) = OcrEngine::TryCreateFromUserProfileLanguages() {
            return Ok(engine);
        }
        for tag in LANGUAGE_FALLBACKS {
            let tag = HSTRING::from(tag);
            let Ok(language) = Language::CreateLanguage(&tag) else {
                continue;
            };
            if let Ok(engine) = OcrEngine::TryCreateFromLanguage(&language) {
                return Ok(engine);
            }
        }
        let available = OcrEngine::AvailableRecognizerLanguages()
            .map(|list| list.Size().unwrap_or(0) as usize)
            .unwrap_or(0);
        Err(OcrError::NoLanguagePack { available })
    }

    /// 初始化 WinRT 公寓。重复初始化返回失败码是正常的（已初始化），忽略即可。
    fn init_apartment() {
        // SAFETY: RoInitialize 只影响当前线程的公寓状态，无指针参数。
        let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
    }
}

// ---------------------------------------------------------------------------
// 非 Windows：如实报告「没有系统 OCR」，不假装成功
// ---------------------------------------------------------------------------

#[cfg(not(windows))]
mod platform {
    use super::{OcrError, OcrOutput};
    use std::path::Path;

    /// 非 Windows 没有公寓概念，保持空实现以对齐调用点。
    pub fn prepare_thread() {}

    pub fn max_image_dimension() -> u32 {
        0
    }

    pub fn describe() -> String {
        OcrError::UnsupportedPlatform.message()
    }

    pub fn recognize_file(_path: &Path) -> Result<OcrOutput, OcrError> {
        Err(OcrError::UnsupportedPlatform)
    }
}


// MAGIC-NUMBERS: 以下常量替代原先散落在调用点的裸数字。
/// 诊断结果缺失时的占位：没有可用识别结果。
const NO_DIAGNOSTIC: u32 = 0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enabled_defaults_to_true_and_honours_off_switch() {
        assert!(enabled_from(None), "未设置时必须默认开启");
        assert!(enabled_from(Some("")), "空串按未设置处理");
        assert!(enabled_from(Some("1")));
        assert!(enabled_from(Some("on")));
        for off in ["0", "off", "OFF", "false", "no", "disabled", " disable "] {
            assert!(!enabled_from(Some(off)), "{off} 应关闭 OCR");
        }
    }

    #[test]
    fn every_error_has_a_stable_code_and_actionable_message() {
        let cases = [
            (OcrError::Disabled, "OCR_DISABLED"),
            (OcrError::UnsupportedPlatform, "OCR_UNSUPPORTED_PLATFORM"),
            (
                OcrError::NoLanguagePack { available: 0 },
                "OCR_NO_LANGUAGE_PACK",
            ),
            (
                OcrError::ImageTooLarge {
                    width: 20000,
                    height: 100,
                    max: 10000,
                },
                "OCR_IMAGE_TOO_LARGE",
            ),
            (
                OcrError::ReadFailed("io".to_string()),
                "OCR_READ_FAILED",
            ),
            (
                OcrError::DecodeFailed("bad".to_string()),
                "OCR_DECODE_FAILED",
            ),
            (
                OcrError::RecognizeFailed("boom".to_string()),
                "OCR_RECOGNIZE_FAILED",
            ),
            (OcrError::Timeout(15), "OCR_TIMEOUT"),
        ];
        for (err, code) in cases {
            assert_eq!(err.code(), code);
            let message = err.message();
            assert!(!message.trim().is_empty(), "{code} 必须有可读说明");
        }
        // 关键修复指引必须出现在对应错误里，否则用户无从下手。
        assert!(OcrError::NoLanguagePack { available: 0 }
            .message()
            .contains("光学字符识别"));
        assert!(OcrError::ImageTooLarge {
            width: 20000,
            height: 100,
            max: 10000
        }
        .message()
        .contains("20000×100"));
        assert!(OcrError::Disabled.message().contains("MARGUERITE_OCR"));
    }

    #[test]
    fn missing_file_is_read_failure_not_silence() {
        let path = std::env::temp_dir().join("marguerite-ocr-definitely-missing.png");
        let _ = std::fs::remove_file(&path);
        let err = recognize_file(&path).expect_err("不存在的文件必须失败");
        assert_eq!(err.code(), "OCR_READ_FAILED", "实际：{err:?}");
    }

    #[test]
    fn empty_file_is_read_failure() {
        let path = std::env::temp_dir().join(format!(
            "marguerite-ocr-empty-{}.png",
            std::process::id()
        ));
        std::fs::write(&path, b"").expect("写空文件");
        let err = recognize_file(&path).expect_err("空文件必须失败");
        let _ = std::fs::remove_file(&path);
        assert_eq!(err.code(), "OCR_READ_FAILED", "实际：{err:?}");
    }

    #[cfg(windows)]
    #[test]
    fn non_image_bytes_are_decode_failures() {
        let path = std::env::temp_dir().join(format!(
            "marguerite-ocr-not-image-{}.png",
            std::process::id()
        ));
        std::fs::write(&path, b"this is definitely not a png").expect("写文件");
        let err = recognize_file(&path).expect_err("非图片字节必须失败");
        let _ = std::fs::remove_file(&path);
        // 语言包缺失会先被 create_engine 拦下；两种情况都必须是显式错误码。
        assert!(
            matches!(err.code(), "OCR_DECODE_FAILED" | "OCR_NO_LANGUAGE_PACK"),
            "实际：{err:?}"
        );
    }

    #[cfg(not(windows))]
    #[test]
    fn non_windows_reports_unsupported_platform() {
        let path = std::env::temp_dir().join("whatever.png");
        let err = recognize_file(&path).expect_err("非 Windows 必须失败");
        assert_eq!(err.code(), "OCR_UNSUPPORTED_PLATFORM");
    }

    /// 真机取证用例：默认忽略，由交付流程显式运行。
    ///
    /// ```text
    /// cargo test -p marguerite-core --lib system_ocr_runtime -- --ignored --nocapture
    /// ```
    ///
    /// 图片路径来自 `MARGUERITE_OCR_TEST_IMAGE`；没有该变量就明确跳过并打印原因，
    /// **不伪造通过**。
    #[test]
    #[ignore = "需要真实图片与系统语言包，由交付流程显式运行"]
    fn system_ocr_runtime() {
        let Some(path) = std::env::var_os("MARGUERITE_OCR_TEST_IMAGE") else {
            println!("SKIP: 未设置 MARGUERITE_OCR_TEST_IMAGE，未执行真机 OCR");
            return;
        };
        let path = std::path::PathBuf::from(path);
        match recognize_file_with_timeout(&path, Duration::from_secs(30)) {
            Ok(out) => {
                println!(
                    "OK language={} size={}x{} lines={}",
                    out.language,
                    out.image_width,
                    out.image_height,
                    out.lines.len()
                );
                println!("TEXT>>>{}<<<", out.text);
                assert!(
                    out.text.to_uppercase().contains("MARGUERITE"),
                    "识别文本未包含预期关键字：{:?}",
                    out.text
                );
            }
            Err(err) => panic!("真机 OCR 失败（{}）：{}", err.code(), err.message()),
        }
    }
}
