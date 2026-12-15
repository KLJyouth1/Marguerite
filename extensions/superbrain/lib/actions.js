/* Marguerite 超脑 · 动作总线
 *
 * 统一六步：plan → stage → approve → execute → evidence → receipt。
 *
 *  - plan     按契约里的动作定义生成计划（tier / 审批方式 / 证据 token）
 *  - stage    挂到总线上待批；这一步**不发任何请求**
 *  - approve  按 tier 决定审批方式：read 免批、write 单次确认、
 *             write_high 与 browser 必须**打字确认**（逐字输入动作 type）
 *  - execute  只有 state === "approved" 才真的发请求
 *  - evidence 成功路径必须带外部副作用证据；只有回读、没有证据的一律记「未变更」
 *  - receipt  写进既有的回执存储（sb.receipts，形状与侧栏回执组件一致）
 *
 * 客户端白名单：契约把高危动作标成只读也不认；不在 ACTION_ROUTES 里的动作一律拒绝执行。
 *
 * 两条执行通道，同一套六步：
 *  - API 动作（method + path）走统一请求层 lib/api.js 的 call()；
 *  - 浏览器助理动作（via: "bridge"）走内容脚本在管理台页面里做，扩展自己不发跨源请求。
 */

import { t, actionOf, approvalOf, actionLabel, actionImpact } from "./contract.js";
import { bridge as pageBridge } from "./api.js";

export const RECEIPT_KEY = "sb.receipts";
export const RECEIPT_LIMIT = 20;

/* 审计载荷固定用中文，不随界面语言变（与侧栏同一口径）。 */
const REASON_STOP = "扩展端暂停自动防御";
const REASON_RESUME = "扩展端恢复自动防御";
const REASON_TAKEOVER = "扩展端人工接管";
const REASON_FP = "扩展端标记误报";

/** 扩展自己支持执行的动作：契约里出现别的 type 也只渲染、不执行。 */
export const ACTION_ROUTES = {
  /* ---- 只读 ---- */
  run_probe: {
    method: "POST",
    path: () => "/agent/actions/read",
    body: (target) => ({ action: "run_probe", target: target || "" }),
  },
  check_integrity: {
    method: "POST",
    path: () => "/agent/actions/read",
    body: () => ({ action: "check_integrity", target: "" }),
  },
  check_maintenance: {
    method: "POST",
    path: () => "/agent/actions/read",
    body: () => ({ action: "check_maintenance", target: "" }),
  },
  list_roster: {
    method: "POST",
    path: () => "/agent/actions/read",
    body: () => ({ action: "list_roster", target: "" }),
  },
  defense_snapshot: { method: "GET", path: () => "/defense/snapshot" },
  evidence_chain: { method: "GET", path: () => "/evidence/snapshot" },
  models_snapshot: { method: "GET", path: () => "/models/snapshot" },

  /* ---- 写（单次确认） ---- */
  ack_alert: {
    method: "POST",
    path: (target) => `/alerts/${encodeURIComponent(target || "")}/acknowledge`,
    body: () => ({}),
  },
  false_positive: {
    method: "POST",
    path: (target) => `/alerts/${encodeURIComponent(target || "")}/false-positive`,
    body: () => ({ note: REASON_FP }),
  },
  escalate_due: { method: "POST", path: () => "/alerts/escalate-due", body: () => ({}) },

  /* ---- 高危写（打字确认） ---- */
  stop_defense: {
    method: "POST",
    path: () => "/kill-switch/stop-defense",
    body: () => ({ reason: REASON_STOP }),
  },
  resume_defense: {
    method: "POST",
    path: () => "/kill-switch/resume",
    body: () => ({ reason: REASON_RESUME }),
  },
  takeover: {
    method: "POST",
    path: () => "/kill-switch/takeover",
    body: () => ({ reason: REASON_TAKEOVER }),
  },
  revoke_tokens: { method: "POST", path: () => "/tokens/revoke-all", body: () => ({}) },
  unban: {
    method: "POST",
    /* 审批人由服务端从已认证身份推导：客户端**不带** approver。 */
    path: (target) => `/defense/unban?ip=${encodeURIComponent(target || "")}`,
    body: () => null,
  },

  /* ---- 浏览器助理（扩展本地登记，页面内执行） ---- */
  page_observe: { via: "bridge", type: "sb:page-observe", payload: () => ({}) },
  page_click: {
    via: "bridge",
    type: "sb:page-act",
    payload: (target, input) => ({
      kind: "click",
      path: target || "",
      fingerprint: (input && input.fingerprint) || "",
    }),
  },
  page_fill: {
    via: "bridge",
    type: "sb:page-act",
    payload: (target, input) => ({
      kind: "fill",
      path: target || "",
      fingerprint: (input && input.fingerprint) || "",
      value: (input && input.value) || "",
    }),
  },
};

