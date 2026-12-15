<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  usePlatform,
  type LicenseActivatePayload,
  type LicenseBuildChannel,
  type LicenseDeviceLoginStart,
  type LicenseStatus,
} from '@/platform'
import { resolveBuildChannel } from '@/platform/edition'
import LicensePurchasePanel from './LicensePurchasePanel.vue'

const props = defineProps<{ buildChannel?: LicenseBuildChannel }>()
/**
 * 只作为壳层状态尚未返回时的兜底。正式构建由
 * `MARGUERITE_SITE_BASE_URL` 注入，并经 license status 的 `siteBaseUrl` 回传；
 * 开发默认指向本地站点，避免组件里再出现第二份硬编码域名。
 */
const LOCAL_ACCOUNT_PORTAL_URL = 'http://127.0.0.1:8790/account/'
const { t } = useI18n()
const platform = usePlatform()
const status = shallowRef<LicenseStatus | null>(null)
const versionChannel = shallowRef<LicenseBuildChannel | null>(null)
const email = ref('')
const password = ref('')
const inviteCode = ref('')
const busy = ref(false)
const error = ref('')
const deviceFlow = shallowRef<LicenseDeviceLoginStart | null>(null)
const devicePending = ref(false)
const deviceMessage = ref('')
type DesktopPurchase = {
  entitlement_id: string
  title?: string
  kind?: string
  license_key?: string
  source_url?: string
}
const purchases = shallowRef<DesktopPurchase[]>([])
const purchasesLoaded = ref(false)
let deviceTimer: ReturnType<typeof setInterval> | null = null

const canUseDeviceLogin = computed(() => (
  typeof platform.license.deviceStart === 'function'
  && typeof platform.license.devicePoll === 'function'
))

const effectiveChannel = computed<LicenseBuildChannel>(() => (
  props.buildChannel ?? versionChannel.value ?? status.value?.buildChannel ?? 'public'
))
const isInternal = computed(() => (
  effectiveChannel.value === 'internal'
  || (!props.buildChannel && status.value?.state === 'internal_unrestricted')
))
const showStore = computed(() => (
  !isInternal.value
  && (status.value?.state === 'active' || status.value?.state === 'offline_grace')
))
const showActivation = computed(() => (
  !isInternal.value
  && status.value !== null
  && status.value.state !== 'active'
  && status.value.state !== 'offline_grace'
  && status.value.state !== 'internal_unrestricted'
  && typeof platform.license.activate === 'function'
))
const canActivate = computed(() => (
  email.value.trim().length > 0
  && Boolean(password.value) !== Boolean(inviteCode.value.trim())
))
const stateLabel = computed(() => {
  if (isInternal.value) return t('setup.runtime.license.internalNotApplicable')
  const state = status.value?.state || 'unavailable'
  return t(`setup.runtime.license.state.${state}`)
})
const expiryLabel = computed(() => {
  const exp = status.value?.exp
  return typeof exp === 'number' ? new Date(exp * 1000).toLocaleString() : ''
})
const siteBaseUrl = computed(() => (status.value?.siteBaseUrl || '').replace(/\/+$/, ''))
const accountPortalUrl = computed(() => (
  siteBaseUrl.value ? `${siteBaseUrl.value}/account/` : LOCAL_ACCOUNT_PORTAL_URL
))
const membershipOrgs = computed(() => status.value?.membership?.orgs ?? [])

/* ── P0-5 授权三态（已登录 / 未登录 / 离线）────────────────────────────
 * 诚实纪律：判定只依赖 status 真实字段（state / lastError）与本地操作错误，
 * 不猜、不伪造。网络类错误码命中即判离线，绝不把"取不到状态"误报为已授权；
 * offline_grace 表示本地授权有效但云端未校验，归离线态但仍保留本地权益展示。
 * 本段不新增任何文案 key（locales 由 team-lead 统一协调）。 */
type LicenseTriad = 'signed-in' | 'signed-out' | 'offline'
const NETWORK_ERROR_PATTERN = /NETWORK|OFFLINE|ECONN|FETCH|TIMEOUT|UNREACHABLE|DNS|CONNECTION|REFUSED/i

const errorCodes = computed<string[]>(() => {
  const codes: string[] = []
  if (status.value?.lastError?.code) codes.push(status.value.lastError.code)
  if (error.value) codes.push(error.value)
  return codes
})

