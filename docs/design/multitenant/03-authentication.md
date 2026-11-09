# 03 · 注册、登录与会话

## 1. 密码

新终端用户使用 `hashlib.scrypt`：随机 16 字节 salt、32 字节输出、`N=32768, r=8, p=1`（约 32 MiB 内存），编码含算法与参数，校验使用常量时间比较。scrypt 与 Argon2id 同属专用密码 KDF；本机无 argon2 包，因此不引入未核验依赖。既有后台 PBKDF2 账号保持不动，不能据此宣称全站已统一成 scrypt。

注册将邮箱去空格并转小写；口令最少 12 位、最大 1024 字节。登录失败统一返回“邮箱或口令错误”，不暴露账号是否存在；不存在的账号也执行一次固定 dummy scrypt 校验。

## 2. 会话取舍

采用 **opaque token + HttpOnly Cookie + 服务端会话表**，不采用纯 JWT：

- 浏览器 XSS 不能读取 access/refresh cookie；登出、改密、设备吊销可立即生效。
- JWT 的无状态校验便于水平扩展，但即时吊销需要额外 denylist/短 exp，仍要查状态；当前单体没有收益。
- access 与 refresh 都是至少 256 位随机数，数据库只保存 SHA-256 摘要。access 30 分钟，refresh 30 天；刷新时旋转两个 token，旧 refresh 摘要在事务内原子替换。
- Cookie 默认 host-only，不写 `Domain`；`SameSite=Lax`、`HttpOnly`、`Path=/`。HTTP 本地 IP 下不强制 `Secure`；HTTPS 请求自动加 `Secure`，可显式配置覆盖。
- 所有 Cookie 鉴权的写请求要求 `X-CSRF-Token` 与会话绑定值一致；CSRF token 与登录会话绑定并哈希落库。

设备会话列表展示设备名、创建/最近使用/过期/吊销时间。改密与找回成功吊销该用户全部会话；单设备退出只吊销当前会话。

## 3. 爆破防护

`mt_login_rate_limits` 以“规范化邮箱 + 客户端 IP”的加盐 SHA-256 为键，在事务中记录连续失败与 `locked_until`。连续 5 次失败锁定 15 分钟；成功登录清除该键。代理后的真实 IP 只在明确配置可信代理时采用转发头，默认用 socket peer。

## 4. 邮箱验证与找回

`mt_email_tokens` 只保存 token 摘要、用途、用户、到期、消费时间与**发信时基址快照**。验证/找回链接在发信时生成并快照，后续改域名不重写历史链接。

邮件适配器分为：

- `sandbox`：明确返回 `delivery.mode=sandbox` 与仅沙箱可见的 debug token；未发生真实投递，不计入邮件送达。
- `smtp`：使用现有 SMTP 配置发送；SMTP 未配置/发送失败必须返回可见错误，不伪造 sent。

找回接口生产响应始终保持通用文案，避免账号枚举。重置 token 一次性、30 分钟有效；验证 token 24 小时有效。
