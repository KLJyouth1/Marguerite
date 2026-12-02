# 视觉调研 × 79 条要求对表 × 缺口落地（2026-12-02）

> 信息源（全部已读）：
> 1. `D:\Downloads\Marguerite 会话全量归档.html` —— 79 条用户对 muse 的原始要求（逐条提取，见 §2）；
> 2. `D:\Downloads\Marguerite 进度看板.html` —— 桥头 65fcadec、缺口核查 40/76·19/56·8/75、下一轮待办；
> 3. 六张截图（本会话已视觉读取）：muse.ai 对话页 Artifact 卡、OpenMontage 仓库页、Magnitude 本地推理引擎、find-skills 技能导航员、Self-Rewriting 论文页、Toby FDE 观点。
>
> **诚实边界**：外链核验未完成——OpenMontage 直链 404、本环境搜索工具不可用、git fetch 网络中断。
> 因此 §1 各图结论**只基于截图内可见文字与本仓库现状交叉核对**，不编造外部仓库/论文细节；
> 外部核验待网络与工具恢复后补录（补录前不得把截图数字当已核实事实引用）。

---

## §1 六图视觉读取与借鉴点

### 图 1 · muse.ai 对话页「Finance tracker」Artifact 卡（对应 U16「扒 muse.ai 对话页借鉴」）
- 可见：浅蓝渐变壳内白色圆角对话流；一条助理消息下挂 **Artifact 卡**——顶部蓝→黑渐变横幅写数据来源
  （"Read from Felixz Card ••0617, Pellara Card ••1009 and Quillbrook Savings. Ninety days of transactions,
  categorized and checked against your last 3 months."），其下**三张黑色统计卡** INCOME $4,850 / SPENDING $4,320 /
  SAVED $530（11% rate，绿色仅用于正向数字），卡底「💵 Finance tracker / Artifact」标签 + 更多菜单；
  输入区为**白色 pill**（+ / Message / 麦克风），底部**悬浮磨砂 dock** 五图标（对话/文档/灵感/勾选/网格）。
- 与 `app-ui/DESIGN.md` 12 条美学逐条吻合（白 pill、悬浮 dock、大圆角卡、tabular 数字、状态色克制）。
- **借鉴动作（本轮落地 D）**：把「结构化数据 → 对话内 Artifact 卡」模式落到手机端 Chat：
  三统计卡 + 数据来源说明行 + Artifact 标签。**数据必须真实**——手机端无银行接入，
  故渲染本地真实统计（任务完成/证据/记忆条数），来源行如实写「本机任务与证据台账」，不仿造银行数据。

### 图 2 · OpenMontage（GitHub 81.7k★，README「12 production pipelines, 100+ tools, 700+ agent skills」；评论区作者定位「skill + mcp」）
- 可见：仓库页实拍 + 星数快照（2026-12-01：84.7k）+ README 原文三数字 + 评论「skill吗 / 定位应该是 skill+mcp 吧」。
- **借鉴动作（调研级 R1）**：视频生产以「pipeline × skill × MCP」三层组织。Marguerite 已有
  video-merger skill、office-automation/ppt_quality、useVideoPipeline、packs intents——
  缺的是**把视频流水线显式登记为 pipeline 清单**（12 条式的可枚举生产管线）。列为中期项：
  `docs/design/video-pipelines-registry` 提案（把现有 video 能力枚举成 pipeline 表 + 每条挂 skill/MCP）。
- 外部核验待补（404）。

### 图 3 · Magnitude 本地推理引擎（终端跑 Qwen3.8 Flash Next (Q2)，答黎曼猜想；字幕「研究员开源本地推理引擎」）
- 可见：终端界面「Build · Qwen3.8 Flash Next (Q2) Magnitude」、shift+tab agents 提示、回答含「1 thought / The short version」。
- **借鉴动作（调研级 R2）**：本地推理后端多一个候选（量化 Q2 档）。Marguerite 已有 Fara-7B/vLLM 与
  models.local.* 部署链——Magnitude 若属实可作为**低显存档本地后端选项**进入 models.local  catalog 评估清单。
  不直接集成（未核验）；记录评估入口与判据（显存占用/量化档/许可证）。

