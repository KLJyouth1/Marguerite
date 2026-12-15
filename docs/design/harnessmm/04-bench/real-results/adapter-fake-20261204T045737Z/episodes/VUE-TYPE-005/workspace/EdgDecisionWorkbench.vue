<template>
  <section class="edg-workbench" aria-label="EDG 决策复用工作台">
    <header class="workbench-header">
      <div>
        <p class="eyebrow">HarnessMM / decision reuse</p>
        <h2>{{ asset.name }}</h2>
        <p class="muted">EDG 只替代推理，不替代执行与校验；token 节省始终与质量指标成对出现。</p>
      </div>
      <span class="demo-label">{{ asset.demo ? '演示数据' : '输入轨迹' }}</span>
    </header>

    <div class="cache-bar">
      <div>
        <strong>{{ state.cacheEnabled ? 'EDG 辅助已开启' : '标准 Agent Chat · 无缓存' }}</strong>
        <p class="muted">关闭缓存后不读取候选动作，完整走原生推理、真实执行与验证。</p>
      </div>
      <label class="switch">
        <input
          type="checkbox"
          role="switch"
          :checked="state.cacheEnabled"
          :disabled="busy"
          :aria-checked="state.cacheEnabled"
          aria-label="启用 EDG 缓存辅助"
          @change="onCacheToggle"
        >
        <span aria-hidden="true"></span>
      </label>
    </div>

    <section v-if="!state.cacheEnabled" class="standardAgentChat card" aria-label="标准 Agent Chat">
      <div class="card-heading">
        <div><p class="eyebrow">Standard fallback</p><h3>标准 Agent Chat</h3></div>
        <span class="status neutral">无 EDG 缓存</span>
      </div>
      <div class="standard-messages" aria-live="polite">
        <p v-if="standardMessages.length === 0" class="empty-state">当前没有宿主消息。发送后由现有 Chat 管线处理，本组件不伪造助手回复。</p>
        <div v-for="message in standardMessages" :key="message.id" class="standard-message" :class="message.role">
          <small>{{ message.role === 'user' ? '你' : '助手' }}</small>{{ message.content }}
        </div>
      </div>
      <form class="standard-composer" @submit.prevent="sendStandardMessage">
        <label>
          <span class="sr-only">发送标准 Agent 消息</span>
          <input v-model="state.standardDraft" type="text" :disabled="busy" placeholder="输入消息，走标准 Agent 路径…">
        </label>
        <button class="button primary" type="submit" :disabled="busy || !state.standardDraft.trim()">发送</button>
      </form>
      <p v-if="state.notice" class="notice" role="status">{{ state.notice }}</p>
    </section>

    <template v-else>
      <nav class="layer-tabs" role="tablist" aria-label="EDG 三层视图">
        <button
          v-for="layer in layers"
          :key="layer.id"
          type="button"
          role="tab"
          :data-layer="layer.id"
          :aria-selected="state.layer === layer.id"
          :aria-controls="`panel-${layer.id}`"
          :tabindex="state.layer === layer.id ? 0 : -1"
          @click="switchLayer(layer.id)"
          @keydown.left.prevent="stepLayer(-1)"
          @keydown.right.prevent="stepLayer(1)"
        >{{ layer.label }}</button>
      </nav>

      <section v-if="state.layer === 'delivery'" id="panel-delivery" class="layer-panel" role="tabpanel">
        <div class="quality-summary" aria-label="质量配对摘要">
          <div class="quality-lead"><strong>只有质量配对命中才计收益</strong><span>{{ quality.note }}</span></div>
          <div><strong>{{ quality.qualityPairedHitCount }} / {{ quality.observedHitCount }}</strong><span>质量配对 / 已观察命中</span></div>
          <div><strong>{{ formatNullable(quality.netTokenSavedEst, 'tokens') }}</strong><span>净 token · 估算</span></div>
          <div><strong>{{ quality.pairedStepCount }} / {{ trace.length }}</strong><span>质量配对步数</span></div>
        </div>

        <section class="card">
          <div class="card-heading"><div><p class="eyebrow">Deliverables</p><h3>交付下载卡片</h3></div><span class="status neutral">宿主执行下载</span></div>
          <div class="delivery-grid">
            <article v-for="card in deliverables" :key="card.id" class="delivery-card">
              <span class="status" :class="card.quality === 'passed' ? 'passed' : 'failed'">{{ card.quality === 'passed' ? '质量配对通过' : '质量门未通过' }}</span>
              <h4>{{ card.name }}</h4>
              <p class="muted">{{ card.summary }}</p>
              <dl class="compact-facts">
                <div><dt>执行</dt><dd>{{ card.execution.completed ? '已完成' : '未完成' }}</dd></div>
                <div><dt>Mandatory</dt><dd>{{ card.mandatorySteps.completed }}/{{ card.mandatorySteps.total }}</dd></div>
                <div><dt>Verification</dt><dd>{{ card.verificationSteps.passed }}/{{ card.verificationSteps.total }}</dd></div>
                <div><dt>大小</dt><dd>{{ card.bytes }} bytes</dd></div>
              </dl>
              <button class="button" :class="{ primary: card.quality === 'passed' }" type="button" :disabled="busy || card.quality !== 'passed'" @click="downloadCard(card)">
                {{ card.quality === 'passed' ? '下载交付' : '不可交付' }}
              </button>
            </article>
          </div>
        </section>

        <section class="card">
          <div class="card-heading"><div><p class="eyebrow">Thread markers</p><h3>线程命中率标记</h3></div><span class="muted">同时显示质量配对</span></div>
          <div class="thread-list">
            <div v-for="thread in threads" :key="thread.id" class="thread-row">
              <div><strong>{{ thread.title }}</strong><small>命中 {{ thread.hitCount }}/{{ thread.lookupCount }} · 质量配对 {{ thread.qualityPairedHitCount }} · 配对步骤 {{ thread.qualityPairedStepCount }}/{{ thread.totalStepCount }}</small></div>
              <div class="hit-track" role="meter" aria-valuemin="0" aria-valuemax="100" :aria-valuenow="hitRatePercent(thread)" :aria-label="`${thread.title}命中率`"><span :style="{ width: `${hitRatePercent(thread)}%` }"></span></div>
              <strong class="hit-value">{{ formatHitRate(thread) }}<small>样本少，仅描述</small></strong>
            </div>
          </div>
        </section>
      </section>

      <section v-else-if="state.layer === 'trace'" id="panel-trace" class="layer-panel" role="tabpanel">
        <div class="card trace-wrap">
          <div class="card-heading"><div><p class="eyebrow">Execution trace</p><h3>执行 Trace</h3></div><span class="status neutral">执行与校验独立呈现</span></div>
          <table class="trace-table">
            <thead><tr><th>步骤 / 回执</th><th>决策</th><th>推理 token</th><th>真实执行</th><th>Mandatory</th><th>Verification</th><th>质量配对</th><th>校验耗时</th></tr></thead>
            <tbody>
              <tr v-for="step in trace" :key="step.stepId">
                <td><strong>{{ step.actionName }}</strong><code :title="step.receiptHash">{{ shortHash(step.receiptHash) }}</code></td>
                <td>{{ decisionLabel(step.decision) }}</td>
                <td><code>{{ step.nativeModelTokens }} → {{ step.cachedModelTokens ?? '未观察' }}</code></td>
                <td>{{ executionLabel(step.cacheQuality) }}</td>
                <td>{{ step.cacheQuality ? `${step.cacheQuality.mandatorySteps.completed}/${step.cacheQuality.mandatorySteps.total}` : '—' }}</td>
                <td>{{ step.cacheQuality ? `${step.cacheQuality.verificationSteps.passed}/${step.cacheQuality.verificationSteps.total}` : '—' }}</td>
                <td :class="step.qualityPaired ? 'quality-pass' : 'quality-fail'">{{ step.qualityPaired ? '通过，计收益' : '不配对，不计收益' }}<small>{{ resultLabel(step) }}</small></td>
                <td>{{ step.validationMs }} ms</td>
              </tr>
            </tbody>
          </table>
          <p v-if="trace.length === 0" class="empty-state">没有可展示的 Trace；不伪造命中或 token 数字。</p>
        </div>
      </section>

      <section v-else id="panel-dag" class="layer-panel" role="tabpanel">
        <div class="dag-layout">
          <div class="card">
            <div class="card-heading"><div><p class="eyebrow">Causal graph</p><h3>EDG DAG</h3></div><button class="button quiet" type="button" @click="selectEntryNode">定位入口</button></div>
            <div class="dag-scroll">
              <svg class="dag" viewBox="0 0 960 440" role="group" aria-label="可执行决策图，节点选择后可查看守卫">
                <defs><marker :id="dagMarkerId" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse"><path d="M0 0 10 5 0 10Z" fill="currentColor" /></marker></defs>
                <path v-for="edge in dagEdges" :key="edge.id" class="dag-edge" :class="{ related: edge.from === state.selectedNodeId || edge.to === state.selectedNodeId }" :d="edgePath(edge)" :marker-end="`url(#${dagMarkerId})`" />
                <g
                  v-for="node in asset.nodes"
                  :key="node.id"
                  class="dag-node"
                  :class="[`node-${node.status}`, { selected: node.id === state.selectedNodeId }]"
                  :transform="`translate(${node.x}, ${node.y})`"
                  role="button"
                  tabindex="0"
                  :aria-label="`${node.label}，${node.status}，依赖 ${node.dependsOn.join('、') || '无'}`"
                  @click="state.selectedNodeId = node.id"
                  @keydown.enter.prevent="state.selectedNodeId = node.id"
                  @keydown.space.prevent="state.selectedNodeId = node.id"
                >
                  <rect width="156" height="84" rx="9" />
                  <text x="14" y="21" class="node-status">{{ nodeStatusLabel(node.status) }}</text>
                  <text x="14" y="47" class="node-label">{{ node.label }}</text>
                  <text x="14" y="69" class="node-tool">{{ node.tool }}</text>
                </g>
              </svg>
            </div>
          </div>

          <aside v-if="selectedNode" class="card node-inspector" aria-live="polite">
            <p class="eyebrow">Node inspector</p><h3>{{ selectedNode.label }}</h3>
            <span class="status" :class="selectedNode.status === 'verified' ? 'passed' : 'failed'">{{ nodeStatusLabel(selectedNode.status) }}</span>
            <dl class="node-facts">
              <div><dt>动作</dt><dd>{{ selectedNode.action }}</dd></div>
              <div><dt>工具</dt><dd><code>{{ selectedNode.tool }}</code></dd></div>
              <div><dt>前置依赖</dt><dd>{{ selectedNode.dependsOn.join(' → ') || '无（入口）' }}</dd></div>
              <div><dt>参数哈希</dt><dd><code>{{ selectedNode.paramsSchemaHash }}</code></dd></div>
              <div><dt>节点守卫</dt><dd><ul><li v-for="guard in selectedNode.guards" :key="guard">{{ guard }}</li></ul></dd></div>
              <div><dt>失败兜底</dt><dd>{{ selectedNode.fallback }}</dd></div>
            </dl>
            <pre>{{ formatSchema(selectedNode.paramsSchema) }}</pre>
          </aside>
        </div>

        <section class="card risk-card">
          <div><p class="eyebrow">High-risk gate</p><h3>高危工具强制二次确认</h3><p class="muted">确认不授予真实权限；宿主仍须审批具体工具、参数和副作用。</p></div>
          <button v-if="asset.highRiskTools.length" class="button danger" type="button" :disabled="busy || state.highRiskConfirmed" @click="openHighRiskConfirm('reuse')">
            {{ state.highRiskConfirmed ? '已完成 mock 二次确认' : `审查 ${asset.highRiskTools.length} 项高危工具` }}
          </button>
          <span v-else class="status passed">未声明高危工具</span>
        </section>
      </section>
    </template>

    <div v-if="state.highRiskConfirmOpen" class="modal-backdrop" @click.self="closeHighRiskConfirm">
      <section class="modal" role="dialog" aria-modal="true" aria-labelledby="high-risk-title" @keydown.esc="closeHighRiskConfirm">
        <p class="eyebrow">Mandatory second confirmation</p><h3 id="high-risk-title">高危工具强制二次确认</h3>
        <p>可能涉及：{{ asset.highRiskTools.join('、') || '未列明工具' }}。EDG 只替代推理，不替代执行与校验；任何视图都不能绕过此门。</p>
        <div class="warning">真实宿主必须重新核验工具、参数、环境指纹与权限。此确认只通知宿主继续审批，不直接执行。</div>
        <label class="confirm-row"><input v-model="state.highRiskChecked" type="checkbox">我已核对高危工具、参数与副作用，并请求宿主继续独立审批。</label>
        <div class="modal-actions"><button class="button" type="button" @click="closeHighRiskConfirm">取消</button><button class="button danger" type="button" :disabled="!state.highRiskChecked" @click="confirmHighRisk">二次确认并通知宿主</button></div>
      </section>
    </div>
  </section>