export const SUPPORTED_ACTIONS = Object.keys(ACTION_ROUTES);

/** 服务端只认 owner 会话的端点：扩展 token 直连会被 401/403，
 *  必须经**已登录的管理台页面**同源代跑（lib/api.js 的 bridge 回落）。
 *  契约给了 ``auth`` 就以契约为准；这里只兜住「服务端还没带 auth 字段」的老网关。 */
export const CONSOLE_ONLY_ACTIONS = new Set([
  "run_probe", "check_integrity", "check_maintenance", "list_roster",
  "escalate_due", "revoke_tokens", "unban",
]);

/** 这条动作要不要先有管理台标签页（没有就如实禁用并说明原因，不让人点了才失败）。 */
export function needsConsole(action) {
  if (!action) return false;
  if (action.auth === "owner") return true;
  if (action.auth === "owner_or_extension") return false;
  return CONSOLE_ONLY_ACTIONS.has(action.type);
}

let seq = 0;

/* ---------- 总线 ---------- */

export function createActionBus(opts) {
  const o = opts || {};
  const bus = {
    contract: o.contract || null,
    call: o.call,
    bridge: o.bridge || pageBridge,
    actor: o.actor || "",
    storage: o.storage || (typeof chrome !== "undefined" && chrome.storage ? chrome.storage.local : null),
    plans: new Map(),
    listeners: new Set(),
  };
  bus.onChange = (fn) => {
    if (typeof fn !== "function") return () => {};
    bus.listeners.add(fn);
    return () => { bus.listeners.delete(fn); };
  };
  bus.emit = () => {
    bus.listeners.forEach((fn) => {
      try { fn(bus); } catch { /* 单个订阅者出错不影响其他订阅者 */ }
    });
  };
  return bus;
}

export function setContract(bus, contract) {
  bus.contract = contract;
  bus.emit();
}

/* ---------- 1. plan ---------- */

export function plan(bus, type, target, input) {
  const action = actionOf(bus && bus.contract, type);
  if (!action) return { ok: false, reason: t("bus.unknownAction"), plan: null };
  if (!SUPPORTED_ACTIONS.includes(type)) {
    return { ok: false, reason: t("bus.unsupportedAction"), plan: null };
  }
  seq += 1;
  const item = {
    id: `${type}-${Date.now().toString(36)}-${seq}`,
    type,
    tier: action.tier,
    approval: approvalOf(bus.contract, action.tier),
    label: actionLabel(action),
    impact: actionImpact(action),
    evidence: action.evidence || "",
    local: Boolean(action.local),
    target: target || "",
    input: input || null,
    typedPhrase: type,
    state: "planned",
    reason: "",
    response: null,
    outcome: null,
  };
  return { ok: true, reason: "", plan: item };
}

/* ---------- 2. stage（不发请求） ---------- */

export function stage(bus, item) {
  if (!item) return null;
  item.state = "staged";
  bus.plans.set(item.id, item);
  bus.emit();
  return item;
}

/* ---------- 3. approve ---------- */

/**
 * approve(bus, id, input)
 *   input.confirmed —— write 档：单次确认（界面点「确认执行」）
 *   input.typed     —— write_high / browser 档：逐字输入动作 type
 * 未通过审批时 state 变 rejected，并且**不会**发出任何请求。
 */
