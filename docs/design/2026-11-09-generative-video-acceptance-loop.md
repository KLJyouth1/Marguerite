# 生成式视频 / 短剧 · 机器验收回路设计

> 日期：2026-11-09
> 状态：**设计稿。未实现、未迁移、未做任何阈值校准与命中率实测。本文不改 `core/`、不改 `webui/`、不建表、不接 RPC。**
> 配套机器可读契约：[`2026-11-09-generative-video-acceptance-loop.schema.json`](2026-11-09-generative-video-acceptance-loop.schema.json)
> 触发背景：用户对 AI 短剧的反馈是「没有信任感、不像生活、像在演；眼神表情神态动作没做好，要抽很多次卡」。
> 本文只解决**评价与重抽的组织方式**，不承诺模型能力提升。

---

## 0. 一页结论

**根因不是「模型不会演」，是三次信息丢失。**

| 丢失点 | 现状 | 后果 |
|---|---|---|
| 重抽不带上次失败信息 | 上一版候选被判「不像」后，只留一句自然语言抱怨；新一版提示词与旧版几乎同构 | 同一个失败被反复付费复现 |
| 重抽一次动多个变量 | 一次同时改景别、情绪、手部描述；变好也说不清是哪句起效 | 无法累积经验，只能继续抽 |
| 没有自动验收 | 全部判断压在人身上，人成为串行瓶颈与成本上限 | 「抽很多次」是唯一可用手段 |

**本回路的三条硬约束（后续所有设计都从这三条推导）：**

1. **一次只动一个变量**：一轮生成 = 一个 `lock_id`；一次重抽 = 恰好一个叶子参数变更 **或** 恰好一次锚图重钉。
2. **只按这一维重抽**：rubric 的每个判定维度各自声明「允许改哪些路径」，重抽计划的变更集必须被该维度路径集合完全包含。
3. **人只做判断**：`GREEN` 永不出现在人工队列；人只处理 `YELLOW` / `RED`，且每条必须能在 15 秒内、不看视频只看证据帧就能拍板。

**四道闸，逐级变贵：**

```
剧本/分镜 ──[闸0 可行性筛]──> 关键帧 ──[闸1 静帧筛]──> 视频候选×N ──[闸2 整镜筛]──> 人工队列
            查 EDG 已知坑              R0/R1/R4/R5              全维度 rubric            只判黄红
            （不花钱）                 （比视频便宜一个量级）     （排序选优，不新增付费）
```

设计目标不是「一次生成就对」，而是**把「人对每一版都得看」压成「人只看机器拿不准的那几版」**，且每次付费都携带上一次的失败结论。

## 0.1 目标、范围与验收

**目标（三条，都可度量）**

1. **人的负担下降**：`human_verdicts_per_episode` 相对现状下降，且队列里只剩 `YELLOW/RED`。
2. **付费轮次下降**：`paid_rounds_per_shot` 下降，`first_pass_green_rate` 上升。
3. **可归因**：每一次重抽都能机械校验「只动了一个变量、且挂在唯一维度上」，不存在说不清哪句起效的重抽。

**不在目标内**：不承诺模型能力提升；不改剧本创作质量；不含配乐与成片剪辑。

**范围（本版边界）**

- 覆盖：单镜的**生成 → 验收 → 重抽 → 归因**闭环，以及它在分镜画布上的呈现。
- 不覆盖：剧本本体质量、跨集演员调度、发行与审核合规。
- 交付形态：只出设计与 schema，**不改 `core/`、`webui/`、`pyengine/`**。

**验收（怎样才算这版设计站得住）**

| 验收项 | 判据 | 当前状态 |
|---|---|---|
| 契约自洽 | schema 通过 Draft 2020-12 元校验，且文档示例能通过校验 | 已达成（见 §9.4 证据） |
| 链接可点 | 文中每个相对链接都指向真实存在的文件，行号不越界 | 已达成（`check-doc-links.py` 全绿） |
| 可实施 | 六项设计各自落到具体既有文件/新增模块，且有明确不变量 | 已达成（§9.1、§9.2） |
| 有效 | 30-50 个真实镜头的离线回放：`GREEN` 人工翻案率 ≤ 10%、`RED` ≤ 5% | **未做，本文不声称有效** |
| 省成本 | 集级台账 `cost_per_accepted_second` 相对现状下降 | **未做，无数字** |

## 0.2 里程碑与风险

**里程碑（按依赖排序，不给日期）**

| 阶段 | 产出 | 依赖 |
|---|---|---|
| `M0` | 本文 + schema（契约冻结） | 无 |
| `M1` | 角色卡与 `ShotPlan` 数据结构 + 工作区落盘 | `M0` |
| `M2` | 闸1 静帧筛（`R0/R1/R5` 可判定） | `M1` |
| `M3` | 闸2 整镜 rubric + Best-of-N 排序 | `M2` |
| `M4` | 单维重抽校验 + 打回额度 + 升级阶梯 | `M3` |
| `M5` | EDG 失败归因节点 + 集级台账 | `M3` |
| `M6` | 分镜画布（红黄绿 / 候选格 / 单维入口） | `M3` |

`M2` 先于 `M3` 是有意的：静帧筛最便宜、覆盖面最大，先把最贵的那一半失败挡在视频付费之前。

**风险与缓解**

| 风险 | 后果 | 缓解 |
|---|---|---|
| 阈值未校准 | 误杀（`GREEN` 被翻案）或漏放（烂镜头自动通过） | 上线前必须离线回放标定；达不到 §4.5 的翻案率就不进 `GREEN` 自动通道 |
| 供应商槽位语义变化 | 身份锚被静默屏蔽，一致性崩 | 槽位语义写进契约并做启动自检；`input_image` 与 `input_reference` 同时非空视为配置错误 |
| 机器评分与人判断系统性偏离 | 人反而更累（要复核全部） | 抽样复核 `GREEN`，偏离超阈值即降回人工；rubric 升版本重校 |
| Best-of-N 放大成本 | 抽卡更贵，违背初衷 | N 由失败率驱动且硬上限 4；闸1 先行；集级 1.5 倍即停 |
| 过度拟合 VLM 偏好 | 分数高但人仍觉得「像在演」 | `E1/E2/E3` 不并入分数、保持人工三态；分数不显示给用户 |

---

## 1. 现状盘点：能复用的与缺的

### 1.1 已有能力（均已核实到具体代码行）

