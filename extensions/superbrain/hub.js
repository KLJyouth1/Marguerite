/* Marguerite 超脑 · 操控台（模块脚本）
 *
 * 一屏三件事，全部走 lib/ 分层：
 *   左：只读能力卡（防御快照 / 审计证据链 / 模型与预算）——读不到就如实显示「暂无数据」；
 *   中：动作台（契约声明、扩展支持执行的动作，按 tier 走审批）；
 *   右：浏览器助理（观察管理台页面 → 选目标 → 打字确认 → 执行 → 比对页面读数）。
 * 底：回执（与侧栏同一处存储 sb.receipts）。
 *
 * 规矩（与弹窗 / 大屏同一套）：
 *   - 未通过审批之前，一个请求都不发；
 *   - 成功与否只看外部副作用证据，页面读数没变就记「未变更」；
 *   - 缺数据一律如实标注，不编数字。
 */

import {
  t, loadContract, contractLabel, actionOf, approvalOf, actionLabel, actionImpact,
} from "./lib/contract.js";
import { call, siteJson, normalizeStatus, errorCardHtml, escapeHtml, ADMIN_TAB_PATTERN } from "./lib/api.js";
import { createStore, fmtTime } from "./lib/store.js";
import {
  normalizeDefense, normalizeEvidence, normalizeModels,
  defenseTriage, evidenceTriage, modelsTriage,
} from "./lib/snapshots.js";
import {
  defenseCardHtml, evidenceCardHtml, modelsCardHtml, emptyBox, loadingBox,
} from "./lib/cards.js";
import {
  createActionBus, setContract, run, loadReceipts, watchReceipts, SUPPORTED_ACTIONS, needsConsole,
} from "./lib/actions.js";

const el = (id) => document.getElementById(id);
const list = (v) => (Array.isArray(v) ? v : []);

const store = createStore({
  loading: true,
  status: null,
  alerts: null,
  defense: null,
  evidence: null,
  models: null,
  contractResult: null,
  version: null,
  receipts: [],
  error: null,
  lastSyncAt: null,
  approve: null,
  observe: null,
  observeNote: "",
  consoleOpen: false,
});

const bus = createActionBus({ call, actor: "" });

/* ---------- 头部 / 错误 / 页脚 ---------- */

