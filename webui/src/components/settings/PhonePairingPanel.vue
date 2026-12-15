<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import { useConfirm } from '@/composables/useConfirm'
import { useRpcStore } from '@/stores/rpc'

/**
 * 设备配对（手机 ↔ 桌面）设置面板。
 *
 * 接线 core 网关的四个真实 RPC（实现见 `core/src/gateway/phone.rs`，此处逐字段对齐）：
 * - `node.pairing.issue`  入参 `{label?}` → `{ok, code, label, scopes, expires_in_ms, issued_at_ms}`
 * - `node.devices.list`   无参 → `{ok, devices:[{id,label,scopes,granted_at_ms,last_seen_at_ms,revoked,active}], pending_pairings}`
 * - `node.device.revoke`  入参 `{id}`（handler 读的是 `id`，不是 `device_id`）→ `{ok, revoked, id}`
 * - `node.device.upgrade` 入参 `{id, role}`（**只给 role**：core 规定 role 与 scopes 互斥）
 *   → `{ok, upgraded, id, scopes, role}`；`scopes` 是 core 从台账读出的实际值，不是请求回显
 *
 * 语义纪律（来自 core，不在前端重造）：
 * - 配对码 6 位、一次性、TTL 由 `expires_in_ms` 给出（当前 5 分钟）；重发不会让旧码失效，
 *   旧码在自己的过期前仍然可用（`supersededNotice` 如实说明，而不是假装顶替）。
 * - `revoked:false` 是诚实结果（id 不存在或本来就 revoked），UI 说「本来就不在用」，
 *   不把它渲染成成功，也不制造幂等假象。
 * - `upgraded:false` 同理（id 不存在或已撤销），不报成功。
 * - 角色档只在网关声明了 `node.device.upgrade` 时才出现；旧网关只有三个方法时
 *   面板照常列设备，只是不提供升降级入口，不报错刷屏。
 */

type PanelState = 'loading' | 'ready' | 'unsupported' | 'error'

interface PairingDevice {
  id: string
  label: string
  scopes: string[]
  grantedAtMs: number | null
  lastSeenAtMs: number | null
  revoked: boolean
}

interface IssuedCode {
  code: string
  label: string
  scopes: string[]
  issuedAtMs: number
  expiresAtMs: number
}

interface DevicesListResponse {
  ok?: boolean
  devices?: unknown
  pending_pairings?: unknown
}

interface IssuePairingResponse {
  ok?: boolean
  code?: unknown
  label?: unknown
  scopes?: unknown
  expires_in_ms?: unknown
  issued_at_ms?: unknown
}

interface RevokeDeviceResponse {
  ok?: boolean
  revoked?: unknown
  id?: unknown
}

interface UpgradeDeviceResponse {
  ok?: boolean
  upgraded?: unknown
  id?: unknown
  scopes?: unknown
  role?: unknown
}

/** core `DeviceRole::parse` 接受的三个角色名（顺序即权限从低到高）。 */
const ROLE_OPTIONS = ['viewer', 'collaborator', 'operator'] as const
type DeviceRole = (typeof ROLE_OPTIONS)[number]

const ROLE_LABEL_KEYS: Record<DeviceRole, string> = {
  viewer: 'settings.phonePairing.roleViewer',
  collaborator: 'settings.phonePairing.roleCollaborator',
  operator: 'settings.phonePairing.roleOperator',
}

const { t, locale } = useI18n()
const { confirm } = useConfirm()
const rpc = useRpcStore()

const panelState = ref<PanelState>('loading')
const devices = ref<PairingDevice[]>([])
const pendingPairings = ref(0)
const loadError = ref('')

const pairLabel = ref('')
const issuing = ref(false)
const issueError = ref('')
const issued = ref<IssuedCode | null>(null)
const supersededNotice = ref(false)
const copyStatus = ref('')

const revokingId = ref('')
const actionStatus = ref('')

/** 网关是否声明了 `node.device.upgrade`；旧网关只列设备，不提供升降级入口。 */
const upgradeSupported = ref(false)
const upgradingId = ref('')
const roleDrafts = ref<Record<string, DeviceRole>>({})

