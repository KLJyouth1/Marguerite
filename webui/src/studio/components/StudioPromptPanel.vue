<script setup lang="ts">
/**
 * Shot description + prompt + generation.
 *
 * Hard rule: "creative intent" and "model can do" are shown separately.
 * Post-only items (4K / grain / grade / audio) go into `postOnly`, never into the
 * generation instruction, and we never pretend the model delivered them.
 */
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useStudioStore } from '../store'
import { assetUrl, formatBytes } from '../model'

const { t } = useI18n()
const store = useStudioStore()
const shot = computed(() => store.selectedShot)
const project = computed(() => store.project)
const prompt = computed(() => store.selectedPrompt)
const compiled = computed(() => store.compiled)
const job = computed(() => store.shotJob)

const note = ref('')
const draft = ref('')
const draftDirty = ref(false)
const compareId = ref('')

watch(
  () => [store.selectedShotId, compiled.value?.text],
  () => {
    if (!draftDirty.value) draft.value = compiled.value?.text || ''
  },
  { immediate: true },
)

function onDraftInput(value: string) {
  draft.value = value
  draftDirty.value = true
}

function resetDraft() {
  draft.value = compiled.value?.text || ''
  draftDirty.value = false
}

function listText(list?: string[]) {
  return (list || []).join(', ')
}

function setList(key: 'postOnly' | 'modelCanDo', value: string) {
  if (!shot.value) return
  store.patchShot(shot.value.id, {
    [key]: value
      .split(',')
      .map(item => item.trim())
      .filter(Boolean),
  } as never)
}

const compared = computed(() => {
  if (!shot.value || !compareId.value) return null
  return shot.value.promptVersions.find(version => version.id === compareId.value) || null
})

async function submitPrompt() {
  if (!shot.value) return
  const override = draftDirty.value ? draft.value : undefined
  await store.savePromptVersion(
    note.value || (override ? t('studio.prompt.noteManualEdit') : ''),
    override,
  )
  note.value = ''
  draftDirty.value = false
}

function assetById(id?: string) {
  return project.value?.assets.find(asset => asset.id === id) || null
}

/** 任务卡片上贴的参数：只列可展示的字段，绝不把首帧 base64 打进界面。 */
function paramsText(body?: Record<string, unknown>) {
  if (!body) return ''
  const bits: string[] = []
  for (const key of ['model', 'size', 'aspect_ratio', 'duration']) {
    if (body[key] != null) bits.push(`${key}=${String(body[key])}`)
  }
  if (body.image) bits.push(t('studio.prompt.paramsImage'))
  return bits.join(' · ')
}

const jobFrameId = computed(() => job.value?.firstFrameAssetId || shot.value?.firstFrameAssetId || '')
</script>

