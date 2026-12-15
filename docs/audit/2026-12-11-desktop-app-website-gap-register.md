# 2026-12-11 桌面端 / App / 官网前端缺口登记（实况复核版）

> 方法：先通读上传文档、对话导出、PDF 与两条豆包线程，再回本地仓库逐条实测对账；
> 结论分四种状态：**本地已见修复** / **本地仍成立** / **阻塞于 Noah（凭据或决策）** / **本轮未复核**。
> 红线：不动 master、不 push、不 checkout/restore/stash；既有未提交改动不覆盖；
> 任何“已连接 / 已完成 / 已出包”必须有真实 API、DB 或服务端状态支撑，做不到就标“未接通 / 未实现”。

## 0. 本轮反思与定位

上一轮及更早智能体反复被指出“没让 Noah 满意”。复盘的核心问题不是功能点多少，而是：
1. **把工具/登录态当成前置阻塞，而不是先理清逻辑再选手段**。两条豆包线程实测在内置浏览器里无需登录即可访问；能 CLI / 脚本取证的就不依赖 GUI。
2. **沿用旧报告口径下结论**，未在当前工作树复核。本轮复核已推翻旧报告两处：账号中心调试链接上屏、生态台 favicon 404，本地均已修复（见 §4）。
3. **把“跑过某工具 / 某智能体自述成功”当成完成**。本仓库铁律是 `verify.sh --clean --all` 全绿 + 新鲜证据；本轮只跑了与静态官网相关的子集门禁，未跑全量 Rust/WebUI/侧车门禁，因此下文不声称整体通过。
4. 产品视角缺失：只补页面，没先按“四端一致性 → 信息架构 → 视觉令牌 → 动效 → 真实数据闭环”的顺序排优先级。下文按这个顺序给出计划。

## 1. 仓库实况（2026-12-11 实测）

| 项 | 实测 |
|---|---|
| 仓库根 | `D:\Downloads\Marguerite` |
| 当前分支 / HEAD | `muse-bridge` / `55c28b78` |
| 远端 | `origin/muse-bridge` `63f94810`（本地落后 1 个提交，即 DIGEST 记录的官网改进 + 超脑 Phase1/2 合并推送）；`origin/master` `75450aa5`，本地 master `406e4e4b` ahead 28；另有 `origin/muse-bridge-wip=ac99caef`、`origin/audit/guard-and-test-selfproof=d0a540ff` |
| 工作树 | 长期脏状态（用户明确要求不 commit）；`website/assets/bca/`、`states-v3/` 已 staged（A），`website/bca.html` 为 AM，`website/bca/` 三张详情页未跟踪（??） |
| 服务器侧 | 登录态、账号密码与生产库不在本会话；**未取得前不对服务器改动下结论** |
| 版本单一来源 | 桌面 `core/Cargo.toml` 0.2.25；workbench `workbench/VERSION` 1.1.0，与 `server/.../api.py`、前端 `package.json` 三处同步，`workbench/packaging/check_version_sync.py` 强制 |

## 2. 本轮已交付（BCA 公开页）

- `website/bca.html`：PDF 暖棕风格索引页（封面元数据表 + 三项目列表 + Twilio 路线图与候选表 + 竞赛时间线 + 获奖空态 + 邮件申请入口）。
- `website/bca/mallow-hotline.html`：Mallow Hotline 独立计划页。
- `website/bca/mallow-states.html`：48 段状态视频详情页（三则预览、24 态表、M/W 区别表、48 个下载链接、接入规范与待办）。
- `website/bca/superbrain-extension.html`：超脑 0.2.2 / 助手 0.1.0 扩展详情页（manifest 实测字段、自托管分发、未接通状态）。
- `website/sitemap.xml`：补三条详情页条目。

### 2.1 本轮门禁结果（静态官网子集，真实退出码）

