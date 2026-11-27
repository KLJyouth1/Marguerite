# PRD：统一媒体工作流（工作流编排 / 视频生成 / 剪辑 / 超分 / 资产管理 / 剧本生成与管理）

**版本**：v1.0
**作者**：蓝图画 · 产品经理
**日期**：2026-11-17
**状态**：草稿（待评审）
**产品类型**：平台型（编排层）+ 内部工具
**关联阶段**：设计文档 P3「导演台闭环」的横向底座；PRD-①（短剧）与 PRD-②（分层改图）共用本编排层

---

## 1. 背景与目标

### 1.1 背景

- **现状（已核实，勿重复造）**：
  - 工作流：导演台已有六类节点（script/shot/prompt/generate/asset/canvas，`model.ts workflowNodesFor`）；
    `skills/workflow-canvas.yaml` 已定节点契约（输入 schema→动作→输出 schema→失败分支）、ComfyUI 兼容节点形状、
    DAG 禁环、幂等断点纪律；定时执行走 automations、多智能体分解走 subagent team DAG。
  - 视频生成：`studio.py` provider 探测（VideoCapabilities：available/reason/limits/quota）、首帧 `media.first_frame` 传文件。
  - 剪辑：对话式剪辑面板已存在（`core/src/gateway/media_edit.rs` + `core/src/tools/media_edit.rs`，`media.edit.state`：
    计划/分段/版本/渲染耗时/产物 SHA 全部来自真实 ffmpeg）。
  - 超分：`skills/video-superresolution.yaml` 已区分**真超分**（Real-ESRGAN ncnn-vulkan / ComfyUI 放大节点，GPU）
    与**插值放大**（ffmpeg lanczos+unsharp，不增信息），验收口径 ffprobe 三件套 + Laplacian 方差 + SSIM。
  - 资产：`scripts/asset_index.py`（SHA256 去重/类型/尺寸时长探测/duplicates，selftest 4 项）；
    studio 资产检索已有 token + 余弦语义通道；Asset lineage/disposition 完整。
  - 剧本：`scripts/screenplay_tool.py`（YAML⇄Fountain 往返、结构校验，selftest 4 项）。
- **痛点**：六块能力各自为战——没有统一的可执行 DAG 把「剧本→分镜→首帧→视频→超分→剪辑→入库」串成
  一条可断点续跑、失败有分支、每步留证据的流水线；超分与插值在交付话术里易被混为一谈。
- **为什么现在做**：短剧整集（PRD-①）与批量宣发（PRD-⑥）都需要这条底座；积木已齐，缺编排与证据纪律的产品化。

### 1.2 目标用户

| 用户角色 | 特征描述 | 核心诉求 | 使用场景 |
|---|---|---|---|
| 创作者 | 不想懂 ffmpeg/节点参数 | 一句话需求 → 可执行工作流 → 产物 | 「把这三镜剪成 30s 加字幕再放大」 |
| 高级用户/技术美术 | 会 ComfyUI | 节点契约可互转、参数可注入 | 导入 ComfyUI 工作流在画布编排 |
| 制片操作者 | 管批量任务 | 失败分支/断点/证据/台账 | overnight 批量出片查失败 |
| 验收者（测试） | 对账产物 | 每步外部副作用证据可查 | 核对 SHA/ffprobe/指标读数 |

### 1.3 业务目标与成功指标

| 目标 | 衡量指标 | 目标值 | 监测方式 |
|---|---|---|---|
| 全链路一条流水线 | 「剧本→入库」模板端到端成功率 | ≥ 80%（含降级出口，纯失败 ≤ 20%） | 工作流运行报告 |
| 失败可恢复 | 断点续跑重复执行节点数 | 0 | 运行日志对账 |
| 超分不撒谎 | 插值产物标注「插值非超分」覆盖率 | 100%（目标值，未验证；边界与验收口径见 AC-09） | 交付物标签审计 |
| 资产不失控 | 同 SHA 重复入库率 | 0（duplicates 可查但不重复建线） | asset_index 对账 |
| 证据完备 | 动作节点成功路径带外部证据 token 比例 | 100%（对齐 check_action_evidence；目标值，未验证，边界：仅限成功路径，失败路径走 AC-03 失败分支） | 门禁 |

## 2. 需求概述

以统一节点契约把剧本、生成、剪辑、超分、资产六面串成可编排、可续跑、每步留证据的媒体工作流底座。

## 3. 功能详细设计

### F1 统一工作流画布与执行（P0）

