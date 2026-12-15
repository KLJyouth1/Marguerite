# Marguerite 项目知识图谱与跨文档综合分析（2026-12-16）

> 输入：用户上传文件按 SHA-256 去重后的 41 份（原始 42 个文件、约 107 MB；40 份 .md + 1 份 .txt；含对话导出、审计、竞品与生态调研、设计/需求归档）。
> 方法：全部文档按组做结构抽取（标题/轮次/日期/结论/待办）与关键段精读，逐组产出摘要；再与当前仓库只读状态合并。
> 摘要分册（可回读证据行/标题）：
> [审计与发布运维](<../../audit/doc-digest-2026-12-16/audit-diagnostics-and-release-ops.md>) ·
> [生态/安全/研究](<../../audit/doc-digest-2026-12-16/doc-ecosystem.md>) ·
> [官网/桌面/APP 设计](<../../audit/doc-digest-2026-12-16/app-desktop-design.md>) ·
> [产品/知识/MCP 会话](<../../audit/doc-digest-2026-12-16/product.md>)
> 本文只做综合分析，不替代任何门禁证据；"当前状态"均标注日期与来源。

## 0. 结论摘要（先看这五条）

1. **仓库身份要先钉死**：《内部诊断》《逐文件证据诊断》《evidence_index》审的是 `KLJyouth1/KLJyouth-office-Modle`（OmniPilot 决策模型仓），不是本工作台；《全面审计》与 Windows 清单才是本机 Marguerite 工作台。跨仓结论（607 RPC、22 CLI、7 层记忆、0 端口等）只能作线索，不能当本仓缺陷。
2. **当前证据状态**：最近一次全量全绿是 2026-12-15 20:33 的 `verify.sh --clean --all`（SUMMARY PASS=77 / FAILED=0 / exit 0）；此后本会话修了 GUI-01/02、同步了扩展 0.1.2/0.4.2 与注册台账并新增审计文档，**尚未有覆盖这些改动的全量全绿**，必须先补跑。
3. **审计真账**：2026-12-05 全仓审计 P0=2/P1=60/P2=119/P3=70；P0 2/2 已修；P1 在 12-07 快照 6 条已修 + 54 条仍开，12-15 只读复核后累计 25 条已修 / 35 条仍开；P2/P3 未复核（12-07：P2 3/119、P3 0/63）。
4. **跨文档共识的能力主线**：DSH 六件套（可插拔 provider、按需插件、延迟技能、契约先行、验收门禁、自愈）+ Marguerite 的 K1–K5 知识闭环（证据锚点→知识卡→可溯源问答→MCP 共享→多端联动）+ MIND 272 条 SOP 入仓接线；目前 K3–K5、SOP 五条接线仍未落地。
5. **最高优先级风险**：过期/泄露凭据（DeepSeek Key 进入过远端历史、根 .env 同钥、wiki 中出现明文 API Key 与 root SSH 密码转写）仍需人工轮换与历史清洗；控制面安全项（CRT-05/CRT-07/CRT-01、SRV-02、CTL-03、GUI-03/04）居 P1 前列。

## 1. 文档来源与分组

