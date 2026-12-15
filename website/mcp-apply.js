(() => {
  'use strict';

  const $ = (id) => document.getElementById(id);
  const state = { csrf: '', application: null, key: '', config: '' };
  const ENDPOINT = '/api/mcp/v1';
  const CONFIG_DOWNLOAD_REVOKE_DELAY_MS = 1500;

  function setStatus(message, kind = '') {
    const box = $('status');
    box.textContent = message;
    box.dataset.state = kind;
    box.classList.remove('hidden');
  }

  function show(id, visible) {
    const node = $(id);
    if (node) node.classList.toggle('hidden', !visible);
  }

  async function request(path, options = {}) {
    const headers = { Accept: 'application/json', ...(options.headers || {}) };
    if (options.json !== undefined) headers['Content-Type'] = 'application/json';
    if (options.csrf) {
      if (!state.csrf) throw new Error('会话缺少 CSRF 令牌，请重新登录账户中心');
      headers['X-CSRF-Token'] = state.csrf;
    }
    const response = await fetch(path, {
      method: options.method || 'GET',
      credentials: 'same-origin',
      headers,
      body: options.json === undefined ? undefined : JSON.stringify(options.json),
    });
    const text = await response.text();
    let body = {};
    try { body = text ? JSON.parse(text) : {}; } catch { body = { detail: text }; }
    if (!response.ok) {
      const error = new Error(body.message || body.detail || body.error || `请求失败（HTTP ${response.status}）`);
      error.status = response.status;
      error.code = body.code;
      error.body = body;
      throw error;
    }
    return body;
  }

  function showResult(title, text, kind) {
    show('resultPanel', true);
    $('resultTitle').textContent = title;
    $('resultText').textContent = text;
    if (kind) setStatus(title, kind);
  }

  function renderKey(key, keyInfo) {
    state.key = key;
    $('keyValue').textContent = key;
    state.config = JSON.stringify({
      mcpServers: {
        marguerite: {
          type: 'http',
          url: location.origin + ENDPOINT,
          headers: { Authorization: `Bearer ${key}` },
        },
      },
    }, null, 2);
    $('configSample').textContent = state.config;
    show('keyReveal', true);
    showResult('申请已自动批准', `Key 前缀 ${keyInfo?.prefix || '—'}。请立即保存；这是本页唯一一次显示完整 Key。`, 'ok');
  }

  async function boot() {
    try {
      const session = await request('/api/v1/auth/session');
      if (!session.authenticated) {
        const next = encodeURIComponent(location.pathname + location.search);
        location.replace(`/login.html?next=${next}`);
        return;
      }
      if (!session.csrf_token) {
        const refreshed = await request('/api/v1/auth/refresh', { method: 'POST', json: {} });
        state.csrf = refreshed.csrf_token || '';
      } else {
        state.csrf = session.csrf_token;
      }
      if (!state.csrf) throw new Error('无法取得 CSRF 令牌，请重新登录');
      const me = await request('/api/v1/auth/me');
      if (!me.user?.email_verified_at_ms) {
        show('verifyPanel', true);
        setStatus('邮箱尚未验证。请先完成验证，再提交 MCP 申请。', 'warn');
        return;
      }
      setStatus(`已登录：${me.user.email || '当前账号'}。请填写用途并提交申请。`, 'ok');
      show('applyForm', true);
      try {
        const existing = await request('/api/mcp/v1/applications/me');
        const app = existing.application || existing;
        if (app && app.status) {
          state.application = app;
          show('applyForm', false);
          if (app.status === 'approved') {
            showResult('申请已批准', 'Key 已进入一次性领取/邮件投递流程。若此前未保存或已吊销，请在账户中心重新签发；额外回测/模拟盘权限由管理员审核授予。', 'ok');
            const accountLink = document.createElement('a');
            accountLink.className = 'btn';
            accountLink.href = '/account/';
            accountLink.textContent = '前往账户中心管理 Key';
            $('resultPanel').prepend(accountLink);
          } else if (app.status === 'pending') {
            showResult('申请进入人工审核', '涉及需要复核的用途；审核完成后会通过邮件通知，不会在审核前签发 Key。', 'warn');
          } else if (app.status === 'rejected') {
            showResult('申请未通过', app.review_reason || '请联系管理员了解原因。', 'error');
          }
        }
      } catch (error) {
        if (error.status !== 404) throw error;
      }
    } catch (error) {
      setStatus(error.message || '账户状态读取失败', 'error');
    }
  }

  $('applyForm').addEventListener('submit', async (event) => {
    event.preventDefault();
    const button = $('submitBtn');
    const purpose = $('purpose').value.trim();
    const scene = $('scenario').value.trim();
    if (purpose.length < 10) {
      setStatus('请用至少 10 个字说明真实使用目的。', 'warn');
      return;
    }
    if (!$('agreeTerms').checked) {
      setStatus('请先同意研究、回测与模拟盘使用边界。', 'warn');
      return;
    }
    button.disabled = true;
    try {
      const result = await request('/api/mcp/v1/applications', {
        method: 'POST',
        csrf: true,
        json: {
          purpose,
          scene,
          website_url: /^https?:\/\/\S+$/i.test(scene) ? scene : '',
          agreement_version: 'mcp-research-paper-2026-12-04',
          agreement_accepted: true,
          idempotency_key: crypto.randomUUID(),
        },
      });
      state.application = result.application;
      show('applyForm', false);
      if (result.key) {
        renderKey(result.key, result.key_info);
      } else if (result.claim?.claim_url) {
        showResult('申请已批准', '请通过下方一次性链接领取 Key；邮件也会发送同一领取入口。', 'ok');
        const link = document.createElement('a');
        link.className = 'btn';
        link.href = result.claim.claim_url;
        link.textContent = '领取我的 MCP Key';
        $('resultPanel').prepend(link);
      } else if (result.application?.status === 'pending') {
        showResult('申请已提交，等待人工审核', result.application.review_reason || '审核结果会通过邮件通知。', 'warn');
      } else {
        showResult('申请已处理', '请前往账户中心查看 Key 状态。', 'ok');
      }
    } catch (error) {
      setStatus(error.message, 'error');
    } finally {
      button.disabled = false;
    }
  });

  $('sendVerify').addEventListener('click', async () => {
    const button = $('sendVerify');
    button.disabled = true;
    try {
      await request('/api/v1/auth/send-verification', { method: 'POST', csrf: true, json: {} });
      setStatus('验证邮件已发送。完成邮件验证后刷新本页。', 'ok');
    } catch (error) {
      setStatus(error.message, 'error');
    } finally {
      button.disabled = false;
    }
  });

  $('copyKey').addEventListener('click', async () => {
    try {
      await navigator.clipboard.writeText(state.key);
      $('copyKey').textContent = '已复制';
    } catch {
      setStatus('浏览器未允许复制，请手动选中 Key 与配置。', 'warn');
    }
  });

  $('downloadConfig').addEventListener('click', () => {
    const blob = new Blob([state.config], { type: 'application/json;charset=utf-8' });
    const url = URL.createObjectURL(blob);
    const anchor = document.createElement('a');
    anchor.href = url;
    anchor.download = 'marguerite-mcp-config.json';
    anchor.click();
    setTimeout(() => URL.revokeObjectURL(url), CONFIG_DOWNLOAD_REVOKE_DELAY_MS);
  });

  boot();
})();