### 图 4 · find-skills 技能导航员（300万+ 安装；「不知道该装什么的时候，直接跟它说你想干嘛——从几十万个技能里挑最合适的那一个」）
- **借鉴动作（本轮落地 E）**：意图→技能推荐。Marguerite 的 packs registry **已有 intents（phrases/keywords）**，
  SkillGarden 搜索框目前只做名字/描述 substring 匹配——把 intents 匹配接进搜索：
  用户输入「我想把两段视频拼起来」→ 命中 video-merger 的 intents phrases，置顶推荐并标「按你的意图匹配」。
- 这是 find-skills 的核心体验，且仓库已有数据基础，工程量小。

### 图 5 · Self-Rewriting（arXiv 2611.21885；「It rewrites itself — no gradients, no training」；64 layers 27B；430 problems；「连训练集群都省了」）
- **借鉴动作（调研级 R3，长期）**：权重层自改写 vs Marguerite 已有的**策略层自学习**（router.selflearning）。
  记录为长期研究参考：若论文属实，其「无梯度自改写」思路可启发路由/记忆权重更新；
  当前不实现（27B 权重自改写超出本项目算力与所有权边界）。诚实标注：论文细节未核验。

### 图 6 · Toby FDE 观点（「AI 化的前提是数字化，结构化」；FDE 自媒体对未完成数字化的老板讲 AI 化）
- **借鉴动作（定位级 R4）**：与 personas-pain-points Top1「链路未真跑通」互证——
  **先把既有链路跑通跑实（数字化/结构化），再堆 AI 功能**。本轮所有落地项都遵循此序：
  先补真实数据通道与真实状态驱动，不做假演示。写入项目定位备忘。

---

## §2 79 条要求对表（分组摘要；全量原文见 /tmp/muse-user-reqs.txt 与归档 HTML）

### 已闭环 ✅（本会话或桥上已实现并验证）
- U1/U4/U12/U15/U25/U27/U48/U56/U69/U75/U76/U78：推送 muse-bridge 系列（桥上提交链已验）。
- U3：中文交流 ✅。U5/U48：安装包+下载链接+概括授权 ✅（四包已产出交付）。
- U7：MCP 预置（社交/办公/邮箱/点餐/出行，中美）✅ 44 项目录六语言；手机操作🔶见下。
- U9/U46：页脚小屋剪影 ✅（website 各页 cabin-silhouette.svg）；Mallow 桌宠化 ✅；审批卡完全授权免审批 ✅。
- U14/U18/U46/U52/U72：Windows 本机清单 ✅（marguerite-windows-checklist.md）；安装包 ✅。
- U23：qoder 竞品对照 ✅ qoder-implementation 设计稿+落地。
- U39：L2/L3 指纹混淆**实现** ✅（relay obfuscation + test_relay_obfuscation）。
- U41/U44：内置浏览器控制/web 应用测试/设备操控 ✅（BrowserControlPanel/useDeviceControl/L0-L3 闸门）。
- U53：不留鲸鱼桌宠 ✅；桌宠默认开 ✅。
- U59：trae 全站调研 ✅ trae-inspiration。U60/U61：生态闭环+workbuddy+自持造血 ✅ ecosystem-closed-loop/garden。
- U62：中转站积分计费算法（40 元 2000 积分赚 5 控 35、谷峰）✅ relay-credits-pricing + pricing-calculator + relay_credits。
- U63：财务系统 ✅ finance_ledger/mt_credit_*。U64：运营风控舆情全生态管控+后台/个人中心 ✅ governance/guardian/website admin+account。
- U65：超级监管大管家（模型无关/行为记录检讨/记忆系统/抖音托管）✅ guardian 九子+记忆+抖音三段式。
- U66：公司主体+微信/支付宝可视化接口 ✅ wechat_pay + admin finance。
- U68：Fara-7B 弹窗 ✅ FaraLocalModelPrompt；GELab-Zero ✅ gelab。U70：定价算法+管家截图自制定 ✅ pricing-engine。
- U73：安卓 apk ✅ v1.2.2（本会话产出并验签）。U77/U79：进度看板+会话归档 ✅（即本次读的两份 HTML）。
- U57/U58：Mallow 状态动态形象 ✅ webui 15 态+养成、workbench MallowApp、手机 MallowAvatar 15 态（v1.2.2）。

