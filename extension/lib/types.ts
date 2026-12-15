// 超脑扩展共享类型。
// 形状以服务端真实实现为准：server/app/superbrain/alerts_api.py + alerts.py + kill_switch.py。
// 服务端只提供 lib/api.ts 里列出的端点；其余能力一律标「服务端未提供该接口」，不补默认值伪装。

export type StatusOverall = 'ok' | 'degraded' | 'down' | 'unknown';
export type HealthLevel = StatusOverall | 'disconnected';

export interface ProbeResult {
  name: string;
  status: 'ok' | 'degraded' | 'down';
  detail?: string;
  checkedAt?: string;
}

export interface SuperbrainStatus {
  /**
   * 健康结论。服务端 /status 与 /extension/status 都不返回 overall / probes，
   * 只返回计数与 kill-switch 模式，故此处通常为 'unknown'
   * （UI 显示「未知（服务端未提供）」），绝不猜测正常或异常。
   */
  overall: StatusOverall;
  /** 服务端未提供探针结果，恒为空数组（保留字段以便未来兼容）。 */
  probes: ProbeResult[];
  /** kill-switch 是否已停掉自动防御：由 kill_switch_mode / defense_stopped 推导。 */
  killSwitchOn: boolean;
  /** 服务端原始 kill-switch 模式：normal | defense_stopped | manual。 */
  killSwitchMode?: string;
  /** 由模式推导的中文说明，如「自动防御已停（log_only）」。 */
  killSwitchNote?: string;
  /** 服务端未返回采样时间，空串表示未提供。 */
  updatedAt: string;
  version?: string;
  /** 服务端实际返回的计数（原样展示，不加工）。 */
  alertsUnacknowledged?: number;
  abnormalTimeline?: number;
  dueEscalations?: number;
}

export interface AlertItem {
  /** 服务端告警的唯一键（alert.key()，见 alerts.py）。 */
  id: string;
  /** 由服务端 severity page/ticket/info 映射：page→critical、ticket→warning、info→info。 */
  severity: 'critical' | 'warning' | 'info';
  /** 服务端 name。 */
  title: string;
  /** 服务端 root_cause。 */
  summary: string;
  /** 服务端 created_at（ISO 8601）。 */
  createdAt: string;
  rootCause?: string;
  dedupKey?: string;
  /** 服务端 acknowledged_at；非空表示已确认，不再计入未读。 */
  acknowledgedAt?: string;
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
  /** 恒为 false：服务端未提供审计写入接口，本地记录不再承诺与服务端同步。 */
  synced: boolean;
}

/** 能力开关：各自可开可关，关掉即失效，无需重装。 */
export interface Capabilities {
  /** 观察：拉取超脑状态 / 告警 */
  observe: boolean;
  /** 通知：浏览器通知 + 角标计数 */
  notify: boolean;
  /** 触发维护动作：对应接口服务端未提供，暂不可用（保留开关供未来接线）。 */
  trigger: boolean;
  /** 起草修复：对应接口服务端未提供，暂不可用（保留开关供未来接线）。 */
  draftFix: boolean;
  /** kill-switch：停掉 / 恢复自动防御（高风险动作，默认关闭）。 */
  killSwitch: boolean;
}

export const DEFAULT_CAPABILITIES: Capabilities = {
  observe: true,
  notify: true,
  // 触发维护动作默认关闭：必须由管理员在设置页显式开启（最小权限）。
  trigger: false,
  draftFix: true,
  // kill-switch 默认关闭：停掉全部自动防御属高风险动作，须管理员显式开启。
  killSwitch: false,
};

export interface CachedState {
  status: SuperbrainStatus | null;
  alerts: AlertItem[];
  /** 服务端未提供审批接口，恒为空数组（UI 明确标注未部署）。 */
  approvals: ApprovalItem[];
  /** 服务端未提供时间线接口，恒为空数组（UI 明确标注未部署）。 */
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
  | { type: 'sb:get-state' }
  | { type: 'sb:refresh' }
  | { type: 'sb:kill-switch'; enabled: boolean; confirmed: boolean }
  | { type: 'sb:get-audit-log' }
  | { type: 'sb:get-capabilities' }
  | { type: 'sb:set-capabilities'; capabilities: Capabilities };
