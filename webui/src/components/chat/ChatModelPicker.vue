<!-- 输入框旁的模型选择器：云端厂商 / 自定义 / 本地模型 三档。
     为什么需要它：切换模型的入口此前只存在于「设置 → 服务商」，而聊天页是用户最常驻的
     界面；本机实测用户有 5 份 Ollama 档案却只能看到一个，无法在对话中直接切档。
     数据源纪律：单一事实源 = `config.get`（`llm_profile_rows` + `llm`），不另算；
     变更通过 `onboarding.llmProfile.activate` / `models.local.ollama.deploy` 走后端既有路径，
     成功后由 `models.changed` 事件驱动刷新，前端不猜测生效状态。 -->
<template>
  <div
    ref="rootRef"
    class="model-picker"
    :class="{
      'model-picker--compact': variant === 'compact',
      'model-picker--below': panelPlacement === 'below',
    }"
  >
    <button
      type="button"
      class="model-picker__trigger"
      :class="{ 'is-open': open, 'is-readonly': readonly }"
      :title="readonly ? t('chat.modelPicker.readonlyTitle') : triggerTitle"
      :aria-label="readonly ? t('chat.modelPicker.readonlyTitle') : triggerTitle"
      :aria-haspopup="readonly ? undefined : 'dialog'"
      :aria-expanded="readonly ? undefined : (open ? 'true' : 'false')"
      :disabled="!readonly && rpc.state !== 'connected'"
      @click="readonly ? emit('request-edit') : toggle()"
    >
      <span class="model-picker__dot" :class="{ 'model-picker__dot--local': currentIsLocal }" aria-hidden="true" />
      <span class="model-picker__name">{{ currentLabel }}</span>
      <Icon :name="readonly ? 'chevronRight' : 'chevronDown'" :size="12" />
    </button>

    <section
      v-if="open"
      ref="panelRef"
      class="model-picker__panel"
      role="dialog"
      :aria-label="t('chat.modelPicker.title')"
      tabindex="-1"
      @keydown.esc.stop="close"
    >
      <header class="model-picker__head">
        <span>{{ t('chat.modelPicker.title') }}</span>
        <button type="button" class="model-picker__close" :aria-label="t('chat.modelPicker.close')" @click="close">
          <Icon name="x" :size="14" />
        </button>
      </header>

      <p v-if="errorMessage" class="model-picker__error" role="alert">{{ errorMessage }}</p>

      <!-- 配置漂移对账条：models.json 与 config.yaml 不一致时不得静默择一。
           先展示「当前以哪边为准」，字段差异与覆盖动作都必须由用户显式展开/点击。 -->
      <div
        v-if="drift && drift.hasDrift"
        class="model-picker__drift"
        data-testid="model-config-drift"
      >
        <div class="model-picker__drift-head">
          <span class="model-picker__drift-title">{{ t('chat.modelPicker.drift.title') }}</span>
          <button
            type="button"
            class="model-picker__drift-toggle"
            data-testid="drift-expand"
            :aria-expanded="driftOpen ? 'true' : 'false'"
            @click="driftOpen = !driftOpen"
          >
            {{ driftOpen ? t('chat.modelPicker.drift.collapse') : t('chat.modelPicker.drift.expand') }}
          </button>
        </div>
        <p class="model-picker__drift-authority">
          {{ t('chat.modelPicker.drift.authority', { profile: driftProfileLabel }) }}
        </p>
        <p v-if="driftError" class="model-picker__drift-error" role="alert">{{ driftError }}</p>

        <template v-if="driftOpen">
          <p class="model-picker__drift-note">{{ t('chat.modelPicker.drift.note') }}</p>
          <div class="model-picker__drift-table" role="table">
            <div class="model-picker__drift-row model-picker__drift-row--head" role="row">
              <span role="columnheader">{{ t('chat.modelPicker.drift.field') }}</span>
              <span role="columnheader">models.json</span>
              <span role="columnheader">config.yaml</span>
              <span role="columnheader">{{ t('chat.modelPicker.drift.effective') }}</span>
            </div>
            <div
              v-for="row in drift.fields || []"
              :key="row.field"
              class="model-picker__drift-row"
              :data-testid="`drift-field-${row.field}`"
              role="row"
            >
              <span class="model-picker__drift-field" role="cell">{{ driftFieldLabel(row.field) }}</span>
              <span class="model-picker__drift-value" role="cell">{{ row.modelsJson || '—' }}</span>
              <span class="model-picker__drift-value" role="cell">{{ row.configYaml || '—' }}</span>
              <span class="model-picker__drift-value" role="cell">
                {{ row.effective || '—' }}
                <em v-if="row.effectiveSource">
                  {{ t('chat.modelPicker.drift.from', { source: row.effectiveSource }) }}
                </em>
              </span>
            </div>
          </div>
          <div class="model-picker__drift-actions">
            <button
              type="button"
              class="model-picker__drift-action"
              data-testid="drift-use-models"
              :disabled="Boolean(driftBusy)"
              @click="resolveDrift('models_to_config')"
            >
              {{ driftBusy === 'models_to_config' ? t('chat.modelPicker.drift.resolving') : t('chat.modelPicker.drift.useModels') }}
            </button>
            <button
              type="button"
              class="model-picker__drift-action"
              data-testid="drift-use-config"
              :disabled="Boolean(driftBusy)"
              @click="resolveDrift('config_to_models')"
            >
              {{ driftBusy === 'config_to_models' ? t('chat.modelPicker.drift.resolving') : t('chat.modelPicker.drift.useConfig') }}
            </button>
          </div>
        </template>
      </div>

      <div class="model-picker__scroll">
        <template v-for="group in groupOrder" :key="group">
          <template v-if="groups[group].length || group === 'local' || group === 'custom'">
            <p class="model-picker__heading">
              <span>{{ t(`chat.modelPicker.${group}`) }}</span>
              <span class="model-picker__count">{{ t('chat.modelPicker.count', { count: groups[group].length }) }}</span>
              <button
                v-if="group === 'local'"
                type="button"
                class="model-picker__refresh"
                :disabled="Boolean(busy) || localLoading"
                @click="loadLocal"
              >
                {{ localLoading ? t('chat.modelPicker.refreshingLocal') : t('chat.modelPicker.refreshLocal') }}
              </button>
              <!-- 自定义档此前永远是空列表且无入口：用户看得见「自定义」却无法添加。
                   这里给出与云端/本地对称的添加入口。 -->
              <button
                v-else-if="group === 'custom'"
                type="button"
                class="model-picker__refresh"
                :disabled="Boolean(busy)"
                @click="toggleCustomForm"
              >
                {{ addingCustom ? t('chat.modelPicker.customCancel') : t('chat.modelPicker.addCustom') }}
              </button>
            </p>

            <form
              v-if="group === 'custom' && addingCustom"
              class="model-picker__form"
              @submit.prevent="submitCustom"
            >
              <input
                v-model="customDraft.label"
                class="model-picker__input"
                type="text"
                autocomplete="off"
                :placeholder="t('chat.modelPicker.customLabel')"
              >
              <input
                v-model="customDraft.baseUrl"
                class="model-picker__input"
                type="url"
                autocomplete="off"
                spellcheck="false"
                :placeholder="t('chat.modelPicker.customBaseUrl')"
              >
              <input
                v-model="customDraft.model"
                class="model-picker__input"
                type="text"
                autocomplete="off"
                spellcheck="false"
                :placeholder="t('chat.modelPicker.customModel')"
              >
              <input
                v-model="customDraft.apiKey"
                class="model-picker__input"
                type="password"
                autocomplete="off"
                :placeholder="t('chat.modelPicker.customApiKey')"
              >
              <!-- 协议必须在这里可选：自建端点既有 OpenAI /chat/completions，
                   也有只提供 Responses 的网关，还有 Anthropic Messages 兼容端点。
                   缺了这一项，Anthropic 端点在执行侧会被当成 OpenAI 协议发请求。 -->
              <label class="model-picker__field">
                <span class="model-picker__field-label">{{ t('chat.modelPicker.customProtocol') }}</span>
                <select v-model="customDraft.protocol" class="model-picker__input">
                  <option value="chat">{{ t('chat.modelPicker.customProtocolChat') }}</option>
                  <option value="responses">{{ t('chat.modelPicker.customProtocolResponses') }}</option>
                  <option value="anthropic">{{ t('chat.modelPicker.customProtocolAnthropic') }}</option>
                </select>
              </label>
              <button type="submit" class="model-picker__submit" :disabled="Boolean(busy)">
                {{ busy === 'custom' ? t('chat.modelPicker.activating') : t('chat.modelPicker.customSubmit') }}
              </button>
            </form>

            <div
              v-for="row in groups[group]"
              :key="row.id"
              class="model-picker__row-wrap"
              @mouseenter="hoverRow(row, $event)"
              @mouseleave="scheduleUnhover"
              @focusin="hoverRow(row, $event)"
              @focusout="scheduleUnhover"
            >
              <button
                type="button"
                class="model-picker__row"
                :class="{ 'is-active': row.active, 'is-deprecated': isDeprecated(row) }"
                :disabled="Boolean(busy) || isDeprecated(row)"
                :title="isDeprecated(row) ? deprecatedTitle(row) : undefined"
                @click="activate(row)"
              >
                <span class="model-picker__row-main">
                  <span class="model-picker__row-label">{{ row.label || row.model }}</span>
                  <span class="model-picker__row-meta">{{ row.provider }} · {{ row.model }}</span>
                  <!-- 已下线档案不能只是「点不动」：必须就地说明原因与替代路径。 -->
                  <span v-if="isDeprecated(row)" class="model-picker__row-note" role="note">
                    {{ deprecatedText(row) }}
                  </span>
                </span>
                <!-- 行内能力概览：三个固定槽位（模态 / 1M / 思考档），方便横向比较。 -->
                <span class="model-picker__caps" :aria-label="t('chat.modelPicker.caps.aria')">
                  <span class="model-picker__caps-modality" aria-hidden="true">
                    <Icon
                      v-for="mark in modalityMarks(row)"
                      :key="mark.key"
                      :name="mark.icon"
                      :size="12"
                      class="model-picker__caps-mod"
                      :class="`is-${mark.state}`"
                    />
                  </span>
                  <span class="model-picker__caps-pill" :class="oneMPillClass(row)" :title="oneMPillTitle(row)">1M</span>
                  <span class="model-picker__caps-effort" :class="{ 'is-on': effortShort(row) !== '—' }">
                    {{ effortShort(row) }}
                  </span>
                </span>
                <span v-if="busy === row.id" class="model-picker__row-busy">{{ t('chat.modelPicker.activating') }}</span>
                <Icon v-else-if="row.active" name="check" :size="14" />
              </button>
            </div>

            <p v-if="group === 'local' && !groups.local.length" class="model-picker__empty">
              {{ t('chat.modelPicker.empty') }}
            </p>
            <p v-if="group === 'local' && localLive.length" class="model-picker__heading model-picker__heading--sub">
              {{ t('chat.modelPicker.refreshLocal') }}
            </p>
            <button
              v-for="m in localLive"
              :key="'live:' + m.name"
              type="button"
              class="model-picker__row model-picker__row--live"
              :disabled="Boolean(busy)"
              @click="deployLocal(m)"
            >
              <span class="model-picker__row-main">
                <span class="model-picker__row-label">{{ m.name }}</span>
                <span class="model-picker__row-meta">{{ formatSize(m.size) }}</span>
              </span>
              <span v-if="busy === 'live:' + m.name" class="model-picker__row-busy">{{ t('chat.modelPicker.activating') }}</span>
            </button>
            <p v-if="group === 'local'" class="model-picker__hint">{{ t('chat.modelPicker.localHint') }}</p>
          </template>
        </template>
      </div>
    </section>

    <!-- 悬停能力卡：Teleport 到 body，避免被面板 overflow 裁剪；
         三块内容（上下文 / 思考强度 / 模态）与行内概览同源。 -->
    <Teleport to="body">
      <section
        v-if="open && hoveredRow"
        ref="cardRef"
        class="model-picker__card"
        :class="{ 'is-up': cardOpenUp }"
        :style="cardStyle"
        role="group"
        :aria-label="t('chat.modelPicker.caps.cardAria', { model: hoveredRow.label || hoveredRow.model })"
        @mouseenter="cancelUnhover"
        @mouseleave="scheduleUnhover"
        @focusin="cancelUnhover"
        @focusout="scheduleUnhover"
      >
        <header class="model-picker__card-head">
          <span class="model-picker__card-title">{{ hoveredRow.label || hoveredRow.model }}</span>
          <span class="model-picker__card-sub">{{ hoveredRow.provider }} · {{ hoveredRow.model }}</span>
        </header>

        <!-- 上下文：窗口大小 + 1M 是否可用；可用未开时药丸可直接拨。 -->
        <section class="model-picker__card-block">
          <h5 class="model-picker__card-label">{{ t('chat.modelPicker.caps.contextTitle') }}</h5>
          <div class="model-picker__card-row">
            <button
              v-if="contextState(hoveredRow) === 'supported' && canExpand(hoveredRow)"
              type="button"
              class="model-picker__caps-pill model-picker__caps-pill--action"
              :class="{ 'is-lit': oneMOpen(hoveredRow), 'is-busy': windowBusy }"
              :disabled="!rowActive(hoveredRow) || !sessionKey || windowBusy"
              :title="windowActionTitle(hoveredRow)"
              @click.stop="toggleWindow(hoveredRow)"
            >{{ oneMOpen(hoveredRow) ? t('chat.modelPicker.caps.oneMOn') : t('chat.modelPicker.caps.oneMOff') }}</button>
            <span v-else class="model-picker__caps-pill" :class="oneMPillClass(hoveredRow)">
              {{ contextState(hoveredRow) === 'supported' ? t('chat.modelPicker.caps.oneMOn') : '1M' }}
            </span>
            <span class="model-picker__card-value">{{ contextWindowText(hoveredRow) }}</span>
          </div>
          <p class="model-picker__card-note">{{ contextReason(hoveredRow) }}</p>
          <!-- 1M 走 sessions.patch，属会话级覆盖：不写明，换会话消失会被当成故障。 -->
          <p
            v-if="contextState(hoveredRow) === 'supported'"
            class="model-picker__card-note model-picker__card-note--session"
          >{{ t('chat.modelPicker.caps.oneMSessionOnly') }}</p>
          <p class="model-picker__card-note model-picker__card-note--basis">{{ contextBasis(hoveredRow) }}</p>
        </section>

        <!-- 思考强度：支持档位可直接点选；切换后输入框强度条同步亮起。 -->
        <section class="model-picker__card-block">
          <h5 class="model-picker__card-label">{{ t('chat.modelPicker.caps.thinkingTitle') }}</h5>
          <div v-if="thinkingLevels(hoveredRow).length" class="model-picker__efforts">
            <button
              v-for="level in thinkingLevels(hoveredRow)"
              :key="level"
              type="button"
              class="model-picker__effort-chip"
              :class="{ 'is-current': rowActive(hoveredRow) && effort === level }"
              :disabled="Boolean(busy)"
              :title="t(EFFORT_META[level].hintKey)"
              @click.stop="pickEffort(hoveredRow, level)"
            >{{ effortShortLabel(level) }}</button>
          </div>
          <p v-else class="model-picker__card-note">{{ thinkingEmptyText(hoveredRow) }}</p>
          <p v-if="rowActive(hoveredRow) && thinkingLevels(hoveredRow).length" class="model-picker__card-note">
            {{ effortOriginText }}
          </p>
          <p class="model-picker__card-note model-picker__card-note--basis">{{ thinkingBasis(hoveredRow) }}</p>
        </section>

        <!-- 模态：输入 / 输出分开列，缺的标灰并写原因。 -->
        <section class="model-picker__card-block">
          <h5 class="model-picker__card-label">{{ t('chat.modelPicker.caps.modalityTitle') }}</h5>
          <div class="model-picker__modality-row">
            <span class="model-picker__modality-axis">{{ t('chat.modelPicker.caps.modalInputs') }}</span>
            <span
              v-for="item in modalityItems(hoveredRow, 'input')"
              :key="item.key"
              class="model-picker__modality"
              :class="`is-${item.state}`"
              :title="item.reason"
            >
              <Icon :name="item.icon" :size="12" />
              <span>{{ item.label }}</span>
            </span>
          </div>
          <div class="model-picker__modality-row">
            <span class="model-picker__modality-axis">{{ t('chat.modelPicker.caps.modalOutputs') }}</span>
            <span
              v-for="item in modalityItems(hoveredRow, 'output')"
              :key="item.key"
              class="model-picker__modality"
              :class="`is-${item.state}`"
              :title="item.reason"
            >
              <Icon :name="item.icon" :size="12" />
              <span>{{ item.label }}</span>
            </span>
          </div>
          <!-- 「未声明」才需要解释；已声明且全列清楚的模型不再挂这行噪声。 -->
          <p v-if="modalityHasUnknown(hoveredRow)" class="model-picker__card-note">
            {{ hasProfile(hoveredRow) ? t('chat.modelPicker.caps.modalUnknownNote') : t('chat.modelPicker.caps.modalNoProfile') }}
          </p>
        </section>
      </section>
    </Teleport>
  </div>
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import { useLlmProfiles, type LlmProfileRow } from '@/composables/useLlmProfiles'
import { useRpcStore } from '@/stores/rpc'
import { EFFORT_LEVELS, EFFORT_META, type EffortLevel } from '@/types/effort'
import {
  supportsContextExpansion,
  supportsEffort,
  type ModelCapabilityContract,
} from '@/types/modelCapability'
import type { ComposerEffortOrigin } from '@/composables/chat/composerEffortState'
import type { ContextStatus } from '@/composables/chat/useChatUsageWidget'

