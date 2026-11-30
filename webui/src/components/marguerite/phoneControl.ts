/**
 * phoneControl.ts — PhoneControlPanel 的纯逻辑。
 *
 * 单列模块的原因：`<script setup>` 内不能有值导出（McpCatalog.vue
 * 已踩过这个坑），分级文案这类纯函数放这里，组件与测试共用。
 */

/** App 端权限分级（设计稿 §7）：P0 仅 App 内；P1 系统权限通道；
 *  P2 受控跨应用操作（需用户在系统设置里手动开启）；P3 系统权限模型
 *  之外，Marguerite 明确不做。 */
export type PhonePermissionLevel = 'P0' | 'P1' | 'P2' | 'P3'

export type PhoneCapabilityStatus =
  | 'granted'
  | 'not-granted'
  | 'not-available'
  | 'not-wired'

export interface PhoneCapability {
  id: string
  name: string
  description: string
  /** 需要的系统权限，如“通知”“相册”“无障碍服务”。 */
  permission: string
  level: PhonePermissionLevel
  /** 只来自宿主实读的权限状态，面板不自报。 */
  status: PhoneCapabilityStatus
}

export function capabilityStatusLabel(status: PhoneCapabilityStatus): string {
  switch (status) {
    case 'granted':
      return '已授予'
    case 'not-granted':
      return '未授予'
    case 'not-available':
      return '设备不支持'
    case 'not-wired':
      return '未接线'
  }
}

export function phoneLevelLabel(level: PhonePermissionLevel): string {
  switch (level) {
    case 'P0':
      return 'P0 仅 App 内'
    case 'P1':
      return 'P1 系统权限通道'
    case 'P2':
      return 'P2 受控跨应用操作'
    case 'P3':
      return 'P3 系统权限模型之外'
  }
}
