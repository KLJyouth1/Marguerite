(() => {
  'use strict';
  const $ = (id) => document.getElementById(id);
  const token = new URLSearchParams(location.search).get('token') || '';
  let plaintext = '';
  let configText = '';
  const REVOKE_DELAY_MS = 1500;

  function status(message, state = '') {
    const node = $('status');
    node.textContent = message;
    node.dataset.state = state;
  }

  async function boot() {
    if (!token) {
      status('链接缺少 token。请从申请成功页或邮件中的完整链接进入。', 'error');
      return;
    }
    try {
      const sessionResponse = await fetch('/api/v1/auth/session', { credentials: 'same-origin' });
      const session = await sessionResponse.json();
      if (!session.authenticated) {
        const next = encodeURIComponent(location.pathname + location.search);
        $('login').href = `/login.html?next=${next}`;
        status('请先登录申请时使用的 Marguerite 账号，再回来领取。', 'warn');
        return;
      }
      let csrfToken = session.csrf_token || '';
      if (!csrfToken) {
        const refreshResponse = await fetch('/api/v1/auth/refresh', {
          method: 'POST', credentials: 'same-origin',
          headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
          body: '{}',
        });
        const refreshed = await refreshResponse.json().catch(() => ({}));
        if (!refreshResponse.ok) {
          throw new Error(refreshed.message || refreshed.error || '登录已过期，请重新登录后再领取');
        }
        csrfToken = refreshed.csrf_token || '';
      }
      if (!csrfToken) throw new Error('无法取得 CSRF 令牌，请重新登录');
      const response = await fetch('/api/mcp/v1/claims/consume', {
        method: 'POST',
        credentials: 'same-origin',
        headers: {
          'Content-Type': 'application/json',
          Accept: 'application/json',
          'X-CSRF-Token': csrfToken,
        },
        body: JSON.stringify({ token }),
      });
      const body = await response.json().catch(() => ({}));
      if (!response.ok) {
        throw new Error(body.message || body.error || `领取失败（HTTP ${response.status}）`);
      }
      plaintext = body.key || body.plaintext || body.api_key || '';
      if (!plaintext) throw new Error('服务端未返回一次性 Key；请不要重复尝试，联系管理员核查领取记录');
      $('key').textContent = plaintext;
      configText = JSON.stringify({
        mcpServers: {
          marguerite: {
            type: 'http',
            url: location.origin + '/api/mcp/v1',
            headers: { Authorization: `Bearer ${plaintext}` },
          },
        },
      }, null, 2);
      $('config').textContent = configText;
      $('result').classList.remove('hidden');
      status('领取成功。请立即保存 Key；此页面刷新后无法再次查看。', 'ok');
      history.replaceState(null, '', location.pathname);
    } catch (error) {
      status(error.message || '领取失败', 'error');
    }
  }

  $('copy').addEventListener('click', async () => {
    try {
      await navigator.clipboard.writeText(plaintext);
      $('copy').textContent = '已复制';
    } catch {
      status('浏览器未允许复制，请手动选择 Key。', 'warn');
    }
  });

  $('download').addEventListener('click', () => {
    const blob = new Blob([configText], { type: 'application/json;charset=utf-8' });
    const url = URL.createObjectURL(blob);
    const anchor = document.createElement('a');
    anchor.href = url;
    anchor.download = 'marguerite-mcp-config.json';
    anchor.click();
    setTimeout(() => URL.revokeObjectURL(url), REVOKE_DELAY_MS);
  });

  boot();
})();
