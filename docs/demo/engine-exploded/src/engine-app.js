/* TURBO-9X —— 交互层：零件树 / 参数面板 / 时间轴 / 键盘 / 降级路径
 * 无任何网络请求：不加载字体、图片、模型、第三方脚本。
 */
(function () {
  'use strict';
  var M = window.ENGINE_MODEL;
  var R = window.ENGINE_RENDER;

  var $ = function (s, r) { return (r || document).querySelector(s); };
  var $$ = function (s, r) { return Array.prototype.slice.call((r || document).querySelectorAll(s)); };
  var clamp = function (v, a, b) { return Math.max(a, Math.min(b, v)); };
  var mqReduce = window.matchMedia ? window.matchMedia('(prefers-reduced-motion: reduce)') : null;

  var stage = $('#paneStage');
  var canvas = $('#view');
  var renderer = new R.Renderer(canvas);

  var st = {
    explode: 0,
    selected: M.PARTS[0].id,
    segs: M.SEGMENTS.map(function (s) { return { id: s.id, name: s.name, n1: s.n1, flow: s.flow, egt: s.egt, start: s.start, end: s.end }; }),
    playhead: 0,
    autoplay: false,
    degraded: false,
    reduced: !!(mqReduce && mqReduce.matches),
    // 视觉平滑后的工况
    vN1: M.SEGMENTS[1].n1, vFlow: M.SEGMENTS[1].flow, vEgt: M.SEGMENTS[1].egt,
    focusTarget: 0, focusCur: 0,
    spin: 0, time: 0
  };

  /* ---------------- 零件树 ---------------- */
  var tree = $('#tree');
  function buildTree() {
    var html = '';
    M.GROUPS.forEach(function (g) {
      var items = M.PARTS.filter(function (p) { return p.g === g.id; });
      html += '<div class="grp" data-grp="' + g.id + '">' +
        '<button class="grp__btn" type="button" aria-expanded="true" data-grp-btn="' + g.id + '">' +
          '<span class="grp__code">' + g.code + '</span><span>' + g.name + '</span>' +
          '<span class="grp__n">' + items.length + '</span></button>' +
        '<div class="grp__items">';
      items.forEach(function (p) {
        html += '<button class="item" type="button" role="option" data-id="' + p.id + '" aria-selected="' +
          (p.id === st.selected ? 'true' : 'false') + '" title="' + p.n + '（' + p.c + ' 件 · 演示值）">' +
          '<span class="item__dot"></span><span class="item__n">' + p.n + '</span>' +
          '<span class="item__c">×' + p.c + '</span></button>';
      });
      html += '</div></div>';
    });
    tree.innerHTML = html;
    tree.setAttribute('role', 'listbox');
    tree.setAttribute('aria-label', '零件树');
    $('#partsCount').textContent = M.PARTS.length + ' 个部件';
    $('.panel__foot').innerHTML = '共 <b>' + M.PARTS.length + '</b> 项 / ' + M.GROUPS.length + ' 分组 · 演示值';
  }

  tree.addEventListener('click', function (e) {
    var gb = e.target.closest('[data-grp-btn]');
    if (gb) {
      var grp = gb.closest('.grp');
      grp.classList.toggle('is-collapsed');
      gb.setAttribute('aria-expanded', grp.classList.contains('is-collapsed') ? 'false' : 'true');
      return;
    }
    var it = e.target.closest('.item');
    if (it) select(it.getAttribute('data-id'), 'tree');
  });

  // 方向键在树内移动焦点（Tab 走查之外的额外通道）
  tree.addEventListener('keydown', function (e) {
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
    var items = $$('.item', tree).filter(function (el) { return !el.hidden && el.offsetParent !== null; });
    var i = items.indexOf(document.activeElement);
    if (i === -1) return;
    e.preventDefault();
    var n = e.key === 'ArrowDown' ? Math.min(items.length - 1, i + 1) : Math.max(0, i - 1);
    items[n].focus();
  });

  // 搜索
  var searchInput = $('#searchInput');
  searchInput.addEventListener('input', function () {
    var q = searchInput.value.trim().toLowerCase();
    $$('.grp', tree).forEach(function (gEl) {
      var shown = 0;
      $$('.item', gEl).forEach(function (it) {
        var p = M.PART_MAP[it.getAttribute('data-id')];
        var hay = (p.n + ' ' + p.id + ' ' + p.g + ' ' + (p.spec[0] ? p.spec[0][1] : '')).toLowerCase();
        var ok = !q || hay.indexOf(q) !== -1;
        it.hidden = !ok;
        if (ok) shown++;
      });
      gEl.hidden = shown === 0;
    });
  });

  /* ---------------- 选择联动 ---------------- */
  function select(id, origin) {
    if (!M.PART_MAP[id]) return;
    st.selected = id;
    $$('.item', tree).forEach(function (it) {
      var on = it.getAttribute('data-id') === id;
      it.classList.toggle('is-sel', on);
      it.setAttribute('aria-selected', on ? 'true' : 'false');
      if (on && origin !== 'tree') {
        var grp = it.closest('.grp');
        if (grp && grp.classList.contains('is-collapsed')) {
          grp.classList.remove('is-collapsed');
          $('.grp__btn', grp).setAttribute('aria-expanded', 'true');
        }
        it.scrollIntoView({ block: 'nearest' });
      }
    });
    var p = M.PART_MAP[id];
    st.focusTarget = (p.x0 + p.x1) / 2;
    renderParams(p);
    scheduleDraw();
    if (window.__ENGINE_EXPLODED__) window.__ENGINE_EXPLODED__.lastSelectFrom = origin || 'api';
  }

  /* ---------------- 右侧参数面板 ---------------- */
  function renderParams(p) {
    var g = M.GROUPS.filter(function (x) { return x.id === p.g; })[0] || { name: '', code: '' };
    $('#pName').textContent = p.n;
    $('#pSub').textContent = g.code + ' / ' + p.id;
    $('#pCount').textContent = p.c;
    var rows = '';
    p.spec.forEach(function (row) {
      rows += '<tr><th>' + row[0] + '</th><td>' + row[1] + '</td></tr>';
    });
    rows += '<tr><th>拆解行程</th><td>' + Math.round(st.explode * 100) + '%<span class="demo">演示值</span></td></tr>';
    $('#pSpec').innerHTML = rows;
    $('#pDesc').textContent = p.desc;
    drawSpark(p);
  }

  function drawSpark(p) {
    var svg = $('#pSpark');
    var d = p.spark, w = 100, h = 34, n = d.length;
    var max = Math.max.apply(null, d), min = Math.min.apply(null, d);
    var span = Math.max(1, max - min);
    var pts = d.map(function (v, i) {
      return [(i / (n - 1)) * w, h - ((v - min) / span) * (h - 6) - 3];
    });
    var line = pts.map(function (q, i) { return (i ? 'L' : 'M') + q[0].toFixed(2) + ' ' + q[1].toFixed(2); }).join(' ');
    var area = line + ' L' + w + ' ' + h + ' L0 ' + h + ' Z';
    svg.innerHTML =
      '<defs><linearGradient id="gSpark" x1="0" y1="0" x2="0" y2="1">' +
      '<stop offset="0%" stop-color="rgba(56,224,255,0.38)"/><stop offset="100%" stop-color="rgba(56,224,255,0)"/>' +
      '</linearGradient></defs>' +
      '<path d="' + area + '" fill="url(#gSpark)"/>' +
      '<path d="' + line + '" fill="none" stroke="#38e0ff" stroke-width="1.1" stroke-linejoin="round"/>' +
      pts.map(function (q) { return '<circle cx="' + q[0].toFixed(2) + '" cy="' + q[1].toFixed(2) + '" r="0.9" fill="#7ff0ff"/>'; }).join('');
    $('#pSparkHead').innerHTML = '<span>' + (p.spec[3] ? p.spec[3][0] : '趋势') + '趋势</span><b>' +
      (max + ' / ' + min) + ' 演示值</b>';
  }

  /* ---------------- 时间轴 ---------------- */
  var track = $('#track');
  var playheadEl = $('#playhead');
  var playheadHit = $('#playheadHit');

  function segColor(i) { return ['#2a7f96', '#37c7e0', '#ffb347'][i % 3]; }

  function renderTimeline() {
    $$('.seg,.handle', track).forEach(function (el) { el.remove(); });
    st.segs.forEach(function (s, i) {
      var el = document.createElement('div');
      el.className = 'seg';
      el.style.left = s.start + '%';
      el.style.width = Math.max(0.5, s.end - s.start) + '%';
      el.style.borderColor = segColor(i);
      el.style.background = 'linear-gradient(180deg,' + segColor(i) + '33,' + segColor(i) + '0d)';
      el.setAttribute('data-seg', s.id);
      el.innerHTML = '<span class="seg__label">' + s.name + '</span>' +
        '<span class="seg__val">N1 ' + Math.round(s.n1) + '% · Wf ' + Math.round(s.flow) + ' · EGT ' + Math.round(s.egt) + '℃</span>' +
        '<span class="seg__knob" role="slider" tabindex="0" aria-label="' + s.name + ' 转速 N1（可上下拖动）" ' +
        'aria-valuemin="5" aria-valuemax="100" aria-valuenow="' + Math.round(s.n1) + '" data-knob="' + s.id + '"></span>';
      el.querySelector('.seg__val').style.color = segColor(i);
      track.appendChild(el);
    });
    // 段边界手柄（3 段 → 2 个边界）
    for (var i = 0; i < st.segs.length - 1; i++) {
      var hEl = document.createElement('div');
      hEl.className = 'handle';
      hEl.style.left = st.segs[i].end + '%';
      hEl.setAttribute('role', 'slider');
      hEl.setAttribute('tabindex', '0');
      hEl.setAttribute('aria-label', '工况段边界 ' + st.segs[i].name + ' / ' + st.segs[i + 1].name);
      hEl.setAttribute('aria-valuemin', '2');
      hEl.setAttribute('aria-valuemax', '98');
      hEl.setAttribute('aria-valuenow', Math.round(st.segs[i].end));
      hEl.setAttribute('data-boundary', i);
      track.appendChild(hEl);
    }
    updatePlayhead();
  }

  function updatePlayhead() {
    playheadEl.style.left = st.playhead + '%';
    playheadHit.style.left = st.playhead + '%';
    playheadHit.setAttribute('aria-valuenow', Math.round(st.playhead));
    var cur = curSeg();
    $('#tlLive').textContent = 'T+' + (st.playhead / 10).toFixed(1) + 's · ' + cur.name +
      ' · N1 ' + Math.round(st.vN1) + '% · Wf ' + Math.round(st.vFlow) + ' · EGT ' + Math.round(st.vEgt) + '℃（演示值）';
    $$('.seg', track).forEach(function (el) {
      var on = el.getAttribute('data-seg') === cur.id;
      el.style.boxShadow = on ? '0 0 0 1px rgba(56,224,255,.55) inset' : 'none';
      el.style.opacity = on ? '1' : '.72';
    });
  }

  function curSeg() {
    for (var i = 0; i < st.segs.length; i++) {
      if (st.playhead >= st.segs[i].start && st.playhead <= st.segs[i].end) return st.segs[i];
    }
    return st.playhead < st.segs[0].start ? st.segs[0] : st.segs[st.segs.length - 1];
  }

  function applyWorkpoint() {
    var s = curSeg();
    st.targetN1 = s.n1; st.targetFlow = s.flow; st.targetEgt = s.egt;
    if (st.reduced) { st.vN1 = s.n1; st.vFlow = s.flow; st.vEgt = s.egt; }
    scheduleDraw();
  }

  // 拖动：播放头 / 段边界 / 转速旋钮
  function pctFromEvent(e) {
    var r = track.getBoundingClientRect();
    return clamp(((e.clientX - r.left) / r.width) * 100, 0, 100);
  }
  var drag = null;
  track.addEventListener('pointerdown', function (e) {
    var knob = e.target.closest('[data-knob]');
    var bd = e.target.closest('[data-boundary]');
    if (knob) {
      drag = { kind: 'knob', id: knob.getAttribute('data-knob'), y: e.clientY, n1: segById(knob.getAttribute('data-knob')).n1 };
      knob.setPointerCapture && knob.setPointerCapture(e.pointerId);
      e.preventDefault();
      return;
    }
    if (bd) {
      drag = { kind: 'boundary', i: parseInt(bd.getAttribute('data-boundary'), 10) };
      bd.setPointerCapture && bd.setPointerCapture(e.pointerId);
      e.preventDefault();
      return;
    }
    drag = { kind: 'head' };
    st.playhead = pctFromEvent(e);
    applyWorkpoint(); updatePlayhead();
  });
  var headHit = playheadHit;
  headHit.addEventListener('pointerdown', function (e) {
    drag = { kind: 'head' };
    headHit.setPointerCapture && headHit.setPointerCapture(e.pointerId);
    e.preventDefault();
  });
  window.addEventListener('pointermove', function (e) {
    if (!drag) return;
    if (drag.kind === 'head') {
      st.playhead = pctFromEvent(e);
      updatePlayhead(); applyWorkpoint();
    } else if (drag.kind === 'boundary') {
      var i = drag.i;
      var v = pctFromEvent(e);
      var lo = st.segs[i].start + 6;
      var hi = st.segs[i + 1].end - 6;
      v = clamp(v, lo, hi);
      st.segs[i].end = v;
      st.segs[i + 1].start = v;
      renderTimeline();
      applyWorkpoint();
    } else if (drag.kind === 'knob') {
      var s = segById(drag.id);
      var dn = (drag.y - e.clientY) * 0.45;
      s.n1 = clamp(drag.n1 + dn, 5, 100);
      s.flow = Math.round(4 + s.n1 * 0.96);
      s.egt = Math.round(390 + s.n1 * 4.05);
      renderTimeline();
      applyWorkpoint();
    }
  });
  window.addEventListener('pointerup', function () { drag = null; });
  window.addEventListener('pointercancel', function () { drag = null; });

  function segById(id) {
    for (var i = 0; i < st.segs.length; i++) if (st.segs[i].id === id) return st.segs[i];
    return st.segs[0];
  }

  // 时间轴键盘：边界 / 旋钮 / 播放头
  track.addEventListener('keydown', function (e) {
    var bd = e.target.closest('[data-boundary]');
    var knob = e.target.closest('[data-knob]');
    var step = e.shiftKey ? 5 : 1;
    if (bd && (e.key === 'ArrowLeft' || e.key === 'ArrowRight')) {
      e.preventDefault();
      var i = parseInt(bd.getAttribute('data-boundary'), 10);
      var v = clamp(st.segs[i].end + (e.key === 'ArrowRight' ? step : -step), st.segs[i].start + 6, st.segs[i + 1].end - 6);
      st.segs[i].end = v; st.segs[i + 1].start = v;
      renderTimeline(); applyWorkpoint();
      var again = $('[data-boundary="' + i + '"]', track);
      if (again) again.focus();
    } else if (knob && (e.key === 'ArrowUp' || e.key === 'ArrowDown')) {
      e.preventDefault();
      var s = segById(knob.getAttribute('data-knob'));
      s.n1 = clamp(s.n1 + (e.key === 'ArrowUp' ? step : -step), 5, 100);
      s.flow = Math.round(4 + s.n1 * 0.96);
      s.egt = Math.round(390 + s.n1 * 4.05);
      renderTimeline(); applyWorkpoint();
      var k2 = $('[data-knob="' + s.id + '"]', track);
      if (k2) k2.focus();
    } else if (e.key === 'ArrowLeft' || e.key === 'ArrowRight') {
      e.preventDefault();
      st.playhead = clamp(st.playhead + (e.key === 'ArrowRight' ? step : -step), 0, 100);
      updatePlayhead(); applyWorkpoint();
    }
  });
  playheadHit.addEventListener('keydown', function (e) {
    var step = e.shiftKey ? 5 : 1;
    if (e.key === 'ArrowLeft' || e.key === 'ArrowRight') {
      e.preventDefault();
      st.playhead = clamp(st.playhead + (e.key === 'ArrowRight' ? step : -step), 0, 100);
      updatePlayhead(); applyWorkpoint();
    }
  });

  /* ---------------- 拆解滑块 ---------------- */
  var range = $('#explodeRange');
  var rangeOut = $('#explodeVal');
  function setExplode(v) {
    st.explode = clamp(v, 0, 100) / 100;
    range.value = Math.round(st.explode * 100);
    rangeOut.textContent = Math.round(st.explode * 100) + '%';
    var p = M.PART_MAP[st.selected];
    if (p) {
      var tr = $('#pSpec').querySelector('tr:last-child td');
      if (tr) tr.innerHTML = Math.round(st.explode * 100) + '%<span class="demo">演示值</span>';
    }
    scheduleDraw();
  }
  range.addEventListener('input', function () { setExplode(parseFloat(range.value)); });
  range.addEventListener('keydown', function (e) {
    if (e.key === 'ArrowLeft' || e.key === 'ArrowRight' || e.key === 'ArrowUp' || e.key === 'ArrowDown') {
      e.preventDefault();
      var step = e.shiftKey ? 5 : 1;
      var dir = (e.key === 'ArrowRight' || e.key === 'ArrowUp') ? 1 : -1;
      setExplode(parseFloat(range.value) + dir * step);
    }
  });

  /* ---------------- 画布点选 ---------------- */
  canvas.addEventListener('pointerdown', function (e) {
    if (st.degraded) return;
    var r = canvas.getBoundingClientRect();
    var id = renderer.pick(e.clientX - r.left, e.clientY - r.top);
    if (id) select(id, 'canvas');
  });
  canvas.addEventListener('keydown', function (e) {
    if (e.key === 'Enter' || e.key === ' ') {
      e.preventDefault();
      var ids = M.PARTS.map(function (p) { return p.id; });
      var i = ids.indexOf(st.selected);
      select(ids[(i + 1) % ids.length], 'canvas-key');
    }
  });

  /* ---------------- 渲染循环 ---------------- */
  var raf = null, last = 0, pending = false;
  function scheduleDraw() {
    if (st.reduced) {
      if (pending) return;
      pending = true;
      requestAnimationFrame(function () { pending = false; drawOnce(); });
      return;
    }
    if (!raf) raf = requestAnimationFrame(tick);
  }
  function drawOnce() {
    syncRenderer();
    renderer.draw();
    if (!window.__eeFirstFrameAt) {
      window.__eeFirstFrameAt = performance.now();
      window.__eeFirstFrameParts = renderer.hits.length;
    }
  }
  function syncRenderer() {
    renderer.state.explode = st.explode;
    renderer.state.selected = st.selected;
    renderer.state.n1 = st.vN1;
    renderer.state.flow = st.vFlow;
    renderer.state.egt = st.vEgt;
    renderer.state.spin = st.spin;
    renderer.state.time = st.time;
    renderer.cam.focusX = st.focusCur;
    renderer.cam.focusZoom = Math.min(1, Math.abs(st.focusCur) / 1.2);
  }
  function tick(ts) {
    raf = null;
    if (!last) last = ts;
    var dt = Math.min(60, ts - last); last = ts;
    st.time += dt / 1000;
    st.spin += (dt / 1000) * (0.35 + st.vN1 / 100 * 2.6);
    var k = st.reduced ? 1 : Math.min(1, dt / 90);
    st.vN1 += (st.targetN1 - st.vN1) * k * 0.55;
    st.vFlow += (st.targetFlow - st.vFlow) * k * 0.55;
    st.vEgt += (st.targetEgt - st.vEgt) * k * 0.55;
    st.focusCur += (st.focusTarget - st.focusCur) * k * 0.25;
    if (st.autoplay) {
      st.playhead += (dt / 1000) * 8.4;
      if (st.playhead >= 100) { st.playhead = 100; setAutoplay(false); }
      updatePlayhead(); applyWorkpoint();
    }
    drawOnce();
    updatePlayhead();
    if (!st.reduced) raf = requestAnimationFrame(tick);
  }
  function startLoop() {
    if (st.reduced) { drawOnce(); return; }
    if (!raf) raf = requestAnimationFrame(tick);
  }
  if (mqReduce && mqReduce.addEventListener) {
    mqReduce.addEventListener('change', function (ev) {
      st.reduced = ev.matches;
      if (st.reduced) { setAutoplay(false); drawOnce(); }
      else startLoop();
      var el = $('#paneStage');
      el.setAttribute('data-reduced', st.reduced ? 'on' : 'off');
    });
  }

  /* ---------------- 自动播放（reduced-motion 下停用） ---------------- */
  var playBtn = $('#playBtn');
  function setAutoplay(on) {
    st.autoplay = on && !st.reduced;
    playBtn.textContent = st.autoplay ? '❚❚ 暂停' : '▶ 自动扫描';
    playBtn.setAttribute('aria-pressed', st.autoplay ? 'true' : 'false');
    if (st.autoplay) startLoop();
  }
  playBtn.addEventListener('click', function () { setAutoplay(!st.autoplay); });
  if (st.reduced) {
    playBtn.disabled = true;
    playBtn.title = '系统开启了「减少动态效果」，自动播放已停用（交互仍可手动拖动）';
    playBtn.textContent = '▶ 自动扫描（已停用）';
  }

  /* ---------------- 降级路径 ---------------- */
  var degradeBtn = $('#degradeToggle');
  var degradeNote = $('#degradeNote');
  var degradeImg = $('#degradeImage');

  function webglSupported() {
    try {
      var c = document.createElement('canvas');
      var gl = c.getContext('webgl') || c.getContext('experimental-webgl');
      return !!(window.WebGLRenderingContext && gl);
    } catch (err) { return false; }
  }

  function applyDegraded(on, reason) {
    st.degraded = !!on;
    stage.classList.toggle('is-degraded', st.degraded);
    degradeBtn.setAttribute('aria-pressed', st.degraded ? 'true' : 'false');
    degradeBtn.textContent = st.degraded ? '恢复 3D 视图' : '强制降级视图（测试）';
    if (st.degraded) {
      var w = Math.round(stage.clientWidth || 900);
      var h = Math.round((stage.clientHeight || 520) - 44);
      try {
        degradeImg.src = renderer.renderStatic(Math.max(320, w), Math.max(240, h));
      } catch (e) { degradeImg.src = ''; }
      degradeNote.hidden = false;
      degradeNote.textContent = '当前设备不支持 3D，已降级为静态视图';
      degradeNote.setAttribute('data-reason', reason || 'forced');
      setAutoplay(false);
    } else {
      degradeNote.hidden = true;
      degradeImg.removeAttribute('src');
      startLoop();
    }
  }
  degradeBtn.addEventListener('click', function () { applyDegraded(!st.degraded, 'manual'); });

  /* ---------------- 移动端分栏 ---------------- */
  var mtab = $('#mobileTabs');
  function activatePane(name) {
    $$('button', mtab).forEach(function (b) {
      b.setAttribute('aria-selected', b.getAttribute('data-pane') === name ? 'true' : 'false');
    });
    [['parts', '#paneParts'], ['stage', '#paneStage'], ['params', '#paneParams'], ['timeline', '#paneTimeline']]
      .forEach(function (pair) {
        var el = $(pair[1]);
        if (!el) return;
        el.classList.toggle('is-pane-active', pair[0] === name);
      });
    if (name === 'stage') { renderer.resize(); scheduleDraw(); }
  }
  mtab.addEventListener('click', function (e) {
    var b = e.target.closest('button[data-pane]');
    if (b) activatePane(b.getAttribute('data-pane'));
  });

  /* ---------------- 尺寸变化 ---------------- */
  var ro = null;
  function onResize() {
    renderer.resize();
    if (st.degraded) applyDegraded(true, degradeNote.getAttribute('data-reason') || 'manual');
    scheduleDraw();
  }
  window.addEventListener('resize', onResize);
  if (window.ResizeObserver) {
    ro = new ResizeObserver(function () { renderer.resize(); scheduleDraw(); });
    ro.observe(stage);
  }

  /* ---------------- 初始化 ---------------- */
  function init() {
    buildTree();
    renderTimeline();
    st.targetN1 = st.vN1; st.targetFlow = st.vFlow; st.targetEgt = st.vEgt;
    // URL 开关：?degrade=1 强制走降级路径（供自动化验证）
    var qs = location.search.replace(/^\?/, '');
    var forced = /(^|&)degrade=1(&|$)/.test(qs);
    var noGL = !webglSupported();
    select(st.selected, 'init');
    setExplode(0);
    applyWorkpoint();
    if (window.innerWidth <= 720) activatePane('stage');
    if (forced || noGL) applyDegraded(true, forced ? 'url' : 'no-webgl');
    else startLoop();
    $("#paneStage").setAttribute('data-reduced', st.reduced ? 'on' : 'off');
  }

  /* ---------------- 对外 API（供验证/自动化调用） ---------------- */
  window.__ENGINE_EXPLODED__ = {
    version: '1.0.0',
    state: function () {
      return {
        explode: Math.round(st.explode * 100),
        selected: st.selected,
        playhead: st.playhead,
        segments: st.segs.map(function (s) { return { id: s.id, start: Math.round(s.start), end: Math.round(s.end), n1: Math.round(s.n1) }; }),
        workpoint: { n1: Math.round(st.vN1), flow: Math.round(st.vFlow), egt: Math.round(st.vEgt) },
        degraded: st.degraded,
        reducedMotion: st.reduced,
        webgl: webglSupported(),
        partCount: M.PARTS.length,
        groupCount: M.GROUPS.length,
        hits: renderer.hits.length
      };
    },
    setExplode: function (v) { setExplode(v); drawOnce(); },
    select: function (id) { select(id, 'api'); drawOnce(); },
    setPlayhead: function (v) { st.playhead = clamp(v, 0, 100); updatePlayhead(); applyWorkpoint(); drawOnce(); },
    setSegmentN1: function (id, n1) {
      var s = segById(id); s.n1 = clamp(n1, 5, 100);
      s.flow = Math.round(4 + s.n1 * 0.96); s.egt = Math.round(390 + s.n1 * 4.05);
      renderTimeline(); applyWorkpoint(); drawOnce();
    },
    setDegraded: function (on) { applyDegraded(on, 'api'); },
    animate: function (on) { setAutoplay(!!on); },
    frames: function (ms) {
      return new Promise(function (res) {
        var n = 0, t0 = performance.now(), t1 = t0 + (ms || 2000);
        function f() {
          n++;
          if (performance.now() < t1) requestAnimationFrame(f);
          else res({ frames: n, ms: Math.round(performance.now() - t0), fps: +(n / ((performance.now() - t0) / 1000)).toFixed(1) });
        }
        requestAnimationFrame(f);
      });
    },
    overflowX: function () {
      return {
        docScrollW: document.documentElement.scrollWidth,
        docClientW: document.documentElement.clientWidth,
        bodyScrollW: document.body.scrollWidth,
        innerW: window.innerWidth,
        overflow: document.documentElement.scrollWidth - document.documentElement.clientWidth
      };
    },
    // 分组轴向跨度（含爆炸位移），用于验证「连续性 / 不重叠」
    groupSpans: function () {
      var acc = {};
      renderer.parts.forEach(function (p) {
        var ofs = renderer.offsetFor(p);
        var g = acc[p.g] || (acc[p.g] = { id: p.g, x0: 1e9, x1: -1e9 });
        g.x0 = Math.min(g.x0, p.x0 + ofs[0]);
        g.x1 = Math.max(g.x1, p.x1 + ofs[0]);
      });
      var arr = M.GROUPS.map(function (g) { return acc[g.id]; }).filter(Boolean);
      arr.sort(function (a, b) { return (a.x0 + a.x1) / 2 - (b.x0 + b.x1) / 2; });
      var gaps = [];
      for (var i = 1; i < arr.length; i++) {
        gaps.push({ pair: arr[i - 1].id + '→' + arr[i].id, gap: +(arr[i].x0 - arr[i - 1].x1).toFixed(3) });
      }
      return { spans: arr, gaps: gaps };
    },
    // 画布内包围盒（用于验证爆炸后不出画）
    bounds: function () {
      var x0 = 1e9, y0 = 1e9, x1 = -1e9, y1 = -1e9;
      renderer.hits.forEach(function (b) {
        x0 = Math.min(x0, b.x0); y0 = Math.min(y0, b.y0);
        x1 = Math.max(x1, b.x1); y1 = Math.max(y1, b.y1);
      });
      return { x0: Math.round(x0), y0: Math.round(y0), x1: Math.round(x1), y1: Math.round(y1),
        w: renderer.w, h: renderer.h, inside: x0 > -2 && y0 > -2 && x1 < renderer.w + 2 && y1 < renderer.h + 2 };
    }
  };

  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', init);
  else init();
})();
