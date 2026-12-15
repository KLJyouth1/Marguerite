/* Marguerite website config interpreter: pure campaign/pricing core + local renderers. */
(function (root, factory) {
  'use strict';
  var api = factory();
  if (typeof module === 'object' && module.exports) module.exports = api;
  else root.MargueritePricing = api;
}(typeof globalThis !== 'undefined' ? globalThis : this, function () {
  'use strict';

  var EXPLICIT_TIME = /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d{1,3})?(?:Z|[+-]\d{2}:\d{2})$/;
  /* 档位 id 与价格来自 /api/license-tiers（后台 license_tiers.id）。
     2026-11-14 对账：页面已统一到后台口径，不再读取旧 id 或静态档位副本；
     defaultConfig() 仅保留给 Node 单测和离线渲染函数，浏览器 live 路径不调用它。 */
  var FREE_TIER_ID = 'personal_noncommercial';
  var TIER_SCOPE = {
    personal_noncommercial: 'individual',
    personal_commercial: 'individual',
    professional: 'individual',
    small_organization: 'organization',
    enterprise: 'organization'
  };

  function defaultConfig() {
    if (typeof globalThis !== 'undefined' && globalThis.MARGUERITE_SITE_CONFIG) return globalThis.MARGUERITE_SITE_CONFIG;
    if (typeof require === 'function') return require('./site-config.js');
    throw new Error('website config is not loaded');
  }

  function parseExplicitTime(value) {
    if (typeof value !== 'string' || !EXPLICIT_TIME.test(value)) {
      throw new Error('time must include an explicit Z or +/-HH:MM offset: ' + value);
    }
    var parsed = Date.parse(value);
    if (!Number.isFinite(parsed)) throw new Error('invalid time: ' + value);
    return parsed;
  }

  function scopeMatches(campaign, scope) {
    return !scope || campaign.scope.indexOf('all') >= 0 || campaign.scope.indexOf(scope) >= 0;
  }

  function campaignComparator(a, b) {
    var ap = Number.isFinite(Number(a.priority)) ? Number(a.priority) : 0;
    var bp = Number.isFinite(Number(b.priority)) ? Number(b.priority) : 0;
    if (ap !== bp) return bp - ap;
    var newest = parseExplicitTime(b.start) - parseExplicitTime(a.start);
    if (newest) return newest;
    return a.id < b.id ? -1 : (a.id > b.id ? 1 : 0);
  }

  /* 纯函数：只使用调用方传入的 at/page/scope；窗口为 [start,end]，不读取网络或本地时区。 */
  function activeCampaigns(request, suppliedConfig) {
    var config = suppliedConfig || defaultConfig();
    var at = parseExplicitTime(request.at);
    return config.campaigns.filter(function (campaign) {
      return at >= parseExplicitTime(campaign.start) && at <= parseExplicitTime(campaign.end) &&
        campaign.visible_pages.indexOf(request.page) >= 0 && scopeMatches(campaign, request.scope);
    }).sort(campaignComparator);
  }

  function toCents(value) { return Math.round(Number(value) * 100); }
  function fromCents(value) { return value / 100; }
  function applyDiscount(priceCents, campaign) {
    var discount = campaign.discount;
    if (discount.type === 'override') return toCents(discount.value);
    if (discount.type === 'percent') return Math.round(priceCents * (100 - Number(discount.value)) / 100);
    if (discount.type === 'amount') return Math.max(0, priceCents - toCents(discount.value));
    throw new Error('unknown discount type: ' + discount.type);
  }

  /*
    价格规则：个人非商用档永久免费且直接返回，不受活动影响。
    其余档先按 at/page/scope 过滤；priority 数字大者优先，同优先级取较晚 start，再取 id 字典序。
    stackable=true 按序折上折；false 只取相对标价有效价最低的一项。
    两类同时命中时比较“可叠加组合”与“最佳不可叠加单项”，较低者生效，同价选可叠加组合。
  */
  function resolveTierPrice(request, suppliedConfig) {
    var config = suppliedConfig || defaultConfig();
    var tier = config.licenseTiers.find(function (item) { return item.id === request.tierId; });
    if (!tier) throw new Error('unknown license tier: ' + request.tierId);
    if (tier.id === FREE_TIER_ID) {
      return { listPrice: 0, effectivePrice: 0, appliedCampaigns: [], reason: 'permanent_free_tier' };
    }
    /* 后台 price 为 null 表示「价格待定」：不按 0 处理，也不参与折扣计算。 */
    if (tier.price == null) {
      return { listPrice: null, effectivePrice: null, appliedCampaigns: [], reason: 'price_pending' };
    }
    var listCents = toCents(tier.price);
    var scope = TIER_SCOPE[tier.id];
    var candidates = activeCampaigns({ at: request.at, page: request.page, scope: scope }, config)
      .filter(function (campaign) { return campaign.discount && typeof campaign.discount === 'object'; });
    var stackable = candidates.filter(function (campaign) { return campaign.stackable; });
    var singles = candidates.filter(function (campaign) { return !campaign.stackable; });
    var bestSingle = null;
    var bestSingleCents = listCents;
    singles.forEach(function (campaign) {
      var candidate = applyDiscount(listCents, campaign);
      if (bestSingle === null || candidate < bestSingleCents) {
        bestSingle = campaign;
        bestSingleCents = candidate;
      }
    });
    var stackCents = listCents;
    stackable.forEach(function (campaign) { stackCents = applyDiscount(stackCents, campaign); });
    var selected = [];
    var effectiveCents = listCents;
    var reason = 'no_eligible_campaign';
    if (stackable.length && (bestSingle === null || stackCents <= bestSingleCents)) {
      selected = stackable;
      effectiveCents = stackCents;
      reason = 'stackable_combination';
    } else if (bestSingle !== null) {
      selected = [bestSingle];
      effectiveCents = bestSingleCents;
      reason = 'non_stackable_best';
    } else if (stackable.length) {
      selected = stackable;
      effectiveCents = stackCents;
      reason = 'stackable_combination';
    }
    return {
      listPrice: fromCents(listCents), effectivePrice: fromCents(effectiveCents),
      appliedCampaigns: selected.map(function (campaign) { return campaign.id; }), reason: reason
    };
  }

  var STYLE = [
    '.tier-grid{display:grid;grid-template-columns:repeat(auto-fit,minmax(260px,1fr));gap:.85rem;align-items:stretch;}',
    '.tier-card,.market-card{padding:1.2rem;border:1px solid var(--border);border-radius:16px;background:var(--surface);color:var(--text);}',
    '.license-mit{padding:1.2rem 1.3rem;border:1px solid var(--accent);border-radius:var(--r);background:var(--accent-soft);margin-bottom:2rem;}',
    '.license-honest{color:var(--text-2);margin-bottom:2rem;}',
    '.tier-card{position:relative;display:flex;flex-direction:column;gap:.7rem;min-width:0;}',
    '.tier-card h3,.market-card h3{font-size:1.02rem;line-height:1.35;margin-bottom:0;}',
    '.tier-card p,.market-card p{color:var(--text-2);}',
    '.tier-card__badge{position:absolute;right:1rem;top:1rem;max-width:65%;padding:.25rem .55rem;border:1px solid var(--accent);border-radius:999px;color:var(--accent);font-size:.76rem;background:var(--bg);}',
    '.tier-card__price{font:700 clamp(1.35rem,1.7vw,1.75rem)/1.1 var(--font-mono);color:var(--accent);letter-spacing:-.04em;}',
    '.tier-card__list{display:grid;gap:.3rem;color:var(--text-2);font-size:.82rem;line-height:1.55;}',
    '.tier-card__list li::before{content:"—";color:var(--accent);margin-right:.4rem;}',
    '.tier-card__label{margin-bottom:.35rem;color:var(--text);font-weight:700;}',
    '.tier-card__note{display:-webkit-box;-webkit-line-clamp:2;-webkit-box-orient:vertical;overflow:hidden;font-size:.76rem;line-height:1.55;color:var(--text-3);}',
    '.tier-card__mit{display:none;}',
    '.tier-card__spec{display:grid;grid-template-columns:4.6rem minmax(0,1fr);gap:.3rem .5rem;margin:0;font-size:.76rem;line-height:1.5;}',
    '.tier-card__spec dt{color:var(--text-3);}',
    '.tier-card__spec dd{margin:0;color:var(--text-2);overflow-wrap:anywhere;}',
    '.tier-card__spec-src{font-size:.7rem;color:var(--text-3);}',
    '.tier-card details{margin-top:auto;padding-top:.65rem;border-top:1px solid var(--border);}',
    '.tier-card details summary{cursor:pointer;color:var(--text-2);font-size:.78rem;}',
    '.tier-card details[open] summary{margin-bottom:.65rem;color:var(--text);}',
    '.market-empty{padding:1.2rem;border:1px dashed var(--border-2);border-radius:var(--r);margin-bottom:1.5rem;color:var(--text-2);}',
    '.notice__src{display:inline-block;margin-left:.55rem;padding:.05rem .45rem;border:1px dashed var(--border-2);border-radius:999px;color:var(--text-3);font-size:.72rem;cursor:help;}',
    '.market-grid{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:1rem;}',
    '.market-card__placeholder{display:inline-block;margin-bottom:.7rem;padding:.15rem .5rem;border:1px dashed var(--border-2);border-radius:999px;color:var(--text-3);font-size:.75rem;}',
    '.market-card dl{display:grid;grid-template-columns:6.5rem 1fr;gap:.35rem .7rem;margin:1rem 0;font-size:.86rem;}',
    '.market-card dt{color:var(--text-3);}.market-card dd{margin:0;color:var(--text-2);overflow-wrap:anywhere;}',
    '.market-card__disabled{display:inline-block;color:var(--text-3);cursor:default;}',
    '[data-campaign-id]{min-height:0;}',
    '@media (max-width:1180px){.tier-grid{grid-template-columns:repeat(3,minmax(0,1fr));}}',
    '@media (max-width:768px){.tier-grid,.market-grid{grid-template-columns:1fr;}.tier-card__badge{position:static;align-self:flex-start;max-width:100%;order:-1;}}'
  ].join('\n');

  function ensureStyles(documentRef) {
    if (documentRef.getElementById('website-config-style')) return;
    var style = documentRef.createElement('style');
    style.id = 'website-config-style';
    style.textContent = STYLE;
    documentRef.head.appendChild(style);
  }
  function el(documentRef, tag, className, text) {
    var node = documentRef.createElement(tag);
    if (className) node.className = className;
    if (text !== undefined) node.textContent = text;
    return node;
  }
  function money(value) {
    return new Intl.NumberFormat('zh-CN', { style: 'currency', currency: 'CNY', minimumFractionDigits: 2 }).format(value);
  }
  function remainingDays(campaign, at) {
    return Math.max(0, Math.ceil((parseExplicitTime(campaign.end) - at) / 86400000));
  }
  function discountLabel(campaign) {
    if (!campaign.discount) return '';
    if (campaign.discount.type === 'percent') {
      var rate = (100 - Number(campaign.discount.value)) / 10;
      return '限时 ' + String(Math.round(rate * 10) / 10) + ' 折';
    }
    if (campaign.discount.type === 'amount') return '立减 ' + money(campaign.discount.value);
    return '活动价 ' + money(campaign.discount.value);
  }
  function appendList(documentRef, card, label, values, className) {
    card.appendChild(el(documentRef, 'p', 'tier-card__label', label));
    var list = el(documentRef, 'ul', className || 'tier-card__list');
    values.forEach(function (value) { list.appendChild(el(documentRef, 'li', '', value)); });
    card.appendChild(list);
  }

  /* ── 权益字段（逐字段对账用）──────────────────────────────────────────────
     7 项与后台 license_tiers / mt_plans 的列一一对应：
       · 浏览器只读 /api/license-tiers，接口不可达时显示失败原因，不回退到静态副本；
       · website/license-tiers.json 仅供 scripts/ 校验，不再被页面加载。
     字段缺失、null、空数组一律写「未说明」，不补 0、不补默认值、不猜。 */
  var UNDECLARED = '未说明';
  function compactTokens(value) {
    var number = Number(value || 0);
    if (number >= 1e9) return (number / 1e9).toFixed(number % 1e9 ? 2 : 0).replace(/\.0+$/, '') + 'B';
    if (number >= 1e6) return (number / 1e6).toFixed(number % 1e6 ? 1 : 0) + 'M';
    if (number >= 1e3) return Math.round(number / 1e3) + 'K';
    return String(number);
  }
  function attendanceText(tier) {
    var quota = tier.token_quota != null ? tier.token_quota
      : (tier.plan_token_quota != null ? tier.plan_token_quota : tier.quota);
    if (quota == null) return UNDECLARED;
    return (Number(quota) > 0 ? compactTokens(quota) + ' token · 每月' : '自带密钥');
  }
  function modelsText(value) {
    if (!Array.isArray(value) || !value.length) return '自带密钥';
    if (value[0] === '*') return '全部已发布模型';
    return value.map(function (id) {
      return id === 'marguerite-m-lite' ? 'Marguerite M Lite' : id;
    }).join('、');
  }
  function visibilityText(value) {
    if (!Array.isArray(value) || !value.length) return UNDECLARED;
    var map = { public: '公开', private: '私有', organization: '组织' };
    return value.map(function (item) { return map[item] || item; }).join('、');
  }
  function channelText(value) {
    if (value == null || value === '') return UNDECLARED;
    var map = { shared: '共享渠道', dedicated: '专属渠道', none: '无平台渠道' };
    return map[value] || value;
  }
  function keyLimitText(value) {
    if (value == null) return UNDECLARED;
    return Number(value) < 0 ? '按合同约定' : value + ' 把';
  }
  /* 2026-11-14：设备上限与重置卡周期由后台按档位配置（/api/plans）。
     静态副本里没有这两列时按同一纪律写「未说明」，不补 0、不猜周期。 */
  function deviceLimitText(value) {
    if (value == null) return UNDECLARED;
    return Number(value) + ' 台';
  }
  function resetCardText(count, period) {
    if (count == null || period == null) return UNDECLARED;
    if (period === 'none') return '不发放';
    var map = { month: '每月', quarter: '每季', year: '每年', once: '仅首单' };
    return (map[period] || period) + ' ' + Number(count) + ' 张';
  }
  function appendTierSpecs(documentRef, card, tier, sourceNote) {
    var rows = [
      ['含额度', attendanceText(tier)],
      ['速率上限', tier.rpm == null ? UNDECLARED : tier.rpm + ' RPM'],
      ['并发', tier.max_concurrency == null ? UNDECLARED : String(tier.max_concurrency)],
      ['模型白名单', modelsText(tier.allowed_models)],
      ['资产可见性', visibilityText(tier.asset_visibility)],
      ['渠道类型', channelText(tier.channel_scope)],
      ['密钥上限', keyLimitText(tier.key_limit)],
      ['设备上限', deviceLimitText(tier.max_devices)],
      ['重置卡', resetCardText(tier.monthly_reset_cards, tier.reset_card_period)]
    ];
    var list = el(documentRef, 'dl', 'tier-card__spec');
    rows.forEach(function (row) {
      list.appendChild(el(documentRef, 'dt', '', row[0]));
      list.appendChild(el(documentRef, 'dd', '', row[1]));
    });
    var details = el(documentRef, 'details', 'tier-card__details');
    details.appendChild(el(documentRef, 'summary', '', '完整参数'));
    details.appendChild(list);
    details.appendChild(el(documentRef, 'p', 'tier-card__spec-src', sourceNote));
    card.appendChild(details);
  }

  function renderLicenseTiers(options) {
    var config = options.config || defaultConfig();
    var rootNode = options.root;
    var documentRef = rootNode.ownerDocument;
    var at = parseExplicitTime(options.at);
    ensureStyles(documentRef);
    rootNode.textContent = '';
    var grid = el(documentRef, 'div', 'tier-grid');
    config.licenseTiers.forEach(function (tier) {
      var result = resolveTierPrice({ tierId: tier.id, at: options.at, page: options.page }, config);
      var card = el(documentRef, 'article', 'tier-card');
      card.setAttribute('data-tier-id', tier.id);
      if (result.appliedCampaigns.length) {
        var campaign = config.campaigns.find(function (item) { return item.id === result.appliedCampaigns[0]; });
        var badge = discountLabel(campaign);
        if (campaign.countdown) badge += '｜剩余 ' + remainingDays(campaign, at) + ' 天';
        card.appendChild(el(documentRef, 'span', 'tier-card__badge', badge));
      }
      card.appendChild(el(documentRef, 'h3', '', tier.name));
      card.appendChild(el(documentRef, 'p', '', tier.summary));
      card.appendChild(el(documentRef, 'div', 'tier-card__price',
        result.effectivePrice == null ? '价格待定' : money(result.effectivePrice)));
      if (result.effectivePrice != null && result.effectivePrice !== result.listPrice) {
        var listPrice = el(documentRef, 'del', 'tier-card__note', money(result.listPrice));
        card.appendChild(listPrice);
      }
      card.appendChild(el(documentRef, 'p', 'tier-card__note', tier.note));
      appendList(documentRef, card, '包含', tier.included);
      appendList(documentRef, card, '可选付费项', tier.paid_addons);
      appendList(documentRef, card, '边界', tier.limits);
      appendTierSpecs(documentRef, card, tier,
        '以上 7 项来自构建期生成的只读副本（真值 = 后台 license_tiers）；字段缺失写「未说明」，不补默认值。');
      card.appendChild(el(documentRef, 'p', 'tier-card__mit', tier.mit_disclaimer));
      grid.appendChild(card);
    });
    rootNode.appendChild(grid);
    var countdownNote = el(documentRef, 'p', 'license-honest', '活动倒计时以配置窗口计算，以官方公告为准。暂未开通支付、订单、发票或兑换核销。');
    rootNode.appendChild(countdownNote);
  }

  function restoreFallback(mount) {
    mount.textContent = '';
    if (mount.__websiteFallback) mount.__websiteFallback.forEach(function (node) { mount.appendChild(node.cloneNode(true)); });
  }

  function renderCampaignBanner(options) {
    var config = options.config || defaultConfig();
    var mount = options.root;
    var documentRef = mount.ownerDocument;
    if (!mount.__websiteFallback) {
      mount.__websiteFallback = Array.prototype.map.call(mount.childNodes, function (node) { return node.cloneNode(true); });
    }
    restoreFallback(mount);
    var closed = {};
    try { closed = JSON.parse(documentRef.defaultView.localStorage.getItem('marguerite.campaign.closed') || '{}'); } catch (_) {}
    var campaign = activeCampaigns({ at: options.at, page: options.page }, config).find(function (item) { return !closed[item.id]; });
    if (!campaign) {
      mount.querySelectorAll('[data-campaign-id]').forEach(function (node) { node.remove(); });
      return null;
    }
    mount.hidden = false;
    mount.textContent = '';
    var text = el(documentRef, 'p', 'notice__text');
    text.setAttribute('data-campaign-id', campaign.id);
    text.setAttribute('data-banner-color', campaign.banner_color);
    var title = el(documentRef, 'strong', '', campaign.title);
    text.appendChild(title);
    /* 后台导出的活动没有 description 与 CTA（那是展示字段，后台不提供），
       缺就不渲染，不用模板文案假造一条活动。 */
    if (campaign.desc) text.appendChild(documentRef.createTextNode(campaign.desc));
    if (campaign.countdown) text.appendChild(documentRef.createTextNode('剩余 ' + remainingDays(campaign, parseExplicitTime(options.at)) + ' 天，以官方公告为准。'));
    if (campaign.cta_text && campaign.cta_href) {
      var link = el(documentRef, 'a', '', campaign.cta_text + ' →');
      link.href = campaign.cta_href;
      text.appendChild(link);
    }
    if (options.provenance) {
      var src = el(documentRef, 'span', 'notice__src', options.provenance.label);
      src.title = options.provenance.detail || options.provenance.label;
      text.appendChild(src);
    }
    mount.appendChild(text);
    var close = el(documentRef, 'button', 'notice__close', '×');
    close.type = 'button';
    close.setAttribute('aria-label', '关闭活动通告');
    close.setAttribute('data-campaign-close', campaign.id);
    close.addEventListener('click', function () {
      try {
        var current = JSON.parse(documentRef.defaultView.localStorage.getItem('marguerite.campaign.closed') || '{}');
        current[campaign.id] = true;
        documentRef.defaultView.localStorage.setItem('marguerite.campaign.closed', JSON.stringify(current));
      } catch (_) {}
      renderCampaignBanner(options);
    });
    mount.appendChild(close);
    return campaign.id;
  }

  /* =====================================================================
     后台适配层：为什么写在 pricing.js 里，而不是新建一个 api.js
     ---------------------------------------------------------------------
     官网只有一种发布形态：website/ 与 /api 由同一个 FastAPI 进程同源托管。
     pricing.js 是 index / license / market 共用的适配层，只做三件事：
     探测 /api/health、用后台数据渲染对应区块、接口失败时给出可区分的诚实状态
     （404 / 超时 / 不可达 / 空数据分开写）。它不读静态价格副本，
     不改价格算法，也不在缺数据时补默认值。
     ===================================================================== */

  var BACKEND_TIMEOUT_MS = 2500;
  var MIT_LINE = '软件本体仍为 MIT；这里展示的是服务与授权口径，不含支付或激活。';

  function backendRequest(path, init, timeoutMs) {
    if (typeof fetch !== 'function') return Promise.reject({ kind: 'unsupported' });
    var controller = typeof AbortController === 'function' ? new AbortController() : null;
    var options = { cache: 'no-store', headers: { Accept: 'application/json' } };
    Object.keys(init || {}).forEach(function (key) { options[key] = init[key]; });
    var timer = null;
    return new Promise(function (resolve, reject) {
      if (controller) {
        options.signal = controller.signal;
        timer = setTimeout(function () { controller.abort(); reject({ kind: 'timeout' }); }, timeoutMs || BACKEND_TIMEOUT_MS);
      }
      fetch(path, options).then(function (response) {
        if (timer) clearTimeout(timer);
        if (response.status === 404) { reject({ kind: 'not_found', status: 404 }); return; }
        if (!response.ok) { reject({ kind: 'error', status: response.status }); return; }
        return response.json().then(function (body) {
          resolve(body);
        }, function () { reject({ kind: 'error', status: response.status, invalid: true }); });
      }, function () {
        if (timer) clearTimeout(timer);
        reject({ kind: 'unreachable' });
      });
    });
  }

  function requestFailureText(error) {
    var kind = error && error.kind;
    if (kind === 'not_found') return '返回 404（接口未部署）';
    if (kind === 'timeout') return '在 ' + BACKEND_TIMEOUT_MS + ' 毫秒内没有返回（超时）';
    if (kind === 'error') return '返回 HTTP ' + (error.status || '未知') + (error.invalid ? '（响应不是 JSON）' : '');
    if (kind === 'unsupported') return '无法发起（浏览器不支持 fetch）';
    return '请求失败（离线或跨域）';
  }

  /* 单一部署（2026-11-14）：官网由同一个 FastAPI 进程同源托管，页面只读 /api。
     这里的状态行只回答「接口通没通、失败原因是什么」，不承诺页面数字全部来自后台：
     用量账本等区块仍按各自注记的口径展示，不因为这条状态而改变。 */
  function backendStatus(probe, scope) {
    var statusOnly = scope === 'status';
    if (probe.state === 'live') {
      if (statusOnly) {
        return '数据更新于 ' + (probe.time || '未知时间') + '；具体口径见各节说明。';
      }
      return '数据更新于 ' + (probe.time || '未知时间') + '；本页价格与资产来自实时目录。';
    }
    if (probe.state === 'not_found') {
      return '服务信息暂不可用（站点与接口未同源部署）。';
    }
    if (probe.state === 'timeout') {
      return '服务响应超时。页面不会用旧数据或示例值顶替。';
    }
    if (probe.state === 'error') {
      return '服务暂时异常。页面不会用旧数据或示例值顶替。';
    }
    if (probe.state === 'file') {
      return '当前是本地预览：请从正式站点打开，以读取实时档位、活动与资产。';
    }
    return '后台不可达：/api/health 请求失败（离线或跨域）。页面不会用旧数据或示例值顶替。';
  }

  function renderBackendStatus(documentRef, probe) {
    Array.prototype.forEach.call(documentRef.querySelectorAll('[data-backend-status]'), function (node) {
      node.textContent = backendStatus(probe, node.getAttribute('data-backend-scope'));
      node.setAttribute('data-state', probe.state);
      node.hidden = false;
    });
  }

  function scopeLabel(scope) {
    if (scope === 'individual') return '个人';
    if (scope === 'organization') return '组织';
    return scope || '范围未标注';
  }

  function memberRange(tier) {
    if (tier.min_members == null && tier.max_members == null) return '未按成员数设限';
    /* min_members 是「最少成员数（含）」：后台企业档给的是 21，所以这里必须写 ≥21，
       写成 >21 会把 21 人的组织漏掉。 */
    if (tier.max_members == null) return '自然人成员 ≥ ' + tier.min_members + ' 人';
    if (tier.min_members == null) return '自然人成员 ≤ ' + tier.max_members + ' 人';
    return '自然人成员 ' + tier.min_members + '–' + tier.max_members + ' 人';
  }

  function renderBackendTiers(options) {
    var rootNode = options.root;
    var documentRef = rootNode.ownerDocument;
    ensureStyles(documentRef);
    rootNode.textContent = '';
    var tiers = options.tiers || [];
    if (!tiers.length) {
      rootNode.appendChild(el(documentRef, 'p', 'license-honest',
        '暂无可购买档位。档位上架后按实时目录展示，未上架期间不显示任何价格。'));
      return;
    }
    var grid = el(documentRef, 'div', 'tier-grid');
    tiers.forEach(function (tier) {
      var card = el(documentRef, 'article', 'tier-card');
      card.setAttribute('data-tier-id', tier.id);
      card.appendChild(el(documentRef, 'h3', '', tier.name || '未命名档位'));
      card.appendChild(el(documentRef, 'p', '', scopeLabel(tier.scope) + ' · ' + memberRange(tier)));
      card.appendChild(el(documentRef, 'div', 'tier-card__price',
        tier.price == null ? '价格待定' : money(tier.price)));
      if (tier.features && tier.features.length) appendList(documentRef, card, '核心能力', tier.features.slice(0, 4));
      if (tier.feature_keys && tier.feature_keys.length) appendList(documentRef, card, '私有市场权限', tier.feature_keys.slice(0, 3));
      appendTierSpecs(documentRef, card, tier,
        '参数以实时目录为准；未提供的字段显示「未说明」。');
      card.appendChild(el(documentRef, 'p', 'tier-card__mit', MIT_LINE));
      grid.appendChild(card);
    });
    rootNode.appendChild(grid);
    rootNode.appendChild(el(documentRef, 'p', 'license-honest',
      '价格与权益来自实时目录；「价格待定」不代表免费。'));
  }

  function formatBytes(value) {
    var size = Number(value);
    if (!isFinite(size) || size <= 0) return '未提供';
    if (size < 1024) return size + ' B';
    if (size < 1048576) return (size / 1024).toFixed(1) + ' KiB';
    return (size / 1048576).toFixed(1) + ' MiB';
  }

  function renderAssetCards(documentRef, grid, assets) {
    grid.textContent = '';
    assets.forEach(function (asset) {
      // market-card 是证据探针（scripts/capture-website-evidence.cjs）计数的契约类名；
      // asset-card 承载 styles.css 的现行样式。两个类名必须同时在位，改任一前先对齐探针。
      var card = el(documentRef, 'article', 'asset-card market-card');
      card.appendChild(el(documentRef, 'span', 'asset-card__k', (asset.kind || '未标注类型') + ' · ' + (asset.visibility || '未标注可见性')));
      card.appendChild(el(documentRef, 'h2', 'asset-card__t', asset.name || '未命名资产'));
      if (asset.description) card.appendChild(el(documentRef, 'p', 'asset-card__d', asset.description));
      var list = el(documentRef, 'dl');
      [
        ['版本', asset.version], ['许可', asset.license], ['最低内核', asset.min_kernel],
        ['文件', asset.filename], ['大小', formatBytes(asset.size)], ['SHA256', asset.sha256]
      ].forEach(function (pair) {
        list.appendChild(el(documentRef, 'dt', '', pair[0]));
        list.appendChild(el(documentRef, 'dd', '', pair[1] || '未提供'));
      });
      card.appendChild(list);
      var link = el(documentRef, 'a', 'btn btn--ghost asset-card__dl', '下载 · ' + formatBytes(asset.size));
      link.href = asset.download_url || ('/api/assets/' + encodeURIComponent(asset.id) + '/download');
      link.setAttribute('rel', 'noopener');
      card.appendChild(link);
      grid.appendChild(card);
    });
  }

  function mountMarket(documentRef, probe) {
    var empty = documentRef.querySelector('[data-market-empty]');
    var real = documentRef.querySelector('[data-market-grid]');
    if (!empty || !real) return;
    if (probe.state !== 'live') {
      empty.textContent = backendStatus(probe) + ' 本页保持空态，不摆示例资产。';
      return;
    }
    backendRequest('/api/assets?page_size=50').then(function (body) {
      var assets = Array.isArray(body) ? body : [];
      if (assets.length) {
        empty.textContent = '已审核资产 ' + assets.length + ' 件；下载入口由账户中心签发。';
        real.hidden = false;
        renderAssetCards(documentRef, real, assets);
        return;
      }
      empty.textContent = '已审核资产暂未上架。';
    }, function (error) {
      empty.textContent = '资产信息暂时无法读取。本页保持空态，不显示虚构条目。';
    });
  }

  function mountLicense(documentRef, probe) {
    var rootNode = documentRef.querySelector('[data-license-tiers]');
    if (!rootNode) return null;
    if (probe.state !== 'live') {
      rootNode.textContent = '';
      rootNode.appendChild(el(documentRef, 'p', 'license-honest',
        '档位接口不可用：' + backendStatus(probe) + ' 本页不展示任何示例档位或示例价格。'));
      return null;
    }
    return backendRequest('/api/license-tiers').then(function (body) {
      var tiers = Array.isArray(body) ? body : [];
      // 设备上限与重置卡在 /api/plans（mt_plans 真源），按 plan_code 合并；
      // 合并失败不影响档位本身，只是这两行显示「未说明」。
      return backendRequest('/api/plans').then(function (plans) {
        var byCode = {};
        (Array.isArray(plans) ? plans : []).forEach(function (plan) { byCode[plan.code] = plan; });
        renderBackendTiers({
          root: rootNode,
          tiers: tiers.map(function (tier) {
            var plan = byCode[tier.plan_code];
            if (!plan) return tier;
            return Object.assign({}, tier, {
              max_devices: plan.max_devices,
              monthly_reset_cards: plan.monthly_reset_cards,
              reset_card_period: plan.reset_card_period
            });
          })
        });
      }, function () {
        renderBackendTiers({ root: rootNode, tiers: tiers });
      });
    }, function (error) {
      rootNode.textContent = '';
      rootNode.appendChild(el(documentRef, 'p', 'license-honest',
        '档位接口失败：/api/license-tiers ' + requestFailureText(error) + '。本页不展示示例档位或示例价格。'));
    });
  }

  function applyFailureText(error) {
    var kind = error && error.kind;
    if (kind === 'not_found') return '预登记接口不存在（HTTP 404）：当前后台没有部署这个接口，本次未提交。';
    if (kind === 'timeout') return '提交超时：' + BACKEND_TIMEOUT_MS + ' 毫秒内没有返回，是否写入后台无法确认，请勿连续重试。';
    if (kind === 'unreachable') return '无法连接后台（离线或跨域），本次未提交。';
    if (kind === 'unsupported') return '浏览器不支持 fetch，本次未提交。';
    if (kind === 'error' && error.status === 422) return '后台校验未通过（HTTP 422）：邮箱格式不符合要求。';
    if (kind === 'error' && error.status === 429) return '提交被限流（HTTP 429）：同邮箱或同 IP 每 24 小时最多 3 次。';
    if (kind === 'error' && error.status >= 500) return '后台错误（HTTP ' + error.status + '）：本次是否写入未确认，请稍后在后台核对。';
    if (kind === 'error') return '提交失败（HTTP ' + (error.status || '未知') + '）。';
    return '提交失败：原因未知。';
  }

  function mountApply(documentRef, probe) {
    var box = documentRef.querySelector('[data-tier-apply]');
    var form = box && box.querySelector('[data-apply-form]');
    var result = box && box.querySelector('[data-apply-result]');
    if (!box || !form || !result || probe.state !== 'live') return;
    box.hidden = false;
    form.addEventListener('submit', function (event) {
      event.preventDefault();
      var email = (form.elements.email.value || '').trim();
      var reason = (form.elements.reason.value || '').trim();
      if (!email) {
        result.textContent = '请先填邮箱。';
        result.setAttribute('data-state', 'fail');
        return;
      }
      var button = form.querySelector('button[type="submit"]');
      button.disabled = true;
      result.textContent = '提交中…';
      result.setAttribute('data-state', '');
      backendRequest('/api/applications', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
        body: JSON.stringify({ email: email, reason: reason })
      }).then(function (body) {
        button.disabled = false;
        form.reset();
        result.textContent = '已提交，编号 ' + (body && body.id ? body.id : '未返回') +
          '，后台状态 ' + (body && body.status ? body.status : '未知') +
          '。审核由后台决定，提交不等于开通任何服务。';
        result.setAttribute('data-state', 'ok');
      }, function (error) {
        button.disabled = false;
        result.textContent = applyFailureText(error);
        result.setAttribute('data-state', 'fail');
      });
    });
  }

  function mountBackend(options) {
    var documentRef = options.document;
    var page = options.page;
    /* 单一部署：页面与 /api 同源。这里统一探测一次，再把结果分发给状态行、
       档位、资产、预登记与活动横幅；任何一块失败都只写真实原因，不回退到
       站内配置副本，也不补默认值。 */
    if (typeof location !== 'undefined' && location.protocol === 'file:') {
      var local = { state: 'file' };
      renderBackendStatus(documentRef, local);
      mountLicense(documentRef, local);
      mountMarket(documentRef, local);
      return;
    }
    backendRequest('/api/health').then(function (body) {
      var probe = { state: 'live', version: body && body.version, time: body && body.time };
      documentRef.documentElement.setAttribute('data-backend', 'live');
      renderBackendStatus(documentRef, probe);
      /* 档位先渲染完再放开预登记表单：表单在档位下面，反过来会让已渲染内容整体下推
         （实测 1280×900 CLS 0.26）。 */
      whenSettled(mountLicense(documentRef, probe), function () { mountApply(documentRef, probe); });
      mountMarket(documentRef, probe);
      mountCampaigns(documentRef, page);
    }, function (error) {
      var state = error && error.kind === 'timeout' ? 'timeout'
        : error && error.kind === 'not_found' ? 'not_found'
          : error && error.kind === 'error' ? 'error'
            : error && error.kind === 'unsupported' ? 'error' : 'unreachable';
      var probe = { state: state, detail: error };
      documentRef.documentElement.setAttribute('data-backend', state);
      renderBackendStatus(documentRef, probe);
      mountLicense(documentRef, probe);
      mountMarket(documentRef, probe);
    });
  }

  function whenSettled(promise, done) {
    if (promise && typeof promise.then === 'function') promise.then(done, done);
    else done();
  }

  /* 活动横幅：只读同源 /api/campaigns。没有活动就保留页面原有公告；
     接口失败也不伪造活动，不显示「示例内容」。 */
  function mountCampaigns(documentRef, page) {
    var mount = documentRef.querySelector('[data-campaign-mount]');
    if (!mount) return;
    backendRequest('/api/campaigns?page=' + encodeURIComponent(page) + '&scope=all').then(function (body) {
      var campaigns = (Array.isArray(body) ? body : []).filter(function (campaign) {
        /* 数据库里的种子活动可能带「示例 / 占位 / 测试」字样；这类记录不是营销活动，
           不能当作真实活动展示。 */
        return !/示例|占位|测试|placeholder|test/i.test(String((campaign.title || '') + ' ' + (campaign.note || '')));
      }).map(function (campaign) {
        return Object.assign({}, campaign, {
          scope: [campaign.scope],
          visible_pages: campaign.visible_pages || [page]
        });
      });
      renderCampaignBanner({
        root: mount,
        at: new Date().toISOString(),
        page: page,
        config: { campaigns: campaigns, licenseTiers: [] },
        provenance: { label: '来自 /api/campaigns', detail: '同源后台接口，按页面与时间过滤' }
      });
    }, function () {
      /* 保留页面原有静态公告；活动横幅不是页面成立的前提。 */
    });
  }

  if (typeof document !== 'undefined') {
    var boot = function () {
      ensureStyles(document);
      var page = '/' + (location.pathname.split('/').pop() || 'index.html');
      mountBackend({ document: document, page: page });
    };
    if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', boot, { once: true });
    else boot();
  }

  return {
    activeCampaigns: activeCampaigns,
    resolveTierPrice: resolveTierPrice,
    renderCampaignBanner: renderCampaignBanner,
    renderLicenseTiers: renderLicenseTiers,
    mountBackend: mountBackend
  };
}));
