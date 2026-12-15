<script setup lang="ts">
/**
 * 首尾帧 / 参考图面板（工单 #38 / 审计缺口 §2·§3·§1，前端面）。
 *
 * 真实动作（都走后端既有端点）：
 * - 首帧：store.wireFirstFrame（图直接指定 / 视频抽末帧），store.unlinkFirstFrame 断开。
 * - 接戏：store.extractFrame(clip, shot, 'end') 把某条成片的末帧抽成图片资产，
 *   这正是「上一镜末帧当下一镜首帧」(previous_last) 流程里手工缺的那一步。
 * - 参考图选择：写进 shot.referenceAssetIds，随整份项目落库（后端保留未知镜头字段）。
 *
 * 诚实边界（PendingBadge）：
 * - 多图参考尚未进 provider 请求体（审计 §3：_request_body 只发首帧一张图）；
 *   角色一致性目前仍靠文本锚点 + 首帧。选参考图会喂进提示词，但不会自动变成
 *   provider 的 image 数组——这条明确标注待后端接线。
 * - 尾帧条件生成（首+尾插值）后端没有字段（审计 §2「没有尾帧条件生成」），
 *   此处只提供真实的「抽末帧」，不假装能做首尾帧双条件生成。
 */
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { useStudioStore } from '../store'
import { assetUrl, shotCandidates, type Asset } from '../model'
import PendingBadge from './PendingBadge.vue'

const { t } = useI18n()
const store = useStudioStore()
const shot = computed(() => store.selectedShot)
const project = computed(() => store.project)
const busy = ref('')

const firstFrame = computed<Asset | null>(() => {
  const id = shot.value?.firstFrameAssetId
  if (!id) return null
  return project.value?.assets.find(asset => asset.id === id) || null
})

/** 可选参考图：项目里的图片资产（角色/场景/风格设定图都在其中）。 */
const imageAssets = computed<Asset[]>(() =>
  (project.value?.assets || []).filter(asset => asset.kind === 'image'),
)

const selectedRefs = computed<string[]>(() => shot.value?.referenceAssetIds || [])

/** 末帧抽取的源：优先本镜已选成片，其次第一条候选视频。 */
const sourceClip = computed<Asset | null>(() => {
  const data = project.value
  const current = shot.value
  if (!data || !current) return null
  if (current.selectedClipAssetId) {
    const clip = data.assets.find(asset => asset.id === current.selectedClipAssetId)
    if (clip) return clip
  }
  return shotCandidates(data, current.id)[0] || null
})

function isRef(assetId: string): boolean {
  return selectedRefs.value.includes(assetId)
}

function toggleRef(assetId: string) {
  const current = shot.value
  if (!current) return
  const base = selectedRefs.value
  const next = base.includes(assetId) ? base.filter(id => id !== assetId) : [...base, assetId]
  store.setShotReferences(current.id, next)
}

async function unlinkFirst() {
  const current = shot.value
  if (!current) return
  busy.value = 'unlink'
  try {
    await store.unlinkFirstFrame(current.id)
  } finally {
    busy.value = ''
  }
}

/** 把某张图直接设为本镜首帧。 */
async function useAsFirst(asset: Asset) {
  const current = shot.value
  if (!current) return
  busy.value = `first:${asset.id}`
  try {
    await store.wireFirstFrame(asset.id, current.id)
  } finally {
    busy.value = ''
  }
}

/** 抽「本镜成片末帧」为图片资产：给下一镜做 previous_last 首帧的原料。 */
async function extractLast() {
  const data = project.value
  const current = shot.value
  const clip = sourceClip.value
  if (!data || !current || !clip) return
  busy.value = 'last'
  try {
    await store.extractFrame(clip.id, current.id, 'end')
  } finally {
    busy.value = ''
  }
}
</script>

