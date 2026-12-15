<template>
  <!-- 右侧侧边栏：tasks 轴 + 历史产物 + 文件更改 -->
  <!-- 可用宽度不足时（ChatView 判定 overlay），面板升级为**带遮罩的模态抽屉**：
       背景压暗、点遮罩 / Esc 关闭、焦点被困在面板内；关闭后聊天列立即恢复全宽。
       1180+ enough width 时仍是并排分栏（无遮罩，z 留在 workbench 层）。
       层级只用 A3 的 --layer-drawer-scrim / --layer-drawer，不写数字。 -->
  <Transition name="rs-scrim">
    <div
      v-if="open && modal"
      class="rs-scrim"
      aria-hidden="true"
      data-testid="rs-scrim"
      @click="emit('close')"
    />
  </Transition>
  <Transition name="rs-slide">
    <aside
      v-if="open"
      ref="panelRef"
      class="rs-panel"
      :class="{ 'is-resizing': resizing, 'rs-panel--modal': modal }"
      :style="{ '--rs-panel-w': panelWidth + 'px' }"
      :role="modal ? 'dialog' : 'complementary'"
      :aria-modal="modal ? 'true' : undefined"
      :aria-label="t('workbench.title')"
    >
      <!-- 分割线：会话列 ↔ 面板。拖拽改宽、键盘 ←/→ 微调、宽度持久化。
           focusable 的 separator 在 ARIA 里就是「窗口分隔条」，按 slider 语义暴露取值。 -->
      <div
        v-if="!modal"
        class="rs-resizer"
        role="separator"
        aria-orientation="vertical"
        tabindex="0"
        :aria-label="t('layout.panel.resizeHint')"
        :title="t('layout.panel.resizeHint')"
        :aria-valuenow="panelWidth"
        :aria-valuemin="RIGHT_PANEL_MIN_WIDTH"
        :aria-valuemax="panelMaxWidth"
        @pointerdown="startResize"
        @keydown="onResizeKeydown"
      />
      <div class="rs-tabs">
        <div ref="tabScrollRef" v-roving-tabs class="rs-tabs__scroll" role="tablist" :aria-label="t('chat.rightSidebar.tabsLabel')">
          <div
            v-for="tab in tabs"
            :key="tab.id"
            class="rs-tab"
            :class="{ 'rs-tab--active': activeTab === tab.id }"
            role="tab"
            tabindex="0"
            :aria-selected="activeTab === tab.id ? 'true' : 'false'"
            @click="selectTab(tab.id)"
            @keydown.enter.prevent="selectTab(tab.id)"
            @keydown.space.prevent="selectTab(tab.id)"
          >
            <Icon :name="tab.icon" :size="14" />
            <span>{{ tab.label }}</span>
            <span v-if="tab.count > 0" class="rs-tab__badge">{{ tab.count }}</span>
            <button
              v-if="isSecondaryTab(tab.id) && activeTab === tab.id"
              type="button"
              class="rs-tab__close"
              :title="t('chat.rightSidebar.closeTab', { tab: tab.label })"
              :aria-label="t('chat.rightSidebar.closeTab', { tab: tab.label })"
              @click.stop="closeTab(tab.id)"
            >
              <Icon name="x" :size="11" />
            </button>
          </div>
        </div>
        <div class="rs-tabs__tools">
          <!-- 检查器 → 宽工作台升级入口：同一右槽，单面板，关闭工作台后回落本检查器。 -->
          <button
            type="button"
            class="rs-icon-btn"
            :disabled="!workbenchAvailable"
            :title="workbenchAvailable
              ? t('chat.rightSidebar.openWorkbench')
              : t('chat.rightSidebar.workbenchEmpty')"
            :aria-label="workbenchAvailable
              ? t('chat.rightSidebar.openWorkbench')
              : t('chat.rightSidebar.workbenchEmpty')"
            data-testid="rs-workbench-toggle"
            @click="emit('openWorkbench')"
          >
            <Icon name="panel-right-open" :size="14" />
          </button>
          <!-- 侧聊天：默认关闭；点这个按钮等于「打开 / 聚焦」侧聊天轴。
               真正的会话键由 SideChatPanel 在挂载时按主会话键创建并持久化。 -->
          <button
            type="button"
            class="rs-icon-btn rs-sidechat-toggle"
            :class="{ 'rs-icon-btn--active': activeTab === 'sideChat' }"
            data-testid="rs-sidechat-toggle"
            :title="t('chat.sideChat.title')"
            :aria-label="t('chat.sideChat.title')"
            :aria-pressed="activeTab === 'sideChat' ? 'true' : 'false'"
            @click="openSideChat"
          >
            <Icon name="chat" :size="14" />
          </button>
          <div class="rs-tabs__add">
            <button
              ref="addTabBtnRef"
              type="button"
              class="rs-more-btn"
              :title="t('chat.rightSidebar.more')"
              :aria-label="t('chat.rightSidebar.more')"
              :aria-expanded="addMenuOpen ? 'true' : 'false'"
              data-testid="rs-more-trigger"
              @click="addMenuOpen = !addMenuOpen"
            >
              <Icon name="moreHorizontal" :size="14" />
              <span class="rs-more-btn__label">{{ t('chat.rightSidebar.more') }}</span>
            </button>
            <div
              v-if="addMenuOpen"
              ref="addMenuRef"
              class="rs-tabs__add-menu"
              role="menu"
              :aria-label="t('chat.rightSidebar.more')"
            >
              <p v-if="closedSecondaryTabs.length === 0" class="rs-tabs__add-empty">
                {{ t('chat.rightSidebar.addTabEmpty') }}
              </p>
              <button
                v-for="tab in closedSecondaryTabs"
                :key="tab.id"
                type="button"
                role="menuitem"
                @click="reopenTab(tab.id)"
              >
                <Icon :name="tab.icon" :size="13" />
                {{ tab.label }}
              </button>
            </div>
          </div>
          <button
            type="button"
            class="rs-icon-btn"
            :title="wide ? t('chat.rightSidebar.narrow') : t('chat.rightSidebar.widen')"
            @click="toggleWide"
          >
            <Icon :name="wide ? 'panel-right-open' : 'panel-right-close'" :size="14" />
          </button>
          <button
            ref="closeButtonRef"
            type="button"
            class="rs-icon-btn"
            :title="t('layout.panel.collapse')"
            @click="emit('close')"
          >
            <Icon name="x" :size="14" />
          </button>
        </div>
      </div>

      <div class="rs-body">
        <!-- 上下文 = 用量 / 压缩 / 本轮事实摘要（M1 起为主标签） -->
        <div v-if="activeTab === 'context'" class="rs-section" data-testid="rs-context">
          <div class="rs-run-head">
            <span class="rs-run-live" :class="{ 'is-on': streaming }">
              <i aria-hidden="true" />
              {{ t('chat.rightSidebar.tabs.context') }}
            </span>
          </div>
          <ChatContextMeter v-if="contextStatus" :status="contextStatus" />
          <p v-else class="rs-context-empty" data-testid="rs-context-empty">
            {{ t('chat.rightSidebar.contextEmpty') }}
          </p>
          <ul v-if="contextFacts.length > 0" class="rs-context-facts" data-testid="rs-context-facts">
            <li v-for="fact in contextFacts" :key="fact.id">
              <span>{{ fact.label }}</span>
              <b>{{ fact.count }}</b>
            </li>
          </ul>
        </div>

        <!-- 任务 = 本次会话的真实编排节点（计划步骤 / 子智能体 / 待审批）。
             数据源只有 plans.list + team.members + 对应事件流；没有节点时如实空态。 -->
        <div v-if="activeTab === 'evidence'" class="rs-section">
          <div class="rs-run-head">
            <span class="rs-run-live" :class="{ 'is-on': streaming }">
              <i aria-hidden="true" />
              {{ t('chat.rightSidebar.tabs.tasks') }}
            </span>
            <span v-if="runStatusText" class="rs-run-state" data-testid="rs-run-state">{{ runStatusText }}</span>
            <span class="rs-run-count">{{ tasks.length }}</span>
          </div>
          <p v-if="tasksError" class="rs-run-error" data-testid="rs-tasks-error">{{ tasksError }}</p>
          <div v-if="tasks.length === 0" class="rs-empty" data-testid="rs-tasks-empty">
            <Icon name="listChecks" :size="28" :opacity="0.3" />
            <p>{{ t('chat.rightSidebar.planTasksEmpty') }}</p>
          </div>
          <ol v-else class="rs-timeline" data-testid="rs-task-axis">
            <li
              v-for="(task, i) in tasks"
              :key="task.id || i"
              class="rs-timeline__item"
              :class="`rs-timeline__item--${task.status}`"
              :data-testid="`rs-task-${task.status}`"
            >
              <span class="rs-timeline__dot" />
              <div class="rs-timeline__content">
                <button
                  type="button"
                  class="rs-timeline__title rs-run-row"
                  :class="{ 'is-open': isRunRowOpen(task, i), 'is-static': !runRowHasBody(task) }"
                  :aria-expanded="runRowHasBody(task) ? (isRunRowOpen(task, i) ? 'true' : 'false') : undefined"
                  :disabled="!runRowHasBody(task)"
                  @click="toggleRunRow(task, i)"
                >
                  <Icon :name="runRowIcon(task)" :size="12" class="rs-run-row__icon" />
                  <span class="rs-run-row__text">{{ runRowTitle(task) }}</span>
                  <span class="rs-task-status" :class="`is-${task.status}`">{{ taskStatusLabel(task.status) }}</span>
                  <span v-if="tokenLabel(task)" class="rs-task-tokens">{{ tokenLabel(task) }}</span>
                  <Icon
                    v-if="runRowHasBody(task)"
                    name="chevronDown"
                    :size="12"
                    class="rs-run-row__chevron"
                    :class="{ 'is-open': isRunRowOpen(task, i) }"
                  />
                </button>
                <div v-if="task.detail" class="rs-timeline__detail">{{ task.detail }}</div>
                <div v-if="task.currentStep" class="rs-timeline__detail">{{ task.currentStep }}</div>
                <div v-if="dependsLabel(task)" class="rs-timeline__deps" data-testid="rs-task-deps">
                  {{ dependsLabel(task) }}
                </div>
                <div v-if="task.approvalId" class="rs-timeline__approval" data-testid="rs-task-approval">
                  <Icon name="shield" :size="11" />{{ task.approvalId }}
                </div>
                <div v-if="isRunRowOpen(task, i)" class="rs-run-body">
                  <div v-if="task.result" class="rs-run-block">
                    <span class="rs-run-block__label">{{ t('chat.rightSidebar.taskResult') }}</span>
                    <pre class="rs-run-pre">{{ task.result }}</pre>
                  </div>
                </div>
              </div>
            </li>
          </ol>
        </div>

        <!-- 子智能体轴：同一会话内每个 child session 的最新完成状态。
             不做多标签容器；从消息流点击子智能体卡时按 key 过滤。 -->
        <div v-if="activeTab === 'subagents'" class="rs-section">
          <div class="rs-run-head">
            <span class="rs-run-live" :class="{ 'is-on': runningSubagentCount > 0 }">
              <i aria-hidden="true" />
              {{ runningSubagentCount > 0
                ? t('chat.rightSidebar.subagentsLive', { n: runningSubagentCount })
                : t('chat.rightSidebar.tabs.subagents') }}
            </span>
            <span class="rs-run-count">{{ visibleSubagents.length }}</span>
          </div>
          <button
            v-if="subagentFilter"
            type="button"
            class="rs-subagent-filter"
            @click="subagentFilter = ''"
          >
            <Icon name="x" :size="11" />
            {{ t('chat.rightSidebar.subagentFilter', { key: shortSubagentKey(subagentFilter) }) }}
          </button>
          <div v-if="visibleSubagents.length === 0" class="rs-empty">
            <Icon name="boxes" :size="28" :opacity="0.3" />
            <p>{{ subagentFilter
              ? t('chat.rightSidebar.subagentFilterEmpty')
              : t('chat.rightSidebar.subagentsEmpty') }}</p>
          </div>
          <ul v-else class="rs-subagents">
            <li
              v-for="item in visibleSubagents"
              :key="item.key"
              class="rs-subagent"
              :class="`rs-subagent--${item.tone}`"
            >
              <span class="rs-subagent__dot" aria-hidden="true" />
              <div class="rs-subagent__body">
                <div class="rs-subagent__head">
                  <code class="rs-subagent__key" :title="item.key">{{ shortSubagentKey(item.key) }}</code>
                  <span class="rs-subagent__status">{{ subagentStatusLabel(item.tone) }}</span>
                </div>
                <p v-if="item.summary" class="rs-subagent__summary">{{ item.summary }}</p>
                <time v-if="item.ts" class="rs-subagent__time" :datetime="subagentIso(item.ts)">{{ subagentTime(item.ts) }}</time>
              </div>
            </li>
          </ul>
        </div>

        <!-- 历史产物 -->
        <div v-if="activeTab === 'artifacts'" class="rs-section">
          <!-- 诊断条：本次会话已有产物但未载入侧边栏（重连后、索引尚未就绪等）。
               作为兜底入口，避免「生成了文件却看不到」的死路。 -->
          <div v-if="diagnosticList.length > 0" class="rs-diagnostic">
            <Icon name="alertTriangle" :size="14" />
            <span>{{ t('chat.rightSidebar.artifactsDiagnostic', { count: diagnosticList.length }) }}</span>
            <button type="button" class="rs-diagnostic__retry" @click="emit('retryArtifacts')">
              <Icon name="refresh" :size="12" />{{ t('chat.rightSidebar.artifactsReload') }}
            </button>
          </div>

          <div v-if="artifacts.length === 0" class="rs-empty rs-empty--artifacts">
            <Icon name="fileStack" :size="28" :opacity="0.3" />
            <p class="rs-empty__lead">{{ t('chat.rightSidebar.artifactsEmptyLead') }}</p>
            <p class="rs-empty__sub">{{ t('chat.rightSidebar.artifactsEmptySub') }}</p>
            <div class="rs-empty__actions">
              <!-- A running turn owns the session; offering "send a task" here would
                   conflict with it, so surface the running state instead of a dead CTA. -->
              <span v-if="streaming" class="rs-empty__hint">
                {{ t('chat.rightSidebar.artifactsRunningHint') }}
              </span>
              <button v-else type="button" class="rs-empty__btn" @click="emit('compose')">
                <Icon name="pencil" :size="13" />{{ t('chat.rightSidebar.artifactsCompose') }}
              </button>
              <button type="button" class="rs-empty__btn rs-empty__btn--ghost" @click="emit('retryArtifacts')">
                <Icon name="refresh" :size="13" />{{ t('chat.rightSidebar.artifactsReload') }}
              </button>
            </div>
          </div>

          <ul v-else class="rs-artifact-list">
            <li v-for="a in artifacts" :key="artifactKey(a)" class="rs-artifact">
              <span
                class="rs-artifact__type-dot"
                :class="`rs-artifact__type-dot--${statusFor(a)}`"
                :title="statusTitle(a)"
                aria-hidden="true"
              />
              <Icon :name="classify(a).icon" :size="16" :style="{ color: classify(a).colorVar }" />
              <div class="rs-artifact__info">
                <div class="rs-artifact__name" :title="a.name || a.path">{{ a.name || artifactBasename(a.path) }}</div>
                <div
                  class="rs-artifact__path"
                  :title="a.path || undefined"
                >{{ a.path ? formatPathForDisplay(a.path) : formatLabel(a) }}</div>
              </div>
              <span class="rs-artifact__format" :style="{ color: classify(a).colorVar }">
                {{ formatLabel(a) }}
              </span>
              <button
                type="button"
                class="rs-artifact__btn"
                :title="t('chat.rightSidebar.artifactOpenInApp')"
                @click="emit('openArtifact', a)"
              >
                <Icon name="edit" :size="13" />
              </button>
              <button
                type="button"
                class="rs-artifact__btn"
                :title="t('chat.rightSidebar.artifactOpenSystem')"
                @click="emit('openArtifactSystem', a)"
              >
                <Icon name="appWindow" :size="13" />
              </button>
              <div class="rs-artifact__menu-wrap">
                <button
                  type="button"
                  class="rs-artifact__btn"
                  :title="t('chat.rightSidebar.artifactMore')"
                  aria-haspopup="menu"
                  :aria-expanded="openMenuKey === artifactKey(a)"
                  @click.stop="toggleMenu(a)"
                >
                  <Icon name="moreHorizontal" :size="14" />
                </button>
                <ul v-if="openMenuKey === artifactKey(a)" class="rs-artifact__menu" role="menu">
                  <li role="none">
                    <button type="button" role="menuitem" @click="previewArtifact(a)">
                      <Icon name="eye" :size="14" /><span>{{ t('chat.rightSidebar.artifactPreview') }}</span>
                    </button>
                  </li>
                  <li role="none">
                    <button type="button" role="menuitem" @click="editArtifact(a)">
                      <Icon name="edit" :size="14" /><span>{{ t('chat.rightSidebar.artifactEdit') }}</span>
                    </button>
                  </li>
                  <li role="none">
                    <button type="button" role="menuitem" @click="openArtifactSystemAction(a)">
                      <Icon name="appWindow" :size="14" /><span>{{ t('chat.rightSidebar.artifactSystemOpen') }}</span>
                    </button>
                  </li>
                  <li role="none">
                    <button type="button" role="menuitem" @click="copyArtifactPath(a)">
                      <Icon name="copy" :size="14" /><span>{{ t('chat.rightSidebar.artifactCopyPath') }}</span>
                    </button>
                  </li>
                </ul>
              </div>
            </li>
          </ul>
        </div>

        <!-- 文件更改 -->
        <div v-if="activeTab === 'changes'" class="rs-section">
          <div v-if="changes.length === 0" class="rs-empty">
            <Icon name="fork" :size="28" :opacity="0.3" />
            <p>{{ t('chat.rightSidebar.changesEmpty') }}</p>
          </div>
          <ul v-else class="rs-change-list">
            <li v-for="c in changes" :key="c.path" class="rs-change">
              <Icon :name="changeIcon(c)" :size="14" />
              <span class="rs-change__path" :title="c.path">{{ c.name || c.path }}</span>
              <span v-if="c.additions > 0" class="rs-change__add">+{{ c.additions }}</span>
              <span v-if="c.deletions > 0" class="rs-change__del">-{{ c.deletions }}</span>
            </li>
          </ul>
        </div>

        <!-- 后台任务（task #20 次级标签）：编排 runs + 交付流水线 + 产物/改动复用。
             无状态展示组件，切走即卸载不持有计时器。 -->
        <div v-if="activeTab === 'bgTasks'" class="rs-section" data-testid="rs-bg-tasks">
          <BackgroundTaskTab
            :runs="bgRuns"
            :now="bgNow"
            :artifacts="artifacts"
            :changes="changes"
          />
        </div>

        <!-- 文件树：IDE 式项目资源管理器（可展开 / 双击打开 / 右键菜单） -->
        <div v-if="activeTab === 'files'" class="rs-section rs-section--explorer">
          <FileExplorerPanel :root-path="rootPath || ''" :scope-id="sessionKey" />
        </div>

        <!-- 侧聊天：独立会话键的第二对话。保持挂载（v-show）以免切走标签时
             丢掉正在流式输出的回复；关闭该标签才真正卸载并退订事件。 -->
        <div
          v-if="openSecondaryTabs.includes('sideChat')"
          v-show="activeTab === 'sideChat'"
          class="rs-section rs-section--sidechat"
        >
          <SideChatPanel :main-session-key="sessionKey || ''" />
        </div>
      </div>
    </aside>
  </Transition>

  <!-- 折叠按钮（侧边栏关闭时显示在右边缘）。
       2026-12-03 重设计：右缘竖排文字条 → 44×44 图标按钮，title/aria-label 保持动作名，
       短标签只在悬停或键盘聚焦时浮出（见 .rs-toggle__label）。 -->
  <button
    v-if="!open && toggleVisible"
    type="button"
    class="rs-toggle"
    data-testid="rs-toggle"
    :title="t('layout.panel.expand')"
    :aria-label="t('layout.panel.expand')"
    @click="emit('open')"
  >
    <Icon name="panel-right-open" :size="18" />
    <span class="rs-toggle__label" aria-hidden="true">{{ t('layout.panel.expand') }}</span>
  </button>
