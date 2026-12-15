<template>
  <!-- 实时轮：只有产物卡。收口块 / 本轮小结 / 来源行 / 改动组都要等这一轮收口才有。 -->
  <ChatArtifactList
    v-if="liveModel"
    :artifacts="liveModel.artifacts"
    :navigation-artifacts="liveModel.navigationArtifacts"
    :session-key="liveModel.sessionKey"
    :auth-token="liveModel.authToken"
    :prefer-workbench="liveModel.preferWorkbench"
    :task-panel-available="liveModel.taskPanelAvailable"
    @download="emit('downloadArtifact', $event)"
    @open="emit('openArtifact', $event)"
    @open-task-panel="emit('openTaskPanel')"
  />

  <template v-else-if="settledModel">
    <!-- 本轮小结：耗时 / 首字 / 首个工具 / 工具次数 / token / 费用 / 是否直答。
         计时只来自本轮真实事件流；取不到的历史轮次显示 `—`。
         层级（工单 A-4）：这一组不再是卡片，而是答案下面的一行 mono 12px 脚注；
         「变更」只在真有文件时以一枚 chip 出现，空回合不渲染（失败/无法归属如实保留）。 -->
    <TurnSummaryCard
      v-if="settledModel.showSummary"
      v-bind="settledModel.summary"
      class="turn-summary-footnote"
      :class="{ 'turn-summary-footnote--empty-changes': settledModel.turnChangeFiles === 0 }"
      @stats="emit('stats', $event)"
      @reverted="emit('turnChangesReverted', $event)"
    />

    <div
      class="msg-ai-ending"
      :class="{ 'msg-ai-ending--done': settledModel.showDoneBlock }"
      :data-testid="settledModel.showDoneBlock ? 'done-block' : undefined"
    >
      <p
        v-if="settledModel.truncated"
        class="msg-truncated-note"
        data-testid="msg-truncated-note"
        role="status"
      >
        {{ t('chat.streamTruncated.notice') }}
      </p>

      <ChatArtifactList
        v-if="settledModel.artifacts.length"
        :artifacts="settledModel.artifacts"
        :navigation-artifacts="settledModel.navigationArtifacts"
        :session-key="settledModel.sessionKey"
        :auth-token="settledModel.authToken"
        :prefer-workbench="settledModel.preferWorkbench"
        :task-panel-available="settledModel.taskPanelAvailable"
        @download="emit('downloadArtifact', $event)"
        @open="emit('openArtifact', $event)"
        @open-task-panel="emit('openTaskPanel')"
      />

      <SourcesRow
        v-if="settledModel.toolCalls.length"
        ref="sourcesRowRef"
        :calls="settledModel.toolCalls"
        :sources="settledModel.sources"
      />

      <!-- 会话里的「已编辑 / 已创建文件」行：点开后内联看 +N/-M 与行级 diff。 -->
      <FileChangeDiffViewer
        v-if="settledModel.showFileChanges"
        :session-key="settledModel.diffSessionKey"
      />

      <slot name="receipt" />
    </div>
  </template>
</template>

<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'

import type { ArtifactPayload } from '@/types/rpc'
import TurnSummaryCard from '@/features/turn-summary/TurnSummaryCard.vue'

import ChatArtifactList from './tray/ChatArtifactList.vue'
import SourcesRow from './tray/SourcesRow.vue'
import FileChangeDiffViewer from './tray/FileChangeDiffViewer.vue'
import type { TurnTrayModel } from './types'

const props = defineProps<{ model: TurnTrayModel }>()

const emit = defineEmits<{
  downloadArtifact: [artifact: ArtifactPayload]
  openArtifact: [artifact: ArtifactPayload]
  openTaskPanel: []
  stats: [payload: { files: number, canRevert: boolean }]
  turnChangesReverted: [count: number]
}>()

const { t } = useI18n()

const liveModel = computed(() => (props.model.kind === 'live' ? props.model : null))
const settledModel = computed(() => (props.model.kind === 'live' ? null : props.model))

// 正文里的引用胶囊要点名对应的来源行；托盘把这次聚焦转发给 SourcesRow。
const sourcesRowRef = ref<InstanceType<typeof SourcesRow> | null>(null)
function focusSource(sourceId: number) {
  sourcesRowRef.value?.focusSource(sourceId)
}
defineExpose({ focusSource })
</script>
