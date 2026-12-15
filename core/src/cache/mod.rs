//! KV-Cache 极简工程实践：客户端前缀/语义缓存与命中率计量。
//!
//! 设计原则（源自 KV Cache 研究，详见 `deliverables/KV-CACHE-OPTIMIZATION-BLUEPRINT.md`）：
//!
//! 1. **缓存不变前缀**。系统提示 / 人设 / 静态知识库是请求中稳定的部分，应作为缓存键的
//!    前缀；时间戳、会话 id、动态采样等易变数据必须放在后缀，否则前缀永远不命中。
//! 2. **精确匹配优先**。先走 hash 精确命中（诚实、零假阳性）；语义层作为可选增强，不喧宾夺主。
//! 3. **命中率可观测**。没有 hit-rate 指标的缓存是黑箱——本模块内置 [`CacheStats`]，
//!    并把"省下的 prompt token"如实计入用量台账，绝不虚报节省。
//!
//! 本模块零外部依赖（仅 `std`），可直接被 `model::llm` 与上层调度复用。

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

/// 缓存能力表（§⑤.2）：资格门槛/TTL/倍率查表，禁模型名硬编码门控。
pub mod capability;
pub mod hitcache;
#[cfg(test)]
mod liveness_tests;
/// 命中率对账（§⑤.3）：残差 0 恒等式 + miss 三分类 + 净节省 + 健康档。
pub mod reconcile;
pub mod selfcheck;
pub mod semantic;

/// 进程级多层语义缓存接驳位（Task #5）。
///
/// 设计要点：本进程把 `MultiTierCache` 的 Tier 0 绑定到调用方共享的 `Arc<PrefixCache>`
/// （网关路径即 `gateway_prefix_cache()`），使三层缓存与既有精确缓存**同源同对象**：
/// - 精确命中由共享 `PrefixCache` 统一计量（不重复计数）；
/// - `model::llm` 在精确未命中后，用 [`semantic::TierPolicy`] 逐层短路补命中；
/// - 落盘由 `install_semantic_layer` 的调用方负责（避免双写）。
///
/// 默认开启 Tier 1（规范化精确，假阳性极低）；Tier 2（语义近似）默认关闭，需显式
/// `with_semantic_enabled(true)`，呼应 CHANGELOG「100% 缓存命中率」但**绝不冒充**——
/// 命中率由 [`semantic::MultiTierStats`] 诚实统计，UI 如实展示三层来源。
static SEMANTIC_LAYER: OnceLock<Arc<semantic::MultiTierCache>> = OnceLock::new();

/// 安装进程级多层语义缓存（网关冷启动时调用一次）。`exact` 为共享精确缓存（如网关前缀缓存），
/// 可选 `restore_path` 用于从磁盘恢复 Tier 1/2（不覆盖共享的 Tier 0）。已安装则幂等返回既有实例。
///
/// 嵌入器走 [`semantic::ProviderEmbedder`]：真实后端由 `EmbeddingProvider::configure`
/// （读 `config.embeddings.backend`）在启动时定好，故 `backend=model` + `real-embed` 时
/// 语义层**真的**用真实模型向量；默认仍是零依赖本地后端，行为不变。
/// （此前这里写死 `LocalNgramEmbedder`，于是配置了真实嵌入后端也不会被语义缓存使用。）
///
/// Tier 2（语义近似）按 `MARGUERITE_SEMANTIC_CACHE=on` **显式选入**：不设时保持
/// 「精确 + 规范化精确」的零近似假阳性契约不变。
pub fn install_semantic_layer(
    exact: Arc<PrefixCache>,
    restore_path: Option<&std::path::Path>,
) -> &'static Arc<semantic::MultiTierCache> {
    SEMANTIC_LAYER.get_or_init(|| {
        let layer = match restore_path {
            Some(p) => semantic::MultiTierCache::open_with_shared_exact(
                p,
                exact,
                Box::new(semantic::ProviderEmbedder::new()),
                0.92,
            ),
            None => semantic::MultiTierCache::with_shared_exact(
                exact,
                1024,
                Box::new(semantic::ProviderEmbedder::new()),
                0.92,
            ),
        };
        let layer = layer.with_semantic_enabled(semantic::tier2_opted_in_from_env());
        Arc::new(layer)
    })
}

/// 取进程级多层语义缓存（未安装返回 `None`）。`model::llm` 据此判断是否接驳三层缓存。
#[must_use]
pub fn semantic_layer() -> Option<&'static Arc<semantic::MultiTierCache>> {
    SEMANTIC_LAYER.get()
}

/// 生产路径的进程级默认精确缓存（惰性单例），也是 `cache.status` 观测聚合所读的句柄。
///
/// 与 `default_prefix_cache()` 分离的原因：`cargo test` 在同一进程内并行跑上千个用例，
/// 若测试也共享同一份缓存，用例之间会互相污染——例如某用例写入的响应被另一用例命中，
/// 使后者「网络失败必须报错」的断言失效（已实测复现）。因此测试构建下
/// `default_prefix_cache()` 保持「每次新建」的历史隔离语义，而本函数始终编译：
/// 生产路径用它实现跨轮共享，观测端点用它聚合进程级真实指标，单测可直接验证它。
pub(crate) fn process_prefix_cache() -> Arc<PrefixCache> {
    static CACHE: OnceLock<Arc<PrefixCache>> = OnceLock::new();
    CACHE
        .get_or_init(|| Arc::new(PrefixCache::new(2048)))
        .clone()
}

/// 进程级**默认精确前缀缓存**：网关路径已安装语义层时，直接复用其 Tier 0（即
/// `install_semantic_layer` 传入的共享缓存）；未安装（CLI / TUI）时退化为
/// **进程级单例**——否则 `ModelRouter::new` 每次拿到新实例，各组件各自持有独立缓存表，
/// 键虽稳定、跨轮查找却落在不同表里，Tier 0 命中率恒为 0。
///
/// 存在的意义（M2 降耗根因之一）：`ModelRouter::new` 此前无条件
/// `Arc::new(PrefixCache::new(2048))`，而 `AgentRuntime` 等组件正是走这条构造路径，
/// 于是它们各自持有**独立**缓存实例，跨轮重复请求永不命中。经此函数收敛后，同一进程内
/// 所有默认构造的 Router 与网关共享同一份缓存，跨轮重复请求方可命中。
///
/// 测试构建下刻意**不共享**：并行用例需要隔离（见 [`process_prefix_cache`]）。
#[must_use]
pub fn default_prefix_cache() -> Arc<PrefixCache> {
    if let Some(layer) = SEMANTIC_LAYER.get() {
        return layer.exact_arc().clone();
    }
    if cfg!(test) {
        return Arc::new(PrefixCache::new(2048));
    }
    process_prefix_cache()
}