type Group = 'cloud' | 'custom' | 'local'

/** `models.profiles.list` 回传的能力片段（多模态声明与生效值分开）。 */
interface ProfileCapabilityFlags {
  declared?: boolean
  text?: boolean
  image_input?: boolean
  image_output?: boolean
  video_output?: boolean
  audio_input?: boolean
  audio_output?: boolean
  /** 便于按模态 key 动态取值；未知字段一律视为未声明。 */
  [flag: string]: boolean | undefined
}

interface AccessProfileCaps {
  id: string
  capabilities?: ProfileCapabilityFlags
  effectiveCapabilities?: ProfileCapabilityFlags
  capability?: ModelCapabilityContract
}

interface ModalityMark {
  key: string
  icon: 'fileText' | 'image' | 'video' | 'volume'
  state: 'on' | 'off' | 'unknown'
}

interface ModalityItem {
  key: string
  icon: ModalityMark['icon']
  label: string
  state: 'on' | 'auto' | 'off' | 'unknown'
  reason: string
}

const ONE_MILLION = 1_000_000

interface OllamaLiveModel {
  name: string
  size?: number
}

interface OllamaLiveResult {
  ok?: boolean
  online?: boolean
  base_url?: string
  models?: OllamaLiveModel[]
  error?: string
}

