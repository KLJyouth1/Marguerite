/* Marguerite 助手 · 设置页：只做说明与快捷入口，不读写任何账号数据。 */
const SITE = "https://marguerite.gxggm.com";
const t = window.MA_I18N.t;

window.MA_I18N.init();

function renderVersion() {
  document.getElementById("verLine").textContent =
    t("opt.version", { v: chrome.runtime.getManifest().version });
  document.title = t("opt.pageTitle");
}

renderVersion();
window.MA_I18N.onChange(renderVersion);

const open = (path) => () => chrome.tabs.create({ url: SITE + path });
document.getElementById("openAccount").addEventListener("click", open("/account/"));
document.getElementById("openDownload").addEventListener("click", open("/download.html"));
document.getElementById("openDocs").addEventListener("click", open("/docs.html"));
document.getElementById("langBtn").addEventListener("click", () => window.MA_I18N.toggle());
