# 远程助理：手机局域网接入 + 微信（OpenClaw 接口）落位设计

日期：2026-11-02 · 输入：竞品助理界面截图（IM 连接工牌卡 / 最近任务 / 工作产物 / 跨项目侧栏）
状态：N1 已落地并有测试证据；N2/N3 待决策与施工。

## 1. 先说结论：要造的东西，八成已经在仓库里

勘察（全部读到源码，不是文档印象）后的事实表：

| 竞品能力 | 我们项目的现状 | 证据 |
|---|---|---|
| IM 渠道接入（微信/TG/Discord…） | **已有完整一层**：12 个适配器 + 归一化消息 + 配对 + 白名单 + @门控 | `pyengine/src/opensquilla/channels/`（telegram/discord/feishu/dingtalk/qq/slack/matrix/wecom/terminal/websocket…） |
| 渠道插件外部装载 | **已支持**：`entry_points(group="opensquilla.channels")`，与内置同名时内置优先并告警 | `channels/registry.py:139`（`discover_plugins`） |
| 入站鉴权血统（防伪造发送者） | **已支持**：`IngressVerification`（默认 `LEGACY_UNVERIFIED`）+ `AuthenticatedPrincipal`，管理员判定要求"认证主体==归一化发送者" | `channels/types.py:38-98`、`channels/admission.py:45-77` |
| 私聊配对 / 白名单 / 群 @门控 | **已支持且与 OpenClaw 同词汇**：`dm_access: pairing\|allowlist\|open`（默认 pairing）、`allowed_senders`（allowlist 时缺 senders 直接配置报错） | `gateway/config.py:1621-1641`、`channels/_util.py:43-57` |
| 微信 | **企业微信已有**，且 `connection_mode="websocket"` 是 AI Bot **长连接**——不需要公网回调地址 | `channels/wecom.py:111-141`、`gateway/config.py:1739-1782` |
| IM 管理界面 | **已有**：渠道视图 + 成员面板 + 告警 + 事实层 | `webui/src/views/ChannelsView.vue`、`components/channels/*` |
| 手机经局域网直连 | **没有**：网关监听地址写死字面量 `("127.0.0.1", port)`，`GatewayConfig` 只有 origin 白名单（加法语义），无 bind 键 | `core/src/gateway/server.rs:367`、`core/src/persistence/config.rs:341-353` |
| 设备配对 / 令牌 / 二维码 | **没有**（`channels.pairings` 在纯 Rust 降级态是空台账自述） | `core/src/gateway/methods.rs:2463-2466` |
| 「一屏」聚合：最近任务 / 工作产物 / 工牌 | 零件齐、聚合面没有：任务=会话（`sessions.list`）、`taskBall.status` 只给 pending 计数与未读通知且**进程内不落盘**；产物有 `artifacts.list`；身份只有桌宠皮肤与 `model::persona::NAME`，无徽章 DTO | `core/src/gateway/task_ball.rs:47-106`、`core/src/gateway/artifacts.rs:30`、`core/src/gateway/pet.rs:178-205`、`core/src/model/persona.rs:127` |

**所以「怎么改」的主干不是重写渠道层，而是三件事：把已有的渠道层接上微信生态、给局域网开一道**受闸门管控**的门、把散着的数据拼成手机那一屏。**

## 2. N1（已落地）：`core/src/node/` 接入闸门

先闸门后门。监听器可以晚点开，但凭据模型一旦错了就修不回来，所以这一片只做判定与台账，**不含任何 bind()**。

- 一次性配对码：6 位、字母表去掉 `I O 0 1`（手抄误读就表现为"码不存在"，很难自助排查）、TTL 5 分钟、待发码 8 条封顶；`clock_behind` 单独成一条拒绝理由——时钟回跳不得把 TTL 隐性拉长。
- 逐设备令牌：复用网关同款 32 字节 base64url 生成器，**台账只存 SHA-256**，明文只在兑换当场返回一次。理由：`gateway-token` 是整机一份、不可撤销的 bearer 凭据，手机丢了必须能只踢掉那一台。
- 最小作用域：`observe ⊂ interact ⊂ command`，兑换固定发 `observe`；升到 `command` 只能由已鉴权侧调 `upgrade`，兑换路径拿不到这个函数。`upgrade` 不得清空 `observe` 底座。
- 撤销留档：在用设备 16 台封顶，撤销行不占名额但占历史，总行 32 触顶时**只淘汰最老的撤销行**——否则被踢的手机报的是"令牌不认识"而不是"你被撤销了"，安全排障最需要的这条线索就没了。
- 事件账 64 条环形，`to_audit_record` 接进 `audit_store` 的哈希链；事件与审计只留 8 位哈希前缀，不留明文凭据。
- 落盘 `config_dir()/node_registry.json` 原子写；**坏文件回落空台账**（沿用旧内存值等于让一次崩溃换来一个可重放的配对码）。
- `decide_bind(host, opted_in, active_devices)`：回环永远允许；非回环必须同时满足「显式 opt-in ∧ 至少一台未撤销的已配对设备 ∧ 地址在 RFC1918」。内网判定复用 `audit_store::airgap::is_private_lan`，与 WP5 外发白名单同一真相源，避免"出向认 LAN、入向各说各话"。`0.0.0.0` 与公网地址一律拒。

验证证据：`cargo check -p marguerite-core --lib` CHECK_RC=0；`cargo test -p marguerite-core --lib -- node::` **13 passed / 0 failed**，TEST_RC=0（`/e/temp/node_test_*.log`）。测试断言里刻意写死了三条"如果被删掉就该红"的锚点：明文令牌不得出现在落盘 JSON、撤销行不得被挤掉、事件里不得出现完整哈希。

