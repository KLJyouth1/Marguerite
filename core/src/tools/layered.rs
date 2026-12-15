//! 分层图像编辑契约（layered）：「生成图改稿不残留」的 core 侧载体。
//!
//! 像素管线（TELEA inpaint / 平面拟合 / 栅格文字重排 / PSD 写出）按 PRD 留在
//! `scripts/psd_layerize.py`（pytoshop 路线，Photoshop/GIMP/Krita 可开）；本模块承接
//! 编排与门禁那一半，让「改字零残留」成为类型与函数而不是话术：
//!
//! - spec 校验：缺文字框**拒绝执行**（不猜位置，猜错会抹坏背景；手工标注是 P0 底线，
//!   OCR 仅辅助）；框坐标合法性；text 层 id 唯一；
//! - 三件套命名：`*.layered.psd` + `*.composite.png` + `*.layers.json`，缺一不称完成；
//! - sha256 台账：原图 / 分层工程 / 每次改稿全部入账（复用 kb/asset 台账模式，
//!   版本线 `<sha8>-layered`，交付只给最终版 + 一句版本说明）；
//! - 背景字节级门禁：改字重跑只许换 text 层，背景层 sha256 必须逐字节相等（AC-04）；
//! - 诚实披露：三条限制（非 PS 原生文字层 / 拟合非识别 / 纹理涂抹）必须常驻可见。
//!
//! 边界：本模块不做像素运算、不读图像内容；唯一读盘助手是 [`ArtifactTrio::all_present_nonempty`]
//! （交付自检用）。真实产物由执行器（网关 RPC 调 psd_layerize）落盘后把哈希回填进台账。
//!
//! PRD：`docs/prd/2026-11-17-layered-image-editor.md`（F1/F2/F5/F6/F8）。
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;

/// 诚实披露（PRD F5 规则 4）：编辑器 UI 必须常驻可见的三条限制，导出说明同步携带。
pub const DISCLOSURES: [&str; 3] = [
    "文字层为栅格+语义重渲染，非 PS 原生文字层",
    "字体为拟合非识别",
    "纹理背景可能有涂抹感",
];

/// 改字零残留门禁阈值（PRD §1.3）：文字区残影分必须 < 0.001。
pub const RESIDUAL_GATE: f64 = 0.001;

/// 遮挡区背景 diff 门禁（自测 [6] 口径）：必须 = 0.00（只允许非负浮点的 0）。
pub const OCCLUDER_BG_DIFF_GATE: f64 = 0.0;

/// 字节内容的 sha256 十六进制小写（台账唯一真源）。
pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// 像素坐标框（右/下边界为开区间）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoxPx {
    pub x0: u32,
    pub y0: u32,
    pub x1: u32,
    pub y1: u32,
}

impl BoxPx {
    /// 合法框：至少 1px 宽高（负数坐标在类型层就不存在）。
    pub fn is_sane(self) -> bool {
        self.x0 < self.x1 && self.y0 < self.y1
    }
}

/// 描边（宽/色）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StrokeSpec {
    pub width_px: u32,
    pub color: String,
}

/// 投影（dx/dy/blur/opacity）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShadowSpec {
    pub dx_px: i32,
    pub dy_px: i32,
    pub blur_px: u32,
    pub opacity: f32,
}

/// 上下渐变端点色。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GradientSpec {
    pub top_color: String,
    pub bottom_color: String,
}

/// 文字层 spec：内容 + 框 + 字体 + 颜色/特效（PRD F2）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextLayerSpec {
    pub id: String,
    pub content: String,
    pub box_px: BoxPx,
    /// 本机字库路径；缺省由拟合器在系统字库内选择，选完写回 manifest。
    #[serde(default)]
    pub font_file: Option<String>,
    #[serde(default)]
    pub font_size_px: Option<u32>,
    /// 颜色；`"auto"` 表示 box 内采样（与边框背景差异最大的 90 分位像素取中位数）。
    #[serde(default = "default_text_color")]
    pub color: String,
    #[serde(default)]
    pub stroke: Option<StrokeSpec>,
    #[serde(default)]
    pub shadow: Option<ShadowSpec>,
    #[serde(default)]
    pub gradient: Option<GradientSpec>,
}

fn default_text_color() -> String {
    "auto".to_owned()
}

/// 主体层 spec：框裁出可移动/隐藏/删除（PRD F3）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubjectSpec {
    pub id: String,
    pub box_px: BoxPx,
}

/// 分层重建 spec（PRD F1 规则 1）：输入 = 原图 + spec，缺文字框拒绝执行。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayeredSpec {
    /// 原图路径。原图永不覆盖，一切产物都是派生新资产。
    pub source_image: PathBuf,
    pub texts: Vec<TextLayerSpec>,
    #[serde(default)]
    pub subjects: Vec<SubjectSpec>,
    /// 遮挡框双扣：既从背景遮罩扣回（前景不被误抹），也按羽化 veil 扣文字层 alpha（PRD F4）。
    #[serde(default)]
    pub occluders: Vec<BoxPx>,
    /// inpaint 遮罩膨胀半径（PRD 缺省 2–3px）。
    #[serde(default = "default_inpaint_radius")]
    pub inpaint_radius_px: u32,
}