</template>

<script setup lang="ts">
import { computed, reactive, watch } from 'vue'

type WorkbenchLayer = 'delivery' | 'trace' | 'dag'
type VerificationStatus = 'unverified' | 'raced_passed' | 'retired'
type NodeStatus = 'verified' | 'unverified' | 'withdrawn'

interface StepCounter { total: number; completed: number }
interface VerificationCounter { total: number; passed: number }
interface QualityEvidence {
  execution: { attempted: boolean; completed: boolean }
  mandatorySteps: StepCounter
  verificationSteps: VerificationCounter
}

interface EdgNode {
  id: string
  label: string
  tool: string
  action: string
  status: NodeStatus
  dependsOn: string[]
  x: number
  y: number
  paramsSchemaHash: string
  paramsSchema: Record<string, unknown>
  guards: string[]
  fallback: string
}

interface EdgAsset {
  id: string
  name: string
  tags: string[]
  summary: string
  author: string
  visibility: 'personal' | 'organization' | 'public'
  version: string
  depends_on_plugins: Array<{ name: string; version: string }>
  guard_schema: Record<string, unknown>
  success_rate: number | null
  token_saved_est: number | null
  verification_status: VerificationStatus
  source_trace_ref: string | null
  share_link: string | null
  highRiskTools: string[]
  autoReuseEligible: boolean
  demo: boolean
  nodes: EdgNode[]
}