/// FNV-1a 64 位哈希：快、无依赖、足够做缓存键（精确命中不需要密码学强度）。
pub fn hash_text(s: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// `prefix_seen` 集合上限：防止「每个不同稳定前缀一条」无界增长（并随 `PersistedCache` 落盘膨胀）。
///
/// 采用最简单的安全策略：超限时驱逐任意一条（`HashSet` 无序）。被驱逐的前缀下次会被当作
/// 「新前缀」（不计复用），**绝不产生假阳性复用**——指标只会短暂少算，不会虚报命中。
const MAX_PREFIX_SEEN: usize = 4096;

/// 缓存可观测性：命中率与"省下 token"比例，没有它缓存就是黑箱。
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct CacheStats {
    /// 总查询次数（命中 + 未命中）
    pub lookups: u64,
    /// 精确命中次数
    pub hits: u64,
    /// 未命中次数
    pub misses: u64,
    /// 已被缓存的 prompt token 总量（写入侧）
    pub stored_prompt_tokens: u64,
    /// 命中缓存而省下的 prompt token 总量（读取侧）
    pub saved_prompt_tokens: u64,
    /// 稳定前缀（KV-cache 不变前缀）被复用次数（服务端 KV 块复用，非客户端命中）
    pub prefix_hits: u64,
    /// 稳定前缀复用而省下的 prompt token 总量（服务端不重复预填充的那部分）
    pub prefix_saved_tokens: u64,
    /// 服务端前缀缓存命中 token（DeepSeek `prompt_cache_hit_tokens` 归一）——诚实计量，不虚报
    pub server_cache_read_tokens: u64,
    /// 服务端前缀缓存写入 token（首次为该前缀建立缓存）
    pub server_cache_creation_tokens: u64,
}

impl CacheStats {
    /// 记录一次命中（saved = 该请求原本的 prompt token 数）
    pub fn hit(&mut self, saved_prompt_tokens: u32) {
        self.lookups += 1;
        self.hits += 1;
        self.saved_prompt_tokens += saved_prompt_tokens as u64;
    }

    /// 记录一次未命中（仅计数；stored 在 put 时累加）
    pub fn miss(&mut self) {
        self.lookups += 1;
        self.misses += 1;
    }

    /// 记录一次稳定前缀复用（KV-cache 原则 P1：不变前缀的 KV 块在服务端被复用，
    /// 无需重新预填充）。`saved_prefix_tokens` 为该前缀的 token 数（客户端如实计量，不虚报命中）。
    pub fn record_prefix_reuse(&mut self, saved_prefix_tokens: u32) {
        self.prefix_hits += 1;
        self.prefix_saved_tokens += saved_prefix_tokens as u64;
    }

    /// 记录一次服务端前缀缓存命中/写入（诚实计量：仅当 DeepSeek 真实返回 cache 字段时调用）。
    pub fn record_server_cache(&mut self, read_tokens: u32, creation_tokens: u32) {
        self.server_cache_read_tokens += read_tokens as u64;
        self.server_cache_creation_tokens += creation_tokens as u64;
    }

    /// 服务端前缀缓存命中率 ∈ [0, 1]：命中 token / (命中 + 写入) token。
    /// 反映 DeepSeek 原生 prompt caching 的真实复用程度（不是客户端精确缓存）。
    pub fn server_cache_hit_rate(&self) -> f64 {
        let total = self.server_cache_read_tokens + self.server_cache_creation_tokens;
        if total == 0 {
            0.0
        } else {
            self.server_cache_read_tokens as f64 / total as f64
        }
    }

    /// 命中率 ∈ [0, 1]
    pub fn hit_rate(&self) -> f64 {
        if self.lookups == 0 {
            0.0
        } else {
            self.hits as f64 / self.lookups as f64
        }
    }

    /// 复用率：被命中复用的 token 占（写入 + 复用）总量的比例 ∈ [0, 1]
    pub fn reuse_ratio(&self) -> f64 {
        let total = self.stored_prompt_tokens + self.saved_prompt_tokens;
        if total == 0 {
            0.0
        } else {
            self.saved_prompt_tokens as f64 / total as f64
        }
    }
}

/// 单条缓存条目
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CacheEntry {
    pub content: String,
    pub prompt_tokens: u32,
    pub completion_tokens: u32,
    pub last_used_ms: u64,
}

/// 落盘载荷（W-7b）：仅持久化可恢复的部分（条目 + 已观测的稳定前缀集合），
/// 统计字段在加载时按已存条目重新累加，避免重复计数。
#[derive(Serialize, Deserialize)]
pub(crate) struct PersistedCache {
    map: HashMap<u64, CacheEntry>,
    prefix_seen: std::collections::HashSet<u64>,
    /// A3：与条目**同源同文件**落盘的累计统计（lookups/hits/…）。
    /// 缺失（旧文件）时按已存条目重算 `stored_prompt_tokens`，其余归零。
    #[serde(default)]
    stats: CacheStats,
}

impl PersistedCache {
    /// 空载荷：共享 `exact` 层由外部负责落盘时，避免重复写入与双写漂移。
    fn empty() -> Self {
        Self {
            map: HashMap::new(),
            prefix_seen: std::collections::HashSet::new(),
            stats: CacheStats::default(),
        }
    }
}

#[derive(Debug)]
struct Inner {
    map: HashMap<u64, CacheEntry>,
    stats: CacheStats,
    /// 已观察到的稳定前缀哈希集合（KV-cache 不变前缀复用观测，用于命中率可观测）
    prefix_seen: std::collections::HashSet<u64>,
}

fn evict_lru(map: &mut HashMap<u64, CacheEntry>, capacity: usize) {
    while map.len() > capacity {
        let Some(evict) = map
            .iter()
            .min_by_key(|(_, value)| value.last_used_ms)
            .map(|(key, _)| *key)
        else {
            break;
        };
        map.remove(&evict);
    }
}

fn bound_prefix_seen(inner: &mut Inner) {
    while inner.prefix_seen.len() > MAX_PREFIX_SEEN {
        let Some(victim) = inner.prefix_seen.iter().next().copied() else {
            break;
        };
        inner.prefix_seen.remove(&victim);
    }
}

/// 客户端前缀缓存：精确哈希命中 + LRU 驱逐 + 内置命中率计量。
///
/// 线程安全（`Mutex` 包裹），可包进 `Arc` 在异步任务间共享。
#[derive(Debug)]
pub struct PrefixCache {
    inner: Mutex<Inner>,
    capacity: usize,
    /// 自上次落盘以来是否有写入（put / absorb 置位；save/save_if_dirty 清除）。
    /// 供网关「每轮后按需落盘」——无写入零 IO，跨轮/跨重启缓存不丢。
    dirty: AtomicBool,
}

impl PrefixCache {
    pub fn new(capacity: usize) -> Self {
        Self {
            inner: Mutex::new(Inner {
                map: HashMap::new(),
                stats: CacheStats::default(),
                prefix_seen: std::collections::HashSet::new(),
            }),
            capacity: capacity.max(1),
            dirty: AtomicBool::new(false),
        }
    }

    /// 清空所有缓存条目和统计（仅供测试隔离使用）。
    #[cfg(test)]
    pub fn clear(&self) {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.map.clear();
        g.stats = CacheStats::default();
        g.prefix_seen.clear();
    }

    /// 精确命中查询；命中则更新 LRU 时间戳并计入 stats，否则计入一次 miss。
    pub fn get(&self, key: u64) -> Option<CacheEntry> {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let now = now_ms();
        let result = match g.map.get_mut(&key) {
            Some(entry) => {
                // 必须写回 map 中的原条目；只改克隆体会让真正热点仍按旧时间被驱逐。
                entry.last_used_ms = now;
                let prompt_tokens = entry.prompt_tokens;
                let hit = entry.clone();
                g.stats.hit(prompt_tokens);
                Some(hit)
            }
            None => {
                g.stats.miss();
                None
            }
        };
        drop(g);
        // A3：统计变化也要落盘（否则重启后 lookups/hits 归零）。
        self.dirty.store(true, Ordering::Relaxed);
        result
    }

    /// 写入缓存；累加 stored token；超出容量时驱逐最久未用条目（LRU）。
    pub fn put(&self, key: u64, entry: CacheEntry) {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.stats.stored_prompt_tokens += entry.prompt_tokens as u64;
        g.map.insert(key, entry);
        evict_lru(&mut g.map, self.capacity);
        drop(g);
        self.dirty.store(true, Ordering::Relaxed);
    }

    /// 观测一次稳定前缀：若该前缀首次出现返回 false 并记录；若已出现过返回 true 并计入前缀复用。
    ///
    /// 这是 KV-Cache 原则 P1 的客户端观测：相同稳定前缀的请求会让服务端复用已计算的 KV 块
    /// （prompt caching），无需重新预填充。`prefix_tokens` 为该前缀 token 数，如实计入
    /// `CacheStats.prefix_saved_tokens`，不冒充为「客户端命中」（那需要逐字节一致的全请求）。
    ///
    /// **空前缀（`prefix_tokens == 0`）一律不计复用**：所有没有稳定前缀的请求哈希都相同
    /// （空串的哈希），若照常计数，「复用次数」会一路增长而「省下 token」恒为 0 ——
    /// 真机页脚就出现过「省前缀 token 0（复用 8 次）」这种自相矛盾的读数。没有字节被复用，
    /// 就没有节省可记。
    pub fn note_prefix(&self, hash: u64, prefix_tokens: u32) -> bool {
        if prefix_tokens == 0 {
            return false;
        }
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let reused = if g.prefix_seen.contains(&hash) {
            g.stats.record_prefix_reuse(prefix_tokens);
            true
        } else {
            g.prefix_seen.insert(hash);
            // 有界：超过上限时驱逐任意一条（HashSet 无序）。驱逐只会让该前缀下次被当作
            // 「新前缀」，不计复用——绝不产生假阳性复用（见 MAX_PREFIX_SEEN 文档）。
            bound_prefix_seen(&mut g);
            false
        };
        drop(g);
        // A3：前缀复用计数同样要落盘。
        self.dirty.store(true, Ordering::Relaxed);
        reused
    }

    /// 记录一次服务端前缀缓存命中/写入（诚实计量：仅当 DeepSeek 真实返回 cache 字段时调用）。
    pub fn record_server_cache(&self, read_tokens: u32, creation_tokens: u32) {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.stats.record_server_cache(read_tokens, creation_tokens);
    }

    pub fn stats(&self) -> CacheStats {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).stats
    }

    pub fn len(&self) -> usize {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .map
            .len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// 从磁盘加载冷上下文缓存（W-7b）：读取 JSON 文件并恢复条目与已观测稳定前缀集合。
    ///
    /// 加载失败（文件不存在 / 解析错误 / 磁盘只读）时**静默回退为空缓存**，不致命——
    /// 技能执行等调用方不应因落盘问题而崩溃。容量取 `max(256, 已加载条目数)`，
    /// 避免刚加载的冷上下文立即被 LRU 驱逐。
    pub fn open(path: &Path) -> Self {
        let mut cache = Self::new(256);
        if let Ok(data) = std::fs::read(path) {
            if let Ok(p) = serde_json::from_slice::<PersistedCache>(&data) {
                let mut g = cache.inner.lock().unwrap_or_else(|e| e.into_inner());
                // A3：优先恢复落盘统计（lookups/hits 不随重启归零）；旧文件无 stats
                // 字段时（serde default 全零）按已存条目重算 stored 口径，不虚报历史。
                g.stats = p.stats;
                if g.stats.stored_prompt_tokens == 0 {
                    for e in p.map.values() {
                        g.stats.stored_prompt_tokens += e.prompt_tokens as u64;
                    }
                }
                g.map = p.map;
                g.prefix_seen = p.prefix_seen;
                cache.capacity = cache.capacity.max(g.map.len());
                drop(g);
                // open 恢复的是「已落盘」内容：不置脏（与 save_if_dirty 语义自洽）
                cache.dirty.store(false, Ordering::Relaxed);
            }
        }
        cache
    }

    /// 把磁盘上的冷上下文**并入**当前缓存（条目按 key 去重合并 + 已观测前缀集合并），
    /// 合并后置脏标记。文件缺失/损坏静默忽略（对齐 [`PrefixCache::open`] 的回退语义）。
    ///
    /// 供已构造的共享缓存（如网关级缓存）吸收历史落盘内容——跨进程重启后的
    /// 可重复请求无需重新预填充即可命中。
    pub fn absorb(&self, path: &Path) {
        let cold = Self::open(path);
        let mut merged_any = false;
        {
            let cold_g = cold.inner.lock().unwrap_or_else(|e| e.into_inner());
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            for (k, v) in cold_g.map.iter() {
                if !g.map.contains_key(k) {
                    g.stats.stored_prompt_tokens += v.prompt_tokens as u64;
                    g.map.insert(*k, v.clone());
                    merged_any = true;
                }
            }
            for h in cold_g.prefix_seen.iter() {
                if g.prefix_seen.insert(*h) {
                    merged_any = true;
                }
            }
            // 冷数据并入与 put 走同一容量纪律，不能恢复成无界 map / prefix_seen。
            evict_lru(&mut g.map, self.capacity);
            bound_prefix_seen(&mut g);
        }
        if merged_any {
            self.dirty.store(true, Ordering::Relaxed);
        }
    }

    /// 是否含未落盘写入（put / absorb 后为 true，save/save_if_dirty 成功后为 false）。
    pub fn is_dirty(&self) -> bool {
        self.dirty.load(Ordering::Relaxed)
    }

    /// 有未落盘写入时才原子落盘（临时文件 + rename）并清脏标记；无写入零 IO。
    /// 返回是否实际发生了落盘。
    pub fn save_if_dirty(&self, path: &Path) -> std::io::Result<bool> {
        if !self.dirty.load(Ordering::Relaxed) {
            return Ok(false);
        }
        self.save(path)?;
        self.dirty.store(false, Ordering::Relaxed);
        Ok(true)
    }

    /// 落盘冷上下文缓存（W-7b）：原子写（临时文件 + rename），使跨进程重启可复用。
    ///
    /// 失败返回 `io::Error`（由调用方决定是否忽略，如 `SkillEngine` 静默忽略）。
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let p = PersistedCache {
            map: g.map.clone(),
            prefix_seen: g.prefix_seen.clone(),
            stats: g.stats,
        };
        let data = serde_json::to_vec(&p)?;
        drop(g);
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, &data)?;
        std::fs::rename(&tmp, path)?;
        Ok(())
    }

    /// 导出当前落盘载荷（供 `MultiTierCache` 组合持久化复用）。
    pub(crate) fn snapshot(&self) -> PersistedCache {
        let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        PersistedCache {
            map: g.map.clone(),
            prefix_seen: g.prefix_seen.clone(),
            stats: g.stats,
        }
    }

    /// 由落盘载荷重建（容量取 `max(capacity, 已加载条目数)`）。
    pub(crate) fn from_snapshot(p: PersistedCache, capacity: usize) -> Self {
        let cap = capacity.max(p.map.len());
        let mut stats = p.stats;
        if stats.stored_prompt_tokens == 0 {
            stats.stored_prompt_tokens =
                p.map.values().map(|entry| entry.prompt_tokens as u64).sum();
        }
        Self {
            inner: Mutex::new(Inner {
                map: p.map,
                stats,
                prefix_seen: p.prefix_seen,
            }),
            capacity: cap.max(1),
            dirty: AtomicBool::new(false),
        }
    }
}

