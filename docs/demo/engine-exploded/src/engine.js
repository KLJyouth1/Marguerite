/* TURBO-9000E 渲染层：Canvas2D 伪 3D（旋转 + 透视投影 + 四边面 z 排序）
   几何全部由程序化基元（管/叶/盘/盒/喷口片）实时拼装，无外部模型或贴图。 */
(function () {
  'use strict';
  var EE = (window.EE = window.EE || {});
  var TAU = Math.PI * 2;

  /* ---------------- 基元 ---------------- */
  function tube(x0, x1, r0, r1, seg, opt) {
    opt = opt || {};
    var arc = opt.arc || [0, TAU], a0 = arc[0], a1 = arc[1], out = [];
    for (var i = 0; i < seg; i++) {
      var A = a0 + (a1 - a0) * i / seg, B = a0 + (a1 - a0) * (i + 1) / seg;
      out.push([
        [x0, r0 * Math.cos(A), r0 * Math.sin(A)],
        [x0, r0 * Math.cos(B), r0 * Math.sin(B)],
        [x1, r1 * Math.cos(B), r1 * Math.sin(B)],
        [x1, r1 * Math.cos(A), r1 * Math.sin(A)]
      ]);
    }
    return out;
  }
  function blade(x, rh, rt, n, sweep) {
    var out = [], da = (TAU / n) * 0.55;
    for (var i = 0; i < n; i++) {
      var A = i * TAU / n, B = A + da;
      out.push([
        [x, rh * Math.cos(A), rh * Math.sin(A)],
        [x, rh * Math.cos(B), rh * Math.sin(B)],
        [x + sweep, rt * Math.cos(B), rt * Math.sin(B)],
        [x + sweep, rt * Math.cos(A), rt * Math.sin(A)]
      ]);
    }
    return out;
  }
  function disc(x, r, seg) {
    var out = [];
    for (var i = 0; i < seg; i++) {
      var A = i / seg * TAU, B = (i + 1) / seg * TAU;
      out.push([[x, 0, 0], [x, r * Math.cos(A), r * Math.sin(A)], [x, r * Math.cos(B), r * Math.sin(B)], [x, 0, 0]]);
    }
    return out;
  }
  function box(x, y, z, sx, sy, sz) {
    var hx = sx / 2, hy = sy / 2, hz = sz / 2;
    var v = function (a, b, c) { return [x + a * hx, y + b * hy, z + c * hz]; };
    var p = [v(-1, -1, -1), v(1, -1, -1), v(1, 1, -1), v(-1, 1, -1), v(-1, -1, 1), v(1, -1, 1), v(1, 1, 1), v(-1, 1, 1)];
    return [[p[0], p[1], p[2], p[3]], [p[4], p[5], p[6], p[7]], [p[0], p[1], p[5], p[4]],
            [p[3], p[2], p[6], p[7]], [p[0], p[3], p[7], p[4]], [p[1], p[2], p[6], p[5]]];
  }
  function petal(x0, x1, r0, r1, n) {
    var out = [], da = (TAU / n) * 0.62;
    for (var i = 0; i < n; i++) {
      var A = i * TAU / n, B = A + da;
      out.push([
        [x0, r0 * Math.cos(A), r0 * Math.sin(A)],
        [x0, r0 * Math.cos(B), r0 * Math.sin(B)],
        [x1, r1 * Math.cos(B), r1 * Math.sin(B)],
        [x1, r1 * Math.cos(A), r1 * Math.sin(A)]
      ]);
    }
    return out;
  }
  function nozring(x, r, n) {
    var out = [];
    for (var i = 0; i < n; i++) {
      var A = i * TAU / n;
      box(x - 0.03, r * Math.cos(A), r * Math.sin(A), 0.07, 0.035, 0.035)
        .forEach(function (q) { out.push(q); });
    }
    return out;
  }

  function buildGeo(g) {
    switch (g.k) {
      case 'tube': return tube(g.x0, g.x1, g.r0, g.r1, g.seg || 18, g);
      case 'blade': return blade(g.x, g.rh, g.rt, g.n, g.sweep || 0);
      case 'disc': return disc(g.x, g.r, g.seg || 18);
      case 'ring': return tube(g.x - 0.007, g.x + 0.007, g.r, g.r, 20);
      case 'box': return box(g.x, g.y || 0, g.z || 0, g.sx, g.sy, g.sz);
      case 'petal': return petal(g.x0, g.x1, g.r0, g.r1, g.n || 12);
      case 'nozring': return nozring(g.x, g.r, g.n || 12);
      default: return [];
    }
  }

  function hexRgb(h) {
    h = h.replace('#', '');
    return [parseInt(h.substr(0, 2), 16), parseInt(h.substr(2, 2), 16), parseInt(h.substr(4, 2), 16)];
  }

  /* 光照方向（视空间无关的法线近似，仅用于明暗分级） */
  var LX = -0.42, LY = -0.66, LZ = -0.62;
  var LL = Math.sqrt(LX * LX + LY * LY + LZ * LZ); LX /= LL; LY /= LL; LZ /= LL;

  function prepare(part) {
    var quads = [], i;
    (part.geo || []).forEach(function (g) {
      buildGeo(g).forEach(function (q) { quads.push(q); });
    });
    var rgbs = hexRgb(part.color || '#7fb6c9');
    var alpha = part.shell ? 0.17 : 1;
    /* 机匣/薄壳：半透明，形成 X 光剖视感 */
    (part.geo || []).forEach(function (g) { if (g.shell) alpha = 0.17; });
    var css = [];
    for (i = 0; i < 10; i++) {
      var k = 0.30 + i * 0.082;
      css.push('rgba(' + Math.min(255, rgbs[0] * k + 12) .toFixed(0) + ',' +
        Math.min(255, rgbs[1] * k + 14).toFixed(0) + ',' +
        Math.min(255, rgbs[2] * k + 18).toFixed(0) + ',' + alpha + ')');
    }
    var stroke = 'rgba(' + Math.min(255, rgbs[0] * 0.9 + 40).toFixed(0) + ',' +
      Math.min(255, rgbs[1] * 0.95 + 55).toFixed(0) + ',' + Math.min(255, rgbs[2] * 0.9 + 70).toFixed(0) + ',' +
      (part.shell ? 0.22 : 0.16) + ')';
    part._quads = quads;
    part._css = css;
    part._stroke = stroke;
    part._alpha = alpha;
    part._rgb = rgbs;
    part._n = [];
    for (i = 0; i < quads.length; i++) {
      var q = quads[i];
      var ux = q[1][0] - q[0][0], uy = q[1][1] - q[0][1], uz = q[1][2] - q[0][2];
      var vx = q[3][0] - q[0][0], vy = q[3][1] - q[0][1], vz = q[3][2] - q[0][2];
      var nx = uy * vz - uz * vy, ny = uz * vx - ux * vz, nz = ux * vy - uy * vx;
      var l = Math.sqrt(nx * nx + ny * ny + nz * nz) || 1;
      part._n.push([nx / l, ny / l, nz / l]);
    }
  }

  /* ---------------- 渲染器 ---------------- */
  EE.createRenderer = function (canvas) {
    var ctx = canvas.getContext('2d', { alpha: false });
    var parts = EE.PARTS;
    parts.forEach(prepare);

    var W = 1, H = 1, dpr = 1;
    var last = { boxes: {}, t: 0, quads: 0 };

    function resize() {
      var r = canvas.getBoundingClientRect();
      dpr = Math.min(window.devicePixelRatio || 1, 2);
      W = Math.max(1, Math.round(r.width));
      H = Math.max(1, Math.round(r.height));
      canvas.width = Math.round(W * dpr);
      canvas.height = Math.round(H * dpr);
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    }

    function project(x, y, z, cam) {
      var X = x + cam.dx, Y = y, Z = z;
      if (cam.spin) {
        var c = cam.cos, s = cam.sin;
        var y2 = Y * c - Z * s;
        Z = Y * s + Z * c; Y = y2;
      }
      var yx = X * cam.cosY + Z * cam.sinY;
      var yz = -X * cam.sinY + Z * cam.cosY;
      var py = Y * cam.cosP - yz * cam.sinP;
      var pz = Y * cam.sinP + yz * cam.cosP;
      var d = cam.camD - pz;
      var k = cam.focal / d * cam.zoom;
      return [cam.ox + yx * k, cam.oy - py * k, pz];
    }

    function draw(st) {
      var t0 = performance.now();
      var zoomBase = Math.min(W / 2.95, H / 1.78);
      var fit = 1 / (1 + 0.60 * st.explode);
      var cam = {
        dx: 0, spin: 0, cos: 1, sin: 0,
        cosY: Math.cos(st.yaw), sinY: Math.sin(st.yaw),
        cosP: Math.cos(st.pitch), sinP: Math.sin(st.pitch),
        camD: 4.6, focal: 4.6,
        zoom: zoomBase * fit * (1 + 0.05 * st.focusAmt),
        ox: W * 0.5, oy: H * 0.47
      };
      /* 选中时轻微聚焦：把视点向该零件投影中心平移 */
      if (st.focusPt) {
        cam.ox -= st.focusPt[0] * 0.10 * st.focusAmt;
        cam.oy -= st.focusPt[1] * 0.10 * st.focusAmt;
      }

      /* 背景 */
      var bg = ctx.createRadialGradient(W * 0.5, H * 0.42, 8, W * 0.5, H * 0.46, Math.max(W, H) * 0.78);
      bg.addColorStop(0, '#0b1a29'); bg.addColorStop(0.55, '#050c15'); bg.addColorStop(1, '#02050a');
      ctx.fillStyle = bg; ctx.fillRect(0, 0, W, H);

      drawSphere(cam, W, H);
      drawReticle(cam, W, H);

      /* 体积光 / 燃烧室辉光 */
      var burn = EE.byId['comb-liner'];
      var bp = project(burn.cx, 0, 0, cam);
      var gg = ctx.createRadialGradient(bp[0], bp[1], 2, bp[0], bp[1], zoomBase * 0.55);
      var gi = 0.16 + 0.30 * st.rpm;
      gg.addColorStop(0, 'rgba(255,176,80,' + (gi * 0.9).toFixed(3) + ')');
      gg.addColorStop(0.45, 'rgba(255,120,60,' + (gi * 0.35).toFixed(3) + ')');
      gg.addColorStop(1, 'rgba(255,120,60,0)');
      ctx.fillStyle = gg;
      ctx.fillRect(0, 0, W, H);

      /* 四边面收集 + 排序 */
      var list = [];
      var spin = st.spinAngle;
      var sc = Math.cos(spin), ss = Math.sin(spin);
      for (var pi = 0; pi < parts.length; pi++) {
        var p = parts[pi];
        var quads = p._quads, norms = p._n;
        var isSel = st.selected === p.id;
        var isHover = st.hover === p.id;
        cam.dx = p.rankOff * 0.058 * st.explode;
        cam.spin = !!p.rotor; cam.cos = sc; cam.sin = ss;
        var bx0 = 1e9, by0 = 1e9, bx1 = -1e9, by1 = -1e9;
        var cxs = 0, cys = 0, cn = 0;
        for (var qi = 0; qi < quads.length; qi++) {
          var q = quads[qi];
          var a = project(q[0][0], q[0][1], q[0][2], cam);
          var b = project(q[1][0], q[1][1], q[1][2], cam);
          var c2 = project(q[2][0], q[2][1], q[2][2], cam);
          var d2 = project(q[3][0], q[3][1], q[3][2], cam);
          if (a[0] < bx0) bx0 = a[0]; if (b[0] < bx0) bx0 = b[0]; if (c2[0] < bx0) bx0 = c2[0]; if (d2[0] < bx0) bx0 = d2[0];
          if (a[0] > bx1) bx1 = a[0]; if (b[0] > bx1) bx1 = b[0]; if (c2[0] > bx1) bx1 = c2[0]; if (d2[0] > bx1) bx1 = d2[0];
          if (a[1] < by0) by0 = a[1]; if (b[1] < by0) by0 = b[1]; if (c2[1] < by0) by0 = c2[1]; if (d2[1] < by0) by0 = d2[1];
          if (a[1] > by1) by1 = a[1]; if (b[1] > by1) by1 = b[1]; if (c2[1] > by1) by1 = c2[1]; if (d2[1] > by1) by1 = d2[1];
          cxs += (a[0] + c2[0]) * 0.5; cys += (a[1] + c2[1]) * 0.5; cn++;
          var n = norms[qi];
          var ny2 = n[1] * sc - n[2] * ss, nz2 = n[1] * ss + n[2] * sc;
          var dot = Math.abs(n[0] * LX + ny2 * LY + nz2 * LZ);
          var lvl = Math.min(9, Math.max(0, Math.round(dot * 9.0)));
          list.push({ z: (a[2] + c2[2]) * 0.5, x: a[0], y: a[1], bx: b[0], by: b[1], cx: c2[0], cy: c2[1], dx: d2[0], dy: d2[1],
            fill: p._css[lvl], stroke: p._stroke, sel: isSel, hov: isHover, part: p.id });
        }
        if (cn) {
          last.boxes[p.id] = { x0: bx0, y0: by0, x1: bx1, y1: by1, cx: cxs / cn, cy: cys / cn,
            area: (bx1 - bx0) * (by1 - by0) };
        }
      }
      list.sort(function (m, n) { return m.z - n.z; });
      last.quads = list.length;

      for (var i = 0; i < list.length; i++) {
        var it = list[i];
        ctx.beginPath();
        ctx.moveTo(it.x, it.y); ctx.lineTo(it.bx, it.by); ctx.lineTo(it.cx, it.cy); ctx.lineTo(it.dx, it.dy);
        ctx.closePath();
        ctx.fillStyle = it.fill; ctx.fill();
        if (it.sel) { ctx.strokeStyle = 'rgba(150,244,255,.75)'; ctx.lineWidth = 1; ctx.stroke(); }
        else if (it.hov) { ctx.strokeStyle = 'rgba(120,220,245,.35)'; ctx.lineWidth = 0.7; ctx.stroke(); }
        else if (it.z > 0.1) { ctx.strokeStyle = it.stroke; ctx.lineWidth = 0.6; ctx.stroke(); }
      }

      drawPlume(cam, st, zoomBase);
      drawSelectionRing(cam, st);
      drawLabels(cam, st, zoomBase);
      drawHud(cam, st);
      drawCorners();
      last.t = performance.now() - t0;
      return last;
    }

    function drawSphere(cam, W, H) {
      var R = 1.42, seg = 40, i, j;
      ctx.strokeStyle = 'rgba(95,228,255,.085)';
      ctx.lineWidth = 1;
      var saved = { dx: cam.dx, spin: cam.spin };
      cam.dx = 0; cam.spin = 0;
      for (i = -2; i <= 2; i++) {
        var phi = i * Math.PI / 5, rr = R * Math.cos(phi), yy = R * Math.sin(phi);
        ctx.beginPath();
        for (j = 0; j <= seg; j++) {
          var th = j / seg * TAU;
          var pt = project(rr * Math.cos(th), yy, rr * Math.sin(th), cam);
          if (j === 0) ctx.moveTo(pt[0], pt[1]); else ctx.lineTo(pt[0], pt[1]);
        }
        ctx.stroke();
      }
      for (i = 0; i < 8; i++) {
        var a = i / 8 * Math.PI;
        ctx.beginPath();
        for (j = 0; j <= seg; j++) {
          var ph = -Math.PI / 2 + j / seg * Math.PI;
          var x = R * Math.cos(ph) * Math.cos(a), y = R * Math.sin(ph), z = R * Math.cos(ph) * Math.sin(a);
          var pt2 = project(x, y, z, cam);
          if (j === 0) ctx.moveTo(pt2[0], pt2[1]); else ctx.lineTo(pt2[0], pt2[1]);
        }
        ctx.strokeStyle = 'rgba(95,228,255,.055)';
        ctx.stroke();
      }
      cam.dx = saved.dx; cam.spin = saved.spin;
    }

    function drawReticle(cam, W, H) {
      ctx.strokeStyle = 'rgba(95,228,255,.10)';
      ctx.lineWidth = 1;
      ctx.setLineDash([2, 6]);
      ctx.beginPath();
      ctx.moveTo(W * 0.06, H * 0.47); ctx.lineTo(W * 0.94, H * 0.47);
      ctx.stroke();
      ctx.setLineDash([]);
    }

    function drawPlume(cam, st, zoomBase) {
      var rpm = st.rpm;
      if (rpm <= 0.02) return;
      var saved = cam.dx; cam.dx = EE.byId['exh-petal'].rankOff * 0.058 * st.explode; cam.spin = 0;
      var p0 = project(1.07, 0, 0, cam);
      var p1 = project(1.9 + rpm * 0.9, 0, 0, cam);
      cam.dx = saved;
      var len = Math.hypot(p1[0] - p0[0], p1[1] - p0[1]);
      var ang = Math.atan2(p1[1] - p0[1], p1[0] - p0[0]);
      var w0 = zoomBase * 0.20, w1 = zoomBase * 0.30;
      ctx.save();
      ctx.translate(p0[0], p0[1]); ctx.rotate(ang);
      var g = ctx.createLinearGradient(0, 0, len, 0);
      var a0 = 0.10 + 0.42 * rpm;
      g.addColorStop(0, 'rgba(255,196,120,' + a0.toFixed(3) + ')');
      g.addColorStop(0.45, 'rgba(120,220,255,' + (a0 * 0.55).toFixed(3) + ')');
      g.addColorStop(1, 'rgba(95,228,255,0)');
      ctx.fillStyle = g;
      ctx.beginPath();
      ctx.moveTo(0, -w0); ctx.lineTo(len, -w1); ctx.lineTo(len, w1); ctx.lineTo(0, w0);
      ctx.closePath(); ctx.fill();
      ctx.restore();
    }

    function drawSelectionRing(cam, st) {
      if (!st.selected) return;
      var b = last.boxes[st.selected];
      if (!b) return;
      var pulse = st.motion ? (0.65 + 0.35 * Math.sin(st.t * 0.004)) : 1;
      ctx.strokeStyle = 'rgba(150,244,255,' + (0.55 * pulse).toFixed(3) + ')';
      ctx.lineWidth = 1;
      var pad = 7 + (st.motion ? Math.sin(st.t * 0.004) * 2 : 0);
      ctx.strokeRect(b.x0 - pad, b.y0 - pad, (b.x1 - b.x0) + pad * 2, (b.y1 - b.y0) + pad * 2);
      /* 十字角标 */
      var L = 8;
      ctx.beginPath();
      ctx.moveTo(b.x0 - pad, b.y0 - pad + L); ctx.lineTo(b.x0 - pad, b.y0 - pad); ctx.lineTo(b.x0 - pad + L, b.y0 - pad);
      ctx.moveTo(b.x1 + pad - L, b.y0 - pad); ctx.lineTo(b.x1 + pad, b.y0 - pad); ctx.lineTo(b.x1 + pad, b.y0 - pad + L);
      ctx.moveTo(b.x0 - pad, b.y1 + pad - L); ctx.lineTo(b.x0 - pad, b.y1 + pad); ctx.lineTo(b.x0 - pad + L, b.y1 + pad);
      ctx.moveTo(b.x1 + pad - L, b.y1 + pad); ctx.lineTo(b.x1 + pad, b.y1 + pad); ctx.lineTo(b.x1 + pad, b.y1 + pad - L);
      ctx.strokeStyle = 'rgba(150,244,255,.9)';
      ctx.stroke();
    }

    function drawLabels(cam, st, zoomBase) {
      var wide = W > 560;
      var items = parts.filter(function (p) { return p.lab && (wide || p.id === st.selected || p.lab === '燃烧室'); });
      if (!items.length) return;
      var saved = cam.dx;
      var placed = [];
      items.forEach(function (p) {
        if (st.selected !== p.id && st.hover === p.id) return;
        cam.dx = p.rankOff * 0.058 * st.explode; cam.spin = 0;
        var b = last.boxes[p.id];
        if (!b) return;
        var ax = b.cx, ay = b.y0;
        var side = (p.cx < 0) ? -1 : 1;
        if (p.id === st.selected) side = (ax < W * 0.5) ? -1 : 1;
        var lx = side < 0 ? Math.max(80, ax - 120) : Math.min(W - 80, ax + 120);
        var ly = ay - 26;
        ly = Math.max(30, Math.min(H - 46, ly));
        placed.forEach(function (o) { if (Math.abs(o.ly - ly) < 24 && Math.sign(o.lx - W / 2) === Math.sign(lx - W / 2)) ly = o.ly + 24; });
        ly = Math.max(24, Math.min(H - 34, ly));
        placed.push({ lx: lx, ly: ly });
        var sel = st.selected === p.id;
        ctx.strokeStyle = sel ? 'rgba(150,244,255,.85)' : 'rgba(95,228,255,.32)';
        ctx.lineWidth = 1;
        ctx.beginPath();
        ctx.moveTo(ax, ay); ctx.lineTo(lx, ay - 14); ctx.lineTo(lx + (side < 0 ? -8 : 8), ly + 5);
        ctx.stroke();
        ctx.beginPath(); ctx.arc(ax, ay, sel ? 2.6 : 1.8, 0, TAU);
        ctx.fillStyle = sel ? 'rgba(180,250,255,.95)' : 'rgba(95,228,255,.6)'; ctx.fill();
        var label = p.lab;
        ctx.font = '600 10.5px ui-monospace, Consolas, monospace';
        var tw = ctx.measureText(label).width;
        var tx = side < 0 ? lx - tw - 6 : lx + 6;
        tx = Math.max(6, Math.min(W - tw - 10, tx));
        ctx.fillStyle = sel ? 'rgba(6,20,30,.92)' : 'rgba(6,16,24,.72)';
        ctx.fillRect(tx - 4, ly - 1, tw + 8, 15);
        ctx.strokeStyle = sel ? 'rgba(150,244,255,.7)' : 'rgba(95,228,255,.22)';
        ctx.strokeRect(tx - 4, ly - 1, tw + 8, 15);
        ctx.fillStyle = sel ? '#d9fbff' : 'rgba(160,215,235,.92)';
        ctx.fillText(label, tx, ly + 11);
      });
      cam.dx = saved;
    }

    function drawHud(cam, st) {
      ctx.font = '400 9px ui-monospace, Consolas, monospace';
      ctx.fillStyle = 'rgba(95,228,255,.55)';
      ctx.fillText('MODE  PSEUDO-3D / Z-SORT', 10, 16);
      ctx.fillText('EXPLODE ' + (st.explode * 100).toFixed(0).padStart(3, ' ') + '%', 10, 28);
      ctx.save();
      ctx.textAlign = 'right';
      ctx.fillStyle = 'rgba(255,182,72,.62)';
      ctx.fillText('N1 ' + (st.n1 || 0).toFixed(1) + '%   FLOW ' + (st.flow || 0).toFixed(0) + ' kg/s', W - 10, 16);
      ctx.fillStyle = 'rgba(95,228,255,.45)';
      ctx.fillText('EGT ' + (st.egt || 0).toFixed(0) + ' C   * 演示值', W - 10, 28);
      ctx.restore();
      /* 左右刻度 */
      ctx.strokeStyle = 'rgba(95,228,255,.22)';
      ctx.lineWidth = 1;
      for (var i = 0; i <= 20; i++) {
        var y = 46 + i * ((H - 92) / 20), long = i % 5 === 0;
        ctx.beginPath(); ctx.moveTo(4, y); ctx.lineTo(4 + (long ? 6 : 3), y); ctx.stroke();
        ctx.beginPath(); ctx.moveTo(W - 4, y); ctx.lineTo(W - 4 - (long ? 6 : 3), y); ctx.stroke();
      }
    }

    function drawCorners() {
      var L = 18;
      ctx.strokeStyle = 'rgba(95,228,255,.45)';
      ctx.lineWidth = 1;
      ctx.beginPath();
      ctx.moveTo(2, L); ctx.lineTo(2, 2); ctx.lineTo(L, 2);
      ctx.moveTo(W - L, 2); ctx.lineTo(W - 2, 2); ctx.lineTo(W - 2, L);
      ctx.moveTo(2, H - L); ctx.lineTo(2, H - 2); ctx.lineTo(L, H - 2);
      ctx.moveTo(W - L, H - 2); ctx.lineTo(W - 2, H - 2); ctx.lineTo(W - 2, H - L);
      ctx.stroke();
    }

    function hit(x, y) {
      var best = null, bestArea = Infinity;
      for (var id in last.boxes) {
        var b = last.boxes[id];
        if (x >= b.x0 - 3 && x <= b.x1 + 3 && y >= b.y0 - 3 && y <= b.y1 + 3) {
          if (b.area < bestArea) { bestArea = b.area; best = id; }
        }
      }
      return best;
    }

    /* 静态拼接图：单帧离屏渲染（爆炸 0，无自转），用于降级视图 */
    function snapshot() {
      var off = document.createElement('canvas');
      off.width = canvas.width; off.height = canvas.height;
      var octx = off.getContext('2d');
      var old = ctx;
      ctx = octx;
      var saveW = W, saveH = H;
      draw({ explode: 0, selected: '', hover: '', focusAmt: 0, spinAngle: 0.6, yaw: 0.52, pitch: 0.2,
        rpm: 0.6, n1: 96.2, flow: 388, egt: 842, motion: false, t: 0 });
      ctx = old; W = saveW; H = saveH;
      return off.toDataURL('image/png');
    }

    return { resize: resize, draw: draw, hit: hit, snapshot: snapshot, last: last,
      get size() { return { w: W, h: H }; } };
  };
})();