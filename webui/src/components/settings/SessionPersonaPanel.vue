<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  clearSessionPersona,
  getSessionPersona,
  setSessionPersona,
  type PersonaDimensionKey,
  type PersonaDimensions,
  type PersonaOverride,
  type SessionPersonaSnapshot,
} from '@/api/sessionPersona'
import { useSessionSpaceKey } from './useSessionSpaceKey'

/**
 * 会话人格面板：`session.persona.get / set / clear` 的真实操作面。
 *
 * 画像 ID 与默认五维来自后端常量（core/src/persona/dynamic.rs）：
 * 锁定未知画像会被后端拒绝，所以这里只提供这 5 个已知画像，并把
 * 后端返回的 decision 原样展示（含 source / confidence / reasons）。
 */

interface PersonaProfileOption {
  id: string
  labelKey: string
  dimensions: PersonaDimensions
}

// 五个画像的五维默认值与后端 core/src/persona/dynamic.rs 对齐；逐项命名常量，
// 避免把可调参数散落成魔法数（也便于与后端对照维护）。
const GENERAL_DIMENSIONS: PersonaDimensions = { empathy: 55, rigor: 60, aesthetics: 50, agency: 55, structure: 60 }
const CODER_DIMENSIONS: PersonaDimensions = { empathy: 45, rigor: 95, aesthetics: 55, agency: 80, structure: 90 }
const RESEARCH_DIMENSIONS: PersonaDimensions = { empathy: 45, rigor: 98, aesthetics: 45, agency: 55, structure: 92 }
const DESIGNER_DIMENSIONS: PersonaDimensions = { empathy: 75, rigor: 70, aesthetics: 96, agency: 70, structure: 82 }
const EMOTIONAL_DIMENSIONS: PersonaDimensions = { empathy: 96, rigor: 72, aesthetics: 82, agency: 78, structure: 70 }

const PERSONA_PROFILES: PersonaProfileOption[] = [
  { id: 'general', labelKey: 'settings.sessionSpace.persona.profileGeneral', dimensions: GENERAL_DIMENSIONS },
  { id: 'coder', labelKey: 'settings.sessionSpace.persona.profileCoder', dimensions: CODER_DIMENSIONS },
  { id: 'research_investor', labelKey: 'settings.sessionSpace.persona.profileResearch', dimensions: RESEARCH_DIMENSIONS },
  { id: 'designer', labelKey: 'settings.sessionSpace.persona.profileDesigner', dimensions: DESIGNER_DIMENSIONS },
  { id: 'emotional_support', labelKey: 'settings.sessionSpace.persona.profileEmotional', dimensions: EMOTIONAL_DIMENSIONS },
]

const DIMENSIONS: Array<{ key: PersonaDimensionKey; labelKey: string }> = [
  { key: 'empathy', labelKey: 'settings.sessionSpace.persona.empathy' },
  { key: 'rigor', labelKey: 'settings.sessionSpace.persona.rigor' },
  { key: 'aesthetics', labelKey: 'settings.sessionSpace.persona.aesthetics' },
  { key: 'agency', labelKey: 'settings.sessionSpace.persona.agency' },
  { key: 'structure', labelKey: 'settings.sessionSpace.persona.structure' },
]

const DEFAULT_DIMENSIONS: PersonaDimensions = { ...PERSONA_PROFILES[0].dimensions }

const { t } = useI18n()
const { manualKey, sessionKey, derivedKey, hasSession, refreshStoredKey } = useSessionSpaceKey()

const snapshot = ref<SessionPersonaSnapshot | null>(null)
const lockedProfile = ref('')
const dimensions = ref<PersonaDimensions>({ ...DEFAULT_DIMENSIONS })
const previewText = ref('')
const busyId = ref('')
const error = ref('')
const notice = ref('')

const isBusy = computed(() => busyId.value !== '')
const overrideActive = computed(() => {
  const override = snapshot.value?.override
  return Boolean(override?.lockedProfile || override?.dimensions)
})

