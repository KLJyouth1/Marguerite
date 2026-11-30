/* Marguerite 官网 · 运营后台共享脚本（admin/admin.js）
 *
 * 只做三件纯前端的事，不写业务逻辑、不写假数据、不调任何写接口：
 *   1. 登录态探针：同源 GET /api/v1/auth/session（只读），按诚实口径
 *      （401 → 登录引导；404 → 接口未部署；其他失败 → 显示状态码；
 *      网络不可达 → 接口不可达；字段缺失 → “接口未返回该字段”）写横幅。
 *      探针只决定横幅与登录引导的显隐；所有数据卡片、列表、按钮的
 *      “未接通”状态写死在 HTML 里，不由探针结果改变。
 *   2. 全局搜索：只搜页面名与分区名直达（纯前端）；对象搜索未接通。
 *   3. 快捷区：最近访问与已固定页面只存本机 localStorage，不上传。
 * 登录页的登录 / 注册 tab 切换也在此文件里（只切显隐，不做假登录）。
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

  /* 登录态探针：只决定横幅文案与 401 时的登录引导显隐。 */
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
        var role = session.role || session.role_name || session.user_role || null;
        setAuth('ok', '会话接口返回成功；当前角色：' + text(role) + '。角色过滤与权限 enforcement 需后端角色接口，未接通前导航按全部角色展示结构。');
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
    probeSession();
  }

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', init);
  } else {
    init();
  }
})();
