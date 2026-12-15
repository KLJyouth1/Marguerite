<template>
  <div class="control-stage expert-stage">
    <header class="control-stage__header">
      <div class="control-stage__title-block">
        <p class="expert-kicker">Agents · Experts · Swarm</p>
        <h1 class="control-stage__title">{{ t('expertCenter.title') }}</h1>
        <p class="control-stage__subtitle">{{ t('expertCenter.subtitle') }}</p>
      </div>
      <div class="control-stage__actions"><button class="btn btn--ghost" @click="loadAll"><Icon name="refresh" :size="16" /><span>{{ t('expertCenter.refresh') }}</span></button></div>
    </header>

    <section v-if="error" class="expert-error" role="alert">{{ error }}</section>

    <section class="expert-constellation" aria-hidden="true">
      <span v-for="n in expertOrbit" :key="n" class="expert-constellation__node">{{ n }}</span>
    </section>

    <!-- 主智能体（主视觉）：桌面端所有默认会话（agent:main:*）都由它应答 -->
    <section
      v-if="mainAgent"
      class="ma-hero"
      aria-labelledby="ma-hero-name"
    >
      <div class="ma-hero__mark" aria-hidden="true">
        <img
          v-if="avatarOk"
          class="ma-hero__avatar"
          :src="mainAvatar"
          alt=""
          width="56"
          height="56"
          @error="avatarOk = false"
        />
        <template v-else>{{ mainInitial }}</template>
      </div>
      <div class="ma-hero__body">
        <p class="ma-hero__kicker">{{ t('expertCenter.mainAgent.kicker') }}</p>
        <h2 id="ma-hero-name" class="ma-hero__name">{{ mainAgent.name }}</h2>
        <p class="ma-hero__desc">{{ mainAgent.description }}</p>
        <ul v-if="mainAgent.skills && mainAgent.skills.length" class="ma-hero__chips">
          <li v-for="s in mainAgent.skills" :key="s" class="ma-chip">{{ s }}</li>
        </ul>
        <p class="ma-hero__meta">
          <span>id <code>{{ mainAgent.id }}</code></span>
          <span>{{ t('expertCenter.mainAgent.tools', { count: mainAgent.tools ? mainAgent.tools.length : 0 }) }}</span>
          <span>{{ t('expertCenter.mainAgent.skills', { count: mainAgent.skills ? mainAgent.skills.length : 0 }) }}</span>
          <span>{{ t('expertCenter.mainAgent.model', { model: mainAgent.model || t('expertCenter.mainAgent.defaultRoute') }) }}</span>
          <span :class="['ma-hero__state', mainAgent.enabled === false ? 'is-off' : 'is-on']">
            {{ mainAgent.enabled === false ? t('expertCenter.mainAgent.disabled') : t('expertCenter.mainAgent.enabled') }}
          </span>
        </p>
      </div>
      <div class="ma-hero__actions">
        <button class="btn btn--primary" type="button" @click="startMainChat">{{ t('expertCenter.mainAgent.startChat') }}</button>
        <button
          class="btn btn--ghost"
          type="button"
          :aria-expanded="personaOpen"
          aria-controls="ma-persona"
          @click="personaOpen = !personaOpen"
        >{{ personaOpen ? t('expertCenter.mainAgent.hidePersona') : t('expertCenter.mainAgent.showPersona') }}</button>
        <button class="btn btn--ghost" type="button" @click="openAgents">{{ t('expertCenter.mainAgent.manageAgents') }}</button>
      </div>
    </section>

    <!-- 主智能体加载中：骨架，而不是把「还没加载」渲染成「没有智能体」 -->
    <section v-else-if="loading" class="ma-hero ma-hero--skeleton" aria-busy="true" aria-live="polite">
      <div class="ma-hero__mark ma-skeleton" aria-hidden="true"></div>
      <div class="ma-hero__body">
        <p class="ma-skeleton ma-skeleton--line" style="width: 30%"></p>
        <p class="ma-skeleton ma-skeleton--line ma-skeleton--title" style="width: 46%"></p>
        <p class="ma-skeleton ma-skeleton--line" style="width: 82%"></p>
        <p class="ma-skeleton ma-skeleton--line" style="width: 64%"></p>
      </div>
      <span class="ma-sr">{{ t('expertCenter.mainAgent.loading') }}</span>
    </section>

    <!-- 主智能体缺失：如实说明，不伪造一个占位身份。
         注意 `!error` 这道门：清单读取失败时 `agents` 也是空数组，
         若不区分，「请求失败」会被渲染成「网关里没有 main」——把异常态说成空态。 -->
    <section v-else-if="!error" class="ma-hero ma-hero--missing" role="status">
      <div class="ma-hero__body">
        <p class="ma-hero__kicker">{{ t('expertCenter.mainAgent.kicker') }}</p>
        <h2 class="ma-hero__name">{{ t('expertCenter.mainAgent.missingTitle') }}</h2>
        <p class="ma-hero__desc">
          {{ t('expertCenter.mainAgent.missingBody') }}
        </p>
        <p class="ma-hero__meta"><button class="btn btn--ghost btn--sm" type="button" @click="loadAll">{{ t('expertCenter.mainAgent.reload') }}</button></p>
      </div>
    </section>

    <section v-if="mainAgent && personaOpen" id="ma-persona" class="expert-card ma-persona">
      <div class="expert-card__title">{{ t('expertCenter.persona.title') }}</div>
      <pre class="ma-persona__text">{{ mainAgent.system_prompt || mainAgent.systemPrompt || t('expertCenter.persona.empty') }}</pre>
      <p class="expert-note">{{ t('expertCenter.persona.note') }}</p>
    </section>

    <!-- 模式与蜂群 -->
    <section v-if="spec" class="expert-card">
      <div class="expert-card__title">{{ t('expertCenter.mode.title') }}</div>
      <div class="expert-pills">
        <span class="expert-pill expert-pill--accent">{{ t('expertCenter.mode.current', { mode: spec.label }) }}</span>
        <span class="expert-pill">{{ t('expertCenter.mode.risk', { risk: spec.risk_level }) }}</span>
        <span class="expert-pill">{{ t('expertCenter.mode.allowlist', { allowed: spec.allowed_tools, denied: spec.denied_tools }) }}</span>
      </div>
      <div v-if="spec.bloom" class="expert-pills">
        <span class="expert-pill">{{ t('expertCenter.mode.shards', { count: spec.bloom.max_swarm_shards }) }}</span>
        <span class="expert-pill">{{ t('expertCenter.mode.subExperts', { count: spec.bloom.max_sub_experts }) }}</span>
        <span class="expert-pill">{{ t('expertCenter.mode.depth', { count: spec.bloom.thinking_depth }) }}</span>
        <span class="expert-pill">{{ t('expertCenter.mode.verification', { count: spec.bloom.verification_passes }) }}</span>
        <span class="expert-pill">{{ t('expertCenter.mode.effort', { effort: spec.bloom.reasoning_effort }) }}</span>
        <span class="expert-pill">{{ t('expertCenter.mode.snapshot', { state: spec.bloom.snapshot_enabled ? t('controlCenter.on') : t('controlCenter.off') }) }}</span>
        <span class="expert-pill">{{ t('expertCenter.mode.budget', { budget: spec.bloom.budget_tokens, iterations: spec.bloom.max_iterations }) }}</span>
      </div>
      <p class="expert-note">{{ t('expertCenter.mode.note') }}</p>
    </section>
    <!-- 模式规格缺失：此前整张卡静默消失，用户看到的是「页面少了块东西」而不是失败 -->
    <section v-else class="expert-card">
      <div class="expert-card__title">{{ t('expertCenter.mode.title') }}</div>
      <p class="expert-note">
        {{ t('expertCenter.mode.missingNote') }}<span v-if="specError">{{ t('expertCenter.reason', { reason: specError }) }}</span>
      </p>
    </section>

    <!-- 蜂群控制（数量上限设置） -->
    <section class="expert-card">
      <div class="expert-card__title">{{ t('expertCenter.swarm.title') }}</div>
      <template v-if="swarm">
        <div class="expert-form">
          <label class="expert-field">
            <span>{{ t('expertCenter.swarm.shardsLabel', { cap: swarm.maxShardsCap }) }}</span>
            <input v-model.number="swarmShards" type="number" min="0" :max="swarm.maxShardsCap" class="expert-input" />
          </label>
          <label class="expert-field">
            <span>{{ t('expertCenter.swarm.subExpertsLabel', { cap: swarm.maxSubExpertsCap }) }}</span>
            <input v-model.number="swarmSubExperts" type="number" min="0" :max="swarm.maxSubExpertsCap" class="expert-input" />
          </label>
          <button class="btn btn--primary" :disabled="swarmBusy" @click="saveSwarm">{{ t('expertCenter.swarm.save') }}</button>
          <button class="btn btn--ghost" :disabled="swarmBusy" @click="resetSwarm">{{ t('expertCenter.swarm.reset') }}</button>
        </div>
        <div class="expert-pills expert-pills--swarm">
          <span class="expert-pill">{{ t('expertCenter.swarm.effectiveShards', { count: swarm.effectiveShards }) }}</span>
          <span class="expert-pill">{{ t('expertCenter.swarm.effectiveSubExperts', { count: swarm.effectiveSubExperts }) }}</span>
          <span class="expert-pill">{{ t('expertCenter.swarm.configured', { shards: swarm.configuredShards ?? t('expertCenter.swarm.builtinDefault'), subExperts: swarm.configuredSubExperts ?? t('expertCenter.swarm.builtinDefault') }) }}</span>
        </div>
        <p class="expert-note">{{ t('expertCenter.swarm.note') }}</p>
        <p v-if="swarmSaveError" class="expert-note expert-note--err" role="alert">
          {{ swarmSaveErrorText }}
        </p>
      </template>
      <p v-else class="expert-note expert-note--err" role="alert">
        {{ t('expertCenter.swarm.missingNote') }}<span v-if="swarmLoadError">{{ swarmLoadErrorText }}</span>
        <button class="btn btn--ghost btn--sm" type="button" @click="loadSwarm">{{ t('expertCenter.swarm.retry') }}</button>
      </p>
    </section>

    <!-- 团队 / 蜂群一键启动 -->
    <section class="expert-card">
      <div class="expert-card__title">{{ t('expertCenter.team.title') }}</div>
      <div class="expert-form">
        <input v-model="teamGoal" class="expert-input expert-input--wide" :placeholder="t('expertCenter.team.goalPlaceholder')" @keyup.enter="launchTeam" />
        <button class="btn btn--primary" :disabled="teamBusy || !teamGoal.trim()" @click="launchTeam">{{ teamBusy ? t('expertCenter.team.running') : t('expertCenter.team.launch') }}</button>
      </div>
      <p class="expert-note">{{ t('expertCenter.team.note') }}</p>
      <div v-if="teamResult" class="expert-team">
        <div class="expert-team__head">{{ t('expertCenter.team.strategy', { strategy: teamResult.strategy, members: teamResult.members }) }}</div>
        <ul v-if="teamResult.summaries && teamResult.summaries.length">
          <li v-for="(s, i) in teamResult.summaries" :key="i">{{ s }}</li>
        </ul>
        <pre v-if="teamResult.lead_reply">{{ teamResult.lead_reply }}</pre>
      </div>
      <div v-if="teamError" class="expert-note expert-note--err">{{ teamError }}</div>
    </section>

    <!-- 蜂群后台化 -->
    <section class="expert-card">
      <div class="expert-card__title">{{ t('expertCenter.background.title') }}</div>
      <div class="expert-form">
        <input v-model="bgGoal" class="expert-input expert-input--wide" :placeholder="t('expertCenter.background.goalPlaceholder')" @keyup.enter="launchBackgroundTeam" />
        <button class="btn btn--ghost" :disabled="bgBusy || !bgGoal.trim()" @click="launchBackgroundTeam">{{ t('expertCenter.background.launch') }}</button>
      </div>
      <p v-if="bgNote" class="expert-note">{{ bgNote }}</p>
      <div v-if="bgTask" class="expert-pills expert-pills--swarm">
        <span class="expert-pill">{{ t('expertCenter.background.task', { id: bgTask.taskId }) }}</span>
        <span class="expert-pill">{{ t('expertCenter.background.status', { status: bgTask.status }) }}</span>
        <span class="expert-pill">{{ t('expertCenter.background.retries', { count: bgTask.retryCount, max: bgTask.maxRetries }) }}</span>
        <span class="expert-pill">{{ t('expertCenter.background.checkpoints', { count: bgTask.checkpoints?.length ?? 0 }) }}</span>
      </div>
      <p class="expert-note">{{ t('expertCenter.background.note') }}</p>
    </section>

    <!-- 专家团队持久化组合 -->
    <section class="expert-card">
      <div class="expert-card__title">{{ t('expertCenter.comp.title') }}</div>
      <div class="expert-form">
        <input v-model="compName" data-testid="expert-comp-name" class="expert-input" :placeholder="t('expertCenter.comp.namePlaceholder')" />
        <input v-model="compGoal" class="expert-input expert-input--wide" :placeholder="t('expertCenter.comp.goalPlaceholder')" />
        <textarea v-model="compMembers" class="expert-textarea" :placeholder="t('expertCenter.comp.membersPlaceholder')" />
        <button class="btn btn--primary" :disabled="compBusy || !compName.trim()" @click="saveComp">{{ t('expertCenter.comp.save') }}</button>
      </div>
      <div v-for="c in comps" :key="c.id" class="expert-comp">
        <b>{{ c.name }}</b>
        <span class="expert-item__desc">{{ c.goal }}</span>
        <span class="expert-item__desc">{{ (c.members ?? []).map(m => m.role).join(' / ') }}</span>
        <span class="expert-comp__actions">
          <button class="btn btn--sm btn--ghost" :disabled="compBusy" :aria-busy="compBusy ? 'true' : undefined" @click="loadComp(c)">{{ t('expertCenter.comp.load') }}</button>
          <button class="btn btn--sm btn--primary" :disabled="compBusy" :aria-busy="compBusy ? 'true' : undefined" @click="rerunComp(c)">{{ t('expertCenter.comp.rerun') }}</button>
          <button class="btn btn--sm btn--ghost" :disabled="compBusy" @click="openKickoffClarify(c)">chat.clarify</button>
          <button class="btn btn--sm btn--ghost" :disabled="compBusy" @click="removeComp(c.name)">{{ t('expertCenter.comp.delete') }}</button>
        </span>
      </div>
      <p v-if="compsError" class="expert-note expert-note--err" role="alert">
        {{ compsError }}
        <button class="btn btn--ghost btn--sm" type="button" @click="loadComps">{{ retryCompsLabel }}</button>
      </p>
      <p v-else-if="comps.length === 0" class="expert-note">{{ t('expertCenter.comp.empty') }}</p>
    </section>

    <!-- 用户行为蒸馏（用户画像，不是主智能体画像） -->
    <section class="expert-card">
      <div class="expert-card__title">{{ t('expertCenter.behavior.title') }}</div>
      <div v-if="behavior" class="expert-pills">
        <span class="expert-pill">{{ t('expertCenter.behavior.events', { count: behavior.events ?? 0 }) }}</span>
        <span class="expert-pill">{{ t('expertCenter.behavior.turns', { count: behavior.turns ?? 0 }) }}</span>
        <span class="expert-pill">{{ t('expertCenter.behavior.topTools') }} <span v-for="(item, i) in (behavior.tool_uses ?? [])" :key="i">{{ item.tool }}×{{ item.count }} </span></span>
      </div>
      <p v-else class="expert-note expert-note--err">
        {{ t('expertCenter.behavior.missing') }}<span v-if="behaviorError">{{ behaviorErrorText }}</span>
      </p>
      <div v-if="profile" class="expert-pills expert-pills--swarm">
        <span class="expert-pill expert-pill--accent">{{ t('expertCenter.behavior.profile', { role: profile.role, tone: profile.tone }) }}</span>
        <span class="expert-pill">{{ t('expertCenter.behavior.expertise', { expertise: profile.expertise }) }}</span>
        <span class="expert-pill">{{ t('expertCenter.behavior.sources', { count: profile.source_count }) }}</span>
        <span class="expert-pill">{{ profileInjected ? t('expertCenter.behavior.injected') : t('expertCenter.behavior.notInjected') }}</span>
      </div>
      <p v-if="profileError" class="expert-note expert-note--err">
        {{ profileErrorText }}
      </p>
      <p class="expert-note">{{ t('expertCenter.behavior.note', { minSources: profileMinSources }) }}</p>
    </section>

    <!-- 预设智能体 -->
    <section class="expert-card">
      <div class="expert-card__title">{{ t('expertCenter.agents.title') }}</div>
      <div v-if="agents.length" class="expert-grid">
        <div v-for="a in agents" :key="a.id" class="expert-item" :class="{ 'is-main': a.id === 'main' }">
          <b>{{ a.name || a.id }}</b>
          <code class="expert-item__id">{{ a.id }}</code>
          <span class="expert-item__meta">
            <i v-if="a.is_builtin" class="expert-tag">{{ t('expertCenter.agents.builtin') }}</i>
            <i v-if="a.id === 'main'" class="expert-tag">{{ t('expertCenter.agents.main') }}</i>
            <i v-if="a.enabled === false" class="expert-tag expert-tag--dim">{{ t('expertCenter.agents.disabled') }}</i>
          </span>
          <span class="expert-item__desc">{{ a.description || t('expertCenter.agents.noDescription') }}</span>
          <span class="expert-item__desc">{{ a.model || t('expertCenter.agents.defaultModel') }} · {{ t('expertCenter.mainAgent.tools', { count: a.tools ? a.tools.length : 0 }) }}</span>
        </div>
      </div>
      <div v-else-if="loading" class="expert-pills">
        <span class="expert-pill ma-skeleton ma-skeleton--line" style="width: 180px"></span>
        <span class="expert-pill ma-skeleton ma-skeleton--line" style="width: 140px"></span>
      </div>
      <p v-else class="expert-note">{{ t('expertCenter.agents.emptyNote') }}</p>
    </section>

    <!-- 预设专家库（可在对话框 @ 引用） -->
    <section class="expert-card">
      <div class="expert-card__title">{{ t('expertCenter.experts.title') }}</div>
      <p class="expert-note">{{ t('expertCenter.experts.note') }}</p>
      <p v-if="citeNote" class="expert-note expert-note--ok">{{ citeNote }}</p>
      <div v-if="experts.length" class="expert-grid">
        <article v-for="e in experts" :key="e.id" class="expert-item">
          <b>{{ e.label }}</b>
          <span class="expert-item__desc">{{ e.lineage }}</span>
          <span class="expert-item__desc">{{ e.mindset }}</span>
          <span class="expert-item__desc">{{ t('expertCenter.experts.expertise', { list: joinList(e.expertise) }) }}</span>
          <span class="expert-item__desc">{{ t('expertCenter.experts.skills', { list: joinList(e.skills) }) }}</span>
          <span class="expert-item__playbook">{{ t('expertCenter.experts.playbook', { count: (e.playbook || []).length }) }}</span>
          <button class="btn btn--sm btn--ghost expert-item__cite" @click="citeExpert(e)">{{ t('expertCenter.experts.cite') }}</button>
        </article>
      </div>
      <div v-else-if="loading" class="expert-pills">
        <span class="expert-pill ma-skeleton ma-skeleton--line" style="width: 200px"></span>
        <span class="expert-pill ma-skeleton ma-skeleton--line" style="width: 160px"></span>
      </div>
      <p v-else class="expert-note">{{ t('expertCenter.experts.emptyNote') }}</p>
    </section>

    <!-- 团队 / 蜂群 / 第三方说明 -->
    <section class="expert-card">
      <div class="expert-card__title">{{ t('expertCenter.eco.title') }}</div>
      <ul class="expert-list">
        <li>{{ t('expertCenter.eco.agents') }}</li>
        <li>{{ t('expertCenter.eco.swarm') }}</li>
        <li>{{ t('expertCenter.eco.parallel') }}</li>
        <li>{{ t('expertCenter.eco.thirdParty') }}</li>
      </ul>
    </section>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRouter } from 'vue-router'
