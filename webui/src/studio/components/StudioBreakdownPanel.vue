<script setup lang="ts">
/**
 * 拉片（shot breakdown）：把项目里的镜头按 S1→Sn 的顺序摊成一张可读的
 * 解构表。它不生成新数据，只把已有 truth（storyboard / stage / quality /
 * selected asset）从画布节点里抽出来，方便导演在同一个制片台里看节奏、
 * 景别、焦段、运镜、台词和质检缺口。
 *
 * 输入：当前打开项目的 shots（含 spec 原生 storyboard 与 stage 参数）。
 * 输出：逐镜行；点击行选中镜头，点击「定位」打开右侧参数面板。
 */
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import { assetUrl } from '../model'
import type { Asset, Shot } from '../model'
import { useStudioStore } from '../store'

const emit = defineEmits<{
  (event: 'inspect', payload: { shotId: string }): void
}>()

const { t } = useI18n()
const store = useStudioStore()

const moveLabels: Record<string, string> = {
  static: 'studio.stage.optStatic',
  push_in: 'studio.stage.optPushIn',
  pull_out: 'studio.stage.optPullOut',
  pan: 'studio.stage.optPan',
  tilt: 'studio.stage.optTilt',
  orbit: 'studio.stage.optOrbit',
  handheld: 'studio.stage.optHandheld',
}

function imageFor(shot: Shot, assets: Asset[]): Asset | null {
  const first = assets.find(asset => asset.id === shot.firstFrameAssetId)
  if (first) return first
  const still = assets.find(
    asset => asset.kind === 'image' && asset.lineage?.shotId === shot.id,
  )
  if (still) return still
  return assets.find(asset => asset.id === shot.selectedClipAssetId) || null
}

const rows = computed(() => {
  const project = store.project
  if (!project) return []
  return [...project.shots]
    .sort((a, b) => a.index - b.index)
    .map((shot) => {
      const storyboard = shot.storyboard || {}
      const checks = Object.values(shot.quality?.checks || {})
      const passed = checks.filter(check => check.status === 'pass').length
      const failed = checks.filter(check => check.status === 'fail').length
      const image = imageFor(shot, project.assets)
      const size = [storyboard.shot_size, storyboard.angle].filter(Boolean).join(' · ')
      const lens = storyboard.lens_mm_ff
        ? `${storyboard.lens_mm_ff}mm`
        : `${shot.stage?.focalLengthMm ?? '—'}mm`
      const moveKey = moveLabels[shot.stage?.cameraMove] || ''
      const move = moveKey ? t(moveKey) : (storyboard.camera_move || '—')
      return {
        shot,
        image: image ? assetUrl(project.id, image.id) : '',
        size: size || '—',
        lens,
        move,
        // 与画布节点、成片条、提示词同一口径：参数面板改的是 stage.durationSec，
        // shot.durationSec 只是建镜时的初值，不能抢先，否则同一镜头两处时长对不上。
        // 两处都没有时回到零值；用 Number() 表达 0，避免在视图层散落 magic number。
        duration: shot.stage?.durationSec || shot.durationSec || Number(),
        checked: passed + failed,
        passed,
        failed,
        total: checks.length,
      }
    })
})

function focusRow(shotId: string) {
  store.selectedShotId = shotId
  emit('inspect', { shotId })
}
</script>

<template>
  <div class="breakdown" data-testid="studio-breakdown">
    <p class="breakdown__hint">{{ t('studio.view.breakdownHint') }}</p>
    <p v-if="!rows.length" class="breakdown__empty">{{ t('studio.view.breakdownEmpty') }}</p>
    <div v-else class="breakdown__scroll">
      <table class="breakdown__table">
        <thead>
          <tr>
            <th scope="col">{{ t('studio.view.breakdownShot') }}</th>
            <th scope="col">{{ t('studio.view.breakdownDuration') }}</th>
            <th scope="col">{{ t('studio.view.breakdownSize') }}</th>
            <th scope="col">{{ t('studio.view.breakdownLens') }}</th>
            <th scope="col">{{ t('studio.view.breakdownMove') }}</th>
            <th scope="col">{{ t('studio.view.breakdownAction') }}</th>
            <th scope="col">{{ t('studio.view.breakdownDialogue') }}</th>
            <th scope="col">{{ t('studio.view.breakdownStatus') }}</th>
          </tr>
        </thead>
        <tbody>
          <tr
            v-for="row in rows"
            :key="row.shot.id"
            class="breakdown__row"
            :class="{ 'is-selected': store.selectedShotId === row.shot.id }"
            @click="store.selectedShotId = row.shot.id"
          >
            <th scope="row">
              <span class="breakdown__shot">
                <span class="breakdown__index">S{{ row.shot.index }}</span>
                <span v-if="row.image" class="breakdown__thumb">
                  <img :src="row.image" alt="" loading="lazy" />
                </span>
                <span class="breakdown__title">{{ row.shot.title || t('studio.canvas.shotFallback') }}</span>
              </span>
            </th>
            <td class="breakdown__num">{{ row.duration }}s</td>
            <td>{{ row.size }}</td>
            <td class="breakdown__num">{{ row.lens }}</td>
            <td>{{ row.move }}</td>
            <td class="breakdown__text">{{ row.shot.action || '—' }}</td>
            <td class="breakdown__text">{{ row.shot.dialogue || '—' }}</td>
            <td>
              <span class="breakdown__status" :class="{ 'is-fail': row.failed > 0, 'is-pass': row.total > 0 && row.failed === 0 }">
                {{ row.total ? t('studio.quality.checked', { checked: row.checked, total: row.total }) : t('studio.quality.unchecked') }}
              </span>
              <button
                class="breakdown__jump"
                type="button"
                :aria-label="t('studio.view.breakdownJump')"
                :title="t('studio.view.breakdownJump')"
                @click.stop="focusRow(row.shot.id)"
              >
                <Icon name="settings" :size="13" />
              </button>
            </td>
          </tr>
        </tbody>
      </table>
    </div>
  </div>
