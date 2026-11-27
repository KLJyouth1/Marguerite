// 权限档位：把「运行模式 × 协作模式」推导成一档，派任务时一眼看清这次给了多大权限。
//
// 不另立体系——三档全部由既有状态决定，切换档位也只是同时改动既有的一两个开关：
// - readonly：协作模式为 plan。核心侧 Plan 档只读探索，修改类操作一律拒绝。
// - workspace：运行模式为 safe（沙箱内可写），且不在 plan。
// - full：运行模式为 full（完全访问），且不在 plan。
// 审批旁路叠加在档位之上，不改变档位高低，但打开它同样按提权处理。
import type { CollaborationMode } from '@/types/plans'
import type { SandboxRunMode } from '@/types/sandbox'

export type PermissionTier = 'readonly' | 'workspace' | 'full'

export const PERMISSION_TIER_RANK: Readonly<Record<PermissionTier, number>> = {
  readonly: 0,
  workspace: 1,
  full: 2,
}

export function permissionTier(
  runMode: SandboxRunMode,
  collaborationMode: CollaborationMode,
): PermissionTier {
  if (collaborationMode === 'plan') return 'readonly'
  return runMode === 'safe' ? 'workspace' : 'full'
}

export function isPermissionElevation(from: PermissionTier, to: PermissionTier): boolean {
  return PERMISSION_TIER_RANK[to] > PERMISSION_TIER_RANK[from]
}

export interface TierChanges {
  runMode?: SandboxRunMode
  collaborationMode?: CollaborationMode
}

/** 切到目标档位需要改动的开关；已经满足的不重复发出。 */
export function changesForTier(
  runMode: SandboxRunMode,
  collaborationMode: CollaborationMode,
  target: PermissionTier,
): TierChanges {
  const changes: TierChanges = {}
  if (target === 'readonly') {
    if (collaborationMode !== 'plan') changes.collaborationMode = 'plan'
    return changes
  }
  if (collaborationMode === 'plan') changes.collaborationMode = 'default'
  const wanted: SandboxRunMode = target === 'workspace' ? 'safe' : 'full'
  if (runMode !== wanted) changes.runMode = wanted
  return changes
}

export interface PermissionState {
  runMode: SandboxRunMode
  collaborationMode: CollaborationMode
  approvalBypass: boolean
}

/** 一次改动是否算提权：档位升高，或在同一档位上关闭人工确认。 */
export function isElevatingChange(before: PermissionState, after: PermissionState): boolean {
  return isPermissionElevation(
    permissionTier(before.runMode, before.collaborationMode),
    permissionTier(after.runMode, after.collaborationMode),
  ) || (!before.approvalBypass && after.approvalBypass)
}
