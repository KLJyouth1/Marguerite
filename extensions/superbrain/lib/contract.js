/* Marguerite 超脑 · 能力契约（capabilities）
 *
 * 契约端点：GET /api/superbrain/capabilities（服务端由另一个代理补）。
 * 本模块负责：拉取 → 会话级缓存（chrome.storage.session，带 TTL）→ 形状校验
 * （手写极小校验器，不引任何第三方库）→ 版本比较 → 降级到内置默认契约。
 *
 * 降级口径（必须如实标注，不许假装拿到服务端契约）：
 *   - 服务端不可达 / 返回非 2xx           → 内置默认契约
 *   - 响应形状不合法                       → 内置默认契约
 *   - 服务端 contract 版本高于本端支持版本  → 内置默认契约
 * 界面一律显示「契约 vN（内置默认）」或「契约 vN（服务端）/（缓存）」。
 *
 * 契约形状（与服务端逐字约定，键名不许改）：
 *   { contract, server_time, surfaces[], tiers{read,write,write_high,browser},
 *     actions[{type,tier,label,impact,evidence,since}], endpoints[{path,method,since}] }
 */

const i18n = () => (typeof self !== "undefined" && self.SB_I18N ? self.SB_I18N : null);
export const t = (key, vars) => {
  const api = i18n();
  return api ? api.t(key, vars) : key;
};

/** 本端支持的契约版本；服务端给更高的版本时一律降级（不猜新字段）。 */
export const SUPPORTED_CONTRACT = 1;
export const CONTRACT_PATH = "/capabilities";
export const CONTRACT_CACHE_KEY = "sb.contract";
/** 缓存有效期：5 分钟。会话级存储，关闭浏览器即失效。 */
export const CONTRACT_TTL_MS = 5 * 60 * 1000;
export const APPROVAL_KINDS = ["none", "confirm", "typed_confirm"];
export const KNOWN_TIERS = ["read", "write", "write_high", "browser"];
export const KNOWN_SURFACES = ["sidepanel", "dashboard", "popup", "widget"];

/** 审批方式的地板：契约把高危动作标成只读也不认（与服务端 tier 取更严的一个）。 */
const TIER_FLOOR = {
  read: "none",
  write: "confirm",
  write_high: "typed_confirm",
  browser: "typed_confirm",
};

/** 内置默认契约：服务端没上线时界面照常有动作可用、审批照常分级。 */
export const DEFAULT_CONTRACT = {
  contract: 1,
  server_time: null,
  surfaces: ["sidepanel", "dashboard", "popup", "widget"],
  tiers: {
    read: { approval: "none" },
    write: { approval: "confirm" },
    write_high: { approval: "typed_confirm" },
    browser: { approval: "typed_confirm" },
  },
  actions: [
    {
      type: "run_probe", tier: "read", since: 1,
      labelKey: "action.runProbe", impactKey: "action.runProbe.impact", evidence: "probe_row",
    },
    {
      type: "ack_alert", tier: "write", since: 1,
      labelKey: "action.ackAlert", impactKey: "action.ackAlert.impact", evidence: "alert_acknowledged",
    },
    {
      type: "stop_defense", tier: "write_high", since: 1,
      labelKey: "action.stopDefense", impactKey: "action.stopDefense.impact", evidence: "defense_mode_changed",
    },
  ],
  endpoints: [
    { path: "/status", method: "GET", since: 1 },
    { path: "/alerts", method: "GET", since: 1 },
    { path: "/capabilities", method: "GET", since: 1 },
    { path: "/status/series", method: "GET", since: 1 },
  ],
};

/**
 * 扩展本地登记的浏览器助理动作。
 *
 * 契约 v1 的 actions 里**没有**浏览器动作（服务端不执行页面自动化），所以这三条由扩展
 * 自己登记、界面如实标注「本地登记」：审批方式仍走 tiers.browser（打字确认），
 * 成功与否只看页面读数是否真的变了（见 lib/actions.js 的 page_changed 证据）。
 */
