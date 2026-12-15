<template>
  <!-- 移动端伴侣 PWA 的两个入口，共用一条贴顶的浮层：
       ① 离线条：网络断开时明确说「只读、未连接」，而不是让界面沉默；
       ② 安装提示：可关闭（关一次记一辈子，localStorage 只有 1 个布尔位）。
       贴顶而不是贴底：贴底会压住 ChatView 的输入框，而安装提示恰恰出现在
       用户最可能打字的会话页。 -->
  <div v-if="offline || installVisible" class="pwa-dock">
    <p v-if="offline" class="pwa-offline" role="status" aria-live="polite">
      <span class="pwa-offline__dot" aria-hidden="true"></span>
      <b class="pwa-offline__title">{{ t('pwa.offlineTitle') }}</b>
      <span class="pwa-offline__hint">{{ t('pwa.offlineHint') }}</span>
    </p>

    <section v-if="installVisible" class="pwa-install" :aria-label="t('pwa.installTitle')">
      <span class="pwa-install__mark" aria-hidden="true"><Icon name="download" :size="15" /></span>
      <span class="pwa-install__copy">
        <b class="pwa-install__title">{{ t('pwa.installTitle') }}</b>
        <span class="pwa-install__hint">{{ t('pwa.installHint') }}</span>
      </span>
      <button type="button" class="pwa-install__cta" @click="install">
        {{ t('pwa.installAction') }}
      </button>
      <button
        type="button"
        class="pwa-install__dismiss"
        :aria-label="t('pwa.dismiss')"
        :title="t('pwa.dismiss')"
        @click="dismiss"
      >
        <span aria-hidden="true">×</span>
      </button>
    </section>
  </div>
</template>

<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import Icon from './Icon.vue'
import {
  isInstallDismissed,
  rememberInstallDismissed,
  type InstallPromptEvent,
} from '@/pwa/installPrompt'

const { t } = useI18n()

// 离线是「当前事实」，不是可关闭的提示：网络恢复（online 事件）自动收起。
const offline = ref(typeof navigator !== 'undefined' && navigator.onLine === false)
// beforeinstallprompt 只能被延迟一次；存住事件本身，用户点「安装」时再 prompt()。
const installEvent = shallowRef<InstallPromptEvent | null>(null)
const installVisible = ref(false)

function storage(): Storage | null {
  try {
    return window.localStorage
  } catch {
    return null
  }
}

function syncNetwork(): void {
  offline.value = navigator.onLine === false
}

function onVisibilityChange(): void {
  if (!document.hidden) syncNetwork()
}

function onBeforeInstall(event: Event): void {
  // 接管 Chromium 自带的迷你信息条，把入口收进自己的外壳里。
  event.preventDefault()
  installEvent.value = event as InstallPromptEvent
  installVisible.value = !isInstallDismissed(storage())
}

function onInstalled(): void {
  installEvent.value = null
  installVisible.value = false
}

async function install(): Promise<void> {
  const event = installEvent.value
  if (!event) return
  await event.prompt()
  const choice = await event.userChoice?.catch(() => null)
  installEvent.value = null
  installVisible.value = false
  if (choice?.outcome === 'accepted') rememberInstallDismissed(storage())
}

function dismiss(): void {
  rememberInstallDismissed(storage())
  installVisible.value = false
}

onMounted(() => {
  window.addEventListener('online', syncNetwork)
  window.addEventListener('offline', syncNetwork)
  window.addEventListener('beforeinstallprompt', onBeforeInstall)
  window.addEventListener('appinstalled', onInstalled)
  // bfcache 恢复 / 标签页重新可见时，onLine 可能已经变了但没有事件（例如离线时
  // 后退回到这一页）：补一次同步，避免「明明断网却没有离线条」。
  window.addEventListener('pageshow', syncNetwork)
  document.addEventListener('visibilitychange', onVisibilityChange)
})

onBeforeUnmount(() => {
  window.removeEventListener('online', syncNetwork)
  window.removeEventListener('offline', syncNetwork)
  window.removeEventListener('beforeinstallprompt', onBeforeInstall)
  window.removeEventListener('appinstalled', onInstalled)
  window.removeEventListener('pageshow', syncNetwork)
  document.removeEventListener('visibilitychange', onVisibilityChange)
})
</script>

<style scoped>
/* 浮层本身不吃点击（只有卡片/条可点），贴在 topbar 之下，不压输入框。 */
.pwa-dock {
  display: flex;
  flex-direction: column;
  gap: var(--mv-sp-2);
  left: 50%;
  pointer-events: none;
  position: fixed;
  top: calc(var(--mv-topbar) + var(--mv-sp-2));
  transform: translateX(-50%);
  width: min(calc(100% - var(--mv-sp-5)), 30rem);
  z-index: 61;
}

