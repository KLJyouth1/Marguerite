<template>
  <!-- 连续多条子智能体回报（设计稿 §4.5）：按 child_session_key 去重后合成一组，
       默认只占一行组头；展开才列成员卡。去重后只剩一条时退化成既有单卡，
       不为一个子智能体造一个组头。 -->
  <SubagentCard
    v-if="!isGroup && singleMessage"
    :message="singleMessage"
    @focus="emit('focus', $event)"
  />
  <div v-else-if="isGroup" class="subagent-group" data-testid="subagent-group">
    <button
      type="button"
      class="subagent-group__head"
      :aria-expanded="open"
      :aria-label="t('chat.subagentCard.groupToggle')"
      data-testid="subagent-group-toggle"
      @click="open = !open"
    >
      <span class="subagent-group__icon" aria-hidden="true">
        <Icon name="agents" :size="14" />
      </span>
      <span class="subagent-group__title">{{ t('chat.subagentCard.groupTitle', { n: groupMembers.length }) }}</span>
      <!-- 计数用文字给出（DFX-A01：状态不靠颜色）；只显示非零桶，
           组头总数与展开后能数出的成员卡数自洽。 -->
      <span v-if="doneCount" class="subagent-group__count" data-count="done">
        {{ t('chat.subagentCard.groupDone', { n: doneCount }) }}
      </span>
      <span v-if="failedCount" class="subagent-group__count subagent-group__count--err" data-count="failed">
        {{ t('chat.subagentCard.groupFailed', { n: failedCount }) }}
      </span>
      <span v-if="runningCount" class="subagent-group__count subagent-group__count--run" data-count="running">
        {{ t('chat.subagentCard.groupRunning', { n: runningCount }) }}
      </span>
      <span v-if="otherCount" class="subagent-group__count" data-count="other">
        {{ t('chat.subagentCard.groupOther', { n: otherCount }) }}
      </span>
      <Icon name="chevronRight" :size="12" :class="['subagent-group__chevron', { 'is-open': open }]" />
    </button>

    <div v-show="open" class="subagent-group__body">
      <SubagentCard
        v-for="member in visibleMembers"
        :key="member.key"
        :message="member.message"
        @focus="emit('focus', $event)"
      />
      <button
        v-if="hiddenCount > 0 || showAll"
        type="button"
        class="subagent-group__more"
        data-testid="subagent-group-more"
        :data-hidden="hiddenCount"
        @click="showAll = !showAll"
      >
        {{ showAll ? t('chat.subagentCard.groupFewer') : t('chat.subagentCard.groupMore', { n: hiddenCount }) }}
      </button>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import SubagentCard from '@/components/chat/SubagentCard.vue'
import type { ChatRenderedMessage } from '@/types/chat'
import {
  parseSubagentPayload,
  subagentSessionKey,
  subagentTone,
  type SubagentTone,
} from '@/utils/chat/subagent'

const props = defineProps<{ members: ChatRenderedMessage[] }>()

const emit = defineEmits<{
  focus: [payload: { key: string }]
}>()

const { t } = useI18n()

/** L1 上限（设计稿 §三：子智能体 5 行）；超出在块内展开并写明条数。 */
const MAX_ROWS = 5
const open = ref(false)
const showAll = ref(false)

interface GroupMember {
  key: string
  message: ChatRenderedMessage
  tone: SubagentTone
}

/**
 * 同一子会话多次回报取最后一次（与右栏「子智能体」轴同口径），位置按首次出现
 * 保持稳定 —— 新回报只会更新内容，不会让已有行跳位。
 * 没有会话键的行（载荷缺字段 / 解析失败）一律各自保留：把它们按空键合并
 * 会静默吃掉真实回报。
 */
const groupMembers = computed<GroupMember[]>(() => {
  const byKey = new Map<string, GroupMember>()
  const keyless: GroupMember[] = []
  props.members.forEach((message, index) => {
    const payload = parseSubagentPayload(message.text)
    const key = subagentSessionKey(payload)
    const member: GroupMember = {
      key: key || `__row_${index}`,
      message,
      tone: subagentTone(payload?.status || payload?.terminal_reason),
    }
    if (key) byKey.set(key, member)
    else keyless.push(member)
  })
  return [...byKey.values(), ...keyless]
})

const isGroup = computed(() => groupMembers.value.length > 1)
const singleMessage = computed(() => groupMembers.value[0]?.message)

const doneCount = computed(() => groupMembers.value.filter(member => member.tone === 'ok').length)
const failedCount = computed(() => groupMembers.value.filter(member => member.tone === 'err').length)
const runningCount = computed(() => groupMembers.value.filter(member => member.tone === 'run').length)
const otherCount = computed(() => groupMembers.value.filter(member => member.tone === 'idle').length)

const visibleMembers = computed(() => (
  showAll.value ? groupMembers.value : groupMembers.value.slice(0, MAX_ROWS)
))
const hiddenCount = computed(() => Math.max(0, groupMembers.value.length - MAX_ROWS))
</script>

<style scoped>
.subagent-group {
  display: flex;
  flex-direction: column;
  gap: 0.375rem;
  max-width: 560px;
  min-width: 0;
}

.subagent-group__head {
  align-items: center;
  background: var(--bg-surface);
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  color: var(--text);
  cursor: pointer;
  display: flex;
  /* 计数桶最多四枚：窄屏放不下就换行，不截断（截断等于把失败数藏起来）。 */
  flex-wrap: wrap;
  font: inherit;
  gap: 0.4375rem;
  min-width: 0;
  padding: 0.375rem 0.625rem;
  text-align: start;
  width: 100%;
}

.subagent-group__head:hover {
  background: var(--bg-hover);
}

.subagent-group__head:focus-visible {
  outline: 2px solid var(--focus-ring, var(--accent));
  outline-offset: 1px;
}

.subagent-group__icon {
  color: var(--text-dim);
  display: inline-flex;
  flex-shrink: 0;
}

.subagent-group__title {
  font-size: var(--fs-xs);
  font-weight: 650;
  line-height: 1.4;
}

.subagent-group__count {
  color: var(--text-muted);
  font-size: var(--fs-2xs);
  white-space: nowrap;
}

.subagent-group__count--err {
  color: var(--danger);
}

.subagent-group__count--run {
  color: var(--accent);
}

.subagent-group__chevron {
  margin-left: auto;
  transition: transform var(--dur-fast) var(--ease-out);
}

.subagent-group__chevron.is-open {
  transform: rotate(90deg);
}

/* 成员卡挂在组头之下：一条发丝线 + 一档缩进，读成「这一组里的成员」，
   不再套第三层嵌套。 */
.subagent-group__body {
  border-inline-start: 1px solid var(--hairline);
  display: flex;
  flex-direction: column;
  gap: 0.375rem;
  margin-inline-start: 0.3125rem;
  min-width: 0;
  padding-inline-start: 0.75rem;
}

.subagent-group__more {
  align-self: flex-start;
  background: transparent;
  border: 0;
  color: var(--accent);
  cursor: pointer;
  font: inherit;
  font-size: var(--fs-xs);
  font-weight: 600;
  padding: 0;
}

.subagent-group__more:hover {
  text-decoration: underline;
}

.subagent-group__more:focus-visible {
  outline: 2px solid var(--focus-ring, var(--accent));
  outline-offset: 1px;
}

@media (prefers-reduced-motion: reduce) {
  .subagent-group__chevron {
    transition: none;
  }
}
</style>
