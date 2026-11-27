(function () {
  'use strict';

  var page = document.body.getAttribute('data-page');
  var AUTH_DEFAULTS = { redirectDelayMs: 900 };
  var $ = function (selector) { return document.querySelector(selector); };
  var errorNode = $('#error');

  function setError(message) {
    if (errorNode) errorNode.textContent = message || '';
  }

  function request(path, options) {
    options = options || {};
    var init = {
      method: options.method || 'GET',
      credentials: 'same-origin',
      cache: 'no-store',
      headers: Object.assign({ Accept: 'application/json' }, options.headers || {})
    };
    if (options.json !== undefined) {
      init.headers['Content-Type'] = 'application/json';
      init.body = JSON.stringify(options.json);
    }
    return fetch(path, init).then(function (response) {
      return response.text().then(function (text) {
        var data = {};
        try { data = text ? JSON.parse(text) : {}; } catch (error) { data = {}; }
        if (!response.ok) {
          var err = new Error(data.detail || data.error || ('HTTP ' + response.status));
          err.status = response.status;
          err.code = data.code || '';
          throw err;
        }
        return data;
      });
    });
  }

  function go(path) {
    window.location.replace(path);
  }

  function nextPath() {
    var value = new URLSearchParams(window.location.search).get('next') || '';
    if (!value || value.charAt(0) !== '/' || value.slice(0, 2) === '//') return '';
    if (value.indexOf('/admin/login') === 0 || value.indexOf('/admin/key') === 0) return '';
    return value;
  }

  function enterAdmin(data) {
    var next = nextPath();
    if (data && data.mfa_verified === true) go(next || '/admin/');
    else go('/admin/key' + (next ? '?next=' + encodeURIComponent(next) : ''));
  }

  function submitBusy(form, busy) {
    var button = form.querySelector('button[type="submit"]');
    if (!button) return;
    button.disabled = busy;
    if (!button.dataset.label) button.dataset.label = button.textContent;
    button.textContent = busy ? '验证中…' : button.dataset.label;
  }

  if (page === 'login') {
    // 不自动跳转：已有会话时给出可继续的入口，同时保留登录表单。
    // 否则管理员想重新登录 / 切换账号时会看不到 /admin/login。
    request('/api/admin/login/status').then(function (status) {
      if (!status || !status.authenticated) return;
      var notice = $('#session-notice');
      if (!notice) return;
      notice.hidden = false;
      if (status.mfa_verified === true) {
        notice.innerHTML = '当前已有完成两因子的管理员会话。可直接进入 <a href="/admin/">后台</a>，或在下方重新登录。';
      } else {
        notice.innerHTML = '当前有等待密钥的会话。可继续 <a href="/admin/key">密钥验证</a>，或在下方重新登录。';
      }
    }).catch(function () { /* 未登录是正常状态 */ });

    var loginForm = $('#login-form');
    loginForm.addEventListener('submit', function (event) {
      event.preventDefault();
      setError('');
      var username = $('#username').value.trim();
      var password = $('#password').value;
      if (!username || !password) {
        setError('请填写管理员账号与口令');
        return;
      }
      submitBusy(loginForm, true);
      request('/api/admin/login', {
        method: 'POST',
        json: { username: username, password: password }
      }).then(function (result) {
        try {
          sessionStorage.setItem('mg.admin.pending.username', result.username || username);
          sessionStorage.setItem('mg.admin.pending.csrf', result.csrf_token || '');
        } catch (error) { /* 隐私模式不阻断跳转 */ }
        go('/admin/key' + (nextPath() ? '?next=' + encodeURIComponent(nextPath()) : ''));
      }).catch(function (error) {
        if (error.code === 'ADMIN_KEY_NOT_PROVISIONED') {
          setError('账号已通过口令，但还没有 168 位密钥。请超管在服务器执行：python -m app.admin_keys bootstrap --username ' + username);
        } else if (error.code === 'ADMIN_LOGIN_RATE_LIMITED') {
          setError('失败次数过多，已锁定 15 分钟。');
        } else {
          setError(error.message || '登录失败');
        }
      }).finally(function () {
        submitBusy(loginForm, false);
      });
    });
    return;
  }

  if (page === 'key') {
    var keyForm = $('#key-form');
    var keyText = $('#key-text');
    var keyFile = $('#key-file');
    var csrf = '';
    var identityLine = $('#identity-line');

    request('/api/admin/login/status').then(function (status) {
      if (!status.authenticated) {
        go('/admin/login');
        return;
      }
      if (status.mfa_verified === true) {
        go('/admin/');
        return;
      }
      csrf = status.csrf_token || '';
      if (identityLine) {
        identityLine.textContent = '待验证：' + (status.username || '管理员') +
          ' · ' + (status.admin_role || 'operator') + ' · 10 分钟内完成密钥验证';
      }
    }).catch(function (error) {
      if (error.status === 401) go('/admin/login');
      else setError('读取待验证会话失败：' + error.message);
    });

    keyFile.addEventListener('change', function () {
      var file = keyFile.files && keyFile.files[0];
      if (!file) return;
      if (file.size > 4096) {
        setError('密钥文件过大；正常文件不到 1 KB。');
        keyFile.value = '';
        return;
      }
      var reader = new FileReader();
      reader.onload = function () { keyText.value = String(reader.result || ''); setError(''); };
      reader.onerror = function () { setError('读取密钥文件失败，请重试或直接粘贴内容。'); };
      reader.readAsText(file, 'utf-8');
    });

    keyForm.addEventListener('submit', function (event) {
      event.preventDefault();
      setError('');
      var key = (keyText.value || '').trim();
      if (!key) {
        setError('请选择密钥文件或粘贴密钥内容');
        return;
      }
      if (!csrf) {
        setError('待验证会话已失效，请重新登录。');
        setTimeout(function () { go('/admin/login'); }, AUTH_DEFAULTS.redirectDelayMs);
        return;
      }
      submitBusy(keyForm, true);
      request('/api/admin/login/key', {
        method: 'POST',
        headers: { 'X-Admin-CSRF': csrf },
        json: { key: key }
      }).then(function () {
        try {
          sessionStorage.removeItem('mg.admin.pending.csrf');
          sessionStorage.removeItem('mg.admin.pending.username');
        } catch (error) { /* ignore */ }
        go(nextPath() || '/admin/');
      }).catch(function (error) {
        if (error.code === 'ADMIN_KEY_RATE_LIMITED') {
          setError('密钥验证失败次数过多，已锁定 15 分钟。');
        } else if (error.status === 401) {
          setError('密钥不正确，或会话已过期。');
        } else {
          setError(error.message || '二次验证失败');
        }
      }).finally(function () {
        submitBusy(keyForm, false);
      });
    });
    return;
  }
}());
