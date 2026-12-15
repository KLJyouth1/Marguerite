<script setup lang="ts">
/**
 * Spec and capability view for the imported `marguerite.production.spec/v1`.
 *
 * Hard rule: UNSUPPORTED / POST_ONLY / TEXT_ONLY / TEXT_ONLY_HIGH_RISK are always
 * shown as "requirement vs model capability" instead of being dropped.
 */
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { useStudioStore } from '../store'
import { capabilityBadgeClass, reviewFileUrl } from '../model'
import type { CapabilityEvidence } from '../model'

const { t } = useI18n()
const store = useStudioStore()
const spec = computed(() => store.project?.spec || null)
const matrix = computed(() => spec.value?.capabilityMatrix || [])
const floor = computed(() => (spec.value?.floorProjection || {}) as Record<string, unknown>)
const acceptance = computed(() => spec.value?.acceptancePlan || null)
const shot = computed(() => store.selectedShot)
const clauses = computed(() => shot.value?.capabilityClauses || [])
const evidence = computed<CapabilityEvidence[]>(() => store.project?.capabilityEvidence || [])

function evidenceFor(requirement: string): CapabilityEvidence | null {
  const row = requirement || ''
  return (
    evidence.value.find(item => {
      const req = item.requirement || ''
      if (req && (row.includes(req) || req.includes(row))) return true
      return item.id === 'P10_three_shots' && /三镜|三个镜头|three shots/i.test(row)
    }) || null
  )
}

function evidenceFile(item: CapabilityEvidence | null, file = 'report.md'): string {
  if (!store.project || !item?.assetId || !item.runDir) return ''
  return reviewFileUrl(store.project.id, item.assetId, item.runDir, file)
}

function evidenceLabel(item: CapabilityEvidence | null): string {
  if (!item) return ''
  const capability = item.capability === 'TEXT_ONLY_HIGH_RISK' ? 'HIGH_RISK' : item.capability
  const measured = item.evidenceLine || t('studio.spec.measuredStatus', { status: item.status })
  return `${capability} · ${measured}`
}

const floorRows = computed(() => {
  const data = floor.value || {}
  const rows: { key: string; label: string; value: string }[] = []
  for (const key of Object.keys(data)) {
    const value = data[key]
    if (value == null || value === '') continue
    rows.push({
      key,
      label: key,
      value: Array.isArray(value)
        ? value
            .map(item => (typeof item === 'object' ? JSON.stringify(item) : String(item)))
            .join(' · ')
        : typeof value === 'object'
          ? Object.entries(value as Record<string, unknown>)
              .map(([k, v]) => `${k}: ${typeof v === 'object' ? JSON.stringify(v) : v}`)
              .join(' · ')
          : String(value),
    })
  }
  return rows
})

const capabilityCaps = computed(() => spec.value?.capabilityVocabulary || {})
</script>

