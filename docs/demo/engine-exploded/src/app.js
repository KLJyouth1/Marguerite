/* TURBO-9000E 启动层：状态机 / 渲染节拍 / 能力检测与降级 / 性能与错误采集 */
(function () {
  'use strict';
  var EE = window.EE;
  var T0 = performance.now();
  var params = new URLSearchParams(location.search);
  var mqReduce = window.matchMedia('(prefers-reduced-motion: reduce)');

  window.__DEMO__ = window.__DEMO__ || { frameTimes: [], errors: [], frames: 0, firstFrameMs: null };

  var errors = window.__DEMO__.errors;
  window.addEventListener('error', function (e) { errors.push(String((e && e.message) || e)); });
  window.addEventListener('unhandledrejection', function (e) { errors.push('unhandledrejection: ' + String(e.reason)); });

  var state = {
    explode: 0.35, selected: 'fan-rotor', hover: null,
    tab: 'overview', spinAngle: 0.0, yaw: 0.52, pitch: 0.20, focusAmt: 0,
    parX: 0, parY: 0,
    n1: 0, flow: 0, egt: 0, rpm: 0.6,
    playhead: 12, activeSeg: 0,
    seg: EE.SEGMENTS.map(function (s) { return s.def; }),
    motion: !mqReduce.matches, degrade: false
  };

  function caps() {
    var out = { webgl: false, canvas2d: false };
    try { var c = document.createElement('canvas'); out.canvas2d = !!c.getContext('2d'); } catch (e) {}
    try {
      var g = document.createElement('canvas');
      out.webgl = !!(g.getContext('webgl') || g.getContext('experimental-webgl'));
    } catch (e) {}
    return out;
  }

  var canvas = document.getElementById('stage');
  var renderer = EE.createRenderer(canvas);
  var dirty = true, lastT = performance.now(), frames = 0;
  var frameTimes = [], firstFrameMs = null;

  function focusPt() {
    var b = renderer.last.boxes[state.selected];
    if (!b) return null;
    var s = renderer.size;
    return [b.cx - s.w / 2, b.cy - s.h / 2];
  }

  function renderState() {
    return {
      explode: state.explode, selected: state.selected, hover: state.hover,
      focusAmt: state.focusAmt, focusPt: focusPt(),
      spinAngle: state.spinAngle, yaw: state.yaw + state.parX * 0.05, pitch: state.pitch + state.parY * 0.04,
      rpm: state.rpm, n1: state.n1, flow: state.flow, egt: state.egt,
      motion: state.motion && !state.degrade, t: performance.now()
    };
  }

  function paint() {
    if (state.degrade) return;
    renderer.draw(renderState());
    if (firstFrameMs === null) {
      firstFrameMs = performance.now() - T0;
      if (window.__DEMO__) window.__DEMO__.firstFrameMs = firstFrameMs;
    }
  }

  var hooks = {
    onSelect: function () { dirty = true; },
    onExplode: function () { dirty = true; },
    onTimeline: function () { dirty = true; },
    onPlayhead: function () { dirty = true; },
    onTab: function () { dirty = true; },
    onMotion: function (on) { setMotion(on, true); },
    onDegrade: function (on, reason) { setDegrade(on, reason); },
    onResize: function () { resize(true); },
    snapshot: function () { return renderer.snapshot(); }
  };

  var ui = EE.createUI(state, hooks);

  function setMotion(on, user) {
    state.motion = on;
    if (user) state.userMotion = true;
    if (!on) state.spinAngle = 0;
    ui.renderMotion(on);
    dirty = true;
  }

  function setDegrade(on, reason) {
    state.degrade = !!on;
    ui.renderDegrade(state.degrade, reason || 'manual');
    if (!state.degrade) { dirty = true; }
    document.body.dataset.degrade = state.degrade ? '1' : '0';
  }

  function resize(repaint) {
    renderer.resize();
    if (repaint) dirty = true;
    ui.redrawSpark();
  }

  window.addEventListener('resize', function () { resize(true); });
  if (window.ResizeObserver) {
    var ro = new ResizeObserver(function () { resize(true); });
    ro.observe(document.querySelector('.stage-wrap'));
  }

  /* ---- 指针交互：中央 <-> 左树 双向联动 ---- */
  canvas.addEventListener('pointermove', function (ev) {
    if (state.degrade) return;
    var r = canvas.getBoundingClientRect();
    var id = renderer.hit(ev.clientX - r.left, ev.clientY - r.top);
    if (id !== state.hover) { state.hover = id; dirty = true; canvas.style.cursor = id ? 'pointer' : 'crosshair'; }
    state.parX = (ev.clientX - r.left) / Math.max(1, r.width) - 0.5;
    state.parY = (ev.clientY - r.top) / Math.max(1, r.height) - 0.5;
    dirty = true;
  });
  canvas.addEventListener('pointerleave', function () {
    state.hover = null; state.parX = 0; state.parY = 0; dirty = true;
  });
  canvas.addEventListener('click', function (ev) {
    if (state.degrade) return;
    var r = canvas.getBoundingClientRect();
    var id = renderer.hit(ev.clientX - r.left, ev.clientY - r.top);
    if (id) ui.select(id, 'view');
  });

  /* ---- 首帧 ---- */
  resize(false);
  paint();
  requestAnimationFrame(function loop(now) {
    var dt = Math.min(80, now - lastT); lastT = now;
    var animating = false;
    if (!state.degrade && state.motion) {
      state.spinAngle = (state.spinAngle + dt * 0.00028 * (0.6 + 2.6 * state.rpm)) % (Math.PI * 2);
      animating = true;
    }
    var target = state.selected ? 1 : 0;
    if (Math.abs(state.focusAmt - target) > 0.003) {
      if (state.motion && !state.degrade) { state.focusAmt += (target - state.focusAmt) * Math.min(1, dt / 240); animating = true; }
      else state.focusAmt = target;
    }
    if (dirty || animating) {
      if (state.motion && !state.degrade) { frameTimes.push(dt); if (frameTimes.length > 600) frameTimes.shift(); }
      paint(); frames++; dirty = false;
    }
    if (window.__DEMO__) { window.__DEMO__.frames = frames; window.__DEMO__.frameTimes = frameTimes; }
    requestAnimationFrame(loop);
  });

  /* ---- 能力检测：WebGL 不可用 / 强制降级 / Canvas2D 缺失 -> 静态视图 ---- */
  var c = caps();
  var forced = params.get('degrade') === '1';
  window.__DEMO__.caps = c;
  if (forced || !c.webgl || !c.canvas2d) {
    setDegrade(true, 'auto');
    window.__DEMO__.degradeReason = forced ? 'forced-url' : (!c.canvas2d ? 'no-canvas2d' : 'no-webgl');
  } else {
    document.body.dataset.degrade = '0';
  }

  if (mqReduce.addEventListener) {
    mqReduce.addEventListener('change', function (e) {
      if (!state.userMotion) setMotion(!e.matches, false);
    });
  }

  window.__DEMO__.state = state;
  window.__DEMO__.errors = errors;
  if (window.__DEMO__.firstFrameMs == null) window.__DEMO__.firstFrameMs = firstFrameMs;
  window.__DEMO__.version = 'engine-exploded/1.0';
  window.__DEMO__.select = function (id) { ui.select(id, 'api'); };
  window.__DEMO__.setExplode = function (v) { ui.setExplode(v); dirty = true; };
  window.__DEMO__.probe = function () {
    return { boxes: renderer.last.boxes, size: renderer.size, quads: renderer.last.quads, drawMs: renderer.last.t };
  };
  window.__DEMO__.ready = true;
})();