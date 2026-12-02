/* Marguerite 运营后台 · 管控闭环接线（website/admin/governance.js）
 *
 * 只做三件纯前端的事，不写业务逻辑、不写假数据、不做假审核：
 *   1. 审核队列（review-skills.html / review-demos.html）：同源 GET
 *      /api/v1/admin/review/skills|demos（只读）。200 才渲染真实队列
 *      行、启用状态筛选与 5 个处置按钮（通过 / 拒绝 / 冻结 / 恢复 /
 *      移除）；401 / 404 / 网络不可达时原样保留 HTML 里的“未接通”
 *      占位行，按钮保持禁用。选中一行后按钮才可用；点按钮必须先填
 *      处置原因（写入审计日志）。L1 筛选在已加载的队列上做客户端过滤
 *      （l1_result）；“跑 L1 自动扫描”调真实扫描接口
 *      POST /review/{kind}/{id}/l1/scan（服务端 l1scan.py），“查看
 *      L1 扫描报告”调 GET /review/{kind}/{id}/l1。申诉复核不由本文件
 *      直接做：选中行后“申诉复核”链接带 target_id 去申诉队列页
 *      （review-appeals.html），复核在那里按申诉 id 调 decide 接口。
 *   2. 用户列表与详情（users.html / user-detail.html，D-06）：同源
 *      GET /api/v1/admin/users（分页 / 搜索 / 状态筛选）与
 *      GET /api/v1/admin/users/{id}；200 才渲染真实行、启用搜索、
 *      筛选与导出 CSV（GET /users/export）；选中一行后警告 / 禁言 /
 *      停用三个按钮才可用，调真实 POST /users/{id}/{action} 并必填
 *      处置原因。删除用户没有后端（删号不可逆，需 Noah 单独确认），
 *      两页都没有删除按钮，危险区只写明原因。
 *   3. 申诉队列（review-appeals.html，D-07）：同源
 *      GET /api/v1/admin/review/appeals；行里带 appeal id，选中后
 *      “申诉成立 / 维持原判”调真实
 *      POST /review/appeals/{id}/decide（必填复核结论）；每行显示
 *      14 天截止（due_at_ms）与是否超期；换人复核由服务端强制，
 *      同一人点复核会原样显示 403 APPEAL_SAME_REVIEWER。
 *   4. 审计日志（audit.html）：同源 GET /api/v1/admin/audit 渲染真实
 *      条目；200 后启用结构化过滤输入与“导出 CSV”按钮（导出走
 *      GET /api/v1/admin/audit/export，服务端记一条 audit.export 日志）。
 *   5. 写操作一律带 X-Admin-CSRF：先读管理台登录流存下的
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
    var l1Select = $('[data-gov-filter-l1]');
    var lastItems = [];
    var buttons = Array.prototype.slice.call(
      document.querySelectorAll('[data-gov-action]'));
    var selectedId = null;

    function setResult(message) {
      if (result) result.textContent = message;
    }

    function l1FilterValue() {
      return l1Select ? l1Select.value : '';
    }

    function applyL1Filter(items) {
      var f = l1FilterValue();
      if (!f) return items;
      if (f === 'unscanned') {
        return items.filter(function (it) { return !it.l1_result; });
      }
      return items.filter(function (it) { return it.l1_result === f; });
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
        lastItems = data.items || [];
        renderQueue(applyL1Filter(lastItems));
        if (note) {
          note.textContent = '已接通：' + '/api/v1/admin/review/' + kind
            + ' 返回 ' + lastItems.length + ' 条；'
            + '空数组时显示“暂无记录”。';
        }
        if (stateSelect) stateSelect.disabled = false;
        if (l1Select) l1Select.disabled = false;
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
            var appealsLink = $('[data-gov-appeals-link]');
            if (appealsLink) {
              appealsLink.href = 'review-appeals.html?target_id='
                + encodeURIComponent(selectedId);
            }
            var scanBtn = $('[data-gov-scan-run]');
            if (scanBtn) scanBtn.disabled = false;
            var scanReportBtn = $('[data-gov-scan-report-btn]');
            if (scanReportBtn) scanReportBtn.disabled = false;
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
    if (l1Select) {
      l1Select.addEventListener('change', function () {
        renderQueue(applyL1Filter(lastItems));
      });
    }
    wireL1Scan(kind, function () { return selectedId; }, setResult, loadQueue);
    loadQueue();
  }

  /* ---------------------------------------------------------- L1 自动扫描 */
  function wireL1Scan(kind, getSelectedId, setResult, reloadQueue) {
    var runBtn = $('[data-gov-scan-run]');
    if (!runBtn) return;
    var reportBtn = $('[data-gov-scan-report-btn]');
    var manifestInput = $('[data-gov-scan-manifest]');
    var contentInput = $('[data-gov-scan-content]');
    var testInput = $('[data-gov-scan-report]');
    var resultBox = $('[data-gov-scan-result]');

    function showScan(scan) {
      if (!resultBox) return;
      var html = '<p>扫描结果：'
        + (scan.passed ? '通过' : '失败') + '。</p><ul>';
      var names = {
        manifest_ok: 'manifest 校验', tests_passed: '测试必须通过',
        permission_list_ok: '权限清单逐项有理由', secret_scan_ok: '密钥扫描'
      };
      Object.keys(scan.checks || {}).forEach(function (key) {
        html += '<li>' + esc(names[key] || key) + '：'
          + (scan.checks[key] ? '通过' : '失败') + ' — '
          + esc((scan.details || {})[key] || '') + '</li>';
      });
      html += '</ul>';
      if (!scan.passed) {
        html += '<p>失败直接拒，不进人工队列；已记审计日志。</p>';
      }
      resultBox.innerHTML = html;
    }

    runBtn.addEventListener('click', function () {
      var selectedId = getSelectedId();
      if (!selectedId) {
        setResult('请先在队列里选一行，再跑 L1 自动扫描。');
        return;
      }
      var manifestText = manifestInput ? manifestInput.value.trim() : '';
      var payload = {
        content: contentInput ? contentInput.value : '',
        test_report: testInput ? testInput.value : null
      };
      if (manifestText) payload.manifest_text = manifestText;
      runBtn.disabled = true;
      authedFetch('/api/v1/admin/review/' + kind + '/' + selectedId
        + '/l1/scan', {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify(payload)
        }).then(function (r) {
          if (!r.ok) {
            return readError(r, 'HTTP ' + r.status).then(function (msg) {
              setResult('L1 扫描失败（HTTP ' + r.status + '）：' + msg
                + '。未写入任何状态，队列未变。');
            });
          }
          return r.json().then(function (data) {
            showScan(data.scan);
            setResult('L1 扫描完成：' + selectedId + '，状态→'
              + stateName(data.item.state) + '；已记审计日志。');
            reloadQueue();
          });
        }).catch(function () {
          setResult('L1 扫描请求不可达：未写入任何状态，队列未变。');
        }).then(function () {
          if (getSelectedId()) runBtn.disabled = false;
        });
    });

    if (reportBtn) {
      reportBtn.addEventListener('click', function () {
        var selectedId = getSelectedId();
        if (!selectedId) {
          setResult('请先在队列里选一行，再查看 L1 扫描报告。');
          return;
        }
        authedFetch('/api/v1/admin/review/' + kind + '/' + selectedId
          + '/l1').then(function (r) {
            if (!r.ok) {
              return readError(r, 'HTTP ' + r.status).then(function (msg) {
                setResult('扫描报告接口返回 HTTP ' + r.status + '：' + msg + '。');
              });
            }
            return r.json().then(function (data) {
              var scans = data.scans || [];
              if (scans.length === 0) {
                setResult('该对象还没有自动扫描记录（人工上报的核对只记在审计日志里，不在这里）。');
                return;
              }
              showScan(scans[0]);
              setResult('最近一次自动扫描：' + fmtTime(scans[0].created_at_ms)
                + '，共 ' + scans.length + ' 次记录。');
            });
          }).catch(function () {
            setResult('扫描报告请求不可达。');
          });
      });
    }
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

  /* ---------------------------------------------------------- 用户列表与详情 */
  function wireUsers() {
    var listBody = $('[data-gov-users-body]');
    var detailRoot = $('[data-gov-user-detail]');
    if (!listBody && !detailRoot) return;
    var result = $('[data-gov-result]');
    var reasonInput = $('[data-gov-user-reason]');
    var actionButtons = Array.prototype.slice.call(
      document.querySelectorAll('[data-gov-user-action]'));
    var selectedId = null;

    function setResult(message) {
      if (result) result.textContent = message;
    }

    function gradeName(grade) {
      var names = { G0: '观察', G1: '警告', G2: '限流', G3: '冻结', G4: '封禁' };
      return grade ? names[grade] || grade : '正常';
    }

    function doUserAction(action, button) {
      if (!selectedId) {
        setResult('请先在列表里选一行，再点处置按钮。');
        return;
      }
      var reason = reasonInput ? reasonInput.value.trim() : '';
      if (!reason) {
        setResult('处置原因必填（写入审计日志）：请先填原因再点按钮。');
        if (reasonInput) reasonInput.focus();
        return;
      }
      button.disabled = true;
      authedFetch('/api/v1/admin/users/' + encodeURIComponent(selectedId)
        + '/' + action, {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({ reason: reason })
        }).then(function (r) {
          if (!r.ok) {
            return readError(r, 'HTTP ' + r.status).then(function (msg) {
              setResult('处置失败（HTTP ' + r.status + '）：' + msg
                + '。未写入任何状态。');
            });
          }
          return r.json().then(function (data) {
            setResult('已处置：' + selectedId + ' → '
              + esc(data.action || action) + '；已记审计日志。');
            if (reasonInput) reasonInput.value = '';
            if (listBody) loadUsers();
            if (detailRoot) loadDetail();
          });
        }).catch(function () {
          setResult('处置请求不可达：未写入任何状态。');
        }).then(function () {
          if (selectedId) button.disabled = false;
        });
    }

    actionButtons.forEach(function (button) {
      button.addEventListener('click', function () {
        doUserAction(button.getAttribute('data-gov-user-action'), button);
      });
    });

    /* ---- 列表页 ---- */
    var offset = 0;
    var limit = 50;
    var searchInput = $('[data-gov-user-search]');
    var statusSelect = $('[data-gov-user-status]');
    var exportBtn = $('[data-gov-user-export]');
    var note = $('[data-gov-users-note]');
    var totalEl = $('[data-gov-users-total]');
    var prevBtn = $('[data-gov-users-prev]');
    var nextBtn = $('[data-gov-users-next]');

    function loadUsers() {
      if (!listBody) return;
      var params = new URLSearchParams();
      if (searchInput && searchInput.value.trim()) {
        params.set('q', searchInput.value.trim());
      }
      if (statusSelect && statusSelect.value) {
        params.set('status', statusSelect.value);
      }
      params.set('limit', String(limit));
      params.set('offset', String(offset));
      authedFetch('/api/v1/admin/users?' + params.toString())
        .then(function (r) {
          if (r.status === 401) {
            setResult('未登录（HTTP 401）：请先登录后再查看。');
            return null;
          }
          if (r.status === 404) {
            setResult('用户列表接口未部署（HTTP 404）：后端尚未提供 '
              + '/api/v1/admin/users；本页只显示“未接通”。');
            return null;
          }
          if (!r.ok) {
            return readError(r, 'HTTP ' + r.status).then(function (msg) {
              setResult('用户列表接口返回 HTTP ' + r.status + '：' + msg
                + '；本页只显示“未接通”。');
              return null;
            });
          }
          return r.json();
        }).catch(function () {
          setResult('用户列表接口不可达：请检查网络或稍后再试；本页只显示“未接通”。');
          return null;
        }).then(function (data) {
          if (data == null) return;
          renderUsers(data.users || []);
          if (note) {
            note.textContent = '已接通：/api/v1/admin/users 返回 '
              + (data.users || []).length + ' 条；空数组时显示“暂无记录”。';
          }
          if (totalEl) {
            totalEl.textContent = '共 ' + data.total + ' 人（第 '
              + (offset + 1) + '–' + (offset + (data.users || []).length)
              + ' 条）。';
          }
          if (prevBtn) prevBtn.disabled = offset === 0;
          if (nextBtn) {
            nextBtn.disabled = offset + (data.users || []).length >= data.total;
          }
          if (searchInput) searchInput.disabled = false;
          if (statusSelect) statusSelect.disabled = false;
          if (exportBtn) exportBtn.disabled = false;
        });
    }

    function renderUsers(users) {
      selectedId = null;
      actionButtons.forEach(function (b) { b.disabled = true; });
      if (users.length === 0) {
        listBody.innerHTML = '<tr><td colspan="8">暂无记录：接口返回空数组。</td></tr>';
        return;
      }
      var html = '';
      users.forEach(function (u) {
        var ident = esc(u.display_name || '') + '<br>'
          + esc(u.id)
          + (u.email_hidden ? '<br>邮箱仅所有者与管理员可见'
            : (u.email ? '<br>' + esc(u.email) : ''));
        var roles = (u.memberships || []).map(function (m) {
          return esc(m.org_id) + ':' + esc(m.role);
        }).join('<br>') || '—';
        var counts = u.related_counts || {};
        html += '<tr data-gov-user-row="' + esc(u.id) + '" tabindex="0">'
          + '<td>' + ident + '</td>'
          + '<td>' + fmtTime(u.created_at_ms) + '</td>'
          + '<td>' + fmtTime(u.last_active_ms) + '</td>'
          + '<td>' + esc(u.status) + '</td>'
          + '<td>' + roles + '</td>'
          + '<td>订单 ' + esc(counts.orders == null ? '—' : counts.orders)
          + ' / Skill ' + esc(counts.skills == null ? '—' : counts.skills)
          + ' / Demo ' + esc(counts.demos == null ? '—' : counts.demos)
          + '</td>'
          + '<td>' + esc(u.trust_score) + '</td>'
          + '<td>' + esc(gradeName(u.governance_grade))
          + (u.active_strike_count
            ? '（' + esc(u.active_strike_count) + ' 次有效 strike）' : '')
          + '</td></tr>';
      });
      listBody.innerHTML = html;
      Array.prototype.forEach.call(
        listBody.querySelectorAll('[data-gov-user-row]'), function (row) {
          function select() {
            Array.prototype.forEach.call(
              listBody.querySelectorAll('[data-gov-user-row]'),
              function (r) { r.removeAttribute('aria-selected'); });
            row.setAttribute('aria-selected', 'true');
            selectedId = row.getAttribute('data-gov-user-row');
            actionButtons.forEach(function (b) { b.disabled = false; });
            setResult('已选：' + selectedId + '。请填处置原因后点按钮；'
              + '原因与操作人会写入审计日志。详情页：user-detail.html?id='
              + selectedId);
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

    if (searchInput) {
      searchInput.addEventListener('change', function () {
        offset = 0;
        loadUsers();
      });
    }
    if (statusSelect) {
      statusSelect.addEventListener('change', function () {
        offset = 0;
        loadUsers();
      });
    }
    if (prevBtn) {
      prevBtn.addEventListener('click', function () {
        offset = Math.max(0, offset - limit);
        loadUsers();
      });
    }
    if (nextBtn) {
      nextBtn.addEventListener('click', function () {
        offset += limit;
        loadUsers();
      });
    }
    if (exportBtn) {
      exportBtn.addEventListener('click', function () {
        exportBtn.disabled = true;
        authedFetch('/api/v1/admin/users/export').then(function (r) {
          if (!r.ok) {
            return readError(r, 'HTTP ' + r.status).then(function (msg) {
              setResult('导出失败（HTTP ' + r.status + '）：' + msg + '。');
            });
          }
          return r.blob().then(function (blob) {
            var url = URL.createObjectURL(blob);
            var a = document.createElement('a');
            a.href = url;
            a.download = 'marguerite-users.csv';
            document.body.appendChild(a);
            a.click();
            a.remove();
            setTimeout(function () { URL.revokeObjectURL(url); }, 1000);
            setResult('已导出 CSV；导出操作本身已记一条 users.export 日志。');
          });
        }).catch(function () {
          setResult('导出请求不可达：未导出任何内容。');
        }).then(function () {
          exportBtn.disabled = false;
        });
      });
    }

    /* ---- 详情页 ---- */
    function loadDetail() {
      if (!detailRoot) return;
      var params = new URLSearchParams(window.location.search);
      var userId = params.get('id');
      if (!userId) {
        setResult('详情页须带 ?id=… 打开（由用户列表页链接进入）。');
        return;
      }
      selectedId = userId;
      authedFetch('/api/v1/admin/users/' + encodeURIComponent(userId))
        .then(function (r) {
          if (r.status === 401) {
            setResult('未登录（HTTP 401）：请先登录后再查看。');
            return null;
          }
          if (r.status === 404) {
            setResult('用户不存在（HTTP 404）：' + userId + '。');
            return null;
          }
          if (!r.ok) {
            return readError(r, 'HTTP ' + r.status).then(function (msg) {
              setResult('用户详情接口返回 HTTP ' + r.status + '：' + msg + '。');
              return null;
            });
          }
          return r.json();
        }).catch(function () {
          setResult('用户详情接口不可达：请检查网络或稍后再试。');
          return null;
        }).then(function (u) {
          if (u == null) return;
          actionButtons.forEach(function (b) { b.disabled = false; });
          renderDetail(u);
        });
    }

    function renderDetail(u) {
      var basic = $('[data-gov-user-basic]');
      if (basic) {
        var rows = [
          ['用户标识', u.id],
          ['展示名', u.display_name || '—'],
          ['邮箱', u.email_hidden ? '仅所有者与管理员可见' : (u.email || '—')],
          ['注册时间', fmtTime(u.created_at_ms)],
          ['最后活跃', fmtTime(u.last_active_ms)],
          ['状态', u.status],
          ['信任分', String(u.trust_score)],
          ['治理处置', gradeName(u.governance_grade)
            + (u.active_strike_count
              ? '（' + u.active_strike_count + ' 次有效 strike）' : '')]
        ];
        var html = '';
        rows.forEach(function (pair) {
          html += '<tr><td>' + esc(pair[0]) + '</td><td>'
            + esc(pair[1]) + '</td></tr>';
        });
        basic.innerHTML = html;
      }
      var related = $('[data-gov-user-related]');
      if (related) {
        var counts = u.related_counts || {};
        related.innerHTML = '<tr><td>订单</td><td>'
          + esc(counts.orders == null ? '接口未返回该字段' : counts.orders)
          + '</td><td>逐条列表接口未实现，只给计数。</td></tr>'
          + '<tr><td>Skill</td><td>'
          + esc(counts.skills == null ? '接口未返回该字段' : counts.skills)
          + '</td><td>逐条列表接口未实现，只给计数。</td></tr>'
          + '<tr><td>Demo</td><td>'
          + esc(counts.demos == null ? '接口未返回该字段' : counts.demos)
          + '</td><td>逐条列表接口未实现，只给计数。</td></tr>';
      }
      var timeline = $('[data-gov-user-timeline]');
      if (timeline) {
        var records = u.penalty_records || [];
        if (records.length === 0) {
          timeline.innerHTML = '<tr><td colspan="4">暂无处置记录。</td></tr>';
        } else {
          var thtml = '';
          records.forEach(function (rec) {
            thtml += '<tr><td>' + fmtTime(rec.created_at_ms) + '</td>'
              + '<td>' + esc(rec.action || rec.grade || '—') + '</td>'
              + '<td>' + esc(rec.reason || '—') + '</td>'
              + '<td>' + (rec.revoked ? '已撤销（申诉成立）'
                : (rec.expired ? '已过期' : '有效')) + '</td></tr>';
          });
          timeline.innerHTML = thtml;
        }
      }
    }

    loadUsers();
    loadDetail();
  }

  /* ---------------------------------------------------------- 申诉队列 */
  function wireAppeals() {
    var body = $('[data-gov-appeals-body]');
    if (!body) return;
    var note = $('[data-gov-appeals-note]');
    var result = $('[data-gov-result]');
    var noteInput = $('[data-gov-appeal-note]');
    var filterSelect = $('[data-gov-appeals-filter]');
    var buttons = Array.prototype.slice.call(
      document.querySelectorAll('[data-gov-appeal-decide]'));
    var selectedId = null;
    var targetFilter = null;
    try {
      targetFilter = new URLSearchParams(window.location.search)
        .get('target_id');
    } catch (e) { /* 忽略 */ }

    function setResult(message) {
      if (result) result.textContent = message;
    }

    function dueText(appeal) {
      var now = Date.now();
      var diffDays = Math.floor((appeal.due_at_ms - now) / 86400000);
      if (appeal.status !== 'open') return fmtTime(appeal.due_at_ms);
      if (diffDays < 0) return '已超期 ' + (-diffDays) + ' 天（'
        + fmtTime(appeal.due_at_ms) + '）';
      if (diffDays === 0) return '今天截止（' + fmtTime(appeal.due_at_ms) + '）';
      return '剩 ' + diffDays + ' 天（' + fmtTime(appeal.due_at_ms) + '）';
    }

    function loadAppeals() {
      var url = '/api/v1/admin/review/appeals';
      var status = filterSelect && filterSelect.value
        ? filterSelect.value : '';
      if (status) url += '?status=' + encodeURIComponent(status);
      authedFetch(url).then(function (r) {
        if (r.status === 401) {
          setResult('未登录（HTTP 401）：请先登录后再查看。');
          return null;
        }
        if (r.status === 404) {
          setResult('申诉队列接口未部署（HTTP 404）：后端尚未提供 '
            + '/api/v1/admin/review/appeals；本页只显示“未接通”。');
          return null;
        }
        if (!r.ok) {
          return readError(r, 'HTTP ' + r.status).then(function (msg) {
            setResult('申诉队列接口返回 HTTP ' + r.status + '：' + msg
              + '；本页只显示“未接通”。');
            return null;
          });
        }
        return r.json();
      }).catch(function () {
        setResult('申诉队列接口不可达：请检查网络或稍后再试；本页只显示“未接通”。');
        return null;
      }).then(function (data) {
        if (data == null) return;
        var items = data.items || [];
        if (targetFilter) {
          items = items.filter(function (a) {
            return a.target_id === targetFilter;
          });
          if (note) {
            note.textContent = '已按审核对象 ' + targetFilter
              + ' 过滤（由审核队列页带入）；共 ' + items.length + ' 条。';
          }
        } else if (note) {
          note.textContent = '已接通：/api/v1/admin/review/appeals 返回 '
            + items.length + ' 条；空数组时显示“暂无记录”。';
        }
        renderAppeals(items);
        if (filterSelect) filterSelect.disabled = false;
      });
    }

    function renderAppeals(items) {
      selectedId = null;
      buttons.forEach(function (b) { b.disabled = true; });
      if (items.length === 0) {
        body.innerHTML = '<tr><td colspan="8">暂无记录：接口返回空数组。</td></tr>';
        return;
      }
      var statusNames = { open: '待复核', upheld: '申诉成立', rejected: '维持原判' };
      var html = '';
      items.forEach(function (a) {
        html += '<tr data-gov-appeal-row="' + esc(a.id) + '" tabindex="0">'
          + '<td>' + esc(a.id) + '</td>'
          + '<td>' + esc(a.target_type) + ':' + esc(a.target_id) + '</td>'
          + '<td>' + esc(a.appellant_id) + '</td>'
          + '<td>' + esc(a.original_actor || '—') + '</td>'
          + '<td>' + esc(a.reason) + '</td>'
          + '<td>' + esc(statusNames[a.status] || a.status) + '</td>'
          + '<td>' + esc(dueText(a)) + '</td>'
          + '<td>' + esc(a.decided_by || '—')
          + (a.decision_note ? '<br>' + esc(a.decision_note) : '')
          + '</td></tr>';
      });
      body.innerHTML = html;
      Array.prototype.forEach.call(
        body.querySelectorAll('[data-gov-appeal-row]'), function (row) {
          function select() {
            Array.prototype.forEach.call(
              body.querySelectorAll('[data-gov-appeal-row]'),
              function (r) { r.removeAttribute('aria-selected'); });
            row.setAttribute('aria-selected', 'true');
            selectedId = row.getAttribute('data-gov-appeal-row');
            buttons.forEach(function (b) { b.disabled = false; });
            setResult('已选申诉：' + selectedId
              + '。复核必须由未参与首次处置的人做，同一个人点复核会返回 403；'
              + '请填复核结论后点按钮。');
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
          setResult('请先在队列里选一行，再点复核按钮。');
          return;
        }
        var noteText = noteInput ? noteInput.value.trim() : '';
        if (!noteText) {
          setResult('复核结论必填（写入审计日志）：请先填结论再点按钮。');
          if (noteInput) noteInput.focus();
          return;
        }
        var uphold = button.getAttribute('data-gov-appeal-decide')
          === 'upheld';
        button.disabled = true;
        authedFetch('/api/v1/admin/review/appeals/' + selectedId
          + '/decide', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ uphold: uphold, note: noteText })
          }).then(function (r) {
            if (!r.ok) {
              return readError(r, 'HTTP ' + r.status).then(function (msg) {
                setResult('复核失败（HTTP ' + r.status + '）：' + msg
                  + '。未写入任何状态，队列未变。');
              });
            }
            return r.json().then(function (data) {
              var appeal = data.appeal || {};
              var late = appeal.decided_at_ms
                && appeal.due_at_ms
                && appeal.decided_at_ms > appeal.due_at_ms;
              setResult('已复核：' + selectedId + ' → '
                + (appeal.status === 'upheld' ? '申诉成立' : '维持原判')
                + (late ? '（已超 14 天时限，结论仍有效，但超期已记审计）' : '')
                + '；已记审计日志。');
              if (noteInput) noteInput.value = '';
              loadAppeals();
            });
          }).catch(function () {
            setResult('复核请求不可达：未写入任何状态，队列未变。');
          }).then(function () {
            if (selectedId) button.disabled = false;
          });
      });
    });

    if (filterSelect) {
      filterSelect.addEventListener('change', loadAppeals);
    }
    loadAppeals();
  }

  function init() {
    wireReviewQueue();
    wireUsers();
    wireAppeals();
    wireAudit();
  }

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', init);
  } else {
    init();
  }
})();