/** 台账里的显式作用域 → 角色档（按最高档折算，与 core `scope_satisfies` 同口径）。 */
function roleOf(scopes: string[]): DeviceRole {
  if (scopes.includes('command')) return 'operator'
  if (scopes.includes('interact')) return 'collaborator'
  return 'viewer'
}

function roleLabel(role: DeviceRole): string {
  return t(ROLE_LABEL_KEYS[role])
}

function roleDraftFor(device: PairingDevice): DeviceRole {
  return roleDrafts.value[device.id] ?? roleOf(device.scopes)
}

function onRoleChange(deviceId: string, event: Event): void {
  const value = (event.target as HTMLSelectElement).value
  if ((ROLE_OPTIONS as readonly string[]).includes(value)) {
    roleDrafts.value = { ...roleDrafts.value, [deviceId]: value as DeviceRole }
  }
}

/** 倒计时时基：仅在存在未过期配对码时每秒推进，卸载/过期即停。 */
const nowMs = ref(Date.now())
let ticker: ReturnType<typeof setInterval> | null = null

const codeAlive = computed(() => {
  const current = issued.value
  return Boolean(current && nowMs.value < current.expiresAtMs)
})
const remainingMs = computed(() => {
  const current = issued.value
  if (!current) return 0
  return Math.max(0, current.expiresAtMs - nowMs.value)
})
const remainingLabel = computed(() => {
  const total = Math.ceil(remainingMs.value / 1000)
  const minutes = Math.floor(total / 60)
  const seconds = total % 60
  return `${minutes}:${String(seconds).padStart(2, '0')}`
})

function ensureTicker(): void {
  if (ticker) return
  nowMs.value = Date.now()
  ticker = setInterval(() => {
    nowMs.value = Date.now()
    if (!codeAlive.value) stopTicker()
  }, 1000)
}

function stopTicker(): void {
  if (!ticker) return
  clearInterval(ticker)
  ticker = null
}

function rpcErrorCode(error: unknown): string {
  return typeof (error as { code?: unknown } | undefined)?.code === 'string'
    ? (error as { code: string }).code
    : ''
}

/** 旧网关/未注册方法的判定：方法表门控之外的兜底，两种错误码都算（与网关源码一致）。 */
function isMethodMissing(error: unknown): boolean {
  const code = rpcErrorCode(error)
  if (code === 'METHOD_NOT_FOUND' || code === 'NOT_IMPLEMENTED') return true
  const message = error instanceof Error ? error.message : String(error ?? '')
  return /method not found|unknown method|not registered/i.test(message)
}

function finiteMs(value: unknown): number | null {
  return typeof value === 'number' && Number.isFinite(value) ? value : null
}

function textOf(value: unknown): string {
  return typeof value === 'string' ? value.trim() : ''
}

function normalizeDevice(value: unknown): PairingDevice | null {
  if (!value || typeof value !== 'object' || Array.isArray(value)) return null
  const row = value as Record<string, unknown>
  const id = textOf(row.id)
  if (!id) return null
  return {
    id,
    label: textOf(row.label) || id,
    scopes: Array.isArray(row.scopes)
      ? row.scopes.filter((scope): scope is string => typeof scope === 'string')
      : [],
    grantedAtMs: finiteMs(row.granted_at_ms),
    lastSeenAtMs: finiteMs(row.last_seen_at_ms),
    // 以 revoked 字段为准；active 仅作为 core 侧 `active = !revoked` 的旁证。
    revoked: row.revoked === true,
  }
}

/** RPC 错误 → 用户可读文案：已知稳定码走 i18n，未知码如实附上码与服务端消息。 */
function errorDetail(error: unknown): string {
  const code = rpcErrorCode(error)
  if (code === 'PAIRING_QUEUE_FULL') return t('settings.phonePairing.errorQueueFull')
  if (code === 'LEDGER_PERSIST_FAILED') return t('settings.phonePairing.errorLedgerPersist')
  if (code === 'UNAUTHORIZED') return t('settings.phonePairing.errorUnauthorized')
  const message = error instanceof Error ? error.message : textOf(error)
  return code
    ? `${message || code} ${t('settings.phonePairing.errorCodeSuffix', { code })}`
    : (message || t('settings.phonePairing.loadFailedTitle'))
}

