<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRouter } from 'vue-router'
import Icon from '@/components/Icon.vue'
import { useRpcStore } from '@/stores/rpc'
import { restartDesktopSidecar } from '@/utils/desktopSidecar'
import {
  classifyGatewayFailure,
  type GatewayHealthState,
} from '@/utils/gatewayFailure'

// 启动宽限期：正常冷启动时网关可能要几秒才就绪，不能一挂载就报错。
const SHOW_AFTER_MS = 8_000
const HEALTH_TIMEOUT_MS = 1_500

const { t } = useI18n()
const rpc = useRpcStore()
const router = useRouter()

const health = ref<GatewayHealthState>('unreachable')
const gatewayVersion = ref<string | null>(null)
const elapsedMs = ref(0)
const hasEverConnected = ref(false)
const dismissed = ref(false)
const busy = ref(false)
const actionError = ref('')
const expectedVersion = __APP_VERSION__

let nonConnectedSince = Date.now()
let tickTimer: ReturnType<typeof setInterval> | null = null
let healthTimer: ReturnType<typeof setTimeout> | null = null
let healthPollingStopped = false

function resetClock(): void {
  nonConnectedSince = Date.now()
  elapsedMs.value = 0
}

watch(
  () => rpc.state,
  (state) => {
    if (state === 'connected') {
      hasEverConnected.value = true
      dismissed.value = false
      actionError.value = ''
    }
    resetClock()
  },
)

const failure = computed(() =>
  classifyGatewayFailure({
    state: rpc.state,
    errorText: rpc.error,
    health: health.value,
    gatewayVersion: gatewayVersion.value,
    expectedVersion,
    online: typeof navigator === 'undefined' ? true : navigator.onLine,
    elapsedMs: elapsedMs.value,
    hasEverConnected: hasEverConnected.value,
  }),
)

const visible = computed(() =>
  !dismissed.value
  && rpc.state !== 'connected'
  && elapsedMs.value >= SHOW_AFTER_MS,
)

/**
 * 凭据探针：`/api/health` 是公开端点，它返回 200 只证明「进程活着」，
 * 不证明「这一页有凭据」。真机上两者会撕裂：health 200、REST 全 401，
 * banner 于是报「握手超时」或「网关没运行」，用户重启网关永远修不好。
 * 这里用一个受保护端点（`/api/approvals`，实测无 token 401 / 带 token 200）
 * 把「没凭据」单独识别出来。只在 RPC 尚未连上时探，正常路径零额外请求。
 */
async function probeCredential(): Promise<'unauthorized' | 'ok' | 'unknown'> {
  if (typeof fetch !== 'function') return 'unknown'
  const controller = typeof AbortController === 'function' ? new AbortController() : null
  const timer = controller ? setTimeout(() => controller.abort(), 1_200) : null
  try {
    const response = await fetch('/api/approvals', {
      cache: 'no-store',
      ...(controller ? { signal: controller.signal } : {}),
    })
    if (response.status === 401 || response.status === 403) return 'unauthorized'
    if (response.ok) return 'ok'
    return 'unknown'
  } catch (err) {
    // 探不通不构成「没凭据」的证据：交给 health 与握手分支判定，但留痕。
    console.warn('[gateway] 凭据探针失败，按未知处理（交给 health/握手分支判定）', err)
    return 'unknown'
  } finally {
    if (timer) clearTimeout(timer)
  }
}

