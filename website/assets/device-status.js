(() => {
  const platform = navigator.userAgentData?.platform || navigator.platform || '';
  const mobile = /Android|iPhone|iPad|iPod/i.test(navigator.userAgent) ||
    (/Mac/i.test(platform) && navigator.maxTouchPoints > 1);
  let message = '此版本仅提供 Windows x64 安装包。';
  if (mobile) message = '请在 Windows x64 电脑上安装。手机和平板可在此查看发布记录。';
  else if (/Win/i.test(platform)) message = '检测到 Windows。请先在系统设置中确认电脑为 x64 架构。';
  else if (/Mac|Linux|CrOS/i.test(platform)) message = '此版本没有适用于当前系统的安装包，仅提供 Windows x64 版。';
  document.querySelectorAll('[data-device-status]').forEach(node => { node.textContent = message; });
})();
