/* KB Wiki：证据链选项卡、citation 复制与控制台服务端路径。
 * 页面不连接知识库，也不发送查询；所有示例均为静态合成材料。 */
(function () {
  'use strict';

  var tabs = Array.prototype.slice.call(document.querySelectorAll('[data-kw-tab]'));
  var panels = Array.prototype.slice.call(document.querySelectorAll('[data-kw-panel]'));

  function activateTab(name, moveFocus) {
    var activeIndex = 0;
    tabs.forEach(function (tab, index) {
      var selected = tab.getAttribute('data-kw-tab') === name;
      tab.setAttribute('aria-selected', String(selected));
      tab.tabIndex = selected ? 0 : -1;
      if (selected) activeIndex = index;
    });
    panels.forEach(function (panel) {
      panel.hidden = panel.getAttribute('data-kw-panel') !== name;
    });
    if (moveFocus) tabs[activeIndex].focus();
  }

  tabs.forEach(function (tab, index) {
    tab.addEventListener('click', function () {
      activateTab(tab.getAttribute('data-kw-tab'), false);
    });
    tab.addEventListener('keydown', function (event) {
      var nextIndex = null;
      if (event.key === 'ArrowRight') nextIndex = (index + 1) % tabs.length;
      if (event.key === 'ArrowLeft') nextIndex = (index - 1 + tabs.length) % tabs.length;
      if (event.key === 'Home') nextIndex = 0;
      if (event.key === 'End') nextIndex = tabs.length - 1;
      if (nextIndex === null) return;
      event.preventDefault();
      activateTab(tabs[nextIndex].getAttribute('data-kw-tab'), true);
    });
  });

  /* 与 site-auth.js 同样的原因：/control/ 是网关/服务端路由，不是 website/
   * 内的静态目录。无 JS 或 file:// 预览保留 control.html 说明页，HTTP 下
   * 使用真实控制台根路径，不拼接 /settings/knowledge 之类未证实的深链。 */
  var controlLinks = document.querySelectorAll('[data-control-href]');
  if (/^https?:$/.test(window.location.protocol)) {
    Array.prototype.forEach.call(controlLinks, function (link) {
      link.setAttribute('href', link.getAttribute('data-control-href'));
    });
  }

  var copyButton = document.querySelector('[data-copy-citation]');
  var copyStatus = document.querySelector('[data-copy-status]');
  var citation = 'kb://doc_0/chunk/1';

  function setCopyStatus(message, failed) {
    if (!copyStatus) return;
    copyStatus.textContent = message;
    copyStatus.setAttribute('data-state', failed ? 'error' : 'done');
  }

  function legacyCopy() {
    var field = document.createElement('textarea');
    field.value = citation;
    field.setAttribute('readonly', '');
    field.style.position = 'fixed';
    field.style.opacity = '0';
    document.body.appendChild(field);
    field.select();
    var copied = false;
    try {
      copied = document.execCommand('copy');
    } finally {
      document.body.removeChild(field);
    }
    if (!copied) throw new Error('copy command rejected');
  }

  if (copyButton) {
    copyButton.addEventListener('click', function () {
      var done = function () { setCopyStatus('已复制：' + citation, false); };
      var fallback = function () {
        try {
          legacyCopy();
          done();
        } catch (error) {
          setCopyStatus('浏览器未允许复制，请手动选择 citation。', true);
        }
      };
      if (navigator.clipboard && typeof navigator.clipboard.writeText === 'function') {
        navigator.clipboard.writeText(citation).then(done).catch(fallback);
      } else {
        fallback();
      }
    });
  }
})();
