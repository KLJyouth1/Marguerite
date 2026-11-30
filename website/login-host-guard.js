/* login-host-guard.js — 登录/注册提交的托管方守卫（闭环检查 C-W-02 的修复）
 *
 * 问题（见 marguerite-review-2026-11-30/working/closed-loop.md §C-W-02）：
 * website/login.html 两个表单的 action 都是 /account/（GET，带 mode 隐藏字段）。
 * /account/ 只在 FastAPI 部署上存在（server/app/main.py 挂载了
 * server/app/account_static，html=True）；GitHub Pages 静态托管的 website/
 * 目录下根本没有 account/ 目录，提交过去就是 404——点了"登录"没反应，
 * 还丢了用户刚填的邮箱与密码。
 *
 * 本文件是新增的守卫（不改 login.html 的既有副本，集成见 closed-loop.md）：
 * 在静态托管域名（*.github.io）上，拦截提交并当场说明原因，不发请求、
 * 不丢表单；正式域名上原样放行，行为零变化。
 * 纯函数可单测；DOM 接线只在浏览器里跑。
 *
 * 2026-11-30 闭环审计 E-W-01/D-04 之后：login.html 与 admin/login.html
 * 的表单已改为 JS 以 JSON POST 到 /api/v1/auth/login（密码不进 URL），
 * 不再有 action="/account/" 的表单，本守卫对登录表单不再触发（仅对
 * 仍以 /account/ 为 action 的遗留表单生效）；静态托管上登录接口不可达
 * 时由登录页自己的提交处理如实报错，同样不发请求、不丢表单。
 */

(function () {
  'use strict'

  var PAGES_SUFFIX = '.github.io'

  var PAGES_REASON =
    '账户中心（/account/）只在正式部署的服务器上提供，当前这个静态托管页没有该入口。' +
    '请到正式域名登录，或先用账户页查看公开信息。表单内容还在，没有提交、没有丢失。'

  function isPagesHost(hostname) {
    return typeof hostname === 'string' && hostname.toLowerCase().endsWith(PAGES_SUFFIX)
  }

  function resolveLoginTarget(hostname) {
    if (isPagesHost(hostname)) {
      return { blocked: true, action: null, reason: PAGES_REASON }
    }
    return { blocked: false, action: '/account/', reason: '' }
  }

  function showNote(doc, message) {
    if (!doc) return
    var note = doc.querySelector
      ? doc.querySelector('[data-login-host-note]')
      : null
    if (!note && doc.createElement) {
      note = doc.createElement('p')
      note.setAttribute('data-login-host-note', '')
      note.setAttribute('role', 'status')
      var firstForm = doc.querySelector ? doc.querySelector('form') : null
      if (firstForm && firstForm.parentNode && firstForm.parentNode.insertBefore) {
        firstForm.parentNode.insertBefore(note, firstForm)
      } else if (doc.body && doc.body.appendChild) {
        doc.body.appendChild(note)
      }
    }
    if (note) {
      note.textContent = message
      if (note.removeAttribute) note.removeAttribute('hidden')
    }
  }

  /* 命中静态托管时拦截所有 action 以 /account/ 开头的表单提交；否则不碰页面。 */
  function wireLoginHostGuard(doc, location) {
    var hostname = location && location.hostname ? location.hostname : ''
    var target = resolveLoginTarget(hostname)
    if (!target.blocked) return false
    var forms = doc.querySelectorAll
      ? Array.prototype.slice.call(doc.querySelectorAll('form'))
      : []
    var blocked = 0
    forms.forEach(function (form) {
      var action = form.getAttribute ? form.getAttribute('action') : ''
      if (typeof action === 'string' && action.indexOf('/account/') === 0) {
        blocked += 1
        if (form.addEventListener) {
          form.addEventListener('submit', function (e) {
            if (e && e.preventDefault) e.preventDefault()
            showNote(doc, target.reason)
          })
        }
      }
    })
    if (blocked > 0) showNote(doc, target.reason)
    return blocked > 0
  }

  var api = {
    isPagesHost: isPagesHost,
    resolveLoginTarget: resolveLoginTarget,
    wireLoginHostGuard: wireLoginHostGuard,
  }

  if (typeof module !== 'undefined' && module.exports) {
    module.exports = api
  } else if (typeof document !== 'undefined' && typeof window !== 'undefined') {
    document.addEventListener('DOMContentLoaded', function () {
      wireLoginHostGuard(document, window.location)
    })
  }
})()