</template>

<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from 'vue'
import { vRovingTabs } from '@/directives/rovingTabs'
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import type { IconName } from '@/utils/icons'
import { useDocumentEvent } from '@/composables/useDocumentEvent'
import { useDialogA11y } from '@/composables/useDialogA11y'
import type { ArtifactPayload } from '@/types/rpc'
import type { ContextStatus } from '@/composables/chat/useChatUsageWidget'
import type { SubagentPanelEntry, SubagentTone } from '@/utils/chat/subagent'
import type { TaskAxisNode, TaskAxisStatus } from '@/utils/chat/taskAxis'
import { absoluteTime, isoTime } from '@/utils/messageTime'
import { formatPathForDisplay } from '@/utils/displayPath'
import { classifyArtifact, type ArtifactKindDescriptor } from '@/utils/artifactKind'
import { useToasts } from '@/composables/useToasts'
import {
  RIGHT_PANEL_DEFAULT_WIDTH,
  RIGHT_PANEL_MIN_WIDTH,
  usePanelResize,
} from '@/composables/usePanelResize'
import { useShellLayoutStore } from '@/stores/shellLayout'
import type { OrchestrationRun } from '@/composables/chat/useOrchestrationRuns'
import ChatContextMeter from './ChatContextMeter.vue'
import FileExplorerPanel from './FileExplorerPanel.vue'
import SideChatPanel from './SideChatPanel.vue'
import BackgroundTaskTab from './BackgroundTaskTab.vue'

