/**
 * 桌宠能力卡的摆放（纯函数）。
 *
 * 桌宠本身已被 `petSafeBox` 夹在安全区内；能力卡从桌宠边缘弹出，
 * 因此必须按**真实视口**决定朝上 / 朝左 / 朝右，放不下就不弹（返回 `none`），
 * 而不是硬塞一个越界的面板。
 *
 * 只计算位置，不改任何层级 token；卡片自身仍用 `--layer-pet-menu`。
 */

export type PetCardPlacement = 'top' | 'left' | 'right' | 'none'
export type PetCardAlign = 'start' | 'center' | 'end'

export interface PetCardPlacementInput {
  petX: number
  petY: number
  petW: number
  petH: number
  viewW: number
  viewH: number
  cardW: number
  cardH: number
  /** 与桌宠边缘的间距。 */
  gap?: number
  /** 与视口边缘的最小留白。 */
  margin?: number
  /** 顶栏下沿（卡片不得压住应用 chrome）；缺省 = margin。 */
  safeTop?: number
  /** 侧栏右沿（卡片不得压住导航）；缺省 = margin。 */
  safeLeft?: number
}

export interface PetCardLayout {
  placement: PetCardPlacement
  align: PetCardAlign
}

export const PET_CARD_GAP = 8
export const PET_CARD_MARGIN = 8

function overflowLeft(centerX: number, cardW: number, margin: number): boolean {
  return centerX - cardW / 2 < margin
}

function overflowRight(centerX: number, cardW: number, viewW: number, margin: number): boolean {
  return centerX + cardW / 2 > viewW - margin
}

export function choosePetCardLayout(input: PetCardPlacementInput): PetCardLayout {
  const {
    petX,
    petY,
    petW,
    viewW,
    viewH,
    cardW,
    cardH,
  } = input
  const gap = input.gap ?? PET_CARD_GAP
  const margin = input.margin ?? PET_CARD_MARGIN
  const safeTop = input.safeTop ?? margin
  const safeLeft = input.safeLeft ?? margin
  const centerX = petX + petW / 2

  const alignForTop: PetCardAlign = overflowLeft(centerX, cardW, margin)
    ? 'start'
    : overflowRight(centerX, cardW, viewW, margin)
      ? 'end'
      : 'center'

  const above = petY - gap - cardH >= safeTop
  const left = petX - gap - cardW >= safeLeft
  const right = petX + petW + gap + cardW <= viewW - margin

  if (above) return { placement: 'top', align: alignForTop }
  if (left) return { placement: 'left', align: 'start' }
  if (right) return { placement: 'right', align: 'start' }
  // 视口过小（如 390 宽竖屏）时不要硬塞：调用方据此不渲染卡片。
  void viewH
  return { placement: 'none', align: 'start' }
}
