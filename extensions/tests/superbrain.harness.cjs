'use strict';
/* 管理员版（extensions/superbrain）端到端 DOM 夹具
 *
 * 原有 37 项断言全部保留（存储口径 / 详情下钻 / 规则诊断 / 待升级 / 升级扫描 /
 * 系统体检 / 锁定态 / 设置页），本轮新增：
 *  - 四类动作回执（确认 / 误报 / kill-switch / 升级扫描）、失败重试、刷新后仍在、条数上限；
 *  - 对话动作卡：只读动作回填真实结果、写动作待批拦截（未确认前零写请求）、取消不请求；
 *  - 7 级错误分级（文案互不相同 + 每级一个入口）；
 *  - 生成可停止（不留悬挂气泡、回到可输入）；
 *  - 离线态：保留最后已知状态并标注「数据为 X 分钟前」，不得显示为已连接；
 *  - 通知策略（后台脚本）：静默时段不弹通知但角标照常、去重、升级通知。
 *  - 来源：跟随服务端按「实际引用」给出的 sources——回复真引用了快照值、或本轮带只读
 *    动作卡（会回填实测结果）才带可点来源；闲聊与**编造的数字**（服务端 sources: []）
 *    一个来源入口都不许渲染。
 *
 * 页面内桩由 lib/harness.cjs 安装；本文件再叠一层 init 脚本（extraStubs），
 * 用来做故障注入（fetch / 页面桥 / 通知 / 角标 / 假时钟）与「刷新后续上 storage」。
 */

const fs = require('fs');
const path = require('path');
const { spawnSync } = require('child_process');
const lib = require('./lib/harness.cjs');

const SUPERBRAIN_DIR = path.join(lib.EXT_DIR, 'superbrain');
const SIDE = lib.fileUrl(path.join(SUPERBRAIN_DIR, 'sidepanel.html'));
const OPTS = lib.fileUrl(path.join(SUPERBRAIN_DIR, 'options.html'));
const BACKGROUND = path.join(SUPERBRAIN_DIR, 'background.js');
const MANIFEST = JSON.parse(fs.readFileSync(path.join(SUPERBRAIN_DIR, 'manifest.json'), 'utf8'));
const DIST_SCRIPT = path.join(lib.TESTS_DIR, 'verify-distribution.cjs');
const DIST_MARK = '@@DIST@@';

const ADMIN_TAB = 'https://marguerite.gxggm.com/admin/?view=guardian';
const ISO = '2026-12-13T04:00:00+08:00';

/* ---------- 桩数据 ---------- */
const A1 = {
  key: 'k1', name: '站点不可用', service: 'marguerite-site', severity: 'critical',
  env: 'prod', region: 'prod', root_cause: '18800 连不上',
  runbook: '先 systemctl status，再看该服务最近日志', owner: 'noah',
  created_at: ISO, acknowledged_at: null, suppressed_count: 2,
  delivered_via: 'email', delivery_reason: 'SENT',
};
const A2 = {
  key: 'k2', name: '网关延迟升高', service: 'marguerite-core', severity: 'warning',
  env: 'prod', region: 'prod', root_cause: 'p99 超过阈值', runbook: '',
  owner: 'noah', created_at: ISO, acknowledged_at: null, suppressed_count: 0,
  delivered_via: 'digest', delivery_reason: 'DEDUPED',
};
const A3 = { ...A1, key: 'k3', name: '站点不可用（重复）', created_at: '2026-12-13T03:40:00+08:00' };

/* 待升级清单的唯一真源：/status 的计数与 /alerts 的清单都从同一个数组推导，
 * 所以「两处数字一样」不是两个独立桩碰巧一致，而是同一份数据的两个视图。
 * 其中 k9 不在 alerts 列表里：清单若被错从 alerts 里筛出来，key 集合断言立刻转红。 */
const dueSource = () => [
  { ...A2 },
  { ...A2, key: 'k9', name: '磁盘水位偏高', root_cause: '根分区使用率 92%' },
];

/* 每次 build 都给全新副本：故障注入只污染当前场景，不串到别的场景。 */
const responses = () => {
  const due = dueSource();
  return {
    extensionStatus: {
      kill_switch_mode: 'auto', defense_effective_mode: 'auto',
      alerts_unacknowledged: 2, due_escalations: due.length, mail_delivers: false,
      device_id: 'dev-test', recent_alerts: [A1, A2],
      timeline: [{ service: 'marguerite-site', status: 'down', created_at: ISO }],
    },
    alerts: {
      alerts: [A1, A2, A3],
      due_escalations: due,
      abnormal_timeline: [
        { service: 'marguerite-site', status: 'down', evidence: '探针连续 3 次 ConnectionRefused', created_at: ISO },
        { service: 'marguerite-core', status: 'degraded', evidence: 'p99 2.4s', created_at: ISO },
      ],
      false_positive_log: [
        { root_cause: '18800 连不上', by: 'noah', from_severity: 'page', to_severity: 'ticket', note: '重启窗口', at: ISO },
      ],
    },
    ack: { alert: { ...A1, acknowledged_at: ISO } },
    falsePositive: {
      false_positive: {
        root_cause: '18800 连不上', by: 'noah',
        from_severity: 'page', to_severity: 'ticket', note: '扩展端标记误报', at: ISO,
      },
    },
    killSwitch: {
      changed: true, mode: 'defense_stopped', previous_mode: 'auto',
      detail: '已停掉全部自动防御，防御器回到 log_only（只记录、不响应）。',
    },
    version: { version: '0.2.25', commit_sha: 'abc123def4567890', build_time: '2026-12-13T02:00:00+08:00' },
  };
};

/* 页面同源代跑（content script）给侧栏的应答：完整应答对象，不包壳。 */
const bridgeOk = () => ({
  'sb:page-diagnose': {
    ok: true,
    data: {
      verdict: '已确诊', fingerprint: 'connection refused', confidence: '高',
      verify_steps: ['systemctl status marguerite-site', 'journalctl -u marguerite-site -n 50'],
    },
  },
  'sb:page-maintenance': {
    ok: true,
    data: { status: '已接通', disk: { used_pct: 62 }, cert_days_left: 41, backup: { source: 'guardian' }, last_drill: '2026-12-01' },
  },
  'sb:page-integrity': {
    ok: true,
    data: {
      status: '已接通', clean: false, modified: ['webui/dist/app.js'], added: [], removed: [],
      unchanged_count: 120, total_baseline: 121, total_current: 121,
      baseline_commit_sha: 'abc123def4567890', checked_at: ISO,
    },
  },
  'sb:page-agents': {
    ok: true,
    data: [
      { id: 'platform-ops', name: '平台运维', duty: '备份恢复、部署、值班与升级', status: '已接通' },
      { id: 'guardian', name: '安全守护', duty: '边界与权限', status: '未接通' },
    ],
  },
  /* 升级扫描回显两条分支：一条已发出、一条未发出且带原因。 */
  'sb:page-escalate-due': {
    ok: true,
    data: {
      escalated: [
        { alert_key: 'k2', action: 'sent', delivered: true },
        { alert_key: 'k9', action: 'skipped', delivered: false, reason: '邮件通道被限流，本次未发出' },
      ],
    },
  },
  'sb:page-action-read': {
    ok: true,
    data: {
      action: 'run_probe', kind: 'read', label: '跑一轮探针', at: ISO,
      result: {
        probes: [
          { name: '站点 marguerite-site', ok: true, detail: '18800 可连接' },
          { name: '网关 marguerite-core', ok: false, detail: '18790 连不上：ConnectionRefusedError' },
        ],
      },
    },
  },
  'sb:page-action-write': {
    ok: true,
    data: {
      action: 'ack_alert', kind: 'write', target: 'k1', changed: true, at: ISO,
      result: { alert: { ...A1, acknowledged_at: ISO } },
      evidence: { kind: 'alert_acknowledged', alert_key: 'k1', acknowledged_at: ISO, by: 'owner' },
    },
  },
});

const baseRoutes = () => {
  const r = responses();
  return [
    { suffix: '/extension/status', body: r.extensionStatus },
    { suffix: '/alerts', body: r.alerts },
    { suffix: '/acknowledge', body: r.ack },
    { suffix: '/false-positive', body: r.falsePositive },
    { suffix: '/kill-switch/stop-defense', body: r.killSwitch },
    { suffix: '/api/version', body: r.version },
  ];
};

/* ---------- 新界面（值班大屏 / 工具栏弹窗）的桩数据 ---------- */
const DASH = lib.fileUrl(path.join(SUPERBRAIN_DIR, 'dashboard.html'));
const POPUP = lib.fileUrl(path.join(SUPERBRAIN_DIR, 'popup.html'));
const NEW_SURFACE_SOURCES = [
  'dashboard.js', 'popup.js', 'hub.js',
  'lib/contract.js', 'lib/api.js', 'lib/store.js', 'lib/actions.js', 'lib/charts.js',
  'lib/snapshots.js', 'lib/cards.js',
];

/* 契约桩：键名与服务端逐字约定；第一条动作是 write_high（弹窗的最高优先级动作）。 */
const CONTRACT_OK = () => ({
  contract: 1,
  server_time: ISO,
  surfaces: ['sidepanel', 'dashboard', 'popup', 'widget'],
  tiers: {
    read: { approval: 'none' },
    write: { approval: 'confirm' },
    write_high: { approval: 'typed_confirm' },
    browser: { approval: 'typed_confirm' },
  },
  actions: [
    { type: 'stop_defense', tier: 'write_high', label: '停自动防御', impact: '自动防御回到 log_only', evidence: 'defense_mode_changed', since: 1 },
    { type: 'ack_alert', tier: 'write', label: '确认告警', impact: '这一条告警标记为已确认', evidence: 'alert_acknowledged', since: 1 },
    { type: 'run_probe', tier: 'read', label: '跑一轮探针', impact: '只读：真连端口并写巡检表', evidence: 'probe_row', since: 1 },
  ],
  endpoints: [
    { path: '/status', method: 'GET', since: 1 },
    { path: '/alerts', method: 'GET', since: 1 },
    { path: '/capabilities', method: 'GET', since: 1 },
    { path: '/status/series', method: 'GET', since: 1 },
  ],
});

/* 时序桩：桶已连续补零。探针在线率 = 19/24 = 79.2%（异常）；告警与积压都持平（正常）。 */
const SERIES_OK = () => ({
  hours: 24,
  bucket_minutes: 60,
  generated_at: ISO,
  probes: [
    {
      name: 'gateway',
      buckets: [
        { t: '2026-12-13T01:00:00+08:00', up: 4, total: 4 },
        { t: '2026-12-13T02:00:00+08:00', up: 3, total: 4 },
        { t: '2026-12-13T03:00:00+08:00', up: 4, total: 4 },
      ],
    },
    {
      name: 'site',
      buckets: [
        { t: '2026-12-13T01:00:00+08:00', up: 4, total: 4 },
        { t: '2026-12-13T02:00:00+08:00', up: 0, total: 4 },
        { t: '2026-12-13T03:00:00+08:00', up: 4, total: 4 },
      ],
    },
  ],
  alerts: [
    { t: '2026-12-13T01:00:00+08:00', created: 2, acked: 2 },
    { t: '2026-12-13T02:00:00+08:00', created: 0, acked: 0 },
    { t: '2026-12-13T03:00:00+08:00', created: 3, acked: 3 },
  ],
  due: [
    { t: '2026-12-13T01:00:00+08:00', count: 0 },
    { t: '2026-12-13T02:00:00+08:00', count: 0 },
    { t: '2026-12-13T03:00:00+08:00', count: 0 },
  ],
});

const NEW_SURFACE_RECEIPTS = () => ([
  {
    id: 'r1', action: 'ack_alert', actionLabel: '确认告警', target: 'k1', targetLabel: 'k1',
    at: ISO, actor: '扩展 token · 设备 dev-test', result: 'ok', reason: '', summary: '确认时间 12/13 04:00', attempts: 1,
  },
  {
    id: 'r2', action: 'stop_defense', actionLabel: '停自动防御', target: '', targetLabel: '—',
    at: ISO, actor: '扩展 token · 设备 dev-test', result: 'failed', reason: '服务端错误', summary: '', attempts: 2,
  },
]);

/* ---------- 操控台（能力卡 / 动作台 / 浏览器助理）的桩数据 ---------- */
const HUB = lib.fileUrl(path.join(SUPERBRAIN_DIR, 'hub.html'));

/* 操控台契约桩：只读快照 + 写 + 高危写齐全，另带一条扩展不支持执行的动作（cleanup）。 */
/* 顶层动作是 owner-only 的契约：弹窗在没有管理台标签页时必须先禁用并说明原因。 */
const CONSOLE_CONTRACT = () => ({
  contract: 1,
  server_time: ISO,
  surfaces: ['sidepanel', 'dashboard', 'popup', 'widget'],
  tiers: {
    read: { approval: 'none' },
    write: { approval: 'confirm' },
    write_high: { approval: 'typed_confirm' },
    browser: { approval: 'typed_confirm' },
  },
  actions: [
    { type: 'run_probe', tier: 'read', label: '跑一轮探针', impact: '只读：真连端口并写巡检表', evidence: 'probe_row', since: 1, auth: 'owner' },
    { type: 'stop_defense', tier: 'write_high', label: '停自动防御', impact: '自动防御回到 log_only', evidence: 'defense_mode_changed', since: 1, auth: 'owner_or_extension' },
  ],
  endpoints: [{ path: '/capabilities', method: 'GET', since: 1 }],
});

const HUB_CONTRACT = () => ({
  contract: 1,
  server_time: ISO,
  surfaces: ['sidepanel', 'dashboard', 'popup', 'widget'],
  tiers: {
    read: { approval: 'none' },
    write: { approval: 'confirm' },
    write_high: { approval: 'typed_confirm' },
    browser: { approval: 'typed_confirm' },
  },
  actions: [
    { type: 'run_probe', tier: 'read', label: '跑一轮探针', impact: '只读：真连端口并写巡检表', evidence: 'probe_row', since: 1, auth: 'owner' },
    { type: 'defense_snapshot', tier: 'read', label: '看防御快照', impact: '只读：读当前生效封禁与锁定', evidence: 'none', since: 1, auth: 'owner_or_extension' },
    { type: 'evidence_chain', tier: 'read', label: '看审计链状态', impact: '只读：校验审计哈希链', evidence: 'none', since: 1, auth: 'owner_or_extension' },
    { type: 'models_snapshot', tier: 'read', label: '看模型快照', impact: '只读：读模型公开配置与生效模型', evidence: 'none', since: 1, auth: 'owner_or_extension' },
    { type: 'ack_alert', tier: 'write', label: '确认告警', impact: '这一条告警标记为已确认', evidence: 'alert_acknowledged', since: 1, auth: 'owner_or_extension' },
    { type: 'false_positive', tier: 'write', label: '标记误报', impact: '该根因规则降档一级', evidence: 'false_positive_logged', since: 1, auth: 'owner_or_extension' },
    { type: 'escalate_due', tier: 'write', label: '触发到期升级', impact: '按即时通道派发到期待升级告警', evidence: 'escalation_dispatched', since: 1, auth: 'owner' },
    { type: 'stop_defense', tier: 'write_high', label: '停自动防御', impact: '自动防御回到 log_only', evidence: 'defense_mode_changed', since: 1, auth: 'owner_or_extension' },
    { type: 'resume_defense', tier: 'write_high', label: '恢复自动防御', impact: 'kill-switch 回到常态', evidence: 'defense_mode_changed', since: 1, auth: 'owner_or_extension' },
    { type: 'takeover', tier: 'write_high', label: '人工接管', impact: '之后所有动作都要人工点确认', evidence: 'defense_mode_changed', since: 1, auth: 'owner_or_extension' },
    { type: 'revoke_tokens', tier: 'write_high', label: '吊销扩展 token', impact: '被吊销的设备立即失去调用权限', evidence: 'token_revoked', since: 1, auth: 'owner' },
    { type: 'unban', tier: 'write_high', label: '解封 IP', impact: '该 IP 立即恢复访问', evidence: 'ban_removed', since: 1, auth: 'owner' },
    { type: 'cleanup', tier: 'write_high', label: '清理临时目录', impact: '删除白名单目录里早于阈值的文件', evidence: 'files_deleted', since: 1, auth: 'owner' },
  ],
  endpoints: [
    { path: '/status', method: 'GET', since: 1 },
    { path: '/alerts', method: 'GET', since: 1 },
    { path: '/capabilities', method: 'GET', since: 1 },
    { path: '/status/series', method: 'GET', since: 1 },
    { path: '/defense/snapshot', method: 'GET', since: 1 },
    { path: '/evidence/snapshot', method: 'GET', since: 1 },
    { path: '/models/snapshot', method: 'GET', since: 1 },
  ],
});

const DEFENSE_OK = () => ({
  connected: true,
  status: {
    connected: true, source: 'superbrain-defense (DefenseEngine)',
    active_ip_bans: 2, active_account_locks: 1, manual_review_pending: 1,
    events_recorded: 42, at: ISO,
    risk_top: [
      { ip: '203.0.113.7', reputation: 88, banned: true },
      { ip: '198.51.100.4', reputation: 31, banned: false },
    ],
  },
  bans: [
    { ip: '203.0.113.7', reason: '连续失败', until: '2026-12-14T04:00:00+08:00', level: 2, needs_manual_review: false },
    { ip: '198.51.100.9', reason: '撞库', until: '2026-12-20T04:00:00+08:00', level: 3, needs_manual_review: true },
  ],
  locks: [
    { account: 'ops@example.com', until: '2026-12-14T05:00:00+08:00', consecutive_locks: 2 },
  ],
  config: {
    account_fail_window_minutes: 15, account_fail_threshold: 5, account_lock_minutes: 30,
    ip_fail_window_minutes: 10, ip_fail_threshold: 8, ip_ban_hours: 1,
    ip_repeat_ban_hours: 24, ip_third_ban_days: 7, bucket_capacity: 60,
    bucket_refill_per_second: 1, tighten_factor: 0.5, allowlist_configured: true,
  },
});

const EVIDENCE_OK = () => ({
  connected: true,
  chain: { ok: true, broken_at: null },
  retention: { hot_days: 30, hot_days_default: 30, cold_archive_prefix: 'archive/' },
  recent_events: [
    { id: 1, created_at: ISO, run_id: 'r1', actor: 'owner', action: 'ip_ban_manual', target: 'ip:203.0.113.7', result: 'success' },
    { id: 2, created_at: ISO, run_id: 'r2', actor: 'superbrain-defense', action: 'ip_unban_expired', target: 'ip:198.51.100.9', result: 'success' },
  ],
});

const MODELS_OK = () => ({
  connected: true,
  active_model_id: 'm1',
  models: [
    {
      id: 'm1', name: '主模型', provider: 'openai', protocol: 'openai', base_url: 'https://x',
      model_name: 'gpt-x', purpose_tags: ['chat'], credential_kind: 'sealed', credential_ref: '***',
      has_sealed_credential: true, capabilities_stale: false, monthly_call_limit: 1000,
      monthly_token_limit: 100000, used_calls: 250, used_tokens: 40000, budget_period: '2026-12',
      enabled: true, created_at: ISO, updated_at: ISO,
    },
    {
      id: 'm2', name: '备用模型', provider: 'anthropic', protocol: 'anthropic', base_url: 'https://y',
      model_name: 'claude-y', purpose_tags: [], credential_kind: 'sealed', credential_ref: '***',
      has_sealed_credential: true, capabilities_stale: true, monthly_call_limit: 100,
      monthly_token_limit: 1000, used_calls: 150, used_tokens: 1200, budget_period: '2026-12',
      enabled: true, created_at: ISO, updated_at: ISO,
    },
  ],
  advisor: { primary_model_id: 'm1', advisor_model_id: 'm2', enabled: true, task_types: ['high_risk'] },
});

const OBSERVE_OK = () => ({
  ok: true,
  data: {
    url: ADMIN_TAB,
    title: '值班面板',
    count: 3,
    items: [
      { index: 0, tag: 'button', role: 'button', type: 'button', text: '保存配置', disabled: false, secret: false, path: '#saveBtn', fingerprint: 'button|button|保存配置' },
      { index: 1, tag: 'input', role: '', type: 'text', text: '备注', disabled: false, secret: false, path: '#noteInput', fingerprint: 'input|text|备注' },
      { index: 2, tag: 'input', role: '', type: 'password', text: '', disabled: false, secret: true, path: '#pwd', fingerprint: 'input|password|' },
    ],
  },
});

const ACT_OK = () => ({
  ok: true,
  data: {
    kind: 'click',
    path: '#saveBtn',
    navigating: false,
    before: { url: ADMIN_TAB, title: '值班面板', domSize: 120, activeTag: 'body', value: '', disabled: false, checked: false, ariaPressed: '', text: '保存配置' },
    after: { url: ADMIN_TAB, title: '值班面板', domSize: 121, activeTag: 'button', value: '', disabled: false, checked: false, ariaPressed: 'true', text: '保存配置' },
  },
});

