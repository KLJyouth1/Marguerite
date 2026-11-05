<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRpcStore } from '@/stores/rpc'
import { useToasts } from '@/composables/useToasts'

const { t } = useI18n()
const { pushToast } = useToasts()

// Gateway connection editor. This is the one Settings section that must work
// while the gateway is NOT connected — it is exactly how you point the UI at a
// reachable gateway. It therefore owns its own form state and talks only to the
// rpc store + browser storage; it never depends on catalog/readiness RPCs, so
// it renders outside SettingsDialog's `!loaded` gate.

const WS_URL_KEY = 'marguerite.wsUrl'
const WS_TOKEN_KEY = 'marguerite.wsToken'

const rpc = useRpcStore()

const wsUrl = ref('')
const wsToken = ref('')

function defaultRpcUrl(): string {
  const proto = location.protocol === 'https:' ? 'wss:' : 'ws:'
  return `${proto}//${location.host}/ws`
}

function loadConnectionSettings(): { url: string; token: string } {
  let url = defaultRpcUrl()
  let token = ''
  try { url = localStorage.getItem(WS_URL_KEY) || url } catch { /* private mode */ }
  try { token = sessionStorage.getItem(WS_TOKEN_KEY) || '' } catch { /* private mode */ }
  return { url, token }
}

onMounted(() => {
  const settings = loadConnectionSettings()
  wsUrl.value = settings.url
  wsToken.value = settings.token
})

const statusState = computed(() => {
  if (rpc.isConnecting) return 'connecting'
  if (rpc.isConnected) return 'connected'
  return 'disconnected'
})

const statusPillClass = computed(() => {
  if (statusState.value === 'connected') return 'ok'
  if (statusState.value === 'connecting') return 'warn'
  return 'err'
})

const statusLabel = computed(() => {
  if (statusState.value === 'connected') return t('setup.connection.connected')
  if (statusState.value === 'connecting') return t('setup.connection.connecting')
  return t('setup.connection.disconnected')
})

const statusReason = computed(() => {
  if (statusState.value === 'connected') return t('setup.connection.reasonConnected')
  if (statusState.value === 'connecting') return t('setup.connection.reasonConnecting')
  if (rpc.error) return t('setup.connection.reasonFailed', { error: rpc.error })
  return t('setup.connection.reasonDisconnected')
})

// 点击「重新连接」后必须能看到过程与结果：busy 态锁住按钮并显示转圈，
// 连接成功/失败各给一条 toast。`rpc.connect` 只负责发起握手，真正的结果
// 以 waitForConnection 的落点 + isConnected 为准。
const CONNECTION_TIMEOUT_MS = 8_000
const reconnecting = ref(false)
const reconnectFromConnected = ref(false)

const actionLabel = computed(() => {
  if (reconnecting.value) {
    return reconnectFromConnected.value
      ? t('setup.connection.reconnect')
      : t('setup.connection.connect')
  }
  return statusState.value === 'connected'
    ? t('setup.connection.reconnect')
    : t('setup.connection.connect')
})

async function connect() {
  if (reconnecting.value) return
  const url = wsUrl.value.trim()
  const token = wsToken.value.trim()
  reconnecting.value = true
  reconnectFromConnected.value = statusState.value === 'connected'
  try {
    rpc.disconnect()
    await rpc.connect(url, token || undefined)
    await rpc.waitForConnection(CONNECTION_TIMEOUT_MS)
    if (!rpc.isConnected) {
      throw new Error(rpc.error || t('setup.connection.reasonDisconnected'))
    }
    pushToast(`${t('setup.connection.connected')} · ${t('setup.connection.reasonConnected')}`, { tone: 'ok' })
  } catch (error) {
    const detail = rpc.error || (error instanceof Error ? error.message : String(error))
    pushToast(t('setup.connection.reasonFailed', { error: detail }), { tone: 'danger' })
  } finally {
    reconnecting.value = false
  }
}

function disconnect() {
  rpc.disconnect()
}
</script>

