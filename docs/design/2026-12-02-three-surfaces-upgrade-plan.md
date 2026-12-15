# 三端升级推进计划（桌面端 / 官网 / APP）

> 日期：2026-12-02。本文只记录**本轮实测**的结果与由此排定的升级项；
> 「未验证」一栏如实列出没跑的检查，不以推测代替。
> 依据：仓库根 `AGENTS.md` 的验证铁律、`docs/design/2026-12-02-muse-desktop-reference.md`、
> `docs/design/2026-11-09-conversation-page-audit.md`。

## 1. 三端体检（本轮实测）

| 端 | 检查项 | 结果 |
|---|---|---|
| 桌面端（`webui/`） | `npm run typecheck` 完整流程（架构、多语言、RPC 契约、启动动画、类型） | 通过，退出码 0 |
| 桌面端 | `npm run test:unit` 全量 | 734 个文件：732 通过、2 跳过、0 失败；用例 7060 通过、2 跳过 |
| 桌面端 | `npm run build:artifact` 生产构建 | 通过，产物 436 个文件（主题与运行时检查均通过） |
| 桌面端 | README 测试基线对账（控制台一轴） | 通过 |
| 官网（`website/`） | 站内链接 | 通过：613 条内链，0 坏链 |
| 官网 | 价格硬编码 / 定价配置 | 通过 |
| 官网 | 数字与仓库实测一致 | 通过（原有 14 处不一致，已全部对齐） |
| 官网 | 平台副本一致 | 通过：165 项，0 缺失、0 漂移 |
| 官网 | 发布面（`check-website-publish-surface.py`） | 通过：166 个已跟踪文件全部过审 |
| 官网 | 外观证据（`check-website-authority.py --require-evidence`） | 通过，证据已重新采集 |
| 官网 | 两份 README 事实一致（`check-readme-claims.py`） | 通过 |
| 官网 | 运行时探针（`capture-website-evidence.cjs`） | **9 项失败**：生态市场页、资产库页、产品页及其 7 种购买状态（见 §4） |
| APP（`mobile/android/`） | 工程现状 | 包名 `app.marguerite.phone`，版本 1.3.1（第 8 版），最低安卓 8.0；最近一次发布构建为 2026-12-02 |
| APP | Gradle 构建 | 通过：发布包构建成功，逻辑单元测试 6 个通过，签名校验通过（v2 签名）；装进模拟器后对 Today / 会话 / Mallow 逐页截图核对（浅色与深色） |

## 2. 本轮已完成的改动

桌面端：

- `DollCompanion.vue`：修复导致前端无法编译的脚本块导出问题。
- `StudioView.vue`：恢复模式切换按钮的鼠标事件。
- `StudioCanvas.vue`：8 处写死的中文改为词条；`CodingWorkspace.vue`：6 处改为词条，六种语言各补对应词条；
  同时修正「收起终端 / 展开终端」两个中文词条的半截转义码。
- `MallowPetWindow.test.ts`：用例钉住白天时钟。宠物窗按系统时钟在深夜 23 点到凌晨 5 点进入「打盹」，
  原用例没有钉时间，深夜运行必然失败。
- `TaskHeartbeatBar.test.ts`：期望时间改为由同一输入按本地时区推出（原用例写死「11:20」）。
- `webui/dist`：重新构建。此前前端因编译错误无法构建，旧产物不含本轮及此前的界面改动。

官网：

- 对齐 14 处与仓库实测不符的数字（以检查脚本的实测值为准）：RPC 方法数 541 → 557；Rust 与前端的代码行数、文件数；
  工具模块数；控制台视图数 56 → 55；模板写死中文的行数 43 → 34；界面语言数 8 → 7（实际只有 7 个语言文件）；
  控制台单测数字更新为本轮实测并更新证据日期。