fn default_inpaint_radius() -> u32 {
    3
}

/// spec 校验失败原因（AC-10：缺框拒绝，0 背景误抹）。
#[derive(Debug, Error, PartialEq)]
pub enum SpecError {
    /// 缺文字框：拒绝执行，不猜位置（PRD F1 异常表第一行）。
    #[error("spec 缺文字框：请先标注文字框（手工画布标注是 P0 底线，OCR 仅辅助）")]
    MissingTextBox,
    #[error("框坐标非法（x0<x1 且 y0<y1 必须成立）：{0}")]
    BadBox(String),
    #[error("文字层 id 重复：{0}")]
    DuplicateTextId(String),
}

impl LayeredSpec {
    /// 提交重建前的硬校验：缺框拒绝、框合法性、id 唯一。
    pub fn validate(&self) -> Result<(), SpecError> {
        if self.texts.is_empty() {
            return Err(SpecError::MissingTextBox);
        }
        let mut seen_ids = BTreeSet::new();
        for text in &self.texts {
            if !seen_ids.insert(text.id.as_str()) {
                return Err(SpecError::DuplicateTextId(text.id.clone()));
            }
            if !text.box_px.is_sane() {
                return Err(SpecError::BadBox(format!("text:{}", text.id)));
            }
        }
        for subject in &self.subjects {
            if !subject.box_px.is_sane() {
                return Err(SpecError::BadBox(format!("subject:{}", subject.id)));
            }
        }
        for (idx, occluder) in self.occluders.iter().enumerate() {
            if !occluder.is_sane() {
                return Err(SpecError::BadBox(format!("occluder:{idx}")));
            }
        }
        Ok(())
    }
}

/// 三件套（PRD F1 规则 1）：PSD + composite + manifest，缺一不称完成（AC-02）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactTrio {
    pub psd: PathBuf,
    pub composite: PathBuf,
    pub manifest: PathBuf,
}

/// 由原图路径派生三件套命名：
/// `<stem>.layered.psd` / `<stem>.composite.png` / `<stem>.layers.json`。
pub fn artifact_trio(source_image: &Path) -> ArtifactTrio {
    let stem = source_image
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("image");
    let parent = source_image.parent().unwrap_or(Path::new("."));
    ArtifactTrio {
        psd: parent.join(format!("{stem}.layered.psd")),
        composite: parent.join(format!("{stem}.composite.png")),
        manifest: parent.join(format!("{stem}.layers.json")),
    }
}

impl ArtifactTrio {
    /// 三件是否齐且非空（AC-02 的交付自检；半成品不交付）。
    pub fn all_present_nonempty(&self) -> bool {
        [
            self.psd.as_path(),
            self.composite.as_path(),
            self.manifest.as_path(),
        ]
        .iter()
        .all(|path| matches!(std::fs::metadata(path), Ok(meta) if meta.len() > 0))
    }
}

/// 改稿质量读数（psd_layerize 自测口径），随单交付的证据行来源。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QualityMetrics {
    /// 文字区残影分（box 内与中值滤波自身差异 >40 的像素占比）。
    pub residual_score: f64,
    /// mask 外环线性面拟合 rmse（纹理背景退回 inpaint 时如实携带，不粉饰）。
    pub bg_fit_rmse: f64,
    /// 遮挡区 background diff（必须 0.00，PRD F4）。
    pub occluder_bg_diff: f64,
}

impl QualityMetrics {
    /// 质量门禁（AC-03/AC-06）：残影 < 0.001 且遮挡区背景 diff = 0.00。
    pub fn passes_gate(&self) -> bool {
        self.residual_score < RESIDUAL_GATE && self.occluder_bg_diff <= OCCLUDER_BG_DIFF_GATE
    }

    /// 交付证据行（PRD §1.3「每单改稿附证据行」）。
    pub fn evidence_line(&self, background_sha256: &str) -> String {
        format!(
            "layered evidence: residual={:.4} bg_fit_rmse={:.3} occluder_bg_diff={:.2} bg_sha={background_sha256}",
            self.residual_score, self.bg_fit_rmse, self.occluder_bg_diff
        )
    }
}

/// 分层资产台账记录（复用 kb/asset 台账模式：SHA256 去重 + 版本线后缀，PRD F8）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayeredLedgerEntry {
    pub source_image_sha256: String,
    pub background_sha256: String,
    pub psd_sha256: String,
    pub composite_sha256: String,
    pub manifest_sha256: String,
    /// 版本线：`<sha8>-layered`（同 sha 前缀 + 处理后缀，不覆盖原资产）。
    pub version: String,
    /// 本次改稿触及的 text 层 id（spec diff 审计：哪一版改了哪个 text 层）。
    pub edited_layer_ids: Vec<String>,
    pub created_at_rfc3339: String,
}