.pwa-dock > * {
  pointer-events: auto;
}

@media (min-width: 769px) {
  /* 桌面没有底部 tabbar：把浮层放到右下角，别压住顶部的路由标签与动作区。 */
  .pwa-dock {
    bottom: var(--mv-sp-4);
    left: auto;
    right: var(--mv-sp-4);
    top: auto;
    transform: none;
  }
}

/* 离线条：一行说清「断网 + 只读」，不铺满、不闪烁。 */
.pwa-offline {
  align-items: center;
  backdrop-filter: blur(var(--mv-glass-blur));
  background: color-mix(in srgb, var(--mv-ink-250) 88%, transparent);
  border: 1px solid var(--mv-hairline-strong);
  border-radius: var(--mv-r-pill);
  box-shadow: var(--mv-elev-2);
  color: var(--mv-text-mid);
  display: flex;
  font-size: var(--mv-fs-xs);
  gap: var(--mv-sp-2);
  line-height: var(--mv-lh-snug);
  margin: 0;
  padding: var(--mv-sp-2) var(--mv-sp-4);
}

.pwa-offline__dot {
  background: var(--mv-chan-warn);
  border-radius: var(--mv-r-pill);
  flex: none;
  height: var(--mv-sp-2);
  width: var(--mv-sp-2);
}

.pwa-offline__title {
  color: var(--mv-text-hi);
  font-weight: 600;
  white-space: nowrap;
}

.pwa-offline__hint {
  min-width: 0;
}

/* 安装提示：mark + 两行文案 + 主按钮 + 关闭。 */
.pwa-install {
  align-items: center;
  background: color-mix(in srgb, var(--mv-ink-150) 94%, transparent);
  border: 1px solid var(--mv-hairline-strong);
  border-radius: var(--mv-r-card);
  box-shadow: var(--mv-elev-2);
  color: var(--mv-text-mid);
  display: grid;
  font-size: var(--mv-fs-xs);
  gap: var(--mv-sp-3);
  grid-template-columns: auto minmax(0, 1fr) auto auto;
  padding: var(--mv-sp-3);
}

.pwa-install__mark {
  align-items: center;
  background: color-mix(in srgb, var(--mv-chan-info) 16%, transparent);
  border-radius: var(--mv-r-sm);
  color: var(--mv-chan-info);
  display: inline-flex;
  height: var(--mv-sp-6);
  justify-content: center;
  width: var(--mv-sp-6);
}

.pwa-install__copy {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}

.pwa-install__title {
  color: var(--mv-text-hi);
  font-size: var(--mv-fs-sm);
  font-weight: 600;
}

.pwa-install__hint {
  line-height: var(--mv-lh-snug);
}

.pwa-install__cta {
  background: color-mix(in srgb, var(--mv-chan-accent) 16%, transparent);
  border: 1px solid color-mix(in srgb, var(--mv-chan-accent) 46%, transparent);
  border-radius: var(--mv-r-control);
  color: var(--mv-text-hi);
  cursor: pointer;
  font: inherit;
  font-size: var(--mv-fs-xs);
  font-weight: 600;
  min-height: var(--mv-control-h);
  padding: 0 var(--mv-sp-4);
  transition:
    background var(--mv-dur-fast) var(--mv-ease-standard),
    border-color var(--mv-dur-fast) var(--mv-ease-standard);
}

.pwa-install__cta:hover {
  background: color-mix(in srgb, var(--mv-chan-accent) 26%, transparent);
  border-color: color-mix(in srgb, var(--mv-chan-accent) 62%, transparent);
}

.pwa-install__cta:focus-visible {
  box-shadow: var(--mv-focus-ring);
  outline: none;
}

.pwa-install__dismiss {
  align-items: center;
  background: transparent;
  border: 0;
  border-radius: var(--mv-r-sm);
  color: var(--mv-text-low);
  cursor: pointer;
  display: inline-flex;
  font-size: var(--mv-fs-lg);
  height: var(--mv-control-h);
  justify-content: center;
  line-height: 1;
  padding: 0;
  width: var(--mv-control-h);
}

.pwa-install__dismiss:hover {
  color: var(--mv-text-hi);
}

.pwa-install__dismiss:focus-visible {
  box-shadow: var(--mv-focus-ring);
  outline: none;
}

/* ≤560px：单栏 —— 文案占满一行，主按钮落到第二行整宽，便于拇指点击。 */
@media (max-width: 560px) {
  .pwa-install {
    grid-template-columns: minmax(0, 1fr) auto;
  }

  .pwa-install__mark {
    display: none;
  }

  .pwa-install__cta {
    grid-column: 1 / -1;
    grid-row: 2;
    width: 100%;
  }

  .pwa-install__dismiss {
    grid-column: 2;
    grid-row: 1;
  }
}
</style>