- `README.md` 与 `README.zh-Hans.md` 的控制台测试基线行同步更新为本轮实测结果。
- 31 个此前未纳入版本管理的官网文件已加入暂存区：后台管理目录 18 个、账户目录 12 个、社区规则页 1 个。
- 修复发布面检查脚本的一个缺陷：它把子目录页面（如 `website/admin/`）的相对链接一律按站点根目录解析，
  导致整批误报死链。现按页面所在目录解析，并新增两条自测用例（自测 16 项全过）。
- 后台页与平台副本重新同步。

## 3. 与远程同步（已完成并推送）

- 2026-12-02 按仓库所有者的决定执行：先把本地改动提交为快照 `b1444da6`（733 个文件），
  再与 `origin/muse-bridge`（`d42ceae5`）合并，合并提交为 `1d382101`，其后是合并后修复提交 `093babb5`。
- 合并时有 63 个文件冲突。六个语言文件按键取并集；其余 57 个文件的冲突块取了本地版本，
  远程在这些冲突块上的改动没有逐个复核，这是遗留的核对项。
- 上述提交加上让提交前检查通过的修复提交 `5b36e4f8`，已于 2026-12-02 推送到远程（`d42ceae5..5b36e4f8`），本地与远程一致。
  前端产物在推送后基于同一提交重新构建成功。验证结果见第 5 节。

## 4. 排定的升级项

### 第一档：让检查全绿

1. 官网运行时探针：不启动网关时有 9 项失败；联网关重采一次仍未通过，失败项还没有逐条读出，
   需要先读出失败项，再区分是环境原因还是页面缺陷。
2. 门禁项数的口径统一：已完成。数字检查脚本改为与 README 事实检查同一套数法（实测 61 项），
   官网文档页与 README 的数字已对齐。
3. 提交前检查：合并后曾有核心库用例失败（决策复用模块 12 个、用量实时计数模块 4 到 6 个），
   以及三道守卫为红（硬编码值门禁、全称断言门禁、前端静默失败守卫），处置经过见第 6 节。

### 第二档：桌面端体验（依据已有审计，尚未实施）

1. 对话页与外壳减负：运行状态只留一个出口，上下文用量、任务入口各收敛为一处，
   输入框一级图标按钮不超过 5 个。依据 `docs/design/2026-11-09-conversation-page-audit.md`
   与 `docs/design/2026-12-02-muse-desktop-reference.md`。
2. 模式切换聚合：四个模式（视频、办公、编程、首页）共用一个切换入口，各模式布局与配色保持差异。
3. 制片台收尾：接线标签在卡片距离近时会压住卡片标题；连续性面板内容少却撑满高度；
   工作流编辑仍是全屏弹窗、一次只能看一个镜头。
4. 模板里仍有 34 行写死的中文（分布在 4 个文件，门禁以「不增长」为底线），逐步转为词条。

### 第三档：APP 与官网内容

1. APP：1.3.0 已落地四支柱信息架构；1.3.1 按 muse 手机端截图做了一轮视觉校准
   （悬浮胶囊底栏、雾蓝底色与无描边白卡、Today 顶部的头像与简报气泡、顶部渐变柔化并配深色夜景）。
   下一步：任务、记忆、证据、设置等其余页面还没有按同一视觉语言逐页核对。
2. 官网：核对下载页的版本号是否与当前引擎版本、APP 版本一致；
   与外部产品的对比表需要重新核实（页面上标注的核实日期是 2026-11-24）。

## 5. 验证状态与未验证的事项

已验证（针对合并后的代码）：

- 前端：类型检查通过；单测 735 个文件中 733 个通过、2 个跳过，7080 个用例通过、0 个失败；生产构建成功。
- 官网与 README 的 8 项检查通过，数字已对齐；密钥扫描通过。
- 核心库「决策复用」模块 18 个用例、用量实时计数模块 10 个用例通过。

未验证或未完成：

