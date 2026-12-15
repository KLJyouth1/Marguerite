> ⚠️ **本工程是早期原型，当前发布版不在这里。**
>
> 本目录是 2026-12 的早期 WXT 原型（`package.json` 版本 `0.1.0`），**已不再产出发布版**。
> 发布真源是仓库里手工维护的解压目录 `extensions/superbrain`（0.2.3）与 `extensions/assistant`（0.1.1），
> 由 `extensions/README.md` 与 `node extensions/tests/verify-distribution.cjs` 对账。
> 在此执行 `npm run build` / `wxt zip` 产出的是 0.1.0 原型包，**不要用作分发**。

# Marguerite 超脑 Chrome 扩展 MVP

Phase 2 浏览器终端：超脑在浏览器里的“手眼”。瘦客户端，决策在服务端超脑；
扩展只做观察、展示、审批、触发已批准动作、起草修复建议。

- 框架：WXT 0.21 + TypeScript + MV3（`npx wxt@latest init` 脚手架，vanilla 模板）
- 分发：**自托管 zip**（Noah 已定，不上 Chrome Web Store），开发者模式加载
- 分发对象：所有管理员可从管理台获取（Noah 已定）；普通用户版另写计划，不在本包内

## 目录

| 位置 | 作用 |
|---|---|
| `entrypoints/background.ts` | 常驻心跳（每分钟拉一次超脑状态）、告警轮询、角标计数、离线缓存最近状态 |
| `entrypoints/content.ts` | 仅注入 `marguerite.gxggm.com/admin/*`，挂超脑浮层（状态灯、告警、审批队列）；只挂自己的 Shadow DOM 容器，不改动管理台原有 DOM |
| `entrypoints/popup/` | 快速状态：健康、未读告警数、最近动作 |
| `entrypoints/sidepanel/` | 完整指挥台：状态/审批/修复草稿/时间线/审计日志/规则开关/kill-switch |
| `entrypoints/options/` | 设置页：四档能力开关、短期 token 管理、设备标识、本地审计（只读） |
| `lib/api.ts` | 通信层：只调 `https://marguerite.gxggm.com/api/superbrain/*` |
| `lib/store.ts` | 能力开关、离线缓存、设备标识、本地只读审计记录 |
| `lib/audit.ts` | 审计：每个动作先调服务端审计接口、再写本地记录 |
| `docs/API-CONTRACT.md` | 后端接口约定与对接说明（含管理台下载 zip 的后端端点对接说明） |
| `DISTRIBUTION.md` | 自托管 zip 分发说明（加载步骤、版本号与发布哈希清单） |
| `scripts/package.sh` | 构建 + 打包 + 生成 SHA-256 清单 |

## 构建与打包

```bash
npm install
npm run check    # tsc --noEmit
npm run build    # wxt build，产物在 .output/chrome-mv3/
npm run package  # 构建 + wxt zip + 生成 SHA-256 清单（见 DISTRIBUTION.md）
```

## MV3 铁律（违反即不合格）

- 禁止远程代码：无 `eval`、无 `new Function`、无动态加载外部脚本，全部代码打进包里。
- `host_permissions` 仅 `https://marguerite.gxggm.com/*`，无 `<all_urls>`，无 broad `tabs` 权限。
- 其他权限只要 `storage`、`alarms`、`notifications`、`sidePanel`，不申请 `cookies`。
- 每个能力（观察、通知、触发维护动作、起草修复）单独开关，可关可开，关掉即失效，无需重装。
  触发维护动作默认关闭，须管理员显式开启。
- 扩展里不存任何密钥、token 明文：短期 API token 只放 `chrome.storage.session`，随浏览器会话失效。
- 不读取用户在其他网站的浏览数据；不注入非管理台页面。
- 不替 Noah 点“确认身份”/输密码/过验证码；不自动发布内容。

## 诚实边界

- 后端断开时所有界面显示“未接通”，绝不编造状态；离线只展示最近一次成功同步的缓存并标注时间。
- 修复建议只是“草稿”：以 diff 形式展示，Noah 点批准后才由后端执行；扩展本身不改任何配置、不直连服务器 shell。
- 删数据 / 退款 / 对外发布不在扩展能力内，必须 Noah 本人操作。
- 后端接口见 `docs/API-CONTRACT.md`：字段缺失或 404 时按“未接通”处理；接口最终形状以 Phase 1 服务端一路的落点为准，扩展侧已按“未接通降级”做了容错。

## 审计

扩展做的每一个**写操作**（批准、驳回、触发、批准修复、kill-switch、改开关）都调服务端审计接口记事件
（`actor=extension` + 设备标识），扩展本地也留一份只读记录（上限 500 条，options 页 / side panel 审计页可看，
不可编辑删除）。**与设计稿 §B3 的一处有意偏差**：查看类动作（每分钟心跳轮询、打开 popup/浮层）只记本地、
不发服务端——否则每分钟一条审计事件会刷爆审计哈希链；全部写操作仍是服务端 + 本地双记。若 Noah 要求查看也进
服务端审计，需后端另给一条低频聚合接口（不在本 MVP 内）。
