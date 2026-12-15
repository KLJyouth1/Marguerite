# 文档消化摘要：官网 / 桌面端 / APP / 智能体重构组

- 产出日期：2026-12-16
- 负责文档（8 份，均只读，未改源码/测试/配置/README，未跑 cargo/npm/pytest/verify，未做 git 写操作）
- 原始位置：D:\temp\docs-2026-12-16（唯一副本）；行号以该目录文件为准。
- 简称对照（下文证据用简称，均指本次所读文件）：

| 简称 | 文件名（含大小 / 行数） |
|---|---|
| 官网 | 官网UI_UX全面设计优化.md（1,386,473 B / 10,414 行） |
| 智能体 | 桌面端智能体极致重构与优化.md（1,357,844 B / 7,776 行） |
| 全量 | Marguerite桌面端全量改造_2026-12-10_12-06.md（5,630,544 B / 97,865 行） |
| 同步 | 同步文件并重构设计_2026-12-10_12-39.md（2,620,872 B / 41,149 行） |
| 12-03 | Marguerite_改造：APP_桌面端设计与本地虚拟机_2026-12-03_18-12.md（12,855,371 B / 264,412 行） |
| 12-08 | 同上_2026-12-08_18-02.md（14,680,897 B / 296,750 行） |
| 12-10 | 同上_2026-12-10_14-19 - 副本.md（14,681,955 B / 296,806 行） |
| 12-11 | 同上_2026-12-11_20-27 - 副本.md（18,044,092 B / 356,699 行） |

> 说明：12-03/12-08/12-10/12-11 是同一场滚动会话的四个时间快照（均带 Exported，分支 muse-bridge），后一版包含前一版全部内容并续写。12-10 仅比 12-08 多 56 行，无实质新增。下文引用行号时对这四个版本标注各自版本。

---

## 1. 逐文档摘要

### 1.1 官网UI_UX全面设计优化.md（简称「官网」）

**身份 / 格式 / 日期**：Qoder 会话导出（User/Assistant 交错，正文含大量工具输出与思考）；无 Export 头；正文日期跨 2026-12-04（用户贴出的站点状态时间 2026-12-04T22:53:53+08:00）至 2026-12-07（末段门禁日志）。

**核心事实**
- 用户投诉五类问题：官网把「后台已连接/服务时间/口径注记」等运维口径搬上台面；文字该多处不多、不该多处一大堆；个人与组织注册共用表单；「该宽不宽、该窄不窄」且个人中心缺侧边导航/图形化控件；管理员后台同样差（正文 line 9-11）。
- 改版方针「减法 + 图形化 + 分场景表单」，范围限定在门面与账户/后台外壳：官网导航/页脚/定价、注册、个人中心、运营后台；数据接口与权限逻辑不动（line 77）。落地包括：个人/组织双注册（74 passed，line 271）、导航压缩为标题+直达项、页脚删网关/RPC/服务时间、统计口径收进折叠「数据说明」（line 350）、定价五档同排并把重复参数收进折叠（line 362、1119）、个人中心固定左侧分组导航、后台 28 个功能分区+品牌蓝统一（line 511）。浏览器流程 26 项、公网验收 16/16（line 444、1197）。
- 只读审计交付 17 条发现（6 P0 / 9 P1 / 2 P2）（line 6573-6605）：P0 包括 forget-password 沙箱把 debug_url 直接渲染给用户（account.js:1862）、登录页印内部接口路径 /api/v1/me/overview、ecosystem 控制台 favicon 必 404、后台 logo 只有深色版且 CSS 自绘四瓣标违反 LOGO.md、服务端版本状态外露。修了 account_static 3 个文件 + admin/四控制台 9 个文件（line 8649、9092）。
- 审计同时证伪两类前提：!important 无堆叠；账户中心侧边导航与分组当前态源码已存在，用户看到旧版应查部署产物/缓存（line 6604）。P0-2 的 logo 前提也被证伪：两处 logo 在永久深色面，加浅色版反而违反 LOGO.md（line 9112）。
- 环境取证：pyengine 契约族 50+ 符号链接失败在 5 次对照（含字节级同形调用）中 WinError 6 零复现；当时 D: 剩余空间 12.9 GB→814 MB→641 MB（另一会话向 D:\marguerite-target-iso 构建 6.8 GB），结论为环境瞬态、非产品 bug、非量具坏（line 5921-5963）。建议门禁前校验 D: 空间、瞬态错误可原命令重跑二次确认，但不放宽 skip 语义。
- 独立门禁曾全绿：PASS=68 / FAILED=0（line 10229，2026-12-07 凌晨）；其后又因另一会话未提交的 long_running.rs +756 行新增 3 条失败用例而中断，未在本文件内收尾（line 10363-10385）。末段发布面锁定 4 个文件，并发现线上 scripts/migrate_mysql.py 含本地没有的 12-07 热修，绝不能覆盖（line 10287、10327）。
- 附带发现（与官网主线无关）：移动端唯一未结 P2 是 SRV-25 版本/文档漂移——build.gradle 2.0.0/11，README 标题 1.4.0，ACCEPTANCE 记录 1.4.0/9；审计建议把 sdk-debug.py 的 .java glob 改 .kt 是错的（javac 不能编译 Kotlin，该脚本是失效遗留工具）（line 9807-9904）。APK 2.0.0 重建成功：61.16 MB、签名者 2d08ab0d…、含 VideoResearch/HandoffCard/ModelTurnRouter、指向 https://marguerite.gxggm.com（line 10225-10265）。

**需求 / 决策**
- 官网必须从「运营账本」改为运营级门面：默认折叠口径说明、删除实现细节、个人/组织分注册、个人中心侧栏化、后台统一令牌与字号阶梯。
- 不删诚实空态与红线资产；不按用户转述盲改（三处文案全仓 0 命中）。沙箱/调试信息一律不得渲染给终端用户；删除沙箱验证令牌链接与忘记密码令牌预填是正确安全取舍（line 8676-8677）。
- 发布只带 4 个待发文件；绕过线上热修（migrate_mysql.py）一律禁止。

**今天仍成立的问题 / 待办**
- SRV-25 未修（README/ACCEPTANCE/build.gradle 版本不一致；2.0.0 缺文档化验收证据；sdk-debug.py 失效）。
- 官网/账户/后台部署面与本地最终是否一致，本文件未闭环；4 文件待发与线上热修保护需在发布前重核。
- 三条 P1 明确遗留：commerce/marketplace 仅深色；控制台主题键 mg.site.theme 与 account 的 mg.account.theme 仍不互通；console-nav.js 注入单张深色标在浅色条上仍可能错色（line 9076-9081）。
- 未做浏览器实测的账户窄屏滚动提示/当前态竖条（line 8678）。

**需核实数字（本次只读，未复跑）**
- 17 条审计发现；子集测试 1080 passed / 0 failed、306 passed、82 passed 等；68/0 门禁戳记（12-07 凌晨）是否被后续覆盖；APK 61.16 MB 与 SHA256 5d0f…、2.0.0/11；发布面 4 文件。

---

### 1.2 桌面端智能体极致重构与优化.md（简称「智能体」）

**身份 / 格式 / 日期**：会话导出（User/Assistant），1,357,844 B / 7,776 行；首轮为研究与架构方案，正文日期 2026-12-04 起，收口于 2026-12-07 凌晨（verify 时间戳 2026-12-06T23:51:40→2026-12-07T00:39:49）。