## 3. N2（待决策）：局域网监听器 + 手机一屏

**需要用户点头的只有一件事**：不变量 #1「Web UI 仅回环托管」要不要加一条局域网例外。我的建议是要，但按下面这套限死：

1. 配置新键 `gateway.lan.{enabled, host, port}`，`enabled` 默认 **false**；`host` 必须过 `decide_bind`，UI 上直接显示拒绝理由（`BindError::explain`）。
2. 第二监听器与 127.0.0.1 那个**不同源、不同凭据**：LAN 侧只发白名单方法（一屏快照 + 桌宠互动 + 提醒确认），`sessions.*` / `config.*` / `sandbox.*` 一律不发；每个请求过 `NodeRegistry::authorize(token, need_scope)`。Origin 白名单不变（LAN 页面自带 origin，须单列，不能靠 `origin_allowlist` 的"加法"语义蒙过去）。
3. 展示配对码的入口在桌宠/设置页；配对成功后 LAN 侧只回一次明文令牌，之后任何界面都读不到。
4. 不做公网：对齐竞品也用 SSH 隧道 / Tailscale 而不是把端口抛到公网（本仓既有边界「不做公网隧道 relay」照旧）。
5. 落一条文档：`docs/agents/03-invariants.md` 加"局域网例外"子句 + `docs/agents/04-gotchas.md` 记"整机 gateway-token 不得下发到 LAN"这条坑。

一屏数据源全部取既有 RPC，缺生产者就如实留空、不伪造（同 `companion.rs` 里 `open_loops` 被压住的处理）：工牌=`pet.status`(皮肤/心情/能量/亲昵)+`model::persona::NAME`；最近任务=`sessions.list`；工作产物=`artifacts.list`；助理简报=`assistant.brief.get`；搭话=`assistant::companion`。

## 4. N3：微信两条路，先走不需要新依赖的那条

- **路 A（推荐先做）企业微信**：`wecom.py` 已实现 AI Bot 长连接模式（`connection_mode="websocket"`），**不需要公网 Request URL**，因此不与「不做公网隧道 relay」冲突。要做的是把它接出来：① 配置向导与 `onboarding.channel.*` 的 weixin/wecom 项；② `ChannelsView` 的启用/配对/告警文案；③ 把 `require_mention` 从适配器硬默认升为用户可配（现在只有 `ChannelAccessPolicy.mention_required_in_group=True`，配置面没有这个键，是相对 OpenClaw `groups."*".requireMention` 的真实缺口）。
- **路 B（可选外部桥）真·个人微信**：个人微信无官方 API。OpenClaw 的做法是把微信留在核心之外——通用渠道插件契约 + 腾讯官方维护的外部插件 `@tencent-weixin/openclaw-weixin`，`openclaw channels login --channel openclaw-weixin` 扫码，凭据落 `~/.openclaw`，插件只声明支持私聊。我们对应的接法有两种：(i) 往 `entry_points(group="opensquilla.channels")` 里装一个渠道插件；(ii) 写一个 `openclaw` 渠道适配器，把本机跑着的 OpenClaw Gateway 当作**我们的一个上游渠道**（入站帧归一化成 `IncomingMessage` + `IngressProvenance`，出站走它的 HTTP），微信协议合规与登录态由腾讯官方插件承担。
  **路 B 的诚实前置**：OpenClaw 是开源的，可按既有边界「开源可直读」去读它的 channel contract 再动手；本文只确认了包名/渠道 id/登录命令/dmPolicy 词汇，**没有**确认它的入站帧 schema，所以不能现在就写适配器。另需注意它要 Node 运行时——与「不运行时装 Node 包」边界冲突，只能是用户显式自装的外部桥，不进安装包。
- **不做**：逆向个人微信协议、公网 relay、群发爬取。

## 5. 令牌放大这条坑要写在前台

把 IM 接进来等于把「上下文窗口」变成一条按条计费的通道：一条微信消息进来是一轮 `sessions.prompt`，群里每 @ 一次都是一轮。既有实测教训（DSH/QQ 侧：接桥后上下文从 ~20 万涨到 ~40 万 token）说明**默认必须**：`dm_access=pairing` + 群 `requireMention` + 每会话独立 session key（`group_session_scope`）+ 长消息切分。这几条在代码里都已存在，缺的是把它们暴露在向导与文档里，而不是靠使用者知道去看源码。

## 6. 下一步（按此顺序施工）

1. N1 收进批次门禁（`bash scripts/verify.sh --clean --all`）。
2. N3 路 A：`require_mention` 配置键 + 企业微信长连接的向导/文案（改动集中在 `pyengine/gateway/config.py`、`channels/_util.py`、`webui` 渠道视图）。
3. N2：不变量例外确认 → 第二监听器 + LAN 白名单方法面 + 一屏快照 + `node.*` RPC 声明（`gateway/protocol.rs` 与 `methods.rs` 目前被并发会话占用，排在它落定之后）。同一批再决定要不要开 `/node pair|list|revoke|status` 命令族 —— 现在 `DshSlashKind::ALL` 是 8 条硬数组，加第 9 条要同步 §6 文档/CLI 漂移门禁里的 `docs/cli-reference.md`，所以它跟着监听器一起做才有意义（在此之前 `/node pair` 发出来的码没有消费者）。
4. 路 B：先读 OpenClaw 的 channel plugin SDK 与入站 schema，再决定 (i)/(ii)。
