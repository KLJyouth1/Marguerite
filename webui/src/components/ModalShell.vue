// 共享模态外壳：唯一一份 .modal-overlay。
//
// 只负责「遮罩 + 层级 + 居中 + 可选内边距 + 可选过渡」；面板、焦点、Escape、
// 关闭语义仍由消费组件持有（各自继续调用 useDialogA11y），所以行为不变。
// 两种层级差异显式化：layer="modal"（视图弹窗）/ layer="modal-top"（确认/诊断等
// 需要压住视图弹窗的浮层）。不要在这里统一成一种。
//
// 根节点保留 .modal-overlay 类名，petOcclusion 与既有契约测试仍能按原选择器命中。
<template>
  <Teleport to="body">
    <Transition :css="transition" name="modal">
      <div
        v-if="open"
        class="modal-overlay modal-shell"
        :class="shellClass"
        @click.self="emit('overlay')"
      >
        <slot />
      </div>
    </Transition>
  </Teleport>
</template>

<script setup lang="ts">
import { computed } from 'vue'

const props = withDefaults(defineProps<{
  open: boolean
  /** 视图弹窗默认 modal；确认/诊断等需要压住视图弹窗时用 modal-top；
      破坏性确认需再压住同用 modal-top 的编辑抽屉时用 confirm（SY-1）。 */
  layer?: 'modal' | 'modal-top' | 'confirm'
  /** flex = 原 Confirm/Diagnostics/Agents；grid = 原 ProjectWorkspace 三件套。 */
  layout?: 'flex' | 'grid'
  /** Diagnostics 原样式：四周 sp-4，<=560px 收到 sp-3。 */
  padded?: boolean
  /** ProjectWorkspace 三件套原本没有 Transition；其余默认开启。 */
  transition?: boolean
}>(), {
  layer: 'modal',
  layout: 'flex',
  padded: false,
  transition: true,
})

const emit = defineEmits<{ overlay: [] }>()

const shellClass = computed(() => ({
  'modal-shell--top': props.layer === 'modal-top',
  'modal-shell--confirm': props.layer === 'confirm',
  'modal-shell--grid': props.layout === 'grid',
  'modal-shell--padded': props.padded,
}))
</script>

<style scoped>
.modal-overlay {
  align-items: center;
  background: var(--scrim);
  bottom: 0;
  display: flex;
  justify-content: center;
  left: 0;
  position: fixed;
  right: 0;
  top: 0;
  z-index: var(--layer-modal);
}

.modal-overlay.modal-shell--top {
  z-index: var(--layer-modal-top);
}

.modal-overlay.modal-shell--confirm {
  z-index: var(--layer-confirm);
}

.modal-overlay.modal-shell--grid {
  display: grid;
  place-items: center;
}

.modal-overlay.modal-shell--padded {
  padding: var(--sp-4);
}

@media (max-width: 640px) {
  .modal-overlay.modal-shell--padded {
    padding: var(--sp-3);
  }
}

.modal-enter-active,
.modal-leave-active {
  transition: opacity var(--dur-base);
}

.modal-enter-from,
.modal-leave-to {
  opacity: 0;
}
</style>
