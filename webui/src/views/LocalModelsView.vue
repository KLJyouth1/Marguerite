<template>
  <div class="control-stage lm-stage">
    <header class="control-stage__header">
      <div class="control-stage__title-block">
        <h1 class="control-stage__title">{{ t('localModels.title') }}</h1>
        <p class="control-stage__subtitle">{{ t('localModels.subtitle') }}</p>
      </div>
      <div class="control-stage__actions">
        <button class="btn btn--ghost" @click="refreshAll"><Icon name="refresh" :size="16" /><span>{{ t('localModels.refresh') }}</span></button>
      </div>
    </header>

    <section v-if="error" class="lm-error">{{ error }}</section>

    <!-- ── 系统概览 + 成本时段 ── -->
    <div class="lm-system">
      <div class="lm-sys-card">
        <div class="lm-sys-title">💻 {{ t('localModels.sysTitle') }}</div>
        <div v-if="sys" class="lm-sys-rows">
          <div><span>{{ t('localModels.sysOs') }}</span><b>{{ sys.os || '—' }}</b></div>
          <div><span>{{ t('localModels.sysRam') }}</span><b>{{ ramLabel }}</b></div>
          <div><span>{{ t('localModels.sysCores') }}</span><b>{{ sys.cores }}</b></div>
          <div>
            <span>{{ t('localModels.sysGpu') }}</span>
            <b :class="gpuKnown ? 'lm-ok' : 'lm-muted'" :title="gpuTitle">
              {{ gpuLabel }}<span v-if="!gpuKnown" class="lm-gpu-hint"> · {{ gpuHint }}</span>
            </b>
          </div>
          <div><span>{{ t('localModels.sysTier') }}</span><b class="lm-tier" :title="tierRaw" :data-tier="tierRaw">{{ tierLabel }}</b></div>
          <div><span>{{ t('localModels.sysOllama') }}</span><b :class="ollamaStatus.tone === 'on' ? 'lm-ok' : (ollamaStatus.tone === 'warn' ? 'lm-warn' : 'lm-muted')" :title="ollamaStatus.hint">{{ ollamaStatus.label }}</b></div>
        </div>
      </div>
      <div class="lm-sys-card">
        <div class="lm-sys-title">💸 {{ t('localModels.costTitle') }}</div>
        <template v-if="cost">
          <div class="lm-cost-big">≈ ${{ cost.estimated_cost_usd }}</div>
          <div class="lm-cost-rows">
            <div><span>{{ t('localModels.currentPeriod') }}</span><b :class="cost.period === 'off-peak' ? 'lm-ok' : 'lm-warn'">{{ cost.period === 'off-peak' ? t('localModels.offPeak') : t('localModels.peak') }}</b></div>
            <div><span>{{ t('localModels.input') }}</span><b>${{ cost.price_input_per_mtok }}/M</b></div>
            <div><span>{{ t('localModels.output') }}</span><b>${{ cost.price_output_per_mtok }}/M</b></div>
            <div class="lm-cost-advice">{{ cost.advice }}</div>
          </div>
        </template>
        <div v-else class="lm-muted">{{ t('localModels.loading') }}</div>
      </div>
      <div class="lm-sys-card">
        <div class="lm-sys-title">🧭 {{ t('localModels.deployedTitle') }}</div>
        <div v-if="localProfiles.length === 0" class="lm-muted">{{ t('localModels.deployedEmpty') }}</div>
        <div v-for="p in localProfiles" :key="p.id" class="lm-profile">
          <span class="lm-profile__tag">{{ t('localModels.localTag') }}</span>
          <span>{{ p.label }}</span>
          <span class="lm-muted">{{ p.model }}</span>
          <b v-if="p.active" class="lm-ok">{{ t('localModels.currentPrimary') }}</b>
        </div>
        <div class="lm-candidates">
          <div class="lm-candidates__title">{{ t('localModels.routingCandidatesTitle') }}</div>
          <div v-if="candidateStore.ids.length === 0" class="lm-muted">{{ t('localModels.routingCandidatesEmpty') }}</div>
          <div v-else class="lm-candidates__chips">
            <span v-for="id in candidateStore.ids" :key="id" class="lm-candidates__chip" :title="id">{{ id }}</span>
          </div>
        </div>
      </div>
    </div>

    <!-- ── 本机 Ollama 在线模型（live tags，一键加入路由） ── -->
    <section class="lm-section">
      <div class="lm-section__head">
        <h3>🦙 {{ t('localModels.ollamaLiveTitle') }}</h3>
        <button class="btn btn--ghost btn--sm" :disabled="ollamaLoading" :aria-busy="ollamaLoading" @click="loadOllamaLive">
          <Icon name="refresh" :size="14" /><span>{{ t('localModels.refresh') }}</span>
        </button>
      </div>
      <div class="lm-ollama-bar">
        <span
          class="lm-ollama-badge"
          :class="`lm-ollama-badge--${ollamaStatus.tone}`"
        >{{ ollamaStatus.label }}</span>
        <span class="lm-muted">{{ ollamaLive?.base_url || '—' }}</span>
      </div>
      <p v-if="ollamaStatus.hint" class="lm-muted">{{ ollamaStatus.hint }}</p>
      <div v-if="ollamaLoading && !ollamaLive" class="lm-muted">{{ t('localModels.ollamaLiveScanning') }}</div>
      <div v-else-if="ollamaLive && ollamaLive.online && ollamaLive.models.length === 0" class="lm-muted">
        {{ t('localModels.ollamaLiveEmpty') }}
      </div>
      <!-- 探测超时：复用既有 `ollamaLiveOfflineHint`（含 base 参数），不新增 i18n 键 —— 
           新增键要 6 个 locale 齐平且必须做占位符语法编译校验，收益不如复用。 -->
      <p v-else-if="ollamaProbeTimedOut" class="lm-muted">
        {{ t('localModels.ollamaLiveOfflineHint', { base: 'http://localhost:11434' }) }}
      </p>
      <div class="lm-ollama-grid">
        <div v-for="m in ollamaLive?.models ?? []" :key="m.name" class="lm-ollama-card">
          <div class="lm-ollama-name"><b>{{ m.name }}</b></div>
          <div class="lm-ollama-meta lm-muted">
            <span>{{ m.family || '—' }}</span>
            <span>{{ m.parameter_size || '—' }}</span>
            <span>{{ m.quantization || '—' }}</span>
            <span>{{ formatGb(m.size_gb) }}</span>
          </div>
          <div class="lm-ollama-actions">
            <button v-if="activeOllamaModel === m.name" class="btn btn--sm" disabled>
              {{ t('localModels.ollamaLiveActive') }}
            </button>
            <button v-else-if="deployedOllamaModels.has(m.name)" class="btn btn--sm" disabled>
              {{ t('localModels.ollamaLiveAdded') }}
            </button>
            <button
              v-else
              class="btn btn--primary btn--sm"
              :disabled="ollamaDeploying === m.name"
              @click="deployOllama(m)"
            >{{ ollamaDeploying === m.name ? t('localModels.ollamaLiveDeploying') : t('localModels.ollamaLiveAdd') }}</button>
          </div>
        </div>
      </div>
      <p v-if="ollamaMsg" class="lm-ollama-msg">{{ ollamaMsg }}</p>
    </section>

    <!-- ── 智能推荐 ── -->
    <section class="lm-section">
      <div class="lm-section__head">
        <h3>🤖 {{ t('localModels.recommendTitle') }}</h3>
        <label class="lm-intent">
          {{ t('localModels.intentLabel') }}
          <select v-model="intent" @change="runRecommend">
            <option value="general">{{ t('localModels.intentGeneral') }}</option>
            <option value="coding">{{ t('localModels.intentCoding') }}</option>
            <option value="reasoning">{{ t('localModels.intentReasoning') }}</option>
            <option value="chat">{{ t('localModels.intentChat') }}</option>
            <option value="multimodal">{{ t('localModels.intentMultimodal') }}</option>
          </select>
        </label>
      </div>
      <p v-if="recommend?.reason" class="lm-reason">{{ recommend.reason }}</p>
      <div class="lm-picks">
        <div v-for="p in recommend?.picks || []" :key="p.id" class="lm-pick" :class="{ 'is-managed': managedIds.has(p.id) }">
          <div class="lm-pick__name">
            <b>{{ p.label }}</b>
            <span class="lm-pick__intent">{{ p.intent }}</span>
          </div>
          <div class="lm-pick__meta">{{ formatGb(p.size_gb) }} · {{ p.context }} · {{ p.shipped_gate.license }}</div>
          <div class="lm-pick__actions">
            <button class="btn btn--primary btn--sm" @click="download(p.id)">{{ t('localModels.download') }}</button>
            <button class="btn btn--sm" @click="deploy(p.id)">{{ t('localModels.deployToRouter') }}</button>
          </div>
          <div v-if="downloadLabel(p.id)" class="lm-download-progress">{{ downloadLabel(p.id) }}</div>
        </div>
      </div>
    </section>

    <!-- ── 覆盖枚举（M10 / T2）＋ 数字新鲜度（M12） ── -->
    <section v-if="coverageItems.length" class="lm-section">
      <CoverageTable
        :items="coverageItems"
        :title="t('localModels.coverageTitle')"
        source="localModels.status"
        :updated-at="statusLoadedAt"
      />
    </section>

    <!-- ── 目录 ── -->
    <section class="lm-section">
      <div class="lm-section__head">
        <h3>📦 {{ t('localModels.catalogTitle', { count: catalog.length }) }}</h3>
        <button class="btn btn--ghost btn--sm" :disabled="!!gateBusy" :aria-busy="gateBusy ? 'true' : undefined" @click="checkAllGates">{{ t('localModels.checkAllGates') }}</button>
      </div>
      <div class="lm-gate-opts">
        <label><input type="checkbox" v-model="gateWeights" /> {{ t('localModels.gateWeights') }}</label>
        <label><input type="checkbox" v-model="gateRuntime" /> {{ t('localModels.gateRuntime') }}</label>
        <span class="lm-muted">{{ t('localModels.gateHint') }}</span>
      </div>
      <div class="lm-catalog">
        <div v-for="e in catalog" :key="e.id" class="lm-entry" :class="{ 'is-managed': managedIds.has(e.id) }">
          <div class="lm-entry__head">
            <b>{{ e.label }}</b>
            <span class="lm-entry__intent">{{ e.intent }}</span>
          </div>
          <div class="lm-entry__meta">
            <span>{{ e.family }}</span><span>{{ formatGb(e.size_gb) }}</span><span>{{ e.context }}</span>
            <span>{{ t('localModels.minRam', { ram: e.min_ram_gb }) }}</span>
          </div>
          <div class="lm-gate">
            <span v-for="(v, k) in gateBadges(e)" :key="k" :class="v.ok ? 'lm-gate__ok' : 'lm-gate__bad'">{{ v.label }}</span>
          </div>
          <div class="lm-entry__eval">📊 {{ e.shipped_gate.eval }}</div>
          <div class="lm-entry__src lm-muted">Ollama: {{ e.ollama_tag || '—' }} · HF: {{ e.hf_repo }}</div>
          <div class="lm-entry__actions">
            <button class="btn btn--primary btn--sm" @click="download(e.id)">{{ t('localModels.download') }}</button>
            <button class="btn btn--sm" @click="deploy(e.id)">{{ t('localModels.deploy') }}</button>
            <button
              class="btn btn--ghost btn--sm"
              :disabled="gateBusy === e.id"
              @click="checkGate(e.id)"
            >{{ gateBusy === e.id ? t('localModels.gateChecking') : t('localModels.gateCheck') }}</button>
            <button
              v-if="managedIds.has(e.id)"
              class="btn btn--ghost btn--sm"
              @click="toggleStart(e.id)"
            >{{ startedIds.has(e.id) ? t('localModels.stop') : t('localModels.start') }}</button>
            <!-- M7：进程在 ≠ 可用。只有拿到首帧 + 交互回执才显示「可用」（绿）。 -->
            <span
              v-if="startedIds.has(e.id)"
              class="lm-readiness"
              :class="`is-${managedReadiness(e.id)}`"
              :title="t('localModels.readiness.hint')"
              data-testid="local-model-readiness"
            >{{ readinessLabel(managedReadiness(e.id)) }}</span>
            <button v-if="managedIds.has(e.id)" class="btn btn--ghost btn--sm lm-danger" @click="remove(e)">{{ t('localModels.remove') }}</button>
          </div>
          <!-- 下载进度只用 `models.local.status` 里真实解析出的 percent/bytes；没有就只说「下载中」。 -->
          <div
            v-if="downloadLabel(e.id)"
            class="lm-download-progress"
            data-testid="local-model-download-progress"
          >{{ downloadLabel(e.id) }}</div>
          <p v-else-if="downloadError(e.id)" class="lm-download-error" :title="downloadError(e.id)">{{ downloadError(e.id) }}</p>
          <!-- 未校验时必须显式传 null：GateReport 的 prop 是 `GateReport | null`，
               传 undefined 会在每次渲染时刷 Vue 的 prop 类型告警。 -->
          <GateReport :report="gateReports[e.id] ?? null" />
        </div>
      </div>
    </section>

    <!-- ── 训练与微调 ── -->
    <section class="lm-section">
      <div class="lm-section__head">
        <h3>🧪 {{ t('localModels.finetuneTitle') }}</h3>
        <span class="lm-muted">{{ t('localModels.finetuneHint') }}</span>
      </div>
      <div class="lm-finetune">
        <div class="lm-ft-form">
          <label>{{ t('localModels.baseModel') }}
            <select v-model="ftForm.baseId">
              <option value="" disabled>{{ t('localModels.selectBase') }}</option>
              <option v-for="b in baseOptions" :key="b.id" :value="b.id">{{ b.label }}</option>
            </select>
          </label>
          <label>{{ t('localModels.datasetPath') }}
            <input v-model="ftForm.dataset" placeholder="/path/to/dataset.jsonl" />
          </label>
          <label>{{ t('localModels.method') }}
            <select v-model="ftForm.method">
              <option value="lora">LoRA</option>
              <option value="qlora">QLoRA</option>
              <option value="full">Full</option>
            </select>
          </label>
          <label>{{ t('localModels.epochs') }}
            <input v-model.number="ftForm.epochs" type="number" min="1" max="50" />
          </label>
          <label>{{ t('localModels.learningRate') }}
            <input v-model.number="ftForm.lr" type="number" step="0.0001" min="0" />
          </label>
          <button class="btn btn--primary btn--sm" :disabled="ftBusy" @click="startFinetune">{{ t('localModels.startFinetune') }}</button>
        </div>
        <p v-if="ftMsg" class="lm-ft-msg">{{ ftMsg }}</p>
        <div v-if="ftJobs.length === 0" class="lm-muted">{{ t('localModels.noFinetuneJobs') }}</div>
        <div v-for="j in ftJobs" :key="j.id" class="lm-ft-job">
          <span class="lm-ft-job__id">{{ j.id }}</span>
          <span class="lm-muted">{{ j.base_label }} · {{ j.method }} · {{ j.epochs }}ep</span>
          <span :class="j.needs_backend ? 'lm-warn' : (j.status === 'running' ? 'lm-ok' : 'lm-muted')">
            {{ j.needs_backend ? t('localModels.needsBackend') : j.status }}
          </span>
          <span v-if="j.needs_backend" class="lm-muted">{{ t('localModels.needsBackendEnv') }}</span>
          <button
            v-if="['queued', 'running'].includes(j.status)"
            class="btn btn--ghost btn--sm lm-danger"
            @click="cancelFinetune(j.id)"
          >{{ t('localModels.cancel') }}</button>
        </div>
      </div>
    </section>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import CoverageTable, { type CoverageItem } from '@/components/ui/CoverageTable.vue'
