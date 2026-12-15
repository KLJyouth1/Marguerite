/* 超脑扩展 · 设置页（与侧栏共用存储、样式与词条表） */
const TOKEN_KEY = "sb.sessionToken";
const TOKEN_LOCAL = "sb.tokenLocal";
const DEVICE_KEY = "sb.deviceId";
const PERSIST_KEY = "sb.persistToken";
const t = self.SB_I18N.t;

const $ = (id) => document.getElementById(id);

let tokenPersisted = false;
let legacyMigrated = false;
let device = "";
let token = "";
let deviceMode = "token";

/* token 默认只放 storage.session（关掉浏览器即失效）；
 * 旧版本无条件落盘的副本读进 session 后立刻从磁盘删掉。 */
async function readToken() {
  try {
    const s = await chrome.storage.session.get(TOKEN_KEY);
    if (s[TOKEN_KEY]) return s[TOKEN_KEY];
  } catch {}
  try {
    const l = await chrome.storage.local.get([TOKEN_LOCAL, PERSIST_KEY]);
    tokenPersisted = l[PERSIST_KEY] === true;
    const stored = typeof l[TOKEN_LOCAL] === "string" ? l[TOKEN_LOCAL] : "";
    if (!stored) return "";
    if (tokenPersisted) return stored;
    try { await chrome.storage.session.set({ [TOKEN_KEY]: stored }); } catch {}
    await chrome.storage.local.remove(TOKEN_LOCAL);
    legacyMigrated = true;
    return stored;
  } catch {}
  return "";
}

async function writeToken(value, persist) {
  const clean = value || "";
  try { await chrome.storage.session.set({ [TOKEN_KEY]: clean }); } catch {}
  if (clean && persist) {
    await chrome.storage.local.set({ [TOKEN_LOCAL]: clean, [PERSIST_KEY]: true });
    tokenPersisted = true;
  } else {
    await chrome.storage.local.remove(TOKEN_LOCAL);
    await chrome.storage.local.set({ [PERSIST_KEY]: false });
    tokenPersisted = false;
  }
}

async function deviceId() {
  const l = await chrome.storage.local.get(DEVICE_KEY);
  if (l[DEVICE_KEY]) return l[DEVICE_KEY];
  const id = crypto.randomUUID ? crypto.randomUUID() : `sb-${Date.now().toString(36)}`;
  await chrome.storage.local.set({ [DEVICE_KEY]: id });
  return id;
}

function deviceLine(value) {
  if (!value) return t("token.device", { id: device });
  const mode = tokenPersisted ? t("token.persisted") : t("token.session");
  return t("token.line", { id: device, mode, migrated: legacyMigrated ? t("token.migrated") : "" });
}

/* 设备行按「当前是哪种状态」重画：切换语言时不会停在旧语言。 */
function renderDeviceLine() {
  $("deviceLine").textContent = deviceMode === "disconnected"
    ? t("token.disconnected", { id: device })
    : deviceLine(token);
}

function renderVersion() {
  $("verLine").textContent = t("opt.version", { v: chrome.runtime.getManifest().version });
  document.title = t("opt.pageTitle");
}

function policyLine() {
  const quietText = $("quietEnabled").checked
    ? t("policy.quiet", { start: $("quietStart").value, end: $("quietEnd").value })
    : t("policy.quietOff");
  $("notifyLine").textContent =
    `${quietText} · ${$("dedupe").checked ? t("policy.dedupeOn") : t("policy.dedupeOff")} · ${$("escalateNotify").checked ? t("policy.escalateOn") : t("policy.escalateOff")}`;
}

/* 切换语言：静态节点由词条表重画，动态行按当前值重画。 */
function rerenderForLanguage() {
  renderVersion();
  renderDeviceLine();
  policyLine();
}

async function init() {
  await self.SB_I18N.ready();
  self.SB_I18N.onChange(rerenderForLanguage);

  renderVersion();
  device = await deviceId();
  token = await readToken();
  const persistBox = $("persistToken");
  if (persistBox) persistBox.checked = tokenPersisted;
  $("tokenInput").value = token;
  deviceMode = "token";
  renderDeviceLine();

  const caps = (await chrome.storage.local.get("sb.capabilities"))["sb.capabilities"] || {};
  $("capObserve").checked = caps.observe !== false;
  $("capNotify").checked = caps.notify !== false;
  $("capKillSwitch").checked = caps.killSwitch === true;

  /* 通知策略与能力开关存同一处（sb.capabilities）：静默时段只压桌面通知，
   * 状态与角标照常更新；去重按告警编号；升级通知单独发。 */
  const quiet = caps.quietHours || {};
  $("quietEnabled").checked = quiet.enabled === true;
  $("quietStart").value = quiet.start || "23:00";
  $("quietEnd").value = quiet.end || "07:00";
  $("dedupe").checked = caps.dedupe !== false;
  $("escalateNotify").checked = caps.escalateNotify !== false;
  policyLine();

  const saveCaps = async () => {
    const next = {
      ...caps,
      observe: $("capObserve").checked,
      notify: $("capNotify").checked,
      killSwitch: $("capKillSwitch").checked,
      quietHours: {
        enabled: $("quietEnabled").checked,
        start: $("quietStart").value || "23:00",
        end: $("quietEnd").value || "07:00",
      },
      dedupe: $("dedupe").checked,
      escalateNotify: $("escalateNotify").checked,
    };
    await chrome.storage.local.set({ "sb.capabilities": next });
    policyLine();
  };
  ["capObserve", "capNotify", "capKillSwitch", "quietEnabled", "quietStart", "quietEnd", "dedupe", "escalateNotify"]
    .forEach((id) => $(id).addEventListener("change", saveCaps));

  $("saveToken").addEventListener("click", async () => {
    const v = $("tokenInput").value.trim();
    if (!v) return;
    legacyMigrated = false;
    await writeToken(v, persistBox ? persistBox.checked : false);
    token = v;
    deviceMode = "token";
    renderDeviceLine();
    chrome.runtime.sendMessage({ type: "sb:refresh" }, () => void chrome.runtime.lastError);
  });

  $("clearToken").addEventListener("click", async () => {
    legacyMigrated = false;
    await writeToken("", false);
    try { await chrome.storage.session.remove(TOKEN_KEY); } catch {}
    token = "";
    $("tokenInput").value = "";
    if (persistBox) persistBox.checked = false;
    deviceMode = "disconnected";
    renderDeviceLine();
  });

  $("langBtn").addEventListener("click", () => {
    void self.SB_I18N.toggle();
  });

  $("openAccount").addEventListener("click", () => {
    chrome.tabs.create({ url: "https://marguerite.gxggm.com/account/?mode=login&next=%2Fadmin%2Flogin" });
  });
}

init();
