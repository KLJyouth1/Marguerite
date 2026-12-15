<!--
  VmSessionMonitor.vue — VM 控制台第三区：电脑操控会话 + 待审批队列 + 审批策略。

  诚实纪律：会话与待审批队列只渲染网关 vm.sessions.list / vm.approvals.list 的
  真实回包；方法未上线时显示「等待网关」空态。缩略图是占位框（登记通道上线前
  不画假截图）。审批策略是本机配置，localStorage 持久化。
-->
<template>
  <section class="vm-panel" data-testid="vm-session-panel">
    <div class="vm-panel__head">
      <h2 class="vm-panel__title">{{ t('vm.sessions.heading') }}</h2>
      <span v-if="!vm.sessions.length" class="vm-badge">{{ waitingBadge }}</span>
    </div>

    <div v-if="vm.sessions.length" class="vm-table-wrap">
      <table class="vm-table" data-testid="vm-session-table">
        <thead>
          <tr>
            <th>{{ colLabel('id') }}</th>
            <th>{{ colLabel('started') }}</th>
            <th>{{ colLabel('app') }}</th>
            <th>{{ colLabel('status') }}</th>
            <th>{{ colLabel('shot') }}</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="session in vm.sessions" :key="session.id">
            <td class="vm-session-id">{{ session.id }}</td>
            <td>{{ session.startedAtMs ? formatTime(session.startedAtMs) : '—' }}</td>
            <td>{{ sessionApp(session) }}</td>
            <td>
              <span
                class="vm-badge"
                :class="sessionBadgeClass(session.status)"
              >{{ sessionLabel(session.status) }}</span>
              <span v-if="session.needsApproval" class="vm-badge vm-badge--warn" data-testid="vm-approval-flag">
                {{ t('vm.sessions.approvalNeeded') }}
              </span>
            </td>
            <td>
              <div class="vm-thumb">{{ t('vm.sessions.thumbPlaceholder') }}</div>
            </td>
          </tr>
        </tbody>
      </table>
    </div>
    <p v-else class="vm-empty" data-testid="vm-session-empty">{{ t('vm.sessions.empty') }}</p>

    <div class="vm-panel__head">
      <h3 class="vm-panel__title">{{ t('vm.sessions.approvalsHeading') }}</h3>
      <span class="vm-badge">{{ t('vm.sessions.approvalsCount', { count: vm.approvals.length }) }}</span>
    </div>
    <div v-if="vm.approvals.length" class="vm-approvals" data-testid="vm-approval-queue">
      <div v-for="approval in vm.approvals" :key="approval.id" class="vm-approval-row">
        <div class="vm-approval-row__copy">
          <strong>{{ approval.action || '?' }}<template v-if="approval.target"> → {{ approval.target }}</template></strong>
          <span class="vm-approval-row__meta">
            {{ approval.sessionId || approval.id }}
            <template v-if="approval.requestedAtMs"> · {{ formatTime(approval.requestedAtMs) }}</template>
          </span>
        </div>
        <div class="vm-approval-row__actions">
          <button
            type="button"
            class="btn btn--sm btn--primary"
            data-testid="vm-approval-allow"
            @click="void vm.decideApproval(approval, true)"
          >{{ t('vm.sessions.allow') }}</button>
          <button
            type="button"
            class="btn btn--sm btn--ghost"
            data-testid="vm-approval-deny"
            @click="void vm.decideApproval(approval, false)"
          >{{ t('vm.sessions.deny') }}</button>
        </div>
      </div>
    </div>
    <p v-else class="vm-empty" data-testid="vm-approval-empty">{{ t('vm.sessions.approvalsEmpty') }}</p>

    <div class="vm-policy" role="radiogroup" :aria-label="t('vm.sessions.policyHeading')" data-testid="vm-policy-group">
      <label
        v-for="policy in policies"
        :key="policy"
        class="vm-policy__option"
        :class="{ 'is-active': vm.approvalPolicy === policy }"
        :data-testid="`vm-policy-${policy}`"
      >
        <input
          type="radio"
          name="vm-approval-policy"
          :value="policy"
          :checked="vm.approvalPolicy === policy"
          @change="vm.setApprovalPolicy(policy)"
        />
        {{ t(`vm.sessions.policy.${policy}`) }}
      </label>
    </div>
    <p class="vm-panel__hint">{{ t('vm.sessions.policyNote') }}</p>
  </section>
</template>

<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { useVmStore, VM_APPROVAL_POLICIES } from '@/stores/vm'
import type { VmControlSessionInfo } from '@/types/rpc'

const { t } = useI18n()
const vm = useVmStore()

const policies = VM_APPROVAL_POLICIES

const waitingBadge = computed(() =>
  vm.vmApiAvailable ? t('vm.sessions.waitingStream') : t('vm.reasons.gatewayPending'),
)

function sessionLabel(status: VmControlSessionInfo['status']): string {
  if (status === 'running' || status === 'finished' || status === 'blocked') {
    return t(`vm.sessions.state.${status}`)
  }
  return String(status ?? '—')
}

function sessionBadgeClass(status: VmControlSessionInfo['status']): string {
  if (status === 'running') return 'vm-badge--ok'
  if (status === 'blocked') return 'vm-badge--danger'
  return ''
}

function formatTime(ms: number): string {
  const date = new Date(ms)
  return Number.isNaN(date.getTime()) ? String(ms) : date.toLocaleString()
}

/** 列头文案：键名经插值解析，与 policy/state 同一写法（避免点键被误读为域名）。 */
function colLabel(col: string): string {
  return t(`vm.sessions.col.${col}`)
}

/** 会话受控应用名；缺省显示占位破折号。 */
function sessionApp(session: VmControlSessionInfo): string {
  return session.app || '—'
}
</script>