async function loadDevices(): Promise<void> {
  panelState.value = 'loading'
  loadError.value = ''
  try {
    await rpc.waitForConnection()
    // 方法表里就没有（旧网关握手）→ 直接诚实降级，不发注定失败的调用。
    if (!rpc.supportsMethod('node.devices.list')) {
      panelState.value = 'unsupported'
      return
    }
    const response = await rpc.call<DevicesListResponse>('node.devices.list', {})
    upgradeSupported.value = rpc.supportsMethod('node.device.upgrade')
    const rawDevices = Array.isArray(response?.devices) ? response.devices : []
    devices.value = rawDevices
      .map(normalizeDevice)
      .filter((device): device is PairingDevice => device !== null)
    pendingPairings.value = typeof response?.pending_pairings === 'number'
      && Number.isFinite(response.pending_pairings)
      ? Math.max(0, response.pending_pairings)
      : 0
    panelState.value = 'ready'
  } catch (error) {
    if (isMethodMissing(error)) {
      panelState.value = 'unsupported'
      return
    }
    loadError.value = errorDetail(error)
    panelState.value = 'error'
  }
}

/** 签发成功后的静默刷新：失败不打断出码展示，保留旧台账视图（不谎报新状态）。 */
async function quietReloadDevices(): Promise<void> {
  try {
    const response = await rpc.call<DevicesListResponse>('node.devices.list', {})
    const rawDevices = Array.isArray(response?.devices) ? response.devices : []
    devices.value = rawDevices
      .map(normalizeDevice)
      .filter((device): device is PairingDevice => device !== null)
    pendingPairings.value = typeof response?.pending_pairings === 'number'
      && Number.isFinite(response.pending_pairings)
      ? Math.max(0, response.pending_pairings)
      : 0
  } catch (error) {
    // 静默刷新：失败不打断出码展示，台账视图暂旧；按后台任务纪律至少落一条 warn 供排查。
    console.warn('[phone-pairing] quiet device reload failed; ledger view stays stale', error)
  }
}

async function issueCode(): Promise<void> {
  if (issuing.value) return
  issuing.value = true
  issueError.value = ''
  actionStatus.value = ''
  copyStatus.value = ''
  try {
    const params: Record<string, unknown> = {}
    const label = pairLabel.value.trim()
    if (label) params.label = label
    const response = await rpc.call<IssuePairingResponse>('node.pairing.issue', params)
    const code = textOf(response?.code)
    if (!code) {
      issueError.value = t('settings.phonePairing.issueUnexpected')
      return
    }
    const issuedAtMs = finiteMs(response?.issued_at_ms) ?? Date.now()
    const expiresInMs = finiteMs(response?.expires_in_ms) ?? 0
    // 重复签发：core 语义是旧码在自身 TTL 内继续有效——如实提示，不假装顶替。
    const previous = issued.value
    supersededNotice.value = Boolean(
      previous && previous.code !== code && nowMs.value < previous.expiresAtMs,
    )
    issued.value = {
      code,
      label: textOf(response?.label) || label || code,
      scopes: Array.isArray(response?.scopes)
        ? response.scopes.filter((scope): scope is string => typeof scope === 'string')
        : [],
      issuedAtMs,
      expiresAtMs: issuedAtMs + expiresInMs,
    }
    ensureTicker()
    void quietReloadDevices()
  } catch (error) {
    if (isMethodMissing(error)) {
      panelState.value = 'unsupported'
      return
    }
    issueError.value = errorDetail(error)
  } finally {
    issuing.value = false
  }
}

async function copyCode(): Promise<void> {
  const code = issued.value?.code
  if (!code) return
  try {
    if (navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(code)
      copyStatus.value = t('settings.phonePairing.copyDone')
    } else {
      copyStatus.value = t('settings.phonePairing.copyUnavailable')
    }
  } catch {
    copyStatus.value = t('settings.phonePairing.copyUnavailable')
  }
}

