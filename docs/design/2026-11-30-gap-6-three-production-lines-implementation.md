# 短剧一集 / 3D 公主 / Office 文档表单 —— 落地实现对照（2026-11-30）

三份 PRD 的代码载体落点与验收口径对照。本文只记「已落盘的代码」，不声称任何运行验证——
完成声明以 `bash scripts/verify.sh --clean --all` 全绿为准。

## ① 短剧一集（docs/prd/2026-11-17-short-drama-episode.md）

载体：`workbench/backend/marguerite_workbench/drama/`（screenplay · queue · delivery）+ `tests/test_drama_episode.py`。

| PRD 承诺 | 代码载体 | 验收口径 |
|---|---|---|
| F1 集→场→镜三级剧本 + 校验 | `screenplay.validate_episode`（标题/HEADING_RE 场记/镜头时长 1–30s/总时长 ±60s） | AC-02 |
| F1 镜头预算表 | `screenplay.budget_table`（镜数×时长×单镜成本，超 cap 判 `over_budget`） | AC-02 |
| F1 批准纪律（改稿即失效、二次批准） | `Episode.is_approved` + `queue.submit_shot` 的 `APPROVAL_NOT_GRANTED` 拒绝 | AC-03 |
| F2 身份一致性双参考链路 | `submit_shot` 强制 `identityRef.sha256` + `compositionRef.sha256` 入 request（可查证） | AC-04 |
| F4 批量队列 + 三级失败分支 | `queue.report_failure`：换结构重试×2 → kenburns 降级 → 人工接管 | AC-08 |
| F4 断点续跑（零重跑） | 队列状态 JSON 落盘 + `resume()`（`skippedRerun` 对账，`ALREADY_DONE` 拒绝重跑） | AC-06 |
| F4 外部副作用证据 | `report_success`：产物文件存在 + sha256 回填一致，否则 `NO_EVIDENCE` | check_action_evidence 同源 |
| F6 剪辑合成（FFmpeg 命令清单形态） | `delivery.build_edit_plan`（concat demuxer 清单，转场 ≤2 种，缺镜拒合成） | AC-09 |
| F6 EDL 时间码表 | `delivery.export_edl`（CMX3600 风格，降级片段行内标注） | AC-09/11 |
| F7 配额护栏 | `queue.QuotaGuard`：预估超 cap 自动暂停（`drama_quota_guard_triggered` 事件）；配额未知走保守镜数上限 | AC-07 |
| F8 整片审片聚合 + 五件套 | `delivery.check_deliverables`（五件套缺一判缺；hard_fail 非空判不通过；未实测项列 `unverified`） | AC-09/10 |
| §5 埋点 | 队列事件 JSONL（drama_job_submitted/succeeded/failed、drama_quota_guard_triggered、drama_resume） | 埋点表 |

诚实边界：视频/图片/TTS 真实生成依赖外部额度，本载体只做编排、台账与判定；
无额度场景的「动态分镜」以 `degraded` 标注「非实拍成片」贯穿 EDL 与交付报告（AC-11）。

## ② 3D 公主（docs/prd/2026-11-17-princess-3d.md）

载体：`blender/princess/`（princess_pipeline · glb_readback · scan_gate）+ `tests/test_princess_gauges.py`。

| PRD 承诺 | 代码载体 | 验收口径 |
|---|---|---|
| F2/F3/F4/F5 headless bpy 管线（blockout→PBR→三点光→Cycles CPU 渲染→导出） | `princess_pipeline.build_blockout / apply_pbr_materials / setup_three_point_lights / render_views`（耗时/设备如实记录） | AC-01/03/05/06 |
| F7 四件套（.blend+FBX+GLB+渲染图+校验报告） | `princess_pipeline.export_deliverables`（princess.v1 版本线，不覆盖） | AC-09 |
| F7 FBX/GLB headless 回读（非空 + 身高 ±0.05m） | FBX：bpy import_scene 回读；GLB：`glb_readback`（纯 stdlib 解析 JSON chunk + accessor min/max 身高） | AC-07 |
| F2 非流形=0 | `princess_pipeline.count_non_manifold`（bmesh 实测） | AC-04 |
| F7 游戏就绪纪律 | `report.gameReady` 五条件全过才标「游戏就绪」，否则「DCC 资产」 | AC-07 |
| F8 真人扫描输入契约 + 授权门禁 | `scan_gate.check_scan_gate`（≥24 张照片或 OBJ/PLY + 授权文件，缺任一拒绝并逐项列缺） | AC-10 |
| 工位交棒验收单 | `princess_pipeline.handoff_checklist`（blockout/material/light/render/export，任一不合格不交棒） | §1.3 集群纪律 |
| 降级诚实标注 | 报告固定 `level="代理级（blockout），非精模"`；渲染未跑如实标 `renderSkipped` | AC-11 |