function buildStub(key) {
  const stub = {
    manifestVersion: MANIFEST.version,
    session: {},
    local: {},
    tabs: [{ id: 1, url: ADMIN_TAB, active: true }],
    bridge: bridgeOk(),
    routes: baseRoutes(),
    extra: {},
  };
  if (key === 'side') {
    // 旧版本无条件落盘的副本：读进会话后必须立刻从磁盘删掉。
    stub.local = { 'sb.tokenLocal': 'legacy-token', 'sb.deviceId': 'dev-test', 'sb.capabilities': {} };
  } else if (key === 'locked') {
    stub.session = { 'sb.sessionToken': 'tok' };
    stub.local = { 'sb.deviceId': 'dev-test' };
    stub.tabs = [];
  } else if (key === 'options') {
    stub.local = { 'sb.deviceId': 'dev-test' };
  } else if (key === 'receipts') {
    stub.session = { 'sb.sessionToken': 'tok' };
    stub.local = { 'sb.deviceId': 'dev-test' };
  } else if (key === 'receipt-cap') {
    stub.session = { 'sb.sessionToken': 'tok' };
    stub.local = {
      'sb.deviceId': 'dev-test',
      'sb.receipts': Array.from({ length: 25 }, (_, i) => ({
        id: `seed-${i}`, action: 'ack', actionLabel: '确认告警',
        target: `k${i}`, targetLabel: `k${i}`, at: ISO,
        actor: '扩展 token · 设备 dev-test', result: 'ok',
        reason: '', summary: '', attempts: 1,
      })),
    };
  } else if (key === 'chat') {
    stub.session = { 'sb.sessionToken': 'tok' };
    stub.local = { 'sb.deviceId': 'dev-test' };
    stub.routes = [
      ...baseRoutes(),
      {
        suffix: '/agent/chat',
        body: {
          // 回复真的引用了快照值（/extension/status 里未确认告警 = 2），所以服务端按实际引用
          // 给出「告警与开关」；本轮还带一张只读卡 run_probe，它被点一下就会把实测探针结果
          // 回填进对话，所以「巡检与探针」也在。两条来源都是这轮回答真用得上的。
          // 多行富文本同时验证结构化渲染：首行结论短语 / 项目符号列表 / 「下一步：」动作行。
          reply: '结论 — 未确认告警 2 条，我给你两张卡。\n- 站点告警还没确认\n- 网关延迟待观察\n下一步：点只读卡跑一轮探针。',
          actions: [
            { type: 'run_probe', kind: 'read', label: '跑一轮探针', target: '', impact: '现探三个本机端口' },
            { type: 'ack_alert', kind: 'write', label: '确认告警', target: 'k1', impact: '这一条告警标记为已确认' },
            { type: 'stop_defense', kind: 'write', label: '停自动防御', target: '', impact: '自动防御回到 log_only' },
            { type: 'rm_rf', kind: 'write', label: '删库', target: '', impact: '不可恢复' },
          ],
          sources: [
            { label: '值班面板 · 告警与开关', href: '/admin/?view=guardian' },
            { label: '值班面板 · 巡检与探针', href: '/admin/guardian.html' },
          ],
          at: ISO,
        },
      },
    ];
  } else if (key === 'chat-nosource') {
    // 闲聊与编造数字两轮：服务端按「实际引用」判定，一个快照值都没引用 → sources: []。
    stub.session = { 'sb.sessionToken': 'tok' };
    stub.local = { 'sb.deviceId': 'dev-test' };
    stub.routes = [
      ...baseRoutes(),
      {
        suffix: '/agent/chat',
        body: {
          reply: '你好，我在。有什么要我看的吗？',
          actions: [],
          sources: [],
          at: ISO,
        },
      },
    ];
  } else if (key === 'chat-cleanup') {
    stub.session = { 'sb.sessionToken': 'tok' };
    stub.local = { 'sb.deviceId': 'dev-test' };
    stub.routes = [
      ...baseRoutes(),
      {
        suffix: '/agent/chat',
        body: {
          reply: '临时目录里有早于阈值的旧文件，可以清理。',
          actions: [
            {
              type: 'cleanup', kind: 'write', label: '清理临时目录',
              target: '/tmp/marguerite-cache',
              impact: '删除白名单临时目录里早于阈值的文件，删除后无法恢复',
            },
          ],
          sources: [],
          at: ISO,
        },
      },
    ];
  } else if (key === 'stopgen') {
    stub.session = { 'sb.sessionToken': 'tok' };
    stub.local = { 'sb.deviceId': 'dev-test' };
    stub.routes = [
      ...baseRoutes(),
      { suffix: '/agent/chat', body: { reply: '稍等，我看看。', actions: [], sources: [], at: ISO } },
    ];
    stub.extra = {
      initialFault: {
        suffix: '/agent/chat',
        delayMs: 4000,
        status: 200,
        body: { reply: '稍等，我看看。', actions: [], sources: [], at: ISO },
      },
    };
  } else if (key === 'errors') {
    stub.session = { 'sb.sessionToken': 'tok' };
    stub.local = { 'sb.deviceId': 'dev-test' };
  } else if (key === 'errors-bridge') {
    stub.local = { 'sb.deviceId': 'dev-test' };
    stub.tabs = [];
  } else if (key === 'offline') {
    stub.session = { 'sb.sessionToken': 'tok' };
    stub.local = {
      'sb.deviceId': 'dev-test',
      'sb.lastKnown': {
        status: responses().extensionStatus,
        at: new Date(Date.now() - 12 * 60000).toISOString(),
      },
    };
    stub.extra = { initialFault: { suffix: '/extension/status', throw: true } };
  } else if (key === 'notify') {
    // 后台脚本走管理台同源会话：/status 与 /alerts 用服务端口径（page / ticket）。
    stub.session = {};
    stub.local = {
      'sb.deviceId': 'dev-test',
      'sb.capabilities': {
        observe: true, notify: true, trigger: false, draftFix: true, killSwitch: false,
        quietHours: { enabled: true, start: '00:00', end: '23:59' },
        dedupe: true, escalateNotify: true,
      },
    };
    stub.routes = [
      {
        suffix: '/status',
        body: {
          kill_switch: { mode: 'auto' }, alerts_unacknowledged: 2,
          due_escalations: 1, abnormal_timeline: 1,
        },
      },
      {
        suffix: '/alerts',
        body: {
          alerts: [{ ...A1, severity: 'page' }, { ...A2, severity: 'ticket' }],
          due_escalations: [{ ...A2, severity: 'ticket' }],
        },
      },
    ];
    stub.extra = { nowIso: '2026-12-13T03:00:00' };
  } else if (key === 'a11y') {
    // 键盘 / 动效 / 词条场景：会话 token + 管理台标签页 + 对话动作卡齐全。
    stub.session = { 'sb.sessionToken': 'tok' };
    stub.local = { 'sb.deviceId': 'dev-test' };
    stub.routes = [
      ...baseRoutes(),
      {
        suffix: '/agent/chat',
        body: {
          // 与 chat 场景同一口径：引用了快照里的未确认告警数 + 带一张只读卡 → 两条来源。
          reply: '未确认告警 2 条，我给你两张卡。',
          actions: [
            { type: 'run_probe', kind: 'read', label: '跑一轮探针', target: '', impact: '现探三个本机端口' },
            { type: 'ack_alert', kind: 'write', label: '确认告警', target: 'k1', impact: '这一条告警标记为已确认' },
          ],
          sources: [
            { label: '值班面板 · 告警与开关', href: '/admin/?view=guardian' },
            { label: '值班面板 · 巡检与探针', href: '/admin/guardian.html' },
          ],
          at: ISO,
        },
      },
    ];
  } else if (key === 'ks-bridge') {
    // 管理台登录态：无扩展 token、有管理台标签页 —— kill-switch 必须走页面同源桥，
    // 面板自己显示的正是「管理台登录态」，直连 API 只会 401。
    stub.session = {};
    stub.local = { 'sb.deviceId': 'dev-test' };
    stub.bridge = {
      ...bridgeOk(),
      'sb:page-status': {
        ok: true,
        data: {
          kill_switch: { mode: 'auto' }, alerts_unacknowledged: 0,
          due_escalations: 0, abnormal_timeline: [], alerts: [],
        },
      },
      'sb:page-alerts': { ok: true, data: { alerts: [], due_escalations: [], abnormal_timeline: [], false_positive_log: [] } },
      'sb:page-kill-switch': {
        ok: true,
        data: { changed: true, mode: 'defense_stopped', previous_mode: 'auto', detail: '已停掉全部自动防御。' },
      },
    };
  } else if (key === 'ks-locked') {
    // 无 token 且无管理台标签页：锁定态必须如实说明，且一个写请求都不许发出去。
    stub.session = {};
    stub.local = { 'sb.deviceId': 'dev-test' };
    stub.tabs = [];
  } else if (key === 'quiet-side') {
    // 静默时段 + 侧栏：初始零告警，稍后注入一条新告警（见 installNewAlert）。
    stub.session = { 'sb.sessionToken': 'tok' };
    stub.local = {
      'sb.deviceId': 'dev-test',
      'sb.capabilities': {
        observe: true, notify: true, trigger: false, draftFix: true, killSwitch: false,
        quietHours: { enabled: true, start: '00:00', end: '23:59' },
        dedupe: true, escalateNotify: true,
      },
    };
    stub.routes = [
      {
        suffix: '/extension/status',
        body: {
          kill_switch_mode: 'auto', defense_effective_mode: 'auto',
          alerts_unacknowledged: 0, due_escalations: 0, mail_delivers: false,
          device_id: 'dev-test', recent_alerts: [], timeline: [],
        },
      },
      {
        suffix: '/alerts',
        body: { alerts: [], due_escalations: [], abnormal_timeline: [], false_positive_log: [] },
      },
      { suffix: '/api/version', body: responses().version },
    ];
    stub.extra = { nowIso: '2026-12-13T03:00:00' };
  } else if (key === 'dashboard' || key === 'dashboard-degraded' || key === 'dashboard-a11y' || key === 'popup') {
    /* 新界面：带扩展 token（走直连），管理台标签页也在（桥路径可回落）。
     * dashboard-degraded 故意不给 /capabilities 与 /status/series：契约降级 + 时序「暂无数据」。 */
    stub.session = { 'sb.sessionToken': 'tok' };
    stub.local = { 'sb.deviceId': 'dev-test', 'sb.receipts': NEW_SURFACE_RECEIPTS() };
    const r = responses();
    r.extensionStatus.probes = [
      { name: 'gateway', service: 'marguerite-core', ok: true, detail: '18790 可连接' },
      { name: 'site', service: 'marguerite-site', ok: true, detail: '18800 可连接' },
    ];
    stub.routes = [
      { suffix: '/extension/status', body: r.extensionStatus },
      { suffix: '/alerts', body: r.alerts },
      { suffix: '/api/version', body: r.version },
      { suffix: '/kill-switch/stop-defense', body: r.killSwitch },
      { suffix: '/acknowledge', body: r.ack },
      {
        suffix: '/agent/actions/read',
        body: {
          action: 'run_probe',
          result: {
            probes: [
              { name: '站点 marguerite-site', ok: true, detail: '18800 可连接' },
              { name: '网关 marguerite-core', ok: false, detail: '18790 连不上' },
            ],
          },
        },
      },
    ];
    if (key !== 'dashboard-degraded') {
      stub.routes.push({ suffix: '/capabilities', body: CONTRACT_OK() });
      stub.routes.push({ suffix: '/status/series?hours=24', body: SERIES_OK() });
    }
  } else if (key === 'hub' || key === 'hub-degraded' || key === 'assistant') {
    /* 操控台：带扩展 token（直连）+ 管理台标签页（桥回落）。
     * owner-only 的两个写端点故意让直连 403：必须回落页面同源代跑，不许假装成功。
     * hub-degraded 不给契约与三张快照：契约降级 + 能力卡如实显示「暂无数据」。 */
    stub.session = { 'sb.sessionToken': 'tok' };
    stub.local = { 'sb.deviceId': 'dev-test', 'sb.receipts': NEW_SURFACE_RECEIPTS() };
    const r = responses();
    r.extensionStatus.probes = [
      { name: 'gateway', service: 'marguerite-core', ok: true, detail: '18790 可连接' },
      { name: 'site', service: 'marguerite-site', ok: true, detail: '18800 可连接' },
    ];
    stub.routes = [
      { suffix: '/extension/status', body: r.extensionStatus },
      { suffix: '/alerts', body: r.alerts },
      { suffix: '/api/version', body: r.version },
      { suffix: '/kill-switch/stop-defense', body: r.killSwitch },
      { suffix: '/kill-switch/resume', body: { changed: true, mode: 'auto', previous_mode: 'defense_stopped', detail: '已恢复自动防御。' } },
      { suffix: '/kill-switch/takeover', body: { changed: true, mode: 'manual', previous_mode: 'auto', detail: '已人工接管。' } },
      { suffix: '/acknowledge', body: r.ack },
      { suffix: '/false-positive', body: r.falsePositive },
      { suffix: '/alerts/escalate-due', body: { escalated: [{ alert_key: 'k2', action: 'sent', delivered: true }] } },
      {
        suffix: '/agent/actions/read',
        body: {
          action: 'run_probe',
          result: {
            probes: [
              { name: '站点 marguerite-site', ok: true, detail: '18800 可连接' },
              { name: '网关 marguerite-core', ok: false, detail: '18790 连不上' },
            ],
          },
        },
      },
      { suffix: '/tokens/revoke-all', status: 403, body: { code: 'RBAC_FORBIDDEN' } },
      { suffix: '/defense/unban?ip=203.0.113.7', status: 403, body: { code: 'RBAC_FORBIDDEN' } },
    ];
    if (key !== 'hub-degraded') {
      stub.routes.push({ suffix: '/capabilities', body: HUB_CONTRACT() });
      stub.routes.push({ suffix: '/status/series?hours=24', body: SERIES_OK() });
      stub.routes.push({ suffix: '/defense/snapshot', body: DEFENSE_OK() });
      stub.routes.push({ suffix: '/evidence/snapshot', body: EVIDENCE_OK() });
      stub.routes.push({ suffix: '/models/snapshot', body: MODELS_OK() });
    }
    stub.bridge = {
      ...bridgeOk(),
      'sb:page-observe': OBSERVE_OK(),
      'sb:page-act': ACT_OK(),
      'sb:page-revoke-all': { ok: true, data: { revoked_count: 2 } },
      'sb:page-unban': { ok: true, data: { unbanned: '203.0.113.7' } },
    };
  } else if (key === 'popup-console') {
    /* 弹窗顶层动作是 owner-only（run_probe）：没有管理台标签页时必须先禁用并说明原因，
     * 不许让人点了才吃 401。 */
    stub.session = { 'sb.sessionToken': 'tok' };
    stub.local = { 'sb.deviceId': 'dev-test' };
    stub.tabs = [];
    const r = responses();
    stub.routes = [
      { suffix: '/extension/status', body: r.extensionStatus },
      { suffix: '/alerts', body: r.alerts },
      { suffix: '/api/version', body: r.version },
      { suffix: '/capabilities', body: CONSOLE_CONTRACT() },
    ];
  }
  return stub;
}

/* ---------- 页面内附加桩（故障注入 / 假时钟 / 跨刷新续 storage） ----------
 * 注意：本函数会被序列化后注入页面，**不得**引用外层作用域的任何变量。 */
function extraStubs(opts) {
  const o = opts || {};

  /* 真实刷新会按初始 stub 重建 __store；这里用 window.name 把上一轮的 storage 续上，
   * 否则「刷新后回执仍在」根本没法验。 */
  let saved = null;
  try { saved = window.name ? JSON.parse(window.name) : null; } catch (e) { saved = null; }
  if (saved && saved.__store && window.__store) {
    ['session', 'local'].forEach((kind) => {
      const bag = window.__store[kind];
      const from = (saved.__store && saved.__store[kind]) || null;
      if (!bag || !from) return;
      Object.keys(bag).forEach((k) => { delete bag[k]; });
      Object.assign(bag, from);
    });
  }
  const persist = () => {
    try { window.name = JSON.stringify({ __store: window.__store }); } catch (e) { /* 忽略 */ }
  };

  window.__fault = o.initialFault || null;
  window.__bridgeFault = o.initialBridgeFault || null;
  window.__notifications = [];
  window.__badges = [];
  window.__aborts = [];
  window.__alarmListeners = [];
  window.__bridgeCounts = {};

  if (o.nowIso) {
    const RealDate = Date;
    const fixed = new RealDate(o.nowIso).getTime();
    class FakeDate extends RealDate {
      constructor(...args) {
        if (args.length === 0) super(fixed);
        else super(...args);
      }
      static now() { return fixed; }
    }
    window.Date = FakeDate;
  }

  const wrapStore = (store) => {
    if (!store) return;
    const set = store.set.bind(store);
    const remove = store.remove.bind(store);
    store.set = async (obj) => { const r = await set(obj); persist(); return r; };
    store.remove = async (keys) => { const r = await remove(keys); persist(); return r; };
  };
  if (window.chrome && window.chrome.storage) {
    wrapStore(window.chrome.storage.local);
    wrapStore(window.chrome.storage.session);
  }

  const origFetch = window.fetch;
  window.fetch = async (url, init) => {
    const u = String(url);
    const f = window.__fault;
    if (f && f.suffix && u.endsWith(f.suffix)) {
      if (f.throw) throw new TypeError('Failed to fetch');
      const signal = init && init.signal;
      if (f.delayMs) {
        await new Promise((resolve, reject) => {
          const timer = setTimeout(resolve, f.delayMs);
          const onAbort = () => {
            clearTimeout(timer);
            window.__aborts.push(u);
            reject(new DOMException('Aborted', 'AbortError'));
          };
          if (signal) {
            if (signal.aborted) { onAbort(); return; }
            signal.addEventListener('abort', onAbort, { once: true });
          }
        });
      }
      const status = typeof f.status === 'number' ? f.status : 200;
      return {
        ok: status >= 200 && status < 300,
        status,
        json: async () => (f.body === undefined ? {} : JSON.parse(JSON.stringify(f.body))),
      };
    }
    return origFetch(url, init);
  };

  const origSend = window.chrome.tabs.sendMessage;
  window.chrome.tabs.sendMessage = (tabId, message, cb) => {
    const type = message && message.type;
    window.__bridgeCounts[type] = (window.__bridgeCounts[type] || 0) + 1;
    const f = window.__bridgeFault && window.__bridgeFault[type];
    if (f && (f.always || (f.failTimes || 0) > 0)) {
      if (!f.always) f.failTimes -= 1;
      const res = { ok: false, status: typeof f.status === 'number' ? f.status : 0 };
      if (typeof cb === 'function') cb(res);
      return Promise.resolve(res);
    }
    return origSend(tabId, message, cb);
  };

  const origCreate = window.chrome.notifications.create;
  window.chrome.notifications.create = async (id, options) => {
    window.__notifications.push({ id, options });
    return origCreate ? origCreate(id, options) : id;
  };
  const origBadge = window.chrome.action.setBadgeText;
  window.chrome.action.setBadgeText = async (arg) => {
    window.__badges.push(arg && arg.text);
    return origBadge ? origBadge(arg) : undefined;
  };
  const origAlarmAdd = window.chrome.alarms.onAlarm.addListener;
  window.chrome.alarms.onAlarm.addListener = (fn) => {
    window.__alarmListeners.push(fn);
    if (origAlarmAdd) origAlarmAdd(fn);
  };
}

/* 静默时段里新出现的那条告警（页面级注入用，字段与 /alerts 契约一致）。
 * severity 用服务端口径 `page`：后台的 severityOf() 只把 page 映射成 critical，
 * 换成别的值这条告警在任何策略下都不会进通知队列，负例就红不了。 */
const NEW_ALERT = {
  key: 'q1', name: '静默时段内的新告警', service: 'marguerite-site', severity: 'page',
  env: 'prod', region: 'prod', root_cause: '18800 连不上', runbook: '', owner: 'noah',
  created_at: ISO, acknowledged_at: null, suppressed_count: 0,
  delivered_via: 'email', delivery_reason: 'SENT',
};

/* 静默时段内让下一轮轮询看到一条新告警：只换 /extension/status 与 /alerts 的应答，
 * 其余请求照旧走桩；window.__newAlert 为假时完全不介入。
 * 注意：本函数会被序列化后注入页面，**不得**引用外层作用域的任何变量。 */
function installNewAlert(alert) {
  window.__newAlert = false;
  const base = window.fetch;
  const copy = () => JSON.parse(JSON.stringify(alert));
  window.fetch = async (url, init) => {
    const u = String(url);
    if (!window.__newAlert) return base(url, init);
    if (u.endsWith('/extension/status')) {
      return {
        ok: true,
        status: 200,
        json: async () => ({
          kill_switch_mode: 'auto', defense_effective_mode: 'auto',
          alerts_unacknowledged: 1, due_escalations: 0, mail_delivers: false,
          device_id: 'dev-test', recent_alerts: [copy()], timeline: [],
        }),
      };
    }
    if (u.endsWith('/alerts')) {
      return {
        ok: true,
        status: 200,
        json: async () => ({
          alerts: [copy()], due_escalations: [], abnormal_timeline: [], false_positive_log: [],
        }),
      };
    }
    return base(url, init);
  };
}

/* ---------- 驱动辅助 ---------- */
let lastStub = null;
const track = (stub) => { lastStub = stub; return stub; };

async function openWith(page, url) {
  await page.addInitScript(extraStubs, (lastStub && lastStub.extra) || {});
  await page.goto(url, { waitUntil: 'load' });
}

async function clickIfExists(page, selector) {
  const handle = await page.$(selector);
  if (!handle) return false;
  if (!(await handle.isVisible())) return false;
  await handle.click();
  return true;
}

const WRITE_URL_HINTS = ['acknowledge', 'false-positive', 'kill-switch', 'escalate-due', '/actions/write', 'cleanup'];

