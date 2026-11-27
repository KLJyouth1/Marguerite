<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  formatMarketPrice,
  type MarketItem,
  type MarketTier,
  type MarketVersion,
} from './marketTypes'

const props = defineProps<{
  open: boolean
  item: MarketItem | null
  loading: boolean
  error: string | null
}>()

const emit = defineEmits<{
  close: []
  retry: []
  buy: [tier: MarketTier]
}>()

const { t } = useI18n()

const purchaseNotice = ref(false)

const sortedTiers = computed<MarketTier[]>(() =>
  [...(props.item?.tiers ?? [])].sort((a, b) => a.price_cents - b.price_cents),
)

const versions = computed<MarketVersion[]>(() => {
  if (!props.item) return []
  if (props.item.versions.length > 0) return props.item.versions
  return props.item.version ? [props.item.version] : []
})

const badgeClass = computed(() =>
  props.item ? `market-badge market-badge--${props.item.slot}` : 'market-badge',
)

watch(
  () => props.item?.id,
  () => {
    purchaseNotice.value = false
  },
)

watch(
  () => props.open,
  (isOpen) => {
    if (!isOpen) purchaseNotice.value = false
  },
)

function licenseLabel(scope: MarketTier['license_scope']): string {
  return t(`market.license.${scope}`)
}

function requestPurchase(tier: MarketTier): void {
  purchaseNotice.value = true
  emit('buy', tier)
}
</script>

<template>
  <div v-if="open" class="market-drawer">
    <button
      class="market-drawer__backdrop"
      type="button"
      :aria-label="t('market.detail.close')"
      @click="emit('close')"
    ></button>

    <aside
      class="market-drawer__panel"
      role="dialog"
      aria-modal="true"
      :aria-label="t('market.detail.eyebrow')"
    >
      <header class="market-drawer__head">
        <span class="market-drawer__eyebrow">{{ t('market.detail.eyebrow') }}</span>
        <button
          class="market-drawer__close"
          type="button"
          :aria-label="t('market.detail.close')"
          @click="emit('close')"
        >×</button>
      </header>

      <div v-if="loading" class="market-drawer__loading" aria-busy="true">
        <span class="market-skeleton market-skeleton--badge"></span>
        <span class="market-skeleton market-skeleton--title"></span>
        <span class="market-skeleton market-skeleton--line"></span>
        <span class="market-skeleton market-skeleton--line"></span>
        <span class="market-sr" role="status">{{ t('market.detail.loading') }}</span>
      </div>

      <div v-else-if="error" class="market-drawer__error" role="alert">
        <p class="market-drawer__error-title">{{ t('market.detail.error') }}</p>
        <p class="market-drawer__muted">{{ error }}</p>
        <button class="market-action" type="button" @click="emit('retry')">{{ t('market.detail.retry') }}</button>
      </div>

      <div v-else-if="item" class="market-drawer__body">
        <div class="market-drawer__meta">
          <span :class="badgeClass">{{ t(`market.slot.${item.slot}`) }}</span>
          <span v-if="item.author_name" class="market-drawer__author">{{ item.author_name }}</span>
        </div>

        <h2 class="market-drawer__title">{{ item.title }}</h2>

        <p v-if="item.summary" class="market-drawer__summary">{{ item.summary }}</p>
        <p v-else class="market-drawer__summary market-drawer__muted">{{ t('market.detail.noSummary') }}</p>

        <section class="market-drawer__section">
          <h3 class="market-drawer__section-title">{{ t('market.detail.versions') }}</h3>
          <ul v-if="versions.length" class="market-version-list">
            <li v-for="version in versions" :key="version.id" class="market-version">
              <span class="market-version__tag">{{ version.version }}</span>
              <span v-if="version.changelog" class="market-version__note">{{ version.changelog }}</span>
              <span v-else class="market-version__note market-drawer__muted">{{ t('market.detail.noChangelog') }}</span>
            </li>
          </ul>
          <p v-else class="market-drawer__muted">{{ t('market.detail.noVersions') }}</p>
        </section>

        <section class="market-drawer__section">
          <h3 class="market-drawer__section-title">{{ t('market.detail.tiers') }}</h3>

          <div v-if="sortedTiers.length" class="market-tier-list">
            <article v-for="tier in sortedTiers" :key="tier.id" class="market-tier">
              <header class="market-tier__head">
                <h4 class="market-tier__name">{{ tier.name }}</h4>
                <span class="market-tier__price">
                  {{ formatMarketPrice(tier.price_cents, tier.currency) ?? '—' }}
                </span>
              </header>

              <p class="market-tier__scope">
                <span>{{ licenseLabel(tier.license_scope) }}</span>
                <span>{{ t('market.detail.seats', { count: tier.seats }) }}</span>
                <span>{{ t('market.detail.devices', { count: tier.max_devices }) }}</span>
              </p>

              <ul v-if="tier.features.length" class="market-tier__features">
                <li v-for="feature in tier.features" :key="feature">{{ feature }}</li>
              </ul>

              <ul v-if="tier.perks.length" class="market-tier__perks">
                <li v-for="perk in tier.perks" :key="perk.id" class="market-tier__perk">
                  <span>{{ perk.name }}</span>
                  <span v-if="perk.quantity > 1" class="market-tier__qty">×{{ perk.quantity }}</span>
                </li>
              </ul>

              <button class="market-buy" type="button" @click="requestPurchase(tier)">{{ t('market.detail.buy') }}</button>
            </article>
          </div>

          <p v-else class="market-drawer__muted">{{ t('market.detail.noTiers') }}</p>

          <p v-if="purchaseNotice" class="market-drawer__notice" role="status">{{ t('market.detail.purchasePending') }}</p>
        </section>
      </div>

      <div v-else class="market-drawer__empty">
        {{ t('market.detail.unavailable') }}
      </div>
    </aside>
  </div>
