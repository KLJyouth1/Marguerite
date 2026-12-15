<template>
  <div
    ref="composerEl"
    class="chat-composer"
    :class="{
      'chat-composer--new-landing': isNewLanding,
      'chat-composer--collapsed': collapsed,
      'chat-composer--floating': floating,
      'chat-composer--mobile-more': mobileMoreOpen,
    }"
  >
    <div class="chat-composer-inner">
      <div class="chat-input-panel">
        <div v-if="replanActive" class="chat-collapse-region">
          <div
            class="chat-replan-draft"
            role="status"
            aria-live="polite"
          >
            <span class="chat-replan-draft__icon" aria-hidden="true">
              <Icon name="pencil" :size="14" />
            </span>
            <span class="chat-replan-draft__copy">
              <strong>{{ t('chat.plan.revising') }}</strong>
              {{ t('chat.plan.reviseDraftHint') }}
            </span>
            <button
              type="button"
              class="chat-replan-draft__cancel"
              @click="emit('cancelReplan')"
            >
              {{ t('common.cancel') }}
            </button>
          </div>
        </div>
        <ComposerReferenceChips
          :references="ordinaryContextRefs"
          :attachments="attachments"
          @remove-reference="removeRef"
          @remove-attachment="emit('removeAttachment', $event)"
          @retry-attachment="emit('retryAttachment', $event)"
        />
        <p v-if="sessionRefBudgetText" class="session-ref-budget" data-testid="session-ref-budget">
          {{ sessionRefBudgetText }}
        </p>
        <!-- 新会话落地页还没有本轮估算，这一行只会显示「… · 等待本轮估算」的开发期占位，
             对用户没有信息量；有会话且有真实状态（`auto_1m`）之后再显示。 -->
        <ChatContextAutoStatus
          v-if="!isNewLanding && contextStatus?.auto_1m"
          :status="contextStatus?.auto_1m ?? null"
        />
        <!-- 输入框上方上下文条：工作区 / 分支 / 工作位置（Codex 式胶囊） -->
        <ChatComposerContextBar
          v-if="!collapsed"
          :workspace="projectWorkspace"
          :workspace-status="projectWorkspaceStatus"
          :status-message="projectStatusMessage"
          :can-close-project="canCloseProject"
          :can-choose-project="canChooseProject"
          :project-roots="projectRoots"
          :can-attach-project-roots="canAttachProjectRoots && Boolean(projectWorkspace)"
          :git="workspaceGit"
          :run-mode-label="runModeChipLabel"
          :run-mode-locked="runModeLocked"
          :run-mode-lock-message="runModeLockMessage"
          :permission="permissionTiers.length
            ? { current: permissionTierValue, options: permissionTiers, disabled: runModeLocked || permissionTiersBusy }
            : null"
          @choose-project="emit('chooseProject')"
          @close-project="emit('closeProject')"
          @add-project-root="projectRootsOpen = true"
          @remove-project-root="emit('removeProjectRoot', $event)"
          @toggle-run-mode="toggleRunModeChip"
          @set-permission="applyPermissionTier"
        >
          <template #model>
            <slot name="context-model" />
          </template>
        </ChatComposerContextBar>

        <!-- 空输入时的可发现性教学 chip：/ 命令、@ 上下文、技能、插件。 -->
        <div v-if="showAffordanceChips" class="chat-collapse-region">
          <div class="chat-composer-affordance">
            <button
              type="button"
              class="chat-affordance-chip"
              data-testid="composer-affordance-commands"
              @mousedown.prevent
              @click="emit('openCommands')"
            >{{ t('chat.composerAffordance.commands') }}</button>
            <button
              type="button"
              class="chat-affordance-chip"
              data-testid="composer-affordance-context"
              @mousedown.prevent
              @click="openReferencePicker('all')"
            >{{ t('chat.composerAffordance.context') }}</button>
            <button
              type="button"
              class="chat-affordance-chip"
              data-testid="composer-affordance-skills"
              @mousedown.prevent
              @click="openReferencePicker('skill')"
            >{{ t('chat.composerAffordance.skills') }}</button>
            <button
              type="button"
              class="chat-affordance-chip"
              data-testid="composer-affordance-plugins"
              @mousedown.prevent
              @click="openReferencePicker('plugin')"
            >{{ t('chat.composerAffordance.plugins') }}</button>
          </div>
        </div>
        <!-- 输入卡：页面唯一视觉主角。三段式——顶部安静 meta 行（上下文压力 + 缓存）、
             中部文本域、底部工具行。辅助选择（工作区 / 权限 / 工作位置）收在卡外的
             上下文细条，不进卡；卡内不再叠第二层边框。 -->
        <div class="chat-input-card">
          <div
            class="chat-context-status-row"
            :class="{
              'chat-context-status-row--quiet': !contextStatusAlert,
              'chat-context-status-row--has-session-refs': hasSessionRefCards,
            }"
          >
            <SessionRefComposer
              ref="sessionRefComposerEl"
              :session-key="sessionKey || ''"
              :workspace-id="projectWorkspace?.id || null"
              @notice="onSessionRefNotice"
            />
            <ChatContextMeter
              :status="contextStatus ?? null"
              :capability="capability ?? null"
              :busy="contextWindowBusy"
              @activate-window="emit('activateContextWindow', $event)"
            />
            <!-- 缓存指标复用上下文条：不新增页面/入口，明细收进角标弹层，默认收起。 -->
            <div class="chat-settings-anchor chat-context-cache-anchor">
              <button
                type="button"
                class="chat-context-cache-toggle"
                :aria-expanded="cacheOpen"
                @click="toggleCacheMetrics"
              >{{ t('chat.cacheStrip.toggle') }}</button>
              <div
                v-if="cacheOpen"
                class="chat-context-cache-detail"
                role="dialog"
                :aria-label="t('chat.cacheStrip.toggle')"
              >
                <CacheStrip
                  :coverage-pct="cacheMetrics.coveragePct"
                  :request-hit-rate-pct="cacheMetrics.requestHitRatePct"
                  :client-hit-rate-pct="cacheMetrics.clientHitRatePct"
                  :client-hit-rate-no-sample="cacheMetrics.clientHitRateNoSample"
                  :client-lookups="cacheMetrics.clientLookups"
                  :client-hits="cacheMetrics.clientHits"
                  :legacy="cacheMetrics.legacy"
                  :ledger="contextStatus?.budget_ledger ?? null"
                />
              </div>
            </div>
          </div>
          <div class="chat-input-wrap">
          <textarea
            ref="textareaEl"
            v-model="inputText"
            class="chat-textarea"
            rows="1"
            :placeholder="placeholder"
            :disabled="inputDisabled"
            maxlength="100000"
            :aria-label="t('chat.messageToSend')"
            :aria-describedby="sendBlockedMessage ? 'chat-composer-send-status' : undefined"
            @beforeinput="emit('expand'); emit('beforeinput', $event)"
            @input="syncSelection(); emit('input', $event)"
            @keydown="onTextareaKeydown"
            @keyup="syncSelection"
            @select="syncSelection"
            @compositionstart="onCompositionStart"
            @compositionend="onCompositionEnd"
            @pointerdown="emit('expand')"
            @pointerup="syncSelection"
            @focus="onTextareaFocus"
            @blur="onTextareaBlur"
          />
          <ComposerMentionPopover
            v-if="mentionQuery !== null || referenceCategory !== null"
            ref="mentionPopoverEl"
            :key="referenceCategory || 'mention'"
            :query="mentionQuery || ''"
            :category="referenceCategory || 'all'"
            :workspace-id="projectWorkspace?.id"
            :session-key="sessionKey"
            :attachments="attachments"
            @select="applyMention"
            @manage="manageReferences"
            @explore="exploreReferences"
            @close="closeAllPopovers"
          />
        </div>
        <div class="chat-collapse-region chat-collapse-region--footer">
          <div class="chat-input-footer">
          <div class="chat-input-actions chat-input-actions--left">
            <!-- <480px 抽屉：默认只留输入框 + 发送键，附件 / @上下文 / 语音收进「更多」。 -->
            <button
              type="button"
              class="btn btn--icon btn--ghost chat-mobile-quick chat-composer-inline-action"
              data-testid="composer-mobile-attach"
              v-tip="t('chat.attachFiles')"
              :aria-label="t('chat.attachFiles')"
              @click="fileInputEl?.click()"
            >
              <Icon name="paperclip" :size="17" />
            </button>
            <button
              type="button"
              class="btn btn--icon btn--ghost chat-mobile-quick chat-composer-inline-action"
              data-testid="composer-mobile-context"
              v-tip="t('chat.composerAffordance.context')"
              :aria-label="t('chat.composerAffordance.context')"
              @click="openReferencePicker('all')"
            >
              <span class="chat-mobile-quick__at" aria-hidden="true">@</span>
            </button>
            <!-- / 命令：桌面工具行的常驻入口（原只在「+」菜单与空输入教学 chip 里）。 -->
            <button
              type="button"
              class="btn btn--icon btn--ghost chat-composer-inline-action chat-composer-slash-btn"
              data-testid="composer-slash-commands"
              v-tip="t('chat.composerAffordance.commands')"
              :aria-label="t('chat.composerAffordance.commands')"
              @mousedown.prevent
              @click="emit('openCommands')"
            >
              <span class="chat-mobile-quick__at" aria-hidden="true">/</span>
            </button>
            <!-- 能力托盘：把编排 / 团队 / 蜂群 / 模式 / 能力 / 缓存 / 上下文明细收进浮层，
                 常驻只留附件、@、模型、发送。⌘ 为唯一开关。 -->
            <button
              type="button"
              class="btn btn--icon btn--ghost chat-composer-tray-toggle"
              :class="{ 'is-active': trayOpen }"
              v-tip="t('chat.composer.capabilityTray')"
              :aria-label="t('chat.composer.capabilityTray')"
              aria-haspopup="dialog"
              :aria-expanded="trayOpen ? 'true' : 'false'"
              data-testid="composer-capability-tray"
              @click="trayOpen = !trayOpen"
            >
              <span class="chat-composer-tray-toggle__glyph" aria-hidden="true">⌘</span>
            </button>
            <button
              type="button"
              class="btn btn--icon btn--ghost chat-mobile-quick"
              data-testid="composer-skill-quick"
              v-tip="t('chat.addMenu.skills')"
              :aria-label="t('chat.addMenu.skills')"
              @click="openReferencePicker('skill')"
            >
              <Icon name="skills" :size="17" />
            </button>
            <button
              type="button"
              class="btn btn--icon btn--ghost chat-mobile-quick"
              :class="{ 'is-active': voiceRecording, 'chat-mic--needs-setup': !voiceReady }"
              data-testid="composer-mobile-voice"
              v-tip="voiceReady ? t('chat.recordVoice') : t('chat.voiceUnavailableHint')"
              :aria-label="voiceReady ? t('chat.recordVoice') : t('chat.voiceUnavailableHint')"
              :disabled="voiceBusy"
              @click="triggerVoice"
            >
              <Icon name="microphone" :size="17" />
            </button>
            <button
              type="button"
              class="btn btn--icon btn--ghost chat-mobile-quick"
              data-testid="composer-mobile-workbench"
              v-tip="t('workbench.title')"
              :aria-label="t('workbench.title')"
              @click="emit('openFileTree')"
            >
              <Icon name="listTree" :size="17" />
            </button>
            <div
              class="chat-composer-tray"
              :class="{ 'is-open': trayOpen }"
              role="dialog"
              :aria-label="t('chat.composer.capabilityTray')"
              :aria-hidden="trayOpen ? 'false' : 'true'"
              data-testid="composer-capability-tray-panel"
            >
            <ChatComposerPresets
              v-if="showPresets"
              :run-mode-locked="runModeLocked"
              :model-routing-mode="modelRoutingMode"
              :model-routing-busy="modelRoutingSettingsBusy"
              @open-advanced="openAdvancedFromPresets"
              @set-model-routing-mode="emit('setModelRoutingMode', $event)"
            />
            <!-- 记忆楼层：8 层（7 层记忆 + 经验）可逐层开关，关掉的层不参与检索也不注入 -->
            <MemoryFloorsPopover />
            <div ref="addMenuAnchorEl" class="chat-settings-anchor">
              <button
                class="btn btn--icon btn--ghost chat-plus-btn"
                :class="{ 'is-active': addMenuOpen }"
                v-tip="{ text: t('chat.add'), placement: 'top' }"
                :aria-label="t('chat.add')"
                aria-haspopup="menu"
                :aria-expanded="addMenuOpen ? 'true' : 'false'"
                @click="toggleAddMenu"
              >
                <Icon name="plus" :size="18" />
              </button>
              <ChatComposerAddMenu
                v-if="addMenuOpen"
                :attachments-disabled="replanActive"
                :plan-mode-active="collaborationMode === 'plan'"
                :plan-mode-available="planModeAvailable === true"
                :plan-mode-busy="planModeBusy === true || planModeDisabled === true"
                @activate-plan-mode="emit('setCollaborationMode', 'plan')"
                @attach-files="fileInputEl?.click()"
                @open-commands="emit('openCommands')"
                @open-artifacts="openReferencePicker('artifact')"
                @open-file-tree="emit('openFileTree')"
                @open-skills="openReferencePicker('skill')"
                @open-mcp="openReferencePicker('mcp')"
                @open-plugins="openReferencePicker('plugin')"
                @open-generate="generatePanelOpen = true"
                @close="addMenuOpen = false"
              />
              <div v-if="generatePanelOpen" class="chat-generate-panel" data-testid="composer-generate-panel" @keydown.esc.stop="generatePanelOpen = false">
                <button
                  type="button"
                  class="btn btn--icon btn--ghost chat-generate-panel__close"
                  :aria-label="t('common.close')"
                  @click="generatePanelOpen = false"
                >
                  <Icon name="x" :size="16" />
                </button>
                <MaterialSourcePicker @launch="applyMaterialSourceLaunch" />
              </div>
            </div>
            <button
              v-if="codingModeEnabled"
              type="button"
              class="chat-coding-mode-chip"
              v-tip="t('chat.codingMode.disableLabel')"
              :aria-label="t('chat.codingMode.disableLabel')"
              :aria-busy="codingModeSettingsBusy ? 'true' : 'false'"
              :disabled="codingModeSettingsBusy"
              @click="emit('setCodingModeEnabled', false)"
            >
              <span>{{ t('chat.codingMode.activeLabel') }}</span>
              <Icon name="x" :size="12" aria-hidden="true" />
            </button>
            <RunModePanel
              v-model:open="runModePanelOpen"
              :run-mode="runMode"
              :allowed-run-modes="allowedRunModes"
              :safe-setup-available="safeSetupAvailable"
              :safe-setup-state="safeSetupState"
              :run-mode-locked="runModeLocked"
              :run-mode-lock-message="runModeLockMessage"
              :collaboration-mode="collaborationMode || 'default'"
              :plan-mode-available="planModeAvailable === true"
              :plan-mode-busy="planModeBusy === true"
              :plan-mode-disabled="planModeDisabled === true"
              :plan-mode-applies-next-turn="planModeAppliesNextTurn === true"
              :approval-bypass="approvalBypass === true"
              :model-routing-mode="modelRoutingMode"
              :model-routing-settings-busy="modelRoutingSettingsBusy"
              :show-new-badge="showRouterNewBadge"
              @set-run-mode="emit('setRunMode', $event)"
              @set-collaboration-mode="emit('setCollaborationMode', $event)"
              @set-approval-bypass="emit('setApprovalBypass', $event)"
              @set-model-routing-mode="emit('setModelRoutingMode', $event)"
            />
            <!-- 模式聚合（compactModes=true 时启用）：智能体 / 团队 / 蜂群 / 能力
                 四个入口原本是四个并排图标按钮；现收进一枚「编排」浮层，
                 按钮与各自的弹层原样保留在浮层里（能力不减，只减常驻按钮）。 -->
            <div
              v-if="props.orchestration"
              ref="modeClusterEl"
              class="chat-mode-cluster"
              :class="{
                'chat-mode-cluster--compact': compactModes,
                'is-open': compactModes && modeClusterOpen,
              }"
            >
              <button
                v-if="compactModes"
                type="button"
                class="btn btn--ghost chat-mode-cluster__trigger"
                :class="{ 'is-active': modeClusterOpen }"
                v-tip="t('chat.composer.modeCluster')"
                :aria-label="t('chat.composer.modeCluster')"
                aria-haspopup="dialog"
                :aria-expanded="modeClusterOpen ? 'true' : 'false'"
                data-testid="composer-mode-cluster"
                @click="modeClusterOpen = !modeClusterOpen"
              >
                <Icon name="mode" :size="17" />
                <span class="chat-mode-cluster__label">{{ t('chat.composer.modeCluster') }}</span>
                <span v-if="activeModeCount > 0" class="chat-mode-cluster__badge">{{ activeModeCount }}</span>
                <Icon name="chevronDown" :size="12" aria-hidden="true" />
              </button>
              <div class="chat-mode-cluster__body">
            <div v-if="props.orchestration" ref="agentPanelAnchorEl" class="chat-settings-anchor">
              <button
                type="button"
                class="btn btn--icon btn--ghost chat-orch-btn"
                :class="{ 'is-active': orchestration?.form === 'subagent' }"
                v-tip="t('chat.orchestration.btnAssign')"
                :aria-label="t('chat.orchestration.btnAssign')"
                aria-haspopup="dialog"
                :aria-expanded="agentPanelOpen ? 'true' : 'false'"
                data-testid="chat-orchestration-btn-agents"
                @click="toggleAgentPanel"
              >
                <Icon name="agents" :size="17" />
                <span
                  v-if="(orchestration?.agents?.length ?? 0) > 0"
                  class="chat-orch-badge"
                  data-testid="orch-agents-count"
                >{{ orchestration!.agents!.length }}</span>
              </button>
              <ChatAgentPicker
                :open="agentPanelOpen"
                :agents="orchestration?.agents ?? []"
                @update:open="agentPanelOpen = $event"
                @update:agents="applyAgents"
              />
            </div>
            <div v-if="props.orchestration" class="chat-settings-anchor">
              <button
                type="button"
                class="chat-delivery-squad"
                :class="{ 'is-active': hasDeliverySquad }"
                :aria-pressed="hasDeliverySquad ? 'true' : 'false'"
                :aria-label="hasDeliverySquad
                  ? t('chat.orchestration.deliverySquadOn')
                  : t('chat.orchestration.deliverySquadOff')"
                :title="hasDeliverySquad
                  ? t('chat.orchestration.deliverySquadOn')
                  : t('chat.orchestration.deliverySquadOff')"
                data-testid="chat-delivery-squad"
                @click="toggleDeliverySquad"
              >
                <Icon name="agents" :size="15" />
                <span class="chat-delivery-squad__label">{{ t('chat.orchestration.deliverySquad') }}</span>
                <Icon v-if="hasDeliverySquad" name="check" :size="12" />
              </button>
            </div>
            <div v-if="props.orchestration" ref="teamPanelAnchorEl" class="chat-settings-anchor" @keydown.esc="closeTeamPanel">
              <button
                type="button"
                class="btn btn--icon btn--ghost chat-orch-btn"
                :class="{ 'is-active': orchestration?.form === 'team' || orchestration?.form === 'expert' }"
                v-tip="t('chat.orchestration.btnTeam')"
                :aria-label="t('chat.orchestration.btnTeam')"
                aria-haspopup="dialog"
                :aria-expanded="teamPanelOpen ? 'true' : 'false'"
                data-testid="chat-orchestration-btn-team"
                @click="toggleTeamPanel"
              >
                <Icon name="boxes" :size="17" />
              </button>
              <ChatTeamPicker
                :open="teamPanelOpen"
                :teams="orchestration?.teams ?? []"
                @update:open="teamPanelOpen = $event"
                @toggle-team="toggleTeam"
                @clear-teams="clearTeams"
              />
            </div>
            <div v-if="props.orchestration" ref="swarmPanelAnchorEl" class="chat-settings-anchor">
              <button
                type="button"
                class="btn btn--icon btn--ghost chat-orch-btn"
                :class="{ 'is-active': orchestration?.swarmOn === true }"
                v-tip="t('chat.orchestration.btnSwarm')"
                :aria-label="t('chat.orchestration.btnSwarm')"
                aria-haspopup="dialog"
                :aria-expanded="swarmPanelOpen ? 'true' : 'false'"
                data-testid="chat-orchestration-btn-swarm"
                @click="toggleSwarmPanel"
              >
                <Icon name="swarm" :size="17" />
              </button>
              <ChatSwarmPopover
                :open="swarmPanelOpen"
                :swarm-on="orchestration?.swarmOn === true"
                :swarm-size="orchestration?.swarmSize ?? 3"
                @update:open="swarmPanelOpen = $event"
                @update:swarm-on="applySwarmOn"
                @update:swarm-size="applySwarmSize"
              />
            </div>
            <div v-if="props.orchestration" ref="modePanelAnchorEl" class="chat-settings-anchor">
              <button
                type="button"
                class="btn btn--icon btn--ghost chat-orch-btn"
                :class="{ 'is-active': orchestration?.modeKey && orchestration.modeKey !== 'standard_doit' }"
                v-tip="t('chat.orchestration.capabilitiesTitle')"
                :aria-label="t('chat.orchestration.capabilitiesTitle')"
                aria-haspopup="dialog"
                :aria-expanded="modePanelOpen ? 'true' : 'false'"
                data-testid="chat-orchestration-btn-mode"
                @click="toggleModePanel"
              >
                <Icon name="mode" :size="17" />
              </button>
              <ChatModeCapabilityPanel
                :open="modePanelOpen"
                :mode-key="orchestration?.modeKey ?? 'standard_doit'"
                :capabilities="orchestration?.capabilities ?? []"
                @update:open="modePanelOpen = $event"
                @update:capabilities="applyCapabilities"
              />
            </div>
              </div>
            </div>
            <div ref="moreActionsAnchorEl" class="chat-settings-anchor">
              <button
                class="btn btn--icon btn--ghost chat-more-actions-btn"
                :class="{ 'is-active': moreActionsOpen }"
                v-tip="t('chrome.more')"
                :aria-label="t('chrome.more')"
                aria-haspopup="menu"
                :aria-expanded="moreActionsOpen ? 'true' : 'false'"
                @click="toggleMoreActions"
              >
                <Icon name="moreHorizontal" :size="18" />
              </button>
              <div
                v-if="moreActionsOpen"
                class="chat-more-actions-menu"
                role="menu"
                :aria-label="t('chrome.more')"
              >
                <!-- ≤820px 右侧浮条隐藏后，composer 的「更多」是工作台的第二入口。
                     桌面保留右边缘浮条，这里用 CSS 收起来避免重复。 -->
                <button
                  type="button"
                  role="menuitem"
                  class="chat-more-actions-menu__workbench"
                  data-testid="composer-workbench-entry"
                  @click="openWorkbenchFromMore"
                >
                  <Icon name="listTree" :size="16" />
                  <span>{{ t('workbench.title') }}</span>
                </button>
                <button
                  type="button"
                  role="menuitem"
                  :class="{ 'is-active': voiceRecording, 'chat-mic--needs-setup': !voiceReady }"
                  v-tip="voiceReady ? t('chat.recordVoice') : t('chat.voiceUnavailableHint')"
                  :aria-label="voiceReady ? t('chat.recordVoice') : t('chat.voiceUnavailableHint')"
                  :disabled="voiceBusy"
                  @click="triggerVoice"
                >
                  <Icon name="microphone" :size="16" />
                  <span>{{ voiceReady ? t('chat.recordVoice') : t('chat.voiceUnavailableHint') }}</span>
                </button>
                <button
                  type="button"
                  role="menuitem"
                  v-tip="t('chat.exportMarkdown')"
                  :aria-label="t('chat.exportMarkdown')"
                  @click="exportConversation"
                >
                  <Icon name="download" :size="16" />
                  <span>{{ t('chat.exportMarkdown') }}</span>
                </button>
                <button
                  v-if="promptCacheKeepaliveAvailable"
                  type="button"
                  role="menuitem"
                  data-testid="chat-composer-action-keepalive"
                  v-tip="promptCacheKeepaliveSessionReady
                    ? t('chat.promptCacheKeepalive.action')
                    : t('chat.promptCacheKeepalive.unavailableHint')"
                  :aria-label="promptCacheKeepaliveAriaLabel"
                  :disabled="!promptCacheKeepaliveSessionReady"
                  @click="openPromptCacheKeepalive"
                >
                  <Icon name="clock" :size="16" />
                  <span class="chat-more-actions-menu__copy">
                    <span>{{ t('chat.promptCacheKeepalive.action') }}</span>
                    <small v-if="!promptCacheKeepaliveSessionReady">
                      {{ t('chat.promptCacheKeepalive.unavailableHint') }}
                    </small>
                    <small
                      v-else-if="promptCacheKeepaliveStatusText"
                      class="chat-more-actions-menu__keepalive-status"
                      :data-state="promptCacheKeepaliveStatus?.state"
                    >
                      <span class="chat-more-actions-menu__status-dot" aria-hidden="true" />
                      {{ promptCacheKeepaliveStatusText }}
                    </small>
                  </span>
                </button>
                <!-- task #20：生成任务简报 —— 把当前输入原样交给 brief.distill。
                     复用本菜单既有条目样式（keepalive 同型），不新增弹层。 -->
                <button
                  v-if="briefActionAvailable"
                  type="button"
                  role="menuitem"
                  data-testid="chat-composer-action-brief"
                  v-tip="briefActionEnabled
                    ? t('chat.brief.trigger')
                    : t('chat.brief.triggerDisabledHint')"
                  :aria-label="t('chat.brief.trigger')"
                  :disabled="!briefActionEnabled || briefActionPending"
                  @click="triggerBriefDistill"
                >
                  <Icon name="listChecks" :size="16" />
                  <span class="chat-more-actions-menu__copy">
                    <span>{{ briefActionPending
                      ? t('chat.brief.working.distill')
                      : t('chat.brief.trigger') }}</span>
                    <small v-if="!briefActionEnabled && !briefActionPending">
                      {{ t('chat.brief.triggerDisabledHint') }}
                    </small>
                  </span>
                </button>
              </div>
            </div>
            </div>
            <div class="chat-effort-slot">
              <ChatEffortSlider
                :model-value="effort"
                :disabled="runModeLocked"
                :routing-on="modelRoutingMode !== 'off'"
                :applies-next-turn="isStreaming"
                :reasoning-active="isStreaming && effort !== 'off'"
                :capability="capability"
                :auto-upgrade="effortAutoUpgrade"
                :auto-upgrade-origin="effortOrigin"
                @update:model-value="emit('setEffort', $event)"
                @update:auto-upgrade="emit('setEffortAutoUpgrade', $event)"
                @reset-auto="emit('resetEffort')"
              />
            </div>
          </div>
          <div class="chat-input-actions chat-input-actions--right">
            <ChatModelPicker
              ref="modelPickerRef"
              :effort="effort"
              :effort-origin="effortOrigin"
              :session-key="sessionKey"
              :context-status="contextStatus"
              :context-window-busy="contextWindowBusy"
              :effort-wire-hint="effortWireHint"
              @set-effort="emit('setEffort', $event)"
              @activate-window="emit('activateContextWindow', $event)"
            />
            <button
              type="button"
              class="btn btn--icon btn--ghost chat-mobile-more-btn"
              :class="{ 'is-active': mobileMoreOpen }"
              :aria-label="t('chrome.more')"
              :aria-expanded="mobileMoreOpen ? 'true' : 'false'"
              data-testid="composer-mobile-more"
              @click="mobileMoreOpen = !mobileMoreOpen"
            >
              <Icon name="moreHorizontal" :size="18" />
            </button>
            <Transition name="composer-ctl" mode="out-in">
              <button
                v-if="canStop"
                key="stop"
                class="btn btn--icon btn--danger chat-send-btn"
                v-tip="stopTargetsPlanRun
                  ? t('chat.planRun.stopExecutionEsc')
                  : t('chat.stopResponseEsc')"
                :aria-label="stopTargetsPlanRun
                  ? t('chat.planRun.stopExecution')
                  : t('chat.stopResponse')"
                @click="emit('stop')"
              >
                <Icon name="stop" :size="16" />
              </button>
              <button
                v-else
                key="send"
                class="btn btn--icon btn--primary chat-send-btn"
                :class="{ 'is-ready': hasSendContent && !effectiveSendBlockedMessage && !inputDisabled }"
                v-tip="effectiveSendBlockedMessage || sendButtonTitle"
                :aria-label="replanActive ? t('chat.plan.reviseSend') : t('chat.send')"
                :aria-describedby="effectiveSendBlockedMessage ? 'chat-composer-send-status' : undefined"
                :disabled="Boolean(effectiveSendBlockedMessage) || inputDisabled || !hasSendContent"
                @click="submitFromButton"
              >
                <Icon name="arrowUp" :size="17" />
              </button>
            </Transition>
          </div>
          <!-- 键位语义只在输入框获得焦点且内容为空时出现：不抢焦点，也不在阅读时占位。 -->
          <p v-if="showKeyHint" v-show="trayOpen" class="chat-composer-keyhint" aria-hidden="true">
            {{ t('chat.composer.keyHint') }}
          </p>
          </div>
        </div>
        </div>
      </div>
      <!-- 推理档是否真的落到了 provider：只承接用户能据以行动的回显。
           「模型不在支持名单」配一个换模型出口；参数注入明细（field=value）
           属于系统行为，不能把内部字段名摊在面向用户的输入区。 -->
      <p v-if="composerWireHint" class="chat-composer-wire-hint">
        <span>{{ composerWireHint }}</span>
        <button
          v-if="effortWireUnsupported"
          type="button"
          class="chat-composer-wire-hint__action"
          data-testid="composer-wire-hint-action"
          @click="openModelPicker()"
        >{{ t('chat.effort.wireUnsupportedAction') }}</button>
      </p>
      <div v-if="effectiveSendBlockedMessage" class="chat-collapse-region">
        <p
          id="chat-composer-send-status"
          class="chat-composer-send-status"
          role="status"
          aria-live="polite"
          aria-atomic="true"
          :title="sendBlockedDetail || undefined"
        >{{ effectiveSendBlockedMessage }}</p>
      </div>
      <div class="chat-collapse-region chat-collapse-region--disclaimer">
        <p class="chat-ai-disclaimer" role="note">{{ t('chat.aiDisclaimer') }}</p>
      </div>
    </div>
    <input
      ref="fileInputEl"
      type="file"
      multiple
      class="hidden"
      @change="emit('fileChange', $event)"
    />
    <!-- 附加项目多选：复用项目选择弹窗的多选模式（只勾选已注册项目，不浏览文件系统）。 -->
    <ProjectWorkspacePickerDialog
      v-if="canAttachProjectRoots && projectWorkspace"
      :open="projectRootsOpen"
      :multi="true"
      :enabled="true"
      :primary-id="primaryProjectId"
      :selected-ids="projectRoots.map(root => root.id)"
      :workspaces="projectRootOptions"
      @close="projectRootsOpen = false"
      @apply="applyProjectRoots"
    />
  </div>
