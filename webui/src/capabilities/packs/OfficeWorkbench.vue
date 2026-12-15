<template>
  <div class="office" data-testid="office-workbench">
    <!-- 能力探测：依赖/字体缺失时先说清，不等到点了生成才失败 -->
    <p v-if="catalogError" class="office-alert is-error" data-testid="office-catalog-error">
      {{ catalogError }}
    </p>
    <p v-else-if="!catalog" class="office-hint">{{ t('packs.office.ui.loading') }}</p>
    <template v-else>
      <p v-if="!catalog.fonts.cjkReady" class="office-alert is-error">
        {{ t('packs.office.ui.noCjk', { paths: catalog.fonts.searched.join(', ') }) }}
      </p>
      <p v-else-if="missingDeps.length" class="office-alert is-error">
        {{ t('packs.office.ui.missingDeps', { deps: missingDeps.join(', ') }) }}
      </p>

      <!-- 1. 选模板 -->
      <section class="office-block">
        <header class="office-block__head">
          <span class="office-step">1</span>
          <h4>{{ t('packs.office.ui.stepTemplate') }}</h4>
          <span class="office-block__hint">{{ t('packs.office.ui.stepTemplateHint') }}</span>
        </header>
        <div class="office-templates">
          <button
            v-for="item in catalog.templates"
            :key="item.id"
            type="button"
            class="office-template"
            :class="{ 'is-active': item.id === templateId }"
            :data-testid="`office-template-${item.id}`"
            @click="selectTemplate(item.id)"
          >
            <span class="office-template__swatches">
              <i :style="{ background: hex(item.palette.darkBg) }"></i>
              <i :style="{ background: hex(item.palette.primary) }"></i>
              <i :style="{ background: hex(item.palette.accent) }"></i>
            </span>
            <span class="office-template__label">{{ item.label }}</span>
            <span class="office-template__desc">{{ item.description }}</span>
            <span class="office-template__font">{{ item.typeScale.cjk }} · {{ item.typeScale.latin }}</span>
          </button>
        </div>
      </section>

      <!-- 2. 选格式 -->
      <section class="office-block">
        <header class="office-block__head">
          <span class="office-step">2</span>
          <h4>{{ t('packs.office.ui.stepFormat') }}</h4>
        </header>
        <div class="office-formats" role="tablist">
          <button
            v-for="format in formats"
            :key="format"
            type="button"
            role="tab"
            class="office-format"
            :class="{ 'is-active': format === activeFormat }"
            :aria-selected="format === activeFormat"
            :data-testid="`office-format-${format}`"
            @click="selectFormat(format)"
          >
            {{ formatLabel(format) }}
          </button>
        </div>
      </section>

      <!-- 3. 填内容 -->
      <section class="office-block">
        <header class="office-block__head">
          <span class="office-step">3</span>
          <h4>{{ t('packs.office.ui.stepContent') }}</h4>
          <button type="button" class="office-link" data-testid="office-load-sample" @click="reloadSample()">
            {{ t('packs.office.ui.reloadSample') }}
          </button>
        </header>
        <label class="office-field">
          <span>{{ t('packs.office.ui.title') }}</span>
          <input
            class="control-input"
            :value="String(params.title ?? '')"
            :placeholder="t('packs.office.ui.titlePlaceholder')"
            data-testid="office-title"
            @input="setParam('title', ($event.target as HTMLInputElement).value)"
          />
        </label>
        <label class="office-field">
          <span>{{ t('packs.office.ui.subtitle') }}</span>
          <input
            class="control-input"
            :value="String(params.subtitle ?? '')"
            :placeholder="t('packs.office.ui.subtitlePlaceholder')"
            data-testid="office-subtitle"
            @input="setParam('subtitle', ($event.target as HTMLInputElement).value)"
          />
        </label>
        <label class="office-field">
          <span>{{ t('packs.office.ui.outline') }}</span>
          <textarea
            class="control-input office-outline"
            rows="6"
            :value="String(params.outline ?? '')"
            :placeholder="t('packs.office.ui.outlinePlaceholder')"
            data-testid="office-outline"
            @input="setParam('outline', ($event.target as HTMLTextAreaElement).value)"
          />
        </label>
        <p class="office-hint">{{ t('packs.office.ui.outlineHint') }}</p>
      </section>

      <!-- 4. 预览 + 生成 -->
      <div class="office-actions">
        <button type="button" class="btn btn--ghost" :disabled="busy" data-testid="office-preview" @click="onPreview">
          {{ previewing ? t('packs.office.ui.previewing') : t('packs.office.ui.preview') }}
        </button>
        <button type="button" class="btn btn--primary" :disabled="busy" data-testid="office-generate" @click="onGenerate">
          {{ generating ? t('packs.office.ui.generating') : t('packs.office.ui.generate') }}
        </button>
      </div>

      <!-- 错误：带错误码与修复建议 -->
      <section v-if="failure" class="office-alert is-error" data-testid="office-error">
        <strong>{{ failure.code }}</strong>
        <p>{{ failure.message }}</p>
        <p v-if="failure.remedy" class="office-alert__remedy">
          {{ t('packs.office.ui.remedy', { hint: failure.remedy }) }}
        </p>
      </section>

      <!-- 结构预览 -->
      <section v-if="preview" class="office-preview" data-testid="office-preview-panel">
        <header class="office-preview__head">
          <h4>{{ t('packs.office.ui.previewTitle') }}</h4>
          <span>{{ previewLabel }}</span>
        </header>
        <p class="office-hint">{{ t('packs.office.ui.previewNote') }}</p>

        <div v-if="preview.outline.kind === 'slides'" class="office-slides">
          <article
            v-for="slide in preview.outline.slides"
            :key="slide.index"
            class="office-slide"
            :class="`is-${slideLayoutTone(slide.layout)}`"
            :style="slideStyle(slide.layout)"
          >
            <span class="office-slide__no">{{ String(slide.index).padStart(2, '0') }}</span>
            <span class="office-slide__layout">{{ slide.layout.toUpperCase() }}</span>
            <h5>{{ slide.title || t('packs.office.ui.untitled') }}</h5>
            <p v-if="slide.subtitle" class="office-slide__sub">{{ slide.subtitle }}</p>
            <ul v-if="slideBullets(slide).length" class="office-slide__list">
              <li v-for="(item, i) in slideBullets(slide)" :key="i">{{ item }}</li>
            </ul>
            <div v-if="slideChart(slide)" class="office-spark">
              <i
                v-for="(value, i) in slideChart(slide)!.values"
                :key="i"
                :style="{ height: sparkHeight(slideChart(slide)!, value) }"
              ></i>
            </div>
          </article>
        </div>

        <ol v-else-if="preview.outline.kind === 'blocks'" class="office-blocks">
          <li v-for="(block, index) in preview.outline.blocks" :key="index" :class="`is-${block.kind}`">
            <span class="office-blocks__kind">{{ block.kind.slice(0, 5).toUpperCase() }}</span>
            <span v-if="block.text" class="office-blocks__text">{{ block.text }}</span>
            <span v-else-if="block.kind === 'toc'" class="office-blocks__text">{{ t('packs.office.ui.tocAuto') }}</span>
            <span v-else-if="block.kind === 'table'" class="office-blocks__text">
              {{ t('packs.office.ui.tableMeta', { rows: block.rows, columns: block.columns, head: (block.head || []).join(' / ') }) }}
            </span>
            <span v-else-if="block.kind === 'chart'" class="office-blocks__text">
              {{ (block.chartType || '').toUpperCase() }} · {{ block.title }} · {{ t('packs.office.ui.chartMeta', { count: (block.categories || []).length }) }}
            </span>
            <span v-else-if="block.kind === 'list'" class="office-blocks__text">
              {{ (block.items || []).slice(0, 3).join(' / ') }}
            </span>
            <span v-else-if="block.kind === 'metric'" class="office-blocks__text">
              {{ t('packs.office.ui.metricMeta', { count: block.count }) }}
            </span>
            <span v-else-if="block.kind === 'image'" class="office-blocks__text">{{ block.caption }}</span>
          </li>
        </ol>

        <div v-else class="office-sheets">
          <article v-for="sheet in preview.outline.sheets" :key="sheet.name" class="office-sheet">
            <header>
              <strong>{{ sheet.name }}</strong>
              <span>{{ t('packs.office.ui.sheetMeta', { rows: sheet.rows, formulas: sheet.formulas, charts: sheet.charts, rules: sheet.conditionalFormats }) }}</span>
            </header>
            <table>
              <thead>
                <tr>
                  <th v-for="column in sheet.columns" :key="column">{{ column }}</th>
                </tr>
              </thead>
              <tbody>
                <tr v-for="(row, rowIndex) in sheet.sample" :key="rowIndex">
                  <td v-for="(cell, cellIndex) in row" :key="cellIndex" :class="{ 'is-formula': cell.startsWith('=') }">
                    {{ cell }}
                  </td>
                </tr>
              </tbody>
            </table>
          </article>
        </div>
      </section>

      <!-- 生成结果 -->
      <section v-if="generated" class="office-result" data-testid="office-result">
        <header class="office-result__head">
          <h4>{{ generated.name }}</h4>
          <span>{{ readoutLine }}</span>
        </header>
        <p class="office-result__path" :title="generated.path">{{ generated.path }}</p>
        <ul v-if="generated.warnings.length" class="office-warnings">
          <li v-for="warning in generated.warnings" :key="warning">{{ warning }}</li>
        </ul>
        <div class="office-result__actions">
          <button type="button" class="btn btn--ghost" data-testid="office-reveal" @click="reveal('reveal')">
            {{ t('packs.office.ui.reveal') }}
          </button>
          <button type="button" class="btn btn--ghost" data-testid="office-open" @click="reveal('open')">
            {{ t('packs.office.ui.open') }}
          </button>
          <button
            v-if="generated.downloadUrl"
            type="button"
            class="btn btn--ghost"
            data-testid="office-download"
            @click="download()"
          >
            {{ t('packs.office.ui.download') }}
          </button>
        </div>
        <p v-if="revealNote" class="office-hint" data-testid="office-reveal-note">{{ revealNote }}</p>
      </section>
    </template>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useCapabilityPacks } from '@/capabilities/packs/store'
