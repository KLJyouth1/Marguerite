<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { usePlatform } from '@/platform'
import type { LicenseStorePlan, LicenseStoreSnapshot } from '@/platform'

const { t } = useI18n()
const platform = usePlatform()
const store = ref<LicenseStoreSnapshot | null>(null)
const loading = ref(false)
const paying = ref('')
const error = ref('')
const notice = ref('')
const selectedMethod = ref('balance')

const canPurchase = computed(() => (
  typeof platform.license.store === 'function'
  && typeof platform.license.order === 'function'
))
const plans = computed(() => store.value?.plans || [])
const balance = computed(() => store.value?.balance || { available_minor: 0, currency: 'CNY' })
const selectedPlan = computed(() => plans.value.find((plan) => plan.code === selectedPlanCode.value) || null)
const selectedPlanCode = ref('')
const methodLabels: Record<string, string> = {
  get balance() { return t('setup.runtime.licenseStore.balanceMethod') },
  get wechat() { return t('setup.runtime.licenseStore.wechatMethod') },
}
const methods = computed(() => (store.value?.methods?.length ? store.value.methods : [
  { id: 'balance', label: '', enabled: true },
  { id: 'wechat', label: '', enabled: false, reason: t('setup.runtime.licenseStore.wechatPending') },
]).map((method) => ({
  ...method,
  label: methodLabels[method.id] || method.label,
  reason: method.id === 'wechat' ? t('setup.runtime.licenseStore.wechatPending') : method.reason,
})))

function money(minor: number, currency = 'CNY') {
  try {
    return new Intl.NumberFormat('zh-CN', { style: 'currency', currency, maximumFractionDigits: 2 }).format(minor / 100)
  } catch (error) {
    // F10：老旧 WebView 可能缺 Intl 货币数据；回退文本仍可读，但要留痕。
    console.warn('[F10] Intl currency format unavailable', error)
    return `¥${(minor / 100).toFixed(2)}`
  }
}

function quotaText(value: number) {
  if (value >= 100_000_000) return `${(value / 100_000_000).toFixed(value % 100_000_000 ? 1 : 0)}亿`
  if (value >= 1_000_000) return `${(value / 1_000_000).toFixed(value % 1_000_000 ? 1 : 0)}M`
  return String(value)
}

function errorText(cause: unknown): string {
  if (cause && typeof cause === 'object') {
    const raw = cause as { code?: unknown; message?: unknown }
    if (typeof raw.message === 'string' && raw.message.trim()) {
      return typeof raw.code === 'string' && raw.code.trim() ? `${raw.code}: ${raw.message}` : raw.message
    }
  }
  return cause instanceof Error ? cause.message : String(cause)
}

async function load() {
  if (!canPurchase.value) return
  loading.value = true
  error.value = ''
  try {
    store.value = await platform.license.store!()
    if (!selectedPlanCode.value || !plans.value.some((plan) => plan.code === selectedPlanCode.value)) {
      selectedPlanCode.value = plans.value[0]?.code || ''
    }
  } catch (cause) {
    error.value = errorText(cause)
  } finally {
    loading.value = false
  }
}

function choose(plan: LicenseStorePlan) {
  selectedPlanCode.value = plan.code
  notice.value = ''
  error.value = ''
}

function idempotencyKey(): string {
  const cryptoApi = globalThis.crypto
  if (cryptoApi && typeof cryptoApi.randomUUID === 'function') return cryptoApi.randomUUID()
  return `desk-${Date.now()}-${Math.random().toString(36).slice(2)}`
}

async function pay() {
  const plan = selectedPlan.value
  if (!plan || paying.value || !canPurchase.value) return
  if (selectedMethod.value !== 'balance') {
    error.value = t('setup.runtime.licenseStore.wechatPending')
    return
  }
  paying.value = plan.code
  notice.value = ''
  error.value = ''
  try {
    const result = await platform.license.order!(plan.code, idempotencyKey())
    if (result.order?.status === 'paid') {
      notice.value = t('setup.runtime.licenseStore.paid', {
        plan: plan.name,
        amount: money(result.order.payable_minor ?? result.order.amount_minor ?? 0, result.order.currency || plan.currency),
        balance: money(result.balance.available_minor, result.balance.currency),
      })
    } else {
      error.value = t('setup.runtime.licenseStore.orderPending', { status: result.order?.status || 'unknown' })
    }
    await load()
    if (platform.license.refresh) {
      try {
        await platform.license.refresh()
        window.dispatchEvent(new CustomEvent('marguerite:license-changed'))
      } catch (cause) {
        error.value = t('setup.runtime.licenseStore.refreshFailed', { detail: errorText(cause) })
      }
    }
  } catch (cause) {
    error.value = errorText(cause)
  } finally {
    paying.value = ''
  }
}

