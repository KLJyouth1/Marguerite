<template>
  <div class="knowledge-view">
    <header class="kb-head">
      <h1>{{ t('knowledgePages.title') }}</h1>
      <p class="kb-sub">{{ t('knowledgePages.subtitle') }}</p>
    </header>

    <section class="kb-card">
      <h2>{{ t('knowledgePages.add.title') }}</h2>
      <input v-model="form.title" :placeholder="t('knowledgePages.add.titlePlaceholder')" />
      <input v-model="form.tags" :placeholder="t('knowledgePages.add.tagsPlaceholder')" />
      <textarea v-model="form.content" rows="4" :placeholder="t('knowledgePages.add.contentPlaceholder')"></textarea>
      <button :disabled="!form.title.trim() || saving" :title="!form.title.trim() ? t('mcp.page.requiredName') : (saving ? t('rules.saving') : '')" @click="addPage">{{ t('knowledgePages.add.submit') }}</button>
      <p v-if="notice" :class="noticeOK ? 'ok' : 'err'">{{ notice }}</p>
    </section>

    <section class="kb-card">
      <h2>{{ t('knowledgePages.search.title') }}</h2>
      <div class="row">
        <input v-model="query" :placeholder="t('knowledgePages.search.placeholder')" @keyup.enter="doSearch" />
        <button :disabled="!query.trim()" :title="!query.trim() ? t('knowledgePages.search.placeholder') : ''" @click="doSearch">{{ t('knowledgePages.search.submit') }}</button>
      </div>
      <p v-if="searchError" class="err" role="alert">{{ searchError }}</p>
      <ul v-if="searched">
        <li v-for="p in results" :key="p.id">
          <strong>{{ p.title }}</strong> <span class="score">[{{ (p.score ?? 0).toFixed(2) }}]</span>
          <pre>{{ p.content }}</pre>
        </li>
        <li v-if="results.length === 0">{{ t('knowledgePages.search.noMatch') }}</li>
      </ul>
    </section>

    <section class="kb-card">
      <h2>{{ t('knowledgePages.hybrid.title') }}</h2>
      <div class="row">
        <input v-model="hybridQuery" :placeholder="t('knowledgePages.hybrid.placeholder')" @keyup.enter="doHybridSearch" />
        <button :disabled="!hybridQuery.trim() || hybridBusy" :title="!hybridQuery.trim() ? t('knowledgePages.hybrid.placeholder') : ''" @click="doHybridSearch">{{ t('knowledgePages.hybrid.submit') }}</button>
      </div>
      <p v-if="hybridEngine" class="kb-sub">{{ t('knowledgePages.hybrid.engine', { engine: hybridEngine }) }}</p>
      <p v-if="hybridError" class="err" role="alert">{{ hybridError }}</p>
      <ul v-if="hybridSearched">
        <li v-for="(p, i) in hybridResults" :key="i">
          <strong>{{ p.title }}</strong> <span class="score">{{ t('knowledgePages.hybrid.scores', { bm25: p.bm25_score.toFixed(2), vector: p.vector_score.toFixed(2), fused: p.fused_score.toFixed(2) }) }}</span>
          <pre>{{ p.chunk }}</pre>
          <button
            v-if="p.citation"
            type="button"
            data-testid="kb-evidence-open"
            :disabled="evidenceBusy"
            @click="openEvidence(p)"
          >{{ t('knowledgePages.hybrid.readEvidence') }}</button>
        </li>
        <li v-if="hybridResults.length === 0">{{ t('knowledgePages.search.noMatch') }}</li>
      </ul>
      <div v-if="evidenceCitation" class="kb-evidence" data-testid="kb-evidence-panel">
        <h3>{{ t('knowledgePages.hybrid.evidenceTitle') }}</h3>
        <p class="kb-sub"><code>{{ evidenceCitation }}</code></p>
        <p v-if="evidenceBusy">{{ t('knowledgePages.hybrid.evidenceLoading') }}</p>
        <p v-if="evidenceError" class="err" role="alert">{{ evidenceError }}</p>
        <template v-if="evidenceRecord">
          <p class="kb-sub">{{ evidenceRecord.source_path }} · {{ evidenceRecord.locator }}</p>
          <pre>{{ evidenceRecord.text }}</pre>
          <p class="kb-hash">sha256 {{ evidenceRecord.content_sha256 }}</p>
        </template>
      </div>
    </section>

    <section class="kb-card" data-testid="kb-quality">
      <h2>{{ t('kb.quality.title') }}</h2>
      <p v-if="kbUnsupported" class="kb-sub">{{ t('kb.quality.unsupported') }}</p>
      <template v-else>
        <div class="kb-quality">
          <div class="kb-quality__stat">
            <span class="kb-quality__num">{{ kbStatus.documents }}</span>
            <span class="kb-quality__label">{{ t('kb.quality.documents') }}</span>
          </div>
          <div class="kb-quality__stat">
            <span class="kb-quality__num">{{ kbStatus.chunks }}</span>
            <span class="kb-quality__label">{{ t('kb.quality.chunks') }}</span>
          </div>
          <div class="kb-quality__stat">
            <span class="kb-quality__num">{{ kbStatus.engine || '—' }}</span>
            <span class="kb-quality__label">{{ t('kb.quality.engine') }}</span>
          </div>
          <div class="kb-quality__stat">
            <span class="kb-quality__num">{{ kbStatus.duplicatesRejected }}</span>
            <span class="kb-quality__label">{{ t('kb.quality.duplicatesRejected') }}</span>
          </div>
          <div class="kb-quality__stat">
            <span class="kb-quality__num">{{ kbStatus.denoisedDropped }}</span>
            <span class="kb-quality__label">{{ t('kb.quality.denoisedDropped') }}</span>
          </div>
          <div class="kb-quality__stat">
            <span class="kb-quality__num">{{ kbStatus.rejected }}</span>
            <span class="kb-quality__label">{{ t('kb.quality.rejected') }}</span>
          </div>
          <div class="kb-quality__stat">
            <span class="kb-quality__num">{{ formatBytes(kbStatus.sizeBytes) }}</span>
            <span class="kb-quality__label">{{ t('kb.quality.size') }}</span>
          </div>
          <div class="kb-quality__stat">
            <span class="kb-quality__num">
              {{ kbStatus.persisted ? t('kb.quality.persisted') : t('kb.quality.notPersisted') }}
            </span>
            <span class="kb-quality__label">{{ t('kb.quality.persistence') }}</span>
          </div>
        </div>
        <p class="kb-sub kb-quality__path">
          {{ t('kb.quality.storePath', { path: kbStatus.storePath || '—' }) }}
        </p>
        <p v-if="kbStatus.lastIngestAt" class="kb-sub">
          {{ t('kb.quality.lastIngestAt', { at: kbStatus.lastIngestAt }) }}
        </p>
        <p v-if="kbError" class="err" role="alert">{{ kbError }}</p>

        <div class="row kb-import">
          <input
            v-model="importPath"
            :placeholder="t('kb.quality.importPlaceholder')"
            data-testid="kb-import-path"
          />
          <button
            :disabled="!importPath.trim() || importing || !rpc.supportsMethod('kb.ingest_file')"
            :title="!rpc.supportsMethod('kb.ingest_file') ? t('kb.quality.unsupported') : (!importPath.trim() ? t('kb.quality.importPlaceholder') : '')"
            @click="importFile"
          >
            {{ t('kb.quality.import') }}
          </button>
        </div>
        <p v-if="importNotice" :class="importOK ? 'ok' : 'err'" role="status">{{ importNotice }}</p>

        <ul v-if="kbDocs.length" class="kb-docs">
          <li v-for="doc in kbDocs" :key="doc.doc_id">
            <strong>{{ doc.title }}</strong>
            <span class="meta">{{ t('kb.quality.docMeta', { chunks: doc.chunks }) }}</span>
            <code class="kb-hash">{{ (doc.hash || '').slice(0, 12) }}</code>
            <button class="kb-del" :aria-label="t('kb.quality.delete')" @click="deleteDoc(doc)">
              {{ t('kb.quality.delete') }}
            </button>
          </li>
        </ul>
        <p v-else class="kb-sub">{{ t('kb.quality.empty') }}</p>
      </template>
    </section>

    <section class="kb-card" data-testid="kb-wiki">
      <h2>{{ t('knowledgePages.wiki.title') }}</h2>
      <p class="kb-sub">{{ t('knowledgePages.wiki.subtitle') }}</p>
      <div class="row">
        <input
          v-model="wikiWorkspace"
          :placeholder="t('knowledgePages.wiki.placeholder')"
          data-testid="kb-wiki-workspace"
        />
        <button
          :disabled="wikiBusy || !rpc.supportsMethod('kb.wiki.generate')"
          :title="!rpc.supportsMethod('kb.wiki.generate') ? t('kb.quality.unsupported') : (wikiBusy ? t('knowledgePages.wiki.busy') : '')"
          data-testid="kb-wiki-generate"
          @click="generateWiki"
        >
          {{ wikiBusy ? t('knowledgePages.wiki.busy') : t('knowledgePages.wiki.submit') }}
        </button>
      </div>
      <p v-if="wikiNotice" :class="wikiOK ? 'ok' : 'err'" role="status">{{ wikiNotice }}</p>
    </section>

    <section class="kb-card" data-testid="kb-card-lint">
      <h2>{{ t('knowledgePages.card.title') }}</h2>
      <p class="kb-sub">{{ t('knowledgePages.card.subtitle') }}</p>
      <p v-if="cardIssues.length === 0" class="ok" role="status">{{ t('knowledgePages.card.ok') }}</p>
      <ul v-else>
        <li v-for="issue in cardIssues" :key="`${issue.pageId}:${issue.kind}:${issue.detail}`">
          <strong>{{ pageTitle(issue.pageId) }}</strong>
          <span class="meta">{{ t(`knowledgePages.card.kinds.${issue.kind}`) }}</span>
          <code v-if="issue.detail" class="kb-hash">{{ issue.detail }}</code>
        </li>
      </ul>
    </section>

    <section class="kb-card">
      <h2>{{ t('knowledgePages.all.title', { count: pages.length }) }}</h2>
      <ErrorState v-if="pagesError" :message="pagesError" :on-retry="load" />
      <ul>
        <li v-for="p in visiblePages" :key="p.id">
          <strong>{{ p.title }}</strong>
          <span class="tags">{{ (p.tags || []).join(', ') }}</span>
          <span class="meta">{{ t('knowledgePages.all.usage', { count: p.useCount ?? 0 }) }}</span>
        </li>
        <li v-if="pages.length === 0">{{ t('knowledgePages.all.empty') }}</li>
      </ul>
      <button v-if="visibleCount < pages.length" type="button" @click="visibleCount += 20">
        {{ t('artifacts.loadMore') }}
      </button>
    </section>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, reactive, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import ErrorState from '@/components/ErrorState.vue'
