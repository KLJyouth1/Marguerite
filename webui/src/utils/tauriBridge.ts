/**
 * Tauri 桌面壳桥接（非响应式工具）：`platform/desktopBridge` 之上的薄适配层。
 *
 * 判据只在 `desktopBridge.detectDesktop()` 一处实现（`window.__TAURI__` 的
 * `core.invoke` / `invoke` 两种形态、以及 `window.MargueriteDesktop` 的宿主注入），
 * 本文件只保留既有导出名与签名，调用方不感知检测逻辑。
 *
 * 为什么必须"动态取"而不能静态 import：
 * web 包**没有**安装 `@tauri-apps/api` —— `components/shell/TitleBarControls.vue` 的注释
 * 已明确记载，`import('@tauri-apps/api/window')` 会让 `vite build` 直接失败。
 * 因此沿用仓内既有做法（`views/PetOverlayView.vue`）：从 `window.__TAURI__` /
 * `window.__TAURI_INTERNALS__` 上拿全局对象，再挑出 `invoke`。
 *
 * 契约：`getTauriInvoke()` 返回 `undefined` 表示"当前不在桌面壳里"（浏览器形态）。
 * 调用方应据此**隐藏入口**，而不是发起一个必然失败的调用、再把报错甩给用户。
 */

import {
  detectDesktop,
  getDesktopInvoke,
  invokeDesktop,
  type DesktopInvoke,
} from '@/platform/desktopBridge'

export type TauriInvoke = DesktopInvoke

/** 当前是否运行在 Tauri 桌面壳里（判据统一委托 `detectDesktop`）。 */
export function isDesktopShell(): boolean {
  return detectDesktop().available
}

/** 取 `invoke`；不在桌面壳里返回 `undefined`。 */
export function getTauriInvoke(): TauriInvoke | undefined {
  if (!getDesktopInvoke()) return undefined
  return (cmd, args) => invokeDesktop(cmd, args)
}
