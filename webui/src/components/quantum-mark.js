/*!
 * Marguerite — Gaussian Quantum Mark
 * Canvas 2D particle logo. Framework-agnostic; exposes window.QuantumMarguerite.
 * Presets: large / medium / small / micro. No dependencies.
 */
(function (global) {
  'use strict';

  var CYCLE = 6.0;
  var COLLAPSE_T = 5.28;

  var PRESETS = {
    large:  { size: 480, count: 2600, dot: 0.0100, glow: 0.42, ghost: 0.04, halo: 0.09, core: 0.10, collapse: 0.86, ray: 0.00, spread: 1.00 },
    medium: { size: 160, count: 820,  dot: 0.0135, glow: 0.38, ghost: 0.06, halo: 0.09, core: 0.10, collapse: 0.82, ray: 0.05, spread: 0.95 },
    small:  { size: 48,  count: 230,  dot: 0.0300, glow: 0.26, ghost: 0.18, halo: 0.08, core: 0.12, collapse: 0.72, ray: 0.12, spread: 0.82 },
    micro:  { size: 18,  count: 70,   dot: 0.0720, glow: 0.16, ghost: 0.42, halo: 0.06, core: 0.18, collapse: 0.00, ray: 0.55, spread: 0.72 }
  };

  var PALETTES = {
    dark:  { main: '#E9F0FF', alt: '#60A5FA', core: '#F56600', halo: '#1A56DB', ghost: '#E9F0FF' },
    light: { main: '#1A56DB', alt: '#60A5FA', core: '#F56600', halo: '#1A56DB', ghost: '#1A56DB' }
  };

  var AXES = [-90, -30, 30, 90, 150, 210].map(function (d) { return d * Math.PI / 180; });

  function clamp(v, lo, hi) { return v < lo ? lo : (v > hi ? hi : v); }
  function lerp(a, b, t) { return a + (b - a) * t; }

  function mulberry32(a) {
    return function () {
      a |= 0; a = a + 0x6D2B79F5 | 0;
      var t = Math.imul(a ^ a >>> 15, 1 | a);
      t = t + Math.imul(t ^ t >>> 7, 61 | t) ^ t;
      return ((t ^ t >>> 14) >>> 0) / 4294967296;
    };
  }

  function gauss(rng) {
    var u = 0, v = 0;
    while (u === 0) u = rng();
    while (v === 0) v = rng();
    return Math.sqrt(-2 * Math.log(u)) * Math.cos(2 * Math.PI * v);
  }

  function rgb(hex) {
    return [parseInt(hex.slice(1, 3), 16), parseInt(hex.slice(3, 5), 16), parseInt(hex.slice(5, 7), 16)];
  }

  function makeSprite(hex) {
    var c = document.createElement('canvas');
    c.width = c.height = 64;
    var g = c.getContext('2d');
    var p = rgb(hex);
    var grad = g.createRadialGradient(32, 32, 0, 32, 32, 32);
    grad.addColorStop(0.00, 'rgba(' + p[0] + ',' + p[1] + ',' + p[2] + ',0.95)');
    grad.addColorStop(0.28, 'rgba(' + p[0] + ',' + p[1] + ',' + p[2] + ',0.62)');
    grad.addColorStop(0.62, 'rgba(' + p[0] + ',' + p[1] + ',' + p[2] + ',0.20)');
    grad.addColorStop(1.00, 'rgba(' + p[0] + ',' + p[1] + ',' + p[2] + ',0)');
    g.fillStyle = grad;
    g.fillRect(0, 0, 64, 64);
    return c;
  }

  function collapseAt(t) {
    var phase = (t % CYCLE) / CYCLE;
    var d = (phase - 0.88) / 0.055;
    return Math.exp(-d * d) * 0.86;
  }

  function buildParticles(preset, seed) {
    var cfg = PRESETS[preset];
    var rng = mulberry32(seed);
    var out = [];
    for (var i = 0; i < cfg.count; i++) {
      var roll = rng();
      var kind = roll < cfg.core ? 'core' : (roll < cfg.core + cfg.halo ? 'halo' : 'petal');
      var axis = AXES[Math.floor(rng() * AXES.length)];
      var r, theta, alpha, size;

      if (kind === 'petal') {
        r = clamp(0.30 + 0.68 * Math.pow(rng(), 1.35) + gauss(rng) * 0.022, 0.28, 0.985);
        // Petal half-width in radians: broad at the base, narrower at the tip.
        var half = (0.34 - 0.15 * ((r - 0.30) / 0.70)) * cfg.spread;
        var rollP = rng();
        if (rollP < 0.22) {
          theta = axis + gauss(rng) * 0.040;
          alpha = 0.32 + rng() * 0.30;
          size = 0.70 + rng() * 0.75;
        } else if (rollP < 0.38) {
          theta = axis + gauss(rng) * half * 1.15;
          alpha = 0.08 + rng() * 0.20;
          size = 0.50 + rng() * 0.55;
        } else {
          theta = axis + (rng() * 2 - 1) * half * 0.95;
          alpha = 0.20 + rng() * 0.28;
          size = 0.60 + rng() * 0.70;
        }
      } else if (kind === 'core') {
        r = Math.min(0.25, Math.abs(gauss(rng)) * 0.095);
        theta = rng() * Math.PI * 2;
        alpha = 0.30 + rng() * 0.46;
        size = 0.80 + rng() * 0.70;
      } else {
        r = clamp(0.50 + Math.abs(gauss(rng)) * 0.30, 0.30, 1.02);
        theta = rng() * Math.PI * 2;
        alpha = 0.06 + rng() * 0.14;
        size = 0.55 + rng() * 0.55;
      }

      out.push({
        kind: kind,
        axis: axis,
        r: r,
        theta: theta,
        phase: rng() * Math.PI * 2,
        speed: 0.35 + rng() * 0.95,
        rw: 0.006 + rng() * 0.018,
        tw: 0.012 + rng() * 0.055,
        alpha: alpha,
        size: size,
        alt: rng() < 0.22
      });
    }
    return out;
  }

  function hexPath(ctx, cx, cy, r) {
    ctx.beginPath();
    for (var i = 0; i < 6; i++) {
      var a = -Math.PI / 2 + i * Math.PI / 3;
      var x = cx + Math.cos(a) * r;
      var y = cy + Math.sin(a) * r;
      if (i === 0) ctx.moveTo(x, y); else ctx.lineTo(x, y);
    }
    ctx.closePath();
  }

  function drawGhost(ctx, cx, cy, R, alpha, color) {
    ctx.save();
    ctx.fillStyle = color;
    ctx.globalAlpha = alpha;
    for (var i = 0; i < 6; i++) {
      ctx.save();
      ctx.translate(cx, cy);
      ctx.rotate(AXES[i] + Math.PI / 2);
      ctx.beginPath();
      ctx.ellipse(0, -R * 0.66, R * 0.105, R * 0.30, 0, 0, Math.PI * 2);
      ctx.closePath();
      ctx.fill();
      ctx.restore();
    }
    ctx.restore();
  }

  function createQuantumMark(canvas, options) {
    options = options || {};
    var preset = PRESETS[options.preset] ? options.preset : 'large';
    var theme = PALETTES[options.theme] ? options.theme : 'dark';
    var state = {
      preset: preset,
      theme: theme,
      paused: !!options.paused,
      reduced: false,
      t: options.staticTime != null ? options.staticTime : 0,
      raf: 0,
      last: 0,
      playing: false,
      intersecting: true,
      dpr: 1,
      size: 1,
      particles: [],
      sprites: {},
      ro: null,
      io: null,
      onVis: null,
      destroyed: false
    };

    var ctx = canvas.getContext('2d');
    var baseSeed = options.seed == null ? 20261122 : Number(options.seed) || 20261122;

    function seedFor(p, s) {
      return (baseSeed + p.length * 131 + (s || 0) * 17) >>> 0;
    }

    function build() {
      state.particles = buildParticles(state.preset, seedFor(state.preset, 0));
      var pal = PALETTES[state.theme];
      state.sprites = {
        main: makeSprite(pal.main),
        alt: makeSprite(pal.alt),
        core: makeSprite(pal.core),
        halo: makeSprite(pal.halo)
      };
    }

    function syncSize() {
      var rect = canvas.getBoundingClientRect();
      var css = options.size || Math.min(rect.width || 0, rect.height || 0) || PRESETS[state.preset].size;
      css = Math.max(1, Math.round(css));
      state.size = css;
      state.dpr = Math.min(global.devicePixelRatio || 1, 2.5);
      var px = Math.round(css * state.dpr);
      if (canvas.width !== px || canvas.height !== px) {
        canvas.width = canvas.height = px;
        canvas.style.width = css + 'px';
        canvas.style.height = css + 'px';
      }
    }

    function draw(t) {
      var s = state.size;
      var dpr = state.dpr;
      var cfg = PRESETS[state.preset];
      var pal = PALETTES[state.theme];
      var collapse = cfg.collapse ? collapseAt(t) * cfg.collapse : 0;
      var cx = s / 2, cy = s / 2, R = s * 0.40;

      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      ctx.clearRect(0, 0, s, s);

      // faint structural ghost at small sizes / micro: keeps the flower legible
      if (cfg.ghost > 0) {
        drawGhost(ctx, cx, cy, R, cfg.ghost * (0.42 + 0.38 * collapse), pal.ghost);
        ctx.globalAlpha = cfg.ghost * (0.5 + 0.5 * collapse);
        hexPath(ctx, cx, cy, R * 0.24);
        ctx.fillStyle = pal.core;
        ctx.fill();
        ctx.globalAlpha = 1;
      }

      if (cfg.ray > 0) {
        ctx.save();
        ctx.globalAlpha = cfg.ray * (0.35 + 0.25 * Math.sin(t * 2.2));
        ctx.strokeStyle = pal.main;
        ctx.lineWidth = Math.max(1, s * 0.012);
        for (var i = 0; i < 6; i++) {
          var a = AXES[i] + Math.PI / 2;
          ctx.beginPath();
          ctx.moveTo(cx + Math.cos(a) * R * 0.38, cy + Math.sin(a) * R * 0.38);
          ctx.lineTo(cx + Math.cos(a) * R * 0.84, cy + Math.sin(a) * R * 0.84);
          ctx.stroke();
        }
        ctx.restore();
      }

      ctx.globalCompositeOperation = state.theme === 'dark' ? 'lighter' : 'source-over';

      for (var j = 0; j < state.particles.length; j++) {
        var p = state.particles[j];
        var r = p.r + Math.sin(t * p.speed * 0.9 + p.phase) * p.rw;
        var theta = p.theta + Math.sin(t * p.speed * 0.55 + p.phase) * p.tw;
        var pull = collapse;

        if (p.kind === 'petal') {
          theta = lerp(theta, p.axis + (p.theta - p.axis) * 0.72, pull * 0.85);
        } else if (p.kind === 'core') {
          r = lerp(r, p.r * 0.55, pull * 0.68);
        } else {
          r = lerp(r, p.r, pull * 0.20);
        }

        var x = cx + Math.cos(theta) * r * R;
        var y = cy + Math.sin(theta) * r * R;
        var dot = Math.max(1, s * cfg.dot * p.size);
        var alpha = p.alpha * (0.72 + 0.28 * Math.sin(t * 0.9 + p.phase));
        if (p.kind === 'halo') alpha *= 1 - collapse * 0.75;

        if (cfg.glow > 0 && state.size >= 96 && state.theme === 'dark') {
          ctx.globalAlpha = Math.min(0.36, alpha * cfg.glow * 0.20);
          ctx.drawImage(state.sprites[p.alt ? 'alt' : 'main'], x - dot * 1.8, y - dot * 1.8, dot * 3.6, dot * 3.6);
        }

        ctx.globalAlpha = Math.min(0.92, alpha);
        var sprite = p.kind === 'core' ? 'core'
          : (p.kind === 'halo' ? 'halo' : (p.alt ? 'alt' : 'main'));
        ctx.drawImage(state.sprites[sprite], x - dot / 2, y - dot / 2, dot, dot);
      }

      // engine core: orange hexagon, brighter as the cloud collapses
      var pulse = 0.5 + 0.5 * Math.sin(t * 2.4);
      var coreR = R * (0.220 + 0.006 * Math.sin(t * 1.7));
      ctx.globalCompositeOperation = 'source-over';
      ctx.globalAlpha = state.preset === 'micro' ? 0.92 : (0.92 + 0.06 * collapse + 0.02 * pulse);
      hexPath(ctx, cx, cy, coreR);
      ctx.fillStyle = pal.core;
      ctx.fill();

      if (cfg.glow > 0 && state.size >= 96 && state.theme === 'dark') {
        ctx.globalCompositeOperation = 'lighter';
        var glow = ctx.createRadialGradient(cx, cy, 0, cx, cy, coreR * 2.7);
        glow.addColorStop(0, 'rgba(245,102,0,0.20)');
        glow.addColorStop(0.45, 'rgba(245,102,0,0.06)');
        glow.addColorStop(1, 'rgba(245,102,0,0)');
        ctx.globalAlpha = 0.30 + 0.25 * collapse + 0.08 * pulse;
        ctx.fillStyle = glow;
        ctx.fillRect(cx - coreR * 2.7, cy - coreR * 2.7, coreR * 5.4, coreR * 5.4);
      }

      ctx.globalCompositeOperation = 'source-over';
      ctx.globalAlpha = 1;
    }

    function tick(now) {
      if (state.destroyed || state.paused || state.reduced) { state.raf = 0; return; }
      if (!state.last) state.last = now;
      var dt = Math.min(0.05, (now - state.last) / 1000);
      state.last = now;
      state.t += dt;
      draw(state.t);
      state.raf = global.requestAnimationFrame(tick);
    }

    function start() {
      if (state.raf || state.paused || state.reduced || state.destroyed) return;
      if (!state.intersecting || (global.document && global.document.hidden)) return;
      state.last = 0;
      state.raf = global.requestAnimationFrame(tick);
    }

    function stop() {
      if (state.raf) global.cancelAnimationFrame(state.raf);
      state.raf = 0;
    }

    function syncPlay() {
      if (state.paused || state.reduced || !state.intersecting || (global.document && global.document.hidden)) stop();
      else start();
    }

    function rebuild() {
      build();
      syncSize();
      draw(state.t);
    }

    var api = {
      canvas: canvas,
      setPreset: function (next) {
        if (!PRESETS[next] || next === state.preset) return;
        state.preset = next;
        rebuild();
        syncPlay();
      },
      setTheme: function (next) {
        if (!PALETTES[next] || next === state.theme) return;
        state.theme = next;
        rebuild();
      },
      setPaused: function (next) {
        state.paused = !!next;
        syncPlay();
        if (state.paused) draw(state.t);
      },
      renderStatic: function (t) {
        state.t = t == null ? COLLAPSE_T : t;
        syncSize();
        draw(state.t);
      },
      resize: function () { syncSize(); draw(state.t); },
      destroy: function () {
        state.destroyed = true;
        stop();
        if (state.ro) state.ro.disconnect();
        if (state.io) state.io.disconnect();
        if (state.onVis) global.document.removeEventListener('visibilitychange', state.onVis);
      }
    };

    // reduced motion: hold the collapsed frame, no RAF
    try {
      var mq = global.matchMedia && global.matchMedia('(prefers-reduced-motion: reduce)');
      state.reduced = !!(mq && mq.matches);
      if (mq && mq.addEventListener) {
        mq.addEventListener('change', function (e) {
          state.reduced = e.matches;
          if (state.reduced) { stop(); draw(COLLAPSE_T); } else { syncPlay(); }
        });
      }
    } catch (e) {
      /* no matchMedia：退化按「未开启减弱动效」处理（init 仅执行一次，warn 不刷屏） */
      console.warn('[quantum-mark] matchMedia 不可用，减弱动效偏好无法探测', e);
    }

    build();
    syncSize();

    if (options.staticTime != null) {
      state.paused = true;
      draw(state.t);
    } else {
      draw(state.t);
      if (state.reduced) draw(COLLAPSE_T);
    }

    if (global.ResizeObserver && canvas.parentElement) {
      state.ro = new global.ResizeObserver(function () { syncSize(); draw(state.t); });
      state.ro.observe(canvas.parentElement);
    }

    if (global.IntersectionObserver && canvas.parentElement) {
      state.io = new global.IntersectionObserver(function (entries) {
        state.intersecting = entries.some(function (e) { return e.isIntersecting; });
        syncPlay();
      }, { rootMargin: '80px' });
      state.io.observe(canvas.parentElement);
    }

    if (global.document) {
      state.onVis = function () { syncPlay(); };
      global.document.addEventListener('visibilitychange', state.onVis);
    }

    if (options.staticTime == null && !state.reduced) start();
    return api;
  }

  // — Custom element ————————————————————————————————————————————————
  var DEFAULT_SIZE = { large: 480, medium: 160, small: 48, micro: 18 };

  if (global.customElements && !global.customElements.get('quantum-marguerite')) {
    class QuantumElement extends global.HTMLElement {
      static get observedAttributes() {
        return ['preset', 'theme', 'paused', 'label', 'seed', 'aria-hidden'];
      }

      constructor() {
        super();
        const root = this.attachShadow({ mode: 'open' });
        root.innerHTML =
          '<style>' +
          ':host{display:inline-block;width:var(--qm-size,480px);height:var(--qm-size,480px);vertical-align:middle;line-height:0}' +
          'canvas{display:block;width:100%;height:100%}' +
          '</style><canvas part="canvas" role="img" aria-label="Marguerite"></canvas>';
        this._canvas = root.querySelector('canvas');
        this._inst = null;
        this._preset = 'large';
      }

      connectedCallback() {
        this._init();
      }

      disconnectedCallback() {
        if (this._inst) this._inst.destroy();
        this._inst = null;
      }

      _init() {
        if (this._inst) return;
        const preset = PRESETS[this.getAttribute('preset')] ? this.getAttribute('preset') : 'large';
        this._preset = preset;
        this.style.setProperty('--qm-size', DEFAULT_SIZE[preset] + 'px');
        this._inst = createQuantumMark(this._canvas, {
          preset: preset,
          theme: this.getAttribute('theme') || 'dark',
          paused: this.hasAttribute('paused'),
          seed: this.getAttribute('seed') || undefined,
          label: this.getAttribute('label') || 'Marguerite'
        });
        this._applyA11y();
        this.dispatchEvent(new CustomEvent('qm-ready', { bubbles: true, detail: { api: this._inst } }));
      }

      _applyA11y() {
        if (!this._canvas) return;
        const label = this.getAttribute('label') || 'Marguerite';
        this._canvas.setAttribute('aria-label', label);
        if (this.hasAttribute('aria-hidden')) this._canvas.setAttribute('aria-hidden', 'true');
        else this._canvas.removeAttribute('aria-hidden');
      }

      attributeChangedCallback(name, oldV, newV) {
        if (!this._inst) return;
        if (name === 'preset' && PRESETS[newV] && newV !== this._preset) {
          this._preset = newV;
          this.style.setProperty('--qm-size', DEFAULT_SIZE[newV] + 'px');
          this._inst.setPreset(newV);
        } else if (name === 'theme') {
          this._inst.setTheme(newV || 'dark');
        } else if (name === 'paused') {
          this._inst.setPaused(this.hasAttribute('paused'));
        } else if (name === 'label' || name === 'aria-hidden') {
          this._applyA11y();
        }
      }
    }
    global.customElements.define('quantum-marguerite', QuantumElement);
  }

  var api = { PRESETS: PRESETS, CYCLE: CYCLE, COLLAPSE_T: COLLAPSE_T, createQuantumMark: createQuantumMark };
  global.QuantumMarguerite = api;
  if (typeof module === 'object' && module.exports) module.exports = api;
}(typeof window !== 'undefined' ? window : globalThis));
