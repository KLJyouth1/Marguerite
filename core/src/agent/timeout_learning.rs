//! 自适应超时估计（观测驱动）。
//!
//! # 要解决的问题
//!
//! 超时此前只有三层**静态表**（见 [`crate::agent::tool_cycle::default_timeout_for`]）：
//! 工具名默认值、`shell_exec` 长命令关键词、模型显式 `timeout_sec`。它挡得住
//! 「2 分钟转码被 30 秒砍死」，但回答不了：
//!
//! - 同一台机器昨天 `cargo build` 40 秒、今天 11 分钟（并发抢锁），固定 900 秒是否仍合适；
//! - Blender 渲染 3 万面与 300 万面，为什么吃同一个 900 秒；
//! - 模型没写 `timeout_sec` 的长任务，凭什么由代码常量决定预算。
//!
//! 本模块用**真实耗时观测**修正默认值。
//!
//! # 红线（为什么只增不减）
//!
//! 估计值只能把预算**放大**，永不缩小。理由：缩小预算的最坏结果是杀掉本来会成功的
//! 任务（用户看到「工具超时」，而真实原因是预算给错了）；放大预算的最坏结果只是
//! 多占一会儿 worker，且仍受 [`MAX_STEP_SECS`] 硬上限约束。
//! 因此调用方必须写 `learned.max(static_default)`，本模块不提供「缩短」能力。
//!
//! # 诚实边界
//!
//! - **只存内存**：进程重启后观测清零，回落到静态默认值。这是有意的——持久化需要
//!   失效策略（工具升级、机器更换、文件体积变化都会让旧 P90 失真），在没有失效
//!   策略之前落盘只会让错误的预算长期驻留。
//! - **样本要求**：成功样本 < [`MIN_SAMPLES`] 时不使用分位数（一次侥幸的快跑会把
//!   P90 拉低到不可用）。
//! - **超时不是样本**：超时时真实需求未知（只知道「大于预算」），记进分位数会得到
//!   「3 倍预算」的自激增长。超时只累计连续次数，按 `2^n` 放大、并受硬上限钳制。
//! - 观测键是 `工具名|action`，不是参数全量：参数哈希会让每个文件、每条命令都成为
//!   独立样本，永远凑不齐 `MIN_SAMPLES`。`action` 已经能区分同一工具的不同量级
//!   （如 `media` 的 probe 与 transcode）。

use std::collections::{HashMap, VecDeque};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

/// 使用分位数所需的最少成功样本数。
pub const MIN_SAMPLES: usize = 3;

/// 每个键保留的最近成功样本数。
///
/// 32 是「够算 P90」与「内存有界」的折中：P90 只需样本排序后取 90 分位，
/// 更多样本不会显著改变结论，却会让长期运行进程的内存随工具种类线性增长。
pub const MAX_SAMPLES: usize = 32;

/// 放大系数：建议值 = P90 × 该系数。
///
/// 取 3 而不是 1.2：P90 只覆盖 90% 的历史情况，长任务分布有厚尾（缓存冷启动、
/// 首次编译、磁盘抖动），留 3 倍余量才能覆盖尾部；同时由硬上限兜住极端值。
pub const P90_FACTOR: u32 = 3;

/// 连续超时的最大放大指数（`2^3 = 8 倍`封顶，再乘静态默认值）。
pub const MAX_TIMEOUT_EXP: u32 = 3;

/// 一个观测键的统计。
#[derive(Debug, Clone, Default)]
pub struct Observation {
    samples_ms: VecDeque<u64>,
    consecutive_timeouts: u32,
    successes: u64,
    timeouts: u64,
}

impl Observation {
    /// 记录一次成功耗时。
    pub fn record_success(&mut self, elapsed: Duration) {
        self.successes = self.successes.saturating_add(1);
        self.consecutive_timeouts = 0;
        let ms = elapsed.as_millis().min(u64::MAX as u128) as u64;
        if self.samples_ms.len() >= MAX_SAMPLES {
            self.samples_ms.pop_front();
        }
        self.samples_ms.push_back(ms);
    }

    /// 记录一次超时（真实需求未知，只累计次数）。
    pub fn record_timeout(&mut self) {
        // 计数器用 `+= 1`：u64 下不可能在进程生命周期内溢出，且这是
        // `scripts/check-hardcoded-values.py` 明确豁免的自增写法（`+= 1`）。
        self.timeouts += 1;
        self.consecutive_timeouts += 1;
    }

    /// 成功样本数（不含超时）。
    pub fn sample_count(&self) -> usize {
        self.samples_ms.len()
    }

    /// 连续超时次数。
    pub fn timeout_streak(&self) -> u32 {
        self.consecutive_timeouts
    }