const hasNetworkFailure = computed(() =>
  errorCodes.value.some((code) => NETWORK_ERROR_PATTERN.test(code)),
)

const authTriad = computed<LicenseTriad>(() => {
  // 内测版不查授权服务、始终可用：归为可用态，避免"不受限"文案配 signed-out。
  if (isInternal.value) return 'signed-in'
  const state = status.value?.state
  // 网络失败优先判离线：本地即便有 active 授权，此刻也无法向服务端校验，
  // 报 signed-in 等于伪装"已联网校验成功"。权益展示不受影响（另见本地状态）。
  if (hasNetworkFailure.value) return 'offline'
  if (state === 'offline_grace') return 'offline'
  if (state === 'active') return 'signed-in'
  return 'signed-out'
})

/** 真实账户标识：仅在 status 确实回传时展示，绝不构造占位 userId。 */
const realUserId = computed(() => status.value?.membership?.user_id?.trim() || '')

function grantDate(ms?: number | null): string {
  return typeof ms === 'number' && ms > 0 ? new Date(ms).toLocaleString() : '—'
}

function grantLabel(plan: string | null | undefined, days: number | null | undefined, endsAtMs?: number | null): string {
  const planCode = plan || 'trial'
  const date = grantDate(endsAtMs)
  return typeof days === 'number' && days > 0
    ? t('setup.runtime.license.membershipGrant', { plan: planCode, days, date })
    : t('setup.runtime.license.membershipUntimedGrant', { plan: planCode, date })
}

const internalNotice = computed(() => t('setup.runtime.license.internalNotice'))

function errorText(cause: unknown): string {
  let code = 'LICENSE_REQUEST_FAILED'
  let message = t('setup.runtime.license.requestFailed')
  if (cause && typeof cause === 'object') {
    const raw = cause as { code?: unknown; message?: unknown }
    if (typeof raw.code === 'string' && raw.code.trim()) code = raw.code
    if (typeof raw.message === 'string' && raw.message.trim()) message = raw.message
  } else if (typeof cause === 'string' && cause.trim()) {
    message = cause
  }
  return `${code}: ${message}`
}

function commandUnavailable(): string {
  return `NOT_APPLICABLE: ${t('setup.runtime.license.commandNotApplicable')}`
}

async function load() {
  busy.value = true
  error.value = ''
  try {
    if (!props.buildChannel) {
      // 与其他消费方共享同一次 app_version_info 读取（platform/edition.ts 的缓存）。
      versionChannel.value = await resolveBuildChannel(platform)
    }
    // 内测版不查授权服务：既不发请求，也不会出现「不可用/受限」这类被误读为故障的状态。
    if (isInternal.value) return
    status.value = await platform.license.getStatus()
    // Tauri 的 getStatus 只读本地内存，重启后 membership 尚未从服务端取回。
    // 首屏静默刷新一次，避免已有会员被空 membership 覆盖；刷新失败保留本地
    // 授权状态，只展示错误，不把在线刷新失败误判为授权失效。
    const locallyAuthorized = status.value?.state === 'active' || status.value?.state === 'offline_grace'
    if (locallyAuthorized && platform.license.refresh) {
      try {
        status.value = await platform.license.refresh()
        error.value = ''
      } catch (cause) {
        error.value = errorText(cause)
      }
    }
    await loadPurchases()
  } catch (cause) {
    error.value = errorText(cause)
  } finally {
    busy.value = false
  }
}

async function apply(action: () => Promise<LicenseStatus>) {
  busy.value = true
  error.value = ''
  try {
    status.value = await action()
  } catch (cause) {
    error.value = errorText(cause)
  } finally {
    busy.value = false
  }
}

async function activate() {
  if (busy.value) return
  if (!canActivate.value) {
    error.value = `CREDENTIAL_REQUIRED: ${t('setup.runtime.license.credentialHint')}`
    return
  }
  if (!platform.license.activate) {
    error.value = commandUnavailable()
    return
  }
  const payload: LicenseActivatePayload = { email: email.value.trim() }
  if (password.value) payload.password = password.value
  if (inviteCode.value.trim()) payload.inviteCode = inviteCode.value.trim()
  password.value = ''
  await apply(() => platform.license.activate!(payload))
  if (!error.value) inviteCode.value = ''
}

const MIN_DEVICE_POLL_SECONDS = 3
const MS_PER_SECOND = 1000