import {
  OFFICE_FORMATS,
  OfficeApiError,
  buildSpec,
  formatBytes,
  loadSample,
  officeApi,
  type OfficeBlockPreview,
  type OfficeCatalog,
  type OfficeFormat,
  type OfficePreview,
  type OfficeSlidePreview,
  type OfficeSpec,
} from '@/capabilities/packs/office'

const props = defineProps<{ sessionKey?: string; projectPath?: string }>()

const { t } = useI18n()
const packs = useCapabilityPacks()
const params = computed(() => packs.state.value.params)
const activeFormat = computed(() => packs.state.value.activeActionId as OfficeFormat)
const formats = computed<OfficeFormat[]>(() => {
  const declared = packs.activePack.value.actions.map(action => action.id)
  return OFFICE_FORMATS.filter(format => declared.includes(format))
})
const templateId = computed(() => String(params.value.template || 'formal-report'))

const catalog = ref<OfficeCatalog | null>(null)
const catalogError = ref('')
const sample = ref<OfficeSpec | null>(null)
const preview = ref<OfficePreview | null>(null)
const previewing = ref(false)
const generating = ref(false)
const revealNote = ref('')
const failure = ref<{ code: string; message: string; remedy?: string } | null>(null)

const currentTemplate = computed(
  () => catalog.value?.templates.find(item => item.id === templateId.value) ?? null,
)
const missingDeps = computed(() => {
  const deps = catalog.value?.dependencies ?? {}
  return Object.entries(deps)
    .filter(([, value]) => !value.available)
    .map(([name]) => name)
})
const busy = computed(() => previewing.value || generating.value)

