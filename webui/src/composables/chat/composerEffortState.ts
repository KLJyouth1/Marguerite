/**
 * 思考档的「来源」单一事实源。
 *
 * 为什么不再用一个布尔 `effortManual`：
 *   1. 用户显式拖动滑块 → 必须优先于 Long/Code 自动升档；
 *   2. 模型能力归一化（如始终思考模型 off→lowest）→ 是系统写入，**不得**关闭自动升档；
 *   3. 旧 localStorage 键迁移 → 只能证明「存过值」，不能证明用户手动选过。
 *
 * 三者混在一个布尔里，就会出现「用户从没动过滑块，自动升档却永久失效」的静默故障。
 */
import { effortFromThinking, isEffortLevel, type EffortLevel } from '@/types/effort'

export type ComposerEffortOrigin = 'unset' | 'user' | 'normalized' | 'legacy'

/** 档位本身（新键）。 */
export const COMPOSER_EFFORT_KEY = 'chat.composer.effort'
/** 档位来源标记（新键）：区分用户显式选择 / 系统归一化 / 旧数据迁移。 */
export const COMPOSER_EFFORT_ORIGIN_KEY = 'chat.composer.effort.origin'
/** 旧二值键：仅用于一次性迁移，迁移后删除，不再参与判定。 */
export const LEGACY_COMPOSER_THINKING_KEY = 'chat.composer.thinking'

type StorageLike = Pick<Storage, 'getItem' | 'setItem' | 'removeItem'>

export interface ComposerEffortState {
  level: EffortLevel
  origin: ComposerEffortOrigin
  /** 本次读取是否执行了「旧键 → 来源标记」的一次性迁移。 */
  migrated: boolean
}

export function isEffortOrigin(value: string | null): value is ComposerEffortOrigin {
  return value === 'unset' || value === 'user' || value === 'normalized' || value === 'legacy'
}

/**
 * 只有「用户显式选过档」才允许钉死当前值。
 * 归一化、旧数据迁移、从未设置都必须保持自动升档可用。
 */
export function isManualEffortOrigin(origin: ComposerEffortOrigin): boolean {
  return origin === 'user'
}

/**
 * 读取初始档位与来源，并执行一次性迁移。
 *
 * 迁移规则：旧键存在但来源标记缺失 → 记为 `legacy` 并写入来源标记。
 * `legacy` **不是**用户手动选择，因此 Long/Code 仍会自动升 deep。
 */
export function readComposerEffortState(storage: StorageLike): ComposerEffortState {
  let storedLevel: string | null = null
  let legacyThinking: string | null = null
  let storedOrigin: string | null = null
  try {
    storedLevel = storage.getItem(COMPOSER_EFFORT_KEY)
    legacyThinking = storage.getItem(LEGACY_COMPOSER_THINKING_KEY)
    storedOrigin = storage.getItem(COMPOSER_EFFORT_ORIGIN_KEY)
  } catch (error) {
    // localStorage 不可用（隐私模式/配额满）→ 默认档位，不阻断输入。留痕供诊断。
    console.warn('[composer-effort] localStorage 不可读，档位按默认值处理', error)
    return { level: 'normal', origin: 'unset', migrated: false }
  }

  const level: EffortLevel = storedLevel && isEffortLevel(storedLevel)
    ? storedLevel
    : legacyThinking === 'true'
      ? effortFromThinking(true)
      : 'normal'

  if (isEffortOrigin(storedOrigin)) {
    return { level, origin: storedOrigin, migrated: false }
  }

  if (storedLevel !== null || legacyThinking !== null) {
    try {
      storage.setItem(COMPOSER_EFFORT_ORIGIN_KEY, 'legacy')
      // 迁移后旧键不再参与判定，避免下次再被误判为「用户手动」。
      storage.removeItem(LEGACY_COMPOSER_THINKING_KEY)
    } catch (error) {
      // 写不进去就只在本次会话按 legacy 处理，功能不降级。留痕供诊断。
      console.warn('[composer-effort] 迁移标记写入失败，本次会话按 legacy 处理', error)
    }
    return { level, origin: 'legacy', migrated: true }
  }

  return { level, origin: 'unset', migrated: false }
}
