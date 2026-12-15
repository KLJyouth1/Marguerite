<template>
  <div class="design-view">
    <header class="dg-topbar">
      <div class="dg-topbar__left">
        <span class="doc-dot" />
        <h1 class="doc-title">{{ meta?.title || t('design.title') }}</h1>
        <span class="sync" :data-state="syncState">{{ stateLabel }}</span>
        <span class="rev">r{{ meta?.rev ?? 0 }} · {{ crdt.size }} ops</span>
      </div>

      <div class="dg-topbar__right">
        <button class="btn" :disabled="undoStack.length === 0" :title="t('design.undo')" @click="store.undo()">
          {{ t('design.undo') }}
        </button>
        <button class="btn" :disabled="redoStack.length === 0" :title="t('design.redo')" @click="store.redo()">
          {{ t('design.redo') }}
        </button>
        <span class="divider" />
        <button class="btn" :disabled="busy || !meta" @click="saveVersion">{{ t('design.version.save') }}</button>
        <button class="btn" :disabled="exporting || !meta" @click="exportPng">
          {{ exporting ? t('design.export.busy') : t('design.export.png') }}
        </button>
        <select v-model.number="pngScale" class="select" :aria-label="t('design.export.scale')">
          <option :value="1">1x</option>
          <option :value="2">2x</option>
          <option :value="3">3x</option>
        </select>
        <button class="btn" :disabled="!meta" @click="exportTokens">{{ t('design.export.tokens') }}</button>
      </div>
    </header>

    <div v-if="linkError" class="link-error" role="alert" data-studio-link-error>
      {{ linkError }}
    </div>

    <div v-if="booting" class="boot" data-testid="design-boot">
      <span class="boot__spinner" aria-hidden="true" />
      <div>
        <b>{{ t('design.boot.starting') }}</b>
        <p>{{ t('design.boot.waiting', { seconds: bootElapsedSec }) }}</p>
      </div>
    </div>

    <div v-else-if="fatal" class="fatal">
      <p class="fatal__title">{{ t('design.error.title') }}</p>
      <p class="fatal__detail">{{ fatal }}</p>
      <button class="btn" @click="reload">{{ t('design.error.retry') }}</button>
    </div>

    <div v-else class="body">
      <DesignToolbar :store="store" @zoom-in="canvas?.zoomStep(1)" @zoom-out="canvas?.zoomStep(-1)" @fit="canvas?.zoomToFit()" />

      <div class="left">
        <DesignLayerTree :store="store" />
        <DesignAssets :store="store" />
      </div>

      <div class="stage">
        <DesignCanvas ref="canvasRef" :store="store" />
        <DesignParticipants :store="store" />

        <div v-if="conflicts.length > 0" class="conflicts">
          <div class="conflicts__head">
            <span>{{ t('design.conflict.title') }}</span>
            <button class="conflicts__clear" @click="clearConflicts">{{ t('design.conflict.clear') }}</button>
          </div>
          <div v-for="entry in conflicts" :key="entry.id" class="conflict">
            <p class="conflict__text">
              {{ t('design.conflict.body', { who: entry.byLabel, layer: layerName(entry.lid), path: entry.path }) }}
            </p>
            <div class="conflict__actions">
              <button class="conflict__restore" @click="store.restoreMine(entry)">{{ t('design.conflict.restore') }}</button>
              <button class="conflict__dismiss" @click="store.dismissConflict(entry.id)">{{ t('design.conflict.dismiss') }}</button>
            </div>
          </div>
        </div>

        <div v-if="booting" class="boot">
          <span class="boot__spinner" />
          <span>{{ t('design.loading') }}</span>
        </div>
      </div>

      <DesignInspector :store="store" />
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRoute, useRouter } from 'vue-router'

import { isRetryableStudioError, studioApi } from '../studio/api'
import { downloadBlob, renderArtboardPng, safeFilename, tokensJson } from '../design/export'
import { useDesignStore } from '../design/store'
import DesignAssets from '../design/components/DesignAssets.vue'
import DesignCanvas from '../design/components/DesignCanvas.vue'
import DesignInspector from '../design/components/DesignInspector.vue'
import DesignLayerTree from '../design/components/DesignLayerTree.vue'
import DesignParticipants from '../design/components/DesignParticipants.vue'
import DesignToolbar from '../design/components/DesignToolbar.vue'

