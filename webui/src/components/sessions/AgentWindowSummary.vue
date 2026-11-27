<template>
  <section class="agent-window" :aria-label="t('sessions.agentWindow.ariaLabel')">
    <h2 class="agent-window__title">{{ t('sessions.agentWindow.title') }}</h2>
    <div class="agent-window__rows">
      <component
        :is="row.interactive ? 'button' : 'div'"
        v-for="(row, index) in rows"
        :key="index"
        v-bind="row.interactive ? { type: 'button' } : {}"
        class="agent-window__row"
        :class="{
          'agent-window__row--live': row.live,
          'agent-window__row--active': row.active,
          'agent-window__row--muted': !row.interactive,
        }"
        :aria-pressed="row.interactive && row.pressable ? row.active : undefined"
        @click="onRowClick(index, row)"
      >
        <span class="agent-window__mark" aria-hidden="true">
          <svg viewBox="0 0 16 16" width="16" height="16" focusable="false">
            <circle cx="8" cy="8" r="8" fill="currentColor" />
            <path
              d="M4.6 8.3 6.9 10.5 11.5 5.7"
              fill="none"
              stroke="var(--bg-surface)"
              stroke-width="1.8"
              stroke-linecap="round"
              stroke-linejoin="round"
            />
          </svg>
        </span>
        <span class="agent-window__text">
          <span class="agent-window__lead">{{ row.lead }}</span>
          <span v-if="row.detail" class="agent-window__detail">{{ row.detail }}</span>
        </span>
      </component>
    </div>
  </section>
</template>

<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'

export interface AgentWindowSshState {
  /** `unavailable` 是能力/请求失败；`ready` 表示台账已读到（hosts 可能是 0）。 */
  status: 'unavailable' | 'ready'
  hosts: number
  /** 有探测记录的主机数（本地记忆，不是实时探测）。 */
  probed: number
  /** 最近一次探测成功的主机数。 */
  ok: number
}

const { t } = useI18n()

const props = defineProps<{
  runningCount: number
  queuedCount: number
  approvalCount: number
  /** 已格式化的成本后缀（如 `$1.24 today`）；null 表示不可用，不显示。 */
  costText: string | null
  /** null = 项目数据不可用（未加载/失败/无能力），不得用 0 冒充。 */
  projectCount: number | null
  /** 会话实际绑定的去重根目录数（projectPaths）。 */
  rootCount: number | null
  multiRootTaskCount: number | null
  ssh: AgentWindowSshState | null
  runningFilterActive: boolean
  groupByProject: boolean
}>()

const emit = defineEmits<{
  'filter-running': []
  'toggle-group': []
  'open-ssh': []
}>()

interface SummaryRow {
  lead: string
  detail: string
  interactive: boolean
  /** 该行是否有「开/关」语义（aria-pressed）；导航型行没有。 */
  pressable: boolean
  active: boolean
  live: boolean
}

const rows = computed<SummaryRow[]>(() => [runningRow(), crossProjectRow(), sshRow()])

function onRowClick(index: number, row: SummaryRow): void {
  if (!row.interactive) return
  if (index === 0) emit('filter-running')
  else if (index === 1) emit('toggle-group')
  else if (index === 2) emit('open-ssh')
}

function runningRow(): SummaryRow {
  const parts: string[] = []
  if (props.runningCount > 0) {
    parts.push(t('sessions.agentWindow.running', { count: props.runningCount }))
    if (props.queuedCount > 0) parts.push(t('sessions.agentWindow.queued', { count: props.queuedCount }))
  } else {
    parts.push(t('sessions.agentWindow.idle'))
  }
  if (props.approvalCount > 0) {
    parts.push(t('sessions.agentWindow.approvals', { count: props.approvalCount }))
  }
  if (props.costText) parts.push(props.costText)
  return {
    lead: t('sessions.agentWindow.runningLead'),
    detail: parts.join(' · '),
    interactive: true,
    pressable: true,
    active: props.runningFilterActive,
    live: props.runningCount > 0,
  }
}

