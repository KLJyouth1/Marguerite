/* Marguerite 运营后台 · 管控闭环接线（website/admin/governance.js）
 *
 * 只做三件纯前端的事，不写业务逻辑、不写假数据、不做假审核：
 *   1. 审核队列（review-skills.html / review-demos.html）：同源 GET
 *      /api/v1/admin/review/skills|demos（只读）。200 才渲染真实队列
 *      行、启用状态筛选与 5 个处置按钮（通过 / 拒绝 / 冻结 / 恢复 /
 *      移除）；401 / 404 / 网络不可达时原样保留 HTML 里的“未接通”
 *      占位行，按钮保持禁用。选中一行后按钮才可用；点按钮必须先填
 *      处置原因（写入审计日志）；申诉复核按钮不由本文件启用——它要
 *      一个申诉 id，而队列行不带申诉 id（申诉队列页待建；复核接口
 *      POST /api/v1/admin/review/appeals/{id}/decide 已实现并有测试）。
 *   2. 审计日志（audit.html）：同源 GET /api/v1/admin/audit 渲染真实
 *      条目；200 后启用结构化过滤输入与“导出 CSV”按钮（导出走
 *      GET /api/v1/admin/audit/export，服务端记一条 audit.export 日志）。
 *   3. 写操作一律带 X-Admin-CSRF：先读管理台登录流存下的
 *      sessionStorage['mg.admin.pending.csrf']，没有再读
 *      GET /api/admin/login/status 返回的 csrf_token；都没有时照常
 *      发请求，服务端回 403 CSRF_REQUIRED 就原样显示失败原因，不谎称
 *      成功。GET 不需要 CSRF。
 *
 * 部署前提：服务端须已部署且 main.py 已挂载 governance 路由（P5 已挂载，
 * 服务器未部署前本文件所有请求都会失败，页面保持“未接通”——这是诚实
 * 状态，不是 bug）。
 */
