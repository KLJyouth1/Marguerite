<template>
  <Teleport to="body">
    <div class="settings-overlay" @click.self="requestClose($event)">
      <Transition name="settings-pop" appear @after-leave="onLeaveComplete">
      <section
        v-if="visible"
        ref="modalRef"
        class="settings-modal"
        role="dialog"
        aria-modal="true"
        aria-labelledby="settings-modal-title"
      >
      <div
        class="settings-body"
        :inert="saveAllPending ? true : undefined"
        :aria-busy="saveAllPending ? 'true' : undefined"
      >
        <div class="settings-rail-column">
        <div class="settings-rail__search" role="search">
          <Icon name="search" :size="14" aria-hidden="true" />
          <input
            ref="railSearchRef"
            v-model="railQuery"
            type="search"
            class="settings-rail__search-input"
            data-testid="settings-search-input"
            :placeholder="t('settings.dialog.searchPlaceholder')"
            :aria-label="t('settings.dialog.searchPlaceholder')"
            aria-controls="settings-search-results"
            @keydown.enter.prevent="selectFirstSearchResult"
            @keydown.esc.stop.prevent="clearRailSearch"
          />
          <button
            v-if="railQuery"
            type="button"
            class="settings-rail__search-clear"
            :aria-label="t('settings.dialog.searchClear')"
            :title="t('settings.dialog.searchClear')"
            @click="clearRailSearch"
          >
            <Icon name="x" :size="12" />
          </button>
        </div>
        <div
          v-if="normalizedRailQuery && searchResults.length"
          id="settings-search-results"
          class="settings-search-results"
          role="listbox"
          :aria-label="t('settings.dialog.searchResults')"
        >
          <button
            v-for="result in searchResults"
            :key="result.key"
            type="button"
            role="option"
            class="settings-search-result"
            :class="{ 'is-active': result.section === activeRailSection && result.groupId === activeGroupId }"
            :aria-selected="result.section === activeRailSection && result.groupId === activeGroupId ? 'true' : 'false'"
            :data-testid="result.groupId ? `settings-search-result-group-${result.groupId}` : `settings-search-result-section-${result.section}`"
            @click="selectSearchResult(result)"
          >
            <span class="settings-search-result__title">{{ result.title }}</span>
            <span class="settings-search-result__section">{{ t('settings.rail.' + result.section) }}</span>
          </button>
        </div>
        <p
          v-if="normalizedRailQuery && searchResults.length === 0"
          class="settings-rail__empty settings-search-empty"
          role="status"
          data-testid="settings-search-empty"
        >
          {{ t('settings.dialog.searchEmpty') }}
          <button
            type="button"
            class="settings-search-empty__clear"
            data-testid="settings-search-empty-clear"
            @click="clearRailSearch"
          >{{ t('settings.dialog.searchClear') }}</button>
        </p>
        <nav v-else ref="railRef" v-roving-tabs class="settings-rail" role="tablist" :aria-label="t('settings.dialog.sections')" :aria-orientation="railOrientation">
          <template v-for="(s, i) in filteredSections" :key="s.id">
            <!-- Presentational group eyebrow: labels the rail without adding a
                 tab stop. Rendered when the group changes so each bin is headed
                 once. Hidden on the mobile horizontal strip. -->
            <span
              v-if="i === 0 || s.group !== filteredSections[i - 1].group"
              class="settings-rail__group"
              role="presentation"
              aria-hidden="true"
            >{{ t('settings.rail.groups.' + s.group) }}</span>
            <button
              :id="'settings-rail-' + s.id"
              type="button"
              role="tab"
              class="settings-rail__item"
              :class="{ 'is-active': activeRailSection === s.id }"
              :aria-selected="activeRailSection === s.id ? 'true' : 'false'"
              :aria-controls="'settings-section-' + (activeRailSection === s.id ? section : s.id)"
              :aria-label="s.client ? t('settings.rail.' + s.id) : `${t('settings.rail.' + s.id)}: ${sectionStatus(s.id).label}${sectionDirty(s.id) ? t('settings.dialog.unsavedSuffix') : ''}`"
              @click="selectSection(s.id)"
            >
              <Icon :name="s.icon" :size="16" aria-hidden="true" />
              <span class="settings-rail__label">{{ t('settings.rail.' + s.id) }}</span>
              <span v-if="sectionDirty(s.id)" class="settings-rail__dirty" aria-hidden="true"></span>
              <span v-if="!s.client && s.id === 'connection'" class="settings-rail__dot" :class="sectionStatus(s.id).tone" aria-hidden="true"></span>
              <span v-else-if="!s.client && sectionStatus(s.id).tone === 'is-warn'" class="settings-rail__warn" aria-hidden="true">
                <Icon name="alertTriangle" :size="12" />
              </span>
            </button>
          </template>
        </nav>
        </div>

        <div class="settings-main">
          <header class="settings-modal__head">
            <h2 id="settings-modal-title" class="settings-modal__title">{{ t('settings.dialog.title') }}</h2>
            <button
              v-if="returnToSearchVisible"
              type="button"
              class="btn btn--ghost settings-search-return"
              data-testid="settings-search-return"
              @click="returnToSearchResults"
            >
              <Icon name="chevronLeft" :size="14" aria-hidden="true" />
              {{ t('settings.dialog.returnToSearchResults') }}
            </button>
            <button
              ref="closeBtn"
              type="button"
              class="btn btn--icon btn--ghost settings-modal__close"
              :disabled="hasPendingSettingsWrite"
              :aria-label="t('common.close')"
              :title="t('common.close')"
              @click="requestClose($event)"
            >
              <Icon name="x" :size="16" />
            </button>
          </header>

        <div
          :id="'settings-section-' + section"
          ref="panelRef"
          class="settings-panel"
          role="tabpanel"
          :aria-labelledby="'settings-rail-' + activeRailSection"
        >
          <fieldset
            class="settings-panel__interactions"
            :disabled="saveAllPending"
            :aria-busy="saveAllPending ? 'true' : undefined"
          >
          <!-- Connection renders regardless of load state: it is how you point
               the UI at a reachable gateway when nothing has loaded yet. -->
          <SetupConnectionPanel v-if="section === 'connection'" />

          <!-- Runtime (desktop only) also renders regardless of load state: it
               reports the owned gateway and offers logs/restart precisely for
               when the gateway is down and config never loaded. -->
          <DesktopRuntimePanel v-else-if="section === 'runtime' && isDesktop" />

          <!-- 多屏布局（window.monitors / list / open / place / close）：RPC 动作面，
               不依赖 config readiness；没有桌面宿主时面板内部如实降级。 -->
          <WindowLayoutPanel v-else-if="section === 'windows' && isDesktop" />

          <!-- Memory import is an action flow with its own RPC capability gate,
               rather than a config-backed form. It remains usable even when
               readiness catalog loading is unavailable. -->
          <template v-if="section === 'memory'">
            <CrossProjectMemoryPanel />
            <KnowledgeBasePanel />
            <MemoryLayersPanel />
            <ProfileCard />
            <ExpertsPanel />
            <SettingsMemoryPanel />
          </template>

          <!-- Assistant memory scope, pinned items, and the preferences it learned
               on its own. Like Memory & Profile this is an RPC action surface, not
               a config form, so it renders outside readiness/dirty state. -->
          <AssistantPanel v-else-if="section === 'assistant'" />

          <SandboxSettingsPanel v-else-if="section === 'sandbox'" />

          <!-- Doctor is a client-type read-only health surface (doctor.status).
               Like Sandbox/Connection it renders regardless of config load. -->
          <SettingsDoctorPanel v-else-if="section === 'doctor'" />

          <!-- 手机配对（node.pairing.issue / node.devices.list / node.device.revoke）：
               同为 RPC 动作面，不依赖 config readiness；旧网关缺方法时面板内部降级。 -->
          <PhonePairingPanel v-else-if="section === 'devices'" />

          <!-- 会话空间：会话引用（session_refs.*）与会话人格（session.persona.*）。
               两者都是 RPC 动作面（非 config 表单），不依赖 readiness / dirty 栏，
               所以放在 loaded 门禁之前，网关未加载完也能打开。 -->
          <template v-else-if="section === 'sessionSpace'">
            <SessionRefsPanel />
            <SessionPersonaPanel />
            <BriefProfilesPanel />
          </template>

          <!-- Optional cross-installation discovery is deliberately mounted
               only when the user opens this section. It never runs at app or
               Settings-dialog startup. -->
          <DataMigrationPanel v-else-if="section === 'dataMigration'" />

          <!-- P0-4 本地用量统计：只读本机台账的 RPC 面，不依赖 config readiness，
               所以放在 loaded 门禁之前。 -->
          <LocalUsagePanel v-else-if="section === 'localUsage'" />

          <!-- Config-backed sections wait for readiness so their baselines are
               final before any field can be edited. -->
          <div v-else-if="!loaded" class="settings-loading" role="status">
            <LoadingSpinner />
            <strong>{{ t('settings.rail.' + section) }}</strong>
            <span>{{ t('shared.loading') }}</span>
          </div>
          <template v-else>
            <template v-if="section === 'provider'">
              <!-- BYOK 明示：当前用的是哪个模型、哪把 key（掩码/环境变量），
                   并给出一条直达已配置服务商的入口。 -->
              <ByokStatusCard />
              <SetupProviderPanel
              :panel="providerPanel"
              :preset="presetPanel"
              :dirty="providerDraftDirty"
              :saving="saveAllPending || providerSavePending"
              @update-provider-selected="selectProvider"
              @provider-change="onProviderChange"
              @update-provider-field="updateProviderField"
              @update-llm-timeout="updateLlmTimeout"
              @update-context-window="updateContextWindow"
              @probe-connection="probeProviderConnection"
              @refresh-models="refreshProviderModels"
              @save-provider="saveProvider"
              @cancel-provider-edit="cancelProviderEdit"
              @apply-preset="applyProviderPreset"
              @copy="copyCommand"
              @go-to-section="selectSection"
              @select-configured-provider="requestSelectConfiguredProvider"
              @remove-provider-profile="removeProviderProfile"
              @add-provider="requestAddProvider"
              @probe-configured-provider="probeConfiguredProvider"
              @activate-provider="activateProvider"
              @update-image-generation-opt-in="setProviderImageGenerationOptIn"
              />
            </template>
            <SetupBehaviorPanel
              v-else-if="section === 'behavior'"
              :panel="behaviorPanel"
              @update-auto-session-titles="setAutoSessionTitles"
            />
            <SettingsPrivacyPanel
              v-else-if="section === 'privacy'"
              :panel="privacyPanel"
              @update-disable-network-observability="setDisableNetworkObservability"
              @update-memory-auto-capture="setMemoryAutoCapture"
            />
            <SetupModelStrategyPanel
              v-else-if="section === 'modelStrategy'"
              :panel="modelStrategyPanel"
              @update-strategy="setModelStrategy"
              @update-fixed-provider="setFixedProvider"
              @update-fixed-model="setFixedModel"
              @update-router-default-tier="setRouterDefaultTier"
              @update-router-visual-mode="setRouterVisualMode"
              @update-tier-field="updateTierField"
              @update-ensemble-scheme="setEnsembleScheme"
              @add-ensemble-candidate="addEnsembleCandidate"
              @remove-ensemble-candidate="removeEnsembleCandidate"
              @replace-ensemble-candidate="replaceEnsembleCandidate"
              @set-ensemble-aggregator="setEnsembleAggregator"
              @request-provider-models="discoverModelStrategyProviderModels"
              @import-ensemble-tier-candidates="importEnsembleTierCandidates"
              @migrate-ensemble-legacy="migrateEnsembleLegacy"
              @update-ensemble-min-successful="setEnsembleMinSuccessful"
              @update-ensemble-all-failed-policy="setEnsembleAllFailedPolicy"
              @go-to-section="selectSection"
            />
            <template v-else-if="section === 'capabilities'">
              <SetupCapabilitiesPanel
                :panel="capabilitiesPanel"
                @update-field="updateCapabilityField"
                @search-provider-change="onSearchProviderChange"
                @image-provider-change="onImageProviderChange"
                @use-image-recommendation="useImageRecommendation"
                @reset-capability="resetCapability"
              />
              <!-- 模型档案级的多模态能力（图像输出 / 音频输入输出 / 生视频识别）：
                   生图、转写、朗读三个工具按这里的声明决定往哪个端点发请求。 -->
              <MultimodalCapabilitiesPanel />
              <!-- 「已装载」与「真的被调用」= 两张账。后端账本早就在记，
                   但前端从未读过这个 RPC，于是 25 技能 0 调用可以躺几个月没人发现。 -->
              <CapabilityUsagePanel />
            </template>
            <SettingsAppearancePanel v-else-if="section === 'appearance'" />
            <SettingsKeyboardPanel v-else-if="section === 'keyboard'" />
            <template v-else-if="section === 'advanced'">
              <SettingsAdvancedPanel
                @open-agent-configuration="openAgentConfiguration"
                @open-data-maintenance="openDataMaintenance"
              />
              <!-- 计划执行配置（含审批闸门）：走 Rust-first 的 config.plan.* ，
                   只碰引擎真正读取的 config.yaml，避免与 Python 侧车配置分叉。 -->
              <SettingsPlanPanel />
              <!-- M2-C5 信任校准 / M2-C6 持久任务队列：动作型面板（非 config 表单），
                   在 Advanced 节直接渲染，操作走 RPC 立即生效。 -->
              <TrustCalibrationPanel />
              <TaskQueuePanel />
              <!-- M3-D1 最近活动时间线 / M3-D2 预算阈值 + 任务成本卡片 -->
              <RecentActivityPanel />
              <BudgetPanel />
              <TaskCostPanel />
              <!-- 内容更新源（Rust 原生 update.*）：切换技能/插件来源仓库 + Release 检查 + 内容同步 -->
              <UpdateSourcePanel />
            </template>
            <SettingsExtensionsPanel
              v-else-if="isExtensionSection(section)"
              :section-id="section"
            />
            <!-- 目的地分区：左栏收敛后，撤下的入口在这里按用途真实可达。 -->
            <SettingsHubPanel
              v-else-if="isDestinationSection(section)"
              :section-id="section"
            />
          </template>
          </fieldset>
        </div>
        </div>
      </div>

      <div
        v-if="loaded && hasUnsavedChanges"
        class="settings-dirtybar"
        :aria-busy="saveAllPending ? 'true' : undefined"
      >
        <span class="settings-dirtybar__pulse" aria-hidden="true"></span>
        <span class="settings-dirtybar__text" role="status" aria-live="polite" aria-atomic="true">
          {{ saveAllPending ? t('settings.dialog.savingChanges') : dirtyBarText }}
        </span>
        <span class="settings-dirtybar__spacer"></span>
        <button type="button" class="btn" :disabled="saveAllPending" @click="discardChanges">
          {{ dirtyDiscardLabel }}
        </button>
        <button
          type="button"
          class="btn btn--primary"
          :disabled="saveAllPending"
          :aria-busy="saveAllPending ? 'true' : undefined"
          @click="saveDirtySections"
        >{{ saveAllPending ? t('settings.dialog.savingChanges') : dirtySaveLabel }}</button>
      </div>

      <footer class="settings-foot">
        <span class="settings-foot__text">{{ t('settings.dialog.moreOptionsIn') }}</span>
        <code class="settings-foot__path" :title="configPath || displayConfigPath">{{ displayConfigPath }}</code>
        <button
          type="button"
          class="settings-foot__copy"
          :aria-label="t('settings.dialog.copyConfigPath')"
          :title="t('settings.dialog.copyConfigPath')"
          @click="copyDisplayPath"
        >
          <Icon name="copy" :size="13" />
        </button>
        <span class="settings-foot__sep" aria-hidden="true">&middot;</span>
        <span class="settings-foot__text">{{ t('settings.dialog.applyLiveNote') }}</span>
      </footer>
      </section>
      </Transition>
    </div>
  </Teleport>