<template>
  <section class="control-section">
    <div class="control-section__head">
      <h3 class="control-section__title">{{ t('setup.connection.title') }}</h3>
      <p class="control-section__desc">{{ t('setup.connection.desc') }}</p>
    </div>

    <div class="conn-status" :class="statusPillClass" role="status" aria-live="polite">
      <span class="conn-status__pill" :class="statusPillClass">{{ statusLabel }}</span>
      <span class="conn-status__reason">{{ statusReason }}</span>
    </div>

    <div class="control-row control-row--stack">
      <div class="control-row__label-block">
        <label class="control-row__label" for="conn-ws-url">{{ t('setup.connection.wsUrlLabel') }}</label>
        <span class="control-row__desc">{{ t('setup.connection.wsUrlDesc') }} <code>ws://host:port/ws</code></span>
      </div>
      <div class="control-row__control">
        <input
          id="conn-ws-url"
          v-model="wsUrl"
          class="control-input conn-input--mono"
          type="text"
          placeholder="ws://..."
          autocomplete="off"
          spellcheck="false"
        >
      </div>
    </div>

    <div class="control-row control-row--stack">
      <div class="control-row__label-block">
        <label class="control-row__label" for="conn-ws-token">{{ t('setup.connection.tokenLabel') }} <span class="conn-optional">{{ t('setup.connection.optional') }}</span></label>
        <span class="control-row__desc">{{ t('setup.connection.tokenDesc') }}</span>
      </div>
      <div class="control-row__control">
        <input
          id="conn-ws-token"
          v-model="wsToken"
          class="control-input"
          type="password"
          placeholder="&mdash;"
          autocomplete="off"
        >
      </div>
    </div>

    <p class="conn-boundary-note" role="note">
      {{ t('setup.connection.rbacBoundaryNote') }}
    </p>

    <div class="conn-actions">
      <button
        type="button"
        class="btn btn--primary conn-reconnect"
        :disabled="reconnecting"
        :aria-busy="reconnecting ? 'true' : undefined"
        @click="connect"
      >
        <span v-if="reconnecting" class="conn-spinner" aria-hidden="true" />
        {{ actionLabel }}
      </button>
      <button type="button" class="btn" @click="disconnect">{{ t('setup.connection.disconnect') }}</button>
    </div>
  </section>
</template>

<style scoped>
.conn-status {
  align-items: baseline;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
  margin-bottom: var(--sp-4);
  padding: var(--sp-3);
}

.conn-status.ok {
  background: color-mix(in srgb, var(--ok) 8%, var(--bg-surface));
  border-color: color-mix(in srgb, var(--ok) 35%, var(--border));
}

.conn-status.warn {
  background: color-mix(in srgb, var(--warn) 8%, var(--bg-surface));
  border-color: color-mix(in srgb, var(--warn) 35%, var(--border));
}

.conn-status.err {
  background: color-mix(in srgb, var(--danger) 8%, var(--bg-surface));
  border-color: color-mix(in srgb, var(--danger) 35%, var(--border));
}

.conn-status__pill {
  border-radius: var(--radius-full);
  flex-shrink: 0;
  font-size: var(--fs-2xs);
  font-weight: 700;
  letter-spacing: 0.08em;
  padding: 3px 10px;
  text-transform: uppercase;
}

.conn-status__pill.ok { background: color-mix(in srgb, var(--ok) 16%, transparent); color: var(--ok); }
.conn-status__pill.warn { background: color-mix(in srgb, var(--warn) 16%, transparent); color: var(--warn); }
.conn-status__pill.err { background: color-mix(in srgb, var(--danger) 16%, transparent); color: var(--danger); }

.conn-status__reason {
  color: var(--text-muted);
  font-size: var(--fs-sm);
  /* The reason text differs per socket state (disconnected / failed-with-error /
     connecting / connected) and used to change the block's height as it resolved
     on open — reflowing the whole form below it (a visible "jitter"). Reserve a
     stable two-line height (em-based for locale tolerance) and clamp longer error
     strings so the layout never shifts as the state settles. */
  line-height: 1.3;
  min-height: 2.6em;
  display: -webkit-box;
  -webkit-line-clamp: 2;
  -webkit-box-orient: vertical;
  overflow: hidden;
}

.conn-input--mono {
  font-family: var(--font-mono);
}

.conn-optional {
  color: var(--text-dim);
  font-size: var(--fs-xs);
  font-weight: 400;
}

.conn-boundary-note {
  color: var(--text-muted);
  font-size: var(--fs-sm);
  line-height: 1.4;
  margin: var(--sp-1) 0 var(--sp-2);
  max-width: 60ch;
}

.conn-actions {
  display: flex;
  gap: var(--sp-2);
  margin-top: var(--sp-4);
}

.conn-reconnect {
  align-items: center;
  display: inline-flex;
  gap: var(--sp-2);
}

.conn-spinner {
  width: 14px;
  height: 14px;
  border: 2px solid color-mix(in srgb, var(--bg-surface) 45%, transparent);
  border-top-color: var(--bg-surface);
  border-radius: var(--radius-full);
  animation: conn-spin var(--dur-pulse) linear infinite;
}

@keyframes conn-spin {
  to { transform: rotate(360deg); }
}

@media (prefers-reduced-motion: reduce) {
  .conn-spinner {
    animation-duration: calc(var(--dur-pulse) * 2);
  }
}
</style>
