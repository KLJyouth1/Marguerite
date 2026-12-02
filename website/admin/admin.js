/* Marguerite 官网 · 运营后台共享脚本（admin/admin.js）
 *
 * 只做三件纯前端的事，不写业务逻辑、不写假数据、不调任何写接口：
 *   1. 登录态探针：同源 GET /api/v1/auth/session（只读），按诚实口径
 *      写横幅。注意该接口对匿名永远返回 200 + {authenticated:false}
 *      （见 server/app/multitenant/api.py session_snapshot），不抛 401，
 *      所以守卫按响应里的 authenticated 字段判定，不靠 401 分支
 *      （2026-11-30 闭环审计 D-03：旧的“只有 401 才隐藏数据区”不可达）。
 *      401 分支保留作兜底（代理或将来服务端改口径时仍生效）。
 *      角色从 memberships 的 role 推导，缺失时明示，不编角色。
 *      探针只决定横幅与登录引导的显隐；所有数据卡片、列表、按钮的
 *      “未接通”状态写死在 HTML 里，不由探针结果改变。
 *   2. 全局搜索：只搜页面名与分区名直达（纯前端）；对象搜索未接通。
 *   3. 快捷区：最近访问与已固定页面只存本机 localStorage，不上传。
 * 登录页的登录 / 注册 tab 切换也在此文件里；登录页表单提交走
 * wireLoginForms：凭据以 JSON POST 到 /api/v1/auth/login（登录）与
 * /api/v1/auth/register（注册），成功后进后台总览，失败当场明示，
 * 密码绝不进 URL（2026-11-30 闭环审计 E-W-01/D-04）。
 */
