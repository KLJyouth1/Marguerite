<!--
  能力包面板（对话内可展开，不是页面/路由）。

  左栏收敛后，领域能力只在这里出现：选包 → 填参数 → 执行 → 结果预览。
  预览渲染器固定在对话面；产出文件同时登记进产物台账（可下载）。
-->
<template>
  <Transition name="pack-slide">
    <aside
      v-if="packs.state.value.panelOpen"
      class="pack-panel"
      role="complementary"
      :aria-label="t('packs.panel.title')"
      data-testid="pack-panel"
    >
      <header class="pack-head">
        <div class="pack-head__copy">
          <h2 class="pack-head__title">{{ t('packs.panel.title') }}</h2>
          <p class="pack-head__sub">{{ t('packs.panel.subtitle') }}</p>
        </div>
        <button
          type="button"
          class="pack-icon-btn"
          :aria-label="t('common.close')"
          :title="t('common.close')"
          data-testid="pack-panel-close"
          @click="packs.closePanel()"
        >
          <Icon name="x" :size="14" />
        </button>
      </header>

      <div class="pack-body">
        <!-- 包列表：已接线 / 仅声明两种状态如实标注。 -->
        <section class="pack-list" role="listbox" :aria-label="t('packs.panel.listLabel')">
          <button
            v-for="pack in packs.packs.value"
            :key="pack.id"
            type="button"
            role="option"
            class="pack-item"
            :class="{ 'is-active': pack.id === packs.activePack.value.id }"
            :aria-selected="pack.id === packs.activePack.value.id"
            :data-testid="`pack-item-${pack.id}`"
            @click="packs.selectPack(pack.id, currentSessionKey)"
          >
            <span class="pack-item__name">{{ t(pack.nameKey) }}</span>
            <span
              class="pack-item__state"
              :class="pack.status === 'wired' ? 'is-wired' : 'is-declared'"
            >{{ t(`packs.status.${pack.status}`) }}</span>
          </button>
        </section>

        <!-- 当前包 -->
        <section class="pack-detail">
          <h3 class="pack-detail__title">{{ t(packs.activePack.value.nameKey) }}</h3>
          <p class="pack-detail__desc">{{ t(packs.activePack.value.descKey) }}</p>

          <div class="pack-actions" role="group" :aria-label="t('packs.panel.actionsLabel')">
            <button
              v-for="action in packs.activePack.value.actions"
              :key="action.id"
              type="button"
              class="pack-chip"
              :class="{ 'is-active': action.id === packs.state.value.activeActionId }"
              :data-testid="`pack-action-${action.id}`"
              @click="packs.selectAction(action.id)"
            >{{ action.labelKey ? t(action.labelKey) : action.label }}</button>
          </div>

          <!-- 为什么选这个包（可解释记录） -->
          <details v-if="selection" class="pack-why" open data-testid="pack-why">
            <summary>{{ t('packs.panel.why') }}</summary>
            <p class="pack-why__reason">
              {{ t(`packs.reason.${selection.reason}`) }}
              <span v-if="selection.kept">· {{ t('packs.panel.kept') }}</span>
            </p>
            <p v-if="selection.matched.length" class="pack-why__matched">
              <span
                v-for="hit in selection.matched"
                :key="hit"
                class="pack-why__hit"
              >{{ hit }}</span>
            </p>
            <p v-if="selection.previousPackId" class="pack-why__prev">
              {{ t('packs.panel.previous', { pack: t(packNameKey(selection.previousPackId)) }) }}
            </p>
            <p class="pack-why__conf">
              {{ t('packs.panel.confidence', { value: Math.round(selection.confidence * 100) }) }}
            </p>
          </details>

          <!-- 参数（schema 驱动，不手写表单）；办公包换成专属工作台 -->
          <OfficeWorkbench
            v-if="isOffice"
            :session-key="currentSessionKey"
          />

          <div v-else class="pack-params">
            <label v-for="field in packs.activePack.value.params" :key="field.key" class="pack-field">
              <span class="pack-field__label">{{ field.labelKey ? t(field.labelKey) : field.label }}</span>
              <select
                v-if="field.type === 'select'"
                class="control-input"
                :data-testid="`pack-param-${field.key}`"
                :value="String(packs.state.value.params[field.key] ?? field.default)"
                @change="packs.setParam(field.key, ($event.target as HTMLSelectElement).value)"
              >
                <option v-for="option in field.options" :key="option" :value="option">{{ option }}</option>
              </select>
              <textarea
                v-else-if="field.type === 'text'"
                class="control-input pack-field__text"
                rows="3"
                :data-testid="`pack-param-${field.key}`"
                :value="String(packs.state.value.params[field.key] ?? field.default)"
                @input="packs.setParam(field.key, ($event.target as HTMLTextAreaElement).value)"
              />
              <input
                v-else
                class="control-input"
                :type="field.type === 'number' ? 'number' : 'text'"
                :data-testid="`pack-param-${field.key}`"
                :value="packs.state.value.params[field.key] ?? field.default"
                @input="packs.setParam(field.key, field.type === 'number'
                  ? Number(($event.target as HTMLInputElement).value)
                  : ($event.target as HTMLInputElement).value)"
              />
            </label>
          </div>

          <div v-if="!isOffice" class="pack-run-row">
            <button
              type="button"
              class="btn btn--primary"
              data-testid="pack-run"
              :disabled="packs.state.value.status === 'running' || packs.activePack.value.status === 'declared'"
              @click="onRun"
            >
              {{ packs.state.value.status === 'running' ? t('packs.panel.running') : t('packs.panel.run') }}
            </button>
            <span v-if="packs.activePack.value.status === 'declared'" class="pack-hint">
              {{ t('packs.panel.declaredHint') }}
            </span>
          </div>

          <!-- 运行结果 / 预览（办公包在自己的工作台里渲染结果） -->
          <section v-if="result && !isOffice" class="pack-result" data-testid="pack-result">
            <p v-if="result.degraded" class="pack-degraded" data-testid="pack-degraded">
              {{ t('packs.panel.degraded', { reason: t(packs.activePack.value.degradation.reasonKey) }) }}
            </p>
            <p v-if="!result.ok" class="pack-error" data-testid="pack-error">
              {{ t('packs.panel.failed') }}<span v-if="result.error"> · {{ result.error }}</span>
            </p>

            <ul v-if="result.blockers?.length" class="pack-blockers">
              <li v-for="blocker in result.blockers" :key="blocker.missing">
                <code>{{ blocker.missing }}</code>
                <span>{{ t(blocker.reasonKey) }}</span>
              </li>
            </ul>

            <!-- 音频预览：真文件经网关鉴权取字节，转 blob URL 播放（不裸链）。 -->
            <div v-if="result.preview.kind === 'audio'" class="pack-audio-row">
              <audio
                v-if="audioObjectUrl"
                ref="audioElement"
                class="pack-audio"
                data-testid="pack-result-audio"
                controls
                preload="metadata"
                :src="audioObjectUrl"
                @error="onAudioUnsupported"
              ></audio>
              <button
                v-else
                type="button"
                class="btn btn--ghost"
                data-testid="pack-audio-load"
                :disabled="audioState === 'loading'"
                @click="loadAudio()"
              >
                {{ audioState === 'loading' ? t('packs.panel.running') : t('packs.panel.playAudio') }}
              </button>
              <span v-if="audioState === 'error'" class="pack-hint">{{ t('packs.panel.audioFailed') }}</span>
            </div>

            <!-- 幻灯片预览：按真实大纲渲染页卡 -->
            <div v-if="result.preview.kind === 'slides'" class="pack-slides" data-testid="pack-result-slides">
              <article v-for="(slide, index) in result.preview.slides" :key="index" class="pack-slide">
                <h4>{{ slide.title }}</h4>
                <ul>
                  <li v-for="bullet in slide.bullets" :key="bullet">{{ bullet }}</li>
                </ul>
              </article>
            </div>

            <!-- 表格预览：真实行列 -->
            <div v-if="result.preview.kind === 'sheet'" class="pack-sheet" data-testid="pack-result-sheet">
              <table>
                <tbody>
                  <tr v-for="(row, rowIndex) in result.preview.rows" :key="rowIndex">
                    <td v-for="(cell, cellIndex) in row" :key="cellIndex">{{ cell }}</td>
                  </tr>
                </tbody>
              </table>
            </div>

            <!-- 计划预览（3D 降级路径）：只给步骤，不画假渲染 -->
            <ol v-if="result.preview.kind === 'plan'" class="pack-plan" data-testid="pack-result-plan">
              <li v-for="step in result.preview.steps" :key="step">{{ step }}</li>
            </ol>

            <p v-if="result.summary" class="pack-summary">{{ result.summary }}</p>

            <div v-if="result.files.length" class="pack-files">
              <button
                v-for="file in result.files"
                :key="file.path"
                type="button"
                class="pack-file"
                data-testid="pack-file"
                @click="downloadFile(file)"
              >
                <Icon name="download" :size="13" />
                <span>{{ file.name }}</span>
                <span class="pack-file__meta">{{ formatBytes(file.bytes) }}</span>
              </button>
            </div>
          </section>
        </section>
      </div>
    </aside>
  </Transition>
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import OfficeWorkbench from '@/capabilities/packs/OfficeWorkbench.vue'
import { useCapabilityPacks } from '@/capabilities/packs/store'
import { findPack } from '@/capabilities/packs/registry'
import type { PackFile } from '@/capabilities/packs/store'
import { useInlineMediaArtifact } from '@/composables/chat/useInlineMediaArtifact'
import { fetchArtifactBlob } from '@/utils/chat/artifactAccess'
import { readAuthToken } from '@/views/chat/read-auth-token'
import { observeRpcCalls } from '@/lib/rpc'
import { useToasts } from '@/composables/useToasts'
import type { ArtifactPayload } from '@/types/rpc'