const { t } = useI18n()
const route = useRoute()
const router = useRouter()
const store = useDesignStore()
const { meta, syncState, busy, conflicts, undoStack, redoStack, crdt } = store
/** 启动计时器节拍（ms），与 /studio 同源，便于两处行为一致。 */
const BOOT_TICK_MS = 1000
const LAST_INDEX_OFFSET = 1

const canvasRef = ref<InstanceType<typeof DesignCanvas> | null>(null)
const canvas = computed(() => canvasRef.value)
const booting = ref(true)
const bootElapsedSec = ref(0)
const fatal = ref('')
const linkError = ref('')
const exporting = ref(false)
const pngScale = ref(2)
let bootTimer: ReturnType<typeof setInterval> | null = null
let linkGeneration = 0

const stateLabel = computed(() => {
  const map: Record<string, string> = {
    idle: t('design.sync.idle'),
    connecting: t('design.sync.connecting'),
    live: t('design.sync.live'),
    offline: t('design.sync.offline'),
  }
  return map[syncState.value] ?? syncState.value
})

function layerName(lid: string): string {
  return store.doc.value.layers.get(lid)?.name ?? lid
}

function clearConflicts() {
  for (const entry of [...conflicts.value]) store.dismissConflict(entry.id)
}

async function consumeStudioLink(): Promise<void> {
  const generation = ++linkGeneration
  const rawProject = route.query.project
  const rawAsset = route.query.asset
  if (!rawProject && !rawAsset) {
    linkError.value = ''
    return
  }
  const projectId = typeof rawProject === 'string' ? rawProject.trim() : ''
  const assetId = typeof rawAsset === 'string' ? rawAsset.trim() : ''
  if (!projectId || !assetId) {
    linkError.value = t('design.studioLink.invalid')
    console.error('[design-studio-link] invalid query', rawProject, rawAsset)
    return
  }

  linkError.value = ''
  try {
    const data = await studioApi.getProject(projectId)
    if (generation !== linkGeneration) return
    const project = data.project
    const asset = project?.assets.find(item => item.id === assetId)
    if (!project || project.id !== projectId || !asset) {
      throw new Error(t('design.studioLink.invalid'))
    }
    store.addStudioReference({
      projectId,
      assetId,
      name: asset.name,
      kind: asset.kind,
      width: asset.width,
      height: asset.height,
    })
    const query = { ...route.query }
    delete query.project
    delete query.asset
    await router.replace({ query })
  } catch (error) {
    if (generation !== linkGeneration) return
    console.error('[design-studio-link] asset import failed', projectId, assetId, error)
    linkError.value = t('design.studioLink.failed', {
      error: error instanceof Error ? error.message : String(error),
    })
  }
}

async function reload() {
  fatal.value = ''
  booting.value = true
  bootElapsedSec.value = 0
  const startedAt = Date.now()
  if (bootTimer) clearInterval(bootTimer)
  bootTimer = setInterval(() => {
    bootElapsedSec.value = Math.floor((Date.now() - startedAt) / BOOT_TICK_MS)
  }, BOOT_TICK_MS)
  const backoff = [800, 1200, 1800, 2500, 3000]
  let attempt = 0
  try {
    // 与 /studio 同源：侧车冷启动时先回 501/502，几秒后才注册 /api/design。
    for (;;) {
      try {
        await store.open()
        await consumeStudioLink()
        return
      } catch (error) {
        if (!isRetryableStudioError(error) || Date.now() - startedAt >= 120_000) {
          fatal.value = error instanceof Error ? error.message : String(error)
          return
        }
        await new Promise(resolve => setTimeout(resolve, backoff[Math.min(attempt, backoff.length - LAST_INDEX_OFFSET)]))
        attempt++
      }
    }
  } finally {
    booting.value = false
    if (bootTimer) {
      clearInterval(bootTimer)
      bootTimer = null
    }
  }
}