onMounted(load)
</script>

<template>
  <section v-if="canPurchase" class="license-store" data-testid="license-store" aria-labelledby="license-store-title">
    <div class="license-store__head">
      <div>
        <p class="license-store__eyebrow">{{ t('setup.runtime.licenseStore.eyebrow') }}</p>
        <h4 id="license-store-title" class="license-store__title">{{ t('setup.runtime.licenseStore.title') }}</h4>
        <p class="license-store__desc">{{ t('setup.runtime.licenseStore.desc') }}</p>
      </div>
      <div class="license-store__balance">
        <span>{{ t('setup.runtime.licenseStore.balance') }}</span>
        <strong>{{ money(balance.available_minor, balance.currency) }}</strong>
      </div>
    </div>

    <p v-if="loading" class="license-store__hint">{{ t('setup.runtime.licenseStore.loading') }}</p>
    <p v-else-if="store && store.current" class="license-store__current">
      {{ t('setup.runtime.licenseStore.current', { plan: store.current.name || store.current.tier_id }) }}
    </p>

    <div v-if="plans.length" class="license-store__plans">
      <button
        v-for="plan in plans"
        :key="plan.code"
        type="button"
        class="license-plan"
        :class="{ 'license-plan--active': plan.code === selectedPlanCode, 'license-plan--hot': plan.highlight }"
        :aria-pressed="plan.code === selectedPlanCode"
        @click="choose(plan)"
      >
        <span class="license-plan__top">
          <b>{{ plan.name }}</b>
          <span v-if="plan.badge" class="license-plan__badge">{{ plan.badge }}</span>
        </span>
        <span class="license-plan__price">{{ money(plan.price_minor, plan.currency) }}<small>/{{ t('setup.runtime.licenseStore.month') }}</small></span>
        <span class="license-plan__spec">{{ quotaText(plan.token_quota) }} tokens · {{ plan.rpm }} RPM · {{ plan.max_concurrency }} {{ t('setup.runtime.licenseStore.concurrency') }}</span>
        <span class="license-plan__spec">{{ plan.key_limit < 0 ? t('setup.runtime.licenseStore.unlimited') : plan.key_limit }} {{ t('setup.runtime.licenseStore.keys') }}</span>
      </button>
    </div>
    <p v-else-if="!loading" class="license-store__hint">{{ t('setup.runtime.licenseStore.noPlans') }}</p>

    <template v-if="plans.length">
      <fieldset class="license-store__methods">
        <legend>{{ t('setup.runtime.licenseStore.chooseMethod') }}</legend>
        <label v-for="method in methods" :key="method.id" class="license-method" :class="{ 'license-method--disabled': !method.enabled }">
          <input v-model="selectedMethod" type="radio" :value="method.id" :disabled="!method.enabled">
          <span>
            <b>{{ method.label }}</b>
            <small v-if="!method.enabled">{{ method.reason || t('setup.runtime.licenseStore.comingSoon') }}</small>
            <small v-else>{{ method.id === 'balance' ? t('setup.runtime.licenseStore.balanceHint') : '' }}</small>
          </span>
        </label>
      </fieldset>

      <div class="license-store__actions">
        <button
          class="btn btn--primary"
          type="button"
          data-testid="license-store-pay"
          :disabled="Boolean(paying) || selectedMethod !== 'balance'"
          @click="pay"
        >
          {{ paying ? t('setup.runtime.licenseStore.paying') : t('setup.runtime.licenseStore.pay', { plan: selectedPlan?.name || '' }) }}
        </button>
        <button class="license-store__portal" type="button" @click="load">
          {{ t('setup.runtime.licenseStore.reload') }}
        </button>
      </div>
    </template>

    <p v-if="notice" class="license-store__notice" role="status" data-testid="license-store-notice">{{ notice }}</p>
    <p v-if="error" class="license-store__error" role="alert" data-testid="license-store-error">{{ error }}</p>
  </section>