import Icon from '@/components/Icon.vue'
import { useRpcStore } from '@/stores/rpc'
import { useConfirm } from '@/composables/useConfirm'
import { useToasts } from '@/composables/useToasts'
// 主智能体头像来自专家包 `senior-dev-engineer/avatars/expert.png`（10 KB）。
// 载入失败时自动退回首字标记，不出现破图。
import mainAvatar from '@/assets/agents/senior-dev-engineer.png'

const rpc = useRpcStore()
const router = useRouter()
const { t } = useI18n()
const { confirm } = useConfirm()
const { pushToast } = useToasts()

/** 把任意异常转成可读原因；用于内联错误与 toast，避免只留 console。 */
function readableError(e: unknown): string {
  return e instanceof Error ? e.message : String(e)
}
const expertOrbit = ['Lead', 'Architect', 'Builder', 'Reviewer', 'Memory', 'Tools', 'Knowledge']

/**
 * 专家库条目。`expertise` / `skills` 在网关侧是**数组**
 * （`gateway/team.rs::experts_list` 直接序列化 `&[&str]`），
 * 此前这里声明成 `string` 属于契约谎言——运行时靠 JS 隐式 `Array#toString`
 * 才没炸，一旦改用 `.length` / `.map` 就会得到错值。
 */
interface Expert {
  id: string
  label: string
  lineage: string
  mindset: string
  expertise?: string[]
  skills?: string[]
  playbook?: string[]
}
interface AgentItem {
  id: string
  name?: string
  description?: string
  is_builtin?: boolean
  enabled?: boolean
  model?: string
  tools?: string[]
  skills?: string[]
  system_prompt?: string
  systemPrompt?: string
}
interface ModeSpec { kind: string; label: string; risk_level: string; allowed_tools: number; denied_tools: number; bloom?: { max_swarm_shards: number; max_sub_experts: number; thinking_depth: number; verification_passes: number; reasoning_effort: string; snapshot_enabled: boolean; budget_tokens: number; max_iterations: number } | null }