**核心事实**
- 用户要求：按任务/终端/系统/环境动态判断超时；意图→skills/插件/tools 路由；失败后调整/回退重试并先查记忆/知识库/经验；探测模型真实上下文并自动压缩；识别模态与输出能力；视频能力缺口兜底（开源工具/桌面现有能力/模型路由）；深研 LLM wiki、RAG、向量记忆、类脑及一大票算法/项目。
- 研究与架构报告落盘 .trae/documents/2026-12-04-agent-harness-architecture-research.md（约 45 KB，45,721 B，line 95、7749）；核心判断：模块不缺，缺统一执行闭环；5 大断点=能力矩阵未进主选模链路、错误分类未转自动恢复、超时缺进度/规模感知、KB 混合检索未进每轮自动召回、经验库缺「验证过且有用」门槛（line 91-125）。推荐 TaskEnvelope + AttemptRecord/EvidencePacket 两个统一对象（line 116-125）。J-Space 只借鉴共享约束板/阶段门控/分步验证；GBDT 适合耗时预测/排序；CNN/CLIP 适合截图与帧检索；视频走能力检测→媒体 API/ComfyUI/Manim→ffprobe/抽帧/OCR/ASR 验片（line 127-133）。
- 实际落地：ModelRouter 能力路由接入生产 chat_with_tools / chat_with_tools_capped，只有当前档案在同一硬约束上全部匹配档案都明确不支持才改选，候选须逐项 Satisfied；保留显式偏好、本地钉住、未知不改选；补 context_window_declared 避免未声明上下文被当成不足（line 5787-5806、5989-6033）。KB 自动召回接入 memory_stable_prefix_with_layers，但只走 BM25（KbState 无向量索引，默认嵌入是特征哈希不具语义），带 citation 独立回读校验、空/越界/不匹配丢弃、查询截 2000 字符、top_k≤8、进程内 64 条缓存、写入口失效缓存；无墙钟超时、无延迟基准（line 5944-5950）。hybrid 改按 (doc_id, chunk_index) 定位，修同文 chunk 合并/citation 丢失（line 5950）。KB 内容哈希不再被外部占位参数覆盖（line 6051-6059）。
- 一次 cargo fmt 递归格式化整个 core crate 的范围事故：按开始时 git status 对 400 个原本干净的 tracked 文件取 HEAD 原文还原；仍可能波及 45 个开始前已修改 tracked 文件与 30 个开始时未跟踪 Rust 文件，无法宣称「只改两个允许文件」（line 5963-5966）。清单在 D:\temp\kb-fmt-restore（仓库外）。
- 收口：verify.sh --clean --all 68/0/0/0（2026-12-07 00:39:49，head 55c28b78，line 7740）；core 单测 7100 passed、webui 765 文件/7355 passed、e2e 111/0/2、test_tools 1225 passed 等（line 7741）。
- 本轮实际修：build.gradle release 守卫只看命令行是否含 release，assemble/build/bundle 可绕过并把 GitHub Pages 回落地址带进正式包；改为按实际任务图判断并红绿自证（line 7745）。恢复被清空的签名密钥库（证书指纹 2D:08:AB:0D…:BB:38 与正式签名一致，两文件被 .gitignore:366 忽略）（line 7746）。新 APK 64,129,403 B、SHA256 5D0F9699…、classes2.dex 命中 gxggm.com 且无 github.io、v2 签名、versionCode 11 / 2.0.0（line 7750）。
- 另含 platform/web 漂移归因：website 唯一源→platform/web，2026-12-07 16:57 检测 drifted=2（mcp-apply.js、mcp-claim.js），前序会话 17:23 同步后归零；platform/ 被 .git/info/exclude 整目录排除、无法 git 回滚，只能靠门禁（line 6686-6703）。

**需求 / 决策**
- 动态超时不是无限自延：模型可建议 ETA，但必须有整体 deadline、取消清理宽限与证据；经验只有带根因/复现/修复/验证证据才给高置信；不把 J-Space 或 benchmark 当收益承诺。
- 不伪造能力/选模结果；未知能力不改选；中文回复。

**今天仍成立的问题 / 待办**（line 7752-7759）
- 官网轴不在 --all；e2e 仅确定性子集，仍有 17 个 spec 在待修复清单。
- 桌面 release bundle 未生成（--release 未跑）；APK 真机安装/运行未验证。
- 研究 P1/P2 只部分落地：HTTP context overflow 自动恢复、向量混合自动召回、动态超时 TaskEnvelope 闭环仍未接线。
- 微信支付、公众号/小程序/企业微信客服、麦当劳 Token 未完成。
- build.gradle:81 注释说「没密钥库只出未签名包」与实际 packageRelease 直接失败不符。
- 工作树脏（worktree_dirty=1001），未提交。

**需核实数字**：45,721 B 报告、68/0 门禁、7100 core、7355 webui、e2e 111/0/2、APK 64,129,403 B、5D0F…、45+30 格式波及文件、400 还原文件；以上均未在本次复跑。

---

### 1.3 Marguerite桌面端全量改造_2026-12-10_12-06.md（简称「全量」）

**身份 / 格式 / 日期**：Qoder 会话导出（You/Assistant + Tool/Thinking），5,630,544 B / 97,865 行，Exported 2026-12-10T04:06:39Z（本地 12:06）；主提示为 /ultra-plan + 10 大板块总任务（line 9 起）。

**核心事实**
- 三份只读规划报告（line 2004、2287、2538）共列 34 条关键发现，最重要的：
  - .stepcode 三个 run 全部 failed，14 个 agent 均 402 quota_exceeded、spent_tokens=0；prompt 只要求 JSON 审核结果，不要求 md → 三份上传文件与 .stepcode 无对应关系；生成项目Code Wiki文档.md 与仓库 code-wiki/ 同名不同物（line 2036-2042）。
  - md 治理：docs 磁盘 876 / 受跟踪 518，另有 41 个未跟踪未忽略 md 在门禁扫描面内（clone 后死链风险）；20 个目标目录 18 个被 gitignore；现有死链门禁只覆盖 docs/ 与 .github/ 及根级 md；.marguerite/project-memory.md 是全「待补充」空模板、progress.md 含作者本机路径（line 2026-2043）。
  - 被埋没能力：股票研究/官方 MCP 已存在且 main.py 已 include_router（paper.py 41,025 B、backtest.py 17,676 B、6 个工具、RESEARCH_DISCLAIMER），无需新建；K2 知识卡骨架在 server/app/repo_wiki/cards.py；恋爱军师存在 love-strategist 与 relationship-coach 两份重复技能；official_mcp/http_api.py docstring 自述未注册但实际已注册（line 2056-2063）。
  - 官网三处点名文案仓库不成立（站内数字与口径仅在 docs/design/cabin-footer.patch 的 diff 上下文；其余 0 命中）；cabin-footer.patch 与 foot__cabin 是红线资产；官网外观门禁不在 --all（line 2065-2072）。
  - 门禁数字单一真源 scripts/gate-facts.json 当时为 68；新增/修改守卫须同步 manifest、verify.sh dispatch、gate-facts 与六处文档断言（line 2017-2020）。
- 执行与修复：门禁达 PASS=72 / FAILED=0（line 75134-75138，关键读数 core 7175 passed、webui 7371/0、e2e 111/0、workbench 189、server 全量、ownership 56 文件）。真实缺陷修复：生产 marguerite-site 崩溃 288 次根因是部署 chown -R root:root 把 .env 变 600、改 chown root:marguerite+640；pyengine Windows cp936/UTF-8 注入 PYTHONIOENCODING=utf-8；webui_e2e_summary.py 读 stdin 用 gbk 导致假红；bash -lc 下 GNU /usr/bin/link 顶掉 MSVC link.exe（脚本内置顶 MSVC bin + LIB/INCLUDE/LIBPATH）；doc-cli-drift；hardcoded 魔数 8（支付宝 UTC+8）登记（line 75140-75149）。服务器 superbrain_router 重复挂载 2→1（本地一直 1 次，属服务器遗留）（line 96750-96756）。
- 三方同步（本地 55c28b78 / GitHub 63f94810 / 服务器并行 Agent 修改中）：批次 1 落地 64 个无冲突文件；批次 2 5 个冲突文件（main.py/payments.py/wechat_pay.py/extended.py/admin.js）以本地为基底增量叠加，拒绝整体采用 GitHub 版（它删除官方 MCP 申请链路、股票 MCP 迁移、/api/health 缺表检测、6 个 router、退款幂等字段 out_refund_no、防账号枚举 _RecoveryThrottle）；批次 3 website 13 文件未做（line 97775、93028）。冲突面精确 21 文件（server 8 + website 13，含红线 foot__cabin），因工作区 1070 未提交改动且铁律禁 checkout/restore/stash，只能编辑法三方合并（line 75153-75155）。
- 打包与连接：exe 124.5 MB / MSI 596.3 MB / NSIS 505.6 MB / APK 61.2 MB；三产物公网 SHA256 与 SHA256SUMS.txt 逐行一致；APP↔桌面连接根因是 origin 可配置但 UI 无入口 → 新增 setOrigin+配对页；三处写死 USB 文案改「USB 或局域网」；R3 心跳阈值收敛为 heartbeat-config.json 单一源；R17 前端监听器回收（line 96756、93029-93033）。
- 交付 4 份规格：OPC 补充方案（antumi/DSH 插件/virtual desktop/Wiki·workflow 原生化）、persona 三维、stock-agent 合并边界、2026-12-09-three-way-merge-plan（line 93035）。
- 末轮（预算 20/20 用尽）：明确未读 DIGEST (2).md，不能声称其改动已同步；服务器 auth.py/multitenant/api.py 与 website 13 文件未推送；阻塞项 Tauri updater 私钥（keyid 269B4C4A468B16）、测试环境（缺测试邮箱/账户/Windows 环境/Android 真机/管理员会话）、用户版扩展 Q3/Q5-Q9、微信支付 6 项商户值（line 97710-97799、97837-97864）。

