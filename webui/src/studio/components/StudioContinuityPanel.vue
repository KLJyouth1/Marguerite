<script setup lang="ts">
/**
 * Continuity / sound panel: read-only projection of the project contract.
 *
 * The backend `validate_project` is the gate; this panel never claims a shot is
 * valid on its own. It shows only fields that exist in the project JSON, plus
 * local hints for missing required fields so the director can fix them before
 * pressing generate.
 */
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { useStudioStore } from '../store'
import { reviewFileUrl, type AudioTrack, type AudioStem } from '../model'

const { t } = useI18n()
const store = useStudioStore()
const project = computed(() => store.project)
const shot = computed(() => store.selectedShot)
const status = computed(() => project.value?.continuityStatus || 'legacy')
const counts = computed(() => {
  const block = project.value?.continuity
  return {
    characters: block?.characters?.length || 0,
    props: block?.props?.length || 0,
    locations: block?.locations?.length || 0,
  }
})

const TRACKS: { key: AudioTrack; label: string }[] = [
  { key: 'ambience', label: 'studio.continuityPanel.trackAmbience' },
  { key: 'dialogue', label: 'studio.continuityPanel.trackDialogue' },
  { key: 'music', label: 'studio.continuityPanel.trackMusic' },
  { key: 'sfx', label: 'studio.continuityPanel.trackSfx' },
]

function displayValue(value: unknown): string {
  if (value == null) return '—'
  if (typeof value === 'string') return value
  if (Array.isArray(value)) return value.length ? value.map(item => displayValue(item)).join(' + ') : '—'
  if (typeof value === 'object') return JSON.stringify(value)
  return String(value)
}

function locationName(id?: string): string {
  if (!id) return '—'
  return project.value?.continuity?.locations?.find(item => item.id === id)?.name || id
}

function stemsFor(track: AudioTrack): AudioStem[] {
  return (shot.value?.audioStems || []).filter(stem => stem.track === track)
}

const selectedClip = computed(() => {
  const id = shot.value?.selectedClipAssetId
  return id ? project.value?.assets?.find(asset => asset.id === id) || null : null
})
const reviewStatus = computed(() => selectedClip.value?.review?.status || '—')
const reviewVerdict = computed(() => selectedClip.value?.review?.verdict?.code || '')
const reviewUrl = computed(() => {
  const review = selectedClip.value?.review
  const projectId = project.value?.id
  const assetId = selectedClip.value?.id
  if (!review?.runDir || !projectId || !assetId) return ''
  return reviewFileUrl(projectId, assetId, review.runDir, review.artifacts?.reportMd || 'report.md')
})

function stemText(stem: AudioStem): string {
  const label = stem.status === 'ready'
    ? t('studio.continuityPanel.ready')
    : t('studio.continuityPanel.planned')
  if (!stem.assetId) return label
  const asset = project.value?.assets?.find(item => item.id === stem.assetId)
  return `${label} · ${asset?.name || stem.assetId}`
}

const issues = computed<string[]>(() => {
  const value = shot.value
  if (!value) return []
  const out: string[] = []
  if (!value.locationId) out.push('locationId')
  if (!value.firstFrameMode) out.push('firstFrameMode')
  if ((value.index || 1) > 1 && !value.transitionIn) out.push('transitionIn')
  for (const track of TRACKS) {
    const planned = value.audioPlan?.[track.key]
    if (planned != null && planned !== 'none' && !stemsFor(track.key).length) {
      out.push(`audioPlan.${track.key}`)
    }
    for (const stem of stemsFor(track.key)) {
      if (stem.status === 'ready' && !stem.assetId) out.push(`audioStems.${stem.id}.assetId`)
    }
  }
  return out
})
</script>

