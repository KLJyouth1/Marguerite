import { afterEach, beforeEach, describe, expect, it } from 'vitest'

import {
  PET_CLICKABLE_SELECTORS,
  PET_CONTROL_CLEARANCE,
  PET_DODGE_SELECTORS,
  petOccludesProtected,
  petViolatesControlClearance,
  rectIntersects,
  type RectLike,
} from './petOcclusion'
import source from './petOcclusion.ts?raw'
import petComponent from './DesktopPet.vue?raw'

// DOM 探测（hasBlockingOverlay / petOverlapsContent）不在 node 环境里伪造：
// 它们依赖真实布局与 getComputedStyle，由浏览器验收覆盖。这里只守纯几何判定。
describe('petOcclusion geometry', () => {
  it('detects rectangle intersections', () => {
    const pet = { left: 100, top: 100, right: 268, bottom: 286 }
    expect(rectIntersects(pet, { left: 260, top: 120, right: 400, bottom: 240 })).toBe(true)
    expect(rectIntersects(pet, { left: 300, top: 120, right: 400, bottom: 240 })).toBe(false)
  })

  it('honours the safety padding', () => {
    const pet = { left: 100, top: 100, right: 268, bottom: 286 }
    expect(rectIntersects(pet, { left: 270, top: 120, right: 400, bottom: 240 })).toBe(false)
    expect(rectIntersects(pet, { left: 270, top: 120, right: 400, bottom: 240 }, 8)).toBe(true)
  })

  it('treats edge-touching rectangles as non-overlapping', () => {
    const pet = { left: 100, top: 100, right: 268, bottom: 286 }
    expect(rectIntersects(pet, { left: 268, top: 100, right: 400, bottom: 286 })).toBe(false)
    expect(rectIntersects(pet, { left: 100, top: 286, right: 268, bottom: 400 })).toBe(false)
  })
})

// 产品决策锚点：列表/KPI 页选择「隐藏」而不是「自动挪位」。
// 这条测试同时锁住理由注释与关键保护区，防止后人把隐藏当 bug 改回去。
describe('dense-page pet policy', () => {
  it('documents why dense pages hide the pet instead of relocating it', () => {
    expect(source).toMatch(/列表 \/ KPI 页的策略是\*\*隐藏，不是挪位\*\*/)
    expect(source).toMatch(/不要把这里的隐藏当成 bug 改成「自动挪位」/)
  })

  it('keeps the list and usage stages in the keep-out set', () => {
    expect(source).toContain("'.hub-list'")
    expect(source).toContain("'.usage-stage'")
    expect(source).toContain("'.stat-row'")
    expect(source).toContain("'.usage-table-wrap'")
  })
})