</template>

<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import ChatComposerAddMenu from '@/components/chat/ChatComposerAddMenu.vue'
import { vTip } from '@/directives/tip'
import ChatModelPicker from '@/components/chat/ChatModelPicker.vue'
import MemoryFloorsPopover from '@/components/chat/MemoryFloorsPopover.vue'
import ChatComposerPresets from '@/components/chat/ChatComposerPresets.vue'
import ChatEffortSlider from '@/components/chat/ChatEffortSlider.vue'
import ChatAgentPicker from '@/components/chat/ChatAgentPicker.vue'
import ChatComposerContextBar from '@/components/chat/ChatComposerContextBar.vue'
import ChatModeCapabilityPanel from '@/components/chat/ChatModeCapabilityPanel.vue'
import ChatSwarmPopover from '@/components/chat/ChatSwarmPopover.vue'
import ChatTeamPicker from '@/components/chat/ChatTeamPicker.vue'
import ComposerMentionPopover from '@/components/chat/ComposerMentionPopover.vue'
import type { ReferenceCategory } from '@/composables/chat/referenceCatalog'
import {
  addContextRef,
  removeContextRef,
  sessionRefBudgetReceipts,
  sessionRefSendBlockedReason,
  useContextRefs,
  type ContextRefItem,
} from '@/composables/chat/contextRefs'
import RunModePanel from '@/components/chat/RunModePanel.vue'
import ChatContextMeter from '@/components/chat/ChatContextMeter.vue'
import ChatContextAutoStatus from '@/components/chat/ChatContextAutoStatus.vue'
import CacheStrip from '@/components/chat/CacheStrip.vue'
import { useCacheMetrics } from '@/composables/chat/useCacheMetrics'
import ComposerReferenceChips from '@/components/chat/ComposerReferenceChips.vue'
import SessionRefComposer from '@/components/chat/SessionRefComposer.vue'
import type { ContextStatus } from '@/composables/chat/useChatUsageWidget'
import ProjectWorkspacePickerDialog from '@/components/ProjectWorkspacePickerDialog.vue'
import MaterialSourcePicker from '@/components/multimodal/MaterialSourcePicker.vue'
import type { MaterialSource } from '@/components/multimodal/materialSource'
import {
  EXPERT_TEAMS,
  type OrchestrationState,
} from '@/composables/chat/orchestration'
import type { Attachment } from '@/types/chat'
import type { ProjectWorkspaceItem } from '@/types/rpc'
import type { EffortLevel } from '@/types/effort'
import type { ComposerEffortOrigin } from '@/composables/chat/composerEffortState'
import type { ModelCapabilityContract } from '@/types/modelCapability'
import type { ModelRoutingMode } from '@/types/modelRouting'
import { normalizeSandboxRunMode, type SandboxRunMode, type SandboxSetupState } from '@/types/sandbox'
import type { CollaborationMode } from '@/types/plans'
import {
  changesForTier,
  permissionTier,
  type PermissionTier,
} from '@/composables/chat/permissionTier'
import type { PromptCacheKeepaliveStatus } from '@/types/promptCacheKeepalive'
import type { WorkspaceGitSummary } from '@/composables/sessions/useWorkspaceStatus'
import { useActiveMode } from '@/composables/useActiveMode'
import { hasOpenDialogLayer } from '@/composables/useDialogA11y'

