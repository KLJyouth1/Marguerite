<template>
  <div class="control-stage editor-stage" :class="{ 'editor-stage--focus': focusMode }">
    <header class="control-stage__header">
      <div class="control-stage__title-block">
        <h1 class="control-stage__title">{{ t('workspaceEditor.title') }}</h1>
        <p class="control-stage__subtitle">{{ t('workspaceEditor.subtitle') }}</p>
      </div>
      <div class="control-stage__actions">
        <!-- 专注模式：编辑器是大内容面，聚焦时只折叠标题块，保存/刷新必须留在原地 -->
        <button
          class="btn btn--ghost"
          type="button"
          :aria-pressed="focusMode"
          :title="focusMode ? t('chrome.focusModeOff') : t('chrome.focusMode')"
          data-testid="editor-focus-toggle"
          @click="focusMode = !focusMode"
        >
          <Icon :name="focusMode ? 'collapse' : 'expand'" :size="16" />
          <span>{{ focusMode ? t('chrome.focusModeOff') : t('chrome.focusMode') }}</span>
        </button>
        <button class="btn btn--ghost" :disabled="busy" @click="loadTree(treePath)">
          <Icon name="refresh" :size="16" /><span>{{ t('workspaceEditor.refresh') }}</span>
        </button>
        <button class="btn btn--primary" :disabled="busy || tabs.every(t => !t.dirty)" :title="tabs.every(t => !t.dirty) ? t('workbench.editor.diffEmpty') : (busy ? t('workspaceEditor.loading') : '')" @click="saveAll">
          <Icon name="save" :size="16" /><span>{{ t('workspaceEditor.saveAll') }}</span>
        </button>
      </div>
    </header>

    <!-- 统一错误态组件（含重试） -->
    <ErrorState v-if="error" :message="error" :on-retry="() => loadTree(treePath)" />

    <div class="editor-layout">
      <!-- 文件树 -->
      <aside class="editor-tree">
        <div class="editor-tree__toolbar">
          <button class="btn btn--sm btn--ghost" :disabled="treeStack.length === 0" :title="treeStack.length === 0 ? t('workspaceEditor.root') : ''" @click="goUp">{{ t('workspaceEditor.up') }}</button>
          <span class="editor-tree__path">{{ treePath || t('workspaceEditor.root') }}</span>
        </div>
        <div v-if="treeLoading" class="editor-empty">{{ t('workspaceEditor.loading') }}</div>
        <ul v-else class="editor-tree__list">
          <li v-for="e in visibleTreeEntries" :key="e.path" class="editor-tree__item">
            <button class="editor-tree__row" :class="{ 'editor-tree__row--file': e.kind === 'file' }" @click="onEntry(e)">
              <Icon :name="e.kind === 'directory' ? 'folder' : 'fileText'" :size="14" />
              <span>{{ e.name }}</span>
              <span v-if="isOpen(e.path)" class="editor-open-dot">●</span>
            </button>
          </li>
        </ul>
        <button v-if="treeVisibleCount < treeEntries.length" type="button" class="btn btn--sm btn--ghost editor-tree__more" @click="treeVisibleCount += 50">
          {{ t('artifacts.loadMore') }}
        </button>
        <div v-if="!treeLoading && treeEntries.length === 0" class="editor-empty">{{ t('workspaceEditor.emptyDir') }}</div>
      </aside>

      <!-- 多标签编辑器 -->
      <section class="editor-main">
        <div v-if="tabs.length === 0" class="editor-empty editor-empty--big">
          <Icon name="fileText" :size="34" />
          <p>{{ t('workspaceEditor.openHint') }}</p>
        </div>
        <template v-else>
          <div class="editor-tabs">
            <div
              v-for="tab in tabs"
              :key="tab.path"
              class="editor-tab"
              :class="{ 'editor-tab--active': tab.path === activePath, 'editor-tab--dirty': tab.dirty }"
            >
              <button type="button" class="editor-tab__activate" @click="activePath = tab.path">{{ tab.name }}</button>
              <button type="button" class="editor-tab__close" :aria-label="t('workbench.closeItem')" :title="t('workbench.closeItem')" @click.stop="closeTab(tab.path)">×</button>
            </div>
          </div>
          <textarea
            ref="editorAreaRef"
            v-model="activeContent"
            class="editor-area"
            spellcheck="false"
            @input="markDirty"
          ></textarea>
          <div class="editor-status">
            <span>{{ activePath }}</span>
            <span>{{ t('workspaceEditor.status', { lines: activeLines, chars: activeContent.length }) }}</span>
            <!-- 跳到行（§3.3-①）：只做定位，不做高亮/LSP/诊断——编辑器仍是
                 <textarea>，没有这些能力就不明说有。 -->
            <label class="editor-jump">
              <span>{{ t('workspaceEditor.jumpToLine') }}</span>
              <input
                v-model="jumpLineInput"
                class="editor-jump__input"
                type="number"
                min="1"
                :aria-label="t('workspaceEditor.jumpToLine')"
                data-testid="editor-jump-line"
                @keydown.enter="jumpToLineInputGo"
              />
              <button class="btn btn--sm btn--ghost" type="button" :disabled="!jumpLineInput.trim()" @click="jumpToLineInputGo">{{ t('workspaceEditor.jumpToLineGo') }}</button>
            </label>
            <button class="btn btn--sm btn--primary" :disabled="busy || !activeDirty" @click="saveTab(activePath)">{{ t('common.save') }}</button>
          </div>
        </template>
      </section>
    </div>

    <!-- 快照安全网：导出与恢复都必须是显式动作；恢复是破坏性的，
         因此绑定具体路径并要求同一路径二次确认，确认态 60s 后自动失效。 -->
    <section class="editor-snapshots" data-testid="editor-snapshots">
      <div class="editor-codeintel__head">
        <code>sandbox.snapshot.create / sandbox.snapshot.restore</code>
      </div>
      <div class="editor-codeintel__row">
        <input
          v-model="snapshotPath"
          class="editor-codeintel__input"
          type="text"
          spellcheck="false"
          :placeholder="t('workspaceEditor.snapshotPathPlaceholder')"
          :aria-label="t('workspaceEditor.snapshotPathPlaceholder')"
          data-testid="editor-snapshot-path"
          @input="onSnapshotPathInput"
        />
        <button
          class="btn btn--sm btn--ghost"
          type="button"
          :disabled="snapshotBusy"
          data-testid="editor-snapshot-create"
          @click="createSnapshot"
        >{{ t('workspaceEditor.snapshotCreate') }}</button>
        <button
          class="btn btn--sm btn--primary"
          type="button"
          :disabled="snapshotBusy"
          data-testid="editor-snapshot-restore"
          @click="requestSnapshotRestore"
        >{{ snapshotArmed ? t('workspaceEditor.snapshotRestoreArmed') : t('workspaceEditor.snapshotRestore') }}</button>
      </div>
      <div
        v-if="snapshotMessage"
        class="editor-snapshot__message"
        role="status"
        data-testid="editor-snapshot-message"
      >{{ snapshotMessage }}</div>
    </section>

    <!-- 代码索引：codeintel.index/search/symbols 此前只有后端与测试，编辑器是自然落点。 -->
    <section class="editor-codeintel" data-testid="editor-codeintel">
      <div class="editor-codeintel__head">
        <code>codeintel.index / codeintel.search / codeintel.symbols / codeintel.repo_map</code>
      </div>
      <div class="editor-codeintel__row">
        <input v-model="codeQuery" class="editor-codeintel__input" type="text" placeholder="query" aria-label="codeintel.search" />
        <button class="btn btn--sm btn--ghost" :disabled="Boolean(codeBusy)" :title="codeBusy" @click="codeIntelOp('codeintel.index')">codeintel.index</button>
        <button class="btn btn--sm btn--ghost" :disabled="Boolean(codeBusy) || !codeQuery.trim()" :title="!codeQuery.trim() ? t('knowledgePages.search.placeholder') : codeBusy" @click="codeIntelOp('codeintel.search')">codeintel.search</button>
        <button class="btn btn--sm btn--ghost" :disabled="Boolean(codeBusy) || !codeQuery.trim()" :title="!codeQuery.trim() ? t('knowledgePages.search.placeholder') : codeBusy" @click="codeIntelOp('codeintel.symbols')">codeintel.symbols</button>
        <button class="btn btn--sm btn--ghost" :disabled="Boolean(codeBusy)" :title="codeQuery.trim() ? codeQuery.trim() : codeBusy" @click="codeIntelOp('codeintel.repo_map')">codeintel.repo_map</button>
      </div>
      <pre v-if="codeResult" class="editor-codeintel__result">{{ codeResult }}</pre>

      <!-- 仓库地图常驻结构化面板（§3.3-②）：当前上下文 = 已打开文件 + 最近一次
           repo_map 的结构化结果（文件/符号/排序权重），不再只回显原文。
           边是标识符文本推断，不是 AST 调用图——面板只列文件与符号，不画调用关系；
           点文件打开、点符号打开并跳到该行。 -->
      <div class="editor-repomap" data-testid="editor-repomap">
        <div class="editor-repomap__head">
          <span>{{ t('workspaceEditor.repoMap.title') }}</span>
          <span v-if="repoMapSummary" class="editor-repomap__meta">{{ repoMapSummary }}</span>
        </div>
        <div class="editor-repomap__open">
          <span class="editor-repomap__label">{{ t('workspaceEditor.repoMap.openFiles') }}</span>
          <ul v-if="tabs.length" class="editor-repomap__list">
            <li v-for="tab in tabs" :key="tab.path">
              <button type="button" class="editor-repomap__file" :class="{ 'is-active': tab.path === activePath }" @click="activePath = tab.path">
                <span>{{ tab.name }}</span>
                <span v-if="tab.dirty" class="editor-open-dot">●</span>
              </button>
              <span class="editor-repomap__path">{{ tab.path }}</span>
            </li>
          </ul>
          <p v-else class="editor-repomap__empty">{{ t('workspaceEditor.repoMap.noOpenFiles') }}</p>
        </div>
        <div v-if="repoMap" class="editor-repomap__map">
          <p v-if="repoMap.notes.length" class="editor-repomap__note">{{ repoMap.notes.join('；') }}</p>
          <ul v-if="repoMap.files.length" class="editor-repomap__list">
            <li v-for="file in repoMap.files" :key="file.path" class="editor-repomap__file-row">
              <button type="button" class="editor-repomap__file" @click="openRepoMapFile(file.path)">
                <span>{{ file.path }}</span>
              </button>
              <span class="editor-repomap__rank">{{ t('workspaceEditor.repoMap.rank', { rank: file.rank }) }}</span>
              <span v-if="file.symbolsTruncated" class="editor-repomap__trunc">{{ t('workspaceEditor.repoMap.symbolsTruncated') }}</span>
              <ul v-if="file.symbols.length" class="editor-repomap__symbols">
                <li v-for="sym in file.symbols" :key="`${sym.kind}:${sym.name}:${sym.line}`">
                  <button type="button" class="editor-repomap__symbol" @click="openRepoMapSymbol(file.path, sym.line)">
                    <code>{{ sym.kind }} {{ sym.name }} :{{ sym.line }}</code>
                  </button>
                </li>
              </ul>
              <p v-else class="editor-repomap__empty">{{ t('workspaceEditor.repoMap.noSymbols') }}</p>
            </li>
          </ul>
          <p v-else class="editor-repomap__empty">{{ t('workspaceEditor.repoMap.emptyMap') }}</p>
          <p v-if="repoMap.truncated" class="editor-repomap__note">{{ t('workspaceEditor.repoMap.truncated') }}</p>
        </div>
        <p v-else class="editor-repomap__empty">{{ repoMapMessage || t('workspaceEditor.repoMap.empty') }}</p>
      </div>

      <!-- 复用清单：同一区块内的结果展示（不新开视图）。生成前先查已有组件/token/函数/RPC。 -->
      <div class="editor-reuse" data-testid="editor-reuse">
        <div class="editor-reuse__head">
          <code>code.reuse.search</code>
          <span v-if="reuseStatsText" class="editor-reuse__stats">{{ reuseStatsText }}</span>
        </div>
        <div class="editor-codeintel__row">
          <input
            v-model="reuseQuery"
            class="editor-codeintel__input"
            type="text"
            :placeholder="t('workspaceEditor.reusePlaceholder')"
            :aria-label="t('workspaceEditor.reuseSearch')"
            @keydown.enter="reuseSearch"
          />
          <select v-model="reuseKind" class="editor-reuse__select" :aria-label="t('workspaceEditor.reuseKind.label')">
            <option value="">{{ t('workspaceEditor.reuseKind.all') }}</option>
            <option value="component">{{ t('workspaceEditor.reuseKind.component') }}</option>
            <option value="token">{{ t('workspaceEditor.reuseKind.token') }}</option>
            <option value="function">{{ t('workspaceEditor.reuseKind.function') }}</option>
            <option value="trait">{{ t('workspaceEditor.reuseKind.trait') }}</option>
            <option value="rpc">{{ t('workspaceEditor.reuseKind.rpc') }}</option>
          </select>
          <button class="btn btn--sm btn--primary" :disabled="Boolean(reuseBusy) || !reuseQuery.trim()" :title="!reuseQuery.trim() ? t('workspaceEditor.reusePlaceholder') : reuseBusy" @click="reuseSearch">
            {{ t('workspaceEditor.reuseSearch') }}
          </button>
          <button class="btn btn--sm btn--ghost" :disabled="Boolean(reuseBusy)" @click="rebuildReuse">
            {{ t('workspaceEditor.reuseRebuild') }}
          </button>
        </div>
        <div v-if="reuseMessage" class="editor-reuse__message">{{ reuseMessage }}</div>
        <ul v-if="reuseEntries.length" class="editor-reuse__list">
          <li v-for="item in reuseEntries" :key="`${item.kind}:${item.path}:${item.name}`" class="editor-reuse__item">
            <span class="editor-reuse__kind">{{ item.kind }}</span>
            <span class="editor-reuse__name">{{ item.name }}</span>
            <span class="editor-reuse__path">{{ item.path }}:{{ item.line }}</span>
            <span class="editor-reuse__refs">{{ t('workspaceEditor.reuseRefs', { count: item.refs }) }}</span>
            <span v-if="item.signature" class="editor-reuse__sig">{{ item.signature }}</span>
          </li>
        </ul>
      </div>
    </section>
  </div>