import GateReport from '@/components/model/GateReport.vue'
import type { GateReport as GateReportData } from '@/components/model/gateTypes'
import { readinessOf, type Readiness } from '@/utils/readiness'
import { useRpcStore } from '@/stores/rpc'
import { useCandidateModelsStore } from '@/stores/candidateModels'
import { useConfirm } from '@/composables/useConfirm'

const rpc = useRpcStore()
const { t } = useI18n()
const { confirm } = useConfirm()
const candidateStore = useCandidateModelsStore()
let candidateUnsub: (() => void) | null = null

interface ShippedGate { weights: boolean; license: string; eval: string; pricing: string; quantized: boolean; reproducible: boolean }
interface CatalogEntry {
  id: string; label: string; family: string; intent: string
  ollama_tag: string; hf_repo: string; msc_repo: string
  size_gb: number; min_ram_gb: number; context: string
  shipped_gate: ShippedGate
}
interface Recommend { tier: string; max_billions: number; reason: string; picks: CatalogEntry[] }
interface Status { ollama_present: boolean; managed: Managed[]; local_profiles: LocalProfile[] }
/** `models.local.status` 里的进程级真实进度；解析不到时后端返回 null。 */
interface DownloadProgress { percent: number | null; completed_bytes: number | null; total_bytes: number | null; updated_ms: number }
interface Managed {
  id: string; label: string; status: string; deployed: boolean; profile_id: string; started: boolean
  progress?: DownloadProgress | null
  /** 仅上次下载失败时由后端写入的输出尾部。 */
  last_error?: string | null
}
interface LocalProfile { id: string; label: string; model: string; base_url: string; active: boolean }
/** `models.local.system` 的原始返回（Rust 端为 snake_case）。 */
interface HostSpec { os: string; ram_gb: number; cores: number; gpu: boolean; gpu_name: string }

