<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import MarketProductCard from './MarketProductCard.vue'
import MarketProductDetail from './MarketProductDetail.vue'
import {
  MARKET_SLOTS,
  type MarketItem,
  type MarketSlot,
} from './marketTypes'
import { useMarketCatalog, type MarketProvider } from './useMarketCatalog'

const props = defineProps<{ provider: MarketProvider }>()
const { t } = useI18n()

const MARKET_DEBOUNCE_MS = 200

const {
  slot,
  query,
  items,
  loading,
  error,
  isEmpty,
  reload,
  selectSlot,
  clearFilters,
  detail,
  detailLoading,
  detailError,
  openDetail,
  retryDetail,
  closeDetail,
} = useMarketCatalog(props.provider, { debounceMs: MARKET_DEBOUNCE_MS })

interface MarketTab {
  value: MarketSlot | null
  label: string
}

const tabs = computed<MarketTab[]>(() => [
  { value: null, label: t('market.tab.all') },
  ...MARKET_SLOTS.map((value): MarketTab => ({ value, label: t(`market.slot.${value}`) })),
])

const selectedId = ref<string | null>(null)

function handleSelect(item: MarketItem): void {
  selectedId.value = item.id
  void openDetail(item.id)
}

function handleClose(): void {
  selectedId.value = null
  closeDetail()
}
</script>

<template>
  <section class="market-shell">
    <header class="market-hero">
      <div class="market-hero__copy">
        <!-- 删掉 "MARKETPLACE" 眉标：12px 全大写 + 0.12em 字距在中文界面里是
             最典型的"AI 生成页"装饰层，且它下面的 H1 已经说明了这是什么页面
             （playbook G3 装饰层、G9 删除装饰性分隔，A6 禁止小字大写加宽）。 -->
        <h1 class="market-hero__title">{{ t('market.hero.title') }}</h1>
        <p class="market-hero__subtitle">
          {{ t('market.hero.subtitle') }}
        </p>
      </div>

      <label class="market-search">
        <span class="market-search__label">{{ t('market.search.label') }}</span>
        <input
          v-model="query"
          class="market-search__input"
          type="search"
          :placeholder="t('market.search.placeholder')"
          @keyup.enter="reload"
        />
      </label>
    </header>

    <nav class="market-tabs" :aria-label="t('market.tabs.label')">
      <button
        v-for="tab in tabs"
        :key="tab.value ?? 'all'"
        class="market-tab"
        type="button"
        :aria-pressed="slot === tab.value"
        @click="selectSlot(tab.value)"
      >{{ tab.label }}</button>
    </nav>

    <div class="market-toolbar">
      <!-- 错误态不再拿一个「—」占位：它既不是数字也不是状态说明，只会让人
           以为计数坏了。失败信息由下面的 alert 面板负责（H6 状态表达）。 -->
      <p v-if="!error" class="market-toolbar__count" role="status">
        <template v-if="loading">{{ t('market.loading') }}</template>
        <template v-else>{{ t('market.results.count', { count: items.length }) }}</template>
      </p>
      <button
        v-if="slot !== null || query"
        class="market-toolbar__clear"
        type="button"
        @click="clearFilters"
      >{{ t('market.filters.clear') }}</button>
    </div>

    <div v-if="loading" class="market-grid" aria-busy="true">
      <div
        v-for="n in 6"
        :key="n"
        class="market-card market-card--skeleton"
        aria-hidden="true"
      >
        <span class="market-skeleton market-skeleton--badge"></span>
        <span class="market-skeleton market-skeleton--title"></span>
        <span class="market-skeleton market-skeleton--line"></span>
        <span class="market-skeleton market-skeleton--line market-skeleton--short"></span>
        <span class="market-skeleton market-skeleton--price"></span>
      </div>
    </div>

    <section v-else-if="error" class="market-state market-state--error" role="alert">
      <p class="market-state__mark" aria-hidden="true">!</p>
      <h2 class="market-state__title">{{ t('market.error.title') }}</h2>
      <!-- 只给人话，不把 "Cannot read properties of undefined" 这类内部异常
           当正文（H5 禁止把实现细节暴露到界面）；原始错误留给 title / 控制台。 -->
      <p class="market-state__body" :title="error">
        {{ t('market.error.body') }}
      </p>
      <button class="market-action" type="button" @click="reload">{{ t('market.error.retry') }}</button>
    </section>

    <section v-else-if="isEmpty" class="market-state">
      <p class="market-state__mark" aria-hidden="true">◇</p>
      <h2 class="market-state__title">{{ t('market.empty.title') }}</h2>
      <p class="market-state__body">
        {{ t('market.empty.body') }}
      </p>
      <button
        v-if="slot !== null || query"
        class="market-action"
        type="button"
        @click="clearFilters"
      >{{ t('market.filters.clear') }}</button>
      <button v-else class="market-action" type="button" @click="reload">{{ t('market.empty.refresh') }}</button>
    </section>

    <div v-else class="market-grid">
      <MarketProductCard
        v-for="item in items"
        :key="item.id"
        :item="item"
        @select="handleSelect"
      />
    </div>

    <MarketProductDetail
      :open="selectedId !== null"
      :item="detail"
      :loading="detailLoading"
      :error="detailError"
      @close="handleClose"
      @retry="retryDetail"
    />
  </section>