export const BROWSER_ACTIONS = [
  {
    type: "page_observe", tier: "read", evidence: "none", local: true, since: 1,
    labelKey: "action.pageObserve", impactKey: "action.pageObserve.impact",
  },
  {
    type: "page_click", tier: "browser", evidence: "page_changed", local: true, since: 1,
    labelKey: "action.pageClick", impactKey: "action.pageClick.impact",
  },
  {
    type: "page_fill", tier: "browser", evidence: "page_changed", local: true, since: 1,
    labelKey: "action.pageFill", impactKey: "action.pageFill.impact",
  },
];

/* ---------- 版本比较 ---------- */

export function compareVersion(a, b) {
  const left = Number(a);
  const right = Number(b);
  if (!Number.isFinite(left) || !Number.isFinite(right)) return 0;
  if (left === right) return 0;
  return left < right ? -1 : 1;
}

export function isSupportedVersion(version) {
  return compareVersion(version, SUPPORTED_CONTRACT) <= 0;
}

/* ---------- 形状校验（手写，不引库） ---------- */

const isPlain = (v) => Boolean(v) && typeof v === "object" && !Array.isArray(v);
const isNonEmptyString = (v) => typeof v === "string" && v.trim() !== "";

/** 返回 { ok, errors[], value }；errors 里每一句都是可读的中文原因。 */
export function validateContract(raw) {
  const errors = [];
  if (!isPlain(raw)) return { ok: false, errors: ["契约不是对象"], value: null };
  if (!Number.isFinite(Number(raw.contract)) || Number(raw.contract) < 1) {
    errors.push("contract 不是正整数");
  }
  if (raw.surfaces !== undefined) {
    if (!Array.isArray(raw.surfaces) || !raw.surfaces.every(isNonEmptyString)) {
      errors.push("surfaces 不是字符串数组");
    }
  }
  if (!isPlain(raw.tiers)) {
    errors.push("tiers 缺失或不是对象");
  } else {
    Object.keys(raw.tiers).forEach((name) => {
      const tier = raw.tiers[name];
      if (!isPlain(tier) || !APPROVAL_KINDS.includes(tier.approval)) {
        errors.push(`tiers.${name}.approval 不是 ${APPROVAL_KINDS.join("/")} 之一`);
      }
    });
  }
  if (!Array.isArray(raw.actions)) {
    errors.push("actions 不是数组");
  } else {
    raw.actions.forEach((action, index) => {
      if (!isPlain(action)) { errors.push(`actions[${index}] 不是对象`); return; }
      if (!isNonEmptyString(action.type)) errors.push(`actions[${index}].type 缺失`);
      if (!isNonEmptyString(action.tier)) errors.push(`actions[${index}].tier 缺失`);
      else if (isPlain(raw.tiers) && !raw.tiers[action.tier]) {
        errors.push(`actions[${index}].tier=${action.tier} 不在 tiers 里`);
      }
      if (action.evidence !== undefined && !isNonEmptyString(action.evidence)) {
        errors.push(`actions[${index}].evidence 不是字符串`);
      }
      if (action.since !== undefined && !Number.isFinite(Number(action.since))) {
        errors.push(`actions[${index}].since 不是数字`);
      }
    });
  }
  if (raw.endpoints !== undefined) {
    if (!Array.isArray(raw.endpoints)) {
      errors.push("endpoints 不是数组");
    } else {
      raw.endpoints.forEach((endpoint, index) => {
        if (!isPlain(endpoint) || !isNonEmptyString(endpoint.path) || !isNonEmptyString(endpoint.method)) {
          errors.push(`endpoints[${index}] 缺 path 或 method`);
        }
      });
    }
  }
  return { ok: errors.length === 0, errors, value: errors.length === 0 ? raw : null };
}

/* ---------- 动作 / 审批查询 ---------- */

/** 契约里没有的动作（浏览器助理）回落到扩展本地登记的那三条；其余一律 null。 */
export function actionOf(contract, type) {
  const list = (contract && contract.actions) || [];
  const hit = list.find((a) => a && a.type === type);
  if (hit) return hit;
  return BROWSER_ACTIONS.find((a) => a.type === type) || null;
}

