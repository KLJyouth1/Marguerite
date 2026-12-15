<template>
  <div class="control-stage ssh-stage">
    <header class="control-stage__header">
      <div class="control-stage__title-block">
        <h1 class="control-stage__title">{{ t('sshCollab.title') }}</h1>
        <p class="control-stage__subtitle">{{ t('sshCollab.subtitle') }}</p>
      </div>
      <div class="control-stage__actions"><button class="btn btn--ghost" :disabled="busy" @click="loadLocal"><Icon name="refresh" :size="16" /><span>{{ t('sshCollab.refresh') }}</span></button></div>
    </header>
    <section v-if="error" class="ssh-error">{{ error }}</section>

    <div class="ssh-tabs" role="tablist" :aria-label="t('sshCollab.title')">
      <button
        class="ssh-tab"
        :class="{ 'ssh-tab--active': activeTab === 'ssh' }"
        role="tab"
        :aria-selected="activeTab === 'ssh'"
        data-testid="ssh-tab-local"
        @click="activeTab = 'ssh'"
      >
        <Icon name="terminal" :size="15" /><span>{{ t('sshCollab.tabs.local') }}</span>
      </button>
      <button
        class="ssh-tab"
        :class="{ 'ssh-tab--active': activeTab === 'remote' }"
        role="tab"
        :aria-selected="activeTab === 'remote'"
        data-testid="ssh-tab-remote"
        @click="activeTab = 'remote'"
      >
        <Icon name="cloud" :size="15" /><span>{{ t('sshCollab.tabs.remote') }}</span>
        <span v-if="remoteConfigured" class="ssh-tab__dot" aria-hidden="true" />
      </button>
    </div>

    <section v-if="activeTab === 'ssh'" class="ssh-card" data-testid="ssh-local-panel">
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

    <section v-else class="ssh-card ssh-remote" data-testid="ssh-remote-panel">
      <div class="ssh-remote__hero">
        <div class="ssh-remote__icon"><Icon name="cloud" :size="22" /></div>
        <div>
          <div class="ssh-remote__title">
            {{ t('sshCollab.remote.heroTitle') }}
            <span class="ssh-badge" :class="remoteConfigured ? 'ssh-badge--on' : 'ssh-badge--off'">
              {{ remoteConfigured ? t('sshCollab.remote.badgeOn') : t('sshCollab.remote.badgeOff') }}
            </span>
          </div>
          <p class="ssh-remote__body">{{ t('sshCollab.remote.heroBody') }}</p>
        </div>
      </div>

      <div v-if="remoteConfigured" class="ssh-remote__active" data-testid="ssh-remote-active">
        <div>
          <div class="ssh-remote__active-label">{{ t('sshCollab.remote.activeTitle') }}</div>
          <div class="ssh-remote__active-host">{{ remoteHost }}</div>
          <p class="ssh-remote__body">{{ t('sshCollab.remote.activeBody', { host: remoteHost }) }}</p>
        </div>
        <button class="btn btn--sm btn--ghost" :disabled="busy" @click="backToLocal">{{ t('sshCollab.remote.backLocal') }}</button>
      </div>

      <div class="ssh-remote__form">
        <div class="ssh-card__title">{{ t('sshCollab.remote.formTitle') }}</div>
        <label class="ssh-field">
          <span>{{ t('sshCollab.remote.urlLabel') }}</span>
          <input v-model="remoteForm.url" class="ssh-input" data-testid="ssh-remote-url" :placeholder="t('sshCollab.remote.urlPlaceholder')" spellcheck="false" autocomplete="off" />
          <small>{{ t('sshCollab.remote.urlHint') }}</small>
        </label>
        <label class="ssh-field">
          <span>{{ t('sshCollab.remote.tokenLabel') }}</span>
          <input v-model="remoteForm.token" class="ssh-input" data-testid="ssh-remote-token" type="password" :placeholder="t('sshCollab.remote.tokenPlaceholder')" autocomplete="off" />
          <small>{{ t('sshCollab.remote.tokenHint') }}</small>
        </label>
        <div class="ssh-remote__actions">
          <button class="btn btn--sm btn--ghost" :disabled="remoteTesting || !remoteForm.url.trim()" data-testid="ssh-remote-test" @click="testRemote">
            {{ remoteTesting ? t('sshCollab.remote.testing') : t('sshCollab.remote.test') }}
          </button>
          <button class="btn btn--sm btn--primary" :disabled="!canApply" data-testid="ssh-remote-apply" @click="applyRemote">
            {{ t('sshCollab.remote.apply') }}
          </button>
        </div>
        <p v-if="remotePointsLocal" class="ssh-remote__hint">{{ t('sshCollab.remote.localUrl') }}</p>
        <div v-if="remoteResult" class="ssh-remote__result" :class="remoteResult.ok ? 'ssh-remote__result--ok' : 'ssh-remote__result--fail'" data-testid="ssh-remote-result">
          {{ remoteResult.message }}
        </div>
      </div>

      <div class="ssh-remote__grid">
        <div>
          <div class="ssh-card__title">{{ t('sshCollab.remote.stepsTitle') }}</div>
          <ol class="ssh-remote__steps">
            <li>{{ t('sshCollab.remote.step1') }}</li>
            <li>{{ t('sshCollab.remote.step2') }}</li>
            <li>{{ t('sshCollab.remote.step3') }}</li>
          </ol>
        </div>
        <div class="ssh-remote__contract">
          <div class="ssh-card__title">{{ t('sshCollab.remote.contractTitle') }}</div>
          <p>{{ t('sshCollab.remote.contractBody') }}</p>
        </div>
      </div>
      <p class="ssh-remote__security"><Icon name="shield" :size="14" /><span>{{ t('sshCollab.remote.security') }}</span></p>
    </section>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import { useRpcStore } from '@/stores/rpc'