function stopDeviceTimer() {
  if (deviceTimer !== null) {
    clearInterval(deviceTimer)
    deviceTimer = null
  }
}

function cancelDeviceLogin() {
  stopDeviceTimer()
  deviceFlow.value = null
  devicePending.value = false
  deviceMessage.value = ''
}

async function pollDevice() {
  const flow = deviceFlow.value
  if (!flow || devicePending.value || !platform.license.devicePoll) return
  devicePending.value = true
  try {
    const result = await platform.license.devicePoll(flow.deviceCode)
    if (result.state === 'pending') {
      deviceMessage.value = t('setup.runtime.license.deviceWaiting')
      return
    }
    status.value = result
    deviceMessage.value = t('setup.runtime.license.deviceApproved')
    stopDeviceTimer()
    deviceFlow.value = null
  } catch (cause) {
    error.value = errorText(cause)
  } finally {
    devicePending.value = false
  }
}

async function startDeviceLogin() {
  if (busy.value || !platform.license.deviceStart) return
  busy.value = true
  error.value = ''
  try {
    const flow = await platform.license.deviceStart()
    deviceFlow.value = flow
    deviceMessage.value = t('setup.runtime.license.deviceWaiting')
    stopDeviceTimer()
    deviceTimer = setInterval(pollDevice, Math.max(MIN_DEVICE_POLL_SECONDS, flow.interval) * MS_PER_SECOND)
  } catch (cause) {
    error.value = errorText(cause)
  } finally {
    busy.value = false
  }
}

async function refresh() {
  if (busy.value) return
  if (!platform.license.refresh) {
    error.value = commandUnavailable()
    return
  }
  await apply(() => platform.license.refresh!())
  await loadPurchases()
}

async function logout() {
  if (busy.value) return
  if (!platform.license.logout) {
    error.value = commandUnavailable()
    return
  }
  await apply(() => platform.license.logout!())
}

async function loadPurchases() {
  const api = platform.license.purchases
  if (typeof api !== 'function') return
  try {
    const data = await api() as { install_queue?: DesktopPurchase[] }
    purchases.value = Array.isArray(data?.install_queue) ? data.install_queue : []
    purchasesLoaded.value = true
  } catch (error) {
    // 未绑定账号或站点不可达时不覆盖已有列表，也不弹错误：授权区已有独立错误位。
    // purchasesLoaded 保持 false 即状态位；warn 供排障对账。
    console.warn('[license-panel] 安装队列拉取失败，保留已有列表', error)
  }
}

function handleExternalRefresh() {
  void load()
}

onMounted(() => {
  void load()
  window.addEventListener('marguerite:license-changed', handleExternalRefresh)
})
onUnmounted(() => {
  stopDeviceTimer()
  window.removeEventListener('marguerite:license-changed', handleExternalRefresh)
})
</script>

