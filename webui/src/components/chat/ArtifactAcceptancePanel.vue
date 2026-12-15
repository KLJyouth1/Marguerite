<!--
  产物验收面板（交付回执内）。

  回答用户能直接感知的两个问题：
  1. 这个回合的产物到底被**执行检查**了多少项、还有多少没覆盖；
  2. 每条问题出在哪、证据是什么、回炉了几轮、上轮修好了几个。

  设计取舍：
  · 数字口径全部来自后端报告（`counts`），前端不重算，避免两套口径漂移；
  · `notChecked` 永远显示，不因为没有 findings 就隐藏——跳过 ≠ 通过；
  · 后端不支持该方法时整块不渲染，不伪造「检查通过」。
-->
<template>
  <div v-if="visible" class="aa" data-testid="artifact-acceptance">
    <h4 class="aa__label">{{ t('chat.receipt.artifactAcceptance.title') }}</h4>
    <p class="aa__summary" data-testid="aa-summary">{{ summaryText }}</p>

    <p v-if="loading && !items.length" class="aa__note">{{ t('chat.receipt.artifactAcceptance.checking') }}</p>
    <p v-else-if="error" class="aa__note aa__note--error">{{ error }}</p>
    <p v-else-if="!items.length" class="aa__note">{{ t('chat.receipt.artifactAcceptance.empty') }}</p>

    <ul v-else class="aa__list">
      <li v-for="item in items" :key="item.path" class="aa__item">
        <button type="button" class="aa__head" @click="toggle(item.path)">
          <span class="aa__dot" :class="item.passed ? 'is-ok' : 'is-fail'" />
          <code class="aa__path" :title="item.path">{{ baseName(item.path) }}</code>
          <span class="aa__meta">{{ item.summary || item.kind }}</span>
          <span v-if="item.roundSummary" class="aa__round">{{ item.roundSummary }}</span>
          <Icon :name="openPath === item.path ? 'chevronDown' : 'chevronRight'" :size="11" aria-hidden="true" />
        </button>

        <div v-if="openPath === item.path" class="aa__detail">
          <p v-if="detailLoading" class="aa__note">{{ t('chat.receipt.artifactAcceptance.checking') }}</p>
          <template v-else-if="details[item.path]">
            <ul v-if="details[item.path].report.findings.length" class="aa__findings">
              <li v-for="(finding, i) in details[item.path].report.findings" :key="`f-${i}`" class="aa__finding">
                <span class="aa__code">[{{ finding.code }}]</span>
                <!-- 启发式项只告警：不标出来，用户会以为 PASS 和问题自相矛盾 -->
                <span v-if="finding.blocking === false" class="aa__advisory">
                  {{ t('chat.receipt.artifactAcceptance.advisory') }}
                </span>
                <span class="aa__loc">{{ finding.location }}</span>
                <span class="aa__msg">{{ finding.message }}</span>
                <code class="aa__evidence">{{ evidenceText(finding.evidence) }}</code>
                <code v-if="screenshotOf(finding)" class="aa__shot">{{ screenshotOf(finding) }}</code>
                <span v-if="finding.remedy" class="aa__remedy">{{ finding.remedy }}</span>
              </li>
            </ul>
            <p v-else class="aa__note">{{ t('chat.receipt.artifactAcceptance.noFindings') }}</p>

            <ol v-if="roundsOf(item.path).length > 1" class="aa__rounds">
              <li v-for="round in roundsOf(item.path)" :key="`r-${round.round}`" class="aa__round-row">
                <span class="aa__round-no">{{ t('chat.receipt.artifactAcceptance.roundLabel', { n: round.round }) }}</span>
                <span class="aa__round-fix">{{ roundLine(round) }}</span>
                <span v-if="round.changes" class="aa__round-why">{{ round.changes }}</span>
              </li>
            </ol>

            <p v-if="details[item.path].report.notChecked.length" class="aa__uncovered">
              <strong>{{ t('chat.receipt.artifactAcceptance.uncovered') }}：</strong>
              <span
                v-for="(gap, i) in details[item.path].report.notChecked"
                :key="`n-${i}`"
                class="aa__gap"
              >{{ gap.checkId }}（{{ gap.reason }}）</span>
            </p>

            <button type="button" class="aa__rerun" :disabled="checking" @click="recheck(item.path)">
              {{ checking ? t('chat.receipt.artifactAcceptance.checking') : t('chat.receipt.artifactAcceptance.rerun') }}
            </button>
          </template>
        </div>
      </li>
    </ul>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import { useRpcStore } from '@/stores/rpc'

