/* ============================================================================
   Marguerite 官网 · 动效层 2 运行时（先于 main.js 载入，零依赖）
   职责：离屏暂停 / 合成层上限 / 磁吸按钮 / 数字滚动 / 景深视差 / 玻璃折射高光。
   全部监听 passive，滚动与指针写变量都经 rAF；减少动态效果时整层不启动。
   ========================================================================== */
(function () {
  'use strict';

  var doc = document;
  var root = doc.documentElement;
  var reduceMQ = window.matchMedia('(prefers-reduced-motion: reduce)');
  var fineMQ = window.matchMedia('(pointer: fine)');
  function motionOn() { return !reduceMQ.matches; }

  /* 合成层上限：同时最多 12 个元素持有 will-change，超出的等下一次滚动窗口再发。 */
  var LAYER_CAP = 12;
  var layered = [];

  function grantLayers() {
    var pool = Array.prototype.slice.call(doc.querySelectorAll('.m2-glass, .m2-fx__aura'));
    var vh = window.innerHeight || 1;
    var wanted = pool.filter(function (el) {
      var r = el.getBoundingClientRect();
      return r.bottom > -120 && r.top < vh + 120;
    }).slice(0, LAYER_CAP);
    layered.forEach(function (el) { if (wanted.indexOf(el) < 0) el.classList.remove('m2-layer'); });
    wanted.forEach(function (el) { el.classList.add('m2-layer'); });
    layered = wanted;
  }

  /* 1) 离屏暂停：只有进入视口的区块带 .is-live，CSS 动画与光场才跑。 */
  var fxBlocks = Array.prototype.slice.call(doc.querySelectorAll('.m2-fx'));
  if (motionOn() && 'IntersectionObserver' in window) {
    var fxIO = new IntersectionObserver(function (entries) {
      entries.forEach(function (e) { e.target.classList.toggle('is-live', e.isIntersecting); });
    }, { threshold: 0.08, rootMargin: '0px 0px -8% 0px' });
    fxBlocks.forEach(function (el) { fxIO.observe(el); });
  } else {
    fxBlocks.forEach(function (el) { el.classList.add('is-live'); });
  }

  /* 2) 数字滚动：进入视口后从 0 缓动到终值；HTML 里已是终值，无 JS / 降级时不变。 */
  var rolls = Array.prototype.slice.call(doc.querySelectorAll('[data-m2-roll]'));
  if (motionOn() && 'IntersectionObserver' in window && rolls.length) {
    var rollIO = new IntersectionObserver(function (entries) {
      entries.forEach(function (e) {
        if (!e.isIntersecting) return;
        rollIO.unobserve(e.target);
        var target = parseInt(e.target.getAttribute('data-m2-roll'), 10) || 0;
        var t0 = null;
        var DUR = 1100;
        function step(ts) {
          if (t0 === null) t0 = ts;
          var p = Math.min(1, (ts - t0) / DUR);
          var eased = 1 - Math.pow(1 - p, 4);
          e.target.textContent = String(Math.round(target * eased));
          if (p < 1) window.requestAnimationFrame(step);
        }
        e.target.textContent = '0';
        window.requestAnimationFrame(step);
      });
    }, { threshold: 0.35 });
    rolls.forEach(function (el) { rollIO.observe(el); });
  }

  /* 3) 景深视差：滚动进度归一化写入 --px / --py，位移幅度由 CSS 决定。 */
  var depths = Array.prototype.slice.call(doc.querySelectorAll('[data-m2-depth]'));
  var scrollPending = false;
  function updateDepth() {
    scrollPending = false;
    grantLayers();
    if (!depths.length) return;
    var vh = window.innerHeight || 1;
    depths.forEach(function (el) {
      var r = el.getBoundingClientRect();
      if (r.bottom < -200 || r.top > vh + 200) return;
      var p = ((vh - r.top) / (vh + r.height)) * 2 - 1;
      el.style.setProperty('--py', p.toFixed(3));
      el.style.setProperty('--px', (p * 0.4).toFixed(3));
    });
  }
  function onScroll() {
    if (scrollPending) return;
    scrollPending = true;
    window.requestAnimationFrame(updateDepth);
  }
  if (motionOn()) {
    window.addEventListener('scroll', onScroll, { passive: true });
    window.addEventListener('resize', onScroll, { passive: true });
    updateDepth();
  } else {
    grantLayers();
  }

  /* 4) 玻璃折射高光 + 磁吸按钮：同一个 pointermove，rAF 节流，只写 CSS 变量。 */
  if (motionOn() && fineMQ.matches) {
    var glass = doc.querySelectorAll('.m2-glass');
    var caps = doc.querySelectorAll('.m2-cap');
    var hoverEl = null;
    var lastEvt = null;
    var hoverPending = false;
    function clearVars(el) {
      el.style.setProperty('--mx', '');
      el.style.setProperty('--my', '');
      el.style.setProperty('--mag-x', '');
      el.style.setProperty('--mag-y', '');
    }
    function updateHover() {
      hoverPending = false;
      if (!hoverEl || !lastEvt) return;
      var r = hoverEl.getBoundingClientRect();
      if (r.width < 2 || r.height < 2) return;
      hoverEl.style.setProperty('--mx', (lastEvt.clientX - r.left).toFixed(1) + 'px');
      hoverEl.style.setProperty('--my', (lastEvt.clientY - r.top).toFixed(1) + 'px');
      if (hoverEl.classList.contains('m2-cap')) {
        var nx = (lastEvt.clientX - r.left) / r.width - 0.5;
        var ny = (lastEvt.clientY - r.top) / r.height - 0.5;
        hoverEl.style.setProperty('--mag-x', (nx * 10).toFixed(1) + 'px');
        hoverEl.style.setProperty('--mag-y', (ny * 8).toFixed(1) + 'px');
      }
    }
    doc.addEventListener('pointermove', function (e) {
      lastEvt = e;
      var el = (e.target && e.target.closest) ? e.target.closest('.m2-glass, .m2-cap') : null;
      if (el !== hoverEl) {
        if (hoverEl) clearVars(hoverEl);
        hoverEl = el;
      }
      if (!hoverPending) {
        hoverPending = true;
        window.requestAnimationFrame(updateHover);
      }
    }, { passive: true });
    if (glass.length || caps.length) {
      doc.addEventListener('pointerleave', function () {
        if (hoverEl) { clearVars(hoverEl); hoverEl = null; }
      }, { passive: true });
    }
  }

  /* 5) 后台标签页：暂停光场与滚动写入（与 motion.js 的 body.is-hidden 互补）。 */
  doc.addEventListener('visibilitychange', function () {
    if (doc.hidden) {
      if (hoverEl) { clearVars(hoverEl); hoverEl = null; }
    } else if (motionOn()) {
      onScroll();
    }
  });

  /* 6) 动态切换到「减少动态效果」：撤掉本层写入的一切变量与类。 */
  if ('addEventListener' in reduceMQ) {
    reduceMQ.addEventListener('change', function () {
      if (!reduceMQ.matches) return;
      fxBlocks.forEach(function (el) { el.classList.add('is-live'); });
      depths.forEach(function (el) { el.style.setProperty('--px', ''); el.style.setProperty('--py', ''); });
      Array.prototype.forEach.call(doc.querySelectorAll('.m2-glass, .m2-cap'), clearVars);
      layered.forEach(function (el) { el.classList.remove('m2-layer'); });
      layered = [];
    });
  }
})();
