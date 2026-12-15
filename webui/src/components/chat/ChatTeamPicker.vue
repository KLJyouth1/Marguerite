<!-- 团队/专家团选择面板（可多选、可取消）。
     设计要点（用户反馈）：旧实现只能单选，且点击已选项不会取消 —— 选了团队就无法回到
     「不编排」；也没有多选，无法同时启用「全栈工程 + 安全合规」这类组合。
     现在：
       · 点击已选项 = 取消该团队；
       · 支持多选，后端把所选团队的名册合并、按角色去重后执行；
       · 面板底部给出「已选 N 个」与「全部取消」。 -->
<script setup lang="ts">
import { computed, nextTick, ref, watch } from 'vue'
import Icon from '@/components/Icon.vue'
import ContentSheet from '@/components/chat/ContentSheet.vue'
import { useI18n } from 'vue-i18n'
import { useRpcStore } from '@/stores/rpc'
import { EXPERT_TEAMS, MAX_ORCHESTRATION_TEAMS } from '@/composables/chat/orchestration'

const props = defineProps<{
  open: boolean
  /** 当前已选团队 id（team.compositions.list 的 id/name 或 EXPERT_TEAMS 的 id）。 */
  teams: string[]
}>()

const emit = defineEmits<{
  'update:open': [value: boolean]
  toggleTeam: [id: string]
  clearTeams: []
}>()

const { t } = useI18n()
const rpc = useRpcStore()

interface TeamComposition {
  id?: string
  name: string
  label?: string
  goal?: string
  members?: Array<{ role?: string; brief?: string }>
}

interface ContractGate {
  judge: string
  criteria: string[]
}

interface SeatContract {
  role: string
  mission: string
  not_doing: string[]
  tools: string[]
  deliverables: string[]
  acceptance: ContractGate
  escalation: {
    owner: string
    triggers: string[]
    to_human: string[]
  }
}

interface TeamContract {
  id: string
  name: string
  mode: string
  goal: string
  gate: ContractGate
  seats: SeatContract[]
}

const customTeams = ref<TeamComposition[]>([])
const contracts = ref<TeamContract[]>([])
const contractsError = ref(false)
const detailTeam = ref<TeamContract | null>(null)
const contractOpen = ref(false)
let compositionLoaded = false
let contractsLoaded = false

function loadCompositions() {
  if (compositionLoaded || !rpc.supportsMethod('team.compositions.list')) return
  compositionLoaded = true
  rpc.call<{ items?: TeamComposition[]; compositions?: TeamComposition[] }>('team.compositions.list', {})
    .then((res) => {
      // 后端字段是 `items`（旧前端误读 `compositions`，导致自定义团队永远为空）。
      const list = Array.isArray(res?.items)
        ? res.items
        : (Array.isArray(res?.compositions) ? res.compositions : [])
      customTeams.value = list
    })
    .catch(() => {
      // 静默降级：仅显示专家团，不影响编排入口。
    })
}

function loadContracts() {
  if (contractsLoaded || !rpc.supportsMethod('teams.contracts.list')) return
  contractsLoaded = true
  rpc.call<{ ok?: boolean; items?: TeamContract[] }>('teams.contracts.list', {})
    .then((res) => {
      contracts.value = Array.isArray(res?.items)
        ? res.items.filter(item => item && typeof item.id === 'string' && Array.isArray(item.seats))
        : []
      contractsError.value = false
    })
    .catch((error) => {
      contractsError.value = true
      console.error('Failed to load team contracts', error)
    })
}

function loadTeams() {
  loadCompositions()
  loadContracts()
}

// 面板首次打开时载入一次（避免常驻 RPC）。
// 注意必须 watch：组件在面板关闭时就已挂载，只在 setup 里判断 `props.open`
// 会让自定义团队永远为空（真机表现为「自定义团队」分组从不出现）。
if (props.open) loadTeams()
watch(
  () => props.open,
  (open) => {
    if (open) loadTeams()
  },
)

