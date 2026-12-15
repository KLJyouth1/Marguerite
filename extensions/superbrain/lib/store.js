/* Marguerite 超脑 · 极小可订阅状态仓库 + 选择器
 *
 * 界面只读 store：渲染函数一律从 select*(state) 取值，不再各自散落全局变量。
 * 选择器是纯函数（只依赖 state 与词条表），缺数据一律返回 null / 空数组，
 * 由界面如实显示「暂无数据」——选择器自己绝不编数字。
 *
 * state 形状：
 *   { loading, status, alerts, series, contractResult, version, receipts,
 *     error, lastSyncAt }
 */

import { t } from "./contract.js";

export function createStore(initial) {
  let state = Object.freeze({ ...(initial || {}) });
  const listeners = new Set();

  const notify = (prev) => {
    listeners.forEach((fn) => {
      try { fn(state, prev); } catch { /* 单个订阅者出错不影响其他订阅者 */ }
    });
  };

  return {
    getState: () => state,
    setState(patch) {
      const next = typeof patch === "function" ? patch(state) : patch;
      if (!next || typeof next !== "object") return state;
      const prev = state;
      state = Object.freeze({ ...state, ...next });
      notify(prev);
      return state;
    },
    subscribe(fn) {
      if (typeof fn !== "function") return () => {};
      listeners.add(fn);
      return () => { listeners.delete(fn); };
    },
    select(selector) {
      return selector(state);
    },
  };
}

/* ---------- 基础工具 ---------- */

const num = (v) => (typeof v === "number" && Number.isFinite(v) ? v : null);
const list = (v) => (Array.isArray(v) ? v : []);
const str = (v) => (typeof v === "string" && v.trim() !== "" ? v : "");

const SEVERITY_RANK = { critical: 3, page: 3, warning: 2, ticket: 2, info: 1 };

function severityRank(alert) {
  return SEVERITY_RANK[alert && alert.severity] || 0;
}

function timeOf(value) {
  const ms = Date.parse(value);
  return Number.isFinite(ms) ? ms : null;
}

/** 时间展示：与侧栏同一口径（月/日 时:分）。 */
export function fmtTime(iso) {
  if (!iso) return "";
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return String(iso);
  const p = (n) => String(n).padStart(2, "0");
  return `${d.getMonth() + 1}/${d.getDate()} ${p(d.getHours())}:${p(d.getMinutes())}`;
}

/* ---------- 选择器 ---------- */

export function selectStatus(state) {
  return (state && state.status) || null;
}

/** 探针在线率：优先用时序桶（up/total），否则用状态里的 probes；两者都没有就是 null。 */
export function selectProbeUptime(state) {
  const series = state && state.series;
  if (series && Array.isArray(series.probes) && series.probes.length) {
    let up = 0;
    let total = 0;
    series.probes.forEach((probe) => {
      list(probe && probe.buckets).forEach((bucket) => {
        const u = num(bucket && bucket.up);
        const n = num(bucket && bucket.total);
        if (u !== null) up += u;
        if (n !== null) total += n;
      });
    });
    if (total > 0) return { up, total, pct: Math.round((up / total) * 1000) / 10 };
  }
  const probes = list(state && state.status && state.status.probes);
  if (probes.length) {
    const up = probes.filter((p) => p && p.ok === true).length;
    return { up, total: probes.length, pct: Math.round((up / probes.length) * 1000) / 10 };
  }
  return null;
}

/** 最近一次巡检时间：状态时间线与异常时间线里取最新的一条。 */
export function selectLastPatrol(state) {
  const pools = [
    list(state && state.status && state.status.timeline),
    list(state && state.alerts && state.alerts.abnormal_timeline),
  ];
  let best = null;
  pools.forEach((pool) => pool.forEach((entry) => {
    const ms = timeOf(entry && entry.created_at);
    if (ms !== null && (best === null || ms > best)) best = ms;
  }));
  return best === null ? null : new Date(best).toISOString();
}

export function selectAlertTrend(state) {
  const series = state && state.series;
  if (!series || !Array.isArray(series.alerts) || !series.alerts.length) return null;
  return series.alerts.map((row) => ({
    t: str(row && row.t),
    created: num(row && row.created) || 0,
    acked: num(row && row.acked) || 0,
  }));
}

export function selectDueBacklog(state) {
  const series = state && state.series;
  if (!series || !Array.isArray(series.due) || !series.due.length) return null;
  return series.due.map((row) => ({ t: str(row && row.t), count: num(row && row.count) || 0 }));
}

/** 探针在线率热力条：每个探针一条桶序列。 */
export function selectProbeHeat(state) {
  const series = state && state.series;
  if (!series || !Array.isArray(series.probes) || !series.probes.length) return null;
  return series.probes.map((probe) => ({
    name: str(probe && probe.name) || t("timeline.probe"),
    buckets: list(probe && probe.buckets).map((bucket) => ({
      t: str(bucket && bucket.t),
      up: num(bucket && bucket.up) || 0,
      total: num(bucket && bucket.total) || 0,
    })),
  }));
}

