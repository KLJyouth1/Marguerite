<!-- 输入框顶部上下文条（对齐 ChatGPT / Codex 的胶囊形态）。
     三枚胶囊回答「这次任务在哪做」：
       1. 工作区：当前项目目录（可点击换项目 / 关闭草稿绑定）；
       2. 分支：`workspace.status` 只读解析出的 Git 分支（含本地分支列表）；
       3. 工作位置：本地 / 云端 / 远程 —— 当前版本只有本地执行，另外两项如实标注未接入。
     为什么放在输入框上方而不是底部工具条：这三个选择决定「文件写到哪」，属于每次
     发送前都要确认的前提，与底部的模型/档位（决定"怎么想"）不是一类信息。 -->
<template>
  <div
    ref="barEl"
    class="ccc"
    :data-more="barMore ? '1' : undefined"
    @scroll.passive="updateBarScroll"
  >
    <!-- 模型：由 ChatView 传入同一枚 ChatModelIndicator（全应用只有一处模型真源），
         放在最前，让「这条消息发给谁」先于「文件写到哪」被看到。 -->
    <slot name="model" />
    <!-- 工作区 -->
    <button
      v-if="canChooseProject"
      type="button"
      class="ccc-chip ccc-chip--button"
      :data-status="workspaceStatus || 'none'"
      :title="workspace?.path || workspaceLabel || t('chat.context.chooseWorkspace')"
      @click="emit('chooseProject')"
    >
      <Icon name="folder" :size="13" aria-hidden="true" />
      <span class="ccc-chip__text">
        {{ workspaceLabel || t('chat.context.chooseWorkspace') }}
      </span>
      <span v-if="statusMessage && statusMessage !== workspaceLabel" class="ccc-chip__status">{{ statusMessage }}</span>
      <Icon name="chevronDown" :size="11" aria-hidden="true" />
    </button>
    <span v-else class="ccc-chip ccc-chip--static" :title="workspace?.path || workspaceLabel || ''">
      <Icon name="folder" :size="13" aria-hidden="true" />
      <span class="ccc-chip__text">
        {{ workspaceLabel || t('chat.context.noWorkspace') }}
      </span>
      <span v-if="statusMessage && statusMessage !== workspaceLabel" class="ccc-chip__status">{{ statusMessage }}</span>
    </span>
    <button
      v-if="workspace && canCloseProject"
      type="button"
      class="ccc-chip ccc-chip--icon"
      :aria-label="t('workspaces.closeProjectDraft')"
      :title="t('workspaces.closeProjectDraft')"
      @click="emit('closeProject')"
    >
      <Icon name="x" :size="11" aria-hidden="true" />
    </button>

    <!-- 附加项目（P2-9 多根）：只在会话已绑定主项目时出现。
         chip 显示项目名，title 给出完整路径；x 单独移除，不影响主项目。 -->
    <span
      v-for="root in projectRoots"
      :key="root.id"
      class="ccc-chip ccc-chip--root"
      :data-status="root.available ? 'ready' : 'unavailable'"
      :title="root.path"
    >
      <Icon name="folder" :size="13" aria-hidden="true" />
      <span class="ccc-chip__text">{{ root.name }}</span>
      <button
        type="button"
        class="ccc-root-remove"
        :aria-label="t('chat.composer.projectRoots.remove')"
        :title="t('chat.composer.projectRoots.remove')"
        @click="emit('removeProjectRoot', root.id)"
      >
        <Icon name="x" :size="10" aria-hidden="true" />
      </button>
    </span>
    <button
      v-if="canAttachProjectRoots"
      type="button"
      class="ccc-chip ccc-chip--button ccc-chip--add-root"
      :aria-label="t('chat.composer.projectRoots.add')"
      :title="projectRoots.length > 0
        ? t('chat.composer.projectRoots.extraCount', { count: projectRoots.length })
        : t('chat.composer.projectRoots.add')"
      @click="emit('addProjectRoot')"
    >
      <Icon name="plus" :size="12" aria-hidden="true" />
      <span class="ccc-chip__text">{{ t('chat.composer.projectRoots.add') }}</span>
    </button>

    <!-- 分支：只在真实 Git 仓库里出现，绝不猜测 -->
    <div v-if="git" ref="branchAnchorEl" class="ccc-anchor">
      <button
        type="button"
        class="ccc-chip ccc-chip--button"
        :aria-expanded="branchesOpen ? 'true' : 'false'"
        aria-haspopup="listbox"
        :title="git.gitDir || ''"
        @click="branchesOpen = !branchesOpen"
      >
        <Icon name="gitBranch" :size="13" aria-hidden="true" />
        <span class="ccc-chip__text">{{ branchLabel }}</span>
        <Icon name="chevronDown" :size="11" aria-hidden="true" />
      </button>
      <div v-if="branchesOpen" class="ccc-pop" role="listbox">
        <div class="ccc-pop__title">{{ t('chat.context.branchesTitle') }}</div>
        <ul class="ccc-pop__list">
          <li
            v-for="name in git.branches"
            :key="name"
            class="ccc-pop__row"
            :class="{ 'is-current': name === git.branch }"
            role="option"
            :aria-selected="name === git.branch ? 'true' : 'false'"
          >
            <Icon name="check" :size="11" aria-hidden="true" />
            <span>{{ name }}</span>
          </li>
          <li v-if="git.branches.length === 0" class="ccc-pop__empty">
            {{ t('chat.context.branchesEmpty') }}
          </li>
        </ul>
        <div class="ccc-pop__note">{{ t('chat.context.branchesReadonly') }}</div>
      </div>
    </div>

    <!-- 工作位置：单枚胶囊显示当前值，点开才列出 本地 / 云端 / 远程。
         旧实现常驻三枚按钮，会把上下文条撑成第二行（落地页尤其明显：输入区
         上方叠了四行控件）。位置是低频选择——本地为默认、云端如实标注未接入——
         按渐进披露收成一枚，功能与禁用原因一字不减。
         顺序上放在权限三档**之前**：权限分段控件在窄屏几乎占满一整行，
         若它排在前面，工作区 + 位置两枚窄胶囊会被挤成两行（390px 实测 3 行）；
         位置在前则窄屏收敛为「工作区 + 位置」一行 + 权限一行。 -->
    <div ref="locationAnchorEl" class="ccc-anchor">
      <button
        type="button"
        class="ccc-chip ccc-chip--button"
        data-testid="ccc-location-trigger"
        :aria-expanded="locationOpen ? 'true' : 'false'"
        aria-haspopup="menu"
        :aria-label="`${t('chat.context.location')}：${t(currentLocation.labelKey)}`"
        :title="locationTitle(workLocation)"
        @click="locationOpen = !locationOpen"
      >
        <Icon :name="currentLocation.icon" :size="13" aria-hidden="true" />
        <span class="ccc-chip__text">{{ t(currentLocation.labelKey) }}</span>
        <!-- host 字符串（127.0.0.1:18791）不再直接示人：远程连接态用一枚状态点表达，
             完整 host 收进 title（locationTitle 已含）。 -->
        <span
          v-if="workLocation === 'remote' && remoteHost"
          class="ccc-location__dot is-live"
          aria-hidden="true"
        />
        <Icon name="chevronDown" :size="11" aria-hidden="true" />
      </button>
      <div
        v-if="locationOpen"
        class="ccc-pop"
        role="menu"
        :aria-label="t('chat.context.location')"
      >
        <div class="ccc-pop__title">{{ t('chat.context.location') }}</div>
        <ul class="ccc-pop__list">
          <li v-for="option in LOCATIONS" :key="option.id">
            <button
              type="button"
              class="ccc-pop__row ccc-pop__row--button"
              :data-testid="`ccc-location-option-${option.id}`"
              :class="{ 'is-current': option.id === workLocation }"
              role="menuitem"
              :disabled="option.id === 'cloud'"
              :aria-current="option.id === workLocation ? 'true' : undefined"
              :aria-disabled="option.id === 'cloud' ? 'true' : 'false'"
              :title="locationTitle(option.id)"
              @click="chooseLocation(option.id)"
            >
              <Icon name="check" class="ccc-pop__check" :size="11" aria-hidden="true" />
              <Icon :name="option.icon" :size="12" aria-hidden="true" />
              <span>{{ t(option.labelKey) }}</span>
              <span v-if="option.id === 'cloud'" class="ccc-location__na">{{ t('chat.context.locationNotConnected') }}</span>
            </button>
          </li>
        </ul>
      </div>
    </div>

    <!-- 权限三档（DSH 借鉴）：把「以什么权限执行」显式化成 只读 / 沙箱内可写 /
         完全访问 的分段控件，取代此前那枚语义模糊的「完全访问」单切换胶囊。
         切换只 emit setPermission（父级 applyPermissionTier 回落到既有
         setRunMode / setCollaborationMode），本组件不新增状态；当网关没给出
         可选档位（permission 为空）时退回旧的运行模式胶囊。 -->
    <div
      v-if="permission"
      class="ccc-permission"
      role="group"
      :aria-label="t('chat.permissionTier.label')"
    >
      <button
        v-for="tier in permission.options"
        :key="tier"
        type="button"
        class="ccc-permission__item"
        :class="{ 'is-active': tier === permission.current }"
        :disabled="permission.disabled"
        :aria-pressed="tier === permission.current ? 'true' : 'false'"
        :title="t(`chat.permissionTier.${tier}`)"
        @click="emit('setPermission', tier)"
      >
        <Icon :name="permissionIcon(tier)" :size="12" aria-hidden="true" />
        <span>{{ t(`chat.permissionTier.${tier}`) }}</span>
      </button>
    </div>
    <!-- 运行模式：安全 / 完整。仅当没有显式权限档时作为回退胶囊出现。 -->
    <button
      v-else-if="runModeLabel"
      type="button"
      class="ccc-chip ccc-chip--button ccc-chip--run-mode"
      :disabled="runModeLocked"
      :title="runModeLocked ? runModeLockMessage : t('chat.context.toggleRunMode')"
      :aria-label="runModeLocked ? runModeLockMessage : t('chat.context.toggleRunMode')"
      @click="emit('toggleRunMode')"
    >
      <Icon name="shield" :size="13" aria-hidden="true" />
      <span class="ccc-chip__text">{{ runModeLabel }}</span>
    </button>

    <!-- 远程网关配置：直连 ws(s)://host/ws，不依赖任何第三方组网工具 -->
    <Teleport to="body">
      <div
        v-if="remoteOpen"
        class="ccc-remote-backdrop"
        @click.self="remoteOpen = false"
      >
        <form class="ccc-remote" @submit.prevent="connectRemote">
          <h3 class="ccc-remote__title">{{ t('chat.context.remoteTitle') }}</h3>
          <p class="ccc-remote__hint">{{ t('chat.context.remoteHint') }}</p>
          <label class="ccc-remote__label" for="ccc-remote-url">
            {{ t('chat.context.remoteUrlLabel') }}
          </label>
          <input
            id="ccc-remote-url"
            v-model="remoteUrl"
            class="ccc-remote__input"
            :placeholder="t('chat.context.remoteUrlPlaceholder')"
            spellcheck="false"
            autocomplete="off"
          >
          <label class="ccc-remote__label" for="ccc-remote-token">
            {{ t('chat.context.remoteTokenLabel') }}
          </label>
          <input
            id="ccc-remote-token"
            v-model="remoteToken"
            class="ccc-remote__input"
            type="password"
            :placeholder="t('chat.context.remoteTokenPlaceholder')"
            autocomplete="off"
          >
          <p v-if="remoteError" class="ccc-remote__error">{{ remoteError }}</p>
          <div class="ccc-remote__actions">
            <button
              v-if="remoteConfigured"
              type="button"
              class="btn btn--sm btn--ghost"
              @click="backToLocal"
            >
              {{ t('chat.context.remoteBack') }}
            </button>
            <span class="ccc-remote__spacer" />
            <button type="button" class="btn btn--sm btn--ghost" @click="remoteOpen = false">
              {{ t('common.cancel') }}
            </button>
            <button type="submit" class="btn btn--sm btn--primary">
              {{ t('chat.context.remoteConnect') }}
            </button>
          </div>
        </form>
      </div>
    </Teleport>
  </div>
