<!--
  VmConsoleView.vue — 本地虚拟机控制台（/vm-console）。

  产品叙事：电脑操控在**桌面端内置的本地虚拟机**里执行，与用户自己的系统
  隔离、不打扰用户使用电脑（旧「7×24 云电脑」叙事已下线）。

  四区：状态与生命周期（VmStatusCard）/ 资源与预算（VmResourcePanel）/
  会话监管（VmSessionMonitor）/ 事件日志（VmEventLog）。

  诚实纪律：网关未提供 vm.* 时状态恒为 absent，页面显示「等待网关提供
  vm.status」，按钮禁用并写明原因；本页只读真实握手帧与回包，无假数据。
  vm.* 契约草案见 src/types/rpc.ts 末尾注释块。
-->
<template>
  <div class="control-stage vm-console">
    <header class="control-stage__header">
      <div class="control-stage__title-block">
        <h1 class="control-stage__title">{{ t('vm.view.title') }}</h1>
        <p class="control-stage__subtitle">{{ t('vm.view.subtitle') }}</p>
      </div>
      <div class="control-stage__actions">
        <span
          class="vm-badge"
          :class="vm.vmApiAvailable ? 'vm-badge--ok' : 'vm-badge--warn'"
          data-testid="vm-gateway-badge"
        >
          <Icon name="router" :size="12" aria-hidden="true" />
          {{ vm.vmApiAvailable ? t('vm.view.gatewayReady') : t('vm.view.gatewayPending') }}
        </span>
      </div>
    </header>

    <div class="vm-grid">
      <VmStatusCard />
      <VmResourcePanel />
      <VmSessionMonitor />
      <VmEventLog />
    </div>
  </div>
</template>

<script setup lang="ts">
import { onMounted, onUnmounted } from 'vue'
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import VmStatusCard from '@/components/vm/VmStatusCard.vue'
import VmResourcePanel from '@/components/vm/VmResourcePanel.vue'
import VmSessionMonitor from '@/components/vm/VmSessionMonitor.vue'
import VmEventLog from '@/components/vm/VmEventLog.vue'
import { useVmStore } from '@/stores/vm'
import '@/styles/vm.css'

const { t } = useI18n()
const vm = useVmStore()

// 轮询只在挂载期间运行（与 /team-board 同口径）：离开路由即清理定时器。
const POLL_MS = 5000
let pollTimer: ReturnType<typeof setInterval> | null = null

onMounted(() => {
  void vm.refresh()
  pollTimer = setInterval(() => {
    void vm.refresh()
  }, POLL_MS)
})

onUnmounted(() => {
  if (pollTimer !== null) {
    clearInterval(pollTimer)
    pollTimer = null
  }
})
</script>
