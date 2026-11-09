(function () {
  var statusEl = document.getElementById('status');
  var tipEl = document.getElementById('tip');
  var enterEl = document.getElementById('enter');
  var barEl = document.querySelector('.bar > i');
  var preflightPassed = false;
  var stageNames = {
    collect: '收集不可再生数据', fingerprint: '计算源指纹', cold_backup: '冷备份',
    verify_backup: '复核备份', sqlite_check: 'SQLite 完整性检查',
    source_validation: '校验源存储', repair_l1: 'L1 WAL checkpoint',
    repair_l2: 'L2 FTS5 重建', repair_l3: 'L3 VACUUM INTO',
    reused_backup: '复用已验证备份', complete: '预检通过'
  };
  function bytes(value) {
    if (!value) return '0 B';
    if (value < 1024) return value + ' B';
    if (value < 1024 * 1024) return (value / 1024).toFixed(1) + ' KiB';
    return (value / 1024 / 1024).toFixed(1) + ' MiB';
  }
  function update(progress) {
    var stage = stageNames[progress.stage] || progress.stage;
    var elapsed = (progress.elapsed_ms / 1000).toFixed(1) + 's';
    statusEl.textContent = stage + ' · ' + progress.completed_files + '/' + progress.total_files +
      ' 文件 · ' + bytes(progress.completed_bytes) + ' / ' + bytes(progress.total_bytes) + ' · ' + elapsed;
    var ratio = progress.total_bytes > 0 ? progress.completed_bytes / progress.total_bytes :
      (progress.total_files > 0 ? progress.completed_files / progress.total_files : 0);
    barEl.style.width = Math.max(4, Math.min(100, ratio * 100)) + '%';
    barEl.style.animation = 'none';
    if (progress.stage === 'complete') {
      preflightPassed = true;
      enterEl.textContent = '进入控制台';
      enterEl.setAttribute('aria-disabled', 'false');
      tipEl.textContent = '数据预检已通过，正在启动本地引擎。';
    } else {
      tipEl.textContent = '正在执行 ' + stage + '；预检通过前不会开放写入。';
    }
  }
  enterEl.addEventListener('click', function (event) {
    event.preventDefault();
    if (!preflightPassed) {
      tipEl.textContent = '预检尚未通过，不能跳过数据安全检查。';
      return;
    }
    window.location.assign('http://localhost:18790/control/');
  });
  if (window.__TAURI__ && window.__TAURI__.event) {
    window.__TAURI__.event.listen('upgrade://preflight-progress', function (event) {
      update(event.payload);
    });
  }

  var logo = document.getElementById('logo');
  logo.addEventListener('error', function () { logo.style.display = 'none'; });
  var video = document.getElementById('bg');
  video.addEventListener('error', function () { video.style.display = 'none'; }, true);
  var p = video.play && video.play();
  if (p && typeof p.catch === 'function') p.catch(function () {});
})();