</template>

<script setup lang="ts">
import { ref, computed, nextTick, onMounted, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRoute } from 'vue-router'
import ErrorState from '@/components/ErrorState.vue'
import Icon from '@/components/Icon.vue'
import { useRpcStore } from '@/stores/rpc'

const { t } = useI18n()

const rpc = useRpcStore()
const route = useRoute()

interface TreeEntry { path: string; name: string; kind: 'file' | 'directory'; hidden?: boolean }
interface ReadResult { ok: boolean; path?: string; content?: string; bytes?: number; error?: string }
interface WriteResult { ok: boolean; path?: string; bytes?: number; error?: string }
interface EditorTab { path: string; name: string; content: string; dirty: boolean }

const error = ref('')
const busy = ref(false)
// 专注模式（瞬态，不持久化）：与 TerminalView 同款，只折叠标题块、保留操作钮
const focusMode = ref(false)
const treePath = ref('')
const treeRoot = ref('')
const treeEntries = ref<TreeEntry[]>([])
const treeVisibleCount = ref(50)
const visibleTreeEntries = computed(() => treeEntries.value.slice(0, treeVisibleCount.value))
const treeStack = ref<string[]>([])
const treeLoading = ref(false)
const tabs = ref<EditorTab[]>([])
const activePath = ref('')
const STORAGE_KEY = 'marguerite.workspace-editor.session'

