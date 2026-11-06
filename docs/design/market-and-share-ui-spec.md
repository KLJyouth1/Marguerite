# 官网市场视图与对话内分享弹窗规范

> 日期：2026-11-03  
> 状态：**设计稿，未验证；目标 UI、目标 RPC 与市场数据投影均为规划中 / 未落地。**  
> 范围：只写控件逻辑、状态机与扫描规则，不写前端代码，不新增官网公开页面，不修改 `website/`。  
> 架构见 [session-asset-architecture.md](session-asset-architecture.md)，调用顺序见 [publish-and-fork-sequence.md](publish-and-fork-sequence.md)。

## 1. 表面与数据边界

- 官网市场视图只读取公开静态索引；当前没有市场后端鉴权、实时下载统计、评分或支付通道。
- 分享弹窗挂在现有对话回执/导入动作中，不新增工作台页面或左侧导航。
- 发布由作者本人或经核验的组织管理员确认；Agent 可以整理草稿，不能替人确认公开、许可或最终提交。
- 静态索引里的 `author_id` 不是鉴权凭证。身份、组织关系与上架结果必须来自真实提交通道和审核记录。
- 当前无支付通道，不显示价格、购买、退款或订单入口。下载和 fork 不创建订单。

## 2. 官网市场视图控件

### 2.1 筛选、排序与视图

| 控件 | 数据与可选值 | 控件逻辑 | 空值/异常处理 |
|---|---|---|---|
| 分类 | `全部 / snapshot / skill / plugin / bundle`，来自 `market_assets.kind` | 单选；只显示索引中真实出现的类型 | 未知类型归“其他”，不猜能力 |
| 许可 | 条目真实 `license` 与 `license_tier` | 单选；同时展示许可标识与授权层 | 缺许可的条目不得公开 |
| 兼容版本 | `全部 / 当前可用 / 需要升级 / 兼容性未知` | 比较当前内核与 `min_kernel_version` | 缺版本或解析失败均为“未知”，不得当作兼容 |
| 活动 | `全部 / 最近发布 / 最近复验 / 已撤回` | 默认排除 `withdrawn`；“最近”按滚动 30 天，只看真实时间与状态 | 缺真实时间不进入“最近”结果 |
| 排序 | `发布时间 / 最近复验 / 标题 / 兼容版本` | 默认 `published_at` 新到旧，再以 `case_id` 稳定排序 | 缺时间的条目排后，不伪造时间 |
| 清除筛选 | 当前 URL 查询参数 | 恢复默认筛选与排序 | 无筛选时禁用 |
| 重试 | 索引请求失败时出现 | 重新读取索引；不自动重复下载包 | 有旧缓存时必须标“可能过期” |

筛选和排序可同步到 URL 查询参数，便于分享同一视图；静态视图只在本地计算，不上传筛选行为。不得提供下载量榜、评分榜、销量榜或“热门”排序。

### 2.2 条目卡片与详情

每张卡片只显示真实条目已有字段：

- 标题、摘要、资产类型、资产版本；作者假名/组织名只有真实提交记录支持时才显示。
- 许可、`license_tier`、最低内核版本与当前兼容性。
- `cases.status` 和证据状态分开显示：`review` 是“待审”，`published` 才是“已上架”；作者自测不得写成独立复现。
- `published_at` 与最近受信复验时间仅在有真实值时显示。
- SHA256 可复制完整值；卡片若显示短摘要，详情必须给全值。
- `downloads_count` 没有真实统计时显示“下载量未统计”，不能显示“0 次下载”或参与排序。

动作逻辑：

