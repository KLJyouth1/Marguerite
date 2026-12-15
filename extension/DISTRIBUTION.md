> ⚠️ **本工程是早期原型，当前发布版不在这里。**
>
> 本目录是 2026-12 的早期 WXT 原型（`package.json` 版本 `0.1.0`），**已不再产出发布版**。
> 发布真源是仓库里手工维护的解压目录 `extensions/superbrain`（0.2.3）与 `extensions/assistant`（0.1.1），
> 由 `extensions/README.md` 与 `node extensions/tests/verify-distribution.cjs` 对账。
> 在此执行 `npm run build` / `wxt zip` 产出的是 0.1.0 原型包，**不要用作分发**。

# 自托管 zip 分发说明（Marguerite 超脑扩展）

> Noah 已定：扩展分发为**自托管 zip（开发者模式加载），不上 Chrome Web Store**。
> 分发对象：**所有管理员**可从管理台后台获取（普通用户版另写计划，不在本包内）。

## 发布者操作（每次发布）

```bash
cd extension
npm install
npm run check     # tsc --noEmit，必须 0 报错
npm run package   # 构建 + 打包，产物见下
```

`npm run package`（`scripts/package.sh`）会：

1. 跑 `wxt build`，产物在 `.output/chrome-mv3/`；
2. 跑 `wxt zip`，生成 `.output/marguerite-superbrain-extension-<版本>-chrome.zip`；
3. 对 zip 生成 `SHA-256` 并写入 `.output/SHA256SUMS.txt`；
4. 把 zip + `SHA256SUMS.txt` 复制到 `dist/`（发布目录，不进仓库）。

版本号：`package.json` 与 `wxt.config.ts` 的 `version` 保持一致，每次发布递增
（当前 `0.1.0`；语义化版本：MVP 期间 `0.x`，稳定后 `1.0.0`）。

## 发布哈希清单

每次发布时，发布者须在管理台（或随附的发布记录）登记以下三项，管理员下载后核对：

| 项 | 内容 |
|---|---|
| 版本 | `package.json` 的 `version`（如 `0.1.0`） |
| 文件名 | `marguerite-superbrain-extension-<版本>-chrome.zip` |
| SHA-256 | `dist/SHA256SUMS.txt` 中的值 |

核对方法（Windows PowerShell）：

```powershell
Get-FileHash .\marguerite-superbrain-extension-0.1.0-chrome.zip -Algorithm SHA256
```

哈希不一致 → 不要安装，向发布者核实。

## 管理员安装步骤（开发者模式加载）

1. 从管理台后台下载 zip（后端端点就绪前，见 `docs/API-CONTRACT.md` 的对接说明；就绪前由发布者直接提供 zip + 哈希清单）。
2. 解压到固定目录（不要删除该目录，扩展从该目录加载；建议 `C:\Marguerite\superbrain-extension\`）。
3. 打开 Chrome → `chrome://extensions` → 右上角开启**开发者模式**。
4. 点**加载已解压的扩展程序** → 选择解压后的目录（内含 `manifest.json` 的那一层）。
5. 确认扩展显示为 **Marguerite 超脑 0.1.0**，权限只含 storage / alarms / notifications / sidePanel，
   且“网站权限”只含 `https://marguerite.gxggm.com/*`。若出现 `<all_urls>` 或 cookies 等额外权限，**不要安装**，立即反馈。
6. 先在管理台登录 owner/管理员账号，再点浏览器工具栏的超脑图标查看状态；
   首次应看到真实状态或诚实的“未接通”，绝不会凭空显示正常。
7. 在扩展设置页（右键图标 → 选项）按需开关四档能力；“触发维护动作”默认关闭。

## 更新

自托管 zip 无自动更新。每次新版本发布后，管理员重复“下载 → 核对哈希 → 解压覆盖同一目录 →
`chrome://extensions` 点扩展卡片的刷新按钮”即可；设置（能力开关、设备标识）保存在浏览器本地，不会丢失。
短期 token 随浏览器会话失效，更新后如需 token 须重新填写。