原始上传 42 个文件 → 按 SHA-256 去重后 41 份（40 份 .md + 1 份 45 B 的拖拽验证 .txt；同名不同哈希的两组：2 版 Code Wiki、2 版 security-report；另有 1 份竞品调研副本哈希相同）。完整清单（含大小/哈希/来源）见 [README](<../../audit/doc-digest-2026-12-16/README.md>)。本地只读副本在 `D:\temp\docs-2026-12-16\`（不随仓库发布；同名不同哈希的两组在工作副本中只保留一份），标题骨架在 `D:\temp\docs-skeleton.md`。

| 组 | 代表文档 | 性质/日期 | 阅读价值 |
|---|---|---|---|
| G1 审计·诊断·发布 | `Marguerite项目全面审计.md`（5.8 MB）、`Marguerite项目内部诊断与生产就绪评估.md`、`Marguerite逐文件证据诊断与跨学科竞品研究报告.md`、`evidence_index.md`、`survey_evidence_index.md`、`_mq_gate_table.md`、`marguerite-windows-checklist.md`、`DIGEST (3).md` | 全仓审计 12-04~07；内部诊断/逐文件 12-13（跨仓）；三天归档 12-07~10 | 审计发现、门禁口径、发布清单、导航 |
| G2 生态·安全·研究 | `security-report.md`（600 KB）、`DSH-0.2.2升级与能力装配-20261205.md`、`Hello Trae AI.md`（576 KB）、开源生态 2 份、`plugins_index.md`、`marguerite-oss-plan-2026-12-09.md`、`x-freebies-and-oss-2026-12-09.md`、`free-model-advisor-plan-2026-12-10.md`、`wechat-vision-recharge-research-2026-12-10.md`、`evoflow-*` 3 份、竞品 UI 调研 12-12、`tiktok-web-inspiration-2026-12-14.md`、`全工作台能力清单_与_Marguerite完善方案.md` | 安全扫描、插件/技能生态、竞品、许可、微信支付、视觉方向 | 规模与安全、设计取舍、商业约束 |
| G3 官网·桌面·APP 设计 | `官网UI_UX全面设计优化.md`（1.4 MB）、`桌面端智能体极致重构与优化.md`（1.4 MB）、`Marguerite桌面端全量改造_2026-12-10_12-06.md`、`同步文件并重构设计_2026-12-10_12-39.md`、APP/桌面/本地虚拟机会话 12-03/12-08/12-10/12-11（12.8~18 MB） | 12-03~12-12 滚动会话快照 | 四条线的需求、验收与未闭环项 |
| G4 产品·知识·MCP | `融合LumiMax与marguerite打造企业级AI工作台.md`（1.2 MB）、`股票预测模型优化与MCP平台开发.md`（1.6 MB）、`Marguerite-DeepSeekHarness-全量归档.md`（28.3 MB）、`会话全量导出-Marguerite-2026-12-12.md`（1.2 MB）、`生成项目Code Wiki文档.md`（11.2 MB，会话导出非 wiki）、`Marguerite-会话记录与项目实况-2026-11-29.md` | 会话导出/归档/快照 | K1–K5、MIND SOP、官方 MCP、历史口径与泄露证据 |

阅读覆盖：G3/G4 的大文件是对话/归档导出（数万到 12.9 万行）；按标题、日期分节、用户轮次与结论/未完成段做结构读取，未逐行通读。G1/G2 多为正式报告，读标题、表格、结论段与建议段。文档中的自述与数字均需按第 6 节当前仓库复核（本文未逐条复验文档内数字）；文档内自述的测试数、版本号、线上状态不视作事实。

## 2. 知识图谱

### 2.1 总图（文档 → 约束/决策 → 能力域 → 证据与待办）

```mermaid
flowchart TD
  subgraph DOCS["上传文档（39 份去重）"]
    G1["G1 审计·诊断·发布"]
    G2["G2 生态·安全·研究"]
    G3["G3 官网·桌面·APP 设计"]
    G4["G4 产品·知识·MCP"]
  end
  subgraph SPINE["工程脊柱"]
    V["verify --clean --all 全绿"]
    A["audit 251 findings + CLOSURE"]
    S["specs: rebuild / redesign / elevate / pet"]
    E["证据与诚实文案（无编造数字）"]
  end
  subgraph SURF["产品面"]
    D["桌面端 Tauri 壳"]
    W["Web 控制台 webui"]
    P["Android APP"]
    SITE["官网 + 账户中心 + 管理后台"]
    EXT["Chrome 扩展 superbrain / assistant"]
    MCP["官方 MCP + 股票研究"]
    SB["超脑 self-evolve"]
  end
  subgraph CAP["能力域"]
    MEM["长文/记忆/知识 K1–K5 + SOP"]
    VID["视频/无限画布/状态视频"]
    AG["子智能体编排/SOP/搜索抓取"]
    CODE["Code 模式/代码生成"]
    CUI["后台电脑操控/鼠标集群"]
    UI["设计系统/动效/胶囊化/卡片化"]
  end
  subgraph RISK["风险与合规"]
    SEC["控制面鉴权/审批/沙箱"]
    LIC["许可红线 GPL/BSL/PolyForm"]
    PAY["计费/微信支付/股票免责"]
    RELEASE["版本/产物签名/供应链"]
  end
  G1 --> A
  G1 --> S
  G2 --> SEC
  G2 --> LIC
  G2 --> PAY
  G2 --> EXT
  G2 --> UI
  G3 --> D
  G3 --> W
  G3 --> P
  G3 --> SITE
  G3 --> UI
  G4 --> MEM
  G4 --> MCP
  G4 --> VID
  G4 --> RELEASE
  G1 --> E
  A --> E
  S --> E
  V --> E
  D --> UI
  W --> UI
  P --> UI
  SITE --> MCP
  EXT --> SB
  MEM --> SB
  VID --> W
  AG --> SB
  CUI --> D
  CODE --> W
  D --> V
  W --> V
  P --> V
  SITE --> V
  EXT --> V
  MCP --> V
  SEC --> V
  LIC --> V
  PAY --> LIC
  RELEASE --> V