| 门禁 | 退出码 | 读数 | 归因 |
|---|---|---|---|
| `check-website-links.py` | 0 | files=29，internal_links=715，broken=0 | 通过 |
| 详情页递归内链自核（75 链，含锚点） | 0 | errors=0 | 通过（仓库门禁只扫顶层 `website/*.html`，详情页属其盲区，已自补脚本核对） |
| `check-pricing-config.py` | 0 | NODE_CASES PASS=13 FAIL=0 | 通过 |
| `check-hardcoded-values.py` | 1 | hits=1589，baseline=1554，**new=35**，fixture=189；8 条基线失效 | 见 §2.2 |
| `check-website-authority.py` | 1 | HONEST_COPY 1 处：`website/index.html:291` 用量区缺“更新时间”（同页其余令牌/对比度/动效/预算/响应式/键盘/媒体内联全 PASS，JS gzip=43505B） | 既有欠账；`index.html` 是他人未提交改动，本轮未越界改 |
| `check-website-prices.py` | 1 | matches=11，**全部命中本轮 `website/bca.html`**（口径仅限该脚本对 `website/` 顶层 HTML 的扫描；边界：不覆盖 `website/bca/` 子目录、JS、CSS 或图片内文字，也不代表全站只有这 11 处金额）：Twilio 总奖/分项奖、$25 推广码、Codegeist/Agent Harness/Name That LLM/Open Agentic Web/Cloud9/Smart Buildings/Imagine Cup 奖金与 Credits | 见 §2.2；价格门禁无编辑事实/商品定价区分 |
| `check-website-publish-surface.py` | 1 | 6 处 `publish_root_untracked`：三张详情页 + 三 states 预览 poster（idle-w/greeting-w/celebrate-m.jpg）均未跟踪也未忽略 | 本轮引入；属“待首次入库”状态，待纳入版本管理走门禁或移出 `website/` |
| `check-website-claims.py` | 1 | 2 处漂移：`field-notes.html` rust_lines 557,155 vs 实测 557,426；fe_lines 521,229 vs 实测 521,240 | 既有文档漂移；`field-notes.html` 是他人未提交改动，且实测按脏工作树提交集统计，本轮未越界改 |

### 2.2 需要处置的门禁红项

- **硬编码基线（new=35 + 8 条失效）**：新命中几乎都是详情页公开链接（GitHub / YouTube / Twilio / 域名）与视频时长 `3.5s / 4.3s / 2.5s`、`500ms` 交叉淡化——属内容数据，不是设计令牌，与 2026-12-11 基线登记口径一致。处置：按既有 `--prune-stale` 回收失效条目，再逐条登记新内容字面量并上调 `baseline_cap`（须先分清工作树既有欠账与本轮新增，不得把他人改动记到本轮头上）。本轮未擅自改写治理台账。
- **价格门禁把竞赛奖金判为硬编码价格**：11 处全在 `bca.html`（边界：这里的“全在”仅指该脚本本轮报告的 11 条匹配，不覆盖其他页面、子目录或其他写法），$30,000/$7,500/$3,000/$1,500（Twilio）、$25 推广码、$120,000+（Codegeist）、$400,000（Agent Harness）、$50,000/$5,000（Name That LLM）、$10,000+（Open Agentic Web）、$25,000（Cloud9）、$40,000（Smart Buildings）、$30,000（Twilio）、$250,000 + $1,000,000 Startup Credits（Imagine Cup）均为**外部竞赛编辑事实**（仅指本条列出的这 11 处匹配，不覆盖其他页面或其他写法的金额），不是 Marguerite 商品定价。`check-website-prices.py` 无编辑事实/商品定价区分，也无白名单与自测。处置方向：在门禁内为竞赛/调研类金额加窄口径白名单（须配自测证明真实商品价仍被抓），或把事实金额落 JSON；**门禁属治理台账，本轮按红线未擅自改策略**，留待 Noah 拍板。
- **发布面未跟踪**：三张详情页要么纳入版本管理走门禁，要么移出 `website/`；本轮按红线未 `git add`、未写 `.gitignore` 把待发布页面藏进忽略。
- **field-notes 行数漂移**：需用 `check-website-claims.py` 同一提交集口径重算 Rust/前端行数后更新声明；该文件为他人未提交改动，本轮未改。

### 2.3 本轮三张详情页发布面自查（仓库门禁盲区，已按 publish-surface 同口径补核）