interface ChatComposerExpose {
  composerElement: () => HTMLElement | null
  canCollapse: () => boolean
  focusTextarea: () => void
  restoreSelection: () => void
  isTextareaFocused: () => boolean
  resizeTextarea: () => void
  openModelPicker: () => void
}

const props = withDefaults(defineProps<{
  attachments: Attachment[]
  busySendMode: 'queue' | 'steer'
  hasSendContent: boolean
  isStreaming: boolean
  canStop: boolean
  stopTargetsPlanRun?: boolean
  isNewLanding: boolean
  placeholder: string
  sendButtonTitle: string
  sendBlockedMessage?: string
  /** 发送被拦的原始原因（引用 id / 错误码）：只进 tooltip，不写进面向用户的句子。 */
  sendBlockedDetail?: string
  inputDisabled?: boolean
  runMode: SandboxRunMode
  allowedRunModes: SandboxRunMode[]
  safeSetupAvailable?: boolean
  /** 沙箱 setup 真实状态（未 ready → 安全模式显示「待安装」但仍可点击）。 */
  safeSetupState?: SandboxSetupState | null
  runModeLocked: boolean
  runModeLockMessage: string
  modelRoutingMode: ModelRoutingMode
  modelRoutingSettingsBusy: boolean
  /** 推理等级（off/normal/deep/max）：底栏滑块的当前档位，由父级持久化。 */
  effort?: EffortLevel
  /** 当前模型的思考/上下文/缓存协议能力声明。 */
  capability?: ModelCapabilityContract | null
  /** 是否允许 Long/Code 自动升 deep。 */
  effortAutoUpgrade?: boolean
  /** 档位来源：只有 user 会钉死档位；normalized/legacy/unset 允许自动升档。 */
  effortOrigin?: ComposerEffortOrigin
  /**
   * 上一轮实际发出的思考参数回显（`model.effort.last` 的本地化文案）。
   * 空串表示没有可回显的结果；父级 ChatView 计算，composer 只负责展示。
   */
  effortWireHint?: string
  /** 回显是否属于「模型不在后端支持名单」：只有这一种需要可执行出口（换模型）。 */
  effortWireUnsupported?: boolean
  codingModeEnabled?: boolean
  codingModeSettingsBusy?: boolean
  voiceBusy: boolean
  voiceRecording: boolean
  voiceReady: boolean
  projectWorkspace?: { id: string; name: string; path: string } | null
  sessionKey?: string
  projectWorkspaceStatus?: 'none' | 'resolving' | 'ready' | 'unavailable' | 'removed' | 'unknown' | 'error'
  projectStatusMessage?: string
  /** 工作区 Git 摘要（只读）：由 `workspace.status` 一并解析，用于分支胶囊。 */
  workspaceGit?: WorkspaceGitSummary | null
  canCloseProject?: boolean
  canChooseProject?: boolean
  /** 会话级附加项目（不含主项目）：chips 展示，每个可单独移除。 */
  projectRoots?: Array<{ id: string; name: string; path: string; available: boolean }>
  /** 附加项目候选项（工作区清单），供多选弹窗渲染 name/path/可用性。 */
  projectRootOptions?: ProjectWorkspaceItem[]
  /** 是否显示「+ 附加项目」入口（可读取工作区清单时为 true）。 */
  canAttachProjectRoots?: boolean
  /** 主项目 id：多选弹窗里置灰且不可取消。 */
  primaryProjectId?: string
  planModeAvailable?: boolean
  collaborationMode?: CollaborationMode
  planModeBusy?: boolean
  planModeDisabled?: boolean
  planModeAppliesNextTurn?: boolean
  /** P2-3：当前会话是否已开启审批旁路（会话级提权，见 RunModePanel）。 */
  approvalBypass?: boolean
  /** M1 T5：网关 `usage.status` 的 contextStatus；null/缺失时脚注整块不渲染。 */
  contextStatus?: ContextStatus | null
  /** 窗口扩容写入中：避免重复点击发出多次 sessions.patch。 */
  contextWindowBusy?: boolean
  replanActive?: boolean
  promptCacheKeepaliveAvailable?: boolean
  promptCacheKeepaliveSessionReady?: boolean
  promptCacheKeepaliveStatus?: PromptCacheKeepaliveStatus | null
  /**
   * task #20：「生成任务简报」菜单项。available 只控显隐（会话键就绪），
   * enabled 要求输入框已有文字；pending 期间条目禁用并显示蒸馏进行中文案。
   */
  briefActionAvailable?: boolean
  briefActionEnabled?: boolean
  briefActionPending?: boolean
  /** Collapsed to a single-line input (floating-composer retract). */
  collapsed?: boolean
  /** Floating-composer toggle: false docks the panel (solid surface, no
      glass) even though the composer still renders in the normal layout. */
  floating?: boolean
/** D-02：在底栏渲染 3×3 模式选择胶囊（仅 ChatView 开启）。 */
  showPresets?: boolean
  /**
   * 模式聚合：把智能体 / 团队 / 蜂群 / 能力四个入口收进一枚「编排」浮层。
   * 默认 false —— 直接挂载 ChatComposer 的既有测试与嵌入方仍看到四个按钮。
   */
  compactModes?: boolean
  /** P2·E：对话编排状态。form 非 single 时，父级把当前输入提交给 orchestrate.run。 */
  orchestration?: OrchestrationState
}>(), {
  canChooseProject: true,
  canAttachProjectRoots: false,
  primaryProjectId: '',
  projectRootOptions: () => [],
  projectRoots: () => [],
  codingModeEnabled: false,
  codingModeSettingsBusy: false,
  effort: 'normal',
  capability: null,
  effortAutoUpgrade: true,
  effortOrigin: 'unset',
  effortWireHint: '',
  effortWireUnsupported: false,
  inputDisabled: false,
  safeSetupAvailable: false,
  floating: false,
  contextWindowBusy: false,
  showPresets: false,
  compactModes: false,
})

const emit = defineEmits<{
  beforeinput: [event: InputEvent]
  compositionChange: [value: boolean]
  fileChange: [event: Event]
  input: [event: Event]
  keydown: [event: KeyboardEvent]
  removeAttachment: [index: number]
  retryAttachment: [index: number]
  send: []
  setBusySendMode: [mode: 'queue' | 'steer']
  setRunMode: [mode: SandboxRunMode]
  setModelRoutingMode: [mode: ModelRoutingMode]
  setEffort: [level: EffortLevel]
  setEffortAutoUpgrade: [enabled: boolean]
  /** 「跟随任务」：清掉本会话钉死的档位，交回按任务自动分层。 */
  resetEffort: []
  /** 输入框窗口胶囊：把当前会话上下文上限写到模型声明的最大值。 */
  activateContextWindow: [tokens: number]
  setCodingModeEnabled: [enabled: boolean]
  setCollaborationMode: [mode: CollaborationMode]
  setApprovalBypass: [enabled: boolean]
  cancelReplan: []
  voiceInput: []
  voiceSetup: []
  exportMarkdown: []
  stop: []
  chooseProject: []
  closeProject: []
  /** 多选弹窗确认：完整的附加项目 id 集合（不含主项目）。 */
  applyProjectRoots: [ids: string[]]
  /** 移除单个附加项目 chip。 */
  removeProjectRoot: [id: string]
  /** 「+」菜单 → 斜杠命令 / 工作区文件树；管理出口保留原路返回。 */
  openCommands: []
  openArtifacts: []
  openFileTree: []
  manageReferences: [category: ReferenceCategory]
  exploreReferences: [category: ReferenceCategory]
  openPromptCacheKeepalive: []
  refreshPromptCacheKeepalive: []
  /** task #20：请求把当前输入提交给 brief.distill。 */
  distillBrief: []
/** Request the parent to restore the full (expanded) composer. */
  expand: []
  /** P2·E：编排状态补丁（面板单选/开关 → 父级合并）。form 推导在本组件 handler 完成。 */
  updateOrchestration: [patch: Partial<OrchestrationState>]
}>()

const { t } = useI18n()

/**
 * 输入区下方的推理档回显：只承接用户能据以行动的信息。
 *
 * `model.effort.last` 的注入明细在各语言文案里都带 `{field}={value}`
 * （如 `Injected reasoning_effort=low ...` / `已向 … 注入 reasoning_effort=low`），
 * 这类参数注入属于系统行为，不能把内部字段名摊在面向用户的输入区。
 */
