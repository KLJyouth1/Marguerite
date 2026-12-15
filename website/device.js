/* Marguerite 官网 · 通用设备码授权页（device.js）
 *
 * 接口（全部同源、cookie 会话 + X-CSRF-Token）：
 *   GET    /api/v1/auth/session                  登录态探测（未登录 → 跳登录页并带 next）
 *   POST   /api/v1/auth/refresh                  取 CSRF 令牌（cookie 为 HttpOnly，读不到）
 *   GET    /api/v1/auth/me                       取当前账号的组织归属
 *   POST   /api/v1/auth/device/verify            确认 / 拒绝设备码
 *   GET    /api/v1/auth/device/grants            我发起过的设备码授权记录
 *   DELETE /api/v1/auth/device/grants/{user_code} 撤销授权（已兑换的同步吊销会话）
 * 未登录、接口未部署、失败都按状态码如实提示，不补示例数据、不伪造成功。
 */
(function () {
  'use strict';

  var $ = function (id) { return document.getElementById(id); };
  var ENDPOINTS = {
    session: '/api/v1/auth/session',
    refresh: '/api/v1/auth/refresh',
    me: '/api/v1/auth/me',
    verify: '/api/v1/auth/device/verify',
    grants: '/api/v1/auth/device/grants'
  };
  var GRANT_STATUS_LABEL = {
    pending: '待确认',
    approved: '已批准 · 待设备兑换',
    denied: '已拒绝',
    consumed: '已兑换'
  };
  var state = { csrf: '', orgId: '' };

  function setStatus(message, kind) {
    var box = $('status');
    box.textContent = message;
    if (kind) box.dataset.state = kind;
    else delete box.dataset.state;
  }

  function setGrantsStatus(message, kind) {
    var box = $('grantsStatus');
    box.textContent = message;
    if (kind) box.dataset.state = kind;
    else delete box.dataset.state;
  }

  function esc(value) {
    return String(value == null ? '' : value).replace(/[&<>"']/g, function (ch) {
      return { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[ch];
    });
  }

  function timeText(ms) {
    if (ms == null || ms === '') return '—';
    var value = Number(ms);
    if (!isFinite(value) || value <= 0) return '—';
    return new Date(value).toLocaleString('zh-CN');
  }

  function errText(body, status) {
    var code = body && (body.code || body.error || body.detail);
    if (typeof code === 'string' && code) return code + (body.error ? '：' + body.error : '');
    return 'HTTP ' + status;
  }

  function request(path, options) {
    options = options || {};
    var headers = { Accept: 'application/json' };
    if (options.json !== undefined) headers['Content-Type'] = 'application/json';
    if (options.csrf) {
      if (!state.csrf) throw new Error('会话缺少 CSRF 令牌，请重新登录');
      headers['X-CSRF-Token'] = state.csrf;
    }
    return fetch(path, {
      method: options.method || 'GET',
      credentials: 'same-origin',
      cache: 'no-store',
      headers: headers,
      body: options.json === undefined ? undefined : JSON.stringify(options.json)
    }).then(function (response) {
      return response.text().then(function (text) {
        var body = {};
        try { body = text ? JSON.parse(text) : {}; } catch (error) { body = { detail: text }; }
        if (!response.ok) {
          var failure = new Error(errText(body, response.status));
          failure.status = response.status;
          failure.code = body.code || '';
          throw failure;
        }
        return body;
      });
    });
  }

  function failureMessage(prefix, error) {
    if (error && error.status === 401) {
      return prefix + '：未登录（HTTP 401），请刷新页面重新登录后再试。';
    }
    if (error && error.status === 404) {
      return prefix + '：接口未部署（HTTP 404），当前无法确认。';
    }
    if (error && error.status) {
      return prefix + '：' + (error.message || '原因未说明') + '（HTTP ' + error.status + '）。';
    }
    return prefix + '：' + ((error && error.message) || '网络不可用') + '。';
  }

  function normalizeCode(value) {
    return String(value || '').trim().toUpperCase();
  }

  function loadGrants() {
    var host = $('grantsHost');
    if (!host) return Promise.resolve();
    setGrantsStatus('正在读取设备授权记录…');
    return request(ENDPOINTS.grants).then(function (payload) {
      var items = Array.isArray(payload.items) ? payload.items : [];
      if (!items.length) {
        host.innerHTML = '';
        setGrantsStatus('暂无设备授权记录。', 'ok');
        return;
      }
      var rows = items.map(function (item) {
        var revoked = item.revoked_at_ms != null;
        var label = revoked ? '已撤销' : (GRANT_STATUS_LABEL[item.status] || item.status || '—');
        var action = revoked
          ? '<span class="hint">已撤销</span>'
          : '<button type="button" class="revoke" data-revoke="' + esc(item.user_code) + '">撤销</button>';
        return '<tr>'
          + '<td data-label="设备码"><code>' + esc(item.user_code) + '</code></td>'
          + '<td data-label="客户端">' + esc(item.client_name || '—') + '</td>'
          + '<td data-label="状态">' + esc(label) + '</td>'
          + '<td data-label="授权时间">' + esc(timeText(item.verified_at_ms || item.created_at_ms)) + '</td>'
          + '<td data-label="操作">' + action + '</td>'
          + '</tr>';
      }).join('');
      host.innerHTML = '<table class="grants"><thead><tr>'
        + '<th scope="col">设备码</th><th scope="col">客户端</th><th scope="col">状态</th>'
        + '<th scope="col">授权时间</th><th scope="col">操作</th>'
        + '</tr></thead><tbody>' + rows + '</tbody></table>';
      setGrantsStatus('共 ' + items.length + ' 条设备授权记录；撤销已兑换的设备会立即吊销对应会话。', 'ok');
    }).catch(function (error) {
      host.innerHTML = '';
      setGrantsStatus(failureMessage('读取设备授权记录失败', error), 'error');
    });
  }

  function revokeGrant(userCode, button) {
    button.disabled = true;
    setGrantsStatus('正在撤销设备码 ' + userCode + '…');
    request(ENDPOINTS.grants + '/' + encodeURIComponent(userCode), {
      method: 'DELETE', csrf: true
    }).then(function (result) {
      var message = '已撤销设备码 ' + userCode;
      if (result && result.session_revoked) message += '，对应登录会话已立即吊销';
      else if (result && result.session_id) message += '（对应会话此前已失效）';
      setStatus(message + '。', 'ok');
      return loadGrants();
    }).catch(function (error) {
      button.disabled = false;
      setGrantsStatus(failureMessage('撤销失败', error), 'error');
    });
  }

  function submitAction(action) {
    var input = $('userCode');
    var code = normalizeCode(input && input.value);
    if (!code) {
      setStatus('请先填写待登录设备上显示的设备码。', 'warn');
      return;
    }
    if (!state.orgId) {
      setStatus('当前账号没有可归属的组织，无法完成设备授权。请联系管理员确认账户归属。', 'error');
      return;
    }
    var buttons = [$('approveBtn'), $('denyBtn')];
    buttons.forEach(function (b) { if (b) b.disabled = true; });
    setStatus(action === 'approve' ? '正在确认设备码 ' + code + '…' : '正在拒绝设备码 ' + code + '…');
    request(ENDPOINTS.verify, {
      method: 'POST', csrf: true,
      json: { user_code: code, org_id: state.orgId, action: action }
    }).then(function (result) {
      if (action === 'approve') {
        setStatus('已授权设备码 ' + code + '。请回到待登录设备，它会自动完成登录；之后可在下方随时撤销。', 'ok');
      } else {
        setStatus('已拒绝设备码 ' + code + '。该设备不会获得登录令牌。', 'ok');
      }
      if (result && result.user_code) input.value = result.user_code;
      return loadGrants();
    }).catch(function (error) {
      setStatus(failureMessage(action === 'approve' ? '授权失败' : '拒绝失败', error), 'error');
    }).then(function () {
      buttons.forEach(function (b) { if (b) b.disabled = false; });
    });
  }

  function wire() {
    var form = $('deviceForm');
    if (form) {
      form.addEventListener('submit', function (event) {
        event.preventDefault();
        submitAction('approve');
      });
    }
    var deny = $('denyBtn');
    if (deny) deny.addEventListener('click', function () { submitAction('deny'); });
    var host = $('grantsHost');
    if (host) {
      host.addEventListener('click', function (event) {
        var target = event.target && event.target.closest ? event.target.closest('[data-revoke]') : null;
        if (!target) return;
        revokeGrant(target.getAttribute('data-revoke'), target);
      });
    }
  }

  function prefillFromQuery() {
    var params = new URLSearchParams(location.search);
    var code = normalizeCode(params.get('user_code') || params.get('code'));
    var input = $('userCode');
    if (code && input) input.value = code;
  }

  function boot() {
    prefillFromQuery();
    wire();
    if (location.protocol === 'file:') {
      setStatus('本地文件预览：没有同源 /api，无法确认设备码。请通过官网域名访问本页。', 'error');
      setGrantsStatus('本地文件预览：无法读取设备授权记录。', 'error');
      return;
    }
    request(ENDPOINTS.session).then(function (session) {
      if (!session || session.authenticated !== true) {
        var next = encodeURIComponent(location.pathname + location.search);
        location.replace('/login.html?next=' + next);
        return null;
      }
      state.csrf = session.csrf_token || '';
      var csrfReady = state.csrf
        ? Promise.resolve(state.csrf)
        : request(ENDPOINTS.refresh, { method: 'POST', json: {} }).then(function (refreshed) {
            state.csrf = (refreshed && refreshed.csrf_token) || '';
            return state.csrf;
          });
      return csrfReady.then(function (csrf) {
        if (!csrf) throw new Error('无法取得 CSRF 令牌，请重新登录');
        return request(ENDPOINTS.me);
      }).then(function (me) {
        if (!me) return;
        var memberships = Array.isArray(me.memberships) ? me.memberships : [];
        state.orgId = memberships.length && memberships[0] ? (memberships[0].org_id || '') : '';
        var email = me.user && me.user.email ? me.user.email : '当前账号';
        var form = $('deviceForm');
        if (form) form.classList.remove('hidden');
        setStatus('已登录：' + email + '。请填写或核对设备码，然后选择授权或拒绝。', 'ok');
        loadGrants();
      });
    }).catch(function (error) {
      setStatus(failureMessage('无法确认登录状态', error), 'error');
      setGrantsStatus(failureMessage('无法读取设备授权记录', error), 'error');
    });
  }

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', boot, { once: true });
  } else {
    boot();
  }
})();
