Marguerite 扩展融合包（2026-12-11 无损合并，源目录已按要求删除）
=====================================================================
目录结构：
  superbrain/       超脑扩展最新完整版（manifest 0.2.2，可直接加载）
  assistant/        侧边助手扩展（manifest 0.1.0，可直接加载）
  archive/superbrain-0.1.0-bak-20261210/  旧版 0.1.0 完整快照（存档，不用于安装）
  archive/superbrain-0.2.1-dev/           0.2.1 开发中目录快照（存档，含 .bak）
  archive/extensions-20261210-SHA256SUMS.txt  原发布包校验和
  SHA256SUMS.txt    本包全部文件（含存档）的 SHA256
原五个路径：
  marguerite-superbrain-extension-0.2.2-chrome      → superbrain/
  marguerite-assistant-extension-0.1.0-chrome       → assistant/
  marguerite-superbrain-extension-0.1.0-chrome      → archive/superbrain-0.2.1-dev/
  marguerite-superbrain-extension-0.1.0-chrome.bak-20261210 → archive/superbrain-0.1.0-bak-20261210/
  marguerite-extensions-20261210/（两份 zip + SHA256SUMS）→ zip 内容与 superbrain/、assistant/ 逐字节一致（原 SHA256 已核对），仅保留其 SHA256SUMS.txt
安装方式（Chrome / Edge，开发者模式）：
  解压后 → chrome://extensions → 开发者模式 → 加载已解压的扩展程序 → 选择 superbrain/ 或 assistant/ 子目录。
两个扩展各自独立安装；archive/ 仅存档，不用于安装。