- 极限话术（全网第一/业界领先/遥遥领先/最强/颠覆性/革命性）：0 处；无出处两位小数百分比：0 处；远端 `<script src>`：0 处。
- 站内目标全部在位：`index/pro/ecosystem/docs/download/bca.html` 存在；`assets/bca/` 三张素材（thumbnail.png、business-plan.pdf、architecture-diagram.png）在位；`assets/mallow/states-v3/` 48 段 mp4 在位。
- 已修复三页 `canonical`：原先写成 `bca/xxx.html`，浏览器按页面目录相对解析会落到 `/bca/bca/xxx.html`；已按 `admin/*` 子目录页约定改为裸文件名 `xxx.html`。
- 已补媒体内联合规：states 三则预览视频原先缺 `poster`；已用 ffmpeg 抽首帧生成本地 poster（`idle-w.jpg` / `greeting-w.jpg` / `celebrate-m.jpg`，位于 `assets/mallow/states-v3/`），并补 `poster` 属性。
- 已移除第三方嵌入：Hotline 页原内嵌 YouTube `youtube-nocookie` iframe（权威门禁 RESOURCE_LOCAL 把 iframe src 也纳入本地自持判据）；改为本地占位说明框，仅保留 `youtu.be` 文本外链（外链 `<a>` 不算运行时依赖）。待视频自托管进 `assets/` 后再内嵌播放器。
- 本轮临时自核脚本复刻 RESOURCE_LOCAL / MEDIA_INLINE / 站内死链 / 极限话术 / viewport 口径扫描 4 个 BCA 页面，0 缺陷；既有跟踪集门禁重跑：links exit 0、authority 仅余既有 index.html:291 欠账。

## 3. 桌面端（webui Vue3 + Tauri 壳）缺口

> 盘点基线：`webui/src/views` 100 个文件（.vue + 测试），`themes/` 60 文件、`styles/` 20 文件；`gui/` 是纯 Tauri 壳，加载网关 `http://localhost:18790/control/`，前端只在 webui 一处维护。

### 3.1 执行闭环未接线（P1，来自桌面重构导出，本轮未在代码内逐条复核）
1. **模型能力矩阵未进主选模链路**：上下文 / 最大输出 / 模态 / 结构化 / 成本约束已能计算，但生产聊天仍主要走另一套 `select_model(intent, complexity)`；应合并为“硬约束过滤 → 质量/成本/延迟评分 → 显式选择优先”。
2. **错误分类未转自动恢复**：已有 context 溢出、限流、超时分类与补救计划，但 HTTP 主路径未见调用 `classify_observation`；溢出后应自动“保护任务契约 → 压缩/交接 → 重试”，而非直接失败。
3. **超时学习缺进度与规模感知**：保留现有 P90、连续退避、防自激；补输入规模、资源负载、心跳、阶段耗时、整体 deadline 与取消清理宽限；模型可建议 ETA，但不能无限自延。
4. **混合检索未进入每轮自动召回**：BM25 / 向量 / RRF / 查询改写 / 图谱都已存在，自动召回仍主要走 BM25；先 shadow 对比，再按 query 类型启用混合检索、跨层去重、时效裁决与引用反馈。
5. **经验库未从“记录过”升到“验证过且有用”**：只有具备根因、复现、修复、验证证据的解法才给高置信权重；失败方案留为带边界的负例，与下一次 attempt 的错误签名关联。
- 架构对象建议：`TaskEnvelope`（目标/约束/权限/预算/验收/交付物）+ `AttemptRecord/EvidencePacket`（假设/动作/错误签名/恢复/副作用/证据）。

### 3.2 构建与测试边界（实测自证口径，2026-12-06 基线）
- e2e 仅确定性子集，**仍有 17 个 spec 在待修复清单**；桌面 release bundle 未生成（`--release` 门禁未跑）；APK 真机安装/运行未验证。
- 研究报告 P1/P2 只部分落地：HTTP 溢出自动恢复、向量混合自动召回、动态超时 TaskEnvelope 闭环仍未接线。
- 工作树脏（当时 1001+），按要求未 commit。

### 3.3 设计 / 排版 / 动效待办（本轮方向，待与品牌令牌对齐）
- 多套 theme tokens/skins/layers/route-fx/chat-surface 并存，需先核对令牌单一真源，避免各视图各自取色（对照官网 P1 的硬编码色值问题，见 §4）。
- 动效候选底座（来自开源调研，**选型待前端栈确认**）：Motion（通用动效引擎，MIT）；点睛动效参考 dinggao 免费 12 件；组件底座 Tailwind 栈用 DaisyUI、否则 shadcn/ui；按钮 / 胶囊 / 开关全站定型后统一，不各处拼凑。落地前先读 `LOGO.md` 与 `brand/`，橙色面积 ≤4%，静态标禁渐变/投影/描边/3D。

