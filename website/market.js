/* 商品市场：只读 /api/market/catalog，不生成订单、不伪造已购状态。 */
(function () {
  'use strict';

  var SLOT_LABELS = {
    skill: '技能', tool: '工具', mcp: 'MCP 插件', agent: '智能体',
    agent_team: '智能体团队', connector: '连接器', theme: '主题 / 桌宠',
    desktop_build: '桌面端构建', desktop_source: '桌面端源码'
  };
  var AUTHOR_LABELS = { individual: '个人', team: '团队', organization: '组织' };
  /* 目录请求的硬超时：慢网下也要让空态/错误态可见，而不是无限转圈。 */
  var CATALOG_TIMEOUT_MS = 8000;

  function $(selector) { return document.querySelector(selector); }
  function el(tag, className, text) {
    var node = document.createElement(tag);
    if (className) node.className = className;
    if (text !== undefined && text !== null) node.textContent = String(text);
    return node;
  }
  function textOr(value, fallback) {
    return value === undefined || value === null || value === '' ? fallback : String(value);
  }
  function formatDate(value) {
    if (!value) return '未提供';
    var date = new Date(value);
    if (isNaN(date.getTime())) return String(value);
    try {
      return new Intl.DateTimeFormat('zh-CN', { dateStyle: 'medium' }).format(date);
    } catch (error) {
      return String(value);
    }
  }
  function formatPrice(cents, currency) {
    if (typeof cents !== 'number' || !isFinite(cents)) return '价格未说明';
    var amount = (cents / 100).toFixed(2);
    return currency ? amount + ' ' + currency : amount + '（币种未说明）';
  }
  function modelGrants(item) {
    var grants = [];
    if (Array.isArray(item.model_grants)) grants = grants.concat(item.model_grants);
    if (Array.isArray(item.tiers)) {
      item.tiers.forEach(function (tier) {
        if (tier && Array.isArray(tier.model_grants)) grants = grants.concat(tier.model_grants);
      });
    }
    return grants.filter(function (value) { return typeof value === 'string' && value.trim(); });
  }
  function setStatus(text, state) {
    var node = $('[data-catalog-status]');
    if (!node) return;
    node.textContent = text;
    node.hidden = false;
    node.setAttribute('data-state', state || '');
  }
  function setEmpty(text) {
    var node = $('[data-catalog-empty]');
    if (!node) return;
    /* 不切换 hidden：这一块的高度在首帧就占住，接口返回后只换文字，
       避免下面的区块被推走（实测 390 宽 CLS 0.10）。 */
    node.textContent = text || '';
  }

  function metaRow(list, label, value) {
    list.appendChild(el('dt', null, label));
    list.appendChild(el('dd', null, textOr(value, '未提供')));
  }

  function card(item) {
    var article = el('article', 'pm-card');
    article.setAttribute('data-product-id', item.id);

    var top = el('p', 'pm-card__k');
    top.appendChild(el('span', 'pm-badge', SLOT_LABELS[item.slot] || textOr(item.slot, '品类未说明')));
    top.appendChild(el('span', 'pm-badge pm-badge--muted', '作者类型：' + (AUTHOR_LABELS[item.author_kind] || '未说明')));
    article.appendChild(top);

    var title = el('h2', 'pm-card__title');
    var detailLink = el('a', null, textOr(item.title, '未命名商品'));
    detailLink.href = 'product.html?id=' + encodeURIComponent(item.id);
    title.appendChild(detailLink);
    article.appendChild(title);
    article.appendChild(el('p', 'pm-card__summary', textOr(item.summary, '作者没有提供简介。')));

    var meta = el('dl', 'pm-meta');
    metaRow(meta, '作者', textOr(item.author_name, '未提供'));
    var tierCount = typeof item.tier_count === 'number' ? item.tier_count : 0;
    var priceText = item.min_price_cents === null || item.min_price_cents === undefined
      ? '暂未定价'
      : formatPrice(item.min_price_cents, item.currency) + ' 起';
    metaRow(meta, '价格 / 档位', tierCount > 0 ? priceText + ' · ' + tierCount + ' 个档位' : '尚无档位');
    metaRow(meta, '当前版本', textOr(item.current_version, item.version && item.version.version) || '未提供');
    metaRow(meta, '最近上架', formatDate(item.published_at));
    metaRow(meta, '最低桌面端', textOr(item.version && item.version.min_client, '未提供'));
    article.appendChild(meta);

    var grants = modelGrants(item);
    if (grants.length) {
      var grantLine = el('p', 'pm-card__grants', '买后解锁模型：' + grants.join('、'));
      article.appendChild(grantLine);
    }

    var foot = el('div', 'pm-card__foot');
    foot.appendChild(el('span', 'pm-state', '未购买'));
    var buy = el('button', 'btn btn--ghost pm-buy', '购买流程未接入');
    buy.type = 'button';
    buy.disabled = true;
    foot.appendChild(buy);
    article.appendChild(foot);
    return article;
  }

  function render(body) {
    var items = body && Array.isArray(body.items) ? body.items : [];
    var grid = $('[data-catalog-grid]');
    if (!grid) return;
    grid.textContent = '';
    if (!items.length) {
      setEmpty('后台已连接：/api/market/catalog 返回 0 件已上架商品。本页不补占位商品，也不伪造作者、价格或下载。');
      setStatus('数据源：/api/market/catalog · 当前 0 件已上架', 'live');
      return;
    }
    setEmpty('');
    grid.hidden = false;
    items.forEach(function (item) {
      if (item && typeof item.id === 'string' && item.id) grid.appendChild(card(item));
    });
    setStatus('数据源：/api/market/catalog · 本页显示 ' + items.length + ' 件已上架商品', 'live');
  }

  function fetchCatalog() {
    var controller = typeof AbortController === 'function' ? new AbortController() : null;
    var timer = setTimeout(function () { if (controller) controller.abort(); }, CATALOG_TIMEOUT_MS);
    return fetch('/api/market/catalog?page=1&page_size=50', {
      headers: { accept: 'application/json' },
      signal: controller ? controller.signal : undefined
    }).then(function (response) {
      clearTimeout(timer);
      if (!response.ok) throw new Error('HTTP ' + response.status);
      return response.json();
    }, function (error) {
      clearTimeout(timer);
      throw error;
    });
  }

  function boot() {
    if (location.protocol === 'file:') {
      setEmpty('当前以 file:// 直接打开，浏览器不允许请求 /api/market/catalog；请通过本地静态服务或后台域名访问。本页不显示虚构商品。');
      setStatus('数据源：/api/market/catalog · file:// 下不可用', 'offline');
      return;
    }
    setStatus('正在读取 /api/market/catalog…', 'loading');
    fetchCatalog().then(render, function (error) {
      var reason = error && error.name === 'AbortError' ? '请求超时（8 秒没有返回）'
        : (error && error.message === 'Failed to fetch' ? '网络请求失败（离线、被拦截或跨域）'
          : (error && error.message ? error.message : '网络错误'));
      setEmpty('商品接口失败：/api/market/catalog ' + reason + '。本页不显示虚构商品。');
      setStatus('数据源：/api/market/catalog · 读取失败', 'error');
    });
  }

  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', boot);
  else boot();
}());