const experts = ref<Expert[]>([])
const agents = ref<AgentItem[]>([])
const spec = ref<ModeSpec | null>(null)
/**
 * `mode.spec` 的失败原因单独保存：它只影响「模式档位」这一张卡。
 * 此前它和 experts/agents 一起放在 `Promise.all` 里，任一失败就整页报
 * 「加载失败」并清空专家列表——一个可选读数把整页真实数据也带走了。
 */
const specError = ref('')
const error = ref('')
const citeNote = ref('')
/** 首屏加载中：把「还没回来」与「真的为空」分开渲染，避免空态闪现。 */
const loading = ref(true)
const personaOpen = ref(false)
/** 头像加载失败 → 退回首字标记（不渲染破图）。 */
const avatarOk = ref(true)

/** 主智能体 = 默认会话（`agent:main:*`）的应答者。 */
const mainAgent = computed<AgentItem | null>(
  () => agents.value.find(a => a.id === 'main') ?? null,
)
const mainInitial = computed(() => (mainAgent.value?.name || 'M').trim().slice(0, 1) || 'M')

/** 用户画像注入门槛：与后端 `agent::profile::USER_PROFILE_MIN_SOURCES` 对齐。 */
const profileMinSources = 20
const profileInjected = computed(() => {
  const p = profile.value
  if (!p) return false
  const role = (p.role || '').trim()
  const neutral = !role || role === '通用助手' || role === '通用用户'
  return (p.source_count ?? 0) >= profileMinSources && !neutral
})

