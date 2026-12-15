<!--
  LicenseStatus.vue — 桌面端许可状态卡片（新增，2026-11-30 七小时冲刺·商业化分路）

  只做“诚实呈现”，不做数据来源：
  - 本组件不发任何网络请求、不调任何 Tauri 命令、不读本地许可文件。
  - 许可数据全部由 host 以 props 传入；host 从哪里读许可（官网账户接口 /
    本地许可文件 / Tauri 命令）是未定事项，见 docs/design/commerce-gaps-2026-11-30.md §5。
  - 没传的字段一律写“未返回”，不猜、不补默认值；无法识别的 status 写“未知状态”。
  - 文案走 vue-i18n（license.status.*），键与中英文见
    docs/design/commerce-i18n-keys-2026-11-30.md；六个 locale 文件补键前，
    缺键会按 fallbackLocale 回退显示（与 McpCatalog 之前的做法一致）。
-->
<template>
  <section class="license-status" :data-state="state" aria-labelledby="licenseStatusTitle">
    <h2 id="licenseStatusTitle">{{ t('license.status.title') }}</h2>

    <p v-if="loading" class="license-status__state" role="status" data-testid="license-loading">
      {{ t('license.status.loading') }}
    </p>

    <p v-else-if="error" class="license-status__state" role="alert" data-testid="license-error">
      {{ errorText }}
    </p>

    <p v-else-if="!license" class="license-status__state" role="status" data-testid="license-none">
      {{ t('license.status.notLoaded') }}
    </p>

    <dl v-else class="license-status__list">
      <div>
        <dt>{{ t('license.status.tier') }}</dt>
        <dd data-testid="license-tier">{{ license.tier ?? t('license.status.notReturned') }}</dd>
      </div>
      <div>
        <dt>{{ t('license.status.status') }}</dt>
        <dd data-testid="license-status">
          <span class="license-status__badge" :data-license-status="license.status ?? 'unknown'">
            {{ statusLabel }}
          </span>
        </dd>
      </div>
      <div>
        <dt>{{ t('license.status.expiresAt') }}</dt>
        <dd data-testid="license-expires">{{ license.expiresAt ?? t('license.status.notReturned') }}</dd>
      </div>
      <div>
        <dt>{{ t('license.status.seats') }}</dt>
        <dd data-testid="license-seats">{{ seatsText }}</dd>
      </div>
      <div v-if="license.source">
        <dt>{{ t('license.status.source') }}</dt>
        <dd data-testid="license-source">{{ license.source }}</dd>
      </div>
    </dl>

    <p v-if="!loading && !error && license" class="license-status__hint" data-testid="license-hint">
      {{ t('license.status.hint') }}
    </p>
  </section>
</template>

<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'

export interface LicenseInfo {
  /** 档位名，只认 host 传入的值；不传即“未返回”。 */
  tier?: string | null
  /** 许可状态：active | trial | expired | revoked | suspended；其他值按“未知状态”呈现。 */
  status?: string | null
  /** 到期时间原文（host 负责格式化）；不传即“未返回”。 */
  expiresAt?: string | null
  /** 已用席位数；与 seatsLimit 必须成对出现才渲染“x / y”，否则写“未返回”。 */
  seatsUsed?: number | null
  seatsLimit?: number | null
  /** 数据来源说明（如“官网账户接口”）；不传则不渲染这一行。 */
  source?: string | null
}

const props = defineProps<{
  license?: LicenseInfo | null
  loading?: boolean
  /** host 传入的错误码：unauthenticated | unavailable | 其他原文（原样显示）。 */
  error?: string | null
}>()

const { t } = useI18n()

const state = computed(() => {
  if (props.loading) return 'loading'
  if (props.error) return 'error'
  if (!props.license) return 'none'
  return 'ok'
})

const statusLabel = computed(() => {
  switch (props.license?.status) {
    case 'active':
      return t('license.status.active')
    case 'trial':
      return t('license.status.trial')
    case 'expired':
      return t('license.status.expired')
    case 'revoked':
      return t('license.status.revoked')
    case 'suspended':
      return t('license.status.suspended')
    default:
      return t('license.status.unknown')
  }
})

const errorText = computed(() => {
  switch (props.error) {
    case 'unauthenticated':
      return t('license.status.errorUnauthenticated')
    case 'unavailable':
      return t('license.status.errorUnavailable')
    default:
      return props.error ?? t('license.status.errorUnavailable')
  }
})

const seatsText = computed(() => {
  const used = props.license?.seatsUsed
  const limit = props.license?.seatsLimit
  if (typeof used === 'number' && typeof limit === 'number') {
    return `${used} / ${limit}`
  }
  return t('license.status.notReturned')
})
</script>

<style scoped>
.license-status {
  padding: 1rem 1.25rem;
  border: 1px solid var(--line);
  border-radius: var(--radius-md);
}
.license-status h2 {
  margin: 0 0 0.6rem;
  font-size: var(--fs-lg);
}
.license-status__state {
  margin: 0;
  color: var(--ink-soft);
  line-height: 1.7;
}
.license-status__list {
  display: grid;
  gap: 0.5rem 1.5rem;
  margin: 0;
}
.license-status__list div {
  display: flex;
  gap: 0.75rem;
  align-items: baseline;
}
.license-status__list dt {
  color: var(--ink-soft);
  font-size: var(--fs-sm);
  white-space: nowrap;
}
.license-status__list dd {
  margin: 0;
  font-weight: 600;
}
.license-status__badge[data-license-status='expired'],
.license-status__badge[data-license-status='revoked'],
.license-status__badge[data-license-status='suspended'] {
  color: var(--danger-ink);
}
.license-status__hint {
  margin: 0.75rem 0 0;
  color: var(--ink-soft);
  font-size: var(--fs-sm);
  line-height: 1.7;
}
</style>
