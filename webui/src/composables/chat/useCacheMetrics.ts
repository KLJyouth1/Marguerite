import { ref } from 'vue'
import { useRpcStore } from '@/stores/rpc'

/** `cache.status` 的返回；命中率/覆盖率都是 0..100 的百分数（不是 0..1）。 */
interface CacheStatusPayload {
  /** W5.1 计划字段名（coverage = cache_read / 归一后总输入） */
  cache_coverage_pct?: number
  /** W5.1 计划字段名（合格请求中至少命中一次的比例） */
  request_hit_rate_pct?: number
  /** 网关现役字段名（带 `server_` 前缀；两个拼写都接受，避免版本漂移） */
  server_cache_coverage_pct?: number
  server_cache_request_hit_rate_pct?: number
  /** 本地前缀缓存命中率（独立量纲，仅作对照） */
  client_hit_rate?: number
  /** true = lookups == 0：上面的 0 是「无样本」，不是 0% 命中。 */
  client_hit_rate_nosample?: boolean
  /** 本地精确前缀缓存的实际查找/命中次数（样本量）。 */
  lookups?: number
  hits?: number
  /** 旧口径别名（= coverage）；只有新字段缺席时才用，并显式标 legacy。 */
  server_cache_hit_rate?: number
}

export interface CacheMetrics {
  /** 服务端前缀覆盖 0..100；null = 网关未上报 */
  coveragePct: number | null
  /** 合格请求命中率 0..100；null = 网关未上报 */
  requestHitRatePct: number | null
  /** 本地前缀命中率 0..100；null = 网关未上报 */
  clientHitRatePct: number | null
  /**
   * true = 该路径没有样本（lookups == 0），客户端命中率不是 0% 命中。
   * 新版网关显式给 `client_hit_rate_nosample`；旧网关没有该字段时用同一
   * 响应里的 `lookups == 0` 判定（等价条件，不是从命中率数值反推）。
   */
  clientHitRateNoSample: boolean
  /** 本地前缀查找/命中次数；null = 网关未上报（旧版或方法不可用）。 */
  clientLookups: number | null
  clientHits: number | null
  /** true = 只有旧 `server_cache_hit_rate`，coverage 是别名、请求命中率不可得 */
  legacy: boolean
}

const EMPTY: CacheMetrics = {
  coveragePct: null,
  requestHitRatePct: null,
  clientHitRatePct: null,
  clientHitRateNoSample: false,
  clientLookups: null,
  clientHits: null,
  legacy: false,
}

/** 取第一个有限数值；null/undefined/NaN/Infinity 一律跳过（不编造数字）。 */
function firstFinite(...values: Array<number | undefined>): number | null {
  for (const value of values) {
    if (typeof value === 'number' && Number.isFinite(value)) return value
  }
  return null
}

/**
 * 对话页的缓存指标投影（只读）。
 *
 * 为什么不能合成一个数：服务端前缀覆盖是 **token 占比**，合格请求命中率是
 * **请求占比**，本地前缀命中是网关内 lookups 占比 —— 三者量纲不同，
 * 取最大或加权都会虚报。这里原样分开返回，由 `CacheStrip` 分别展示。
 * 与 `island/game/useEngineBridge` 的口径一致，但只调用 `cache.status` 一个方法。
 */
export function useCacheMetrics() {
  const rpc = useRpcStore()
  const metrics = ref<CacheMetrics>({ ...EMPTY })
  let inflight: Promise<void> | null = null

  async function load(): Promise<void> {
    if (inflight) return inflight
    inflight = (async () => {
      if (rpc.state !== 'connected') {
        metrics.value = { ...EMPTY }
        return
      }
      try {
        const res = await rpc.call<CacheStatusPayload>('cache.status')
        const liveCoverage = firstFinite(res?.cache_coverage_pct, res?.server_cache_coverage_pct)
        const legacyCoverage = firstFinite(res?.server_cache_hit_rate)
        const clientLookups = firstFinite(res?.lookups)
        const clientHits = firstFinite(res?.hits)
        metrics.value = {
          coveragePct: liveCoverage ?? legacyCoverage,
          requestHitRatePct: firstFinite(res?.request_hit_rate_pct, res?.server_cache_request_hit_rate_pct),
          clientHitRatePct: firstFinite(res?.client_hit_rate),
          // 显式标记优先；旧网关没有该字段时 lookups == 0 是同一事实。
          clientHitRateNoSample: res?.client_hit_rate_nosample === true || clientLookups === 0,
          clientLookups,
          clientHits,
          legacy: liveCoverage === null && legacyCoverage !== null,
        }
      } catch {
        // 方法不存在 / 超时：保留 null，由 CacheStrip 显示「不可用」，不编造数字。
        metrics.value = { ...EMPTY }
      } finally {
        inflight = null
      }
    })()
    return inflight
  }

  return { metrics, load }
}