try {
  const stored = JSON.parse(sessionStorage.getItem(STORAGE_KEY) || 'null') as {
    tabs?: Array<Partial<EditorTab>>
    activePath?: unknown
    treePath?: unknown
    treeRoot?: unknown
    treeStack?: unknown
  } | null
  if (stored && typeof stored === 'object') {
    if (Array.isArray(stored.tabs)) {
      tabs.value = stored.tabs.flatMap((tab) => (
        typeof tab.path === 'string' && typeof tab.name === 'string' && typeof tab.content === 'string'
          ? [{ path: tab.path, name: tab.name, content: tab.content, dirty: tab.dirty === true }]
          : []
      ))
    }
    if (typeof stored.activePath === 'string' && tabs.value.some(tab => tab.path === stored.activePath)) {
      activePath.value = stored.activePath
    }
    if (typeof stored.treePath === 'string') treePath.value = stored.treePath
    if (typeof stored.treeRoot === 'string') treeRoot.value = stored.treeRoot
    if (Array.isArray(stored.treeStack)) treeStack.value = stored.treeStack.filter((value): value is string => typeof value === 'string')
  }
} catch { /* 存储不可用时仍可从文件树重新打开。 */ }

let draftPersistWarned = false
watch([tabs, activePath, treePath, treeRoot, treeStack], () => {
  try {
    sessionStorage.setItem(STORAGE_KEY, JSON.stringify({
      tabs: tabs.value,
      activePath: activePath.value,
      treePath: treePath.value,
      treeRoot: treeRoot.value,
      treeStack: treeStack.value,
    }))
  } catch (error) {
    // 大文件超过存储额度时不影响当前编辑；只提示一次，避免每次改动都刷屏。
    if (!draftPersistWarned) {
      draftPersistWarned = true
      console.warn('[workspace-editor] 标签页状态无法写入 sessionStorage，本次会话不再重试提示', error)
    }
  }
}, { deep: true, flush: 'sync' })

/* ── 代码索引（codeintel）────────────────────────────────────────
 * 索引器已有 RPC 面，但界面既看不到状态也没有检索入口。这里直接对当前工作区
 * 触发增量索引 / 混合检索 / 符号查询，结果原样回显。 */
const codeQuery = ref('')
const codeBusy = ref('')
const codeResult = ref('')

/* ── 仓库地图结构化结果（§3.3-②）──────────────────────────────────
 * `codeintel.repo_map` 返回的不只是文本：`repoMap.files[]` 自带结构
 * （path / rank / symbols[{kind,name,line}] / outEdges / inEdges）与
 * provenance（边类型 INFERRED_IDENTIFIER）。旧代码只取了 `text` 原文回显，
 * 这里把结构接进常驻面板；形状不符合预期时回落到原文回显并明说未解析，
 * 绝不把未知形状画成表。 */
interface RepoMapSymbol { name: string; kind: string; line: number }
interface RepoMapFile {
  path: string
  rank: number
  symbols: RepoMapSymbol[]
  symbolsTruncated: boolean
  outEdges: number
  inEdges: number
}
interface RepoMapData {
  files: RepoMapFile[]
  totalFiles: number
  totalSymbols: number
  estimatedTokens: number
  truncated: boolean
  notes: string[]
  focus: string[]
}
const repoMap = ref<RepoMapData | null>(null)
const repoMapMessage = ref('')