/// 当前毫秒时间戳（供 LRU 使用）
pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// 进程级前缀缓存追踪器（DeepSeek `prompt_cache_hit_tokens` 归一后统一上报）。
///
/// 设计要点（呼应 GUI_Agent `PrefixCacheTracker` 思路，纯 Rust 零依赖落地）：
/// - 服务端前缀缓存命中/写入 token 累积为进程级可观测指标；无需把 `PrefixCache` 实例
///   穿透到每一个 LLM 调用点（`model::llm` 现状即无该实例，归一 usage 后调用
///   [`report_prefix_cache_usage`] 即可）。
/// - [`PrefixCacheTracker::observe_stable_prefix`] 提供「稳定前缀漂移守卫」：压缩器/序列化层
///   在发出「应被服务端缓存的不变前缀」时登记其规范指纹，后续调用校验字节一致——
///   直接封堵「非规范重序列化」这一头号缓存杀手（四点缓存失效模式之二：工具结果
///   重序列化致字节漂移，前缀永不命中）。与 W-4 `ToolCompressor` 的逐字节确定性相辅相成。
/// - [`PrefixCacheTracker::observe_stable_prefix_scoped`]（W5.3）按 **scope** 分域登记：
///   `agent.stable_half` / `compress.tool_results` 各自独立指纹与漂移计数，
///   让「漂移发生在哪一层」可归因（`cache.status` 的 `stable_prefix_drift_by_scope`）。
///   旧的单 scope API 保留为 `scope = "default"` 的包装。
///
/// `Debug` 是给持有它的 `AgentRuntime`（本身 `#[derive(Debug)]`）与单测断言用的：
/// 它只打印 scope 计数，不含任何凭据。
#[derive(Debug)]
pub struct PrefixCacheTracker {
    inner: Mutex<PrefixCacheTrackerInner>,
}

/// 单个 scope 的稳定前缀状态（指纹 + 漂移计数各自独立）。
#[derive(Debug, Clone, Copy, Default)]
struct ScopedPrefixState {
    /// 该 scope 最近一次登记的规范指纹；`None` 表示该 scope 尚未登记过。
    fingerprint: Option<u64>,
    /// 该 scope 的漂移次数（同一 scope 两次指纹不同 = +1）。
    drift: u64,
}

#[derive(Debug, Default)]
struct PrefixCacheTrackerInner {
    /// 上报次数（LLM 调用次数）
    calls: u64,
    /// 累计**归一后**的总输入 token（Anthropic = input + read + creation；
    /// OpenAI/DeepSeek = prompt_tokens，其中 cached 是子集）。
    total_input_tokens: u64,
    /// 累计服务端前缀缓存命中 token（DeepSeek `prompt_cache_hit_tokens` 归一）
    cache_read_total: u64,
    /// 累计服务端前缀缓存写入 token（首次为该前缀建立 KV 缓存）
    cache_creation_total: u64,
    /// 达到 provider 最小可缓存长度的请求数（`request_hit_rate` 的分母）
    eligible_requests: u64,
    /// 合格请求中至少命中一次的请求数（分母是 `eligible_requests`）
    hit_requests: u64,
    /// scope → 稳定前缀状态（W5.3：各 scope 独立指纹与漂移计数）。
    stable_prefix_by_scope: BTreeMap<String, ScopedPrefixState>,
    /// §⑤.3 对账台账：逐笔把未命中分进「新增 / 压缩重付 / TTL·改写重付」三桶。
    ledger: reconcile::ReconcileLedger,
    /// 待认领的压缩重付预告（压缩折叠改了应缓存前缀 → 下一轮必然重付）。
    pending_compaction_repay: u64,
    /// 待认领的改写/TTL 重付预告（scope 漂移但不是压缩层）。
    pending_rewrite_repay: u64,
    /// 最近一次登记的**累计**冻结前缀长度（静态段 + 工具声明）。0 = 尚未登记。
    ///
    /// 这是 §⑤.2「冻结前缀 ≥ 门槛」读数的来源，也是没有 provider creation 时
    /// 推断重付量的唯一依据；`PrefixCache::note_prefix` 在真实请求路径上登记它。
    frozen_prefix_tokens: u64,
    /// 最近一次上报取到的能力行（净节省倍率与健康档的来源）。
    capability: Option<capability::CacheCapability>,
    /// 上一轮的缓存读读数（判「命中骤降 = 塌缩候选」；没有事件佐证时不能算 bug）。
    last_cache_read: u64,
    /// 上一轮上报时间（ms），用于 TTL 档选择与节奏说明。
    last_report_ms: u64,
}