const generated = computed(() => {
  const result = packs.state.value.result
  if (!result?.office) return null
  return result.office
})

const previewLabel = computed(() => {
  const outline = preview.value?.outline
  if (!outline) return ''
  if (outline.kind === 'slides') return t('packs.office.ui.pages', { count: outline.count })
  if (outline.kind === 'blocks') return t('packs.office.ui.blocks', { count: outline.count })
  return t('packs.office.ui.sheetsCount', { count: outline.count })
})

const readoutLine = computed(() => {
  const item = generated.value
  if (!item) return ''
  const parts: string[] = []
  const metrics = item.metrics || {}
  const slides = metrics.slides
  const sheets = metrics.sheets
  const tables = metrics.tables
  const formulas = metrics.formulas
  const charts = metrics.charts
  if (typeof slides === 'number') parts.push(t('packs.office.ui.pages', { count: slides }))
  if (typeof sheets === 'number') parts.push(t('packs.office.ui.sheetsCount', { count: sheets }))
  if (typeof tables === 'number') parts.push(t('packs.office.ui.tablesCount', { count: tables }))
  if (typeof formulas === 'number') parts.push(t('packs.office.ui.formulasCount', { count: formulas }))
  if (typeof charts === 'number') parts.push(t('packs.office.ui.chartsCount', { count: charts }))
  parts.push(formatBytes(item.bytes))
  parts.push(`${item.elapsedMs} ms`)
  return parts.join(' · ')
})

