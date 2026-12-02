# 三域状态归属契约（webui/src/stores）

> PRD：`docs/prd/2026-10-27-workspace-session-architecture.md` §2.1。
> 本目录（Pinia store）只允许承载**全局域**与**工作区共享域**状态；
> **会话私有域**状态必须留在会话作用域的 composable / 组件里，绝不进全局 store。

## 1. 三域定义

| 域 | 语义 | 判据 | 载体 |
|---|---|---|---|
| **会话私有**（per-session） | 只属于一个会话键；切换会话即切换状态 | 换一个 session key 后语义失效 | 会话作用域 composable / 组件局部 ref；模块级缓存必须以会话键为键 |
| **工作区共享**（workspace-wide） | 跨会话聚合、但描述「这批会话」的事实 | 聚合自会话数据、随会话列表刷新 | store 或会话列表 composable 的衍生 computed |
| **全局**（global） | 与任何会话无关：连接、主题、布局、偏好 | 关掉所有会话仍然成立 | 本目录 store |

**规则：**

1. 新增任何 UI 状态前先回答归属；答案写进载体旁的注释（`三域归属：…`）。
2. 会话私有状态进全局 store 即缺陷：会造成跨会话状态泄漏（PRD §2.2 隔离验收清单）。
3. 模块级 Map / 变量若承载会话私有数据，必须以会话键为键、并在注释里声明
   「键隔离即域隔离」（先例：`useSessions.ts` 的 `SessionViewMemory`）。
4. 工作区共享的衍生视图（归档/回收站列表、脉络图模型等）只随上游列表刷新整体重建，
   不做第二份可变事实。
5. 后端字段缺失时，共享视图按「字段缺失即不显示」诚实降级（先例：`sessionLineage.ts`）。

## 2. 现有 store 的归属声明

| 文件 | 状态 | 域 | 说明 |
|---|---|---|---|
| `rpc.ts` | 连接状态、WS token 通道、事件总线 | 全局 | 无会话语义 |
| `app.ts` | 主题 / 侧栏宽度 / 布局偏好 | 全局 | 浏览器本地偏好 |
| `app.ts` | `pendingApprovals` / `approvalCount` / `approvalFocusRequest` | 工作区共享 | 跨会话聚合的网关级待裁决审批；条目带 sessionKey，用于待回应入口跳转 |
| `app.ts` | `sidecarOfflineApprovals` | 全局 | 侧车队列计数，不指向任何会话卡片 |
| `activeMode.ts` | 运行时模式 | 全局 | 与会话无关 |
| `candidateModels.ts` | 模型候选缓存 | 全局 | 与会话无关 |
| `sandboxSetup.ts` | 沙箱安装状态 | 全局 | 环境级 |
| `shellLayout.ts` | 壳布局（顶栏 / 抽屉 / 面板） | 全局 | UI 壳状态 |
| `shortcuts.ts` | 全局快捷键 | 全局 | UI 壳状态 |
| `workspaceMode.ts` | 工作区模式 | 工作区共享 | 描述当前工作区，非单个会话 |

## 3. 会话私有域的既有载体（不在此目录，列出供对照）

- `composables/useSessions.ts`：`SessionViewMemory`（滚动位置 + 未发送草稿，
  模块级 `Map<sessionKey, memory>`，键隔离即域隔离；配套契约测试
  `useSessions.viewMemory.test.ts`）。
- `composables/useSessions.ts`：`SESSION_LIST_MISSING_TOLERANCE` —— 列表行的
  连续缺失容差，语义为「连续缺失达到 2 次才移出行」；任何新缓存不得吞掉该语义。
- `views/SessionsView.vue`：归档 / 回收站两份列表与脉络图模型均为会话列表的
  工作区共享衍生视图，见文件内 `三域归属` 注释。

## 4. 守卫

- 本契约由注释与评审执行；新增 store 状态时，在本文件第 2 节补行并写归属注释。
- 与 AGENTS.md「前端只在 `webui/` 维护」一致：`gui/src` 不得重现本契约的实现。
