<script setup lang="ts">
/**
 * Per-shot quality gate.
 *
 * This is a human checklist, not a model claim: every item starts unchecked and
 * only the director's explicit pass/fail changes the badge. Failed items can be
 * appended to the shot's negative prompt without silently rewriting the take.
 */
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { useStudioStore } from '../store'
import { QUALITY_CHECKS, type QualityStatus } from '../model'

const { t } = useI18n()
const store = useStudioStore()
const shot = computed(() => store.selectedShot)

function statusOf(id: string): QualityStatus {
  return shot.value?.quality?.checks?.[id]?.status || 'unchecked'
}

function checkNote(id: string): string {
  return shot.value?.quality?.checks?.[id]?.note || ''
}

function setStatus(id: string, status: QualityStatus) {
  const data = shot.value
  if (!data) return
  const quality = data.quality || { checks: {} }
  data.quality = {
    ...quality,
    checks: {
      ...quality.checks,
      [id]: { ...quality.checks?.[id], status },
    },
    updatedAt: new Date().toISOString(),
  }
  store.patchShot(data.id, { quality: data.quality })
}

function setNote(id: string, note: string) {
  const data = shot.value
  if (!data) return
  const quality = data.quality || { checks: {} }
  data.quality = {
    ...quality,
    checks: {
      ...quality.checks,
      [id]: { status: statusOf(id), note },
    },
    updatedAt: new Date().toISOString(),
  }
  store.patchShot(data.id, { quality: data.quality })
}

function setOverallNote(note: string) {
  const data = shot.value
  if (!data) return
  const quality = data.quality || { checks: {} }
  data.quality = { ...quality, note, updatedAt: new Date().toISOString() }
  store.patchShot(data.id, { quality: data.quality })
}

const issues = computed(() =>
  QUALITY_CHECKS.filter(item => statusOf(item.id) === 'fail').length,
)
const checked = computed(() =>
  QUALITY_CHECKS.filter(item => statusOf(item.id) !== 'unchecked').length,
)

function applyFailedToNegative() {
  const data = shot.value
  if (!data) return
  const failed = QUALITY_CHECKS.filter(item => statusOf(item.id) === 'fail')
  if (!failed.length) {
    store.notice = t('studio.quality.nothingFailed')
    return
  }
  const existing = data.stage.negative?.trim()
  const additions = failed.map(item => item.negative)
  const merged = [existing, ...additions].filter(Boolean).join(', ')
  store.patchStage(data.id, { negative: merged })
  store.notice = t('studio.quality.applied', { count: failed.length })
}

function resetChecks() {
  const data = shot.value
  if (!data) return
  data.quality = { checks: {}, updatedAt: new Date().toISOString() }
  store.patchShot(data.id, { quality: data.quality })
}
</script>