</template>

<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import type { IconName } from '@/utils/icons'
import type { WorkspaceGitSummary } from '@/composables/sessions/useWorkspaceStatus'
import type { PermissionTier } from '@/composables/chat/permissionTier'

const { t } = useI18n()

const props = withDefaults(defineProps<{
  workspace?: { id: string; name: string; path: string } | null
  workspaceStatus?: string
  statusMessage?: string
  canCloseProject?: boolean
  canChooseProject?: boolean
  /** 附加项目（不含主项目），由 ChatView 的会话级状态派生。 */
  projectRoots?: Array<{ id: string; name: string; path: string; available: boolean }>
  /** 是否显示「+ 附加项目」入口（需要能读取工作区清单）。 */
  canAttachProjectRoots?: boolean
  git?: WorkspaceGitSummary | null
  /** 运行模式胶囊：空串表示不渲染（例如网关未给出可选模式）。 */
  runModeLabel?: string
  runModeLocked?: boolean
  runModeLockMessage?: string
  /**
   * 权限三档（只读 / 沙箱内可写 / 完全访问）：由父级用 permissionTier(runMode, 协作模式)
   * 推导后传入。为 null 时退回旧的运行模式胶囊。切换只 emit setPermission，
   * 由父级回落到既有 setRunMode / setCollaborationMode，本组件不新增状态。
   */
  permission?: {
    current: PermissionTier
    options: PermissionTier[]
    disabled: boolean
  } | null
}>(), {
  workspace: null,
  workspaceStatus: 'none',
  statusMessage: '',
  canCloseProject: false,
  canChooseProject: false,
  projectRoots: () => [],
  canAttachProjectRoots: false,
  git: null,
  runModeLabel: '',
  runModeLocked: false,
  runModeLockMessage: '',
  permission: null,
})