// ── 本机 Ollama 在线模型（models.local.ollama 枚举 live tags）──
interface OllamaLiveModel {
  name: string
  model?: string
  digest?: string
  size_bytes?: number
  size_gb: number
  family?: string
  families?: string[]
  parameter_size?: string
  quantization?: string
  modified_at?: string
}
interface OllamaLiveResult {
  ok: boolean
  online: boolean
  base_url: string
  models: OllamaLiveModel[]
  error?: string
}

const error = ref('')
const catalog = ref<CatalogEntry[]>([])
const recommend = ref<Recommend | null>(null)
const status = ref<Status | null>(null)
const cost = ref<any>(null)
const intent = ref('general')

// ── 训练与微调（Finetune）状态 ──
const ftJobs = ref<any[]>([])
const ftForm = ref({ baseId: '', dataset: '', method: 'lora', epochs: 3, lr: 0.0002 })
const ftBusy = ref(false)
const ftMsg = ref('')
const baseOptions = computed(() => {
  const cats = catalog.value.map(e => ({ id: e.id, label: e.label }))
  const mgd = (status.value?.managed ?? []).map(m => ({ id: m.id, label: m.label }))
  const seen = new Set<string>()
  const out: { id: string; label: string }[] = []
  for (const x of [...cats, ...mgd]) {
    if (!seen.has(x.id)) { seen.add(x.id); out.push(x) }
  }
  return out
})

