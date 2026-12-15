<!--
  对话式剪辑面板（聊天内，默认展开，可折叠）。

  · 不新开页面/路由：它就是消息流末尾的一块面板（ChatView 内渲染）；
  · 计划、时间线、版本、渲染证据全部来自后端 `media.edit.state`；
  · 把某一段引用回输入框走 `reference` 事件（ChatView 追加到 composer），
    改法仍由用户在对话里说，面板不冒充「已改」；
  · 回退走 `media.edit.rollback`，后端新建一个版本，版本链保留。
-->
<template>
  <section
    v-if="project && state === 'ready'"
    class="medit"
    data-testid="media-edit-panel"
    :aria-label="t('chat.mediaEdit.title')"
  >
    <div class="medit__head">
      <button
        type="button"
        class="medit__toggle"
        :aria-expanded="expanded"
        :title="t('chat.mediaEdit.toggle')"
        data-testid="media-edit-panel-toggle"
        @click="expanded = !expanded"
      >
        <Icon name="video" :size="13" aria-hidden="true" />
        <span class="medit__title">{{ t('chat.mediaEdit.title') }}</span>
        <span class="medit__version" data-testid="media-edit-current-version">
          {{ t('chat.mediaEdit.version', { n: project.currentVersion }) }}
        </span>
        <span class="medit__meta">
          {{ t('chat.mediaEdit.segmentCount', { n: plan.segments.length }) }}
          · {{ formatDuration(plan.actualDurationS) }}
        </span>
        <Icon :name="expanded ? 'chevronDown' : 'chevronRight'" :size="11" aria-hidden="true" />
      </button>
    </div>

    <div v-if="expanded" class="medit__body">
      <p v-if="rollbackError" class="medit__note medit__note--danger" role="alert">
        {{ t('chat.mediaEdit.rollbackFailed', { error: rollbackError }) }}
      </p>

      <div class="medit__summary">
        <p class="medit__intent">{{ plan.intent }}</p>
        <p class="medit__target" data-testid="media-edit-target-line">
          {{ t('chat.mediaEdit.targetLine', {
            target: formatSeconds(plan.targetDurationS),
            actual: formatSeconds(plan.actualDurationS),
            canvas: `${plan.canvas.width}×${plan.canvas.height}`,
            fps: plan.fps,
          }) }}
        </p>
        <div class="medit__chips">
          <span
            v-for="item in boundaryChips"
            :key="item.key"
            class="medit__chip"
            :class="`medit__chip--${item.tone}`"
            :title="item.reason"
          >{{ item.label }}</span>
        </div>
      </div>

      <section class="medit__section" data-testid="media-edit-timeline">
        <header class="medit__section-head">
          <h4>{{ t('chat.mediaEdit.timelineTitle') }}</h4>
          <span class="medit__hint">{{ t('chat.mediaEdit.timelineHint') }}</span>
        </header>
        <div class="medit__track" role="group" :aria-label="t('chat.mediaEdit.timelineTitle')">
          <button
            v-for="cell in timeline"
            :key="cell.segment.id"
            type="button"
            class="medit__cell"
            :class="[
              `medit__cell--m${cell.segment.materialIndex % 4}`,
              { 'is-selected': selectedId === cell.segment.id },
            ]"
            :style="{ width: `${cell.widthPct}%` }"
            :aria-pressed="selectedId === cell.segment.id ? 'true' : 'false'"
            :title="segmentTitle(cell.segment)"
            :data-segment-id="cell.segment.id"
            @click="selectSegment(cell.segment.id)"
          >
            <span class="medit__cell-order">{{ cell.segment.order }}</span>
            <span class="medit__cell-dur">{{ formatDuration(cell.segment.durationS) }}</span>
          </button>
        </div>
        <div class="medit__axis" aria-hidden="true">
          <span>0:00</span>
          <span>{{ formatSeconds(plan.actualDurationS) }}</span>
        </div>

        <div v-if="selected" class="medit__segment" data-testid="media-edit-selected-segment">
          <div class="medit__segment-head">
            <strong>{{ selected.id }}</strong>
            <span>{{ t('chat.mediaEdit.segmentRef', {
              material: selected.materialIndex + 1,
              from: formatSeconds(selected.timelineStartS),
              to: formatSeconds(selected.timelineEndS),
            }) }}</span>
          </div>
          <p class="medit__segment-line">
            {{ t('chat.mediaEdit.segmentSource', {
              source: shortName(selected.source),
              from: formatSeconds(selected.sourceInS),
              to: formatSeconds(selected.sourceOutS),
              dur: formatDuration(selected.durationS),
            }) }}
          </p>
          <p class="medit__segment-why">{{ selected.rationale }}</p>
          <div class="medit__segment-actions">
            <button
              type="button"
              class="medit__action medit__action--primary"
              data-testid="media-edit-reference-segment"
              @click="referenceSegment"
            >
              {{ t('chat.mediaEdit.referenceSegment') }}
            </button>
          </div>
        </div>
      </section>

      <section class="medit__section" data-testid="media-edit-plan">
        <header class="medit__section-head">
          <h4>{{ t('chat.mediaEdit.planTitle') }}</h4>
          <span class="medit__hint">{{ t('chat.mediaEdit.planHint') }}</span>
        </header>
        <ol class="medit__segments">
          <li v-for="segment in plan.segments" :key="segment.id" class="medit__seg-row">
            <button type="button" class="medit__seg-pick" @click="selectSegment(segment.id)">
              <span class="medit__seg-id">{{ segment.id }}</span>
              <span class="medit__seg-range">{{ formatSeconds(segment.timelineStartS) }}–{{ formatSeconds(segment.timelineEndS) }}</span>
              <span class="medit__seg-dur">{{ formatDuration(segment.durationS) }}</span>
              <span class="medit__seg-source">{{ t('chat.mediaEdit.materialN', { n: segment.materialIndex + 1 }) }}</span>
            </button>
          </li>
        </ol>
      </section>

      <section class="medit__section">
        <header class="medit__section-head">
          <h4>{{ t('chat.mediaEdit.overlayTitle') }}</h4>
        </header>
        <dl class="medit__facts">
          <div>
            <dt>{{ t('chat.mediaEdit.subtitleLabel') }}</dt>
            <dd>{{ subtitleLabel }}</dd>
          </div>
          <div>
            <dt>{{ t('chat.mediaEdit.musicLabel') }}</dt>
            <dd>{{ musicLabel }}</dd>
          </div>
          <div>
            <dt>{{ t('chat.mediaEdit.audioLabel') }}</dt>
            <dd>{{ plan.originalAudio === 'mute' ? t('chat.mediaEdit.audioMute') : t('chat.mediaEdit.audioKeep') }}</dd>
          </div>
        </dl>
        <p class="medit__note">{{ plan.subtitles.note }}</p>
        <p class="medit__note">{{ plan.music.note }}</p>
        <ul v-if="plan.notes.length" class="medit__notes">
          <li v-for="(note, index) in plan.notes" :key="`note-${index}`">{{ note }}</li>
        </ul>
      </section>

      <section v-if="currentVersion" class="medit__section" data-testid="media-edit-render-evidence">
        <header class="medit__section-head">
          <h4>{{ t('chat.mediaEdit.renderEvidence') }}</h4>
          <span class="medit__hint">{{ renderModeLabel }}</span>
        </header>
        <dl class="medit__facts">
          <div>
            <dt>{{ t('chat.mediaEdit.actualRender') }}</dt>
            <dd data-testid="media-edit-render-ms">{{ formatMs(currentVersion.render.totalMs) }}</dd>
          </div>
          <div v-if="currentVersion.render.fullControlMs != null">
            <dt>{{ t('chat.mediaEdit.fullControl') }}</dt>
            <dd data-testid="media-edit-full-control-ms">{{ formatMs(currentVersion.render.fullControlMs) }}</dd>
          </div>
          <div v-if="currentVersion.render.savedMs != null && currentVersion.render.savedMs > 0">
            <dt>{{ t('chat.mediaEdit.saved') }}</dt>
            <dd data-testid="media-edit-saved">
              {{ t('chat.mediaEdit.savedDetail', {
                ms: formatMs(currentVersion.render.savedMs),
                pct: formatPercent(currentVersion.render.savedRatio),
              }) }}
            </dd>
          </div>
          <div>
            <dt>{{ t('chat.mediaEdit.outputDuration') }}</dt>
            <dd>{{ formatSeconds(currentVersion.output.durationS) }}</dd>
          </div>
          <div>
            <dt>{{ t('chat.mediaEdit.outputSize') }}</dt>
            <dd>{{ formatBytes(currentVersion.output.bytes) }}</dd>
          </div>
          <div>
            <dt>{{ t('chat.mediaEdit.sha') }}</dt>
            <dd class="medit__sha" data-testid="media-edit-sha">{{ shortSha(currentVersion.output.sha256) }}</dd>
          </div>
          <div>
            <dt>{{ t('chat.mediaEdit.changedSegments') }}</dt>
            <dd>{{ t('chat.mediaEdit.changedSegmentsValue', {
              changed: currentVersion.changedSegments.length,
              reused: currentVersion.reusedSegments.length,
            }) }}</dd>
          </div>
        </dl>
        <p v-if="currentVersion.render.fullControlError" class="medit__note medit__note--warn">
          {{ t('chat.mediaEdit.fullControlFailed', { error: currentVersion.render.fullControlError }) }}
        </p>
        <div class="medit__segment-actions">
          <button
            type="button"
            class="medit__action medit__action--primary"
            :disabled="!previewArtifact"
            :title="previewArtifact ? previewArtifact.path : t('chat.mediaEdit.noPreview')"
            data-testid="media-edit-preview-output"
            @click="openPreview"
          >
            {{ t('chat.mediaEdit.preview') }}
          </button>
          <span v-if="!previewArtifact" class="medit__hint">{{ t('chat.mediaEdit.noPreview') }}</span>
        </div>
      </section>

      <section class="medit__section" data-testid="media-edit-versions">
        <header class="medit__section-head">
          <h4>{{ t('chat.mediaEdit.versionsTitle') }}</h4>
          <span class="medit__hint">{{ t('chat.mediaEdit.versionsHint') }}</span>
        </header>
        <ul class="medit__versions">
          <li
            v-for="version in project.versions"
            :key="version.version"
            class="medit__version-row"
            :class="{ 'is-current': version.version === project.currentVersion }"
            :data-version="version.version"
          >
            <span class="medit__version-tag">v{{ version.version }}</span>
            <span class="medit__version-action">{{ t(versionActionKey(version.action)) }}</span>
            <time class="medit__version-time">{{ formatTime(version.createdAt) }}</time>
            <span class="medit__version-dur">{{ formatDuration(version.output.durationS) }}</span>
            <span class="medit__version-size">{{ formatBytes(version.output.bytes) }}</span>
            <span class="medit__version-sha" :title="version.output.sha256">{{ shortSha(version.output.sha256) }}</span>
            <button
              v-if="version.version !== project.currentVersion"
              type="button"
              class="medit__action"
              :disabled="rollingBack"
              :data-testid="`media-edit-rollback-${version.version}`"
              @click="rollbackTo(version.version)"
            >
              {{ rollingBack ? t('chat.mediaEdit.rollingBack') : t('chat.mediaEdit.rollback') }}
            </button>
          </li>
        </ul>
      </section>

      <section class="medit__section" data-testid="media-edit-materials">
        <header class="medit__section-head">
          <h4>{{ t('chat.mediaEdit.materialsTitle') }}</h4>
          <span class="medit__hint">{{ t('chat.mediaEdit.materialsHint') }}</span>
        </header>
        <ul class="medit__materials">
          <li v-for="material in project.materials" :key="material.path" class="medit__material">
            <strong>{{ material.name }}</strong>
            <span>{{ formatSeconds(material.durationS) }} · {{ material.width }}×{{ material.height }}</span>
            <span>{{ material.hasAudio
              ? t('chat.mediaEdit.audioPresent', { n: material.audioStreams })
              : t('chat.mediaEdit.audioAbsent') }}</span>
            <span>{{ material.shots.state === 'detected'
              ? t('chat.mediaEdit.shotsDetected', { n: material.shots.cutsS.length })
              : t('chat.mediaEdit.shotsUndetected') }}</span>
            <span class="medit__material-speech">{{ t('chat.mediaEdit.speechUndetected') }}</span>
          </li>
        </ul>
      </section>
    </div>
  </section>
