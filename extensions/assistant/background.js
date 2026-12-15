/* Marguerite 助手 · 后台：只负责把侧栏挂到工具栏图标上。
 * 不抓取页面内容、不发心跳、不读取管理数据。 */
const openSidePanel = () =>
  chrome.sidePanel
    .setPanelBehavior({ openPanelOnActionClick: true })
    .catch(() => {});

chrome.runtime.onInstalled.addListener(openSidePanel);
chrome.runtime.onStartup.addListener(openSidePanel);
chrome.action.onClicked.addListener((tab) => {
  if (!tab || !tab.id) return;
  chrome.sidePanel.open({ tabId: tab.id }).catch(() => {});
});