</template>

<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from 'vue'
import { vRovingTabs } from '@/directives/rovingTabs'
import { useRoute, useRouter } from 'vue-router'
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import LoadingSpinner from '@/components/LoadingSpinner.vue'
import SetupBehaviorPanel from '@/components/setup/SetupBehaviorPanel.vue'
import SetupConnectionPanel from '@/components/settings/SetupConnectionPanel.vue'
import ByokStatusCard from '@/features/cost-visibility/ByokStatusCard.vue'
import SetupProviderPanel from '@/components/setup/SetupProviderPanel.vue'
import SetupModelStrategyPanel from '@/components/setup/SetupModelStrategyPanel.vue'
import SetupCapabilitiesPanel from '@/components/setup/SetupCapabilitiesPanel.vue'
import MultimodalCapabilitiesPanel from '@/components/settings/MultimodalCapabilitiesPanel.vue'
import CapabilityUsagePanel from '@/components/settings/CapabilityUsagePanel.vue'
import SettingsPrivacyPanel from '@/components/settings/SettingsPrivacyPanel.vue'
import SettingsAppearancePanel from '@/components/settings/SettingsAppearancePanel.vue'
import SettingsKeyboardPanel from '@/components/settings/SettingsKeyboardPanel.vue'
import SettingsAdvancedPanel from '@/components/settings/SettingsAdvancedPanel.vue'
import SettingsPlanPanel from '@/components/settings/SettingsPlanPanel.vue'
import SettingsMemoryPanel from '@/components/settings/SettingsMemoryPanel.vue'
import RecentActivityPanel from '@/components/settings/RecentActivityPanel.vue'
import BudgetPanel from '@/components/settings/BudgetPanel.vue'
import TaskCostPanel from '@/components/settings/TaskCostPanel.vue'
import CrossProjectMemoryPanel from '@/components/settings/CrossProjectMemoryPanel.vue'
import AssistantPanel from '@/components/settings/AssistantPanel.vue'
import KnowledgeBasePanel from '@/components/settings/KnowledgeBasePanel.vue'
import MemoryLayersPanel from '@/components/settings/MemoryLayersPanel.vue'
import ProfileCard from '@/components/settings/ProfileCard.vue'
import ExpertsPanel from '@/components/settings/ExpertsPanel.vue'
import SandboxSettingsPanel from '@/components/settings/SandboxSettingsPanel.vue'
import SettingsDoctorPanel from '@/components/settings/SettingsDoctorPanel.vue'
import PhonePairingPanel from '@/components/settings/PhonePairingPanel.vue'
import SessionRefsPanel from '@/components/settings/SessionRefsPanel.vue'
import SessionPersonaPanel from '@/components/settings/SessionPersonaPanel.vue'
import BriefProfilesPanel from '@/components/settings/BriefProfilesPanel.vue'
import DesktopRuntimePanel from '@/components/settings/DesktopRuntimePanel.vue'
import WindowLayoutPanel from '@/components/settings/WindowLayoutPanel.vue'
import DataMigrationPanel from '@/components/settings/DataMigrationPanel.vue'
import LocalUsagePanel from '@/components/settings/LocalUsagePanel.vue'
import SettingsExtensionsPanel from '@/components/settings/SettingsExtensionsPanel.vue'
import SettingsHubPanel from '@/components/settings/SettingsHubPanel.vue'
import type { DestinationSectionId } from '@/components/settings/settingsDestinations'
import TrustCalibrationPanel from '@/components/settings/TrustCalibrationPanel.vue'
import TaskQueuePanel from '@/components/settings/TaskQueuePanel.vue'
import UpdateSourcePanel from '@/components/settings/UpdateSourcePanel.vue'
import { useSetupCatalog, SETTINGS_SECTIONS } from '@/composables/setup/useSetupCatalog'
import { parseProviderHash, sectionFromRouteParam } from '@/composables/setup/useSettingsSection'
import { filterSettingsSections, settingsSectionKeywords } from '@/utils/settings/search'
import {
  findSettingGroup,
  parseSettingGroupHash,
  searchSettingGroups,
  SETTING_GROUPS,
  type SettingSearchResult,
} from '@/utils/settings/settingGroups'
import { useConfirm } from '@/composables/useConfirm'
import { usePlatform } from '@/platform'
import '@/styles/settings-forms.css'