describe('dodge rule (pet vs interactive / body text)', () => {
  /**
   * 半透明让位（petOccludesProtected）的判定用假 window + 假元素树来验：
   * 压住可交互控件、状态条、首屏正文块 → 让位；其余一律原样。
   * 让位动作（is-dodging → 0.28 + 让出指针）由 DesktopPet 的浏览器验收覆盖。
   */

  const PET_RECT: RectLike = { left: 1000, top: 600, right: 1168, bottom: 786 }

  interface FakeEl {
    selector: string
    rect: RectLike
    display?: string
    visibility?: string
    opacity?: string
    inPet?: boolean
  }

  function fakeEl(input: FakeEl): Element {
    const el = {
      __selector: input.selector,
      __rect: input.rect,
      __style: {
        display: input.display ?? 'block',
        visibility: input.visibility ?? 'visible',
        opacity: input.opacity ?? '1',
      },
      getBoundingClientRect() {
        const r = input.rect
        return { ...r, width: r.right - r.left, height: r.bottom - r.top, x: r.left, y: r.top }
      },
      closest(selector: string) {
        return input.inPet && selector === '.desktop-pet' ? ({} as Element) : null
      },
    }
    return el as unknown as Element
  }

  function fakeRoot(elements: Element[]): ParentNode {
    return {
      querySelectorAll(selector: string) {
        return elements.filter(el => (el as unknown as { __selector: string }).__selector === selector)
      },
    } as unknown as ParentNode
  }

  const originalWindow = (globalThis as { window?: unknown }).window

  beforeEach(() => {
    ;(globalThis as { window?: unknown }).window = {
      innerWidth: 1440,
      innerHeight: 900,
      getComputedStyle(el: Element) {
        const s = (el as unknown as { __style: Record<string, string> }).__style
        return { display: s.display, visibility: s.visibility, opacity: s.opacity }
      },
    }
  })

  afterEach(() => {
    ;(globalThis as { window?: unknown }).window = originalWindow
  })

  it('压住按钮 → 让位', () => {
    const button = fakeEl({ selector: 'button', rect: { left: 1020, top: 640, right: 1120, bottom: 676 } })
    expect(petOccludesProtected(PET_RECT, fakeRoot([button]))).toBe(true)
  })

  it('按钮在远处 → 原样', () => {
    const button = fakeEl({ selector: 'button', rect: { left: 200, top: 120, right: 300, bottom: 156 } })
    expect(petOccludesProtected(PET_RECT, fakeRoot([button]))).toBe(false)
  })

  it('首屏正文块（.empty-state）被压住 → 让位', () => {
    const block = fakeEl({ selector: '.empty-state', rect: { left: 900, top: 500, right: 1200, bottom: 800 } })
    expect(petOccludesProtected(PET_RECT, fakeRoot([block]))).toBe(true)
  })

  it('状态/告警文字条（role=status / alert）被压住 → 让位', () => {
    const status = fakeEl({ selector: '[role="status"]', rect: { left: 1040, top: 620, right: 1300, bottom: 656 } })
    const alert = fakeEl({ selector: '[role="alert"]', rect: { left: 1040, top: 700, right: 1300, bottom: 736 } })
    expect(petOccludesProtected(PET_RECT, fakeRoot([status]))).toBe(true)
    expect(petOccludesProtected(PET_RECT, fakeRoot([alert]))).toBe(true)
  })

  it('普通段落不在名单里 → 不为此常亮让位（边界：不做全文扫描）', () => {
    const paragraph = fakeEl({ selector: 'p', rect: PET_RECT })
    expect(petOccludesProtected(PET_RECT, fakeRoot([paragraph]))).toBe(false)
    expect(PET_DODGE_SELECTORS.includes('p' as never)).toBe(false)
  })

  it('不可见控件（display:none / visibility:hidden / opacity:0）不算遮挡', () => {
    const hidden = fakeEl({ selector: 'button', rect: PET_RECT, display: 'none' })
    const invisible = fakeEl({ selector: 'button', rect: PET_RECT, visibility: 'hidden' })
    const transparent = fakeEl({ selector: 'button', rect: PET_RECT, opacity: '0' })
    expect(petOccludesProtected(PET_RECT, fakeRoot([hidden, invisible, transparent]))).toBe(false)
  })

  it('桌宠自身控件（能力卡按钮）不算遮挡源', () => {
    const ownButton = fakeEl({ selector: 'button', rect: PET_RECT, inPet: true })
    expect(petOccludesProtected(PET_RECT, fakeRoot([ownButton]))).toBe(false)
  })

  it('留 8px 缓冲：贴边 4px 也算压住，隔开 12px 不算', () => {
    const touching = fakeEl({ selector: 'button', rect: { left: 1172, top: 640, right: 1272, bottom: 676 } })
    const clear = fakeEl({ selector: 'button', rect: { left: 1180, top: 640, right: 1280, bottom: 676 } })
    expect(petOccludesProtected(PET_RECT, fakeRoot([touching]))).toBe(true)
    expect(petOccludesProtected(PET_RECT, fakeRoot([clear]))).toBe(false)
  })
})

/*
 * 让位时的「出路」契约：整只让出指针，但必须留一小块能抓住的把手，
 * 否则桌宠在遮挡页面上既挡不住内容、也挪不走（用户体验是死的）。
 * 命中测试与拖拽行为由浏览器验收覆盖；这里锁住实现不被静默删除。
 */
