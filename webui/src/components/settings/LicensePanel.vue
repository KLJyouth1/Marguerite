<script setup lang="ts">
import { computed, onMounted, ref, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  usePlatform,
  type LicenseActivatePayload,
  type LicenseBuildChannel,
  type LicenseStatus,
} from '@/platform'

const props = defineProps<{ buildChannel?: LicenseBuildChannel }>()
const { t } = useI18n()
const platform = usePlatform()
const status = shallowRef<LicenseStatus | null>(null)
const versionChannel = shallowRef<LicenseBuildChannel | null>(null)
const email = ref('')
const password = ref('')
const inviteCode = ref('')
const busy = ref(false)
const error = ref('')

const effectiveChannel = computed<LicenseBuildChannel>(() => (
  props.buildChannel ?? versionChannel.value ?? status.value?.buildChannel ?? 'public'
))
const isInternal = computed(() => (
  effectiveChannel.value === 'internal'
  || (!props.buildChannel && status.value?.state === 'internal_unrestricted')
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
  const state = status.value?.state || 'unavailable'
  return t(`setup.runtime.license.state.${state}`)
})
const expiryLabel = computed(() => {
  const exp = status.value?.exp
  return typeof exp === 'number' ? new Date(exp * 1000).toLocaleString() : ''
})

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
    if (!props.buildChannel && platform.license.getBuildChannel) {
      versionChannel.value = await platform.license.getBuildChannel()
    }
    status.value = await platform.license.getStatus()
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

async function refresh() {
  if (busy.value) return
  if (!platform.license.refresh) {
    error.value = commandUnavailable()
    return
  }
  await apply(() => platform.license.refresh!())
}

async function logout() {
  if (busy.value) return
  if (!platform.license.logout) {
    error.value = commandUnavailable()
    return
  }
  await apply(() => platform.license.logout!())
}

onMounted(load)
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

    <div v-if="isInternal" class="license-panel__internal" data-testid="license-internal">
      {{ t('setup.runtime.license.internalUnrestricted') }}
    </div>

    <template v-else>
      <dl class="license-panel__facts">
        <div>
          <dt>{{ t('setup.runtime.license.channel') }}</dt>
          <dd>{{ effectiveChannel }}</dd>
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
  border-top: 1px solid var(--hairline);
  display: flex;
  flex-direction: column;
  gap: var(--sp-3);
  margin-top: var(--sp-3);
  padding-top: var(--sp-3);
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