/** 数组/字符串统一渲染（后端既有数组也有单串的历史契约）。 */
function joinList(v?: string[] | string): string {
  if (Array.isArray(v)) return v.length ? v.join(t('expertCenter.listSeparator')) : '—'
  return v || '—'
}

/**
 * 开始与主智能体对话：进入**草稿路由**（`/chat/new`）并带上 agent=main，
 * 而不是跳到固定会话键 `agent:main:webchat:default`。
 *
 * 理由（踩过的坑）：落地页/建议 chips 只在草稿路由渲染（`isDraftRoute()` 门），
 * 固定会话键要么带着旧历史直接进对话，要么渲染成空会话——用户点「开始对话」
 * 期待的是「一段新的对话」，不是「回到上次那个会话」。
 */
function startMainChat() {
  void router.push({ path: '/chat/new', query: { agent: 'main' } })
}

function openAgents() {
  void router.push('/agents')
}

/** 复制 `@名称` 到剪贴板，供用户在对话框输入框中引用该专家。 */
async function citeExpert(e: Expert) {
  const ref_ = `@${e.label}`
  try {
    await navigator.clipboard.writeText(ref_)
    citeNote.value = t('expertCenter.cite.copied', { ref: ref_ })
  } catch {
    citeNote.value = t('expertCenter.cite.manual', { ref: ref_ })
  }
  window.setTimeout(() => { citeNote.value = '' }, 5000)
}