/** `models.config_drift` 的单字段对账行；三列值必须原样展示，前端不合并。 */
interface ConfigDriftField {
  field: string
  modelsJson?: string | null
  configYaml?: string | null
  effective?: string | null
  effectiveSource?: string | null
}

interface ConfigDrift {
  ok?: boolean
  hasDrift?: boolean
  authority?: string
  active?: { id?: string; label?: string } | null
  fields?: ConfigDriftField[]
}

const { t } = useI18n()
const rpc = useRpcStore()
const { rows, active, load } = useLlmProfiles()

const props = withDefaults(defineProps<{
  /** `compact` 只收紧触发器外观，供落地页 hero 等非输入框位置内联使用。 */
  variant?: 'default' | 'compact'
  /** 面板默认向上展开（输入框贴着窗口底部）；落地页在中上部时必须向下。 */
  panelPlacement?: 'above' | 'below'
  /** 当前思考档位：能力卡据此高亮，点选后与输入框强度条共用同一状态。 */
  effort?: EffortLevel
  /** 档位来源：用户选择 / 自动升档 / 默认值。 */
  effortOrigin?: ComposerEffortOrigin
  /** 当前会话 key；缺失（落地页新会话）时 1M 只展示不可拨。 */
  sessionKey?: string
  /** `usage.status` 的 contextStatus：判定 1M 是否已开。 */
  contextStatus?: ContextStatus | null
  /** 窗口写入中：避免重复点击。 */
  contextWindowBusy?: boolean
  /** 上一轮真实注入的思考字段；排查「开了没效果」的唯一线索。 */
  effortWireHint?: string
  /**
   * 只读入口：不打开面板，只发出 `request-edit` 让父级定位到唯一可写入口。
   * 对话页模型事实源只有输入框右侧这一处；顶栏/落地页 compact 只做回显。
   */
  readonly?: boolean
}>(), {
  variant: 'default',
  panelPlacement: 'above',
  effort: 'normal',
  effortOrigin: 'unset',
  sessionKey: '',
  contextStatus: null,
  contextWindowBusy: false,
  effortWireHint: '',
  readonly: false,
})

const emit = defineEmits<{
  'set-effort': [level: EffortLevel]
  'activate-window': [tokens: number]
  'request-edit': []
}>()

const open = ref(false)
const busy = ref('')
const errorMessage = ref('')
const rootRef = ref<HTMLElement | null>(null)
const panelRef = ref<HTMLElement | null>(null)
const cardRef = ref<HTMLElement | null>(null)
const localLoading = ref(false)
const localLive = ref<OllamaLiveModel[]>([])
const addingCustom = ref(false)
/** 漂移对账：只有后端回 hasDrift=true 才渲染；resolve 只能由用户显式点击触发。 */
const drift = ref<ConfigDrift | null>(null)
const driftOpen = ref(false)
const driftBusy = ref('')
const driftError = ref('')
/** `models.profiles.list` 的多模态能力（config.get 的行只带 context/thinking/cache）。 */
const profileCaps = ref<Record<string, AccessProfileCaps>>({})
const hoveredRow = ref<LlmProfileRow | null>(null)
const hoveredEl = ref<HTMLElement | null>(null)
const cardOpenUp = ref(false)
const cardStyle = ref<Record<string, string>>({})
let unhoverTimer: ReturnType<typeof setTimeout> | null = null
type CustomProtocol = 'chat' | 'responses' | 'anthropic'
const customDraft = ref({ label: '', baseUrl: '', model: '', apiKey: '', protocol: 'chat' as CustomProtocol })

const groupOrder: Group[] = ['cloud', 'custom', 'local']

/** 已下线档案由内核种子标注（只读字段），前端不自行推断模型名。 */
function isDeprecated(row: LlmProfileRow): boolean {
  return Boolean(row.deprecated)
}

function deprecatedText(row: LlmProfileRow): string {
  const since = row.deprecated?.since
  return since
    ? t('chat.modelPicker.deprecatedSince', { date: since })
    : t('chat.modelPicker.deprecated')
}

function deprecatedTitle(row: LlmProfileRow): string {
  const note = row.deprecated?.note
  return note ? `${deprecatedText(row)} · ${note}` : deprecatedText(row)
}

/** 档案分档：`kind` 是唯一权威；旧网关缺 kind 时按 provider / 回环地址推断（与后端同语义）。 */
function kindOf(row: LlmProfileRow): Group {
  const kind = String(row.kind || '').toLowerCase()
  if (kind === 'cloud' || kind === 'custom' || kind === 'local') return kind
  const provider = String(row.provider || '').toLowerCase()
  const baseUrl = String(row.base_url || '').toLowerCase()
  if (provider === 'ollama' || /localhost|127\.0\.0\.1|\[::1\]/.test(baseUrl)) return 'local'
  return 'cloud'
}

const groups = computed<Record<Group, LlmProfileRow[]>>(() => {
  const buckets: Record<Group, LlmProfileRow[]> = { cloud: [], custom: [], local: [] }
  for (const row of rows.value) buckets[kindOf(row)].push(row)
  return buckets
})

