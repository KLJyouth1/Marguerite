<template>
  <div class="control-stage ssh-stage">
    <header class="control-stage__header">
      <div class="control-stage__title-block">
        <h1 class="control-stage__title">{{ t('sshCollab.title') }}</h1>
        <p class="control-stage__subtitle">{{ t('sshCollab.subtitle') }}</p>
      </div>
      <div class="control-stage__actions"><button class="btn btn--ghost" @click="load"><Icon name="refresh" :size="16" /><span>{{ t('sshCollab.refresh') }}</span></button></div>
    </header>
    <section v-if="error" class="ssh-error">{{ error }}</section>
    <section class="ssh-card">
      <div class="ssh-card__title">{{ t('sshCollab.hostListTitle') }}</div>
      <table v-if="hosts.length" class="ssh-table">
        <thead><tr><th>{{ t('sshCollab.col.name') }}</th><th>{{ t('sshCollab.col.host') }}</th><th>{{ t('sshCollab.col.userPort') }}</th><th>{{ t('sshCollab.col.key') }}</th><th>{{ t('sshCollab.col.actions') }}</th></tr></thead>
        <tbody>
          <tr v-for="h in hosts" :key="h.name">
            <td><b>{{ h.name }}</b></td>
            <td>{{ h.host }}</td>
            <td>{{ h.user }}@{{ h.host }}:{{ h.port }}</td>
            <td>{{ h.key || t('sshCollab.defaultAuth') }}</td>
            <td class="ssh-actions">
              <button class="btn btn--sm btn--ghost" :disabled="busy" @click="probe(h.name)">{{ t('sshCollab.probe') }}</button>
              <button class="btn btn--sm btn--ghost" :disabled="busy" @click="remove(h.name)">{{ t('sshCollab.delete') }}</button>
            </td>
          </tr>
        </tbody>
      </table>
      <div v-else class="ssh-empty">{{ t('sshCollab.empty') }}</div>
      <div v-for="(text, n) in probeResults" :key="n" class="ssh-probe"><b>{{ n }}</b>：{{ text }}</div>
      <div class="ssh-form">
        <div class="ssh-card__title">{{ t('sshCollab.addTitle') }}</div>
        <div class="ssh-form__row">
          <input v-model="form.name" class="ssh-input" :placeholder="t('sshCollab.placeholder.name')" />
          <input v-model="form.host" class="ssh-input" :placeholder="t('sshCollab.placeholder.host')" />
          <input v-model="form.user" class="ssh-input" :placeholder="t('sshCollab.placeholder.user')" />
          <input v-model="form.port" class="ssh-input" :placeholder="t('sshCollab.placeholder.port')" />
          <input v-model="form.key" class="ssh-input" :placeholder="t('sshCollab.placeholder.key')" />
          <button class="btn btn--sm btn--primary" :disabled="busy || !form.name || !form.host || !form.user" @click="add">{{ t('sshCollab.add') }}</button>
        </div>
      </div>
      <div class="ssh-form">
        <div class="ssh-card__title">{{ t('sshCollab.execTitle') }}</div>
        <div class="ssh-form__row">
          <select v-model="execHost" class="ssh-input">
            <option value="" disabled>{{ t('sshCollab.placeholder.selectHost') }}</option>
            <option v-for="h in hosts" :key="h.name" :value="h.name">{{ t('sshCollab.execWhere', { name: h.name, user: h.user, host: h.host, port: h.port }) }}</option>
          </select>
          <input v-model="execCmd" class="ssh-input ssh-exec-cmd" :placeholder="t('sshCollab.placeholder.command')" @keyup.enter="runExec" />
          <button class="btn btn--sm btn--primary" :disabled="busy || !execHost || !execCmd.trim()" @click="runExec">{{ t('sshCollab.run') }}</button>
        </div>
        <div v-if="execResult" class="ssh-exec-out">
          <div class="ssh-exec-out__head">{{ t('sshCollab.exitCode', { code: execResult.exitCode ?? '—' }) }} <span :class="execResult.ok ? 'ssh-exec-ok' : 'ssh-exec-fail'">{{ execResult.ok ? t('sshCollab.success') : t('sshCollab.failure') }}</span></div>
          <pre v-if="execResult.stdout">{{ execResult.stdout }}</pre>
          <pre v-if="execResult.stderr" class="ssh-exec-err">{{ execResult.stderr }}</pre>
          <pre v-if="execResult.error" class="ssh-exec-err">{{ execResult.error }}</pre>
        </div>
      </div>
    </section>
  </div>
</template>