export function approve(bus, id, input) {
  const item = bus.plans.get(id);
  if (!item) return { ok: false, reason: t("bus.unknownPlan"), plan: null };
  const given = input || {};
  let ok = false;
  if (item.approval === "none") ok = true;
  else if (item.approval === "confirm") ok = given.confirmed === true;
  else ok = typeof given.typed === "string" && given.typed.trim() === item.typedPhrase;

  if (!ok) {
    item.state = "rejected";
    item.reason = item.approval === "typed_confirm" ? t("bus.typedMismatch") : t("bus.rejected");
    bus.emit();
    return { ok: false, reason: item.reason, plan: item };
  }
  item.state = "approved";
  item.reason = "";
  bus.emit();
  return { ok: true, reason: "", plan: item };
}

/* ---------- 4. execute（只有 approved 才发请求） ---------- */

export async function execute(bus, id) {
  const item = bus.plans.get(id);
  if (!item) return { ok: false, reason: t("bus.unknownPlan"), plan: null, res: null };
  if (item.state !== "approved") {
    return { ok: false, reason: t("bus.notApproved"), plan: item, res: null };
  }
  const route = ACTION_ROUTES[item.type];
  if (!route) return { ok: false, reason: t("bus.unsupportedAction"), plan: item, res: null };

  item.state = "executing";
  bus.emit();
  let res;
  try {
    res = route.via === "bridge"
      ? await bus.bridge(route.type, route.payload(item.target, item.input))
      : await bus.call(
        route.method,
        route.path(item.target),
        route.body ? route.body(item.target, item.input) : undefined,
      );
  } catch (err) {
    res = { ok: false, level: "server", detail: err && err.message ? err.message : String(err) };
  }
  item.response = res;
  item.state = "executed";
  bus.emit();
  return { ok: Boolean(res && res.ok), reason: "", plan: item, res };
}

/* ---------- 5. evidence（不许用回读冒充已执行） ---------- */

const isObj = (v) => Boolean(v) && typeof v === "object" && !Array.isArray(v);

function probeRows(res) {
  const rows = res && res.data && res.data.result && res.data.result.probes;
  return Array.isArray(rows) && rows.length ? rows : null;
}

/** 页面读数的前后对比字段：任一字段变了才算「页面真的变了」。 */
const PAGE_KEYS = [
  "url", "title", "domSize", "activeTag", "value", "disabled", "checked", "ariaPressed", "text",
];

function pageChanged(data) {
  const before = isObj(data.before) ? data.before : null;
  const after = isObj(data.after) ? data.after : null;
  if (!before || !after) return null;
  const keys = PAGE_KEYS.filter((key) => String(before[key] === undefined ? "" : before[key])
    !== String(after[key] === undefined ? "" : after[key]));
  /* 链接触发的是跳转：点击本身就是外部副作用，读数会在新文档里变化。 */
  const navigating = data.navigating === true;
  return { changed: keys.length > 0 || navigating, keys, navigating };
}