| 能力 | 落点 | 对本回路的用途 | 裁决 |
|---|---|---|---|
| 生视频（同步 + 异步任务轮询 + 落盘登记） | [`video_gen.rs#L43-L55`](../../core/src/tools/video_gen.rs#L43-L55)、[`#L287-L402`](../../core/src/tools/video_gen.rs#L287-L402)、[`#L479-L563`](../../core/src/tools/video_gen.rs#L479-L563)、[`#L567-L744`](../../core/src/tools/video_gen.rs#L567-L744) | 唯一「付费提交」出口；本回路不新开 HTTP 通道 | **复用**：所有候选都走 `VideoTransport` |
| 生图 | [`image_gen.rs#L38-L90`](../../core/src/tools/image_gen.rs#L38-L90)、[`#L222-L312`](../../core/src/tools/image_gen.rs#L222-L312) | 闸1 的关键帧来源 | **复用** |
| 媒体能力解析（provider / kind） | [`media_capability.rs`](../../core/src/model/media_capability.rs)（`video_gen.rs` 顶部 `use`） | 升级阶梯里的换供应商 | **复用** |
| 事后镜头切分 + 剪辑计划 | [`media_edit.rs#L100-L191`](../../core/src/tools/media_edit.rs#L100-L191)、[`#L538-L600`](../../core/src/tools/media_edit.rs#L538-L600)、[`#L918-L1137`](../../core/src/tools/media_edit.rs#L918-L1137) | 抽帧/切点检测/时长核对的现成 ffmpeg 通道 | **复用工具，不复用数据模型**（见 1.2） |
| 分镜到成片的固定 DAG（19 个编号步骤，原文编号 13 重复一次） | [`meta-short-drama/SKILL.md#L2013-L2100`](../../pyengine/src/opensquilla/skills/bundled/meta-short-drama/SKILL.md#L2013-L2100) | 已有「剧本→分镜→每镜首帧→每镜视频→合并→字幕」骨架，且第 3/4/5 步已是「人工评审 + 确定性意图解析」 | **复用骨架**，在每镜前后插入闸1/闸2 |
| 全阵容身份锚 `reference.png` | [`#L2047-L2052`](../../pyengine/src/opensquilla/skills/bundled/meta-short-drama/SKILL.md#L2047-L2052) | 每集一次出图，生成全阵容中性背景站位图当每镜通用 IDENTITY 锚；原文明确说这是为了防止「逐镜重掷出细微不同的角色设计」 | **复用机制**，升级为结构化角色卡 |
| 单镜生成的双参考契约 + Assets Mapping 前缀 | [`seedance-2-prompt/SKILL.md#L79-L88`](../../pyengine/src/opensquilla/skills/bundled/seedance-2-prompt/SKILL.md#L79-L88)、[`meta-short-drama/SKILL.md#L2059-L2073`](../../pyengine/src/opensquilla/skills/bundled/meta-short-drama/SKILL.md#L2059-L2073) | 每镜传两张参考：`reference[1]`=阵容锚（身份/剪影/发型/服装），`reference[2]`=本镜构图锚 | **复用**，槽位仲裁见 §3.2 |
| 付费提交不自动重试 | [`seedance-2-prompt/SKILL.md#L82`](../../pyengine/src/opensquilla/skills/bundled/seedance-2-prompt/SKILL.md#L82)、[`meta-short-drama/SKILL.md#L2053-L2057`](../../pyengine/src/opensquilla/skills/bundled/meta-short-drama/SKILL.md#L2053-L2057) | 付费 POST **永不**自动重试（歧义响应可能已计费）；只有拿到 job id 之后的轮询失败可重试同一作业 | **复用为不变量**：Best-of-N 必须显式扩 N，不能藏在重试里 |
| 确定性同意门（proceed / hold / cancel / revise） | [`normalize.py#L501-L521`](../../pyengine/src/opensquilla/skills/bundled/short-drama-review-normalizer/scripts/normalize.py#L501-L521)、[`#L611-L644`](../../pyengine/src/opensquilla/skills/bundled/short-drama-review-normalizer/scripts/normalize.py#L611-L644) | 升级阶梯中任何「再加钱」的动作都要经它 | **复用为付费闸** |
| 素材引用契约（sha256 + scope + mime + size） | [`attachment_refs.py#L13-L35`](../../pyengine/src/opensquilla/attachment_refs.py#L13-L35) | 角色卡所有锚图/嵌入向量的引用格式 | **复用** |
| 素材落盘（路径逃逸防护 + 磁盘预算） | [`attachment_workspace.py#L83-L106`](../../pyengine/src/opensquilla/attachment_workspace.py#L83-L106) | 角色卡与候选的落盘 | **复用** |
| 产物登记（`record_artifact` / `GENERATED_KIND`） | `core/src/tools/file_change.rs` | 候选与验收结论进产物台账 | **复用** |
| EDG（精确匹配复用 + 质量基线 + 退役策略） | [`edg.rs#L156-L175`](../../core/src/harness/edg.rs#L156-L175)、[`01-edg-schema.md#L132-L156`](harnessmm/01-edg-schema.md#L132-L156)、[`#L494-L528`](harnessmm/01-edg-schema.md#L494-L528) | 失败归因的存储与晋升机制 | **复用机制，扩展节点类型**（见 §6） |
| 视觉证据原语（modlens / diff / grounding / stitch / evidence） | `core/src/vision/*.rs` | 静帧比对、bbox 定位、多机位证据 | **复用**（路线图已列为 A1/A4） |
| 前端只做投影的纪律 | [`media-edit/model.ts#L1-L6`](../../webui/src/features/media-edit/model.ts#L1-L6) | 分镜画布同样只投影后端状态 | **复用纪律** |
| 已规划的 P0/P1 咬合点 | [`video-insights-workbench-roadmap.md#L99-L107`](../video-insights-workbench-roadmap.md#L99-L107)、[`#L151-L159`](../video-insights-workbench-roadmap.md#L151-L159) | A1 红队盲审、A2 蓝图门、A4 抽帧自审、F3 蓝图门 UI、F4 对比视图 | **本文是它们的镜头级落地细化** |

### 1.2 缺什么（这些是本设计必须新增的，不是已有能力的别名）

| 缺口 | 证据 | 影响 |
|---|---|---|
| **计划镜头实体** | `media_edit.rs` 的 `ShotAnalysis` 是**对已有素材**跑 ffmpeg 切点检测（L538-L600），`EditPlan` 是剪辑段（L175-L191）；全仓无「尚未拍摄的镜头计划」结构 | 没有可被 rubric 对照的 `expected`，就无法自动判定 |
| **角色卡 / 服装发型状态** | Rust 侧 `Persona`（`agent/profile.rs`）是 LLM 人格，不是短剧角色；现有一致性手段只有一张 `reference.png` + 每镜重复提示词文本 | 服装换场、发型变化、道具持握状态无法跨镜头核对 |
| **嵌入与相似度比对** | 全仓无 face/outfit/hair embedding 管线 | R1 人物一致性只能靠 VLM 主观判断 |
| **rubric / 评分** | 全仓 `rubric|best-of|candidate_pool` 零命中 | 无分维度结论，也无「哪一维不合格」 |
| **Best-of-N 与候选池** | `seedance-2-prompt` 明确「付款提交不自动重试」、`meta-short-drama` 每镜一次 | 没有候选就没有排序，「选优」这一步不存在 |
| **失败归因资产** | EDG 现有节点面向「动作/参数/守卫」的代码任务，`quality_metric` 枚举为 `pass_at_1 / artifact_completeness / runnability / custom_deterministic` | 没有「某种镜头签名的某类失败 → 某条提示词补丁」的节点 |
| **分镜画布** | `webui` 的 media-edit 是线性段列表 | 没有镜头级红黄绿、候选网格、单维重抽入口 |

### 1.3 复用裁决（三句话）

1. **执行层全部复用**：付费提交、轮询、下载、落盘、产物登记、同意门，各自已有唯一权威实现，本回路只做**编排**。
2. **数据结构新增而非改造**：`ShotAnalysis` 是事后产物，`ShotPlan` 是事前契约；两者并存但不互相冒充。
3. **存储层复用引用契约不新建库**：角色卡是**工作区里的一个 JSON + 若干 attachment ref**，不是新数据库表；失败归因挂进 EDG 现有节点表，通过 `action_name` 区分类型。

---

## 2. 三段锁

### 2.1 为什么要「锁」而不是「一次性写完整提示词」

一次生成里同时约束「景别 + 情绪弧 + 微表情 + 手部接触」时，模型会把约束当作统计偏好而非硬条件：改情绪描述往往会顺带改掉构图。所以必须把**可以独立验收的部分拆成层，按成本从低到高逐层锁死**，后一层在前一层被接受之后才允许变动。

### 2.2 分层、顺序与回退

| 层 | 代号 | 锁什么 | 验收成本 | 判定主要靠 |
|---|---|---|---|---|
| 结构锁 | `S` | 构图 / 景别 / 走位 / 镜头运动 / 时长 | 最低（静帧 + 时长元数据即可） | 几何比对、ffprobe |
| 表演锁 | `P` | 情绪弧 / 台词节奏 / 视点对象 | 中（需要时间轴与音轨） | 时间戳比对、视线向量、唇音相关 |
| 细节锁 | `D` | 微表情 / 手部 / 道具交互 | 最高（需要逐帧或检测器） | 检测器或人 |

**状态机（每镜独立）：**

```
        ┌──────────── 回退：S 层不合格 ⇒ 该镜 S/P/D 的「已接受」判定全部作废，回到 S
        ▼
      [S] ──S 通过──> [P] ──P 通过──> [D] ──D 通过──> ACCEPTED
       │                │                │
       └──未通过────────┴──未通过────────┴──> RETRY(该层) 或 ESCALATE
```

**回退不是可选优化，是正确性要求。** `P` 和 `D` 的判定是在某个 `S` 之下成立的：换了景别，`D` 层「手部在画面内可见」这个前提就没了。所以：

- 在 `P` 或 `D` 阶段发现结构类失败 ⇒ 必须显式 `rollback_to: "S"`，并把该镜 `stage` 重置为 `S`。
- 回退要记账（`stage_rollbacks`），因为它是成本泄漏的主要来源；集级台账用「回退次数 / 镜头数」作为分镜质量的负向指标。

### 2.3 结构锁 `S`（可几何验证）

| 字段 | 取值域 | 复用/验收方式 |
|---|---|---|
| `shot_size` | `ECU/CU/MCU/MS/MLS/LS/ELS` | 用「头部高度 / 画幅高度」比值分档判定（阈值随画幅比） |
| `angle` | `eye/low/high/dutch/ots/pov` | 地平线倾角 + 主体 bbox 垂直位置 |
| `subject_placement` | 归一化中心点 `{x,y}` + 安全区档位 | 主体 bbox 中心与目标点偏差 ≤ 8% 画幅 |
| `headroom` / `lookspace` | 归一化比值 | bbox 上/侧留白比 |
| `blocking` | 每个角色 `from → to` 归一化坐标 + 时间窗 | 首末帧 bbox 位置差 |
| `camera_move` | `static/pan/tilt/dolly/truck/handheld/crane/zoom` + 幅度 + 速度 | 光流主方向 + 幅度 |
| `lens_mm` / `dof` | 整数 + `deep/shallow` | 背景模糊梯度（弱判定，允许降级为文本约束） |
| `duration_s` | 数值 | `ffprobe` 直接读 |
| `aspect` / `fps` | `9:16` 等 + 整数 | 元数据 |
| `transition_in` / `transition_out` | `cut/fade/dissolve/none` | 切点检测（`media_edit` 的 ffmpeg 路径） |
| `cut_on_beat` | 布尔 + `bpm` + `phase_offset_ms` | 切点相对拍点相位 |

> `lens_mm` 与 `dof` 标为**弱锁**：多数视频供应商不接受焦距硬约束，强行当硬条件只会制造假失败。弱锁的失败只降 `R5` 分，不触发重抽。

### 2.4 表演锁 `P`（需要时间轴）

| 字段 | 结构 | 为什么必须这样写 |
|---|---|---|
| `emotion_arc` | `[{t_norm, label, intensity 0-1}, ...]`，**至少 2 点** | 「难过」是形容词，「0.0 平静 0.2 → 0.7 强忍 0.9 → 1.0 崩 1.0」才是可判定弧线 |
| `gaze_target` | `{kind: character/object/offscreen/camera, id?, direction?}` | 见 §4.3 E1：视线必须有明确对象，不允许缺省 |
| `dialogue` | `{line_id, speaker, text, start_s, end_s, rate, stress_words[], mouth_activity: speaking/silent}` | 台词窗口既是节奏依据，也是唇音同步的比对区间 |
| `reaction` | `{event_id, event_t, target_char, lag_min_s, lag_max_s, observable}` | 见 §4.3 E3：反应滞后要能被时间戳判定 |
| `intent` | `{intent_id, char_id, action, t_start, t_end}` | 见 §4.3 E2：每个可见动作必须登记意图 |
| `body_business` | 与 `intent` 绑定的具体身体动作（手在做什么、重心在哪） | 区分「有动机的动作」与「无目的小动作」 |
| `subtext` | 一句话（人写，模型读） | 只影响生成，不参与判定；避免把不可测的东西塞进评分 |

### 2.5 细节锁 `D`

| 字段 | 结构 | 备注 |
|---|---|---|
| `micro_expression` | `[{region: brow/eye/mouth/cheek, action, t_start, t_end}]` | 不用 AU 编码：多数供应商不认 AU，写成区域+动作+时序 |
| `blink` | `{rate_per_min, pattern: normal/held/slow}` | 「不眨眼」是最常见的「像在演」信号 |
| `hand` | `[{char_id, hand: L/R, visible: bool, finger_count_expected: 5, contact: {...}}]` | 手指数量是最经典的可检测失败 |
| `prop_interaction` | `{prop_id, hand, part, contact_state: open/grip/support/strike, state_before, state_after}` | `state_after(k) == state_before(k+1)` 是跨镜头契约 |
| `wardrobe_state` | `{costume_id, jacket: on/off, sleeves: down/rolled, condition: clean/wet/stained}` | 与角色卡 §3 联动，是「换场穿帮」的主因 |
| `hair_state` | `{style, tied: bool, condition}` | 同上 |

### 2.6 「一次只动一个变量」怎么被强制

**定义。** 变量 = 规范化锁 JSON 的一个**叶子路径**（如 `P.emotion_arc[1].intensity`、`S.subject_placement.x`）。

**三个标识：**

| 标识 | 计算 | 用途 |
|---|---|---|
| `lock_id` | `sha256(JCS(shots[i].locks))` | 一轮生成的身份；同轮 N 个候选**必须**同 `lock_id` |
| `mutation_key` | 被改叶子的路径字符串 | 单变量校验的唯一依据 |
| `anchor_repin` | `{slot, attachment_ref}` | 「换锚图」不算参数变更，但也只允许**一次一个槽位** |

**重抽请求的合法性检查（设计约束，未来在编排层实现）：**

```
fun accept_retry(req, accepted_lock):
  1. req.base_lock_id == accepted_lock.lock_id          # 不允许在过期基线上改
  2. changes = diff_leaf_paths(accepted_lock, req.locks)
  3. if len(req.anchor_repins) + len(changes) != 1: FAIL "MULTI_VARIABLE"
  4. if len(changes) == 1 and changes[0] ∉ dim(req.dimension).allowed_paths:
        FAIL "DIMENSION_SCOPE_VIOLATION"
  5. if changes[0] ∈ frozen_paths(req.stage):           # 已锁死的上层
        FAIL "FROZEN_LAYER_VIOLATION"
  6. PASS -> 新 lock_id, attempt.round += 1
```

三条不可绕过的推论：

- **不允许「一轮里比不同锁」**：N 个候选同 `lock_id`，否则「这版更好」无法归因到具体改动。
- **`anchor_repin` 与参数变更不能同轮并存**：换锚图已经改变了身份分布，此时再改情绪，变好也说不清是哪个起效。
- **`frozen_paths` 由当前 `stage` 决定**：`stage=P` 时 `S.*` 全冻结；`stage=D` 时 `S.*` 与 `P.*` 全冻结。想改上层只能显式 `rollback_to`，付出作废代价。

### 2.7 重抽时必须携带的上下文（少一样就等于从零开始抽）

| 携带项 | 来源 | 为什么 |
|---|---|---|
| `character_bible`（+ `bible_hash`） | 项目级 | 身份是本回路的常量，任何一轮都不得漂移 |
| 该镜**已接受层**的全部锁参数，逐字回填 | 当前 `accepted_lock` | 防止供应商前端/模板重新措辞导致参数漂移 |
| 两个锚图槽（阵容锚 + 构图锚 / 或阵容锚 + 上一镜末帧） | §3.2 优先级 | 身份与连续性的物理载体 |
| `negative_constraints`（水印/字幕/文字/logo） | 项目级 | 逐轮重述，不作为「模型应该记得」的假设 |
| **上一次失败的 `rubric_verdict`**（维度 + 信号值 + 证据帧时间戳） | 上一轮 | 这就是「携带上次失败信息」的实体；不是一句「再真实一点」 |
| 上一轮被淘汰候选的失败**维度名**（仅维度名，不给画面） | 上一轮 | 避免模型模仿被淘汰的构图，但知道「哪里错了」 |
| `retry_plan.attempt_index` 与剩余额度 | 编排层 | 让模型知道这是第几次修正，可收紧措辞 |
| `failure_class` 对应的 EDG `patch`（若有命中） | EDG | 已知坑的现成补丁，见 §6.5 |

> **不给模型的东西**：用户的自然语言原话（除了意图摘要）、其他镜头的全部分镜、成本数字。前者会诱导自由发挥，后者与生成无关。

---

## 3. 角色卡（Character Bible）

### 3.1 字段

角色卡是**项目级外部状态**，一个项目一份，包含 1..n 个角色。字段分四组：

**A. 身份（不随镜头变）**

| 字段 | 说明 |
|---|---|
| `character_id` | 稳定 ID（`char_01`），虚构姓名，禁止用真实人名 |
| `role` | `lead/support/extra` |
| `age_band` / `gender_presentation` / `ethnicity_presentation` | 枚举，避免自由文本导致每镜措辞漂移 |
| `face` | `{shape, eyes, brows, nose, lips, skin_tone, distinctive_marks[]}` |
| `hair` | `{style, length, color, parting}`（**基准态**；镜头态见 `D.hair_state`） |
| `body` | `{height_cm, build, posture_habit, gait}` |
| `voice` | `{timbre_ref, rate, accent}`（只影响配音，不参与视觉评分，故**不进 `bible_hash`**） |

**B. 服装（同一角色可多套，按场次选用）**

| 字段 | 说明 |
|---|---|
| `costume_id` | 如 `cost_office` / `cost_home` |
| `items[]` | 每件：`{layer: base/mid/outer, region, color_hex, material, fit}` |
| `accessories[]` | 眼镜/耳饰/手表/包，含 `worn_on` |
| `footwear` | 有则记，无则不写（不要写「不可见」来占位） |

**C. 锚图（全部是 attachment ref，复用现有引用契约）**

| 槽位 | 内容 | 用途 |
|---|---|---|
| `lineup_ref` | 全阵容中性背景站位图 | 跨镜头的**通用身份锚**（对齐现有 `reference.png` 做法） |
| `face_ref[]` | 正面 / 3-4 / 侧，至少正面 | 人脸比对基准 |
| `full_body_ref` | 全身正立 | 比例与服装 |
| `costume_ref{costume_id}` | 每套服装一张 | 换场校验 |

**D. 一致性基准（嵌入）**

| 字段 | 说明 |
|---|---|
| `embedding_ref` | attachment ref 指向向量文件 |
| `embedding_model` | `{model_id, revision, dim, normalization}` —— **必须钉死版本**；模型换了，旧阈值全部失效 |
| `kind` | `face / outfit / hair` |

**`bible_hash`** = `sha256(JCS(A 组视觉字段 + B 组 + C 组 ref 的 sha256))`。`voice` 与 D 组不进哈希（前者非视觉，后者的模型版本变化应触发重算而不是让哈希漂移）。

### 3.2 注入三通道

| 通道 | 做法 | 已有依据 |
|---|---|---|
| **结构化前缀** | 每镜提示词前置 `Assets Mapping` 段，**显式声明每个参考槽的角色**（`reference[1]`=身份锚，`reference[2]`=构图锚），随后逐字回填该角色 A/B 组字段 | 现有流水线已在用，并记录「英文前缀比中文正文更稳」：[`meta-short-drama/SKILL.md#L2059-L2073`](../../pyengine/src/opensquilla/skills/bundled/meta-short-drama/SKILL.md#L2059-L2073) |
| **软参考（两个槽）** | `input_reference` + `input_reference_2` | [`seedance-2-prompt/SKILL.md#L79-L88`](../../pyengine/src/opensquilla/skills/bundled/seedance-2-prompt/SKILL.md#L79-L88) |
| **严格首帧（一个槽）** | `input_image`：非空则视频**从该帧开始** | 同上 `#L79` |
| **连续性携带** | 上一已接受镜头的**末帧**占一个软参考槽 | 新增设计；见下方仲裁 |

**槽位语义必须先看清，否则策略会设计错**（这三条是代码事实，不是推测）：

| 槽位 | 生效条件 | 后果 |
|---|---|---|
| `input_image` | 非空即生效 | **会屏蔽 `input_reference`** |
| `input_reference` | **仅在 `input_image` 为空时生效** | 一旦启用严格首帧，主软锚位就空出来了 |
| `input_reference_2` | 独立转发，始终生效 | 严格首帧下唯一可用的参考槽 |

**据此定策略（不是「想要几个就几个」）：**

| 当前 stage | `input_image` | `input_reference` | `input_reference_2` | 谁保证构图 |
|---|---|---|---|---|
| `S`（构图未验收） | 空 | 阵容锚（身份） | 本镜构图锚 `N_shot.png` | 图像锚。**与现有流水线一致**（现有做法就是两张软参考） |
| `S` 已验收 · 换场或本场景首镜 | 已验收关键帧 | （被屏蔽） | 阵容锚（身份） | 严格首帧 |
| `S` 已验收 · 同场景非首镜 | 已验收关键帧 | （被屏蔽） | **上一镜末帧**（连续性） | 严格首帧 |

**这条策略的核心是一个真实取舍，不能假装两个都要**：启用严格首帧后只剩一个软参考槽，**身份锚与上一镜末帧互斥**。仲裁规则是——换场或本场景首镜用阵容锚（身份重新建立），同场景后续镜头用上一镜末帧（身份已由前序帧链建立，此时最大风险是切点跳变）。

**诚实边界**：现有 `meta-short-drama` 流水线**不使用** `input_image`，只用两张软参考。本设计在 `S` 验收后引入严格首帧，是一个**待 A/B 的假设**——好处是开场帧可控，风险是首帧被钉死后运动幅度受限。本版没有任何实测证据。

### 3.3 跨镜头一致性比对（三层，越往后越贵）

| 层 | 比什么 | 判定 | 成本 |
|---|---|---|---|
| **L1 契约层（确定性）** | ① 各镜 `bible_hash` 相同；② `wardrobe_state` 与 `hair_state` 在同一场景内逐镜相等，换场必须有显式 `scene_change` 标记；③ `prop.state_after(k) == prop.state_before(k+1)`；④ 相邻镜的 `gaze_target` 不出现「对象凭空消失」 | 等式比对，无模型 | 0 |
| **L2 嵌入层** | ① 候选帧 face/outfit/hair 嵌入 vs 角色卡锚点，余弦相似度；② **相邻镜同角色嵌入距离**（`drift`） | 两条阈值同时看：绝对相似度低但 drift 小 = 可接受；绝对相似度高但 drift 大 = 观众会感到跳变，判更严 | 一次前向 |
| **L3 人** | 仅当 L1 通过、L2 落在灰区 | 15 秒看图拍板 | 人 |

**L2 的两个阈值分开设，是因为它们捕捉不同病灶**：绝对相似度管「不像这个人」，drift 管「像，但和上一镜不是同一个人」。后者才是「像在演」的观感来源。

**诚实边界**：本仓库当前**没有** L2 所需的嵌入管线（§1.2），也没有任何已校准阈值。本设计只定义接口与判据形状；阈值上线前必须用真实成片做离线回放标定，不得把本文数字当成结论。

### 3.4 现有资产能否承载

- **能**：`attachment_refs`（sha256 + scope + mime + size）足以引用所有锚图与向量文件；`attachment_workspace` 的路径逃逸防护与磁盘预算足以承载落盘；`record_artifact` 足以让角色卡与候选进产物台账。
- **不能**：没有任何**语义化角色注册表**（按 `character_id` 查服装、查换场状态）；现有 `reference.png` 是每次运行目录里的一次性产物，**不跨项目、不跨集复用**。
- **结论**：角色卡 = 项目工作区下的 `character_bible.json` + `attachments/` 里的锚图与向量。不新建表，不新建服务。

---

## 4. 评审 rubric

### 4.1 总表

`judge` 表示判定主体：`det` 确定性、`vlm` 视觉模型、`human` 人、`hybrid` 先机器后人工兜底。`retry` 表示该维不合格时允许改动哪些锁路径（`—` 表示不触发重抽，只提示）。

| ID | 维度 | 主要判据 | judge | retry（可变路径） |
|---|---|---|---|---|
| `R0` | 技术合格（硬闸） | 可解码、时长、画幅、无黑帧/静帧、无字幕水印文字 | `det` | —（直接淘汰，不进人工） |
| `R1` | 人物一致性 | 脸/服装/发型 vs 角色卡 + 相邻镜 drift | `hybrid` | `anchor_repin`（阵容锚或服装锚），不改参数 |
| `R2` | 视线与情绪是否对上台词 | 台词窗口内唇音相关、视线指向收话人、情绪弧首尾吻合 | `hybrid` | `P.gaze_target`、`P.emotion_arc[*]`、`P.dialogue.rate` |
| `R3` | 动作物理合理性 | 支撑、无穿模、无瞬移、重力方向 | `hybrid` | `P.blocking`（时序/速度）、`D.hand[*].contact`；由走位引起的归 `S.blocking` |
| `R4` | 手部与物体交互 | 手指数、接触状态、道具状态单调推进 | `det`+`human` | `D.hand[*]`、`D.prop_interaction` |
| `R5` | 构图 | 主体位置、景别档、留白方向、地平线 | `det` | `S.subject_placement`、`S.shot_size`、`S.angle` |
| `R6` | 节奏 | 时长、台词起止、反应时序、切点相位 | `det` | `S.duration_s`、`P.dialogue.start_s/end_s`、`P.reaction` |
| `E1` | 眼神是否有明确对象 | 每帧视线必须命中已声明目标 | `human`（半可编码） | `P.gaze_target` |
| `E2` | 有无无目的小动作 | 每个可见动作必须登记 `intent_id` | `vlm`+`human` | `P.intent`、`P.body_business` |
| `E3` | 反应是否滞后于事件 | 反应起始落在 `[t_event+lag_min, t_event+lag_max]` | `hybrid` | `P.reaction` |

`E1/E2/E3` 就是需求里那三条「不可编码但可检查」的项：它们以**独立 rubric 条目**存在，打分时不并入 R2/R3/R6，UI 上也不显示为 0-3 分，而是**三态勾选**（`pass / unverified / fail`），因为它们的机器判定不可靠，混进分数会污染排序。

### 4.2 逐维可判定描述（0-3 分，每级都是可观察事实）

**R0 技术合格**（二元，非 0-3）

- `pass`：`ffprobe` 可读出视频流；`|duration - planned| ≤ 0.25s`；画幅与 `aspect` 一致；抽样 10 帧无全黑/全白/静帧（相邻帧差 > 阈值）；无 OCR 检出的字幕/水印/logo 文本。
- `fail`：任一条不满足 ⇒ 该候选**直接淘汰**，不进 rubric 其余维度，不占人工时间。

**R1 人物一致性**

- `3`：face 相似度 ≥ θ_face；服装主色 ΔE ≤ θ_color；发型轮廓 IoU ≥ θ_hair；与上一已接受镜 drift ≤ θ_drift。四项全过。
- `2`：服装与发型全过，face 相似度在 `[θ_face-0.05, θ_face)`。**风险可控**：观众看到的是「同一个人状态差」，不是「换了演员」。
- `1`：服装对、脸明显不同（相似度 < `θ_face-0.05`）。**这是最常见、也最值得单独重抽的一档**。
- `0`：服装或发型错（换场穿帮），或身份不可辨识。
- 无嵌入管线时降级为 `vlm`：判据改为「正面帧与 `face_ref` 并排是否指向同一虚构角色」，并要求附并排图证据。

**R2 视线与情绪对上台词**

- `3`：台词窗口内 `corr(mouth_openness, audio_energy) ≥ 0.5`；收话人 bbox 内有视线命中，且命中窗口覆盖 ≥ 80% 台词时长；`emotion_arc` 首点与末点的标签在采样帧上被独立判定为一致。
- `2`：唇音相关达标，视线命中覆盖率 `[50%, 80%)`，或情绪末点强度偏差 ≤ 0.2。
- `1`：唇音相关 `< 0.5`（说话时嘴不动，或静默时嘴在动）。
- `0`：视线指向**错误对象**（对着 A 说却看 C），或情绪与台词语义相反（说「我没事」时呈现的是喜悦，而 `emotion_arc` 要求强忍）。

**R3 动作物理合理性**

- `3`：双足接地帧的重心投影落在支撑多边形内；手/道具与身体无穿模（bbox 交集为空或符合接触语义）；相邻帧位移 ≤ `v_max`（无瞬移）；所有自由物体轨迹单调受重力。
- `2`：有 1 处轻微穿模或 1 次短程滑步，不影响叙事可读性。
- `1`：出现漂浮（脚离地且无起飞动机）、穿模（手穿墙/穿身）、瞬移之一。
- `0`：动作序列物理上不可能（反重力、肢体折叠、道具凭空出现/消失）。

**R4 手部与物体交互**

- `3`：可见手逐帧手指数为 5（遮挡帧除外）；声明为 `grip` 的手-物对在 ≥ 80% 接触帧实际相接；道具从 `state_before` 单调推进到 `state_after`。
- `2`：手指数正确，但接触状态在 ≤ 2 帧内闪烁（松-紧-松）。
- `1`：手指数错误（4/6 指、手指粘连）或接触漂移（手穿进物体内部）。
- `0`：道具状态回弹（已倒下的杯子又立起）或凭空出现/消失。

**R5 构图**

- `3`：主体 bbox 中心偏差 ≤ 8% 画幅；`shot_size` 判定落在目标档；留白方向与 `gaze_target` 一致；地平线倾角 ≤ 2°（`dutch` 除外）；`blocking` 首末位置偏差 ≤ 10%。
- `2`：偏差在 `(8%, 15%]`，或景别偏一档。
- `1`：景别错两档以上，或主体被裁切（头顶/下巴出框而计划未要求）。
- `0`：构图与计划无关（错误的景别 + 错误的朝向 + 主体缺失）。

**R6 节奏**

- `3`：`|duration - planned| ≤ 0.2s`；台词起止偏差 ≤ 0.3s；反应起始在 `[lag_min, lag_max]`；切点相位偏差 ≤ 80ms（有 `bpm` 时）。
- `2`：单一项超差但在 2 倍容差内。
- `1`：节奏整体拖沓/仓促（时长偏差 > 2 倍容差，或台词被截断）。
- `0`：台词缺失、时序错乱（反应早于事件）。

### 4.3 三条不可编码但可检查项（必须有证据，不能只给结论）

| ID | 判据（可检查） | 为什么「不可编码」 | 怎么让它「可检查」 |
|---|---|---|---|
| `E1` 眼神是否有明确对象 | 在 `t` 时刻，主角视线向量与某个已声明目标的 bbox 相交，或与 `offscreen.direction` 夹角 ≤ 15°；无命中的帧占比 ≤ 10% | 「有没有在演」是主观的，但「视线是否落在某个东西上」是可观测的 | 把 `gaze_target` 变成**必填**；生成前静态检查「每个角色每个台词窗口都有 target」；生成后逐帧比对，未命中帧的**时间戳**进证据 |
| `E2` 有无无目的小动作 | 生成前：`body_business` 中每个动作必须映射到 `intent_id`，未映射即 `fail`（这是纯静态可编码的）；生成后：检测是否存在持续 ≥ 0.4s 的、未在 `intent` 表中登记的动作 | 「这个动作有没有动机」无法用几何判定 | 前半段做成**表单校验**（最便宜、拦掉大部分问题）；后半段交给 `vlm`+人，证据是动作起止帧 |
| `E3` 反应是否滞后于事件 | `t_reaction_onset ∈ [t_event + lag_min, t_event + lag_max]`；超出即 `fail`，并记录实际滞后 | 「像不像生活」不可编码，但「事件到反应的间隔」是数字 | `event_t` 与 `lag_min/max` 在分镜阶段就必须写死；判定只需标出反应起始帧 |

**设计规则：`E1/E2/E3` 的 `fail` 必须有 `evidence.frames[]`。** 没有帧时间戳的 `fail` 在前端不可渲染（见 §7.6），从产品上杜绝「模型说不好但说不出哪里不好」。

### 4.4 聚合与红黄绿

```
G0 = R0    # 二元硬闸
S  = weighted_mean(R1..R6)      # 权重按镜头类型
V  = min(R1..R6)

RED    : G0 fail  或  V == 0  或  任一 E* == fail
YELLOW : 未 RED，且 (V == 1 或 S < 2.5 或 任一 E* == unverified)
GREEN  : 未 RED，V >= 2，S >= 2.5，且所有 E* == pass
```

**权重按镜头类型**（不是全局一套）：

| 镜头类型 | 提高权重 | 理由 |
|---|---|---|
| 对话近景（`CU/MCU` + 台词） | `R2`, `E1` | 「像在演」主要发生在对话近景 |
| 动作/走位（`MS/MLS` + `blocking`） | `R3`, `R5` | 物理与构图是主要失败点 |
| 手部特写（`ECU` + `prop_interaction`） | `R4` | 手指数量是最高频失败 |
| 空镜/氛围（无角色） | `R5`, `R6` | 身份维度不适用，权重置 0 而非「给满分」 |

**空镜的 `R1` 权重必须置 0 并从 `V` 中剔除**——否则「没有角色」会被算成「人物一致」，把分数虚高。

### 4.5 版本与校准

- rubric 整体有 `rubric_version`（如 `rubric/shot/v1`），写进每个 `verdict` 与 EDG 节点。**改判据必须升版本**，否则历史结论不可比。
- 所有阈值（`θ_face`、`θ_drift`、`corr ≥ 0.5`、`8%` 画幅、`80ms`）都是**本设计给出的初始值（D = design default）**，未经任何实测。
- 校准方式：拿 30-50 个已有人工结论的真实镜头做离线回放，要求 `GREEN` 的人工翻案率 ≤ 10%、`RED` 的人工翻案率 ≤ 5%。达不到就调阈值，**不许先上线再调**。

---

## 5. Best-of-N 与打回

### 5.1 成本结构决定顺序：先筛静帧，再花钱出视频

| 闸 | 对象 | 单价量级 | 能拦掉什么 |
|---|---|---|---|
| 闸0 | 分镜文本 | 0 | EDG 已知不可拍镜头（见 §6.5） |
| 闸1 | 关键帧（图） | 远低于视频**（不虚构具体价，按实际账单校准）** | `R0/R5/R1/R4(静态手型)`、`E1`（首帧视线方向） |
| 闸2 | 视频候选 | 参考：Seedance 5s @9:16 720p ≈$0.76（[`SKILL.md#L176`](../../pyengine/src/opensquilla/skills/bundled/seedance-2-prompt/SKILL.md#L176)） | `R2/R3/R6`、`R4(动态)`、`E2/E3` |

**关键结论：`R5 构图` 与 `R1 身份` 在关键帧上就能判定，而它们是返工率最高的两维。** 因此闸1 不是「省钱的可选项」，而是**把 N 次视频付费压到 N 次图付费**的主要手段。设计上禁止跳过闸1 直接出视频，除非该镜 `has_character == false` 且 `shot_size ∈ {LS, ELS}`（空镜大景，身份风险为零）。

### 5.2 N 的取值

```
N = clamp(ceil(base_n × risk_mult), 1, 4)
risk_mult = 1 + recent_failure_rate(shot_signature)   # 来自 EDG 集级统计
base_n = 2（冷启动）
```

| 条件 | N |
|---|---|
| 冷启动 / 无 EDG 样本 | 2 |
| 同签名最近 5 次里 `GREEN` 率 ≥ 80% | 1（信任已建立） |
| 同签名失败率 30%-60% | 3 |
| 同签名失败率 > 60% | 4（同时触发闸0 警告：这个镜头可能根本不该按这个方式拍） |
| 硬上限 | 4（再高只应改分镜，不应加抽） |

N 是**每轮**的候选数，不是总尝试数。总尝试数由 5.4 的额度管。

### 5.3 排序与并列裁决

排序键严格按序比较：

| 序 | 排序键（严格按序，不引入「感觉更好」） |
|---|---|
| 1 | `overall`（`GREEN > YELLOW > RED`，同档比 `S`） |
| 2 | 未满足的 `E*` 数量升序 |
| 3 | **与上一已接受镜的连续性距离**（`Σ drift`）升序 —— 单镜最优但和前后不接的候选必须降级 |
| 4 | `negative_constraint` 违规数升序 |
| 5 | 生成耗时升序（同分时选更快的：更快意味着更少采样漂移机会） |

**保留策略**：第 1 名进 `accepted`；第 2 名进 `fallback_candidate`（**不删除**）。当后续镜头暴露出跨镜连续性断裂、需要回头换镜时，`fallback_candidate` 是零成本的第一手补救。

### 5.4 打回额度与升级阶梯（防「打回变烧钱循环」）

三级额度，全部可配置，且**硬上限不可被模型或编排器突破**：

| 级别 | 额度 | 默认值（D） | 超出后 |
|---|---|---|---|
| 层 | 该层重抽次数 | `S ≤ 1`、`P ≤ 2`、`D ≤ 2` | 该层锁定为当前最优，降级或升级 |
| 镜 | 该镜总付费轮次 | 3 | 进入升级阶梯 |
| 集 | 实付调用 / 计划调用 | ≤ 1.5 | **整集暂停，转人工**（不允许自动继续） |

**升级阶梯（严格按序，每步都要记账并说明为什么上一步不够）：**

| 步 | 动作 | 成本 | 是否需人批 |
|---|---|---|---|
| 1 | 同锁扩 N（加候选，不改参数） | 中 | 否（在镜额度内） |
| 2 | **声明式降级**：把某项 `D` 层细节改为「不出画/被遮挡」，并写入 `degradation` | 低 | 否 |
| 3 | 换供应商/模型（走 `media_capability` 的平替链） | 中 | 是（复用同意门 `proceed`） |
| 4 | 改结构（换景别/换走位）⇒ 必须 `rollback_to: S` | 高 | 是 |
| 5 | 硬停：交人决定（改剧本 / 删镜头 / 接受降级） | 0 | 是 |

**第 2 步为什么排在换模型前面**：多数「手部/微表情」失败的最优解不是更贵的模型，而是**把这个细节移出画面**。用 0 成本换掉一个 3 分的 `R4`，比花 4 次钱搏一个不确定的 4 分更划算——而且这条降级必须诚实记录，不能假装原计划达成了。

**升级阶梯的铁律**：任何「再加钱」的动作（步 1 超出镜额度、步 3、步 4）都必须经过 [`normalize.py`](../../pyengine/src/opensquilla/skills/bundled/short-drama-review-normalizer/scripts/normalize.py) 的确定性同意门，且 `DECISION` 必须是 `proceed`。模糊、问句、改主意一律 `hold`（该文件 L611-L644 已实现该语义，直接复用）。

### 5.5 单维重抽：维度 → 可变路径映射

「只按这一维重抽」= 重抽计划的 `mutation` 必须落在该维的 `allowed_paths` 内（§4.1 第五列）。三条落地细则：

1. **`R1` 是唯一不靠改参数的维度**：身份失败 ⇒ `anchor_repin`（换更清晰的 `face_ref`，或从 `lineup_ref` 裁出该角色的单人锚）。**改提示词描述脸是最差做法**，因为同一句描述每次采样都不同。
2. **`R3` 的归属要分清**：走位导致的重心越界归 `S.blocking`（改结构，代价高）；握持/接触导致的穿模归 `D.hand.contact`（改细节，代价低）。UI 必须显示「这次改的是结构，会作废表演与细节的已接受判定」。
3. **一次失败只能挂一个维度**：若一次判定同时 `R2` 与 `R4` 都 `fail`，重抽**只取排序更高的那一维**，另一维记为「待观察」。否则就退化成多变量，整条回路失效。

---

## 6. 失败归因：写进 EDG 的决策复用

### 6.1 先划一条线：EDG 复用的是「怎么描述」，不是「画面」

现有 EDG 的核心不变量是**精确匹配、禁止用embedding/相似度参与自动复用判定**（[`01-edg-schema.md#L12-L16`](harnessmm/01-edg-schema.md#L12-L16)）。视频画面的「像不像」不可能精确匹配，**所以视频字节永远不进 EDG**。

进 EDG 的是一条**提示词构造决策**：

- `action_name = "compose_shot_prompt"`
- `action_params` = 结构化提示词片段（含 `patch` 文本与插入位置）
- 命中它省的是「重新猜该怎么描述」，**不省任何一次付费调用，也不省任何验收**

这一条必须写死，否则「复用」会变成「跳过验收」。

### 6.2 `failure_class` 闭集（不允许自由文本）

| 组 | 取值 |
|---|---|
| 身份 | `IDENTITY_FACE` / `IDENTITY_WARDROBE` / `IDENTITY_HAIR` / `IDENTITY_DRIFT_ADJACENT` |
| 视线 | `GAZE_NO_TARGET` / `GAZE_WRONG_TARGET` / `GAZE_EYES_CLOSED` |
| 表演 | `EMOTION_LINE_MISMATCH` / `EMOTION_ARC_FLAT` / `MICRO_EXPR_ABSENT` / `ACTION_UNMOTIVATED` / `REACTION_LATE` / `REACTION_ABSENT` |
| 物理 | `PHYSICS_FLOAT` / `PHYSICS_CLIP` / `PHYSICS_TELEPORT` / `PROP_STATE_REGRESSION` |
| 手部 | `HAND_FINGER_COUNT` / `HAND_OBJECT_CONTACT` / `HAND_OCCLUSION_WRONG` |
| 构图 | `COMPOSITION_OFF_CENTER` / `SCALE_MISMATCH` / `LENS_VIOLATION` / `BLOCKING_DRIFT` |
| 节奏 | `PACING_DRIFT` / `LIP_SYNC` / `CUT_PHASE` |
| 技术 | `TECH_DECODE` / `TECH_DURATION` / `TEXT_LEAK` |

**闭集的意义**：每个值对应一个已声明的判定信号与一条允许的 `patch` 形状。自由文本会立刻退化成「模型自己编一个原因」，那就等于没归因。

### 6.3 节点字段（在现有 EDG 节点上新增的类型化字段）

| 字段 | 类型 | 说明 |
|---|---|---|
| `node_kind` | `shot_prompt_recipe` | 与现有代码任务节点区分（现有表用 `action_name` 区分亦可，二者取一，实施时定） |
| `failure_class` | 上表枚举 | 归因的主键之一 |
| `shot_signature` | 结构化对象（见下） | 泛化键：跨集复用靠它，不是靠像素 |
| `signal` | `{detector, metric, value, threshold, frame_ts[]}` | **证据**：哪个检测器、什么值、超了哪个阈值、哪几帧 |
| `attribution` | `PROMPT_MISSING / PROMPT_CONFLICT / REFERENCE_WEAK / MODEL_LIMIT / STRUCTURE_CONFLICT / SCHEDULE_CONFLICT` | 根因假设（闭集），决定 patch 往哪写 |
| `patch` | `{target_path, op: append/replace, text, rationale}` | **唯一可执行部分**；`target_path` 必须是锁参数路径，不能是任意自由文本 |
| `contraindication` | `string[]` | 何时不该用（例如「仅适用于单手入画」）；命中即 miss |
| `apply_scope` | `this_shot / this_character / this_project / global` | 复用半径；默认 `this_project` |
| `attempt_stats` | `{applied, improved, regressed}` | 晋升与退役依据 |

`shot_signature` = `{shot_size, angle, blocking_class, duration_bucket, char_count, dialogue_present, prop_interaction_class, provider_family}`。**故意做粗**：太细就永远命不中，太粗会误复用。粗粒度是这里唯一正确的选择，因为它只用来「提醒风险」，不直接决定生成。

### 6.4 `patch` 的晋升与反噬

复用现有 EDG 状态机语义（[`01-edg-schema.md#L132-L156`](harnessmm/01-edg-schema.md#L132-L156)）：

```
unverified ──同签名 A/B 通过──> raced_passed ──反噬/下架──> retired
```

| 规则 | 内容 |
|---|---|
| 晋升条件 | 同一 `shot_signature` 上，`patch` 生效后目标维度提升的样本 ≥ 3（D）且改进率 ≥ 2/3；**必须同时有未应用 patch 的对照样本**，否则只是时间巧合 |
| `unverified` 的用法 | 只作**风险提示**（闸0 警告 / 提示词建议），不得自动改写分镜 |
| 反噬计数 | 应用后目标维度仍 `fail` ⇒ `regressed += 1`；连续 3 次 ⇒ `retired` |
| 与锁的冲突 | `patch.target_path` 若落在当前 `frozen_paths` ⇒ **直接 miss**，不允许「补丁偷偷改了已锁死的构图」 |
| 版本不可变 | 改 `patch` 文本 = 新节点 + `parent_id`，不原地改 |

### 6.5 三处受益点（这是「让下次拆分/提示词受益」的具体落点）

**① 拆分阶段（最省钱的一处，发生在花钱之前）**

`script → shots` 时，用**计划中的** `shot_signature` 查 EDG：

- 查到 `unverified` 的 `HAND_FINGER_COUNT` 高发 ⇒ 分镜阶段就把「双手捧杯特写」改成「中景 + 手部部分遮挡」，或直接拆成两个镜头。
- 查到 `IDENTITY_DRIFT_ADJACENT` 高发 ⇒ 把该角色的连续镜头合并成一个长镜，减少切点。
- 这一步的成本是 0，收益是**少一次完整的付费重抽**。所以它是整条回路的第一优先级。

**② 提示词组装阶段**

`compose_shot_prompt` 命中 `raced_passed` 的 `patch` ⇒ 按 `target_path` 插入片段（如向 `D.hand` 追加「keep all five fingers visible, no merged fingers」），同时带上 `negative_constraints`。命中即记录 `lookup_count / hit_count`，走现有 EDG 审计。

**③ 重抽阶段**

`failure_class` 直接映射到 §2.6 的唯一可变路径。归因链路是：

```
rubric 某维 fail → failure_class → (attribution, patch) → retry.mutation
```

这样每一次重抽都是「上一个失败的结论」驱动的，而不是「再抽一次看看」。

### 6.6 集级台账（证明回路有效的唯一硬指标）

每集落一份 `episode_ledger`，指标只用可复算的：

| 指标 | 定义 | 为什么是它 |
|---|---|---|
| `first_pass_green_rate` | 首轮即 `GREEN` 的镜头 / 总镜头 | 「抽卡次数」的直接反面 |
| `paid_rounds_per_shot` | 实付轮次 / 镜头 | 成本核心 |
| `human_verdicts_per_episode` | 人处理条数 | 人的负担是否真的下降 |
| `stage_rollbacks` | 回退到 `S` 的次数 | 分镜质量的反向指标 |
| `cost_per_accepted_second` | 实付金额 / 成片秒数 | 唯一可跨集比较的效率数字 |
| `patch_hit_rate` | 命中且通过的 `patch` / 命中总数 | EDG 是否真的有用 |

**没有这几个数字之前，不许说「回路有效」**——这正是本仓库 §8 铁律在创意场景的对应物。

---

## 7. 界面

### 7.1 不新增页面

按项目既有偏好：**新能力由对话与已有面板承载，不新增路由页面**。分镜画布落在两处既有表面：

- **任务/会话内的「分镜」产物面板**（复用现有产物区的位置），用于边聊边看；
- **`webui` 的 media-edit 视图**（已存在的剪辑视图），用于成集检查。

两处读同一份后端投影（沿用 [`model.ts#L1-L6`](../../webui/src/features/media-edit/model.ts#L1-L6) 的「只做投影、不造状态」纪律）。前端不计算分数、不做颜色判断，`verdict` 全部由后端给出。

### 7.2 镜头卡（画布上的最小单元）

```
┌──────────────────────────────┐
│ 03  CU · 3.2s   ○●●●○○      │  ← 序号/景别/时长 + 六维点阵
│ ┌──────────────────────────┐ │
│ │        [缩略图]          │ │
│ │   GREEN                  │ │
│ └──────────────────────────┘ │
│ 视点→B  · 情绪:强忍→崩      │
│ 抽卡 2 次 · 已自动通过        │
└──────────────────────────────┘
```

| 颜色 | 触发 | 卡片行为 |
|---|---|---|
| 绿 | `GREEN` | 折叠为**一行摘要**，不出现在「待判断」队列；点开仍可看全部证据 |
| 黄 | `YELLOW` | 卡面只显示**不合格的那 1-2 维** chip，其余折叠 |
| 红 | `RED` | 卡面显示主因 chip + `E*` 失败项 + 「只按这一维重抽」按钮 |
| 灰 | 生成中 / 排队 | 显示轮次与已耗时，禁止点击 |

**点阵语义**：六点对应 `R1-R6`，每点三态（实心=3、半实心=2、空心=1、叉=0）；`E1-E3` 不占点阵位，单独以三个小勾/叹号标在卡面右下角。**不显示总分数字**——总分会让用户去优化数字而不是看画面。

### 7.3 候选网格

- 布局 `2×2`（N≤4 默认）；结构上支持到 `3×3`（N≤9），但当前 N 上限 4，**不做用不上的九宫格**。
- 每格：缩略图 + 左上角 verdict 徽标 + 底部两行「最高分维 / 最低分维」。
- 胜出格：右上角「已接受」缎带。
- 被淘汰格：一行灰色理由，格式固定为 `维度 · 信号 · 值`（例：`R4 · 手指数 · 4`）。**不允许写「不够自然」**。
- 同屏对比锚图：网格右侧常驻一张「角色卡阵容锚 + 上一镜末帧」，让「是否同一个人」的对比不需要翻页。

### 7.4 单维重抽入口

**维度 chip 本身就是按钮**，不另设菜单（少一次点击 = 少一次犹豫）：

- 单击 chip ⇒ 直接按该维重抽（在当前镜额度内，展示「第 2/3 次，预计 ¥x / 约 y s」）。
- 长按/右键 ⇒ 展开「为什么这一维失败」：证据帧 × 对比锚图 + 信号值 + 阈值 + 该维允许改的唯一路径。
- 若该维路径落在已冻结层（如 `R5` 但当前 `stage=D`），按钮变灰并写清代价：「改构图会作废本镜已通过的表演与细节」。
- 若该镜额度用尽，按钮变「升级」，直接跳 §5.4 阶梯的下一步，并显示要花多少钱。

### 7.5 人工队列与成本表

- 顶部一行总账：`本集 12 镜 · 自动通过 9 · 待你判断 3 · 已抽卡 17 次 · 预算余 23%`。
- 「待你判断」是唯一需要人的列表，每条**预组装证据**（失败帧 + 对比锚 + 两个冲突的数字），目标 15 秒内拍板。
- 判断只有两个动作：`接受降级` / `按此维重抽`。**不提供「再抽一次看看」**——那正是要消灭的行为。
- 成本表按镜列出实付轮次与金额，`fallback_candidate` 存在时标注「可零成本回退」，让用户知道还有退路。

### 7.6 证据不可伪造（前端硬规则）

- `verdict` 里没有 `evidence.frames[]` 的维度，**前端拒绝渲染分数**，只显示「未采集证据」，并视为 `unverified`（等价于黄）。
- 证据帧必须是**可追溯到候选视频时间戳**的抽帧，不是重新生成的图。
- 点击任何 chip 必能跳到对应帧；跳不过去就说明数据坏了，应报错而不是静默降级。

这条规则的作用是**从产品层面阻断「模型说 0.7 分」的黑箱**——这是当前「没有信任感」的技术来源之一。

---

## 8. Schema

机器可读契约在同目录 [`2026-11-09-generative-video-acceptance-loop.schema.json`](2026-11-09-generative-video-acceptance-loop.schema.json)，`$id` 为 `https://marguerite.local/schemas/shot-acceptance-v1.json`，共 7 个顶层对象、16 个 `$defs`：

| `$defs` | 对应章节 | 用途 |
|---|---|---|
| `characterBible` | §3 | 项目级角色外部状态 |
| `shotPlan` | §2 | 单镜的 `S/P/D` 三段锁 + 角色/道具/台词引用 |
| `attempt` | §5 | 一次候选（含 `lock_id`、关键帧、产物 ref） |
| `rubricVerdict` | §4 | 分维评分 + 证据帧 + 红黄绿 |
| `retryPlan` | §2.6 / §5.5 | 单变量重抽请求 |
| `failureNode` | §6 | EDG 扩展节点 |
| `episodeLedger` | §6.6 | 集级台账 |

最小可用片段：

```json
{
  "schema_version": "shot-acceptance/v1",
  "shot": {
    "shot_id": "ep01_sc02_sh03",
    "stage": "P",
    "locks": {
      "S": { "shot_size": "CU", "angle": "eye", "duration_s": 3.2,
             "subject_placement": { "x": 0.42, "y": 0.46 } },
      "P": { "emotion_arc": [ { "t_norm": 0.0, "label": "restrained", "intensity": 0.3 },
                              { "t_norm": 1.0, "label": "breaking",   "intensity": 0.9 } ],
             "gaze_target": { "kind": "character", "id": "char_02" } },
      "D": { "hand": [ { "char_id": "char_01", "hand": "R", "visible": true,
                         "finger_count_expected": 5 } ] }
    }
  },
  "verdict": {
    "overall": "YELLOW",
    "dimensions": [
      { "id": "R1", "score": 3, "judge": "hybrid",
        "evidence": { "frames": [0.0, 1.6, 3.1] } },
      { "id": "R4", "score": 1, "judge": "det",
        "signal": { "detector": "hand_keypoints", "metric": "finger_count",
                    "value": 4, "threshold": 5 },
        "evidence": { "frames": [1.42, 1.58] } }
    ],
    "rubric_version": "rubric/shot/v1"
  }
}
```

---

## 9. 实施映射与边界

### 9.1 未来落点（**仅设计，本次未写任何代码**）

| 设计件 | 未来落点 | 与现有代码的关系 |
|---|---|---|
| `ShotPlan` / `CharacterBible` 数据结构 | `core/src/tools/media_edit.rs` 同级新模块（或 `core/src/media/`） | **新增**，不修改 `ShotAnalysis` |
| 关键帧与视频候选编排 | 扩展现有 `meta-short-drama` DAG（在 `per-shot image` 与 `per-shot video` 之间插闸1） | **改 Python 侧技能**，不改 Rust 工具 |
| `rubric` 判定执行 | `core/src/governance/`（与 `completion_gate.rs` 同族） | 新增判定器，复用 `vision/*` 出证据 |
| `retryPlan` 校验 | 编排层（`harness/` 的回合控制） | 新增纯函数校验，见 §2.6 伪代码 |
| `failureNode` 存储 | EDG 现有库（[`edg.rs#L156-L175`](../../core/src/harness/edg.rs#L156-L175)） | 扩展节点类型；**不改现有表结构语义**，新增列走缺列检测。注：决策复用层重构（`docs/design/2026-11-06-decision-reuse-refactor.md`，尚未落地）会把守卫契约改成 `GuardContract v1`，本扩展应在它定型后再接入，避免两套节点语义并行 |
| 画布 / 候选网格 | `webui` 的 media-edit 视图与产物面板 | 投影式改造，不新增路由 |
| 集级台账 | 产物台账 + `usage` 归因 | 复用 `record_artifact` 与 usage 数据 |

### 9.2 不变量（违反即缺陷）

- **I1 同轮候选必须同 `lock_id`。**
- **I2 一次重抽只允许一个叶子变更或一次 `anchor_repin`，且必须归属唯一 rubric 维度。**
- **I3 改上层锁必须显式 `rollback_to`，并作废该镜下层已接受判定。**
- **I4 `GREEN` 不进人工队列；`RED`/`YELLOW` 必须带证据帧。**
- **I5 任何额外付费动作都要过确定性同意门（`proceed` 才放行）。**
- **I6 EDG 只复用提示词构造决策，不复用媒体、不替代验收。**
- **I7 没有 `evidence.frames[]` 的维度按 `unverified` 处理，不得计分。**
- **I8 集级实付超过计划 1.5 倍即整集暂停，不允许自动续抽。**

### 9.3 本版边界（如实说明）

- **未写任何代码**；`core/`、`webui/`、`pyengine/` 均未改动（当前出包冻结期）。
- **无运行证据**：没有任何一次真实生成、抽帧、评分或 EDG 命中的实测；`first_pass_green_rate` 等指标当前**无值**。
- **阈值全部未校准**：`θ_face`、`θ_drift`、`0.5` 唇音相关、`8%`、`80ms`、`N` 的档位、三级额度数值均为本设计给出的初始值（D），需离线回放标定。
- **嵌入管线不存在**：§3.3 的 L2 目前无实现，`R1` 只能降级为 `vlm` + 人。
- **槽位语义已核实，效果未验证**：`input_image` 非空会屏蔽 `input_reference` 这一条是从技能源码读出的代码事实（[`#L79-L82`](../../pyengine/src/opensquilla/skills/bundled/seedance-2-prompt/SKILL.md#L79-L82)）；但「用上一镜末帧当第二软锚」的收益、以及严格首帧对运动幅度的影响，本轮**没有任何供应商实测**。
- **成本数字仅一处有出处**：Seedance 5s @9:16 720p ≈$0.76 来自仓库内技能自述（[`SKILL.md#L176`](../../pyengine/src/opensquilla/skills/bundled/seedance-2-prompt/SKILL.md#L176)）；关键帧单价本文刻意不给数字。

### 9.4 本次验证证据（2026-11-09）

只证明「契约自洽、链接不假」，**不证明「设计有效」**。

| 检查 | 方式 | 结果 |
|---|---|---|
| schema JSON 语法 | `json.load` | `JSON_OK defs=16` |
| schema 元校验 | `jsonschema.Draft202012Validator.check_schema` | 通过（jsonschema 4.26.0） |
| §8 示例可用性 | 同一 validator 校验文档内示例片段 | 通过 |
| 相对链接 | `python scripts/check-doc-links.py` | `[PASS] 1574 relative links across 373 first-party docs all resolve`，exit 0 |
| 文档体量门 | `python scripts/check-doc-size.py` | `DOC_SIZE_GATE_OK`，exit 0 |
| 行号上界 | 逐个 `#Lx-Ly` 核对 ≤ 目标文件行数 | `LINE_RANGE_OUT_OF_BOUNDS=0` |