## 4. 官网与服务端控制台缺口

### 4.1 本轮本地复核：旧报告 P0 已修复（不再挂账）
- **账号中心调试链接上屏**：旧 P0 指 `account.js` 把 `debug_url` 渲染给用户。本地复核 `server/app/account_static/account.js:1837-1848、2064-2067`：沙箱分支只显示“邮件发送未启用（沙箱模式），请联系管理员…”，不再打印含一次性令牌的调试链接；代码注释明确令牌进历史/截图/转发的风险。**本地已见修复。**
- **生态台 favicon 404**：旧 P0 指 `/assets/brand/logo-mark.svg` 无 `/assets` 挂载。本地复核 `server/app/ecosystem/console/index.html:9` 已改指 `/account/brand/favicon.svg`；`main.py:1107` 挂载 `/account` 到 `account_static`，且 `account_static/brand/favicon.svg` 文件在位。**本地已见修复。**

### 4.2 本地仍成立 / 残留（P1，旧报告记录，本轮部分复核）
- 账号中心仍向用户暴露实现细节：`account_static/index.html:155`“服务端只保存 scrypt 哈希”、`:579` 心跳周期口径等；建议删除或折进 tooltip。（本轮复核到行号，未改文案）
- 旧报告记录、**本轮未逐条复核**：admin 控制台 62 个硬编码色值、8 级字号阶梯、1580px 最大宽度导致大屏两侧死白、生态台自绘字母 M 标与青绿主色偏离令牌、gateway 控制台空品牌位与内部代号“NEXUS · 实时运算中枢”、四个控制台仅深色而 admin 默认 light 导致跨导航明暗突变、`mg.account.theme` 与 `mg.site.theme` 两端不互通。复核时以 `server/app/*_static/` 源码为准。
- `website/account/*`、`website/admin/*` 共 22 个 590–657B 页面是**有意的 noindex 跳转 stub**（`window.location.replace('/account/')`、`/admin/?view=overview`），不是死内容，不要当缺陷删。
- `website/works/` 三个 html：`greenhouse.html` 9.4KB、`mist-island.html` 12.2KB、`quartz.html` 13.7KB（非摘要里的 1 字节占位；以实测为准）。

### 4.3 超脑扩展 / 指挥台接通状态
- 超脑指挥台 `website/admin/guardian.html`（43KB）：无真实数据源的卡片标“未接通”，kill-switch / token / 模型配置 / 探测 / 灰度按钮 disabled。本地代码实况（2026-12-11 只读复核 `server/app/main.py` + `guardian/router.py`）：guardian 路由器已在 `main.py` 挂载（前缀 `/api/v1/admin/guardian`，owner-only，9 个只读 GET，无写/执行端点）；`/agents` 名册定义、`/model-config` 注册表快照为真实本地定义，晨报/审批/待决/抖音/舆情/审计尾部等动态数据源仍“未接通”（数量字段用 null 不冒充 0）。执行闭环仍阻塞于模型凭证、运行链与服务器部署；**生产部署态本轮未登录复核**，不等于本地已上线。
- 两个扩展（manifest 实测）：超脑 0.2.2（storage/alarms/notifications/sidePanel，仅注入 `/admin/*`）；助手 0.1.0（storage/sidePanel，全站注入）。源码 `extension/`（WXT 0.21 + TS）。**未上架、未部署到官网、无公开下载入口**；本地 `main.py` 已挂载多组 `/api/superbrain/*` 路由（version/models/alerts/agent/user/evidence/defense）并带 `tests/test_superbrain_*`，但**生产对接态本轮未在服务器侧复核**，界面按“未接通”容错。
- 文档滞后：`extension/DISTRIBUTION.md` 仍写当前版本 0.1.0，与超脑 manifest 0.2.2 不一致；版本真源以 `package.json`/`wxt.config.ts` 为准。
- 图标已核对：扩展 128 图标哈希与 `brand/app/app-icon-128.png` 一致，**不是脚手架默认占位图**（更正旧记录）。

## 5. App（mobile/android）缺口

> 盘点：`mobile/android/src/main/java` 69 个 Kotlin/Java 文件（handoff/ocr/reminders 子包）；APK release 12-11 64.1MB、debug 12-10 70.9MB、acceptance 12-11 195KB、12-07 快照 64.1MB。