function rpcErrorMessage(cause: unknown): string {
  if (cause && typeof cause === 'object') {
    const shape = cause as { code?: unknown; message?: unknown }
    const message = typeof shape.message === 'string' ? shape.message : String(cause)
    const code = typeof shape.code === 'string' ? shape.code : ''
    return code && !message.includes(code) ? `${message} (${code})` : message
  }
  return String(cause)
}

async function runAction(
  id: string,
  actionLabel: string,
  action: () => Promise<void>,
): Promise<void> {
  if (isBusy.value) return
  busyId.value = id
  error.value = ''
  notice.value = ''
  try {
    await action()
  } catch (cause) {
    error.value = t('settings.sessionSpace.actionFailed', {
      action: actionLabel,
      error: rpcErrorMessage(cause),
    })
  } finally {
    busyId.value = ''
  }
}

function clampDimension(value: unknown): number {
  const numeric = typeof value === 'number' ? value : Number(value)
  if (!Number.isFinite(numeric)) return 0
  return Math.max(0, Math.min(100, Math.round(numeric)))
}

function applySnapshot(next: SessionPersonaSnapshot): void {
  snapshot.value = next
  const override = next.override
  lockedProfile.value = typeof override?.lockedProfile === 'string' ? override.lockedProfile : ''
  const active = override?.dimensions ?? next.decision.dimensions
  dimensions.value = {
    empathy: clampDimension(active?.empathy),
    rigor: clampDimension(active?.rigor),
    aesthetics: clampDimension(active?.aesthetics),
    agency: clampDimension(active?.agency),
    structure: clampDimension(active?.structure),
  }
}

function requireSession(): boolean {
  if (hasSession.value) return true
  error.value = t('settings.sessionSpace.sessionRequired')
  return false
}

function onProfileChange(): void {
  const profile = PERSONA_PROFILES.find(option => option.id === lockedProfile.value)
  if (profile) dimensions.value = { ...profile.dimensions }
}

function setDimension(key: PersonaDimensionKey, event: Event): void {
  const target = event.target as HTMLInputElement | null
  dimensions.value = {
    ...dimensions.value,
    [key]: clampDimension(target?.value),
  }
}

async function loadNow(): Promise<void> {
  if (!requireSession()) return
  await runAction('get', t('settings.sessionSpace.persona.loadAction'), async () => {
    applySnapshot(await getSessionPersona(
      sessionKey.value,
      previewText.value.trim() || undefined,
    ))
    notice.value = t('settings.sessionSpace.persona.resultLoaded')
  })
}

async function setNow(): Promise<void> {
  if (!requireSession()) return
  const selection: PersonaOverride = {
    lockedProfile: lockedProfile.value || null,
    dimensions: { ...dimensions.value },
  }
  await runAction('set', t('settings.sessionSpace.persona.setAction'), async () => {
    applySnapshot(await setSessionPersona(
      sessionKey.value,
      selection,
      previewText.value.trim() || undefined,
    ))
    notice.value = t('settings.sessionSpace.persona.resultSet')
  })
}

async function clearNow(): Promise<void> {
  if (!requireSession()) return
  await runAction('clear', t('settings.sessionSpace.persona.clearAction'), async () => {
    applySnapshot(await clearSessionPersona(
      sessionKey.value,
      previewText.value.trim() || undefined,
    ))
    lockedProfile.value = ''
    notice.value = t('settings.sessionSpace.persona.resultCleared')
  })
}

onMounted(() => {
  if (hasSession.value) void loadNow()
})
</script>