const emit = defineEmits<{
  chooseProject: []
  closeProject: []
  addProjectRoot: []
  removeProjectRoot: [id: string]
  toggleRunMode: []
  setPermission: [tier: PermissionTier]
}>()

/** 权限档图标：只读=眼睛、沙箱内可写=盾牌、完全访问=闪电。 */
function permissionIcon(tier: PermissionTier): IconName {
  if (tier === 'readonly') return 'eye'
  if (tier === 'full') return 'zap'
  return 'shield'
}

const branchesOpen = ref(false)
const branchAnchorEl = ref<HTMLElement | null>(null)

// 单行溢出策略：≤479 允许横向滚动，只有真实溢出且未到末尾时才显示右侧渐隐
// （滚动条本身隐藏，第二枚 chip 不再看起来像被裁掉）。
const barEl = ref<HTMLElement | null>(null)
const barMore = ref(false)
let barObserver: ResizeObserver | null = null

function updateBarScroll() {
  const el = barEl.value
  if (!el) {
    barMore.value = false
    return
  }
  const overflowing = el.scrollWidth > el.clientWidth + 2
  const atEnd = el.scrollLeft + el.clientWidth >= el.scrollWidth - 2
  barMore.value = overflowing && !atEnd
}

watch(
  () => [props.workspace?.id, props.projectRoots?.length, props.git?.branch] as const,
  () => { void nextTick(updateBarScroll) },
)

