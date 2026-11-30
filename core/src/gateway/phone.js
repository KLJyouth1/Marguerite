const element = id => document.getElementById(id)
let token = ''
let busy = false

function setToken(value) {
  token = value
  element('pair').hidden = Boolean(token)
  element('device').hidden = !token
  element('progress').textContent = ''
}

async function request(action, credential) {
  const response = await fetch(`/api/phone/${action}`, {
    method: 'POST', credentials: 'omit', redirect: 'error', cache: 'no-store',
    headers: { Authorization: `Bearer ${credential}` },
  })
  if (response.status === 401) {
    setToken('')
    throw new Error('配对码或设备凭据已失效，请在桌面重新签发。')
  }
  if (!response.ok) throw new Error(`请求失败（HTTP ${response.status}）`)
  return response.json()
}

async function refresh() {
  element('progress').textContent = ''
  const { progress } = await request('progress', token)
  if (progress === null) {
    element('progress').textContent = '尚未收到该任务的进度事件。'
    return
  }
  element('progress').textContent = [progress.state, progress.step == null ? null : `步骤 ${progress.step}/${progress.total ?? '—'}`, progress.percent == null ? null : `${progress.percent}%`].filter(Boolean).join(' · ')
}

async function perform(action) {
  if (busy) return
  busy = true
  element('status').textContent = ''
  try { await action() }
  catch (error) { element('status').textContent = error.message }
  finally { busy = false }
}

element('pair').onsubmit = event => {
  event.preventDefault()
  perform(async () => {
    const { token: grant } = await request('redeem', element('code').value.trim().toUpperCase())
    if (typeof grant !== 'string' || !grant) throw new Error('网关未返回设备凭据。')
    element('code').value = ''
    setToken(grant)
    await refresh()
  })
}
element('refresh').onclick = () => perform(refresh)
element('revoke').onclick = () => perform(async () => {
  const result = await request('revoke', token)
  if (result.revoked !== true) throw new Error('网关未确认撤销。')
  setToken('')
  element('status').textContent = '本机配对已撤销。'
})