/* ---------- 场景：原有三页 ---------- */
async function runSide(page, t) {
  await page.waitForTimeout(900);

  await t.expect('legacyTokenRemovedFromDisk', () =>
    page.evaluate(() => !('sb.tokenLocal' in window.__store.local)));
  await t.expect('legacyTokenInSession', () =>
    page.evaluate(() => window.__store.session['sb.sessionToken'] === 'legacy-token'));
  await t.expect('deviceLineShowsMigration', async () =>
    (await page.textContent('#deviceLine')).includes('旧版落盘副本已删除'));

  // 告警列表在「审批记录」页签里，先切过去。
  await page.click('.tab[data-view="approvals"]');
  await page.waitForTimeout(250);
  await t.expect('alertItems', async () =>
    (await page.$$eval('#alertList .item', (els) => els.length)) === 2);
  await t.expect('itemsHaveKey', () =>
    page.$$eval('#alertList .item', (els) => els.every((e) => e.getAttribute('data-key'))));

  await page.click('#alertList .item[data-key="k1"] .t');
  await page.waitForTimeout(400);
  const detailText = await page.textContent('#alertDetail');
  await t.expect('detailVisible', () => page.isVisible('#alertDetail'));
  await t.expect('listHiddenWhileDetailOpen', async () => !(await page.isVisible('#alertList')));
  await t.expect('detailHasRunbook', () => detailText.includes('systemctl status'));
  await t.expect('detailSameRoot', () => detailText.includes('同根因历史（1）'));
  await t.expect('detailTimeline', () => detailText.includes('探针连续 3 次 ConnectionRefused'));
  await t.expect('detailFalsePositive', () => detailText.includes('误报记录（1）'));
  await t.expect('detailDelivery', () => detailText.includes('压制 2 次'));
  const detailRows = await readContrast(page, [
    '.detail__head b', '.detail__meta', '.detail__sec > b', '.detail__sec p', '.detail .mini',
  ]);
  logContrast('superbrain/detail', detailRows);
  await t.record('contrastDetailAtLeastAA',
    detailRows.length === 5 && detailRows.every((r) => r.ratio >= CONTRAST_MIN),
    `rows=${detailRows.length} 不达标=${JSON.stringify(detailRows.filter((r) => r.ratio < CONTRAST_MIN))}`);
  await t.shot(page, 'sb-admin-detail.png');

  await page.click('#alertDetail [data-diagnose]');
  await page.waitForTimeout(400);
  const diagText = await page.textContent('#diagBox');
  await t.expect('diagnoseVerdict', () => diagText.includes('已确诊'));
  await t.expect('diagnoseSteps', () => diagText.includes('journalctl'));
  await t.expect('diagnoseWentThroughBridge', () =>
    page.evaluate(() => window.__bridgeCalls.some((m) => m.type === 'sb:page-diagnose')));

  await page.click('#alertDetail [data-detail-back]');
  await page.waitForTimeout(250);
  await t.expect('backRestoresList', async () =>
    (await page.isVisible('#alertList')) && !(await page.isVisible('#alertDetail')));

  // 记住开关在「设置」页签：开 → 落盘；关 → 立刻删盘上副本。
  // 开关本体是 label 里的 <i>（input 被 CSS 隐藏），所以点 label。
  await page.click('.tab[data-view="settings"]');
  await page.waitForTimeout(200);
  await t.shot(page, 'sb-admin-settings.png');
  await page.click('label.switch-line:has(#persistToken)');
  await page.waitForTimeout(250);
  await t.expect('persistOnChecked', () => page.isChecked('#persistToken'));
  await t.expect('persistOnWritesLocal', () => page.evaluate(() =>
    window.__store.local['sb.tokenLocal'] === 'legacy-token' && window.__store.local['sb.persistToken'] === true));
  await page.click('label.switch-line:has(#persistToken)');
  await page.waitForTimeout(250);
  await t.expect('persistOffUnchecked', async () => !(await page.isChecked('#persistToken')));
  await t.expect('persistOffRemovesLocal', () => page.evaluate(() =>
    !('sb.tokenLocal' in window.__store.local) && window.__store.local['sb.persistToken'] === false));
  await t.expect('tokenStillInSessionAfterToggle', () => page.evaluate(() =>
    window.__store.session['sb.sessionToken'] === 'legacy-token'));

  // 待升级列表
  await page.click('.tab[data-view="approvals"]');
  await page.waitForTimeout(300);
  await t.expect('dueItems', async () =>
    (await page.$$eval('#dueList .item', (els) => els.length)) === 2);
  await t.expect('dueItemKey', async () =>
    (await page.$eval('#dueList .item', (el) => el.getAttribute('data-key'))) === 'k2');
  await page.click('#dueList .item[data-key="k2"] .t');
  await page.waitForTimeout(400);
  await t.expect('dueOpensDetail', async () =>
    (await page.isVisible('#alertDetail')) &&
    (await page.textContent('#alertDetail')).includes('网关延迟升高'));
  await page.click('#alertDetail [data-detail-back]');
  await page.waitForTimeout(250);

  // 立即升级扫描
  await page.click('#escalateBtn');
  await page.waitForTimeout(500);
  await t.expect('escalateViaBridge', () =>
    page.evaluate(() => window.__bridgeCalls.some((m) => m.type === 'sb:page-escalate-due')));
  await t.expect('escalateResult', async () =>
    (await page.textContent('#escalateBox')).includes('已扫描 2 条'));

  // 18.4：已发出与未发出分别如实回显；未发出必须带原因，且不得显示成「已发出」。
  const escItems = await page.$$eval('#escalateBox li', (els) => els.map((e) => e.textContent));
  await t.expect('escalateEchoesDelivered', () => {
    const hit = escItems.find((line) => line.includes('k2'));
    return Boolean(hit) && hit.includes('已发出') && !hit.includes('未发出');
  });
  await t.expect('escalateEchoesUndeliveredWithReason', () => {
    const hit = escItems.find((line) => line.includes('k9'));
    return Boolean(hit) && hit.includes('邮件通道被限流，本次未发出') && !hit.includes('已发出');
  });

  // 系统体检三张卡
  await page.click('.tab[data-view="system"]');
  await page.waitForTimeout(700);
  await t.expect('systemNote', async () => (await page.textContent('#sysNote')).includes('只读体检'));
  await t.expect('maintenanceCard', async () => (await page.textContent('#cardMaintenance')).includes('disk'));
  await t.expect('integrityCard', async () => (await page.textContent('#cardIntegrity')).includes('有 1 处差异'));
  await t.expect('agentsCard', async () => (await page.textContent('#cardAgents')).includes('平台运维'));
  await t.expect('versionLine', async () => (await page.textContent('#sysVersion')).includes('abc123def456'));
  const systemRows = await readContrast(page, [
    '.sys-note', '.sys-version', '.kv span', '.kv b', '.agent__head b', '.agent__duty', '.tag', '.diff li',
  ]);
  logContrast('superbrain/system', systemRows);
  await t.expect('contrastSystemAtLeastAA', () =>
    systemRows.length === 8 && systemRows.every((r) => r.ratio >= CONTRAST_MIN),
    JSON.stringify(systemRows.filter((r) => r.ratio < CONTRAST_MIN)));
  await t.shot(page, 'sb-admin-system.png');

  // 18.3：待升级清单与 /status 计数同源——同一轮刷新里把响应读回来逐字段对账。
  // 桩侧两处都从 dueSource() 这一个数组推导，所以「计数 = 清单条数、key 集合一致」
  // 检验的是真实同源，而不是两个独立桩碰巧一致（反例见 due-source 故障注入）。
  await page.click('.tab[data-view="approvals"]');
  await page.waitForTimeout(250);
  await page.evaluate(() => {
    window.__respLog = [];
    const base = window.fetch;
    window.fetch = async (url, init) => {
      const res = await base(url, init);
      const u = String(url);
      if (u.endsWith('/extension/status') || u.endsWith('/alerts')) {
        let body = null;
        try { body = await res.json(); } catch (err) { body = null; }
        window.__respLog.push({ url: u, body });
      }
      return res;
    };
  });
  await page.click('#refreshBtn');
  await page.waitForTimeout(800);
  const round = await page.evaluate(() => window.__respLog.slice());
  const statusHits = round.filter((r) => r.url.endsWith('/extension/status'));
  const alertsHits = round.filter((r) => r.url.endsWith('/alerts'));
  const statusDue = statusHits.length === 1 && statusHits[0].body
    ? statusHits[0].body.due_escalations : null;
  const alertsDue = alertsHits.length === 1 && alertsHits[0].body
    && Array.isArray(alertsHits[0].body.due_escalations) ? alertsHits[0].body.due_escalations : [];
  const domDueKeys = await page.$$eval('#dueList .item', (els) => els.map((e) => e.getAttribute('data-key')));
  const sumDue = await page.textContent('#sumDue');
  await t.expect('dueCountFromSameRoundStatus', () =>
    statusHits.length === 1 && alertsHits.length === 1
    && typeof statusDue === 'number'
    && Number(sumDue) === statusDue
    && domDueKeys.length === statusDue);
  await t.expect('dueKeysFromSameRoundResponse', () =>
    alertsDue.length === domDueKeys.length
    && alertsDue.every((a, i) => (a.key || a.dedupKey || '') === domDueKeys[i]));
}

async function runLocked(page, t) {
  // 没有管理台标签页：三张卡必须如实说读不到，版本仍然显示。
  await page.waitForTimeout(700);
  await page.click('.tab[data-view="system"]');
  await page.waitForTimeout(700);
  await t.expect('lockedNote', async () => (await page.textContent('#sysNote')).includes('只认 owner 会话'));
  await t.expect('lockedCards', async () => (await page.textContent('#cardMaintenance')).includes('读不到'));
  await t.expect('lockedVersionStillShows', async () =>
    (await page.textContent('#sysVersion')).includes('abc123def456'));
}

async function runOptions(page, t) {
  await page.waitForTimeout(500);
  await page.fill('#tokenInput', 'fresh-token');
  await page.click('#saveToken');
  await page.waitForTimeout(250);
  await t.expect('optionsSaveWithoutPersistKeepsOffDisk', () => page.evaluate(() =>
    !('sb.tokenLocal' in window.__store.local) && window.__store.session['sb.sessionToken'] === 'fresh-token'));
  await t.expect('optionsLineSaysSessionOnly', async () =>
    (await page.textContent('#deviceLine')).includes('仅本次会话有效'));
  await page.click('label.switch-line:has(#persistToken)');
  await page.click('#saveToken');
  await page.waitForTimeout(250);
  await t.expect('optionsSaveWithPersistWritesLocal', () => page.evaluate(() =>
    window.__store.local['sb.tokenLocal'] === 'fresh-token' && window.__store.local['sb.persistToken'] === true));

  // 第三态：断开必须把磁盘副本与会话副本一起清掉。
  await page.click('#clearToken');
  await page.waitForTimeout(300);
  await t.expect('optionsClearRemovesDiskAndSession', () => page.evaluate(() =>
    !('sb.tokenLocal' in window.__store.local)
    && window.__store.local['sb.persistToken'] === false
    && !('sb.sessionToken' in window.__store.session)));
  await t.expect('optionsClearLineSaysDisconnected', async () =>
    (await page.textContent('#deviceLine')).includes('已断开'));
}

/* 回执五字段（动作 / 对象 / 时间 / 操作人 / 结果）逐字段读出来：
 * 标签必须在、值不许为空。标签按当前词条表取，断言不写死中文。
 * 注意：本函数会被序列化后注入页面，**不得**引用外层作用域的任何变量。 */
function probeReceipt(args) {
  const node = document.querySelector(args.selector);
  if (!node) return null;
  const labels = args.labels;
  const rows = Array.from(node.querySelectorAll('.d')).map((d) => d.textContent);
  const pick = (label) => {
    const row = rows.find((r) => r.startsWith(label));
    return row ? row.slice(label.length).trim() : '';
  };
  const title = node.querySelector('.t');
  return {
    action: title ? title.textContent.trim() : '',
    target: pick(labels.target),
    time: pick(labels.time),
    actor: pick(labels.actor),
    result: pick(labels.result),
    missingLabels: ['target', 'time', 'actor', 'result']
      .filter((k) => !rows.some((r) => r.startsWith(labels[k]))),
  };
}

/* ---------- 场景：四类动作回执 + 失败重试 + 刷新后仍在 ---------- */
async function runReceipts(page, t) {
  page.on('dialog', (dialog) => dialog.accept());
  await page.waitForTimeout(800);

  await page.click('.tab[data-view="approvals"]');
  await page.waitForTimeout(300);

  /* 18.5：四类回执各自字段级断言「动作 / 对象 / 时间 / 操作人 / 结果」五项存在且非空。 */
  const labels = await page.evaluate(() => ({
    target: window.SB_I18N.t('receipt.target'),
    time: window.SB_I18N.t('receipt.time'),
    actor: window.SB_I18N.t('receipt.actor'),
    result: window.SB_I18N.t('receipt.result'),
  }));
  const assertFiveFields = async (name, selector) => {
    const fields = await page.evaluate(probeReceipt, { selector, labels });
    const ok = Boolean(fields)
      && fields.missingLabels.length === 0
      && ['action', 'target', 'time', 'actor', 'result']
        .every((k) => typeof fields[k] === 'string' && fields[k] !== '');
    return t.record(name, ok, `实际=${JSON.stringify(fields)}`);
  };

  // 1) 确认告警
  await page.click('#alertList .item[data-key="k1"] [data-ack]');
  await page.waitForTimeout(500);
  await t.expect('receiptAckResultOk', async () =>
    Boolean(await page.$('#receiptList .receipt[data-action="ack"][data-result="ok"]')));
  await assertFiveFields('receiptAckFields',
    '#receiptList .receipt[data-action="ack"][data-result="ok"]');

  // 2) 标记误报（走二次确认）
  await page.click('#alertList .item[data-key="k1"] [data-fp]');
  await page.waitForTimeout(500);
  await t.expect('receiptFalsePositiveOk', async () =>
    Boolean(await page.$('#receiptList .receipt[data-action="false-positive"][data-result="ok"]')));
  await assertFiveFields('receiptFalsePositiveFields',
    '#receiptList .receipt[data-action="false-positive"][data-result="ok"]');

  // 3) kill-switch（设置页）
  await page.click('.tab[data-view="settings"]');
  await page.waitForTimeout(200);
  await page.click('#ksOn');
  await page.waitForTimeout(500);
  await t.expect('receiptKillSwitchOk', async () =>
    Boolean(await page.$('#receiptList .receipt[data-action="kill-switch-stop"][data-result="ok"]')));
  await assertFiveFields('receiptKillSwitchFields',
    '#receiptList .receipt[data-action="kill-switch-stop"][data-result="ok"]');

  // 4) 升级扫描：先让页面桥失败一次，看回执给不给原因与「重试」。
  await page.click('.tab[data-view="approvals"]');
  await page.waitForTimeout(200);
  await page.evaluate(() => {
    window.__bridgeFault = { 'sb:page-escalate-due': { failTimes: 1 } };
  });
  await page.click('#escalateBtn');
  await page.waitForTimeout(500);
  const failedText = await page.textContent('#receiptList .receipt[data-action="escalate"]');
  await t.expect('receiptFailureShowsRetry', async () =>
    Boolean(await page.$('#receiptList .receipt[data-action="escalate"][data-result="failed"] [data-retry]')) &&
    failedText.includes('原因：'));

  // 重试：复用同一对象，不新增第二条回执。
  await page.evaluate(() => { window.__bridgeFault = null; });
  await page.click('#receiptList .receipt[data-action="escalate"] [data-retry]');
  await page.waitForTimeout(600);
  await t.expect('receiptRetryReusesSameEntry', async () => {
    const count = await page.$$eval('#receiptList .receipt[data-action="escalate"]', (els) => els.length);
    const text = await page.textContent('#receiptList .receipt[data-action="escalate"]');
    return count === 1 && text.includes('第 2 次') && text.includes('已执行');
  });
  await assertFiveFields('receiptEscalateFields',
    '#receiptList .receipt[data-action="escalate"][data-result="ok"]');

  // 刷新后回执仍在（storage 桩跨刷新续上）。
  await page.reload({ waitUntil: 'load' });
  await page.waitForTimeout(700);
  await page.click('.tab[data-view="approvals"]');
  await page.waitForTimeout(300);
  await t.expect('receiptsSurviveReload', async () => {
    const count = await page.$$eval('#receiptList .receipt', (els) => els.length);
    const actions = await page.$$eval('#receiptList .receipt', (els) => els.map((e) => e.getAttribute('data-action')));
    return count === 4 && ['ack', 'false-positive', 'kill-switch-stop', 'escalate'].every((a) => actions.includes(a));
  });

  // token 三态里的默认态：只走会话存储，全程磁盘上不出现 token 副本。
  await t.expect('tokenDefaultNoDiskCopy', () => page.evaluate(() =>
    !('sb.tokenLocal' in window.__store.local)
    && window.__store.local['sb.persistToken'] === undefined
    && window.__store.session['sb.sessionToken'] === 'tok'));
}

/* ---------- 场景：回执条数上限 ---------- */
async function runReceiptCap(page, t) {
  await page.waitForTimeout(700);
  await page.click('.tab[data-view="approvals"]');
  await page.waitForTimeout(250);
  await t.expect('receiptsCappedAtLimit', async () =>
    (await page.$$eval('#receiptList .receipt', (els) => els.length)) === 20);
  await t.expect('receiptsKeepNewest', async () =>
    (await page.$eval('#receiptList .receipt', (el) => el.getAttribute('data-receipt'))) === 'seed-24');
}

/* ---------- 场景：kill-switch 走管理台登录态（无 token + 有管理台标签页） ---------- */
async function runKillSwitchBridge(page, t) {
  page.on('dialog', (dialog) => dialog.accept());
  await page.waitForTimeout(800);

  await t.expect('ksBridgeNoToken', () => page.evaluate(() =>
    !('sb.sessionToken' in window.__store.session)
    && !('sb.tokenLocal' in window.__store.local)));
  await t.expect('ksBridgePanelSaysSession', async () =>
    (await page.textContent('#authLine')).includes('管理台登录态'));

  await page.click('.tab[data-view="settings"]');
  await page.waitForTimeout(200);
  await page.click('#ksOn');
  await page.waitForTimeout(700);

  await t.expect('ksBridgeWentThroughPageBridge', () => page.evaluate(() =>
    window.__bridgeCalls.some((m) => m.type === 'sb:page-kill-switch' && m.on === true)));
  // 无 token 就不许有任何带 token 的直连写请求：只看桥消息发出、没有任何动作类直连 URL。
  await t.expect('ksBridgeNoDirectApiWrite', () => page.evaluate((hints) =>
    (window.__fetches || []).every((u) => !hints.some((h) => String(u).includes(h))), WRITE_URL_HINTS));
  await t.expect('ksBridgeReceiptOk', async () =>
    Boolean(await page.$('#receiptList .receipt[data-action="kill-switch-stop"][data-result="ok"]')));
  await t.expect('ksBridgeReceiptActorIsSession', async () =>
    (await page.textContent('#receiptList .receipt[data-action="kill-switch-stop"]')).includes('管理台登录态'));
}

/* ---------- 场景：kill-switch 在锁定态（无 token + 无管理台标签页） ---------- */
async function runKillSwitchLocked(page, t) {
  page.on('dialog', (dialog) => dialog.accept());
  await page.waitForTimeout(800);
  await page.click('.tab[data-view="settings"]');
  await page.waitForTimeout(200);
  await page.click('#ksOn');
  await page.waitForTimeout(700);

  await t.expect('ksLockedStateLine', async () => {
    const line = await page.textContent('#stateText');
    return line.includes('页面桥不可用') && !line.includes('已连接');
  });
  await t.expect('ksLockedSaysNoAdminTab', async () =>
    (await page.textContent('#errBox')).includes('浏览器里没有管理台标签页'));
  await t.expect('ksLockedReceiptFailed', async () =>
    Boolean(await page.$('#receiptList .receipt[data-action="kill-switch-stop"][data-result="failed"]')) &&
    (await page.textContent('#receiptList .receipt[data-action="kill-switch-stop"]')).includes('原因：'));
  // 锁定态下一个写请求都不许发出去：既没有桥消息，也没有任何动作类直连 URL。
  await t.expect('ksLockedZeroWrites', () => page.evaluate((hints) =>
    !(window.__bridgeCalls || []).some((m) => m.type === 'sb:page-kill-switch')
    && (window.__fetches || []).every((u) => !hints.some((h) => String(u).includes(h))), WRITE_URL_HINTS));
}

/* ---------- 场景：静默时段内侧栏状态仍如实更新 ---------- */
async function runQuietSide(page, t) {
  await page.waitForTimeout(900);
  await t.expect('quietSideStartsCalm', async () => {
    const line = await page.textContent('#stateText');
    return line.includes('已连接') && !line.includes('待处理');
  });

  // 后台脚本负责角标与桌面通知：静默时段只压通知，不压状态与角标。
  await page.addScriptTag({ path: BACKGROUND });
  await page.waitForTimeout(700);
  await t.expect('quietSideBadgeEmptyBefore', () => page.evaluate(() =>
    window.__badges.length >= 1 && window.__badges[0] === ''));

  // 静默时段内出现一条新告警：心跳轮询（后台）与侧栏刷新都必须如实更新。
  await page.evaluate(() => { window.__newAlert = true; });
  await page.evaluate(() => (window.__alarmListeners || []).forEach((fn) => fn({ name: 'sb-heartbeat' })));
  await page.waitForTimeout(700);
  await page.click('.tab[data-view="approvals"]');
  await page.waitForTimeout(200);
  await page.click('#refreshBtn');
  await page.waitForTimeout(800);

  await t.expect('quietSideNoNotification', () => page.evaluate(() =>
    window.__notifications.length === 0));
  await t.expect('quietSideBadgeStillUpdates', () => page.evaluate(() =>
    window.__badges[window.__badges.length - 1] === '1'));
  await t.expect('quietSideStateLineUpdates', async () =>
    (await page.textContent('#stateText')).includes('1 条待处理'));
  await t.expect('quietSideAlertRendered', async () =>
    Boolean(await page.$('#alertList .item[data-key="q1"]')));
}