<template>
  <div v-if="shot" class="prompt-panel" data-testid="studio-prompt">
    <div class="group">
      <input
        class="title-input"
        :value="shot.title"
        :placeholder="t('studio.prompt.shotTitlePlaceholder')"
        @input="store.patchShot(shot.id, { title: ($event.target as HTMLInputElement).value })"
      />
      <textarea
        class="field"
        rows="3"
        :value="shot.action"
        :placeholder="t('studio.prompt.shotActionPlaceholder')"
        @input="store.patchShot(shot.id, { action: ($event.target as HTMLTextAreaElement).value })"
      />
      <div class="two">
        <input
          class="field"
          :value="shot.dialogue"
          :placeholder="t('studio.prompt.dialoguePlaceholder')"
          @input="store.patchShot(shot.id, { dialogue: ($event.target as HTMLInputElement).value })"
        />
        <input
          class="field"
          :value="shot.audioNote"
          :placeholder="t('studio.prompt.audioNotePlaceholder')"
          @input="store.patchShot(shot.id, { audioNote: ($event.target as HTMLInputElement).value })"
        />
      </div>
    </div>

    <div class="group split">
      <div class="col">
        <h3 class="group__title">{{ t('studio.prompt.intentTitle') }}</h3>
        <textarea
          class="field"
          rows="2"
          :value="shot.intent || ''"
          :placeholder="t('studio.prompt.intentPlaceholder')"
          @input="store.patchShot(shot.id, { intent: ($event.target as HTMLTextAreaElement).value })"
        />
      </div>
      <div class="col">
        <h3 class="group__title">{{ t('studio.prompt.modelCanDoTitle') }}</h3>
        <input
          class="field"
          :value="listText(shot.modelCanDo)"
          :placeholder="t('studio.prompt.modelCanDoPlaceholder')"
          @change="setList('modelCanDo', ($event.target as HTMLInputElement).value)"
        />
        <h3 class="group__title group__title--warn">{{ t('studio.prompt.postOnlyTitle') }}</h3>
        <input
          class="field field--warn"
          :value="listText(shot.postOnly)"
          :placeholder="t('studio.prompt.postOnlyPlaceholder')"
          @change="setList('postOnly', ($event.target as HTMLInputElement).value)"
        />
      </div>
    </div>

    <div class="group">
      <div class="group__head">
        <h3 class="group__title">{{ t('studio.prompt.promptTitle') }}</h3>
        <button v-if="draftDirty" class="mini" type="button" @click="resetDraft">
          {{ t('studio.prompt.resetToCompiled') }}
        </button>
      </div>
      <textarea
        class="prompt-box"
        rows="12"
        :value="draft"
        spellcheck="false"
        @input="onDraftInput(($event.target as HTMLTextAreaElement).value)"
      />
      <ul v-if="compiled?.warnings.length" class="warnings">
        <li v-for="warning in compiled.warnings" :key="warning">{{ warning }}</li>
      </ul>
      <div class="actions">
        <input v-model="note" class="field field--note" :placeholder="t('studio.prompt.notePlaceholder')" />
        <button class="btn btn--ghost" type="button" @click="submitPrompt">
          {{ t('studio.prompt.savePrompt') }}
        </button>
        <button
          class="btn btn--primary"
          type="button"
          data-testid="studio-generate"
          :disabled="store.generating || !prompt"
          @click="store.generate(shot.id)"
        >
          {{ store.generating ? t('studio.prompt.submitting') : t('studio.prompt.generateVideo') }}
        </button>
      </div>
      <p v-if="!prompt" class="hint">{{ t('studio.prompt.noPromptHint') }}</p>
    </div>

    <div class="group">
      <div class="group__head">
        <h3 class="group__title">{{ t('studio.prompt.versionsTitle') }}</h3>
        <span class="hint">
          {{ t('studio.prompt.versionsMeta', { count: shot.promptVersions.length }) }}
        </span>
      </div>
      <ul class="versions">
        <li
          v-for="version in shot.promptVersions"
          :key="version.id"
          :class="{ 'is-active': version.id === shot.activePromptVersionId }"
        >
          <button class="version-btn" type="button" @click="compareId = version.id">
            v{{ version.version }}
            <em v-if="version.id === shot.activePromptVersionId">{{ t('studio.prompt.current') }}</em>
          </button>
          <span class="version-note">{{ version.note || version.compiledAt.slice(5, 16) }}</span>
        </li>
      </ul>
      <div v-if="compared" class="compare">
        <div class="compare__col">
          <h4>v{{ compared.version }}</h4>
          <pre>{{ compared.text }}</pre>
        </div>
        <div class="compare__col">
          <h4>{{ t('studio.prompt.compareCurrent') }}</h4>
          <pre>{{ draft }}</pre>
        </div>
      </div>
    </div>

    <div v-if="job" class="group job" :class="`job--${job.status}`">
      <div class="group__head">
        <h3 class="group__title">{{ t('studio.prompt.jobTitle') }}</h3>
        <span class="job__id">{{ job.id }}</span>
      </div>
      <div class="job__state">
        <span>{{ t(`studio.job.status.${job.status}`) }}</span>
        <span v-if="job.status === 'running' || job.status === 'queued'">{{ job.progress }}%</span>
        <span v-if="job.elapsedSec">{{ job.elapsedSec }}s</span>
        <span>{{ t('studio.prompt.attempt', { count: job.attempts }) }}</span>
      </div>
      <div class="bar"><i :style="{ width: `${job.progress}%` }" /></div>
      <div class="job__brief">
        <div v-if="jobFrameId" class="job__frame">
          <img
            :src="assetUrl(project!.id, jobFrameId)"
            :alt="t('studio.prompt.firstFrameAlt')"
            loading="lazy"
            decoding="async"
          />
          <span>{{ t('studio.prompt.firstFrameLine', { id: jobFrameId }) }}</span>
        </div>
        <pre class="job__prompt">{{ job.prompt }}</pre>
        <p v-if="paramsText(job.request?.body)" class="hint">
          {{ paramsText(job.request?.body) }}
        </p>
      </div>
      <p v-if="job.errorMessage" class="job__error">{{ job.errorCode }} · {{ job.errorMessage }}</p>
      <div v-if="job.artifactId" class="job__asset">
        <video :src="assetUrl(project!.id, job.artifactId)" controls playsinline />
        <p class="hint">
          {{ assetById(job.artifactId)?.name }} ·
          {{ formatBytes(assetById(job.artifactId)?.bytes || 0) }} ·
          {{ assetById(job.artifactId)?.width || '?' }}×{{ assetById(job.artifactId)?.height || '?' }}
          <span v-if="assetById(job.artifactId)?.probe?.reason">
            {{ t('studio.prompt.probeReason', { reason: assetById(job.artifactId)?.probe?.reason }) }}
          </span>
        </p>
      </div>
      <button
        v-if="job.status === 'failed' || job.status === 'interrupted'"
        class="btn btn--ghost"
        type="button"
        @click="store.retry(job.id)"
      >
        {{ t('studio.prompt.retry') }}
      </button>
    </div>

    <p v-if="!shot" class="hint">{{ t('studio.prompt.selectFirst') }}</p>
  </div>
  <p v-else class="prompt-panel__empty">{{ t('studio.prompt.selectShot') }}</p>
