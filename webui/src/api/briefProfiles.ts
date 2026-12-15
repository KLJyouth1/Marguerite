// 简报模板（`briefProfile.*`）的类型化 RPC 入口。
//
// 后端：`core/src/gateway/brief_rpc.rs::profile_list / profile_save / profile_remove`
// （域层 `core/src/brief/mod.rs`）。三件事必须如实转发、不得在本地伪造：
//   · list 的每一项都带 `builtin` / `overridden`；读不出来的用户档带 `error`
//     且 `sections` 为空 —— 它必须照样出现在列表里，否则用户以为没保存成功；
//   · save 是**全量校验**（id 合法、sections 非空、每段内容非空、模板变量白名单），
//     不合法由后端拒绝，这里不做本地"纠正"；
//   · remove 对内置档一律诚实回 `brief_profile_builtin`，前端不得预判成功。

import { useRpcStore } from '@/stores/rpc';
import type { RpcCallOptions } from '@/lib/rpc';

export interface BriefProfileSection {
  id: string;
  content: string;
}

export interface BriefProfileItem {
  id: string;
  name: string;
  /** 内置档：`briefProfile.remove` 会被后端拒绝。 */
  builtin: boolean;
  /** 内置同名档下已有用户覆盖文件。 */
  overridden: boolean;
  sections: BriefProfileSection[];
  /** 仅当该用户档读不出来时出现（坏 YAML），此时 sections 为空。 */
  error?: string;
}

export interface BriefProfileListResult {
  ok: boolean;
  profiles: BriefProfileItem[];
}

export interface BriefProfileDraft {
  id: string;
  name: string;
  sections: BriefProfileSection[];
}

export interface BriefProfileSaveResult {
  ok: boolean;
  id: string;
}

export interface BriefProfileRemoveResult {
  ok: boolean;
}

/**
 * 模板里允许引用的变量集，逐字对齐后端 `core/src/brief/mod.rs` 的
 * `BRIEF_TEMPLATE_VARS`。仅用于界面提示：真正的校验在后端 save 里做，
 * 出现未知变量时由后端回 `brief_profile_invalid`。
 */
export const BRIEF_TEMPLATE_VARS = [
  'cwd',
  'project',
  'project_name',
  'recent_messages',
  'user_message',
  'context_depth',
] as const;

/** 写型调用：断线立即失败，避免重放把同一份模板写两次 / 删两次。 */
const WRITE_OPTIONS: RpcCallOptions = { queue: false };

export function listBriefProfiles(): Promise<BriefProfileListResult> {
  return useRpcStore().call<BriefProfileListResult>('briefProfile.list', {});
}

export function saveBriefProfile(
  profile: BriefProfileDraft,
): Promise<BriefProfileSaveResult> {
  return useRpcStore().call<BriefProfileSaveResult>(
    'briefProfile.save',
    { profile },
    WRITE_OPTIONS,
  );
}

export function removeBriefProfile(id: string): Promise<BriefProfileRemoveResult> {
  return useRpcStore().call<BriefProfileRemoveResult>(
    'briefProfile.remove',
    { id },
    WRITE_OPTIONS,
  );
}