const windowBusy = computed(() => props.contextWindowBusy)

const driftProfileLabel = computed(() => {
  const active = drift.value?.active
  return active?.label || active?.id || '—'
})

function driftFieldLabel(field: string): string {
  const key = `chat.modelPicker.drift.fields.${field}`
  const label = t(key)
  return label === key ? field : label
}

/** 旧内核没有漂移 RPC：保持静默，不阻断模型切换。 */
function canCallDrift(): boolean {
  if (typeof rpc.supportsMethod !== 'function') return true
  return rpc.methods?.length ? rpc.supportsMethod('models.config_drift') : true
}

async function loadDrift(): Promise<void> {
  if (!canCallDrift()) return
  driftError.value = ''
  try {
    const res = await rpc.call<ConfigDrift>('models.config_drift')
    if (!res || res.ok === false || res.hasDrift !== true) {
      drift.value = null
      driftOpen.value = false
      return
    }
    drift.value = res
  } catch (error) {
    drift.value = null
    driftOpen.value = false
    // 读取失败不能伪装成「无漂移」：展开态已经关闭，错误写在面板内供排查。
    driftError.value = `${t('chat.modelPicker.drift.loadFailed')}: ${error instanceof Error ? error.message : String(error)}`
  }
}

async function resolveDrift(direction: 'models_to_config' | 'config_to_models'): Promise<void> {
  if (driftBusy.value) return
  driftBusy.value = direction
  driftError.value = ''
  try {
    const res = await rpc.call<{ ok?: boolean; error?: string; drift?: ConfigDrift }>(
      'models.config_drift.resolve',
      { direction },
    )
    if (!res || res.ok === false) {
      driftError.value = `${t('chat.modelPicker.drift.resolveFailed')}: ${res?.error || direction}`
      return
    }
    // 以后端回传的真实结果为准；没带回 drift 时重新读一次，不自行推断已同步。
    if (res.drift) {
      drift.value = res.drift.hasDrift === true ? res.drift : null
      driftOpen.value = res.drift.hasDrift === true && driftOpen.value
    } else {
      await loadDrift()
    }
    if (!drift.value) driftOpen.value = false
  } catch (error) {
    driftError.value = `${t('chat.modelPicker.drift.resolveFailed')}: ${error instanceof Error ? error.message : String(error)}`
  } finally {
    driftBusy.value = ''
  }
}

/**
 * 多模态能力：`config.get.llm_profile_rows` 只带 context/thinking/cache，
 * 声明与生效的多模态标志只由 `models.profiles.list` 回传（两份能力字段的
 * 唯一来源）。按档案 id 与行对齐，不另建事实源。
 */
async function loadProfileCaps(): Promise<void> {
  const canCall = typeof rpc.supportsMethod === 'function'
    ? (rpc.methods?.length ? rpc.supportsMethod('models.profiles.list') : true)
    : true
  if (!canCall) return
  try {
    const res = await rpc.call<{ ok?: boolean; profiles?: AccessProfileCaps[] }>('models.profiles.list')
    if (res?.ok === false) return
    const map: Record<string, AccessProfileCaps> = {}
    for (const profile of res?.profiles || []) {
      if (profile && typeof profile.id === 'string') map[profile.id] = profile
    }
    profileCaps.value = map
  } catch (error) {
    // 旧内核没有该 RPC：能力卡保持「未声明」，不阻断切换。留痕供诊断。
    console.warn('[chat-model-picker] models.profiles.list 不可用，能力卡按未声明处理', error)
  }
}

function hasProfile(row: LlmProfileRow): boolean {
  return Boolean(profileCaps.value[row.id])
}

function capabilityOf(row: LlmProfileRow): ModelCapabilityContract | null {
  return row.capability ?? profileCaps.value[row.id]?.capability ?? null
}

function rowActive(row: LlmProfileRow): boolean {
  return Boolean(row.active)
}

function formatWindow(tokens: number): string {
  if (!tokens || tokens <= 0) return '—'
  if (tokens >= ONE_MILLION) {
    const millions = tokens / ONE_MILLION
    return `${Number.isInteger(millions) ? millions : millions.toFixed(1)}M`
  }
  return `${Math.round(tokens / 1000)}K`
}

function contextMax(row: LlmProfileRow): number {
  return Number(capabilityOf(row)?.context?.max_tokens) || 0
}

function contextDefault(row: LlmProfileRow): number {
  return Number(capabilityOf(row)?.context?.default_tokens) || 0
}

function canExpand(row: LlmProfileRow): boolean {
  return supportsContextExpansion(capabilityOf(row))
}

function contextState(row: LlmProfileRow): 'supported' | 'unsupported' | 'undeclared' {
  const capability = capabilityOf(row)
  const max = contextMax(row)
  if (!capability || max <= 0) return 'undeclared'
  return max >= ONE_MILLION ? 'supported' : 'unsupported'
}

function currentWindowTokens(): number {
  const status = props.contextStatus as Record<string, unknown> | null
  const raw = status?.contextWindowTokens ?? status?.context_window_tokens ?? 0
  const value = Number(raw)
  return Number.isFinite(value) ? value : 0
}

/** 1M 是否已开：只有当前模型才读本会话真实窗口，避免把别的模型的窗口算到它头上。 */
function oneMOpen(row: LlmProfileRow): boolean {
  if (contextState(row) !== 'supported') return false
  if (!canExpand(row)) return true
  if (!rowActive(row)) {
    const expanded = (capabilityOf(row)?.context as { expanded?: boolean } | undefined)?.expanded
    return expanded === true
  }
  const window = currentWindowTokens()
  if (window > 0) return window >= ONE_MILLION
  const expanded = (capabilityOf(row)?.context as { expanded?: boolean } | undefined)?.expanded
  return expanded === true
}

function oneMPillClass(row: LlmProfileRow): string {
  const state = contextState(row)
  if (state === 'undeclared') return 'is-undeclared'
  if (state === 'unsupported') return 'is-na'
  return oneMOpen(row) ? 'is-on' : 'is-off'
}

/** 行内药丸 tooltip：能用 1M 时一律写明「仅当前会话生效」，不可用时直接给原因。 */
function oneMPillTitle(row: LlmProfileRow): string {
  if (contextState(row) !== 'supported') return contextReason(row)
  return oneMOpen(row)
    ? t('chat.modelPicker.caps.oneMSessionOnly')
    : `${t('chat.modelPicker.caps.oneMReady')} ${t('chat.modelPicker.caps.oneMSessionOnly')}`
}

function contextWindowText(row: LlmProfileRow): string {
  const max = contextMax(row)
  return max > 0
    ? t('chat.modelPicker.caps.windowValue', { window: formatWindow(max) })
    : t('chat.modelPicker.caps.modalUnknown')
}

function contextReason(row: LlmProfileRow): string {
  const state = contextState(row)
  if (state === 'unsupported') {
    return t('chat.modelPicker.caps.oneMUnsupported', { window: formatWindow(contextMax(row)) })
  }
  if (state === 'undeclared') return t('chat.modelPicker.caps.oneMUndeclared')
  if (!rowActive(row)) return t('chat.modelPicker.caps.oneMNeedModel')
  if (!props.sessionKey) return t('chat.modelPicker.caps.oneMNeedSession')
  return oneMOpen(row)
    ? t('chat.modelPicker.caps.oneMOpened')
    : t('chat.modelPicker.caps.oneMReady')
}

/** 露出依据：1M 是原生窗口，还是靠 header / 请求字段 / 别名才打开。 */
function contextBasis(row: LlmProfileRow): string {
  const activation = capabilityOf(row)?.context?.activation
  if (!activation) return ''
  switch (activation.kind) {
    case 'automatic':
      return t('chat.modelPicker.caps.ctxNative')
    case 'header':
      return t('chat.modelPicker.caps.ctxHeader', { name: activation.name })
    case 'request_field':
      return t('chat.modelPicker.caps.ctxField', { name: activation.name })
    case 'model_alias':
      return t('chat.modelPicker.caps.ctxAlias', { model: activation.model })
    default:
      return ''
  }
}

