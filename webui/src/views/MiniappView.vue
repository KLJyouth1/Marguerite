<template>
  <!-- 线 B 的前端入口：一句话需求 → 小程序工程（miniapp.scaffold / diagnose / fix）。
       设计取舍：与 /review 同款「按需生成、离开即丢」——文件树只是本次生成的只读
       回执，真正打开工程属于编辑器的事；RPC 失败一律走 miniapp.failed 文案，
       不弹窗、不报错崩页面。 -->
  <div class="control-stage miniapp-stage">
    <header class="control-stage__header">
      <div class="control-stage__title-block">
        <h1 class="control-stage__title">{{ t('miniapp.title') }}</h1>
        <p class="control-stage__subtitle">{{ t('miniapp.subtitle') }}</p>
      </div>
      <div class="control-stage__actions">
        <button class="btn btn--primary" type="button" :disabled="loading" @click="generate">
          {{ loading ? t('miniapp.loading') : t('miniapp.generate') }}
        </button>
        <button class="btn btn--ghost" type="button" :disabled="!result || diagnosing" @click="diagnose">
          {{ diagnosing ? t('miniapp.diagnosing') : t('miniapp.diagnose') }}
        </button>
        <button class="btn btn--ghost" type="button" :disabled="!result || diagnosing" @click="fix">
          {{ t('miniapp.fix') }}
        </button>
      </div>
    </header>

    <section class="miniapp-form">
      <label class="miniapp-field">
        <span class="miniapp-label">{{ t('miniapp.platform') }}</span>
        <div class="miniapp-segments" role="radiogroup" data-testid="miniapp-platform">
          <button
            v-for="p in platforms"
            :key="p"
            type="button"
            class="miniapp-segment"
            :class="{ 'is-active': platform === p }"
            role="radio"
            :aria-checked="platform === p"
            @click="platform = p"
          >
            {{ p }}
          </button>
        </div>
      </label>
      <label class="miniapp-field">
        <span class="miniapp-label">{{ t('miniapp.brief') }}</span>
        <input
          v-model="brief"
          class="miniapp-brief"
          type="text"
          data-testid="miniapp-brief"
          :placeholder="t('miniapp.subtitle')"
          @keydown.enter="generate"
        />
      </label>
    </section>

    <p v-if="status" class="miniapp-status" role="status">{{ status }}</p>

    <EmptyState
      v-if="!result && !status"
      icon="blocks"
      :icon-size="32"
      :title="t('miniapp.empty.title')"
      :description="t('miniapp.empty.body')"
      test-id="miniapp-empty"
    />

    <section v-if="result" class="miniapp-result">
      <p class="miniapp-root"><code>{{ result.root }}</code></p>
      <ul class="miniapp-files" data-testid="miniapp-files">
        <li v-for="f in result.files" :key="f" class="miniapp-file"><code>{{ f }}</code></li>
      </ul>
    </section>

    <ul v-if="issues.length" class="miniapp-issues">
      <li v-for="(i, idx) in issues" :key="idx" class="miniapp-issue">
        <code class="miniapp-issue-loc">{{ i.file }}:{{ i.line }}</code>
        <span class="miniapp-issue-rule">{{ i.rule }}</span>
        <span class="miniapp-issue-msg">{{ i.message }}</span>
      </li>
    </ul>
  </div>
</template>

<script setup lang="ts">
import { ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRpcStore } from '@/stores/rpc'
import { useToasts } from '@/composables/useToasts'
import EmptyState from '@/components/EmptyState.vue'

// 契约 §2 只许这三个值；与 Rust 侧 PLATFORMS 严格对齐。
type MiniappPlatform = 'wechat' | 'douyin' | 'alipay'
const platforms: MiniappPlatform[] = ['wechat', 'douyin', 'alipay']

interface ScaffoldResult {
  ok?: boolean
  error?: string
  root: string
  platform: string
  files: string[]
  overwritten: string[]
  skipped_existing: string[]
  checked?: boolean
}
interface DiagIssue {
  file: string
  line: number
  rule: string
  message: string
}
interface FixResult {
  ok?: boolean
  error?: string
  fixed: number
  remaining: number
}

const { t } = useI18n()
const rpc = useRpcStore()
const { pushToast } = useToasts()

/** 把异常转成可读原因；失败路径必须同时给出原因与下一步，而不是只写“失败”。 */
function readableError(e: unknown): string {
  return e instanceof Error ? e.message : String(e)
}

