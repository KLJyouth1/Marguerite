/**
 * 演示页挂载入口（M0 截图/手工验收用，不接 App.vue）。
 *
 * 浏览器里可以直接：
 *   const m = await import('/src/components/shell/shellM0Demo.ts')
 *   document.body.innerHTML = ''
 *   m.mountShellM0Demo(document.body, { viewportWidth: innerWidth, viewportHeight: innerHeight })
 */
import { createApp, type App } from 'vue'
import i18n from '@/i18n'
import ShellM0Demo from './ShellM0Demo.vue'
import type { ShellDockMode } from '@/composables/shell/shellLayout'

export interface ShellM0DemoOptions {
  viewportWidth?: number
  viewportHeight?: number
  dockMode?: ShellDockMode
}

export function mountShellM0Demo(
  target: HTMLElement,
  options: ShellM0DemoOptions = {},
): App {
  // 演示页只用到本模块自带的中文回退词表，不依赖 zh-Hans locale chunk 是否已加载。
  i18n.global.locale.value = 'zh-Hans'
  if (typeof document !== 'undefined') {
    document.body.style.margin = '0'
  }
  const app = createApp(ShellM0Demo, {
    viewportWidth: options.viewportWidth ?? window.innerWidth,
    viewportHeight: options.viewportHeight ?? window.innerHeight,
    dockMode: options.dockMode ?? 'expanded',
  })
  app.use(i18n)
  app.mount(target)
  return app
}
