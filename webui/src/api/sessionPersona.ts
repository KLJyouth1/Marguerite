// 会话人格（`session.persona.*`）的类型化 RPC 入口。
//
// 后端：`core/src/gateway/persona_rpc.rs`。get/set/clear 都以 sessionKey
// 定位会话；set 用 `override` 之外的同级字段（lockedProfile / dimensions），
// 未知画像或越界维度由后端拒绝，这里不做本地"纠正"。

import { useRpcStore } from '@/stores/rpc';
import type { RpcCallOptions } from '@/lib/rpc';

export const PERSONA_DIMENSION_KEYS = [
  'empathy',
  'rigor',
  'aesthetics',
  'agency',
  'structure',
] as const;

export type PersonaDimensionKey = (typeof PERSONA_DIMENSION_KEYS)[number];

export interface PersonaDimensions {
  empathy: number;
  rigor: number;
  aesthetics: number;
  agency: number;
  structure: number;
}

export interface PersonaOverride {
  lockedProfile?: string | null;
  dimensions?: PersonaDimensions | null;
}

export type PersonaSelectionSource = 'auto' | 'user_locked' | 'user_dimensions' | string;

export interface PersonaDecision {
  profileId: string;
  profileLabel: string;
  dimensions: PersonaDimensions;
  /** 0–100：规则匹配强度，不是概率。 */
  confidence: number;
  reasons: string[];
  source: PersonaSelectionSource;
  toolHints: string[];
}

export interface SessionPersonaSnapshot {
  ok: boolean;
  sessionKey: string;
  override: PersonaOverride | null;
  updatedAt?: string | null;
  decision: PersonaDecision;
}

/** 写型调用：断线立即失败，避免重放把人格覆盖写两次。 */
const WRITE_OPTIONS: RpcCallOptions = { queue: false };

export function getSessionPersona(
  sessionKey: string,
  text?: string,
): Promise<SessionPersonaSnapshot> {
  return useRpcStore().call<SessionPersonaSnapshot>('session.persona.get', {
    sessionKey,
    text,
  });
}

export function setSessionPersona(
  sessionKey: string,
  selection: PersonaOverride,
  text?: string,
): Promise<SessionPersonaSnapshot> {
  return useRpcStore().call<SessionPersonaSnapshot>(
    'session.persona.set',
    {
      sessionKey,
      lockedProfile: selection.lockedProfile ?? undefined,
      dimensions: selection.dimensions ?? undefined,
      text,
    },
    WRITE_OPTIONS,
  );
}

export function clearSessionPersona(
  sessionKey: string,
  text?: string,
): Promise<SessionPersonaSnapshot> {
  return useRpcStore().call<SessionPersonaSnapshot>(
    'session.persona.clear',
    { sessionKey, text },
    WRITE_OPTIONS,
  );
}