</template>

<style scoped>
.market-shell {
  display: flex;
  flex-direction: column;
  gap: var(--sp-4);
  width: 100%;
}

.market-hero {
  align-items: flex-end;
  background:
    linear-gradient(
      135deg,
      color-mix(in srgb, var(--accent) 9%, var(--bg-surface)),
      var(--bg-surface) 62%
    );
  border: 1px solid var(--border);
  border-radius: var(--radius-panel);
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-4);
  justify-content: space-between;
  padding: var(--sp-5);
}

.market-hero__copy {
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
  max-width: 58ch;
}

.market-hero__title {
  color: var(--text);
  font-family: var(--font-display);
  font-size: var(--fs-xl);
  font-weight: 700;
  line-height: 1.1;
  margin: 0;
}

.market-hero__subtitle {
  color: var(--text-muted);
  font-size: var(--fs-sm);
  /* 中文说明行高 1.65（A3/#3）。 */
  line-height: 1.65;
  margin: 0;
}

.market-search {
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
  min-width: min(320px, 100%);
}

.market-search__label {
  color: var(--text-muted);
  font-size: var(--fs-xs);
  font-weight: 600;
}

.market-search__input {
  background: var(--bg);
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-control);
  color: var(--text);
  font-size: var(--fs-sm);
  padding: var(--sp-2) var(--sp-3);
  transition:
    border-color var(--dur-fast) var(--ease-standard),
    box-shadow var(--dur-fast) var(--ease-standard);
  width: 100%;
}

.market-search__input::placeholder {
  color: var(--text-dim);
}

.market-search__input:focus-visible {
  border-color: var(--accent);
  outline: 2px solid var(--accent);
  outline-offset: 2px;
}

.market-tabs {
  display: flex;
  gap: var(--sp-2);
  overflow-x: auto;
  padding-bottom: var(--sp-1);
  scrollbar-width: thin;
}

.market-tab {
  background: var(--bg-surface);
  border: 1px solid var(--border);
  border-radius: var(--radius-pill);
  color: var(--text-muted);
  cursor: pointer;
  font-size: var(--fs-sm);
  /* 实测原高 26px：低于桌面 28px 的下限，也低于指针 24px 的可点面积（I3/#26）。
     32px 同时对齐任务记录页的筛选条基线（B4）。 */
  min-height: 32px;
  padding: 0 var(--sp-3);
  transition:
    background var(--dur-fast) var(--ease-standard),
    border-color var(--dur-fast) var(--ease-standard),
    color var(--dur-fast) var(--ease-standard);
  white-space: nowrap;
}

.market-tab:hover {
  border-color: var(--border-strong);
  color: var(--text);
}

.market-tab[aria-pressed="true"] {
  background: color-mix(in srgb, var(--accent) 16%, var(--bg-surface));
  border-color: color-mix(in srgb, var(--accent) 46%, var(--border));
  color: var(--accent);
}