**用户故事**：作为创作者，我希望在画布上把媒体步骤连线成工作流并一键执行，以便不用手工串联工具。
**业务规则**：
1. 节点即契约：输入 schema → 动作 → 输出 schema → 失败分支；直连两节点输出必须覆盖下一跳输入（连線时校验，不满足即红）。
2. 节点形状兼容 ComfyUI：`{"<id>": {"inputs": {...}, "class_type": "...", "_meta": {...}}}`，可互转导入导出。
3. DAG 禁环；并行节点显式汇合点；共享前置（环境/能力探测）只注入一次，禁止每节点重复探测。
4. 失败是一等节点：每个写操作/外部调用节点必须有失败分支（重试 N → 降级 → 人工接管）；预算耗尽走「最小可交付」出口。
5. 幂等与断点：同输入重跑不产生副作用；长流程中间产物落盘可续跑。
6. **画布是编排层不是第五个执行引擎**：定时走 automations、分解走 subagent team、成片走 media.edit.state、
   节点动作调用既有工具面（screenplay_tool / video_gen / ffmpeg / realesrgan / asset_index / psd_layerize）。

**异常处理**：

| 异常场景 | 处理方式 | 用户提示 |
|---|---|---|
| 环/ schema 不覆盖 | 拒绝执行，标红连线 | 「节点 A 输出缺 B 必需字段 X」 |
| 执行器未注册 | 节点置不可用态 | 「class_type X 无执行器，缺依赖 Y」 |
| 中断 | 断点落盘，恢复时跳过已成功节点 | 恢复摘要 |

### F2 剧本生成与管理（P0）

**业务规则**：
1. YAML 单一真源 ⇄ Fountain 交换格式（screenplay_tool 往返一致）；结构校验拦：缺 title / 场景标题不合规 /
   beats 为空 / 对白缺角色或正文 / 未知 beat 类型。
2. 改稿按 id/heading 定位单条修改 + diff 摘要（哪场哪 beat 原文→新文）；结构变化先说明影响面。
3. 版本每轮 v1/v2… 不覆盖，入资产库建索引；CJK 角色名回读按四条件识别（不满足当动作行，如实标注）。
4. 校验只查结构不评文学质量；评审需求单独说明口径。版权：引用他人作品需用户自证授权。

### F3 视频生成调度（P0）

**业务规则**：
1. 执行前探测 VideoCapabilities（available/reason/limits.clipSeconds/quota）；不可用整条分支暂停并如实显示原因，不假装能生成。
2. 首帧图经 `media.first_frame` 传文件，不写进提示词；一次只生成一个镜头版本，多版本显式命名。
3. 时长/画幅超上游 limits 时显示 advisory（现有 durationAdvisory/aspectAdvisory 口径），规划层拆镜优先。
4. 成功 = 产物文件 + sha256 + ffprobe 探针 + 任务 request 留档；回读状态不算成功。

### F4 剪辑（P0）

**业务规则**：
1. 成片任务优先走对话式剪辑（media.edit.state）：对话说改法 → 面板出计划/分段/版本 → 真实 ffmpeg 渲染 → SHA 落台账。
2. 纯自动化场景给逐条可执行 FFmpeg 命令清单；剪映场景给草稿结构（轨道/片段/特效参数）——通道二选一，先查既有面。
3. 管线五段每段有验收物：分镜表 → 素材清单（缺口如实标注，不用占位图冒充）→ 秒级时间线 → 执行 → 导出验收
   （分辨率/码率/帧率/响度归一 -14 LUFS 基准 + 首中尾三帧抽查 + 音画同步）。
4. 转场不超过两种；口播与字幕对齐。

### F5 超分（P0）

**用户故事**：作为创作者，我希望把 720p 成片放大到 2K/4K，并清楚知道拿到的是真超分还是插值。
**业务规则**：
1. 三档通道显式选择与标注：**真超分**（Real-ESRGAN ncnn-vulkan，本机 Vulkan GPU）/ **AI 放大节点**（ComfyUI Upscale）/
   **插值放大**（ffmpeg lanczos+unsharp，只能救压缩糊不能造细节）。
2. 无 GPU 自动落插值档，产物与交付话术**必须标注「插值放大，非超分」**，100% 覆盖。
3. 验收不靠「看起来更清楚」：ffprobe 三件套（分辨率/帧率/时长与源对比，丢帧/变时长即失败）；
   抽同帧 Laplacian 方差对比（应上升）+ 振铃/噪点检查；有参考帧算 SSIM；音轨/色彩空间（BT.709）/pix_fmt 逐项核；
   体积预算（目标码率/CRF + 最终体积 + 膨胀倍数）如实报告。