impl PrefixCacheTracker {
    /// 构造独立实例（单测用）；生产路径用 [`prefix_cache_tracker`] 获取进程级单例。
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(PrefixCacheTrackerInner::default()),
        }
    }

    /// 上报一次 LLM 调用的前缀缓存用量（兼容签名）。
    ///
    /// - `total_input_tokens`：**归一后**的总输入（Anthropic 需把 input/read/creation 相加，
    ///   见 [`total_input_tokens`]）；分母错了后面所有百分比都是错的。
    /// - `cache_read` / `cache_creation`：服务端命中 / 写入 token。
    /// - `min_cache_tokens`：provider 的最小可缓存前缀长度；达到才计入 `eligible_requests`。
    ///
    /// 新代码请改用 [`Self::report_for_model`]：门槛由能力表按模型给出（§⑤.2「资格门槛随模型」），
    /// 并且会把这一笔同时记进 §⑤.3 的对账台账。本包装保留旧语义（同一个 `min_cache_tokens`
    /// 判定不变），台账按「creation>0 即报了写入」处理。
    pub fn report(
        &self,
        total_input_tokens: u64,
        cache_read: u64,
        cache_creation: u64,
        min_cache_tokens: u64,
    ) {
        self.record(
            total_input_tokens,
            cache_read,
            cache_creation,
            min_cache_tokens,
            None,
        );
    }

    /// 按模型上报（能力表驱动）：门槛取表值，并把该行留给净节省与健康档读数。
    pub fn report_for_model(
        &self,
        total_input_tokens: u64,
        cache_read: u64,
        cache_creation: u64,
        model_id: &str,
        anthropic: bool,
    ) {
        let row = capability::capability_for(model_id, anthropic, None);
        let min_cache_tokens = row.min_cache_tokens;
        self.record(
            total_input_tokens,
            cache_read,
            cache_creation,
            min_cache_tokens,
            Some(row),
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn record(
        &self,
        total_input_tokens: u64,
        cache_read: u64,
        cache_creation: u64,
        min_cache_tokens: u64,
        row: Option<capability::CacheCapability>,
    ) {
        let now = now_ms();
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.calls += 1;
        g.total_input_tokens += total_input_tokens;
        g.cache_read_total += cache_read;
        g.cache_creation_total += cache_creation;
        if let Some(row) = row {
            g.capability = Some(row);
        }
        if total_input_tokens >= min_cache_tokens {
            g.eligible_requests += 1;
            if cache_read > 0 {
                g.hit_requests += 1;
            }
        }

        // ── §⑤.3 对账台账 ──
        // 「上一轮是否命中过」必须看上一轮的读数，不能用累计量：
        // 累计量在本轮刚加过，冷启动的第一笔也会被读成「命中过」，
        // 于是冷写入会被错归因成 TTL 重付（把「本来没有缓存」说成「缓存掉了」）。
        let had_previous_hit = g.last_cache_read > 0;
        let evidence = reconcile::PrefixEvidence {
            compaction_repay: std::mem::take(&mut g.pending_compaction_repay),
            rewrite_repay: std::mem::take(&mut g.pending_rewrite_repay),
            frozen_prefix_tokens: g.frozen_prefix_tokens,
            had_previous_hit,
        };
        let gap_ms = now.saturating_sub(g.last_report_ms);
        g.last_report_ms = now;
        let usage = reconcile::CallUsage {
            total_input_tokens,
            cached_tokens: cache_read,
            creation_tokens: cache_creation,
            // 兼容通道拿不到「字段是否报出」，只能以「报出了非零写入」为据（已在模块头声明）。
            creation_reported: cache_creation > 0,
        };
        let had_repay_event = evidence.compaction_repay + evidence.rewrite_repay > 0;
        g.ledger.record(usage, evidence);
        // 命中骤降但没有前缀改写事件 → 塌缩候选（重启/换实例是预期行为，不是 bug）。
        if cache_read == 0 && g.last_cache_read > 0 && !had_repay_event {
            g.ledger.collapse = Some(format!(
                "命中从 {} token 归零，且本轮未登记任何前缀改写事件：若网关/进程刚重启，\
                 这是服务端 KV 缓存塌缩（预期行为）；否则是路由换实例或 TTL 过期（间隔 {gap_ms}ms）",
                g.last_cache_read
            ));
        } else if cache_read > 0 {
            g.ledger.collapse = None;
        }
        g.last_cache_read = cache_read;
    }

    /// 登记「本轮已知的累计冻结前缀长度」（§⑤.2 门槛判定的读数来源）。
    pub fn note_frozen_prefix(&self, tokens: u64) {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.frozen_prefix_tokens = tokens;
    }

    /// 最近一次登记的累计冻结前缀长度（0 = 装配层还没登记过，观测面须标 unavailable）。
    #[must_use]
    pub fn frozen_prefix_tokens(&self) -> u64 {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .frozen_prefix_tokens
    }

    /// 最近一次按模型取到的能力行（`None` = 还没有按模型上报过用量）。
    #[must_use]
    pub fn capability_row(&self) -> Option<capability::CacheCapability> {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .capability
            .clone()
    }

    /// 前缀重付预告：压缩折叠 / 客户端改写会让已缓存前缀失效，下一轮必然重付。
    ///
    /// 这是 §⑤.3「miss 三分类」里**唯一能把重付算成重付**的入口 —— 没有它，
    /// provider 不报 creation 的通道（DeepSeek）就只能把重付摊进「合法新增」，
    /// 面板就会把「我们自己打掉了缓存」读成「用户说了新内容」。
    ///
    /// 返回值只是已登记量的回显（便于断言），登记本身是纯副作用 —— 故不加
    /// `#[must_use]`：登记类调用点（如压缩后预告重付）没有可处理的失败分支。
    pub fn note_prefix_repay(&self, cause: RepayCause, tokens: u64) -> u64 {
        if tokens == 0 {
            return 0;
        }
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        match cause {
            RepayCause::Compaction => {
                g.pending_compaction_repay = g.pending_compaction_repay.saturating_add(tokens)
            }
            RepayCause::Rewrite => {
                g.pending_rewrite_repay = g.pending_rewrite_repay.saturating_add(tokens);
            }
        }
        tokens
    }

    /// §⑤.3 对账快照（含残差、三分类、净节省、健康档、异常行）。
    #[must_use]
    pub fn reconcile(&self) -> reconcile::ReconcileSnapshot {
        let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let bands = reconcile::bands_from_env();
        let (read, write) = match g.capability.as_ref() {
            Some(row) => (
                row.read_multiplier,
                row.ttl_options
                    .first()
                    .and_then(|t| t.write_multiplier)
                    .filter(|w| *w != 1.0),
            ),
            None => (None, None),
        };
        let net =
            reconcile::NetSaving::compute(g.cache_read_total, g.cache_creation_total, read, write);
        g.ledger.snapshot(bands, net)
    }

    /// 登记 / 校验「稳定前缀」：旧单 scope API，等价于 `scope = "default"`。
    ///
    /// 生产调用点请改用 [`Self::observe_stable_prefix_scoped`] 并给出真实来源 scope
    /// （如 `agent.stable_half` / `compress.tool_results`），这样漂移才能归因到层。
    pub fn observe_stable_prefix(&self, prefix: &str) -> bool {
        self.observe_stable_prefix_scoped(DEFAULT_PREFIX_SCOPE, prefix)
    }

    /// 按 scope 登记 / 校验「稳定前缀」（W5.3）。
    ///
    /// - 每个 scope 有**独立**的指纹与漂移计数，互不影响；
    /// - 该 scope 首次登记：记录指纹并返回 `true`（视作基线）；
    /// - 同一 scope 后续一致：返回 `true`（无漂移，前缀可稳定命中）；
    /// - 同一 scope 后续不一致：该 scope 漂移计数 +1、更新指纹、返回 `false`。
    ///
    /// 首次出现一个新 scope 时**不**继承其它 scope 的指纹 —— 否则「新层接入」
    /// 会被误判成漂移。
    pub fn observe_stable_prefix_scoped(&self, scope: &str, prefix: &str) -> bool {
        let fp = hash_text(prefix);
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let state = g
            .stable_prefix_by_scope
            .entry(scope.to_string())
            .or_default();
        let stable = match state.fingerprint {
            Some(prev) if prev == fp => true,
            Some(_) => {
                state.drift += 1;
                state.fingerprint = Some(fp);
                false
            }
            None => {
                state.fingerprint = Some(fp);
                true
            }
        };
        if !stable {
            // §⑤.3 归因接线：漂移 = 这一层把已缓存前缀改了 → 下一轮要重付。
            // 金额取「已登记的冻结前缀长度」，没登记时退回「上一轮真实被复用的 token 数」——
            // 两者都是读数，不是猜测；都为 0 时本笔不预告，台账会把它记成 unattributed。
            let amount = if g.frozen_prefix_tokens > 0 {
                g.frozen_prefix_tokens
            } else {
                g.last_cache_read
            };
            let cause = if scope.starts_with("compress.") {
                RepayCause::Compaction
            } else {
                RepayCause::Rewrite
            };
            match cause {
                RepayCause::Compaction => {
                    g.pending_compaction_repay = g.pending_compaction_repay.saturating_add(amount);
                }
                RepayCause::Rewrite => {
                    g.pending_rewrite_repay = g.pending_rewrite_repay.saturating_add(amount);
                }
            }
        }
        stable
    }

    /// 按 scope 归因的漂移明细（W5.3）。
    ///
    /// 包含所有已登记 scope（稳态下计数值为 0 —— 「agent 稳态 0 次漂移」本身
    /// 就是需要被看见的证据，而不是把该 scope 隐藏）。
    pub fn drift_by_scope(&self) -> BTreeMap<String, u64> {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .stable_prefix_by_scope
            .iter()
            .map(|(scope, state)| (scope.clone(), state.drift))
            .collect()
    }

    /// 快照当前可观测指标。
    pub fn stats(&self) -> PrefixCacheTrackerStats {
        let reconcile = self.reconcile();
        let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let stable_prefix_drift_by_scope: BTreeMap<String, u64> = g
            .stable_prefix_by_scope
            .iter()
            .map(|(scope, state)| (scope.clone(), state.drift))
            .collect();
        PrefixCacheTrackerStats {
            calls: g.calls,
            total_input_tokens: g.total_input_tokens,
            cache_read_total: g.cache_read_total,
            cache_creation_total: g.cache_creation_total,
            eligible_requests: g.eligible_requests,
            hit_requests: g.hit_requests,
            // 总量 = 各 scope 之和（旧字段语义不变：>0 即「有层破坏了前缀」）。
            stable_prefix_drift: stable_prefix_drift_by_scope.values().sum(),
            stable_prefix_drift_by_scope,
            frozen_prefix_tokens: g.frozen_prefix_tokens,
            capability: g.capability.clone(),
            pending_repay_tokens: g
                .pending_compaction_repay
                .saturating_add(g.pending_rewrite_repay),
            reconcile,
        }
    }

    /// 服务端前缀缓存命中率 ∈ [0, 1]：命中 token / (命中 + 写入) token。
    ///
    /// 反映 DeepSeek 原生 prompt caching 的真实复用程度（不是客户端精确缓存）。
    /// 稳态（无新建缓存）下趋近 1.0；首调或前缀漂移时会回落。
    pub fn hit_rate(&self) -> f64 {
        let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let total = g.cache_read_total + g.cache_creation_total;
        if total == 0 {
            0.0
        } else {
            g.cache_read_total as f64 / total as f64
        }
    }

    /// 稳定前缀漂移次数总和（>0 表示压缩/序列化破坏了缓存前缀，应告警）。
    ///
    /// 需要「漂移在哪一层」时用 [`Self::drift_by_scope`]。
    pub fn stable_prefix_drift(&self) -> u64 {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .stable_prefix_by_scope
            .values()
            .map(|state| state.drift)
            .sum()
    }
}

impl Default for PrefixCacheTracker {
    fn default() -> Self {
        Self::new()
    }
}

/// 前缀重付的成因（§⑤.3 miss 三分类的后两类）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepayCause {
    /// 压缩折叠改了应缓存前缀（历史摘要替换原文、图片裁剪等）。
    Compaction,
    /// 客户端改写或非压缩层的前缀漂移（序列化口径变了、层开关动了、TTL 到点）。
    Rewrite,
}