describe('dodge escape hatch (drag handle)', () => {
  it('只在 is-dodging 时渲染把手', () => {
    expect(petComponent).toMatch(/v-if="dodging"[\s\S]{0,160}class="desktop-pet__handle"/)
  })

  it('让位时根节点让出指针，透明度只压视觉层（把手保持清晰）', () => {
    expect(petComponent).toMatch(
      /\.desktop-pet\.is-dodging[^{]*\{[^}]*pointer-events:\s*none/,
    )
    expect(petComponent).toMatch(
      /\.desktop-pet\.is-dodging[^{]*>\s*:not\(\.desktop-pet__handle\)\s*\{[^}]*opacity:\s*0\.28/,
    )
    // 根节点整体降透明度会让把手一起淡掉，这条守卫防止改回去。
    const rootRule = petComponent.match(/\.desktop-pet\.is-dodging[^{]*\{\s*([^}]*)\}/)
    expect(rootRule?.[1] ?? '').not.toMatch(/opacity/)
  })

  it('把手上保留指针事件（唯一可命中的小块）', () => {
    expect(petComponent).toMatch(
      /\.desktop-pet\.is-dodging[^{]*\.desktop-pet__handle\s*\{[^}]*pointer-events:\s*auto/,
    )
  })

  it('拖走之后位置落盘并按新落点重算让位', () => {
    expect(petComponent).toContain('@pointerdown="onPointerDown"')
    expect(petComponent).toContain('persistPosition()')
    expect(petComponent).toMatch(/watch\(pos,[\s\S]{0,80}scheduleParkingEvaluation\(\)/)
  })
})

/*
 * 硬规则（2026-11-12）：任何可点击控件周围 24px 内不得出现桌宠或其气泡。
 *
 * 与上面的「压住才半透明让位」不同：这里是**外扩判定 + 整只隐藏**，
 * 且不依赖宠物自己挪位（挪位只是把遮挡换了个位置）。审计里宠物压住
 * MCP Refresh / overview 健康卡，就是缺这条规则。
 */
describe('24px control clearance', () => {
  const PET: RectLike = { left: 1000, top: 600, right: 1168, bottom: 786 }

  interface ClearanceEl {
    selector: string
    rect: RectLike
    display?: string
    inPet?: boolean
  }

  function fakeEl(input: ClearanceEl): Element {
    return {
      __selector: input.selector,
      __style: { display: input.display ?? 'block', visibility: 'visible', opacity: '1' },
      getBoundingClientRect() {
        const r = input.rect
        return { ...r, width: r.right - r.left, height: r.bottom - r.top, x: r.left, y: r.top }
      },
      closest(selector: string) {
        return input.inPet && selector === '.desktop-pet' ? ({} as Element) : null
      },
    } as unknown as Element
  }

  function fakeRoot(elements: Element[]): ParentNode {
    return {
      querySelectorAll(selector: string) {
        return elements.filter(el => (el as unknown as { __selector: string }).__selector === selector)
      },
    } as unknown as ParentNode
  }

  const g = globalThis as { window?: unknown; document?: unknown }
  const originalWindow = g.window
  const originalDocument = g.document

  beforeEach(() => {
    g.window = {
      innerWidth: 1440,
      innerHeight: 900,
      getComputedStyle(el: Element) {
        const s = (el as unknown as { __style: Record<string, string> }).__style
        return { display: s.display, visibility: s.visibility, opacity: s.opacity }
      },
    }
    // collectVisibleRects 以 `typeof document` 作为「有布局可量」的门；
    // node 环境没有 document，这里给一个空壳即可（查询走传入的 fakeRoot）。
    g.document = {}
  })

  afterEach(() => {
    g.window = originalWindow
    g.document = originalDocument
  })

  it('常量就是 24px（规则本身可审）', () => {
    expect(PET_CONTROL_CLEARANCE).toBe(24)
  })

  it('间隔 23px 判违规，24px 判合规（边界含等号）', () => {
    const within23 = fakeEl({
      selector: 'button',
      rect: { left: PET.right + 23, top: 640, right: PET.right + 123, bottom: 676 },
    })
    const exactly24 = fakeEl({
      selector: 'button',
      rect: { left: PET.right + 24, top: 640, right: PET.right + 124, bottom: 676 },
    })
    expect(petViolatesControlClearance(PET, fakeRoot([within23]))).toBe(true)
    expect(petViolatesControlClearance(PET, fakeRoot([exactly24]))).toBe(false)
  })

  it('上下左右四个方向都按 24px 外扩判定', () => {
    const above = fakeEl({
      selector: 'button',
      rect: { left: 1050, top: PET.top - 20, right: 1150, bottom: PET.top - 20 + 36 },
    })
    const left = fakeEl({
      selector: 'button',
      rect: { left: PET.left - 20 - 100, top: 660, right: PET.left - 20, bottom: 696 },
    })
    expect(petViolatesControlClearance(PET, fakeRoot([above]))).toBe(true)
    expect(petViolatesControlClearance(PET, fakeRoot([left]))).toBe(true)
  })

  it('role=tab / switch / checkbox / radio / option 也算可点击控件', () => {
    for (const role of ['tab', 'switch', 'checkbox', 'radio', 'option']) {
      const selector = `[role="${role}"]`
      expect(PET_CLICKABLE_SELECTORS.includes(selector as never)).toBe(true)
      const control = fakeEl({ selector, rect: { left: PET.right + 8, top: 660, right: PET.right + 60, bottom: 690 } })
      expect(petViolatesControlClearance(PET, fakeRoot([control]))).toBe(true)
    }
  })

  it('不可见控件不触发停靠（display:none）', () => {
    const hidden = fakeEl({
      selector: 'button',
      rect: { left: PET.right + 4, top: 640, right: PET.right + 104, bottom: 676 },
      display: 'none',
    })
    expect(petViolatesControlClearance(PET, fakeRoot([hidden]))).toBe(false)
  })

  it('桌宠自身的按钮（脉冲条/菜单）不算遮挡源', () => {
    const own = fakeEl({
      selector: 'button',
      rect: { left: PET.right - 40, top: 700, right: PET.right - 8, bottom: 730 },
      inPet: true,
    })
    expect(petViolatesControlClearance(PET, fakeRoot([own]))).toBe(false)
  })

  it('DesktopPet 的停放判定真的调用它（不是只写在工具文件里）', () => {
    expect(petComponent).toContain('petViolatesControlClearance(rect)')
  })

  it('桌宠占位矩形并入了气泡外框（气泡也算遮挡面积）', () => {
    expect(petComponent).toMatch(/function petClientRect[\s\S]{0,1600}\.pet-bubble/)
  })
})