import { useRpcStore } from '@/stores/rpc'
import {
  lintKnowledgePages,
  type KnowledgeCardIssue,
} from '@/utils/knowledgeCard'

const { t } = useI18n()

interface PageInfo {
  id: string
  title: string
  tags?: string[]
  useCount?: number
  updatedAt?: number
  content?: string
  score?: number
}

const rpc = useRpcStore()
const pages = ref<PageInfo[]>([])

/* ── Knowledge Card lint（编译式 Wiki L1 结构闸）────────────────────────
 * 解析约定与 core/src/kb/knowledge_card.rs::render_markdown 是同一份格式；
 * Rust 侧是权威实现，这里只对现有知识页做同口径的结构检查。
 */
const CARD_STALE_AFTER_MS = 30 * 24 * 60 * 60 * 1000
const cardIssues = computed<KnowledgeCardIssue[]>(() =>
  lintKnowledgePages(pages.value, Date.now(), CARD_STALE_AFTER_MS),
)
function pageTitle(pageId: string): string {
  return pages.value.find((page) => page.id === pageId)?.title ?? pageId
}
const visibleCount = ref(20)
const visiblePages = computed(() => pages.value.slice(0, visibleCount.value))
const pagesError = ref('')
const results = ref<PageInfo[]>([])
const searchError = ref('')
const searched = ref(false)
const notice = ref('')
const noticeOK = ref(true)
const saving = ref(false)
const query = ref('')
const form = reactive({ title: '', tags: '', content: '' })