**需求 / 决策**
- 10 板块顺序与边界：md 核对修复→全仓审计→DSH 融合→执行质量→KB 类脑→官网→股票 MCP→人格→经验闭环→Video/Code；新增能力优先复用既有接缝（RPC 两处接缝、现有守卫、现有设计系统），不新造门禁/系统。
- K1/K2 定义必须先确认（K1 证据锚点、K2 编译式知识卡），不得凭空猜；官网三处点名文案先定位真实渲染源、确认前不得改官网文件。
- 拒绝整体覆盖 GitHub 版本以保留本地能力；服务器并行 Agent 停手前不推送。

**今天仍成立的问题 / 待办**
- DIGEST (2).md 在本文件结束时未读/未同步（后续会话「同步」接手了同类目标）。
- 三方合并批次 2 剩余（auth.py、multitenant/api.py）与批次 3 website 13 文件；Tauri updater 私钥缺失导致自动更新不可用；admin.css GitHub 侧完整蓝→绿主题替换与 LOGO/设计红线冲突未合并；用户版扩展 Q3/Q5-Q9、微信支付商户值、真实测试环境均缺。
- 末次 72/0 门禁之后仍有并行/后续改动（见「同步」与「12-11」），该戳记不能代表最终树。
- 需复核「gate facts 72」与当前仓库 AGENTS.md 所述 73 项（2026-12-14）之间的口径差。

**需核实数字**：34 条发现、72/0 门禁、core 7175、webui 7371、e2e 111、ownership 56/144、四类包体大小、1070 未提交、21 文件冲突面；上述均未本次复跑。

---

### 1.4 同步文件并重构设计_2026-12-10_12-39.md（简称「同步」）

**身份 / 格式 / 日期**：Qoder 会话导出，2,620,872 B / 41,149 行，Exported 2026-12-10T04:39:24Z（本地 12:39）；接续上一会话，用户 goal 为同步 GitHub/云服务器/muse 的 DIGEST (2).md 并落地，随后要求桌面 webui、Android APP、官网（除首页和启动屏外，含管理员后台）设计重构；中途补充「素材在服务器就通过 ssh 去拿」「Github 推不推无所谓，服务器一定要同步好」。

**核心事实**
- 首轮收口：verify.sh --clean --all PASS=72 / 0 / 0 / 0，VERIFY_EXIT=0（line 19537）。三端同步处置桥 63f94810 的 89 文件：64 个本地已一致、7 个落地、21 个三方分叉逐文件判定；后端 4 文件增量叠加（邮箱投递留痕、429 真实发送状态、邮件模板重置、支付配置校验+密钥库启动自检）。W6 导航首点不开根因：悬停 80ms 已展开、首次点击命中「关闭」分支 → 按展开来源 openedBy 区分；W12 五个尺寸扩展图标换成品牌雏菊（zip 待 npm install 后重打包登记哈希）；W10 本地仅 1 次挂载，无需清理（line 19541-19549）。
- 官网非首页改版：新增 website/assets/css/site-v2.css（「标本册」风格：编号页头+事实条+侧栏目录+章节+卡片/表格/表单/空态+焦点环+减动效），接入 30 个非首页页面；下载页与 MCP 页结构重排；首页与开屏未动（线上验证首页 0 处 v2 引用）（line 19551-19554）。管理员后台：三张 legacy 页恢复可读（原先被 admin.js 存根重定向走）、新增 legacy-admin.js、11 张跳转页改指控制台对应视图（line 19556-19558）。部署：备份 website-20261209-123240.tgz（26 MB）→ 选择性上传 48 文件（130 一致、7 个服务器独有 Mallow 素材保留），线上验证均 200（line 19560）。
- 明确未做到：桌面端 webui（56 视图多套令牌）与 Android APP 设计重构未做；多智能体并行未真正实现（taskflow MCP 初始化失败，QODER_PLUGIN_ROOT 未展开、宿主无 create_chat_session、无通用实现型子代理）；Mallow 状态视频接入与性别开关未做；首页「累计约 3 万亿 token」与 field-notes 口径不一致（用户规定首页不动，未改）；GitHub 未推送（line 19562-19568）。
- 第二轮（用户补充素材/重构）：Mallow v3 已落地——SSH 取回 44 段（22 态 × M/W，35 MB）+README 到 webui/public/assets/mallow/states-v3/；mallowVideo.ts 把 15 个组件状态映射到已发布片名，映射不到返回 null 回落 SVG，不伪造状态；DollCompanion.vue 新增可选 video/gender prop（默认关、SVG 兜底保留），双 video 叠放+400ms 透明度交叉淡化；性别键 marguerite.mallow.gender 默认 w；模式页头部开启，桌宠窗口试开后回退纯 SVG（e2e pet.spec.ts 断言桌宠舞台是纯 SVG，7 项失败，按产品契约回退）（line 31480-31488）。服务器官网 178 文件逐字节一致（UPLOAD=0），51 个服务器独有文件保留；/api/health ok/db ok/mail ready，两个服务 active（line 31490-31495）。两处需决策：桌宠是否上视频（须改产品断言）、缺片口径（用户说只差 3 段，DIGEST 写剩 4 段：惊讶/难过 × M/W，按 44 段已发布集接入、两态留空回落 SVG）（line 31497-31500）。
- 第三轮 P0→P*：marguerite-oss-plan-2026-12-09.md 共 23 项（P0-1..7、P1-1..8、P2-1..8）。实际只完成 P0-4 本地用量统计：发现数据层 100% 已存在（usage.query 的 query_contract 已给按模型/会话/日三视图+费用折算，RPC/dispatch/Python scope 三处登记齐全）；新增 LocalUsagePanel.vue（三视图+CSV 导出+范围切换），注册 localUsage rail section、SettingsDialog 挂载，6 语言 27 键（文本插入，避免 JSON 重序列化少 13,776 字节），面板显式披露三条口径偏差（估算非厂商账单、缓存按全价、未登记模型走通用档；session 空行标未归属不计会话数）（line 35468-35476）。定点门禁全绿，全量门禁已启动（10:53）结果未在文件内出现（line 35477）。
- P0-1/P0-5 规格已产出，待实现；三条关键发现：P0-1 预演关卡必须插在 tool_cycle.rs:1327 之后/1354 之前（插进 ask 分支会让 allow 档与提权档绕过预演）；报告必须回合收口预生成落盘（task_receipt 回查 200 条文件改动+产物哈希，按需算无法满足 1 秒内）；会话钩子默认关闭且是每回合级（chat_memory_hooks.rs:16 + chat.rs:4583/4599），须独立开关+默认开启+同 session 去重（line 35481-35486）。硬编码基线已满 1158/1158（新字面量必须走具名常量）；page-budget views 53/53 已满（新功能挂既有面板，不能新增视图）（line 35487）。未开始：P0-2/P0-3/P0-6/P0-7、P1-1..8、P2-1..8 共 20 项；并坦言 23 项全落地不是一次会话能完成（line 35489-35493）。

**需求 / 决策**
- 服务器同步优先于 GitHub 推送；首页/开屏红线不动；后台可改；素材从服务器取；设计必须参考外部项目并做设计取舍；规格先行、按文件所有权隔离串行落地；不伪造能力（桌宠视频因既有 e2e 契约回退；缺片如实留空）。

**今天仍成立的问题 / 待办**
- P0-4 之外 22 项 OSS 计划未做/未开始；P0-1 与 P0-5 已有规格可施工。
- 桌面 webui 与 Android 设计重构在本文件内明确未做（12-11 有部分后续：APP 去模式；webui 是否重构需核对）。
- 桌宠视频是否上需产品决策；4 段缺失状态（惊讶/难过 × M/W）与用户「只差 3 段」口径冲突待确认。
- 扩展 zip 重打包与哈希登记；首页 3 万亿 token 口径表述待决；多智能体执行在当前环境不可用。
- 文件终止于全量门禁运行中（2026-12-10 12:33:47 日志头部），无最终全绿结论，不能当完成凭据（line 41120-41129）。