</template>

<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import type { ArtifactPayload } from '@/types/rpc'
import {
  buildTimeline,
  findArtifactByPath,
  formatBytes,
  formatDuration,
  formatMs,
  formatPercent,
  formatSeconds,
  segmentReferenceText,
  shortSha,
  versionActionKey,
  type MediaEditPlan,
  type MediaEditPlanSegment,
} from './model'
import { useMediaEditProject } from './useMediaEditProject'

const props = defineProps<{
  sessionKey: string
  projectPath?: string
  /** 回合结束等信号变化时重载（面板存在才重载，避免空转）。 */
  refreshToken?: string | number
  /** 会话产物索引：预览按钮据此找到真实 artifact，找不到就不假装能预览。 */
  artifacts?: ArtifactPayload[]
}>()

const emit = defineEmits<{
  openArtifact: [artifact: ArtifactPayload]
  reference: [text: string]
}>()

const { t } = useI18n()
const expanded = ref(true)
const selectedId = ref<string | null>(null)

const loader = useMediaEditProject({
  sessionKey: () => props.sessionKey,
  projectPath: () => props.projectPath || '',
})
const {
  project,
  state,
  rollingBack,
  rollbackError,
  currentVersion,
  load,
  reset,
  rollback,
} = loader

/** 空计划只用于模板类型安全：面板在 `project` 为空时整体不渲染。 */
const EMPTY_PLAN: MediaEditPlan = {
  planId: '',
  intent: '',
  targetDurationS: 0,
  actualDurationS: 0,
  canvas: { width: 0, height: 0 },
  fps: 0,
  crf: 0,
  segments: [],
  subtitles: { mode: 'none', path: null, volume: null, looped: null, note: '' },
  music: { mode: 'none', path: null, volume: null, looped: null, note: '' },
  originalAudio: 'keep',
  degradations: [],
  notes: [],
  createdAt: '',
}

