<script setup lang="ts">
/**
 * DisclosureCapsule —— 对话页折叠胶囊的统一原子（§3.8 P1-5）。
 *
 * 只负责「一行头」的语义契约，不替各卡决定视觉：
 *  · 头始终渲染 `data-capsule`，并绑定 `aria-expanded` / `aria-controls` /
 *    `aria-disabled` / `title` / `aria-label`；
 *  · 头是一个原生 `<button type="button">`，因此 Tab 聚焦、Enter / Space 触发
 *    点击是浏览器原生行为，调用方只需把原来的 `@click` 处理逻辑原样挂到组件上
 *    （经 `$attrs` 透传到按钮，`.stop` 等修饰符也一并保留）；
 *  · Esc 键（展开态下）统一派发 `escape`，由调用方决定如何收起；
 *  · 可选 `#body` 槽位放主体；`hideBodyWhenCollapsed` 为 true 时折叠态用 `v-if`
 *    把主体移出可访问树（否则退化为 `aria-hidden`）。
 *
 * 四个迁移卡（DeliveryReceiptCard / PlanCard / OrchestrationRunCard /
 * ActivityDisclosure）保留各自的主体与视觉类（经 `headClass` 透传），只把
 * 头按钮收敛到本原子，信息顺序不变。
 */
import { computed } from 'vue'

defineOptions({ inheritAttrs: false })

const props = withDefaults(defineProps<{
  /** 展开态（受控）；决定 `aria-expanded` 与主体可见性。 */
  expanded: boolean
  /** 关联主体的 id（如 `aria-controls`）。 */
  controls?: string
  /** 禁用（如回执已接受的终态）：置 `aria-disabled="true"`。 */
  disabled?: boolean
  /** 悬停标题。 */
  title?: string
  /** 无障碍标签（无可视标题的头用）。 */
  label?: string
  /** 折叠时是否用 `v-if` 把主体移出可访问树（默认 true）。 */
  hideBodyWhenCollapsed?: boolean
  /** 追加到头按钮的类（保留各卡原有视觉类，如 `receipt__head`）。 */
  headClass?: string
  /** 追加到主体容器的类。 */
  bodyClass?: string
}>(), {
  controls: '',
  disabled: false,
  title: '',
  label: '',
  hideBodyWhenCollapsed: true,
  headClass: '',
  bodyClass: '',
})

const emit = defineEmits<{
  /** Esc（展开态下）触发，调用方据此收起。 */
  escape: []
}>()

const bodyVisible = computed(() =>
  props.hideBodyWhenCollapsed ? props.expanded : true,
)

function onEsc() {
  if (!props.expanded) return
  emit('escape')
}
</script>

<template>
  <button
    type="button"
    class="disclosure-capsule__head"
    :class="headClass"
    data-capsule
    :aria-expanded="expanded"
    :aria-controls="controls || undefined"
    :aria-disabled="disabled ? 'true' : undefined"
    :title="title || undefined"
    :aria-label="label || undefined"
    v-bind="$attrs"
    @keydown.esc="onEsc"
  >
    <slot name="icon" />
    <slot name="title" />
    <slot name="status" />
    <slot name="summary" />
    <slot name="trailing" />
    <slot />
  </button>
  <div
    v-if="$slots.body && bodyVisible"
    class="disclosure-capsule__body"
    :class="bodyClass"
    :aria-hidden="!expanded ? 'true' : undefined"
  >
    <slot name="body" />
  </div>
</template>

<style scoped>
.disclosure-capsule__head {
  /* 只做按钮外观复位，不替各卡决定布局；视觉细节由 headClass 提供。 */
  cursor: pointer;
}
</style>