**需核实数字**：72/0 门禁、30 个非首页页、48 上传/130 一致/7 保留、44 段 Mallow、178 文件一致、1158/1158 硬编码、views 53/53、27 键×6 语言、P0-4 三视图；未复跑。

---

### 1.5 Marguerite_改造：APP_桌面端设计与本地虚拟机_2026-12-03_18-12.md（简称「12-03」）

**身份 / 格式 / 日期**：Qoder 滚动会话快照，12,855,371 B / 264,412 行；Exported 2026-12-04T02:12:35Z；Work Directory D:\Downloads\Marguerite，分支 muse-bridge；最后一行是 400 Insufficient Balance（line 264412），门禁在后台启动、结果未落入本快照。

**核心事实**
- 2026-12-02 交付报告（12-02 四条不满+本地虚拟机设定，逐条对照，line 19714-19750）：
  - APK 重打 1.4.0 / versionCode 9 / appId app.marguerite.phone，三处分发副本 SHA256 前缀 f878330336ed63b5…，11,061,171 B（line 19718、19731）。
  - 首开五幕仪式 DawnRitual 单时钟编排约 13.5s（雏菊绽放→唤醒→问候→承诺→抵达，可跳过），由 ritual_seen_v1 控制只放一次，结束后流入 6 页引导、名字「玛格丽特」持久化（line 19720-19722）。
  - 四个工作模式（首页·云海 / 视频·片场 / 编程·工程台 / 办公·书斋）各自独立背景/强调色/装饰层/切换 toast，主题切换 420ms 交叉淡入；但桌面 webui 侧本轮未动结构（line 19720-19724）。
  - 「7×24 云电脑」→「本地桌面端自带虚拟机」按 B-minimal 落地：webui 新增 VmConsoleView（入口/状态卡/生命周期开关/快照区/资源与预算/事件日志），核心是诚实状态机——core 没有 vm.* RPC 就显示「无虚拟机服务 / 网关尚未提供 vm.* 接口」并禁用操作，不编造数值；话术清理覆盖 mobile 首页卡（「跑在配对的桌面端里」+未配对 badge）；vm.* 10 方法契约草案在 docs/design/2026-12-03-local-vm-architecture.md（line 19726）。
  - 真实接线只有 sandbox.provider.capabilities（backend=auto）接入 vm.ts 边界探针并在真网关上取证成功（自动挑 docker(supported&&isolated) > 任一 supported > detected，失败降级不可达）；core 侧 vm.* 10 方法仍未实现，界面保持诚实 absent 态（line 19742）。
  - 未跑 verify.sh --clean --all；官网对外文案仅注释级收口、红线 website/brand diff=0；网关并发双进程触发 UPGRAD_GUARD_READ_ONLY；启动快照约 100s（--health 可省约 40s）；工作树 55 个未提交文件未回退、未 commit/push（line 19746-19750）。
- 用户随即否决 chat/studio 两页设计，要求推倒重来、两轮「截图→自评→再改」；交付报告含 Before/After 截图、chat 输入卡片化/answer-first/右缘 44×44 图标按钮、studio 105px 分镜带/底部浮层对账/告警栈等，参考 LibTV、OiiOii、Codex；验证 vue-tsc exit 0、vitest 736 文件/7108 通过、vite build exit 0；明确 verify.sh 未跑（M-CORE 正在改 core）（line 19760 起、42911-42954）。
- 记忆/知识库/类脑/蒸馏只读审计（工单 #25）：九域判定——①记忆分层半有、②经验自动沉淀半有、③知识库半有、⑥类脑半有、⑨轨迹蒸馏半有；具体如 9 层开关模型真实接线但 tiered 默认关、自动写回默认休眠、三因子加权没有、temporal 双时态台账 14 单测齐全但零接线、经验抽取只读最终回复且置信度恒 0.6、KB 增量重建零生产调用（drifts=117 三周无人重建）、无 rerank、工作区单一全局命名空间、类脑 aris_brain 决策不进执行链、harness_evo 孤儿模块（line 180904-180964）。
- #26 记忆九域升级 + 子代理活性监管架构与契约设计（合并 #33/#32）：日期 2026-12-03，1215 行 / 135,422 B 设计文档 docs/design/2026-12-03-memory-liveness-architecture.md；含单库同事务 memory.db（memory/memory_link/memory_fts jieba/trigram/vec_memory/embedding_registry/memory_version/memory_ledger）、harness.db 增列与 run_activity、六态状态机、心跳/卡住检测、六态+活性证据四件套、预算/审批/破例等；明确「不落代码、不改 locales/scripts、不跑 cargo/npm/verify」（line 179550-179620）。
- 三端升级推进计划（2026-12-02）：桌面 npm typecheck 通过、734 测试文件（732 通过、2 跳过、7060 用例通过）；官网内链 613 条 0 坏链、14 处数字对齐、平台副本 165 项 0 漂移、发布面 166 文件通过、外观证据通过；APP 当时 1.3.1（第 8 版）；修复 DollCompanion.vue 编译、StudioView 鼠标事件、词条与测试时区等；2026-12-02 提交快照 b1444da6（733 文件）+ 与 origin/muse-bridge d42ceae5 合并为 1d382101，63 文件冲突（6 语言键取并集，其余 57 文件取本地、远程冲突块未逐条复核为遗留项），推送 d42ceae5..5b36e4f8（line 177250-177307）。

**需求 / 决策**：四条不满逐条闭环（最新 APK、效果/动效、首开仪式、模式统一）+ 本地虚拟机设定；设计必须参考真实项目并做两轮自评；不编造虚拟机能力；不改官网红线。

**今天仍成立的问题**：vm.* 10 方法未实现（直到 12-11 仍是 O1 未闭环）；官网对外「云电脑」话术未改；全量门禁未跑；AVD 自动化坐标脆弱；并发双进程/启动慢；因会话被 400 截止，本轮许多任务（记忆架构落地等）仅是设计未实施；APP 模式设计后来被 O11「去模式」推翻（见 12-11）。

**需核实数字**：APK 11,061,171 B / 1.4.0/9；13.5s 仪式、420ms 主题；vitest 736/7108；734 文件/7060 用例；613 内链；1215 行/135KB 设计文档；drifts=117。

---

### 1.6 Marguerite_改造：APP_桌面端设计与本地虚拟机_2026-12-08_18-02.md（简称「12-08」）

**身份 / 格式 / 日期**：同一滚动会话更晚快照，14,680,897 B / 296,750 行；Exported 2026-12-08T10:02:46Z；包含 12-03 全部内容并新增约 3.2 万行（覆盖 2026-12-04～12-08）；末行 403（isHighestTier false，line 296750）。

**核心事实（相对 12-03 的新增）**
- OPC 调研与设计（用户要求调研数字员工、多 Bot 协作、APP 遥控指挥与 bot 汇报、跨 Agent 讨论协作，参考 qoderwake、antumi、DS Bot、dsh 虚拟桌面等）：产出 docs/design/2026-12-08-work-mode-opc.md。
- 关键修正与事实：
  - 「work 模式」已有设计基线但已过期；2026-11-30 已改名（line 286541）；「不做数字员工」的旧决策作用域比想象窄（line 286545）。
  - 多 Bot 协作内核比设计文档完整：core/src/bot、agent/store.rs、agent/personas、contracts/delivery_squad.json、team/（默认关闭）、orchestration/、agent/subagent.rs、harness/subagent.rs、node/+gateway/phone.rs、guard/approval_registry.rs、automation cron/schedule/long_running/task_queue、audit_store、harness/ledger.rs 已有；workbench 里还有没接的协作看板（task_board.py 提交→领取→交付→验收四态）、core/src/collab/ CRDT/presence 未接（line 287541-287554、286568-286570）。
  - 硬缺口：APP 遥控卡在 device 令牌→受限 RPC 面（NodeScope::Command 无消费路径）、upgrade() 与 decide_bind() 零生产调用、局域网监听器未接、审批只到同源 REST/Tauri/侧车 IM、无 webhook、tasks.checkpoint.replay UNSUPPORTED 等 12 项（line 287556-287568）。
  - OPC 定义 One-Person Company：一个人 + N 个数字员工，Bot 全自主讨论协作、人用 APP 遥控、Bot 主动汇报。设计决策 D1-D11：手机=控制面/机器=执行面同一进程；通知只推两类（长任务完成、需要拍板）；汇报三车道 now/next/ambient；协议层强制 > prompt 请求（实现者不得自验、独立验收员工、无证据不得通过、无审批不得执行外部动作）；审批状态存服务侧（HTTP 202 + review URL + 轮询）；遥控链路把「活着」当主动维持；讨论先出书面共识再开工；A2A 用官方 a2a-rs + MCP 发现层；通知通道 Telegram 长轮询/桥接/邮件并自建发送队列+限流器（IM 20 条/分钟硬顶）；per-agent 月度预算+撞顶即停+零成本前置；空闲 Bot 主动产出（line 287570-287592）。
  - 分期 P0 打通遥控链路（最高优先，判据：手机配对后能发一条任务、停一个任务、批一个审批、设备令牌调 chat.send 成功、撤权后 401、decide_bind 拒绝 0.0.0.0 与公网 IP）；P1 Bot 成为员工（生命周期/汇报线/排班/预算）；P2 汇报与审批（now/next/ambient + 远程审批 + Telegram 通知 + 限流）；P3 多 Bot 讨论协作（group 状态持久化、consensus brief、持久黑板、独立验收员工）（line 287594-287620）。
