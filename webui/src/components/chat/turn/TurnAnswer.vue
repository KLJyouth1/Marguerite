<template>
  <!-- 实时轮：只有答案正文 + 流式光标。网关把文本标成「中间产物 / 答案」，
       只有语义上的答案段在活动边界之下流式输出；这里没有超时或草稿启发式。 -->
  <template v-if="liveModel">
    <div v-if="liveModel.answerPart" class="live-answer">
      <TextPart
        :part="liveModel.answerPart"
        :sources="[]"
        live
      />
    </div>
    <span
      v-if="liveModel.answerPart && liveModel.showCaret"
      class="stream-caret"
      aria-hidden="true"
    />
  </template>

  <template v-else-if="settledModel">
    <TextPart
      v-if="settledModel.showPlanIntro && settledModel.answerPart"
      class="plan-message-intro"
      :part="settledModel.answerPart"
      :sources="settledModel.sources"
      :live="settledModel.live"
      @citation="emit('citation', $event)"
    />
    <!-- 层级重排（2026-12-03 工单 A-4）：**答案正文是第一视觉块**。
         此前过程折叠块排在答案之上，一轮回复读起来像「本轮结束 / 本轮指标 /
         变更 / 交付回执」四张等宽灰卡，真正的回答反而被压在折叠里。
         现在答案先出，过程收成它下面的一行折叠控件（默认折叠）。
         计划模式（hasPlan）不在此列：它的过程块必须排在规划卡之前
         （契约 AssistantMessage.activity-fold.test.ts「disclosure before the Plan card」）。 -->
    <div
      v-if="settledModel.showAnswer && settledModel.answerPart"
      class="assistant-answer"
      :class="{
        'assistant-answer--separated': settledModel.hasActivity,
        'assistant-answer--lead': settledModel.hasActivity,
      }"
    >
      <TextPart
        :part="settledModel.answerPart"
        :sources="settledModel.sources"
        :live="settledModel.live"
        @citation="emit('citation', $event)"
      />
    </div>
  </template>
</template>

<script setup lang="ts">
import { computed } from 'vue'
import TextPart from './answer/TextPart.vue'
import type { TurnAnswerModel } from './types'

const props = defineProps<{ model: TurnAnswerModel }>()

const emit = defineEmits<{ citation: [sourceId: number] }>()

const liveModel = computed(() => (props.model.kind === 'live' ? props.model : null))
const settledModel = computed(() => (props.model.kind === 'live' ? null : props.model))
</script>
