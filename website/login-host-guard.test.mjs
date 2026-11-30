// login-host-guard.test.mjs — 闭环检查 C-W-02 修复的自检（node --test，无依赖）。
// 断言：Pages 域名上提交被拦且有原因、正式域名上原样放行、非 /account/ 表单不动。
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { createRequire } from 'node:module'

const require = createRequire(import.meta.url)
const guard = require('./login-host-guard.js')

function fakeForm(action) {
  const listeners = {}
  return {
    getAttribute: (name) => (name === 'action' ? action : null),
    addEventListener: (type, fn) => {
      listeners[type] = fn
    },
    fireSubmit: () => {
      let prevented = false
      const event = { preventDefault: () => { prevented = true } }
      if (listeners.submit) listeners.submit(event)
      return prevented
    },
  }
}

function fakeDoc(forms) {
  let note = null
  return {
    querySelectorAll: (sel) => (sel === 'form' ? forms : []),
    querySelector: (sel) => {
      if (sel === '[data-login-host-note]') return note
      if (sel === 'form') return forms[0] || null
      return null
    },
    createElement: () => {
      note = {
        textContent: '',
        hidden: true,
        setAttribute: () => {},
        removeAttribute: () => { note.hidden = false },
      }
      return note
    },
    _note: () => note,
  }
}

test('Pages 域名判定：*.github.io 命中，正式域名不命中', () => {
  assert.equal(guard.isPagesHost('kljyouth1.github.io'), true)
  assert.equal(guard.isPagesHost('KLJYOUTH1.GITHUB.IO'), true)
  assert.equal(guard.isPagesHost('gxggm.com'), false)
  assert.equal(guard.isPagesHost('localhost'), false)
  assert.equal(guard.isPagesHost(''), false)
})

test('Pages 上目标被拦：action 为 null、原因提到 /account/ 与静态托管', () => {
  const target = guard.resolveLoginTarget('kljyouth1.github.io')
  assert.equal(target.blocked, true)
  assert.equal(target.action, null)
  assert.match(target.reason, /\/account\//)
  assert.match(target.reason, /静态托管/)
})

test('正式域名上原样放行：action 仍是 /account/', () => {
  const target = guard.resolveLoginTarget('gxggm.com')
  assert.deepEqual(target, { blocked: false, action: '/account/', reason: '' })
})

test('Pages 上拦截提交：preventDefault 且写出原因，不丢表单', () => {
  const form = fakeForm('/account/')
  const doc = fakeDoc([form])
  const wired = guard.wireLoginHostGuard(doc, { hostname: 'kljyouth1.github.io' })
  assert.equal(wired, true)
  assert.equal(form.fireSubmit(), true)
  assert.match(doc._note().textContent, /\/account\//)
})

test('正式域名上不接线：提交不受影响', () => {
  const form = fakeForm('/account/')
  const doc = fakeDoc([form])
  const wired = guard.wireLoginHostGuard(doc, { hostname: 'gxggm.com' })
  assert.equal(wired, false)
  assert.equal(form.fireSubmit(), false)
})

test('非 /account/ 表单不动', () => {
  const form = fakeForm('/api/v1/auth/session')
  const doc = fakeDoc([form])
  const wired = guard.wireLoginHostGuard(doc, { hostname: 'kljyouth1.github.io' })
  assert.equal(wired, false)
  assert.equal(form.fireSubmit(), false)
})