const repoMapSummary = computed(() => {
  const map = repoMap.value
  if (!map) return ''
  return t('workspaceEditor.repoMap.summary', {
    files: map.totalFiles,
    symbols: map.totalSymbols,
    tokens: map.estimatedTokens,
  })
})

function asRecord(value: unknown): Record<string, unknown> | null {
  return value !== null && typeof value === 'object' && !Array.isArray(value)
    ? value as Record<string, unknown>
    : null
}

function parseRepoMap(raw: unknown): RepoMapData | null {
  const map = asRecord(raw)
  if (!map || !Array.isArray(map.files) || typeof map.totalFiles !== 'number') return null
  const files: RepoMapFile[] = []
  for (const entry of map.files as unknown[]) {
    const f = asRecord(entry)
    if (!f || typeof f.path !== 'string' || !Array.isArray(f.symbols)) continue
    const symbols: RepoMapSymbol[] = []
    for (const s of f.symbols as unknown[]) {
      const sym = asRecord(s)
      if (!sym || typeof sym.name !== 'string' || typeof sym.kind !== 'string' || typeof sym.line !== 'number') continue
      symbols.push({ name: sym.name, kind: sym.kind, line: sym.line })
    }
    files.push({
      path: f.path,
      rank: typeof f.rank === 'number' ? f.rank : 0,
      symbols,
      symbolsTruncated: f.symbolsTruncated === true,
      outEdges: typeof f.outEdges === 'number' ? f.outEdges : 0,
      inEdges: typeof f.inEdges === 'number' ? f.inEdges : 0,
    })
  }
  const notes = Array.isArray(map.notes)
    ? (map.notes as unknown[]).filter((n): n is string => typeof n === 'string')
    : []
  const focus = Array.isArray(map.focus)
    ? (map.focus as unknown[]).filter((n): n is string => typeof n === 'string')
    : []
  return {
    files,
    totalFiles: map.totalFiles,
    totalSymbols: typeof map.totalSymbols === 'number'
      ? map.totalSymbols
      : files.reduce((n, f) => n + f.symbols.length, 0),
    estimatedTokens: typeof map.estimatedTokens === 'number' ? map.estimatedTokens : 0,
    truncated: map.truncated === true,
    notes,
    focus,
  }
}

async function codeIntelOp(method: 'codeintel.index' | 'codeintel.search' | 'codeintel.symbols' | 'codeintel.repo_map') {
  if (codeBusy.value) return
  codeBusy.value = method
  codeResult.value = ''
  const workspace = treeRoot.value || treePath.value
  const params: Record<string, unknown> = workspace ? { workspace } : {}
  const query = codeQuery.value.trim()
  if (method === 'codeintel.repo_map') {
    // 焦点词决定 PageRank 个人化；留空则按全仓结构排序。
    if (query) params.focus = query
  } else if (method !== 'codeintel.index') {
    params.query = query
  }
  try {
    const data = await rpc.call<Record<string, unknown>>(method, params)
    if (method === 'codeintel.repo_map') {
      const parsed = parseRepoMap(data.repoMap)
      if (parsed) {
        repoMap.value = parsed
        repoMapMessage.value = ''
        codeResult.value = ''
      } else {
        // 形状不符合预期：原文回显，并明说结构未解析，不把未知形状画成表。
        repoMap.value = null
        repoMapMessage.value = t('workspaceEditor.repoMap.unparsed')
        const map = data.repoMap as { text?: unknown } | undefined
        codeResult.value = typeof map?.text === 'string'
          ? map.text
          : `${method}: ${JSON.stringify(data).slice(0, 400)}`
      }
      return
    }
    codeResult.value = `${method}: ${JSON.stringify(data).slice(0, 400)}`
  } catch (e) {
    codeResult.value = `${method} 失败：${e instanceof Error ? e.message : String(e)}`
  } finally { codeBusy.value = '' }
}

/* ── 复用清单（code.reuse.*）─────────────────────────────────────
 * 与 codeintel 同区块展示：不新增视图。检索即审计，查空才允许新建。 */
interface ReuseEntry {
  path: string
  name: string
  kind: string
  signature: string
  refs: number
  mtime: number
  line: number
}
interface ReuseStatsResult {
  entriesTotal: number
  byKind?: Record<string, number>
}
const reuseQuery = ref('')
const reuseKind = ref('')
const reuseBusy = ref('')
const reuseEntries = ref<ReuseEntry[]>([])
const reuseStats = ref<ReuseStatsResult | null>(null)
const reuseMessage = ref('')

/* ── 快照安全网（sandbox.snapshot.*）─────────────────────────────
 * 恢复是破坏性动作：确认态必须绑定具体路径，改路径即作废；
 * 同一路径二次点击才执行，确认态 60s 后自动失效。 */
const SNAPSHOT_CONFIRM_MS = 60_000
const snapshotPath = ref('')
const snapshotArmedPath = ref('')
const snapshotBusy = ref(false)
const snapshotMessage = ref('')
/** 确认态已因目标变更作废：下一次点击只提示重新确认，不顺带把新路径武装。 */
const snapshotRetargeted = ref(false)
let snapshotTimer: ReturnType<typeof setTimeout> | null = null

const snapshotArmed = computed(() => Boolean(snapshotArmedPath.value))

function clearSnapshotTimer(): void {
  if (snapshotTimer !== null) {
    clearTimeout(snapshotTimer)
    snapshotTimer = null
  }
}

function disarmSnapshot(): void {
  clearSnapshotTimer()
  snapshotArmedPath.value = ''
}

function onSnapshotPathInput(): void {
  // 目标路径一变，之前针对旧路径的确认立即失效，绝不把 A 的确认用到 B 上。
  if (snapshotArmedPath.value && snapshotArmedPath.value !== snapshotPath.value.trim()) {
    disarmSnapshot()
    snapshotRetargeted.value = true
    snapshotMessage.value = t('workspaceEditor.snapshotTargetChanged')
  }
}