const composerWireHint = computed(() => {
  const hint = (props.effortWireHint || '').trim()
  if (!hint) return ''
  if (/[a-z0-9_.]+=/i.test(hint) || /\binjected\b/i.test(hint)) return ''
  return hint
})

// 缓存指标：展开时才拉取，避免每次挂载都多打一个 RPC；展开后随用量刷新。
const { metrics: cacheMetrics, load: loadCacheMetrics } = useCacheMetrics()
const cacheOpen = ref(false)
async function toggleCacheMetrics(): Promise<void> {
  cacheOpen.value = !cacheOpen.value
  if (cacheOpen.value) await loadCacheMetrics()
}
watch(
  () => props.contextStatus,
  () => {
    if (cacheOpen.value) void loadCacheMetrics()
  },
)

const inputText = defineModel<string>({ required: true })
const selectionStart = defineModel<number>('selectionStart', { default: 0 })
const selectionEnd = defineModel<number>('selectionEnd', { default: 0 })
const composerEl = ref<HTMLElement | null>(null)
const textareaEl = ref<HTMLTextAreaElement | null>(null)
// 输入框自身焦点：键位提示只跟它走（不跟 popover / 按钮的 focus-within 混同）。
const textareaFocused = ref(false)
function onTextareaFocus() {
  textareaFocused.value = true
  emit('expand')
}
function onTextareaBlur() {
  textareaFocused.value = false
}
const fileInputEl = ref<HTMLInputElement | null>(null)
const modelPickerRef = ref<InstanceType<typeof ChatModelPicker> | null>(null)
// 附加项目多选弹窗的开合是纯 UI 状态；附加项目集合本身由 ChatView 单例持有。
const projectRootsOpen = ref(false)

function applyProjectRoots(ids: string[]) {
  projectRootsOpen.value = false
  emit('applyProjectRoots', ids)
}
// 输入区浮层是**单槽**状态：同一时刻只允许一个浮层存在。
//
// 此前这里是 7 个独立的 `ref(false)`，「互斥」靠零散 watch 手工维护，只覆盖了
// Add / More / RunMode 三者。后果在真机上可见：先开「执行模式与路由」，再点
// 「模式与能力」，两个面板会同时挂在输入区上方互相叠压、下缘被裁切。
// 改成单槽后互斥是**结构性的**（写入即抢占），不再依赖某处补 watch。
type ComposerPopover = 'add' | 'reference' | 'runMode' | 'more' | 'agent' | 'team' | 'swarm' | 'mode' | 'generate'

const activePopover = ref<ComposerPopover | null>(null)

/** 把一个具名浮层映射成 `v-model:open` 可用的可写布尔。 */
function popoverOpen(name: ComposerPopover) {
  return computed({
    get: () => activePopover.value === name,
    set: (open: boolean) => {
      if (open) {
        activePopover.value = name
      } else if (activePopover.value === name) {
        activePopover.value = null
      }
    },
  })
}

const addMenuOpen = popoverOpen('add')
const generatePanelOpen = popoverOpen('generate')
const runModePanelOpen = popoverOpen('runMode')
const moreActionsOpen = popoverOpen('more')
// P2·E 编排四面板：子智能体指派 / 团队专家 / 蜂群 / 模式能力。
const agentPanelOpen = popoverOpen('agent')
const teamPanelOpen = popoverOpen('team')
const swarmPanelOpen = popoverOpen('swarm')
const modePanelOpen = popoverOpen('mode')
const agentPanelAnchorEl = ref<HTMLElement | null>(null)
const teamPanelAnchorEl = ref<HTMLElement | null>(null)
const swarmPanelAnchorEl = ref<HTMLElement | null>(null)
const modePanelAnchorEl = ref<HTMLElement | null>(null)
// 模式聚合浮层（compactModes=true 时渲染）：把上面四个入口收进一枚按钮。
const modeClusterEl = ref<HTMLElement | null>(null)
const modeClusterOpen = ref(false)
/** 已启用的编排入口数：只用来在触发按钮上给一个轻量角标，0 时不显示。 */
const activeModeCount = computed(() => {
  const o = props.orchestration
  if (!o) return 0
  return (o.agents?.length ? 1 : 0)
    + (o.teams?.length ? 1 : 0)
    + (o.swarmOn ? 1 : 0)
    + (o.modeKey && o.modeKey !== 'standard_doit' ? 1 : 0)
})
// P3 打通：模式矩阵 ↔ 编排面板共享同一全局 3×3 状态源（activeUserMode）。
const { activeUserMode } = useActiveMode()

// 「+」与「@」共用同一份实体目录；选中的能力/材料都进入统一 chip 状态。
const mentionPopoverEl = ref<InstanceType<typeof ComposerMentionPopover> | null>(null)
const mentionQuery = ref<string | null>(null)
const referenceCategory = ref<ReferenceCategory | null>(null)
const imeComposing = ref(false)

function updateMentionTrigger() {
  if (imeComposing.value) {
    mentionQuery.value = null
    return
  }
  const m = /(^|\s)@([^\s@]*)$/.exec(inputText.value)
  mentionQuery.value = m ? m[2] : null
}
watch(inputText, updateMentionTrigger)

function onCompositionStart() {
  imeComposing.value = true
  mentionQuery.value = null
  emit('compositionChange', true)
}
function onCompositionEnd() {
  imeComposing.value = false
  emit('compositionChange', false)
  // v-model 在 compositionend 同轮还会补发最后一次 input；等它落进响应式状态再判定 @。
  void nextTick(updateMentionTrigger)
}
function syncSelection() {
  selectionStart.value = textareaEl.value?.selectionStart ?? inputText.value.length
  selectionEnd.value = textareaEl.value?.selectionEnd ?? selectionStart.value
}

function openReferencePicker(category: ReferenceCategory) {
  mentionQuery.value = null
  referenceCategory.value = category
  activePopover.value = 'reference'
  mentionPopoverEl.value?.focusSearch()
}

function onTextareaKeydown(event: KeyboardEvent) {
  if (event.isComposing || event.keyCode === 229 || imeComposing.value) return
  if ((mentionQuery.value !== null || referenceCategory.value !== null) && mentionPopoverEl.value) {
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault()
      mentionPopoverEl.value.move(event.key === 'ArrowDown' ? 1 : -1)
      return
    }
    if ((event.key === 'Enter' || event.key === 'Tab') && mentionPopoverEl.value.hasCandidates()) {
      event.preventDefault()
      mentionPopoverEl.value.selectActive()
      return
    }
    if (event.key === 'Escape') {
      event.preventDefault()
      closeAllPopovers()
      return
    }
  }
  emit('keydown', event)
}

function applyMention(payload: { label: string; ref?: ContextRefItem; attachmentId?: number }) {
  const text = inputText.value
  const m = /(^|\s)@([^\s@]*)$/.exec(text)
  if (m) {
    inputText.value = payload.attachmentId !== undefined
      ? `${text.slice(0, m.index)}${m[1]}`
      : `${text.slice(0, m.index)}${m[1]}@${payload.label} `
  }
  if (payload.ref) addContextRef(payload.ref)
  mentionQuery.value = null
  referenceCategory.value = null
  activePopover.value = null
  void nextTick(() => {
    textareaEl.value?.focus()
    syncSelection()
  })
}

function manageReferences(category: ReferenceCategory) {
  closeAllPopovers()
  emit('manageReferences', category)
}
function exploreReferences(category: ReferenceCategory) {
  closeAllPopovers()
  emit('exploreReferences', category)
}

const contextRefs = useContextRefs()
const ordinaryContextRefs = computed(() => contextRefs.value.filter(ref => ref.kind !== 'session_ref'))
const hasSessionRefCards = computed(() => contextRefs.value.some(ref =>
  ref.kind === 'session_ref' && ref.sessionRef?.sessionKey === props.sessionKey,
))
const sessionRefComposerEl = ref<InstanceType<typeof SessionRefComposer> | null>(null)
const sessionRefBudgetText = computed(() => {
  if (!props.sessionKey) return ''
  const receipts = sessionRefBudgetReceipts(props.sessionKey)
  if (!receipts.length) return ''
  const omitted = receipts.reduce((sum, item) => sum + item.omittedRanges.length, 0)
  return [
    t('chat.sessionRefs.sendBudget', {
      cards: receipts.length,
      chars: receipts.reduce((sum, item) => sum + item.chars, 0),
    }),
    omitted ? t('chat.sessionRefs.omittedCount', { count: omitted }) : '',
  ].filter(Boolean).join(' · ')
})
function removeRef(kind: string, id: string) {
  removeContextRef(kind, id)
}
function onSessionRefNotice(message: string, tone: 'info' | 'danger') {
  // 卡片自身保留错误；这里复用现有发送状态区，不新增全局通知中心。
  if (tone === 'danger') sessionRefNotice.value = message
}
const sessionRefNotice = ref('')
watch(contextRefs, () => { sessionRefNotice.value = '' }, { deep: true })
const sessionRefBlockedMessage = computed(() => {
  if (!props.sessionKey) return ''
  return sessionRefComposerEl.value?.blockedSendMessage(
    props.sessionKey,
    props.projectWorkspace?.id || null,
  ) || ''
})
const effectiveSendBlockedMessage = computed(() =>
  props.sendBlockedMessage
  || sessionRefBlockedMessage.value
  || (props.sessionKey ? sessionRefSendBlockedReason(props.sessionKey) : '')
  || sessionRefNotice.value,
)
watch(sessionRefBlockedMessage, (value) => { if (value) sessionRefNotice.value = '' })
/** 教学 chip 只服务「空会话」首次输入：进入既有对话后不再占用输入区。 */
const showAffordanceChips = computed(() =>
  props.isNewLanding
  && inputText.value.trim() === ''
  && !props.inputDisabled
  && !props.isStreaming,
)

/** 键位提示只在输入框获得焦点且内容为空时出现，避免常驻噪声。 */
const showKeyHint = computed(() =>
  textareaFocused.value
  && inputText.value.trim() === ''
  && !props.inputDisabled
  && !props.isStreaming,
)

/** 上下文条告警态：tier 非 normal；未下发 tier 时退回压力与首档阈值比较。 */
const contextStatusAlert = computed(() => {
  const status = props.contextStatus
  if (!status) return false
  const tier = String(status.tier ?? '').trim()
  if (tier) return tier !== 'normal'
  const pressure = Number(status.pressure)
  if (!Number.isFinite(pressure)) return false
  const ladder = Array.isArray(status.ladder)
    ? status.ladder.map((value) => Number(value)).filter((value) => Number.isFinite(value) && value > 0)
    : []
  const watchThreshold = ladder[0] ?? 0.6
  return pressure >= watchThreshold
})

/* 上下文条上的运行模式胶囊：显示当前模式，点击切到另一种允许模式。
   与底部 RunModePanel 共用同一个 emit，不产生第二套写入路径。 */
const runModeChipLabel = computed(() => {
  if (!props.allowedRunModes?.length) return ''
  return normalizeSandboxRunMode(props.runMode) === 'safe'
    ? t('chat.composer.runModeSafe')
    : t('chat.composer.runModeFull')
})

function toggleRunModeChip() {
  if (props.runModeLocked) return
  const current = normalizeSandboxRunMode(props.runMode)
  const next: SandboxRunMode = current === 'safe' ? 'full' : 'safe'
  if (!props.allowedRunModes.includes(next)) return
  emit('setRunMode', next)
}

/* 权限三段（只读 / 沙箱内可写 / 完全访问）：由 permissionTier(runMode, 协作模式)
   推导当前档，切换只回落到既有的 setRunMode / setCollaborationMode emit ——
   不新增状态，也不新增写入路径（与 RunModePanel 同一真源）。 */
const permissionTierValue = computed(() =>
  permissionTier(normalizeSandboxRunMode(props.runMode), props.collaborationMode || 'default'),
)
const permissionTiers = computed(() => {
  if (!props.allowedRunModes?.length) return [] as PermissionTier[]
  const tiers: PermissionTier[] = ['readonly', 'workspace', 'full']
  return tiers.filter(tier => (
    tier === 'readonly'
      ? props.planModeAvailable === true
      : props.allowedRunModes.includes(tier === 'workspace' ? 'safe' : 'full')
  ))
})
const permissionTiersBusy = computed(() => props.planModeBusy === true || props.planModeDisabled === true)

function applyPermissionTier(tier: PermissionTier) {
  if (props.runModeLocked || permissionTierValue.value === tier) return
  const changes = changesForTier(
    normalizeSandboxRunMode(props.runMode),
    props.collaborationMode || 'default',
    tier,
  )
  if (changes.collaborationMode) emit('setCollaborationMode', changes.collaborationMode)
  if (changes.runMode) emit('setRunMode', changes.runMode)
}
const promptCacheKeepaliveStatusText = computed(() => {
  const status = props.promptCacheKeepaliveStatus
  if (!status || status.state === 'off') return ''
  return t(`chat.promptCacheKeepalive.states.${status.state}`)
})
const promptCacheKeepaliveAriaLabel = computed(() => {
  const action = t('chat.promptCacheKeepalive.action')
  return promptCacheKeepaliveStatusText.value
    ? `${action}. ${promptCacheKeepaliveStatusText.value}`
    : action
})

// "NEW" badge on the routing control — the single-model AI router is now the
// default, so flag it until the user first opens the control, then never again.
const ROUTER_NEW_BADGE_KEY = 'marguerite.composer.routerNewBadgeSeen'
const routerNewBadgeSeen = ref(false)
try {
  routerNewBadgeSeen.value = localStorage.getItem(ROUTER_NEW_BADGE_KEY) === '1'
} catch { /* localStorage unavailable */ }
const showRouterNewBadge = computed(() => !routerNewBadgeSeen.value)
function dismissRouterNewBadge() {
  if (routerNewBadgeSeen.value) return
  routerNewBadgeSeen.value = true
  try {
    localStorage.setItem(ROUTER_NEW_BADGE_KEY, '1')
  } catch { /* localStorage unavailable */ }
}
const addMenuAnchorEl = ref<HTMLElement | null>(null)
const moreActionsAnchorEl = ref<HTMLElement | null>(null)
/** <480px 的「更多」抽屉：默认收起，只保留输入框与发送键。 */
const mobileMoreOpen = ref(false)
// 能力托盘：常驻输入区只留 附件 / @ / 模型 / 发送，其余收进 ⌘ 浮层。
const trayOpen = ref(false)
watch(() => props.collapsed, (collapsed) => {
  if (collapsed) mobileMoreOpen.value = false
})

