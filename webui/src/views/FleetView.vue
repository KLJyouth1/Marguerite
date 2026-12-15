<template>
  <div class="control-stage fleet-stage">
    <header class="control-stage__header">
      <div class="control-stage__title-block">
        <p class="fleet-kicker">Model Fleet</p>
        <h1 class="control-stage__title">{{ t('fleet.title') }}</h1>
        <p class="control-stage__subtitle">{{ t('fleet.subtitle') }}</p>
      </div>
      <div class="control-stage__actions">
        <button class="btn btn--ghost" @click="loadFleet">
          <Icon name="refresh" :size="16" /><span>{{ t('fleet.refresh') }}</span>
        </button>
      </div>
    </header>

    <section class="fleet-hero" aria-hidden="true">
      <div class="fleet-hero__orbit" />
      <div class="fleet-hero__orbit fleet-hero__orbit--inner" />
      <div class="fleet-hero__core">
        <span class="fleet-hero__brand">Marguerite</span>
        <span class="fleet-hero__pulse" />
      </div>
    </section>

    <section v-if="error" class="fleet-error">{{ error }}</section>

    <section v-if="loading && roles.length === 0" class="fleet-grid" aria-busy="true">
      <div
        v-for="n in 3"
        :key="n"
        class="fleet-role-card fleet-role-card--skeleton"
        aria-hidden="true"
      >
        <span class="fleet-skeleton fleet-skeleton--title" />
        <span class="fleet-skeleton fleet-skeleton--line" />
        <span class="fleet-skeleton fleet-skeleton--line" />
        <span class="fleet-skeleton fleet-skeleton--line fleet-skeleton--short" />
      </div>
    </section>

    <section v-else class="fleet-grid">
      <RunNodeCard
        v-for="(r, i) in roles"
        :key="r.role_id"
        :title="r.label || r.role_id"
        kind="fleet"
        status="idle"
        :subtitle="r.model"
        :detail="r.system_prompt"
        :meta="t('fleet.roleMeta', { provider: r.provider, reasoning: r.reasoning, concurrency: r.max_concurrency })"
        :index="i"
        @activate="task = t('fleet.activatePrompt', { role: r.label || r.role_id }); route()"
      />
      <RunNodeCard
        v-for="(cap, i) in capabilityNodes"
        :key="cap.id"
        :title="cap.title"
        :kind="cap.kind"
        :status="cap.status"
        :subtitle="cap.subtitle"
        :detail="cap.detail"
        :meta="cap.meta"
        :index="roles.length + i"
      />
    </section>

    <section class="fleet-route">
      <h2 class="fleet-section-title">{{ t('fleet.routeTitle') }}</h2>
      <div class="fleet-route__form">
        <input
          v-model="task"
          class="fleet-input"
          :placeholder="t('fleet.routePlaceholder')"
          @keydown.enter="route"
        />
        <button class="btn btn--primary" :disabled="!task.trim() || routing" @click="route">
          <Icon name="sparkles" :size="16" /><span>{{ routing ? t('fleet.routing') : t('fleet.recommend') }}</span>
        </button>
        <button class="btn btn--ghost" type="button" :disabled="!task.trim() || routing" @click="previewRouterDecision">
          router.decision
        </button>
      </div>
      <div v-if="recommendation" class="fleet-recommendation">
        <Icon name="check" :size="16" />
        <span>{{ t('fleet.recommended', { role: recommendation.label || recommendation.role_id }) }}</span>
        <span class="fleet-recommendation__model">{{ recommendation.model }}</span>
        <span class="fleet-recommendation__source">{{ recommendation.source }}</span>
      </div>
      <div v-if="routerDecision" class="fleet-recommendation">
        <Icon name="mode" :size="16" />
        <span>router.decision: {{ routerDecision }}</span>
      </div>
    </section>
  </div>
</template>

