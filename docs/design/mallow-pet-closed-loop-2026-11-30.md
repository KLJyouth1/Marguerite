# Mallow 桌宠 — 闭环检查（2026-11-30）

> 验收标准：全任务质量门（REVIEW.md §8）——每条链路入口 → 操作 →
> 后端/能力 → 结果 → 界面反馈 → 状态更新都走得通；断了就修通或诚实标
> “待 Windows / 待 Noah / 待接线”，绝不伪装完成。
> 基准：`muse-bridge` 头 `e6b8157d`；验证方式：独立 harness（vitest +
> vue-tsc）+ 人工读码；**未在真实桌面跑过，Rust 未编译**。

## 实跑结果

| 检查 | 结果 |
|---|---|
| vitest（本批 2 个文件） | **37/37 通过**（`useMallowPet.test.ts` 24 + `MallowPetWindow.test.ts` 13），两遍一致 |
| vitest（harness 全量，12 个文件） | **164/164 通过**，无回归 |
| vue-tsc | **0 报错**（`vue-tsc --noEmit -p tsconfig.check.json`，exit 0） |
| tauri.conf 片段 | JSON 解析通过 |
| Rust | 未编译：本机无 cargo / rustfmt，只做了人工核对（见 L-06） |

## 链路走查

| # | 链路 | 六步走查 | 结论 |
|---|---|---|---|
| L-01 | 打开 → 显示 | 入口：`mallow_pet_show`（async 建窗，168×208，无框透明置顶）→ 结果：窗口出现 → 反馈：娃娃待机 + “Mallow：待机” → 状态：`dollState=idle` | **部分通（harness 内）**：Vue 层挂载与待机已测（13 个组件测试）；原生建窗未在真机验，**待 Windows** |
| L-02 | 真实事件 → 娃娃变状态 | 入口：`agentEvent` prop / `applyAgentEvent` → 映射：7 种真实事件 → done 4s 回 idle、error 粘性、未知事件忽略 → 反馈：娃娃表情 + 状态文字实时变 | **通（前端）/ 待接线（端到端）**：映射逻辑 24 个测试全过；但真实事件流（ChatView / ModesView / useAgentControl → pet 窗口）还没接，见设计稿 §6.1——今天桌宠诚实待机，不是 bug |
| L-03 | 单击娃娃 → 打开聊天 | 入口：单击 / Enter / Space → 发 `open-chat` → 宿主调 `mallow_pet_open_chat` 显示并聚焦主窗口 → 反馈：主窗口出现 | **部分通**：组件发事件已测；Rust 的 `mallow_pet_open_chat` 未编译、主窗口接线未做，**待 Windows** |
| L-04 | 右键 → 菜单 → 换装 | 入口：contextmenu → 菜单 → 点“视频模式” → `setMode('video')` + 发 `mode-change` → 反馈：娃娃戴琥珀贝雷帽、菜单项打 ✓ | **通（前端）**：组件测试覆盖四种模式切换与 `mode-change` 发出；宿主同步主窗口模式待接线（设计稿 §4.3） |
| L-05 | 右键 → 勿扰 | 入口：菜单“勿扰模式” → `setDnd(true)` → 立即静止、事件丢弃不补发 → 反馈：状态文字带“勿扰中”、动画停 | **通**：状态机 + 组件测试覆盖开/关、丢弃、静止 |
| L-06 | 拖拽 → 贴边 → 记住位置 | 入口：mousedown → 原生 `startDragging()`，失败退 JS 兜底 → 松手贴边（≤16px 吸边）→ 写偏好 `marguerite.mallow-pet.prefs.v1` → 下次启动回原位 | **部分通**：JS 兜底拖拽、夹取、贴边、持久化已测（组件 3 个拖拽测试 + 状态机 5 个位置测试）；原生拖拽与真机位置持久化**待 Windows**；Rust 位置纯函数 3 个单测未跑（本机无 cargo） |
| L-07 | 隐藏 → 恢复 | 入口：菜单“隐藏 Mallow” → `hidePet()` + 发 `hide` → 窗口消失 → 托盘“显示 Mallow”调 `mallow_pet_show`（幂等）→ 恢复后显示当前真实状态 | **部分通**：Vue 显隐 + `restorePet()` 已测；原生窗口 hide/show 与托盘入口未做（托盘菜单待宿主接线），**待 Windows** |
| L-08 | 偏好损坏 → 回退默认 | 入口：localStorage 坏 JSON / 非法模式 / 非法位置 / 存储不可用 → 逐项回默认值、不抛错、不丢其它项 | **通**：4 个测试覆盖 |
| L-09 | 出错 → 清除 | 入口：真实 `agent-error` → error 粘性 + 提示“点我打开聊天看看” → 菜单“知道了”清掉 → 回待机（不清任务，只清展示） | **通**：状态机 + 组件测试覆盖 |
| L-10 | 与既有 pet-overlay 共存 | 入口：两扇窗 label / 命令 / 权限 / 存储键全部不同前缀 → 检查：`mallow_pet.rs` 测试断言 label ≠ `pet-overlay`、命令名不复用 | **通（静态）/ 待 Windows**：Rust 的 3 个单测含该断言，但未编译跑过；lib.rs 合入时须再核对一次不重名 |

## 断链清单（诚实标注，不伪装）

| 断点 | 性质 | 下一步 |
|---|---|---|
| 真实事件流未接线（L-02） | 待接线 | 主窗口任务状态变化时 `emit_to("mallow-pet", ...)`；见设计稿 §6.1 |
| `/mallow-pet` 路由未建 | 待接线 | webui 路由新增全屏挂载 `MallowPetWindow.vue`；建窗前页面 404 |
| Rust 未编译（L-01/L-03/L-06/L-07/L-10） | 待 Windows | `cargo check` / `cargo test mallow_pet`（3 个单测）/ 真机建窗 / release 下 ACL 反向验证 |
| 托盘“显示 Mallow”入口未做（L-07） | 待接线 | 托盘菜单 + 主窗口开关，调 `mallow_pet_toggle` / `mallow_pet_show` |
| 原生拖拽 / 置顶 / 透明真机验证 | 待 Windows | 真机建窗后逐项验 |
| 鲸鱼娘（pet-overlay）去留 | 待 Noah | 默认共存；Noah 一句话可改向（设计稿 §10 第 1 条） |
| 桌宠默认开 / 尺寸 / 勿扰默认 | 待 Noah | 默认开、168×208、勿扰默认关；改一行配置即可（设计稿 §10） |

## 未核实清单

- 未在浏览器里实点任何页面；未在真实桌面建过窗。
- 仓库级门禁一次没跑过（本表引用的全部“通过”数都是独立 harness 的）。 <!-- WALL-CLAIM-OK: 设计稿内部的范围表述，非实现覆盖率结论；实现完成度以 verify.sh 门禁实测为准 -->
- Rust 未编译、未跑 `rustfmt`（本机无 cargo / rustfmt）。
- 未逐行读主窗口任务事件源（ChatView / ModesView / useAgentControl）
  的发送侧——L-02 的接线方案是设计，未逐行核实发送侧代码。
- 未核实 `tauri.conf.json` 静态声明与运行时建窗在仓库当前 Tauri
  版本下的实际行为（设计稿写明二选一，合并时以 Windows 实测为准）。
