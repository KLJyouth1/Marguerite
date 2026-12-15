<script setup lang="ts">
/**
 * Asset library: content search over prompt text / shot text / tags / description,
 * not filename filtering. Every asset states its lineage: shot, job, prompt version,
 * first frame. Finished renders can be sent to the review kit; the verdict lands on
 * the card, the report is attached to the asset.
 */
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRouter } from 'vue-router'
import Icon from '@/components/Icon.vue'
import { useStudioStore } from '../store'
import {
  assetDurationCheck,
  assetUrl,
  formatBytes,
  reviewFileUrl,
  signedSeconds,
} from '../model'
import type { Asset } from '../model'

const { t } = useI18n()
const router = useRouter()
const store = useStudioStore()

/** 资产检索输入防抖（ms）。 */
const SEARCH_DEBOUNCE_MS = 220

const project = computed(() => store.project)

// Chromium keeps a metadata-only <video> on a blank first frame; seek a hair
// forward so the library thumbnail is a real frame, not a gray block.
/** 视频资产用同镜的图片资产做海报，避免资产库一次拉 7 条 MP4。 */
function posterFor(asset: Asset): string {
  const p = project.value
  if (!p) return ''
  const shotId = asset.lineage?.shotId
  const still = (p.assets || []).find(
    item => item.kind === 'image' && (!shotId || item.lineage?.shotId === shotId),
  )
  return still ? assetUrl(p.id, still.id) : ''
}

const query = ref(store.searchQuery)
let timer: ReturnType<typeof setTimeout> | null = null

const items = computed(() =>
  store.searchQuery
    ? store.searchResults
    : (project.value?.assets || []).map(asset => ({
        asset,
        score: 0,
        matchedFields: [] as string[],
      })),
)

watch(query, value => {
  if (timer) clearTimeout(timer)
  timer = setTimeout(() => {
    void store.runSearch(value.trim())
  }, SEARCH_DEBOUNCE_MS)
})

const busy = ref('')
const designLinkError = ref('')

/** 空态四分：检索中 / 检索失败（≠空库）/ 检索无结果（≠空库）/ 真空库。 */
const emptyKind = computed<'searching' | 'failed' | 'noMatch' | 'empty'>(() => {
  if (store.searching) return 'searching'
  if (store.searchQuery && store.searchError) return 'failed'
  if (store.searchQuery) return 'noMatch'
  return 'empty'
})
const emptyText = computed(() => {
  switch (emptyKind.value) {
    case 'searching':
      return t('studio.assets.searching')
    case 'failed':
      return t('studio.assets.searchFailed', { error: store.searchError })
    case 'noMatch':
      return t('contentSearch.empty')
    default:
      return t('studio.assets.empty')
  }
})

const seeding = ref(false)
async function seedCase() {
  seeding.value = true
  try {
    await store.createAcceptanceProject()
  } catch (error) {
    store.notice = error instanceof Error ? error.message : String(error)
  } finally {
    seeding.value = false
  }
}

function lineageText(assetId: string): string {
  const asset = project.value?.assets.find(item => item.id === assetId)
  if (!asset) return ''
  const shot = project.value?.shots.find(item => item.id === asset.lineage.shotId)
  const bits = [
    shot ? `S${shot.index} ${shot.title}` : '',
    asset.lineage.promptVersionId ? t('studio.assets.lineagePromptVersion') : '',
    asset.lineage.jobId ? t('studio.assets.lineageJob') : '',
    asset.origin === 'trim'
      ? t('studio.assets.lineageTrimmed', { id: asset.lineage.parentAssetId || '—' })
      : '',
    asset.origin === 'frame'
      ? t('studio.assets.lineageFrame', { id: asset.lineage.sourceAssetId || '—' })
      : '',
  ]
  return bits.filter(Boolean).join(' · ')
}

function checkOf(asset: Asset) {
  return project.value ? assetDurationCheck(project.value, asset) : null
}

function mismatchText(asset: Asset): string {
  const check = checkOf(asset)
  if (!check || !check.mismatch) return ''
  return t('studio.assets.mismatch', { delta: signedSeconds(check.deltaSec) })
}