const route = useRoute()
const router = useRouter()
const { t } = useI18n()
const { confirm, confirmState } = useConfirm()

// Desktop owns a local gateway, so it exposes a Runtime section the web build
// hides. `desktopOnly` sections are filtered out everywhere else.
const isDesktop = usePlatform().capabilities.isDesktop
const visibleSections = computed(() => SETTINGS_SECTIONS.filter(s => !s.desktopOnly || isDesktop))

// 扩展与能力中心分区：插件/预设/市场/皮肤/宠物/图谱/协同/SSH（client 型）
const EXTENSION_SECTION_IDS = new Set([
  'plugins', 'agentPresets', 'pluginMarket', 'webUiPlugins', 'skinCenter',
  'pet', 'communityPlugins', 'graph', 'collabSsh',
])
function isExtensionSection(id: string): boolean {
  return EXTENSION_SECTION_IDS.has(id)
}

// 目的地分区（workspace / insights / library）：左栏收敛后撤下入口的归属地。
const DESTINATION_SECTION_IDS = new Set<string>(['workspace', 'insights', 'library'])
function isDestinationSection(id: string): id is DestinationSectionId {
  return DESTINATION_SECTION_IDS.has(id)
}

const {
  section,
  setSection,
  loaded,
  providerPanel,
  behaviorPanel,
  privacyPanel,
  modelStrategyPanel,
  presetPanel,
  capabilitiesPanel,
  configPath,
  configIsolated,
  selectInitialSection,
  sectionStatus,
  sectionDirty,
  providerDraftDirty,
  dirtySections,
  hasUnsavedChanges,
  saveAllPending,
  providerSavePending,
  saveDirtySections,
  discardChanges,
  selectProvider,
  requestSelectConfiguredProvider,
  requestAddProvider,
  cancelProviderEdit,
  setAutoSessionTitles,
  setDisableNetworkObservability,
  setMemoryAutoCapture,
  setProviderImageGenerationOptIn,
  setModelStrategy,
  setFixedProvider,
  setFixedModel,
  setRouterDefaultTier,
  setRouterVisualMode,
  addEnsembleCandidate,
  removeEnsembleCandidate,
  replaceEnsembleCandidate,
  setEnsembleAggregator,
  discoverModelStrategyProviderModels,
  importEnsembleTierCandidates,
  migrateEnsembleLegacy,
  setEnsembleScheme,
  setEnsembleMinSuccessful,
  setEnsembleAllFailedPolicy,
  applyProviderPreset,
  updateProviderField,
  updateLlmTimeout,
  updateContextWindow,
  probeProviderConnection,
  refreshProviderModels,
  probeConfiguredProvider,
  activateProvider,
  removeProviderProfile,
  updateTierField,
  updateCapabilityField,
  onProviderChange,
  onSearchProviderChange,
  onImageProviderChange,
  useImageRecommendation,
  saveProvider,
  resetCapability,
  copyCommand,
  copyConfigPath,
} = useSetupCatalog()

