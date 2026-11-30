/* Marguerite 官网 · 控制台接口状态小部件（新增，2026-11-30 七小时冲刺·商业化分路）
 *
 * 用途：放进 website/control.html 的一个容器里（`<div data-ops-status></div>`），
 * 如实显示与付费 / 许可 / 用量相关的同源接口是否可用。只显示“接口名 — HTTP 状态 —
 * 一句话说明”，不展示任何业务数据（不展示订单、许可、用量、价格、用户信息）。
 *
 * 诚实口径：
 *   - 数字只来自接口返回的条数（items 数组长度），且只标为“条数”，不展开内容。
 *   - 401 是“需登录”，对访客是正常状态，不是故障。
 *   - 404 是“接口未部署”，不是“暂无数据”。
 *   - 其他失败显示状态码；网络不可达写“接口不可达”。
 *   - 容器不存在时什么都不做；本文件不改 control.html 现有入口。
 *
 * 接入方法（见 docs/design/commerce-gaps-2026-11-30.md §3）：在 control.html 里加
 * 一个 `<div data-ops-status></div>` 容器与 `<script src="ops-status.js" defer></script>`。
 */
(function () {
  'use strict';

  var CHECKS = [
    { id: 'license-tiers', url: '/api/license-tiers', label: '服务档位', access: '公开只读' },
    { id: 'plans', url: '/api/plans', label: '购买方案', access: '公开只读' },
    { id: 'session', url: '/api/v1/auth/session', label: '会话', access: '公开只读' },
    { id: 'orders', url: '/api/v1/account/orders', label: '订单（账户）', access: '需登录' },
    { id: 'licenses', url: '/api/v1/account/licenses', label: '许可（账户）', access: '需登录' },
    { id: 'devices', url: '/api/v1/account/devices', label: '设备（账户）', access: '需登录' },
    { id: 'usage', url: '/api/v1/account/usage', label: '用量（账户）', access: '需登录' },
  ];

  function checkOne(check) {
    return fetch(check.url, { credentials: 'same-origin' })
      .then(function (r) {
        if (r.status === 401) {
          return { id: check.id, label: check.label, access: check.access, status: 401, note: '需登录（未登录时为正常状态）' };
        }
        if (r.status === 404) {
          return { id: check.id, label: check.label, access: check.access, status: 404, note: '接口未部署' };
        }
        if (!r.ok) {
          return { id: check.id, label: check.label, access: check.access, status: r.status, note: '接口返回 HTTP ' + r.status };
        }
        return r.json().then(function (data) {
          var items = Array.isArray(data) ? data : (data && data.items);
          var note = '可用';
          if (Array.isArray(items)) note += '（共 ' + items.length + ' 条）';
          return { id: check.id, label: check.label, access: check.access, status: 200, note: note };
        }).catch(function () {
          return { id: check.id, label: check.label, access: check.access, status: 200, note: '可用（返回体不是 JSON，未展开）' };
        });
      })
      .catch(function () {
        return { id: check.id, label: check.label, access: check.access, status: 0, note: '接口不可达' };
      });
  }

  function render(host, results) {
    var html = '<table class="ops-status-table"><thead><tr>'
      + '<th scope="col">接口</th><th scope="col">访问</th>'
      + '<th scope="col">状态</th><th scope="col">说明</th></tr></thead><tbody>';
    results.forEach(function (row) {
      var statusText = row.status === 0 ? '—' : 'HTTP ' + row.status;
      html += '<tr><td>' + row.label + '</td><td>' + row.access + '</td>'
        + '<td>' + statusText + '</td><td>' + row.note + '</td></tr>';
    });
    html += '</tbody></table>'
      + '<p class="ops-status-note">本表只显示接口可用状态，不展示任何业务数据；'
      + '条数只来自接口返回的 items 长度。401 是“需登录”，不是故障；404 是“接口未部署”。</p>';
    host.innerHTML = html;
  }

  function load() {
    /* 防重复执行：脚本被重复引入或 DOMContentLoaded 被重复触发时只检查一次。 */
    if (load.done) return;
    load.done = true;
    var host = document.querySelector('[data-ops-status]');
    if (!host) return;
    host.innerHTML = '<p class="ops-status-note" role="status">正在检查接口状态…</p>';
    Promise.all(CHECKS.map(checkOne)).then(function (results) {
      render(host, results);
    });
  }

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', load);
  } else {
    load();
  }
})();