/** 任务轴节点：计划步骤 / 子智能体 / 待审批（数据契约见 `utils/chat/taskAxis`） */
export type RsTask = TaskAxisNode

export type RsArtifact = ArtifactPayload & { openable?: boolean }

export interface RsChange {
  path: string
  name?: string
  additions: number
  deletions: number
  kind?: 'created' | 'modified' | 'deleted'
}

/** 子智能体轴的一行：来自会话内 subagent_completion 消息，不新增 RPC。 */
export type RsSubagent = SubagentPanelEntry

const props = withDefaults(defineProps<{
  open: boolean
  /** 可用宽度不足时由 ChatView 置 true：面板升级为带遮罩的模态抽屉。 */
  modal?: boolean
  tasks: RsTask[]
  /** 任务轴读取失败的如实说明（空 = 最近一次读取成功；与空态分开呈现） */
  tasksError?: string
  /** 计划运行状态（`queued/running/paused/...`；空串 = 本会话没有计划运行） */
  runStatus?: string
  subagents?: RsSubagent[]
  artifacts: RsArtifact[]
  changes: RsChange[]
  /** 诊断：有产物但未载入侧边栏（如重连后索引未就绪）。 */
  diagnostics?: string[]
  /** 是否正在流式输出（当前 turn 实时写入产物）。 */
  streaming?: boolean
  /** 流式期间经 session.event.artifact 出现的产物 key 集合。 */
  liveKeys?: string[]
  /** 后端已有更新版本、侧边栏仍指向旧内容的产物 key 集合。 */
  staleKeys?: string[]
  /**
   * 当前会话绑定的项目根目录；空字符串 = 未绑定。
   *
   * 历史缺陷：文件树此前只发 `{ path: '' }`，后端按 `USERPROFILE` → `HOME` 回退，
   * 于是「工作区目录」实际列的是 C:\Users\<user>（AppData/Cookies/Desktop…），
   * 不是用户正在做的项目。现在的真实链路是：本 prop 透传给
   * `FileExplorerPanel` 的 `rootPath`；面板 `sandbox.path.list` 只发 `{ path: rootAbs }`
   * （`sandbox.path.create-directory` 才另发 `basePath`），后端 `sandbox_path_root()`
   * 已收敛到 `Workspace::resolve(None).root`（不再是 USERPROFILE）。
   * 绑定状态不靠本 prop 推断：`FileExplorerPanel.ensureRoot()` 会带
   * `sessionKey` + `projectPath` 调 `workspace.status`，以返回的 `bound` / `guidance`
   * 为唯一判据，未绑定时显式提示「这是应用默认落点，不是你的项目」。
   * 旧注释里「把真实根透给 list 的 basePath」的说法已失效，勿据此改实现。
   */
  rootPath?: string
  /** 当前会话键（项目树打开文件时归属到该会话作用域） */
  sessionKey?: string
  /** 上下文用量（M1 检查器「上下文」主标签；缺失时如实显示空态）。 */
  contextStatus?: ContextStatus | null
  /** 检查器头部「工作台」入口是否可点（有可打开的产物/工作台项）。 */
  workbenchAvailable?: boolean
  /** 工作台占用右槽时隐藏折叠入口，避免从同一右槽再开一个检查器。 */
  toggleVisible?: boolean
  /** 外部请求切换标签（输入框「+」→ 我的产物 / 工作区文件 / 侧聊天）。 */
  focusTab?: RsTabId
  /** 每次请求递增：同一个标签连续点两次也要生效。 */
  focusSeq?: number
  /** 从消息流点击子智能体卡时传入 child session key；空串表示不过滤。 */
  focusSubagentKey?: string
  /**
   * 后台任务标签（task #20）：编排 runs 由 ChatView 的 useOrchestrationRuns
   * 实例经 props 下发（模块级 sessionRuns 是共享的，但实例 ref 不跟踪彼此的
   * 数组替换，双实例会看到两份不同步的列表），`bgNow` 同 `orchestrationNow`。
   */
  bgRuns?: OrchestrationRun[]
  bgNow?: number
}>(), {
  // 布尔 prop 缺省会被 Vue 转成 false；这里显式默认 true，保留关闭态折叠入口。
  toggleVisible: true,
  bgRuns: () => [],
  bgNow: 0,
})

const emit = defineEmits<{
  close: []
  open: []
  openArtifact: [a: RsArtifact]
  openArtifactSystem: [a: RsArtifact]
  retryArtifacts: []
  compose: []
  openWorkbench: []
}>()

const { t } = useI18n()

// 模态抽屉：焦点困在面板内、Esc 关闭、关闭后焦点回到打开它的元素。
// 仅在 overlay 模式启用；并排分栏时不注册全局键盘所有权，避免抢走 Esc。
const panelRef = ref<HTMLElement | null>(null)
const closeButtonRef = ref<HTMLButtonElement | null>(null)
const modalOpen = computed(() => props.open && props.modal === true)
useDialogA11y(panelRef, modalOpen, () => emit('close'), {
  initialFocus: closeButtonRef,
})

// 关闭后必须回到一个**仍然存在**的宿主：打开时 `.rs-toggle` 被 v-if 卸载，
// `useDialogA11y` 回焦时它已不在文档里，焦点会落回 body。这里按当下可见性
// 依次找顶栏溢出触发器（≤820 的工作台入口宿主）→ 右边缘浮条（>820）→
// composer 的工作台入口，保证 focus 不落在 body。
const FOCUS_RETURN_SELECTORS = [
  '[data-testid="topbar-overflow-trigger"]',
  '[data-testid="rs-toggle"]',
  '[data-testid="composer-mobile-workbench"]',
  '[data-testid="composer-workbench-entry"]',
] as const

function focusReturnHost(): void {
  for (const selector of FOCUS_RETURN_SELECTORS) {
    const target = [...document.querySelectorAll<HTMLElement>(selector)]
      .find(element => element.getClientRects().length > 0)
    if (!target) continue
    target.focus({ preventScroll: true })
    return
  }
}

watch(modalOpen, (open, wasOpen) => {
  if (open || !wasOpen) return
  void nextTick(focusReturnHost)
})

