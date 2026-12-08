// 超脑扩展共享类型。字段形状以 docs/API-CONTRACT.md 为准；
// 后端（Phase 1 另一路）未就绪或字段缺失时，客户端一律按“未接通”处理，绝不补默认值伪装。

export type HealthLevel = 'ok' | 'degraded' | 'down' | 'disconnected';

export interface ProbeResult {
  name: string;
  status: 'ok' | 'degraded' | 'down';
  detail?: string;
  checkedAt?: string;
}

export interface SuperbrainStatus {
  overall: Exclude<HealthLevel, 'disconnected'>;
  probes: ProbeResult[];
  killSwitchOn: boolean;
  updatedAt: string;
  version?: string;
}

export interface AlertItem {
  id: string;
  severity: 'critical' | 'warning' | 'info';
  title: string;
  summary: string;
  createdAt: string;
  rootCause?: string;
  dedupKey?: string;
}

export interface ApprovalItem {
  id: string;
  kind: 'maintenance' | 'config' | 'waf-rule' | 'key-rotation' | 'fix' | 'other';
  title: string;
  summary: string;
  proposedAt: string;
  risk?: string;
  /** 修复草稿的 diff 文本（统一 diff 格式），仅 kind=fix 时有。 */
  diff?: string;
  /** 预期效果说明。 */
  expectedEffect?: string;
}

export interface TimelineEvent {
  id: string;
  at: string;
  kind: string;
  title: string;
  detail?: string;
}

export interface AuditEntry {
  id: string;
  at: string;
  actor: 'extension';
  deviceId: string;
  action: string;
  target: string;
  detail?: string;
  synced: boolean;
}

/** 四档能力开关（design.md §5.2）：各自可开可关，关掉即失效，无需重装。 */
export interface Capabilities {
  /** 观察：拉取状态 / 告警 / 审批 / 时间线 / 审计 */
  observe: boolean;
  /** 通知：浏览器通知 + 角标计数 */
  notify: boolean;
  /** 触发维护动作：执行已批准的低风险动作 */
  trigger: boolean;
  /** 起草修复：展示修复草稿 diff、提交批准 */
  draftFix: boolean;
}

export const DEFAULT_CAPABILITIES: Capabilities = {
  observe: true,
  notify: true,
  // 触发维护动作默认关闭：必须由管理员在设置页显式开启（最小权限）。
  trigger: false,
  draftFix: true,
};

export interface CachedState {
  status: SuperbrainStatus | null;
  alerts: AlertItem[];
  approvals: ApprovalItem[];
  timeline: TimelineEvent[];
  /** 最近一次成功拉取的时间；为 null 表示从未接通过后端。 */
  lastOkAt: string | null;
  /** 后端是否可达。false 时 UI 一律显示“未接通”。 */
  connected: boolean;
  /** 最近一次失败原因（仅展示用，不含任何密钥/敏感值）。 */
  lastError?: string;
}

export const EMPTY_CACHE: CachedState = {
  status: null,
  alerts: [],
  approvals: [],
  timeline: [],
  lastOkAt: null,
  connected: false,
};

export type ExtensionMessage =
  | { type: 'sb:open-sidepanel' }
  | { type: 'sb:get-state' }
  | { type: 'sb:refresh' }
  | { type: 'sb:approve'; approvalId: string; kind: string }
  | { type: 'sb:reject'; approvalId: string; reason?: string }
  | { type: 'sb:trigger-action'; actionId: string }
  | { type: 'sb:approve-fix'; fixId: string }
  | { type: 'sb:kill-switch'; enabled: boolean }
  | { type: 'sb:get-audit-log' }
  | { type: 'sb:get-capabilities' }
  | { type: 'sb:set-capabilities'; capabilities: Capabilities };
