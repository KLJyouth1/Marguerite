<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from 'vue'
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
  // 失败原因（HTTP 状态/网关原文）放在 title，chip 上只说人话：否则一行英文
  // 技术串会在中文界面里当正文显示，且把 32px 的 chip 撑成两行。
  if (attachment.kind === 'failed') return t('chat.attachmentFailed')
  const subtype = attachment.mime.includes('/') ? attachment.mime.split('/')[1] : attachment.mime
  const size = typeof attachment.size === 'number' ? `${Math.max(1, Math.round(attachment.size / 1024))} KB` : ''
  return [subtype.toUpperCase(), size].filter(Boolean).join(' · ')
}
function attachmentTitle(attachment: Attachment): string {
  if (attachment.kind === 'failed' && attachment.error) return `${attachment.name}\n${attachment.error}`
  return attachment.name
}

// 大图（>2MB）走 staged 上传，没有 dataUrl；用本地文件生成 object URL 才有缩略图。
// 生命周期跟附件集合绑定：移除附件即 revoke，避免长会话里累积 blob。
const stagedPreviews = ref<Record<number, string>>({})
function supportsObjectUrl(): boolean {
  return typeof URL !== 'undefined' && typeof URL.createObjectURL === 'function'
}
watch(
  () => props.attachments.map(attachment => `${attachment.local_id}:${attachment.kind}:${attachment.file ? 1 : 0}`).join('|'),
  () => {
    const next: Record<number, string> = {}
    for (const attachment of props.attachments) {
      if (attachment.dataUrl) continue
      if (attachment.kind !== 'staged' || !attachment.file) continue
      if (!isImageDisplayAttachment(attachment) || !supportsObjectUrl()) continue
      next[attachment.local_id] = stagedPreviews.value[attachment.local_id] ?? URL.createObjectURL(attachment.file)
    }
    for (const [id, url] of Object.entries(stagedPreviews.value)) {
      if (!(Number(id) in next)) URL.revokeObjectURL(url)
    }
    stagedPreviews.value = next
  },
  { immediate: true },
)
onBeforeUnmount(() => {
  for (const url of Object.values(stagedPreviews.value)) URL.revokeObjectURL(url)
  stagedPreviews.value = {}
})
function attachmentPreview(attachment: Attachment): string | undefined {
  return attachment.dataUrl || stagedPreviews.value[attachment.local_id]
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
        :title="attachmentTitle(attachment)"
      >
        <span class="attachment-chip__icon" aria-hidden="true">
          <span v-if="isAttachmentBusy(attachment)" class="spinner attachment-chip__spinner" />
          <Icon v-else-if="attachment.kind === 'failed'" name="info" :size="15" />
          <img v-else-if="isImageDisplayAttachment(attachment) && attachmentPreview(attachment)" class="composer-chip__thumb" :src="attachmentPreview(attachment)" alt="" />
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
  padding-top: 2px;
  padding-bottom: 2px;
  border-bottom-color: var(--border);
}
/* 没有引用/附件时不留空行：36px 的占位带会在输入框上方凭空多出一条空白，
   而这里本来什么都没有。有 chip 时行高仍由 --composer-chip-row-height 保证。 */
.composer-chip-zone.is-empty {
  min-height: 0;
  padding-block: 0;
  border-bottom-width: 0;
}
.composer-chip-zone__list {
  display: flex;
  flex: 1 1 auto;
  flex-wrap: wrap;
  gap: var(--sp-1);
  min-width: 0;
}
/* chip 外观真正生效的位置就在这里：chip 由本组件渲染，父级 ChatComposer 的
   scoped 样式到不了子组件的内部节点（此前那套 .attachment-chip* 规则整块是
   死样式，真机表现为无边框、无内边距、16px 字、超长文件名把 chip 撑成两行）。 */
.composer-chip {
  display: inline-flex;
  align-items: center;
  gap: 0.375rem;
  min-height: 26px;
  max-width: min(100%, 360px);
  padding: 2px 6px;
  background: var(--bg-elevated);
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  font-size: var(--fs-xs);
}
.chat-attachments .composer-chip {
  max-width: min(100%, 360px);
}
.attachment-chip--busy {
  opacity: 0.7;
}
.attachment-chip--failed {
  border-color: color-mix(in srgb, var(--danger) 38%, var(--border));
  background: color-mix(in srgb, var(--danger) 8%, var(--bg-elevated));
}
.attachment-chip--failed .attachment-chip__icon,
.attachment-chip--failed .attachment-chip__meta {
  color: var(--danger);
}
.attachment-chip__icon {
  display: inline-flex;
  flex: 0 0 16px;
  align-items: center;
  justify-content: center;
  width: 16px;
  height: 16px;
  color: var(--text-muted);
}
.attachment-chip__spinner {
  width: 12px;
  height: 12px;
  border: 2px solid var(--text-muted);
  border-top-color: transparent;
  border-radius: 50%;
  animation: spin var(--dur-ambient-800) linear infinite;
}
.attachment-chip__name {
  min-width: 0;
  max-width: 150px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-weight: 500;
}
.attachment-chip__meta {
  min-width: 0;
  max-width: 150px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--text-dim);
  font-size: var(--fs-2xs);
}
.composer-chip__thumb {
  width: 16px;
  height: 16px;
  border-radius: var(--radius-sm);
  object-fit: cover;
}
.composer-chip__remove {
  flex: 0 0 24px;
  width: 24px;
  min-width: 24px;
  height: 24px;
  min-height: 24px;
}
/* 图标按钮复位：模板同时挂了 attachment-action，class 仍在用，样式必须在这里
   落地（父组件的同名规则同样够不到子组件内部）。 */
.attachment-action {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  padding: 0;
  background: none;
  border: none;
  border-radius: var(--radius-sm);
  cursor: pointer;
  color: var(--text-muted);
  font-size: var(--fs-sm);
}
.attachment-action:hover,
.attachment-action:focus-visible {
  color: var(--text);
  background: var(--bg-hover);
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