async function loadAll() {
  error.value = ''
  specError.value = ''
  loading.value = true
  try {
    // 冷加载竞态守卫：WS 仍处于 connecting 时先等连接就绪，避免把「未就绪」
    // 当成加载失败，把 `not connected (state: connecting)` 裸串渲染给用户。
    if (!rpc.isConnected) await rpc.waitForConnection(10_000)
    // 三个首屏数据源逐个结算：专家/智能体是主列表，失败才整页报错；
    // mode.spec 是可选读数（pyengine 没有模式规格注册表），失败只降级那张卡。
    const [er, ar, sr] = await Promise.allSettled([
      rpc.call<{ experts?: Expert[] }>('experts.list', {}),
      rpc.call<{ agents?: AgentItem[] }>('agents.list', {}),
      rpc.call<ModeSpec>('mode.spec', {}),
    ])
    if (er.status === 'fulfilled') experts.value = er.value?.experts ?? []
    if (ar.status === 'fulfilled') agents.value = ar.value?.agents ?? []
    if (sr.status === 'fulfilled') spec.value = sr.value ?? null
    if (er.status === 'rejected' || ar.status === 'rejected') {
      const reason = er.status === 'rejected' ? er.reason : (ar as PromiseRejectedResult).reason
      error.value = t('expertCenter.loadFailed', { error: reason instanceof Error ? reason.message : String(reason) })
    }
    if (sr.status === 'rejected') {
      spec.value = null
      specError.value = readableError(sr.reason)
    }
  } finally {
    loading.value = false
  }
  // 次要数据源独立加载：任一失败只影响它自己那张卡，且失败会如实呈现（不再静默吞掉）。
  void loadSwarm()
  void loadBehavior()
  void loadComps()
}

interface SwarmCfg { configuredShards?: number | null; configuredSubExperts?: number | null; effectiveShards: number; effectiveSubExperts: number; maxShardsCap: number; maxSubExpertsCap: number }
/**
 * `null` = 尚未读到（未加载 / 读取失败）。
 * 此前默认值是硬编码的 `{ effectiveShards: 11, effectiveSubExperts: 5 }`，
 * 于是 RPC 一失败，界面就把「未知」显示成「内置默认 11 / 5」——纯属编造。
 */
const swarm = ref<SwarmCfg | null>(null)
const swarmShards = ref(0)
const swarmSubExperts = ref(0)
const swarmBusy = ref(false)
const swarmLoadError = ref('')
const swarmSaveError = ref('')

async function loadSwarm() {
  swarmLoadError.value = ''
  try {
    const s = await rpc.call<SwarmCfg>('mode.swarm.get', {})
    // 契约校验：缺关键字段时视为读取失败，而不是把 undefined 渲染成空白
    if (!s || typeof s.effectiveShards !== 'number') throw new Error(t('expertCenter.swarm.incomplete'))
    swarm.value = s
    swarmShards.value = s.configuredShards ?? 0
    swarmSubExperts.value = s.configuredSubExperts ?? 0
  } catch (e) {
    swarm.value = null
    swarmLoadError.value = readableError(e)
  }
}

async function saveSwarm() {
  if (!swarm.value) return
  swarmBusy.value = true
  swarmSaveError.value = ''
  try {
    const s = await rpc.call<SwarmCfg>('mode.swarm.set', { maxSwarmShards: swarmShards.value, maxSubExperts: swarmSubExperts.value })
    if (!s || typeof s.effectiveShards !== 'number') throw new Error(t('expertCenter.swarm.incompleteSet'))
    swarm.value = s
    swarmShards.value = s.configuredShards ?? 0
    swarmSubExperts.value = s.configuredSubExperts ?? 0
  } catch (e) {
    // 保存失败时保留上一次已读取的配置：不要把界面打成“未读取到”，
    // 那会把“保存失败”误报成“加载失败”。
    const reason = readableError(e)
    swarmSaveError.value = reason
    pushToast(t('expertCenter.swarm.saveToast', { reason }), { tone: 'danger' })
  } finally { swarmBusy.value = false }
}

async function resetSwarm() {
  const approved = await confirm({
    title: t('expertCenter.swarm.resetTitle'),
    body: t('expertCenter.swarm.resetBody'),
    primaryLabel: t('expertCenter.swarm.resetPrimary'),
  })
  if (!approved) return
  swarmShards.value = 0
  swarmSubExperts.value = 0
  await saveSwarm()
}

interface TeamResult { ok: boolean; strategy?: string; members?: number; summaries?: string[]; lead_reply?: string; error?: string }
interface BehaviorSummary { events?: number; turns?: number; tool_uses?: Array<{ tool: string; count: number }> }
interface AutoProfile { role?: string; tone?: string; expertise?: string; source_count?: number }
const teamGoal = ref('')
const teamBusy = ref(false)
const teamResult = ref<TeamResult | null>(null)
const teamError = ref('')
const behavior = ref<BehaviorSummary | null>(null)
const behaviorError = ref('')
const profile = ref<AutoProfile | null>(null)
const profileError = ref('')

async function launchTeam() {
  const goal = teamGoal.value.trim()
  if (!goal) return
  teamBusy.value = true
  teamError.value = ''
  teamResult.value = null
  try {
    const r = await rpc.call<TeamResult>('team.run', { goal })
    if (r.ok) teamResult.value = r
    else teamError.value = r.error ?? t('expertCenter.team.error')
  } catch (e) { teamError.value = e instanceof Error ? e.message : String(e) } finally { teamBusy.value = false }
}

async function loadBehavior() {
  behaviorError.value = ''
  profileError.value = ''
  try {
    behavior.value = (await rpc.call<BehaviorSummary>('memory.behavior.summary', {})) ?? null
  } catch (e) {
    // 失败保持 null：模板据此渲染「未读取到」，而不是 0 值假象；同时带上可读原因。
    behavior.value = null
    behaviorError.value = readableError(e)
  }
  try {
    profile.value = (await rpc.call<AutoProfile>('agent.profile.auto', {})) ?? null
  } catch (e) {
    profile.value = null
    profileError.value = readableError(e)
  }
}

