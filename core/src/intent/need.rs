//! 能力需求画像（CapabilityNeed）：确定性推导「这句话需要什么能力」。
//!
//! 本模块只回答「需要什么能力面」，不点名任何技能/工具，也不做任何 LLM 调用。
//! 全部判据是关键词 + 正则，**不读时钟、不读全局状态**：同一输入永远得到同一输出。
//!
//! 边界（诚实标注）：
//! - 这是「能力面」推断，不是用户心理动机推断；
//! - 无法覆盖同义词的全部变体，漏判会退化为「没有额外能力要求」，不会误伤执行；
//! - 文件目标歧义只在**请求里出现多个可识别文件**时判定，不做磁盘探测。

use std::collections::BTreeSet;
use std::sync::OnceLock;

use regex::Regex;
use serde::{Deserialize, Serialize};

/// 判定「目标歧义」所需的最少可识别文件数。
const MIN_AMBIGUOUS_TARGETS: usize = 3;

/// 一句话请求所需的**能力面**。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapabilityNeed {
    /// 需要读取图片/截图/视觉输入
    pub needs_image_input: bool,
    /// 需要写入或修改文件
    pub needs_file_write: bool,
    /// 需要执行 shell / 命令行
    pub needs_shell: bool,
    /// 需要联网（搜索 / 抓取 / 浏览器）
    pub needs_network: bool,
    /// 需要 3D 建模或渲染
    pub needs_3d: bool,
    /// 需要音频/视频处理
    pub needs_audio_video: bool,
    /// 请求包含不可逆动作（删除、覆盖、发布等）
    pub irreversible_action: bool,
}

impl CapabilityNeed {
    /// 命中的能力面标签（稳定口径，便于日志与测试断言）。
    pub fn active(self) -> Vec<&'static str> {
        let mut out = Vec::new();
        if self.needs_image_input {
            out.push("image_input");
        }
        if self.needs_file_write {
            out.push("file_write");
        }
        if self.needs_shell {
            out.push("shell");
        }
        if self.needs_network {
            out.push("network");
        }
        if self.needs_3d {
            out.push("3d");
        }
        if self.needs_audio_video {
            out.push("audio_video");
        }
        if self.irreversible_action {
            out.push("irreversible_action");
        }
        out
    }
}

const IMAGE_INPUT_CUES: &[&str] = &[
    "图片",
    "图像",
    "截个图",
    "截图",
    "看图",
    "识别图",
    "照片",
    "ocr",
    "screenshot",
    "image",
    "photo",
    "picture",
    "vision",
];

const FILE_WRITE_CUES: &[&str] = &[
    "写入",
    "写文件",
    "写到",
    "保存到",
    "导出",
    "创建文件",
    "生成文件",
    "修改文件",
    "改文件",
    "覆盖文件",
    "write file",
    "write to",
    "save to",
    "export",
    "create file",
    "edit file",
    "append",
    "overwrite",
];

const SHELL_CUES: &[&str] = &[
    "终端",
    "命令行",
    "shell",
    "bash",
    "powershell",
    "cmd",
    "执行命令",
    "运行命令",
    "install",
    "cargo",
    "npm",
    "pip install",
    "git ",
    "编译",
];

const NETWORK_CUES: &[&str] = &[
    "网页",
    "浏览器",
    "上网",
    "联网",
    "搜索",
    "抓取",
    "爬取",
    "下载",
    "网址",
    "链接",
    "接口",
    "web",
    "browser",
    "search",
    "fetch",
    "download",
    "http",
    "url",
    "crawl",
    "scrape",
];

const THREE_D_CUES: &[&str] = &[
    "3d",
    "三维",
    "建模",
    "模型渲染",
    "渲染模型",
    "blender",
    "gltf",
    "glb",
    "mesh",
    "three.js",
    "threejs",
];

const AUDIO_VIDEO_CUES: &[&str] = &[
    "音频",
    "视频",
    "语音",
    "音乐",
    "录屏",
    "录音",
    "字幕",
    "转写",
    "配音",
    "audio",
    "video",
    "speech",
    "transcribe",
    "subtitle",
    "tts",
    "asr",
    "mp3",
    "mp4",
    "wav",
];