function setParam(key: string, value: string) {
  packs.setParam(key, value)
}

function hex(value: string): string {
  return value.startsWith('#') ? value : `#${value}`
}

function selectTemplate(id: string) {
  if (id === templateId.value) return
  setParam('template', id)
  void reloadSample()
}

function selectFormat(format: OfficeFormat) {
  if (format === activeFormat.value) return
  packs.selectAction(format)
  void reloadSample()
}

async function loadCatalog() {
  try {
    catalog.value = await officeApi.catalog()
    catalogError.value = ''
  } catch (error) {
    catalogError.value = t('packs.office.ui.catalogFailed', {
      reason: error instanceof OfficeApiError ? error.message : String(error),
    })
  }
}

async function reloadSample() {
  try {
    sample.value = await loadSample(templateId.value, activeFormat.value)
    preview.value = null
    if (sample.value?.title && !String(params.value.title || '').trim()) {
      setParam('title', String(sample.value.title))
    }
    if (sample.value?.subtitle && !String(params.value.subtitle || '').trim()) {
      setParam('subtitle', String(sample.value.subtitle))
    }
  } catch (error) {
    sample.value = null
    catalogError.value = t('packs.office.ui.sampleFailed', {
      reason: error instanceof Error ? error.message : String(error),
    })
  }
}

function currentSpec(): OfficeSpec {
  const spec = buildSpec(activeFormat.value, params.value, sample.value)
  spec.sessionKey = props.sessionKey || ''
  spec.projectPath = props.projectPath || ''
  return spec
}

async function onPreview() {
  previewing.value = true
  failure.value = null
  try {
    preview.value = await officeApi.preview({ ...currentSpec() })
  } catch (error) {
    preview.value = null
    failure.value = toFailure(error)
  } finally {
    previewing.value = false
  }
}

async function onGenerate() {
  generating.value = true
  failure.value = null
  revealNote.value = ''
  try {
    const result = await packs.run({ sessionKey: props.sessionKey, projectPath: props.projectPath })
    if (!result?.ok) {
      failure.value = {
        code: result?.code || 'FAILED',
        message: result?.error || t('packs.office.ui.generateFailed'),
        remedy: result?.remedy,
      }
    }
  } catch (error) {
    failure.value = toFailure(error)
  } finally {
    generating.value = false
  }
}

function toFailure(error: unknown): { code: string; message: string; remedy?: string } {
  if (error instanceof OfficeApiError) {
    return {
      code: error.body?.code || `HTTP_${error.status}`,
      message: error.body?.error || error.message,
      remedy: error.body?.remedy,
    }
  }
  return { code: 'OFFICE_FAILED', message: error instanceof Error ? error.message : String(error) }
}

async function reveal(action: 'reveal' | 'open') {
  const item = generated.value
  if (!item) return
  revealNote.value = ''
  try {
    const response = await officeApi.reveal(item.path, action)
    revealNote.value =
      action === 'reveal'
        ? t('packs.office.ui.revealed', { folder: response.folder })
        : t('packs.office.ui.opened', { name: item.name })
  } catch (error) {
    revealNote.value = t('packs.office.ui.revealFailed', {
      reason: error instanceof OfficeApiError ? error.message : String(error),
    })
  }
}

function download() {
  const item = generated.value
  if (!item?.downloadUrl) return
  const anchor = document.createElement('a')
  anchor.href = item.downloadUrl
  anchor.download = item.name
  anchor.rel = 'noopener'
  anchor.click()
}

function formatLabel(format: OfficeFormat): string {
  return format === 'pptx' ? 'PPT' : format === 'docx' ? 'Word' : 'Excel'
}

function slideLayoutTone(layout: string): 'dark' | 'light' {
  return ['cover', 'section', 'quote', 'end'].includes(layout) ? 'dark' : 'light'
}

function slideStyle(layout: string): Record<string, string> {
  const palette = currentTemplate.value?.palette
  if (!palette) return {}
  if (slideLayoutTone(layout) === 'dark') {
    return { background: hex(palette.darkBg), color: hex(palette.darkInk) }
  }
  return { background: hex(palette.bg), color: hex(palette.ink), borderColor: hex(palette.border) }
}

