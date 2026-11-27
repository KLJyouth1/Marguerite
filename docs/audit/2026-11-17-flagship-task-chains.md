# 2026-11-17 十条旗舰任务链能力映射（首版）

> 归属：计划 `docs/plans/2026-11-17-flagship-task-execution.md` Task A3。
> 作者：项目经理（调研员分派连续三次未返回，本版由项目经理基于仓库静态核对 + 已有真机审计证据独立产出）。
> **零源码改动、零构建、零依赖安装、零提交、零真实凭据。**
>
> **证据分级**：`E2` 本轮真机/真跑实测 ｜ `E1` 静态 path:line ｜ `E0` 推断 ｜ `不可评` 缺前提。
> **首版的边界**：十条链**没有任何一条被端到端真跑过**。凡「执行」「产物落盘」两栏，除特别标注 E2，
> 其余都是「代码存在」而非「跑通」。absence（不存在）断言均做过别名扫描，扫描口径写在条目里。

---

## 1. 能力底座（这决定了十条链不是从零开始）

| 层 | 现状 | 证据 |
|---|---|---|
| 原生工具（Rust core） | **40+ 个真注册**：文件/终端/浏览器/OCR(图像+屏幕)/键鼠/窗口/剪贴板/进程/办公自动化/媒体/图像生成/视频生成/代码视频/Manim/网页视频/音频转写与合成/录屏回放/Blender/记忆/深度研究/视觉/自动化/战术 | E1 `core/src/tools/builtin.rs:142-230`（注册表）、`register_builtin_tools_with_roots:130` |
| 技能（声明式） | **56 个**技能，含 psd-layer-edit / screenplay-studio / wps-office-ops / cli-anything-wps / blender-swarm-modeling / video-edit-pipeline / media-gen-pipeline / comfyui-pipeline / miniprogram-dev / mobile-app-dev / workflow-canvas / backend-api-design / db-schema-review / admin-console-design | E1 `skills/`（`ls skills \| wc -l` = 56） |
| 技能可达性 | 三级加载：元数据常驻 → `list_skills` → `use_skill` 载入正文（上限 4000 字）；运行时提示词显式要求「需要专业能力时先 list_skills 再 use_skill」 | E1 `core/src/skills/loader.rs:22-32`、`core/src/agent/runtime.rs:223` |
| 编排形态 | `single \| subagent \| team \| expert \| swarm`；swarm → `team.run.background`（长任务台账 + 心跳/检查点/完成态） | E1 `core/src/gateway/orchestrate.rs:34-50, 112-114` |
| 网关方法 | pyengine 侧 **286** 个 `@_d.method`，分组：sandbox 25 / sessions 22 / memory 20 / onboarding 19 / exec 19 / meta 18 / models 15 / skills 11 / … | E1（本轮 `grep -rho '@_d\.method("[a-z0-9_.]*"' pyengine/src` 计数） |
| **可复用脚本（CLI，非一等工具）** | `scripts/screenplay_tool.py`（YAML⇄Fountain + 结构校验 + selftest）、`scripts/asset_index.py`（按内容哈希建 SQLite 资产索引）、`scripts/psd_layerize.py`（分层重建 → PSD） | E1（`ls -l`：10851 / 8166 / 26952 字节） |
| 事件面终态 | **已修**：8 个 `AgentTaskStatus` 终态 + `agent.started/stopped` 原样到前端，守卫枚举驱动 | E2 本轮 core 13/13 + 23/23 + 前端 5/5 绿；负例自证 exit 101 |

**一句话结论：能力大半在，断在「可发现、可发起、可看进度、可验产物」四段。**

---

## 2. 十条链逐条映射

### 链 1｜画布前端设计稿 + 画板设计前后端与数据流程图 + 鼠标集群并行

| 段 | 现状 | 证据 |
|---|---|---|
| chat 意图 | 可路由到技能（workflow-canvas 讲 DAG/节点、frontend-aesthetics） | E1 `skills/workflow-canvas.yaml`、`skills/frontend-aesthetics.yaml` |
| 能力路由 | **缺「架构图/数据流图」专门能力**：`skills/` 内无 mermaid/架构图技能；别名扫描（mermaid / 架构图 / 数据流图 / architecture-diagram）只命中 codebuddy 厂商文档 | E1（扫描口径见上） |
| 编排（鼠标集群） | swarm 形态存在，可起多成员；但 `/design` 的在场态走 **2.5s 轮询**（独处退避 8s），且 `design/api.ts` 裸 fetch 不走网关 RPC | E1 `webui/src/design/sync.ts:2,9,12`、`design/api.ts:65-123` |
| 执行 | `/design` 画布工具集完整（Move/Hand/Frame/Rect/Ellipse/Text/Grid/Snap/Undo/Redo/Save version/Export PNG/Export tokens）；真机光标停在 `cursor--stale` | E2 运行时审计（15 路由渲染、`imgEdit:[]`、stale 冻结） |
| 产物落盘 | 可导出 PNG / design tokens；版本计数 `r21 · 21 ops` 可见 | E2（同查看可见） |

