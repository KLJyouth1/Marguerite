/**
 * WebGL 能力探测（唯一真源）。
 *
 * 原属桌宠模块（`components/pet/detectPetRuntime.ts`）；桌宠改为纯 SVG/CSS 的 Mallow 后
 * 不再需要它，但三维场景（岛屿、设备孪生）仍要靠它决定特效预算，故独立成 utils。
 *
 * 诚实边界：这里只判定「能不能拿到硬件加速上下文」，用来调节特效开销（粒子数、模糊半径），
 * 不代表画面内容会缺失——无 WebGL 时调用方必须回退到不依赖 GPU 的渲染路径。
 */

/** 探测 canvas 是否支持 WebGL（尝试真实创建上下文，避免误报） */
export function detectWebGL(): 'webgl2' | 'webgl1' | 'none' {
  if (typeof document === 'undefined' || typeof document.createElement !== 'function') {
    return 'none'
  }
  try {
    const canvas = document.createElement('canvas')
    const attrs: WebGLContextAttributes = { failIfMajorPerformanceCaveat: true }
    const gl2 = canvas.getContext('webgl2', attrs)
    if (gl2) return 'webgl2'
    const gl1 = canvas.getContext('webgl', attrs) || (canvas.getContext('experimental-webgl') as unknown as WebGLRenderingContext | null)
    if (gl1) return 'webgl1'
  } catch {
    /* 上下文创建抛错 → 视为无 WebGL */
  }
  return 'none'
}
