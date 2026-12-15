/**
 * 编队页文案 —— 全部住在六语 locale 的 `formation.*` 命名空间（en/zh-Hans/de/es/fr/ja）。
 *
 * 本文件只做「键 → 当前语言」的**响应式**解析：每个叶子是一个 getter，读取时调用
 * vue-i18n 全局 `t()`（composition 模式下 `t` 会追踪 locale ref），因此消费组件
 * 继续按 `C.page.title` / `ROLE_META[kind].label` / `TABS[i].label` 取值，
 * locale 切换即时生效，`<template>` 不含中文，也不触发 i18n 棘轮。
 *
 * 机器键（preset id `solo/trio/expert-swarm`、verdict code、开关 id）不直接上屏：
 * 预设展示名走 `formation.presets.*`，裁决走 `formation.verdict.*`，
 * 未支持开关芯片走 `toggleText()`（认不出的 id 原样透传，绝不咽掉）。
 */

import i18n, { t } from '@/i18n'
import type { AgentStatus, RoleKind } from './types'

/** 把一个 section 的键列表变成「getter → 全局 t 解析 formation.<section>.<key>」的响应式对象。 */
function section<const K extends string>(name: string, keys: readonly K[]): Record<K, string> {
  const out = {} as Record<K, string>
  for (const key of keys) {
    Object.defineProperty(out, key, {
      enumerable: true,
      get: () => t(`formation.${name}.${key}`),
    })
  }
  return out
}

function roleEntry(kind: RoleKind): { label: string; mark: string } {
  return {
    get label() {
      return t(`formation.roles.${kind}.label`)
    },
    get mark() {
      return t(`formation.roles.${kind}.mark`)
    },
  }
}

export const ROLE_META: Record<RoleKind, { label: string; mark: string }> = {
  lead: roleEntry('lead'),
  worker: roleEntry('worker'),
  reviewer: roleEntry('reviewer'),
  swarm_node: roleEntry('swarm_node'),
  unknown: roleEntry('unknown'),
}

/** 状态徽章的 CSS 类是样式不是文案，留在 TS；label 走 locale。 */
const STATUS_PILL: Record<AgentStatus, string> = {
  pending: 'control-pill--queued',
  running: 'control-pill--info',
  waitingApproval: 'control-pill--warn',
  done: 'control-pill--ok',
  failed: 'control-pill--danger',
  blocked: 'control-pill--danger',
  cancelled: 'control-pill--queued',
  unknown: '',
}

function statusEntry(status: AgentStatus): { label: string; pill: string } {
  return {
    get label() {
      return t(`formation.status.${status}`)
    },
    pill: STATUS_PILL[status],
  }
}

export const STATUS_META: Record<AgentStatus, { label: string; pill: string }> = {
  pending: statusEntry('pending'),
  running: statusEntry('running'),
  waitingApproval: statusEntry('waitingApproval'),
  done: statusEntry('done'),
  failed: statusEntry('failed'),
  blocked: statusEntry('blocked'),
  cancelled: statusEntry('cancelled'),
  unknown: statusEntry('unknown'),
}

/** 编队页签：id 决定 locale 键，label/hint 经插值解析（与 roles/status 同一写法，
 *  点键不以静态字面量出现，避免被硬编码门禁误读为域名）。 */
function tabEntry<const Id extends string>(id: Id): { id: Id; label: string; hint: string } {
  return {
    id,
    get label() {
      return t(`formation.tabs.${id}.label`)
    },
    get hint() {
      return t(`formation.tabs.${id}.hint`)
    },
  }
}

export const TABS = [
  tabEntry('org'),
  tabEntry('session'),
  tabEntry('budget'),
  tabEntry('timeline'),
] as const

export type FormationTabId = (typeof TABS)[number]['id']