<template>
  <section class="control-section session-space">
    <div class="control-section__head">
      <h3 class="control-section__title">{{ t('settings.sessionSpace.persona.title') }}</h3>
      <p class="control-section__desc">{{ t('settings.sessionSpace.persona.description') }}</p>
    </div>

    <div v-if="error" class="session-space__banner session-space__banner--error" role="alert">
      {{ error }}
    </div>
    <div v-else-if="notice" class="session-space__banner session-space__banner--ok" role="status">
      {{ notice }}
    </div>

    <div class="control-row control-row--stack">
      <div class="control-row__label-block">
        <span class="control-row__label">{{ t('settings.sessionSpace.sessionKeyLabel') }}</span>
        <span class="control-row__desc">{{ t('settings.sessionSpace.sessionKeyHint') }}</span>
      </div>
      <div class="session-space__inline">
        <input
          v-model="manualKey"
          class="control-input"
          type="text"
          :placeholder="derivedKey || t('settings.sessionSpace.sessionKeyPlaceholder')"
          :aria-label="t('settings.sessionSpace.sessionKeyLabel')"
        />
        <button type="button" class="btn btn--ghost" @click="refreshStoredKey">
          {{ t('settings.sessionSpace.refreshAction') }}
        </button>
      </div>
      <p v-if="hasSession" class="session-space__hint">
        {{ t('settings.sessionSpace.sessionUsing', { key: sessionKey }) }}
      </p>
      <div v-else class="session-space__empty" role="status">
        <strong>{{ t('settings.sessionSpace.unboundTitle') }}</strong>
        <span>{{ t('settings.sessionSpace.unboundHint') }}</span>
      </div>
    </div>

    <template v-if="hasSession">
      <div class="session-space__block">
        <h4 class="session-space__subtitle">{{ t('settings.sessionSpace.persona.decisionTitle') }}</h4>
        <p v-if="!snapshot" class="session-space__empty">
          {{ busyId === 'get' ? t('settings.sessionSpace.loading') : t('settings.sessionSpace.persona.notLoaded') }}
        </p>
        <template v-else>
          <dl class="session-space__metrics">
            <div>
              <dt>{{ t('settings.sessionSpace.persona.profileLabel') }}</dt>
              <dd>{{ snapshot.decision.profileLabel }} (<code>{{ snapshot.decision.profileId }}</code>)</dd>
            </div>
            <div>
              <dt>{{ t('settings.sessionSpace.persona.sourceLabel') }}</dt>
              <dd>{{ snapshot.decision.source }}</dd>
            </div>
            <div>
              <dt>{{ t('settings.sessionSpace.persona.confidenceLabel') }}</dt>
              <dd>{{ snapshot.decision.confidence }}</dd>
            </div>
            <div>
              <dt>{{ t('settings.sessionSpace.persona.overrideLabel') }}</dt>
              <dd>{{ overrideActive ? t('settings.sessionSpace.persona.overrideActive') : t('settings.sessionSpace.persona.overrideNone') }}</dd>
            </div>
          </dl>
          <p v-if="snapshot.decision.reasons.length > 0" class="session-space__hint">
            {{ t('settings.sessionSpace.persona.reasonsTitle') }}:
            {{ snapshot.decision.reasons.join(' · ') }}
          </p>
          <p v-else class="session-space__hint">{{ t('settings.sessionSpace.persona.noReasons') }}</p>
          <p v-if="snapshot.decision.toolHints.length > 0" class="session-space__hint">
            {{ t('settings.sessionSpace.persona.toolHintsTitle') }}:
            {{ snapshot.decision.toolHints.join(' · ') }}
          </p>
          <p v-else class="session-space__hint">{{ t('settings.sessionSpace.persona.noToolHints') }}</p>
          <div class="session-space__actions">
            <button type="button" class="btn btn--ghost" :disabled="isBusy" @click="loadNow">
              {{ busyId === 'get' ? t('settings.sessionSpace.working') : t('settings.sessionSpace.persona.loadAction') }}
            </button>
          </div>
        </template>
      </div>

      <div class="session-space__block">
        <h4 class="session-space__subtitle">{{ t('settings.sessionSpace.persona.overrideTitle') }}</h4>
        <p class="session-space__hint">{{ t('settings.sessionSpace.persona.overrideHint') }}</p>

        <label class="session-space__field">
          <span>{{ t('settings.sessionSpace.persona.lockedProfileLabel') }}</span>
          <select v-model="lockedProfile" class="control-input" @change="onProfileChange">
            <option value="">{{ t('settings.sessionSpace.persona.profileAuto') }}</option>
            <option v-for="profile in PERSONA_PROFILES" :key="profile.id" :value="profile.id">
              {{ t(profile.labelKey) }}
            </option>
          </select>
        </label>

        <h5 class="session-space__subtitle">{{ t('settings.sessionSpace.persona.dimensionsTitle') }}</h5>
        <div
          v-for="dimension in DIMENSIONS"
          :key="dimension.key"
          class="session-space__dimension"
        >
          <label :for="'persona-dimension-' + dimension.key">
            {{ t(dimension.labelKey) }}
          </label>
          <input
            :id="'persona-dimension-' + dimension.key"
            class="session-space__range"
            type="range"
            min="0"
            max="100"
            step="1"
            :value="dimensions[dimension.key]"
            @input="setDimension(dimension.key, $event)"
          />
          <output :for="'persona-dimension-' + dimension.key">{{ dimensions[dimension.key] }}</output>
        </div>

        <label class="session-space__field">
          <span>{{ t('settings.sessionSpace.persona.previewTextLabel') }}</span>
          <textarea
            v-model="previewText"
            class="control-input session-space__textarea"
            rows="3"
            :placeholder="t('settings.sessionSpace.persona.previewTextPlaceholder')"
          ></textarea>
        </label>

        <div class="session-space__actions">
          <button type="button" class="btn btn--primary" :disabled="isBusy" @click="setNow">
            {{ busyId === 'set' ? t('settings.sessionSpace.working') : t('settings.sessionSpace.persona.setAction') }}
          </button>
          <button type="button" class="btn" :disabled="isBusy" @click="clearNow">
            {{ busyId === 'clear' ? t('settings.sessionSpace.working') : t('settings.sessionSpace.persona.clearAction') }}
          </button>
        </div>
        <p class="session-space__hint">{{ t('settings.sessionSpace.persona.clearHint') }}</p>
      </div>
    </template>
  </section>
