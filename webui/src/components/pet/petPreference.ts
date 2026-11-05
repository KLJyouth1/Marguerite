/**
 * 桌宠显示偏好的唯一真源（DesktopPet 与设置面板共用，禁止两处各写一份判据）。
 *
 * 语义：
 * - 桌面端（宽 > 768）缺省开启；
 * - 移动端（宽 <= 768）缺省关闭，但用户在设置里手动开启后以显式值为准；
 * - 只有显式写过 'false' 才算关闭，避免旧版本「从未设置 = 关闭」的回归。
 */
export const PET_ENABLED_KEY = 'pet.desktopEnabled'
export const PET_MOBILE_MAX_WIDTH = 768

export function isMobilePetViewport(width: number): boolean {
  return width <= PET_MOBILE_MAX_WIDTH
}

function currentViewportWidth(): number {
  return typeof window !== 'undefined' && typeof window.innerWidth === 'number'
    ? window.innerWidth
    : PET_MOBILE_MAX_WIDTH + 1
}

export function defaultPetEnabled(isMobile = isMobilePetViewport(currentViewportWidth())): boolean {
  return !isMobile
}

type ReadableStorage = Pick<Storage, 'getItem'>
type WritableStorage = Pick<Storage, 'setItem'>

function browserStorage(): Storage | null {
  try {
    return typeof localStorage !== 'undefined' ? localStorage : null
  } catch {
    return null
  }
}

export function readPetEnabled(
  storage: ReadableStorage | null = browserStorage(),
  isMobile = isMobilePetViewport(currentViewportWidth()),
): boolean {
  try {
    const raw = storage?.getItem(PET_ENABLED_KEY)
    if (raw === null || raw === undefined) return defaultPetEnabled(isMobile)
    return raw !== 'false'
  } catch {
    return defaultPetEnabled(isMobile)
  }
}

export function writePetEnabled(
  enabled: boolean,
  storage: WritableStorage | null = browserStorage(),
): void {
  storage?.setItem(PET_ENABLED_KEY, String(enabled))
  // 同窗口不触发 storage 事件：手动广播，让已挂载的 DesktopPet 立即换态。
  if (typeof window !== 'undefined' && typeof StorageEvent !== 'undefined') {
    window.dispatchEvent(new StorageEvent('storage', { key: PET_ENABLED_KEY }))
  }
}