function requestSnapshotRestore(): void {
  if (snapshotBusy.value) return
  const path = snapshotPath.value.trim()
  if (!path) {
    snapshotMessage.value = t('workspaceEditor.snapshotNeedPath')
    return
  }
  // 上一个确认已因换路径作废：这次点击只负责把「必须重新确认」说清楚，
  // 不顺带把新路径武装成一次点击即可执行。
  if (snapshotRetargeted.value) {
    snapshotRetargeted.value = false
    disarmSnapshot()
    snapshotMessage.value = t('workspaceEditor.snapshotTargetChanged')
    return
  }
  if (snapshotArmedPath.value && snapshotArmedPath.value !== path) {
    disarmSnapshot()
    snapshotMessage.value = t('workspaceEditor.snapshotTargetChanged')
    return
  }
  if (snapshotArmedPath.value === path) {
    disarmSnapshot()
    void restoreSnapshot(path)
    return
  }
  snapshotArmedPath.value = path
  snapshotRetargeted.value = false
  snapshotMessage.value = ''
  snapshotTimer = setTimeout(() => {
    snapshotArmedPath.value = ''
    snapshotTimer = null
  }, SNAPSHOT_CONFIRM_MS)
}

async function restoreSnapshot(path: string): Promise<void> {
  snapshotBusy.value = true
  snapshotMessage.value = ''
  try {
    const res = await rpc.call<{
      ok?: boolean
      verified?: boolean
      restore?: { filesRestored?: number }
      error?: string
    }>('sandbox.snapshot.restore', { snapshotPath: path })
    if (res && res.ok === false) {
      snapshotMessage.value = t('workspaceEditor.snapshotFailed', { reason: res.error || path })
      return
    }
    const count = res?.restore?.filesRestored
    snapshotMessage.value = typeof count === 'number'
      ? t('workspaceEditor.snapshotRestored', { count })
      : t('workspaceEditor.snapshotRestored', { count: '—' })
    await loadTree(treePath.value)
  } catch (e) {
    snapshotMessage.value = t('workspaceEditor.snapshotFailed', {
      reason: e instanceof Error ? e.message : String(e),
    })
  } finally {
    snapshotBusy.value = false
  }
}

async function createSnapshot(): Promise<void> {
  if (snapshotBusy.value) return
  snapshotBusy.value = true
  snapshotMessage.value = ''
  try {
    const res = await rpc.call<{ ok?: boolean; snapshot?: { archivePath?: string }; error?: string }>(
      'sandbox.snapshot.create',
    )
    if (res && res.ok === false) {
      snapshotMessage.value = t('workspaceEditor.snapshotFailed', { reason: res.error || 'create' })
      return
    }
    const archivePath = res?.snapshot?.archivePath
    if (archivePath) snapshotPath.value = archivePath
    snapshotMessage.value = archivePath
      ? t('workspaceEditor.snapshotDone', { path: archivePath })
      : t('workspaceEditor.snapshotFailed', { reason: 'missing archivePath' })
  } catch (e) {
    snapshotMessage.value = t('workspaceEditor.snapshotFailed', {
      reason: e instanceof Error ? e.message : String(e),
    })
  } finally {
    snapshotBusy.value = false
  }
}

const reuseStatsText = computed(() => {
  const stats = reuseStats.value
  if (!stats) return ''
  const byKind = stats.byKind ?? {}
  return t('workspaceEditor.reuseStats', {
    entries: stats.entriesTotal,
    components: byKind.component ?? 0,
    tokens: byKind.token ?? 0,
    functions: (byKind.function ?? 0) + (byKind.trait ?? 0),
    rpcs: byKind.rpc ?? 0,
  })
})

function reuseWorkspaceParams(): Record<string, unknown> {
  const workspace = treeRoot.value || treePath.value
  return workspace ? { workspace } : {}
}

async function loadReuseStats() {
  try {
    const data = await rpc.call<{ ok: boolean; stats?: ReuseStatsResult; error?: string }>('code.reuse.stats', reuseWorkspaceParams())
    if (data.ok && data.stats) reuseStats.value = data.stats
  } catch (e) {
    reuseMessage.value = t('workspaceEditor.reuseUnavailable', { reason: e instanceof Error ? e.message : String(e) })
  }
}

async function reuseSearch() {
  if (reuseBusy.value || !reuseQuery.value.trim()) return
  reuseBusy.value = 'search'
  reuseEntries.value = []
  reuseMessage.value = ''
  const params: Record<string, unknown> = { ...reuseWorkspaceParams(), query: reuseQuery.value.trim(), limit: 20 }
  if (reuseKind.value) params.kind = reuseKind.value
  try {
    const data = await rpc.call<{ ok?: boolean; items: ReuseEntry[]; count: number; error?: string }>('code.reuse.search', params)
    // 后端以 resolve 回 ok:false 时必须点名原因；当成「0 条结果」会让用户以为真的没匹配到。
    if (data && data.ok === false) {
      reuseEntries.value = []
      reuseMessage.value = t('workspaceEditor.reuseUnavailable', { reason: data.error || 'unknown' })
      return
    }
    reuseEntries.value = data.items ?? []
    reuseMessage.value = data.count > 0
      ? t('workspaceEditor.reuseRecorded', { count: data.count })
      : t('workspaceEditor.reuseEmpty', { query: reuseQuery.value.trim() })
  } catch (e) {
    reuseMessage.value = t('workspaceEditor.reuseUnavailable', { reason: e instanceof Error ? e.message : String(e) })
  } finally { reuseBusy.value = '' }
}

async function rebuildReuse() {
  if (reuseBusy.value) return
  reuseBusy.value = 'rebuild'
  try {
    const data = await rpc.call<{ ok: boolean; report?: { entriesTotal: number; elapsedMs: number }; error?: string }>('code.reuse.rebuild', reuseWorkspaceParams())
    if (data.ok && data.report) {
      reuseMessage.value = t('workspaceEditor.reuseRebuilt', { entries: data.report.entriesTotal, ms: data.report.elapsedMs })
      await loadReuseStats()
    } else {
      reuseMessage.value = t('workspaceEditor.reuseUnavailable', { reason: data.error ?? 'unknown' })
    }
  } catch (e) {
    reuseMessage.value = t('workspaceEditor.reuseUnavailable', { reason: e instanceof Error ? e.message : String(e) })
  } finally { reuseBusy.value = '' }
}

const activeTab = computed(() => tabs.value.find(t => t.path === activePath.value))
const activeContent = computed({
  get: () => activeTab.value?.content ?? '',
  set: (v: string) => { if (activeTab.value) activeTab.value.content = v },
})
const activeDirty = computed(() => activeTab.value?.dirty ?? false)
const activeLines = computed(() => activeContent.value.split('\n').length)

