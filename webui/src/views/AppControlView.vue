<template>
  <div class="control-stage ac-stage">
    <header class="control-stage__header">
      <div class="control-stage__title-block">
        <h1 class="control-stage__title">{{ t('appControl.title') }}</h1>
        <p class="control-stage__subtitle">{{ t('appControl.subtitle') }}</p>
      </div>
      <div class="control-stage__actions">
        <button class="btn btn--ghost" type="button" data-testid="ac-refresh" @click="refresh">
          <Icon name="refresh" :size="16" /><span>{{ t('appControl.refreshInventory') }}</span>
        </button>
        <button class="btn btn--ghost" type="button" data-testid="ac-copy" @click="copyInventory">
          <Icon name="copy" :size="16" /><span>{{ t('appControl.copyInventory') }}</span>
        </button>
      </div>
    </header>

    <section class="ac-meta">
      <span class="ac-pill">{{ t('appControl.currentRoute') }} <code>{{ route.path }}</code></span>
      <span class="ac-pill">{{ t('appControl.interactiveElements') }} <strong>{{ elements.length }}</strong></span>
      <span class="ac-pill">{{ t('appControl.externalEntry') }} <code>window.MargueriteAppControl</code></span>
    </section>

    <div class="ac-grid">
      <section class="ac-panel">
        <div class="ac-panel__head">
          <h2 class="ac-panel__title">{{ t('appControl.elementList') }}</h2>
          <input
            v-model="filter"
            class="ac-input"
            type="search"
            :placeholder="t('appControl.filterPlaceholder')"
            data-testid="ac-filter"
          />
        </div>
        <div class="ac-table-wrap">
          <table class="ac-table" data-testid="ac-elements">
            <thead>
              <tr><th>{{ t('appControl.col.role') }}</th><th>{{ t('appControl.col.name') }}</th><th>{{ t('appControl.col.status') }}</th><th></th></tr>
            </thead>
            <tbody>
              <tr
                v-for="el in visibleElements"
                :key="el.selector"
                :class="{ 'is-selected': el.selector === selected }"
              >
                <td><code>{{ el.role }}</code></td>
                <td class="ac-name" :title="el.selector">{{ el.name || t('appControl.noName') }}</td>
                <td>
                  <span v-if="el.disabled" class="ac-badge ac-badge--warn">{{ t('appControl.disabled') }}</span>
                  <span v-else class="ac-badge">{{ t('appControl.clickable') }}</span>
                </td>
                <td class="ac-row-actions">
                  <button class="btn btn--sm btn--ghost" type="button" @click="select(el)">{{ t('appControl.details') }}</button>
                  <button class="btn btn--sm btn--ghost" type="button" @click="doClick(el)">{{ t('appControl.click') }}</button>
                </td>
              </tr>
              <tr v-if="!visibleElements.length">
                <td colspan="4" class="ac-empty">{{ t('appControl.emptyElements') }}</td>
              </tr>
            </tbody>
          </table>
        </div>
      </section>

      <section class="ac-panel">
        <h2 class="ac-panel__title">{{ t('appControl.selectedElement') }}</h2>
        <div v-if="selectedElement" class="ac-detail">
          <div class="ac-detail__row"><span>{{ t('appControl.col.role') }}</span><code>{{ selectedElement.role }}</code></div>
          <div class="ac-detail__row"><span>{{ t('appControl.col.name') }}</span><span>{{ selectedElement.name || t('appControl.noName') }}</span></div>
          <div class="ac-detail__row"><span>{{ t('appControl.selector') }}</span><code class="ac-ellipsis">{{ selectedElement.selector }}</code></div>
          <div class="ac-detail__row"><span>{{ t('appControl.position') }}</span><span>{{ selectedElement.rect.x }}, {{ selectedElement.rect.y }} · {{ selectedElement.rect.width }}×{{ selectedElement.rect.height }}</span></div>
          <div class="ac-detail__row" v-if="selectedElement.value !== undefined">
            <span>{{ t('appControl.currentValue') }}</span><span class="ac-ellipsis">{{ selectedElement.value }}</span>
          </div>
          <div class="ac-detail__actions">
            <button class="btn btn--sm btn--ghost" type="button" data-testid="ac-click" @click="doClick(selectedElement)">{{ t('appControl.click') }}</button>
            <button class="btn btn--sm btn--ghost" type="button" data-testid="ac-read" @click="doRead(selectedElement)">{{ t('appControl.read') }}</button>
          </div>
          <div class="ac-fill">
            <input v-model="fillValue" class="ac-input" type="text" :placeholder="t('appControl.fillPlaceholder')" data-testid="ac-fill-value" />
            <button class="btn btn--sm btn--primary" type="button" data-testid="ac-fill" @click="doFill">{{ t('appControl.fill') }}</button>
          </div>
        </div>
        <p v-else class="ac-empty">{{ t('appControl.emptySelected') }}</p>

        <h2 class="ac-panel__title ac-panel__title--spaced">{{ t('appControl.keys') }}</h2>
        <div class="ac-fill">
          <input v-model="keyValue" class="ac-input" type="text" :placeholder="t('appControl.keyPlaceholder')" data-testid="ac-key" />
          <label class="ac-check"><input v-model="keyCtrl" type="checkbox" /> Ctrl</label>
          <button class="btn btn--sm btn--ghost" type="button" data-testid="ac-press" @click="doPress">{{ t('appControl.send') }}</button>
        </div>
      </section>
    </div>

    <section class="ac-panel ac-scan">
      <div class="ac-panel__head">
        <h2 class="ac-panel__title">{{ t('appControl.fullScan') }}</h2>
        <div class="ac-scan__actions">
          <span class="ac-pill">{{ t('appControl.routes') }} <strong>{{ routes.length }}</strong></span>
          <button
            class="btn btn--primary"
            type="button"
            data-testid="ac-scan-start"
            :disabled="scan.running"
            @click="startScan"
          >
            <Icon :name="scan.running ? 'pause' : 'play'" :size="16" />
            <span>{{ scan.running ? t('appControl.scanning', { done: scan.entries.length, total: scan.total }) : t('appControl.startScan') }}</span>
          </button>
        </div>
      </div>
      <p class="ac-hint">{{ t('appControl.scanHint') }}</p>
      <div v-if="scan.entries.length" class="ac-scan__summary">
        <span class="ac-pill">{{ t('appControl.passed') }} <strong>{{ passedCount }}</strong></span>
        <span class="ac-pill">{{ t('appControl.failed') }} <strong>{{ scan.entries.length - passedCount }}</strong></span>
        <span class="ac-pill">{{ t('appControl.duration') }} <strong>{{ scanDuration }}</strong></span>
        <button class="btn btn--sm btn--ghost" type="button" data-testid="ac-scan-copy" @click="copyScan">
          <Icon name="copy" :size="14" /><span>{{ t('appControl.copyScan') }}</span>
        </button>
      </div>
      <!-- 失败路由置顶：巡检会跑几十个路由，失败行埋在长表里等于没报告 -->
      <div v-if="failedEntries.length" class="ac-failures" data-testid="ac-scan-failures">
        <div class="ac-failures__title">{{ t('appControl.failedRoutes', { count: failedEntries.length }) }}</div>
        <div v-for="entry in failedEntries" :key="entry.path" class="ac-failures__row">
          <code>{{ entry.path }}</code>
          <span>{{ [...entry.alerts, ...entry.errors][0] || t('appControl.unknownReason') }}</span>
        </div>
      </div>
      <div v-if="scan.entries.length" class="ac-table-wrap ac-table-wrap--full">
        <table class="ac-table" data-testid="ac-scan-results">
          <thead>
            <tr><th>{{ t('appControl.col.route') }}</th><th>{{ t('appControl.col.result') }}</th><th>{{ t('appControl.col.elements') }}</th><th>{{ t('appControl.col.issues') }}</th><th>{{ t('appControl.col.ms') }}</th></tr>
          </thead>
          <tbody>
            <tr v-for="entry in scan.entries" :key="entry.path">
              <td><code>{{ entry.path }}</code></td>
              <td>
                <span class="ac-badge" :class="entry.ok ? 'ac-badge--ok' : 'ac-badge--danger'">
                  {{ entry.ok ? t('appControl.pass') : t('appControl.fail') }}
                </span>
              </td>
              <td>{{ entry.elements }}</td>
              <td class="ac-name">
                <span v-if="!entry.alerts.length && !entry.errors.length">—</span>
                <span v-for="(msg, i) in [...entry.alerts, ...entry.errors]" :key="i" class="ac-issue">{{ msg }}</span>
              </td>
              <td>{{ entry.ms }} ms</td>
            </tr>
          </tbody>
        </table>
      </div>
      <p v-else class="ac-empty">{{ t('appControl.noScanResults') }}</p>
    </section>

    <section class="ac-panel">
      <div class="ac-panel__head">
        <h2 class="ac-panel__title">{{ t('appControl.actionLog') }}</h2>
        <button class="btn btn--sm btn--ghost" type="button" @click="actionLog.splice(0)">{{ t('appControl.clear') }}</button>
      </div>
      <pre class="ac-log" data-testid="ac-log">{{ actionLog.length ? actionLog.join('\n') : t('appControl.noActions') }}</pre>
    </section>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRoute, useRouter } from 'vue-router'
