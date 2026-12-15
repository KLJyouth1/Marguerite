export interface SettingGroupDefinition {
  /** Stable in-section anchor. Deep links use #group-<id>. */
  id: string
  section: string
  titleKey: string
  /** Existing `data-testid` on the real target, or an input inside it. */
  testId: string
  /** Source file containing testId; checked by the settings search contract. */
  source: string
  /** Language-neutral technical synonyms in addition to the localized title. */
  keywords: readonly string[]
}

/**
 * User-mental-model groups inside existing Settings sections.
 *
 * These are anchors, not routes. `testId` must exist on a real control/surface
 * in `source`; `settings-search.contract.test.ts` prevents orphaned entries.
 * Appearance is intentionally indexed through its existing controls without
 * modifying the separately-owned appearance component.
 */
export const SETTING_GROUPS = [
  { id: 'search-capability', section: 'capabilities', titleKey: 'setup.search.title', testId: 'capability-search-trigger', source: 'components/setup/SetupCapabilitiesPanel.vue', keywords: ['search', 'web search', 'brave', '搜索'] },
  { id: 'image-capability', section: 'capabilities', titleKey: 'setup.image.title', testId: 'capability-image_generation-trigger', source: 'components/setup/SetupCapabilitiesPanel.vue', keywords: ['image', 'image generation', '图片', '生图'] },
  { id: 'audio-capability', section: 'capabilities', titleKey: 'setup.audio.title', testId: 'capability-audio-trigger', source: 'components/setup/SetupCapabilitiesPanel.vue', keywords: ['audio', 'voice', 'speech', 'transcribe', '语音', '音频'] },
  { id: 'multimodal-capabilities', section: 'capabilities', titleKey: 'settings.modelAccess.capability.image_output', testId: 'multimodal-caps', source: 'components/settings/MultimodalCapabilitiesPanel.vue', keywords: ['multimodal', 'vision', 'video', 'endpoint', '多模态', '视频'] },
  { id: 'capability-usage', section: 'capabilities', titleKey: 'settings.capabilityUsage.title', testId: 'capability-usage-panel', source: 'components/settings/CapabilityUsagePanel.vue', keywords: ['usage', 'calls', 'selected', 'evidence', '调用', '能力使用'] },
  { id: 'privacy-network', section: 'privacy', titleKey: 'setup.privacy.disableNetworkObservabilityLabel', testId: 'setup_disable_network_observability', source: 'components/settings/SettingsPrivacyPanel.vue', keywords: ['privacy', 'telemetry', 'network observability', '隐私', '遥测'] },
  { id: 'memory-capture', section: 'privacy', titleKey: 'setup.privacy.memoryAutoCaptureLabel', testId: 'setup_memory_auto_capture', source: 'components/settings/SettingsPrivacyPanel.vue', keywords: ['memory capture', 'remember', '记忆', '自动捕获'] },
  { id: 'knowledge-base', section: 'memory', titleKey: 'settings.knowledgeBase.title', testId: 'settings-knowledge-base', source: 'components/settings/KnowledgeBasePanel.vue', keywords: ['knowledge', 'documents', 'ingest', '知识库', '文档'] },
  { id: 'memory-layers', section: 'memory', titleKey: 'settings.memoryLayers.title', testId: 'memory-layers-panel', source: 'components/settings/MemoryLayersPanel.vue', keywords: ['memory layers', 'recall', 'embedding', '记忆分层', '召回'] },
  { id: 'profile', section: 'memory', titleKey: 'settings.profile.title', testId: 'profile-card', source: 'components/settings/ProfileCard.vue', keywords: ['profile', 'persona', '画像', '人格'] },
  { id: 'experts', section: 'memory', titleKey: 'settings.experts.title', testId: 'experts-panel', source: 'components/settings/ExpertsPanel.vue', keywords: ['experts', 'agents', '专家', '智能体'] },
  { id: 'devices', section: 'devices', titleKey: 'settings.phonePairing.title', testId: 'phone-pairing-title', source: 'components/settings/PhonePairingPanel.vue', keywords: ['phone', 'pairing', 'device', 'node', '手机', '配对', '设备'] },
  { id: 'sandbox-policy', section: 'sandbox', titleKey: 'settings.sandbox.title', testId: 'sandbox-overview', source: 'components/settings/SandboxSettingsPanel.vue', keywords: ['permissions', 'approval', 'safe mode', 'policy', '权限', '审批', '沙箱'] },
  { id: 'sandbox-runtimes', section: 'sandbox', titleKey: 'settings.sandbox.runtimes.title', testId: 'sandbox-open-runtimes', source: 'components/settings/SandboxSettingsPanel.vue', keywords: ['runtime', 'python', 'node', 'git bash', 'isolation', '运行时', '隔离'] },
  { id: 'appearance', section: 'appearance', titleKey: 'settings.appearance.themeLabel', testId: 'settings-language-group', source: 'components/settings/SettingsAppearancePanel.vue', keywords: ['theme', 'glass', 'font', 'language', 'sidebar', '外观', '主题', '语言'] },
  { id: 'notifications', section: 'behavior', titleKey: 'setup.behavior.turnNotifyLabel', testId: 'turn_end_notify', source: 'components/setup/SetupBehaviorPanel.vue', keywords: ['notification', 'turn ended', 'desktop', '通知', '提醒'] },
  { id: 'storage-maintenance', section: 'advanced', titleKey: 'setup.advanced.dataMaintenanceLabel', testId: 'advanced-data-maintenance', source: 'components/settings/SettingsAdvancedPanel.vue', keywords: ['storage', 'data', 'maintenance', 'backup', 'restore', '存储', '数据', '备份', '恢复'] },
  { id: 'local-usage', section: 'localUsage', titleKey: 'settings.localUsage.title', testId: 'local-usage-panel', source: 'components/settings/LocalUsagePanel.vue', keywords: ['usage', 'tokens', 'cost', '本地用量', '成本'] },
  { id: 'diagnostics', section: 'doctor', titleKey: 'setup.doctor.title', testId: 'doctor-settings-title', source: 'components/settings/SettingsDoctorPanel.vue', keywords: ['diagnostics', 'health', 'doctor', 'findings', '诊断', '体检'] },
] as const satisfies readonly SettingGroupDefinition[]