async function loadTree(path: string) {
  if (path !== treePath.value) treeVisibleCount.value = 50
  treeLoading.value = true
  error.value = ''
  try {
    // 冷加载竞态守卫：WS 仍处于 connecting 时先等连接就绪，避免把「未就绪」
    // 当成加载失败，把 `not connected (state: connecting)` 裸串渲染给用户。
    if (!rpc.isConnected) await rpc.waitForConnection(10_000)
    const res = await rpc.call<{ entries: TreeEntry[] }>('sandbox.path.list', { path })
    treeEntries.value = (res.entries || []).filter(e => !e.hidden)
    treePath.value = path
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e)
  } finally {
    treeLoading.value = false
  }
}

function goUp() {
  const parent = treeStack.value.pop()
  void loadTree(parent ?? '')
}

async function onEntry(e: TreeEntry) {
  if (e.kind === 'directory') {
    treeStack.value.push(treePath.value)
    void loadTree(e.path)
    return
  }
  await openFile(e.path)
}

async function openFile(path: string) {
  const existing = tabs.value.find(t => t.path === path)
  if (existing) { activePath.value = path; return }
  busy.value = true
  error.value = ''
  try {
    // 快速打开来自一个已绑定项目：读写都必须带上同一个 projectPath，
    // 否则后端会按应用数据目录解析，把项目内文件判成「路径超出工作区」。
    const params = treeRoot.value ? { path, projectPath: treeRoot.value } : { path }
    const r = await rpc.call<ReadResult>('workspace.file.read', params)
    if (!r.ok) { error.value = r.error ?? t('workspaceEditor.readFailed'); return }
    tabs.value.push({ path, name: path.split(/[\\/]/).pop() || path, content: r.content ?? '', dirty: false })
    activePath.value = path
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e)
  } finally {
    busy.value = false
  }
}

function markDirty() {
  const tab = activeTab.value
  if (tab) tab.dirty = true
}

function isOpen(path: string) {
  return tabs.value.some(t => t.path === path)
}

function closeTab(path: string) {
  const i = tabs.value.findIndex(t => t.path === path)
  if (i < 0) return
  const tab = tabs.value[i]
  if (tab.dirty && !window.confirm(`${tab.name}: ${t('settings.dialog.discardBody')}`)) return
  const wasActive = path === activePath.value
  tabs.value.splice(i, 1)
  if (wasActive && tabs.value.length) activePath.value = tabs.value[Math.max(0, i - 1)].path
  else if (wasActive) activePath.value = ''
}

async function saveTab(path: string) {
  // 变量名刻意不用单字母 t：它会**遮蔽** useI18n 的 t，使下面那句 i18n 调用
  // 变成「调用标签页对象」而在运行时炸掉（i18n 改造时极易踩到）。
  const tab = tabs.value.find(x => x.path === path)
  if (!tab) return
  busy.value = true
  try {
    const params = treeRoot.value ? { path, content: tab.content, projectPath: treeRoot.value } : { path, content: tab.content }
    const r = await rpc.call<WriteResult>('workspace.file.write', params)
    if (r.ok) tab.dirty = false
    else error.value = r.error ?? t('workspaceEditor.saveFailed')
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e)
  } finally {
    busy.value = false
  }
}

async function saveAll() {
  for (const t of [...tabs.value]) {
    if (t.dirty) await saveTab(t.path)
  }
}

const editorAreaRef = ref<HTMLTextAreaElement | null>(null)
const jumpLineInput = ref('')

/** 跳到当前活动文件的第 line 行（1-based）：选中整行并滚入视野。
 *  只做定位，不做高亮/LSP/诊断——编辑器仍是 <textarea>，没有这些能力
 *  就不明说有。行号越界时夹到最后一行，不报错、不跳错文件。 */
function jumpToLine(line: number): void {
  const tab = activeTab.value
  const area = editorAreaRef.value
  if (!tab || !area) return
  const total = activeLines.value
  const target = Math.min(Math.max(1, Math.floor(line)), Math.max(1, total))
  void nextTick(() => {
    const content = tab.content
    const lines = content.split('\n')
    let start = 0
    for (let i = 0; i < target - 1; i++) start += lines[i].length + 1
    const end = start + (lines[target - 1]?.length ?? 0)
    area.focus()
    area.setSelectionRange(start, end)
    // 选区聚焦一般会把光标滚入视野；再按实测行高显式滚一次，避免
    // 不同平台下只选中行却不滚动。
    const cs = getComputedStyle(area)
    const lineHeight = Number.parseFloat(cs.lineHeight) || 0
    if (lineHeight > 0) {
      area.scrollTop = Math.max(0, (target - 1) * lineHeight - area.clientHeight / 3)
    }
  })
}

function jumpToLineInputGo(): void {
  const line = Number.parseInt(jumpLineInput.value.trim(), 10)
  if (Number.isFinite(line) && line > 0) jumpToLine(line)
}

/**
 * Absolute-looking path on either platform: `/unix/...`, `C:\...`, `C:/...` or
 * a UNC `\\host\share`. Relative names are never resolved against the
 * gateway's CWD (that would let a hand-edited query read outside the
 * workspace); see resolveEditorPath — relatives only resolve against the
 * editor's own workspace root.
 */
function looksAbsolutePath(path: string): boolean {
  return /^(?:[A-Za-z]:[\\/]|\/|\\\\)/.test(path)
}

/** 把深链路径解析成可打开的绝对路径：绝对路径原样用；相对路径（审查命中
 *  的 file 就是这种，git diff 相对工作区根）以编辑器自己的工作区根
 *  （treeRoot）为基准拼接。拼不出时返回 ''，调用方按原有逻辑回落，
 *  不猜、不静默打开别的文件。 */
function resolveEditorPath(raw: string): string {
  const path = raw.trim()
  if (!path) return ''
  if (looksAbsolutePath(path)) return path
  const root = treeRoot.value.trim()
  if (!root) return ''
  const sep = root.endsWith('/') || root.endsWith('\\') ? '' : '/'
  return `${root}${sep}${path.replace(/^\.\//, '')}`
}

