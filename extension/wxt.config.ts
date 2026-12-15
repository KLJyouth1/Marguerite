import { defineConfig } from 'wxt';

// Marguerite 超脑扩展 MVP — MV3 铁律（见 README.md）：
// - host_permissions 仅 https://marguerite.gxggm.com/*，无 <all_urls>，无 broad tabs
// - 权限仅 storage / alarms / notifications / sidePanel；不申请 cookies
// - 禁止远程代码：无 eval、无 new Function、无动态加载外部脚本，全部代码打进包里
// - content script 仅注入 marguerite.gxggm.com/admin/*
export default defineConfig({
  manifest: {
    name: 'Marguerite 超脑',
    description:
      'Marguerite 超脑常驻值班终端：在管理台内查看超脑状态、告警与审批队列，触发已批准的维护动作，起草修复建议。',
    version: '0.1.0',
    permissions: ['storage', 'alarms', 'notifications', 'sidePanel'],
    host_permissions: ['https://marguerite.gxggm.com/*'],
    action: {
      default_title: 'Marguerite 超脑',
      default_popup: 'popup.html',
    },
    side_panel: {
      default_path: 'sidepanel.html',
    },
    options_page: 'options.html',
    // 最低 Chrome 版本依据：本扩展使用 sidePanel API（Chrome 114+），并在 popup 中调用
    // chrome.sidePanel.open()（Chrome 116+ 才提供），故取两者较高者 116。
    minimum_chrome_version: '116',
    // content_scripts 由 entrypoints/content.ts 的 defineContentScript(matches) 生成，
    // 此处不再重复声明（重复声明会导致同一脚本注册两次）。
    web_accessible_resources: [],
  },
});