/* ---------- 场景：对话动作卡 ---------- */
async function runChatActions(page, t) {
  page.on('dialog', (dialog) => dialog.accept());
  await page.waitForTimeout(700);

  await page.fill('#chatInput', '现在哪块不对？');
  await page.click('#sendBtn');
  await page.waitForTimeout(600);

  await t.expect('chatActionCards', async () =>
    (await page.$$eval('#thread .act-card', (els) => els.length)) === 3);
  await t.expect('chatUnknownActionIgnored', async () =>
    (await page.$$eval('#thread .act-card[data-type="rm_rf"]', (els) => els.length)) === 0 &&
    !(await page.textContent('#thread')).includes('删库'));
  await t.expect('chatReadCardLabel', async () => {
    const card = await page.$('#thread .act-card[data-type="run_probe"]');
    if (!card) return false;
    const text = await card.textContent();
    return text.includes('只读') && text.includes('跑一轮探针');
  });
  await t.expect('chatWriteCardPending', async () => {
    const cards = await page.$$eval('#thread .act-card[data-kind="write"]', (els) => els.map((e) => ({
      state: e.getAttribute('data-state'),
      text: e.textContent,
    })));
    return cards.length === 2 &&
      cards.every((c) => c.state === 'pending' && c.text.includes('待批') && c.text.includes('影响范围：'));
  });
  await t.expect('noWriteBeforeConfirm', () => page.evaluate((hints) => {
    const bridgeWrites = Object.keys(window.__bridgeCounts || {}).filter(
      (type) => type === 'sb:page-action-write' || type === 'sb:page-ack' ||
        type === 'sb:page-false-positive' || type === 'sb:page-kill-switch' ||
        type === 'sb:page-escalate-due');
    const fetchWrites = (window.__fetches || []).filter((u) => hints.some((h) => String(u).includes(h)));
    return bridgeWrites.length === 0 && fetchWrites.length === 0;
  }, WRITE_URL_HINTS));

  // 只读动作：点击后由扩展执行，并把真实结果回填对话。
  await clickIfExists(page, '#thread .act-card[data-type="run_probe"] [data-card-run]');
  await page.waitForTimeout(600);
  await t.expect('readWentThroughBridge', () => page.evaluate(() => (window.__bridgeCounts || {})['sb:page-action-read'] === 1));
  await t.expect('readResultBackfilled', async () => {
    const node = await page.$('#thread .msg.result[data-action="run_probe"]');
    if (!node) return false;
    const text = await node.textContent();
    return text.includes('扩展实测') && text.includes('18800 可连接') && text.includes('18790 连不上');
  });
  await t.expect('readResultNotModelText', async () => {
    const modelText = await page.$$eval('#thread .msg.ai', (els) => els.map((e) => e.textContent).join('|'));
    return !modelText.includes('18800 可连接');
  });
  await t.expect('noWriteAfterReadAction', () => page.evaluate(() => !(window.__bridgeCounts || {})['sb:page-action-write']));

  // 写动作：取消的那张不发任何请求。
  await clickIfExists(page, '#thread .act-card[data-type="stop_defense"] [data-card-cancel]');
  await page.waitForTimeout(300);
  await t.expect('writeCancelSendsNothing', () => page.evaluate(() =>
    !(window.__bridgeCounts || {})['sb:page-action-write'] &&
    (window.__bridgeCounts || {})['sb:page-kill-switch'] === undefined));

  // 写动作：人工确认之后才发请求，并且回执里带外部副作用证据。
  await clickIfExists(page, '#thread .act-card[data-type="ack_alert"] [data-card-confirm]');
  await page.waitForTimeout(700);
  await t.expect('writeAfterConfirmOnly', () => page.evaluate(() => (window.__bridgeCounts || {})['sb:page-action-write'] === 1));
  await t.expect('writeReceiptEvidence', async () => {
    const node = await page.$('#receiptList .receipt[data-action="write:ack_alert"][data-result="ok"]');
    if (!node) return false;
    const text = await node.textContent();
    return text.includes('已执行') && text.includes('确认时间');
  });

  // 回复结构化渲染：首行「结论短语 —」加粗、连续「- 」行合成列表、「下一步：」独立动作行；
  // 用户自己的气泡保持纯文本（富渲染只作用于 AI 回复）。
  const richInfo = await page.evaluate(() => {
    const ai = Array.from(document.querySelectorAll('#thread .msg.ai'));
    const last = ai[ai.length - 1];
    if (!last) return { n: 0 };
    const b = last.querySelector('b');
    return {
      n: ai.length, cls: String(last.className),
      html: last.innerHTML.slice(0, 200),
      b: b ? b.textContent : null,
      lis: last.querySelectorAll('ul li').length,
      next: Boolean(last.querySelector('.next')),
    };
  });
  await t.expectEq('chatRichStructure',
    [richInfo.cls, richInfo.b, richInfo.lis, richInfo.next],
    ['msg ai rich', '结论', 2, true]);
  await t.expect('chatMeBubbleStaysPlain', () => page.evaluate(() => {
    const me = document.querySelector('#thread .msg.me');
    return Boolean(me) && !me.classList.contains('rich') && me.textContent === '现在哪块不对？';
  }));

  await t.expect('chatSourcesRendered', async () => {
    const hrefs = await page.$$eval('#thread .src [data-src]', (els) => els.map((e) => e.getAttribute('data-src')));
    return hrefs.length === 2
      && hrefs[0] === '/admin/?view=guardian'
      && hrefs[1] === '/admin/guardian.html';
  });
  await clickIfExists(page, '#thread .src [data-src="/admin/?view=guardian"]');
  await clickIfExists(page, '#thread .src [data-src="/admin/guardian.html"]');
  await t.expect('chatSourceOpensSiteEntry', () => page.evaluate(() =>
    (window.__opened || []).includes('https://marguerite.gxggm.com/admin/?view=guardian')
    && (window.__opened || []).includes('https://marguerite.gxggm.com/admin/guardian.html')));
}

/* ---------- 场景：闲聊与编造数字不挂来源 ---------- */
async function runChatNoSources(page, t) {
  await page.waitForTimeout(700);

  const srcCount = () => page.$$eval('#thread .src [data-src]', (els) => els.length);
  const lastReply = () => page.evaluate(() => {
    const ai = Array.from(document.querySelectorAll('#thread .msg.ai'));
    return ai.length ? ai[ai.length - 1].textContent : '';
  });

  // 闲聊：服务端按「实际引用」给空数组 → 一个来源入口都不许渲染。
  await page.fill('#chatInput', '你好');
  await page.click('#sendBtn');
  await page.waitForTimeout(600);
  await t.expect('chatNoSourcesForChitchat', async () =>
    (await srcCount()) === 0 && (await lastReply()).includes('你好，我在'),
    `src=${await srcCount()} reply=${await lastReply()}`);

  // 编造的数字：快照里未确认告警是 2，回复写 5 条 → 服务端给空数组 → 这一轮不许新增来源。
  const before = await srcCount();
  await page.evaluate((body) => {
    window.__fault = { suffix: '/agent/chat', status: 200, body };
  }, { reply: '未确认告警 5 条，我先看看。', actions: [], sources: [], at: ISO });
  await page.fill('#chatInput', '现在有几条未确认告警？');
  await page.click('#sendBtn');
  await page.waitForTimeout(600);
  await t.expect('chatNoSourcesForFabricatedNumber', async () =>
    (await srcCount()) === before && (await lastReply()).includes('未确认告警 5 条'),
    `src=${await srcCount()} before=${before} reply=${await lastReply()}`);
}

/* ---------- 场景：清理写动作卡的审批身份 ---------- */
async function runChatCleanup(page, t) {
  const dialogs = [];
  page.on('dialog', async (dialog) => { dialogs.push(dialog.message()); await dialog.accept(); });
  await page.waitForTimeout(700);

  await page.fill('#chatInput', '临时目录能清吗？');
  await page.click('#sendBtn');
  await page.waitForTimeout(600);

  await t.expect('cleanupCardPending', async () => {
    const card = await page.$('#thread .act-card[data-type="cleanup"]');
    if (!card) return false;
    const text = await card.textContent();
    return text.includes('待批') && text.includes('影响范围：');
  });
  await t.expect('cleanupCardSaysOwnerApproves', async () => {
    const card = await page.$('#thread .act-card[data-type="cleanup"]');
    if (!card) return false;
    const text = await card.textContent();
    return text.includes('由当前登录的 owner 身份审批') && !text.includes('以 Noah 名义');
  });
  await t.expect('cleanupNoWriteBeforeConfirm', () => page.evaluate(() =>
    !(window.__bridgeCounts || {})['sb:page-action-write']));

  await clickIfExists(page, '#thread .act-card[data-type="cleanup"] [data-card-confirm]');
  await page.waitForTimeout(700);

  await t.expect('cleanupConfirmTipIsOwnerIdentity', () =>
    dialogs.length === 1 &&
    dialogs[0].includes('当前登录的 owner 身份审批') &&
    !dialogs[0].includes('以 Noah 名义'));
  await t.expect('cleanupWriteOmitsApprovedBy', () => page.evaluate(() => {
    const calls = (window.__bridgeCalls || []).filter((m) => m && m.type === 'sb:page-action-write');
    return calls.length === 1 && calls.every((m) => !('approvedBy' in m));
  }));
}

/* ---------- 场景：生成可停止 ---------- */
async function runStopGeneration(page, t) {
  await page.waitForTimeout(600);
  await page.fill('#chatInput', '现在哪块不对？');
  await page.click('#sendBtn');
  await page.waitForTimeout(350);

  await t.expect('stopButtonShown', () => page.isVisible('#stopBtn'));
  await t.expect('stopPendingBubbleShown', async () =>
    (await page.textContent('#thread')).includes('…'));

  await clickIfExists(page, '#stopBtn');
  await page.waitForTimeout(400);

  await t.expect('stoppedRemovesPendingBubble', () => page.evaluate(() =>
    ![...document.querySelectorAll('#thread .msg.ai')].some((e) => e.textContent.trim() === '…')));
  await t.expect('stoppedKeepsThread', async () =>
    (await page.textContent('#thread')).includes('现在哪块不对？'));
  await t.expect('stoppedInputEnabled', () => page.evaluate(() => !document.getElementById('chatInput').disabled));
  await t.expect('stoppedNoteShown', async () =>
    (await page.textContent('#thread')).includes('已停止生成'));
  await t.expect('stoppedNoReplyBubble', async () =>
    !(await page.textContent('#thread')).includes('稍等，我看看'));
  await t.expect('stoppedRequestAborted', () => page.evaluate(() => (window.__aborts || []).length === 1));
}

/* ---------- 场景：7 级错误分级 ---------- */
const ERROR_CASES = [
  { name: 'errorLevelUnauthenticated', level: 'unauthenticated', title: '未登录',
    fault: { suffix: '/alerts/digest', status: 401, body: { code: 'UNAUTHORIZED', error: '需要有效 Bearer token' } } },
  { name: 'errorLevelForbidden', level: 'forbidden', title: '无权限',
    fault: { suffix: '/alerts/digest', status: 403, body: { code: 'TOKEN_SCOPE_FORBIDDEN', error: '这条 token 没有动作权限' } } },
  { name: 'errorLevelNetwork', level: 'network', title: '网络不可达',
    fault: { suffix: '/alerts/digest', throw: true } },
  { name: 'errorLevelRatelimit', level: 'ratelimit', title: '操作太频繁',
    fault: { suffix: '/alerts/digest', status: 429, body: { code: 'RATE_LIMITED', error: '问得太快了' } } },
  { name: 'errorLevelModel', level: 'model', title: '模型不可用',
    fault: { suffix: '/alerts/digest', status: 503, body: { code: 'MODEL_NOT_CONFIGURED', error: '超脑还没接上模型' } } },
  { name: 'errorLevelServer', level: 'server', title: '服务端错误',
    fault: { suffix: '/alerts/digest', status: 500, body: { code: 'HTTP_ERROR', error: 'boom' } } },
];
const BRIDGE_LEVEL_TITLE = '页面桥不可用';

async function runErrors(page, t) {
  await page.waitForTimeout(700);
  await page.click('.tab[data-view="approvals"]');
  await page.waitForTimeout(250);

  const override = (lastStub && lastStub.extra && lastStub.extra.errorOverride) || null;
  const collected = [];
  for (const item of ERROR_CASES) {
    const fault = override || item.fault;
    await page.evaluate((f) => { window.__fault = f; }, fault);
    await page.click('#digestBtn');
    await page.waitForTimeout(350);
    const card = await page.$('#digestBox .err-card');
    const level = card ? await card.getAttribute('data-level') : '';
    const title = card ? (await page.textContent('#digestBox .err-card__title')) : '';
    const text = card ? (await page.textContent('#digestBox .err-card__text')) : '';
    const entry = card ? Boolean(await page.$('#digestBox .err-card [data-err-open], #digestBox .err-card [data-err-retry]')) : false;
    collected.push({ title, text, entry, level });
    await t.expect(item.name, () => level === item.level && title.trim() === item.title);
  }

  await t.expect('errorLevelsDistinctTexts', () => {
    const titles = collected.map((c) => c.title.trim());
    const texts = collected.map((c) => c.text.trim());
    return new Set(titles).size === titles.length &&
      new Set(texts).size === texts.length &&
      !titles.includes(BRIDGE_LEVEL_TITLE);
  });
  await t.expect('errorEntriesPresent', () => collected.every((c) => c.entry === true));

  const errRows = await readContrast(page, [
    '.err-card__title', '.err-card__text', '.err-card .mini', '.section-title', '.metric span',
  ]);
  logContrast('superbrain/errors', errRows);
  await t.expect('contrastErrorCardAtLeastAA', () =>
    errRows.length === 5 && errRows.every((r) => r.ratio >= CONTRAST_MIN),
    JSON.stringify(errRows.filter((r) => r.ratio < CONTRAST_MIN)));
}

async function runErrorsBridge(page, t) {
  await page.waitForTimeout(700);
  await page.click('.tab[data-view="approvals"]');
  await page.waitForTimeout(250);
  const card = await page.$('#errBox[data-level="bridge"]');
  await t.expect('errorLevelBridge', async () =>
    Boolean(card) && (await page.textContent('#errBox .err-card__title')).trim() === BRIDGE_LEVEL_TITLE);
  await t.expect('errorBridgeHasEntry', async () =>
    Boolean(await page.$('#errBox [data-err-open]')));
  await t.expect('errorBridgeTextIsNotGeneric', async () => {
    const text = await page.textContent('#errBox .err-card__text');
    return !text.includes('刷新一下页面再试') && text.includes('管理台');
  });
}

/* ---------- 场景：离线态 ---------- */
async function runOffline(page, t) {
  await page.waitForTimeout(800);
  await page.click('.tab[data-view="approvals"]');
  await page.waitForTimeout(300);

  const stateLine = await page.textContent('#stateText');
  await t.expect('offlineStateLine', () =>
    stateLine.includes('离线') && /数据为 \d+ 分钟前/.test(stateLine) && !stateLine.includes('已连接'));
  await t.expect('offlineKeepsLastKnown', async () =>
    (await page.$$eval('#alertList .item', (els) => els.length)) === 2);
  await t.expect('offlineErrorCard', async () =>
    Boolean(await page.$('#errBox[data-level="network"]')) &&
    Boolean(await page.$('#errBox [data-err-retry]')));
  await t.expect('offlineFootNote', async () =>
    (await page.textContent('#footNote')).includes('最后同步'));

  const offlineRows = await readContrast(page, [
    '.state.is-bad', '.foot', '.err-card__title', '.err-card__text', '.empty', '.item .d',
  ]);
  logContrast('superbrain/offline', offlineRows);
  await t.expect('contrastOfflineAtLeastAA', () =>
    offlineRows.length === 6 && offlineRows.every((r) => r.ratio >= CONTRAST_MIN),
    JSON.stringify(offlineRows.filter((r) => r.ratio < CONTRAST_MIN)));
}

/* ---------- 场景：通知策略（后台脚本） ---------- */
async function runNotify(page, t) {
  await page.waitForTimeout(300);
  await page.addScriptTag({ path: BACKGROUND });
  await page.waitForTimeout(700);

  await t.expect('notifyQuietHoursNoNotification', () =>
    page.evaluate(() => window.__notifications.length === 0));
  await t.expect('notifyQuietHoursBadgeStillUpdates', () =>
    page.evaluate(() => window.__badges[window.__badges.length - 1] === '2'));

  await page.evaluate(() => (window.__alarmListeners || []).forEach((fn) => fn({ name: 'sb-heartbeat' })));
  await page.waitForTimeout(400);
  await t.expect('notifyQuietHoursNoNotificationOnHeartbeat', () =>
    page.evaluate(() => window.__notifications.length === 0));

  // 关掉静默时段（策略与能力开关存同一处）。
  await page.evaluate(() => new Promise((resolve) => {
    const caps = JSON.parse(JSON.stringify(window.__store.local['sb.capabilities'] || {}));
    caps.quietHours = { ...(caps.quietHours || {}), enabled: false };
    const fn = (window.__messageListeners || [])[0];
    if (!fn) { resolve(null); return; }
    fn({ type: 'sb:set-capabilities', capabilities: caps }, {}, (res) => resolve(res));
  }));
  await page.waitForTimeout(600);

  await t.expect('notifyAfterQuietHours', () => page.evaluate(() => window.__notifications.length >= 1));
  await t.expect('notifyEscalationCreated', () => page.evaluate(() =>
    window.__notifications.some((n) => String(n.id).startsWith('sb-escalate-'))));
  await t.expect('notifyAlertCreated', () => page.evaluate(() =>
    window.__notifications.some((n) => String(n.id).startsWith('sb-alert-'))));
  await t.expect('notifyPolicyStoredWithCapabilities', () => page.evaluate(() => {
    const caps = window.__store.local['sb.capabilities'] || {};
    return caps.quietHours !== undefined && caps.dedupe !== undefined && caps.escalateNotify !== undefined;
  }));

  const before = await page.evaluate(() => window.__notifications.length);
  await page.evaluate(() => (window.__alarmListeners || []).forEach((fn) => fn({ name: 'sb-heartbeat' })));
  await page.waitForTimeout(500);
  await t.expect('notifyDedupeNoRepeat', async () =>
    (await page.evaluate(() => window.__notifications.length)) === before);
}

/* ---------- 可访问性 / 对比度 / 词条表 / 权限 / 分发 断言辅助 ----------
 * 这些函数全部自包含（会被序列化后注入页面），不得引用外层作用域。 */

const CONTRAST_MIN = 4.5;

/* 取「文字色 + 实际背景色」：背景向上找第一个不透明的 background-color；
 * 遇到渐变时取渐变里最亮的色标（浅色文字在亮底上最不利），再逐层合成。 */
function probeContrast(selector) {
  const node = document.querySelector(selector);
  if (!node) return null;
  const parse = (value) => {
    const m = /rgba?\(([^)]+)\)/.exec(value || '');
    if (!m) return null;
    const parts = m[1].split(',').map((p) => parseFloat(p));
    return { r: parts[0], g: parts[1], b: parts[2], a: parts.length > 3 ? parts[3] : 1 };
  };
  const over = (fg, bg) => ({
    r: fg.r * fg.a + bg.r * (1 - fg.a),
    g: fg.g * fg.a + bg.g * (1 - fg.a),
    b: fg.b * fg.a + bg.b * (1 - fg.a),
    a: 1,
  });
  const lum = (c) => {
    const ch = [c.r, c.g, c.b].map((v) => {
      const s = v / 255;
      return s <= 0.04045 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
    });
    return 0.2126 * ch[0] + 0.7152 * ch[1] + 0.0722 * ch[2];
  };
  const style = getComputedStyle(node);
  const fgRaw = parse(style.color);
  if (!fgRaw) return null;
  const stack = [];
  let walker = node;
  while (walker && walker.nodeType === 1) {
    const s = getComputedStyle(walker);
    const image = s.backgroundImage;
    if (image && image !== 'none' && image.indexOf('gradient') !== -1) {
      const stops = (image.match(/rgba?\([^)]+\)/g) || []).map(parse).filter(Boolean);
      if (stops.length) {
        stack.push(stops.slice().sort((a, b) => lum(b) - lum(a))[0]);
        break;
      }
    }
    const color = parse(s.backgroundColor);
    if (color && color.a > 0) {
      stack.push(color);
      if (color.a >= 1) break;
    }
    walker = walker.parentElement;
  }
  let bg = { r: 0, g: 0, b: 0, a: 1 };
  for (let i = stack.length - 1; i >= 0; i -= 1) bg = over(stack[i], bg);
  const fg = over(fgRaw, bg);
  const hi = Math.max(lum(fg), lum(bg));
  const lo = Math.min(lum(fg), lum(bg));
  return {
    selector,
    fg: style.color,
    bg: `rgb(${Math.round(bg.r)}, ${Math.round(bg.g)}, ${Math.round(bg.b)})`,
    ratio: (hi + 0.05) / (lo + 0.05),
    fontSize: style.fontSize,
    fontWeight: style.fontWeight,
  };
}

async function readContrast(page, selectors) {
  const rows = [];
  for (const selector of selectors) {
    // probeContrast 自包含：作为「要在页面里跑的函数」交给 evaluate，不靠闭包。
    const row = await page.evaluate(probeContrast, selector);
    if (row) rows.push(row);
  }
  return rows;
}

function logContrast(name, rows) {
  rows.forEach((r) => {
    console.log(`[READ] contrast ${name} ${r.selector} ${r.fg} on ${r.bg} = ${r.ratio.toFixed(2)}:1 (${r.fontSize}/${r.fontWeight})`);
  });
}

