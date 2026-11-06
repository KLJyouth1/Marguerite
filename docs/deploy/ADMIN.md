# 管理台信息架构与状态机

管理台地址 `/admin/`，纯 HTML/CSS/原生 JavaScript，由同一 FastAPI 进程托管；无 Node、npm、CDN 或第二进程。

## 会话与 RBAC

- `admin_users` 保存口令摘要和 `admin_role`（owner / reviewer / operator）；`admin_sessions` 保存可吊销服务端会话、CSRF、过期时间、IP 与 UA。
- owner 可执行全部操作；operator 可维护活动、上传资产与发送邮件；reviewer 可审核资产和申请。配置、授权档位与敏感写操作在服务端独立校验，不能只靠隐藏按钮。
- 产品授权四档与管理员角色是两表两语义：个人非商用、个人商用、小型组织（自然人成员 ≤20，含 20）、企业（>20）。任何档位都不会推导出管理员权限。

## 页面清单

每页在「字段表与可用操作」折叠区中同时列出字段、操作和空态文案。

| 页面 | 核心字段 | 操作 | 空态 |
|---|---|---|---|
| 登录 | 首次启动随机口令 | 登录、退出 | 口令错误显示错误，不透露账号细节 |
| 活动 | id/title/start/end/scope/visible_pages/note | 新建、编辑、删除 | 暂无活动 |
| 授权四档 | name/price/scope/features/note | 编辑保存 | 档位为空提示检查 seed |
| 资产审核 | bundle/metadata/status/SHA256 | 上传、批准、拒绝 | 暂无资产 |
| 下载统计 | 三类真实计数、IP/UA 摘要 | 查看汇总与最近记录 | 暂无下载记录 |
| 邮件 | SMTP 七项、四类模板、发送结果 | 配置、发送、查日志 | 暂无发送记录 |
| 支付预留 | 商户号/appid/APIv3/证书/回调 | 保存参数、看脱敏状态 | 未配置且不代表已开通 |
| 申请试用 | 申请、邀请码、试用记录 | 审核、发码、吊销 | 暂无申请 |
| 审计 | at/action/target/result/detail | 只读查看 | 暂无审计记录 |

## 申请 → 审核 → 邀请码 → 试用

```text
pending ──approve──> approved + unused invite ──redeem──> active trial
   │                         │  ├─expire──> expired（不可兑换）
   │                         │  └─revoke──> revoked（不可兑换）
   │                         └─redeem 后 used（再次兑换 409）
   └──reject───> rejected（不发邀请码）
```

- 申请防滥用：同邮箱或同 IP 每 24 小时最多 3 次，SQLite 真实计数，429 失败。
- 邀请码：加密随机数生成、绑定申请与邮箱、7 天有效、一次性、未使用时可吊销。
- 试用：兑换事务内检查并写入，14 天展示记录；它不是本地运行许可证。Marguerite bundle 下载后离线可用，后端不参与本地运行。
- 审核与吊销写入 `admin_audit`，历史不因后续状态覆盖。

## 邮件同意历史

`email_consent_events` 是追加式事件表。订阅、退订各自新增一行；营销发送只读取该邮箱最新状态。`email_messages` 单独保存每次发送结果，未配置、同意状态不足和 SMTP 异常均不伪装成功。
