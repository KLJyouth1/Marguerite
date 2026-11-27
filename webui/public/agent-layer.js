/* 多智能体桌面可视化层 — 渲染与交互引擎（无构建依赖）
 *
 * 两个窗口共用：
 *   agent-layer.html?role=pointers  全屏合成指针 + 象限边缘光（点击穿透）
 *   agent-dock.html  (?role=dock)   右侧卡片坞（可交互，iOS 玻璃质感）
 *
 * 数据：网关 WS（team.members + session.event.progress）+ REST /api/approvals。
 * 在没有网关的环境（浏览器预览）用 --demo 数据，界面必须标出来，不许冒充真实。
 *
 * 物理边界：Windows 只有一个硬件光标。这里的指针是「逻辑指针」的合成显示；
 * 真实注入仍走 core 的单光标。位置优先取事件里携带的坐标，否则按 id 稳定映射到
 * 屏幕象限（示意位置）——卡片坞页脚如实标注。
 */
(function () {
  'use strict';

  var IS_WINDOW_CALL = typeof window !== 'undefined';
  if (!IS_WINDOW_CALL) return;

  var ROLE = (document.body && document.body.dataset.role) || 'dock';
  var IS_TAURI = !!(window.__TAURI__ && window.__TAURI__.window);
  var params = new URLSearchParams(location.search);
  var FORCE_DEMO = params.get('demo') === '1';

  /** 取壳里已声明的窗口句柄（Tauri v2 的 getByLabel 可能在不同模块上）。 */
  function tauriWindow(label) {
    return new Promise(function (resolve) {
      try {
        var t = window.__TAURI__ || {};
        var mods = [t.webviewWindow || {}, t.window || {}];
        for (var i = 0; i < mods.length; i++) {
          var cls = mods[i].WebviewWindow || mods[i].Window;
          var fn = cls && cls.getByLabel;
          if (typeof fn === 'function') {
            Promise.resolve(fn.call(cls, label)).then(resolve, function () { resolve(null); });
            return;
          }
          if (typeof mods[i].getByLabel === 'function') {
            Promise.resolve(mods[i].getByLabel(label)).then(resolve, function () { resolve(null); });
            return;
          }
        }
        var cur = t.window && t.window.getCurrentWindow ? t.window.getCurrentWindow() : null;
        resolve(cur && label === 'agent-dock' ? cur : null);
      } catch (e) { resolve(null); }
    });
  }

  var LEVELS = {
    lead: { level: 0, color: '#ffffff', tag: 'MAIN', size: 26 },
    expert: { level: 1, color: '#22d3ee', tag: 'EXPERT', size: 20 },
    team: { level: 1, color: '#f472b6', tag: 'TEAM', size: 20 },
    subagent: { level: 2, color: '#fbbf24', tag: 'SUB', size: 16 },
    swarm: { level: 3, color: '#34d399', tag: 'SWARM', size: 13 },
  };

  var STATUS_TEXT = {
    running: '运行中',
    waiting: '等待中',
    blocked: '阻塞',
    failed: '失败',
    done: '已完成',
    idle: '空闲',
  };
  var STATUS_COLOR = {
    running: '#22d3ee',
    waiting: '#fbbf24',
    blocked: '#fb7185',
    failed: '#ef4444',
    done: '#34d399',
    idle: '#71717a',
  };

  var EDGE_KEY = 'marguerite.agentLayer.edge';
  var DOCK_POS_KEY = 'marguerite.agentLayer.dock';
  var CAPSULE_KEY = 'marguerite.agentLayer.capsule';

  /** Tauri 的 setSize/setPosition 使用物理像素，WebView 的 CSS 像素要乘 DPI。 */
  function getScaleFactor(win) {
    try {
      var sf = win && win.scaleFactor ? win.scaleFactor() : 1;
      return Promise.resolve(sf).then(function (value) {
        var n = Number(value);
        return isFinite(n) && n > 0 ? n : 1;
      }).catch(function () { return 1; });
    } catch (e) {
      return Promise.resolve(1);
    }
  }

  function clamp(value, min, max) {
    return Math.max(min, Math.min(value, max));
  }

  /** 不依赖 currentMonitor 的可见区域兜底：CSS 屏幕尺寸 × DPI = 物理屏幕。 */
  function screenBounds(scale) {
    var cssW = window.screen && window.screen.availWidth ? window.screen.availWidth : 1920;
    var cssH = window.screen && window.screen.availHeight ? window.screen.availHeight : 1080;
    return { x: 0, y: 0, width: Math.round(cssW * scale), height: Math.round(cssH * scale) };
  }

  // ─────────────────────────── 小工具 ───────────────────────────

  function el(tag, cls, text) {
    var node = document.createElement(tag);
    if (cls) node.className = cls;
    if (text != null) node.textContent = text;
    return node;
  }
  function clamp(v, a, b) { return Math.max(a, Math.min(b, v)); }
  function prefersReduced() {
    try { return window.matchMedia('(prefers-reduced-motion: reduce)').matches; } catch (e) { return false; }
  }
  function hash(str) {
    var h = 2166136261;
    for (var i = 0; i < str.length; i++) {
      h ^= str.charCodeAt(i);
      h = Math.imul(h, 16777619);
    }
    return Math.abs(h);
  }
  function nowMs() { return Date.now(); }
  function fmtDuration(ms) {
    if (!ms || ms < 0) return '—';
    var s = Math.floor(ms / 1000);
    var m = Math.floor(s / 60);
    var h = Math.floor(m / 60);
    if (h > 0) return h + 'h ' + (m % 60) + 'm';
    if (m > 0) return m + 'm ' + (s % 60) + 's';
    return s + 's';
  }
  function fmtTokens(n) {
    if (typeof n !== 'number' || !isFinite(n)) return '未报告';
    if (n >= 1000) return (n / 1000).toFixed(1) + 'k';
    return String(n);
  }

  // ─────────────────────────── RPC 桥 ───────────────────────────

  var Rpc = {
    ws: null, state: 'idle', reqId: 0, pending: {}, handlers: {}, token: '',
    connect: function () {
      var self = this;
      this.token = readToken();
      var url = (location.protocol === 'https:' ? 'wss://' : 'ws://') + location.host + '/ws';
      if (!location.host) { this.state = 'failed'; return; }
      try { this.ws = new WebSocket(url); } catch (e) { this.state = 'failed'; return; }
      this.state = 'connecting';
      this.ws.onopen = function () { /* 等 connect.challenge */ };
      this.ws.onmessage = function (ev) {
        var frame;
        try { frame = JSON.parse(ev.data); } catch (e) { return; }
        if (frame.type === 'event' && frame.event === 'connect.challenge') {
          self.send({
            type: 'req',
            id: String(++self.reqId),
            method: 'connect',
            params: {
              minProtocol: 3,
              maxProtocol: 3,
              client: { name: 'Marguerite-agent-layer' },
              auth: self.token ? { token: self.token } : {},
            },
          });
          return;
        }
        if (frame.protocol !== undefined && self.state === 'connecting') {
          self.state = 'connected';
          self.emit('_ready', {});
          return;
        }
        if (frame.type === 'res') {
          var p = self.pending[frame.id];
          if (!p) return;
          delete self.pending[frame.id];
          if (frame.ok) p.resolve(frame.payload);
          else p.reject(new Error((frame.error && frame.error.message) || 'RPC 失败'));
          return;
        }
        if (frame.type === 'event' && frame.event) {
          self.emit(frame.event, frame.payload);
        }
      };
      this.ws.onclose = function () {
        self.state = 'closed';
        self.emit('_down', {});
        setTimeout(function () { if (self.state === 'closed') self.connect(); }, 3000);
      };
      this.ws.onerror = function () { /* onclose 统一处理 */ };
      setTimeout(function () {
        if (self.state !== 'connected') { self.state = 'failed'; self.emit('_down', {}); }
      }, 6000);
    },
    send: function (obj) {
      try { this.ws.send(JSON.stringify(obj)); return true; } catch (e) { return false; }
    },
    call: function (method, params) {
      var self = this;
      return new Promise(function (resolve, reject) {
        if (self.state !== 'connected') { reject(new Error('网关未连接')); return; }
        var id = String(++self.reqId);
        self.pending[id] = { resolve: resolve, reject: reject };
        if (!self.send({ type: 'req', id: id, method: method, params: params || {} })) {
          delete self.pending[id];
          reject(new Error('发送失败'));
        }
        setTimeout(function () {
          if (self.pending[id]) { delete self.pending[id]; reject(new Error('RPC 超时')); }
        }, 15000);
      });
    },
    on: function (name, fn) { (this.handlers[name] = this.handlers[name] || []).push(fn); },
    emit: function (name, payload) {
      var list = this.handlers[name] || [];
      for (var i = 0; i < list.length; i++) {
        try { list[i](payload); } catch (e) { /* 单个订阅者失败不影响其它 */ }
      }
    },
  };

  function readToken() {
    try {
      var elData = document.getElementById('Marguerite-data');
      var injected = elData ? elData.getAttribute('data-ws-token') : '';
      return injected || sessionStorage.getItem('marguerite.wsToken') || '';
    } catch (e) { return ''; }
  }

  // ─────────────────────────── 状态仓库 ───────────────────────────

  var Store = {
    agents: {},          // id -> agent
    order: [],
    approvals: {},       // sessionKey -> count
    session: '',
    demo: false,
    connected: false,
    lastEdgeUpdate: 0,
    listeners: [],
    onChange: function (fn) { this.listeners.push(fn); },
    notify: function (reason) {
      for (var i = 0; i < this.listeners.length; i++) {
        try { this.listeners[i](reason); } catch (e) { /* ignore */ }
      }
    },
    upsert: function (row) {
      if (!row || !row.id) return null;
      var id = String(row.id);
      var kind = String(row.kind || 'subagent');
      if (!LEVELS[kind]) kind = 'subagent';
      var meta = LEVELS[kind];
      var prev = this.agents[id];
      var isLead = kind === 'lead';
      var a = {
        id: id,
        label: String(row.label || row.role || id),
        role: String(row.role || ''),
        kind: kind,
        level: meta.level,
        color: meta.color,
        tag: meta.tag,
        size: meta.size,
        status: normalizeStatus(row.status),
        step: typeof row.currentStep === 'string' ? row.currentStep : '',
        toolCalls: typeof row.toolCalls === 'number' ? row.toolCalls : (prev ? prev.toolCalls : 0),
        tokens: typeof row.tokensUsed === 'number' ? row.tokensUsed : (prev ? prev.tokens : null),
        startedAt: prev && prev.startedAt ? prev.startedAt : nowMs(),
        lastActiveAt: nowMs(),
        ptrState: prev ? prev.ptrState : 'idle',
        lastStateAt: prev ? prev.lastStateAt : 0,
        progress: prev ? prev.progress : null,
        // 稳定示意位置：同一 id 永远落在同一象限，且四个象限尽量均摊，
        // 这样边缘光按象限点亮才有东西可看。同一 id 不复位，避免刷新时乱跳。
        home: prev ? prev.home : homeFor(id, isLead, this.countQuadrants()),
        pos: prev ? prev.pos : null,
        burstUntil: prev ? prev.burstUntil : 0,
        burstState: prev ? prev.burstState : '',
        decision: false,
      };
      if (isLead) this.session = this.session || '';
      this.agents[id] = a;
      if (this.order.indexOf(id) < 0) this.order.push(id);
      return a;
    },
    setRunning: function (on) {
      if (this.connected === on) return;
      this.connected = on;
      if (!on) this.notify('disconnected');
      else this.notify('connected');
    },
    list: function () {
      var self = this;
      var arr = this.order.map(function (id) { return self.agents[id]; }).filter(Boolean);
      // 层级优先：L0 永远在卡片坞顶部
      arr.sort(function (a, b) {
        if (a.level !== b.level) return a.level - b.level;
        return a.label.localeCompare(b.label, 'zh-Hans');
      });
      return arr;
    },
    /** 四个象限已占用数量（L0 不计），用于把示意位置均摊到四象限。 */
    countQuadrants: function () {
      var counts = { 0: 0, 1: 0, 2: 0, 3: 0 };
      var self = this;
      Object.keys(this.agents).forEach(function (id) {
        var a = self.agents[id];
        if (a && a.kind !== 'lead' && a.home) counts[a.home.q] = (counts[a.home.q] || 0) + 1;
      });
      return counts;
    },
  };

  function normalizeStatus(raw) {
    var s = String(raw || '').toLowerCase();
    if (s === 'running' || s === 'thinking') return 'running';
    if (s === 'waiting' || s === 'pending' || s === 'paused') return 'waiting';
    if (s === 'blocked') return 'blocked';
    if (s === 'failed' || s === 'error' || s === 'cancelled' || s === 'canceled') return 'failed';
    if (s === 'finished' || s === 'done' || s === 'completed') return 'done';
    if (s === 'idle') return 'idle';
    return s ? 'waiting' : 'idle';
  }

  /** 稳定示意位置：L0 放屏幕中间偏左；其余按 id 落到四象限，并尽量均摊。 */
  function homeFor(id, isLead, counts) {
    var W = window.innerWidth || 1920;
    var H = window.innerHeight || 1080;
    if (isLead) return { x: Math.round(W * 0.46), y: Math.round(H * 0.5), q: 0 };
    var h = hash(id);
    var start = h % 4;
    var best = start;
    var bestCount = Infinity;
    for (var k = 0; k < 4; k++) {
      var q = (start + k) % 4;
      var c = counts ? (counts[q] || 0) : 0;
      if (c < bestCount) { bestCount = c; best = q; }
    }
    var base = [
      { ox: 0.2, oy: 0.2 },
      { ox: 0.66, oy: 0.2 },
      { ox: 0.2, oy: 0.66 },
      { ox: 0.66, oy: 0.66 },
    ][best];
    return {
      x: Math.round(W * (base.ox + ((h >> 3) % 100) / 100 * 0.14)),
      y: Math.round(H * (base.oy + ((h >> 9) % 100) / 100 * 0.14)),
      q: best,
    };
  }

  function quadrantOf(x, y) {
    var W = window.innerWidth || 1;
    var H = window.innerHeight || 1;
    return (y < H / 2 ? 0 : 2) + (x < W / 2 ? 0 : 1);
  }

  // ─────────────────────────── 演示数据（仅在明确 demo 或网关不可达时） ───────────────────────────

  var Demo = {
    started: false,
    timer: null,
    tick: 0,
    start: function () {
      if (this.started) return;
      this.started = true;
      Store.demo = true;
      var rows = [
        { id: 'main', label: '玛格丽特', role: '主智能体', kind: 'lead', status: 'running', currentStep: '汇总 4 个子任务的产出', toolCalls: 37, tokensUsed: 18400 },
        { id: 'expert:design', label: '界面组', role: 'expert · design', kind: 'expert', status: 'running', currentStep: '写入 AgentLayer.css · 玻璃材质', toolCalls: 12, tokensUsed: 5210 },
        { id: 'expert:backend', label: '内核组', role: 'expert · backend', kind: 'expert', status: 'running', currentStep: '运行 cargo test -p marguerite-core', toolCalls: 21, tokensUsed: 9780 },
        { id: 'sub:7', label: '吸附逻辑', role: 'subagent', kind: 'subagent', status: 'running', currentStep: '拖动窗口到右缘', toolCalls: 6, tokensUsed: 1420 },
        { id: 'swarm#1', label: '审批等待', role: 'swarm · 成员 1', kind: 'swarm', status: 'waiting', currentStep: '等待你批准写入 deploy/', toolCalls: 3, tokensUsed: 640 },
        { id: 'swarm#2', label: '构建失败', role: 'swarm · 成员 2', kind: 'swarm', status: 'failed', currentStep: 'E0308：类型不匹配', toolCalls: 9, tokensUsed: 2870 },
        { id: 'swarm#3', label: '已完成', role: 'swarm · 成员 3', kind: 'swarm', status: 'done', currentStep: '产出 interaction-spec.md', toolCalls: 8, tokensUsed: 2130 },
      ];
      for (var i = 0; i < rows.length; i++) Store.upsert(rows[i]);
      Store.approvals['demo-session'] = 1;
      Store.agents['swarm#1'].decision = true;
      Store.notify('demo');
      this.loop();
    },
    loop: function () {
      var self = this;
      if (this.timer) clearInterval(this.timer);
      this.timer = setInterval(function () {
        self.tick++;
        var acts = ['move', 'move', 'click', 'type', 'drag'];
        Store.list().forEach(function (a, idx) {
          if (a.status === 'done' || a.status === 'failed') return;
          a.lastActiveAt = nowMs();
          if (a.status === 'waiting') {
            a.status = 'running';
            Store.approvals = {};
            a.decision = false;
          } else if (self.tick % 9 === idx) {
            a.status = 'waiting';
            Store.approvals['demo-session'] = 1;
            a.decision = true;
          }
          a.step = pickStep(a, self.tick);
          a.toolCalls += 1;
          a.progress = a.progress == null ? 0.12 : Math.min(0.96, a.progress + 0.06);
          setPointerState(a, acts[(self.tick + idx) % acts.length], nowMs());
        });
        Store.notify('demo-tick');
      }, 2200);
    },
  };

  function pickStep(a, tick) {
    var steps = {
      lead: ['汇总子任务产出', '复核分支差异', '生成验收清单'],
      expert: ['写入 AgentLayer.css', '读取 team.members 契约', '运行 cargo test', '对比截图差异'],
      subagent: ['拖动窗口到右缘', '滚动卡片列表', '点击展开详情', '输入会话名'],
      swarm: ['等待审批结果', '校验边缘光节流', '抓取象限活动'],
    };
    var pool = steps[a.kind === 'lead' ? 'lead' : a.kind === 'swarm' ? 'swarm' : a.kind === 'subagent' ? 'subagent' : 'expert'];
    return pool[(tick + a.id.length) % pool.length];
  }

  // ─────────────────────────── 事件 → 指针状态 ───────────────────────────

  var STATE_MIN_GAP = 120;

  function stateFromTool(tool) {
    var t = String(tool || '').toLowerCase();
    if (/drag|move_window|slider|swipe|resize/.test(t)) return 'drag';
    if (/type|write|input|fill|paste|key/.test(t)) return 'type';
    if (/click|tap|invoke|press|screenshot|snapshot/.test(t)) return 'click';
    return 'move';
  }

  function setPointerState(a, state, at) {
    if (!a) return;
    if (state === 'click') {
      a.burstState = 'click';
      a.burstUntil = at + 220;
    }
    if (at - (a.lastStateAt || 0) < STATE_MIN_GAP && a.ptrState === state) return;
    a.ptrState = state;
    a.lastStateAt = at;
    a.lastActiveAt = at;
  }

  function applyProgress(payload) {
    if (!payload || typeof payload !== 'object') return;
    if (payload.kind !== 'orchestration') return;
    var phase = String(payload.phase || '');
    var memberId = String(payload.memberId || '');
    var runId = String(payload.runId || '');
    var key = memberId || (runId ? 'lead:' + runId : '');
    var a = null;
    if (memberId && Store.agents[memberId]) a = Store.agents[memberId];
    if (!a) {
      // lead 的 id 由 team.members 给，可能是 lead:<runId> 或别的；按 kind 找
      var lead = Store.list().filter(function (x) { return x.kind === 'lead'; })[0];
      if (lead && (!memberId || phase.indexOf('run_') === 0)) a = lead;
    }
    if (!a) return;
    var at = nowMs();
    if (phase === 'member_started' || phase === 'run_started') {
      a.status = 'running';
      a.startedAt = at;
    } else if (phase === 'member_thinking') {
      a.status = 'running';
      if (payload.thinking) a.step = String(payload.thinking).slice(0, 90);
      if (a.ptrState !== 'type') setPointerState(a, 'move', at);
    } else if (phase === 'tool_call') {
      a.status = 'running';
      var tool = String(payload.tool || 'tool');
      a.step = tool;
      setPointerState(a, stateFromTool(tool), at);
    } else if (phase === 'tool_result') {
      if (payload.ok === false) a.status = 'failed';
      a.lastActiveAt = at;
    } else if (phase === 'member_completed') {
      a.status = payload.ok === false ? 'failed' : 'done';
      a.progress = 1;
      a.ptrState = 'idle';
      emitStatus(a, payload.ok === false ? '失败' : '已完成');
    } else if (phase === 'run_failed') {
      a.status = 'failed';
      a.step = String(payload.error || a.step || '运行失败').slice(0, 90);
      emitStatus(a, '运行失败');
    } else if (phase === 'run_completed') {
      a.status = payload.ok === false ? 'failed' : 'done';
      emitStatus(a, '编排完成');
    }
    if (typeof payload.x === 'number' && typeof payload.y === 'number') {
      a.pos = { x: payload.x, y: payload.y, real: true };
    }
    Store.notify('progress');
  }

  // ─────────────────────── 鼠标集群轨迹回放（agent.cluster_frame） ───────────────────────
  // 帧由 core 的 `mouse.cluster` RPC 真实生成（只读 dry-run），经总线发布为
  // `agent.cluster_frame`。覆盖层按 fps 把逻辑指针移到真实屏幕坐标的等比位置；
  // 回放结束把临时 agent 标为 done。网关不会注入硬件光标，这里也只是合成显示。
  var ClusterFeed = {
    timers: [],
    play: function (p) {
      if (!p || !p.frames || !p.frames.length) return;
      var self = this;
      this.stop();
      var W = window.innerWidth || 1920;
      var H = window.innerHeight || 1080;
      var b = p.bounds || { x: 0, y: 0, w: W, h: H };
      var sx = b.w ? W / b.w : 1;
      var sy = b.h ? H / b.h : 1;
      var workers = p.workers || [];
      workers.forEach(function (w) {
        var id = 'cluster-' + w.id;
        if (!Store.agents[id]) {
          var a = Store.upsert({ id: id, kind: 'subagent', label: w.owner || String(w.id), status: 'running' });
          // 回放期间必须钉住：team.members 的 5s 轮询会删除非成员 agent。
          if (a) a.keep = true;
        } else {
          Store.agents[id].status = 'running';
          Store.agents[id].keep = true;
        }
      });
      Store.notify('cluster-start');
      var interval = Math.max(30, Math.round(1000 / (p.fps || 12)));
      p.frames.forEach(function (f, idx) {
        self.timers.push(setTimeout(function () {
          var map = {};
          (f.positions || []).forEach(function (pos) {
            map['cluster-' + pos[0]] = {
              x: Math.round((pos[1] - (b.x || 0)) * sx),
              y: Math.round((pos[2] - (b.y || 0)) * sy),
            };
          });
          if (window.AgentLayerSetPositions) window.AgentLayerSetPositions(map);
          if (idx === p.frames.length - 1) {
            workers.forEach(function (w) {
              var a = Store.agents['cluster-' + w.id];
              if (a) { a.status = 'done'; a.keep = false; }
            });
            Store.notify('cluster-done');
          }
        }, idx * interval));
      });
    },
    stop: function () {
      this.timers.forEach(function (t) { clearTimeout(t); });
      this.timers = [];
    },
  };

  // ─────────────────────────── 指针层渲染 ───────────────────────────

  var PtrView = {
    layer: null,
    nodes: {},
    canvas: null,
    ctx: null,
    linkCanvas: null,
    linkCtx: null,
    trails: {},
    lastFrame: 0,
    raf: 0,
    clusterBadges: [],
    init: function () {
      this.layer = document.getElementById('pointer-layer');
      this.canvas = document.getElementById('trail-canvas');
      this.linkCanvas = document.getElementById('link-canvas');
      this.ctx = this.canvas ? this.canvas.getContext('2d') : null;
      this.linkCtx = this.linkCanvas ? this.linkCanvas.getContext('2d') : null;
      this.resize();
      var self = this;
      window.addEventListener('resize', function () { self.resize(); self.invalidateHomes(); });
      // 外部坐标入口：未来由 core 的 mouse_cluster 帧经 IPC 直接写入
      window.AgentLayerSetPositions = function (map) {
        Object.keys(map || {}).forEach(function (id) {
          var a = Store.agents[id];
          if (!a) return;
          var p = map[id];
          if (p && typeof p.x === 'number' && typeof p.y === 'number') {
            a.pos = { x: p.x, y: p.y, real: true };
          }
        });
      };
    },
    invalidateHomes: function () {
      var self = this;
      Store.list().forEach(function (a) { a.home = homeFor(a.id, a.kind === 'lead'); });
    },
    resize: function () {
      var dpr = window.devicePixelRatio || 1;
      [this.canvas, this.linkCanvas].forEach(function (c) {
        if (!c) return;
        c.width = Math.floor(window.innerWidth * dpr);
        c.height = Math.floor(window.innerHeight * dpr);
        c.style.width = window.innerWidth + 'px';
        c.style.height = window.innerHeight + 'px';
        var ctx = c.getContext('2d');
        ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      });
    },
    ensure: function (a) {
      var node = this.nodes[a.id];
      if (node) return node;
      node = el('div', 'ptr');
      node.dataset.id = a.id;
      node.dataset.level = String(a.level);
      node.dataset.state = a.ptrState || 'idle';
      node.style.setProperty('--accent', a.color);
      node.style.setProperty('--accent-40', hexA(a.color, 0.4));
      node.style.setProperty('--size', String(a.size));
      node.style.setProperty('--breath-delay', (a.level * 0.37).toFixed(2) + 's');

      var arrow = el('span', 'ptr__arrow');
      arrow.innerHTML = arrowSvg(a.color, a.level);
      node.appendChild(arrow);

      var ring = el('span', 'ptr__ring');
      node.appendChild(ring);
      var pulse = el('span', 'ptr__pulse');
      node.appendChild(pulse);
      var grip = el('span', 'ptr__grip');
      node.appendChild(grip);
      var caret = el('span', 'ptr__caret');
      node.appendChild(caret);

      var label = el('span', 'ptr__label');
      var dot = el('span', 'dot');
      label.appendChild(dot);
      var b = el('b', null, a.tag + (a.kind === 'lead' ? '' : ':' + shortName(a)));
      label.appendChild(b);
      node.appendChild(label);

      this.layer.appendChild(node);
      this.nodes[a.id] = node;
      return node;
    },
    render: function (ts) {
      var self = this;
      this.raf = requestAnimationFrame(function (t) { self.render(t); });
      if (ts - this.lastFrame < 33 && !document.hidden) return; // 30fps 上限
      this.lastFrame = ts;
      if (document.hidden) return;

      var list = Store.list();
      var live = {};
      var positions = [];
      var W = window.innerWidth;
      var H = window.innerHeight;
      var tSec = ts / 1000;

      list.forEach(function (a) {
        live[a.id] = true;
        var node = self.ensure(a);
        var base = a.pos || a.home;
        // 活动中的指针在 home 附近呼吸式漂移；L0 幅度最小，保持“主控”观感
        var amp = a.level === 0 ? 10 : a.level === 1 ? 34 : 22;
        var phase = hash(a.id) % 628 / 100;
        var active = nowMs() - a.lastActiveAt < 1500;
        var driftX = Math.sin(tSec * 0.55 + phase) * (active ? amp : amp * 0.35);
        var driftY = Math.cos(tSec * 0.43 + phase * 1.7) * (active ? amp * 0.7 : amp * 0.25);
        var x = clamp(base.x + driftX, 12, W - 12);
        var y = clamp(base.y + driftY, 12, H - 12);
        if (a.pos && a.pos.real) { x = a.pos.x; y = a.pos.y; }
        positions.push({ a: a, x: x, y: y });

        // 簇检测（<96px）：主指针不动，其余围绕主指针黄金角展开
        var nearest = null;
        var nearDist = 1e9;
        for (var i = 0; i < positions.length - 1; i++) {
          var p = positions[i];
          var d = Math.hypot(p.x - x, p.y - y);
          if (d < nearDist) { nearDist = d; nearest = p; }
        }
        if (nearest && nearDist < 96 && a.level !== 0) {
          var siblings = positions.filter(function (p) {
            return p.a.id !== a.id && Math.hypot(p.x - x, p.y - y) < 96;
          });
          var idx = siblings.length + 1;
          var ang = idx * 2.399963229728653;
          var rad = 22 + 8 * Math.floor(idx / 6);
          x = clamp(x + Math.cos(ang) * rad, 8, W - 8);
          y = clamp(y + Math.sin(ang) * rad, 8, H - 8);
          node.classList.add('is-clustered');
        } else {
          node.classList.remove('is-clustered');
        }

        if (!node.__lastX || Math.abs(node.__lastX - x) > 0.4 || Math.abs(node.__lastY - y) > 0.4) {
          node.style.transform = 'translate3d(' + x.toFixed(1) + 'px,' + y.toFixed(1) + 'px,0)';
          node.__lastX = x;
          node.__lastY = y;
        }

        var state = a.ptrState;
        if (a.burstState === 'click' && nowMs() < a.burstUntil) {
          state = 'click';
          if (!node.__pulsed) {
            node.classList.remove('is-click');
            void node.offsetWidth; // 重启动画
            node.classList.add('is-click');
            node.__pulsed = true;
            setTimeout(function () { node.classList.remove('is-click'); }, 260);
          }
        } else {
          node.__pulsed = false;
          if (state === 'click') state = 'move';
        }
        var visual = state === 'click' ? 'move' : state;
        if (node.dataset.state !== visual) node.dataset.state = visual;
        if (node.dataset.status !== a.status) node.dataset.status = a.status;

        // 状态点颜色跟状态，不跟层级；形状也跟状态（色盲友好）
        var dot = node.querySelector('.dot');
        if (dot) {
          dot.style.background = STATUS_COLOR[a.status] || a.color;
          dot.style.setProperty('--dot-color', STATUS_COLOR[a.status] || a.color);
          dot.dataset.state = a.status;
        }

        // 尾迹：仅 move/drag
        if (state === 'move' || state === 'drag') {
          var trail = self.trails[a.id] = self.trails[a.id] || [];
          trail.push({ x: x, y: y, at: ts });
          if (trail.length > 12) trail.shift();
        }

        // 标签避让：L0 永远显示；L2/L3 在簇内或密度高时隐藏
        var label = node.querySelector('.ptr__label');
        if (label) {
          var hide = a.level >= 2 && node.classList.contains('is-clustered');
          label.style.opacity = hide ? '0' : '';
        }
      });

      // 清掉已消失的指针
      Object.keys(self.nodes).forEach(function (id) {
        if (!live[id]) {
          var n = self.nodes[id];
          n.style.opacity = '0';
          setTimeout(function () { if (n.parentNode) n.parentNode.removeChild(n); }, 240);
          delete self.nodes[id];
          delete self.trails[id];
        }
      });

      self.drawTrails(ts);
      self.drawLinks(positions);
      self.drawClusterBadges(positions);
    },
    drawTrails: function (ts) {
      if (!this.ctx) return;
      var ctx = this.ctx;
      ctx.clearRect(0, 0, window.innerWidth, window.innerHeight);
      if (prefersReduced()) return;
      var self = this;
      Object.keys(this.trails).forEach(function (id) {
        var a = Store.agents[id];
        if (!a) return;
        var pts = self.trails[id].filter(function (p) { return ts - p.at < 600; });
        self.trails[id] = pts;
        if (pts.length < 2) return;
        ctx.save();
        ctx.strokeStyle = hexA(a.color, 0.26);
        ctx.lineWidth = a.level === 0 ? 2 : 1.2;
        if (a.ptrState === 'drag') ctx.setLineDash([3, 4]);
        ctx.beginPath();
        ctx.moveTo(pts[0].x, pts[0].y);
        for (var i = 1; i < pts.length; i++) ctx.lineTo(pts[i].x, pts[i].y);
        ctx.stroke();
        ctx.restore();
      });
    },
    drawLinks: function (positions) {
      if (!this.linkCtx) return;
      var ctx = this.linkCtx;
      ctx.clearRect(0, 0, window.innerWidth, window.innerHeight);
      if (prefersReduced()) return;
      var lead = positions.filter(function (p) { return p.a.level === 0; })[0];
      if (!lead) return;
      ctx.save();
      ctx.strokeStyle = 'rgba(255,255,255,0.09)';
      ctx.lineWidth = 1;
      positions.forEach(function (p) {
        if (p.a.level === 0) return;
        var d = Math.hypot(p.x - lead.x, p.y - lead.y);
        if (d > 420) return;
        ctx.beginPath();
        ctx.moveTo(lead.x, lead.y);
        ctx.lineTo(p.x, p.y);
        ctx.stroke();
      });
      ctx.restore();
    },
    drawClusterBadges: function (positions) {
      // 簇内非 L0 数量，画在非 L0 成员的质心上方；不足 2 个不画
      var clusters = [];
      positions.forEach(function (p) {
        var found = null;
        for (var i = 0; i < clusters.length; i++) {
          if (Math.hypot(clusters[i].x - p.x, clusters[i].y - p.y) < 96) { found = clusters[i]; break; }
        }
        if (found) found.items.push(p);
        else clusters.push({ x: p.x, y: p.y, items: [p] });
      });
      var wanted = [];
      clusters.forEach(function (c) {
        var rest = c.items.filter(function (p) { return p.a.level !== 0; });
        if (rest.length < 2) return;
        var cx = 0, cy = 0;
        rest.forEach(function (p) { cx += p.x; cy += p.y; });
        wanted.push({ x: cx / rest.length, y: cy / rest.length, n: rest.length });
      });
      while (this.clusterBadges.length < wanted.length) {
        var b = el('div', 'cluster-badge');
        this.layer.appendChild(b);
        this.clusterBadges.push(b);
      }
      this.clusterBadges.forEach(function (b, i) {
        var c = wanted[i];
        if (!c) { b.style.display = 'none'; return; }
        b.style.display = '';
        b.textContent = '+' + c.n;
        b.title = '该区域还有 ' + c.n + ' 个智能体指针（已错位展开）';
        b.style.left = c.x + 'px';
        b.style.top = (c.y - 28) + 'px';
      });
    },
  };

  function shortName(a) {
    var s = a.label || a.id;
    return s.length > 14 ? s.slice(0, 13) + '…' : s;
  }

  function arrowSvg(color, level) {
    var stroke = level === 0 ? 'rgba(0,0,0,0.55)' : 'rgba(0,0,0,0.45)';
    return '<svg viewBox="0 0 24 24" aria-hidden="true">' +
      '<path d="M3 2 L21 11 L12.5 13.4 L9 22 Z" fill="' + color + '" stroke="' + stroke + '" stroke-width="1.2" stroke-linejoin="round"/>' +
      '</svg>';
  }

  function hexA(hex, alpha) {
    var h = hex.replace('#', '');
    if (h.length === 3) h = h[0] + h[0] + h[1] + h[1] + h[2] + h[2];
    var r = parseInt(h.slice(0, 2), 16);
    var g = parseInt(h.slice(2, 4), 16);
    var b = parseInt(h.slice(4, 6), 16);
    return 'rgba(' + r + ',' + g + ',' + b + ',' + alpha + ')';
  }

  // ─────────────────────────── 边缘状态光 ───────────────────────────

  var Edge = {
    root: null,
    corner: null,
    segs: [],
    mode: 'full',
    lastAt: 0,
    channel: null,
    init: function () {
      try { this.mode = localStorage.getItem(EDGE_KEY) || 'full'; } catch (e) { this.mode = 'full'; }
      this.root = document.getElementById('edge-glow');
      this.corner = document.getElementById('corner-glow');
      this.build();
      var self = this;
      Store.onChange(function (reason) {
        if (reason === 'progress' || reason === 'demo-tick' || reason === 'members') self.schedule();
      });
      window.addEventListener('resize', function () { self.build(); });
      // 接收卡片坞的模式切换（两个独立窗口）
      try {
        if (!this.channel) this.channel = new BroadcastChannel('marguerite.agent-layer');
        this.channel.onmessage = function (ev) {
          var msg = ev.data || {};
          if (msg.type === 'edge-mode' && msg.mode) {
            self.mode = msg.mode;
            self.applyMode();
            self.schedule();
          }
        };
      } catch (e) { /* 老 WebView 无 BroadcastChannel：靠 localStorage + 重开生效 */ }
    },
    build: function () {
      if (!this.root) return;
      this.root.innerHTML = '';
      this.segs = [];
      var defs = [];
      // 每边两段：靠起点 27%–48%，靠终点 52%–73%
      ['top', 'bottom', 'left', 'right'].forEach(function (side) {
        [0, 1].forEach(function (half) {
          defs.push({ side: side, half: half });
        });
      });
      var W = window.innerWidth;
      var H = window.innerHeight;
      defs.forEach(function (d) {
        var s = el('div', 'edge');
        s.dataset.side = d.side;
        s.dataset.half = String(d.half);
        if (d.side === 'top' || d.side === 'bottom') {
          s.style.top = d.side === 'top' ? '0' : 'auto';
          s.style.bottom = d.side === 'bottom' ? '0' : 'auto';
          s.style.height = '4px';
          s.style.width = Math.round(W * 0.21) + 'px';
          s.style.left = d.half === 0 ? '27%' : '52%';
        } else {
          s.style.left = d.side === 'left' ? '0' : 'auto';
          s.style.right = d.side === 'right' ? '0' : 'auto';
          s.style.width = '4px';
          s.style.height = Math.round(H * 0.21) + 'px';
          s.style.top = d.half === 0 ? '27%' : '52%';
        }
        s.style.background = 'transparent';
        s.style.opacity = '0';
        this.root.appendChild(s);
        this.segs.push(s);
      }, this);
      this.applyMode();
    },
    applyMode: function () {
      if (this.root) this.root.style.display = this.mode === 'full' ? '' : 'none';
      if (this.corner) this.corner.classList.toggle('is-on', this.mode === 'corner');
    },
    setMode: function (mode) {
      this.mode = mode;
      try { localStorage.setItem(EDGE_KEY, mode); } catch (e) { /* ignore */ }
      this.applyMode();
      this.schedule();
      // 卡片坞与指针层是两个窗口，靠同源 BroadcastChannel 同步
      try {
        if (!Edge.channel) Edge.channel = new BroadcastChannel('marguerite.agent-layer');
        Edge.channel.postMessage({ type: 'edge-mode', mode: mode });
      } catch (e) { /* ignore */ }
    },
    schedule: function () {
      var self = this;
      var at = nowMs();
      if (at - this.lastAt < 400) return; // 全局 ≤ 2.5 Hz（规范要求 ≤4 Hz）
      this.lastAt = at;
      setTimeout(function () { self.render(); }, 0);
    },
    render: function () {
      var W = window.innerWidth;
      var H = window.innerHeight;
      var byQuad = {};
      var best = null;
      var bestPriority = 99;
      Store.list().forEach(function (a) {
        if (a.status === 'idle') return;
        var p = a.pos && a.pos.real ? a.pos : a.home;
        var q = quadrantOf(p.x, p.y);
        var rec = byQuad[q] = byQuad[q] || {};
        var weight = clamp(1 - (nowMs() - a.lastActiveAt) / 5000, 0.12, 1);
        rec[a.id] = { color: STATUS_COLOR[a.status] || a.color, weight: weight, status: a.status, last: a.lastActiveAt };
        var pr = priority(a.status);
        if (pr < bestPriority) { bestPriority = pr; best = a; }
      });
      var self = this;
      this.segs.forEach(function (seg) {
        var side = seg.dataset.side;
        var half = Number(seg.dataset.half || 0);
        // 半边 0 = 屏幕起点侧（左/上），1 = 终点侧
        var qs = {
          top: half === 0 ? [0] : [1],
          bottom: half === 0 ? [2] : [3],
          left: half === 0 ? [0] : [2],
          right: half === 0 ? [1] : [3],
        }[side];
        var owners = [];
        qs.forEach(function (q) {
          var rec = byQuad[q];
          if (!rec) return;
          Object.keys(rec).forEach(function (id) { owners.push(rec[id]); });
        });
        owners.sort(function (a, b) { return b.last - a.last; });
        owners = owners.slice(0, 2);
        if (!owners.length) {
          seg.classList.remove('is-on');
          seg.style.opacity = '0';
          return;
        }
        var top = owners[0];
        var c1 = top.color;
        var c2 = owners[1] ? owners[1].color : top.color;
        var alpha = top.status === 'failed' ? 0.62 : top.status === 'blocked' ? 0.55 : 0.42;
        var grad = 'linear-gradient(' + (side === 'top' || side === 'bottom' ? '90deg' : '180deg') + ',' +
          hexA(c1, alpha) + ' 0%,' + hexA(c1, alpha * 0.8) + ' 52%,' + hexA(c2, alpha * 0.62) + ' 78%,transparent 100%)';
        seg.style.background = grad;
        seg.style.boxShadow = '0 0 16px ' + hexA(c1, 0.32);
        seg.dataset.state = top.status;
        seg.style.setProperty('--edge-dur', top.status === 'waiting' ? '2.4s' : '1.6s');
        seg.style.opacity = '0.95';
        if (!seg.classList.contains('is-on')) seg.classList.add('is-on');
      });

      if (best && this.corner) {
        this.corner.style.setProperty('--corner-color', STATUS_COLOR[best.status] || best.color);
      }
    },
  };

  function priority(status) {
    return { failed: 0, blocked: 1, waiting: 2, running: 3, done: 4, idle: 5 }[status] || 5;
  }

  // ─────────────────────────── 卡片坞 ───────────────────────────

  var Dock = {
    root: null,
    list: null,
    countEl: null,
    foot: null,
    toastEl: null,
    nodes: {},
    expandedOrder: [],
    hoverTimers: {},
    toastTimer: null,
    statusQueue: {},
    capsule: false,
    drag: null,
    lastStatus: {},
    init: function () {
      this.root = document.querySelector('.dock');
      this.list = document.querySelector('.dock__list');
      this.countEl = document.querySelector('.dock__count');
      this.foot = document.querySelector('.dock__foot');
      this.toastEl = document.querySelector('.toast');
      try { this.capsule = localStorage.getItem(CAPSULE_KEY) === '1'; } catch (e) { this.capsule = false; }
      if (this.capsule) this.applyCapsule(true);
      this.bind();
      var self = this;
      Store.onChange(function (reason) { self.onChange(reason); });
      this.render();
      this.bindTauriLive();
    },
    bind: function () {
      var self = this;
      if (!this.list) return;
      // 事件委托：动作按钮
      this.list.addEventListener('click', function (ev) {
        var btn = ev.target.closest('[data-act]');
        if (!btn) return;
        var card = ev.target.closest('.agent');
        if (!card) return;
        var a = Store.agents[card.dataset.id];
        if (!a) return;
        var act = btn.dataset.act;
        if (act === 'pause') self.togglePause(a, btn);
        else if (act === 'takeover') self.takeover(a, btn);
        else if (act === 'terminate') self.openConfirm(a, card);
        else if (act === 'cancel') self.closeConfirm(card);
        else if (act === 'decide') self.decide(a);
        else if (act === 'abort') self.abort(a, btn);
      });
      // 终止：按住 800ms
      this.list.addEventListener('pointerdown', function (ev) {
        var hold = ev.target.closest('.agent__hold');
        if (!hold) return;
        var card = ev.target.closest('.agent');
        if (!card) return;
        var a = Store.agents[card.dataset.id];
        if (!a) return;
        var bar = hold.querySelector('i');
        var started = performance.now();
        var raf = 0;
        var done = false;
        function tick(t) {
          if (done) return;
          var k = clamp((t - started) / 800, 0, 1);
          if (bar) bar.style.width = (k * 100).toFixed(0) + '%';
          if (k >= 1) { done = true; self.abort(a, hold); return; }
          raf = requestAnimationFrame(tick);
        }
        raf = requestAnimationFrame(tick);
        self.drag = { cancel: function () { done = true; cancelAnimationFrame(raf); if (bar) bar.style.width = '0%'; } };
      });
      ['pointerup', 'pointerleave', 'pointercancel'].forEach(function (name) {
        document.addEventListener(name, function () {
          if (self.drag && self.drag.cancel) self.drag.cancel();
          self.drag = null;
        });
      });
      // 悬停三档展开（160ms 展开 / 320ms 收起回滞）
      this.list.addEventListener('pointerenter', function (ev) { /* 用捕获下面的 delegation */ }, true);
      this.list.addEventListener('pointerover', function (ev) {
        var card = ev.target.closest('.agent');
        if (!card) return;
        self.hoverIn(card);
      });
      this.list.addEventListener('pointerout', function (ev) {
        var card = ev.target.closest('.agent');
        if (!card) return;
        if (card.contains(ev.relatedTarget)) return;
        self.hoverOut(card);
      });
      // 键盘：Tab 进入，Enter 逐级展开，Esc 收起，Delete 终止确认
      this.list.addEventListener('keydown', function (ev) {
        var card = ev.target.closest('.agent');
        if (!card) return;
        var a = Store.agents[card.dataset.id];
        if (!a) return;
        if (ev.key === 'Enter') {
          ev.preventDefault();
          self.keyExpand(card);
        } else if (ev.key === 'Escape') {
          ev.preventDefault();
          self.setExpand(card, 0, true);
        } else if (ev.key === 'Delete' || ev.key === 'Backspace') {
          ev.preventDefault();
          self.openConfirm(a, card);
        }
      });
      this.list.addEventListener('focusin', function (ev) {
        var card = ev.target.closest('.agent');
        if (card) self.setExpand(card, Math.max(1, Number(card.dataset.expand || 0)), true);
      });
      this.list.addEventListener('focusout', function (ev) {
        var card = ev.target.closest('.agent');
        if (!card) return;
        if (card.contains(ev.relatedTarget)) return;
        var timerKey = 'focus:' + card.dataset.id;
        clearTimeout(self.hoverTimers[timerKey]);
        self.hoverTimers[timerKey] = setTimeout(function () {
          if (!card.contains(document.activeElement) && !card.matches(':hover')) self.setExpand(card, 0, false);
        }, 320);
      });

      // 顶栏：边缘光三档 / 折叠 / 关闭
      var edgeBtn = document.querySelector('[data-dock="edge"]');
      if (edgeBtn) edgeBtn.addEventListener('click', function () {
        var modes = ['full', 'corner', 'off'];
        var next = modes[(modes.indexOf(Edge.mode) + 1) % modes.length];
        Edge.setMode(next);
        edgeBtn.dataset.active = String(next !== 'off');
        edgeBtn.title = '边缘光：' + (next === 'full' ? '全边' : next === 'corner' ? '只留一角' : '关');
        edgeBtn.setAttribute('aria-label', edgeBtn.title);
      });
      var capBtn = document.querySelector('[data-dock="capsule"]');
      if (capBtn) capBtn.addEventListener('click', function () { self.toggleCapsule(); });
      var closeBtn = document.querySelector('[data-dock="close"]');
      if (closeBtn) closeBtn.addEventListener('click', function () { self.closeLayer(); });
      var exitAll = document.querySelector('[data-dock="exit-all"]');
      if (exitAll) exitAll.addEventListener('click', function () { self.exitWithRunning(); });

      this.bindDrag();
    },
    bindDrag: function () {
      var bar = document.querySelector('.dock__bar');
      if (!bar || !IS_TAURI) return;
      var self = this;
      var start = null;
      var draggedAt = 0;

      // 拖动必须只由 pointer 事件驱动：HTML 上再挂 data-tauri-drag-region 会让
      // WebView2 原生拖动和这里的自定义拖动同时抢鼠标，实测表现为卡住/回弹。
      function begin(ev) {
        if (ev.button !== 0 || ev.isPrimary === false) return;
        if (ev.target.closest('button, a, input, textarea, select')) return;
        ev.preventDefault();
        start = {
          pointerId: ev.pointerId,
          x: ev.screenX,
          y: ev.screenY,
          dx: 0,
          dy: 0,
          moved: false,
          base: null,
          scale: 1,
          raf: 0
        };
        bar.classList.add('is-dragging');
        try { bar.setPointerCapture(ev.pointerId); } catch (e) { /* 某些 WebView 不支持 */ }
        var w = window.__TAURI__.window.getCurrentWindow();
        var scalePromise = w.scaleFactor ? w.scaleFactor() : Promise.resolve(1);
        Promise.all([w.outerPosition(), scalePromise]).then(function (res) {
          if (!start) return;
          // screenX/screenY are CSS pixels; Tauri positions/sizes are physical.
          // Mixing them makes the card jump by the DPI factor on 125%/150% screens.
          start.base = res[0];
          start.scale = res[1] || 1;
          start.dx = start.dx * start.scale;
          start.dy = start.dy * start.scale;
          if (start.moved) apply(start);
        }).catch(function () {
          // Never fall back to (0,0): that teleports the card to the screen corner.
          if (start) {
            start = null;
            bar.classList.remove('is-dragging');
          }
        });
      }

      function apply(state) {
        if (!state || !state.base) return;
        if (state.raf) cancelAnimationFrame(state.raf);
        state.raf = requestAnimationFrame(function () {
          state.raf = 0;
          if (start !== state) return;
          self.moveWindow(state.base.x + state.dx, state.base.y + state.dy);
        });
      }

      function end(ev) {
        if (!start) return;
        if (ev && start.pointerId !== ev.pointerId) return;
        var state = start;
        start = null;
        if (state.raf) cancelAnimationFrame(state.raf);
        bar.classList.remove('is-dragging');
        try { bar.releasePointerCapture(state.pointerId); } catch (e) { /* ignore */ }
        if (!state.moved) return;
        draggedAt = Date.now();
        if (ev && typeof ev.screenX === 'number') {
          state.dx = (ev.screenX - state.x) * state.scale;
          state.dy = (ev.screenY - state.y) * state.scale;
        }
        // Flush the last movement before snapping; rAF may not have run yet.
        if (state.base) {
          self.moveWindow(state.base.x + state.dx, state.base.y + state.dy);
          // 先记住落点：snapToEdge 若取不到 currentMonitor，下次启动也不会跳回默认位置。
          self.persistPosition(state.base.x + state.dx, state.base.y + state.dy);
        }
        window.setTimeout(function () { self.snapToEdge(); }, 24);
      }

      bar.addEventListener('pointerdown', begin);
      bar.addEventListener('pointermove', function (ev) {
        if (!start || start.pointerId !== ev.pointerId) return;
        start.dx = (ev.screenX - start.x) * start.scale;
        start.dy = (ev.screenY - start.y) * start.scale;
        if (!start.moved && Math.hypot(start.dx, start.dy) < 3 * start.scale) return;
        start.moved = true;
        ev.preventDefault();
        apply(start);
      });
      bar.addEventListener('pointerup', end);
      bar.addEventListener('pointercancel', end);
      bar.addEventListener('lostpointercapture', end);

      // 键盘微调：不依赖鼠标，也方便在高 DPI/多屏上把卡片挪回可见区域。
      bar.addEventListener('keydown', function (ev) {
        if (!start && (ev.key === 'Enter' || ev.key === ' ')) {
          ev.preventDefault();
          self.toggleCapsule();
          return;
        }
        var step = ev.shiftKey ? 64 : 16;
        var dx = ev.key === 'ArrowLeft' ? -step : ev.key === 'ArrowRight' ? step : 0;
        var dy = ev.key === 'ArrowUp' ? -step : ev.key === 'ArrowDown' ? step : 0;
        if (!dx && !dy) return;
        ev.preventDefault();
        var w = window.__TAURI__.window.getCurrentWindow();
        w.outerPosition().then(function (p) {
          self.moveWindow(p.x + dx, p.y + dy);
          self.persistPosition(p.x + dx, p.y + dy);
        }).catch(function () {});
      });
      bar.addEventListener('dblclick', function (ev) {
        if (ev.target.closest('button, a, input, textarea, select')) return;
        if (Date.now() - draggedAt < 350) return;
        self.toggleCapsule();
      });
    },
    persistPosition: function (x, y) {
      try { localStorage.setItem(DOCK_POS_KEY, JSON.stringify({ x: Math.round(x), y: Math.round(y) })); } catch (e) {}
    },
    moveWindow: function (x, y) {
      try {
        var w = window.__TAURI__.window.getCurrentWindow();
        if (w.setPosition) w.setPosition({ type: 'Physical', x: Math.round(x), y: Math.round(y) });
      } catch (e) { /* 位置失败不致命 */ }
    },
    snapToEdge: function () {
      try {
        var self = this;
        var w = window.__TAURI__.window.getCurrentWindow();
        if (!w.outerPosition || !w.outerSize) return;
        // currentMonitor 在个别透明/置顶窗口上会返回 null，必须用屏幕尺寸兜底，
        // 否则卡片拖到屏幕边缘或下半屏时会留在屏幕外。
        var monitorPromise = w.currentMonitor
          ? Promise.resolve(w.currentMonitor()).catch(function () { return null; })
          : Promise.resolve(null);
        Promise.all([w.outerPosition(), w.outerSize(), getScaleFactor(w), monitorPromise]).then(function (res) {
          var pos = res[0], size = res[1], scale = res[2], mon = res[3];
          if (!pos || !size) return;
          var bounds = mon && mon.position && mon.size
            ? { x: mon.position.x, y: mon.position.y, width: mon.size.width, height: mon.size.height }
            : screenBounds(scale);
          var margin = Math.round(16 * scale);
          var snapPx = Math.round(24 * scale);
          var left = bounds.x + margin;
          var right = bounds.x + bounds.width - size.width - margin;
          var minTop = bounds.y + margin;
          var maxTop = bounds.y + bounds.height - size.height - margin;
          var targetX = pos.x;
          if (Math.abs(pos.x - left) < snapPx) targetX = left;
          else if (Math.abs(pos.x - right) < snapPx) targetX = right;
          targetX = right >= left ? clamp(targetX, left, right) : left;
          var top = maxTop >= minTop ? clamp(pos.y, minTop, maxTop) : minTop;
          if (targetX !== pos.x || top !== pos.y) {
            w.setPosition({ type: 'Physical', x: Math.round(targetX), y: Math.round(top) });
          }
          self.persistPosition(targetX, top);
        }).catch(function () { /* ignore */ });
      } catch (e) { /* ignore */ }
    },
    hoverIn: function (card) {
      if (card.dataset.hover === '1') return;
      card.dataset.hover = '1';
      card.classList.add('is-pinned');
      var self = this;
      // 160ms 展开到摘要；继续保持 320ms 再展开到详情（链式，不在 pointerover 里重置）
      var step = function () {
        if (card.dataset.hover !== '1') return;
        var level = Number(card.dataset.expand || 0);
        if (level < 2) {
          self.setExpand(card, level + 1, true);
          self.hoverTimers[card.dataset.id] = setTimeout(step, 320);
        }
      };
      clearTimeout(this.hoverTimers[card.dataset.id]);
      this.hoverTimers[card.dataset.id] = setTimeout(step, 160);
    },
    hoverOut: function (card) {
      clearTimeout(this.hoverTimers[card.dataset.id]);
      card.dataset.hover = '0';
      var self = this;
      this.hoverTimers[card.dataset.id] = setTimeout(function () {
        if (card.dataset.hover === '1') return;
        if (card.contains(document.activeElement)) return;
        card.classList.remove('is-pinned');
        self.setExpand(card, 0, false);
      }, 320);
    },
    keyExpand: function (card) {
      var cur = Number(card.dataset.expand || 0);
      this.setExpand(card, cur >= 2 ? 1 : 2, true);
    },
    setExpand: function (card, level, pin) {
      card.dataset.expand = String(level);
      if (pin) card.classList.add('is-pinned');
      var id = card.dataset.id;
      this.expandedOrder = this.expandedOrder.filter(function (x) { return x !== id; });
      if (level > 0) this.expandedOrder.push(id);
      // 同时最多 3 张展开；第 4 张进入时，最早的非 pinned 回到胶囊
      var expanded = Array.prototype.slice.call(this.list.querySelectorAll('.agent[data-expand="2"]'));
      if (expanded.length > 3) {
        for (var i = 0; i < expanded.length - 3; i++) {
          var c = expanded[i];
          if (c === card) continue;
          if (c.matches(':hover') || c.contains(document.activeElement)) continue;
          c.dataset.expand = '1';
        }
      }
    },
    openConfirm: function (a, card) {
      card.dataset.confirm = '1';
      card.dataset.expand = '2';
      var text = card.querySelector('.agent__confirm .side-effects');
      if (text) {
        text.textContent = '已产生副作用：工具 ' + a.toolCalls + ' 次 · 最近动作 ' + (a.step || '未上报') +
          ' · token ' + fmtTokens(a.tokens) + ' · 会话 ' + (Store.session || '未上报');
        if (a.toolCalls === 0) text.textContent = '尚未产生工具副作用 · 会话 ' + (Store.session || '未上报');
      }
    },
    closeConfirm: function (card) {
      card.dataset.confirm = '0';
    },
    onChange: function (reason) {
      this.render();
      if (reason === 'connected') this.foot && this.setFoot('网关已连接');
      if (reason === 'disconnected') this.foot && this.setFoot('网关不可达 · 覆盖层保持运行', true);
    },
    render: function () {
      if (!this.list) return;
      var self = this;
      var agents = Store.list();
      if (this.countEl) this.countEl.textContent = String(agents.length);
      if (!agents.length) {
        if (!this.list.querySelector('.dock__empty')) {
          this.list.innerHTML = '';
          this.nodes = {};
          var empty = el('div', 'dock__empty');
          empty.innerHTML = '<b>还没有智能体在跑</b>启动团队 / 蜂群后，这里会出现每个智能体的卡片；<br>指针与边缘光同步显示。';
          this.list.appendChild(empty);
        }
        return;
      }
      var emptyNode = this.list.querySelector('.dock__empty');
      if (emptyNode) emptyNode.remove();

      agents.forEach(function (a) {
        var card = self.nodes[a.id];
        if (!card) {
          card = self.createCard(a);
          self.nodes[a.id] = card;
          self.list.appendChild(card);
        }
        self.updateCard(card, a);
      });
      Object.keys(this.nodes).forEach(function (id) {
        if (!Store.agents[id]) {
          var c = self.nodes[id];
          if (c && c.parentNode) c.parentNode.removeChild(c);
          delete self.nodes[id];
        }
      });
      this.updateFoot();
    },
    createCard: function (a) {
      var self = this;
      var card = el('article', 'agent');
      card.dataset.id = a.id;
      card.dataset.level = String(a.level);
      card.dataset.expand = '0';
      card.dataset.confirm = '0';
      card.dataset.decision = '0';
      card.tabIndex = 0;
      card.style.setProperty('--accent', a.color);
      card.style.setProperty('--accent-40', hexA(a.color, 0.4));
      card.setAttribute('role', 'listitem');

      var rail = el('span', 'agent__rail');
      card.appendChild(rail);

      var head = el('div', 'agent__head');
      var avatar = el('span', 'agent__avatar', avatarText(a));
      head.appendChild(avatar);
      var ident = el('span', 'agent__ident');
      var name = el('b', null, a.label);
      var role = el('em', null, (a.tag + (a.role ? ' · ' + a.role : '')).toUpperCase());
      ident.appendChild(name);
      ident.appendChild(role);
      head.appendChild(ident);
      var state = el('span', 'agent__state');
      state.dataset.state = a.status;
      state.appendChild(el('i'));
      state.appendChild(el('span', null, STATUS_TEXT[a.status] || a.status));
      head.appendChild(state);
      card.appendChild(head);

      var doing = el('p', 'agent__doing', a.step || '未上报');
      card.appendChild(doing);

      var bar = el('div', 'agent__bar');
      bar.appendChild(el('i'));
      card.appendChild(bar);

      var meta = el('p', 'agent__meta');
      meta.appendChild(el('span', null, '已跑 ' + fmtDuration(nowMs() - a.startedAt)));
      meta.appendChild(el('span', null, '工具 ' + a.toolCalls + ' 次'));
      meta.appendChild(el('span', null, 'token ' + fmtTokens(a.tokens)));
      card.appendChild(meta);

      var decision = el('div', 'agent__decision');
      decision.appendChild(el('span', null, '在等你决策'));
      var decideBtn = el('button', null, '去处理');
      decideBtn.type = 'button';
      decideBtn.dataset.act = 'decide';
      decision.appendChild(decideBtn);
      card.appendChild(decision);

      var actions = el('div', 'agent__actions');
      var pause = el('button', 'agent__btn', '暂停');
      pause.type = 'button'; pause.dataset.act = 'pause';
      var takeover = el('button', 'agent__btn', '接管');
      takeover.type = 'button'; takeover.dataset.act = 'takeover';
      var term = el('button', 'agent__btn agent__btn--danger', '终止');
      term.type = 'button'; term.dataset.act = 'terminate';
      actions.appendChild(pause);
      actions.appendChild(takeover);
      actions.appendChild(term);
      card.appendChild(actions);

      var confirm = el('div', 'agent__confirm');
      var side = el('div', 'side-effects', '');
      confirm.appendChild(side);
      var row = el('div', 'row');
      var hold = el('button', 'agent__hold');
      hold.type = 'button';
      hold.dataset.act = 'abort';
      var fill = el('i');
      var holdText = el('span', null, '按住 800ms 终止（不可撤销）');
      hold.appendChild(fill);
      hold.appendChild(holdText);
      var cancel = el('button', 'agent__btn', '取消');
      cancel.type = 'button'; cancel.dataset.act = 'cancel';
      row.appendChild(hold);
      row.appendChild(cancel);
      confirm.appendChild(row);
      card.appendChild(confirm);

      return card;
    },
    updateCard: function (card, a) {
      card.dataset.level = String(a.level);
      card.setAttribute('aria-label', (STATUS_TEXT[a.status] || a.status) + ' · ' + a.tag + ' · ' + a.label + ' · ' + (a.step || '未上报动作'));
      var state = card.querySelector('.agent__state');
      if (state && state.dataset.state !== a.status) {
        state.dataset.state = a.status;
        state.lastChild.textContent = STATUS_TEXT[a.status] || a.status;
        this.announce(a);
      }
      var doing = card.querySelector('.agent__doing');
      if (doing) {
        var text = a.step || '未上报';
        if (doing.textContent !== text) {
          doing.textContent = text;
          doing.title = text;
        }
      }
      var avatar = card.querySelector('.agent__avatar');
      if (avatar) avatar.textContent = avatarText(a);
      var name = card.querySelector('.agent__ident b');
      if (name && name.textContent !== a.label) name.textContent = a.label;
      var role = card.querySelector('.agent__ident em');
      if (role) role.textContent = (a.tag + (a.role ? ' · ' + a.role : '')).toUpperCase();
      var bar = card.querySelector('.agent__bar');
      var fill = bar && bar.querySelector('i');
      if (bar && fill) {
        if (a.status === 'done') {
          bar.classList.remove('is-indeterminate');
          fill.style.width = '100%';
        } else if (typeof a.progress === 'number' && a.progress > 0) {
          bar.classList.remove('is-indeterminate');
          fill.style.width = Math.round(a.progress * 100) + '%';
        } else if (a.status === 'running') {
          bar.classList.add('is-indeterminate');
          fill.style.width = '38%';
        } else {
          bar.classList.remove('is-indeterminate');
          fill.style.width = '0%';
        }
      }
      var meta = card.querySelector('.agent__meta');
      if (meta) {
        meta.children[0].textContent = '已跑 ' + fmtDuration(nowMs() - a.startedAt);
        meta.children[1].textContent = '工具 ' + a.toolCalls + ' 次';
        meta.children[2].textContent = 'token ' + fmtTokens(a.tokens);
      }
      var decision = card.querySelector('.agent__decision');
      var awaiting = !!(a.decision || Object.keys(Store.approvals || {}).length > 0 && a.status === 'waiting');
      if (decision) {
        card.dataset.decision = awaiting ? '1' : '0';
        if (awaiting) {
          var cnt = Object.keys(Store.approvals || {}).length || 1;
          decision.firstChild.textContent = '在等你决策 · ' + cnt + ' 项审批';
        }
      }
      // 暂停可用性：需要真实 taskId（后端未上报时禁用并给原因）
      var pause = card.querySelector('[data-act="pause"]');
      if (pause) {
        var can = !!(a.taskId || Store.demo);
        pause.disabled = a.status === 'done' || a.status === 'failed' || !can;
        pause.title = can ? (a.paused ? '继续（可撤销）' : '暂停（可撤销）')
          : '该智能体未暴露可暂停句柄（后端未上报 taskId）';
        pause.textContent = a.paused ? '继续' : '暂停';
      }
      var takeover = card.querySelector('[data-act="takeover"]');
      if (takeover) {
        takeover.textContent = a.takenOver ? '归还' : '接管';
        takeover.title = a.takenOver ? '归还控制权给智能体' : '把会话浮到前台，由你接手';
      }
    },
    updateFoot: function () {
      if (!this.foot) return;
      var agents = Store.list();
      var running = agents.filter(function (a) { return a.status === 'running' || a.status === 'waiting'; }).length;
      var bits = [];
      bits.push('<span><b>' + running + '</b> 个在跑 · 共 ' + agents.length + ' 个</span>');
      if (Store.demo) bits.push('<span class="warn">演示数据 · 位置为示意（未接真实坐标）</span>');
      else if (Store.connected) bits.push('<span>数据：team.members · session.event.progress</span>');
      else bits.push('<span class="warn">网关不可达 · 卡片保留最后一次真实读数</span>');
      bits.push('<span>边缘光：全边 / 只留一角 / 关（顶栏切换）</span>');
      this.foot.innerHTML = bits.join('');
    },
    setFoot: function (text) {
      if (!this.foot) return;
      this.foot.insertAdjacentHTML('afterbegin', '<span>' + text + '</span>');
    },
    announce: function (a) {
      var at = nowMs();
      var last = this.statusQueue[a.id] || 0;
      if (at - last < 2000) return;
      this.statusQueue[a.id] = at;
      var live = document.getElementById('dock-live');
      if (live) live.textContent = a.label + '：' + (STATUS_TEXT[a.status] || a.status);
    },
    toast: function (text, undo, ms) {
      if (!this.toastEl) return;
      var self = this;
      this.toastEl.innerHTML = '';
      var span = el('span', null, text);
      this.toastEl.appendChild(span);
      if (undo) {
        var btn = el('button', null, '撤销');
        btn.type = 'button';
        btn.addEventListener('click', function () {
          undo();
          self.toastEl.classList.remove('is-on');
        });
        this.toastEl.appendChild(btn);
      }
      this.toastEl.classList.add('is-on');
      clearTimeout(this.toastTimer);
      this.toastTimer = setTimeout(function () { self.toastEl.classList.remove('is-on'); }, ms || 8000);
    },
    togglePause: function (a, btn) {
      var self = this;
      if (Store.demo) {
        a.paused = !a.paused;
        a.status = a.paused ? 'waiting' : 'running';
        a.step = a.paused ? '已暂停（演示）' : pickStep(a, 1);
        this.render();
        this.toast(a.paused ? '已暂停 · 演示数据' : '已继续 · 演示数据', null, 3000);
        return;
      }
      var taskId = a.taskId;
      if (!taskId) { this.toast('无法暂停：后端未上报 taskId', null, 5000); return; }
      btn.disabled = true;
      var method = a.paused ? 'long_running.resume' : 'long_running.pause';
      Rpc.call(method, { taskId: taskId }).then(function (res) {
        btn.disabled = false;
        if (!res || res.ok !== true) { self.toast('暂停失败：' + ((res && res.error) || '后端拒绝'), null, 6000); return; }
        var was = a.paused;
        a.paused = !was;
        a.status = a.paused ? 'waiting' : 'running';
        self.render();
        self.toast(a.paused ? ('已暂停 · ' + a.label) : ('已继续 · ' + a.label), a.paused ? function () {
          Rpc.call('long_running.resume', { taskId: taskId }).catch(function () {});
          a.paused = false; a.status = 'running'; self.render();
        } : null, 8000);
      }).catch(function (err) {
        btn.disabled = false;
        self.toast('暂停失败：' + err.message, null, 6000);
      });
    },
    takeover: function (a, btn) {
      var self = this;
      if (a.takenOver) {
        a.takenOver = false;
        this.render();
        this.toast('已归还控制权 · ' + a.label, null, 3000);
        return;
      }
      a.takenOver = true;
      this.render();
      var session = a.session || Store.session;
      if (Store.demo) { this.toast('已接管（演示）· ' + a.label, null, 3000); return; }
      var ops = [];
      if (a.taskId) ops.push(Rpc.call('long_running.pause', { taskId: a.taskId }).catch(function () {}));
      ops.push(Rpc.call('taskBall.focusConversation', session ? { session: session } : {}));
      Promise.all(ops).then(function () {
        self.toast('已接管 · 会话已浮到前台。你可以直接输入。', function () {
          a.takenOver = false; self.render();
        }, 8000);
      }).catch(function (err) {
        a.takenOver = false; self.render();
        self.toast('接管失败：' + err.message, null, 6000);
      });
    },
    decide: function (a) {
      var session = a.session || Store.session;
      if (Store.demo) { this.toast('演示：审批面板在主窗口', null, 3000); return; }
      Rpc.call('taskBall.focusConversation', session ? { session: session } : {})
        .then(this.toast.bind(this, '已把待决策会话浮到前台', null, 5000))
        .catch(function (err) { this.toast('打开失败：' + err.message, null, 6000); }.bind(this));
    },
    abort: function (a, btn) {
      var self = this;
      var card = this.nodes[a.id];
      if (btn) btn.disabled = true;
      if (Store.demo) {
        a.status = 'failed';
        a.step = '已终止（演示）';
        if (card) card.dataset.confirm = '0';
        this.render();
        this.toast('已终止（演示）· ' + a.label, null, 3000);
        return;
      }
      var session = a.session || Store.session;
      if (!session) { this.toast('终止失败：会话未上报', null, 6000); return; }
      Rpc.call('sessions.abort', { session: session }).then(function (res) {
        if (!res || res.ok !== true) {
          self.toast('终止失败：' + ((res && res.error) || '后端拒绝') + ' · 卡片保留', null, 8000);
          return;
        }
        a.status = 'failed';
        a.step = '已终止 · 审计已写入';
        if (card) card.dataset.confirm = '0';
        self.render();
        self.toast('已终止 · ' + a.label + '（不可撤销）', null, 6000);
      }).catch(function (err) {
        self.toast('终止失败：' + err.message + ' · 卡片保留', null, 8000);
      });
    },
    bindTauriLive: function () {
      if (!IS_TAURI) return;
      var self = this;
      var win = window.__TAURI__.window.getCurrentWindow();
      var saved = null;
      try { saved = JSON.parse(localStorage.getItem(DOCK_POS_KEY) || 'null'); } catch (e) { /* ignore */ }
      getScaleFactor(win).then(function (scale) {
        var collapsed = !!self.capsule;
        var logicalW = collapsed ? 120 : 360;
        var logicalH = collapsed ? 56 : Math.min(760, Math.round((window.screen.availHeight || 900) * 0.78));
        var width = Math.round(logicalW * scale);
        var height = Math.round(logicalH * scale);
        var bounds = screenBounds(scale);
        var margin = Math.round(16 * scale);
        if (win.setSize) win.setSize({ type: 'Physical', width: width, height: height });
        if (!win.setPosition) return;
        var x = saved && typeof saved.x === 'number'
          ? saved.x
          : Math.max(margin, bounds.width - width - margin);
        var y = saved && typeof saved.y === 'number' ? saved.y : Math.round(80 * scale);
        x = clamp(x, margin, Math.max(margin, bounds.width - width - margin));
        y = clamp(y, margin, Math.max(margin, bounds.height - height - margin));
        win.setPosition({ type: 'Physical', x: Math.round(x), y: Math.round(y) });
        self.persistPosition(x, y);
      }).catch(function () { /* 初始化失败不致命 */ });
    },
    toggleCapsule: function () {
      this.applyCapsule(!this.capsule);
      try { localStorage.setItem(CAPSULE_KEY, this.capsule ? '1' : '0'); } catch (e) {}
    },
    applyCapsule: function (on) {
      this.capsule = on;
      document.body.classList.toggle('is-capsule', on);
      if (IS_TAURI) {
        try {
          var w = window.__TAURI__.window.getCurrentWindow();
          getScaleFactor(w).then(function (scale) {
            var logicalH = on ? 56 : Math.min(760, Math.round((window.screen.availHeight || 900) * 0.78));
            if (w.setSize) {
              w.setSize({
                type: 'Physical',
                width: Math.round((on ? 120 : 360) * scale),
                height: Math.round(logicalH * scale),
              });
            }
          }).catch(function () { /* ignore */ });
        } catch (e) { /* ignore */ }
      }
    },
    closeLayer: function () {
      if (IS_TAURI) {
        try {
          tauriWindow('agent-layer').then(function (w) { if (w && w.hide) w.hide(); });
          tauriWindow('agent-dock').then(function (w) { if (w && w.hide) w.hide(); });
        } catch (e) { /* ignore */ }
      } else {
        document.body.style.display = 'none';
      }
    },
    exitWithRunning: function () {
      var agents = Store.list().filter(function (a) { return a.status === 'running' || a.status === 'waiting'; });
      if (!agents.length) { this.closeLayer(); return; }
      var ok = window.confirm('还有 ' + agents.length + ' 个智能体在运行。\n\n确定 = 仅关闭可视化层（任务继续在后台跑，可从托盘/设置重开）\n取消 = 返回');
      if (ok) this.closeLayer();
    },
  };

  function avatarText(a) {
    if (a.kind === 'lead') return 'M';
    if (a.kind === 'swarm') return '#' + (a.id.split('#')[1] || '?');
    var s = a.label || a.id;
    return s.slice(0, 1).toUpperCase();
  }

  // ─────────────────────── 托盘 / 热键动作（由 Rust 广播） ───────────────────────

  function bindTrayEvents() {
    if (!IS_TAURI) return;
    var api = window.__TAURI__.event;
    if (!api || typeof api.listen !== 'function') return;
    var listen = api.listen;
    listen('agent-layer://tray', function (ev) {
      var action = (ev.payload && ev.payload.action) || '';
      if (action === 'pause-all') pauseAllFromTray();
      else if (action === 'stop-all') stopAllFromTray();
    }).catch(function () { /* 事件系统不可用：托盘动作退化为无操作，Rust 侧会显示卡片坞 */ });
    listen('agent-layer://hotkey-error', function (ev) {
      var payload = ev.payload || {};
      Dock.toast(
        '热键冲突：' + (payload.spec || '') + ' 注册失败（' + (payload.error || '未知') + '）。可在托盘「可视化层热键」换一个。',
        null,
        15000
      );
    }).catch(function () {});
    listen('agent-layer://hotkey-changed', function (ev) {
      var payload = ev.payload || {};
      Dock.toast('可视化层热键已切换为 ' + (payload.spec || ''), null, 6000);
    }).catch(function () {});
  }

  function pauseAllFromTray() {
    if (Store.demo) { Dock.toast('演示模式：已暂停全部（演示数据）', null, 3000); return; }
    var targets = Store.list().filter(function (a) { return a.taskId && a.status === 'running'; });
    if (!targets.length) {
      Dock.toast('没有可暂停的智能体：后端未上报 taskId（普通聊天会话不支持暂停）', null, 8000);
      return;
    }
    Promise.all(targets.map(function (a) {
      return Rpc.call('long_running.pause', { taskId: a.taskId })
        .then(function (r) { return !!(r && r.ok); })
        .catch(function () { return false; });
    })).then(function (results) {
      var ok = results.filter(Boolean).length;
      Dock.toast('已暂停 ' + ok + ' / ' + results.length + ' 个智能体' +
        (ok < results.length ? '（失败项保留原状态，详情见日志）' : ''), null, 8000);
    });
  }

  function stopAllFromTray() {
    var agents = Store.list().filter(function (a) { return a.status === 'running' || a.status === 'waiting'; });
    if (Store.demo) { Dock.toast('演示模式：终止全部会先确认再逐个 abort（演示不真杀）', null, 4000); }
    if (!agents.length) { Dock.toast('当前没有在跑的智能体', null, 5000); return; }
    var sessions = [];
    agents.forEach(function (a) {
      var s = a.session || Store.session;
      if (s && sessions.indexOf(s) < 0) sessions.push(s);
    });
    if (!sessions.length) { Dock.toast('无法终止：会话未上报（后端未提供 session）', null, 6000); return; }
    var ok = window.confirm(
      '将终止 ' + agents.length + ' 个智能体（' + sessions.length + ' 个会话）。\n\n' +
      '已产生的工具副作用不会回滚，且不可撤销。\n确定终止？'
    );
    if (!ok) return;
    if (Store.demo) { Dock.toast('演示模式：未真正调用 sessions.abort', null, 4000); return; }
    Promise.all(sessions.map(function (s) {
      return Rpc.call('sessions.abort', { session: s })
        .then(function (r) { return !!(r && r.ok); })
        .catch(function () { return false; });
    })).then(function (results) {
      var n = results.filter(Boolean).length;
      Dock.toast('已终止 ' + n + ' / ' + results.length + ' 个会话' +
        (n < results.length ? '（失败的会话保留在卡片坞）' : ''), null, 10000);
    });
  }

  // ─────────────────────────── 数据接入 ───────────────────────────

  var pollTimer = null;
  var approvalTimer = null;
  var membersOk = false;

  function startData() {
    Rpc.on('_ready', function () {
      Store.setRunning(true);
      Store.notify('connected');
      refreshMembers();
      refreshApprovals();
      if (pollTimer) clearInterval(pollTimer);
      pollTimer = setInterval(refreshMembers, 5000);
      if (approvalTimer) clearInterval(approvalTimer);
      approvalTimer = setInterval(refreshApprovals, 4000);
    });
    Rpc.on('_down', function () {
      Store.setRunning(false);
      if (!membersOk && !IS_TAURI && !FORCE_DEMO) Demo.start(); // 浏览器预览：没有网关就走演示
      if (FORCE_DEMO) Demo.start();
    });
    Rpc.on('session.event.progress', applyProgress);
    Rpc.on('agent.cluster_frame', function (payload) { ClusterFeed.play(payload); });
    Rpc.on('agent.started', function () { setTimeout(refreshMembers, 300); });
    Rpc.on('agent.stopped', function () { setTimeout(refreshMembers, 300); });
    Rpc.on('sessions.changed', function () { setTimeout(refreshMembers, 400); });
    Rpc.on('exec.approval.requested', refreshApprovals);
    Rpc.on('exec.approval.resolved', refreshApprovals);
    Rpc.on('plugin.approval.requested', refreshApprovals);
    Rpc.on('plugin.approval.resolved', refreshApprovals);
    Rpc.connect();
    if (FORCE_DEMO) setTimeout(function () { if (!Store.connected) Demo.start(); }, 500);
  }

  function refreshMembers() {
    if (Rpc.state !== 'connected') return;
    Rpc.call('team.members', {}).then(function (res) {
      if (!res || res.ok !== true) {
        membersOk = false;
        return;
      }
      membersOk = true;
      if (Store.demo) { Store.demo = false; if (Demo.timer) clearInterval(Demo.timer); }
      Store.session = String(res.session || '');
      var members = Array.isArray(res.members) ? res.members : [];
      var seen = {};
      members.forEach(function (row) {
        if (!row || !row.id) return;
        seen[row.id] = true;
        var a = Store.upsert(row);
        if (a && a.kind === 'lead' && !a.session) a.session = Store.session;
      });
      Object.keys(Store.agents).forEach(function (id) {
        if (!seen[id] && !Store.agents[id].keep) delete Store.agents[id];
      });
      Store.order = Store.order.filter(function (id) { return !!Store.agents[id]; });
      Store.notify('members');
    }).catch(function () { membersOk = false; });
  }

  function refreshApprovals() {
    if (Rpc.state !== 'connected' && !location.host) return;
    var headers = Rpc.token ? { Authorization: 'Bearer ' + Rpc.token } : {};
    fetch('/api/approvals', { headers: headers, cache: 'no-store' }).then(function (r) {
      if (!r.ok) return null;
      return r.json();
    }).then(function (data) {
      if (!data) return;
      var pending = Array.isArray(data.pending) ? data.pending : [];
      var map = {};
      pending.forEach(function (item) {
        var key = item && (item.sessionKey || item.session);
        if (!key) return;
        map[key] = (map[key] || 0) + 1;
      });
      Store.approvals = map;
      var total = Object.keys(map).length;
      Store.list().forEach(function (a) {
        a.decision = !!(a.session && map[a.session]) || (total > 0 && a.status === 'waiting');
      });
      Store.notify('approvals');
    }).catch(function () { /* 保持上一次真实读数 */ });
  }

  // ─────────────────────────── 启动 ───────────────────────────

  function boot() {
    if (!IS_TAURI) document.body.classList.add('is-browser');
    // 浏览器预览默认展示演示数据（没有网关时）
    var hint = document.getElementById('layer-hint');

    if (ROLE === 'pointers') {
      PtrView.init();
      Edge.init();
      PtrView.render(performance.now());
      if (hint) hint.innerHTML = '合成指针层 · <b>每个指针 = 一个智能体</b>（Windows 只有一个硬件光标）';
      if (IS_TAURI) {
        try {
          var w = window.__TAURI__.window.getCurrentWindow();
          if (w.setIgnoreCursorEvents) w.setIgnoreCursorEvents(true);
          if (w.setAlwaysOnTop) w.setAlwaysOnTop(true);
          // 覆盖整块主屏（多显示器并集需要壳层，见规范 §11）
          if (w.setPosition) w.setPosition({ type: 'Physical', x: 0, y: 0 });
          if (w.setSize) w.setSize({ type: 'Physical', width: window.screen.width, height: window.screen.height });
        } catch (e) { /* ignore */ }
      }
    } else {
      Dock.init();
      Edge.mode = Edge.mode || 'full';
      bindTrayEvents();
    }

    Store.onChange(function (reason) {
      if (ROLE === 'pointers' && (reason === 'progress' || reason === 'members' || reason === 'demo-tick')) {
        // 指针层不需要全量重绘，rAF 已在跑
      }
    });

    startData();
    setTimeout(function () {
      if (!Store.list().length && (FORCE_DEMO || !IS_TAURI)) Demo.start();
    }, 2500);
    // 30s 后隐藏左下提示，避免长期占用视觉
    setTimeout(function () { if (hint) hint.style.opacity = '0'; }, 8000);
  }

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', boot);
  } else {
    boot();
  }
})();
