<script setup lang="ts">
/**
 * 诚实边界徽标（工单 #38 前端面）：凡是「前端已记录/已提示，但后端尚未执行或拦截」
 * 的能力，都用这一枚小胶囊统一标注，绝不把 UI 壳伪装成真实闸门。
 *
 * 这是纪律要求：审计里多处是「半有 = UI 壳 + 诚实空态」，界面必须能一眼看出
 * 哪一条动作是真实的、哪一条只是待接线。
 */
import { useI18n } from 'vue-i18n'

const props = defineProps<{
  /** 具体边界说明（如「多图参考尚未进入 provider 请求」）；留空只显示通用文案。 */
  reason?: string
}>()

const { t } = useI18n()
void props
</script>

<template>
  <span
    class="pending"
    :title="reason || t('studio.pending.label')"
    data-testid="studio-pending-badge"
  >
    <span class="pending__dot" aria-hidden="true" />
    <span class="pending__text">{{ t('studio.pending.label') }}</span>
    <span v-if="reason" class="pending__reason">{{ reason }}</span>
  </span>
</template>

<style scoped>
.pending {
  display: inline-flex;
  align-items: center;
  gap: var(--sp-1);
  padding: 2px 7px;
  border-radius: var(--radius-pill);
  border: 1px dashed color-mix(in srgb, var(--warn) 55%, var(--border));
  background: color-mix(in srgb, var(--warn) 10%, transparent);
  color: var(--warn);
  font-size: var(--fs-2xs);
  line-height: 1.5;
}
.pending__dot {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--warn);
  flex: 0 0 auto;
}
.pending__text {
  font-weight: 600;
  white-space: nowrap;
}
.pending__reason {
  color: var(--text-muted);
}
</style>
