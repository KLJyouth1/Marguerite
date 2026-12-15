<script setup lang="ts">
/**
 * ModePackBadge —— 回答头部的「模式 / 能力包」徽标（§3.8 P1-5 第 4 项）。
 *
 * 契约：只在消息元数据**真实存在** `mode` / `pack` 字段时渲染；两者皆缺失就
 * 什么都不渲染，绝不编造。当前网关消息元数据（ChatMessage / ChatRenderedMessage）
 * 尚未携带这两个字段，因此本组件在现状下恒为空——它只是把「有就显示」的渲染
 * 路径先立起来，待后端下发后自然点亮。
 */
import { computed } from 'vue'

const props = defineProps<{
  mode?: string
  pack?: string
}>()

const items = computed(() => {
  const list: string[] = []
  if (props.mode) list.push(props.mode)
  if (props.pack) list.push(props.pack)
  return list
})
</script>

<template>
  <span v-if="items.length" class="mode-pack-badge" data-testid="mode-pack-badge">
    <span v-for="item in items" :key="item" class="mode-pack-badge__item">{{ item }}</span>
  </span>
</template>

<style scoped>
.mode-pack-badge {
  display: inline-flex;
  align-items: center;
  gap: var(--sp-1);
}

.mode-pack-badge__item {
  padding: 1px 7px;
  border-radius: var(--radius-pill);
  background: var(--bg-hover);
  color: var(--text-muted);
  font-size: var(--fs-2xs);
  white-space: nowrap;
}
</style>
