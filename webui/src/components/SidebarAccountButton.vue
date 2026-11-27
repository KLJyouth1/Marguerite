<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import { usePlatform, type LicenseStatus } from '@/platform'

const emit = defineEmits<{ open: [] }>()
const { t } = useI18n()
const platform = usePlatform()
const status = ref<LicenseStatus | null>(null)

const active = computed(() => (
  status.value?.state === 'active' || status.value?.state === 'offline_grace'
))
const label = computed(() => (
  active.value ? t('account.sidebar.signedIn') : t('account.sidebar.signIn')
))
const stateLabel = computed(() => (
  active.value ? t('account.sidebar.activeHint') : t('account.sidebar.restrictedHint')
))

async function refresh() {
  if (typeof platform.license.getStatus !== 'function') return
  try {
    status.value = await platform.license.getStatus()
  } catch {
    status.value = null
  }
}

onMounted(() => {
  void refresh()
  window.addEventListener('marguerite:license-changed', refresh)
})
onUnmounted(() => {
  window.removeEventListener('marguerite:license-changed', refresh)
})
</script>

<template>
  <button
    type="button"
    class="sidebar-fn-item sidebar-account"
    data-icon="account"
    data-testid="sidebar-account"
    data-entry-scope="global"
    :aria-label="`${label} — ${stateLabel}`"
    v-tip="`${label} — ${stateLabel}`"
    @click="emit('open')"
  >
    <span
      class="sidebar-account__avatar"
      :class="{ 'sidebar-account__avatar--active': active }"
      aria-hidden="true"
    >
      <Icon name="user" :size="14" />
      <i v-if="active" class="sidebar-account__dot"></i>
    </span>
    <span class="sidebar-fn-label">{{ label }}</span>
  </button>
</template>

<style scoped>
.sidebar-account {
  min-width: 0;
}
/* The 24px avatar is taller than the 16px footer glyphs; trim one pixel of
   vertical padding so the account row stays the same height as Settings. The
   footer context is required to outrank `.sidebar-foot .sidebar-fn-item`. */
.sidebar-foot .sidebar-account {
  padding-block: 8px;
}
.sidebar-account__avatar {
  position: relative;
  display: inline-flex;
  width: 24px;
  height: 24px;
  flex: 0 0 24px;
  align-items: center;
  justify-content: center;
  margin-inline: -4px;
  border: 1px solid color-mix(in srgb, var(--border) 82%, var(--accent));
  border-radius: 50%;
  background:
    radial-gradient(circle at 32% 24%, color-mix(in srgb, var(--accent) 28%, transparent), transparent 58%),
    color-mix(in srgb, var(--surface-2) 88%, var(--accent));
  color: color-mix(in srgb, var(--accent) 72%, var(--text));
}
.sidebar-account__avatar--active {
  border-color: color-mix(in srgb, var(--ok) 48%, var(--border));
}
.sidebar-account__dot {
  position: absolute;
  right: -1px;
  bottom: 0;
  width: 7px;
  height: 7px;
  border: 1.5px solid var(--sidebar-bg, var(--bg-surface));
  border-radius: 50%;
  background: var(--ok);
}
.sidebar--icons .sidebar-account__avatar {
  margin-inline: 0;
}
</style>