运行方式见 `blender/princess/README.md`（随仓 Blender headless / `--verify-glb` 纯校验）。

## ③ Office 文档与表单（docs/prd/2026-11-17-office-docs-forms.md）

载体：`workbench/backend/marguerite_workbench/office/`（form_schema · docx_fill · deck_gate）+ `tests/test_office_forms.py`。

| PRD 承诺 | 代码载体 | 验收口径 |
|---|---|---|
| F3/F4 表单 schema 单一真源（Web JSON / xlsx 同源） | `office.form_schema.FormSchema`（`to_web_schema` 与 `export_xlsx` 同一份字段定义） | AC-05 |
| F4 校验负例逐项拒绝并定位字段 | `FormSchema.validate_record` 返回 `(field, error)` 列表 | AC-05 |
| F3 xlsx 真实类型 + 数据验证 + 汇总公式 | `export_xlsx`（number→float、date→date、DataValidation、SUM 汇总区）；openpyxl 缺失如实降级 CSV | AC-04 |
| F3 公式重算诚实标注 | `recalcChecked=False` + `recalcSteps`（「未重算」标注，降级路径 3） | AC-04 |
| F2 docx {{field}} 填充零残留 | `docx_fill.fill_template`（段落级跨 run 合并替换）+ `residual_scan`（必须 0） | AC-03 |
| F1 大纲→页计划 | `deck_gate.outline_to_plan`（空页拒绝） | OF-01 |
| F1 deck_check 质量闸 | `deck_gate.run_deck_gate`（优先委托 `scripts/ppt_deck.py` 真量具；依赖缺失降级 `structural_scan` 并如实标注 `gate` 档位） | AC-01/02/10 |
| F1 样式纪律抽检 | `structural_scan` 的逐 run 内联硬编码色计数 | AC-02 |
| F6 动效通道披露 | `deck_gate.motion_channel`（有 WPS→wps，无→ooxml，交付说明必写实际通道） | AC-08 |
| F8 打开验收门禁 | `deck_gate.open_acceptance`（real 待人回填 pass/fail；无 Office/WPS → structural + 「结构校验，未实机打开」+ 人工打开清单） | AC-11 |

## 与 PRD 的偏差（有意为之，需评审确认）

1. **剧本真源格式**：PRD 写 YAML 单一真源；实现用 JSON（workbench 是依赖轻量层，
   verify.sh 不保证 PyYAML），Fountain 导出与场记校验规则照旧，可 diff/可版本化不减。
2. **docx 表格样式行复制**（AC-03 后半句）：纯占位符填充已覆盖「残留=0」主路径； <!-- WALL-CLAIM-OK: 设计稿内部的范围表述，非实现覆盖率结论；实现完成度以 verify.sh 门禁实测为准 -->
   表格行级复制需要真实 docx 模板样例，留给模板库阶段（OF-07）。
3. **UIA 表单自动填写**（F5/OF-06）：复用 `core/src/desktop_automation` Rust 面，
   本载体只定义字段映射 schema 侧的输入；未在 Python 层重复实现。
4. **workbench API/UI 接线**（api.py 路由、前端面板）：留给后续工单，避免与并行
   会话对同一文件的改动冲突；本次只落「数据→逻辑→测试」三层。

## 验证

统一门禁：`bash scripts/verify.sh --workbench`（收集 `marguerite_workbench/tests`，
含本批 `test_drama_episode.py` / `test_office_forms.py` / `test_princess_gauges.py`）。
3D 渲染本体用随仓 Blender headless 跑（`blender/princess/README.md`），不属于 Python 测试层。