async function revokeDevice(device: PairingDevice): Promise<void> {
  if (revokingId.value) return
  const approved = await confirm({
    title: t('settings.phonePairing.revokeConfirmTitle'),
    body: t('settings.phonePairing.revokeConfirmBody', { label: device.label }),
    primaryLabel: t('settings.phonePairing.revokeConfirmPrimary'),
    primaryClass: 'btn--danger',
  })
  if (!approved) return
  revokingId.value = device.id
  actionStatus.value = ''
  try {
    // 入参字段名以 core handler 为准：`id`（不是 device_id）。
    const response = await rpc.call<RevokeDeviceResponse>('node.device.revoke', {
      id: device.id,
    })
    if (response?.revoked === true) {
      actionStatus.value = t('settings.phonePairing.revokeDone', { label: device.label })
    } else {
      // 诚实上报：id 不存在或早已撤销，本来就不在用。
      actionStatus.value = t('settings.phonePairing.revokeNoop', { label: device.label })
    }
    await loadDevices()
  } catch (error) {
    if (isMethodMissing(error)) {
      panelState.value = 'unsupported'
      return
    }
    actionStatus.value = t('settings.phonePairing.revokeFailed', {
      detail: errorDetail(error),
    })
  } finally {
    revokingId.value = ''
  }
}

function shortId(id: string): string {
  return id.length > 12 ? `${id.slice(0, 8)}…${id.slice(-4)}` : id
}

/**
 * 升降级一台已配对设备的角色档。
 *
 * 只发 `role`，不发 `scopes`：core 明确规定两者互斥，同时给会回 INVALID_REQUEST。
 * 回包里的 `scopes` 是 core 从台账读出的实际值（不是请求回显），因此 `upgraded:false`
 * 时 UI 不会显示一个从未生效的作用域。
 */
async function upgradeDevice(device: PairingDevice): Promise<void> {
  if (upgradingId.value) return
  const role = roleDraftFor(device)
  if (role === roleOf(device.scopes)) {
    // 不发注定无变化的调用：如实说明本来就在这一档。
    actionStatus.value = t('settings.phonePairing.upgradeUnchanged', {
      label: device.label,
      role: roleLabel(role),
    })
    return
  }
  const approved = await confirm({
    title: t('settings.phonePairing.upgradeConfirmTitle'),
    body: t('settings.phonePairing.upgradeConfirmBody', {
      label: device.label,
      role: roleLabel(role),
    }),
    primaryLabel: t('settings.phonePairing.upgradeConfirmPrimary'),
  })
  if (!approved) return
  upgradingId.value = device.id
  actionStatus.value = ''
  try {
    const response = await rpc.call<UpgradeDeviceResponse>('node.device.upgrade', {
      id: device.id,
      role,
    })
    if (response?.upgraded === true) {
      const scopes = Array.isArray(response?.scopes)
        ? response.scopes.filter((scope): scope is string => typeof scope === 'string')
        : []
      actionStatus.value = t('settings.phonePairing.upgradeDone', {
        label: device.label,
        role: roleLabel(role),
        scopes: scopes.join(' · ') || '—',
      })
    } else {
      // 诚实上报：id 不存在或已撤销，台账未变。
      actionStatus.value = t('settings.phonePairing.upgradeNoop', { label: device.label })
    }
    await loadDevices()
  } catch (error) {
    if (isMethodMissing(error)) {
      // 只收起升降级入口：设备列表本身仍然可用，不把整个面板打成降级态。
      upgradeSupported.value = false
      actionStatus.value = t('settings.phonePairing.upgradeUnsupported')
      return
    }
    actionStatus.value = t('settings.phonePairing.upgradeFailed', {
      detail: errorDetail(error),
    })
  } finally {
    upgradingId.value = ''
  }
}

function formatTime(atMs: number): string {
  const date = new Date(atMs)
  if (Number.isNaN(date.getTime())) return ''
  return date.toLocaleString(locale.value)
}

onMounted(() => {
  void loadDevices()
})
onUnmounted(stopTicker)
</script>