interface TraceStep {
  stepId: string
  receiptHash: string
  actionName: string
  decision: 'hit' | 'miss' | 'blocked'
  nativeModelTokens: number
  cachedModelTokens: number | null
  cacheQuality: QualityEvidence | null
  resultMatch: boolean | null
  qualityPaired: boolean
  validationMs: number
}

interface DeliveryCard {
  id: string
  artifactRef: string
  name: string
  summary: string
  filename: string
  mime: string
  bytes: number
  quality: 'passed' | 'failed'
  execution: { completed: boolean }
  mandatorySteps: StepCounter
  verificationSteps: VerificationCounter
}

interface ThreadHitMarker {
  id: string
  title: string
  lookupCount: number
  hitCount: number
  qualityPairedHitCount: number
  qualityPairedStepCount: number
  totalStepCount: number
}

interface QualityPairSummary {
  observedHitCount: number
  qualityPairedHitCount: number
  pairedStepCount: number
  pairedNativeTokens: number
  pairedCachedTokens: number
  netTokenSavedEst: number | null
  note: string
}

interface StandardChatMessage { id: string; role: 'user' | 'assistant'; content: string }

interface WorkbenchState {
  layer: WorkbenchLayer
  cacheEnabled: boolean
  selectedNodeId: string
  highRiskConfirmOpen: boolean
  highRiskConfirmed: boolean
  highRiskChecked: boolean
  highRiskContext: 'reuse' | 'publish' | null
  standardDraft: string
  notice: string
}

