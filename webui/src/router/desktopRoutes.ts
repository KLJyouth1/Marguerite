import type { RouteRecordRaw } from 'vue-router'

// Desktop-only routes.
// Mallow 桌宠悬浮窗（Tauri 壳加载，168×208）：透明背景 + Mallow 娃娃，
// 不挂侧栏/顶栏，无导航分组元数据（保持不可见于侧边导航，符合 WebUI 导航契约）。
const MallowPetView = () => import('@/views/MallowPetView.vue')
// P0-4：任务悬浮球（Tauri 120×120 透明窗口）：同样不挂外壳、不进侧栏。
const TaskOverlayView = () => import('@/views/TaskOverlayView.vue')
// WP-C：任务悬浮球沿用既有 `task-overlay` 视图/窗口（不新建 label），
// 新增的只有居中对话浮窗 `conversation-float`。两者都是**无壳**窗口：
// `meta.viewKey` 会被 App.vue 写进 `<html data-surface>`，由 base.css 统一隐藏
// 侧栏/顶栏/状态栏，因此这里绝不能设置 meta.group。
const ConversationFloatView = () => import('@/views/ConversationFloatView.vue')

export const desktopRoutes: RouteRecordRaw[] = [
  {
    path: '/mallow-pet',
    name: 'mallow-pet',
    component: MallowPetView,
    meta: {
      title: 'Mallow',
      platforms: ['web', 'desktop'],
      viewKey: 'mallow-pet',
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
      // 不设置 meta.group：保持不可见于侧栏（与 mallow-pet 同契约）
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