import { useConfirm } from '@/composables/useConfirm'
import { isLocalGateway, resolveRemoteEndpoints } from '@/utils/remoteGateway'

const rpc = useRpcStore()
const { t } = useI18n()
const { confirm } = useConfirm()

interface Host { name: string; host: string; port: number; user: string; key?: string | null }
interface Hosts { ok: boolean; entries: Host[]; error?: string }
interface Probe { ok: boolean; message?: string; error?: string }

type Tab = 'ssh' | 'remote'
const activeTab = ref<Tab>('ssh')
const hosts = ref<Host[]>([])
const form = ref({ name: '', host: '', user: '', port: '22', key: '' })
const probeResults = ref<Record<string, string>>({})
const busy = ref(false)
const error = ref('')

const REMOTE_URL_KEY = 'marguerite.wsUrl'
const REMOTE_TOKEN_KEY = 'marguerite.wsToken'
const REMOTE_AUTH_KEY = 'marguerite.cachedAuth'
const remoteConfigured = ref('')
const remoteHost = ref('')
const remoteForm = ref({ url: '', token: '' })
const remoteTesting = ref(false)
const remoteResult = ref<{ ok: boolean; message: string } | null>(null)

const remotePointsLocal = computed(() => isLocalGateway(remoteForm.value.url, location.host))
const canApply = computed(() => Boolean(remoteResult.value?.ok) && !remoteTesting.value && !remotePointsLocal.value)

function readRemoteConfig(): void {
  let raw = ''
  try {
    raw = (localStorage.getItem(REMOTE_URL_KEY) || '').trim()
  } catch (error) {
    // 隐私模式等场景 localStorage 不可读：按未配置处理并留痕。
    console.warn('[ssh-collab] localStorage 不可读，远程网关按未配置处理', error)
    raw = ''
  }
  if (!raw || isLocalGateway(raw, location.host)) {
    remoteConfigured.value = ''
    remoteHost.value = ''
    return
  }
  remoteConfigured.value = raw
  remoteForm.value.url = raw
  try {
    remoteHost.value = new URL(raw).host
  } catch {
    remoteHost.value = raw
  }
}

async function safe<T>(fn: () => Promise<T>): Promise<T | null> {
  try {
    return await fn()
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e)
    return null
  }
}

async function loadLocal() {
  const r = await safe(() => rpc.call<Hosts>('collab.ssh.list', {}))
  if (!r) return
  if (r.ok === false) {
    error.value = r.error || t('sshCollab.failure')
    return
  }
  error.value = ''
  hosts.value = r.entries || []
}