const selected = computed(() => new Set(props.teams))
/** 达到上限后只禁用「未选中」项：已选项仍可点击取消，否则用户会被锁死。 */
const atTeamLimit = computed(() => props.teams.length >= MAX_ORCHESTRATION_TEAMS)

function teamKey(item: TeamComposition): string {
  return item.id || item.name
}

function contractFor(id: string): TeamContract | undefined {
  return contracts.value.find(contract => contract.id === id)
}

function openContract(id: string) {
  detailTeam.value = contractFor(id) ?? null
  contractOpen.value = detailTeam.value !== null
}

function closeContract() {
  contractOpen.value = false
  void nextTick(() => {
    detailTeam.value = null
  })
}

function toggle(key: string) {
  emit('toggleTeam', key)
}
</script>

<template>
  <div v-if="open" class="orch-popover" role="dialog" :aria-label="t('chat.orchestration.teamTitle')">
    <div class="orch-popover__head">
      <Icon name="boxes" :size="14" />
      <span>{{ t('chat.orchestration.teamTitle') }}</span>
      <span v-if="teams.length" class="orch-popover__count">
        {{ t('chat.orchestration.teamSelected', { n: teams.length }) }}
      </span>
    </div>
    <div class="orch-popover__body">
      <p class="orch-popover__hint orch-popover__hint--top">
        {{ t('chat.orchestration.teamMultiHint', { max: MAX_ORCHESTRATION_TEAMS }) }}
      </p>
      <p v-if="atTeamLimit" class="orch-popover__hint orch-popover__hint--limit" role="status">
        {{ t('chat.orchestration.teamLimitReached', { max: MAX_ORCHESTRATION_TEAMS }) }}
      </p>
      <p
        v-if="contractsError"
        class="orch-popover__hint orch-popover__hint--error"
        data-testid="team-contract-load-error"
        role="alert"
      >
        {{ t('chat.orchestration.contractLoadFailed') }}
      </p>

      <p class="orch-popover__section" v-if="customTeams.length">
        {{ t('chat.orchestration.customTeamsTitle') }}
        <span class="orch-popover__count">{{ customTeams.length }}</span>
      </p>
      <button
        v-for="item in customTeams"
        :key="`custom-${teamKey(item)}`"
        type="button"
        class="orch-option orch-team"
        :class="{ 'is-on': selected.has(teamKey(item)) }"
        :aria-pressed="selected.has(teamKey(item)) ? 'true' : 'false'"
        :disabled="atTeamLimit && !selected.has(teamKey(item))"
        :title="atTeamLimit && !selected.has(teamKey(item)) ? t('chat.orchestration.teamLimitReached', { max: MAX_ORCHESTRATION_TEAMS }) : undefined"
        @click="toggle(teamKey(item))"
      >
        <span class="orch-option__check" aria-hidden="true">
          <Icon v-if="selected.has(teamKey(item))" name="check" :size="12" />
        </span>
        <span class="orch-option__copy">
          <strong>{{ item.label || item.name }}</strong>
          <small v-if="item.goal">{{ item.goal }}</small>
          <small v-if="item.members?.length">
            {{ t('chat.orchestration.runMemberCount', { n: item.members.length }) }}
          </small>
        </span>
      </button>

      <p class="orch-popover__section">
        {{ t('chat.orchestration.expertTeamsTitle') }}
        <span class="orch-popover__count">{{ EXPERT_TEAMS.length }}</span>
      </p>
      <div
        v-for="item in EXPERT_TEAMS"
        :key="item.id"
        class="orch-team-item"
      >
        <button
          type="button"
          class="orch-option orch-team"
          :class="{ 'is-on': selected.has(item.id) }"
          :aria-pressed="selected.has(item.id) ? 'true' : 'false'"
          :disabled="atTeamLimit && !selected.has(item.id)"
          :title="atTeamLimit && !selected.has(item.id) ? t('chat.orchestration.teamLimitReached', { max: MAX_ORCHESTRATION_TEAMS }) : undefined"
          @click="toggle(item.id)"
        >
          <span class="orch-option__check" aria-hidden="true">
            <Icon v-if="selected.has(item.id)" name="check" :size="12" />
          </span>
          <span class="orch-option__copy">
            <strong>{{ item.label }}</strong>
            <template v-if="contractFor(item.id)">
              <small>{{ contractFor(item.id)?.goal }}</small>
              <small>{{ t('chat.orchestration.runMemberCount', { n: contractFor(item.id)?.seats.length ?? 0 }) }}</small>
            </template>
          </span>
        </button>
        <button
          v-if="contractFor(item.id)"
          :data-testid="`team-contract-details-${item.id}`"
          type="button"
          class="orch-contract-details"
          :title="t('chat.orchestration.contractView', { team: item.label })"
          :aria-label="t('chat.orchestration.contractView', { team: item.label })"
          @click="openContract(item.id)"
        >
          <Icon name="listChecks" :size="14" />
        </button>
      </div>

      <div class="orch-popover__foot">
        <span v-if="!teams.length" class="orch-popover__foot-hint">
          {{ t('chat.orchestration.teamNone') }}
        </span>
        <button
          v-else
          type="button"
          class="orch-popover__clear"
          @click="emit('clearTeams')"
        >
          {{ t('chat.orchestration.teamClear') }}
        </button>
      </div>
    </div>
  </div>
  <ContentSheet
    v-if="detailTeam"
    :open="contractOpen"
    :label="detailTeam.name"
    @close="closeContract"
  >
    <template #header>
      <strong>{{ detailTeam.name }}</strong>
    </template>
    <section class="team-contract-detail">
      <header class="team-contract-detail__intro">
        <span class="team-contract-detail__eyebrow">{{ t('chat.orchestration.contractDetails') }}</span>
        <h2>{{ detailTeam.name }}</h2>
        <p class="team-contract-detail__mode">{{ detailTeam.mode }}</p>
        <p>{{ detailTeam.goal }}</p>
      </header>

      <section class="team-contract-detail__section">
        <h3>{{ t('chat.orchestration.contractCriteria') }}</h3>
        <p><strong>{{ t('chat.orchestration.contractJudge') }}：</strong>{{ detailTeam.gate.judge }}</p>
        <ul>
          <li v-for="criterion in detailTeam.gate.criteria" :key="criterion">{{ criterion }}</li>
        </ul>
      </section>

      <section class="team-contract-detail__section">
        <h3>{{ t('chat.orchestration.contractSeats', { n: detailTeam.seats.length }) }}</h3>
        <article v-for="seat in detailTeam.seats" :key="seat.role" class="team-contract-detail__seat">
          <h4>{{ seat.role }}</h4>
          <p><strong>{{ t('chat.orchestration.contractMission') }}：</strong>{{ seat.mission }}</p>

          <h5>{{ t('chat.orchestration.contractNotDoing') }}</h5>
          <ul>
            <li v-for="item in seat.not_doing" :key="item">{{ item }}</li>
          </ul>

          <h5>{{ t('chat.orchestration.contractTools') }}</h5>
          <p>{{ seat.tools.join('、') }}</p>
          <p class="team-contract-detail__hint">{{ t('chat.orchestration.contractToolsHint') }}</p>

          <h5>{{ t('chat.orchestration.contractDeliverables') }}</h5>
          <ul>
            <li v-for="item in seat.deliverables" :key="item">{{ item }}</li>
          </ul>

          <h5>{{ t('chat.orchestration.contractAcceptance') }}</h5>
          <p><strong>{{ t('chat.orchestration.contractJudge') }}：</strong>{{ seat.acceptance.judge }}</p>
          <ul>
            <li v-for="item in seat.acceptance.criteria" :key="item">{{ item }}</li>
          </ul>

          <h5>{{ t('chat.orchestration.contractEscalation') }}</h5>
          <p><strong>{{ t('chat.orchestration.contractEscalationOwner') }}：</strong>{{ seat.escalation.owner }}</p>
          <p><strong>{{ t('chat.orchestration.contractEscalationTriggers') }}：</strong>{{ seat.escalation.triggers.join('；') }}</p>
          <p><strong>{{ t('chat.orchestration.contractEscalationHuman') }}：</strong>{{ seat.escalation.to_human.join('；') }}</p>
        </article>
      </section>
    </section>
  </ContentSheet>