</template>

<style scoped>
.breakdown {
  display: flex;
  flex-direction: column;
  min-height: 0;
  height: 100%;
  gap: var(--sp-1);
}
.breakdown__hint {
  margin: 0;
  padding: 0 var(--sp-3);
  color: var(--text-dim);
  font-size: var(--fs-2xs);
}
.breakdown__empty {
  margin: 0;
  padding: var(--sp-5) var(--sp-3);
  color: var(--text-muted);
  font-size: var(--fs-sm);
}
.breakdown__scroll {
  flex: 1;
  min-height: 0;
  overflow: auto;
  border-top: 1px solid var(--hairline);
}
.breakdown__table {
  width: 100%;
  border-collapse: collapse;
  table-layout: fixed;
  font-size: var(--fs-xs);
}
.breakdown__table th,
.breakdown__table td {
  padding: var(--sp-2) var(--sp-3);
  border-bottom: 1px solid var(--hairline);
  text-align: left;
  vertical-align: top;
}
.breakdown__table thead th {
  position: sticky;
  top: 0;
  z-index: 1;
  background: color-mix(in srgb, var(--bg-elevated) 92%, transparent);
  backdrop-filter: blur(10px);
  color: var(--text-dim);
  font-size: var(--fs-2xs);
  font-weight: 600;
  letter-spacing: 0.03em;
}
.breakdown__table thead th:nth-child(1) { width: 17%; }
.breakdown__table thead th:nth-child(2) { width: 6%; }
.breakdown__table thead th:nth-child(3) { width: 12%; }
.breakdown__table thead th:nth-child(4) { width: 6%; }
.breakdown__table thead th:nth-child(5) { width: 7%; }
.breakdown__table thead th:nth-child(6) { width: 26%; }
.breakdown__table thead th:nth-child(7) { width: 18%; }
.breakdown__table thead th:nth-child(8) { width: 8%; }
.breakdown__row {
  cursor: pointer;
  transition: background var(--dur-fast) var(--ease-standard);
}
.breakdown__row:hover {
  background: color-mix(in srgb, var(--accent) 5%, transparent);
}
.breakdown__row.is-selected {
  background: color-mix(in srgb, var(--accent) 10%, transparent);
  box-shadow: inset 2px 0 0 var(--accent);
}
.breakdown__shot {
  display: flex;
  align-items: center;
  gap: 7px;
  min-width: 0;
}
.breakdown__index {
  flex: 0 0 auto;
  color: var(--accent);
  font-variant-numeric: tabular-nums;
  font-weight: 700;
}
.breakdown__thumb {
  flex: 0 0 44px;
  width: 44px;
  height: 26px;
  overflow: hidden;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: var(--bg-elevated);
}
.breakdown__thumb img {
  width: 100%;
  height: 100%;
  object-fit: cover;
}
.breakdown__title {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-weight: 600;
}
.breakdown__num {
  color: var(--text-muted);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}
.breakdown__text {
  color: var(--text-muted);
  white-space: normal;
  overflow-wrap: anywhere;
  line-height: 1.55;
  display: -webkit-box;
  -webkit-line-clamp: 2;
  -webkit-box-orient: vertical;
  overflow: hidden;
}
.breakdown__status {
  display: inline-flex;
  align-items: center;
  gap: 3px;
  padding: 2px 7px;
  border: 1px solid var(--border);
  border-radius: var(--radius-pill);
  color: var(--text-dim);
  white-space: nowrap;
  font-variant-numeric: tabular-nums;
}
.breakdown__status.is-fail {
  border-color: color-mix(in srgb, var(--danger) 55%, var(--border));
  color: var(--danger);
}
.breakdown__status.is-pass {
  border-color: color-mix(in srgb, var(--ok) 55%, var(--border));
  color: var(--ok);
}
.breakdown__jump {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 24px;
  height: 24px;
  margin-left: 2px;
  border: 1px solid var(--border);
  border-radius: var(--radius-pill);
  background: transparent;
  color: var(--text-muted);
  cursor: pointer;
}
.breakdown__jump:hover {
  color: var(--accent);
  border-color: var(--accent);
}
@media (max-width: 1100px) {
  .breakdown__table { min-width: 920px; }
}
</style>