// 字段名以后端 `models.local.system` 的真实返回为准：Rust 端输出 snake_case
// （ram_gb / gpu_name）。此前这里按 camelCase 读取，取到 undefined，
// 导致内存只剩单位、GPU 只显示「检测到」。
const sys = ref<HostSpec | null>(null)
const managedIds = computed(() => new Set(status.value?.managed?.map(m => m.id) ?? []))
const startedIds = computed(() => new Set(status.value?.managed?.filter(m => m.started).map(m => m.id) ?? []))
const localProfiles = computed(() => status.value?.local_profiles ?? [])
/** M12：状态数据的取数时间。没取到数据前为空——界面说「未知」，不填当前时间。 */
const statusLoadedAt = ref<string>('')

/** M7：`started` 不等于可用；只有拿到首帧 + 交互回执才算 ready。 */
function managedReadiness(id: string): Readiness {
  const entry = status.value?.managed?.find(m => m.id === id) as Record<string, unknown> | undefined
  return readinessOf({
    started: entry ? Boolean(entry.started) : false,
    ready: entry?.ready as boolean | undefined,
    verified: entry?.verified as boolean | undefined,
    firstFrame: (entry?.first_frame ?? entry?.firstFrame) as boolean | undefined,
    interactionOk: (entry?.interaction_ok ?? entry?.interactionOk) as boolean | undefined,
  })
}

function readinessLabel(readiness: Readiness): string {
  return t(`localModels.readiness.${readiness}`)
}

/**
 * M10 + T2：按 intent 类枚举覆盖状态。
 * covered = 该类至少有一个模型在运行；partial = 已安装但没在跑；missing = 目录里没有该类。
 */
const coverageItems = computed<CoverageItem[]>(() => {
  const intents = [...new Set(catalog.value.map(e => e.intent).filter(Boolean))]
  return intents.map((intent) => {
    const entries = catalog.value.filter(e => e.intent === intent)
    const running = entries.filter(e => startedIds.value.has(e.id))
    const installed = entries.filter(e => managedIds.value.has(e.id))
    const status: CoverageItem['status'] =
      running.length > 0 ? 'covered' : installed.length > 0 ? 'partial' : 'missing'
    const detail = running.length > 0
      ? t('localModels.coverageRunning', { running: running.length, total: entries.length })
      : installed.length > 0
        ? t('localModels.coverageInstalled', { installed: installed.length, total: entries.length })
        : t('localModels.coverageNone', { total: entries.length })
    return { id: intent, label: intent, status, detail }
  })
})

/** 内存：无有效数值时显示占位符，绝不输出孤零零的单位。 */
function formatRamGb(v: number | undefined): string {
  return typeof v === 'number' && Number.isFinite(v) && v > 0 ? `${Math.round(v)} GB` : '—'
}
const ramLabel = computed(() => formatRamGb(sys.value?.ram_gb))

const gpuKnown = computed(() => !!sys.value?.gpu && sys.value.gpu_name.trim().length > 0)
const gpuLabel = computed(() => (gpuKnown.value ? sys.value!.gpu_name.trim() : t('localModels.sysGpuNotFound')))
const gpuHint = computed(() => t('localModels.sysGpuNotFoundHint'))
const gpuTitle = computed(() => (gpuKnown.value ? sys.value!.gpu_name.trim() : gpuHint.value))

// 后端 tier 是稳定枚举（edge/laptop/workstation/server），UI 必须本地化展示；
// 原始值保留在 title/data-tier 上，便于排查与自动化断言。
const TIER_KEYS: Record<string, string> = {
  edge: 'tierEdge',
  laptop: 'tierLaptop',
  workstation: 'tierWorkstation',
  server: 'tierServer',
}
const tierRaw = computed(() => recommend.value?.tier || '')
const tierLabel = computed(() => {
  const tier = tierRaw.value
  if (!tier) return '—'
  const key = TIER_KEYS[tier]
  return key ? t(`localModels.${key}`) : t('localModels.tierUnknown', { tier })
})

// ── Ollama live 模型：部署档案按模型名对账，决定按钮是「加入 / 已加入 / 使用中」──
const ollamaLive = ref<OllamaLiveResult | null>(null)
const ollamaLoading = ref(false)
// 探测是否**超时**（不是"没装"、也不是"旧网关没这个方法"）。
// 真机审计 2026-10-29 P2-3：本机未装 Ollama 时页面永远停在「正在扫描…」，
// 因为 RPC 没有超时上限，而网关侧对 11434 的探测也不保证返回。
// 界面宁可给一个**确定的降级结论**，也不要一个无限转圈。
const ollamaProbeTimedOut = ref(false)
/** 探测上限：6s。Ollama 的 /api/tags 是本机回环，正常是毫秒级；
 *  超过 6s 就说明服务没起或端口被防火墙吞了，继续等没有信息增量。 */
const OLLAMA_PROBE_TIMEOUT_MS = 6000
const ollamaDeploying = ref<string | null>(null)
const ollamaMsg = ref('')
const deployedOllamaModels = computed(() => new Set(localProfiles.value.map(p => p.model)))
const activeOllamaModel = computed(() => localProfiles.value.find(p => p.active)?.model ?? '')

// 「是否安装」与「服务是否在跑」来自两个后端事实：
// - `models.local.status.ollama_present`：PATH 上是否存在 ollama(.exe)（安装事实）
// - `models.local.ollama.online`：/api/tags 是否可达（运行事实）
// 二者必须合成同一个状态再渲染，避免同一页一处「已安装」、一处「连不上」。
type OllamaTone = 'on' | 'warn' | 'off'
interface OllamaStatusView { label: string; tone: OllamaTone; hint: string }
const ollamaStatus = computed<OllamaStatusView>(() => {
  const live = ollamaLive.value
  if (!live) {
    // 首次探测尚未返回：不臆测安装/运行状态。
    return { label: t('localModels.loading'), tone: 'off', hint: '' }
  }
  const present = status.value?.ollama_present
  const base = live.base_url || 'http://localhost:11434'
  if (live.online) {
    // 服务可达但 PATH 上找不到命令：如实说明「在跑但没找到可执行文件」。
    return present === false
      ? { label: t('localModels.ollamaRunningNoCli'), tone: 'on', hint: '' }
      : { label: t('localModels.ollamaInstalledRunning'), tone: 'on', hint: '' }
  }
  if (present === undefined) {
    // 安装事实（status）尚未返回：不臆测「未安装」，避免与在线探测结果互相打脸。
    return { label: '—', tone: 'off', hint: '' }
  }
  if (present) {
    // 已安装但端口探测失败：统一为「已安装 · 未运行」并给启动指引。
    return {
      label: t('localModels.ollamaInstalledStopped'),
      tone: 'warn',
      hint: t('localModels.ollamaStartHint', { base }),
    }
  }
  return { label: t('localModels.ollamaNotInstalled'), tone: 'off', hint: t('localModels.ollamaInstallHint') }
})

