/* ==========================================================================
   Marguerite · 个人中心
   只读 /api/v1，不伪造数据；不可用值显示为 —。
   ========================================================================== */
(function () {
  'use strict';

  var API = '/api/v1';
  var $ = function (id) { return document.getElementById(id); };
  var $$ = function (selector, root) { return Array.prototype.slice.call((root || document).querySelectorAll(selector)); };

  var MODEL_LABELS = {
    'marguerite-m-lite': 'Marguerite M Lite（已发布）',
    'marguerite-chat-lite': '轻量对话',
    'marguerite-chat-pro': '专业对话',
    'marguerite-reasoning-pro': '深度推理',
    'marguerite-m2': 'M2',
    'marguerite-v2-vision': '视觉 V2'
  };
  var ASSET_LABELS = {
    private: '仅本组织',
    org: '组织内可见',
    organization: '组织内可见',
    public: '公开可见',
    all: '全部资产'
  };
  var QUOTA_PERIOD_LABELS = { day: '每日重置', week: '每周重置', month: '每月重置' };
  var RESET_PERIOD_LABELS = {
    day: '每日', week: '每周', month: '每月', quarter: '每季',
    year: '每年', rolling: '滚动窗口', once: '仅首次', none: '不发放'
  };
  var DEVICE_POLICY_LABELS = { reject: '拒绝新设备', evict_oldest: '自动淘汰最早设备' };
  var CHANNEL_LABELS = {
    platform: '平台渠道',
    byok: '自带密钥',
    hybrid: '混合渠道',
    shared: '共享渠道',
    dedicated: '专属渠道',
    contract: '合同渠道',
    upstream: '上游渠道'
  };
  var ROLE_LABELS = { owner: '所有者', admin: '管理员', member: '成员', viewer: '只读' };
  var STATUS_LABELS = { active: '正常', suspended: '已停用', disabled: '已停用', pending: '待激活' };
  var ORDER_LABELS = {
    created: '待支付', pending: '处理中', paid: '已支付', failed: '失败',
    refunded: '已退款', cancelled: '已取消', canceled: '已取消', anomaly: '异常'
  };
  var PROVIDER_LABELS = {
    wechat: '微信支付', alipay: '支付宝', manual: '人工', stripe: 'Stripe', balance: '余额'
  };
  var UNIT_LABELS = { token: 'Token', edg_cache: 'EDG 缓存' };
  var RING_CIRCUMFERENCE = 647.17;

  var state = {
    csrf: '',
    me: null,
    overview: null,
    orgId: '',
    features: null,
    featuresError: '',
    overviewError: '',
    desktopDevices: [],
    desktopError: '',
    desktopPendingApproval: false,
    deviceBusy: false,
    rewards: null,
    rewardsError: '',
    checkin: null,
    checkinError: '',
    recharge: null,
    rechargeError: '',
    referral: '',
    referralError: '',
    ecoWallet: null,
    ecoError: '',
    quota: null,
    metering: null,
    usageError: '',
    usageUnit: 'token',
    showAllSessions: false,
    loadedAt: 0,
    started: false,
    busy: false
  };

  /* ---------------------------------------------------------------- utilities */
  function esc(value) {
    return String(value == null ? '' : value).replace(/[&<>"']/g, function (char) {
      return { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[char];
    });
  }
  function num(value) {
    if (value === null || value === undefined || value === '') return null;
    var parsed = Number(value);
    return Number.isFinite(parsed) ? parsed : null;
  }
  function fmtInt(value) {
    var n = num(value);
    return n === null ? '—' : n.toLocaleString('zh-CN');
  }
  function compact(value) {
    var n = num(value);
    if (n === null) return '—';
    var abs = Math.abs(n);
    if (abs >= 1e9) return (n / 1e9).toFixed(2).replace(/\.?0+$/, '') + 'B';
    if (abs >= 1e6) return (n / 1e6).toFixed(2).replace(/\.?0+$/, '') + 'M';
    if (abs >= 1e4) return (n / 1e4).toFixed(2).replace(/\.?0+$/, '') + '万';
    return fmtInt(n);
  }
  function money(minor, currency) {
    var n = num(minor);
    if (n === null) return '—';
    var code = String(currency || 'CNY').toUpperCase();
    var symbols = { CNY: '¥', USD: '$', EUR: '€', GBP: '£', JPY: '¥' };
    var body = Math.abs(n / 100).toLocaleString('zh-CN', { minimumFractionDigits: 2, maximumFractionDigits: 2 });
    return (n < 0 ? '-' : '') + (symbols[code] || code + ' ') + body;
  }
  function dt(ms) {
    var n = num(ms);
    if (n === null || n <= 0) return '—';
    return new Date(n).toLocaleString('zh-CN', {
      year: 'numeric', month: '2-digit', day: '2-digit', hour: '2-digit', minute: '2-digit', hour12: false
    }).replace(/\//g, '-');
  }
  function dateOnly(ms) {
    var n = num(ms);
    if (n === null || n <= 0) return '—';
    return new Date(n).toLocaleDateString('zh-CN', { year: 'numeric', month: '2-digit', day: '2-digit' }).replace(/\//g, '-');
  }
  function relative(ms) {
    var n = num(ms);
    if (n === null || n <= 0) return '—';
    var diff = Date.now() - n;
    if (diff < 60 * 1000) return '刚刚';
    if (diff < 60 * 60 * 1000) return Math.floor(diff / 60000) + ' 分钟前';
    if (diff < 24 * 60 * 60 * 1000) return Math.floor(diff / 3600000) + ' 小时前';
    if (diff < 7 * 24 * 60 * 60 * 1000) return Math.floor(diff / 86400000) + ' 天前';
    return dateOnly(n);
  }
  function percent(part, total) {
    var p = num(part), t = num(total);
    if (p === null || t === null || t <= 0) return null;
    return (p / t) * 100;
  }
  function unitValue(value, unit) {
    if (unit === 'edg_cache') return compact(value);
    return compact(value);
  }
  function labelFor(value, labels) {
    if (Array.isArray(value)) {
      return value.length ? value.map(function (item) { return labels[item] || item; }).join(' / ') : '—';
    }
    return labels[value] || value || '—';
  }
  function firstNumber() {
    for (var i = 0; i < arguments.length; i += 1) {
      var value = num(arguments[i]);
      if (value !== null) return value;
    }
    return null;
  }
  function shortId(id) {
    var text = String(id || '');
    return text.length > 12 ? text.slice(0, 8) + '…' + text.slice(-3) : text;
  }
  function currentOrg() {
    var orgs = state.overview && Array.isArray(state.overview.orgs) ? state.overview.orgs : [];
    for (var i = 0; i < orgs.length; i += 1) {
      if (orgs[i].org_id === state.orgId) return orgs[i];
    }
    return orgs[0] || null;
  }
  function user() {
    return (state.overview && state.overview.user) || (state.me && state.me.user) || {};
  }
  function toast(text) {
    var el = $('toast');
    if (!el) return;
    el.textContent = text;
    el.classList.add('show');
    clearTimeout(toast.timer);
    toast.timer = setTimeout(function () { el.classList.remove('show'); }, 3200);
  }
  function setText(id, text) {
    var el = $(id);
    if (el) el.textContent = text == null ? '—' : text;
  }
  function apiMessage(payload, fallback) {
    if (!payload) return fallback;
    if (typeof payload.detail === 'string') return payload.detail;
    if (Array.isArray(payload.detail)) {
      return payload.detail.map(function (item) {
        return item && (item.msg || item.message) ? (item.msg || item.message) : '';
      }).filter(Boolean).join('；') || fallback;
    }
    return payload.message || payload.error || payload.code || fallback;
  }

  /* --------------------------------------------------------------------- api */
  async function api(path, options) {
    var opts = options || {};
    var method = opts.method || 'GET';
    var headers = Object.assign({ accept: 'application/json' }, opts.headers || {});
    var body;
    if (opts.json !== undefined) {
      headers['content-type'] = 'application/json';
      body = JSON.stringify(opts.json);
    } else if (opts.body !== undefined) {
      body = opts.body;
    }
    if (opts.csrf) {
      if (!state.csrf) await ensureCsrf();
      headers['x-csrf-token'] = state.csrf;
    }

    var requestUrl = path.indexOf('/api/') === 0 ? path : API + path;
    var response = await fetch(requestUrl, {
      method: method,
      credentials: 'same-origin',
      headers: headers,
      body: body,
      cache: 'no-store'
    });

    var text = await response.text();
    var payload = null;
    if (text) {
      try { payload = JSON.parse(text); }
      catch (_) { payload = { message: text.slice(0, 300) }; }
    }

    if (!response.ok) {
      if (response.status === 401 && !opts.noRefresh && path.indexOf('/auth/') !== 0) {
        var refreshed = await api('/auth/refresh', { method: 'POST', noRefresh: true });
        if (refreshed && refreshed.csrf_token) state.csrf = refreshed.csrf_token;
        return api(path, Object.assign({}, opts, { noRefresh: true }));
      }
      var error = new Error(apiMessage(payload, '请求失败（HTTP ' + response.status + '）'));
      error.status = response.status;
      error.code = payload && payload.code ? payload.code : '';
      throw error;
    }
    return payload === null ? {} : payload;
  }
  async function ensureCsrf() {
    if (state.csrf) return;
    var session = await api('/auth/refresh', { method: 'POST', noRefresh: true });
    state.csrf = session && session.csrf_token ? session.csrf_token : '';
    if (!state.csrf) throw new Error('无法取得 CSRF 令牌，请重新登录');
  }

  /* ------------------------------------------------------------------- theme */
  function applyTheme(theme) {
    var next = theme === 'light' ? 'light' : 'dark';
    document.documentElement.dataset.theme = next;
    try { localStorage.setItem('mg.account.theme', next); } catch (_) {}
    var button = $('theme-toggle');
    if (button) button.setAttribute('aria-label', next === 'dark' ? '切换到浅色' : '切换到深色');
  }
  function initTheme() {
    applyTheme(document.documentElement.dataset.theme === 'light' ? 'light' : 'dark');
    var button = $('theme-toggle');
    if (button) {
      button.addEventListener('click', function () {
        applyTheme(document.documentElement.dataset.theme === 'dark' ? 'light' : 'dark');
      });
    }
    window.addEventListener('storage', function (event) {
      if (event.key === 'mg.account.theme') applyTheme(event.newValue);
    });
  }

  /* ---------------------------------------------------------------- auth ui */
  function setAuthView(mode) {
    var next = ['register', 'forgot', 'reset'].indexOf(mode) >= 0 ? mode : 'login';
    var loginTab = $('tab-login'), registerTab = $('tab-register');
    var loginForm = $('login-form'), registerForm = $('register-form');
    var forgotForm = $('forgot-form'), resetForm = $('reset-form');
    var forgotOpen = $('forgot-open');
    if (loginTab) { loginTab.classList.toggle('active', next === 'login'); loginTab.setAttribute('aria-selected', next === 'login' ? 'true' : 'false'); }
    if (registerTab) { registerTab.classList.toggle('active', next === 'register'); registerTab.setAttribute('aria-selected', next === 'register' ? 'true' : 'false'); }
    if (loginForm) loginForm.hidden = next !== 'login';
    if (registerForm) registerForm.hidden = next !== 'register';
    if (forgotForm) forgotForm.hidden = next !== 'forgot';
    if (resetForm) resetForm.hidden = next !== 'reset';
    if (forgotOpen) forgotOpen.hidden = next !== 'login';
    setAuthError('');
  }
  function setAuthTab(tab) {
    setAuthView(tab === 'register' ? 'register' : 'login');
  }
  function setAuthError(text) {
    var el = $('auth-error');
    if (el) el.textContent = text || '';
  }
  function setFormBusy(form, busy) {
    if (!form) return;
    form.setAttribute('aria-busy', busy ? 'true' : 'false');
    $$('button, input', form).forEach(function (el) { el.disabled = busy; });
  }
  function showAuth() {
    var auth = $('auth-view'), account = $('account-view');
    if (auth) auth.hidden = false;
    if (account) account.hidden = true;
    var links = $('acct-links');
    if (links) links.hidden = true;
    var logout = $('logout');
    if (logout) logout.hidden = true;
    var adminEntry = $('admin-entry');
    if (adminEntry) adminEntry.hidden = true;
    document.title = '个人中心 · Marguerite';
  }
  function showAccount() {
    var auth = $('auth-view'), account = $('account-view');
    if (auth) auth.hidden = true;
    if (account) account.hidden = false;
    var links = $('acct-links');
    if (links) links.hidden = false;
    var logout = $('logout');
    if (logout) logout.hidden = false;
    // 只有 /auth/me 对 ADMIN_EMAIL 匹配账户返回 admin_entry 时才显示；
    // 普通账户的 DOM 里该节点保持 hidden，前台不存在公开后台入口。
    var adminEntry = $('admin-entry');
    if (adminEntry) adminEntry.hidden = !(state.me && state.me.admin_entry);
    document.title = '账户概览 · Marguerite';
  }
  function resetState() {
    state.csrf = '';
    state.me = null;
    state.overview = null;
    state.orgId = '';
    state.features = null;
    state.featuresError = '';
    state.overviewError = '';
    state.desktopDevices = [];
    state.desktopError = '';
    state.desktopPendingApproval = false;
    state.deviceBusy = false;
    state.rewards = null;
    state.rewardsError = '';
    state.checkin = null;
    state.checkinError = '';
    state.recharge = null;
    state.rechargeError = '';
    state.referral = '';
    state.referralError = '';
    state.quota = null;
    state.metering = null;
    state.usageError = '';
    state.showAllSessions = false;
    state.loadedAt = 0;
    state.started = false;
  }

  /* --------------------------------------------------------------- data load */
  async function afterAuth() {
    state.me = await api('/auth/me', { noRefresh: true });
    showAccount();
    await refreshOverview({ silent: true });
    void loadEcoAccount();
    void loadSupportTickets();
    void loadMcpKeys();
    if (!state.started) {
      state.started = true;
      window.scrollTo(0, 0);
    }
  }

  var mcpApplication = null;
  var mcpLatestSecret = '';

  function showMcpSecret(plaintext) {
    mcpLatestSecret = String(plaintext || '');
    var panel = $('mcp-secret-panel');
    var note = $('mcp-secret-note');
    var value = $('mcp-secret-value');
    if (!panel || !note || !value) return;
    if (!mcpLatestSecret) {
      panel.hidden = true;
      note.hidden = true;
      value.textContent = '';
      return;
    }
    value.textContent = mcpLatestSecret;
    panel.hidden = false;
    note.hidden = false;
  }

  async function copyMcpSecret() {
    if (!mcpLatestSecret) return;
    try {
      if (navigator.clipboard && navigator.clipboard.writeText) {
        await navigator.clipboard.writeText(mcpLatestSecret);
      } else {
        var node = $('mcp-secret-value');
        var range = document.createRange();
        range.selectNodeContents(node);
        var selection = window.getSelection();
        selection.removeAllRanges();
        selection.addRange(range);
        document.execCommand('copy');
      }
      toast('Key 已复制，请立即保存');
    } catch (error) {
      setText('mcp-message', '自动复制失败，请手动选择 Key 文本复制。');
    }
  }

  async function issueMcpApplicationKey(button) {
    if (!mcpApplication || !mcpApplication.id) return;
    button.disabled = true;
    try {
      var result = await api('/api/mcp/v1/applications/' + encodeURIComponent(mcpApplication.id) + '/keys', {
        method: 'POST', csrf: true, json: {}
      });
      if (!result.key) throw new Error('服务端未返回一次性 Key');
      showMcpSecret(result.key);
      setText('mcp-message', '新 Key 已签发；旧 Key 不受影响。请立即保存，邮件领取链接会自动发送。');
      toast('新 Key 已签发');
      await loadMcpKeys({ preserveSecret: true });
    } catch (error) {
      setText('mcp-message', '签发失败：' + error.message);
      button.disabled = false;
    }
  }

  async function loadMcpKeys(options) {
    var opts = options || {};
    var list = $('mcp-key-list');
    if (!list) return;
    if (!opts.preserveSecret) showMcpSecret('');
    try {
      var results = await Promise.all([
        api('/api/mcp/v1/keys'),
        api('/api/mcp/v1/applications/me').catch(function (error) {
          if (error.status === 404) return { application: null };
          throw error;
        })
      ]);
      var result = results[0];
      mcpApplication = results[1] && results[1].application ? results[1].application : null;
      var keys = Array.isArray(result.keys) ? result.keys : [];
      var app = mcpApplication;
      var appLabel = !app ? '未申请' : app.status === 'approved' ? '已批准' : app.status === 'pending' ? '人工审核中' : '已拒绝';
      setText('mcp-app-state', appLabel + (keys.length ? ' · ' + keys.length + ' 个 Key' : ''));
      if (!app) {
        setText('mcp-application', '尚未提交开发者申请。请先在申请页确认研究用途与模拟盘边界。');
      } else if (app.status === 'pending') {
        setText('mcp-application', '申请正在人工审核，批准并授予权限后会发送邮件；请等待审核结果。');
      } else if (app.status === 'rejected') {
        setText('mcp-application', '申请未通过：' + (app.review_reason || '请联系管理员了解原因。'));
      } else {
        setText('mcp-application', '申请已批准' + (app.review_reason ? ' · 审核说明：' + app.review_reason : '') + '。额外 scope 由管理员授权；重新签发只继承原权限。');
      }
      if (!keys.length) {
        list.innerHTML = '<p class="empty">还没有可用 Key。'
          + (app && app.status === 'approved' ? '可在下方重新签发；吊销/暂停状态以服务端审核为准。' : '提交用途并通过审核后即可创建。')
          + '</p>';
      } else {
        list.innerHTML = keys.map(function (key) {
          var status = key.status || (key.revoked_at_ms ? 'revoked' : 'active');
          var label = status === 'active' ? '有效' : status === 'suspended' ? '已暂停' : '已吊销';
          var scopes = Array.isArray(key.scopes) ? key.scopes.join(' · ') : '';
          return '<div class="session-row" data-mcp-key="' + esc(key.id) + '">'
            + '<div><b>' + esc(key.prefix || key.id) + '</b><p class="field-note">'
            + esc(label + ' · ' + scopes + ' · RPM ' + fmtInt(key.rpm))
            + (key.last_used_at_ms ? ' · 最近使用 ' + esc(dt(key.last_used_at_ms)) : ' · 尚未使用')
            + '</p></div>'
            + (status === 'active' ? '<button type="button" class="btn btn--ghost" data-mcp-revoke="' + esc(key.id) + '">吊销</button>' : '')
            + '</div>';
        }).join('');
        list.querySelectorAll('[data-mcp-revoke]').forEach(function (button) {
          button.addEventListener('click', async function () {
            if (!confirm('吊销后使用该 Key 的 MCP 客户端会立即失效，确定继续？')) return;
            button.disabled = true;
            try {
              await api('/api/mcp/v1/keys/' + encodeURIComponent(button.dataset.mcpRevoke) + '/revoke', {
                method: 'POST', csrf: true, json: { reason: '用户在账户中心吊销' }
              });
              toast('Key 已吊销');
              await loadMcpKeys();
            } catch (error) {
              setText('mcp-message', '吊销失败：' + error.message);
              button.disabled = false;
            }
          });
        });
      }
      var actions = document.querySelector('#developer .actions');
      var reissue = $('mcp-reissue-key');
      if (reissue) reissue.remove();
      if (app && app.status === 'approved' && actions) {
        reissue = document.createElement('button');
        reissue.id = 'mcp-reissue-key';
        reissue.type = 'button';
        reissue.className = 'btn btn--ghost';
        reissue.textContent = keys.some(function (key) { return key.status === 'active'; }) ? '新增 Key' : '重新签发 Key';
        reissue.addEventListener('click', function () { void issueMcpApplicationKey(reissue); });
        actions.insertBefore(reissue, $('mcp-refresh-keys'));
      }
    } catch (error) {
      setText('mcp-app-state', '不可用');
      setText('mcp-application', '申请状态读取失败');
      list.innerHTML = '<p class="empty">MCP Key 读取失败：' + esc(error.message) + '</p>';
    }
  }

  // 生态钱包与作品库摘要：来自 /api/eco（注意：生态路由不在 /api/v1 前缀下，
  // 这里用原生 fetch；失败不打扰主账户流）。
  async function loadEcoAccount() {
    var section = document.getElementById('eco-account');
    var host = document.getElementById('eco-account-metrics');
    if (!section || !host) return;
    function eco(path) {
      return fetch(path, { credentials: 'same-origin', headers: { accept: 'application/json' } })
        .then(function (r) { if (!r.ok) throw new Error('HTTP ' + r.status); return r.json(); });
    }
    try {
      var wallet = await eco('/api/eco/wallet');
      var purchases = await eco('/api/eco/purchases');
      var items = (purchases && purchases.items) || [];
      state.ecoWallet = wallet;
      state.ecoError = '';
      var metrics = [
        ['积分', wallet.points || 0],
        ['可用余额', '¥' + ((wallet.credits_cents || 0) / 100).toFixed(2)],
        ['已购作品', items.length],
        ['今日游戏产出', (wallet.today_game_points || 0) + ' / ' + (wallet.daily_game_cap || 3000)]
      ];
      host.innerHTML = metrics.map(function (m) {
        return '<div class="eco-account__metric"><small>' + escHtml(m[0]) + '</small><b>' + escHtml(String(m[1])) + '</b></div>';
      }).join('');
      var rates = wallet.rates || {};
      var perYuan = Math.floor(Number(rates.points_per_cny || 0) * Number(rates.credits_to_points == null ? 1 : rates.credits_to_points));
      var minCents = Number(rates.exchange_min_credits_cents || 100);
      setText('eco-topup-note', '单向购买：¥1 = ' + perYuan + ' 积分，最低 ¥' + (minCents / 100).toFixed(2)
        + '，每日上限 ¥' + (Number(rates.daily_exchange_cap_credits_cents || 50000) / 100).toFixed(2)
        + '；积分不可兑换余额或现金。');
      var amount = $('eco-topup-amount');
      if (amount && !amount.value) amount.value = (minCents / 100).toFixed(2);
      if (amount) amount.min = (minCents / 100).toFixed(2);
      section.hidden = false;
    } catch (_error) {
      // 生态接口不可用（例如旧库未迁移）时保持隐藏，不影响主账户中心。
      state.ecoWallet = null;
      state.ecoError = _error.message || '生态钱包不可用';
      section.hidden = true;
    }
  }

  // 工单：付款页判"小票已用过 / 小票存疑"时用户在那边开的单，回复也在这里看。
  // 走同域的收款核验服务（/receipt/api/tickets），会话 Cookie 一起带过去，服务端认人。
  var TICKET_TOPIC = {
    receipt_used: '小票已用过',
    receipt_suspect: '小票存疑',
    not_credited: '没到账',
    other: '其他'
  };
  var TICKET_STATUS = {
    OPEN: ['待受理', 'open'],
    REVIEWING: ['处理中', ''],
    RESOLVED: ['已解决', 'done'],
    CLOSED: ['已关闭', '']
  };

  function ticketTime(ts) {
    try {
      return new Date(ts * 1000).toLocaleString('zh-CN', { hour12: false });
    } catch (_) { return ''; }
  }

  function renderTicket(t) {
    var st = TICKET_STATUS[t.status] || [t.status, ''];
    var head = '<div class="eco-ticket__head"><div>'
      + '<span class="eco-ticket__id">' + escHtml(t.id) + '</span> '
      + '<span class="chip chip--' + (st[1] || 'plain') + '">' + escHtml(st[0]) + '</span> '
      + '<span class="chip">' + escHtml(TICKET_TOPIC[t.topic] || t.topic) + '</span>'
      + '</div><span class="eco-ticket__meta">' + escHtml(ticketTime(t.created_at)) + '</span></div>';
    var meta = '';
    if (t.order_id) meta += '订单 ' + escHtml(t.order_id);
    if (t.contact) meta += (meta ? ' · ' : '') + '联系方式 ' + escHtml(t.contact);
    var body = t.body ? '<div class="eco-ticket__body">' + escHtml(t.body) + '</div>' : '';
    var msgs = (t.messages || []).map(function (m) {
      return '<div class="eco-ticket__msg' + (m.author === 'admin' ? ' is-admin' : '') + '">'
        + '<small>' + (m.author === 'admin' ? '运营' : '我') + ' · ' + escHtml(ticketTime(m.created_at)) + '</small>'
        + escHtml(m.body) + '</div>';
    }).join('');
    var canReply = t.status === 'OPEN' || t.status === 'REVIEWING';
    var reply = canReply
      ? '<div class="eco-ticket__reply"><input placeholder="补充一句说明（运营能看到）" data-ticket-reply="'
        + escHtml(t.id) + '"><button class="btn btn--quiet" type="button" data-ticket-send="'
        + escHtml(t.id) + '">发送</button></div>'
      : '';
    return '<article class="eco-ticket" data-status="' + escHtml(t.status) + '">'
      + head
      + (meta ? '<div class="eco-ticket__meta">' + meta + '</div>' : '')
      + body
      + (msgs ? '<div class="eco-ticket__msgs">' + msgs + '</div>' : '')
      + reply
      + '</article>';
  }

  function paintTickets(items) {
    var host = document.getElementById('eco-ticket-list');
    if (!host) return;
    if (!items.length) {
      host.innerHTML = '<p class="empty">还没有工单。在付款页被判「小票已用过」或「小票存疑」时，点「有疑虑，申请人工核查」就会自动建单。</p>';
      return;
    }
    host.innerHTML = items.map(renderTicket).join('');
    Array.prototype.forEach.call(host.querySelectorAll('[data-ticket-send]'), function (btn) {
      btn.addEventListener('click', function () {
        var id = btn.getAttribute('data-ticket-send');
        var input = host.querySelector('[data-ticket-reply="' + id + '"]');
        var text = input ? input.value.trim() : '';
        if (!text) { input.placeholder = '写一句再发送'; return; }
        btn.disabled = true;
        fetch('/receipt/api/tickets/' + encodeURIComponent(id) + '/messages', {
          method: 'POST',
          credentials: 'same-origin',
          headers: { 'content-type': 'application/json', accept: 'application/json' },
          body: JSON.stringify({ body: text })
        }).then(function (r) {
          if (!r.ok) throw new Error('HTTP ' + r.status);
          return r.json();
        }).then(function () {
          setText('eco-ticket-message', '已补充，运营能看到。');
          return loadSupportTickets();
        }).catch(function (error) {
          setText('eco-ticket-message', '补充失败：' + error.message);
          btn.disabled = false;
        });
      });
    });
  }

  function localTicketIds() {
    try {
      var a = JSON.parse(localStorage.getItem('rv_ticket_ids') || '[]');
      return Array.isArray(a) ? a.filter(function (v) { return typeof v === 'string' && v; }) : [];
    } catch (e) { return []; }
  }

  async function fetchTicketById(id) {
    try {
      var res = await fetch('/receipt/api/tickets/' + encodeURIComponent(id), {
        credentials: 'same-origin', headers: { accept: 'application/json' }
      });
      if (!res.ok) return null;
      var data = await res.json();
      return (data && data.ticket) || null;
    } catch (e) { return null; }
  }

  async function loadSupportTickets() {
    var section = document.getElementById('tickets');
    var host = document.getElementById('eco-ticket-list');
    if (!section || !host) return;
    var items = [];
    var seen = {};
    function push(t) {
      if (!t || !t.id || seen[t.id]) return;
      seen[t.id] = 1;
      items.push(t);
    }
    try {
      var res = await fetch('/receipt/api/tickets/mine?limit=30', {
        credentials: 'same-origin',
        headers: { accept: 'application/json' }
      });
      if (res.ok) {
        var data = await res.json();
        ((data && data.items) || []).forEach(push);
      }
    } catch (error) { /* 未登录或服务不可用时退回到本机工单号 */ }
    var ids = localTicketIds();
    if (ids.length) {
      var fetched = await Promise.all(ids.slice(0, 20).map(fetchTicketById));
      fetched.forEach(push);
    }
    items.sort(function (a, b) { return (b.created_at || 0) - (a.created_at || 0); });
    if (!items.length && !ids.length) {
      // 既没有登录会话、本机也没提交过工单：保持隐藏，不占版面
      section.hidden = true;
      return;
    }
    paintTickets(items);
    section.hidden = false;
  }

  async function submitTicketLookup(event) {
    event.preventDefault();
    var code = (document.getElementById('eco-ticket-code') || {}).value || '';
    code = code.trim().toUpperCase();
    if (!code) { setText('eco-ticket-message', '先填工单号'); return; }
    try {
      var res = await fetch('/receipt/api/tickets/' + encodeURIComponent(code), {
        credentials: 'same-origin',
        headers: { accept: 'application/json' }
      });
      var data = await res.json();
      if (!res.ok) throw new Error(data.error || ('HTTP ' + res.status));
      paintTickets([{
        id: data.ticket.id,
        status: data.ticket.status,
        topic: data.ticket.topic,
        order_id: data.ticket.order_id,
        contact: data.ticket.contact,
        body: data.ticket.body,
        created_at: data.ticket.created_at,
        messages: data.messages || []
      }]);
      setText('eco-ticket-message', '已找到 ' + data.ticket.id);
    } catch (error) {
      setText('eco-ticket-message', '查不到这张工单：' + error.message);
    }
  }

  async function submitEcoTopup(event) {
    event.preventDefault();
    var button = $('eco-topup-submit');
    var amountInput = $('eco-topup-amount');
    var method = $('eco-topup-method');
    var message = $('eco-topup-message');
    if (!state.ecoWallet) { setText('eco-topup-message', '钱包尚未读取，请稍后重试。'); return; }
    var mins = Number((state.ecoWallet.rates || {}).exchange_min_credits_cents || 100);
    if (method && method.value === 'receipt') {
      // 与套餐页同一个付款组件、同一套核验链路：这里只是把金额和备注换成积分购买。
      var wantCents = Math.round(Number(amountInput && amountInput.value || 0) * 100);
      if (!wantCents || wantCents < mins) { setText('eco-topup-message', '购买金额不能低于 ¥' + (mins / 100).toFixed(2)); return; }
      if (!window.ReceiptPay) { setText('eco-topup-message', '付款组件未加载，请刷新页面重试。'); return; }
      message.textContent = '正在创建收款单…';
      try {
        await window.ReceiptPay.open({
          amountCents: wantCents,
          label: '积分购买',
          // 备注要能对上账：组织 + 金额（分）。没有组织就不建单，否则运营不知道给谁入账。
          note: 'marguerite credits ' + (state.orgId || 'no-org') + ' ' + wantCents,
          onApproved: function () { message.textContent = '已到账：运营放行后积分写入账本，稍后刷新可见。'; refreshOverview({ silent: true }).catch(function () {}); }
        });
        message.textContent = '收款单已创建：扫码付款后在小票页上传「小票单详情」，核验通过由运营放行入账。';
      } catch (error) {
        message.textContent = '创建收款单失败：' + (error.message || '未知错误');
      }
      return;
    }
    if (method && method.value === 'third_party') {
      setText('eco-topup-message', '第三方直付要商户号，还在审批，这条通道不会创建订单。现在请把支付方式换成「微信扫码 · 收款小票核验」，那条是真能付的。');
      return;
    }
    if (method && method.value !== 'balance' && method.value !== 'receipt') {
      // 理论上到不了这里；真到了也不能装作成功，直说当前选项不可用。
      setText('eco-topup-message', '当前支付方式不可用，请重新选择（账户余额 或 微信扫码 · 收款小票核验）。');
      return;
    }
    var cents = Math.round(Number(amountInput && amountInput.value || 0) * 100);
    var minCents = Number((state.ecoWallet.rates || {}).exchange_min_credits_cents || 100);
    if (!cents || cents < minCents) { setText('eco-topup-message', '购买金额不能低于 ¥' + (minCents / 100).toFixed(2)); return; }
    var balanceCents = Number(state.ecoWallet.credits_cents || 0);
    if (cents > balanceCents) {
      setText('eco-topup-message', '余额不足：当前余额 ¥' + (balanceCents / 100).toFixed(2) + '，本次需 ¥' + (cents / 100).toFixed(2) + '。第三方直付通道未配置时不会创建订单。');
      return;
    }
    button.disabled = true;
    message.textContent = '正在写入账本…';
    try {
      await ensureCsrf();
      var response = await fetch('/api/eco/wallet/exchange', {
        method: 'POST',
        credentials: 'same-origin',
        headers: { accept: 'application/json', 'content-type': 'application/json', 'x-csrf-token': state.csrf },
        body: JSON.stringify({
          direction: 'credits_to_points', amount: cents,
          idempotency_key: 'account-' + Date.now() + '-' + Math.random().toString(36).slice(2, 8)
        })
      });
      var payload = await response.json().catch(function () { return {}; });
      if (!response.ok) throw new Error(apiMessage(payload, '购买失败（HTTP ' + response.status + '）'));
      message.textContent = '购买成功：+' + (payload.received_points || 0) + ' 积分，已写入服务端账本。';
      toast('积分已到账');
      await loadEcoAccount();
      await refreshOverview({ silent: true });
    } catch (error) {
      message.textContent = '购买失败：' + (error.message || '未知错误');
    } finally {
      button.disabled = false;
    }
  }

  function escHtml(value) {
    return String(value == null ? '' : value)
      .replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;')
      .replace(/"/g, '&quot;').replace(/'/g, '&#39;');
  }

  async function refreshOverview(options) {
    var opts = options || {};
    try {
      state.overview = await api('/me/overview');
      state.overviewError = '';
    } catch (error) {
      if (error.status === 401) {
        resetState();
        showAuth();
        setAuthError('会话已失效，请重新登录');
        return false;
      }
      state.overviewError = error.message;
      renderBanner();
      if (!opts.silent) toast('账户数据未加载：' + error.message);
      return false;
    }

    var orgs = Array.isArray(state.overview.orgs) ? state.overview.orgs : [];
    var exists = false;
    for (var i = 0; i < orgs.length; i += 1) {
      if (orgs[i].org_id === state.orgId) { exists = true; break; }
    }
    if (!exists) state.orgId = orgs.length ? orgs[0].org_id : '';
    state.loadedAt = Date.now();
    renderAll();
    await loadFeatures();
    await loadDesktopDevices();
    await loadRewards();
    await loadOrgExtras();
    return true;
  }

  async function loadDesktopDevices() {
    try {
      var devices = await api('/desktop/devices');
      state.desktopDevices = Array.isArray(devices) ? devices : [];
      state.desktopError = '';
      if (state.desktopDevices.some(function (item) { return !item.revoked_at_ms; })) {
        state.desktopPendingApproval = false;
      }
    } catch (error) {
      state.desktopDevices = [];
      state.desktopError = error.message;
    }
    renderDesktopDevices();
  }

  function renderDesktopDevices() {
    var list = $('desktop-device-list');
    var badge = $('desktop-badge');
    if (!list) return;
    var active = state.desktopDevices.filter(function (item) {
      return !item.revoked_at_ms;
    });
    var org = currentOrg();
    var quota = org && org.desktop_devices ? org.desktop_devices : null;
    var quotaNode = $('desktop-quota');
    if (quotaNode) {
      quotaNode.textContent = quota
        ? '设备名额：' + active.length + ' / ' + quota.limit + ' 台已绑定'
          + (active.length >= quota.limit ? ' · 已达档位上限，先吊销旧设备才能授权新设备' : '')
        : '设备名额：—';
    }
    if (badge) badge.textContent = quota
      ? active.length + '/' + quota.limit + ' 台'
      : (active.length ? active.length + ' 台' : (state.desktopPendingApproval ? '待桌面端兑换' : '未连接'));
    if (state.desktopError) {
      list.innerHTML = '<p class="empty">读取失败：' + esc(state.desktopError) + '</p>';
      return;
    }
    if (!active.length) {
      list.innerHTML = '<p class="empty">还没有已授权的桌面设备。先在桌面端生成设备码。</p>';
      return;
    }
    list.innerHTML = active.map(function (item) {
      var seen = num(item.last_seen_at_ms);
      var online = seen !== null && seen > 0 && (Date.now() - seen) < 5 * 60 * 1000;
      var presence = seen ? (online ? '在线' : '最近活动 ' + relative(seen)) : '尚未同步';
      return '<div class="session-row">'
        + '<div class="session-main">'
        + '<div class="session-name">' + esc(item.device_name || 'Marguerite Desktop')
        + '<span class="session-current">' + esc(item.tier_id || '—') + '</span>'
        + '<span class="session-presence' + (online ? ' is-online' : '') + '">' + esc(presence) + '</span></div>'
        + '<div class="session-meta">授权 ' + esc(dt(item.created_at_ms))
        + ' · 最近活动 ' + esc(relative(item.last_seen_at_ms)) + '</div>'
        + '</div>'
        + '<button class="session-revoke" type="button" data-desktop-revoke="' + esc(item.id) + '">吊销</button>'
        + '</div>';
    }).join('');
  }

  function setDeviceMessage(text, error) {
    var node = $('device-message');
    if (!node) return;
    node.textContent = text || '';
    node.classList.toggle('is-error', Boolean(error));
  }

  async function approveDevice(event) {
    event.preventDefault();
    if (state.deviceBusy) return;
    var input = $('device-code-input');
    var button = $('device-approve-submit');
    var code = input ? input.value.trim().toUpperCase() : '';
    var org = currentOrg();
    if (!code) {
      setDeviceMessage('请输入桌面端显示的设备码', true);
      if (input) input.focus();
      return;
    }
    if (!org) {
      setDeviceMessage('当前账号没有可授权的组织', true);
      return;
    }
    state.deviceBusy = true;
    if (button) button.disabled = true;
    setDeviceMessage('正在授权…');
    try {
      var result = await api('/desktop/approve', {
        method: 'POST',
        csrf: true,
        json: { user_code: code, org_id: org.org_id, action: 'approve' }
      });
      state.desktopPendingApproval = true;
      renderDesktopDevices();
      setDeviceMessage('已授权。桌面端轮询成功后会出现在设备列表。');
      if (input) input.value = '';
      toast('桌面设备已授权' + (result && result.tier ? '：' + result.tier : ''));
      await loadDesktopDevices();
    } catch (error) {
      setDeviceMessage('授权失败：' + error.message, true);
    } finally {
      state.deviceBusy = false;
      if (button) button.disabled = false;
    }
  }

  async function loadFeatures() {
    var org = currentOrg();
    if (!org) {
      state.features = null;
      state.featuresError = '';
      renderFeatures();
      renderBanner();
      return;
    }
    try {
      state.features = await api('/orgs/' + encodeURIComponent(org.org_id) + '/features');
      state.featuresError = '';
    } catch (error) {
      state.features = null;
      state.featuresError = error.message;
    }
    renderFeatures();
    renderBanner();
  }

  /* ------------------------------------------------------------------ render */
  async function loadRewards() {
    var org = currentOrg();
    if (!org) {
      state.rewards = null;
      state.rewardsError = '';
      renderRewards();
      return;
    }
    try {
      state.rewards = await api('/orgs/' + encodeURIComponent(org.org_id) + '/rewards');
      state.rewardsError = '';
    } catch (error) {
      state.rewards = null;
      state.rewardsError = error.message;
    }
    renderRewards();
  }

  function renderRewards() {
    var card = $('rewards');
    if (!card) return;
    var badge = $('rewards-state');
    if (state.rewardsError) {
      if (badge) badge.textContent = '读取失败';
      setText('star-balance', '—');
      var list = $('reset-card-list');
      if (list) list.innerHTML = '<p class="empty">星辰与重置卡未加载：' + esc(state.rewardsError) + '</p>';
      var ledger = $('star-ledger');
      if (ledger) ledger.innerHTML = '';
      return;
    }
    if (!state.rewards) {
      if (badge) badge.textContent = '读取中';
      return;
    }
    if (badge) badge.textContent = '实时账本';
    setText('star-balance', fmtInt(state.rewards.star_balance));
    var cards = Array.isArray(state.rewards.cards) ? state.rewards.cards : [];
    var available = cards.filter(function (item) { return item.status === 'issued'; }).length;
    var availableNode = $('reset-card-available');
    var useButton = $('use-reset-card');
    if (availableNode) availableNode.textContent = '可用重置卡：' + available + ' 张';
    if (useButton) useButton.disabled = available === 0;
    var listNode = $('reset-card-list');
    if (listNode) {
      if (!cards.length) {
        listNode.innerHTML = '<p class="empty">当前组织还没有重置卡。运营发放后，输入口令即可兑付。</p>';
      } else {
        listNode.innerHTML = cards.slice(0, 8).map(function (item) {
          var status = item.status === 'issued' ? '未使用' : item.status === 'redeemed' ? '已兑付' : item.status;
          return '<div class="reward-row">'
            + '<div><b>重置卡 •••• ' + esc(item.code_hint) + '</b><small>'
            + (item.expires_at_ms ? '到期 ' + esc(dateOnly(item.expires_at_ms)) : '长期有效')
            + '</small></div>'
            + '<span class="chip ' + (item.status === 'issued' ? '' : 'muted') + '">' + esc(status) + '</span>'
            + '</div>';
        }).join('');
      }
    }
    var ledgerNode = $('star-ledger');
    if (ledgerNode) {
      var entries = Array.isArray(state.rewards.ledger) ? state.rewards.ledger.slice(0, 6) : [];
      ledgerNode.innerHTML = entries.length
        ? '<p class="mini-label">最近星辰流水</p><div class="reward-ledger__rows">' + entries.map(function (item) {
          return '<div><span>' + esc(item.reason || '星辰变动') + '<small>' + esc(dt(item.created_at_ms)) + '</small></span><b>' + (Number(item.delta) >= 0 ? '+' : '') + fmtInt(item.delta) + '</b></div>';
        }).join('') + '</div>'
        : '';
    }
  }

  async function redeemCard(event) {
    event.preventDefault();
    var org = currentOrg();
    var input = $('redeem-code');
    var message = $('redeem-message');
    var button = $('redeem-form') ? $('redeem-form').querySelector('button[type="submit"]') : null;
    var code = input ? input.value.trim().toUpperCase() : '';
    if (!org) { if (message) message.textContent = '当前账号没有可兑付的组织'; return; }
    if (!code) { if (message) message.textContent = '请输入重置卡口令'; if (input) input.focus(); return; }
    if (button) button.disabled = true;
    if (message) message.textContent = '正在兑付…';
    try {
      var result = await api('/orgs/' + encodeURIComponent(org.org_id) + '/reset-cards/redeem', {
        method: 'POST', csrf: true, json: { code: code }
      });
      var restored = Array.isArray(result.reset) ? result.reset.map(function (item) {
        return (UNIT_LABELS[item.unit] || item.unit) + ' +' + fmtInt(item.restored);
      }).join('；') : '';
      if (message) message.textContent = result.message + (restored ? '：' + restored : '');
      if (input) input.value = '';
      toast('重置卡已兑付');
      await refreshOverview({ silent: true });
    } catch (error) {
      if (message) message.textContent = '兑付失败：' + error.message;
    } finally {
      if (button) button.disabled = false;
    }
  }

  async function useResetCard() {
    var org = currentOrg();
    var message = $('use-card-message');
    var button = $('use-reset-card');
    if (!org) { if (message) message.textContent = '当前账号没有可使用的组织'; return; }
    if (button) button.disabled = true;
    if (message) message.textContent = '正在使用…';
    try {
      var result = await api('/orgs/' + encodeURIComponent(org.org_id) + '/reset-cards/use', {
        method: 'POST', csrf: true,
      });
      var restored = Array.isArray(result.reset) ? result.reset.map(function (item) {
        return (UNIT_LABELS[item.unit] || item.unit) + ' +' + fmtInt(item.restored);
      }).join('；') : '';
      if (message) message.textContent = '已恢复本期额度' + (restored ? '：' + restored : '');
      toast('重置卡已使用');
      await refreshOverview({ silent: true });
    } catch (error) {
      if (message) message.textContent = '使用失败：' + error.message;
      if (button) button.disabled = false;
    }
  }

  function renderAll() {
    renderIdentity();
    renderKpis();
    renderGateway();
    renderRing();
    renderTier();
    renderOrders();
    renderSessions();
    renderDesktopDevices();
    renderMeta();
    renderFeatures();
    renderProfile();
    renderBanner();
    setText('updated-at', state.loadedAt ? new Date(state.loadedAt).toLocaleTimeString('zh-CN', { hour12: false }) + ' 已同步' : '尚未读取');
  }

  /* ------------------------------------------------- 用量 / 签到 / 充值 / 邀请 */
  function orgPath(suffix) {
    return '/orgs/' + encodeURIComponent(state.orgId) + suffix;
  }

  async function loadOrgExtras() {
    await Promise.all([loadCheckin(), loadRecharge(), loadReferral(), loadUsage()]);
  }

  async function loadCheckin() {
    if (!state.orgId) {
      state.checkin = null;
      state.checkinError = '';
      renderCheckin();
      return;
    }
    try {
      state.checkin = await api(orgPath('/checkin'));
      state.checkinError = '';
    } catch (error) {
      state.checkin = null;
      state.checkinError = error.message;
    }
    renderCheckin();
  }

  function renderCheckin() {
    var data = state.checkin || {};
    var badge = $('checkin-state');
    var button = $('checkin-button');
    var note = $('checkin-note');
    var summary = $('checkin-summary');
    var enabled = !state.checkinError && data.enabled && data.available;
    if (badge) {
      badge.textContent = state.checkinError ? '读取失败' : (enabled ? (data.checked_in_today ? '今日已签到' : '可签到') : '暂未开放');
      badge.className = enabled ? 'badge ok' : 'badge';
    }
    if (note) {
      note.textContent = state.checkinError
        ? '签到状态读取失败：' + state.checkinError
        : (enabled ? '每天可签到一次，签到获得 1 星辰；星辰可用于兑换重置卡。' : (data.message || '签到功能暂未开放'));
    }
    if (button) {
      button.hidden = !enabled || !!data.checked_in_today;
      button.disabled = !enabled;
    }
    if (summary) {
      summary.textContent = enabled
        ? '连续 ' + (data.streak || 0) + ' 天 · 累计 ' + (data.total || 0) + ' 次 · 当前星辰 ' + (data.stars || 0)
        : '—';
    }
  }

  async function submitCheckin() {
    var button = $('checkin-button');
    if (!state.orgId || !button) return;
    button.disabled = true;
    try {
      var result = await api(orgPath('/checkin'), { method: 'POST', csrf: true });
      state.checkin = result;
      renderCheckin();
      setText('checkin-message', result.duplicate ? '今天已经签过，无需重复。' : '签到成功，星辰 +1。');
      if (!result.duplicate) toast('签到成功：星辰 +1');
      await loadRewards();
    } catch (error) {
      setText('checkin-message', '签到失败：' + error.message);
      button.disabled = false;
    }
  }

  async function loadRecharge() {
    if (!state.orgId) {
      state.recharge = null;
      state.rechargeError = '';
      renderRecharge();
      return;
    }
    try {
      state.recharge = await api(orgPath('/recharge'));
      state.rechargeError = '';
    } catch (error) {
      state.recharge = null;
      state.rechargeError = error.message;
    }
    renderRecharge();
  }

  function renderRecharge() {
    var data = state.recharge || {};
    var enabled = !state.rechargeError && data.enabled === true;
    var badge = $('recharge-state');
    var form = $('recharge-form');
    var submit = $('recharge-submit');
    if (badge) {
      badge.textContent = state.rechargeError ? '读取失败' : (enabled ? '沙箱通道' : '暂未开放');
      badge.className = enabled ? 'badge ok' : 'badge';
    }
    setText('recharge-note', state.rechargeError
      ? '充值通道状态读取失败：' + state.rechargeError
      : (data.message || (enabled ? '沙箱充值直接计入组织余额，不产生真实扣款。' : '充值通道未开放')));
    if (form) form.hidden = !enabled;
    if (submit) submit.disabled = !enabled;
  }

  async function submitRecharge(event) {
    event.preventDefault();
    if (!state.orgId) return;
    var input = $('recharge-amount');
    var yuan = parseFloat(input && input.value ? input.value : '0');
    if (!isFinite(yuan) || yuan <= 0) {
      setText('recharge-message', '请输入大于 0 的充值金额');
      return;
    }
    var minor = Math.round(yuan * 100);
    var submit = $('recharge-submit');
    if (submit) submit.disabled = true;
    try {
      var result = await api(orgPath('/recharge'), {
        method: 'POST',
        csrf: true,
        json: { amount_minor: minor, idempotency_key: 'acct-' + Date.now() + '-' + Math.random().toString(36).slice(2, 8) }
      });
      setText('recharge-message', '充值成功：+' + money(minor, 'CNY') + '，当前余额 ' + money(result.balance_minor, 'CNY'));
      toast('充值成功：' + money(minor, 'CNY'));
      if (input) input.value = '';
      await refreshOverview({ silent: true });
    } catch (error) {
      setText('recharge-message', '充值失败：' + error.message);
    } finally {
      if (submit) submit.disabled = false;
    }
  }

  async function loadReferral() {
    if (!state.orgId) {
      state.referral = '';
      state.referralError = '';
      renderReferral();
      return;
    }
    try {
      var result = await api(orgPath('/referral-code'));
      state.referral = result && result.code ? result.code : '';
      state.referralError = '';
    } catch (error) {
      state.referral = '';
      state.referralError = error.status === 403 ? '仅 owner / admin 可查看邀请码' : error.message;
    }
    renderReferral();
  }

  function renderReferral() {
    var badge = $('referral-state');
    var codeNode = $('referral-code');
    var copy = $('referral-copy');
    if (badge) {
      badge.textContent = state.referralError ? '不可用' : (state.referral ? '可分享' : '—');
      badge.className = state.referral ? 'badge ok' : 'badge';
    }
    if (codeNode) codeNode.textContent = state.referral || '—';
    if (copy) copy.disabled = !state.referral;
    setText('referral-message', state.referralError || '');
  }

  async function copyReferral() {
    if (!state.referral) return;
    try {
      if (navigator.clipboard && navigator.clipboard.writeText) {
        await navigator.clipboard.writeText(state.referral);
      } else {
        var node = $('referral-code');
        var range = document.createRange();
        range.selectNodeContents(node);
        var selection = window.getSelection();
        selection.removeAllRanges();
        selection.addRange(range);
      }
      setText('referral-message', '已复制邀请码：' + state.referral);
      toast('邀请码已复制');
    } catch (error) {
      setText('referral-message', '复制失败，请手动选择：' + state.referral);
    }
  }

  async function loadUsage() {
    var unit = state.usageUnit || 'token';
    if (!state.orgId) {
      state.quota = null;
      state.metering = null;
      state.usageError = '';
      renderUsage();
      return;
    }
    var quotaResult = await api(orgPath('/quota/balances') + '?unit=' + encodeURIComponent(unit))
      .then(function (value) { return { value: value }; }, function (error) { return { error: error }; });
    var meteringResult = await api(orgPath('/metering/' + encodeURIComponent(unit)))
      .then(function (value) { return { value: value }; }, function (error) { return { error: error }; });
    state.quota = quotaResult.value || null;
    state.metering = meteringResult.value || null;
    var errors = [];
    if (quotaResult.error) errors.push('配额余额：' + quotaResult.error.message);
    if (meteringResult.error) errors.push('计量明细：' + meteringResult.error.message);
    state.usageError = errors.join('；');
    renderUsage();
  }

  function renderUsage() {
    var quota = state.quota || {};
    var badge = $('usage-state');
    if (badge) {
      badge.textContent = state.usageError ? '部分不可用' : (state.quota ? '已同步' : '无数据');
      badge.className = state.usageError ? 'badge' : 'badge ok';
    }
    setText('usage-granted', quota.granted === undefined ? '—' : fmtInt(quota.granted));
    setText('usage-consumed', quota.consumed === undefined ? '—' : fmtInt(quota.consumed));
    setText('usage-available', quota.available === undefined ? '—' : fmtInt(quota.available));
    setText('usage-soft', quota.soft_limit === undefined ? '—' : fmtInt(quota.soft_limit));
    setText('usage-hard', quota.hard_limit === undefined ? '—' : fmtInt(quota.hard_limit));
    setText('usage-policy', quota.overage_policy || '—');
    setText('usage-period', quota.period_start_ms === undefined
      ? '—'
      : dt(quota.period_start_ms) + ' → ' + dt(quota.period_end_ms) + (quota.billing_timezone ? ' · ' + quota.billing_timezone : ''));

    var body = $('metering-rows');
    if (body) {
      var report = state.metering;
      if (!report) {
        body.innerHTML = '<tr><td colspan="5" class="empty">暂无计量数据</td></tr>';
      } else if (report.savings_display === 'NO_DATA' && report.usage_amount == null) {
        body.innerHTML = '<tr><td colspan="5" class="empty">该周期还没有计量记录</td></tr>';
      } else {
        body.innerHTML = '<tr>'
          + '<td>' + esc(report.period_start_ms ? dt(report.period_start_ms) : '—') + '</td>'
          + '<td>' + esc(report.usage_amount == null ? '—' : fmtInt(report.usage_amount)) + '</td>'
          + '<td>' + esc(report.savings_display === 'UNKNOWN_PARTIAL_COVERAGE' ? '部分未计量' : fmtInt(report.saved_amount || 0)) + '</td>'
          + '<td>' + esc(fmtInt(report.host_known_model_tool_rounds || 0)) + '</td>'
          + '<td>' + esc(fmtInt(report.unmetered_events || 0)) + '</td>'
          + '</tr>';
      }
    }
    setText('usage-message', state.usageError || (quota.period_boundary || ''));
  }

  function renderProfile() {
    var person = user();
    var name = $('profile-name');
    var avatar = $('profile-avatar');
    if (name && document.activeElement !== name) name.value = person.display_name || '';
    if (avatar && document.activeElement !== avatar) avatar.value = person.avatar || '';
    setText('profile-state', person.display_name ? '已设置昵称' : '未设置昵称');
  }

  async function saveProfile(event) {
    event.preventDefault();
    var person = user();
    var name = ($('profile-name') && $('profile-name').value ? $('profile-name').value : '').trim();
    var avatar = ($('profile-avatar') && $('profile-avatar').value ? $('profile-avatar').value : '').trim();
    var payload = {};
    if (name !== (person.display_name || '')) payload.display_name = name;
    if (avatar !== (person.avatar || '')) payload.avatar = avatar;
    var hasName = Object.prototype.hasOwnProperty.call(payload, 'display_name');
    var hasAvatar = Object.prototype.hasOwnProperty.call(payload, 'avatar');
    if (!hasName && !hasAvatar) {
      setText('profile-message', '没有需要保存的改动');
      return;
    }
    var submit = $('profile-submit');
    if (submit) submit.disabled = true;
    try {
      var result = await api('/auth/me/profile', { method: 'PATCH', csrf: true, json: payload });
      if (state.me) state.me.user = result.user;
      if (state.overview) state.overview.user = Object.assign({}, state.overview.user, result.user);
      renderAll();
      setText('profile-message', '资料已保存');
      toast('资料已保存');
    } catch (error) {
      setText('profile-message', '保存失败：' + error.message);
    } finally {
      if (submit) submit.disabled = false;
    }
  }

  function renderIdentity() {
    var account = state.overview || {};
    var orgs = Array.isArray(account.orgs) ? account.orgs : [];
    var org = currentOrg();
    var person = user();
    var email = person.email || '—';
    var hour = new Date().getHours();
    setText('greeting', hour < 6 ? '夜深了' : hour < 12 ? '早上好' : hour < 18 ? '下午好' : '晚上好');
    // 首屏大标题只放「可读的名字」，不放整串邮箱：长邮箱会把 H1 折成两行
    // （实测 pixel-1794…@example.invalid 在 1440 下占两行且断在数字中间）。
    // 完整邮箱仍在右侧账户信息卡里，title 里也保留一份供悬停查看。
    var emailNode = $('display-email');
    if (emailNode) {
      var local = String(email || '').split('@')[0];
      emailNode.textContent = local ? (local.length > 14 ? local.slice(0, 14) + '…' : local) : '—';
      emailNode.title = email;
    }
    setText('identity-status', STATUS_LABELS[person.status] || person.status || '—');
    setText('identity-org', org ? (org.name || shortId(org.org_id)) : '未加入空间');
    setText('identity-tier', org && org.tier ? (org.tier.name || org.tier.id || '—') : '—');
    setText('sidebar-name', person.display_name || email || '我的账户');
    setText('sidebar-plan', org && org.tier ? (org.tier.name || org.tier.id || '暂无套餐') : '暂无套餐');
    var avatar = $('sidebar-avatar');
    if (avatar) avatar.textContent = String(person.display_name || email || 'M').trim().charAt(0).toUpperCase();

    var wrap = $('org-picker-wrap');
    var picker = $('org-picker');
    if (wrap && picker) {
      if (orgs.length > 1) {
        wrap.hidden = false;
        picker.innerHTML = orgs.map(function (item) {
          return '<option value="' + esc(item.org_id) + '">组织 ' + esc(shortId(item.org_id)) + ' · ' + esc(ROLE_LABELS[item.role] || item.role || '成员') + '</option>';
        }).join('');
        picker.value = state.orgId;
      } else {
        wrap.hidden = true;
      }
    }

    var identityOrg = $('identity-org');
    if (identityOrg && org) identityOrg.title = org.org_id;

    // 侧栏当前分区：滚动时只更新一个 active，不改变滚动位置或数据请求。
    if (!window.__accountNavSpy) {
      var links = Array.prototype.slice.call(document.querySelectorAll('[data-account-nav]'));
      var targets = links.map(function (link) {
        return document.getElementById(link.getAttribute('data-account-nav'));
      }).filter(Boolean);
      var syncActive = function () {
        var marker = window.scrollY + 140;
        var current = targets[0] ? targets[0].id : '';
        targets.forEach(function (node) {
          var top = node.getBoundingClientRect().top + window.scrollY;
          if (top <= marker) current = node.id;
        });
        links.forEach(function (link) {
          var active = link.getAttribute('data-account-nav') === current;
          link.classList.toggle('is-active', active);
          if (active) link.setAttribute('aria-current', 'true');
          else link.removeAttribute('aria-current');
        });
      };
      window.addEventListener('scroll', syncActive, { passive: true });
      window.__accountNavSpy = true;
      syncActive();
    }
  }

  function renderKpis() {
    var org = currentOrg();
    var balance = org && org.balance ? org.balance : null;
    var available = balance ? firstNumber(balance.available_minor, balance.balance_minor) : null;
    var booked = balance ? num(balance.balance_minor) : null;
    var currency = balance && balance.currency ? balance.currency : 'CNY';
    setText('kpi-balance', available === null ? '—' : money(available, currency));
    setText('kpi-balance-note', !balance
      ? '服务端未返回余额'
      : booked !== null && available !== booked
        ? '可用 · 账面 ' + money(booked, currency)
        : '人民币可用余额');

    var quotas = org && Array.isArray(org.quota) ? org.quota : [];
    var token = null;
    for (var i = 0; i < quotas.length; i += 1) {
      if (quotas[i].unit === 'token') { token = quotas[i]; break; }
    }
    var tokenAvailable = token ? num(token.available) : null;
    if (tokenAvailable === null && token) {
      var tokenGranted = num(token.granted);
      var tokenConsumed = num(token.consumed);
      if (tokenGranted !== null && tokenConsumed !== null) tokenAvailable = Math.max(0, tokenGranted - tokenConsumed);
    }
    setText('kpi-tokens', tokenAvailable === null ? '—' : compact(tokenAvailable));
  }

  /** 网关 24h：个人中心与后台总览同源；无网关数据时整卡隐藏，不显示 0 冒充消费。 */
  function renderGateway() {
    var card = $('gateway-usage');
    if (!card) return;
    var org = currentOrg();
    var gateway = org && org.gateway ? org.gateway : null;
    if (!gateway) { card.hidden = true; return; }
    card.hidden = false;
    setText('gw-requests', compact(gateway.requests_24h || 0));
    setText('gw-tokens', compact(gateway.tokens_24h || 0));
    setText('gw-spend', money(Math.round(Number(gateway.amount_micros_24h || 0) / 10000), 'CNY'));
    setText('gw-success', gateway.success_rate_24h === null || gateway.success_rate_24h === undefined
      ? '—' : (gateway.success_rate_24h * 100).toFixed(1) + '%');
    setText('gateway-state', gateway.requests_24h ? '有调用' : '24h 无调用');
  }

  function renderRing() {
    var org = currentOrg();
    var quotas = org && Array.isArray(org.quota) ? org.quota : [];
    var quota = null;
    for (var i = 0; i < quotas.length; i += 1) {
      if (quotas[i].unit === 'token') { quota = quotas[i]; break; }
    }
    if (!quota) {
      for (var j = 0; j < quotas.length; j += 1) {
        if (quotas[j].unit === 'edg_cache') { quota = quotas[j]; break; }
      }
    }
    var progress = $('ring-progress');
    var center = $('ring-percent');

    if (!org) {
      setText('ring-title', '本期额度');
      setText('ring-note', '当前账户没有可选组织。');
      setText('quota-used', '—');
      setText('quota-available', '—');
      setText('quota-granted', '—');
      setText('quota-period', '—');
      if (center) center.textContent = '—';
      if (progress) progress.style.strokeDashoffset = String(RING_CIRCUMFERENCE);
      renderQuotaBars([]);
      return;
    }
    if (!quota) {
      setText('ring-title', '本期额度');
      setText('ring-note', '当前组织在本周期没有 token / EDG 额度记录。');
      setText('quota-used', '—');
      setText('quota-available', '—');
      setText('quota-granted', '—');
      setText('quota-period', '—');
      if (center) center.textContent = '—';
      if (progress) progress.style.strokeDashoffset = String(RING_CIRCUMFERENCE);
      renderQuotaBars([]);
      return;
    }

    var label = UNIT_LABELS[quota.unit] || quota.unit;
    var used = num(quota.consumed);
    var granted = num(quota.granted);
    var available = num(quota.available);
    if (available === null && granted !== null && used !== null) available = Math.max(0, granted - used);
    var ratio = percent(used, granted);

    setText('ring-title', label + ' 额度');
    setText('quota-used', used === null ? '—' : unitValue(used, quota.unit));
    setText('quota-available', available === null ? '—' : unitValue(available, quota.unit));
    setText('quota-granted', granted === null ? '—' : unitValue(granted, quota.unit));
    setText('quota-period', quota.period_start_ms || quota.period_end_ms
      ? '周期 ' + dateOnly(quota.period_start_ms) + ' → ' + dateOnly(quota.period_end_ms)
      : '当前周期');

    if (ratio === null) {
      if (center) center.textContent = '—';
      if (progress) progress.style.strokeDashoffset = String(RING_CIRCUMFERENCE);
      if (granted === 0) {
        setText('ring-note', used && used > 0
          ? '本期授予量为 0，但已记录消耗 ' + unitValue(used, quota.unit) + ' ' + label + '。'
          : '本期授予量为 0，暂无可计算的使用率。');
      } else {
        setText('ring-note', '服务端未返回可计算的授予量。');
      }
    } else {
      var clamped = Math.max(0, Math.min(100, ratio));
      if (center) center.innerHTML = Math.round(ratio) + '<small>%</small>';
      if (progress) progress.style.strokeDashoffset = String(RING_CIRCUMFERENCE * (1 - clamped / 100));
      if (ratio > 100) setText('ring-note', '已用超过本期授予量；剩余额度按服务端可用值显示。');
      else if (available === 0) setText('ring-note', '本期额度已用尽；周期重置后按新授予量恢复。');
      else setText('ring-note', '本期仍可用 ' + unitValue(available, quota.unit) + ' ' + label + '；用量来自账户账本。');
    }
    renderQuotaBars(quotas);
  }

  function renderQuotaBars(quotas) {
    var box = $('quota-bars');
    if (!box) return;
    if (!quotas.length) {
      box.innerHTML = '<p class="empty">本周期没有额度记录</p>';
      return;
    }
    box.innerHTML = quotas.map(function (quota) {
      var label = UNIT_LABELS[quota.unit] || quota.unit || '额度';
      var used = num(quota.consumed);
      var granted = num(quota.granted);
      var available = num(quota.available);
      if (available === null && granted !== null && used !== null) available = Math.max(0, granted - used);
      var ratio = percent(used, granted);
      var width = ratio === null ? 0 : Math.max(0, Math.min(100, ratio));
      var limits = [];
      if (quota.soft_limit !== null && quota.soft_limit !== undefined) limits.push('软限 ' + unitValue(quota.soft_limit, quota.unit));
      if (quota.hard_limit !== null && quota.hard_limit !== undefined) limits.push('硬限 ' + unitValue(quota.hard_limit, quota.unit));
      return '<div class="quota-bar">'
        + '<div class="quota-bar__head"><span>' + esc(label) + '</span><b>' + (ratio === null ? '—' : Math.round(ratio) + '%') + '</b></div>'
        + '<div class="quota-bar__track"><div class="quota-bar__fill" style="width:' + width + '%"></div></div>'
        + '<div class="quota-bar__note">' + esc((used === null ? '—' : unitValue(used, quota.unit)) + ' / ' + (granted === null ? '—' : unitValue(granted, quota.unit)) + ' · 可用 ' + (available === null ? '—' : unitValue(available, quota.unit)))
        + (limits.length ? ' · ' + esc(limits.join(' · ')) : '') + '</div>'
        + '</div>';
    }).join('');
  }

  function renderGrants() {
    var box = $('grant-list');
    if (!box) return;
    var org = currentOrg();
    var grants = org && Array.isArray(org.grants) ? org.grants : null;
    if (grants === null) {
      box.innerHTML = '<span class="chip muted">赠送记录暂不可用</span>';
      return;
    }
    if (!grants.length) {
      box.innerHTML = '<span class="chip muted">当前没有有效的试用或管理员赠送</span>';
      return;
    }
    box.innerHTML = grants.map(function (grant) {
      var source = grant.granted_by === 'system:register' ? '注册赠送' : '管理员赠送';
      var days = grant.days === null || grant.days === undefined ? '—' : fmtInt(grant.days) + ' 天';
      return '<div class="reward-item"><b>' + esc(source + ' · ' + (grant.plan_code || '—')) + '</b>'
        + '<span>' + esc(days) + ' · 到期 ' + esc(dt(grant.ends_at_ms)) + '</span></div>';
    }).join('');
  }

  function renderTier() {
    var org = currentOrg();
    var tier = org && org.tier ? org.tier : {};
    renderGrants();
    setText('tier-name', tier.name || tier.id || '—');
    setText('tier-plan', tier.plan_code || tier.id ? 'PLAN / ' + (tier.plan_code || tier.id) : '—');
    var badge = $('tier-source');
    if (badge) {
      badge.textContent = tier.id ? String(tier.id).toUpperCase() : '—';
      badge.className = 'badge' + (tier.id && tier.id !== 'free' ? ' gold' : '');
    }
    var priceMinor = num(tier.plan_price_minor);
    setText('spec-price', priceMinor === null ? '—'
      : (priceMinor === 0 ? (tier.plan_code === 'cloud_enterprise' ? '合同价 / 联系运营' : '免费')
        : money(priceMinor, 'CNY') + ' / 月'));
    var quotaTokens = num(tier.plan_token_quota);
    setText('spec-quota', quotaTokens === null ? '—'
      : (quotaTokens > 0 ? compact(quotaTokens) + ' token / ' + labelFor(tier.plan && tier.plan.quota_period, QUOTA_PERIOD_LABELS) : '自带密钥'));
    setText('spec-rpm', tier.rpm === null || tier.rpm === undefined ? '—' : fmtInt(tier.rpm) + ' 次 / 分钟');
    setText('spec-concurrency', tier.max_concurrency === null || tier.max_concurrency === undefined ? '—' : fmtInt(tier.max_concurrency) + ' 路');
    setText('spec-keys', tier.key_limit === null || tier.key_limit === undefined ? '—'
      : (Number(tier.key_limit) < 0 ? '按合同不限' : fmtInt(tier.key_limit) + ' 个'));
    setText('spec-channel', labelFor(tier.channel_scope, CHANNEL_LABELS));
    var plan = tier.plan || {};
    setText('spec-quota-period', plan.quota_period ? labelFor(plan.quota_period, QUOTA_PERIOD_LABELS) : '—');
    setText('spec-devices', plan.max_devices === null || plan.max_devices === undefined ? '—' : fmtInt(plan.max_devices) + ' 台');
    var cards = plan.monthly_reset_cards === null || plan.monthly_reset_cards === undefined
      ? null : Number(plan.monthly_reset_cards);
    var resetPeriod = plan.reset_card_period ? labelFor(plan.reset_card_period, RESET_PERIOD_LABELS) : '';
    var interval = Number(plan.reset_card_interval || 1);
    var cadence = resetPeriod && interval > 1 ? resetPeriod + '（间隔 ' + fmtInt(interval) + ' 期）' : resetPeriod;
    var cardText = cards === null ? '—' : (cards > 0
      ? (cadence ? fmtInt(cards) + ' 张 · ' + cadence : fmtInt(cards) + ' 张')
      : '不赠送');
    setText('spec-reset-cards', cardText);
    setText('spec-device-policy', plan.device_limit_policy ? labelFor(plan.device_limit_policy, DEVICE_POLICY_LABELS) : '—');
    var stars = Number(plan.monthly_stars || 0);
    var hint;
    if (plan.code === undefined) hint = '读取权益后显示本档赠送规则。';
    else if (!stars && !cards) hint = '本档未配置周期赠送；运营补发仍按实际账本入账。';
    else if (resetPeriod === '不发放') hint = '本档赠送 ' + fmtInt(stars) + ' 星辰；不含周期重置卡。';
    else hint = '本档' + (resetPeriod || '每周期') + '赠送 ' +
      fmtInt(stars) + ' 星辰 / ' + fmtInt(cards || 0) + ' 张重置卡。';
    setText('rewards-plan-hint', hint);
    var models = Array.isArray(tier.allowed_models) ? tier.allowed_models : [];
    setText('spec-models', models.length ? models.map(function (id) { return id === '*' ? '全部已发布模型' : MODEL_LABELS[id] || id; }).join(' / ') : '—');
    setText('spec-assets', labelFor(tier.asset_visibility, ASSET_LABELS));
    loadModelCatalog(tier);
  }

  function fmtPricePerMtok(micros) {
    // 微元/百万 token → 元/百万 token（×1e6 微元 = 1 元 → 除以 1e4 得元）。
    var value = Number(micros || 0) / 10000;
    return '¥' + (Math.round(value * 100) / 100);
  }

  var LOCK_SVG = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" aria-hidden="true"><rect x="3" y="11" width="18" height="11" rx="2" ry="2"/><path d="M7 11V7a5 5 0 0 1 10 0v4"/></svg>';
  var CHECK_SVG = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" aria-hidden="true"><path d="M20 6 9 17l-5-5"/></svg>';

  async function loadModelCatalog(tier) {
    var block = $('model-catalog-block');
    var host = $('model-catalog');
    var note = $('model-catalog-note');
    if (!block || !host) return;
    try {
      var response = await fetch('/api/store/catalog', {
        headers: { Accept: 'application/json' },
        credentials: 'same-origin',
      });
      if (!response.ok) throw new Error('HTTP ' + response.status);
      var data = await response.json();
      var allowed = Array.isArray(tier.allowed_models) ? tier.allowed_models : [];
      var wildcard = allowed.indexOf('*') >= 0;
      var models = (data.models || []).filter(function (m) { return m.available !== false; });
      if (!models.length) { block.hidden = true; return; }
      var isAllowed = function (m) { return wildcard || allowed.indexOf(m.id) >= 0; };
      host.innerHTML = models.map(function (m) {
        var pricing = m.pricing || {};
        return '<div class="model-row' + (isAllowed(m) ? '' : ' model-row--locked') + '">'
          + '<span class="model-row__mark" aria-hidden="true">' + (isAllowed(m) ? CHECK_SVG : LOCK_SVG) + '</span>'
          + '<span class="model-row__name">' + esc(m.display_name || m.id) + '<small>' + esc(m.id) + ' · ' + esc(m.version || '') + '</small></span>'
          + '<span class="model-row__price">' + esc(fmtPricePerMtok(pricing.input_micros_per_mtok)) + ' / ' + esc(fmtPricePerMtok(pricing.output_micros_per_mtok)) + '<small>每百万 token</small></span>'
          + '<span class="model-row__state">' + (isAllowed(m) ? '可调用' : '未授权') + '</span>'
          + '</div>';
      }).join('');
      var unlocked = models.filter(function (m) { return isAllowed(m); }).length;
      if (note) {
        note.textContent = wildcard
          ? '当前档位已放行全部已发布模型（' + models.length + ' 个）。'
          : '当前档位可调用 ' + unlocked + ' / ' + models.length + ' 个已发布模型；未授权模型调用会被网关拒绝。';
      }
      block.hidden = false;
    } catch (error) {
      block.hidden = false;
      host.innerHTML = '';
      if (note) note.textContent = '模型目录未加载：' + error.message;
    }
  }

  function statusPill(status) {
    var value = String(status || '').toLowerCase();
    var cls = ['paid', 'pending', 'created', 'failed', 'refunded', 'cancelled', 'anomaly'].indexOf(value) >= 0 ? value : '';
    return '<span class="status ' + cls + '">' + esc(ORDER_LABELS[value] || status || '—') + '</span>';
  }

  function renderOrders() {
    var org = currentOrg();
    var orders = org && Array.isArray(org.orders) ? org.orders : [];
    var body = $('order-rows');
    if (!body) return;
    setText('kpi-orders', fmtInt(orders.length));
    setText('order-count', orders.length + ' 笔');
    if (!orders.length) {
      body.innerHTML = '<tr><td colspan="5" class="empty">当前组织还没有订单记录</td></tr>';
      return;
    }
    body.innerHTML = orders.map(function (order) {
      var payable = order.payable_minor !== null && order.payable_minor !== undefined ? order.payable_minor : order.amount_minor;
      var applied = num(order.balance_applied_minor);
      var amount = '<b>' + esc(money(payable, 'CNY')) + '</b>';
      if (applied && applied > 0) amount += '<br><span class="status created" style="margin-top:3px">余额抵扣 ' + esc(money(applied, 'CNY')) + '</span>';
      return '<tr>'
        + '<td class="mono" title="' + esc(dt(order.created_at_ms)) + '">' + esc(dt(order.created_at_ms)) + '</td>'
        + '<td><b>' + esc(order.plan_code || '—') + '</b></td>'
        + '<td>' + amount + '</td>'
        + '<td>' + statusPill(order.status) + '</td>'
        + '<td>' + esc(PROVIDER_LABELS[order.provider] || order.provider || '—') + '</td>'
        + '</tr>';
    }).join('');
  }

  function activeSessions() {
    var sessions = state.overview && Array.isArray(state.overview.sessions) ? state.overview.sessions : [];
    var now = Date.now();
    return sessions.filter(function (session) {
      return !session.revoked_at_ms && num(session.refresh_expires_at_ms) > now;
    });
  }

  function renderSessions() {
    var sessions = activeSessions();
    var list = $('session-list');
    if (!list) return;
    setText('kpi-devices', fmtInt(sessions.length));
    setText('session-count', sessions.length + ' 台');
    if (!sessions.length) {
      list.innerHTML = '<p class="empty">没有可用的登录设备</p>';
      var emptyRow = $('session-toggle-row');
      if (emptyRow) emptyRow.hidden = true;
      return;
    }
    var currentId = state.me && state.me.session_id ? state.me.session_id : '';
    var sorted = sessions.slice().sort(function (a, b) {
      if (a.id === currentId) return -1;
      if (b.id === currentId) return 1;
      return (num(b.last_seen_at_ms) || 0) - (num(a.last_seen_at_ms) || 0);
    });
    var limit = 4;
    var visible = state.showAllSessions ? sorted : sorted.slice(0, limit);
    var row = $('session-toggle-row');
    var toggle = $('session-toggle');
    var toggleLabel = $('session-toggle-label');
    if (row) row.hidden = sorted.length <= limit;
    if (toggleLabel) toggleLabel.textContent = '显示全部设备（共 ' + sorted.length + ' 台）';
    if (toggle) toggle.setAttribute('aria-checked', state.showAllSessions ? 'true' : 'false');
    list.innerHTML = visible.map(function (session) {
      var current = session.id === currentId;
      return '<div class="session-row">'
        + '<div class="session-main">'
        + '<div class="session-name">' + esc(session.device_name || '未命名设备')
        + (current ? '<span class="session-current">当前设备</span>' : '')
        + '</div>'
        + '<div class="session-meta">' + esc(session.client_ip || '来源未知') + ' · 最近活动 ' + esc(relative(session.last_seen_at_ms)) + '<br>创建 ' + esc(dt(session.created_at_ms)) + '</div>'
        + '</div>'
        + (current ? '' : '<button class="session-revoke" type="button" data-revoke="' + esc(session.id) + '">吊销</button>')
        + '</div>';
    }).join('');
    $$('[data-revoke]', list).forEach(function (button) {
      button.addEventListener('click', function () { revokeSession(button.dataset.revoke, button); });
    });
  }

  function renderMeta() {
    var org = currentOrg();
    var person = user();
    setText('meta-email', person.email || '—');
    setText('meta-user-id', person.id || '—');
    setText('meta-created', dt(person.created_at_ms));
    var verified = $('meta-verified');
    var sendButton = $('send-verification');
    var note = $('verification-note');
    if (verified) {
      if (person.email_verified_at_ms) {
        verified.textContent = '已验证 · ' + dt(person.email_verified_at_ms);
        verified.className = 'verified';
      } else {
        verified.textContent = '未验证';
        verified.className = 'unverified';
      }
    }
    if (sendButton) {
      sendButton.hidden = Boolean(person.email_verified_at_ms);
      sendButton.disabled = false;
      sendButton.textContent = '发送验证邮件';
    }
    if (note && person.email_verified_at_ms) {
      note.hidden = true;
      note.textContent = '';
    }
    setText('meta-role', org ? (ROLE_LABELS[org.role] || org.role || '—') : '—');
  }

  async function sendVerification(button) {
    if (!button) return;
    var label = button.textContent;
    button.disabled = true;
    button.textContent = '发送中…';
    var note = $('verification-note');
    try {
      await ensureCsrf();
      var result = await api('/auth/send-verification', { method: 'POST', csrf: true });
      if (result && result.already_verified) {
        toast('邮箱已经验证');
        await refreshOverview({ silent: true });
        return;
      }
      var delivery = (result && result.delivery) || {};
      var sandbox = delivery.mode === 'sandbox' || Boolean(delivery.debug_url);
      if (note) {
        note.hidden = false;
        if (sandbox) {
          // 沙箱调试链接里带一次性令牌：渲染到页面会进浏览器历史、截图与转发，
          // 等于把验证/重置令牌公开。只提示未真实发信，不给链接。
          note.textContent = '邮件发送未启用（沙箱模式），请联系管理员完成邮箱验证。';
        } else {
          note.textContent = '验证邮件已发送到 ' + (user().email || '账户邮箱') + '，请查收。';
        }
      }
      toast(sandbox ? '邮件发送未启用（沙箱模式）' : '验证邮件已发送');
    } catch (error) {
      if (note) {
        note.hidden = false;
        note.textContent = '发送失败：' + error.message;
      }
      toast('发送失败：' + error.message);
    } finally {
      button.disabled = false;
      button.textContent = label;
    }
  }

  function renderFeatures() {
    var box = $('feature-chips');
    if (!box) return;
    if (state.featuresError) {
      box.innerHTML = '<span class="chip muted">能力读取失败：' + esc(state.featuresError) + '</span>';
      return;
    }
    if (state.features === null) {
      box.innerHTML = '<span class="chip muted">读取中</span>';
      return;
    }
    var enabled = state.features.filter(function (feature) { return feature && feature.enabled; });
    if (!enabled.length) {
      box.innerHTML = '<span class="chip muted">当前档位没有显式开启的能力</span>';
      return;
    }
    var sourceLabels = { plan: '计划', trial: '试用', order: '订单', admin: '人工授予' };
    var visible = enabled.slice(0, 10);
    box.innerHTML = visible.map(function (feature) {
      var sources = Array.isArray(feature.sources) ? feature.sources : [];
      var labels = sources.map(function (item) { return sourceLabels[item.source] || item.source; });
      var trial = sources.filter(function (item) { return item.source === 'trial' && item.enabled; })[0];
      var trialOnly = sources.length > 0 && sources.every(function (item) { return item.source === 'trial'; });
      var detail = (feature.category || '') + (labels.length ? ' · 来源：' + labels.join(' / ') : '')
        + (feature.explicit ? ' · 显式授予' : '')
        + (trial && trial.ends_at_ms ? ' · 试用至 ' + dt(trial.ends_at_ms) : '');
      return '<span class="chip sage" title="' + esc(detail) + '">' + esc(feature.name || feature.feature_key)
        + (trialOnly ? '（试用）' : '') + '</span>';
    }).join('') + (enabled.length > visible.length ? '<span class="chip muted">+' + (enabled.length - visible.length) + '</span>' : '');
  }

  function renderBanner() {
    var messages = [];
    if (state.overviewError) messages.push('部分数据未加载：' + state.overviewError);
    if (state.featuresError) messages.push('生效能力未加载：' + state.featuresError);
    var person = user();
    if (person.id && !person.email_verified_at_ms) messages.push('邮箱尚未验证；在“账户信息”里点“发送验证邮件”完成验证。');
    if (state.overview && Array.isArray(state.overview.orgs) && !state.overview.orgs.length) messages.push('当前账户尚未加入任何组织，暂时没有档位与额度可显示。');
    var banner = $('account-banner');
    if (!banner) return;
    banner.hidden = messages.length === 0;
    banner.textContent = messages.join(' ');
  }

  /* ----------------------------------------------------------------- actions */
  async function revokeSession(id, button) {
    if (!id) return;
    if (!window.confirm('吊销这个设备的会话？该设备将需要重新登录。')) return;
    if (button) button.disabled = true;
    try {
      await ensureCsrf();
      await api('/auth/sessions/' + encodeURIComponent(id), { method: 'DELETE', csrf: true, noRefresh: true });
      toast('设备会话已吊销');
      state.me = await api('/auth/me', { noRefresh: true });
      await refreshOverview({ silent: true });
    } catch (error) {
      toast('吊销失败：' + error.message);
      if (error.status === 401) {
        resetState();
        showAuth();
      }
    } finally {
      if (button) button.disabled = false;
    }
  }

  async function logout() {
    var button = $('logout');
    if (button) button.disabled = true;
    try {
      await ensureCsrf();
      await api('/auth/logout', { method: 'POST', csrf: true, noRefresh: true });
      resetState();
      showAuth();
      setAuthError('');
      toast('已退出登录');
      window.scrollTo(0, 0);
    } catch (error) {
      if (error.status === 401 || error.status === 403) {
        resetState();
        showAuth();
        setAuthError('会话已结束');
      } else {
        toast('退出失败：' + error.message);
      }
    } finally {
      if (button) button.disabled = false;
    }
  }

  function deviceLabel() {
    var ua = navigator.userAgent || '';
    var browser = /Edg\//.test(ua) ? 'Edge' : /Chrome\//.test(ua) ? 'Chrome' : /Firefox\//.test(ua) ? 'Firefox' : /Safari\//.test(ua) ? 'Safari' : '浏览器';
    var os = /Windows/.test(ua) ? 'Windows' : /Mac OS X/.test(ua) ? 'macOS' : /Android/.test(ua) ? 'Android' : /iPhone|iPad/.test(ua) ? 'iOS' : /Linux/.test(ua) ? 'Linux' : '未知系统';
    return browser + ' · ' + os;
  }

  async function loadRegisterAgreements() {
    var listed = await fetch('/api/eco/agreements?context=register', {
      headers: { accept: 'application/json' }
    });
    if (!listed.ok) throw new Error('协议条款读取失败，请稍后重试');
    var body = await listed.json();
    var items = (body && body.items) || [];
    if (!items.length) throw new Error('协议种子缺失，暂不能创建账户');
    return items.map(function (item) { return { code: item.code, version: item.version }; });
  }

  function safeNext() {
    var value = new URLSearchParams(window.location.search).get('next') || '';
    if (!value) return '';
    try {
      var target = new URL(value, window.location.origin);
      // 只接受同源站内路径，阻止 //evil.example 与绝对 URL 开放重定向。
      if (target.origin !== window.location.origin) return '';
      if (target.pathname.indexOf('/account') === 0) return '';
      return target.pathname + target.search + target.hash;
    } catch (_) { return ''; }
  }

  function syncRegisterKind() {
    var form = $('register-form');
    if (!form) return;
    var selected = form.querySelector('input[name="kind"]:checked');
    var organization = !!selected && selected.value === 'organization';
    var orgField = $('register-org-field');
    if (orgField) {
      orgField.hidden = !organization;
      var input = orgField.querySelector('input');
      if (input) {
        input.required = organization;
        // 个人账户不得出现组织输入框：不只是隐藏，而是整段移出表单提交。
        // disabled 的控件不会进 FormData，值同时清空，切回组织类型时不会带出残留。
        input.disabled = !organization;
        if (!organization) input.value = '';
      }
    }
  }

  async function submitAuth(form, mode) {
    if (!form || state.busy) return;
    var data = new FormData(form);
    var email = String(data.get('email') || '').trim();
    var password = String(data.get('password') || '');
    var kind = data.get('kind') === 'organization' ? 'organization' : 'personal';
    // 个人账户不带组织字段：即使控件被脚本意外启用，也不把 org_name 送进请求体。
    var orgName = kind === 'organization' ? String(data.get('org_name') || '').trim() : '';
    var displayName = String(data.get('display_name') || '').trim();
    setAuthError('');
    if (!email || !password) { setAuthError('请填写邮箱与口令'); return; }
    if (mode === 'register' && kind === 'organization' && !orgName) { setAuthError('请填写组织名称'); return; }
    if (mode === 'register' && password.length < 12) { setAuthError('口令至少 12 位'); return; }
    if (mode === 'register' && !data.get('agreements_accepted')) {
      setAuthError('请先阅读并同意账户与隐私协议，再创建账户');
      return;
    }

    state.busy = true;
    setFormBusy(form, true);
    try {
      var agreements = mode === 'register' ? await loadRegisterAgreements() : [];
      var registerBody = {
        email: email, password: password, kind: kind,
        display_name: displayName, device_name: deviceLabel(),
        agreements: agreements
      };
      // 组织账户才带 org_name；个人账户的请求体里根本不出现这个键。
      if (kind === 'organization') registerBody.org_name = orgName;
      var payload = mode === 'register'
        ? await api('/auth/register', { method: 'POST', noRefresh: true, json: registerBody })
        : await api('/auth/login', {
            method: 'POST',
            noRefresh: true,
            json: { email: email, password: password, device_name: deviceLabel() }
          });
      state.csrf = payload && payload.csrf_token ? payload.csrf_token : '';
      await afterAuth();
      setAuthError('');
      var next = safeNext();
      if (next) {
        window.location.assign(next);
        return;
      }
    } catch (error) {
      setAuthError(error.message + (error.code ? '（' + error.code + '）' : ''));
    } finally {
      state.busy = false;
      setFormBusy(form, false);
      // setFormBusy 会重新启用全部控件；组织字段的可用性只由账户类型决定。
      if (mode === 'register') syncRegisterKind();
    }
  }

  async function sendForgot(event) {
    event.preventDefault();
    var form = $('forgot-form');
    if (!form) return;
    var email = (form.elements.email.value || '').trim();
    if (!email) { setText('forgot-message', '请填写账户邮箱'); return; }
    setFormBusy(form, true);
    try {
      var result = await api('/auth/password/forgot', { method: 'POST', noRefresh: true, json: { email: email } });
      var delivery = result && result.delivery ? result.delivery : {};
      var sandbox = delivery.mode === 'sandbox' || Boolean(delivery.debug_url);
      if (sandbox) {
        // 同发送验证：不把沙箱调试链接（含一次性令牌）打印或预填到页面。
        setText('forgot-message', '邮件发送未启用（沙箱模式），请联系管理员重置口令。');
        setText('forgot-delivery', '');
      } else {
        setText('forgot-message', '已受理；如果邮箱已注册，会收到重置链接。');
        setText('forgot-delivery', delivery.warning || '');
      }
    } catch (error) {
      setText('forgot-message', '发送失败：' + error.message);
    } finally {
      setFormBusy(form, false);
    }
  }

  async function sendReset(event) {
    event.preventDefault();
    var form = $('reset-form');
    if (!form) return;
    var token = (form.elements.token.value || '').trim();
    var password = form.elements.password.value || '';
    if (!token) { setText('reset-message', '请填写重置令牌'); return; }
    if (password.length < 12) { setText('reset-message', '新口令至少 12 位'); return; }
    setFormBusy(form, true);
    try {
      await api('/auth/password/reset', {
        method: 'POST', noRefresh: true, json: { token: token, password: password }
      });
      form.reset();
      setAuthView('login');
      setAuthError('口令已重置，请用新口令登录。');
      toast('口令已重置');
    } catch (error) {
      setText('reset-message', '重置失败：' + error.message);
    } finally {
      setFormBusy(form, false);
    }
  }

  async function boot() {
    // 邮件里的调试链接可以落到本页：先消费一次性 token，再加载账户。
    var verificationToken = new URLSearchParams(window.location.search).get('verify');
    if (verificationToken) {
      try {
        await api('/auth/verify-email', { method: 'POST', json: { token: verificationToken } });
        toast('邮箱已验证');
      } catch (error) {
        toast('邮箱验证失败：' + error.message);
      }
      var clean = window.location.pathname + window.location.hash;
      window.history.replaceState(null, '', clean);
    }

    // 官网「注册」深链：boot 会重置页签，这里必须与 init 用同一判据，
    // 否则 /account/?mode=register 会被随后的 setAuthTab('login') 覆盖。
    var initialMode = new URLSearchParams(window.location.search).get('mode');
    if (initialMode === 'reset') {
      // 邮件重置链接 302 落地：直接进重置视图并预填 token。
      setAuthView('reset');
      var resetTokenInput = document.querySelector('#reset-form input[name="token"]');
      if (resetTokenInput) resetTokenInput.value = new URLSearchParams(window.location.search).get('token') || '';
    } else {
      setAuthTab(initialMode === 'register' ? 'register' : 'login');
    }

    // 公开会话探测：匿名态是 200 + authenticated:false，不再打开页面就吃 /auth/refresh 的 401。
    var session;
    try {
      session = await api('/auth/session', { noRefresh: true });
    } catch (error) {
      showAuth();
      if (error.status && error.status !== 401) setAuthError('账户初始化失败：' + error.message);
      return;
    }
    if (!session || !session.authenticated) {
      showAuth();
      return;
    }

    try {
      await afterAuth();
    } catch (error) {
      showAuth();
      if (error.status && error.status !== 401) setAuthError('账户初始化失败：' + error.message);
    }
  }

  /* -------------------------------------------------------------------- init */
  function initRingTicks() {
    var group = $('ring-ticks');
    if (!group) return;
    var namespace = 'http://www.w3.org/2000/svg';
    for (var i = 0; i < 60; i += 1) {
      var angle = (i / 60) * Math.PI * 2 - Math.PI / 2;
      var major = i % 5 === 0;
      var outer = 116;
      var inner = major ? 109 : 112;
      var line = document.createElementNS(namespace, 'line');
      line.setAttribute('x1', String(130 + Math.cos(angle) * inner));
      line.setAttribute('y1', String(130 + Math.sin(angle) * inner));
      line.setAttribute('x2', String(130 + Math.cos(angle) * outer));
      line.setAttribute('y2', String(130 + Math.sin(angle) * outer));
      if (major) line.setAttribute('stroke-opacity', '0.7');
      group.appendChild(line);
    }
  }

  function syncUsageUnitRadios() {
    var select = $('usage-unit');
    if (!select) return;
    $$('input[name="usage-unit-choice"]').forEach(function (radio) {
      radio.checked = radio.value === select.value;
    });
  }

  // 侧栏分组折叠：按钮只控制本组条目的显隐，不改条目顺序，也不影响锚点跳转。
  function initSideNavGroups() {
    $$('.side-nav__label').forEach(function (button) {
      var panelId = button.getAttribute('aria-controls');
      var panel = panelId ? $(panelId) : null;
      if (!panel) return;
      button.addEventListener('click', function () {
        var expanded = button.getAttribute('aria-expanded') !== 'false';
        button.setAttribute('aria-expanded', expanded ? 'false' : 'true');
        panel.hidden = expanded;
      });
    });
  }

  // 窄屏抽屉：打开时焦点进入抽屉，Esc / 点遮罩 / 点条目后收起；宽屏自动复位。
  function initSideNavDrawer() {
    var sidebar = $('account-sidebar');
    var toggle = $('side-nav-toggle');
    var close = $('side-nav-close');
    var backdrop = $('side-nav-backdrop');
    if (!sidebar || !toggle) return;
    var isOpen = function () { return document.body.classList.contains('is-nav-open'); };
    var open = function () {
      document.body.classList.add('is-nav-open');
      toggle.setAttribute('aria-expanded', 'true');
      if (backdrop) backdrop.hidden = false;
      if (close) close.focus();
    };
    var shut = function (restoreFocus) {
      if (!isOpen()) return;
      document.body.classList.remove('is-nav-open');
      toggle.setAttribute('aria-expanded', 'false');
      if (backdrop) backdrop.hidden = true;
      if (restoreFocus) toggle.focus();
    };
    toggle.addEventListener('click', function () { if (isOpen()) shut(true); else open(); });
    if (close) close.addEventListener('click', function () { shut(true); });
    if (backdrop) backdrop.addEventListener('click', function () { shut(true); });
    document.addEventListener('keydown', function (event) {
      if (event.key === 'Escape') shut(true);
    });
    $$('[data-account-nav]', sidebar).forEach(function (link) {
      link.addEventListener('click', function () { shut(false); });
    });
    // 与 account.css 的窄屏断点同源；宽于该值即视为桌面布局，抽屉自动收起。
    const NAV_DRAWER_DESKTOP_MIN_WIDTH = 860;
    window.addEventListener('resize', function () {
      if (window.innerWidth > NAV_DRAWER_DESKTOP_MIN_WIDTH) shut(false);
    });
  }

  function init() {
    initTheme();
    initRingTicks();
    initSideNavGroups();
    initSideNavDrawer();

    $$('[data-auth-tab]').forEach(function (button) {
      button.addEventListener('click', function () { setAuthTab(button.dataset.authTab); });
    });
    // 官网页头「登录 / 注册」直接落到对应页签：/account/?mode=register
    var mode = new URLSearchParams(window.location.search).get('mode');
    if (mode === 'register' || mode === 'login') setAuthTab(mode);
    var loginForm = $('login-form');
    var registerForm = $('register-form');
    if (loginForm) loginForm.addEventListener('submit', function (event) { event.preventDefault(); submitAuth(loginForm, 'login'); });
    if (registerForm) registerForm.addEventListener('submit', function (event) { event.preventDefault(); submitAuth(registerForm, 'register'); });
    if (registerForm) {
      registerForm.querySelectorAll('input[name="kind"]').forEach(function (radio) {
        radio.addEventListener('change', syncRegisterKind);
      });
      syncRegisterKind();
    }

    var logoutButton = $('logout');
    if (logoutButton) logoutButton.addEventListener('click', logout);
    var sendVerificationButton = $('send-verification');
    if (sendVerificationButton) sendVerificationButton.addEventListener('click', function () { sendVerification(sendVerificationButton); });

    var mcpRefresh = $('mcp-refresh-keys');
    if (mcpRefresh) mcpRefresh.addEventListener('click', function () { loadMcpKeys(); });
    var mcpCopy = $('mcp-copy-secret');
    if (mcpCopy) mcpCopy.addEventListener('click', function () { void copyMcpSecret(); });

    var refreshButton = $('refresh');
    if (refreshButton) {
      refreshButton.addEventListener('click', async function () {
        refreshButton.disabled = true;
        try {
          var ok = await refreshOverview({ silent: false });
          if (ok) toast('账户已刷新');
        } finally {
          refreshButton.disabled = false;
        }
      });
    }

    var sessionToggle = $('session-toggle');
    if (sessionToggle) {
      sessionToggle.addEventListener('click', function () {
        state.showAllSessions = !state.showAllSessions;
        sessionToggle.setAttribute('aria-checked', state.showAllSessions ? 'true' : 'false');
        renderSessions();
      });
    }

    var deviceForm = $('device-approve-form');
    if (deviceForm) deviceForm.addEventListener('submit', approveDevice);
    var redeemForm = $('redeem-form');
    if (redeemForm) redeemForm.addEventListener('submit', redeemCard);
    var useCardButton = $('use-reset-card');
    if (useCardButton) useCardButton.addEventListener('click', useResetCard);
    var deviceList = $('desktop-device-list');
    if (deviceList) {
      deviceList.addEventListener('click', async function (event) {
        var button = event.target && event.target.closest ? event.target.closest('[data-desktop-revoke]') : null;
        if (!button) return;
        var id = button.getAttribute('data-desktop-revoke');
        if (!id) return;
        button.disabled = true;
        try {
          await api('/desktop/devices/' + encodeURIComponent(id), { method: 'DELETE', csrf: true, noRefresh: true });
          toast('桌面设备已吊销');
          await loadDesktopDevices();
        } catch (error) {
          setDeviceMessage('吊销失败：' + error.message, true);
          button.disabled = false;
        }
      });
    }
    var deviceQuery = new URLSearchParams(window.location.search).get('device');
    if (deviceQuery) {
      var input = $('device-code-input');
      if (input) { input.value = deviceQuery.toUpperCase(); input.focus(); }
      setDeviceMessage('已从桌面端带入设备码，登录后确认授权。');
    }

    var picker = $('org-picker');
    if (picker) {
      picker.addEventListener('change', async function () {
        state.orgId = picker.value;
        state.features = null;
        state.featuresError = '';
        renderAll();
        await loadFeatures();
        await loadRewards();
        await loadOrgExtras();
        window.scrollTo({ top: 0, behavior: 'smooth' });
      });
    }

    var checkinButton = $('checkin-button');
    if (checkinButton) checkinButton.addEventListener('click', submitCheckin);
    var rechargeForm = $('recharge-form');
    if (rechargeForm) rechargeForm.addEventListener('submit', submitRecharge);
    var ecoTopupForm = $('eco-topup-form');
    if (ecoTopupForm) ecoTopupForm.addEventListener('submit', submitEcoTopup);
    var ticketLookup = $('eco-ticket-lookup');
    if (ticketLookup) ticketLookup.addEventListener('submit', submitTicketLookup);
    var referralCopy = $('referral-copy');
    if (referralCopy) referralCopy.addEventListener('click', copyReferral);
    var usageUnit = $('usage-unit');
    if (usageUnit) {
      usageUnit.value = state.usageUnit;
      usageUnit.addEventListener('change', async function () {
        state.usageUnit = usageUnit.value === 'edg_cache' ? 'edg_cache' : 'token';
        syncUsageUnitRadios();
        await loadUsage();
      });
      syncUsageUnitRadios();
    }
    // 分段控件只是同一份状态的另一种呈现：选中项回写到 #usage-unit，再走它原有的 change 链路。
    $$('input[name="usage-unit-choice"]').forEach(function (radio) {
      radio.addEventListener('change', function () {
        if (!radio.checked || !usageUnit) return;
        if (usageUnit.value === radio.value) return;
        usageUnit.value = radio.value;
        usageUnit.dispatchEvent(new Event('change', { bubbles: true }));
      });
    });
    var usageRefresh = $('usage-refresh');
    if (usageRefresh) {
      usageRefresh.addEventListener('click', async function () {
        usageRefresh.disabled = true;
        try { await loadUsage(); } finally { usageRefresh.disabled = false; }
      });
    }
    var profileForm = $('profile-form');
    if (profileForm) profileForm.addEventListener('submit', saveProfile);

    var forgotOpen = $('forgot-open');
    if (forgotOpen) forgotOpen.addEventListener('click', function () { setAuthView('forgot'); });
    var forgotForm = $('forgot-form');
    if (forgotForm) forgotForm.addEventListener('submit', sendForgot);
    var forgotBack = $('forgot-back');
    if (forgotBack) forgotBack.addEventListener('click', function () { setAuthView('login'); });
    var resetForm = $('reset-form');
    if (resetForm) resetForm.addEventListener('submit', sendReset);
    var resetBack = $('reset-back');
    if (resetBack) resetBack.addEventListener('click', function () { setAuthView('login'); });

    boot();
  }

  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', init);
  else init();
})();
