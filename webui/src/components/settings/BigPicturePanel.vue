<script setup lang="ts">
/**
 * P0-5 项目现状总览（BIG-PICTURE.md）面板。
 *
 * 后端：`bigPicture.get` / `bigPicture.ensure` / `bigPicture.apply`（core/src/gateway/big_picture_rpc.rs）。
 * 语义边界：get 只读；ensure 只在文件不存在时建四节骨架；apply 是正式文件唯一写入口，
 * 且只在候选存在时生效——候选由回合结束生成，用户不点「采纳」就永远不会覆盖正式文件。
 *
 * 诚实口径：未绑定项目根时后端返回 NO_PROJECT_ROOT，本面板如实显示，不伪造内容。
 */
import { computed, onMounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRpcStore } from '@/stores/rpc'
import { useSessionSpaceKey } from './useSessionSpaceKey'

const { t } = useI18n()
const rpc = useRpcStore()
const { sessionKey, hasSession } = useSessionSpaceKey()

const GET_METHOD = 'bigPicture.get'
const ENSURE_METHOD = 'bigPicture.ensure'
const APPLY_METHOD = 'bigPicture.apply'

interface PendingState {
  exists: boolean
  path: string
  content: string
}

interface BigPictureState {
  ok: boolean
  code?: string
  error?: string
  path?: string
  exists?: boolean
  truncated?: boolean
  content?: string
  pending?: PendingState
}

const state = ref<'idle' | 'loading' | 'ready' | 'unsupported' | 'error'>('idle')
const data = ref<BigPictureState | null>(null)
const error = ref<string | null>(null)
const busy = ref(false)

const hasPending = computed(() => data.value?.pending?.exists === true)
const officialExists = computed(() => data.value?.exists === true)
const noProjectRoot = computed(() => data.value?.code === 'NO_PROJECT_ROOT')

function isMethodMissing(message: string): boolean {
  return /method not found|NOT_IMPLEMENTED|unknown method/i.test(message)
}

async function load(): Promise<void> {
  if (!hasSession.value) {
    state.value = 'error'
    error.value = t('settings.bigPicture.sessionRequired')
    return
  }
  state.value = 'loading'
  error.value = null
  try {
    await rpc.waitForConnection()
    if (!rpc.supportsMethod(GET_METHOD)) {
      state.value = 'unsupported'
      return
    }
    const result = await rpc.call<BigPictureState>(GET_METHOD, { session: sessionKey.value })
    data.value = result
    state.value = result.ok ? 'ready' : 'error'
    if (!result.ok) error.value = result.error ?? t('settings.bigPicture.readFailed')
  } catch (e) {
    const message = e instanceof Error ? e.message : String(e)
    if (isMethodMissing(message)) {
      state.value = 'unsupported'
      return
    }
    state.value = 'error'
    error.value = message
  }
}

async function runAction(method: string): Promise<void> {
  busy.value = true
  error.value = null
  try {
    await rpc.waitForConnection()
    const result = await rpc.call<BigPictureState>(method, { session: sessionKey.value })
    if (!result.ok) {
      error.value = result.error ?? t('settings.bigPicture.actionFailed')
    }
    await load()
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e)
  } finally {
    busy.value = false
  }
}

watch(sessionKey, () => {
  void load()
})

onMounted(() => {
  void load()
})
</script>

<template>
  <section class="control-section" data-testid="big-picture-panel">
    <div class="control-section__head">
      <h3 class="control-section__title">{{ t('settings.bigPicture.title') }}</h3>
      <p class="control-section__desc">{{ t('settings.bigPicture.description') }}</p>
    </div>

    <p class="bigpicture-note" role="note">{{ t('settings.bigPicture.confirmNotice') }}</p>

    <div class="bigpicture-toolbar">
      <button type="button" class="btn btn--sm" :disabled="busy || state === 'loading'" @click="void load()">
        {{ t('settings.bigPicture.refresh') }}
      </button>
      <button
        v-if="state === 'ready' && !officialExists"
        type="button"
        class="btn btn--sm btn--ghost"
        :disabled="busy"
        @click="void runAction(ENSURE_METHOD)"
      >
        {{ t('settings.bigPicture.createSkeleton') }}
      </button>
      <button
        v-if="state === 'ready' && hasPending"
        type="button"
        class="btn btn--sm"
        :disabled="busy"
        @click="void runAction(APPLY_METHOD)"
      >
        {{ t('settings.bigPicture.applyPending') }}
      </button>
    </div>

    <div v-if="error" class="bigpicture-banner" role="alert">{{ error }}</div>
    <div v-if="state === 'loading'" class="bigpicture-empty">{{ t('settings.bigPicture.loading') }}</div>
    <p v-else-if="state === 'unsupported'" class="bigpicture-empty" role="status">
      {{ t('settings.bigPicture.unsupported') }}
    </p>
    <p v-else-if="noProjectRoot" class="bigpicture-empty" role="status">
      {{ t('settings.bigPicture.noProjectRoot') }}
    </p>

    <template v-else-if="state === 'ready' && data">
      <p class="bigpicture-path">
        <code>{{ data.path }}</code>
        <span v-if="data.truncated" class="bigpicture-tag">{{ t('settings.bigPicture.truncated') }}</span>
      </p>
      <pre class="bigpicture-body">{{ data.content || t('settings.bigPicture.empty') }}</pre>

      <template v-if="hasPending">
        <h4 class="bigpicture__subtitle">{{ t('settings.bigPicture.pendingTitle') }}</h4>
        <p class="bigpicture-note">{{ t('settings.bigPicture.pendingNotice') }}</p>
        <pre class="bigpicture-body">{{ data.pending?.content }}</pre>
      </template>
    </template>
  </section>
</template>

<style scoped>
.bigpicture-note {
  color: var(--text-dim);
  font-size: var(--fs-xs);
  margin: var(--sp-1) 0;
}
.bigpicture-toolbar {
  align-items: center;
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
  margin: var(--sp-3) 0;
}
.bigpicture-banner {
  background: color-mix(in srgb, var(--danger) 15%, var(--bg-surface));
  border-radius: var(--radius-sm);
  color: var(--danger);
  font-size: var(--fs-sm);
  margin: var(--sp-2) 0;
  padding: var(--sp-2) var(--sp-3);
}
.bigpicture-empty {
  color: var(--text-muted);
  font-size: var(--fs-sm);
  padding: var(--sp-3) 0;
}
.bigpicture-path {
  align-items: center;
  display: flex;
  flex-wrap: wrap;
  font-size: var(--fs-xs);
  gap: var(--sp-2);
  margin: var(--sp-2) 0;
}
.bigpicture-tag {
  border: 1px solid var(--border);
  border-radius: var(--radius-pill);
  color: var(--text-dim);
  font-size: var(--fs-xs);
  padding: 2px var(--sp-2);
}
.bigpicture-body {
  background: var(--bg-surface);
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  font-size: var(--fs-sm);
  margin: var(--sp-2) 0;
  max-height: 22rem;
  overflow: auto;
  padding: var(--sp-3);
  white-space: pre-wrap;
}
.bigpicture__subtitle {
  font-size: var(--fs-sm);
  margin: var(--sp-4) 0 var(--sp-2);
}
</style>