const platform = ref<MiniappPlatform>('wechat')
const brief = ref('')
const result = ref<ScaffoldResult | null>(null)
const issues = ref<DiagIssue[]>([])
const loading = ref(false)
const diagnosing = ref(false)
const status = ref('')

function failWithToast(e: unknown): void {
  const message = t('miniapp.failed', { error: readableError(e) })
  status.value = message
  pushToast(message, { tone: 'danger' })
}

async function generate(): Promise<void> {
  // 空 brief 不发请求；但也不能“点了没反应”——给出可读提示。
  if (!brief.value.trim()) {
    pushToast(t('miniapp.briefRequired'), { tone: 'warn' })
    return
  }
  loading.value = true
  status.value = ''
  issues.value = []
  try {
    const data = await rpc.call<ScaffoldResult>('miniapp.scaffold', {
      platform: platform.value,
      brief: brief.value.trim(),
    })
    if (data.ok === false) throw new Error(data.error || 'miniapp.scaffold failed')
    result.value = data
  } catch (e) {
    // 失败要说人话：原因 + 下一步，并同时给出 toast（用户点主按钮后必有反馈）。
    result.value = null
    failWithToast(e)
  } finally {
    loading.value = false
  }
}

async function diagnose(): Promise<void> {
  if (!result.value) return
  diagnosing.value = true
  status.value = ''
  try {
    const data = await rpc.call<{ ok?: boolean; error?: string; issues: DiagIssue[] }>('miniapp.diagnose', {
      root: result.value.root,
    })
    if (data.ok === false) throw new Error(data.error || 'miniapp.diagnose failed')
    issues.value = data.issues ?? []
  } catch (e) {
    failWithToast(e)
  } finally {
    diagnosing.value = false
  }
}

async function fix(): Promise<void> {
  if (!result.value) return
  diagnosing.value = true
  status.value = ''
  try {
    const data = await rpc.call<FixResult>('miniapp.fix', { root: result.value.root })
    if (data.ok === false) throw new Error(data.error || 'miniapp.fix failed')
    // fix 之后重新诊断，让清单如实反映修后状态
    const diag = await rpc.call<{ ok?: boolean; error?: string; issues: DiagIssue[] }>('miniapp.diagnose', {
      root: result.value.root,
    })
    if (diag.ok === false) throw new Error(diag.error || 'miniapp.diagnose failed')
    issues.value = diag.issues ?? []
    status.value = `${t('miniapp.fixed')} ${data.fixed}`
  } catch (e) {
    failWithToast(e)
  } finally {
    diagnosing.value = false
  }
}
</script>

<style scoped>
.miniapp-stage {
  display: flex;
  flex-direction: column;
  gap: 1rem;
}
.miniapp-form {
  display: flex;
  flex-direction: column;
  gap: 0.75rem;
}
.miniapp-field {
  display: flex;
  flex-direction: column;
  gap: 0.35rem;
}
.miniapp-label {
  color: var(--text-muted);
  font-size: var(--fs-xs);
}
.miniapp-segments {
  display: inline-flex;
  gap: 0.25rem;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  padding: 0.15rem;
  width: fit-content;
}
.miniapp-segment {
  border: none;
  background: transparent;
  color: var(--text-muted);
  padding: 0.25rem 0.8rem;
  border-radius: var(--radius-sm);
  cursor: pointer;
  font-size: var(--fs-sm);
}
.miniapp-segment.is-active {
  background: var(--bg-surface);
  color: var(--text);
  border: 1px solid var(--border-strong);
}
.miniapp-brief {
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: var(--bg-surface);
  color: var(--text);
  padding: 0.5rem 0.7rem;
  font-size: var(--fs-sm);
}
.miniapp-status {
  color: var(--text-muted);
  font-size: var(--fs-sm);
}
.miniapp-root {
  margin: 0 0 0.4rem;
  color: var(--text-muted);
  font-size: var(--fs-xs);
  word-break: break-all;
}
.miniapp-files {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: 0.2rem;
}
.miniapp-file code {
  color: var(--text);
  font-size: var(--fs-xs);
}
.miniapp-issues {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: 0.4rem;
}
.miniapp-issue {
  padding: 0.5rem 0.7rem;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: var(--bg-surface);
  display: flex;
  gap: 0.5rem;
  flex-wrap: wrap;
  font-size: var(--fs-xs);
}
.miniapp-issue-loc {
  color: var(--text);
}
.miniapp-issue-rule {
  color: var(--danger);
}
.miniapp-issue-msg {
  color: var(--text-muted);
}
</style>