interface BgTask { taskId: string; status: string; retryCount: number; maxRetries: number; checkpoints?: unknown[] }
interface Composition { id: string; name: string; goal: string; members: Array<{ role: string; brief: string }> }
const bgGoal = ref('')
const bgBusy = ref(false)
const bgNote = ref('')
const bgTask = ref<BgTask | null>(null)
let bgTimer: ReturnType<typeof setInterval> | null = null
const compName = ref('')
const compGoal = ref('')
const compMembers = ref('')
const comps = ref<Composition[]>([])
const compBusy = ref(false)
const compsError = ref('')

// 模板只做绑定，错误前缀/下一步放在脚本里：避免把新增中文硬编码进 <template>
// （i18n 门禁会按 <template> 的 CJK 行数做棘轮）。
const retryCompsLabel = computed(() => t('expertCenter.comp.retryLoad'))
const swarmSaveErrorText = computed(() =>
  swarmSaveError.value
    ? t('expertCenter.swarm.saveFailedText', { reason: swarmSaveError.value })
    : '',
)
const swarmLoadErrorText = computed(() =>
  swarmLoadError.value ? t('expertCenter.reason', { reason: swarmLoadError.value }) : '',
)
const behaviorErrorText = computed(() =>
  behaviorError.value ? t('expertCenter.reason', { reason: behaviorError.value }) : '',
)
const profileErrorText = computed(() =>
  profileError.value
    ? t('expertCenter.behavior.profileFailedText', { reason: profileError.value })
    : '',
)

async function pollBgTask(taskId: string) {
  try {
    const r = await rpc.call<{ tasks: BgTask[] }>('long_running.list', {})
    const task = (r.tasks ?? []).find(x => x.taskId === taskId)
    if (task) {
      bgTask.value = task
      if (task.status === 'completed' || task.status === 'failed' || task.status === 'interrupted') {
        if (bgTimer) { clearInterval(bgTimer); bgTimer = null }
      }
    }
  } catch (e) {
    // 后台轮询失败不能静默：至少给出状态位（bgNote），并写日志供排查。
    // 轮询会继续按 5s 重试，任务本身不受影响。
    const reason = readableError(e)
    bgNote.value = t('expertCenter.background.pollFailed', { reason })
    console.warn('pollBgTask failed:', reason)
  }
}

async function launchBackgroundTeam() {
  const goal = bgGoal.value.trim()
  if (!goal) return
  bgBusy.value = true
  bgNote.value = ''
  try {
    const r = await rpc.call<{ ok: boolean; taskId?: string; message?: string; error?: string }>('team.run.background', { goal })
    if (r.ok && r.taskId) {
      bgNote.value = r.message ?? t('expertCenter.background.started')
      if (bgTimer) clearInterval(bgTimer)
      bgTimer = setInterval(() => void pollBgTask(r.taskId as string), 5000)
      void pollBgTask(r.taskId)
    } else { bgNote.value = r.error ?? t('expertCenter.background.startFailed') }
  } catch (e) { bgNote.value = e instanceof Error ? e.message : String(e) } finally { bgBusy.value = false }
}

async function loadComps() {
  compsError.value = ''
  try {
    const r = await rpc.call<{ ok: boolean; items: Composition[]; error?: string }>('team.compositions.list', {})
    if (r.ok === false) throw new Error(r.error || t('expertCenter.comp.listFailed'))
    comps.value = r.items ?? []
  } catch (e) {
    // 读取失败时不能把空列表渲染成“暂无已保存组合”——那是把异常态说成空态。
    comps.value = []
    compsError.value = readableError(e)
  }
}

function parseMembers(text: string): Array<{ role: string; brief: string }> {
  return text.split('\n')
    .map(line => {
      const trimmed = line.trim()
      if (!trimmed) return { role: '', brief: '' }
      const sep = trimmed.indexOf('：') >= 0 ? trimmed.indexOf('：') : trimmed.indexOf(':')
      if (sep < 0) return { role: trimmed, brief: '' }
      return { role: trimmed.slice(0, sep).trim(), brief: trimmed.slice(sep + 1).trim() }
    })
    .filter(m => m.role)
}

async function saveComp() {
  const name = compName.value.trim()
  if (!name) {
    pushToast(t('expertCenter.comp.needName'), { tone: 'warn' })
    return
  }
  compBusy.value = true
  compsError.value = ''
  try {
    const r = await rpc.call<{ ok: boolean; items: Composition[]; error?: string }>('team.compositions.save', { name, goal: compGoal.value.trim(), members: parseMembers(compMembers.value) })
    if (r.ok === false) throw new Error(r.error || t('expertCenter.comp.saveFailed'))
    comps.value = r.items ?? []
    compName.value = ''; compGoal.value = ''; compMembers.value = ''
  } catch (e) {
    const reason = readableError(e)
    compsError.value = t('expertCenter.comp.saveErrorPrefix', { reason })
    pushToast(t('expertCenter.comp.saveToast', { reason }), { tone: 'danger' })
  } finally { compBusy.value = false }
}

async function removeComp(name: string) {
  const approved = await confirm({
    title: t('expertCenter.comp.deleteTitle'),
    body: t('expertCenter.comp.deleteBody', { name }),
    primaryLabel: t('expertCenter.comp.delete'),
  })
  if (!approved) return
  compBusy.value = true
  compsError.value = ''
  try {
    const r = await rpc.call<{ ok: boolean; items: Composition[]; error?: string }>('team.compositions.remove', { name })
    if (r.ok === false) throw new Error(r.error || t('expertCenter.comp.removeFailed'))
    comps.value = r.items ?? []
  } catch (e) {
    const reason = readableError(e)
    compsError.value = t('expertCenter.comp.removeErrorPrefix', { reason })
    // 删除失败必须冒泡：用户点完必须知道“没删掉”，而不是列表没变却以为成功。
    pushToast(t('expertCenter.comp.removeToast', { name, reason }), { tone: 'danger' })
  } finally { compBusy.value = false }
}

function loadComp(c: Composition) {
  compName.value = c.name
  compGoal.value = c.goal
  compMembers.value = (c.members ?? []).map(m => m.brief ? m.role + t('expertCenter.memberSep') + m.brief : m.role).join('\n')
}