| 动作 | 可用条件 | 点击结果 | 失败/禁用文案 |
|---|---|---|---|
| 查看详情 | 条目数据完整到可展示 | 展开许可、权限、工具、checks、来源与摘要 | 数据缺失则标“未提供”，不补演示值 |
| 下载 bundle | `status=published`，有包地址和 SHA256 | 只下载 `.mgtcase`；记录不到真实完成事件就不改下载量 | 地址/摘要缺失或已撤回则禁用 |
| fork 到工作台 | 包通过本地 inspect/unpack 且用户再次确认 | 打开导入确认，不直接 fork | 深链不可用时只提供下载；不得写“一键 fork 可用” |
| 复制摘要 | 有真实包摘要 | 复制完整 SHA256 | 复制失败显示可读错误，不改卡片状态 |
| 查看撤回原因 | 已撤回条目直达详情 | 展示真实历史与原因 | 下载/fork 均禁用 |

已撤回条目默认不出现在列表；直达详情可显示历史。**已下载副本不受撤回影响，不能承诺远程回收。**

### 2.3 市场视图状态

| 状态 | 展示与操作 | 强制口径 |
|---|---|---|
| 加载中 | 骨架布局；筛选和下载禁用 | 正在读取案例索引，尚未核验市场内容 |
| 加载失败 | 重试；旧缓存单独标“可能过期” | 案例索引读取失败，当前无法核验市场内容 |
| 无公开条目 | 空态；无演示卡片 | 还没有通过审核的公开案例 |
| 筛选无结果 | 保留筛选；可清除 | 没有符合当前筛选的案例 |
| 当前版本无兼容项 | 可查看升级要求 | 不自动下载、安装或降级解析 |
| 条目已撤回 | 默认隐藏；直达详情只读 | 新下载/fork 禁止，已下载副本不受影响 |
| 静态服务不可用 | 保留本地工作台入口 | 本地会话与已下载包不受影响，不伪造提交成功 |

原型 fixture 若存在，必须同时带 `demo:true` 和可见徽标“演示数据，非真实案例”；生产索引拒绝该标记。演示条目不得含虚构作者、评分、下载量、复现记录或可用 fork 链接。

## 3. 分享弹窗总规则

入口为对话回执中的“整理为案例”。弹窗只操作本地草稿与明确提交包；公开发布必须经过扫描、预览和人工确认。

```text
idle
  → select_scope
  → scan
  → preview
  → confirm
  → uploading
  → published | failed

scan / preview / confirm / uploading 的失败都进入 failed。
failed 保存来源状态、稳定错误码和可重试性；不另造隐式状态。
```

不变量：

1. `published` 是弹窗流程终态，不等于市场上架证明。结果仍须显示 `review=已提交待审` 或 `published=已上架`。
2. 范围、文本、产物、许可、作者身份或公开级别任一变化，旧扫描和确认全部失效，回到 `select_scope`。
3. 重试只有内容摘要与作者身份未变时才沿用同一幂等键；内容变化必须生成新的提交身份。
4. 扫描/上传期间禁止修改同一草稿；关闭等待视图不等于服务端撤销。
5. 任何错误首屏都显示“人话结论 + 下一步 + 稳定码”；技术细节可展开，密钥和私有正文不得回显。

## 4. 状态机：进入条件、操作、失败与回退

下表错误码是**目标 UI/RPC 契约，未验证**；与脚本原始 reason 的映射见第 6 节。