function crossProjectRow(): SummaryRow {
  const projectCount = props.projectCount
  const rootCount = props.rootCount
  const multiRoot = props.multiRootTaskCount
  if (projectCount == null || rootCount == null || multiRoot == null) {
    return {
      lead: t('sessions.agentWindow.crossLead'),
      detail: t('sessions.agentWindow.projectsUnavailable'),
      interactive: false,
      pressable: false,
      active: false,
      live: false,
    }
  }
  const parts = [
    t('sessions.agentWindow.projects', { count: projectCount }),
    t('sessions.agentWindow.roots', { count: rootCount }),
    multiRoot > 0
      ? t('sessions.agentWindow.multiRoot', { count: multiRoot })
      : t('sessions.agentWindow.multiRootNone'),
  ]
  return {
    lead: t('sessions.agentWindow.crossLead'),
    detail: parts.join(' · '),
    interactive: projectCount > 0,
    pressable: true,
    active: props.groupByProject,
    live: false,
  }
}

function sshRow(): SummaryRow {
  const ssh = props.ssh
  if (!ssh || ssh.status === 'unavailable') {
    return {
      lead: t('sessions.agentWindow.sshLead'),
      detail: t('sessions.agentWindow.sshUnavailable'),
      interactive: false,
      pressable: false,
      active: false,
      live: false,
    }
  }
  let detail: string
  if (ssh.hosts === 0) detail = t('sessions.agentWindow.sshNoHosts')
  else if (ssh.probed === 0) detail = t('sessions.agentWindow.sshUnprobed', { count: ssh.hosts })
  else detail = [
    t('sessions.agentWindow.sshHosts', { count: ssh.hosts }),
    t('sessions.agentWindow.sshProbed', { ok: ssh.ok, count: ssh.probed }),
  ].join(' · ')
  return {
    lead: t('sessions.agentWindow.sshLead'),
    detail,
    interactive: true,
    pressable: false,
    active: false,
    live: ssh.ok > 0,
  }
}
</script>

<style scoped>
/* 排版本体对齐 415×166 卖点卡的读数：20px/700 标题、22px 行高、
   标题到首行 36px、行节距 28px、16px 实心圆勾、图标与文字 10px、
   正文 14px、零边框零阴影。容器宽度用 clamp，不钉死 415（原图是裁剪）。 */
.agent-window {
  display: flex;
  flex-direction: column;
  margin: 0;
  max-width: clamp(360px, 42ch, 560px);
  padding: 0;
}

.agent-window__title {
  color: var(--text);
  font-family: var(--font-sans);
  font-size: var(--fs-lg);
  font-weight: 700;
  letter-spacing: 0;
  line-height: 22px;
  margin: 0;
}

.agent-window__rows {
  display: flex;
  flex-direction: column;
  margin-top: var(--sp-6);
}

.agent-window__row {
  align-items: center;
  background: transparent;
  border: 0;
  border-radius: var(--radius-sm);
  color: var(--text-dim);
  cursor: pointer;
  display: flex;
  gap: 10px;
  margin: 0;
  min-height: 28px;
  padding: 6px 6px 6px 5px;
  text-align: left;
  width: 100%;
}

.agent-window__row--muted {
  cursor: default;
}

.agent-window__row:focus-visible {
  box-shadow: var(--focus-ring);
  outline: none;
}

.agent-window__mark {
  color: var(--text-dim);
  display: inline-flex;
  flex: 0 0 auto;
}

.agent-window__row--live .agent-window__mark {
  color: var(--text-muted);
}

.agent-window__text {
  display: flex;
  flex-wrap: wrap;
  font-size: 14px;
  gap: 0 4px;
  line-height: 16px;
  min-width: 0;
}

.agent-window__lead {
  color: var(--text-muted);
  font-weight: 500;
  white-space: nowrap;
}

.agent-window__detail {
  color: var(--text-dim);
  font-variant-numeric: tabular-nums;
}

.agent-window__row:not(.agent-window__row--muted):hover .agent-window__lead,
.agent-window__row:not(.agent-window__row--muted):hover .agent-window__detail {
  color: var(--text);
}

.agent-window__row--live .agent-window__detail {
  color: var(--text-muted);
}

.agent-window__row--active .agent-window__lead {
  color: var(--accent);
}

@media (prefers-reduced-motion: reduce) {
  .agent-window__row {
    transition: none;
  }
}
</style>