function windowActionTitle(row: LlmProfileRow): string {
  if (windowBusy.value) return t('chat.modelPicker.caps.windowBusy')
  if (!rowActive(row)) return t('chat.modelPicker.caps.oneMNeedModel')
  if (!props.sessionKey) return t('chat.modelPicker.caps.oneMNeedSession')
  if (!canExpand(row)) return t('chat.modelPicker.caps.ctxNative')
  const sessionOnly = t('chat.modelPicker.caps.oneMSessionOnly')
  if (oneMOpen(row)) {
    return `${t('chat.modelPicker.caps.oneMToggleOff', { window: formatWindow(contextDefault(row) || contextMax(row)) })} · ${sessionOnly}`
  }
  return `${t('chat.modelPicker.caps.oneMToggleOn', { window: formatWindow(contextMax(row)) })} · ${sessionOnly}`
}

function toggleWindow(row: LlmProfileRow): void {
  if (!rowActive(row) || !props.sessionKey || windowBusy.value || !canExpand(row)) return
  const max = contextMax(row)
  const fallback = contextDefault(row) || max
  emit('activate-window', oneMOpen(row) ? fallback : max)
}

/** 该模型支持（已声明）的思考档；protocol=disabled 时为空。 */
function thinkingLevels(row: LlmProfileRow): EffortLevel[] {
  const capability = capabilityOf(row)
  if (!capability || capability.thinking?.protocol === 'disabled') return []
  return EFFORT_LEVELS.filter(level => supportsEffort(capability, level))
}

function thinkingEmptyText(row: LlmProfileRow): string {
  const capability = capabilityOf(row)
  if (!capability) return t('chat.modelPicker.caps.thinkingUndeclared')
  if (capability.thinking?.protocol === 'disabled') return t('chat.modelPicker.caps.thinkingDisabled')
  return t('chat.modelPicker.caps.thinkingEmpty')
}

function effortShortLabel(level: EffortLevel): string {
  return t(`chat.modelPicker.caps.effortShort.${level}`)
}

/** 行内缩写：当前模型显示当前档，其余模型显示它支持的最高档。 */
function effortShort(row: LlmProfileRow): string {
  const levels = thinkingLevels(row)
  if (!levels.length) return '—'
  if (rowActive(row) && supportsEffort(capabilityOf(row), props.effort)) {
    return effortShortLabel(props.effort)
  }
  return effortShortLabel(levels[levels.length - 1])
}

const effortOriginText = computed(() => {
  switch (props.effortOrigin) {
    case 'user':
      return t('chat.modelPicker.caps.originUser')
    case 'normalized':
      return t('chat.modelPicker.caps.originAuto')
    case 'legacy':
      return t('chat.modelPicker.caps.originLegacy')
    default:
      return t('chat.modelPicker.caps.originDefault')
  }
})

/** 露出依据：档位最终走 reasoning_effort 还是 thinking.budget_tokens。 */
function thinkingBasis(row: LlmProfileRow): string {
  if (rowActive(row) && props.effortWireHint) return props.effortWireHint
  const protocol = capabilityOf(row)?.thinking?.protocol
  switch (protocol) {
    case 'reasoning_effort':
      return t('chat.modelPicker.caps.wireReasoningEffort')
    case 'responses_reasoning':
      return t('chat.modelPicker.caps.wireResponses')
    case 'anthropic_thinking':
      return t('chat.modelPicker.caps.wireAnthropic')
    case 'qwen_thinking':
      return t('chat.modelPicker.caps.wireQwen')
    case 'glm_thinking':
      return t('chat.modelPicker.caps.wireGlm')
    default:
      return ''
  }
}

/** 卡片里点档位：未激活的模型先切过去，再把档位交给输入框强度条（同一状态）。 */
async function pickEffort(row: LlmProfileRow, level: EffortLevel): Promise<void> {
  if (busy.value) return
  const ready = rowActive(row) ? true : await activate(row, true)
  if (!ready) return
  // 激活会重拉 rows，旧行对象不带 active；用新行刷新悬停卡，档位条才会立刻高亮。
  const fresh = rows.value.find(candidate => candidate.id === row.id)
  if (fresh && hoveredRow.value?.id === row.id) hoveredRow.value = fresh
  emit('set-effort', level)
}

function modalityState(row: LlmProfileRow, key: string): 'on' | 'auto' | 'off' | 'unknown' {
  const profile = profileCaps.value[row.id]
  if (!profile) return 'unknown'
  const declared = Boolean(profile.capabilities?.declared)
  const declaredOn = Boolean(profile.capabilities?.[key])
  const effectiveOn = Boolean(profile.effectiveCapabilities?.[key])
  if (effectiveOn) return declared && declaredOn ? 'on' : 'auto'
  return declared ? 'off' : 'unknown'
}

function modalityReason(state: 'on' | 'auto' | 'off' | 'unknown'): string {
  switch (state) {
    case 'on':
      return t('chat.modelPicker.caps.modalOn')
    case 'auto':
      return t('chat.modelPicker.caps.modalAuto')
    case 'off':
      return t('chat.modelPicker.caps.modalOff')
    default:
      return t('chat.modelPicker.caps.modalUnknownNote')
  }
}

function modalityItems(row: LlmProfileRow, direction: 'input' | 'output'): ModalityItem[] {
  const defs = direction === 'input'
    ? [
        { key: 'text', icon: 'fileText' as const, label: t('chat.modelPicker.caps.modalText') },
        { key: 'image_input', icon: 'image' as const, label: t('chat.modelPicker.caps.modalImage') },
        { key: 'audio_input', icon: 'volume' as const, label: t('chat.modelPicker.caps.modalAudio') },
      ]
    : [
        { key: 'text', icon: 'fileText' as const, label: t('chat.modelPicker.caps.modalText') },
        { key: 'image_output', icon: 'image' as const, label: t('chat.modelPicker.caps.modalImage') },
        { key: 'video_output', icon: 'video' as const, label: t('chat.modelPicker.caps.modalVideo') },
        { key: 'audio_output', icon: 'volume' as const, label: t('chat.modelPicker.caps.modalAudio') },
      ]
  return defs.map(item => {
    const state = modalityState(row, item.key)
    return { ...item, state, reason: modalityReason(state) }
  })
}

/** 悬停卡尾部说明只在存在「未声明」项时出现；全声明清楚时不打扰。 */
function modalityHasUnknown(row: LlmProfileRow): boolean {
  return [...modalityItems(row, 'input'), ...modalityItems(row, 'output')]
    .some(item => item.state === 'unknown')
}

/** 行内四个固定图标：文 / 图 / 视 / 音；未知与不支持必须能区分。 */
function modalityMarks(row: LlmProfileRow): ModalityMark[] {
  const effective = profileCaps.value[row.id]?.effectiveCapabilities
  const has = (key: string): boolean => Boolean(effective?.[key])
  return [
    { key: 'text', icon: 'fileText', state: effective ? (effective.text === false ? 'off' : 'on') : 'unknown' },
    { key: 'image', icon: 'image', state: effective ? (has('image_input') || has('image_output') ? 'on' : 'off') : 'unknown' },
    { key: 'video', icon: 'video', state: effective ? (has('video_output') ? 'on' : 'off') : 'unknown' },
    { key: 'audio', icon: 'volume', state: effective ? (has('audio_input') || has('audio_output') ? 'on' : 'off') : 'unknown' },
  ]
}

/* ── 悬停卡定位（Teleport 到 body，固定定位，避免被面板滚动容器裁剪） ── */

function hoverRow(row: LlmProfileRow, event: Event): void {
  if (props.readonly) return
  cancelUnhover()
  const el = event.currentTarget as HTMLElement | null
  if (!el) return
  hoveredRow.value = row
  hoveredEl.value = el
  positionCard(el)
}

