//! 可注入错误源（故障演练用）：当前只提供 ENOSPC（磁盘满）。
//!
//! 为什么需要它：2026-11 内真实发生过两次磁盘满，而磁盘满最危险的形态不是崩溃，
//! 而是「写了一半却返回成功」。本模块只提供**一个失败原语**，由各落盘路径在真正
//! 写入前调用；测试用它证明「磁盘满 → 明确失败 → 不留下半截数据」。
//!
//! 两种触发方式：
//! - 单测：`arm(FaultPoint::X)` 返回 RAII 守卫，作用范围是**当前线程**（并行测试互不串扰）；
//! - 集成/手工演练：环境变量 `MARGUERITE_FAULT_INJECT=enospc:policy_persist,enospc:retention_evict`
//!   （逗号分隔；只该在一次性演练进程里设置，因为它对全进程生效）。
//!
//! 注入的错误统一带 `ENOSPC` 字样与注入点名字，保证调用方与用户都能辨认，而不是
//! 退化成 `Other("...")` 之类无法归因的模糊错误。

use std::cell::Cell;

/// 可注入的落盘点。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FaultPoint {
    /// 短期记忆保留期轮转的 DELETE 阶段。
    RetentionEvict,
    /// 沙箱策略 JSON 落盘。
    PolicyPersist,
    /// 升级守卫的备份清单（schema manifest）落盘。
    SchemaManifestWrite,
}

impl FaultPoint {
    pub fn as_str(self) -> &'static str {
        match self {
            FaultPoint::RetentionEvict => "retention_evict",
            FaultPoint::PolicyPersist => "policy_persist",
            FaultPoint::SchemaManifestWrite => "schema_manifest_write",
        }
    }
}

thread_local! {
    static ARMED: Cell<Option<FaultPoint>> = const { Cell::new(None) };
}

/// RAII 注入守卫：离开作用域自动解除，避免测试 panic 后污染同线程后续用例。
///
/// 只给测试用：生产路径靠环境变量触发，因此本类型与 `arm()` 一起 `cfg(test)` 门控，
/// 否则非测试构建会因「从未构造」在 `-D warnings` 下判红。
#[cfg(test)]
#[must_use = "守卫必须持有到断言结束，drop 即解除注入"]
pub struct ArmedFault {
    previous: Option<FaultPoint>,
}

#[cfg(test)]
impl Drop for ArmedFault {
    fn drop(&mut self) {
        ARMED.with(|armed| armed.set(self.previous));
    }
}

/// 在当前线程注入 `point` 处的 ENOSPC（仅测试构建可用）。
#[cfg(test)]
pub fn arm(point: FaultPoint) -> ArmedFault {
    let previous = ARMED.with(|armed| armed.replace(Some(point)));
    ArmedFault { previous }
}

fn env_armed(point: FaultPoint) -> bool {
    std::env::var("MARGUERITE_FAULT_INJECT")
        .map(|raw| {
            let needle = format!("enospc:{}", point.as_str());
            raw.split(',').any(|item| item.trim() == needle)
        })
        .unwrap_or(false)
}

/// 若本注入点被触发则返回 ENOSPC 错误。生产路径默认零成本通过。
pub fn check(point: FaultPoint) -> std::io::Result<()> {
    let thread_armed = ARMED.with(|armed| armed.get() == Some(point));
    if !thread_armed && !env_armed(point) {
        return Ok(());
    }
    Err(std::io::Error::other(format!(
        "ENOSPC: 注入的磁盘满错误（注入点 {}），本次写入未完成",
        point.as_str()
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn injection_only_hits_armed_point_and_is_scoped_to_thread() {
        assert!(check(FaultPoint::PolicyPersist).is_ok());
        let guard = arm(FaultPoint::PolicyPersist);
        let error = check(FaultPoint::PolicyPersist).expect_err("注入点应失败");
        assert!(error.to_string().contains("ENOSPC"), "{error}");
        assert!(
            check(FaultPoint::RetentionEvict).is_ok(),
            "未注入的点不得被误伤"
        );
        drop(guard);
        assert!(check(FaultPoint::PolicyPersist).is_ok(), "drop 后必须解除");
    }
}