/** 服务 ↔ 探针拓扑：只画数据里真有的关联（探针自己声明的 service），不按名字猜。 */
export function selectTopology(state) {
  const services = new Set();
  list(state && state.alerts && state.alerts.alerts).forEach((a) => { if (str(a && a.service)) services.add(a.service); });
  list(state && state.alerts && state.alerts.abnormal_timeline).forEach((e) => { if (str(e && e.service)) services.add(e.service); });
  const probes = [];
  const edges = [];
  list(state && state.status && state.status.probes).forEach((probe) => {
    const name = str(probe && probe.name);
    if (!name) return;
    probes.push({ name, ok: probe && probe.ok === true });
    const service = str(probe && probe.service);
    if (service) {
      services.add(service);
      edges.push({ from: name, to: service });
    }
  });
  if (!services.size && !probes.length) return null;
  return {
    services: [...services].sort(),
    probes,
    edges,
  };
}

export function selectAbnormalTimeline(state) {
  return list(state && state.alerts && state.alerts.abnormal_timeline);
}

/** 最紧急的一条未确认告警：级别最高优先，同级取最早创建的。 */
export function selectTopAlert(state) {
  const pool = list(state && state.alerts && state.alerts.alerts)
    .filter((a) => a && !a.acknowledged_at);
  if (!pool.length) return null;
  return pool.slice().sort((a, b) => {
    const rank = severityRank(b) - severityRank(a);
    if (rank !== 0) return rank;
    const ta = timeOf(a.created_at);
    const tb = timeOf(b.created_at);
    if (ta === null || tb === null) return 0;
    return ta - tb;
  })[0];
}

export function selectReceipts(state) {
  return list(state && state.receipts);
}

/** KPI 磁贴：值缺失就是 null（界面显示「暂无数据」），绝不补 0。 */
export function selectKpis(state) {
  const st = (state && state.status) || {};
  const unacked = num(st.alerts_unacknowledged);
  const due = num(st.due_escalations);
  const ksMode = str(st.kill_switch_mode) || str(st.kill_switch && st.kill_switch.mode);
  const defense = str(st.defense_effective_mode);
  const uptime = selectProbeUptime(state);
  const lastPatrol = selectLastPatrol(state);
  const defenseOff = ksMode === "defense_stopped" || ksMode === "manual" || defense === "log_only";

  return [
    {
      id: "unacked", label: t("dash.kpi.unacked"),
      value: unacked === null ? null : String(unacked),
      tone: unacked === null ? "unknown" : (unacked > 0 ? "bad" : "ok"),
    },
    {
      id: "due", label: t("dash.kpi.due"),
      value: due === null ? null : String(due),
      tone: due === null ? "unknown" : (due > 0 ? "bad" : "ok"),
    },
    {
      id: "killswitch", label: t("dash.kpi.killSwitch"),
      value: ksMode || null,
      tone: ksMode ? (defenseOff ? "bad" : "ok") : "unknown",
    },
    {
      id: "defense", label: t("dash.kpi.defense"),
      value: defense || null,
      tone: defense ? (defense === "log_only" ? "bad" : "ok") : "unknown",
    },
    {
      id: "probeUp", label: t("dash.kpi.probeUp"),
      value: uptime ? `${uptime.pct}%` : null,
      tone: uptime ? (uptime.up === uptime.total ? "ok" : "bad") : "unknown",
    },
    {
      id: "lastPatrol", label: t("dash.kpi.lastPatrol"),
      value: lastPatrol,
      tone: lastPatrol ? "ok" : "unknown",
    },
  ];
}

/** 分诊：每个区块是「异常」还是「正常」；正常项折叠、异常项展开。 */
export function selectTriage(state) {
  const uptime = selectProbeUptime(state);
  const trend = selectAlertTrend(state);
  const due = selectDueBacklog(state);
  const timeline = selectAbnormalTimeline(state);
  const receipts = selectReceipts(state);
  const topology = selectTopology(state);
  const heat = selectProbeHeat(state);

  const unackedBacklog = trend
    ? trend.reduce((sum, row) => sum + Math.max(0, row.created - row.acked), 0)
    : 0;

  return {
    probes: {
      present: Boolean(heat),
      abnormal: Boolean(heat && uptime && uptime.up < uptime.total),
    },
    alerts: {
      present: Boolean(trend),
      abnormal: Boolean(trend && unackedBacklog > 0),
    },
    due: {
      present: Boolean(due),
      abnormal: Boolean(due && due.some((row) => row.count > 0)),
    },
    topology: {
      present: Boolean(topology && topology.edges.length),
      abnormal: Boolean(topology && topology.probes.some((p) => p.ok === false)),
    },
    timeline: {
      present: timeline.length > 0,
      abnormal: timeline.length > 0,
    },
    receipts: {
      present: receipts.length > 0,
      abnormal: receipts.some((r) => r && r.result === "failed"),
    },
  };
}
