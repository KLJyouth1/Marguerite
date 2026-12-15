<template>
  <!-- A pending interrupt is the turn's active control and must remain the
       final item. Once resolved it folds back into the activity timeline. -->
  <InterruptPart
    v-for="entry in model.parts"
    :key="entry.key"
    :part="entry.part"
    @resolve="(id, decision) => emit('resolveInterrupt', id, decision)"
    @extend="id => emit('extendInterrupt', id)"
    @clarify-submit="(fields, request) => emit('clarifySubmit', fields, request)"
    @clarify-dismiss="emit('clarifyDismiss')"
  />

  <!-- foldLiveTurn=0 回滚分支：同一裁决面的旧渲染路径（待决审批卡 + 澄清卡）。
       只在这个开关下出现，避免与折进时间线的 interrupt 双重渲染。 -->
  <template v-if="model.legacy">
    <ApprovalCard
      v-for="entry in model.legacy.approvals"
      :key="entry.key"
      :approval="entry.approval"
      :resolution="entry.resolution"
      :busy="entry.busy"
      :error="entry.error"
      @allow-once="emit('legacyResolve', entry, 'allow-once')"
      @allow-always="emit('legacyResolve', entry, 'allow-always')"
      @deny="emit('legacyResolve', entry, 'deny')"
      @extend="emit('legacyExtend', entry.approval.id)"
    />
    <ClarifyCard
      v-if="model.legacy.clarify"
      :request="model.legacy.clarify.request"
      :submitted="model.legacy.clarify.submitted"
      :busy="model.legacy.clarify.busy"
      :error="model.legacy.clarify.error"
      @submit="emit('legacyClarifySubmit', $event)"
      @dismiss="emit('legacyClarifyDismiss')"
    />
  </template>
</template>

<script setup lang="ts">
import type { ChatPart } from '@/types/parts'

import InterruptPart from './interrupt/InterruptPart.vue'
import ApprovalCard from './interrupt/ApprovalCard.vue'
import ClarifyCard from './interrupt/ClarifyCard.vue'
import type { TurnInterruptLegacyApproval, TurnInterruptModel } from './types'

defineProps<{ model: TurnInterruptModel }>()

const emit = defineEmits<{
  resolveInterrupt: [id: string, decision: 'allow-once' | 'allow-always' | 'deny']
  extendInterrupt: [id: string]
  clarifySubmit: [fields: Record<string, string>, request?: NonNullable<Extract<ChatPart, { type: 'interrupt' }>['clarify']>]
  clarifyDismiss: []
  legacyResolve: [entry: TurnInterruptLegacyApproval, decision: 'allow-once' | 'allow-always' | 'deny']
  legacyExtend: [approvalId: string]
  legacyClarifySubmit: [fields: Record<string, string>]
  legacyClarifyDismiss: []
}>()
</script>