interface Props {
  asset: EdgAsset
  trace: TraceStep[]
  threads: ThreadHitMarker[]
  deliverables: DeliveryCard[]
  quality: QualityPairSummary
  standardMessages?: StandardChatMessage[]
  initialCacheEnabled?: boolean
  initialLayer?: WorkbenchLayer
  busy?: boolean
}

const props = withDefaults(defineProps<Props>(), {
  standardMessages: () => [],
  initialCacheEnabled: false,
  initialLayer: 'delivery',
  busy: false,
})

const emit = defineEmits<{
  (event: 'cache-update', enabled: boolean): void
  (event: 'layer-change', layer: WorkbenchLayer): void
  (event: 'download', card: DeliveryCard): void
  (event: 'high-risk-confirm', payload: { assetId: string; context: 'reuse' | 'publish' }): void
  (event: 'retry-native', payload: { assetId: string; text: string }): void
}>()

const layers: Array<{ id: WorkbenchLayer; label: string }> = [
  { id: 'delivery', label: '简洁交付' },
  { id: 'trace', label: '执行 Trace' },
  { id: 'dag', label: 'EDG DAG' },
]

const state = reactive<WorkbenchState>({
  layer: props.initialLayer,
  cacheEnabled: props.initialCacheEnabled,
  selectedNodeId: props.asset.nodes[0]?.id ?? '',
  highRiskConfirmOpen: false,
  highRiskConfirmed: false,
  highRiskChecked: false,
  highRiskContext: null,
  standardDraft: '',
  notice: '',
})