const plan = computed(() => project.value?.plan ?? EMPTY_PLAN)
const timeline = computed(() => buildTimeline(plan.value))
const selected = computed<MediaEditPlanSegment | null>(() => {
  const data = plan.value
  return data.segments.find(s => s.id === selectedId.value) ?? null
})

const previewArtifact = computed(() => {
  const path = currentVersion.value?.output.path
  return findArtifactByPath(props.artifacts, path)
})

const subtitleLabel = computed(() => {
  const mode = plan.value?.subtitles.mode
  if (mode === 'srt') return t('chat.mediaEdit.subtitleSrt')
  return t('chat.mediaEdit.subtitleNone')
})

const musicLabel = computed(() => {
  const mode = plan.value?.music.mode
  if (mode === 'user') return t('chat.mediaEdit.musicUser')
  return t('chat.mediaEdit.musicNone')
})

const renderModeLabel = computed(() => {
  const mode = currentVersion.value?.render.mode
  if (mode === 'reuse') return t('chat.mediaEdit.modeReuse')
  if (mode === 'segment') return t('chat.mediaEdit.modeSegment')
  return t('chat.mediaEdit.modeFull')
})

const boundaryChips = computed(() => {
  const data = plan.value
  if (!project.value) return []
  const chips = data.degradations.map(item => ({
    key: `${item.capability}:${item.state}`,
    label: t(`chat.mediaEdit.degradation.${item.capability}`, { state: item.state }),
    reason: item.reason,
    tone: 'warn',
  }))
  if (data.subtitles.mode !== 'srt') {
    chips.push({
      key: 'subtitle:none',
      label: t('chat.mediaEdit.subtitleNoneChip'),
      reason: data.subtitles.note,
      tone: 'muted',
    })
  }
  if (data.music.mode !== 'user') {
    chips.push({
      key: 'music:none',
      label: t('chat.mediaEdit.musicNoneChip'),
      reason: data.music.note,
      tone: 'muted',
    })
  }
  if (project.value.materials.some(m => m.shots.state !== 'detected')) {
    chips.push({
      key: 'shots:unavailable',
      label: t('chat.mediaEdit.shotsUndetected'),
      reason: t('chat.mediaEdit.shotsUndetectedReason'),
      tone: 'warn',
    })
  }
  return chips
})