<template>
  <section class="license-panel" data-testid="license-panel" aria-labelledby="runtime-license-title">
    <div class="license-panel__head">
      <div>
        <h4 id="runtime-license-title" class="license-panel__title">{{ t('setup.runtime.license.title') }}</h4>
        <p class="license-panel__desc">{{ t('setup.runtime.license.desc') }}</p>
      </div>
      <span class="license-panel__state" data-testid="license-state">{{ stateLabel }}</span>
    </div>

    <!-- P0-5：授权三态诚实显示。data-triad 为机器可辨标记，文案复用现有 key。 -->
    <div
      class="license-panel__triad"
      :class="`license-panel__triad--${authTriad}`"
      data-testid="license-triad"
      :data-triad="authTriad"
      role="status"
    >
      <span class="license-panel__triad-dot" aria-hidden="true" />
      <span class="license-panel__triad-text">
        <template v-if="isInternal">{{ t('setup.runtime.license.state.internal_unrestricted') }}</template>
        <template v-else-if="authTriad === 'signed-in'">
          {{ t('setup.runtime.license.triadSignedIn') }}<span v-if="realUserId" class="license-panel__triad-user"> · {{ realUserId }}</span>
        </template>
        <template v-else-if="authTriad === 'offline'">
          {{ t('setup.runtime.license.triadOffline') }}
        </template>
        <template v-else>
          {{ t('setup.runtime.license.triadSignedOut') }}
        </template>
      </span>
    </div>

    <div v-if="isInternal" class="license-panel__internal" data-testid="license-internal">
      {{ internalNotice }}
    </div>

    <template v-else>
      <div
        v-if="canUseDeviceLogin && status?.state !== 'active'"
        class="license-panel__device"
        data-testid="license-device"
      >
        <div v-if="!deviceFlow" class="license-panel__device-start">
          <div>
            <strong>{{ t('setup.runtime.license.deviceTitle') }}</strong>
            <p>{{ t('setup.runtime.license.deviceDesc') }}</p>
          </div>
          <button
            class="btn btn--ghost"
            type="button"
            data-testid="license-device-start"
            :disabled="busy"
            @click="startDeviceLogin"
          >
            {{ t('setup.runtime.license.deviceStart') }}
          </button>
        </div>
        <div v-else class="license-panel__device-flow">
          <p>{{ t('setup.runtime.license.deviceInstruction') }}</p>
          <code data-testid="license-device-code">{{ deviceFlow.userCode }}</code>
          <a
            class="license-panel__portal"
            :href="deviceFlow.verificationUri"
            target="_blank"
            rel="noopener noreferrer"
          >{{ t('setup.runtime.license.deviceOpen') }} ↗</a>
          <p class="license-panel__hint">{{ deviceMessage || t('setup.runtime.license.deviceHint') }}</p>
          <div class="license-panel__actions">
            <button
              class="btn btn--primary"
              type="button"
              data-testid="license-device-check"
              :disabled="devicePending"
              @click="pollDevice"
            >
              {{ t('setup.runtime.license.deviceCheck') }}
            </button>
            <button class="btn btn--ghost" type="button" @click="cancelDeviceLogin">
              {{ t('setup.runtime.license.deviceCancel') }}
            </button>
          </div>
        </div>
      </div>
      <dl class="license-panel__facts">
        <div>
          <dt>{{ t('setup.runtime.license.channel') }}</dt>
          <dd>{{ effectiveChannel }}</dd>
        </div>
        <div v-if="siteBaseUrl" class="license-panel__site">
          <dt>{{ t('setup.runtime.license.site') }}</dt>
          <dd :title="siteBaseUrl">{{ siteBaseUrl }}</dd>
        </div>
        <div v-if="status?.tier">
          <dt>{{ t('setup.runtime.license.tier') }}</dt>
          <dd>{{ status.tier }}</dd>
        </div>
        <div v-if="expiryLabel">
          <dt>{{ t('setup.runtime.license.expires') }}</dt>
          <dd>{{ expiryLabel }}</dd>
        </div>
        <div>
          <dt>{{ t('setup.runtime.license.supportCommercial') }}</dt>
          <dd>{{ t('setup.runtime.license.supportNotIntegrated') }}</dd>
        </div>
      </dl>

      <div v-if="status?.features.length" class="license-panel__features">
        <code v-for="feature in status.features" :key="feature">{{ feature }}</code>
      </div>

      <div
        v-if="status?.membership && membershipOrgs.length"
        class="license-panel__membership"
        data-testid="license-membership"
      >
        <h5 class="license-panel__purchases-title">{{ t('setup.runtime.license.membershipTitle') }}</h5>
        <div v-for="org in membershipOrgs" :key="org.org_id" class="license-panel__membership-org">
          <strong>{{ org.tier_name || org.tier_id || org.plan_code || org.org_id }}</strong>
          <p v-if="org.current_period_ends_at_ms">
            {{ t('setup.runtime.license.membershipPeriodEnd', { date: grantDate(org.current_period_ends_at_ms) }) }}
          </p>
          <ul v-if="org.grants?.length">
            <li v-for="grant in org.grants" :key="grant.id">
              {{ grantLabel(grant.plan_code, grant.days, grant.ends_at_ms) }}
            </li>
          </ul>
          <p v-else class="license-panel__hint">{{ t('setup.runtime.license.membershipEmpty') }}</p>
        </div>
      </div>

      <LicensePurchasePanel v-if="showStore" />

      <div v-if="purchases.length" class="license-panel__purchases" data-testid="license-purchases">
        <h5 class="license-panel__purchases-title">{{ t('setup.runtime.license.purchasesTitle') }}</h5>
        <ul>
          <li v-for="item in purchases" :key="item.entitlement_id">
            <span>{{ item.title || item.entitlement_id }}</span>
            <small v-if="item.kind">{{ item.kind }}</small>
            <code v-if="item.license_key">{{ item.license_key }}</code>
            <a v-if="item.source_url" :href="item.source_url" target="_blank" rel="noopener noreferrer">
              {{ t('setup.runtime.license.purchasesOpen') }}
            </a>
          </li>
        </ul>
      </div>
      <p
        v-else-if="purchasesLoaded"
        class="license-panel__hint"
        data-testid="license-purchases-empty"
      >{{ t('setup.runtime.license.purchasesEmpty') }}</p>

      <a
        v-if="!isInternal"
        class="license-panel__portal"
        data-testid="license-account-portal"
        :href="accountPortalUrl"
        target="_blank"
        rel="noopener noreferrer"
      >
        <span>{{ t('setup.runtime.license.manageAccount') }}</span>
        <span aria-hidden="true">↗</span>
      </a>

      <form v-if="showActivation" class="license-panel__form" @submit.prevent="activate">
        <label>
          <span>{{ t('setup.runtime.license.email') }}</span>
          <input
            v-model.trim="email"
            class="control-input"
            type="email"
            autocomplete="username"
            data-testid="license-email"
          >
        </label>
        <label>
          <span>{{ t('setup.runtime.license.password') }}</span>
          <input
            v-model="password"
            class="control-input"
            type="password"
            autocomplete="current-password"
            data-testid="license-password"
          >
        </label>
        <label>
          <span>{{ t('setup.runtime.license.inviteCode') }}</span>
          <input
            v-model.trim="inviteCode"
            class="control-input"
            type="text"
            autocomplete="off"
            data-testid="license-invite-code"
          >
        </label>
        <p class="license-panel__hint">{{ t('setup.runtime.license.credentialHint') }}</p>
        <button
          class="btn btn--primary"
          type="button"
          data-testid="license-activate"
          :disabled="busy"
          @click="activate"
        >
          {{ t('setup.runtime.license.activate') }}
        </button>
      </form>

      <div class="license-panel__actions">
        <button
          v-if="platform.license.refresh"
          class="btn btn--ghost"
          type="button"
          data-testid="license-refresh"
          :disabled="busy"
          @click="refresh"
        >
          {{ t('setup.runtime.license.refresh') }}
        </button>
        <button
          v-if="status?.state === 'active' && platform.license.logout"
          class="btn btn--ghost"
          type="button"
          data-testid="license-logout"
          :disabled="busy"
          @click="logout"
        >
          {{ t('setup.runtime.license.logout') }}
        </button>
      </div>
    </template>

    <p v-if="status?.lastError" class="license-panel__error" role="alert">
      {{ status.lastError.code }}: {{ status.lastError.message }}
    </p>
    <p v-if="error" class="license-panel__error" role="alert" data-testid="license-error">{{ error }}</p>
  </section>
