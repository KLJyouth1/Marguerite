/* TURBO-9000E 数据层：零件树 / 参数 / 折线序列
   全部为程序化定义的几何基元与"演示值"，不含任何真实机型图纸或测量数据。 */
(function () {
  'use strict';
  var EE = (window.EE = window.EE || {});

  EE.MODULES = [
    { id: 'inlet',  name: '进气道',      code: 'A-01' },
    { id: 'fan',    name: '风扇单元',    code: 'A-02' },
    { id: 'lpc',    name: '低压压气机',  code: 'A-03' },
    { id: 'hpc',    name: '高压压气机',  code: 'A-04' },
    { id: 'comb',   name: '燃烧室',      code: 'A-05' },
    { id: 'hpt',    name: '高压涡轮',    code: 'A-06' },
    { id: 'lpt',    name: '低压涡轮',    code: 'A-07' },
    { id: 'exh',    name: '尾喷 / 加力', code: 'A-08' },
    { id: 'acc',    name: '附件与轴系',  code: 'A-09' }
  ];

  function hash(s) {
    var h = 2166136261;
    for (var i = 0; i < s.length; i++) { h ^= s.charCodeAt(i); h = Math.imul(h, 16777619); }
    return h >>> 0;
  }
  function rng(seed) {
    var s = seed >>> 0 || 1;
    return function () { s = (Math.imul(s, 1664525) + 1013904223) >>> 0; return s / 4294967296; };
  }

  var parts = [];
  var push = function (o) { parts.push(o); return o; };

  /* ---------- 进气道 ---------- */
  push({ id: 'inlet-cone', mod: 'inlet', name: '整流锥', code: 'NAI-C1', qty: 1, color: '#8fd0e0',
    lab: '整流锥',
    geo: [{ k: 'tube', x0: -1.03, x1: -0.90, r0: 0.035, r1: 0.255, seg: 16 }],
    kv: { temp: [70, 120], press: [96, 104], mat: '复合材料蒙皮', life: '9 000 h' },
    desc: '位于进气道中心的前锥体，用于把来流平顺引导至风扇根部，并抑制大攻角下的分离。' });

  push({ id: 'inlet-lip', mod: 'inlet', name: '进气道唇口环', code: 'NAI-R1', qty: 1, color: '#7aa8bd',
    lab: '进气道',
    geo: [{ k: 'tube', x0: -1.05, x1: -0.94, r0: 0.60, r1: 0.63, seg: 20, arc: [0, 6.2832], shell: 1 }],
    kv: { temp: [65, 115], press: [95, 102], mat: '铝合金 2219', life: '12 000 h' },
    desc: '进气道前缘环，控制唇口绕流；防冰腔在演示中省略。' });

  /* ---------- 风扇 ---------- */
  push({ id: 'fan-rotor', mod: 'fan', name: '风扇转子叶片', code: 'FAN-R1', qty: 22, color: '#5fe4ff',
    lab: '风扇',
    geo: [{ k: 'blade', x: -0.90, rh: 0.255, rt: 0.60, n: 22, sweep: 0.055 }, { k: 'disc', x: -0.90, r: 0.255, seg: 20 }],
    rotor: true,
    kv: { temp: [90, 160], press: [100, 128], mat: '钛合金 TC4', life: '8 000 h' },
    desc: '大涵道比风扇的核心做功部件：22 片宽弦后掠叶片，沿轴向把来流分为内涵与涵道两股。' });

  push({ id: 'fan-hub', mod: 'fan', name: '风扇轮盘', code: 'FAN-D1', qty: 1, color: '#3fa8c4',
    lab: '',
    geo: [{ k: 'tube', x0: -0.95, x1: -0.85, r0: 0.24, r1: 0.25, seg: 18 }],
    rotor: true,
    kv: { temp: [95, 165], press: [100, 126], mat: '粉末冶金盘件', life: '8 000 h' },
    desc: '承力盘，叶片榫头插入盘缘榫槽；演示中仅表现为同心环体。' });

  push({ id: 'fan-ogv', mod: 'fan', name: '风扇出口导叶片', code: 'FAN-S1', qty: 26, color: '#49b6d8',
    lab: '导叶',
    geo: [{ k: 'blade', x: -0.78, rh: 0.30, rt: 0.58, n: 26, sweep: -0.03 }],
    kv: { temp: [110, 180], press: [112, 132], mat: '铝锂合金', life: '10 000 h' },
    desc: '静子导叶，把风扇出口的旋流转为轴向来流，同时兼作承力支板。' });

  push({ id: 'fan-case', mod: 'fan', name: '风扇包容机匣', code: 'FAN-C1', qty: 1, color: '#5b8aa5',
    lab: '',
    geo: [{ k: 'tube', x0: -0.98, x1: -0.72, r0: 0.645, r1: 0.645, seg: 22, shell: 1 }],
    kv: { temp: [80, 150], press: [98, 120], mat: '编织 Kevlar 包容层', life: '—' },
    desc: '包容环，用于在叶片脱落时吸收冲击能量；外观为半透明 X 光式线框。' });

  /* ---------- 低压压气机 ---------- */
  push({ id: 'lpc-drum', mod: 'lpc', name: '低压压气机鼓筒', code: 'LPC-D1', qty: 1, color: '#3f8fb0',
    lab: '',
    geo: [{ k: 'tube', x0: -0.70, x1: -0.32, r0: 0.315, r1: 0.30, seg: 20 }],
    rotor: true,
    kv: { temp: [120, 260], press: [130, 260], mat: '钛合金 TC11', life: '10 000 h' },
    desc: '低压转子鼓筒，把 4 级动叶连成整体，前接风扇、后接低压涡轮轴。' });

  [0, 1, 2, 3].forEach(function (i) {
    var x = -0.66 + i * 0.10;
    var rt = 0.455 - i * 0.02;
    push({ id: 'lpc-s' + (i + 1), mod: 'lpc', name: '低压压气机 ' + (i + 1) + ' 级', code: 'LPC-S' + (i + 1),
      qty: 20 + i * 2, color: i % 2 ? '#4fc0e0' : '#5fd0f0', lab: i === 1 ? '低压压气机' : '',
      geo: [{ k: 'blade', x: x, rh: 0.315, rt: rt, n: 20 + i * 2, sweep: 0.018 }],
      rotor: true,
      kv: { temp: [130 + i * 35, 210 + i * 40], press: [140 + i * 35, 210 + i * 40], mat: '钛合金 TC4', life: '10 000 h' },
      desc: '第 ' + (i + 1) + ' 级动叶；通道高度沿轴向逐级收窄，气流经每级升压后温度同步上升。' });
  });

  push({ id: 'lpc-case', mod: 'lpc', name: '低压压气机机匣', code: 'LPC-C1', qty: 1, color: '#527f96',
    lab: '',
    geo: [{ k: 'tube', x0: -0.72, x1: -0.31, r0: 0.50, r1: 0.475, seg: 22, shell: 1 }],
    kv: { temp: [140, 280], press: [135, 250], mat: '钛合金铸件', life: '—' },
    desc: '承压机匣，内含可调静子与引气口；演示中显示为半透明外壳。' });

  /* ---------- 高压压气机 ---------- */
  push({ id: 'hpc-drum', mod: 'hpc', name: '高压压气机鼓筒', code: 'HPC-D1', qty: 1, color: '#3f8fb0',
    lab: '',
    geo: [{ k: 'tube', x0: -0.30, x1: 0.02, r0: 0.275, r1: 0.265, seg: 20 }],
    rotor: true,
    kv: { temp: [280, 480], press: [260, 1450], mat: '镍基合金 IN718', life: '9 000 h' },
    desc: '高压转子鼓筒，与高压涡轮同轴；演示值中总增压比在 5 级内累计到约 1 450 kPa。' });

  [0, 1, 2, 3, 4].forEach(function (i) {
    var x = -0.27 + i * 0.06;
    var rt = 0.405 - i * 0.018;
    push({ id: 'hpc-s' + (i + 1), mod: 'hpc', name: '高压压气机 ' + (i + 1) + ' 级', code: 'HPC-S' + (i + 1),
      qty: 22 + i * 2, color: i % 2 ? '#58cdf2' : '#6ee0ff', lab: i === 2 ? '高压压气机' : '',
      geo: [{ k: 'blade', x: x, rh: 0.275, rt: rt, n: 22 + i * 2, sweep: 0.014 }],
      rotor: true,
      kv: { temp: [290 + i * 45, 380 + i * 50], press: [300 + i * 230, 600 + i * 220], mat: '钛合金 / 镍基', life: '9 000 h' },
      desc: '第 ' + (i + 1) + ' 级高压动叶，级间距更密、叶片更短，单级压比高于低压级。' });
  });

  push({ id: 'hpc-case', mod: 'hpc', name: '高压压气机机匣', code: 'HPC-C1', qty: 1, color: '#527f96',
    lab: '',
    geo: [{ k: 'tube', x0: -0.32, x1: 0.04, r0: 0.435, r1: 0.42, seg: 22, shell: 1 }],
    kv: { temp: [300, 520], press: [280, 1400], mat: '镍基合金', life: '—' },
    desc: '高压机匣同时是主承力路径，外侧布置引气管与可调静子作动环。' });

  /* ---------- 燃烧室 ---------- */
  push({ id: 'comb-case', mod: 'comb', name: '燃烧室外机匣', code: 'CMB-C1', qty: 1, color: '#a8794a',
    lab: '',
    geo: [{ k: 'tube', x0: 0.04, x1: 0.30, r0: 0.50, r1: 0.47, seg: 22, shell: 1 }],
    kv: { temp: [480, 900], press: [1400, 1380], mat: '镍基合金 GH4169', life: '—' },
    desc: '承压外壳，与火焰筒之间构成二次冷却通道。' });

  push({ id: 'comb-liner', mod: 'comb', name: '火焰筒', code: 'CMB-L1', qty: 1, color: '#ffb648',
    lab: '燃烧室', hot: true,
    geo: [{ k: 'tube', x0: 0.075, x1: 0.265, r0: 0.345, r1: 0.33, seg: 22, shell: 1 },
          { k: 'ring', x: 0.075, r: 0.345 }, { k: 'ring', x: 0.265, r: 0.33 }],
    kv: { temp: [520, 1650], press: [1380, 1350], mat: '陶瓷基复材衬里', life: '6 000 h' },
    desc: '环形火焰筒，燃油与高压空气在此混合燃烧，出口燃气温度是整机最热点。' });

  push({ id: 'comb-noz', mod: 'comb', name: '燃油喷嘴环', code: 'CMB-N1', qty: 16, color: '#ffd08a',
    lab: '',
    geo: [{ k: 'nozring', x: 0.06, r: 0.40, n: 16 }],
    kv: { temp: [480, 700], press: [1400, 1360], mat: '不锈钢 321', life: '5 000 h' },
    desc: '16 只离心式喷嘴沿周向均布，把燃油雾化后送入火焰筒头部。' });

  /* ---------- 高压涡轮 ---------- */
  push({ id: 'hpt-vane', mod: 'hpt', name: '高压涡轮导向器', code: 'HPT-V1', qty: 26, color: '#ff9a5c',
    lab: '',
    geo: [{ k: 'blade', x: 0.315, rh: 0.285, rt: 0.465, n: 26, sweep: -0.016 }],
    kv: { temp: [900, 1600], press: [1350, 620], mat: '单晶叶片 + 热障涂层', life: '5 000 h' },
    desc: '导向叶片把燃气加速并转向，是整机热负荷最高的静止件。' });

  push({ id: 'hpt-rotor', mod: 'hpt', name: '高压涡轮转子', code: 'HPT-R1', qty: 28, color: '#ff8a4d',
    lab: '高压涡轮', hot: true,
    geo: [{ k: 'blade', x: 0.375, rh: 0.285, rt: 0.465, n: 28, sweep: 0.016 }, { k: 'tube', x0: 0.35, x1: 0.40, r0: 0.28, r1: 0.28, seg: 18 }],
    rotor: true,
    kv: { temp: [880, 1520], press: [620, 300], mat: '单晶镍基 + 气膜冷却', life: '5 000 h' },
    desc: '直接从燃气中提取轴功驱动高压压气机；叶尖带冠以减少泄漏。' });

  push({ id: 'hpt-case', mod: 'hpt', name: '高压涡轮机匣', code: 'HPT-C1', qty: 1, color: '#8f6a4a',
    lab: '',
    geo: [{ k: 'tube', x0: 0.28, x1: 0.44, r0: 0.505, r1: 0.50, seg: 22, shell: 1 }],
    kv: { temp: [700, 1200], press: [640, 320], mat: '镍基合金', life: '—' },
    desc: '带主动间隙控制的涡轮机匣，冷却气从外侧环形通道引入。' });

  /* ---------- 低压涡轮 ---------- */
  [0, 1, 2].forEach(function (i) {
    var x = 0.50 + i * 0.10;
    push({ id: 'lpt-r' + (i + 1), mod: 'lpt', name: '低压涡轮 ' + (i + 1) + ' 级', code: 'LPT-R' + (i + 1),
      qty: 24 + i * 2, color: i % 2 ? '#ffb066' : '#ff9f57', lab: i === 1 ? '低压涡轮' : '', hot: true,
      geo: [{ k: 'blade', x: x, rh: 0.265, rt: 0.46 + i * 0.02, n: 24 + i * 2, sweep: 0.02 }],
      rotor: true,
      kv: { temp: [620 - i * 40, 950 - i * 60], press: [300 - i * 30, 180 - i * 20], mat: '镍基合金', life: '7 000 h' },
      desc: '第 ' + (i + 1) + ' 级低压涡轮，通道逐级扩张，把剩余焓降转成风扇所需轴功。' });
  });

  push({ id: 'lpt-case', mod: 'lpt', name: '低压涡轮机匣', code: 'LPT-C1', qty: 1, color: '#7d6647',
    lab: '',
    geo: [{ k: 'tube', x0: 0.46, x1: 0.76, r0: 0.525, r1: 0.53, seg: 22, shell: 1 }],
    kv: { temp: [500, 780], press: [300, 170], mat: '镍基合金', life: '—' },
    desc: '低压涡轮机匣，后端与尾锥、承力环相连。' });

  /* ---------- 尾喷 ---------- */
  push({ id: 'exh-cone', mod: 'exh', name: '尾锥', code: 'EXH-C1', qty: 1, color: '#9fb9c9',
    lab: '尾喷',
    geo: [{ k: 'tube', x0: 0.76, x1: 0.93, r0: 0.345, r1: 0.115, seg: 20 }],
    kv: { temp: [380, 620], press: [175, 130], mat: '钛合金', life: '9 000 h' },
    desc: '整流尾锥，把涡轮出口残余旋流收敛为轴向排气，降低出口损失。' });

  push({ id: 'exh-petal', mod: 'exh', name: '喷口调节片', code: 'EXH-P1', qty: 12, color: '#b9d5e6',
    lab: '',
    geo: [{ k: 'petal', x0: 0.92, x1: 1.06, r0: 0.40, r1: 0.455, n: 12 }],
    kv: { temp: [320, 590], press: [170, 128], mat: '耐热钢', life: '6 000 h' },
    desc: '12 片可调喷口调节片，改变出口面积以匹配不同工况下的推力需求。' });

  /* ---------- 附件与轴系 ---------- */
  push({ id: 'acc-gearbox', mod: 'acc', name: '附件齿轮箱', code: 'ACC-G1', qty: 1, color: '#8aa8bb',
    lab: '',
    geo: [{ k: 'box', x: -0.44, y: -0.60, z: 0.02, sx: 0.30, sy: 0.17, sz: 0.22 }],
    kv: { temp: [90, 150], press: [101, 101], mat: '镁铝合金壳体', life: '12 000 h' },
    desc: '从高压轴取功，驱动滑油泵、燃油泵与发电机；演示中简化为一个盒体基元。' });

  push({ id: 'acc-fadec', mod: 'acc', name: '电子控制器', code: 'ACC-F1', qty: 2, color: '#7fe0b0',
    lab: '',
    geo: [{ k: 'box', x: -0.12, y: -0.62, z: -0.06, sx: 0.18, sy: 0.12, sz: 0.19 }],
    kv: { temp: [60, 110], press: [101, 101], mat: '铝合金壳体 / 双通道', life: '—' },
    desc: '双通道全权限数字控制单元（演示简化），按工况表调节燃油计量与可调静子。' });

  push({ id: 'acc-shaft-lp', mod: 'acc', name: '低压轴', code: 'LP-SHF', qty: 1, color: '#6f9ab0',
    lab: '',
    geo: [{ k: 'tube', x0: -0.92, x1: 1.00, r0: 0.045, r1: 0.045, seg: 14 }],
    rotor: true,
    kv: { temp: [120, 380], press: [—, —], mat: '合金钢', life: '15 000 h' },
    desc: '连接低压涡轮与风扇的长轴，贯穿整机中心；演示中沿轴线显示为细杆。' });

  push({ id: 'acc-shaft-hp', mod: 'acc', name: '高压轴', code: 'HP-SHF', qty: 1, color: '#8fb0c0',
    lab: '',
    geo: [{ k: 'tube', x0: -0.05, x1: 0.36, r0: 0.082, r1: 0.082, seg: 14 }],
    rotor: true,
    kv: { temp: [200, 560], press: [—, —], mat: '合金钢', life: '12 000 h' },
    desc: '短粗的高压轴，联接高压涡轮与高压压气机。' });

  /* ---------- 派生的演示参数 ---------- */
  parts.forEach(function (p) {
    var h = hash(p.id);
    p.idx = 0;
    p.seed = h;
    p.kv = p.kv || {};
    if (!p.kv.mat) p.kv.mat = '—';
    /* 每个零件一条"沿轴向分布"的演示曲线，由 id 哈希确定性生成（刷新不变） */
    var r = rng(h);
    var base = (p.kv.temp && p.kv.temp[1]) || 400;
    var pts = [];
    var v = base * (0.82 + r() * 0.3);
    for (var i = 0; i < 11; i++) {
      v = v * (0.965 + r() * 0.075);
      v += (r() - 0.5) * base * 0.05;
      pts.push(Math.max(1, Math.round(v)));
    }
    p.series = pts;
  });

  /* 轴向排序 -> 爆炸位移名次 */
  var byAxis = parts.slice().sort(function (a, b) { return centerX(a) - centerX(b); });
  byAxis.forEach(function (p, i) { p.rank = i; });
  var mid = (byAxis.length - 1) / 2;
  parts.forEach(function (p) { p.rankOff = (p.rank - mid); });

  function centerX(p) {
    var xs = [];
    (p.geo || []).forEach(function (g) {
      if (g.x0 !== undefined) { xs.push(g.x0, g.x1); }
      else if (g.x !== undefined) { xs.push(g.x - 0.01, g.x + 0.01); }
    });
    if (!xs.length) return 0;
    var lo = Math.min.apply(null, xs), hi = Math.max.apply(null, xs);
    return (lo + hi) / 2;
  }

  EE.PARTS = parts;
  EE.centerX = centerX;
  EE.byId = {};
  parts.forEach(function (p) { EE.byId[p.id] = p; p.cx = centerX(p); });
})();