<template>
  <div v-if="shot" class="refs" data-testid="studio-refs">
    <!-- 首帧 -->
    <section class="refs__block" data-testid="studio-refs-first">
      <h3 class="refs__title">{{ t('studio.refs.firstFrameTitle') }}</h3>
      <div v-if="firstFrame" class="ff">
        <img class="ff__img" :src="assetUrl(project!.id, firstFrame.id)" :alt="t('studio.refs.firstFrameAlt')" loading="lazy" />
        <div class="ff__meta">
          <span class="ff__name">{{ firstFrame.name }}</span>
          <div class="ff__actions">
            <button class="btn btn--ghost btn--sm" type="button" data-testid="studio-refs-unlink" :disabled="busy === 'unlink'" @click="unlinkFirst">
              {{ t('studio.canvas.wireUnlink') }}
            </button>
          </div>
        </div>
      </div>
      <p v-else class="refs__none">{{ t('studio.refs.firstFrameNone') }}</p>

      <div v-if="imageAssets.length" class="refs__picker">
        <span class="refs__picker-title">{{ t('studio.refs.pickFirst') }}</span>
        <div class="refs__thumbs">
          <button
            v-for="asset in imageAssets.slice(0, 12)"
            :key="`f-${asset.id}`"
            class="thumb"
            type="button"
            :class="{ 'is-on': firstFrame?.id === asset.id }"
            :title="asset.name"
            :data-testid="`studio-refs-setfirst-${asset.id}`"
            :disabled="busy === `first:${asset.id}`"
            @click="useAsFirst(asset)"
          >
            <img :src="assetUrl(project!.id, asset.id)" :alt="asset.name" loading="lazy" />
          </button>
        </div>
      </div>
      <p v-else class="refs__none">{{ t('studio.refs.noImages') }}</p>
    </section>

    <!-- 尾帧 / 接戏 -->
    <section class="refs__block" data-testid="studio-refs-last">
      <h3 class="refs__title">{{ t('studio.refs.lastFrameTitle') }}</h3>
      <p class="refs__mode">
        {{ t('studio.refs.firstFrameMode') }}: <code>{{ shot.firstFrameMode || 'none' }}</code>
      </p>
      <button
        class="btn btn--ghost btn--sm"
        type="button"
        data-testid="studio-refs-extract-last"
        :disabled="!sourceClip || busy === 'last'"
        @click="extractLast"
      >
        {{ t('studio.refs.extractLast') }}
      </button>
      <p v-if="!sourceClip" class="refs__none">{{ t('studio.refs.noClipToExtract') }}</p>
      <PendingBadge :reason="t('studio.refs.lastBoundary')" />
    </section>

    <!-- 参考图 -->
    <section class="refs__block" data-testid="studio-refs-references">
      <h3 class="refs__title">
        {{ t('studio.refs.refTitle') }}
        <span class="refs__count">{{ t('studio.refs.refCount', { count: selectedRefs.length }) }}</span>
      </h3>
      <div v-if="imageAssets.length" class="refs__thumbs">
        <button
          v-for="asset in imageAssets"
          :key="`r-${asset.id}`"
          class="thumb"
          type="button"
          :class="{ 'is-on': isRef(asset.id) }"
          :title="asset.name"
          :data-testid="`studio-refs-ref-${asset.id}`"
          :aria-pressed="isRef(asset.id)"
          @click="toggleRef(asset.id)"
        >
          <img :src="assetUrl(project!.id, asset.id)" :alt="asset.name" loading="lazy" />
          <span v-if="isRef(asset.id)" class="thumb__mark" aria-hidden="true">✓</span>
        </button>
      </div>
      <p v-else class="refs__none">{{ t('studio.refs.noImages') }}</p>
      <PendingBadge :reason="t('studio.refs.refBoundary')" />
    </section>
  </div>
  <p v-else class="refs__none">{{ t('studio.refs.noShot') }}</p>
</template>

<style scoped>
.refs {
  display: flex;
  flex-direction: column;
  gap: var(--sp-3);
  padding: var(--sp-3);
  min-height: 0;
  overflow: auto;
}
.refs__block {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  padding-bottom: var(--sp-3);
  border-bottom: 1px dashed var(--border);
}
.refs__block:last-child {
  border-bottom: none;
  padding-bottom: 0;
}
.refs__title {
  margin: 0;
  font-size: 11px;
  letter-spacing: 0.08em;
  text-transform: uppercase;
  color: var(--text-dim);
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--sp-2);
}
.refs__count {
  font-size: var(--fs-2xs);
  color: var(--text-muted);
  text-transform: none;
  letter-spacing: 0;
}
.ff {
  display: flex;
  gap: var(--sp-2);
  align-items: center;
}
.ff__img {
  width: 128px;
  aspect-ratio: 16 / 9;
  object-fit: cover;
  border-radius: var(--radius-sm);
  background: var(--scrim);
}
.ff__meta {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  min-width: 0;
}
.ff__name {
  font-size: 12px;
  color: var(--text);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.ff__actions {
  display: flex;
  gap: var(--sp-2);
}
.refs__picker {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
}
.refs__picker-title {
  font-size: var(--fs-2xs);
  color: var(--text-dim);
}
.refs__mode {
  margin: 0;
  font-size: 11px;
  color: var(--text-muted);
}
.refs__mode code {
  font-family: ui-monospace, monospace;
  background: var(--bg-elevated);
  padding: 1px 4px;
  border-radius: var(--radius-sm);
}
.refs__thumbs {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
}
.thumb {
  position: relative;
  width: 64px;
  height: 36px;
  padding: 0;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: var(--scrim);
  cursor: pointer;
  overflow: hidden;
}
.thumb img {
  width: 100%;
  height: 100%;
  object-fit: cover;
  display: block;
}
.thumb.is-on {
  border-color: var(--accent);
  box-shadow: 0 0 0 1px color-mix(in srgb, var(--accent) 45%, transparent);
}
.thumb:disabled {
  opacity: 0.6;
  cursor: default;
}
.thumb__mark {
  position: absolute;
  top: 1px;
  right: 3px;
  font-size: 11px;
  color: var(--accent);
  text-shadow: 0 0 2px var(--scrim);
}
.refs__none {
  margin: 0;
  font-size: 11px;
  color: var(--text-dim);
}
</style>