- 提交前检查（快档，24 项）在提交 `5b36e4f8` 时通过 24 项、失败 0 项。
  全量档（`--clean --all`，针对同一提交，用时 54 分钟）通过 59 项、失败 6 项：
  设计规范棘轮（字号、动效、断点等指标比基线退步）、前端依赖安全审计、改动归属标记（已在后续提交中修正）、
  Python 引擎 1 个沙箱权限用例（本机环境相关，相关代码在合并前后一致）、服务端多租户与账户用量单测、
  前端端到端测试 11 个用例（宠物页 10 个、制片台选择 1 个）。
- 合并时有 57 个文件的冲突块取了本地版本，远程一侧在这些块上的改动没有逐个复核。
- 官网运行时探针联网关重采仍未通过，失败项没有逐条读出。
- 安卓 1.3.1 已重新构建并在模拟器核对；逻辑单元测试只有 6 个，界面改动靠截图人工核对，没有界面自动化测试覆盖。
- 全工作区代码静态检查此前因桌面壳构建脚本「文件被另一进程占用」未通过，根因未定位。

## 6. 合并后门禁处置（2026-12-02）

本节是硬编码值基线变更记录所引用的证据文档。

- 核心库「决策复用」模块（`core/src/harness/decision_reuse.rs`）：远程带来的 18 个用例里有 12 个失败。
  原因在测试样例：模型版本号写成裸日期，而模型身份的完整性判定要求版本号带前缀（例如 `provider:`），
  于是「应当编译成功」的用例都被拦下。把三处样例改成带前缀的写法后 18 个用例通过，实现代码没有改动。
- 核心库用量实时计数（`core/src/usage/live_counters.rs`）：全量单测里有 4 到 6 个用例失败，失败数随线程调度变化。
  原因是这些用例共用一张进程级登记表，而每个用例开头都会清表，并行时一个用例的清表会抹掉另一个用例刚登记的记录。
  给该模块的测试加了一把串行锁（先取锁、再清表），之后 10 个用例通过，实现代码没有改动。
- 静态检查：`decision_reuse.rs` 测试里假调度器的字段类型嵌套过深，抽成一个类型别名。
- 前端静默失败守卫：模式页与工作区模式状态仓库里有 3 处读写本机存储失败后不报告，补了带上下文的告警。
- 硬编码值门禁：登记 8 条、释放 6 条失效条目，每条都有变更记录。
  新登记的是服务端治理接口的分页默认值（20、50）、前端测试结果解析里的单位换算进率（1000）与正则组序号（3），
  以及官网审核页占位示例文字里的耗时样例；释放的 6 条是模式页与 MCP 目录数据里已不再出现的字面量。
- 全称断言门禁：两份设计文档各补一处，一处写明新面板清单的范围边界，一处把 CSS 尺寸字面量标为代码。
- 遗留风险：硬编码值基线里有 850 条的到期日是 2026-12-04，到期前若不迁移或续期，这道门禁会重新变红。

### 6.1 动效时长令牌化后的 12 条失效条目 prune（2026-12-02）

宠物伴侣 / 编码工作区 / 模式页 / 制片台四个组件的呼吸·环境动效时长字面量已统一令牌化：
用法处改引 `webui/src/assets/foundation.css` 的 `--dur-ambient-*` / `--dur-pulse` / `--dur-slow`
（ DollCompanion 的 bob/breathe 另落局部令牌 `--doll-bob` / `--doll-breathe`，CSS 自定义属性定义行按扫描口径豁免）。
字面量在工作树已无生产命中，对应 12 条基线挂账成为失效条目，经
`python scripts/check-hardcoded-values.py --prune-stale` 正规释放（cap 1107 → 1095），
每条在 `change_log` 登记 `action=prune`，evidence 指回本节。逐条归因如下，全部是令牌化衰减，无一条为变绿而删：