function readableError(e: unknown): string {
  return e instanceof Error ? e.message : String(e)
}

async function load(): Promise<void> {
  pagesError.value = ''
  try {
    const d = await rpc.call<{ pages: PageInfo[] }>('pages.list', {})
    pages.value = d.pages || []
  } catch (e) {
    // 读取失败不能渲染成“知识库为空”：异常态与空态必须分开。
    pages.value = []
    pagesError.value = `${t('knowledgePages.callFailed')} ${readableError(e)}`
  }
}

interface HybridHit {
  title: string
  chunk: string
  citation?: string
  source_path?: string
  bm25_score: number
  vector_score: number
  fused_score: number
}
interface EvidenceRecord {
  citation: string
  title: string
  text: string
  source_path: string
  locator: string
  content_sha256: string
}
const hybridQuery = ref('')
const hybridBusy = ref(false)
const hybridResults = ref<HybridHit[]>([])
const hybridSearched = ref(false)
const hybridEngine = ref('')
const hybridError = ref('')
const evidenceCitation = ref('')
const evidenceRecord = ref<EvidenceRecord | null>(null)
const evidenceBusy = ref(false)
const evidenceError = ref('')

async function openEvidence(hit: HybridHit): Promise<void> {
  const citation = (hit.citation || '').trim()
  if (!citation || evidenceBusy.value) return
  evidenceCitation.value = citation
  evidenceRecord.value = null
  evidenceError.value = ''
  evidenceBusy.value = true
  try {
    const res = await rpc.call<{ ok?: boolean; evidence?: EvidenceRecord; error?: string; code?: string }>(
      'kb.evidence.get',
      { citation },
    )
    if (res.ok === false || !res.evidence) {
      evidenceError.value = res.error || res.code || t('knowledgePages.callFailed')
      return
    }
    evidenceRecord.value = res.evidence
  } catch (e) {
    evidenceError.value = `${t('knowledgePages.callFailed')} ${readableError(e)}`
  } finally {
    evidenceBusy.value = false
  }
}

