# Marguerite Next · 四支柱信息架构与全新版设计（2026-12-02）

> 状态：设计稿 + **本轮已落地**（手机 v1.3.0 / 桌面 CompanionPanel）。
> 灵感真源：用户提供的 muse.ai 三端截图 8 张（视觉读取见
> `visual-research-and-requirements-audit-2026-12-02.md` §1 与本轮补录）+
> muse 桥上设计稿族（app-ui/DESIGN.md 12 条美学、app-visual-refresh 云海令牌）。
> 原则：**先真实后装饰**——所有面板数字读本地/网关真实状态，断连显示「—」，不造假。

---

## §1 信息架构：四支柱 + 会话

muse.ai 的右 panel / 移动顶 segmented 给出同一套四支柱：**Today / 任务 / 记忆 / 角色**。
Marguerite 将其落为两端一致的主导航，会话保持独立支柱（产品核心动作）：

| 支柱 | 手机（v1.3.0 已落地） | 桌面（CompanionPanel 已落地） | 数据真源 |
|---|---|---|---|
| Today | 底栏 tab「Today」= 原 Home 升级：问候+养成头像+**倒计时计划卡**+**团队与桌面卡**+**证据入口卡**+安静雏菊+简报 | panel tab：运行/审批 chips（断连「—」）+ 四支柱快捷入口 + 养成摘要 | 本机 tasks/evidence/desktop.progress；桌面 appStore.approvalCount + sessions runStatus |
| 会话 | 底栏 tab（不变）+ Artifact 卡 + 白 pill 输入 | 主路由 /chat（不变） | 本机规则引擎 / 网关 |
| 任务 | 底栏 tab + **定时任务区**（带截止日任务，如实标单次）+ **为你推荐**（规则驱动三卡，点+建任务） | panel tab 复用 CronView（真定时视图） | 本机 tasks.due / 网关 cron |
| 记忆 | 底栏 tab = **文件夹总览**（事实/偏好/承诺/灵感/情绪/置顶 六文件夹+计数）+ **摘要叙事**（规则生成）；全量列表降为子路由 MemoryAll(tag) | panel tab 复用 MemoryView | 本机 memories.tag / 网关 memory |
| Mallow | 底栏 tab = **陪伴角色页**：渐变头+状态头像+「从 X 起陪伴·第 N 天」+ 动态/日记 segmented + 成长摘要 + 设置/账号/关于入口 | panel tab：DollCompanion 形象 + 养成 + 进 /mallow-pet | MallowGrowth（两端同键同阈值）/ useMallowGrowth |

证据、设置、账号、关于降为**子路由**（入口在 Today 卡 / Mallow 页内），不再占底栏——
底栏五席留给五支柱，符合 muse.ai「四 tab + 会话」的心智。

> 2026-12-03 补：**本地虚拟机**卡位落 Today 支柱（桌面 webui `VmConsole` 视图 + APP Today 卡片），
> 数据源只接 `sandbox.setup.status` / `sandbox.provider.capabilities` 真实四态探测（未开通显示
> 「可开通」入口卡，断连「—」，不造运行数字）；设定与契约见 `2026-12-03-local-vm-architecture.md`。

## §2 布局规格（照截图逐条）

- **渐变头/背景**：桌面 panel 与手机角色页头用云海晨光渐变（`CloudseaGradient` /
  webui `--app-gradient` 族），只作装饰面；正文色仍走语义令牌（12 条美学纪律不变）。
- **segmented 控件**：pill 容器 + 选中白底（手机 Mallow 页动态/日记；桌面 panel 四 tab）。
- **卡片**：24dp 圆角（手机 MqCard）/ `--radius-md`+（桌面）；统计卡黑底白字、正向数字绿
  （Artifact 卡三统计，照图 1）；文件夹卡图标+名+计数（照图 4）。
- **倒计时计划卡**（照图 6）：标签「计划」+ 日期右对齐 + 标题 + 大数字「N 天后到期」+
  步骤 chips（≤7，完成态 accent）+ 整卡可点进任务详情。
- **定时任务列表**（照图 5）：时钟图标 + 标题 + 右侧时间；循环能力**如实标单次**
  （本机无 cron 模型，不假装）；桌面 CronView 已有真循环。
- **为你推荐**（照图 5）：规则三卡（优先简报/待核验检查/灵感变任务），每卡 + 按钮建真实任务。
- **角色页**（照图 7）：陪伴起点日期 + 天数（MallowGrowth.COMPANION_SINCE_KEY 首访落一次）；
  动态 = 近 7 天真实事件（建任务/记记忆）按日分组；日记 = 置顶记忆（如实标签）。
- **记忆摘要叙事**（照图 4「我认识你…」）：规则模板生成，计数与最近一条可核对，不联网不编造。

## §3 素材清单（自生成，已落代码矢量）

本轮素材全部**代码绘制矢量**（无外部位图依赖，符合「缺素材自己生成」）：
- Mallow 15 态形象 + 四件装扮（雏菊冠/星徽/金缎/云披）：`MallowAvatar.kt` Canvas（手机）/
  `DollCompanion.vue` SVG（桌面），两端同集。
- 文件夹图标六枚：Material rounded 图标（Description/Tune/Handshake/Lightbulb/Favorite/PushPin）。
- 渐变/光池/虹彩环：`AppChrome.kt` 令牌（与 webui macaron tokens 逐值一致）。
- 待补位图（用户本机落袋，链接已过期不阻塞）：11 张官网/webui/App 图（看板清单），
  落位后按登记文档 §五接线；本轮所有新面板**不依赖**这些位图。
  边界：仅指本文件登记的新面板；未登记的面板与后续新增面板不在本句范围内，未核验。

## §4 本轮落地与验证

- 手机 v1.3.0（versionCode 7）：Nav 四支柱重构 + MemoryHomeScreen + MallowScreen +
  Home Today 三卡 + Tasks 定时/推荐区 + MallowGrowth 陪伴起点；Kotlin 编译绿、单测绿、
  签名与既有证书一致（覆盖升级）。
- 桌面：`CompanionPanel.vue`（四 tab，复用 CronView/MemoryView 真视图）+ App.vue 顶栏按钮；
  vue-tsc 0 错、i18n 六语言对齐（companion.* 22 键）、颜色守卫绿。
- 诚实边界：手机定时任务无循环模型（标单次）；记忆摘要为规则叙事非 LLM；
  桌面 panel 的 Today 不重复造运行计数（复用顶栏同源 computed）。

## §5 下一轮（中期）

- 手机循环任务模型（cron 表达式 + AlarmManager 重排）→ 定时区升级真循环。
- 记忆文件夹自定义（用户建文件夹/移动记忆）→ 现六类为内置默认。
- 桌面 panel Today 嵌入真 Today 视图（现 chips+快捷入口为入口级）。
- muse.ai「灵感」按钮语义：会话内一键把当前回答存为灵感记忆（手机已有灵感 tag，可接按钮）。