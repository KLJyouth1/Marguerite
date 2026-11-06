/* TURBO-9000E 交互层：零件树 / 参数面板与折线图 / 时间轴拖段 / 顶栏 Tab / 键盘走查 */
(function () {
  'use strict';
  var EE = window.EE;

  var SEGMENTS = [
    { id: 'to',  name: '起飞爬升', en: 'TO',  span: [0, 30],  v: { n1: [58, 100], flow: [180, 424], egt: [420, 908] }, def: 0.94 },
    { id: 'crz', name: '巡航',     en: 'CRZ', span: [30, 70], v: { n1: [52, 92],  flow: [165, 342], egt: [395, 715] }, def: 0.62 },
    { id: 'mct', name: '最大连续', en: 'MCT', span: [70, 100], v: { n1: [56, 97],  flow: [175, 396], egt: [415, 862] }, def: 0.84 }
  ];
  EE.SEGMENTS = SEGMENTS;

  function el(tag, cls, txt) {
    var n = document.createElement(tag);
    if (cls) n.className = cls;
    if (txt != null) n.textContent = txt;
    return n;
  }
  function clamp(v, a, b) { return v < a ? a : v > b ? b : v; }
  function lerp(a, b, t) { return a + (b - a) * t; }

  EE.createUI = function (state, hooks) {
    var parts = EE.PARTS;
    var treeEl = document.getElementById('tree');
    var qEl = document.getElementById('q');
    var visibleIds = [];

    /* ---------------- 零件树 ---------------- */
    var groups = EE.MODULES.map(function (m) {
      var g = el('div', 'tgroup');
      g.dataset.mod = m.id;
      var head = el('button', 'ghead');
      head.type = 'button';
      head.setAttribute('aria-expanded', 'true');
      head.appendChild(el('span', 'caret', '›'));
      head.appendChild(el('span', '', m.name));
      head.appendChild(el('span', 'cnt', m.code));
      var list = el('div', 'tlist');
      list.setAttribute('role', 'group');
      list.setAttribute('aria-label', m.name);
      g.appendChild(head); g.appendChild(list);
      treeEl.appendChild(g);
      var items = parts.filter(function (p) { return p.mod === m.id; }).map(function (p) {
        var b = el('button', 'titem');
        b.type = 'button';
        b.setAttribute('role', 'treeitem');
        b.setAttribute('aria-selected', 'false');
        b.tabIndex = -1;
        b.dataset.id = p.id;
        var sw = el('span', 'swatch');
        sw.style.color = p.color;
        b.appendChild(sw);
        b.appendChild(el('span', 'code', p.code));
        b.appendChild(el('span', 'nm', p.name));
        b.appendChild(el('span', 'q', 'x' + p.qty));
        b.addEventListener('click', function () { select(p.id, 'tree'); });
        list.appendChild(b);
        return b;
      });
      head.addEventListener('click', function () {
        var open = head.getAttribute('aria-expanded') === 'true';
        head.setAttribute('aria-expanded', open ? 'false' : 'true');
        list.hidden = open;
        refreshTabbables();
      });
      return { mod: m, g: g, head: head, list: list, items: items };
    });

    function allItems() {
      var out = [];
      groups.forEach(function (gr) { gr.items.forEach(function (it) { if (!it.hidden) out.push(it); }); });
      return out;
    }
    function refreshTabbables() {
      var vis = visibleIds.length ? allItems().filter(function (it) { return visibleIds.indexOf(it.dataset.id) >= 0; }) : allItems();
      var cur = document.activeElement;
      if (vis.length) {
        var hasFocus = vis.indexOf(cur) >= 0;
        vis.forEach(function (it, i) { it.tabIndex = (hasFocus ? (it === cur ? 0 : -1) : (i === 0 ? 0 : -1)); });
      }
      var count = document.getElementById('treeCount');
      if (count) count.textContent = (visibleIds.length ? visibleIds.length : parts.length) + ' / ' + parts.length;
    }

    /* 搜索过滤 */
    qEl.addEventListener('input', function () {
      var q = qEl.value.trim().toLowerCase();
      visibleIds = [];
      parts.forEach(function (p) {
        var hit = !q || p.name.toLowerCase().indexOf(q) >= 0 || p.code.toLowerCase().indexOf(q) >= 0 ||
          (EE.MODULES.filter(function (m) { return m.id === p.mod; })[0].name.indexOf(q) >= 0);
        if (hit) visibleIds.push(p.id);
      });
      groups.forEach(function (gr) {
        var any = false;
        gr.items.forEach(function (it) {
          var on = visibleIds.indexOf(it.dataset.id) >= 0;
          it.hidden = !on; if (on) any = true;
        });
        gr.g.hidden = !any;
        if (any && q) { gr.head.setAttribute('aria-expanded', 'true'); gr.list.hidden = false; }
      });
      if (!visibleIds.length) {
        if (!document.getElementById('tempty')) {
          var e = el('div', 'tempty', '无匹配零件，试试「涡轮」「风扇」或代号 HPC');
          e.id = 'tempty';
          treeEl.appendChild(e);
        }
      } else {
        var t = document.getElementById('tempty'); if (t) t.remove();
      }
      refreshTabbables();
    });

    /* ---------------- 选中联动 ---------------- */
    function select(id, from) {
      state.selected = id;
      var p = EE.byId[id];
      groups.forEach(function (gr) {
        gr.items.forEach(function (it) {
          var on = it.dataset.id === id;
          it.setAttribute('aria-selected', on ? 'true' : 'false');
          if (on) { it.tabIndex = 0; if (from !== 'tree' && it.scrollIntoView) it.scrollIntoView({ block: 'nearest' }); }
        });
      });
      renderParams(p);
      var hud = document.getElementById('hudPart');
      if (hud) hud.textContent = p.name + ' · ' + p.code;
      document.getElementById('paramCode').textContent = p.code;
      hooks.onSelect(id);
    }

    /* ---------------- 参数面板 ---------------- */
    function fmtRange(r, unit) {
      if (!r || r[0] == null || r[1] == null) return '—';
      return r[0] + ' – ' + r[1] + ' ' + unit;
    }
    function renderParams(p) {
      document.getElementById('pTitle').textContent = p.name;
      document.getElementById('pSub').textContent = p.code + ' / ' + modName(p.mod) + ' / ' + p.qty + ' 件';
      var kv = document.getElementById('pKv');
      kv.innerHTML = '';
      var rows = [
        ['数量', String(p.qty) + ' 件'],
        ['温度区间', fmtRange(p.kv.temp, 'C')],
        ['压力区间', fmtRange(p.kv.press, 'kPa')],
        ['材料', p.kv.mat],
        ['在翼寿命', p.kv.life || '—']
      ];
      rows.forEach(function (r) {
        kv.appendChild(el('dt', '', r[0]));
        kv.appendChild(el('dd', '', r[1]));
      });
      document.getElementById('pDesc').textContent = p.desc;
      var chips = document.getElementById('pChips');
      chips.innerHTML = '';
      chips.appendChild(el('span', 'chip', modName(p.mod)));
      chips.appendChild(el('span', 'chip', p.rotor ? '转子件' : '静子件'));
      chips.appendChild(el('span', 'chip hot', '演示值'));
      drawSpark(p);
      updateLive();
    }
    function modName(id) {
      var m = EE.MODULES.filter(function (x) { return x.id === id; })[0];
      return m ? m.name : id;
    }

    function drawSpark(p) {
      var cv = document.getElementById('spark');
      if (!cv) return;
      var dpr = Math.min(window.devicePixelRatio || 1, 2);
      var w = cv.clientWidth || 220, h = 64;
      cv.width = Math.round(w * dpr); cv.height = Math.round(h * dpr);
      var c = cv.getContext('2d');
      c.setTransform(dpr, 0, 0, dpr, 0, 0);
      c.clearRect(0, 0, w, h);
      var s = p.series, mn = Math.min.apply(null, s), mx = Math.max.apply(null, s);
      var pad = 3, top = 6, bot = h - 12;
      var X = function (i) { return pad + i * (w - pad * 2) / (s.length - 1); };
      var Y = function (v) { return bot - (v - mn) / Math.max(1, mx - mn) * (bot - top); };
      /* 网格 */
      c.strokeStyle = 'rgba(95,228,255,.10)'; c.lineWidth = 1;
      for (var g = 0; g < 4; g++) {
        var gy = top + g * (bot - top) / 3;
        c.beginPath(); c.moveTo(pad, gy); c.lineTo(w - pad, gy); c.stroke();
      }
      /* 面积 */
      var grad = c.createLinearGradient(0, top, 0, bot);
      grad.addColorStop(0, 'rgba(95,228,255,.34)');
      grad.addColorStop(1, 'rgba(95,228,255,0)');
      c.beginPath(); c.moveTo(X(0), bot);
      for (var i = 0; i < s.length; i++) c.lineTo(X(i), Y(s[i]));
      c.lineTo(X(s.length - 1), bot); c.closePath();
      c.fillStyle = grad; c.fill();
      /* 折线 */
      c.beginPath();
      for (i = 0; i < s.length; i++) { i ? c.lineTo(X(i), Y(s[i])) : c.moveTo(X(i), Y(s[i])); }
      c.strokeStyle = '#7ceaff'; c.lineWidth = 1.4; c.stroke();
      /* 末点 */
      c.beginPath(); c.arc(X(s.length - 1), Y(s[s.length - 1]), 2.2, 0, Math.PI * 2);
      c.fillStyle = '#d9fbff'; c.fill();
      document.getElementById('chMax').textContent = mx + ' C';
      document.getElementById('chMin').textContent = mn;
      document.getElementById('chMaxLbl').textContent = mx;
    }

    /* ---------------- 时间轴 ---------------- */
    var segRows = document.getElementById('segRows');
    var segEls = [];
    SEGMENTS.forEach(function (sg, i) {
      var d = el('div', 'seg');
      d.setAttribute('role', 'slider');
      d.setAttribute('tabindex', '0');
      d.setAttribute('aria-label', sg.name + ' 段工况强度（可拖动）');
      d.setAttribute('aria-valuemin', '0');
      d.setAttribute('aria-valuemax', '100');
      d.setAttribute('aria-valuenow', Math.round(state.seg[i] * 100));
      d.dataset.i = i;
      var fill = el('div', 'fill');
      var cap = el('div', 'cap');
      cap.appendChild(el('span', '', sg.name));
      cap.appendChild(el('em', '', sg.en));
      var knob = el('div', 'knob');
      d.appendChild(fill); d.appendChild(knob); d.appendChild(cap);
      segRows.appendChild(d);
      segEls.push({ root: d, fill: fill, knob: knob, sg: sg, i: i });

      function apply(clientX) {
        var r = d.getBoundingClientRect();
        var v = clamp((clientX - r.left) / Math.max(1, r.width), 0.02, 1);
        state.seg[i] = v;
        state.activeSeg = i;
        state.playhead = (sg.span[0] + sg.span[1]) / 2;
        paintSegs();
        updateLive();
        hooks.onTimeline(i, v);
      }
      d.addEventListener('pointerdown', function (ev) {
        d.setPointerCapture(ev.pointerId);
        apply(ev.clientX);
        var move = function (e2) { apply(e2.clientX); };
        var up = function () {
          d.removeEventListener('pointermove', move);
          d.removeEventListener('pointerup', up);
          d.removeEventListener('pointercancel', up);
        };
        d.addEventListener('pointermove', move);
        d.addEventListener('pointerup', up);
        d.addEventListener('pointercancel', up);
      });
      d.addEventListener('keydown', function (ev) {
        var step = ev.shiftKey ? 10 : 3;
        if (ev.key === 'ArrowRight' || ev.key === 'ArrowUp') { state.seg[i] = clamp(state.seg[i] + step / 100, 0.02, 1); }
        else if (ev.key === 'ArrowLeft' || ev.key === 'ArrowDown') { state.seg[i] = clamp(state.seg[i] - step / 100, 0.02, 1); }
        else if (ev.key === 'Home') { state.seg[i] = 0.02; }
        else if (ev.key === 'End') { state.seg[i] = 1; }
        else if (ev.key === 'Enter' || ev.key === ' ') { state.playhead = (sg.span[0] + sg.span[1]) / 2; }
        else return;
        ev.preventDefault();
        state.activeSeg = i;
        state.playhead = (sg.span[0] + sg.span[1]) / 2;
        paintSegs(); updateLive(); hooks.onTimeline(i, state.seg[i]);
      });
    });

    function paintSegs() {
      segEls.forEach(function (s) {
        var v = state.seg[s.i];
        s.fill.style.width = (v * 100).toFixed(1) + '%';
        s.knob.style.left = (v * 100).toFixed(1) + '%';
        s.root.setAttribute('aria-valuenow', Math.round(v * 100));
        s.root.setAttribute('aria-valuetext', Math.round(v * 100) + '%');
        s.root.dataset.active = (state.activeSeg === s.i) ? 'true' : 'false';
      });
      var ph = document.getElementById('playhead');
      if (ph) ph.style.left = state.playhead + '%';
      var pl = document.getElementById('play');
      if (pl && String(pl.value) !== String(Math.round(state.playhead))) pl.value = Math.round(state.playhead);
    }

    var playEl = document.getElementById('play');
    playEl.addEventListener('input', function () {
      state.playhead = Number(playEl.value);
      state.activeSeg = segIndexAt(state.playhead);
      paintSegs(); updateLive(); hooks.onPlayhead(state.playhead);
    });
    function segIndexAt(t) {
      for (var i = 0; i < SEGMENTS.length; i++) if (t >= SEGMENTS[i].span[0] && t <= SEGMENTS[i].span[1]) return i;
      return SEGMENTS.length - 1;
    }

    function segmentValues(i) {
      var sg = SEGMENTS[i], t = state.seg[i];
      return { n1: lerp(sg.v.n1[0], sg.v.n1[1], t), flow: lerp(sg.v.flow[0], sg.v.flow[1], t), egt: lerp(sg.v.egt[0], sg.v.egt[1], t) };
    }
    function updateLive() {
      var i = state.activeSeg, v = segmentValues(i);
      state.n1 = v.n1; state.flow = v.flow; state.egt = v.egt; state.rpm = clamp((v.n1 - 45) / 60, 0, 1);
      var map = { rdN1: v.n1.toFixed(1) + '%', rdFlow: v.flow.toFixed(0) + ' kg/s', rdEgt: v.egt.toFixed(0) + ' C', segName: SEGMENTS[i].name,
        rdN1b: v.n1.toFixed(1) + '%', rdFlowb: v.flow.toFixed(0) + ' kg/s', rdEgtb: v.egt.toFixed(0) + ' C' };
      for (var k in map) { var n = document.getElementById(k); if (n) n.textContent = map[k]; }
      var live = document.getElementById('liveRow');
      if (live) live.textContent = SEGMENTS[i].name + ' 段 / 强度 ' + Math.round(state.seg[i] * 100) + '%';
    }

    /* ---------------- 拆解滑块 ---------------- */
    var exEl = document.getElementById('explode');
    exEl.addEventListener('input', function () {
      state.explode = Number(exEl.value) / 100;
      paintExplode(); hooks.onExplode(state.explode);
    });
    function paintExplode() {
      var v = Math.round(state.explode * 100);
      var n = document.getElementById('explodeVal'); if (n) n.textContent = v + '%';
      var h = document.getElementById('hudExplode'); if (h) h.textContent = v;
      exEl.style.setProperty('--pct', v + '%');
      exEl.setAttribute('aria-valuetext', v + '% 拆解');
      if (String(exEl.value) !== String(v)) exEl.value = v;
    }

    /* ---------------- 顶栏 Tab ---------------- */
    var tabs = Array.prototype.slice.call(document.querySelectorAll('.tab'));
    tabs.forEach(function (t, i) {
      t.addEventListener('click', function () { setTab(t.dataset.tab); });
      t.addEventListener('keydown', function (ev) {
        if (ev.key !== 'ArrowRight' && ev.key !== 'ArrowLeft') return;
        ev.preventDefault();
        var nx = tabs[(i + (ev.key === 'ArrowRight' ? 1 : tabs.length - 1)) % tabs.length];
        nx.focus(); setTab(nx.dataset.tab);
      });
    });
    function setTab(name) {
      state.tab = name;
      tabs.forEach(function (t) { t.setAttribute('aria-selected', t.dataset.tab === name ? 'true' : 'false'); });
      var map = { overview: ['panel-tree', 'panel-view', 'panel-params'], tree: ['panel-tree'], view: ['panel-view'], params: ['panel-params'], timeline: ['panel-view'] };
      ['panel-tree', 'panel-view', 'panel-params'].forEach(function (id) {
        var n = document.getElementById(id);
        if (!n) return;
        n.classList.toggle('is-focus', map[name] && map[name].indexOf(id) >= 0 && name !== 'overview');
      });
      /* 移动端：Tab 同时切换单栏显示 */
      if (window.matchMedia('(max-width:840px)').matches) {
        var mob = { overview: 'view', tree: 'tree', view: 'view', params: 'params', timeline: 'view' }[name] || 'view';
        showPanel(mob);
      }
      hooks.onTab && hooks.onTab(name);
    }

    /* ---------------- 移动端面板切换 ---------------- */
    var mobBtns = Array.prototype.slice.call(document.querySelectorAll('.mobswitch button'));
    function showPanel(name) {
      ['tree', 'view', 'params'].forEach(function (p) {
        var n = document.getElementById('panel-' + p);
        if (n) n.classList.toggle('is-active', p === name);
      });
      mobBtns.forEach(function (b) { b.setAttribute('aria-pressed', b.dataset.panel === name ? 'true' : 'false'); });
      hooks.onResize && hooks.onResize();
    }
    mobBtns.forEach(function (b) {
      b.addEventListener('click', function () { showPanel(b.dataset.panel); });
    });

    /* ---------------- 降级 / 动效开关 ---------------- */
    var dgBtn = document.getElementById('degradeBtn');
    dgBtn.addEventListener('click', function () {
      hooks.onDegrade(!state.degrade, 'manual');
    });
    var moBtn = document.getElementById('motionBtn');
    moBtn.addEventListener('click', function () {
      hooks.onMotion(!state.motion);
    });

    function renderDegrade(on, reason) {
      var layer = document.getElementById('degrade');
      var img = document.getElementById('degradeImg');
      if (on) {
        if (!img.getAttribute('src')) img.setAttribute('src', hooks.snapshot());
        layer.classList.add('on');
        layer.setAttribute('aria-hidden', 'false');
        dgBtn.setAttribute('aria-pressed', 'true');
        dgBtn.textContent = '恢复 3D 视图';
        var note = layer.querySelector('.degrade-note b');
        if (note && reason === 'auto') note.textContent = '当前设备不支持 3D，已降级为静态视图';
      } else {
        layer.classList.remove('on');
        layer.setAttribute('aria-hidden', 'true');
        dgBtn.setAttribute('aria-pressed', 'false');
        dgBtn.textContent = '强制降级视图';
      }
      hooks.onResize && hooks.onResize();
    }
    function renderMotion(on) {
      moBtn.setAttribute('aria-pressed', on ? 'false' : 'true');
      moBtn.textContent = on ? '动效 开' : '动效 关';
    }

    /* ---------------- 键盘走查 ---------------- */
    document.addEventListener('keydown', function (ev) {
      var items = allItems().filter(function (it) { return visibleIds.length ? visibleIds.indexOf(it.dataset.id) >= 0 : true; });
      if (document.activeElement && document.activeElement.classList.contains('titem')) {
        var idx = items.indexOf(document.activeElement);
        if (ev.key === 'ArrowDown' || ev.key === 'ArrowUp') {
          ev.preventDefault();
          var nx = items[clamp(idx + (ev.key === 'ArrowDown' ? 1 : -1), 0, items.length - 1)];
          if (nx) { items.forEach(function (o) { o.tabIndex = -1; }); nx.tabIndex = 0; nx.focus(); }
        } else if (ev.key === 'Home' || ev.key === 'End') {
          ev.preventDefault();
          var t = items[ev.key === 'Home' ? 0 : items.length - 1];
          if (t) { items.forEach(function (o) { o.tabIndex = -1; }); t.tabIndex = 0; t.focus(); }
        } else if (ev.key === 'Enter' || ev.key === ' ') {
          ev.preventDefault();
          select(document.activeElement.dataset.id, 'tree');
        }
      }
      /* 爆炸画布上：方向键切换部件、Enter 进入零件树 */
      if (document.activeElement && document.activeElement.id === 'stage') {
        var ids = parts.map(function (p) { return p.id; });
        var ci = ids.indexOf(state.selected);
        if (ev.key === 'ArrowRight' || ev.key === 'ArrowDown') { ev.preventDefault(); select(ids[(ci + 1) % ids.length], 'stage'); }
        else if (ev.key === 'ArrowLeft' || ev.key === 'ArrowUp') { ev.preventDefault(); select(ids[(ci - 1 + ids.length) % ids.length], 'stage'); }
        else if (ev.key === 'Enter') {
          ev.preventDefault();
          var cur = treeEl.querySelector('.titem[data-id="' + state.selected + '"]');
          if (cur) { allItems().forEach(function (o) { o.tabIndex = -1; }); cur.tabIndex = 0; cur.focus(); }
        }
      }
    });

    /* ---------------- 初始化 ---------------- */
    refreshTabbables();
    paintSegs();
    paintExplode();
    renderMotion(state.motion);
    select(state.selected, 'init');
    updateLive();

    return {
      select: select,
      setExplode: function (v) { state.explode = clamp(v, 0, 1); paintExplode(); },
      setPlayhead: function (v) { state.playhead = clamp(v, 0, 100); state.activeSeg = segIndexAt(state.playhead); paintSegs(); updateLive(); },
      paintExplode: paintExplode,
      renderDegrade: renderDegrade,
      renderMotion: renderMotion,
      showPanel: showPanel,
      redrawSpark: function () { drawSpark(EE.byId[state.selected]); }
    };
  };
})();