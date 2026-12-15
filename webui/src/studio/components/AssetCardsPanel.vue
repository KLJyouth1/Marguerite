<script setup lang="ts">
/**
 * 资产卡 UI（工单 #38 / 审计缺口 §8，前端面）。
 *
 * 现状：项目里有连续性契约（人物/道具/地点 + referenceAssetIds）和 brief 风格文本，
 * 但没有独立的风格卡资产、也没有跨项目资产库（search_assets 只吃单项目）。
 * 这里把已有的实体投影成「卡」，引用计数全部从真实镜头字段算出：
 * - 角色：被多少镜的 shot.characters 引用
 * - 地点：被多少镜的 shot.locationId 引用
 * - 道具：被多少镜的 shot.props 引用
 * - 风格：brief.style 会进每条编译提示词 → 引用数取镜头总数，并标「派生」
 *
 * 诚实边界：跨项目复用/全局镜头库未实现（PendingBadge），空态也如实呈现，
 * 不编造复用率或跨项目引用。
 */
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { useStudioStore } from '../store'
import { assetUrl, deriveAssetCards, type AssetCard } from '../model'
import PendingBadge from './PendingBadge.vue'

const { t } = useI18n()
const store = useStudioStore()
const project = computed(() => store.project)

const cards = computed(() => (project.value ? deriveAssetCards(project.value) : []))

const grouped = computed(() => {
  const order: AssetCard['kind'][] = ['character', 'location', 'prop', 'style']
  return order
    .map(kind => ({ kind, items: cards.value.filter(card => card.kind === kind) }))
    .filter(group => group.items.length)
})

function kindLabel(kind: AssetCard['kind']): string {
  switch (kind) {
    case 'character':
      return t('studio.continuityPanel.characters')
    case 'location':
      return t('studio.continuityPanel.locations')
    case 'prop':
      return t('studio.continuityPanel.props')
    case 'style':
      return t('studio.cards.kindStyle')
  }
}

/** 真实引用该卡片的镜头（用于展示与被引用计数）。 */
function referencingShotIds(card: AssetCard): string[] {
  const data = project.value
  if (!data) return []
  if (card.kind === 'style') return data.brief.style?.trim() ? data.shots.map(shot => shot.id) : []
  if (card.kind === 'location') return data.shots.filter(shot => shot.locationId === card.id).map(shot => shot.id)
  const key = card.kind === 'character' ? 'characters' : 'props'
  return data.shots
    .filter(shot => (shot[key] || []).includes(card.id))
    .map(shot => shot.id)
}

function shotTitle(shotId: string): string {
  const shot = project.value?.shots.find(item => item.id === shotId)
  return shot ? `S${shot.index}` : shotId
}

function thumbAssetIds(card: AssetCard): string[] {
  return card.referenceAssetIds.filter(id => project.value?.assets.some(asset => asset.id === id))
}

function jumpToShot(shotId: string) {
  store.selectedShotId = shotId
}
</script>