// ── 运行流：可展开行 ──
// 默认只展开「正在跑」和「出错」的行：整段输出全铺开会把侧栏变成一堵墙，
// 但用户要能一眼看到失败原因与实时输出，所以这两类默认打开。
const openRunRows = ref<Set<string>>(new Set())
function runRowKey(task: RsTask, index: number): string {
  // 优先稳定 id；没有 id 的历史步骤用「kind:title」，**不用下标** ——
  // 流式追加会把下标整体挪位，用下标会让"刚收起的那条"变成另一条。
  // `index` 只在标题也为空时兜底（理论上不会发生）。
  return task.id || `${task.kind || 'step'}:${task.title || index}`
}
function runRowHasBody(task: RsTask): boolean {
  return Boolean(task.result)
}
function isRunRowOpen(task: RsTask, index: number): boolean {
  if (!runRowHasBody(task)) return false
  const key = runRowKey(task, index)
  if (openRunRows.value.has(key)) return true
  return (task.status === 'running' || task.status === 'error') && !openRunRows.value.has(`closed:${key}`)
}
function toggleRunRow(task: RsTask, index: number) {
  if (!runRowHasBody(task)) return
  const key = runRowKey(task, index)
  const next = new Set(openRunRows.value)
  if (isRunRowOpen(task, index)) {
    next.delete(key)
    next.add(`closed:${key}`)
  } else {
    next.delete(`closed:${key}`)
    next.add(key)
  }
  openRunRows.value = next
}
function runRowIcon(task: RsTask): IconName {
  if (task.kind === 'subagent') return 'boxes'
  if (task.kind === 'approval') return 'shield'
  return 'listChecks'
}
/** 节点标题就是后端真实标题（不再由展示层补「思考 / 执行总结」这类本地化假标题） */
function runRowTitle(task: RsTask): string {
  return task.title
}

const TASK_STATUS_KEYS: Record<TaskAxisStatus, string> = {
  pending: 'chat.rightSidebar.taskStatus.pending',
  running: 'chat.rightSidebar.taskStatus.running',
  done: 'chat.rightSidebar.taskStatus.done',
  error: 'chat.rightSidebar.taskStatus.error',
  blocked: 'chat.rightSidebar.taskStatus.blocked',
  skipped: 'chat.rightSidebar.taskStatus.skipped',
  waiting: 'chat.rightSidebar.taskStatus.waiting',
}
function taskStatusLabel(status: TaskAxisStatus): string {
  return String(t(TASK_STATUS_KEYS[status]))
}

/** 真实 token 用量；null = 后端未上报（不显示，也不补 0） */
function tokenLabel(task: RsTask): string {
  if (task.kind !== 'subagent' || typeof task.tokensUsed !== 'number') return ''
  return String(t('chat.rightSidebar.taskTokenUsage', { n: formatTokenCount(task.tokensUsed) }))
}

function formatTokenCount(value: number): string {
  if (!Number.isFinite(value) || value < 0) return ''
  if (value < 1000) return String(value)
  if (value < 1_000_000) {
    const k = value / 1000
    return `${k < 10 ? k.toFixed(1) : Math.round(k)}k`
  }
  return `${(value / 1_000_000).toFixed(1)}m`
}

/** 计划步骤之间的真实依赖边（`dependsOn` 只在计划快照里存在，别处不伪造） */
const planTitleById = computed(() => {
  const map = new Map<string, string>()
  for (const task of props.tasks) {
    if (task.kind !== 'plan-step') continue
    const stepId = task.id.split(':').pop() || ''
    if (stepId) map.set(stepId, task.title)
  }
  return map
})
function dependsLabel(task: RsTask): string {
  if (!task.dependsOn || task.dependsOn.length === 0) return ''
  const titles = task.dependsOn.map(id => planTitleById.value.get(id) || id)
  return String(t('chat.rightSidebar.taskDependsOn', { deps: titles.join(' · ') }))
}

const RUN_STATUS_KEYS = new Set([
  'queued', 'running', 'paused', 'blocked', 'completed',
  'cancelled', 'superseded', 'partial', 'failed',
])
const runStatusText = computed(() => {
  const status = String(props.runStatus || '')
  if (!status || !RUN_STATUS_KEYS.has(status)) return ''
  return String(t(`chat.planRun.status.${status}`))
})

const PRIMARY_TAB_IDS = ['context', 'files', 'changes', 'evidence'] as const
const SECONDARY_TAB_IDS = ['subagents', 'artifacts', 'sideChat', 'bgTasks'] as const
export type RsPrimaryTab = (typeof PRIMARY_TAB_IDS)[number]
export type RsSecondaryTab = (typeof SECONDARY_TAB_IDS)[number]
export type RsTabId = RsPrimaryTab | RsSecondaryTab
const TABS_STORAGE_KEY = 'marguerite-right-sidebar-tabs'
const TABS_STORAGE_VERSION = 2

function isPrimaryTab(value: unknown): value is RsPrimaryTab {
  return typeof value === 'string' && (PRIMARY_TAB_IDS as readonly string[]).includes(value)
}
function isSecondaryTab(value: unknown): value is RsSecondaryTab {
  return typeof value === 'string' && (SECONDARY_TAB_IDS as readonly string[]).includes(value)
}

// 主标签（四个）的活动轴写入 shell store（right.v1）：从工作台回落时能恢复
// 上次的标签；次级标签（更多）的活动轴留在本组件，不影响主标签偏好。
const shellStore = useShellLayoutStore()
const activePrimaryTab = computed<RsPrimaryTab>(() => shellStore.rightTab)

interface StoredSecondaryTabs {
  openSecondary: RsSecondaryTab[]
  activeSecondary: RsSecondaryTab | null
}

/** 读取次级标签；兼容旧的多标签容器（{ open, active }）。 */
function loadStoredSecondaryTabs(): StoredSecondaryTabs {
  const fallback: StoredSecondaryTabs = { openSecondary: [], activeSecondary: null }
  try {
    const raw = localStorage.getItem(TABS_STORAGE_KEY)
    if (!raw) return fallback
    const parsed = JSON.parse(raw) as {
      version?: unknown
      openSecondary?: unknown
      activeSecondary?: unknown
      open?: unknown
      active?: unknown
    }
    const source = parsed.version === TABS_STORAGE_VERSION && Array.isArray(parsed.openSecondary)
      ? parsed.openSecondary
      : Array.isArray(parsed.open)
        ? parsed.open
        : []
    const openSecondary = source
      .filter(isSecondaryTab)
      .filter((id, index, list) => list.indexOf(id) === index)
    const candidate = isSecondaryTab(parsed.activeSecondary)
      ? parsed.activeSecondary
      : isSecondaryTab(parsed.active)
        ? parsed.active
        : null
    return {
      openSecondary,
      activeSecondary: candidate && openSecondary.includes(candidate) ? candidate : null,
    }
  } catch {
    return fallback
  }
}

function saveSidebarTabs() {
  try {
    localStorage.setItem(TABS_STORAGE_KEY, JSON.stringify({
      version: TABS_STORAGE_VERSION,
      openSecondary: openSecondaryTabs.value,
      activeSecondary: activeSecondaryTab.value,
    }))
  } catch {
    /* private mode */
  }
}

const storedTabs = loadStoredSecondaryTabs()
const openSecondaryTabs = ref<RsSecondaryTab[]>(storedTabs.openSecondary)
const activeSecondaryTab = ref<RsSecondaryTab | null>(storedTabs.activeSecondary)
const activeTab = computed<RsTabId>(() => activeSecondaryTab.value ?? activePrimaryTab.value)
const addMenuOpen = ref(false)
const addMenuRef = ref<HTMLElement | null>(null)
const addTabBtnRef = ref<HTMLButtonElement | null>(null)
const tabScrollRef = ref<HTMLElement | null>(null)
const subagentFilter = ref('')

// 外部「+」菜单请求的标签切换：按 focusSeq 触发，避免同标签重复点击失效。
// seq=0 是 ChatView 的初始占位，不是真实请求；不能拿它覆盖已持久化的主标签。
watch(
  () => [props.focusTab, props.focusSeq] as const,
  ([tab, seq]) => {
    if (!tab || typeof seq !== 'number' || seq <= 0) return
    selectTab(tab)
  },
  { immediate: true },
)
// 子智能体卡点击：打开对应轴并按 child session 过滤；与 focusSeq 同步，
// 这样连续点同一张卡也会重新聚焦（清掉用户手动清除过的过滤）。
watch(
  () => [props.focusSubagentKey, props.focusSeq] as const,
  ([key]) => {
    if (!key) return
    selectTab('subagents')
    subagentFilter.value = key
  },
  { immediate: true },
)
watch([openSecondaryTabs, activeSecondaryTab], saveSidebarTabs)
watch(activeTab, () => {
  void nextTick(() => {
    const el = tabScrollRef.value?.querySelector<HTMLElement>('.rs-tab--active')
    if (el && typeof el.scrollIntoView === 'function') {
      el.scrollIntoView({ block: 'nearest', inline: 'nearest' })
    }
  })
})

useDocumentEvent('pointerdown', event => {
  if (!addMenuOpen.value) return
  const target = event.target as Node | null
  if (target && (addMenuRef.value?.contains(target) || addTabBtnRef.value?.contains(target))) return
  addMenuOpen.value = false
})
useDocumentEvent('keydown', event => {
  if (event.key !== 'Escape' || !addMenuOpen.value) return
  event.stopPropagation()
  addMenuOpen.value = false
})

function ensureTabOpen(tab: RsTabId) {
  if (isSecondaryTab(tab) && !openSecondaryTabs.value.includes(tab)) {
    openSecondaryTabs.value = [...openSecondaryTabs.value, tab]
  }
}

/** 次级标签可关闭；四个主标签常驻，不提供关闭按钮。 */
function closeTab(tab: RsTabId) {
  if (!isSecondaryTab(tab)) return
  openSecondaryTabs.value = openSecondaryTabs.value.filter(id => id !== tab)
  if (activeSecondaryTab.value === tab) activeSecondaryTab.value = null
  if (tab === 'subagents') subagentFilter.value = ''
  addMenuOpen.value = false
}

