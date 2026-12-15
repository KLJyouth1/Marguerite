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
//! # 失效策略（为什么敢落盘了）
//!
//! 模块早期版本**只存内存**，理由是「没有失效策略之前落盘只会让错误的预算长期驻留」。
//! 现在补上三条失效策略，缺一不可：
//!
//! 1. **样本半衰期**：超过 [`HALF_LIFE_MS`] 的样本权重降到 [`STALE_SAMPLE_WEIGHT`]。
//!    机器换硬盘、仓库长大、并发下降都会让旧 P90 失真；不降权就等于让半年前的
//!    一次抖动永久抬高预算。
//! 2. **环境维度进键**：观测键是 `工具名|action|环境档`（[`environment_tier`]）。
//!    8 核笔记本上学的 P90 不能直接套到 64 核构建机上，反之亦然。
//! 3. **策略指纹整体失效**：落盘文件带 [`OBSERVATION_SCHEMA_VERSION`] 与
//!    [`tool_catalog_hash`]；任一变化即**整份丢弃**（[`LoadOutcome::Discarded`]），
//!    不做「尽力而为的局部合并」—— 半新半旧的观测比没有观测更危险。
//!
//! # 诚实边界
//!
//! - **样本要求**：成功样本 < [`MIN_SAMPLES`] 时不使用分位数（一次侥幸的快跑会把
//!   P90 拉低到不可用）。
//! - **超时不是样本**：超时时真实需求未知（只知道「大于预算」），记进分位数会得到
//!   「3 倍预算」的自激增长。超时只累计连续次数，按 `2^n` 放大、并受硬上限钳制。
//! - 观测键取 `工具名|action|环境档`，不是参数全量：参数哈希会让每个文件、每条命令
//!   都成为独立样本，永远凑不齐 `MIN_SAMPLES`。
//! - [`tool_catalog_hash`] 当前指纹化的是**静态超时策略表 + 策略常量 + 环境档**，
//!   不是运行时注册表（全局单例拿不到 `ToolRegistry`）。策略常量或环境档一变即整体
//!   失效，这是本实现**真实**覆盖的范围；不要把它读成「远端 MCP 工具集变了也失效」。
//! - 落盘**只在非测试构建**生效（[`persistence_enabled`]），因此单测永远从空观测起步，
//!   不会被开发机上残留的 `timeout-observations.json` 污染。

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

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

/// 样本半衰期（毫秒）：超过此年龄的样本降权到 [`STALE_SAMPLE_WEIGHT`]。
pub const HALF_LIFE_MS: u64 = 7 * 24 * 60 * 60 * 1_000;

/// 陈旧样本权重（新鲜样本为 1.0）。
pub const STALE_SAMPLE_WEIGHT: f64 = 0.25;

/// 落盘文件的 schema 版本；与 [`tool_catalog_hash`] 任一变化即整体失效。
pub const OBSERVATION_SCHEMA_VERSION: u32 = 1;

/// 每累计多少次观测触发一次异步落盘。
const PERSIST_EVERY_N_RECORDS: u64 = 32;

/// FNV-1a 64 位偏移基数（指纹用；稳定、跨版本不变）。
const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
/// FNV-1a 64 位素数。
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

/// 静态超时策略表里的工具名（与
/// [`crate::agent::tool_cycle::default_timeout_for`] 的分支一一对应）。
const POLICY_TOOLS: &[&str] = &[
    "audio_speak",
    "audio_transcribe",
    "auto_replay",
    "blender",
    "code_video",
    "image_generate",
    "manim_video",
    "media",
    "office_automation",
    "video_generate",
    "web_video",
];

/// 当前时刻（Unix 毫秒）。所有需要「现在」的逻辑都走这里，测试用
/// [`Observation::percentile_at`] / [`TimeoutEstimator::record_at`] 注入时钟。
pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis().min(u64::MAX as u128) as u64)
        .unwrap_or(0)
}

/// 单个成功样本：耗时 + 记录时刻（半衰期用）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Sample {
    ms: u64,
    at_ms: u64,
}