/* ── Repo Wiki（kb.wiki.generate：codeintel 索引 → 确定性 wiki 页 → 知识页存储）── */

interface WikiReport {
  pagesCreated: number
  removedStale: number
  filesInMap: number
  symbolsInMap: number
  totalFiles: number
  totalSymbols: number
  truncated: boolean
}

const wikiWorkspace = ref('')
const wikiBusy = ref(false)
const wikiNotice = ref('')
const wikiOK = ref(true)

async function generateWiki(): Promise<void> {
  wikiBusy.value = true
  wikiNotice.value = ''
  try {
    const params: { workspace?: string } = {}
    const ws = wikiWorkspace.value.trim()
    if (ws) params.workspace = ws
    const d = await rpc.call<{ ok: boolean; report?: WikiReport; error?: string }>('kb.wiki.generate', params)
    if (d.ok && d.report) {
      wikiOK.value = true
      wikiNotice.value = t('knowledgePages.wiki.done', {
        pages: d.report.pagesCreated,
        files: d.report.filesInMap,
        symbols: d.report.symbolsInMap,
        stale: d.report.removedStale,
      })
      await load()
    } else {
      wikiOK.value = false
      wikiNotice.value = d.error || t('knowledgePages.callFailed')
    }
  } catch (e) {
    wikiOK.value = false
    wikiNotice.value = `${t('knowledgePages.callFailed')} ${readableError(e)}`
  } finally {
    wikiBusy.value = false
  }
}