/** 模型体积：与内存同口径 —— 没有有效数值时显示占位符，不输出「0.00 GB」误导用户。 */
function formatGb(v: number | undefined): string {
  const n = typeof v === 'number' && Number.isFinite(v) ? v : 0
  return n > 0 ? `${n.toFixed(2)} GB` : '—'
}

async function loadOllamaLive() {
  ollamaLoading.value = true
  ollamaProbeTimedOut.value = false
  try {
    const r = await rpc.call<OllamaLiveResult>(
      'models.local.ollama',
      {},
      { timeoutMs: OLLAMA_PROBE_TIMEOUT_MS },
    )
    ollamaLive.value = r
  } catch (e) {
    const message = e instanceof Error ? e.message : String(e)
    // 三种失败要分开：① 探测超时（服务没起/端口被吞）；② 旧网关没注册该方法；
    // ③ 网关本身报错。三种都落到「离线」，但只有 ① 追加"请先启动 Ollama"的指引，
    // 否则会把"方法不存在"误导成"你没装 Ollama"。
    ollamaProbeTimedOut.value = /timeout|timed out|超时/i.test(message)
    // 旧网关可能尚未注册该 RPC：降级为「离线」展示，不向用户抛 RPC 裸错。
    ollamaLive.value = {
      ok: false,
      online: false,
      base_url: '',
      models: [],
      error: message,
    }
  } finally {
    ollamaLoading.value = false
  }
}

async function deployOllama(m: OllamaLiveModel) {
  ollamaDeploying.value = m.name
  ollamaMsg.value = ''
  try {
    const r = await rpc.call<{ ok: boolean; error?: string }>('models.local.ollama.deploy', {
      model: m.name,
      activate: true,
    })
    if (r && r.ok) {
      ollamaMsg.value = t('localModels.ollamaLiveDeployedOk')
      // 部署成功后刷新已部署档案（让新 profile 出现在「Deployed」区）、live 列表
      // 与路由候选真源（config.get candidateModels）。
      await Promise.all([loadStatus(), loadOllamaLive(), candidateStore.refresh()])
    } else {
      ollamaMsg.value = r?.error || t('localModels.ollamaLiveDeployFailed')
    }
  } catch (e) {
    ollamaMsg.value = e instanceof Error ? e.message : String(e)
  } finally {
    ollamaDeploying.value = null
  }
}

// ── shipped gate 实时校验（调用 models.gate.check）──
// 目录徽章只是「模型本身放行属性」；这里按本机宿主事实（权重是否就位、运行时是否支持）
// 实时计算是否真能放行。host 事实是全局开关，对所有目录项一致。
const gateReports = ref<Record<string, GateReportData>>({})
const gateBusy = ref<string | null>(null)
const gateWeights = ref(false)
const gateRuntime = ref(true)

async function checkGate(id: string) {
  gateBusy.value = id
  try {
    const r = await rpc.call<GateReportData>('models.gate.check', {
      id,
      weightsPresent: gateWeights.value,
      runtimeSupports: gateRuntime.value,
    })
    if (r && typeof r.passed === 'boolean') {
      gateReports.value[id] = r
    } else {
      gateReports.value[id] = { model: id, passed: false, blocking: [], findings: [] }
    }
  } catch (e) {
    gateReports.value[id] = {
      model: id,
      passed: false,
      blocking: ['RPC'],
      findings: [
        { element: 'RPC', verdict: 'fail', detail: e instanceof Error ? e.message : String(e) },
      ],
    }
  } finally {
    gateBusy.value = null
  }
}

async function checkAllGates() {
  for (const e of catalog.value) {
    await checkGate(e.id)
  }
}

async function loadSystem(): Promise<boolean> {
  try {
    const s = await rpc.call<HostSpec>('models.local.system', {})
    sys.value = {
      os: s.os ?? '',
      ram_gb: typeof s.ram_gb === 'number' ? s.ram_gb : 0,
      cores: typeof s.cores === 'number' ? s.cores : 0,
      gpu: !!s.gpu,
      gpu_name: typeof s.gpu_name === 'string' ? s.gpu_name.trim() : '',
    }
    return true
  } catch (e) {
    const detail = e instanceof Error ? e.message : String(e)
    sys.value = null
    recommend.value = null
    error.value = `System probe failed: ${detail}`
    return false
  }
}

function gateBadges(e: CatalogEntry): { label: string; ok: boolean }[] {
  const g = e.shipped_gate
  return [
    { label: t('localModels.gateWeightsBadge'), ok: g.weights },
    { label: t('localModels.gateLicenseBadge'), ok: !!g.license },
    { label: t('localModels.gateEvalBadge'), ok: !!g.eval },
    { label: t('localModels.gatePricingBadge'), ok: !!g.pricing },
    { label: t('localModels.gateQuantBadge'), ok: g.quantized },
    { label: t('localModels.gateReproBadge'), ok: g.reproducible },
  ]
}

async function loadCatalog() {
  try {
    const res = await rpc.call<{ items: CatalogEntry[] }>('models.local.catalog', {})
    catalog.value = res.items ?? []
  } catch (e) { error.value = `${t('localModels.loadFailed')}: ${e instanceof Error ? e.message : String(e)}` }
}
async function loadStatus() {
  try {
    status.value = await rpc.call<Status>('models.local.status', {})
    // 下载期间才轮询；没有 downloading 条目就停掉，不空转。
    if (hasActiveDownload()) startDownloadPoll()
    else stopDownloadPoll()
  } catch (e) { error.value = `${t('localModels.loadFailed')}: ${e instanceof Error ? e.message : String(e)}` }
}
async function loadCost() {
  try { cost.value = await rpc.call<any>('usage.cost', {}) } catch (err) {
    // 成本是可选展示项：失败不阻断页面，但留痕以便区分「没有数据」与「取不到」。
    console.warn('[local-models] usage.cost 获取失败，成本区块留空', err)
  }
}
async function runRecommend() {
  const currentSys = sys.value
  if (!currentSys) return
  try {
    recommend.value = await rpc.call<Recommend>('models.local.recommend', {
      intent: intent.value,
      ramGB: currentSys.ram_gb,
      cores: currentSys.cores,
      gpu: currentSys.gpu,
      os: currentSys.os,
    })
  } catch (e) { error.value = `${t('localModels.loadFailed')}: ${e instanceof Error ? e.message : String(e)}` }
}
async function download(id: string) {
  try {
    const result = await rpc.call<{ ok?: boolean; error?: string }>('models.local.download', { id })
    if (result.ok === false) throw new Error(result.error || 'models.local.download failed')
    await loadStatus()
  } catch (e) { error.value = e instanceof Error ? e.message : String(e) }
}

