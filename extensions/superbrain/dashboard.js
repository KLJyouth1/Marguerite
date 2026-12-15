/* Marguerite 超脑 · 值班大屏（模块脚本）
 *
 * 聚合 + 分诊优先：正常项折叠、异常项（含「读不到数据」）展开。
 * 数据只来自既有只读端点 + 新的 /status/series；缺什么就如实显示「暂无数据」，绝不编数字。
 * 契约端点缺失 / 形状不合法 / 版本更高时，一律降级到内置默认契约并在页头如实标注。
 */

import { t, loadContract, contractLabel } from "./lib/contract.js";
import { call, siteJson, normalizeStatus, errorCardHtml, escapeHtml } from "./lib/api.js";
import {
  createStore, selectKpis, selectTriage, selectProbeHeat, selectProbeUptime,
  selectAlertTrend, selectDueBacklog, selectTopology, selectAbnormalTimeline,
  selectReceipts, fmtTime,
} from "./lib/store.js";
import { heatstrip, bars, area, donut, sparkline, timeline, topology } from "./lib/charts.js";
import { loadReceipts, watchReceipts } from "./lib/actions.js";
import {
  normalizeDefense, normalizeEvidence, normalizeModels,
  defenseTriage, evidenceTriage, modelsTriage,
} from "./lib/snapshots.js";
import {
  defenseCardHtml, evidenceCardHtml, modelsCardHtml, emptyBox, loadingBox,
} from "./lib/cards.js";

const el = (id) => document.getElementById(id);

const store = createStore({
  loading: true,
  status: null,
  alerts: null,
  series: null,
  defense: null,
  evidence: null,
  models: null,
  contractResult: null,
  version: null,
  receipts: [],
  error: null,
  lastSyncAt: null,
});

const isSeries = (data) => Boolean(data) && typeof data === "object"
  && (Array.isArray(data.probes) || Array.isArray(data.alerts) || Array.isArray(data.due));

/* ---------- 渲染 ---------- */

function renderHead(state) {
  document.title = t("dash.pageTitle");
  const badge = el("contractBadge");
  badge.textContent = state.contractResult ? contractLabel(state.contractResult) : t("common.dash");
  badge.setAttribute("data-source", state.contractResult ? state.contractResult.source : "none");
  badge.setAttribute("data-version", state.contractResult ? String(state.contractResult.version) : "");

  const v = state.version;
  const ext = chrome.runtime.getManifest ? chrome.runtime.getManifest().version : "";
  el("versionLine").textContent = v
    ? t("dash.version", {
      version: v.version || t("common.dash"),
      commit: String(v.commit_sha || t("common.dash")).slice(0, 12),
      ext,
    })
    : t("dash.versionUnknown", { ext });
}

function renderError(state) {
  const box = el("errBox");
  if (!state.error) {
    box.hidden = true;
    box.innerHTML = "";
    box.removeAttribute("data-level");
    return;
  }
  box.hidden = false;
  box.className = "err-card";
  box.setAttribute("data-level", state.error.level || "server");
  box.innerHTML = errorCardHtml(state.error, "refresh");
}

function renderTiles(state) {
  const box = el("kpiTiles");
  if (state.loading) { box.innerHTML = loadingBox(); return; }
  box.innerHTML = selectKpis(state).map((tile) => {
    const raw = tile.value;
    const value = raw === null ? null : (tile.id === "lastPatrol" ? fmtTime(raw) : String(raw));
    return `<div class="tile" data-tile="${escapeHtml(tile.id)}" data-tone="${escapeHtml(tile.tone)}">
      <div class="tile__label">${escapeHtml(tile.label)}</div>
      <div class="tile__value${value === null ? " tile__value--unknown" : ""}">${escapeHtml(value === null ? t("common.noData") : value)}</div>
    </div>`;
  }).join("");
}

function flagText(info) {
  if (!info.present) return t("dash.flag.unknown");
  return info.abnormal ? t("dash.flag.abnormal") : t("dash.flag.normal");
}

function applyTriage(id, info) {
  const block = el(id);
  const flag = el(`flag${id.slice(5)}`);
  if (!block) return;
  block.open = Boolean(info.abnormal || !info.present);
  block.setAttribute("data-state", !info.present ? "empty" : (info.abnormal ? "bad" : "ok"));
  if (flag) flag.textContent = flagText(info);
}

