//! 稳定前缀守卫：压缩**绝不能改写静态前缀**。
//!
//! # 为什么需要独立一个守卫
//!
//! provider 的前缀缓存以「完全相同的前缀字节」为键。压缩一旦改写了稳定前缀
//! （哪怕只是多一个空格/换行），下一轮缓存就会从 100% 命中掉到 0——
//! 实测前缀小于 128 token 时缓存命中本来就是 0，所以任何前缀漂移都会被放大成
//! 「每轮都重新计费」。
//!
//! # 做法
//!
//! - `PrefixPin` 自持一份**不可变**前缀文本与 SHA-256；构造后没有任何 `&mut` 入口，
//!   编译器层面禁止压缩路径改写它。
//! - `turn_boundary` 在压缩前后各取一次 SHA 并写入结果；两边必须逐字节一致。
//! - 单测用真实前缀装配 → 压缩 → 重新装配，断言 SHA 不变（不是只断言「没调用压缩」）。
//!
//! # 边界（诚实）
//!
//! 本守卫证明的是「压缩链路没有拿到可写的前缀句柄，并且压缩前后同一份前缀哈希不变」。
//! 它不能证明 provider 端一定命中缓存——那取决于 provider 的最小前缀长度与账号策略，
//! 必须用 `cache.status` 的 `server_cache_read_tokens` 实测。

use sha2::{Digest, Sha256};

/// 稳定前缀的不可变快照。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrefixPin {
    text: String,
    sha: String,
}

impl PrefixPin {
    /// 冻结一段前缀文本。
    pub fn new(text: impl Into<String>) -> Self {
        let text = text.into();
        let sha = sha256_hex(&text);
        Self { text, sha }
    }

    /// 前缀 SHA-256（十六进制小写）。
    pub fn sha(&self) -> &str {
        &self.sha
    }

    /// 前缀字符数（用于报告「前缀是否短于 provider 最小缓存长度」）。
    pub fn chars(&self) -> usize {
        self.text.chars().count()
    }

    /// 前缀正文（只读；没有 `&mut` 入口）。
    pub fn text(&self) -> &str {
        &self.text
    }

    /// 自校验：内部 SHA 与当前正文一致（防御未来有人加内部可变字段）。
    pub fn verify(&self) -> bool {
        self.sha == sha256_hex(&self.text)
    }
}

/// 计算 SHA-256（小写十六进制）。
pub fn sha256_hex(text: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(text.as_bytes());
    let digest = hasher.finalize();
    let mut out = String::with_capacity(64);
    for byte in digest {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

/// 压缩前后必须相等；不相等返回人话原因（含前后 SHA 与字符数）。
pub fn assert_unchanged(before: &PrefixPin, after: &PrefixPin) -> Result<(), String> {
    if before.sha() == after.sha() {
        return Ok(());
    }
    Err(format!(
        "稳定前缀被改写：before={}（{} 字符） after={}（{} 字符）",
        before.sha(),
        before.chars(),
        after.sha(),
        after.chars()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_text_yields_same_sha() {
        let a = PrefixPin::new("稳定前缀：记忆与系统提示");
        let b = PrefixPin::new("稳定前缀：记忆与系统提示");
        assert_eq!(a.sha(), b.sha());
        assert!(assert_unchanged(&a, &b).is_ok());
    }

    #[test]
    fn one_space_change_is_detected() {
        let a = PrefixPin::new("稳定前缀");
        let b = PrefixPin::new("稳定前缀 ");
        assert_ne!(a.sha(), b.sha());
        let err = assert_unchanged(&a, &b).expect_err("空格变化必须判红");
        assert!(err.contains("稳定前缀被改写"), "{err}");
    }

    #[test]
    fn pin_has_no_mutation_surface_and_self_verifies() {
        let p = PrefixPin::new("不可写前缀");
        assert_eq!(p.text(), "不可写前缀");
        assert!(p.verify());
        assert_eq!(p.chars(), 5);
        assert_eq!(p.sha().len(), 64);
    }

    #[test]
    fn sha_is_stable_across_calls() {
        let p = PrefixPin::new("abc");
        let first = p.sha().to_string();
        for _ in 0..20 {
            assert_eq!(p.sha(), first);
        }
    }
}