/**
 * 真实绑定态：有工作区快照，或后端状态不是 'none'。
 *
 * 缺陷 21c：会话已 RPC 绑定工作区（workspaceId=ws-…），但 `projectWorkspace` 快照
 * 是**延迟字段**（deferred_fields），到达前 activeWorkspace=null、status='unknown'/'resolving'。
 * 旧实现只看 `workspace?.name`，把「已绑定但快照未到」误显示成「未绑定工作区」。
 * 绑定态必须以 workspaceStatus 为权威，不能拿 name 是否存在当代理判据。
 */
const workspaceBound = computed(() =>
  Boolean(props.workspace)
  || (Boolean(props.workspaceStatus) && props.workspaceStatus !== 'none'),
)

/**
 * 工作区身份标签：name → path 末段 → id；已绑定但快照未到时用状态句占位，
 * 绝不回落到「未绑定 / 选择工作区」。只有真正未绑定（status='none' 且无快照）才返回
 * 空串，由模板回落到 chooseWorkspace / noWorkspace。
 */
const workspaceLabel = computed(() => {
  const ws = props.workspace
  const name = ws?.name?.trim()
  if (name) return name
  const path = ws?.path?.trim()
  if (path) return path.replace(/\\/g, '/').split('/').filter(Boolean).pop() || path
  const id = ws?.id?.trim()
  if (id) return id
  if (workspaceBound.value) {
    return props.statusMessage?.trim() || t('workspaces.activeProjectResolving')
  }
  return ''
})