</template>

<style scoped>
.market-drawer {
  display: flex;
  inset: 0;
  justify-content: flex-end;
  position: fixed;
  z-index: 70;
}

.market-drawer__backdrop {
  background: color-mix(in srgb, var(--bg) 70%, transparent);
  border: 0;
  cursor: pointer;
  inset: 0;
  padding: 0;
  position: absolute;
}

.market-drawer__panel {
  animation: market-drawer-in var(--dur-enter) var(--ease-out);
  background: var(--bg-elevated);
  border-left: 1px solid var(--border);
  border-radius: var(--radius-panel) 0 0 var(--radius-panel);
  display: flex;
  flex-direction: column;
  gap: var(--sp-4);
  height: 100%;
  overflow-y: auto;
  padding: var(--sp-5);
  position: relative;
  width: min(560px, 100%);
}

.market-drawer__head {
  align-items: center;
  display: flex;
  justify-content: space-between;
}

.market-drawer__eyebrow {
  color: var(--text-dim);
  font-size: var(--fs-2xs);
  font-weight: 600;
  letter-spacing: 0.1em;
  text-transform: uppercase;
}

.market-drawer__close {
  align-items: center;
  background: var(--bg-surface);
  border: 1px solid var(--border);
  border-radius: var(--radius-pill);
  color: var(--text-muted);
  cursor: pointer;
  display: inline-flex;
  font-size: var(--fs-md);
  height: 32px;
  justify-content: center;
  line-height: 1;
  transition:
    background var(--dur-fast) var(--ease-standard),
    color var(--dur-fast) var(--ease-standard);
  width: 32px;
}

.market-drawer__close:hover {
  background: var(--bg-hover);
  color: var(--text);
}

.market-drawer__close:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: 2px;
}

.market-drawer__body {
  display: flex;
  flex-direction: column;
  gap: var(--sp-4);
}

.market-drawer__meta {
  align-items: center;
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
}

.market-badge {
  align-items: center;
  background: color-mix(in srgb, var(--badge-ink) 14%, var(--bg-surface));
  border: 1px solid color-mix(in srgb, var(--badge-ink) 34%, var(--border));
  border-radius: var(--radius-pill);
  color: var(--badge-ink);
  display: inline-flex;
  font-size: var(--fs-2xs);
  font-weight: 600;
  letter-spacing: 0.04em;
  padding: 2px var(--sp-2);
  text-transform: uppercase;
}

.market-badge--skill {
  --badge-ink: var(--accent);
}

.market-badge--tool {
  --badge-ink: var(--info);
}

.market-badge--mcp {
  --badge-ink: var(--queued);
}

.market-badge--agent {
  --badge-ink: var(--ok);
}

.market-badge--agent_team {
  --badge-ink: var(--warn);
}

.market-badge--connector {
  --badge-ink: var(--accent-secondary);
}

.market-badge--theme,
.market-badge--desktop_build,
.market-badge--desktop_source {
  --badge-ink: var(--text-muted);
}

.market-drawer__author {
  color: var(--text-dim);
  font-size: var(--fs-sm);
}

.market-drawer__title {
  color: var(--text);
  font-family: var(--font-display);
  font-size: var(--fs-xl);
  font-weight: 700;
  line-height: 1.15;
  margin: 0;
}

.market-drawer__summary {
  color: var(--text-muted);
  font-size: var(--fs-sm);
  line-height: 1.6;
  margin: 0;
  white-space: pre-wrap;
}

.market-drawer__section {
  border-top: 1px solid var(--hairline);
  display: flex;
  flex-direction: column;
  gap: var(--sp-3);
  padding-top: var(--sp-4);
}

.market-drawer__section-title {
  color: var(--text);
  font-size: var(--fs-sm);
  font-weight: 600;
  margin: 0;
}

.market-version-list {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  list-style: none;
  margin: 0;
  padding: 0;
}

.market-version {
  align-items: baseline;
  display: flex;
  gap: var(--sp-2);
}

.market-version__tag {
  background: var(--bg-surface-2);
  border-radius: var(--radius-pill);
  color: var(--accent);
  font-family: var(--font-mono);
  font-size: var(--fs-xs);
  padding: 2px var(--sp-2);
}

.market-version__note {
  color: var(--text-dim);
  font-size: var(--fs-xs);
}

.market-tier-list {
  display: flex;
  flex-direction: column;
  gap: var(--sp-3);
}

