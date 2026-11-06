/* TURBO-9X —— Canvas2D 伪 3D 渲染器
 * 取舍说明（详见 RECEIPT/README）：本仓库 webui/node_modules/three 是 ESM（three.module.min.js 第 5 行
 * `import{...}from"./three.core.min.js"`），file:// 双击打开时 ES module 的外部 import 会被 CORS 拦截，
 * 因此改用「自写 Canvas2D 伪 3D」：世界坐标 → Y/X 旋转 → 透视缩放 → 分层 z 排序 + 画布投影绘制。
 * 无任何外部资源请求，几何全部由基元程序化生成。
 */
(function (global) {
  'use strict';

  var TAU = Math.PI * 2;

  /* ---------------- 投影 ---------------- */
  function Camera(w, h) {
    this.yaw = -0.62;
    this.pitch = 0.26;
    this.zoom = 1;
    this.focusX = 0;      // 选中部件的轴向聚焦偏移（世界单位，很小）
    this.focusZoom = 0;   // 0..1
    this.resize(w, h);
  }
  Camera.prototype.resize = function (w, h) {
    this.w = w; this.h = h;
    this.cx = w / 2;
    this.cy = h * 0.5;
    this.base = Math.min(w / 9.2, h / 3.35);
  };
  Camera.prototype.project = function (x, y, z) {
    var fx = x - this.focusX * 0.22;
    var cyw = Math.cos(this.yaw), syw = Math.sin(this.yaw);
    var X = fx * cyw - z * syw;
    var Z = fx * syw + z * cyw;
    var cp = Math.cos(this.pitch), sp = Math.sin(this.pitch);
    var Y = y * cp - Z * sp;
    Z = y * sp + Z * cp;
    var s = 900 / (900 + Z * 92);
    var k = this.base * this.zoom * (1 + this.focusZoom * 0.055);
    return { x: this.cx + X * s * k, y: this.cy - Y * s * k, z: Z, s: s * k };
  };

  /* ---------------- 几何基元生成 ---------------- */
  function ring(x, r, segs, phase) {
    var pts = [], i, a;
    for (i = 0; i < segs; i++) {
      a = phase + i / segs * TAU;
      pts.push([x, r * Math.cos(a), r * Math.sin(a)]);
    }
    return { pts: pts, closed: true, spin: false };
  }
  function lerp(a, b, t) { return a + (b - a) * t; }

  function geomFor(p) {
    var out = [];
    var r0 = Math.abs(p.r0), r1 = Math.abs(p.r1);
    var i, s, a, t, xc, r;

    if (p.t === 'disc' || p.t === 'discs') {
      var n = p.t === 'discs' ? p.c : 1;
      for (s = 0; s < n; s++) {
        xc = p.t === 'discs' ? lerp(p.x0, p.x1, n === 1 ? 0.5 : s / (n - 1)) : (p.x0 + p.x1) / 2;
        var halfW = p.t === 'discs' ? 0.045 : (p.x1 - p.x0) / 2;
        out.push(ring(xc - halfW, r1, 40, 0));
        out.push(ring(xc + halfW, r1, 40, 0));
        out.push(ring(xc - halfW, r0, 24, 0));
        out.push(ring(xc + halfW, r0, 24, 0));
        // 辐条 / 腹板
        for (i = 0; i < 8; i++) {
          a = i / 8 * TAU;
          out.push({ pts: [[xc - halfW, r0 * Math.cos(a), r0 * Math.sin(a)],
                           [xc - halfW, r1 * Math.cos(a), r1 * Math.sin(a)],
                           [xc + halfW, r1 * Math.cos(a), r1 * Math.sin(a)],
                           [xc + halfW, r0 * Math.cos(a), r0 * Math.sin(a)]], closed: true, spin: false });
        }
      }
    } else if (p.t === 'blades') {
      var stages = p.stages || 1;
      var perRow = p.c >= 8 ? p.c : 20;
      for (s = 0; s < stages; s++) {
        xc = lerp(p.x0, p.x1, stages === 1 ? 0.5 : (s + 0.42) / stages);
        var chord = (p.x1 - p.x0) / stages * 0.46;
        var tipR = r1 - s * 0.005;
        for (i = 0; i < perRow; i++) {
          a = i / perRow * TAU + s * 0.11;
          var ta = a + 0.20;
          var ca = Math.cos(a), sa = Math.sin(a), ct = Math.cos(ta), st = Math.sin(ta);
          out.push({
            pts: [
              [xc - chord, r0 * ca, r0 * sa],
              [xc - chord * 0.55, tipR * ct, tipR * st],
              [xc + chord * 0.55, tipR * ct, tipR * st],
              [xc + chord, r0 * ca, r0 * sa]
            ],
            closed: true, spin: true, dir: p.t === 'blades' ? (p.g === 'fan' || p.g === 'comp' ? 1 : -1) : 1
          });
        }
      }
    } else if (p.t === 'casing' || p.t === 'ring') {
      var steps = Math.max(2, Math.round((p.x1 - p.x0) / 0.24));
      var prev = null;
      for (s = 0; s <= steps; s++) {
        t = s / steps;
        xc = lerp(p.x0, p.x1, t);
        r = lerp(r0, r1, t);
        var cur = ring(xc, r, 44, 0);
        out.push(cur);
        if (prev) {
          for (i = 0; i < 44; i += 4) {
            out.push({ pts: [prev.pts[i], cur.pts[i]], closed: false, spin: false });
          }
        }
        prev = cur;
      }
    } else if (p.t === 'cone') {
      var csteps = 10;
      for (s = 0; s <= csteps; s++) {
        t = s / csteps;
        xc = lerp(p.x0, p.x1, t);
        r = lerp(r0, r1, t);
        out.push(ring(xc, Math.max(0.004, r), 36, 0));
      }
      for (i = 0; i < 36; i += 6) {
        out.push({ pts: [[p.x0, r0 * Math.cos(i / 36 * TAU), r0 * Math.sin(i / 36 * TAU)],
                         [p.x1, r1 * Math.cos(i / 36 * TAU), r1 * Math.sin(i / 36 * TAU)]], closed: false, spin: false });
      }
    } else if (p.t === 'annulus') {
      var asteps = 8;
      for (s = 0; s <= asteps; s++) {
        t = s / asteps;
        xc = lerp(p.x0, p.x1, t);
        out.push(ring(xc, r0, 32, 0));
        out.push(ring(xc, r1, 40, 0));
      }
    } else if (p.t === 'nozzles') {
      for (i = 0; i < p.c; i++) {
        a = i / p.c * TAU + 0.1;
        var c0 = Math.cos(a), s0 = Math.sin(a);
        out.push({ pts: [[p.x0, r0 * c0, r0 * s0], [p.x1, r0 * c0 * 1.02, r0 * s0 * 1.02]], closed: false, spin: false });
        out.push(ring(p.x1, r0 + 0.02, 8, a - 0.2));
      }
    } else if (p.t === 'sensors') {
      for (i = 0; i < p.c; i++) {
        a = i / p.c * TAU + 0.35;
        var cc = Math.cos(a), ss = Math.sin(a);
        out.push({ pts: [[p.x0, r0 * cc, r0 * ss], [p.x1, r1 * cc, r1 * ss]], closed: false, spin: false });
        out.push({ pts: [[p.x1, r1 * cc, r1 * ss], [p.x1 + 0.03, (r1 + 0.03) * cc, (r1 + 0.03) * ss]], closed: false, spin: false });
      }
    } else if (p.t === 'struts') {
      for (i = 0; i < p.c; i++) {
        a = i / p.c * TAU + 0.2;
        var c1 = Math.cos(a), s1 = Math.sin(a);
        var c2 = Math.cos(a + 0.09), s2 = Math.sin(a + 0.09);
        out.push({ pts: [[(p.x0 + p.x1) / 2, r0 * c1, r0 * s1], [(p.x0 + p.x1) / 2, r1 * c1, r1 * s1],
                         [(p.x0 + p.x1) / 2, r1 * c2, r1 * s2], [(p.x0 + p.x1) / 2, r0 * c2, r0 * s2]], closed: true, spin: false });
      }
    } else if (p.t === 'box') {
      var y0 = p.r0, y1 = p.r1, z0 = -0.19, z1 = 0.19;
      var v = [[p.x0, y0, z0], [p.x1, y0, z0], [p.x1, y0, z1], [p.x0, y0, z1],
               [p.x0, y1, z0], [p.x1, y1, z0], [p.x1, y1, z1], [p.x0, y1, z1]];
      var edges = [[0, 1], [1, 2], [2, 3], [3, 0], [4, 5], [5, 6], [6, 7], [7, 4], [0, 4], [1, 5], [2, 6], [3, 7]];
      for (i = 0; i < edges.length; i++) out.push({ pts: [v[edges[i][0]], v[edges[i][1]]], closed: false, spin: false });
    } else if (p.t === 'tube') {
      var pts = [];
      for (i = 0; i <= 14; i++) {
        t = i / 14;
        a = lerp(-0.15, 1.5, t);
        pts.push([lerp(p.x0, p.x1, t), r1 * Math.cos(a), r1 * Math.sin(a)]);
      }
      out.push({ pts: pts, closed: false, spin: false });
      out.push({ pts: [[p.x1, r1 * Math.cos(1.5), r1 * Math.sin(1.5)], [p.x1 + 0.12, r0 * Math.cos(0.2), r0 * Math.sin(0.2)]], closed: false, spin: false });
    }
    return out;
  }

  /* ---------------- 渲染器 ---------------- */
  function Renderer(canvas) {
    this.canvas = canvas;
    this.ctx = canvas.getContext('2d');
    this.cam = new Camera(600, 400);
    this.parts = (global.ENGINE_MODEL || {}).PARTS || [];
    this.groups = (global.ENGINE_MODEL || {}).GROUPS || [];
    this.geom = {};
    for (var i = 0; i < this.parts.length; i++) this.geom[this.parts[i].id] = geomFor(this.parts[i]);
    this.state = {
      explode: 0, n1: 64, flow: 48, egt: 615, selected: null,
      spin: 0, time: 0, dim: false
    };
    this.hits = [];
    this.dpr = 1;
    this.resize();
  }

  Renderer.prototype.resize = function () {
    var c = this.canvas;
    var w = Math.max(1, c.clientWidth || c.parentNode.clientWidth || 600);
    var h = Math.max(1, c.clientHeight || c.parentNode.clientHeight || 400);
    var dpr = Math.min(global.devicePixelRatio || 1, 2);
    this.dpr = dpr;
    c.width = Math.round(w * dpr);
    c.height = Math.round(h * dpr);
    this.w = w; this.h = h;
    this.cam.resize(w, h);
  };

  Renderer.prototype.offsetFor = function (p) {
    var e = this.state.explode; // 0..1
    var ax = p.ex * 2.05 * e;
    var rr = (p.rr || 0) * 0.72 * e;
    var focus = 0;
    if (this.state.selected) {
      var sel = (global.ENGINE_MODEL.PART_MAP || {})[this.state.selected];
      if (sel) focus = Math.max(0, 1 - Math.abs(sel.ex - p.ex) / 1.2) * 0.06 * e;
    }
    return [ax, rr * 0.86 + focus, rr * 0.52];
  };

  Renderer.prototype.draw = function () {
    var ctx = this.ctx, st = this.state, cam = this.cam;
    cam.zoom = 0.96 / (1 + 1.85 * st.explode);
    var w = this.w, h = this.h;
    ctx.setTransform(this.dpr, 0, 0, this.dpr, 0, 0);
    ctx.clearRect(0, 0, w, h);

    this.drawBackdrop(ctx, w, h);
    this.drawSphere(ctx);
    this.drawAxis(ctx);
    this.drawLight(ctx);

    // ---- 部件收集 ----
    var list = [];
    var selId = st.selected;
    var spinA = st.spin;
    for (var i = 0; i < this.parts.length; i++) {
      var p = this.parts[i];
      var ofs = this.offsetFor(p);
      var prims = this.geom[p.id];
      var dimmed = selId && selId !== p.id;
      var hot = p.hot ? (0.35 + 0.65 * (st.egt / 800)) : 0;
      for (var j = 0; j < prims.length; j++) {
        var pr = prims[j];
        var pts = pr.pts, out = [], zsum = 0, k, y, z, x;
        var rot = pr.spin ? spinA * (pr.dir || 1) * (p.g === 'fan' ? 1.65 : (p.g === 'comp' ? 1.0 : 0.42)) : 0;
        var cr = Math.cos(rot), sr = Math.sin(rot);
        for (k = 0; k < pts.length; k++) {
          x = pts[k][0] + ofs[0];
          y = pts[k][1];
          z = pts[k][2];
          if (rot) {
            var y2 = y * cr - z * sr, z2 = y * sr + z * cr;
            y = y2; z = z2;
          }
          y += ofs[1]; z += ofs[2];
          var q = cam.project(x, y, z);
          out.push(q);
          zsum += q.z;
        }
        list.push({
          pts: out, closed: pr.closed, part: p,
          z: zsum / pts.length,
          alpha: (dimmed ? 0.34 : 1) * (p.w > 1.15 ? 1 : 0.92),
          width: p.w, color: p.mat, hot: hot, selected: selId === p.id, dimmed: !!dimmed
        });
      }
    }
    list.sort(function (a, b) { return b.z - a.z; }); // 远 → 近

    this.hits = [];
    var bbox = {};
    for (i = 0; i < list.length; i++) {
      var seg = list[i];
      this.strokePrim(ctx, seg);
      var b = bbox[seg.part.id] || (bbox[seg.part.id] = { x0: 1e9, y0: 1e9, x1: -1e9, y1: -1e9, order: i });
      b.order = Math.max(b.order, i);
      for (k = 0; k < seg.pts.length; k++) {
        b.x0 = Math.min(b.x0, seg.pts[k].x); b.x1 = Math.max(b.x1, seg.pts[k].x);
        b.y0 = Math.min(b.y0, seg.pts[k].y); b.y1 = Math.max(b.y1, seg.pts[k].y);
      }
    }
    var ids = Object.keys(bbox);
    for (i = 0; i < ids.length; i++) {
      var bb = bbox[ids[i]];
      this.hits.push({ id: ids[i], order: bb.order, x0: bb.x0, y0: bb.y0, x1: bb.x1, y1: bb.y1 });
    }
    this.hits.sort(function (a, b) { return b.order - a.order; });

    this.drawLabels(ctx, w, h);
    this.drawHud(ctx, w, h);
  };

  Renderer.prototype.strokePrim = function (ctx, seg) {
    var pts = seg.pts;
    if (!pts.length) return;
    ctx.beginPath();
    ctx.moveTo(pts[0].x, pts[0].y);
    for (var i = 1; i < pts.length; i++) ctx.lineTo(pts[i].x, pts[i].y);
    if (seg.closed) ctx.closePath();
    var depthFade = Math.max(0.28, Math.min(1, 0.62 + (1 - (seg.z + 3) / 6) * 0.5));
    if (seg.selected) {
      ctx.globalAlpha = 1;
      ctx.strokeStyle = '#bff6ff';
      ctx.lineWidth = seg.width + 0.9;
      ctx.shadowColor = 'rgba(56,224,255,0.95)';
      ctx.shadowBlur = 12;
    } else if (seg.dimmed) {
      ctx.globalAlpha = seg.alpha * depthFade;
      ctx.strokeStyle = seg.color;
      ctx.lineWidth = seg.width * 0.9;
      ctx.shadowBlur = 0;
    } else {
      ctx.globalAlpha = seg.alpha * depthFade;
      ctx.strokeStyle = seg.color;
      ctx.lineWidth = seg.width;
      ctx.shadowColor = seg.hot > 0.4 ? 'rgba(255,168,86,' + (0.55 * seg.hot).toFixed(2) + ')' : 'rgba(56,224,255,0.25)';
      ctx.shadowBlur = seg.hot > 0.4 ? 10 * seg.hot : 3;
    }
    ctx.stroke();
    ctx.shadowBlur = 0;
    ctx.globalAlpha = 1;
  };

  Renderer.prototype.drawBackdrop = function (ctx, w, h) {
    var g = ctx.createRadialGradient(w * 0.5, h * 0.45, 10, w * 0.5, h * 0.5, Math.max(w, h) * 0.72);
    g.addColorStop(0, 'rgba(16,48,68,0.55)');
    g.addColorStop(0.55, 'rgba(6,16,25,0.35)');
    g.addColorStop(1, 'rgba(2,4,8,0)');
    ctx.fillStyle = g;
    ctx.fillRect(0, 0, w, h);
  };

  // 线框球体背景
  Renderer.prototype.drawSphere = function (ctx) {
    var cam = this.cam, R = 2.62, segs = 30;
    var rot = this.state.time * 0.06;
    ctx.save();
    ctx.strokeStyle = 'rgba(56,224,255,0.12)';
    ctx.lineWidth = 0.7;
    for (var lat = -2; lat <= 2; lat++) {
      var phi = lat * 0.42;
      var rr = R * Math.cos(phi), yy = R * Math.sin(phi);
      ctx.beginPath();
      for (var i = 0; i <= segs; i++) {
        var a = i / segs * TAU + rot;
        var q = cam.project(rr * Math.cos(a) * 0.86, yy * 0.86, rr * Math.sin(a) * 0.86);
        i ? ctx.lineTo(q.x, q.y) : ctx.moveTo(q.x, q.y);
      }
      ctx.stroke();
    }
    for (var lon = 0; lon < 8; lon++) {
      var la = lon / 8 * Math.PI;
      ctx.beginPath();
      for (var j = 0; j <= segs; j++) {
        var ph = j / segs * TAU;
        var x = R * Math.cos(ph) * Math.cos(la) * 0.86;
        var y = R * Math.sin(ph) * 0.86;
        var z = R * Math.cos(ph) * Math.sin(la) * 0.86;
        var q2 = cam.project(x, y, z);
        j ? ctx.lineTo(q2.x, q2.y) : ctx.moveTo(q2.x, q2.y);
      }
      ctx.stroke();
    }
    ctx.restore();
  };

  Renderer.prototype.drawAxis = function (ctx) {
    var cam = this.cam, st = this.state;
    ctx.save();
    ctx.setLineDash([5, 7]);
    ctx.strokeStyle = 'rgba(56,224,255,0.22)';
    ctx.lineWidth = 1;
    var a = cam.project(-4.5, 0, 0), b = cam.project(4.9, 0, 0);
    ctx.beginPath(); ctx.moveTo(a.x, a.y); ctx.lineTo(b.x, b.y); ctx.stroke();
    ctx.setLineDash([]);
    // 站位刻度
    var stations = [['S0', -3.4], ['S2', -2.86], ['S3', -1.9], ['S4', 0.0], ['S5', 1.15], ['S6', 2.25], ['S7', 3.4]];
    ctx.font = '9px ui-monospace,Consolas,monospace';
    ctx.fillStyle = 'rgba(120,170,195,0.55)';
    ctx.strokeStyle = 'rgba(56,224,255,0.25)';
    for (var i = 0; i < stations.length; i++) {
      var q = cam.project(stations[i][1], 0, 0);
      var up = cam.project(stations[i][1], 0.12, 0);
      ctx.beginPath(); ctx.moveTo(q.x, q.y); ctx.lineTo(q.x, q.y - 9); ctx.stroke();
      ctx.fillText(stations[i][0], q.x - 7, q.y + 15);
    }
    // 拆解行程标尺
    if (st.explode > 0.02) {
      ctx.strokeStyle = 'rgba(255,179,71,0.45)';
      var s0 = cam.project(-3.42 + (global.ENGINE_MODEL.PART_MAP['fan-spinner'] ? -1.42 * 2.05 * st.explode : 0), 0, 0);
      var s1 = cam.project(-3.42, 0, 0);
      ctx.beginPath(); ctx.moveTo(s1.x, s1.y + 26); ctx.lineTo(s0.x, s0.y + 26); ctx.stroke();
      ctx.fillStyle = 'rgba(255,179,71,0.75)';
      ctx.font = '9px ui-monospace,Consolas,monospace';
      ctx.fillText('行程 ' + Math.round(st.explode * 100) + '%', Math.min(s0.x, s1.x), s0.y + 40);
    }
    ctx.restore();
  };

  // 体积光 + 燃烧辉光（受工况驱动）
  Renderer.prototype.drawLight = function (ctx) {
    var cam = this.cam, st = this.state;
    var heat = Math.max(0, Math.min(1, (st.egt - 380) / 440));
    var flow = Math.max(0, Math.min(1, st.flow / 100));
    var c = cam.project(0.02 + 0.12 * 2.05 * st.explode, 0, 0);
    var c2 = cam.project(0.02 + 0.12 * 2.05 * st.explode, 0.9, 0.35);
    var rad = Math.hypot(c2.x - c.x, c2.y - c.y) * 1.15 + 20;
    ctx.save();
    ctx.globalCompositeOperation = 'lighter';
    var g = ctx.createRadialGradient(c.x, c.y, 2, c.x, c.y, rad);
    g.addColorStop(0, 'rgba(255,206,140,' + (0.42 * (0.35 + heat * 0.65)).toFixed(3) + ')');
    g.addColorStop(0.35, 'rgba(255,150,64,' + (0.20 * (0.3 + heat * 0.7)).toFixed(3) + ')');
    g.addColorStop(1, 'rgba(255,120,40,0)');
    ctx.fillStyle = g;
    ctx.beginPath(); ctx.arc(c.x, c.y, rad, 0, TAU); ctx.fill();

    // 体积光束（沿轴向后）
    var rays = 9, flick = 0.85 + Math.sin(st.time * 3.1) * 0.15;
    for (var i = 0; i < rays; i++) {
      var t = i / (rays - 1) - 0.5;
      var p0 = cam.project(0.3 + 0.12 * 2.05 * st.explode, t * 0.5, t * 0.34);
      var p1 = cam.project(3.7 + 0.12 * 2.05 * st.explode, t * 1.5, t * 0.9);
      ctx.beginPath();
      ctx.moveTo(p0.x, p0.y);
      ctx.lineTo(p1.x, p1.y);
      ctx.strokeStyle = 'rgba(255,190,120,' + (0.10 * flow * flick * (0.4 + heat)).toFixed(3) + ')';
      ctx.lineWidth = 6 + 10 * flow;
      ctx.lineCap = 'round';
      ctx.stroke();
    }
    // 进气光带
    var a0 = cam.project(-3.9, 0.62, 0.2), a1 = cam.project(-1.2, 0.95, 0.3);
    ctx.beginPath(); ctx.moveTo(a0.x, a0.y); ctx.lineTo(a1.x, a1.y);
    ctx.strokeStyle = 'rgba(120,225,255,' + (0.10 * flow + 0.04).toFixed(3) + ')';
    ctx.lineWidth = 14; ctx.stroke();
    ctx.restore();
  };

  // 分组引线标签
  Renderer.prototype.drawLabels = function (ctx, w, h) {
    var cam = this.cam, st = this.state, parts = this.parts;
    var anchors = {};
    for (var i = 0; i < parts.length; i++) {
      var p = parts[i];
      var ofs = this.offsetFor(p);
      var xm = (p.x0 + p.x1) / 2 + ofs[0];
      var rTop = Math.abs(p.t === 'box' ? p.r1 : (Math.abs(p.r0) > Math.abs(p.r1) ? p.r0 : p.r1));
      var q = cam.project(xm, rTop + 0.12 + ofs[1], ofs[2] + 0.1);
      var g = anchors[p.g];
      if (!g || q.y < g.y) anchors[p.g] = { x: q.x, y: q.y, p: p };
    }
    var slots = [];
    var gs = this.groups;
    var midY = h * 0.5;
    for (i = 0; i < gs.length; i++) {
      var a = anchors[gs[i].id];
      if (!a) continue;
      slots.push({ id: gs[i].id, name: gs[i].name, code: gs[i].code, ax: a.x, ay: a.y, side: a.x < w * 0.5 ? -1 : 1 });
    }
    // 左右分列 + 纵向避让
    var cols = { '-1': [], '1': [] };
    for (i = 0; i < slots.length; i++) cols[slots[i].side === -1 ? '-1' : '1'].push(slots[i]);
    var self = this;
    ['-1', '1'].forEach(function (k) {
      var arr = cols[k];
      arr.sort(function (a, b) { return a.ay - b.ay; });
      var gap = 30, last = -1e9;
      for (var j = 0; j < arr.length; j++) {
        var y = Math.max(arr[j].ay, last + gap);
        last = y;
      }
      var maxY = h - 34, minY = 26;
      var over = last - maxY;
      if (over > 0) for (var k2 = arr.length - 1; k2 >= 0; k2--) {
        arr[k2].ly = Math.min(maxY, Math.max(minY, arr[k2].ly || (arr[k2].ay)));
      }
      last = -1e9;
      for (var j2 = 0; j2 < arr.length; j2++) {
        var yy = Math.max(arr[j2].ay, last + gap);
        yy = Math.min(maxY, yy);
        arr[j2].ly = yy;
        last = yy;
      }
    });
    ctx.save();
    ctx.font = '10px ui-monospace,Consolas,monospace';
    for (i = 0; i < slots.length; i++) {
      var s = slots[i];
      var ly = s.ly || s.ay;
      var isNear = st.selected && (global.ENGINE_MODEL.PART_MAP[st.selected] || {}).g === s.id;
      var lx = s.side === -1 ? 18 : w - 18;
      var edge = s.side === -1 ? w * 0.30 : w * 0.70;
      var ex = s.side === -1 ? Math.min(edge, s.ax - 6) : Math.max(edge, s.ax + 6);
      ctx.strokeStyle = isNear ? 'rgba(56,224,255,0.9)' : 'rgba(56,224,255,0.30)';
      ctx.lineWidth = 1;
      ctx.beginPath();
      ctx.moveTo(s.ax, s.ay);
      ctx.lineTo(ex, ly);
      ctx.lineTo(lx + (s.side === -1 ? 8 : -8), ly);
      ctx.stroke();
      ctx.beginPath();
      ctx.arc(s.ax, s.ay, 2, 0, TAU);
      ctx.fillStyle = isNear ? '#7ff0ff' : 'rgba(56,224,255,0.6)';
      ctx.fill();
      var label = s.name;
      ctx.fillStyle = isNear ? '#bff6ff' : 'rgba(150,196,214,0.82)';
      ctx.textAlign = s.side === -1 ? 'left' : 'right';
      ctx.fillText(label, lx, ly + 3.5);
      ctx.fillStyle = 'rgba(94,140,162,0.7)';
      ctx.font = '8.5px ui-monospace,Consolas,monospace';
      ctx.fillText(s.code, lx, ly + 14);
      ctx.font = '10px ui-monospace,Consolas,monospace';
    }
    ctx.restore();
    ctx.textAlign = 'left';
  };

  // 四角 HUD 刻度
  Renderer.prototype.drawHud = function (ctx, w, h) {
    ctx.save();
    ctx.strokeStyle = 'rgba(56,224,255,0.22)';
    ctx.fillStyle = 'rgba(94,140,162,0.55)';
    ctx.lineWidth = 1;
    ctx.font = '8.5px ui-monospace,Consolas,monospace';
    var i;
    for (i = 0; i < 14; i++) {
      var y = 30 + i * ((h - 60) / 13);
      var long = i % 4 === 0;
      ctx.beginPath(); ctx.moveTo(0, y); ctx.lineTo(long ? 10 : 5, y); ctx.stroke();
      ctx.beginPath(); ctx.moveTo(w, y); ctx.lineTo(w - (long ? 10 : 5), y); ctx.stroke();
      if (long) ctx.fillText(String(14 - i).padStart(2, '0'), 13, y + 3);
    }
    for (i = 0; i < 20; i++) {
      var x = 40 + i * ((w - 80) / 19);
      var lg = i % 5 === 0;
      ctx.beginPath(); ctx.moveTo(x, 0); ctx.lineTo(x, lg ? 9 : 4); ctx.stroke();
      ctx.beginPath(); ctx.moveTo(x, h); ctx.lineTo(x, h - (lg ? 9 : 4)); ctx.stroke();
    }
    ctx.restore();
  };

  Renderer.prototype.pick = function (px, py) {
    for (var i = 0; i < this.hits.length; i++) {
      var b = this.hits[i];
      if (px >= b.x0 - 4 && px <= b.x1 + 4 && py >= b.y0 - 4 && py <= b.y1 + 4) return b.id;
    }
    return null;
  };

  // 强制降级时使用的静态拼接图（绘制一次 → dataURL，不含任何动画）
  Renderer.prototype.renderStatic = function (w, h) {
    var off = document.createElement('canvas');
    off.width = w; off.height = h;
    var fake = { clientWidth: w, clientHeight: h, parentNode: { clientWidth: w, clientHeight: h } };
    var saveCanvas = this.canvas, saveCtx = this.ctx, saveW = this.w, saveH = this.h, saveDpr = this.dpr;
    var saveCam = this.cam;
    this.canvas = off; this.ctx = off.getContext('2d');
    this.w = w; this.h = h; this.dpr = 1;
    this.cam = new Camera(w, h);
    this.cam.yaw = -0.62; this.cam.pitch = 0.24;
    var st = this.state;
    var keep = { explode: st.explode, spin: st.spin, n1: st.n1, flow: st.flow, egt: st.egt, selected: st.selected, time: st.time };
    st.explode = 0.55; st.spin = 0.42; st.time = 1.2; st.selected = null;
    this.ctx.setTransform(1, 0, 0, 1, 0, 0);
    // 静态底
    var ctx = this.ctx;
    var g = ctx.createLinearGradient(0, 0, 0, h);
    g.addColorStop(0, '#071019'); g.addColorStop(1, '#03060a');
    ctx.fillStyle = g; ctx.fillRect(0, 0, w, h);
    this.drawBackdrop(ctx, w, h);
    this.drawSphere(ctx);
    this.drawAxis(ctx);
    this.drawLight(ctx);
    var list = [], i, j, k, pts, out, zsum, p, pr, ofs;
    for (i = 0; i < this.parts.length; i++) {
      p = this.parts[i]; ofs = this.offsetFor(p);
      var prims = this.geom[p.id];
      for (j = 0; j < prims.length; j++) {
        pr = prims[j]; pts = pr.pts; out = []; zsum = 0;
        var rot = pr.spin ? st.spin * (pr.dir || 1) * (p.g === 'fan' ? 1.65 : (p.g === 'comp' ? 1.0 : 0.42)) : 0;
        var cr = Math.cos(rot), sr = Math.sin(rot);
        for (k = 0; k < pts.length; k++) {
          var x = pts[k][0] + ofs[0], y = pts[k][1], z = pts[k][2];
          if (rot) { var y2 = y * cr - z * sr, z2 = y * sr + z * cr; y = y2; z = z2; }
          y += ofs[1]; z += ofs[2];
          var q = this.cam.project(x, y, z);
          out.push(q); zsum += q.z;
        }
        list.push({ pts: out, closed: pr.closed, part: p, z: zsum / pts.length,
          alpha: (p.w > 1.15 ? 1 : 0.92), width: p.w, color: p.mat,
          hot: p.hot ? 0.8 : 0, selected: false, dimmed: false });
      }
    }
    list.sort(function (a, b) { return b.z - a.z; });
    for (i = 0; i < list.length; i++) this.strokePrim(ctx, list[i]);
    this.drawLabels(ctx, w, h);
    this.drawHud(ctx, w, h);
    var url = off.toDataURL('image/png');
    this.canvas = saveCanvas; this.ctx = saveCtx; this.w = saveW; this.h = saveH; this.dpr = saveDpr; this.cam = saveCam;
    st.explode = keep.explode; st.spin = keep.spin; st.n1 = keep.n1; st.flow = keep.flow; st.egt = keep.egt;
    st.selected = keep.selected; st.time = keep.time;
    return url;
  };

  global.ENGINE_RENDER = { Renderer: Renderer, geomFor: geomFor };
})(window);
