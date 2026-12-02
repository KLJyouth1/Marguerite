<template>
  <!-- 会话脉络图（PRD §3.2，P2）：按 fork 血缘渲染 DAG。本组件是纯展示：
       数据模型由调用方用 buildSessionLineage 从会话列表派生；没有任何
       真实血缘时调用方应整体隐藏本组件（v-if edges.length > 0），
       绝不渲染一张空壳图假装有关联。 -->
  <section class="session-lineage" :aria-label="t('sessions.lineage.ariaLabel')" data-testid="sessions-lineage">
    <header class="session-lineage__head">
      <h2 class="session-lineage__title">{{ t('sessions.lineage.title') }}</h2>
      <p class="session-lineage__subtitle">
        {{ t('sessions.lineage.subtitle', { count: model.edges.length }) }}
      </p>
    </header>
    <ul class="session-lineage__list">
      <li
        v-for="row in model.rows"
        :key="row.key"
        class="session-lineage__row"
        :style="{ '--lineage-depth': row.depth }"
      >
        <button
          type="button"
          class="session-lineage__node"
          :title="row.title"
          @click="emit('open', row.key)"
        >
          <Icon name="fork" :size="14" aria-hidden="true" />
          <span class="session-lineage__name">{{ row.title }}</span>
          <span v-if="row.parentKey" class="session-lineage__badge">
            {{ t('sessions.lineage.forkBadge') }}
          </span>
        </button>
      </li>
    </ul>
  </section>
</template>

<script setup lang="ts">
/**
 * 会话脉络图。三域归属：组件本身无内部状态，`model` 是工作区共享
 * 会话列表的一次性衍生视图；节点点击只上报会话键，路由跳转由
 * 页面层决定（组件不知道路由的存在）。
 */
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import type { SessionLineageModel } from '@/utils/sessionLineage'

defineProps<{ model: SessionLineageModel }>()

const emit = defineEmits<{ open: [key: string] }>()

const { t } = useI18n()
</script>

<style scoped>
/* 与台账同一套扁平行语言：无卡片、细线分隔；层级用缩进 + 连接线表达，
   不引入第二套视觉体系（G3 装饰层纪律）。 */
.session-lineage {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  margin-top: var(--sp-4);
}

.session-lineage__head {
  display: flex;
  align-items: baseline;
  gap: var(--sp-3);
  flex-wrap: wrap;
}

.session-lineage__title {
  color: var(--text);
  font-size: var(--fs-md);
  font-weight: 600;
  margin: 0;
}

.session-lineage__subtitle {
  color: var(--text-muted);
  font-size: var(--fs-xs);
  margin: 0;
}

.session-lineage__list {
  display: flex;
  flex-direction: column;
  margin: 0;
  padding: 0;
  list-style: none;
}

.session-lineage__row {
  padding-left: calc(var(--sp-4) + var(--lineage-depth, 0) * var(--sp-5));
}

.session-lineage__node {
  align-items: center;
  background: none;
  border: none;
  border-bottom: 1px solid color-mix(in srgb, var(--border) 50%, transparent);
  color: var(--text);
  cursor: pointer;
  display: flex;
  gap: var(--sp-2);
  min-height: 40px;
  padding: 4px var(--sp-2);
  text-align: left;
  width: 100%;
}

.session-lineage__row:last-child .session-lineage__node {
  border-bottom: none;
}

.session-lineage__node:hover {
  background: color-mix(in srgb, var(--border) 25%, transparent);
}

.session-lineage__node :deep(svg) {
  color: var(--text-muted);
  flex-shrink: 0;
}

.session-lineage__name {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.session-lineage__badge {
  border: 1px solid color-mix(in srgb, var(--border) 70%, transparent);
  border-radius: 999px;
  color: var(--text-muted);
  flex-shrink: 0;
  font-size: var(--fs-xs);
  padding: 1px var(--sp-2);
}
</style>