export const C = {
  page: section('page', [
    'eyebrow', 'title', 'subtitle', 'presetLabel', 'customPreset', 'goalLabel',
    'goalPlaceholder', 'run', 'running', 'recompile', 'nodeApproval', 'nodeApprovalHint',
    'gatewayOnline', 'gatewayOffline', 'verdict', 'elapsed', 'sessionKey', 'unsupported',
    'rpcRequired', 'retry', 'runningHint', 'runFailed', 'compileFailed',
  ] as const),
  dock: section('dock', ['open', 'close', 'subtitle'] as const),
  compiler: section('compiler', [
    'eyebrow', 'title', 'skeletonTitle', 'contextTitle', 'rolesLabel', 'rolesEmpty',
    'widthLabel', 'widthUnit', 'widthReason', 'budgetLabel', 'budgetUnit', 'budgetNotStarted',
    'formationId', 'notesLabel', 'unsupportedLabel', 'dagMissing', 'compileIdle', 'compiling',
    'switchMainAgent', 'switchMultiModel', 'switchSubAgents', 'switchExpertTeam', 'switchSwarm',
    'switchMemory', 'switchKnowledgeBase', 'switchExperience', 'switchToolDomain',
    'hintMainAgent', 'hintMultiModel', 'hintSubAgents', 'hintExpertTeam', 'hintSwarm',
    'hintMemory', 'hintKnowledgeBase', 'hintExperience', 'hintToolDomain',
    'sliderAria', 'decrease', 'increase', 'motto',
  ] as const),
  org: section('org', [
    'eyebrow', 'title', 'nodes', 'done', 'running', 'waiting', 'failed', 'tokens',
    'dependencyHint', 'empty', 'emptyNoDag', 'emptyDisconnected', 'tierExecution', 'tierReview',
    'upstream', 'downstreamHint', 'expand', 'collapse', 'output', 'noOutput', 'artifacts',
    'evidence', 'tools', 'denied', 'approval', 'budgetUnits', 'jump', 'noToken', 'notStarted',
  ] as const),
  session: section('session', [
    'eyebrow', 'title', 'verdictLabel', 'reasonLabel', 'replyLabel', 'agentsLabel', 'agentsHint',
    'evidenceLabel', 'toolsLabel', 'filesLabel', 'tokensLabel', 'approvalLabel', 'empty',
    'emptyDisconnected', 'jumpOrg', 'noOutput', 'noData', 'noCards', 'nodeEvents', 'noEvents',
  ] as const),
  budget: section('budget', [
    'eyebrow', 'title', 'limit', 'used', 'remaining', 'released', 'pool', 'unitNote',
    'notStarted', 'noData', 'totalTokens', 'cacheRead', 'cacheRate', 'cacheFormula',
    'rolesTitle', 'nodesTitle', 'colRole', 'colGranted', 'colUsed', 'colRemaining',
    'colReleased', 'colShare', 'colNode', 'colStatus', 'colTokens', 'colCost', 'colCache',
    'cacheUnknown', 'empty', 'emptyDisconnected',
  ] as const),
  timeline: section('timeline', [
    'eyebrow', 'title', 'hint', 'empty', 'emptyDisconnected', 'item', 'node', 'role',
    'reason', 'emptyData',
  ] as const),
  approvals: section('approvals', [
    'title', 'hint', 'approve', 'deny', 'node', 'role', 'resolving', 'failed', 'none',
  ] as const),
  /** 群聊面板（`formation.group.*`）。 */
  group: section('group', [
    'eyebrow', 'title', 'hint', 'goalLabel', 'goalPlaceholder', 'create', 'creating',
    'next', 'advancing', 'close', 'members', 'turns', 'empty', 'emptyDisconnected',
    'createFailed', 'turnFailed', 'degraded', 'soloRole', 'matchTitle', 'confidence',
    'threshold', 'coverage', 'margin', 'level', 'llmCalls', 'scores', 'handoffTitle',
    'handoffGoal', 'handoffFormat', 'handoffTools', 'handoffBudget', 'speaker', 'tokens',
    'evidence', 'summaryLabel', 'summaryPlaceholder', 'evidenceLabel', 'evidencePlaceholder',
    'tokensLabel', 'submitReport', 'exit', 'reason', 'noGrant', 'family', 'tools',
  ] as const),
} as const

/** 预设展示名 / 说明：机器键 id 永不直接渲染。 */
export function presetLabel(id: string): string {
  return t(`formation.presets.${id}.label`)
}

export function presetHint(id: string): string {
  return t(`formation.presets.${id}.hint`)
}

const VERDICT_CODES: readonly string[] = ['pass', 'failed', 'cancelled', 'stopped']

/** 裁决 code → 当前语言；认不出的 code 原样透传（不咽掉真实故障），空值给「无数据」。 */
export function verdictText(code: string): string {
  if (VERDICT_CODES.includes(code)) return t(`formation.verdict.${code}`)
  return code || t('formation.session.noData')
}

/** 未支持开关芯片：开关 id → 对应开关的本地化名称；认不出的 id 原样透传。 */
export function toggleText(id: string): string {
  const key = `formation.compiler.switch${id.charAt(0).toUpperCase()}${id.slice(1)}`
  return i18n.global.te(key) ? t(key) : id
}

/** 群角色种类 → 当前语言；认不出的 kind 原样透传（不咽掉真实值）。 */
export function groupKindText(kind: string): string {
  const key = `formation.group.kind.${kind}`
  return i18n.global.te(key) ? t(key) : kind
}

/** 群聊面板文案入口（与编队页共用 `formation.*` 命名空间）。 */
export const G = { group: C.group } as const