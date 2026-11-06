/* Marguerite website config interpreter: pure campaign/pricing core + local renderers. */
(function (root, factory) {
  'use strict';
  var api = factory();
  if (typeof module === 'object' && module.exports) module.exports = api;
  else root.MargueritePricing = api;
}(typeof globalThis !== 'undefined' ? globalThis : this, function () {
  'use strict';

  var EXPLICIT_TIME = /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d{1,3})?(?:Z|[+-]\d{2}:\d{2})$/;
  var TIER_SCOPE = {
    'individual-noncommercial': 'individual',
    'individual-commercial': 'individual',
    'small-org': 'organization',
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
    var listCents = toCents(tier.price);
    if (tier.id === 'individual-noncommercial') {
      return { listPrice: 0, effectivePrice: 0, appliedCampaigns: [], reason: 'permanent_free_tier' };
    }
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
    '.site-jump__grid,.tier-grid{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:1rem;}',
    '.site-jump__card,.tier-card,.market-card{padding:1.35rem;border:1px solid var(--border);border-radius:var(--r);background:var(--surface);color:var(--text);}',
    '.site-jump__card{display:block;transition:border-color var(--t) var(--ease);}',
    '.site-jump__card:hover{border-color:var(--accent);}',
    '.site-jump__card h3,.tier-card h3,.market-card h3{font-size:1.15rem;margin-bottom:.55rem;}',
    '.site-jump__card p,.tier-card p,.market-card p{color:var(--text-2);}',
    '.site-jump__link{display:inline-block;margin-top:.8rem;color:var(--accent);}',
    '.license-mit{padding:1.2rem 1.3rem;border:1px solid var(--accent);border-radius:var(--r);background:var(--accent-soft);margin-bottom:2rem;}',
    '.license-honest{color:var(--text-2);margin-bottom:2rem;}',
    '.tier-card{position:relative;display:flex;flex-direction:column;gap:1rem;}',
    '.tier-card__badge{position:absolute;right:1rem;top:1rem;max-width:65%;padding:.25rem .55rem;border:1px solid var(--accent);border-radius:999px;color:var(--accent);font-size:.76rem;background:var(--bg);}',
    '.tier-card__price{font:700 1.9rem/1.1 var(--font-mono);color:var(--accent);}',
    '.tier-card__list{display:grid;gap:.3rem;color:var(--text-2);font-size:.9rem;}',
    '.tier-card__list li::before{content:"—";color:var(--accent);margin-right:.4rem;}',
    '.tier-card__label{margin-bottom:.35rem;color:var(--text);font-weight:700;}',
    '.tier-card__note,.tier-card__mit,.market-card__meta{font-size:.78rem;color:var(--text-3);}',
    '.tier-card__mit{margin-top:auto;padding-top:1rem;border-top:1px solid var(--border);}',
    '.market-empty{padding:1.2rem;border:1px dashed var(--border-2);border-radius:var(--r);margin-bottom:1.5rem;color:var(--text-2);}',
    '.market-grid{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:1rem;}',
    '.market-card__placeholder{display:inline-block;margin-bottom:.7rem;padding:.15rem .5rem;border:1px dashed var(--border-2);border-radius:999px;color:var(--text-3);font-size:.75rem;}',
    '.market-card dl{display:grid;grid-template-columns:6.5rem 1fr;gap:.35rem .7rem;margin:1rem 0;font-size:.86rem;}',
    '.market-card dt{color:var(--text-3);}.market-card dd{margin:0;color:var(--text-2);overflow-wrap:anywhere;}',
    '.market-card__disabled{display:inline-block;color:var(--text-3);cursor:default;}',
    '[data-campaign-id]{min-height:0;}',
    '@media (max-width:760px){.site-jump__grid,.tier-grid,.market-grid{grid-template-columns:1fr;}.tier-card__badge{position:static;align-self:flex-start;max-width:100%;order:-1;}}'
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
      card.appendChild(el(documentRef, 'div', 'tier-card__price', money(result.effectivePrice)));
      if (result.effectivePrice !== result.listPrice) {
        var listPrice = el(documentRef, 'del', 'tier-card__note', money(result.listPrice));
        card.appendChild(listPrice);
      }
      card.appendChild(el(documentRef, 'p', 'tier-card__note', tier.note));
      appendList(documentRef, card, '包含', tier.included);
      appendList(documentRef, card, '可选付费项', tier.paid_addons);
      appendList(documentRef, card, '边界', tier.limits);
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
    text.appendChild(documentRef.createTextNode(campaign.desc));
    if (campaign.countdown) text.appendChild(documentRef.createTextNode('剩余 ' + remainingDays(campaign, parseExplicitTime(options.at)) + ' 天，以官方公告为准。'));
    var link = el(documentRef, 'a', '', campaign.cta_text + ' →');
    link.href = campaign.cta_href;
    text.appendChild(link);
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

  if (typeof document !== 'undefined') {
    var boot = function () {
      ensureStyles(document);
      var at = (typeof globalThis !== 'undefined' && globalThis.MARGUERITE_PRICING_AT) || new Date().toISOString();
      var page = '/' + (location.pathname.split('/').pop() || 'index.html');
      document.querySelectorAll('[data-campaign-mount]').forEach(function (mount) {
        renderCampaignBanner({ root: mount, at: at, page: page });
      });
      document.querySelectorAll('[data-license-tiers]').forEach(function (mount) {
        renderLicenseTiers({ root: mount, at: at, page: page });
      });
    };
    if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', boot, { once: true });
    else boot();
  }

  return {
    activeCampaigns: activeCampaigns,
    resolveTierPrice: resolveTierPrice,
    renderCampaignBanner: renderCampaignBanner,
    renderLicenseTiers: renderLicenseTiers
  };
}));
