/**
 * `quantum-mark.js`（brand/quantum 的框架无关实现）的类型声明。
 * 该文件是 JS（tsconfig 未开 allowJs），因此从 TS 侧引用时需要这份声明。
 */
export interface QuantumMarkInstance {
  canvas: HTMLCanvasElement
  setPreset(next: string): void
  setTheme(next: string): void
  setPaused(next: boolean): void
  renderStatic(t?: number): void
  resize(): void
  destroy(): void
}

export interface QuantumMarkOptions {
  preset?: string
  theme?: string
  paused?: boolean
  seed?: number
  size?: number
  staticTime?: number
  label?: string
}

export declare function createQuantumMark(
  canvas: HTMLCanvasElement,
  options?: QuantumMarkOptions,
): QuantumMarkInstance

export declare const PRESETS: Record<string, { size: number; count: number }>
export declare const CYCLE: number
export declare const COLLAPSE_T: number

declare global {
  interface Window {
    QuantumMarguerite?: {
      PRESETS: typeof PRESETS
      CYCLE: typeof CYCLE
      COLLAPSE_T: typeof COLLAPSE_T
      createQuantumMark: typeof createQuantumMark
    }
  }
}