</template>

<style scoped>
.orch-popover {
  position: absolute;
  right: 0;
  bottom: calc(100% + 6px);
  width: min(320px, calc(100vw - 32px));
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-md);
  background: var(--bg-elevated, var(--bg-surface));
  box-shadow: var(--shadow-xl);
  z-index: 40;
  overflow: hidden;
}
.orch-popover__head {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  padding: var(--sp-2) var(--sp-3);
  border-bottom: 1px solid var(--border);
  color: var(--text-dim);
  font-size: var(--fs-xs);
  font-weight: 700;
  letter-spacing: 0.02em;
}
.orch-popover__body {
  padding: var(--sp-3) var(--sp-3) var(--sp-3);
  max-height: min(520px, calc(100dvh - 14rem));
  overflow-y: auto;
  overscroll-behavior: contain;
  scrollbar-width: thin;
  scrollbar-color: var(--border-strong) transparent;
}
.orch-popover__section {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--sp-2);
  margin: var(--sp-2) 0 var(--sp-1);
  color: var(--text-dim);
  font-size: var(--fs-xs);
  font-weight: 600;
}
.orch-popover__count {
  color: var(--text-dim);
  font-weight: 500;
  font-variant-numeric: tabular-nums;
}
.orch-option {
  display: flex;
  align-items: flex-start;
  gap: var(--sp-2);
  width: 100%;
  padding: 7px 8px;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-muted);
  font: inherit;
  text-align: left;
  cursor: pointer;
  transition:
    border-color var(--dur-fast) var(--ease-standard),
    background var(--dur-fast) var(--ease-standard),
    color var(--dur-fast) var(--ease-standard);
}
.orch-option + .orch-option {
  margin-top: var(--sp-2);
}
.orch-option:hover,
.orch-option:focus-visible {
  outline: 0;
  border-color: color-mix(in srgb, var(--accent) 45%, var(--border));
  background: var(--bg-hover);
}
.orch-option.is-on {
  border-color: var(--accent);
  background: color-mix(in srgb, var(--accent) 9%, transparent);
  color: var(--text);
}
.orch-option:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}
.orch-option:disabled:hover {
  border-color: var(--border);
  background: transparent;
}
.orch-option__check {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex: 0 0 18px;
  width: 18px;
  height: 18px;
  margin-top: 1px;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-sm);
  color: var(--accent);
}
.orch-option.is-on .orch-option__check {
  border-color: var(--accent);
  background: var(--accent);
  color: var(--bg-surface);
}
.orch-option__copy {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}
.orch-option__copy strong {
  color: var(--text);
  font-size: var(--fs-sm);
  font-weight: 650;
}
.orch-option__copy small {
  color: var(--text-dim);
  font-size: var(--fs-xs);
  line-height: 1.4;
}
.orch-team-item {
  display: flex;
  align-items: stretch;
  gap: var(--sp-1);
}
.orch-team-item + .orch-team-item {
  margin-top: var(--sp-2);
}
.orch-contract-details {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex: 0 0 30px;
  width: 30px;
  padding: 0;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-dim);
  cursor: pointer;
}
.orch-contract-details:hover,
.orch-contract-details:focus-visible {
  outline: 0;
  border-color: color-mix(in srgb, var(--accent) 45%, var(--border));
  background: var(--bg-hover);
  color: var(--text);
}
.team-contract-detail {
  width: 100%;
  overflow-y: auto;
  overscroll-behavior: contain;
  scrollbar-width: thin;
  color: var(--text-muted);
  font-size: var(--fs-sm);
  line-height: 1.6;
}
.team-contract-detail__intro {
  padding: var(--sp-5);
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-elevated, var(--bg-surface));
}
.team-contract-detail__eyebrow {
  color: var(--accent);
  font-size: var(--fs-xs);
  font-weight: 700;
  letter-spacing: 0.06em;
}
.team-contract-detail h2,
.team-contract-detail h3,
.team-contract-detail h4,
.team-contract-detail h5,
.team-contract-detail p {
  margin: 0;
}
.team-contract-detail h2 {
  margin-top: var(--sp-1);
  color: var(--text);
  font-size: var(--fs-xl);
}
.team-contract-detail .team-contract-detail__mode {
  margin-top: var(--sp-1);
  color: var(--accent);
  font-size: var(--fs-xs);
}
.team-contract-detail__section {
  margin-top: var(--sp-4);
  padding: var(--sp-4);
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-surface);
}
.team-contract-detail h3 {
  margin-bottom: var(--sp-3);
  color: var(--text);
  font-size: var(--fs-md);
}
.team-contract-detail h4 {
  color: var(--text);
  font-size: var(--fs-md);
}
.team-contract-detail h5 {
  margin-top: var(--sp-3);
  color: var(--text);
  font-size: var(--fs-xs);
  font-weight: 700;
}
.team-contract-detail__seat + .team-contract-detail__seat {
  margin-top: var(--sp-4);
  padding-top: var(--sp-4);
  border-top: 1px solid var(--border);
}
.team-contract-detail ul {
  margin: var(--sp-2) 0 0;
  padding-left: 1.25rem;
}
.team-contract-detail .team-contract-detail__hint {
  margin-top: var(--sp-1);
  color: var(--text-dim);
  font-size: var(--fs-xs);
}
.orch-popover__hint {
  margin: var(--sp-3) 0 0;
  padding-top: var(--sp-2);
  border-top: 1px solid var(--border);
  color: var(--text-dim);
  font-size: var(--fs-xs);
  line-height: 1.5;
}
.orch-popover__hint--top {
  margin: 0 0 var(--sp-1);
  padding: 0;
  border-top: 0;
}
.orch-popover__hint--limit {
  margin: 0 0 var(--sp-2);
  padding: var(--sp-2) var(--sp-2);
  border: 1px solid color-mix(in srgb, var(--warn) 40%, var(--border));
  border-radius: var(--radius-sm);
  color: var(--warn);
}
.orch-popover__hint--error {
  margin: 0 0 var(--sp-2);
  padding: var(--sp-2) var(--sp-2);
  border: 1px solid color-mix(in srgb, var(--danger) 40%, var(--border));
  border-radius: var(--radius-sm);
  color: var(--danger);
}
.orch-popover__foot {
  display: flex;
  justify-content: flex-end;
  margin-top: var(--sp-3);
  padding-top: var(--sp-2);
  border-top: 1px solid var(--border);
}
.orch-popover__foot-hint {
  color: var(--text-dim);
  font-size: var(--fs-xs);
}
.orch-popover__clear {
  padding: var(--sp-1) var(--sp-3);
  border: 1px solid var(--border);
  border-radius: var(--radius-pill);
  background: transparent;
  color: var(--text-muted);
  font-size: var(--fs-xs);
  cursor: pointer;
}
.orch-popover__clear:hover,
.orch-popover__clear:focus-visible {
  outline: 0;
  border-color: color-mix(in srgb, var(--accent) 45%, var(--border));
  color: var(--text);
}
</style>