export type SettingGroupId = (typeof SETTING_GROUPS)[number]['id']

export interface SettingSectionSearchEntry {
  id: string
  label: string
  keywords?: readonly string[]
}

const DEFAULT_SETTING_SEARCH_LIMIT = 12

export interface SettingSearchResult {
  key: string
  section: string
  groupId: string | null
  title: string
}

export function normalizeSettingSearch(value: string): string {
  return value.trim().toLocaleLowerCase()
}

function matchesAllTerms(value: string, query: string): boolean {
  const normalized = normalizeSettingSearch(value)
  return normalizeSettingSearch(query)
    .split(/\s+/)
    .filter(Boolean)
    .every(term => normalized.includes(term))
}

export function searchSettingGroups(
  query: string,
  titles: Record<string, string>,
  sections: readonly SettingSectionSearchEntry[],
  limit = DEFAULT_SETTING_SEARCH_LIMIT,
): SettingSearchResult[] {
  if (!normalizeSettingSearch(query)) return []
  const results: SettingSearchResult[] = []
  const sectionIds = new Set(sections.map(section => section.id))

  for (const group of SETTING_GROUPS) {
    if (!sectionIds.has(group.section)) continue
    const title = titles[group.id] || group.titleKey
    const haystack = [title, ...group.keywords, group.id].join(' ')
    if (!matchesAllTerms(haystack, query)) continue
    results.push({ key: `group:${group.id}`, section: group.section, groupId: group.id, title })
  }
  for (const section of sections) {
    if (!matchesAllTerms([section.label, ...(section.keywords || []), section.id].join(' '), query)) continue
    results.push({ key: `section:${section.id}`, section: section.id, groupId: null, title: section.label })
  }
  const safeLimit = Number.isFinite(limit) ? Math.max(0, Math.floor(limit)) : DEFAULT_SETTING_SEARCH_LIMIT
  return results.slice(0, safeLimit)
}

export function findSettingGroup(id: string | null): SettingGroupDefinition | null {
  if (!id) return null
  return SETTING_GROUPS.find(group => group.id === id) ?? null
}

export function settingGroupHash(groupId: string): string {
  return `#group-${encodeURIComponent(groupId)}`
}

export function parseSettingGroupHash(hash: unknown): string | null {
  if (typeof hash !== 'string') return null
  const raw = hash.startsWith('#') ? hash.slice(1) : hash
  if (!raw.startsWith('group-')) return null
  const id = raw.slice('group-'.length)
  if (!id) return null
  try {
    return decodeURIComponent(id)
  } catch (error) {
    console.warn('设置分组锚点解码失败，按原始值处理：', error)
    return id
  }
}