(function () {
  'use strict';

  var SESSION_URL = '/api/v1/auth/session';
  var RECENT_KEY = 'marguerite.admin.recent.v1';
  var PINNED_KEY = 'marguerite.admin.pinned.v1';
  var MAX_RECENT = 5;

  var PAGES = [
    { href: 'index.html', name: '总览', section: '总览雷达' },
    { href: 'users.html', name: '用户', section: '用户管理' },
    { href: 'review-skills.html', name: 'Skill 上架审核', section: '审核' },
    { href: 'review-demos.html', name: 'Demo 广场内容审核', section: '审核' },
    { href: 'orders.html', name: '订单', section: '订单与财务' },
    { href: 'finance.html', name: '财务总览', section: '订单与财务' },
    { href: 'analytics.html', name: '数据看板', section: '数据' },
    { href: 'audit.html', name: '审计日志', section: '审计日志' },
    { href: 'flags.html', name: '功能开关', section: '开关与公告' },
    { href: 'announcements.html', name: '公告发布', section: '开关与公告' },
    { href: 'user-detail.html', name: '用户详情', section: '用户管理' },
    { href: 'settings.html', name: '后台设置', section: '设置' },
    { href: 'guardian.html', name: '超级智能监管守护大管家', section: '大管家' },
    { href: 'login.html', name: '管理员登录', section: '登录' }
  ];

  function $(selector) {
    return document.querySelector(selector);
  }

  function text(value) {
    if (value === null || value === undefined || value === '') return '接口未返回该字段';
    return String(value);
  }

  function readList(key) {
    try {
      var raw = window.localStorage.getItem(key);
      var list = raw ? JSON.parse(raw) : [];
      return Array.isArray(list) ? list : [];
    } catch (e) {
      return [];
    }
  }

  function writeList(key, list) {
    try {
      window.localStorage.setItem(key, JSON.stringify(list));
    } catch (e) {
      /* 本机存储不可用时快捷区只显示“暂无记录”，不报错、不重试。 */
    }
  }

  function currentHref() {
    var path = window.location.pathname || '';
    var file = path.split('/').pop() || 'index.html';
    return file.split('?')[0].split('#')[0] || 'index.html';
  }

  function pageName(href) {
    for (var i = 0; i < PAGES.length; i += 1) {
      if (PAGES[i].href === href) return PAGES[i].name;
    }
    return href;
  }

  /* 最近访问：只记页面名，不记任何用户数据；已固定页面同理。 */
  function recordRecent() {
    var href = currentHref();
    if (href === 'login.html') return;
    var recent = readList(RECENT_KEY).filter(function (h) { return h !== href; });
    recent.unshift(href);
    writeList(RECENT_KEY, recent.slice(0, MAX_RECENT));
  }

  function renderShortcuts() {
    var recentHost = $('[data-admin-recent]');
    if (recentHost) {
      var recent = readList(RECENT_KEY);
      if (recent.length === 0) {
        recentHost.innerHTML = '<p class="admin-note">暂无最近访问记录。</p>';
      } else {
        var html = '<ul class="admin-todos">';
        recent.forEach(function (href) {
          html += '<li><a href="' + href + '">' + pageName(href) + '</a></li>';
        });
        recentHost.innerHTML = html + '</ul>';
      }
    }
    var pinnedHost = $('[data-admin-pinned]');
    if (pinnedHost) {
      var pinned = readList(PINNED_KEY);
      if (pinned.length === 0) {
        pinnedHost.innerHTML = '<p class="admin-note">暂无已固定页面。</p>';
      } else {
        var phtml = '<ul class="admin-todos">';
        pinned.forEach(function (href) {
          phtml += '<li><a href="' + href + '">' + pageName(href) + '</a></li>';
        });
        pinnedHost.innerHTML = phtml + '</ul>';
      }
    }
    var pinBtn = $('[data-admin-pin]');
    if (pinBtn) {
      var href = currentHref();
      var pinned = readList(PINNED_KEY);
      pinBtn.textContent = pinned.indexOf(href) !== -1 ? '取消固定本页' : '固定本页到快捷区';
      pinBtn.addEventListener('click', function () {
        var list = readList(PINNED_KEY);
        var at = list.indexOf(href);
        if (at === -1) { list.push(href); } else { list.splice(at, 1); }
        writeList(PINNED_KEY, list);
        renderShortcuts();
      });
    }
  }

  /* 全局搜索：只搜页面名与分区名直达；对象搜索未接通。 */
  function wireSearch() {
    var input = $('[data-admin-search]');
    var host = $('[data-admin-search-results]');
    if (!input || !host) return;
    input.addEventListener('input', function () {
      var q = input.value.trim();
      if (!q) { host.innerHTML = ''; return; }
      var hits = PAGES.filter(function (p) {
        return p.name.indexOf(q) !== -1 || p.section.indexOf(q) !== -1;
      });
      if (hits.length === 0) {
        host.innerHTML = '<p class="admin-note">未找到该页面（仅支持页面名直达；对象搜索未接通）。</p>';
        return;
      }
      var html = '<ul class="admin-todos">';
      hits.forEach(function (p) {
        html += '<li><a href="' + p.href + '">' + p.name + '</a> <span class="admin-note">' + p.section + '</span></li>';
      });
      host.innerHTML = html + '</ul>';
    });
  }

  /* 登录页 tab 切换：只切显隐，不校验、不提交、不做假登录成功。 */
  function wireLoginTabs() {
    var tabs = document.querySelectorAll('[data-admin-tab]');
    if (!tabs.length) return;
    tabs.forEach(function (tab) {
      tab.addEventListener('click', function () {
        var mode = tab.getAttribute('data-admin-tab');
        tabs.forEach(function (t) {
          t.setAttribute('aria-selected', t === tab ? 'true' : 'false');
        });
        document.querySelectorAll('[data-admin-panel]').forEach(function (panel) {
          panel.hidden = panel.getAttribute('data-admin-panel') !== mode;
        });
      });
    });
  }

  /* 登录页表单提交：真实登录（JSON POST），只在 login.html 上接线。
   * 成功后进后台总览 index.html；失败当场写横幅，不导航、不伪造。 */
  function authErrorText(r, body) {
    if (body && typeof body === 'object') {
      var d = body.detail;
      if (d && typeof d === 'object') return (d.message || d.code || '') + (d.code ? '（' + d.code + '）' : '');
      if (typeof d === 'string' && d) return d;
      if (body.message) return body.message;
      if (body.code) return String(body.code);
    }
    return '接口返回 HTTP ' + (r && r.status ? r.status : '错误');
  }
  function wireLoginForms() {
    var loginForm = document.getElementById('panel-login');
    var registerForm = document.getElementById('panel-register');
    if (!loginForm && !registerForm) return;
    if (typeof fetch !== 'function') return;
    function submit(mode, form, url, body) {
      var btn = form.querySelector('button[type="submit"]');
      if (btn) btn.disabled = true;
      setAuth('loading', mode === 'login' ? '正在登录…' : '正在注册…');
      fetch(url, {
        method: 'POST', credentials: 'same-origin',
        headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
        body: JSON.stringify(body)
      }).then(function (r) {
        if (!r.ok) {
          return r.json().catch(function () { return null; }).then(function (parsed) {
            throw new Error(authErrorText(r, parsed));
          });
        }
        return r.json().catch(function () { return {}; });
      }).then(function () {
        setAuth('ok', '登录成功，正在进入后台总览…');
        window.location.href = 'index.html';
      }).catch(function (err) {
        if (err && err.message && err.message.indexOf('Failed to fetch') !== -1) {
          setAuth('error', '登录接口未接通：后端不可达（未部署或网络不可达），凭据未发送、未保存。');
        } else {
          setAuth('error', (mode === 'login' ? '登录失败：' : '注册失败：') + (err && err.message ? err.message : '接口返回错误。') + '未登录。');
        }
        if (btn) btn.disabled = false;
      });
    }
    if (loginForm) {
      loginForm.addEventListener('submit', function (e) {
        e.preventDefault();
        submit('login', loginForm, '/api/v1/auth/login', {
          email: document.getElementById('adminLoginEmail').value.trim(),
          password: document.getElementById('adminLoginPassword').value,
          device_name: 'browser'
        });
      });
    }
    if (registerForm) {
      registerForm.addEventListener('submit', function (e) {
        e.preventDefault();
        var pw = document.getElementById('adminRegPassword').value;
        if (pw.length < 12) {
          setAuth('error', '注册失败：密码至少 12 位。未注册。');
          return;
        }
        submit('register', registerForm, '/api/v1/auth/register', {
          email: document.getElementById('adminRegEmail').value.trim(),
          password: pw,
          org_name: document.getElementById('adminRegOrg').value.trim(),
          device_name: 'browser', display_name: '', agreements: []
        });
      });
    }
  }

  /* 登录态探针：只决定横幅文案与登录引导的显隐。 */
  function setAuth(state, message) {
    var el = $('[data-admin-auth]');
    if (!el) return;
    el.setAttribute('data-state', state);
    el.textContent = message;
  }

  function probeSession() {
    var login = $('[data-admin-login]');
    var data = $('[data-admin-data]');
    /* 登录页本身就是登录入口：401 时不隐藏表单，只改横幅文案。 */
    var isLoginPage = currentHref() === 'login.html';
    setAuth('loading', '正在确认登录态与角色…');
    if (typeof fetch !== 'function') {
      setAuth('error', '接口不可达：当前环境不支持 fetch，无法确认登录态；本页只展示结构，所有数据标“未接通”。');
      return;
    }
    fetch(SESSION_URL, { credentials: 'same-origin' })
      .then(function (r) {
        if (r.status === 401) {
          if (isLoginPage) {
            setAuth('unauthenticated', '当前未登录；请在下方使用与个人中心同一套登录。');
          } else {
            setAuth('unauthenticated', '未登录（HTTP 401）：请先登录后再查看。');
            if (login) login.hidden = false;
            if (data) data.hidden = true;
          }
          return null;
        }
        if (r.status === 404) {
          setAuth('error', '登录态接口未部署（HTTP 404）：后端尚未提供 /api/v1/auth/session，无法验证管理员身份与角色；本页只展示页面结构，所有数据卡片标“未接通”。');
          return null;
        }
        if (!r.ok) {
          setAuth('error', '登录态接口返回 HTTP ' + r.status + '，无法确认登录态；本页只展示页面结构，所有数据标“未接通”。');
          return null;
        }
        return r.json();
      })
      .then(function (session) {
        if (session == null) return;
        /* D-03：session 端点对匿名永远返回 200 + {authenticated:false}，
         * 不抛 401，所以守卫按 authenticated 字段判定（401 分支只是兜底）。
         * 角色从 memberships 推导；接口不返回 role 字段时明示，不编造。 */
        if (session.authenticated !== true) {
          if (isLoginPage) {
            setAuth('unauthenticated', '当前未登录；请在下方使用与个人中心同一套登录。');
          } else {
            setAuth('unauthenticated', '未登录：请先登录后再查看。');
            if (login) login.hidden = false;
            if (data) data.hidden = true;
          }
          return;
        }
        var roles = [];
        (session.memberships || []).forEach(function (m) {
          var r = m && (m.role || m.role_name || m.user_role);
          if (r && roles.indexOf(r) === -1) roles.push(r);
        });
        var who = session.user && (session.user.email || session.user.display_name || session.user.name);
        setAuth('ok', '已登录' + (who ? '（' + who + '）' : '') + '；角色：' + (roles.length ? roles.join('、') : text(null)) + '。角色过滤与权限 enforcement 需后端角色接口，未接通前导航按全部角色展示结构。');
      })
      .catch(function () {
        setAuth('error', '登录态接口不可达：请检查网络或稍后再试；本页只展示页面结构，所有数据标“未接通”。');
      });
  }

  function init() {
    recordRecent();
    renderShortcuts();
    wireSearch();
    wireLoginTabs();
    wireLoginForms();
    probeSession();
  }

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', init);
  } else {
    init();
  }
})();
