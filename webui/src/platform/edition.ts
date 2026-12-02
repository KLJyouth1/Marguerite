/**
 * 发行版通道的前端解析。
 *
 * 真源：`gui/src-tauri/src/edition.rs`（`Edition::channel`）。前端只消费壳下发的
 * `buildChannel`（`app_version_info` 的只读投影），不新增运行期开关。
 *
 * 界面文案不在这里：六语言键见 `locales/*.json`
 * （`shell.window.channelInternal`、`setup.runtime.license.internal*`、
 * `splashPage.channelInternal`）。
 */
import type { LicenseBuildChannel, Platform } from './types'

/**
 * 同一个 platform 实例只读取一次：通道是构建期常量，多处消费不必重复走 IPC。
 */
const channelReads = new WeakMap<Platform, Promise<LicenseBuildChannel>>()

/**
 * 读取壳下发的通道。
 *
 * 读不到时按 `public` 处理：这条兜底保证老壳（没有 `getBuildChannel`）行为与改动前
 * 完全一致，不代表任何「运行期切换内测」的能力。
 */
export function resolveBuildChannel(platform: Platform): Promise<LicenseBuildChannel> {
  const read = platform.license.getBuildChannel
  if (typeof read !== 'function') return Promise.resolve('public')
  const cached = channelReads.get(platform)
  if (cached) return cached
  const pending = (async (): Promise<LicenseBuildChannel> => {
    try {
      return await read()
    } catch {
      console.warn('[F10] swallowed error at webui/src/platform/edition.ts:32')
      return 'public'
    }
  })()
  channelReads.set(platform, pending)
  return pending
}