/**
 * `chat.clarify`：按专家组合的开工问卷开一张澄清卡。
 * 此前这条 RPC 只有后端与测试，专家中心没有任何入口；这里用真实的组合名作为
 * teamId，澄清卡推到该专用会话（不伪造问卷、不假装已显示）。
 */
async function openKickoffClarify(c: Composition) {
  if (compBusy.value) return
  compBusy.value = true
  compsError.value = ''
  try {
    const sessionKey = `agent:main:webchat:expert-${c.name.replace(/[^\w-]+/g, '-').toLowerCase()}`
    const res = await rpc.call<Record<string, unknown>>('chat.clarify', { sessionKey, teamId: c.name })
    pushToast(`chat.clarify 已开卡（会话 ${sessionKey}）：${JSON.stringify(res).slice(0, 120)}`, { tone: 'ok' })
  } catch (e) {
    const reason = e instanceof Error ? e.message : String(e)
    compsError.value = `chat.clarify 失败：${reason}`
    pushToast(`开工问卷打开失败：${reason}`, { tone: 'danger' })
  } finally { compBusy.value = false }
}

async function rerunComp(c: Composition) {
  const roster = (c.members ?? []).map(m => m.brief ? m.role + t('expertCenter.memberSep') + m.brief : m.role).join(t('expertCenter.memberListSep'))
  bgGoal.value = (roster ? t('expertCenter.rerunGoalPrefix', { roster }) : t('expertCenter.rerunGoalOnly')) + c.goal
  await launchBackgroundTeam()
}

// P3 打通：模型/路由变更（本地部署、档案激活、路由保存）与编排 agent 事件
// （orchestrate.run 统一发 started/stopped）→ 专家中心被动刷新，无需手动点刷新。
const rpcUnsubs: Array<() => void> = []
rpcUnsubs.push(
  rpc.on('models.changed', () => void loadAll()),
  rpc.on('agent.started', () => void loadAll()),
  rpc.on('agent.stopped', () => void loadAll()),
)

onMounted(loadAll)
onUnmounted(() => {
  for (const unsub of rpcUnsubs) unsub()
  rpcUnsubs.length = 0
  if (bgTimer) clearInterval(bgTimer)
})
</script>

<style scoped>
.expert-stage { padding: 24px 28px; max-width: 1180px; margin: 0 auto; }
.expert-kicker {
  margin: 0 0 var(--sp-1);
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  letter-spacing: 0.22em;
  text-transform: uppercase;
  color: var(--accent);
}
/* ── 主智能体主视觉 ───────────────────────────────────────────── */
.ma-hero {
  position: relative;
  display: flex;
  gap: var(--sp-4);
  align-items: flex-start;
  margin-top: var(--sp-4);
  padding: 20px;
  border: 1px solid color-mix(in srgb, var(--accent) 32%, var(--hairline));
  border-radius: var(--radius-card);
  background:
    radial-gradient(120% 140% at 0% 0%, color-mix(in srgb, var(--accent) 14%, transparent), transparent 58%),
    var(--card);
}
.ma-hero__mark {
  flex: none;
  width: 56px;
  height: 56px;
  display: grid;
  place-items: center;
  border-radius: var(--radius-md);
  overflow: hidden;
  font-family: var(--font-display);
  font-size: var(--fs-xl);
  font-weight: 700;
  color: color-mix(in srgb, var(--accent) 85%, var(--text));
  background: color-mix(in srgb, var(--accent) 16%, var(--card));
  border: 1px solid color-mix(in srgb, var(--accent) 40%, transparent);
}
.ma-hero__avatar {
  width: 100%;
  height: 100%;
  object-fit: cover;
  border-radius: inherit;
  display: block;
}
.ma-hero__body {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
}
.ma-hero__kicker {
  margin: 0;
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  letter-spacing: 0.2em;
  text-transform: uppercase;
  color: var(--accent);
}
.ma-hero__name {
  margin: 0;
  font-family: var(--font-display);
  font-size: clamp(1.15rem, 0.9rem + 0.7vw, 1.5rem);
  font-weight: 700;
  color: var(--text);
}
.ma-hero__desc {
  margin: 0;
  font-size: var(--fs-sm);
  line-height: 1.6;
  color: var(--text-dim);
  max-width: 62ch;
}
.ma-hero__chips {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
  margin: 2px 0 0;
  padding: 0;
  list-style: none;
}
.ma-chip {
  padding: 3px 9px;
  border-radius: var(--radius-pill);
  font-size: var(--fs-2xs);
  color: var(--text-dim);
  background: color-mix(in srgb, var(--text) 7%, transparent);
  border: 1px solid var(--hairline);
}
.ma-hero__meta {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-3);
  margin: var(--sp-1) 0 0;
  font-size: var(--fs-2xs);
  color: var(--text-muted);
}
.ma-hero__meta code {
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  color: var(--text-dim);
}
.ma-hero__state.is-on { color: var(--ok, var(--accent)); }
.ma-hero__state.is-off { color: var(--danger); }
.ma-hero__actions {
  flex: none;
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  min-width: 132px;
}
.ma-hero--missing { border-color: color-mix(in srgb, var(--danger) 32%, var(--hairline)); }
.ma-persona__text {
  margin: 0;
  padding: var(--sp-3);
  max-height: 340px;
  overflow: auto;
  background: var(--bg);
  border: 1px solid var(--hairline);
  border-radius: var(--radius-sm);
  font-family: var(--font-mono, monospace);
  font-size: var(--fs-2xs);
  line-height: 1.7;
  white-space: pre-wrap;
  word-break: break-word;
  color: var(--text-dim);
}
.ma-skeleton {
  background: linear-gradient(
    90deg,
    color-mix(in srgb, var(--text) 6%, transparent),
    color-mix(in srgb, var(--text) 13%, transparent),
    color-mix(in srgb, var(--text) 6%, transparent)
  );
  background-size: 200% 100%;
  animation: ma-shimmer var(--dur-ambient-1400) ease-in-out infinite;
}
.ma-skeleton--line {
  height: 12px;
  border-radius: var(--radius-sm);
  margin: var(--sp-1) 0;
}
.ma-skeleton--title { height: 20px; }
@keyframes ma-shimmer {
  from { background-position: 200% 0; }
  to { background-position: -200% 0; }
}
.expert-item__id {
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  color: var(--text-muted);
}
.expert-item.is-main { border-color: color-mix(in srgb, var(--accent) 45%, var(--hairline)); }
.ma-sr {
  position: absolute;
  width: 1px;
  height: 1px;
  padding: 0;
  margin: -1px;
  overflow: hidden;
  clip: rect(0 0 0 0);
  white-space: nowrap;
  border: 0;
}
@media (max-width: 767.98px) {
  .ma-hero { flex-wrap: wrap; }
  .ma-hero__actions { flex-direction: row; flex-wrap: wrap; min-width: 0; width: 100%; }
}
@media (prefers-reduced-motion: reduce) {
  .ma-skeleton { animation: none; }
}