// The maintenance screen is a child of Advanced, not a first-level tab. Keep
// the parent selected while its nested route is open so the rail communicates
// hierarchy without advertising migration during normal Settings use.
const activeRailSection = computed(() => (
  section.value === 'dataMigration' ? 'advanced' : section.value
))

const modalRef = ref<HTMLElement | null>(null)
const railRef = ref<HTMLElement | null>(null)
const railSearchRef = ref<HTMLInputElement | null>(null)
const railQuery = ref('')
const normalizedRailQuery = computed(() => railQuery.value.trim())
const filteredSections = computed(() => filterSettingsSections(
  visibleSections.value.map(s => ({ ...s, label: t('settings.rail.' + s.id) })),
  railQuery.value,
))
const groupTitles = computed<Record<string, string>>(() => Object.fromEntries(
  SETTING_GROUPS.map(group => [group.id, t(group.titleKey)]),
))
const searchResults = computed<SettingSearchResult[]>(() => searchSettingGroups(
  railQuery.value,
  groupTitles.value,
  visibleSections.value.map(s => ({
    id: s.id,
    label: t('settings.rail.' + s.id),
    keywords: settingsSectionKeywords(s.id),
  })),
))
const activeGroupId = ref<string | null>(null)
const lastSearchQuery = ref('')
const returnToSearchVisible = computed(() => Boolean(lastSearchQuery.value && !normalizedRailQuery.value))

function clearRailSearch() {
  railQuery.value = ''
  lastSearchQuery.value = ''
  activeGroupId.value = null
  railSearchRef.value?.focus()
}

function selectFirstSearchResult() {
  const first = searchResults.value[0]
  if (first) selectSearchResult(first)
}

function selectSearchResult(result: SettingSearchResult) {
  lastSearchQuery.value = railQuery.value.trim()
  railQuery.value = ''
  if (result.groupId) {
    void navigateToGroup(result.section, result.groupId, true)
  } else {
    activeGroupId.value = null
    selectSection(result.section)
    if (route.hash) void router.replace({ path: `/settings/${result.section}` })
  }
}

function returnToSearchResults() {
  railQuery.value = lastSearchQuery.value
  lastSearchQuery.value = ''
  activeGroupId.value = null
  railSearchRef.value?.focus()
  if (route.hash.startsWith('#group-')) {
    void router.replace({ path: `/settings/${section.value}` })
  }
}
const panelRef = ref<HTMLElement | null>(null)
const closeBtn = ref<HTMLButtonElement | null>(null)

// Keep the active section's rail tab in view — on mobile the rail scrolls
// horizontally, so a deep-linked or later section would otherwise sit off-screen.
function scrollActiveTabIntoView() {
  void nextTick(() => {
    const el = railRef.value?.querySelector<HTMLElement>('.settings-rail__item.is-active')
    if (!el) return
    const reduce = window.matchMedia?.('(prefers-reduced-motion: reduce)').matches
    el.scrollIntoView({ inline: 'nearest', block: 'nearest', behavior: reduce ? 'auto' : 'smooth' })
  })
}

function resetActivePanelScroll() {
  void nextTick(() => {
    const panel = panelRef.value
    if (!panel) return
    panel.scrollTo({ top: 0, left: 0, behavior: 'auto' })
  })
}
// Drives the modal's enter/leave <Transition>. Closing flips this to false so the
// leave animation plays; the actual route navigation is deferred to onLeaveComplete.
const visible = ref(true)
const isMobile = ref(window.matchMedia('(max-width: 768px)').matches)
// Set once the user picks a section so the deep-link auto landing (which waits
// on readiness data) never stomps navigation made while config was loading.
let userNavigated = false

const railOrientation = computed(() => (isMobile.value ? 'horizontal' : 'vertical'))
const dirtySectionNames = computed(() => (
  dirtySections.value.map(s => t(`settings.rail.${s.id}`)).join(' · ')
))
const dirtyProviderLabel = computed(() => (
  providerPanel.value.credentialPanel?.providerLabel
  || providerPanel.value.providerSelected
  || t('settings.rail.provider')
))
const onlyDirtySection = computed(() => (
  dirtySections.value.length === 1 ? dirtySections.value[0]?.id : ''
))
const dirtyBarText = computed(() => {
  if (dirtySections.value.length > 1) {
    return t('settings.dialog.unsavedCount', { count: dirtySections.value.length })
  }
  if (onlyDirtySection.value === 'provider') {
    return t('settings.dialog.unsavedProvider', { provider: dirtyProviderLabel.value })
  }
  return t('settings.dialog.unsavedIn', { sections: dirtySectionNames.value })
})
const dirtySaveLabel = computed(() => {
  if (dirtySections.value.length > 1) {
    return t('settings.dialog.saveAll', { count: dirtySections.value.length })
  }
  if (onlyDirtySection.value === 'provider') {
    return t('settings.dialog.saveProvider', { provider: dirtyProviderLabel.value })
  }
  if (onlyDirtySection.value === 'modelStrategy') return t('settings.dialog.saveRouting')
  return t('common.save')
})
const dirtyDiscardLabel = computed(() => {
  if (dirtySections.value.length > 1) {
    return t('settings.dialog.discardAll', { count: dirtySections.value.length })
  }
  if (onlyDirtySection.value === 'provider') {
    return t('settings.dialog.discardProvider', { provider: dirtyProviderLabel.value })
  }
  if (onlyDirtySection.value === 'modelStrategy') return t('settings.dialog.discardRouting')
  return t('common.discard')
})
const HOME_CONFIG_SHORTHAND = '~/.marguerite/config.yaml'
const displayConfigPath = computed(() => {
  // 隔离模式（MARGUERITE_CONFIG_DIR 覆盖）：只显示语义文案，真路径放 title / 复制内容，
  // 不把 E:\temp\... 这类临时路径直接摆在页脚。
  if (configIsolated.value) return t('settings.dialog.configPathIsolated')
  if (!configPath.value) return HOME_CONFIG_SHORTHAND
  // 默认位置本地化为 ~ 简写；非默认目录如实显示完整路径，不冒充默认值。
  return configPath.value.replace(/\\/g, '/').toLowerCase().endsWith('/.marguerite/config.yaml')
    ? HOME_CONFIG_SHORTHAND
    : configPath.value
})
// Provider drafts deliberately stay out of the settings-wide dirty bar because
// their editor owns Save/Cancel. They still participate in every path that
// unmounts Settings so browser navigation cannot silently discard credentials.
const hasSettingsExitDraft = computed(() => (
  hasUnsavedChanges.value || providerDraftDirty.value
))
const hasPendingSettingsWrite = computed(() => (
  saveAllPending.value || providerSavePending.value
))
const shouldGuardBrowserUnload = computed(() => (
  hasSettingsExitDraft.value || hasPendingSettingsWrite.value
))