<template>
  <section class="control-section phone-pairing" :aria-busy="issuing || Boolean(revokingId)">
    <div class="control-section__head phone-pairing__head">
      <div>
        <h3 class="control-section__title" data-testid="phone-pairing-title">
          {{ t('settings.phonePairing.title') }}
        </h3>
        <p class="control-section__desc">{{ t('settings.phonePairing.desc') }}</p>
      </div>
      <button
        type="button"
        class="btn btn--ghost"
        :disabled="panelState === 'loading' || Boolean(revokingId)"
        data-testid="phone-pairing-refresh"
        @click="loadDevices"
      >
        <Icon name="refresh" :size="15" aria-hidden="true" />
        {{ t('settings.phonePairing.refresh') }}
      </button>
    </div>

    <div
      v-if="panelState === 'unsupported'"
      class="phone-pairing__state is-degraded"
      role="status"
      data-testid="phone-pairing-unsupported"
    >
      <strong>{{ t('settings.phonePairing.unsupportedTitle') }}</strong>
      <p>{{ t('settings.phonePairing.unsupportedDesc') }}</p>
    </div>

    <div v-else-if="panelState === 'loading'" class="phone-pairing__state" role="status">
      {{ t('settings.phonePairing.loading') }}
    </div>

    <div
      v-else-if="panelState === 'error'"
      class="phone-pairing__state"
      role="alert"
      data-testid="phone-pairing-list-error"
    >
      <strong>{{ t('settings.phonePairing.loadFailedTitle') }}</strong>
      <p v-if="loadError">{{ loadError }}</p>
      <button type="button" class="btn" @click="loadDevices">
        {{ t('settings.phonePairing.retry') }}
      </button>
    </div>

    <template v-else>
      <div class="phone-pairing__issue">
        <h4 class="phone-pairing__subhead">{{ t('settings.phonePairing.issueTitle') }}</h4>
        <div class="phone-pairing__issue-controls">
          <input
            v-model="pairLabel"
            type="text"
            class="control-input"
            maxlength="40"
            autocomplete="off"
            :placeholder="t('settings.phonePairing.labelPlaceholder')"
            :aria-label="t('settings.phonePairing.labelAria')"
            data-testid="phone-pairing-label-input"
            @keydown.enter.prevent="issueCode"
          />
          <button
            type="button"
            class="btn btn--primary"
            :disabled="issuing"
            data-testid="phone-pairing-issue-btn"
            @click="issueCode"
          >
            <Icon name="key" :size="14" aria-hidden="true" />
            <span>{{ issuing ? t('settings.phonePairing.issueBusy') : t('settings.phonePairing.issueAction') }}</span>
          </button>
        </div>
        <p
          v-if="issueError"
          class="phone-pairing__error"
          role="alert"
          data-testid="phone-pairing-issue-error"
        >
          {{ issueError }}
        </p>

        <div v-if="issued" class="phone-pairing__code-card" data-testid="phone-pairing-code-card">
          <div
            class="phone-pairing__code"
            role="status"
            aria-live="polite"
            data-testid="phone-pairing-code"
          >{{ issued.code }}</div>
          <div class="phone-pairing__code-meta">
            <span
              v-if="codeAlive"
              class="phone-pairing__countdown"
              role="timer"
              data-testid="phone-pairing-countdown"
            >{{ t('settings.phonePairing.codeExpiresIn', { time: remainingLabel }) }}</span>
            <span v-else class="phone-pairing__expired" data-testid="phone-pairing-expired">
              {{ t('settings.phonePairing.codeExpired') }}
            </span>
            <button
              type="button"
              class="btn btn--ghost"
              data-testid="phone-pairing-copy"
              @click="copyCode"
            >
              <Icon name="copy" :size="13" aria-hidden="true" />
              {{ t('settings.phonePairing.copyAction') }}
            </button>
          </div>
          <p v-if="copyStatus" class="phone-pairing__copy-status" role="status" data-testid="phone-pairing-copy-status">
            {{ copyStatus }}
          </p>
          <p class="phone-pairing__hint">{{ t('settings.phonePairing.codeHint') }}</p>
          <p
            v-if="supersededNotice"
            class="phone-pairing__superseded"
            data-testid="phone-pairing-superseded"
          >{{ t('settings.phonePairing.supersededNotice') }}</p>
        </div>
      </div>

      <div class="phone-pairing__devices">
        <div class="phone-pairing__devices-head">
          <h4 class="phone-pairing__subhead">{{ t('settings.phonePairing.devicesTitle') }}</h4>
          <span
            v-if="pendingPairings > 0"
            class="phone-pairing__pending"
            data-testid="phone-pairing-pending"
          >{{ t('settings.phonePairing.pendingCodes', { n: pendingPairings }) }}</span>
        </div>

        <p
          v-if="actionStatus"
          class="phone-pairing__action"
          role="status"
          data-testid="phone-pairing-action-status"
        >{{ actionStatus }}</p>

        <p
          v-if="devices.length === 0"
          class="phone-pairing__empty"
          data-testid="phone-pairing-empty"
        >{{ t('settings.phonePairing.emptyTitle') }}</p>
        <ul v-else class="phone-pairing__device-list">
          <li
            v-for="device in devices"
            :key="device.id"
            class="phone-pairing__device"
            :class="{ 'is-revoked': device.revoked }"
            data-testid="phone-pairing-device-row"
          >
            <div class="phone-pairing__device-main">
              <strong class="phone-pairing__device-label">{{ device.label }}</strong>
              <code class="phone-pairing__device-id" :title="device.id">{{ shortId(device.id) }}</code>
            </div>
            <div class="phone-pairing__device-meta">
              <span>{{ device.lastSeenAtMs == null
                ? t('settings.phonePairing.neverSeen')
                : t('settings.phonePairing.lastSeen', { time: formatTime(device.lastSeenAtMs) }) }}</span>
              <span v-if="device.scopes.length" class="phone-pairing__scopes">{{ device.scopes.join(' · ') }}</span>
              <span
                class="phone-pairing__status"
                :class="device.revoked ? 'is-revoked' : 'is-active'"
                data-testid="phone-pairing-device-status"
              >{{ device.revoked ? t('settings.phonePairing.deviceStatusRevoked') : t('settings.phonePairing.deviceStatusActive') }}</span>
            </div>
            <div
              v-if="upgradeSupported && !device.revoked"
              class="phone-pairing__role-controls"
            >
              <select
                class="control-input phone-pairing__role"
                :value="roleDraftFor(device)"
                :aria-label="t('settings.phonePairing.roleAria', { label: device.label })"
                :data-testid="`phone-pairing-role-${device.id}`"
                @change="onRoleChange(device.id, $event)"
              >
                <option
                  v-for="role in ROLE_OPTIONS"
                  :key="role"
                  :value="role"
                >{{ roleLabel(role) }}</option>
              </select>
              <button
                type="button"
                class="btn btn--ghost phone-pairing__upgrade"
                :disabled="Boolean(upgradingId) || Boolean(revokingId)"
                :data-testid="`phone-pairing-upgrade-${device.id}`"
                @click="upgradeDevice(device)"
              >
                {{ upgradingId === device.id
                  ? t('settings.phonePairing.upgradeBusy')
                  : t('settings.phonePairing.upgradeAction') }}
              </button>
            </div>
            <button
              v-if="!device.revoked"
              type="button"
              class="btn btn--ghost phone-pairing__revoke"
              :disabled="Boolean(revokingId) || Boolean(upgradingId)"
              :data-testid="`phone-pairing-revoke-${device.id}`"
              @click="revokeDevice(device)"
            >
              {{ revokingId === device.id ? t('settings.phonePairing.revokeBusy') : t('settings.phonePairing.revokeAction') }}
            </button>
          </li>
        </ul>
      </div>
    </template>
  </section>