async function probeHealth(): Promise<void> {
  if (typeof fetch !== 'function') {
    health.value = 'unreachable'
    return
  }
  const controller = typeof AbortController === 'function' ? new AbortController() : null
  const timer = controller ? setTimeout(() => controller.abort(), HEALTH_TIMEOUT_MS) : null
  try {
    const response = await fetch('/api/health', {
      cache: 'no-store',
      ...(controller ? { signal: controller.signal } : {}),
    })
    if (!response.ok) {
      // 401/403 说明网关在跑、只是不认这份凭据。必须与「不可达」分开，
      // 否则 banner 会劝用户去重启一个本来活着的进程。
      health.value = response.status === 401 || response.status === 403 ? 'unauthorized' : 'unreachable'
      gatewayVersion.value = null
      return
    }
    const payload = (await response.json()) as { status?: string; version?: string }
    if (payload?.status === 'ok') {
      health.value = 'ok'
      gatewayVersion.value = typeof payload.version === 'string' ? payload.version : null
      // health 可达但 RPC 没连上：再探一次凭据，把「没带 token」从「握手超时」里分离出来。
      if (rpc.state !== 'connected') {
        const credential = await probeCredential()
        if (credential === 'unauthorized') health.value = 'unauthorized'
      }
    } else {
      health.value = 'unreachable'
      gatewayVersion.value = null
    }
  } catch {
    health.value = 'unreachable'
    gatewayVersion.value = null
  } finally {
    if (timer) clearTimeout(timer)
  }
}

function scheduleHealthProbe(delayMs = 1_000): void {
  if (healthPollingStopped) return
  if (healthTimer !== null) clearTimeout(healthTimer)
  healthTimer = setTimeout(() => {
    void probeHealth().finally(() => {
      if (!healthPollingStopped) scheduleHealthProbe(5_000)
    })
  }, delayMs)
}

function bodyText(): string {
  if (failure.value.kind === 'version_mismatch') {
    return t(failure.value.bodyKey, {
      expected: expectedVersion,
      actual: gatewayVersion.value || '—',
    })
  }
  return t(failure.value.bodyKey)
}

const detail = computed(() => {
  const parts: string[] = []
  if (rpc.error) parts.push(rpc.error)
  if (gatewayVersion.value) parts.push(`gateway=${gatewayVersion.value}`)
  if (expectedVersion) parts.push(`ui=${expectedVersion}`)
  return parts.join(' · ')
})

async function restartGateway(): Promise<void> {
  if (busy.value) return
  busy.value = true
  actionError.value = ''
  try {
    const result = await restartDesktopSidecar()
    if (!result.ok && result.reason === 'unavailable') {
      actionError.value = t('gatewayFailure.restartUnavailable')
    } else if (!result.ok) {
      actionError.value = result.error || t('gatewayFailure.restartFailed')
    } else {
      rpc.reconnect()
    }
  } finally {
    busy.value = false
    resetClock()
  }
}

function reconnect(): void {
  actionError.value = ''
  rpc.reconnect()
  resetClock()
}

function reload(): void {
  if (typeof location !== 'undefined') location.reload()
}

function openLogs(): void {
  void router.push('/logs')
}

function openConnectionSettings(): void {
  void router.push('/settings/connection')
}

function dismiss(): void {
  dismissed.value = true
}

function onAction(action: string): void {
  if (action === 'gatewayFailure.restartGateway') {
    void restartGateway()
    return
  }
  if (action === 'gatewayFailure.reconnect' || action === 'gatewayFailure.retry') {
    reconnect()
    return
  }
  if (action === 'gatewayFailure.reload') {
    reload()
    return
  }
  if (action === 'gatewayFailure.viewLogs') {
    openLogs()
    return
  }
  if (action === 'gatewayFailure.openConnectionSettings') {
    openConnectionSettings()
  }
}

onMounted(() => {
  healthPollingStopped = false
  resetClock()
  tickTimer = setInterval(() => {
    elapsedMs.value = Date.now() - nonConnectedSince
  }, 1_000)
  void probeHealth()
  scheduleHealthProbe()
})

onBeforeUnmount(() => {
  healthPollingStopped = true
  if (tickTimer !== null) clearInterval(tickTimer)
  if (healthTimer !== null) clearTimeout(healthTimer)
})
</script>