/* 逐个 Tab 直到焦点落在选择器上：返回按了几次 Tab（0 表示失败）。 */
async function tabUntil(page, selector, max) {
  const limit = max || 45;
  for (let i = 0; i <= limit; i += 1) {
    const hit = await page.evaluate((s) => Boolean(document.activeElement && document.activeElement.matches(s)), selector);
    if (hit) return i;
    await page.keyboard.press('Tab');
  }
  return 0;
}

/* 开关的可见焦点环画在滑块 <i> 上（input 本体是透明的），所以读焦点时要跟着看兄弟节点。 */
async function readFocusRing(page) {
  return page.evaluate(() => {
    const node = document.activeElement;
    if (!node || node.nodeType !== 1) return null;
    const target = node.matches('.switch-line input') && node.nextElementSibling
      ? node.nextElementSibling
      : node;
    const s = getComputedStyle(target);
    return {
      tag: node.tagName.toLowerCase(),
      id: node.id || '',
      cls: typeof node.className === 'string' ? node.className : '',
      ringOn: target === node ? 'self' : 'sibling',
      outlineStyle: s.outlineStyle,
      outlineWidth: parseFloat(s.outlineWidth) || 0,
      outlineColor: s.outlineColor,
    };
  });
}

function ringIsVisible(ring) {
  return Boolean(ring) && ring.outlineStyle !== 'none' && ring.outlineWidth >= 2;
}

/* 可见的交互控件：既要有可访问名称，也要能进 Tab 序列。
 * 名称口径按 ARIA：aria-label → aria-labelledby → 包住的 <label> 文本 → 自身文本 → title → placeholder。 */
function probeControls() {
  const out = [];
  document.querySelectorAll('button, input, select, textarea, a[href], [tabindex]').forEach((node) => {
    if (node.disabled) return;
    const style = getComputedStyle(node);
    if (style.display === 'none' || style.visibility === 'hidden') return;
    if (node.closest('[hidden]')) return;
    const rect = node.getBoundingClientRect();
    if (!rect.width || !rect.height) return;
    const labelled = node.getAttribute('aria-labelledby');
    const labelNode = labelled ? document.getElementById(labelled) : null;
    const wrapping = node.closest('label');
    const name = (
      node.getAttribute('aria-label')
      || (labelNode ? labelNode.textContent : '')
      || (wrapping ? wrapping.textContent : '')
      || (node.textContent || '').trim()
      || node.getAttribute('title')
      || node.getAttribute('placeholder')
      || ''
    ).trim();
    out.push({
      tag: node.tagName.toLowerCase(),
      id: node.id || '',
      cls: typeof node.className === 'string' ? node.className : '',
      name,
      tabIndex: node.tabIndex,
    });
  });
  return out;
}

async function watchOrbSwaps(page, ms) {
  await page.evaluate(() => {
    window.__orbSwaps = 0;
    const img = document.getElementById('orbImg');
    new MutationObserver(() => { window.__orbSwaps += 1; })
      .observe(img, { attributes: true, attributeFilter: ['src'] });
    document.getElementById('orb').dataset.state = 'ok';
  });
  await page.waitForTimeout(ms);
  return page.evaluate(() => window.__orbSwaps);
}

function runDist(args) {
  const res = spawnSync(process.execPath, [DIST_SCRIPT, ...args], {
    cwd: lib.REPO_ROOT,
    encoding: 'utf8',
    maxBuffer: 32 * 1024 * 1024,
  });
  const stdout = res.stdout || '';
  const line = stdout.split(/\r?\n/).find((l) => l.startsWith(DIST_MARK));
  let report = null;
  if (line) {
    try { report = JSON.parse(line.slice(DIST_MARK.length)); } catch (err) { report = null; }
  }
  return { status: res.status, report, stdout, stderr: res.stderr || '' };
}

/* ---------- 场景：键盘路径 + 焦点环 + 可访问名称 + 对比度 ---------- */
const CONTRAST_CHAT = [
  '.state', '.foot', '.hero', '.msg.me', '.msg.ai', '.act-card__head',
  '.act-card__note', '.act-card__impact', '.msg.result .tag', '.src .tag', '#chatInput',
];
const CONTRAST_SETTINGS = [
  '.section-title', '.row-head', '.row-note', '.row-meta', '.switch-line span', '.btn',
  '.metric span', '.metric b', '.item .t', '.item .d', '.receipt .d', '.tab.on',
];

async function runA11yKeyboard(page, t) {
  page.on('dialog', (dialog) => dialog.accept());
  await page.waitForTimeout(900);

  const tabs = await tabUntil(page, '.tab[data-view="approvals"]');
  await t.expect('kbdTabReachesApprovalsTab', () => tabs > 0);
  const tabRing = await readFocusRing(page);
  await t.expect('kbdTabHasFocusRing', () => ringIsVisible(tabRing), JSON.stringify(tabRing));
  await page.keyboard.press('Enter');
  await page.waitForTimeout(350);
  await t.expect('kbdEnterSwitchesTab', async () =>
    (await page.isVisible('#view-approvals'))
    && (await page.$$eval('#alertList .item', (els) => els.length)) === 2);

  const titleTabs = await tabUntil(page, '#alertList .item[data-key="k1"] .t');
  await t.expect('kbdTabReachesAlertTitle', () => titleTabs > 0);
  const titleRing = await readFocusRing(page);
  await t.expect('kbdAlertTitleHasFocusRing', () => ringIsVisible(titleRing), JSON.stringify(titleRing));
  await page.keyboard.press('Enter');
  await page.waitForTimeout(600);
  await t.expect('kbdEnterOpensDetail', async () =>
    (await page.isVisible('#alertDetail')) && !(await page.isVisible('#alertList')));
  await t.expect('kbdDetailFocusMovesToBack', () => page.evaluate(() =>
    Boolean(document.activeElement && document.activeElement.matches('#alertDetail [data-detail-back]'))));
  await page.keyboard.press('Enter');
  await page.waitForTimeout(350);
  await t.expect('kbdBackRestoresListAndFocus', () => page.evaluate(() =>
    document.getElementById('alertDetail').hidden === true
    && document.getElementById('alertList').hidden === false
    && Boolean(document.activeElement
      && document.activeElement.matches('#alertList .item[data-key="k1"] .t'))));

  const ackTabs = await tabUntil(page, '#alertList .item[data-key="k1"] [data-ack]');
  await t.expect('kbdTabReachesAckButton', () => ackTabs > 0);
  await page.keyboard.press('Enter');
  await page.waitForTimeout(700);
  await t.expect('kbdEnterTriggersAck', async () =>
    Boolean(await page.$('#receiptList .receipt[data-action="ack"][data-result="ok"]')));

  await tabUntil(page, '.tab[data-view="chat"]');
  await page.keyboard.press('Enter');
  await page.waitForTimeout(300);
  const inputTabs = await tabUntil(page, '#chatInput');
  await t.expect('kbdTabReachesChatInput', () => inputTabs > 0);
  const inputRing = await readFocusRing(page);
  await t.expect('kbdInputHasFocusRing', () => ringIsVisible(inputRing), JSON.stringify(inputRing));
  await page.keyboard.type('现在哪块不对？');
  await page.keyboard.press('Enter');
  await page.waitForTimeout(800);
  await t.expect('kbdEnterSendsMessage', async () => {
    const mine = await page.$$eval('#thread .msg.me', (els) => els.map((e) => e.textContent));
    const cards = await page.$$eval('#thread .act-card', (els) => els.length);
    return mine.length === 1 && mine[0] === '现在哪块不对？' && cards === 2;
  });
  const runTabs = await tabUntil(page, '#thread .act-card[data-type="run_probe"] [data-card-run]');
  await t.expect('kbdTabReachesReadCardButton', () => runTabs > 0);
  await page.keyboard.press('Enter');
  await page.waitForTimeout(800);
  await t.expect('kbdEnterRunsReadCard', async () =>
    Boolean(await page.$('#thread .msg.result[data-action="run_probe"]')));

  const chatRows = await readContrast(page, CONTRAST_CHAT);
  logContrast('superbrain/chat', chatRows);
  await t.record('contrastChatAtLeastAA',
    chatRows.length === CONTRAST_CHAT.length && chatRows.every((r) => r.ratio >= CONTRAST_MIN),
    `rows=${chatRows.length}/${CONTRAST_CHAT.length} 不达标=${JSON.stringify(chatRows.filter((r) => r.ratio < CONTRAST_MIN))}`);

  await tabUntil(page, '.tab[data-view="settings"]');
  await page.keyboard.press('Enter');
  await page.waitForTimeout(300);
  const persistTabs = await tabUntil(page, '#persistToken');
  await t.expect('kbdTabReachesPersistSwitch', () => persistTabs > 0);
  const switchRing = await readFocusRing(page);
  await t.expect('kbdSwitchHasFocusRing', () => ringIsVisible(switchRing), JSON.stringify(switchRing));
  await page.keyboard.press('Space');
  await page.waitForTimeout(350);
  await t.expect('kbdSpaceTurnsPersistOn', () => page.evaluate(() =>
    document.getElementById('persistToken').checked === true
    && window.__store.local['sb.tokenLocal'] === 'tok'
    && window.__store.local['sb.persistToken'] === true));
  await page.keyboard.press('Space');
  await page.waitForTimeout(350);
  await t.expect('kbdSpaceTurnsPersistOff', () => page.evaluate(() =>
    document.getElementById('persistToken').checked === false
    && !('sb.tokenLocal' in window.__store.local)
    && window.__store.local['sb.persistToken'] === false
    && window.__store.session['sb.sessionToken'] === 'tok'));

  const controls = await page.evaluate(probeControls);
  const unnamed = controls.filter((c) => !c.name);
  const unfocusable = controls.filter((c) => c.tabIndex < 0);
  await t.record('controlsHaveAccessibleNames', unnamed.length === 0,
    `无名控件：${JSON.stringify(unnamed)}`);
  await t.record('controlsAreKeyboardReachable', unfocusable.length === 0,
    `进不了 Tab 序列：${JSON.stringify(unfocusable)}`);

  const settingsRows = await readContrast(page, CONTRAST_SETTINGS);
  logContrast('superbrain/settings', settingsRows);
  await t.record('contrastSettingsAtLeastAA',
    settingsRows.length === CONTRAST_SETTINGS.length && settingsRows.every((r) => r.ratio >= CONTRAST_MIN),
    `rows=${settingsRows.length}/${CONTRAST_SETTINGS.length} 不达标=${JSON.stringify(settingsRows.filter((r) => r.ratio < CONTRAST_MIN))}`);

  // 对照组：默认动效下形象确实会眨眼（否则「减少动效后不眨眼」那条断言是空的）。
  const swaps = await watchOrbSwaps(page, 5200);
  await t.expect('blinkRunsWithoutReducedMotion', () => swaps >= 1, `swaps=${swaps}`);
}

/* ---------- 场景：减少动效 + 词条切换 ---------- */
/* 只查界面自己的文案：告警名、根因、影响范围、回执对象都是服务端/落盘数据，不算界面文案。 */
const CHROME_SELECTORS = [
  '.tab', '#langBtn', '#openDesktop', '#openDashboard', '#plusBtn', '#sendBtn', '.section-title', '.row-head',
  '.row-note', '.switch-line span', '.btn', '.metric span', '#stateText', '#footNote',
  '.hero', '#chatInput', '.row-meta', '.act-card__note', '.detail__sec > b',
];

async function runA11yMotionI18n(page, t) {
  await page.waitForTimeout(900);

  const motion = await page.evaluate(() => ['.orb-img', '.orb-ring', '.state .pulse', '.orb-dot'].map((s) => {
    const node = document.querySelector(s);
    return { selector: s, animationName: node ? getComputedStyle(node).animationName : 'missing' };
  }));
  await t.expect('reducedMotionStopsAnimations', () =>
    motion.every((m) => m.animationName === 'none'), JSON.stringify(motion));
  const swaps = await watchOrbSwaps(page, 5200);
  await t.expect('reducedMotionStopsBlink', () => swaps === 0, `swaps=${swaps}`);

  // 动效关掉，功能不变：切页签、发消息、跑只读动作卡都照旧。
  await page.click('.tab[data-view="approvals"]');
  await page.waitForTimeout(250);
  await t.expect('reducedMotionKeepsTabs', () => page.isVisible('#view-approvals'));
  await page.click('.tab[data-view="chat"]');
  await page.waitForTimeout(250);
  await page.fill('#chatInput', '现在哪块不对？');
  await page.click('#sendBtn');
  await page.waitForTimeout(800);
  await t.expect('reducedMotionKeepsChat', async () =>
    (await page.$$eval('#thread .act-card', (els) => els.length)) === 2);
  await clickIfExists(page, '#thread .act-card[data-type="run_probe"] [data-card-run]');
  await page.waitForTimeout(800);
  await t.expect('reducedMotionKeepsActionCards', async () =>
    Boolean(await page.$('#thread .msg.result[data-action="run_probe"]')));

  /* ---- 词条表 ---- */
  await t.expect('i18nDefaultIsChinese', () => page.evaluate(() =>
    document.documentElement.lang === 'zh-CN'
    && document.querySelector('#tab-chat').getAttribute('aria-label') === '对话'
    && document.getElementById('stateText').textContent.includes('已连接')));
  await t.expect('i18nHasExactlyTwoLanguages', () => page.evaluate(() => {
    const keys = Object.keys(window.SB_I18N.langs);
    return keys.length === 2 && keys.includes('zh') && keys.includes('en');
  }));
  await t.expect('i18nKeySetsMatchAndNonEmpty', () => page.evaluate(() => {
    const { zh, en } = window.SB_I18N.langs;
    const zk = Object.keys(zh).sort();
    const ek = Object.keys(en).sort();
    if (zk.length !== ek.length || zk.some((k, i) => k !== ek[i])) return false;
    return zk.every((k) => typeof zh[k] === 'string' && zh[k].trim() !== ''
      && typeof en[k] === 'string' && en[k].trim() !== '');
  }));

  await page.click('#langBtn');
  await page.waitForTimeout(500);
  const en = await page.evaluate(() => ({
    lang: document.documentElement.lang,
    tab: document.querySelector('#tab-chat').getAttribute('aria-label'),
    state: document.getElementById('stateText').textContent,
    foot: document.getElementById('footNote').textContent,
    btn: document.getElementById('langBtn').textContent.trim(),
    placeholder: document.getElementById('chatInput').getAttribute('placeholder'),
  }));
  await t.record('i18nSwitchesToEnglish',
    en.lang === 'en' && en.tab === 'Chat' && en.state.includes('Connected')
    && en.foot.includes('Last sync') && en.btn === '中' && en.placeholder === 'Message',
    JSON.stringify(en));
  const cjk = await page.evaluate((selectors) => {
    const re = /[\u4e00-\u9fff]/;
    const bad = [];
    selectors.forEach((s) => document.querySelectorAll(s).forEach((node) => {
      // 语言键的可见文字是「下一个语言的名字」（英文态下就是「中」），不参与这条判定。
      const own = node.id === 'langBtn' ? '' : (node.textContent || '');
      const text = own
        + (node.getAttribute('aria-label') || '')
        + (node.getAttribute('title') || '')
        + (node.getAttribute('placeholder') || '');
      if (re.test(text)) bad.push({ selector: s, id: node.id || '', text: text.slice(0, 90) });
    }));
    return bad;
  }, CHROME_SELECTORS);
  await t.record('i18nChromeHasNoChinese', cjk.length === 0, JSON.stringify(cjk));
  const card = await page.evaluate(() => {
    const node = document.querySelector('#thread .act-card[data-type="ack_alert"]');
    if (!node) return null;
    const pick = (s) => {
      const hit = node.querySelector(s);
      return hit ? hit.textContent : '';
    };
    return {
      head: pick('.act-card__head'),
      notes: Array.from(node.querySelectorAll('.act-card__note')).map((n) => n.textContent),
      impact: pick('.act-card__impact'),
    };
  });
  await t.record('i18nCardsRerenderedEnglish',
    Boolean(card) && card.head.includes('Pending approval') && card.head.includes('Acknowledge alert')
    && card.notes.some((n) => n.includes('owner identity')) && card.impact.includes('Impact:'),
    JSON.stringify(card));

  // 英文态下触发一次失败：七级错误卡也要是英文。
  await page.click('.tab[data-view="approvals"]');
  await page.waitForTimeout(250);
  await page.evaluate(() => {
    window.__fault = { suffix: '/alerts/digest', status: 500, body: { code: 'HTTP_ERROR', error: 'boom' } };
  });
  await page.click('#digestBtn');
  await page.waitForTimeout(450);
  await t.expect('i18nErrorCardEnglish', () => page.evaluate(() => {
    const card = document.querySelector('#digestBox .err-card');
    if (!card) return false;
    const title = card.querySelector('.err-card__title');
    const action = card.querySelector('[data-err-retry]');
    return Boolean(title) && title.textContent.trim() === 'Server error'
      && Boolean(action) && action.textContent.trim() === 'Refresh status';
  }));
  await t.expect('i18nNoMissingKeys', () => page.evaluate(() => window.SB_I18N.misses.length === 0),
    'misses 见页面 window.SB_I18N.misses');
  await t.expect('i18nPreferenceStored', () => page.evaluate(() => window.__store.local['sb.lang'] === 'en'));

  // 刷新后仍是英文（偏好存在扩展本地存储里，不随标签页消失）。
  await page.reload({ waitUntil: 'load' });
  await page.waitForTimeout(900);
  await t.expect('i18nPreferenceSurvivesReload', () => page.evaluate(() =>
    document.documentElement.lang === 'en'
    && document.querySelector('#tab-chat').getAttribute('aria-label') === 'Chat'));

  await page.click('#langBtn');
  await page.waitForTimeout(500);
  await t.expect('i18nSwitchesBackToChinese', () => page.evaluate(() =>
    document.documentElement.lang === 'zh-CN'
    && document.querySelector('#tab-chat').getAttribute('aria-label') === '对话'
    && document.getElementById('stateText').textContent.includes('已连接')));
}

/* ---------- 新界面：值班大屏 / 工具栏弹窗 ----------
 * 这些函数里注入页面的探针必须自包含（不得引用外层作用域）。 */

const CONTRAST_DASH = [
  '.dash__title', '.dash__contract', '.dash__version', '.tile__label', '.tile__value',
  '.block > summary', '.block__flag', '.block__note', '.block__legend',
  '.heat-row__name', '.timeline-list li', '.receipt-row', '.dash__foot',
];
const CONTRAST_DASH_DEGRADED = ['.empty', '.dash__contract', '.dash__foot'];
const CONTRAST_POPUP = [
  '.popup__title', '.popup__lamp', '.popup__alert-title', '.popup__alert-meta',
  '.popup__entries .btn', '.popup__action-label', '.popup__action-note', '.popup__result',
];
const DASH_CHROME_SELECTORS = [
  '#dashTitle', '#contractBadge', '#versionLine', '#refreshBtn', '#langBtn',
  '.tile__label', '.block > summary', '.block__flag', '.block__note', '.block__legend',
  '.dash__foot', '.heat-row__name',
];

/* 橙色（--mq-strike）实测：面积占比 + 允许部位。
 * 背景 / 边框 / 文字 / 轮廓四种上色方式都算；轮廓只有 outline-style 不是 none 时才算。 */
function probeStrike() {
  const STRIKE = 'rgb(245, 102, 0)';
  const out = { area: 0, viewport: 0, ratio: 0, elements: [] };
  out.viewport = document.documentElement.clientWidth * document.documentElement.clientHeight;
  const hasText = (node) => Array.from(node.childNodes)
    .some((n) => n.nodeType === 3 && n.textContent.trim() !== '');
  document.querySelectorAll('*').forEach((node) => {
    const s = getComputedStyle(node);
    const paints = [];
    if (s.backgroundColor === STRIKE) paints.push('background');
    if (s.borderTopColor === STRIKE && parseFloat(s.borderTopWidth) > 0) paints.push('border');
    if (s.color === STRIKE && hasText(node)) paints.push('text');
    if (s.outlineColor === STRIKE && s.outlineStyle !== 'none') paints.push('outline');
    if (!paints.length) return;
    const rect = node.getBoundingClientRect();
    out.area += rect.width * rect.height;
    out.elements.push({
      tag: node.tagName.toLowerCase(),
      id: node.id || '',
      cls: typeof node.className === 'string' ? node.className : '',
      paints,
    });
  });
  out.ratio = out.viewport ? out.area / out.viewport : 0;
  return out;
}

const readTiles = (page) => page.evaluate(() => Object.fromEntries(
  Array.from(document.querySelectorAll('#kpiTiles .tile')).map((node) => [
    node.getAttribute('data-tile'), node.querySelector('.tile__value').textContent.trim(),
  ]),
));

const readBadge = (page) => page.evaluate(() => {
  const node = document.getElementById('contractBadge');
  return {
    text: node.textContent,
    source: node.getAttribute('data-source'),
    version: node.getAttribute('data-version'),
  };
});