<script setup lang="ts">
import { ref, onMounted } from 'vue'
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import { useRpcStore } from '@/stores/rpc'
import { useConfirm } from '@/composables/useConfirm'
const rpc = useRpcStore()
const { t } = useI18n()
const { confirm } = useConfirm()
interface Host { name: string; host: string; port: number; user: string; key?: string | null }
interface Hosts { ok: boolean; entries: Host[]; error?: string }
interface Probe { ok: boolean; message?: string; error?: string }
const hosts = ref<Host[]>([])
const form = ref({ name: '', host: '', user: '', port: '22', key: '' })
const probeResults = ref<Record<string, string>>({})
const busy = ref(false)
const error = ref('')
async function safe<T>(fn: () => Promise<T>): Promise<T | null> { try { return await fn() } catch (e) { error.value = e instanceof Error ? e.message : String(e); return null } }
async function load() {
  const r = await safe(() => rpc.call<Hosts>('collab.ssh.list', {}))
  if (!r) return
  if (r.ok === false) {
    error.value = r.error || t('sshCollab.failure')
    return
  }
  hosts.value = r.entries || []
}
async function add() {
  busy.value = true
  const r = await safe(() => rpc.call<Hosts>('collab.ssh.add', { name: form.value.name, host: form.value.host, user: form.value.user, port: Number(form.value.port || 22), key: form.value.key }))
  if (r?.ok === false) {
    error.value = r.error || t('sshCollab.failure')
  } else if (r) {
    hosts.value = r.entries || []
    form.value = { name: '', host: '', user: '', port: '22', key: '' }
  }
  busy.value = false
}
async function remove(name: string) {
  const target = hosts.value.find(h => h.name === name)
  const where = target
    ? t('sshCollab.deleteWhere', { user: target.user, host: target.host, port: target.port })
    : ''
  const approved = await confirm({
    title: t('sshCollab.deleteTitle'),
    body: t('sshCollab.deleteBody', { name, where }),
    primaryLabel: t('sshCollab.delete'),
  })
  if (!approved) return
  busy.value = true
  const r = await safe(() => rpc.call<Hosts>('collab.ssh.remove', { name }))
  if (r?.ok === false) {
    error.value = r.error || t('sshCollab.failure')
  } else if (r) {
    hosts.value = r.entries || []
  }
  busy.value = false
}
async function probe(name: string) {
  busy.value = true
  const r = await safe(() => rpc.call<Probe>('collab.ssh.probe', { name }))
  if (r) probeResults.value[name] = r.ok ? (r.message || 'OK') : (r.error || t('sshCollab.failure'))
  busy.value = false
}
interface ExecResult { ok: boolean; exitCode?: number | null; stdout?: string; stderr?: string; error?: string }
const execHost = ref('')
const execCmd = ref('')
const execResult = ref<ExecResult | null>(null)
/** 确认框里的命令压成单行并截断，避免超长命令撑爆弹窗。 */
function clipCommand(text: string, max = 160): string {
  const flat = text.replace(/\s+/g, ' ').trim()
  return flat.length > max ? `${flat.slice(0, max)}…` : flat
}
async function runExec() {
  if (!execHost.value || !execCmd.value.trim()) return
  const command = execCmd.value.trim()
  const target = hosts.value.find(h => h.name === execHost.value)
  const where = target
    ? t('sshCollab.execWhere', { name: target.name, user: target.user, host: target.host, port: target.port })
    : execHost.value
  const approved = await confirm({
    title: t('sshCollab.confirmExecTitle'),
    body: t('sshCollab.confirmExecBody', { where, command: clipCommand(command) }),
    primaryLabel: t('sshCollab.run'),
  })
  if (!approved) return
  busy.value = true
  execResult.value = null
  const r = await safe(() => rpc.call<ExecResult>('collab.ssh.exec', { name: execHost.value, command }))
  if (r) execResult.value = r
  busy.value = false
}

onMounted(load)
</script>

<style scoped>
.ssh-stage { padding: 24px 28px; max-width: 1100px; margin: 0 auto; }
.ssh-error { margin: 12px 0; padding: 10px 14px; background: color-mix(in srgb, var(--danger) 10%, var(--card)); border: 1px solid color-mix(in srgb, var(--danger) 30%, transparent); border-radius: var(--radius-sm); color: var(--danger); font-size: var(--fs-xs); }
.ssh-card { margin-top: 14px; padding: 14px; background: var(--card); border: 1px solid var(--hairline); border-radius: var(--radius-md); }
.ssh-card__title { font-size: var(--fs-xs); font-weight: 600; margin-bottom: 10px; }
.ssh-table { width: 100%; border-collapse: collapse; font-size: var(--fs-xs); }
.ssh-table th, .ssh-table td { text-align: left; padding: 7px 8px; border-bottom: 1px solid var(--hairline); }
.ssh-actions { display: flex; gap: 8px; }
.ssh-empty { padding: 16px; text-align: center; color: var(--text-dim); }
.ssh-probe { margin-top: 8px; font-size: var(--fs-xs); color: var(--text-dim); }
.ssh-form { margin-top: 14px; border-top: 1px solid var(--hairline); padding-top: 10px; }
.ssh-form__row { display: flex; gap: 8px; flex-wrap: wrap; }
.ssh-input { flex: 1; min-width: 120px; padding: 7px 9px; border: 1px solid var(--hairline); border-radius: var(--radius-sm); background: var(--bg); color: var(--text); font-size: var(--fs-xs); }
.ssh-exec-cmd { flex: 3; }
.ssh-exec-out { margin-top: 10px; padding: 10px; background: var(--bg); border: 1px solid var(--hairline); border-radius: var(--radius-sm); }
.ssh-exec-out__head { font-size: var(--fs-xs); margin-bottom: 6px; }
.ssh-exec-out pre { margin: 6px 0 0; font-family: var(--font-mono); font-size: var(--fs-2xs); white-space: pre-wrap; word-break: break-all; }
.ssh-exec-ok { color: var(--ok); }
.ssh-exec-fail { color: var(--danger); }
.ssh-exec-err { color: var(--danger); }
</style>