watch(
  () => [props.sessionKey, props.projectPath || ''],
  () => {
    selectedId.value = null
    void load()
  },
  { immediate: true },
)

watch(
  () => props.refreshToken,
  (next, previous) => {
    if (next === previous) return
    void load()
  },
)

watch(
  () => state.value,
  value => {
    if (value === 'empty') reset()
  },
)

watch(
  () => project.value?.currentVersion,
  () => {
    if (!selected.value) selectedId.value = null
  },
)

function segmentTitle(segment: MediaEditPlanSegment): string {
  return [
    `${segment.id} · M${segment.materialIndex + 1}`,
    `${formatSeconds(segment.timelineStartS)}–${formatSeconds(segment.timelineEndS)}`,
    segment.rationale,
  ].join('\n')
}

function shortName(path: string): string {
  return String(path || '').split(/[\\/]/).pop() || path
}

function selectSegment(id: string): void {
  selectedId.value = selectedId.value === id ? null : id
}

function referenceSegment(): void {
  const segment = selected.value
  if (!segment) return
  emit('reference', segmentReferenceText(segment, segment.order))
}

function openPreview(): void {
  if (!previewArtifact.value) return
  emit('openArtifact', previewArtifact.value)
}

async function rollbackTo(version: number): Promise<void> {
  const error = await rollback(version)
  if (error === null) selectedId.value = null
}