function verdictClass(asset: Asset): string {
  const code = asset.review?.verdict?.code || ''
  if (code === 'PASS') return 'is-ok'
  if (code === 'RETRY' || code === 'FAIL') return 'is-bad'
  return 'is-warn'
}

async function startReview(asset: Asset) {
  busy.value = `review:${asset.id}`
  try {
    await store.runReview(asset.id)
  } finally {
    busy.value = ''
  }
}

async function dispose(asset: Asset, action: 'accept' | 'crop' | 'rerun') {
  const check = checkOf(asset)
  busy.value = `dispose:${asset.id}`
  try {
    await store.disposeAsset(asset.id, action, check?.specSec)
  } finally {
    busy.value = ''
  }
}

async function frameFrom(asset: Asset) {
  busy.value = `frame:${asset.id}`
  try {
    await store.extractFrame(asset.id, store.selectedShotId, 'end')
  } finally {
    busy.value = ''
  }
}

async function openInDesign() {
  const asset = store.selectedAsset
  if (!project.value || !asset) return
  designLinkError.value = ''
  try {
    await router.push({ name: 'design', query: { project: project.value.id, asset: asset.id } })
  } catch (error) {
    console.error('[studio-assets] Design navigation failed', error)
    designLinkError.value = t('studio.assets.designLinkFailed', {
      error: error instanceof Error ? error.message : String(error),
    })
  }
}

function reportUrl(asset: Asset, file?: string): string {
  if (!project.value || !asset.review?.runDir || !file) return ''
  return reviewFileUrl(project.value.id, asset.id, asset.review.runDir, file)
}

const selectedCheck = computed(() => (store.selectedAsset ? checkOf(store.selectedAsset) : null))

/* ---- 选片：谁是这个镜“算数”的成片（studio 侧持久字段） ---- */
function shotFor(asset: Asset) {
  return project.value?.shots.find(item => item.id === asset.lineage.shotId) || null
}

function isSelectedClip(asset: Asset): boolean {
  const shot = shotFor(asset)
  return !!shot && shot.selectedClipAssetId === asset.id
}

function canSelectClip(asset: Asset | null | undefined): boolean {
  return !!asset && asset.kind === 'video' && !!shotFor(asset)
}

async function toggleClip(asset: Asset) {
  const shot = shotFor(asset)
  if (!shot) return
  busy.value = `clip:${asset.id}`
  try {
    await store.selectClip(shot.id, isSelectedClip(asset) ? null : asset.id)
  } finally {
    busy.value = ''
  }
}
const selectedDisposition = computed(() => store.selectedAsset?.disposition || null)
const selectedTargetShot = computed(() =>
  project.value?.shots.find(item => item.id === store.selectedShotId) || null,
)
const review = computed(() => store.selectedAsset?.review || null)
const cameraLine = computed(() => {
  const camera = review.value?.camera
  if (!camera) return ''
  const shots = (camera.shots || []).map(
    shot =>
      `${shot.shotId}: ${shot.class || '?'}${shot.trusted ? '' : t('studio.assets.untrustedCamera')}`,
  )
  const cutLine = camera.cutCount
    ? t('studio.assets.cutsDetected', { count: camera.cutCount })
    : t('studio.assets.noHardCuts')
  return `${cutLine} · ${shots.join(' | ')}`
})

withDefaults(
  defineProps<{
    /** 窄屏下允许把整个资产库收成一条，给画布让出高度。 */
    collapsible?: boolean
    collapsed?: boolean
  }>(),
  { collapsible: false, collapsed: false },
)
defineEmits<{ toggle: [] }>()
</script>