import Icon from '@/components/Icon.vue'
import {
  actionLog,
  clickTarget,
  fillTarget,
  listInteractiveElements,
  logAction,
  pressKey,
  readTarget,
  scanRoutes,
  scanState as scan,
  scannableRoutes,
  type AppControlElement,
} from '@/utils/appControl'

const route = useRoute()
const router = useRouter()
const { t } = useI18n()

const elements = ref<AppControlElement[]>([])
const filter = ref('')
const selected = ref('')
const fillValue = ref('')
const keyValue = ref('Enter')
const keyCtrl = ref(false)

const routes = computed(() => scannableRoutes(router))

const visibleElements = computed(() => {
  const needle = filter.value.trim().toLowerCase()
  if (!needle) return elements.value
  return elements.value.filter(el => (
    el.name.toLowerCase().includes(needle)
    || el.role.toLowerCase().includes(needle)
    || (el.testid || '').toLowerCase().includes(needle)
  ))
})

const selectedElement = computed(
  () => elements.value.find(el => el.selector === selected.value) || null,
)

const passedCount = computed(() => scan.entries.filter(entry => entry.ok).length)
const failedEntries = computed(() => scan.entries.filter(entry => !entry.ok))
const scanDuration = computed(() => {
  if (!scan.startedAt) return '—'
  const end = scan.finishedAt ?? Date.now()
  return `${((end - scan.startedAt) / 1000).toFixed(1)}s`
})