function formatTime(raw: string): string {
  const parsed = Date.parse(raw)
  if (!Number.isFinite(parsed)) return raw
  try {
    return new Intl.DateTimeFormat(undefined, {
      month: '2-digit',
      day: '2-digit',
      hour: '2-digit',
      minute: '2-digit',
    }).format(new Date(parsed))
  } catch (error) {
    // 非标准时间格式时原样显示；留痕便于发现上游产物格式漂移。
    console.warn('MediaEditPanel: unparseable timestamp, showing raw value', error)
    return raw
  }
}

</script>

<style scoped>
.medit {
  width: var(--chat-col-start, 100%);
  max-width: var(--chat-col-start, 100%);
  margin: 0.5rem 0 0.75rem var(--chat-gutter, 0);
  border: 1px solid var(--hairline);
  border-radius: var(--radius-md);
  background: color-mix(in srgb, var(--bg-surface-2) 58%, transparent);
  overflow: hidden;
}

.medit__head { display: flex; align-items: center; }

.medit__toggle {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  width: 100%;
  min-width: 0;
  padding: 7px 10px;
  border: 0;
  background: none;
  color: var(--text-muted);
  font-size: var(--fs-2xs);
  text-align: left;
  cursor: pointer;
}
.medit__toggle:hover { background: var(--bg-hover); }
.medit__title { color: var(--text); font-weight: 600; }
.medit__version {
  flex-shrink: 0;
  padding: 1px 7px;
  border: 1px solid color-mix(in srgb, var(--accent) 40%, var(--hairline));
  border-radius: var(--radius-pill);
  color: var(--accent);
  font-variant-numeric: tabular-nums;
}
.medit__meta {
  min-width: 0;
  flex: 1;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--text-muted);
}