const branchLabel = computed(() => {
  if (!props.git) return ''
  if (props.git.branch) return props.git.branch
  return props.git.detached ? t('chat.context.detached') : t('chat.context.branchesEmpty')
})

type WorkLocation = 'local' | 'cloud' | 'remote'
const LOCATIONS: Array<{ id: WorkLocation; labelKey: string; icon: IconName }> = [
  { id: 'local', labelKey: 'chat.context.locationLocal', icon: 'monitor' },
  { id: 'cloud', labelKey: 'chat.context.locationCloud', icon: 'cloud' },
  { id: 'remote', labelKey: 'chat.context.locationRemote', icon: 'boxes' },
]

const WS_URL_KEY = 'marguerite.wsUrl'
const WS_TOKEN_KEY = 'marguerite.wsToken'

/**
 * 「远程」= 直连**远程 Marguerite 网关**（ws(s)://host/ws）。
 *
 * 为什么这么做：本项目自带 SSH 远程协同与网关协议，不需要让用户安装 Radmin VPN
 * 之类的第三方组网工具。切到远程后整个前端（对话、文件、终端）都由那台机器执行。
 * 云端厂商运行时还没有，因此 `cloud` 仍然禁用并给出原因。
 */
function readRemoteUrl(): string {
  try {
    return (localStorage.getItem(WS_URL_KEY) || '').trim()
  } catch {
    return ''
  }
}

function defaultWsUrl(): string {
  const proto = location.protocol === 'https:' ? 'wss:' : 'ws:'
  return `${proto}//${location.host}/ws`
}