<template>
  <section class="assets" :class="{ 'is-collapsed': collapsed }" data-testid="studio-assets">
    <header class="assets__head">
      <h2 class="assets__title">{{ t('studio.assets.title') }}</h2>
      <input
        v-if="!collapsed"
        v-model="query"
        type="search"
        class="assets__search"
        :placeholder="t('studio.assets.searchPlaceholder')"
        :aria-label="t('studio.assets.searchPlaceholder')"
        data-testid="studio-asset-search"
      />
      <span class="assets__count">{{ items.length }}</span>
      <button
        v-if="collapsible"
        class="assets__toggle"
        type="button"
        :aria-expanded="!collapsed"
        :aria-label="collapsed ? t('studio.assets.expand') : t('studio.assets.collapse')"
        :title="collapsed ? t('studio.assets.expand') : t('studio.assets.collapse')"
        data-testid="studio-assets-toggle"
        @click="$emit('toggle')"
      >
        <Icon :name="collapsed ? 'expand' : 'collapse'" :size="14" />
      </button>
    </header>

    <div class="assets__body">
      <div
        v-if="!items.length"
        class="assets__empty"
        :class="`is-${emptyKind}`"
        :role="emptyKind === 'failed' ? 'alert' : 'status'"
        data-testid="studio-assets-empty"
      >
        <p class="assets__empty-text">{{ emptyText }}</p>
        <button
          v-if="emptyKind === 'empty'"
          class="mini"
          type="button"
          :disabled="seeding"
          data-testid="studio-assets-load-case"
          @click="seedCase"
        >
          {{ t('studio.view.loadCase') }}
        </button>
      </div>
      <article
        v-for="item in items"
        :key="item.asset.id"
        class="asset"
        :class="{ 'is-active': item.asset.id === store.selectedAssetId }"
        role="button"
        tabindex="0"
        :aria-pressed="item.asset.id === store.selectedAssetId"
        :aria-label="item.asset.name"
        data-testid="studio-asset-card"
        @click="store.selectedAssetId = item.asset.id"
        @keydown.enter.prevent="store.selectedAssetId = item.asset.id"
        @keydown.space.prevent="store.selectedAssetId = item.asset.id"
      >
        <div class="asset__thumb">
          <video
            v-if="item.asset.kind === 'video'"
            :src="assetUrl(project!.id, item.asset.id)"
            :poster="posterFor(item.asset) || undefined"
            muted
            preload="none"
          />
          <span v-if="item.asset.kind === 'video'" class="asset__play">▶</span>
          <img
            v-else-if="item.asset.kind === 'image'"
            :src="assetUrl(project!.id, item.asset.id)"
            alt=""
            loading="lazy"
            decoding="async"
          />
          <span v-else class="asset__kind">{{ item.asset.kind }}</span>
          <span
            v-if="item.asset.review?.verdict?.code"
            class="asset__verdict"
            :class="verdictClass(item.asset)"
            data-testid="studio-asset-verdict"
          >
            {{ item.asset.review.verdict.code }}
          </span>
          <span
            v-if="isSelectedClip(item.asset)"
            class="asset__clip"
            data-testid="studio-asset-clip-badge"
          >
            {{ t('studio.assets.clipBadge') }}
          </span>
        </div>
        <div class="asset__meta">
          <span class="asset__name">{{ item.asset.name }}</span>
          <span class="asset__sub">
            {{ formatBytes(item.asset.bytes) }}
            <template v-if="item.asset.durationSec"> · {{ item.asset.durationSec }}s</template>
            <template v-if="lineageText(item.asset.id)"> · {{ lineageText(item.asset.id) }}</template>
          </span>
          <span v-if="mismatchText(item.asset)" class="asset__mismatch">
            {{ mismatchText(item.asset) }}
          </span>
          <span v-if="item.asset.disposition" class="asset__disp">
            {{ t('studio.assets.disposition', { action: item.asset.disposition.action }) }}
            <template v-if="item.asset.disposition.targetSec">
              → {{ t('studio.assets.toSec', { seconds: item.asset.disposition.targetSec }) }}
            </template>
          </span>
          <span v-if="item.matchedFields.length" class="asset__hit">
            {{ t('studio.assets.matched', {
              fields: item.matchedFields.join(' / '),
              score: item.score,
            }) }}
          </span>
        </div>
      </article>
    </div>

    <footer v-if="store.selectedAsset" class="assets__detail">
      <div class="detail__head">
        <p class="detail__line">
          <strong>{{ store.selectedAsset.name }}</strong>
          · sha256 {{ store.selectedAsset.sha256.slice(0, 12) }}…
          <template v-if="store.selectedAsset.review?.toolVersion">
            · {{ t('studio.assets.reviewTool', { version: store.selectedAsset.review.toolVersion }) }}
          </template>
          <template v-if="store.selectedAsset.review?.specMode">
            · spec {{ store.selectedAsset.review.specMode }}
          </template>
        </p>
        <p class="detail__line">
          {{ t('studio.assets.detailLineage', {
            shot: project?.shots.find(s => s.id === store.selectedAsset?.lineage.shotId)?.title || '—',
            job: store.selectedAsset.lineage.jobId || '—',
            prompt: store.selectedAsset.lineage.promptVersionId || '—',
            firstFrame: store.selectedAsset.lineage.firstFrameAssetId || '—',
          }) }}
        </p>
      </div>

      <div v-if="canSelectClip(store.selectedAsset)" class="detail__actions detail__actions--clip">
        <button
          class="mini"
          type="button"
          :disabled="!!busy"
          :title="t('studio.assets.clipHint')"
          data-testid="studio-clip-toggle"
          @click="toggleClip(store.selectedAsset!)"
        >
          {{ isSelectedClip(store.selectedAsset!) ? t('studio.assets.clearClip') : t('studio.assets.setClip') }}
        </button>
      </div>

      <div
        v-if="selectedCheck && selectedCheck.mismatch"
        class="detail__mismatch"
        data-testid="studio-disposition"
      >
        <span class="detail__warn">
          {{ t('studio.assets.durationMismatch', {
            spec: selectedCheck.specSec,
            actual: selectedCheck.actualSec,
            delta: signedSeconds(selectedCheck.deltaSec),
          }) }}
        </span>
        <div v-if="!selectedDisposition" class="detail__actions">
          <button
            class="mini"
            type="button"
            :disabled="!!busy"
            data-testid="studio-dispose-crop"
            @click="dispose(store.selectedAsset!, 'crop')"
          >
            {{ t('studio.assets.cropTo', { seconds: selectedCheck.specSec }) }}
          </button>
          <button
            class="mini"
            type="button"
            :disabled="!!busy"
            data-testid="studio-dispose-accept"
            @click="dispose(store.selectedAsset!, 'accept')"
          >
            {{ t('studio.assets.acceptFull') }}
          </button>
          <button
            class="mini"
            type="button"
            :disabled="!!busy"
            data-testid="studio-dispose-rerun"
            @click="dispose(store.selectedAsset!, 'rerun')"
          >
            {{ t('studio.assets.rerun') }}
          </button>
        </div>
        <span v-else class="detail__disp">
          {{ t('studio.assets.disposed', { action: selectedDisposition.action }) }}
          <template v-if="selectedDisposition.targetSec">
            → {{ t('studio.assets.toSec', { seconds: selectedDisposition.targetSec }) }}
          </template>
          <template v-if="selectedDisposition.derivedAssetId">
            {{ t('studio.assets.disposedDerived', { id: selectedDisposition.derivedAssetId }) }}
          </template>
        </span>
      </div>

      <div v-if="review" class="detail__review">
        <p class="detail__line">
          <span>{{ t('studio.assets.reviewLabel') }}</span>
          <strong :class="verdictClass(store.selectedAsset!)">
            {{ review.verdict?.code || review.status }}
          </strong>
          <template v-if="review.status === 'running'">
            · {{ t('studio.assets.reviewRunning') }}
          </template>
          <template v-if="review.evidenceLine"> · {{ review.evidenceLine }}</template>
        </p>
        <p v-if="review.verdict?.reason" class="detail__line">{{ review.verdict.reason }}</p>
        <p v-if="cameraLine" class="detail__line">{{ cameraLine }}</p>
        <p v-if="review.unverified?.length" class="detail__line">
          UNVERIFIED: {{ review.unverified.slice(0, 6).join(', ') }}
          <template v-if="review.unverified.length > 6">…</template>
        </p>
        <div class="detail__actions">
          <a
            v-if="review.artifacts?.reportMd"
            class="mini"
            :href="reportUrl(store.selectedAsset!, review.artifacts.reportMd)"
            target="_blank"
            rel="noreferrer"
          >
            {{ t('studio.assets.reviewReport') }}
          </a>
          <a
            v-if="review.artifacts?.contactSheet"
            class="mini"
            :href="reportUrl(store.selectedAsset!, review.artifacts.contactSheet)"
            target="_blank"
            rel="noreferrer"
          >
            {{ t('studio.assets.evidenceFrames') }}
          </a>
        </div>
      </div>

      <div class="detail__actions">
        <button
          class="mini"
          type="button"
          :disabled="!!busy || review?.status === 'running'"
          @click="startReview(store.selectedAsset!)"
        >
          {{ review?.status === 'succeeded' ? t('studio.assets.reviewAgain') : t('studio.assets.reviewStart') }}
        </button>
        <button
          v-if="store.selectedAsset.kind === 'video'"
          class="mini"
          type="button"
          :disabled="!!busy || !selectedTargetShot"
          @click="frameFrom(store.selectedAsset!)"
        >
          {{ t('studio.assets.lastFrameToFirst', {
            shot: selectedTargetShot ? `S${selectedTargetShot.index}` : t('studio.assets.currentShot'),
          }) }}
        </button>
        <button
          class="mini"
          type="button"
          data-testid="studio-open-in-design"
          @click="openInDesign"
        >
          {{ t('studio.assets.openInDesign') }}
        </button>
        <button
          class="mini"
          type="button"
          @click="store.addNodeToCanvas('asset', store.selectedAsset!.id, 320, 60)"
        >
          {{ t('studio.assets.addToCanvas') }}
        </button>
      </div>
      <p v-if="designLinkError" class="detail__error" role="alert" data-testid="studio-design-link-error">
        {{ designLinkError }}
      </p>
    </footer>
  </section>