function onBeforeUnload(event: BeforeUnloadEvent) {
  if (!shouldGuardBrowserUnload.value) return
  event.preventDefault()
  event.returnValue = ''
}

let beforeUnloadAttached = false
function setBeforeUnloadAttached(attached: boolean) {
  if (attached === beforeUnloadAttached) return
  beforeUnloadAttached = attached
  if (attached) {
    window.addEventListener('beforeunload', onBeforeUnload)
  } else {
    window.removeEventListener('beforeunload', onBeforeUnload)
  }
}
watch(shouldGuardBrowserUnload, setBeforeUnloadAttached, { immediate: true })

// Where to return when the overlay closes. Captured on open from the route the
// user came from; null for a cold deep link (the overlay route was the entry
// point, e.g. someone pasted /settings/connection), which falls back to home.
let returnTo: string | null = null
// The control that had focus when the overlay opened, restored on close. For a
// cold deep link there is no in-app invoker, so close moves focus to the
// sidebar Settings button instead of leaving it on a detached node.
let invokerEl: HTMLElement | null = null
let mq: MediaQueryList | null = null
let closing = false
let transferringFocus = false

const routeParam = computed(() => route.params.section)
// `/setup` → `/settings/auto` asks for the first not-ready section once
// readiness is known; it is a routing sentinel, never a real rail section.
const wantsAutoSection = computed(() => routeParam.value === 'auto')

// Reflect the active section in the URL with replace (not push) so the browser
// Back button exits Settings in one step rather than walking section history.
// Only replace when the section actually changes — an unconditional replace on
// first mount would strip an incoming `#provider-<id>` deep-link hash before
// applyProviderHash could act on it.
function selectSection(id: string) {
  userNavigated = true
  setSection(id)
  if (route.params.section !== id) {
    void router.replace({ path: `/settings/${id}` })
  }
}

// Group deep links reuse the existing section route and a #group-* fragment.
// The target is an existing control/surface, never a new view. Focus is moved
// only after Vue has mounted the section; loaded watcher retries config forms.
let pendingGroupId: string | null = null
let appliedGroupHash = ''

async function focusSettingGroup(groupId: string): Promise<boolean> {
  const group = findSettingGroup(groupId)
  if (!group || group.section !== section.value) return false
  await nextTick()
  const root = panelRef.value
  // ControlSwitch renders conditional roots and therefore does not forward
  // arbitrary data-* attrs; its existing `name` is the stable native anchor.
  const target = root?.querySelector<HTMLElement>(`[data-testid="${group.testId}"]`)
    ?? root?.querySelector<HTMLElement>(`[name="${group.testId}"]`)
    ?? null
  if (!target) return false
  // The indexed element represents the whole group (a row, section, heading,
  // or input). A temporary -1 tab stop lets screen readers announce that group
  // without inserting every search hit into the normal Tab order.
  if (!target.hasAttribute('tabindex') && !target.matches('input, button, select, textarea, a[href]')) {
    target.setAttribute('tabindex', '-1')
  }
  target.focus({ preventScroll: true })
  const reduce = window.matchMedia?.('(prefers-reduced-motion: reduce)').matches
  target.scrollIntoView({ block: 'center', inline: 'nearest', behavior: reduce ? 'auto' : 'smooth' })
  activeGroupId.value = groupId
  return true
}

async function navigateToGroup(sectionId: string, groupId: string, updateRoute: boolean) {
  userNavigated = true
  pendingGroupId = groupId
  setSection(sectionId)
  const hash = `#group-${encodeURIComponent(groupId)}`
  if (updateRoute && (route.params.section !== sectionId || route.hash !== hash)) {
    await router.replace({ path: `/settings/${sectionId}`, hash })
  }
  // `section` 的 watcher 也会在同一刷新周期尝试聚焦；先等它和面板挂载完成，
  // 再由这里做最终聚焦，避免较早的一次 nextTick 把焦点留给搜索结果按钮。
  await nextTick()
  await nextTick()
  if (await focusSettingGroup(groupId)) {
    appliedGroupHash = route.hash || hash
    pendingGroupId = null
  }
}

async function applyGroupHash() {
  const groupId = parseSettingGroupHash(route.hash)
  if (!groupId) return false
  const group = findSettingGroup(groupId)
  if (!group) return false
  if (appliedGroupHash === route.hash && activeGroupId.value === groupId) return true
  if (section.value !== group.section) {
    userNavigated = true
    setSection(group.section)
  }
  pendingGroupId = groupId
  await nextTick()
  if (await focusSettingGroup(groupId)) {
    appliedGroupHash = route.hash
    pendingGroupId = null
    return true
  }
  return false
}

// Resolve the section the route is asking for. Connection works before config
// loads; the auto sentinel waits for readiness; everything else maps the param
// (or the default) straight through.
function applyRouteSection() {
  if (wantsAutoSection.value) {
    if (loaded.value && !userNavigated) selectInitialSection('auto')
    return
  }
  const resolved = sectionFromRouteParam(routeParam.value)
  if (resolved === 'dataMigration') {
    setSection(resolved)
    return
  }
  // A desktopOnly section requested where it is unavailable (e.g. a stale
  // /settings/runtime deep link on web) has no rail entry or panel branch; fall
  // back to the default so the dialog never renders an empty body.
  setSection(visibleSections.value.some(s => s.id === resolved) ? resolved : 'provider')
}

// `#provider-<id>` deep links land on the Provider section with that provider
// preselected and focus on its first unfilled field. Applied once per hash
// value so a later manual provider change is never stomped by a stale hash.
let appliedProviderHash = ''

function applyProviderHash() {
  const providerId = parseProviderHash(route.hash)
  if (!providerId || !loaded.value || section.value !== 'provider') return
  if (appliedProviderHash === route.hash) return
  const panel = providerPanel.value
  if (!panel.runtimeProviders.some((p: { providerId: string }) => p.providerId === providerId)) return
  appliedProviderHash = route.hash
  if (panel.providerSelected !== providerId) {
    // Same path as picking the provider in the <select>: select + reset fields.
    selectProvider(providerId)
    onProviderChange()
  }
  void nextTick(() => focusFirstEmptyProviderInput())
}