```

### 2.2 主题—现状—下一步（核心表）

| 知识域 | 文档给出的关键事实/要求 | 当前仓库落点（2026-12-16 只读） | 状态 | 下一步 |
|---|---|---|---|---|
| 验证与审计收口 | 68/70/72/73 项口径漂移；旧"全绿"均早于后续改动；测试不得删改弱化 | `scripts/gate-facts.json`=73 个 --all dispatch 项；12-15 verify 输出 77 条 PASS；CLOSURE-2026-12-15 | 12-15 20:33 全绿；本会话新改动待重跑 | 冻结树、补跑 `--clean --all`，把日志与树时间写进台账 |
| 审计关闭 | P0 2、P1 60、P2 119、P3 70 | P0 2/2 修；P1 25 修/35 开；P2/P3 未复核 | 部分 | 按 [CLOSURE-2026-12-15](<../../audit/full-scan-2026-12-05/CLOSURE-2026-12-15.md>) 优先 SRV-02 / CRT-01 / CRT-07 / CRT-05 / GUI-02·03 / CTL-03 |
| 安全与凭据 | DeepSeek Key 入远端历史、.env 同钥、wiki 含明文 key/root SSH 密码；控制面无鉴权旧结论需按当前代码复核 | SECURITY-INCIDENT-2026-12-05.md；CRT-07 等仍开 | 人工处置未闭环 | 用户/负责人轮换与历史清洗；代码侧按 P1 顺序修 |
| 控制面 | 回环 RPC 需 Origin/Host + 一次性 token + 危险操作确认；审批与 OS 沙箱双轴；动作副作用证据 | GUI-03/04、CTL-03、CRT-07 仍开 | 部分 | 小步修复 + 回归；接入既有 verify 守卫 |
| 记忆/知识/长文 | K1 证据锚点、K2 知识卡完成；K3–K5 未做；MIND 272 SOP 在仓库外，五条接线未落地 | `core/src/kb`、`harness/meta`、`server/app/official_mcp` 等 | 半成品 | 先 SOP 入仓（docs/agents/mind/）再接线；补多跳/长文评测 |
| 视频/无限画布 | Editroom 启示：独立 Agent 光标、可撤销、交回可编辑；状态视频须按状态自动渐渐切换且无播放控件；APP 去模式后仍保留 Mallow | `canvasWorkflow.ts`（6 测试）、`mallowVideo.ts`、`DollCompanion.vue`、`MallowDynamicStage.kt` | 部分 | 修 G1–G12（就绪门/暂停/可见性、跨淡 400ms 单源、APP 状态触发、FLIP、弧形轨道） |
| 桌面/APP 设计 | 四模式 → APP 去模式；chat/studio 重做；首开仪式/侧栏/动效；89 条低对比描边等视觉项 | `design/`、`webui/src`、`redesign-desktop-app-web-2026-12-13`、`elevate-app-flagship` | 大部分已做，剩项 | 关闭 3 个 redesign 父项与视觉回归 |
| 官网/账户/后台 | 超脑页、登录注册个人/组织分流、侧栏、管理台；调试文案（"后台"小字/口径） | `website/`、`server/app/account_static`、`admin_static`；个人/组织分流已实现 | 主体已落 | 线上一致性复核；清理残留口径文案 |
| 扩展 | 两版扩展版本/README/下载页/zip 四处一致；用户侧栏助手富文本渲染；禁止权限越界 | 12-15 本会话同步到 0.1.2/0.4.2（README/download/BCA/baseline/zip）；distribution PASS；assistant harness 152/152 | 已同步，待全量门禁 | 上传新 zip 到服务器目录并回读 SHA；重跑全量 |
| 官方 MCP/股票/人格 | `server/app/official_mcp` 申请→邮箱→一次性 key→scope；股票模拟盘；人格盲评未验证 | 23 + 19 tests 文档记载；TR-11.2/12.2 盲评未做 | 部分 | 补盲评/截图键盘证据；确认行情许可与"非投资建议" |
| 商业/合规 | 许可红线（GPL/BSL/PolyForm/Commons Clause/专有）；微信支付官方 API vs 纯视觉冲突；UGC/退款/主体 | 设计稿已列；微信 6 项商户值缺失、Tauri updater 私钥缺失 | 未闭环 | 一次决策清单：支付路线、主体、开源范围、签名证书 |
| 生态/插件/技能 | DSH 六件套；skillsHub 来源 commit/SHA/lockfile/审计；MCP 目录；市场抽成待定 | 现行 verify 与 skills 目录；PLAN/E3 仍为计划 | 早期 | 先立规则再做市场；逐项许可检查 |
| 文档与 Wiki | `code-wiki/` 与 repowiki 已过期（--all 68、记忆层数、扩展版本、行号漂移）；`artifacts/` 引用是死链 | 2 处 artifacts 死链仍待修；code-wiki 未重生成 | 待修 | 修死链；wiki 标历史或重生成；统一版本/门禁口径 |

## 3. 跨文档共识（可直接作为决策依据）

1. **产品定位**：桌面端 + APP + 官网 + 扩展 + MCP 是同一个工作台的多入口；共享一套设计令牌与文案真相，不允许各写一套数字。
2. **设计减法**：文档一致指向"去紫色霓虹、去臃肿、按场景表单、机制级设计优先于堆 WebGL"；2026-12-14 的 TikTok 调研与 12-15 全工作台清单是最新设计约束；品牌红线（LOGO.md、首页、开屏、雏菊小屋）不可动。
3. **诚实文案**：全称断言必须带边界；价格/下载大小/版本不得多口径；"已上线/已部署"需可核证据。这与门禁 `check-universal-claims` / `check-website-prices` / `check-gate-facts` 一致。
4. **证据文化**：完成 = 新鲜 `--clean --all` 全绿；删除/弱化红测不是修复；基线只减不增；每次修复要有回归用例。
5. **安全双轴**：权限（再小）与审批（再低风险）分离；OS 沙箱、路径白名单、出站审计、动作副作用证据都是验收项。
6. **许可红线**：不能把 GPL/AGPL/BSL/PolyForm/Commons Clause/专有素材搬进闭源发行；typed.js 等已在设计稿标注禁用。
7. **知识闭环**：K1–K5 + SOP 入仓 + 多端共享（官网/桌面/APP/MCP）是"企业级 AI 工作台"的差异点，先打通最小闭环再谈规模。
8. **状态视频**：用户明确要求桌宠/头像按状态自动渐渐切换、没有任何播放/暂停/切换控件；不能出现"按一下换一个"的交互。
9. **扩展分发**：manifest/README/官网下载页/zip SHA 四处机械一致；不能只改一处。
10. **流程**：多会话共享工作树时，verify 前要冻结；不 commit、不 revert 他人改动；改动归属要标注。

## 4. 冲突与判定（旧口径 → 现行采用）

| 主题 | 冲突 | 采用/判定 | 依据 |
|---|---|---|---|
| 审计对象 | 内部诊断/逐文件报告的对象是 OmniPilot 仓；全面审计才是本工作台 | 只把后者当本仓发现；前者降级为跨仓参考 | G1 摘要 §3；当前仓库路径核对 |
| 全绿读数 | 68/70/72/73/74/77 并存 | 以 `scripts/gate-facts.json`（73 个 --all dispatch）为口径定义，以新鲜 verify 输出的 PASS/FAIL 为证据；77 是最近全量 PASS 条数 | CLAUDE/AGENTS §8；12-15 日志 |
| 门禁旧绿 | 11-29 70/0、12-07 68/0、12-11 72/0、12-14 77/0 均有时效 | 旧绿只证明旧树；当前改动必须重跑 | 各摘要 §3；verify4→新改动 |
| 版本 | 桌面 0.2.25 / 工作台 1.1.0 / 官网下载页 v1.0.0 / APK 2.0.0 | 不改产品版本号口径；发布前建单一版本台账 | G3/G4 §3；当前仓库 |
| Token/下载大小 | 3 万亿 vs 400 亿；500/487.1/502/505/596 MB | 以代码/产物实测为唯一数字；对外文案另开审计 | G1 §3；G4 §3 |
| 模式 | 12-02 四模式 vs 12-11 移除 APP 四模式页签 | APP 以 12-11 去模式（Today/会话/任务/记忆/Mallow）为准；桌面保留四模式轴 | G3 §3；当前 webui 壳 |
| 视觉 | E1 紫色玻璃拟态 vs TikTok 极简 SaaS | 采用较新且直接的 TikTok/12-15 清单方向；紫色霓虹清理；如要保留玻璃态需 Noah 拍板 | G2 §3 |
| 宣传视频 | 3 支 vs 4 支 | 待 Noah 决定；不写死 | G2 §3 |
| 本地虚拟机 | 12-02 起宣称落地 vs vm.* 10 方法始终未实现 | 宣传口径降为"未上线/诚实 absent"，或实现后再改回 | G3 §3；CLOSURE 中的未实现项 |
| 微信支付 | 官方商户 API 主路径 vs 纯视觉状态机 | 官方 API 为主；纯视觉只做实验/兜底，且需主体资质确认 | G2 §3 |
| Mallow 状态视频 | 44/48 vs 已补齐 48 | 以仓库与 BCA 当前资产为准（48 段；见 Mallow 目录） | G3 §3 |
| 股票模型 | 用户称训练型预测模型 | 实为 stock-agent 多因子/情绪 + 官方 MCP 股票研究；对外不得称训练型股价预测 | G4 §3 |
| Wiki | code-wiki 68 项、旧行号 vs 当前 73+ | wiki 仅作线索；标历史或重生成 | G4 §5 |
| DSH 版本 | 0.2.2-rc.5 vs 0.3.0-rc.1；249 entries vs 338 插件 | 按本机安装实测；文档数字标版本来源 | G2 §3 |

## 5. 当前仓库实况（2026-12-16 00:50 左右只读）

- **最近一次全量全绿**：2026-12-15 20:33，`D:\temp\verify_all4.log`，SUMMARY PASS=77 / FAILED=0 / UNVERIFIED=0 / NOT_RUN=0；core 单元 7224 passed / 0 failed / 45 ignored；webui e2e PASS=118；server 单测 847s；扩展 E2E、分发、移动端单测均 PASS。
- **其后本会话改动（尚未全量验证）**：
  - `gui/src-tauri/build.rs` + `capabilities/default.json`：补 `upgrade_backup_info` 的 AppManifest 与 `allow-upgrade-backup-info`（GUI-02）。
  - `gui/src-tauri/src/mallow_pet.rs` + `lib.rs`：桌宠 URL 改用 `gateway_port()`（生效端口），与 task-overlay / conversation-float 同源（GUI-01）。
  - 扩展 0.1.1→0.1.2 / 0.4.1→0.4.2：`extensions/README.md` DIST 台账、`extensions/tests/README.md`、`website/download.html`、BCA 扩展页、`extensions/assistant/options.html`、`scripts/hardcoded-baseline.json`；新 zip 在 `extension-dist/`（assistant 656,973 B sha `bb3047…`；superbrain 960,140 B sha `48113d…`）。
  - 审计文档：`audit/full-scan-2026-12-05/CLOSURE-2026-12-15.md`、`p1-closure-A/B-2026-12-15.md`、FIXES 第 8–9 轮；`replace-pet-with-state-video` Task 5.3 已按 verify4 勾选。
- **本轮已验证的单点**：`cargo check -p marguerite-gui`（含 build.rs capability 生成）通过；`cargo test -p marguerite-gui --lib mallow_pet` 4/4；`node extensions/tests/assistant.harness.cjs` 152/152；`verify-distribution.cjs --pack/--self-test` 通过；`check-hardcoded-values.py` new=0；`check-website-links.py` 735 links / 0 broken；`check-doc-links.py` 1808 links / 626 docs；`check-doc-size.py` / `check-universal-claims.py` PASS。
- **尚未通过全量门禁**：verify6（00:00 左右）在 pyengine 网关契约阶段异常中断（日志止于 CHECK 标题，wrapper 打印 VERIFY_SH_EXIT=0 但无 SUMMARY，未见 verify-stamp 更新，按无效处理）；verify7 因另一会话 `verify --server` 持锁被拒（`[FAIL] 已有 verify.sh 在跑`）。下一次全量前需确认锁已释放，且不再有并发写入。
- **P1 关闭台账**：P0 2/2；P1 60 中已修 25、仍开 35（清单见 CLOSURE-2026-12-15 第 2 节）；P2/P3 未复核。
- **spec 账本**：`redesign-desktop-app-web-2026-12-13` 剩 Task 4.1 子项/4.4 证据台账/5.3 父项；`elevate-app-flagship` 有未勾任务（含移动端动效/对比度/发布门禁）；`replace-pet-with-state-video` tasks 52/54 → 本轮勾上 5.3 后 53/54（checklist 44 项仍待逐条勾）。
- **扩展线上状态**：服务器 `/var/www/marguerite/downloads/` 仍是旧包 0.1.1/0.4.1（12-15 上传）；新包 0.1.2/0.4.2 仅本地 `extension-dist/` 与仓库登记，**待上传**（README 已如实写明"新包待上传"）。

## 6. 统一行动清单（P0 > P1 > P2）

### P0（不能绕过）

1. **凭据处置（人）**：轮换 DeepSeek Key、清理根 `.env` 与 artifacts/wiki 中的明文口令/私钥；确认 `git filter-repo` 是否执行。证据：SECURITY-INCIDENT-2026-12-05.md；Code Wiki 中出现过明文 key 与 root 密码转写（不在任何报告中复述）。
2. **冻结 + 全量门禁**：等当前 `verify --server` 锁释放后，确认无并发写入，重跑 `bash scripts/verify.sh --clean --all`，把日志路径、耗时、PASS/FAIL、exit code、锁回收写入 FIXES/CLOSURE 与 verify-stamp。
3. **控制面安全 P1 前三条**：CRT-07（ACP tools.invoke 鉴权/审批）、CRT-05（只读白名单含 render/export + 60s retryable）、CRT-01（90s 看门狗误杀长工具）；其次 SRV-02（MySQL DDL 隐式提交致迁移不可回滚）、CTL-03（sandbox 禁写/os_sandbox 无生产调用）。
4. **文档真相**：修复 2 处 `artifacts/` 死链；把 `code-wiki/` 标为历史或重生成；把 272 条 SOP（仓库外）移到 `docs/agents/mind/`（逐卷 <32 KiB）并接五条线。

### P1（用户可见的产品质量）

5. **GUI-03/GUI-04**：桌面信任根 kid 与服务端默认不一致；打包脚本默认回环站点地址，release 忘注入会静默产出发往本机的安装包。
6. **PY-API-01**：pyengine `request.json()` 无请求体上限（app.py 9 处、studio.py 15 处）。
7. **扩展新包上线**：上传 0.1.2/0.4.2 zip 到下载目录，回读 SHA，再更新 README 的"线上"段。
8. **设计收口**：redesign 剩余 3 项（Task 4.1 子项/4.4 证据台账/5.3 父项）；pet checklist 44 项逐条对证据勾选；Mallow 状态视频 G1–G12（ready-gate、visibility 暂停、跨淡 400ms 单源、APP 状态触发、FLIP 洗牌、弧形轨道）。
9. **知识/SOP/MCP**：K3–K5 最小闭环；官方 MCP 与股票研究补人格盲评/截图键盘证据/许可文案。
10. **发布链**：Windows 安装包与签名 APK 重新构建；Tauri updater 签名密钥；版本/SHA 单一台账。

### P2（生态与商业）

11. skillsHub/MCP 来源 lockfile/审计/许可规则；插件所有权与升级备份；市场抽成/审核/下架策略；微信支付主体与官方 API 定版；免费模型顾问实测后再配置。
12. 文档/口径/死链的持续治理：wiki 再生成节奏、门禁数字带日期引用、旧全绿标注时效。

## 7. 证据边界

- 四份 digest 是对上传文档的二次摘要；大文件（尤其 G3/G4 会话导出）只做结构+关键段抽取，未逐行通读；摘要中引用的行号/日期以原文档为准，需复核时回读原文（本地副本 `D:\temp\docs-2026-12-16\`，可用 `manifest.json` 对齐哈希）。
- 本文第 5 节的当前状态来自 2026-12-16 00:30–00:50 的只读命令与文件 mtime；verify 读数以日志为准，未在本文中重跑全量门禁。
- 文档中的安全/泄露事实只作处置依据，不在仓库文档中复制任何密钥或口令。
