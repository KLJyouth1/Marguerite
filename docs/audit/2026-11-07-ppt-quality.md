# PPT 评审级质量工程：路线、场景与实测验收

日期：2026-11-07  
范围：WPS COM 与直接 DrawingML 对比、OOXML 高质量生成、渲染后自动测量、三套完整场景产物。  
总证据：`artifacts/ppt-quality-20261107/summary.json`。

## 1. 技术路线实测

### 1.1 同一页、同一渲染链

两条路径均生成一页包含三个非整点 EMU 矩形与两行文本的 PPT，随后统一使用 **WPS COM PDF 导出 + PyMuPDF 1920×1080@144dpi** 栅格化。形状边界按像素测量，文本按墨线行投影测量，保存后的 DrawingML 再回读坐标和字号。

| 指标 | COM | 直接 DrawingML |
|---|---:|---:|
| 形状边界平均绝对误差 | 0.4167 px | 0.5000 px |
| 形状边界最大误差 | 1 px | 1 px |
| 两行墨线高度 | 61 / 35 px | 61 / 35 px |
| 行距 | 65 px | 65 px |
| 文本框坐标回读偏差 | `[-510, -10, -270, -492610] EMU` | `[0, 0, 0, 0] EMU` |

**不能声称 OOXML 的像素误差更小。** COM 的矩形平均值略低 0.083px，二者都处于渲染量化量级。

路线差异来自保存契约：COM 将文本框高度减少 **41.0508%（77.5764px@144dpi）**，改变换行属性，并未显式保留第二段 `sz=1800`；直接 DrawingML 逐项保持。由此确定：

- 主生成/编辑路径：**整数 EMU DrawingML / OOXML、原生 chart XML、原生 table、矢量 shape**。
- COM 仅用于 **PDF 导出、渲染与回检**。
- SVG 采用 OOXML SVG 扩展 + PNG 回退，但是否矢量渲染必须由目标应用实测，不能由文件结构推断。

证据：`artifacts/ppt-quality-20261107/route-benchmark/route-report.json`、`com.png`、`ooxml.png`。

## 2. 可测质量标准

- 1920×1080@144dpi；12 列栅格；0.5 英寸安全边距；1pt 微栅格与 10pt 垂直基线。
- 正文对比度 ≥ 4.5；大字号（≥24pt）≥ 3.0。
- 修正后文本溢出、元素出界、非预期重叠、遮挡、缺失文本、静默字体回退均为 0。
- 图片放大倍数 ≤ 1.25；超出时记录并更换高 DPI 资产。
- 原生 chart / table 比例 100%，不以位图代替。
- 内容形状渲染对齐均值 ≤ 1px、最大 ≤ 2px。背景和装饰的排除原因写入 `alignment_excluded_count` 与元素明细，不静默跳过。
- 自动修正最多三轮渲染补偿；未收敛则简化装饰，不无限迭代，也不放宽阈值。

实现模块：`pyengine/src/opensquilla/skills/bundled/office-automation/scripts/ppt_quality/`。

## 3. 六类场景设计系统

| 场景 | 叙事与版式规则 | 典型页型 |
|---|---|---|
| 学术答辩与竞赛申报 | 问题→方法→验证→创新；中高密度、结论式标题、基线增量、创新—证据映射 | 封面/目录/章节/数据/对比/结论/致谢 |
| 商业路演 | 痛点→方案→市场→牵引力→竞争→融资；低密度、大数字单证据、同维竞品矩阵 | 同上；短路演可省目录和章节页 |
| 政府与企业汇报 | 依据→目标→进展→风险→请示；严格网格、统计口径、责任人与待决策项 | 同上；致谢改为“请审议” |
| 教学课件 | 目标→概念→示例→练习→反馈；一页一知识点、正误例对照、出门测 | 同上；无数据内容不强制数据页 |
| 产品发布 | 愿景→揭晓→卖点→实机→证据→上市行动；极低密度、全屏主视觉、单指标 | 同上；目录、数据、致谢均可按内容省略 |
| 项目复盘 | 目标→结果→差距→根因→行动；事实与判断分区、时间轴、Keep/Stop/Start | 同上；致谢指向具体贡献和行动 |

六套规则由 `ppt_quality/scenes.py` 固化，不是同一模板换色。此次实际生成其中三套；未生成场景只声明规则，不声称已有成品。

## 4. 三套完整产物

### 4.1 学术答辩与竞赛申报：多模态工业质检小模型

- 7 页：封面、目录、研究章节、实验数据、部署对比、创新结论、Q&A。
- 深蓝研究风；原生延迟柱状图、部署决策表、真实 PNG 主视觉。
- 产物：`artifacts/ppt-quality-20261107/academic/after/academic.pptx`。
- 渲染：`academic/after/contact-sheet.png`；逐页图位于 `academic/after/render/slides/`。
- 报告：`academic/after/audit-report.json`，`passed=true`。

| 指标 | 修正前 | 修正后 |
|---|---:|---:|
| 文本溢出 | 57 / 最大 4.5432px | 0 |
| 对齐均值 / 最大 | 1.3970 / 39.3701px | 0.6912 / 2.0px |
| 最低对比度 | 1.3289 | 4.5918 |
| 图片最大放大 | 6.1417× | 0.82× |
| 元素出界 | 1 | 0 |
| 字体回退 / 静默回退 | 0 / 0 | 0 / 0 |
| 原生 chart / table | 1 / 1 | 1 / 1 |

### 4.2 产品发布：Marguerite Canvas 1.0

- 7 页：产品揭晓、体验篇章、能力章节、数据证据、新旧对比、上市行动、品牌收尾。
- 近黑背景、电蓝与荧光绿、非对称设备/界面插图、原生图表与表格。
- 产物：`artifacts/ppt-quality-20261107/product/after/product.pptx`。
- 渲染：`product/after/contact-sheet.png`。
- 报告：`product/after/audit-report.json`，`passed=true`。