**缺口**：① 架构图/数据流图没有生成器，只能靠模型写 SVG/mermaid 文本；② 多人/多光标无实时性保证，拖拽是否生效真机未证实；③ EN 界面被中文示例内容污染、图标回退成「用」字。
**最小切片**：让 swarm 的三个工位分别产出「页面稿 / 架构图(mermaid) / 数据流图(mermaid)」→ 统一写入 design 画布节点 → 导出 PNG + tokens → 用像素/文本断言验收。**先不碰 presence 传输栈**（那是 B7）。

---

### 链 2｜3D 建模（图片或文本 1:1 还原与渲染）

| 段 | 现状 | 证据 |
|---|---|---|
| chat 意图 | 可加载 blender3d / blender-swarm-modeling（建模/材质/灯光/渲染工位分工） | E1 `skills/blender3d.yaml`、`skills/blender-swarm-modeling.yaml` |
| 能力路由 | `blender` 工具三动作 `probe \| run_script \| render`，超时 900s，内部按动作收紧 | E1 `core/src/tools/blender.rs:113, 260` |
| 编排 | swarm 工位分工在技能里已写死（建模/材质/灯光/渲染） | E1（技能正文） |
| 执行 | 工具为**可选注册**：Blender 未安装则跳过且不拖累其它工具 | E1 `builtin.rs:256-263` |
| 产物落盘 | `render` 出图；产物登记走 `file_change::record_artifact` | E1 |
| **图片→1:1 还原** | **缺失**：别名扫描（photogrammetry / image-to-3d / depth-estimation / triposr / instantmesh）在 core / pyengine/src / skills **零命中** | E1（扫描口径见上） |

**缺口**：文本→Blender 脚本→渲染这条链**结构完整**；「根据图片 1:1 还原」没有重建管线（无深度估计/多视图/网格重建），只能由模型凭视觉猜测建模 ⇒ 达不到 1:1。
**最小切片**：先交付「文本→参数化模型→多角度渲染→产物落盘」并验收（可验、可复现）；图片 1:1 单列为研究项（需引入 TripoSR/InstantMesh 一类模型或商业 API，含许可证评估）。

---

### 链 3｜鼠标集群操控电脑 + 可视化剪辑某目录素材

| 段 | 现状 | 证据 |
|---|---|---|
| chat 意图 | 可加载 video-edit-pipeline（分镜表/素材清单/时间线/FFmpeg） | E1 `skills/video-edit-pipeline.yaml` |
| 能力路由 | `media` 工具含**对话式剪辑动作** `analyze \| plan \| cut \| render \| revise \| rollback \| state`，工程态落 `.marguerite/media-edit` | E1 `core/src/tools/media_edit.rs:48-52`、经 `MediaTool::execute` 分派 |
| 编排 | 鼠标集群 = swarm + `desktop_launch/attach/action` + 键鼠/OCR | E1 `core/src/tools/computer_use.rs:2605/2639/2729` |
| 执行 | FFmpeg 真桥（probe/convert/frames/thumbnail）；验收工具有 `frame_diff`、`detectorscope`、`ocr_screen` 可做客观校验 | E1 `tools/media.rs`、`tools/frame_diff.rs`、`tools/detectorscope.rs` |
| 产物落盘 | render 出 mp4；有 `rollback`/`state` 支撑可回退 | E1 |
| **剪映 / Adobe** | **无实现**：别名扫描（capcut / 剪映）在 core / pyengine/src / scripts / skills 仅 `code_video.rs` 一处提及，无 COM/CLI 集成 | E1（扫描口径见上） |
| UI 剪辑面板 | **缺**：`/editor` 是文本编辑器；`/design` 工具栏 `imgEdit:[]` | E2 运行时审计 |