- 新阶段总任务（10 板块）与官网/BCA 要求在本快照末尾出现，但用户「完善好官网的各个页面，特别是云端那个agent新做的后台那几个页面和BCA页面」之后的 Assistant 只留下 Model queue recovery attempts exceeded，未产出（line 296790-296806）。

**需求 / 决策**：Work 模式朝 OPC 演进；用户明确「调研完成后输出完整 OPC 设计文档，Work 模式和 office 模式合并方案你自己定，然后全面自主自动全程自己决定推进」；后续追加 antumi/DSBot/DSH 插件/Wiki/workflow 调研并原生化。

**今天仍成立的问题**：OPC 的 12 个缺口（遥控链路、令牌消费、审批远程化、持久黑板/讨论、预算治理等）在本快照内仍是设计，未实现；P0 判据尚未验证；平台/多智能体执行能力未落地。

**需核实数字**：12 个缺口、D1-D11 决策、P0-P3 分期；均为设计口径，未复跑。

---

### 1.7 Marguerite_改造：APP_桌面端设计与本地虚拟机_2026-12-10_14-19 - 副本.md（简称「12-10」）

**身份 / 格式 / 日期**：同会话快照，14,681,955 B / 296,806 行；Exported 2026-12-10T06:19:40Z；仅比 12-08 多 56 行。

**核心事实**
- 新增内容仅为：用户「完善好官网的各个页面，特别是云端那个agent新做的后台那几个页面和BCA页面」（出现两次，line 296794、296792 后重试），以及 Assistant/系统错误「Model queue recovery attempts exceeded」（line 296790、296806）；没有新产出。
- 因此该副本可视作 12-08 与 12-11 之间的过渡快照/重复版本，无独立决策或新数字。

**需求 / 决策**：继承 12-08 全部 + 明确要求完善官网/后台/BCA。

**问题**：模型队列恢复失败导致任务停在原地；官网/BCA 要求在该快照未被执行。

---

### 1.8 Marguerite_改造：APP_桌面端设计与本地虚拟机_2026-12-11_20-27 - 副本.md（简称「12-11」）

**身份 / 格式 / 日期**：同会话最新（所给）快照，18,044,092 B / 356,699 行；Exported 2026-12-11T12:27:18Z；覆盖至 2026-12-11 晚间，包含 12-08/12-09 DIGEST、10 大板块、官网/后台/BCA、超脑安全、桌面端复盘、最终打包与收口。

**核心事实**
- 12-02 交付报告、chat/studio 重做、记忆审计、三端计划、OPC 设计等与 12-03/12-08 相同（行号略有偏移，如交付报告 line 19714、chat/studio line 42911、OPC line 287537）。
- 新阶段官网/BCA 与安全：
  - BCA 页面改版部署：先核对 Muse 4 段 Mallow 视频（surprised-m 797,355 B、surprised-w 716,440 B、sad-m 692,840 B、sad-w 672,384 B），备份旧 bca.html（44,644 B，MD5 f5061565…），下载新版 46,505 B（MD5 5ef1dc05…）；首次部署排版坏了（CSS 选择器 .bca.X 写成 .bca .X 等问题）立即回滚，后修复并重新上线（line 321179-321217、323345-323382、326359-326382）。
  - 后台/官网审计：29 页全覆盖、修复 7 页标题层级；公共面安全响应头上线（HSTS 1 年、X-Content-Type-Options、X-Frame-Options、Referrer-Policy、Permissions-Policy；server 与 /admin /account /downloads /receipt 四处显式 include；/downloads/ 关闭目录列举）；最小强制 CSP 上线（frame-ancestors 'self'; base-uri 'self'; object-src 'none'; form-action 'self'; upgrade-insecure-requests），浏览器控制台零消息；/admin/ 仍伪装 404，/.env/.git/config/server-status/backups 全 404（line 332518-332523、337985-337993）。
  - 蜜罐自动封禁（O6 安全二阶段第一项）：DefenseEngine.record_abuse_signal 进入 1h→24h→7天阶梯、allowlist/内网排除；修正真实 IP 信任链（仅 TCP 对端为回环/内网才采信 X-Real-IP，其次 XFF 末跳，公网伪造不认）；注册/登录封禁期返回 403 IP_BLOCKED，防护故障 fail-open；4 个用例通过；此改动发生在最终门禁全绿之后，server 全量套件复跑中，最终 --clean --all 尚未重跑（line 356682-356691）。
- 桌面端现状与竞品差距（line 332497-332510）：已有四模式轴、编队/辩论、审批门、设备令牌作用域、三级断点、记忆/知识库、MCP/技能、harness 评测、UIA/CDP、手机遥控；对齐 Codex/Qoder/t3code 的真实缺口=任务板（Running/等待/完成/出错/Pin/Fork）、每任务独立 worktree 并行、计划→人工批准→执行硬门、应用窗口快照入口、云端/远程长任务沙箱、五级上下文压缩+逐轮费用记账。
- 上一个版本桌面端执行复盘（0.2.25 会话 d6pp6lqx）：12/13 子任务成功、492 次工具调用、71 个产物、3085s（约 51.4 分钟）后因 HTTP 402 额度耗尽失败；8 条改进：失败归因错位（额度耗尽记成 subagent_failed，已加 provider_quota_exhausted）、51 分钟无额度熔断、resumable=1 但无续跑入口、子代理无运行树（parent_run_id 全 None）、逐轮用量/模型恒 0、中文界面直出英文报错、进度语义「13/13」误导、旧前端标签；同时二打安装包 MSI 697,229,095 B / NSIS 603,239,630 B，更新器 .sig 因缺私钥未签（line 339965-339985）。
- APP 去模式（O11 收口）：模拟器 Android 16 复验，首页不再有「首页/视频/编程/办公」页签与模式徽标，只剩「本机模式 / 桌面未配对」两个真实状态胶囊，卡片顺序 Mallow→本地虚拟机→证据；现行一级 IA 是 Today/会话/任务/记忆/Mallow（设备为会话页抽屉、我的为子路由）；新 APK SHA256 f2d187a5…、64,145,787 B，已同步 release/Marguerite-Android-v2.0.0-release.apk（line 337977-337983）。
- 最终收口（12-11 18:03–19:07，line 353396-353424）：
  - verify.sh --clean --all 72 项通过 / 0 失败 / 0 未验证 / 0 未执行，exit 0（含 clean 重建）；--server 档复跑全量单测 PASS（382s）+ 迁移三向对账 PASS（VERDICT PASS，registry=17）。
  - 修掉 8 个缺陷：成员 run 用量/模型恒 0（改用成员自身 run 并回填真实 tokens/model）、父 run 树全空、0 成员团队仍派发、能力自述先于工具自检、project-memory 只建不填、孤儿门禁 check-migration-drift.py 接入 --server（无活库记 SKIP）、BCA 未进 server/config/pages.json 白名单、MSI 打包层缓存导致内嵌过期 exe（清理 wix/ 与 bundle/ 重打并解包字节级复核）。
  - 安装包：release/Marguerite_0.2.25_x64_en-US.msi（697,372,455 B）、release/Marguerite_0.2.25_x64-setup.exe（602,781,275 B）；解包取证 webui/dist/index.html 与本地 MD5 一致（9c25e325…）、skills 52M 完整、版本 0.2.25、二进制含本轮修复标记；更新器 .sig 仍缺匹配私钥，未伪造签名。
  - 仍未闭环：resumable 的 RPC 入口（改协议计数 606）、O1 vm.* 10 方法、O5 3DBOX、O6 安全二阶段（Turnstile/签名下载/蜜罐自动封禁）、真机（非模拟器）验收、更新器私钥、工作区模板与清理入口；工作树按要求保持未提交；对照清单 artifacts/audit-2026-12-11/goal-audit-checklist.md。