// ── 下载进度轮询（只在存在 downloading 条目时运行）──
const DOWNLOAD_POLL_MS = 1000
let downloadPollTimer: ReturnType<typeof setInterval> | null = null

function hasActiveDownload(): boolean {
  return (status.value?.managed ?? []).some(m => m.status === 'downloading')
}
function stopDownloadPoll(): void {
  if (downloadPollTimer) {
    clearInterval(downloadPollTimer)
    downloadPollTimer = null
  }
}
function startDownloadPoll(): void {
  if (downloadPollTimer) return
  downloadPollTimer = setInterval(() => {
    // 后台标签页不轮询；断线时轮询只会把错误刷到界面上。
    if (document.visibilityState !== 'visible' || !rpc.isConnected) return
    if (!hasActiveDownload()) { stopDownloadPoll(); return }
    void loadStatus()
  }, DOWNLOAD_POLL_MS)
}

function managedOf(id: string): Managed | undefined {
  return status.value?.managed?.find(m => m.id === id)
}
/** 字节数只按后端解析值展示；非数值一律占位符，不四舍五入猜测。 */
function formatBytes(n: number | null | undefined): string {
  if (typeof n !== 'number' || !Number.isFinite(n) || n < 0) return '—'
  if (n < 1024) return `${Math.round(n)} B`
  const units = ['KB', 'MB', 'GB', 'TB']
  let value = n / 1024
  let unit = 0
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024
    unit += 1
  }
  return `${value.toFixed(1)} ${units[unit]}`
}
/** 下载中文案：有真实 percent/bytes 显示进度，否则退回「下载中」。 */
function downloadLabel(id: string): string {
  const m = managedOf(id)
  if (!m || m.status !== 'downloading') return ''
  const p = m.progress
  if (
    p
    && typeof p.percent === 'number'
    && typeof p.completed_bytes === 'number'
    && typeof p.total_bytes === 'number'
  ) {
    return t('localModels.downloadProgress', {
      percent: p.percent,
      done: formatBytes(p.completed_bytes),
      total: formatBytes(p.total_bytes),
    })
  }
  return t('localModels.downloading')
}
function downloadError(id: string): string {
  const m = managedOf(id)
  if (!m || m.status === 'downloading') return ''
  return typeof m.last_error === 'string' ? m.last_error : ''
}
async function deploy(id: string) {
  try {
    const result = await rpc.call<{ ok?: boolean; error?: string }>('models.local.deploy', { id })
    if (result.ok === false) throw new Error(result.error || 'models.local.deploy failed')
    await loadStatus()
    await candidateStore.refresh()
  } catch (e) { error.value = e instanceof Error ? e.message : String(e) }
}
async function toggleStart(id: string) {
  try {
    const m = status.value?.managed?.find(x => x.id === id)
    // 显式方法名（不用字符串拼接）：静态契约扫描必须看得见两个入口。
    const method = m?.started ? 'models.local.stop' : 'models.local.start'
    const result = await rpc.call<{ ok?: boolean; error?: string }>(method, { id })
    if (result.ok === false) throw new Error(result.error || 'models.local start/stop failed')
    await loadStatus()
  } catch (e) { error.value = e instanceof Error ? e.message : String(e) }
}
async function remove(entry: CatalogEntry) {
  const approved = await confirm({
    title: '移除本地模型',
    body: `将删除本地模型「${entry.label}」的台账记录，并同时移除其路由档案（removeProfile: true）。\n若它是当前主力模型，删除后主路由会失去该模型，当前会话可能当场脱路由。此操作不可撤销。`,
    primaryLabel: '删除并移除档案',
  })
  if (!approved) return
  try {
    const result = await rpc.call<{ ok?: boolean; error?: string }>('models.local.remove', { id: entry.id, removeProfile: true })
    if (result.ok === false) throw new Error(result.error || 'models.local.remove failed')
    await loadStatus()
  } catch (e) { error.value = e instanceof Error ? e.message : String(e) }
}

async function loadFinetunes() {
  try {
    const r = await rpc.call<{ jobs: any[] }>('models.local.finetune.list', {})
    ftJobs.value = r.jobs ?? []
  } catch (err) {
    // 微调列表可选：失败时保持空列表，但留痕。
    console.warn('[local-models] models.local.finetune.list 获取失败，微调列表留空', err)
  }
}
async function startFinetune() {
  ftMsg.value = ''
  if (!ftForm.value.baseId || !ftForm.value.dataset) {
    ftMsg.value = t('localModels.missingFields')
    return
  }
  ftBusy.value = true
  try {
    const r = await rpc.call<any>('models.local.finetune', {
      baseId: ftForm.value.baseId,
      dataset: ftForm.value.dataset,
      method: ftForm.value.method,
      epochs: ftForm.value.epochs,
      lr: ftForm.value.lr,
    })
    ftMsg.value = r.note ?? (r.ok ? t('localModels.submitted') : (r.error ?? t('localModels.submitFailed')))
    if (r.needs_backend) ftMsg.value += t('localModels.backendNote')
    await loadFinetunes()
  } catch (e) { ftMsg.value = e instanceof Error ? e.message : String(e) } finally { ftBusy.value = false }
}
async function cancelFinetune(id: string) {
  try {
    const result = await rpc.call<{ ok?: boolean; error?: string }>('models.local.finetune.cancel', { id })
    if (result.ok === false) throw new Error(result.error || 'Finetune cancel result was not confirmed')
    await loadFinetunes()
  } catch (e) { error.value = e instanceof Error ? e.message : String(e) }
}

async function refreshAll() {
  error.value = ''
  try {
    // 冷加载竞态守卫：WS 仍处于 connecting 时先等连接就绪，避免把「未就绪」
    // 当成加载失败，把 `not connected (state: connecting)` 裸串渲染给用户。
    if (!rpc.isConnected) await rpc.waitForConnection(10_000)
    const systemReady = await loadSystem()
    await Promise.all([loadCatalog(), loadStatus(), loadCost(), loadFinetunes(), loadOllamaLive(), candidateStore.refresh()])
    // M12：只有本轮状态真的取回来才更新新鲜度时间。
    if (status.value) statusLoadedAt.value = new Date().toISOString()
    if (systemReady) await runRecommend()
  } catch (e) {
    error.value = `${t('localModels.loadFailed')}: ${e instanceof Error ? e.message : String(e)}`
  }
}