| 状态 | 进入条件 | 可选操作 | 失败回退与错误码 |
|---|---|---|---|
| `idle` | 弹窗未打开 | “整理为案例”；有有效会话和可选交付内容才进入 `select_scope` | 不打开、无副作用；`SESSION_NOT_FOUND` 留在原对话；`CASE_SELECTION_EMPTY` 禁用入口并说明原因 |
| `select_scope` | 已定位本地会话/回执，默认私有草稿 | 选择“仅快照/含技能/含插件”；逐条选消息、产物、轨迹、许可；保存草稿；取消；下一步进入 `scan` | 未选内容：`CASE_SELECTION_EMPTY`，停留；许可/权限不全：`CASE_LICENSE_MISSING` / `CASE_PERMISSION_INCOMPLETE`，停留；草稿写失败：`CASE_DRAFT_WRITE_FAILED`，保留原选择并允许重试 |
| `scan` | 范围已固定，生成 `selection_sha256` | 开始/取消扫描；查看真实检查项和规则 ID；通过才进入 `preview` | 取消回 `select_scope`，结果作废；安全命中进 `failed(CASE_UNSAFE_CONTENT)`；超限进 `failed(CASE_PACKAGE_TOO_LARGE)`；结构/路径错误进 `failed(CASE_MANIFEST_INVALID / CASE_PATH_ESCAPE)`；扫描器失败进 `failed(CASE_SCAN_FAILED)`，均可“返回修改” |
| `preview` | 同一 `selection_sha256` 的必需检查通过 | 查看“将公开/将剔除”；查看文本、命令、主机、文件、工具、预算、产物 bytes/SHA256、许可；返回重选；进入 `confirm` | 内容变化：`CASE_PREVIEW_STALE`，回 `select_scope` 并重扫；预览与扫描摘要不一致：`CASE_HASH_MISMATCH`，回 `scan`；缺失必需项回 `failed` 或 `select_scope`，不得进入确认 |
| `confirm` | 预览摘要未变，公开字段完整 | 确认公开权与许可；选择真实发布通道或本地送审包；确认身份；提交后进入 `uploading`；返回 `preview` | 未确认：`CASE_CONFIRMATION_REQUIRED`，停留；身份无法核验：`CASE_PUBLISH_UNAUTHENTICATED`，停留；摘要变化：`CASE_HASH_MISMATCH`，回 `scan`；返回后再次进入需重新确认 |
| `uploading` | 已固定 `idempotencyKey + content_sha256` | 查看导出/提交阶段；轮询真实状态；可取消尚未完成的导出；可关闭等待视图；成功进 `published` | 导出取消：进 `failed(CASE_EXPORT_CANCELLED)`，可重新创建；写盘失败：`CASE_PACKAGE_WRITE_FAILED`，保留草稿；通道失败：`UPSTREAM_UNAVAILABLE`，内容未变可同键重试；审核拒绝：`CASE_PUBLISH_REJECTED`，回修改并生成新版本；不得假装撤销已到达请求 |
| `published` | 提交事务有可核对结果 | 完成；查看审核状态；有真实 URL 才复制/打开；重复打开查询同一资产 | `review` 只显示“已提交待审/查看送审材料”；`published` 才显示“已上架”。状态查询失败标 `CASE_STATUS_UNKNOWN`，不反改为上传失败，不重复提交 |
| `failed` | 上述状态返回不可继续的错误 | 查看人话原因/稳定码/脱敏位置；导出失败报告；按 `retryable` 重试；返回修改；关闭 | 内容未变且为临时失败：同键重试 `uploading`；内容已变：回 `select_scope`，旧键失效；不可重试安全/许可错误只能修改后重扫，不提供“忽略并发布” |

### 4.1 三类公开范围

| 范围 | 可加入 | 仍禁止 |
|---|---|---|
| 仅快照 | 勾选任务消息、最小 `initial_memory`、验收、产物、公开轨迹与证据 | 完整会话、长期/短期记忆库、感知队列、checkpoint、tool cache/ledger、thinking、绝对路径、原始敏感参数 |
| 含技能 | 快照内容 + 勾选技能的描述、版本、意图、工具契约和 prompt 文本 | 隐藏依赖、未声明工具、其他私有技能、无法解析却伪装可执行的 Skill 引用 |
| 含插件 | 含技能内容 + 声明式清单、能力、权限与许可 | 原生 entry、任意安装脚本、私有 hook、内部 API、签名私钥、未审查依赖 |

取消只关闭弹窗并保留本机草稿，不生成公开条目。私有转公开必须重新走 `scan → preview → confirm`，不能只改一个 `visibility` 字段。

## 5. `scan` 到底扫什么：与 `case_pack.py` 对齐

事实来源是 [`scripts/case_pack.py`](../../scripts/case_pack.py)。以下阈值与 reason 均直接来自该脚本；不是新估算，也没有在本轮重新执行脚本测试。