async function runDashboard(page, t) {
  await page.waitForTimeout(1500);

  const tiles = await readTiles(page);
  await t.record('dashLoads', Object.keys(tiles).length === 6, JSON.stringify(tiles));
  await t.record('dashKpiValues',
    tiles.unacked === '2' && tiles.due === '2' && tiles.killswitch === 'auto'
    && tiles.defense === 'auto' && tiles.probeUp === '79.2%'
    && /^\d{1,2}\/\d{1,2} \d{2}:\d{2}$/.test(tiles.lastPatrol || ''),
    JSON.stringify(tiles));

  const badge = await readBadge(page);
  await t.record('dashContractFromServer',
    badge.source === 'server' && badge.version === '1' && badge.text.includes('服务端'),
    JSON.stringify(badge));

  const counts = await page.evaluate(() => ({
    heat: document.querySelectorAll('#bodyProbes .chart--heat').length,
    heatCells: document.querySelectorAll('#bodyProbes .chart__heat').length,
    donut: document.querySelectorAll('#bodyProbes .chart--donut').length,
    spark: document.querySelectorAll('#bodyProbes .chart--spark').length,
    bars: document.querySelectorAll('#bodyAlerts .chart--bars').length,
    barRects: document.querySelectorAll('#bodyAlerts .chart__bar').length,
    area: document.querySelectorAll('#bodyDue .chart--area').length,
    topo: document.querySelectorAll('#bodyTopology .chart--topology').length,
    edges: document.querySelectorAll('#bodyTopology .chart__edge').length,
    timeline: document.querySelectorAll('#bodyTimeline .chart--timeline').length,
    timelineRows: document.querySelectorAll('#bodyTimeline .timeline-list li').length,
    receipts: document.querySelectorAll('#bodyReceipts .receipt-row').length,
  }));
  await t.record('dashHeatStripRendered', counts.heat === 2 && counts.heatCells === 6, JSON.stringify(counts));
  await t.record('dashDonutAndSparkRendered', counts.donut === 1 && counts.spark === 2, JSON.stringify(counts));
  await t.record('dashAlertBarsRendered', counts.bars === 1 && counts.barRects === 6, JSON.stringify(counts));
  await t.record('dashDueAreaRendered', counts.area === 1, JSON.stringify(counts));
  await t.record('dashTopologyRendered', counts.topo === 1 && counts.edges === 2, JSON.stringify(counts));
  await t.record('dashTimelineRendered', counts.timeline === 1 && counts.timelineRows === 2, JSON.stringify(counts));
  await t.record('dashReceiptsRendered', counts.receipts === 2, JSON.stringify(counts));

  const triage = await page.evaluate(() => Object.fromEntries(
    ['blockProbes', 'blockAlerts', 'blockDue', 'blockTopology', 'blockTimeline', 'blockReceipts']
      .map((id) => {
        const node = document.getElementById(id);
        return [id, { open: node.open, state: node.getAttribute('data-state') }];
      }),
  ));
  await t.record('dashTriageAbnormalExpanded',
    triage.blockProbes.open === true && triage.blockProbes.state === 'bad'
    && triage.blockTimeline.open === true && triage.blockTimeline.state === 'bad'
    && triage.blockReceipts.open === true && triage.blockReceipts.state === 'bad',
    JSON.stringify(triage));
  await t.record('dashTriageNormalCollapsed',
    triage.blockAlerts.open === false && triage.blockAlerts.state === 'ok'
    && triage.blockDue.open === false && triage.blockDue.state === 'ok'
    && triage.blockTopology.open === false && triage.blockTopology.state === 'ok',
    JSON.stringify(triage));

  const version = await page.textContent('#versionLine');
  await t.record('dashVersionLine',
    version.includes('0.2.25') && version.includes(MANIFEST.version), version);
  const foot = await page.textContent('#footNote');
  await t.record('dashFootNote', foot.includes('最近同步'), foot);

  // 对照组：默认动效下花心标记确实在呼吸（否则「减少动效后不动画」那条断言是空的）。
  const motion = await page.evaluate(() => {
    const node = document.querySelector('.mq-mark');
    return node ? getComputedStyle(node).animationName : 'missing';
  });
  await t.record('dashMotionRunsByDefault', motion !== 'none' && motion !== 'missing', motion);

  await t.shot(page, 'sb-admin-dashboard.png');
}

async function runDashboardDegraded(page, t) {
  await page.waitForTimeout(1500);

  const badge = await readBadge(page);
  await t.record('dashDegradedContractLabel',
    badge.source === 'builtin' && badge.version === '1' && badge.text.includes('内置默认'),
    JSON.stringify(badge));

  const empties = await page.evaluate(() => ({
    probes: Boolean(document.querySelector('#bodyProbes [data-empty]')),
    alerts: Boolean(document.querySelector('#bodyAlerts [data-empty]')),
    due: Boolean(document.querySelector('#bodyDue [data-empty]')),
    text: document.getElementById('bodyProbes').textContent,
    bodyText: document.getElementById('dashBody').textContent.trim().length,
  }));
  await t.record('dashDegradedSeriesNoData',
    empties.probes && empties.alerts && empties.due && empties.text.includes('暂无数据'),
    JSON.stringify(empties));
  await t.record('dashDegradedNotBlank', empties.bodyText > 0, JSON.stringify(empties));

  const tiles = await readTiles(page);
  await t.record('dashDegradedKpiStillRendered',
    Object.keys(tiles).length === 6 && tiles.unacked === '2' && tiles.due === '2',
    JSON.stringify(tiles));

  const rows = await readContrast(page, CONTRAST_DASH_DEGRADED);
  logContrast('superbrain/dashboard-degraded', rows);
  await t.record('dashDegradedContrastAtLeastAA',
    rows.length === CONTRAST_DASH_DEGRADED.length && rows.every((r) => r.ratio >= CONTRAST_MIN),
    `rows=${rows.length}/${CONTRAST_DASH_DEGRADED.length} 不达标=${JSON.stringify(rows.filter((r) => r.ratio < CONTRAST_MIN))}`);

  await t.shot(page, 'sb-admin-dashboard-degraded.png');
}

async function runDashboardA11y(page, t) {
  await page.waitForTimeout(1500);

  const motion = await page.evaluate(() => ['.mq-mark', '.mq-core'].map((s) => {
    const node = document.querySelector(s);
    return { selector: s, animationName: node ? getComputedStyle(node).animationName : 'missing' };
  }));
  await t.record('dashReducedMotionStopsAnimations',
    motion.every((m) => m.animationName === 'none'), JSON.stringify(motion));

  const refreshTabs = await tabUntil(page, '#refreshBtn');
  await t.record('dashKbdReachesRefresh', refreshTabs > 0, `tabs=${refreshTabs}`);
  const ring = await readFocusRing(page);
  await t.record('dashKbdHasFocusRing', ringIsVisible(ring), JSON.stringify(ring));

  const summaryTabs = await tabUntil(page, '#blockProbes > summary');
  await t.record('dashKbdReachesBlockSummary', summaryTabs > 0, `tabs=${summaryTabs}`);

  const controls = await page.evaluate(probeControls);
  const unnamed = controls.filter((c) => !c.name);
  const unfocusable = controls.filter((c) => c.tabIndex < 0);
  await t.record('dashControlsHaveAccessibleNames', unnamed.length === 0, JSON.stringify(unnamed));
  await t.record('dashControlsAreKeyboardReachable', unfocusable.length === 0, JSON.stringify(unfocusable));

  const rows = await readContrast(page, CONTRAST_DASH);
  logContrast('superbrain/dashboard', rows);
  await t.record('dashContrastAtLeastAA',
    rows.length === CONTRAST_DASH.length && rows.every((r) => r.ratio >= CONTRAST_MIN),
    `rows=${rows.length}/${CONTRAST_DASH.length} 不达标=${JSON.stringify(rows.filter((r) => r.ratio < CONTRAST_MIN))}`);

  const strike = await page.evaluate(probeStrike);
  await t.record('dashStrikeAreaWithinBudget', strike.ratio <= 0.04, JSON.stringify(strike));
  const badParts = strike.elements.filter(
    (e) => !e.paints.includes('outline') && !/mq-core|pulse--running/.test(e.cls),
  );
  await t.record('dashStrikeOnlyAllowedParts',
    strike.elements.length > 0 && badParts.length === 0, JSON.stringify(strike.elements));

  await page.click('#langBtn');
  await page.waitForTimeout(600);
  const en = await page.evaluate(() => ({
    lang: document.documentElement.lang,
    title: document.getElementById('dashTitle').textContent,
    refresh: document.getElementById('refreshBtn').getAttribute('aria-label'),
    badge: document.getElementById('contractBadge').textContent,
  }));
  await t.record('dashI18nSwitchesToEnglish',
    en.lang === 'en' && en.title === 'Duty wallboard' && en.refresh === 'Refresh' && en.badge.includes('server'),
    JSON.stringify(en));

  const cjk = await page.evaluate((selectors) => {
    const re = /[\u4e00-\u9fff]/;
    const bad = [];
    selectors.forEach((s) => document.querySelectorAll(s).forEach((node) => {
      const own = node.id === 'langBtn' ? '' : (node.textContent || '');
      const text = own
        + (node.getAttribute('aria-label') || '')
        + (node.getAttribute('title') || '')
        + (node.getAttribute('placeholder') || '');
      if (re.test(text)) bad.push({ selector: s, id: node.id || '', text: text.slice(0, 90) });
    }));
    return bad;
  }, DASH_CHROME_SELECTORS);
  await t.record('dashI18nChromeHasNoChinese', cjk.length === 0, JSON.stringify(cjk));
  await t.record('dashI18nNoMissingKeys', await page.evaluate(() => window.SB_I18N.misses.length === 0),
    'misses 见页面 window.SB_I18N.misses');
}

async function runPopup(page, t) {
  await page.waitForTimeout(1500);

  const lamp = await page.textContent('#stateText');
  await t.record('popupStatusLamp', lamp.includes('已连接') && lamp.includes('待处理'), lamp);

  const alertText = await page.textContent('#alertBody');
  await t.record('popupTopAlert',
    alertText.includes('站点不可用') && alertText.includes('marguerite-site'), alertText);

  const entries = await page.evaluate(() => ['openSidepanel', 'openDashboard', 'openAdmin'].map((id) => {
    const node = document.getElementById(id);
    return node ? { id, name: node.textContent.trim() } : null;
  }));
  await t.record('popupThreeEntries',
    entries.every((e) => e && e.name) && entries[0].name === '打开侧栏'
    && entries[1].name === '打开大屏' && entries[2].name === '打开管理台',
    JSON.stringify(entries));

  const action = await page.evaluate(() => {
    const node = document.getElementById('actionBox');
    return {
      state: node.getAttribute('data-state'),
      approval: node.getAttribute('data-approval'),
      type: node.getAttribute('data-type'),
      label: document.getElementById('actionLabel').textContent,
      note: document.getElementById('actionNote').textContent,
    };
  });
  await t.record('popupTopActionIsTypedConfirm',
    action.state === 'ready' && action.approval === 'typed_confirm' && action.type === 'stop_defense'
    && action.label === '停自动防御' && action.note.includes('打字确认'),
    JSON.stringify(action));

  const writes = () => page.evaluate(() => (window.__fetches || []).filter((u) =>
    String(u).includes('kill-switch') || String(u).includes('acknowledge') || String(u).includes('actions/write')));

  await page.click('#actionStart');
  await page.waitForTimeout(300);
  const before = await writes();
  await t.record('popupNoRequestBeforeTypedConfirm',
    before.length === 0 && (await page.isVisible('#typedBox')), `writes=${JSON.stringify(before)}`);

  await page.fill('#typedInput', 'stop-defence');
  await page.click('#typedConfirm');
  await page.waitForTimeout(400);
  const wrong = await page.evaluate(() => ({
    result: document.getElementById('actionResult').getAttribute('data-result'),
    text: document.getElementById('actionResult').textContent,
  }));
  const wrongWrites = await writes();
  await t.record('popupWrongTypedSendsNothing',
    wrongWrites.length === 0 && wrong.result === 'rejected' && wrong.text.includes('未发出任何请求'),
    `${JSON.stringify(wrong)} writes=${JSON.stringify(wrongWrites)}`);

  await page.fill('#typedInput', 'stop_defense');
  await page.click('#typedConfirm');
  await page.waitForTimeout(700);
  const ok = await page.evaluate(() => ({
    result: document.getElementById('actionResult').getAttribute('data-result'),
    text: document.getElementById('actionResult').textContent,
    receipts: window.__store.local['sb.receipts'] || [],
  }));
  const okWrites = await writes();
  await t.record('popupTypedConfirmSendsRequest',
    okWrites.length === 1 && ok.result === 'ok' && ok.text.includes('已执行'),
    `${JSON.stringify(ok)} writes=${JSON.stringify(okWrites)}`);
  await t.record('popupReceiptHasEvidence',
    Array.isArray(ok.receipts) && ok.receipts.some((r) => r.action === 'stop_defense' && r.result === 'ok'),
    JSON.stringify(ok.receipts));

  await page.click('#openDashboard');
  await page.waitForTimeout(300);
  const windows = await page.evaluate(() => window.__windows.slice());
  await t.record('popupOpensDashboardWindow',
    windows.length === 1 && windows[0].url === 'dashboard.html' && windows[0].type === 'popup',
    JSON.stringify(windows));

  await page.click('#openSidepanel');
  await page.waitForTimeout(300);
  const opens = await page.evaluate(() => window.__sidePanelOpens.slice());
  await t.record('popupOpensSidepanel', opens.length === 1 && opens[0].windowId === 1, JSON.stringify(opens));

  await page.click('#openAdmin');
  await page.waitForTimeout(250);
  await t.record('popupOpensAdmin', await page.evaluate(() =>
    (window.__opened || []).includes('https://marguerite.gxggm.com/admin/?view=guardian')));

  const controls = await page.evaluate(probeControls);
  const unnamed = controls.filter((c) => !c.name);
  const unfocusable = controls.filter((c) => c.tabIndex < 0);
  await t.record('popupControlsHaveAccessibleNames', unnamed.length === 0, JSON.stringify(unnamed));
  await t.record('popupControlsAreKeyboardReachable', unfocusable.length === 0, JSON.stringify(unfocusable));

  const rows = await readContrast(page, CONTRAST_POPUP);
  logContrast('superbrain/popup', rows);
  await t.record('popupContrastAtLeastAA',
    rows.length === CONTRAST_POPUP.length && rows.every((r) => r.ratio >= CONTRAST_MIN),
    `rows=${rows.length}/${CONTRAST_POPUP.length} 不达标=${JSON.stringify(rows.filter((r) => r.ratio < CONTRAST_MIN))}`);

  await t.shot(page, 'sb-admin-popup.png');
}

/* 静态闸：ES 模块真的被解析（node --check 对 ESM 语法的 .js 是空转，必须走 --input-type=module）、
 * 新界面不含 eval / new Function / 远程脚本、ui.css 的 --mq-* 与 brand 令牌一致。 */
function parseEsm(rel) {
  const text = fs.readFileSync(path.join(SUPERBRAIN_DIR, rel), 'utf8');
  const res = spawnSync(process.execPath, ['--input-type=module', '--check'], {
    input: text, encoding: 'utf8', maxBuffer: 8 * 1024 * 1024,
  });
  return { rel, status: res.status, stderr: (res.stderr || '').split(/\r?\n/).slice(0, 2).join(' | ') };
}

function pickTokens(text) {
  const out = {};
  const re = /(--mq-[a-z-]+)\s*:\s*([^;]+);/g;
  let m = re.exec(text);
  while (m) { out[m[1]] = m[2].trim().toLowerCase(); m = re.exec(text); }
  return out;
}