.market-tier {
  background: var(--bg-surface);
  border: 1px solid var(--border);
  border-radius: var(--radius-card);
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  padding: var(--sp-3);
}

.market-tier__head {
  align-items: baseline;
  display: flex;
  gap: var(--sp-2);
  justify-content: space-between;
}

.market-tier__name {
  color: var(--text);
  font-size: var(--fs-md);
  font-weight: 650;
  margin: 0;
}

.market-tier__price {
  color: var(--text);
  font-size: var(--fs-lg);
  font-weight: 700;
}

.market-tier__scope {
  color: var(--text-dim);
  display: flex;
  flex-wrap: wrap;
  font-size: var(--fs-xs);
  gap: var(--sp-2);
  margin: 0;
}

.market-tier__features,
.market-tier__perks {
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
  list-style: none;
  margin: 0;
  padding: 0;
}

.market-tier__features li {
  color: var(--text-muted);
  font-size: var(--fs-sm);
  padding-left: var(--sp-3);
  position: relative;
}

.market-tier__features li::before {
  color: var(--accent);
  content: "·";
  left: 0;
  position: absolute;
}

.market-tier__perk {
  align-items: center;
  background: var(--bg-surface-2);
  border-radius: var(--radius-sm);
  color: var(--text-muted);
  display: flex;
  font-size: var(--fs-xs);
  gap: var(--sp-2);
  justify-content: space-between;
  padding: var(--sp-1) var(--sp-2);
}

.market-tier__qty {
  color: var(--text-dim);
  font-family: var(--font-mono);
}

.market-buy {
  align-self: flex-start;
  background: var(--accent);
  border: 1px solid transparent;
  border-radius: var(--radius-control);
  color: var(--accent-foreground);
  cursor: pointer;
  font-size: var(--fs-sm);
  font-weight: 600;
  padding: var(--sp-2) var(--sp-4);
  transition:
    background var(--dur-fast) var(--ease-standard),
    border-color var(--dur-fast) var(--ease-standard);
}

.market-buy:hover {
  background: var(--accent-hover);
  border-color: var(--accent-hover);
}

.market-buy:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: 2px;
}

.market-drawer__notice {
  background: color-mix(in srgb, var(--accent) 12%, var(--bg-surface));
  border: 1px solid color-mix(in srgb, var(--accent) 30%, var(--border));
  border-radius: var(--radius-sm);
  color: var(--text-muted);
  font-size: var(--fs-xs);
  margin: 0;
  padding: var(--sp-2) var(--sp-3);
}

.market-drawer__muted {
  color: var(--text-dim);
}

.market-drawer__empty {
  color: var(--text-dim);
  padding: var(--sp-6) 0;
  text-align: center;
}

.market-drawer__error {
  background: color-mix(in srgb, var(--danger) 8%, var(--bg-surface));
  border: 1px solid color-mix(in srgb, var(--danger) 36%, var(--border));
  border-radius: var(--radius-card);
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  padding: var(--sp-4);
}

.market-drawer__error-title {
  color: var(--danger);
  font-size: var(--fs-sm);
  font-weight: 600;
  margin: 0;
}

.market-action {
  align-self: flex-start;
  background: var(--accent);
  border: 1px solid var(--accent);
  border-radius: var(--radius-control);
  color: var(--accent-foreground);
  cursor: pointer;
  font-size: var(--fs-sm);
  font-weight: 600;
  padding: var(--sp-2) var(--sp-4);
  transition: background var(--dur-fast) var(--ease-standard);
}

.market-action:hover {
  background: var(--accent-hover);
  border-color: var(--accent-hover);
}

.market-action:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: 2px;
}

.market-drawer__loading {
  display: flex;
  flex-direction: column;
  gap: var(--sp-3);
}

.market-skeleton {
  animation: market-shimmer var(--dur-pulse) linear infinite;
  background: linear-gradient(
    90deg,
    var(--bg-surface-2) 25%,
    var(--bg-hover) 37%,
    var(--bg-surface-2) 63%
  );
  background-size: 400% 100%;
  border-radius: var(--radius-sm);
  display: block;
}

.market-skeleton--badge {
  border-radius: var(--radius-pill);
  height: 20px;
  width: 84px;
}

.market-skeleton--title {
  height: 28px;
  width: 78%;
}

.market-skeleton--line {
  height: 14px;
  width: 100%;
}

.market-sr {
  border: 0;
  clip: rect(0 0 0 0);
  height: 1px;
  margin: -1px;
  overflow: hidden;
  padding: 0;
  position: absolute;
  white-space: nowrap;
  width: 1px;
}

@keyframes market-shimmer {
  from {
    background-position: 100% 0;
  }
  to {
    background-position: 0 0;
  }
}

@keyframes market-drawer-in {
  from {
    opacity: 0;
    transform: translateX(24px);
  }
  to {
    opacity: 1;
    transform: translateX(0);
  }
}

@media (max-width: 640px) {
  .market-drawer__panel {
    border-left: 0;
    border-radius: 0;
    padding: var(--sp-4);
    width: 100%;
  }
}
</style>