.medit__body {
  display: flex;
  flex-direction: column;
  gap: var(--sp-3);
  padding: 0 var(--sp-3) var(--sp-3);
}

.medit__summary {
  padding: 8px 9px;
  border-radius: var(--radius-sm);
  background: var(--bg);
}
.medit__intent { margin: 0 0 2px; color: var(--text); font-size: var(--fs-xs); font-weight: 600; }
.medit__target { margin: 0; color: var(--text-muted); font-size: var(--fs-2xs); font-variant-numeric: tabular-nums; }
.medit__chips { display: flex; flex-wrap: wrap; gap: var(--sp-1); margin-top: var(--sp-2); }
.medit__chip {
  padding: 1px 7px;
  border-radius: var(--radius-pill);
  border: 1px solid var(--hairline);
  color: var(--text-muted);
  font-size: var(--fs-2xs);
}
.medit__chip--warn {
  border-color: color-mix(in srgb, var(--warn, var(--accent)) 42%, var(--hairline));
  color: var(--warn, var(--accent));
}
.medit__chip--muted { opacity: 0.82; }

.medit__section { display: flex; flex-direction: column; gap: var(--sp-1); }
.medit__section-head { display: flex; align-items: baseline; justify-content: space-between; gap: var(--sp-2); }
.medit__section-head h4 {
  margin: 0;
  color: var(--text);
  font-size: var(--fs-2xs);
  font-weight: 600;
  letter-spacing: 0.03em;
}
.medit__hint { color: var(--text-muted); font-size: var(--fs-2xs); }

.medit__track {
  display: flex;
  width: 100%;
  min-height: 32px;
  border: 1px solid var(--hairline);
  border-radius: var(--radius-sm);
  background: var(--bg);
  overflow: hidden;
}
.medit__cell {
  position: relative;
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  justify-content: center;
  gap: 1px;
  min-width: 0;
  padding: 3px 5px;
  border: 0;
  border-right: 1px solid var(--hairline);
  background: color-mix(in srgb, var(--accent) 17%, var(--bg-surface-2));
  color: var(--text);
  cursor: pointer;
  overflow: hidden;
}
.medit__cell:last-child { border-right: 0; }
.medit__cell--m1 { background: color-mix(in srgb, var(--info) 18%, var(--bg-surface-2)); }
.medit__cell--m2 { background: color-mix(in srgb, var(--ok, var(--accent)) 16%, var(--bg-surface-2)); }
.medit__cell--m3 { background: color-mix(in srgb, var(--warn, var(--accent)) 16%, var(--bg-surface-2)); }
.medit__cell:hover { filter: brightness(1.12); }
.medit__cell.is-selected {
  outline: 2px solid var(--accent);
  outline-offset: -2px;
  z-index: 1;
}
.medit__cell-order { font-size: var(--fs-2xs); font-weight: 700; }
.medit__cell-dur {
  color: var(--text-muted);
  font-size: var(--fs-2xs);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}
.medit__axis {
  display: flex;
  justify-content: space-between;
  color: var(--text-muted);
  font-size: var(--fs-2xs);
  font-variant-numeric: tabular-nums;
}

.medit__segment {
  margin-top: var(--sp-1);
  padding: 7px 8px;
  border: 1px solid var(--hairline);
  border-radius: var(--radius-sm);
  background: var(--bg);
}
.medit__segment-head { display: flex; flex-wrap: wrap; gap: var(--sp-2); align-items: baseline; }
.medit__segment-head strong { color: var(--accent); font-size: var(--fs-2xs); }
.medit__segment-head span { color: var(--text-muted); font-size: var(--fs-2xs); font-variant-numeric: tabular-nums; }
.medit__segment-line { margin: 3px 0 0; color: var(--text); font-size: var(--fs-2xs); }
.medit__segment-why { margin: 2px 0 0; color: var(--text-muted); font-size: var(--fs-2xs); line-height: 1.45; }
.medit__segment-actions { display: flex; flex-wrap: wrap; align-items: center; gap: var(--sp-2); margin-top: var(--sp-2); }

