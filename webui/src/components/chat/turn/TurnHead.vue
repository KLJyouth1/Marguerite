<template>
  <!-- 实时轮：本轮唯一的 live 量子标 + 角色名。等待裁决 / 无心跳时量子标停住
       （paused），而不是换一个图标；旁边的角色名已说明这是谁。 -->
  <div v-if="liveModel" class="msg-role-head msg-role-head--live" aria-hidden="false">
    <ThinkingMark
      class="msg-role-mark"
      live
      :paused="liveModel.paused"
      :label="liveModel.label"
    />
    <span class="msg-role-name">{{ t('chat.roles.assistant') }}</span>
  </div>

  <template v-else-if="settledModel">
    <!-- 角色标识：分组首条才出现；助手固定左对齐 + 品牌色头像，与右侧用户气泡
         形成「对齐 / 头像 / 标签」三项稳定区分。 -->
    <div v-if="settledModel.showHeader && !settledModel.stopNotice" class="msg-role-head">
      <span class="msg-role-avatar" aria-hidden="true">
        <Icon name="sparkles" :size="13" />
      </span>
      <span class="msg-role-name">{{ t('chat.roles.assistant') }}</span>
      <time v-if="settledModel.timeIso" class="msg-role-time" :datetime="settledModel.timeIso" :title="settledModel.timeFull">{{ settledModel.timeRel || settledModel.timeAbs }}</time>
      <!-- 模型 / token 以小号元信息跟在角色行，不打断正文；完整明细仍在信息按钮里。 -->
      <span v-if="settledModel.compactMeta" class="msg-role-meta" :title="settledModel.compactMeta">{{ settledModel.compactMeta }}</span>
      <!--
        转述来源（M3）：只认后端声明的 provenanceKind；缺失就不显示，
        绝不因为「这条没有工具调用」推断成模型自述。
      -->
      <span
        v-if="settledModel.provenance"
        class="msg-provenance"
        :class="`msg-provenance--${settledModel.provenance.tone}`"
        data-testid="msg-provenance"
        :data-provenance="settledModel.provenance.kind"
        :title="settledModel.provenanceTitle"
      >
        {{ settledModel.provenanceLabel }}
      </span>
    </div>
    <p v-if="settledModel.effortNotice" class="msg-effort-note">{{ settledModel.effortNotice }}</p>
    <TurnOutcomeStatus
      v-if="settledModel.showOutcome && settledModel.outcome"
      :outcome="settledModel.outcome"
    />
  </template>
</template>

<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import ThinkingMark from '@/components/chat/parts/ThinkingMark.vue'
import TurnOutcomeStatus from '@/components/chat/TurnOutcomeStatus.vue'
import type { TurnHeadModel } from './types'

// 多根片段：不新增包裹元素，`.msg-ai-main` 的子元素序列与重构前逐个相同。
const props = defineProps<{ model: TurnHeadModel }>()

const liveModel = computed(() => (props.model.kind === 'live' ? props.model : null))
const settledModel = computed(() => (props.model.kind === 'live' ? null : props.model))

const { t } = useI18n()
</script>