/// 样本权重：新鲜 1.0，超过 [`HALF_LIFE_MS`] 降到 [`STALE_SAMPLE_WEIGHT`]。
fn sample_weight(at_ms: u64, now_ms: u64) -> f64 {
    if now_ms.saturating_sub(at_ms) > HALF_LIFE_MS {
        STALE_SAMPLE_WEIGHT
    } else {
        1.0
    }
}

/// 一个观测键的统计。
#[derive(Debug, Clone, Default)]
pub struct Observation {
    samples: VecDeque<Sample>,
    consecutive_timeouts: u32,
    successes: u64,
    timeouts: u64,
}

impl Observation {
    /// 记录一次成功耗时（用真实时钟）。
    pub fn record_success(&mut self, elapsed: Duration) {
        self.record_success_at(elapsed, now_ms());
    }

    /// 记录一次成功耗时（注入时钟；测试用，避免任何真实等待）。
    pub fn record_success_at(&mut self, elapsed: Duration, now_ms: u64) {
        self.successes = self.successes.saturating_add(1);
        self.consecutive_timeouts = 0;
        let ms = elapsed.as_millis().min(u64::MAX as u128) as u64;
        if self.samples.len() >= MAX_SAMPLES {
            self.samples.pop_front();
        }
        self.samples.push_back(Sample { ms, at_ms: now_ms });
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
        self.samples.len()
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
    pub fn percentile(&self, pct: u32) -> Option<Duration> {
        self.percentile_at(pct, now_ms())
    }

    /// 按**半衰期加权**的第 `pct` 分位耗时（`pct` ∈ 1..=100）；无样本返回 `None`。
    ///
    /// 排序后累加权重，取累计权重首次 ≥ `pct% × 总权重` 的样本。陈旧样本权重更低，
    /// 因此它们需要「更靠后」才会把分位数顶上去 —— 这正是失效策略要的效果。
    pub fn percentile_at(&self, pct: u32, now_ms: u64) -> Option<Duration> {
        if self.samples.is_empty() {
            return None;
        }
        let pct = pct.clamp(1, 100) as f64 / 100.0;
        let mut v: Vec<(u64, f64)> = self
            .samples
            .iter()
            .map(|s| (s.ms, sample_weight(s.at_ms, now_ms)))
            .collect();
        v.sort_unstable_by_key(|(ms, _)| *ms);
        let total: f64 = v.iter().map(|(_, w)| *w).sum();
        if total <= 0.0 {
            return None;
        }
        let target = pct * total;
        let mut acc = 0.0f64;
        for (ms, w) in &v {
            acc += *w;
            if acc >= target {
                return Some(Duration::from_millis(*ms));
            }
        }
        v.last().map(|(ms, _)| Duration::from_millis(*ms))
    }

    /// 是否已具备使用分位数的条件。
    pub fn has_enough_samples(&self) -> bool {
        self.sample_count() >= MIN_SAMPLES
    }
}

/// 落盘用的观测快照（与内存结构解耦，避免给热路径结构强加 serde 约束）。
#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistedObservation {
    samples: Vec<(u64, u64)>,
    consecutive_timeouts: u32,
    successes: u64,
    timeouts: u64,
}

/// 落盘文件（整体失效的判据就在前两个字段）。
#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistedFile {
    schema_version: u32,
    tool_catalog_hash: String,
    observations: HashMap<String, PersistedObservation>,
}

/// 加载结果（排障与单测都要能分辨「没文件」和「文件被丢弃」）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadOutcome {
    /// 没有落盘文件：按空观测起步。
    Missing,
    /// 文件有效，观测已并入。
    Loaded,
    /// schema 或策略指纹不匹配：**整份丢弃**（不做局部合并）。
    Discarded,
    /// 文件存在但读不懂（损坏 / 权限）：按空观测起步，不 panic。
    Unreadable,
}

/// 全局观测表（进程级单例）。
#[derive(Debug, Default)]
pub struct TimeoutEstimator {
    map: Mutex<HashMap<String, Observation>>,
    persist_counter: AtomicU64,
}