4. 帧序列路线保留原音轨需显式 map；分片批量合并前校验帧数与时长一致。
5. 超分产物入台账版本线 `-x2`/`-x4` 后缀，不覆盖原片。

### F6 资产管理（P0）

**业务规则**：
1. SHA256 内容哈希建索引（不靠文件名猜）；类型 image/video/audio/layered/other；尺寸 Pillow、时长 ffprobe，
   探测不到留空不编造；索引 db 自身不入库；>512MB 跳过并计数。
2. 版本线纪律：同 sha 前缀 + 处理后缀（-src/-x2/-layered）；交付只给最终版 + 一句版本说明；
   删除前先 duplicates 检查（同哈希可能是另一次交付的引用）。
3. 检索：类型/标签/来源过滤 + 语义描述召回（studio 既有 token+余弦通道）；索引缺失明确报缺。
4. lineage 完整：shotId/jobId/promptVersionId/provider/model/params/parentAssetId；裁切/抽帧派生不覆盖原片。

### F7 工作流模板与批量（P1）

**业务规则**：内置模板（短片全链路 / 海报改稿 / 超分交付 / 剧本→分镜）；参数化注入批量执行；
每批产物参数一致（分辨率/长宽比/帧率逐项显式）；批量失败按片隔离不拖垮整批。

### F8 运行证据与审计（P0）

**业务规则**：每次运行产出报告（节点表：编号|名称|输入|动作|输出|失败分支|重试策略 + 实际执行行 + 证据 token +
耗时 + 产物 SHA）；动作类节点（run/start/launch/exec/download/stop 语义）成功路径必须带外部副作用证据
（对齐 `check_action_evidence` 门禁）；报告落盘可回看，运行历史进项目。

## 4. 非功能需求

| 类别 | 要求 | 验收标准 |
|---|---|---|
| 可靠性 | 断点续跑 | 已成功节点重跑数 = 0 |
| 性能 | 画布连线校验 | 即时反馈 < 100ms（前端校验） |
| 安全 | 回环边界 | 网关 127.0.0.1，不开放公网；外部调用凭证走既有 secrets 面 |
| 诚实性 | 能力/降级标注 | 插值非超分、素材缺口、配额未知三类标注 100% 覆盖 |

## 5. 数据需求（埋点）

| 事件名 | 触发条件 | 关键属性 | 用途 |
|---|---|---|---|
| wf_run_started / finished | 工作流运行起止 | runId, templateId, nodeCount, verdict | 成功率 |
| wf_node_failed / retried / degraded | 节点失败分支迁移 | nodeId, classType, attempt, fallbackPath | 失败分布 |
| wf_resumed | 断点续跑 | runId, skippedNodes | 幂等审计 |
| script_validated / exported | 剧本校验/导出 | issues, format(yaml/fountain), version | 剧本质量 |
| gen_capability_probed | 生成前探测 | available, reason, clipSeconds, quotaKnown | 能力透明度 |
| edit_render_completed | 剪辑渲染完成 | planId, segments, elapsedSec, artifactSha | 剪辑效率 |
| sr_completed | 超分/放大完成 | channel(esrgan/comfyui/lanczos), labeled, laplacianDelta, sizeBytes | 超分诚实性 |
| asset_indexed / dedup_hit | 入库/重复命中 | kind, shaPrefix, duplicateCount | 资产治理 |

## 6. 验收标准（Given-When-Then）

