<script setup lang="ts">
import { onMounted, ref, shallowRef, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import { useRpcStore } from '@/stores/rpc'

const { t } = useI18n()
const rpc = useRpcStore()

interface KbHit { docId: string; title: string; chunk: string; score: number; citation?: string; locator?: string }
interface KbEvidence { text: string; locator?: string | null; content_sha256: string }
interface KbCard { id: string; title: string; claims: string[]; evidence: string[]; verification: string; compiled_by: string }
interface KbDoc { doc_id: string; title: string; chunks: number }

const state = ref<'loading' | 'ready' | 'unsupported' | 'error'>('loading')
const statusError = ref('')
const query = ref('')
const searching = ref(false)
const hasSearched = ref(false)
const searchError = ref('')
const docsError = ref('')
const items = shallowRef<KbHit[]>([])
const documents = ref(0)
const chunks = ref(0)
const engine = ref('')
const docList = ref<KbDoc[]>([])
const showIngest = ref(false)
const ingestTitle = ref('')
const ingestText = ref('')
const ingesting = ref(false)
const ingestMsg = ref('')
const evidence = shallowRef<KbEvidence | null>(null)
const evidenceError = ref('')
const compilingDoc = ref('')
const cloudConsentDoc = ref('')
const cloudConsent = ref(false)
const cards = shallowRef<KbCard[]>([])
const cardMessage = ref('')
const linting = ref(false)
const lintIssues = shallowRef<Array<{ card_id: string; kind: string; detail: string }>>([])
const lintScanned = ref(0)
const lintRan = ref(false)

function ov(value: unknown): Record<string, unknown> {
  return value && typeof value === 'object' ? value as Record<string, unknown> : {}
}
function tv(value: unknown): string { return typeof value === 'string' ? value : '' }
function nv(value: unknown): number { return typeof value === 'number' && Number.isFinite(value) ? value : 0 }
function errorText(value: unknown): string { return value instanceof Error ? value.message : String(value) }

async function loadStatus() {
  state.value = 'loading'
  statusError.value = ''
  try {
    // 冷加载/切换分区时 WS 可能还在握手：先等连接，别把「未连接」当成「网关不支持」。
    if (!rpc.isConnected) await rpc.waitForConnection(10_000)
    if (!rpc.supportsMethod('kb.status')) {
      state.value = 'unsupported'
      return
    }
    const result = ov(await rpc.call('kb.status', {}))
    documents.value = nv(result.documents)
    chunks.value = nv(result.chunks)
    engine.value = tv(result.engine) || 'bm25'
    state.value = 'ready'
    void loadDocs()
    void loadCards()
  } catch (e) {
    statusError.value = errorText(e)
    state.value = 'error'
  }
}

async function loadDocs() {
  docsError.value = ''
  try {
    const result = ov(await rpc.call('kb.list', {}))
    docList.value = Array.isArray(result.documents) ? result.documents as KbDoc[] : []
  } catch (e) { docsError.value = errorText(e) }
}

async function search() {
  const q = query.value.trim()
  if (!q || searching.value) return
  searching.value = true
  hasSearched.value = true
  searchError.value = ''
  try {
    const result = ov(await rpc.call('kb.search', { query: q, topK: 8 }))
    if (result.ok === false) {
      items.value = []
      searchError.value = tv(result.error) || t('settings.knowledgeBase.searchError')
      return
    }
    items.value = Array.isArray(result.items)
      ? result.items.map((v: unknown) => {
          const d = ov(v)
          const anchor = ov(d.evidence)
          return {
            docId: tv(d.doc_id), title: tv(d.title) || tv(d.doc_id), chunk: tv(d.chunk), score: nv(d.score),
            citation: tv(d.citation) || undefined,
            locator: tv(d.locator) || tv(anchor.locator) || undefined,
          }
        }).filter((h: KbHit) => h.docId)
      : []
  } catch (e) {
    items.value = []
    searchError.value = errorText(e)
  } finally { searching.value = false }
}

async function removeDoc(docId: string) {
  docsError.value = ''
  try {
    const result = ov(await rpc.call('kb.delete', { doc_id: docId }))
    if (result.ok === false) {
      docsError.value = tv(result.error) || t('settings.knowledgeBase.ingestFailed')
      return
    }
    await loadStatus()
  } catch (e) { docsError.value = errorText(e) }
}

async function doIngest() {
  if (!ingestTitle.value.trim() || !ingestText.value.trim()) return
  ingesting.value = true
  ingestMsg.value = ''
  try {
    const result = ov(await rpc.call('kb.ingest', { title: ingestTitle.value.trim(), text: ingestText.value }))
    if (result.ok === true && result.ingested === true) {
      ingestMsg.value = t('settings.knowledgeBase.ingestDone')
      ingestTitle.value = ''; ingestText.value = ''
      showIngest.value = false
      await loadStatus()
    } else {
      ingestMsg.value = tv(result.error) || t('settings.knowledgeBase.ingestFailed')
    }
  } catch (e) { ingestMsg.value = String(e) } finally { ingesting.value = false }
}

async function openEvidence(citation?: string) {
  if (!citation || !rpc.supportsMethod('kb.evidence.get')) return
  evidenceError.value = ''
  evidence.value = null
  try {
    const result = ov(await rpc.call('kb.evidence.get', { citation }))
    if (result.ok === false) {
      evidenceError.value = tv(result.error) || tv(result.code) || t('settings.knowledgeBase.evidenceFailed')
      return
    }
    const raw = ov(result.evidence)
    evidence.value = {
      text: tv(raw.text),
      locator: tv(raw.locator) || null,
      content_sha256: tv(raw.content_sha256),
    }
  } catch (e) { evidenceError.value = errorText(e) }
}

async function loadCards() {
  if (!rpc.supportsMethod('kb.cards.list')) return
  try {
    const result = ov(await rpc.call('kb.cards.list', { activeOnly: true }))
    cards.value = Array.isArray(result.cards) ? result.cards as KbCard[] : []
  } catch (e) { cardMessage.value = errorText(e) }
}

function requestCloudCompile(docId: string) {
  if (cloudConsentDoc.value === docId && cloudConsent.value) {
    void compileCard(docId, 'cloud_model')
    return
  }
  cloudConsentDoc.value = docId
  cloudConsent.value = false
}

function onCloudConsentChange(event: Event) {
  cloudConsent.value = (event.target as HTMLInputElement).checked
}

async function compileCard(docId: string, mode: 'deterministic' | 'cloud_model') {
  if (mode === 'cloud_model' && (!cloudConsent.value || cloudConsentDoc.value !== docId)) return
  compilingDoc.value = docId
  cardMessage.value = ''
  try {
    const params: Record<string, unknown> = { doc_id: docId, mode }
    if (mode === 'cloud_model') params.cloud_consent = true
    const result = ov(await rpc.call('kb.cards.compile', params))
    if (result.ok === false) {
      cardMessage.value = tv(result.error) || tv(result.code) || t('settings.knowledgeBase.compileFailed')
      return
    }
    cloudConsentDoc.value = ''
    cloudConsent.value = false
    cardMessage.value = t('settings.knowledgeBase.compileDone')
    await loadCards()
  } catch (e) { cardMessage.value = errorText(e) } finally { compilingDoc.value = '' }
}

function formatScore(score: number): string { return (score * 100).toFixed(0) }

async function lintCards() {
  if (!rpc.supportsMethod('kb.cards.lint') || linting.value) return
  linting.value = true
  cardMessage.value = ''
  try {
    const result = ov(await rpc.call('kb.cards.lint', {}))
    if (result.error) {
      cardMessage.value = tv(result.error) || t('settings.knowledgeBase.lintFailed')
      return
    }
    lintIssues.value = Array.isArray(result.issues)
      ? (result.issues as Array<{ card_id: string; kind: string; detail: string }>)
      : []
    lintScanned.value = nv(result.scanned)
    lintRan.value = true
  } catch (e) {
    cardMessage.value = errorText(e)
  } finally {
    linting.value = false
  }
}

function recheckSupport() {
  if (!rpc.isConnected) rpc.reconnect()
  else void loadStatus()
}

// 首次挂载就要读，否则方法表已就绪时 state 停在 loading，页面永远停在「加载中」。
onMounted(() => { void loadStatus() })

// 方法表在握手完成时才填充；热切换/重连丢了接口时按分区状态重探，而不是只探一次。
watch([() => rpc.state, () => rpc.methods?.length ?? 0], () => {
  if (!rpc.isConnected) return
  if (state.value === 'unsupported' || state.value === 'error') void loadStatus()
})
</script>

<template>
  <section class="kb-panel" data-testid="settings-knowledge-base">
    <header class="kb-panel__head">
      <h3 class="kb-panel__title">{{ t('settings.knowledgeBase.title') }}</h3>
      <p class="kb-panel__description">{{ t('settings.knowledgeBase.description') }}</p>
    </header>

    <div v-if="state === 'loading'" class="kb-panel__hint" role="status">{{ t('shared.loading') }}</div>
    <div v-else-if="state === 'error'" class="kb-error" role="alert" data-testid="kb-status-error">
      <span>{{ statusError }}</span>
    </div>
    <div v-else-if="state === 'unsupported'" class="kb-panel__unsupported">
      <Icon name="info" :size="18" />
      <div>
        <p class="kb-panel__unsupported-title">{{ t('settings.knowledgeBase.upgradeTitle') }}</p>
        <p class="kb-panel__hint">{{ t('settings.knowledgeBase.upgradeDescription') }}</p>
        <button class="btn btn--sm" type="button" @click="recheckSupport">
          {{ t('settings.knowledgeBase.recheck') }}
        </button>
      </div>
    </div>

    <template v-else>
      <div class="kb-panel__stats">
        <div class="kb-stat">
          <span class="kb-stat__num">{{ documents }}</span>
          <span class="kb-stat__label">{{ t('settings.knowledgeBase.documents', { count: documents }) }}</span>
        </div>
        <div class="kb-stat">
          <span class="kb-stat__num">{{ chunks }}</span>
          <span class="kb-stat__label">{{ t('settings.knowledgeBase.chunks', { count: chunks }) }}</span>
        </div>
        <div class="kb-stat">
          <span class="kb-stat__num">{{ engine }}</span>
          <span class="kb-stat__label">{{ t('settings.knowledgeBase.engine') }}</span>
        </div>
        <button class="btn btn--ghost btn--sm" @click="showIngest = !showIngest">
          <Icon name="plus" :size="14" /><span>{{ t('settings.knowledgeBase.ingestOpen') }}</span>
        </button>
      </div>

      <div v-if="showIngest" class="kb-ingest">
        <input v-model="ingestTitle" class="kb-input" :placeholder="t('settings.knowledgeBase.ingestTitlePlaceholder')" />
        <textarea v-model="ingestText" class="kb-textarea" rows="4" :placeholder="t('settings.knowledgeBase.ingestTextPlaceholder')"></textarea>
        <div class="kb-ingest__actions">
          <span v-if="ingestMsg" class="kb-ingest__msg">{{ ingestMsg }}</span>
          <button class="btn btn--primary btn--sm" :disabled="ingesting" @click="doIngest">{{ t('settings.knowledgeBase.ingestSubmit') }}</button>
        </div>
      </div>

      <div class="kb-search">
        <div class="kb-search__bar">
          <Icon name="search" :size="16" />
          <input
            v-model="query"
            class="kb-search__input"
            data-testid="kb-search-input"
            :placeholder="t('settings.knowledgeBase.searchPlaceholder')"
            @keyup.enter="search"
          />
          <button class="btn btn--primary btn--sm" data-testid="kb-search-button" :disabled="searching" @click="search">
            {{ t('settings.knowledgeBase.searchAction') }}
          </button>
        </div>
        <div v-if="searchError" class="kb-error" role="alert" data-testid="kb-search-error">
          <strong>{{ t('settings.knowledgeBase.searchErrorTitle') }}</strong>
          <span>{{ searchError }}</span>
        </div>
        <div v-else-if="items.length" class="kb-results">
          <div v-for="(hit, i) in items" :key="i" class="kb-hit">
            <div class="kb-hit__head">
              <span class="kb-hit__title">{{ hit.title }}</span>
              <span class="kb-hit__score">{{ formatScore(hit.score) }}%</span>
            </div>
            <p class="kb-hit__chunk">{{ hit.chunk }}</p>
            <div class="kb-hit__actions">
              <span v-if="hit.locator" class="kb-hit__locator">{{ hit.locator }}</span>
              <button
                v-if="hit.citation && rpc.supportsMethod('kb.evidence.get')"
                class="btn btn--ghost btn--sm"
                type="button"
                data-testid="kb-open-evidence"
                @click="openEvidence(hit.citation)"
              >{{ t('settings.knowledgeBase.openEvidence') }}</button>
            </div>
          </div>
        </div>
        <p v-else-if="hasSearched && !searchError" class="kb-results__empty">{{ t('settings.knowledgeBase.noResults') }}</p>
        <div v-if="evidence || evidenceError" class="kb-evidence" data-testid="kb-evidence-detail" role="status">
          <strong>{{ evidence?.locator || t('settings.knowledgeBase.documentLevelEvidence') }}</strong>
          <p>{{ evidence?.text || evidenceError }}</p>
          <code v-if="evidence?.content_sha256">sha256:{{ evidence.content_sha256 }}</code>
        </div>
      </div>

      <label
        v-if="cloudConsentDoc"
        class="kb-consent"
        data-testid="kb-cloud-consent"
      >
        <input v-model="cloudConsent" type="checkbox" @change="onCloudConsentChange($event)">
        <span>{{ t('settings.knowledgeBase.cloudConsent') }}</span>
      </label>
      <p v-if="cardMessage" class="kb-ingest__msg" role="status">{{ cardMessage }}</p>

      <div v-if="rpc.supportsMethod('kb.cards.lint')" class="kb-cards-lint" data-testid="kb-cards-lint">
        <button
          class="btn btn--ghost btn--sm"
          type="button"
          :disabled="linting"
          @click="lintCards"
        >{{ t('settings.knowledgeBase.lintCards') }}</button>
        <p v-if="lintRan && lintIssues.length === 0" class="kb-sub">
          {{ t('settings.knowledgeBase.lintClean', { count: lintScanned }) }}
        </p>
        <ul v-if="lintIssues.length" class="kb-docs" data-testid="kb-lint-issues">
          <li v-for="(issue, index) in lintIssues" :key="`${issue.card_id}-${index}`">
            <code>{{ issue.card_id }}</code> · <b>{{ issue.kind }}</b> · {{ issue.detail }}
          </li>
        </ul>
      </div>

      <div v-if="cards.length" class="kb-cards" data-testid="kb-cards">
        <h4 class="kb-docs__title">{{ t('settings.knowledgeBase.cardsTitle') }}</h4>
        <article v-for="card in cards" :key="card.id" class="kb-card">
          <div class="kb-card__head">
            <b>{{ card.title }}</b>
            <span>{{ card.compiled_by }} · {{ t('settings.knowledgeBase.structuralOnly') }}</span>
          </div>
          <ul>
            <li v-for="(claim, index) in card.claims" :key="index">
              {{ claim }}
              <code v-if="card.evidence[index]">{{ card.evidence[index].split('#')[0] }}</code>
            </li>
          </ul>
        </article>
      </div>

      <p v-if="docsError" class="kb-error" role="alert" data-testid="kb-docs-error">{{ docsError }}</p>
      <div v-if="docList.length" class="kb-docs">
        <h4 class="kb-docs__title">{{ t('settings.knowledgeBase.indexedDocs') }}</h4>
        <div v-for="doc in docList" :key="doc.doc_id" class="kb-doc">
          <span class="kb-doc__title">{{ doc.title }}</span>
          <span class="kb-doc__meta">{{ t('settings.knowledgeBase.chunks', { count: doc.chunks }) }}</span>
          <button
            v-if="rpc.supportsMethod('kb.cards.compile')"
            class="btn btn--ghost btn--sm"
            type="button"
            :disabled="compilingDoc === doc.doc_id"
            @click="compileCard(doc.doc_id, 'deterministic')"
          >{{ t('settings.knowledgeBase.compileLocal') }}</button>
          <button
            v-if="rpc.supportsMethod('kb.cards.compile')"
            class="btn btn--ghost btn--sm"
            type="button"
            data-testid="kb-compile-cloud"
            :disabled="compilingDoc === doc.doc_id"
            @click="requestCloudCompile(doc.doc_id)"
          >{{ t('settings.knowledgeBase.compileCloud') }}</button>
          <button class="kb-doc__del" @click="removeDoc(doc.doc_id)" :title="t('common.delete')">
            <Icon name="trash" :size="14" />
          </button>
        </div>
      </div>
    </template>
  </section>
</template>

<style scoped>
.kb-panel { display: flex; flex-direction: column; gap: var(--sp-4); }
.kb-panel__head { display: flex; flex-direction: column; gap: var(--sp-1); }
.kb-panel__title { font-size: var(--fs-md); font-weight: 600; margin: 0; }
.kb-panel__description { font-size: var(--fs-xs); color: var(--text-muted); margin: 0; }
.kb-panel__unsupported { display: flex; gap: var(--sp-3); align-items: flex-start; padding: var(--sp-4); background: var(--bg); border-radius: var(--radius-md); border: 1px solid var(--hairline); }
.kb-panel__unsupported-title { font-size: var(--fs-xs); font-weight: 600; margin: 0 0 var(--sp-1); }
.kb-panel__hint { font-size: var(--fs-xs); color: var(--text-muted); margin: 0; line-height: 1.5; }
.kb-panel__stats { display: flex; align-items: center; gap: var(--sp-4); padding: var(--sp-3); background: var(--bg); border-radius: var(--radius-md); border: 1px solid var(--hairline); }
.kb-stat { display: flex; flex-direction: column; align-items: center; }
.kb-stat__num { font-size: var(--fs-lg); font-weight: 700; font-family: var(--font-mono, monospace); }
.kb-stat__label { font-size: var(--fs-2xs); color: var(--text-dim); }
.kb-ingest { display: flex; flex-direction: column; gap: var(--sp-2); padding: var(--sp-3); background: var(--bg); border-radius: var(--radius-md); border: 1px solid var(--hairline); }
.kb-input { padding: 7px 10px; border-radius: var(--radius-sm); border: 1px solid var(--border-strong); background: var(--card); color: var(--text); font-size: var(--fs-xs); outline: none; }
.kb-input:focus { border-color: var(--accent); }
.kb-textarea { padding: var(--sp-2) var(--sp-3); border-radius: var(--radius-sm); border: 1px solid var(--border-strong); background: var(--card); color: var(--text); font-size: var(--fs-xs); outline: none; resize: vertical; }
.kb-textarea:focus { border-color: var(--accent); }
.kb-ingest__actions { display: flex; justify-content: flex-end; align-items: center; gap: var(--sp-2); }
.kb-ingest__msg { font-size: var(--fs-2xs); color: var(--ok); }
.kb-search__bar { display: flex; align-items: center; gap: var(--sp-2); }
.kb-search__input { flex: 1; padding: 7px 10px; border-radius: var(--radius-sm); border: 1px solid var(--border-strong); background: var(--card); color: var(--text); font-size: var(--fs-xs); outline: none; }
.kb-search__input:focus { border-color: var(--accent); }
.kb-results { display: flex; flex-direction: column; gap: var(--sp-2); margin-top: var(--sp-3); }
.kb-results__empty { font-size: var(--fs-xs); color: var(--text-muted); margin: var(--sp-3) 0 0; }
.kb-error { display: flex; gap: var(--sp-2); color: var(--danger); font-size: var(--fs-xs); margin: var(--sp-2) 0 0; }
.kb-hit { padding: var(--sp-3); background: var(--bg); border-radius: var(--radius-sm); border: 1px solid var(--hairline); }
.kb-hit__head { display: flex; justify-content: space-between; align-items: center; }
.kb-hit__title { font-size: var(--fs-xs); font-weight: 600; }
.kb-hit__score { font-size: var(--fs-2xs); color: var(--accent); font-family: var(--font-mono, monospace); }
.kb-hit__chunk { font-size: var(--fs-2xs); color: var(--text-muted); margin: var(--sp-1) 0 0; line-height: 1.5; }
.kb-docs { display: flex; flex-direction: column; gap: var(--sp-1); }
.kb-docs__title { font-size: var(--fs-xs); font-weight: 600; margin: 0 0 var(--sp-1); }
.kb-doc { display: flex; align-items: center; gap: var(--sp-2); padding: var(--sp-2) var(--sp-3); background: var(--bg); border-radius: var(--radius-sm); font-size: var(--fs-2xs); }
.kb-doc__title { flex: 1; }
.kb-doc__meta { color: var(--text-dim); font-size: var(--fs-2xs); }
.kb-doc__del { background: none; border: none; color: var(--text-dim); cursor: pointer; padding: 2px; display: flex; }
.kb-doc__del:hover { color: var(--danger); }
.kb-hit__actions { display: flex; align-items: center; justify-content: space-between; gap: var(--sp-2); margin-top: var(--sp-2); }
.kb-hit__locator, .kb-evidence code, .kb-card code { color: var(--text-dim); font-size: var(--fs-2xs); overflow-wrap: anywhere; }
.kb-evidence, .kb-card { display: flex; flex-direction: column; gap: var(--sp-2); margin-top: var(--sp-2); padding: var(--sp-3); border: 1px solid var(--hairline); border-radius: var(--radius-sm); background: var(--bg); font-size: var(--fs-xs); }
.kb-evidence p, .kb-card p { margin: 0; line-height: 1.55; }
.kb-consent { display: flex; align-items: flex-start; gap: var(--sp-2); padding: var(--sp-3); border: 1px solid var(--warning, var(--hairline)); border-radius: var(--radius-sm); font-size: var(--fs-xs); line-height: 1.5; }
.kb-cards { display: flex; flex-direction: column; gap: var(--sp-2); }
.kb-card__head { display: flex; justify-content: space-between; gap: var(--sp-2); flex-wrap: wrap; }
.kb-card__head span { color: var(--text-dim); font-size: var(--fs-2xs); }
.kb-card ul { display: flex; flex-direction: column; gap: var(--sp-2); margin: 0; padding-left: 18px; }
.kb-card li { line-height: 1.5; }
.kb-doc { flex-wrap: wrap; }
</style>