async function add() {
  const name = form.value.name.trim()
  const host = form.value.host.trim()
  const user = form.value.user.trim()
  if (!name || !host || !user) {
    error.value = t('sshCollab.requiredFields')
    return
  }
  // 端口此前直接 `Number(form.port || 22)`：非数字会变成 NaN、超范围值也照发。
  const rawPort = String(form.value.port ?? '').trim()
  const port = rawPort === '' ? 22 : (/^\d+$/.test(rawPort) ? Number(rawPort) : NaN)
  if (!Number.isInteger(port) || port < 1 || port > 65535) {
    error.value = t('sshCollab.invalidPort')
    return
  }
  error.value = ''
  busy.value = true
  const r = await safe(() => rpc.call<Hosts>('collab.ssh.add', { name, host, user, port, key: form.value.key }))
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

/** 存活检查只取 2xx；不把“能打开网页”当成“RPC 可用”。 */
async function probeHealth(healthUrl: string): Promise<void> {
  const controller = new AbortController()
  const timer = setTimeout(() => controller.abort(), 8000)
  try {
    const response = await fetch(healthUrl, {
      method: 'GET',
      cache: 'no-store',
      credentials: 'omit',
      headers: { Accept: 'application/json' },
      signal: controller.signal,
    })
    if (!response.ok) {
      throw new Error(t('sshCollab.remote.healthHttp', { status: response.status }))
    }
  } catch (e) {
    if (e instanceof Error && e.name === 'AbortError') {
      throw new Error(t('sshCollab.remote.healthTimeout'))
    }
    if (e instanceof TypeError) {
      throw new Error(t('sshCollab.remote.healthUnreachable', { url: healthUrl }))
    }
    throw e
  } finally {
    clearTimeout(timer)
  }
}

/**
 * 真正走一次 connect 握手：等 `connect.challenge` → 发 connect → 等 HelloOk。
 * 只做 HTTP 探活会把“网页 200 但令牌错误”误报为成功。
 */
function probeWebSocket(wsUrl: string, token: string): Promise<void> {
  return new Promise((resolve, reject) => {
    let settled = false
    let socket: WebSocket | null = null
    let timer: ReturnType<typeof setTimeout> | null = null

    const finish = (failure?: Error): void => {
      if (settled) return
      settled = true
      if (timer) clearTimeout(timer)
      try {
        socket?.close()
      } catch (error) {
        // 收尾清理：close 抛错不影响 finish 的 resolve/reject 主路径，留痕即可。
        console.warn('[ssh-collab] 探测收尾关闭 WebSocket 抛错（已忽略）', error)
      }
      if (failure) reject(failure)
      else resolve()
    }

    timer = setTimeout(() => finish(new Error(t('sshCollab.remote.wsTimeout'))), 8000)

    try {
      socket = new WebSocket(wsUrl)
    } catch (error) {
      // 用户触发的连接失败：finish 把错误冒泡成内联提示，console 留底层原因。
      console.error('[ssh-collab] WebSocket 创建失败', error)
      finish(new Error(t('sshCollab.remote.wsFailed')))
      return
    }

    socket.onmessage = (event: MessageEvent) => {
      let data: { type?: string; id?: string; ok?: boolean; protocol?: number; event?: string; error?: { message?: string } } | null = null
      try {
        data = JSON.parse(String(event.data))
      } catch (error) {
        // 无法解析的单帧按噪声忽略（协议帧必为 JSON），留痕供排障。
        console.warn('[ssh-collab] 忽略无法解析的 WebSocket 帧', error)
        return
      }
      if (!data) return
      if (typeof data.protocol === 'number') {
        finish()
        return
      }
      if (data.type === 'res' && data.id === 'probe-connect' && data.ok === false) {
        finish(new Error(data.error?.message || t('sshCollab.remote.handshakeRejected')))
        return
      }
      if (data.type === 'event' && data.event === 'connect.challenge') {
        try {
          socket?.send(JSON.stringify({
            type: 'req',
            id: 'probe-connect',
            method: 'connect',
            params: {
              minProtocol: 3,
              maxProtocol: 3,
              client: { name: 'Marguerite-web' },
              auth: token ? { token } : {},
            },
          }))
        } catch (error) {
          // 用户触发的探测发送失败：finish 冒泡内联错误，console 留底层原因。
          console.error('[ssh-collab] 探测请求发送失败', error)
          finish(new Error(t('sshCollab.remote.wsFailed')))
        }
      }
    }
    socket.onerror = () => finish(new Error(t('sshCollab.remote.wsFailed')))
    socket.onclose = (event: CloseEvent) => {
      if (!settled) finish(new Error(t('sshCollab.remote.wsClosed', { code: event.code || '—' })))
    }
  })
}

async function testRemote() {
  remoteResult.value = null
  const endpoints = resolveRemoteEndpoints(remoteForm.value.url)
  if (!endpoints) {
    remoteResult.value = { ok: false, message: t('sshCollab.remote.invalidUrl') }
    return
  }
  remoteTesting.value = true
  const started = performance.now()
  try {
    await probeHealth(endpoints.healthUrl)
    await probeWebSocket(endpoints.wsUrl, remoteForm.value.token.trim())
    const elapsed = Math.max(1, Math.round(performance.now() - started))
    remoteResult.value = { ok: true, message: t('sshCollab.remote.success', { ms: elapsed }) }
  } catch (e) {
    remoteResult.value = { ok: false, message: e instanceof Error ? e.message : String(e) }
  } finally {
    remoteTesting.value = false
  }
}

function applyRemote() {
  if (!canApply.value) return
  const endpoints = resolveRemoteEndpoints(remoteForm.value.url)
  if (!endpoints) return
  try {
    localStorage.setItem(REMOTE_URL_KEY, endpoints.wsUrl)
    const token = remoteForm.value.token.trim()
    if (token) sessionStorage.setItem(REMOTE_TOKEN_KEY, token)
    else sessionStorage.removeItem(REMOTE_TOKEN_KEY)
    sessionStorage.removeItem(REMOTE_AUTH_KEY)
  } catch {
    remoteResult.value = { ok: false, message: t('sshCollab.remote.storageFailed') }
    return
  }
  // 整个控制台（对话/文件/终端）会重连到团队网关；本机 SSH 台账仍在本地引擎。
  location.assign('/control/chat')
}

async function backToLocal() {
  const approved = await confirm({
    title: t('sshCollab.remote.backTitle'),
    body: t('sshCollab.remote.backBody', { host: remoteHost.value }),
    primaryLabel: t('sshCollab.remote.backLocal'),
  })
  if (!approved) return
  try {
    localStorage.removeItem(REMOTE_URL_KEY)
    sessionStorage.removeItem(REMOTE_TOKEN_KEY)
    sessionStorage.removeItem(REMOTE_AUTH_KEY)
  } catch (error) {
    // 存储不可用时也只能尽力而为；回本机的跳转照常执行，留痕供排障。
    console.warn('[ssh-collab] 清除本地远程凭据失败（存储不可用），继续返回本机', error)
  }
  location.assign('/control/chat')
}

watch(() => [remoteForm.value.url, remoteForm.value.token], () => {
  remoteResult.value = null
})

onMounted(() => {
  readRemoteConfig()
  if (remoteConfigured.value) activeTab.value = 'remote'
  loadLocal()
})
</script>

<style scoped>
.ssh-stage { padding: 24px 28px; max-width: 1100px; margin: 0 auto; }
.ssh-error { margin: var(--sp-3) 0; padding: var(--sp-3) var(--sp-4); background: color-mix(in srgb, var(--danger) 10%, var(--card)); border: 1px solid color-mix(in srgb, var(--danger) 30%, transparent); border-radius: var(--radius-sm); color: var(--danger); font-size: var(--fs-xs); }
.ssh-tabs { display: flex; gap: var(--sp-2); margin-top: var(--sp-4); padding: var(--sp-1); width: fit-content; background: color-mix(in srgb, var(--card) 70%, transparent); border: 1px solid var(--hairline); border-radius: var(--radius-md); }
.ssh-tab { display: inline-flex; align-items: center; gap: var(--sp-2); padding: 7px 12px; border: 1px solid transparent; border-radius: var(--radius-sm); background: transparent; color: var(--text-dim); font-size: var(--fs-xs); cursor: pointer; }
.ssh-tab:hover { color: var(--text); background: var(--bg-hover); }
.ssh-tab--active { color: var(--text); background: var(--card); border-color: var(--hairline); box-shadow: var(--shadow-sm); }
.ssh-tab__dot { width: 6px; height: 6px; border-radius: 999px; background: var(--ok); }
.ssh-card { margin-top: var(--sp-3); padding: var(--sp-4); background: var(--card); border: 1px solid var(--hairline); border-radius: var(--radius-md); }
.ssh-card__title { font-size: var(--fs-xs); font-weight: 600; margin-bottom: var(--sp-3); }
.ssh-table { width: 100%; border-collapse: collapse; font-size: var(--fs-xs); }
.ssh-table th, .ssh-table td { text-align: left; padding: 7px 8px; border-bottom: 1px solid var(--hairline); }
.ssh-actions { display: flex; gap: var(--sp-2); }
.ssh-empty { padding: var(--sp-4); text-align: center; color: var(--text-dim); }
.ssh-probe { margin-top: var(--sp-2); font-size: var(--fs-xs); color: var(--text-dim); }
.ssh-form { margin-top: var(--sp-4); border-top: 1px solid var(--hairline); padding-top: var(--sp-3); }
.ssh-form__row { display: flex; gap: var(--sp-2); flex-wrap: wrap; }
.ssh-input { flex: 1; min-width: 120px; padding: 7px 9px; border: 1px solid var(--border-strong); border-radius: var(--radius-sm); background: var(--bg); color: var(--text); font-size: var(--fs-xs); }
.ssh-exec-cmd { flex: 3; }
.ssh-exec-out { margin-top: var(--sp-3); padding: var(--sp-3); background: var(--bg); border: 1px solid var(--hairline); border-radius: var(--radius-sm); }
.ssh-exec-out__head { font-size: var(--fs-xs); margin-bottom: var(--sp-2); }
.ssh-exec-out pre { margin: var(--sp-2) 0 0; font-family: var(--font-mono); font-size: var(--fs-2xs); white-space: pre-wrap; word-break: break-all; }
.ssh-exec-ok { color: var(--ok); }
.ssh-exec-fail { color: var(--danger); }
.ssh-exec-err { color: var(--danger); }

.ssh-remote__hero { display: flex; gap: var(--sp-3); align-items: flex-start; padding-bottom: var(--sp-4); border-bottom: 1px solid var(--hairline); }
.ssh-remote__icon { display: grid; place-items: center; width: 40px; height: 40px; flex: none; border-radius: var(--radius-md); color: var(--accent); background: color-mix(in srgb, var(--accent) 12%, transparent); border: 1px solid color-mix(in srgb, var(--accent) 24%, transparent); }
.ssh-remote__title { display: flex; align-items: center; gap: var(--sp-2); flex-wrap: wrap; font-size: var(--fs-sm); font-weight: 600; }
.ssh-remote__body { margin: var(--sp-1) 0 0; color: var(--text-dim); font-size: var(--fs-xs); line-height: 1.65; max-width: 760px; }
.ssh-badge { padding: 1px 7px; border-radius: 999px; font-size: var(--fs-2xs); font-weight: 500; }
.ssh-badge--on { color: var(--ok); background: color-mix(in srgb, var(--ok) 14%, transparent); }
.ssh-badge--off { color: var(--text-dim); background: var(--bg-hover); }
.ssh-remote__active { display: flex; align-items: flex-start; justify-content: space-between; gap: var(--sp-4); margin-top: var(--sp-4); padding: var(--sp-3) var(--sp-4); border-radius: var(--radius-sm); border: 1px solid color-mix(in srgb, var(--ok) 26%, transparent); background: color-mix(in srgb, var(--ok) 7%, transparent); }
.ssh-remote__active-label { color: var(--text-dim); font-size: var(--fs-2xs); }
.ssh-remote__active-host { margin-top: 2px; font-family: var(--font-mono); font-size: var(--fs-sm); }
.ssh-remote__form { margin-top: var(--sp-4); padding-top: 2px; }
.ssh-field { display: block; margin-bottom: var(--sp-3); font-size: var(--fs-xs); }
.ssh-field > span { display: block; margin-bottom: var(--sp-1); font-weight: 500; }
.ssh-field > input { width: 100%; box-sizing: border-box; }
.ssh-field small { display: block; margin-top: var(--sp-1); color: var(--text-dim); font-size: var(--fs-2xs); line-height: 1.5; }
.ssh-remote__actions { display: flex; gap: var(--sp-2); margin-top: var(--sp-3); }
.ssh-remote__hint { margin: var(--sp-2) 0 0; color: var(--warn); font-size: var(--fs-2xs); }
.ssh-remote__result { margin-top: var(--sp-2); padding: var(--sp-2) var(--sp-3); border-radius: var(--radius-sm); font-size: var(--fs-xs); line-height: 1.6; }
.ssh-remote__result--ok { color: var(--ok); background: color-mix(in srgb, var(--ok) 9%, transparent); border: 1px solid color-mix(in srgb, var(--ok) 26%, transparent); }
.ssh-remote__result--fail { color: var(--danger); background: color-mix(in srgb, var(--danger) 9%, transparent); border: 1px solid color-mix(in srgb, var(--danger) 26%, transparent); }
.ssh-remote__grid { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: var(--sp-4); margin-top: var(--sp-4); padding-top: var(--sp-4); border-top: 1px solid var(--hairline); }
.ssh-remote__steps { margin: 0; padding-left: 18px; color: var(--text-dim); font-size: var(--fs-xs); line-height: 1.8; }
.ssh-remote__contract p { margin: 0; color: var(--text-dim); font-size: var(--fs-xs); line-height: 1.7; }
.ssh-remote__security { display: flex; align-items: flex-start; gap: var(--sp-2); margin: var(--sp-4) 0 0; padding-top: var(--sp-3); border-top: 1px dashed var(--hairline); color: var(--text-dim); font-size: var(--fs-2xs); line-height: 1.6; }
@media (max-width: 768px) {
  .ssh-remote__grid { grid-template-columns: 1fr; }
  .ssh-remote__active { flex-direction: column; }
}
</style>