const { t } = useI18n()
const { pushToast } = useToasts()
const packs = useCapabilityPacks()
const result = computed(() => packs.state.value.result)
/** 办公文档包走专属工作台（模板选择/内容填写/结构预览/生成/打开目录）。 */
const isOffice = computed(() => packs.activePack.value.id === 'office-docs')

/** 结果里的可播放/可下载文件 → 产物形状（id 驱动鉴权 URL，不拼裸链）。 */
function toArtifact(file: PackFile): ArtifactPayload {
  return {
    id: file.artifactId || '',
    name: file.name,
    mime: file.mime || '',
    size: file.bytes,
    download_url: '',
  }
}

/** 当前会话键：从地址栏读（会话路由是 ?session=…），没有则空。 */
const currentSessionKey = computed(() => {
  if (typeof window === 'undefined') return ''
  return new URLSearchParams(window.location.search).get('session') || ''
})

/** 本会话粘住的选包记录（「为什么选这个包」的唯一数据源）。 */
const selection = computed(() => packs.selectionFor(currentSessionKey.value))

const audioFile = computed<PackFile | null>(() => {
  if (result.value?.preview.kind !== 'audio') return null
  return result.value.files.find(file => (file.mime || '').startsWith('audio/')) ?? result.value.files[0] ?? null
})