/// 旧的单 scope API 使用的默认 scope 名（兼容包装，不参与分域归因）。
pub const DEFAULT_PREFIX_SCOPE: &str = "default";

/// W5.3 scope：`AgentRuntime::build_model_messages` 装配出的稳定半区
/// （模式段 / 工作区 / 规则 / 能力自述 / 工具指引，即开头连续 System 段的正文）。
///
/// 该 scope 漂移 = 会话级工具面或静态提示变了；配合 `face_changed` 日志可归因。
///
/// ⚠️ 口径说明：scope 是**进程级单序列**，不是每会话一条指纹。多个会话交替请求时
/// 每次切换都会计一次漂移——这不是误报：服务端前缀缓存按整个 prompt 前缀复用，
/// 会话切换确实让上一前缀不可复用。单会话稳态下应为 0。
pub const AGENT_STABLE_HALF_SCOPE: &str = "agent.stable_half";
/// W5.3 scope：工具输出压缩器（`ToolCompressor`）的不变前缀。
pub const COMPRESS_TOOL_RESULTS_SCOPE: &str = "compress.tool_results";

/// 进程级前缀缓存追踪器快照。
#[derive(Clone, Debug)]
pub struct PrefixCacheTrackerStats {
    pub calls: u64,
    /// provider 归一后的总输入 token（**coverage 的分母**）。
    pub total_input_tokens: u64,
    pub cache_read_total: u64,
    pub cache_creation_total: u64,
    pub eligible_requests: u64,
    pub hit_requests: u64,
    /// 全部 scope 的漂移总和（兼容旧字段；明细见下一字段）。
    pub stable_prefix_drift: u64,
    /// W5.3：按 scope 归因的漂移明细（含计数为 0 的 scope）。
    pub stable_prefix_drift_by_scope: BTreeMap<String, u64>,
    /// §⑤.2：最近一次登记的**累计**冻结前缀长度（静态段 + 工具声明）。0 = 未登记。
    pub frozen_prefix_tokens: u64,
    /// §⑤.2：最近一次取到的能力表行（`None` = 还没有按模型上报过）。
    pub capability: Option<capability::CacheCapability>,
    /// §⑤.3：已登记但尚未被下一轮认领的重付预告 token。
    pub pending_repay_tokens: u64,
    /// §⑤.3：残差 0 对账快照（三分类 / 净节省 / 健康档 / 异常行）。
    pub reconcile: reconcile::ReconcileSnapshot,
}

impl PrefixCacheTrackerStats {
    /// 缓存覆盖率：被服务端复用 token / 全部输入 token ∈ [0, 100]。
    ///
    /// 这是**唯一**可以跨 provider 比较的主指标；旧指标 `read/(read+creation)`
    /// 在 DeepSeek（creation 常为 0）上恒等于 100%，会骗人。
    pub fn cache_coverage_pct(&self) -> f64 {
        if self.total_input_tokens == 0 {
            0.0
        } else {
            (self.cache_read_total as f64 / self.total_input_tokens as f64 * 100.0)
                .clamp(0.0, 100.0)
        }
    }

    /// 合格请求命中率：达到最小可缓存长度的请求中，至少命中一次的比例。
    pub fn request_hit_rate_pct(&self) -> f64 {
        if self.eligible_requests == 0 {
            0.0
        } else {
            (self.hit_requests as f64 / self.eligible_requests as f64 * 100.0).clamp(0.0, 100.0)
        }
    }

    /// 旧指标（保留为诊断）：read / (read + creation)，不跨 provider、不当主指标。
    pub fn write_adjusted_hit_rate_pct(&self) -> f64 {
        let denominator = self.cache_read_total + self.cache_creation_total;
        if denominator == 0 {
            0.0
        } else {
            (self.cache_read_total as f64 / denominator as f64 * 100.0).clamp(0.0, 100.0)
        }
    }
}

/// provider 归一后的总输入 token。
///
/// OpenAI / DeepSeek 的 `prompt_tokens` **已包含**缓存命中（cached 是子集），
/// 而 Anthropic 的 `input_tokens` **不含** `cache_read_input_tokens` /
/// `cache_creation_input_tokens` —— 漏加会让 Anthropic 的覆盖率被算到 900%。
pub fn total_input_tokens(
    prompt_tokens: u64,
    cache_read: u64,
    cache_creation: u64,
    anthropic: bool,
) -> u64 {
    if anthropic {
        prompt_tokens
            .saturating_add(cache_read)
            .saturating_add(cache_creation)
    } else {
        prompt_tokens
    }
}

/// 最小可缓存前缀长度（低于它服务端不会建立缓存，故不计入合格请求）。
///
/// Anthropic 视模型为 1024/2048；这里取保守下界 1024（1024~2047 的请求会被
/// 计入合格但永远命中不了 → 只会**低估**命中率，不会虚高）。
pub const MIN_CACHE_TOKENS_OPENAI_COMPAT: u64 = 1024;
pub const MIN_CACHE_TOKENS_ANTHROPIC: u64 = 1024;

/// 按协议族取门槛（旧签名，保留给既有调用点与回归测试）。
///
/// 现在它是一个**查表包装**：默认行仍是 1024（行为零变化），但运营声明行
/// （config.yaml 的 `cache.capability[]` / `MARGUERITE_CACHE_CAPABILITY_JSON`）
/// 可以通过 [`capability::min_cache_tokens_for`] 覆盖具体模型的门槛。
/// 需要按模型判资格的新调用点请直接用 [`capability::min_cache_tokens_for`]
/// （§⑤.2「资格门槛随模型」），别在这里加模型名分支。
pub fn min_cache_tokens(anthropic: bool) -> u64 {
    capability::min_cache_tokens_for("", anthropic)
}

static PREFIX_CACHE_TRACKER: OnceLock<PrefixCacheTracker> = OnceLock::new();

/// 获取进程级前缀缓存追踪器（惰性初始化，全局唯一）。
pub fn prefix_cache_tracker() -> &'static PrefixCacheTracker {
    PREFIX_CACHE_TRACKER.get_or_init(PrefixCacheTracker::new)
}

/// 便捷上报：LLM 调用点归一 usage 后调用，累积进程级前缀缓存命中率。
///
/// 兼容签名：`min_cache_tokens` 由调用方给定（历史行为）。新调用点请用
/// [`report_prefix_cache_usage_for_model`]，门槛由能力表按模型给出（§⑤.2）。
pub fn report_prefix_cache_usage(
    total_input_tokens: u64,
    cache_read: u64,
    cache_creation: u64,
    min_cache_tokens: u64,
) {
    prefix_cache_tracker().report(
        total_input_tokens,
        cache_read,
        cache_creation,
        min_cache_tokens,
    );
}