function renderProbes(state) {
  const box = el("bodyProbes");
  const heat = selectProbeHeat(state);
  // 热力条只认时序数据：时序端点没上线就如实显示「暂无数据」，不拿别处的数字顶替。
  if (!heat) { box.innerHTML = emptyBox(); return; }
  const uptime = selectProbeUptime(state);
  const parts = [];
  if (uptime) {
    parts.push(donut(uptime.up, uptime.total, { label: t("chart.donut", { pct: uptime.pct }) }));
    parts.push(`<div class="block__note" data-uptime="${uptime.pct}">${escapeHtml(t("dash.uptime", {
      up: uptime.up, total: uptime.total, pct: uptime.pct,
    }))}</div>`);
  }
  if (heat) {
    parts.push(`<div class="heat-rows">${heat.map((row) => {
      const ratios = row.buckets.map((b) => (b.total ? Math.round((b.up / b.total) * 100) : 0));
      const spark = sparkline(ratios, { label: t("chart.spark", { name: row.name }) });
      return `<div class="heat-row" data-probe="${escapeHtml(row.name)}">
        <span class="heat-row__name">${escapeHtml(row.name)}</span>
        ${heatstrip(row.buckets, { label: t("chart.heat", { name: row.name }) })}
        ${spark}
      </div>`;
    }).join("")}</div>`);
  }
  box.innerHTML = parts.join("");
}

function renderAlerts(state) {
  const box = el("bodyAlerts");
  const trend = selectAlertTrend(state);
  if (!trend) { box.innerHTML = emptyBox(); return; }
  const groups = trend.map((row) => ({
    label: fmtTime(row.t),
    values: [
      { name: "created", value: row.created, tone: "main" },
      { name: "acked", value: row.acked, tone: "alt" },
    ],
  }));
  box.innerHTML = `${bars(groups, { label: t("chart.bars") })}
    <div class="block__legend">
      <span><i class="legend__created"></i>${escapeHtml(t("dash.legend.created"))}</span>
      <span><i class="legend__acked"></i>${escapeHtml(t("dash.legend.acked"))}</span>
    </div>`;
}

function renderDue(state) {
  const box = el("bodyDue");
  const due = selectDueBacklog(state);
  if (!due) { box.innerHTML = emptyBox(); return; }
  box.innerHTML = `${area(due.map((row) => row.count), { label: t("chart.area") })}
    <div class="block__note">${escapeHtml(t("dash.dueLatest", { n: due[due.length - 1].count }))}</div>`;
}

function renderTopology(state) {
  const box = el("bodyTopology");
  const model = selectTopology(state);
  if (!model || !model.edges.length) { box.innerHTML = emptyBox(); return; }
  box.innerHTML = topology(model, { label: t("chart.topology", {
    services: model.services.length, probes: model.probes.length, edges: model.edges.length,
  }) });
}

function renderTimeline(state) {
  const box = el("bodyTimeline");
  const rows = selectAbnormalTimeline(state);
  if (!rows.length) { box.innerHTML = emptyBox(); return; }
  const shown = rows.slice(-8);
  box.innerHTML = `<div class="timeline-rows">
    ${timeline(shown.length, { label: t("chart.timeline", { n: shown.length }) })}
    <ul class="timeline-list">${shown.map((row) => `<li>
      ${escapeHtml(row.service || t("timeline.probe"))} · ${escapeHtml(row.status || "")}
      <span>${escapeHtml(fmtTime(row.created_at))}${row.evidence ? ` · ${escapeHtml(String(row.evidence).slice(0, 120))}` : ""}</span>
    </li>`).join("")}</ul>
  </div>`;
}

function renderReceipts(state) {
  const box = el("bodyReceipts");
  const rows = selectReceipts(state);
  if (!rows.length) { box.innerHTML = emptyBox(); return; }
  box.innerHTML = `<ul class="receipt-list">${rows.slice().reverse().slice(0, 8).map((row) => `<li class="receipt-row" data-result="${escapeHtml(row.result || "")}">
    ${escapeHtml(row.actionLabel || row.action || "")}
    <span>${escapeHtml(t("receipt.target"))}${escapeHtml(row.targetLabel || row.target || t("receipt.noTarget"))}</span>
    <span>${escapeHtml(t("receipt.time"))}${escapeHtml(fmtTime(row.at))}</span>
    <span>${escapeHtml(t("receipt.result"))}${escapeHtml(row.result === "ok" ? t("receipt.ok") : row.result === "noop" ? t("receipt.noop") : t("receipt.failed"))}</span>
  </li>`).join("")}</ul>`;
}

function renderFoot(state) {
  const foot = el("footNote");
  if (state.loading) { foot.textContent = t("common.loading"); return; }
  if (state.error) {
    foot.textContent = t("dash.footError", { detail: state.error.detail || "" });
    return;
  }
  foot.textContent = state.lastSyncAt
    ? t("dash.lastSync", { time: fmtTime(state.lastSyncAt) })
    : t("dash.footEmpty");
}

