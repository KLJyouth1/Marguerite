<script setup lang="ts">
/**
 * 运行 DAG 的 SVG 渲染（纯展示）。
 *
 * 布局来自 `buildRunGraph`（纯函数），本组件只负责把节点 / 连线画出来：
 *   · 节点描边按 `badge`（green / yellow / red）取语义色，状态一眼可辨；
 *   · 没有任何卡片时**不渲染**（调用方给空态文案），不画一张空壳图；
 *   · 文本在 JS 里截断，SVG 没有 text-overflow。
 */
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { buildRunGraph } from '@/utils/deck/runGraph'
import type { RunGraphCard } from '@/utils/deck/runGraph'

const props = defineProps<{ cards: RunGraphCard[] }>()

const { t } = useI18n()

const model = computed(() => buildRunGraph(props.cards))

const ariaLabel = computed(() =>
  t('deck.graph.ariaLabel', { nodes: model.value.nodes.length, edges: model.value.edges.length }),
)

function clip(text: string, max = 22): string {
  return text.length > max ? `${text.slice(0, max - 1)}…` : text
}

function detailOf(card: RunGraphCard): string {
  const parts = [card.kind, card.state].filter(part => part.length > 0)
  if (card.percent !== null) parts.push(`${Math.round(card.percent)}%`)
  return clip(parts.join(' · '), 30)
}
</script>

<template>
  <svg
    v-if="model.nodes.length"
    class="deck-graph"
    :viewBox="`0 0 ${model.width} ${model.height}`"
    role="img"
    :aria-label="ariaLabel"
    data-testid="deck-run-graph"
  >
    <g class="deck-graph__edges">
      <path
        v-for="edge in model.edges"
        :key="edge.id"
        class="deck-graph__edge"
        :class="{ 'is-back': edge.back }"
        :d="edge.path"
      />
    </g>
    <g
      v-for="node in model.nodes"
      :key="node.id"
      class="deck-graph__node"
      :data-badge="node.card.badge"
      :data-testid="`deck-run-node-${node.id}`"
    >
      <rect
        class="deck-graph__box"
        :x="node.x"
        :y="node.y"
        :width="node.width"
        :height="node.height"
        rx="8"
      />
      <text class="deck-graph__title" :x="node.x + 12" :y="node.y + 22">{{ clip(node.card.runId) }}</text>
      <text class="deck-graph__detail" :x="node.x + 12" :y="node.y + 40">{{ detailOf(node.card) }}</text>
    </g>
  </svg>
</template>

<style scoped>
.deck-graph {
  display: block;
  width: 100%;
  height: auto;
}

.deck-graph__edge {
  fill: none;
  stroke: var(--border);
  stroke-width: 1.5;
}

.deck-graph__edge.is-back {
  stroke-dasharray: 4 4;
}

.deck-graph__box {
  fill: var(--bg);
  stroke: var(--border);
  stroke-width: 1.5;
}

.deck-graph__node[data-badge='green'] .deck-graph__box {
  stroke: var(--ok);
}

.deck-graph__node[data-badge='yellow'] .deck-graph__box {
  stroke: var(--warn);
}

.deck-graph__node[data-badge='red'] .deck-graph__box {
  stroke: var(--danger);
}

.deck-graph__title {
  fill: var(--text);
  font-size: var(--fs-xs);
  font-weight: 600;
}

.deck-graph__detail {
  fill: var(--text-muted);
  font-size: var(--fs-xs);
}
</style>