/// 按模型上报一次服务端前缀缓存用量（§⑤.2「资格门槛随模型」+ §⑤.3 对账）。
///
/// 与 [`report_prefix_cache_usage`] 的区别只有两点，且都是设计册要求的：
/// - 合格分母的门槛来自能力表（不再写死 1024）；
/// - 同一笔同时进对账台账（残差 0 恒等式 + miss 三分类）。
pub fn report_prefix_cache_usage_for_model(
    total_input_tokens: u64,
    cache_read: u64,
    cache_creation: u64,
    model_id: &str,
    anthropic: bool,
) {
    prefix_cache_tracker().report_for_model(
        total_input_tokens,
        cache_read,
        cache_creation,
        model_id,
        anthropic,
    );
}

/// 登记「本轮累计冻结前缀长度」（静态段 + 工具声明）。
///
/// §⑤.2 的门槛比值与 §⑤.3 的重付归因都读这一个数；由 `context::prefix_plan::observe`
/// 在真实请求路径上调用，装配层没有登记时保持 0（对账会退化成「无法归因」，如实报）。
pub fn note_frozen_prefix_tokens(tokens: u64) {
    prefix_cache_tracker().note_frozen_prefix(tokens);
}

/// §⑤.3 对账视图（`cache.status` 的新增子对象数据源；RPC 面属 #27d，本轨只提供函数）。
///
/// 只增字段不改语义：既有 `server_cache_*` 读数继续由 `PrefixCacheTrackerStats`
/// 的三个百分比提供，这里补的是 `reconcile` / `health` / `anomalies` / `net_saving` /
/// `capability` 五块。
#[must_use]
pub fn cache_reconcile_json() -> serde_json::Value {
    let tracker = prefix_cache_tracker();
    let stats = tracker.stats();
    serde_json::json!({
        "reconcile": stats.reconcile.to_json(),
        "capability": stats.capability.as_ref().map(|row| {
            capability::capability_json(row, (stats.frozen_prefix_tokens > 0)
                .then(|| capability::gate(stats.frozen_prefix_tokens, row)))
        }),
        "frozen_prefix_tokens": stats.frozen_prefix_tokens,
        "pending_repay_tokens": stats.pending_repay_tokens,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn entry(content: &str, tokens: u32) -> CacheEntry {
        CacheEntry {
            content: content.into(),
            prompt_tokens: tokens,
            completion_tokens: 1,
            last_used_ms: 1,
        }
    }

    fn unique_cache_path(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mgt_cache_{tag}_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("prefix-cache.json")
    }

    #[test]
    fn dirty_flag_tracks_puts_and_save_if_dirty_clears() {
        let path = unique_cache_path("dirty");
        let c = PrefixCache::new(8);
        assert!(!c.is_dirty(), "新建缓存应干净");
        c.put(1, entry("A", 10));
        assert!(c.is_dirty(), "写入后应置脏");
        assert!(c.save_if_dirty(&path).unwrap(), "有写入应落盘");
        assert!(!c.is_dirty(), "落盘后应清脏");
        assert!(
            !c.save_if_dirty(&path).unwrap(),
            "无新写入零 IO（不重复落盘）"
        );
    }

    #[test]
    fn absorb_merges_cold_entries_and_marks_dirty() {
        let path = unique_cache_path("absorb");
        {
            let a = PrefixCache::new(8);
            a.put(42, entry("冷上下文", 30));
            a.save(&path).unwrap();
        }
        let b = PrefixCache::new(8);
        assert!(!b.is_dirty());
        b.absorb(&path);
        assert!(b.is_dirty(), "并入后应置脏（待落盘合并结果）");
        let hit = b
            .get(42)
            .expect("冷上下文并入后应命中——可重复请求 100% 复用的证明");
        assert_eq!(hit.content, "冷上下文");
    }

    #[test]
    fn persisted_roundtrip_achieves_full_hit_on_repeat() {
        // 跨"重启"命中证明：写 → 落盘 → 新进程语义（open）→ 同一 key 100% 命中
        let path = unique_cache_path("roundtrip");
        {
            let a = PrefixCache::new(8);
            a.put(7, entry("B", 20));
            assert!(a.save_if_dirty(&path).unwrap());
        }
        let b = PrefixCache::open(&path);
        assert!(b.get(7).is_some(), "重启后相同请求必须命中（100% 复用）");
        let s = b.stats();
        assert_eq!(s.hits, 1);
        assert_eq!(s.misses, 0);
    }

    /// A3：`lookups/hits` 必须与条目**同源同文件**落盘，重启后不归零。
    #[test]
    fn stats_survive_restart_in_same_cache_file() {
        let path = unique_cache_path("stats-persist");
        {
            let a = PrefixCache::new(8);
            a.put(11, entry("S", 30));
            assert!(a.get(11).is_some(), "命中一次");
            assert!(a.get(12).is_none(), "未命中一次");
            let s = a.stats();
            assert_eq!((s.lookups, s.hits, s.misses), (2, 1, 1));
            assert!(
                a.save_if_dirty(&path).unwrap(),
                "统计变化必须置脏并落盘（否则重启后归零）"
            );
        }
        let b = PrefixCache::open(&path);
        let s = b.stats();
        assert_eq!(
            (s.lookups, s.hits, s.misses),
            (2, 1, 1),
            "重启后 lookups/hits/misses 不得归零"
        );
        assert_eq!(s.saved_prompt_tokens, 30, "命中省下的 token 也要保留");
    }

    #[test]
    fn put_then_get_returns_entry() {
        let c = PrefixCache::new(8);
        c.put(
            1,
            CacheEntry {
                content: "A".into(),
                prompt_tokens: 10,
                completion_tokens: 5,
                last_used_ms: 1,
            },
        );
        let e = c.get(1).expect("应命中");
        assert_eq!(e.content, "A");
        assert_eq!(e.completion_tokens, 5);
    }

    #[test]
    fn miss_records_stats() {
        let c = PrefixCache::new(8);
        assert!(c.get(999).is_none());
        let s = c.stats();
        assert_eq!(s.lookups, 1);
        assert_eq!(s.hits, 0);
        assert_eq!(s.misses, 1);
    }

    #[test]
    fn hit_records_stats_and_hit_rate() {
        let c = PrefixCache::new(8);
        c.put(
            7,
            CacheEntry {
                content: "B".into(),
                prompt_tokens: 20,
                completion_tokens: 3,
                last_used_ms: 1,
            },
        );
        c.get(7);
        let s = c.stats();
        assert_eq!(s.hits, 1);
        assert_eq!(s.lookups, 1);
        assert!((s.hit_rate() - 1.0).abs() < 1e-9);
    }

    #[test]
    fn lru_eviction_keeps_capacity() {
        let c = PrefixCache::new(2);
        for k in 0..5u64 {
            c.put(
                k,
                CacheEntry {
                    content: k.to_string(),
                    prompt_tokens: 1,
                    completion_tokens: 1,
                    last_used_ms: k,
                },
            );
        }
        assert!(c.len() <= 2, "超过容量应被 LRU 驱逐");
        // 最近写入的 key=4 必然还在
        assert!(c.get(4).is_some());
    }

    #[test]
    fn cache_hit_refreshes_the_stored_lru_timestamp() {
        let c = PrefixCache::new(2);
        c.put(1, entry("hot", 1));
        c.put(
            2,
            CacheEntry {
                last_used_ms: 2,
                ..entry("cold", 1)
            },
        );
        assert_eq!(c.get(1).expect("热点首次命中").content, "hot");
        c.put(
            3,
            CacheEntry {
                last_used_ms: 3,
                ..entry("new", 1)
            },
        );
        assert!(c.get(1).is_some(), "刚命中的热点不得按旧时间被驱逐");
        assert!(c.get(2).is_none(), "最久未使用的条目才应被驱逐");
    }

    #[test]
    fn absorb_enforces_capacity_and_keeps_newest_entries() {
        let path = unique_cache_path("absorb-capacity");
        let cold = PrefixCache::new(8);
        for key in 1..=3_u64 {
            cold.put(
                key,
                CacheEntry {
                    last_used_ms: key,
                    ..entry("cold", 1)
                },
            );
        }
        cold.save(&path).unwrap();

        let target = PrefixCache::new(2);
        target.absorb(&path);
        assert_eq!(target.len(), 2, "冷数据并入不得绕过容量上限");
        assert!(target.get(1).is_none());
        assert!(target.get(3).is_some());
    }

    #[test]
    fn snapshot_restore_preserves_stored_token_baseline() {
        let mut map = HashMap::new();
        map.insert(1, entry("stored", 42));
        let cache = PrefixCache::from_snapshot(
            PersistedCache {
                map,
                prefix_seen: Default::default(),
                stats: Default::default(),
            },
            8,
        );
        assert_eq!(cache.stats().stored_prompt_tokens, 42);
    }

    #[test]
    fn hash_is_stable_and_distinct() {
        assert_eq!(hash_text("hello"), hash_text("hello"));
        assert_ne!(hash_text("hello"), hash_text("world"));
    }

    #[test]
    fn reuse_ratio_reflects_savings() {
        let c = PrefixCache::new(8);
        c.put(
            1,
            CacheEntry {
                content: "x".into(),
                prompt_tokens: 100,
                completion_tokens: 1,
                last_used_ms: 1,
            },
        );
        c.get(1); // 命中，省下 100 prompt token
        let s = c.stats();
        // stored=100, saved=100 → reuse 0.5
        assert!((s.reuse_ratio() - 0.5).abs() < 1e-9);
    }

    #[test]
    fn prefix_reuse_recorded_on_repeat() {
        let c = PrefixCache::new(8);
        assert!(!c.note_prefix(42, 100), "首次应记为新前缀");
        assert!(c.note_prefix(42, 100), "重复应记为前缀复用");
        let s = c.stats();
        assert_eq!(s.prefix_hits, 1);
        assert_eq!(s.prefix_saved_tokens, 100);
    }

    #[test]
    fn record_prefix_reuse_updates_stats() {
        let mut s = CacheStats::default();
        s.record_prefix_reuse(50);
        assert_eq!(s.prefix_hits, 1);
        assert_eq!(s.prefix_saved_tokens, 50);
    }

    #[test]
    fn distinct_prefixes_do_not_reuse() {
        let c = PrefixCache::new(8);
        assert!(!c.note_prefix(1, 10));
        assert!(!c.note_prefix(2, 20), "不同前缀不应复用");
        assert_eq!(c.stats().prefix_hits, 0);
    }

    /// 真机页脚读数「省前缀 token 0（复用 8 次）」的回归：空前缀不得计为复用。
    ///
    /// 所有「没有稳定前缀」的请求哈希都是同一个空串哈希；此前每次都被记成一次复用，
    /// 于是复用次数一路涨、省下的 token 恒为 0 —— 读数自相矛盾，也掩盖了「前缀其实是空的」。
    #[test]
    fn empty_prefix_is_never_counted_as_reuse() {
        let c = PrefixCache::new(8);
        let empty = hash_text("");
        for _ in 0..8 {
            assert!(!c.note_prefix(empty, 0), "空前缀不得返回复用");
        }
        let s = c.stats();
        assert_eq!(s.prefix_hits, 0, "空前缀不应累计复用次数");
        assert_eq!(s.prefix_saved_tokens, 0);
        // 真实的非空前缀照常工作
        assert!(!c.note_prefix(empty, 64));
        assert!(c.note_prefix(empty, 64));
        assert_eq!(c.stats().prefix_hits, 1);
        assert_eq!(c.stats().prefix_saved_tokens, 64);
    }

    #[test]
    fn prefix_seen_is_bounded() {
        // 缺陷回归：`prefix_seen` 曾无界增长（每个不同稳定前缀一条，且随落盘膨胀）。
        // 插入远超上限的互异前缀后，集合必须保持有界。
        let c = PrefixCache::new(8);
        for i in 0..(MAX_PREFIX_SEEN as u64 + 500) {
            c.note_prefix(i, 1);
        }
        let g = c.inner.lock().unwrap_or_else(|e| e.into_inner());
        assert!(
            g.prefix_seen.len() <= MAX_PREFIX_SEEN,
            "prefix_seen 必须保持有界（<= {MAX_PREFIX_SEEN}），实际 {}",
            g.prefix_seen.len()
        );
    }

    #[test]
    fn open_missing_file_returns_empty_cache() {
        let path =
            std::env::temp_dir().join(format!("marg_prefix_missing_{}.json", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let c = PrefixCache::open(&path);
        assert!(c.is_empty(), "不存在的文件应加载为空缓存（不致命）");
    }

    #[test]
    fn prefix_cache_tracker_reports_and_hit_rate() {
        let t = PrefixCacheTracker::new();
        // 3 次调用：稳态（cache_read 远大于 creation）应趋近高命中率。
        t.report(1000, 800, 0, MIN_CACHE_TOKENS_OPENAI_COMPAT);
        t.report(1000, 800, 0, MIN_CACHE_TOKENS_OPENAI_COMPAT);
        t.report(1000, 800, 0, MIN_CACHE_TOKENS_OPENAI_COMPAT);
        let s = t.stats();
        assert_eq!(s.calls, 3);
        assert_eq!(s.cache_read_total, 2400);
        assert_eq!(s.eligible_requests, 0, "1000 < 1024：不应计入合格请求");
        assert!(
            (t.hit_rate() - 1.0).abs() < 1e-9,
            "稳态应 100% 命中（诊断口径）"
        );
    }

    #[test]
    fn cache_coverage_and_request_hit_rate_use_honest_denominators() {
        let t = PrefixCacheTracker::new();
        // OpenAI/DeepSeek：prompt=1000（含 900 cached），read=900，creation=0
        t.report(
            total_input_tokens(1000, 900, 0, false),
            900,
            0,
            min_cache_tokens(false),
        );
        let s = t.stats();
        assert_eq!(s.total_input_tokens, 1000);
        assert!((s.cache_coverage_pct() - 90.0).abs() < 1e-9);
        // 旧口径 read/(read+creation) = 100% —— 正是会骗人的那个数。
        assert!((s.write_adjusted_hit_rate_pct() - 100.0).abs() < 1e-9);
        assert_eq!(s.eligible_requests, 0, "1000 < 1024");

        // 合格请求：1500 输入、命中 1200 → eligible=1, hit=1
        t.report(
            total_input_tokens(1500, 1200, 0, false),
            1200,
            0,
            min_cache_tokens(false),
        );
        let s = t.stats();
        assert_eq!(s.eligible_requests, 1);
        assert_eq!(s.hit_requests, 1);
        assert!((s.request_hit_rate_pct() - 100.0).abs() < 1e-9);
        assert!((s.cache_coverage_pct() - (2100.0 / 2500.0 * 100.0)).abs() < 1e-9);
    }

    #[test]
    fn anthropic_input_tokens_must_include_cache_read_and_creation() {
        // Anthropic：input=100，read=900 → 总输入必须是 1000，而不是 100（否则 900%）。
        let total = total_input_tokens(100, 900, 0, true);
        assert_eq!(total, 1000);
        let t = PrefixCacheTracker::new();
        t.report(total, 900, 0, min_cache_tokens(true));
        let s = t.stats();
        assert!((s.cache_coverage_pct() - 90.0).abs() < 1e-9, "{s:?}");

        // 冷启动：input=100，creation=900 → 总 1000，coverage 0（不是 900%）。
        let cold = PrefixCacheTracker::new();
        cold.report(
            total_input_tokens(100, 0, 900, true),
            0,
            900,
            min_cache_tokens(true),
        );
        let s = cold.stats();
        assert!((s.cache_coverage_pct() - 0.0).abs() < 1e-9, "{s:?}");
        assert_eq!(s.eligible_requests, 0, "1000 < 1024");
    }

    #[test]
    fn below_threshold_requests_are_not_eligible() {
        let t = PrefixCacheTracker::new();
        t.report(500, 0, 0, min_cache_tokens(false));
        let s = t.stats();
        assert_eq!(s.eligible_requests, 0);
        assert_eq!(s.request_hit_rate_pct(), 0.0);
        assert_eq!(s.cache_coverage_pct(), 0.0);
    }

    #[test]
    fn prefix_cache_tracker_detects_stable_prefix_drift() {
        let t = PrefixCacheTracker::new();
        assert!(
            t.observe_stable_prefix("system-prefix-v1"),
            "首次登记应返回 true"
        );
        assert!(
            t.observe_stable_prefix("system-prefix-v1"),
            "相同前缀应无漂移"
        );
        assert!(
            !t.observe_stable_prefix("system-prefix-v2-changed"),
            "前缀变化应检出漂移并返回 false"
        );
        assert_eq!(t.stable_prefix_drift(), 1, "应记录 1 次漂移");
        // W5.3：旧 API 固定落在 default scope，且明细可查。
        assert_eq!(
            t.drift_by_scope().get(DEFAULT_PREFIX_SCOPE),
            Some(&1),
            "旧 observe_stable_prefix 必须映射到 default scope"
        );
        assert_eq!(t.stats().stable_prefix_drift, 1);
        assert_eq!(
            t.stats()
                .stable_prefix_drift_by_scope
                .get(DEFAULT_PREFIX_SCOPE),
            Some(&1)
        );
    }

    #[test]
    fn stable_prefix_scopes_keep_independent_fingerprints_and_counts() {
        let t = PrefixCacheTracker::new();

        // 两个 scope 各自首次登记，都视作基线（互不继承指纹）。
        assert!(t.observe_stable_prefix_scoped("agent.stable_half", "agent-v1"));
        assert!(t.observe_stable_prefix_scoped("compress.tool_results", "compress-v1"));
        // 同一 scope 变化 → 只有它 +1。
        assert!(!t.observe_stable_prefix_scoped("agent.stable_half", "agent-v2"));

        let by_scope = t.drift_by_scope();
        assert_eq!(by_scope.get("agent.stable_half"), Some(&1), "{by_scope:?}");
        assert_eq!(
            by_scope.get("compress.tool_results"),
            Some(&0),
            "{by_scope:?}"
        );
        // 总和 = 各 scope 之和。
        assert_eq!(t.stable_prefix_drift(), 1);
        let stats = t.stats();
        assert_eq!(stats.stable_prefix_drift, 1);
        assert_eq!(
            stats.stable_prefix_drift_by_scope.get("agent.stable_half"),
            Some(&1)
        );
        assert_eq!(
            stats
                .stable_prefix_drift_by_scope
                .get("compress.tool_results"),
            Some(&0)
        );
    }

    #[test]
    fn stable_prefix_same_scope_change_counts_one_drift() {
        let t = PrefixCacheTracker::new();
        assert!(t.observe_stable_prefix_scoped("agent.stable_half", "v1"));
        assert!(!t.observe_stable_prefix_scoped("agent.stable_half", "v2"));
        assert!(!t.observe_stable_prefix_scoped("agent.stable_half", "v3"));
        assert_eq!(t.drift_by_scope().get("agent.stable_half"), Some(&2));
        assert_eq!(t.stable_prefix_drift(), 2);
    }

    #[test]
    fn stable_prefix_agent_scope_is_stable_across_five_steady_turns() {
        let t = PrefixCacheTracker::new();
        for turn in 0..5 {
            assert!(
                t.observe_stable_prefix_scoped("agent.stable_half", "same-stable-half"),
                "第 {turn} 轮稳态不应漂移"
            );
        }
        let by_scope = t.drift_by_scope();
        assert_eq!(by_scope.get("agent.stable_half"), Some(&0));
        assert_eq!(t.stable_prefix_drift(), 0);
        assert_eq!(
            t.stats().stable_prefix_drift_by_scope["agent.stable_half"],
            0
        );
    }

    #[test]
    fn stable_prefix_compress_drift_does_not_leak_into_agent_scope() {
        let t = PrefixCacheTracker::new();
        assert!(t.observe_stable_prefix_scoped("agent.stable_half", "agent-v1"));
        assert!(t.observe_stable_prefix_scoped("compress.tool_results", "compress-v1"));

        // 压缩器抖动（工具结果重序列化）不得影响 agent 稳定半区的判定。
        assert!(!t.observe_stable_prefix_scoped("compress.tool_results", "compress-v2"));
        assert!(
            t.observe_stable_prefix_scoped("agent.stable_half", "agent-v1"),
            "compress 漂移后 agent 稳态仍应返回 true"
        );

        let by_scope = t.drift_by_scope();
        assert_eq!(by_scope.get("agent.stable_half"), Some(&0));
        assert_eq!(by_scope.get("compress.tool_results"), Some(&1));
        assert_eq!(t.stable_prefix_drift(), 1, "总和只计 compress 的 1 次");
    }

    #[test]
    fn global_prefix_cache_tracker_is_singleton() {
        // 进程级单例：两次获取应为同一实例（指针相等）。
        let a = prefix_cache_tracker() as *const PrefixCacheTracker;
        let b = prefix_cache_tracker() as *const PrefixCacheTracker;
        assert_eq!(a, b, "prefix_cache_tracker() 应返回同一全局实例");
    }

    #[test]
    fn process_prefix_cache_is_singleton_and_shared() {
        // 生产语义回归守卫：进程级句柄必须是同一实例，否则 `ModelRouter::new` 各自持有
        // 独立缓存表，跨轮查找永不命中（Tier 0 命中率恒 0）。
        let a = process_prefix_cache();
        let b = process_prefix_cache();
        assert!(
            Arc::ptr_eq(&a, &b),
            "process_prefix_cache() 必须是进程级单例，否则跨轮命中率恒为 0"
        );
        // 写入经一个句柄，另一个句柄必须看得到（真正共享，而非同指针巧合）
        let key = hash_text("process-prefix-cache-singleton-probe");
        a.put(
            key,
            CacheEntry {
                content: "shared".into(),
                prompt_tokens: 7,
                completion_tokens: 1,
                last_used_ms: 1,
            },
        );
        assert!(
            b.get(key).is_some(),
            "同一进程内两次获取的进程级缓存必须共享条目（跨轮复用前提）"
        );
    }

    #[test]
    fn default_prefix_cache_isolates_under_test_build() {
        // 测试隔离契约：并行用例不得互相污染，故测试构建下每次返回独立实例。
        // （生产路径由 `default_prefix_cache() -> process_prefix_cache()` 保证共享。）
        let a = default_prefix_cache();
        let b = default_prefix_cache();
        assert!(
            !Arc::ptr_eq(&a, &b),
            "测试构建下 default_prefix_cache() 必须隔离，避免并行用例互相污染缓存"
        );
    }

    #[test]
    fn save_then_open_roundtrips_entries_and_prefixes() {
        let path = std::env::temp_dir().join(format!("marg_prefix_rt_{}.json", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let c = PrefixCache::new(16);
        c.put(
            1,
            CacheEntry {
                content: "A".into(),
                prompt_tokens: 10,
                completion_tokens: 5,
                last_used_ms: 1,
            },
        );
        c.put(
            2,
            CacheEntry {
                content: "B".into(),
                prompt_tokens: 20,
                completion_tokens: 3,
                last_used_ms: 2,
            },
        );
        assert!(!c.note_prefix(42, 100));
        c.save(&path).expect("落盘应成功");
        // 重新打开（模拟进程重启）
        let c2 = PrefixCache::open(&path);
        assert_eq!(c2.get(1).expect("A 应命中").content, "A");
        assert_eq!(c2.get(2).expect("B 应命中").content, "B");
        assert!(c2.note_prefix(42, 100), "已观测前缀应从落盘恢复");
        assert_eq!(c2.stats().stored_prompt_tokens, 30, "stored token 应恢复");
        let _ = std::fs::remove_file(&path);
    }

    // ---- R46：生产语义路径必须经 EmbeddingProvider（文档 1「语义缓存未接真实 embedding」）----

    /// 取 `marker` 之后第一个函数体（按花括号配对截取，故函数上方的文档注释不计入）
    fn fn_body<'a>(src: &'a str, marker: &str) -> &'a str {
        let at = src.find(marker).expect("marker 必须存在") + marker.len();
        let open = src[at..].find('{').expect("函数应带函数体") + at;
        let mut depth = 0usize;
        for (i, c) in src[open..].char_indices() {
            match c {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        return &src[open..=open + i];
                    }
                }
                _ => {}
            }
        }
        panic!("函数体花括号不配对: {marker}");
    }

    /// 生产接线守卫（有牙）：两处**默认**语义相似度实现都必须经 `EmbeddingProvider`。
    ///
    /// 此前它们分别写死 `LocalNgramEmbedder` / `LocalEmbedding`，于是
    /// `embeddings.backend=model` + `real-embed` 配好了真实嵌入后端，语义缓存却仍然只用
    /// 本地特征哈希——配置形同虚设。改回写死实现，本用例必须失败。
    #[test]
    fn production_semantic_paths_route_through_embedding_provider() {
        let own = include_str!("mod.rs");
        let bloom = include_str!("../agent/bloom_cache.rs");

        let install = fn_body(own, "pub fn install_semantic_layer");
        assert!(
            install.contains("ProviderEmbedder::new()"),
            "install_semantic_layer 必须用 ProviderEmbedder（否则真实嵌入后端配了也不生效）"
        );
        assert!(
            !install.contains("LocalNgramEmbedder"),
            "install_semantic_layer 不得写死本地 n-gram 嵌入器"
        );

        let sim = fn_body(bloom, "pub fn embedding_similarity");
        assert!(
            sim.contains("EmbeddingProvider::global()"),
            "Bloom 语义意图缓存的默认相似度必须走 EmbeddingProvider"
        );
        assert!(
            !sim.contains("LocalEmbedding::"),
            "默认相似度不得直连 LocalEmbedding（否则真实嵌入后端配了也不生效）"
        );

        // ③ 光把嵌入器接对还不够：Tier 2 必须能被显式选入，且 LLM 文本路径必须按选入
        //    选策略——否则语义层在生产里永远走不到（配了真实嵌入也无从生效）。
        assert!(
            install.contains("tier2_opted_in_from_env()"),
            "install_semantic_layer 必须按选入开关决定 Tier 2 是否参与"
        );
        let llm = include_str!("../model/llm.rs");
        let at = llm
            .find("if let Some(layer) = layer {")
            .expect("llm 文本路径应存在 `if let Some(layer) = layer {` 分支");
        let window = &llm[at..(at + 600).min(llm.len())];
        assert!(
            window.contains("text_path_policy("),
            "LLM 文本路径必须用 text_path_policy 决定 Tier 2 是否参与"
        );
        assert!(
            !window.contains("TierPolicy::NormalizedOnly"),
            "LLM 文本路径不得写死 NormalizedOnly（那会让语义层在生产里永远不生效）"
        );
    }

    /// 安装点必须把 Tier 2 开关**落到真实实例**上：`semantic_enabled` 恒等于选入开关。
    ///
    /// - 全套跑（env 未设）：两边都是 false —— 属性仍成立且不因安装顺序而 flaky；
    /// - 单跑 `MARGUERITE_SEMANTIC_CACHE=on cargo test … install_applies_tier2_opt_in_to_the_layer`：
    ///   选入为 true，若安装点漏了 `.with_semantic_enabled(...)`，断言立刻失败（选入形同虚设）。
    #[test]
    fn install_applies_tier2_opt_in_to_the_layer() {
        let exact = Arc::new(PrefixCache::new(8));
        let layer = install_semantic_layer(exact, None);
        assert_eq!(
            layer.semantic_enabled(),
            crate::cache::semantic::tier2_opted_in_from_env(),
            "安装出来的多层缓存必须如实反映 Tier 2 选入开关"
        );
    }
}