.expert-constellation {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
}
.expert-constellation__node {
  padding: 5px 11px;
  border-radius: var(--radius-pill);
  border: 1px solid color-mix(in srgb, var(--accent) 25%, var(--hairline));
  background: color-mix(in srgb, var(--accent) 8%, var(--card));
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  letter-spacing: 0.12em;
  text-transform: uppercase;
  color: var(--text-muted);
  animation: expert-node-in var(--dur-enter) var(--ease-out) both;
}
.expert-constellation__node:nth-child(1) { animation-delay: 40ms; }
.expert-constellation__node:nth-child(2) { animation-delay: 80ms; }
.expert-constellation__node:nth-child(3) { animation-delay: 120ms; }
.expert-constellation__node:nth-child(4) { animation-delay: 160ms; }
.expert-constellation__node:nth-child(5) { animation-delay: 200ms; }
.expert-constellation__node:nth-child(6) { animation-delay: 240ms; }
.expert-constellation__node:nth-child(7) { animation-delay: 280ms; }
@keyframes expert-node-in {
  from { opacity: 0; transform: translateY(6px); }
  to { opacity: 1; transform: translateY(0); }
}
.expert-error { margin: var(--sp-3) 0; padding: var(--sp-3) var(--sp-4); background: color-mix(in srgb, var(--danger) 10%, var(--card)); border: 1px solid color-mix(in srgb, var(--danger) 30%, transparent); border-radius: var(--radius-sm); color: var(--danger); font-size: var(--fs-xs); }
.expert-card {
  margin-top: var(--sp-4);
  padding: var(--sp-4);
  background:
    linear-gradient(150deg, color-mix(in srgb, var(--accent) 7%, transparent), transparent 46%),
    var(--card);
  border: 1px solid var(--hairline);
  border-radius: var(--radius-card);
}
.expert-card__title { font-family: var(--font-display); font-size: var(--fs-sm); font-weight: 700; margin-bottom: var(--sp-3); }
.expert-pills { display: flex; flex-wrap: wrap; gap: var(--sp-2); }
.expert-pill { padding: var(--sp-1) var(--sp-3); border-radius: 999px; background: color-mix(in srgb, var(--text) 8%, var(--card)); font-size: var(--fs-xs); }
.expert-pill--accent { color: var(--accent); }
.expert-pills--swarm { margin-top: var(--sp-3); }
.expert-field { display: flex; flex-direction: column; gap: var(--sp-1); font-size: var(--fs-2xs); color: var(--text-dim); }
.expert-input { width: 120px; padding: 7px 9px; border: 1px solid var(--border-strong); border-radius: var(--radius-sm); background: var(--bg); color: var(--text); font-size: var(--fs-xs); }
.expert-input--wide { flex: 1; min-width: 260px; width: auto; }
.expert-team { margin-top: var(--sp-3); border-top: 1px solid var(--hairline); padding-top: var(--sp-3); }
.expert-team__head { font-size: var(--fs-xs); font-weight: 600; margin-bottom: var(--sp-2); }
.expert-team ul { margin: 0; padding-left: var(--sp-4); font-size: var(--fs-xs); color: var(--text-dim); }
.expert-team pre { margin: var(--sp-2) 0 0; padding: var(--sp-3); background: var(--bg); border: 1px solid var(--hairline); border-radius: var(--radius-sm); font-family: var(--font-mono, monospace); font-size: var(--fs-2xs); white-space: pre-wrap; word-break: break-all; max-height: 320px; overflow: auto; }
.expert-note--err { color: var(--danger); }
.expert-textarea { flex-basis: 100%; width: 100%; min-height: 64px; padding: var(--sp-2) var(--sp-3); border: 1px solid var(--border-strong); border-radius: var(--radius-sm); background: var(--bg); color: var(--text); font-size: var(--fs-xs); resize: vertical; font-family: var(--font-mono, monospace); }
.expert-comp { display: flex; gap: var(--sp-3); align-items: center; padding: 7px 0; border-bottom: 1px solid var(--hairline); font-size: var(--fs-xs); }
.expert-comp b { min-width: 110px; color: var(--accent); }
.expert-comp__actions { margin-left: auto; display: flex; gap: var(--sp-2); }
.expert-note { margin: var(--sp-3) 0 0; font-size: var(--fs-xs); color: var(--text-dim); }
.expert-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(250px, 1fr)); gap: var(--sp-3); }
.expert-item { display: flex; flex-direction: column; gap: var(--sp-1); padding: var(--sp-3); background: var(--bg); border: 1px solid var(--hairline); border-radius: var(--radius-sm); }
.expert-item b { font-size: var(--fs-xs); color: var(--accent); }
.expert-item__meta { display: flex; gap: var(--sp-2); }
.expert-tag { font-style: normal; font-size: var(--fs-2xs); padding: 2px 7px; border-radius: 999px; background: color-mix(in srgb, var(--accent) 15%, var(--card)); color: var(--accent); }
.expert-tag--dim { background: var(--bg-hover); color: var(--text-dim); }
.expert-item__desc { font-size: var(--fs-2xs); color: var(--text-dim); word-break: break-all; }
.expert-item__playbook { font-size: var(--fs-2xs); color: var(--text-dim); }
.expert-item__cite { align-self: flex-start; margin-top: 2px; }
.expert-note--ok { color: var(--ok, var(--accent)); }
.expert-list { margin: 0; padding-left: var(--sp-4); font-size: var(--fs-xs); color: var(--text-dim); line-height: 1.9; }
.expert-form { display: flex; gap: var(--sp-3); align-items: flex-end; flex-wrap: wrap; }
</style>