function log(message: string) {
  logAction(message)
}

function refresh() {
  elements.value = listInteractiveElements()
  if (selected.value && !elements.value.some(el => el.selector === selected.value)) {
    selected.value = ''
  }
}

function select(el: AppControlElement) {
  selected.value = el.selector
  fillValue.value = el.value ?? ''
}

function doClick(el: AppControlElement) {
  const result = clickTarget(el.selector)
  log(result.ok
    ? t('appControl.log.clickSuccess', { name: result.name || el.selector })
    : t('appControl.log.clickFailed', { error: result.error }))
  window.setTimeout(refresh, 180)
}

function doRead(el: AppControlElement) {
  const result = readTarget(el.selector)
  log(result.ok
    ? t('appControl.log.readResult', {
      name: result.name || el.selector,
      value: JSON.stringify(result.value ?? ''),
    })
    : t('appControl.log.readFailed', { error: result.error }))
}

function doFill() {
  if (!selectedElement.value) return
  const result = fillTarget(selectedElement.value.selector, fillValue.value)
  log(result.ok
    ? t('appControl.log.fillSuccess', {
      name: selectedElement.value.name || selectedElement.value.selector,
      value: JSON.stringify(result.value ?? ''),
    })
    : t('appControl.log.fillFailed', { error: result.error }))
  window.setTimeout(refresh, 120)
}