function positionCard(el: HTMLElement): void {
  if (typeof window === 'undefined') return
  const rect = el.getBoundingClientRect()
  const width = Math.min(360, window.innerWidth - 24)
  const openUp = window.innerHeight - rect.bottom < 340
  let left = rect.left
  if (left + width + 12 > window.innerWidth) left = window.innerWidth - width - 12
  left = Math.max(12, left)
  cardOpenUp.value = openUp
  cardStyle.value = {
    left: `${left}px`,
    top: openUp ? `${rect.top - 6}px` : `${rect.bottom + 6}px`,
    width: `${width}px`,
  }
}

function cancelUnhover(): void {
  if (unhoverTimer) {
    clearTimeout(unhoverTimer)
    unhoverTimer = null
  }
}

function scheduleUnhover(): void {
  cancelUnhover()
  unhoverTimer = setTimeout(() => {
    hoveredRow.value = null
    hoveredEl.value = null
    unhoverTimer = null
  }, 140)
}

function clearHover(): void {
  cancelUnhover()
  hoveredRow.value = null
  hoveredEl.value = null
}

function onViewportChange(): void {
  if (hoveredEl.value) positionCard(hoveredEl.value)
}

const currentRow = computed(() => rows.value.find((row) => row.active))
const currentLabel = computed(() => currentRow.value?.label || active.value.model || '—')
const currentIsLocal = computed(() => (currentRow.value ? kindOf(currentRow.value) === 'local' : false))
const triggerTitle = computed(() =>
  t('chat.modelIndicator.tooltip', {
    model: active.value.model || '—',
    provider: active.value.provider || '—',
    endpoint: active.value.baseUrl || '—',
  }),
)

function toggle() {
  if (open.value) {
    close()
    return
  }
  errorMessage.value = ''
  open.value = true
  driftOpen.value = false
  driftError.value = ''
  void load()
  void loadLocal()
  void loadProfileCaps()
  void loadDrift()
  setTimeout(() => panelRef.value?.focus(), 0)
}

function close() {
  open.value = false
  clearHover()
}

function onDocPointerDown(event: Event) {
  if (!open.value) return
  const target = event.target as Node | null
  if (!target) return
  if (rootRef.value?.contains(target)) return
  // 能力卡被 Teleport 到 body，不属于 root：不豁免会被指针按下的第一帧关掉面板，
  // 卡片里的药丸/档位按钮就永远点不到。
  if (cardRef.value?.contains(target)) return
  close()
}

async function activate(row: LlmProfileRow, keepOpen = false): Promise<boolean> {
  if (busy.value || row.active || isDeprecated(row)) return Boolean(row.active)
  busy.value = row.id
  errorMessage.value = ''
  try {
    // 走后端既有激活路径：它会 use_active + 镜像 config.model + publish 生效快照，
    // 因此不需要重启即可让下一轮使用新模型。
    // 同时传 `profileId`：同一 provider 下多份档案（本机 5 个 Ollama 模型）时，
    // 只有档案 id 是无歧义主键；providerId+model 仅作为旧网关的兼容寻址。
    const result = await rpc.call<{ ok?: boolean; error?: string }>('onboarding.llmProfile.activate', {
      profileId: row.id,
      providerId: row.provider,
      model: row.model,
    })
    // RPC 以 resolve 形式回 ok:false 时仍是失败：不得关面板、不得把行标成激活。
    if (result && result.ok === false) {
      errorMessage.value = t('chat.modelPicker.failed', { error: result.error || row.model })
      return false
    }
    await load()
    if (!keepOpen) open.value = false
    return true
  } catch (e) {
    errorMessage.value = t('chat.modelPicker.failed', { error: e instanceof Error ? e.message : String(e) })
    return false
  } finally {
    busy.value = ''
  }
}

function toggleCustomForm() {
  errorMessage.value = ''
  addingCustom.value = !addingCustom.value
}

/** providerId 只能是 ASCII 标识：中文名称走模型名/时间戳兜底，避免生成空 id。 */
function providerSlug(...candidates: string[]): string {
  for (const candidate of candidates) {
    const slug = candidate
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, '-')
      .replace(/^-+|-+$/g, '')
      .slice(0, 40)
    if (slug) return slug
  }
  return `custom-${Date.now().toString(36)}`
}

async function submitCustom() {
  if (busy.value) return
  const label = customDraft.value.label.trim()
  const baseUrl = customDraft.value.baseUrl.trim()
  const model = customDraft.value.model.trim()
  if (!baseUrl || !model) {
    errorMessage.value = t('chat.modelPicker.customRequired')
    return
  }
  busy.value = 'custom'
  errorMessage.value = ''
  try {
    const protocol = customDraft.value.protocol
    const slug = providerSlug(label, model)
    // 协议与 provider id 必须一起决定：执行侧只按 id 判定 Anthropic 家族
    // （`provider_protocol::is_anthropic_family` 认 `_anthropic` 后缀），
    // 只填 baseUrl 而 id 不带后缀，Anthropic 端点会被按 OpenAI 协议调用。
    const providerId = protocol === 'anthropic' && !slug.endsWith('_anthropic')
      ? `${slug}_anthropic`
      : slug
    const apiKey = customDraft.value.apiKey.trim()
    const saved = await rpc.call<{ ok?: boolean; error?: string }>('onboarding.llmProfile.upsert', {
      providerId,
      model,
      baseUrl,
      label: label || model,
      kind: 'custom',
      // Anthropic Messages 只有一种线格式；responses 仅对 OpenAI 家族有意义，
      // 后端 `wire::validate` 会明确拒绝 Anthropic + responses。
      ...(protocol === 'responses' ? { wireApi: 'responses' } : {}),
      ...(apiKey ? { apiKey } : {}),
    })
    if (saved && saved.ok === false) {
      errorMessage.value = t('chat.modelPicker.failed', { error: saved.error || providerId })
      return
    }
    // 保存即启用：用户点「保存并启用」后不该还要再点一次档案行。
    const activated = await rpc.call<{ ok?: boolean; error?: string }>('onboarding.llmProfile.activate', { providerId, model })
    if (activated && activated.ok === false) {
      errorMessage.value = t('chat.modelPicker.failed', { error: activated.error || model })
      return
    }
    customDraft.value = { label: '', baseUrl: '', model: '', apiKey: '', protocol: 'chat' }
    addingCustom.value = false
    await load()
    open.value = false
  } catch (e) {
    errorMessage.value = t('chat.modelPicker.failed', { error: e instanceof Error ? e.message : String(e) })
  } finally {
    busy.value = ''
  }
}

async function loadLocal() {
  if (localLoading.value) return
  localLoading.value = true
  try {
    const result = await rpc.call<OllamaLiveResult>('models.local.ollama', {})
    localLive.value = result?.online === false ? [] : (result?.models || [])
  } catch {
    // 旧网关没有该 RPC 或 Ollama 未运行：静默降级为空列表，不抛裸错给用户。
    localLive.value = []
  } finally {
    localLoading.value = false
  }
}

async function deployLocal(model: OllamaLiveModel) {
  const key = 'live:' + model.name
  if (busy.value) return
  busy.value = key
  errorMessage.value = ''
  try {
    const result = await rpc.call<{ ok?: boolean; error?: string }>('models.local.ollama.deploy', {
      model: model.name,
      activate: true,
    })
    if (result && result.ok === false) {
      errorMessage.value = t('chat.modelPicker.failed', { error: result.error || model.name })
      return
    }
    await load()
    open.value = false
  } catch (e) {
    errorMessage.value = t('chat.modelPicker.failed', { error: e instanceof Error ? e.message : String(e) })
  } finally {
    busy.value = ''
  }
}

function formatSize(bytes?: number): string {
  if (!bytes) return ''
  return `${(bytes / 1024 ** 3).toFixed(2)} GB`
}

/** 供父级（唯一可写入口）从只读回显跳转过来时直接打开面板。 */
function openPanel(): void {
  if (!props.readonly && !open.value) toggle()
}

defineExpose({ open: openPanel, close })

onMounted(() => {
  document.addEventListener('pointerdown', onDocPointerDown, true)
  window.addEventListener('scroll', onViewportChange, true)
  window.addEventListener('resize', onViewportChange)
})
onBeforeUnmount(() => {
  document.removeEventListener('pointerdown', onDocPointerDown, true)
  window.removeEventListener('scroll', onViewportChange, true)
  window.removeEventListener('resize', onViewportChange)
  cancelUnhover()
})
</script>