function reopenTab(tab: RsTabId) {
  selectTab(tab)
  addMenuOpen.value = false
  if (tab === 'subagents' && props.focusSubagentKey) {
    subagentFilter.value = props.focusSubagentKey
  }
}

function selectTab(tab: RsTabId) {
  if (isSecondaryTab(tab)) {
    ensureTabOpen(tab)
    activeSecondaryTab.value = tab
  } else if (isPrimaryTab(tab)) {
    activeSecondaryTab.value = null
    shellStore.setRightTab(tab)
  }
  if (tab === 'subagents') subagentFilter.value = ''
}

/** 工具按钮 / 外部 focus：打开（或聚焦）侧聊天轴。 */
function openSideChat() {
  selectTab('sideChat')
}

const visibleSubagents = computed(() => (
  subagentFilter.value
    ? (props.subagents ?? []).filter(item => item.key === subagentFilter.value)
    : (props.subagents ?? [])
))
const runningSubagentCount = computed(() => (
  (props.subagents ?? []).filter(item => item.tone === 'run').length
))

function shortSubagentKey(key: string): string {
  return key.length > 34 ? `${key.slice(0, 16)}…${key.slice(-12)}` : key
}

function subagentStatusLabel(tone: SubagentTone): string {
  if (tone === 'ok') return t('chat.subagentCard.statusDone')
  if (tone === 'err') return t('chat.subagentCard.statusFailed')
  if (tone === 'run') return t('chat.subagentCard.statusRunning')
  return t('chat.subagentCard.statusIdle')
}

function subagentTime(ts: string | number | null | undefined): string {
  return absoluteTime(ts)
}

function subagentIso(ts: string | number | null | undefined): string {
  return isoTime(ts)
}
// Persist width across mounts so navigating away and back keeps the chosen
// layout instead of resetting to the narrow column.
// 宽度改由 usePanelResize 统一管理（拖拽 / 键盘 / clamp / localStorage），
// 会话列在 ChatView 里读同一份宽度向左让位。
const {
  width: panelWidth,
  maxWidth: panelMaxWidth,
  resizing,
  startResize,
  onResizeKeydown,
  setWidth,
} = usePanelResize()
/** 「加宽」按钮现在只是把宽度设成 420px（再点回到默认 300px），不再走独立 class。 */
const wide = computed(() => panelWidth.value >= 400)
function toggleWide() {
  setWidth(wide.value ? RIGHT_PANEL_DEFAULT_WIDTH : 420)
}

const runningTaskCount = computed(() =>
  props.tasks.filter(task => task.status === 'running').length)

// 后台任务徽标只数「此刻真在跑」的编排；产物/改动计数在下面小节复用既有 props。
const bgRunningCount = computed(() =>
  (props.bgRuns ?? []).filter(run => run.status === 'running').length)

// 四个主标签常驻；次级标签（更多）只在打开时追加，可关闭。
const allTabs = computed(() => [
  { id: 'context' as const, label: t('chat.rightSidebar.tabs.context'), icon: 'gauge' as IconName, count: 0 },
  { id: 'files' as const, label: t('chat.rightSidebar.tabs.files'), icon: 'listTree' as IconName, count: 0 },
  { id: 'changes' as const, label: t('chat.rightSidebar.tabs.changes'), icon: 'fork' as IconName, count: props.changes.length },
  { id: 'evidence' as const, label: t('chat.rightSidebar.tabs.evidence'), icon: 'listChecks' as IconName, count: runningTaskCount.value },
  { id: 'subagents' as const, label: t('chat.rightSidebar.tabs.subagents'), icon: 'boxes' as IconName, count: (props.subagents ?? []).length },
  { id: 'artifacts' as const, label: t('chat.rightSidebar.tabs.artifacts'), icon: 'fileText' as IconName, count: props.artifacts.length },
  { id: 'sideChat' as const, label: t('chat.sideChat.title'), icon: 'chat' as IconName, count: 0 },
  { id: 'bgTasks' as const, label: t('chat.rightSidebar.tabs.bgTasks'), icon: 'timer' as IconName, count: bgRunningCount.value },
])
const primaryTabs = computed(() => allTabs.value.filter(tab => isPrimaryTab(tab.id)))
const tabs = computed(() => [
  ...primaryTabs.value,
  ...allTabs.value.filter(
    tab => isSecondaryTab(tab.id) && openSecondaryTabs.value.includes(tab.id),
  ),
])
const closedSecondaryTabs = computed(() => allTabs.value.filter(
  tab => isSecondaryTab(tab.id) && !openSecondaryTabs.value.includes(tab.id),
))

/** 上下文主标签的事实行：只显示真实存在的计数，零值不占位。 */
const contextFacts = computed(() => {
  const facts: Array<{ id: string; label: string; count: number }> = []
  if (runningTaskCount.value > 0) {
    facts.push({
      id: 'evidence',
      label: t('chat.rightSidebar.tabs.evidence'),
      count: runningTaskCount.value,
    })
  }
  if (props.artifacts.length > 0) {
    facts.push({
      id: 'artifacts',
      label: t('chat.rightSidebar.tabs.artifacts'),
      count: props.artifacts.length,
    })
  }
  if (props.changes.length > 0) {
    facts.push({
      id: 'changes',
      label: t('chat.rightSidebar.tabs.changes'),
      count: props.changes.length,
    })
  }
  return facts
})

// 文件树已抽到 `FileExplorerPanel`（IDE 式：懒加载展开、双击打开编辑器、
// 右键菜单走真实 RPC）。这里不再保留「进入目录 + 返回键」的浏览器式实现。

/** Stable key: prefer id, then download_url, then path+name. */
function artifactKey(a: RsArtifact): string {
  return String(a.id || a.download_url || `${a.path}|${a.name}`)
}