| # | 文件 | 字面量 | 令牌化去向 |
|---|---|---|---|
| 1 | `webui/src/components/marguerite/CodingWorkspace.vue` | `2.4s` | `coding-breathe` → `var(--dur-ambient-2400)` |
| 2 | `webui/src/components/marguerite/DollCompanion.vue` | `0.7s` | `doll-hop` → `var(--dur-ambient-700)` |
| 3 | `webui/src/components/marguerite/DollCompanion.vue` | `0.9s` | `doll-bounce/twinkle/wave` → `var(--dur-ambient-900)` |
| 4 | `webui/src/components/marguerite/DollCompanion.vue` | `1.2s` | `doll-petted` → `var(--dur-slow)` |
| 5 | `webui/src/components/marguerite/DollCompanion.vue` | `1.8s` | `doll-pulse` → `var(--dur-pulse)` |
| 6 | `webui/src/components/marguerite/DollCompanion.vue` | `2.2s` | `doll-pulse` → `var(--dur-ambient-2200)` |
| 7 | `webui/src/components/marguerite/DollCompanion.vue` | `2.4s` | `doll-zzz` → `var(--dur-ambient-2400)`；bob/breathe 落局部令牌定义 |
| 8 | `webui/src/components/marguerite/DollCompanion.vue` | `2.8s` | `doll-bob` → `var(--dur-ambient-2800)` |
| 9 | `webui/src/components/marguerite/DollCompanion.vue` | `3.2s` | `doll-bob/glance` → `var(--dur-ambient-3200)` |
| 10 | `webui/src/components/marguerite/DollCompanion.vue` | `4.8s` | `doll-dozing` → `var(--dur-ambient-4800)` |
| 11 | `webui/src/components/marguerite/ModesView.vue` | `2.4s` | `modes-breathe` → `var(--dur-ambient-2400)` |
| 12 | `webui/src/components/marguerite/VideoCanvas.vue` | `2.4s` | `vc-breathe/vc-shimmer` → `var(--dur-ambient-2400)` |

### 6.2 接线审计 B 轴：briefProfile.* 三条「有实现无发运消费者」挂账登记（2026-12-02）

`scripts/audit-wiring.py` 的 B 轴（`B_implemented_no_shipped_consumer`）棘轮本轮报红：
基线 7 条 → 实测 10 条，新增 `briefProfile.list` / `briefProfile.save` / `briefProfile.remove`。

事实核定（只读扫描，非估）：

- 这三个方法在工作树 `core/src/gateway/protocol.rs` 的 `SUPPORTED_METHODS` 新声明（HEAD 无），
  实现位于 `core/src/gateway/brief_rpc.rs` 的 `profile_list / profile_save / profile_remove`，
  是简报模板（profile）管理面，与已接通的 `brief.distill/get/update/confirmRun` 同属简报功能批次。
- 发运侧 `webui/src` 对 `briefProfile` 零字面消费：`useBriefState.ts` 只把 `profileId` 当作
  `brief.distill` 的可选入参（L456 注释明示「可选参数本期不发」），模板的列/存/删管理 UI 本期未建。
- 因此三条属「后端管理面已落地、配套 UI 延后批次」的已知挂账，与基线既有的 `pet.*`（宠物动作面，
  6 条）和 `agent.roles.set` 同一性质——有实现、发运 UI 暂无消费者，而非幽灵声明（A 轴为 0）。

处置（按任务授权的「该轴有基线登记机制则正规定格登记 reason」）：

- 在 `scripts/wiring-baseline.json` 的 `B_implemented_no_shipped_consumer` 列表登记这三条，
  与 `pet.*` 同列挂账；**不改 `audit-wiring.py` 判据**，棘轮「只准减不准增」对后续新增债务依旧生效。
- 解锁条件：后续批次建模板管理 UI（webui 消费 `briefProfile.list/save/remove`）后，三条自然退出 B 轴，
  届时用 `python scripts/audit-wiring.py --update-baseline` 向下重生成基线。
- 边界说明：`research(1)/serve(2)/vault(2)` 是脚本的 `[INFO] thin_modules`（1-2 处生产引用提示），
  非 FAIL 轴、不影响退出码，无豁免登记机制，本轮不处置。
