<!-- RoleRouteTable — W3 智能体角色路由表（只读）。
     数据源：`agent.roles.get`（内置角色表 + config.agent.roles 覆盖 + 生效表）。
     本组件只读：不做编辑入口；写入走设置页的 config 面（agent.roles.set）。 -->
<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { t } from '@/i18n'
import {
  agentRolesGet,
  effectiveRoleRows,
  governanceError,
  type AgentRoles,
} from '@/api/governance'

const props = defineProps<{
  /** 宿主已持有数据时直接传入；未传时组件自行拉取 agent.roles.get。 */
  roles?: AgentRoles | null
}>()

const fetched = ref<AgentRoles | null>(null)
const error = ref<string | null>(null)
const loading = ref(false)

const data = computed<AgentRoles | null>(() => props.roles ?? fetched.value)
const rows = computed(() => (data.value ? effectiveRoleRows(data.value) : []))

onMounted(async () => {
  if (props.roles != null) return
  loading.value = true
  try {
    const result = await agentRolesGet()
    const err = governanceError(result)
    if (err) {
      error.value = err
    } else {
      fetched.value = result.roles ?? null
    }
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e)
  } finally {
    loading.value = false
  }
})
</script>

<template>
  <section class="role-table" role="region" :aria-label="String(t('agentGovernance.roleRoute.title'))">
    <h3 class="role-table__title">{{ t('agentGovernance.roleRoute.title') }}</h3>
    <p v-if="error" class="role-table__error">{{ error }}</p>
    <p v-else-if="loading" class="role-table__hint">{{ t('shared.loading') }}</p>
    <p v-else-if="!rows.length" class="role-table__hint">{{ t('agentGovernance.roleRoute.empty') }}</p>
    <table v-else class="role-table__grid">
      <thead>
        <tr>
          <th scope="col">{{ t('agentGovernance.roleRoute.role') }}</th>
          <th scope="col">{{ t('agentGovernance.roleRoute.model') }}</th>
          <th scope="col">{{ t('agentGovernance.roleRoute.source') }}</th>
        </tr>
      </thead>
      <tbody>
        <tr v-for="row in rows" :key="row.role">
          <td class="role-table__role">{{ row.role }}</td>
          <td class="role-table__model">{{ row.model }}</td>
          <td class="role-table__source">
            {{ row.overridden
              ? t('agentGovernance.roleRoute.sourceOverride')
              : t('agentGovernance.roleRoute.sourceBuiltin') }}
          </td>
        </tr>
      </tbody>
    </table>
  </section>
</template>

<style scoped>
.role-table {
  display: grid;
  gap: var(--sp-2);
  padding: var(--sp-3);
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-surface);
  color: var(--text);
}
.role-table__title { margin: 0; font-size: var(--fs-sm); font-weight: 700; }
.role-table__hint { margin: 0; font-size: var(--fs-xs); color: var(--text-muted); }
.role-table__error { margin: 0; font-size: var(--fs-xs); color: var(--danger); word-break: break-word; }
.role-table__grid {
  width: 100%;
  border-collapse: collapse;
  font-size: var(--fs-xs);
}
.role-table__grid th {
  text-align: left;
  color: var(--text-muted);
  font-weight: 600;
  padding: 2px var(--sp-2);
  border-bottom: 1px solid var(--border);
}
.role-table__grid td {
  padding: 2px var(--sp-2);
  border-bottom: 1px solid var(--border);
}
.role-table__model { font-family: var(--font-mono, monospace); }
.role-table__source { color: var(--text-muted); }
</style>
