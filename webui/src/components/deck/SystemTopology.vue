<script setup lang="ts">
/**
 * 系统拓扑的 SVG 渲染（纯展示）。
 *
 * 布局来自 `buildTopology`（纯函数）：左枢纽（网关）+ 右分组（各组件面）。
 * 分组状态（ok / warn / danger / unknown）由调用方按真实读数给，本组件只负责上色。
 */
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { buildTopology } from '@/utils/deck/topology'
import type { TopologyGroup } from '@/utils/deck/topology'

const props = defineProps<{ hub: TopologyGroup; groups: TopologyGroup[] }>()

const { t } = useI18n()

const model = computed(() => buildTopology(props.hub, props.groups))

const ariaLabel = computed(() =>
  t('deck.topology.ariaLabel', { groups: props.groups.length }),
)

function clip(text: string, max = 30): string {
  return text.length > max ? `${text.slice(0, max - 1)}…` : text
}

function titleY(node: { y: number; height: number; kind: string }): number {
  return node.kind === 'hub' ? node.y + node.height / 2 - 4 : node.y + 22
}

function detailY(node: { y: number; height: number; kind: string }): number {
  return node.kind === 'hub' ? node.y + node.height / 2 + 14 : node.y + 40
}
</script>

<template>
  <svg
    class="deck-topology"
    :viewBox="`0 0 ${model.width} ${model.height}`"
    role="img"
    :aria-label="ariaLabel"
    data-testid="deck-topology"
  >
    <g class="deck-topology__edges">
      <path
        v-for="edge in model.edges"
        :key="edge.id"
        class="deck-topology__edge"
        :d="edge.path"
      />
    </g>
    <g
      v-for="node in model.nodes"
      :key="node.id"
      class="deck-topology__node"
      :data-kind="node.kind"
      :data-status="node.status"
      :data-testid="`deck-topology-node-${node.id}`"
    >
      <rect
        class="deck-topology__box"
        :x="node.x"
        :y="node.y"
        :width="node.width"
        :height="node.height"
        rx="8"
      />
      <text class="deck-topology__title" :x="node.x + 12" :y="titleY(node)">{{ clip(node.label, 26) }}</text>
      <text class="deck-topology__detail" :x="node.x + 12" :y="detailY(node)">{{ clip(node.detail) }}</text>
    </g>
  </svg>
</template>

<style scoped>
.deck-topology {
  display: block;
  width: 100%;
  height: auto;
}

.deck-topology__edge {
  fill: none;
  stroke: var(--border);
  stroke-width: 1.5;
}

.deck-topology__box {
  fill: var(--bg);
  stroke: var(--border);
  stroke-width: 1.5;
}

.deck-topology__node[data-kind='hub'] .deck-topology__box {
  fill: var(--bg-elevated);
}

.deck-topology__node[data-status='ok'] .deck-topology__box {
  stroke: var(--ok);
}

.deck-topology__node[data-status='warn'] .deck-topology__box {
  stroke: var(--warn);
}

.deck-topology__node[data-status='danger'] .deck-topology__box {
  stroke: var(--danger);
}

.deck-topology__title {
  fill: var(--text);
  font-size: var(--fs-xs);
  font-weight: 600;
}

.deck-topology__detail {
  fill: var(--text-muted);
  font-size: var(--fs-xs);
}
</style>