<style scoped>
.model-picker {
  position: relative;
  display: inline-flex;
}

.model-picker__trigger {
  display: inline-flex;
  align-items: center;
  gap: 0.375rem;
  max-width: 15rem;
  min-height: 32px;
  padding: 0.125rem 0.5rem;
  border: 1px solid var(--border);
  border-radius: var(--radius-pill);
  background: transparent;
  color: var(--text-dim);
  cursor: pointer;
  font: inherit;
  font-size: var(--fs-xs);
}

.model-picker__trigger:hover:not(:disabled),
.model-picker__trigger.is-open {
  border-color: var(--border-strong);
  color: var(--text);
}

.model-picker__trigger:disabled {
  opacity: 0.5;
  cursor: not-allowed;
}

/* 紧凑变体：落地页 hero 用，与只读项目/分支 chip 同一行、同一高度。 */
.model-picker--compact .model-picker__trigger {
  min-height: 1.625rem;
  padding: 0.0625rem 0.5rem;
  gap: var(--sp-1);
  max-width: 12rem;
  background: var(--bg-elevated, var(--bg-surface));
  font-family: var(--font-mono);
}

.model-picker--compact .model-picker__dot {
  width: 5px;
  height: 5px;
}

.model-picker__dot {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--accent);
  flex: 0 0 auto;
}

.model-picker__dot--local {
  background: var(--ok);
}

.model-picker__name {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.model-picker__panel {
  position: absolute;
  bottom: calc(100% + 8px);
  left: 0;
  z-index: 40;
  display: flex;
  flex-direction: column;
  width: min(380px, calc(100vw - 48px));
  max-height: min(70vh, 520px);
  overflow: hidden;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-md);
  background: var(--bg-surface);
  box-shadow: var(--shadow-xl);
  outline: none;
}

/* 落地页 hero 在页面顶部，面板必须向下展开；默认仍向上。 */
.model-picker--below .model-picker__panel {
  top: calc(100% + 8px);
  bottom: auto;
}

.model-picker__head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: var(--sp-2) var(--sp-2) var(--sp-1);
  color: var(--text-dim);
  font-size: var(--fs-xs);
  font-weight: 650;
}

.model-picker__close {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 24px;
  height: 24px;
  border: 0;
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-dim);
  cursor: pointer;
}

.model-picker__error {
  margin: 0 var(--sp-2) var(--sp-1);
  padding: var(--sp-1) var(--sp-2);
  border-radius: var(--radius-sm);
  background: color-mix(in srgb, var(--danger) 14%, transparent);
  color: var(--danger);
  font-size: var(--fs-xs);
}

/* ── 配置漂移对账条 ── */
.model-picker__drift {
  display: grid;
  gap: var(--sp-1);
  margin: 0 var(--sp-2) var(--sp-2);
  padding: var(--sp-2);
  border: 1px solid color-mix(in srgb, var(--warn) 45%, var(--border));
  border-radius: var(--radius-sm);
  background: color-mix(in srgb, var(--warn) 8%, transparent);
  font-size: var(--fs-xs);
}

.model-picker__drift-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: var(--sp-2);
}

.model-picker__drift-title {
  color: var(--text);
  font-weight: 600;
}

.model-picker__drift-toggle {
  flex: 0 0 auto;
  padding: 0;
  border: 0;
  background: transparent;
  color: var(--accent);
  cursor: pointer;
  font: inherit;
  font-size: var(--fs-xs);
}

.model-picker__drift-authority,
.model-picker__drift-note,
.model-picker__drift-error {
  margin: 0;
  color: var(--text-dim);
  line-height: 1.45;
}

.model-picker__drift-error {
  color: var(--danger);
}

.model-picker__drift-table {
  display: grid;
  gap: 2px;
  overflow-x: auto;
}

.model-picker__drift-row {
  display: grid;
  grid-template-columns: minmax(4.5rem, 0.8fr) minmax(0, 1fr) minmax(0, 1fr) minmax(0, 1fr);
  gap: var(--sp-1);
  padding: 3px 0;
  border-bottom: 1px solid color-mix(in srgb, var(--border) 60%, transparent);
}

.model-picker__drift-row--head {
  color: var(--text-dim);
  font-weight: 600;
}

.model-picker__drift-field {
  color: var(--text);
}

.model-picker__drift-value {
  overflow-wrap: anywhere;
  color: var(--text-muted);
}

.model-picker__drift-value em {
  display: block;
  color: var(--text-dim);
  font-size: var(--fs-2xs);
  font-style: normal;
}

.model-picker__drift-actions {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-1);
  padding-top: var(--sp-1);
}

.model-picker__drift-action {
  flex: 1 1 10rem;
  padding: var(--sp-1) var(--sp-2);
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-sm);
  background: var(--bg-surface);
  color: var(--text);
  cursor: pointer;
  font: inherit;
  font-size: var(--fs-xs);
}

.model-picker__drift-action:hover:not(:disabled) {
  border-color: var(--accent);
  color: var(--accent);
}

.model-picker__drift-action:disabled {
  cursor: not-allowed;
  opacity: 0.55;
}

.model-picker__scroll {
  /* 面板是 flex 列：滚动区必须能收缩（min-height:0）才会出现滚动条，
     否则 flex 子项的 min-height:auto 会把它撑到内容高度、整块顶出面板。 */
  flex: 1 1 auto;
  min-height: 0;
  overflow-y: auto;
  overscroll-behavior: contain;
  padding: 0 var(--sp-2) var(--sp-2);
  scrollbar-width: thin;
  scrollbar-color: var(--border-strong) transparent;
}

.model-picker__scroll::-webkit-scrollbar {
  width: 8px;
}

.model-picker__scroll::-webkit-scrollbar-thumb {
  border: 2px solid transparent;
  border-radius: var(--radius-pill);
  /* 用 text-muted 而不是 border-strong：深色面板上 border-strong 几乎看不见，
     用户会以为"没有滚动条、列表被截断了"。 */
  background: color-mix(in srgb, var(--text-muted) 42%, transparent);
  background-clip: content-box;
}

.model-picker__scroll::-webkit-scrollbar-thumb:hover {
  background: color-mix(in srgb, var(--text-muted) 55%, transparent);
  background-clip: content-box;
}

.model-picker__heading {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  margin: 0;
  padding: var(--sp-2) var(--sp-1) var(--sp-1);
  color: var(--text-dim);
  font-size: var(--fs-xs);
  font-weight: 650;
}

.model-picker__heading--sub {
  padding-top: var(--sp-1);
  opacity: 0.8;
}

.model-picker__count {
  margin-inline-start: auto;
  opacity: 0.7;
  font-weight: 400;
}

.model-picker__refresh {
  border: 0;
  background: transparent;
  color: var(--accent);
  cursor: pointer;
  font: inherit;
  font-size: var(--fs-xs);
}

.model-picker__refresh:disabled {
  opacity: 0.5;
  cursor: not-allowed;
}

.model-picker__row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--sp-2);
  width: 100%;
  min-height: 44px;
  padding: var(--sp-1) var(--sp-2);
  border: 0;
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text);
  cursor: pointer;
  font: inherit;
  text-align: left;
}

.model-picker__row:hover:not(:disabled) {
  background: var(--bg-hover);
}

.model-picker__row.is-active {
  background: color-mix(in srgb, var(--accent) 12%, transparent);
}

.model-picker__row:disabled {
  cursor: not-allowed;
  opacity: 0.7;
}

/* 已下线：整行降权 + 原因行，避免被误读为「暂时不可用」。 */
.model-picker__row.is-deprecated {
  opacity: 0.55;
}

.model-picker__row.is-deprecated:hover {
  background: transparent;
}

.model-picker__row-note {
  color: var(--danger);
  font-size: var(--fs-xs);
}

.model-picker__row-main {
  display: grid;
  flex: 1 1 auto;
  gap: 2px;
  min-width: 0;
}

