/* Marguerite 超脑 · 工具栏弹窗（模块脚本）
 *
 * 一屏四件事：状态灯一行、最紧急一条告警、三个入口、一个最高优先级动作。
 * 动作优先级 = 契约 actions 的声明顺序里第一条扩展自己支持执行的动作；
 * 审批方式按契约 tier 走：read 免批、write 单次确认、write_high / browser 打字确认。
 * 未通过审批之前**一个请求都不发**。
 */

import {
  t, loadContract, contractLabel, topAction, actionLabel, actionImpact, approvalOf,
} from "./lib/contract.js";
import { call, normalizeStatus, errorCardHtml, escapeHtml, SITE, ADMIN_TAB_PATTERN } from "./lib/api.js";
import { createStore, selectTopAlert, fmtTime } from "./lib/store.js";
import {
  createActionBus, setContract, run, loadReceipts, SUPPORTED_ACTIONS, needsConsole,
} from "./lib/actions.js";

const el = (id) => document.getElementById(id);

const store = createStore({
  loading: true,
  status: null,
  alerts: null,
  contractResult: null,
  error: null,
  receipts: [],
  consoleOpen: false,
});

const bus = createActionBus({ call, actor: "" });

/* ---------- 渲染 ---------- */

function renderState(state) {
  document.title = t("app.pageTitle");
  const pulse = el("statePulse");
  const text = el("stateText");
  if (state.loading) {
    pulse.className = "pulse pulse--running";
    text.textContent = t("state.connecting");
    return;
  }
  if (state.error || !state.status) {
    pulse.className = "pulse";
    text.textContent = t("state.notAttached");
    return;
  }
  const unacked = Number(state.status.alerts_unacknowledged || 0);
  pulse.className = "pulse";
  text.textContent = unacked > 0
    ? t("state.connectedPending", { n: unacked })
    : t("state.connected");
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

function renderAlert(state) {
  const body = el("alertBody");
  const alert = selectTopAlert(state);
  if (state.loading) { body.textContent = t("common.loading"); return; }
  if (!alert) { body.textContent = t("popup.noAlert"); body.setAttribute("data-alert", "none"); return; }
  body.removeAttribute("data-alert");
  body.innerHTML = `${escapeHtml(alert.name || alert.title || t("list.untitled"))}
    <span>${escapeHtml(alert.service || "")} · ${escapeHtml(alert.root_cause || "")} · ${escapeHtml(fmtTime(alert.created_at))}</span>`;
  body.setAttribute("data-alert", alert.key || alert.dedupKey || "");
}

function currentAction(state) {
  const contract = state.contractResult ? state.contractResult.contract : null;
  const action = topAction(contract, SUPPORTED_ACTIONS);
  if (!action) return null;
  const approval = approvalOf(contract, action.tier);
  let target = "";
  if (action.type === "ack_alert") {
    const alert = selectTopAlert(state);
    target = alert ? (alert.key || alert.dedupKey || "") : "";
    if (!target) return null;
  }
  return { action, approval, target };
}

function renderAction(state) {
  const box = el("actionBox");
  const note = el("actionNote");
  const buttons = el("actionButtons");
  const typed = el("typedBox");
  const result = el("actionResult");
  if (state.loading) {
    box.setAttribute("data-state", "loading");
    note.textContent = t("common.loading");
    buttons.hidden = true;
    typed.hidden = true;
    return;
  }
  const picked = currentAction(state);
  if (!picked) {
    box.setAttribute("data-state", "empty");
    box.removeAttribute("data-approval");
    box.removeAttribute("data-type");
    note.textContent = t("popup.noAction");
    buttons.hidden = true;
    typed.hidden = true;
    result.textContent = "";
    return;
  }
  const { action, approval, target } = picked;
  /* owner-only 的端点只能经已登录的管理台页面代跑：没有管理台标签页就先禁用并说明原因。 */
  const consoleOnly = needsConsole(action);
  const noConsole = consoleOnly && !state.consoleOpen;
  box.setAttribute("data-state", "ready");
  box.setAttribute("data-approval", approval);
  box.setAttribute("data-type", action.type);
  box.setAttribute("data-target", target);
  box.setAttribute("data-contract", state.contractResult ? state.contractResult.source : "none");
  box.setAttribute("data-console", consoleOnly ? "1" : "0");
  box.setAttribute("data-console-missing", noConsole ? "1" : "0");
  el("actionLabel").textContent = actionLabel(action);
  note.textContent = `${actionImpact(action)} · ${t(`bus.approval.${approval}`)}`
    + (consoleOnly ? ` · ${t(noConsole ? "hub.consoleMissing" : "hub.viaConsole")}` : "");
  buttons.hidden = false;
  el("actionStart").textContent = approval === "none" ? t("popup.run") : t("popup.review");
  el("actionStart").disabled = noConsole;
  typed.hidden = true;
}

/* ---------- 管理台标签页探测 ---------- */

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

function renderAll(state) {
  renderState(state);
  renderError(state);
  renderAlert(state);
  renderAction(state);
  const badge = contractLabel(state.contractResult || { version: 1, source: "builtin" });
  el("popupTitle").textContent = `${t("popup.title")} · ${badge}`;
}

/* ---------- 取数 ---------- */

async function loadAll(force) {
  store.setState({ loading: true });
  void refreshConsole();
  const [statusRes, alertsRes] = await Promise.all([
    call("GET", "/extension/status"),
    call("GET", "/alerts"),
  ]);
  const receipts = await loadReceipts(chrome.storage.local);
  const contractResult = await loadContract({ call, force: Boolean(force) });
  setContract(bus, contractResult.contract);
  const error = !statusRes.ok ? statusRes : (!alertsRes.ok ? alertsRes : null);
  store.setState({
    loading: false,
    status: statusRes.ok ? normalizeStatus(statusRes.data) : null,
    alerts: alertsRes.ok ? (alertsRes.data || {}) : null,
    contractResult,
    receipts,
    error,
  });
}

/* ---------- 动作 ---------- */

function showApproval(picked) {
  const typed = el("typedBox");
  const input = el("typedInput");
  typed.hidden = false;
  el("typedHint").textContent = picked.approval === "typed_confirm"
    ? t("popup.typedHint", { type: picked.action.type })
    : t("popup.confirmHint");
  input.hidden = picked.approval !== "typed_confirm";
  input.value = "";
  el("actionResult").textContent = "";
  if (picked.approval === "typed_confirm") input.focus();
}

async function execute(approvalInput) {
  const state = store.getState();
  const picked = currentAction(state);
  if (!picked) return;
  /* 第二道闸：按钮已禁用；这里再核一次，没有管理台标签页时一个请求都不发。 */
  if (needsConsole(picked.action) && !state.consoleOpen) {
    const box = el("actionResult");
    box.textContent = t("hub.consoleMissing");
    box.setAttribute("data-result", "rejected");
    return;
  }
  const result = await run(bus, picked.action.type, picked.target, approvalInput);
  const box = el("actionResult");
  if (!result.plan) {
    box.textContent = result.reason;
    box.setAttribute("data-result", "rejected");
    return;
  }
  if (!result.outcome) {
    // 审批没过：一个请求都没发。
    box.textContent = result.reason;
    box.setAttribute("data-result", "rejected");
    return;
  }
  box.setAttribute("data-result", result.outcome.result);
  box.textContent = result.outcome.result === "ok"
    ? t("card.done", { summary: result.outcome.summary || "" })
    : result.outcome.result === "noop"
      ? t("card.noop", { reason: result.outcome.reason || "" })
      : `${t("receipt.failed")}：${result.outcome.reason || ""}`;
  store.setState({ receipts: await loadReceipts(chrome.storage.local) });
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

  el("openSidepanel").addEventListener("click", async () => {
    try {
      const win = await chrome.windows.getCurrent();
      await chrome.sidePanel.open({ windowId: win.id });
    } catch { /* 侧栏打不开就留在弹窗里，如实不动 */ }
  });
  el("openDashboard").addEventListener("click", () => {
    chrome.windows.create({
      url: chrome.runtime.getURL("dashboard.html"),
      type: "popup",
      width: 1180,
      height: 820,
    });
  });
  el("openAdmin").addEventListener("click", () => {
    chrome.tabs.create({ url: `${SITE}/admin/?view=guardian` });
  });
  el("openHub").addEventListener("click", () => {
    chrome.windows.create({
      url: chrome.runtime.getURL("hub.html"),
      type: "popup",
      width: 1280,
      height: 860,
    });
  });

  el("actionStart").addEventListener("click", () => {
    const picked = currentAction(store.getState());
    if (!picked) return;
    if (picked.approval === "none") { void execute({}); return; }
    showApproval(picked);
  });
  el("typedConfirm").addEventListener("click", () => {
    void execute({ confirmed: true, typed: el("typedInput").value });
  });
  el("typedCancel").addEventListener("click", () => {
    el("typedBox").hidden = true;
    el("actionResult").textContent = "";
  });

  document.addEventListener("click", (event) => {
    const open = event.target.closest("[data-err-open]");
    if (open) { chrome.tabs.create({ url: open.getAttribute("data-err-open") }); return; }
    if (event.target.closest("[data-err-retry]")) void loadAll(true);
  });

  renderAll(store.getState());
  await loadAll(false);
}

init();