/* ── 知识库质量报告 / 文档列表 / 从文件导入 ─────────────────────────── */

interface KbStatus {
  documents: number
  chunks: number
  engine: string
  persisted: boolean
  storePath: string
  duplicatesRejected: number
  denoisedDropped: number
  rejected: number
  lastIngestAt: string
  sizeBytes: number
}

interface KbDoc {
  doc_id: string
  title: string
  chunks: number
  hash: string
}

function emptyKbStatus(): KbStatus {
  return {
    documents: 0,
    chunks: 0,
    engine: '',
    persisted: false,
    storePath: '',
    duplicatesRejected: 0,
    denoisedDropped: 0,
    rejected: 0,
    lastIngestAt: '',
    sizeBytes: 0,
  }
}

const kbStatus = ref<KbStatus>(emptyKbStatus())
const kbDocs = ref<KbDoc[]>([])
const kbUnsupported = ref(false)
const kbError = ref('')
const importPath = ref('')
const importing = ref(false)
const importNotice = ref('')
const importOK = ref(true)
const STORAGE_KEY = 'marguerite.knowledge.workspace'

try {
  const stored = JSON.parse(sessionStorage.getItem(STORAGE_KEY) || 'null') as {
    form?: Partial<typeof form>
    query?: unknown
    hybridQuery?: unknown
    importPath?: unknown
  } | null
  if (stored && typeof stored === 'object') {
    if (stored.form && typeof stored.form === 'object') {
      if (typeof stored.form.title === 'string') form.title = stored.form.title
      if (typeof stored.form.tags === 'string') form.tags = stored.form.tags
      if (typeof stored.form.content === 'string') form.content = stored.form.content
    }
    if (typeof stored.query === 'string') query.value = stored.query
    if (typeof stored.hybridQuery === 'string') hybridQuery.value = stored.hybridQuery
    if (typeof stored.importPath === 'string') importPath.value = stored.importPath
  }
} catch (error) {
  // 存储不可用时保留当前挂载内的编辑能力；原因留痕。
  console.warn('[knowledge-pages] 恢复上次编辑内容失败，按空白表单处理', error)
}

let draftPersistWarned = false
watch([form, query, hybridQuery, importPath], () => {
  try {
    sessionStorage.setItem(STORAGE_KEY, JSON.stringify({
      form: { title: form.title, tags: form.tags, content: form.content },
      query: query.value,
      hybridQuery: hybridQuery.value,
      importPath: importPath.value,
    }))
  } catch (error) {
    // 隐私模式或额度不足不影响当前编辑；只提示一次，避免每次按键都刷屏。
    if (!draftPersistWarned) {
      draftPersistWarned = true
      console.warn('[knowledge-pages] 编辑内容无法写入 sessionStorage，本次会话不再重试提示', error)
    }
  }
}, { deep: true, flush: 'sync' })

function obj(value: unknown): Record<string, unknown> {
  return value && typeof value === 'object' ? value as Record<string, unknown> : {}
}
function str(value: unknown): string {
  return typeof value === 'string' ? value : ''
}
function num(value: unknown): number {
  return typeof value === 'number' && Number.isFinite(value) ? value : 0
}

function normalizeKbStatus(value: unknown): KbStatus {
  const d = obj(value)
  return {
    documents: num(d.documents),
    chunks: num(d.chunks),
    engine: str(d.engine),
    persisted: d.persisted === true,
    storePath: str(d.storePath) || str(d.path),
    duplicatesRejected: num(d.duplicatesRejected ?? d.duplicateRejected),
    denoisedDropped: num(d.denoisedDropped ?? d.denoisedRejected),
    rejected: num(d.rejected),
    lastIngestAt: str(d.lastIngestAt),
    sizeBytes: num(d.sizeBytes),
  }
}