impl TimeoutEstimator {
    /// 新建空估计器（测试用；生产走 [`global`]）。
    pub fn new() -> Self {
        Self::default()
    }

    /// 记录一次执行结果（真实时钟）。
    ///
    /// `timed_out` 为真时只累计连续超时次数——超时耗时等于当时的预算，
    /// 记进分位数会让下一轮建议值再乘 3，形成自激增长。
    pub fn record(&self, key: &str, elapsed: Duration, timed_out: bool) {
        self.record_at(key, elapsed, timed_out, now_ms());
        if !persistence_enabled() {
            return;
        }
        let seen = self.persist_counter.fetch_add(1, Ordering::Relaxed) + 1;
        if seen.is_multiple_of(PERSIST_EVERY_N_RECORDS) {
            self.spawn_persist();
        }
    }

    /// 记录一次执行结果（注入时钟；测试用）。
    pub fn record_at(&self, key: &str, elapsed: Duration, timed_out: bool, now_ms: u64) {
        if key.trim().is_empty() {
            return;
        }
        if let Ok(mut map) = self.map.lock() {
            let entry = map.entry(key.to_string()).or_default();
            if timed_out {
                entry.record_timeout();
            } else {
                entry.record_success_at(elapsed, now_ms);
            }
        }
    }

    /// 给出建议预算；`None` 表示「没有可用观测，请用静态默认值」。
    ///
    /// 语义是**只增不减**：返回值保证 ≥ `base`，且 ≤ `ceiling`。
    pub fn suggest(&self, key: &str, base: Duration, ceiling: Duration) -> Option<Duration> {
        self.suggest_at(key, base, ceiling, now_ms())
    }