.medit__segments { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 2px; }
.medit__seg-pick {
  display: flex;
  align-items: center;
  gap: 7px;
  width: 100%;
  min-width: 0;
  padding: 3px 6px;
  border: 1px solid transparent;
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text);
  font-size: var(--fs-2xs);
  text-align: left;
  cursor: pointer;
  font-variant-numeric: tabular-nums;
}
.medit__seg-pick:hover { background: var(--bg-hover); border-color: var(--hairline); }
.medit__seg-id { color: var(--accent); font-weight: 600; }
.medit__seg-range { color: var(--text-muted); }
.medit__seg-dur { color: var(--text); }
.medit__seg-source { margin-left: auto; color: var(--text-muted); font-size: var(--fs-2xs); }

.medit__facts {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(110px, 1fr));
  gap: var(--sp-1) var(--sp-3);
  margin: 0;
}
.medit__facts > div { min-width: 0; }
.medit__facts dt { color: var(--text-muted); font-size: var(--fs-2xs); }
.medit__facts dd { margin: 1px 0 0; color: var(--text); font-size: var(--fs-2xs); font-variant-numeric: tabular-nums; overflow-wrap: anywhere; }
.medit__sha { font-family: var(--font-mono, ui-monospace, monospace); }
.medit__note { margin: 0; color: var(--text-muted); font-size: var(--fs-2xs); line-height: 1.45; }
.medit__note--danger { color: var(--danger); }
.medit__note--warn { color: var(--warn, var(--accent)); }
.medit__notes { margin: 2px 0 0; padding-left: var(--sp-4); color: var(--text-muted); font-size: var(--fs-2xs); line-height: 1.45; }

.medit__action {
  padding: 3px 9px;
  border: 1px solid var(--hairline);
  border-radius: var(--radius-pill);
  background: transparent;
  color: var(--text-muted);
  font-size: var(--fs-2xs);
  cursor: pointer;
}
.medit__action:hover { color: var(--accent); border-color: var(--accent); }
.medit__action:disabled { opacity: 0.45; cursor: not-allowed; }
.medit__action--primary {
  border-color: color-mix(in srgb, var(--accent) 44%, var(--hairline));
  color: var(--accent);
}

.medit__versions { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: var(--sp-1); }
.medit__version-row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 7px;
  padding: var(--sp-1) var(--sp-2);
  border: 1px solid var(--hairline);
  border-radius: var(--radius-sm);
  background: var(--bg);
  color: var(--text-muted);
  font-size: var(--fs-2xs);
  font-variant-numeric: tabular-nums;
}
.medit__version-row.is-current { border-color: color-mix(in srgb, var(--accent) 38%, var(--hairline)); }
.medit__version-tag { color: var(--accent); font-weight: 700; }
.medit__version-action { color: var(--text); }
.medit__version-time { color: var(--text-muted); }
.medit__version-sha { font-family: var(--font-mono, ui-monospace, monospace); font-size: var(--fs-2xs); }
.medit__version-dur, .medit__version-size { color: var(--text-muted); }
.medit__version-row .medit__action { margin-left: auto; }

.medit__materials { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: var(--sp-1); }
.medit__material {
  display: flex;
  flex-wrap: wrap;
  gap: 4px 9px;
  padding: var(--sp-1) var(--sp-2);
  border-radius: var(--radius-sm);
  background: var(--bg);
  color: var(--text-muted);
  font-size: var(--fs-2xs);
  font-variant-numeric: tabular-nums;
}
.medit__material strong { color: var(--text); font-weight: 600; overflow-wrap: anywhere; }
.medit__material-speech { color: var(--warn, var(--accent)); }

@media (max-width: 640px) {
  .medit { margin-left: 0; }
  .medit__toggle { flex-wrap: wrap; }
  .medit__meta { white-space: normal; }
}
</style>
