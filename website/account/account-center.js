/* Marguerite 官网 · 个人中心共享脚本（account-center.js）
 *
 * 只做三件本地真实的事，不写业务逻辑、不写假数据：
 *   1. 未接通的按钮一律禁用（HTML 里已写 disabled，这里再兜底一次，
 *      并给样式化的假链接加 aria-disabled，点了不出假成功提示）。
 *   2. Mallow 雏菊成长读本机 localStorage（存储键
 *      `marguerite.mallow.growth.v1`，全部本地、不上传）。
 *      读不到或解析失败时显示默认种子态，不编造亲密度、连续天数与装扮。
 *   3. 设置页的外观 / 语言 / 减动效偏好只存本机 localStorage
 *     （`marguerite.account.prefs.v1`），不写回服务器。
 *   4. 设置页的“我的处罚记录”：只读 GET
 *      /api/v1/account/governance/records（P5 已实现），只返回本人数据；
 *      401 → 登录引导、404 → 接口未部署、空数组 → “暂无记录”。
 *
 * 诚实状态口径的参照是 usage.js（只读 GET + 按状态码分支 +
 * 缺失字段写“接口未返回该字段”）。本文件第 4、5 节各拉一个真实接口：
 * 设置页的“我的处罚记录”读 GET /api/v1/account/governance/records、
 * skills.html 的“我发布的 Skill”读 GET
 * /api/v1/account/governance/review（P5 管控闭环规则引擎已实现并挂载）；
 * 除此之外本文件不发任何 fetch。
 * 登录态沿用 login-host-guard.js 的模式（见各页引入的
 * ../login-host-guard.js 与 [data-login-host-note] 占位）。
 */