</template>

<style scoped>
.session-space {
  display: flex;
  flex-direction: column;
  gap: var(--sp-3);
}
.session-space__block {
  border: 1px solid var(--border);
  border-radius: var(--radius-card);
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  padding: var(--sp-3);
}
.session-space__subtitle {
  font-size: var(--fs-md);
  margin: 0;
}
.session-space__field {
  display: flex;
  flex-direction: column;
  font-size: var(--fs-sm);
  gap: var(--sp-1);
}
.session-space__inline {
  align-items: center;
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
}
.session-space__textarea {
  min-height: 90px;
  resize: vertical;
}
.session-space__actions {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
}
.session-space__hint {
  color: var(--text-dim);
  font-size: var(--fs-xs);
  margin: 0;
  overflow-wrap: anywhere;
}
.session-space__empty {
  color: var(--text-muted);
  display: flex;
  flex-direction: column;
  font-size: var(--fs-sm);
  gap: var(--sp-1);
  padding: var(--sp-2) 0;
}
.session-space__banner {
  border-radius: var(--radius-sm);
  font-size: var(--fs-sm);
  padding: var(--sp-2) var(--sp-3);
}
.session-space__banner--error {
  background: color-mix(in srgb, var(--danger) 15%, var(--bg-surface));
  color: var(--danger);
}
.session-space__banner--ok {
  background: color-mix(in srgb, var(--ok) 15%, var(--bg-surface));
  color: var(--ok);
}
.session-space__metrics {
  display: grid;
  gap: var(--sp-2);
  grid-template-columns: repeat(auto-fit, minmax(180px, 1fr));
  margin: 0;
}
.session-space__metrics div {
  display: flex;
  flex-direction: column;
  gap: 2px;
}
.session-space__metrics dt {
  color: var(--text-dim);
  font-size: var(--fs-2xs);
  letter-spacing: 0.04em;
  text-transform: uppercase;
}
.session-space__metrics dd {
  font-size: var(--fs-sm);
  margin: 0;
  overflow-wrap: anywhere;
}
.session-space__dimension {
  align-items: center;
  display: grid;
  font-size: var(--fs-sm);
  gap: var(--sp-2);
  grid-template-columns: minmax(120px, 1fr) 2fr auto;
}
.session-space__range {
  accent-color: var(--accent);
  width: 100%;
}
</style>
