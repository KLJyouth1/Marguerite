import type { RouteRecordRaw } from 'vue-router'

// Desktop-only routes.
// V2.1-P2：pet-overlay 悬浮窗独立视图（Tauri 壳加载）：透明背景 + 独立 3D 画布，
// 不挂侧栏/顶栏，无导航分组元数据（保持不可见于侧边导航，符合 WebUI 导航契约）。
const PetOverlayView = () => import('@/views/PetOverlayView.vue')
// P0-4：任务悬浮球（Tauri 120×120 透明窗口）：同样不挂外壳、不进侧栏。
const TaskOverlayView = () => import('@/views/TaskOverlayView.vue')
// WP-C：任务悬浮球沿用既有 `task-overlay` 视图/窗口（不新建 label），
// 新增的只有居中对话浮窗 `conversation-float`。两者都是**无壳**窗口：
// `meta.viewKey` 会被 App.vue 写进 `<html data-surface>`，由 base.css 统一隐藏
// 侧栏/顶栏/状态栏，因此这里绝不能设置 meta.group。
const ConversationFloatView = () => import('@/views/ConversationFloatView.vue')

export const desktopRoutes: RouteRecordRaw[] = [
  {
    path: '/pet-overlay',
    name: 'pet-overlay',
    component: PetOverlayView,
    meta: {
      title: 'Marguerite Pet',
      platforms: ['web', 'desktop'],
      viewKey: 'pet-overlay',
      routeTransition: 'none',
      // 不设置 meta.group：R5 WebUI 导航分组契约保证不出现于侧栏
    },
  },
  {
    path: '/task-overlay',
    name: 'task-overlay',
    component: TaskOverlayView,
    meta: {
      title: 'Marguerite Tasks',
      platforms: ['web', 'desktop'],
      viewKey: 'task-overlay',
      routeTransition: 'none',
      // 不设置 meta.group：保持不可见于侧栏（与 pet-overlay 同契约）
    },
  },
  {
    path: '/conversation-float',
    name: 'conversation-float',
    component: ConversationFloatView,
    meta: {
      title: 'Marguerite Conversation',
      platforms: ['web', 'desktop'],
      viewKey: 'conversation-float',
      routeTransition: 'none',
      // surface = 'conversation-float'：居中浮窗，`?session=<key>` 决定进哪个会话
    },
  },
]
