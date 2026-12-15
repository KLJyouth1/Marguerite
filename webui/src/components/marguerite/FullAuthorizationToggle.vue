<!-- FullAuthorizationToggle.vue — 审批卡“完全授权”开关。
     供设置页 / 工具链区复用：一个原生复选框 + 说明文字 + 开启时
     的风险提示 + 本地审批记录条数（只读）。
     开关本身不执行任何操作，只读写 useFullAuthorization 的偏好；
     真正的跳过发生在 CodingWorkspace / OfficeStudio 的决策点，
     且每次跳过都由它们写审计记录（见接线文档）。 -->
<template>
  <section class="full-auth" data-testid="full-authorization-toggle" :aria-label="t('fullAuthorizationToggle.x60')">
    <label class="full-auth__label">
      <input
        type="checkbox"
        :checked="enabled"
        data-testid="full-authorization-checkbox"
        :aria-describedby="enabled ? 'full-authorization-warning' : undefined"
        @change="onChange"
      />
{{ t('fullAuthorizationToggle.x61') }}
    </label>
    <p class="full-auth__description">{{ description }}</p>
    <p
      v-if="enabled"
      id="full-authorization-warning"
      class="full-auth__warning"
      data-testid="full-authorization-warning"
      role="alert"
    >
      {{ warningTitle }}：{{ warningBody }}
    </p>
    <p class="full-auth__audit" data-testid="full-authorization-audit-count">
{{ t('fullAuthorizationToggle.x62') }} {{ auditLog.length }} {{ t('fullAuthorizationToggle.x63') }}
    </p>
  </section>
</template>

<script setup lang="ts">
import {
  FULL_AUTHORIZATION_DESCRIPTION,
  FULL_AUTHORIZATION_WARNING_BODY,
  FULL_AUTHORIZATION_WARNING_TITLE,
  useFullAuthorization,
} from '../../composables/useFullAuthorization'
import { useI18n } from 'vue-i18n'

const { t } = useI18n()
const fullAuth = useFullAuthorization()
const enabled = fullAuth.enabled
const auditLog = fullAuth.auditLog

const description = FULL_AUTHORIZATION_DESCRIPTION
const warningTitle = FULL_AUTHORIZATION_WARNING_TITLE
const warningBody = FULL_AUTHORIZATION_WARNING_BODY

function onChange(event: Event): void {
  const target = event.target as HTMLInputElement | null
  if (!target) return
  fullAuth.setEnabled(target.checked)
}

defineExpose({
  setEnabled: fullAuth.setEnabled,
  toggle: fullAuth.toggle,
  enabled,
  enabledAt: fullAuth.enabledAt,
  auditLog,
  clearAuditLog: fullAuth.clearAuditLog,
})
</script>

<style>
.full-auth { display: flex; flex-direction: column; gap: var(--sp-2); }
.full-auth__label { display: flex; gap: var(--sp-2); align-items: center; cursor: pointer; font-size: 13px; }
.full-auth__description { color: var(--slate-400); font-size: 11px; margin: 0; line-height: 1.6; }
.full-auth__warning { color: var(--amber); font-size: 12px; margin: 0; line-height: 1.6; }
.full-auth__audit { color: var(--slate-400); font-size: 11px; margin: 0; }
</style>