function renderHead(state) {
  document.title = t("hub.pageTitle");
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

function renderFoot(state) {
  const foot = el("footNote");
  if (state.loading) { foot.textContent = t("common.loading"); return; }
  if (state.error) { foot.textContent = t("dash.footError", { detail: state.error.detail || "" }); return; }
  foot.textContent = state.lastSyncAt
    ? t("dash.lastSync", { time: fmtTime(state.lastSyncAt) })
    : t("dash.footEmpty");
}

/* ---------- 能力卡 ---------- */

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

function renderDefense(state) {
  const box = el("bodyDefense");
  box.innerHTML = state.loading ? loadingBox() : defenseCardHtml(state.defense);
}

function renderEvidence(state) {
  const box = el("bodyEvidence");
  box.innerHTML = state.loading ? loadingBox() : evidenceCardHtml(state.evidence);
}

function renderModels(state) {
  const box = el("bodyModels");
  box.innerHTML = state.loading ? loadingBox() : modelsCardHtml(state.models);
}

/* ---------- 动作台 ---------- */

const TARGET_KINDS = { ack_alert: "alert", false_positive: "rootCause", unban: "ip" };
const TIER_ORDER = ["read", "write", "write_high", "browser"];

function candidatesFor(type, state) {
  const kind = TARGET_KINDS[type];
  if (kind === "alert") {
    return list(state.alerts && state.alerts.alerts)
      .filter((a) => a && !a.acknowledged_at)
      .map((a) => ({
        value: a.key || a.dedupKey || "",
        label: `${a.name || a.title || t("list.untitled")} · ${a.root_cause || ""}`,
      }))
      .filter((c) => c.value);
  }
  if (kind === "rootCause") {
    const seen = new Set();
    const out = [];
    list(state.alerts && state.alerts.alerts).forEach((a) => {
      const rc = a && a.root_cause;
      if (!rc || seen.has(rc)) return;
      seen.add(rc);
      out.push({ value: rc, label: rc });
    });
    return out;
  }
  if (kind === "ip") {
    return list(state.defense && state.defense.bans)
      .map((ban) => ({ value: ban.ip, label: `${ban.ip} · ${ban.reason || t("common.dash")}` }));
  }
  return [];
}

function executableActions(state) {
  const contract = state.contractResult ? state.contractResult.contract : null;
  const declared = list(contract && contract.actions).filter((a) => a && SUPPORTED_ACTIONS.includes(a.type));
  return declared.slice().sort((a, b) => TIER_ORDER.indexOf(a.tier) - TIER_ORDER.indexOf(b.tier));
}

function renderActions(state) {
  const box = el("actionList");
  const note = el("actionNote");
  if (state.loading) { box.innerHTML = loadingBox(); note.textContent = t("common.loading"); return; }
  const contract = state.contractResult ? state.contractResult.contract : null;
  const declared = list(contract && contract.actions);
  const supported = executableActions(state);
  const unsupported = declared.length - supported.length;
  note.textContent = unsupported > 0 ? t("hub.unsupportedNote", { n: unsupported }) : t("hub.actionsNote");
  if (!supported.length) { box.innerHTML = emptyBox(); return; }
  box.innerHTML = supported.map((action) => {
    const approval = approvalOf(contract, action.tier);
    const kind = TARGET_KINDS[action.type] || "";
    const candidates = kind ? candidatesFor(action.type, state) : [];
    const noCandidates = Boolean(kind) && candidates.length === 0;
    /* owner-only 的端点只能经已登录的管理台页面代跑：没有管理台标签页就先禁用并说明原因。 */
    const consoleOnly = needsConsole(action);
    const noConsole = consoleOnly && !state.consoleOpen;
    const blocked = noCandidates || noConsole;
    const meta = [
      t(`bus.approval.${approval}`),
      noCandidates ? t("hub.noCandidates") : "",
      consoleOnly ? t(noConsole ? "hub.consoleMissing" : "hub.viaConsole") : "",
    ].filter(Boolean).join(" · ");
    return `<div class="hub__action" data-type="${escapeHtml(action.type)}" data-tier="${escapeHtml(action.tier)}" data-approval="${escapeHtml(approval)}" data-blocked="${blocked ? "1" : "0"}" data-console="${consoleOnly ? "1" : "0"}" data-console-missing="${noConsole ? "1" : "0"}">
      <div class="hub__action-main">
        <div class="hub__action-label">${escapeHtml(actionLabel(action))}</div>
        <div class="hub__action-impact">${escapeHtml(actionImpact(action))}</div>
        <div class="hub__action-meta">${escapeHtml(meta)}</div>
      </div>
      <button type="button" class="mini" data-run-type="${escapeHtml(action.type)}"${blocked ? " disabled" : ""}>${escapeHtml(approval === "none" ? t("popup.run") : t("popup.review"))}</button>
    </div>`;
  }).join("");
}

function renderApprove(state) {
  const box = el("approveBox");
  const picked = state.approve;
  if (!picked) {
    box.hidden = true;
    box.removeAttribute("data-type");
    box.removeAttribute("data-approval");
    return;
  }
  box.hidden = false;
  box.setAttribute("data-type", picked.type);
  box.setAttribute("data-approval", picked.approval);
  el("approveLabel").textContent = picked.label;
  el("approveImpact").textContent = `${picked.impact} · ${t(`bus.approval.${picked.approval}`)}`;

  const targetBox = el("targetBox");
  targetBox.hidden = !picked.needsTarget;
  if (picked.needsTarget) {
    const select = el("targetSelect");
    const current = select.value;
    select.innerHTML = picked.candidates
      .map((c) => `<option value="${escapeHtml(c.value)}">${escapeHtml(c.label)}</option>`).join("");
    if (current && picked.candidates.some((c) => c.value === current)) select.value = current;
  }

  const typed = el("typedBox");
  typed.hidden = picked.approval !== "typed_confirm";
  el("typedHint").textContent = picked.approval === "typed_confirm"
    ? t("popup.typedHint", { type: picked.type })
    : t("popup.confirmHint");
}

function resultText(result) {
  if (!result.plan) return result.reason;
  if (!result.outcome) return result.reason;
  if (result.outcome.result === "ok") return t("card.done", { summary: result.outcome.summary || "" });
  if (result.outcome.result === "noop") return t("card.noop", { reason: result.outcome.reason || "" });
  return `${t("receipt.failed")}：${result.outcome.reason || ""}`;
}

async function executeApprove(approvalInput) {
  const picked = store.getState().approve;
  if (!picked) return;
  const target = picked.needsTarget ? el("targetSelect").value : "";
  const result = await run(bus, picked.type, target, approvalInput);
  const box = el("approveResult");
  box.setAttribute("data-result", result.outcome ? result.outcome.result : "rejected");
  box.textContent = resultText(result);
  /* 真的发出去了才清打字框；审批没过时留着让人改。 */
  if (result.outcome) el("typedInput").value = "";
  store.setState({ receipts: await loadReceipts(chrome.storage.local) });
}

function openApprove(type) {
  const state = store.getState();
  const contract = state.contractResult ? state.contractResult.contract : null;
  const action = actionOf(contract, type);
  if (!action) return;
  /* 按钮已经禁用；这里是第二道闸：没有管理台标签页时 owner-only 动作一个请求都不许发。 */
  if (needsConsole(action) && !state.consoleOpen) {
    store.setState({ approve: null });
    el("actionNote").textContent = t("hub.consoleMissing");
    return;
  }
  const approval = approvalOf(contract, action.tier);
  const kind = TARGET_KINDS[type] || "";
  const candidates = kind ? candidatesFor(type, state) : [];
  if (kind && !candidates.length) {
    store.setState({ approve: null });
    el("actionNote").textContent = t("hub.noCandidates");
    return;
  }
  el("approveResult").textContent = "";
  el("approveResult").removeAttribute("data-result");
  el("typedInput").value = "";
  store.setState({
    approve: {
      type,
      label: actionLabel(action),
      impact: actionImpact(action),
      approval,
      needsTarget: Boolean(kind),
      candidates,
    },
  });
  if (approval === "none") { void executeApprove({}); }
  else if (approval === "typed_confirm") { el("typedInput").focus(); }
}

/* ---------- 浏览器助理 ---------- */

const ASST_REASONS = {
  STALE: "asst.reason.STALE",
  DISABLED: "asst.reason.DISABLED",
  SECRET_FIELD: "asst.reason.SECRET_FIELD",
  NO_TARGET: "asst.reason.NO_TARGET",
};
const reasonText = (code) => (ASST_REASONS[code] ? t(ASST_REASONS[code]) : "");

const fillable = (item) => Boolean(item) && (item.tag === "input" || item.tag === "textarea") && !item.secret;

function selectedItem() {
  const obs = store.getState().observe;
  if (!obs) return null;
  const index = Number(el("asstTarget").value);
  return list(obs.items).find((item) => item.index === index) || null;
}

function renderAssistant(state) {
  const note = el("observeNote");
  const box = el("asstBox");
  if (state.loading) { note.textContent = t("common.loading"); box.hidden = true; return; }
  /* 观察说明存在 store 里：刷新时不会被「读取中…」盖住后一直留着。 */
  note.textContent = state.observeNote || (state.consoleOpen ? "" : t("asst.needConsole"));
  const obs = state.observe;
  if (!obs) { box.hidden = true; return; }
  box.hidden = false;

  const select = el("asstTarget");
  const current = select.value;
  select.innerHTML = list(obs.items).map((item) => {
    const marks = [];
    if (item.secret) marks.push(t("asst.secret"));
    if (item.disabled) marks.push(t("asst.disabled"));
    const label = t("asst.item", {
      index: item.index,
      role: item.role || item.tag,
      text: item.text || t("common.dash"),
    }) + (marks.length ? ` · ${marks.join(" · ")}` : "");
    const disabled = item.secret || item.disabled ? " disabled" : "";
    return `<option value="${item.index}"${disabled}>${escapeHtml(label)}</option>`;
  }).join("");
  if (current && list(obs.items).some((item) => String(item.index) === current)) select.value = current;

  const kind = el("asstKind").value;
  const item = selectedItem();
  el("asstValueBox").hidden = kind !== "page_fill";
  el("asstRun").disabled = kind === "page_fill" && !fillable(item);
}

function assistantText(result) {
  if (!result.plan) return result.reason;
  if (!result.outcome) return result.reason;
  const code = result.res && result.res.reason;
  if (result.outcome.result === "failed" && code) return reasonText(code);
  return resultText(result);
}

function showAssistantResult(result, extra) {
  const box = el("asstResult");
  box.setAttribute("data-result", result.outcome ? result.outcome.result : "rejected");
  box.textContent = extra || assistantText(result);
}

async function observePage() {
  const result = await run(bus, "page_observe", "", {}, null, { skipReceipt: true });
  if (result.res && result.res.ok && result.res.data) {
    store.setState({
      observe: result.res.data,
      observeNote: t("asst.items", { n: result.res.data.count }),
    });
  } else {
    const code = result.res && result.res.reason;
    store.setState({
      observe: null,
      observeNote: code ? reasonText(code) : assistantText(result),
    });
  }
  el("asstResult").textContent = "";
  el("asstResult").removeAttribute("data-result");
}

async function executeAssistant() {
  const item = selectedItem();
  const kind = el("asstKind").value === "page_fill" ? "page_fill" : "page_click";
  if (!item) { showAssistantResult({ plan: null, reason: t("asst.reason.NO_TARGET") }); return; }
  if (kind === "page_fill" && !fillable(item)) {
    showAssistantResult({ plan: null, reason: t("asst.notFillable") });
    return;
  }
  const value = kind === "page_fill" ? el("asstValue").value : "";
  const result = await run(
    bus, kind, item.path,
    { typed: el("asstTyped").value },
    { fingerprint: item.fingerprint, value },
  );
  showAssistantResult(result);
  if (result.outcome) {
    /* 真的发出去了：收起打字框。 */
    el("asstTypedBox").hidden = true;
  } else {
    /* 审批没过（一个请求都没发）：打字框留着，让人改对了再确认。 */
    el("asstTyped").focus();
  }
  el("asstTyped").value = "";
  store.setState({ receipts: await loadReceipts(chrome.storage.local) });
}

/* ---------- 回执 ---------- */

function renderReceipts(state) {
  const box = el("bodyReceipts");
  const rows = list(state.receipts);
  if (!rows.length) { box.innerHTML = emptyBox(); return; }
  box.innerHTML = `<ul class="receipt-list">${rows.slice().reverse().slice(0, 20).map((row) => `<li class="receipt-row" data-result="${escapeHtml(row.result || "")}">
    ${escapeHtml(row.actionLabel || row.action || "")}
    <span>${escapeHtml(t("receipt.target"))}${escapeHtml(row.targetLabel || row.target || t("receipt.noTarget"))}</span>
    <span>${escapeHtml(t("receipt.time"))}${escapeHtml(fmtTime(row.at))}</span>
    <span>${escapeHtml(t("receipt.result"))}${escapeHtml(row.result === "ok" ? t("receipt.ok") : row.result === "noop" ? t("receipt.noop") : t("receipt.failed"))}</span>
  </li>`).join("")}</ul>`;
}

/* ---------- 汇总渲染 ---------- */

function renderAll(state) {
  renderHead(state);
  renderError(state);
  renderDefense(state);
  renderEvidence(state);
  renderModels(state);
  applyTriage("blockDefense", defenseTriage(state.defense));
  applyTriage("blockEvidence", evidenceTriage(state.evidence));
  applyTriage("blockModels", modelsTriage(state.models));
  renderActions(state);
  renderApprove(state);
  renderAssistant(state);
  renderReceipts(state);
  applyTriage("blockReceipts", {
    present: list(state.receipts).length > 0,
    abnormal: list(state.receipts).some((row) => row && row.result === "failed"),
  });
  renderFoot(state);
}

/* ---------- 管理台标签页探测 ---------- */

/* owner-only 端点只能经已登录的管理台页面同源代跑：探测不到管理台标签页时，
 * 这类动作一律先禁用并写明原因，不让人点了才吃 401。 */
async function refreshConsole() {
  let open = false;
  try {
    if (chrome.tabs && typeof chrome.tabs.query === "function") {
      const tabs = await chrome.tabs.query({ url: ADMIN_TAB_PATTERN });
      open = Array.isArray(tabs) && tabs.length > 0;
    }
  } catch { open = false; }
  store.setState({ consoleOpen: open });
  return open;
}

/* ---------- 取数 ---------- */

async function loadAll(force) {
  store.setState({ loading: true });
  void refreshConsole();
  const [statusRes, alertsRes, defenseRes, evidenceRes, modelsRes, versionRes] = await Promise.all([
    call("GET", "/extension/status"),
    call("GET", "/alerts"),
    call("GET", "/defense/snapshot"),
    call("GET", "/evidence/snapshot"),
    call("GET", "/models/snapshot"),
    siteJson("/api/version"),
  ]);
  const receipts = await loadReceipts(chrome.storage.local);
  const contractResult = await loadContract({ call, force: Boolean(force) });
  setContract(bus, contractResult.contract);

  const error = !statusRes.ok ? statusRes : (!alertsRes.ok ? alertsRes : null);
  store.setState({
    loading: false,
    status: statusRes.ok ? normalizeStatus(statusRes.data) : null,
    alerts: alertsRes.ok ? (alertsRes.data || {}) : null,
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

  await refreshConsole();
  const onTabs = () => { void refreshConsole(); };
  if (chrome.tabs && chrome.tabs.onUpdated && chrome.tabs.onUpdated.addListener) {
    chrome.tabs.onUpdated.addListener(onTabs);
  }
  if (chrome.tabs && chrome.tabs.onRemoved && chrome.tabs.onRemoved.addListener) {
    chrome.tabs.onRemoved.addListener(onTabs);
  }

  el("refreshBtn").addEventListener("click", () => { void loadAll(true); });
  el("langBtn").addEventListener("click", () => { void self.SB_I18N.toggle(); });
  /* 多屏联动：侧栏 / 弹窗 / 大屏写下回执，操控台的回执区跟着重画。 */
  watchReceipts(() => {
    void loadReceipts(chrome.storage.local).then((rows) => store.setState({ receipts: rows }));
  });

  el("actionList").addEventListener("click", (event) => {
    const button = event.target.closest("[data-run-type]");
    if (!button || button.disabled) return;
    openApprove(button.getAttribute("data-run-type"));
  });
  el("approveConfirm").addEventListener("click", () => {
    void executeApprove({ confirmed: true, typed: el("typedInput").value });
  });
  el("approveCancel").addEventListener("click", () => {
    store.setState({ approve: null });
    el("approveResult").textContent = "";
    el("approveResult").removeAttribute("data-result");
  });

  el("observeBtn").addEventListener("click", () => { void observePage(); });
  el("asstTarget").addEventListener("change", () => renderAssistant(store.getState()));
  el("asstKind").addEventListener("change", () => renderAssistant(store.getState()));
  el("asstRun").addEventListener("click", () => {
    const item = selectedItem();
    const kind = el("asstKind").value === "page_fill" ? "page_fill" : "page_click";
    if (!item) { showAssistantResult({ plan: null, reason: t("asst.reason.NO_TARGET") }); return; }
    if (kind === "page_fill" && !fillable(item)) {
      showAssistantResult({ plan: null, reason: t("asst.notFillable") });
      return;
    }
    el("asstTypedBox").hidden = false;
    el("asstTypedHint").textContent = t("popup.typedHint", { type: kind });
    el("asstTyped").value = "";
    el("asstTyped").focus();
  });
  el("asstConfirm").addEventListener("click", () => { void executeAssistant(); });
  el("asstCancel").addEventListener("click", () => {
    el("asstTypedBox").hidden = true;
    el("asstTyped").value = "";
    el("asstResult").textContent = "";
    el("asstResult").removeAttribute("data-result");
  });

  document.addEventListener("click", (event) => {
    const open = event.target.closest("[data-err-open]");
    if (open) { chrome.tabs.create({ url: open.getAttribute("data-err-open") }); return; }
    if (event.target.closest("[data-err-retry]")) { void loadAll(true); }
  });

  renderAll(store.getState());
  await loadAll(false);
}

init();