    /// 累计成功/超时次数（诊断用）。
    pub fn totals(&self) -> (u64, u64) {
        (self.successes, self.timeouts)
    }

    /// 第 `pct` 分位耗时（`pct` ∈ 1..=100）；无样本返回 `None`。
    ///
    /// 用最近秩法：排序后取 `ceil(pct/100 * n) - 1`，对小样本稳定且不需要插值。
    pub fn percentile(&self, pct: u32) -> Option<Duration> {
        let n = self.samples_ms.len();
        if n == 0 {
            return None;
        }
        let pct = pct.clamp(1, 100) as usize;
        let mut v: Vec<u64> = self.samples_ms.iter().copied().collect();
        v.sort_unstable();
        // ceil(pct * n / 100) - 1，避免浮点；用 div_ceil 而不是手写 (a + 99) / 100
        // （后者会被 clippy 判成 manual_div_ceil，而本仓 clippy 是 -D warnings）。
        let idx = (pct * n).div_ceil(100).saturating_sub(1).min(n - 1);
        Some(Duration::from_millis(v[idx]))
    }

    /// 是否已具备使用分位数的条件。
    pub fn has_enough_samples(&self) -> bool {
        self.sample_count() >= MIN_SAMPLES
    }
}

/// 全局观测表（进程级单例）。
#[derive(Debug, Default)]
pub struct TimeoutEstimator {
    map: Mutex<HashMap<String, Observation>>,
}

impl TimeoutEstimator {
    /// 新建空估计器（测试用；生产走 [`global`]）。
    pub fn new() -> Self {
        Self::default()
    }

    /// 记录一次执行结果。
    ///
    /// `timed_out` 为真时只累计连续超时次数——超时耗时等于当时的预算，
    /// 记进分位数会让下一轮建议值再乘 3，形成自激增长。
    pub fn record(&self, key: &str, elapsed: Duration, timed_out: bool) {
        if key.trim().is_empty() {
            return;
        }
        if let Ok(mut map) = self.map.lock() {
            let entry = map.entry(key.to_string()).or_default();
            if timed_out {
                entry.record_timeout();
            } else {
                entry.record_success(elapsed);
            }
        }
    }

    /// 给出建议预算；`None` 表示「没有可用观测，请用静态默认值」。
    ///
    /// 语义是**只增不减**：返回值保证 ≥ `base`，且 ≤ `ceiling`。
    /// `base` 是调用方的静态默认值，`ceiling` 是硬护栏（通常 `MAX_STEP_SECS`）。
    pub fn suggest(&self, key: &str, base: Duration, ceiling: Duration) -> Option<Duration> {
        let map = self.map.lock().ok()?;
        let obs = map.get(key)?;
        let mut candidate = base;

        if obs.has_enough_samples() {
            if let Some(p90) = obs.percentile(90) {
                let scaled = p90.saturating_mul(P90_FACTOR);
                candidate = candidate.max(scaled);
            }
        }
        let streak = obs.consecutive_timeouts.min(MAX_TIMEOUT_EXP);
        if streak > 0 {
            // 超时说明预算不足：2^n 放大静态默认值（有样本时再与分位数取大）。
            let factor = 1u32 << streak;
            candidate = candidate.max(base.saturating_mul(factor));
        }

        if candidate <= base || base >= ceiling {
            // 没有任何可用信息（或静态默认已顶到硬上限）：返回 None，让调用方保留静态默认。
            // 两者数值相同时仍返回 None，是为了让「没有观测」不被写成「观测结论」。
            return None;
        }
        Some(candidate.min(ceiling))
    }

    /// 查询某键的观测（诊断/单测用）。
    pub fn get(&self, key: &str) -> Option<Observation> {
        self.map.lock().ok()?.get(key).cloned()
    }

    /// 清空全部观测（测试隔离 / 运维重置）。
    pub fn clear(&self) {
        if let Ok(mut map) = self.map.lock() {
            map.clear();
        }
    }
}

/// 观测键：`工具名|action`。
///
/// 只取 `action`，不取参数全量：参数哈希会让每个文件、每条命令各成一个样本，
/// 永远凑不齐 [`MIN_SAMPLES`]；而 `action` 已能区分同一工具的不同量级
/// （`media` 的 probe vs transcode、`computer_use` 的 app_cli vs screenshot）。
pub fn observation_key(tool: &str, args: &HashMap<String, String>) -> String {
    let action = args
        .get("action")
        .or_else(|| args.get("mode"))
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "default".to_string());
    format!("{}|{}", tool.trim(), action)
}