**需求 / 决策**
- 安全：公共面防护（响应头/CSP/蜜罐封禁/签名下载/Turnstile）与超脑 24h 动态防护；下载绑定公网校验；不能泄露明文口令/私钥；更新器签名不可伪造。
- 产品：APP 采用 Today/会话/任务/记忆/Mallow 一级 IA，去掉模式页签；桌面端继续对标 Agent 而非 IDE（任务板、worktree、计划门、appshots、远程沙箱、五级压缩/成本记账）；BCA/官网/APP/桌面视觉持续提升。
- 交付纪律：必须 --clean --all 全绿、解包逐字节复核；未闭环项如实保留，不计入完成。

**今天仍成立的问题 / 待办**
- 最终门禁之后的 O6 蜜罐/真实 IP 修复尚未重跑 --clean --all（line 356691），最新树无最终全绿凭据。
- 上列 7 项未闭环（vm.*、resumable RPC、3DBOX、O6 二阶段、真机、更新器私钥、工作区模板/清理）；0.2.25 执行复盘中的额度熔断/续跑/运行树/用量归因等是否全部落地需核对代码。
- APP 去模式与 12-02「四模式独立视觉语言」及用户历史上「各模式界面不统一」需求形成版本反转，需确认产品真源与旧文档口径。
- 2.0.0 APK 的 ACCEPTANCE 文档仍停留在 1.4.0/9（官网文档 SRV-25），版本漂移未清。
- artifacts/ 为 gitignored 内部目录，不应在对外文档引用（AGENTS.md 已知两处死链）。

**需核实数字**：72/0 门禁（12-11 18:03–19:07）、MSI/NSIS 大小、APK 64,145,787 B / f2d187a5、0.2.25 运行 492 次调用/71 文件/3085s、4 段 Mallow 视频字节数、BCA 46,505 B/MD5、29 页/7 页标题修复；均未本次复跑。

---

## 2. 跨文档主题

### 2.1 能力
- 桌面智能体执行质量：从「模块齐全但缺闭环」诊断出发，落地模型能力路由、KB 自动召回（BM25-only）、hybrid citation 修复；遗留 HTTP context overflow 自动恢复、向量混合召回、动态超时/TaskEnvelope 闭环、经验验证回流（智能体 line 7752-7756）。
- 桌面端/APP 控制面：OPC 设计把 Work 模式演进为一人+N 数字员工、APP 遥控、Bot 汇报、远程审批、持久黑板/讨论与独立验收；12 个硬缺口集中在 device 令牌 RPC 消费、upgrade()/decide_bind() 零生产调用、远程审批、group 状态内存化、webhook 缺失（12-08 line 287556-287568）。
- 本地虚拟机：口径从「7×24 云电脑」改为「本地桌面端自带虚拟机」；只接 sandbox.provider.capabilities，vm.* 10 方法从 12-02 到 12-11 仍未实现，UI 保持诚实 absent 态（12-03 line 19726-19742；12-11 line 353424）。
- 记忆/知识库/类脑：九域审计五项「半有」；设计提出单库同事务 memory.db（FTS jieba + sqlite-vec）、时间衰减/双时态/LLM 蒸馏闭环、子代理活性六态监管；多数在文档中仍为契约/设计（12-03 line 179550、180904-180964）。
- 安全与运维：公共面响应头/CSP/蜜罐阶梯封禁/真实 IP 链/Turnstile/签名下载/蜜罐自动封禁；超脑 24h 动态防护与记忆/知识库/CLI 联动（12-11 line 332518、337985、356682；全量 line 2060 等）。
- 股票 MCP/官方 MCP：已存在并接线（6 个工具、paper/backtest、RESEARCH_DISCLAIMER），真实工作应是审计补齐与宣传/申请页，不是新建（全量 line 2060、2166）。

### 2.2 设计
- 用户反复三诉求：减法（删运维/调试话术与重复说明，折叠而非删除审计信息）、图形化/卡片化/分层（侧栏导航、KPI 卡片、分镜带、图标按钮 44×44、胶囊/卡片）、分场景表单与统一视觉（个人/组织双注册、品牌蓝/无衬线、字号阶梯、令牌收敛、明暗主题）。
- 已落地的具体设计模式：官网 site-v2「标本册」风格覆盖 30 个非首页页；chat answer-first + 活动折叠 + 回执脚注；studio 常驻 105px 分镜带 + --studio-footer-h 变量体系；后台 workspace min(100%,1880px)、字号 12/13/14/24、非令牌色 14hex+8rgba→1；APP 去模式后 Today/会话/任务/记忆/Mallow（同步 line 19551；12-11 line 42929-42943、9096、337977-337983）。
- 设计红线与品牌纪律：LOGO.md 禁止重绘/错主题版本/拉伸；官网首页、开屏、三支宣传视频、开发故事、雏菊与山间小屋（foot__cabin / cabin-footer.patch）不得移除或改动；后台改色被 Logo/设计权威红线拦截（官网 line 6582、全量 line 2070、93041）。
- 设计权威门禁：check-design-authority.py 的 patch_history_comments / rust_non_test_let_discard / important_count / spacing 等棘轮；check-hardcoded-values.py 基线只许收紧；page-budget 视图/路由已满（1158/1158、53/53）（全量 line 2017-2020；同步 line 35487）。

### 2.3 审计
- 高价值审计方法：每条结论附 path:line；区分【证据】【推断】【查不到】；用红→绿/变异对照/前后读数证明；A/B 印证环境变量；重复运行验瞬态；对照 HEAD vs 工作树。
- 反复出现的「前提与工作树不符」：用户点名的官网文案全仓 0 命中；.stepcode 与三份上传文件无对应；MemoryLayersPanel.test 不存在；A3/A4 mobile 发现不存在；P0-2 logo 在永久深色面。结论=需求转述/旧缓存/其他工作树，先取证再动手（官网 line 6040-6072、6573、9807；全量 line 2036、2065；智能体 line 5944）。
- 环境 vs 产品归因：D: 空间枯竭 12.9GB→641MB 致 pyengine 符号链接/超时瞬态；GNU /usr/bin/link 顶 MSVC link.exe；PowerShell 缺 Git sh 或 GBK/UTF-8 编解码；并发会话持锁/写入。多次被误判为产品红或假绿（官网 line 5921-5963；智能体 line 7740；全量 line 75145-75148；同步 line 35477）。
- 真实缺陷样本：沙箱 debug_url/令牌上屏、favicon 404、后台 190 行死代码+无条件 fetch、服务端版本外露、生产 .env 权限导致崩溃 288 次、superbrain_router 重复挂载、Bash 环境下 link 抢占、e2e 汇总 stdin gbk、MSI 缓存嵌入过期 exe、BCA 未进 pages.json 白名单、server 热修迁移脚本不可覆盖（官网 line 6575-6605、全量 line 75140-75149、96752、12-11 line 353404-353413）。

### 2.4 商业 / 合规
- 定价/账户：官网价格五档、个人/组织注册与组织维度（migration 015_org_kind.sql），后台/RBAC/CSRF/HttpOnly/scrypt、防账号枚举节流、找回密码冷却；本地用量面板披露三条口径偏差（估算非厂商账单、缓存按全价、未登记模型走通用档）（同步 line 35468-35476）。
- 支付/发布：微信支付缺 6 项商户值（12-10 前后多轮）；收款小票核验（微信官方查单+DeepSeek 视觉+本地 Qwen 兜底，截图哈希防重放、一次性验证码、幂等、人工复核）；Tauri updater 私钥缺失（keyid 269B4C4A468B16）导致自动更新不可用；用户版扩展 Q3/Q5-Q9 待决策（官网 line 8675；全量 line 97798-97801；12-11 line 353420、332493）。
- 安全合规：公共面 HSTS/CSP/蜜罐/封禁/Turnstile 路线；/admin 伪装 404；禁止覆盖线上热修；vendor/ 许可「不合规→已改外部路径优先」（12-11 line 246753）；股票研究免责声明不构成投资建议、不承诺收益、不提供真实券商下单或代客理财（全量 line 2060）。
- 资产/发布卫生：Tauri 私钥/密钥库被 gitignore、密钥不入库、不打印口令；release/ 与 deliverables/ 产物；artifacts/、platform/ 被 gitignore/exclude，不能作为对外链接。

