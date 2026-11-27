/* ============================================================================
   Marguerite · 控制台星图 / FIELD CONSOLE
   自动识别个人中心、运营总控台与四套专用控制台，挂载同一套
   “账户 / 运营 / 站点 / 规则”四类父级 + 子级目录。
   ========================================================================== */
(function () {
  'use strict';

  if (document.documentElement.dataset.mgcMounted === 'true') return;
  document.documentElement.dataset.mgcMounted = 'true';

  var GROUPS = [
    {
      id: 'account', no: '01', en: 'ACCOUNT', label: '账户', accent: '#60A5FA',
      desc: '身份、额度、权益、订单与设备。这里是账户轨迹，不是一张收据。',
      links: [
        { title: '个人中心', note: '身份、额度与账户轨迹', href: '/account/' },
        { title: '概览', note: '当前档位与账户总览', href: '/account/#overview' },
        { title: '用量', note: '本期额度、已用与可用', href: '/account/#usage' },
        { title: '权益', note: '能力边界与模型白名单', href: '/account/#entitlements' },
        { title: '订单', note: '支付、退款与履约记录', href: '/account/#orders' },
        { title: '设备', note: '登录会话与单设备吊销', href: '/account/#sessions' },
        { title: '资料', note: '展示名、头像与账户资料', href: '/account/#profile' }
      ]
    },
    {
      id: 'ops', no: '02', en: 'OPERATIONS', label: '运营', accent: '#3B82F6',
      desc: '模型、审核、商业与审计。所有改动都留在账上，不用估算代替事实。',
      links: [
        { title: '统一后台', note: '运营概览、待办与审计', href: '/admin/' },
        { title: '模型与商业', note: '渠道、模型身份、套餐与发放', href: '/admin/?view=models' },
        { title: '生态审核', note: '作品审核、结算与异常对局', href: '/admin/?view=eco' },
        { title: '经济与积分', note: '单向买入、游戏产出与风控阈值', href: '/admin/?view=economy' }
      ]
    },
    {
      id: 'site', no: '03', en: 'SITE', label: '站点', accent: '#93C5FD',
      desc: '从控制台回到公开页面。市场、游戏、作品墙和控制台入口。',
      links: [
        { title: '官网首页', note: '产品说明与下载入口', href: '/' },
        { title: '生态市场', note: '技能、插件、主题与工作流', href: '/ecosystem.html' },
        { title: '游戏专区', note: '官方游戏与玩家作品', href: '/games.html' },
        { title: '作品墙', note: '三维作品、分享与评论', href: '/works.html#wall' },
        { title: '控制台入口', note: '后台、API 与已购权益索引', href: '/control.html' }
      ]
    },
    {
      id: 'rules', no: '04', en: 'RULES', label: '规则', accent: '#F56600',
      desc: '协议、授权、下载校验与文档。规则写在前面，证据留在后面。',
      links: [
        { title: '协议中心', note: '用户、隐私、买家与卖家协议', href: '/legal.html' },
        { title: '服务档位', note: '五档服务与 MIT 边界', href: '/license.html' },
        { title: '下载与校验', note: '安装包、哈希与离线运行', href: '/download.html' },
        { title: '技术文档', note: 'API、架构、部署与证据', href: '/docs.html' }
      ]
    }
  ];

  var body = document.body;
  var isAccount = body.classList.contains('acct') || /^\/account(?:\/|$)/.test(location.pathname);
  var currentGroup = resolveGroup();

  // 账户中心默认不展示“运营”目录：只有管理员完成口令 + 168 位密钥两因子后
  // 才解除锁定。失败或请求异常时保持锁定，避免把后台入口提前暴露给普通账户。
  if (isAccount) {
    body.classList.add('mgc-ops-locked');
    unlockOpsWhenAdminVerified();
  }

  function unlockOpsWhenAdminVerified() {
    if (!window.fetch) return;
    fetch('/api/admin/login/status', {
      credentials: 'same-origin',
      cache: 'no-store',
      headers: { Accept: 'application/json' }
    }).then(function (response) {
      return response.ok ? response.json() : null;
    }).then(function (status) {
      if (status && status.mfa_verified === true) body.classList.remove('mgc-ops-locked');
    }).catch(function () { /* 未登录或网络失败：保持锁定 */ });
  }
  var activeTrigger = null;
  var toggle = null;
  var bar = null;
  var host = null;

  /* 直接引用品牌母版独立标，避免在后台导航里重绘花瓣。 */
  var daisy = '<img class="mgc-brand__mark" src="/account/brand/marguerite-mark-dark.svg" alt="" width="27" height="27" decoding="async">';

  function currentPath() {
    return (location.pathname || '/').replace(/\/+$/, '') || '/';
  }

  function contextLabel() {
    var p = currentPath();
    if (p.indexOf('/account') === 0) return 'ACCOUNT OBSERVATORY';
    if (p.indexOf('/gateway') === 0) return 'MODEL GATEWAY';
    if (p.indexOf('/market-admin') === 0) return 'MARKET REVIEW';
    if (p.indexOf('/eco-admin') === 0) return 'ECOSYSTEM OPS';
    if (p.indexOf('/store-admin') === 0) return 'COMMERCE OPS';
    return 'OPERATIONS CONTROL';
  }

  function resolveGroup() {
    var p = currentPath();
    if (p.indexOf('/account') === 0) return 'account';
    if (/^\/(admin|gateway|market-admin|eco-admin|store-admin)(?:\/|$)/.test(p)) return 'ops';
    if (/^\/(legal|license|download|docs)(?:\.html)?$/.test(p)) return 'rules';
    return 'site';
  }

  function isCurrent(href) {
    var url;
    try { url = new URL(href, location.origin); } catch (_) { return false; }
    var current = currentPath();
    var target = url.pathname.replace(/\/+$/, '') || '/';
    if (current !== target) return false;
    if (url.hash) return location.hash === url.hash;
    var currentQuery = new URLSearchParams(location.search).get('view') || '';
    var targetQuery = url.searchParams.get('view') || '';
    return !location.hash && currentQuery === targetQuery;
  }

  function parentButtons() {
    return GROUPS.map(function (group) {
      var current = group.id === currentGroup;
      return '<button class="mgc-parent' + (current ? ' is-current' : '') + '"' +
        ' type="button" data-mgc-parent="' + group.id + '"' +
        ' aria-expanded="false" aria-controls="mgcMega"' +
        (current ? ' aria-current="page"' : '') + '>' +
        '<span class="mgc-parent__no">' + group.no + '</span>' +
        '<span class="mgc-parent__label">' + group.label + '</span>' +
        '<svg class="mgc-parent__chev" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" aria-hidden="true" focusable="false"><path d="m2.5 4.5 3.5 3 3.5-3"/></svg>' +
        '</button>';
    }).join('');
  }

  function toggleMarkup() {
    return '<button class="mgc-toggle" type="button" data-mgc-toggle aria-controls="mgcMega" aria-expanded="false" aria-label="打开目录">' +
      '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" aria-hidden="true" focusable="false"><path d="M4 7h16M4 12h16M4 17h16"/></svg>' +
      '<span>目录</span></button>';
  }

  function linkMarkup(link) {
    var current = isCurrent(link.href);
    return '<li><a class="mgc-link' + (current ? ' is-current' : '') + '" data-mgc-href="' + link.href + '" href="' + link.href + '"' +
      (current ? ' aria-current="page"' : '') + '>' +
      '<span><span class="mgc-link__title">' + link.title + '</span>' +
      '<span class="mgc-link__note">' + link.note + '</span></span>' +
      '<span class="mgc-link__arrow" aria-hidden="true">↗</span></a></li>';
  }

  function groupMarkup(group) {
    return '<section class="mgc-group" data-mgc-group="' + group.id + '" style="--mgc-a:' + group.accent + '">' +
      '<div class="mgc-group__top"><span class="mgc-group__no">' + group.no + '</span>' +
      '<span class="mgc-group__en">' + group.en + '</span></div>' +
      '<h2 class="mgc-group__title">' + group.label + '</h2>' +
      '<p class="mgc-group__desc">' + group.desc + '</p>' +
      '<ul class="mgc-links">' + group.links.map(linkMarkup).join('') + '</ul>' +
      '</section>';
  }

  function mobileGroupMarkup(group) {
    var open = group.id === currentGroup;
    return '<details class="mgc-mobile__group" data-mgc-group="' + group.id + '" style="--mgc-a:' + group.accent + '"' + (open ? ' open' : '') + '>' +
      '<summary><span class="mgc-mobile__no">' + group.no + '</span>' +
      '<span class="mgc-mobile__label">' + group.label + '</span>' +
      '<span class="mgc-mobile__en">' + group.en + '</span></summary>' +
      '<div class="mgc-mobile__body"><ul class="mgc-links">' + group.links.map(linkMarkup).join('') + '</ul></div>' +
      '</details>';
  }

  /* ---- 个人中心：嵌入原有 sticky 页头 --------------------------------- */
  if (isAccount) {
    host = document.querySelector('.acct-nav');
    if (!host) return;
    var oldLinks = document.querySelector('#acct-links');
    if (oldLinks) oldLinks.hidden = true;

    var inline = document.createElement('nav');
    inline.className = 'mgc-parents mgc-parents--inline';
    inline.setAttribute('aria-label', '分类目录');
    inline.innerHTML = parentButtons();

    var actions = host.querySelector('.acct-nav__actions');
    if (actions) {
      host.insertBefore(inline, actions);
      actions.insertAdjacentHTML('afterbegin', toggleMarkup());
      toggle = actions.querySelector('[data-mgc-toggle]');
    } else {
      host.appendChild(inline);
      host.insertAdjacentHTML('beforeend', toggleMarkup());
      toggle = host.querySelector('[data-mgc-toggle]');
    }
    body.classList.add('mgc-account-host');
  } else {
    body.classList.add('mgc-console-host');

    bar = document.createElement('header');
    bar.className = 'mgc-bar';
    bar.setAttribute('role', 'banner');
    bar.innerHTML =
      '<a class="mgc-brand" href="/" aria-label="Marguerite 首页">' + daisy +
        '<span class="mgc-brand__text"><span class="mgc-brand__name">MARGUERITE</span>' +
        '<span class="mgc-brand__sub">' + contextLabel() + '</span></span>' +
      '</a>' +
      '<nav class="mgc-parents" aria-label="分类目录">' + parentButtons() + '</nav>' +
      '<div class="mgc-actions">' +
        '<a class="mgc-action mgc-action--site" href="/">官网</a>' +
        '<a class="mgc-action mgc-action--account" href="/account/">账户</a>' +
        toggleMarkup() +
      '</div>';

    var skip = body.querySelector('.au-skip, .skip');
    body.insertBefore(bar, skip ? skip.nextSibling : body.firstChild);
    toggle = bar.querySelector('[data-mgc-toggle]');
    host = bar;
  }

  body.classList.add('mgc-ready');

  var mega = document.createElement('div');
  mega.className = 'mgc-mega';
  mega.id = 'mgcMega';
  mega.setAttribute('aria-hidden', 'true');
  mega.setAttribute('inert', '');
  mega.innerHTML =
    '<div class="mgc-mega__inner">' +
      '<div class="mgc-mega__head">' +
        '<div class="mgc-mega__id">' + daisy.replace('class="mgc-brand__mark"', 'class="mgc-mega__mark"') +
          '<div><span class="mgc-mega__kicker">MARGUERITE / FIELD ATLAS</span>' +
          '<span class="mgc-mega__name">控制台分类目录</span></div>' +
        '</div>' +
        '<div class="mgc-mega__meta"><span>账户 · <span data-mgc-ops-label>运营 · </span>站点 · 规则</span><kbd>ESC</kbd></div>' +
      '</div>' +
      '<div class="mgc-grid">' + GROUPS.map(groupMarkup).join('') + '</div>' +
      '<div class="mgc-mobile">' + GROUPS.map(mobileGroupMarkup).join('') + '</div>' +
      '<div class="mgc-mega__foot"><span>MARGUERITE · OPERATIONS &amp; ACCOUNT ATLAS</span>' +
        '<span class="mgc-mega__foot-links"><a href="/">官网</a><a href="/control.html">控制台入口</a><a href="/docs.html">文档</a></span>' +
      '</div>' +
    '</div>';

  body.appendChild(mega);

  var scrim = document.createElement('div');
  scrim.className = 'mgc-scrim';
  scrim.setAttribute('aria-hidden', 'true');
  body.appendChild(scrim);

  var triggers = Array.prototype.slice.call(document.querySelectorAll('[data-mgc-parent]'));
  var openTimer = null;
  var closeTimer = null;

  function setExpanded(open) {
    triggers.forEach(function (trigger) {
      var isActive = open && trigger === activeTrigger;
      trigger.setAttribute('aria-expanded', String(isActive));
      trigger.classList.toggle('is-open', isActive);
    });
    if (toggle) {
      toggle.setAttribute('aria-expanded', String(open));
      toggle.setAttribute('aria-label', open ? '关闭目录' : '打开目录');
    }
  }

  function openMega(groupId, trigger) {
    window.clearTimeout(closeTimer);
    activeTrigger = trigger || document.querySelector('[data-mgc-parent="' + groupId + '"]') || toggle;
    if (!activeTrigger) return;
    mega.dataset.spotlight = groupId;
    mega.classList.add('is-open');
    mega.removeAttribute('inert');
    mega.setAttribute('aria-hidden', 'false');
    scrim.classList.add('is-open');
    setExpanded(true);
  }

  function closeMega(restoreFocus) {
    window.clearTimeout(openTimer);
    if (!mega.classList.contains('is-open')) return;
    mega.classList.remove('is-open');
    mega.setAttribute('aria-hidden', 'true');
    mega.setAttribute('inert', '');
    scrim.classList.remove('is-open');
    setExpanded(false);
    if (restoreFocus && activeTrigger) activeTrigger.focus({ preventScroll: true });
    activeTrigger = null;
  }

  function focusFirst(groupId) {
    window.setTimeout(function () {
      var links = mega.querySelectorAll('[data-mgc-group="' + groupId + '"] .mgc-link');
      for (var i = 0; i < links.length; i += 1) {
        if (links[i].offsetParent !== null) {
          links[i].focus({ preventScroll: true });
          return;
        }
      }
    }, 40);
  }

  function scheduleClose() {
    window.clearTimeout(closeTimer);
    closeTimer = window.setTimeout(function () {
      if (host && host.matches(':focus-within')) return;
      if (mega.matches(':hover')) return;
      closeMega(false);
    }, 200);
  }

  triggers.forEach(function (trigger) {
    var groupId = trigger.dataset.mgcParent;

    trigger.addEventListener('click', function (event) {
      event.preventDefault();
      if (mega.classList.contains('is-open') && mega.dataset.spotlight === groupId) closeMega(false);
      else {
        openMega(groupId, trigger);
        if (event.detail === 0) focusFirst(groupId);
      }
    });

    trigger.addEventListener('pointerenter', function () {
      if (!window.matchMedia('(hover: hover)').matches) return;
      window.clearTimeout(closeTimer);
      if (!mega.classList.contains('is-open')) {
        window.clearTimeout(openTimer);
        openTimer = window.setTimeout(function () { openMega(groupId, trigger); }, 70);
      } else {
        activeTrigger = trigger;
        mega.dataset.spotlight = groupId;
        setExpanded(true);
      }
    });

    trigger.addEventListener('pointerleave', function () {
      window.clearTimeout(openTimer);
    });

    trigger.addEventListener('focus', function () {
      window.clearTimeout(closeTimer);
    });

    trigger.addEventListener('keydown', function (event) {
      if (event.key === 'ArrowDown') {
        event.preventDefault();
        openMega(groupId, trigger);
        var first = mega.querySelector('.mgc-group[data-mgc-group="' + groupId + '"] .mgc-link');
        if (first) first.focus({ preventScroll: true });
      }
    });
  });

  if (toggle) {
    toggle.addEventListener('click', function () {
      if (mega.classList.contains('is-open')) closeMega(false);
      else {
        openMega(currentGroup, toggle);
        focusFirst(currentGroup);
      }
    });
  }

  if (host) {
    host.addEventListener('pointerenter', function () { window.clearTimeout(closeTimer); });
    host.addEventListener('pointerleave', scheduleClose);
    host.addEventListener('focusout', function () {
      window.setTimeout(function () {
        if (!host.contains(document.activeElement) && !mega.contains(document.activeElement)) closeMega(false);
      }, 0);
    });
  }

  mega.addEventListener('pointerenter', function () { window.clearTimeout(closeTimer); });
  mega.addEventListener('pointerleave', scheduleClose);
  mega.addEventListener('click', function (event) {
    if (event.target.closest('a')) closeMega(false);
  });
  mega.addEventListener('pointerover', function (event) {
    var group = event.target.closest('.mgc-group');
    if (group) mega.dataset.spotlight = group.dataset.mgcGroup;
  });

  scrim.addEventListener('click', function () { closeMega(false); });

  document.addEventListener('keydown', function (event) {
    if (event.key === 'Escape') closeMega(true);
  });

  document.addEventListener('click', function (event) {
    if (!mega.classList.contains('is-open')) return;
    if (host && host.contains(event.target)) return;
    if (mega.contains(event.target)) return;
    closeMega(false);
  });

  window.addEventListener('hashchange', function () {
    Array.prototype.forEach.call(document.querySelectorAll('[data-mgc-href]'), function (link) {
      var current = isCurrent(link.getAttribute('data-mgc-href'));
      link.classList.toggle('is-current', current);
      if (current) link.setAttribute('aria-current', 'page');
      else link.removeAttribute('aria-current');
    });
  });
})();