/** 快速打开的深链：定位目录 + 打开文件；路径不合法时原样交给调用方回落。 */
async function openPathFromQuery(raw: unknown, rawRoot?: unknown, rawLine?: unknown): Promise<boolean> {
  const queryPath = typeof raw === 'string' ? raw.trim() : ''
  const queryRoot = typeof rawRoot === 'string' ? rawRoot.trim() : ''
  if (queryRoot && looksAbsolutePath(queryRoot)) treeRoot.value = queryRoot
  const resolved = resolveEditorPath(queryPath)
  if (!resolved) return false
  const directory = directoryOf(resolved)
  treePath.value = directory
  await loadTree(directory)
  await openFile(resolved)
  const line = typeof rawLine === 'string' ? Number.parseInt(rawLine, 10) : Number.NaN
  if (Number.isFinite(line) && line > 0) jumpToLine(line)
  return true
}

/** 仓库地图点文件/符号：打开文件，符号再跳到所在行。 */
async function openRepoMapFile(path: string): Promise<void> {
  const resolved = resolveEditorPath(path)
  if (!resolved) return
  await openFile(resolved)
}

async function openRepoMapSymbol(path: string, line: number): Promise<void> {
  await openRepoMapFile(path)
  jumpToLine(line)
}

/** Containing directory, preserving the root itself (`/`, `C:\`). */
function directoryOf(path: string): string {
  const trimmed = path.replace(/[\\/]+$/, '')
  const cut = Math.max(trimmed.lastIndexOf('/'), trimmed.lastIndexOf('\\'))
  if (cut < 0) return ''
  if (cut === 0) return trimmed.slice(0, 1)
  const head = trimmed.slice(0, cut)
  // A drive designator must keep its separator (`C:` → `C:\`), otherwise the
  // gateway resolves it as "current directory on drive C".
  return /^[A-Za-z]:$/.test(head) ? trimmed.slice(0, cut + 1) : head
}

// 已经在 /editor 上再次快速打开另一个文件时，路由不会重挂载本视图，所以查询参数
// 的变化必须自己接住；响应 `?path=` 与 `?line=`，其余查询变化一概忽略。
// 只有行号变化时（文件已打开），直接跳行，不重新打开文件。
watch(
  () => [route.query.path, route.query.line] as const,
  ([nextPath, nextLine]) => {
    if (nextPath) void openPathFromQuery(nextPath, route.query.root, nextLine)
    else if (nextLine) {
      const line = Number.parseInt(String(nextLine), 10)
      if (Number.isFinite(line) && line > 0) jumpToLine(line)
    }
  },
)

onMounted(async () => {
  const queryRoot = typeof route.query.root === 'string' ? route.query.root.trim() : ''
  const hasQueryRoot = !!queryRoot && looksAbsolutePath(queryRoot)
  if (hasQueryRoot) treeRoot.value = queryRoot
  else if (!treeRoot.value) {
    // 文件树以**工作区根**为起点，而不是平台根（HOME）：`workspace.file.read/write`
    // 只接受工作区内的路径（越界读写会泄露 `~/.ssh` 与网关 token）。若此处仍从 HOME
    // 起浏览，用户会看到一棵「能点但不能打开」的树。
    try {
      const s = await rpc.call<{ root?: string }>('workspace.status', {})
      treeRoot.value = String(s.root || '')
    } catch (error) {
      // 取不到根时退回平台根，只影响初始浏览位置；失败原因留痕。
      console.warn('[workspace-editor] workspace.status 取根失败，退回平台根', error)
    }
  }

  // 快速打开（Ctrl/⌘+P）的深链：`?path=<绝对文件路径>` 先把文件树定位到其所在
  // 目录，再把该文件打开成标签页。没有该查询参数时保持原来的「工作区根」落地行为。
  if (await openPathFromQuery(route.query.path, route.query.root, route.query.line)) return

  void loadTree(treePath.value || treeRoot.value)
  void loadReuseStats()
})
</script>

