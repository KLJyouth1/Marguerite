/* 单官网账户入口（2026-11-14）。
 *
 * 官网与账户中心同源部署（FastAPI 同时托管 website/ 与 /account/）。
 * 账户入口按页挂载：页面头部放 #siteAuth / #siteAuthMobile 占位，本脚本往里注入
 * 「登录 / 注册」（访客）或头像与「个人中心」（已登录）。
 * 首页不放账户入口，也不引用本脚本；账户从导航菜单里的「账户」入口、
 * 控制台页 control.html，以及定价、结算等页面到达。
 *
 * 实现约束：
 *   · 链接在运行时注入，静态 HTML 不写 /account/ 绝对链接 —— 官网内部链接门禁
 *     只校 HTML 文件，写成静态会变成「目标越过 website 根目录」的坏链；
 *   · 先用访客态渲染（后端不可达也能看到登录/注册），登录态只由服务端
 *     公开会话接口 GET /api/v1/auth/session 给出：未登录也返回 200 +
 *     { authenticated:false, user:null }，不需要吃 401 反推；
 *   · 所有文本走 textContent，不拼 innerHTML，避免把邮箱当 HTML 执行。
 */
(function () {
  'use strict';

  var IS_EN = /^en/i.test(document.documentElement.lang || '');
  var LABELS = IS_EN
    ? { login: 'Sign in', register: 'Sign up', account: 'Account', title: 'Account: plan, devices, reset cards and orders' }
    : { login: '登录', register: '注册', account: '个人中心', title: '进入个人中心：档位、设备、重置卡与订单' };

  var GUEST = [
    { href: '/account/?mode=login', label: LABELS.login, kind: 'login' },
    { href: '/account/?mode=register', label: LABELS.register, kind: 'register' }
  ];

  function clear(node) {
    while (node.firstChild) node.removeChild(node.firstChild);
  }

  function makeGuestLink(item) {
    var link = document.createElement('a');
    link.href = item.href;
    link.className = item.kind === 'register'
      ? 'btn btn--ghost nav__auth-register'
      : 'nav__auth-login';
    link.textContent = item.label;
    link.setAttribute('data-auth-guest', '');
    return link;
  }

  function makeMemberLink(label, initial, avatarUrl) {
    var link = document.createElement('a');
    link.href = '/account/';
    link.className = 'nav__auth-member';
    link.setAttribute('data-auth-member', '');
    link.title = LABELS.title;

    var avatar = document.createElement(avatarUrl ? 'img' : 'span');
    avatar.className = 'nav__auth-avatar';
    if (avatarUrl) {
      avatar.src = avatarUrl;
      avatar.alt = '';
      avatar.setAttribute('aria-hidden', 'true');
    } else {
      avatar.setAttribute('aria-hidden', 'true');
      avatar.textContent = initial || 'M';
    }
    var text = document.createElement('span');
    text.className = 'nav__auth-name';
    text.textContent = label || LABELS.account;
    link.appendChild(avatar);
    link.appendChild(text);
    return link;
  }

  function renderGuest() {
    ['siteAuth', 'siteAuthMobile'].forEach(function (id) {
      var host = document.getElementById(id);
      if (!host) return;
      host.setAttribute('data-auth', 'guest');
      clear(host);
      GUEST.forEach(function (item) { host.appendChild(makeGuestLink(item)); });
    });
  }

  function renderMember(user) {
    var email = (user && typeof user.email === 'string') ? user.email : '';
    var display = (user && typeof user.display_name === 'string' && user.display_name.trim())
      ? user.display_name.trim() : '';
    var avatarUrl = (user && typeof user.avatar === 'string') ? user.avatar : '';
    var initial = (display || email || 'M').charAt(0).toUpperCase();
    ['siteAuth', 'siteAuthMobile'].forEach(function (id) {
      var host = document.getElementById(id);
      if (!host) return;
      host.setAttribute('data-auth', 'member');
      clear(host);
      host.appendChild(makeMemberLink(display || email.split('@')[0] || LABELS.account, initial, avatarUrl));
    });
  }

  /* P1-7：先占“待确认”态，不先画访客态。原来 renderGuest() 在脚本执行时
     立刻画出“登录 / 注册”，登录用户每次新开标签页都要先看一眼错误状态，
     等 /api/v1/auth/session 回来才换成个人中心；后端慢（3s 超时）时错态
     停留更久。现在两处挂件先隐藏，等会话探测有结论（登录/访客/不可达）
     再一次性亮出正确状态；接口不可达仍按原规则落回访客态，只是晚 3s 内
     才出现，不再先错后对。 */
  function authHosts() {
    return ['siteAuth', 'siteAuthMobile'].map(function (id) {
      return document.getElementById(id);
    }).filter(function (host) { return !!host; });
  }

  function setPending() {
    authHosts().forEach(function (host) {
      host.setAttribute('data-auth', 'pending');
      host.setAttribute('aria-busy', 'true');
      host.style.visibility = 'hidden';
    });
  }

  function settle() {
    authHosts().forEach(function (host) {
      host.style.visibility = '';
      host.removeAttribute('aria-busy');
    });
  }

  setPending();
  renderGuest();

  /* 登录态由服务端公开会话接口给出：未登录返回 200 +
   * { authenticated:false, user:null }，不是 401。接口不可达时保持访客态，
   * 不把「后端挂了」当成「没登录」去显示任何结论。
   */
  var SESSION_ENDPOINT = '/api/v1/auth/session';
  /* 会话探测超时：后端不可达时保持访客态，不让页头卡在「探测中」。 */
  var SESSION_PROBE_TIMEOUT_MS = 3000;

  // file:// 预览（无服务器）不探测 API：Chromium 会把失败的 fetch 记成
  // console error，站点自检按「零控制台错误」判定，静态打开也不该报错。
  // P1-7：不探测就直接亮出访客态，不停在待确认态。
  if (location.protocol === 'file:') { settle(); return; }
  if (typeof window.fetch !== 'function') { settle(); return; }

  var controller = typeof AbortController === 'function' ? new AbortController() : null;
  var timer = window.setTimeout(function () { if (controller) controller.abort(); }, SESSION_PROBE_TIMEOUT_MS);
  window.fetch(SESSION_ENDPOINT, {
    method: 'GET',
    credentials: 'same-origin',
    cache: 'no-store',
    headers: { Accept: 'application/json' },
    signal: controller ? controller.signal : undefined
  }).then(function (response) {
    window.clearTimeout(timer);
    if (!response.ok) throw new Error('session ' + response.status);
    return response.json();
  }).then(function (payload) {
    if (payload && payload.authenticated === true && payload.user) renderMember(payload.user);
    settle();
  }).catch(function () {
    /* 接口不可达：保持访客态。 */
    settle();
  });
})();