function artifactBasename(path?: string): string {
  const tail = String(path || '').split(/[\\/]/).pop() || 'file'
  return tail.split(/[?#]/)[0]
}

/**
 * Diagnostics arrive optional from the parent; normalise once so the template
 * never has to guard, and an absent prop reads as "nothing wrong" rather than
 * throwing on `.length`.
 */
const diagnosticList = computed(() => props.diagnostics ?? [])

/** Cache the classifier per artifact so the template's triple call stays cheap. */
const classifyCache = new WeakMap<object, ArtifactKindDescriptor>()
function classify(a: RsArtifact): ArtifactKindDescriptor {
  const cached = classifyCache.get(a)
  if (cached) return cached
  const name = a.name || artifactBasename(a.path || '')
  const result = classifyArtifact(name, a.mime || a.content_type)
  classifyCache.set(a, result)
  return result
}

function formatLabel(a: RsArtifact): string {
  const d = classify(a)
  if (d.format) return d.format
  return d.label
}

function changeIcon(c: RsChange): IconName {
  if (c.kind === 'created') return 'plus'
  if (c.kind === 'deleted') return 'trash'
  return 'edit'
}

const { pushToast } = useToasts()

type ArtifactStatus = 'ready' | 'updating' | 'stale'

// 用 Set 包裹父级传入的 key 集合，把每行状态查询降到 O(1)。
const liveKeysSet = computed(() => new Set(props.liveKeys ?? []))
const staleKeysSet = computed(() => new Set(props.staleKeys ?? []))

/** 派生单行的状态点语义：更新中 > 已过期 > 就绪。 */
function statusFor(a: RsArtifact): ArtifactStatus {
  if (props.streaming && liveKeysSet.value.has(artifactKey(a))) return 'updating'
  if (staleKeysSet.value.has(artifactKey(a))) return 'stale'
  return 'ready'
}

const STATUS_LABEL_KEYS: Record<ArtifactStatus, string> = {
  ready: 'chat.rightSidebar.statusReady',
  updating: 'chat.rightSidebar.statusUpdating',
  stale: 'chat.rightSidebar.statusStale',
}
function statusTitle(a: RsArtifact): string {
  return String(t(STATUS_LABEL_KEYS[statusFor(a)]))
}

// 「更多」菜单：同一时刻仅允许展开一行，点击外部或按 Escape 收起。
const openMenuKey = ref<string | null>(null)
function toggleMenu(a: RsArtifact) {
  const key = artifactKey(a)
  openMenuKey.value = openMenuKey.value === key ? null : key
}
function closeMenu() {
  openMenuKey.value = null
}
function onDocumentClick(e: MouseEvent) {
  // 点击落在某行菜单容器内时不关闭，交由各菜单项自行处理。
  const target = e.target as HTMLElement | null
  if (target && target.closest('.rs-artifact__menu-wrap')) return
  closeMenu()
}
function onDocumentKeydown(e: KeyboardEvent) {
  if (e.key === 'Escape') closeMenu()
}
onMounted(() => {
  document.addEventListener('click', onDocumentClick)
  document.addEventListener('keydown', onDocumentKeydown)
})
onUnmounted(() => {
  document.removeEventListener('click', onDocumentClick)
  document.removeEventListener('keydown', onDocumentKeydown)
})

function previewArtifact(account: RsArtifact) {
  emit('openArtifact', account)
  closeMenu()
}
function editArtifact(account: RsArtifact) {
  emit('openArtifact', account)
  closeMenu()
}
function openArtifactSystemAction(account: RsArtifact) {
  emit('openArtifactSystem', account)
  closeMenu()
}
function copyArtifactPath(account: RsArtifact) {
  const text = account.path || account.name || ''
  if (!text) {
    closeMenu()
    return
  }
  navigator.clipboard.writeText(text).then(
    () => pushToast(String(t('chat.rightSidebar.artifactCopied')), { tone: 'ok', duration: 1600 }),
    () => pushToast(String(t('chat.rightSidebar.artifactCopyFailed')), { tone: 'danger', duration: 2000 }),
  )
  closeMenu()
}
</script>

<style scoped>
.rs-toggle {
  position: fixed;
  /* 工作台展开时右移工作台宽度，避免两者重叠（实测右侧栏会盖住工作台标题栏） */
  right: max(0px, env(safe-area-inset-right, 0px));
  top: 50%;
  transform: translateY(-50%);
  z-index: var(--layer-workbench);
  display: flex;
  align-items: center;
  justify-content: center;
  /* 右缘图标按钮（2026-12-03 重设计）：竖排中文压成 44×44 图标钮，
     短标签改为悬停/聚焦时在左侧浮出的气泡，不再占用右缘竖条高度。
     44×44 与 shell-a11y.css 短窗口档同构，满足 e2e「主按钮 ≥28px」守卫。 */
  width: var(--shell-rail-width, 44px);
  height: var(--shell-rail-width, 44px);
  border: 1px solid var(--border);
  border-right: none;
  border-radius: var(--radius-md) 0 0 var(--radius-md);
  background: var(--bg-elevated);
  color: var(--text-muted);
  cursor: pointer;
  transition: background var(--dur-fast, 120ms) var(--ease-standard), color var(--dur-fast, 120ms) var(--ease-standard);
}

/* 悬停浮出的短标签：排版（--fs-xs / 行高 / 字距 / 颜色）仍由 shell-a11y.css
   的 `#app .rs-toggle__label` 统一持有，这里只管几何与显隐。
   绝对定位不撑开按钮，因此 scrollHeight === clientHeight，不触发「竖排标签被裁」守卫。 */
.rs-toggle__label {
  position: absolute;
  right: calc(100% + var(--sp-2, 8px));
  top: 50%;
  transform: translate(4px, -50%);
  padding: var(--sp-1, 4px) var(--sp-2, 8px);
  border: 1px solid var(--border);
  border-radius: var(--radius-pill, 999px);
  background: var(--bg-elevated);
  box-shadow: var(--shadow-xs);
  white-space: nowrap;
  opacity: 0;
  pointer-events: none;
  transition: opacity var(--dur-fast, 120ms) var(--ease-standard),
    transform var(--dur-fast, 120ms) var(--ease-standard);
}
.rs-toggle:hover {
  background: var(--bg-hover);
  color: var(--text);
}
.rs-toggle:hover .rs-toggle__label,
.rs-toggle:focus-visible .rs-toggle__label {
  transform: translate(0, -50%);
  opacity: 1;
}
.rs-toggle:focus-visible {
  outline: none;
  box-shadow: var(--focus-ring);
}

.rs-panel {
  position: fixed;
  right: var(--workbench-inset-right, 0);
  top: var(--shell-topbar-h, 0);
  bottom: 0;
  /* 宽度由 usePanelResize 控制（300–420 + 持久化），不再写死 300px */
  width: var(--rs-panel-w, 300px);
  z-index: var(--layer-workbench);
  display: flex;
  flex-direction: column;
  background: var(--bg-elevated);
  border-left: 1px solid var(--border);
  box-shadow: -4px 0 24px color-mix(in srgb, var(--bg) 50%, transparent);
  /* 窄面板下用容器查询压缩标签（见文末），保证四个主标签 + 更多都看得见。 */
  container-type: inline-size;
}

/* 覆盖式抽屉 → 模态抽屉：层级全部走 A3 已落地的 token，不写任何数字。
   ⚠️ 这里用 modal-scrim / modal，而不是 drawer-scrim / drawer：左侧栏本身
   固定在 --layer-drawer(710)，drawer-scrim(700) 在它下面 —— 用 drawer 对会
   出现「左侧栏没被压暗、还能点走」的半遮半掩（实测点击左侧栏会离开聊天页）。
   模态抽屉要求全屏独占，所以复用同一套 A3 token 里的模态层；没有新增层级值。 */
.rs-scrim {
  position: fixed;
  inset: 0;
  z-index: var(--layer-modal-scrim);
  background: color-mix(in srgb, var(--scrim) 52%, transparent);
}

.rs-panel--modal {
  right: 12px;
  top: calc(var(--shell-topbar-h, 0px) + 12px);
  bottom: 12px;
  z-index: var(--layer-modal);
  width: min(360px, calc(100vw - 48px));
  border-left: 0;
  border-radius: var(--radius-panel);
  background: color-mix(in srgb, var(--bg-elevated) 82%, transparent);
  backdrop-filter: blur(24px) saturate(1.4);
  -webkit-backdrop-filter: blur(24px) saturate(1.4);
  box-shadow: var(--shadow-lg);
}

/* 分割线：贴在面板左缘，6px 宽热区（视觉 1px 线 + 两侧对称的 hover 高亮）。
   拖动时禁止选中文本与继承 cursor。 */
.rs-resizer {
  position: absolute;
  left: 0;
  top: 0;
  bottom: 0;
  width: 6px;
  transform: translateX(-50%);
  z-index: 2;
  cursor: col-resize;
  touch-action: none;
  background: transparent;
  border-radius: var(--radius-pill);
  transition: background var(--dur-fast, 120ms) var(--ease-standard);
}
.rs-resizer::before {
  content: '';
  position: absolute;
  left: 50%;
  top: 0;
  bottom: 0;
  width: 1px;
  transform: translateX(-50%);
  background: var(--border);
}
.rs-resizer:hover,
.rs-resizer:focus-visible,
.rs-panel.is-resizing .rs-resizer {
  background: color-mix(in srgb, var(--accent) 28%, transparent);
  outline: none;
}
.rs-resizer:focus-visible { box-shadow: var(--focus-ring); }
/* 拖动中：面板与指针同帧跟手，别再加过渡 */
.rs-panel.is-resizing { user-select: none; }

.rs-tabs {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  padding: var(--sp-2);
  border-bottom: 1px solid var(--border);
}
.rs-tabs__scroll {
  display: flex;
  align-items: center;
  gap: 2px;
  flex: 1;
  min-width: 0;
  padding: 3px;
  border-radius: 999px;
  background: color-mix(in srgb, var(--bg-surface) 80%, transparent);
  overflow-x: auto;
  scrollbar-width: none;
}
.rs-tabs__scroll::-webkit-scrollbar { display: none; }
.rs-tabs__tools { display: flex; align-items: center; flex-shrink: 0; }
.rs-tabs__add { position: relative; display: flex; }
.rs-tabs__add-menu {
  position: absolute;
  right: 0;
  top: calc(100% + 4px);
  z-index: 6;
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 150px;
  padding: var(--sp-1);
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-elevated);
  box-shadow: var(--shadow-md);
}
.rs-tabs__add-menu button {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  width: 100%;
  padding: var(--sp-2) var(--sp-2);
  border: 0;
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text);
  font-size: var(--fs-xs);
  text-align: left;
  cursor: pointer;
}
.rs-tabs__add-menu button:hover { background: var(--bg-hover); }
.rs-tabs__add-empty {
  margin: 0;
  padding: var(--sp-2) var(--sp-2);
  color: var(--text-dim);
  font-size: var(--fs-xs);
}
.rs-tab__close {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 24px;
  height: 24px;
  margin-left: 2px;
  padding: 0;
  border: 0;
  border-radius: var(--radius-xs);
  background: transparent;
  color: var(--text-dim);
  cursor: pointer;
}
.rs-tab__close:hover { background: var(--bg-hover); color: var(--text); }
.rs-tab:focus-visible { outline: none; box-shadow: var(--focus-ring); }
.rs-tab {
  display: flex;
  align-items: center;
  flex-shrink: 0;
  gap: var(--sp-1);
  padding: var(--sp-2) var(--sp-3);
  border: none;
  border-radius: 999px;
  background: transparent;
  color: var(--text-muted);
  font-size: var(--fs-xs);
  cursor: pointer;
  white-space: nowrap;
  transition: background var(--dur-fast, 120ms), color var(--dur-fast, 120ms);
}
.rs-tab:hover { background: var(--bg-hover); color: var(--text); }
.rs-tab--active {
  color: var(--accent);
  background: var(--bg-elevated);
  box-shadow: var(--shadow-sm);
}
.rs-tab__badge {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-width: 16px;
  height: 16px;
  padding: 0 var(--sp-1);
  border-radius: var(--radius-md);
  background: var(--accent);
  color: var(--text);
  font-size: var(--fs-2xs);
  font-weight: 600;
}
.rs-tabs__spacer { flex: 1; }
.rs-icon-btn {
  display: flex; align-items: center; justify-content: center;
  /* 点击目标下限 28px（2026-11-02 外壳回归）。 */
  width: 28px; height: 28px;
  border: none; border-radius: var(--radius-sm);
  background: transparent; color: var(--text-muted);
  cursor: pointer; transition: background var(--dur-fast, 120ms);
}
.rs-icon-btn:hover { background: var(--bg-hover); color: var(--text); }
.rs-icon-btn--active { color: var(--accent); background: var(--bg-hover); }
.rs-icon-btn:disabled {
  color: var(--text-dim);
  cursor: not-allowed;
  opacity: 0.55;
}
.rs-icon-btn:disabled:hover { background: transparent; color: var(--text-dim); }

/* 「更多」入口：默认带文字，窄面板只留图标（见容器查询）。 */
.rs-more-btn {
  display: inline-flex;
  align-items: center;
  gap: var(--sp-1);
  height: 28px;
  padding: 0 var(--sp-2);
  border: 0;
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-muted);
  cursor: pointer;
  font-size: var(--fs-xs);
  white-space: nowrap;
}
.rs-more-btn:hover { background: var(--bg-hover); color: var(--text); }
.rs-more-btn__label { line-height: 1; }