// Focus the first empty required input in the freshly-preselected panel;
// rendered inputs don't always carry `required`, so fall back to first-empty.
function focusFirstEmptyProviderInput() {
  const panel = panelRef.value
  if (!panel) return
  const inputs = Array.from(panel.querySelectorAll<HTMLInputElement>(
    'input.control-input:not([disabled]):not([readonly]), textarea.control-input:not([disabled])',
  ))
  const target = inputs.find(input => input.required && !input.value.trim())
    ?? inputs.find(input => !input.value.trim())
  target?.focus()
}

function copyDisplayPath() {
  if (configPath.value) {
    copyConfigPath()
  } else {
    copyCommand(displayConfigPath.value)
  }
}

function sidebarSettingsButton(): HTMLElement | null {
  return document.querySelector<HTMLElement>('.sidebar-foot button[data-icon="settings"]')
}

// A usable focus-restore target: a real element still in the document that is
// neither <body> (the cold-deep-link case, where activeElement was never a
// meaningful invoker) nor inside the dialog itself (which is about to unmount).
function usableInvoker(): HTMLElement | null {
  if (!invokerEl || invokerEl === document.body) return null
  if (!document.contains(invokerEl)) return null
  if (modalRef.value?.contains(invokerEl)) return null
  return invokerEl
}

// Leave the overlay: restore focus first (the route change unmounts us), then
// navigate to the captured return location, or home for a cold deep link.
function navigateAway() {
  // Never route close through bare '/': its redirect re-runs the saved-route
  // logic and could bounce back into Settings. Push the platform default view
  // directly (same breakpoint/platform branch as the '/' redirect in sharedRoutes)
  // so close is a single, predictable, loop-proof exit. `returnTo` is already
  // null for a cold deep link (onMounted rejects any '/settings…' back-entry).
  const fallback = isDesktop || window.matchMedia('(max-width: 768px)').matches ? '/chat' : '/sessions'
  void router.push(returnTo ?? fallback)
}

// The modal's leave transition finished — perform the deferred navigation that
// actually unmounts the overlay. Vue fires this on the next frame even when the
// transition is disabled (reduced motion), so close never stalls.
function onLeaveComplete() {
  if (closing) navigateAway()
}

function closeOverlay(restoreFocus = true) {
  if (closing) return
  closing = true
  // Pointer users already chose their next location by clicking, so forcing
  // focus back to the Settings row leaves a misleading orange keyboard ring.
  // Keyboard-triggered closes still restore focus synchronously.
  if (restoreFocus) {
    const target = usableInvoker() ?? sidebarSettingsButton()
    target?.focus()
  }
  invokerEl = null
  // Flip visibility to play the modal's leave transition; onLeaveComplete then
  // navigates away (which unmounts the route component).
  visible.value = false
}

// This is an intentional modal-to-page transition, not a Settings close/back
// action. Suppress the old invoker restoration while routing, then focus the
// destination heading so keyboard and screen-reader users perceive the change.
async function openAgentConfiguration() {
  if (transferringFocus) return
  transferringFocus = true
  try {
    const failure = await router.push('/agents')
    if (failure) {
      transferringFocus = false
      return
    }
    await nextTick()
    document.getElementById('agents-page-title')?.focus()
  } catch (error) {
    transferringFocus = false
    throw error
  }
}

// Unlike a cold/deep-linked maintenance route (where the modal close button
// deliberately keeps initial focus), an explicit activation inside Advanced
// is an in-dialog view transition. Move context to the newly mounted heading
// after Vue has replaced the panel so keyboard and screen-reader users do not
// remain focused on a control that just left the DOM.
async function openDataMaintenance() {
  selectSection('dataMigration')
  await nextTick()
  panelRef.value?.querySelector<HTMLElement>('[data-testid="data-migration-heading"]')?.focus()
}

// One discard prompt shared by every exit path: requestClose (Escape, the
// close button, backdrop click) and the history-back leave guard below.
function confirmDiscard(): Promise<boolean> {
  return confirm({
    title: t('settings.dialog.discardTitle'),
    body: t('settings.dialog.discardBody'),
    primaryLabel: t('settings.dialog.discardConfirmPrimary'),
    primaryClass: 'btn--danger',
  })
}

// Closes unless a section carries unsaved edits and the user keeps them.
async function requestClose(event?: MouseEvent): Promise<boolean> {
  if (hasPendingSettingsWrite.value) return false
  if (hasSettingsExitDraft.value && !(await confirmDiscard())) return false
  // Keyboard-generated click events have detail 0; real pointer clicks have a
  // positive click count. Preserve focus restoration for keyboard activation.
  closeOverlay(!event || event.detail === 0)
  return true
}

// History traversal (browser Back, a trackpad back-swipe) pops the /settings
// route and unmounts the overlay without passing through requestClose, which
// would silently drop unsaved edits. This router-level guard runs the same
// discard prompt for any navigation that leaves /settings while the dialog is
// mounted; cancelling restores the URL. Registered on the router rather than
// via onBeforeRouteLeave because selectSection's replace swaps the matched
// record between `settings` and `settings-section` while the viewKey-keyed
// component instance survives — a component guard would stay bound to the
// stale record and never fire on the real exit.
const removeLeaveGuard = router.beforeEach(async (to) => {
  if (closing) return true
  if (to.path === '/settings' || to.path.startsWith('/settings/')) return true
  if (hasPendingSettingsWrite.value) return false
  if (!hasSettingsExitDraft.value) return true
  // requestClose already has the prompt up — hold this navigation instead of
  // stacking a second prompt (useConfirm cancels a pending request).
  if (confirmState.value) return false
  return confirmDiscard()
})

function onDocumentKeydown(event: KeyboardEvent) {
  if (event.defaultPrevented) return
  // The confirm modal owns the keyboard while it is open; let it handle Escape
  // so a single keypress cannot both dismiss the prompt and re-open it.
  if (confirmState.value) return
  // Ctrl/⌘+F jumps into the rail filter — the escape hatch for a 22-item rail.
  if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'f') {
    event.preventDefault()
    railSearchRef.value?.focus()
    railSearchRef.value?.select()
    return
  }
  if (event.key === 'Escape') {
    event.preventDefault()
    void requestClose()
    return
  }
  if (event.key !== 'Tab') return
  const rootEl = modalRef.value
  if (!rootEl) return
  const focusables = Array.from(rootEl.querySelectorAll<HTMLElement>(
    'button:not([disabled]), a[href], input:not([disabled]), textarea:not([disabled]), select:not([disabled]), summary, [tabindex]:not([tabindex="-1"])'))
  if (focusables.length === 0) return
  const first = focusables[0]
  const last = focusables[focusables.length - 1]
  const active = document.activeElement as HTMLElement | null
  const inside = !!active && rootEl.contains(active)
  if (event.shiftKey && (!inside || active === first)) {
    event.preventDefault()
    last.focus()
  } else if (!event.shiftKey && (!inside || active === last)) {
    event.preventDefault()
    first.focus()
  }
}

function onViewportChange(event: MediaQueryListEvent) {
  isMobile.value = event.matches
}

// Keep the active section in sync as the route param changes (deep link, Back,
// or a same-overlay section switch). The auto sentinel resolves once readiness
// loads; the loaded watcher below completes that case.
watch(routeParam, () => applyRouteSection())