**缺口**：能力在工具层，**UI 没有剪辑面板**，只能在对话里跑；剪映/Adobe 自动化完全没有。
**最小切片**：一句话 → `media analyze/plan/cut/render` → mp4 落盘 → `frame_diff` + `detectorscope` 客观验收（这是十条链里**最容易做成可验证闭环**的一条）。第三方软件推迟。

---

### 链 4｜画布编排工作流做 30 集短剧（自动 Q&A 生成剧本）+ 资产 + 导演台/场务

| 段 | 现状 | 证据 |
|---|---|---|
| chat 意图 | 可加载 screenplay-studio（YAML⇄Fountain、场景/对白结构校验、改稿可 diff） | E1 `skills/screenplay-studio.yaml` |
| 能力路由 | 剧本 = 技能 + 模型；分镜资产 = `image_gen`/`video_gen`；台账 = `skills/asset-library.yaml` | E1 |
| 编排（画布工作流） | **`WorkflowEngine` 存在但零消费者**：`core/src/workflow/mod.rs:108` 仅被自身与自身测试引用；网关侧 workflow 方法 **0** | E1 + E2（上轮 `grep -c workflow core/src/gateway/methods.rs` = 0） |
| 执行 | 导演台/场务面板真渲染（Camera/Lens·DOF/Lighting/Blocking/Delivery/Prompt write-back），但**零运行态块** | E2 运行时审计 |
| 产物落盘 | 剧本 YAML/Fountain 可落盘（技能定义）；分镜图/视频随各自工具落盘 | E1，**未真跑** |
| 30 集批量 | **结构与台账已有脚本**：`scripts/screenplay_tool.py` 做 YAML 真源/校验/Fountain 互转，`scripts/asset_index.py` 按内容哈希建资产索引；缺的是**批处理编排 + UI 进度**（无编排器，`WorkflowEngine` 零消费者） | E1（`ls -l` + 两脚本头部用法）、E0（无消费者推断） |

**缺口**：零件比预期齐 —— 剧本结构校验（`screenplay_tool.py`）、资产台账（`asset_index.py`）都是现成的；缺的是**把它们串成一条可跑 30 集的流水线**：批处理、断点续跑、`/studio` 面板读同一份台账显示进度。`WorkflowEngine` 仍是零消费者。
**最小切片**：`screenplay-studio` 出 30 集 YAML → `screenplay_tool.py --validate` 卡结构 → 脚本循环 `image_gen` 出分镜 → `asset_index.py --scan` 入台账 → 面板展示「第 N/30 集」。**先不复活 `WorkflowEngine`**（接它等于同时做编排器 + UI + 持久化三件事）。

---

### 链 5｜按提示词生成图片

| 段 | 现状 | 证据 |
|---|---|---|
| chat 意图 | 可加载 media-gen-pipeline / comfyui-pipeline | E1 `skills/media-gen-pipeline.yaml`、`skills/comfyui-pipeline.yaml` |
| 能力路由 | **双引擎都有**：core `ImageGenerateTool`（OpenAI 兼容 `data[].b64_json`/`url`）；pyengine `image_generate` | E1 `core/src/tools/image_gen.rs:109-151`、`pyengine/src/opensquilla/tools/builtin/media.py:515` |
| 执行 | 真机未跑（无真实 provider 时的 mock 路径未验） | 不可评 |
| 产物落盘 | 生成后登记为 artifact（pyengine 描述里明确 artifact 注册语义） | E1 `media.py:517-520` |
| 可发现性 | **主入口不可发现**：composer Capabilities 弹层无 image/PPT/Word 项；`/capabilities-hub` 显示 Registry unavailable | E2 运行时审计 P1-2 |

**缺口**：唯一阻碍是「找不到入口」，能力本身完整。
**最小切片**：对话页一句话 → 图片落盘 → 产物面板可见。**这是打通「一句话→产物」范式的最短链，应作为 C 波第一片。**

---

### 链 6｜图片 → 可编辑 PSD（不损伤主体）

