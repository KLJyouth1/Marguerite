/* 超脑扩展 · 设置页（与侧栏共用存储与样式） */
const TOKEN_KEY = "sb.sessionToken";
const TOKEN_LOCAL = "sb.tokenLocal";
const DEVICE_KEY = "sb.deviceId";

const $ = (id) => document.getElementById(id);

async function readToken() {
  try {
    const s = await chrome.storage.session.get(TOKEN_KEY);
    if (s[TOKEN_KEY]) return s[TOKEN_KEY];
  } catch {}
  try {
    const l = await chrome.storage.local.get(TOKEN_LOCAL);
    if (l[TOKEN_LOCAL]) return l[TOKEN_LOCAL];
  } catch {}
  return "";
}

async function deviceId() {
  const l = await chrome.storage.local.get(DEVICE_KEY);
  if (l[DEVICE_KEY]) return l[DEVICE_KEY];
  const id = crypto.randomUUID ? crypto.randomUUID() : `sb-${Date.now().toString(36)}`;
  await chrome.storage.local.set({ [DEVICE_KEY]: id });
  return id;
}

async function init() {
  $("verLine").textContent = `扩展 ${chrome.runtime.getManifest().version}`;
  const dev = await deviceId();
  const tok = await readToken();
  $("tokenInput").value = tok;
  $("deviceLine").textContent = `设备标识 ${dev}${tok ? " · 已保存 token" : " · 尚未连接"}`;

  const caps = (await chrome.storage.local.get("sb.capabilities"))["sb.capabilities"] || {};
  $("capObserve").checked = caps.observe !== false;
  $("capNotify").checked = caps.notify !== false;
  $("capKillSwitch").checked = caps.killSwitch === true;

  const saveCaps = async () => {
    const next = {
      ...caps,
      observe: $("capObserve").checked,
      notify: $("capNotify").checked,
      killSwitch: $("capKillSwitch").checked,
    };
    await chrome.storage.local.set({ "sb.capabilities": next });
  };
  ["capObserve", "capNotify", "capKillSwitch"].forEach((id) =>
    $(id).addEventListener("change", saveCaps)
  );

  $("saveToken").addEventListener("click", async () => {
    const v = $("tokenInput").value.trim();
    if (!v) return;
    try { await chrome.storage.session.set({ [TOKEN_KEY]: v }); } catch {}
    await chrome.storage.local.set({ [TOKEN_LOCAL]: v });
    $("deviceLine").textContent = `设备标识 ${dev} · 已保存 token`;
    chrome.runtime.sendMessage({ type: "sb:refresh" }, () => void chrome.runtime.lastError);
  });

  $("clearToken").addEventListener("click", async () => {
    try { await chrome.storage.session.remove(TOKEN_KEY); } catch {}
    await chrome.storage.local.remove(TOKEN_LOCAL);
    $("tokenInput").value = "";
    $("deviceLine").textContent = `设备标识 ${dev} · 已断开`;
  });

  $("openAccount").addEventListener("click", () => {
    chrome.tabs.create({ url: "https://marguerite.gxggm.com/account/?mode=login&next=%2Fadmin%2Flogin" });
  });
}

init();