| 编号 | 场景 | Given | When | Then |
|---|---|---|---|---|
| AC-01 | 最小 DAG | 三节点（剧本→提示词→生成）工作流 | 执行 | 端到端产物落盘 + 运行报告含每节点证据 token；无额度时降级出口生效且标注 |
| AC-02 | 契约校验 | 含环 / 输出不覆盖输入的图 | 提交执行 | 拒绝执行并标红具体连线/字段，0 静默失败 |
| AC-03 | 失败分支 | 某外部调用节点必失败 | 执行 | 重试 N→降级→人工接管逐级触发，事件日志完整，其余分支不受阻塞 |
| AC-04 | 断点续跑 | 运行中断于节点 k | 恢复 | 节点 1..k-1 重跑数 = 0，报告 skippedNodes 与台账一致 |
| AC-05 | 剧本往返 | 合法 YAML 剧本 | 导出 Fountain 再回读 | 往返一致（screenplay_tool selftest 4 项 PASS）；改稿 diff 定位到 beat |
| AC-06 | 剧本负例 | 缺 title / 对白缺角色等 5 类反例 | 校验 | 逐条拦下，0 漏放 |
| AC-07 | 剪辑闭环 | 已有素材 + 一句改法 | 对话式剪辑 | 计划/分段/版本可见，渲染产物 SHA 与 ffprobe 实测一致，响度 -14 LUFS±1 |
| AC-08 | 超分真档 | 本机 Vulkan GPU 可用 | Real-ESRGAN ×2 | ffprobe 分辨率×2、帧率/时长与源一致（丢帧=0）；Laplacian 方差上升；音轨保留；报告含体积膨胀倍数 |
| AC-09 | 超分降级 | 无 GPU | 请求「超分」 | 自动落 lanczos 档且产物/话术标注「插值放大，非超分」；标注覆盖率 100% |
| AC-10 | 资产去重 | 同内容文件两路径 | 建索引 | duplicates 命中同 SHA；版本线不重复建；探测失败字段留空不编造 |
| AC-11 | ComfyUI 互转 | 合法 ComfyUI 工作流 JSON | 导入画布再导出 | 节点形状往返一致，inputs 纯数据可参数化 |
| AC-12 | 全链路模板 | 「剧本→分镜→首帧→视频→超分→剪辑→入库」模板 | 一键运行 | 运行报告七段齐全；每动作节点带外部证据；缺口/降级如实标注；产物入台账版本线 |

## 7. 可行性边界（诚实标注）

**本机 headless 可做（CPU/无外部额度）**：
DAG 编排/契约校验/失败分支/断点续跑、剧本 YAML⇄Fountain 与版本管理、分镜表/素材清单/时间线、
ffmpeg 全部剪辑操作（裁剪/拼接/字幕烧录/倍速/配乐对齐/响度归一）、**插值放大**（lanczos+unsharp，标注非超分）、
资产索引/去重/版本线/语义检索（本地索引）、运行报告与证据台账、ComfyUI 工作流形状互转（序列化层）。

**需本机 GPU 或外部资源**：
- **真超分**：Real-ESRGAN ncnn-vulkan 需本机 Vulkan GPU；ComfyUI 放大节点需本机 GPU + ComfyUI 服务。
- **视频/图片生成**：外部 provider 额度与 key（VideoCapabilities 探测为准）；本机 ComfyUI + GPU 可替代图片/部分视频工作流。
- **TTS/配音**：外部额度或本机语音模型（voiceover-studio 通道）。
- **剪映草稿**：草稿结构可 headless 生成，但剪映内渲染需本机安装剪映（非 headless 验收项）。

**降级路径**：
1. 无 GPU → 超分落插值档 + 100% 标注；ComfyUI 节点置不可用态并说明缺什么。
2. 无生成额度 → 工作流走「剧本/分镜/首帧占位缺口标注/剪辑编排/台账」最小可交付出口，动态分镜替代真片（PRD-① 降级 1 同源）。
3. 素材缺口 → 清单如实标注「需生成/需拍摄」，不用占位物充数。

> 边界：以上降级路径为草稿设计规则（未实现、未验证）；「100% 标注」是目标指标，验收口径见 AC-09。

## 8. 依赖与风险

| 风险/依赖 | 概率 | 影响 | 缓解措施 |
|---|---|---|---|
| 与既有执行面重复建设（第五引擎） | 中 | 规则漂移 | F1 规则 6：画布只做编排，动作全部调用既有面 |
| 插值被话术包装成超分 | 高 | 交付失信 | AC-09 100% 标注 + 门禁审计（目标缓解，未验证；边界：标注义务仅限插值档产物，口径见 AC-09） |
| ComfyUI 服务/模型缺失 | 中 | 节点不可用 | 执行器注册探测 + 不可用态如实报缺 |
| 长流程中断丢状态 | 中 | 重复烧配额 | 幂等 + 断点落盘（AC-04） |
| 大批量产物参数不一致 | 中 | 后期对不齐 | 模板参数逐项显式 + 批内一致性校验 |
| 完成声明纪律 | — | 伪完成 | 每工单新鲜证据；`verify.sh --clean --all` 全绿；退出码不经管道取 |

## 9. 垂直切片工单（示踪弹）

> 端到端贯穿「数据→逻辑→UI→测试」；Blocked by 全完成即在前缘。证据日志落 `D:/temp/`。