- **提醒仅本机**：手机 RPC 客户端无 schedule 方法，设备令牌不能驱动 `/ws`；本地 AlarmManager 实现保留，UI 应明确“仅本机，未同步 core”，不得误报已同步。
- **FinanceGuard 阻断语义待修正**：仅当用户要把内容经微信/短信/分享/拨号外发且命中红包/转账/付款码时才阻断；普通发给 AI 助手的聊天消息不应被套阻断卡片。旧实现存在对 Plain 文本全局阻断的倾向，需按“外发 Intent + 资金命中”双条件收敛，并补测试。
- 未闭环（旧归档口径，本轮未复核）：权限矩阵 / SAF 持久授权 / 应用枚举 / 连接器 OAuth / MCP 目录与工具授权；桌面端 localhost 接收端 + 一次性配对码未开发；iOS 源码位置待 Noah 指认；仓库内无 Gradle 出包问题之外的 iOS/Xcode 工程。
- 真机安装、运行、配对、`adb reverse`、局域网配对均未在有 Android 设备时执行过（黑盒测试报告标记为未执行，不是已观察到的产品失败）。

## 6. 阻塞于 Noah 的决策 / 凭据（不臆测、不代填）

- 上游模型真实渠道与 Key；免费顾问模型主选 GLM-4-Flash，Kimi K2 自部署基本走不通。
- 微信支付 6 项商户值、回调校验；邮箱 SMTP 与双表分裂（管理台读 `email_messages`，验证流写 `mt_email_deliveries`）待服务端核实。
- relay provider key / 预算 / 白名单定价 / 合规；开源范围与源码是否入库；UE5 经济与素材授权；4 处用量口径（3 万亿 token、2000 版本等）；5 个私钥是否轮换。
- 签名证书方案；GitHub 仓库数定义（69 vs 5）；kb-wiki 是否只在服务器；`postgres_verify.py` 删除意图；`ApiError` 是否转 HTTPException；PayPal 注册；Twilio 账号与 $25 推广码（2027-01-22 12:00 PT 前申请，提交截止 2027-01-26）。
- D27 BuildTools/实例注册（cl 14.44 已装，缺实例数据）；Logo 方向（正面光谱雏菊 vs 俯视光圈）是否采纳并转矢量母版，尚未拍板。

## 7. 下一步优先级建议（senior 排序）

1. **先补真实数据闭环，再谈视觉重构**：超脑指挥台/扩展/账户中心所有“未接通”卡片，先接真实只读接口；接不通就保持禁用与诚实文案，不补假状态。
2. **四端信息架构与令牌对齐**：核对 webui 主题令牌单一真源，清理控制台硬编码色值与字号阶梯；动效底座先做小范围原型（Motion + 一个定型组件），确认栈后再全站推。
3. **桌面执行闭环接线**：按 §3.1 顺序，先补 HTTP 溢出自动恢复（有现成分类与补救计划，缺口最小、价值直接），再混合检索 shadow、经验库证据权重、动态超时。
4. **App 语义与配对**：修正 FinanceGuard 外发阻断语义并补测试；提醒“仅本机”文案；补真机/配对用例，再谈出包。
5. **官网门禁收口**：处置 §2.2 四类红项（硬编码基线登记/回收、价格门禁竞赛金额白名单、详情页纳入跟踪、field-notes 行数对账）。
6. 以上每步完成前跑对应门禁子集并留新鲜证据；全量 `--clean --all` 与 `--release` 须在具备工具链与干净环境时执行，不在缺依赖时记绿。

## 8. 本轮未复核 / 边界

- 服务器（OrcaTerm / 生产库 / 部署态）未登录，服务端改动与线上页面以服务器实测为准。
- 旧归档中：邮箱注册验证/忘记密码/MCP 未验证账户/桌面安装启动/APP 配对/adb reverse/局域网配对等用例当时因无测试邮箱、无设备、Windows 离线未执行；不记为已观察失败。
- 股票预测模型、LumiMax 融合、DSH 全量归档、Code Wiki 生成等导出文档只取了结论与缺口段，未逐行复读；如需进入施工，先回 VM 抽取产物 `audit-extract/` 定位对应段落。
- 本登记不构成“全量门禁通过”声明；完成判定以 `verify.sh --clean --all` 新鲜全绿为准。
