(function () {
  'use strict';

  var state = {
    csrf: '',
    tab: 'overview',
    queueStatus: 'pending_review',
    runStatus: 'flagged'
  };
  var KIND = {
    skill: '技能', tool: '工具', plugin: '插件', prompt: '提示词', theme: '主题',
    agent: '智能体', workflow: '工作流', design: '设计稿', game: '游戏', work: '作品'
  };
  var STATUS = {
    draft: '草稿', pending_review: '待审核', active: '已上架', rejected: '已驳回', delisted: '已下架'
  };
  var $ = function (sel) { return document.querySelector(sel); };

  function esc(value) {
    return String(value == null ? '' : value)
      .replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;')
      .replace(/"/g, '&quot;').replace(/'/g, '&#39;');
  }
  function money(cents) { return (Number(cents || 0) / 100).toFixed(2); }
  function toast(message, bad) {
    var node = $('#toast');
    node.textContent = message;
    node.className = 'toast show' + (bad ? ' bad' : '');
    clearTimeout(node._timer);
    node._timer = setTimeout(function () { node.className = 'toast'; }, 3000);
  }
  function api(path, options) {
    options = options || {};
    var headers = { accept: 'application/json' };
    if (options.body) headers['content-type'] = 'application/json';
    if (options.method && options.method !== 'GET') headers['X-Admin-CSRF'] = state.csrf;
    return fetch(path, {
      method: options.method || 'GET',
      credentials: 'same-origin',
      headers: headers,
      body: options.body ? JSON.stringify(options.body) : undefined
    }).then(function (response) {
      return response.text().then(function (text) {
        var data = null;
        try { data = text ? JSON.parse(text) : null; } catch (e) { data = null; }
        if (!response.ok) {
          var error = new Error((data && (data.detail || data.error)) || ('HTTP ' + response.status));
          error.status = response.status;
          throw error;
        }
        return data;
      });
    });
  }

  function boot() {
    fetch('/api/admin/session', { credentials: 'same-origin', headers: { accept: 'application/json' } })
      .then(function (response) {
        if (!response.ok) throw new Error('admin session ' + response.status);
        return response.json();
      })
      .then(function (session) {
        if (!session || session.mfa_verified !== true) throw new Error('mfa required');
        state.csrf = session.csrf_token || '';
        var gate = $('#gate');
        if (gate) gate.hidden = true;
        $('#app').hidden = false;
        loadTab();
      })
      .catch(function () {
        window.location.replace('/admin/login?next=' + encodeURIComponent('/eco-admin/'));
      });
  }

  function setStatus(ok) {
    var node = $('#status');
    node.setAttribute('data-bad', ok ? 'false' : 'true');
    node.innerHTML = '<i></i>' + (ok ? '已连接' : '连接异常');
  }

  function loadTab() {
    setStatus(true);
    if (state.tab === 'overview') return loadOverview();
    if (state.tab === 'queue') return loadQueue();
    if (state.tab === 'payouts') return loadPayouts();
    if (state.tab === 'runs') return loadRuns();
  }

  function loadOverview() {
    api('/api/eco/admin/summary').then(function (summary) {
      var metrics = [
        ['成交额', '¥' + money(summary.gmv_cents), summary.orders + ' 笔已支付'],
        ['待审核', summary.pending_review, '需要人工决策'],
        ['已上架', summary.active_listings, '当前可售'],
        ['异常对局', summary.flagged_runs, '不计收益，待复核']
      ];
      $('#metrics').innerHTML = metrics.map(function (item) {
        return '<div class="metric"><div class="metric__label">' + esc(item[0]) + '</div>'
          + '<div class="metric__num">' + esc(item[1]) + '</div><div class="metric__note">' + esc(item[2]) + '</div></div>';
      }).join('');
    }).catch(function (error) { setStatus(false); toast('概览加载失败：' + error.message, true); });

    api('/api/eco/admin/queue?status=pending_review').then(function (data) {
      var items = (data.items || []).slice(0, 5);
      $('#overview-queue').innerHTML = items.length ? items.map(function (item) {
        return '<div class="item"><div class="item__head"><div><p class="item__title">' + esc(item.title) + '</p>'
          + '<div class="item__meta">' + esc(KIND[item.kind] || item.kind) + ' · v' + esc(item.version) + ' · ¥' + money(item.price_cents) + '</div></div>'
          + '<span class="pill pill--warn">待审核</span></div></div>';
      }).join('') : '<div class="empty">没有待审作品。</div>';
    }).catch(function () {});
  }

  function loadQueue() {
    $('#queue-list').innerHTML = '<div class="empty">正在读取审核队列…</div>';
    api('/api/eco/admin/queue?status=' + encodeURIComponent(state.queueStatus)).then(function (data) {
      var items = data.items || [];
      $('#queue-count').textContent = items.length + ' 件';
      $('#queue-list').innerHTML = items.length ? items.map(queueItem).join('') : '<div class="empty">该状态下没有作品。</div>';
      Array.prototype.forEach.call(document.querySelectorAll('[data-review]'), function (button) {
        button.addEventListener('click', function () {
          var id = button.getAttribute('data-id');
          var decision = button.getAttribute('data-review');
          var reason = decision === 'reject' ? (prompt('驳回原因（会写入审核记录）') || '不符合上架规则') : '';
          button.disabled = true;
          api('/api/eco/admin/listings/' + encodeURIComponent(id) + '/review', {
            method: 'POST', body: { decision: decision, reason: reason }
          }).then(function () {
            toast('已' + ({ approve: '通过', reject: '驳回', delist: '下架' })[decision]);
            loadQueue();
          }).catch(function (error) { button.disabled = false; toast(error.message, true); });
        });
      });
    }).catch(function (error) {
      setStatus(false);
      $('#queue-list').innerHTML = '<div class="empty">加载失败：' + esc(error.message) + '</div>';
    });
  }

  function queueItem(item) {
    return '<div class="item"><div class="item__head"><div>'
      + '<p class="item__title">' + esc(item.title) + '</p>'
      + '<div class="item__meta">' + esc(KIND[item.kind] || item.kind) + ' · v' + esc(item.version)
      + ' · ¥' + money(item.price_cents) + ' · ' + esc(item.creator_name || item.creator_id) + '</div>'
      + '<div class="item__meta">' + esc(item.summary) + '</div>'
      + '<div class="item__meta"><a href="' + esc(item.external_url) + '" target="_blank" rel="noopener noreferrer nofollow">外部链接</a>'
      + (item.sha256 ? ' · SHA-256 ' + esc(item.sha256.slice(0, 16)) + '…' : ' · 未提供哈希') + '</div>'
      + '</div><div class="item__actions">'
      + (item.status === 'pending_review' ? '<button class="btn btn--sm btn--ok" type="button" data-review="approve" data-id="' + esc(item.id) + '">通过</button>'
        + '<button class="btn btn--sm btn--bad" type="button" data-review="reject" data-id="' + esc(item.id) + '">驳回</button>' : '')
      + (item.status === 'active' ? '<button class="btn btn--sm btn--bad" type="button" data-review="delist" data-id="' + esc(item.id) + '">下架</button>' : '')
      + '<span class="pill">' + esc(STATUS[item.status] || item.status) + '</span></div></div></div>';
  }

  function loadPayouts() {
    api('/api/eco/admin/payouts').then(function (data) {
      var rows = (data.items || []).map(function (item) {
        return '<tr><td>' + esc(item.display_name) + '</td><td class="num">' + item.orders + '</td>'
          + '<td class="num">¥' + money(item.gross_cents) + '</td><td class="num">' + (item.commission_bps / 100) + '%</td>'
          + '<td class="num">¥' + money(item.net_cents) + '</td><td>T+' + item.settlement_days + '</td></tr>';
      });
      $('#payout-table tbody').innerHTML = rows.length ? rows.join('') : '<tr><td colspan="6">暂无已支付订单。</td></tr>';
    }).catch(function (error) { setStatus(false); toast(error.message, true); });
  }

  function loadRuns() {
    $('#run-list').innerHTML = '<div class="empty">正在读取对局…</div>';
    api('/api/eco/admin/runs?status=' + encodeURIComponent(state.runStatus)).then(function (data) {
      var items = data.items || [];
      $('#run-count').textContent = items.length + ' 局';
      $('#run-list').innerHTML = items.length ? items.map(function (item) {
        var bad = item.result === 'flagged';
        return '<div class="item"><div class="item__head"><div><p class="item__title">' + esc(item.map) + ' · ' + esc(item.tier)
          + ' · ' + esc(item.result) + '</p><div class="item__meta">用户 ' + esc(item.user_id)
          + ' · 击杀 ' + item.kills + ' · 爆头 ' + item.headshots + ' · 搜刮 ' + item.loot_value
          + ' · 时长 ' + item.duration_seconds + 's</div>'
          + '<div class="item__meta">完整度 ' + item.integrity_score + ' · 收益 ' + item.points_awarded + ' 积分</div>'
          + (item.flags && item.flags.length ? '<div class="item__meta">标记：' + item.flags.map(esc).join('、') + '</div>' : '')
          + '</div><span class="pill ' + (bad ? 'pill--bad' : 'pill--ok') + '">' + esc(item.result) + '</span></div></div>';
      }).join('') : '<div class="empty">暂无对局。</div>';
    }).catch(function (error) { setStatus(false); $('#run-list').innerHTML = '<div class="empty">' + esc(error.message) + '</div>'; });
  }

  function bind() {
    Array.prototype.forEach.call(document.querySelectorAll('[data-tab]'), function (button) {
      button.addEventListener('click', function () {
        state.tab = button.getAttribute('data-tab');
        Array.prototype.forEach.call(document.querySelectorAll('[data-tab]'), function (node) {
          node.classList.toggle('is-on', node === button);
        });
        var titles = { overview: '运营概览', queue: '审核队列', payouts: '结算', runs: '异常对局' };
        $('#title').textContent = titles[state.tab] || '运营';
        ['overview', 'queue', 'payouts', 'runs'].forEach(function (name) {
          $('#view-' + name).hidden = name !== state.tab;
        });
        loadTab();
      });
    });
    $('#queue-status').addEventListener('change', function () { state.queueStatus = this.value; loadQueue(); });
    $('#run-status').addEventListener('change', function () { state.runStatus = this.value; loadRuns(); });
    $('#refresh').addEventListener('click', loadTab);
    $('#logout').addEventListener('click', function () {
      fetch('/api/admin/logout', {
        method: 'POST', credentials: 'same-origin',
        headers: { 'X-Admin-CSRF': state.csrf, accept: 'application/json' }
      }).finally(function () { window.location.replace('/admin/login'); });
    });
  }

  bind();
  boot();
}());