const remoteUrlSaved = ref(readRemoteUrl())
const remoteConfigured = computed(() => Boolean(remoteUrlSaved.value))
const remoteHost = computed(() => {
  const raw = remoteUrlSaved.value
  if (!raw) return ''
  try {
    return new URL(raw).host
  } catch {
    return raw.replace(/^wss?:\/\//, '').replace(/\/.*$/, '')
  }
})
const workLocation = ref<WorkLocation>(remoteConfigured.value ? 'remote' : 'local')

// 位置披露：胶囊只显示当前值，菜单在点击后展开（渐进披露，见模板注释）。
const locationAnchorEl = ref<HTMLElement | null>(null)
const locationOpen = ref(false)
const currentLocation = computed(
  () => LOCATIONS.find((option) => option.id === workLocation.value) ?? LOCATIONS[0],
)

const remoteOpen = ref(false)
const remoteUrl = ref(remoteUrlSaved.value || defaultWsUrl())
const remoteToken = ref('')
const remoteError = ref('')

function locationTitle(id: WorkLocation): string {
  if (id === 'local') return t('chat.context.locationLocalHint')
  if (id === 'cloud') return t('chat.context.locationUnavailable')
  return remoteConfigured.value
    ? t('chat.context.remoteConnectedHint', { host: remoteHost.value })
    : t('chat.context.remoteHintShort')
}

function chooseLocation(next: WorkLocation) {
  if (next === 'cloud') return
  locationOpen.value = false
  if (next === 'local') {
    workLocation.value = 'local'
    if (remoteConfigured.value) {
      remoteOpen.value = true
      remoteError.value = ''
    }
    return
  }
  remoteUrl.value = remoteUrlSaved.value || defaultWsUrl()
  remoteError.value = ''
  remoteOpen.value = true
}

function connectRemote(): void {
  const raw = remoteUrl.value.trim()
  let parsed: URL
  try {
    parsed = new URL(raw)
  } catch {
    remoteError.value = t('chat.context.remoteInvalid')
    return
  }
  if (parsed.protocol !== 'ws:' && parsed.protocol !== 'wss:') {
    remoteError.value = t('chat.context.remoteInvalid')
    return
  }
  try {
    localStorage.setItem(WS_URL_KEY, parsed.toString())
    if (remoteToken.value.trim()) {
      sessionStorage.setItem(WS_TOKEN_KEY, remoteToken.value.trim())
    }
  } catch {
    remoteError.value = t('chat.context.remoteStorageFailed')
    return
  }
  // 连接参数在页面加载时读取：必须重载才能建立新的 WS 会话。
  location.reload()
}

function backToLocal(): void {
  try {
    localStorage.removeItem(WS_URL_KEY)
    sessionStorage.removeItem(WS_TOKEN_KEY)
  } catch {
    /* 存储不可用时也只能尽力而为 */
  }
  location.reload()
}

function onDocumentPointerDown(event: PointerEvent) {
  if (branchesOpen.value) {
    const anchor = branchAnchorEl.value
    if (!(anchor && event.target instanceof Node && anchor.contains(event.target))) {
      branchesOpen.value = false
    }
  }
  if (locationOpen.value) {
    const anchor = locationAnchorEl.value
    if (!(anchor && event.target instanceof Node && anchor.contains(event.target))) {
      locationOpen.value = false
    }
  }
}

function onKeydown(event: KeyboardEvent) {
  if (event.key !== 'Escape') return
  if (branchesOpen.value) branchesOpen.value = false
  if (locationOpen.value) locationOpen.value = false
}

onMounted(() => {
  document.addEventListener('pointerdown', onDocumentPointerDown)
  document.addEventListener('keydown', onKeydown)
  if (typeof ResizeObserver !== 'undefined' && barEl.value) {
    barObserver = new ResizeObserver(updateBarScroll)
    barObserver.observe(barEl.value)
  }
  updateBarScroll()
})
onBeforeUnmount(() => {
  document.removeEventListener('pointerdown', onDocumentPointerDown)
  document.removeEventListener('keydown', onKeydown)
  barObserver?.disconnect()
  barObserver = null
})
</script>

<style scoped>
.ccc {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.375rem;
  padding: 0 0.125rem 0.375rem;
  min-width: 0;
}
.ccc-anchor { position: relative; min-width: 0; }

.ccc-chip {
  display: inline-flex;
  align-items: center;
  gap: 0.3rem;
  max-width: 16rem;
  min-height: 26px;
  padding: 0.15rem 0.5rem;
  border: 1px solid var(--border);
  border-radius: var(--radius-pill);
  background: transparent;
  color: var(--text-muted);
  font-size: var(--fs-xs);
  line-height: 1.4;
  white-space: nowrap;
}
.ccc-chip__text {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.ccc-chip__status {
  color: var(--warn, var(--text-dim));
  font-size: var(--fs-2xs);
}
.ccc-chip--static { cursor: default; }
.ccc-chip--run-mode:disabled {
  cursor: not-allowed;
  opacity: var(--state-disabled-opacity);
}
.ccc-chip--button { cursor: pointer; }
.ccc-chip--button:hover,
.ccc-chip--button:focus-visible {
  outline: 0;
  border-color: color-mix(in srgb, var(--accent) 45%, var(--border));
  color: var(--text);
}
.ccc-chip--button:focus-visible { box-shadow: var(--focus-ring); }
.ccc-chip--icon { padding: 0.15rem 0.35rem; }
.ccc-chip--root { padding-right: 0.2rem; }
.ccc-chip--root[data-status='unavailable'] {
  border-color: color-mix(in srgb, var(--warn, var(--accent)) 55%, var(--border));
}
.ccc-root-remove {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 16px;
  height: 16px;
  padding: 0;
  border: 0;
  border-radius: var(--radius-pill);
  background: transparent;
  color: var(--text-dim);
  cursor: pointer;
}
.ccc-root-remove:hover,
.ccc-root-remove:focus-visible {
  outline: 0;
  background: color-mix(in srgb, var(--text) 12%, transparent);
  color: var(--text);
}
.ccc-chip[data-status='unavailable'],
.ccc-chip[data-status='removed'],
.ccc-chip[data-status='error'] {
  border-color: color-mix(in srgb, var(--warn, var(--accent)) 55%, var(--border));
  color: var(--text);
}

.ccc-pop {
  position: absolute;
  left: 0;
  bottom: calc(100% + 6px);
  z-index: 40;
  width: 15rem;
  padding: 0.5rem;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--surface-2);
  box-shadow: var(--shadow-lg);
  /* 入场走全站动效词汇（--dur-fast / --ease-out），不自造时长；
     4px 上浮 + 淡入，避免弹层「啪」地出现。 */
  animation: ccc-pop-enter var(--dur-fast) var(--ease-out) both;
}
@keyframes ccc-pop-enter {
  from {
    opacity: 0;
    transform: translateY(4px);
  }
  to {
    opacity: 1;
    transform: translateY(0);
  }
}
@media (prefers-reduced-motion: reduce) {
  .ccc-pop {
    animation: none;
  }
}
.ccc-pop__title {
  padding: 0.125rem 0.25rem 0.375rem;
  color: var(--text-dim);
  font-size: var(--fs-2xs);
  letter-spacing: 0.04em;
  text-transform: uppercase;
}
.ccc-pop__list {
  margin: 0;
  padding: 0;
  list-style: none;
  max-height: 14rem;
  overflow-y: auto;
}
.ccc-pop__row {
  display: flex;
  align-items: center;
  gap: 0.375rem;
  padding: 0.25rem 0.375rem;
  border-radius: var(--radius-sm);
  color: var(--text-muted);
  font-size: var(--fs-xs);
}
.ccc-pop__row > svg { visibility: hidden; flex: 0 0 auto; }
.ccc-pop__row.is-current { color: var(--text); background: var(--surface-3); }
.ccc-pop__row.is-current > svg { visibility: visible; color: var(--accent); }
.ccc-pop__empty { padding: 0.25rem 0.375rem; color: var(--text-dim); font-size: var(--fs-xs); }
.ccc-pop__note {
  margin-top: 0.375rem;
  padding-top: 0.375rem;
  border-top: 1px solid var(--border);
  color: var(--text-dim);
  font-size: var(--fs-2xs);
  line-height: 1.45;
}

/* 位置披露菜单项：按钮复位 + 图标可见（对勾仅选中态显示）。
   放在 .ccc-pop__row > svg 之后，覆盖那条「列表行图标默认隐藏」的规则。 */
.ccc-pop__row--button {
  width: 100%;
  border: 0;
  background: none;
  font: inherit;
  text-align: left;
  cursor: pointer;
}
.ccc-pop__row--button > svg { visibility: visible; flex: 0 0 auto; }
.ccc-pop__row--button > .ccc-pop__check { visibility: hidden; }
.ccc-pop__row--button.is-current > .ccc-pop__check { visibility: visible; color: var(--accent); }
.ccc-pop__row--button:hover:not(:disabled) { background: var(--surface-3); }
.ccc-pop__row--button:disabled { cursor: not-allowed; opacity: 0.55; }
.ccc-pop__row--button:focus-visible { outline: 0; box-shadow: var(--focus-ring); }

/* 不可用的档位必须看得出「不能点」：除了 disabled/opacity，再贴一枚「未接入」，
   而不是只靠一个 tooltip 让用户先点一下才知道。 */
.ccc-location__na {
  font-size: var(--fs-2xs);
  color: var(--text-dim);
  border: 1px solid var(--border);
  border-radius: var(--radius-pill);
  padding: 0 0.25rem;
  line-height: 1.3;
}

/* 权限三档分段控件：一体胶囊，选中档高亮；与相邻 chip 同高（24px 触控下限）。
   取代此前那枚语义模糊的「完全访问」单切换胶囊（DSH 借鉴的显式三档）。 */
.ccc-permission {
  display: inline-flex;
  align-items: center;
  gap: 1px;
  padding: 1px;
  border: 1px solid var(--border);
  border-radius: var(--radius-pill);
  background: transparent;
}
.ccc-permission__item {
  display: inline-flex;
  align-items: center;
  gap: 0.25rem;
  min-height: 24px;
  padding: 2px 8px;
  border: 0;
  border-radius: var(--radius-pill);
  background: transparent;
  color: var(--text-dim);
  font: inherit;
  font-size: var(--fs-2xs);
  line-height: 1.5;
  white-space: nowrap;
  cursor: pointer;
  transition:
    background var(--dur-fast),
    color var(--dur-fast);
}
.ccc-permission__item.is-active {
  background: color-mix(in srgb, var(--accent) 16%, transparent);
  color: var(--text);
}
.ccc-permission__item:hover:not(.is-active):not(:disabled) {
  color: var(--text);
}
.ccc-permission__item:focus-visible {
  outline: 0;
  box-shadow: var(--focus-ring);
}
.ccc-permission__item:disabled {
  cursor: not-allowed;
  opacity: var(--state-disabled-opacity);
}

/* 远程连接状态点：替代裸 host 字符串（127.0.0.1:18791），连接时点亮；
   完整 host 仍在 title / aria-label 里（locationTitle 已含 {host}）。 */
.ccc-location__dot {
  width: 6px;
  height: 6px;
  flex: 0 0 auto;
  border-radius: var(--radius-full);
  background: var(--text-dim);
}
.ccc-location__dot.is-live {
  background: var(--ok);
  box-shadow: 0 0 0 2px color-mix(in srgb, var(--ok) 22%, transparent);
}

/* 远程网关配置弹层 */
.ccc-remote-backdrop {
  position: fixed;
  z-index: var(--layer-modal);
  inset: 0;
  display: grid;
  place-items: center;
  background: color-mix(in srgb, var(--scrim) 42%, transparent);
}
.ccc-remote {
  display: grid;
  width: min(420px, calc(100vw - 32px));
  gap: 8px;
  padding: 16px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-elevated, var(--bg-surface));
  box-shadow: var(--shadow-lg);
}
.ccc-remote__title { margin: 0; color: var(--text); font-size: var(--fs-sm); font-weight: 600; }
.ccc-remote__hint { margin: 0; color: var(--text-dim); font-size: var(--fs-2xs); line-height: 1.55; }
.ccc-remote__label { color: var(--text-dim); font-size: var(--fs-2xs); }
.ccc-remote__input {
  width: 100%;
  padding: 6px 8px;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-sm);
  background: var(--bg);
  color: var(--text);
  font: inherit;
  font-size: var(--fs-xs);
}
.ccc-remote__error { margin: 0; color: var(--danger); font-size: var(--fs-2xs); }
.ccc-remote__actions { display: flex; align-items: center; gap: 6px; }
.ccc-remote__spacer { flex: 1; }