function slideBullets(slide: OfficeSlidePreview): string[] {
  const bullets: string[] = []
  for (const block of slide.blocks) {
    if (block.kind === 'list' && Array.isArray(block.items)) {
      bullets.push(...block.items.map(item => String(item)).slice(0, 5))
    } else if (block.kind === 'paragraph' && block.text) {
      bullets.push(block.text)
    } else if (block.kind === 'metric' && Array.isArray(block.items)) {
      bullets.push(
        ...(block.items as Array<{ label: string; value: string }>)
          .slice(0, 4)
          .map(item => `${item.label} ${item.value}`),
      )
    }
  }
  return bullets.slice(0, 6)
}

function slideChart(slide: OfficeSlidePreview): { values: number[] } | null {
  const block = slide.blocks.find((item: OfficeBlockPreview) => item.kind === 'chart')
  const series = block?.series?.[0]
  return series && Array.isArray(series.values) ? series : null
}

function sparkHeight(chart: { values: number[] }, value: number): string {
  const max = Math.max(...chart.values, 1)
  return `${Math.max(6, Math.round((value / max) * 100))}%`
}

watch(
  () => [templateId.value, activeFormat.value],
  () => {
    preview.value = null
  },
)

onMounted(() => {
  void loadCatalog()
  void reloadSample()
})
</script>

<style scoped>
.office {
  display: flex;
  flex-direction: column;
  gap: var(--sp-3);
}

.office-block {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
}

.office-block__head {
  align-items: baseline;
  display: flex;
  gap: var(--sp-2);
}

.office-block__head h4 {
  font-size: var(--fs-sm);
  font-weight: 600;
  margin: 0;
}

.office-block__hint {
  color: var(--text-muted);
  font-size: var(--fs-2xs);
}

.office-step {
  align-items: center;
  background: var(--bg-elevated);
  border-radius: var(--radius-full);
  color: var(--text-muted);
  display: inline-flex;
  font-size: var(--fs-2xs);
  height: 16px;
  justify-content: center;
  width: 16px;
}

.office-templates {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
}

.office-template {
  background: var(--bg-surface);
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  cursor: pointer;
  display: grid;
  gap: 2px var(--sp-2);
  grid-template-columns: 40px 1fr;
  grid-template-rows: auto auto auto;
  padding: var(--sp-2);
  text-align: left;
}

.office-template.is-active {
  border-color: var(--accent);
  box-shadow: 0 0 0 1px var(--accent) inset;
}

.office-template__swatches {
  display: flex;
  gap: 2px;
  grid-row: 1 / span 3;
}

.office-template__swatches i {
  border-radius: var(--radius-sm);
  flex: 1;
}

.office-template__label {
  font-size: var(--fs-sm);
  font-weight: 600;
}

.office-template__desc {
  color: var(--text-muted);
  font-size: var(--fs-2xs);
  line-height: 1.45;
}

.office-template__font {
  color: var(--text-muted);
  font-size: var(--fs-2xs);
  opacity: 0.75;
}

.office-formats {
  background: var(--bg-surface);
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  display: flex;
  padding: 2px;
}

.office-format {
  background: transparent;
  border: 0;
  border-radius: var(--radius-sm);
  color: var(--text-muted);
  cursor: pointer;
  flex: 1;
  font-size: var(--fs-xs);
  padding: var(--sp-1) 0;
}

.office-format.is-active {
  background: var(--bg-elevated);
  color: var(--text);
  font-weight: 600;
}

.office-field {
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
}

.office-field > span {
  color: var(--text-muted);
  font-size: var(--fs-2xs);
}

.office-outline {
  font-family: var(--font-mono, monospace);
  font-size: var(--fs-2xs);
  line-height: 1.6;
  resize: vertical;
}

.office-hint {
  color: var(--text-muted);
  font-size: var(--fs-2xs);
  line-height: 1.55;
  margin: 0;
}

.office-hint code {
  background: var(--bg-elevated);
  border-radius: var(--radius-sm);
  padding: 0 3px;
}

.office-link {
  background: transparent;
  border: 0;
  color: var(--accent);
  cursor: pointer;
  font-size: var(--fs-2xs);
  margin-left: auto;
  padding: 0;
}

.office-actions {
  display: flex;
  gap: var(--sp-2);
}

.office-actions .btn {
  flex: 1;
}