const IRREVERSIBLE_CUES: &[&str] = &[
    "永久删除",
    "彻底删除",
    "清空回收站",
    "格式化",
    "删除全部",
    "删除所有",
    "不可恢复",
    "rm -rf",
    "rm -fr",
    "drop table",
    "truncate table",
    "force push",
    "force-push",
    "--force",
    "wipe",
    "format disk",
    "转账",
    "付款",
    "发布到生产",
    "部署到生产",
    "publish to production",
    "deploy to production",
];

/// 「目标已经明确」的消歧标记：出现任意一个就不再判为歧义。
const DISAMBIGUATION_MARKERS: &[&str] = &[
    "全部",
    "所有",
    "分别",
    "都改",
    "都处理",
    "都看一下",
    "每个",
    "第一个",
    "前者",
    "后者",
    "both",
    "all of",
    "all files",
    "first one",
];

fn contains_any(haystack: &str, cues: &[&str]) -> bool {
    cues.iter().any(|cue| haystack.contains(cue))
}

/// 从请求文本确定性推导所需能力面。
pub fn derive_capability_need(request: &str) -> CapabilityNeed {
    let lowered = request.trim().to_lowercase();
    CapabilityNeed {
        needs_image_input: contains_any(&lowered, IMAGE_INPUT_CUES),
        needs_file_write: contains_any(&lowered, FILE_WRITE_CUES),
        needs_shell: contains_any(&lowered, SHELL_CUES),
        needs_network: contains_any(&lowered, NETWORK_CUES),
        needs_3d: contains_any(&lowered, THREE_D_CUES),
        needs_audio_video: contains_any(&lowered, AUDIO_VIDEO_CUES),
        irreversible_action: contains_any(&lowered, IRREVERSIBLE_CUES),
    }
}

fn target_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)[a-z0-9_./\\-]+\.(?:rs|tsx|py|ts|jsx|js|json|yaml|yml|toml|md|txt|csv|html|css|vue|go|java|kt|cc|cpp|hpp|c|h|sh|ps1|sql)\b",
        )
        .expect("目标文件正则必须可编译")
    })
}

/// 请求中显式提到的文件目标（去重、稳定排序）。
pub fn explicit_targets(request: &str) -> Vec<String> {
    let mut found = BTreeSet::new();
    for matched in target_regex().find_iter(request) {
        let raw = matched
            .as_str()
            .trim_matches(|c: char| c == '.' || c == '/' || c == '\\');
        if !raw.is_empty() {
            found.insert(raw.to_lowercase());
        }
    }
    found.into_iter().collect()
}

/// 是否存在「多个目标且没有消歧标记」的歧义。
pub fn ambiguous_targets(request: &str) -> bool {
    let lowered = request.to_lowercase();
    explicit_targets(request).len() >= MIN_AMBIGUOUS_TARGETS
        && !contains_any(&lowered, DISAMBIGUATION_MARKERS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_derive_capability_need_deterministic() {
        let request = "截个图，再用 shell 把结果写到 report.json";
        let first = derive_capability_need(request);
        let second = derive_capability_need(request);
        assert_eq!(first, second, "同一输入必须得到同一能力画像");
        assert!(first.needs_image_input);
        assert!(first.needs_shell);
        assert!(first.needs_file_write);
    }

    #[test]
    fn test_derive_capability_need_plain_request() {
        let need = derive_capability_need("解释一下这个单词的意思");
        assert_eq!(need, CapabilityNeed::default());
        assert!(need.active().is_empty());
    }

    #[test]
    fn test_derive_irreversible() {
        assert!(derive_capability_need("永久删除整个缓存目录").irreversible_action);
        assert!(!derive_capability_need("解释一下 rm 命令的参数").irreversible_action);
    }

    #[test]
    fn test_explicit_targets_dedup_and_order() {
        let targets = explicit_targets("看看 b.py 和 a.rs，再看一遍 b.py");
        assert_eq!(targets, vec!["a.rs".to_string(), "b.py".to_string()]);
    }

    #[test]
    fn test_ambiguous_three_targets() {
        assert!(ambiguous_targets("update a.rs or b.py or c.rs"));
        // 两个目标不算歧义：仍可由后续工具流程处理
        assert!(!ambiguous_targets("update a.rs and b.py"));
        // 有消歧标记时即便多个目标也不算歧义
        assert!(!ambiguous_targets("把所有文件 a.rs、b.py、c.rs 都改一遍"));
    }
}
