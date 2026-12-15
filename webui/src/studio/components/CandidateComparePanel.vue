<script setup lang="ts">
/**
 * 候选对比视图（工单 #38 / 审计缺口 §5，前端面）。
 *
 * 现状：每镜多次生成会沉淀多条候选（真实 asset.lineage.shotId），但此前只能
 * 在资产库里「列表 + 单预览」，没有并排 A/B。这里补齐并排播放 + 结论标注 +
 * 选片入口。选片是真实动作（store.selectClip → 后端 selected-clip 端点），
 * 拼片只取已选成片。
 *
 * 诚实边界：
 * - 「评分」= 审片量具的真实 verdict（CV 读数），不是语义评分；量具在仓外时
 *   审片可能失败，界面如实显示「未审片 / 审片中 / 审片失败」，不假装有分数。
 * - 「高清放大」：studio 侧没有真实放大端点（routeUpscaleChannel 那套是画布
 *   工作流契约、零接线），所以按钮置灰并标「待后端接线」，不调不存在的接口。
 */
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { useStudioStore } from '../store'
import { assetUrl, formatBytes, shotCandidates, verdictRank, type Asset } from '../model'
import PendingBadge from './PendingBadge.vue'

const { t } = useI18n()
const store = useStudioStore()
const shot = computed(() => store.selectedShot)
const project = computed(() => store.project)
const sortVerdict = ref(true)
const busy = ref('')

const candidates = computed<Asset[]>(() => {
  const data = project.value
  const current = shot.value
  if (!data || !current) return []
  const list = shotCandidates(data, current.id).slice()
  if (sortVerdict.value) {
    list.sort((a, b) => {
      const rank = verdictRank(a) - verdictRank(b)
      if (rank !== 0) return rank
      return (b.createdAt || '').localeCompare(a.createdAt || '')
    })
  }
  return list
})

function verdictClass(asset: Asset): string {
  const code = asset.review?.verdict?.code || ''
  if (code === 'PASS') return 'is-ok'
  if (code === 'RETRY' || code === 'FAIL') return 'is-bad'
  if (asset.review?.status === 'succeeded') return 'is-warn'
  return 'is-na'
}

function reviewLabel(asset: Asset): string {
  if (asset.review?.verdict?.code) return asset.review.verdict.code
  if (asset.review?.status === 'running') return t('studio.assets.reviewRunning')
  if (asset.review?.status === 'failed') return t('studio.candidates.reviewFailed')
  return t('studio.candidates.notReviewed')
}

function attemptLabel(asset: Asset): string {
  const job = project.value?.jobs.find(item => item.artifactId === asset.id)
  if (job) return t('studio.prompt.attempt', { count: job.attempts })
  return ''
}

function isSelected(asset: Asset): boolean {
  return shot.value?.selectedClipAssetId === asset.id
}

async function select(asset: Asset) {
  const current = shot.value
  if (!current) return
  busy.value = `select:${asset.id}`
  try {
    await store.selectClip(current.id, isSelected(asset) ? null : asset.id)
  } finally {
    busy.value = ''
  }
}

async function review(asset: Asset) {
  busy.value = `review:${asset.id}`
  try {
    await store.runReview(asset.id)
  } finally {
    busy.value = ''
  }
}

/** 放大通道是否可用：studio 当前无真实高清放大端点 → 恒 false，按钮禁用并标待接线。 */
const upscaleAvailable = computed(() => false)
</script>

