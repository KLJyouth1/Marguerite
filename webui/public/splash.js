(function () {
  // 文案唯一来源：构建期由 scripts/gen-splash-i18n.mjs 从 src/locales/*.json 生成的
  // public/splash-i18n.js。本文件不维护任何手写翻译表。
  var messages = window.__SPLASH_I18N__ || {};
  var LOCALES = ['en', 'de', 'ja', 'fr', 'es', 'zh-Hans'];

  function pickLocale() {
    var raw = String(navigator.language || 'en').toLowerCase();
    if (raw.indexOf('zh') === 0) return 'zh-Hans';
    var base = raw.split('-')[0];
    return LOCALES.indexOf(base) >= 0 ? base : 'en';
  }

  var locale = pickLocale();
  var table = messages[locale] || messages.en || {};

  function t(key, vars) {
    var text = table[key];
    if (text === undefined && messages.en) text = messages.en[key];
    if (text === undefined) return key;
    if (vars) {
      for (var name in vars) {
        if (Object.prototype.hasOwnProperty.call(vars, name)) {
          text = text.split('{' + name + '}').join(vars[name]);
        }
      }
    }
    return text;
  }

  document.documentElement.lang = locale;

  var statusEl = document.getElementById('status');
  var tipEl = document.getElementById('tip');
  var enterEl = document.getElementById('enter');
  var barEl = document.querySelector('.bar > i');
  var subEl = document.getElementById('sub');
  var channelEl = document.getElementById('channel');
  var preflightPassed = false;

  subEl.textContent = t('splashPage.wakingUp');
  statusEl.textContent = t('splashPage.preparingPreflight');
  tipEl.textContent = t('splashPage.securityTip');
  enterEl.textContent = t('splashPage.enterPending');

  function bytes(value) {
    if (!value) return '0 B';
    if (value < 1024) return value + ' B';
    if (value < 1024 * 1024) return (value / 1024).toFixed(1) + ' KiB';
    return (value / 1024 / 1024).toFixed(1) + ' MiB';
  }

  function stageLabel(id) {
    var key = 'splashPage.stage.' + id;
    var label = t(key);
    return label === key ? id : label;
  }

  function update(progress) {
    var stage = stageLabel(progress.stage);
    var elapsed = (progress.elapsed_ms / 1000).toFixed(1) + 's';
    statusEl.textContent = t('splashPage.statusLine', {
      stage: stage,
      completed: progress.completed_files,
      total: progress.total_files,
      done: bytes(progress.completed_bytes),
      totalBytes: bytes(progress.total_bytes),
      elapsed: elapsed,
    });
    var ratio = progress.total_bytes > 0 ? progress.completed_bytes / progress.total_bytes :
      (progress.total_files > 0 ? progress.completed_files / progress.total_files : 0);
    barEl.style.width = Math.max(4, Math.min(100, ratio * 100)) + '%';
    barEl.style.animation = 'none';
    if (progress.stage === 'complete') {
      preflightPassed = true;
      enterEl.textContent = t('splashPage.enterReady');
      enterEl.setAttribute('aria-disabled', 'false');
      tipEl.textContent = t('splashPage.preflightPassedTip');
    } else {
      tipEl.textContent = t('splashPage.stageRunningTip', { stage: stage });
    }
  }

  // 控制台地址只能由壳下发：端口是 core 的编译期常量（DEFAULT_PORT），splash 页拿不到，
  // 也不能写死 —— 写死会在改端口后把人带到死地址。splash 页的 CSP 明确禁止 fetch 网关
  // （connect-src 不含回环端口），但 Tauri IPC 不受 connect-src 约束，所以走命令下发。
  //
  // 非桌面壳（浏览器里预览由网关托管的 splash.html）没有 IPC：用同源 /control/ 兜底，
  // 由网关自己托管时 location.origin 就是对的控制台地址，同样不需要写死端口。
  function consoleFallbackUrl() {
    if (window.__TAURI__) return '';
    var protocol = window.location.protocol;
    return protocol === 'http:' || protocol === 'https:'
      ? window.location.origin + '/control/'
      : '';
  }

  function navigateToConsole() {
    var fallback = consoleFallbackUrl();
    var core = window.__TAURI__ && window.__TAURI__.core;
    if (!core || typeof core.invoke !== 'function') {
      if (fallback) window.location.assign(fallback);
      else console.warn('splash: no Tauri core and no same-origin control URL');
      return;
    }
    core.invoke('app_control_url').then(function (url) {
      var target = typeof url === 'string' && url ? url : fallback;
      // 空串赋值等于重载当前页：宁可不动，也不要制造刷新循环。
      if (target) window.location.assign(target);
    }).catch(function () {
      if (fallback) window.location.assign(fallback);
    });
  }

  enterEl.addEventListener('click', function (event) {
    event.preventDefault();
    if (!preflightPassed) {
      tipEl.textContent = t('splashPage.stageBlockedTip');
      return;
    }
    navigateToConsole();
  });

  if (window.__TAURI__ && window.__TAURI__.event) {
    window.__TAURI__.event.listen('upgrade://preflight-progress', function (event) {
      update(event.payload);
    });
  }

  // 发行版通道：只读壳的 app_version_info.buildChannel（构建期决定，无运行期开关）。
  // 内测版才显示；读不到或为 public 时保持 hidden —— 正式版外观与改动前一致。
  try {
    var core = window.__TAURI__ && window.__TAURI__.core;
    if (core && typeof core.invoke === 'function') {
      core.invoke('app_version_info').then(function (info) {
        if (!info || info.buildChannel !== 'internal') return;
        if (!channelEl) return;
        channelEl.textContent = t('splashPage.channelInternal');
        channelEl.hidden = false;
      }).catch(function () {});
    }
  } catch (e) {
    /* 非桌面壳：不标通道，也不影响启动流程 */
  }

  var logo = document.getElementById('logo');
  logo.addEventListener('error', function () { logo.style.display = 'none'; });
  var video = document.getElementById('bg');
  video.addEventListener('error', function () { video.style.display = 'none'; }, true);
  var p = video.play && video.play();
  if (p && typeof p.catch === 'function') p.catch(function () {});
})();