let modelsChangedUnsub: (() => void) | null = null
let modelsChangedTimer: ReturnType<typeof setTimeout> | null = null

// ── Ollama 在线状态的自动核实 ──
//
// 只在页面打开时探一次是不够的：Ollama 很可能**在页面打开之后**才启动（或中途被杀），
// 此时徽标会一直停在「离线」，用户必须手点刷新才知道服务已经好了。
// 这里做两件事：① 页面可见时每 15s 复探一次；② 切回前台立刻复探。
// 后台标签页不探（省 RPC/省电），`ollamaLoading` 期间不叠加请求。
const OLLAMA_PROBE_MS = 15_000
let ollamaProbeTimer: ReturnType<typeof setInterval> | null = null

function stopOllamaProbe(): void {
  if (ollamaProbeTimer) {
    clearInterval(ollamaProbeTimer)
    ollamaProbeTimer = null
  }
}

function startOllamaProbe(): void {
  stopOllamaProbe()
  ollamaProbeTimer = setInterval(() => {
    if (document.visibilityState !== 'visible') return
    if (!rpc.isConnected || ollamaLoading.value) return
    void loadOllamaLive()
  }, OLLAMA_PROBE_MS)
}

function onOllamaVisibility(): void {
  if (document.visibilityState === 'visible') {
    // 与轮询同口径：未连上时探测只会拿到「连不上」，会把在线状态误刷成离线。
    if (rpc.isConnected) void loadOllamaLive()
    if (hasActiveDownload()) void loadStatus()
    startOllamaProbe()
  } else {
    stopOllamaProbe()
    stopDownloadPoll()
  }
}

onMounted(() => {
  candidateUnsub = candidateStore.subscribe()
  // P3 打通：其他页面/CLI 的模型变更（档案激活、路由保存、部署）统一广播
  // models.changed → 本中心防抖被动刷新（不整页重载）。自身部署动作返回后
  // 已主动 refreshAll，这里只处理外部来源，防抖避免连发事件重复全量加载。
  modelsChangedUnsub = rpc.on('models.changed', () => {
    if (modelsChangedTimer) clearTimeout(modelsChangedTimer)
    modelsChangedTimer = setTimeout(() => {
      modelsChangedTimer = null
      void refreshAll()
    }, 150)
  })
  void refreshAll()
  startOllamaProbe()
  document.addEventListener('visibilitychange', onOllamaVisibility)
})

onUnmounted(() => {
  if (modelsChangedTimer) clearTimeout(modelsChangedTimer)
  modelsChangedTimer = null
  modelsChangedUnsub?.()
  modelsChangedUnsub = null
  candidateUnsub?.()
  candidateUnsub = null
  stopOllamaProbe()
  stopDownloadPoll()
  document.removeEventListener('visibilitychange', onOllamaVisibility)
})
</script>

<style scoped>
.lm-stage { padding: 24px 28px; max-width: 1100px; margin: 0 auto; }
.lm-error { margin: var(--sp-3) 0; padding: var(--sp-3) var(--sp-4); background: color-mix(in srgb, var(--danger) 10%, var(--card)); border: 1px solid color-mix(in srgb, var(--danger) 30%, transparent); border-radius: var(--radius-sm); color: var(--danger); font-size: var(--fs-xs); }
.lm-muted { color: var(--text-dim); font-size: var(--fs-xs); }
.lm-ok { color: var(--ok); }
.lm-warn { color: var(--warn); }
.lm-stage .lm-danger { color: var(--danger); }

/* M7：就绪态只用三档颜色，`started_unverified` 绝不用完成绿。 */
.lm-readiness {
  align-self: center;
  border: 1px solid var(--hairline);
  border-radius: var(--radius-full);
  padding: 1px 7px;
  font-size: var(--fs-2xs, var(--fs-xs));
  white-space: nowrap;
}
.lm-readiness.is-ready { color: var(--ok); border-color: color-mix(in srgb, var(--ok) 42%, var(--hairline)); }
.lm-readiness.is-started_unverified { color: var(--warn); border-color: color-mix(in srgb, var(--warn) 42%, var(--hairline)); }
.lm-readiness.is-unknown { color: var(--text-dim); }

.lm-system { display: grid; grid-template-columns: repeat(auto-fit, minmax(280px, 1fr)); gap: var(--sp-4); margin-bottom: var(--sp-5); }
.lm-sys-card { background: var(--card); border: 1px solid var(--hairline); border-radius: var(--radius-md); padding: var(--sp-4) var(--sp-4); }
.lm-sys-title { font-size: var(--fs-xs); font-weight: 700; margin-bottom: var(--sp-3); }
.lm-sys-rows, .lm-cost-rows { display: flex; flex-direction: column; gap: var(--sp-2); font-size: var(--fs-xs); }
.lm-sys-rows > div, .lm-cost-rows > div { display: flex; justify-content: space-between; }
.lm-sys-rows span, .lm-cost-rows span { color: var(--text-dim); }
.lm-tier { color: var(--accent); font-weight: 700; }
.lm-gpu-hint { font-weight: 400; font-size: var(--fs-2xs); color: var(--text-dim); }
.lm-cost-big { font-size: var(--fs-xl); font-weight: 800; color: var(--accent); margin-bottom: var(--sp-2); }
.lm-cost-advice { margin-top: var(--sp-2); font-size: var(--fs-2xs); color: var(--text-dim); line-height: 1.5; }
.lm-profile { display: flex; align-items: center; gap: var(--sp-2); font-size: var(--fs-xs); padding: 3px 0; }
.lm-profile__tag { background: color-mix(in srgb, var(--accent) 15%, transparent); color: var(--accent); padding: 1px 7px; border-radius: var(--radius-pill); font-size: var(--fs-2xs); font-weight: 700; }

.lm-candidates { margin-top: var(--sp-3); border-top: 1px dashed var(--hairline); padding-top: var(--sp-2); }
.lm-candidates__title { font-size: var(--fs-2xs); font-weight: 700; color: var(--text-dim); margin-bottom: var(--sp-2); }
.lm-candidates__chips { display: flex; flex-wrap: wrap; gap: var(--sp-1); }
.lm-candidates__chip { background: color-mix(in srgb, var(--ok) 12%, transparent); color: var(--ok); padding: 1px 8px; border-radius: var(--radius-pill); font-size: var(--fs-2xs); font-weight: 600; max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }

