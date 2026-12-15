<!-- BlueprintCard — W2 蓝图门卡片（core/src/governance/blueprint.rs 的台账视图）。
     渲染一份蓝图的骨架（目标/步骤/约束/验收/风险）与状态机；approve/reject/revise
     经 emits 交由宿主调用后端 RPC 后回填 props。批准不是永久的：revise 会让
     批准失效回到 draft（后端强校验），卡片如实标注当前状态。 -->
<script setup lang="ts">
import { computed } from 'vue'
import Icon from '@/components/Icon.vue'
import { t } from '@/i18n'
import type { IconName } from '@/utils/icons'
import type { Blueprint } from '@/api/governance'

const props = defineProps<{
  blueprint: Blueprint | null
  busy?: boolean
}>()

const emit = defineEmits<{
  (e: 'approve', id: string): void
  (e: 'reject', id: string): void
  (e: 'revise', payload: { id: string; note: string }): void
}>()

const title = computed(() => String(t('agentGovernance.blueprint.title')))

const STATUS_ICON: Record<string, IconName> = {
  draft: 'clock',
  needs_revision: 'clock',
  approved: 'check',
  rejected: 'alertTriangle',
}

const status = computed(() => props.blueprint?.status ?? 'draft')
const statusIcon = computed<IconName>(() => STATUS_ICON[status.value] ?? 'clock')
const statusClass = computed(() =>
  status.value === 'approved' ? 'ok' : status.value === 'rejected' ? 'bad' : 'partial',
)
const statusLabel = computed(() => String(t(`agentGovernance.blueprint.status.${status.value}`)))

const canApprove = computed(
  () =>
    props.blueprint != null &&
    !props.busy &&
    (status.value === 'draft' || status.value === 'needs_revision'),
)
// 契约（BlueprintCard.test.ts）：批准后仍可 Reject（撤销批准），只有已拒绝才不再出现 Reject。
const canReject = computed(() => props.blueprint != null && !props.busy && status.value !== 'rejected')
const canRevise = computed(() => props.blueprint != null && !props.busy)

function act(action: 'approve' | 'reject') {
  if (!props.blueprint) return
  if (action === 'approve') emit('approve', props.blueprint.id)
  else emit('reject', props.blueprint.id)
}

/** 修订必须带说明（后端强校验）：这里用浏览器内置的轻量输入收集 note。 */
function revise() {
  if (!props.blueprint || props.busy) return
  const note = window.prompt(String(t('agentGovernance.blueprint.revise'))) ?? ''
  if (note.trim()) emit('revise', { id: props.blueprint.id, note: note.trim() })
}
</script>

<template>
  <section
    v-if="blueprint"
    class="bp-card"
    :class="`bp-card--${statusClass}`"
    role="region"
    :aria-label="title"
  >
    <header class="bp-card__head">
      <Icon name="shield" :size="15" aria-hidden="true" />
      <h3 class="bp-card__title">{{ title }}</h3>
      <span class="bp-card__version">v{{ blueprint.version }}</span>
      <span class="bp-card__status" :class="`bp-card__status--${statusClass}`">
        <Icon :name="statusIcon" :size="12" aria-hidden="true" />
        {{ statusLabel }}
      </span>
    </header>

    <p class="bp-card__goal">
      <span class="bp-card__label">{{ t('agentGovernance.blueprint.goal') }}</span>
      {{ blueprint.goal }}
    </p>

    <ol v-if="blueprint.steps.length" class="bp-card__steps">
      <li v-for="step in blueprint.steps" :key="step.title" class="bp-card__step">
        <span class="bp-card__step-title">{{ step.title }}</span>
        <span class="bp-card__step-detail">{{ step.detail }}</span>
      </li>
    </ol>

    <dl v-if="blueprint.constraints.length" class="bp-card__list">
      <dt>{{ t('agentGovernance.blueprint.constraints') }}</dt>
      <dd v-for="item in blueprint.constraints" :key="item">{{ item }}</dd>
    </dl>
    <dl v-if="blueprint.acceptance.length" class="bp-card__list">
      <dt>{{ t('agentGovernance.blueprint.acceptance') }}</dt>
      <dd v-for="item in blueprint.acceptance" :key="item">{{ item }}</dd>
    </dl>
    <dl v-if="blueprint.risks.length" class="bp-card__list">
      <dt>{{ t('agentGovernance.blueprint.risks') }}</dt>
      <dd v-for="item in blueprint.risks" :key="item">{{ item }}</dd>
    </dl>

    <footer class="bp-card__actions">
      <button
        v-if="canApprove"
        type="button"
        class="bp-card__btn bp-card__btn--primary"
        :disabled="busy"
        @click="act('approve')"
      >
        {{ t('agentGovernance.blueprint.approve') }}
      </button>
      <button
        v-if="canReject"
        type="button"
        class="bp-card__btn"
        :disabled="busy"
        @click="act('reject')"
      >
        {{ t('agentGovernance.blueprint.reject') }}
      </button>
      <button
        v-if="canRevise"
        type="button"
        class="bp-card__btn bp-card__btn--ghost"
        :disabled="busy"
        @click="revise"
      >
        {{ t('agentGovernance.blueprint.revise') }}
      </button>
    </footer>
  </section>
</template>

<style scoped>
.bp-card {
  display: grid;
  gap: var(--sp-2);
  padding: var(--sp-3);
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-surface);
  color: var(--text);
}
.bp-card--ok { border-color: var(--ok); }
.bp-card--bad { border-color: var(--danger); }
.bp-card--partial { border-color: var(--warn); }
.bp-card__head { display: flex; align-items: center; gap: var(--sp-2); }
.bp-card__title { margin: 0; font-size: var(--fs-sm); font-weight: 700; flex: 1 1 auto; }
.bp-card__version { font-size: var(--fs-xs); color: var(--text-muted); }
.bp-card__status {
  display: inline-flex;
  align-items: center;
  gap: var(--sp-1);
  padding: 1px 8px;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  font-size: var(--fs-xs);
  white-space: nowrap;
}
.bp-card__status--ok { color: var(--ok); border-color: var(--ok); }
.bp-card__status--bad { color: var(--danger); border-color: var(--danger); }
.bp-card__status--partial { color: var(--warn); border-color: var(--warn); }
.bp-card__goal { margin: 0; font-size: var(--fs-sm); word-break: break-word; }
.bp-card__label { color: var(--text-muted); margin-right: var(--sp-1); }
.bp-card__steps { display: grid; gap: var(--sp-1); margin: 0; padding-left: var(--sp-4); }
.bp-card__step { display: grid; font-size: var(--fs-xs); }
.bp-card__step-title { font-weight: 600; }
.bp-card__step-detail { color: var(--text-muted); word-break: break-word; }
.bp-card__list { display: grid; gap: 2px; margin: 0; }
.bp-card__list dt { font-size: var(--fs-xs); color: var(--text-muted); font-weight: 600; }
.bp-card__list dd { margin: 0; font-size: var(--fs-xs); word-break: break-word; }
.bp-card__actions { display: flex; gap: var(--sp-2); }
.bp-card__btn {
  padding: 2px 10px;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: var(--bg-surface);
  color: var(--text);
  font-size: var(--fs-xs);
  cursor: pointer;
}
.bp-card__btn--primary { border-color: var(--ok); color: var(--ok); }
.bp-card__btn--ghost { border-style: dashed; }
.bp-card__btn:disabled { opacity: 0.5; cursor: not-allowed; }
</style>