/* 行内能力概览：三个固定槽位，宽度恒定，方便纵向扫视比较。 */
.model-picker__row-wrap {
  position: relative;
}

.model-picker__caps {
  display: inline-flex;
  flex: 0 0 auto;
  align-items: center;
  gap: var(--sp-2);
}

.model-picker__caps-modality {
  display: inline-flex;
  justify-content: flex-end;
  gap: 2px;
  width: 58px;
}

.model-picker__caps-mod {
  color: var(--text-dim);
}

.model-picker__caps-mod.is-on {
  color: var(--text);
}

.model-picker__caps-mod.is-off {
  opacity: 0.28;
}

.model-picker__caps-mod.is-unknown {
  opacity: 0.14;
}

.model-picker__caps-pill {
  min-width: 30px;
  padding: 0 var(--sp-2);
  border: 1px solid var(--border);
  border-radius: var(--radius-pill);
  color: var(--text-dim);
  font-size: var(--fs-2xs);
  font-variant-numeric: tabular-nums;
  line-height: 16px;
  text-align: center;
}

/* 支持且已开：实心高亮。 */
.model-picker__caps-pill.is-on {
  border-color: color-mix(in srgb, var(--accent) 55%, transparent);
  background: color-mix(in srgb, var(--accent) 18%, transparent);
  color: var(--accent);
}

/* 支持但未开：描边（虚线）+ 强调色，和「不可用」明显不同。 */
.model-picker__caps-pill.is-off {
  border-color: color-mix(in srgb, var(--accent) 45%, transparent);
  border-style: dashed;
  color: var(--text);
}

/* 不可用 / 未声明：只降权，并在卡片里写具体原因，不只灰掉。 */
.model-picker__caps-pill.is-na {
  opacity: 0.45;
}

.model-picker__caps-pill.is-undeclared {
  border-style: dotted;
  opacity: 0.45;
}

.model-picker__caps-pill--action {
  cursor: pointer;
  font: inherit;
  line-height: 16px;
}

.model-picker__caps-pill--action:hover:not(:disabled) {
  border-color: var(--accent);
}

.model-picker__caps-pill--action.is-lit {
  border-style: solid;
}

.model-picker__caps-pill--action:disabled {
  cursor: not-allowed;
  opacity: 0.55;
}

.model-picker__caps-effort {
  min-width: 20px;
  color: var(--text-dim);
  font-size: var(--fs-2xs);
  text-align: center;
}

.model-picker__caps-effort.is-on {
  color: var(--text);
}

/* ── 悬停能力卡（Teleport 到 body） ── */
.model-picker__card {
  position: fixed;
  z-index: 80;
  display: grid;
  gap: var(--sp-3);
  max-height: min(60vh, 420px);
  overflow-y: auto;
  padding: var(--sp-3) var(--sp-3);
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-md);
  background: var(--bg-elevated, var(--bg-surface));
  box-shadow: var(--shadow-xl);
  color: var(--text-muted);
  font-size: var(--fs-xs);
}

.model-picker__card.is-up {
  transform: translateY(-100%);
}

.model-picker__card-head {
  display: grid;
  gap: 1px;
}

.model-picker__card-title {
  overflow: hidden;
  color: var(--text);
  font-size: var(--fs-sm);
  font-weight: 600;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.model-picker__card-sub {
  overflow: hidden;
  color: var(--text-dim);
  font-size: var(--fs-2xs);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.model-picker__card-block {
  display: grid;
  gap: var(--sp-1);
  padding-top: var(--sp-2);
  border-top: 1px solid var(--border);
}

.model-picker__card-label {
  margin: 0;
  color: var(--text);
  font-size: var(--fs-2xs);
  font-weight: 600;
  letter-spacing: 0.04em;
  text-transform: uppercase;
}

.model-picker__card-row {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
}

.model-picker__card-value {
  color: var(--text);
  font-variant-numeric: tabular-nums;
}

.model-picker__card-note {
  margin: 0;
  color: var(--text-dim);
  line-height: 1.5;
}

/* 露出依据：用户不必先看，但排查「开了没效果」时这是唯一线索。 */
.model-picker__card-note--basis {
  color: color-mix(in srgb, var(--text-dim) 80%, transparent);
  font-family: var(--font-mono, ui-monospace, monospace);
  font-size: var(--fs-2xs);
}

/* 会话级覆盖提示：比普通说明更醒目，避免用户把「换会话就没了」当故障。 */
.model-picker__card-note--session {
  color: var(--warn);
}

.model-picker__efforts {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-1);
}

.model-picker__effort-chip {
  padding: 2px 8px;
  border: 1px solid var(--border);
  border-radius: var(--radius-pill);
  background: transparent;
  color: var(--text-dim);
  cursor: pointer;
  font: inherit;
  font-size: var(--fs-2xs);
  line-height: 16px;
}

.model-picker__effort-chip:hover:not(:disabled) {
  border-color: var(--border-strong);
  color: var(--text);
}

.model-picker__effort-chip.is-current {
  border-color: color-mix(in srgb, var(--accent) 55%, transparent);
  background: color-mix(in srgb, var(--accent) 18%, transparent);
  color: var(--accent);
}

.model-picker__effort-chip:disabled {
  cursor: not-allowed;
  opacity: 0.5;
}

.model-picker__modality-row {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: var(--sp-1);
}

.model-picker__modality-axis {
  min-width: 28px;
  color: var(--text-dim);
}

.model-picker__modality {
  display: inline-flex;
  align-items: center;
  gap: 3px;
  padding: 1px 6px;
  border: 1px solid var(--border);
  border-radius: var(--radius-pill);
  font-size: var(--fs-2xs);
  line-height: 16px;
}

.model-picker__modality.is-on {
  border-color: color-mix(in srgb, var(--accent) 40%, transparent);
  color: var(--text);
}

/* 支持但未声明：仍是可用能力，只用虚线区分「没登记」。 */
.model-picker__modality.is-auto {
  border-style: dashed;
  color: var(--text-dim);
}

.model-picker__modality.is-off {
  color: var(--text-dim);
  opacity: 0.5;
  text-decoration: line-through;
}

.model-picker__modality.is-unknown {
  border-style: dotted;
  color: var(--text-dim);
  opacity: 0.55;
}

.model-picker__row-label {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: var(--fs-sm);
}

.model-picker__row-meta {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--text-dim);
  font-size: var(--fs-xs);
}

.model-picker__row-busy {
  color: var(--text-dim);
  font-size: var(--fs-xs);
}

.model-picker__empty,
.model-picker__hint {
  margin: 0;
  padding: var(--sp-1) var(--sp-2);
  color: var(--text-dim);
  font-size: var(--fs-xs);
}

/* 自定义模型新增表单：与档案行同宽同语汇，不引入新的视觉体系。 */
.model-picker__form {
  display: grid;
  gap: var(--sp-1);
  padding: var(--sp-1) var(--sp-1) var(--sp-2);
}

.model-picker__input {
  min-height: 30px;
  padding: 0 var(--sp-2);
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-sm);
  background: var(--bg-surface-2);
  color: var(--text);
  font: inherit;
  font-size: var(--fs-sm);
}

.model-picker__input:focus {
  outline: none;
  border-color: var(--border-strong);
}

/* 下拉与输入框同宽同高：grid 里 label 自带两行（标签 + 控件），
   单独用 field 容器把它们合成一个网格单元。 */
.model-picker__field {
  display: grid;
  gap: 2px;
}

.model-picker__field-label {
  color: var(--text-dim);
  font-size: var(--fs-xs);
}

.model-picker__submit {
  min-height: 32px;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-sm);
  background: color-mix(in srgb, var(--accent) 14%, transparent);
  color: var(--text);
  cursor: pointer;
  font: inherit;
  font-size: var(--fs-sm);
  font-weight: 600;
}

.model-picker__submit:hover:not(:disabled) {
  background: color-mix(in srgb, var(--accent) 22%, transparent);
}

.model-picker__submit:disabled {
  opacity: 0.6;
  cursor: not-allowed;
}
</style>