.office-alert {
  border-radius: var(--radius-md);
  font-size: var(--fs-2xs);
  line-height: 1.55;
  margin: 0;
  padding: var(--sp-2) var(--sp-3);
}

.office-alert.is-error {
  background: color-mix(in srgb, var(--danger) 12%, transparent);
  border: 1px solid color-mix(in srgb, var(--danger) 38%, transparent);
  color: var(--text);
}

.office-alert strong {
  font-family: var(--font-mono, monospace);
  font-size: var(--fs-2xs);
}

.office-alert__remedy {
  color: var(--text-muted);
  margin: var(--sp-1) 0 0;
}

.office-preview {
  border-top: 1px solid var(--border);
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  padding-top: var(--sp-2);
}

.office-preview__head {
  align-items: baseline;
  display: flex;
  justify-content: space-between;
}

.office-preview__head h4 {
  font-size: var(--fs-sm);
  margin: 0;
}

.office-preview__head span {
  color: var(--text-muted);
  font-size: var(--fs-2xs);
}

.office-slides {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
}

.office-slide {
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  min-height: 96px;
  padding: var(--sp-2);
  position: relative;
}

.office-slide__no {
  font-size: var(--fs-2xs);
  opacity: 0.55;
}

.office-slide__layout {
  font-size: var(--fs-2xs);
  margin-left: var(--sp-1);
  opacity: 0.55;
}

.office-slide h5 {
  font-size: var(--fs-sm);
  font-weight: 600;
  margin: 4px 0 2px;
}

.office-slide__sub {
  font-size: var(--fs-2xs);
  margin: 0;
  opacity: 0.75;
}

.office-slide__list {
  font-size: var(--fs-2xs);
  line-height: 1.6;
  margin: var(--sp-1) 0 0;
  padding-left: var(--sp-4);
}

.office-spark {
  align-items: flex-end;
  display: flex;
  gap: 3px;
  height: 26px;
  margin-top: var(--sp-2);
}

.office-spark i {
  background: currentColor;
  border-radius: var(--radius-sm) var(--radius-sm) 0 0;
  flex: 1;
  opacity: 0.5;
}

.office-blocks {
  display: flex;
  flex-direction: column;
  gap: 3px;
  list-style: none;
  margin: 0;
  padding: 0;
}

.office-blocks li {
  align-items: baseline;
  display: flex;
  font-size: var(--fs-2xs);
  gap: var(--sp-2);
  line-height: 1.5;
}

.office-blocks li.is-heading {
  font-weight: 600;
}

.office-blocks li.is-toc,
.office-blocks li.is-divider {
  opacity: 0.6;
}

.office-blocks__kind {
  background: var(--bg-elevated);
  border-radius: var(--radius-sm);
  color: var(--text-muted);
  flex: 0 0 30px;
  font-size: 11px;
  padding: 0 3px;
  text-align: center;
}

.office-blocks__text {
  flex: 1;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.office-sheets {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
}

.office-sheet header {
  align-items: baseline;
  display: flex;
  gap: var(--sp-2);
  justify-content: space-between;
}

.office-sheet header span {
  color: var(--text-muted);
  font-size: var(--fs-2xs);
}

.office-sheet table {
  border-collapse: collapse;
  font-size: 11px;
  margin-top: var(--sp-1);
  width: 100%;
}

.office-sheet th,
.office-sheet td {
  border-bottom: 1px solid var(--border);
  max-width: 90px;
  overflow: hidden;
  padding: 3px 4px;
  text-align: left;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.office-sheet th {
  color: var(--text-muted);
  font-weight: 600;
}

.office-sheet td.is-formula {
  color: var(--accent);
  font-family: var(--font-mono, monospace);
}

.office-result {
  border-top: 1px solid var(--border);
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  padding-top: var(--sp-2);
}

.office-result__head {
  align-items: baseline;
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-1) var(--sp-2);
}

.office-result__head h4 {
  font-size: var(--fs-sm);
  margin: 0;
}

.office-result__head span {
  color: var(--text-muted);
  font-size: var(--fs-2xs);
}

.office-result__path {
  color: var(--text-muted);
  font-family: var(--font-mono, monospace);
  font-size: 11px;
  margin: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.office-warnings {
  color: var(--warn);
  font-size: var(--fs-2xs);
  line-height: 1.5;
  margin: 0;
  padding-left: var(--sp-4);
}

.office-result__actions {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-1);
}
</style>