// A provider deep-link hash can arrive (or change) after mount. (Legacy
// #channel- hashes never reach this dialog: a router guard rewrites them to
// the /channels workspace before the settings route resolves.)
watch(() => route.hash, () => {
  if (parseSettingGroupHash(route.hash)) void applyGroupHash()
  else applyProviderHash()
})

// Whenever the active section changes (rail click, deep link, Back), bring its
// tab into view on the horizontally-scrolling mobile rail.
watch(section, () => {
  scrollActiveTabIntoView()
  resetActivePanelScroll()
  applyProviderHash()
  if (pendingGroupId) void focusSettingGroup(pendingGroupId)
})

// The auto deep link lands on its readiness-derived section once config is
// known, unless the user already navigated during the load.
watch(loaded, (isLoaded) => {
  if (isLoaded && wantsAutoSection.value && !userNavigated) selectInitialSection('auto')
  // Catalog data is required to validate a provider hash, so (re)try now.
  if (isLoaded) {
    applyProviderHash()
    if (pendingGroupId) void focusSettingGroup(pendingGroupId)
  }
})

onMounted(() => {
  // Capture the return location from where we entered the overlay. router.back()
  // is avoided because it cannot be trusted for cold deep links; an explicit
  // push to the stored path (or home) gives a single, predictable exit.
  const from = router.options.history.state.back
  returnTo = typeof from === 'string' && !from.startsWith('/settings') ? from : null
  invokerEl = document.activeElement instanceof HTMLElement ? document.activeElement : null
  applyRouteSection()
  applyProviderHash()
  if (parseSettingGroupHash(route.hash)) void applyGroupHash()
  scrollActiveTabIntoView()
  document.addEventListener('keydown', onDocumentKeydown)
  mq = window.matchMedia('(max-width: 768px)')
  mq.addEventListener('change', onViewportChange)
  nextTick(() => {
    if (!parseSettingGroupHash(route.hash)) closeBtn.value?.focus()
  })
})

onUnmounted(() => {
  setBeforeUnloadAttached(false)
  removeLeaveGuard()
  document.removeEventListener('keydown', onDocumentKeydown)
  mq?.removeEventListener('change', onViewportChange)
  mq = null
  // A route-driven unmount that did not go through closeOverlay (e.g. the user
  // pressed browser Back) still owes focus restoration: the real invoker, or
  // the sidebar Settings button for a cold deep link, never a detached node.
  if (!closing && !transferringFocus) (usableInvoker() ?? sidebarSettingsButton())?.focus()
  invokerEl = null
})
</script>

<style scoped>
.settings-overlay {
  align-items: center;
  background: var(--scrim);
  display: flex;
  inset: 0;
  justify-content: center;
  padding: var(--sp-6);
  position: fixed;
  /* Layer: modal-dialog. Must stay above the globally mounted desktop pet
     (token --layer-pet): at the old numeric 300 the pet danced over the modal
     and swallowed clicks on Save/Discard (e2e settings-modal.spec.ts reproduced
     it 27 times). Guarded by settings-layering.contract.test.ts. */
  z-index: var(--layer-modal);
}

.settings-modal {
  background: var(--bg-surface);
  border: 1px solid var(--border);
  border-radius: var(--radius-modal);
  box-shadow: var(--shadow-xl);
  display: flex;
  flex-direction: column;
  height: min(85vh, 100%);
  overflow: hidden;
  width: min(1200px, 100%);
}

/* Symmetric modal motion: slides up + fades in on open, slides down + fades out
   on close. The close navigation is deferred until this leave finishes (see
   closeOverlay / onLeaveComplete), so unlike the old entrance-only keyframe the
   modal no longer pops out instantly. Tokens: entrance decelerates; the exit is
   a tier faster and accelerates. */
.settings-pop-enter-active {
  transition: opacity var(--dur-base) var(--ease-out),
              transform var(--dur-base) var(--ease-out);
}
.settings-pop-leave-active {
  transition: opacity var(--dur-fast) var(--ease-in),
              transform var(--dur-fast) var(--ease-in);
}
.settings-pop-enter-from {
  opacity: 0;
  transform: translateY(12px);
}
.settings-pop-leave-to {
  opacity: 0;
  transform: translateY(8px);
}

@media (prefers-reduced-motion: reduce) {
  .settings-pop-enter-active,
  .settings-pop-leave-active {
    transition: none;
  }
}

.settings-modal__head {
  align-items: center;
  display: flex;
  flex-shrink: 0;
  gap: var(--sp-3);
  padding: var(--sp-4) var(--sp-4) 0;
}

.settings-modal__title {
  flex: 1;
  font-size: var(--fs-lg);
  font-weight: 700;
  margin: 0;
}

.settings-modal__close {
  border: 0;
  box-shadow: none;
}

.settings-modal__close:focus-visible {
  box-shadow: 0 0 0 1px var(--border-strong);
}

.settings-loading {
  align-items: center;
  display: flex;
  flex: 1;
  flex-direction: column;
  gap: var(--sp-2);
  justify-content: center;
  color: var(--text-muted);
  font-size: var(--fs-sm);
}

.settings-loading strong {
  color: var(--text);
  font-size: var(--fs-md);
}

/* Body: rail + active section */
.settings-body {
  display: flex;
  flex: 1;
  min-height: 0;
  overflow: hidden;
}

.settings-main {
  background: var(--bg-surface);
  display: flex;
  flex: 1;
  flex-direction: column;
  min-width: 0;
  min-height: 0;
}

.settings-rail {
  border-right: 1px solid var(--border);
  display: flex;
  flex-direction: column;
  flex-shrink: 0;
  gap: 2px;
  overflow-y: auto;
  padding: var(--sp-3) var(--sp-2);
  width: 200px;
}

.settings-rail-column {
  display: flex;
  flex-direction: column;
  flex-shrink: 0;
  min-height: 0;
}

/* The search field now sits above the tab list, so the nav must own the
   remaining height itself — otherwise 21+ items overflow without scrolling. */
.settings-rail-column .settings-rail {
  flex: 1;
  min-height: 0;
}

.settings-rail__search {
  align-items: center;
  background: var(--bg-surface);
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  color: var(--text-dim);
  display: flex;
  flex-shrink: 0;
  gap: 6px;
  margin: var(--sp-3) var(--sp-2) 0;
  padding: 0 var(--sp-2);
}

.settings-rail__search:focus-within {
  border-color: var(--border-strong);
}

.settings-rail__search-input {
  background: transparent;
  border: 0;
  color: var(--text);
  flex: 1;
  font-size: var(--fs-sm);
  height: 32px;
  min-width: 0;
  outline: none;
}

.settings-rail__search-input::placeholder {
  color: var(--text-dim);
}

.settings-rail__search-input::-webkit-search-cancel-button {
  display: none;
}

.settings-rail__search-clear {
  align-items: center;
  background: transparent;
  border: 0;
  border-radius: var(--radius-sm);
  color: var(--text-dim);
  cursor: pointer;
  display: inline-flex;
  flex-shrink: 0;
  height: 20px;
  justify-content: center;
  padding: 0;
  width: 20px;
}

.settings-rail__search-clear:hover {
  background: var(--bg-hover);
  color: var(--text);
}

.settings-rail__empty {
  color: var(--text-dim);
  font-size: var(--fs-xs);
  margin: var(--sp-3);
  text-align: center;
}