export function judge(item, res) {
  if (!res || !res.ok) {
    return { result: "failed", summary: "", reason: (res && res.detail) || t("receipt.failed") };
  }
  const data = res.data || {};
  const ev = data.evidence && (data.evidence.kind || data.evidence.token) ? data.evidence : null;

  /* 服务端明说「没改」：一律记未变更，不看别的字段。 */
  if (data.changed === false) {
    return { result: "noop", summary: "", reason: t("evidence.noop") };
  }

  if (item.evidence === "none") {
    /* 只读动作：读到了就是执行成功（它本来就不改任何东西）。 */
    return isObj(data) && Object.keys(data).length > 0
      ? { result: "ok", summary: t("evidence.readOk"), reason: "" }
      : { result: "noop", summary: "", reason: t("evidence.missing") };
  }

  if (item.evidence === "probe_row") {
    const rows = probeRows(res);
    if (!rows) return { result: "noop", summary: "", reason: t("evidence.missing") };
    const ok = rows.filter((r) => r && r.ok === true).length;
    return { result: "ok", summary: t("evidence.probeRows", { total: rows.length, ok }), reason: "" };
  }
  if (item.evidence === "alert_acknowledged") {
    const acked = data.alert && data.alert.acknowledged_at;
    if (ev && ev.kind === "alert_acknowledged") {
      return { result: "ok", summary: t("evidence.alertAcked", { time: ev.acknowledged_at || "" }), reason: "" };
    }
    if (acked) return { result: "ok", summary: t("evidence.alertAcked", { time: acked }), reason: "" };
    return { result: "noop", summary: "", reason: t("evidence.missing") };
  }
  if (item.evidence === "defense_mode_changed") {
    if (ev && ev.kind === "defense_mode_changed") {
      return {
        result: "ok",
        summary: t("evidence.defenseChanged", { from: ev.previous_mode || "?", to: ev.mode_after || "?" }),
        reason: "",
      };
    }
    if (data.changed === true && typeof data.mode === "string" && data.mode) {
      return {
        result: "ok",
        summary: t("evidence.defenseChanged", { from: data.previous_mode || "?", to: data.mode }),
        reason: "",
      };
    }
    return { result: "noop", summary: "", reason: data.detail || t("evidence.missing") };
  }
  if (item.evidence === "false_positive_logged") {
    const entry = isObj(data.false_positive) ? data.false_positive : null;
    if (entry && entry.root_cause) {
      return {
        result: "ok",
        summary: t("evidence.fpLogged", {
          from: entry.from_severity || "?",
          to: entry.to_severity || "?",
        }),
        reason: "",
      };
    }
    if (ev && ev.kind === "false_positive_logged") {
      return { result: "ok", summary: t("evidence.fpLogged", { from: "?", to: "?" }), reason: "" };
    }
    return { result: "noop", summary: "", reason: t("evidence.missing") };
  }
  if (item.evidence === "escalation_dispatched") {
    const rows = Array.isArray(data.escalated) ? data.escalated : null;
    if (!rows) return { result: "noop", summary: "", reason: t("evidence.missing") };
    if (!rows.length) return { result: "noop", summary: "", reason: t("action.escalateNone") };
    const sent = rows.filter((r) => r && r.delivered === true).length;
    return { result: "ok", summary: t("evidence.escalated", { total: rows.length, sent }), reason: "" };
  }
  if (item.evidence === "files_deleted") {
    const raw = ev ? ev.deleted_count : null;
    const count = Number.isFinite(Number(raw))
      ? Number(raw)
      : (Array.isArray(ev && ev.deleted) ? ev.deleted.length : NaN);
    if (Number.isFinite(count) && count > 0) {
      return {
        result: "ok",
        summary: t("evidence.filesDeleted", { count, bytes: (ev && ev.freed_bytes) || 0 }),
        reason: "",
      };
    }
    return { result: "noop", summary: "", reason: t("evidence.missing") };
  }
  if (item.evidence === "token_revoked") {
    /* 服务端只在真的吊销之后才回 revoked_count：0 条就是没吊销任何东西。 */
    const count = Number(data.revoked_count);
    if (Number.isFinite(count) && count > 0) {
      return { result: "ok", summary: t("evidence.tokenRevoked", { n: count }), reason: "" };
    }
    return { result: "noop", summary: "", reason: t("evidence.missing") };
  }
  if (item.evidence === "ban_removed") {
    /* 服务端在 engine.unban_ip 返回真之后才回 unbanned：没有这个字段就是没解封。 */
    const ip = typeof data.unbanned === "string" ? data.unbanned : "";
    if (ip) return { result: "ok", summary: t("evidence.banRemoved", { ip }), reason: "" };
    return { result: "noop", summary: "", reason: t("evidence.missing") };
  }
  if (item.evidence === "page_changed") {
    const diff = pageChanged(data);
    if (!diff) return { result: "noop", summary: "", reason: t("evidence.missing") };
    if (!diff.changed) {
      return { result: "noop", summary: "", reason: t("evidence.pageUnchanged") };
    }
    const detail = diff.navigating ? t("evidence.pageNavigating") : diff.keys.join(" / ");
    return { result: "ok", summary: t("evidence.pageChanged", { detail }), reason: "" };
  }
  if (ev) return { result: "ok", summary: String(ev.kind), reason: "" };
  return { result: "noop", summary: "", reason: t("evidence.missing") };
}

