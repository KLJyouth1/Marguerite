<!-- ReviewCard — W1 红队盲审卡片（core/src/governance/critic.rs 的台账视图）。
     只如实渲染后端结论：盲审不通过必须带逐条证据（后端强校验），打回状态
     （sent_back）须经显式处置（rework / override）才闭环。本组件不含裁决逻辑，
     处置动作经 emits 交由宿主调用 reviewResolve 后回填 props。 -->
<script setup lang="ts">
import { computed } from 'vue'
import Icon from '@/components/Icon.vue'
import { t } from '@/i18n'
import type { IconName } from '@/utils/icons'
import type { CriticIssue, CriticReview } from '@/api/governance'

const props = defineProps<{
  review: (CriticReview & { blindPacket?: unknown }) | null
  busy?: boolean
}>()

const emit = defineEmits<{
  (e: 'resolve', payload: { id: string; resolution: 'rework' | 'override' }): void
}>()

const title = computed(() => String(t('agentGovernance.review.title')))

const approved = computed(() => props.review?.verdict?.approved === true)
const stateIcon = computed<IconName>(() =>
  props.review == null ? 'clock' : approved.value ? 'check' : 'alertTriangle',
)
const stateClass = computed(() => (approved.value ? 'ok' : 'bad'))
const stateLabel = computed(() =>
  props.review == null
    ? ''
    : approved.value
      ? String(t('agentGovernance.review.approved'))
      : String(t('agentGovernance.review.sentBack')),
)

const issues = computed<CriticIssue[]>(() => props.review?.verdict?.issues ?? [])
const summary = computed(() => props.review?.verdict?.summary ?? '')

const heteroLabel = computed(() =>
  props.review?.heterogeneous_model
    ? String(t('agentGovernance.review.heterogeneous'))
    : String(t('agentGovernance.review.sameSource')),
)

const closable = computed(
  () => props.review != null && props.review.sent_back && props.review.status !== 'resolved',
)

function resolve(resolution: 'rework' | 'override') {
  if (props.review && !props.busy) emit('resolve', { id: props.review.id, resolution })
}
</script>

<template>
  <section
    v-if="review"
    class="critic-card"
    :class="`critic-card--${stateClass}`"
    role="region"
    :aria-label="title"
  >
    <header class="critic-card__head">
      <Icon name="shield" :size="15" aria-hidden="true" />
      <h3 class="critic-card__title">{{ title }}</h3>
      <span class="critic-card__verdict" :class="`critic-card__verdict--${stateClass}`">
        <Icon :name="stateIcon" :size="12" aria-hidden="true" />
        {{ stateLabel }}
      </span>
    </header>

    <ul class="critic-card__meta">
      <li>
        {{ t('agentGovernance.review.criticModel') }}:
        <code class="critic-card__mono">{{ review.critic_model }}</code>
      </li>
      <li>{{ heteroLabel }}</li>
      <li v-if="review.context_isolated">{{ t('agentGovernance.review.isolated') }}</li>
    </ul>

    <p v-if="summary" class="critic-card__summary">{{ summary }}</p>

    <ol v-if="issues.length" class="critic-card__issues" :aria-label="String(t('agentGovernance.review.issues'))">
      <li
        v-for="(issue, index) in issues"
        :key="`${issue.kind}-${index}`"
        class="critic-card__issue"
        :class="`critic-card__issue--${issue.severity}`"
      >
        <div class="critic-card__issue-head">
          <Icon
            :name="issue.severity === 'minor' ? 'clock' : 'alertTriangle'"
            :size="13"
            aria-hidden="true"
          />
          <span class="critic-card__issue-kind">{{ issue.kind }}</span>
          <span class="critic-card__issue-severity">{{ issue.severity }}</span>
        </div>
        <p class="critic-card__issue-evidence">
          {{ t('agentGovernance.review.evidence') }}: {{ issue.evidence }}
        </p>
        <p v-if="issue.suggestion" class="critic-card__issue-suggestion">
          {{ t('agentGovernance.review.suggestion') }}: {{ issue.suggestion }}
        </p>
      </li>
    </ol>

    <footer v-if="closable" class="critic-card__actions">
      <button
        type="button"
        class="critic-card__btn"
        :disabled="busy"
        @click="resolve('rework')"
      >
        {{ t('agentGovernance.review.rework') }}
      </button>
      <button
        type="button"
        class="critic-card__btn critic-card__btn--ghost"
        :disabled="busy"
        @click="resolve('override')"
      >
        {{ t('agentGovernance.review.override') }}
      </button>
    </footer>
  </section>
</template>

<style scoped>
.critic-card {
  display: grid;
  gap: var(--sp-2);
  padding: var(--sp-3);
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-surface);
  color: var(--text);
}
.critic-card--ok { border-color: var(--ok); }
.critic-card--bad { border-color: var(--danger); }
.critic-card__head { display: flex; align-items: center; gap: var(--sp-2); }
.critic-card__title { margin: 0; font-size: var(--fs-sm); font-weight: 700; flex: 1 1 auto; }
.critic-card__verdict {
  display: inline-flex;
  align-items: center;
  gap: var(--sp-1);
  padding: 1px 8px;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  font-size: var(--fs-xs);
  white-space: nowrap;
}
.critic-card__verdict--ok { color: var(--ok); border-color: var(--ok); }
.critic-card__verdict--bad { color: var(--danger); border-color: var(--danger); }
.critic-card__meta {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
  margin: 0;
  padding: 0;
  list-style: none;
  font-size: var(--fs-xs);
  color: var(--text-muted);
}
.critic-card__mono { font-family: var(--font-mono, monospace); font-size: var(--fs-xs); }
.critic-card__summary { margin: 0; font-size: var(--fs-sm); }
.critic-card__issues { display: grid; gap: var(--sp-1); margin: 0; padding: 0; list-style: none; }
.critic-card__issue {
  display: grid;
  gap: 2px;
  padding: var(--sp-2);
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
}
.critic-card__issue--critical { border-color: var(--danger); }
.critic-card__issue--major { border-color: var(--warn); }
.critic-card__issue-head { display: flex; align-items: center; gap: var(--sp-1); font-size: var(--fs-xs); }
.critic-card__issue-kind { font-weight: 600; }
.critic-card__issue-severity { color: var(--text-muted); margin-left: auto; }
.critic-card__issue-evidence,
.critic-card__issue-suggestion { margin: 0; font-size: var(--fs-xs); color: var(--text-muted); word-break: break-word; }
.critic-card__actions { display: flex; gap: var(--sp-2); }
.critic-card__btn {
  padding: 2px 10px;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: var(--bg-surface);
  color: var(--text);
  font-size: var(--fs-xs);
  cursor: pointer;
}
.critic-card__btn--ghost { border-style: dashed; }
.critic-card__btn:disabled { opacity: 0.5; cursor: not-allowed; }
</style>