<script setup lang="ts">
import { ref, onMounted, onUnmounted, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import RunNodeCard from '@/components/fleet/RunNodeCard.vue'
import type { RunNodeKind, RunNodeStatus } from '@/components/fleet/runNodeTypes'
import { useRpcStore } from '@/stores/rpc'

const rpc = useRpcStore()
const { t } = useI18n()

interface Role {
  role_id: string; label: string; kind: string; provider: string; model: string;
  reasoning: string; max_concurrency: number; system_prompt: string;
}

const roles = ref<Role[]>([])
const task = ref('')
const routing = ref(false)
const recommendation = ref<(Role & { source: string }) | null>(null)
const routerDecision = ref('')

/** `router.decision`：融合路由的确定性预演（此前只有后端与测试，舰队页零入口）。 */
async function previewRouterDecision() {
  const query = task.value.trim()
  if (!query || routing.value) return
  routing.value = true
  routerDecision.value = ''
  try {
    const res = await rpc.call<Record<string, unknown>>('router.decision', { query })
    const form = res.form ?? res.mode ?? res.decision ?? res
    routerDecision.value = typeof form === 'string' ? form : JSON.stringify(form).slice(0, 180)
  } catch (e) {
    routerDecision.value = `失败：${e instanceof Error ? e.message : String(e)}`
  } finally { routing.value = false }
}
const error = ref('')
const loading = ref(false)
let loadedOnce = false

interface CapabilityNode {
  id: string
  title: string
  kind: RunNodeKind
  status: RunNodeStatus
  subtitle: string
  detail: string
  meta: string
}

/**
 * 能力星座：状态**一律来自实测 RPC**，探测不到就如实说「未探测 / 探测失败」。
 *
 * 此前这里是 4 条硬编码常量，状态写着 `running`/`ok`，meta 写着
 * `memory.graph · warm`、`tools.runtime · 12 adapters` —— 这些运行时状态从未被测量过，
 * 界面上却呈现成「活的」。改为实测后，每一格的 subtitle 都是可核对的事实。
 */
const capabilityNodes = ref<CapabilityNode[]>([
  {
    id: 'mem',
    title: t('fleet.cap.memory.title'),
    kind: 'memory',
    status: 'idle',
    subtitle: t('fleet.probing'),
    detail: t('fleet.cap.memory.detail'),
    meta: 'memory.layers.status',
  },
  {
    id: 'retr',
    title: t('fleet.cap.retrieval.title'),
    kind: 'retrieval',
    status: 'idle',
    subtitle: t('fleet.cap.retrieval.detail'),
    detail: t('fleet.cap.retrieval.detail'),
    meta: t('fleet.cap.retrieval.meta'),
  },
  {
    id: 'kb',
    title: t('fleet.cap.knowledge.title'),
    kind: 'knowledge',
    status: 'idle',
    subtitle: t('fleet.probing'),
    detail: t('fleet.cap.knowledge.detail'),
    meta: 'kb.status',
  },
  {
    id: 'tools',
    title: t('fleet.cap.tools.title'),
    kind: 'tool',
    status: 'idle',
    subtitle: t('fleet.probing'),
    detail: t('fleet.cap.tools.detail'),
    meta: 'tools.catalog',
  },
])

function errText(e: unknown): string {
  return e instanceof Error ? e.message : String(e)
}

function patchCapability(id: string, patch: Partial<CapabilityNode>) {
  const node = capabilityNodes.value.find((n) => n.id === id)
  if (node) Object.assign(node, patch)
}

/**
 * 逐格实测能力状态。三个探测互相独立：任一失败只影响它自己那一格，
 * 绝不因此把别的格子也标成健康（「探测不到」≈ 未知，不是「正常」）。
 */
async function probeCapabilities() {
  try {
    const res = await rpc.call<{ layers?: Array<{ reachable?: boolean }> }>(
      'memory.layers.status',
      {},
    )
    const layers = res.layers || []
    const reachable = layers.filter((l) => l.reachable === true).length
    patchCapability('mem', {
      status: layers.length > 0 && reachable === layers.length ? 'ok' : 'warn',
      subtitle: t('fleet.cap.memory.probed', { layers: layers.length, reachable }),
      meta: t('fleet.metaProbed', { method: 'memory.layers.status' }),
    })
  } catch (e) {
    patchCapability('mem', {
      status: 'warn',
      subtitle: t('fleet.probeFailed', { error: errText(e) }),
      meta: t('fleet.metaUnprobed', { method: 'memory.layers.status' }),
    })
  }

  try {
    const res = await rpc.call<{ documents?: number; chunks?: number; engine?: string }>(
      'kb.status',
      {},
    )
    const docs = Number(res.documents || 0)
    patchCapability('kb', {
      status: docs > 0 ? 'ok' : 'idle',
      subtitle: res.engine
        ? t('fleet.cap.knowledge.probedWithEngine', {
          documents: docs, chunks: Number(res.chunks || 0), engine: res.engine,
        })
        : t('fleet.cap.knowledge.probed', { documents: docs, chunks: Number(res.chunks || 0) }),
      meta: t('fleet.metaProbed', { method: 'kb.status' }),
    })
  } catch (e) {
    patchCapability('kb', {
      status: 'warn',
      subtitle: t('fleet.probeFailed', { error: errText(e) }),
      meta: t('fleet.metaUnprobed', { method: 'kb.status' }),
    })
  }

  try {
    const res = await rpc.call<{ items?: Array<{ enabled?: boolean }> }>('tools.catalog', {})
    const items = res.items || []
    const enabled = items.filter((t) => t.enabled !== false).length
    const disabled = items.length - enabled
    patchCapability('tools', {
      status: enabled > 0 ? 'ok' : 'warn',
      subtitle: disabled > 0
        ? t('fleet.cap.tools.probed', { enabled }) + t('fleet.cap.tools.disabled', { disabled })
        : t('fleet.cap.tools.probed', { enabled }),
      meta: t('fleet.metaProbed', { method: 'tools.catalog' }),
    })
  } catch (e) {
    patchCapability('tools', {
      status: 'warn',
      subtitle: t('fleet.probeFailed', { error: errText(e) }),
      meta: t('fleet.metaUnprobed', { method: 'tools.catalog' }),
    })
  }
}

async function loadFleet() {
  error.value = ''
  loading.value = true
  try {
    if (!rpc.isConnected) await rpc.waitForConnection(10_000)
    const res = await rpc.call<{ roles: Role[] }>('fleet.list')
    roles.value = res.roles || []
    loadedOnce = true
  } catch (e) {
    error.value = t('fleet.loadFailed', { error: errText(e) })
  } finally {
    loading.value = false
  }
  // 能力格子的实测与角色列表无关，各自独立刷新（角色列表失败也照样探测）。
  await probeCapabilities()
}

watch(
  () => rpc.state,
  (s) => {
    if (s === 'connected' && !loadedOnce && !loading.value) void loadFleet()
  },
)

async function route() {
  if (!task.value.trim()) return
  routing.value = true
  try {
    const res = await rpc.call<Role & { source: string; error?: string }>('fleet.route', { task: task.value.trim() })
    if (res.error) { error.value = res.error } else { recommendation.value = res; error.value = '' }
  } catch (e) {
    error.value = t('fleet.routeFailed', { error: e instanceof Error ? e.message : String(e) })
  } finally {
    routing.value = false
  }
}

// P3 打通：模型/路由变更与编排 agent 事件 → 舰队角色清单被动刷新，
// 与对话编排 / 专家中心共享同一运行态（任一界面启动编排，舰队页即时可见）。
const rpcUnsubs: Array<() => void> = []
rpcUnsubs.push(
  rpc.on('models.changed', () => void loadFleet()),
  rpc.on('agent.started', () => void loadFleet()),
  rpc.on('agent.stopped', () => void loadFleet()),
)

onMounted(loadFleet)
onUnmounted(() => {
  for (const unsub of rpcUnsubs) unsub()
  rpcUnsubs.length = 0
})
</script>

<style scoped>
.fleet-stage {
  padding: 24px 28px;
  max-width: 1280px;
  margin: 0 auto;
}

.fleet-kicker {
  margin: 0 0 var(--sp-1);
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  letter-spacing: 0.22em;
  text-transform: uppercase;
  color: var(--accent);
}

.fleet-hero {
  position: relative;
  height: 120px;
  margin-top: calc(var(--sp-2) * -1);
  border-radius: var(--radius-panel);
  overflow: hidden;
  background:
    radial-gradient(ellipse 60% 80% at 50% 50%, color-mix(in srgb, var(--accent) 14%, transparent), transparent 70%),
    var(--bg-surface);
  border: 1px solid var(--hairline);
}

.fleet-hero__orbit {
  position: absolute;
  inset: 18%;
  border-radius: var(--radius-full);
  border: 1px solid color-mix(in srgb, var(--text) 10%, transparent);
  animation: fleetSpin calc(var(--dur-pulse) * 4) linear infinite;
}

.fleet-hero__orbit--inner {
  inset: 32%;
  animation-direction: reverse;
  animation-duration: calc(var(--dur-pulse) * 3);
}

.fleet-hero__core {
  position: absolute;
  inset: 0;
  display: grid;
  place-items: center;
  gap: var(--sp-2);
}

.fleet-hero__brand {
  font-family: var(--font-display);
  font-size: var(--fs-xl);
  font-weight: 700;
  letter-spacing: 0.04em;
}

.fleet-hero__pulse {
  width: 8px;
  height: 8px;
  border-radius: var(--radius-full);
  background: var(--accent);
  box-shadow: 0 0 0 6px color-mix(in srgb, var(--accent) 16%, transparent);
  animation: fleetPulse var(--dur-pulse) linear infinite;
}

.fleet-error {
  margin: var(--sp-4) 0;
  padding: var(--sp-3) var(--sp-4);
  background: color-mix(in srgb, var(--danger) 10%, var(--card));
  border: 1px solid color-mix(in srgb, var(--danger) 30%, transparent);
  border-radius: var(--radius-sm);
  color: var(--danger);
  font-size: var(--fs-xs);
}

.fleet-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(260px, 1fr));
  gap: var(--sp-3);
  margin-top: var(--sp-2);
}