</template>

<style scoped>
.license-panel {
  position: relative;
  isolation: isolate;
  display: flex;
  flex-direction: column;
  gap: var(--sp-3);
  margin-top: var(--sp-3);
  padding: calc(var(--sp-3) + 4px);
  border: 1px solid color-mix(in srgb, var(--border) 82%, var(--accent));
  border-radius: var(--radius-card);
  background:
    linear-gradient(145deg, color-mix(in srgb, var(--accent) 5%, transparent), transparent 46%),
    color-mix(in srgb, var(--surface-2) 82%, transparent);
  overflow: hidden;
}

.license-panel::before {
  content: "";
  position: absolute;
  top: -1px;
  right: -1px;
  width: 34px;
  height: 34px;
  border-top: 1px solid color-mix(in srgb, var(--accent) 72%, transparent);
  border-right: 1px solid color-mix(in srgb, var(--accent) 72%, transparent);
  pointer-events: none;
}

.license-panel::after {
  content: "";
  position: absolute;
  z-index: -1;
  top: -74px;
  right: -54px;
  width: 180px;
  height: 180px;
  border: 1px solid color-mix(in srgb, var(--accent) 16%, transparent);
  border-radius: 50%;
  box-shadow: 0 0 0 22px color-mix(in srgb, var(--accent) 3%, transparent);
  pointer-events: none;
}

.license-panel__head {
  align-items: flex-start;
  display: flex;
  gap: var(--sp-3);
  justify-content: space-between;
}

.license-panel__title {
  font-size: var(--fs-sm);
  margin: 0;
}

.license-panel__desc,
.license-panel__hint {
  color: var(--text-dim);
  font-size: var(--fs-xs);
  margin: var(--sp-1) 0 0;
}

