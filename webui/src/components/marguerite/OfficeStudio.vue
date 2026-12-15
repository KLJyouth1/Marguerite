<!-- OfficeStudio.vue — Marguerite Office mode.
     Vue 3 <script setup>, typed TypeScript, CSS only, no external assets.
     Three document types in one studio, each with its own layout,
     typography and accent. Exports are honest: .md / .html download the
     local document model in-browser (real download); .docx / .pptx go
     through the wired office-docs pack (useCapabilityPacks().run() →
     /api/office/generate, pyengine generates real OOXML) and download
     the real file when the gateway returns a download link — otherwise
     the real server path is reported and nothing is faked. Failure shows
     the pack's own error code + remedy. .docx / .pptx first ask via an
     approval card; .md / .html stay direct. See README.md in this directory. -->
<template>
  <section
    :class="['office', `office--${docType}`]"
    data-testid="office-studio"
    aria-label="Office studio"
  >
    <!-- ── Header + type switcher ───────────────────────────────── -->
    <header class="office__header">
      <div>
        <h2>Office</h2>
        <p class="office__subtitle">Documents, decks and papers — one studio</p>
      </div>
      <div class="office__switcher" data-testid="doc-type-switcher" role="group" aria-label="Document type">
        <button
          v-for="type in docTypes"
          :key="type.id"
          type="button"
          :data-testid="`doc-type-${type.id}`"
          :class="['office__type-btn', { 'office__type-btn--active': type.id === docType }]"
          :aria-pressed="type.id === docType"
          @click="switchDocType(type.id)"
        >
          {{ type.label }}
        </button>
      </div>
    </header>

    <!-- Status line (ref #2): one sentence is the only status outlet.
         Deliveries below are level 3; the document itself is level 4. -->
    <p class="office__status" data-testid="office-status" role="status">{{ officeStatus }}</p>

    <!-- ── Enterprise document ──────────────────────────────────── -->
    <div v-if="docType === 'enterprise'" class="office__panel office__panel--enterprise" data-testid="panel-enterprise">
      <article class="doc doc--enterprise">
        <header class="doc__cover">
          <p class="doc__kicker">Marguerite · Enterprise</p>
          <input v-model="enterprise.title" data-testid="enterprise-title" class="doc__title-input" aria-label="Document title" />
          <input v-model="enterprise.subtitle" class="doc__subtitle-input" aria-label="Document subtitle" />
          <p class="doc__meta">{{ enterprise.author }} · {{ enterprise.date }}</p>
        </header>

        <nav class="doc__toc" aria-label="Table of contents">
          <h3>Contents</h3>
          <ol>
            <li v-for="(heading, i) in enterprise.headings" :key="i">
              {{ i + 1 }}. {{ heading }}
            </li>
          </ol>
        </nav>

        <section v-for="(heading, i) in enterprise.headings" :key="i" class="doc__section">
          <h3>{{ i + 1 }}. {{ heading }}</h3>
          <p>Draft body text for “{{ heading }}” — edit in the studio; the export below carries exactly what is on this page.</p>
        </section>

        <section class="doc__section" aria-label="Summary table">
          <h3>Summary</h3>
          <table class="doc__table">
            <thead><tr><th>Item</th><th>Detail</th></tr></thead>
            <tbody>
              <tr v-for="(row, i) in enterprise.tableRows" :key="i">
                <td><input v-model="row.item" :aria-label="`Summary item ${i + 1}`" /></td>
                <td><input v-model="row.detail" :aria-label="`Summary detail ${i + 1}`" /></td>
              </tr>
            </tbody>
          </table>
          <button type="button" class="office__small-btn" @click="enterprise.tableRows.push({ item: 'New item', detail: '' })">
            + Add row
          </button>
        </section>

        <footer class="doc__signoff">
          <p>Sign-off</p>
          <input v-model="enterprise.signOffName" data-testid="enterprise-signoff-name" aria-label="Sign-off name" />
          <input v-model="enterprise.signOffRole" aria-label="Sign-off role" />
        </footer>
      </article>
    </div>

    <!-- ── Competition PPT ──────────────────────────────────────── -->
    <div v-if="docType === 'deck'" class="office__panel office__panel--deck" data-testid="panel-deck">
      <div class="deck">
        <div class="deck__canvas" data-testid="slide-canvas" :data-slide-kind="currentSlide.kind">
          <p class="deck__kind">{{ slideKindLabel(currentSlide.kind) }}</p>
          <h3 class="deck__slide-title">{{ currentSlide.title }}</h3>
          <ul v-if="currentSlide.kind !== 'chart'" class="deck__bullets">
            <li v-for="(bullet, i) in currentSlide.bullets" :key="i">{{ bullet }}</li>
          </ul>
          <div v-if="currentSlide.kind === 'chart'" class="deck__chart" aria-label="Chart">
            <div v-for="bar in currentSlide.chart" :key="bar.label" class="deck__bar-row">
              <span class="deck__bar-label">{{ bar.label }}</span>
              <span class="deck__bar-track"><span class="deck__bar-fill" :style="{ width: `${bar.value}%` }" /></span>
              <span class="deck__bar-value">{{ bar.value }}%</span>
            </div>
          </div>
          <p class="deck__slide-no">Slide {{ currentSlideIndex + 1 }} / {{ deckSlides.length }}</p>
        </div>

        <div class="deck__controls">
          <div class="deck__thumbs" role="group" aria-label="Slides">
            <button
              v-for="(slide, i) in deckSlides"
              :key="slide.id"
              type="button"
              :data-testid="`slide-${i}`"
              :class="['deck__thumb', { 'deck__thumb--active': i === currentSlideIndex }]"
              @click="currentSlideIndex = i"
            >
              {{ i + 1 }} · {{ slideKindLabel(slide.kind) }}
            </button>
          </div>

          <label class="deck__notes-label" for="speaker-notes">Speaker notes</label>
          <textarea
            id="speaker-notes"
            v-model="currentSlide.notes"
            data-testid="speaker-notes"
            class="deck__notes"
            rows="3"
            aria-label="Speaker notes for current slide"
          />

          <div class="deck__timer" data-testid="rehearsal-timer">
            <span>Rehearsal</span>
            <strong>{{ formattedTime }}</strong>
            <button v-if="!rehearsalRunning" type="button" data-testid="timer-start" class="office__small-btn" @click="startRehearsal">Start</button>
            <button v-else type="button" data-testid="timer-stop" class="office__small-btn" @click="stopRehearsal">Stop</button>
            <button type="button" data-testid="timer-reset" class="office__small-btn" @click="resetRehearsal">Reset</button>
          </div>
        </div>
      </div>
    </div>

    <!-- ── Scientific paper ─────────────────────────────────────── -->
    <div v-if="docType === 'paper'" class="office__panel office__panel--paper" data-testid="panel-paper">
      <article class="doc doc--paper">
        <header class="paper__head">
          <input v-model="paper.title" data-testid="paper-title" class="paper__title-input" aria-label="Paper title" />
          <p class="paper__authors">{{ paper.authors }}</p>
        </header>

        <section class="paper__abstract">
          <h3>Abstract</h3>
          <textarea v-model="paper.abstract" data-testid="paper-abstract" rows="3" aria-label="Abstract" />
        </section>

        <section v-for="section in paperSections" :key="section.key" class="paper__section">
          <h3>{{ section.label }}</h3>
          <textarea v-model="paper[section.key]" :data-testid="`paper-${section.key}`" rows="4" :aria-label="section.label" />
        </section>

        <section class="paper__figures" aria-label="Figures and tables">
          <h3>Figures &amp; tables</h3>
          <ul>
            <li v-for="(figure, i) in paper.figures" :key="`fig-${i}`">
              <strong>{{ figureLabel(i) }}</strong> — {{ figure.caption }}
            </li>
            <li v-for="(table, i) in paper.tables" :key="`tab-${i}`">
              <strong>{{ tableLabel(i) }}</strong> — {{ table.caption }}
            </li>
          </ul>
        </section>

        <section class="paper__citations" aria-label="Citations">
          <h3>Citations</h3>
          <p class="paper__hint">Insert a citation slot into Results. Slots follow the [S1] style and match the reference list below.</p>
          <div class="paper__cite-buttons">
            <button
              v-for="(ref, i) in paper.references"
              :key="ref.id"
              type="button"
              :data-testid="`insert-citation-${i}`"
              class="office__small-btn"
              @click="insertCitation(i)"
            >
              Insert {{ citationLabel(i) }}
            </button>
            <button type="button" class="office__small-btn" @click="addReference">+ Add reference</button>
          </div>
          <ol class="paper__refs" data-testid="reference-list">
            <li v-for="(ref, i) in paper.references" :key="ref.id">
              <strong>{{ citationLabel(i) }}</strong>
              <input v-model="ref.text" :aria-label="`Reference ${i + 1}`" />
            </li>
          </ol>
        </section>
      </article>
    </div>

    <!-- ── Export bar (honest) ──────────────────────────────────── -->
    <footer class="office__export" data-testid="export-bar">
      <div class="office__export-group">
        <button type="button" data-testid="export-md" class="office__btn office__btn--primary" @click="exportFile('md')">
          Export .md
        </button>
        <button type="button" data-testid="export-html" class="office__btn" @click="exportFile('html')">
          Export .html
        </button>
        <button type="button" data-testid="export-docx" class="office__btn office__btn--pack" :disabled="exportBusy" @click="exportOfficePack('docx')">
          Export .docx — via office pack
        </button>
        <button type="button" data-testid="export-pptx" class="office__btn office__btn--pack" :disabled="exportBusy" @click="exportOfficePack('pptx')">
          Export .pptx — via office pack
        </button>
      </div>
      <p v-if="fullAuthEnabled" class="office__full-auth-note" data-testid="full-auth-notice" role="status">{{ t('officeStudio.x83') }}</p>
      <p v-if="exportNote" class="office__export-note" data-testid="export-note" role="status">{{ exportNote }}</p>
    </footer>

    <!-- Approval card (ref #9): the office-pack route leaves this
         layer, so it asks first. Shield + title + explanation +
         "Allow once" first + "Decline". .md / .html stay direct:
         they download locally and never leave the browser. -->
    <div v-if="pendingPack" class="office__approval" data-testid="approval-card" role="alertdialog" :aria-label="t('officeStudio.x84')">
      <svg class="office__approval-shield" viewBox="0 0 24 24" width="22" height="22" aria-hidden="true">
        <path d="M12 2 L20 5 V11 C20 16.5 16.5 20.5 12 22 C7.5 20.5 4 16.5 4 11 V5 Z" fill="none" stroke="currentColor" stroke-width="1.8" />
        <path d="M8.5 12 L11 14.5 L15.5 9.5" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" />
      </svg>
      <div class="office__approval-body">
        <h3>{{ t('officeStudio.x85') }}</h3>
        <p>{{ t('officeStudio.x86') }} {{ pendingPack }} {{ t('officeStudio.x87') }}</p>
      </div>
      <div class="office__approval-actions">
        <button type="button" data-testid="approval-allow" class="office__btn office__btn--primary" @click="approvePack">{{ t('chat.approval.allowOnce') }}</button>
        <button type="button" data-testid="approval-deny" class="office__btn" @click="denyPack">{{ t('evolve.recordRejected') }}</button>
      </div>
    </div>

    <!-- Delivery cards (ref #2 / §5.2): what was produced arrives as
         a card — expandable, actionable — never as a bare "done" line.
         The serif note is the assistant's voice; chrome stays sans. -->
    <div v-if="deliveries.length" class="office__deliveries" data-testid="delivery-list" :aria-label="t('officeStudio.x88')">
      <article
        v-for="d in deliveries"
        :key="d.id"
        class="office__delivery"
        :data-testid="`delivery-${d.id}`"
      >
        <div class="office__delivery-body">
          <h3>{{ d.title }}</h3>
          <p class="office__delivery-status">{{ deliveryStatusLabel(d.status) }}</p>
          <p class="office__delivery-note">{{ t('officeStudio.x89') }} {{ d.note }}</p>
        </div>
        <div class="office__delivery-actions">
          <button
            v-if="d.status === 'downloaded' && (d.format === 'md' || d.format === 'html')"
            type="button"
            class="office__small-btn"
            :data-testid="`delivery-redownload-${d.id}`"
            @click="redownload(d.id)"
          >{{ t('officeStudio.x90') }}</button>
          <button
            type="button"
            class="office__small-btn"
            :data-testid="`delivery-dismiss-${d.id}`"
            @click="dismissDelivery(d.id)"
          >{{ t('updates.dialog.close') }}</button>
        </div>
      </article>
    </div>
  </section>
</template>

<script setup lang="ts">
import { computed, onUnmounted, ref } from 'vue'
import { useCapabilityPacks } from '@/capabilities/packs/store'
import { useFullAuthorization } from '../../composables/useFullAuthorization'
import { useI18n } from 'vue-i18n'

const { t } = useI18n()

/* ── Types ─────────────────────────────────────────────────────── */

export type DocType = 'enterprise' | 'deck' | 'paper'
export type SlideKind = 'title' | 'content' | 'chart' | 'closing'
export type ExportFormat = 'md' | 'html'
export type OfficePackFormat = 'docx' | 'pptx'

export interface EnterpriseDoc {
  title: string
  subtitle: string
  author: string
  date: string
  headings: string[]
  tableRows: { item: string; detail: string }[]
  signOffName: string
  signOffRole: string
}

export interface DeckSlide {
  id: string
  kind: SlideKind
  title: string
  bullets: string[]
  notes: string
  chart?: { label: string; value: number }[]
}

export interface PaperReference {
  id: string
  text: string
}

export interface ScientificPaper {
  title: string
  authors: string
  abstract: string
  intro: string
  methods: string
  results: string
  references: PaperReference[]
  figures: { caption: string }[]
  tables: { caption: string }[]
}

/* ── Props / emits ─────────────────────────────────────────────── */

const props = withDefaults(
  defineProps<{ initialDocType?: DocType }>(),
  { initialDocType: 'enterprise' },
)

const emit = defineEmits<{
  (e: 'doc-type-change', docType: DocType): void
  (e: 'office-pack-requested', format: OfficePackFormat): void
  (e: 'exported', payload: { format: ExportFormat | OfficePackFormat; filename: string }): void
}>()

/* ── State ─────────────────────────────────────────────────────── */

const docTypes: { id: DocType; label: string }[] = [
  { id: 'enterprise', label: 'Enterprise document' },
  { id: 'deck', label: 'Competition PPT' },
  { id: 'paper', label: 'Scientific paper' },
]

const docType = ref<DocType>(props.initialDocType)

const enterprise = ref<EnterpriseDoc>({
  title: 'Marguerite — Quarterly Review',
  subtitle: 'Enterprise document · prepared for leadership sign-off',
  author: 'Prepared by the Marguerite team',
  date: '29 November 2026',
  headings: ['Executive summary', 'Progress this quarter', 'Risks and decisions', 'Next quarter'],
  tableRows: [
    { item: 'Release', detail: 'Desktop 0.2.25' },
    { item: 'Release gate', detail: '70 / 70 checks passed (local run)' },
  ],
  signOffName: '—',
  signOffRole: 'Approver',
})

const deckSlides = ref<DeckSlide[]>([
  {
    id: 's1', kind: 'title', title: 'Marguerite',
    bullets: ['A gentle, work-ready desktop assistant'],
    notes: 'Open with the doll, not the feature list — one sentence on what Marguerite is for.',
  },
  {
    id: 's2', kind: 'content', title: 'Three modes, one assistant',
    bullets: ['Video — industrial post-production canvas', 'Coding — Android, Mini Program, iOS, Web', 'Office — documents, decks, papers'],
    notes: 'One line per mode. Do not read the bullets aloud; expand on the video canvas only.',
  },
  {
    id: 's3', kind: 'chart', title: 'Release gate: 70 / 70',
    bullets: [],
    notes: 'The chart is the local 29 November gate run — say where it ran, not just the number.',
    chart: [
      { label: 'Passed', value: 100 },
      { label: 'Failed', value: 0 },
    ],
  },
  {
    id: 's4', kind: 'closing', title: 'Thank you',
    bullets: ['Questions welcome'],
    notes: 'Close on the next step: what we want the judges to remember.',
  },
])

const paper = ref<ScientificPaper>({
  title: 'Marguerite: A Gentle Desktop Assistant for Video, Code and Office Work',
  authors: 'Noah et al.',
  abstract: 'We present Marguerite, a desktop assistant that keeps video post-production, software development and office work in one gentle, work-ready surface.',
  intro: 'Desktop assistants tend to be either playful or professional. Marguerite aims to be both, with a distinct mode for each kind of work.',
  methods: 'We built three modes on one Vue/Tauri shell and recorded where each mode helps, using the 29 November release gate as a baseline.',
  results: 'The release gate passed 70 / 70 checks on the author machine [S1].',
  references: [
    { id: 'r1', text: 'Marguerite release gate, 29 November 2026 (local run, 70/70).' },
    { id: 'r2', text: 'LibTV / OiiOii post-production pipelines — design references for the video canvas.' },
  ],
  figures: [{ caption: 'Mode overview: video, coding and office layouts.' }],
  tables: [{ caption: 'Release-gate results by area.' }],
})

const currentSlideIndex = ref(0)
const exportNote = ref('')
const exportBusy = ref(false)

/* The capability-packs store is a singleton (module-level state in
   store.ts): selecting office-docs here also becomes the packs panel's
   active pack. That is the store's design, not a side effect of this
   component. The store's exported composable is `useCapabilityPacks`
   (there is no `usePacksStore` export). */
const packs = useCapabilityPacks()

export interface OfficeDelivery {
  id: string
  title: string
  format: ExportFormat | OfficePackFormat
  filename: string | null
  status: 'downloaded' | 'generated' | 'failed' | 'not-wired'
  note: string
}

const deliveries = ref<OfficeDelivery[]>([])
const pendingPack = ref<'docx' | 'pptx' | null>(null)

/* Full authorization (ref #9 extension): an explicit user opt-in that
 * skips the approval card for .docx / .pptx export. Default off; the
 * decision point re-reads storage (isEnabledNow), so flipping the
 * switch in Settings takes effect without remounting. Every skip is
 * written to the local audit log via recordSkip(). The backend approval
 * chain (approval_decide) is untouched — this only stops the card
 * popping. .md / .html stay direct as before (they never had a card).
 * 注意：模板里必须用顶层 fullAuthEnabled，不要写 fullAuth.enabled——
 * 嵌在普通对象里的 ref 在模板中不会自动解包，会恒为真，提示行将
 * 永远显示（2026-11-30 harness 首跑 4 个测试因此失败，已修）。 */
const fullAuth = useFullAuthorization()
const fullAuthEnabled = fullAuth.enabled
let deliveryCounter = 0

/** One-sentence office status (ref #2, level 1). */
const officeStatus = computed(() => {
  if (pendingPack.value) return `等待确认 · 导出 .${pendingPack.value} （office-docs）`
  if (exportBusy.value) return '生成中 — office-docs 正在生成文件'
  const last = deliveries.value[deliveries.value.length - 1]
  if (last) {
    const state = last.status === 'downloaded' ? '已下载'
      : last.status === 'generated' ? '已生成，未下载到浏览器'
      : last.status === 'failed' ? '失败，未下载'
      : '未接线，未下载'
    return `最近一次交付：${last.title} — ${state}`
  }
  return '就绪 — 选择文档类型开始'
})

/** One-line label for a delivery card's status. */
function deliveryStatusLabel(status: OfficeDelivery['status']): string {
  return {
    downloaded: '已下载到浏览器',
    generated: '已生成 — 见服务端路径，未下载到浏览器',
    failed: '生成失败 — 未下载任何文件',
    'not-wired': '未接线 — 未下载任何文件',
  }[status]
}

/** Label of the document type on screen, for delivery titles. */
function docTypeLabel(): string {
  return docType.value === 'enterprise' ? '企业文档' : docType.value === 'deck' ? '竞赛 PPT' : '科研论文'
}

function addDelivery(d: Omit<OfficeDelivery, 'id'>): OfficeDelivery {
  deliveryCounter += 1
  const item: OfficeDelivery = { ...d, id: `d${deliveryCounter}` }
  deliveries.value.push(item)
  return item
}

function dismissDelivery(id: string): void {
  deliveries.value = deliveries.value.filter((d) => d.id !== id)
}

function redownload(id: string): void {
  const d = deliveries.value.find((x) => x.id === id)
  if (!d || d.status !== 'downloaded' || !d.filename) return
  // Pack deliveries cannot be re-downloaded from this layer: the OOXML
  // lives on the server (or was already downloaded); only .md / .html
  // can be rebuilt from the document on screen.
  if (d.format !== 'md' && d.format !== 'html') return
  const format = d.format as ExportFormat
  const content = format === 'md' ? buildMarkdown() : buildHtml()
  downloadFile(d.filename, content, format === 'md' ? 'text/markdown' : 'text/html')
  exportNote.value = `Exported ${d.filename} — downloaded in your browser.`
}

/* ── Rehearsal timer ───────────────────────────────────────────── */

const rehearsalSeconds = ref(0)
const rehearsalRunning = ref(false)
let rehearsalTimer: ReturnType<typeof setInterval> | null = null

function tickRehearsal(): void {
  rehearsalSeconds.value += 1
}

function startRehearsal(): void {
  if (rehearsalRunning.value) return
  rehearsalRunning.value = true
  rehearsalTimer = setInterval(tickRehearsal, 1000)
}

function stopRehearsal(): void {
  rehearsalRunning.value = false
  if (rehearsalTimer) { clearInterval(rehearsalTimer); rehearsalTimer = null }
}

function resetRehearsal(): void {
  stopRehearsal()
  rehearsalSeconds.value = 0
}

onUnmounted(() => stopRehearsal())

const formattedTime = computed(() => {
  const m = Math.floor(rehearsalSeconds.value / 60)
  const s = rehearsalSeconds.value % 60
  return `${String(m).padStart(2, '0')}:${String(s).padStart(2, '0')}`
})

/* ── Switching / numbering ─────────────────────────────────────── */

function switchDocType(type: DocType): void {
  docType.value = type
  emit('doc-type-change', type)
}

function slideKindLabel(kind: SlideKind): string {
  return { title: 'Title slide', content: 'Content slide', chart: 'Chart slide', closing: 'Closing slide' }[kind]
}

/** Citation slots, [S1]-style, numbered from the reference list. */
function citationLabel(index: number): string {
  return `[S${index + 1}]`
}

function figureLabel(index: number): string {
  return `Figure ${index + 1}`
}

function tableLabel(index: number): string {
  return `Table ${index + 1}`
}

function insertCitation(index: number): void {
  const slot = citationLabel(index)
  paper.value.results = paper.value.results.trimEnd() + ` ${slot}`
}

function addReference(): void {
  paper.value.references.push({
    id: `r${paper.value.references.length + 1}`,
    text: 'New reference — fill in author, title, year.',
  })
}

const currentSlide = computed(() => deckSlides.value[currentSlideIndex.value])

const paperSections = [
  { key: 'intro' as const, label: 'Introduction' },
  { key: 'methods' as const, label: 'Methods' },
  { key: 'results' as const, label: 'Results' },
] as const

/* ── Export ────────────────────────────────────────────────────────
   .md / .html: real in-browser download of the local document model.
   .docx / .pptx: through the wired office-docs pack (see
   doExportOfficePack below), after an approval card. */

function slug(): string {
  return docType.value === 'enterprise' ? 'enterprise-document' : docType.value === 'deck' ? 'competition-deck' : 'scientific-paper'
}

function buildMarkdown(): string {
  if (docType.value === 'enterprise') {
    const e = enterprise.value
    const lines = [
      `# ${e.title}`, '', e.subtitle, '', `${e.author} · ${e.date}`, '',
      '## Contents', '',
      ...e.headings.map((h, i) => `${i + 1}. ${h}`), '',
      ...e.headings.map((h, i) => `## ${i + 1}. ${h}\n\nDraft body text for “${h}”.`),
      '## Summary', '',
      '| Item | Detail |', '| --- | --- |',
      ...e.tableRows.map((r) => `| ${r.item} | ${r.detail} |`), '',
      '## Sign-off', '', `${e.signOffName} — ${e.signOffRole}`, '',
    ]
    return lines.join('\n')
  }
  if (docType.value === 'deck') {
    const lines = ['# Competition deck — Marguerite', '']
    for (const [i, slide] of deckSlides.value.entries()) {
      lines.push(`## Slide ${i + 1}: ${slide.title} (${slideKindLabel(slide.kind)})`, '')
      for (const bullet of slide.bullets) lines.push(`- ${bullet}`)
      if (slide.chart) for (const bar of slide.chart) lines.push(`- ${bar.label}: ${bar.value}%`)
      lines.push('', `Speaker notes: ${slide.notes}`, '')
    }
    lines.push(`Rehearsal time: ${formattedTime.value}`)
    return lines.join('\n')
  }
  const p = paper.value
  return [
    `# ${p.title}`, '', p.authors, '', '## Abstract', '', p.abstract, '',
    '## Introduction', '', p.intro, '',
    '## Methods', '', p.methods, '',
    '## Results', '', p.results, '',
    ...p.figures.map((f, i) => `${figureLabel(i)}: ${f.caption}`),
    ...p.tables.map((t, i) => `${tableLabel(i)}: ${t.caption}`), '',
    '## References', '',
    ...p.references.map((r, i) => `${citationLabel(i)} ${r.text}`), '',
  ].join('\n')
}

function buildHtml(): string {
  const title = docType.value === 'enterprise'
    ? enterprise.value.title
    : docType.value === 'deck'
      ? 'Competition deck — Marguerite'
      : paper.value.title
  const body = buildMarkdown()
    .split('\n')
    .map((line) => (line.startsWith('# ') ? `<h1>${line.slice(2)}</h1>`
      : line.startsWith('## ') ? `<h2>${line.slice(3)}</h2>`
      : line.startsWith('- ') ? `<li>${line.slice(2)}</li>`
      : line === '' ? ''
      : `<p>${line}</p>`))
    .join('\n')
  return `<!doctype html>\n<html lang="en">\n<head>\n<meta charset="utf-8">\n<title>${title}</title>\n</head>\n<body>\n${body}\n</body>\n</html>\n`
}

function downloadFile(filename: string, content: string, mime: string): void {
  const blob = new Blob([content], { type: mime })
  const url = URL.createObjectURL(blob)
  const anchor = document.createElement('a')
  anchor.href = url
  anchor.download = filename
  document.body.appendChild(anchor)
  anchor.click()
  anchor.remove()
  URL.revokeObjectURL(url)
}

function exportFile(format: ExportFormat): void {
  const filename = `${slug()}.${format}`
  const content = format === 'md' ? buildMarkdown() : buildHtml()
  downloadFile(filename, content, format === 'md' ? 'text/markdown' : 'text/html')
  exportNote.value = `Exported ${filename} — downloaded in your browser.`
  addDelivery({
    title: `${docType.value === 'enterprise' ? '\企业文档' : docType.value === 'deck' ? '\竞赛 PPT' : '\科研论文'} \· ${filename}`,
    format,
    filename,
    status: 'downloaded',
    note: '\已按页面现有内容生成，再次下载会用最新内容。',
  })
  emit('exported', { format, filename })
}


function currentTitle(): string {
  if (docType.value === 'enterprise') return enterprise.value.title
  if (docType.value === 'deck') return 'Competition deck — Marguerite'
  return paper.value.title
}

function currentSubtitle(): string {
  if (docType.value === 'enterprise') return enterprise.value.subtitle
  if (docType.value === 'deck') return ''
  return paper.value.authors
}

/**
 * The document on screen, as an outline the office pack understands
 * (`#` headings, `-` bullets, `|` table rows — see office.ts
 * parseOutline / outlineToBlocks / outlineToSlides / outlineToSheets).
 * Speaker notes stay in the studio: the outline format has no notes
 * channel, so they are not carried into the generated .pptx.
 */
function buildOutline(): string {
  if (docType.value === 'enterprise') {
    const e = enterprise.value
    const lines: string[] = []
    for (const heading of e.headings) lines.push(`# ${heading}`)
    lines.push('# Summary', '| Item | Detail |')
    for (const row of e.tableRows) lines.push(`| ${row.item} | ${row.detail} |`)
    lines.push(`Sign-off: ${e.signOffName} — ${e.signOffRole}`)
    return lines.join('\n')
  }
  if (docType.value === 'deck') {
    const lines: string[] = []
    for (const slide of deckSlides.value) {
      lines.push(`# ${slide.title}`)
      for (const bullet of slide.bullets) lines.push(`- ${bullet}`)
      for (const bar of slide.chart ?? []) lines.push(`- ${bar.label}: ${bar.value}%`)
    }
    return lines.join('\n')
  }
  const p = paper.value
  return [
    '# Abstract', p.abstract,
    '# Introduction', p.intro,
    '# Methods', p.methods,
    '# Results', p.results,
    '# References',
    ...p.references.map((r, i) => `- ${citationLabel(i)} ${r.text}`),
    ...p.figures.map((f, i) => `${figureLabel(i)}: ${f.caption}`),
    ...p.tables.map((t, i) => `${tableLabel(i)}: ${t.caption}`),
  ].join('\n')
}

function downloadFromUrl(url: string, filename: string): void {
  const anchor = document.createElement('a')
  anchor.href = url
  anchor.download = filename
  document.body.appendChild(anchor)
  anchor.click()
  anchor.remove()
}

/** Office-pack export asks first (ref #9); the approved request runs
 *  doExportOfficePack() through the wired office-docs pack.
 *  Behaviour change vs. the A5 version, where exportOfficePack()
 *  ran the pack at once. */
function exportOfficePack(format: OfficePackFormat): void {
  if (exportBusy.value) return
  if (fullAuth.isEnabledNow()) {
    fullAuth.recordSkip({
      action: format === 'docx' ? 'export-docx' : 'export-pptx',
      surface: 'office',
      detail: `${docType.value} · .${format}`,
    })
    void doExportOfficePack(format)
    return
  }
  pendingPack.value = format
}

function approvePack(): void {
  if (!pendingPack.value) return
  const format = pendingPack.value
  pendingPack.value = null
  void doExportOfficePack(format)
}

function denyPack(): void {
  if (!pendingPack.value) return
  const format = pendingPack.value
  pendingPack.value = null
  exportNote.value = `Export .${format} declined — nothing was requested or downloaded.`
}

/**
 * .docx / .pptx through the wired office-docs pack: select the pack +
 * action, set title/subtitle/outline from the document on screen, then
 * `packs.run()` → `/api/office/generate` (pyengine generates real
 * OOXML). `run()` reads the store's active pack/action, so the params
 * must be set after selectPack/selectAction (both reset params).
 * Honest states only: success downloads the real file when the gateway
 * returns a download link; without one, the real server path is
 * reported and nothing is downloaded. Failure shows the pack's own
 * error code + remedy. A missing/unregistered pack is reported, never
 * treated as success. Each outcome also lands as a delivery card.
 */
async function doExportOfficePack(format: OfficePackFormat): Promise<void> {
  if (exportBusy.value) return
  exportBusy.value = true
  exportNote.value = `Generating .${format} via the office pack…`
  emit('office-pack-requested', format)
  try {
    packs.selectPack('office-docs')
    packs.selectAction(format)
    if (packs.activePack.value.id !== 'office-docs') {
      exportNote.value = `Export .${format} failed (PACK_NOT_WIRED): the office-docs pack is not registered, so nothing was generated or downloaded.`
      addDelivery({
        title: `${docTypeLabel()} · .${format}`,
        format,
        filename: null,
        status: 'not-wired',
        note: 'office-docs 未注册，本次未调用 run()，没有文件。',
      })
      return
    }
    packs.setParam('template', 'formal-report')
    packs.setParam('title', currentTitle())
    packs.setParam('subtitle', currentSubtitle())
    packs.setParam('outline', buildOutline())
    const result = await packs.run()
    if (result.ok) {
      const file = result.files[0]
      const summary = result.summary ? ` — ${result.summary}` : ''
      if (file?.downloadUrl) {
        downloadFromUrl(file.downloadUrl, file.name)
        exportNote.value = `Exported ${file.name}${summary} — download started.`
        addDelivery({
          title: `${docTypeLabel()} · ${file.name}`,
          format,
          filename: file.name,
          status: 'downloaded',
          note: '已按页面现有内容生成，真实文件已下载到浏览器。',
        })
      } else if (file) {
        exportNote.value = `Generated ${file.name}${summary}. Saved at ${file.path} — no browser download (the gateway returned no download link).`
        addDelivery({
          title: `${docTypeLabel()} · ${file.name}`,
          format,
          filename: file.name,
          status: 'generated',
          note: `已生成，未下载到浏览器。服务端路径：${file.path}。`,
        })
      } else {
        exportNote.value = `Generated .${format}${summary}, but the pack returned no file. Nothing was downloaded.`
        addDelivery({
          title: `${docTypeLabel()} · .${format}`,
          format,
          filename: null,
          status: 'failed',
          note: 'office pack 返回成功，但未返回任何文件，未下载。',
        })
      }
      emit('exported', { format, filename: file?.name ?? `${slug()}.${format}` })
    } else {
      const remedy = result.remedy ? ` ${result.remedy}` : ''
      exportNote.value = `Export .${format} failed (${result.code ?? 'OFFICE_GENERATE_FAILED'}): ${result.error ?? 'unknown error'}.${remedy} Nothing was downloaded.`
      addDelivery({
        title: `${docTypeLabel()} · .${format}`,
        format,
        filename: null,
        status: 'failed',
        note: `失败（${result.code ?? 'OFFICE_GENERATE_FAILED'}）：${result.error ?? 'unknown error'}。${result.remedy ?? ''}`,
      })
    }
  } catch (error: unknown) {
    const message = error instanceof Error ? error.message : String(error)
    exportNote.value = `Export .${format} failed: ${message}. Nothing was downloaded.`
    addDelivery({
      title: `${docTypeLabel()} · .${format}`,
      format,
      filename: null,
      status: 'failed',
      note: `失败：${message}。`,
    })
  } finally {
    exportBusy.value = false
  }
}

defineExpose({
  switchDocType,
  citationLabel,
  figureLabel,
  tableLabel,
  insertCitation,
  addReference,
  buildMarkdown,
  buildHtml,
  buildOutline,
  exportFile,
  exportOfficePack,
  exportBusy,
  approvePack,
  denyPack,
  setFullAuthorization: fullAuth.setEnabled,
  fullAuthorizationEnabled: fullAuth.enabled,
  fullAuthorizationAuditLog: fullAuth.auditLog,
  dismissDelivery,
  redownload,
  pendingPack,
  deliveries,
  officeStatus,
  startRehearsal,
  stopRehearsal,
  resetRehearsal,
  tickRehearsal,
  docType,
  enterprise,
  deckSlides,
  currentSlideIndex,
  paper,
  rehearsalSeconds,
  rehearsalRunning,
  formattedTime,
  exportNote,
})
</script>

<style scoped>
/* Office visual language: light paper, generous whitespace, serif
   display headings. Deliberately unlike Coding (slate/mint/mono) and
   Video (dark/amber). Per-type accent via --office-accent. */
/* Chrome is sans; serif belongs to the document voice and the
   assistant's notes only (ref §3.2). Accent is one ink-blue
   (#1e4fa3, the office token) for every doc type, used only on
   interactive elements and capped at ~5% of the picture (ref #12).
   The old per-type accents (enterprise gold, deck stage-red,
   paper ink-blue) are retired. */
.office {
  background: var(--paper);
  color: var(--ink);
  font-family: system-ui, -apple-system, 'Segoe UI', sans-serif;
  padding: var(--sp-5);
  display: flex;
  flex-direction: column;
  gap: 20px;
  min-height: 100%;
  box-sizing: border-box;
}
/* The accent is the single global --office-accent token (base.css), never
   re-declared per type — a self-reference here would resolve to the
   guaranteed-invalid value and silently strip the color from every
   var(--office-accent) usage inside the element. */
.office h2 { font-size: var(--fs-xl); margin: 0; font-weight: 600; letter-spacing: -0.01em; }
.office h3 { font-size: 19px; margin: 0 0 var(--sp-2); }
.office p { margin: 0; line-height: 1.65; }
.office input, .office textarea {
  font-family: inherit;
  color: var(--ink);
  background: var(--paper-2);
  border: 1px solid var(--line-strong);
  border-radius: var(--radius-sm);
  padding: var(--sp-2) var(--sp-3);
  width: 100%;
  box-sizing: border-box;
}
.office__header { display: flex; flex-wrap: wrap; justify-content: space-between; align-items: flex-end; gap: var(--sp-4); border-bottom: 2px solid var(--office-accent); padding-bottom: var(--sp-4); }
.office__subtitle { color: var(--ink-soft); font-style: italic; margin-top: var(--sp-1); }
.office__switcher { display: flex; gap: var(--sp-2); flex-wrap: wrap; }
.office__type-btn {
  font-family: inherit;
  font-size: var(--fs-md);
  background: transparent;
  border: 1px solid var(--line);
  border-radius: 999px;
  padding: var(--sp-2) var(--sp-4);
  cursor: pointer;
  color: var(--ink);
}
.office__type-btn--active { background: var(--office-accent); border-color: var(--office-accent); color: var(--pet-white); }
.office__panel { max-width: 860px; width: 100%; margin: 0 auto; }
.office__status { margin: 0; color: var(--ink-soft); font-size: 13px; }
/* Serif is the document / assistant voice (ref §3.2). */
.doc, .doc input, .doc textarea,
.office__delivery-note { font-family: Georgia, 'Times New Roman', serif; }
.doc { background: var(--paper-2); border: 1px solid var(--line); border-radius: var(--radius-xs); padding: 40px 48px; box-shadow: 0 2px 12px var(--vc-hairline); }
.doc__cover { text-align: center; border-bottom: 1px solid var(--line); padding-bottom: var(--sp-5); margin-bottom: var(--sp-5); }
.doc__kicker { text-transform: uppercase; letter-spacing: 0.18em; font-size: 12px; color: var(--office-accent); }
.doc__title-input { font-size: var(--fs-2xl); font-weight: 600; text-align: center; border: none; margin: var(--sp-3) 0 var(--sp-2); }
.doc__subtitle-input { text-align: center; border: none; color: var(--ink-soft); font-style: italic; }
.doc__meta { color: var(--ink-soft); margin-top: var(--sp-3); }
.doc__toc { background: var(--paper); border: 1px solid var(--line); border-radius: var(--radius-sm); padding: 16px 20px; margin-bottom: var(--sp-5); }
.doc__toc ol { margin: var(--sp-2) 0 0; padding-left: 20px; line-height: 1.8; }
.doc__section { margin-bottom: var(--sp-5); }
.doc__section h3 { color: var(--office-accent); }
.doc__table { width: 100%; border-collapse: collapse; margin: var(--sp-2) 0; }
.doc__table th, .doc__table td { border: 1px solid var(--line); padding: var(--sp-2) var(--sp-2); text-align: left; }
.doc__table th { background: var(--paper); }
.doc__table input { border: none; padding: 2px; }
.doc__signoff { border-top: 1px solid var(--line); padding-top: 20px; display: flex; flex-direction: column; gap: var(--sp-2); max-width: 320px; margin-left: auto; }

/* Deck: 16:9 canvas, stage-red accent, bolder type. */
.deck { display: flex; flex-direction: column; gap: var(--sp-4); }
.deck__canvas {
  aspect-ratio: 16 / 9;
  background: var(--office-ink-bg);
  color: var(--office-ink-text);
  border-radius: var(--radius-sm);
  padding: 5% 6%;
  display: flex;
  flex-direction: column;
  justify-content: center;
  gap: var(--sp-3);
  box-sizing: border-box;
  border-top: 6px solid var(--office-accent);
}
.deck__kind { text-transform: uppercase; letter-spacing: 0.2em; font-size: 12px; color: var(--office-accent); font-family: system-ui, sans-serif; }
.deck__slide-title { font-size: clamp(22px, 4vw, 40px); margin: 0; }
.deck__bullets { font-size: var(--fs-lg); line-height: 1.7; margin: 0; padding-left: 22px; font-family: system-ui, sans-serif; }
.deck__bar-row { display: flex; align-items: center; gap: var(--sp-3); font-family: system-ui, sans-serif; }
.deck__bar-label { width: 70px; }
.deck__bar-track { flex: 1; background: var(--office-track); border-radius: 999px; height: 14px; overflow: hidden; }
.deck__bar-fill { display: block; height: 100%; background: var(--office-accent); }
.deck__slide-no { color: var(--office-slide-no); font-size: 13px; font-family: system-ui, sans-serif; }
.deck__controls { display: flex; flex-direction: column; gap: var(--sp-3); }
.deck__thumbs { display: flex; gap: var(--sp-2); flex-wrap: wrap; }
.deck__thumb { font-family: system-ui, sans-serif; background: var(--paper-2); border: 1px solid var(--line); border-radius: var(--radius-sm); padding: var(--sp-2) var(--sp-3); cursor: pointer; }
.deck__thumb--active { border-color: var(--office-accent); color: var(--office-accent); font-weight: 600; }
.deck__notes-label { font-weight: 600; }
.deck__timer { display: flex; align-items: center; gap: var(--sp-3); font-family: system-ui, sans-serif; }
.deck__timer strong { font-size: var(--fs-lg); font-variant-numeric: tabular-nums; }

/* Paper: ink-blue accent, tighter academic spacing. */
.paper__head { text-align: center; margin-bottom: 20px; }
.paper__title-input { font-size: var(--fs-xl); font-weight: 600; text-align: center; border: none; }
.paper__authors { color: var(--ink-soft); margin-top: var(--sp-2); }
.paper__abstract { background: var(--paper); border-left: 3px solid var(--office-accent); padding: var(--sp-3) var(--sp-4); margin-bottom: 20px; }
.paper__section { margin-bottom: 20px; }
.paper__section textarea, .paper__abstract textarea { min-height: 80px; }
.paper__figures ul, .paper__refs { line-height: 1.8; }
.paper__cite-buttons { display: flex; gap: var(--sp-2); flex-wrap: wrap; margin: var(--sp-2) 0 var(--sp-3); }
.paper__hint { color: var(--ink-soft); font-style: italic; }
.paper__refs { list-style: none; padding: 0; display: flex; flex-direction: column; gap: var(--sp-2); }
.paper__refs li { display: flex; gap: var(--sp-2); align-items: center; }

.office__small-btn, .office__btn {
  font-family: system-ui, sans-serif;
  background: var(--paper-2);
  border: 1px solid var(--line);
  border-radius: var(--radius-sm);
  padding: 7px 12px;
  cursor: pointer;
  color: var(--ink);
  font-size: 14px;
}
.office__btn--primary { background: var(--office-accent); border-color: var(--office-accent); color: var(--pet-white); }
.office__btn--pack { color: var(--ink-soft); font-style: italic; }
.office__export { border-top: 1px solid var(--line); padding-top: var(--sp-4); }
.office__export-group { display: flex; gap: var(--sp-3); flex-wrap: wrap; }
.office__export-note { margin-top: var(--sp-3); color: var(--ink-soft); font-style: italic; }
.office__full-auth-note { margin-top: var(--sp-3); color: var(--amber); font-size: 12px; }

/* Approval card (ref #9): shield + title + explanation; "Allow once"
   (ink-blue, first) vs "Decline" (ghost). */
.office__approval {
  display: flex; gap: var(--sp-3); align-items: flex-start;
  background: var(--paper-2); border: 1px solid var(--office-accent); border-radius: var(--radius-sm); padding: var(--sp-4);
}
.office__approval-shield { color: var(--office-accent); flex-shrink: 0; margin-top: 2px; }
.office__approval-body { flex: 1; min-width: 0; }
.office__approval-body h3 { margin: 0 0 var(--sp-1); font-size: 16px; }
.office__approval-body p { color: var(--ink-soft); font-size: 14px; }
.office__approval-actions { display: flex; gap: var(--sp-2); flex-shrink: 0; }

/* Delivery cards (ref §5.2): what was produced arrives as a card. */
.office__deliveries { display: flex; flex-direction: column; gap: var(--sp-3); }
.office__delivery {
  display: flex; gap: var(--sp-3); align-items: flex-start; justify-content: space-between;
  background: var(--paper-2); border: 1px solid var(--line); border-left: 3px solid var(--office-accent);
  border-radius: var(--radius-sm); padding: var(--sp-4);
}
.office__delivery-body h3 { margin: 0 0 var(--sp-1); font-size: 16px; }
.office__delivery-status { color: var(--ink-soft); font-size: 13px; }
.office__delivery-note { color: var(--ink-soft); font-style: italic; font-size: 14px; margin-top: var(--sp-2); }
.office__delivery-actions { display: flex; gap: var(--sp-2); flex-shrink: 0; }
@media (max-width: 640px) { .office { padding: var(--sp-4); } .doc { padding: 24px 20px; } }
</style>