async function runStaticGuards(page, t) {
  const parsed = NEW_SURFACE_SOURCES.map(parseEsm);
  await t.record('esmModulesParse', parsed.every((r) => r.status === 0), JSON.stringify(parsed));

  const banned = /\beval\s*\(|new\s+Function\s*\(|importScripts\s*\(/;
  const hits = [];
  NEW_SURFACE_SOURCES.concat(['dashboard.html', 'popup.html', 'hub.html']).forEach((rel) => {
    const text = fs.readFileSync(path.join(SUPERBRAIN_DIR, rel), 'utf8');
    if (banned.test(text)) hits.push(`${rel}：出现 eval / new Function / importScripts`);
    if (/<script[^>]+src=["']https?:/i.test(text)) hits.push(`${rel}：出现远程脚本`);
  });
  await t.record('newSurfacesHaveNoEvalOrRemoteCode', hits.length === 0, JSON.stringify(hits));

  const brand = fs.readFileSync(path.join(lib.REPO_ROOT, 'brand', 'web', 'marguerite-tokens.css'), 'utf8');
  const ui = fs.readFileSync(path.join(SUPERBRAIN_DIR, 'lib', 'ui.css'), 'utf8');
  const brandTokens = pickTokens(brand);
  const uiTokens = pickTokens(ui);
  const names = ['--mq-ink', '--mq-ink-raised', '--mq-paper', '--mq-petal', '--mq-blue', '--mq-blue-bright', '--mq-strike'];
  const drift = names.filter((n) => brandTokens[n] !== uiTokens[n]);
  await t.record('uiTokensMatchBrand',
    drift.length === 0 && names.every((n) => Boolean(uiTokens[n])),
    JSON.stringify({ drift, uiTokens, brandTokens }));
}

/* ---------- 场景：操控台 ---------- */
const CONTRAST_HUB = [
  '.hub__h', '.hub__note', '.hub__action-label', '.hub__action-impact', '.hub__action-meta',
  '.kv span', '.kv b', '.rows li', '.rows li span',
  '.dash__title', '.dash__contract', '.dash__version', '.dash__foot',
];

/* ---- 弹窗：顶层动作是 owner-only 且没有管理台标签页 ---- */
async function runPopupConsole(page, t) {
  await page.waitForTimeout(1500);

  const box = await page.evaluate(() => {
    const node = document.getElementById('actionBox');
    return {
      state: node.getAttribute('data-state'),
      type: node.getAttribute('data-type'),
      console: node.getAttribute('data-console'),
      missing: node.getAttribute('data-console-missing'),
      note: document.getElementById('actionNote').textContent,
      disabled: document.getElementById('actionStart').disabled,
    };
  });
  await t.record('popupConsoleOnlyDisabledWithoutConsole',
    box.state === 'ready' && box.type === 'run_probe'
    && box.console === '1' && box.missing === '1' && box.disabled === true
    && box.note.includes('需要先打开管理台标签页'),
    JSON.stringify(box));

  /* 禁用的按钮点不动：一个请求都不许发。 */
  const before = await page.evaluate(() => window.__fetches.length);
  await page.evaluate(() => document.getElementById('actionStart').click());
  await page.waitForTimeout(400);
  const after = await page.evaluate(() => window.__fetches.length);
  await t.record('popupConsoleOnlySendsNothing', after === before, `before=${before} after=${after}`);
}

const HUB_WRITE_RE = /kill-switch|acknowledge|false-positive|escalate-due|revoke-all|unban/;

const hubWrites = (page) => page.evaluate((re) => {
  const pattern = new RegExp(re);
  return window.__fetches.filter((u) => pattern.test(u));
}, HUB_WRITE_RE.source);

async function runHub(page, t) {
  await page.waitForTimeout(1500);

  const badge = await readBadge(page);
  await t.record('hubContractFromServer',
    badge.source === 'server' && badge.version === '1' && badge.text.includes('服务端'),
    JSON.stringify(badge));

  const cards = await page.evaluate(() => ({
    defenseKvs: Object.fromEntries(Array.from(document.querySelectorAll('#bodyDefense .kv b'))
      .map((n) => [n.getAttribute('data-k'), n.textContent.trim()])),
    bans: Array.from(document.querySelectorAll('#bodyDefense [data-rows="bans"] li'))
      .map((n) => n.getAttribute('data-ip')),
    locks: document.querySelectorAll('#bodyDefense [data-rows="locks"] li').length,
    risk: document.querySelectorAll('#bodyDefense [data-rows="risk"] li').length,
    config: Boolean(document.querySelector('#bodyDefense [data-config]')),
    chain: (document.querySelector('#bodyEvidence [data-chain]') || {}).getAttribute
      ? document.querySelector('#bodyEvidence [data-chain]').getAttribute('data-chain') : '',
    events: document.querySelectorAll('#bodyEvidence [data-rows="events"] li').length,
    retention: Boolean(document.querySelector('#bodyEvidence [data-retention]')),
    models: Array.from(document.querySelectorAll('#bodyModels [data-rows="models"] li'))
      .map((n) => n.getAttribute('data-model')),
    active: document.querySelector('#bodyModels [data-active]')
      ? document.querySelector('#bodyModels [data-active]').getAttribute('data-active') : '',
    advisor: document.querySelector('#bodyModels [data-advisor]')
      ? document.querySelector('#bodyModels [data-advisor]').getAttribute('data-advisor') : '',
    triage: Object.fromEntries(['blockDefense', 'blockEvidence', 'blockModels'].map((id) => {
      const node = document.getElementById(id);
      return [id, { open: node.open, state: node.getAttribute('data-state') }];
    })),
  }));
  await t.record('hubDefenseCard',
    cards.defenseKvs.bans === '2' && cards.defenseKvs.locks === '1' && cards.defenseKvs.review === '1'
    && cards.bans.length === 2 && cards.bans[0] === '203.0.113.7'
    && cards.locks === 1 && cards.risk === 2 && cards.config === true,
    JSON.stringify(cards));
  await t.record('hubEvidenceCard',
    cards.chain === 'ok' && cards.events === 2 && cards.retention === true, JSON.stringify(cards));
  await t.record('hubModelsCard',
    cards.models.length === 2 && cards.active === 'm1' && cards.advisor === 'on', JSON.stringify(cards));
  await t.record('hubTriage',
    cards.triage.blockDefense.open === true && cards.triage.blockDefense.state === 'bad'
    && cards.triage.blockEvidence.open === false && cards.triage.blockEvidence.state === 'ok'
    && cards.triage.blockModels.open === true && cards.triage.blockModels.state === 'bad',
    JSON.stringify(cards.triage));

  const list = await page.evaluate(() => ({
    rows: Array.from(document.querySelectorAll('#actionList .hub__action')).map((n) => ({
      type: n.getAttribute('data-type'),
      tier: n.getAttribute('data-tier'),
      approval: n.getAttribute('data-approval'),
      blocked: n.getAttribute('data-blocked'),
    })),
    note: document.getElementById('actionNote').textContent,
  }));
  await t.record('hubActionList',
    list.rows.length === 12 && list.rows.every((r) => r.type !== 'cleanup')
    && list.rows.some((r) => r.type === 'unban' && r.blocked === '0')
    && list.note.includes('1'),
    JSON.stringify(list));

  /* ---- 高危写：打字确认之前零请求 ---- */
  const before = (await hubWrites(page)).length;
  await page.click('#actionList .hub__action[data-type="stop_defense"] [data-run-type]');
  await page.waitForTimeout(300);
  const box = await page.evaluate(() => ({
    hidden: document.getElementById('approveBox').hidden,
    type: document.getElementById('approveBox').getAttribute('data-type'),
    approval: document.getElementById('approveBox').getAttribute('data-approval'),
    typedHidden: document.getElementById('typedBox').hidden,
  }));
  await t.record('hubTypedGateOpens',
    box.hidden === false && box.type === 'stop_defense' && box.approval === 'typed_confirm'
    && box.typedHidden === false,
    JSON.stringify(box));
  await t.record('hubNoRequestBeforeTyped', (await hubWrites(page)).length === before,
    JSON.stringify(await hubWrites(page)));

  await page.fill('#typedInput', 'stop_defens');
  await page.click('#approveConfirm');
  await page.waitForTimeout(300);
  const wrong = await page.evaluate(() => ({
    result: document.getElementById('approveResult').getAttribute('data-result'),
    text: document.getElementById('approveResult').textContent,
  }));
  await t.record('hubWrongTypedSendsNothing',
    (await hubWrites(page)).length === before && wrong.result === 'rejected',
    JSON.stringify({ wrong, writes: await hubWrites(page) }));

  await page.fill('#typedInput', 'stop_defense');
  await page.click('#approveConfirm');
  await page.waitForTimeout(700);
  const ok = await page.evaluate(() => ({
    result: document.getElementById('approveResult').getAttribute('data-result'),
    text: document.getElementById('approveResult').textContent,
    receipts: window.__store.local['sb.receipts'] || [],
  }));
  await t.record('hubTypedConfirmExecutes',
    (await hubWrites(page)).length === before + 1 && ok.result === 'ok' && ok.text.includes('已执行'),
    JSON.stringify({ ok, writes: await hubWrites(page) }));
  await t.record('hubReceiptHasEvidence',
    ok.receipts.some((r) => r.action === 'stop_defense' && r.result === 'ok'),
    JSON.stringify(ok.receipts));

  /* ---- 只读动作：免批直接执行 ---- */
  await page.click('#actionList .hub__action[data-type="run_probe"] [data-run-type]');
  await page.waitForTimeout(700);
  const read = await page.evaluate(() => ({
    result: document.getElementById('approveResult').getAttribute('data-result'),
    text: document.getElementById('approveResult').textContent,
    reads: window.__fetches.filter((u) => u.endsWith('/agent/actions/read')).length,
  }));
  await t.record('hubReadActionRunsWithoutApproval',
    read.reads === 1 && read.result === 'ok', JSON.stringify(read));

  /* ---- owner-only：直连 403 → 回落页面同源代跑 ---- */
  await page.click('#actionList .hub__action[data-type="revoke_tokens"] [data-run-type]');
  await page.waitForTimeout(300);
  await page.fill('#typedInput', 'revoke_tokens');
  await page.click('#approveConfirm');
  await page.waitForTimeout(700);
  const revoke = await page.evaluate(() => ({
    result: document.getElementById('approveResult').getAttribute('data-result'),
    text: document.getElementById('approveResult').textContent,
    bridge: window.__bridgeCalls.filter((m) => m.type === 'sb:page-revoke-all').length,
    direct: window.__fetches.filter((u) => u.endsWith('/tokens/revoke-all')).length,
  }));
  await t.record('hubOwnerOnlyFallsBackToBridge',
    revoke.direct === 1 && revoke.bridge === 1 && revoke.result === 'ok' && revoke.text.includes('2'),
    JSON.stringify(revoke));

  /* ---- 解封：对象来自防御快照里的生效封禁 ---- */
  await page.click('#actionList .hub__action[data-type="unban"] [data-run-type]');
  await page.waitForTimeout(300);
  const target = await page.evaluate(() => ({
    visible: !document.getElementById('targetBox').hidden,
    options: Array.from(document.querySelectorAll('#targetSelect option')).map((o) => o.value),
    selected: document.getElementById('targetSelect').value,
  }));
  await t.record('hubUnbanTargetFromBans',
    target.visible === true && target.options.length === 2 && target.selected === '203.0.113.7',
    JSON.stringify(target));
  await page.fill('#typedInput', 'unban');
  await page.click('#approveConfirm');
  await page.waitForTimeout(700);
  const unban = await page.evaluate(() => ({
    result: document.getElementById('approveResult').getAttribute('data-result'),
    text: document.getElementById('approveResult').textContent,
    bridge: window.__bridgeCalls.filter((m) => m.type === 'sb:page-unban').map((m) => m.ip),
  }));
  await t.record('hubUnbanExecutes',
    unban.result === 'ok' && unban.bridge.length === 1 && unban.bridge[0] === '203.0.113.7',
    JSON.stringify(unban));

  /* ---- 无障碍与品牌纪律 ---- */
  const controls = await page.evaluate(probeControls);
  const unnamed = controls.filter((c) => !c.name);
  const unfocusable = controls.filter((c) => c.tabIndex < 0);
  await t.record('hubControlsHaveAccessibleNames', unnamed.length === 0, JSON.stringify(unnamed));
  await t.record('hubControlsAreKeyboardReachable', unfocusable.length === 0, JSON.stringify(unfocusable));

  const rows = await readContrast(page, CONTRAST_HUB);
  logContrast('superbrain/hub', rows);
  await t.record('hubContrastAtLeastAA',
    rows.length === CONTRAST_HUB.length && rows.every((r) => r.ratio >= CONTRAST_MIN),
    `rows=${rows.length}/${CONTRAST_HUB.length} 不达标=${JSON.stringify(rows.filter((r) => r.ratio < CONTRAST_MIN))}`);

  const strike = await page.evaluate(probeStrike);
  await t.record('hubStrikeAreaWithinBudget', strike.ratio <= 0.04, JSON.stringify(strike));
  const badParts = strike.elements.filter(
    (e) => !e.paints.includes('outline') && !/mq-core|pulse--running/.test(e.cls),
  );
  await t.record('hubStrikeOnlyAllowedParts',
    strike.elements.length > 0 && badParts.length === 0, JSON.stringify(strike.elements));

  /* ---- owner-only 动作需要管理台标签页：没有就先禁用并说明原因 ---- */
  const consoleRows = await page.evaluate(() => Array.from(document.querySelectorAll('#actionList .hub__action')).map((n) => ({
    type: n.getAttribute('data-type'),
    console: n.getAttribute('data-console'),
    missing: n.getAttribute('data-console-missing'),
    meta: n.querySelector('.hub__action-meta').textContent,
    disabled: n.querySelector('[data-run-type]').disabled,
  })));
  const consoleOnly = consoleRows.filter((r) => r.console === '1');
  await t.record('hubConsoleOnlyMarked',
    consoleOnly.length === 4 && consoleOnly.every((r) => r.missing === '0' && r.disabled === false)
    && consoleOnly.every((r) => r.meta.includes('经管理台页面代跑'))
    && consoleRows.some((r) => r.type === 'defense_snapshot' && r.console === '0'),
    JSON.stringify(consoleRows));

  await page.evaluate(() => { window.chrome.tabs.query = () => Promise.resolve([]); });
  await page.click('#refreshBtn');
  await page.waitForTimeout(1500);
  const noConsole = await page.evaluate(() => ({
    rows: Array.from(document.querySelectorAll('#actionList .hub__action')).map((n) => ({
      type: n.getAttribute('data-type'),
      console: n.getAttribute('data-console'),
      missing: n.getAttribute('data-console-missing'),
      meta: n.querySelector('.hub__action-meta').textContent,
      disabled: n.querySelector('[data-run-type]').disabled,
    })),
    note: document.getElementById('observeNote').textContent,
  }));
  await t.record('hubConsoleMissingBlocks',
    noConsole.rows.filter((r) => r.console === '1').length === 4
    && noConsole.rows.filter((r) => r.console === '1').every(
      (r) => r.missing === '1' && r.disabled === true && r.meta.includes('需要先打开管理台标签页'))
    && noConsole.rows.some((r) => r.type === 'defense_snapshot' && r.disabled === false)
    && noConsole.note.includes('管理台'),
    JSON.stringify(noConsole));

  /* 禁用的按钮点不动：一个请求都不许发。 */
  const fetchesBefore = await page.evaluate(() => window.__fetches.length);
  await page.evaluate(() => {
    const btn = document.querySelector('#actionList .hub__action[data-type="run_probe"] [data-run-type]');
    if (btn) btn.click();
  });
  await page.waitForTimeout(500);
  const fetchesAfter = await page.evaluate(() => window.__fetches.length);
  await t.record('hubConsoleMissingSendsNothing', fetchesAfter === fetchesBefore,
    `before=${fetchesBefore} after=${fetchesAfter}`);

  await t.shot(page, 'sb-admin-hub.png');
}

async function runHubDegraded(page, t) {
  await page.waitForTimeout(1500);

  const badge = await readBadge(page);
  await t.record('hubDegradedContractLabel',
    badge.source === 'builtin' && badge.version === '1' && badge.text.includes('内置默认'),
    JSON.stringify(badge));

  const view = await page.evaluate(() => ({
    defense: Boolean(document.querySelector('#bodyDefense [data-empty]')),
    evidence: Boolean(document.querySelector('#bodyEvidence [data-empty]')),
    models: Boolean(document.querySelector('#bodyModels [data-empty]')),
    text: document.getElementById('bodyDefense').textContent,
    actions: document.querySelectorAll('#actionList .hub__action').length,
    bodyText: document.querySelector('.hub__body').textContent.trim().length,
  }));
  await t.record('hubDegradedCardsNoData',
    view.defense && view.evidence && view.models && view.text.includes('暂无数据'),
    JSON.stringify(view));
  await t.record('hubDegradedNotBlank', view.bodyText > 0, JSON.stringify(view));
  await t.record('hubDegradedBuiltinActions', view.actions === 3, JSON.stringify(view));

  /* 内置默认契约没有 auth 字段：必须回落到本地表，run_probe 仍要标成「需管理台代跑」。 */
  const rows = await page.evaluate(() => Array.from(document.querySelectorAll('#actionList .hub__action')).map((n) => ({
    type: n.getAttribute('data-type'),
    console: n.getAttribute('data-console'),
    missing: n.getAttribute('data-console-missing'),
  })));
  await t.record('hubDegradedBuiltinConsoleOnly',
    rows.length === 3 && rows.some((r) => r.type === 'run_probe' && r.console === '1' && r.missing === '0')
    && rows.some((r) => r.type === 'stop_defense' && r.console === '0'),
    JSON.stringify(rows));
}

async function runAssistant(page, t) {
  await page.waitForTimeout(1500);

  const receiptsBefore = await page.evaluate(() => (window.__store.local['sb.receipts'] || []).length);

  await page.click('#observeBtn');
  await page.waitForTimeout(600);
  const obs = await page.evaluate(() => ({
    note: document.getElementById('observeNote').textContent,
    boxHidden: document.getElementById('asstBox').hidden,
    options: Array.from(document.querySelectorAll('#asstTarget option')).map((o) => ({
      value: o.value, disabled: o.disabled, text: o.textContent,
    })),
    bridge: window.__bridgeCalls.filter((m) => m.type === 'sb:page-observe').length,
  }));
  await t.record('assistantObserveLists',
    obs.bridge === 1 && obs.boxHidden === false && obs.options.length === 3 && obs.note.includes('3'),
    JSON.stringify(obs));
  await t.record('assistantSecretDisabled',
    obs.options[2].disabled === true && obs.options[2].text.includes('密码框'),
    JSON.stringify(obs.options));

  const receiptsAfterObserve = await page.evaluate(() => (window.__store.local['sb.receipts'] || []).length);
  await t.record('assistantObserveWritesNoReceipt', receiptsAfterObserve === receiptsBefore,
    `before=${receiptsBefore} after=${receiptsAfterObserve}`);

  /* 填入只能落在输入框上：选中的是按钮，执行入口必须禁用。 */
  await page.selectOption('#asstTarget', '0');
  await page.selectOption('#asstKind', 'page_fill');
  await page.waitForTimeout(250);
  const blocked = await page.evaluate(() => document.getElementById('asstRun').disabled);
  await t.record('assistantFillBlockedOnButton', blocked === true, String(blocked));

  await page.selectOption('#asstKind', 'page_click');
  await page.waitForTimeout(250);
  await page.click('#asstRun');
  await page.waitForTimeout(250);
  const typedShown = await page.evaluate(() => !document.getElementById('asstTypedBox').hidden);
  await t.record('assistantTypedGateOpens', typedShown === true, String(typedShown));
  await t.record('assistantNoActBeforeConfirm',
    (await page.evaluate(() => window.__bridgeCalls.filter((m) => m.type === 'sb:page-act').length)) === 0,
    '审批前不得发出执行消息');

  await page.fill('#asstTyped', 'page_clic');
  await page.click('#asstConfirm');
  await page.waitForTimeout(350);
  const wrong = await page.evaluate(() => ({
    acts: window.__bridgeCalls.filter((m) => m.type === 'sb:page-act').length,
    result: document.getElementById('asstResult').getAttribute('data-result'),
  }));
  await t.record('assistantWrongTypedSendsNothing',
    wrong.acts === 0 && wrong.result === 'rejected', JSON.stringify(wrong));

  await page.fill('#asstTyped', 'page_click');
  await page.click('#asstConfirm');
  await page.waitForTimeout(700);
  const ok = await page.evaluate(() => ({
    acts: window.__bridgeCalls.filter((m) => m.type === 'sb:page-act').map((m) => ({
      kind: m.kind, path: m.path, fingerprint: m.fingerprint,
    })),
    result: document.getElementById('asstResult').getAttribute('data-result'),
    text: document.getElementById('asstResult').textContent,
    receipts: window.__store.local['sb.receipts'] || [],
  }));
  await t.record('assistantClickExecutes',
    ok.acts.length === 1 && ok.acts[0].kind === 'click' && ok.acts[0].path === '#saveBtn'
    && ok.acts[0].fingerprint === 'button|button|保存配置' && ok.result === 'ok',
    JSON.stringify(ok));
  await t.record('assistantReceiptHasEvidence',
    ok.receipts.some((r) => r.action === 'page_click' && r.result === 'ok'),
    JSON.stringify(ok.receipts));
}

/* ---------- 场景：权限与暴露资源 ---------- */
const SUPERBRAIN_SOURCES = [
  'background.js', 'sidepanel-muse.js', 'options-muse.js', 'content-scripts/content.js', 'i18n.js',
  ...NEW_SURFACE_SOURCES,
];
const PERMISSION_WHITELIST = ['storage', 'alarms', 'notifications', 'sidePanel'];
const WAR_RESOURCES = [
  'media/mallow-idle.png', 'media/mallow-blink.png', 'media/mallow-wave.png', 'media/mallow-alert.png',
];
const WAR_MATCHES = ['https://marguerite.gxggm.com/*'];
const PERMISSION_CALL_SITES = {
  storage: 'chrome.storage',
  alarms: 'chrome.alarms',
  notifications: 'chrome.notifications',
  sidePanel: 'chrome.sidePanel',
};

async function runPermissions(page, t) {
  const perms = (MANIFEST.permissions || []).slice().sort();
  await t.expectEq('permissionsMatchWhitelist', perms, PERMISSION_WHITELIST.slice().sort());
  await t.expectEq('hostPermissionsSingleSite', MANIFEST.host_permissions || [],
    ['https://marguerite.gxggm.com/*']);
  const war = (MANIFEST.web_accessible_resources || [])[0] || {};
  await t.expectEq('warResourcesExact', (war.resources || []).slice().sort(), WAR_RESOURCES.slice().sort());
  await t.expectEq('warMatchesSiteRoot', war.matches || [], WAR_MATCHES);
  // 回归护栏：浏览器只接受站点根 match pattern。任何带子路径的写法（`/admin/*`、`/admin/`、
  // `/admin*`、`/admin/x`、通配前缀再接 `/admin/*`、`https://*.gxggm.com/admin/*`、带 `:443`、
  // `http://…`、路径后带 `#`）都会被真实 Chromium 判非法并**整包拒载**
  // （CDP `Extensions.loadUnpacked` 原文：`Invalid value for 'web_accessible_resources[0]'.
  // Invalid match pattern.`），所以必须在静态夹具里就红，不能等到真机加载才发现扩展根本没装上。
  await t.expect('warMatchesPathIsRootOnly', () => {
    const matches = war.matches || [];
    if (!matches.length) return false;
    return matches.every((m) => {
      if (typeof m !== 'string' || /[#?\\]/.test(m)) return false;
      let url = null;
      try { url = new URL(m); } catch (err) { return false; }
      return url.protocol === 'https:' && url.host === 'marguerite.gxggm.com'
        && url.pathname === '/*' && url.search === '' && url.hash === '';
    });
  });
  await t.expect('warUsesDynamicUrl', () => war.use_dynamic_url === true);
  await t.expect('minimumChromeVersionSupportsDynamicUrl', () => {
    const min = Number.parseInt(MANIFEST.minimum_chrome_version, 10);
    return Number.isFinite(min) && min >= 117;
  });

  const sources = SUPERBRAIN_SOURCES.map((name) => ({
    name,
    text: fs.readFileSync(path.join(SUPERBRAIN_DIR, name), 'utf8'),
  }));
  const missing = Object.entries(PERMISSION_CALL_SITES)
    .filter(([, needle]) => !sources.some((s) => s.text.includes(needle)))
    .map(([perm]) => perm);
  await t.expect('everyPermissionHasCallSite', () => missing.length === 0, `无调用点：${missing.join(',')}`);
  await t.expect('noTabsPermissionDeclared', () => !perms.includes('tabs'));
  await t.expect('warResourcesAllExist', () => WAR_RESOURCES.every((name) =>
    fs.existsSync(path.join(SUPERBRAIN_DIR, name))));
  // 暴露出去的 4 张头像只有页面挂件会**经 getURL** 去取。判据（比原来的「同文件出现两个子串」更精确，
  // 因为侧栏现在合法地多了一个 getURL("dashboard.html")）：
  //  ① 任何 getURL("字面量") 的参数都不许指向 media/；
  //  ② 提到 media/mallow- 的源文件里，只有内容脚本允许出现「非字面量参数的 getURL」（FRAMES 表间接引用）。
  await t.expect('warMediaOnlyReferencedByContentScript', () => {
    const literal = /getURL\s*\(\s*["']([^"']+)["']/g;
    const indirect = /getURL\s*\(\s*(?!["'])/;
    const offenders = [];
    sources.forEach((s) => {
      literal.lastIndex = 0;
      let m = literal.exec(s.text);
      while (m) {
        if (m[1].startsWith('media/')) offenders.push(`${s.name}：getURL("${m[1]}")`);
        m = literal.exec(s.text);
      }
      if (s.text.includes('media/mallow-') && indirect.test(s.text)
        && s.name !== 'content-scripts/content.js') {
        offenders.push(`${s.name}：提到 media/mallow- 且有非字面量 getURL`);
      }
    });
    const contentScript = sources.find((s) => s.name === 'content-scripts/content.js');
    const viaBridge = Boolean(contentScript) && contentScript.text.includes('media/mallow-')
      && indirect.test(contentScript.text);
    return offenders.length === 0 && viaBridge;
  });
}

/* ---------- 场景：分发一致性（正反两侧读数） ---------- */
async function runDistribution(page, t) {
  const positive = runDist([]);
  await t.expect('distributionCheckExitZero', () => positive.status === 0,
    `exit=${positive.status} ${positive.stderr}`);
  await t.expect('distributionCheckReportClean', () =>
    Boolean(positive.report) && positive.report.ok === true && positive.report.errors.length === 0,
    JSON.stringify(positive.report && positive.report.errors));
  await t.expect('distributionSuperbrainReading', () =>
    Boolean(positive.report)
    && positive.report.readings.superbrain.version === MANIFEST.version
    && /^[0-9a-f]{64}$/.test(positive.report.readings.superbrain.sha256));

  const readme = fs.readFileSync(path.join(lib.EXT_DIR, 'README.md'), 'utf8');
  const pageHtml = fs.readFileSync(path.join(lib.REPO_ROOT, 'website', 'download.html'), 'utf8');
  const zipName = `marguerite-superbrain-extension-${MANIFEST.version}-chrome.zip`;
  await t.expect('readmeSaysSuperbrainNotPublic', () => {
    const row = readme.split(/\r?\n/).find((l) => l.includes('`superbrain`') && l.includes(zipName));
    return Boolean(row) && row.includes('只登记校验值');
  });
  await t.expect('downloadPageHasNoSuperbrainLink', () =>
    pageHtml.includes(zipName) && !pageHtml.includes(`href="https://marguerite.gxggm.com/downloads/${zipName}"`));

  const negative = runDist(['--self-test']);
  await t.expect('distributionSelfTestExitZero', () => negative.status === 0,
    `exit=${negative.status} ${negative.stderr}`);
  await t.expect('distributionNegativesAllRed', () =>
    Boolean(negative.report)
    && negative.report.positive.ok === true
    && negative.report.negatives.length >= 6
    && negative.report.negatives.every((n) => n.caught === true),
    JSON.stringify(negative.report && negative.report.negatives));
  await t.expect('distributionNegativeSubprocessNonZero', () =>
    Boolean(negative.report) && negative.report.subprocess.childExit !== 0
    && negative.report.subprocess.childExit !== null,
    JSON.stringify(negative.report && negative.report.subprocess));
}

/* ---------- 场景：包内死文件棘轮（基线只许收缩） ---------- */
/* 判定口径见 lib/harness.cjs 的 analyzePackageDeadFiles：manifest 入口 → 引用边闭包，闭包之外即死文件。
 *
 * 基线已于 2026-12-14 清空：发布目录里曾混进早期 WXT 原型（extension/.output/chrome-mv3/）的
 * 构建产物（popup.html 整座岛 + 两个无人引用的 chunk / css + 图标来源说明文档，共 9 个），
 * 经用户批准后已从包里删除，所以包内现在必须 **0 死文件** —— 基线为空等于「包里不许有死文件」。
 * 以后若要重新登记死文件，必须先证明它确实删不掉；清理或接线之后同步删条目，基线只许收缩。 */
const DEAD_FILE_BASELINE = [];
/* 合成死文件：磁盘上并不存在，只放进内存清单里，用来证明检测器不是空转。 */
const SYNTHETIC_DEAD_FILE = 'chunks/dead-synthetic-XYZ.js';

async function runDeadFiles(page, t) {
  const files = lib.listPackageFiles(SUPERBRAIN_DIR);
  const readText = lib.readPackageText(SUPERBRAIN_DIR);
  const analysis = lib.analyzePackageDeadFiles({ files, manifest: MANIFEST, readText });
  const baseline = DEAD_FILE_BASELINE.map((entry) => entry.path);
  const newDead = analysis.dead.filter((file) => !baseline.includes(file));
  console.log(
    `[dead-files] files=${analysis.files.length} roots=${analysis.roots.length} ` +
    `reachable=${analysis.reachable.length} dead=${analysis.dead.length} baseline=${baseline.length} ` +
    `:: ${analysis.dead.join(', ') || '（无）'}`,
  );

  // 棘轮：基线之外出现任何新死文件 → 立刻转红。
  t.record('deadFilesWithinBaseline', newDead.length === 0,
    `基线之外的新死文件：${newDead.join(', ')}；当前死文件全集：${analysis.dead.join(', ') || '（无）'}`);

  // 基线诚实性：只能是精确的包内相对路径（不许通配 / 前导斜杠 / 上跳），
  // 且每一条都必须「现在仍然是死文件」—— 清理或接线之后必须同步从基线删条目（只许收缩）。
  const withWhy = (p) => {
    const entry = DEAD_FILE_BASELINE.find((item) => item.path === p);
    return entry ? `${p}（${entry.why}）` : p;
  };
  const inexact = baseline.filter((p) => !p || p.includes('*') || p.startsWith('/') || p.includes('..'));
  const missing = baseline.filter((p) => !analysis.files.includes(p));
  const alive = baseline.filter((p) => analysis.files.includes(p) && !analysis.dead.includes(p));
  t.record('deadFileBaselineEntriesStillDead',
    inexact.length === 0 && missing.length === 0 && alive.length === 0,
    `非精确条目：${inexact.join(', ') || '（无）'}；包里已不存在：${missing.map(withWhy).join(', ') || '（无）'}；` +
    `已被引用（应从基线删除）：${alive.map(withWhy).join(', ') || '（无）'}`);

  // 自证会咬人：同一个检测器 + 内存清单（现有文件 + 一个不存在的合成文件），
  // 合成文件必须被判死，且不得连带改变其余文件的判定（死文件集合只多这一个）；
  // 同时它必须落在「基线之外」—— 也就是同一条棘轮判据会因此转红。
  const withSynthetic = lib.analyzePackageDeadFiles({
    files: files.concat([SYNTHETIC_DEAD_FILE]),
    manifest: MANIFEST,
    readText,
  });
  const syntheticNewDead = withSynthetic.dead.filter((file) => !baseline.includes(file));
  t.record('deadFileDetectorFlagsSyntheticFile',
    withSynthetic.dead.includes(SYNTHETIC_DEAD_FILE)
    && withSynthetic.dead.length === analysis.dead.length + 1
    && analysis.dead.every((file) => withSynthetic.dead.includes(file))
    && syntheticNewDead.length === 1 && syntheticNewDead[0] === SYNTHETIC_DEAD_FILE,
    `合成死文件 ${SYNTHETIC_DEAD_FILE} 判定：dead=${withSynthetic.dead.join(', ') || '（无）'}；` +
    `基线之外=${syntheticNewDead.join(', ') || '（无）'}`);
}

/* ---------- 故障注入（自证会红） ---------- */
const MUTATIONS = {
  'token-disk': {
    describe: 'token 落盘：桩丢弃 storage.local 的 sb.tokenLocal 写入（模拟「记住这台设备」不再落盘）',
    expectRed: ['persistOnWritesLocal', 'optionsSaveWithPersistWritesLocal'],
    expectGreen: ['legacyTokenRemovedFromDisk', 'persistOffRemovesLocal', 'detailHasRunbook'],
    apply(scenario, stub) {
      if (scenario === 'side' || scenario === 'options') stub.dropLocalSetKeys = ['sb.tokenLocal'];
    },
  },
  'detail-drill': {
    describe: '详情下钻：/alerts 响应清空处置手册、异常时间线与误报记录（模拟下钻拿不到证据）',
    expectRed: ['detailHasRunbook', 'detailTimeline', 'detailFalsePositive'],
    expectGreen: ['detailVisible', 'detailSameRoot', 'dueOpensDetail', 'diagnoseVerdict'],
    apply(scenario, stub) {
      if (scenario !== 'side') return;
      const route = stub.routes.find((r) => r.suffix === '/alerts');
      route.body.alerts.forEach((a) => { a.runbook = ''; });
      route.body.abnormal_timeline = [];
      route.body.false_positive_log = [];
    },
  },
  'locked-state': {
    describe: '锁定态：锁定页也返回管理台标签页（模拟锁定态被当成已接通）',
    expectRed: ['lockedNote', 'lockedCards'],
    expectGreen: ['lockedVersionStillShows', 'systemNote', 'maintenanceCard'],
    apply(scenario, stub) {
      if (scenario === 'locked') stub.tabs = [{ id: 1, url: ADMIN_TAB, active: true }];
    },
  },
  'bridge-action': {
    describe: '同源代跑动作：规则诊断 / 升级扫描 / kill-switch 的桥应答改为失败（模拟页面桥不可用）',
    expectRed: [
      'diagnoseVerdict', 'diagnoseSteps', 'escalateResult',
      'escalateEchoesDelivered', 'escalateEchoesUndeliveredWithReason',
      'ksBridgeReceiptOk',
    ],
    expectGreen: [
      'diagnoseWentThroughBridge', 'escalateViaBridge', 'detailHasRunbook',
      'ksBridgeWentThroughPageBridge', 'ksBridgeNoDirectApiWrite',
    ],
    apply(scenario, stub) {
      if (scenario === 'side') {
        stub.bridge['sb:page-diagnose'] = { ok: false, status: 0 };
        stub.bridge['sb:page-escalate-due'] = { ok: false, status: 0 };
      }
      if (scenario === 'ks-bridge') {
        stub.bridge['sb:page-kill-switch'] = { ok: false, status: 0 };
      }
    },
  },
  'due-source': {
    describe: '待升级同源：/status 的计数被拆成独立桩（与 /alerts 的清单不再同源）',
    expectRed: ['dueCountFromSameRoundStatus'],
    expectGreen: ['dueItems', 'dueItemKey', 'dueKeysFromSameRoundResponse', 'detailHasRunbook'],
    apply(scenario, stub) {
      if (scenario !== 'side') return;
      const route = stub.routes.find((r) => r.suffix === '/extension/status');
      route.body.due_escalations = 1;
    },
  },
  'receipt-disk': {
    describe: '回执落盘：桩丢弃 storage.local 的 sb.receipts 写入（模拟回执不再持久化）',
    // 重试是从磁盘读回回执的：落盘没了，重试就找不到那条回执，升级扫描永远停在失败态。
    expectRed: ['receiptsSurviveReload', 'receiptEscalateFields'],
    expectGreen: [
      'receiptAckResultOk', 'receiptAckFields', 'receiptFailureShowsRetry',
      'receiptFalsePositiveFields', 'receiptKillSwitchFields',
    ],
    apply(scenario, stub) {
      if (scenario === 'receipts') stub.dropLocalSetKeys = ['sb.receipts'];
    },
  },
  'pending-card': {
    describe: '待批卡：对话不再返回写动作卡（模拟写动作没有生成待批卡）',
    expectRed: ['chatActionCards', 'chatWriteCardPending'],
    expectGreen: ['noWriteBeforeConfirm', 'chatSourcesRendered', 'chatUnknownActionIgnored'],
    apply(scenario, stub) {
      if (scenario !== 'chat') return;
      const route = stub.routes.find((r) => r.suffix === '/agent/chat');
      route.body.actions = [];
    },
  },
  'read-backfill': {
    describe: '只读回填：只读动作桥应答改为失败（模拟真实结果回填不回来）',
    expectRed: ['readResultBackfilled'],
    expectGreen: ['chatActionCards', 'chatWriteCardPending', 'noWriteBeforeConfirm'],
    apply(scenario, stub) {
      if (scenario !== 'chat') return;
      stub.bridge['sb:page-action-read'] = { ok: false, status: 0 };
    },
  },
  'chat-sources-always': {
    describe: '来源：闲聊那一轮的 chat 响应带上来源（模拟旧服务端无条件挂来源）',
    expectRed: ['chatNoSourcesForChitchat'],
    expectGreen: [
      'chatNoSourcesForFabricatedNumber', 'chatSourcesRendered', 'chatSourceOpensSiteEntry',
    ],
    apply(scenario, stub) {
      if (scenario !== 'chat-nosource') return;
      const route = stub.routes.find((r) => r.suffix === '/agent/chat');
      route.body.sources = [{ label: '值班面板 · 告警与开关', href: '/admin/?view=guardian' }];
    },
  },
  'error-levels': {
    describe: '错误分级：所有故障都改成同一个 500（模拟多级被同一句文案盖住）',
    expectRed: [
      'errorLevelUnauthenticated', 'errorLevelForbidden', 'errorLevelNetwork',
      'errorLevelRatelimit', 'errorLevelModel', 'errorLevelsDistinctTexts',
    ],
    // 服务端错误那一级本来就该判 500：全被盖成 500 时它反而是唯一还对的。
    expectGreen: ['errorEntriesPresent', 'errorLevelServer'],
    apply(scenario, stub) {
      if (scenario !== 'errors') return;
      stub.extra.errorOverride = {
        suffix: '/alerts/digest', status: 500, body: { code: 'HTTP_ERROR', error: 'boom' },
      };
    },
  },
  'stop-generation': {
    describe: '生成可停止：对话请求不再挂起（模拟生成中停不下来）',
    expectRed: ['stopButtonShown', 'stoppedNoteShown'],
    expectGreen: ['stoppedKeepsThread'],
    apply(scenario, stub) {
      if (scenario !== 'stopgen') return;
      stub.extra.initialFault = null;
    },
  },
  'offline-connected': {
    describe: '离线态：网关其实可达（模拟离线被当成已连接）',
    expectRed: ['offlineStateLine', 'offlineErrorCard', 'offlineFootNote'],
    expectGreen: ['offlineKeepsLastKnown'],
    apply(scenario, stub) {
      if (scenario !== 'offline') return;
      stub.extra.initialFault = null;
    },
  },
  'quiet-hours': {
    describe: '静默时段：策略里静默时段被关掉（模拟静默时段照弹通知）',
    expectRed: [
      'notifyQuietHoursNoNotification', 'notifyQuietHoursNoNotificationOnHeartbeat',
      'quietSideNoNotification',
    ],
    expectGreen: [
      'notifyQuietHoursBadgeStillUpdates',
      'quietSideBadgeStillUpdates', 'quietSideStateLineUpdates', 'quietSideAlertRendered',
    ],
    apply(scenario, stub) {
      if (scenario !== 'notify' && scenario !== 'quiet-side') return;
      const caps = stub.local['sb.capabilities'];
      caps.quietHours = { enabled: false, start: '00:00', end: '23:59' };
    },
  },
  'notify-dedupe': {
    describe: '重复告警去重：策略里关掉去重（模拟同一告警反复弹通知）',
    expectRed: ['notifyDedupeNoRepeat'],
    expectGreen: ['notifyQuietHoursNoNotification'],
    apply(scenario, stub) {
      if (scenario !== 'notify') return;
      stub.local['sb.capabilities'].dedupe = false;
    },
  },
  'dashboard-series-missing': {
    describe: '大屏时序缺失：/status/series 路由被拿掉（模拟服务端时序端点没上线）',
    // 探针在线率磁贴优先取时序桶，时序没了就回落到 /extension/status 的 probes（真实数据，不是编的），
    // 所以读数必然变，KPI 这条也必须转红。
    expectRed: [
      'dashHeatStripRendered', 'dashDonutAndSparkRendered',
      'dashAlertBarsRendered', 'dashDueAreaRendered', 'dashKpiValues',
    ],
    expectGreen: [
      'dashLoads', 'dashContractFromServer',
      'dashTopologyRendered', 'dashTimelineRendered', 'dashReceiptsRendered',
    ],
    apply(scenario, stub) {
      if (scenario !== 'dashboard') return;
      stub.routes = stub.routes.filter((r) => r.suffix !== '/status/series?hours=24');
    },
  },
  'popup-action-fails': {
    describe: '弹窗动作失败：kill-switch 写端点返回 500（模拟服务端没执行）',
    expectRed: ['popupTypedConfirmSendsRequest', 'popupReceiptHasEvidence'],
    expectGreen: [
      'popupNoRequestBeforeTypedConfirm', 'popupWrongTypedSendsNothing',
      'popupTopAlert', 'popupTopActionIsTypedConfirm',
    ],
    apply(scenario, stub) {
      if (scenario !== 'popup') return;
      const route = stub.routes.find((r) => r.suffix === '/kill-switch/stop-defense');
      route.status = 500;
      route.body = { code: 'HTTP_ERROR', error: 'boom' };
    },
  },
  'hub-snapshot-shape': {
    describe: '防御快照形状被破坏：status 不是对象（模拟服务端回归），能力卡必须如实反映而不是照旧渲染读数',
    expectRed: ['hubDefenseCard', 'hubContrastAtLeastAA'],
    expectGreen: ['hubContractFromServer', 'hubEvidenceCard', 'hubModelsCard', 'hubTriage', 'hubActionList'],
    apply(scenario, stub) {
      if (scenario !== 'hub') return;
      const ok = DEFENSE_OK();
      stub.routes = stub.routes.map((route) => (route.suffix === '/defense/snapshot'
        ? {
          suffix: '/defense/snapshot',
          body: { connected: true, status: 'nope', bans: ok.bans, locks: ok.locks, config: ok.config },
        }
        : route));
    },
  },
  'assistant-act-nochange': {
    describe: '页面执行后读数没变（模拟点击没生效）：回执必须记「未变更」，不能凭请求发出去了就记已执行',
    expectRed: ['assistantClickExecutes', 'assistantReceiptHasEvidence'],
    expectGreen: ['assistantObserveLists', 'assistantNoActBeforeConfirm', 'assistantWrongTypedSendsNothing'],
    apply(scenario, stub) {
      if (scenario !== 'assistant') return;
      const act = stub.bridge['sb:page-act'];
      stub.bridge['sb:page-act'] = { ok: true, data: { ...act.data, after: { ...act.data.before } } };
    },
  },
};

const DEF = {
  name: 'superbrain',
  /* 大屏与弹窗是 ES 模块：file:// 下模块脚本必须开同源开关才加载得起来。 */
  launchArgs: ['--allow-file-access-from-files'],
  scenarios: [
    {
      name: 'side',
      build: () => track(buildStub('side')),
      open: (page) => openWith(page, SIDE),
      run: runSide,
    },
    {
      name: 'locked',
      build: () => track(buildStub('locked')),
      open: (page) => openWith(page, SIDE),
      run: runLocked,
    },
    {
      name: 'options',
      viewport: { width: 560, height: 900 },
      build: () => track(buildStub('options')),
      open: (page) => openWith(page, OPTS),
      run: runOptions,
    },
    {
      name: 'receipts',
      build: () => track(buildStub('receipts')),
      open: (page) => openWith(page, SIDE),
      run: runReceipts,
    },
    {
      name: 'receipt-cap',
      build: () => track(buildStub('receipt-cap')),
      open: (page) => openWith(page, SIDE),
      run: runReceiptCap,
    },
    {
      name: 'chat',
      build: () => track(buildStub('chat')),
      open: (page) => openWith(page, SIDE),
      run: runChatActions,
    },
    {
      name: 'chat-nosource',
      build: () => track(buildStub('chat-nosource')),
      open: (page) => openWith(page, SIDE),
      run: runChatNoSources,
    },
    {
      name: 'chat-cleanup',
      build: () => track(buildStub('chat-cleanup')),
      open: (page) => openWith(page, SIDE),
      run: runChatCleanup,
    },
    {
      name: 'stopgen',
      build: () => track(buildStub('stopgen')),
      open: (page) => openWith(page, SIDE),
      run: runStopGeneration,
    },
    {
      name: 'errors',
      build: () => track(buildStub('errors')),
      open: (page) => openWith(page, SIDE),
      run: runErrors,
    },
    {
      name: 'errors-bridge',
      build: () => track(buildStub('errors-bridge')),
      open: (page) => openWith(page, SIDE),
      run: runErrorsBridge,
    },
    {
      name: 'offline',
      build: () => track(buildStub('offline')),
      open: (page) => openWith(page, SIDE),
      run: runOffline,
    },
    {
      name: 'ks-bridge',
      build: () => track(buildStub('ks-bridge')),
      open: (page) => openWith(page, SIDE),
      run: runKillSwitchBridge,
    },
    {
      name: 'ks-locked',
      build: () => track(buildStub('ks-locked')),
      open: (page) => openWith(page, SIDE),
      run: runKillSwitchLocked,
    },
    {
      name: 'quiet-side',
      build: () => track(buildStub('quiet-side')),
      open: async (page) => {
        await openWith(page, SIDE);
        await page.evaluate(installNewAlert, NEW_ALERT);
      },
      run: runQuietSide,
    },
    {
      name: 'notify',
      viewport: { width: 560, height: 900 },
      build: () => track(buildStub('notify')),
      open: (page) => openWith(page, OPTS),
      run: runNotify,
    },
    {
      name: 'a11y-keyboard',
      build: () => track(buildStub('a11y')),
      open: (page) => openWith(page, SIDE),
      run: runA11yKeyboard,
    },
    {
      name: 'a11y-motion-i18n',
      build: () => track(buildStub('a11y')),
      open: async (page) => {
        await page.emulateMedia({ reducedMotion: 'reduce' });
        await openWith(page, SIDE);
      },
      run: runA11yMotionI18n,
    },
    {
      name: 'permissions',
      build: () => track(buildStub('a11y')),
      open: (page) => page.goto('about:blank'),
      run: runPermissions,
    },
    {
      name: 'distribution',
      build: () => track(buildStub('a11y')),
      open: (page) => page.goto('about:blank'),
      run: runDistribution,
    },
    {
      name: 'dead-files',
      build: () => ({}),
      open: (page) => page.goto('about:blank'),
      run: runDeadFiles,
    },
    {
      name: 'dashboard',
      viewport: { width: 1180, height: 860 },
      build: () => track(buildStub('dashboard')),
      open: (page) => openWith(page, DASH),
      run: runDashboard,
    },
    {
      name: 'dashboard-degraded',
      viewport: { width: 1180, height: 860 },
      build: () => track(buildStub('dashboard-degraded')),
      open: (page) => openWith(page, DASH),
      run: runDashboardDegraded,
    },
    {
      name: 'dashboard-a11y',
      viewport: { width: 1180, height: 860 },
      build: () => track(buildStub('dashboard-a11y')),
      open: async (page) => {
        await page.emulateMedia({ reducedMotion: 'reduce' });
        await openWith(page, DASH);
      },
      run: runDashboardA11y,
    },
    {
      name: 'popup',
      viewport: { width: 360, height: 620 },
      build: () => track(buildStub('popup')),
      open: (page) => openWith(page, POPUP),
      run: runPopup,
    },
    {
      name: 'popup-console',
      viewport: { width: 360, height: 620 },
      build: () => track(buildStub('popup-console')),
      open: (page) => openWith(page, POPUP),
      run: runPopupConsole,
    },
    {
      name: 'hub',
      viewport: { width: 1280, height: 900 },
      build: () => track(buildStub('hub')),
      open: (page) => openWith(page, HUB),
      run: runHub,
    },
    {
      name: 'hub-degraded',
      viewport: { width: 1280, height: 900 },
      build: () => track(buildStub('hub-degraded')),
      open: (page) => openWith(page, HUB),
      run: runHubDegraded,
    },
    {
      name: 'assistant',
      viewport: { width: 1280, height: 900 },
      build: () => track(buildStub('assistant')),
      open: (page) => openWith(page, HUB),
      run: runAssistant,
    },
    {
      name: 'static-guards',
      build: () => ({}),
      open: (page) => page.goto('about:blank'),
      run: runStaticGuards,
    },
  ],
  mutations: MUTATIONS,
};

module.exports = { ...DEF, MUTATIONS };

if (require.main === module) lib.runCli(DEF);
