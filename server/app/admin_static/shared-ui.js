/* 后台共用脚本：互链渲染、错误翻译、状态卡 HTML。无依赖，重复加载安全。 */
(() => {
  'use strict';
  if (window.AdminUI) return;

  const CONSOLES = [
    { id: 'site', label: '运营总控台', href: '/admin/' },
    { id: 'gateway', label: '网关排障', href: '/gateway/' },
    { id: 'store', label: '商业化运营台', href: '/store-admin/' },
    { id: 'market', label: '市场审核', href: '/market-admin/' },
    { id: 'eco', label: '生态运营台', href: '/eco-admin/' },
    { id: 'account', label: '个人中心', href: '/account/' },
  ];

  const STATUS_TEXT = {
    400: '请求参数不完整或格式不正确',
    401: '登录状态已失效',
    403: '没有权限，或写操作校验已过期',
    404: '请求的资源不存在',
    409: '数据已被其他操作修改，请刷新后重试',
    413: '上传内容超过体积限制',
    422: '提交内容未通过校验',
    429: '操作过于频繁，请稍后再试',
    500: '服务端内部错误',
    502: '上游服务暂时不可用',
    503: '服务暂不可用',
  };

  const STATUS_HINT = {
    401: '请重新登录；如果刚退出过另一个后台，会话不共享是正常的。',
    403: '刷新页面重新获取校验令牌后再试；仍失败说明当前账号角色不够。',
    404: '可能已被删除，或组织/商品 ID 不存在。确认 ID 后重试。',
    409: '重新加载最新数据后再提交，避免覆盖别人的修改。',
    422: '检查必填项、数字范围与 JSON 格式。',
    429: '等待几十秒后再试。',
    500: '这是服务端问题，界面数据未写入。把下面的原始信息交给管理员。',
    502: '上游渠道没有响应，稍后重试或检查渠道配置。',
    503: '依赖的数据库或上游服务不可用，稍后重试。',
  };

  function text(value) {
    return String(value == null ? '' : value);
  }

  function errorInfo(error) {
    const err = error || {};
    const raw = text(err.message || err);
    const matched = raw.match(/\b(4\d\d|5\d\d)\b/);
    const status = Number(err.status || (matched ? matched[1] : 0)) || 0;
    const detail = text(err.detail || '').trim();
    if (err.network) {
      return {
        title: '无法连接服务端',
        hint: '本机服务可能未启动或已退出。确认服务运行后点“重试”。',
        detail: raw && raw !== 'Failed to fetch' ? raw : '',
        status: 0,
      };
    }
    const generic = /^HTTP \d{3}$|^Unauthorized$|^Forbidden$|^Not Found$|X-Admin-CSRF|需要有效 Bearer|session 写操作/i.test(raw);
    const is5xx = status >= 500;
    // 5xx 的原文通常是堆栈/内部措辞，不作为标题；中文原因放标题，原文放详情
    const business = raw && !generic && !is5xx;
    const title = is5xx ? (STATUS_TEXT[status] || '服务端错误') : (business ? raw : (STATUS_TEXT[status] || '操作失败'));
    return {
      title,
      hint: business
        ? '按提示处理后重试；仍失败请把这个提示原样告诉管理员。'
        : (STATUS_HINT[status] || '可以重试；持续失败请把原始信息交给管理员。'),
      detail: is5xx ? (detail || (raw && raw !== title ? raw : '')) : (detail !== title && !business ? detail : ''),
      status,
    };
  }

  function esc(value) {
    return text(value).replace(/[&<>"']/g, (ch) => ({
      '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;',
    }[ch]));
  }

  /**
   * 统一的空态/错误态卡片。
   * @param {{kind?:'empty'|'error'|'warn'|'info', title:string, hint?:string, detail?:string,
   *          actions?:Array<{id?:string, label:string, kind?:string}>}} options
   */
  function stateCard(options) {
    const opt = options || {};
    const kind = opt.kind || 'info';
    const cls = kind === 'error' ? 'au-error' : kind === 'warn' ? 'au-warn' : kind === 'empty' ? 'au-empty' : '';
    const actions = (opt.actions || []).map((action) => {
      const attrs = action.id ? ` data-au-action="${esc(action.id)}"` : '';
      const extra = action.kind ? ` class="${esc(action.kind)}"` : '';
      return `<button type="button"${extra}${attrs}>${esc(action.label)}</button>`;
    }).join('');
    return `<div class="au-state ${cls}" role="${kind === 'error' ? 'alert' : 'status'}">
      <h3>${esc(opt.title || '')}</h3>
      ${opt.hint ? `<p>${esc(opt.hint)}</p>` : ''}
      ${opt.detail ? `<div class="au-detail">${esc(opt.detail)}</div>` : ''}
      ${actions ? `<div class="au-actions">${actions}</div>` : ''}
    </div>`;
  }

  function bindStateActions(root, handlers) {
    (root || document).querySelectorAll('[data-au-action]').forEach((node) => {
      const handler = handlers && handlers[node.dataset.auAction];
      if (typeof handler === 'function') node.addEventListener('click', handler);
    });
  }

  function fmtInt(value) {
    const number = Number(value);
    return Number.isFinite(number) ? number.toLocaleString('zh-CN') : text(value);
  }

  function mountCrossNav() {
    document.querySelectorAll('[data-cross-nav]').forEach((nav) => {
      nav.classList.add('admin-crossnav');
      const current = nav.dataset.current || '';
      const links = CONSOLES.map((item) => {
        const currentAttr = item.id === current ? ' aria-current="page"' : '';
        return `<a href="${item.href}"${item.id === current ? '' : ' target="_blank" rel="noopener"'}${currentAttr}>${item.label}${item.id === current ? '' : ' ↗'}</a>`;
      }).join('');
      nav.innerHTML = links;
      nav.setAttribute('aria-label', '相关后台');
    });
  }

  window.AdminUI = { CONSOLES, errorInfo, stateCard, bindStateActions, fmtInt, esc, mountCrossNav };

  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', mountCrossNav);
  else mountCrossNav();
})();