(function () {
  'use strict';

  var MISSING = '接口未返回该字段';
  var GROWTH_KEY = 'marguerite.mallow.growth.v1';
  var PREFS_KEY = 'marguerite.account.prefs.v1';

  function $(selector, root) {
    return (root || document).querySelector(selector);
  }

  function $$(selector, root) {
    return Array.prototype.slice.call((root || document).querySelectorAll(selector));
  }

  /** 缺失值不猜、不补 0（usage.js 的 text() 同款口径）。 */
  function text(value) {
    if (value === null || value === undefined || value === '') return MISSING;
    return String(value);
  }

  function num(value) {
    return typeof value === 'number' && isFinite(value) ? value : null;
  }

  /* ---- 1. 未接通兜底：按钮禁用，假链接不可点 ---- */
  function lockUnconnected() {
    $$('button[data-requires-api]').forEach(function (btn) {
      btn.disabled = true;
      btn.setAttribute('aria-disabled', 'true');
    });
    $$('a[data-requires-api]').forEach(function (link) {
      link.setAttribute('aria-disabled', 'true');
      link.addEventListener('click', function (event) { event.preventDefault(); });
    });
    /* 当前分区高亮（顶部标签导航）。 */
    var current = document.querySelector('.ac-tabs a[aria-current="page"]');
    if (current) current.setAttribute('aria-current', 'page');
  }

  /* ---- 2. Mallow 雏菊成长：唯一的本地真实数据源 ---- */
  function readGrowth() {
    try {
      var raw = window.localStorage.getItem(GROWTH_KEY);
      if (!raw) return { found: false, data: null };
      var data = JSON.parse(raw);
      if (!data || typeof data !== 'object') return { found: false, data: null };
      return { found: true, data: data };
    } catch (err) {
      return { found: false, data: null, broken: true };
    }
  }

  /* 阶段只从本地存档推导：显式 stage 字段优先，否则按设计稿阈值
   * （发芽：亲密度 ≥30 或连续 ≥3 天；开花：亲密度 ≥100 且连续 ≥7 天）
   * 从亲密度 / 连续天数算。两个数都缺失时只认默认种子态。 */
  function deriveStage(data) {
    if (!data) return 'seed';
    var stage = data.stage || data.daisyStage || data.phase || null;
    if (stage === 'bloom' || stage === '开花') return 'bloom';
    if (stage === 'sprout' || stage === '发芽') return 'sprout';
    if (stage === 'seed' || stage === '种子') return 'seed';
    var intimacy = num(data.intimacy != null ? data.intimacy : data.affection);
    var streak = num(data.streakDays != null ? data.streakDays : data.continuousDays);
    if (intimacy !== null && streak !== null && intimacy >= 100 && streak >= 7) return 'bloom';
    if ((intimacy !== null && intimacy >= 30) || (streak !== null && streak >= 3)) return 'sprout';
    return 'seed';
  }

  function stageName(stage) {
    return stage === 'bloom' ? '开花' : stage === 'sprout' ? '发芽' : '种子';
  }

  function pickCount(data, keys) {
    for (var i = 0; i < keys.length; i++) {
      var value = num(data[keys[i]]);
      if (value !== null) return value;
    }
    return null;
  }

  function milestoneUnlocked(data, flags, keys, threshold) {
    if (!data) return false;
    if (flags && typeof flags === 'object') {
      for (var i = 0; i < keys.length; i++) {
        if (flags[keys[i]] === true) return true;
      }
    }
    var count = pickCount(data, keys);
    return count !== null && count >= threshold;
  }

  function renderDaisy() {
    var hosts = $$('[data-daisy]');
    if (hosts.length === 0) return;
    var growth = readGrowth();
    var data = growth.data;
    var stage = deriveStage(data);

    hosts.forEach(function (host) {
      var stageEl = $('[data-daisy-stage]', host);
      if (stageEl) stageEl.textContent = stageName(stage);

      var stageItems = $$('[data-daisy-stage-item]', host);
      stageItems.forEach(function (item) {
        var isNow = item.getAttribute('data-daisy-stage-item') === stage;
        if (isNow) item.classList.add('is-now');
        else item.classList.remove('is-now');
      });

      var detailEl = $('[data-daisy-detail]', host);
      if (detailEl) {
        if (!growth.found) {
          detailEl.textContent = growth.broken
            ? '本地存档无法解析，显示默认种子态。'
            : '本地暂无成长记录，显示默认种子态。';
        } else {
          var intimacy = pickCount(data, ['intimacy', 'affection']);
          var streak = pickCount(data, ['streakDays', 'continuousDays']);
          var parts = [];
          parts.push('亲密度：' + (intimacy === null ? '本地存档未记录' : String(intimacy)));
          parts.push('连续天数：' + (streak === null ? '本地存档未记录' : String(streak)));
          detailEl.textContent = parts.join('；') + '。';
        }
      }

      var noteEl = $('[data-daisy-note]', host);
      if (noteEl) {
        noteEl.textContent = '本地真实：读自本机 localStorage（' + GROWTH_KEY + '），不上传。'
          + '阶段不可购买、不可刷。';
      }

      /* 里程碑装扮：只认本地存档里的显式标记或计数值，缺失即锁定，不编造。 */
      var flags = data ? (data.milestones || data.unlocked || null) : null;
      var rules = [
        { key: 'crown', flags: ['crown', 'daisyCrown', '雏菊冠'], counts: ['headPats', 'pats', '摸头次数'], threshold: 10 },
        { key: 'pin', flags: ['pin', 'starPin', '星星别针'], counts: ['streakDays', 'continuousDays'], threshold: 3 },
        { key: 'ribbon', flags: ['ribbon', 'goldRibbon', '金丝带'], counts: ['tasksDone', 'completedTasks', '任务数'], threshold: 20 },
        { key: 'cape', flags: ['cape', 'cloudCape', '云海披风'], counts: [], threshold: 0 },
      ];
      rules.forEach(function (rule) {
        var item = host.querySelector('[data-milestone="' + rule.key + '"]');
        if (!item) return;
        var unlocked = rule.key === 'cape'
          ? stage === 'bloom'
          : milestoneUnlocked(data, flags, rule.counts, rule.threshold) ||
            (flags && flags[rule.key] === true);
        /* 云海披风只跟开花阶段走，不另编计数。 */
        if (rule.key === 'cape') unlocked = stage === 'bloom';
        var stateEl = item.querySelector('[data-milestone-state]');
        if (unlocked) {
          item.classList.add('is-unlocked');
          if (stateEl) stateEl.textContent = '已解锁（本地存档）';
        } else {
          item.classList.remove('is-unlocked');
          if (stateEl) {
            stateEl.textContent = growth.found ? '未解锁' : '未解锁（本地存档未记录）';
          }
        }
      });
    });
  }

  /* ---- 3. 设置页本地偏好：只存本机，不写回服务器 ---- */
  function readPrefs() {
    try {
      var raw = window.localStorage.getItem(PREFS_KEY);
      var prefs = raw ? JSON.parse(raw) : {};
      return prefs && typeof prefs === 'object' ? prefs : {};
    } catch (err) {
      return {};
    }
  }

  function writePrefs(prefs) {
    try {
      window.localStorage.setItem(PREFS_KEY, JSON.stringify(prefs));
      return true;
    } catch (err) {
      return false;
    }
  }

  function applyPrefs(prefs) {
    var root = document.documentElement;
    if (prefs.theme === 'light') root.setAttribute('data-ac-theme', 'light');
    else if (prefs.theme === 'dark') root.setAttribute('data-ac-theme', 'dark');
    else root.removeAttribute('data-ac-theme');
    if (prefs.reducedMotion === true) root.setAttribute('data-ac-motion', 'reduced');
    else root.removeAttribute('data-ac-motion');
  }

  function wirePrefs() {
    var form = $('[data-ac-prefs]');
    var prefs = readPrefs();
    applyPrefs(prefs);
    if (!form) return;

    var theme = $('[data-pref="theme"]', form);
    var language = $('[data-pref="language"]', form);
    var motion = $('[data-pref="reduced-motion"]', form);
    var status = $('[data-prefs-status]', form);

    if (theme && prefs.theme) theme.value = prefs.theme;
    if (language && prefs.language) language.value = prefs.language;
    if (motion) motion.checked = prefs.reducedMotion === true;

    function saved(ok) {
      if (status) {
        status.textContent = ok ? '偏好已保存在本机（localStorage），不上传、不写回服务器。'
          : '本机存储不可用，偏好未保存。';
      }
    }

    if (theme) {
      theme.addEventListener('change', function () {
        prefs.theme = theme.value;
        applyPrefs(prefs);
        saved(writePrefs(prefs));
      });
    }
    if (language) {
      language.addEventListener('change', function () {
        prefs.language = language.value;
        saved(writePrefs(prefs));
      });
    }
    if (motion) {
      motion.addEventListener('change', function () {
        prefs.reducedMotion = motion.checked;
        applyPrefs(prefs);
        saved(writePrefs(prefs));
      });
    }
  }

  /* ---- 4. 设置页“我的处罚记录”：只读本人数据（P5 已接通） ---- */
  var GRADE_NAMES = { G0: '观察', G1: '警告', G2: '限流', G3: '冻结', G4: '封禁' };

  function esc(value) {
    return text(value).replace(/&/g, '&amp;').replace(/</g, '&lt;')
      .replace(/>/g, '&gt;').replace(/"/g, '&quot;');
  }

  function fmtTime(ms) {
    if (!ms) return MISSING;
    try {
      return new Date(ms).toISOString().replace('T', ' ').replace('Z', ' UTC');
    } catch (err) {
      return MISSING;
    }
  }

  function renderRecords() {
    var body = $('[data-gov-records-body]');
    if (!body) return;
    var status = $('[data-gov-records-status]');
    var trustEl = $('[data-gov-trust]');
    function setStatus(message) {
      if (status) status.textContent = message;
    }
    if (typeof fetch !== 'function') {
      setStatus('接口不可达：当前环境不支持 fetch，无法确认处罚记录。');
      return;
    }
    setStatus('正在读取我的处罚记录…');
    fetch('/api/v1/account/governance/records', { credentials: 'same-origin' })
      .then(function (r) {
        if (r.status === 401) {
          setStatus('未登录（HTTP 401）：请先登录后再查看。');
          return null;
        }
        if (r.status === 404) {
          setStatus('处罚记录接口未部署（HTTP 404）：后端尚未提供 '
            + '/api/v1/account/governance/records；本页只显示“未接通”。');
          return null;
        }
        if (!r.ok) {
          setStatus('处罚记录接口返回 HTTP ' + r.status + '，无法确认记录。');
          return null;
        }
        return r.json();
      })
      .then(function (data) {
        if (data == null) return;
        var records = data.penalty_records || [];
        if (trustEl) {
          trustEl.textContent = data.trust_score == null
            ? MISSING : String(data.trust_score);
        }
        if (records.length === 0) {
          body.innerHTML = '<tr><td colspan="5">暂无记录：接口返回空数组。</td></tr>';
          setStatus('已接通：暂无处罚记录。');
          return;
        }
        var html = '';
        records.forEach(function (rec) {
          var state = rec.revoked ? '已撤销' : rec.expired ? '已过期' : '生效中';
          html += '<tr><td>' + fmtTime(rec.created_at_ms) + '</td>'
            + '<td>' + esc(GRADE_NAMES[rec.grade] || rec.grade) + '</td>'
            + '<td>' + esc(rec.reason) + '</td>'
            + '<td>' + (rec.expires_at_ms ? fmtTime(rec.expires_at_ms) : '无固定期限（复核后解除）') + '</td>'
            + '<td>' + esc(state) + '</td></tr>';
        });
        body.innerHTML = html;
        setStatus('已接通：共 ' + records.length + ' 条处罚记录。'
          + '申诉入口与复核结论见处置通知；申诉由未参与首次处置的人复核，14 天内出结果。');
      })
      .catch(function () {
        setStatus('处罚记录接口不可达：请检查网络或稍后再试。');
      });
  }

  /* ---- 5. “我发布的 Skill”只读视图（P5 已接通） ---- */
  var REVIEW_STATE_NAMES = {
    draft: '草稿', submitted: '已提交', scanned: '已扫描（L1）',
    pending_human: '待人工（L2）', auto_rejected: '自动拒绝（L1 失败）',
    published: '已发布', rejected: '已拒绝', reported: '被举报',
    restored: '恢复', removed: '移除', appeal: '申诉'
  };

  function renderMyReview() {
    var body = $('[data-gov-my-review-body]');
    if (!body) return;
    var kind = body.getAttribute('data-gov-kind') || 'skill';
    var status = $('[data-gov-my-review-status]');
    function setStatus(message) {
      if (status) status.textContent = message;
    }
    if (typeof fetch !== 'function') {
      setStatus('接口不可达：当前环境不支持 fetch，无法确认发布状态。');
      return;
    }
    setStatus('正在读取我发布的' + (kind === 'demo' ? '作品' : 'Skill') + '…');
    fetch('/api/v1/account/governance/review?kind=' + encodeURIComponent(kind),
      { credentials: 'same-origin' })
      .then(function (r) {
        if (r.status === 401) {
          setStatus('未登录（HTTP 401）：请先登录后再查看。');
          return null;
        }
        if (r.status === 404) {
          setStatus('发布状态接口未部署（HTTP 404）：后端尚未提供 '
            + '/api/v1/account/governance/review；本页只显示“未接通”。');
          return null;
        }
        if (!r.ok) {
          setStatus('发布状态接口返回 HTTP ' + r.status + '，无法确认记录。');
          return null;
        }
        return r.json();
      })
      .then(function (data) {
        if (data == null) return;
        var items = data.items || [];
        if (items.length === 0) {
          body.innerHTML = '<tr><td colspan="5">暂无记录：接口返回空数组。</td></tr>';
          setStatus('已接通：暂无已发布的' + (kind === 'demo' ? '作品。' : 'Skill。'));
          return;
        }
        var html = '';
        items.forEach(function (item) {
          html += '<tr><td>' + esc(item.title) + '</td>'
            + '<td>' + esc(REVIEW_STATE_NAMES[item.state] || item.state) + '</td>'
            + '<td>' + fmtTime(item.created_at_ms) + '</td>'
            + '<td>' + esc(item.decided_by || '—') + '</td>'
            + '<td>' + fmtTime(item.decided_at_ms) + '</td></tr>';
        });
        body.innerHTML = html;
        setStatus('已接通：共 ' + items.length + ' 条；状态与后台审核队列是同一套状态机，只读。');
      })
      .catch(function () {
        setStatus('发布状态接口不可达：请检查网络或稍后再试。');
      });
  }

  function init() {
    if (init.done) return;
    init.done = true;
    lockUnconnected();
    renderDaisy();
    wirePrefs();
    renderRecords();
    renderMyReview();
  }

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', init);
  } else {
    init();
  }
})();