</template>

<style scoped>
.prompt-panel {
  display: flex;
  flex-direction: column;
  gap: var(--sp-4);
  padding: var(--sp-3);
}
.group {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  padding-bottom: var(--sp-3);
  border-bottom: 1px dashed var(--border);
}
.group:last-of-type {
  border-bottom: none;
}
.group__head {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: var(--sp-2);
}
.group__title {
  margin: 0;
  font-size: 11px;
  letter-spacing: 0.08em;
  text-transform: uppercase;
  color: var(--text-dim);
}
.group__title--warn {
  color: var(--warn);
}
.split {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: var(--sp-3);
}
.col {
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
  min-width: 0;
}
.title-input {
  background: transparent;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-sm);
  color: var(--text);
  font-size: 14px;
  font-weight: 600;
  padding: 3px 5px;
}
.title-input:hover,
.title-input:focus {
  border-color: var(--accent);
  outline: none;
}
.field {
  width: 100%;
  box-sizing: border-box;
  background: var(--bg-elevated);
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-sm);
  color: var(--text);
  font-size: 11px;
  line-height: 1.55;
  padding: 6px 7px;
  resize: vertical;
}
.field--warn {
  border-color: color-mix(in srgb, var(--warn) 65%, var(--border-strong));
}
.field--note {
  flex: 1;
  min-width: 0;
}
.prompt-box {
  width: 100%;
  box-sizing: border-box;
  font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
  font-size: 11px;
  line-height: 1.6;
  color: var(--text);
  background: color-mix(in srgb, var(--text) 4%, var(--bg-surface));
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  padding: var(--sp-3);
  resize: vertical;
}
.warnings {
  margin: 0;
  padding-left: var(--sp-4);
  font-size: 11px;
  color: var(--warn);
}
.actions {
  display: flex;
  gap: var(--sp-2);
  align-items: center;
}
.btn {
  white-space: nowrap;
}
.hint {
  margin: 0;
  font-size: 11px;
  color: var(--text-dim);
}
.versions {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
}
.version-btn {
  font-size: 11px;
  padding: 2px 8px;
  border-radius: var(--radius-pill);
  border: 1px solid var(--border);
  background: var(--bg-elevated);
  color: var(--text-muted);
  cursor: pointer;
}
.versions li.is-active .version-btn {
  border-color: var(--accent);
  color: var(--text);
}
.version-btn em {
  font-style: normal;
  margin-left: var(--sp-1);
  color: var(--accent);
  font-size: 11px;
}
.version-note {
  margin-left: var(--sp-2);
  font-size: 11px;
  color: var(--text-dim);
}
.compare {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: var(--sp-2);
}
.compare__col h4 {
  margin: 0 0 var(--sp-1);
  font-size: 11px;
  color: var(--text-dim);
}
.compare__col pre {
  margin: 0;
  max-height: 180px;
  overflow: auto;
  font-size: 11px;
  line-height: 1.55;
  white-space: pre-wrap;
  color: var(--text-muted);
  background: var(--bg-elevated);
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  padding: var(--sp-2);
}
.job {
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  padding: var(--sp-3);
  background: var(--bg-elevated);
}
.job--succeeded {
  border-color: color-mix(in srgb, var(--ok) 45%, var(--border));
}
.job--failed {
  border-color: color-mix(in srgb, var(--danger) 45%, var(--border));
}
.job__id {
  font-family: ui-monospace, monospace;
  font-size: 11px;
  color: var(--text-dim);
}
.job__state {
  display: flex;
  gap: var(--sp-3);
  font-size: 11px;
  color: var(--text-muted);
  font-variant-numeric: tabular-nums;
}
.bar {
  height: 4px;
  border-radius: var(--radius-pill);
  background: color-mix(in srgb, var(--text) 10%, transparent);
  overflow: hidden;
}
.bar i {
  display: block;
  height: 100%;
  background: var(--accent);
  transition: width var(--dur-fast) var(--ease-standard);
}
.job__error {
  margin: 0;
  font-size: 11px;
  color: var(--danger);
}
.job__brief {
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
  padding: var(--sp-2);
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: var(--bg-elevated);
}
.job__frame {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  font-size: 11px;
  color: var(--text-dim);
}
.job__frame img {
  width: 96px;
  aspect-ratio: 16 / 9;
  object-fit: cover;
  border-radius: var(--radius-sm);
  background: var(--scrim);
}
.job__prompt {
  margin: 0;
  font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
  font-size: 11px;
  line-height: 1.5;
  color: var(--text-muted);
  white-space: pre-wrap;
  word-break: break-word;
  max-height: 96px;
  overflow: auto;
}
.job__asset video {
  width: 100%;
  border-radius: var(--radius-sm);
  background: var(--scrim);
}
.prompt-panel__empty {
  padding: var(--sp-5);
  color: var(--text-dim);
  font-size: 12px;
}
</style>
