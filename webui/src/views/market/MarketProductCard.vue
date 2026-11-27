<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  formatMarketPrice,
  type MarketItem,
} from './marketTypes'

const props = defineProps<{ item: MarketItem }>()
const emit = defineEmits<{ select: [item: MarketItem] }>()
const { t } = useI18n()

const priceLabel = computed(() => formatMarketPrice(props.item.min_price_cents))

const ratingLabel = computed(() => {
  const rating = props.item.rating
  if (typeof rating !== 'number') return t('market.card.ratingEmpty')
  return t('market.card.ratingValue', { rating: rating.toFixed(1) })
})

const badgeClass = computed(() => `market-badge market-badge--${props.item.slot}`)

function select(): void {
  emit('select', props.item)
}
</script>

<template>
  <article
    class="market-card"
    role="button"
    tabindex="0"
    @click="select"
    @keydown.enter.prevent="select"
    @keydown.space.prevent="select"
  >
    <header class="market-card__top">
      <span :class="badgeClass">{{ t(`market.slot.${item.slot}`) }}</span>
      <span class="market-card__rating" :aria-label="ratingLabel">
        <span class="market-card__star" aria-hidden="true">★</span>
        <span>{{ typeof item.rating === 'number' ? item.rating.toFixed(1) : '—' }}</span>
      </span>
    </header>

    <h3 class="market-card__title">{{ item.title }}</h3>

    <p v-if="item.summary" class="market-card__summary">{{ item.summary }}</p>
    <p v-else class="market-card__summary market-card__summary--muted">{{ t('market.card.noSummary') }}</p>

    <footer class="market-card__foot">
      <span class="market-card__author">{{ item.author_name || item.author_id }}</span>
      <span v-if="priceLabel" class="market-card__price">{{ priceLabel }}</span>
      <span v-else class="market-card__price market-card__price--pending" :title="t('market.card.pricePending')">—</span>
    </footer>
  </article>
</template>

<style scoped>
.market-card {
  display: flex;
  flex-direction: column;
  gap: var(--sp-3);
  padding: var(--sp-4);
  border: 1px solid var(--edge-card-border);
  border-radius: var(--radius-card);
  background: var(--bg-surface);
  cursor: pointer;
  min-height: 188px;
  text-align: left;
  transition:
    transform var(--dur-fast) var(--ease-out),
    border-color var(--dur-fast) var(--ease-standard),
    box-shadow var(--dur-fast) var(--ease-standard);
}

.market-card:hover {
  transform: translateY(-2px);
  border-color: color-mix(in srgb, var(--accent) 32%, var(--border));
  box-shadow: var(--shadow-lg);
}

.market-card:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: 2px;
  transform: translateY(-2px);
}

.market-card__top {
  align-items: center;
  display: flex;
  gap: var(--sp-2);
  justify-content: space-between;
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

.market-card__rating {
  align-items: center;
  color: var(--text-dim);
  display: inline-flex;
  font-size: var(--fs-xs);
  gap: var(--sp-1);
}

.market-card__star {
  color: var(--warn);
}

.market-card__title {
  color: var(--text);
  font-family: var(--font-display);
  font-size: var(--fs-lg);
  font-weight: 650;
  line-height: 1.25;
  margin: 0;
}

.market-card__summary {
  color: var(--text-muted);
  display: -webkit-box;
  font-size: var(--fs-sm);
  line-height: 1.45;
  margin: 0;
  overflow: hidden;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 2;
}

.market-card__summary--muted {
  color: var(--text-dim);
  font-style: italic;
}

.market-card__foot {
  align-items: baseline;
  border-top: 1px solid var(--hairline);
  display: flex;
  gap: var(--sp-2);
  justify-content: space-between;
  margin-top: auto;
  padding-top: var(--sp-3);
}

.market-card__author {
  color: var(--text-dim);
  font-size: var(--fs-xs);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.market-card__price {
  color: var(--text);
  font-size: var(--fs-md);
  font-weight: 700;
  white-space: nowrap;
}

.market-card__price--pending {
  color: var(--text-dim);
  font-weight: 500;
}
</style>