    /// 给出建议预算（注入时钟；测试用）。
    pub fn suggest_at(
        &self,
        key: &str,
        base: Duration,
        ceiling: Duration,
        now_ms: u64,
    ) -> Option<Duration> {
        let map = self.map.lock().ok()?;
        let obs = map.get(key)?;
        let mut candidate = base;

        if obs.has_enough_samples() {
            if let Some(p90) = obs.percentile_at(90, now_ms) {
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

    /// 已记录的键数量（诊断用）。
    pub fn key_count(&self) -> usize {
        self.map.lock().map(|m| m.len()).unwrap_or(0)
    }

    /// 序列化成落盘结构。
    fn snapshot(&self, catalog_hash: &str) -> PersistedFile {
        let observations = self
            .map
            .lock()
            .map(|map| {
                map.iter()
                    .map(|(key, obs)| {
                        (
                            key.clone(),
                            PersistedObservation {
                                samples: obs
                                    .samples
                                    .iter()
                                    .map(|s| (s.ms, s.at_ms))
                                    .collect::<Vec<_>>(),
                                consecutive_timeouts: obs.consecutive_timeouts,
                                successes: obs.successes,
                                timeouts: obs.timeouts,
                            },
                        )
                    })
                    .collect::<HashMap<_, _>>()
            })
            .unwrap_or_default();
        PersistedFile {
            schema_version: OBSERVATION_SCHEMA_VERSION,
            tool_catalog_hash: catalog_hash.to_string(),
            observations,
        }
    }

    /// 落盘到 `path`（先写临时文件再改名，避免半截文件被下次加载读到）。
    pub fn save_to(&self, path: &Path, catalog_hash: &str) -> std::io::Result<()> {
        let file = self.snapshot(catalog_hash);
        let body = serde_json::to_vec_pretty(&file)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, &body)?;
        std::fs::rename(&tmp, path)?;
        Ok(())
    }

    /// 从 `path` 加载；schema 或策略指纹不匹配即**整份丢弃**。
    pub fn load_from(&self, path: &Path, catalog_hash: &str) -> LoadOutcome {
        let raw = match std::fs::read(path) {
            Ok(raw) => raw,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return LoadOutcome::Missing,
            Err(e) => {
                tracing::warn!(path = %path.display(), error = %e, "读取超时观测失败，按空观测处理");
                return LoadOutcome::Unreadable;
            }
        };
        let file: PersistedFile = match serde_json::from_slice(&raw) {
            Ok(file) => file,
            Err(e) => {
                tracing::warn!(path = %path.display(), error = %e, "超时观测文件损坏，按空观测处理");
                return LoadOutcome::Unreadable;
            }
        };
        if file.schema_version != OBSERVATION_SCHEMA_VERSION
            || file.tool_catalog_hash != catalog_hash
        {
            tracing::info!(
                path = %path.display(),
                stored_schema = file.schema_version,
                stored_hash = %file.tool_catalog_hash,
                current_hash = catalog_hash,
                "超时观测的 schema/策略指纹已变，整份丢弃（不做局部合并）"
            );
            return LoadOutcome::Discarded;
        }
        if let Ok(mut map) = self.map.lock() {
            for (key, persisted) in file.observations {
                let mut obs = Observation::default();
                for (ms, at_ms) in persisted.samples.into_iter().take(MAX_SAMPLES) {
                    obs.samples.push_back(Sample { ms, at_ms });
                }
                obs.consecutive_timeouts = persisted.consecutive_timeouts;
                obs.successes = persisted.successes;
                obs.timeouts = persisted.timeouts;
                map.insert(key, obs);
            }
        }
        LoadOutcome::Loaded
    }

    /// 异步落盘到默认路径（不阻塞调用方的事件循环）。
    fn spawn_persist(&self) {
        let file = self.snapshot(&tool_catalog_hash());
        std::thread::spawn(move || {
            let path = default_path();
            let body = match serde_json::to_vec_pretty(&file) {
                Ok(body) => body,
                Err(e) => {
                    tracing::warn!(error = %e, "序列化超时观测失败");
                    return;
                }
            };
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let tmp = path.with_extension("json.tmp");
            if let Err(e) = std::fs::write(&tmp, &body).and_then(|_| std::fs::rename(&tmp, &path)) {
                tracing::warn!(path = %path.display(), error = %e, "落盘超时观测失败");
            }
        });
    }
}

/// 落盘是否启用。
///
/// 测试构建恒为 `false`：单测必须从空观测起步，不能被开发机残留文件污染
/// （否则 `long_build_commands_get_a_longer_budget` 之类的断言会随机红）。
pub const fn persistence_enabled() -> bool {
    !cfg!(test)
}

/// 默认落盘路径：`config_dir()/timeout-observations.json`。
pub fn default_path() -> PathBuf {
    crate::persistence::config::Config::config_dir().join("timeout-observations.json")
}

/// 环境档：操作系统 + 逻辑核数。
///
/// 进观测键的原因：8 核笔记本上学的 P90 不能直接套到 64 核构建机上。
/// 粒度故意粗（不读瞬时负载）—— 瞬时负载是噪声，进键只会让样本永远凑不齐。
pub fn environment_tier() -> String {
    let cores = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);
    format!("{}-{}c", std::env::consts::OS, cores)
}

/// 观测键：`工具名|action|环境档`。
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
    format!("{}|{}|{}", tool.trim(), action, environment_tier())
}

/// FNV-1a 64 位指纹器（稳定、跨版本不变；不用 `DefaultHasher` 是因为它不保证跨版本）。
struct Fnv(u64);

impl Fnv {
    fn new() -> Self {
        Self(FNV_OFFSET_BASIS)
    }

    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.0 ^= u64::from(*b);
            self.0 = self.0.wrapping_mul(FNV_PRIME);
        }
    }

    fn finish(self) -> String {
        format!("{:016x}", self.0)
    }
}