interface AcceptanceItem {
  path: string
  kind?: string
  passed?: boolean
  summary?: string
  roundSummary?: string
  counts?: { checked?: number; notChecked?: number; findings?: number; advisory?: number }
  updatedAt?: number
}

interface AcceptanceFinding {
  code: string
  location: string
  message: string
  severity?: string
  tier?: 'deterministic' | 'heuristic'
  blocking?: boolean
  note?: string
  heuristicReason?: string
  evidence?: Record<string, unknown>
  remedy?: string
}

interface AcceptanceDetail {
  report: {
    findings: AcceptanceFinding[]
    notChecked: Array<{ checkId: string; reason: string }>
    rounds?: Array<{ round: number; resolved: number; persisted: number; introduced: number; changes?: string }>
  }
}

const props = defineProps<{ sessionKey: string }>()

const { t } = useI18n()
const rpc = useRpcStore()

const items = ref<AcceptanceItem[]>([])
const details = ref<Record<string, AcceptanceDetail>>({})
const loading = ref(false)
const detailLoading = ref(false)
const checking = ref(false)
const error = ref('')
const openPath = ref('')

const supported = computed(() => rpc.supportsMethod?.('artifact.acceptance.list') ?? true)
const visible = computed(() => supported.value && Boolean(props.sessionKey))

const summaryText = computed(() => {
  if (!items.value.length) return ''
  const checked = items.value.reduce((sum, item) => sum + (item.counts?.checked ?? 0), 0)
  const uncovered = items.value.reduce((sum, item) => sum + (item.counts?.notChecked ?? 0), 0)
  const findings = items.value.reduce((sum, item) => sum + (item.counts?.findings ?? 0), 0)
  const advisory = items.value.reduce((sum, item) => sum + (item.counts?.advisory ?? 0), 0)
  const tail = advisory ? `（其中 ${advisory} 项为启发式，不阻断）` : ''
  return `${items.value.length} 个产物 · 检查了 ${checked} 项，${uncovered} 项未覆盖，${findings} 个问题${tail}`
})

function baseName(path: string): string {
  const parts = path.split(/[\\/]/)
  return parts[parts.length - 1] || path
}

function evidenceText(evidence?: Record<string, unknown>): string {
  if (!evidence) return ''
  const entries = Object.entries(evidence).filter(([key]) => key !== 'screenshot').slice(0, 4)
  return entries.map(([key, value]) => `${key}=${typeof value === 'object' ? JSON.stringify(value) : String(value)}`).join(', ')
}

function screenshotOf(finding: AcceptanceFinding): string {
  const value = finding.evidence?.screenshot
  return typeof value === 'string' ? value : ''
}

function roundsOf(path: string) {
  return details.value[path]?.report.rounds ?? []
}

function roundLine(round: { resolved: number; persisted: number; introduced: number }): string {
  return `已修 ${round.resolved}，未修 ${round.persisted}，新引入 ${round.introduced}`
}

async function refresh() {
  if (!visible.value) return
  loading.value = true
  error.value = ''
  try {
    const res = await rpc.call<{ items?: AcceptanceItem[]; error?: string }>('artifact.acceptance.list', {
      sessionKey: props.sessionKey,
    })
    if (res.error) {
      error.value = res.error
      return
    }
    items.value = res.items ?? []
  } catch (err) {
    error.value = String(err)
  } finally {
    loading.value = false
  }
}

async function loadDetail(path: string) {
  if (details.value[path]) return
  detailLoading.value = true
  try {
    const res = await rpc.call<{ exists?: boolean; report?: AcceptanceDetail['report']; error?: string }>(
      'artifact.acceptance.latest',
      { path },
    )
    if (res.error) {
      error.value = res.error
      return
    }
    if (res.exists && res.report) {
      details.value = { ...details.value, [path]: { report: res.report } }
    }
  } catch (err) {
    error.value = String(err)
  } finally {
    detailLoading.value = false
  }
}

function toggle(path: string) {
  openPath.value = openPath.value === path ? '' : path
  if (openPath.value) void loadDetail(path)
}