<template>
  <div v-if="visible" class="gateway-failure" role="alert" data-testid="gateway-failure-banner">
    <span class="gateway-failure__icon" aria-hidden="true">
      <Icon name="info" :size="15" />
    </span>
    <div class="gateway-failure__copy">
      <strong class="gateway-failure__title">{{ t(failure.titleKey) }}</strong>
      <p class="gateway-failure__body">{{ bodyText() }}</p>
      <p v-if="actionError" class="gateway-failure__action-error">{{ actionError }}</p>
      <details v-if="detail" class="gateway-failure__detail">
        <summary>{{ t('gatewayFailure.detail') }}</summary>
        <code>{{ detail }}</code>
      </details>
    </div>
    <div class="gateway-failure__actions">
      <button
        v-for="action in failure.actionKeys"
        :key="action"
        type="button"
        class="gateway-failure__action"
        :class="{ 'is-primary': action === failure.actionKeys[0] }"
        :disabled="busy"
        :data-testid="`gateway-action-${action.split('.').pop()}`"
        @click="onAction(action)"
      >{{ t(action) }}</button>
      <button
        type="button"
        class="gateway-failure__dismiss"
        :aria-label="t('gatewayFailure.dismiss')"
        :title="t('gatewayFailure.dismiss')"
        @click="dismiss"
      >
        <Icon name="x" :size="13" />
      </button>
    </div>
  </div>
</template>

<style scoped>
.gateway-failure {
  display: flex;
  align-items: flex-start;
  flex-wrap: wrap;
  gap: var(--sp-2);
  padding: 9px var(--sp-3);
  border: 1px solid color-mix(in srgb, var(--danger) 34%, var(--border));
  border-radius: var(--radius-sm);
  background: color-mix(in srgb, var(--danger) 9%, var(--bg-elevated));
  color: var(--text);
}

.gateway-failure__icon {
  display: inline-flex;
  flex-shrink: 0;
  padding-top: 1px;
  color: var(--danger);
}

.gateway-failure__copy {
  flex: 1 1 320px;
  min-width: 0;
}

.gateway-failure__title,
.gateway-failure__body {
  margin: 0;
}

.gateway-failure__title {
  font-size: var(--fs-sm);
  font-weight: 650;
}

.gateway-failure__body {
  margin-top: 2px;
  font-size: var(--fs-xs);
  line-height: 1.55;
  color: var(--text-muted);
}

.gateway-failure__action-error {
  margin: var(--sp-1) 0 0;
  font-size: var(--fs-xs);
  color: var(--danger);
}

.gateway-failure__detail {
  margin-top: var(--sp-1);
  font-size: var(--fs-xs);
  color: var(--text-dim);
}

.gateway-failure__detail summary {
  cursor: pointer;
}

.gateway-failure__detail code {
  display: block;
  margin-top: 2px;
  overflow-wrap: anywhere;
  font-family: var(--font-mono);
  font-size: var(--fs-xs);
}

.gateway-failure__actions {
  display: inline-flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--sp-1);
}

.gateway-failure__action,
.gateway-failure__dismiss {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  padding: 3px var(--sp-2);
  border: 1px solid color-mix(in srgb, var(--border) 70%, transparent);
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text);
  font-size: var(--fs-xs);
  cursor: pointer;
}

.gateway-failure__action.is-primary {
  border-color: color-mix(in srgb, var(--danger) 45%, var(--border));
  background: color-mix(in srgb, var(--danger) 14%, var(--bg-surface));
  font-weight: 600;
}

.gateway-failure__action:hover,
.gateway-failure__dismiss:hover {
  background: var(--bg-hover);
}

.gateway-failure__action:disabled {
  opacity: 0.55;
  cursor: progress;
}

.gateway-failure__dismiss {
  padding: 3px;
}

.gateway-failure__action:focus-visible,
.gateway-failure__dismiss:focus-visible {
  outline: none;
  box-shadow: var(--focus-ring);
}
</style>