const audioElement = ref<HTMLAudioElement | null>(null)
const {
  state: audioState,
  objectUrl: audioObjectUrl,
  load: loadAudio,
  markUnsupported: onAudioUnsupported,
} = useInlineMediaArtifact({
  artifact: () => toArtifact(audioFile.value ?? { name: '', path: '', bytes: 0 }),
  sessionKey: () => currentSessionKey.value || undefined,
  authToken: readAuthToken,
  kind: 'audio',
  element: audioElement,
})

function packNameKey(id: string): string {
  return findPack(id)?.nameKey || id
}

/**
 * 下载产出文件：与预览同一条鉴权链路（fetch + blob），不拼裸链。
 * 未登记产物、HTTP 失败与传输异常都必须给用户可见反馈，不能让按钮看似可用却点了没反应。
 */
async function downloadFile(file: PackFile) {
  const artifact = toArtifact(file)
  if (!artifact.id) {
    pushToast(t('chat.toast.downloadFailed'), { tone: 'danger' })
    return
  }
  try {
    const fetched = await fetchArtifactBlob(artifact, {
      baseOrigin: window.location.origin,
      sessionKey: currentSessionKey.value || undefined,
      authToken: readAuthToken(),
      requireSameOrigin: true,
    })
    if (!fetched.ok) {
      pushToast(t(fetched.status > 0 ? 'chat.toast.downloadFailedHttp' : 'chat.toast.downloadFailed', {
        status: fetched.status,
      }), { tone: 'danger' })
      return
    }
    const url = URL.createObjectURL(fetched.blob)
    const anchor = document.createElement('a')
    anchor.href = url
    anchor.download = file.name
    anchor.rel = 'noopener'
    anchor.click()
    setTimeout(() => {
      try {
        URL.revokeObjectURL(url)
      } catch (error) {
        // 释放 blob URL 失败只影响浏览器内存回收，不影响已完成的下载；留痕便于排查。
        console.warn('PackPanel: revokeObjectURL failed', error)
      }
    }, 60_000)
  } catch (error) {
    // 控制台保留技术细节，toast 给用户可重试的可见失败状态。
    console.warn('PackPanel: preview download failed', error)
    pushToast(t('chat.toast.downloadFailed'), { tone: 'danger' })
  }
}

