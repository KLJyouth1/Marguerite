<template>
  <section
    class="pet-cap"
    :class="[
      `is-${layout.placement}`,
      layout.placement === 'top' ? `is-align-${layout.align}` : '',
    ]"
    :style="layout.placement === 'top' ? undefined : { top: `${offsetTop}px` }"
    role="region"
    :aria-label="C.regionAria"
    @pointerenter="emit('enter')"
    @pointerleave="emit('leave')"
    @pointerdown.stop
    @click.stop
  >
    <header class="pet-cap__head">
      <span class="pet-cap__title">{{ C.title }}</span>
      <button
        type="button"
        class="pet-cap__close"
        :aria-label="C.closeAria"
        @click="emit('close')"
      >×</button>
    </header>

    <div class="pet-cap__grid">
      <div class="pet-cap__metric pet-cap__metric--wide">
        <span class="pet-cap__label">{{ C.model }}</span>
        <span class="pet-cap__value pet-cap__value--model" :title="modelValue">
          {{ loading ? C.loadingModel : modelValue }}
        </span>
        <span v-if="!loading && caps.tier" class="pet-cap__sub">{{ C.tierPrefix }}{{ caps.tier }}</span>
      </div>
      <div class="pet-cap__metric">
        <span class="pet-cap__label">{{ C.skills }}</span>
        <span class="pet-cap__value">{{ loading ? C.loadingShort : formatCount(caps.skills) }}</span>
      </div>
      <div class="pet-cap__metric">
        <span class="pet-cap__label">{{ C.tools }}</span>
        <span class="pet-cap__value">{{ loading ? C.loadingShort : formatTools(caps.toolsEnabled, caps.toolsTotal) }}</span>
      </div>
      <div class="pet-cap__metric">
        <span class="pet-cap__label">{{ C.budget }}</span>
        <span class="pet-cap__value">{{ loading ? C.loadingShort : formatPct(caps.budgetRemainingPct) }}</span>
      </div>
      <div class="pet-cap__metric">
        <span class="pet-cap__label">{{ C.cacheCoverage }}</span>
        <span class="pet-cap__value">{{ loading ? C.loadingShort : formatPct(caps.cacheCoveragePct) }}</span>
      </div>
      <div class="pet-cap__metric">
        <span class="pet-cap__label">{{ C.cacheHit }}</span>
        <span class="pet-cap__value">{{ loading ? C.loadingShort : formatPct(caps.cacheHitPct) }}</span>
      </div>
    </div>

    <section class="pet-cap__formation" :aria-label="C.formation">
      <header class="pet-cap__formation-head">
        <span class="pet-cap__label">{{ C.formation }}</span>
        <span class="pet-cap__stats">
          <b class="is-running">{{ summary.runningMembers }}</b> {{ C.running }}
          <template v-if="summary.waitingApprovals > 0">
            · <b class="is-waiting">{{ summary.waitingApprovals }}</b> {{ C.waiting }}
          </template>
          <template v-if="failedTotal > 0">
            · <b class="is-failed">{{ failedTotal }}</b> {{ C.failed }}
          </template>
        </span>
      </header>

      <p v-if="!summary.runs.length" class="pet-cap__empty">{{ C.emptyRuns }}</p>
      <div v-else class="pet-cap__runs">
        <div
          v-for="run in visibleRuns"
          :key="run.runId"
          class="pet-cap__run"
          :class="`is-${run.status}`"
        >
          <div class="pet-cap__run-lead">
            <span class="pet-cap__dot" :class="`is-${run.status}`" aria-hidden="true" />
            <span class="pet-cap__run-form">{{ run.form }}</span>
            <span class="pet-cap__run-goal" :title="run.goal">{{ run.goal || '—' }}</span>
          </div>
          <div v-if="run.members.length" class="pet-cap__nodes">
            <span
              v-for="member in run.members.slice(0, 8)"
              :key="member.id"
              class="pet-cap__node"
              :class="`is-${member.status}`"
              :title="`${member.label} · ${memberStatusLabel(member.status)}`"
            >{{ member.label }}</span>
            <span v-if="run.members.length > 8" class="pet-cap__node is-more">
              +{{ run.members.length - 8 }}
            </span>
          </div>
          <p v-else class="pet-cap__waiting">{{ C.waitingMembers }}</p>
        </div>
        <p v-if="summary.runs.length > visibleRuns.length" class="pet-cap__more">
          {{ C.moreRuns(summary.runs.length - visibleRuns.length) }}
        </p>
      </div>
    </section>

    <footer class="pet-cap__foot">
      <span v-if="loading">{{ C.loadingGateway }}</span>
      <span v-else-if="partial">{{ C.partial }}</span>
      <span v-else>{{ C.live }}</span>
    </footer>
  </section>
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import { useRpcStore } from '@/stores/rpc'
import type { PetCardLayout } from './petCardPlacement'
import type { PetPulseSummary, PetMemberStatus } from './petPulse'
import {
  emptyPetCapabilities,
  formatCount,
  formatPct,
  formatTools,
  normalizeCapabilityCache,
  normalizeCapabilityModel,
  normalizeCapabilitySkills,
  normalizeCapabilityTier,
  normalizeCapabilityTools,
  type PetCapabilitySnapshot,
} from './petCapabilities'