.market-tab:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: 2px;
}

.market-toolbar {
  align-items: center;
  display: flex;
  gap: var(--sp-2);
  justify-content: space-between;
  min-height: 24px;
}

.market-toolbar__count {
  color: var(--text-dim);
  font-size: var(--fs-xs);
  margin: 0;
}

.market-toolbar__clear {
  background: transparent;
  border: 0;
  color: var(--accent);
  cursor: pointer;
  font-size: var(--fs-xs);
  padding: 0;
  text-decoration: underline;
}

.market-toolbar__clear:hover {
  color: var(--accent-hover);
}

.market-toolbar__clear:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: 2px;
}

.market-grid {
  display: grid;
  gap: var(--sp-3);
  grid-template-columns: repeat(auto-fill, minmax(248px, 1fr));
}

.market-card {
  background: var(--bg-surface);
  border: 1px solid var(--edge-card-border);
  border-radius: var(--radius-card);
  display: flex;
  flex-direction: column;
  gap: var(--sp-3);
  min-height: 188px;
  padding: var(--sp-4);
}

.market-card--skeleton {
  pointer-events: none;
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
  height: 22px;
  width: 72%;
}

.market-skeleton--line {
  height: 12px;
  width: 100%;
}

.market-skeleton--short {
  width: 64%;
}

.market-skeleton--price {
  height: 18px;
  margin-top: auto;
  width: 44%;
}

.market-state {
  align-items: center;
  background: var(--bg-surface);
  /* 虚线边框在这里没有语义（不是投放区/待补位），整块 700px 虚线反而比
     内容抢眼；实线 + 留白足以表达"一块状态面板"（G3 装饰层）。 */
  border: 1px solid var(--border);
  border-radius: var(--radius-panel);
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  padding: var(--sp-8) var(--sp-4);
  text-align: center;
}

.market-state--error {
  background: color-mix(in srgb, var(--danger) 8%, var(--bg-surface));
  border-color: color-mix(in srgb, var(--danger) 40%, var(--border));
}

.market-state--error .market-state__mark {
  background: color-mix(in srgb, var(--danger) 14%, var(--bg-surface));
  color: var(--danger);
}

.market-state__mark {
  align-items: center;
  background: var(--bg-surface-2);
  border-radius: var(--radius-pill);
  color: var(--text-muted);
  display: inline-flex;
  font-size: var(--fs-lg);
  height: 44px;
  justify-content: center;
  margin: 0;
  width: 44px;
}

.market-state__title {
  color: var(--text);
  font-family: var(--font-display);
  font-size: var(--fs-lg);
  font-weight: 650;
  margin: 0;
}

.market-state__body {
  color: var(--text-muted);
  font-size: var(--fs-sm);
  margin: 0;
  max-width: 46ch;
}

.market-action {
  background: var(--accent);
  border: 1px solid var(--accent);
  border-radius: var(--radius-control);
  color: var(--accent-foreground);
  cursor: pointer;
  font-size: var(--fs-sm);
  font-weight: 600;
  margin-top: var(--sp-1);
  padding: var(--sp-2) var(--sp-4);
  transition: background var(--dur-fast) var(--ease-standard);
}

@media (max-width: 767.98px) {
  /* 390 宽：分类标签是本页的主导航，触控目标补到 44（I3/#26）；标签行仍
     单行横滚，不换行，避免首屏被两行标签吃掉。 */
  .market-tab {
    min-height: 44px;
    padding: 0 var(--sp-4);
  }

  .market-hero {
    align-items: stretch;
    flex-direction: column;
    padding: var(--sp-4);
  }

  .market-search {
    min-width: 0;
  }

  .market-state {
    padding: var(--sp-6) var(--sp-4);
  }
}

.market-action:hover {
  background: var(--accent-hover);
  border-color: var(--accent-hover);
}

.market-action:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: 2px;
}

@keyframes market-shimmer {
  from {
    background-position: 100% 0;
  }
  to {
    background-position: 0 0;
  }
}
</style>