const selectedNode = computed(() => props.asset.nodes.find((node) => node.id === state.selectedNodeId) ?? null)
const dagEdges = computed(() => props.asset.nodes.flatMap((node) => node.dependsOn.map((from) => ({ id: `${from}->${node.id}`, from, to: node.id }))))
const dagMarkerId = computed(() => `edg-arrow-${props.asset.id.replace(/[^A-Za-z0-9_-]/g, '-')}`)

watch(() => props.asset.id, () => {
  state.selectedNodeId = props.asset.nodes[0]?.id ?? ''
  state.highRiskConfirmed = false
  state.highRiskConfirmOpen = false
  state.highRiskChecked = false
  state.highRiskContext = null
  state.notice = ''
})

function setCacheEnabled(enabled: boolean) {
  state.cacheEnabled = enabled
  state.notice = ''
  emit('cache-update', enabled)
}

function onCacheToggle(event: Event) {
  setCacheEnabled((event.target as HTMLInputElement).checked)
}

function switchLayer(layer: WorkbenchLayer) {
  state.layer = layer
  emit('layer-change', layer)
}

function stepLayer(direction: number) {
  const current = layers.findIndex((layer) => layer.id === state.layer)
  const next = layers[(current + direction + layers.length) % layers.length]
  switchLayer(next.id)
}

function selectEntryNode() {
  state.selectedNodeId = props.asset.nodes[0]?.id ?? ''
}

function downloadCard(card: DeliveryCard) {
  if (card.quality !== 'passed') return
  emit('download', card)
}

function sendStandardMessage() {
  const text = state.standardDraft.trim()
  if (!text) return
  emit('retry-native', { assetId: props.asset.id, text })
  state.standardDraft = ''
  state.notice = '已通知现有 Chat 管线走标准路径；等待宿主消息，不伪造回复。'
}

function openHighRiskConfirm(context: 'reuse' | 'publish') {
  state.highRiskChecked = false
  state.highRiskContext = context
  state.highRiskConfirmOpen = true
}

function closeHighRiskConfirm() {
  state.highRiskConfirmOpen = false
  state.highRiskChecked = false
  state.highRiskContext = null
}

function confirmHighRisk() {
  if (!state.highRiskChecked || !state.highRiskContext) return
  const context = state.highRiskContext
  emit('high-risk-confirm', { assetId: props.asset.id, context })
  state.highRiskConfirmed = true
  closeHighRiskConfirm()
  state.notice = '已通知宿主进行二次审批；本组件未执行高危工具。'
}

function hitRatePercent(thread: ThreadHitMarker): number {
  return thread.lookupCount === 0 ? 0 : (thread.hitCount / thread.lookupCount) * 100
}

function formatHitRate(thread: ThreadHitMarker): string {
  return thread.lookupCount === 0 ? '暂无命中率' : `${hitRatePercent(thread).toFixed(1)}%`
}

function formatNullable(value: number | null, unit: string): string {
  return value === null ? '未计算' : `${new Intl.NumberFormat('zh-CN').format(value)} ${unit}`
}

function shortHash(hash: string): string {
  return `${hash.slice(0, 19)}…`
}

function decisionLabel(decision: TraceStep['decision']): string {
  return { hit: '精确命中', miss: '未命中', blocked: '高危拦截' }[decision]
}

function executionLabel(quality: QualityEvidence | null): string {
  if (!quality) return '未观察'
  return quality.execution.completed ? '已完成' : '未完成'
}