</template>

<style scoped>
.license-store {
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
}
.license-store__head { display: flex; justify-content: space-between; gap: var(--sp-3); align-items: flex-start; }
.license-store__eyebrow { margin: 0 0 var(--sp-1); color: var(--accent); font: 600 var(--fs-2xs)/1.2 var(--font-mono); letter-spacing: .12em; }
.license-store__title { margin: 0; font-size: var(--fs-sm); }
.license-store__desc, .license-store__hint, .license-store__current { margin: var(--sp-1) 0 0; color: var(--text-dim); font-size: var(--fs-xs); line-height: 1.6; }
.license-store__balance { min-width: 128px; padding: var(--sp-2) var(--sp-3); border: 1px solid var(--border); border-radius: var(--radius-control); text-align: right; }
.license-store__balance span { display: block; color: var(--text-dim); font-size: var(--fs-2xs); }
.license-store__balance strong { display: block; margin-top: 3px; font: 600 16px/1.2 var(--font-mono); }
.license-store__plans { display: grid; grid-template-columns: repeat(auto-fit, minmax(170px, 1fr)); gap: var(--sp-2); }
.license-plan {
  display: flex; flex-direction: column; gap: var(--sp-2); padding: var(--sp-3); text-align: left;
  border: 1px solid var(--border); border-radius: var(--radius-card);
  background: color-mix(in srgb, var(--surface-2) 76%, transparent); color: var(--text); cursor: pointer;
}
.license-plan:hover, .license-plan:focus-visible { border-color: var(--accent); }
.license-plan--active { border-color: var(--accent); box-shadow: 0 0 0 1px color-mix(in srgb, var(--accent) 55%, transparent) inset; background: color-mix(in srgb, var(--accent) 8%, var(--surface-2)); }
.license-plan--hot .license-plan__price { color: var(--accent); }
.license-plan__top { display: flex; align-items: center; justify-content: space-between; gap: var(--sp-2); }
.license-plan__badge { padding: 1px 6px; border: 1px solid color-mix(in srgb, var(--accent) 45%, var(--border)); border-radius: 999px; color: var(--accent); font-size: var(--fs-2xs); }
.license-plan__price { font: 600 20px/1.2 var(--font-mono); }
.license-plan__price small { color: var(--text-dim); font: 400 var(--fs-2xs)/1 var(--font-sans); }
.license-plan__spec { color: var(--text-dim); font-size: var(--fs-2xs); }
.license-store__methods { display: grid; gap: var(--sp-2); margin: 0; padding: var(--sp-3) var(--sp-3); border: 1px solid var(--border); border-radius: var(--radius-card); }
.license-store__methods legend { padding: 0 var(--sp-1); color: var(--text-dim); font-size: var(--fs-2xs); }
.license-method { display: flex; gap: var(--sp-2); align-items: flex-start; font-size: var(--fs-xs); }
.license-method input { margin-top: 2px; }
.license-method b { display: block; font-size: var(--fs-xs); }
.license-method small { display: block; margin-top: 2px; color: var(--text-dim); font-size: var(--fs-2xs); }
.license-method--disabled { opacity: .6; }
.license-store__actions { display: flex; flex-wrap: wrap; align-items: center; gap: var(--sp-3); }
.license-store__portal { padding: 0; border: 0; background: none; color: var(--text-dim); font-size: var(--fs-xs); text-decoration: underline; text-underline-offset: 3px; cursor: pointer; }
.license-store__notice, .license-store__error { margin: 0; font-size: var(--fs-xs); line-height: 1.6; overflow-wrap: anywhere; }
.license-store__notice { color: var(--ok); }
.license-store__error { color: var(--danger); }
@media (max-width: 640px) {
  .license-store__head { flex-direction: column; }
  .license-store__balance { width: 100%; text-align: left; }
}
</style>