<template>
  <section class="byok-card" data-testid="byok-status-card" :aria-label="t('settings.byok.aria')">
    <div class="byok-card__head">
      <div class="byok-card__copy">
        <h3 class="byok-card__title">
          {{ t('settings.byok.title') }}
          <span class="byok-card__badge">BYOK</span>
        </h3>
        <p class="byok-card__desc">{{ t('settings.byok.description') }}</p>
      </div>
      <button type="button" class="btn btn--ghost byok-card__action" @click="focusProviderEditor">
        {{ t('settings.byok.configure') }}
      </button>
    </div>

    <dl class="byok-card__grid">
      <div class="byok-card__item">
        <dt>{{ t('settings.byok.currentModel') }}</dt>
        <dd data-testid="byok-current-model">
          <template v-if="modelName">
            <span class="byok-card__model">{{ modelName }}</span>
            <span v-if="providerName" class="byok-card__provider">{{ providerName }}</span>
          </template>
          <template v-else>—</template>
        </dd>
      </div>
      <div class="byok-card__item">
        <dt>{{ t('settings.byok.currentKey') }}</dt>
        <dd data-testid="byok-current-key">{{ credentialLabel }}</dd>
      </div>
    </dl>

    <p class="byok-card__note">{{ t('settings.byok.costNote') }}</p>
  </section>
</template>

<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRpcStore } from '@/stores/rpc'

interface LlmConfig {
  provider?: string
  model?: string
  base_url?: string
  api_key_env?: string
}

interface ConfigSnapshot {
  llm?: LlmConfig
}

interface CredentialStatus {
  provider?: string
  available?: boolean
  source?: string
  envKey?: string
  masked?: string
}

interface StatusSnapshot {
  llmConfigured?: boolean
  llmSource?: string
  llmCredentialStatus?: CredentialStatus
}

const { t } = useI18n()
const rpc = useRpcStore()

const config = ref<ConfigSnapshot>({})
const status = ref<StatusSnapshot>({})
const loaded = ref(false)

const providerName = computed(() => String(config.value.llm?.provider || ''))
const modelName = computed(() => String(config.value.llm?.model || ''))

const credentialLabel = computed(() => {
  if (!loaded.value) return '—'
  const credential = status.value.llmCredentialStatus
  // 老网关没有这个字段：如实显示 `—`，不按 llmSource 猜一把 key。
  if (!credential) return '—'
  const source = String(credential.source || '').toLowerCase()
  const masked = String(credential.masked || '').trim()
  const envKey = String(credential.envKey || config.value.llm?.api_key_env || '').trim()
  // 凭证状态若属于另一个 provider，就不是「当前这把 key」，宁可显示 —。
  const activeProvider = providerName.value.toLowerCase()
  const credentialProvider = String(credential.provider || '').toLowerCase()
  if (activeProvider && credentialProvider && activeProvider !== credentialProvider) return '—'
  if (['explicit', 'profile', 'member', 'config'].includes(source)) {
    return masked
      ? t('settings.byok.sourceSavedMasked', { masked })
      : t('settings.byok.sourceSaved')
  }
  if (source.includes('env')) {
    if (source === 'missing_env' || credential.available === false) {
      return t('settings.byok.sourceMissingEnv', { envKey: envKey || '—' })
    }
    return t('settings.byok.sourceEnv', { envKey: envKey || '—' })
  }
  if (source === 'keyless' || source === 'not_required') {
    return t('settings.byok.sourceKeyless')
  }
  if (source === 'none' || !source) {
    return t('settings.byok.sourceNone')
  }
  return source
})

async function fetchState(): Promise<{ configOk: boolean; statusOk: boolean }> {
  // 两个读接口独立成败：状态接口缺失不能让已经拿到的模型名一起变成 `—`。
  const [cfgResult, stResult] = await Promise.allSettled([
    rpc.call<ConfigSnapshot>('config.get'),
    rpc.call<StatusSnapshot>('onboarding.status'),
  ])
  if (cfgResult.status === 'fulfilled') config.value = cfgResult.value || {}
  if (stResult.status === 'fulfilled') status.value = stResult.value || {}
  return {
    configOk: cfgResult.status === 'fulfilled',
    statusOk: stResult.status === 'fulfilled',
  }
}

async function load() {
  if (rpc.state !== 'connected') return
  loaded.value = false
  let outcome = await fetchState()
  // 首次打开设置页可能撞上握手尾段；只重试一次，仍失败就如实显示 `—`。
  if (!outcome.configOk || !outcome.statusOk) {
    await new Promise(resolve => setTimeout(resolve, 800))
    if (rpc.state === 'connected') outcome = await fetchState()
  }
  loaded.value = true
}

function focusProviderEditor() {
  if (typeof document === 'undefined') return
  const target = document.querySelector<HTMLElement>('[data-testid="configured-provider-list"]')
    || document.querySelector<HTMLElement>('.setup-provider-page')
  if (!target) return
  target.scrollIntoView({ block: 'center', behavior: 'smooth' })
  const edit = target.querySelector<HTMLButtonElement>(
    '.setup-provider-card__identity, .setup-provider-card__action',
  )
  if (edit) {
    edit.focus({ preventScroll: true })
    edit.click()
  }
}

onMounted(() => {
  void load()
})

watch(
  () => rpc.state,
  (next, prev) => {
    if (next === 'connected' && prev !== 'connected') void load()
  },
)
</script>

<style scoped>
.byok-card {
  margin: var(--sp-2) 0 var(--sp-3);
  padding: var(--sp-3);
  border: 1px solid var(--border);
  border-left: 3px solid var(--accent);
  border-radius: var(--radius-md);
  background: var(--bg-surface);
}

.byok-card__head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: var(--sp-3);
  flex-wrap: wrap;
}

.byok-card__copy {
  flex: 1 1 16rem;
  min-width: 0;
}

.byok-card__title {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  margin: 0;
  color: var(--text);
  font-size: var(--fs-md);
}

.byok-card__badge {
  padding: 0 0.4rem;
  border: 1px solid color-mix(in srgb, var(--accent) 45%, var(--border));
  border-radius: var(--radius-pill);
  color: var(--accent);
  font-size: var(--fs-xs);
  font-weight: 600;
  letter-spacing: 0.04em;
}

.byok-card__desc {
  margin: 0.25rem 0 0;
  color: var(--text-muted);
  font-size: var(--fs-sm);
  line-height: 1.5;
}

.byok-card__grid {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(12rem, 1fr));
  gap: var(--sp-2) var(--sp-4);
  margin: var(--sp-3) 0 0;
}

.byok-card__item dt {
  color: var(--text-dim);
  font-size: var(--fs-xs);
}

.byok-card__item dd {
  margin: 0.15rem 0 0;
  color: var(--text);
  font-size: var(--fs-sm);
  overflow-wrap: anywhere;
}

.byok-card__model {
  font-variant-numeric: tabular-nums;
}

.byok-card__provider {
  margin-left: var(--sp-2);
  padding-left: var(--sp-2);
  border-left: 1px solid var(--border);
  color: var(--text-dim);
}

.byok-card__note {
  margin: var(--sp-2) 0 0;
  color: var(--text-dim);
  font-size: var(--fs-xs);
  line-height: 1.5;
}

.byok-card__action {
  flex: 0 0 auto;
}
</style>
