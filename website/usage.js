/* Marguerite 官网 · 我的用量页（新增，2026-11-30 七小时冲刺·商业化分路）
 *
 * 数据只来自同源接口 GET /api/v1/account/usage。
 * 完整接口约定见 docs/design/commerce-usage-api-contract-2026-11-30.md。
 *
 * 诚实口径（与 account.js 一致）：
 *   - 本文件不写任何用量数字、价格字面量或示例数据；所有数字只来自接口返回。
 *   - 未登录（HTTP 401）→ 显示登录引导，不显示错误堆栈。
 *   - 接口未部署（HTTP 404）→ 如实写“接口未部署”，不把 404 写成“暂无用量”。
 *   - 其他失败 → 显示状态码；网络不可达 → 写“接口不可达”。
 *   - 空 → 空态“暂无用量记录”，不补示例数据。
 *   - 接口返回了但某个字段缺失 → 该格写“接口未返回该字段”，不猜、不补 0。
 * 积分口径（P3 接线，2026-11-30）：接口返回 `credits` 块时只显示积分，
 * 不显示 token（底层账本仍是 token，换算由后端按公布换算表做，前端不
 * 算、不写换算率）；接口没给 `credits`（旧后端）时保持原有 token 展示，
 * 不编造积分数字。分项自带 `credits` 子对象时同样只显示积分。
 */