function doPress() {
  const result = pressKey(keyValue.value, keyCtrl.value ? ['ctrl'] : [])
  log(result.ok
    ? t('appControl.log.keysSent', { combo: `${keyCtrl.value ? 'Ctrl+' : ''}${keyValue.value}` })
    : t('appControl.log.keysFailed', { error: result.error }))
}

async function copyInventory() {
  const payload = JSON.stringify({ route: route.path, elements: elements.value }, null, 2)
  try {
    await navigator.clipboard.writeText(payload)
    log(t('appControl.log.copiedElements', { count: elements.value.length }))
  } catch (error) {
    log(t('appControl.log.copyFailed', { error: error instanceof Error ? error.message : String(error) }))
  }
}

async function copyScan() {
  const payload = JSON.stringify({
    scannedAt: scan.finishedAt ? new Date(scan.finishedAt).toISOString() : null,
    total: scan.entries.length,
    passed: passedCount.value,
    failed: failedEntries.value.map(entry => ({
      path: entry.path,
      alerts: entry.alerts,
      errors: entry.errors,
    })),
    entries: scan.entries,
  }, null, 2)
  try {
    await navigator.clipboard.writeText(payload)
    log(t('appControl.log.copiedScan', { count: scan.entries.length }))
  } catch (error) {
    log(t('appControl.log.copyFailed', { error: error instanceof Error ? error.message : String(error) }))
  }
}

async function startScan() {
  if (scan.running) return
  const entries = await scanRoutes(routes.value, path => router.push(path))
  const failed = entries.filter(entry => !entry.ok)
  // 巡检会停在最后一个路由，回到本页展示结果。
  await router.push('/app-control')
  refresh()
  if (failed.length) {
    log(t('appControl.log.scanAdvice', {
      routes: failed.map(entry => entry.path).join(t('appControl.listSeparator')),
    }))
  }
}

onMounted(refresh)
watch(() => route.fullPath, () => window.setTimeout(refresh, 260))
</script>