function renderCards(state) {
  el("bodyDefense").innerHTML = state.loading ? loadingBox() : defenseCardHtml(state.defense);
  el("bodyEvidence").innerHTML = state.loading ? loadingBox() : evidenceCardHtml(state.evidence);
  el("bodyModels").innerHTML = state.loading ? loadingBox() : modelsCardHtml(state.models);
}

function renderAll(state) {
  renderHead(state);
  renderError(state);
  renderTiles(state);
  const triage = selectTriage(state);
  applyTriage("blockProbes", triage.probes);
  applyTriage("blockAlerts", triage.alerts);
  applyTriage("blockDue", triage.due);
  applyTriage("blockTopology", triage.topology);
  applyTriage("blockTimeline", triage.timeline);
  applyTriage("blockReceipts", triage.receipts);
  applyTriage("blockDefense", defenseTriage(state.defense));
  applyTriage("blockEvidence", evidenceTriage(state.evidence));
  applyTriage("blockModels", modelsTriage(state.models));
  if (state.loading) {
    ["bodyProbes", "bodyAlerts", "bodyDue", "bodyTopology", "bodyTimeline", "bodyReceipts"]
      .forEach((id) => { el(id).innerHTML = loadingBox(); });
  } else {
    renderProbes(state);
    renderAlerts(state);
    renderDue(state);
    renderTopology(state);
    renderTimeline(state);
    renderReceipts(state);
  }
  renderCards(state);
  renderFoot(state);
}

/* ---------- 取数 ---------- */

async function loadAll(force, silent) {
  /* 挂墙自动刷新走 silent：不打「读取中」，旧读数留到新读数回来再换，避免整屏闪一下。 */
  if (!silent) store.setState({ loading: true });
  const [statusRes, alertsRes, seriesRes, defenseRes, evidenceRes, modelsRes, versionRes] = await Promise.all([
    call("GET", "/extension/status"),
    call("GET", "/alerts"),
    call("GET", "/status/series?hours=24"),
    call("GET", "/defense/snapshot"),
    call("GET", "/evidence/snapshot"),
    call("GET", "/models/snapshot"),
    siteJson("/api/version"),
  ]);
  const receipts = await loadReceipts(chrome.storage.local);
  const contractResult = await loadContract({ call, force: Boolean(force) });

  const error = !statusRes.ok ? statusRes : (!alertsRes.ok ? alertsRes : null);
  store.setState({
    loading: false,
    status: statusRes.ok ? normalizeStatus(statusRes.data) : null,
    alerts: alertsRes.ok ? (alertsRes.data || {}) : null,
    series: seriesRes.ok && isSeries(seriesRes.data) ? seriesRes.data : null,
    defense: defenseRes.ok ? normalizeDefense(defenseRes.data) : null,
    evidence: evidenceRes.ok ? normalizeEvidence(evidenceRes.data) : null,
    models: modelsRes.ok ? normalizeModels(modelsRes.data) : null,
    version: versionRes || null,
    receipts,
    contractResult,
    error,
    lastSyncAt: error ? null : new Date().toISOString(),
  });
}

/* ---------- 启动 ---------- */

async function init() {
  await self.SB_I18N.ready();
  self.SB_I18N.onChange(() => renderAll(store.getState()));
  store.subscribe((state) => renderAll(state));

  el("refreshBtn").addEventListener("click", () => { void loadAll(true); });
  el("langBtn").addEventListener("click", () => { void self.SB_I18N.toggle(); });
  /* 多屏联动：侧栏 / 弹窗 / 操控台写下回执，大屏跟着重画。 */
  watchReceipts(() => {
    void loadReceipts(chrome.storage.local).then((rows) => store.setState({ receipts: rows }));
  });
  /* 值班大屏是挂墙看的：每 60 秒自己刷一次；页面不可见时不刷（省电，也不堆请求）。 */
  setInterval(() => { if (!document.hidden) void loadAll(false, true); }, 60000);
  el("openHub").addEventListener("click", () => {
    chrome.windows.create({
      url: chrome.runtime.getURL("hub.html"),
      type: "popup",
      width: 1280,
      height: 860,
    });
  });
  document.addEventListener("click", (event) => {
    const open = event.target.closest("[data-err-open]");
    if (open) { chrome.tabs.create({ url: open.getAttribute("data-err-open") }); return; }
    const retry = event.target.closest("[data-err-retry]");
    if (retry) { void loadAll(true); }
  });

  renderAll(store.getState());
  await loadAll(false);
}

init();