async function saveVersion() {
  const label = `${t('design.version.label')} ${new Date().toLocaleTimeString()}`
  await store.snapshotVersion(label)
}

async function exportPng() {
  const board = store.doc.value.artboards[0]
  if (!board) return
  exporting.value = true
  try {
    const result = await renderArtboardPng(store.doc.value, board.id, { scale: pngScale.value })
    downloadBlob(result.blob, safeFilename(`${meta.value?.title ?? 'design'}@${pngScale.value}x`, 'png'))
    store.notify(
      t('design.export.pngDone', { w: result.width, h: result.height, skipped: result.skippedImages }),
      result.skippedImages > 0 ? 'warn' : 'ok',
    )
  } catch (error) {
    store.notify(error instanceof Error ? error.message : String(error), 'danger')
  } finally {
    exporting.value = false
  }
}

function exportTokens() {
  const docId = meta.value?.id ?? ''
  const blob = new Blob([tokensJson(store.doc.value, docId)], { type: 'application/json' })
  downloadBlob(blob, safeFilename(`${meta.value?.title ?? 'design'}-tokens`, 'json'))
  store.notify(t('design.export.tokensDone'), 'ok')
}

onMounted(() => {
  void reload()
})

watch(
  () => [route.query.project, route.query.asset],
  () => {
    if (!booting.value && !fatal.value) void consumeStudioLink()
  },
)

onBeforeUnmount(() => {
  linkGeneration++
  store.close()
})
</script>

<style scoped>
.design-view {
  display: flex;
  flex-direction: column;
  height: 100%;
  min-height: 0;
  background: var(--bg);
  color: var(--text);
  overflow: hidden;
}

/*
 * 类名必须带 `dg-` 前缀：`assets/base.css` 里有一条**全局** `.topbar`
 * （`position:absolute; inset:12px 12px auto 12px; pointer-events:none`），
 * 是给应用外壳顶栏用的。作用域样式只加 `[data-v-*]`，不会把那条全局规则挤掉，
 * 于是画布顶栏会被拉出文档流盖住画布，导出按钮也被属性面板挡住（实测点不到）。
 */
.dg-topbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--sp-3);
  height: 40px;
  padding: 0 var(--sp-3);
  border-bottom: 1px solid var(--border);
  background: var(--bg-surface);
  flex-shrink: 0;
}

.dg-topbar__left,
.dg-topbar__right {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  min-width: 0;
}

.doc-dot {
  width: 7px;
  height: 7px;
  border-radius: var(--radius-full);
  background: var(--accent);
  flex-shrink: 0;
}

.doc-title {
  margin: 0;
  font-size: 12px;
  font-weight: 600;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  max-width: 260px;
}

.sync {
  font-size: 11px;
  padding: 1px 6px;
  border-radius: var(--radius-pill);
  border: 1px solid var(--border);
  color: var(--text-dim);
  white-space: nowrap;
}

.sync[data-state='live'] {
  color: var(--ok);
  border-color: color-mix(in srgb, var(--ok) 40%, transparent);
}

.sync[data-state='offline'] {
  color: var(--danger);
  border-color: color-mix(in srgb, var(--danger) 40%, transparent);
}

.sync[data-state='connecting'] {
  color: var(--warn);
  border-color: color-mix(in srgb, var(--warn) 40%, transparent);
}

.rev {
  font-size: 11px;
  color: var(--text-dim);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}

.btn {
  height: 24px;
  padding: 0 9px;
  border: 1px solid var(--border);
  border-radius: var(--radius-control);
  background: var(--bg);
  color: var(--text-muted);
  font-size: 11px;
  cursor: pointer;
  white-space: nowrap;
  transition: border-color var(--dur-fast) var(--ease-standard), color var(--dur-fast) var(--ease-standard);
}

.btn:hover:not(:disabled) {
  border-color: var(--accent);
  color: var(--accent);
}

.btn:disabled {
  opacity: 0.4;
  cursor: not-allowed;
}