<template>
  <section class="continuity" data-testid="studio-continuity">
    <header class="continuity__head">
      <h2 class="continuity__title">{{ t('studio.continuityPanel.title') }}</h2>
      <span class="continuity__badge" :class="`is-${status}`">
        {{ status === 'declared' ? t('studio.continuityPanel.declared') : status }}
      </span>
    </header>

    <p v-if="status === 'legacy'" class="continuity__legacy">
      {{ t('studio.continuityPanel.legacy') }}
    </p>
    <template v-else>
      <div class="continuity__counts">
        <span>{{ t('studio.continuityPanel.characters') }} {{ counts.characters }}</span>
        <span>{{ t('studio.continuityPanel.props') }} {{ counts.props }}</span>
        <span>{{ t('studio.continuityPanel.locations') }} {{ counts.locations }}</span>
      </div>

      <p v-if="!shot" class="continuity__empty">{{ t('studio.continuityPanel.noShot') }}</p>
      <template v-else>
        <dl class="continuity__rows">
          <div>
            <dt>{{ t('studio.continuityPanel.location') }}</dt>
            <dd>{{ locationName(shot.locationId) }}</dd>
          </div>
          <div>
            <dt>{{ t('studio.continuityPanel.transition') }}</dt>
            <dd>{{ shot.transitionIn?.type || '—' }}</dd>
          </div>
          <div>
            <dt>{{ t('studio.continuityPanel.firstFrame') }}</dt>
            <dd>{{ shot.firstFrameMode || '—' }}<span v-if="shot.firstFrameAssetId"> · {{ shot.firstFrameAssetId }}</span></dd>
          </div>
          <div>
            <dt>{{ t('studio.continuityPanel.review') }}</dt>
            <dd>
              {{ reviewStatus }}<span v-if="reviewVerdict"> · {{ reviewVerdict }}</span>
              <a v-if="reviewUrl" :href="reviewUrl" target="_blank" rel="noopener">
                {{ t('studio.continuityPanel.report') }}
              </a>
            </dd>
          </div>
        </dl>

        <h3 class="continuity__sub">{{ t('studio.continuityPanel.audio') }}</h3>
        <ul class="continuity__audio">
          <li v-for="track in TRACKS" :key="track.key">
            <span class="continuity__track">{{ t(track.label) }}</span>
            <span class="continuity__plan">{{ displayValue(shot.audioPlan?.[track.key]) }}</span>
            <span v-for="stem in stemsFor(track.key)" :key="stem.id" class="continuity__stem">
              {{ stemText(stem) }}
            </span>
          </li>
        </ul>

        <h3 class="continuity__sub">{{ t('studio.continuityPanel.issues') }}</h3>
        <ul v-if="issues.length" class="continuity__issues">
          <li v-for="issue in issues" :key="issue"><code>{{ issue }}</code></li>
        </ul>
        <p v-else class="continuity__ok">{{ t('studio.continuityPanel.noIssues') }}</p>
        <p class="continuity__gate">{{ t('studio.continuityPanel.serverGate') }}</p>
      </template>
    </template>
  </section>
</template>

<style scoped>
.continuity {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  padding: var(--sp-3);
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-elevated);
  font-size: 11px;
}
.continuity__head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--sp-2);
}
.continuity__title {
  margin: 0;
  font-size: 12px;
  font-weight: 600;
}
.continuity__badge {
  border: 1px solid var(--border);
  border-radius: 999px;
  padding: 1px 7px;
  color: var(--text-dim);
  font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
  font-size: 11px;
}
.continuity__badge.is-declared {
  border-color: color-mix(in srgb, var(--ok) 45%, var(--border));
  color: var(--ok);
}
.continuity__legacy,
.continuity__empty,
.continuity__gate,
.continuity__ok {
  margin: 0;
  color: var(--text-dim);
  line-height: 1.55;
}
.continuity__counts {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-1) var(--sp-3);
  color: var(--text-dim);
}
.continuity__rows {
  display: grid;
  gap: 3px;
  margin: 0;
}
.continuity__rows > div {
  display: grid;
  grid-template-columns: 68px 1fr;
  gap: var(--sp-2);
}
.continuity__rows dt {
  color: var(--text-dim);
}
.continuity__rows dd {
  margin: 0;
  overflow-wrap: anywhere;
}
.continuity__sub {
  margin: 2px 0 0;
  font-size: 11px;
  font-weight: 600;
}
.continuity__audio,
.continuity__issues {
  display: grid;
  gap: 3px;
  margin: 0;
  padding: 0;
  list-style: none;
}
.continuity__audio li {
  display: flex;
  flex-wrap: wrap;
  gap: 3px 6px;
  padding-bottom: 3px;
  border-bottom: 1px dashed var(--border);
}
.continuity__track {
  min-width: 40px;
  color: var(--text-dim);
}
.continuity__plan,
.continuity__stem {
  overflow-wrap: anywhere;
}
.continuity__stem {
  color: var(--ok);
}
.continuity__issues code {
  color: var(--warn);
  font-size: 11px;
}
</style>