### 2.5 工程流程
- 门禁：verify.sh --clean --all 是唯一完成凭据；文档内读数从 68 项（12-07）→72 项（12-10/12-11）演进；当前仓库 AGENTS.md 写 73 项（2026-12-14），单一真源 scripts/gate-facts.json。每轮同时汇报 PASS/FAIL/UNVERIFIED/NOT_RUN，[SKIP] 不算通过。
- 并发与文件所有权：多会话共享工作树（1070 未提交改动、worktree_dirty 1001）；禁 checkout/restore/stash，只能编辑法；change-ownership.json 登记归属；文件按所有权隔离；不得覆盖他人 WIP；cargo fmt 递归扩散造成范围事故（智能体 line 5963-5966）。
- 多智能体现实：taskflow MCP 初始化失败（QODER_PLUGIN_ROOT 未展开）、宿主无 create_chat_session、子代理 403/额度耗尽、完成通知不可靠；多次实际退化为单智能体+并行工具调用/前台串行；用户仍持续要求多智能体并行，是流程与工具能力冲突（同步 line 19565、35466；12-11 305574 等）。
- 证据文化：退出码不得经管道取；交付物 assert-deliverables.sh；解包/字节级/浏览器截图/DOM 几何取证；更新基线必须附 change_log 审计；官网外观门禁尚未进 --all（全量 line 2016-2020、2071）。
- 文档治理：docs/ 之外 18/20 目录被忽略；.marguerite/project-memory 为空模板；41 个未跟踪 md 导致 clone 死链风险；docs/agents 分册 ≤32 KiB；artifacts/ 引用死链待修（AGENTS.md 已点名 2 处）；md 中本机绝对路径/GBK 乱码无门禁。

---

## 3. 文档之间的冲突 / 版本演进

1. 四个 APP/桌面快照是累积关系，后覆盖前
   - 12-03（Exported 12-04 02:12Z）→ 12-08（12-08 10:02Z）→ 12-10（12-10 06:19Z，仅多 56 行、停在模型队列失败）→ 12-11（12-11 12:27Z）。12-10 是重复过渡版，不建议单独引用；12-08 的 OPC 设计在 12-11 继续有效。
   - 12-03 的 12-02 交付结论（APK 1.4.0、四模式视觉、VM B-minimal）已被后续部分覆盖：APK 升到 2.0.0/11 且 64MB 级；APP 于 12-11 去掉四模式页签（O11），一级 IA 改为 Today/会话/任务/记忆/Mallow（12-03 line 19718-19726；12-11 line 337977-337983）。
2. 版本/验收漂移：build.gradle 2.0.0/11 与 README 1.4.0、ACCEPTANCE 1.4.0/9 不一致（官网 line 9894-9904 的 SRV-25）；12-11 已在模拟器验证去模式 2.0.0 新 APK（64,145,787 B、f2d187a5…），但 ACCEPTANCE 文档更新状态不明；12-04 的 61.16MB 包与 12-11 的 64.15MB 包不是同一版本/构建，SHA 也不同（5d0f… vs f2d187a5…）。
3. 门禁读数：实际出现 68 项（12-07 官网/智能体）→72 项（12-10 全量/同步、12-11）→当前 AGENTS.md 73 项（2026-12-14）。旧文档的「全绿」只对应当时树；12-11 最终 72/0 之后又合入蜜罐/真实 IP 改动（line 356691），该树尚未重新 --clean --all；12-10「同步」终止于门禁运行中，无结论。引用时必须带时间与树状态。
4. 「用户点名文案/问题」与仓库事实冲突：官网「站内数字与口径…」「后台已连接…」全仓 0 命中（仅 cabin-footer.patch diff 上下文）；账户中心侧栏源码已存在；P0-2 logo 前提被证伪；MemoryLayersPanel 红测不存在；A3/A4 安卓 P2 不存在。共同解释是旧部署产物/缓存、其他工作树或旧会话转述，不是仓库缺失（官网 line 6040-6072、6573-6605、9807；全量 line 2065-2070）。
5. 「四模式」冲突：12-02 为「各模式界面不统一」新增四模式独立视觉语言；12-11 O11 认为模式页签是唯一冲突、彻底移除。两结论相反，需确认这是产品方向变更而非回归；同时桌面端仍保留四模式轴（12-11 line 332499）。
6. 虚拟机承诺 vs 实现：12-02 起就写「按 B-minimal 落地」「诚实 absent」，直到 12-11 未闭环清单仍列 O1 vm.* 10 方法；期间任何「本地虚拟机已落地」的表述都只能指 UI 与 sandbox.provider.capabilities 探针，不能理解为 VM 生命周期可用。
7. Mallow 缺片数：用户说只差 3 段，DIGEST 写剩 4 段（惊讶、难过 × M/W）；实际发布 44 段（22 态 × M/W），该 4 段在 12-11 BCA 部署中补齐（同步 line 31500；12-11 line 321188-321190）。
8. 「设计重构未做」的范围冲突：12-10「同步」说 webui/Android 设计重构未做，指该会话范围；此前 12-03 已完成 chat/studio 重做、12-10 已完成官网 v2/后台 legacy 页；12-11 又完成 APP 去模式/BCA/29 页标题层级。各文件「未做」指各自时点，不能合并成当前状态。
9. 多智能体要求 vs 工具现实：用户每轮要求多智能体并行，但「同步」明确 taskflow MCP 初始化失败、无实现型子代理，只用 plan-agent 并行出规格、实现串行；12-11 也记录子代理 403/额度耗尽。文档中的「已分派多路」不等于真实并行完成。
10. DIGEST (2) 状态：「全量」结束时明确未读未同步（line 97837-97851）；「同步」开头即接续该 goal 并做了三端同步，但服务器代码与 website 13 文件仍未推送（line 19568），后续 12-11 有部分推进；需以最新 12-11 与当前仓库状态核对，不能停留在「全量」的未读结论。
11. 绿门禁之后仍有改动的模式：12-07 智能体/官网、12-10 全量、12-11 都出现「门禁绿→继续修→需重跑」的循环；12-11 最终报告后又有 O6 代码，说明文档内的「全绿」均有时效性。

---

## 4. 与当前仓库的对接点