<template>
  <div v-if="spec" class="spec" data-testid="studio-spec">
    <div class="group">
      <h3 class="group__title">{{ t('studio.spec.sourceTitle') }}</h3>
      <p class="meta"><strong>{{ spec.specId }}</strong> · {{ spec.specVersion }} · {{ spec.status }}</p>
      <p class="meta mono">{{ spec.path }}</p>
      <p class="meta">
        sha256 {{ (spec.sha256 || '').slice(0, 16) }}… ·
        {{ t('studio.spec.imported', { at: spec.importedAt }) }}
      </p>
      <p class="meta">
        {{ t('studio.spec.bibleLock', {
          hash: spec.bible?.bible_hash || '—',
          lock: shot?.specRef?.lockId ? `${shot.specRef.lockId.slice(0, 16)}…` : '—',
        }) }}
      </p>
      <p class="meta mono">{{ t('studio.spec.contract', { schema: spec.contract?.shot_acceptance_schema }) }}</p>
    </div>

    <div class="group">
      <div class="group__head">
        <h3 class="group__title">{{ t('studio.spec.matrixTitle') }}</h3>
        <span class="hint">{{ t('studio.spec.matrixMeta', { count: matrix.length }) }}</span>
      </div>
      <table class="matrix">
        <thead>
          <tr>
            <th>{{ t('studio.spec.colRequirement') }}</th>
            <th>{{ t('studio.spec.colCapability') }}</th>
            <th>{{ t('studio.spec.colHandling') }}</th>
            <th>{{ t('studio.spec.colPost') }}</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="row in matrix" :key="row.requirement">
            <td>{{ row.requirement }}</td>
            <td>
              <span class="badge" :class="capabilityBadgeClass(row.capability)">{{ row.capability }}</span>
              <span class="why">{{ row.why }}</span>
              <span v-if="evidenceFor(row.requirement)" class="evidence">
                <span class="evidence__tag">
                  {{ evidenceLabel(evidenceFor(row.requirement)) }}
                </span>
                <a
                  v-if="evidenceFile(evidenceFor(row.requirement))"
                  class="evidence__link"
                  :href="evidenceFile(evidenceFor(row.requirement))"
                  target="_blank"
                  rel="noreferrer"
                >
                  {{ t('studio.spec.reviewReport') }}
                </a>
              </span>
            </td>
            <td>{{ row.generation_handling }}</td>
            <td>{{ row.post_fix }}</td>
          </tr>
        </tbody>
      </table>
      <details v-if="Object.keys(capabilityCaps).length" class="vocab">
        <summary>{{ t('studio.spec.vocabulary') }}</summary>
        <p v-for="(text, key) in capabilityCaps" :key="key" class="meta">
          <code>{{ key }}</code> {{ text }}
        </p>
      </details>
    </div>

    <div v-if="clauses.length" class="group">
      <h3 class="group__title">{{ t('studio.spec.clausesTitle') }}</h3>
      <ul class="clauses">
        <li v-for="clause in clauses" :key="clause.id">
          <span class="badge" :class="capabilityBadgeClass(clause.capability)">
            {{ clause.capability }}
          </span>
          <span>{{ clause.text }}</span>
        </li>
      </ul>
    </div>

    <div class="group">
      <h3 class="group__title">{{ t('studio.spec.floorTitle') }}</h3>
      <dl class="floor">
        <template v-for="row in floorRows" :key="row.key">
          <dt>{{ row.label }}</dt>
          <dd>{{ row.value }}</dd>
        </template>
      </dl>
    </div>

    <div class="group">
      <h3 class="group__title">{{ t('studio.spec.acceptanceTitle') }}</h3>
      <p class="meta">
        {{ t('studio.spec.acceptanceTool', { name: spec.reviewKit?.declared }) }}
        <strong :class="spec.reviewKit?.found ? 'ok' : 'warn'">
          {{ spec.reviewKit?.found ? t('studio.spec.kitFound') : t('studio.spec.kitMissing') }}
        </strong>
      </p>
      <p class="meta">{{ t('studio.spec.resolved', { path: spec.reviewKit?.resolved }) }}</p>
      <pre class="cmd">{{ acceptance?.command }}</pre>
      <p class="meta">{{ t('studio.spec.rule', { rule: acceptance?.rule }) }}</p>
      <details>
        <summary>{{ t('studio.spec.hardChecks', { count: acceptance?.hard_checks?.length || 0 }) }}</summary>
        <pre class="json">{{ JSON.stringify(acceptance?.hard_checks, null, 1) }}</pre>
      </details>
    </div>

    <div v-if="evidence.length" class="group">
      <div class="group__head">
        <h3 class="group__title">{{ t('studio.spec.evidenceTitle') }}</h3>
        <span class="hint">{{ t('studio.spec.evidenceMeta', { count: evidence.length }) }}</span>
      </div>
      <ul class="evidence-list">
        <li v-for="item in evidence" :key="item.id">
          <span class="evidence__tag">{{ evidenceLabel(item) }}</span>
          <span class="evidence__req">{{ item.requirement }}</span>
          <a
            v-if="evidenceFile(item)"
            class="evidence__link"
            :href="evidenceFile(item)"
            target="_blank"
            rel="noreferrer"
          >
            {{ t('studio.spec.evidenceReport') }}
          </a>
        </li>
      </ul>
      <p class="hint">
        {{ t('studio.spec.evidenceNote') }}
      </p>
    </div>

    <div v-if="spec.deliveryPrompt?.text" class="group">
      <h3 class="group__title">{{ t('studio.spec.deliveryTitle') }}</h3>
      <p class="meta">{{ spec.deliveryPrompt.note }}</p>
      <pre class="json">{{ spec.deliveryPrompt.text }}</pre>
    </div>
  </div>
  <p v-else class="empty">{{ t('studio.spec.empty') }}</p>