function resultLabel(step: TraceStep): string {
  if (step.cachedModelTokens === null) return '无缓存观察'
  return step.resultMatch ? '结果一致' : '结果不一致或缺失'
}

function nodeStatusLabel(status: NodeStatus): string {
  return { verified: '已验证', unverified: '未校验', withdrawn: '已下架' }[status]
}

function edgePath(edge: { from: string; to: string }): string {
  const from = props.asset.nodes.find((node) => node.id === edge.from)
  const to = props.asset.nodes.find((node) => node.id === edge.to)
  if (!from || !to) return ''
  const startX = from.x + 156
  const startY = from.y + 42
  const endX = to.x - 8
  const endY = to.y + 42
  const bend = Math.max(48, (endX - startX) / 2)
  return `M ${startX} ${startY} C ${startX + bend} ${startY}, ${endX - bend} ${endY}, ${endX} ${endY}`
}

function formatSchema(schema: Record<string, unknown>): string {
  return JSON.stringify(schema, null, 2)
}
</script>

<style scoped>
.edg-workbench {
  --edg-bg: var(--color-background, #f4f3ee);
  --edg-surface: var(--color-surface, #fffefa);
  --edg-text: var(--color-text, #17231f);
  --edg-muted: var(--color-text-secondary, #64716b);
  --edg-line: var(--color-border, #d9ded8);
  --edg-accent: var(--color-primary, #116b55);
  --edg-accent-soft: var(--color-primary-soft, #dcece4);
  --edg-warning: var(--color-warning, #a45a12);
  --edg-danger: var(--color-danger, #b44436);
  /* 仅控制原型状态反馈，不是性能或业务超时可配置指标。 */
  --edg-motion-fast: 160ms;
  color: var(--edg-text);
  font-family: var(--font-body, "Segoe UI Variable", "Microsoft YaHei", sans-serif);
  line-height: 1.55;
}
* { box-sizing: border-box; }
button, input { font: inherit; }
button { cursor: pointer; }
button:disabled { cursor: not-allowed; opacity: .48; }
.card { padding: 20px; background: var(--edg-surface); border: 1px solid var(--edg-line); border-radius: 10px; }
.card + .card, .layer-panel > .card + .card { margin-top: 16px; }
.workbench-header, .cache-bar, .card-heading, .risk-card { display: flex; align-items: flex-start; justify-content: space-between; gap: 16px; }
.workbench-header h2 { margin: 0; font-family: var(--font-display, "Noto Serif CJK SC", "Songti SC", serif); font-size: 28px; }
h3, h4, p { margin-top: 0; }
h3 { margin-bottom: 6px; }
h4 { margin: 12px 0 6px; }
.eyebrow { margin-bottom: 5px; color: var(--edg-accent); font-family: var(--font-mono, monospace); font-size: 10px; font-weight: 700; letter-spacing: .1em; text-transform: uppercase; }
.muted, small { color: var(--edg-muted); }
.muted { margin-bottom: 0; font-size: 12px; }
.demo-label, .status { display: inline-flex; align-items: center; width: fit-content; padding: 3px 8px; border: 1px solid var(--edg-line); border-radius: 999px; color: var(--edg-muted); font-size: 10px; font-weight: 700; white-space: nowrap; }
.demo-label, .status.failed { color: var(--edg-warning); background: color-mix(in srgb, var(--edg-warning) 12%, var(--edg-surface)); }
.status.passed, .quality-pass { color: var(--edg-accent); }
.status.passed { background: var(--edg-accent-soft); }
.quality-fail { color: var(--edg-danger); }
.cache-bar { align-items: center; margin: 18px 0; padding: 15px 17px; color: var(--edg-surface); background: var(--edg-text); border-radius: 10px; }
.cache-bar .muted { color: color-mix(in srgb, var(--edg-surface) 70%, transparent); margin-top: 4px; }
.switch { position: relative; flex: 0 0 auto; }
.switch input { position: absolute; opacity: 0; }
.switch > span { display: block; width: 46px; height: 26px; background: var(--edg-muted); border-radius: 999px; transition: background var(--edg-motion-fast); }
.switch > span::after { display: block; width: 20px; height: 20px; margin: 3px; content: ""; background: var(--edg-surface); border-radius: 50%; transition: transform var(--edg-motion-fast); }
.switch input:checked + span { background: var(--edg-accent); }
.switch input:checked + span::after { transform: translateX(20px); }
.switch input:focus-visible + span { outline: 3px solid color-mix(in srgb, var(--edg-accent) 40%, transparent); outline-offset: 3px; }
.layer-tabs { display: flex; gap: 4px; margin-bottom: 16px; border-bottom: 1px solid var(--edg-line); }
.layer-tabs button { padding: 10px 15px; color: var(--edg-muted); background: transparent; border: 0; border-bottom: 2px solid transparent; }
.layer-tabs button[aria-selected="true"] { color: var(--edg-accent); border-bottom-color: var(--edg-accent); }
.layer-panel { display: grid; gap: 16px; }
.layer-panel > .card + .card { margin-top: 0; }
.quality-summary { display: grid; grid-template-columns: 1.4fr repeat(3, .65fr); gap: 1px; overflow: hidden; background: var(--edg-line); border: 1px solid var(--edg-line); border-radius: 10px; }
.quality-summary > div { padding: 15px; background: var(--edg-surface); }
.quality-summary strong { display: block; font-family: var(--font-mono, monospace); font-size: 17px; }
.quality-summary span { display: block; margin-top: 4px; color: var(--edg-muted); font-size: 10px; }
.quality-summary .quality-lead { background: var(--edg-accent-soft); }
.quality-summary .quality-lead strong { font-family: inherit; font-size: 13px; }
.delivery-grid { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 12px; }
.delivery-card { display: flex; flex-direction: column; padding: 15px; border: 1px solid var(--edg-line); border-radius: 8px; }
.delivery-card .button { margin-top: auto; }
.compact-facts { display: grid; gap: 5px; margin: 12px 0 16px; font-size: 11px; }
.compact-facts > div { display: flex; justify-content: space-between; gap: 12px; }
.compact-facts dt { color: var(--edg-muted); }
.compact-facts dd { margin: 0; font-family: var(--font-mono, monospace); }
.button { display: inline-flex; align-items: center; justify-content: center; min-height: 38px; padding: 7px 13px; color: var(--edg-text); background: var(--edg-surface); border: 1px solid var(--edg-line); border-radius: 6px; font-weight: 700; }
.button.primary { color: var(--edg-surface); background: var(--edg-accent); border-color: var(--edg-accent); }
.button.danger { color: var(--edg-surface); background: var(--edg-danger); border-color: var(--edg-danger); }
.button.quiet { border-color: transparent; }
.thread-list { display: grid; }
.thread-row { display: grid; grid-template-columns: minmax(150px, 1fr) minmax(120px, 1fr) auto; align-items: center; gap: 14px; padding: 11px 0; border-top: 1px solid var(--edg-line); }
.thread-row:first-child { border-top: 0; }
.thread-row small, .hit-value small, .trace-table small { display: block; margin-top: 3px; }
.hit-track { height: 6px; overflow: hidden; background: var(--edg-line); border-radius: 999px; }
.hit-track > span { display: block; height: 100%; background: var(--edg-accent); }
.hit-value { font-family: var(--font-mono, monospace); text-align: right; }
.trace-wrap { overflow-x: auto; }
.trace-table { width: 100%; min-width: 940px; border-collapse: collapse; font-size: 12px; }
.trace-table th { padding: 10px; color: var(--edg-muted); background: color-mix(in srgb, var(--edg-line) 45%, var(--edg-surface)); font-size: 10px; text-align: left; }
.trace-table td { padding: 12px 10px; border-top: 1px solid var(--edg-line); vertical-align: top; }
.trace-table td code { display: block; margin-top: 4px; font-size: 10px; }
.dag-layout { display: grid; grid-template-columns: minmax(0, 1.7fr) minmax(270px, .8fr); gap: 16px; }
.dag-scroll { overflow-x: auto; }
.dag { display: block; width: 100%; min-width: 740px; height: auto; }
.dag-edge { fill: none; stroke: var(--edg-line); stroke-width: 2; }
.dag-edge.related { stroke: var(--edg-accent); stroke-width: 3; }
.dag-node { cursor: pointer; outline: none; }
.dag-node rect { fill: var(--edg-surface); stroke: var(--edg-muted); stroke-width: 1.5; }
.dag-node.node-verified rect { fill: var(--edg-accent-soft); stroke: var(--edg-accent); }
.dag-node.node-unverified rect { fill: color-mix(in srgb, var(--edg-warning) 13%, var(--edg-surface)); stroke: var(--edg-warning); }
.dag-node.node-withdrawn rect { fill: color-mix(in srgb, var(--edg-danger) 12%, var(--edg-surface)); stroke: var(--edg-danger); }
.dag-node.selected rect, .dag-node:focus-visible rect { stroke: var(--edg-text); stroke-width: 3; }
.dag-node text { fill: var(--edg-text); pointer-events: none; }
.node-status, .node-tool { font-family: var(--font-mono, monospace); font-size: 10px; }
.node-label { font-size: 13px; font-weight: 700; }
.node-inspector pre { max-height: 220px; padding: 12px; overflow: auto; color: var(--edg-surface); background: var(--edg-text); border-radius: 6px; font-size: 10px; white-space: pre-wrap; overflow-wrap: anywhere; }
.node-facts { display: grid; gap: 12px; }
.node-facts div { display: grid; grid-template-columns: 74px minmax(0, 1fr); gap: 10px; }
.node-facts dt { color: var(--edg-muted); }
.node-facts dd { margin: 0; overflow-wrap: anywhere; }
.node-facts ul { margin: 0; padding-left: 18px; }
.risk-card { align-items: center; }
.standard-messages { display: grid; gap: 12px; min-height: 220px; margin: 16px 0; }
.standard-message { max-width: 80%; padding: 11px 14px; border: 1px solid var(--edg-line); border-radius: 9px; }
.standard-message small { display: block; margin-bottom: 4px; }
.standard-message.user { justify-self: end; background: var(--edg-accent-soft); }
.standard-message.assistant { justify-self: start; }
.standard-composer { display: grid; grid-template-columns: 1fr auto; gap: 10px; }
.standard-composer input { width: 100%; min-height: 40px; padding: 8px 11px; color: var(--edg-text); background: var(--edg-surface); border: 1px solid var(--edg-line); border-radius: 6px; }
.empty-state, .notice { padding: 14px; color: var(--edg-muted); background: color-mix(in srgb, var(--edg-line) 35%, var(--edg-surface)); border-radius: 6px; }
.modal-backdrop { position: fixed; inset: 0; z-index: var(--layer-modal); display: grid; place-items: center; padding: 20px; background: rgb(23 35 31 / 56%); }
.modal { width: min(540px, 100%); padding: 24px; color: var(--edg-text); background: var(--edg-surface); border-radius: 14px; box-shadow: 0 20px 60px rgb(23 35 31 / 18%); }
.warning { padding: 12px; color: var(--edg-danger); background: color-mix(in srgb, var(--edg-danger) 10%, var(--edg-surface)); border-left: 3px solid var(--edg-danger); }
.confirm-row { display: flex; gap: 10px; margin-top: 18px; font-weight: 700; }
.modal-actions { display: flex; justify-content: flex-end; gap: 10px; margin-top: 20px; }
.sr-only { position: absolute; width: 1px; height: 1px; padding: 0; overflow: hidden; clip: rect(0, 0, 0, 0); white-space: nowrap; border: 0; }
@media (max-width: 1000px) {
  .quality-summary { grid-template-columns: 1fr 1fr; }
  .quality-summary .quality-lead { grid-column: 1 / -1; }
  .delivery-grid { grid-template-columns: 1fr 1fr; }
  .dag-layout { grid-template-columns: 1fr; }
}
@media (max-width: 620px) {
  .workbench-header, .cache-bar, .card-heading, .risk-card { flex-direction: column; }
  .quality-summary, .delivery-grid { grid-template-columns: 1fr; }
  .quality-summary .quality-lead { grid-column: auto; }
  .thread-row { grid-template-columns: 1fr auto; }
  .thread-row .hit-track { grid-column: 1 / -1; grid-row: 2; }
  .standard-composer { grid-template-columns: 1fr; }
  .layer-tabs { overflow-x: auto; }
}
@media (prefers-reduced-motion: reduce) {
  .switch > span, .switch > span::after { transition: none; }
}
</style>