.license-panel__state {
  color: var(--accent);
  font-size: var(--fs-xs);
  white-space: nowrap;
}

.license-panel__triad {
  align-items: center;
  display: flex;
  font-size: var(--fs-xs);
  gap: var(--sp-2);
}

.license-panel__triad-dot {
  border-radius: 50%;
  flex: 0 0 auto;
  height: 8px;
  width: 8px;
}

.license-panel__triad--signed-in .license-panel__triad-dot { background: var(--ok); }
.license-panel__triad--signed-out .license-panel__triad-dot { background: var(--text-dim); }
.license-panel__triad--offline .license-panel__triad-dot { background: var(--danger); }

.license-panel__triad-user {
  color: var(--text-dim);
  font-family: var(--font-mono);
}

.license-panel__internal {
  color: var(--ok);
  font-size: var(--fs-sm);
}

.license-panel__facts {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-3);
  margin: 0;
}

.license-panel__facts div {
  min-width: 140px;
}

.license-panel__facts dt {
  color: var(--text-dim);
  font-size: var(--fs-2xs);
}

.license-panel__facts dd {
  font-size: var(--fs-xs);
  margin: var(--sp-1) 0 0;
}

.license-panel__site dd {
  color: var(--accent);
  font-family: var(--font-mono);
  max-width: 260px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.license-panel__device {
  display: grid;
  gap: var(--sp-3);
  padding: var(--sp-3);
  border: 1px solid color-mix(in srgb, var(--border) 80%, var(--accent));
  border-radius: var(--radius-card);
  background:
    repeating-linear-gradient(135deg, transparent 0 11px, color-mix(in srgb, var(--accent) 4%, transparent) 11px 12px),
    var(--surface-2);
}
.license-panel__device-start {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--sp-4);
}
.license-panel__device-start strong { font-size: 12px; }
.license-panel__device-start p,
.license-panel__device-flow > p {
  margin: var(--sp-1) 0 0;
  color: var(--text-muted);
  font-size: var(--fs-2xs);
  line-height: 1.6;
}
.license-panel__device-flow code {
  justify-self: start;
  padding: 7px 12px;
  border: 1px solid var(--border);
  border-radius: var(--radius-control);
  background: var(--bg-hover);
  color: var(--text);
  font: 600 18px/1.2 var(--font-mono);
  letter-spacing: .14em;
}
.license-panel__features {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
}

.license-panel__features code {
  background: var(--bg-hover);
  border-radius: var(--radius-pill);
  font-size: var(--fs-2xs);
  padding: var(--sp-1) var(--sp-2);
}

.license-panel__portal {
  align-items: center;
  border: 1px solid var(--border);
  border-radius: var(--radius-control);
  color: var(--text);
  display: inline-flex;
  font-size: var(--fs-xs);
  gap: var(--sp-2);
  justify-content: space-between;
  padding: var(--sp-2) var(--sp-3);
  text-decoration: none;
  width: min(100%, 420px);
  transition:
    border-color var(--dur-fast) var(--ease-standard),
    background var(--dur-fast) var(--ease-standard),
    color var(--dur-fast) var(--ease-standard);
}

.license-panel__portal:hover,
.license-panel__portal:focus-visible {
  border-color: var(--accent);
  background: color-mix(in srgb, var(--accent) 6%, transparent);
  color: var(--accent);
}

@media (max-width: 768px) {
  .license-panel__device-start {
    align-items: stretch;
    flex-direction: column;
  }

  .license-panel__site dd {
    max-width: 100%;
  }
}

@media (prefers-reduced-motion: reduce) {
  .license-panel__portal {
    transition: none;
  }
}

.license-panel__form {
  display: grid;
  gap: var(--sp-2);
  grid-template-columns: repeat(auto-fit, minmax(180px, 1fr));
}

.license-panel__form label {
  color: var(--text-dim);
  display: flex;
  flex-direction: column;
  font-size: var(--fs-2xs);
  gap: var(--sp-1);
}

.license-panel__hint,
.license-panel__form button {
  grid-column: 1 / -1;
}

.license-panel__form button {
  justify-self: start;
}

.license-panel__actions {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
}

.license-panel__error {
  color: var(--danger);
  font-size: var(--fs-xs);
  margin: 0;
  overflow-wrap: anywhere;
}
</style>