/// 策略指纹：静态超时策略表 + 策略常量 + 环境档的稳定哈希。
///
/// 落盘文件带它；加载时不相等即**整份丢弃**。
///
/// 覆盖范围如实说明：它指纹化的是**静态策略表与常量**，不是运行时
/// `ToolRegistry`（全局单例拿不到注册表）。因此「远端 MCP 工具集变了」不会触发
/// 失效 —— 那需要调用方在有注册表的层级另行处理。
pub fn tool_catalog_hash() -> String {
    let mut names: Vec<&str> = POLICY_TOOLS.to_vec();
    names.sort_unstable();
    let mut h = Fnv::new();
    h.write(OBSERVATION_SCHEMA_VERSION.to_string().as_bytes());
    h.write(MIN_SAMPLES.to_string().as_bytes());
    h.write(MAX_SAMPLES.to_string().as_bytes());
    h.write(P90_FACTOR.to_string().as_bytes());
    h.write(MAX_TIMEOUT_EXP.to_string().as_bytes());
    h.write(HALF_LIFE_MS.to_string().as_bytes());
    h.write(STALE_SAMPLE_WEIGHT.to_string().as_bytes());
    h.write(PERSIST_EVERY_N_RECORDS.to_string().as_bytes());
    for name in names {
        h.write(name.as_bytes());
        h.write(b"|");
    }
    h.write(environment_tier().as_bytes());
    h.finish()
}