| 段 | 现状 | 证据 |
|---|---|---|
| chat 意图 | 技能 `psd-layer-edit`（类PSD/分层改图/改文字/去主体/inpaint） | E1 `skills/psd-layer-edit.yaml` |
| 能力路由 | **`image_generate` 的工具描述里显式引导**：改文字/去主体先走 `psd-layer-edit` 技能（`scripts/psd_layerize.py`），只动自己的层、背景不留残影 | E1 `pyengine/src/opensquilla/tools/builtin/media.py:523-527` |
| 执行 | 脚本 608 行：`cv2.inpaint(TELEA)` 抹除 → 主体层羽化 alpha → 文字层按 bbox 重排 + 字体拟合/描边/投影/渐变 → `pytoshop` 写 `.psd` + manifest | E1 `scripts/psd_layerize.py:1-30`（头注释即规格） |
| 产物落盘 | `*.psd`（PS/GIMP/Krita 可开）+ 合成 `*.png`；文字层是栅格层 + manifest 语义（非可编辑文本层） | E1 |
| 真机 | **未跑**：依赖 `cv2` / `pytoshop` / 字体文件，本轮未验证环境是否齐 | 不可评 |
| **输入前提（脚本自陈边界）** | ① 文字框需**外部 OCR 或人工标注**提供（脚本刻意不做 OCR，避免猜错位置抹坏背景）；② 字体是**拟合**（宽度/高度匹配 + 水平缩放），不是字体识别；③ inpaint 对纯色/渐变近乎完美，强纹理会有涂抹感；④ 文字层是**栅格层**，非 Photoshop 原生 type layer，「可改」靠 manifest 重渲 | E1 `scripts/psd_layerize.py` 头注释「诚实的边界」段 |

**缺口**：实现是真的，但**不是一等工具**（没有 schema、没有产物校验、没有失败回传），只能靠模型读技能后自己跑脚本；文字层是栅格化 + manifest，「可编辑」是有限语义。输入侧的 OCR 我们用**已有的** `ocr_image` / `ocr_screen` 工具就能补上，不需要新能力。
**最小切片**：一句话 → `ocr_image` 取文字框 → `psd_layerize.py` 分层 → `.psd` 落盘 → 用像素差（`frame_diff`）+ 层清单断言「改文字后背景零变化」。同时把脚本包成带 schema 的一等工具（这是最值得做的一等化）。

---

### 链 7｜WPS 做国赛级 PPT + SWOT + 财务报表进 Word

| 段 | 现状 | 证据 |
|---|---|---|
| chat 意图 | 可加载 wps-office-ops（OOXML 结构化读写/模板填充/批量生成，**要求产物必须打开验收**）与第三方 `cli-anything-wps`（COM 操控 KWPS/KET/KWPP） | E1 `skills/wps-office-ops.yaml`、`skills/cli-anything-wps/SKILL.md`（含 PROVENANCE） |
| 能力路由 | `office_automation` 工具：`create_word \| create_excel \| create_ppt \| open \| save \| export_pdf`，**WPS/MS Office COM**，非 Windows 走 Python 回退；产物会登记 | E1 `core/src/tools/builtin/win_auto.rs:344-372` |
| 执行 | OOXML 校验器：docx 必含 `word/document.xml`、pptx 必含 `ppt/presentation.xml`、xlsx 必含 `xl/workbook.xml` | E1 `core/src/tools/ooxml.rs:125-127` |
| 产物落盘 | docx/xlsx/pptx/pdf，有 artifact 登记 + zip 结构校验（可机器验收） | E1 |
| SWOT / 财务 | 内容由模型生成，无专门模板/数据校验 | E0 |
| 审美 | **不可评**：无真实凭据真机跑过；「国赛级/商业团队级」需要设计资产（模板、母版、配色）而非代码能力 | 不可评 |

**缺口**：能写进文件、能校验结构；「精致审美」缺模板资产与视觉验收基线。
**最小切片**：SWOT(md) → 模板填充 → `.pptx` → `ooxml` 结构校验 + 真打开截图 → 用「版式规则检查」（字号层级/留白/对齐）做客观验收，而不是主观说好看。

---

### 链 8｜完整 ERP（前端 + 后端 + 数据库，满足 50 人公司）

| 段 | 现状 | 证据 |
|---|---|---|
| chat 意图 | 可加载 backend-api-design / db-schema-review / admin-console-design | E1 `skills/backend-api-design.yaml`、`db-schema-review.yaml`、`admin-console-design.yaml` |
| 能力路由 | 纯代码生成：`read/write/edit_file` + `apply_patch` + `shell_exec` + `terminal`（真 PTY）+ `git` + `code_exec` | E1 `builtin.rs:142-200`、`tools/terminal.rs` |
| 编排 | team/swarm 可分前后端/数据库工位 | E1 `orchestrate.rs:34-50` |
| 执行 | **未跑**：没有任何 ERP 类脚手架或验收器 | 不可评 |
| 产物落盘 | 文件落盘 = 代码；运行验证需 DB/服务依赖 | 不可评 |