@media (max-width: 640px) {
  .ccc-chip { max-width: 9rem; }
}

/* 375px 下工作区 / 分支 / 工作位置会折成两行，把落地页最挤的一块再撑高。
   改为单行横向滚动：所有胶囊仍是可点的，右侧渐隐只在还有内容时出现。 */
@media (max-width: 640px) {
  .ccc {
    flex-wrap: nowrap;
    overflow-x: auto;
    overflow-y: hidden;
    padding-bottom: 0.375rem;
    scrollbar-width: none;
    -webkit-overflow-scrolling: touch;
    overscroll-behavior-x: contain;
  }

  .ccc::-webkit-scrollbar {
    display: none;
  }

  .ccc > * {
    flex: 0 0 auto;
  }

  .ccc[data-more='1'] {
    -webkit-mask-image: linear-gradient(to right, black calc(100% - 28px), transparent);
    mask-image: linear-gradient(to right, black calc(100% - 28px), transparent);
  }

  .ccc-chip {
    max-width: 8rem;
  }
}

/* 小屏不再横向滚动：完整胶囊组比“能滑但看不全”更重要。
   断点归口标准档 480px（设计权威守卫 breakpoint_distinct ≤4；原 430px 为非标值）。 */
@media (max-width: 480px) {
  .ccc {
    flex-wrap: wrap;
    overflow-x: visible;
    padding-bottom: 0;
  }

  .ccc > * {
    flex: 0 1 auto;
  }
}
</style>
