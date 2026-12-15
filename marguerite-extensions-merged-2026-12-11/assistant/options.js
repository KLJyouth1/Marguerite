/* Marguerite 助手 · 设置页：只做说明与快捷入口，不读写任何账号数据。 */
const SITE = "https://marguerite.gxggm.com";

document.getElementById("verLine").textContent =
  `扩展 ${chrome.runtime.getManifest().version}`;

const open = (path) => () => chrome.tabs.create({ url: SITE + path });
document.getElementById("openAccount").addEventListener("click", open("/account/"));
document.getElementById("openDownload").addEventListener("click", open("/download.html"));
document.getElementById("openDocs").addEventListener("click", open("/docs.html"));
