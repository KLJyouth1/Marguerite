# Marguerite 三天归档 DIGEST（2026-12-07 至 2026-12-09）

> **归档范围**：2026-12-07 00:00 至 2026-12-09 24:00（北京时间，CST）的主聊天与记忆整理，聚焦 Marguerite 项目。
> **编写时间**：2026-12-09 14:41 CST；事实核实时间以各条目后标注为准。
> **来源与口径**：事实来自 `~/MEMORY.md`、三日记忆文件、网站审计报告、赚钱清单、Twilio 比赛材料与移植方案（见文末来源清单）。官网或官方页面未写明的信息一律写「未核实」，不编造。文件清单以 `find ~/workspace -type f -newermt "2026-12-07" ! -newermt "2026-12-10"` 的 mtime 清点为准（排除 `.venv`、`__pycache__`、`.git`、`node_modules`）；mtime 只能证明文件在该窗口被写入/触碰，不能证明内容是新写的，批量复制、推送暂存等操作也会刷新 mtime，见第 2 节开头的清点说明。
> **保密**：本文不含任何真实密钥、token、密码；涉及凭据处只写「已生成/已保存/值不记录」。

---

## 1. 三天对话要点

### 1.1 决策

| 日期 | 决策 | 来源与核实时间 |
|---|---|---|
| 2026-12-07 | 学校口径初定为台湾国立澎湖科技大学，Google 学生优惠按台湾 AI Plus（免费一年，之后 NT$165/月）推进；SheerID 申述已发（工单 8605490）。**该口径已于 12-08 被 Noah 本人纠正作废，见下条。** | [~/memory/2026-12-07.md](sandbox://workspace/memory/2026-12-07.md)（2026-12-07 记录）；纠正见 [~/memory/2026-12-08.md](sandbox://workspace/memory/2026-12-08.md) |
| 2026-12-07 | 赚钱分工：Noah 本人接简体中文 AI 训练任务，Fiverr / Gumroad / Devpost 由 Muse 自动化做，身份、收款、法律责任算 Noah 的。**Outlier 一半已于 12-08 被纠正为不通，见 1.3。** | [~/MEMORY.md](sandbox://workspace/MEMORY.md)（2026-12-07 定，2026-12-08 纠正） |
| 2026-12-07 | GitHub App 名称初定 `Marguerite`，后因已被 GitHub 用户 `@marguerite` 占用而不可用；待 Noah 选新名。 | [~/memory/2026-12-07.md](sandbox://workspace/memory/2026-12-07.md)（2026-12-07 核实） |
| 2026-12-08 | **学校纠正（最重要）**：Noah 本人纠正，实际就读桂林信息科技学院（广西桂林，民办普通本科，原桂林电子科技大学信息科技学院，官网 guit.edu.cn），不是国立澎湖科技大学。此前基于澎湖的学校邮箱格式、取号页面、台湾版 Google 申述与重试计划全部作废；Google 学生免费（大陆不在地区名单、Gemini 大陆不可用）、SheerID 台湾口径申述、Outlier 本人接单、Kiro 学生档四条路全部不通。 | [~/memory/2026-12-08.md](sandbox://workspace/memory/2026-12-08.md)（2026-12-08 Noah 本人纠正）；[~/MEMORY.md](sandbox://workspace/MEMORY.md) |
| 2026-12-08 | GitHub App 名称定为 **Marguerite Agent**（slug `marguerite-agent`，App ID `6098140`），Logo 用 Noah 提供的 1024×1024 菊花图。 | [~/memory/2026-12-08.md](sandbox://workspace/memory/2026-12-08.md)（2026-12-08） |
| 2026-12-08 | 委托 Muse 全流程体验 Marguerite 官网（注册、登录、管理后台全部页面与按钮），给出设计、改进与开发建议并附 GitHub 参考项目，随后写提示词交给执行 agent 并监控执行与授权。 | [~/memory/2026-12-08.md](sandbox://workspace/memory/2026-12-08.md)（2026-12-08 22:26–22:42 审计实测） |
| 2026-12-08 | 授权 Muse 经腾讯云 OrcaTerm SSH 连香港 CN2 服务器，排查并修复更深层问题。 | [~/memory/2026-12-08.md](sandbox://workspace/memory/2026-12-08.md)（2026-12-08） |
| 2026-12-08 22:59 | 超脑 §8 八问定稿：扩展自托管 zip（不上 Web Store）；告警走邮件；自动封禁阈值按行业标准由 Muse 定；CrowdSec 社区共享关；扩展所有管理员可从后台获取，普通用户版另写计划放仓库根目录；后台留专属自定义模型接口（多模型自由切换）+ 顾问模式（主力高性价比模型 + 高级高价顾问模型辅助决策）；证据热数据 180 天，冷归档先放服务器本地并提前开发对象存储接口；WAF 节奏由 Muse 定（影子 14 天，误报率 <0.1% 且关键端点零误报且请求 ≥1 万次才切 enforce，须 Noah 审批）。 | [~/memory/2026-12-08.md](sandbox://workspace/memory/2026-12-08.md)（2026-12-08 22:59 Noah 回答）；[~/workspace/marguerite-superbrain/design.md](sandbox://workspace/marguerite-superbrain/design.md) |
| 2026-12-08 23:01 | ICP 备案号、页脚联系方式、代码签名安排改为后台可视化填写表单，Noah 以后自己填；表单出厂全空，未填不显示假值；填证书信息不等于安装包已签名。 | [~/memory/2026-12-08.md](sandbox://workspace/memory/2026-12-08.md)（2026-12-08 23:01） |
| 2026-12-08 23:05 | 所有改动合并成一次推送、一张审批卡，Noah 点后 Muse 到 OrcaTerm 在服务器上 git 同步部署。 | [~/memory/2026-12-08.md](sandbox://workspace/memory/2026-12-08.md)（2026-12-08 23:05） |
| 2026-12-08 23:20 | 出口 IP 留着以后 Noah 自己定，先不启用，防御白名单开关由他自己开；模型月度调用上限默认 0（无上限）；用户版扩展的分发方式与桌面端回传通道由 Muse 写方案放到服务器根目录，他让本地智能体读取并施工。 | [~/memory/2026-12-08.md](sandbox://workspace/memory/2026-12-08.md)（2026-12-08 23:20） |
| 2026-12-08 23:32–23:42 | GitHub App 权限与仓库范围提到最高：仓库 43 项中 39 读写、2 只读、1 管理，Metadata 只读，Single file 未授权；账户 20 项中 15 读写；安装范围全部仓库；新权限已接受，webhook 验签通过。 | [~/MEMORY.md](sandbox://workspace/MEMORY.md)（2026-12-08 23:42 核验） |
| 2026-12-08 23:48 | Single file 路径不预设，由桌面端/手机端智能体在任务需要时自行决定。 | [~/MEMORY.md](sandbox://workspace/MEMORY.md)（2026-12-08 23:48） |
| 2026-12-09 01:32 | 按移植方案开始移植：先第 1 阶段（28 个新增文件 + main.py 接入超脑/三表单路由），第 2 阶段与网站文件待第 1 阶段汇报后再定。 | [~/memory/2026-12-09.md](sandbox://workspace/memory/2026-12-09.md)（2026-12-09 01:32） |
| 2026-12-09 08:33 | 直接进移植第 2 阶段（16 个 diverged 文件逐段合），11 个失败测试暂缓逐个诊断。 | [~/memory/2026-12-09.md](sandbox://workspace/memory/2026-12-09.md)（2026-12-09 08:33） |
| 2026-12-09 09:56 | 先修剩下的 4 个 advisor 测试（只改测试文件，不动产品代码，不转 ApiError 为 HTTPException）。 | [~/memory/2026-12-09.md](sandbox://workspace/memory/2026-12-09.md)（2026-12-09 09:56–10:06） |
| 2026-12-09 10:09 | 部署网站文件（第 3 阶段）：17 个文件部署到 `/var/www/marguerite`，先备份再逐文件三方比对，不硬覆盖。 | [~/memory/2026-12-09.md](sandbox://workspace/memory/2026-12-09.md)（2026-12-09 10:09–10:18） |
| 2026-12-09 10:24 | 恢复独立管理页：admin 三页（finance、guardian、settings）不保留「已整合到账户中心」占位状态，恢复桥上的完整独立管理页。 | [~/memory/2026-12-09.md](sandbox://workspace/memory/2026-12-09.md)（2026-12-09 10:24） |
| 2026-12-09 10:46 | 把 admin 三页同步到后端 `app/admin_static/` 目录（不改 nginx）。 | [~/memory/2026-12-09.md](sandbox://workspace/memory/2026-12-09.md)（2026-12-09 10:46） |
| 2026-12-09 11:37 | 也同步其余管理页（10 页）到后端 `app/admin_static/`。 | [~/memory/2026-12-09.md](sandbox://workspace/memory/2026-12-09.md)（2026-12-09 11:37–11:48） |
| 2026-12-09 11:38–11:40 | 赚钱委托扩大：全自动找全世界范围有奖金的比赛、用他身份去打；地区要求只标注、不直接排除，由他自己判断；范围再扩大到所有能赚钱的路子（不止比赛）。边界：报名、条款签署、领奖收款、开户、身份验证、绑收款、客户沟通及本人实时参与环节必须由 Noah 逐个决定和办理，不能代签代考。 | [~/memory/2026-12-09.md](sandbox://workspace/memory/2026-12-09.md)（2026-12-09 11:38–11:40） |
| 2026-12-09 13:09 | **收款走 PayPal**：Fiverr / Upwork / Gumroad 等平台收款按 PayPal 路线准备；Kaggle、Devpost 奖金按平台实际提供的 PayPal / Payoneer 等选项处理。PayPal 不能解决 GitHub Sponsors / Polar（Sponsors 自 2023 年起已停用 PayPal、只走 Stripe 银行转账，Stripe 不支持中国大陆开户）。 | [~/memory/2026-12-09.md](sandbox://workspace/memory/2026-12-09.md)（2026-12-09 13:09） |
| 2026-12-09 13:13 | 先从 Twilio Voice AI Hackathon 开始准备。 | [~/memory/2026-12-09.md](sandbox://workspace/memory/2026-12-09.md)（2026-12-09 13:13） |
| 2026-12-09 13:36 | 授权 Muse 在材料齐备后直接提交 Twilio 作品并上传 YouTube 视频（视频先生成，YouTube 账号他后面再给）；真实通话片段仍须等 Twilio 线路上线后实际录制，不能用生成内容冒充。 | [~/memory/2026-12-09.md](sandbox://workspace/memory/2026-12-09.md)（2026-12-09 13:36） |

### 1.2 里程碑

**2026-12-07**

- SheerID 申述已发送（`kljyouthyouth@muse.ai` → `customerservice@sheerid.com`），工单 8605490，自动确认已收，待人工回复；3 次提交材料为学生证、在读证明、课表、成绩单（学校归属待 Noah 确认，见 1.3）。来源：[~/memory/2026-12-07.md](sandbox://workspace/memory/2026-12-07.md)。
- 免费最新大模型调研完成（16 个免费渠道：8 中国 + 8 美国；首推 DeepSeek 官网、Gemini API 免费档、阿里云百炼），报告见 [~/workspace/research_notes/free-latest-ai-models-20261207-1022/report.md](sandbox://workspace/research_notes/free-latest-ai-models-20261207-1022/report.md)；静态指南页构建中。来源：[~/memory/2026-12-07.md](sandbox://workspace/memory/2026-12-07.md)。
- Fiverr 首个 Gig 草稿写好（AI 桌面小工具与自动化脚本定制，Basic $15、3 天交付），见 [~/workspace/earn-usd/fiverr-gig-draft.md](sandbox://workspace/earn-usd/fiverr-gig-draft.md)；首个 Gumroad 产品 Lumen 完成（独立开发者 AI 小工具落地页模板，定价建议 $24、实得约 $20，交付 ZIP 已打好）。来源：[~/MEMORY.md](sandbox://workspace/MEMORY.md)（2026-12-07）。
- GitHub App 创建受阻：名称 `Marguerite` 已被占用；账户权限无 `User` 只读项，决定全部 Account permissions 保持 No access，用户信息读取改由设备流 OAuth scope `read:user` 承担。来源：[~/memory/2026-12-07.md](sandbox://workspace/memory/2026-12-07.md)。

**2026-12-08**

- Marguerite Agent App 创建成功（slug `marguerite-agent`、App ID `6098140`），Logo 已上传；管理台地址确认为 `https://marguerite.gxggm.com/admin/?view=github`。来源：[~/memory/2026-12-08.md](sandbox://workspace/memory/2026-12-08.md)。
- GitHub 保存 500 根因定位并修复：部署服务器缺 `GW_SECRET_KEY`，保存接口 `seal()` 抛 500；已补进服务器 `.env` 与 systemd EnvironmentFile 并重启，健康接口 200、密封往返通过、重启后 500 归零；Noah 23:07 点保存成功，23:23 核验 `configured=true`、三项凭据齐全；23:25 installation 事件重发成功（原始投递曾因 webhook secret 未配置返回 401，重发返回 200），管理台显示 KLJyouth1 安装 active、事件验签通过。诊断报告见 [~/workspace/github-app-save-diagnosis-2026-12-08.md](sandbox://workspace/github-app-save-diagnosis-2026-12-08.md)。来源：[~/memory/2026-12-08.md](sandbox://workspace/memory/2026-12-08.md)（2026-12-08 22:32–23:25）。
- 服务器实情纠正：应用目录 `/opt/marguerite-server`（无 `server/` 子目录），systemd 单元 `marguerite-site.service`（端口 18800），数据库 MySQL 而非 SQLite；部署代码即提交 `01328b2`（后纠正服务器 main 实际已走到 `830d0b8`）。来源：[~/memory/2026-12-08.md](sandbox://workspace/memory/2026-12-08.md)；[~/memory/2026-12-09.md](sandbox://workspace/memory/2026-12-09.md)（2026-12-09 01:14）。
- 官网全流程审计完成（22:26–22:42）：17 个前台页面 + 管理后台全部 32 个分区，测试账号 `audit-test-20261208@example.com` 注册成功；P0 四项：唯一已上架模型 Marguerite M Lite 无上游渠道、密钥库未启用；邮箱验证链路疑似失效（发送记录 0 条、模板变量校验失败）；微信支付未接通（AppID 疑似串值）；GitHub 集成未配置（当时保存失败）。报告见 [~/workspace/marguerite-website-audit/audit-report-2026-12-08.md](sandbox://workspace/marguerite-website-audit/audit-report-2026-12-08.md)。来源：[~/memory/2026-12-08.md](sandbox://workspace/memory/2026-12-08.md)。
- 官网改进第一轮：P0-1 密钥库与 P0-3 微信支付仓库侧修通（未验证）；P0-4 GitHub 保存部分完成（deploy.sh 与 baota-setup.sh 各加一行自动生成 `GW_SECRET_KEY`）；其余 4 路（邮箱、数据口径/仪表盘、前端外壳、管理后台）被 GitHub API 429 限流挡住、零产出。来源：[~/memory/2026-12-08.md](sandbox://workspace/memory/2026-12-08.md)（2026-12-08 22:44–22:55）。
- 三表单完成暂存：ICP 备案号、页脚联系方式、代码签名安排三张后台表单（后端 `server/app/site_info.py` + 管理台 `admin.js`「内容与站点」区 + 前台页脚只显示已填内容），后端桩测试 26/26。来源：[~/memory/2026-12-08.md](sandbox://workspace/memory/2026-12-08.md)（2026-12-08 23:01–23:10）。
- 超脑 Phase 1+2 实施完成：7 路、64 个仓库文件暂存于超脑 staging 目录，零推送；扩展 zip 已出包并复核 SHA-256（图标仍为 WXT 模板默认图）；封禁阈值与 WAF 影子标准已定稿（见 1.1）；普通用户版计划已写好。来源：[~/memory/2026-12-08.md](sandbox://workspace/memory/2026-12-08.md)（2026-12-08 23:13）。
- 官网改进第二轮 4 路全部做完：邮箱 465 改走加密连接、投递留痕、找回口令 bug 修复（自测 35/35）；首页「约 3 万亿 token」改为「约 400 亿 token（估算）」，删无来源「5 个大仓库 / 约 2000 个版本」；登录闪烁、导航悬停关闭、开屏跳过延迟已修；管理后台示例占位值清理、空状态统一。23 个文件暂存、零推送。来源：[~/memory/2026-12-08.md](sandbox://workspace/memory/2026-12-08.md)（2026-12-08 23:13 后）。
- 用户版扩展方案已放服务器根目录：2026-12-08 23:26 放到 `/opt/marguerite-server/EXTENSION-USER-SOLUTION.md`（哈希校验通过）；分发主渠道 Chrome Web Store、官网自托管 zip 备用；回传主通道本地回环（localhost 接收端 + 一次性配对码），局域网配对码补充，导出文件临时降级，经官网中转 v1 不做。来源：[~/memory/2026-12-08.md](sandbox://workspace/memory/2026-12-08.md)。
- Grok / Cursor / Kiro 学生免费核查：Grok 无学生计划；Cursor 学生免费一年 Pro 已于 2026-06-25 停止新注册；Kiro 名单无大陆学校。**三者均在学校纠正后失去意义，仅作记录。**来源：[~/memory/2026-12-08.md](sandbox://workspace/memory/2026-12-08.md)。

**2026-12-09**

- 合并推送落地上桥：2026-12-09 00:02，提交 `63f94810`（父提交 `55c28b78`），实推 89 文件（网站改进 36 + 超脑 27 + 扩展源码 29 + 用户计划 2 候选 94 文件，5 张扩展图标 PNG 因推送工具不读二进制文件而排除）；`main.py`、`extended.py` 逐字节核对通过。来源：[~/memory/2026-12-09.md](sandbox://workspace/memory/2026-12-09.md)（2026-12-09 00:05）。
- 服务器合并评估完成，结论不要直接合并：服务器 `main` 与 `origin/muse-bridge`（`63f94810`）无共同祖先，差异 13,549 文件；桥是单体仓库（服务端在 `server/app/`），服务器是独立仓库（`app/` 在顶层）；直接合并会并存两份服务端代码并引入 13,000+ 无关文件；改走选择性移植。来源：[~/memory/2026-12-09.md](sandbox://workspace/memory/2026-12-09.md)（2026-12-09 01:14）；[~/workspace/marguerite-port-plan-2026-12-09/PORT-PLAN.md](sandbox://workspace/marguerite-port-plan-2026-12-09/PORT-PLAN.md)（2026-12-09 01:29）。
- 服务器远程已配置并拉取成功：00:32 配 `origin`；01:10 Noah 用 token 拉取成功（28,822 对象、约 797 MiB），`origin/muse-bridge` 核对为 `63f94810`；GitHub 上无 `main` 分支（404），只有 `master`（头 `75450aa5`，2026-11-02）与 `muse-bridge` 等。来源：[~/memory/2026-12-09.md](sandbox://workspace/memory/2026-12-09.md)（2026-12-09 01:14）。
- 移植方案完成：89 文件对照——新增 28、两边都有 16、其他 45；网站文件部署到 `/var/www/marguerite`（nginx root），不进仓库。来源：[~/workspace/marguerite-port-plan-2026-12-09/PORT-PLAN.md](sandbox://workspace/marguerite-port-plan-2026-12-09/PORT-PLAN.md)（2026-12-09 01:29）。
- 移植第 1 阶段完成并验证通过（02:27）：28 个新文件已复制到服务器，`tracing.py` 导入已修复，`main.py` 纯加法接线（+68/-0，969→1037 行），重启后健康接口 200，超脑路由已挂载（401 需鉴权），`/api/site-info` 200；超脑桩测试 95 通过、11 失败（defense 7、models_advisor 4）。来源：[~/memory/2026-12-09.md](sandbox://workspace/memory/2026-12-09.md)（2026-12-09 06:48）。
- GitHub 学生包前提纠正（06:48）：不用等学校邮箱，可用带日期的学生证、在读证明、成绩单或学校门户截图申请，个人 Gmail 也能申，验证由 GitHub 自己做、不走 SheerID。来源：[~/memory/2026-12-09.md](sandbox://workspace/memory/2026-12-09.md)（2026-12-09 06:48）。
- 移植第 2 阶段完成并重启验证通过（09:21）：16 个 diverged 后端文件逐段合并（`patch --fuzz=0`，冲突段跳过并归档 `.rej`）；全量编译与导入冒烟通过（路由数 77），健康接口 200，日志无 ERROR/traceback，`/api/superbrain/health` 401（已挂载）、`/api/site-info` 200；`main.py` 重复本地导入导致的 UnboundLocalError 已修（1109 行）。来源：[~/memory/2026-12-09.md](sandbox://workspace/memory/2026-12-09.md)（2026-12-09 10:09）；诊断见 [~/workspace/marguerite-port-plan-2026-12-09/PHASE2-TEST-DIAGNOSIS.md](sandbox://workspace/marguerite-port-plan-2026-12-09/PHASE2-TEST-DIAGNOSIS.md)。
- 11 个失败测试全部清零（10:06）：仅改测试文件 `app/superbrain/tests/test_models_advisor.py`（两处各加一行 dependency_overrides，把 require_admin 换成测试替身身份），未动产品代码；advisor 20/20、全量 106/106 通过；测试文件保持未提交修改状态；桥接副本走 stub 路径 20/20，暂不同步此修复。来源：[~/memory/2026-12-09.md](sandbox://workspace/memory/2026-12-09.md)（2026-12-09 10:09）。
- 网站文件部署第 3 阶段完成（10:18）：先完整备份 `/var/www/marguerite` 到 `/tmp/backup-www-20261209`（1.2G）；4 个与桥基底完全一致的文件已部署（`main.js`、`account.js`、`site-auth.js`、`assets/ecosystem/ecosystem.js`，MD5 与 nginx 实际提供的一致，浏览器实测正常）；其余 13 个未覆盖——线上版本比桥上的新，须逐文件合并不硬覆盖（其中 pro.html 线上独有内容 512 行、index.html 线上有 2026-12-07 更新的文案与 notion.css 引用，桥版给改掉了）。浏览器实测首页、开场视频与跳过、宣传视频轮播、登录页、docs/ecosystem/pro 页面、页脚雏菊效果均正常；导航大菜单第一次点不开、要点第二次才展开，疑似线上 nav.js 的问题，尚未修复。来源：[~/memory/2026-12-09.md](sandbox://workspace/memory/2026-12-09.md)（2026-12-09 10:09–11:34）。
- admin 三页恢复与同步完成：磁盘上恢复 finance（17724 字节）、guardian（41535 字节）、settings（11408 字节）三页并逐字节校验；11:36 同步到后端 `app/admin_static/`（MD5 与桥版一致）；11:48 其余 10 个管理页同步完成（analytics、announcements、audit、flags、orders、review-appeals、review-demos、review-skills、user-detail、users），但 10 页全是内容相同的 590 字节跳转页（打开即跳 `/account/`），不是真正的功能页，桥上也没有它们的真实版本；至此 `admin_static/` 有 13 个未跟踪 HTML 文件。线上验证仍须 Noah 用已登录会话打开三页确认（未登录访问任何 `/admin/*` 都返回后端 JSON 404，属管理面守卫预期行为）。来源：[~/memory/2026-12-09.md](sandbox://workspace/memory/2026-12-09.md)（2026-12-09 11:34–13:23）。
- 三表单入口位置纠正：三表单不在网站 `settings.html` 里（grep 0 命中），在后端管理台 `admin.js` 的「内容与站点」区（siteinfo 视图），第 2 阶段已合入服务器；之前「恢复独立管理页则三表单入口回来」的说法是错的。来源：[~/memory/2026-12-09.md](sandbox://workspace/memory/2026-12-09.md)（2026-12-09 11:34）。
- 比赛清单完成（11:43）：15 个主候选，首选 Twilio Voice AI Hackathon（$30,000，截止 2027-01-26 北京时间）；另有 Kaggle Name That LLM（$50,000，2027-01-14）、Agent Harness（$400,000，2027-01-06，极难）、Codegeist（$120,000+，2026-12-23，很紧）、全国大学生软件创新大赛（一等奖 ¥14,000，报名截止 2027-01-15）；Imagine Cup 冠军 $250,000 须公司主体（他有公司，须确认注册时间在 2024-11-02 之后）；蓝桥杯报名截止 2026-12-18 但只有证书无现金。见 [~/workspace/earn-usd/competitions-2026-12-09.md](sandbox://workspace/earn-usd/competitions-2026-12-09.md)。来源：[~/memory/2026-12-09.md](sandbox://workspace/memory/2026-12-09.md)（2026-12-09 11:44）。
- 赚钱路子清单完成（11:44）：20 条；先做三件——本周发布 Fiverr + Gumroad Lumen、本周投 MLH Fellowship 2027 春季班并注册 DataAnnotation / TELUS / Appen、1 月起准备 GSoC 2027（约 $1,500–$3,000）与 LFX（$3,000–$6,600）；现实预期第一笔美元 3–6 周后，没有这周就能拿到钱的路子。见 [~/workspace/earn-usd/earn-opportunities-2026-12-09.md](sandbox://workspace/earn-usd/earn-opportunities-2026-12-09.md)。来源：[~/memory/2026-12-09.md](sandbox://workspace/memory/2026-12-09.md)（2026-12-09 11:44）。
- Fiverr 与 Lumen 发布前台湾口径错误已改掉（11:44）：`fiverr-gig-draft.md` 录屏稿 "a developer from Taiwan" 改为桂林在读学生口径，PayPal 玉山提款说法已修正；`gumroad-product-01/listing-draft.md` 中 "Taiwan payout works" 改为大陆 PayPal 收款核对项；grep 复查无 Taiwan/台湾/玉山残留。大陆 PayPal 提现手续费以 PayPal 中国官网为准。来源：[~/memory/2026-12-09.md](sandbox://workspace/memory/2026-12-09.md)（2026-12-09 11:44）。
- Twilio 比赛准备完成（13:23）：规则逐项核实、项目方案定稿、骨架就绪，未注册账号、未花钱、未提交。项目定为 **Mallow Hotline**，主攻 Track 2：电话接通后由 Mallow 作为语音 NPC 接听，可聊天、记住本通电话内说过的事、讲故事、玩解谜小游戏、抽雏菊签；演示须在开头 10–15 秒展示真实通话。骨架 FastAPI + Twilio Conversation Relay + 可插拔 LLM（默认 DeepSeek），离线/本地验证测试 20/20 通过，代码中无真实密钥。关键纠正：Twilio 试用账号不能使用 Conversation Relay 或 Agent Connect，必须升级为付费账号；试用账号注册后 30 天过期。$25 推广码须通过 Google 表单申请，实际应在 2026-12-20 前申请（2026-12-23 至 2027-01-04 停发、处理需 3 个工作日），硬截止 2027-01-22 12:00 PT；提交截止 2027-01-26 09:00 北京时间；评审期 2027-02-04 至 02-16 电话与服务器须保持在线；获奖公布 2027-02-19；非美国居民领奖可能须填写 W-8BEN。材料见 [~/workspace/earn-usd/twilio-hackathon/RULES-VERIFIED.md](sandbox://workspace/earn-usd/twilio-hackathon/RULES-VERIFIED.md)（核实时间 2026-12-09 13:15 CST）、[~/workspace/earn-usd/twilio-hackathon/PLAN.md](sandbox://workspace/earn-usd/twilio-hackathon/PLAN.md)、[~/workspace/earn-usd/twilio-hackathon/SUBMISSION-CHECKLIST.md](sandbox://workspace/earn-usd/twilio-hackathon/SUBMISSION-CHECKLIST.md)。来源：[~/memory/2026-12-09.md](sandbox://workspace/memory/2026-12-09.md)（2026-12-09 13:24）。
- Noah 已在 Devpost 上加入 Twilio Voice AI Hackathon（13:27 CST）；Devpost 提交表单已核实：共 5 步，已有一份空白草稿（Untitled，1/5 步）；商业计划书 PDF 必填（≤35MB）、架构图必填；演示视频须为公开 YouTube 视频（评审只看前 3 分钟）；表单无单独仓库地址栏，GitHub 链接填在 Try it out 链接栏；项目名 ≤60 字符、电梯演讲 ≤200 字符、技术标签最多 25 个；最后一步须勾选已成年、同意比赛规则、同意 Devpost 条款、同意 MLH 行为准则 4 项，截止前可编辑重提交。来源：[~/memory/2026-12-09.md](sandbox://workspace/memory/2026-12-09.md)（2026-12-09 13:24 后更新）。
- Twilio 提交材料 5 份已准备好：商业计划书 7 页、2.53MB（市场数字有来源，财务部分明确标为提议定价加示意测算、目前零用户零收入）；架构图 1800×1200（3:2）；缩略图 1500×1000（3:2）；英文文案项目名 50/60 字符、电梯演讲 197/200 字符、技术标签 15/25 个；另有 5 个占位符待填真实值：Twilio 号码、GitHub 仓库链接、YouTube 视频链接、Noah 的姓名和邮箱。见 [~/workspace/earn-usd/twilio-hackathon/submission/submission-texts.md](sandbox://workspace/earn-usd/twilio-hackathon/submission/submission-texts.md)。来源：[~/memory/2026-12-09.md](sandbox://workspace/memory/2026-12-09.md)。
- Twilio 演示视频草稿完成（13:47）：[~/workspace/earn-usd/twilio-hackathon/video/draft-video.mp4](sandbox://workspace/earn-usd/twilio-hackathon/video/draft-video.mp4)，2:16、1920×1080、17.2MB，音轨实测非静音；A 段 0:00–0:15 为占位卡（未伪造通话）、B 段 Daisy Detective 解谜（Mallow 台词逐字取自真实代码，对话卡标明「剧本重演、非真实通话」）、C 段雏菊签 + 道别 + 真实架构图，结尾卡留 Twilio 号码与 GitHub 仓库占位符；视频生成额度已用 5/6，片段直接复用勿重生成。脚本与重建说明见 [~/workspace/earn-usd/twilio-hackathon/video/demo-script.md](sandbox://workspace/earn-usd/twilio-hackathon/video/demo-script.md) 与 [~/workspace/earn-usd/twilio-hackathon/video/README.md](sandbox://workspace/earn-usd/twilio-hackathon/video/README.md)。来源：[~/memory/2026-12-09.md](sandbox://workspace/memory/2026-12-09.md)（2026-12-09 14:03）。
- YouTube 草稿上传已启动（13:36 后）：Noah 共享 YouTube 页面并说「你可以发布视频在这」；已派发浏览器任务上传草稿视频，要求设为「不公开列出」（unlisted）而非公开（草稿仍含真实通话占位卡及号码/仓库链接占位符）。**截至本归档编写时（2026-12-09 14:41）尚无上传完成回报或视频链接，不得记为已发布——未核实。**最终版须在补入真实通话、填好占位符后公开上传，并以公开链接提交 Devpost。来源：[~/memory/2026-12-09.md](sandbox://workspace/memory/2026-12-09.md)（2026-12-09 14:03）。
- **Mallow 状态视频集完成（2026-12-09 14:40，已完成，不是进行中）**：[~/workspace/earn-usd/twilio-hackathon/mallow-states/](sandbox://workspace/earn-usd/twilio-hackathon/mallow-states/)，共 5.7MB，30 个 mp4（15 种状态 × M/W 两版），1080×1080、30fps、无音频、纯黑背景、无缝循环（首末帧差 0.04–0.84，无可见跳变）；程序化渲染（取仓库 `DollCompanion.vue` 几何与配方 + Playwright 逐帧截图约 3720 帧再编码，未用 AI 视频额度）；W 默认版（长睫毛、腮红、小雏菊发夹）、M 版（无睫毛、腮红减弱、琥珀小领结、平粗眉）；切换方案为双 video 叠放 + 循环边界切换 + 400ms 交叉淡化；设置键 `marguerite.mallow.gender`，默认 `w`；眨眼在每循环 40% 相位。有意偏差：celebrating hop 0.6s、proud bounce 0.9s（与 twinkle 同相）、打盹无 Zzz 文字、无围巾（封面围巾是 AI 装饰、规范源码里没有）。待办：薄荷耳机版、墨蓝领结版（换配件重跑 render.py 即可）、围巾版、四端性别切换开关 UI。详见 [~/workspace/earn-usd/twilio-hackathon/mallow-states/README.md](sandbox://workspace/earn-usd/twilio-hackathon/mallow-states/README.md)。来源：跟进补充（2026-12-09 14:40）+ 该 README。

### 1.3 待办（截至 2026-12-09 14:41 未完成）

**须 Noah 本人做的事**

- 确认此前交 SheerID 的四份文件（学生证、在读证明、课表、成绩单）是桂林信息科技学院还是澎湖的文件；若为澎湖文件不得拿去申桂林；是否向 SheerID 发更正（工单 8605490）待他确认后再定。来源：[~/memory/2026-12-08.md](sandbox://workspace/memory/2026-12-08.md)；截至 2026-12-09 06:48 尚未答复。
- 决定 Google 学生优惠目标是改用 Antigravity 免费个人档（不依赖学生优惠，仅 Gemini 4 Hydrogen、额度受限）还是直接取消；不要再试 wenqijiang315@gmail.com 手机验证、不要提交台湾版申述。原定时提醒 `google-verify-retry-2026-12-08` 已于 2026-12-08 22:30 跑完并移除，明天早上不会再发——此前「明天 6:30 提醒已更新」的说法已纠正作废。来源：[~/memory/2026-12-09.md](sandbox://workspace/memory/2026-12-09.md)（2026-12-09 07:48）。
- 提供微信支付 6 项商户值（商户号、wx 开头 AppID、APIv3 密钥、商户证书私钥文件 + 序列号、回调地址、平台证书可选），填完重启后端并做真实小额测试支付。来源：[~/memory/2026-12-08.md](sandbox://workspace/memory/2026-12-08.md)。
- 把 `01328b2`（服务器 GitHub 集成代码）推上桥；确认仓库数定义（69 vs 5）；确认 `kb-wiki` 是否只在服务器上有（桥上找不到）；确认代码签名证书是否采购/类型/保管；服务器未提交改动去留（`app/config.py`、`app/main.py` 已改，`app/security_console_api.py` 未跟踪）。来源：[~/memory/2026-12-08.md](sandbox://workspace/memory/2026-12-08.md)；[~/memory/2026-12-09.md](sandbox://workspace/memory/2026-12-09.md)。
- 用已登录管理员会话打开 `/admin/finance.html`、`/admin/guardian.html`、`/admin/settings.html` 三页确认线上 200；确认其余 10 个 diverged 网站文件（index.html、styles.css、account.html、login.html、docs.html、ecosystem.html、pro.html、nav.js、nav.css、ecosystem.css）逐文件合并或保留 live 版。来源：[~/memory/2026-12-09.md](sandbox://workspace/memory/2026-12-09.md)（2026-12-09 11:34–13:23）。
- 确认 `multitenant/postgres_verify.py`（133 行）在服务器本地已删除是否是有意删除；若非有意，HEAD 里还有、能恢复。来源：[~/memory/2026-12-09.md](sandbox://workspace/memory/2026-12-09.md)（2026-12-09 08:51）。
- 决定是否把 `ApiError` 转为标准 HTTPException（advisor 测试已用替身鉴权绕过，产品代码未动；该改动涉及鉴权行为，须 Noah 定）。来源：[~/memory/2026-12-09.md](sandbox://workspace/memory/2026-12-09.md)（2026-12-09 08:51、10:09）。
- 注册 PayPal 中国个人账户（实名须与法定名 JiangWenQi 一致）、绑定国内银行卡提现；提现手续费以 PayPal 中国官网为准，留意每年 5 万美元结汇额度。截至 2026-12-09 13:24 尚未有证据表明账户已注册或绑定完成。来源：[~/memory/2026-12-09.md](sandbox://workspace/memory/2026-12-09.md)（2026-12-09 13:24）。
- Twilio 本人环节：注册 Twilio 账号、申请 $25 推广码（2026-12-20 前）、升级账号、购买美国号码并配置 webhook、公开 GitHub 仓库、填写英文提交说明及领奖信息；演示视频最终版须补入真实通话、填好 5 个占位符后公开上传。Devpost 加入比赛已完成（13:27）。来源：[~/workspace/earn-usd/twilio-hackathon/SUBMISSION-CHECKLIST.md](sandbox://workspace/earn-usd/twilio-hackathon/SUBMISSION-CHECKLIST.md)（清单内「未注册 Devpost」已过时，以 13:27 实际加入为准）；[~/memory/2026-12-09.md](sandbox://workspace/memory/2026-12-09.md)。
- 决定 GitHub 学生包是否去办（不用等学校邮箱，可用带日期的学生证/在读证明申请）；学校邮箱仍值得向信息中心或辅导员索取（Azure 学生版等其他权益需要）。来源：[~/memory/2026-12-09.md](sandbox://workspace/memory/2026-12-09.md)（2026-12-09 06:48）。
- 决定超脑用户版扩展 Q3、Q5–Q9（分发与回传 Q1/Q2/Q4 已定，见 1.1）；提供真实出口 IP（allowlist，默认空、未硬编码真实 IP）；扩展图标换雏菊 logo 后重新打包并重新登记哈希。来源：[~/memory/2026-12-08.md](sandbox://workspace/memory/2026-12-08.md)。
- 决定部署脚本三处在桥头不存在、以及 `GW_SECRET_KEY` 一行是否作为新文件入库。来源：[~/memory/2026-12-09.md](sandbox://workspace/memory/2026-12-09.md)（2026-12-09 00:05）。
- 赚钱线本人环节：注册 Fiverr 并绑定 PayPal、14 天内完成身份证验证、上传 3 张 Marguerite 截图 + 录 60 秒自我介绍视频、粘贴草稿发布；注册 Gumroad 并绑定收款、自己截三张预览图、粘贴上架文案、上传 ZIP 定价点发布；投 MLH Fellowship 2027 春季班并注册 DataAnnotation / TELUS / Appen。来源：[~/workspace/earn-usd/earn-opportunities-2026-12-09.md](sandbox://workspace/earn-usd/earn-opportunities-2026-12-09.md)；[~/MEMORY.md](sandbox://workspace/MEMORY.md)。

**须执行/验证的事（不依赖 Noah 本人）**

- 部署后验证未做：超脑探针/调度/Coraza/扩展联调、邮箱真实 SMTP 与端点、前端真机表现、三表单页脚显示、完整 `check-website-claims.py`、服务器自检实跑。来源：[~/memory/2026-12-09.md](sandbox://workspace/memory/2026-12-09.md)（2026-12-09 00:00 整理）。
- `superbrain_router` 重复挂载 2 次待清理（Phase 1 已存在、非第 2 阶段引入）。来源：[~/memory/2026-12-09.md](sandbox://workspace/memory/2026-12-09.md)（2026-12-09 10:09）。
- 导航大菜单第一次点不开、要点第二次才展开，疑似线上 nav.js 的问题，尚未修复。来源：[~/memory/2026-12-09.md](sandbox://workspace/memory/2026-12-09.md)（2026-12-09 10:09–11:34）。
- 扩展图标待换雏菊 logo：5 张扩展图标 PNG 因推送工具不读二进制文件而排除在 63f94810 之外，待换雏菊 logo 后补；超脑扩展 zip 图标仍是 WXT 模板默认图，换 logo 后须重新打包并重新登记哈希。来源：[~/memory/2026-12-09.md](sandbox://workspace/memory/2026-12-09.md)（2026-12-09 00:05）；[~/memory/2026-12-08.md](sandbox://workspace/memory/2026-12-08.md)。
- 演示视频杂音修复仍在进行中，**不要写成已完成**（音频 clean 目录已有初步清理产物，尚未确认完成）。来源：跟进补充（2026-12-09 14:41）。
- Mallow 状态视频待办：薄荷耳机版、墨蓝领结版、围巾版、四端性别切换开关 UI。来源：[~/workspace/earn-usd/twilio-hackathon/mallow-states/README.md](sandbox://workspace/earn-usd/twilio-hackathon/mallow-states/README.md)。
- 泄露的 GitHub token 仍待 Noah 本人在 github.com/settings/tokens 撤销并本机重新登录（2026-11-29 事件，三天内未处理，仍挂起）。来源：[~/MEMORY.md](sandbox://workspace/MEMORY.md)。
- Windows 本机验证与出包（桌面 0.2.25、工作台 1.1.0）仍待本机完成，安装包尚未产出；清单见 [~/workspace/marguerite-windows-checklist.md](sandbox://workspace/marguerite-windows-checklist.md)。来源：[~/MEMORY.md](sandbox://workspace/MEMORY.md)。

---

## 2. 文件清单（2026-12-07 至 2026-12-09 新增/改动）

**清点方法与口径**：`find ~/workspace -type f -newermt "2026-12-07" ! -newermt "2026-12-10"`，排除 `.venv`、`__pycache__`、`.git`、`node_modules`。原始命中 **30,370 个文件**，其中绝大多数是旧暂存/快照目录被批量操作刷新了 mtime，并非这三天的新工作：[~/workspace/marguerite-push-2026-11-30/](sandbox://workspace/marguerite-push-2026-11-30/)（9,340）、[~/workspace/.scratch/](sandbox://workspace/.scratch/)（6,271）、[~/workspace/marguerite-sprint-7h/](sandbox://workspace/marguerite-sprint-7h/)（4,048）、[~/workspace/.hatch-browser/](sandbox://workspace/.hatch-browser/)（3,431）、[~/workspace/d-06-07-08/](sandbox://workspace/d-06-07-08/)（2,958），五处合计 26,048 个；其余旧目录（`marguerite-audit-2026-11-30` 351、`next-billing-tests` 89 等）亦多为批量触碰。本节只列与这三天工作直接相关的文件；未列出的命中文件均为上述批量触碰的旧文件，无新增内容可述。**链接格式为 `sandbox://workspace/...`，一行一个文件，附一句话说明。**

### 2.1 归档、诊断与清单（工作区根目录）

- [~/workspace/github-app-save-diagnosis-2026-12-08.md](sandbox://workspace/github-app-save-diagnosis-2026-12-08.md) — GitHub 保存 500 诊断报告：根因为服务器缺 `GW_SECRET_KEY`，2026-12-08 完成。
- [~/workspace/marguerite-windows-checklist.md](sandbox://workspace/marguerite-windows-checklist.md) — Windows 本机验证与出包清单（typecheck、单测、架构守卫、官网验证、全量门禁约 65 分钟、出包核对），待本机完成。
- [~/workspace/marguerite-bridge-plan.md](sandbox://workspace/marguerite-bridge-plan.md) — 桥接计划文档（本窗口内被触碰）。
- [~/workspace/marguerite-push-paths](sandbox://workspace/marguerite-push-paths) — 推送路径清单（本窗口内被触碰）。
- [~/workspace/marguerite-push.muse-github-snapshot-sync.json](sandbox://workspace/marguerite-push.muse-github-snapshot-sync.json) — 推送同步记录 JSON（本窗口内被触碰）。
- [~/workspace/marguerite-website-push-paths](sandbox://workspace/marguerite-website-push-paths) — 网站推送路径清单（本窗口内被触碰）。
- [~/workspace/marguerite-website-push.muse-github-snapshot-sync.json](sandbox://workspace/marguerite-website-push.muse-github-snapshot-sync.json) — 网站推送同步记录 JSON（本窗口内被触碰）。
- [~/workspace/marguerite-mcp-push-paths](sandbox://workspace/marguerite-mcp-push-paths) — MCP 推送路径清单（本窗口内被触碰）。
- [~/workspace/marguerite-mcp-push.muse-github-snapshot-sync.json](sandbox://workspace/marguerite-mcp-push.muse-github-snapshot-sync.json) — MCP 推送同步记录 JSON（本窗口内被触碰）。
- [~/workspace/marguerite-modes-push-paths](sandbox://workspace/marguerite-modes-push-paths) — 模式推送路径清单（本窗口内被触碰）。
- [~/workspace/marguerite-modes-push.muse-github-snapshot-sync.json](sandbox://workspace/marguerite-modes-push.muse-github-snapshot-sync.json) — 模式推送同步记录 JSON（本窗口内被触碰）。

### 2.2 网站审计（2026-12-08）

- [~/workspace/marguerite-website-audit/audit-report-2026-12-08.md](sandbox://workspace/marguerite-website-audit/audit-report-2026-12-08.md) — 官网端到端审计报告：17 个前台页面 + 后台 32 个分区，P0 四项、P1 五项、P2 六项、P3 一项，审计时间 2026-12-08 22:26–22:40 CST。
- [~/workspace/marguerite-website-audit/github-references.md](sandbox://workspace/marguerite-website-audit/github-references.md) — 12 个 GitHub 参考项目（含灵感与许可注意，GPL/AGPL 只借设计不抄代码）。
- [~/workspace/marguerite-website-audit/improvement-plan-and-prompt.md](sandbox://workspace/marguerite-website-audit/improvement-plan-and-prompt.md) — 改进计划与执行提示词：修复顺序 P0→P3、验收标准、保护元素不可违反、参考项目映射、给实施 agent 的提示词全文。

### 2.3 网站修复暂存（marguerite-website-fixes，各路 REPORT 与 paths）

- [~/workspace/marguerite-website-fixes/payments/REPORT.md](sandbox://workspace/marguerite-website-fixes/payments/REPORT.md) — P0-3 微信支付修复报告：AppID 串值定性为真的存错，已加保存前格式校验与空字段保持原值。
- [~/workspace/marguerite-website-fixes/payments/paths.txt](sandbox://workspace/marguerite-website-fixes/payments/paths.txt) — 支付路改动文件清单。
- [~/workspace/marguerite-website-fixes/payments/server/app/multitenant/wechat_pay.py](sandbox://workspace/marguerite-website-fixes/payments/server/app/multitenant/wechat_pay.py) — 微信支付后端模块（支付路改动）。
- [~/workspace/marguerite-website-fixes/payments/server/app/multitenant/payments.py](sandbox://workspace/marguerite-website-fixes/payments/server/app/multitenant/payments.py) — 支付后端模块（支付路改动）。
- [~/workspace/marguerite-website-fixes/payments/server/app/commerce/api.py](sandbox://workspace/marguerite-website-fixes/payments/server/app/commerce/api.py) — 商务 API（支付路改动）。
- [~/workspace/marguerite-website-fixes/payments/server/app/admin_static/admin.js](sandbox://workspace/marguerite-website-fixes/payments/server/app/admin_static/admin.js) — 管理台 JS（支付路改动）。
- [~/workspace/marguerite-website-fixes/payments/server/app/extended.py](sandbox://workspace/marguerite-website-fixes/payments/server/app/extended.py) — 扩展入口（支付路改动；另有第二套支付配置接口与 main.py 并存，待统一/废弃）。
- [~/workspace/marguerite-website-fixes/payments/server/.env.example](sandbox://workspace/marguerite-website-fixes/payments/server/.env.example) — 环境变量示例（支付路改动）。
- [~/workspace/marguerite-website-fixes/payments/website/admin/finance.html](sandbox://workspace/marguerite-website-fixes/payments/website/admin/finance.html) — 财务管理页（支付路改动）。
- [~/workspace/marguerite-website-fixes/payments/website/admin/settings.html](sandbox://workspace/marguerite-website-fixes/payments/website/admin/settings.html) — 设置页（支付路改动）。
- [~/workspace/marguerite-website-fixes/gateway-github/REPORT.md](sandbox://workspace/marguerite-website-fixes/gateway-github/REPORT.md) — P0-1 密钥库与 P0-4 GitHub 保存修复报告：vault_ready 统一 ≥16 字符口径，缺密钥报 503 不再沉底成 500。
- [~/workspace/marguerite-website-fixes/gateway-github/paths.txt](sandbox://workspace/marguerite-website-fixes/gateway-github/paths.txt) — 网关/GitHub 路改动文件清单。
- [~/workspace/marguerite-website-fixes/gateway-github/server/app/gateway/secrets.py](sandbox://workspace/marguerite-website-fixes/gateway-github/server/app/gateway/secrets.py) — 密钥信封加密模块（新增 vault_ready 口径）。
- [~/workspace/marguerite-website-fixes/gateway-github/server/app/gateway/store.py](sandbox://workspace/marguerite-website-fixes/gateway-github/server/app/gateway/store.py) — 网关存储模块（网关路改动）。
- [~/workspace/marguerite-website-fixes/gateway-github/server/app/main.py](sandbox://workspace/marguerite-website-fixes/gateway-github/server/app/main.py) — 服务端入口（网关路改动：启动密钥自检日志）。
- [~/workspace/marguerite-website-fixes/gateway-github/server/app/admin_ops.py](sandbox://workspace/marguerite-website-fixes/gateway-github/server/app/admin_ops.py) — 管理操作模块（网关路改动）。
- [~/workspace/marguerite-website-fixes/email/REPORT.md](sandbox://workspace/marguerite-website-fixes/email/REPORT.md) — 邮箱路修复报告：465 改走 SMTP_SSL、投递留痕、找回口令模板映射 bug 修复，自测 35/35。
- [~/workspace/marguerite-website-fixes/email/paths.txt](sandbox://workspace/marguerite-website-fixes/email/paths.txt) — 邮箱路改动文件清单。
- [~/workspace/marguerite-website-fixes/email/server/app/multitenant/auth.py](sandbox://workspace/marguerite-website-fixes/email/server/app/multitenant/auth.py) — 多租户认证模块（邮箱路改动）。
- [~/workspace/marguerite-website-fixes/email/server/app/multitenant/api.py](sandbox://workspace/marguerite-website-fixes/email/server/app/multitenant/api.py) — 多租户 API（邮箱路改动）。
- [~/workspace/marguerite-website-fixes/email/server/app/extended.py](sandbox://workspace/marguerite-website-fixes/email/server/app/extended.py) — 扩展入口（邮箱路改动）。
- [~/workspace/marguerite-website-fixes/email/server/app/errors.py](sandbox://workspace/marguerite-website-fixes/email/server/app/errors.py) — 错误定义模块（邮箱路改动）。
- [~/workspace/marguerite-website-fixes/email/website/login.html](sandbox://workspace/marguerite-website-fixes/email/website/login.html) — 登录页（邮箱路改动）。
- [~/workspace/marguerite-website-fixes/email/selftest-template-2026-12-08.py](sandbox://workspace/marguerite-website-fixes/email/selftest-template-2026-12-08.py) — 邮箱模板自测脚本（第一轮）。
- [~/workspace/marguerite-website-fixes/email/selftest-round2-2026-12-08.py](sandbox://workspace/marguerite-website-fixes/email/selftest-round2-2026-12-08.py) — 邮箱模板自测脚本（第二轮）。
- [~/workspace/marguerite-website-fixes/email/reference/bridge-55c28b78/server/app/multitenant/db.py](sandbox://workspace/marguerite-website-fixes/email/reference/bridge-55c28b78/server/app/multitenant/db.py) — 桥头 55c28b78 参考副本：多租户数据库模块。
- [~/workspace/marguerite-website-fixes/email/reference/bridge-55c28b78/server/app/email_templates.py](sandbox://workspace/marguerite-website-fixes/email/reference/bridge-55c28b78/server/app/email_templates.py) — 桥头参考副本：邮件模板模块。
- [~/workspace/marguerite-website-fixes/email/reference/bridge-55c28b78/server/app/config.py](sandbox://workspace/marguerite-website-fixes/email/reference/bridge-55c28b78/server/app/config.py) — 桥头参考副本：配置模块。
- [~/workspace/marguerite-website-fixes/email/reference/bridge-55c28b78/website/admin/admin.js](sandbox://workspace/marguerite-website-fixes/email/reference/bridge-55c28b78/website/admin/admin.js) — 桥头参考副本：管理台 JS。
- [~/workspace/marguerite-website-fixes/email/reference/bridge-55c28b78/website/admin/settings.html](sandbox://workspace/marguerite-website-fixes/email/reference/bridge-55c28b78/website/admin/settings.html) — 桥头参考副本：设置页。
- [~/workspace/marguerite-website-fixes/email/reference/bridge-55c28b78/website/admin/index.html](sandbox://workspace/marguerite-website-fixes/email/reference/bridge-55c28b78/website/admin/index.html) — 桥头参考副本：管理首页。
- [~/workspace/marguerite-website-fixes/email/reference/bridge-55c28b78/website/account/account-center.js](sandbox://workspace/marguerite-website-fixes/email/reference/bridge-55c28b78/website/account/account-center.js) — 桥头参考副本：账户中心 JS。
- [~/workspace/marguerite-website-fixes/email/reference/bridge-55c28b78/website/account/index.html](sandbox://workspace/marguerite-website-fixes/email/reference/bridge-55c28b78/website/account/index.html) — 桥头参考副本：账户首页。
- [~/workspace/marguerite-website-fixes/email/reference/bridge-55c28b78/website/account.js](sandbox://workspace/marguerite-website-fixes/email/reference/bridge-55c28b78/website/account.js) — 桥头参考副本：账户 JS。
- [~/workspace/marguerite-website-fixes/data-dashboard/REPORT.md](sandbox://workspace/marguerite-website-fixes/data-dashboard/REPORT.md) — 数据口径/仪表盘路修复报告：首页「约 3 万亿 token」改为「约 400 亿 token（估算）」，删无来源「5 个大仓库 / 约 2000 个版本」。
- [~/workspace/marguerite-website-fixes/data-dashboard/paths.txt](sandbox://workspace/marguerite-website-fixes/data-dashboard/paths.txt) — 数据口径路改动文件清单。
- [~/workspace/marguerite-website-fixes/data-dashboard/website/index.html](sandbox://workspace/marguerite-website-fixes/data-dashboard/website/index.html) — 首页（数据口径路改动）。
- [~/workspace/marguerite-website-fixes/data-dashboard/website/account.js](sandbox://workspace/marguerite-website-fixes/data-dashboard/website/account.js) — 账户 JS（数据口径路改动）。
- [~/workspace/marguerite-website-fixes/data-dashboard/website/account.html](sandbox://workspace/marguerite-website-fixes/data-dashboard/website/account.html) — 账户页（数据口径路改动）。
- [~/workspace/marguerite-website-fixes/data-dashboard/website/ecosystem.html](sandbox://workspace/marguerite-website-fixes/data-dashboard/website/ecosystem.html) — 生态页（数据口径路改动）。
- [~/workspace/marguerite-website-fixes/data-dashboard/website/assets/ecosystem/ecosystem.js](sandbox://workspace/marguerite-website-fixes/data-dashboard/website/assets/ecosystem/ecosystem.js) — 生态 JS（数据口径路改动）。
- [~/workspace/marguerite-website-fixes/data-dashboard/website/assets/ecosystem/ecosystem.css](sandbox://workspace/marguerite-website-fixes/data-dashboard/website/assets/ecosystem/ecosystem.css) — 生态样式（数据口径路改动）。
- [~/workspace/marguerite-website-fixes/data-dashboard/website/docs.html](sandbox://workspace/marguerite-website-fixes/data-dashboard/website/docs.html) — 文档页（数据口径路改动）。
- [~/workspace/marguerite-website-fixes/data-dashboard/website/main.js](sandbox://workspace/marguerite-website-fixes/data-dashboard/website/main.js) — 主 JS（数据口径路改动）。
- [~/workspace/marguerite-website-fixes/data-dashboard/website/pro.html](sandbox://workspace/marguerite-website-fixes/data-dashboard/website/pro.html) — Pro 页（数据口径路改动）。
- [~/workspace/marguerite-website-fixes/data-dashboard/scripts/check-website-claims.py](sandbox://workspace/marguerite-website-fixes/data-dashboard/scripts/check-website-claims.py) — 网站口径核查脚本（数据口径路新增；部署后完整跑通尚未做）。
- [~/workspace/marguerite-website-fixes/frontend-shell/REPORT.md](sandbox://workspace/marguerite-website-fixes/frontend-shell/REPORT.md) — 前端外壳路修复报告：登录状态闪烁、导航菜单悬停就关、开屏跳过按钮要等一秒已修。
- [~/workspace/marguerite-website-fixes/frontend-shell/paths.txt](sandbox://workspace/marguerite-website-fixes/frontend-shell/paths.txt) — 前端外壳路改动文件清单。
- [~/workspace/marguerite-website-fixes/frontend-shell/website/assets/nav/nav.js](sandbox://workspace/marguerite-website-fixes/frontend-shell/website/assets/nav/nav.js) — 导航 JS（前端外壳路改动）。
- [~/workspace/marguerite-website-fixes/frontend-shell/website/assets/nav/nav.css](sandbox://workspace/marguerite-website-fixes/frontend-shell/website/assets/nav/nav.css) — 导航样式（前端外壳路改动）。
- [~/workspace/marguerite-website-fixes/frontend-shell/website/assets/ecosystem/ecosystem.js](sandbox://workspace/marguerite-website-fixes/frontend-shell/website/assets/ecosystem/ecosystem.js) — 生态 JS（前端外壳路改动）。
- [~/workspace/marguerite-website-fixes/frontend-shell/website/site-auth.js](sandbox://workspace/marguerite-website-fixes/frontend-shell/website/site-auth.js) — 站点认证 JS（前端外壳路改动）。
- [~/workspace/marguerite-website-fixes/frontend-shell/website/main.js](sandbox://workspace/marguerite-website-fixes/frontend-shell/website/main.js) — 主 JS（前端外壳路改动）。
- [~/workspace/marguerite-website-fixes/frontend-shell/website/styles.css](sandbox://workspace/marguerite-website-fixes/frontend-shell/website/styles.css) — 主样式（前端外壳路改动）。
- [~/workspace/marguerite-website-fixes/admin-console/REPORT.md](sandbox://workspace/marguerite-website-fixes/admin-console/REPORT.md) — 管理后台路修复报告：示例占位值清理、空状态统一，代码签名三个出包脚本接入点已定位。
- [~/workspace/marguerite-website-fixes/admin-console/paths.txt](sandbox://workspace/marguerite-website-fixes/admin-console/paths.txt) — 管理后台路改动文件清单。
- [~/workspace/marguerite-website-fixes/admin-console/server/app/admin_static/admin.js](sandbox://workspace/marguerite-website-fixes/admin-console/server/app/admin_static/admin.js) — 管理台 JS（管理后台路改动）。
- [~/workspace/marguerite-website-fixes/admin-console/server/app/admin_static/admin.css](sandbox://workspace/marguerite-website-fixes/admin-console/server/app/admin_static/admin.css) — 管理台样式（管理后台路改动）。
- [~/workspace/marguerite-website-fixes/site-info/REPORT.md](sandbox://workspace/marguerite-website-fixes/site-info/REPORT.md) — 三表单实施报告：后端桩测试 26/26，main.py 需合并时补 2 行挂载（勿遗漏）。
- [~/workspace/marguerite-website-fixes/site-info/paths.txt](sandbox://workspace/marguerite-website-fixes/site-info/paths.txt) — 三表单改动文件清单。
- [~/workspace/marguerite-website-fixes/site-info/server/app/site_info.py](sandbox://workspace/marguerite-website-fixes/site-info/server/app/site_info.py) — 三表单后端模块：11 字段存 `.env`，5 个端点，公开端点不含证书路径/指纹/备注。
- [~/workspace/marguerite-website-fixes/site-info/server/app/admin_static/admin.js](sandbox://workspace/marguerite-website-fixes/site-info/server/app/admin_static/admin.js) — 管理台 JS（以支付通道暂存版为底本加「内容与站点」分组与三表单）。
- [~/workspace/marguerite-website-fixes/site-info/server/.env.example](sandbox://workspace/marguerite-website-fixes/site-info/server/.env.example) — 环境变量示例（追加 11 个空变量）。
- [~/workspace/marguerite-website-fixes/site-info/website/assets/nav/nav.js](sandbox://workspace/marguerite-website-fixes/site-info/website/assets/nav/nav.js) — 导航 JS（追加独立 IIFE，页脚只显示已填内容）。

### 2.4 超脑与扩展（marguerite-superbrain）

- [~/workspace/marguerite-superbrain/design.md](sandbox://workspace/marguerite-superbrain/design.md) — 超脑与配套 Chrome 扩展设计文档（约 28KB），含 §8 八问定稿、审批四档、Phase 顺序。
- [~/workspace/marguerite-superbrain/staging/superbrain-core/REPORT.md](sandbox://workspace/marguerite-superbrain/staging/superbrain-core/REPORT.md) — 超脑核心路报告：新包 `server/app/superbrain/`，10 类探针、10 条诊断规则、9 端点 + 版本接口。
- [~/workspace/marguerite-superbrain/staging/superbrain-core/INTEGRATION.md](sandbox://workspace/marguerite-superbrain/staging/superbrain-core/INTEGRATION.md) — 超脑核心接线说明：main.py 接线 hunk。
- [~/workspace/marguerite-superbrain/staging/superbrain-core/paths.txt](sandbox://workspace/marguerite-superbrain/staging/superbrain-core/paths.txt) — 超脑核心路文件清单。
- [~/workspace/marguerite-superbrain/staging/superbrain-core/server/app/superbrain/__init__.py](sandbox://workspace/marguerite-superbrain/staging/superbrain-core/server/app/superbrain/__init__.py) — 超脑包初始化（4 路各暂存一份内容不同，合并前须统一留一份）。
- [~/workspace/marguerite-superbrain/staging/superbrain-core/server/app/superbrain/watchdog.py](sandbox://workspace/marguerite-superbrain/staging/superbrain-core/server/app/superbrain/watchdog.py) — 超脑看门狗模块。
- [~/workspace/marguerite-superbrain/staging/superbrain-core/server/app/superbrain/diagnose.py](sandbox://workspace/marguerite-superbrain/staging/superbrain-core/server/app/superbrain/diagnose.py) — 超脑诊断器模块。
- [~/workspace/marguerite-superbrain/staging/superbrain-core/server/app/superbrain/maintenance.py](sandbox://workspace/marguerite-superbrain/staging/superbrain-core/server/app/superbrain/maintenance.py) — 超脑维护器模块。
- [~/workspace/marguerite-superbrain/staging/superbrain-core/server/app/superbrain/integrity.py](sandbox://workspace/marguerite-superbrain/staging/superbrain-core/server/app/superbrain/integrity.py) — 超脑完整性检查模块。
- [~/workspace/marguerite-superbrain/staging/superbrain-core/server/app/superbrain/agents_wiring.py](sandbox://workspace/marguerite-superbrain/staging/superbrain-core/server/app/superbrain/agents_wiring.py) — 超脑 agents 接线模块。
- [~/workspace/marguerite-superbrain/staging/superbrain-core/server/app/superbrain/router.py](sandbox://workspace/marguerite-superbrain/staging/superbrain-core/server/app/superbrain/router.py) — 超脑路由模块。
- [~/workspace/marguerite-superbrain/staging/superbrain-core/server/app/superbrain/selfcheck_ext.py](sandbox://workspace/marguerite-superbrain/staging/superbrain-core/server/app/superbrain/selfcheck_ext.py) — 超脑自检扩展（sb1–sb18）。
- [~/workspace/marguerite-superbrain/staging/superbrain-core/server/app/superbrain/tests/test_superbrain_core.py](sandbox://workspace/marguerite-superbrain/staging/superbrain-core/server/app/superbrain/tests/test_superbrain_core.py) — 超脑核心测试。
- [~/workspace/marguerite-superbrain/staging/superbrain-core/server/app/guardian/selfcheck.py](sandbox://workspace/marguerite-superbrain/staging/superbrain-core/server/app/guardian/selfcheck.py) — Guardian 自检模块（只加 §16；合并时不要用桥头版覆盖超脑暂存版，会丢 §16）。
- [~/workspace/marguerite-superbrain/staging/superbrain-defense/REPORT.md](sandbox://workspace/marguerite-superbrain/staging/superbrain-defense/REPORT.md) — 超脑防御路报告：双维度爆破检测、递进封禁、令牌桶、IP 信誉、SocLite 升档须 `approved_by == "noah"`。
- [~/workspace/marguerite-superbrain/staging/superbrain-defense/paths.txt](sandbox://workspace/marguerite-superbrain/staging/superbrain-defense/paths.txt) — 超脑防御路文件清单。
- [~/workspace/marguerite-superbrain/staging/superbrain-defense/server/app/superbrain/defense.py](sandbox://workspace/marguerite-superbrain/staging/superbrain-defense/server/app/superbrain/defense.py) — 超脑防御器模块。
- [~/workspace/marguerite-superbrain/staging/superbrain-defense/server/app/superbrain/defense_api.py](sandbox://workspace/marguerite-superbrain/staging/superbrain-defense/server/app/superbrain/defense_api.py) — 超脑防御 API。
- [~/workspace/marguerite-superbrain/staging/superbrain-defense/server/app/superbrain/__init__.py](sandbox://workspace/marguerite-superbrain/staging/superbrain-defense/server/app/superbrain/__init__.py) — 超脑包初始化（防御路暂存版，内容与其他三路不同，合并前须统一）。
- [~/workspace/marguerite-superbrain/staging/superbrain-defense/server/app/superbrain/nginx-deploy-notes.md](sandbox://workspace/marguerite-superbrain/staging/superbrain-defense/server/app/superbrain/nginx-deploy-notes.md) — Nginx/Coraza 部署说明（仅影子模式示例）。
- [~/workspace/marguerite-superbrain/staging/superbrain-defense/server/app/superbrain/nginx-superbrain.conf.example](sandbox://workspace/marguerite-superbrain/staging/superbrain-defense/server/app/superbrain/nginx-superbrain.conf.example) — Nginx 超脑配置示例。
- [~/workspace/marguerite-superbrain/staging/superbrain-defense/server/app/superbrain/tests/test_defense.py](sandbox://workspace/marguerite-superbrain/staging/superbrain-defense/server/app/superbrain/tests/test_defense.py) — 超脑防御测试（第 2 阶段合完 security_ops/agents 后预期 26/26）。
- [~/workspace/marguerite-superbrain/staging/superbrain-defense/server/app/guardian/security_ops.py](sandbox://workspace/marguerite-superbrain/staging/superbrain-defense/server/app/guardian/security_ops.py) — Guardian 安全运维模块（新接口：SocRuleMode observe/challenge/block 等）。
- [~/workspace/marguerite-superbrain/staging/superbrain-defense/server/app/guardian/agents.py](sandbox://workspace/marguerite-superbrain/staging/superbrain-defense/server/app/guardian/agents.py) — Guardian agents 模块（新接口：promote_rule 审批门槛等）。
- [~/workspace/marguerite-superbrain/staging/superbrain-evidence/REPORT.md](sandbox://workspace/marguerite-superbrain/staging/superbrain-evidence/REPORT.md) — 超脑证据路报告：X-Request-Id 透传、脱敏、事件包哈希校验、热数据 180 天、S3 兼容协议 + 本地后端真实实现。
- [~/workspace/marguerite-superbrain/staging/superbrain-evidence/paths.txt](sandbox://workspace/marguerite-superbrain/staging/superbrain-evidence/paths.txt) — 超脑证据路文件清单。
- [~/workspace/marguerite-superbrain/staging/superbrain-evidence/server/app/superbrain/tracing.py](sandbox://workspace/marguerite-superbrain/staging/superbrain-evidence/server/app/superbrain/tracing.py) — 超脑追踪模块（有 2 处绝对 `server.` 导入，移植时须改写）。
- [~/workspace/marguerite-superbrain/staging/superbrain-evidence/server/app/superbrain/incident.py](sandbox://workspace/marguerite-superbrain/staging/superbrain-evidence/server/app/superbrain/incident.py) — 超脑事件模块。
- [~/workspace/marguerite-superbrain/staging/superbrain-evidence/server/app/superbrain/retention.py](sandbox://workspace/marguerite-superbrain/staging/superbrain-evidence/server/app/superbrain/retention.py) — 超脑留存模块（热数据 180 天）。
- [~/workspace/marguerite-superbrain/staging/superbrain-evidence/server/app/superbrain/storage.py](sandbox://workspace/marguerite-superbrain/staging/superbrain-evidence/server/app/superbrain/storage.py) — 超脑存储模块（S3 桩抛 NotImplementedError，冷归档无 vault 加密拒绝明文）。
- [~/workspace/marguerite-superbrain/staging/superbrain-evidence/server/app/superbrain/__init__.py](sandbox://workspace/marguerite-superbrain/staging/superbrain-evidence/server/app/superbrain/__init__.py) — 超脑包初始化（证据路暂存版，合并前须统一）。
- [~/workspace/marguerite-superbrain/staging/superbrain-evidence/server/app/superbrain/evidence_api.py](sandbox://workspace/marguerite-superbrain/staging/superbrain-evidence/server/app/superbrain/evidence_api.py) — 超脑证据 API。
- [~/workspace/marguerite-superbrain/staging/superbrain-evidence/tests/test_superbrain_evidence.py](sandbox://workspace/marguerite-superbrain/staging/superbrain-evidence/tests/test_superbrain_evidence.py) — 超脑证据测试。
- [~/workspace/marguerite-superbrain/staging/superbrain-console/REPORT.md](sandbox://workspace/marguerite-superbrain/staging/superbrain-console/REPORT.md) — 超脑控制台路报告：告警去重/升级/误报降档、扩展短期 token、双 kill-switch、邮件复用现有 SMTP。
- [~/workspace/marguerite-superbrain/staging/superbrain-console/paths.txt](sandbox://workspace/marguerite-superbrain/staging/superbrain-console/paths.txt) — 超脑控制台路文件清单。
- [~/workspace/marguerite-superbrain/staging/superbrain-console/server/app/superbrain/alerts.py](sandbox://workspace/marguerite-superbrain/staging/superbrain-console/server/app/superbrain/alerts.py) — 超脑告警模块。
- [~/workspace/marguerite-superbrain/staging/superbrain-console/server/app/superbrain/extension_tokens.py](sandbox://workspace/marguerite-superbrain/staging/superbrain-console/server/app/superbrain/extension_tokens.py) — 扩展短期 token 模块（默认 24 小时、最长 7 天，只允许 `/api/superbrain/*`）。
- [~/workspace/marguerite-superbrain/staging/superbrain-console/server/app/superbrain/kill_switch.py](sandbox://workspace/marguerite-superbrain/staging/superbrain-console/server/app/superbrain/kill_switch.py) — 超脑 kill-switch 模块（管理台与扩展各一）。
- [~/workspace/marguerite-superbrain/staging/superbrain-console/server/app/superbrain/__init__.py](sandbox://workspace/marguerite-superbrain/staging/superbrain-console/server/app/superbrain/__init__.py) — 超脑包初始化（控制台路暂存版，合并前须统一）。
- [~/workspace/marguerite-superbrain/staging/superbrain-console/server/app/superbrain/alerts_api.py](sandbox://workspace/marguerite-superbrain/staging/superbrain-console/server/app/superbrain/alerts_api.py) — 超脑告警 API。
- [~/workspace/marguerite-superbrain/staging/superbrain-console/website/admin/guardian.html](sandbox://workspace/marguerite-superbrain/staging/superbrain-console/website/admin/guardian.html) — 安防指挥台页（只新增超脑分区）。
- [~/workspace/marguerite-superbrain/staging/superbrain-console/tests/test_superbrain_console.py](sandbox://workspace/marguerite-superbrain/staging/superbrain-console/tests/test_superbrain_console.py) — 超脑控制台测试。
- [~/workspace/marguerite-superbrain/staging/superbrain-models/REPORT.md](sandbox://workspace/marguerite-superbrain/staging/superbrain-models/REPORT.md) — 超脑模型路报告：多模型保存/自由切换、凭据只存 vault 引用与密封串、顾问模式。
- [~/workspace/marguerite-superbrain/staging/superbrain-models/paths.txt](sandbox://workspace/marguerite-superbrain/staging/superbrain-models/paths.txt) — 超脑模型路文件清单。
- [~/workspace/marguerite-superbrain/staging/superbrain-models/run-tests.sh](sandbox://workspace/marguerite-superbrain/staging/superbrain-models/run-tests.sh) — 模型路测试运行脚本（20/20 通过）。
- [~/workspace/marguerite-superbrain/staging/superbrain-models/server/app/superbrain/models.py](sandbox://workspace/marguerite-superbrain/staging/superbrain-models/server/app/superbrain/models.py) — 自定义模型模块（月度上限默认已改为 0 即无上限，0 归一化为 None）。
- [~/workspace/marguerite-superbrain/staging/superbrain-models/server/app/superbrain/advisor.py](sandbox://workspace/marguerite-superbrain/staging/superbrain-models/server/app/superbrain/advisor.py) — 顾问模式模块（主力 + 顾问不可相同，默认只对 high_risk/high_cost 启用，终裁只能由调用方或 Noah 定）。
- [~/workspace/marguerite-superbrain/staging/superbrain-models/server/app/superbrain/models_api.py](sandbox://workspace/marguerite-superbrain/staging/superbrain-models/server/app/superbrain/models_api.py) — 模型 API（新建默认 0、PATCH 传 0 改为无上限）。
- [~/workspace/marguerite-superbrain/staging/superbrain-models/server/app/superbrain/tests/test_models_advisor.py](sandbox://workspace/marguerite-superbrain/staging/superbrain-models/server/app/superbrain/tests/test_models_advisor.py) — 顾问测试（服务器版 2026-12-09 10:06 只改此文件，两处加 dependency_overrides，20/20）。
- [~/workspace/marguerite-superbrain/staging/extension/REPORT.md](sandbox://workspace/marguerite-superbrain/staging/extension/REPORT.md) — 超脑扩展路报告：WXT+TypeScript MV3 0.1.0，自托管 zip 已出包并复核 SHA-256。
- [~/workspace/marguerite-superbrain/staging/extension/paths.txt](sandbox://workspace/marguerite-superbrain/staging/extension/paths.txt) — 扩展路文件清单。
- [~/workspace/marguerite-superbrain/staging/extension/README.md](sandbox://workspace/marguerite-superbrain/staging/extension/README.md) — 扩展说明文档。
- [~/workspace/marguerite-superbrain/staging/extension/DISTRIBUTION.md](sandbox://workspace/marguerite-superbrain/staging/extension/DISTRIBUTION.md) — 扩展分发说明（自托管 zip）。
- [~/workspace/marguerite-superbrain/staging/extension/package.json](sandbox://workspace/marguerite-superbrain/staging/extension/package.json) — 扩展包定义（WXT+TypeScript MV3 0.1.0）。
- [~/workspace/marguerite-superbrain/staging/extension/package-lock.json](sandbox://workspace/marguerite-superbrain/staging/extension/package-lock.json) — 扩展依赖锁定文件。
- [~/workspace/marguerite-superbrain/staging/extension/tsconfig.json](sandbox://workspace/marguerite-superbrain/staging/extension/tsconfig.json) — 扩展 TypeScript 配置。
- [~/workspace/marguerite-superbrain/staging/extension/wxt.config.ts](sandbox://workspace/marguerite-superbrain/staging/extension/wxt.config.ts) — 扩展 WXT 配置。
- [~/workspace/marguerite-superbrain/staging/extension/.gitignore](sandbox://workspace/marguerite-superbrain/staging/extension/.gitignore) — 扩展忽略规则。
- [~/workspace/marguerite-superbrain/staging/extension/entrypoints/background.ts](sandbox://workspace/marguerite-superbrain/staging/extension/entrypoints/background.ts) — 扩展后台入口。
- [~/workspace/marguerite-superbrain/staging/extension/entrypoints/content.ts](sandbox://workspace/marguerite-superbrain/staging/extension/entrypoints/content.ts) — 扩展 content script（仅 admin 页面）。
- [~/workspace/marguerite-superbrain/staging/extension/entrypoints/popup/index.html](sandbox://workspace/marguerite-superbrain/staging/extension/entrypoints/popup/index.html) — 扩展弹窗页。
- [~/workspace/marguerite-superbrain/staging/extension/entrypoints/popup/main.ts](sandbox://workspace/marguerite-superbrain/staging/extension/entrypoints/popup/main.ts) — 扩展弹窗逻辑。
- [~/workspace/marguerite-superbrain/staging/extension/entrypoints/popup/style.css](sandbox://workspace/marguerite-superbrain/staging/extension/entrypoints/popup/style.css) — 扩展弹窗样式。
- [~/workspace/marguerite-superbrain/staging/extension/entrypoints/sidepanel/index.html](sandbox://workspace/marguerite-superbrain/staging/extension/entrypoints/sidepanel/index.html) — 扩展侧边栏页。
- [~/workspace/marguerite-superbrain/staging/extension/entrypoints/sidepanel/main.ts](sandbox://workspace/marguerite-superbrain/staging/extension/entrypoints/sidepanel/main.ts) — 扩展侧边栏逻辑。
- [~/workspace/marguerite-superbrain/staging/extension/entrypoints/sidepanel/style.css](sandbox://workspace/marguerite-superbrain/staging/extension/entrypoints/sidepanel/style.css) — 扩展侧边栏样式。
- [~/workspace/marguerite-superbrain/staging/extension/entrypoints/options/index.html](sandbox://workspace/marguerite-superbrain/staging/extension/entrypoints/options/index.html) — 扩展选项页。
- [~/workspace/marguerite-superbrain/staging/extension/entrypoints/options/main.ts](sandbox://workspace/marguerite-superbrain/staging/extension/entrypoints/options/main.ts) — 扩展选项逻辑。
- [~/workspace/marguerite-superbrain/staging/extension/entrypoints/options/style.css](sandbox://workspace/marguerite-superbrain/staging/extension/entrypoints/options/style.css) — 扩展选项样式。
- [~/workspace/marguerite-superbrain/staging/extension/lib/types.ts](sandbox://workspace/marguerite-superbrain/staging/extension/lib/types.ts) — 扩展共享类型。
- [~/workspace/marguerite-superbrain/staging/extension/lib/api.ts](sandbox://workspace/marguerite-superbrain/staging/extension/lib/api.ts) — 扩展 API 客户端（仅调官网超脑 API）。
- [~/workspace/marguerite-superbrain/staging/extension/lib/audit.ts](sandbox://workspace/marguerite-superbrain/staging/extension/lib/audit.ts) — 扩展审计模块。
- [~/workspace/marguerite-superbrain/staging/extension/lib/store.ts](sandbox://workspace/marguerite-superbrain/staging/extension/lib/store.ts) — 扩展存储模块。
- [~/workspace/marguerite-superbrain/staging/extension/docs/API-CONTRACT.md](sandbox://workspace/marguerite-superbrain/staging/extension/docs/API-CONTRACT.md) — 扩展 API 契约文档。
- [~/workspace/marguerite-superbrain/staging/extension/scripts/package.sh](sandbox://workspace/marguerite-superbrain/staging/extension/scripts/package.sh) — 扩展打包脚本（出包 zip 用）。
- [~/workspace/marguerite-superbrain/staging/extension/public/icon/16.png](sandbox://workspace/marguerite-superbrain/staging/extension/public/icon/16.png) — 扩展图标 16px（WXT 模板默认图，待换雏菊 logo）。
- [~/workspace/marguerite-superbrain/staging/extension/public/icon/32.png](sandbox://workspace/marguerite-superbrain/staging/extension/public/icon/32.png) — 扩展图标 32px（模板默认图，待换雏菊 logo）。
- [~/workspace/marguerite-superbrain/staging/extension/public/icon/48.png](sandbox://workspace/marguerite-superbrain/staging/extension/public/icon/48.png) — 扩展图标 48px（模板默认图，待换雏菊 logo）。
- [~/workspace/marguerite-superbrain/staging/extension/public/icon/96.png](sandbox://workspace/marguerite-superbrain/staging/extension/public/icon/96.png) — 扩展图标 96px（模板默认图，待换雏菊 logo）。
- [~/workspace/marguerite-superbrain/staging/extension/public/icon/128.png](sandbox://workspace/marguerite-superbrain/staging/extension/public/icon/128.png) — 扩展图标 128px（模板默认图，待换雏菊 logo）。
- [~/workspace/marguerite-superbrain/staging/user-plan/EXTENSION-USER-PLAN.md](sandbox://workspace/marguerite-superbrain/staging/user-plan/EXTENSION-USER-PLAN.md) — 普通用户版扩展计划（仓库根目录目标路径，Q1/Q2/Q4 待 Noah 定时版本）。
- [~/workspace/marguerite-superbrain/staging/user-plan/EXTENSION-USER-SOLUTION.md](sandbox://workspace/marguerite-superbrain/staging/user-plan/EXTENSION-USER-SOLUTION.md) — 用户版扩展定稿方案：Q1 v0 主渠道 Chrome Web Store、Q2 上架、Q4 本地回环；已放服务器根目录并哈希校验通过。
- [~/workspace/marguerite-superbrain/staging/user-plan/REPORT.md](sandbox://workspace/marguerite-superbrain/staging/user-plan/REPORT.md) — 用户版计划路报告。
- [~/workspace/marguerite-superbrain/staging/user-plan/paths.txt](sandbox://workspace/marguerite-superbrain/staging/user-plan/paths.txt) — 用户版计划路文件清单。
- [~/workspace/marguerite-superbrain/staging/b1-selfcheck-fix/REPORT.md](sandbox://workspace/marguerite-superbrain/staging/b1-selfcheck-fix/REPORT.md) — B1 自检漂移修复报告：桥头本身没坏（160/160），漂移在 2026-11-30 本地旧快照。
- [~/workspace/marguerite-superbrain/staging/b1-selfcheck-fix/paths.txt](sandbox://workspace/marguerite-superbrain/staging/b1-selfcheck-fix/paths.txt) — B1 自检修复文件清单。
- [~/workspace/marguerite-superbrain/staging/b1-selfcheck-fix/server/app/guardian/subagents.py](sandbox://workspace/marguerite-superbrain/staging/b1-selfcheck-fix/server/app/guardian/subagents.py) — Guardian subagents 模块（与桥头版字节一致，合入合并推送时内容零改动）。
- [~/workspace/marguerite-superbrain/staging/b1-selfcheck-fix/test_b1_strix_spec.py](sandbox://workspace/marguerite-superbrain/staging/b1-selfcheck-fix/test_b1_strix_spec.py) — B1 自检修复验证测试（旧快照复现抛错、换桥头版后 160/160、超脑版合起来 178/178）。

### 2.5 合并推送工作区（marguerite-merge-2026-12-08）

本目录是 2026-12-09 00:02 落地上桥（提交 `63f94810`）的合并工作区；`tree/` 下是推送文件的本地镜像（与 2.3、2.4 的暂存源一一对应，不再逐一重复列出），目录链接：[~/workspace/marguerite-merge-2026-12-08/tree/](sandbox://workspace/marguerite-merge-2026-12-08/tree/)。

- [~/workspace/marguerite-merge-2026-12-08/MERGE-REPORT.md](sandbox://workspace/marguerite-merge-2026-12-08/MERGE-REPORT.md) — 合并推送总报告（94 文件待发、实推 89 文件）。
- [~/workspace/marguerite-merge-2026-12-08/paths.txt](sandbox://workspace/marguerite-merge-2026-12-08/paths.txt) — 合并推送路径清单（换行分隔）。
- [~/workspace/marguerite-merge-2026-12-08/paths.nul](sandbox://workspace/marguerite-merge-2026-12-08/paths.nul) — 合并推送路径清单（NUL 分隔，推送工具用）。
- [~/workspace/marguerite-merge-2026-12-08/paths-push.txt](sandbox://workspace/marguerite-merge-2026-12-08/paths-push.txt) — 实际推送路径清单（换行分隔）。
- [~/workspace/marguerite-merge-2026-12-08/paths-push.nul](sandbox://workspace/marguerite-merge-2026-12-08/paths-push.nul) — 实际推送路径清单（NUL 分隔）。
- [~/workspace/marguerite-merge-2026-12-08/tree.muse-github-snapshot-sync.json](sandbox://workspace/marguerite-merge-2026-12-08/tree.muse-github-snapshot-sync.json) — 合并树同步记录 JSON。
- [~/workspace/marguerite-merge-2026-12-08/scratch/inventory-report.md](sandbox://workspace/marguerite-merge-2026-12-08/scratch/inventory-report.md) — 合并准备：库存报告。
- [~/workspace/marguerite-merge-2026-12-08/scratch/verify-report.md](sandbox://workspace/marguerite-merge-2026-12-08/scratch/verify-report.md) — 合并准备：核验报告。
- [~/workspace/marguerite-merge-2026-12-08/scratch/initpy-report.md](sandbox://workspace/marguerite-merge-2026-12-08/scratch/initpy-report.md) — 合并准备：`__init__.py` 去重报告（4 份内容不同的 `__init__.py`，合并前须统一留一份）。
- [~/workspace/marguerite-merge-2026-12-08/scratch/bridgediff-report.md](sandbox://workspace/marguerite-merge-2026-12-08/scratch/bridgediff-report.md) — 合并准备：桥头 diff 报告。
- [~/workspace/marguerite-merge-2026-12-08/scratch/extra-diff-report.md](sandbox://workspace/marguerite-merge-2026-12-08/scratch/extra-diff-report.md) — 合并准备：额外 diff 报告。
- [~/workspace/marguerite-merge-2026-12-08/scratch/remaining-diff-report.md](sandbox://workspace/marguerite-merge-2026-12-08/scratch/remaining-diff-report.md) — 合并准备：剩余 diff 报告。

### 2.6 移植方案（marguerite-port-plan-2026-12-09）

- [~/workspace/marguerite-port-plan-2026-12-09/PORT-PLAN.md](sandbox://workspace/marguerite-port-plan-2026-12-09/PORT-PLAN.md) — 桥接 → 服务器移植方案（2026-12-09 01:29）：89 文件对照，新增 28、两边都有 16、其他 45，结论不合并、逐文件移植。
- [~/workspace/marguerite-port-plan-2026-12-09/PHASE2-TEST-DIAGNOSIS.md](sandbox://workspace/marguerite-port-plan-2026-12-09/PHASE2-TEST-DIAGNOSIS.md) — 第 2 阶段前 11 个失败桩测试的本地复现诊断：defense 7 个源于服务器旧版缺新接口，models_advisor 4 个为测试鉴权路径问题。

### 2.7 赚钱（earn-usd）

- [~/workspace/earn-usd/competitions-2026-12-09.md](sandbox://workspace/earn-usd/competitions-2026-12-09.md) — 全球有奖金比赛候选清单（2026-12-09 11:43）：15 个主候选，首选 Twilio（$30,000）。
- [~/workspace/earn-usd/earn-opportunities-2026-12-09.md](sandbox://workspace/earn-usd/earn-opportunities-2026-12-09.md) — 比赛之外的赚钱路子清单（2026-12-09 11:44）：20 条，先做三件，第一笔美元预期 3–6 周后。
- [~/workspace/earn-usd/fiverr-gig-draft.md](sandbox://workspace/earn-usd/fiverr-gig-draft.md) — Fiverr 首个 Gig 草稿（Basic $15、3 天交付；2026-12-09 11:44 已修正台湾口径为桂林在读学生口径）。
- [~/workspace/earn-usd/gumroad-product-01/index.html](sandbox://workspace/earn-usd/gumroad-product-01/index.html) — Gumroad 产品 Lumen 落地页模板主页。
- [~/workspace/earn-usd/gumroad-product-01/styles.css](sandbox://workspace/earn-usd/gumroad-product-01/styles.css) — Lumen 落地页模板样式。
- [~/workspace/earn-usd/gumroad-product-01/script.js](sandbox://workspace/earn-usd/gumroad-product-01/script.js) — Lumen 落地页模板脚本。
- [~/workspace/earn-usd/gumroad-product-01/README.md](sandbox://workspace/earn-usd/gumroad-product-01/README.md) — Lumen 产品说明。
- [~/workspace/earn-usd/gumroad-product-01/listing-draft.md](sandbox://workspace/earn-usd/gumroad-product-01/listing-draft.md) — Lumen 上架文案草稿（2026-12-09 11:44 已修正 "Taiwan payout works" 为大陆 PayPal 收款核对项）。

### 2.8 Twilio 比赛（earn-usd/twilio-hackathon）

- [~/workspace/earn-usd/twilio-hackathon/PLAN.md](sandbox://workspace/earn-usd/twilio-hackathon/PLAN.md) — Mallow Hotline 项目方案：主攻 Track 2，Track 1 备选同骨架切换，时间线 2026-12-09 → 2027-01-26。
- [~/workspace/earn-usd/twilio-hackathon/RULES-VERIFIED.md](sandbox://workspace/earn-usd/twilio-hackathon/RULES-VERIFIED.md) — 比赛规则逐项核实（核实时间 2026-12-09 13:15 CST，官网抓取 2026-12-09 05:14 UTC）：截止、奖金、Track、推广码、领奖 W-8BEN 等。
- [~/workspace/earn-usd/twilio-hackathon/SUBMISSION-CHECKLIST.md](sandbox://workspace/earn-usd/twilio-hackathon/SUBMISSION-CHECKLIST.md) — 提交清单与 Noah 待办（注：清单内「未注册 Devpost」已过时，Noah 已于 2026-12-09 13:27 加入比赛）。
- [~/workspace/earn-usd/twilio-hackathon/mallow-hotline/README.md](sandbox://workspace/earn-usd/twilio-hackathon/mallow-hotline/README.md) — Mallow Hotline 骨架说明。
- [~/workspace/earn-usd/twilio-hackathon/mallow-hotline/app/main.py](sandbox://workspace/earn-usd/twilio-hackathon/mallow-hotline/app/main.py) — 骨架 FastAPI 入口。
- [~/workspace/earn-usd/twilio-hackathon/mallow-hotline/app/relay.py](sandbox://workspace/earn-usd/twilio-hackathon/mallow-hotline/app/relay.py) — Conversation Relay WebSocket 处理。
- [~/workspace/earn-usd/twilio-hackathon/mallow-hotline/app/llm.py](sandbox://workspace/earn-usd/twilio-hackathon/mallow-hotline/app/llm.py) — 可插拔 LLM 客户端（默认 DeepSeek）。
- [~/workspace/earn-usd/twilio-hackathon/mallow-hotline/app/persona.py](sandbox://workspace/earn-usd/twilio-hackathon/mallow-hotline/app/persona.py) — Mallow 语音人设与系统提示词。
- [~/workspace/earn-usd/twilio-hackathon/mallow-hotline/app/tools.py](sandbox://workspace/earn-usd/twilio-hackathon/mallow-hotline/app/tools.py) — 工具：remember_fact、daisy_fortune、end_call、解谜台词原文。
- [~/workspace/earn-usd/twilio-hackathon/mallow-hotline/app/config.py](sandbox://workspace/earn-usd/twilio-hackathon/mallow-hotline/app/config.py) — 骨架配置模块。
- [~/workspace/earn-usd/twilio-hackathon/mallow-hotline/app/twilio_client.py](sandbox://workspace/earn-usd/twilio-hackathon/mallow-hotline/app/twilio_client.py) — Twilio 客户端模块。
- [~/workspace/earn-usd/twilio-hackathon/mallow-hotline/app/__init__.py](sandbox://workspace/earn-usd/twilio-hackathon/mallow-hotline/app/__init__.py) — 骨架包初始化。
- [~/workspace/earn-usd/twilio-hackathon/mallow-hotline/tests/conftest.py](sandbox://workspace/earn-usd/twilio-hackathon/mallow-hotline/tests/conftest.py) — 骨架测试夹具。
- [~/workspace/earn-usd/twilio-hackathon/mallow-hotline/tests/test_main.py](sandbox://workspace/earn-usd/twilio-hackathon/mallow-hotline/tests/test_main.py) — 骨架主入口测试。
- [~/workspace/earn-usd/twilio-hackathon/mallow-hotline/tests/test_relay.py](sandbox://workspace/earn-usd/twilio-hackathon/mallow-hotline/tests/test_relay.py) — 骨架 Relay 测试。
- [~/workspace/earn-usd/twilio-hackathon/mallow-hotline/tests/test_llm.py](sandbox://workspace/earn-usd/twilio-hackathon/mallow-hotline/tests/test_llm.py) — 骨架 LLM 测试（离线/本地验证 20/20 通过）。
- [~/workspace/earn-usd/twilio-hackathon/mallow-hotline/static/demo.html](sandbox://workspace/earn-usd/twilio-hackathon/mallow-hotline/static/demo.html) — 骨架演示页。
- [~/workspace/earn-usd/twilio-hackathon/mallow-hotline/Dockerfile](sandbox://workspace/earn-usd/twilio-hackathon/mallow-hotline/Dockerfile) — 骨架部署 Dockerfile。
- [~/workspace/earn-usd/twilio-hackathon/mallow-hotline/.dockerignore](sandbox://workspace/earn-usd/twilio-hackathon/mallow-hotline/.dockerignore) — Docker 忽略规则。
- [~/workspace/earn-usd/twilio-hackathon/mallow-hotline/.env.example](sandbox://workspace/earn-usd/twilio-hackathon/mallow-hotline/.env.example) — 骨架环境变量示例（无真实密钥）。
- [~/workspace/earn-usd/twilio-hackathon/mallow-hotline/.gitignore](sandbox://workspace/earn-usd/twilio-hackathon/mallow-hotline/.gitignore) — 骨架忽略规则（.env 永不进公开仓库）。
- [~/workspace/earn-usd/twilio-hackathon/mallow-hotline/LICENSE](sandbox://workspace/earn-usd/twilio-hackathon/mallow-hotline/LICENSE) — MIT 许可证（提交要求仓库顶部可见）。
- [~/workspace/earn-usd/twilio-hackathon/mallow-hotline/requirements.txt](sandbox://workspace/earn-usd/twilio-hackathon/mallow-hotline/requirements.txt) — 骨架运行依赖。
- [~/workspace/earn-usd/twilio-hackathon/mallow-hotline/requirements-dev.txt](sandbox://workspace/earn-usd/twilio-hackathon/mallow-hotline/requirements-dev.txt) — 骨架开发依赖。
- [~/workspace/earn-usd/twilio-hackathon/submission/business-plan.pdf](sandbox://workspace/earn-usd/twilio-hackathon/submission/business-plan.pdf) — 商业计划书：7 页、2.53MB，财务部分明确标为提议定价加示意测算、目前零用户零收入。
- [~/workspace/earn-usd/twilio-hackathon/submission/architecture-diagram.png](sandbox://workspace/earn-usd/twilio-hackathon/submission/architecture-diagram.png) — 架构图：1800×1200（3:2），演示视频 C 段用的也是这张真实图。
- [~/workspace/earn-usd/twilio-hackathon/submission/thumbnail.png](sandbox://workspace/earn-usd/twilio-hackathon/submission/thumbnail.png) — 提交缩略图：1500×1000（3:2）。
- [~/workspace/earn-usd/twilio-hackathon/submission/submission-texts.md](sandbox://workspace/earn-usd/twilio-hackathon/submission/submission-texts.md) — 提交英文文案：项目名 50/60 字符、电梯演讲 197/200 字符、技术标签 15/25 个，5 个占位符待填真实值。
- [~/workspace/earn-usd/twilio-hackathon/submission/screenshots-todo.md](sandbox://workspace/earn-usd/twilio-hackathon/submission/screenshots-todo.md) — 提交截图待办清单。
- [~/workspace/earn-usd/twilio-hackathon/video/draft-video.mp4](sandbox://workspace/earn-usd/twilio-hackathon/video/draft-video.mp4) — 演示视频草稿：2:16、1920×1080、17.2MB，音轨实测非静音；A 段为占位卡，勿直接提交。
- [~/workspace/earn-usd/twilio-hackathon/video/draft-video-orig.mp4](sandbox://workspace/earn-usd/twilio-hackathon/video/draft-video-orig.mp4) — 演示视频草稿原始版（杂音修复前）。
- [~/workspace/earn-usd/twilio-hackathon/video/demo-script.md](sandbox://workspace/earn-usd/twilio-hackathon/video/demo-script.md) — 演示视频旁白脚本（含时间戳与画面说明）。
- [~/workspace/earn-usd/twilio-hackathon/video/README.md](sandbox://workspace/earn-usd/twilio-hackathon/video/README.md) — 演示视频重建说明：草稿结构、真实性边界、占位符清单（提交前 A 段须换真实通话）。
- [~/workspace/earn-usd/twilio-hackathon/video/build.sh](sandbox://workspace/earn-usd/twilio-hackathon/video/build.sh) — 视频合成脚本（ffmpeg 分段合成最终视频）。
- [~/workspace/earn-usd/twilio-hackathon/video/build.sh.orig](sandbox://workspace/earn-usd/twilio-hackathon/video/build.sh.orig) — 视频合成脚本原始版。
- [~/workspace/earn-usd/twilio-hackathon/video/make_cards.py](sandbox://workspace/earn-usd/twilio-hackathon/video/make_cards.py) — 对话卡生成脚本（PIL）。
- [~/workspace/earn-usd/twilio-hackathon/video/cards/title_mallow.png](sandbox://workspace/earn-usd/twilio-hackathon/video/cards/title_mallow.png) — 视频标题卡。
- [~/workspace/earn-usd/twilio-hackathon/video/cards/placeholder_a.png](sandbox://workspace/earn-usd/twilio-hackathon/video/cards/placeholder_a.png) — 视频 A 段占位卡（真实通话占位）。
- [~/workspace/earn-usd/twilio-hackathon/video/cards/dialogue_b2.png](sandbox://workspace/earn-usd/twilio-hackathon/video/cards/dialogue_b2.png) — B 段对话卡 B2。
- [~/workspace/earn-usd/twilio-hackathon/video/cards/dialogue_b3.png](sandbox://workspace/earn-usd/twilio-hackathon/video/cards/dialogue_b3.png) — B 段对话卡 B3。
- [~/workspace/earn-usd/twilio-hackathon/video/cards/dialogue_b4.png](sandbox://workspace/earn-usd/twilio-hackathon/video/cards/dialogue_b4.png) — B 段对话卡 B4。
- [~/workspace/earn-usd/twilio-hackathon/video/cards/dialogue_b6.png](sandbox://workspace/earn-usd/twilio-hackathon/video/cards/dialogue_b6.png) — B 段对话卡 B6。
- [~/workspace/earn-usd/twilio-hackathon/video/cards/dialogue_b7.png](sandbox://workspace/earn-usd/twilio-hackathon/video/cards/dialogue_b7.png) — B 段对话卡 B7。
- [~/workspace/earn-usd/twilio-hackathon/video/cards/end_card.png](sandbox://workspace/earn-usd/twilio-hackathon/video/cards/end_card.png) — 视频结尾卡（留 Twilio 号码与 GitHub 仓库占位符）。
- [~/workspace/earn-usd/twilio-hackathon/video/clips/media-generation-clip1-answer-0-a90a1161-1391-4dac-87f9-afe36f3883c2.mp4](sandbox://workspace/earn-usd/twilio-hackathon/video/clips/media-generation-clip1-answer-0-a90a1161-1391-4dac-87f9-afe36f3883c2.mp4) — AI 生成片段 1：Mallow 接电话（复用，勿重生成；生成额度已用 5/6）。
- [~/workspace/earn-usd/twilio-hackathon/video/clips/media-generation-clip1-answer-1796794709.json](sandbox://workspace/earn-usd/twilio-hackathon/video/clips/media-generation-clip1-answer-1796794709.json) — 片段 1 生成记录 JSON。
- [~/workspace/earn-usd/twilio-hackathon/video/clips/media-generation-clip2-detective-0-d6719396-ad00-4a6b-87e1-305ca26f92e9.jpg](sandbox://workspace/earn-usd/twilio-hackathon/video/clips/media-generation-clip2-detective-0-d6719396-ad00-4a6b-87e1-305ca26f92e9.jpg) — 片段 2 缩略图：Mallow 持放大镜解谜。
- [~/workspace/earn-usd/twilio-hackathon/video/clips/media-generation-clip2-detective-1796794710.json](sandbox://workspace/earn-usd/twilio-hackathon/video/clips/media-generation-clip2-detective-1796794710.json) — 片段 2 生成记录 JSON。
- [~/workspace/earn-usd/twilio-hackathon/video/clips/media-generation-clip3-fortune-0-576d4c8c-2d5f-4808-9834-f477a63d21be.jpg](sandbox://workspace/earn-usd/twilio-hackathon/video/clips/media-generation-clip3-fortune-0-576d4c8c-2d5f-4808-9834-f477a63d21be.jpg) — 片段 3 缩略图：Mallow 持雏菊。
- [~/workspace/earn-usd/twilio-hackathon/video/clips/media-generation-clip3-fortune-1796794709.json](sandbox://workspace/earn-usd/twilio-hackathon/video/clips/media-generation-clip3-fortune-1796794709.json) — 片段 3 生成记录 JSON。
- [~/workspace/earn-usd/twilio-hackathon/video/clips/media-generation-clip4-goodbye-0-637c0a11-f32f-47ab-b1f6-c374236be436.mp4](sandbox://workspace/earn-usd/twilio-hackathon/video/clips/media-generation-clip4-goodbye-0-637c0a11-f32f-47ab-b1f6-c374236be436.mp4) — AI 生成片段 4：Mallow 挥手道别（复用，勿重生成）。
- [~/workspace/earn-usd/twilio-hackathon/video/clips/media-generation-clip4-goodbye-1796794708.json](sandbox://workspace/earn-usd/twilio-hackathon/video/clips/media-generation-clip4-goodbye-1796794708.json) — 片段 4 生成记录 JSON。
- [~/workspace/earn-usd/twilio-hackathon/video/clips/media-generation-clip5-cabin-0-b834430e-04e5-4c93-81ec-c5a09db7b545.jpg](sandbox://workspace/earn-usd/twilio-hackathon/video/clips/media-generation-clip5-cabin-0-b834430e-04e5-4c93-81ec-c5a09db7b545.jpg) — 片段 5 缩略图：日出山间小屋。
- [~/workspace/earn-usd/twilio-hackathon/video/clips/media-generation-clip5-cabin-1796794713.json](sandbox://workspace/earn-usd/twilio-hackathon/video/clips/media-generation-clip5-cabin-1796794713.json) — 片段 5 生成记录 JSON。
- [~/workspace/earn-usd/twilio-hackathon/video/clips/.thumbnails/media-generation-clip1-answer-0-a90a1161-1391-4dac-87f9-afe36f3883c2.jpg](sandbox://workspace/earn-usd/twilio-hackathon/video/clips/.thumbnails/media-generation-clip1-answer-0-a90a1161-1391-4dac-87f9-afe36f3883c2.jpg) — 片段 1 缩略图缓存。
- [~/workspace/earn-usd/twilio-hackathon/video/clips/.thumbnails/media-generation-clip2-detective-0-d6719396-ad00-4a6b-87e1-305ca26f92e9.jpg](sandbox://workspace/earn-usd/twilio-hackathon/video/clips/.thumbnails/media-generation-clip2-detective-0-d6719396-ad00-4a6b-87e1-305ca26f92e9.jpg) — 片段 2 缩略图缓存。
- [~/workspace/earn-usd/twilio-hackathon/video/clips/.thumbnails/media-generation-clip3-fortune-0-576d4c8c-2d5f-4808-9834-f477a63d21be.jpg](sandbox://workspace/earn-usd/twilio-hackathon/video/clips/.thumbnails/media-generation-clip3-fortune-0-576d4c8c-2d5f-4808-9834-f477a63d21be.jpg) — 片段 3 缩略图缓存。
- [~/workspace/earn-usd/twilio-hackathon/video/clips/.thumbnails/media-generation-clip4-goodbye-0-637c0a11-f32f-47ab-b1f6-c374236be436.jpg](sandbox://workspace/earn-usd/twilio-hackathon/video/clips/.thumbnails/media-generation-clip4-goodbye-0-637c0a11-f32f-47ab-b1f6-c374236be436.jpg) — 片段 4 缩略图缓存。
- [~/workspace/earn-usd/twilio-hackathon/video/clips/.thumbnails/media-generation-clip5-cabin-0-b834430e-04e5-4c93-81ec-c5a09db7b545.jpg](sandbox://workspace/earn-usd/twilio-hackathon/video/clips/.thumbnails/media-generation-clip5-cabin-0-b834430e-04e5-4c93-81ec-c5a09db7b545.jpg) — 片段 5 缩略图缓存。
- [~/workspace/earn-usd/twilio-hackathon/video/audio/a_narrator.mp3](sandbox://workspace/earn-usd/twilio-hackathon/video/audio/a_narrator.mp3) — 旁白音频 A 段（Helio）。
- [~/workspace/earn-usd/twilio-hackathon/video/audio/b1_narrator.mp3](sandbox://workspace/earn-usd/twilio-hackathon/video/audio/b1_narrator.mp3) — 旁白音频 B1（Helio）。
- [~/workspace/earn-usd/twilio-hackathon/video/audio/b2_mallow.mp3](sandbox://workspace/earn-usd/twilio-hackathon/video/audio/b2_mallow.mp3) — Mallow 台词音频 B2（Aria）。
- [~/workspace/earn-usd/twilio-hackathon/video/audio/b3_caller.mp3](sandbox://workspace/earn-usd/twilio-hackathon/video/audio/b3_caller.mp3) — 来电者台词音频 B3（Magnus）。
- [~/workspace/earn-usd/twilio-hackathon/video/audio/b4_mallow.mp3](sandbox://workspace/earn-usd/twilio-hackathon/video/audio/b4_mallow.mp3) — Mallow 台词音频 B4（Aria）。
- [~/workspace/earn-usd/twilio-hackathon/video/audio/b5_narrator.mp3](sandbox://workspace/earn-usd/twilio-hackathon/video/audio/b5_narrator.mp3) — 旁白音频 B5（Helio）。
- [~/workspace/earn-usd/twilio-hackathon/video/audio/b6_mallow.mp3](sandbox://workspace/earn-usd/twilio-hackathon/video/audio/b6_mallow.mp3) — Mallow 台词音频 B6（Aria）。
- [~/workspace/earn-usd/twilio-hackathon/video/audio/b7_mallow.mp3](sandbox://workspace/earn-usd/twilio-hackathon/video/audio/b7_mallow.mp3) — Mallow 台词音频 B7（Aria）。
- [~/workspace/earn-usd/twilio-hackathon/video/audio/c1_mallow.mp3](sandbox://workspace/earn-usd/twilio-hackathon/video/audio/c1_mallow.mp3) — Mallow 台词音频 C1（Aria）。
- [~/workspace/earn-usd/twilio-hackathon/video/audio/c2_mallow.mp3](sandbox://workspace/earn-usd/twilio-hackathon/video/audio/c2_mallow.mp3) — Mallow 台词音频 C2（Aria）。
- [~/workspace/earn-usd/twilio-hackathon/video/audio/c3_narrator.mp3](sandbox://workspace/earn-usd/twilio-hackathon/video/audio/c3_narrator.mp3) — 旁白音频 C3（Helio）。
- [~/workspace/earn-usd/twilio-hackathon/video/audio/c4_narrator.mp3](sandbox://workspace/earn-usd/twilio-hackathon/video/audio/c4_narrator.mp3) — 旁白音频 C4（Helio）。
- [~/workspace/earn-usd/twilio-hackathon/video/audio/clean/a_narrator.wav](sandbox://workspace/earn-usd/twilio-hackathon/video/audio/clean/a_narrator.wav) — 杂音清理后音频 A（清理进行中，尚未确认完成）。
- [~/workspace/earn-usd/twilio-hackathon/video/audio/clean/b1_narrator.wav](sandbox://workspace/earn-usd/twilio-hackathon/video/audio/clean/b1_narrator.wav) — 杂音清理后音频 B1（清理进行中）。
- [~/workspace/earn-usd/twilio-hackathon/video/audio/clean/b2_mallow.wav](sandbox://workspace/earn-usd/twilio-hackathon/video/audio/clean/b2_mallow.wav) — 杂音清理后音频 B2（清理进行中）。
- [~/workspace/earn-usd/twilio-hackathon/video/audio/clean/b3_caller.wav](sandbox://workspace/earn-usd/twilio-hackathon/video/audio/clean/b3_caller.wav) — 杂音清理后音频 B3（清理进行中）。
- [~/workspace/earn-usd/twilio-hackathon/video/audio/clean/b4_mallow.wav](sandbox://workspace/earn-usd/twilio-hackathon/video/audio/clean/b4_mallow.wav) — 杂音清理后音频 B4（清理进行中）。
- [~/workspace/earn-usd/twilio-hackathon/video/audio/clean/b5_narrator.wav](sandbox://workspace/earn-usd/twilio-hackathon/video/audio/clean/b5_narrator.wav) — 杂音清理后音频 B5（清理进行中）。
- [~/workspace/earn-usd/twilio-hackathon/video/audio/clean/b6_mallow.wav](sandbox://workspace/earn-usd/twilio-hackathon/video/audio/clean/b6_mallow.wav) — 杂音清理后音频 B6（清理进行中）。
- [~/workspace/earn-usd/twilio-hackathon/video/audio/clean/b7_mallow.wav](sandbox://workspace/earn-usd/twilio-hackathon/video/audio/clean/b7_mallow.wav) — 杂音清理后音频 B7（清理进行中）。
- [~/workspace/earn-usd/twilio-hackathon/video/audio/clean/c1_mallow.wav](sandbox://workspace/earn-usd/twilio-hackathon/video/audio/clean/c1_mallow.wav) — 杂音清理后音频 C1（清理进行中）。
- [~/workspace/earn-usd/twilio-hackathon/video/audio/clean/c2_mallow.wav](sandbox://workspace/earn-usd/twilio-hackathon/video/audio/clean/c2_mallow.wav) — 杂音清理后音频 C2（清理进行中）。
- [~/workspace/earn-usd/twilio-hackathon/video/audio/clean/c3_narrator.wav](sandbox://workspace/earn-usd/twilio-hackathon/video/audio/clean/c3_narrator.wav) — 杂音清理后音频 C3（清理进行中）。
- [~/workspace/earn-usd/twilio-hackathon/video/audio/clean/c4_narrator.wav](sandbox://workspace/earn-usd/twilio-hackathon/video/audio/clean/c4_narrator.wav) — 杂音清理后音频 C4（清理进行中）。
- [~/workspace/earn-usd/twilio-hackathon/video/segments/seg01_a.mp4](sandbox://workspace/earn-usd/twilio-hackathon/video/segments/seg01_a.mp4) — 视频分段 01：A 段。
- [~/workspace/earn-usd/twilio-hackathon/video/segments/seg02_title.mp4](sandbox://workspace/earn-usd/twilio-hackathon/video/segments/seg02_title.mp4) — 视频分段 02：标题。
- [~/workspace/earn-usd/twilio-hackathon/video/segments/seg03_b1.mp4](sandbox://workspace/earn-usd/twilio-hackathon/video/segments/seg03_b1.mp4) — 视频分段 03：B1。
- [~/workspace/earn-usd/twilio-hackathon/video/segments/seg04_b2.mp4](sandbox://workspace/earn-usd/twilio-hackathon/video/segments/seg04_b2.mp4) — 视频分段 04：B2。
- [~/workspace/earn-usd/twilio-hackathon/video/segments/seg05_b3.mp4](sandbox://workspace/earn-usd/twilio-hackathon/video/segments/seg05_b3.mp4) — 视频分段 05：B3。
- [~/workspace/earn-usd/twilio-hackathon/video/segments/seg06_b4.mp4](sandbox://workspace/earn-usd/twilio-hackathon/video/segments/seg06_b4.mp4) — 视频分段 06：B4。
- [~/workspace/earn-usd/twilio-hackathon/video/segments/seg07_b5.mp4](sandbox://workspace/earn-usd/twilio-hackathon/video/segments/seg07_b5.mp4) — 视频分段 07：B5。
- [~/workspace/earn-usd/twilio-hackathon/video/segments/seg08_b6.mp4](sandbox://workspace/earn-usd/twilio-hackathon/video/segments/seg08_b6.mp4) — 视频分段 08：B6。
- [~/workspace/earn-usd/twilio-hackathon/video/segments/seg09_b7.mp4](sandbox://workspace/earn-usd/twilio-hackathon/video/segments/seg09_b7.mp4) — 视频分段 09：B7。
- [~/workspace/earn-usd/twilio-hackathon/video/segments/seg10_c1.mp4](sandbox://workspace/earn-usd/twilio-hackathon/video/segments/seg10_c1.mp4) — 视频分段 10：C1。
- [~/workspace/earn-usd/twilio-hackathon/video/segments/seg11_c2.mp4](sandbox://workspace/earn-usd/twilio-hackathon/video/segments/seg11_c2.mp4) — 视频分段 11：C2。
- [~/workspace/earn-usd/twilio-hackathon/video/segments/seg12_c3.mp4](sandbox://workspace/earn-usd/twilio-hackathon/video/segments/seg12_c3.mp4) — 视频分段 12：C3。
- [~/workspace/earn-usd/twilio-hackathon/video/segments/seg13_c4.mp4](sandbox://workspace/earn-usd/twilio-hackathon/video/segments/seg13_c4.mp4) — 视频分段 13：C4。
- [~/workspace/earn-usd/twilio-hackathon/video/segments/concat.txt](sandbox://workspace/earn-usd/twilio-hackathon/video/segments/concat.txt) — 分段拼接清单（ffmpeg concat 输入）。
- [~/workspace/earn-usd/twilio-hackathon/video/frames/clip1.jpg](sandbox://workspace/earn-usd/twilio-hackathon/video/frames/clip1.jpg) — 片段 1 中间帧（对话卡背景用）。
- [~/workspace/earn-usd/twilio-hackathon/video/frames/clip2.jpg](sandbox://workspace/earn-usd/twilio-hackathon/video/frames/clip2.jpg) — 片段 2 中间帧。
- [~/workspace/earn-usd/twilio-hackathon/video/frames/clip3.jpg](sandbox://workspace/earn-usd/twilio-hackathon/video/frames/clip3.jpg) — 片段 3 中间帧。
- [~/workspace/earn-usd/twilio-hackathon/video/frames/clip4.jpg](sandbox://workspace/earn-usd/twilio-hackathon/video/frames/clip4.jpg) — 片段 4 中间帧。
- [~/workspace/earn-usd/twilio-hackathon/video/frames/clip5.jpg](sandbox://workspace/earn-usd/twilio-hackathon/video/frames/clip5.jpg) — 片段 5 中间帧。
- [~/workspace/earn-usd/twilio-hackathon/video/verify/t7.jpg](sandbox://workspace/earn-usd/twilio-hackathon/video/verify/t7.jpg) — 草稿视频抽帧验证：7 秒处。
- [~/workspace/earn-usd/twilio-hackathon/video/verify/t18.jpg](sandbox://workspace/earn-usd/twilio-hackathon/video/verify/t18.jpg) — 草稿视频抽帧验证：18 秒处。
- [~/workspace/earn-usd/twilio-hackathon/video/verify/t25.jpg](sandbox://workspace/earn-usd/twilio-hackathon/video/verify/t25.jpg) — 草稿视频抽帧验证：25 秒处。
- [~/workspace/earn-usd/twilio-hackathon/video/verify/t34.jpg](sandbox://workspace/earn-usd/twilio-hackathon/video/verify/t34.jpg) — 草稿视频抽帧验证：34 秒处。
- [~/workspace/earn-usd/twilio-hackathon/video/verify/t55.jpg](sandbox://workspace/earn-usd/twilio-hackathon/video/verify/t55.jpg) — 草稿视频抽帧验证：55 秒处。
- [~/workspace/earn-usd/twilio-hackathon/video/verify/t90.jpg](sandbox://workspace/earn-usd/twilio-hackathon/video/verify/t90.jpg) — 草稿视频抽帧验证：90 秒处。
- [~/workspace/earn-usd/twilio-hackathon/video/verify/t115.jpg](sandbox://workspace/earn-usd/twilio-hackathon/video/verify/t115.jpg) — 草稿视频抽帧验证：115 秒处。
- [~/workspace/earn-usd/twilio-hackathon/video/verify/t132.jpg](sandbox://workspace/earn-usd/twilio-hackathon/video/verify/t132.jpg) — 草稿视频抽帧验证：132 秒处。

### 2.9 Mallow 状态视频集（earn-usd/twilio-hackathon/mallow-states，2026-12-09 14:40 完成）

- [~/workspace/earn-usd/twilio-hackathon/mallow-states/README.md](sandbox://workspace/earn-usd/twilio-hackathon/mallow-states/README.md) — 状态视频集说明：格式、性别版本、15 种状态清单、切换方案、四端接入要点、有意偏差与待办。
- [~/workspace/earn-usd/twilio-hackathon/mallow-states/src/mallow.html](sandbox://workspace/earn-usd/twilio-hackathon/mallow-states/src/mallow.html) — 渲染源：Mallow SVG 角色页（取仓库 DollCompanion.vue 几何与配方）。
- [~/workspace/earn-usd/twilio-hackathon/mallow-states/src/render.py](sandbox://workspace/earn-usd/twilio-hackathon/mallow-states/src/render.py) — 渲染器：Playwright 逐帧截图约 3720 帧再编码（全量 30 段可复现）。
- [~/workspace/earn-usd/twilio-hackathon/mallow-states/idle-w.mp4](sandbox://workspace/earn-usd/twilio-hackathon/mallow-states/idle-w.mp4) — 待机 W 版，4.8s。
- [~/workspace/earn-usd/twilio-hackathon/mallow-states/idle-m.mp4](sandbox://workspace/earn-usd/twilio-hackathon/mallow-states/idle-m.mp4) — 待机 M 版，4.8s。
- [~/workspace/earn-usd/twilio-hackathon/mallow-states/listening-w.mp4](sandbox://workspace/earn-usd/twilio-hackathon/mallow-states/listening-w.mp4) — 倾听 W 版，3.6s。
- [~/workspace/earn-usd/twilio-hackathon/mallow-states/listening-m.mp4](sandbox://workspace/earn-usd/twilio-hackathon/mallow-states/listening-m.mp4) — 倾听 M 版，3.6s。
- [~/workspace/earn-usd/twilio-hackathon/mallow-states/thinking-w.mp4](sandbox://workspace/earn-usd/twilio-hackathon/mallow-states/thinking-w.mp4) — 思考 W 版，4.8s。
- [~/workspace/earn-usd/twilio-hackathon/mallow-states/thinking-m.mp4](sandbox://workspace/earn-usd/twilio-hackathon/mallow-states/thinking-m.mp4) — 思考 M 版，4.8s。
- [~/workspace/earn-usd/twilio-hackathon/mallow-states/working-w.mp4](sandbox://workspace/earn-usd/twilio-hackathon/mallow-states/working-w.mp4) — 工作中 W 版，4.8s。
- [~/workspace/earn-usd/twilio-hackathon/mallow-states/working-m.mp4](sandbox://workspace/earn-usd/twilio-hackathon/mallow-states/working-m.mp4) — 工作中 M 版，4.8s。
- [~/workspace/earn-usd/twilio-hackathon/mallow-states/done-w.mp4](sandbox://workspace/earn-usd/twilio-hackathon/mallow-states/done-w.mp4) — 完成 W 版，3.6s。
- [~/workspace/earn-usd/twilio-hackathon/mallow-states/done-m.mp4](sandbox://workspace/earn-usd/twilio-hackathon/mallow-states/done-m.mp4) — 完成 M 版，3.6s。
- [~/workspace/earn-usd/twilio-hackathon/mallow-states/error-w.mp4](sandbox://workspace/earn-usd/twilio-hackathon/mallow-states/error-w.mp4) — 出错 W 版，4.0s。
- [~/workspace/earn-usd/twilio-hackathon/mallow-states/error-m.mp4](sandbox://workspace/earn-usd/twilio-hackathon/mallow-states/error-m.mp4) — 出错 M 版，4.0s。
- [~/workspace/earn-usd/twilio-hackathon/mallow-states/celebrating-w.mp4](sandbox://workspace/earn-usd/twilio-hackathon/mallow-states/celebrating-w.mp4) — 庆祝 W 版，3.6s（hop 有意微调为 0.6s）。
- [~/workspace/earn-usd/twilio-hackathon/mallow-states/celebrating-m.mp4](sandbox://workspace/earn-usd/twilio-hackathon/mallow-states/celebrating-m.mp4) — 庆祝 M 版，3.6s。
- [~/workspace/earn-usd/twilio-hackathon/mallow-states/look-around-w.mp4](sandbox://workspace/earn-usd/twilio-hackathon/mallow-states/look-around-w.mp4) — 环顾 W 版，3.2s。
- [~/workspace/earn-usd/twilio-hackathon/mallow-states/look-around-m.mp4](sandbox://workspace/earn-usd/twilio-hackathon/mallow-states/look-around-m.mp4) — 环顾 M 版，3.2s。
- [~/workspace/earn-usd/twilio-hackathon/mallow-states/head-tilt-confused-w.mp4](sandbox://workspace/earn-usd/twilio-hackathon/mallow-states/head-tilt-confused-w.mp4) — 歪头疑惑 W 版，5.6s。
- [~/workspace/earn-usd/twilio-hackathon/mallow-states/head-tilt-confused-m.mp4](sandbox://workspace/earn-usd/twilio-hackathon/mallow-states/head-tilt-confused-m.mp4) — 歪头疑惑 M 版，5.6s。
- [~/workspace/earn-usd/twilio-hackathon/mallow-states/dozing-w.mp4](sandbox://workspace/earn-usd/twilio-hackathon/mallow-states/dozing-w.mp4) — 打盹 W 版，4.8s（无 Zzz 文字，有意省略）。
- [~/workspace/earn-usd/twilio-hackathon/mallow-states/dozing-m.mp4](sandbox://workspace/earn-usd/twilio-hackathon/mallow-states/dozing-m.mp4) — 打盹 M 版，4.8s。
- [~/workspace/earn-usd/twilio-hackathon/mallow-states/petted-squint-smile-w.mp4](sandbox://workspace/earn-usd/twilio-hackathon/mallow-states/petted-squint-smile-w.mp4) — 被摸眯眼笑 W 版，3.6s。
- [~/workspace/earn-usd/twilio-hackathon/mallow-states/petted-squint-smile-m.mp4](sandbox://workspace/earn-usd/twilio-hackathon/mallow-states/petted-squint-smile-m.mp4) — 被摸眯眼笑 M 版，3.6s。
- [~/workspace/earn-usd/twilio-hackathon/mallow-states/proud-bounce-w.mp4](sandbox://workspace/earn-usd/twilio-hackathon/mallow-states/proud-bounce-w.mp4) — 得意蹦跳 W 版，3.6s（bounce 有意微调为 0.9s，与 twinkle 同相）。
- [~/workspace/earn-usd/twilio-hackathon/mallow-states/proud-bounce-m.mp4](sandbox://workspace/earn-usd/twilio-hackathon/mallow-states/proud-bounce-m.mp4) — 得意蹦跳 M 版，3.6s。
- [~/workspace/earn-usd/twilio-hackathon/mallow-states/shy-w.mp4](sandbox://workspace/earn-usd/twilio-hackathon/mallow-states/shy-w.mp4) — 害羞 W 版，4.0s。
- [~/workspace/earn-usd/twilio-hackathon/mallow-states/shy-m.mp4](sandbox://workspace/earn-usd/twilio-hackathon/mallow-states/shy-m.mp4) — 害羞 M 版，4.0s。
- [~/workspace/earn-usd/twilio-hackathon/mallow-states/greeting-w.mp4](sandbox://workspace/earn-usd/twilio-hackathon/mallow-states/greeting-w.mp4) — 打招呼 W 版，3.6s。
- [~/workspace/earn-usd/twilio-hackathon/mallow-states/greeting-m.mp4](sandbox://workspace/earn-usd/twilio-hackathon/mallow-states/greeting-m.mp4) — 打招呼 M 版，3.6s。
- [~/workspace/earn-usd/twilio-hackathon/mallow-states/focused-listening-w.mp4](sandbox://workspace/earn-usd/twilio-hackathon/mallow-states/focused-listening-w.mp4) — 专注聆听 W 版，4.4s。
- [~/workspace/earn-usd/twilio-hackathon/mallow-states/focused-listening-m.mp4](sandbox://workspace/earn-usd/twilio-hackathon/mallow-states/focused-listening-m.mp4) — 专注聆听 M 版，4.4s。

### 2.10 调研笔记（research_notes）

- [~/workspace/research_notes/free-latest-ai-models-20261207-1022/report.md](sandbox://workspace/research_notes/free-latest-ai-models-20261207-1022/report.md) — 免费最新大模型调研报告（2026-12-07）：16 个免费渠道，首推 DeepSeek 官网、Gemini API 免费档、阿里云百炼；部分命名与额度存在来源冲突，使用前须以产品页面为准。
- [~/workspace/research_notes/free-latest-ai-models-20261207-1022/AGENTS.md](sandbox://workspace/research_notes/free-latest-ai-models-20261207-1022/AGENTS.md) — 免费模型调研工作区说明。
- [~/workspace/research_notes/free-latest-ai-models-20261207-1022/notes/china.md](sandbox://workspace/research_notes/free-latest-ai-models-20261207-1022/notes/china.md) — 免费模型调研笔记：中国渠道。
- [~/workspace/research_notes/free-latest-ai-models-20261207-1022/notes/us-aggregators.md](sandbox://workspace/research_notes/free-latest-ai-models-20261207-1022/notes/us-aggregators.md) — 免费模型调研笔记：美国渠道与聚合器。
- [~/workspace/research_notes/earn-usd-student-20261207-1034/report.md](sandbox://workspace/research_notes/earn-usd-student-20261207-1034/report.md) — 学生赚美金调研报告（2026-12-07）：GSoC/Kaggle、AI 训练、自由职业/赏金/微任务、AI 自动化方向四路来源汇总。
- [~/workspace/research_notes/earn-usd-student-20261207-1034/AGENTS.md](sandbox://workspace/research_notes/earn-usd-student-20261207-1034/AGENTS.md) — 学生赚美金调研工作区说明。
- [~/workspace/research_notes/earn-usd-student-20261207-1034/notes/source-01-gsoc-kaggle.md](sandbox://workspace/research_notes/earn-usd-student-20261207-1034/notes/source-01-gsoc-kaggle.md) — 调研来源笔记：GSoC 与 Kaggle。
- [~/workspace/research_notes/earn-usd-student-20261207-1034/notes/source-02-ai-training.md](sandbox://workspace/research_notes/earn-usd-student-20261207-1034/notes/source-02-ai-training.md) — 调研来源笔记：AI 训练任务。
- [~/workspace/research_notes/earn-usd-student-20261207-1034/notes/source-03-freelance-bounty-micro.md](sandbox://workspace/research_notes/earn-usd-student-20261207-1034/notes/source-03-freelance-bounty-micro.md) — 调研来源笔记：自由职业/赏金/微任务。
- [~/workspace/research_notes/earn-usd-student-20261207-1034/notes/source-04-ai-automation-direction.md](sandbox://workspace/research_notes/earn-usd-student-20261207-1034/notes/source-04-ai-automation-direction.md) — 调研来源笔记：AI 自动化方向。

### 2.11 本归档文件

- [~/workspace/marguerite-bca-2026-12-09/DIGEST.md](sandbox://workspace/marguerite-bca-2026-12-09/DIGEST.md) — 本文件：三天归档 DIGEST（2026-12-07 至 2026-12-09）+ 改进建议章节。

---

## 3. 改进建议

> 素材：审计报告 P0–P3（[~/workspace/marguerite-website-audit/audit-report-2026-12-08.md](sandbox://workspace/marguerite-website-audit/audit-report-2026-12-08.md)，2026-12-08 22:26–22:40 实测）+ 三天已知遗留问题 + 新建议。每条含现状、建议、优先级（P0 阻断/关键、P1 高、P2 中低）。凡官网未写明的信息写「未核实」。

### 3.1 App（工作台 / 移动端）

- **A1. Mallow 状态视频接入（替换 SVG 展示位）**
  - 现状：Mallow 状态视频集已完成（30 个 mp4，15 种状态 × M/W 两版，见 1.2），渲染器与切换方案（双 video 叠放 + 循环边界切换 + 400ms 交叉淡化）已在 [~/workspace/earn-usd/twilio-hackathon/mallow-states/README.md](sandbox://workspace/earn-usd/twilio-hackathon/mallow-states/README.md) 中定稿；App 内仍用 SVG 占位展示，视频尚未接入。
  - 建议：按 README「四端接入要点」把视频放 App 前端静态资源（如 `assets/mallow/`），替换 `MallowApp.tsx` / 聊天页的 SVG 占位；尺寸按原 168×208 区域等比缩放；`muted + playsinline + loop` 三属性齐全；切换只发生在循环边界（中性锚点），不要用 `video.src` 直接换源（会闪黑/停顿），也不要用 `display:none` 切换（会重排）。
  - 优先级：**P1**。

- **A2. Mallow 性别 M/W 切换开关**
  - 现状：性别版本已定（W 默认：长睫毛、腮红、小雏菊发夹；M：无睫毛、腮红减弱、琥珀小领结、平粗眉），设置键 `marguerite.mallow.gender`（默认 `w`）已定；但四端性别切换开关 UI 尚未接入（README 明确「待素材完成后在 App / 桌面端 / 官网 / 插件四端另行接入」）。
  - 建议：App 设置页加一个分段开关（女生版 / 男生版），写入本地设置后广播事件，各 Mallow 展示位监听后即时换装；离线可用，不上传；与现有本地养成键 `marguerite.mallow.growth.v1` 并列存放；切换性别走同一套 `setMallowState(state, gender)`，与切换状态完全相同的交叉淡化路径。
  - 优先级：**P1**。

- **A3. 模式换装视频版（薄荷耳机 / 墨蓝领结 / 围巾）**
  - 现状：状态视频集只有视频模式琥珀贝雷帽版；编程模式薄荷耳机版、办公模式墨蓝领结版、围巾版均待办（README：换装只改两处——`src/mallow.html` 里把 `.accessory-video` 换成对应配件组，并把配色变量换成 `modeTokens.coding` / `modeTokens.office` 的 doll 配色，再跑 `src/render.py` 即可；围巾版需新画配件组，不在规范源码内）。
  - 建议：先做薄荷耳机版与墨蓝领结版（重跑渲染器即可），与 App 三模式（视频/编程/办公）换装逻辑打通；围巾版作为封面同款彩蛋另排期；三版共用同一套状态机与切换方案，不另写切换逻辑。
  - 优先级：**P2**。

- **A4. Mallow Hotline 通话内状态联动（Twilio 比赛资产复用到 App）**
  - 现状：Mallow Hotline 骨架（FastAPI + Conversation Relay + 可插拔 LLM）已就绪，测试 20/20；但通话状态（倾听/思考/工作中/完成/出错/庆祝）与 Mallow 视频状态的映射只在 [~/workspace/earn-usd/twilio-hackathon/PLAN.md](sandbox://workspace/earn-usd/twilio-hackathon/PLAN.md) 里写了思路，未落地到 App。
  - 建议：App 内做一个「电话 + 画面」双通道演示位：左边真实通话（或录音回放），右边 Mallow 视频随通话状态变化（思考时转圈圈、解谜成功时蹦跳庆祝）；状态切换走 A1 的同一套循环边界切换；先用于 Twilio 演示视频 B/C 段画面，再沉淀为 App 常驻能力。
  - 优先级：**P2**（比赛截止 2027-01-26 前做完可直接用于提交视频）。

- **A5. 出包与签名缺口（App 安装包）**
  - 现状：审计 P3 指出安装包无代码签名（页面已明确提示，需手动校验 SHA-256）；出包方案缺口：Android/iOS 无出包配置（只有图标，无 Gradle/Xcode 工程，Android App 源码不在本仓库）；三份出包脚本里找不到签名命令（只有 -unsigned 载荷，签名流程待 Noah 确认）；缺 WiX 只能出 NSIS。工作台 1.1.0 打包脚本 `package_workbench.py` 已备好，但安装包尚未产出（须 Windows 本机完成）。
  - 建议：先定签名方案（证书采购/类型/保管，Noah 待定）再补 Android/iOS 出包配置；三表单里的代码签名安排（证书服务器绝对路径/指纹/到期日）填好后，下载页「未签名、请核对 SHA-256」提示保持不动，直到真正签发的安装包上架；出包前跑 [~/workspace/marguerite-windows-checklist.md](sandbox://workspace/marguerite-windows-checklist.md) 全量核对。
  - 优先级：**P1**（无签名不阻断内测，但阻断公开分发可信度）。

- **A6. 预置 MCP 目录缺口（App 出厂内置）**
  - 现状：2026-11-29 已知缺口——社交覆盖最弱，主流平台基本不开放自然发帖 MCP；美团外卖与饿了么没有面向个人的官方点餐 MCP；官方 Gmail MCP 只能读信、不能发信；三天内未推进。App 预置 MCP 要求：出厂即内置多类 MCP（社交、效率办公、邮箱、点餐外卖、打车出行，覆盖中国与美国主流服务），授权必须分服务、分权限、可撤销、范围明确。
  - 建议：先做「能力缺口诚实标注」：App 内对每个预置 MCP 标明真实可用范围（如 Gmail 只读），不伪造已授权状态；再按「中国优先、美国次之」补齐有官方 MCP 的服务，缺口服务走超脑扩展的用户版计划（本地回环 + 配对码）兜底。
  - 优先级：**P2**。

### 3.2 桌面端（Tauri）

- **D1. Mallow 状态视频接入桌宠与主窗口**
  - 现状：同 A1，视频集已完成未接入；桌面端要求：桌宠窗口与主窗口的 webview 资源替换 `DollCompanion.vue` 的展示位（SVG 逻辑与状态机不动，只换渲染层）；注意视频需 `muted` 才能自动播放；Mallow 桌宠默认开，尺寸 168×208 已定（2026-11-29 Noah 拍板）。
  - 建议：桌宠窗口先行接入（默认开、最显眼），主窗口随后；状态只接真实 Agent 事件（思考/工作/完成/出错），绝不伪造；养成数据全本地（键 `marguerite.mallow.growth.v1`），不上传；视频放桌宠窗口 webview 资源内，离线可用。
  - 优先级：**P1**。

- **D2. 性别切换开关（桌面端）**
  - 现状：同 A2，设置键已定，开关 UI 未接入。
  - 建议：桌面端设置页加分段开关（女生版 / 男生版），写入本地设置后广播事件，各 Mallow 展示位监听后即时换装；与 App、官网、插件共用同一键 `marguerite.mallow.gender`，四端行为一致。
  - 优先级：**P1**。

- **D3. Mallow Hotline 部署与真实通话验证（桌面端联动）**
  - 现状：Mallow Hotline 骨架已就绪（测试 20/20），但尚未部署到可供评委拨打的真实电话号码，也未完成真实通话验证；Twilio 试用账号不能用 Conversation Relay，必须升级为付费账号；$25 推广码须在 2026-12-20 前申请；提交截止 2027-01-26 09:00 北京时间；评审期 2027-02-04 至 02-16 电话与服务器须保持在线。
  - 建议：部署到香港服务器（nginx 反代 + TLS，Twilio 要求 `wss://`），Dockerfile 已备好；推广码到手后立即升级账号、买美国号码、第一次真实通话、调人设；演示视频 A 段（0:00–0:15）必须用横屏录制的真实通话替换占位卡；评审期做存活监控，推广码余额留足，01-25 前做一次完整演练；桌面端可做一个「Hotline 监控」小面板（号码在线状态、最近通话、服务器健康），复用超脑探针。
  - 优先级：**P0**（有硬截止：推广码申请 2026-12-20 前、提交 2027-01-26；错过即失去本场）。

- **D4. 演示视频杂音修复收尾**
  - 现状：演示视频草稿已完成（2:16、17.2MB），但杂音修复仍在进行中（`video/audio/clean/` 已有 12 个清理后 wav，尚未确认完成）；视频生成额度已用 5/6，片段直接复用勿重生成；YouTube 草稿上传已启动但截至 2026-12-09 14:41 尚无完成回报（未核实）。
  - 建议：先确认 clean 音频是否已替换进最终合成（`build.sh` 重新跑分段合成并抽帧/听音验证），再以不公开（unlisted）上传复核，最后补入真实通话、填好 5 个占位符后公开上传并提交 Devpost；不要用生成内容冒充真实通话。
  - 优先级：**P0**（与 D3 同属提交链路，截止 2027-01-26）。

- **D5. 超脑扩展用户版回传通道落地（桌面端 localhost 接收端）**
  - 现状：用户版扩展方案已定稿并放服务器根目录（[~/workspace/marguerite-superbrain/staging/user-plan/EXTENSION-USER-SOLUTION.md](sandbox://workspace/marguerite-superbrain/staging/user-plan/EXTENSION-USER-SOLUTION.md)）：回传主通道本地回环（桌面端 localhost 接收端 + 一次性配对码），局域网配对码补充，导出文件临时降级，经官网中转 v1 不做；但桌面端接收端尚未开发（本地智能体待读取方案施工）。
  - 建议：桌面端先实现 localhost 接收端 + 一次性配对码（最小可用），再补局域网配对码；配对码一次一用、过期作废；回传内容只含扩展采集的任务结果，不含其他站数据；与超脑扩展的 `web_accessible_resources` / `chrome.runtime.getURL` 引用方式对齐。
  - 优先级：**P1**。

- **D6. Windows 本机验证与出包（桌面 0.2.25）**
  - 现状：全量门禁之类的本地验证不用理、只管把项目做完是 Noah 2026-11-30 的决定；需要 Windows 本地跑的已写成清单（[~/workspace/marguerite-windows-checklist.md](sandbox://workspace/marguerite-windows-checklist.md)，约 65 分钟）；桌面 0.2.25 走 `scripts\package_full.cmd public` + `installer\build.ps1`，上传至 KLJyouth1/Marguerite-Releases 附下载链接；安装包尚未产出。
  - 建议：按清单一次性跑完 typecheck、单测、架构守卫、官网验证、全量门禁、出包核对；出包同时提供下载链接（Noah 要求今后产出 App 或桌面安装包必须同时提供下载链接）；签名流程待 Noah 确认（见 A5）。
  - 优先级：**P1**。

- **D7. 桌面端 Mallow 右键菜单与 ArkPanel 接线（2026-12-02 遗留）**
  - 现状：截至 2026-12-07 Noah 尚未回复开工：① Mallow 右键菜单在 168px 原生窗口外不可见（菜单横跨 174..362px，拟改窗内面板并补几何单测）；② ArkPanel 按钮未接线 + 10 条 blocker reasonKey 死 key（二选一接线或删键）。
  - 建议：等 Noah 回「开工」后再做；先做 ①（改窗内面板 + 几何单测），再做 ②（二选一接线或删键，不留死 key）；与 D1 视频接入同窗时注意 168×208 尺寸约束。
  - 优先级：**P2**（待 Noah 回复开工）。

### 3.3 官网（marguerite.gxggm.com）

- **W1. 接通唯一已上架模型的真实上游渠道（P0，审计第 1 项）**
  - 现状：后台「模型接入与上架」显示目录 6 个模型，仅 Marguerite M Lite「已上架」，其余 5 个为草稿；上游渠道 0 个，密钥库未启用（当时 GW_SECRET_KEY 未配置）；后台明确警告「1 个已上架模型没有可路由渠道——前台与网关调用会失败」；前台 pro.html 也只列出这 1 个模型且标注「未开放」。云端推理目前是「已上架、不可用」。仓库侧 P0-1 密钥库已修通（vault_ready 统一口径、缺密钥报 503），服务器 GW_SECRET_KEY 已补并重启验证通过；但真实上游渠道仍须 Noah 补，真实网关调用验收尚未做。
  - 建议：Noah 补真实上游渠道后做真实网关调用验收（不要只看管理台显示）；在上游接通前，前台保持「未开放」诚实标注，不要把不可用的模型标成可用；多模型切换与顾问模式（超脑已实现）接通后，Pro 页模型列表与后台目录保持一致。
  - 优先级：**P0**。

- **W2. 修通邮箱验证链路（P0，审计第 2 项）**
  - 现状：注册后点「发送验证邮件」提示「发送过于频繁，请 35 秒后再试」，但后台发送记录 0 条；模板页对 registration_verification 报变量校验失败（缺少 code、验证码等变量，400）；SMTP（smtp.exmail.qq.com:465）显示「配置已保存但尚未验证」。第二轮已修：465 改走 SMTP_SSL、投递留痕、找回口令模板映射 bug 修复，自测 35/35；但真实 SMTP 投递与端点验证尚未做（部署后验证未做）。
  - 建议：部署后做一次真实注册 → 收验证码 → 验证通过的端到端实测，并核对管理台发送记录（注意双表分裂根因：管理台读 `email_messages`，真实验证流写 `mt_email_deliveries` 且无管理端读它）；模板变量校验失败须在部署库上复核（疑部署库覆盖行缺 `{code}`）；服务器疑似仍沙箱模式 `MT_MAIL_MODE=sandbox`，须确认。
  - 优先级：**P0**。

- **W3. 配好微信支付并核查 AppID 串值（P0，审计第 3 项）**
  - 现状：后台「站点与支付」支付模式为 unconfigured：AppID 栏显示的值与管理员账号名相同（已定性为真的存错、非显示 bug），APIv3 密钥、商户证书路径、回调地址均为空；前台购买积分的「第三方直付」选项被禁用；订单均为 sandbox ¥0 试用订单。仓库侧已修通（保存前格式校验、空字段 = 保持原值、GET 回显 missing/issues、坏证书路径不再让构造崩溃、重复回调 mode 硬编码修正），但仍需 Noah 提供 6 项商户值（商户号、wx 开头 AppID、APIv3 密钥、商户证书私钥文件 + 序列号、回调地址、平台证书可选），填完重启后端并做真实小额测试支付。
  - 建议：Noah 提供 6 项值后做真实小额测试支付；另处理遗留：`main.py` 有第二套支付配置接口与 `extended.py` 并存、漏证书路径字段、无前端调用，补丁在 payments REPORT.md，待后续统一/废弃；支付宝/微信支付后续接入时，财务可视化接口已按公司主体设计（2026-11-30 Noah 定：主体是公司，有对公账户）。
  - 优先级：**P0**（收费链路未通则 Pro 订阅与 skillsHub 抽成无法落地）。

- **W4. GitHub 集成收尾：仓库权限已通，待真实调用验收**
  - 现状：保存 500 已解除（GW_SECRET_KEY 已补），Noah 23:07 点保存成功，`configured=true`、三项凭据齐全；安装已同步（installation_id 190489819，KLJyouth1，active）；权限已提到最高（仓库 43 项中 39 读写、2 只读、1 管理，全部仓库）；但 GitHub 集成代码（`01328b2` / 服务器 main `830d0b8`）仍不在 `muse-bridge` 上，推桥须 Noah 做；部署脚本三处在桥头不存在，`GW_SECRET_KEY` 一行是否作为新文件入库待 Noah 定。
  - 建议：Noah 推 `01328b2` 上桥后，在桥上回归验证保存接口；管理台做一次真实设备流登录 + OAuth 回调 + webhook 事件端到端验收；Single file 路径不预设（已定），由桌面端/手机端智能体在任务需要时自行决定。
  - 优先级：**P1**。

- **W5. 统一数据口径与顶栏会话状态（P1，审计第 5、6、7 项）**
  - 现状：首页曾称「约 3 万亿 token · 5 仓库 · 2000+ 版本」，与 field-notes 真实口径（300–600 亿、54 次提交）矛盾；第二轮已改为「约 400 亿 token（估算）」，删无来源「5 个大仓库 / 约 2000 个版本」，「85 秒」三处一致、02:15 在仓库找不到来源先不动；仪表盘「注册时间」持续空白、套餐边界多项 —/0 与 30 天试用 30 万 token 矛盾；新标签页初载会先闪现登录/注册表单，数秒后才变仪表盘；刷新后部分页显示已登录、部分页仍显示「登录/注册」。仓库数 69 vs 5 的定义须 Noah 确认，不得自编。
  - 建议：部署后跑完整 `check-website-claims.py`（[~/workspace/marguerite-website-fixes/data-dashboard/scripts/check-website-claims.py](sandbox://workspace/marguerite-website-fixes/data-dashboard/scripts/check-website-claims.py)）做口径回归；仪表盘注册时间空白与套餐边界 —/0 须在部署后实测复核；顶栏会话水合慢与登录状态不一致须真机验证（第二轮已修登录闪烁，但部署后验证未做）。
  - 优先级：**P1**。

- **W6. 修复导航大菜单首点不开（已知遗留，审计第 8 项的线上实测版）**
  - 现状：审计时导航菜单展开不稳定（单次点击有时不展开，需悬停 + 点击或等待才出现）；第二轮已修「导航菜单悬停就关」；但 2026-12-09 10:09 第 3 阶段部署后浏览器实测又发现线上导航大菜单第一次点不开、要点第二次才展开，疑似线上 nav.js 的问题，尚未修复。
  - 建议：以线上 `/var/www/marguerite/assets/nav/nav.js` 为准（不要用桥版覆盖，线上更新），定位首点无响应的原因（疑似首点只注册监听、次点才展开，或开场动画/浮层拦截了首点）；修后在浏览器实测首点展开、ESC 关闭、展开时底层不被误点；与 W8 的 10 个 diverged 文件合并一起验收。
  - 优先级：**P1**。

- **W7. 首页开场动画与「85 秒」标注（P1/P2，审计第 9、12 项）**
  - 现状：首页首次访问有全屏开场动画（黑场 +「Marguerite 开场动画」对话框），需手动点「跳过」才能看到首页，二次访问不再播放；第二轮已修开屏跳过按钮要等一秒；「85 秒卡点版」短片实际播放器总时长显示 02:15，与「85 秒」标注不一致，且为幻灯片式 Canvas 动画而非视频文件（首页 hero 的 4 段「视频」同样为轮播动画）。
  - 建议：开场动画保留（官网改版约束：不得替换视频开屏与官网视频素材，首页三支宣传视频必须保留），但首屏跳过按钮须立即响应；「85 秒」与 02:15 的不一致须核实真实时长后统一口径（02:15 在仓库找不到来源先不动，须以实际播放器为准）；Canvas 轮播动画不要标成「视频」，避免误导。
  - 优先级：**P2**。

- **W8. 逐文件合并其余 10 个 diverged 网站文件（第 3 阶段遗留）**
  - 现状：17 个网站文件只部署了 4 个（与桥基底一致）；其余 13 个未覆盖，其中 admin 三页已另走后端同步，剩下 10 个 diverged 文件待定：index.html、styles.css、account.html、login.html、docs.html、ecosystem.html、pro.html、assets/nav/nav.js、assets/nav/nav.css、assets/ecosystem/ecosystem.css。关键点：pro.html 线上独有内容 512 行（桥基底到新版只差 2 行，线上明显新得多）；index.html 线上有 2026-12-07 更新的文案与 notion.css 引用，桥版给改掉了。
  - 建议：逐文件三方比对（live 版 vs 桥基底 55c28b78 vs 桥新版 63f94810），保留线上独有内容（pro.html 512 行、index.html 2026-12-07 文案与 notion.css 引用），只合入桥的新改动；绝不整文件覆盖；合完后 curl + 浏览器实测（首页视频、开屏跳过、导航、登录页等）；不碰视频文件与页脚雏菊动效，不重启服务、不提交。
  - 优先级：**P1**。

- **W9. admin 静态页与后端管理台的双轨收敛**
  - 现状：三页（finance、guardian、settings）已同步到后端 `app/admin_static/`，其余 10 页同步后证实全是 590 字节跳转页（打开即跳 `/account/`），不是真正的功能页，桥上也没有真实版本；`index.html` 与 `login.html` 因后端已有更新版本而未覆盖；`governance.html` 线上不存在；三页导航指向的 analytics、announcements、audit、flags、orders 等同级管理页只在 `/var/www/marguerite/admin/`、不在后端目录，登录后点过去会 404（`index.html` 也一样）；线上验证仍须 Noah 用已登录会话打开三页确认；三表单入口在后端管理台 `admin.js` 的「内容与站点」区（siteinfo 视图），不在网站 `settings.html` 里。
  - 建议：短期：接受跳转页现状（导航点过去不再 404，但看不到 analytics、users 等功能页面，相关功能应在后端管理台或账户中心内），并在三页导航上诚实标注「功能在账户中心」；长期：二选一——要么在后端管理台内实现 analytics/users 等真实功能页，要么把网站 admin 三页的导航改指后端管理台对应视图；不要再让两套管理前端互相指空链接；nginx 把全部 `/admin` 请求代理到后端 127.0.0.1:18800 的既有路由行为不要轻易改，改则须全量回归。
  - 优先级：**P1**（短期标注）/**P2**（长期收敛）。

- **W10. 清理 superbrain_router 重复挂载与 ApiError 鉴权行为**
  - 现状：`superbrain_router` 重复挂载 2 次（Phase 1 已存在、非第 2 阶段引入），待清理；`ApiError` 只是普通 Exception，测试 app 缺 `app.state.settings` 时真实 `require_admin` 无鉴权抛 `ApiError(401)`，FastAPI 返回 500；advisor 测试已用替身鉴权绕过（20/20），产品代码未动；把 `ApiError` 转为标准 HTTPException 涉及鉴权行为，须 Noah 决定。
  - 建议：先清重复挂载（纯减法，重启验证路由数仍为 77、健康 200）；ApiError 转 HTTPException 单独立项，等 Noah 决定后再改，改后全量测试须保持 106/106 且真实鉴权失败返回 401 而非 500。
  - 优先级：**P1**（重复挂载）/**P2**（ApiError，等 Noah 定）。

- **W11. 确认 postgres_verify.py 删除意图与服务器未提交改动去留**
  - 现状：`multitenant/postgres_verify.py`（133 行）在服务器本地处于已删除状态，第 2 阶段未动它；是否是有意删除仍待 Noah 确认，若非有意 HEAD 里还有、能恢复；服务器工作树另有未提交改动（`app/config.py`、`app/main.py` 已改，`app/security_console_api.py` 未跟踪；`billing/admin_api.py` 与 `extended.py` 的沙箱支付密钥移除已保留）。
  - 建议：Noah 确认删除意图后，要么恢复文件、要么把删除提交入账；未提交改动逐项定去留并登记，避免下次移植时再次出现「git status 读数不一致」；`.env` 创建后一度消失又恢复、原因不明，若再消失须进一步排查（服务未受影响，`/etc` 文件始终提供密钥）。
  - 优先级：**P1**。

- **W12. 扩展图标换雏菊 logo 并重新打包**
  - 现状：5 张扩展图标 PNG 因推送工具不读二进制文件而排除在提交 63f94810 之外；超脑扩展 zip 图标仍是 WXT 模板默认图，须换雏菊 logo 后重新打包并重新登记哈希；Noah 已提供多尺寸 PNG、`icon.icns`、`icon.ico` 与横版 SVG Logo 文件（GitHub App Logo 已用 1024×1024 菊花图）。
  - 建议：用 Noah 提供的雏菊 logo 替换扩展 5 尺寸图标（16/32/48/96/128），重新打包 zip、重新登记 SHA-256，同步更新 `DISTRIBUTION.md` 与推送清单；GitHub App Logo 与扩展图标用同一套雏菊视觉，保持品牌一致。
  - 优先级：**P2**。

- **W13. 生态供给与宣传口径对齐（P2，审计第 11 项）**
  - 现状：生态市场仅 4 件商品、仅 2 个类型，与首页「十类能力」不符；作品卡片均为渐变占位图、无真实缩略图；3D 作品墙为 Canvas 渲染。
  - 建议：短期把首页「十类能力」改为与实际供给一致的口径（或标注「陆续上架」），不要用占位图冒充真实商品图；长期按 2026-11-30 生态闭环定稿推进：冷启动靠 20–30 个精品种子内容，skillsHub 市场抽成（平台 10–15%，创作者拿大头），Pro 订阅卖便利；服务器能不买就不买。
  - 优先级：**P2**。

- **W14. 页脚补 ICP / 版权 / 联系方式与安防风险榜去噪（P2/P3，审计第 14、15、16 项）**
  - 现状：页脚缺失 ICP 备案、版权信息、联系方式及隐私/条款直达链接（协议只在 legal.html 内）；三表单（ICP、联系方式、代码签名）已做成后台表单，Noah 以后自己填，表单出厂全空、未填不显示假值；安防态势 24 小时拒绝/锁定 131 次，风险 IP Top1 为 127.0.0.1（56 次，疑似本机探测被计入风险榜）；仪表盘标题截断邮箱为「audit-test-202…」，同步时间戳不自动刷新；pro 页 Token 包（¥9–¥2,999）全部为「预约开通」而非直接购买；文档页公开承认核心测试 7 项失败、pyengine 5 项失败；后台多处表单预填示例值（上游 https://upstream.example/v1、目标 203.0.113.10、ops-alice 等），存在误保存风险。
  - 建议：Noah 填好三表单后，页脚只显示已填内容（前台 nav.js 追加的独立 IIFE 已实现，未填或接口失败不插入任何内容）；127.0.0.1 回环/内网/链路本地排除出风险榜（超脑防御已定此规则，待部署验证）；示例占位值已在第二轮清理，部署后复核无残留；仪表盘标题截断与时间戳刷新、Token 包预约开通、文档页 FAIL 公示保持诚实标注，不造假。
  - 优先级：**P2**。

- **W15. BCA 归档页面（新建议：把归档本身做成官网能力）**
  - 现状：三天归档只存在于本地工作区（本文件 [~/workspace/marguerite-bca-2026-12-09/DIGEST.md](sandbox://workspace/marguerite-bca-2026-12-09/DIGEST.md)），官网没有对应的归档/进度公开页；field-notes 页已有 6 篇复盘，明确「61 项尚未完成清洁复跑，本页不宣称全绿」，与归档的诚实口径一致；但归档的决策/里程碑/待办结构未上站。
  - 建议：在官网 field-notes 或 docs 下加一个「归档 / DIGEST」页，按周/按事件发布结构化归档（决策、里程碑、待办三类，带日期与来源链接），复用本文件的结构；内容只写已核实事实，未核实写「未核实」，不编造；敏感信息（密钥、token、密码、未公开的商户值）绝不上站；先上站内静态版，再接超脑证据库的哈希链（证据热数据 180 天）做可验证归档。
  - 优先级：**P2**。

- **W16. WAF 与超脑部署后验收（新建议：把影子期变成可度量的门）**
  - 现状：WAF 影子模式 14 天、误报率 <0.1%、关键端点（登录、支付回调、管理台保存、GitHub webhook）近 7 天零误报、影子期累计被检请求 ≥10,000 次才可切 enforce，且切 enforce 须 Noah 审批；规则版本化、改规则要审批；但真实探针/调度、Coraza 安装、后端 API 联调、真实 Chrome 加载、真实模型调用与 SMTP 投递均未验证，多处存储仍是进程内存态，落库 SQLite 须接线时做。
  - 建议：部署后按各路 REPORT.md / INTEGRATION.md 逐项验收并登记（探针、调度、Coraza、扩展联调、真实登录流量接入）；影子期每日出一份误报率简报（近 7 天滚动），达标前不切 enforce；内存态存储在接线时落库 SQLite，避免重启丢证据；CrowdSec 社区共享保持关闭（已定）。
  - 优先级：**P1**（部署后验收）/**P0**（切 enforce 前必须达标 + Noah 审批，缺一不可）。

- **W17. Mallow Hotline 官网落点（新建议：比赛资产沉淀为官网常驻能力）**
  - 现状：Mallow Hotline 是为 Twilio 比赛做的独立骨架（FastAPI + Conversation Relay），与官网主站是两套部署；比赛评审期（2027-02-04 至 02-16）电话与服务器须保持在线；演示视频与提交材料已备好 5 份。
  - 建议：比赛结束后把 Hotline 沉淀为官网「打电话给 Mallow」常驻入口（号码复用美国号码，LLM 默认 DeepSeek 可换 Qwen/OpenAI）；官网加一个 Hotline 介绍页（拨打方式、Mallow 会什么/不会什么、DTMF 菜单 1 故事/2 解谜/3 雏菊签/0 道别），与 A4 的 App 双通道演示共用同一套状态映射；通话录音与 remember_fact 只存本通电话内，挂断即清，不收集敏感个人信息。
  - 优先级：**P2**（比赛结束后再做，不挤占提交链路）。

---

## 来源清单

- [~/MEMORY.md](sandbox://workspace/MEMORY.md) — 长期记忆（截至 2026-12-09 14:41 读取；注：归档编写期间 MEMORY.md 有一次外部编辑，仅删除一行 Commitments，不影响本归档事实）。
- [~/memory/2026-12-07.md](sandbox://workspace/memory/2026-12-07.md) — 2026-12-07 对话要点与核实摘录。
- [~/memory/2026-12-08.md](sandbox://workspace/memory/2026-12-08.md) — 2026-12-08 对话要点与核实摘录。
- [~/memory/2026-12-09.md](sandbox://workspace/memory/2026-12-09.md) — 2026-12-09 对话要点与核实摘录（截至 14:03 整理 + 后续更新）。
- [~/workspace/marguerite-website-audit/audit-report-2026-12-08.md](sandbox://workspace/marguerite-website-audit/audit-report-2026-12-08.md) — 网站审计 P0–P3（实测 2026-12-08 22:26–22:40 CST）。
- [~/workspace/earn-usd/competitions-2026-12-09.md](sandbox://workspace/earn-usd/competitions-2026-12-09.md) — 比赛清单（调研 2026-12-09 11:43）。
- [~/workspace/earn-usd/earn-opportunities-2026-12-09.md](sandbox://workspace/earn-usd/earn-opportunities-2026-12-09.md) — 赚钱路子清单（调研 2026-12-09 11:44）。
- [~/workspace/earn-usd/twilio-hackathon/PLAN.md](sandbox://workspace/earn-usd/twilio-hackathon/PLAN.md) — Twilio 项目方案。
- [~/workspace/earn-usd/twilio-hackathon/RULES-VERIFIED.md](sandbox://workspace/earn-usd/twilio-hackathon/RULES-VERIFIED.md) — Twilio 规则核实（2026-12-09 13:15 CST）。
- [~/workspace/earn-usd/twilio-hackathon/SUBMISSION-CHECKLIST.md](sandbox://workspace/earn-usd/twilio-hackathon/SUBMISSION-CHECKLIST.md) — Twilio 提交清单。
- [~/workspace/earn-usd/twilio-hackathon/submission/submission-texts.md](sandbox://workspace/earn-usd/twilio-hackathon/submission/submission-texts.md) — Twilio 提交英文文案。
- [~/workspace/marguerite-port-plan-2026-12-09/PORT-PLAN.md](sandbox://workspace/marguerite-port-plan-2026-12-09/PORT-PLAN.md) — 移植方案（2026-12-09 01:29）。
- [~/workspace/earn-usd/twilio-hackathon/mallow-states/README.md](sandbox://workspace/earn-usd/twilio-hackathon/mallow-states/README.md) — Mallow 状态视频集说明（完成 2026-12-09 14:40）。
- 本地清点：`find ~/workspace -type f -newermt "2026-12-07" ! -newermt "2026-12-10"`（排除 `.venv`、`__pycache__`、`.git`、`node_modules`），原始命中 30,370 个文件，执行于 2026-12-09 14:41。

## 未核实事项汇总（官网/官方未写明，不编造）

- YouTube 草稿视频是否已上传完成、视频链接是什么：截至 2026-12-09 14:41 尚无上传完成回报——**未核实**。
- Twilio 账号是否已注册、是否已升级、$25 推广码是否已申请、美国号码是否已购买：截至 2026-12-09 14:41 无完成证据——**未核实**（Devpost 加入比赛已完成，2026-12-09 13:27）。
- 演示视频杂音修复是否已完成：进行中——**未核实**完成状态。
- 领奖方式（PayPal / 银行电汇等）Twilio 官网没写明——**未核实**（RULES-VERIFIED.md 原文）。
- Imagine Cup 官网截止写 CST、时区未核实；Where the Wild Features Are 免费与否未核实；部分比赛领奖细节未核实——见 [~/workspace/earn-usd/competitions-2026-12-09.md](sandbox://workspace/earn-usd/competitions-2026-12-09.md) 原文标注。
- 桂林信息科技学院的学生邮箱格式未查到——**未核实**，须问学校信息中心或辅导员。
- Noah 的公司注册时间是否在 2024-11-02 之后（Imagine Cup 主体要求）：**未核实**。
- PayPal 中国提现手续费：以 PayPal 中国官网为准，本文不写具体数字——**未核实**为固定值。

---

## 2026-12-09 14:44 — Noah 反馈：状态视频风格不对，按 Muse 头像重做（附本次上传图片与文字）

### Noah 原话

> “我对你生成的状态视频不满意，而且根本和比赛那个Mallow Hotline视频的Mallow形象天差地别，你参考muse的来，并更新三天归档文件，包含这次我上传的图片和文字，并给我一个md文件下载链接”

### 本次上传的图片（6 张，存于 uploads/2026-12-09-1444/）

1. [095AB66F-3881-4BDC-A416-45154D6BAFAD.png](sandbox://workspace/marguerite-bca-2026-12-09/uploads/2026-12-09-1444/095AB66F-3881-4BDC-A416-45154D6BAFAD.png) — Muse 头像：奶油色毛绒娃娃，戴耳机、面前一台笔记本电脑，纯黑圆形背景，下方“Muse / 正在回复”。**这就是 Mallow 应该有的样子**：毛绒 3D 质感，耳机是标志性配件。
2. [05555E63-8163-4950-9CEC-310E478999B3.png](sandbox://workspace/marguerite-bca-2026-12-09/uploads/2026-12-09-1444/05555E63-8163-4950-9CEC-310E478999B3.png) — 手机端 Muse 对话截图：显示 mallow-states 文件夹与状态视频交付消息。
3. [912D9DD6-D94A-4441-964C-160D06F22D42.png](sandbox://workspace/marguerite-bca-2026-12-09/uploads/2026-12-09-1444/912D9DD6-D94A-4441-964C-160D06F22D42.png) — Muse 桌面端宽屏截图：左侧对话（含状态视频交付全文）、右侧 Muse 个人资料（毛绒 Mallow 头像）与今日任务列表（含“添加 M 或 W 性别 Mallow 选项”“整理项目资料并部署官网”等）。
4. [6F5532DC-5E0A-4C65-970E-C63534B2BE72.png](sandbox://workspace/marguerite-bca-2026-12-09/uploads/2026-12-09-1444/6F5532DC-5E0A-4C65-970E-C63534B2BE72.png) — Muse 个人资料页截图：毛绒 Mallow 头像 + GitHub 审批卡——“允许Muse在你的 GitHub 账户中执行此操作？你的助手 wants to 创建公开的 GitHub 仓库 KLJyouth1/mallow-hotline，用于提交 Twilio 比赛项目骨架”，待 Noah 点“允许”。
5. [0A378A9E-02F0-48A5-93C2-60AB49292ECB.png](sandbox://workspace/marguerite-bca-2026-12-09/uploads/2026-12-09-1444/0A378A9E-02F0-48A5-93C2-60AB49292ECB.png) — Muse 个人资料页截图：毛绒 Mallow 全身照（戴耳机、站立、无笔记本电脑），下方任务列表。
6. [D1EF89F6-9497-4DB1-99FE-35DD9EBB5184.png](sandbox://workspace/marguerite-bca-2026-12-09/uploads/2026-12-09-1444/D1EF89F6-9497-4DB1-99FE-35DD9EBB5184.png) — YouTube Studio 视频详情页截图：Mallow Hotline 草稿视频（draft-video.mp4，2:17，不公开列出，链接 https://youtu.be/y7ZoALZrYTg），标题与英文简介已设。

### 纠正记录

- 旧版 30 个状态视频（`mallow-states/`，取 DollCompanion.vue 的 SVG 几何程序化渲染）是扁平矢量风，与 Mallow Hotline 视频里的毛绒 3D Mallow 完全不是一个形象，Noah 不满意，**已作废，不再使用**。
- 正确参照：Muse 头像（毛绒质感、戴耳机、可带笔记本电脑）与 Mallow Hotline 演示视频里的 Mallow。
- 重做进行中：按头像风格重制 15 种状态 × M/W 两版，输出到 `mallow-states-v2/`；M/W 区分与设置键（`marguerite.mallow.gender`，默认 `w`）不变；切换方案（双 video + 循环边界 + 400ms 交叉淡化）不变。

### 待 Noah 处理的两件事（2026-12-09 14:44）

1. **GitHub 公开仓库建库被 GitHub 403 拦下**：连接器用的 GitHub App token 没有创建个人仓库的权限，点审批卡上的“允许”也解决不了。需要 Noah 本人在 [github.com/new](https://github.com/new) 新建公开仓库 `KLJyouth1/mallow-hotline`（Public，不勾选初始化文件），建好后说一声，本地已就绪（提交 `af1fd46`，24 个文件，remote 已设），我直接推上去。
2. **BCA 页面与素材部署到服务器需要 OrcaTerm 会话**：浏览器端没有 SSH，须 Noah 自己登录主机后按 DEPLOY.md 执行（先备份、再传文件、再验证）。

---

## 2026-12-09 14:58 — 演示视频已替换为修好杂音的版本

- 修好版 draft-video.mp4（16.9MB，停顿底噪 -60.0→-67.7 dBFS）已作为新视频上传 YouTube，不公开列出：https://www.youtube.com/watch?v=IJf_rg9p1DE（视频 ID IJf_rg9p1DE），已验证可播放、无版权问题。
- 旧版 y7ZoALZrYTg（有杂音）已永久删除，旧链接现显示“视频无法播放 — 此视频已上传者移除”。
- bca.html（3 处）与 DEPLOY.md 的视频链接已同步换成新 ID；本文件 14:44 节第 6 张截图的描述仍写旧链接，因为截图本身拍的就是旧版详情页，属历史记录。
- 提醒：最终提交用的必须是公开版视频；当前新版仍是不公开列出，等真实通话段拼入后再传公开版。

---

## 2026-12-09 15:04–15:08 — 官网 UI/UX 验收（只读，未改任何文件）

任务：Noah 指定 Muse 担任视觉与交互验收者，对官网做 UI/UX 验收，只输出问题清单，不改文件。按 Noah 纠正：只做官网与服务器相关，桌面端安装包与 APP 不测（列入未覆盖）。

方法：浏览器只读巡查首页、/download.html、/login.html、/account/、/mcp.html（视口 1541×855；未登录、未提交表单）。证据：6 份页面 PDF 截图，路径见文末。

### 通过的诚实文案核查

- /account/ 未登录诚实显示“未登录。……请先登录”，订单区“当前没有订单”，未伪造在线状态。
- /login.html 明确写“本页不保存密码、不做假登录”。
- /download.html 明确写“安装包未做代码签名。……Windows 可能会提示‘未知发布者’”，未声称已签名。
- /api/health 200（复核见问题 3 备注）。
- 首页“累计约 3 万亿 token”附口径“全站累计，不是实时接口读数”，未声称实时。

### 问题清单（8 条）

1. 首页 / 导航 mega-menu / **P1**：点一次顶部“01 产品”不展开，aria-expanded 仍为 false、[collapsed]；点第二次才变为 true、[expanded] 并展开“分类目录”面板。已知问题仍存在。
2. API / /api/site-info 与 /api/version / **P0**：公网 GET 两处均返回 nginx 404 页面（“404 Not Found / nginx/1.24.0 (Ubuntu)”），无 JSON、无站点信息/版本号。Muse 15:09 用 curl 独立复核确认：/api/site-info 404、/api/version 404；而后端本机 127.0.0.1:18800 在移植 Phase 1/2 曾验过 /api/site-info 200——说明 nginx 未把这两条代理到后端。三表单公网 GET 与页脚 ICP/联系方式渲染因此取不到数据。
3. API / /api/health / **P2（存疑）**：QA 报告称返回 `"version":"unknown"`；但 Muse 15:09 复核返回 `{"status":"ok","version":"1.0.0","db":"ok","time":"2026-12-09T15:09:10+08:00","mail":{"mode":"smtp","mode_valid":true,"ready":true,"delivers_mail":true}}`，版本是 1.0.0。两次结果不一致，结论待再确认，不作定论。
4. /download.html / 文件大小自相矛盾 / **P2**：顶部写“体积约 500 MB (523,799,843 字节)”（≈499.6 MiB）；NSIS 卡片写“502 MB，487.1 MiB”——487.1 MiB 换算为 510.7 MB，不是 502 MB；MSI 卡片写“500 MB，485.7 MiB”——485.7 MiB 换算为 509.3 MB，不是 500 MB。同一文件三处数字互相不一致。另：Noah 任务简报里写的安装包是 505 MB（exe）与 596 MB（msi），与页面的约 500 MB 也不一致。
5. /mcp.html / 品牌不一致 / **P2**：页头无雏菊 logo 图片（本页 HTML 图片 0 张），仅为橙色圆点 + “Marguerite”文字；配色为橙色（按钮、标题高亮），与首页/下载/登录/账户页的蓝白雏菊品牌完全不同；页脚仅为“© Marguerite · MCP”，无首页式页脚与页脚雏菊效果。
6. /mcp.html / 配置示例不可直接复制使用 / **P2**：接入配置示例三处写 `"url": "https://<你的官网域名>/api/mcp"`（另两处为同占位域名与 `https://<你的官网域名>/mcp`），是占位域名而非本站实际域名 marguerite.gxggm.com；直接复制会失败。
7. /mcp.html / 标题断行 / **P3**：1541px 宽视口下 H1“把真实行情与可复核的研究交给智能体。”被断为三行，其中“智”与“能体”分在两行（“交给智 / 能体。”），词语被拆散。
8. 首页 / 键盘焦点指示不清晰 / **P3**：按 Home 回顶部再按 Tab 3 次，焦点顺序可前进（首个为“跳到正文”链接），但焦点轮廓极淡、位置难以辨认。另：首页滚动到底部未在 DOM 中找到“我的开发故事”独立区块（仅在页脚导航见到“案例与开发史”链接），列为 P3 待确认。

### 未覆盖

- 响应式 390 / 768 / 1024 / 1440 / 1920：浏览器工具无调整视口宽度的功能，全部观察均在 1541×855 下进行；各宽度下的横向溢出、文字裁切、元素重叠、导航断裂、卡片破版均未测试。
- 对比度精确比值：未能取得样式表源码（尝试 /assets/css/site.css 与 /assets/css/main.css 均返回 404），无法逐项取前景/背景色值计算 4.5:1 / 3:1；仅目测深色底上的浅灰蓝小字（如页脚说明文字）偏淡，疑似偏低，无精确比值证据。
- Reduced motion：无减动效模拟功能；样式表路径未确认，无法检查 prefers-reduced-motion 处理；开场动画、页脚雏菊效果、轮播与悬停动画在减动效下是否停止/减弱均未验证。
- 样式表源码检查：未覆盖（同上）。
- 安装包下载链接的 HTTP 200 与实际文件大小：链接 href 均存在（NSIS：/releases/Marguerite-Setup-v1.0.0.exe；MSI：/releases/Marguerite-v1.0.0.msi；APK：/releases/MargueritePhone-2.0.0.apk；另有 SHA256SUMS.txt），但按任务范围不测试安装包，且未下载验证 200 与大小；问题 4 仅为页面内文字数字自相矛盾。
- 开场视频 splash 与跳过按钮：重新加载首页后未出现阻塞式开场遮罩/跳过按钮，仅见 hero 背景轮播（“正在播放：品牌片 1/4”，含“暂停背景”按钮）；首次访问的 splash 是否出现、跳过按钮是否可用未复现。
- 触摸目标 44px、最小字号逐项测量、Tab 遍历全部链接/按钮：仅抽查首页前 3 次 Tab；移动宽度下的触摸目标因无 390/768 视口而未测量。
- API 失败时的真实错误展示、断网/接口异常状态：未模拟任何 outage，仅观察到 /api/site-info 与 /api/version 本身返回 nginx 404（问题 2）。
- 管理控制台：按任务范围未测试。
- 登录/注册提交、账户内操作：按只读要求未提交任何表单，未测试登录后状态。
- 桌面端安装包、APP：按 Noah 纠正，本次不测。

### 截图证据（页面 PDF）

- f1 首页：[browser-page-20261209T070606.069262038Z-0.pdf](sandbox://workspace/.hatch-browser/outputs/browser-task:458db5dc-dfbb-5c97-81db-1910a7d797aa/browser-page-20261209T070606.069262038Z-0.pdf)（问题 1、8）
- f2 mcp.html：[browser-page-20261209T070732.835773031Z-1.pdf](sandbox://workspace/.hatch-browser/outputs/browser-task:458db5dc-dfbb-5c97-81db-1910a7d797aa/browser-page-20261209T070732.835773031Z-1.pdf)（问题 5、7）
- f3 download.html：[browser-page-20261209T070739.704677042Z-2.pdf](sandbox://workspace/.hatch-browser/outputs/browser-task:458db5dc-dfbb-5c97-81db-1910a7d797aa/browser-page-20261209T070739.704677042Z-2.pdf)（问题 4）
- f4：[browser-page-20261209T070747.488903563Z-3.pdf](sandbox://workspace/.hatch-browser/outputs/browser-task:458db5dc-dfbb-5c97-81db-1910a7d797aa/browser-page-20261209T070747.488903563Z-3.pdf)（报告未标明对应页，疑似 login/account 页）
- f5 site-info 404：[browser-page-20261209T070757.906369180Z-4.pdf](sandbox://workspace/.hatch-browser/outputs/browser-task:458db5dc-dfbb-5c97-81db-1910a7d797aa/browser-page-20261209T070757.906369180Z-4.pdf)（问题 2）
- f6 mcp.html 下部：[browser-page-20261209T070819.972311640Z-5.pdf](sandbox://workspace/.hatch-browser/outputs/browser-task:458db5dc-dfbb-5c97-81db-1910a7d797aa/browser-page-20261209T070819.972311640Z-5.pdf)（问题 6）

---

## 2026-12-09 15:04 — Mallow 状态视频 v2 交付与否决（最新状态）

- v2 交付：[mallow-states-v2/](sandbox://workspace/earn-usd/twilio-hackathon/mallow-states-v2/)（51MB，30 个 mp4：15 种状态 × M/W 两版），以 Muse 头像为基准图像编辑 20 张静态图再 ffmpeg 做成无缝循环，未用 AI 视频额度；1080×1080、无音频、纯黑背景。样本：[待机 W](sandbox://workspace/earn-usd/twilio-hackathon/mallow-states-v2/idle-w.mp4)、[打招呼 M](sandbox://workspace/earn-usd/twilio-hackathon/mallow-states-v2/greeting-m.mp4)、[出错 W](sandbox://workspace/earn-usd/twilio-hackathon/mallow-states-v2/error-w.mp4)；说明：[README.md](sandbox://workspace/earn-usd/twilio-hackathon/mallow-states-v2/README.md)。
- v2 诚实说明：动作是 2D 变换（起伏/摇摆/缩放/跳跃），表情在循环内不变；本批无眨眼（v1 有 40% 相位眨眼，v2 需另做闭眼图，列为 v2.1）；无围巾；薄荷耳机与墨蓝领结换装版未做；四端性别切换开关 UI 待接。
- **2026-12-09 15:06 Noah 否决 v2**：(1) 头像只是参考，v2 却把 Mallow 直接画成了 Muse（耳机+笔记本电脑是 Muse 的，不是 Mallow 的）；(2) 仍是 2D 静态图变换，非真 3D 动效。正确形象是封面/视频里的 Mallow（奶油色圆娃娃、琥珀贝雷帽、琥珀围巾、弯弯笑眼、腮红、雏菊与山间小屋），参考图为商业计划书封面：[thumbnail.png](sandbox://workspace/earn-usd/twilio-hackathon/submission/thumbnail.png)。
- v3 待 Noah 确认理解后再动手：以封面/视频帧为第一帧图生视频做真动效，分批（每消息 6 段上限），核心 7 态先行；M/W 两版、纯黑背景、无缝循环、设置键 `marguerite.mallow.gender`（默认 `w`）不变。v1 旧版保留未动。
- 演示视频最新链接（修好杂音版，不公开列出）：https://www.youtube.com/watch?v=IJf_rg9p1DE；旧版 y7ZoALZrYTg 已删除。
- BCA 页面草稿：[bca.html](sandbox://workspace/marguerite-bca-2026-12-09/bca.html)（视频嵌入已换成新 ID），部署待 OrcaTerm（Noah 自己登录）；公开仓库待 Noah 在 github.com/new 自建 KLJyouth1/mallow-hotline 后推送。

---

## 2026-12-09 16:39 — Mallow 状态视频 v3 第一批完成并已推到服务器

- v3 第一批已交付并经 Noah 验收：待机、庆祝、打招呼 × M/W 两版，共 6 段，均为 1080×1080、24fps、无音频，时长 3.5–4.3 秒。做法：4 张中性首帧（全身/半身 × M/W，纯黑背景）+ 图生视频真动效，ffmpeg 剪成 3–6 秒循环；角色为封面版 Mallow（贝雷帽、围巾，无耳机无笔记本）；首帧与中间帧动作量已测、为真动效；四角纯黑；循环做了接缝扫描加 0.5 秒交叉淡化。本地目录：[mallow-states-v3/](sandbox://workspace/earn-usd/twilio-hackathon/mallow-states-v3/)，说明：[README.md](sandbox://workspace/earn-usd/twilio-hackathon/mallow-states-v3/README.md)。
- 服务器链接（2026-12-09 16:39 实测全部 HTTP 200，大小与本地逐字节一致）：
  - 待机 W：https://marguerite.gxggm.com/assets/mallow/states-v3/idle-w.mp4（725,332 字节，半身，3.5 秒）
  - 待机 M：https://marguerite.gxggm.com/assets/mallow/states-v3/idle-m.mp4（547,734 字节，半身，3.5 秒）
  - 庆祝 W：https://marguerite.gxggm.com/assets/mallow/states-v3/celebrate-w.mp4（1,467,898 字节，全身，4.3 秒）
  - 庆祝 M：https://marguerite.gxggm.com/assets/mallow/states-v3/celebrate-m.mp4（1,032,559 字节，全身，3.5 秒）
  - 打招呼 W：https://marguerite.gxggm.com/assets/mallow/states-v3/greeting-w.mp4（817,647 字节，全身，3.5 秒）
  - 打招呼 M：https://marguerite.gxggm.com/assets/mallow/states-v3/greeting-m.mp4（757,059 字节，全身，4.3 秒）
  - 说明：https://marguerite.gxggm.com/assets/mallow/states-v3/README.md（5,275 字节）
  - 服务器路径：/var/www/marguerite/assets/mallow/states-v3/；本地备份：[idle-w.mp4](sandbox://workspace/earn-usd/twilio-hackathon/mallow-states-v3/idle-w.mp4)、[idle-m.mp4](sandbox://workspace/earn-usd/twilio-hackathon/mallow-states-v3/idle-m.mp4)、[celebrate-w.mp4](sandbox://workspace/earn-usd/twilio-hackathon/mallow-states-v3/celebrate-w.mp4)、[celebrate-m.mp4](sandbox://workspace/earn-usd/twilio-hackathon/mallow-states-v3/celebrate-m.mp4)、[greeting-w.mp4](sandbox://workspace/earn-usd/twilio-hackathon/mallow-states-v3/greeting-w.mp4)、[greeting-m.mp4](sandbox://workspace/earn-usd/twilio-hackathon/mallow-states-v3/greeting-m.mp4)。
- 推送过程：目录由浏览器任务在服务器上建好；云端浏览器因无腾讯云账号登录一度卡住（保险库里只有主机 root 登录，不适用 OrcaTerm 邮箱登录页）；Noah 亲自在浏览器里用腾讯云账号登录 OrcaTerm 后，7 个文件经 SFTP 全部传完，终端 ls -la 核对无误。服务器主机登录（root）已存入保险库，供终端登录提示使用；腾讯云账号未存入保险库，下次云端浏览器推送仍需 Noah 自己登录。
- v3 诚实说明：待机 W 动作很轻（呼吸很柔），如需更明显下一批加强；AI 视频角色有轻微漂移（大小/位置略有变化），表情在循环内基本不变；greeting-w 的 AI 原片约 9.8 秒处淡黑，成品窗口已排除该段；中途修掉一个处理 bug（ffmpeg overlay 默认 eof_action=repeat 造成重影，改 eof_action=pass 后消失）。
- 24 态方案（Noah 15:11 确认）：原 15 态 + 热身、休闲、查资料、研究、等待 + 脑补的告别、阅读、惊讶、难过；全身/半身分镜已定。其余 21 态（倾听、思考、工作中、完成、出错、环顾、歪头疑惑、打盹、被摸眯眼笑、得意蹦跳、害羞、专注聆听、热身、休闲、查资料、研究、等待、告别、阅读、惊讶、难过）待第一批验收通过后再分批做，每批最多 6 段，共 42 段。
- GitHub 公开仓库 KLJyouth1/mallow-hotline 仍待 Noah 在 github.com/new 自建后推送；BCA 页面仍待部署（v3 链接已可写入页面）。