<style scoped>
.ac-stage {
  display: flex;
  flex-direction: column;
  gap: var(--sp-4);
  max-width: 1280px;
  margin: 0 auto;
  padding: 24px 28px;
}
.ac-meta {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
}
.ac-pill {
  padding: var(--sp-1) var(--sp-3);
  border: 1px solid var(--hairline);
  border-radius: var(--radius-pill, 999px);
  font-size: var(--fs-xs);
  color: var(--text-dim);
}
.ac-pill code {
  font-size: var(--fs-xs);
  color: var(--text);
}
.ac-grid {
  display: grid;
  grid-template-columns: minmax(0, 1.35fr) minmax(0, 1fr);
  gap: var(--sp-3);
}
.ac-panel {
  background: var(--card);
  border: 1px solid var(--hairline);
  border-radius: var(--radius-md);
  padding: var(--sp-4);
  min-width: 0;
}
.ac-panel__head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--sp-2);
  margin-bottom: var(--sp-3);
}
.ac-panel__title {
  margin: 0;
  font-size: var(--fs-xs);
  font-weight: 600;
  color: var(--text-dim);
}
.ac-panel__title--spaced {
  margin-top: var(--sp-4);
}
.ac-input {
  flex: 1;
  min-width: 0;
  padding: 7px 10px;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-sm);
  background: var(--bg);
  color: var(--text);
  font-size: var(--fs-xs);
}
.ac-input:focus {
  border-color: var(--accent);
  outline: none;
}
.ac-table-wrap {
  max-height: 420px;
  overflow: auto;
}
/* 巡检结果不内部滚动：失败行必须能被页面滚动到（表内滚动 + 长表 = 看不见的失败） */
.ac-table-wrap--full {
  max-height: none;
  overflow: visible;
}
.ac-failures {
  margin: 0 0 var(--sp-3);
  padding: var(--sp-3) var(--sp-3);
  border: 1px solid var(--danger);
  border-radius: var(--radius-sm);
  background: color-mix(in srgb, var(--danger) 8%, transparent);
}
.ac-failures__title {
  font-size: var(--fs-xs);
  font-weight: 600;
  color: var(--danger);
  margin-bottom: var(--sp-2);
}
.ac-failures__row {
  display: flex;
  gap: var(--sp-3);
  font-size: var(--fs-xs);
  padding: 2px 0;
}
.ac-failures__row code {
  flex: none;
  color: var(--text);
}
.ac-table {
  width: 100%;
  border-collapse: collapse;
  font-size: var(--fs-xs);
}
.ac-table th {
  position: sticky;
  top: 0;
  background: var(--card);
  color: var(--text-dim);
  font-weight: 600;
  text-align: left;
  padding: var(--sp-2) var(--sp-2);
  border-bottom: 1px solid var(--hairline);
}
.ac-table td {
  padding: var(--sp-1) var(--sp-2);
  border-bottom: 1px solid var(--hairline);
  vertical-align: top;
}
.ac-table tr.is-selected {
  background: color-mix(in srgb, var(--accent) 12%, transparent);
}
.ac-name {
  max-width: 320px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.ac-row-actions {
  display: flex;
  gap: var(--sp-2);
  white-space: nowrap;
}
.ac-badge {
  display: inline-block;
  padding: 1px 7px;
  border-radius: var(--radius-pill, 999px);
  border: 1px solid var(--hairline);
  font-size: var(--fs-2xs);
  color: var(--text-dim);
}
.ac-badge--ok {
  color: var(--ok);
  border-color: currentColor;
}
.ac-badge--warn {
  color: var(--warn);
  border-color: currentColor;
}
.ac-badge--danger {
  color: var(--danger);
  border-color: currentColor;
}
.ac-detail__row {
  display: flex;
  gap: var(--sp-3);
  padding: 3px 0;
  font-size: var(--fs-xs);
}
.ac-detail__row > span:first-child {
  width: 64px;
  flex: none;
  color: var(--text-dim);
}
.ac-detail__actions {
  display: flex;
  gap: var(--sp-2);
  margin: var(--sp-3) 0;
}
.ac-fill {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
}
.ac-check {
  display: inline-flex;
  align-items: center;
  gap: var(--sp-1);
  font-size: var(--fs-2xs);
  color: var(--text-dim);
}
.ac-ellipsis {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.ac-empty {
  margin: var(--sp-2) 0;
  font-size: var(--fs-xs);
  color: var(--text-dim);
}
.ac-hint {
  margin: 0 0 var(--sp-3);
  font-size: var(--fs-2xs);
  line-height: 1.6;
  color: var(--text-dim);
}
.ac-scan__actions {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
}
.ac-scan__summary {
  display: flex;
  gap: var(--sp-2);
  margin-bottom: var(--sp-3);
}
.ac-issue {
  display: block;
  color: var(--danger);
  font-size: var(--fs-2xs);
}
.ac-log {
  margin: 0;
  max-height: 200px;
  overflow: auto;
  padding: var(--sp-3);
  background: var(--bg);
  border-radius: var(--radius-sm);
  font-family: var(--font-mono, monospace);
  font-size: var(--fs-2xs);
  color: var(--text);
  white-space: pre-wrap;
}
@media (max-width: 1100px) {
  .ac-grid {
    grid-template-columns: 1fr;
  }
}
</style>
