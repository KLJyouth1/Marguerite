<template>
  <!-- 实时轮：活动脊在流式期间保持展开；等待指示、思考与工具时间线都住在同一个
       折叠里（气泡内），实时计划卡则挂在气泡外 —— 所以两者都可缺省。 -->
  <template v-if="liveModel">
    <ActivityDisclosure v-if="liveModel.activity" v-bind="liveModel.activity.disclosure">
      <HeartbeatWaitIndicator v-bind="liveModel.activity.heartbeat" />
      <!-- 思考保持扁平、次级的折叠，渲染它的仍是收口轮用的同一个部件，
           chevron 与文案口径一致；`live` 选流式的「正在思考 · Ns」。
           标本身走静态帧：一个视图最多一个 live 实例，本轮的 live 归顶行。 -->
      <ReasoningPart
        v-if="liveModel.activity.reasoning.part"
        :part="liveModel.activity.reasoning.part"
        :live="liveModel.activity.reasoning.live"
        :mark-active="liveModel.activity.reasoning.markActive"
      />
      <AssistantActivityTimeline
        v-if="liveModel.activity.timelineVisible"
        v-bind="liveModel.activity.timeline"
        @toggle-group="emit('toggleToolGroup', $event)"
        @toggle-item="emit('toggleToolItem', $event)"
        @show-result="(content, title, context) => emit('showToolResult', content, title, context)"
      >
        <template #interrupt="{ part }">
          <InterruptPart
            v-if="part.resolution"
            :part="part"
            timeline
            @resolve="(id, decision) => emit('resolveInterrupt', id, decision)"
            @extend="id => emit('extendInterrupt', id)"
            @clarify-submit="(fields, request) => emit('clarifySubmit', fields, request)"
            @clarify-dismiss="emit('clarifyDismiss')"
          />
        </template>
      </AssistantActivityTimeline>
    </ActivityDisclosure>

    <PlanCard
      v-for="plan in liveModel.plans ?? []"
      :key="plan.key"
      :plan="plan.plan"
      :disabled="liveModel.planActionsDisabled"
      :pending-action="liveModel.planActionPending"
      :editing="plan.editing"
      @implement-current="emit('planImplementCurrent', $event)"
      @implement-new="emit('planImplementNew', $event)"
      @replan="emit('planReplan', $event)"
      @reuse-last="emit('planReuseLast', $event)"
      @step-add="emit('planStepAdd', $event)"
      @step-remove="emit('planStepRemove', $event)"
      @step-update="emit('planStepUpdate', $event)"
    />
  </template>

  <template v-else-if="settledModel">
    <template v-if="settledModel.canSeparate">
      <ActivityDisclosure v-if="settledModel.hasActivity" v-bind="settledModel.disclosure">
        <ReasoningPart
          v-if="settledModel.reasoning.part"
          :part="settledModel.reasoning.part"
          :live="settledModel.reasoning.live"
          :embedded="settledModel.reasoning.embedded"
          :hide-summary="settledModel.reasoning.hideSummary"
          :nested="settledModel.reasoning.nested"
        />
        <AssistantActivityTimeline
          v-if="settledModel.timelineVisible"
          v-bind="settledModel.timeline"
          @toggle-group="emit('toggleToolGroup', $event)"
          @toggle-item="emit('toggleToolItem', $event)"
          @show-result="(content, title, context) => emit('showToolResult', content, title, context)"
        >
          <template #interrupt="{ part }">
            <InterruptPart
              v-if="part.resolution"
              :part="part"
              timeline
              @resolve="(id, decision) => emit('resolveInterrupt', id, decision)"
              @extend="id => emit('extendInterrupt', id)"
              @clarify-submit="(fields, request) => emit('clarifySubmit', fields, request)"
              @clarify-dismiss="emit('clarifyDismiss')"
            />
          </template>
        </AssistantActivityTimeline>
      </ActivityDisclosure>
    </template>

    <!-- Compatibility path for older history rows that have timeline text
         but no canonical message.text. Preserve their original order and
         visibility instead of guessing which fragment was the answer. -->
    <template v-else>
      <ReasoningPart v-if="settledModel.reasoning.part" :part="settledModel.reasoning.part" />
      <ToolCallTimeline
        v-bind="settledModel.legacy"
        @toggle-group="emit('toggleToolGroup', $event)"
        @toggle-item="emit('toggleToolItem', $event)"
        @show-result="(content, title, context) => emit('showToolResult', content, title, context)"
      >
        <template #interrupt="{ part }">
          <InterruptPart
            v-if="part.resolution"
            :part="part"
            timeline
            @resolve="(id, decision) => emit('resolveInterrupt', id, decision)"
            @extend="id => emit('extendInterrupt', id)"
            @clarify-submit="(fields, request) => emit('clarifySubmit', fields, request)"
            @clarify-dismiss="emit('clarifyDismiss')"
          />
        </template>
      </ToolCallTimeline>
      <StatusHistoryPart
        v-if="settledModel.statusHistory.length"
        :entries="settledModel.statusHistory"
      />
    </template>

    <PlanCard
      v-for="plan in settledModel.plans"
      :key="plan.key"
      class="plan-message-card"
      :plan="plan.plan"
      :disabled="settledModel.planActionsDisabled"
      :pending-action="settledModel.planActionPending"
      @implement-current="emit('planImplementCurrent', $event)"
      @implement-new="emit('planImplementNew', $event)"
      @replan="emit('planReplan', $event)"
      @reuse-last="emit('planReuseLast', $event)"
    />

    <!-- 电脑操控监管：一回合内聚合 computer_use 调用，展示动作/目标/成败/审批。 -->
    <ComputerUseActivityCard
      v-if="settledModel.computerUse.events.length"
      :events="settledModel.computerUse.events"
      :session-key="settledModel.computerUse.sessionKey"
      :auth-token="settledModel.computerUse.authToken"
    />
  </template>