.lm-section { margin-bottom: var(--sp-5); }
.lm-section__head { display: flex; align-items: center; justify-content: space-between; margin-bottom: var(--sp-3); }
.lm-section__head h3 { font-size: var(--fs-md); font-weight: 700; margin: 0; }
.lm-intent { font-size: var(--fs-xs); color: var(--text-dim); display: flex; align-items: center; gap: var(--sp-2); }
.lm-intent select { background: var(--card); color: var(--text); border: 1px solid var(--border-strong); border-radius: var(--radius-xs); padding: 3px 6px; font-size: var(--fs-xs); }
.lm-reason { font-size: var(--fs-xs); color: var(--text-dim); margin: 0 0 var(--sp-3); }

.lm-picks { display: grid; grid-template-columns: repeat(auto-fill, minmax(240px, 1fr)); gap: var(--sp-3); }
.lm-pick, .lm-entry { background: var(--card); border: 1px solid var(--hairline); border-radius: var(--radius-md); padding: var(--sp-3) var(--sp-4); }
.lm-pick.is-managed, .lm-entry.is-managed { border-color: color-mix(in srgb, var(--accent) 40%, var(--hairline)); }
.lm-pick__name, .lm-entry__head { display: flex; align-items: center; gap: var(--sp-2); }
.lm-pick__intent, .lm-entry__intent { background: color-mix(in srgb, var(--accent) 14%, transparent); color: var(--accent); padding: 1px 7px; border-radius: var(--radius-pill); font-size: var(--fs-2xs); font-weight: 600; }
.lm-pick__meta, .lm-entry__meta { margin-top: var(--sp-2); font-size: var(--fs-2xs); color: var(--text-dim); display: flex; flex-wrap: wrap; gap: var(--sp-2); }
.lm-pick__actions, .lm-entry__actions { margin-top: var(--sp-3); display: flex; gap: var(--sp-2); flex-wrap: wrap; }
/* 下载进度：数字来自后端真实解析，等宽数字避免百分比跳动时布局抖动。 */
.lm-download-progress { margin-top: var(--sp-2); font-size: var(--fs-2xs); color: var(--accent); font-variant-numeric: tabular-nums; }
.lm-download-error { margin: var(--sp-2) 0 0; font-size: var(--fs-2xs); color: var(--danger); line-height: 1.4; white-space: pre-wrap; word-break: break-word; max-height: 4.4em; overflow: hidden; }

.lm-catalog { display: grid; grid-template-columns: repeat(auto-fill, minmax(320px, 1fr)); gap: var(--sp-4); }
.lm-gate { display: flex; flex-wrap: wrap; gap: var(--sp-1); margin-top: var(--sp-2); }
.lm-gate span { font-size: var(--fs-2xs); padding: 1px 7px; border-radius: var(--radius-xs); }
.lm-gate__ok { background: color-mix(in srgb, var(--ok) 14%, transparent); color: var(--ok); }
.lm-gate__bad { background: color-mix(in srgb, var(--danger) 14%, transparent); color: var(--danger); }
.lm-entry__eval { margin-top: var(--sp-2); font-size: var(--fs-xs); color: var(--text-muted); line-height: 1.5; }
.lm-entry__src { margin-top: var(--sp-2); font-size: var(--fs-2xs); word-break: break-all; }

.lm-gate-opts { display: flex; flex-wrap: wrap; gap: var(--sp-4); align-items: center; font-size: var(--fs-xs); color: var(--text-dim); margin-bottom: var(--sp-3); }
.lm-gate-opts label { display: flex; align-items: center; gap: var(--sp-1); cursor: pointer; }

.lm-finetune { background: var(--card); border: 1px solid var(--hairline); border-radius: var(--radius-md); padding: var(--sp-4) var(--sp-4); }
.lm-ft-form { display: flex; flex-wrap: wrap; gap: var(--sp-3); align-items: flex-end; }
.lm-ft-form label { display: flex; flex-direction: column; gap: var(--sp-1); font-size: var(--fs-xs); color: var(--text-dim); }
.lm-ft-form select, .lm-ft-form input { background: var(--bg); color: var(--text); border: 1px solid var(--border-strong); border-radius: var(--radius-xs); padding: var(--sp-1) var(--sp-2); font-size: var(--fs-xs); min-width: 140px; }
.lm-ft-msg { margin: var(--sp-3) 0 0; font-size: var(--fs-xs); color: var(--text-muted); line-height: 1.5; }
.lm-ft-job { display: flex; align-items: center; gap: var(--sp-3); font-size: var(--fs-xs); padding: var(--sp-2) 0; border-top: 1px solid var(--hairline); margin-top: var(--sp-2); flex-wrap: wrap; }
.lm-ft-job__id { font-family: ui-monospace, SFMono-Regular, Menlo, monospace; color: var(--accent); font-size: var(--fs-2xs); }

.lm-ollama-bar { display: flex; align-items: center; gap: var(--sp-3); margin-bottom: var(--sp-3); font-size: var(--fs-xs); }
.lm-ollama-badge { padding: 1px 8px; border-radius: var(--radius-pill); font-size: var(--fs-2xs); font-weight: 700; }
.lm-ollama-badge--on { background: color-mix(in srgb, var(--ok) 15%, transparent); color: var(--ok); }
.lm-ollama-badge--off { background: color-mix(in srgb, var(--text-dim) 15%, transparent); color: var(--text-dim); }
.lm-ollama-badge--warn { background: color-mix(in srgb, var(--warn) 15%, transparent); color: var(--warn); }
.lm-ollama-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(260px, 1fr)); gap: var(--sp-3); }
.lm-ollama-card { background: var(--card); border: 1px solid var(--hairline); border-radius: var(--radius-md); padding: var(--sp-3) var(--sp-4); }
.lm-ollama-name { font-size: var(--fs-xs); word-break: break-all; }
.lm-ollama-meta { margin-top: var(--sp-2); display: flex; flex-wrap: wrap; gap: var(--sp-2); font-size: var(--fs-2xs); }
.lm-ollama-actions { margin-top: var(--sp-3); display: flex; gap: var(--sp-2); flex-wrap: wrap; }
.lm-ollama-msg { margin-top: var(--sp-3); font-size: var(--fs-xs); color: var(--text-muted); line-height: 1.5; }
</style>