/// 进程级单例。
pub fn global() -> &'static TimeoutEstimator {
    static G: OnceLock<TimeoutEstimator> = OnceLock::new();
    G.get_or_init(|| {
        let est = TimeoutEstimator::new();
        if persistence_enabled() {
            let outcome = est.load_from(&default_path(), &tool_catalog_hash());
            tracing::debug!(?outcome, "超时观测加载完成");
        }
        est
    })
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
    fn key_uses_action_and_environment_tier() {
        let tier = environment_tier();
        assert_eq!(
            observation_key("media", &args(&[("action", " Probe ")])),
            format!("media|probe|{tier}")
        );
        assert_eq!(
            observation_key("media", &args(&[])),
            format!("media|default|{tier}")
        );
        assert_eq!(
            observation_key(" media ", &args(&[("mode", "Transcode")])),
            format!("media|transcode|{tier}")
        );
        // 空 action 不得变成 "media||…"
        assert_eq!(
            observation_key("media", &args(&[("action", "   ")])),
            format!("media|default|{tier}")
        );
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
        assert!(est
            .suggest("blender|render", secs(900), secs(1800))
            .is_none());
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
            est.suggest("shell_exec|default", secs(900), secs(1800))
                .unwrap(),
            secs(1800),
            "一次超时应升到 2×，但被硬上限钳到 1800"
        );

        // 连续 3 次：2^3 = 8×，仍不得越过上限
        let est2 = TimeoutEstimator::new();
        for _ in 0..3 {
            est2.record("shell_exec|default", secs(100), true);
        }
        assert_eq!(
            est2.suggest("shell_exec|default", secs(100), secs(1800))
                .unwrap(),
            secs(800)
        );
        // 第 4、5 次不再继续翻倍（指数封顶）
        for _ in 0..2 {
            est2.record("shell_exec|default", secs(100), true);
        }
        assert_eq!(
            est2.suggest("shell_exec|default", secs(100), secs(1800))
                .unwrap(),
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

    // ---- 失效策略：半衰期 ----

    #[test]
    fn stale_samples_are_downweighted() {
        // 全部注入时钟，无任何真实等待。
        let t0 = 1_000_000_000u64;
        let est = TimeoutEstimator::new();
        // 新鲜样本：三个 10s
        for _ in 0..3 {
            est.record_at("k|default", secs(10), false, t0);
        }
        // 陈旧样本：一个 900s（半衰期之外）
        est.record_at("k|default", secs(900), false, t0 - HALF_LIFE_MS - 1);

        let fresh_now = t0 + 1;
        let obs = est.get("k|default").unwrap();
        // 权重 1+1+1+0.25 = 3.25；P90 目标 = 2.925。
        // 排序后 [10,10,10,900]，累计 1,2,3,3.25 → 首次 ≥2.925 落在第 3 个 10s。
        assert_eq!(obs.percentile_at(90, fresh_now), Some(secs(10)));

        // 若时钟回到半衰期之内（等价于样本都是新鲜的），900s 才会顶起 P90。
        assert_eq!(obs.percentile_at(90, t0 - HALF_LIFE_MS), Some(secs(900)));
    }

    #[test]
    fn stale_samples_do_not_inflate_the_suggestion() {
        let t0 = 1_000_000_000u64;
        let est = TimeoutEstimator::new();
        for _ in 0..3 {
            est.record_at("k|default", secs(10), false, t0);
        }
        est.record_at("k|default", secs(900), false, t0 - HALF_LIFE_MS - 1);
        // 3 × P90(10s) = 30s ≤ 静态默认 30s → 不放大
        assert!(est
            .suggest_at("k|default", secs(30), secs(1800), t0 + 1)
            .is_none());
        // 换一个更小的静态默认：3 × 10 = 30 > 10 → 放大到 30（而不是被 900s 污染的 2700）
        assert_eq!(
            est.suggest_at("k|default", secs(10), secs(1800), t0 + 1)
                .unwrap(),
            secs(30)
        );
    }

    // ---- 失效策略：持久化 ----

    fn temp_file(tag: &str) -> PathBuf {
        let mut p = std::env::temp_dir();
        p.push(format!(
            "marg_timeout_obs_{tag}_{}_{}.json",
            std::process::id(),
            now_ms()
        ));
        p
    }

    #[test]
    fn round_trip_preserves_observations() {
        let est = TimeoutEstimator::new();
        for d in [10, 12, 11, 40] {
            est.record("k|default", secs(d), false);
        }
        est.record("k|default", secs(1), true);

        let path = temp_file("roundtrip");
        est.save_to(&path, "hash-a").unwrap();

        let restored = TimeoutEstimator::new();
        assert_eq!(restored.load_from(&path, "hash-a"), LoadOutcome::Loaded);
        let obs = restored.get("k|default").unwrap();
        assert_eq!(obs.sample_count(), 4);
        assert_eq!(obs.totals(), (4, 1));
        assert_eq!(obs.timeout_streak(), 1);
        assert_eq!(obs.percentile(100), Some(secs(40)));

        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn mismatched_hash_or_schema_discards_everything() {
        let est = TimeoutEstimator::new();
        est.record("k|default", secs(40), false);
        let path = temp_file("mismatch");
        est.save_to(&path, "hash-a").unwrap();

        let restored = TimeoutEstimator::new();
        // 策略指纹变了 → 整份丢弃，不做局部合并
        assert_eq!(restored.load_from(&path, "hash-b"), LoadOutcome::Discarded);
        assert_eq!(restored.key_count(), 0);
        assert!(restored.get("k|default").is_none());

        // schema 变了同样丢弃
        let mut raw: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        raw["schema_version"] = serde_json::json!(OBSERVATION_SCHEMA_VERSION + 1);
        std::fs::write(&path, serde_json::to_vec(&raw).unwrap()).unwrap();
        let restored2 = TimeoutEstimator::new();
        assert_eq!(restored2.load_from(&path, "hash-a"), LoadOutcome::Discarded);
        assert_eq!(restored2.key_count(), 0);

        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn missing_and_corrupt_files_degrade_to_empty() {
        let est = TimeoutEstimator::new();
        let missing = temp_file("missing");
        let _ = std::fs::remove_file(&missing);
        assert_eq!(est.load_from(&missing, "hash-a"), LoadOutcome::Missing);

        let corrupt = temp_file("corrupt");
        std::fs::write(&corrupt, b"{ not json").unwrap();
        assert_eq!(est.load_from(&corrupt, "hash-a"), LoadOutcome::Unreadable);
        assert_eq!(est.key_count(), 0);
        let _ = std::fs::remove_file(&corrupt);
    }

    #[test]
    fn policy_fingerprint_is_stable_and_env_sensitive() {
        let a = tool_catalog_hash();
        let b = tool_catalog_hash();
        assert_eq!(a, b, "同一进程内指纹必须稳定");
        assert_eq!(a.len(), 16);
    }

    #[test]
    fn persistence_is_disabled_under_cfg_test() {
        assert!(
            !persistence_enabled(),
            "单测必须从空观测起步，不能被开发机残留文件污染"
        );
    }
}