**缺口**：不是能力缺口，是**验收缺口** —— 没有「起服务、连库、跑迁移、跑冒烟」的标准夹具；50 人需求本身需要澄清（组织/权限/模块范围）。
**最小切片**：不追求完整 ERP，先做「一句话 → 生成可运行的最小三层骨架（1 张表 + 1 个 API + 1 个列表页）→ 起服务 → 冒烟通过」，把闭环证明出来再扩模块。

---

### 链 9｜iOS 风格情感陪伴 APP

| 段 | 现状 | 证据 |
|---|---|---|
| chat 意图 | 可加载 mobile-app-dev（Capacitor / Tauri Mobile / Expo / Flutter 选型 + Maestro 端到端） | E1 `skills/mobile-app-dev.yaml` |
| 能力路由 | 代码生成工具同上；**无可运行 APP 客户端** | E1 + E2（调研员扫 pubspec/capacitor/podspec/AndroidManifest/build.gradle/Package.swift = 全 0；PWA manifest/sw = 0） |
| 执行 | iOS 真机/模拟器需 macOS + 签名 ⇒ **Windows 本机不可评** | 不可评 |
| 产物落盘 | Windows 上可产出 Capacitor/Expo 工程源码与 Web 预览；iOS 包不可 | E0 |
| 产品本体 | `/miniapp` 是「生成小程序」不是本产品 APP；四端闭环仍缺 APP 端 | E2 |

**缺口**：iOS 是**外部条件阻塞**（签名/构建机），不是代码能力问题；同时本产品自己的 APP 端不存在。
**最小切片**：Windows 可验部分 = 「一句话 → Capacitor 工程 + Web 预览可跑 + Maestro 用例通过」；iOS 真机单列为需外部条件。

---

### 链 10｜小程序游戏（吸引人、简单、充值与广告变现，素材自生成）

| 段 | 现状 | 证据 |
|---|---|---|
| chat 意图 | 可加载 miniprogram-dev（WXML/WXSS + 开发者工具 CLI + miniprogram-automator + 分包） | E1 `skills/miniprogram-dev.yaml` |
| 能力路由 | core 有**小程序脚手架 + 诊断**：`miniapp::{mod, scaffold, diagnose}`，网关有 miniapp 方法；`/control/miniapp` 是生成器且产物不落盘 | E1 `core/src/miniapp/*`、`core/src/gateway/methods.rs`；E2 运行时审计 |
| 编排 | team/swarm 可分「玩法 / 美术 / 变现 / 测试」工位 | E1 |
| 执行 | 需微信开发者工具（CLI 预览/上传）；**未跑** | 不可评 |
| 产物落盘 | 脚手架能落盘；`/miniapp` 页面的产物**不落盘**（页面自陈） | E1/E2 |
| 变现 | 充值/广告依赖微信支付与流量主资质 | 不可评（外部条件） |

**缺口**：脚手架 + 技能在，**缺玩法与美术资产**；页面生成的产物不落盘是硬伤。
**最小切片**：`miniapp.scaffold` → 一个可玩的最小玩法（单关卡）→ 素材用 `image_gen` 生成 → 开发者工具预览截图验收；变现推迟到资质就绪。

---

## 3. 优先级（按「用户可感知完成度 / 施工成本」）

| 档 | 链 | 理由 |
|---|---|---|
| **第一档（现在就能做成可验闭环）** | 链 5 图片生成 → 链 6 PSD 分层 → 链 3 素材剪辑 | 工具/脚本都在，验收工具有（artifact / frame_diff / ooxml），只差「一句话入口 + 产物面板 + 断言」 |
| **第二档（缺胶水，不缺零件）** | 链 1 设计稿+图 → 链 7 WPS/PPT → 链 4 短剧批处理 | 缺的是编排/模板/台账，不是底层能力 |
| **第三档（外部条件或研究项）** | 链 2 图片 1:1 3D、链 8 ERP、链 9 iOS、链 10 小程序变现 | 需重建模型 / 需求澄清 / macOS 签名 / 平台资质 |

## 4. 第三方与开源边界（只给结论，未下载未安装）

