# 完全授权开关 — 决定记录

日期：2026-11-30（按 Noah 2026-11-29 接受的行为变更落地）
状态：**已实现并验证（staged，未推送，未上线，未在真实 Windows 上验证）**
分支：`muse-bridge`，基线头 `e6b8157d`
交付根目录：`~/workspace/marguerite-push-2026-11-30/sprint-2h/full-authorization/`
接线说明与补丁文本：`docs/design/full-authorization-wiring-2026-11-30.md`
（决定、行号、验证、闭环检查、遗留风险均在该文档；本文件只作索引）

## 决定

1. **默认关闭。** 存储缺失 / 非法值 / 存储不可用时一律回退关闭；
   12 种非法偏好值由测试锁定；没有任何代码路径默认全开。
2. **开启后跳过审批卡，直接执行。** CodingWorkspace 的 Run / Test
   与 OfficeStudio 的 .docx / .pptx 导出；关闭后下一次执行立即恢复
   审批。`.md` / `.html` 本来就没有审批卡，不受影响。
3. **跳过也要留痕。** 每次跳过的执行写入本地审计记录（时间、动作、
   所在面、上下文、开关开启时间、本机用户），只存元数据，最近 100 条。
4. **文案写清风险。** 唯一文案来源是 `useFullAuthorization.ts` 的
   `FULL_AUTHORIZATION_WARNING_*` 常量；开启后审批卡不再拦截、操作
   直接执行、风险自担、可随时关闭、后端裁决本身未被改动或绕过。
5. **后端不动。** `approval_decide`（`gui/src-tauri/src/lib.rs:732-733`，
   invoke_handler 注册 :7126）一字未动；本批 0 行 Rust 改动。

## 实现（全部在 `sprint-2h/full-authorization/` 下，按仓库真实路径组织）

| 文件 | 说明 |
|---|---|
| `webui/src/composables/useFullAuthorization.ts`（新增） | 偏好（键 `marguerite.approvals.full-authorization.v1`）+ 审计日志（键 `…audit.v1`）+ composable + 风险文案常量 |
| `webui/src/composables/useFullAuthorization.test.ts`（新增） | 29 个测试 |
| `webui/src/components/marguerite/FullAuthorizationToggle.vue`（新增） | 设置开关组件：原生复选框 + 说明 + 风险提示 + 审计条数（只读）；未挂载（设置页未落地，挂载点待定） |
| `webui/src/components/marguerite/FullAuthorizationToggle.test.ts`（新增） | 6 个测试 |
| `webui/src/components/marguerite/CodingWorkspace.vue`（改动副本，988 → 1008 行） | 相对桥头仅 6 处改动：决策点在 `requestAction` 开头先判断 |
| `webui/src/components/marguerite/CodingWorkspace.fullAuthorization.test.ts`（新增） | 7 个测试 |
| `webui/src/components/marguerite/OfficeStudio.vue`（改动副本，1026 → 1051 行） | 相对桥头仅 6 处改动：决策点在 `exportOfficePack` 开头先判断 |
| `webui/src/components/marguerite/OfficeStudio.fullAuthorization.test.ts`（新增） | 6 个测试 |
| `patches/*.patch`（2 份） | 两份 unified diff；对桥头干净应用，输出与 staged 副本逐字节一致 |
| `docs/design/full-authorization-wiring-2026-11-30.md` | 接线说明、基线行号、验证、闭环检查、遗留风险、补丁全文 |

## 验证（独立 harness `/tmp/fa-harness/`，真实通过数）

- 新增 4 套件：**48/48，两遍一致**（composable 29 + 开关组件 6 +
  CodingWorkspace 7 + OfficeStudio 6）。
- 含既有回归全套：**84/86，两遍一致**（toolchain 12/12、probe 8/8、
  OfficeStudio 既有 16/18——另 2 个是 `?raw` source-check 测试，在本
  harness 里因测试文件自身的 URL 桩失败；对未打补丁的桥头原文件重跑
  同样 2 失败，证明与本批无关；断言的源文件事实已用 grep 静态核对）。
- `vue-tsc --noEmit`：**exit 0，0 报错**。
- 补丁：`git apply --check` 通过，应用后逐字节一致。

## 验证中修掉的 1 个实现 bug

模板里 `v-if="fullAuth.enabled"`（嵌在普通对象里的 ref 不自动解包，
恒为真）导致提示行永远显示，首跑 4 个测试失败。已修为顶层
`fullAuthEnabled`，注释里写明陷阱。详见接线文档 §6.1。

## 遗留风险（诚实标注，不伪装）

1. **开关未挂载。** 设置页未落地，`FullAuthorizationToggle.vue`
   只交付、未挂载；真实界面上的“入口”一段目前是断的。
2. **未在真实 Windows 上验证。** 只有 happy-dom harness；仓库级
   `npm run typecheck` 与单测仍需在完整检出上跑。
3. **与 iOS 卡片 lane 的合并。** 两 lane 的 CodingWorkspace 改动副本
   改的是不同区域，但不要直接叠 staged 副本——应在完整检出上对桥头
   依次应用两份 patch 再跑全套单测。
4. **审计只在本地**（localStorage，清浏览器数据即丢；无服务端备份）；
   提示行在设置页改开关后最多滞后到下一次执行；`rememberedProjects`
   的跳过不写审计；开启无二次确认。详见接线文档 §7–§8。