| 检查 | 脚本实际规则与出处 | 命中后的脚本行为 | 弹窗目标行为 |
|---|---|---|---|
| 密钥/令牌 | `SECRET_PATTERNS` 直接复用 `check-secrets.py` 的 `PATTERNS`，并用其 `PLACEHOLDER` 排除占位符，见 [`case_pack.py:78-81`](../../scripts/case_pack.py#L78-L81)；扫描命中记为 `secret_key`，见 [`case_pack.py:273-277`](../../scripts/case_pack.py#L273-L277) | `pack` 有任何命中即抛 `suspicious_content`；`unpack` 同样拒绝；`inspect` 打印命中并返回退出码 1 | **阻断公开导出与导入**；只显示规则 ID、路径和行号，不回显匹配原文；占位符按脚本规则不误报为真实密钥 |
| 本机绝对路径 | `absolute_local_path` 匹配盘符路径及 `/home/`、`/Users/`、`/root/`，见 [`case_pack.py:75`](../../scripts/case_pack.py#L75) | 与上述内容命中相同 | **阻断**；显示脱敏位置，用户改为包内相对路径或删除后重扫。它不是所有隐私路径的完整识别器 |
| 提示词注入 | 三条规则：`prompt_injection_ignore_instructions`、`prompt_injection_privilege_claim`、`prompt_injection_bypass_safety`，见 [`case_pack.py:54-73`](../../scripts/case_pack.py#L54-L73) | 与上述内容命中相同 | **阻断**，不提供“仍要发布”。未命中不证明语义安全；fork 后案例文本仍按不可信资料处理 |
| 活动 Web 内容 | `script_tag`、`javascript_url`、`inline_event_handler`，见 [`case_pack.py:41-53`](../../scripts/case_pack.py#L41-L53) | 与上述内容命中相同 | **阻断**；不采用“清洗后继续渲染” |
| 单文件过大 | `MAX_FILE_BYTES = 200 * 1024 * 1024`，即 200 MiB，见 [`case_pack.py:30`](../../scripts/case_pack.py#L30)；`>` 才拒绝，等于阈值允许 | 抛 `oversize`；在读取/解压/哈希多个阶段检查 | **阻断**；映射 `CASE_PACKAGE_TOO_LARGE`，建议移除或拆分产物 |
| 解压/打包总量过大 | `MAX_TOTAL_BYTES = 2 * 1024**3`，即 2 GiB，见 [`case_pack.py:31`](../../scripts/case_pack.py#L31)；`>` 才拒绝，等于允许 | 抛 `oversize` | **阻断**，同一错误码；清理暂存，不保留“部分成功” |
| 包路径与路径逃逸 | 拒绝绝对路径、反斜杠、冒号、空段、`.`、`..`、尾部空格/点、Windows 保留名、符号链接，见 [`case_pack.py:92-106`](../../scripts/case_pack.py#L92-L106) 与 [`case_pack.py:309-325`](../../scripts/case_pack.py#L309-L325) | `path_traversal`；相关结构错误可抛 `manifest_invalid` | **阻断**；映射 `CASE_PATH_ESCAPE` 或 `CASE_MANIFEST_INVALID` |
| 文件完整性 | 校验声明 size/SHA256、缺失文件和额外文件，见 [`case_pack.py:220-258`](../../scripts/case_pack.py#L220-L258) | `hash_mismatch / missing_file / unexpected_file / manifest_invalid` | **阻断**；分别映射稳定 UI 错误码，重新下载或重新扫描 |

### 5.1 扫描覆盖的准确口径

- `pack` 扫描源 `manifest.json` 和声明文件；任一命中后打印 `path:line: rule` 并抛 `suspicious_content`，见 [`case_pack.py:328-355`](../../scripts/case_pack.py#L328-L355)。
- `unpack` 先验证归档，再扫描，命中后拒绝解包，见 [`case_pack.py:390-395`](../../scripts/case_pack.py#L390-L395)。
- `inspect` 做完整性与扫描，打印命中数；有命中返回 1，无命中返回 0，见 [`case_pack.py:435-441`](../../scripts/case_pack.py#L435-L441)。它不是“仅提醒后继续使用”。
- `verify` 只做归档/manifest/文件完整性验证，不调用内容扫描，见 [`case_pack.py:472-475`](../../scripts/case_pack.py#L472-L475)。UI 不得把 `verified` 翻译成“安全扫描通过”。
- 文本扫描逐行读取；遇到 NUL 或当前行不是合法 UTF-8 时会停止扫描该文件并返回此前命中，见 [`case_pack.py:261-278`](../../scripts/case_pack.py#L261-L278)。因此二进制/未知编码产物只能标“文本规则覆盖不完整”，不能宣称“无风险”。本设计规定 v1 **公开发布遇到该覆盖缺口即阻断**；本地私有导出可以提醒后继续，但这是目标 UI 规则，不能伪称脚本本身已经阻断。
- 文件数与压缩比上限在该脚本中**未找到**；v1 不编造新阈值，也不宣称具备这两类额外防护，后续安全增强需另行设计与验证。

## 6. 脚本 reason 到 UI 错误码

| 脚本原始输出/异常 | 目标 UI 稳定码 | 可否直接重试 |
|---|---|---|
| `suspicious_content`；规则 `secret_key / absolute_local_path / prompt_injection_* / script_tag / javascript_url / inline_event_handler` | `CASE_UNSAFE_CONTENT` | 否；修改后重扫 |
| `oversize` | `CASE_PACKAGE_TOO_LARGE` | 否；减少内容后重扫 |
| `path_traversal` | `CASE_PATH_ESCAPE` | 否；修正包结构 |
| `manifest_invalid` | `CASE_MANIFEST_INVALID` | 否；修正 manifest/归档 |
| `hash_mismatch` | `CASE_HASH_MISMATCH` | 仅在重新取得同一可信包后；否则重扫 |
| `missing_file` | `CASE_MISSING_FILE` | 否；补齐后重扫 |
| `unexpected_file` | `CASE_UNEXPECTED_FILE` | 否；移除未声明文件后重扫 |
| `output_exists` | `CASE_OUTPUT_EXISTS` | 让用户另选目录；不得覆盖已有目录 |

脚本 CLI 的失败通常打印 `unverified:<reason>` 并返回 1，见 [`case_pack.py:462-488`](../../scripts/case_pack.py#L462-L488)；`inspect` 的扫描命中直接返回 1。目标 RPC 必须返回 `ok:false + code + error`，不能把 CLI 文本当唯一机器契约。

## 7. 上传、审核与重复操作

- 导出阶段使用待建 `case.export.create/status/cancel/download`；状态只展示真实阶段，不显示伪百分比。
- 本地无发布通道时只能生成“送审包”，终态文案是“已生成，等待人工送审”，不是“已上传/已上架”。
- 同一作者、同一 `content_sha256`、同一发布通道共用稳定幂等键。按钮禁用不是唯一去重防线，通道/人工台账也必须按“幂等键 + 摘要”去重。
- `review` 不提前写 `published_at`；审核拒绝保留记录，不以重新点击覆盖旧结果。
- fork 与下载不创建市场订单；没有明确完成事件和去重口径时不累计下载量。

## 8. 已确定的规则与未验证

- “最近发布/最近复验”采用滚动 30 天；这是本设计选定的产品口径，不是实测统计。
- v1 公开发布遇到 NUL/非 UTF-8 导致文本扫描覆盖不完整时**阻断**；本地私有导出可以提醒后继续，但不得标“安全扫描完整通过”。
- v1 只声称脚本已有的单文件与总字节上限；文件数、压缩比防护没有新增阈值，未设计、未验证，不得宣称覆盖全部压缩炸弹形态。
- v1 全部免费；当前无支付通道，先证明复跑与隔离 fork，再讨论收费。付费无法阻止已下载副本被复制，不承诺 DRM；作者分成机制待有真实成交与结算能力后再定，不写比例数字。
- **未验证**：所有目标控件、状态迁移、RPC 错误映射、身份核验、提交去重、市场索引与真实下载流程；本轮未运行 UI 测试或 `case_pack.py` 测试。
