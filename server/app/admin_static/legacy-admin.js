/* Legacy 运营后台页驱动（finance / guardian / settings）。
   历史背景：这三页原本由一份完整的 admin.js 驱动，后来 admin.js 被换成
   「跳转 /account/」的存根，导致页面一打开就被重定向、内容永远看不到。
   本文件只补回这三页需要的最小行为：登录态探测 → 显示登录块或数据块。
   不接管导航、不改内容；真实后台操作仍在 /admin/ 控制台里。 */
(function () {
  'use strict';

  var authNote = document.querySelector('[data-admin-auth]');
  var loginBlock = document.querySelector('[data-admin-login]');
  var dataBlock = document.querySelector('[data-admin-data]');
  var hostNote = document.querySelector('[data-login-host-note]');
  /* 探测超时写成具名常量：避免裸魔数，也让超时口径可审计。 */
  const PROBE_TIMEOUT_MS = 8000;

  function setAuth(text, state) {
    if (!authNote) return;
    authNote.textContent = text;
    authNote.setAttribute('data-state', state || 'pending');
  }

  function showLogin(reason) {
    setAuth(reason || '未登录：请先登录后再查看。', 'unauthenticated');
    if (loginBlock) loginBlock.hidden = false;
    if (dataBlock) dataBlock.hidden = true;
  }

  function showData(text) {
    setAuth(text || '已登录。', 'authenticated');
    if (loginBlock) loginBlock.hidden = true;
    if (dataBlock) dataBlock.hidden = false;
  }

  /* file:// 预览不探测接口：静态打开时不报错，直接给访客态。 */
  if (location.protocol === 'file:' || typeof window.fetch !== 'function') {
    showLogin('本地预览：未连接后端，无法确认登录态。');
    return;
  }

  setAuth('正在确认登录态与角色…', 'pending');

  var controller = typeof AbortController === 'function' ? new AbortController() : null;
  var timer = window.setTimeout(function () { if (controller) controller.abort(); }, PROBE_TIMEOUT_MS);

  fetch('/api/v1/auth/session', {
    credentials: 'same-origin',
    signal: controller ? controller.signal : undefined
  }).then(function (response) {
    if (!response.ok) throw new Error('HTTP ' + response.status);
    return response.json();
  }).then(function (payload) {
    window.clearTimeout(timer);
    if (payload && payload.authenticated === true) {
      var isAdmin = payload.admin_entry === true ||
        (Array.isArray(payload.memberships) && payload.memberships.some(function (m) {
          return m && (m.role === 'owner' || m.role === 'admin');
        }));
      if (isAdmin) {
        showData('已登录（管理员）。');
      } else {
        showLogin('已登录但不是管理员角色：后台分区按角色隐藏。');
      }
      return;
    }
    showLogin('未登录（HTTP 401）：请先登录后再查看。');
  }).catch(function (error) {
    window.clearTimeout(timer);
    if (hostNote) {
      hostNote.hidden = false;
      hostNote.textContent = '登录态探测失败：' + (error && error.message ? error.message : '未知错误') +
        '。本页不会因此显示任何数据。';
    }
    showLogin('无法确认登录态：接口不可达或未登录。');
  });
})();