const anyPopoverOpen = computed(() =>
  activePopover.value !== null || (props.compactModes && modeClusterOpen.value))

// 「@」候选与输入区浮层互斥：单槽状态，直接清空即可。
watch(mentionQuery, (q) => {
  if (q !== null) {
    referenceCategory.value = null
    activePopover.value = null
  }
})

function eventInsideRoot(event: PointerEvent, root: HTMLElement | null): boolean {
  if (!root) return false
  const path = typeof event.composedPath === 'function' ? event.composedPath() : []
  if (path.includes(root)) return true
  return event.target instanceof Node && root.contains(event.target)
}

function closeOpenPopoversFromOutside(event: PointerEvent) {
  if (referenceCategory.value !== null && !eventInsideRoot(event, composerEl.value)) {
    referenceCategory.value = null
    if (activePopover.value === 'reference') activePopover.value = null
  }
  if (addMenuOpen.value && !eventInsideRoot(event, addMenuAnchorEl.value)) {
    addMenuOpen.value = false
  }
  if (
    moreActionsOpen.value &&
    !eventInsideRoot(event, moreActionsAnchorEl.value)
  ) {
    moreActionsOpen.value = false
  }
  if (agentPanelOpen.value && !eventInsideRoot(event, agentPanelAnchorEl.value)) {
    agentPanelOpen.value = false
  }
  if (teamPanelOpen.value && !eventInsideRoot(event, teamPanelAnchorEl.value)) {
    teamPanelOpen.value = false
  }
  if (swarmPanelOpen.value && !eventInsideRoot(event, swarmPanelAnchorEl.value)) {
    swarmPanelOpen.value = false
  }
  if (modePanelOpen.value && !eventInsideRoot(event, modePanelAnchorEl.value)) {
    modePanelOpen.value = false
  }
  if (modeClusterOpen.value && !eventInsideRoot(event, modeClusterEl.value)) {
    modeClusterOpen.value = false
  }
}

watch(anyPopoverOpen, (open) => {
  if (open) {
    document.addEventListener('pointerdown', closeOpenPopoversFromOutside, true)
  } else {
    document.removeEventListener('pointerdown', closeOpenPopoversFromOutside, true)
  }
}, { immediate: true })

onBeforeUnmount(() => {
  document.removeEventListener('pointerdown', closeOpenPopoversFromOutside, true)
})

// 首次展开统一模式面板时消除「NEW」角标（原在路由按钮上）。
// 浮层互斥已由单槽状态保证，这里不再手工关闭其它面板。
watch(runModePanelOpen, (isOpen) => {
  if (isOpen) dismissRouterNewBadge()
})

// 「高级 ▾」：打开既有 RunModePanel（内含全量的 RunMode / PlanMode / ModelRouting）。
function openAdvancedFromPresets() {
  runModePanelOpen.value = true
}

function closeAllPopovers() {
  activePopover.value = null
  mentionQuery.value = null
  referenceCategory.value = null
  modeClusterOpen.value = false
}

/// 发送按钮：先收起所有浮层再提交。
///
/// 否则蜂群浮层会留在原地盖住刚出现的编排泳道卡片右侧（真机可见），
/// 用户以为「卡片没显示全」，实际是被浮层遮住了。
function submitFromButton() {
  closeAllPopovers()
  // 真正的 render 预检在 useChatSend 统一发送路径中执行，回车/自动发送也会经过。
  emit('send')
}

// The retract animation collapses the footer with overflow clipping; any open
// menu would be clipped/vanished mid-flight, so close menus the moment the
// composer starts collapsing.
watch(() => props.collapsed, (collapsed) => {
  if (collapsed) closeAllPopovers()
})

function toggleMoreActions() {
  const opening = activePopover.value !== 'more'
  activePopover.value = opening ? 'more' : null
  if (
    opening
    && props.promptCacheKeepaliveAvailable
    && props.promptCacheKeepaliveSessionReady
  ) {
    emit('refreshPromptCacheKeepalive')
  }
}

/** ≤820px：右侧浮条隐藏，从「更多」打开工作台（文件树标签）。 */
function openWorkbenchFromMore() {
  closeAllPopovers()
  emit('openFileTree')
}

/** 点同一个控件开/关；点另一个控件直接抢占（单槽状态的语义）。 */
function togglePopover(name: ComposerPopover) {
  activePopover.value = activePopover.value === name ? null : name
}

function toggleAddMenu() {
  togglePopover('add')
}

/**
 * 「+」→「生成图片/视频」：`MaterialSourcePicker` 只做前端校验，不发 RPC
 * （网关没有通用 tools.invoke）。宿主把 launch 载荷组织成一句话填入输入框，
 * 并立即触发正常发送 —— 真实生成仍由主智能体调用 image_generate / video_generate。
 */
function applyMaterialSourceLaunch(payload: {
  tool: 'image' | 'video'
  toolName: string
  source: MaterialSource
  args: Record<string, string>
}) {
  const kindLabel = payload.tool === 'video'
    ? t('settings.multimodalGen.toolVideo')
    : t('settings.multimodalGen.toolImage')
  const sourceKeys: Record<MaterialSource['kind'], string> = {
    web: 'optionWeb',
    generate: 'optionGenerate',
    directory: 'optionDirectory',
    custom: 'optionCustom',
  }
  const sourceLabel = t(`settings.materialSource.${sourceKeys[payload.source.kind]}`)
  const sourceText = payload.source.value.trim()
    ? `${sourceLabel}: ${payload.source.value.trim()}`
    : sourceLabel
  const extraArgs = Object.entries(payload.args)
    .filter(([key]) => key !== 'prompt')
    .map(([key, value]) => `${key}="${value}"`)
    .join('; ')
  inputText.value = t('chat.addMenu.generateMedia.instruction', {
    tool: payload.toolName,
    kind: kindLabel,
    prompt: payload.args.prompt ?? '',
    args: extraArgs || '—',
    source: sourceText,
  })
  generatePanelOpen.value = false
  nextTick(() => {
    textareaEl.value?.focus()
    emit('send')
  })
}

// ── P2·E 编排四面板：互斥由单槽状态保证 ─────────────────────────────
function toggleAgentPanel() {
  togglePopover('agent')
}
function toggleTeamPanel() {
  togglePopover('team')
}
function closeTeamPanel(event: KeyboardEvent) {
  if (!teamPanelOpen.value || hasOpenDialogLayer() || event.isComposing || event.keyCode === 229) return
  event.preventDefault()
  event.stopPropagation()
  teamPanelOpen.value = false
  teamPanelAnchorEl.value?.querySelector<HTMLButtonElement>('button[aria-haspopup="dialog"]')?.focus()
}
function toggleSwarmPanel() {
  togglePopover('swarm')
}
function toggleModePanel() {
  togglePopover('mode')
}

// ── P2·E 编排状态补丁：面板单选/开关 → updateOrchestration ─────────
// form 由「最后一次选择」即时推导，保证任意时刻 form 与面板状态一致：
//   agents 非空 → subagent；选团队 → team/expert；开蜂群 → swarm；
//   对应面板清空/关闭 → 回落 single（原 chat.send 路径）。
function applyOrchestration(patch: Partial<OrchestrationState>) {
  emit('updateOrchestration', patch)
}

function applyAgents(agents: string[]) {
  const patch: Partial<OrchestrationState> = { agents }
  if (agents.length > 0) {
    patch.form = 'subagent'
  } else if (props.orchestration?.form === 'subagent') {
    patch.form = 'single'
  }
  applyOrchestration(patch)
}

const hasDeliverySquad = computed(() =>
  (props.orchestration?.teams ?? []).includes('delivery_squad'),
)

/** One-click summon used by the "交付团" chip; the picker remains the full control. */
function toggleDeliverySquad() {
  const current = props.orchestration?.teams ?? []
  const next = current.includes('delivery_squad')
    ? current.filter(id => id !== 'delivery_squad')
    : [...current, 'delivery_squad'].slice(0, 8)
  applyTeams(next)
}

/** 团队多选：点已选项 = 取消；至少选一个后按「是否含专家团」推导 team/expert。 */
function toggleTeam(teamId: string) {
  const current = props.orchestration?.teams ?? []
  const next = current.includes(teamId)
    ? current.filter(id => id !== teamId)
    : [...current, teamId].slice(0, 8)
  applyTeams(next)
}

function clearTeams() {
  applyTeams([])
}

function applyTeams(teams: string[]) {
  if (teams.length === 0) {
    applyOrchestration({ teams: [], form: 'single', confirmed: false })
    return
  }
  const isExpert = teams.some(id => EXPERT_TEAMS.some(t => t.id === id))
  applyOrchestration({
    teams,
    form: isExpert ? 'expert' : 'team',
    confirmed: false,
  })
}

function applySwarmOn(on: boolean) {
  const patch: Partial<OrchestrationState> = { swarmOn: on }
  if (on) {
    patch.form = 'swarm'
  } else if (props.orchestration?.form === 'swarm') {
    patch.form = 'single'
  }
  applyOrchestration(patch)
}

function applySwarmSize(size: number) {
  applyOrchestration({ swarmSize: size })
}

// P3 打通（反向）：外部模式切换（徽标菜单 / ModeMatrix / 路由保存）经
// `session.event.mode.changed` 广播更新 activeUserMode；这里把最新格位回填到
// 编排面板，保证「任一界面操作 → 全工作台一致」。
// 2026-10-24：能力面板不再画 3×3 矩阵（与「模式」弹层重复），档位只在 ModeMatrix 改。
watch(activeUserMode, (um) => {
  if (um?.key && props.orchestration && um.key !== props.orchestration.modeKey) {
    emit('updateOrchestration', { modeKey: um.key })
  }
})

function applyCapabilities(capabilities: string[]) {
  applyOrchestration({ capabilities })
}

function triggerVoice() {
  moreActionsOpen.value = false
  if (props.voiceReady) {
    emit('voiceInput')
  } else {
    emit('voiceSetup')
  }
}

function exportConversation() {
  moreActionsOpen.value = false
  emit('exportMarkdown')
}

function openPromptCacheKeepalive() {
  if (!props.promptCacheKeepaliveSessionReady) return
  moreActionsOpen.value = false
  emit('openPromptCacheKeepalive')
}

// task #20：把当前输入交给 brief.distill（重入守卫在 createBriefController 里，
// 这里只做入口级门禁：无文字/在飞时直接不响应）。
function triggerBriefDistill() {
  if (!props.briefActionEnabled || props.briefActionPending) return
  moreActionsOpen.value = false
  emit('distillBrief')
}

function composerElement(): HTMLElement | null {
  return composerEl.value
}

function canCollapse(): boolean {
  const activeElement = document.activeElement
  return !anyPopoverOpen.value
    && (
      !activeElement
      || activeElement === textareaEl.value
      || !composerEl.value?.contains(activeElement)
    )
}

function documentCanReceiveFocus(): boolean {
  return document.visibilityState === 'visible' && document.hasFocus()
}

function applySelectionRange() {
  const textarea = textareaEl.value
  if (!textarea) return
  const textLength = inputText.value.length
  const start = Math.min(Math.max(0, selectionStart.value), textLength)
  const end = Math.min(Math.max(start, selectionEnd.value), textLength)
  textarea.setSelectionRange(start, end)
}

function restoreSelection() {
  void nextTick(applySelectionRange)
}

function focusTextarea() {
  // Programmatic focus must never reactivate a background/minimized browser
  // window. Recheck inside nextTick because the page can lose focus between
  // scheduling and execution (GitHub issue 382).
  if (!documentCanReceiveFocus()) return
  nextTick(() => {
    if (!documentCanReceiveFocus()) return
    textareaEl.value?.focus()
    applySelectionRange()
  })
}

/**
 * 对话页唯一的模型可写入口在输入框右侧；顶栏/落地页的只读回显点一下
 * 就滚到这里并把选择器打开，避免出现第二套可写事实源。
 */
function openModelPicker() {
  composerEl.value?.scrollIntoView?.({ block: 'end', behavior: 'smooth' })
  nextTick(() => modelPickerRef.value?.open())
}

function isTextareaFocused(): boolean {
  return document.activeElement === textareaEl.value
}

function resizeTextarea() {
  nextTick(() => {
    const ta = textareaEl.value
    if (!ta) return
    ta.style.height = 'auto'
    ta.style.height = Math.min(ta.scrollHeight, 160) + 'px'
  })
}

defineExpose<ChatComposerExpose>({
  composerElement,
  canCollapse,
  focusTextarea,
  restoreSelection,
  isTextareaFocused,
  resizeTextarea,
  openModelPicker,
})
</script>

<style scoped>
.chat-composer .hidden {
  display: none;
}

.chat-composer {
  padding: 0.75rem 1.5rem 1.875rem;
  border-top: 0;
  background: var(--bg-surface);
  flex-shrink: 0;
}

.chat-composer--floating {
  /* No bottom-bar band: leave breathing room around the glass card while the
     disabled preference retains the established docked surface exactly. */
  padding: 0.5rem 1.5rem 1.25rem;
  background: transparent;
}

.chat-composer--new-landing {
  width: min(calc(100% - 48px), 820px);
  margin: 0 auto;
  padding: 0;
  background: transparent;
}

.chat-composer-inner {
  width: min(100%, var(--composer-col, 820px));
  margin: 0 auto;
}