function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return '0 B'
  if (bytes < 1024) return `${bytes} B`
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`
}

function onRun() {
  void packs.run({ sessionKey: currentSessionKey.value })
}

let stopObserving: (() => void) | null = null

/**
 * 会话首轮/任务类型变化时选包：旁路观察 chat.send，**不修改**请求本身。
 * 只有置信度够高才打开面板；低置信度只记录候选，不打扰。
 */
onMounted(() => {
  stopObserving = observeRpcCalls((method, params) => {
    if (method !== 'chat.send') return
    if (params.displayText && !params.message) return
    const text = String(params.message || '')
    if (!text || text.startsWith('/')) return
    const sessionKey = String(params.sessionKey || '')
    const record = packs.noteUserIntent(sessionKey, text)
    if (!record) return
    const openedFor = packs.state.value.panelOpen
    if (!openedFor && record.confidence >= packs.autoThreshold) {
      packs.openPanel({ reason: 'intent', packId: record.packId, sessionKey })
    }
  })
})

onBeforeUnmount(() => {
  stopObserving?.()
  stopObserving = null
})
</script>

<style scoped>
.pack-panel {
  background: var(--bg-surface);
  border: 1px solid var(--border);
  border-radius: var(--radius-lg);
  bottom: var(--sp-4);
  box-shadow: var(--shadow-xl);
  display: flex;
  flex-direction: column;
  max-width: calc(100vw - 32px);
  overflow: hidden;
  position: fixed;
  right: var(--sp-4);
  top: var(--sp-4);
  width: 420px;
  /* 右槽层级：低于模态对话框，高于内容区。 */
  z-index: var(--layer-drawer);
}

.pack-slide-enter-active,
.pack-slide-leave-active {
  transition: opacity var(--dur-base) var(--ease-out), transform var(--dur-base) var(--ease-out);
}

.pack-slide-enter-from,
.pack-slide-leave-to {
  opacity: 0;
  transform: translateX(16px);
}

.pack-head {
  align-items: flex-start;
  border-bottom: 1px solid var(--border);
  display: flex;
  gap: var(--sp-2);
  justify-content: space-between;
  padding: var(--sp-3) var(--sp-4);
}

.pack-head__title {
  font-size: var(--fs-md);
  margin: 0;
}

.pack-head__sub {
  color: var(--text-muted);
  font-size: var(--fs-xs);
  margin: var(--sp-1) 0 0;
}

.pack-icon-btn {
  align-items: center;
  background: transparent;
  border: 0;
  border-radius: var(--radius-sm);
  color: var(--text-muted);
  cursor: pointer;
  display: inline-flex;
  height: 24px;
  justify-content: center;
  width: 24px;
}

.pack-icon-btn:hover {
  background: var(--bg-hover);
  color: var(--text);
}

.pack-body {
  display: flex;
  flex-direction: column;
  gap: var(--sp-3);
  overflow-y: auto;
  padding: var(--sp-3) var(--sp-4) var(--sp-4);
}

.pack-list {
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.pack-item {
  align-items: center;
  background: transparent;
  border: 0;
  border-radius: var(--radius-sm);
  color: var(--text);
  cursor: pointer;
  display: flex;
  font-size: var(--fs-sm);
  gap: var(--sp-2);
  justify-content: space-between;
  padding: var(--sp-2) var(--sp-2);
  text-align: left;
}

.pack-item:hover {
  background: var(--bg-hover);
}

.pack-item.is-active {
  background: var(--bg-elevated);
  box-shadow: inset 2px 0 0 var(--accent);
}

.pack-item__state {
  border-radius: var(--radius-sm);
  font-size: var(--fs-2xs);
  padding: 1px 6px;
}

.pack-item__state.is-wired {
  background: var(--ok-surface, var(--bg-elevated));
  color: var(--ok);
}

.pack-item__state.is-declared {
  background: var(--bg-elevated);
  color: var(--text-dim);
}

.pack-detail {
  border-top: 1px solid var(--border);
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  padding-top: var(--sp-3);
}

.pack-detail__title {
  font-size: var(--fs-sm);
  margin: 0;
}

.pack-detail__desc {
  color: var(--text-muted);
  font-size: var(--fs-xs);
  margin: 0;
}

.pack-actions {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-1);
}

.pack-chip {
  background: var(--bg-elevated);
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  color: var(--text-muted);
  cursor: pointer;
  font-size: var(--fs-xs);
  padding: 3px 8px;
}

.pack-chip.is-active {
  border-color: var(--accent);
  color: var(--text);
}

.pack-why {
  background: var(--bg-elevated);
  border-radius: var(--radius-sm);
  color: var(--text-muted);
  font-size: var(--fs-xs);
  padding: var(--sp-2);
}

.pack-why summary {
  color: var(--text);
  cursor: pointer;
  font-weight: 600;
}

.pack-why__reason,
.pack-why__conf,
.pack-why__prev {
  margin: var(--sp-1) 0 0;
}

.pack-why__matched {
  display: flex;
  flex-wrap: wrap;
  gap: 4px;
  margin: var(--sp-1) 0 0;
}

.pack-why__hit {
  background: var(--bg-surface);
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  padding: 0 4px;
}

.pack-params {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
}

.pack-field {
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.pack-field__label {
  color: var(--text-muted);
  font-size: var(--fs-xs);
}

.pack-field__text {
  min-height: 64px;
  resize: vertical;
}

.pack-run-row {
  align-items: center;
  display: flex;
  gap: var(--sp-2);
  margin-top: var(--sp-1);
}

.pack-hint {
  color: var(--text-dim);
  font-size: var(--fs-xs);
}

.pack-result {
  border-top: 1px solid var(--border);
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  padding-top: var(--sp-3);
}

.pack-degraded {
  background: var(--bg-elevated);
  border-left: 2px solid var(--warn-fill);
  color: var(--text-muted);
  font-size: var(--fs-xs);
  margin: 0;
  padding: var(--sp-2);
}

.pack-error {
  color: var(--danger, var(--text));
  font-size: var(--fs-xs);
  margin: 0;
}

.pack-blockers {
  color: var(--text-muted);
  font-size: var(--fs-xs);
  margin: 0;
  padding-left: var(--sp-3);
}

.pack-blockers li {
  margin-bottom: 4px;
}

.pack-audio-row {
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.pack-audio {
  width: 100%;
}

.pack-slides {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
}

.pack-slide {
  background: var(--bg-elevated);
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  padding: var(--sp-2);
}

.pack-slide h4 {
  font-size: var(--fs-sm);
  margin: 0 0 4px;
}

.pack-slide ul {
  color: var(--text-muted);
  font-size: var(--fs-xs);
  margin: 0;
  padding-left: var(--sp-3);
}

.pack-sheet {
  max-height: 240px;
  overflow: auto;
}

.pack-sheet table {
  border-collapse: collapse;
  font-size: var(--fs-xs);
  width: 100%;
}

.pack-sheet td {
  border: 1px solid var(--border);
  padding: 2px 6px;
}

.pack-plan {
  color: var(--text-muted);
  font-size: var(--fs-xs);
  margin: 0;
  padding-left: var(--sp-3);
}

.pack-summary {
  color: var(--text-muted);
  font-size: var(--fs-xs);
  margin: 0;
}

.pack-files {
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.pack-file {
  align-items: center;
  background: transparent;
  border: 0;
  color: var(--text);
  cursor: pointer;
  display: flex;
  font-size: var(--fs-xs);
  gap: 6px;
  padding: 0;
  text-align: left;
}

.pack-file:hover {
  color: var(--accent);
}

.pack-file__meta {
  color: var(--text-dim);
}

@media (max-width: 767.98px) {
  .pack-panel {
    bottom: 0;
    border-radius: 0;
    left: 0;
    max-width: none;
    right: 0;
    top: auto;
    height: 70vh;
    width: auto;
  }
}
</style>