impl LayeredLedgerEntry {
    /// 由五段哈希 + 触及层构造台账记录（时间戳取当前 UTC）。
    pub fn new(
        source_image_sha256: &str,
        background_sha256: &str,
        psd_sha256: &str,
        composite_sha256: &str,
        manifest_sha256: &str,
        edited_layer_ids: Vec<String>,
    ) -> Self {
        let version_prefix: String = source_image_sha256.chars().take(8).collect();
        Self {
            source_image_sha256: source_image_sha256.to_owned(),
            background_sha256: background_sha256.to_owned(),
            psd_sha256: psd_sha256.to_owned(),
            composite_sha256: composite_sha256.to_owned(),
            manifest_sha256: manifest_sha256.to_owned(),
            version: format!("{version_prefix}-layered"),
            edited_layer_ids,
            created_at_rfc3339: chrono::Utc::now().to_rfc3339(),
        }
    }
}

/// 背景字节级不变门禁的失败（AC-04：仅改 text 层重跑，背景层必须逐字节相等）。
#[derive(Debug, Error, PartialEq)]
pub enum BackgroundGateError {
    #[error("背景字节级不变门禁失败：改前 {before} ≠ 改后 {after}")]
    BackgroundDrift { before: String, after: String },
}

/// 改字重跑的硬门禁：仅换 text 层时背景层 sha256 必须逐字节相等。
pub fn assert_background_unchanged(before: &str, after: &str) -> Result<(), BackgroundGateError> {
    if before == after {
        Ok(())
    } else {
        Err(BackgroundGateError::BackgroundDrift {
            before: before.to_owned(),
            after: after.to_owned(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_spec() -> LayeredSpec {
        LayeredSpec {
            source_image: PathBuf::from("poster.png"),
            texts: vec![TextLayerSpec {
                id: "title".to_owned(),
                content: "第 1 集".to_owned(),
                box_px: BoxPx {
                    x0: 100,
                    y0: 200,
                    x1: 500,
                    y1: 300,
                },
                font_file: None,
                font_size_px: None,
                color: "auto".to_owned(),
                stroke: None,
                shadow: None,
                gradient: None,
            }],
            subjects: vec![SubjectSpec {
                id: "hero".to_owned(),
                box_px: BoxPx {
                    x0: 0,
                    y0: 0,
                    x1: 200,
                    y1: 400,
                },
            }],
            occluders: vec![BoxPx {
                x0: 10,
                y0: 10,
                x1: 50,
                y1: 50,
            }],
            inpaint_radius_px: 3,
        }
    }

    #[test]
    fn missing_text_box_is_rejected() {
        let mut spec = sample_spec();
        spec.texts.clear();
        assert_eq!(spec.validate(), Err(SpecError::MissingTextBox));
    }

    #[test]
    fn bad_box_and_duplicate_id_are_rejected() {
        let mut spec = sample_spec();
        spec.texts[0].box_px = BoxPx {
            x0: 500,
            y0: 200,
            x1: 500,
            y1: 300,
        };
        assert!(matches!(spec.validate(), Err(SpecError::BadBox(_))));

        let mut spec = sample_spec();
        let dup = spec.texts[0].clone();
        spec.texts.push(dup);
        assert!(matches!(
            spec.validate(),
            Err(SpecError::DuplicateTextId(_))
        ));
    }

    #[test]
    fn valid_spec_passes() {
        assert!(sample_spec().validate().is_ok());
    }

    #[test]
    fn artifact_trio_naming() {
        let trio = artifact_trio(Path::new("poster.png"));
        assert_eq!(trio.psd, PathBuf::from("poster.layered.psd"));
        assert_eq!(trio.composite, PathBuf::from("poster.composite.png"));
        assert_eq!(trio.manifest, PathBuf::from("poster.layers.json"));
    }

    #[test]
    fn background_gate_passes_and_fails() {
        let sha = sha256_hex(b"background pixels");
        assert_eq!(assert_background_unchanged(&sha, &sha), Ok(()));
        assert_eq!(
            assert_background_unchanged(&sha, "other"),
            Err(BackgroundGateError::BackgroundDrift {
                before: sha.clone(),
                after: "other".to_owned(),
            })
        );
    }

    #[test]
    fn quality_gate_and_evidence_line() {
        let metrics = QualityMetrics {
            residual_score: 0.0000,
            bg_fit_rmse: 0.288,
            occluder_bg_diff: 0.00,
        };
        assert!(metrics.passes_gate());
        let line = metrics.evidence_line("ab12cd34");
        assert!(line.contains("residual=0.0000"));
        assert!(line.contains("bg_sha=ab12cd34"));

        let dirty = QualityMetrics {
            residual_score: 0.01,
            ..metrics
        };
        assert!(!dirty.passes_gate());
    }

    #[test]
    fn ledger_version_line() {
        let sha = sha256_hex(b"poster");
        let entry =
            LayeredLedgerEntry::new(&sha, "bg", "psd", "comp", "mani", vec!["title".to_owned()]);
        assert_eq!(entry.version, format!("{}-layered", &sha[..8]));
        assert_eq!(entry.edited_layer_ids, vec!["title".to_owned()]);
    }

    #[test]
    fn disclosures_are_the_three_honesty_lines() {
        assert_eq!(DISCLOSURES.len(), 3);
        assert!(DISCLOSURES.iter().any(|line| line.contains("拟合非识别")));
    }
}