.chat-project-chip {
  flex: 0 1 auto;
  min-width: 0;
  width: fit-content;
  max-width: min(220px, 42vw);
  display: inline-flex;
  align-items: center;
  gap: var(--sp-1);
  min-height: 30px;
  padding: 3px 6px;
  border: 0;
  border-radius: var(--radius-control);
  background: transparent;
  color: var(--text-muted);
  font-size: var(--fs-xs);
}
.chat-project-chip > .icon {
  flex: 0 0 auto;
  color: var(--text-dim);
}
.chat-project-chip__name {
  flex: 0 1 auto;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-weight: 400;
}
.chat-project-chip__status {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--warning, var(--text-muted));
  font-size: var(--fs-xs);
}
.chat-project-chip button {
  flex: 0 0 auto;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  padding: 2px;
  border: 0;
  border-radius: var(--radius-full);
  background: transparent;
  color: inherit;
  cursor: pointer;
}
.chat-project-chip button:hover,
.chat-project-chip button:focus-visible {
  outline: 0;
  background: var(--bg-hover);
  color: var(--text);
}
.chat-project-chip[data-status="unavailable"],
.chat-project-chip[data-status="removed"],
.chat-project-chip[data-status="error"] {
  background: color-mix(in srgb, var(--warn) 7%, transparent);
}
.chat-coding-mode-chip {
  flex: 0 0 auto;
  min-height: 30px;
  display: inline-flex;
  align-items: center;
  gap: var(--sp-1);
  padding: 3px 7px 3px 9px;
  border: 1px solid color-mix(in srgb, var(--accent) 28%, transparent);
  border-radius: var(--radius-full);
  background: color-mix(in srgb, var(--accent) 9%, transparent);
  color: var(--accent);
  font: inherit;
  font-size: var(--fs-xs);
  font-weight: 650;
  line-height: 1;
  cursor: pointer;
  transition:
    border-color var(--dur-fast),
    background var(--dur-fast),
    color var(--dur-fast);
}
.chat-coding-mode-chip:hover,
.chat-coding-mode-chip:focus-visible {
  outline: 0;
  border-color: color-mix(in srgb, var(--accent) 48%, transparent);
  background: color-mix(in srgb, var(--accent) 15%, transparent);
  color: var(--accent-hover);
}
.chat-coding-mode-chip:focus-visible {
  box-shadow: var(--focus-ring);
}
.chat-coding-mode-chip:disabled {
  cursor: default;
  opacity: var(--state-disabled-opacity);
}
.chat-project-choose {
  flex-shrink: 0;
  max-width: 100%;
  display: inline-flex;
  align-items: center;
  gap: var(--sp-1);
  min-height: 30px;
  padding: 3px 7px;
  border: 0;
  border-radius: var(--radius-full);
  background: transparent;
  color: var(--text-muted);
  font-size: var(--fs-xs);
  font-weight: 600;
  cursor: pointer;
  transition:
    color var(--dur-fast),
    background var(--dur-fast),
    transform var(--dur-fast);
}
.chat-project-choose > .icon:first-child { color: var(--accent); }
.chat-project-choose__chevron {
  opacity: 0.55;
  transition: opacity var(--dur-fast);
}
.chat-project-choose:hover,
.chat-project-choose:focus-visible {
  color: var(--text);
  background: color-mix(in srgb, var(--accent) 7%, transparent);
}
.chat-project-choose:hover .chat-project-choose__chevron,
.chat-project-choose:focus-visible .chat-project-choose__chevron {
  opacity: 0.9;
}

.chat-composer--new-landing .chat-composer-inner {
  width: 100%;
}

.chat-ai-disclaimer {
  margin: 0.5rem 0 0;
  color: var(--text-muted);
  font-size: var(--fs-xs);
  line-height: 1.5;
  text-align: center;
}

/* Transcript content deliberately scrolls underneath the floating dock. The
   input panel owns its glass surface, but the disclaimer sits outside that
   panel; give the note its own content-sized surface so translated/wrapped
   copy never collides visually with a message passing behind it. */
.chat-composer--floating .chat-collapse-region--disclaimer > .chat-ai-disclaimer {
  width: fit-content;
  max-width: 100%;
  margin-inline: auto;
  padding: 0.25rem 0.75rem;
  border: 1px solid color-mix(in srgb, var(--border) 68%, transparent);
  border-radius: var(--radius-full);
  background: color-mix(in srgb, var(--bg-surface) 92%, transparent);
  box-shadow: 0 8px 20px -16px color-mix(in srgb, var(--text) 32%, transparent);
  -webkit-backdrop-filter: blur(16px) saturate(125%);
  backdrop-filter: blur(16px) saturate(125%);
}

@supports not ((-webkit-backdrop-filter: blur(1px)) or (backdrop-filter: blur(1px))) {
  .chat-composer--floating .chat-collapse-region--disclaimer > .chat-ai-disclaimer {
    background: var(--bg-surface);
  }
}

@media (prefers-reduced-transparency: reduce) {
  .chat-composer--floating .chat-collapse-region--disclaimer > .chat-ai-disclaimer {
    background: var(--bg-surface);
    -webkit-backdrop-filter: none;
    backdrop-filter: none;
  }
}

.chat-composer-send-status {
  margin: 0.5rem 0 0;
  color: var(--warning, var(--text-muted));
  font-size: var(--fs-sm);
  line-height: 1.5;
  text-align: center;
}

.chat-attachments {
  display: flex;
  flex-wrap: wrap;
  gap: 0.375rem;
  margin-bottom: 0.5rem;
}

.attachment-chip {
  display: inline-flex;
  align-items: center;
  gap: 0.375rem;
  padding: 0.25rem 0.5rem;
  max-width: min(100%, 360px);
  background: var(--bg-elevated);
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  font-size: var(--fs-xs);
}

.attachment-chip--busy {
  opacity: 0.7;
}

.attachment-chip--failed {
  border-color: color-mix(in srgb, var(--danger) 38%, var(--border));
  background: color-mix(in srgb, var(--danger) 8%, var(--bg-elevated));
}

.attachment-chip--failed .attachment-chip__icon,
.attachment-chip--failed .attachment-chip__meta {
  color: var(--danger);
}

.attachment-chip__icon {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 16px;
  height: 16px;
  color: var(--text-muted);
}

.attachment-chip__thumb {
  width: 16px;
  height: 16px;
  border-radius: var(--radius-sm);
  object-fit: cover;
}

.attachment-chip__spinner {
  width: 12px;
  height: 12px;
  border: 2px solid var(--text-muted);
  border-top-color: transparent;
  border-radius: 50%;
  animation: spin var(--dur-ambient-800) linear infinite;
}

.attachment-chip__name {
  font-weight: 500;
  max-width: 150px;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.attachment-chip__meta {
  color: var(--text-dim);
  font-size: var(--fs-2xs);
  min-width: 0;
  max-width: 150px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.attachment-action {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex: 0 0 16px;
  padding: 0;
  width: 16px;
  height: 16px;
  background: none;
  border: none;
  cursor: pointer;
  color: var(--text-muted);
  font-size: var(--fs-sm);
}

.attachment-action:hover {
  color: var(--text);
}

/* 面板本体退居**容器**：辅助行（引用 chip / 上下文条 / 教学 chip）排在其内、
   卡之外；边框/底色/阴影全部集中在下面这张 `.chat-input-card`，页面因此
   只有一块主角面板，而不是套了两层的灰框。 */
.chat-input-panel {
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
  position: relative;
}

/* 输入卡：ChatGPT/Codex 式「一张卡」——顶部安静 meta 行、中部文本域、
   底部工具行；圆角/描边/投影由 --composer-* token 供主题覆写。 */
.chat-input-card {
  display: flex;
  flex-direction: column;
  min-height: var(--composer-min-height);
  border: 1px solid var(--composer-border);
  border-radius: var(--composer-radius);
  background: var(--composer-bg);
  box-shadow: var(--composer-shadow);
  position: relative;
}

.chat-input-card:focus-within {
  background: var(--composer-bg-focus);
  border-color: var(--composer-border-focus);
  box-shadow: var(--composer-shadow-focus);
}

.chat-context-status-row {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  flex-wrap: wrap;
  gap: var(--sp-2);
  min-height: 22px;
  padding: var(--sp-1) var(--sp-3) 0;
  color: var(--text-dim);
  font-size: var(--fs-xs);
}
/* 无告警时把上下文条压成单行并降低视觉权重；告警态沿用完整展示。 */
.chat-context-status-row--quiet {
  flex-wrap: nowrap;
  opacity: 0.72;
}
.chat-context-status-row--quiet:hover,
.chat-context-status-row--quiet:focus-within {
  opacity: 1;
}
.chat-context-status-row .context-auto-status {
  flex: 1 1 260px;
}
.chat-context-status-row .ctx-meter {
  flex: 0 0 auto;
}

/* 无引用卡片时，“引用会话”只是 meta 行里的一枚 24px 胶囊，不另占一行。
   旧实现带 8px 上内边距、28px 高度和 4px 下外边距，再叠加 panel gap，
   会在展开/收起态都多占 44px。已有卡片时切到下面的整行布局，自然增高。 */
.chat-context-status-row > :deep(.session-refs) {
  flex: 0 1 auto;
  min-width: 0;
  padding: 0;
}
.chat-context-status-row :deep(.session-refs__empty-add) {
  min-height: 24px;
  margin-bottom: 0;
  padding: 2px 8px;
}
.chat-context-status-row--has-session-refs {
  flex-wrap: wrap;
}
.chat-context-status-row--has-session-refs > :deep(.session-refs) {
  flex: 1 1 100%;
  margin-bottom: var(--sp-1);
}
.chat-context-status-row--has-session-refs :deep(.session-refs__cards) {
  flex-wrap: wrap;
}

/* 缓存指标收起为角标，明细在浮层里展开：默认不占输入区高度。 */
.chat-context-cache-anchor {
  flex: 0 0 auto;
}
.chat-context-cache-toggle {
  flex: 0 0 auto;
  /* 实测 66×23：23px 高低于 24px 触控下限。min-height 抬到 24，
     视觉高度不变的地方由内部 line-height 吸收。 */
  min-height: 24px;
  padding: 2px 8px;
  border: 1px solid var(--border);
  border-radius: var(--radius-pill);
  background: transparent;
  color: var(--text-dim);
  font-size: var(--fs-2xs);
  line-height: 1.4;
  cursor: pointer;
}
.chat-context-cache-toggle:hover {
  color: var(--text);
  border-color: color-mix(in srgb, var(--accent) 40%, var(--border));
}
.chat-context-cache-toggle[aria-expanded="true"] {
  color: var(--accent);
  border-color: color-mix(in srgb, var(--accent) 55%, var(--border));
}
.chat-context-cache-detail {
  position: absolute;
  right: 0;
  bottom: calc(100% + 6px);
  z-index: 40;
  width: min(360px, calc(100vw - 32px));
  padding: var(--sp-2) var(--sp-3);
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-md);
  background: var(--bg-elevated, var(--bg-surface));
  box-shadow: var(--shadow-xl);
}

/* Glass is opt-in. ChatComposer is also reused outside ChatView, where an
   opaque card remains the compatibility-safe default. */
.chat-composer--floating .chat-input-card {
  background: var(--composer-bg-floating);
  -webkit-backdrop-filter: blur(var(--composer-blur)) saturate(var(--composer-saturate));
  backdrop-filter: blur(var(--composer-blur)) saturate(var(--composer-saturate));
  box-shadow: var(--composer-shadow-floating);
}

.chat-composer--floating .chat-input-card:focus-within {
  background: var(--composer-bg-floating-focus);
}

@supports not ((-webkit-backdrop-filter: blur(1px)) or (backdrop-filter: blur(1px))) {
  .chat-composer--floating .chat-input-card {
    background: var(--composer-bg-docked);
  }
}

@media (prefers-reduced-transparency: reduce) {
  .chat-composer--floating .chat-input-card {
    background: var(--composer-bg-docked);
    -webkit-backdrop-filter: none;
    backdrop-filter: none;
  }
}

.chat-replan-draft {
  display: grid;
  grid-template-columns: auto minmax(0, 1fr) auto;
  align-items: center;
  gap: var(--sp-2);
  padding: var(--sp-2) var(--sp-3);
  border-bottom: 1px solid color-mix(in srgb, var(--accent) 24%, var(--border));
  border-radius: var(--radius-modal) var(--radius-modal) 0 0;
  background: color-mix(in srgb, var(--accent) 6%, transparent);
  color: var(--text-muted);
  font-size: var(--fs-xs);
}

.chat-replan-draft__icon {
  display: inline-flex;
  color: var(--accent);
}

.chat-replan-draft__copy {
  min-width: 0;
}

.chat-replan-draft__copy strong {
  margin-right: var(--sp-1);
  color: var(--text);
}

.chat-replan-draft__cancel {
  padding: 2px 7px;
  border: 1px solid transparent;
  border-radius: var(--radius-md);
  background: transparent;
  color: var(--text-muted);
  cursor: pointer;
  font: inherit;
}

.chat-replan-draft__cancel:hover,
.chat-replan-draft__cancel:focus-visible {
  border-color: var(--border);
  background: var(--bg-hover);
  color: var(--text);
  outline: none;
}

.chat-replan-draft__cancel:focus-visible {
  box-shadow: var(--focus-ring);
}

/* 落地页 composer 是「一张正常卡片」，不是 168px 的大空盒：收到 120px，
   桌面媒体查询再收到 96px。边框/圆角/投影沿用卡片档（--composer-radius 桌面 20px）。 */
.chat-composer--new-landing .chat-input-card {
  min-height: 120px;
  border-color: var(--composer-border);
  border-radius: var(--composer-radius);
  box-shadow: var(--composer-shadow);
}

/* Floating-composer retract: collapse to a single-line input with nothing
   else. Every region animates (opacity/height/transform) instead of snapping,
   and the composer's own padding tightens so the bar reads as one slim line. */
.chat-composer {
  transition: padding var(--dur-enter) cubic-bezier(0.4, 0, 0.2, 1);
}

.chat-composer--floating.chat-composer--collapsed {
  padding-bottom: 0.5rem;
}

/* Floating-composer toggle off (docked layout): the card is a solid surface
   — no glass to read the transcript through. Theme authority is the token,
   not an !important race against apple-modern. */
.chat-composer--docked .chat-input-card {
  background: var(--composer-bg-docked);
  -webkit-backdrop-filter: none;
  backdrop-filter: none;
}

/* A one-row grid animates to zero without imposing an arbitrary max-height on
   attachments or status copy. Expanded content therefore keeps its natural
   height, including on narrow screens and with many attachments. */
.chat-collapse-region {
  display: grid;
  grid-template-rows: minmax(0, 1fr);
  opacity: 1;
  overflow: hidden;
  transition:
    grid-template-rows var(--dur-enter) cubic-bezier(0.4, 0, 0.2, 1),
    opacity var(--dur-base) var(--ease-out),
    transform var(--dur-enter) cubic-bezier(0.4, 0, 0.2, 1),
    visibility 0s linear;
}

.chat-collapse-region > * {
  min-height: 0;
}

/* Composer menus are positioned above their anchors and must escape the
   animation wrapper while the footer is fully expanded. */
.chat-composer:not(.chat-composer--collapsed) .chat-collapse-region--footer {
  overflow: visible;
}

.chat-composer--collapsed .chat-collapse-region {
  grid-template-rows: minmax(0, 0fr);
  opacity: 0;
  transform: translateY(6px);
  visibility: hidden;
  pointer-events: none;
  overflow: hidden;
  transition:
    grid-template-rows var(--dur-enter) cubic-bezier(0.4, 0, 0.2, 1),
    opacity var(--dur-base) var(--ease-out),
    transform var(--dur-enter) cubic-bezier(0.4, 0, 0.2, 1),
    visibility 0s linear var(--dur-enter);
}

.chat-composer .chat-input-card {
  transition:
    min-height var(--dur-enter) cubic-bezier(0.4, 0, 0.2, 1),
    border-color var(--dur-base) var(--ease-out),
    box-shadow var(--dur-base) var(--ease-out);
}

.chat-composer.chat-composer--collapsed .chat-input-card {
  min-height: 0;
}

.chat-textarea {
  transition:
    min-height var(--dur-enter) cubic-bezier(0.4, 0, 0.2, 1),
    max-height var(--dur-enter) cubic-bezier(0.4, 0, 0.2, 1),
    padding var(--dur-enter) cubic-bezier(0.4, 0, 0.2, 1);
}

.chat-composer--collapsed .chat-textarea {
  min-height: 0;
  max-height: 2.5rem;
  padding: 0.4375rem 1rem;
  overflow-y: hidden;
}

.chat-composer--new-landing .chat-input-card:focus-within {
  border-color: var(--border-focus);
  box-shadow: var(--shadow-xl);
}

.chat-input-footer,
.chat-input-actions {
  display: flex;
  align-items: center;
}

/* 工具条按**固有宽度**换行，而不是写死某个断点：1024 档面板 711px、右侧簇与
   左侧控件合计约 785px，靠隐藏会让「更多」以外的入口消失；换行后每个控件
   仍可见、可点。右侧簇在换行后靠右（margin-left:auto），读起来是第二排而不是
   掉到最左边。 */
.chat-input-footer {
  flex-wrap: wrap;
  justify-content: space-between;
  gap: 0.75rem;
  row-gap: 0.25rem;
  padding: 0.25rem 0.625rem 0.625rem;
}

.chat-input-actions {
  flex-wrap: wrap;
  gap: 0.25rem;
  min-width: 0;
}

/* 键位说明：只在输入面板获得焦点时出现，避免常驻噪声；移动端没有物理键盘。
   绝对定位而不是 flex 子项：它一旦参与宽度分配，会把左侧控件簇挤成竖排。 */
.chat-composer-keyhint {
  position: absolute;
  left: 50%;
  bottom: var(--sp-1);
  z-index: var(--layer-aux);
  margin: 0;
  padding-inline: var(--sp-2);
  border-radius: var(--radius-pill);
  background: color-mix(in srgb, var(--bg-surface) 92%, transparent);
  color: var(--text-muted);
  font-size: var(--fs-xs);
  line-height: 1.4;
  text-align: center;
  white-space: nowrap;
  pointer-events: none;
  opacity: 0;
  transform: translateX(-50%);
  transition: opacity var(--dur-fast) var(--ease-standard);
}

.chat-input-card:focus-within .chat-composer-keyhint {
  opacity: 1;
}

@media (hover: none), (max-width: 640px) {
  .chat-composer-keyhint {
    display: none;
  }
}

/* 上一轮推理参数的真实回显：在输入面板之外单独一行，不占输入区预算。 */
.session-ref-budget {
  margin: 0;
  padding: 0 var(--sp-3) var(--sp-1);
  color: var(--text-dim);
  font-size: var(--fs-2xs);
  line-height: 1.45;
}
.chat-composer-wire-hint {
  display: flex;
  align-items: baseline;
  justify-content: flex-end;
  gap: var(--sp-2);
  margin: var(--sp-1) 0 0;
  color: var(--text-dim);
  font-size: var(--fs-2xs);
  line-height: 1.4;
  text-align: right;
}
.chat-composer-wire-hint__action {
  flex: 0 0 auto;
  padding: 0;
  border: none;
  border-radius: var(--radius-xs);
  background: none;
  color: var(--accent);
  font: inherit;
  text-decoration: underline;
  cursor: pointer;
}
.chat-composer-wire-hint__action:hover {
  color: var(--text);
}
.chat-composer-wire-hint__action:focus-visible {
  outline: 0;
  box-shadow: var(--focus-ring);
}

.chat-input-actions--left {
  /* basis 0：让右簇（发送键）留在第一行最右，而不是被左簇的固有宽度整行挤到
     第三行；左簇自己再按内部宽度换行。 */
  flex: 1 1 0;
}

.chat-input-actions--right {
  flex: 0 0 auto;
  margin-left: auto;
}

/* 推理档滑杆常驻可见；只收窄其外层包裹，把横向空间让回输入框。 */
.chat-effort-slot {
  display: inline-flex;
  flex: 0 1 auto;
  min-width: 0;
}
.chat-effort-slot :deep(.effort-picker__trigger) {
  padding-inline: 6px;
  gap: var(--sp-1);
}

.chat-settings-anchor {
  position: relative;
  display: inline-flex;
}

/* ── 模式聚合（compactModes=true）───────────────────────────────────────
   默认 `display: contents`：不生成盒子，内部的四个 anchor 与既有布局完全
   一致（直接挂载 ChatComposer 的调用方/测试不受影响）。
   紧凑模式下收成一枚触发按钮，点开才在**上方**展开原按钮组；按钮组本身
   仍在 DOM 里（display: none 时不进 Tab 序），能力不减。 */
.chat-mode-cluster {
  display: contents;
}

.chat-mode-cluster--compact {
  position: relative;
  display: inline-flex;
}

.chat-mode-cluster--compact .chat-mode-cluster__body {
  display: none;
}

.chat-mode-cluster--compact.is-open .chat-mode-cluster__body {
  position: absolute;
  bottom: calc(100% + var(--sp-2));
  left: 0;
  z-index: var(--layer-popover, 40);
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--sp-1);
  max-width: min(320px, calc(100vw - 32px));
  padding: var(--sp-1) var(--sp-2);
  border: 1px solid var(--border);
  border-radius: var(--radius-card);
  background: var(--bg-elevated);
  box-shadow: var(--shadow-md);
}