function formatBytes(bytes: number): string {
  if (bytes <= 0) return '0 B'
  if (bytes < 1024) return `${bytes} B`
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`
}

async function loadKb(): Promise<void> {
  if (!rpc.supportsMethod('kb.status')) {
    kbUnsupported.value = true
    return
  }
  kbError.value = ''
  try {
    kbStatus.value = normalizeKbStatus(await rpc.call('kb.status', {}))
    const listed = obj(await rpc.call('kb.list', {}))
    const docs = Array.isArray(listed.documents) ? listed.documents : []
    kbDocs.value = docs.map((entry) => {
      const d = obj(entry)
      return {
        doc_id: str(d.doc_id),
        title: str(d.title) || str(d.doc_id),
        chunks: num(d.chunks),
        hash: str(d.hash),
      }
    })
  } catch (e) {
    kbError.value = `${t('kb.quality.failed')} ${readableError(e)}`
  }
}

async function deleteDoc(doc: KbDoc): Promise<void> {
  if (!window.confirm(t('kb.quality.deleteConfirm', { title: doc.title }))) return
  try {
    const res = obj(await rpc.call('kb.delete', { doc_id: doc.doc_id }))
    if (res.ok === false) {
      kbError.value = str(res.error) || t('kb.quality.failed')
      return
    }
    await loadKb()
  } catch (e) {
    kbError.value = `${t('kb.quality.failed')} ${readableError(e)}`
  }
}

async function importFile(): Promise<void> {
  const path = importPath.value.trim()
  if (!path || importing.value) return
  importing.value = true
  importNotice.value = ''
  try {
    const res = obj(await rpc.call('kb.ingest_file', { path }))
    if (res.ok === false) {
      importOK.value = false
      const code = str(res.code)
      importNotice.value = code === 'PATH_OUTSIDE_ROOTS'
        ? t('kb.quality.outsideRoots', { roots: Array.isArray(res.roots) ? res.roots.join(', ') : '' })
        : `${code ? `[${code}] ` : ''}${str(res.error) || t('kb.quality.importFailed')}`
      return
    }
    importOK.value = true
    importNotice.value = res.deduped === true
      ? t('kb.quality.deduped', { id: str(res.doc_id) })
      : t('kb.quality.imported', { id: str(res.doc_id) })
    importPath.value = ''
    await loadKb()
  } catch (e) {
    importOK.value = false
    importNotice.value = `${t('kb.quality.importFailed')} ${readableError(e)}`
  } finally {
    importing.value = false
  }
}

async function doHybridSearch() {
  if (!hybridQuery.value.trim()) return
  hybridBusy.value = true
  hybridError.value = ''
  try {
    const r = await rpc.call<{ engine: string; items: HybridHit[] }>('kb.search.hybrid', { query: hybridQuery.value.trim(), topK: 5 })
    hybridResults.value = r.items ?? []
    hybridEngine.value = r.engine ?? ''
    hybridSearched.value = true
  } catch (e) {
    hybridResults.value = []
    hybridSearched.value = true
    hybridError.value = `${t('knowledgePages.callFailed')} ${readableError(e)}`
  } finally { hybridBusy.value = false }
}

onMounted(() => {
  void load()
  void loadKb()
})

async function addPage(): Promise<void> {
  saving.value = true
  notice.value = ''
  try {
    const tags = form.tags.split(',').map((s) => s.trim()).filter(Boolean)
    const d = await rpc.call<{ success: boolean; message: string }>('pages.add', {
      title: form.title.trim(),
      content: form.content,
      tags,
    })
    noticeOK.value = !!d.success
    notice.value = d.message || (d.success ? t('knowledgePages.saved') : t('knowledgePages.saveFailed'))
    if (d.success) {
      form.title = ''
      form.tags = ''
      form.content = ''
      await load()
    }
  } catch {
    noticeOK.value = false
    notice.value = t('knowledgePages.callFailed')
  } finally {
    saving.value = false
  }
}

async function doSearch(): Promise<void> {
  searched.value = true
  searchError.value = ''
  try {
    const d = await rpc.call<{ pages: PageInfo[] }>('pages.search', { q: query.value, topK: 10 })
    results.value = d.pages || []
  } catch (e) {
    results.value = []
    searchError.value = `${t('knowledgePages.callFailed')} ${readableError(e)}`
  }
}
</script>

<style scoped>
.knowledge-view { padding: 16px 20px 48px; max-width: 860px; }
.kb-head h1 { margin: 0 0 var(--sp-1); font-size: var(--fs-lg); font-weight: 650; }
.kb-sub { margin: 0 0 var(--sp-4); opacity: 0.75; font-size: var(--fs-xs); }
.kb-card { background: var(--card); border: 1px solid var(--hairline); border-radius: var(--radius-md); padding: var(--sp-4) var(--sp-4); margin-bottom: var(--sp-4); }
.kb-card h2 { margin: 0 0 var(--sp-3); font-size: var(--fs-md); font-weight: 600; }
input, textarea { width: 100%; box-sizing: border-box; margin: var(--sp-1) 0 var(--sp-2); padding: 7px 10px; border-radius: var(--radius-sm); border: 1px solid var(--border-strong); background: var(--bg); color: var(--text); font: inherit; }
button { padding: 7px 14px; border-radius: var(--radius-sm); border: 1px solid var(--hairline); background: transparent; color: inherit; cursor: pointer; }
button:disabled { opacity: 0.45; cursor: default; }
.row { display: flex; gap: var(--sp-2); align-items: center; }
.row input { flex: 1; }
ul { margin: var(--sp-2) 0 0; padding-left: var(--sp-4); }
li { margin: var(--sp-2) 0; }
pre { background: color-mix(in srgb, var(--bg) 80%, var(--card)); border: 1px solid var(--hairline); border-radius: var(--radius-sm); padding: var(--sp-2) var(--sp-3); white-space: pre-wrap; margin: var(--sp-1) 0 0; font-size: var(--fs-xs); }
.score { opacity: 0.7; margin-left: var(--sp-2); }
.tags, .meta { opacity: 0.65; margin-left: var(--sp-2); font-size: var(--fs-xs); }
.ok { color: var(--accent); }
.err { color: var(--danger); }
.kb-quality { display: flex; flex-wrap: wrap; gap: var(--sp-2); margin-bottom: var(--sp-2); }
.kb-quality__stat { display: flex; flex-direction: column; align-items: center; gap: 2px; min-width: 84px; padding: var(--sp-2) var(--sp-3); border: 1px solid var(--hairline); border-radius: var(--radius-md); background: var(--bg); }
.kb-quality__num { font-family: var(--font-mono, monospace); font-size: var(--fs-sm); font-weight: 650; color: var(--text); }
.kb-quality__label { font-size: var(--fs-2xs); color: var(--text-dim); }
.kb-quality__path { word-break: break-all; }
.kb-import { margin-top: var(--sp-2); }
.kb-docs { list-style: none; padding: 0; margin: var(--sp-3) 0 0; }
.kb-docs li { display: flex; align-items: center; gap: var(--sp-2); padding: var(--sp-1) var(--sp-2); border: 1px solid var(--hairline); border-radius: var(--radius-sm); margin: var(--sp-1) 0; }
.kb-hash { font-family: var(--font-mono, monospace); font-size: var(--fs-2xs); color: var(--text-dim); }
.kb-del { margin-left: auto; padding: 2px 8px; font-size: var(--fs-2xs); }
</style>