<template>
  <div v-if="shot" class="cands" data-testid="studio-candidates">
    <header class="cands__head">
      <div>
        <h3 class="cands__title">{{ t('studio.candidates.title') }}</h3>
        <p class="cands__sub">{{ t('studio.candidates.count', { count: candidates.length }) }}</p>
      </div>
      <button
        v-if="candidates.length > 1"
        class="mini"
        type="button"
        data-testid="studio-cands-sort"
        @click="sortVerdict = !sortVerdict"
      >
        {{ t('studio.candidates.sortVerdict') }}
      </button>
    </header>

    <p class="cands__hint">{{ t('studio.candidates.hint') }}</p>

    <div v-if="candidates.length" class="cands__grid" data-testid="studio-cands-grid">
      <article
        v-for="asset in candidates"
        :key="asset.id"
        class="cand"
        :class="{ 'is-selected': isSelected(asset) }"
      >
        <video class="cand__media" :src="assetUrl(project!.id, asset.id)" controls preload="metadata" playsinline />
        <div class="cand__bar">
          <span class="cand__verdict" :class="verdictClass(asset)" data-testid="studio-cand-verdict">{{ reviewLabel(asset) }}</span>
          <span v-if="attemptLabel(asset)" class="cand__attempt">{{ attemptLabel(asset) }}</span>
          <span v-if="asset.durationSec" class="cand__dur">{{ Math.round(asset.durationSec * 10) / 10 }}s</span>
          <span class="cand__bytes">{{ formatBytes(asset.bytes) }}</span>
        </div>
        <p v-if="asset.review?.verdict?.reason" class="cand__why">{{ asset.review.verdict.reason }}</p>
        <div class="cand__actions">
          <button
            class="btn btn--sm"
            :class="isSelected(asset) ? 'btn--ghost' : 'btn--primary'"
            type="button"
            :disabled="busy === `select:${asset.id}`"
            :data-testid="`studio-cand-select-${asset.id}`"
            @click="select(asset)"
          >
            {{ isSelected(asset) ? t('studio.assets.clearClip') : t('studio.assets.setClip') }}
          </button>
          <button
            class="btn btn--ghost btn--sm"
            type="button"
            :disabled="busy === `review:${asset.id}`"
            :data-testid="`studio-cand-review-${asset.id}`"
            @click="review(asset)"
          >
            {{ t('studio.assets.reviewStart') }}
          </button>
        </div>
        <div class="cand__upscale">
          <button class="btn btn--ghost btn--sm" type="button" disabled data-testid="studio-cand-upscale">
            {{ t('studio.candidates.upscale') }}
          </button>
          <PendingBadge v-if="!upscaleAvailable" :reason="t('studio.candidates.upscalePending')" />
        </div>
      </article>
    </div>
    <p v-else class="cands__empty" data-testid="studio-cands-empty">{{ t('studio.candidates.empty') }}</p>
  </div>
  <p v-else class="cands__empty">{{ t('studio.candidates.noShot') }}</p>
</template>

<style scoped>
.cands {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  padding: var(--sp-3);
  min-height: 0;
  overflow: auto;
}
.cands__head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: var(--sp-2);
}
.cands__title {
  margin: 0;
  font-size: 13px;
}
.cands__sub {
  margin: 3px 0 0;
  font-size: 11px;
  color: var(--text-dim);
}
.cands__hint {
  margin: 0;
  font-size: 11px;
  color: var(--text-muted);
  line-height: 1.6;
}
.cands__grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(180px, 1fr));
  gap: var(--sp-2);
}
.cand {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  padding: var(--sp-2);
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-elevated);
}
.cand.is-selected {
  border-color: var(--accent);
  box-shadow: 0 0 0 1px color-mix(in srgb, var(--accent) 40%, transparent);
}
.cand__media {
  width: 100%;
  aspect-ratio: 16 / 9;
  border-radius: var(--radius-sm);
  background: var(--scrim);
}
.cand__bar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--sp-2);
  font-size: var(--fs-2xs);
  font-variant-numeric: tabular-nums;
  color: var(--text-dim);
}
.cand__verdict {
  font-weight: 600;
  padding: 1px 6px;
  border-radius: var(--radius-pill);
  border: 1px solid var(--border);
}
.cand__verdict.is-ok { color: var(--ok); border-color: color-mix(in srgb, var(--ok) 45%, var(--border)); }
.cand__verdict.is-warn { color: var(--warn); border-color: color-mix(in srgb, var(--warn) 45%, var(--border)); }
.cand__verdict.is-bad { color: var(--danger); border-color: color-mix(in srgb, var(--danger) 45%, var(--border)); }
.cand__verdict.is-na { color: var(--text-dim); }
.cand__why {
  margin: 0;
  font-size: var(--fs-2xs);
  color: var(--text-muted);
  line-height: 1.5;
}
.cand__actions {
  display: flex;
  gap: var(--sp-2);
}
.cand__actions .btn {
  flex: 1;
}
.cand__upscale {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  flex-wrap: wrap;
}
.cands__empty {
  padding: var(--sp-3);
  color: var(--text-dim);
  font-size: 12px;
}
</style>