| 目标 | 路径 | 边界 |
|---|---|---|
| WPS 自动化 | 已有 `cli-anything-wps` 技能（COM: KWPS/KET/KWPP）+ 内置 `office_automation` COM 工具 | 需本机装 WPS；COM 需桌面会话（无头服务不可用）；分发需遵守其 PROVENANCE/许可 |
| 剪映 / CapCut | **无实现**，别名扫描仅一处提及 | 无官方开放 API/CLI；走 UI 自动化脆弱且受 ToS 约束，不建议投 |
| Adobe | **无实现** | 同上，且需订阅授权 |
| 3D 图片重建 | 无实现 | 需引入 TripoSR / InstantMesh 一类模型（**许可证须逐个核**，权重常与代码分离） |
| 工作流 DAG | `WorkflowEngine` 自研已存在 | 若外购/引入需评估 langgraph(MIT)/excalidraw(MIT) 等；首版建议先用自研 + 脚本胶水 |
| 小程序 | 已有 scaffold + automator 路径 | 微信开发者工具与资质为外部前提 |

## 5. 速度与准确率

- **路由降级（可复现）**：网关日志 `No module named 'joblib'` → `squilla_router.strategy_unavailable` → `local ML routing is disabled … using default-tier routing`。E2（运行时审计）。
  依赖补齐口径需在 pyengine 环境中确认（**本次未执行安装**）；补齐前「准确率」问题长期存在于默认档。
- **无效往返**：`/api/health` 每 ~5s 一次 404（30s 内 8 次、无退避）；一次页面加载 33 个 RPC，其中 ≥5 个必 `METHOD_NOT_FOUND`。E2。
- **无质量量具**：路由命中率/降级率、生成任务成功率、产物一次通过率，均无界面化指标 ⇒ **无法量化「准确率高不高」**，只能靠本文件的产物断言逐链补。

## 6. 未覆盖与不可评（诚实清单）

- **十条链零端到端真跑**：全部「执行/产物」栏为 E1 或 不可评。
- **本地存在历史真跑痕迹，但不可复现**：`artifacts/muse/poster/psd/poster-v{1,2}.layers.json` 含完整层清单与 `rerender` 命令，说明 `psd_layerize.py` 至少真跑过两次；但 `artifacts/` 不随仓库发布（`git ls-files artifacts` = 0），clone 后看不到，**只能算 E2-local，不能作为交付证据**。
- 未验证：Blender 是否已安装（可选注册）、`psd_layerize.py` 的 cv2/pytoshop 依赖是否齐、`image_generate`/`video_gen` 的真实 provider 通路、WPS COM 在本机是否可用、微信开发者工具是否可用。
- 未抓取外部资料（本轮无网络取证）；第三方许可证结论基于仓库内 PROVENANCE 与公开常识，**未逐个核 LICENSE 全文**。
- 未覆盖 `/island`、`/computer-use` 等页面的真机执行（上轮审计为渲染级）。
- 上轮调研员报告中的两条过期结论已采纳修正：wiring B 轴现值为 0（基线被写成空集，棘轮对**新增**债务失明）；`themes/macaron` 已于 2026-11-17 落地（问题从「有没有」改为「是否默认 + 是否成体系」）。

## 7. 本轮实际只读命令与退出码（摘要）

```text
grep -rho '@_d.method("…"' pyengine/src | wc -l        → 286
ls core/src/tools/                                     → 40 个模块（含 blender/media_edit/ooxml/…）
grep -rho 'name: "[a-z0-9_]*"' core/src/tools/*.rs      → E1（注册名见 builtin.rs:142-230）
ls skills | wc -l                                      → 56
git grep -li 'mermaid|架构图|数据流图' -- skills        → 仅 codebuddy 厂商文档（无自研架构图技能）
git grep -li 'capcut|剪映' -- core pyengine/src scripts skills webui/src → code_video.rs 1 处提及，无实现
git grep -li 'photogrammetry|image-to-3d|depth-estim|triposr|instantmesh' -- core pyengine/src skills → 0
head -20 scripts/psd_layerize.py                        → 608 行，cv2 inpaint + pytoshop 写 PSD + manifest
ls -l scripts/{screenplay_tool,asset_index,psd_layerize}.py → 10851 / 8166 / 26952 字节（11-15/11-16）
head -18 scripts/screenplay_tool.py                     → YAML⇄Fountain + --validate + --selftest
head -12 scripts/asset_index.py                         → 按内容哈希建 SQLite 资产索引
```

**未执行**：cargo / verify.sh / npm / pip 任何安装或构建；未起任何服务；除本文件外无写入。
