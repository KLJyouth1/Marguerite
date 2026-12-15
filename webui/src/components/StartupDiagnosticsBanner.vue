<script setup lang="ts">
/**
 * 启动期诊断提示条（非阻塞、可关闭）。
 *
 * 数据源：桌面壳的 `app_startup_diagnostics` 命令 —— 它只返回 `AppState::new()`
 * 时冻结的文案（`models.json` 损坏/无法读取时才有值），**不重新加载模型配置**。
 * 无问题返回空数组时本组件不渲染任何节点；浏览器形态（无 Tauri）同样保持静默。
 */
import { onMounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import { getTauriInvoke } from '@/utils/tauriBridge'

const { t } = useI18n()
const messages = ref<string[]>([])
const dismissed = ref(false)

onMounted(async () => {
  const invoke = getTauriInvoke()
  if (!invoke) return
  try {
    const result = await invoke('app_startup_diagnostics')
    if (Array.isArray(result)) {
      messages.value = result.filter(
        (item): item is string => typeof item === 'string' && item.trim() !== '',
      )
    }
  } catch (error) {
    // 诊断读取失败不该反过来打扰用户：横幅不出，失败原因进控制台以供诊断。
    console.warn('[startup-diagnostics] 启动诊断读取失败，横幅不展示', error)
  }
})

function dismiss(): void {
  dismissed.value = true
}
</script>

<template>
  <div
    v-if="messages.length > 0 && !dismissed"
    class="startup-diagnostics"
    role="status"
    aria-live="polite"
    data-testid="startup-diagnostics-banner"
  >
    <span class="startup-diagnostics__icon" aria-hidden="true">
      <Icon name="info" :size="15" />
    </span>
    <div class="startup-diagnostics__copy">
      <strong class="startup-diagnostics__title">{{ t('startupDiagnostics.title') }}</strong>
      <p class="startup-diagnostics__body">{{ t('startupDiagnostics.body') }}</p>
      <p class="startup-diagnostics__advice">{{ t('startupDiagnostics.advice') }}</p>
      <ul class="startup-diagnostics__details">
        <li v-for="(message, index) in messages" :key="index">
          <code>{{ message }}</code>
        </li>
      </ul>
    </div>
    <button
      type="button"
      class="startup-diagnostics__dismiss"
      :aria-label="t('startupDiagnostics.dismiss')"
      :title="t('startupDiagnostics.dismiss')"
      data-testid="startup-diagnostics-dismiss"
      @click="dismiss"
    >
      <Icon name="x" :size="13" />
    </button>
  </div>
</template>

<style scoped>
.startup-diagnostics {
  display: flex;
  align-items: flex-start;
  flex-wrap: wrap;
  gap: var(--sp-2);
  padding: 9px var(--sp-3);
  border: 1px solid color-mix(in srgb, var(--warning, var(--accent)) 34%, var(--border));
  border-radius: var(--radius-sm);
  background: color-mix(in srgb, var(--warning, var(--accent)) 8%, var(--bg-elevated));
  color: var(--text);
}

.startup-diagnostics__icon {
  display: inline-flex;
  flex-shrink: 0;
  padding-top: 1px;
  color: var(--warning, var(--accent));
}

.startup-diagnostics__copy {
  flex: 1 1 320px;
  min-width: 0;
}

.startup-diagnostics__title,
.startup-diagnostics__body,
.startup-diagnostics__advice {
  margin: 0;
}

.startup-diagnostics__title {
  font-size: var(--fs-sm);
  font-weight: 650;
}

.startup-diagnostics__body,
.startup-diagnostics__advice {
  margin-top: 2px;
  font-size: var(--fs-xs);
  line-height: 1.55;
  color: var(--text-muted);
}

.startup-diagnostics__details {
  margin: var(--sp-1) 0 0;
  padding-left: var(--sp-4);
  font-size: var(--fs-xs);
  color: var(--text-dim);
}

.startup-diagnostics__details code {
  overflow-wrap: anywhere;
  font-family: var(--font-mono);
}

.startup-diagnostics__dismiss {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex-shrink: 0;
  padding: 3px;
  border: 1px solid color-mix(in srgb, var(--border) 70%, transparent);
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text);
  cursor: pointer;
}

.startup-diagnostics__dismiss:hover {
  background: var(--bg-hover);
}

.startup-diagnostics__dismiss:focus-visible {
  outline: none;
  box-shadow: var(--focus-ring);
}
</style>