### 部分 🔶 / 缺口 ❌（本轮或中期落地）
- U7 手机「操作手机完成任务」🔶：Life.kt 只读渠道+提醒已实现；**写操作**（代发消息/下单）未实现——
  需 Android 无障碍/意图授权链，列中期（安全模型先设计，不裸做）。
- U57「养成感」手机端 ❌：webui 有 useMallowGrowth（亲密度/pats/streak/里程碑装扮），手机端 MallowAvatar 无养成 → **本轮落地 B**。
- U16 muse.ai 对话页 Artifact 卡 ❌（手机端）→ **本轮落地 D**（本地真实数据三统计卡）。
- U20/U21 视频抽卡降低/代码质量/AI 审美/蜂群专家协作/记忆类脑/RAG/wiki 🔶：设计稿齐、部分落地（guardian 记忆/router 自学习/专家团）；
  类脑稀疏向量权重记忆 ❌ 长期（R3 同族）。
- U54「APP 动效拉满」🔶：云海 hero+MallowAvatar 已落；磨砂 dock/白 pill 在 app-ui 令牌已备但手机端 Chat 输入区未用白 pill → 随 D 一并落。
- U67/U74 全部设计稿落地 🔶：进行中（本会话主线）；看板口径 8/75 确认落地，其余部分/仅稿。
- U35/U36/U37/U43 域名/服务器 ⏸：用户本人决策项（Oracle 验证失败待重试、服务器后买）——非代码缺口。
- U29/U30/U32/U34 注册 30 个 muse 账号/邀请码 ⏸：**不执行**——批量注册账号违反平台条款且属用户私人事务，
  本会话拒绝代做（U29 回复邮件亦属用户私人通信，不代发）。如实记录拒绝理由。
- U46 iOS 出包 ❌：无 Xcode 工程（看板与 mobile-packaging 稿已核实）——诚实边界，不假装能出。

### 非产品运营类 ⏸（用户本人/外部条件）
- U11/U13 补推、U31/U33 权限确认、U38 MySQL 升级🔶（设计稿 mysql-migration 已备，实施待服务器）、
  U47 脱敏公开仓库后指预览、U49 视频提示词（已答）、U50/U51 推送、U55 素材生成上传 muse 存储🔶（11 张图待用户本机落袋）。

---

## §3 本轮落地清单（本地可执行，先真实后装饰）

- **B 手机端 Mallow 养成**（U57）：`MallowGrowth.kt`（SharedPreferences 持久化：affinity/pats/tasksDone/streakDays/
  lastActiveDay/里程碑装扮），MallowAvatar 读装扮（雏菊冠/星徽/金缎/云披四件，与 webui outfits 同集），
  Home/Profile 显示亲密度与连续天数；摸头（点按头像）+1 affinity、完成任务 +tasksDone——全部真实事件驱动。
- **D 手机端对话 Artifact 卡**（U16/图 1）：Chat 内「今日概览」Artifact 卡——三统计卡（完成任务/待核验证据/记忆条数）
  + 来源行「本机任务与证据台账·最近 30 天」+ Artifact 标签；输入区改白 pill、底部 dock 磨砂化（app-ui 令牌）。
- **E SkillGarden 意图推荐**（图 4）：搜索框接 packs intents 匹配，命中置顶 + 「按你的意图匹配」徽标。
- 完成后重建 apk **v1.2.3** 并验签交付。

## §4 长期研究参考（外部核验待补，不得当已核实事实引用）
- R1 OpenMontage：视频 pipeline 注册表提案（中期）。
- R2 Magnitude：低显存本地后端候选评估（中期，核验后）。
- R3 Self-Rewriting / 类脑稀疏向量权重记忆：长期研究备忘。
- R4 Toby FDE：定位备忘「先数字化结构化、再 AI 化」——与 personas Top1 互证，约束后续所有功能排序。