</template>

<style scoped>
.assets {
  display: flex;
  flex-direction: column;
  min-height: 0;
  border: 1px solid var(--border);
  border-radius: var(--radius-lg);
  background: var(--bg-surface);
  overflow: hidden;
}
.assets__head {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  padding: var(--sp-2) var(--sp-3);
  border-bottom: 1px solid var(--border);
}
.assets__title {
  margin: 0;
  font-size: 12px;
  letter-spacing: 0.04em;
  white-space: nowrap;
}
.assets__search {
  flex: 1;
  min-width: 0;
  background: var(--bg-elevated);
  border: 1px solid var(--border);
  border-radius: var(--radius-pill);
  color: var(--text);
  font-size: 11px;
  padding: var(--sp-1) var(--sp-3);
}
.assets__count {
  font-size: 11px;
  color: var(--text-dim);
  font-variant-numeric: tabular-nums;
}
.assets__toggle {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 24px;
  height: 24px;
  padding: 0;
  border: 1px solid transparent;
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-muted);
  cursor: pointer;
}
.assets__toggle:hover {
  background: var(--bg-hover);
  color: var(--text);
}
/* 收起时只留标题条：头部边框是多余的，反正下面什么都没有。 */
.assets.is-collapsed .assets__head {
  border-bottom: 0;
}
.assets__body {
  flex: 1;
  min-height: 140px;
  overflow: auto;
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(140px, 1fr));
  /* max-content：行高按卡片自然高度，超出滚动；auto 行在定高容器里会被压缩到看不见名字。 */
  grid-auto-rows: max-content;
  gap: var(--sp-2);
  padding: var(--sp-2);
  align-content: start;
}
.assets:has(.assets__detail) .assets__body {
  min-height: 0;
}
.assets__empty {
  grid-column: 1 / -1;
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: var(--sp-2);
  margin: var(--sp-2);
}
.assets__empty-text {
  margin: 0;
  color: var(--text-dim);
  font-size: 11px;
}
.assets__empty.is-failed .assets__empty-text {
  color: var(--danger);
}
.asset {
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  overflow: hidden;
  background: var(--bg-elevated);
  cursor: pointer;
}
.asset:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: 1px;
}
.asset.is-active {
  border-color: var(--accent);
}
.asset__thumb {
  position: relative;
  aspect-ratio: 16 / 9;
  /* 密集资产条：限高让「缩略图+名字+血缘」在一行内可读，而不是整行被缩略图占满。 */
  max-height: 76px;
  background: color-mix(in srgb, var(--text) 8%, transparent);
  display: grid;
  place-items: center;
}
.asset__thumb video,
.asset__thumb img {
  /* 绝对定位：媒体加载失败时 <video> 会退回 300x150 固有尺寸，把 aspect-ratio 撑破
     （实测视频卡 150px / 图片卡 78px 不一致）。脱离流后盒子高度只由 aspect-ratio 决定。 */
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  object-fit: cover;
}
.asset__kind {
  font-size: 11px;
  color: var(--text-dim);
}
.asset__play {
  position: absolute;
  inset: 0;
  display: grid;
  place-items: center;
  font-size: 13px;
  color: var(--text);
  text-shadow: 0 1px 3px var(--bg);
  pointer-events: none;
}
.asset__verdict {
  position: absolute;
  top: 3px;
  left: 3px;
  padding: 0 var(--sp-1);
  border-radius: var(--radius-sm);
  font-size: 11px;
  letter-spacing: 0.02em;
  background: var(--scrim);
}
.asset__verdict.is-ok { color: var(--ok); }
.asset__verdict.is-warn { color: var(--warn); }
.asset__verdict.is-bad { color: var(--danger); }
.asset__clip {
  position: absolute;
  top: 3px;
  right: 3px;
  padding: 0 var(--sp-1);
  border-radius: var(--radius-sm);
  font-size: 11px;
  letter-spacing: 0.02em;
  background: var(--scrim);
  color: var(--accent);
}
.asset__meta {
  display: flex;
  flex-direction: column;
  gap: 2px;
  padding: var(--sp-1) var(--sp-2);
  /* 固定两行（name+sub）：mismatch/disp 额外行会把整行 grid 行高顶到 160px，
     超出 body 可视高导致首行被裁；详情在 footer 完整呈现，卡片靠 verdict 角标传达告警。 */
  height: 45px;
  overflow: hidden;
}
.asset__name {
  font-size: 11px;
  color: var(--text);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.asset__sub,
.asset__hit {
  font-size: 11px;
  color: var(--text-dim);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.asset__hit {
  color: var(--accent);
}
.asset__mismatch {
  font-size: 11px;
  color: var(--warn);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.asset__disp {
  font-size: 11px;
  color: var(--text-muted);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.assets__detail {
  border-top: 1px solid var(--border);
  padding: var(--sp-2) var(--sp-3);
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  flex: none;
  max-height: 58%;
  overflow: auto;
}
.detail__head {
  display: flex;
  flex-direction: column;
  gap: 2px;
}
.detail__line {
  margin: 0;
  font-size: 11px;
  color: var(--text-muted);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.detail__error {
  margin: 0;
  color: var(--danger);
  font-size: 11px;
  overflow-wrap: anywhere;
}
.detail__mismatch {
  border: 1px solid color-mix(in srgb, var(--warn) 45%, var(--border));
  border-radius: var(--radius-sm);
  padding: 5px 7px;
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
}
.detail__warn {
  font-size: 11px;
  color: var(--warn);
  font-variant-numeric: tabular-nums;
}
.detail__disp {
  font-size: 11px;
  color: var(--text);
}
.detail__review {
  display: flex;
  flex-direction: column;
  gap: 3px;
}
.detail__actions {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
}
/* 选片主按钮 sticky 贴 footer 滚动口底边：默认与滚到底都可见，不被埋进内嵌滚动条。 */
.detail__actions--clip {
  position: sticky;
  bottom: 0;
  padding-top: var(--sp-1);
  background: var(--bg-surface);
}
.mini {
  padding: 3px 8px;
  font-size: 11px;
  color: var(--text-muted);
  background: var(--bg-elevated);
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  cursor: pointer;
  white-space: nowrap;
  text-decoration: none;
}
.mini:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: 1px;
}
/* 键盘 Tab 到 footer 深处的按钮时，滚动落点避开 sticky 选片条，不被盖住。 */
.assets__detail .mini {
  scroll-margin-bottom: 44px;
}
.mini:hover {
  color: var(--text);
  background: var(--bg-hover);
}
.mini:disabled {
  opacity: 0.5;
  cursor: default;
}
.is-ok { color: var(--ok); }
.is-warn { color: var(--warn); }
.is-bad { color: var(--danger); }
</style>