<template>
  <div v-if="shot" class="quality" data-testid="studio-quality">
    <header class="quality__head">
      <div>
        <h3 class="quality__title">{{ t('studio.quality.title') }}</h3>
        <p class="quality__sub">
          {{ t('studio.quality.checked', { checked, total: QUALITY_CHECKS.length }) }}
          <span v-if="issues" class="quality__issues">
            · {{ t('studio.quality.issues', { count: issues }) }}
          </span>
        </p>
      </div>
      <button class="mini" type="button" @click="resetChecks">
        {{ t('studio.quality.reset') }}
      </button>
    </header>

    <p class="quality__hint">{{ t('studio.quality.hint') }}</p>

    <ul class="quality__list">
      <li v-for="item in QUALITY_CHECKS" :key="item.id" class="quality__item" :class="`is-${statusOf(item.id)}`">
        <div class="quality__row">
          <span class="quality__name">{{ t(`studio.quality.checks.${item.labelKey}`) }}</span>
          <div class="quality__states" role="group" :aria-label="t(`studio.quality.checks.${item.labelKey}`)">
            <button
              type="button"
              class="quality__state quality__state--pass"
              :class="{ 'is-on': statusOf(item.id) === 'pass' }"
              @click="setStatus(item.id, 'pass')"
            >
              {{ t('studio.quality.pass') }}
            </button>
            <button
              type="button"
              class="quality__state quality__state--fail"
              :class="{ 'is-on': statusOf(item.id) === 'fail' }"
              @click="setStatus(item.id, 'fail')"
            >
              {{ t('studio.quality.fail') }}
            </button>
            <button
              type="button"
              class="quality__state"
              :class="{ 'is-on': statusOf(item.id) === 'unchecked' }"
              @click="setStatus(item.id, 'unchecked')"
            >
              {{ t('studio.quality.unchecked') }}
            </button>
          </div>
        </div>
        <input
          class="quality__note"
          :value="checkNote(item.id)"
          :placeholder="t('studio.quality.itemNote')"
          @input="setNote(item.id, ($event.target as HTMLInputElement).value)"
        />
      </li>
    </ul>

    <label class="quality__overall">
      <span>{{ t('studio.quality.overallNote') }}</span>
      <textarea
        rows="3"
        :value="shot.quality?.note || ''"
        :placeholder="t('studio.quality.overallPlaceholder')"
        @input="setOverallNote(($event.target as HTMLTextAreaElement).value)"
      />
    </label>

    <button class="btn btn--ghost btn--sm quality__apply" type="button" @click="applyFailedToNegative">
      {{ t('studio.quality.apply') }}
    </button>
  </div>
  <p v-else class="quality__empty">{{ t('studio.quality.noShot') }}</p>
</template>

<style scoped>
.quality {
  display: flex;
  flex-direction: column;
  gap: var(--sp-3);
  padding: var(--sp-3);
  min-height: 0;
  overflow: auto;
}
.quality__head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: var(--sp-2);
}
.quality__title {
  margin: 0;
  font-size: 13px;
}
.quality__sub {
  margin: 3px 0 0;
  font-size: 11px;
  color: var(--text-dim);
}
.quality__issues {
  color: var(--danger);
}
.quality__hint {
  margin: 0;
  color: var(--text-muted);
  font-size: 11px;
  line-height: 1.6;
}
.quality__list {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
}
.quality__item {
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  padding: var(--sp-2);
  background: var(--bg-elevated);
}
.quality__item.is-fail {
  border-color: color-mix(in srgb, var(--danger) 55%, var(--border));
}
.quality__item.is-pass {
  border-color: color-mix(in srgb, var(--ok) 40%, var(--border));
}
.quality__row {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
}
.quality__name {
  flex: 1;
  min-width: 0;
  font-size: 12px;
  color: var(--text);
}
.quality__states {
  display: flex;
  gap: 2px;
}
.quality__state {
  padding: 2px 6px;
  font-size: 11px;
  color: var(--text-dim);
  background: transparent;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  cursor: pointer;
}
.quality__state:hover {
  color: var(--text);
}
.quality__state--pass.is-on {
  color: var(--ok);
  border-color: var(--ok);
  background: color-mix(in srgb, var(--ok) 12%, transparent);
}
.quality__state--fail.is-on {
  color: var(--danger);
  border-color: var(--danger);
  background: color-mix(in srgb, var(--danger) 12%, transparent);
}
.quality__state.is-on:not(.quality__state--pass):not(.quality__state--fail) {
  color: var(--text);
  background: var(--bg-hover);
}
.quality__note {
  width: 100%;
  margin-top: var(--sp-2);
  background: transparent;
  border: 1px solid transparent;
  border-radius: var(--radius-sm);
  color: var(--text-muted);
  font-size: 11px;
  padding: 3px 4px;
  box-sizing: border-box;
}
.quality__note:hover,
.quality__note:focus {
  border-color: var(--border);
  outline: none;
}
.quality__overall {
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
  font-size: 11px;
  color: var(--text-dim);
}
.quality__overall textarea {
  width: 100%;
  box-sizing: border-box;
  background: var(--bg-elevated);
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-md);
  color: var(--text);
  font-size: 11px;
  padding: var(--sp-2);
  resize: vertical;
}
.quality__apply {
  align-self: flex-start;
}
.quality__empty {
  padding: var(--sp-3);
  color: var(--text-dim);
  font-size: 12px;
}
</style>