<style scoped>
.editor-stage { padding: 24px 28px; max-width: 1400px; margin: 0 auto; }
.editor-layout { display: grid; grid-template-columns: 280px 1fr; gap: var(--sp-4); margin-top: var(--sp-4); align-items: start; }
.editor-tree { background: var(--card); border: 1px solid var(--hairline); border-radius: var(--radius-md); padding: var(--sp-3); max-height: 74vh; overflow: auto; }
.editor-tree__toolbar { display: flex; gap: var(--sp-2); align-items: center; padding-bottom: var(--sp-2); border-bottom: 1px solid var(--hairline); }
.editor-tree__path { font-size: var(--fs-2xs); color: var(--text-dim); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.editor-tree__list { list-style: none; margin: var(--sp-2) 0 0; padding: 0; }
.editor-tree__row { display: flex; gap: var(--sp-2); align-items: center; width: 100%; padding: var(--sp-1) var(--sp-2); background: transparent; border: 0; border-radius: var(--radius-sm); color: var(--text); font-size: var(--fs-xs); text-align: left; cursor: pointer; }
.editor-tree__row:hover { background: color-mix(in srgb, var(--text) 8%, transparent); }
.editor-tree__row--file { font-family: var(--font-mono); }
.editor-open-dot { margin-left: auto; color: var(--accent); font-size: var(--fs-2xs); }
.editor-main { background: var(--card); border: 1px solid var(--hairline); border-radius: var(--radius-md); min-height: 70vh; display: flex; flex-direction: column; }
.editor-tabs { display: flex; flex-wrap: wrap; gap: var(--sp-1); padding: var(--sp-2) var(--sp-3) 0; border-bottom: 1px solid var(--hairline); }
.editor-tab { display: inline-flex; gap: var(--sp-2); align-items: center; padding: var(--sp-2) var(--sp-3); background: color-mix(in srgb, var(--text) 6%, var(--card)); border: 1px solid var(--hairline); border-bottom: 0; border-radius: var(--radius-sm) var(--radius-sm) 0 0; color: var(--text); font-size: var(--fs-xs); }
.editor-tab--active { background: var(--bg); border-color: var(--accent); }
.editor-tab--dirty::after { content: '•'; color: var(--accent); }
.editor-tab__activate, .editor-tab__close { padding: 0; border: 0; background: transparent; color: inherit; font: inherit; cursor: pointer; }
.editor-tab__close { color: var(--text-dim); padding: 0 2px; }
.editor-tree__more { width: 100%; margin-top: var(--sp-2); }
.editor-area { flex: 1; min-height: 60vh; padding: var(--sp-4); background: var(--bg); color: var(--text); border: 0; font-family: var(--font-mono); font-size: var(--fs-xs); line-height: 1.55; resize: none; outline: none; }

/* ── 专注模式：折叠标题块，内容面吃满视口（操作钮保留）── */
.editor-stage--focus .control-stage__title-block { display: none; }
.editor-snapshots { display: grid; gap: var(--sp-2); margin-top: var(--sp-4); padding: var(--sp-3); border: 1px solid var(--border); border-radius: var(--radius-md); background: var(--bg-surface); }
.editor-snapshot__message { color: var(--text-muted); font-size: var(--fs-xs); }
.editor-codeintel { display: grid; gap: var(--sp-2); margin-top: var(--sp-4); padding: var(--sp-3); border: 1px solid var(--border); border-radius: var(--radius-md); background: var(--bg-surface); }
.editor-codeintel__head { color: var(--text-muted); font-size: var(--fs-xs); }
.editor-codeintel__row { display: flex; flex-wrap: wrap; gap: var(--sp-2); align-items: center; }
.editor-codeintel__input { flex: 1 1 220px; min-height: 36px; padding: 0 var(--sp-2); border: 1px solid var(--border-strong); border-radius: var(--radius-sm); background: var(--bg-elevated); color: var(--text); }
.editor-codeintel__result { margin: 0; max-height: 160px; overflow: auto; white-space: pre-wrap; word-break: break-word; color: var(--text-muted); font-size: var(--fs-xs); }
.editor-reuse { display: grid; gap: var(--sp-2); padding-top: var(--sp-3); border-top: 1px solid var(--hairline); }
.editor-reuse__head { display: flex; flex-wrap: wrap; gap: var(--sp-2); align-items: baseline; justify-content: space-between; color: var(--text-muted); font-size: var(--fs-xs); }
.editor-reuse__stats { color: var(--text-dim); }
.editor-reuse__select { min-height: 36px; padding: 0 var(--sp-2); border: 1px solid var(--border); border-radius: var(--radius-sm); background: var(--bg-elevated); color: var(--text); }
.editor-reuse__message { color: var(--text-muted); font-size: var(--fs-xs); }
.editor-reuse__list { list-style: none; margin: 0; padding: 0; display: grid; gap: var(--sp-1); max-height: 220px; overflow: auto; }
.editor-reuse__item { display: flex; flex-wrap: wrap; gap: var(--sp-2); align-items: baseline; padding: var(--sp-1) var(--sp-2); border-radius: var(--radius-sm); background: color-mix(in srgb, var(--text) 4%, transparent); font-size: var(--fs-xs); }
.editor-reuse__kind { color: var(--accent); font-family: var(--font-mono); }
.editor-reuse__name { color: var(--text); font-family: var(--font-mono); }
.editor-reuse__path, .editor-reuse__refs { color: var(--text-dim); }
.editor-reuse__sig { flex: 1 1 100%; color: var(--text-muted); overflow-wrap: anywhere; }
.editor-stage--focus .editor-tree { max-height: calc(100vh - 200px); }
.editor-stage--focus .editor-main { min-height: calc(100vh - 200px); }
.editor-stage--focus .editor-area { min-height: calc(100vh - 250px); }
.editor-status { display: flex; gap: var(--sp-3); align-items: center; padding: var(--sp-2) var(--sp-3); border-top: 1px solid var(--hairline); font-size: var(--fs-2xs); color: var(--text-dim); }
.editor-jump { display: inline-flex; gap: var(--sp-2); align-items: center; margin-left: auto; }
.editor-jump__input { width: 72px; min-height: 28px; padding: 0 var(--sp-2); border: 1px solid var(--border-strong); border-radius: var(--radius-sm); background: var(--bg-elevated); color: var(--text); font: inherit; }

/* ── 仓库地图常驻结构化面板 ── */
.editor-repomap { display: grid; gap: var(--sp-2); padding-top: var(--sp-3); border-top: 1px solid var(--hairline); }
.editor-repomap__head { display: flex; flex-wrap: wrap; gap: var(--sp-2); align-items: baseline; justify-content: space-between; color: var(--text); font-size: var(--fs-xs); font-weight: 600; }
.editor-repomap__meta { color: var(--text-dim); font-weight: 400; }
.editor-repomap__label { color: var(--text-muted); font-size: var(--fs-xs); }
.editor-repomap__list { list-style: none; margin: var(--sp-2) 0 0; padding: 0; display: grid; gap: var(--sp-1); max-height: 220px; overflow: auto; }
.editor-repomap__file { padding: 2px 6px; border: 0; border-radius: var(--radius-sm); background: transparent; color: var(--text); font: inherit; font-family: var(--font-mono); font-size: var(--fs-xs); text-align: left; cursor: pointer; }
.editor-repomap__file:hover { background: color-mix(in srgb, var(--text) 8%, transparent); }
.editor-repomap__file.is-active { color: var(--accent); }
.editor-repomap__path { color: var(--text-dim); font-size: var(--fs-2xs); overflow-wrap: anywhere; }
.editor-repomap__file-row { display: flex; flex-wrap: wrap; gap: 2px 8px; align-items: baseline; padding: var(--sp-1) var(--sp-2); border-radius: var(--radius-sm); background: color-mix(in srgb, var(--text) 4%, transparent); }
.editor-repomap__rank { color: var(--text-dim); font-size: var(--fs-2xs); }
.editor-repomap__trunc { color: var(--text-dim); font-size: var(--fs-2xs); }
.editor-repomap__symbols { list-style: none; flex: 1 1 100%; margin: 0; padding: 0 0 0 var(--sp-3); display: flex; flex-wrap: wrap; gap: 2px 10px; }
.editor-repomap__symbol { padding: 0; border: 0; background: transparent; color: var(--accent); font: inherit; font-size: var(--fs-2xs); cursor: pointer; }
.editor-repomap__symbol:hover { text-decoration: underline; }
.editor-repomap__note { margin: 0; color: var(--text-muted); font-size: var(--fs-xs); }
.editor-repomap__empty { margin: var(--sp-2) 0 0; color: var(--text-dim); font-size: var(--fs-xs); }
.editor-status span:first-child { flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.editor-empty { padding: var(--sp-5); color: var(--text-dim); font-size: var(--fs-xs); text-align: center; }
.editor-empty--big { display: flex; flex-direction: column; gap: var(--sp-3); align-items: center; justify-content: center; min-height: 50vh; }
</style>