(function () {
  'use strict';

  var USAGE_URL = '/api/v1/account/usage';

  /** 接口返回里可能出现的数字字段：只读，不写默认值。 */
  var TOTAL_FIELDS = [
    { key: 'used', label: '已用' },
    { key: 'limit', label: '额度' },
    { key: 'remaining', label: '剩余' },
  ];

  /** 积分汇总的字段（P3）：接口给了 credits 块时只显示这些，不显示 token。 */
  var CREDITS_FIELDS = [
    { key: 'used', label: '已用积分' },
    { key: 'limit', label: '积分额度' },
    { key: 'remaining', label: '剩余积分' },
  ];

  /** 分项表的列：每一格都只渲染接口实际返回的值。 */
  var ITEM_COLUMNS = [
    { key: 'label', label: '项目' },
    { key: 'model', label: '模型 / 服务' },
    { key: 'used', label: '已用' },
    { key: 'limit', label: '额度' },
    { key: 'remaining', label: '剩余' },
    { key: 'unit', label: '单位' },
    { key: 'updated_at', label: '更新时间' },
  ];

  function $(selector) {
    return document.querySelector(selector);
  }

  function text(value) {
    if (value === null || value === undefined || value === '') return '接口未返回该字段';
    return String(value);
  }

  function setState(state, message) {
    var el = $('[data-usage-state]');
    if (!el) return;
    el.setAttribute('data-state', state);
    el.textContent = message;
  }

  function setSummaryNote(message) {
    var el = $('[data-usage-summary-note]');
    if (el) el.textContent = message;
  }

  function renderPeriod(data) {
    var el = $('[data-usage-period]');
    if (!el) return;
    var start = data.period_start || data.periodStart || null;
    var end = data.period_end || data.periodEnd || null;
    var resets = data.resets_at || data.resetsAt || null;
    if (start && end) {
      el.textContent = '统计周期：' + start + ' 至 ' + end;
    } else if (resets) {
      el.textContent = '额度重置时间：' + resets;
    } else if (start || end) {
      el.textContent = '统计周期：' + text(start) + ' 至 ' + text(end);
    } else {
      el.textContent = '统计周期：接口未返回';
    }
  }

  function renderTotals(data) {
    var host = $('[data-usage-totals]');
    if (!host) return;
    var credits = data.credits || null;
    if (credits) {
      /* P3 积分口径：接口给了积分块就只显示积分，不显示 token；
         数字全部来自接口，本文件不算、不写换算率。 */
      var creditsHtml = '<dl class="usage-totals">';
      CREDITS_FIELDS.forEach(function (field) {
        creditsHtml += '<div><dt>' + field.label + '</dt><dd>' + text(credits[field.key]) + '</dd></div>';
      });
      creditsHtml += '<div><dt>单位</dt><dd>' + text(credits.unit) + '</dd></div>';
      creditsHtml += '</dl>';
      if (credits.basis) {
        creditsHtml += '<p class="usage-note">' + credits.basis + '</p>';
      }
      host.innerHTML = creditsHtml;
      return;
    }
    var totals = data.totals || data.summary || null;
    var unit = data.unit || (totals && totals.unit) || null;
    if (!totals) {
      host.innerHTML = '<p class="usage-empty">接口未返回汇总用量。</p>';
      return;
    }
    var html = '<dl class="usage-totals">';
    TOTAL_FIELDS.forEach(function (field) {
      html += '<div><dt>' + field.label + '</dt><dd>' + text(totals[field.key]) + '</dd></div>';
    });
    html += '<div><dt>单位</dt><dd>' + text(unit) + '</dd></div>';
    html += '</dl>';
    host.innerHTML = html;
  }

  /** 分项某格的值：分项自带 credits 子对象时只显示积分，不显示 token。 */
  function itemCell(item, key) {
    var credits = item && item.credits;
    if (credits && (key === 'used' || key === 'limit' || key === 'remaining')) {
      return credits[key];
    }
    if (credits && key === 'unit') {
      return credits.unit || '积分';
    }
    return item[key];
  }

  function renderItems(items, noItemsField) {
    var host = $('[data-usage-table]');
    if (!host) return;
    if (noItemsField) {
      host.innerHTML = '<p class="usage-empty">接口未返回分项。</p>';
      return;
    }
    if (!items || items.length === 0) {
      host.innerHTML = '<p class="usage-empty">暂无用量记录。</p>';
      return;
    }
    var html = '<table class="usage-table"><thead><tr>';
    ITEM_COLUMNS.forEach(function (col) {
      html += '<th scope="col">' + col.label + '</th>';
    });
    html += '</tr></thead><tbody>';
    items.forEach(function (item) {
      html += '<tr>';
      ITEM_COLUMNS.forEach(function (col) {
        html += '<td>' + text(itemCell(item, col.key)) + '</td>';
      });
      html += '</tr>';
    });
    html += '</tbody></table>';
    host.innerHTML = html;
  }

  function pickItems(data) {
    if (Array.isArray(data)) return data;
    if (Array.isArray(data.items)) return data.items;
    if (Array.isArray(data.usage)) return data.usage;
    return null;
  }

  function load() {
    /* 防重复执行：脚本被重复引入或 DOMContentLoaded 被重复触发时只拉一次。 */
    if (load.done) return;
    load.done = true;
    setState('loading', '正在读取用量…');
    setSummaryNote('正在读取…');
    fetch(USAGE_URL, { credentials: 'same-origin' })
      .then(function (r) {
        if (r.status === 401) {
          setState('unauthenticated', '未登录：请先登录后再查看用量。');
          setSummaryNote('未登录');
          var login = $('[data-usage-login]');
          if (login) login.hidden = false;
          return null;
        }
        if (r.status === 404) {
          setState('error', '用量接口未部署（HTTP 404）：后端尚未提供 /api/v1/account/usage，本页暂无数据。');
          setSummaryNote('接口未部署');
          return null;
        }
        if (!r.ok) {
          setState('error', '用量接口返回 HTTP ' + r.status + '，暂无法显示。');
          setSummaryNote('接口返回 ' + r.status);
          return null;
        }
        return r.json();
      })
      .then(function (data) {
        if (data == null) return;
        var items = pickItems(data);
        renderPeriod(data);
        renderTotals(data);
        if (items == null) {
          setState('ok', '已读取汇总用量；接口未返回分项。');
          setSummaryNote('有汇总，无分项');
          renderItems([], true);
          return;
        }
        if (items.length === 0) {
          setState('empty', '暂无用量记录。');
          setSummaryNote('暂无数据');
        } else {
          setState('ok', '共 ' + items.length + ' 项用量。');
          setSummaryNote('共 ' + items.length + ' 项');
        }
        renderItems(items);
      })
      .catch(function () {
        setState('error', '用量接口不可达：请检查网络或稍后再试。');
        setSummaryNote('接口不可达');
      });
  }

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', load);
  } else {
    load();
  }
})();