.settings-search-empty__clear {
  background: transparent;
  border: 0;
  color: var(--accent);
  cursor: pointer;
  font: inherit;
  padding: var(--sp-1) 0 0;
  text-decoration: underline;
}

.settings-search-results {
  border-top: 1px solid var(--border);
  display: flex;
  flex: 1;
  flex-direction: column;
  gap: 2px;
  min-height: 0;
  overflow-y: auto;
  padding: var(--sp-2);
}

.settings-search-result {
  align-items: flex-start;
  background: transparent;
  border: 1px solid transparent;
  border-radius: var(--radius-md);
  color: var(--text);
  cursor: pointer;
  display: flex;
  flex-direction: column;
  gap: 2px;
  padding: var(--sp-2) var(--sp-3);
  text-align: start;
}

.settings-search-result:hover,
.settings-search-result.is-active {
  background: var(--bg-hover);
  border-color: var(--border);
}

.settings-search-result:focus-visible,
.settings-search-return:focus-visible,
.settings-search-empty__clear:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: 2px;
}

.settings-search-result__title {
  font-size: var(--fs-sm);
  font-weight: 600;
}

.settings-search-result__section {
  color: var(--text-muted);
  font-size: var(--fs-2xs);
}

.settings-search-return {
  flex-shrink: 0;
  font-size: var(--fs-xs);
}

.settings-rail__item {
  align-items: center;
  background: transparent;
  border: none;
  border-radius: var(--radius-md);
  color: var(--text-muted);
  cursor: pointer;
  display: flex;
  font-size: var(--fs-sm);
  gap: var(--sp-2);
  padding: var(--sp-2) var(--sp-3);
  text-align: left;
}

.settings-rail__item:hover {
  background: var(--bg-hover);
  color: var(--text);
}

.settings-rail__item.is-active {
  background: var(--bg-elevated);
  box-shadow: inset 2px 0 0 var(--accent);
  color: var(--text);
  font-weight: 600;
}

.settings-rail__label {
  flex: 1;
}

.settings-rail__dot {
  border-radius: 50%;
  flex-shrink: 0;
  height: 7px;
  width: 7px;
}

.settings-rail__dot.is-ok { background: var(--ok); }
.settings-rail__dot.is-warn { background: var(--warn-fill); }
.settings-rail__dot.is-muted { background: var(--text-dim); opacity: 0.5; }

.settings-rail__warn {
  align-items: center;
  color: var(--warn);
  display: inline-flex;
  flex-shrink: 0;
  height: 12px;
  justify-content: center;
  width: 12px;
}

.settings-rail__dirty {
  background: var(--accent);
  border-radius: 50%;
  flex-shrink: 0;
  height: 5px;
  width: 5px;
}

/* Quiet uppercase eyebrow that heads each rail group (see .control-nav-group__label).
   Non-interactive, so it never enters the tab order.
   v3.2 视觉优化：分组眉题增加上间距与分隔线，强化「AI 配置 / 偏好 / 扩展」
   三个信息层级的扫读边界——用户反馈侧边栏项多时分组感弱。 */
.settings-rail__group {
  border-top: 1px solid var(--hairline);
  color: var(--text-dim);
  font-size: var(--fs-2xs);
  font-weight: 600;
  letter-spacing: 0.08em;
  margin: var(--sp-3) 0 var(--sp-1);
  padding: var(--sp-2) var(--sp-3) 0;
  text-transform: uppercase;
}

.settings-rail__group:first-child {
  border-top: 0;
  margin-top: 0;
  padding-top: 0;
}

.settings-panel {
  flex: 1;
  min-width: 0;
  overflow-y: auto;
  padding: var(--sp-4);
}

.settings-panel__interactions {
  border: 0;
  margin: 0;
  min-inline-size: 0;
  padding: 0;
}

/* Dirty bar */
.settings-dirtybar {
  align-items: center;
  background: var(--bg-elevated);
  border-top: 1px solid var(--border);
  display: flex;
  flex-shrink: 0;
  gap: var(--sp-3);
  padding: var(--sp-2) var(--sp-4);
}

.settings-dirtybar__pulse {
  background: var(--accent);
  border-radius: 50%;
  height: 8px;
  width: 8px;
}

.settings-dirtybar__text {
  color: var(--text);
  font-size: var(--fs-sm);
}

.settings-dirtybar__spacer {
  flex: 1;
}

/* Footer */
.settings-foot {
  align-items: center;
  border-top: 1px solid var(--border);
  color: var(--text-dim);
  display: flex;
  flex-shrink: 0;
  flex-wrap: wrap;
  font-size: var(--fs-xs);
  gap: var(--sp-2);
  min-width: 0;
  padding: var(--sp-2) var(--sp-4);
}

.settings-foot__path {
  color: var(--text-muted);
  flex: 1 1 240px;
  font-family: var(--font-mono);
  font-size: var(--fs-xs);
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.settings-foot__copy {
  align-items: center;
  background: transparent;
  border: 1px solid transparent;
  border-radius: var(--radius-sm);
  color: var(--text-muted);
  cursor: pointer;
  display: inline-flex;
  height: 24px;
  justify-content: center;
  width: 24px;
}

.settings-foot__copy:hover {
  background: var(--bg-hover);
  border-color: var(--border);
  color: var(--text);
}

/* Mobile: full screen, horizontal section chips */
@media (max-width: 767.98px) {
  .settings-overlay {
    padding: 0;
  }

  .settings-modal {
    border: none;
    border-radius: 0;
    height: 100%;
    width: 100%;
  }

  .settings-body {
    flex-direction: column;
  }

  .settings-main {
    width: 100%;
  }

  .settings-rail {
    border-bottom: 1px solid var(--border);
    border-right: none;
    flex-direction: row;
    overflow-x: auto;
    overflow-y: hidden;
    padding: var(--sp-2);
    width: 100%;
    /* Signal that the strip scrolls: fade the leading/trailing edges, and snap
       tabs so they don't end mid-cut. (black = opaque in an alpha mask.) */
    scroll-snap-type: x proximity;
    -webkit-mask-image: linear-gradient(to right, transparent 0, black 16px, black calc(100% - 16px), transparent 100%);
    mask-image: linear-gradient(to right, transparent 0, black 16px, black calc(100% - 16px), transparent 100%);
  }

  .settings-rail__item {
    flex-shrink: 0;
    min-height: 44px;
    scroll-snap-align: start;
  }

  /* The horizontal chip strip stays flat — group eyebrows would break the row. */
  .settings-rail__group {
    display: none;
  }

  .settings-panel {
    padding: var(--sp-3);
  }

  .settings-foot {
    align-items: flex-start;
    gap: var(--sp-1) var(--sp-2);
    padding-bottom: max(var(--sp-2), env(safe-area-inset-bottom));
  }

  .settings-foot__text:first-child {
    display: none;
  }

  .settings-foot__path {
    flex-basis: calc(100% - 32px);
  }

  .settings-foot__sep {
    display: none;
  }

  .settings-rail-column {
    border-bottom: 1px solid var(--border);
    width: 100%;
  }

  .settings-rail-column .settings-rail {
    border-bottom: none;
    width: auto;
  }

  .settings-rail__search {
    margin: var(--sp-2) var(--sp-2) 0;
  }

  .settings-rail__empty {
    margin: var(--sp-2);
  }
}
</style>
