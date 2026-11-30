/* Marguerite Ecosystem 前端：只渲染同源 API 的真实目录，离线时明确显示空态。
 *
 * 设计原则：
 *   · 目录只来自同源 API；离线就显示空态，不摆演示商品；
 *   · 购买前必须逐项勾选协议，未登录先登录；
 *   · 所有用户可控文本先转义再进 DOM。
 */
(function () {
  'use strict';

  var KIND_LABELS = {
    app: '应用', skill: '技能', tool: '工具', plugin: '插件', prompt: '提示词', theme: '桌面主题',
    agent: '智能体', workflow: '工作流', design: '设计稿', game: '游戏', work: '作品'
  };
  var PAGE = document.body.getAttribute('data-eco-page') || 'market';
  var LS_USER = 'marguerite_eco_user_v1';
  var LS_WALLET = 'marguerite_eco_wallet_v1';
  var LS_LIBRARY = 'marguerite_eco_library_v1';

  var FALLBACK_AGREEMENTS = {
    user: {
      code: 'user', version: '2026-11-21', title: 'Marguerite 账户与平台使用协议',
      summary: '注册、登录、账户安全、禁止行为与平台责任边界。',
      body: '一、账户与身份：你须提供真实可用的邮箱并自行保管登录凭据；账户下的购买、发布、结算与积分变动视为你本人行为。\n二、使用边界：不得利用平台从事违法、侵权、诈骗、恶意软件分发、绕过授权或攻击他人系统的行为。\n三、服务变更：平台可因安全、合规或产品迭代调整功能，重大不利变更须提前公告。\n四、责任限制：平台按现状提供服务，不对第三方外部链接的可用性、完整性作担保。\n五、争议解决：适用中华人民共和国法律，争议由平台运营地有管辖权的人民法院处理。'
    },
    privacy: {
      code: 'privacy', version: '2026-11-21', title: '个人信息保护与数据处理说明',
      summary: '收集范围、用途、保存期限、共享边界与用户权利。',
      body: '一、收集范围：邮箱、显示名、登录会话、设备标识、订单与积分账本、必要的安全审计日志。\n二、用途：身份验证、交付数字商品、反作弊与风控、客服与争议处理。\n三、最小化：不收集与上述目的无关的通讯录、相册、精确位置。\n四、共享：除法定情形或交付所必需（支付、邮件、对象存储）外不向第三方提供；外部链接由你自行决定是否访问。\n五、保存：账户存续期间保存；注销后按法定留存期删除或匿名化。\n六、权利：你可请求查询、更正、导出、删除个人信息。'
    },
    buyer: {
      code: 'buyer', version: '2026-11-21', title: '买家服务协议与数字商品交付规则',
      summary: '交付方式、许可范围、退款条件、外部链接风险与售后。',
      body: '一、交付：作品与游戏采用外部链接交付，平台在订单支付成功后发放许可并同步到桌面端；作者须保证链接在售期内有效。\n二、许可范围：除商品页另有说明，默认授予个人、非独占、不可转售的使用许可，最多 3 台设备激活。\n三、退款：未使用且支付后 7 日内可申请全额退款；已产生实质使用（累计超过 2 小时或已消耗内购/积分）不支持无理由退款；商品与描述严重不符、链接长期不可用或含恶意代码的，平台可强制退款并下架。\n四、风险提示：外部链接由作者托管，下载前请核对哈希与来源；平台不存储、不转存、不代为分发文件。\n五、售后：作者须在 7 日内响应质量问题；平台在作者失联时可介入下架与退款。'
    },
    seller: {
      code: 'seller', version: '2026-11-21', title: '创作者与卖家协议',
      summary: '发布资质、内容合规、外部链接义务、分成结算与违约责任。',
      body: '一、资质：你须年满 18 周岁或取得监护人同意，并保证对上传/链接的内容拥有完整权利或合法授权。\n二、内容合规：禁止 malware、盗版素材、仇恨与歧视、色情、赌博、侵犯隐私、规避授权、虚假宣传。\n三、外部链接：你自行托管文件并对可用性、完整性、哈希一致性负责；平台不提供存储与转存。\n四、分成：默认平台服务费 20%，创作者 80%；结算周期为交易完成且无争议后 T+7。\n五、违约：出现侵权、恶意代码、刷单、诱导站外交易或拒不履约时，平台可下架、冻结结算、追偿并移交监管。\n六、税务：你自行承担因收入产生的税费并配合平台完成必要的身份与税务核验。'
    },
    license: {
      code: 'license', version: '2026-11-21', title: '数字商品许可与桌面端激活规则',
      summary: '许可令牌、设备绑定、离线宽限、更新与吊销。',
      body: '一、许可：每个订单签发一枚许可令牌，绑定购买账户与设备指纹，默认最多 3 台设备。\n二、激活：桌面端联网激活后可离线使用 7 日，超期需重新校验；设备变更可在个人中心解绑。\n三、更新：许可覆盖同一主版本的更新；跨主版本升级是否收费以商品页为准。\n四、禁止：不得共享许可、批量注册、绕过设备校验、逆向许可协议。\n五、吊销：退款、拒付、侵权投诉成立或检测到欺诈时许可立即失效。'
    },
    refund: {
      code: 'refund', version: '2026-11-21', title: '退款、争议与拒付处理规则',
      summary: '退款窗口、使用计量、争议举证、拒付后果。',
      body: '一、窗口：支付后 7 日内且未实质使用可申请无理由退款；游戏类以单次进入即视为开始使用。\n二、计量：平台以许可激活、运行时长、内购消耗与下载记录作为使用证据。\n三、争议：买卖双方须在 7 日内提交订单号、问题描述与可验证证据；平台依据日志、哈希与第三方链接状态作出处理。\n四、拒付：恶意拒付将冻结账户、吊销许可并保留追偿权利。\n五、处理时限：平台在收到完整材料后 5 个工作日内给出结论。'
    },
    game: {
      code: 'game', version: '2026-11-21', title: '游戏专区与积分经济规则',
      summary: '免费/内购/买断、积分入场、产出上限、反作弊与封禁。',
      body: '一、商品形态：游戏可分免费、内购、买断三种；内购须在商品页明示项目与价格。\n二、积分入场：不同地图与难度消耗不同积分，难度越高，人机强度、收益比例与同场人数上限越高。\n三、产出：游戏只提供适量玩法奖励，受单局上限、每日上限与难度系数约束；积分可由余额或第三方直接支付购买，但积分不能兑换余额、现金或任何外部资产。\n四、反作弊：平台校验单局时长、击杀效率、收益比例、重复结算与客户端完整性；异常对局不计收益并进入复核。\n五、封禁：刷分、脚本、篡改客户端、团伙套利可导致积分清零、账户封禁与许可吊销。\n六、未成年人：未成年人应在监护人同意与时限管理下使用。'
    },
    ip: {
      code: 'ip', version: '2026-11-21', title: '知识产权与侵权投诉规则',
      summary: '权属声明、授权链、投诉材料、下架与反通知。',
      body: '一、权属：创作者保留其作品著作权，授予平台展示、推广、交付与必要的技术处理许可。\n二、授权链：使用第三方素材、模型、字体、音乐须提供可核验授权；AI 生成内容须说明工具与人工修改程度。\n三、投诉：权利人可提交权属证明、侵权链接与联系方式，平台在 48 小时内初核并视情况先行下架。\n四、反通知：创作者可提交不侵权说明与授权证据申请恢复。\n五、重复侵权：同一创作者累计两次成立将永久关闭发布权限。'
    }
  };



  var state = {
    mode: 'loading', page: PAGE, items: [], bootstrap: null, maps: { maps: [] },
    kind: PAGE === 'games' ? 'game' : (PAGE === 'works' ? 'work' : ''),
    q: '', sort: 'featured', pricing: '', featuredOnly: false,
    user: readJSON(LS_USER, null), wallet: readJSON(LS_WALLET, null),
    library: readJSON(LS_LIBRARY, []), pendingListing: null, activeListing: null,
    authenticated: false
  };

  function readJSON(key, fallback) {
    try { var raw = localStorage.getItem(key); return raw ? JSON.parse(raw) : fallback; } catch (e) { return fallback; }
  }
  function writeJSON(key, value) {
    try { localStorage.setItem(key, JSON.stringify(value)); } catch (e) {}
  }
  function esc(value) {
    return String(value == null ? '' : value)
      .replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;')
      .replace(/"/g, '&quot;').replace(/'/g, '&#39;');
  }
  function $(sel, root) { return (root || document).querySelector(sel); }
  function $$(sel, root) { return Array.prototype.slice.call((root || document).querySelectorAll(sel)); }
  function money(cents) { return (Number(cents || 0) / 100).toFixed(cents % 100 === 0 ? 0 : 2); }
  function priceText(item) {
    if (item.pricing_model === 'free') return '免费';
    if (item.pricing_model === 'iap') return '免费 + 内购';
    return '¥' + money(item.price_cents);
  }
  function priceClass(item) { return item.pricing_model === 'free' ? ' eco-price--free' : ''; }
  function badge(item) {
    if (item.pricing_model === 'free') return '<span class="eco-badge eco-badge--free">免费</span>';
    if (item.pricing_model === 'iap') return '<span class="eco-badge eco-badge--iap">内购</span>';
    return '<span class="eco-badge eco-badge--paid">买断</span>';
  }
  function cover(style, glyph) {
    return '<div class="eco-cover eco-cover--' + esc(style || 'aurora') + '"><div class="eco-cover__glyph">' + esc(glyph || 'M') + '</div>';
  }
  function toast(message) {
    var node = $('[data-eco-toast]');
    if (!node) {
      node = document.createElement('div');
      node.className = 'eco-toast';
      node.setAttribute('data-eco-toast', '');
      node.setAttribute('role', 'status');
      document.body.appendChild(node);
    }
    node.textContent = message;
    node.setAttribute('data-show', 'true');
    clearTimeout(node._timer);
    node._timer = setTimeout(function () { node.setAttribute('data-show', 'false'); }, 2600);
  }
  var csrfToken = '';

  // 写接口需要 X-CSRF-Token；token 只能从 /auth/refresh 的 JSON 里取（cookie 是 HttpOnly）。
  // 缓存到内存，遇到 CSRF_REQUIRED 立即失效并重取一次，避免会话轮换后整页刷新。
  function primeCsrf(force) {
    if (csrfToken && !force) return Promise.resolve(csrfToken);
    return fetch('/api/v1/auth/refresh', {
      method: 'POST', credentials: 'same-origin', headers: { 'accept': 'application/json' }
    }).then(function (response) {
      if (!response.ok) return '';
      return response.json().then(function (data) {
        csrfToken = (data && data.csrf_token) || '';
        return csrfToken;
      });
    }).catch(function () { return ''; });
  }

  function send(path, options) {
    var controller = typeof AbortController === 'function' ? new AbortController() : null;
    var timer = setTimeout(function () { if (controller) controller.abort(); }, 5000);
    options.credentials = 'same-origin';
    options.headers = Object.assign({ 'accept': 'application/json' }, options.headers || {});
    if (options.body && !options.headers['content-type']) options.headers['content-type'] = 'application/json';
    if (controller) options.signal = controller.signal;
    return fetch(path, options).then(function (response) {
      clearTimeout(timer);
      if (!response.ok) {
        return response.text().then(function (text) {
          var detail = text;
          var code = '';
          try {
            var parsed = JSON.parse(text);
            detail = parsed.error || parsed.detail || text;
            code = parsed.code || '';
          } catch (e) {}
          var error = new Error(detail || ('HTTP ' + response.status));
          error.status = response.status;
          error.code = code;
          throw error;
        });
      }
      return response.json();
    }, function (error) {
      clearTimeout(timer);
      throw error;
    });
  }

  function api(path, options) {
    options = options || {};
    var method = String(options.method || 'GET').toUpperCase();
    if (method === 'GET' || method === 'HEAD') return send(path, options);
    return primeCsrf(false).then(function (token) {
      options.headers = Object.assign({}, options.headers || {});
      if (token) options.headers['X-CSRF-Token'] = token;
      return send(path, options).catch(function (error) {
        if (error.status !== 403 || error.code !== 'CSRF_REQUIRED') throw error;
        return primeCsrf(true).then(function (fresh) {
          if (fresh) options.headers['X-CSRF-Token'] = fresh;
          return send(path, options);
        });
      });
    });
  }

  // -------------------------------------------------------------------------
  // 启动：只读真实 API，失败时进入明确的离线空态
  // -------------------------------------------------------------------------
  function boot() {
    bindShell();
    Promise.all([
      api('/api/eco/bootstrap'),
      api('/api/eco/catalog?page_size=60'),
      api('/api/eco/games/maps').catch(function () { return { maps: [] }; })
    ]).then(function (result) {
      state.mode = 'live';
      state.bootstrap = result[0];
      state.items = ((result[1] && result[1].items) || []).map(normalizeItem);
      state.maps = result[2] || { maps: [] };
      afterData();
    }).catch(function () {
      // 正式环境没有假数据回退：静态打开或后端未启动时，
      // 目录显示明确的不可用状态，而不是用演示商品填充货架。
      state.mode = 'offline';
      state.items = [];
      state.maps = { maps: [] };
      state.bootstrap = null;
      afterData();
    });
  }


  function afterData() {
    loadSiteSession();
    renderMode();
    renderStats();
    renderOrbit();
    renderFilters();
    renderFeatured();
    renderGrid();
    renderGameTiers();
    renderEconomy();
    renderAgreements();
    renderAuthState();
    bindToolbar();
    observeReveal();
    if (PAGE === 'works') {
      var deepWork = new URLSearchParams(location.search).get('work');
      if (deepWork) setTimeout(function () { openListing(deepWork); }, 120);
    }
  }

  // -------------------------------------------------------------------------
  // 渲染
  // -------------------------------------------------------------------------
  function loadSiteSession() {
    api('/api/v1/auth/session').then(function (data) {
      if (data && data.authenticated && data.user) {
        state.authenticated = true;
        state.user = {
          email: data.user.email || '',
          name: data.user.display_name || data.user.email || '官网用户',
          real: true
        };
        renderAuthState();
      }
    }).catch(function () { /* 静态预览没有会话接口，保持访客态 */ });
  }

  function renderMode() {
    var node = $('[data-eco-mode]');
    if (!node) return;
    node.setAttribute('data-mode', state.mode);
    node.innerHTML = '<i></i>' + (state.mode === 'live'
      ? '实时数据 · /api/eco'
      : '目录需要后端运行 · 请通过部署包启动');
  }

  function renderStats() {
    var host = $('[data-eco-stats]');
    if (!host || !state.bootstrap) return;
    var stats = state.bootstrap.stats || {};
    if (state.page === 'games' || state.page === 'works') {
      stats = { listings: stats.listings || 0 };
    }
    host.innerHTML = [
      ['目录条目', stats.listings || 0],
      ['创作者分成', Math.round((state.bootstrap.economy.creator_share_bps || 8000) / 100) + '%'],
      ['平台服务费', Math.round((state.bootstrap.economy.platform_commission_bps || 2000) / 100) + '%']
    ].map(function (pair) {
      return '<div class="eco-stat"><div class="eco-stat__num">' + esc(pair[1]) + '</div><div class="eco-stat__label">' + esc(pair[0]) + '</div></div>';
    }).join('');
  }

  function renderOrbit() {
    var host = $('[data-eco-orbit]');
    if (!host) return;
    var kinds = (state.bootstrap && state.bootstrap.kinds) || [];
    var nodes = kinds.filter(function (k) { return k.count > 0; }).slice(0, 10);
    if (!nodes.length) return;
    var cx = 230, cy = 230, radius = 160;
    var svg = '<svg viewBox="0 0 460 460" role="img" aria-label="生态分类图谱">'
      + '<defs><radialGradient id="ecoCore" cx="38%" cy="32%"><stop offset="0" stop-color="#93C5FD"/><stop offset="0.55" stop-color="#60A5FA"/><stop offset="1" stop-color="#1A56DB"/></radialGradient></defs>'
      + '<circle class="eco-orbit__ring" cx="230" cy="230" r="160"/>'
      + '<circle class="eco-orbit__ring eco-orbit__ring--dash" cx="230" cy="230" r="112"/>'
      + '<circle class="eco-orbit__ring" cx="230" cy="230" r="66" opacity="0.5"/>'
      + '<circle class="eco-orbit__core" cx="230" cy="230" r="46"/>'
      + '<text x="230" y="236" text-anchor="middle" fill="#061326" font-size="13" font-family="serif" font-weight="700">M</text>';
    nodes.forEach(function (node, index) {
      var angle = (Math.PI * 2 * index / nodes.length) - Math.PI / 2;
      var x = cx + Math.cos(angle) * radius;
      var y = cy + Math.sin(angle) * radius;
      var label = (node.label || node.code) + ' ' + (node.count || 0);
      svg += '<g class="eco-orbit__node" data-eco-jump="' + esc(node.code) + '" role="button" tabindex="0" aria-label="' + esc(label) + '">'
        + '<circle cx="' + x.toFixed(1) + '" cy="' + y.toFixed(1) + '" r="26"/>'
        + '<text x="' + x.toFixed(1) + '" y="' + (y + 4).toFixed(1) + '">' + esc(node.label || node.code) + '</text></g>';
    });
    svg += '</svg><div class="eco-orbit__caption">SKILLS · TOOLS · PLUGINS · PROMPTS · THEMES · AGENTS</div>';
    host.innerHTML = svg;
    $$('[data-eco-jump]', host).forEach(function (node) {
      function jump() {
        var kind = node.getAttribute('data-eco-jump');
        state.kind = kind;
        state.featuredOnly = false;
        renderFilters();
        renderGrid();
        var target = $('#ecoGrid');
        if (target) target.scrollIntoView({ behavior: 'smooth', block: 'start' });
      }
      node.addEventListener('click', jump);
      node.addEventListener('keydown', function (event) {
        if (event.key === 'Enter' || event.key === ' ') { event.preventDefault(); jump(); }
      });
    });
  }

  function renderFilters() {
    var host = $('[data-eco-filters]');
    if (!host) return;
    var kinds = (state.bootstrap && state.bootstrap.kinds) || [];
    var all = { code: '', label: '全部', count: state.items.length };
    host.innerHTML = [all].concat(kinds).map(function (kind) {
      var selected = state.kind === kind.code;
      return '<button class="eco-chip" type="button" aria-pressed="' + selected + '" data-eco-kind="' + esc(kind.code) + '">'
        + esc(kind.label) + ' <small>' + (kind.count || 0) + '</small></button>';
    }).join('');
    $$('[data-eco-kind]', host).forEach(function (button) {
      button.addEventListener('click', function () {
        state.kind = button.getAttribute('data-eco-kind') || '';
        renderFilters();
        renderGrid();
      });
    });
  }

  function normalizeItem(item) {
    if (!item) return item;
    if (!item.seller && (item.creator_name || item.creator_id)) {
      item.seller = { id: item.creator_id || '', name: item.creator_name || '' };
    }
    return item;
  }

  function filtered() {
    return state.items.filter(function (item) {
      if (state.kind && item.kind !== state.kind) return false;
      if (state.page === 'games' && item.kind !== 'game') return false;
      if (state.page === 'works' && item.kind !== 'work') return false;
      if (state.pricing && item.pricing_model !== state.pricing) return false;
      if (state.featuredOnly && !item.featured) return false;
      if (state.q) {
        var hay = (item.title + ' ' + item.summary + ' ' + (item.tags || []).join(' ')).toLowerCase();
        if (hay.indexOf(state.q.toLowerCase()) < 0) return false;
      }
      return true;
    }).sort(function (a, b) {
      if (state.sort === 'price_asc') return a.price_cents - b.price_cents;
      if (state.sort === 'price_desc') return b.price_cents - a.price_cents;
      if (state.sort === 'newest') return String(b.id).localeCompare(String(a.id));
      return (b.featured ? 1 : 0) - (a.featured ? 1 : 0) || String(a.title || '').localeCompare(String(b.title || ''), 'zh-CN');
    });
  }

  function card(item, wide) {
    var glyph = (item.kind_label || KIND_LABELS[item.kind] || 'M').slice(0, 1);
    return '<article class="eco-card' + (wide ? ' eco-card--wide' : '') + '" tabindex="0" role="button" data-eco-open="' + esc(item.id) + '" aria-label="查看 ' + esc(item.title) + '">'
      + cover(item.cover_style, glyph)
      + '<div class="eco-cover__tag">' + badge(item) + '</div>'
      + '</div><div class="eco-card__body">'
      + '<div class="eco-card__meta"><span>' + esc(item.kind_label || KIND_LABELS[item.kind] || item.kind) + '</span><span>v' + esc(item.version || '1.0.0') + '</span></div>'
      + '<h3 class="eco-card__title">' + esc(item.title) + '</h3>'
      + '<p class="eco-card__summary">' + esc(item.summary) + '</p>'
      + '<div class="eco-card__tags">' + (item.tags || []).slice(0, 3).map(function (tag) { return '<span class="eco-tag">' + esc(tag) + '</span>'; }).join('') + '</div>'
      + '<div class="eco-card__foot"><span class="eco-price' + priceClass(item) + '">' + esc(priceText(item)) + '</span>'
      + '<span class="eco-rating">查看交付 →</span></div>'
      + '</div></article>';
  }

  function renderFeatured() {
    var section = $('[data-eco-featured-section]');
    var host = $('[data-eco-featured]');
    if (!section || !host) return;
    var items = (state.bootstrap && state.bootstrap.featured) || [];
    if (!items.length) { section.hidden = true; return; }
    section.hidden = false;
    host.innerHTML = items.slice(0, 6).map(function (item, index) { return card(item, index === 0 || index === 3); }).join('');
    bindOpen(host);
  }

  function renderGrid() {
    var host = $('[data-eco-grid]');
    if (!host) return;
    var items = filtered();
    if (!items.length) {
      host.innerHTML = state.page === 'games'
        ? '<div class="eco-empty"><strong>玩家市集还没有上架游戏</strong>官方游戏在上一节；玩家可以发布免费、内购或买断作品，链接由作者托管。</div>'
        : '<div class="eco-empty"><strong>没有符合条件的作品</strong>换个分类或清空搜索；没有真实目录时就保持空态。</div>';
      return;
    }
    host.innerHTML = items.map(function (item, index) { return card(item, index === 0 && PAGE === 'market'); }).join('');
    bindOpen(host);
  }

  function bindOpen(root) {
    $$('[data-eco-open]', root).forEach(function (node) {
      function open() { openListing(node.getAttribute('data-eco-open')); }
      node.addEventListener('click', open);
      node.addEventListener('keydown', function (event) {
        if (event.key === 'Enter' || event.key === ' ') { event.preventDefault(); open(); }
      });
    });
  }

  function renderGameTiers() {
    var host = $('[data-eco-tiers]');
    if (!host) return;
    var maps = state.maps.maps || [];
    host.innerHTML = maps.map(function (map) {
      return '<div style="margin-bottom:18px">'
        + '<div class="eco-kicker" style="margin-bottom:10px">' + esc(map.name) + '</div>'
        + '<div class="eco-tier-list">' + (map.tiers || []).map(function (tier) {
          return '<div class="eco-tier">'
            + '<div class="eco-tier__name">' + esc(tier.name) + '<small>' + esc(tier.tier.toUpperCase()) + '</small></div>'
            + '<div class="eco-tier__stats">'
            + '<span class="eco-tier__stat">人机伤害 <b>' + Math.round(tier.bot_damage_bp / 100) + '%</b></span>'
            + '<span class="eco-tier__stat">收益系数 <b>' + (tier.payout_bp / 10000).toFixed(2) + '×</b></span>'
            + '<span class="eco-tier__stat">同场人数 <b>' + esc(tier.max_players) + '</b></span>'
            + '</div>'
            + '<div class="eco-tier__cost">' + (tier.entry_points ? esc(tier.entry_points) + ' 积分' : '免费') + '</div>'
            + '</div>';
        }).join('') + '</div></div>';
    }).join('');
  }

  function renderEconomy() {
    var host = $('[data-eco-economy]');
    if (!host || !state.bootstrap) return;
    var eco = state.bootstrap.economy || {};
    var rights = state.bootstrap.rights || {};
    var perCny = Number(eco.points_per_cny || 100);
    var c2p = Number(eco.credits_to_points == null ? 1 : eco.credits_to_points);
    var pointsForOneYuan = Math.floor(perCny * c2p);
    var minCredits = Number(eco.exchange_min_credits_cents || 100);
    var capCredits = Number(eco.daily_exchange_cap_credits_cents || 50000);
    var gameCap = Number(eco.game_daily_earn_cap_points || 3000);
    var runMul = Number(eco.game_max_points_per_run_multiplier || 1);
    var runFlat = Number(eco.game_max_points_per_run_flat || 200);
    host.innerHTML = ''
      + '<div class="eco-rule-card"><h3>单向经济，规则透明</h3>'
      + '<p>余额或第三方直接支付可以买入积分；积分不能兑换余额、现金或任何外部资产。每次购买都写账本，并受最小额、笔数与每日上限约束。参数由后台单一真源下发，页面不写死。</p>'
      + '<div class="eco-rate"><span>¥1.00 → 积分</span><b>' + pointsForOneYuan + ' 积分</b></div>'
      + '<div class="eco-rate"><span>积分 → 余额/现金</span><b>不可兑换</b></div>'
      + '<div class="eco-rate"><span>最小购买 / 每日笔数</span><b>¥' + (minCredits / 100).toFixed(2) + ' · ' + esc(eco.exchange_daily_operations || 20) + ' 笔</b></div>'
      + '<div class="eco-rate"><span>每账户每日购买上限</span><b>¥' + (capCredits / 100).toFixed(2) + '</b></div>'
      + '<div class="eco-rate"><span>平台服务费 / 创作者分成</span><b>' + Math.round((eco.platform_commission_bps || 2000) / 100) + '% / ' + Math.round((eco.creator_share_bps || 8000) / 100) + '%</b></div>'
      + '<div class="eco-rate"><span>结算周期</span><b>T+' + esc(rights.settlement_days || 7) + '</b></div></div>'
      + '<div class="eco-rule-card"><h3>反作弊先于收益</h3>'
      + '<p>服务端校验对局令牌、单局时长、击杀效率、战利品比例、重复结算与客户端完整性；异常对局不计收益，并进入人工复核。</p>'
      + '<div class="eco-rate"><span>单局收益上限</span><b>入场积分 × ' + runMul + ' + ' + runFlat + '</b></div>'
      + '<div class="eco-rate"><span>每日产出上限</span><b>' + gameCap + ' 积分</b></div>'
      + '<div class="eco-rate"><span>最短计收益时长 / 击杀效率</span><b>' + esc(eco.game_min_duration_seconds || 60) + ' 秒 / ' + esc(eco.game_max_kill_rate_per_min || 10) + ' 次每分钟</b></div>'
      + '<div class="eco-rate"><span>退款窗口</span><b>' + esc(rights.refund_window_days || 7) + ' 天 / 未实质使用</b></div></div>';
  }

  function renderAgreements() {
    var host = $('[data-eco-agreements]');
    if (!host) return;
    var list = [];
    var seen = {};
    var groups = (state.bootstrap && state.bootstrap.agreements) || {};
    Object.keys(groups).forEach(function (context) {
      (groups[context] || []).forEach(function (item) {
        if (seen[item.code]) return;
        seen[item.code] = true;
        list.push(item);
      });
    });
    if (!list.length) list = Object.keys(FALLBACK_AGREEMENTS).map(function (code) { return FALLBACK_AGREEMENTS[code]; });
    host.innerHTML = list.map(function (item) {
      var full = FALLBACK_AGREEMENTS[item.code];
      var body = (full && full.body) || item.body || item.summary || '';
      return '<details class="eco-agreement" id="agreement-' + esc(item.code) + '">'
        + '<summary class="eco-agreement__head"><span class="eco-agreement__code">' + esc(item.code.toUpperCase()) + '</span>'
        + '<span><h3>' + esc(item.title) + '</h3><p>' + esc(item.summary || '') + '</p></span></summary>'
        + '<div class="eco-agreement__body">' + esc(body)
        + '<div class="eco-agreement__meta"><span>版本 ' + esc(item.version) + '</span><span>生效 2026-11-21</span><span>购买 / 发布 / 进入游戏前必须同意</span></div>'
        + '</div></details>';
    }).join('');
  }

  function openHashAgreement() {
    var id = (location.hash || '').replace('#', '');
    if (!id || id.indexOf('agreement-') !== 0) return;
    var node = document.getElementById(id);
    if (!node) return;
    if (node.tagName === 'DETAILS') node.open = true;
    setTimeout(function () { node.scrollIntoView({ behavior: 'smooth', block: 'start' }); }, 60);
  }

  function renderAuthState() {    var host = $('[data-eco-auth]');
    if (!host) return;
    if (state.user) {
      host.innerHTML = '<button class="eco-user" type="button" data-eco-account>'
        + '<span class="eco-user__avatar">' + esc((state.user.name || state.user.email || 'M').slice(0, 1).toUpperCase()) + '</span>'
        + '<span>' + esc(state.user.name || state.user.email) + '</span></button>';
      $('[data-eco-account]', host).addEventListener('click', openAccount);
    } else {
      host.innerHTML = '<button class="eco-btn eco-btn--sm eco-btn--ghost" type="button" data-eco-login>登录 / 注册</button>';
      $('[data-eco-login]', host).addEventListener('click', openAccount);
    }
    var walletHost = $('[data-eco-wallet]');
    if (walletHost) {
      if (state.user && state.user.real) {
        walletHost.textContent = '钱包加载中…';
        api('/api/eco/wallet').then(function (data) {
          walletHost.textContent = (data.points || 0) + ' 积分 · 余额 ¥' + money(data.credits_cents || 0);
        }).catch(function () {
          walletHost.textContent = '钱包暂不可用';
        });
      } else {
        walletHost.textContent = '登录后查看钱包';
      }
    }
  }

  // -------------------------------------------------------------------------
  // 弹层：详情、购买、账户、钱包、创作者
  // -------------------------------------------------------------------------
  function modal(title, html, options) {
    var existing = $('[data-eco-modal]');
    if (existing) existing.parentNode.removeChild(existing);
    var node = document.createElement('div');
    node.className = 'eco-modal';
    node.setAttribute('data-eco-modal', '');
    node.setAttribute('data-open', 'true');
    node.innerHTML = '<div class="eco-modal__panel' + (options && options.narrow ? ' eco-modal__panel--narrow' : '') + '" role="dialog" aria-modal="true" aria-label="' + esc(title) + '">'
      + '<button class="eco-modal__close" type="button" aria-label="关闭">×</button>'
      + '<div class="eco-modal__body">' + html + '</div></div>';
    document.body.appendChild(node);
    document.body.style.overflow = 'hidden';
    function close() {
      node.setAttribute('data-open', 'false');
      document.body.style.overflow = '';
      setTimeout(function () { if (node.parentNode) node.parentNode.removeChild(node); }, 180);
    }
    $('.eco-modal__close', node).addEventListener('click', close);
    node.addEventListener('click', function (event) { if (event.target === node) close(); });
    document.addEventListener('keydown', function onKey(event) {
      if (event.key === 'Escape') { close(); document.removeEventListener('keydown', onKey); }
    });
    return { node: node, close: close };
  }

  function openListing(id) {
    var item = state.items.filter(function (entry) { return entry.id === id; })[0];
    if (!item) return;
    state.activeListing = item;
    if (item.id === 'eitem_curated_vol1' && item.kind !== 'app') {
      modal(item.title, '<h2>' + esc(item.title) + '</h2><p>作品包正在迁移至私有下载，暂时停止销售。</p>');
      return;
    }
    // catalog 不返回 external_url，详情必须走详情接口：免费商品取作者链接，收费商品服务端会清空。
    api('/api/eco/listings/' + encodeURIComponent(item.id)).then(function (detail) {
      renderListingDetail(mergeItem(item, detail));
    }).catch(function () {
      renderListingDetail(item);
    });
  }

  function mergeItem(base, detail) {
    var merged = {};
    Object.keys(base || {}).forEach(function (key) { merged[key] = base[key]; });
    Object.keys(detail || {}).forEach(function (key) { merged[key] = detail[key]; });
    return normalizeItem(merged);
  }

  function renderListingDetail(item) {
    var html = '<div class="eco-detail__cover eco-cover--' + esc(item.cover_style) + '">'
      + '<div class="eco-cover__glyph">' + esc((item.kind_label || 'M').slice(0, 1)) + '</div>'
      + '<div class="eco-cover__tag">' + badge(item) + '</div></div>'
      + '<div class="eco-detail__head"><div style="flex:1;min-width:240px">'
      + '<div class="eco-kicker">' + esc(item.kind_label || KIND_LABELS[item.kind] || item.kind) + ' · v' + esc(item.version) + '</div>'
      + '<h2 class="eco-detail__title">' + esc(item.title) + '</h2>'
      + '<p class="eco-detail__summary">' + esc(item.summary) + '</p></div>'
      + '<div class="eco-detail__price"><div class="eco-price' + priceClass(item) + '">' + esc(priceText(item)) + '</div>'
      + '<div class="eco-rating">v' + esc(item.version || '1.0.0') + ' · 目录实时读取</div></div></div>'
      + '<div class="eco-detail__section"><h4>作品说明</h4><p>' + esc(item.description || item.summary) + '</p></div>'
      + '<div class="eco-detail__section"><h4>交付与权益</h4><dl class="eco-detail__list">'
      + '<div><dt>交付方式</dt><dd>作者外部链接 · 平台不转存</dd></div>'
      + '<div><dt>许可范围</dt><dd>' + esc(licenseLabel(item.license_terms)) + '</dd></div>'
      + '<div><dt>设备数</dt><dd>最多 3 台</dd></div>'
      + '<div><dt>退款</dt><dd>7 天内未实质使用</dd></div>'
      + '<div><dt>桌面端</dt><dd>购买后自动同步安装队列</dd></div>'
      + '<div><dt>作者</dt><dd>' + esc((item.seller && item.seller.name) || '未提供') + '</dd></div>'
      + '</dl></div>'
      + (item.kind === 'game' ? gameDetail(item) : '')
      + (item.kind === 'work' ? workDetail(item) : '')
      + '<div class="eco-detail__section"><h4>标签</h4><div class="eco-card__tags">' + (item.tags || []).map(function (tag) { return '<span class="eco-tag">' + esc(tag) + '</span>'; }).join('') + '</div></div>'
      + '<div class="eco-detail__foot"><p class="eco-detail__note">外部链接由作者托管。购买前请确认链接可访问；平台在链接失效或含恶意代码时可介入下架与退款。</p>'
      + '<a class="eco-btn eco-btn--ghost" href="' + esc(item.external_url || '#') + '" target="_blank" rel="noopener noreferrer nofollow">打开作者链接</a>'
      + '<button class="eco-btn eco-btn--primary" type="button" data-eco-buy>' + (item.pricing_model === 'free' ? '免费获取' : '购买并同步') + '</button></div>';
    if (item.kind === 'app') {
      var action = item.pricing_model === 'free'
        ? '<a class="eco-btn eco-btn--primary" href="' + esc(item.external_url) + '" target="_blank" rel="noopener noreferrer">打开开源仓库</a>'
        : '<button class="eco-btn eco-btn--primary" data-eco-buy>购买应用</button>';
      html = '<h2>' + esc(item.title) + '</h2><p>' + esc(item.description || item.summary) + '</p><p>' + esc(priceText(item)) + '</p>' + action;
    }
    var view = modal(item.title, html);
    if (!$('[data-eco-buy]', view.node)) return;
    $('[data-eco-buy]', view.node).addEventListener('click', function () { openConsent(item); });
  }

  function gameDetail(item) {
    var game = item.game || {};
    var iap = (item.iap && item.iap.items) || [];
    return '<div class="eco-detail__section"><h4>游戏专区规则</h4><dl class="eco-detail__list">'
      + '<div><dt>商业模式</dt><dd>' + esc(game.monetization === 'iap' ? '免费 + 内购' : (game.monetization === 'paid' ? '买断' : '免费')) + '</dd></div>'
      + '<div><dt>适龄</dt><dd>' + esc(game.age_rating || '16+') + '</dd></div>'
      + '<div><dt>反作弊</dt><dd>' + esc(game.anti_cheat === 'server-capped' ? '服务端上限 + 异常复核' : '客户端校验') + '</dd></div>'
      + '<div><dt>积分入场</dt><dd>不同地图 / 难度消耗不同</dd></div></dl>'
      + (iap.length ? '<div class="eco-detail__section"><h4>内购项目</h4>' + iap.map(function (entry) { return '<div class="eco-rate"><span>' + esc(entry.name) + '</span><b>¥' + money(entry.price_cents) + '</b></div>'; }).join('') + '</div>' : '')
      + '</div>';
  }

  function workDetail(item) {
    var work = item.work || {};
    return '<div class="eco-detail__section"><h4>作品分区</h4><dl class="eco-detail__list">'
      + '<div><dt>体验方式</dt><dd>' + esc(work.experience === 'interactive' ? '在线交互体验' : '下载体验') + '</dd></div>'
      + '<div><dt>授权类型</dt><dd>' + esc(work.license === 'commercial' ? '可商用（按档位）' : '个人使用') + '</dd></div>'
      + '<div><dt>文件托管</dt><dd>作者外部链接</dd></div><div><dt>平台角色</dt><dd>撮合、许可、争议处理</dd></div></dl></div>';
  }

  function licenseLabel(value) {
    return ({ personal: '个人使用', team: '团队使用', commercial: '商用授权', extended: '扩展授权' })[value] || '个人使用';
  }

  function openConsent(item) {
    var agreements = agreementsFor('purchase');
    var html = '<div class="eco-kicker">购买前必须同意</div>'
      + '<h2 class="eco-detail__title" style="font-size:26px">' + esc(item.title) + '</h2>'
      + '<p class="eco-hint">以下协议与当前版本绑定；同意记录包含版本、正文哈希、时间与上下文，可在后台审计。</p>'
      + '<div class="eco-agree-list">' + agreements.map(function (agreement) {
        return '<label class="eco-agree"><input type="checkbox" data-eco-agree value="' + esc(agreement.code) + '">'
          + '<span>我已阅读并同意 <b>《' + esc(agreement.title) + '》</b>（v' + esc(agreement.version) + '）'
          + ' <a href="legal.html#agreement-' + esc(agreement.code) + '" target="_blank" rel="noopener">查看全文</a></span></label>';
      }).join('') + '</div>'
      + '<div class="eco-detail__foot"><span class="eco-price' + priceClass(item) + '">' + esc(priceText(item)) + '</span>'
      + '<div class="eco-modal__actions"><button class="eco-btn eco-btn--ghost" type="button" data-eco-cancel>取消</button>'
      + '<button class="eco-btn eco-btn--primary" type="button" data-eco-confirm disabled>同意并下单</button></div></div>';
    var view = modal('确认购买', html, { narrow: true });
    var boxes = $$('[data-eco-agree]', view.node);
    var confirm = $('[data-eco-confirm]', view.node);
    function sync() {
      confirm.disabled = !boxes.every(function (box) { return box.checked; });
    }
    boxes.forEach(function (box) { box.addEventListener('change', sync); });
    $('[data-eco-cancel]', view.node).addEventListener('click', view.close);
    confirm.addEventListener('click', function () {
      if (!state.user) {
        state.pendingListing = item;
        view.close();
        openAccount('购买需要登录：请先登录 Marguerite 账户，再继续。');
        return;
      }
      confirm.disabled = true;
      confirm.textContent = '正在创建订单…';
      purchase(item, agreements, view);
    });
  }

  function purchase(item, agreements, view) {
    api('/api/eco/orders', {
      method: 'POST',
      body: JSON.stringify({
        listing_id: item.id,
        quantity: 1,
        idempotency_key: 'web-' + Date.now() + '-' + Math.random().toString(16).slice(2, 8),
        agreements: agreements.map(function (a) { return { code: a.code, version: a.version }; })
      })
    }).then(function (orderResult) {
      var order = orderResult.order || orderResult;
      if (order.status === 'paid') {
        view.close();
        showReceipt(item, orderResult.entitlement);
        return null;
      }
      function payWith(provider) {
        return api('/api/eco/orders/' + encodeURIComponent(order.id) + '/pay', {
          method: 'POST', body: JSON.stringify({ provider: provider })
        });
      }
      // 先走生态余额；余额不足时才看服务端是否开放沙箱（生产默认不开放）。
      // 不再无条件发 provider:'sandbox'——那在生产会被 403，用户只看到「下单失败」。
      return payWith('wallet').catch(function (error) {
        if (error.status !== 402) throw error;
        return api('/api/store/catalog').then(function (catalog) {
          var payments = (catalog && catalog.payments) || {};
          if (!payments.sandbox) {
            throw new Error('该商品仅支持生态余额支付，当前余额不足：请先在积分面板用余额或第三方支付购买积分。');
          }
          return payWith('sandbox');
        });
      }).then(function (payResult) {
        view.close();
        showReceipt(item, payResult.entitlement);
      });
    }).catch(function (error) {
      view.close();
      if (error.status === 401) {
        toast('请先登录账户中心，再继续购买');
        openAccount('购买需要登录 Marguerite 账户。');
      } else if (error.status === 428) {
        toast('协议版本已更新，请刷新后重新确认');
      } else {
        toast('下单失败：' + (error.message || '网络错误'));
      }
    });
  }

  function showReceipt(item, entitlement) {
    entitlement = entitlement || {};
    var plan = entitlement.install_plan || {};
    if (item.kind === 'app') {
      modal('应用下载', '<h2>' + esc(item.title) + '</h2><a class="eco-btn eco-btn--primary" href="/api/eco/listings/' + encodeURIComponent(item.id) + '/download">下载已购应用</a>');
      return;
    }
    var html = '<div class="eco-kicker">订单已完成</div>'
      + '<h2 class="eco-detail__title" style="font-size:26px">已加入你的桌面端</h2>'
      + '<p class="eco-hint">许可已签发。桌面端下次同步会自动下载、安装并启用。</p>'
      + '<dl class="eco-detail__list" style="margin-top:18px">'
      + '<div><dt>作品</dt><dd>' + esc(item.title) + '</dd></div>'
      + '<div><dt>许可</dt><dd style="font-family:var(--eco-mono);font-size:11px">' + esc(entitlement.license_key || '—') + '</dd></div>'
      + '<div><dt>模式</dt><dd>' + esc(plan.mode === 'install' ? '自动安装并启用' : '加入作品库 / 启动外部链接') + '</dd></div>'
      + '<div><dt>命令</dt><dd style="font-family:var(--eco-mono);font-size:11px">' + esc(plan.desktop_command || '—') + '</dd></div>'
      + '</dl>'
      + '<div class="eco-detail__foot"><span class="eco-hint">平台不存储文件；安装源为作者外部链接。</span>'
      + '<div class="eco-modal__actions"><button class="eco-btn eco-btn--ghost" type="button" data-eco-close>关闭</button>'
      + '<button class="eco-btn eco-btn--primary" type="button" data-eco-sync>同步到桌面端</button></div></div>';
    var view = modal('交付完成', html, { narrow: true });
    $('[data-eco-close]', view.node).addEventListener('click', view.close);
    $('[data-eco-sync]', view.node).addEventListener('click', function () { syncDesktop(view); });
  }

  function syncDesktop(view) {
    api('/api/eco/desktop/sync').then(function (data) {
      var count = (data.install_queue || []).length;
      view.close();
      toast('已同步 ' + count + ' 项到桌面端安装队列');
    }).catch(function () {
      toast('同步失败，请确认桌面端已登录同一账户');
    });
  }

  function openRealAccount() {
    var html = '<div class="eco-kicker">官网账户</div>'
      + '<h2 class="eco-detail__title" style="font-size:26px">' + esc(state.user.name || state.user.email) + '</h2>'
      + '<p class="eco-hint">' + esc(state.user.email) + ' · 已登录官网账户，购买会签发真实许可并写入服务端账本。</p>'
      + '<div class="eco-detail__section" data-eco-real-library><h4>我的作品库</h4><p class="eco-hint">正在读取…</p></div>'
      + '<div class="eco-modal__actions" style="margin-top:20px">'
      + '<a class="eco-btn eco-btn--ghost" href="/account/">个人中心</a>'
      + '<button class="eco-btn eco-btn--ghost" type="button" data-eco-wallet-open>积分与兑换</button>'
      + '<button class="eco-btn eco-btn--primary" type="button" data-eco-close>关闭</button></div>';
    var view = modal('账户', html, { narrow: true });
    $('[data-eco-close]', view.node).addEventListener('click', view.close);
    $('[data-eco-wallet-open]', view.node).addEventListener('click', function () { view.close(); openWallet(); });
    Promise.all([api('/api/eco/purchases'), api('/api/eco/wallet')]).then(function (result) {
      var items = (result[0] && result[0].items) || [];
      var wallet = result[1] || {};
      var host = $('[data-eco-real-library]', view.node);
      if (!host) return;
      host.innerHTML = '<h4>我的作品库</h4>'
        + (items.length ? items.map(function (item) {
          if (item.kind === 'app' && item.status === 'active') return '<div class="eco-rate"><span>' + esc(item.title) + '</span><a href="/api/eco/listings/' + encodeURIComponent(item.listing_id) + '/download">下载应用</a></div>';
          return '<div class="eco-rate"><span>' + esc(item.title) + ' · ' + esc(item.status) + '</span><b>' + esc(KIND_LABELS[item.kind] || item.kind) + '</b></div>';
        }).join('') : '<p class="eco-hint">还没有作品。购买后会出现在这里，并同步到桌面端安装队列。</p>')
        + '<div class="eco-rate" style="margin-top:10px"><span>积分 / 余额</span><b>' + (wallet.points || 0) + ' · ¥' + money(wallet.credits_cents || 0) + '</b></div>';
    }).catch(function () {
      var host = $('[data-eco-real-library]', view.node);
      if (host) host.innerHTML = '<h4>我的作品库</h4><p class="eco-hint">读取失败；请确认服务端已启动并已登录。</p>';
    });
  }

  function openAccount(hint) {
    if (state.user && state.user.real) {
      openRealAccount();
      return;
    }
    // 正式环境：账户一律走官网账户中心（注册时强制同意协议），
    // 不再提供仅存于本浏览器的预览账户。
    var agreements = agreementsFor('register');
    var html = '<div class="eco-kicker">登录 / 注册</div>'
      + '<h2 class="eco-detail__title" style="font-size:26px">先把身份与规则说清楚</h2>'
      + (hint ? '<p class="eco-hint">' + esc(hint) + '</p>' : '')
      + '<p class="eco-hint">购买、发布与进入积分游戏都需要 Marguerite 账户。注册时须同意《账户与平台使用协议》与《个人信息保护说明》；购买前还会逐项确认买家、许可、退款与知识产权协议。</p>'
      + '<div class="eco-agree-list">' + agreements.map(function (agreement) {
        return '<label class="eco-agree"><input type="checkbox" data-eco-register-agree value="' + esc(agreement.code) + '" disabled>'
          + '<span>《' + esc(agreement.title) + '》将在账户中心注册时必须同意'
          + ' · <a href="legal.html#agreement-' + esc(agreement.code) + '" target="_blank" rel="noopener">先读全文</a></span></label>';
      }).join('') + '</div>'
      + '<div class="eco-modal__actions">'
      + '<a class="eco-btn eco-btn--primary" href="/account/?mode=register">去账户中心注册</a>'
      + '<a class="eco-btn eco-btn--ghost" href="/account/?mode=login">已有账户，直接登录</a></div>';
    var view = modal('登录 / 注册', html, { narrow: true });
  }

  function openWallet() {
    // 正式钱包：一律读服务端账本；未登录引导到账户中心。
    if (!state.user || !state.user.real) {
      openAccount('查看积分与余额需要登录 Marguerite 账户。');
      return;
    }
    var view = modal('购买积分', '<div class="eco-detail__section"><h4>服务端钱包</h4><p class="eco-hint">正在读取账本…</p></div>', { narrow: true });
    api('/api/eco/wallet').then(function (wallet) {
      var rates = wallet.rates || {};
      var perCny = Number(rates.points_per_cny || 100);
      var c2p = Number(rates.credits_to_points == null ? 1 : rates.credits_to_points);
      var pointsForOneYuan = Math.floor(perCny * c2p);
      var minCredits = Number(rates.exchange_min_credits_cents || 100);
      var capCredits = Number(rates.daily_exchange_cap_credits_cents || 50000);
      var walletHint = '积分只能单向买入：¥1.00 → ' + pointsForOneYuan + ' 积分。积分不能兑换余额、现金或外部资产；购买受最小额、笔数与每日上限约束。';
      var html = '<div class="eco-kicker">积分 · 单向购买</div>'
        + '<h2 class="eco-detail__title" style="font-size:26px">' + (wallet.points || 0) + ' 积分 · ¥' + money(wallet.credits_cents || 0) + '</h2>'
        + '<p class="eco-hint">' + esc(walletHint) + '</p>'
        + '<div class="eco-form" style="margin-top:16px">'
        + '<div class="eco-field"><label>支付方式</label><select data-eco-topup-method>'
        + '<option value="balance">账户余额</option><option value="third_party" disabled>第三方直付（通道未配置）</option></select></div>'
        + '<div class="eco-field"><label>购买金额（元，最少 ¥' + (minCredits / 100).toFixed(2) + '）</label><input type="number" min="' + (minCredits / 100).toFixed(2) + '" step="0.01" value="' + (minCredits / 100).toFixed(2) + '" data-eco-topup-amount></div>'
        + '<p class="eco-hint" data-eco-topup-preview>预计到账 ' + pointsForOneYuan + ' 积分；每日上限 ¥' + (capCredits / 100).toFixed(2) + '。</p>'
        + '<div class="eco-modal__actions"><button class="eco-btn eco-btn--primary" type="button" data-eco-topup>用余额购买积分</button></div></div>'
        + '<div class="eco-detail__section"><h4>最近账本</h4>' + (wallet.ledger || []).slice(0, 8).map(function (entry) {
          return '<div class="eco-rate"><span>' + esc(entry.note || entry.kind) + '</span><b>' + (entry.points_delta ? (entry.points_delta > 0 ? '+' : '') + entry.points_delta + ' 积分' : (entry.credits_delta_cents > 0 ? '+' : '') + '¥' + money(entry.credits_delta_cents)) + '</b></div>';
        }).join('') + '</div>';
      var node = view.node;
      $('.eco-modal__body', node).innerHTML = html;
      var amountInput = $('[data-eco-topup-amount]', node);
      var preview = $('[data-eco-topup-preview]', node);
      amountInput.addEventListener('input', function () {
        var cents = Math.round(Number(amountInput.value || 0) * 100);
        preview.textContent = '预计到账 ' + Math.floor(cents * perCny * c2p / 100) + ' 积分；每日上限 ¥' + (capCredits / 100).toFixed(2) + '。';
      });
      $('[data-eco-topup]', node).addEventListener('click', function () {
        var method = $('[data-eco-topup-method]', node).value;
        var cents = Math.round(Number(amountInput.value || 0) * 100);
        if (method !== 'balance') { toast('第三方直付通道尚未配置；当前不会创建订单，也不会显示虚假成功。'); return; }
        if (!cents || cents < minCredits) { toast('购买金额不能低于 ¥' + (minCredits / 100).toFixed(2)); return; }
        api('/api/eco/wallet/exchange', {
          method: 'POST',
          body: JSON.stringify({ direction: 'credits_to_points', amount: cents, idempotency_key: 'web-' + Date.now() + '-' + Math.random().toString(36).slice(2, 8) })
        }).then(function (result) {
          view.close(); toast('购买成功：+' + (result.received_points || 0) + ' 积分'); openWallet();
        }).catch(function (error) { toast(error.message || '购买失败'); });
      });
    }).catch(function (error) {
      view.close();
      toast('钱包读取失败：' + (error.message || '请先登录'));
    });
  }

  function openCreator() {
    var html = '<div class="eco-kicker">创作者入驻</div>'
      + '<h2 class="eco-detail__title" style="font-size:26px">把你的能力挂上货架</h2>'
      + '<p class="eco-hint">平台不存储文件：你只需填写外部链接与哈希。上架前须同意创作者协议；审核通过后 T+7 结算，默认分成 80%。</p>'
      + '<form class="eco-form" data-eco-creator-form style="margin-top:16px">'
      + '<div class="eco-field"><label>作品名称</label><input name="title" required maxlength="80" placeholder="例如：证据链审查官"></div>'
      + '<div class="eco-field"><label>类型</label><select name="kind">' + Object.keys(KIND_LABELS).map(function (kind) { return '<option value="' + kind + '">' + KIND_LABELS[kind] + '</option>'; }).join('') + '</select></div>'
      + '<div class="eco-field"><label>价格（元，免费填 0）</label><input name="price" type="number" min="0" step="0.01" value="49"></div>'
      + '<div class="eco-field"><label>交付链接（免费应用填开源仓库，收费应用留空）</label><input name="url" type="url" placeholder="https://你的域名/作品.zip"></div>'
      + '<div class="eco-field"><label>一句话简介</label><input name="summary" required maxlength="120" placeholder="它解决什么问题"></div>'
      + '<label class="eco-agree"><input type="checkbox" data-eco-creator-agree><span>我已阅读并同意《创作者与卖家协议》《知识产权与侵权投诉规则》，并保证拥有完整权利或合法授权。</span></label>'
      + '<div class="eco-modal__actions"><button class="eco-btn eco-btn--primary" type="submit" data-eco-creator-submit disabled>提交审核</button></div>'
      + '</form>';
    var view = modal('创作者入驻', html);
    var agree = $('[data-eco-creator-agree]', view.node);
    var submit = $('[data-eco-creator-submit]', view.node);
    agree.addEventListener('change', function () { submit.disabled = !agree.checked; });
    $('[data-eco-creator-form]', view.node).addEventListener('submit', function (event) {
      event.preventDefault();
      var form = event.target;
      var price = Math.round(parseFloat(form.price.value || '0') * 100);
      var payload = {
        kind: form.kind.value, title: form.title.value.trim(), summary: form.summary.value.trim(),
        external_url: form.url.value.trim(), pricing_model: price > 0 ? 'one_time' : 'free',
        price_cents: price, agreements: agreementsFor('publish').map(function (a) { return { code: a.code, version: a.version }; })
      };
      api('/api/eco/listings', { method: 'POST', body: JSON.stringify(payload) })
        .then(function (data) { view.close(); toast('已提交审核：' + data.title); })
        .catch(function (error) { toast(error.message || '提交失败'); });
    });
  }

  function agreementsFor(context) {
    var groups = (state.bootstrap && state.bootstrap.agreements) || {};
    var list = groups[context] || [];
    if (!list.length) {
      if (context === 'register') list = [FALLBACK_AGREEMENTS.user, FALLBACK_AGREEMENTS.privacy];
      else if (context === 'publish') list = [FALLBACK_AGREEMENTS.user, FALLBACK_AGREEMENTS.seller, FALLBACK_AGREEMENTS.ip];
      else if (context === 'game') list = [FALLBACK_AGREEMENTS.user, FALLBACK_AGREEMENTS.game, FALLBACK_AGREEMENTS.buyer, FALLBACK_AGREEMENTS.refund];
      else list = [FALLBACK_AGREEMENTS.user, FALLBACK_AGREEMENTS.buyer, FALLBACK_AGREEMENTS.license, FALLBACK_AGREEMENTS.refund, FALLBACK_AGREEMENTS.ip];
    }
    return list.map(function (item) {
      var full = FALLBACK_AGREEMENTS[item.code] || {};
      return { code: item.code, version: item.version || full.version || '2026-11-21', title: item.title || full.title || item.code, summary: item.summary || full.summary || '' };
    });
  }

  // -------------------------------------------------------------------------
  // 事件与工具
  // -------------------------------------------------------------------------
  function bindShell() {
    $$('[data-eco-creator]').forEach(function (node) { node.addEventListener('click', openCreator); });
    $$('[data-eco-wallet-open]').forEach(function (node) { node.addEventListener('click', openWallet); });
    var menu = $('[data-eco-menu]');
    var mobile = $('[data-eco-mobile]');
    if (menu && mobile) menu.addEventListener('click', function () { mobile.hidden = !mobile.hidden; });
  }

  function bindToolbar() {
    var search = $('[data-eco-search]');
    if (search) {
      var timer;
      search.addEventListener('input', function () {
        clearTimeout(timer);
        timer = setTimeout(function () { state.q = search.value.trim(); renderGrid(); }, 180);
      });
    }
    var sort = $('[data-eco-sort]');
    if (sort) sort.addEventListener('change', function () { state.sort = sort.value; renderGrid(); });
    var pricing = $('[data-eco-pricing]');
    if (pricing) pricing.addEventListener('change', function () { state.pricing = pricing.value; renderGrid(); });
    var featured = $('[data-eco-featured-toggle]');
    if (featured) featured.addEventListener('click', function () {
      state.featuredOnly = !state.featuredOnly;
      featured.setAttribute('aria-pressed', String(state.featuredOnly));
      renderGrid();
    });
    $$('[data-eco-work-tab]').forEach(function (tab) {
      tab.addEventListener('click', function () {
        state.pricing = tab.getAttribute('data-eco-work-tab') || '';
        $$('[data-eco-work-tab]').forEach(function (node) {
          node.setAttribute('aria-selected', String(node === tab));
        });
        renderGrid();
      });
    });
    if (location.hash && location.hash.indexOf('#agreement-') === 0) {
      openHashAgreement();
    }
    window.addEventListener('hashchange', openHashAgreement);
    $$('[data-eco-cta]').forEach(function (node) {
      node.addEventListener('click', function (event) {
        var action = node.getAttribute('data-eco-cta');
        if (action === 'creator') { event.preventDefault(); openCreator(); }
        if (action === 'wallet') { event.preventDefault(); openWallet(); }
      });
    });
  }

  function observeReveal() {
    var nodes = $$('.eco-reveal');
    if (!('IntersectionObserver' in window)) {
      nodes.forEach(function (node) { node.classList.add('is-in'); });
      return;
    }
    var observer = new IntersectionObserver(function (entries) {
      entries.forEach(function (entry) {
        if (entry.isIntersecting) {
          entry.target.classList.add('is-in');
          entry.target.classList.remove('is-armed');
          observer.unobserve(entry.target);
        }
      });
    }, { threshold: 0.05, rootMargin: '0px 0px -40px 0px' });
    nodes.forEach(function (node) {
      observer.observe(node);
    });
  }

  window.MargueriteEco = {
    openListing: function (id) { openListing(id); },
    toast: toast,
    api: api,
    getItems: function () { return state.items.slice(); }
  };

  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', boot);
  else boot();
}());