@container (max-width: 480px) {
  /* 340px 面板：4 个主标签 + 5 个工具按钮原本差 19px，「Evidence」被裁成
     「Evider」。侧聊天还有「更多」菜单里的同一入口，窄面板先收起独立按钮，
     把宽度让给 4 个主标签，标签整词可读。 */
  .rs-sidechat-toggle {
    display: none;
  }

  .rs-tab {
    padding: var(--sp-2) var(--sp-1);
    gap: var(--sp-1);
  }

  .rs-tab .icon,
  .rs-more-btn__label {
    display: none;
  }
}

.rs-body { flex: 1; overflow-y: auto; padding: var(--sp-2) var(--sp-2); }
.rs-section { display: flex; flex-direction: column; gap: var(--sp-2); }
/* 项目树自己带滚动：容器给足高度，列表在内部滚动（不再整页跟着滚） */
.rs-context-empty {
  color: var(--text-dim);
  font-size: var(--fs-xs);
  line-height: 1.5;
  margin: var(--sp-2) 0 0;
}

.rs-context-facts {
  display: flex;
  flex-direction: column;
  gap: 2px;
  list-style: none;
  margin: var(--sp-2) 0 0;
  padding: 0;
}

.rs-context-facts li {
  align-items: center;
  border-bottom: 1px solid var(--hairline);
  color: var(--text-dim);
  display: flex;
  font-size: var(--fs-xs);
  justify-content: space-between;
  padding: 4px 2px;
}

.rs-context-facts b {
  color: var(--text);
  font-variant-numeric: tabular-nums;
}

.rs-section--explorer { height: 100%; min-height: 0; }
.rs-section--explorer :deep(.fx) { min-height: 320px; }
/* 侧聊天同样自己带滚动（消息区 + 输入框固定），容器只负责占满高度 */
.rs-section--sidechat { height: 100%; min-height: 0; }

.rs-empty {
  display: flex; flex-direction: column; align-items: center; justify-content: center;
  gap: var(--sp-2); padding: var(--sp-8) var(--sp-4); color: var(--text-dim); font-size: var(--fs-xs); text-align: center;
}
.rs-empty--artifacts { padding: 28px 16px; }
.rs-empty__lead { color: var(--text-muted); font-size: var(--fs-xs); font-weight: 500; }
.rs-empty__sub { font-size: var(--fs-2xs); line-height: 1.5; max-width: 220px; }
.rs-empty__actions { display: flex; gap: var(--sp-2); margin-top: var(--sp-1); }
.rs-empty__hint {
  color: var(--text-muted);
  font-size: var(--fs-2xs);
  line-height: 1.5;
  max-width: 220px;
}
.rs-empty__btn {
  display: inline-flex; align-items: center; gap: var(--sp-1);
  padding: var(--sp-2) var(--sp-3); border: 1px solid var(--accent);
  border-radius: var(--radius-md);
  background: var(--accent); color: var(--text);
  font-size: var(--fs-xs); cursor: pointer;
  transition: background var(--dur-fast, 120ms) var(--ease-standard), transform var(--dur-fast, 120ms) var(--ease-standard);
}
.rs-empty__btn:hover { background: var(--accent-hover); }
.rs-empty__btn:active { transform: translateY(1px); }
.rs-empty__btn--ghost {
  background: transparent; color: var(--text-muted); border-color: var(--border);
}
.rs-empty__btn--ghost:hover { background: var(--bg-hover); color: var(--text); }

.rs-diagnostic {
  display: flex; align-items: center; gap: var(--sp-2);
  padding: var(--sp-2) var(--sp-3); border-radius: var(--radius-md);
  background: color-mix(in srgb, var(--warn) 12%, transparent);
  border: 1px solid color-mix(in srgb, var(--warn) 40%, transparent);
  color: var(--text-muted); font-size: var(--fs-2xs);
}
.rs-diagnostic__retry {
  margin-left: auto; display: inline-flex; align-items: center; gap: 3px;
  padding: 2px 8px; border: 1px solid color-mix(in srgb, var(--warn) 50%, transparent);
  border-radius: var(--radius-sm); background: transparent; color: var(--text);
  font-size: var(--fs-2xs); cursor: pointer;
  transition: background var(--dur-fast, 120ms) var(--ease-standard);
}
.rs-diagnostic__retry:hover { background: color-mix(in srgb, var(--warn) 22%, transparent); }

/* Timeline */
.rs-timeline { list-style: none; margin: 0; padding: 0 0 0 var(--sp-4); position: relative; }
.rs-timeline::before {
  content: ''; position: absolute; left: 5px; top: 4px; bottom: 4px;
  width: 1px; background: var(--border);
}
.rs-timeline__item { position: relative; padding: var(--sp-2) 0 var(--sp-3) var(--sp-4); }
.rs-timeline__dot {
  position: absolute; left: -16px; top: 10px; width: 10px; height: 10px;
  border-radius: 50%; border: 2px solid var(--border);
  background: var(--bg-elevated);
}
.rs-timeline__item--running .rs-timeline__dot {
  border-color: var(--accent);
  background: var(--accent);
  animation: rs-pulse var(--dur-slow) ease-in-out infinite;
}
.rs-timeline__item--done .rs-timeline__dot { border-color: var(--ok); background: var(--ok); }
.rs-timeline__item--error .rs-timeline__dot { border-color: var(--danger); background: var(--danger); }
/* 阻塞 = 上游失败导致本节点永远起不来：琥珀色，与「失败」的红色区分 */
.rs-timeline__item--blocked .rs-timeline__dot { border-color: var(--warn); background: var(--warn); }
/* 等待审批：需要人动作，用主题色脉冲 */
.rs-timeline__item--waiting .rs-timeline__dot {
  border-color: var(--accent);
  background: var(--accent);
  animation: rs-pulse var(--dur-slow) ease-in-out infinite;
}
.rs-timeline__item--skipped .rs-timeline__dot { border-color: var(--text-dim); background: var(--bg-elevated); }
@keyframes rs-pulse { 0%,100% { opacity: 1; } 50% { opacity: 0.4; } }

.rs-timeline__title { font-size: var(--fs-xs); font-weight: 500; color: var(--text); }
.rs-timeline__detail { font-size: var(--fs-2xs); color: var(--text-muted); margin-top: 2px; word-break: break-word; }
.rs-timeline__deps {
  font-size: var(--fs-2xs); color: var(--text-dim); margin-top: 2px;
  font-family: var(--font-mono, monospace);
}
.rs-timeline__approval {
  display: inline-flex; align-items: center; gap: 3px; margin-top: 3px;
  padding: 1px 6px; border-radius: var(--radius-xs);
  background: color-mix(in srgb, var(--warn) 12%, transparent);
  color: var(--warn); font-size: var(--fs-2xs); font-family: var(--font-mono, monospace);
}

/* 状态徽章：文字与色点同源（同一 status 值），失败/阻塞一眼可辨 */
.rs-task-status {
  flex: 0 0 auto; margin-left: auto; padding: 0 var(--sp-1);
  border: 1px solid var(--border); border-radius: var(--radius-pill);
  color: var(--text-muted); font-size: var(--fs-2xs); line-height: 1.6; white-space: nowrap;
}
.rs-task-status.is-running, .rs-task-status.is-waiting { color: var(--accent); border-color: color-mix(in srgb, var(--accent) 45%, transparent); }
.rs-task-status.is-done { color: var(--ok); border-color: color-mix(in srgb, var(--ok) 40%, transparent); }
.rs-task-status.is-error { color: var(--danger); border-color: color-mix(in srgb, var(--danger) 45%, transparent); }
.rs-task-status.is-blocked { color: var(--warn); border-color: color-mix(in srgb, var(--warn) 45%, transparent); }
.rs-task-tokens {
  flex: 0 0 auto; color: var(--text-dim); font-size: var(--fs-2xs); white-space: nowrap;
  font-variant-numeric: tabular-nums;
}
.rs-run-state {
  padding: 0 var(--sp-2); border-radius: var(--radius-pill);
  background: color-mix(in srgb, var(--accent) 10%, transparent);
  color: var(--text-muted); font-size: var(--fs-2xs); white-space: nowrap;
}
.rs-run-error {
  margin: 0 0 var(--sp-1); padding: var(--sp-2) var(--sp-2); border-radius: var(--radius-sm);
  background: color-mix(in srgb, var(--danger) 10%, transparent);
  color: var(--danger); font-size: var(--fs-2xs); line-height: 1.5;
}
.rs-timeline__tools { display: flex; flex-wrap: wrap; gap: var(--sp-1); margin-top: var(--sp-1); }
.rs-tool-chip {
  display: inline-flex; align-items: center; gap: 3px;
  padding: 1px 6px; border-radius: var(--radius-xs);
  background: color-mix(in srgb, var(--accent) 12%, transparent); color: var(--accent);
  font-size: var(--fs-2xs); font-family: var(--font-mono, monospace);
}
.rs-timeline__time { font-size: var(--fs-2xs); color: var(--text-dim); }

/* ── 运行流（任务 tab） ───────────────────────────────────────── */
.rs-run-head {
  display: flex; align-items: center; gap: var(--sp-2);
  padding: 2px 4px 4px;
  font-size: var(--fs-2xs); color: var(--text-dim);
}
.rs-run-live { display: inline-flex; align-items: center; gap: var(--sp-2); font-weight: 600; }
.rs-run-live i {
  width: 6px; height: 6px; border-radius: var(--radius-pill);
  background: var(--text-dim);
}
.rs-run-live.is-on { color: var(--ok); }
.rs-run-live.is-on i {
  background: var(--ok);
  animation: rs-pulse var(--dur-pulse) var(--ease-standard) infinite;
}
.rs-run-count { margin-left: auto; font-variant-numeric: tabular-nums; opacity: 0.7; }