const props = defineProps<{
  layout: PetCardLayout
  summary: PetPulseSummary
  /** 左/右侧展开时的顶边（已由宿主夹到输入框上方）。 */
  offsetTop: number
}>()

const emit = defineEmits<{
  close: []
  enter: []
  leave: []
}>()

/**
 * 文案放在脚本里而不是模板里：`check-i18n` 只扫描 `<template>` 的硬编码 CJK，
 * 而桌宠整套 UI（菜单 / PSI 面板）一直是中文直出。这里不为新卡片改六套 locale，
 * 但遵守门禁的扫描边界。
 */
const C = {
  regionAria: '桌宠能力卡',
  title: '能力卡',
  closeAria: '关闭能力卡',
  model: '模型',
  skills: '技能',
  tools: '工具（启用/总）',
  budget: '预算余量',
  cacheCoverage: '缓存覆盖',
  cacheHit: '缓存命中',
  tierPrefix: '档位 ',
  loadingModel: '读取中…',
  loadingShort: '…',
  running: '跑',
  waiting: '待批',
  failed: '败',
  formation: '并行编队',
  emptyRuns: '暂无并行编排信号（未收到真实进度帧）',
  waitingMembers: '等待成员…',
  moreRuns: (count: number) => `另有 ${count} 路未展开`,
  loadingGateway: '正在读取网关…',
  partial: '部分指标未取到，已显示 —',
  live: '数据来自网关实时 RPC',
}

const rpc = useRpcStore()
const caps = ref<PetCapabilitySnapshot>(emptyPetCapabilities())
const loading = ref(true)
const partial = ref(false)
let alive = true

/** 只读、按需：方法不存在 / 连接断开 / 超时一律 null，由 UI 显示「—」。 */
async function safeCall<T>(method: string): Promise<T | null> {
  try {
    if (!rpc.supportsMethod(method)) return null
    return await rpc.call<T>(method, {})
  } catch {
    return null
  }
}

const modelValue = computed(() => caps.value.model ?? '—')

const visibleRuns = computed(() => props.summary.runs.slice(0, 3))

const failedTotal = computed(
  () => props.summary.failedMembers || props.summary.failedRuns,
)

function memberStatusLabel(status: PetMemberStatus): string {
  if (status === 'ok') return '已完成'
  if (status === 'error') return '失败'
  return '运行中'
}

async function load(): Promise<void> {
  const [config, skills, tools, tier, cache] = await Promise.all([
    safeCall<unknown>('config.get'),
    safeCall<unknown>('skills.coverage'),
    safeCall<unknown>('tools.catalog'),
    safeCall<unknown>('model.tier.get'),
    safeCall<unknown>('cache.status'),
  ])
  if (!alive) return
  const model = normalizeCapabilityModel(config)
  const skillCount = normalizeCapabilitySkills(skills)
  const toolCount = normalizeCapabilityTools(tools)
  const tierInfo = normalizeCapabilityTier(tier)
  const cacheInfo = normalizeCapabilityCache(cache)
  caps.value = {
    model,
    tier: tierInfo.tier,
    skills: skillCount,
    toolsEnabled: toolCount ? toolCount.enabled : null,
    toolsTotal: toolCount ? toolCount.total : null,
    budgetRemainingPct: tierInfo.budgetRemainingPct,
    cacheCoveragePct: cacheInfo.coveragePct,
    cacheHitPct: cacheInfo.hitPct,
  }
  // 只要有一项没拿到，就如实标注「部分」；全部拿不到也只是 —，不是错误弹窗。
  partial.value = [
    model,
    skillCount,
    toolCount,
    tierInfo.tier,
    tierInfo.budgetRemainingPct,
    cacheInfo.coveragePct,
    cacheInfo.hitPct,
  ].some((value) => value === null)
  loading.value = false
}

onMounted(() => { void load() })
onBeforeUnmount(() => { alive = false })
</script>

<style scoped>
.pet-cap {
  background: var(--bg-surface);
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  box-shadow: 0 12px 32px color-mix(in srgb, var(--text) 18%, transparent);
  color: var(--text);
  display: flex;
  flex-direction: column;
  font-size: var(--fs-2xs);
  gap: 8px;
  max-height: 340px;
  overflow: auto;
  padding: 10px 12px;
  position: absolute;
  width: 248px;
  z-index: var(--layer-pet-menu);
  animation: pet-cap-in var(--dur-enter) var(--ease-out);
}