(function () {
  'use strict';

  function $(selector, root) {
    return (root || document).querySelector(selector);
  }

  function text(value) {
    if (value === null || value === undefined || value === '') {
      return '接口未返回该字段';
    }
    return String(value);
  }

  function esc(value) {
    return text(value).replace(/&/g, '&amp;').replace(/</g, '&lt;')
      .replace(/>/g, '&gt;').replace(/"/g, '&quot;');
  }

  function fmtTime(ms) {
    if (!ms) return '接口未返回该字段';
    try {
      return new Date(ms).toISOString().replace('T', ' ').replace('Z', ' UTC');
    } catch (e) {
      return '接口未返回该字段';
    }
  }

  function stateName(state) {
    var names = {
      draft: '草稿', submitted: '已提交', scanned: '已扫描（L1）',
      pending_human: '待人工（L2）', auto_rejected: '自动拒绝（L1 失败）',
      published: '已发布', rejected: '已拒绝', reported: '被举报',
      restored: '恢复', removed: '移除', appeal: '申诉'
    };
    return names[state] || text(state);
  }

  /* CSRF：只读管理台登录流已经存下的令牌，不自己造、不猜。 */
  function csrfToken() {
    try {
      var stored = window.sessionStorage.getItem('mg.admin.pending.csrf');
      if (stored) return stored;
    } catch (e) { /* 隐私模式不可用时走下一步 */ }
    return '';
  }

  function fetchCsrfFromStatus() {
    return fetch('/api/admin/login/status', { credentials: 'same-origin' })
      .then(function (r) { return r.ok ? r.json() : null; })
      .then(function (status) {
        return (status && status.csrf_token) || '';
      })
      .catch(function () { return ''; });
  }

  function authedFetch(url, options) {
    var opts = options || {};
    opts.credentials = 'same-origin';
    opts.headers = opts.headers || {};
    if (opts.method && opts.method !== 'GET' && opts.method !== 'HEAD') {
      var token = csrfToken();
      if (token) opts.headers['X-Admin-CSRF'] = token;
    }
    return fetch(url, opts);
  }

  function readError(response, fallback) {
    return response.json().then(function (body) {
      if (body && body.error) return body.error + '（' + (body.code || '') + '）';
      return fallback;
    }).catch(function () { return fallback; });
  }

  /* ---------------------------------------------------------- 审核队列 */
  function wireReviewQueue() {
    var body = $('[data-gov-queue-body]');
    if (!body) return;
    var kind = body.getAttribute('data-gov-kind');
    var note = $('[data-gov-queue-note]');
    var result = $('[data-gov-result]');
    var reasonInput = $('[data-gov-reason]');
    var stateSelect = $('[data-gov-filter-state]');
    var buttons = Array.prototype.slice.call(
      document.querySelectorAll('[data-gov-action]'));
    var selectedId = null;

    function setResult(message) {
      if (result) result.textContent = message;
    }

    function loadQueue() {
      var url = '/api/v1/admin/review/' + kind;
      var state = stateSelect && stateSelect.value
        ? stateSelect.value : '';
      if (state) url += '?state=' + encodeURIComponent(state);
      return authedFetch(url).then(function (r) {
        if (r.status === 401) {
          setResult('未登录（HTTP 401）：请先登录后再查看。');
          return null;
        }
        if (r.status === 404) {
          setResult('审核队列接口未部署（HTTP 404）：后端尚未提供 '
            + '/api/v1/admin/review/' + kind + '；本页只显示“未接通”。');
          return null;
        }
        if (!r.ok) {
          return readError(r, '接口返回 HTTP ' + r.status).then(function (msg) {
            setResult('审核队列接口返回 HTTP ' + r.status + '：' + msg
              + '；本页只显示“未接通”。');
            return null;
          });
        }
        return r.json();
      }).catch(function () {
        setResult('审核队列接口不可达：请检查网络或稍后再试；本页只显示“未接通”。');
        return null;
      }).then(function (data) {
        if (data == null) return;
        renderQueue(data.items || []);
        if (note) {
          note.textContent = '已接通：' + '/api/v1/admin/review/' + kind
            + ' 返回 ' + (data.items || []).length + ' 条；'
            + '空数组时显示“暂无记录”。';
        }
        if (stateSelect) stateSelect.disabled = false;
      });
    }

    function renderQueue(items) {
      selectedId = null;
      buttons.forEach(function (b) { b.disabled = true; });
      if (items.length === 0) {
        var cols = kind === 'skill' ? '10' : '8';
        body.innerHTML = '<tr><td colspan="' + cols + '">暂无记录：接口返回空数组。</td></tr>';
        return;
      }
      var html = '';
      items.forEach(function (item) {
        var cells = '<td>' + esc(item.title) + '</td>'
          + '<td>' + esc(item.author_id) + '</td>';
        if (kind === 'skill') {
          cells += '<td>—</td>';
        }
        cells += '<td>' + fmtTime(item.created_at_ms) + '</td>'
          + '<td>' + esc(item.l1_result || '未跑 L1') + '</td>';
        if (kind === 'skill') {
          cells += '<td>' + esc(item.trust_score) + '</td>';
        }
        cells += '<td>' + esc(stateName(item.state)) + '</td>'
          + '<td>' + esc(item.decided_by || '—') + '</td>'
          + '<td>' + fmtTime(item.decided_at_ms) + '</td>'
          + '<td>' + esc(item.state === 'appeal' ? '申诉中' : '—') + '</td>';
        html += '<tr data-gov-row="' + esc(item.id) + '" tabindex="0">'
          + cells + '</tr>';
      });
      body.innerHTML = html;
      Array.prototype.forEach.call(
        body.querySelectorAll('[data-gov-row]'), function (row) {
          function select() {
            Array.prototype.forEach.call(
              body.querySelectorAll('[data-gov-row]'), function (r) {
                r.removeAttribute('aria-selected');
              });
            row.setAttribute('aria-selected', 'true');
            selectedId = row.getAttribute('data-gov-row');
            buttons.forEach(function (b) { b.disabled = false; });
            setResult('已选：' + selectedId + '。请填处置原因后点按钮；'
              + '原因与操作人会写入审计日志。');
          }
          row.addEventListener('click', select);
          row.addEventListener('keydown', function (e) {
            if (e.key === 'Enter' || e.key === ' ') {
              e.preventDefault();
              select();
            }
          });
        });
    }

    buttons.forEach(function (button) {
      button.addEventListener('click', function () {
        if (!selectedId) {
          setResult('请先在队列里选一行，再点处置按钮。');
          return;
        }
        var reason = reasonInput ? reasonInput.value.trim() : '';
        if (!reason) {
          setResult('处置原因必填（写入审计日志）：请先填原因再点按钮。');
          if (reasonInput) reasonInput.focus();
          return;
        }
        var action = button.getAttribute('data-gov-action');
        button.disabled = true;
        authedFetch('/api/v1/admin/review/' + kind + '/' + selectedId
          + '/' + action, {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ reason: reason })
          }).then(function (r) {
            if (!r.ok) {
              return readError(r, 'HTTP ' + r.status).then(function (msg) {
                setResult('处置失败（HTTP ' + r.status + '）：' + msg
                  + '。未写入任何状态，队列未变。');
              });
            }
            return r.json().then(function (data) {
              var state = data && data.item ? data.item.state : '';
              setResult('已' + button.textContent.trim() + '：' + selectedId
                + '，状态→' + stateName(state) + '；已记审计日志。');
              if (reasonInput) reasonInput.value = '';
              loadQueue();
            });
          }).catch(function () {
            setResult('处置请求不可达：未写入任何状态，队列未变。');
          }).then(function () {
            if (selectedId) button.disabled = false;
          });
      });
    });

    if (stateSelect) {
      stateSelect.addEventListener('change', loadQueue);
    }
    loadQueue();
  }

  /* ---------------------------------------------------------- 审计日志 */
  function wireAudit() {
    var body = $('[data-gov-audit-body]');
    if (!body) return;
    var exportBtn = $('[data-gov-export]');
    var result = $('[data-gov-result]');
    var filters = Array.prototype.slice.call(
      document.querySelectorAll('[data-gov-filter]'));

    function setResult(message) {
      if (result) result.textContent = message;
    }

    function query() {
      var params = new URLSearchParams();
      filters.forEach(function (input) {
        var key = input.getAttribute('data-gov-filter');
        var value = input.value.trim();
        if (!value) return;
        if (key === 'since' || key === 'until') {
          var ms = Date.parse(value + 'T00:00:00Z');
          if (!isNaN(ms)) params.set(key + '_ms', String(ms));
        } else {
          params.set(key, value);
        }
      });
      var qs = params.toString();
      return '/api/v1/admin/audit' + (qs ? '?' + qs : '');
    }

    function loadAudit() {
      return authedFetch(query()).then(function (r) {
        if (r.status === 401) {
          setResult('未登录（HTTP 401）：请先登录后再查看。');
          return null;
        }
        if (r.status === 404) {
          setResult('审计日志接口未部署（HTTP 404）：后端尚未提供 '
            + '/api/v1/admin/audit；本页只显示“未接通”。');
          return null;
        }
        if (!r.ok) {
          return readError(r, 'HTTP ' + r.status).then(function (msg) {
            setResult('审计日志接口返回 HTTP ' + r.status + '：' + msg + '。');
            return null;
          });
        }
        return r.json();
      }).catch(function () {
        setResult('审计日志接口不可达：请检查网络或稍后再试。');
        return null;
      }).then(function (data) {
        if (data == null) return;
        renderAudit(data.entries || []);
        filters.forEach(function (input) { input.disabled = false; });
        if (exportBtn) exportBtn.disabled = false;
      });
    }

    function renderAudit(entries) {
      if (entries.length === 0) {
        body.innerHTML = '<tr><td colspan="5">暂无记录：接口返回空数组。</td></tr>';
        return;
      }
      var html = '';
      entries.forEach(function (e) {
        html += '<tr><td>' + fmtTime(e.created_at_ms) + '</td>'
          + '<td>' + esc(e.actor) + (e.actor_role ? '（' + esc(e.actor_role) + '）' : '') + '</td>'
          + '<td>' + esc(e.action) + '</td>'
          + '<td>' + esc(e.object_type) + ':' + esc(e.object_id) + '</td>'
          + '<td>' + esc(e.result) + '</td></tr>';
      });
      body.innerHTML = html;
    }

    filters.forEach(function (input) {
      input.addEventListener('change', loadAudit);
    });

    if (exportBtn) {
      exportBtn.addEventListener('click', function () {
        exportBtn.disabled = true;
        authedFetch('/api/v1/admin/audit/export').then(function (r) {
          if (!r.ok) {
            return readError(r, 'HTTP ' + r.status).then(function (msg) {
              setResult('导出失败（HTTP ' + r.status + '）：' + msg + '。');
            });
          }
          return r.blob().then(function (blob) {
            var url = URL.createObjectURL(blob);
            var a = document.createElement('a');
            a.href = url;
            a.download = 'marguerite-audit.csv';
            document.body.appendChild(a);
            a.click();
            a.remove();
            setTimeout(function () { URL.revokeObjectURL(url); }, 1000);
            setResult('已导出 CSV；导出操作本身已记一条 audit.export 日志。');
          });
        }).catch(function () {
          setResult('导出请求不可达：未导出任何内容。');
        }).then(function () {
          exportBtn.disabled = false;
        });
      });
    }

    /* 写操作才要 CSRF：先看登录流存下的令牌，没有再问 status 接口。 */
    if (!csrfToken()) {
      fetchCsrfFromStatus().then(function (token) {
        if (!token) return;
        try {
          window.sessionStorage.setItem('mg.admin.pending.csrf', token);
        } catch (e) { /* 隐私模式不阻断读操作 */ }
      });
    }
    loadAudit();
  }

  function init() {
    wireReviewQueue();
    wireAudit();
  }

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', init);
  } else {
    init();
  }
})();