.rs-run-row {
  display: flex; align-items: center; gap: var(--sp-2);
  width: 100%; padding: 0; border: 0; background: transparent;
  font: inherit; text-align: left; cursor: pointer;
}
.rs-run-row.is-static { cursor: default; }
.rs-run-row:not(.is-static):hover .rs-run-row__text { color: var(--accent); }
.rs-run-row__icon { flex: 0 0 auto; color: var(--text-dim); }
.rs-run-row__text {
  min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap;
}
.rs-run-row__chevron {
  flex: 0 0 auto; margin-left: auto; color: var(--text-dim);
  transition: transform var(--dur-fast) var(--ease-standard);
}
.rs-run-row__chevron.is-open { transform: rotate(180deg); }

.rs-run-body { margin-top: var(--sp-2); display: flex; flex-direction: column; gap: var(--sp-2); }
.rs-run-block { display: flex; flex-direction: column; gap: 2px; }
.rs-run-block__label {
  font-size: var(--fs-2xs); font-weight: 700; letter-spacing: 0.04em;
  text-transform: uppercase; color: var(--text-dim);
}
.rs-run-pre {
  margin: 0; padding: var(--sp-2) var(--sp-2);
  max-height: 220px; overflow: auto;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: var(--bg-surface);
  color: var(--text);
  font-family: var(--font-mono, monospace);
  font-size: var(--fs-2xs); line-height: 1.5;
  white-space: pre-wrap; word-break: break-word;
  overscroll-behavior: contain;
}

/* Artifacts */
.rs-artifact-list { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: var(--sp-1); }
.rs-artifact {
  display: flex; align-items: center; gap: var(--sp-2);
  padding: var(--sp-2) var(--sp-3); border-radius: var(--radius-md);
  background: var(--card);
  border: 1px solid var(--border);
  transition: background var(--dur-fast, 120ms) var(--ease-standard), border-color var(--dur-fast, 120ms) var(--ease-standard);
}
.rs-artifact:hover { background: var(--bg-hover); border-color: var(--border-strong); }
.rs-artifact__type-dot {
  width: 6px; height: 6px; border-radius: 50%; flex-shrink: 0;
  background: var(--ok);
  transition: background var(--dur-fast, 120ms) var(--ease-standard);
}
.rs-artifact__type-dot--ready { background: var(--ok); }
.rs-artifact__type-dot--updating {
  background: var(--accent);
  animation: rs-pulse var(--dur-slow) ease-in-out infinite;
}
.rs-artifact__type-dot--stale { background: var(--warn); }
.rs-artifact__info { flex: 1; min-width: 0; }
.rs-artifact__name { font-size: var(--fs-xs); color: var(--text); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.rs-artifact__path { font-size: var(--fs-2xs); color: var(--text-dim); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.rs-artifact__format {
  font-size: var(--fs-2xs); font-weight: 600; font-family: var(--font-mono, monospace);
  letter-spacing: 0.04em; flex-shrink: 0;
}
.rs-artifact__btn {
  display: flex; align-items: center; justify-content: center;
  width: 26px; height: 26px; border: none; border-radius: var(--radius-sm);
  background: transparent; color: var(--text-muted); cursor: pointer; flex-shrink: 0;
  transition: background var(--dur-fast, 120ms) var(--ease-standard), color var(--dur-fast, 120ms) var(--ease-standard);
}
.rs-artifact__btn:hover { background: var(--accent); color: var(--text); }
.rs-artifact__btn:focus-visible { outline: none; box-shadow: var(--focus-ring); }

.rs-artifact__menu-wrap { position: relative; flex-shrink: 0; }
.rs-artifact__menu {
  position: absolute; right: 0; top: calc(100% + 4px); z-index: 10;
  min-width: 150px; margin: 0; padding: var(--sp-1); list-style: none;
  background: var(--bg-elevated);
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  box-shadow: var(--shadow-lg);
}
.rs-artifact__menu button {
  display: flex; align-items: center; gap: var(--sp-2); width: 100%;
  padding: 7px 8px; border: none; border-radius: var(--radius-sm);
  background: transparent; color: var(--text); font-size: var(--fs-xs); cursor: pointer;
  transition: background var(--dur-fast, 120ms) var(--ease-standard);
}
.rs-artifact__menu button:hover { background: var(--bg-hover); }
.rs-artifact__menu button:focus-visible { outline: none; box-shadow: var(--focus-ring); }

/* Changes */
.rs-change-list { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 2px; }
.rs-change {
  display: flex; align-items: center; gap: var(--sp-2);
  padding: var(--sp-1) var(--sp-2); border-radius: var(--radius-sm); font-size: var(--fs-xs);
}
.rs-change:hover { background: var(--bg-hover); }
.rs-change__path { flex: 1; color: var(--text); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; font-family: var(--font-mono, monospace); font-size: var(--fs-2xs); }
.rs-change__add { color: var(--ok); font-size: var(--fs-2xs); font-weight: 600; font-family: var(--font-mono, monospace); }
.rs-change__del { color: var(--danger); font-size: var(--fs-2xs); font-weight: 600; font-family: var(--font-mono, monospace); }

/* File tree */
.rs-tree-toolbar { display: flex; align-items: center; gap: var(--sp-2); padding: var(--sp-1) var(--sp-2); }
.rs-tree-path { flex: 1; font-size: var(--fs-2xs); color: var(--text-muted); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; font-family: var(--font-mono, monospace); }
.rs-tree-list { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 1px; }
.rs-tree-row {
  display: flex; align-items: center; gap: var(--sp-2); width: 100%;
  padding: var(--sp-1) var(--sp-2); border: none; border-radius: var(--radius-sm);
  background: transparent; color: var(--text); font-size: var(--fs-xs); cursor: pointer; text-align: left;
  transition: background var(--dur-fast, 120ms) var(--ease-standard);
}
.rs-tree-row:hover { background: var(--bg-hover); }
.rs-tree-row--file { cursor: default; }
.rs-tree-name { flex: 1; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.rs-icon-btn:disabled { opacity: 0.4; cursor: default; }

/* Subagents axis */
.rs-subagent-filter {
  display: inline-flex; align-items: center; gap: var(--sp-1); align-self: flex-start;
  margin: 2px 0 4px; padding: 3px 8px;
  border: 1px solid var(--border); border-radius: var(--radius-pill);
  background: var(--bg-surface); color: var(--text-muted);
  font-size: var(--fs-xs); cursor: pointer;
  transition: color var(--dur-fast) var(--ease-standard), border-color var(--dur-fast) var(--ease-standard);
}
.rs-subagent-filter:hover { color: var(--text); border-color: var(--border-strong); }
.rs-subagents { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: var(--sp-2); }
.rs-subagent {
  display: flex; gap: var(--sp-2); padding: var(--sp-2);
  border: 1px solid var(--border); border-radius: var(--radius-md);
  background: var(--bg-surface);
}
.rs-subagent__dot {
  flex-shrink: 0; width: 6px; height: 6px; margin-top: var(--sp-1);
  border-radius: var(--radius-pill); background: var(--text-dim);
}
.rs-subagent--ok .rs-subagent__dot { background: var(--ok); }
.rs-subagent--err .rs-subagent__dot { background: var(--danger); }
.rs-subagent--run .rs-subagent__dot { background: var(--accent); }
.rs-subagent__body { min-width: 0; flex: 1; display: flex; flex-direction: column; gap: 3px; }
.rs-subagent__head { display: flex; align-items: center; gap: var(--sp-2); min-width: 0; }
.rs-subagent__key {
  min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap;
  color: var(--text-muted); font-family: var(--font-mono, monospace); font-size: var(--fs-xs);
}
.rs-subagent__status { margin-left: auto; flex-shrink: 0; color: var(--text-dim); font-size: var(--fs-xs); }
.rs-subagent--ok .rs-subagent__status { color: var(--ok); }
.rs-subagent--err .rs-subagent__status { color: var(--danger); }
.rs-subagent--run .rs-subagent__status { color: var(--accent); }
.rs-subagent__summary {
  margin: 0; color: var(--text); font-size: var(--fs-xs); line-height: 1.5;
  white-space: pre-wrap; overflow: hidden;
  display: -webkit-box; -webkit-line-clamp: 4; -webkit-box-orient: vertical;
}
.rs-subagent__time { color: var(--text-dim); font-size: var(--fs-xs); }

.rs-slide-enter-active, .rs-slide-leave-active { transition: transform var(--dur-enter) var(--ease-out), opacity var(--dur-enter) var(--ease-out); }
.rs-slide-enter-from, .rs-slide-leave-to { transform: translateX(100%); opacity: 0; }
.rs-scrim-enter-active, .rs-scrim-leave-active { transition: opacity var(--dur-base) var(--ease-out); }
.rs-scrim-enter-from, .rs-scrim-leave-to { opacity: 0; }

@media (prefers-reduced-motion: reduce) {
  .rs-timeline__item--running .rs-timeline__dot { animation: none; }
  .rs-artifact__type-dot--updating { animation: none; }
  .rs-slide-enter-active, .rs-slide-leave-active { transition: none; }
  .rs-scrim-enter-active, .rs-scrim-leave-active { transition: none; }
}
</style>