async function recheck(path: string) {
  checking.value = true
  error.value = ''
  try {
    const res = await rpc.call<{ error?: string; summary?: string }>('artifact.acceptance.check', {
      path,
      sessionKey: props.sessionKey,
    })
    if (res.error) {
      error.value = res.error
      return
    }
    delete details.value[path]
    details.value = { ...details.value }
    await loadDetail(path)
    await refresh()
  } catch (err) {
    error.value = String(err)
  } finally {
    checking.value = false
  }
}

onMounted(() => {
  void refresh()
})

watch(
  () => props.sessionKey,
  () => {
    items.value = []
    details.value = {}
    openPath.value = ''
    void refresh()
  },
)
</script>

<style scoped>
.aa {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  padding: var(--sp-3);
  border-radius: var(--radius-card);
  border: 1px solid var(--border);
  background: color-mix(in srgb, var(--text) 4%, transparent);
}

.aa__label {
  margin: 0;
  font-size: var(--fs-2xs);
  font-weight: 600;
  letter-spacing: var(--eyebrow-track);
  color: var(--text-muted);
}

.aa__summary {
  margin: 0;
  font-size: var(--fs-2xs);
  color: var(--text);
  font-variant-numeric: tabular-nums;
}

.aa__note {
  margin: 0;
  font-size: var(--fs-2xs);
  color: var(--text-muted);
}

.aa__note--error {
  color: var(--danger);
}

.aa__list {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
}

.aa__head {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  width: 100%;
  padding: var(--sp-1) 0;
  border: 0;
  background: transparent;
  color: inherit;
  font: inherit;
  text-align: left;
  cursor: pointer;
}

.aa__dot {
  width: 7px;
  height: 7px;
  border-radius: 50%;
  flex: 0 0 auto;
  background: var(--text-muted);
}

.aa__dot.is-ok {
  background: var(--accent);
}

.aa__dot.is-fail {
  background: var(--danger);
}

.aa__path {
  font-size: var(--fs-2xs);
  font-family: var(--font-mono);
  max-width: 220px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.aa__meta {
  font-size: var(--fs-2xs);
  color: var(--text-muted);
  font-variant-numeric: tabular-nums;
}

.aa__round {
  font-size: var(--fs-2xs);
  color: var(--accent);
}

.aa__detail {
  padding: var(--sp-1) 0 var(--sp-1) var(--sp-3);
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
}

.aa__findings {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
}

.aa__finding {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-1) var(--sp-2);
  font-size: var(--fs-2xs);
  line-height: 1.45;
}

.aa__code {
  color: var(--danger);
  font-family: var(--font-mono);
}

/* 启发式项：与阻断项在视觉上必须区分得开，否则教训就是「红点 = 全都没过」 */
.aa__advisory {
  padding: 0 var(--sp-1);
  border-radius: var(--radius-sm);
  border: 1px solid var(--warning, var(--text-muted));
  color: var(--warning, var(--text-muted));
  font-size: var(--fs-2xs);
  white-space: nowrap;
}

.aa__loc {
  color: var(--text-muted);
  font-family: var(--font-mono);
}

.aa__evidence {
  flex-basis: 100%;
  font-size: var(--fs-2xs);
  color: var(--text-muted);
  white-space: pre-wrap;
  word-break: break-all;
}

.aa__remedy {
  flex-basis: 100%;
  font-size: var(--fs-2xs);
  color: var(--text-muted);
}

.aa__shot {
  flex-basis: 100%;
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  color: var(--text-muted);
  word-break: break-all;
}

.aa__rounds {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.aa__round-row {
  display: flex;
  flex-wrap: wrap;
  gap: 2px var(--sp-1);
  font-size: var(--fs-2xs);
  color: var(--text-muted);
}

.aa__round-no {
  color: var(--accent);
  font-variant-numeric: tabular-nums;
}

.aa__round-why {
  flex-basis: 100%;
}

.aa__uncovered {
  margin: 0;
  font-size: var(--fs-2xs);
  color: var(--accent);
}

.aa__gap {
  margin-right: 8px;
}

.aa__rerun {
  align-self: flex-start;
  min-height: 24px;
  padding: var(--sp-1) var(--sp-2);
  font-size: var(--fs-2xs);
  border-radius: var(--radius-control);
  border: 1px solid var(--border);
  background: transparent;
  color: inherit;
  cursor: pointer;
}

.aa__rerun:disabled {
  opacity: 0.5;
  cursor: default;
}
</style>