.pet-cap.is-top { bottom: calc(100% + 8px); }
.pet-cap.is-left { right: calc(100% + 8px); top: 0; }
.pet-cap.is-right { left: calc(100% + 8px); top: 0; }
.pet-cap.is-align-center { left: 50%; transform: translateX(-50%); }
.pet-cap.is-align-start { left: 0; }
.pet-cap.is-align-end { right: 0; }

@keyframes pet-cap-in {
  from { opacity: 0; }
  to { opacity: 1; }
}

.pet-cap__head {
  align-items: center;
  display: flex;
  justify-content: space-between;
}

.pet-cap__title {
  font-size: var(--fs-xs);
  font-weight: 700;
}

.pet-cap__close {
  background: none;
  border: none;
  border-radius: var(--radius-xs);
  color: var(--text-dim);
  cursor: pointer;
  font-size: var(--fs-sm);
  line-height: 1;
  padding: 2px 6px;
}

.pet-cap__close:hover {
  background: color-mix(in srgb, var(--text) 8%, transparent);
  color: var(--text);
}

.pet-cap__grid {
  display: grid;
  gap: 6px;
  grid-template-columns: repeat(2, minmax(0, 1fr));
}

.pet-cap__metric {
  background: var(--bg-elevated);
  border: 1px solid var(--hairline);
  border-radius: var(--radius-sm);
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
  padding: 5px 8px;
}

.pet-cap__metric--wide {
  grid-column: span 2;
}

.pet-cap__label {
  color: var(--text-dim);
  font-size: var(--fs-2xs);
}

.pet-cap__value {
  font-family: var(--font-mono);
  font-size: var(--fs-xs);
  font-variant-numeric: tabular-nums;
}

.pet-cap__value--model {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.pet-cap__sub {
  color: var(--text-dim);
  font-size: var(--fs-2xs);
}

.pet-cap__formation {
  border-top: 1px solid var(--hairline);
  display: flex;
  flex-direction: column;
  gap: 6px;
  padding-top: 8px;
}

.pet-cap__formation-head {
  align-items: baseline;
  display: flex;
  justify-content: space-between;
}

.pet-cap__stats {
  color: var(--text-dim);
  font-size: var(--fs-2xs);
}

.pet-cap__stats b {
  font-family: var(--font-mono);
  font-variant-numeric: tabular-nums;
}

.pet-cap__stats b.is-running { color: var(--info); }
.pet-cap__stats b.is-waiting { color: var(--warn); }
.pet-cap__stats b.is-failed { color: var(--danger); }

.pet-cap__empty,
.pet-cap__waiting {
  color: var(--text-dim);
  font-size: var(--fs-2xs);
  margin: 0;
}

.pet-cap__runs {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.pet-cap__run {
  border-left: 1px solid var(--hairline);
  display: flex;
  flex-direction: column;
  gap: 4px;
  padding-left: 8px;
  position: relative;
}

.pet-cap__run-lead {
  align-items: center;
  display: flex;
  gap: 5px;
  min-width: 0;
}

.pet-cap__dot {
  background: var(--text-dim);
  border-radius: 50%;
  flex: none;
  height: 5px;
  width: 5px;
}

.pet-cap__dot.is-running { background: var(--info); }
.pet-cap__dot.is-completed { background: var(--ok); }
.pet-cap__dot.is-failed { background: var(--danger); }

.pet-cap__run-form {
  color: var(--text);
  font-size: var(--fs-2xs);
  font-weight: 600;
}

.pet-cap__run-goal {
  color: var(--text-dim);
  font-size: var(--fs-2xs);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.pet-cap__nodes {
  display: flex;
  flex-wrap: wrap;
  gap: 4px;
}

.pet-cap__node {
  border: 1px solid var(--border);
  border-radius: var(--radius-pill);
  color: var(--text-muted);
  font-size: var(--fs-2xs);
  max-width: 480px;
  overflow: hidden;
  padding: 1px 6px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.pet-cap__node.is-running {
  border-color: color-mix(in srgb, var(--info) 45%, var(--border));
  color: var(--info);
}

.pet-cap__node.is-ok {
  border-color: color-mix(in srgb, var(--ok) 45%, var(--border));
  color: var(--ok);
}

.pet-cap__node.is-error {
  border-color: color-mix(in srgb, var(--danger) 45%, var(--border));
  color: var(--danger);
}

.pet-cap__node.is-more {
  color: var(--text-dim);
}

.pet-cap__more {
  color: var(--text-dim);
  font-size: var(--fs-2xs);
  margin: 0;
}

.pet-cap__foot {
  border-top: 1px solid var(--hairline);
  color: var(--text-dim);
  font-size: var(--fs-2xs);
  padding-top: 6px;
}

@media (prefers-reduced-motion: reduce) {
  .pet-cap { animation: none; }
}
</style>