**目录 / 文件**
- 官网：website/（index.html、login.html、download.html、mcp.html、bca.html、account/、admin/、assets/css/site-v2.css、assets/nav/nav.js、ops-status.js、kb-wiki.html）；发布面检查与红线：website foot__cabin、cabin-footer.patch、brand/、首页/开屏。
- 服务端：server/app/account_static/{index.html,account.js,account.css,account-ds.css,ds.css,ds-specimen.html}、admin_static/{index.html,admin.js,admin.css,key.html,login.html,legacy-admin.js,ds.css}、ecosystem/console/、gateway/console/、multitenant/{api.py,auth.py,migrations/015_org_kind.sql}、official_mcp/、stock_research/、repo_wiki/cards.py、deploy_api.py、scripts/migrate_mysql.py（线上热修）、config/pages.json、main.py 静态挂载（/admin /account /gateway /market-admin /eco-admin /store-admin，无 /assets）；server/requirements.txt（fastapi↔starlette 成对钉死）。
- 桌面 webui：webui/src/views/{ChatView.vue,StudioView.vue,VmConsoleView.vue}、components/{chat/ChatComposer.vue,SessionRefComposer.vue,AssistantMessage.vue,marguerite/DollCompanion.vue,……}、components/settings/{LocalUsagePanel.vue,MemoryLayersPanel.vue}、stores/{vm.ts,……}、locales/ 六语言、public/assets/mallow/states-v3/、scripts/check-rpc-contract.mjs、e2e/pet.spec.ts 等。
- 核心：core/src/model/{router.rs,llm.rs,capability_matrix.rs}、core/src/kb/{gateway.rs,hybrid.rs,store.rs}、core/src/memory/{layers.rs,maintenance.rs,memstore.rs,temporal.rs,promote.rs,writeback.rs,governance.rs,scoring.rs}、core/src/gateway/{chat.rs,methods.rs,protocol.rs,memory.rs,approvals.rs}、core/src/agent/{tool_cycle.rs,subagent.rs,store.rs,role_context.rs}、core/src/team/、orchestration/、harness/{ledger.rs,liveness.rs,subagent.rs,dsh_plugin_host.rs}、core/src/tools/{computer_use.rs,builtin/memory_tools.rs}、core/src/bot/、core/src/node/、core/src/automation/{long_running.rs,task_queue.rs}、core/src/security/exec_policy.rs、core/src/usage/mod.rs、core/src/brief/、core/src/studio/ 等。
- 移动端：mobile/android/{build.gradle,README.md,ACCEPTANCE.md,sdk-debug.py,src/main/java/app/marguerite/phone/*.kt,src/test/.../VideoReceiptStoreTest.kt,build/keystore.properties,build/marguerite-release.jks（gitignore）}；发布产物 release/Marguerite-Android-v2.0.0-release.apk、mobile/android/build/outputs/apk/release/MargueritePhone-release.apk、deliverables/。
- 桌面壳/安装包：gui/src-tauri/、release/Marguerite_0.2.25_x64_en-US.msi、release/Marguerite_0.2.25_x64-setup.exe；Tauri updater 私钥/ .sig 缺失。
- 扩展：extensions/superbrain、extensions/assistant 等（12-11 合并超脑/助手/管理员扩展至项目根/子目录）；用户版扩展 Q3/Q5-Q9 待决。
- 文档与规格：docs/design/2026-12-03-local-vm-architecture.md、2026-12-03-memory-liveness-architecture.md、2026-12-08-work-mode-opc.md、2026-12-02-three-surfaces-upgrade-plan.md、2026-12-11-brainstorm-bca-security-agent-desktop.md；docs/audit/2026-12-09-three-way-sync.md、2026-12-09-three-way-merge-plan.md、2026-12-11-honeypot-autoban.md；.trae/documents/2026-12-04-agent-harness-architecture-research.md；docs/design/cabin-footer.patch（红线）；code-wiki/；.stepcode（3 failed runs）；.marguerite/project-memory.md（空模板）；artifacts/（gitignored 内部记录，勿在对外文档引用）。

**RPC / 接口 / 机制名**
- 既有/已声明：sandbox.provider.capabilities、sandbox.setup.*、sandbox.snapshot.*、sandbox.policy.update、usage.query、models.profiles.set_capabilities、model.tokenizer.status、model.effort.last、mode.capabilities、team.run / team.run.background、task.receipt、memory.lifecycle.sweep/report（设计稿；测试曾提及 memory.lifecycle.maintain 但仓库不存在）、kb.rebuild/status、context.inspect、cache.stats、run.liveness/retry/reassign/terminate（12-11 消息记录）、gateway/approvals.rs、node.device.upgrade（设计）、vm.*（10 方法，未实现）、briefProfile.save / brief.*、queue.enqueue、taskBall.createTask（规格建议）、chat.send、search_hybrid、memory_stable_prefix_with_layers。接口名与存在性需以当前 core/src/gateway/methods.rs、protocol.rs 实查为准。
- 门禁/守卫：scripts/verify.sh --clean --all（68→72→现 AGENTS 73）、scripts/gate-facts.json、scripts/gate-guard-manifest.json、check-doc-links.py、check-doc-size.py、check-universal-claims.py、check-hardcoded-values.py（baseline 1158/1158）、check-design-authority.py、check-change-ownership.py、check-mobile-tokens、check-page-budget.py（views 53/53）、check-rpc-contract.mjs、check-i18n、check-website-*（authority/links/prices/publish-surface/platform-sync）、check-migration-drift.py、check-wallclock-assertions.py、check-gate-facts.py。
- 规格参数/常量：9 层记忆 FLOOR_ORDER、tiered 默认关、hardcoded 1158/1158、page-budget 53/53、Mallow 44 段、marguerite.mallow.gender 默认 w、APK versionCode 11/2.0.0、appId app.marguerite.phone、生产 origin https://marguerite.gxggm.com、证书 2d08ab0d…、RPC 方法数 606（resumable 入口将改）。

---

## 5. 建议的下一步（按对「全仓审计收口 + 用户产品需求」价值排序，最多 8 条）

1. 以当前树重跑权威门禁并核对门禁计数（最高优先）：12-11 最终 72/0 已早于 O6 蜜罐改动（12-11 line 356691），且当前 AGENTS.md 口径为 73 项（2026-12-14）。先确认 scripts/gate-facts.json 真源、冻结改动（尤其 O6 蜜罐/真实 IP 链）后跑一次 --clean --all，产出新鲜戳记；否则任何「完成」都会被后续改动或过期读数推翻。
2. 闭环 APP 版本/验收与产品方向（SRV-25 + O11）：把 build.gradle 2.0.0/11、README、ACCEPTANCE 对齐，为 2.0.0（含去模式、64MB 离线模型包）补齐真机/模拟器验收记录与哈希；同时产品确认「去模式」是否正式覆盖 12-02 四模式视觉语言，避免旧文档/旧需求继续互相矛盾（官网 line 9894；12-11 line 337977）。
3. 核对线上部署面与热修保护：逐项确认官网 v2/后台 legacy 页/账户修复/BCA/安全响应头/CSP 是否都已部署且与当前本地树一致；发布脚本必须保留线上 scripts/migrate_mysql.py 的 12-07 热修、不得整目录覆盖；复核 4 个待发文件与 13 个 website 合并项是否已经落地（官网 line 10287；全量 line 75153；同步 line 19560）。
4. 给本地虚拟机能力一个明确结论：要么实现 vm.* 10 方法（复用现有 sandbox RPC 映射，vm.pause/resume 如实 VM_UNSUPPORTED），要么在官网/APP/桌面统一维持「诚实 absent」文案并把「本地桌面端自带虚拟机」从宣传降级为实验/未上线；当前 UI、文案与未实现 RPC 长期不一致（12-03 line 19726-19742；12-11 line 353424）。
5. 继续落地桌面智能体执行质量 P1/P2 与 0.2.25 复盘修复：优先 HTTP context overflow 自动恢复、向量混合召回 shadow 验证、动态超时/TaskEnvelope 闭环、经验验证回流；以及 0.2.25 复盘的额度熔断（402 即停派单）、resumable 续跑 RPC 入口、子代理运行树、逐轮用量/模型真实归因、中文错误动作文案（智能体 line 7752-7756；12-11 line 339965-339976）。
6. 完成安全二阶段 O6 并验证：Turnstile、签名下载 URL、蜜罐自动封禁/失败告警的端到端验证并入最终门禁；补齐 Tauri updater 签名私钥（缺失导致自动更新不可用，keyid 269B4C4A468B16），或明确轮换策略；核对 2.0.0 APK 发布哈希与 SHA256SUMS.txt（12-11 line 353420-353424；全量 line 97798）。
7. 收口文档/规格与未开始项：统一门禁数字、版本、模式、云电脑/本地虚拟机等口径；把 41 个未跟踪 md 处置（入库或删除）、修掉 artifacts/ 死链；为 P0-1 一屏报告/不可逆预演、P0-5 项目记忆按既有规格落地，并补齐 P0-2/P0-3/P0-6/P0-7、P1/P2 的验收清单（同步 line 35481-35491；全量 line 2026-2043、AGENTS.md 的 artifacts 死链）。
8. 推进 OPC/远程控制最小闭环：按 OPC P0 判据先打通 device 令牌→受限 RPC、upgrade()/decide_bind() 生产调用、手机端任务/停任务/审批与断连告警，再谈 Bot 生命周期/汇报线/多 Bot 讨论；否则「Work 模式朝 OPC 演进」仍是设计稿（12-08 line 287537-287620）。

---

## 附：本次阅读覆盖说明

- 已读：8 份文件的标题/轮次结构、全部 User 消息、全部一级/二级标题、关键交付/审计/复盘/门禁/未完成段落；对超大文件的工具输出与重复系统 hook 只做抽样和结构定位，未逐行硬读。
- 未做：任何源码/测试/配置/README 修改、cargo/npm/pytest/verify 运行、git 写操作、浏览器复测、当前仓库现状复核（本报告中的「当前」仅指文档所记事实，是否仍成立需按第 5 节取证）。
