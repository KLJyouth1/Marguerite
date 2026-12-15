/* ============================================================================
   Marguerite · 分类聚合式父子导航
   把官网 .nav__links / 生态页 .eco-nav__links / pro .bar__nav 统一替换为
   四个父级 + 四栏索引面板；移动端复用原有菜单容器，注入分组折叠。
   账户、钱包、创作者入口均保持原节点与原有事件绑定。
   ========================================================================== */
(function () {
  'use strict';

  var GROUPS = [
    {
      id: 'product',
      no: '01',
      en: 'PRODUCT',
      label: '产品',
      accent: '#60A5FA',
      desc: '桌面工作台、模型与能力边界。',
      links: [
        { title: '产品总览', note: '核心能力与适用场景', href: 'pro.html' },
        { title: '模型与方案', note: '模型目录、Token 包与订阅', href: 'pro.html#plans' },
        { title: '下载与安装', note: 'Windows 桌面端与校验', href: 'download.html' },
        { title: '技术文档', note: 'API、架构与部署', href: 'docs.html' },
        { title: '官方 MCP · 股票研究', note: '延迟行情、可复核回测与模拟组合', href: '/mcp.html' },
        { title: '编译式知识库', note: '证据溯源、知识卡与验证边界', href: '/kb-wiki.html' },
        { title: 'BCA · 实验与获奖', note: 'Beta 产品 / 竞赛路线图', href: '/bca.html' }
      ]
    },
    {
      id: 'market',
      no: '02',
      en: 'MARKET',
      label: '市场',
      accent: '#93C5FD',
      desc: '技能、游戏、作品与三维墙。',
      links: [
        { title: '生态市场', note: '技能、插件、主题与工作流', href: 'ecosystem.html' },
        { title: '游戏专区', note: '官方游戏与玩家作品', href: 'games.html' },
        { title: '作品专区', note: '创作者作品与交付说明', href: 'works.html' },
        { title: '三维作品墙', note: '旋转、拖拽、分享与评论', href: 'works.html#wall' }
      ]
    },
    {
      id: 'console',
      no: '03',
      en: 'CONSOLE',
      label: '控制台',
      accent: '#3B82F6',
      desc: '账户、权益、订单与开放接口。',
      links: [
        { title: '个人中心', note: '额度、订单、设备与资料', href: '/account/' },
        { title: '控制与 API', note: '公开接口与服务状态', href: 'control.html' },
        { title: '服务档位', note: '个人、团队与企业方案', href: 'license.html' },
        { title: '已购资产', note: '资产库与交付记录', href: 'assets.html' }
      ]
    },
    {
      id: 'trust',
      no: '04',
      en: 'TRUST',
      label: '规则',
      accent: '#F56600',
      desc: '协议、下载校验与版本记录。',
      links: [
        { title: '协议中心', note: '用户、隐私、买家与卖家', href: 'legal.html' },
        { title: '更新日志', note: '版本变化与已知问题', href: 'changelog.html' },
        { title: '开发记录', note: '设计取舍与实现证据', href: 'field-notes.html' }
      ]
    }
  ];

  /* 链接与品牌标按当前页所在目录深度回退：
     · 根目录页面保持裸相对路径（href="assets.html"），与站点自检选择器一致；
     · 子目录页面（如 /account/）回退成 ../assets.html —— 沿用文档相对路径会把
       链接与品牌标解析成 /account/pro.html、/account/assets/... 而 404
       （2026-12-04 线上实测）。 */
  var navDepth = Math.max(0, window.location.pathname.replace(/^\/+/, '').split('/').length - 1);
  var SITE_ROOT = navDepth > 0 ? new Array(navDepth + 1).join('../') : '';

  function siteHref(href) {
    if (!href) return href;
    if (/^([a-z][a-z0-9+.-]*:|\/|#)/i.test(href)) return href;
    return SITE_ROOT + href;
  }

  var header = document.querySelector('header.nav, header.eco-nav, header.bar');
  if (!header || header.getAttribute('data-mg-ready') === 'true') return;

  var desktop = header.querySelector('.nav__links:not([data-eco-mobile]), .eco-nav__links:not([data-eco-mobile]), .bar__nav');
  if (!desktop) return;

  var mobile = header.querySelector('.nav__mobile, .eco-nav__links[data-eco-mobile]');
  var existingToggle = header.querySelector('#navToggle, [data-eco-menu]');
  var currentFile = currentFileName();
  var currentGroup = resolveGroup();

  header.setAttribute('data-mg-ready', 'true');
  header.classList.add('mg-host');

  /* ---- 顶层父级 ------------------------------------------------------- */
  var nav = document.createElement('nav');
  nav.className = 'mg-nav';
  nav.setAttribute('aria-label', '分类导航');
  nav.innerHTML = GROUPS.map(function (group) {
    var current = group.id === currentGroup;
    return '<button class="mg-nav__item' + (current ? ' is-current' : '') + '"' +
      ' type="button" data-mg-parent="' + group.id + '"' +
      ' aria-expanded="false" aria-controls="mgMega"' +
      (current ? ' aria-current="page"' : '') + '>' +
      '<span class="mg-nav__no">' + group.no + '</span>' +
      '<span class="mg-nav__label">' + group.label + '</span>' +
      '<svg class="mg-nav__chev" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" aria-hidden="true" focusable="false"><path d="m2.5 4.5 3.5 3 3.5-3"/></svg>' +
      '</button>';
  }).join('');

  desktop.replaceWith(nav);

  /* ---- 全宽索引面板 --------------------------------------------------- */
  /* 用品牌母版的独立标，不在导航里重绘花瓣。 */
  var daisy = '<img class="mg-mega__mark" src="' + siteHref('assets/brand/svg/marguerite-mark-dark.svg') + '" alt="" width="29" height="29" decoding="async">';

  var mega = document.createElement('div');
  mega.className = 'mg-mega';
  mega.id = 'mgMega';
  mega.setAttribute('aria-hidden', 'true');
  mega.setAttribute('inert', '');
  mega.innerHTML =
    '<div class="mg-mega__inner">' +
      '<div class="mg-mega__head">' +
        '<div class="mg-mega__id">' + daisy +
          '<div><span class="mg-mega__kicker">MARGUERITE / FIELD INDEX</span>' +
          '<span class="mg-mega__name">分类目录</span></div>' +
        '</div>' +
        '<div class="mg-mega__meta"><kbd>ESC 关闭</kbd></div>' +
      '</div>' +
      '<div class="mg-mega__grid">' +
        GROUPS.map(function (group) {
          return '<section class="mg-group" data-mg-group="' + group.id + '" style="--mg-a:' + group.accent + '">' +
            '<div class="mg-group__top">' +
            '<span class="mg-group__en">' + group.en + '</span></div>' +
            '<h2 class="mg-group__title">' + group.label + '</h2>' +
            '<ul class="mg-group__links">' +
              group.links.map(function (link) {
                return '<li><a class="mg-group__link' + (isCurrent(link.href) ? ' is-current' : '') + '" href="' + siteHref(link.href) + '"' +
                  (isCurrent(link.href) ? ' aria-current="page"' : '') + '>' +
                  '<span class="mg-group__copy"><span class="mg-group__title-text">' + link.title + '</span>' +
                  '</span>' +
                  '<span class="mg-group__arrow" aria-hidden="true">↗</span></a></li>';
              }).join('') +
            '</ul>' +
          '</section>';
        }).join('') +
      '</div>' +
      '<div class="mg-mega__foot">' +
        '<span>MARGUERITE · LOCAL-FIRST AGENT WORKBENCH</span>' +
        '<span class="mg-mega__foot-links"><a href="' + siteHref('download.html') + '">下载桌面端</a><a href="/account/">账户</a></span>' +
      '</div>' +
    '</div>';

  header.appendChild(mega);

  var scrim = document.createElement('div');
  scrim.className = 'mg-scrim';
  scrim.setAttribute('aria-hidden', 'true');
  document.body.appendChild(scrim);

  var triggers = Array.prototype.slice.call(nav.querySelectorAll('[data-mg-parent]'));
  var openTimer = null;
  var closeTimer = null;
  /* 展开来源：'hover' / 'click' / 'key' / null。
     悬停展开后用户接着点一下，意图是「确认进入这个分类」而不是「关掉它」；
     不区分来源时第一次点击会命中「已展开同组 → 关闭」分支，表现为首点无响应。 */
  var openedBy = null;

  function setExpanded(open) {
    triggers.forEach(function (trigger) {
      trigger.setAttribute('aria-expanded', String(open && trigger === activeTrigger));
      trigger.classList.toggle('is-open', open && trigger === activeTrigger);
    });
  }

  var activeTrigger = null;

  function openMega(groupId, trigger, source) {
    window.clearTimeout(closeTimer);
    window.clearTimeout(openTimer);
    activeTrigger = trigger || nav.querySelector('[data-mg-parent="' + groupId + '"]') || null;
    if (!activeTrigger) return;
    openedBy = source || 'click';
    mega.dataset.spotlight = groupId;
    mega.classList.add('is-open');
    mega.removeAttribute('inert');
    mega.setAttribute('aria-hidden', 'false');
    scrim.classList.add('is-open');
    header.classList.add('mg-is-open');
    setExpanded(true);
  }

  function closeMega(restoreFocus) {
    if (!mega.classList.contains('is-open')) return;
    /* P1-8：悬停待开的 openTimer 必须一并清掉，否则 Esc/遮罩/缩放关闭后
       80ms 内到期的定时器会把面板重新打开（关闭失效）。 */
    window.clearTimeout(openTimer);
    mega.classList.remove('is-open');
    mega.setAttribute('aria-hidden', 'true');
    mega.setAttribute('inert', '');
    scrim.classList.remove('is-open');
    header.classList.remove('mg-is-open');
    setExpanded(false);
    if (restoreFocus && activeTrigger) {
      activeTrigger.focus({ preventScroll: true });
    }
    activeTrigger = null;
    openedBy = null;
  }

  function scheduleClose() {
    window.clearTimeout(closeTimer);
    window.clearTimeout(openTimer);
    closeTimer = window.setTimeout(function () {
      if (header.matches(':focus-within') || mega.matches(':hover')) return;
      closeMega(false);
    }, 300);
  }

  triggers.forEach(function (trigger) {
    var groupId = trigger.dataset.mgParent;

    /* P1-8：悬停已能展开，点击不再做“开关”——原来悬停开、点击关，
       鼠标用户点一下分类反而把刚展开的面板关掉（悬停与点击打架）。
       现在点击只做“确认进入”：未开则打开、已开则把焦点送进该组首链；
       关闭只走 Esc / 遮罩 / 页头外点击 / 焦点离开页头。 */
    trigger.addEventListener('click', function (event) {
      event.preventDefault();
      /* 只有「上一次就是点击展开的」再点一次才收起；悬停/键盘展开后首次点击保持展开。 */
      if (mega.classList.contains('is-open') && mega.dataset.spotlight === groupId && openedBy === 'click') {
        closeMega(false);
      } else {
        openMega(groupId, trigger, 'click');
      }
    });

    trigger.addEventListener('pointerenter', function () {
      if (!window.matchMedia('(hover: hover)').matches) return;
      window.clearTimeout(closeTimer);
      if (!mega.classList.contains('is-open')) {
        window.clearTimeout(openTimer);
        openTimer = window.setTimeout(function () { openMega(groupId, trigger, 'hover'); }, 80);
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
        openMega(groupId, trigger, 'key');
        var first = mega.querySelector('.mg-group[data-mg-group="' + groupId + '"] .mg-group__link');
        if (first) first.focus({ preventScroll: true });
      } else if (event.key === 'ArrowRight' || event.key === 'ArrowLeft') {
        /* P1-8：键盘也能在 01–04 间横移（原来只有 ArrowDown 进面板）。 */
        event.preventDefault();
        var step = event.key === 'ArrowRight' ? 1 : -1;
        var index = triggers.indexOf(trigger);
        var next = triggers[(index + step + triggers.length) % triggers.length];
        if (next) {
          next.focus({ preventScroll: true });
          openMega(next.dataset.mgParent, next);
        }
      }
    });
  });

  mega.addEventListener('pointerenter', function () {
    window.clearTimeout(closeTimer);
  });

  mega.addEventListener('pointerleave', function () {
    scheduleClose();
  });

  mega.addEventListener('pointerover', function (event) {
    var group = event.target.closest('.mg-group');
    if (group) mega.dataset.spotlight = group.dataset.mgGroup;
  });

  header.addEventListener('pointerleave', scheduleClose);

  /* P1-8：指针回到页头即取消待关闭（配合 nav.css 去掉面板顶部 1px 缝，
     慢速移向面板不再先关后面板）。 */
  header.addEventListener('pointerenter', function () {
    window.clearTimeout(closeTimer);
  });

  header.addEventListener('focusout', function () {
    window.setTimeout(function () {
      if (!header.contains(document.activeElement)) closeMega(false);
    }, 0);
  });

  function closeMobileMenu() {
    if (!mobileHost) return;
    mobileHost.hidden = true;
    if (existingToggle) {
      existingToggle.setAttribute('aria-expanded', 'false');
      existingToggle.setAttribute('aria-label', '打开目录');
    }
    if (!mega.classList.contains('is-open')) scrim.classList.remove('is-open');
  }

  document.addEventListener('keydown', function (event) {
    if (event.key === 'Escape') {
      closeMega(true);
      closeMobileMenu();
    }
  });

  document.addEventListener('click', function (event) {
    if (!mega.classList.contains('is-open')) return;
    if (!header.contains(event.target)) closeMega(false);
  });

  scrim.addEventListener('click', function () { closeMega(false); });

  scrim.addEventListener('click', function () {
    if (mobileHost && !mobileHost.hidden && !mega.classList.contains('is-open')) closeMobileMenu();
  });

  window.addEventListener('resize', function () {
    if (window.innerWidth <= 1024) closeMega(false);
  });

  /* ---- 移动端：复用原菜单容器，注入分组折叠 ------------------------- */
  var mobileHost = mobile;
  var ownMobile = null;

  if (!mobileHost && !existingToggle) {
    var proSide = header.querySelector('.bar__side');
    var proToggle = document.createElement('button');
    proToggle.className = 'mg-toggle';
    proToggle.type = 'button';
    proToggle.setAttribute('aria-label', '打开目录');
    proToggle.setAttribute('aria-expanded', 'false');
    proToggle.innerHTML = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" aria-hidden="true" focusable="false"><path d="M4 7h16M4 12h16M4 17h16"/></svg><span>目录</span>';
    if (proSide) header.insertBefore(proToggle, proSide);
    else header.appendChild(proToggle);

    ownMobile = document.createElement('div');
    ownMobile.className = 'mg-mobile-panel';
    ownMobile.id = 'mgMobile';
    ownMobile.hidden = true;
    header.appendChild(ownMobile);
    mobileHost = ownMobile;
    existingToggle = proToggle;
  }

  if (mobileHost) {
    mobileHost.classList.add('mg-mobile-host');
    if (!mobileHost.id) mobileHost.id = 'mgMobile';
    if (existingToggle) {
      existingToggle.setAttribute('aria-controls', mobileHost.id);
      existingToggle.setAttribute('aria-expanded', 'false');
      existingToggle.setAttribute('aria-label', '打开目录');
      if (existingToggle.hasAttribute('data-eco-menu')) existingToggle.textContent = '目录';
      existingToggle.addEventListener('click', function () {
        window.requestAnimationFrame(function () {
          existingToggle.setAttribute('aria-expanded', String(!mobileHost.hidden));
          existingToggle.setAttribute('aria-label', mobileHost.hidden ? '打开目录' : '关闭目录');
          if (!mobileHost.hidden) scrim.classList.add('is-open');
          else if (!mega.classList.contains('is-open')) scrim.classList.remove('is-open');
        });
      });
    }

    /* 原移动菜单里的平铺链接移除，保留账户区。 */
    Array.prototype.slice.call(mobileHost.children).forEach(function (child) {
      if (child.tagName === 'A') child.remove();
    });

    var mobileNav = document.createElement('div');
    mobileNav.className = 'mg-mobile';
    mobileNav.innerHTML = GROUPS.map(function (group) {
      var open = group.id === currentGroup;
      return '<details class="mg-mobile__group" data-mg-group="' + group.id + '" style="--mg-a:' + group.accent + '"' + (open ? ' open' : '') + '>' +
        '<summary><span class="mg-mobile__no">' + group.no + '</span>' +
        '<span class="mg-mobile__label">' + group.label + '</span>' +
        '<span class="mg-mobile__en">' + group.en + '</span></summary>' +
        '<div class="mg-mobile__body">' +
          group.links.map(function (link) {
            return '<a class="mg-mobile__link' + (isCurrent(link.href) ? ' is-current' : '') + '" href="' + siteHref(link.href) + '"' +
              (isCurrent(link.href) ? ' aria-current="page"' : '') + '>' +
              '<span><span class="mg-mobile__link-title">' + link.title + '</span>' +
              '<span class="mg-mobile__link-note">' + link.note + '</span></span>' +
              '<span class="mg-mobile__link-arrow" aria-hidden="true">↗</span></a>';
          }).join('') +
        '</div></details>';
    }).join('');

    var auth = mobileHost.querySelector('.nav__auth-mobile');
    if (auth) mobileHost.insertBefore(mobileNav, auth);
    else mobileHost.appendChild(mobileNav);

    if (ownMobile) {
      var utility = document.createElement('div');
      utility.className = 'mg-mobile__utility';
      utility.innerHTML = '<a href="/account/">账户 / 权益</a><a href="' + siteHref('download.html') + '">下载桌面端</a>';
      ownMobile.appendChild(utility);
      existingToggle.addEventListener('click', function () {
        ownMobile.hidden = !ownMobile.hidden;
        existingToggle.setAttribute('aria-expanded', String(!ownMobile.hidden));
        existingToggle.setAttribute('aria-label', ownMobile.hidden ? '打开目录' : '关闭目录');
        if (!ownMobile.hidden) scrim.classList.add('is-open');
        else if (!mega.classList.contains('is-open')) scrim.classList.remove('is-open');
      });
      scrim.addEventListener('click', function () {
        if (!ownMobile.hidden) {
          ownMobile.hidden = true;
          existingToggle.setAttribute('aria-expanded', 'false');
          existingToggle.setAttribute('aria-label', '打开目录');
          scrim.classList.remove('is-open');
        }
      });
    }

    mobileHost.addEventListener('click', function (event) {
      if (event.target.closest('a')) {
        window.setTimeout(closeMobileMenu, 0);
      }
    });
  }

  /* ---- 当前页判定 ----------------------------------------------------- */
  function currentFileName() {
    var path = window.location.pathname.replace(/\\/g, '/').replace(/\/+$/, '');
    if (!path) return 'index.html';
    var file = path.split('/').pop();
    return (file || 'index.html').toLowerCase();
  }

  function isCurrent(href) {
    if (!href) return false;
    if (href.charAt(0) === '/') {
      var path = window.location.pathname.replace(/\/+$/, '') || '/';
      var target = href.replace(/\/+$/, '') || '/';
      return path === target || path.indexOf(target + '/') === 0;
    }
    var parts = href.split('#');
    var file = (parts[0] || currentFile).toLowerCase();
    var hash = parts[1] || '';
    if (file !== currentFile) return false;
    if (hash) return window.location.hash === '#' + hash;
    return !window.location.hash;
  }

  function resolveGroup() {
    var map = {
      'index.html': 'product',
      'pro.html': 'product',
      'product.html': 'product',
      'omnipilot.html': 'product',
      'docs.html': 'product',
      'ecosystem.html': 'market',
      'games.html': 'market',
      'works.html': 'market',
      'market.html': 'market',
      'control.html': 'console',
      'license.html': 'console',
      'assets.html': 'console',
      'activate.html': 'console',
      'checkout.html': 'console',
      'account': 'console',
      'download.html': 'trust',
      'legal.html': 'trust',
      'changelog.html': 'trust',
      'field-notes.html': 'trust'
    };
    if (map[currentFile]) return map[currentFile];
    var found = GROUPS.filter(function (group) {
      return group.links.some(function (link) { return isCurrent(link.href); });
    })[0];
    return found ? found.id : 'product';
  }
})();


/* ============================================================================
   Marguerite · 页脚站点信息（ICP 备案号 / 联系方式）与下载页签名状态
   数据来自公开接口 GET /api/site-info（server/app/site_info.py）。
   未填的项不显示、不编造；接口失败或未配置时静默不插入任何内容。
   与上方导航 IIFE 独立：导航早退（无 header）时本段仍执行。
   复用已有样式类（.foot__end / .dl__note），不改动页脚雏菊动效与视频。
   ========================================================================== */
(function () {
  'use strict';

  function ready(fn) {
    if (document.readyState !== 'loading') fn();
    else document.addEventListener('DOMContentLoaded', fn);
  }

  function text(value) { return String(value == null ? '' : value); }

  ready(function () {
    var footer = document.querySelector('footer.foot');
    var verify = document.querySelector('.dl__verify');
    if (!footer && !verify) return;
    if (footer && footer.querySelector('[data-site-info]')) return;

    fetch('/api/site-info', { credentials: 'same-origin' })
      .then(function (resp) { return resp.ok ? resp.json() : null; })
      .then(function (data) {
        if (!data) return;
        /* ---- 页脚：备案号 + 联系方式（仅当至少一项已填） ---- */
        if (footer) {
          var contact = data.contact || {};
          var line = document.createElement('p');
          line.className = 'foot__end';
          line.setAttribute('data-site-info', '');
          if (text(data.icp_number)) {
            var link = document.createElement('a');
            link.href = 'https://beian.miit.gov.cn/';
            link.target = '_blank';
            link.rel = 'noopener noreferrer';
            link.textContent = text(data.icp_number);
            line.appendChild(link);
          }
          var contactText = [];
          if (text(contact.contact_email)) contactText.push('邮箱 ' + text(contact.contact_email));
          if (text(contact.contact_qq)) contactText.push('QQ ' + text(contact.contact_qq));
          if (text(contact.contact_wechat)) contactText.push('微信 ' + text(contact.contact_wechat));
          if (text(contact.contact_phone)) contactText.push('电话 ' + text(contact.contact_phone));
          if (text(contact.contact_address)) contactText.push('地址 ' + text(contact.contact_address));
          if (contactText.length) {
            if (line.childNodes.length) line.appendChild(document.createTextNode(' · '));
            line.appendChild(document.createTextNode('联系方式：' + contactText.join(' · ')));
          }
          if (line.childNodes.length) {
            var end = footer.querySelector('.foot__end');
            if (end && end.parentNode === footer) footer.insertBefore(line, end.nextSibling);
            else footer.appendChild(line);
          }
        }
        /* ---- 下载页：签名安排（仅当已配置；不改动原有未签名提示） ---- */
        var signing = data.signing || {};
        if (verify && signing.configured && !verify.querySelector('[data-signing-status]')) {
          var note = document.createElement('p');
          note.className = 'dl__note';
          note.setAttribute('data-signing-status', '');
          var msg = '代码签名安排：已配置';
          if (text(signing.provider)) msg += '（' + text(signing.provider) + '）';
          if (text(signing.expiry)) msg += '，证书有效期至 ' + text(signing.expiry);
          if (signing.status === '证书已过期') msg += '——证书已过期，请更新证书后再签发安装包。';
          else if (signing.status === '证书即将过期') msg += '——证书即将过期，请留意续期。';
          else if (signing.status === '证书文件不存在') msg += '——服务器上找不到证书文件，请检查证书路径后再签发安装包。';
          else msg += '；新版本安装包将使用该证书签名。当前已发布版本仍未签名，下载后请继续核对 SHA-256。';
          note.textContent = msg;
          var first = verify.querySelector('p');
          if (first) verify.insertBefore(note, first.nextSibling);
          else verify.appendChild(note);
        }
      })
      .catch(function () { /* 公开信息读不到时不打扰页面：不插入任何内容 */ });
  });
})();