</template>

<script setup lang="ts">
import { computed } from 'vue'
import type { ToolResultContext } from '@/types/chat'
import type { ChatPart } from '@/types/parts'
import type { PlanCardActionTarget } from '@/types/plans'

import ActivityDisclosure from './spine/ActivityDisclosure.vue'
import AssistantActivityTimeline from './spine/AssistantActivityTimeline.vue'
import ToolCallTimeline from './spine/ToolCallTimeline.vue'
import ReasoningPart from './spine/ReasoningPart.vue'
import StatusHistoryPart from './spine/StatusHistoryPart.vue'
import PlanCard from './spine/PlanCard.vue'
import ComputerUseActivityCard from './spine/ComputerUseActivityCard.vue'
import InterruptPart from './interrupt/InterruptPart.vue'
import HeartbeatWaitIndicator from '@/components/chat/HeartbeatWaitIndicator.vue'
import type { TurnSpineModel } from './types'

const props = defineProps<{ model: TurnSpineModel }>()

const emit = defineEmits<{
  toggleToolGroup: [groupId: string]
  toggleToolItem: [renderKey: string]
  showToolResult: [content: string, title: string, context?: ToolResultContext]
  resolveInterrupt: [id: string, decision: 'allow-once' | 'allow-always' | 'deny']
  extendInterrupt: [id: string]
  clarifySubmit: [fields: Record<string, string>, request?: NonNullable<Extract<ChatPart, { type: 'interrupt' }>['clarify']>]
  clarifyDismiss: []
  planImplementCurrent: [target: PlanCardActionTarget]
  planImplementNew: [target: PlanCardActionTarget]
  planReplan: [target: PlanCardActionTarget]
  planReuseLast: [target: PlanCardActionTarget]
  planStepAdd: [step: { stepTitle: string; details?: string; deps?: string[] }]
  planStepRemove: [stepId: string]
  planStepUpdate: [step: { stepId: string; stepTitle: string; details?: string; deps?: string[] }]
}>()

const liveModel = computed(() => (props.model.kind === 'live' ? props.model : null))
const settledModel = computed(() => (props.model.kind === 'live' ? null : props.model))
</script>
