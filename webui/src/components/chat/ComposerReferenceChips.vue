<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import type { IconName } from '@/utils/icons'
import type { ContextRefItem } from '@/composables/chat/contextRefs'
import type { Attachment } from '@/types/chat'
import { isAttachmentBusy, isImageDisplayAttachment } from '@/utils/chat/attachments'

const COLLAPSED_VISIBLE = 4
const COLLAPSE_THRESHOLD = 6

const props = defineProps<{
  references: ContextRefItem[]
  attachments: Attachment[]
}>()
const emit = defineEmits<{
  removeReference: [kind: string, id: string]
  removeAttachment: [index: number]
  retryAttachment: [index: number]
}>()
const { t } = useI18n()
const expanded = ref(false)
const total = computed(() => props.attachments.length + props.references.length)
const collapsible = computed(() => total.value > COLLAPSE_THRESHOLD)
const visibleAttachments = computed(() => {
  if (!collapsible.value || expanded.value) return props.attachments
  return props.attachments.slice(0, COLLAPSED_VISIBLE)
})
const visibleReferences = computed(() => {
  if (!collapsible.value || expanded.value) return props.references
  const remaining = Math.max(0, COLLAPSED_VISIBLE - visibleAttachments.value.length)
  return props.references.slice(0, remaining)
})
const hiddenCount = computed(() => Math.max(0, total.value - COLLAPSED_VISIBLE))
watch(collapsible, value => { if (!value) expanded.value = false })

function referenceIcon(ref: ContextRefItem): IconName {
  if (ref.unavailable) return 'info'
  if (ref.kind === 'skill') return 'skills'
  if (ref.kind === 'mcp' || ref.kind === 'plugin') return 'plugin'
  if (ref.kind === 'folder') return 'folder'
  return 'fileText'
}
function attachmentIcon(attachment: Attachment): IconName {
  return isImageDisplayAttachment(attachment) ? 'image' : 'fileText'
}
function attachmentMeta(attachment: Attachment): string {
  if (attachment.kind === 'failed') return attachment.error || 'FAILED'
  const subtype = attachment.mime.includes('/') ? attachment.mime.split('/')[1] : attachment.mime
  const size = typeof attachment.size === 'number' ? `${Math.max(1, Math.round(attachment.size / 1024))} KB` : ''
  return [subtype.toUpperCase(), size].filter(Boolean).join(' · ')
}
</script>

<template>
  <div
    class="composer-chip-zone chat-collapse-region"
    :class="{ 'is-empty': total === 0 }"
    data-testid="composer-chip-zone"
    :aria-label="t('chat.references.all')"
  >
    <div v-if="total" class="composer-chip-zone__list chat-attachments">
      <div
        v-for="(attachment, index) in visibleAttachments"
        :key="`attachment:${attachment.local_id}`"
        class="composer-chip attachment-chip"
        :class="{ 'attachment-chip--busy': isAttachmentBusy(attachment), 'attachment-chip--failed': attachment.kind === 'failed' }"
        :title="attachment.error || attachment.name"
      >
        <span class="attachment-chip__icon" aria-hidden="true">
          <span v-if="isAttachmentBusy(attachment)" class="spinner attachment-chip__spinner" />
          <Icon v-else-if="attachment.kind === 'failed'" name="info" :size="15" />
          <img v-else-if="isImageDisplayAttachment(attachment) && attachment.dataUrl" class="composer-chip__thumb" :src="attachment.dataUrl" alt="" />
          <Icon v-else :name="attachmentIcon(attachment)" :size="15" />
        </span>
        <span class="attachment-chip__name">{{ attachment.name }}</span>
        <span class="attachment-chip__meta">{{ attachmentMeta(attachment) }}</span>
        <button
          v-if="attachment.kind === 'failed' && attachment.file"
          type="button"
          class="composer-chip__remove attachment-action"
          :aria-label="t('chat.retry')"
          @click="emit('retryAttachment', index)"
        >
          <Icon name="refresh" :size="12" />
        </button>
        <button
          type="button"
          class="composer-chip__remove attachment-action attachment-remove"
          :aria-label="t('chat.remove')"
          @click="emit('removeAttachment', index)"
        >
          <Icon name="x" :size="12" />
        </button>
      </div>

      <div
        v-for="ref in visibleReferences"
        :key="`${ref.kind}:${ref.id}`"
        class="composer-chip attachment-chip"
        :class="{ 'attachment-chip--failed': ref.unavailable }"
        :data-reference-kind="ref.kind"
        :title="ref.unavailableReason || ref.description || ref.path || ref.id"
      >
        <span class="attachment-chip__icon" aria-hidden="true">
          <Icon :name="referenceIcon(ref)" :size="15" />
        </span>
        <span class="attachment-chip__name">@{{ ref.label }}</span>
        <button
          type="button"
          class="composer-chip__remove attachment-action attachment-remove"
          :aria-label="t('chat.remove')"
          @click="emit('removeReference', ref.kind, ref.id)"
        >
          <Icon name="x" :size="12" />
        </button>
      </div>
    </div>
    <button
      v-if="collapsible"
      type="button"
      class="composer-chip-zone__toggle"
      data-testid="reference-chip-toggle"
      :aria-expanded="expanded"
      @click="expanded = !expanded"
    >
      <Icon :name="expanded ? 'arrowUp' : 'chevronDown'" :size="13" aria-hidden="true" />
      {{ expanded
        ? t('chat.references.showLess')
        : t('chat.references.showMore', { hidden: hiddenCount, total }) }}
    </button>
  </div>
</template>

<style scoped>
.composer-chip-zone {
  --composer-chip-row-height: 36px;
  display: flex;
  align-items: flex-start;
  gap: var(--sp-2);
  min-height: var(--composer-chip-row-height);
  padding: 0 var(--sp-3);
  border-bottom: 1px solid transparent;
}
.composer-chip-zone:not(.is-empty) {
  padding-top: var(--sp-1);
  padding-bottom: var(--sp-1);
  border-bottom-color: var(--border);
}
.composer-chip-zone__list {
  display: flex;
  flex: 1 1 auto;
  flex-wrap: wrap;
  gap: var(--sp-1);
  min-width: 0;
}
.composer-chip {
  min-height: 32px;
}
.composer-chip__thumb {
  width: 16px;
  height: 16px;
  border-radius: var(--radius-sm);
  object-fit: cover;
}
.composer-chip__remove {
  flex: 0 0 32px;
  width: 32px;
  min-width: 32px;
  height: 32px;
  min-height: 32px;
}
.composer-chip-zone__toggle {
  display: inline-flex;
  flex: 0 0 auto;
  align-items: center;
  justify-content: center;
  gap: var(--sp-1);
  min-width: 32px;
  min-height: 32px;
  padding: 0 var(--sp-2);
  border: 0;
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-muted);
  cursor: pointer;
  font: inherit;
  font-size: var(--fs-xs);
}
.composer-chip-zone__toggle:hover,
.composer-chip-zone__toggle:focus-visible {
  background: var(--bg-hover);
  color: var(--text);
}
@media (prefers-reduced-motion: reduce) {
  .composer-chip-zone,
  .composer-chip,
  .composer-chip-zone__toggle { transition: none; }
}
</style>