/** 审批方式：契约声明与客户端地板取更严的一个。 */
export function approvalOf(contract, tier) {
  const floor = TIER_FLOOR[tier] || "typed_confirm";
  const declared = contract && contract.tiers && contract.tiers[tier]
    ? contract.tiers[tier].approval
    : null;
  if (!declared || !APPROVAL_KINDS.includes(declared)) return floor;
  const rank = { none: 0, confirm: 1, typed_confirm: 2 };
  return rank[declared] >= rank[floor] ? declared : floor;
}

/** 动作名：内置默认契约走词条表，服务端给的 label 原样显示（属于数据，不翻译）。 */
export function actionLabel(action) {
  if (!action) return "";
  if (action.labelKey) return t(action.labelKey);
  return action.label || action.type || "";
}

export function actionImpact(action) {
  if (!action) return "";
  if (action.impactKey) return t(action.impactKey);
  return action.impact || "";
}

/** 契约里的动作顺序就是优先级；只取扩展自己支持执行的动作。 */
export function topAction(contract, supported) {
  const list = (contract && contract.actions) || [];
  const known = Array.isArray(supported) ? supported : [];
  return list.find((a) => a && known.includes(a.type)) || null;
}

/* ---------- 缓存（chrome.storage.session + TTL） ---------- */

async function readCache(storage, now) {
  if (!storage) return null;
  try {
    const raw = (await storage.get(CONTRACT_CACHE_KEY))[CONTRACT_CACHE_KEY];
    if (!isPlain(raw) || !isPlain(raw.contract)) return null;
    if (!Number.isFinite(Number(raw.at))) return null;
    if (now - Number(raw.at) > CONTRACT_TTL_MS) return null;
    const check = validateContract(raw.contract);
    if (!check.ok || !isSupportedVersion(raw.contract.contract)) return null;
    return raw.contract;
  } catch {
    return null;
  }
}

async function writeCache(storage, contract, now) {
  if (!storage) return false;
  try {
    await storage.set({ [CONTRACT_CACHE_KEY]: { at: now, contract } });
    return true;
  } catch {
    return false;
  }
}

/* ---------- 拉取 ---------- */

function builtin(reason, detail) {
  return {
    contract: DEFAULT_CONTRACT,
    version: DEFAULT_CONTRACT.contract,
    source: "builtin",
    degraded: true,
    reason,
    detail: detail || "",
  };
}

/**
 * loadContract({ call, storage, now, force })
 *   call(method, path, body) → 统一请求层（lib/api.js）的 call
 *   storage                 → chrome.storage.session（可缺，缺了就不缓存）
 * 返回 { contract, version, source: 'server'|'cache'|'builtin', degraded, reason, detail }
 */
export async function loadContract(opts) {
  const o = opts || {};
  const now = Number.isFinite(Number(o.now)) ? Number(o.now) : Date.now();
  const storage = o.storage || (typeof chrome !== "undefined" && chrome.storage ? chrome.storage.session : null);

  if (!o.force) {
    const cached = await readCache(storage, now);
    if (cached) {
      return { contract: cached, version: cached.contract, source: "cache", degraded: false, reason: "", detail: "" };
    }
  }
  if (typeof o.call !== "function") return builtin("no-caller", t("contract.reasonNoCaller"));

  let res;
  try {
    res = await o.call("GET", CONTRACT_PATH);
  } catch (err) {
    return builtin("throw", err && err.message ? err.message : String(err));
  }
  if (!res || !res.ok) {
    return builtin("unreachable", (res && res.detail) || t("contract.reasonUnreachable"));
  }
  const check = validateContract(res.data);
  if (!check.ok) return builtin("shape", check.errors.join("；"));
  if (!isSupportedVersion(res.data.contract)) {
    return builtin("newer", t("contract.reasonNewer", {
      server: res.data.contract, supported: SUPPORTED_CONTRACT,
    }));
  }
  await writeCache(storage, res.data, now);
  return { contract: res.data, version: res.data.contract, source: "server", degraded: false, reason: "", detail: "" };
}

/** 界面标注：契约来源必须一眼可辨，降级时写明「内置默认」。 */
export function contractLabel(result) {
  const version = result && result.version !== undefined ? result.version : SUPPORTED_CONTRACT;
  const source = (result && result.source) || "builtin";
  if (source === "server") return t("contract.server", { v: version });
  if (source === "cache") return t("contract.cache", { v: version });
  return t("contract.builtin", { v: version });
}