.chat-mode-cluster__trigger {
  display: inline-flex;
  align-items: center;
  gap: var(--sp-1);
  min-height: 30px;
  padding: 3px 8px;
  border: 0;
  border-radius: var(--radius-control);
  background: transparent;
  color: var(--text-muted);
  font: inherit;
  font-size: var(--fs-xs);
  cursor: pointer;
}

.chat-mode-cluster__trigger:hover,
.chat-mode-cluster__trigger:focus-visible,
.chat-mode-cluster__trigger.is-active {
  outline: 0;
  background: var(--bg-hover);
  color: var(--text);
}

.chat-mode-cluster__trigger:focus-visible {
  box-shadow: var(--focus-ring);
}

.chat-mode-cluster__label {
  white-space: nowrap;
}

.chat-mode-cluster__badge {
  min-width: 15px;
  padding: 0 var(--sp-1);
  border-radius: var(--radius-pill);
  background: color-mix(in srgb, var(--accent) 14%, transparent);
  color: var(--accent);
  font-size: var(--fs-2xs);
  font-variant-numeric: tabular-nums;
  line-height: 1.5;
  text-align: center;
}

@media (prefers-reduced-motion: reduce) {
  .chat-mode-cluster--compact.is-open .chat-mode-cluster__body {
    animation: none;
  }
}

/* 固定 704px 内容列内保持单排；完整含义由 aria-label/title 提供。 */
.chat-delivery-squad {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: var(--sp-1);
  width: 30px;
  height: 30px;
  padding: 0;
  border: 1px solid var(--border);
  border-radius: var(--radius-pill);
  background: var(--bg-elevated);
  color: var(--text-muted);
  font: inherit;
  font-size: var(--fs-2xs);
  font-weight: 650;
  white-space: nowrap;
  cursor: pointer;
  transition: color var(--dur-fast), border-color var(--dur-fast), background var(--dur-fast);
}
.chat-delivery-squad__label {
  display: none;
}
.chat-delivery-squad:hover {
  color: var(--text);
  border-color: color-mix(in srgb, var(--accent) 45%, var(--border));
}
.chat-delivery-squad.is-active {
  color: var(--text);
  border-color: color-mix(in srgb, var(--accent) 55%, transparent);
  background: color-mix(in srgb, var(--accent) 18%, transparent);
}

/* 「生成图片/视频」面板：与「+」菜单同一锚点，向上展开；内容超长时内部滚动。 */
.chat-generate-panel {
  position: absolute;
  z-index: 31;
  bottom: calc(100% + 8px);
  left: 0;
  width: min(640px, calc(100vw - 48px));
  max-height: min(70vh, 640px);
  overflow: auto;
  border-radius: var(--radius-card);
  box-shadow: var(--shadow-xl);
}

.chat-generate-panel__close {
  position: absolute;
  top: 8px;
  right: 8px;
  z-index: 1;
}

.chat-more-actions-menu {
  position: absolute;
  z-index: 20;
  bottom: calc(100% + 0.5rem);
  left: 0;
  width: max-content;
  min-width: 210px;
  padding: 0.375rem;
  border: 1px solid color-mix(in srgb, var(--border) 72%, transparent);
  border-radius: var(--radius-lg);
  background: color-mix(in srgb, var(--bg-surface) 96%, transparent);
  box-shadow: var(--shadow-lg);
  backdrop-filter: blur(16px);
}

.chat-more-actions-menu button {
  display: flex;
  align-items: center;
  width: 100%;
  min-height: 36px;
  gap: 0.625rem;
  padding: 0.5rem 0.625rem;
  border: 0;
  border-radius: var(--radius-control);
  background: transparent;
  color: var(--text-muted);
  font: inherit;
  font-size: var(--fs-sm);
  text-align: left;
  cursor: pointer;
}

.chat-more-actions-menu button:hover,
.chat-more-actions-menu button:focus-visible,
.chat-more-actions-menu button.is-active {
  outline: 0;
  background: var(--bg-hover);
  color: var(--text);
}

.chat-more-actions-menu button:disabled {
  cursor: default;
  opacity: var(--state-disabled-opacity);
}

/* 工作台入口只在 ≤820px（右边缘浮条隐藏）时出现；桌面保留原浮条。 */
.chat-more-actions-menu button.chat-more-actions-menu__workbench {
  display: none;
}

@media (max-width: 767.98px) {
  .chat-more-actions-menu button.chat-more-actions-menu__workbench {
    display: flex;
    border-bottom: 1px solid var(--border);
    border-radius: var(--radius-control) var(--radius-control) 0 0;
  }
}

.chat-more-actions-menu__copy,
.chat-more-actions-menu__copy small {
  display: block;
}

.chat-more-actions-menu__copy small {
  margin-top: 2px;
  color: var(--text-dim);
  font-size: var(--fs-xs);
}

.chat-more-actions-menu__copy .chat-more-actions-menu__keepalive-status {
  align-items: center;
  display: flex;
  gap: 0.375rem;
}

.chat-more-actions-menu__status-dot {
  width: 0.375rem;
  height: 0.375rem;
  flex: 0 0 auto;
  border-radius: 50%;
  background: var(--text-dim);
}

.chat-more-actions-menu__keepalive-status[data-state='scheduled']
  .chat-more-actions-menu__status-dot,
.chat-more-actions-menu__keepalive-status[data-state='probing']
  .chat-more-actions-menu__status-dot {
  background: var(--accent);
}

.chat-more-actions-menu__keepalive-status[data-state='stopped']
  .chat-more-actions-menu__status-dot {
  background: var(--danger);
}

.chat-input-actions--right {
  flex-shrink: 0;
}

.chat-input-wrap {
  flex: 1;
  min-width: 0;
  display: flex;
  position: relative;
}

.chat-composer-affordance {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.375rem;
  padding: 0.75rem 1rem 0;
}

.chat-composer--new-landing .chat-composer-affordance {
  padding: 1rem 1.5rem 0;
}

.chat-affordance-chip {
  display: inline-flex;
  align-items: center;
  min-height: 24px;
  padding: 2px 9px;
  border: 1px solid var(--border);
  border-radius: var(--radius-pill);
  background: var(--bg-elevated);
  color: var(--text-muted);
  font: inherit;
  font-size: var(--fs-xs);
  line-height: 1.4;
  cursor: pointer;
}

.chat-affordance-chip:hover,
.chat-affordance-chip:focus-visible {
  outline: 0;
  border-color: color-mix(in srgb, var(--accent) 32%, var(--border));
  background: var(--bg-elevated);
  color: var(--text);
}

.chat-affordance-chip:focus-visible {
  box-shadow: var(--focus-ring);
}

.chat-textarea {
  width: 100%;
  min-height: 68px;
  max-height: 160px;
  padding: 1rem 1rem 0.375rem;
  border: 0;
  border-radius: 0;
  background: transparent;
  color: var(--text);
  font-size: var(--fs-md);
  line-height: 1.5;
  resize: none;
  outline: none;
  font-family: inherit;
}

.chat-composer--new-landing .chat-textarea {
  min-height: 108px;
  padding: 1.25rem 1.5rem 0.5rem;
  font-size: var(--fs-md);
}

.chat-textarea:focus {
  border-color: transparent;
  box-shadow: none;
}

/* 聚焦环由 `.chat-input-card:focus-within` 负责（见上方卡样式）。旧的
   `.chat-input-panel:focus-within` 面板已退为无框容器，再套 box-shadow 会在
   卡外缘投出一圈多余阴影，故移除。 */

.btn--icon {
  width: 34px;
  height: 34px;
  min-width: 34px;
  min-height: 34px;
  border-radius: var(--radius-full);
  padding: 0;
}

.chat-plus-btn {
  color: var(--text-muted);
}

.btn--ghost.is-active {
  background: color-mix(in srgb, var(--ok) 12%, var(--bg-surface));
  color: var(--ok);
}

/* Voice not configured: keep the button clickable (it routes to setup) but
   dim it so it still reads as "not active"; brighten on hover to invite it. */
.chat-mic--needs-setup {
  opacity: var(--state-disabled-opacity);
}