/// 进程级单例。
pub fn global() -> &'static TimeoutEstimator {
    static G: OnceLock<TimeoutEstimator> = OnceLock::new();
    G.get_or_init(TimeoutEstimator::new)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secs(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    fn args(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn key_uses_action_and_falls_back_to_default() {
        assert_eq!(observation_key("media", &args(&[("action", " Probe ")])), "media|probe");
        assert_eq!(observation_key("media", &args(&[])), "media|default");
        assert_eq!(observation_key(" media ", &args(&[("mode", "Transcode")])), "media|transcode");
        // 空 action 不得变成 "media|"
        assert_eq!(observation_key("media", &args(&[("action", "   ")])), "media|default");
    }

    #[test]
    fn no_observation_yields_none_so_static_default_wins() {
        let est = TimeoutEstimator::new();
        assert!(est.suggest("x|default", secs(30), secs(1800)).is_none());
        // 一次成功不构成结论
        est.record("x|default", secs(1), false);
        assert!(est.suggest("x|default", secs(30), secs(1800)).is_none());
    }

    #[test]
    fn slow_tool_gets_three_times_p90_but_never_more_than_ceiling() {
        let est = TimeoutEstimator::new();
        for d in [10, 12, 11, 40, 13] {
            est.record("blender|render", secs(d), false);
        }
        let p90 = est.get("blender|render").unwrap().percentile(90).unwrap();
        assert_eq!(p90, secs(40));
        // 3 × 40 = 120 < 静态默认 900 → 不放大，返回 None（调用方保留静态默认）
        assert!(est.suggest("blender|render", secs(900), secs(1800)).is_none());
        // 换个静态默认更小的工具：3 × 40 = 120 > 默认 10 → 放大到 120
        let suggested2 = est.suggest("blender|render", secs(10), secs(1800)).unwrap();
        assert_eq!(suggested2, secs(120));
        // 硬上限优先于分位数：p90 极大时被钳制
        let est2 = TimeoutEstimator::new();
        for d in [1000, 1001, 1002] {
            est2.record("k|default", secs(d), false);
        }
        assert_eq!(
            est2.suggest("k|default", secs(60), secs(1800)).unwrap(),
            secs(1800)
        );
    }

    #[test]
    fn timeout_streak_doubles_the_budget_and_is_capped() {
        let est = TimeoutEstimator::new();
        est.record("shell_exec|default", secs(900), true);
        assert_eq!(
            est.suggest("shell_exec|default", secs(900), secs(1800)).unwrap(),
            secs(1800),
            "一次超时应升到 2×，但被硬上限钳到 1800"
        );

        // 连续 3 次：2^3 = 8×，仍不得越过上限
        let est2 = TimeoutEstimator::new();
        for _ in 0..3 {
            est2.record("shell_exec|default", secs(100), true);
        }
        assert_eq!(
            est2.suggest("shell_exec|default", secs(100), secs(1800)).unwrap(),
            secs(800)
        );
        // 第 4、5 次不再继续翻倍（指数封顶）
        for _ in 0..2 {
            est2.record("shell_exec|default", secs(100), true);
        }
        assert_eq!(
            est2.suggest("shell_exec|default", secs(100), secs(1800)).unwrap(),
            secs(800),
            "放大指数必须封顶在 MAX_TIMEOUT_EXP"
        );
    }

    #[test]
    fn success_resets_the_timeout_streak() {
        let est = TimeoutEstimator::new();
        est.record("media|transcode", secs(600), true);
        est.record("media|transcode", secs(600), true);
        assert_eq!(est.get("media|transcode").unwrap().timeout_streak(), 2);
        est.record("media|transcode", secs(20), false);
        assert_eq!(est.get("media|transcode").unwrap().timeout_streak(), 0);
    }

    #[test]
    fn sample_buffer_is_bounded_and_keeps_recent_history() {
        let est = TimeoutEstimator::new();
        for i in 0..100u64 {
            est.record("k|default", secs(i), false);
        }
        let obs = est.get("k|default").unwrap();
        assert_eq!(obs.sample_count(), MAX_SAMPLES);
        // 最近 32 个样本是 68..99
        assert_eq!(obs.percentile(100), Some(secs(99)));
        assert_eq!(obs.percentile(1), Some(secs(68)));
        assert_eq!(obs.totals(), (100, 0));
    }

    #[test]
    fn empty_key_is_ignored() {
        let est = TimeoutEstimator::new();
        est.record("  ", secs(1), false);
        assert!(est.get("").is_none());
    }

    #[test]
    fn clear_wipes_observations() {
        let est = TimeoutEstimator::new();
        est.record("a|b", secs(1), false);
        est.clear();
        assert!(est.get("a|b").is_none());
    }
}