| 指标 | 修正前 | 修正后 |
|---|---:|---:|
| 文本溢出 | 31 / 最大 201.8px | 0 |
| 对齐均值 / 最大 | 0.8713 / 4.0px | 0.5278 / 2.0px |
| 最低对比度 | 1.6131 | 3.6475（大字号阈值 3.0） |
| 图片最大放大 | 5.2× | 0.52× |
| 元素出界 | 1 | 0 |
| 字体回退 / 静默回退 | 0 / 0 | 0 / 0 |
| 原生 chart / table | 1 / 1 | 1 / 1 |

### 4.3 项目复盘：统一网关稳定性专项

- 7 页：目标、议程、恢复时间轴、目标/实际、行动对照、Keep/Stop/Start、验收收口。
- 暖灰底、青绿/琥珀/红色状态语义、原生目标/实际图表与行动表。
- 产物：`artifacts/ppt-quality-20261107/retro/after/retro.pptx`。
- 渲染：`retro/after/contact-sheet.png`。
- 报告：`retro/after/audit-report.json`，`passed=true`。

| 指标 | 修正前 | 修正后 |
|---|---:|---:|
| 文本溢出 | 1 / 最大 30.1436px | 0 |
| 缺失文本 | 1 | 0 |
| 最低对比度 | 1.0 | 4.3172（大字号阈值 3.0） |
| 图片最大放大 | 10.5556× | 0.8444× |
| 元素出界 | 1 | 0 |
| 字体回退 / 静默回退 | 0 / 0 | 0 / 0 |
| 原生 chart / table | 1 / 1 | 1 / 1 |
| 洞察卡片对齐 | 0 | 0 |

## 5. 审计与真实调用

`ppt_quality_create` 已加入 `office-automation` 的 schema、worker 和 `capabilities.input_schemas`。支持场景：

- `academic_competition`
- `product_launch`
- `project_retro`

真实 `office_cli` 调用 `project_retro` 已生成 `artifacts/ppt-quality-20261107/api/retro.pptx`，并返回七张页面图及 `retro_qa/audit-report.json`，`passed=true`。旧的 `ppt_create` 仅保留基础兼容，不再作为高质量主路径。

渲染审计使用：

1. PDF span 的实际文本、字体、字号、颜色与位置；
2. 渲染 PNG 的同色连通域测量内容形状边界；
3. PPTX ZIP 中的原生 chart XML、嵌入工作簿与 `a:tbl`；
4. manifest 中的设计目标、容器组、z-order 和不可变 `target_box` 进行补偿。

## 6. SVG 与保真边界

`svg-check/svg.pptx` 同时包含原生 SVG 扩展和 PNG 回退。WPS 12.1 实际导出的 PDF 中只有背景矢量路径和一张 488×488 位图，说明它选择了 **PNG 回退**，因此本轮不宣称 WPS 的 SVG 矢量保真。原生 shape 与原生 chart XML 才是本轮验证过的可编辑矢量路径。

其他边界：

- 仅验证 WPS `12.1.0.29690`；Microsoft Office、LibreOffice 未验证。
- 动画、复杂 OLE、母版级继承未覆盖。
- WPS 在 PDF 导出时也会栅格化部分原生 shape；这不改变 PPTX 内的原生对象。
- 对齐排除角色是显式设计元数据，所有排除均在 JSON 中计数并可逐元素复查。
- 文本容量由字体文件与实际字号预计算，再由 PDF span 复核；不使用目测估计。
- 全仓 `--clean --all` 已实际调用，但在第 8 项顶层检查“硬编码门禁”失败并停止：`hits=1343 baseline=1314 new=29`，另有 5 项基线失效；后续 clean/build/test 未执行。失败点位于本任务未修改的 `core/` 文件，本报告不构成全仓全绿声明。日志：`artifacts/2026-11-07-ppt-quality-verify-clean-all.log`。

## 7. 尚未覆盖的页型

- 学术：实验附录、误判样本、参考文献。
- 商业路演：完整路演 deck 尚未生成；当前只有设计规则。
- 政府/企业：完整汇报 deck 尚未生成；当前只有设计规则。
- 教学：完整课件 deck 尚未生成；当前只有设计规则。
- 产品发布：实机演示视频页、价格与套装页、购买入口页。
- 项目复盘：根因因果图、风险矩阵、行动跟踪表。
- SVG 在 WPS 中的原生矢量渲染、EMF、动画、复杂 OLE、母版级继承及跨 Office 套件差异。

## 8. 本轮复核证据

- Ruff 规则检查：exit 0，`All checks passed!`。
- Ruff 格式检查：exit 0，`38 files already formatted`。
- PPT 与 Office 定向 pytest：**85 passed in 12.61s**，exit 0。
- `scripts/assert-deliverables.sh`：20 个 PPT、PNG、JSON 与报告路径均存在且非空，exit 0。
- 独立交叉回读：三套各 7 页，共 21 张 1920×1080 逐页 PNG；每套 ZIP 内均有 1 个原生 chart XML 与 1 个原生 table；三套 before/after 摘要与 `summary.json` 一致。
- 真实 `office_cli` 复跑 `ppt_quality_create/project_retro`：`ok=true`，返回 7 张渲染图，`QA passed=true`；本次 PPT SHA256 为 `665407bffd9d7bc496a8d0dcd9310c316b7494f08ce63af09b282a9d728477f8`。
- 全仓 `--clean --all`：exit 1；7 项顶层 PASS 后，硬编码门禁以 29 个新命中和 5 项基线失效停止。该失败不由本任务的定向绿灯抵消，也不据此声称全仓完成。