</template>

<style scoped>
.phone-pairing__head,
.phone-pairing__issue-controls,
.phone-pairing__code-meta,
.phone-pairing__devices-head,
.phone-pairing__device,
.phone-pairing__device-main,
.phone-pairing__device-meta {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: var(--sp-2);
}

.phone-pairing__head {
  justify-content: space-between;
}

.phone-pairing__head > div {
  min-width: 0;
}

.phone-pairing__state,
.phone-pairing__issue,
.phone-pairing__devices,
.phone-pairing__code-card {
  display: grid;
  gap: var(--sp-2);
}

.phone-pairing__state,
.phone-pairing__code-card {
  padding: var(--sp-3);
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-elevated);
}

.phone-pairing__state.is-degraded {
  border-color: color-mix(in srgb, var(--warn) 45%, var(--border));
}

.phone-pairing__state p,
.phone-pairing__hint,
.phone-pairing__superseded,
.phone-pairing__empty,
.phone-pairing__desc {
  margin: 0;
  color: var(--text-muted);
  font-size: var(--fs-sm);
}

.phone-pairing__subhead {
  margin: var(--sp-2) 0 0;
}

.phone-pairing__issue-controls {
  gap: var(--sp-3);
}

.phone-pairing__issue-controls .control-input {
  flex: 1 1 220px;
  min-width: 0;
}