.chat-mic--needs-setup:hover {
  opacity: 1;
}

.chat-model-routing-btn {
  position: relative;
  border-color: transparent;
  background: transparent;
  color: var(--text-muted);
}

.chat-model-routing-btn__new {
  position: absolute;
  top: -3px;
  right: -5px;
  padding: 1px 4px;
  border-radius: 999px;
  background: var(--accent);
  color: var(--bg-surface);
  font-size: var(--fs-2xs);
  font-weight: 600;
  line-height: 1.25;
  letter-spacing: 0.04em;
  text-transform: uppercase;
  pointer-events: none;
}

.chat-model-routing-btn.btn--ghost:not(:disabled):hover {
  border-color: color-mix(in srgb, var(--accent) 18%, transparent);
  background: color-mix(in srgb, var(--accent) 6%, var(--bg-surface));
  color: var(--accent);
}

.chat-model-routing-btn--off.btn--ghost:not(:disabled):hover {
  border-color: color-mix(in srgb, var(--text-dim) 14%, transparent);
  background: color-mix(in srgb, var(--text-dim) 6%, var(--bg-surface));
  color: var(--text-muted);
}

.chat-model-routing-btn.btn--ghost.is-active {
  border-color: color-mix(in srgb, var(--accent) 24%, transparent);
  background: color-mix(in srgb, var(--accent) 9%, var(--bg-surface));
  color: var(--accent);
}

.chat-model-routing-btn--off.btn--ghost.is-active {
  border-color: color-mix(in srgb, var(--text-dim) 18%, transparent);
  background: color-mix(in srgb, var(--text-dim) 8%, var(--bg-surface));
  color: var(--text-muted);
}

.chat-model-routing-btn--squilla_router.btn--ghost.is-active::after {
  content: "";
  position: absolute;
  left: 12px;
  right: 12px;
  bottom: 6px;
  height: 2px;
  border-radius: var(--radius-full);
  background: color-mix(in srgb, var(--accent) 62%, transparent);
}

.chat-model-routing-btn--llm_ensemble.btn--ghost.is-active {
  border-color: color-mix(in srgb, var(--accent) 30%, transparent);
  background: color-mix(in srgb, var(--accent) 11%, var(--bg-surface));
}

.chat-model-routing-btn--llm_ensemble.btn--ghost.is-active::before,
.chat-model-routing-btn--llm_ensemble.btn--ghost.is-active::after {
  content: "";
  position: absolute;
  bottom: 6px;
  width: 6px;
  height: 2px;
  border-radius: var(--radius-full);
  background: color-mix(in srgb, var(--accent) 62%, transparent);
}

.chat-model-routing-btn--llm_ensemble.btn--ghost.is-active::before {
  left: 10px;
}

.chat-model-routing-btn--llm_ensemble.btn--ghost.is-active::after {
  right: 10px;
}

.chat-run-mode-btn {
  --run-mode-tone: var(--text-muted);
  --run-mode-tint: transparent;
  --run-mode-border: transparent;
  --run-mode-marker: var(--text-dim);
  position: relative;
  border-color: var(--run-mode-border);
  background: var(--run-mode-tint);
  color: var(--run-mode-tone);
}

.chat-run-mode-btn::after {
  content: "";
  position: absolute;
  right: 7px;
  bottom: 7px;
  width: 6px;
  height: 6px;
  border-radius: var(--radius-full);
  background: var(--run-mode-marker);
  box-shadow: 0 0 0 2px var(--bg-surface);
}

.chat-run-mode-btn--safe {
  --run-mode-tone: var(--ok);
  --run-mode-tint: color-mix(in srgb, var(--ok) 12%, var(--bg-surface));
  --run-mode-border: color-mix(in srgb, var(--ok) 34%, transparent);
  --run-mode-marker: var(--ok);
}

.chat-run-mode-btn--full {
  --run-mode-tone: color-mix(in srgb, var(--warn) 72%, var(--text-muted));
  --run-mode-tint: color-mix(in srgb, var(--warn) 5%, var(--bg-surface));
  --run-mode-border: color-mix(in srgb, var(--warn) 18%, transparent);
  --run-mode-marker: color-mix(in srgb, var(--warn-fill) 70%, var(--text-dim));
}

.chat-run-mode-btn.btn--ghost:not(:disabled):hover,
.chat-run-mode-btn.btn--ghost.is-active {
  border-color: var(--run-mode-border);
  background: color-mix(in srgb, var(--run-mode-marker) 16%, var(--bg-surface));
  color: var(--run-mode-tone);
}

.chat-run-mode-btn.is-locked {
  opacity: 0.46;
  filter: grayscale(0.6);
  cursor: default;
}

.chat-run-mode-lock-tip {
  position: absolute;
  bottom: calc(100% + 10px);
  left: 50%;
  z-index: 220;
  width: max-content;
  max-width: min(240px, calc(100vw - 24px));
  padding: 7px 10px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-elevated);
  color: var(--text);
  box-shadow: var(--shadow-md);
  font-size: var(--fs-xs);
  font-weight: 500;
  line-height: 1.35;
  white-space: nowrap;
  opacity: 0;
  visibility: hidden;
  pointer-events: none;
  transform: translate(-50%, 3px) scale(0.98);
  transform-origin: bottom center;
  transition:
    opacity var(--dur-fast) var(--ease-out),
    transform var(--dur-fast) var(--ease-out),
    visibility 0s linear var(--dur-fast);
}

.chat-run-mode-lock-tip::after {
  content: "";
  position: absolute;
  top: 100%;
  left: 50%;
  width: 7px;
  height: 7px;
  border-right: 1px solid var(--border);
  border-bottom: 1px solid var(--border);
  background: var(--bg-elevated);
  transform: translate(-50%, -4px) rotate(45deg);
}

.chat-run-mode-anchor:hover > .chat-run-mode-lock-tip {
  opacity: 1;
  visibility: visible;
  transform: translate(-50%, 0) scale(1);
  transition-delay: var(--dur-base), var(--dur-base), 0s;
}

.chat-send-btn.btn--primary {
  background: var(--bg-hover);
  color: var(--text-dim);
  border-color: var(--bg-hover);
}

.chat-send-btn.btn--primary:hover {
  background: var(--bg-hover);
  border-color: var(--bg-hover);
}

.chat-send-btn.btn--primary.is-ready {
  background: var(--accent);
  border-color: var(--accent);
  color: var(--accent-foreground);
}

.chat-send-btn.btn--primary.is-ready:hover {
  background: var(--accent-hover);
  border-color: var(--accent-hover);
}

@keyframes spin {
  to { transform: rotate(360deg); }
}

/* Streaming-only controls (Stop, Queue/Steer) ease in/out at turn boundaries
   instead of popping into the action cluster. */
.composer-ctl-enter-active,
.composer-ctl-leave-active {
  transition: opacity var(--dur-fast) var(--ease-out),
              transform var(--dur-fast) var(--ease-out);
}
.composer-ctl-enter-from,
.composer-ctl-leave-to {
  opacity: 0;
  transform: scale(0.9);
}

@media (prefers-reduced-motion: reduce) {
  .chat-composer.chat-composer,
  .chat-composer .chat-collapse-region,
  .chat-composer .chat-input-panel,
  .chat-composer .chat-input-card,
  .chat-composer .chat-textarea {
    /* base.css 的全局 reduced-motion kill-switch 含两个 :has(#app) ID，
       普通组件选择器无法覆盖其 0.01ms；这里必须保留 !important。 */
    transition: none !important;
  }

  .chat-run-mode-lock-tip {
    transition: none;
  }

  .composer-ctl-enter-active,
  .composer-ctl-leave-active {
    transition: none;
  }
}

@media (max-width: 767.98px) {
  .chat-composer {
    padding: 0.5rem 0.75rem;
  }

  /* 工具条换行后，右侧簇（含发送键）仍贴右，而不是落到下一行的最左端。 */
  .chat-input-actions--right {
    margin-left: auto;
  }

  .chat-composer--floating {
    padding: 0.5rem 0.75rem calc(0.875rem + env(safe-area-inset-bottom, 0px));
  }

  .chat-composer--floating.chat-composer--collapsed {
    padding-bottom: calc(0.5rem + env(safe-area-inset-bottom, 0px));
  }
}

.chat-mobile-more-btn,
.chat-mobile-quick {
  display: none;
}

/* 手机（<480px）：面板默认只留输入框 + 发送键（右下），其余控件收进「更多」。
   平板及以上完全沿用原布局，不受这条断点影响。 */
@media (max-width: 767.98px) {
  .chat-composer {
    padding: 0.5rem 0.625rem calc(0.5rem + env(safe-area-inset-bottom, 0px));
  }

  /* 手机：卡片的强制最小高度让位给文本域自身高度，避免小屏上一条输入框
     被撑成大半屏。结构改造后 min-height 落在 `.chat-input-card`（面板已退为
     无框容器），故这里从 panel 改指 card。 */
  .chat-input-card,
  .chat-composer--new-landing .chat-input-card {
    min-height: 0;
  }

  /* 空输入教学 chip 与 + 菜单重复，手机上让位给输入框；入口仍在「更多」抽屉。 */
  .chat-composer-affordance {
    display: none;
  }

  .chat-textarea,
  .chat-composer--new-landing .chat-textarea {
    min-height: 56px;
    max-height: 132px;
  }

  .chat-input-footer {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    align-items: end;
    gap: var(--sp-2);
    padding: 0.25rem 0.5rem 0.5rem;
  }

  .chat-input-actions--left {
    display: none;
    grid-column: 1 / -1;
    grid-row: 1;
    flex-wrap: wrap;
    gap: var(--sp-2);
  }

  .chat-composer--mobile-more .chat-input-actions--left {
    display: flex;
  }

  .chat-input-footer :deep(.ctx-meter) {
    display: none;
  }

  /* 发送键固定在右下：右簇永远落在最后一行、最右列。 */
  .chat-input-actions--right {
    grid-column: 2;
    grid-row: 2;
    justify-self: end;
    align-self: end;
    gap: var(--sp-2);
  }

  .chat-mobile-more-btn,
  .chat-mobile-quick {
    display: inline-flex;
  }

  .chat-mobile-more-btn.is-active {
    background: color-mix(in srgb, var(--accent) 10%, transparent);
    color: var(--accent);
  }

  .chat-mobile-quick__at {
    font-family: var(--font-mono);
    font-size: var(--fs-md);
    line-height: 1;
  }
}

@media (hover: none) {
  .chat-run-mode-lock-tip {
    display: none;
  }
}

/* ── 常驻轻量输入区：附件 / @ / 模型 / 发送 + ⌘ 能力托盘 ───────────────── */
/* 复用手机快捷按钮作为桌面常驻的附件与 @，避免新增一套重复入口。 */
.chat-composer-inline-action.chat-mobile-quick {
  display: inline-flex;
}

.chat-composer-tray-toggle__glyph {
  font-family: var(--font-mono);
  font-size: var(--fs-sm);
  line-height: 1;
}

.chat-composer-tray-toggle.is-active {
  background: color-mix(in srgb, var(--accent) 12%, transparent);
  color: var(--accent);
}

/* 能力托盘：覆盖式浮层，从输入区上沿浮起；transform + opacity 过渡。 */
.chat-composer-tray {
  position: absolute;
  left: 0;
  right: 0;
  bottom: calc(100% + 8px);
  z-index: var(--layer-popover, 40);
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--sp-2);
  padding: var(--sp-3) var(--sp-3);
  border: 1px solid var(--border);
  border-radius: var(--radius-modal);
  background: color-mix(in srgb, var(--bg-elevated) 88%, transparent);
  backdrop-filter: blur(24px) saturate(1.4);
  -webkit-backdrop-filter: blur(24px) saturate(1.4);
  box-shadow: var(--shadow-lg);
  opacity: 0;
  visibility: hidden;
  pointer-events: none;
  transform: translateY(8px) scale(.98);
  transform-origin: bottom left;
  transition:
    opacity var(--dur-enter) var(--ease-out),
    transform var(--dur-enter) var(--ease-out),
    visibility 0s linear var(--dur-enter);
}

.chat-composer-tray.is-open {
  opacity: 1;
  visibility: visible;
  pointer-events: auto;
  transform: none;
  transition-delay: 0s;
}

.chat-composer-tray .chat-effort-slot {
  margin-left: auto;
}

@media (prefers-reduced-motion: reduce) {
  .chat-composer-tray {
    transition: none;
  }
}

/* 桌面/平板：输入卡是**三段式卡片**——顶部 quiet meta 行 / 中部文本域 /
   底部工具行，圆角走 20px 档。

   此前这里给 `.chat-input-panel` 套了 `--composer-radius: 999px` 的单行胶囊，
   并把 footer 打散成 `display: contents`、用 order 把 wrap/actions 拼成一行。
   三段式改造后，文本域与工具行都嵌进了卡内的 `.chat-input-card`，
   `.chat-input-panel > *:not(.chat-input-wrap)…` 已匹配不到它们——于是 999px
   圆角被硬套在多行面板上，边框渲染成巨型透镜/椭圆：「缓存指标」「37.3k/128k」
   被椭圆边裁切、占位符压在椭圆下沿外、图标簇悬浮在框内空白处。这是布局级 bug。

   现在把圆角与布局重新指向卡内正确的层级：卡片保持列布局（三段各占一行），
   只有折叠态（retract）才收成单行胶囊。 */
@media (min-width: 768px) {
  .chat-input-card {
    --composer-radius: 20px;
  }

  /* 底部工具行：左簇 + 右簇同一行（base 已是 flex），桌面只收紧内边距。 */
  .chat-input-footer {
    padding: var(--sp-1) var(--sp-3) var(--sp-3);
  }

  /* 落地页 composer 是「一张正常卡片」，不是 168px 的大空盒。 */
  .chat-composer--new-landing .chat-input-card {
    min-height: 96px;
  }
  .chat-composer--new-landing .chat-textarea {
    min-height: 56px;
    padding: var(--sp-3);
  }

  /* 折叠态保留胶囊感：卡内只留文本域一行，圆角回到 999px，
     隐藏卡内 meta 行，避免两行内容又被 999px 挤成透镜。 */
  .chat-composer--collapsed .chat-input-card {
    --composer-radius: 999px;
  }

  .chat-composer--collapsed .chat-context-status-row {
    display: none;
  }
}
</style>