</template>

<style scoped>
.spec {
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
  justify-content: space-between;
  align-items: baseline;
}
.group__title {
  margin: 0;
  font-size: 11px;
  letter-spacing: 0.08em;
  text-transform: uppercase;
  color: var(--text-dim);
}
.meta {
  margin: 0;
  font-size: 11px;
  color: var(--text-muted);
  word-break: break-all;
}
.mono {
  font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
  font-size: 11px;
}
.matrix {
  width: 100%;
  border-collapse: collapse;
  font-size: 11px;
}
.matrix th {
  text-align: left;
  font-weight: 500;
  color: var(--text-dim);
  padding: 3px 4px;
  border-bottom: 1px solid var(--border);
}
.matrix td {
  padding: var(--sp-1);
  vertical-align: top;
  color: var(--text-muted);
  border-bottom: 1px solid color-mix(in srgb, var(--border) 60%, transparent);
}
.matrix td:first-child {
  color: var(--text);
  width: 22%;
}
.why {
  display: block;
  margin-top: 2px;
  color: var(--text-dim);
  font-size: 11px;
}
.evidence {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--sp-1);
  margin-top: 3px;
}
.evidence__tag {
  display: inline-block;
  padding: 0 var(--sp-1);
  border-radius: var(--radius-sm);
  font-size: 11px;
  color: var(--warn);
  background: color-mix(in srgb, var(--warn) 16%, transparent);
}
.evidence__link {
  font-size: 11px;
  color: var(--accent);
  text-decoration: underline;
}
.evidence-list {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
}
.evidence-list li {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: var(--sp-1);
  font-size: 11px;
  color: var(--text-muted);
}
.evidence__req {
  flex: 1;
  min-width: 0;
  color: var(--text-dim);
}
.badge {
  display: inline-block;
  padding: 0 var(--sp-1);
  border-radius: var(--radius-sm);
  font-size: 11px;
  letter-spacing: 0.02em;
  white-space: nowrap;
}
.cap--supported { color: var(--ok); background: color-mix(in srgb, var(--ok) 16%, transparent); }
.cap--partial { color: var(--warn); background: color-mix(in srgb, var(--warn) 16%, transparent); }
.cap--text { color: var(--text-muted); background: color-mix(in srgb, var(--text) 10%, transparent); }
.cap--risk { color: var(--warn); background: color-mix(in srgb, var(--warn) 22%, transparent); }
.cap--unsupported { color: var(--danger); background: color-mix(in srgb, var(--danger) 14%, transparent); }
.cap--post { color: var(--accent); background: color-mix(in srgb, var(--accent) 14%, transparent); }
.clauses {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
  font-size: 11px;
  color: var(--text-muted);
}
.clauses li {
  display: flex;
  gap: var(--sp-2);
  align-items: baseline;
}
.floor {
  margin: 0;
  display: grid;
  grid-template-columns: 96px 1fr;
  gap: 3px 8px;
  font-size: 11px;
  color: var(--text-muted);
}
.floor dt {
  color: var(--text-dim);
}
.floor dd {
  margin: 0;
  word-break: break-word;
}
.cmd,
.json {
  margin: 0;
  padding: var(--sp-2);
  border-radius: var(--radius-sm);
  background: var(--bg-elevated);
  border: 1px solid var(--border);
  font-size: 11px;
  line-height: 1.5;
  white-space: pre-wrap;
  word-break: break-all;
  color: var(--text-muted);
  max-height: 200px;
  overflow: auto;
}
.vocab summary,
details summary {
  font-size: 11px;
  color: var(--text-dim);
  cursor: pointer;
}
.ok { color: var(--ok); }
.warn { color: var(--warn); }
.hint {
  font-size: 11px;
  color: var(--text-dim);
}
.empty {
  padding: var(--sp-5);
  color: var(--text-dim);
  font-size: 12px;
}
</style>