.phone-pairing__error {
  margin: 0;
  padding: var(--sp-2) var(--sp-3);
  border: 1px solid var(--danger);
  border-radius: var(--radius-sm);
  background: color-mix(in srgb, var(--danger) 8%, transparent);
  color: var(--danger);
  font-size: var(--fs-sm);
}

/* 配对码：大号等宽、可整段选中复制（选中即复制由 copy 按钮兜底）。 */
.phone-pairing__code {
  font-family: var(--font-mono);
  font-size: var(--fs-2xl);
  font-weight: 700;
  letter-spacing: 0.28em;
  user-select: all;
  -webkit-user-select: all;
  color: var(--text);
}

.phone-pairing__countdown {
  font-variant-numeric: tabular-nums;
  color: var(--text-muted);
  font-size: var(--fs-sm);
}

.phone-pairing__expired {
  color: var(--warn);
  font-size: var(--fs-sm);
  font-weight: 650;
}

.phone-pairing__copy-status {
  margin: 0;
  color: var(--text-muted);
  font-size: var(--fs-xs);
}

.phone-pairing__superseded {
  color: var(--warn);
}

.phone-pairing__devices {
  margin-top: var(--sp-3);
  padding-top: var(--sp-3);
  border-top: 1px solid var(--border);
}

.phone-pairing__pending {
  padding: 2px var(--sp-2);
  border: 1px solid color-mix(in srgb, var(--accent) 40%, var(--border));
  border-radius: 999px;
  color: var(--accent);
  font-size: var(--fs-xs);
}

.phone-pairing__action {
  margin: 0;
  color: var(--text-muted);
  font-size: var(--fs-sm);
}

.phone-pairing__device-list {
  display: grid;
  gap: var(--sp-2);
  margin: 0;
  padding: 0;
  list-style: none;
}

.phone-pairing__device {
  justify-content: space-between;
  padding: var(--sp-3);
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg);
}

.phone-pairing__device.is-revoked {
  opacity: 0.72;
}

.phone-pairing__device-main {
  min-width: 0;
}

.phone-pairing__device-label {
  overflow-wrap: anywhere;
}

.phone-pairing__device-id {
  color: var(--text-muted);
  font-family: var(--font-mono);
  font-size: var(--fs-xs);
}

.phone-pairing__device-meta {
  color: var(--text-muted);
  font-size: var(--fs-xs);
}

.phone-pairing__scopes {
  font-family: var(--font-mono);
}

.phone-pairing__status.is-active {
  color: var(--ok);
  font-weight: 650;
}

.phone-pairing__status.is-revoked {
  color: var(--danger);
  font-weight: 650;
}

.phone-pairing__revoke {
  margin-left: auto;
}

.phone-pairing__role-controls {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: var(--sp-2);
  margin-left: auto;
}

.phone-pairing__role {
  flex: 0 1 auto;
  min-width: 0;
}

@media (max-width: 640px) {
  .phone-pairing__head {
    align-items: flex-start;
  }

  .phone-pairing__code {
    font-size: var(--fs-xl);
  }
}
</style>