### MW-01 示踪弹：三节点最小 DAG 端到端执行 + 证据落盘
**Blocked by**: 无
**目标**：画布上「剧本→提示词→生成」三节点连线执行，产物与运行报告落盘（无额度走降级出口）。
**涉及层**：数据（运行记录/产物）；逻辑（节点契约执行器调用既有面）；UI（画布连线 + 运行态）；测试（AC-01）。
**验收**：AC-01 全过；每节点证据 token 可查。

### MW-02 契约校验 + 失败分支 + 断点续跑
**Blocked by**: MW-01
**目标**：禁环/schema 覆盖校验、三级失败分支、幂等续跑成为执行器硬约束。
**涉及层**：逻辑（校验/重试/降级/断点）；UI（标红连线 + 人工接管队列）；测试（AC-02/03/04 + 中断注入）。
**验收**：AC-02、AC-03、AC-04 全过。

### MW-03 剧本管理闭环（YAML⇄Fountain + diff + 版本）
**Blocked by**: 无（与 MW-01 并行）
**目标**：剧本面板完成校验/往返/定位改稿/版本入库全闭环。
**涉及层**：数据（版本线）；逻辑（screenplay_tool 封装）；UI（diff 摘要 + 版本列表）；测试（AC-05/06）。
**验收**：AC-05、AC-06 全过；selftest 4 项 PASS 证据附单。

### MW-04 资产台账闭环（索引/去重/版本线/检索）
**Blocked by**: 无（并行）
**目标**：scan→query→duplicates→版本线→语义检索一条链在 UI 可用。
**涉及层**：数据（assets.db）；逻辑（asset_index 封装 + studio 检索通道）；UI（资产库视图）；测试（AC-10 + 探测失败留空负例）。
**验收**：AC-10 全过；selftest 4 项 PASS；>512MB 跳过计数可见。

### MW-05 剪辑通道闭环（对话式剪辑优先）
**Blocked by**: MW-01
**目标**：一句改法 → 计划/分段/版本 → 真实 ffmpeg 渲染 → SHA 台账。
**涉及层**：逻辑（media.edit.state 对接）；UI（剪辑面板既有面走通）；测试（AC-07 + 命令清单通道负例）。
**验收**：AC-07 全过；首中尾三帧抽查记录附单。

### MW-06 超分双通道 + 诚实标注 + 量具验收
**Blocked by**: MW-04
**目标**：真超分/插值双通道可选可降级，ffprobe+Laplacian+体积报告随单，插值 100% 标注（目标指标，未验证；边界：标注义务仅限插值通道产物，验收口径见 AC-08/AC-09）。
**涉及层**：逻辑（通道探测/路由/量具）；数据（-x2 版本线）；UI（通道选择 + 标注）；测试（AC-08/09 + 无 GPU 负例）。
**验收**：AC-08（有 GPU 时）或 AC-09（无 GPU 时）全过；丢帧/变时长 = 0。

### MW-07 ComfyUI 互转 + 模板参数化
**Blocked by**: MW-02
**目标**：ComfyUI 工作流导入导出往返一致；模板参数注入批量执行。
**涉及层**：逻辑（形状互转/参数注入）；UI（导入导出入口）；测试（AC-11 + 批内参数一致性）。
**验收**：AC-11 全过；ComfyUI 服务缺失时如实报缺不假装可执行。

### MW-08 全链路模板一键运行 + 运行报告
**Blocked by**: MW-03, MW-05, MW-06, MW-07
**目标**：「剧本→分镜→首帧→视频→超分→剪辑→入库」模板端到端，报告七段齐全。
**涉及层**：全链路；测试（AC-12 + 降级路径全覆盖负例）。
**验收**：AC-12 全过；完成声明附本次 `verify.sh --clean --all` 全绿证据。

## 附录：现状证据路径

- `webui/src/studio/model.ts`（workflowNodesFor / VideoCapabilities / Asset lineage）
- `pyengine/src/opensquilla/gateway/studio.py`（provider 探测 / 资产检索 / 媒体探针）
- `core/src/gateway/media_edit.rs`、`core/src/tools/media_edit.rs`（media.edit.state）
- `skills/workflow-canvas.yaml`、`skills/video-edit-pipeline.yaml`、`skills/video-superresolution.yaml`、
  `skills/asset-library.yaml`、`skills/screenplay-studio.yaml`、`skills/media-gen-pipeline.yaml`、`skills/comfyui-pipeline.yaml`
- `scripts/asset_index.py`、`scripts/screenplay_tool.py`
- 关联 PRD：`2026-11-17-short-drama-episode.md`（集层语义）、`2026-11-17-layered-image-editor.md`（改稿节点）