<template>
  <div v-if="project" class="cards" data-testid="studio-cards">
    <header class="cards__head">
      <h3 class="cards__title">{{ t('studio.cards.title') }}</h3>
      <p class="cards__hint">{{ t('studio.cards.hint') }}</p>
    </header>

    <div v-for="group in grouped" :key="group.kind" class="cards__group" :data-testid="`studio-cards-${group.kind}`">
      <h4 class="cards__gtitle">{{ kindLabel(group.kind) }}</h4>
      <div class="cards__row">
        <article v-for="card in group.items" :key="card.id" class="card" :class="{ 'is-derived': card.derived }">
          <div class="card__media">
            <template v-if="thumbAssetIds(card).length">
              <img
                v-for="id in thumbAssetIds(card).slice(0, 3)"
                :key="id"
                class="card__thumb"
                :src="assetUrl(project.id, id)"
                :alt="card.name"
                loading="lazy"
              />
            </template>
            <span v-else class="card__noimg" aria-hidden="true">◎</span>
          </div>
          <div class="card__body">
            <span class="card__name">{{ card.name || t('studio.cards.unnamed') }}</span>
            <span class="card__count" :class="{ 'is-zero': referencingShotIds(card).length === 0 }" data-testid="studio-card-count">
              {{ referencingShotIds(card).length === 0
                ? t('studio.cards.noRefs')
                : t('studio.cards.referenceCount', { count: referencingShotIds(card).length }) }}
            </span>
            <p v-if="card.derived" class="card__derived">{{ t('studio.cards.styleDerived') }}</p>
            <div v-if="referencingShotIds(card).length" class="card__refs">
              <button
                v-for="shotId in referencingShotIds(card).slice(0, 8)"
                :key="shotId"
                class="card__ref"
                type="button"
                :data-testid="`studio-card-ref-${card.id}-${shotId}`"
                @click="jumpToShot(shotId)"
              >
                {{ shotTitle(shotId) }}
              </button>
            </div>
            <p v-else-if="card.kind === 'style' && !card.name" class="card__styleempty">{{ t('studio.cards.styleEmpty') }}</p>
          </div>
        </article>
      </div>
    </div>

    <p v-if="!cards.length" class="cards__empty" data-testid="studio-cards-empty">{{ t('studio.cards.empty') }}</p>

    <div class="cards__foot">
      <PendingBadge :reason="t('studio.cards.crossProjectPending')" />
      <p class="cards__style-note">{{ t('studio.cards.styleNote') }}</p>
    </div>
  </div>
  <p v-else class="cards__empty">{{ t('studio.cards.noProject') }}</p>
</template>

<style scoped>
.cards {
  display: flex;
  flex-direction: column;
  gap: var(--sp-3);
  padding: var(--sp-3);
  min-height: 0;
  overflow: auto;
}
.cards__head {
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
}
.cards__title {
  margin: 0;
  font-size: 13px;
}
.cards__hint {
  margin: 0;
  font-size: 11px;
  color: var(--text-muted);
  line-height: 1.6;
}
.cards__group {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
}
.cards__gtitle {
  margin: 0;
  font-size: 11px;
  letter-spacing: 0.08em;
  text-transform: uppercase;
  color: var(--text-dim);
}
.cards__row {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
  gap: var(--sp-2);
}
.card {
  display: flex;
  flex-direction: column;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-elevated);
  overflow: hidden;
}
.card.is-derived {
  border-style: dashed;
}
.card__media {
  display: flex;
  gap: 2px;
  height: 54px;
  background: var(--scrim);
}
.card__thumb {
  flex: 1;
  min-width: 0;
  height: 100%;
  object-fit: cover;
}
.card__noimg {
  flex: 1;
  display: grid;
  place-items: center;
  color: var(--text-dim);
  font-size: var(--fs-lg);
}
.card__body {
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
  padding: var(--sp-2);
}
.card__name {
  font-size: 12px;
  font-weight: 600;
  color: var(--text);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.card__count {
  font-size: var(--fs-2xs);
  color: var(--text-muted);
}
.card__count.is-zero {
  color: var(--text-dim);
  font-style: italic;
}
.card__derived,
.card__styleempty {
  margin: 0;
  font-size: var(--fs-2xs);
  color: var(--warn);
}
.card__refs {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-1);
}
.card__ref {
  font-size: var(--fs-2xs);
  padding: 1px 6px;
  border-radius: var(--radius-pill);
  border: 1px solid var(--border);
  background: transparent;
  color: var(--text-muted);
  cursor: pointer;
}
.card__ref:hover {
  border-color: var(--accent);
  color: var(--text);
}
.cards__foot {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
}
.cards__style-note {
  margin: 0;
  font-size: var(--fs-2xs);
  color: var(--text-dim);
}
.cards__empty {
  padding: var(--sp-3);
  color: var(--text-dim);
  font-size: 12px;
}
</style>