/* ---------- 6. receipt（与侧栏回执组件同一处存储、同一形状、同一上限） ---------- */

export async function loadReceipts(storage) {
  try {
    const raw = (await storage.get(RECEIPT_KEY))[RECEIPT_KEY];
    return Array.isArray(raw) ? raw.slice(-RECEIPT_LIMIT) : [];
  } catch {
    return [];
  }
}

/**
 * 多屏联动：任何一个界面写下回执，其它界面跟着重画。
 * 只认 sb.receipts 这一个键；拿不到 onChanged（桩环境）就什么都不做。
 */
export function watchReceipts(onChange) {
  if (typeof chrome === "undefined" || !chrome.storage || !chrome.storage.onChanged) return () => {};
  const handler = (changes, area) => {
    if (area !== "local" || !changes || !changes[RECEIPT_KEY]) return;
    try { onChange(); } catch { /* 单个订阅者出错不影响其他订阅者 */ }
  };
  chrome.storage.onChanged.addListener(handler);
  return () => {
    try { chrome.storage.onChanged.removeListener(handler); } catch { /* 摘不掉就算了 */ }
  };
}

async function saveReceipts(storage, list) {
  const trimmed = list.slice(-RECEIPT_LIMIT);
  try { await storage.set({ [RECEIPT_KEY]: trimmed }); } catch { /* 写不进去只影响本次展示 */ }
  return trimmed;
}

const receiptKey = (action, target) => `${action}|${target || ""}`;

export async function receipt(bus, item, outcome) {
  if (!bus.storage) return [];
  const list = await loadReceipts(bus.storage);
  const key = receiptKey(item.type, item.target);
  let entry = list.find((r) => receiptKey(r.action, r.target) === key);
  if (!entry) {
    entry = {
      id: item.id,
      action: item.type,
      actionLabel: item.label,
      target: item.target || "",
      targetLabel: item.target || t("action.noTarget"),
      at: new Date().toISOString(),
      actor: bus.actor || "",
      result: "pending",
      reason: "",
      summary: "",
      attempts: 0,
    };
    list.push(entry);
  }
  entry.attempts += 1;
  entry.at = new Date().toISOString();
  entry.actor = bus.actor || "";
  entry.result = outcome.result;
  entry.summary = outcome.summary || "";
  entry.reason = outcome.reason || "";
  return saveReceipts(bus.storage, list);
}

/* ---------- 编排：六步按顺序走完 ---------- */

export async function run(bus, type, target, approvalInput, input, opts) {
  const planned = plan(bus, type, target, input);
  if (!planned.ok) return { ok: false, reason: planned.reason, plan: null, res: null, outcome: null, receipts: [] };
  const item = stage(bus, planned.plan);

  const approved = approve(bus, item.id, approvalInput);
  if (!approved.ok) {
    return { ok: false, reason: approved.reason, plan: item, res: null, outcome: null, receipts: [] };
  }

  const executed = await execute(bus, item.id);
  const outcome = judge(item, executed.res);
  item.outcome = outcome;
  item.state = outcome.result === "failed" ? "failed" : outcome.result;
  /* 观察类动作不写回执：它不改任何东西，写进去只会把真正的操作回执挤掉。 */
  const receipts = opts && opts.skipReceipt ? [] : await receipt(bus, item, outcome);
  bus.emit();
  return {
    ok: outcome.result !== "failed",
    reason: executed.res && executed.res.ok ? outcome.reason : (executed.res && executed.res.detail) || "",
    plan: item,
    res: executed.res,
    outcome,
    receipts,
  };
}