.fleet-role-card--skeleton {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  min-height: 148px;
  padding: var(--sp-4);
  background: var(--card);
  border: 1px solid var(--hairline);
  border-radius: var(--radius-card);
}

.fleet-skeleton {
  display: block;
  height: 12px;
  border-radius: var(--radius-sm);
  background: color-mix(in srgb, var(--text) 10%, transparent);
  animation: fleetPulse var(--dur-pulse) linear infinite;
}

.fleet-skeleton--title { width: 45%; height: 14px; }
.fleet-skeleton--line { width: 90%; }
.fleet-skeleton--short { width: 60%; }

.fleet-route {
  margin-top: var(--sp-2);
  background:
    linear-gradient(160deg, color-mix(in srgb, var(--accent) 8%, transparent), transparent 50%),
    var(--card);
  border: 1px solid var(--hairline);
  border-radius: var(--radius-panel);
  padding: var(--sp-4);
}

.fleet-section-title {
  font-size: var(--fs-xs);
  font-weight: 600;
  margin: 0 0 var(--sp-3);
  color: var(--text-dim);
}

.fleet-route__form { display: flex; gap: var(--sp-2); }

.fleet-input {
  flex: 1;
  padding: 9px 12px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-strong);
  background: var(--bg);
  color: var(--text);
  font-size: var(--fs-xs);
  outline: none;
}

.fleet-input:focus { border-color: var(--accent); }

.fleet-recommendation {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  margin-top: var(--sp-3);
  padding: var(--sp-3) var(--sp-4);
  background: color-mix(in srgb, var(--ok) 8%, var(--card));
  border: 1px solid color-mix(in srgb, var(--ok) 25%, transparent);
  border-radius: var(--radius-sm);
  font-size: var(--fs-xs);
  color: var(--ok);
}

.fleet-recommendation__model {
  font-family: var(--font-mono, monospace);
  color: var(--text-muted);
}

.fleet-recommendation__source {
  margin-left: auto;
  font-size: var(--fs-2xs);
  color: var(--text-dim);
}

@keyframes fleetSpin {
  to { transform: rotate(360deg); }
}

@keyframes fleetPulse {
  0%, 100% { opacity: 0.55; }
  50% { opacity: 1; }
}

@media (prefers-reduced-motion: reduce) {
  .fleet-hero__orbit,
  .fleet-hero__pulse,
  .fleet-skeleton {
    animation: none;
  }
}
</style>
