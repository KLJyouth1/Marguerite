/**
 * 兼容层：M0 的 store 路径。
 *
 * 规范实现已迁到 `src/stores/shellLayout.ts`（按仓库 Pinia 约定）。
 * 这里只做 re-export，避免 M0 期间已经引用本路径的组件/测试在同一里程碑里
 * 被迫一起改名；新代码请直接从 `@/stores/shellLayout` 导入。
 */
export * from '@/stores/shellLayout'
