<!--
  MallowSettingsToggle.vue — 设置页 Mallow 桌宠开关。
  遗留补齐（2026-11-30 P7）：此前桌宠只能经托盘恢复，设置页没有开关。

  真实接线，不做假开关：
  - 开关读/写真实偏好存储 `marguerite.mallow-pet.prefs.v1`（与
    `useMallowPet` / App.vue onMounted 同一个 key）：默认开（缺省
    visible=true，与桌宠默认开一致）；损坏/非法时逐项回退默认值。
  - 在桌面壳里时，开关同时调真实 Tauri 命令 `mallow_pet_show` /
    `mallow_pet_hide`（与托盘同一批命令，`mallow_pet.rs`），窗口
    立即显/隐；命令失败时原样显示错误，不谎报成功。
  - 不在桌面壳里（无 invoke）时，开关只写偏好并明示“已保存，下次在
    桌面端启动时生效”——App.vue 启动时读同一偏好决定是否自动唤醒
    桌宠。绝不谎称窗口已打开。

  挂载点（宿主合并时接）：设置页外观分区（路由 /settings/appearance
  附近的偏好区）挂一行即可；本组件不改路由、不改 App.vue。
  集成说明见 `docs/design/mallow-settings-toggle-2026-11-30.md`。
-->
<template>
  <section class="mallow-settings" :aria-label="t('mallowSettings.ariaLabel')">
    <div class="mallow-settings__row">
      <div class="mallow-settings__text">
        <h3 class="mallow-settings__title">{{ t('mallowSettings.title') }}</h3>
        <p class="mallow-settings__desc">
          {{ t('mallowSettings.desc') }}
        </p>
        <p class="mallow-settings__status" data-testid="mallow-settings-status" role="status">
          {{ statusText }}
        </p>
      </div>
      <button
        type="button"
        class="mallow-settings__switch"
        data-testid="mallow-settings-toggle"
        role="switch"
        :aria-checked="enabled"
        :disabled="busy"
        @click="onToggle"
      >
        {{ enabled ? t('mallowSettings.on') : t('mallowSettings.off') }}
      </button>
    </div>
    <p v-if="note" class="mallow-settings__note" data-testid="mallow-settings-note">
      {{ note }}
    </p>
  </section>
</template>

<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  loadMallowPetPreferences,
  saveMallowPetPreferences,
} from '../../composables/useMallowPet'
import type { MallowPetPreferences } from '../../composables/useMallowPet'

const { t } = useI18n()

export type MallowSettingsInvoke = (
  command: string,
  args?: Record<string, unknown>,
) => Promise<unknown>

export interface MallowSettingsToggleProps {
  /** 桌面壳的 Tauri invoke；不传 = 不在桌面壳里，只写偏好。 */
  invoke?: MallowSettingsInvoke | null
  /** 注入 storage，便于测试；默认 window.localStorage。 */
  storage?: Pick<Storage, 'getItem' | 'setItem'> | null
}

const props = withDefaults(defineProps<MallowSettingsToggleProps>(), {
  invoke: null,
  storage: undefined,
})

const prefs = ref<MallowPetPreferences>(loadMallowPetPreferences(props.storage ?? undefined))
const busy = ref(false)
const note = ref('')
const lastAction = ref<'shown' | 'hidden' | 'saved' | 'failed' | null>(null)
const lastError = ref('')

const enabled = computed(() => prefs.value.visible)

const statusText = computed(() => {
  if (lastAction.value === 'failed' && lastError.value) return `操作失败：${lastError.value}`
  if (lastAction.value === 'shown') return '桌宠已显示'
  if (lastAction.value === 'hidden') return '桌宠已隐藏'
  if (lastAction.value === 'saved') return '偏好已保存，下次在桌面端启动时生效'
  return prefs.value.visible ? '桌宠已开启' : '桌宠已关闭'
})

function persist(next: MallowPetPreferences): boolean {
  const ok = saveMallowPetPreferences(next, props.storage ?? undefined)
  if (ok) prefs.value = { ...next }
  return ok
}

async function onToggle(): Promise<void> {
  if (busy.value) return
  const nextEnabled = !prefs.value.visible
  const next: MallowPetPreferences = { ...prefs.value, visible: nextEnabled }
  busy.value = true
  lastError.value = ''
  try {
    if (props.invoke) {
      // 先调真实命令：窗口显/隐成功了再写偏好；命令失败不改偏好，
      // 状态原样显示错误，不谎报。
      const command = nextEnabled ? 'mallow_pet_show' : 'mallow_pet_hide'
      await props.invoke(command)
      if (!persist(next)) {
        lastAction.value = nextEnabled ? 'shown' : 'hidden'
        note.value = '桌宠窗口已切换，但偏好未能保存（存储不可用），下次启动可能恢复原状。'
        return
      }
      lastAction.value = nextEnabled ? 'shown' : 'hidden'
      note.value = ''
    } else {
      if (!persist(next)) {
        lastAction.value = 'failed'
        lastError.value = '偏好未能保存（存储不可用）'
        note.value = ''
        return
      }
      lastAction.value = 'saved'
      note.value = '当前不在桌面端：只保存了偏好，桌宠窗口本身没有变化；下次在桌面端启动时按偏好显示。'
    }
  } catch (error) {
    lastAction.value = 'failed'
    lastError.value = error instanceof Error ? error.message : String(error)
    note.value = '偏好未改动，可稍后重试，或经托盘恢复桌宠。'
  } finally {
    busy.value = false
  }
}
</script>

<style scoped>
.mallow-settings {
  border: 1px solid var(--mode-border, var(--hairline));
  border-radius: var(--radius-lg);
  padding: var(--sp-4);
  background: var(--mode-surface, transparent);
  color: var(--mode-ink, inherit);
}
.mallow-settings__row {
  display: flex;
  gap: var(--sp-4);
  align-items: flex-start;
  justify-content: space-between;
}
.mallow-settings__title {
  margin: 0;
  font-size: var(--fs-md);
}
.mallow-settings__desc {
  margin: var(--sp-2) 0 0;
  font-size: 13px;
  line-height: 1.5;
  color: var(--mode-muted, inherit);
}
.mallow-settings__status {
  margin: var(--sp-2) 0 0;
  font-size: 13px;
}
.mallow-settings__switch {
  flex: none;
  cursor: pointer;
  border: 1px solid var(--mode-border, var(--hairline-strong));
  border-radius: 999px;
  background: var(--mode-surface-raised, transparent);
  color: inherit;
  padding: 6px 18px;
  font: inherit;
  font-size: 13px;
}
.mallow-settings__switch:disabled {
  cursor: not-allowed;
  opacity: 0.5;
}
.mallow-settings__note {
  margin: var(--sp-3) 0 0;
  font-size: 13px;
  line-height: 1.5;
  color: var(--mode-muted, inherit);
}
</style>