.btn--primary {
  border-color: color-mix(in srgb, var(--accent) 55%, transparent);
  color: var(--accent);
}

.divider {
  width: 1px;
  height: 16px;
  background: var(--border);
}

.select {
  height: 24px;
  border: 1px solid var(--border);
  border-radius: var(--radius-control);
  background: var(--bg);
  color: var(--text-muted);
  font-size: 11px;
  padding: 0 var(--sp-1);
  outline: none;
}

.link-error {
  flex-shrink: 0;
  padding: 7px 12px;
  border-bottom: 1px solid color-mix(in srgb, var(--danger) 45%, var(--border));
  background: color-mix(in srgb, var(--danger) 8%, var(--bg-surface));
  color: var(--danger);
  font-size: 12px;
}

.body {
  flex: 1;
  display: flex;
  min-height: 0;
}

.left {
  display: flex;
  flex-direction: column;
  min-height: 0;
  border-right: 1px solid var(--border);
}

.stage {
  position: relative;
  flex: 1;
  min-width: 0;
  min-height: 0;
}

.conflicts {
  position: absolute;
  right: 10px;
  bottom: 10px;
  width: 232px;
  max-height: 46%;
  overflow-y: auto;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-card);
  background: color-mix(in srgb, var(--bg-elevated) 94%, transparent);
  box-shadow: var(--shadow-lg);
  backdrop-filter: blur(8px);
  z-index: 70;
}

.conflicts__head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 6px 9px 4px;
  font-size: 11px;
  font-weight: 600;
  color: var(--warn);
}

.conflicts__clear {
  border: none;
  background: transparent;
  color: var(--text-dim);
  font-size: 11px;
  cursor: pointer;
}

.conflict {
  padding: 4px 9px 7px;
  border-top: 1px solid var(--border);
}

.conflict__text {
  margin: 0 0 var(--sp-1);
  font-size: 11px;
  line-height: 1.5;
  color: var(--text-muted);
}

.conflict__actions {
  display: flex;
  gap: var(--sp-1);
}

.conflict__restore,
.conflict__dismiss {
  border: 1px solid var(--border);
  border-radius: var(--radius-pill);
  background: transparent;
  font-size: 11px;
  padding: 1px 7px;
  cursor: pointer;
}

.conflict__restore {
  color: var(--accent);
}

.conflict__dismiss {
  color: var(--text-dim);
}

.boot {
  position: absolute;
  inset: 0;
  display: flex;
  align-items: center;
  justify-content: center;
  gap: var(--sp-2);
  font-size: 11px;
  color: var(--text-dim);
  background: var(--bg);
}

.boot__spinner {
  width: 14px;
  height: 14px;
  border: 2px solid var(--border);
  border-top-color: var(--accent);
  border-radius: var(--radius-full);
  animation: spin var(--dur-slow) linear infinite;
}

@keyframes spin {
  to {
    transform: rotate(360deg);
  }
}

.fatal {
  flex: 1;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: var(--sp-2);
  padding: var(--sp-5);
  text-align: center;
}

.boot {
  flex: 1;
  display: flex;
  align-items: center;
  justify-content: center;
  gap: var(--sp-4);
  padding: var(--sp-5);
  color: var(--text);
}

.boot__spinner {
  width: 22px;
  height: 22px;
  border-radius: 50%;
  border: 2px solid color-mix(in srgb, var(--accent) 25%, transparent);
  border-top-color: var(--accent);
  animation: design-spin var(--dur-slow) linear infinite;
}

.boot b {
  display: block;
  font-size: 13px;
}

.boot p {
  margin: var(--sp-1) 0 0;
  color: var(--text-muted);
  font-size: 11px;
}

@keyframes design-spin {
  to {
    transform: rotate(360deg);
  }
}

.fatal__title {
  margin: 0;
  font-size: 13px;
  font-weight: 600;
  color: var(--danger);
}

.fatal__detail {
  margin: 0;
  max-width: 520px;
  font-size: 11px;
  color: var(--text-muted);
  line-height: 1.6;
  word-break: break-word;
}
</style>
