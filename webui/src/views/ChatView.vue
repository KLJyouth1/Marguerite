<template>
  <div
    ref="chatRootRef"
    class="chat chat-surface-v2"
    data-chat-surface="v2"
    :style="chatRootStyle"
    :data-right-panel-placement="rightPanelPlacement"
    :class="{
      'chat--new-landing': isNewChatLanding,
      'chat--meta-setup': Boolean(setupState),
      'chat--drag-over': threadDragOver,
      'chat--plan-questionnaire-open': Boolean(dockedPlanQuestionnaire),
      'chat--composer-floating': composerFxEnabled && !isNewChatLanding,
      'chat--composer-collapsed': composerCollapsedForUi,
      'chat--error-card-reading': errorCardReading,
      'chat--error-card-minimal': errorCardReadingMinimal,
      'chat--panel-resizing': rightPanelResizing,
    }"
    @dragenter="onChatDragEnter"
    @dragover="onChatDragOver"
    @dragleave="onChatDragLeave"
    @drop="onChatDrop"
  >
    <div v-if="threadDragOver" class="chat-drop-overlay" role="status" aria-live="polite" aria-atomic="true">
      <div class="chat-drop-overlay__frame" aria-hidden="true"></div>
      <div class="chat-drop-overlay__beacon">
        <span class="chat-drop-overlay__glyph" aria-hidden="true">
          <Icon name="fileText" :size="30" />
          <Icon class="chat-drop-overlay__plus" name="plus" :size="12" />
        </span>
        <span class="chat-drop-overlay__copy">
          <span class="chat-drop-overlay__title">{{ t('chat.dropOverlayTitle') }}</span>
          <span class="chat-drop-overlay__hint">{{ t('chat.dropOverlayHint') }}</span>
        </span>
      </div>
    </div>

    <!-- Chat owns the actions; App owns their stable, in-flow shell position. -->
    <Teleport to="#app-route-header">
      <!-- 上下文压力：网关 usage.status 的 contextStatus 越过阈值才出现（见组件注释） -->
      <ChatContextPressureChip
        v-if="!isNewChatLanding && contextWarning"
        :warning="contextWarning"
        @compact="requestManualCompact"
      />
      <ChatHeaderActions
        v-if="!isNewChatLanding"
        ref="chatHeaderActionsRef"
        :title="currentChatTitle"
        :session-key="sessionKey"
        :copy-state="sessionCopyState"
        :copy-icon="sessionCopyIcon"
        :copy-live-text="sessionCopyLiveText"
        :deliverable-count="headerDeliverableCount"
        :file-changes-visible="fileChangesVisible"
        :share-mode="shareMode"
        :shareable-message-count="shareableMessageCount"
        :compact-busy="compactInFlight"
        @open-deliverables="openDeliverables"
        @open-file-changes="fileChangesOpen = true"
        @start-share="startShareMode"
        @copy-session-key="onSessionCopyClick"
        @compact-context="requestManualCompact"
      />
    </Teleport>

    <!-- Thread -->
    <div class="chat-body">
      <ParticleField />
      <!-- 指挥台：相位只由既有网关信号推导（不新增 RPC），动作只来自本视图
           真实存在的能力；没有可做的事时组件自身整块不渲染。 -->
      <CommandDeck
        :phase="workPhase"
        :actions="commandDeckActions"
        @activate="onCommandDeckActivate"
      />
      <!-- 工作证据条：把本视图已有的计数（步数 / 失败 / 在跑工具组 / 上下文压力 /
           压缩中）如实摊开；零信号时组件自身不渲染，不新增 RPC。 -->
      <WorkEvidenceStrip
        :step-count="liveActivityStepCount"
        :failure-count="liveActivityFailureCount"
        :active-tool-count="activeTaskGroups.size"
        :phase="workPhase.kind"
        :context-alert="contextWarning ? String(contextWarning.pct) : ''"
        :compacting="compactInFlight"
      />
      <!-- A1-4：本轮自适应预算（已用 / 剩余）。有进展会自动扩容，
           接近软上限时只做警示，不在此处终止。 -->
      <div
        v-if="liveTurnBudget"
        class="chat-turn-budget"
        :class="{ 'chat-turn-budget--warn': liveTurnBudgetNearLimit }"
        data-testid="chat-turn-budget"
      >
        {{ t('chat.budget.usage', {
          steps: liveTurnBudget.steps_used,
          stepLimit: liveTurnBudget.steps_limit,
          remainingSteps: liveTurnBudget.remaining_steps,
          tokens: liveTurnBudget.tokens_used,
          tokenLimit: liveTurnBudget.tokens_limit,
          expansions: liveTurnBudget.expansions,
          maxExpansions: liveTurnBudget.max_expansions,
        }) }}
      </div>
      <!-- Share-mode banner stays pinned above the scrolling thread. -->
      <div
        v-if="shareMode"
        ref="shareBannerRef"
        class="chat-share-banner"
        tabindex="-1"
        role="group"
        :aria-label="t('chat.shareSelectedMessages')"
        data-testid="share-banner"
      >
        <span class="chat-share-banner__hint">{{ t('chat.shareBannerHint') }}</span>
        <span class="chat-share-banner__count" role="status" aria-live="polite">{{ t('chat.shareSelectedCount', { count: selectedShareCount }) }}</span>
        <!-- 多选不只是「导出图片」：同一批选中消息可以直接复制、导出 Markdown、
             以最后一条助手回复为锚重跑。三个入口都走既有真实动作。 -->
        <button
          type="button"
          class="chat-share-btn"
          :disabled="selectedShareCount === 0"
          :title="t('chat.shareCopySelected')"
          @click="void copySelectedMessages()"
        >
          <Icon name="copy" :size="14" />
          <span>{{ t('chat.shareCopySelected') }}</span>
        </button>
        <button
          type="button"
          class="chat-share-btn"
          :disabled="selectedShareCount === 0"
          :title="t('chat.shareExportSelected')"
          @click="exportSelectedMessages"
        >
          <Icon name="fileText" :size="14" />
          <span>{{ t('chat.shareExportSelected') }}</span>
        </button>
        <button
          type="button"
          class="chat-share-btn"
          :disabled="selectedShareCount === 0 || isStreaming"
          :title="t('chat.shareRerunSelected')"
          @click="rerunSelectedTurn"
        >
          <Icon name="refresh" :size="14" />
          <span>{{ t('chat.shareRerunSelected') }}</span>
        </button>
        <button
          type="button"
          class="chat-share-btn chat-share-btn--save"
          :disabled="selectedShareCount === 0 || shareSaving"
          :title="selectedShareCount === 0 ? t('chat.shareSelectAtLeastOne') : t('chat.shareSavePngHint')"
          @click="saveShareImage"
        >
          <Icon name="download" :size="14" />
          <span>{{ shareSaving ? t('chat.saving') : t('chat.savePng') }}</span>
        </button>
        <button type="button" class="chat-share-btn" :title="t('chat.shareCancelHint')" @click="endShareMode">
          {{ t('common.cancel') }}
        </button>
      </div>
      <div class="chat-thread-shell">
        <ModeHintBar />
        <ChatForkTransitionOverlay
          v-if="forkTransition"
          :fork="forkTransition"
          @retry="retryForkTransition"
          @return-to-forkParent="returnToForkParent"
        />
        <div
          ref="threadRef"
          class="chat-thread"
          role="region"
          tabindex="0"
          :aria-label="t('chat.conversation')"
          :aria-busy="isStreaming || forkInFlight"
          @scroll="onThreadScroll"
          @wheel.passive="onThreadWheel"
          @touchmove.passive="markThreadScrollIntent('either')"
          @pointerdown="markThreadScrollIntent('either')"
          @pointermove="onThreadPointerMove"
          @keydown="onThreadScrollKeydown"
        >
        <template v-if="isNewChatLanding">
          <LandingHero
            :project-name="activeWorkspace?.name || ''"
            :project-path="activeWorkspace?.path || ''"
            :branch="workspaceGit?.branch ?? null"
            :detached="workspaceGit?.detached === true"
          >
            <template #model>
              <!-- 只读回显：对话页唯一的模型可写入口在输入框右侧。 -->
              <ChatModelPicker
                variant="compact"
                panel-placement="below"
                readonly
                @request-edit="openComposerModelPicker"
              />
            </template>
          </LandingHero>
          <div class="chat-landing-brand" :aria-label="t('chat.newChatBrand')">
            <EmptyStateChips
              :key="landingAgentId"
              :agent-id="landingAgentId"
              :agent-name="landingAgentName"
              :suppressed="landingSuggestionsHidden"
              :disabled="landingSuggestionsDisabled"
              :show-intro="false"
              @pick="applyLandingSuggestion"
            />
          </div>
          <!-- A2 承接提示：工作区有交接单时，新会话落地页给出一键承接入口。
               人保决策权——"引用"只是把承接指令填入输入框，发送与否由人决定。 -->
          <HandoffNoticeCard
            :base-path="activeWorkspace?.path || ''"
            @use="applyHandoffNotice"
            @open="openHandoffInEditor"
          />
        </template>
        <ChatSessionRecoveryStatus
          v-if="!forkTransition && visibleHistoryRecoveryState"
          :key="`${sessionKey}:history`"
          :state="visibleHistoryRecoveryState"
          @retry="retryHistory"
        />
        <ChatSessionRecoveryStatus
          v-if="!forkTransition && liveRecoveryState"
          :key="`${sessionKey}:live`"
          :state="liveRecoveryState"
          @retry="retryLive"
        />
        <ChatTurnRecoveryBanner
          v-if="providerNetworkState"
          :state="providerNetworkState"
          @cancel="onStop"
        />
        <ChatTurnRecoveryBanner
          v-else-if="interruptedTurn"
          state="interrupted"
          :round="interruptedTurn.round"
          :reason="interruptedTurn.reason"
          :busy="turnResumeBusy"
          @resume="resumeInterruptedCheckpoint"
        />
        <div
          v-if="!forkTransition && showConfirmedEmptySession"
          class="chat-empty"
        >
          <!-- 空白会话不该只有一行「暂无消息。」：它和落地页是同一个用户状态
               （「我还什么都没发」），只是入口路径不同（直接 /chat vs /chat/new）。
               复用落地页的推荐 chips 与最近项目入口，否则新用户第一眼看到的是
               一大片空白 + 一句占位文案，这正是「半成品」观感的来源。 -->
          <p class="chat-empty__lead">{{ t('chat.noMessagesYet') }}</p>
          <EmptyStateChips
            :key="`empty-${landingAgentId}`"
            :agent-id="landingAgentId"
            :agent-name="landingAgentName"
            :disabled="landingSuggestionsDisabled"
            @pick="applyLandingSuggestion"
          />
        </div>
        <HistoryLoadSentinel
          v-if="!isNewChatLanding && !forkTransition"
          :scroll-container="threadRef"
          :has-more="historyState.hasMore"
          :loading="historyState.loadingEarlier"
          :blocked="historyState.loading"
          :error="historyState.loadEarlierError"
          :canonical-available="historyState.canonicalAvailable"
          :canonical-complete="historyState.canonicalComplete"
          :cursor="historyState.oldestCursor"
          :session-key="sessionKey"
          @load-earlier="loadEarlierHistory"
          @retry="retryHistory"
        />

        <div
          class="chat-message-surface"
          :class="{ 'chat-message-surface--preview': forkTransition }"
          :inert="forkTransition ? true : undefined"
          :aria-hidden="forkTransition ? 'true' : undefined"
          :data-preview-session="forkTransition?.parentKey"
        >
        <ChatMessageList
          ref="messageListRef"
          :messages="forkTransition?.previewMessages || renderedMessages"
          :scroll-container="threadRef"
          :virtual-overscan="6"
          :highlighted-message-id="highlightedMessageId"
          :session-key="forkTransition?.parentKey || sessionKey"
          :auth-token="readAuthToken()"
          :artifact-navigation-items="sessionArtifacts"
          :workbench-enabled="workbenchEnabled"
          :share-mode="shareMode"
          :selected-message-ids="selectedShareMessageIds"
          :strip-time-prefix="stripTimePrefix"
          :render-markdown="renderMarkdown"
          :fmt-tok="fmtTok"
          :tool-call-groups="toolCallGroups"
          :is-tool-group-open="isToolGroupOpen"
          :is-tool-item-open="isToolItemOpen"
          :tool-group-status-text="toolGroupStatusText"
          :tool-status-text="toolStatusText"
          :tool-secondary-text="toolSecondaryText"
          :copy-message="copyMessage"
          :download-attachment="downloadAttachment"
          :fork-busy="forkInFlight"
          :plan-action-pending="planCardPendingAction"
          :plan-actions-disabled="planActionsDisabled"
          :last-assistant-index="lastAssistantIndex"
          :is-streaming="isStreaming"
          :can-replan="failedTurnReplanTarget !== null"
          @fork-conversation="forkConversation"
          @edit-message="editMessage"
          @regenerate-message="regenerateMessage"
          @toggle-share-message="toggleShareMessage"
          @download-artifact="downloadArtifact"
          @open-artifact="openArtifact"
          @toggle-tool-group="toggleToolGroup"
          @toggle-tool-item="toggleToolItem"
          @show-tool-result="showToolResultModal"
          @resolve-interrupt="resolveInterrupt"
          @extend-interrupt="extendInterrupt"
          @clarify-submit="submitClarify"
          @clarify-dismiss="dismissClarify"
          @resume-sandbox="resumeSandbox"
          @open-auth-settings="openAuthSettings"
          @retry-auth-failure="retryAuthFailure"
          @resend-message="resendLastMessage"
          @replan-failed-turn="replanFromFailedTurn"
          @view-turn-logs="openTurnLogs"
          @plan-implement-current="implementCurrentPlan"
          @plan-implement-new="implementPlanInNewTask"
          @plan-replan="beginPlanRevision"
          @plan-reuse-last="reuseLastPlan"
          @focus-subagent="openSubagentInSidebar"
          @show-full-message="showFullMessage"
          @quote-message="quoteMessage"
          @turn-change-stats="turnChangeStats = $event"
          @turn-changes-reverted="focusComposer"
        >
          <template #router-strip="{ message: msg }">
            <RouterFxStrip v-if="shouldRenderRouterStrip(msg)" :message="msg" />
          </template>
        </ChatMessageList>

        <!-- 对话式剪辑：剪辑会话就长在聊天里，不新开页面/路由。
             计划、时间线、版本、渲染耗时与 SHA 全部来自 `media.edit.state`；
             点某一段只会把「引用这段」写回输入框，改法仍由用户在对话里说。 -->
        <MediaEditPanel
          v-if="!isNewChatLanding && !shareMode && !forkTransition"
          :session-key="sessionKey"
          :project-path="activeWorkspace?.path || ''"
          :refresh-token="lastTurnChangeSince ?? ''"
          :artifacts="sessionArtifacts"
          @open-artifact="openArtifact"
          @reference="handleMediaEditReference"
        />

        <!-- 会话执行时间轴：工具 / 编排 / 审批 / 失败按真实时间排开；
             框选范围后的「只看该段 / 回退该段」由后端按时间窗裁剪执行集合。 -->
        <SessionTimelinePanel
          v-if="!isNewChatLanding && !shareMode && !forkTransition"
          :session-key="sessionKey"
          :refresh-token="lastTurnChangeSince ?? ''"
        />

        <!-- 编排执行时间线：蜂群 / 团队 / 子智能体的成员与工具过程实时可见。
             【2026-10-23 位置修复】原先渲染在输入框上方（PendingQueue 之后），
             用户口径是「卡片一直贴在输入框上，执行完也不进对话」。现在放进消息
             流末尾（`chat-message-surface` 内），随对话一起滚动 —— 执行过程属于
             这一轮对话的一部分，不是输入区的附属控件。 -->
        <div v-if="orchestrationRuns.length" class="chat-orch-runs">
          <OrchestrationRunCard
            v-for="run in orchestrationRunsChronological"
            :key="run.runId"
            :run="run"
            :now="orchestrationNow"
          />
        </div>

        <!-- 产线回执：一条产线跑完后**唯一**可对账的那一份记录，与上面的编排泳道
             同居消息流末尾（同一条理由：执行属于这一轮对话，不是输入区的附属控件）。
             它刻意不复用 OrchestrationRunCard —— 编排卡讲的是"成员在干什么"，
             回执讲的是"预测 vs 实测、哪一段没跑、这次能不能复盘"。两者的数字
             口径不同（一个数成员，一个乘阶段），合成一张卡必然有一边说谎。 -->
        <LineRunPanel v-if="lineRunVisible" :line="line" />
        </div>

        <!-- Manual or turn-boundary compaction has no assistant turn to own
             it. Keep one quiet transcript maintenance row instead of a
             floating success card or a second task-like animation. -->
        <div
          v-if="compactStatus.visible && !compactStatus.compactionId"
          class="chat-compaction-event"
          :class="{
            'chat-compaction-event--running': compactStatus.isBusy,
            'chat-compaction-event--failed': compactStatus.tone === 'err',
          }"
          data-testid="compaction-event"
          :data-compaction-id="compactStatus.compactionId"
          :data-status="compactStatus.status"
          :data-source="compactStatus.source"
          :data-durability="compactStatus.durability"
          data-placement="turn-boundary"
          :role="compactStatus.tone === 'err' ? 'alert' : 'status'"
          :aria-live="compactStatus.tone === 'err' ? 'assertive' : 'polite'"
          aria-atomic="true"
        >
          <span class="chat-compaction-event__marker" aria-hidden="true" />
          <span class="chat-compaction-event__title">{{ compactStatus.message }}</span>
          <span v-if="compactStatus.detail" class="chat-compaction-event__detail">
            {{ compactStatus.detail }}
          </span>
          <!-- 压缩后的撤销：context.rollback 此前只有后端与测试。 -->
          <button
            v-if="!compactStatus.isBusy && compactStatus.tone !== 'err' && sessionKey"
            type="button"
            class="chat-compaction-event__undo"
            @click="requestContextRollback"
          >context.rollback</button>
        </div>

        <PlanCard
          v-if="currentPlan && !currentPlanInHistory"
          :plan="currentPlan"
          :disabled="planActionsDisabled"
          :pending-action="planCardPendingAction"
          :editing="planCardEditing"
          @implement-current="implementCurrentPlan"
          @implement-new="implementPlanInNewTask"
          @replan="beginPlanRevision"
          @reuse-last="reuseLastPlan"
          @step-add="onPlanStepAdd"
          @step-remove="onPlanStepRemove"
          @step-update="onPlanStepUpdate"
        />

        <!-- Pre-reveal router phase: shown only before the live activity owns
             the turn. Once activity is visible, execution status becomes
             the single primary progress surface. -->
        <RouterFxStrip
          v-if="routerStripReserve"
          class="router-fx-reserve"
          :message="routerStripReserve"
          aria-hidden="true"
        />

        <!-- MetaSkill run cards: preflight checkpoint + progress ribbon,
             grouped per run_id above the live activity area. -->
        <template v-for="runId in metaRuns.ribbonOrder.value" :key="`meta-${runId}`">
          <MetaPreflightCard
            v-if="metaRuns.preflights.value.has(runId)"
            :state="metaRuns.preflights.value.get(runId)!.state"
            :phase="metaRuns.preflights.value.get(runId)!.phase"
            :error-text="metaRuns.preflights.value.get(runId)!.errorText"
            @action="metaRuns.onPreflightAction"
          />
          <MetaRibbon
            v-if="metaRuns.ribbons.value.has(runId)"
            :run="metaRuns.ribbons.value.get(runId)!"
            @action="metaRuns.onRibbonAction"
            @chip-select="metaRuns.onChipSelect"
          />
        </template>

        <!-- Streaming AI message: activity stays open while the turn is live.
             Gateway-marked intermediate text remains in the transcript, while
             gateway-marked answer text streams below the activity boundary. -->
        <!-- No blanket aria-live here: the phase label inside ActivityDisclosure
             is the single live announcement point, so streaming DOM churn (tool
             rows, answer tokens) is not read out mutation-by-mutation. -->
        <div v-if="isStreaming && streamBubble && answerRevealOpen" class="msg-ai" data-history-role="assistant">
          <div class="msg-ai-main">
            <div class="msg-role-head" aria-hidden="false">
              <span class="msg-role-avatar" aria-hidden="true">
                <Icon name="sparkles" :size="13" />
              </span>
              <span class="msg-role-name">{{ t('chat.roles.assistant') }}</span>
            </div>
            <ActivityDisclosure
              default-open
              :lifecycle="liveAnswerPart ? 'answering' : 'working'"
              :step-count="executionDockRun?.status === 'running' ? 0 : liveActivityStepCount"
              :failure-count="liveActivityFailureCount"
              :phase-label="liveActivityPhaseLabel"
              :elapsed-label="streamPhaseElapsed"
              :stale="streamActivityStale"
            >
              <HeartbeatWaitIndicator
                :visible="waitIndicatorVisible"
                :phase-label="streamPhaseLabel"
                :seconds="streamTurnElapsedSeconds"
                :suspended="stallSuspendReason !== null"
                :suspend-label="waitSuspendLabel"
                :hint="waitingSerialHintText"
              />
              <!-- Reasoning remains available as a flat, secondary disclosure,
                   rendered by the same part component settled turns use so the
                   chevron affordance and wording stay consistent; `live`
                   selects the streaming "Thinking · Ns" label. -->
              <ReasoningPart v-if="liveReasoningPart" :part="liveReasoningPart" live />

              <AssistantActivityTimeline
                v-if="
                  liveActivityTimelineItems.length
                  || liveActivityProjection.statusSteps.length
                "
                variant="checklist"
                :projection="liveActivityProjection"
                :timeline-items="liveActivityTimelineItems"
                :state-scope="liveToolStateScope"
                :is-tool-group-open="isToolGroupOpen"
                :is-tool-item-open="isToolItemOpen"
                :tool-group-status-text="toolGroupStatusText"
                :tool-status-text="toolStatusText"
                :tool-secondary-text="toolSecondaryText"
                :tool-elapsed-text="liveToolElapsed"
                @toggle-group="toggleToolGroup"
                @toggle-item="toggleToolItem"
                @show-result="showToolResultModal"
              >
                <template #interrupt="{ part }">
                  <InterruptPart
                    v-if="part.resolution"
                    :part="part"
                    timeline
                    @resolve="resolveInterrupt"
                    @extend="extendInterrupt"
                    @clarify-submit="(fields, request) => submitClarify(fields, request)"
                    @clarify-dismiss="dismissClarify"
                  />
                </template>
              </AssistantActivityTimeline>
            </ActivityDisclosure>

            <!-- The gateway marks text as intermediate or answer. Only the
                 semantic answer span streams below the activity boundary; no
                 timeout or draft heuristic is involved. -->
            <div v-if="liveAnswerPart" class="live-answer">
              <TextPart
                :part="liveAnswerPart"
                :sources="[]"
                live
              />
            </div>
            <span
              v-if="liveAnswerPart && !streamActivityStale"
              class="stream-caret"
              aria-hidden="true"
            />

            <ChatArtifactList
              :artifacts="liveArtifacts"
              :navigation-artifacts="sessionArtifacts"
              :session-key="sessionKey"
              :auth-token="readAuthToken()"
              :prefer-workbench="workbenchEnabled"
              @download="downloadArtifact"
              @open="openArtifact"
            />

          </div>
        </div>

        <!-- Pending controls stay outside the collapsible activity timeline at
             the live edge. A resolution removes this card and leaves its compact
             outcome in chronological history. -->
        <InterruptPart
          v-for="part in livePendingInterruptParts"
          :key="part.key"
          :part="part"
          @resolve="resolveInterrupt"
          @extend="extendInterrupt"
          @clarify-submit="(fields, request) => submitClarify(fields, request)"
          @clarify-dismiss="dismissClarify"
        />

        <!-- Soft long-running banner: content events crossed the high watchdog
             threshold while no backend-deadline-owned phase (tool, approval,
             ensemble) explains it. "Keep waiting" suppresses this silence
             episode; "Interrupt" uses the composer stop path. -->
        <ChatStallNotice
          v-if="stallActive"
          :seconds="stallSeconds"
          @wait="stallWatchdog.dismiss()"
          @interrupt="onStop"
        />

        <!-- Thinking indicator -->
        <div v-if="thinkingVisible && answerRevealOpen" class="msg-ai thinking" role="status" aria-live="polite">
          <div class="msg-ai-main">
            <div class="thinking-status">
              <span class="stream-activity-dot" aria-hidden="true" />
              <span class="thinking-elapsed activity-shimmer" aria-live="off">{{ thinkingText }}</span>
            </div>
          </div>
        </div>

        <!-- Legacy standalone approval / clarify block. The interrupt parts now
             carry these through the fold (InterruptPart over the same cards), so
             this side-list only renders on the foldLiveTurn=0 rollback branch —
             the one-flag kill switch — to avoid a double-render. Kept for one
             release as the rollback lever, mirroring the foldLiveTurn discipline. -->
        <template v-if="foldLiveTurnMode === false">
          <!-- In-thread approval cards: blocked runs ask for a decision here -->
          <ApprovalCard
            v-for="entry in approvalEntries"
            :key="entry.approval.id"
            :approval="entry.approval"
            :resolution="entry.resolution"
            :busy="approvalBusyIds.has(entry.approval.id)"
            :error="entry.error"
            @allow-once="resolveApproval(entry, 'allow-once')"
            @allow-always="resolveApproval(entry, 'allow-always')"
            @deny="resolveApproval(entry, 'deny')"
            @extend="extendInterrupt(entry.approval.id)"
          />

          <!-- In-thread clarify card: pending agent questions render as a form -->
          <ClarifyCard
            v-if="pendingClarify"
            :request="pendingClarify"
            :submitted="clarifySubmitted"
            :busy="clarifyBusy"
            :error="clarifyError"
            @submit="submitClarify"
            @dismiss="dismissClarify"
          />
        </template>
        </div>
        <TurnSuggestions
          v-if="showTurnSuggestions"
          :can-revert="turnChangeStats.canRevert"
          @view="fileChangesOpen = true"
          @run-tests="prefillComposerFromTurnSuggestion(t('chat.turnSuggestions.runPrompt'))"
          @revert="requestTurnRevert"
        />
        <ConversationMinimap
          v-if="!isNewChatLanding && !shareMode && !forkTransition"
          :messages="renderedMessages"
          :scroll-container="threadRef"
          :strip-time-prefix="stripTimePrefix"
          :session-key="sessionKey"
          :history-has-more="historyState.hasMore"
          @navigate="onHistoryNavigate"
          @navigate-end="onHistoryNavigateEnd"
        />
      </div>
    </div>

    <MetaSkillSetupCard
      v-if="setupState"
      :state="setupState"
      :provider-navigation-pending="metaSetupProviderNavigationPending"
      @confirm="confirmSetup"
      @retry="retrySetup"
      @cancel="cancelSetup"
      @configure="openMetaSetupProviderSettings"
    />
    <!-- Composer dock: positioning context so the slash menu anchors directly
         above the composer in any layout. The new-chat landing centers the
         composer instead of pinning it to the bottom, so the menu must not
         anchor to the chat container's bottom edge. -->
    <div class="chat-composer-dock">
    <!-- Durable execution progress belongs to the work surface, not to the
         transcript. Keeping it immediately above the composer also lets a
         future goal driver reuse this dock across multiple turns. -->
    <!-- Durable execution progress belongs to the work surface, not to the
         transcript. Keeping it immediately above the composer also lets a
         future goal driver reuse this dock across multiple turns. -->
    <Transition name="plan-run-dock">
      <div v-if="executionDockRun" class="plan-run-dock">
        <PlanRunRibbon
          :run="executionDockRun"
          :cancel-busy="planActionPending === 'cancel-run'"
          :resume-busy="planActionPending === 'resume-run'"
          :rollback-busy="planActionPending === 'rollback-run'"
          :disabled="planModeBusy || planActionPending !== null"
          :step-kind="chatPlans.activeStepKind.value"
          :timing="chatPlans.runTiming.value"
          @cancel="cancelActivePlanRun"
          @resume="resumePlanRun"
          @rollback="rollbackPlanRun"
          @focus-return="focusComposerAfterPlanRun"
        />
      </div>
    </Transition>
    <!-- M2-C4：护栏升级「需要确认」浮层。存在 pending escalation 时置顶呈现，
         用户选择 继续/中止 后由 escalation.ack 决策并弹出队列下一项。 -->
    <Transition name="escalation-dock">
      <div v-if="chatEscalations.pending.value" class="plan-run-dock escalation-dock">
        <EscalationCard
          :event="chatEscalations.pending.value"
          :busy="chatEscalations.busy.value"
          @ack="decision => void chatEscalations.resolve(chatEscalations.pending.value!, decision)"
        />
      </div>
    </Transition>
    <!-- Jump-to-latest: floats above the composer once the reader has scrolled up
         off the live edge, so a long streaming answer is never lost below the fold. -->
    <Transition name="jump-latest">
      <button
        v-if="showJumpToLatest"
        type="button"
        class="chat-jump-latest"
        :aria-label="t('chat.jumpToLatest')"
        :title="t('chat.jumpToLatest')"
        @click="jumpToLatest"
      >
        <Icon name="chevronRight" :size="14" class="chat-jump-latest__icon" />
        <span>{{ t('chat.latest') }}</span>
      </button>
    </Transition>
    <!-- Slash command menu -->
    <div v-if="slashOpen" class="chat-slash">
      <div
        v-for="(cmd, i) in filteredSlashCmds"
        :key="cmd.cmd"
        class="chat-slash-item"
        :class="{ 'chat-slash-item--active': i === slashIdx }"
        @click="completeSlashCmd(cmd)"
      >
        <span class="chat-slash-cmd">{{ cmd.cmd }}</span>
        <span
          v-if="cmd.metaStatus === 'needs_setup'"
          class="chat-slash-status"
        >{{ t('chat.metaRuns.needsSetup') }}</span>
        <span class="chat-slash-desc" :title="cmd.desc">{{ cmd.desc }}</span>
      </div>
    </div>

    <PendingQueue
      :items="pendingQueue"
      :max-pending="maxPending"
      :image-blocked-message="queuedImageSendBlockedMessage"
      :steer-available="sameTurnSteerAvailable"
      @clear="clearPendingQueue"
      @edit="editPendingMessage"
      @remove="removePendingChip"
      @steer="steerPendingMessage"
      @send-now="sendPendingNow"
      @move="movePendingMessage"
    />

    <ChatOrchestrationStatus :items="orchestrationItems" />

    <div
      v-if="dockedPlanQuestionnaire"
      class="plan-questionnaire-dock"
      @wheel="handlePlanQuestionnaireWheel"
    >
      <ClarifyCard
        :request="dockedPlanQuestionnaire"
        :submitted="clarifySubmitted"
        :busy="clarifyBusy"
        :error="clarifyError"
        :docked="true"
        @submit="submitClarify"
      />
    </div>

    <!-- 对话产线装配台：贴在输入框正上方，折叠态是一行的"形状 + 闸门"状态条，
         展开才是一整套装配台（形状轨 / 预演 / 名册 / 判据）。放在队列与编排状态
         之后、输入框之前，是因为它决定的不是"这一条消息长什么样"，而是"这一条
         消息由谁去跑"——那是发送语义，越靠近发送按钮越不容易被读漏。
         网关没有 line.catalog 时组件自身渲染空（不出现一套假控件）。 -->
    <LineDock
      :line="line"
      :gear-key="gearKey"
      :legacy-form="orchestration.form"
      :legacy-knobs="{
        agents: orchestration.agents,
        teams: orchestration.teams,
        swarmSize: orchestration.swarmSize,
      }"
    />

    <ChatComposer
      ref="composerRef"
      v-model="inputText"
      v-model:selection-start="composerSelectionStart"
      :session-key="sessionKey"
      :attachments="pendingAttachments"
      :busy-send-mode="busySendMode"
      :has-send-content="composerHasSendContent"
      :is-streaming="isStreaming"
      :can-stop="canStop"
      :stop-targets-plan-run="composerStopsPlanRun"
      :is-new-landing="isNewChatLanding"
      :placeholder="composerPlaceholder"
      :send-button-title="sendButtonTitle"
      :send-blocked-message="composerSendBlockedMessage"
      :input-disabled="Boolean(dockedPlanQuestionnaire) || Boolean(forkTransition)"
      :run-mode="runMode"
      :allowed-run-modes="composerAllowedRunModes"
      :safe-setup-available="composerSafeSetupAvailable"
      :safe-setup-state="runModeSetupState"
      :run-mode-locked="runModeLocked"
      :run-mode-lock-message="t('chat.composer.runModeLocked')"
      :model-routing-mode="modelRoutingMode"
      :model-routing-settings-busy="modelRoutingSettingsBusy"
      :context-status="contextStatus"
      :context-window-busy="contextWindowBusy"
      :effort="composerEffort"
      :capability="activeModelCapability"
      :effort-auto-upgrade="effortAutoUpgrade"
      :effort-origin="composerEffortOrigin"
      :effort-wire-hint="effortWireHint"
      :orchestration="orchestration"
      :coding-mode-enabled="codingModeEnabled"
      :coding-mode-settings-busy="codingModeSettingsBusy"
      :voice-busy="voiceBusy"
      :voice-recording="voiceRecording"
      :voice-ready="voiceReady"
      :project-workspace="activeWorkspace"
      :project-workspace-status="activeWorkspaceStatus"
      :workspace-git="workspaceGit"
      :project-status-message="activeProjectStatusMessage"
      :can-close-project="isDraftRoute() && pendingWorkspaceId !== null"
      :can-choose-project="rpc.canChooseProject"
      :can-attach-project-roots="rpc.canManageProjectWorkspaces"
      :project-roots="projectRootChips"
      :project-root-options="projectRootOptions"
      :primary-project-id="activeWorkspace?.id || ''"
      :plan-mode-available="planUiAvailable"
      :collaboration-mode="collaboration.mode"
      :plan-mode-busy="planModeBusy"
      :plan-mode-disabled="planActionPending !== null"
      :plan-mode-applies-next-turn="planModeAppliesNextTurn"
      :approval-bypass="approvalBypassActive"
      :replan-active="replanActive"
      :prompt-cache-keepalive-available="promptCacheKeepaliveAvailable"
      :prompt-cache-keepalive-session-ready="promptCacheKeepaliveSessionReady"
      :prompt-cache-keepalive-status="promptCacheKeepaliveStatus"
      :collapsed="composerCollapsedForUi"
      :floating="composerFxEnabled && !isNewChatLanding"
      :show-presets="true"
      @expand="onComposerUserExpand"
      @composition-change="composing = $event"
      @beforeinput="onTextareaBeforeInput"
      @file-change="onFileInputChange"
      @input="onTextareaInput"
      @keydown="onTextareaKeydown"
      @remove-attachment="removeAttachment"
      @retry-attachment="retryAttachment"
      @set-busy-send-mode="busySendMode = $event"
      @set-run-mode="setComposerRunMode"
      @set-model-routing-mode="setComposerModelRoutingMode"
      @set-effort="setComposerEffort"
      @set-effort-auto-upgrade="setEffortAutoUpgrade"
      @activate-context-window="activateContextWindow"
      @update-orchestration="applyOrchestrationPatch"
      @set-coding-mode-enabled="setComposerCodingModeEnabled"
      @set-collaboration-mode="setCollaborationMode"
      @set-approval-bypass="setApprovalBypass"
      @cancel-replan="cancelPlanRevision"
      @voice-input="onVoiceInput"
      @voice-setup="onVoiceSetup"
      @export-markdown="exportMarkdown"
      @send="onComposerSend"
      @stop="onComposerStop"
      @choose-project="openProjectPicker"
      @close-project="closeProjectDraft"
      @apply-project-roots="projectRoots.applySelection($event, activeWorkspace?.id)"
      @remove-project-root="projectRoots.removeExtraId"
      @open-commands="openComposerCommands"
      @open-artifacts="focusSidebarTab('artifacts')"
      @open-file-tree="focusSidebarTab('files')"
      @manage-references="openReferenceManager"
      @explore-references="exploreReferenceCatalog"
      @open-prompt-cache-keepalive="promptCacheKeepaliveOpen = true"
      @refresh-prompt-cache-keepalive="void refreshPromptCacheKeepaliveStatus()"
    >
      <!-- 模型从顶栏移入上下文条：与工作区 / 运行模式同排，回答「发给谁、写到哪、
           用什么权限」三个发送前前提，且全应用仍只有这一处模型真源。 -->
      <template #context-model>
        <ChatModelIndicator class="chat-context-model" />
      </template>
    </ChatComposer>
    <!-- Usage telemetry: small-print footnote rendered BELOW the composer's
         "内容由 AI 生成" disclaimer, so runtime stats never compete with input.
         数据来自网关每轮真实下发的 `session.event.usage`（token 与缓存命中都在
         这一帧里）；没有真实用量时整条不渲染，不再拿全为 0 的全局计数冒充本会话。 -->
    <div
      v-if="sessionUsage.total > 0 || lastTtftMs !== null || runModeDegradedReason"
      class="chat-usage-strip chat-usage-strip--foot"
      data-testid="chat-usage-strip"
    >
      <span class="chat-usage-strip__item">{{ t('chat.usage.ttft', { ms: lastTtftMs === null ? '—' : lastTtftMs + ' ms' }) }}</span>
      <span class="chat-usage-strip__item">{{ t('chat.usage.sessionTokens', { n: sessionUsage.total }) }}</span>
      <span class="chat-usage-strip__item">{{ t('chat.usage.rounds', { n: sessionUsage.turns }) }}</span>
      <span v-if="sessionUsage.cacheHitPct !== null" class="chat-usage-strip__item">{{ t('chat.usage.cacheHitRate', { pct: sessionUsage.cacheHitPct }) }}</span>
      <!-- 真实能力降级：安全模式未就绪时如实说明，不在页脚假装已隔离。 -->
      <span
        v-if="runModeDegradedReason"
        class="chat-usage-strip__item chat-usage-strip__item--warn"
        data-testid="chat-run-mode-degraded"
      >{{ runModeDegradedReason }}</span>
    </div>
    <SandboxSetupDialog
      :open="composerSandboxSetupOpen"
      :pending="sandboxSetupPending"
      :outcome="sandboxSetupOutcome"
      @cancel="cancelComposerSandboxSetup"
      @background="runComposerSandboxSetupInBackground"
      @confirm="void confirmComposerSandboxSetup()"
    />
    <ProjectWorkspacePickerDialog
      v-if="rpc.canChooseProject"
      :open="projectPickerOpen"
      :enabled="rpc.canChooseProject"
      :session-key="sessionKey"
      :initial-path="activeWorkspace?.path"
      :allow-default="workspaceGateOpen"
      @close="projectPickerOpen = false"
      @use-default="allowDefaultWorkspaceForSend"
      @choose="chooseProjectPath"
    />
    </div>

    <!-- 底栏停靠区（M1 接入）：三态高度由 shellDockPlan 计算，内容槽用真实
         本会话任务流（不是占位假数据）；完整终端/日志在后续里程碑接入。 -->
    <DockHost
      class="chat-dock-host"
      :mode="shellStore.dockMode"
      :tab="shellStore.dockTab"
      :container-width="shellViewportWidth"
      :container-height="shellViewportHeight"
      :topbar-height="dockTopbarHeight"
      :pull-up-open="shellStore.bottomSheetOpen"
      :pull-up-shortcut-hint="bottomSheetShortcutHint || undefined"
      :pull-up-aria-keyshortcuts="bottomSheetAriaShortcut || undefined"
      @update:mode="shellStore.setDockMode"
      @update:tab="shellStore.setDockTab"
      @open-pull-up="openBottomSheetFromDock"
    >
      <DockTaskFeed :tasks="sidebarExecutions" :mode="shellStore.dockTab" />
    </DockHost>

    <!-- 上拉大面板：底边贴住底栏上沿，遮罩只盖对话区；内容复用同一份
         `sidebarExecutions`，所以面板里看到的是真实执行流而不是第二套假数据。 -->
    <BottomSheetHost
      :open="shellStore.bottomSheetOpen"
      :dock-height="chatDockHeight"
      :tab="shellStore.dockTab"
      :shortcut-hint="bottomSheetShortcutHint || undefined"
      @close="closeBottomSheetFromSheet"
      @update:tab="shellStore.setDockTab"
    >
      <DockTaskFeed :tasks="sidebarExecutions" :mode="shellStore.dockTab" />
    </BottomSheetHost>

    <ToolResultModal
      :open="toolResultModal.open"
      :title="toolResultModal.title"
      :content="toolResultModal.content"
      :context="toolResultModal.context"
      @close="toolResultModal.open = false"
    />

    <FullMessageModal
      :open="fullMessageModal.open"
      :content="fullMessageModal.content"
      @close="fullMessageModal.open = false"
    />

    <DeliverablesDrawer
      :open="deliverablesOpen"
      :artifacts="sessionArtifacts"
      :session-key="sessionKey"
      :auth-token="readAuthToken()"
      @close="closeDeliverables"
      @download="downloadArtifact"
    />

    <FileChangesDrawer
      :open="fileChangesOpen"
      @close="fileChangesOpen = false"
    />

    <RightSidebar
      :open="rightSidebarOpen"
      :modal="rightPanelPlacement === 'overlay'"
      :focus-tab="sidebarFocus.tab"
      :focus-seq="sidebarFocus.seq"
      :focus-subagent-key="sidebarSubagentFocus"
      :tasks="sidebarTasks"
      :tasks-error="taskAxisUnavailable"
      :run-status="taskAxisRunStatus"
      :subagents="sidebarSubagents"
      :artifacts="sessionArtifacts"
      :changes="sidebarChanges"
      :context-status="contextStatus"
      :workbench-available="inspectorWorkbenchAvailable"
      :toggle-visible="!workbenchActive"
      :root-path="activeWorkspace?.path"
      :session-key="sessionKey"
      :diagnostics="sidebarDiagnostics"
      :streaming="isStreaming"
      :live-keys="liveKeys"
      :stale-keys="staleKeys"
      @close="rightSidebarOpen = false"
      @open="rightSidebarOpen = true"
      @open-artifact="onSidebarOpenArtifact"
      @open-artifact-system="onSidebarOpenArtifactSystem"
      @retry-artifacts="reloadSidebarArtifacts"
      @compose="focusComposer"
      @open-workbench="openInspectorWorkbench"
    />

    <!-- Epic A 内联编辑 / 预览覆盖层：从产物列表"在应用内编辑/预览"进入 -->
    <Transition name="aie-overlay">
      <div v-if="editingArtifact" class="aie-overlay" @keydown.esc="editingArtifact = null">
        <div class="aie-overlay__backdrop" @click="editingArtifact = null" />
        <div
          class="aie-overlay__panel"
          role="dialog"
          aria-modal="true"
          :aria-label="t('chat.artifactEditorAria')"
        >
          <ArtifactInlineEditor
            :artifact="editingArtifact"
            :rpc="rpc"
            :session-key="currentSessionKey"
            :auth-token="() => rpcAuthToken()"
            :base-origin="baseOrigin"
            @close="editingArtifact = null"
            @saved="onArtifactInlineSaved"
            @open-system="onSidebarOpenArtifactSystem"
          />
        </div>
      </div>
    </Transition>

    <SharePreviewModal
      :open="!!sharePreview"
      :image-url="sharePreview?.url || ''"
      :filename="sharePreview?.filename || ''"
      :theme="shareTheme"
      :copy-supported="copySupported"
      :busy="shareSaving"
      @close="closeSharePreview"
      @download="onShareDownload"
      @copy="onShareCopy"
      @set-theme="onShareSetTheme"
    />

    <PromptCacheKeepaliveDialog
      v-if="promptCacheKeepaliveAvailable"
      :open="promptCacheKeepaliveOpen"
      :session-key="sessionKey"
      @close="promptCacheKeepaliveOpen = false"
      @saved="onPromptCacheKeepaliveSaved"
    />

    <!-- Persistent completion announcer: the live block's role="status" phase
         label unmounts with the block when streaming ends, so on its own the
         settle would never reach a screen reader. This region stays mounted
         across the streaming boundary; it fills when a live turn settles and
         clears when the next turn starts so repeat turns announce again. -->
    <span class="chat-turn-settled-announcer" role="status" aria-live="polite">{{ turnSettledAnnouncement }}</span>
  </div>
</template>

<script setup lang="ts">
import { computed, onActivated, onMounted, onUnmounted, nextTick, ref, watch, watchEffect } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRouter } from 'vue-router'
import { storeToRefs } from 'pinia'
import { useRpcStore } from '@/stores/rpc'
import { useRpcCall } from '@/composables/useRpc'
import { useAgentOptions } from '@/composables/useAgentOptions'
import { useChatFontScale } from '@/composables/useChatFontScale'
import { useAppStore } from '@/stores/app'
import { useSandboxSetupStore } from '@/stores/sandboxSetup'
import { useWorkbenchStore } from '@/workbench/store'
import { useShellLayoutStore } from '@/stores/shellLayout'
import { usePlatform } from '@/platform'
import ApprovalCard from '@/components/chat/ApprovalCard.vue'
import ActivityDisclosure from '@/components/chat/ActivityDisclosure.vue'
import HeartbeatWaitIndicator from '@/components/chat/HeartbeatWaitIndicator.vue'
import AssistantActivityTimeline from '@/components/chat/AssistantActivityTimeline.vue'
import ChatArtifactList from '@/components/chat/ChatArtifactList.vue'
import ChatForkTransitionOverlay from '@/components/chat/ChatForkTransitionOverlay.vue'
import ChatHeaderActions from '@/components/chat/ChatHeaderActions.vue'
import ChatModelIndicator from '@/components/chat/ChatModelIndicator.vue'
import ChatContextPressureChip from '@/components/chat/ChatContextPressureChip.vue'
import ModeHintBar from '@/components/ModeHintBar.vue'
import CommandDeck from '@/components/shell/CommandDeck.vue'
import DockHost from '@/components/shell/DockHost.vue'
import DockTaskFeed from '@/components/shell/DockTaskFeed.vue'
import BottomSheetHost from '@/components/shell/BottomSheetHost.vue'
import { shellDockPlan, shellTopbarHeight, shellTopbarTier } from '@/composables/shell/shellLayout'
import { bindingToAriaKeyshortcuts } from '@/composables/shell/shellShortcuts'
import { useShortcutsStore } from '@/stores/shortcuts'
import { formatBinding } from '@/utils/keychord'
import { isMacPlatform } from '@/utils/browser'
import WorkEvidenceStrip from '@/components/chat/WorkEvidenceStrip.vue'
import PromptCacheKeepaliveDialog from '@/components/chat/PromptCacheKeepaliveDialog.vue'
import DeliverablesDrawer from '@/components/chat/DeliverablesDrawer.vue'
import FileChangesDrawer from '@/components/chat/FileChangesDrawer.vue'
import SessionTimelinePanel from '@/features/turn-changeset/SessionTimelinePanel.vue'
import MediaEditPanel from '@/features/media-edit/MediaEditPanel.vue'
import { requestTurnRevert } from '@/features/turn-changeset/turnRevertBus'
import TurnSuggestions from '@/components/chat/TurnSuggestions.vue'
import RightSidebar from '@/components/chat/RightSidebar.vue'
import ArtifactInlineEditor from '@/components/chat/ArtifactInlineEditor.vue'
import type { RsArtifact } from '@/components/chat/RightSidebar.vue'
import ChatComposer from '@/components/chat/ChatComposer.vue'
import ChatOrchestrationStatus from '@/components/chat/ChatOrchestrationStatus.vue'
import OrchestrationRunCard from '@/components/chat/OrchestrationRunCard.vue'
import LineDock from '@/components/chat/line/LineDock.vue'
import LineRunPanel from '@/components/chat/line/LineRunPanel.vue'
import { useLineWorkflow } from '@/composables/line/useLineWorkflow'
import { lineCodeText } from '@/composables/line/lineCode'
import { formatMs, formatPct } from '@/utils/tactics/model'
import { useOrchestrationActivity } from '@/composables/chat/useOrchestrationActivity'
import { useOrchestrationRuns } from '@/composables/chat/useOrchestrationRuns'
import { activeUserMode } from '@/composables/useActiveMode'
import { useHostExitEvidence } from '@/composables/useHostExitEvidence'
import {
  EXPERT_TEAMS,
  loadStoredOrchestration,
  persistOrchestration,
  shouldSendDispatchBrief,
  type OrchestrationState,
} from '@/composables/chat/orchestration'
import ProjectWorkspacePickerDialog from '@/components/ProjectWorkspacePickerDialog.vue'
import ChatMessageList from '@/components/chat/ChatMessageList.vue'
import ChatSessionRecoveryStatus from '@/components/chat/ChatSessionRecoveryStatus.vue'
import ChatTurnRecoveryBanner from '@/components/chat/ChatTurnRecoveryBanner.vue'
import ChatStallNotice from '@/components/chat/ChatStallNotice.vue'
import ClarifyCard from '@/components/chat/ClarifyCard.vue'
import ConversationMinimap from '@/components/chat/ConversationMinimap.vue'
import EmptyStateChips from '@/components/chat/EmptyStateChips.vue'
import HandoffNoticeCard from '@/components/chat/HandoffNoticeCard.vue'
import LandingHero from '@/components/chat/LandingHero.vue'
import ChatModelPicker from '@/components/chat/ChatModelPicker.vue'
import InterruptPart from '@/components/chat/parts/InterruptPart.vue'
import ReasoningPart from '@/components/chat/parts/ReasoningPart.vue'
import TextPart from '@/components/chat/parts/TextPart.vue'
import MetaPreflightCard from '@/components/chat/MetaPreflightCard.vue'
import MetaRibbon from '@/components/chat/MetaRibbon.vue'
import MetaSkillSetupCard from '@/components/chat/MetaSkillSetupCard.vue'
import PendingQueue from '@/components/chat/PendingQueue.vue'
import PlanCard from '@/components/chat/PlanCard.vue'
import PlanRunRibbon from '@/components/chat/PlanRunRibbon.vue'
import EscalationCard from '@/components/chat/EscalationCard.vue'
import RouterFxStrip from '@/components/chat/RouterFxStrip.vue'
import SharePreviewModal from '@/components/chat/SharePreviewModal.vue'
import SandboxSetupDialog from '@/components/sandbox/SandboxSetupDialog.vue'
import ToolResultModal from '@/components/chat/ToolResultModal.vue'
import FullMessageModal from '@/components/chat/FullMessageModal.vue'
import Icon from '@/components/Icon.vue'
import HistoryLoadSentinel from '@/components/HistoryLoadSentinel.vue'
import ParticleField from '@/components/ParticleField.vue'
import { useChatApprovals } from '@/composables/chat/useChatApprovals'
import { useChatAttachments } from '@/composables/chat/useChatAttachments'
import { useChatCompaction } from '@/composables/chat/useChatCompaction'
import { useChatComposerShortcuts } from '@/composables/chat/useChatComposerShortcuts'
import { useChatDraftPersistence } from '@/composables/chat/useChatDraftPersistence'
import { useContextRefs } from '@/composables/chat/contextRefs'
import {
  validateReferencesWithRpc,
  type ReferenceCategory,
} from '@/composables/chat/referenceCatalog'
import { consumeComposerReturn, rememberComposerReturn } from '@/composables/chat/composerReturn'
import { useChatElevatedMode, isApprovalBypassMode } from '@/composables/chat/useChatElevatedMode'
import { useChatFeatureToggles } from '@/composables/chat/useChatFeatureToggles'
import { useChatHistory } from '@/composables/chat/useChatHistory'
import { buildChatMarkdown, useChatMarkdownExport } from '@/composables/chat/useChatMarkdownExport'
import { useChatMessageActions } from '@/composables/chat/useChatMessageActions'
import { registerChatCommands } from '@/composables/chat/useChatCommandRegistry'
import {
  createChatMetaDraftRecovery,
  listServerMetaDrafts,
  queryServerMetaDrafts,
} from '@/composables/chat/useChatMetaDraftRecovery'
import {
  useChatPendingQueue,
} from '@/composables/chat/useChatPendingQueue'
import { useChatShareExport } from '@/composables/chat/useChatShareExport'
import { useMediaQuery } from '@/composables/chat/useMediaQuery'
import {
  fmtTok,
  truncate,
  useChatRenderedMessages,
} from '@/composables/chat/useChatRenderedMessages'
import { useChatRouterDecisionRuntime } from '@/composables/chat/useChatRouterDecisionRuntime'
import { useChatAnswerReveal } from '@/composables/chat/useChatAnswerReveal'
import { useChatRpcEventHandlers } from '@/composables/chat/useChatRpcEventHandlers'
import { useChatRpcSubscriptions } from '@/composables/chat/useChatRpcSubscriptions'
import { useChatSend, type ChatSendOutcome } from '@/composables/chat/useChatSend'
import {
  resolveComposerRunMode,
  type ComposerRunModeDegradation,
} from '@/composables/chat/composerRunMode'
import { useSandboxSetupRecovery } from '@/composables/chat/useSandboxSetupRecovery'
import { useChatStallWatchdog } from '@/composables/chat/useChatStallWatchdog'
import { useArtifactImageLightbox } from '@/composables/chat/useArtifactImageLightbox'
import { useMetaRuns } from '@/composables/chat/useMetaRuns'
import { useMetaSkillSetup } from '@/composables/chat/useMetaSkillSetup'
import { useChatPlans } from '@/composables/chat/useChatPlans'
import { useChatEscalations } from '@/composables/chat/useChatEscalations'
import {
  shouldCanonicalizeInitialDraftRoute,
  useChatSessionRoute,
} from '@/composables/chat/useChatSessionRoute'
import { useChatRunModePreference } from '@/composables/chat/useChatRunModePreference'
import { useChatSessionBootstrap } from '@/composables/chat/useChatSessionBootstrap'
import {
  autoSendDraftIsUnchanged,
  isTransientHistoryFailure,
} from '@/composables/chat/sessionBootstrapContract'
import { normalizeRunStatus, sessionRunStatus } from '@/composables/chat/useChatRunStatus'
import {
  isSubagentCompletionMessage,
  planActionErrorLabel,
  shouldRenderRouterStrip,
  transcriptCompactionState,
} from '@/composables/chat/chatViewUtils'
import {
  acquireSessionBootstrapAdmission,
  claimSessionBootstrapAdmission,
  optionalSessionRpcCallOptions,
  runModeWriteRpcCallOptions,
  sandboxSetupRpcCallOptions,
} from '@/composables/chat/sessionBootstrapAdmission'
import { useChatSessionRuntime } from '@/composables/chat/useChatSessionRuntime'
import { useChatSessionSubscription } from '@/composables/chat/useChatSessionSubscription'
import {
  useChatSlashCommands,
  type DurableMetaDraft,
} from '@/composables/chat/useChatSlashCommands'
import { useChatStream } from '@/composables/chat/useChatStream'
import { useComposerFloatingPreference } from '@/composables/useComposerFloatingPreference'
import { useChatTextRendering } from '@/composables/chat/useChatTextRendering'
import { useChatUsageWidget } from '@/composables/chat/useChatUsageWidget'
import { patchReasoningSettings } from '@/composables/useSessions'
import { createTurnMetricsRecorder } from '@/features/turn-summary/turnMetrics'
import { useWorkPhase } from '@/composables/shell/useWorkPhase'
import { useSessionArtifacts } from '@/composables/chat/useSessionArtifacts'
import { useArtifactActions } from '@/composables/chat/useArtifactActions'
import { useChatSidebarPanels } from '@/composables/chat/useChatSidebarPanels'
import { usePanelResize } from '@/composables/usePanelResize'
import {
  chatSidePanelPlacement,
  chatSidePanelReserve,
} from '@/composables/chat/chatColumnLayout'
import { useVoiceInput } from '@/composables/chat/useVoiceInput'
import { useDocumentEvent } from '@/composables/useDocumentEvent'
import { hasOpenDialogLayer } from '@/composables/useDialogA11y'
import { useToasts } from '@/composables/useToasts'
import { notifyTurnEnded } from '@/composables/useTurnNotification'
import { usePartialTextRestore } from '@/composables/chat/usePartialTextRestore'
import { useConfirm } from '@/composables/useConfirm'
import { useProjectWorkspaces } from '@/composables/useProjectWorkspaces'
import { useWorkspaceStatus } from '@/composables/sessions/useWorkspaceStatus'
import {
  createDraftProjectHydrationGuard,
  useActiveProjectWorkspace,
} from '@/composables/useActiveProjectWorkspace'
import { useFreshTaskDraft } from '@/composables/useFreshTaskDraft'
import {
  SESSION_LIST_VIEW,
  itemKey,
  normalizeSessionItem,
} from '@/composables/useSessions'
import {
  projectRootChips as projectRootChipsFrom,
  useChatProjectRoots,
} from '@/composables/chat/useChatProjectRoots'
import type {
  Attachment,
  ChatMaintenanceEvent,
  ChatMessage,
  ChatPendingItem,
  ChatRenderedMessage,
  ChatRunStatusSource,
  ChatStreamTimelineItem,
  HiddenControlDispatchResult,
  ToolResultContext,
} from '@/types/chat'
// The fork orchestration helpers moved into useChatForkController; ChatView only
// still owns the generation guard it hands to that controller.
import { createForkTransitionLifetime } from '@/utils/chat/forkTransition'
import { liveToolElapsedText } from '@/utils/chat/liveToolElapsedText'
import type {
  ChatDispatchBrief,
  MetaDraftDiscardResponse,
  SessionEventPayload,
  SessionMessagesSnapshotResponse,
  SessionsListResponse,
} from '@/types/rpc'
import type { ModelRoutingMode } from '@/types/modelRouting'
import {
  isEffortLevel,
  thinkingFromEffort,
  type EffortLevel,
} from '@/types/effort'
import {
  COMPOSER_EFFORT_KEY,
  COMPOSER_EFFORT_ORIGIN_KEY,
  LEGACY_COMPOSER_THINKING_KEY,
  isManualEffortOrigin,
  readComposerEffortState,
  type ComposerEffortOrigin,
} from '@/composables/chat/composerEffortState'
import { lowestSupportedEffort, supportsEffort } from '@/types/modelCapability'
import { useLlmProfiles } from '@/composables/useLlmProfiles'
import {
  isRecognizedSandboxRunMode,
  normalizeSandboxRunMode,
  type SandboxRunMode,
} from '@/types/sandbox'
import type { ChatPart } from '@/types/parts'
// 本地类型与纯函数（已从本文件抽出到 views/chat/，降低单文件装配层体积）
import type {
  RpcAuthPayload,
} from './chat/chat-view.types'
import { activeSnapshot, readAuthToken, useChatViewState } from './chat'
// 控制器阶段（C 阶段）：从 ChatView.vue 装配层抽出的本地编排函数，按域聚合为 controller composable。
import { useChatPromptCacheController } from '@/composables/chat/useChatPromptCacheController'
import { useChatToolResultController } from '@/composables/chat/useChatToolResultController'
import { useChatDragClipboardController } from '@/composables/chat/useChatDragClipboardController'
import { useChatExecutionDockController } from '@/composables/chat/useChatExecutionDockController'
import { useChatComposerController } from '@/composables/chat/useChatComposerController'
import { useChatComposerInputController } from '@/composables/chat/useChatComposerInputController'
import { useChatMetaController } from '@/composables/chat/useChatMetaController'
import { useChatArtifactShareController } from '@/composables/chat/useChatArtifactShareController'
import { useChatForkController } from '@/composables/chat/useChatForkController'
import { useChatRunModeController } from '@/composables/chat/useChatRunModeController'
import { useChatProjectController } from '@/composables/chat/useChatProjectController'
import type {
  CollaborationMode,
  PlanCardAction,
  PlanCardActionTarget,
} from '@/types/plans'
import {
  artifactFromWorkbenchItem,
  createArtifactPreviewWorkbenchItem,
} from '@/workbench/artifactItems'
import {
  artifactUsesWorkbenchPreview,
} from '@/utils/workbench/artifactPreview'
import {
  persistDeferredMetaDraft,
  takeDeferredMetaDrafts,
} from '@/utils/chat/metaDraftOutbox'
import { listPendingMetaDiscards } from '@/utils/chat/metaDiscardOutbox'
import { createHistoryNavigationScrollLock } from '@/utils/chat/historyNavigationScrollLock'
import {
  createComposerRetractionController,
  type ComposerScrollIntent,
} from '@/utils/chat/composerRetraction'
import {
  PENDING_STREAM_TASK_ID,
  STOPPED_STREAM_TASK_ID,
  isCurrentSessionPayload as payloadIsCurrentSession,
} from '@/utils/chat/streamEvents'
import { copyTextWithFallback, downloadText, shareCopyImageSupported } from '@/utils/browser'
import { waitingSerialHint } from '@/utils/chat/waitingHint'
import { localSessionResetDetail, LOCAL_SESSION_RESET_EVENT } from '@/utils/sessionSync'
import {
  CHAT_WORKBENCH_OPEN_EVENT,
  type ChatWorkbenchOpenDetail,
} from '@/composables/chat/chatWorkbenchEntry'
import { useCopyFeedback } from '@/composables/chat/useCopyFeedback'
import { cacheHitRate } from '@/composables/usage/useUsageTotals'
import { recordSessionNavigationDiag } from '@/utils/chat/sessionNavigationDiag'
import {
  toolCallGroups,
  toolGroupStatusText,
  toolSecondaryText,
  toolStatusText,
} from '@/utils/chat/toolDisplay'
import {
  hasSendableModelInputImageAttachment,
  isSendableAttachment,
} from '@/utils/chat/attachments'
import { chatMessageKey, isShareableChatMessage } from '@/utils/chat/messageIdentity'
import { ensureMessageTargetLoaded } from '@/utils/chat/messageTarget'
import { agentIdFromSessionKey } from '@/utils/chat/sessionKeys'
import { shouldDisableLandingSuggestions } from '@/utils/chat/landingSuggestions'
import { errorCardNeedsReadingDock } from '@/utils/chat/errorCardClearance'
import { isLastTurnSuccessful, resolveLastTurnStartTs } from '@/utils/chat/lastTurnStart'
import { subagentPanelEntries } from '@/utils/chat/subagent'
import { handoffPlanQuestionnaireWheel } from '@/utils/chat/planQuestionnaireWheel'
import { clearAssistantActivityExpansionState } from '@/utils/chat/activityDisclosureState'
import {
  resolveChatHistoryRecoveryState,
  shouldShowConfirmedEmptySession,
  visibleChatHistoryRecoveryState,
} from '@/utils/chat/sessionLoadState'
import {
  isSemanticActivityStatusStep,
  projectAssistantActivityTimeline,
  splitLiveAssistantTimeline,
} from '@/utils/chat/assistantActivity'

/* ── Types ── (已抽出到 ./chat/chat-view.types) ──────────────────────── */

// 工具结果弹窗状态：首个迁入共享状态层的孤立单元。
const { t } = useI18n()
const viewState = useChatViewState(t)
const {
  toolResultModal,
  inputText,
  composing,
  aborted,
  projectPickerOpen,
  landingPrefilled,
  pendingAutoSend,
  pendingAutoSendSessionKey,
  threadRef,
  composerRef,
  composerCollapsed,
  chatHeaderActionsRef,
  sessionKey,
  promptCacheKeepaliveOpen,
  promptCacheKeepaliveStatus,
  composerRevision,
  autoScroll,
  messages,
  forkTransition,
  lastHeaderRole,
  lastHeaderDay,
  threadDragOver,
  shareMode,
  shareSaving,
  selectedShareMessageIds,
  shareBannerRef,
  sharePreview,
  shareTheme,
  activeRunModeLock,
  composerSandboxSetupOpen,
  runStatus,
  currentEpoch,
  lastStreamSeq,
  activeTaskGroups,
  activeStreamTaskId,
  activeStreamSessionKey,
  pendingSessionIntent,
  pendingForkBeforeMessageId,
  interruptState,
  pendingQueueOwnerContext,
  compactInFlight,
  metaSetupProviderNavigationPending,
  turnSettledAnnouncement,
  executionDockRun,
  deliverablesOpen,
} = viewState

// 工具结果弹窗控制器（C 阶段抽出）。
const { showToolResultModal } = useChatToolResultController(viewState)

const fullMessageModal = ref<{ open: boolean; content: string }>({ open: false, content: '' })

function showFullMessage(message: ChatRenderedMessage) {
  const content = message.text || ''
  if (!content.trim()) return
  fullMessageModal.value = { open: true, content }
}
// Composer 辅助控制器（C 阶段 Batch 8 安全切片）：scrollToBottom /
// lastUserMessageText / scrollToStepCard / focusPendingApprovalCard。
// 装配在 viewState 解构后、首个引用方（chatStream @~1169）之前。
const {
  scrollToBottom,
  lastUserMessageText,
  scrollToStepCard,
  focusPendingApprovalCard,
} = useChatComposerController(viewState)

/* ── Stores / Router ───────────────────────────────────────────────── */

const rpc = useRpcStore()

// 编辑器所需的会话标识与同源信息（与预览器一致，走 window 同源）
const currentSessionKey = computed(() => String((route.params as Record<string, unknown>).sessionKey || ''))
const baseOrigin = window.location.origin
function rpcAuthToken(): string {
  const token = (rpc as unknown as { _token?: string })._token
  return token || ''
}


const sandboxSetupStore = useSandboxSetupStore()
const {
  ensuring: sandboxSetupPending,
  outcome: sandboxSetupOutcome,
} = storeToRefs(sandboxSetupStore)
// Setup runs before this view's/ancestor children's mounted hooks. Holding the
// admission gate here prevents global onboarding/workspace metadata calls from
// entering the serialized Gateway queue ahead of session recovery.
let releaseOptionalRpcAdmission: (() => void) | null =
  claimSessionBootstrapAdmission()
let optionalRpcAdmissionGeneration = 0
const appStore = useAppStore()
const workbenchStore = useWorkbenchStore()
const shellStore = useShellLayoutStore()
// 停靠区高度保护用**外壳视口**（不是聊天列宽）：1024 视口下左侧栏 260 时
// 聊天列只有 764，但内容最小高仍按桌面 480 判定，不能被误判成手机档。
const shellViewportWidth = ref(typeof window === 'undefined' ? 0 : window.innerWidth)
const shellViewportHeight = ref(typeof window === 'undefined' ? 0 : window.innerHeight)
function syncShellViewport() {
  if (typeof window === 'undefined') return
  shellViewportWidth.value = window.innerWidth
  shellViewportHeight.value = window.innerHeight
}
const dockTopbarHeight = computed(() => {
  const width = shellViewportWidth.value
  if (width <= 768) return shellTopbarHeight(shellTopbarTier(width))
  const leftTrack = !appStore.sidebarOpen ? 0 : appStore.sidebarIconRail ? 64 : 260
  return shellTopbarHeight(shellTopbarTier(Math.max(0, width - leftTrack)))
})
const artifactImageLightbox = useArtifactImageLightbox()
const platform = usePlatform()
// 对话页字号：只作用于本视图根节点（`.chat`），页内 rem 字号随之按比例级联。
const { fontPx: chatFontPx } = useChatFontScale()
const router = useRouter()
const { pushToast } = useToasts()
const { confirm } = useConfirm()
const projectWorkspaces = useProjectWorkspaces()
const activeProjectWorkspace = useActiveProjectWorkspace()
// 附加项目（P2-9 多根）：会话级状态放在单一组合式实例里，ChatComposer 通过
// props/事件读写同一份数据，不允许两边各存一份。
const projectRoots = useChatProjectRoots()
// 会话身份一变（切换会话 / 进入草稿 / 草稿落库换了 key）就先清空附加项目，
// 再等新会话元数据里的 projectPaths 回填 —— 这是唯一的跨会话泄漏入口。
watch(sessionKey, () => { projectRoots.resetForSession() })
const projectRootOptions = computed(() => projectWorkspaces.workspaces.value)
const projectRootChips = computed(() => projectRootChipsFrom(
  projectRoots.extraIds.value,
  projectRootOptions.value,
))
// 会话列表是 `projectPaths`（多根）唯一稳定的下发点；会话订阅快照只有单值
// workspace。元数据没带多根时按 key 回填一次，避免 chips 在旧网关上永远为空。
let projectRootsHydrationSequence = 0
async function hydrateProjectRootsFromSessionList(key: string) {
  if (!key) return
  const sequence = ++projectRootsHydrationSequence
  try {
    const response = await rpc.call<SessionsListResponse>(
      'sessions.list',
      { limit: 200, view: SESSION_LIST_VIEW },
    )
    if (sequence !== projectRootsHydrationSequence || key !== sessionKey.value) return
    const raw = (response?.sessions || response?.keys || [])
      .find(entry => itemKey(entry) === key)
    const item = normalizeSessionItem(raw)
    projectRoots.applyProjectPaths(
      item?.projectPaths,
      projectWorkspaces.workspaces.value,
    )
  } catch {
    // 列表读取失败保持「无附加项目」：下一轮元数据或会话切换会再试，绝不阻断对话。
  }
}
const draftProjectHydration = createDraftProjectHydrationGuard()
const {
  pendingWorkspaceId,
  boundWorkspaceId,
  activeWorkspace,
  status: activeWorkspaceStatus,
} = activeProjectWorkspace
// 输入框上下文条的分支胶囊：`workspace.status` 已返回权威解析 + 只读 Git 摘要，
// 这里只做一次拉取并随会话/绑定目录变化刷新，不另造第二个数据源。
const workspaceStatus = useWorkspaceStatus()
const workspaceGit = computed(() => workspaceStatus.status.value?.git ?? null)
watch(
  () => [activeWorkspace.value?.path || '', sessionKey.value],
  () => { void workspaceStatus.load(activeWorkspace.value?.path) },
  { immediate: true },
)
// 项目校验控制器（activeProjectValidationController / cancelActiveProjectValidation）
// 已迁入 useChatProjectController，于装配层 chatSessionRuntime 之后接线。
const isCompactViewport = useMediaQuery('(max-width: 480px)')
const isDesktopViewport = useMediaQuery('(min-width: 769px)')
const landingAgentId = computed(() => agentIdFromSessionKey(sessionKey.value))
/**
 * 落地页身份行：首条消息之前还没有 `router_decision` 事件，会话头的
 * `AgentPersonaBadge` 是空的——这里补上「正在和谁对话」。
 * 只对主智能体渲染（`chat.mainAgent` 是既有文案键，此前一直没人用）；
 * 其他专家的身份由会话头徽章负责，避免同一事实两处不同措辞。
 * 取不到名字（agents.list 未回来 / 只有 `Main Agent` 占位名）时整行不渲染。
 */
const { agents: landingAgents } = useAgentOptions()
const landingAgentName = computed(() => {
  if (landingAgentId.value !== 'main') return ''
  const name = (landingAgents.value.find(a => a.id === 'main')?.name || '').trim()
  return name && name !== 'Main Agent' ? name : ''
})
// True when the current draft opened with prefilled composer text (Sessions
// Hub task input); the landing suggestion chips stay out of the way then.
// Holds the prefill text when the Sessions Hub hand-off requested a one-step
// send ("Start task"). Flushed in onMounted once the draft subscription is live
// so the first turn streams into this view. Empty string = nothing pending.

/* ── DOM refs ──────────────────────────────────────────────────────── */

/* Floating-composer retract: a pure controller accumulates slow user travel
   while ignoring scrollTop changes caused by history, minimap, and layout. */
const composerRetraction = createComposerRetractionController()
let pendingComposerScrollIntent: ComposerScrollIntent = null
let composerScrollIntentTimer: number | null = null

// Settings → Appearance "Floating composer" toggle. Off: the composer docks in
// the normal layout and never retracts; on (default): it floats over the
// transcript and collapses to a single line while scrolling up.
const { enabled: composerFxEnabled } = useComposerFloatingPreference()

/* 错误卡阅读态：展开技术细节后的错误卡可能比「composer 上方阅读区」还高，
   仅靠 padding-bottom 无法让它完整露出。这里在错误卡是最后一条且贴近
   live edge 时，把浮动 composer 收敛为单行输入条；仍放不下时再隐去
   LineDock / 用量条等非必要状态条（见 chat-view.css 的 minimal 规则）。 */
const errorCardReading = ref(false)
const errorCardReadingMinimal = ref(false)
const errorCardReadingSuppressed = ref(false)

/* ── State ─────────────────────────────────────────────────────────── */


function clearPendingComposerScrollIntent() {
  pendingComposerScrollIntent = null
  if (composerScrollIntentTimer !== null) {
    window.clearTimeout(composerScrollIntentTimer)
    composerScrollIntentTimer = null
  }
}

function resetComposerRetraction() {
  clearPendingComposerScrollIntent()
  composerCollapsed.value = composerRetraction.reset()
  errorCardReading.value = false
  errorCardReadingMinimal.value = false
  errorCardReadingSuppressed.value = false
}

function expandComposer() {
  clearPendingComposerScrollIntent()
  errorCardReading.value = false
  errorCardReadingMinimal.value = false
  composerCollapsed.value = composerRetraction.expand(threadRef.value?.scrollTop ?? null)
}

function markThreadScrollIntent(intent: Exclude<ComposerScrollIntent, null>) {
  pendingComposerScrollIntent = intent
  if (composerScrollIntentTimer !== null) window.clearTimeout(composerScrollIntentTimer)
  // Wheel scrolling can land one frame after its input event. A short token
  // covers that browser scheduling gap; direction matching still rejects a
  // history-prepend correction that moves opposite to the gesture.
  composerScrollIntentTimer = window.setTimeout(() => {
    pendingComposerScrollIntent = null
    composerScrollIntentTimer = null
  }, 120)
}

function currentThreadScrollIntent(): ComposerScrollIntent {
  return pendingComposerScrollIntent
}

watch(composerFxEnabled, resetComposerRetraction, { flush: 'sync' })
watch(sessionKey, resetComposerRetraction, { flush: 'sync' })
const promptCacheKeepaliveAvailable = computed(() => (
  rpc.supportsMethod('sessions.promptCacheKeepalive.status')
  && rpc.supportsMethod('sessions.promptCacheKeepalive.set')
))
const workbenchEnabled = computed(() => appStore.features.artifactWorkbench === true)
const historyNavigationScrollLock = createHistoryNavigationScrollLock(autoScroll)

const forkInFlight = computed(() => (
  forkTransition.value !== null && forkTransition.value.phase !== 'error'
))
const forkTransitionLifetime = createForkTransitionLifetime()

// Session / UI
// Preview-before-download: Save renders the PNG to a blob and opens the modal
// instead of downloading blind. The view owns the object-URL lifecycle.
// Whether the browser can copy an image to the clipboard. Resolved once: the
// capability does not change within a session, and the modal hides Copy when false.
const copySupported = shareCopyImageSupported()

const chatElevatedMode = useChatElevatedMode({
  sessionKey,
})
const {
  elevatedMode,
  effectiveElevatedMode,
  loadElevatedMode,
  setElevatedMode,
  setGlobalElevatedMode,
  normalizeElevatedMode,
} = chatElevatedMode

// P2-3：RunModePanel 的审批旁路开关 → 会话级提权（bypass / 关闭）。
// 与 localStorage 持久化、REST 同步一起走 setElevatedMode；网关按 sessionKey 落台账，
// 聊天工具回路据此跳过人工确认（core/src/agent/tool_cycle.rs）。
const approvalBypassActive = computed(() => isApprovalBypassMode(effectiveElevatedMode.value))
function setApprovalBypass(enabled: boolean) {
  // 关闭时写显式 'off' 哨兵：否则会落回 config 的全局默认（可能是 bypass）。
  setElevatedMode(enabled ? 'bypass' : 'off', { sync: true })
}

const {
  runMode: globalRunMode,
  allowedRunModes,
  hydrateRunModePreference,
  setGlobalRunMode,
  applyRunModePreferenceChanged,
} = useChatRunModePreference({
  rpc,
  hydrateCallOptions: optionalSessionRpcCallOptions,
  writeCallOptions: runModeWriteRpcCallOptions,
  runModePolicy: () => {
    const auth = rpc.auth as RpcAuthPayload | null
    return auth?.runModePolicy
  },
})
async function refreshRunModePreference() {
  try {
    await hydrateRunModePreference()
  } catch (cause) {
    console.warn(
      'Failed to hydrate global sandbox run mode:',
      cause instanceof Error ? cause.message : String(cause),
    )
  }
}
const requestedRunMode = computed<SandboxRunMode>(
  () => activeRunModeLock.value ?? globalRunMode.value,
)

const sandboxSetupRecovery = useSandboxSetupRecovery({
  rpc: {
    call: (method, params) =>
      rpc.call(method, params, sandboxSetupRpcCallOptions),
    waitForConnection: () => rpc.waitForConnection(10_000),
  },
  connectionState: computed(() => rpc.state),
  runMode: requestedRunMode,
  autoRefresh: false,
  onUnavailable: async (status) => {
    await platform.settings.reportSandboxUnavailable?.({
      state: status.state,
      ...(status.message ? { message: status.message } : {}),
    })
  },
})
const {
  status: sandboxSetupStatus,
} = sandboxSetupRecovery
/**
 * 展示模式 + 降级原因。
 *
 * 修复前：setup 未 ready 时这里把 safe 静默改写成 full，同时把 safe 从
 * `allowedRunModes` 剔除 → 原生 disabled 按钮不派发 click（「点了没反应」）。
 * 现在保留用户的 safe 选择，只把「隔离运行时未就绪」作为 degraded 原因展示。
 */
const runModeResolution = computed(() => resolveComposerRunMode(
  globalRunMode.value,
  sandboxSetupStatus.value,
  activeRunModeLock.value,
  sandboxSetupRecovery.resolved.value,
))
const runMode = computed<SandboxRunMode>(() => runModeResolution.value.mode)
const runModeSetupState = computed(() => sandboxSetupStatus.value?.state ?? null)
// safe 仍受网关策略的硬约束（auth.runModePolicy.allowedRunModes），
// 但不再因「setup 未就绪」被剔除。
const composerAllowedRunModes = computed<SandboxRunMode[]>(() => allowedRunModes.value)
const composerSafeSetupAvailable = computed(() => sandboxSetupRecovery.canSetup.value)

const runModeDegradation = computed<ComposerRunModeDegradation | null>(
  () => runModeResolution.value.degraded,
)
/**
 * 页脚降级说明：只在「用户确实选了 safe、但后端确认无法隔离」时出现。
 * 文案直接引用后端 `sandbox.setup.status.message`，不伪造能力。
 */
const runModeDegradedReason = computed(() => {
  const reason = runModeDegradation.value
  if (reason === null) return ''
  if (reason === 'setup_unresolved') {
    return t('settings.sandbox.safeMode.degradedUnresolved')
  }
  const backendMessage = (sandboxSetupStatus.value?.message || '').trim()
  return backendMessage
    ? t('settings.sandbox.safeMode.degraded', { reason: backendMessage })
    : t('settings.sandbox.safeMode.degradedFallback')
})

async function refreshPostBootstrapMetadata() {
  await refreshRunModePreference()
  if (!chatViewDisposed && rpc.state === 'connected') {
    await sandboxSetupRecovery.refresh()
  }
}

// Run status

// Epoch / seq
// Task id whose output the live stream renders; binds late events to the
// current turn so a prior task can't leak into it (issue 344).
let bindActiveStreamTask = (taskId: string) => { activeStreamTaskId.value = taskId }
let restoreLiveTurnSnapshot = (_snapshot: SessionMessagesSnapshotResponse) => {}

// Pending session intent
const freshTaskDraft = useFreshTaskDraft()
const promptCacheKeepaliveSessionReady = computed(() => pendingSessionIntent.value === null)

// Prompt Cache Keepalive 状态控制器（C 阶段抽出）。
const {
  refreshPromptCacheKeepaliveStatus,
  onPromptCacheKeepaliveSaved,
} = useChatPromptCacheController(viewState, {
  rpc,
  promptCacheKeepaliveAvailable,
  promptCacheKeepaliveSessionReady,
})

watch(sessionKey, () => {
  promptCacheKeepaliveStatus.value = null
})

// F1：切回会话时恢复流式 partial_text（若上一轮中断），提示用户生成内容已保留
const { load: loadPartialText } = usePartialTextRestore()
watch(sessionKey, () => {
  void loadPartialText(sessionKey.value).then((partial) => {
    if (partial) {
      pushToast(t('chat.recoveringGeneration'), { tone: 'info' })
    }
  })
})

// activeSnapshot(workspace) 已抽出到 ./chat/active-snapshot 并通过顶部 import 引入。
let applySessionRunState: (source: ChatRunStatusSource | null | undefined) => void = () => {}
let resetComposerInputHistory: () => void = () => {}

const chatTextRendering = useChatTextRendering()
const {
  renderMarkdown,
  sanitizeCopyText,
  stripDirectiveTags,
  stripGeneratedArtifactMarkers,
  stripTimePrefix,
} = chatTextRendering

// Resolution side-map for inline interrupt parts, owned here so it can be shared
// between the stream (which threads it into the turn-log fold) and the approvals
// composable (its sole writer). Constructed before the stream because the stream
// reads it at build time; the approvals composable, built later, drives it.

const chatStream = useChatStream({
  messages,
  lastHeaderRole,
  aborted,
  autoScroll,
  runStatus,
  applySessionRunState: source => applySessionRunState(source),
  renderMarkdown,
  stripDirectiveTags,
  stripGeneratedArtifactMarkers,
  scrollToBottom,
  interruptState,
  rpcPolicy: () => rpc.policy,
})
const {
  isStreaming,
  streamArtifacts,
  streamBubble,
  streamHasVisibleOutput,
  streamTimelineItems,
  streamActivityStale,
  streamPhaseLabel,
  streamPhaseElapsed,
  streamTurnElapsedSeconds,
  streamToolElapsedText,
  streamIdleTimeoutMs,
  thinkingVisible,
  thinkingText,
  startStreaming,
  resetStreamForRouterReplay,
  resetLiveTurnState: resetStreamLiveTurnState,
  resetStreamIdleTimer,
  setStreamActivity,
  isToolGroupOpen,
  toggleToolGroup,
  isToolItemOpen,
  toggleToolItem,
  cleanup: cleanupStream,
  assertLiveParity,
  useReducer: foldLiveTurnMode,
  foldedTurn,
  appendInterruptFrame,
  ensureInterruptBubble,
} = chatStream
// ── 本轮小结：发送 → 首字 / 首个工具 / done 的真实时间轴 ──
// 与上面「首 token」条不同：这里从事件流取 thinking/text_delta 的**第一帧**，
// 并同时记录工具次数与 usage 帧的真实 token/计价；取不到就保持 null。
const turnMetricsRecorder = createTurnMetricsRecorder()
// ── 首 token（客户端实测：发送 → 首个可见输出；含网关排队/编排开销）──
const ttftStartMs = ref(0)
const lastTtftMs = ref<number | null>(null)
watch(streamHasVisibleOutput, (visible) => {
  if (visible && ttftStartMs.value > 0) {
    lastTtftMs.value = Math.round(performance.now() - ttftStartMs.value)
    ttftStartMs.value = 0
  }
})
// 长时间等待时补一句「为什么慢 / 我能做什么」。秒数复用回合时钟（单一事实源），
// 不另起计时器 —— 两个计时器迟早会互相矛盾（本仓在阶段耗时上已经踩过）。
const waitingSerialHintText = computed(() => waitingSerialHint({
  streaming: isStreaming.value,
  hasVisibleOutput: streamHasVisibleOutput.value,
  elapsedSec: streamTurnElapsedSeconds.value,
  translate: (key, params) => t(key, params),
}))
// 实时轮工具耗时：把共享流格式化器绑定到 liveToolElapsedText（归一化整秒），
// 供活动时间线 / 折叠时间线的 tool-elapsed-text 使用。
const liveToolElapsed = (call: { toolId: string }): string =>
  liveToolElapsedText(call, streamToolElapsedText)
const chatAttachments = useChatAttachments()
const {
  pendingAttachments,
  attachmentWorkBusy,
  onFileInputChange,
  addAttachments,
  removeAttachment,
  retryAttachment,
  hasPendingAttachmentWork,
  prepareAttachmentsForSend,
} = chatAttachments

const composerSelectionStart = ref(0)
const contextRefs = useContextRefs()
useChatDraftPersistence({
  sessionKey,
  inputText,
  references: contextRefs,
  attachments: pendingAttachments,
  selectionStart: composerSelectionStart,
  validateReferences: refs => validateReferencesWithRpc(rpc, refs, {
    workspaceId: activeWorkspace.value?.id,
    sessionKey: sessionKey.value,
  }),
})

function openReferenceManager(category: ReferenceCategory) {
  rememberComposerReturn({
    fullPath: router.currentRoute.value.fullPath,
    selectionStart: composerSelectionStart.value,
  })
  const path = category === 'mcp'
    ? '/mcp'
    : category === 'plugin'
      ? '/plugins'
      : category === 'artifact'
        ? '/artifacts'
        : '/skills'
  void router.push(path)
}

function exploreReferenceCatalog(category: ReferenceCategory) {
  rememberComposerReturn({
    fullPath: router.currentRoute.value.fullPath,
    selectionStart: composerSelectionStart.value,
  })
  void router.push(category === 'skill' ? '/skills?tab=community' : '/skills')
}

function restoreComposerAfterManagement() {
  const restored = consumeComposerReturn(router.currentRoute.value.fullPath)
  if (!restored) return
  composerSelectionStart.value = restored.selectionStart
  void nextTick(() => composerRef.value?.focusTextarea())
}
onActivated(restoreComposerAfterManagement)
onMounted(restoreComposerAfterManagement)

watch(
  [inputText, pendingAttachments],
  () => {
    composerRevision.value += 1
  },
  { deep: true, flush: 'sync' },
)

let sendCurrentInput: () => void = () => {}
let sendAutomaticInput: () => void = () => {}
// Late-bound: dispatchHiddenSend is created below (useChatSend) but the /meta
// slash handler (useChatSlashCommands, created earlier) needs it at call time.
let dispatchHiddenForMeta: (
  providerText: string,
  displayText: string,
  clientRequestId?: string,
  targetSessionKey?: string,
) => Promise<HiddenControlDispatchResult> = (
  _providerText,
  _displayText,
  clientRequestId = '',
  targetSessionKey = '',
) => (
  Promise.resolve({
    status: 'rejected',
    reason: 'invalid_request',
    clientRequestId,
    sessionKey: targetSessionKey || sessionKey.value,
  })
)
let dispatchPlanComposerPrompt: (prompt: string, composerText: string) => void = () => {}
let isCompactInFlightForCurrentSession: () => boolean = () => false
let isQueuedDeliveryBlocked: () => boolean = () => false
let isLiveDeliveryBlocked: () => boolean = () => true
let dispatchQueuedHiddenControl: (
  item: ChatPendingItem,
  ownerSessionKey: string,
) => Promise<ChatSendOutcome> = async () => 'not_sent'
let dispatchQueuedItem: (
  item: ChatPendingItem,
  ownerSessionKey?: string,
) => Promise<ChatSendOutcome> = async () => 'not_sent'
let handleHiddenControlDispatchResult: (result: HiddenControlDispatchResult) => void = () => {}
let discardHiddenControlOutbox: (sessionKey: string, clientRequestId: string) => boolean = () => false
let forgetHiddenControlOutbox: (sessionKey: string, clientRequestId: string) => void = () => {}
const chatPendingQueue = useChatPendingQueue({
  sessionKey,
  ownerContext: pendingQueueOwnerContext,
  inputText,
  pendingAttachments,
  pendingSessionIntent,
  isStreaming,
  isBlocked: () => (
    isCompactInFlightForCurrentSession()
    || isQueuedDeliveryBlocked()
    || isLiveDeliveryBlocked()
    || ['resolving', 'unavailable', 'removed', 'error'].includes(
      activeWorkspaceStatus.value,
    )
    || hasPendingAttachmentWork()
    || pendingQueueOwnerContext.value?.sessionKey === sessionKey.value
  ),
  autoResizeTextarea,
  sendCurrentInput: () => sendCurrentInput(),
  resetInputHistory: () => resetComposerInputHistory(),
  hasComposer: () => Boolean(composerRef.value),
  dispatchHiddenControl: (item, ownerSessionKey) =>
    dispatchQueuedHiddenControl(item, ownerSessionKey),
  onHiddenControlDispatchResult: (result) => {
    if (result.reason === 'discarded') {
      const discardPersisted = discardHiddenControlOutbox(
        result.sessionKey,
        result.clientRequestId,
      )
      if (!discardPersisted) {
        pushToast(t('chat.metaRuns.cancelNotSaved'), { tone: 'danger' })
        return false
      }
    }
    handleHiddenControlDispatchResult(result)
    return true
  },
  dispatchPendingItem: (item, ownerSessionKey) =>
    dispatchQueuedItem(item, ownerSessionKey),
})
const {
  pendingQueue,
  canQueueMore,
  busySendMode,
  maxPending,
  enqueuePendingInput,
  enqueuePendingPayload,
  enqueueRecoveredInput,
  enqueueHiddenControl,
  enqueuePendingSteerRetry,
  removePendingChip,
  beginPendingDelivery,
  settlePendingDelivery,
  clearPendingQueue,
  switchPendingQueue,
  adoptPendingQueue,
  popPendingTail,
  popAllPendingIntoComposer,
  schedulePendingDrainAfterTerminal,
  flushDeferredPendingDrain,
  cleanup: cleanupPendingQueue,
} = chatPendingQueue
watch(attachmentWorkBusy, (busy) => {
  if (!busy) flushDeferredPendingDrain()
})

// Composer 输入 / 发送控制器（C 阶段 send/input 簇）。sendCurrentInput 迟绑定缝
// 与晚声明 computed 经 getter-dep 延后读取，详见控制器文件头注释。
const {
  sendComposerText,
  applyLandingSuggestion,
  appendComposerText,
} = useChatComposerInputController(viewState, {
  getSendCurrentInput: () => sendCurrentInput,
  enqueuePendingPayload: chatPendingQueue.enqueuePendingPayload,
  schedulePendingDrainAfterTerminal,
  flushDeferredPendingDrain,
  pushToast,
  getIsCompactInFlightForCurrentSession: () => isCompactInFlightForCurrentSession(),
  getComposerSendBlockedMessage: () => composerSendBlockedMessage.value,
  getLandingSuggestionsDisabled: () => landingSuggestionsDisabled.value,
  pendingAttachments,
  isStreaming,
})

// ── 工作区交接单承接（A2）────────────────────────────────────────────────
// "引用"只把承接指令追加进输入框草稿并聚焦：发送与否仍由人决定（人保决策权）。
function applyHandoffNotice(fileName: string): void {
  const file = String(fileName || '').trim()
  if (!file) return
  appendComposerText(t('chat.handoff.insertText', { file: `handoff/${file}` }))
}

/**
 * 对话式剪辑的「引用这一段」：只把段的时间码写回输入框，发送仍由人决定。
 * 这不是自动执行 —— 用户随后补一句「把这段再收紧/换素材」，下一轮才真正重渲。
 */
function handleMediaEditReference(text: string): void {
  const value = String(text || '').trim()
  if (!value) return
  appendComposerText(value)
  focusComposer()
}

function openHandoffInEditor(fullPath: string): void {
  const path = String(fullPath || '').trim()
  if (!path) return
  const root = activeWorkspace.value?.path || ''
  void router.push({ path: '/editor', query: root ? { path, root } : { path } })
}

function restoreMetaLaunchDraft(launchText: string, targetSessionKey: string): void {
  const restored = String(launchText || '').trim()
  const target = String(targetSessionKey || '').trim()
  if (!restored || !target) return
  if (target !== sessionKey.value) {
    if (!persistDeferredMetaDraft({ sessionKey: target, launchText: restored })) {
      pushToast(t('chat.metaRuns.couldNotRunSkill', { skill: restored.split(/\s+/, 3)[1] || 'MetaSkill' }), {
        tone: 'danger',
      })
    }
    return
  }

  const currentDraft = inputText.value.trim()
  if (!currentDraft) {
    inputText.value = restored
    autoResizeTextarea()
    nextTick(() => composerRef.value?.focusTextarea())
    return
  }
  if (currentDraft === restored) return
  if (!enqueueRecoveredInput(restored)) {
    // Preserve the newer composer verbatim. A durable deferred copy is safer
    // than concatenating two independently sendable requests into one turn.
    persistDeferredMetaDraft({ sessionKey: target, launchText: restored })
  }
}

function restoreDeferredMetaDrafts(
  targetSessionKey: string,
  skipLaunchTexts: ReadonlySet<string> = new Set(),
): void {
  if (sessionKey.value !== targetSessionKey) return
  for (const launchText of takeDeferredMetaDrafts(targetSessionKey)) {
    if (skipLaunchTexts.has(launchText)) continue
    restoreMetaLaunchDraft(launchText, targetSessionKey)
  }
}

const chatCompaction = useChatCompaction({
  sessionKey,
  schedulePendingDrainAfterTerminal,
  popAllPendingIntoComposer,
})
const {
  compactStatus,
  getCompactionPlacement,
  setCompactInFlight,
  hideCompactStatus,
  showCompactStatus,
  showCompactionToast,
  cleanup: cleanupCompaction,
} = chatCompaction
isCompactInFlightForCurrentSession = chatCompaction.isCompactInFlightForCurrentSession

// 手动压缩（B2）：调用 context.compact（LLM 语义摘要优先、确定性回退）。
// 服务端推送 session.event.compaction started/completed 事件由事件处理器接管 UI 行；
// 网络失败无事件时手动释放 in-flight，避免按钮永久禁用。
async function requestManualCompact() {
  if (compactInFlight.value || !sessionKey.value) return
  if (chatCompaction.isCompactInFlightForCurrentSession()) return
  compactInFlight.value = true
  chatCompaction.setCompactInFlight(true, sessionKey.value)
  try {
    await rpc.call<{ compacted?: boolean; mode?: string }>('context.compact', {
      sessionKey: sessionKey.value,
    })
  } catch (e) {
    chatCompaction.setCompactInFlight(false)
    // 用户点了“压缩上下文”就必须知道没成功：否则按钮闪一下就恢复，像什么都没发生。
    pushToast(
      `上下文压缩失败：${e instanceof Error ? e.message : String(e)}。请稍后重试；当前对话未受影响。`,
      { tone: 'danger' },
    )
  } finally {
    compactInFlight.value = false
  }
}

/** `context.rollback`：回滚到最近一次预压缩快照（`/compact undo`）。 */
async function requestContextRollback() {
  if (!sessionKey.value) return
  try {
    const res = await rpc.call<{ rolled_back?: boolean; message?: string; error?: string }>('context.rollback', {
      sessionKey: sessionKey.value,
    })
    if (res?.rolled_back !== true) {
      pushToast(`上下文回滚失败：${res?.error || res?.message || '无可用快照'}`, { tone: 'danger' })
      return
    }
    pushToast('已回滚到最近一次预压缩快照，请重新加载对话查看结果。', { tone: 'ok' })
  } catch (e) {
    pushToast(`上下文回滚失败：${e instanceof Error ? e.message : String(e)}`, { tone: 'danger' })
  }
}

// Standalone compaction has no assistant turn to own it. Anchor its lifecycle
// in the transcript at first observation and update that same row by id, so a
// later user turn cannot make the maintenance boundary drift down the page.
watch(compactStatus, (status) => {
  const compactionId = String(status.compactionId || '').trim()
  if (!status.visible || !compactionId) return
  const maintenance: ChatMaintenanceEvent = {
    kind: 'context_compaction',
    compactionId,
    source: status.source || 'manual',
    state: transcriptCompactionState(status.status),
    durability: status.durability || '',
    ...(status.detail ? { detail: status.detail } : {}),
  }
  const index = messages.value.findIndex(message => (
    message.role === 'maintenance'
    && message.maintenance?.kind === 'context_compaction'
    && message.maintenance.compactionId === compactionId
  ))
  if (index >= 0) {
    const previous = messages.value[index]!
    messages.value.splice(index, 1, { ...previous, maintenance })
    return
  }
  messages.value.push({
    role: 'maintenance',
    text: '',
    ts: Date.now(),
    clientId: `live-maintenance:context-compaction:${compactionId}`,
    maintenance,
  })
}, { flush: 'sync' })

const chatUsageWidget = useChatUsageWidget({
  rpc,
  readCallOptions: optionalSessionRpcCallOptions,
  sessionKey,
  tokenVizEnabled: () => appStore.features.tokenViz,
})
const {
  usageAccum,
  usageModel,
  contextStatus,
  contextWarning,
  resetSavingsPopupCooldown,
  saveWidgetState,
  restoreWidgetState,
  loadCurrentSessionUsage,
} = chatUsageWidget

/** 输入框窗口胶囊：写入会话级 contextWindow，再用 usage.status 复读确认。 */
const contextWindowBusy = ref(false)
async function activateContextWindow(tokens: number) {
  const key = sessionKey.value
  if (!key || !Number.isFinite(tokens) || tokens <= 0 || contextWindowBusy.value) return
  contextWindowBusy.value = true
  try {
    await patchReasoningSettings(key, { contextWindow: Math.floor(tokens) })
    await loadCurrentSessionUsage()
    const label = tokens >= 1_000_000
      ? `${Math.round(tokens / 100_000) / 10}M`
      : `${Math.round(tokens / 1000)}k`
    pushToast(t('chat.contextMeter.activateDone', { window: label }), { tone: 'ok' })
  } catch (err) {
    pushToast(t('chat.contextMeter.activateFailed', {
      error: err instanceof Error ? err.message : String(err),
    }), { tone: 'danger' })
  } finally {
    contextWindowBusy.value = false
  }
}

/**
 * 底部计量条：token 来自 `session.event.usage` 帧的实时累加（每次真实 LLM 调用
 * 一条），轮次按本会话已完成的回答数计。
 *
 * 为什么不再用 `usage.status`：Rust 台账按 `usage_events.session` 过滤，而绝大多数
 * 事件写入时 session 是空串（实测 10434 行中 6982 行 session=''），任何会话查出来
 * 都是 0；`cache.status` 的 prefix 计数在默认路径上也全为 0。两个 0 拼在一起就是
 * 用户看到的「假仪表」。缓存命中率只在真的观测到 cached>0 时才显示。
 */
const sessionUsage = computed(() => {
  const input = Number(usageAccum.value.input || 0)
  const output = Number(usageAccum.value.output || 0)
  const cached = Number(usageAccum.value.cacheRead || 0)
  const turns = (messages.value as ChatMessage[]).filter(
    (m) => m.role === 'assistant' && String(m.text || '').trim().length > 0,
  ).length
  return {
    input,
    output,
    cached,
    turns,
    total: input + output,
    // 与用量页同源：复用 `cacheHitRate`，避免两处各自算一遍分子分母。
    //
    // 【2026-11-08 修】原公式写死 `cached / (input + cached)`，那是**旧台账**语义
    // （当时 prompt_tokens 只记 miss）。DeepSeek/OpenAI 的 prompt_tokens 已包含
    // cache_read，写死旧公式会把真实 97% 显示成 49%（实测同轮 prompt=59908 /
    // cache=58240 → 97.2% 被算成 49.3%）。判据与推导见 useUsageTotals.cacheHitRate。
    //
    // ⚠️【2026-10-29】这个百分比是**服务商侧前缀缓存**的命中率（usage 帧里 provider 回报的
    // cache_read）。智能中枢那张「三层语义缓存」卡片走的是 `cache.status`，量的是**本地**
    // T0/T1/T2 命中 —— 两套完全不同的东西。真机审计把两者当成"同一指标两个数字"报了
    // 一条口径不一致，其实不是 bug。处置是**把文案改名**（页脚 →「服务商缓存命中」），
    // 而不是把数字对齐：强行统一等于伪造一个两个子系统都没有的值。
    cacheHitPct: cacheHitRate(input, cached),
  }
})

const chatFeatureToggles = useChatFeatureToggles({
  rpc,
  readCallOptions: optionalSessionRpcCallOptions,
  setGlobalElevatedMode,
  loadCurrentSessionUsage,
})
const {
  routerSlots,
  routerModels,
  routerEnabled,
  modelRoutingMode,
  modelRoutingSettingsBusy,
  routerVisualEffectsEnabled,
  routerVisualMode,
  codingModeEnabled,
  codingModeSettingsBusy,
  routerTierConfigs,
  loadFeatureToggles,
  setModelRoutingMode,
  setCodingModeEnabled,
  bindFeatureRefresh,
} = chatFeatureToggles
isQueuedDeliveryBlocked = () => (
  modelRoutingSettingsBusy.value
  && hasSendableModelInputImageAttachment(pendingQueue.value[0]?.attachments || [])
)
watch(
  [modelRoutingMode, modelRoutingSettingsBusy],
  ([mode, busy], [previousMode, wasBusy]) => {
    const routingUnblocked = (
      ((previousMode === 'llm_ensemble' || previousMode === 'bloom_ensemble')
        && mode !== 'llm_ensemble' && mode !== 'bloom_ensemble')
      || (wasBusy && !busy)
    )
    if (!routingUnblocked || pendingQueue.value.length === 0) return
    schedulePendingDrainAfterTerminal()
    flushDeferredPendingDrain()
  },
)

const chatRouterDecisionRuntime = useChatRouterDecisionRuntime({
  messages,
  sessionKey,
  isStreaming,
  autoScroll,
  modelRoutingMode,
  streamBubble,
  streamHasVisibleOutput,
  startStreaming,
  resetStreamForRouterReplay,
  resetStreamIdleTimer,
  setStreamActivity,
  scrollToBottom,
})
const {
  pendingDecision,
  handleRouterControlReplay,
  queueRouterDecision,
  appendEnsembleProgress,
  markEnsembleHandoff,
  flushPendingRouterDecision,
  clearPendingRouterDecision,
} = chatRouterDecisionRuntime

// Gate the live answer's reveal to a [MIN,MAX] window so the model-router panel
// decides (and animates) first, then the answer follows. Self-cleans via the
// composable's onScopeDispose.
const { answerRevealOpen, revealNow } = useChatAnswerReveal({
  isStreaming,
  routerEnabled,
  routerVisualEffectsEnabled,
  routerDecided: () => pendingDecision.value,
})

const chatSessionRoute = useChatSessionRoute(sessionKey)
const {
  route,
  createSessionKey,
  draftAgentId,
  goToDraft,
  hasLegacyNewChatQuery,
  isDraftRoute,
  persistSession,
  readProjectFromUrl,
  readSessionFromUrl,
  resolveInitialSession,
} = chatSessionRoute

let switchToPlanSession: (key: string) => void | Promise<unknown> = () => {}
let planMutationAccepted: () => void = () => {}
const chatPlans = useChatPlans({
  rpc,
  sessionKey,
  currentEpoch,
  isStreaming,
  inputText,
  createSessionKey,
  agentId: () => agentIdFromSessionKey(sessionKey.value),
  switchToSession: key => switchToPlanSession(key),
  focusComposer: () => composerRef.value?.focusTextarea(),
  notifyError: message => pushToast(
    planActionErrorLabel(message),
    { tone: 'danger', duration: 8000 },
  ),
  onMutationAccepted: () => planMutationAccepted(),
  isDraft: () => isDraftRoute() && pendingSessionIntent.value === 'new_chat',
})
// M2-C4：护栏 escalation「需要确认」事件流（同一会话内一条 pending 卡 + 队列）。
const chatEscalations = useChatEscalations({
  rpc,
  sessionKey,
  notifyError: message => pushToast(message, { tone: 'danger', duration: 8000 }),
})
const {
  collaboration,
  initialCollaborationMode,
  currentPlan,
  currentPlanRevisionId,
  activePlanRun,
  modeBusy: planModeBusy,
  modeAppliesNextTurn: planModeAppliesNextTurn,
  pendingAction: planActionPending,
  replanTarget,
  replanActive,
  stepEditAdd: planStepEditAdd,
  stepEditRemove: planStepEditRemove,
  stepEditUpdate: planStepEditUpdate,
} = chatPlans

const renderSourceMessages = computed(() => messages.value)
const chatRenderedMessages = useChatRenderedMessages({
  messages: renderSourceMessages,
  interruptState,
  sessionKey,
  routerSlots,
  routerModels,
  routerTierConfigs,
  routerVisualEffectsEnabled,
  routerVisualMode,
  modelRoutingMode,
  isStreaming,
  currentPlanRevisionId,
  renderMarkdown,
  stripGeneratedArtifactMarkers,
  stripTimePrefix,
  isSubagentCompletionMessage,
})
const { renderedMessages, routerDecisionCells } = chatRenderedMessages

/**
 * 「本轮小结」只挂在最后一条 assistant 上；若它之后还有用户/错误/系统行，
 * 说明这一轮尚未收口或已经失败，不把上一轮的旧小结留在屏上。
 */
const lastAssistantIndex = computed(() => {
  const list = forkTransition.value?.previewMessages || renderedMessages.value
  for (let i = list.length - 1; i >= 0; i -= 1) {
    const displayRole = list[i]?.displayRole
    if (displayRole === 'assistant') return i
    if (displayRole === 'user' || displayRole === 'error' || displayRole === 'system') return -1
  }
  return -1
})

/**
 * Pre-decision router-strip placeholder. It holds the strip's slot for the short
 * window before the first router_decision / ensemble_progress lands, so the live
 * ensemble strip appears from the very start of the turn rather than popping in.
 */
const routerStripReserve = computed<ChatRenderedMessage | null>(() => {
  if (!isStreaming.value || !routerEnabled.value || !routerVisualEffectsEnabled.value) return null
  const rendered = renderedMessages.value
  const liveTurnKey = [...rendered]
    .reverse()
    .find(message => message.displayRole === 'user')
    ?.turnKey
  for (let i = rendered.length - 1; i >= 0; i--) {
    const msg = rendered[i]
    if (msg.isRouterStrip && (!liveTurnKey || msg.turnKey === liveTurnKey)) return null
    if (msg.displayRole === 'user' && msg.turnKey !== liveTurnKey) break
  }
  if (modelRoutingMode.value === 'llm_ensemble' || modelRoutingMode.value === 'bloom_ensemble') {
    return {
      id: 'router-strip-reserve',
      role: 'router',
      displayRole: 'router',
      roleLabel: 'Router',
      text: '',
      timeStr: '',
      showHeader: false,
      isRouterStrip: true,
      routerState: 'pending',
      routerSource: modelRoutingMode.value,
      routerStatic: false,
      routerPanel: 'llm-ensemble',
      routerMode: modelRoutingMode.value,
      gridCells: [],
      winnerIdx: -1,
    }
  }

  const cells = routerDecisionCells({ tier: '', model: '' })
  if (cells.length <= 1) return null
  return {
    id: 'router-strip-reserve',
    role: 'router',
    displayRole: 'router',
    roleLabel: 'Router',
    text: '',
    timeStr: '',
    showHeader: false,
    isRouterStrip: true,
    routerState: 'pending',
    routerSource: 'none',
    routerStatic: false,
    routerPanel: routerVisualMode.value === 'legacy_grid' ? 'legacy-grid' : 'real-candidates',
    gridCells: cells,
    winnerIdx: -1,
  }
})

const aiGeneratedLabel = computed(() => t('chat.aiGeneratedLabel'))

const chatShareExport = useChatShareExport({
  threadRef,
  title: shareTitle,
  aiGeneratedLabel: () => aiGeneratedLabel.value,
})

const preserveHistoryLiveTail = computed(() =>
  isStreaming.value || ['queued', 'running', 'approval_pending'].includes(runStatus.value.status),
)

const chatHistory = useChatHistory({
  rpc,
  sessionKey,
  messages,
  threadRef,
  lastHeaderRole,
  lastHeaderDay,
  preserveLiveTail: preserveHistoryLiveTail,
  autoScroll,
  stripTimePrefix,
  scrollToBottom,
})
const {
  historySessionKey,
  historyState,
  lastHistoryFailure,
  loadHistory,
  loadEarlierHistory,
  retryHistory: retryHistoryRequest,
  scheduleHistorySync,
  cancelAnchorStabilization,
  cancelActiveHistory,
  cleanup: cleanupHistory,
} = chatHistory

const messageListRef = ref<{ scrollToIndex: (index: number) => void } | null>(null)
const highlightedMessageId = ref('')
let messageTargetGeneration = 0
let messageTargetTimer: ReturnType<typeof setTimeout> | null = null

async function revealMessageTarget(target: string) {
  const generation = ++messageTargetGeneration
  const index = await ensureMessageTargetLoaded({
    target,
    messages: () => renderedMessages.value,
    hasMore: () => historyState.value.hasMore,
    loadEarlier: async () => { await loadEarlierHistory() },
  })
  if (generation !== messageTargetGeneration || route.query.messageId !== target) return
  if (index < 0) {
    console.warn('[ChatView] message target not found after history recovery', target)
    return
  }
  cancelAnchorStabilization()
  messageListRef.value?.scrollToIndex(index)
  highlightedMessageId.value = target
  await nextTick()
  if (messageTargetTimer) clearTimeout(messageTargetTimer)
  messageTargetTimer = setTimeout(() => {
    if (generation === messageTargetGeneration) highlightedMessageId.value = ''
  }, 1600)
}

watch(
  () => [route.query.messageId, historyState.value.initialLoadStatus, sessionKey.value] as const,
  ([rawTarget, status]) => {
    const target = Array.isArray(rawTarget) ? rawTarget[0] : rawTarget
    if (!target) {
      messageTargetGeneration += 1
      highlightedMessageId.value = ''
      return
    }
    if (status === 'ready') void revealMessageTarget(target)
  },
  { immediate: true },
)
onUnmounted(() => {
  messageTargetGeneration += 1
  if (messageTargetTimer) clearTimeout(messageTargetTimer)
})

planMutationAccepted = () => scheduleHistorySync()

// The durable artifact index fills gaps left by the bounded/compacted message
// history. History and the in-flight ArtifactEvent stream remain live fallback
// sources for mixed-version gateways and list-refresh races.
const chatSessionArtifacts = useSessionArtifacts({
  rpc,
  sessionKey,
  messages,
  streamArtifacts,
})
const {
  artifacts: sessionArtifacts,
  load: loadSessionArtifacts,
  loadAfterReconnect: loadSessionArtifactsAfterReconnect,
  reset: resetSessionArtifacts,
  cleanup: cleanupSessionArtifacts,
} = chatSessionArtifacts

const voiceInput = useVoiceInput()
const {
  voiceBusy,
  voiceRecording,
  toggleVoiceInput,
  cleanup: cleanupVoiceInput,
} = voiceInput

// Gate the composer mic button on real transcription readiness. onboarding.status
// resolves whether audio is enabled AND an ElevenLabs key is present server-side
// (including env-var keys the browser can't see), so audioConfigured is a true
// "voice will work" signal — this keeps the button from being clicked into a
// guaranteed failure. It's the same snapshot the empty-state chips read.
const voiceCapability = useRpcCall<{ audioConfigured?: boolean }>(
  'onboarding.status',
  undefined,
  { callOptions: optionalSessionRpcCallOptions },
)
const voiceReady = computed(() => voiceCapability.data.value?.audioConfigured === true)

const chatMessageActions = useChatMessageActions({
  messages,
  inputText,
  isStreaming,
  sanitizeCopyText,
  stripTimePrefix,
  autoResizeTextarea,
  sendCurrentInput: () => sendCurrentInput(),
  focusComposer: () => composerRef.value?.focusTextarea(),
  pendingForkBeforeMessageId,
  aiGeneratedLabel: () => aiGeneratedLabel.value,
  canDeliver: () => !composerSendBlockedMessage.value,
  notifyDeliveryBlocked: () => {
    if (liveSendBlockedReason.value) {
      pushToast(liveSendBlockedReason.value, { tone: 'info' })
    }
  },
  notifyMessagePending: () => pushToast(t('chat.toast.messageStillSaving'), { tone: 'info' }),
  notifyEditBlocked: () => pushToast(t('chat.pending.editWhileStreaming'), { tone: 'info' }),
})
const {
  copyMessage,
  regenerateMessage,
  editMessage,
} = chatMessageActions

let applyPendingUserInputSnapshot: typeof chatPlans.applyBootstrap = () => {}
// `chatApprovals` 在下方才创建，订阅选项里只能先挂一个转发壳。
let reappendLiveInterrupts: () => void = () => {}
const chatSessionSubscription = useChatSessionSubscription({
  rpc,
  sessionKey,
  lastStreamSeq,
  runStatus,
  isStreaming,
  hasActiveInterrupt: computed(() =>
    Array.from(interruptState.value.values()).some(state => !state.resolution)),
  activeStreamTaskId,
  activeTaskGroups,
  sessionRunStatus,
  startStreaming,
  loadHistory,
  resetStreamIdleTimer,
  resetStreamLiveTurnState,
  reappendInterruptFrames: () => reappendLiveInterrupts(),
  onLiveSnapshot: snapshot => restoreLiveTurnSnapshot(snapshot),
  onAuthoritativeIdle: () => {
    if (pendingQueueOwnerContext.value?.sessionKey !== sessionKey.value) {
      activeRunModeLock.value = null
    }
    const taskId = activeStreamTaskId.value
    if (
      taskId
      && taskId !== PENDING_STREAM_TASK_ID
      && taskId !== STOPPED_STREAM_TASK_ID
    ) {
      schedulePendingDrainAfterTerminal()
    }
  },
  onRunModeLock: lock => {
    if (lock.locked === false) return
    if (isRecognizedSandboxRunMode(lock.runMode)) {
      activeRunModeLock.value = normalizeSandboxRunMode(lock.runMode)
    } else if (activeRunModeLock.value === null) {
      activeRunModeLock.value = globalRunMode.value
    }
  },
  beginSessionMetadataResolution: key =>
    pendingSessionIntent.value === 'new_chat'
      ? -1
      : activeProjectWorkspace.beginSessionResolution(key),
  onSessionMetadata: (key, generation, metadata) => {
    if (generation < 0) return
    if (!activeProjectWorkspace.applySessionSnapshot(key, generation, metadata)) return
    // 多根回填：只认当前会话的元数据，过期快照不得覆盖新会话的附加项目。
    if (key === sessionKey.value) {
      projectRoots.applyProjectPaths(metadata.projectPaths, projectWorkspaces.workspaces.value)
      if (!metadata.projectPaths) void hydrateProjectRootsFromSessionList(key)
    }
  },
  onSessionMetadataError: (key, generation) => {
    if (generation < 0) return
    activeProjectWorkspace.failSessionResolution(key, generation)
  },
  onSnapshot: snapshot => {
    chatPlans.applyBootstrap(snapshot)
    applyPendingUserInputSnapshot(snapshot)
  },
})
const {
  subscribeSession,
  unsubscribeSession,
  cancelActiveSubscription,
} = chatSessionSubscription
applySessionRunState = chatSessionSubscription.applySessionRunState

const chatSessionBootstrap = useChatSessionBootstrap({
  sessionKey,
  loadHistory: async (context, retry) => (
    retry
      ? await retryHistoryRequest(context)
      : await loadHistory({}, context)
  ),
  subscribeSession,
  cancelHistory: cancelActiveHistory,
  cancelSubscription: cancelActiveSubscription,
  unsubscribeSession,
})
const {
  livePhase,
  startSessionBootstrap: startSessionBootstrapCoordinator,
  cancelSessionBootstrap: cancelSessionBootstrapCoordinator,
  retryHistory: retryHistoryCoordinator,
  retryLive: retryLiveCoordinator,
  handleConnectionState: handleSessionConnectionStateCoordinator,
  isSessionBootstrapCurrent,
} = chatSessionBootstrap

function holdOptionalRpcAdmission() {
  if (!releaseOptionalRpcAdmission) {
    releaseOptionalRpcAdmission = acquireSessionBootstrapAdmission()
  }
  return ++optionalRpcAdmissionGeneration
}

function releaseOptionalRpcAdmissionAfter(
  promises: readonly Promise<unknown>[],
  admissionGeneration: number,
) {
  void Promise.allSettled(promises).then(() => {
    if (admissionGeneration !== optionalRpcAdmissionGeneration) return
    releaseOptionalRpcAdmission?.()
    releaseOptionalRpcAdmission = null
  })
}

function trackSessionBootstrapAdmission<T extends {
  criticalRequestsQueued: Promise<void>
}>(run: T): T {
  const admissionGeneration = holdOptionalRpcAdmission()
  releaseOptionalRpcAdmissionAfter(
    [run.criticalRequestsQueued],
    admissionGeneration,
  )
  return run
}

let postBootstrapMetadataStarted = false
function schedulePostBootstrapMetadata(
  run: {
    generation: number
    criticalRequestsQueued: Promise<void>
  },
  key: string,
) {
  if (postBootstrapMetadataStarted) return
  void run.criticalRequestsQueued.then(() => {
    if (
      postBootstrapMetadataStarted
      || chatViewDisposed
      || sessionKey.value !== key
      || !isSessionBootstrapCurrent(run.generation, key)
    ) return
    postBootstrapMetadataStarted = true
    void refreshPostBootstrapMetadata()
    void loadFeatureToggles().then(() => {
      if (!chatViewDisposed) unsubs.push(bindFeatureRefresh(scheduleHistorySync))
    })
    loadSlashCommands()
  })
}

function startSessionBootstrap(options?: {
  includeHistory?: boolean
  force?: boolean
}) {
  const key = sessionKey.value
  const run = trackSessionBootstrapAdmission(
    startSessionBootstrapCoordinator(options),
  )
  schedulePostBootstrapMetadata(run, key)
  return run
}

function retryHistory() {
  return retryHistoryCoordinator()
}

function retryLive() {
  return retryLiveCoordinator()
}

function cancelSessionBootstrap() {
  optionalRpcAdmissionGeneration += 1
  cancelSessionBootstrapCoordinator()
}

function handleSessionConnectionState(
  state: string,
  includeHistory = true,
) {
  const run = handleSessionConnectionStateCoordinator(state, includeHistory)
  if (
    run
    && (historyState.value.initialLoadStatus === 'loading'
      || livePhase.value === 'connecting')
  ) {
    return trackSessionBootstrapAdmission(run)
  }
  return run
}

const isSessionHydrating = computed(() => livePhase.value === 'connecting')
const liveSendBlockedReason = computed<string | null>(() => {
  if (!sessionKey.value || livePhase.value === 'ready') return null
  return t(
    livePhase.value === 'degraded'
      ? 'chat.liveSendBlockedDegraded'
      : 'chat.liveSendBlockedConnecting',
  )
})
isLiveDeliveryBlocked = () => Boolean(liveSendBlockedReason.value)
watch(livePhase, (phase, previousPhase) => {
  if (
    phase !== 'ready'
    || previousPhase === 'ready'
    || pendingQueue.value.length === 0
  ) return
  schedulePendingDrainAfterTerminal()
  flushDeferredPendingDrain()
})
watch(activeWorkspaceStatus, (status, previousStatus) => {
  if (
    status !== 'ready'
    || previousStatus === 'ready'
    || pendingQueue.value.length === 0
  ) return
  schedulePendingDrainAfterTerminal()
  flushDeferredPendingDrain()
})

/** 编排（蜂群 / 专家团 / 子智能体）是否仍在跑：决定「停止」按钮是否可用。 */
const orchestrationRunningCount = ref(0)

/**
 * 产线一次发送会等到最后一个阶段回来（超时由预演算出，最长 30 分钟），
 * 这期间它和蜂群一样是「本会话正在干的活」：不给它计入忙碌，用户就能在
 * 一条产线跑过半时再按一次发送，两条产线写同一个会话。
 * 与 `orchestrationRunningCount` 同款：`line` 在下方才实例化，这里放一个
 * 由 watch 回填的 ref，避免 computed 提前引用未初始化的绑定。
 */
const lineRunningCount = ref(0)

const sessionHasActiveWork = computed(() => (
  isStreaming.value
  || activeTaskGroups.value.size > 0
  || isCompactInFlightForCurrentSession()
  || ['queued', 'running', 'approval_pending'].includes(runStatus.value.status)
  || activePlanRun.value?.status === 'queued'
  || activePlanRun.value?.status === 'running'
  // 编排跑在独立后台任务里，不能因为「对话流没在推送」就隐藏停止按钮 ——
  // 否则蜂群/专家团执行期间用户没有任何中止入口（真机反馈）。
  || orchestrationRunningCount.value > 0
  || lineRunningCount.value > 0
  || pendingQueueOwnerContext.value?.sessionKey === sessionKey.value
))
const canStop = computed(() => !isSessionHydrating.value && sessionHasActiveWork.value)
const runModeLocked = computed(
  () => isSessionHydrating.value
    || sessionHasActiveWork.value
    || activeRunModeLock.value !== null,
)

watch(sessionHasActiveWork, active => {
  if (active && activeRunModeLock.value === null) {
    activeRunModeLock.value = globalRunMode.value
  } else if (!active && !isSessionHydrating.value) {
    activeRunModeLock.value = null
  }
}, { flush: 'sync' })

watch(sessionKey, () => {
  activeRunModeLock.value = null
})

const chatSessionRuntime = useChatSessionRuntime({
  sessionKey,
  messages,
  pendingSessionIntent,
  routerDecisionPending: pendingDecision,
  currentEpoch,
  lastStreamSeq,
  activeTaskGroups,
  aborted,
  lastHeaderRole,
  lastHeaderDay,
  usageAccum,
  usageModel,
  createSessionKey,
  persistSession,
  cancelSessionBootstrap: () => {
    // Retire draft-project work on the old socket before the next session's
    // coordinator can start, so its abort/reconnect cannot tear down B.
    draftProjectHydration.invalidate()
    cancelActiveProjectValidation()
    cancelSessionBootstrap()
  },
  startSessionBootstrap,
  loadCurrentSessionUsage,
  applySessionRunState,
  setCompactInFlight,
  hideCompactStatus,
  clearPendingQueue,
  switchPendingQueue,
  adoptPendingQueue,
  resetSavingsPopupCooldown,
  restoreWidgetState,
  resetStreamLiveTurnState,
  resetDraftComposer: () => {
    inputText.value = ''
    pendingAttachments.value = []
    resetComposerInputHistory()
    autoResizeTextarea()
  },
})
const {
  resetCurrentSessionAfterSlash,
  startDraftSession,
  switchToSession: switchRuntimeToSession,
  adoptResponseSession,
  rebindDraftSession,
} = chatSessionRuntime
const {
  cancelActiveProjectValidation,
  openProjectPicker,
  chooseProjectPath,
  closeProjectDraft,
  validateActiveProjectBeforeSend,
  workspaceGateOpen,
  allowDefaultWorkspaceForSend,
  consumeDraftPrefill,
  syncDraftProjectFromRoute,
  enterDraft,
} = useChatProjectController(viewState, {
  rpc,
  confirm,
  projectWorkspaces,
  activeProjectWorkspace,
  freshTaskDraft,
  draftProjectHydration,
  chatSessionRoute,
  chatSessionSubscription,
  chatSessionRuntime,
  isStreaming,
  isDesktopViewport,
  setProvisionalDraftUsed: (value: boolean) => { provisionalDraftUsed = value },
})
switchToPlanSession = switchToSession

// 拖拽 / 剪贴板 控制器：onChatDragEnter/Over/Leave/Drop 经模板 @drag 绑定，
// onDocumentPaste 经 onMounted 内 useDocumentEvent('paste', …) 注册。
const {
  onChatDragEnter,
  onChatDragOver,
  onChatDragLeave,
  onChatDrop,
  onDocumentPaste,
} = useChatDragClipboardController(viewState, {
  replanActive,
  addAttachments,
})

// 执行坞（plan-run dock）控制器：clearExecutionDockHideTimer 在 onUnmounted 清理时调用，
// syncExecutionDockRun 在 activePlanRun 变化 watch 中调用。
const {
  clearExecutionDockHideTimer,
  syncExecutionDockRun,
} = useChatExecutionDockController(viewState, {
  activePlanRun,
})

async function switchToSession(nextSessionKey: string) {
  if (nextSessionKey !== sessionKey.value) {
    activeProjectWorkspace.beginSessionResolution(nextSessionKey)
  }
  const outcome = await switchRuntimeToSession(nextSessionKey)
  if (outcome?.authoritative) {
    await handleAuthoritativeSessionSubscription(nextSessionKey)
  }
  return outcome
}

const metaSkillSetup = useMetaSkillSetup({
  rpc,
  currentSessionKey: sessionKey,
  dispatchHidden: (providerText: string, displayText: string, clientRequestId?: string) => (
    dispatchHiddenForMeta(providerText, displayText, clientRequestId)
  ),
  autoRestore: false,
  restoreDraft: restoreMetaLaunchDraft,
  discardDraft: async (draftSessionKey: string, clientRequestId: string) => {
    const result = await rpc.call<MetaDraftDiscardResponse>('meta.drafts.discard', {
      sessionKey: draftSessionKey,
      clientRequestId,
    })
    if (result?.accepted === true) {
      forgetHiddenControlOutbox(draftSessionKey, clientRequestId)
      return 'accepted'
    }
    if (result?.discarded !== true) return 'unconfirmed'
    // Only after the server confirms atomic discard may the setup flow restore
    // plain composer text. Remove the matching browser hidden-control copy too,
    // otherwise a later session restore could replay the old stable id beside
    // the newly restored composer request.
    forgetHiddenControlOutbox(draftSessionKey, clientRequestId)
    return 'discarded'
  },
  onDraftAlreadyAccepted: () => {
    pushToast(t('chat.metaRuns.cancelAlreadyAccepted'), { tone: 'info', duration: 7000 })
  },
  forgetHiddenControl: (draftSessionKey: string, clientRequestId: string) => {
    forgetHiddenControlOutbox(draftSessionKey, clientRequestId)
  },
})
const {
  setupState,
  requestSetup: requestMetaSetup,
  confirmSetup,
  beginProviderHandoff,
  cancelProviderHandoff,
  retrySetup,
  cancelSetup,
  restoreSetupJob: restoreMetaSetupJob,
  handleHiddenDispatchResult,
} = metaSkillSetup
handleHiddenControlDispatchResult = handleHiddenDispatchResult

// MetaSkill 提供商设置导航控制器（C 阶段抽出）。
const { openMetaSetupProviderSettings } = useChatMetaController(viewState, {
  setupState,
  beginProviderHandoff,
  cancelProviderHandoff,
  persistSession,
  route,
})

// 清空对话的唯一前端收敛点：斜杠命令与侧栏菜单（经 LOCAL_SESSION_RESET_EVENT）
// 走同一条路径，否则两条入口清出来的界面会不一致。
function resetSessionView() {
  resetCurrentSessionAfterSlash()
  resetSessionArtifacts()
  chatPlans.reset()
}

const chatSlashCommands = useChatSlashCommands({
  rpc,
  catalogCallOptions: optionalSessionRpcCallOptions,
  inputText,
  sessionKey,
  autoResizeTextarea,
  newSession: () => {
    freshTaskDraft.requestFreshTask('main')
    goToDraft({ agentId: 'main' })
  },
  resetCurrentSession: resetSessionView,
  setCompactInFlight,
  showCompactStatus,
  showCompactionToast,
  notify: (message: string) => pushToast(message, { duration: 6000 }),
  dispatchHidden: (
    providerText: string,
    displayText: string,
    clientRequestId?: string,
    targetSessionKey?: string,
  ) => dispatchHiddenForMeta(
    providerText,
    displayText,
    clientRequestId,
    targetSessionKey,
  ),
  restoreDraft: restoreMetaLaunchDraft,
  requestMetaSetup,
  dispatchPlanPrompt: (prompt: string, composerText: string) => {
    dispatchPlanComposerPrompt(prompt, composerText)
  },
  activatePlanMode: () => chatPlans.setMode('plan'),
  planModeAvailable: () => planUiAvailable.value,
  codingModeEnabled,
  setCodingModeEnabled,
})
const {
  slashOpen,
  slashIdx,
  filteredSlashCmds,
  loadSlashCommands,
  handleSlashInput,
  closeSlashMenu,
  completeSlashCmd,
  activateSlashCmd,
  executeSlashCommand,
  restoreDurableMetaDrafts: restoreServerMetaDrafts,
} = chatSlashCommands

/* ── 输入框「+」菜单的执行端 ─────────────────────────────────────────
 * 菜单只负责发意图，具体动作在这里接真实能力：
 *   命令 → 把输入框置为 `/` 并打开斜杠命令清单（与手输 `/` 完全同一条路径）；
 *   我的产物 / 工作区文件 → 打开右侧栏对应标签；
 *   技能 / 插件 → 进入对应管理页，可真实启停。
 */
type ChatSidebarTab = 'context' | 'files' | 'changes' | 'evidence' | 'subagents' | 'artifacts'

const sidebarFocus = ref<{ tab: ChatSidebarTab; seq: number }>({
  tab: 'context',
  seq: 0,
})
const sidebarSubagentFocus = ref('')

function focusSidebarTab(tab: ChatSidebarTab) {
  // 同一右槽单面板：先收起工作台，再打开检查器，避免两列同时存在。
  if (workbenchStore.expanded) workbenchStore.setExpanded(false)
  sidebarFocus.value = { tab, seq: sidebarFocus.value.seq + 1 }
  rightSidebarOpen.value = true
}

/** 消息流里的子智能体卡 → 右栏第 5 轴；空 key 只打开列表，不做过滤。 */
function openSubagentInSidebar(payload: { key: string }) {
  sidebarSubagentFocus.value = payload?.key || ''
  focusSidebarTab('subagents')
}

function openComposerCommands() {
  const current = inputText.value
  if (!current.startsWith('/')) {
    inputText.value = current.trim() ? `/${current}` : '/'
  }
  handleSlashInput()
  expandComposer()
  void nextTick(() => composerRef.value?.focusTextarea())
}

const chatComposerShortcuts = useChatComposerShortcuts({
  inputText,
  composing,
  messages,
  pendingQueue,
  canQueueMore,
  slashOpen,
  slashIdx,
  filteredSlashCmds,
  isStreaming,
  autoResizeTextarea,
  handleSlashInput,
  closeSlashMenu,
  completeSlashCmd,
  activateSlashCmd,
  popPendingTail,
  enqueuePendingInput,
  sendCurrentInput: () => sendCurrentInput(),
})
const {
  onTextareaBeforeInput,
  onTextareaInput,
  onTextareaKeydown,
} = chatComposerShortcuts
resetComposerInputHistory = chatComposerShortcuts.resetInputHistory

// 推理等级（reasoning effort）：输入框拖动条的唯一状态源。
// 档位既写本地（新会话默认值），也写服务端 `session.thinking.*`（跨设备/重装可恢复）。
// 来源单独记录：用户显式选择 / 系统归一化 / 旧数据迁移 / 从未设置。
// 不再用一个布尔承担三种语义，否则归一化与旧键会让自动升档被静默关闭。
const initialEffortState = (() => {
  try {
    return readComposerEffortState(localStorage)
  } catch (error) {
    console.warn('[chat-view] localStorage 不可读，推理档位按默认值处理', error)
    return { level: 'normal' as EffortLevel, origin: 'unset' as const, migrated: false }
  }
})()

const composerEffort = ref<EffortLevel>(initialEffortState.level)
const composerEffortOrigin = ref<ComposerEffortOrigin>(initialEffortState.origin)
/** 只有用户显式选档才钉死档位；归一化/迁移/未设置都必须保持自动升档可用。 */
const composerEffortManual = computed(() => isManualEffortOrigin(composerEffortOrigin.value))
const COMPOSER_EFFORT_AUTO_KEY = 'chat.composer.effort.autoUpgrade'
const effortAutoUpgrade = ref((() => {
  try {
    return localStorage.getItem(COMPOSER_EFFORT_AUTO_KEY) !== 'false'
  } catch (error) {
    console.warn('[chat-view] 自动升档开关读取失败，按启用处理', error)
    return true
  }
})())
const { rows: llmProfileRows } = useLlmProfiles()
const activeModelCapability = computed(() => (
  llmProfileRows.value.find(row => row.active)?.capability ?? null
))

watch(activeModelCapability, capability => {
  if (!capability || supportsEffort(capability, 'off') || composerEffort.value !== 'off') return
  const normalized = lowestSupportedEffort(capability)
  composerEffort.value = normalized
  // 归一化是系统写入：不得据此关闭自动升档。只有本会话用户显式选过档才保留 manual。
  if (composerEffortOrigin.value !== 'user') {
    composerEffortOrigin.value = 'normalized'
    persistEffortOrigin('normalized')
  }
  persistEffortLocally(normalized)
}, { immediate: true })

function setEffortAutoUpgrade(enabled: boolean) {
  effortAutoUpgrade.value = enabled
  try {
    localStorage.setItem(COMPOSER_EFFORT_AUTO_KEY, String(enabled))
  } catch {
    // 仅本次会话生效。
  }
}

/**
 * 上一轮请求实际发出的思考参数（`model.effort.last`）。
 *
 * 用户反馈「推理档位是玩具」——根因是部分模型不在后端支持名单时被**静默跳过**。
 * 这里把真实结果拿回来展示：注入了哪个字段、值是什么，或明确说「该模型不支持」。
 */
const effortWire = ref<Record<string, unknown> | null>(null)

async function refreshEffortWire() {
  if (!rpc.supportsMethod('model.effort.last')) return
  try {
    effortWire.value = (await rpc.call('model.effort.last')) as Record<string, unknown>
  } catch {
    effortWire.value = null
  }
}

const effortWireHint = computed(() => {
  const raw = effortWire.value
  if (!raw || raw.available !== true) return ''
  // 同一回合里还有预热/摘要等辅助请求，它们会覆盖「最近一次」快照。
  // 因此优先取最近一条 `turnScoped` 记录（= 主回复那次请求）来判定档位是否真的发出。
  const recent = Array.isArray(raw.recent) ? (raw.recent as Record<string, unknown>[]) : []
  const scoped = [...recent].reverse().find((e) => e && e.turnScoped === true)
  const wire = (scoped || raw) as Record<string, unknown>
  const model = String(wire.model || '')
  if (wire.supported === false) {
    return t('chat.effort.wireUnsupported', { model })
  }
  if (wire.injected === true) {
    return t('chat.effort.wireInjected', {
      model,
      field: String(wire.field || ''),
      value: String(wire.value || ''),
    })
  }
  return t('chat.effort.wireOff', { model })
})

function persistEffortLocally(level: EffortLevel) {
  try {
    localStorage.setItem(COMPOSER_EFFORT_KEY, level)
    localStorage.removeItem(LEGACY_COMPOSER_THINKING_KEY)
  } catch {
    // 静默降级：仅本次会话有效。
  }
}

function persistEffortOrigin(origin: ComposerEffortOrigin) {
  try {
    localStorage.setItem(COMPOSER_EFFORT_ORIGIN_KEY, origin)
  } catch {
    // 静默降级：仅本次会话有效。
  }
}

/**
 * 把档位写回服务端（best-effort）。
 *
 * 为什么不在发送时顺带持久化：`chat.send` 带 `effort` 时确实会落盘，但用户
 * **只调滑块不发送**时那条路径不会触发；而滑块是「先设好再写」的控件，
 * 必须自己把状态存住，否则切会话回来档位就丢了。
 */
function pushEffortToServer(level: EffortLevel) {
  const key = sessionKey.value
  if (!key || !rpc.supportsMethod('session.thinking.set')) return
  void rpc
    .call('session.thinking.set', { sessionKey: key, effort: level })
    .catch(() => {
      // 服务端不可用不阻断 UI：本地已存，下一轮 chat.send 仍会带上 effort。
    })
}

function setComposerEffort(level: EffortLevel) {
  composerEffort.value = level
  // 只有真正拖动/点选滑块才会走到这里 —— 这是唯一可以把档位钉死为「用户手动」的入口。
  composerEffortOrigin.value = 'user'
  persistEffortLocally(level)
  persistEffortOrigin('user')
  pushEffortToServer(level)
}

/** 会话切换/恢复时以服务端档位为准（服务端没有记录则保留本地默认值）。 */
async function syncEffortFromServer() {
  const key = sessionKey.value
  if (!key || !rpc.supportsMethod('session.thinking.get')) return
  try {
    const res = await rpc.call<{ effort?: string | null }>('session.thinking.get', {
      sessionKey: key,
    })
    const serverEffort = res?.effort
    // `null/undefined` = 该会话从未设过档位：**不能**当成 off 覆盖用户偏好。
    if (!serverEffort || !isEffortLevel(serverEffort)) return
    if (serverEffort === composerEffort.value) {
      // 值一致时保留本会话的用户来源标记；仅把「未设置/旧迁移」升级为系统来源。
      if (composerEffortOrigin.value === 'unset' || composerEffortOrigin.value === 'legacy') {
        composerEffortOrigin.value = 'normalized'
        persistEffortOrigin('normalized')
      }
      return
    }
    composerEffort.value = serverEffort
    // 服务端值同样是系统来源：`chat.send` 会把自动升档后的档位写回，
    // 无法据此证明用户显式选过档，因此不能置 manual，否则又会静默关闭自动升档。
    composerEffortOrigin.value = 'normalized'
    persistEffortLocally(serverEffort)
    persistEffortOrigin('normalized')
  } catch {
    // 读取失败保持现状（离线/侧车未起都能正常对话）。
  }
}

// `immediate`：页面重开/刷新后要立刻采用服务端档位（否则滑块停在本地默认值，
// 与「上一轮实际生效的档位」不一致，用户会以为档位丢了）。
watch(sessionKey, () => {
  void syncEffortFromServer()
}, { immediate: true })

/** 二值 `thinking` 语义保留：非 off 即视为开（模式/编排仍读它）。 */
const composerThinking = computed(() => thinkingFromEffort(composerEffort.value))

// 编排简报（模式/智能体/蜂群/团队/能力）：每轮随 chat.send 上行，后端据此要求
// 主智能体先出「调度计划」再执行。用 ref + watch 回填（orchestration 在下方才定义，
// 这里不能直接依赖它的值；传 ref 给 useChatSend 即可）。
const dispatchBrief = ref<ChatDispatchBrief | null>(null)

interface InterruptedTurnCheckpoint {
  session: string
  turn: string
  round: number
  reason?: string
}

const providerNetworkState = ref<'waiting_network' | 'network_recovered' | null>(null)
const interruptedTurn = ref<InterruptedTurnCheckpoint | null>(null)
const turnResumeBusy = ref(false)

async function refreshInterruptedCheckpoint(targetSessionKey = sessionKey.value): Promise<void> {
  if (!targetSessionKey || isDraftRoute()) {
    interruptedTurn.value = null
    return
  }
  try {
    const response = await rpc.call('tasks.checkpoint.list', {}) as {
      turn_checkpoints?: Array<InterruptedTurnCheckpoint & { status?: string }>
      turn_checkpoint_error?: string | null
    }
    if (sessionKey.value !== targetSessionKey) return
    if (response.turn_checkpoint_error) {
      console.warn('Turn checkpoint list unavailable:', response.turn_checkpoint_error)
      return
    }
    interruptedTurn.value = (response.turn_checkpoints || []).find(checkpoint => (
      checkpoint.session === targetSessionKey && checkpoint.status === 'running'
    )) || null
  } catch (error) {
    console.warn('Turn checkpoint list failed:', error)
  }
}

const chatSend = useChatSend({
  rpc,
  supportsMethod: method => rpc.supportsMethod(method),
  activeSteerCapability: computed(() => {
    const task = runStatus.value.task
    return task?.steer_capability || task?.steerCapability || null
  }),
  inputText,
  messages,
  sessionKey,
  pendingQueueOwnerContext,
  busySendMode,
  modelRoutingMode,
  modelRoutingSettingsBusy,
  enableThinking: composerThinking,
  reasoningEffort: composerEffort,
  effortAutoUpgrade,
  effortManual: composerEffortManual,
  elevatedMode,
  runMode,
  pendingAttachments,
  composerRevision,
  pendingSessionIntent,
  pendingWorkspaceId,
  boundWorkspaceId,
  pendingWorkspaceIds: projectRoots.extraIds,
  dispatchBrief,
  sendBlockedReason: liveSendBlockedReason,
  validateActiveProjectBeforeSend,
  acceptPendingWorkspaceBinding: activeProjectWorkspace.acceptPendingBinding,
  initialCollaborationMode,
  pendingForkBeforeMessageId,
  materializeDraftSession: key => {
    if (!isDraftRoute()) return
    const workspaceId = pendingWorkspaceId.value
    if (workspaceId) {
      freshTaskDraft.bindMaterializedProjectTask(key, workspaceId)
    }
    persistSession(key, { source: 'chatView.draftAccepted' })
  },
  aborted,
  activeStreamTaskId,
  activeStreamSessionKey,
  autoScroll,
  stream: chatStream,
  onTurnStarted: () => {
    interruptedTurn.value = null
    turnMetricsRecorder.begin()
  },
  canStop: () => canStop.value,
  normalizeElevatedMode,
  adoptResponseSession: async (key, ownerRequestId) => {
    const sourceKey = sessionKey.value
    const workspaceId = freshTaskDraft.materializedWorkspaceBySession.value[sourceKey]
      || boundWorkspaceId.value
    if (workspaceId && key !== sourceKey) {
      freshTaskDraft.bindMaterializedProjectTask(key, workspaceId)
      freshTaskDraft.forgetMaterializedProjectTask(sourceKey)
    }
    return adoptResponseSession(key, ownerRequestId)
  },
  scheduleHistorySync,
  schedulePendingDrainAfterTerminal,
  flushDeferredPendingDrain,
  bindActiveStreamTask: taskId => bindActiveStreamTask(taskId),
  isCompactInFlightForCurrentSession,
  hasPendingAttachmentWork,
  prepareAttachmentsForSend,
  enqueuePendingInput,
  enqueuePendingPayload,
  enqueueHiddenControl,
  enqueuePendingSteerRetry,
  restoreSteerIntoComposer: text => appendComposerText(text),
  popAllPendingIntoComposer,
  executeSlashCommand,
  closeSlashMenu,
  autoResizeTextarea,
  scrollToBottom,
})
const {
  onSend: dispatchCurrentInput,
  onStop,
  sendQueuedSteer,
  sendQueuedFollowup,
  dispatchComposerPrompt,
  dispatchHiddenSend,
  dispatchQueuedHiddenSend,
  discardHiddenControl,
  forgetHiddenControl,
  flushPendingMetaDiscards,
  restoreHiddenControls,
  sendHiddenMetaPreflightConfirmation,
} = chatSend

async function resumeInterruptedCheckpoint(): Promise<void> {
  if (turnResumeBusy.value) return
  turnResumeBusy.value = true
  try {
    const outcome = await chatSend.resumeInterruptedTurn()
    if (outcome === 'accepted') {
      interruptedTurn.value = null
      providerNetworkState.value = null
      return
    }
    pushToast(t('chat.networkRecovery.resumeFailed'), { tone: 'warn', duration: 7000 })
    await refreshInterruptedCheckpoint()
  } finally {
    turnResumeBusy.value = false
  }
}

async function onSend(
  sendOptions?: Parameters<typeof dispatchCurrentInput>[0],
): Promise<void> {
  markProvisionalDraftUsed()
  ttftStartMs.value = performance.now()
  if (pendingAutoSendSessionKey.value === sessionKey.value) {
    pendingAutoSend.value = ''
    pendingAutoSendSessionKey.value = ''
  }
  await dispatchCurrentInput(sendOptions)
}
sendCurrentInput = onSend
dispatchHiddenForMeta = dispatchHiddenSend
discardHiddenControlOutbox = discardHiddenControl
forgetHiddenControlOutbox = forgetHiddenControl

async function restoreDurableMetaControls(
  targetSessionKey: string,
  prefetchedServerDrafts?: DurableMetaDraft[],
  isCurrent: () => boolean = () => true,
): Promise<void> {
  // Setup owns a matching cancellation tombstone so it can clear its recovery
  // checkpoint without ever re-entering launch. Queue-only tombstones are then
  // retried here before any server draft is considered.
  const pendingDiscardIds = new Set(
    listPendingMetaDiscards(targetSessionKey).map(item => item.clientRequestId),
  )
  await restoreMetaSetupJob(targetSessionKey)
  if (!isCurrent()) return
  const setupDiscardRequestId = setupState.value?.retryMode === 'discard'
    ? setupState.value.resumeRequestId || ''
    : ''
  const flushedDiscardIds = await flushPendingMetaDiscards(
    targetSessionKey,
    setupDiscardRequestId ? [setupDiscardRequestId] : [],
  )
  if (!isCurrent()) return
  for (const requestId of flushedDiscardIds) {
    pendingDiscardIds.add(requestId)
  }
  const serverDrafts = (prefetchedServerDrafts
    ?? await listServerMetaDrafts(rpc, { sessionKey: targetSessionKey }))
    .filter(draft => !pendingDiscardIds.has(draft.clientRequestId))
  if (!isCurrent()) return
  restoreDeferredMetaDrafts(
    targetSessionKey,
    new Set(serverDrafts.map(draft => draft.launchText)),
  )
  const activeSetupRequestId = setupState.value?.sessionKey === targetSessionKey
    ? setupState.value.resumeRequestId || setupState.value.providerHandoff?.clientRequestId || ''
    : ''
  const matchingServerDrafts = serverDrafts.filter(
    draft => draft.sessionKey === targetSessionKey,
  )
  const setupHandledRequestIds = activeSetupRequestId
    ? matchingServerDrafts
        .filter(draft => draft.clientRequestId === activeSetupRequestId)
        .map(draft => draft.clientRequestId)
    : []
  const attemptedServerRequestIds = await restoreServerMetaDrafts(
    matchingServerDrafts.filter(
      draft => draft.clientRequestId !== activeSetupRequestId,
    ),
    isCurrent,
  )
  if (!isCurrent()) return
  await restoreHiddenControls(
    targetSessionKey,
    [...setupHandledRequestIds, ...attemptedServerRequestIds],
    isCurrent,
  )
}

function flushPendingAutoSend(targetSessionKey: string): boolean {
  if (
    !pendingAutoSend.value
    || pendingAutoSendSessionKey.value !== targetSessionKey
    || sessionKey.value !== targetSessionKey
  ) {
    return false
  }
  const text = pendingAutoSend.value
  pendingAutoSend.value = ''
  pendingAutoSendSessionKey.value = ''
  // The handoff is no longer automatic once the user edits its prefill while
  // waiting for an authoritative reconnect.
  if (inputText.value !== text) return false
  sendComposerText(text)
  return true
}

async function handleAuthoritativeSessionSubscription(
  targetSessionKey: string,
  prefetchedServerDrafts?: DurableMetaDraft[],
): Promise<void> {
  const attempt = ++durableRecoveryGeneration
  const isCurrent = () => (
    chatViewActive
    && attempt === durableRecoveryGeneration
    && sessionKey.value === targetSessionKey
  )
  if (!isCurrent()) return
  // Ordinary Sessions Hub handoffs must never wait behind optional Meta
  // recovery. Durable controls remain persisted for the next reconnect.
  if (flushPendingAutoSend(targetSessionKey)) return
  await Promise.all([
    metaRuns.hydrateRecovery(),
    restoreDurableMetaControls(targetSessionKey, prefetchedServerDrafts, isCurrent),
    refreshInterruptedCheckpoint(targetSessionKey),
  ])
}

function isPristineDraftForRecovery(expectedSessionKey: string, agentId: string): boolean {
  return !provisionalDraftUsed
    && sessionKey.value === expectedSessionKey
    && isDraftRoute()
    && draftAgentId() === agentId
    && agentIdFromSessionKey(expectedSessionKey) === agentId
    && pendingSessionIntent.value === 'new_chat'
    && messages.value.length === 0
    && inputText.value.length === 0
    && pendingAttachments.value.length === 0
    && pendingQueue.value.length === 0
    && pendingAutoSend.value.length === 0
    && !isStreaming.value
    && setupState.value?.sessionKey !== expectedSessionKey
}

const metaDraftRecovery = createChatMetaDraftRecovery({
  currentSessionKey: () => sessionKey.value,
  listDrafts: query => queryServerMetaDrafts(rpc, query),
  isPristineDraft: isPristineDraftForRecovery,
  rebindDraftSession,
  onAuthoritativeSubscription: handleAuthoritativeSessionSubscription,
})

let provisionalDraftUsed = false
let durableRecoveryGeneration = 0

function markProvisionalDraftUsed(): void {
  if (provisionalDraftUsed) return
  provisionalDraftUsed = true
  metaDraftRecovery.invalidate()
}
const sameTurnSteerAvailable = computed(() => (
  isStreaming.value
  && chatSend.supportsSameTurnSteer()
))
const composerSameTurnSteerAvailable = computed(() => (
  sameTurnSteerAvailable.value
  && pendingAttachments.value.length === 0
  && !pendingSessionIntent.value
  && !pendingForkBeforeMessageId.value
))
watch(composerSameTurnSteerAvailable, (available) => {
  if (!available && busySendMode.value === 'steer') {
    busySendMode.value = 'queue'
  }
})

async function onComposerSend() {
  // All composer submission modes, including keyboard-driven plan revision,
  // share the same fail-closed delivery gate.
  if (composerSendBlockedMessage.value) return
  // Serialize an existing-session mode mutation before accepting another
  // composer turn, so the send cannot race the collaboration CAS update.
  if (planModeBusy.value) return
const target = replanTarget.value
  if (!target) {
    // P2·E：编排形态（子智能体/团队/专家/蜂群）走 orchestrate.run 统一入口；
    // single 保持原 chat.send 路径，零额外开销。
    const orch = orchestration.value
    // 产线上膛优先于旧五挡：它带的信息更多（形状、名册、判据、预演、闸门），
    // 同一轮两个入口都接必然出现"界面显示产线、后端跑蜂群"的双头裁决。
    if (line.armed.value) {
      const message = inputText.value.trim()
      if (!message) return
      if (line.running.value) {
        // 一条产线正在跑：既不重发，也不降级成普通对话 —— 同一会话里两条
        // 产线并发会互相写坏同一份台账，而普通对话插进去只会让这轮对不上账。
        pushToast(t('chat.line.compose.dispatched'), { tone: 'warn', duration: 6000 })
        return
      }
      const reason = lineDegradationReason()
      if (reason) {
        // 说出来再回落：不写这条，用户会以为刚才那一句跑了一条产线。
        pushToast(t('chat.line.send.degraded', { reason }), { tone: 'warn', duration: 9000 })
      } else {
        if (!rpc.isConnected || hostProcessDown.value) {
          pushToast(t('chat.orchestration.offline'), { tone: 'warn', duration: 6000 })
          return
        }
        await dispatchLineSend(message)
        return
      }
    }
    if (orch.form !== 'single' && rpc.supportsMethod('orchestrate.run')) {
      const message = inputText.value.trim()
      if (!message) return
      // 网关没连上 / 宿主不在位时先别弹确认框：确认完也发不出去，
      // 用户只会觉得"按了确认没用"（真机反馈）。
      if (!rpc.isConnected || hostProcessDown.value) {
        pushToast(t('chat.orchestration.offline'), { tone: 'warn', duration: 6000 })
        return
      }
      // 高自主形态先弹确认框；取消 = 原样保留输入，一个字节都不发。
      if (!(await confirmHighAutonomySend(orch))) return
      await dispatchOrchestratedSend(
        HIGH_AUTONOMY_FORMS.has(orch.form) ? { ...orch, confirmed: true } : orch,
        message,
      )
      return
    }
    onSend()
    return
  }
  const prompt = inputText.value.trim()
  if (!prompt) return
  const submittedRevision = composerRevision.value
  const accepted = await chatPlans.revise({ ...target, prompt })
  if (!accepted) return
  if (composerRevision.value === submittedRevision) {
    inputText.value = ''
    autoResizeTextarea()
  }
}

sendCurrentInput = onComposerSend
sendAutomaticInput = () => {
  void onSend({ cancelIfComposerChanged: true })
}
dispatchHiddenForMeta = dispatchHiddenSend
dispatchPlanComposerPrompt = (prompt, composerText) => {
  void dispatchComposerPrompt(prompt, composerText)
}
dispatchQueuedHiddenControl = dispatchQueuedHiddenSend
dispatchQueuedItem = sendQueuedFollowup

function takeVisiblePendingItem(index: number) {
  const item = pendingQueue.value[index]
  if (!item || item.hiddenControl || item.deliveryState) return null
  pendingQueue.value.splice(index, 1)
  return item
}

function editPendingMessage(index: number) {
  const item = takeVisiblePendingItem(index)
  if (!item) return
  inputText.value = [item.text, inputText.value].filter(text => text.trim()).join('\n')
  pendingAttachments.value = [...(item.attachments || []), ...pendingAttachments.value]
  pendingSessionIntent.value = item.intent || pendingSessionIntent.value
  autoResizeTextarea()
  nextTick(() => composerRef.value?.focusTextarea())
}

async function steerPendingMessage(index: number) {
  const candidate = pendingQueue.value[index]
  const item = beginPendingDelivery(index, candidate?.hiddenControl === true)
  if (!item) return

  let outcome: ChatSendOutcome = 'retryable_failure'
  try {
    outcome = item.hiddenControl
      ? await dispatchQueuedHiddenSend(item, item.ownerSessionKey || sessionKey.value)
      : await sendQueuedSteer(item)
  } finally {
    settlePendingDelivery(item, outcome)
  }
}

/**
 * 直接发送：把该条提到可见队首并立即尝试投递。
 * 空闲时队列会当场发出；正在执行时它成为本轮结束后的第一条（不打断当前任务）。
 */
function sendPendingNow(index: number) {
  const item = takeVisiblePendingItem(index)
  if (!item) return
  const head = pendingQueue.value.findIndex(
    candidate => !candidate.hiddenControl && !candidate.deliveryState,
  )
  pendingQueue.value.splice(head < 0 ? 0 : head, 0, item)
  schedulePendingDrainAfterTerminal()
  flushDeferredPendingDrain()
}

/** 队列内上下调序：只交换普通条目，机器控制项与投递中的条目保持原位。 */
function movePendingMessage(index: number, delta: -1 | 1) {
  const item = pendingQueue.value[index]
  if (!item || item.hiddenControl || item.deliveryState) return
  let target = index + delta
  while (target >= 0 && target < pendingQueue.value.length) {
    const candidate = pendingQueue.value[target]
    if (!candidate.hiddenControl && !candidate.deliveryState) break
    target += delta
  }
  if (target < 0 || target >= pendingQueue.value.length) return
  pendingQueue.value.splice(index, 1)
  pendingQueue.value.splice(target, 0, item)
}

const chatApprovals = useChatApprovals({
  rpc,
  sessionKey,
  runStatus,
  stream: { isStreaming, appendInterruptFrame, ensureInterruptBubble },
  interruptState,
  onSnapshotCount: count => appStore.setApprovalCount(count),
})
const {
  approvalEntries,
  approvalBusyIds,
  pendingClarify,
  clarifySubmitted,
  clarifyBusy,
  clarifyError,
  resolveApproval,
  resolveInterrupt,
  extendInterrupt,
  submitClarify,
  dismissClarify,
  applyUserInputBootstrap,
} = chatApprovals
applyPendingUserInputSnapshot = applyUserInputBootstrap
reappendLiveInterrupts = chatApprovals.appendPendingInterrupts

const dockedPlanQuestionnaire = computed(() => (
  pendingClarify.value?.presentation === 'plan_questionnaire_v1'
    ? pendingClarify.value
    : null
))

function handlePlanQuestionnaireWheel(event: WheelEvent) {
  handoffPlanQuestionnaireWheel(event, threadRef.value)
}

// A1-4：自适应预算用量快照（`session.event.status` kind=budget.update）。
// 只做观测展示；终止动作由错误卡上的「继续执行 / 重试」承担。
interface LiveTurnBudget {
  steps_used: number
  steps_limit: number
  tool_calls_used: number
  tool_calls_limit: number
  tokens_used: number
  tokens_limit: number
  remaining_steps: number
  remaining_tokens: number
  expansions: number
  max_expansions: number
  tier?: string
}
const liveTurnBudget = ref<LiveTurnBudget | null>(null)
const liveTurnBudgetNearLimit = computed(() => {
  const budget = liveTurnBudget.value
  if (!budget) return false
  const stepRatio = budget.steps_limit > 0 ? budget.steps_used / budget.steps_limit : 0
  const tokenRatio = budget.tokens_limit > 0 ? budget.tokens_used / budget.tokens_limit : 0
  return stepRatio >= 0.8 || tokenRatio >= 0.8
})

const rpcEventHandlers = useChatRpcEventHandlers({
  sessionKey,
  currentEpoch,
  lastStreamSeq,
  activeTaskGroups,
  activeStreamTaskId,
  aborted,
  messages,
  pendingQueue,
  usageAccum,
  usageModel,
  stream: chatStream,
  normalizeRunStatus,
  sessionRunStatus,
  applySessionRunState,
  hasActiveInterrupt: computed(() =>
    Array.from(interruptState.value.values()).some(state => !state.resolution)),
  reappendInterruptFrames: chatApprovals.appendPendingInterrupts,
  queueRouterDecision,
  appendEnsembleProgress,
  markEnsembleHandoff,
  flushPendingRouterDecision,
  clearPendingRouterDecision,
  handleRouterControlReplay,
  showCompactionToast,
  getCompactionPlacement: id => getCompactionPlacement(id) || undefined,
  showWarningToast: message => pushToast(message || t('chat.warning.default'), { tone: 'warn', duration: 5000 }),
  scheduleHistorySync,
  schedulePendingDrainAfterTerminal,
  popAllPendingIntoComposer,
  restoreSteerIntoComposer: text => appendComposerText(text),
  saveWidgetState,
  onSessionSubscribed: () => {
    if (isDraftRoute()) metaDraftRecovery.retry(draftAgentId())
    return handleAuthoritativeSessionSubscription(sessionKey.value)
  },
  handleSessionConnectionState: state =>
    handleSessionConnectionState(state, !isDraftRoute()),
  loadCurrentSessionUsage,
  refreshRunModePreference: refreshPostBootstrapMetadata,
  applyBudgetUpdate: payload => {
    liveTurnBudget.value = payload as unknown as LiveTurnBudget
  },
  onProviderNetworkRecovery: payload => {
    const phase = String(payload.phase || '')
    if (phase === 'waiting_network' || phase === 'network_recovered') {
      providerNetworkState.value = phase
      if (phase === 'waiting_network') interruptedTurn.value = null
    }
  },
  turnMetrics: {
    noteFirstOutput: () => turnMetricsRecorder.noteFirstOutput(),
    noteToolUse: toolId => turnMetricsRecorder.noteToolUse(toolId),
    noteUsage: sample => turnMetricsRecorder.noteUsage(sample),
    finish: message => turnMetricsRecorder.finish(message),
  },
})
bindActiveStreamTask = rpcEventHandlers.bindActiveStreamTask
restoreLiveTurnSnapshot = rpcEventHandlers.restoreLiveTurnSnapshot
const {
  streamThinkingText,
  streamThinkingElapsedText,
  attachTurnReasoning,
  attachTurnMetrics,
} = rpcEventHandlers

// live-turn shadow parity: in DEV/SHADOW, re-check the fold against the legacy
// live surface whenever a frame lands (the fold and legacy refs are tracked by
// assertLiveParity). Injects the thinking text owned by the event handlers.
// In production ON mode this is a no-op; DEV/SHADOW performs the parity check,
// while explicit OFF keeps the compatibility renderer without fold assertions.
watchEffect(() => assertLiveParity(streamThinkingText))

// Flag-selected live render source. In production the fold is authoritative by
// default; only marguerite.chat.foldLiveTurn=0 restores legacy. SHADOW and OFF
// return the IDENTICAL legacy refs, so with the flag off the render is byte-identical.
// The activity head (phase/elapsed) stays on the legacy activity refs.
const liveTimelineItems = computed(() =>
  foldLiveTurnMode.value === true ? foldedTurn.value.timelineItems : streamTimelineItems.value,
)
const liveTimelineSplit = computed(() => splitLiveAssistantTimeline(liveTimelineItems.value, {
  keepToolTurnTextInActivity: true,
}))
const liveAnswerPart = computed<Extract<ChatPart, { type: 'text' }> | null>(() => {
  const candidate = liveTimelineSplit.value.answerItem
  if (!candidate) return null
  return {
    type: 'text',
    key: `${candidate.key}:answer-candidate`,
    html: candidate.html,
    rawText: candidate.rawText || '',
  }
})
const liveActivityTimelineItems = computed<ChatStreamTimelineItem[]>(() =>
  liveTimelineSplit.value.activityItems,
)
const liveActivityStatusHistory = computed(() =>
  foldLiveTurnMode.value === false ? [] : foldedTurn.value.statusHistory,
)
const liveActivityProjection = computed(() =>
  projectAssistantActivityTimeline(liveActivityTimelineItems.value, {
    lifecycle: liveAnswerPart.value ? 'answering' : 'working',
    statusHistory: liveActivityStatusHistory.value,
  }),
)
const liveActivityPhaseLabel = computed(() => {
  if (streamActivityStale.value) return streamPhaseLabel.value
  const currentStatus = [...liveActivityProjection.value.statusSteps]
    .reverse()
    .find(step => step.isCurrent)
  if (
    currentStatus
    && currentStatus.category !== 'maintenance'
    && !currentStatus.label.code.startsWith('chat.activity.lifecycle.')
    && !liveActivityProjection.value.currentClusterKey
  ) {
    return String(t(currentStatus.label.code, currentStatus.label.params))
  }
  return String(t(
    liveAnswerPart.value
      ? 'chat.activity.lifecycle.answering'
      : 'chat.activity.lifecycle.working',
  ))
})
const liveToolStateScope = computed(() => JSON.stringify([sessionKey.value || '', 'stream']))
// Elapsed readouts in the live turn round to whole seconds ("4s"), matching
// streamPhaseElapsed and streamThinkingElapsedText. Shared util in
// utils/chat/liveToolElapsedText.ts; sub-second finished tools keep tenths so
// they never read as a nonsensical "0s".
const liveArtifacts = computed(() =>
  foldLiveTurnMode.value === true ? foldedTurn.value.artifacts : streamArtifacts.value,
)
const liveThinkingText = computed(() =>
  foldLiveTurnMode.value === true ? foldedTurn.value.thinkingText : streamThinkingText.value,
)
// Live reasoning rendered through the shared part component, so the live turn
// and settled turns use one wording and one disclosure affordance. The seconds
// derive from the ticking elapsed text, which is always `${seconds}s` live.
const liveReasoningPart = computed<Extract<ChatPart, { type: 'reasoning' }> | null>(() => {
  if (!liveThinkingText.value) return null
  const seconds = Number.parseInt(streamThinkingElapsedText.value, 10)
  return {
    type: 'reasoning',
    key: 'live-reasoning',
    text: liveThinkingText.value,
    seconds: Number.isFinite(seconds) ? seconds : 0,
  }
})
// No clamp and no raw status count: the header chip must agree with the
// visible body, which renders clusters plus only the semantic status steps.
// A text-only turn therefore counts 0 and the disclosure's stepCount > 0
// gate hides the chip instead of claiming "step 1" over an empty body.
const liveActivityStepCount = computed(() =>
  liveActivityProjection.value.activityClusters.length
    + liveActivityProjection.value.statusSteps.filter(isSemanticActivityStatusStep).length
    + (liveThinkingText.value ? 1 : 0),
)
const liveActivityFailureCount = computed(() =>
  liveActivityProjection.value.activityClusters.filter(cluster => cluster.isFailure).length,
)
// Inline interrupt parts for the live turn come from the fold whenever it is
// active (ON or SHADOW — frames are appended in both). Only the foldLiveTurn=0
// OFF rollback renders the legacy standalone ApprovalCard/ClarifyCard block, so
// the two never both show. Unlike the activity body (which has a legacy ref to
// fall back to in SHADOW), interrupts have no legacy live ref, so SHADOW must
// also render them from the fold.
const liveInterruptParts = computed(() =>
  foldLiveTurnMode.value === false
    ? []
    : foldedTurn.value.parts.filter(
        (part): part is Extract<typeof part, { type: 'interrupt' }> => part.type === 'interrupt',
      ),
)
const livePendingInterruptParts = computed(() =>
  liveInterruptParts.value.filter(part => !part.resolution),
)

const visiblePendingInterruptKeys = computed(() => {
  const keys = new Set(livePendingInterruptParts.value.map(part => part.key))
  for (const message of renderedMessages.value) {
    for (const part of message.parts ?? []) {
      if (part.type === 'interrupt' && !part.resolution) keys.add(part.key)
    }
  }
  return [...keys]
})

// focusPendingApprovalCard 已迁入 useChatComposerController；其 watch 接线保留于此。
watch(
  [
    () => appStore.approvalFocusRequest?.requestId ?? 0,
    sessionKey,
    () => visiblePendingInterruptKeys.value.join('\u0000'),
  ],
  () => { void focusPendingApprovalCard() },
  { flush: 'post', immediate: true },
)

// Feeds the persistent visually-hidden status region in the template. It only
// fills on the true→false streaming transition (a live turn actually settled),
// and empties as soon as the next turn starts so that setting the same
// "Completed" text again is a fresh mutation screen readers re-announce.
watch(isStreaming, (streaming, wasStreaming) => {
  if (streaming) {
    turnSettledAnnouncement.value = ''
  } else {
    providerNetworkState.value = null
    if (wasStreaming) void refreshInterruptedCheckpoint()
  }
  if (!streaming && wasStreaming) {
    turnSettledAnnouncement.value = String(t('chat.activity.lifecycle.settled'))
    // Turn-end artifact resync — the fallback that makes AC-A1 hold even when
    // the daemon never emits `artifact.updated`. The live `session.event.artifact`
    // stream is gated on the turn's *current* task, so a file registered as the
    // turn winds down (or by a tool whose task was already cleared) never reaches
    // the sidebar. Re-listing once the turn settles closes that window without
    // polling: it costs one `artifacts.list` per turn, and the composable
    // de-duplicates by artifact identity, so an already-listed file is a no-op.
    sidebarPanels.resyncArtifactsAfterTurn()
    // 回合结束才有「本轮实际发出的思考参数」：刷新它，让档位的真实效果可核对。
    void refreshEffortWire()
  }
})

// Soft content-silence watchdog: after the high negotiated threshold, surface
// a neutral long-running notice. Backend-deadline-owned Ensemble phases remain
// suppressed, while the hard idle timer continues to mean no events at all.
const stallWatchdog = useChatStallWatchdog({ isStreaming, streamIdleGraceMs: streamIdleTimeoutMs })
const { stallActive, stallSeconds, suspendReason: stallSuspendReason } = stallWatchdog

// F-09：等待指示器的派生（纯展示组件 HeartbeatWaitIndicator）。
// 秒数与「正在工作」共用同一个回合时钟（N1），因此不会自相矛盾、也不重置
// 软看门狗的内容静默时钟。挂起态与看门狗的 suspendReason 严格一致。
const waitSuspendLabel = computed(() => {
  switch (stallSuspendReason.value) {
    case 'tool-running': return String(t('chat.waitIndicator.toolRunning'))
    case 'approval-pending': return String(t('chat.waitIndicator.approvalPending'))
    case 'ensemble-running': return String(t('chat.waitIndicator.ensemble'))
    default: return ''
  }
})
const waitIndicatorVisible = computed(() =>
  isStreaming.value && (stallSuspendReason.value !== null || !streamHasVisibleOutput.value),
)

const noop = () => {}

// Late-bound: onArtifactUpdated 由 useChatSidebarPanels 创建（装配在产物索引与
// 打开动作就绪之后），两处 RPC 订阅接线先持占位、装配后立即回填（本文件既有惯例）。
let onArtifactUpdated: (payload: {
  session_key?: string
  sessionKey?: string
  key?: string
  id?: string | number
}) => void = () => {}

// Chat-view-scoped RPC events: torn down with the view (see onUnmounted).
// The handlers that must keep the sidebar/session list live across routes are
// replaced with no-ops here so the real ones only live on `globalRpcSubscriptions`.
const chatRpcSubscriptions = useChatRpcSubscriptions(rpc, {
  ...rpcEventHandlers.handlers,
  onSessionsChanged: noop,
  onRunHeartbeat: noop,
  onTaskQueued: noop,
  onTaskRunning: noop,
  onTaskGroupWaiting: noop,
  onTaskGroupSynthesizing: noop,
  onTaskGroupDone: noop,
  onTaskGroupFailed: noop,
  onEnsembleProgress: noop,
  // Thunk, not the value: `onArtifactUpdated` is late-bound after
  // useChatSidebarPanels is assembled (line ~3458). Passing the value here would
  // freeze the placeholder no-op and silently drop every `artifact.updated`
  // frame, so a registered file would only ever appear after a full reload.
  onArtifactUpdated: (payload) => onArtifactUpdated(payload),
  // The wildcard handler is the one funnel that sees every gateway event with
  // its name; feed the active session's events to the watchdog before the
  // regular handler consumes them (same session filter as existing handlers).
  // `meta` 必须继续往下一层传：session.event.usage 的会话归属只在 meta.session 里
  // （payload 没有会话字段），丢了它并行会话的用量就会串到本页页脚。
  onAny: (rawEvent, rawPayload, meta) => {
    const payloadObj = (rawPayload && typeof rawPayload === 'object' ? rawPayload : {}) as SessionEventPayload
    if (payloadIsCurrentSession(payloadObj, sessionKey.value)) {
      stallWatchdog.noteEvent(rawEvent, payloadObj)
    }
    rpcEventHandlers.handlers.onAny(rawEvent, rawPayload, meta)
  },
})

// Global, route-surviving RPC events: sessions.changed / run-heartbeat / task.*
// / ensemble_progress are kept subscribed even after ChatView unmounts so the
// sidebar session list and run-status keep updating in real time (the user
// complaint was "leave the chat page and the task stops updating"). Its
// unsubscribe is held separately in `globalRpcUnsub` and is deliberately NOT
// added to `unsubs`, so onUnmounted never tears it down. Chat-view-only
// handlers are no-op'd here for an equivalent (single real listener) wiring.
const globalRpcSubscriptions = useChatRpcSubscriptions(rpc, {
  ...rpcEventHandlers.handlers,
  onTextDelta: noop,
  onToolUseStart: noop,
  onToolUseDelta: noop,
  onToolResult: noop,
  onArtifact: noop,
  onStateChange: noop,
  onCompaction: noop,
  onWarning: noop,
  onInputDisposition: noop,
  onCronResult: noop,
  onSubagentCompletion: noop,
  onEpochChanged: noop,
  onRouterDecision: noop,
  onRouterControlReplay: noop,
  onConnectionState: noop,
  // T04：这三类事件只驱动 live 活动时间线，归 chat-view 订阅独占（避免双处理）。
  onMemoryRecall: noop,
  onStepStart: noop,
  onStepFinish: noop,
  // Late-bound thunk (same reason as the chat-view subscription above).
  onArtifactUpdated: (payload) => onArtifactUpdated(payload),
  onAny: noop,
})

// Session switches drop the previous session's stall tracking entirely.
watch(sessionKey, () => {
  stallWatchdog.reset()
  clearAssistantActivityExpansionState()
})

// MetaSkill run UI: preflight checkpoint + run-progress ribbon, driven by the
// four session.event.meta_* frames (delivered via the '*' wildcard, so this
// controller must not re-consume stream_seq).
const metaRuns = useMetaRuns({
  rpc,
  sessionKey,
  currentEpoch,
  lastStreamSeq,
  sendHiddenConfirmation: sendHiddenMetaPreflightConfirmation,
  sendHiddenReplay: (providerText: string, displayText: string) => (
    dispatchHiddenForMeta(providerText, displayText)
  ),
  scrollToStepCard,
  sendComposerText,
  lastUserMessageText,
  // The composer placeholder is a computed prop, so a true placeholder setter
  // is not exposed; surface the switch-skill hint via the toast path (keeping
  // focus) so the vanilla guidance is not silently dropped.
  setComposerPlaceholder: (hint: string) => pushToast(hint, { duration: 6000 }),
  focusComposer: () => composerRef.value?.focusTextarea(),
  pushToast,
})


// lastUserMessageText / scrollToStepCard 已迁入 useChatComposerController。

// History syncs replace the messages array; rows carry reasoning text but
// not the measured thinking duration — re-attach this session's records.
watch(messages, () => {
  attachTurnReasoning()
  // 历史同步会把 messages 换成服务端行；本轮小结的计时只在本进程可测，
  // 按回答文本重新绑定，避免「刚测到就跳成 —」。
  attachTurnMetrics()
})

// ── P2·E 编排状态：ChatComposer 四按钮收集 → ChatView 提交 orchestrate.run ──
// 初值取本地持久化的上次选择（形态/蜂群/子智能体/团队/能力），
// 避免每次进入对话页都要重选一遍。
const orchestration = ref(loadStoredOrchestration())

function applyOrchestrationPatch(patch: Partial<OrchestrationState>) {
  orchestration.value = { ...orchestration.value, ...patch }
}

/**
 * 门禁档位以**全局模式 store**为准。
 *
 * 真机缺陷（2026-10-23，浏览器实测）：顶栏/模式预设把运行模式切到「标准·执行」，
 * 顶栏徽标与状态条都变了，但输入框编排面板里的档位仍是旧的「标准·方案」，
 * 于是蜂群先弹确认框、确认后被后端 `ORCHESTRATE_DENIED` 硬拒 —— 用户被带进死胡同。
 *
 * 根因是同一个概念有两个可写副本（模式 store ↔ 编排面板的 `modeKey`）。这里把
 * 发送门禁与上抛参数都改成读 store（顶栏、ModeMatrix、编排面板都写它），
 * 编排面板的副本只作为 store 尚未 hydrate 时的兜底。
 */
const gearKey = computed(() => activeUserMode.value?.key || orchestration.value.modeKey)

// 反向同步：全局档位一变，立刻回填编排面板，面板高亮不再与顶栏打架。
watch(
  activeUserMode,
  (um) => {
    const key = um?.key
    if (key && key !== orchestration.value.modeKey) applyOrchestrationPatch({ modeKey: key })
  },
  { immediate: true },
)

watch(
  orchestration,
  (state) => persistOrchestration(state),
  { deep: true },
)

/* ── 对话产线（Line）：形状规格 → 预演 → 闸门 → 回执 ──────────────────────
 *
 * 与上面的 `orchestration`（旧五挡：single/subagent/team/expert/swarm）**并存而不是
 * 替换**。理由不是保守：产线的六个 RPC 是新增方法组，旧网关上一个都没有；把
 * 发送直接接到产线上，等于让一半用户按了发送没反应。所以接管条件是
 * 「用户明确上膛 + 网关确实支持 + 形状此刻真能发」，三者缺一律**说出来**再回落。
 *
 * 第一定理层面：产线卖的是"这一轮由几段、几路、什么名册去跑，跑完能对账"。
 * 一旦界面在跑不了的时候装作在跑，或者跑失败了报一个数字，卖点就变成谎言，
 * 所以降级路径的文案与回执卡同样受"不得把缺席写成零"的约束。
 */
const line = useLineWorkflow(sessionKey, gearKey)
// 回执只在本次会话实例真的发出过一条产线后出现。
const lineRunVisible = computed(() => line.lastRun.value !== null)

/**
 * 输入框那句话就是这一轮的目标 —— 产线没有第二个目标输入框。
 *
 * 不接这一根线，`spec.goal` 就永远是空的：本地校验拦下 → `canRun` 永远 false →
 * 挂线开关按不动（2026-10-31 真机实测：折叠条上一直写着「还不能派单：goal 不可为
 * 空」，而界面上没有任何一处能填 goal）。切会话也要重报，因为草稿是按会话存的。
 */
watch(
  [inputText, sessionKey],
  ([text]) => {
    line.setDraftGoal(text)
  },
  { immediate: true },
)

/**
 * 回执属于跑它的那一段对话。
 *
 * ChatView 实例在切换会话时**不重挂载**（会话事件要跨路由活着），所以 `line`
 * 也是同一个实例：不清空就把上一段对话的产线摆进这一段对话，等于伪造对账证据。
 * 但草稿→正式会话的重绑不算切换：那条产线确实是这一段刚跑的，把唯一一份
 * 回执抹掉比留着更糟。于是发送时记下"当时在不在草稿路由"，只豁免这一次跳变。
 */
const lineReceiptKey = ref<string | null>(null)
let lineReceiptOnDraftRoute = false

/**
 * 忙碌态必须按会话算。
 *
 * `line.running` 是整个工作台的事实（产线只有一份工作流实例），但「这一段对话在忙」
 * 只应当由**属于这一段**的那次运行决定：在 A 会话跑产线时切到 B，B 不该被
 * `sessionHasActiveWork` 锁住挡位、也不该冒出中止按钮（中止会把 B 的普通对话一起掐掉）。
 */
const lineRunOwnerKey = ref<string | null>(null)

function syncLineBusyCount(): void {
  lineRunningCount.value =
    line.running.value && lineRunOwnerKey.value === sessionKey.value ? 1 : 0
}

watch(sessionKey, (next) => {
  syncLineBusyCount()
  if (lineReceiptOnDraftRoute && line.lastRun.value) {
    lineReceiptKey.value = next
    lineReceiptOnDraftRoute = isDraftRoute()
    return
  }
  if (next === lineReceiptKey.value) return
  line.lastRun.value = null
  line.retro.value = null
  lineReceiptKey.value = null
})

watch(
  line.running,
  (value) => {
    // 起跑那一刻的 sessionKey 就是这条产线的归属；同步触发，切走后再由上面的
    // sessionKey 观察者重算。
    lineRunOwnerKey.value = value ? sessionKey.value : null
    syncLineBusyCount()
  },
  { flush: 'sync' },
)

/**
 * 上膛 ≠ 能发。返回"为什么这一轮走不成产线"的**可读原因**，null 才代表可以发。
 * 返回原因时调用方必须把它说出来 —— 静默降级是这套界面最不能犯的错。
 */
function lineDegradationReason(): string | null {
  // 目录不可用时 `canRun` 也是 false，但那不是"形状有问题"：方法组缺失与形状
  // 被拦是两件事，混成一句"还拦着 0 条"就等于把原因说反了。
  if (!rpc.supportsMethod('line.run') || !line.catalogAvailable.value) {
    return t('chat.line.send.degradedNoMethod')
  }
  if (!line.canRun.value) {
    return t('chat.line.send.degradedBlocked', { count: line.blockingErrors.value.length })
  }
  return null
}

/**
 * 闸门要确认就先问，问完才带上 `confirmed`。
 *
 * 后端 `line_run` 在**任何执行之前**过权限门：confirm 档直接回
 * `ORCHESTRATE_CONFIRM_REQUIRED`，deny 档回 `ORCHESTRATE_DENIED`。旧编排把
 * "先拒再让用户重发"当成正常流程（真机反馈：「要我再次确认，但我没看见确认框」），
 * 产线不再重走那条路 —— 前端先判，确认框里的数字全部来自预演，一个都不现编。
 */
async function confirmLineDispatch(): Promise<boolean> {
  if (line.gateDecision.value !== 'confirm') return true
  // 只在预演真的成功时读它的数字：`ok:false` 的回包里 total 是全零占位，
  // 拿它去写确认框等于用"0 ms / 0% 成功"给用户做批准。
  const preview = line.preflight.value
  const total = preview && preview.ok === true ? preview.total : null
  return confirm({
    title: t('chat.line.send.confirmTitle'),
    body: t('chat.line.send.confirmBody', {
      stages: line.spec.value.stages.length,
      p90: total ? formatMs(total.p90Ms) : '—',
      success: total ? formatPct(total.successRate, 1) : '—',
    }),
    primaryLabel: t('chat.line.send.confirmPrimary'),
    primaryClass: 'btn--primary',
  })
}

/**
 * 产线发送：成功 → 清输入、回执进对话流；失败 → 输入原样留着，原因说出来。
 * 返回 true 表示这一轮已被产线消费（调用方不得再走 chat.send / orchestrate.run）。
 */
function settleLineReceipt(): void {
  lineReceiptKey.value = sessionKey.value
  lineReceiptOnDraftRoute = isDraftRoute()
  inputText.value = ''
  autoResizeTextarea()
  pushToast(t('chat.line.send.submitted'), { duration: 8000 })
}

/**
 * 跑完了但用户已经切到别的对话：这一份回执属于上一段对话，摆在这一段里就是伪造
 * 对账证据（产线的正文与运行记录已经分别落进台账和 `line/` 目录，切回去重载看得到）。
 * 也不能清输入框——那是这一段正在写的草稿。
 */
function discardForeignLineReceipt(): void {
  line.lastRun.value = null
  line.retro.value = null
  lineReceiptKey.value = null
}

async function dispatchLineSend(goal: string): Promise<boolean> {
  if (!(await confirmLineDispatch())) return true
  markProvisionalDraftUsed()
  // 起跑前记下归属会话：`line.running` 的同步观察者取的也是这个值，这里再存一份
  // 是为了在 await 之后还能比对（切走时不能清输入、不能摆回执）。
  const ownerKey = sessionKey.value
  const outcome = await line.dispatch(goal, { confirmed: line.gateDecision.value === 'confirm' })
  if (outcome.status === 'ok') {
    if (ownerKey !== sessionKey.value) {
      discardForeignLineReceipt()
      return true
    }
    settleLineReceipt()
    return true
  }
  if (outcome.status === 'needs-confirm') {
    // 闸门本地判为 allow/unknown、后端却要求确认：只补问一次，不静默重发。
    if (!(await confirmLineDispatch())) return true
    const retried = await line.dispatch(goal, { confirmed: true })
    if (retried.status === 'ok') {
      if (ownerKey !== sessionKey.value) {
        discardForeignLineReceipt()
        return true
      }
      settleLineReceipt()
      return true
    }
    pushToast(lineCodeText(retried.status === 'error' ? retried.message : retried.reason, t), {
      tone: 'warn',
      duration: 10_000,
    })
    return true
  }
  if (outcome.status === 'invalid') {
    pushToast(lineCodeText(outcome.reason, t), { tone: 'warn', duration: 10_000 })
    return true
  }
  // denied / error：`dispatch` 已把原因写进 lastRunError，装配台会同步显示；
  // 这里再补一条 toast，因为用户此刻的注意力在输入框，不在上方的折叠面板。
  pushToast(lineCodeText(outcome.status === 'error' ? outcome.message : outcome.reason, t), {
    tone: 'warn',
    duration: 10_000,
  })
  return true
}

// 调度简报回填：把用户当前选择（档位 + 子智能体 + 团队 + 蜂群 + 能力）同步到一个
// 纯数据 ref，供每轮 chat.send 上行。缺省字段不写（后端按缺席处理，不猜）。
//
// 只在**真的选了分工**时才上行：`single` + 全空 = 原 `chat.send` 路径（与
// `createDefaultOrchestration` 的「零额外开销」承诺一致）。此前无论有没有选择都发简报，
// 于是每轮（含「你好」）都被注入「先出调度计划」+ 分工纪律，既白烧 token，
// 又让模型误以为未被勾选的能力不可用。
watch(
  [gearKey, orchestration, sessionKey],
  () => {
    const orch = orchestration.value
    if (!shouldSendDispatchBrief(orch)) {
      dispatchBrief.value = null
      return
    }
    const brief: ChatDispatchBrief = {
      mode: gearKey.value || 'standard_doit',
      agent: agentIdFromSessionKey(sessionKey.value) || 'main',
      form: orch.form,
      swarmOn: orch.swarmOn,
      swarmSize: orch.swarmSize,
    }
    if (orch.agents.length) brief.agents = [...orch.agents]
    if (orch.teams.length) brief.teams = [...orch.teams]
    if (orch.capabilities.length) brief.capabilities = [...orch.capabilities]
    dispatchBrief.value = brief
  },
  { immediate: true, deep: true },
)

const orchActivity = useOrchestrationActivity(rpc)
const orchestrationItems = computed(() => orchActivity.items.value)

// 编排运行时间线（成员 / 工具 / 终态）：后端按 phase 发 `session.event.progress`，
// 这里聚合成对话内可折叠的执行泳道。会话键用 ref 包一层，切会话时自动按新键过滤。
const orchestrationRunsModel = useOrchestrationRuns(computed(() => sessionKey.value))
const orchestrationRuns = computed(() => orchestrationRunsModel.runs.value)
// 卡片位于消息流末尾，必须按时间正序排列（旧→新）。存储层为了"最近一次优先"
// 用了新→旧，直接渲染会让同一会话里多次编排的先后顺序颠倒。
const orchestrationRunsChronological = computed(() => [...orchestrationRuns.value].reverse())
const orchestrationNow = computed(() => orchestrationRunsModel.now.value)
// 「停止」按钮要能把编排也一起停掉：把运行中的条数同步给 `sessionHasActiveWork`。
watch(
  () => orchestrationRunsModel.activeCount.value,
  (count) => { orchestrationRunningCount.value = count },
  { immediate: true },
)
/** 编排终态对账定时器（仅在有 running 的编排时真正发请求） */
let orchestrationReconcileTimer: ReturnType<typeof setInterval> | null = null

// 宿主（Python 侧车）是否**此刻**不在位。`hasEvidence` 是历史记录，
// `sidecarPresent` 才是实时事实：两者同时成立才算真的挂了。
//
// 【2026-10-23 修复】还必须加上 `source === 'memory'`：落盘记录是跨重启的
// 历史（"上一次运行退出过"），拿它当"此刻挂了"会**误拦发送** —— 启动瞬间侧车
// 还没注册，用户一发消息就弹「离线」，而实际上几秒后一切正常。
// 只认本次运行观测到的退出，历史记录最多让诊断卡片延后显示。
const hostExitEvidence = useHostExitEvidence()
const hostProcessDown = computed(() =>
  hostExitEvidence.hasEvidence.value
  && !hostExitEvidence.sidecarPresent.value
  && hostExitEvidence.source.value === 'memory',
)

/**
 * 高自主编排形态：与后端 `PermissionMatrix`（`core/src/gateway/orchestrate.rs::gate_form`）
 * 的 Confirm 档对齐 —— team / expert / swarm 在标准档位下需要显式授权。
 *
 * 为什么必须在**前端发送前**问一次：后端只会回 `ORCHESTRATE_CONFIRM_REQUIRED`，
 * 旧实现把它翻译成一条 6 秒 toast「再次发送即确认执行」，用户的真实体感是
 * 「蜂群打开后要我再次确认，但我根本没看见确认弹窗」，同一条消息还会被草稿
 * 状态吃掉，重发时又忘。现在改成发送前弹出真正的确认框，明确列出形态、
 * 并行规模与权限含义，取消则一个字节都不发。
 */
const HIGH_AUTONOMY_FORMS = new Set<OrchestrationState['form']>(['team', 'expert', 'swarm'])

/**
 * 高自主形态只在执行档放行。
 *
 * 与后端 `gate_form` 对齐：`PermissionMatrix` 对 team / expert / swarm 在 Ask / Plan
 * 档一律拒绝（连 `confirmed` 也救不回来），只有 `*_doit` 档才允许。前端提前判定，
 * 是为了不把用户带进「确认完才被拒」的死胡同。
 */
function gearAllowsHighAutonomy(modeKey: string): boolean {
  return modeKey.endsWith('_doit')
}

const FORM_LABEL_KEY: Record<OrchestrationState['form'], string> = {
  single: 'chat.orchestration.formSingle',
  subagent: 'chat.orchestration.formSubagent',
  team: 'chat.orchestration.formTeam',
  expert: 'chat.orchestration.formExpert',
  swarm: 'chat.orchestration.formSwarm',
}

const HIGH_AUTONOMY_FORM_LABEL: Record<'team' | 'expert' | 'swarm', string> = {
  team: FORM_LABEL_KEY.team,
  expert: FORM_LABEL_KEY.expert,
  swarm: FORM_LABEL_KEY.swarm,
}

async function confirmHighAutonomySend(orch: Readonly<OrchestrationState>): Promise<boolean> {
  if (!HIGH_AUTONOMY_FORMS.has(orch.form)) return true
  // 先过档位门，再弹确认框：Ask / Plan 档对高自主形态是**硬拒**（后端 gate_form），
  // 此前先弹「确认启动蜂群？」、用户点确认后才被拒，等于把用户带进死胡同
  // （真机：切了顶栏档位但输入框面板仍是方案档，连拒两次且没说怎么改）。
  if (!gearAllowsHighAutonomy(gearKey.value)) {
    pushToast(
      t('chat.orchestration.gearBlocked', {
        gear: t(`mode.userMode.${gearKey.value}`),
        form: t(FORM_LABEL_KEY[orch.form]),
      }),
      { tone: 'warn', duration: 10_000 },
    )
    return false
  }
  if (orch.confirmed) return true
  const form = orch.form as 'team' | 'expert' | 'swarm'
  const bodyKey = form === 'swarm'
    ? 'chat.orchestration.confirmBodySwarm'
    : form === 'expert'
      ? 'chat.orchestration.confirmBodyExpert'
      : 'chat.orchestration.confirmBodyTeam'
  return confirm({
    title: t('chat.orchestration.confirmTitle', { form: t(HIGH_AUTONOMY_FORM_LABEL[form]) }),
    body: t(bodyKey, {
      n: orch.swarmSize,
      agents: orch.agents.length,
      team: orch.teams.length
        ? orch.teams
            .map(id => EXPERT_TEAMS.find(team => team.id === id)?.label || id)
            .join(' + ')
        : t('chat.orchestration.teamNone'),
    }),
    primaryLabel: t('chat.orchestration.confirmPrimary'),
    primaryClass: 'btn--primary',
  })
}

/**
 * 编排发送：非 single 形态走 `orchestrate.run` 统一入口（权限门在后端）。
 * ORCHESTRATE_CONFIRM_REQUIRED → 本会话内置 confirmed 门并提示再次发送；
 * ORCHESTRATE_DENIED → 直接 toast 拒绝原因；成功 → 清空输入。
 * 注意：编排与 pendingQueue / chat.send 的排队语义无关，成功后无需触碰队列。
 */
async function dispatchOrchestratedSend(
  orch: Readonly<OrchestrationState>,
  message: string,
): Promise<void> {
  markProvisionalDraftUsed()
  ttftStartMs.value = performance.now()
  try {
    // 编排提交必须有上限：此前不传 timeoutMs 时请求会无限等待。后端 `team.run`
    // 曾在台账过大时同步重写 SQLite 数十秒（根因已修），前端若没有超时，用户
    // 看到的仍是「确认后什么都没发生」，输入框也不会恢复。
    const res = await rpc.call<{ ok?: boolean; taskId?: string; error?: string }>(
      'orchestrate.run',
      {
        form: orch.form,
        // 档位取全局模式 store（`gearKey`），不取编排面板的本地副本：两份副本
        // 一旦漂移，就会出现「顶栏显示执行档、后端按方案档拒绝」的死胡同（真机）。
        mode: gearKey.value,
        message,
        sessionKey: sessionKey.value,
        capabilities: orch.capabilities,
        agents: orch.agents,
        // 团队/专家团可多选：后端按名册合并、按角色去重后执行。
        teams: orch.teams,
        swarm_on: orch.swarmOn,
        // 并行规模必须真传：后端此前忽略它，导致确认框写「6 路并行」实际只跑 1 个成员。
        swarmSize: orch.swarmSize,
        confirmed: orch.confirmed,
      },
      { timeoutMs: 120_000, queue: false, timeoutAction: 'reject' },
    )
    // 后端用 `ok:false` 表达「请求已到达但提交失败」（团队编排失败 / 台账登记失败）。
    // 旧实现无条件清空输入且没有任何提示，等于把失败也当成成功。
    if (res && res.ok === false) {
      pushToast(
        t('chat.orchestration.submitFailed', { error: res.error || '—' }),
        { tone: 'warn', duration: 10_000 },
      )
      return
    }
    orchestration.value = { ...orchestration.value, confirmed: false }
    inputText.value = ''
    autoResizeTextarea()
    // 蜂群是**异步**的：这里拿到的是 `taskId`，不是结论。结论稍后由后台任务
    // `record_turn_persisted` 写回本会话（`gateway/team.rs::team_run_background_with`），
    // 过程则走 `session.event.progress`（kind=orchestration）进泳道卡片。
    // 【2026-11-08 更正】旧注释写「编排结果的正文不会回写到对话流」——已过期，会让人
    // 误以为蜂群是个黑盒。仍要弹这条提示，是因为**异步**：提交那一刻对话里还什么都没有，
    // 不说「已提交 + taskId」，界面看起来与没发送完全一样。
    pushToast(
      t('chat.orchestration.submitted', {
        form: t(FORM_LABEL_KEY[orch.form]),
        task: res?.taskId || '—',
      }),
      { duration: 10_000 },
    )
  } catch (err) {
    const code = (err as { code?: string })?.code
    if (code === 'ORCHESTRATE_CONFIRM_REQUIRED') {
      orchestration.value = { ...orchestration.value, confirmed: true }
      pushToast(t('chat.orchestration.confirmRequired'), { duration: 6000 })
      return
    }
    if (code === 'ORCHESTRATE_DENIED') {
      pushToast(t('chat.orchestration.denied'), { duration: 6000 })
      return
    }
    pushToast(err instanceof Error ? err.message : String(err), { duration: 6000 })
  }
}

// Unsubscribers
let unsubs: (() => void)[] = []
// Held separately from `unsubs` so it survives ChatView unmount (route-surviving
// session/task events). Deliberately never torn down by onUnmounted.
let globalRpcUnsub: (() => void) | null = null
let chatViewDisposed = false
let composerDockResizeObserver: ResizeObserver | null = null
let composerDockPinFrame: number | null = null
let lastComposerDockHeight = -1
let expandedComposerDockHeight = 0
let errorCardResizeObserver: ResizeObserver | null = null
let observedErrorCard: HTMLElement | null = null
let errorCardMeasureFrame: number | null = null
let lastErrorCardId = ''
const ERROR_CARD_NEAR_BOTTOM_PX = 160

/* ── Computed ──────────────────────────────────────────────────────── */

const isNewChatLanding = computed(() => {
  // Only the draft route (/chat/new — bare /chat redirects here) shows the
  // "new chat" landing. Without this gate, switching between existing
  // conversations briefly cleared `messages` and flashed the landing, because
  // the empty-thread moment of a session load looked identical to a new draft.
  return isDraftRoute() &&
    messages.value.length === 0 &&
    !isStreaming.value &&
    pendingQueue.value.length === 0 &&
    !compactStatus.value.visible
})

watch(isNewChatLanding, resetComposerRetraction, { flush: 'sync' })

/* ── 错误卡阅读态 ─────────────────────────────────────────────────────
   目标：错误卡（尤其是展开技术细节后的长卡）必须完整落在浮动 composer
   上方，而不是被 composer 盖住下半截。做法不是再加大 padding（padding
   只能把卡片底边推过 composer 顶边，推不出卡片自身高度），而是：
   1) 错误卡是最后一条且读者贴近 live edge 时，把 composer 收起为单行；
   2) 收起后仍容不下卡片高度，再隐去 LineDock / 用量条 / 回到最新按钮；
   3) thread 的底部预留始终跟随 dock 的实测高度（--composer-dock-h）。
   用户点输入框/主动展开时解除阅读态，避免“想打字却被强制收起”。 */
const composerCollapsedForUi = computed(() => (
  (composerCollapsed.value || errorCardReading.value)
  && composerFxEnabled.value
  && !isNewChatLanding.value
))

function onComposerUserExpand() {
  // 只有「阅读态正在接管 composer」时才需要抑制：用户在阅读态里主动展开
  // 输入框，说明他要打字而不是继续读卡。普通发送前点输入框不应把抑制标志
  // 一直挂住，否则失败卡刚出现时会被它挡住阅读态。
  if (errorCardReading.value) errorCardReadingSuppressed.value = true
  expandComposer()
}

function clearErrorCardReading() {
  errorCardReading.value = false
  errorCardReadingMinimal.value = false
}

function observeErrorCard() {
  const cards = threadRef.value?.querySelectorAll<HTMLElement>('.msg-error-card')
  const card = cards && cards.length > 0 ? cards[cards.length - 1] : null
  if (card === observedErrorCard) return
  errorCardResizeObserver?.disconnect()
  errorCardResizeObserver = null
  observedErrorCard = card
  if (card && typeof ResizeObserver !== 'undefined') {
    // 展开/收起 <details> 只改卡片高度，不触发消息数组变化；用卡片自身的
    // ResizeObserver 保证阅读态跟着长高/变矮。
    errorCardResizeObserver = new ResizeObserver(() => scheduleErrorCardMeasure())
    errorCardResizeObserver.observe(card)
  }
}

function measureErrorCardReading() {
  const thread = threadRef.value
  const dock = composerRef.value?.composerElement()?.parentElement ?? null

  if (!composerFxEnabled.value || isNewChatLanding.value) {
    errorCardReadingSuppressed.value = false
    clearErrorCardReading()
    return
  }
  if (
    errorCardReadingSuppressed.value
    || !thread
    || !dock
    || slashOpen.value
    || !(composerRef.value?.canCollapse() ?? true)
  ) {
    clearErrorCardReading()
    return
  }

  const threadRect = thread.getBoundingClientRect()
  // 失败消息后面可能还跟着一条用户气泡（发送侧顺序），所以不能假设错误卡
  // 是「最后一条 rendered message」。取当前滚进视口的最下面一张错误卡：
  // 读者正在看哪张卡，就为哪张卡让出空间。
  const cards = [...thread.querySelectorAll<HTMLElement>('.msg-error-card')]
  const visibleCards = cards.filter(candidate => {
    const rect = candidate.getBoundingClientRect()
    return rect.bottom > threadRect.top + 1 && rect.top < threadRect.bottom - 1
  })
  const card = visibleCards[visibleCards.length - 1] ?? null
  if (!card) {
    clearErrorCardReading()
    return
  }

  const cardRect = card.getBoundingClientRect()
  const cardHeight = cardRect.height
  const threadHeight = thread.clientHeight
  const currentDockHeight = dock.getBoundingClientRect().height
  // 一旦进入阅读态，dock 本身会变矮；用展开态的缓存高度做判定，避免
  // 「收起→容得下→展开→又容不下」的振荡。
  const expandedDockHeight = expandedComposerDockHeight || currentDockHeight
  // 展开态 composer 的顶边会落在哪里：卡片底边越过它，就说明卡片正被
  // composer 盖住（或即将被盖住）。
  const expandedDockTop = threadRect.bottom - expandedDockHeight
  if (cardRect.bottom <= expandedDockTop + 1) {
    clearErrorCardReading()
    return
  }
  if (!errorCardNeedsReadingDock({
    threadViewportHeight: threadHeight,
    dockHeight: expandedDockHeight,
    cardHeight,
  })) {
    clearErrorCardReading()
    return
  }

  errorCardReading.value = true
  if (errorCardReadingMinimal.value) return
  // 第一次判定时 composer 尚未收起：先只收起，等 ResizeObserver 报告
  // 收起后的实际高度，再决定是否还需要隐藏非必要状态条。
  if (currentDockHeight < expandedDockHeight - 1) {
    errorCardReadingMinimal.value = errorCardNeedsReadingDock({
      threadViewportHeight: threadHeight,
      dockHeight: currentDockHeight,
      cardHeight,
    })
  }
}

function scheduleErrorCardMeasure() {
  if (errorCardMeasureFrame !== null) return
  if (typeof window.requestAnimationFrame !== 'function') {
    measureErrorCardReading()
    return
  }
  errorCardMeasureFrame = window.requestAnimationFrame(() => {
    errorCardMeasureFrame = null
    measureErrorCardReading()
  })
}

function onErrorCardViewportResize() {
  // 视口变化后「展开态高度」缓存失效：先退出阅读态，让 dock 重新展开并由
  // ResizeObserver 测量新高度，再决定是否重新收起。
  expandedComposerDockHeight = 0
  errorCardReadingSuppressed.value = false
  clearErrorCardReading()
  scheduleErrorCardMeasure()
}

watch(renderedMessages, () => {
  // 失败消息后面可能还跟着用户气泡，所以按「最新一张错误卡」而不是
  // 「最后一条消息」来判断是否是新一次失败。
  let latestErrorId = ''
  for (let i = renderedMessages.value.length - 1; i >= 0; i--) {
    if (renderedMessages.value[i].displayRole === 'error') {
      latestErrorId = renderedMessages.value[i].id ?? ''
      break
    }
  }
  if (latestErrorId && latestErrorId !== lastErrorCardId) {
    // 新一次失败重新接管阅读态，不继承上一次用户主动展开的抑制。
    lastErrorCardId = latestErrorId
    errorCardReadingSuppressed.value = false
  } else if (!latestErrorId) {
    lastErrorCardId = ''
  }
  void nextTick(() => {
    observeErrorCard()
    measureErrorCardReading()
  })
}, { flush: 'post' })

/**
 * 本回合文件改动汇总的时间窗左界：最近一条助手消息之前的用户消息时间戳。
 * 流式进行中、新会话首屏、分享/分叉过渡期间都不显示 —— 那几种状态下
 * 「本回合」尚未定型，给出汇总只会让用户误以为它已经结束。
 */
const lastTurnChangeSince = computed<string | number | null>(() =>
  resolveLastTurnStartTs(renderedMessages.value, {
    blocked: Boolean(
      isStreaming.value || isNewChatLanding.value || shareMode.value || forkTransition.value,
    ),
  }),
)

/**
 * 汇总条上报的「本回合确实有改动」信号 —— 下一步建议只在有改动可操作时出现，
 * 并与汇总条共用同一次台账查询（不再单独拉一遍）。
 */
const turnChangeStats = ref<{ files: number, canRevert: boolean }>({ files: 0, canRevert: false })
watch(lastTurnChangeSince, () => {
  turnChangeStats.value = { files: 0, canRevert: false }
})

const showTurnSuggestions = computed(() => (
  lastTurnChangeSince.value !== null &&
  turnChangeStats.value.files > 0 &&
  isLastTurnSuccessful(renderedMessages.value)
))

// 建议行是在台账返回后才出现的（晚于流式收尾的那次贴底）——
// 仍跟着底部时补一次滚动，否则 chip 会刚好落在视口下沿之外。
watch(showTurnSuggestions, async (visible) => {
  if (!visible || !autoScroll.value) return
  await nextTick()
  scrollToBottom()
})

/* ── 指挥台（CommandDeck）：工作相位 + 下一步动作 ──────────────────────
   相位只由**已有**信号推导（是否有活动会话 / 在跑的工具任务组 / 待确认事项），
   不新增任何 RPC；信号缺失时 useWorkPhase 已经落到 idle，不在这里猜。
   动作同样只给本视图真实存在的能力（停止 / 聚焦待确认 / 打开改动抽屉 /
   打开设置）—— 没有对应能力就不放按钮，也不放一个点了没反应的占位。 */
const workPhaseSessions = computed(() =>
  isNewChatLanding.value || !sessionKey.value ? [] : [{ key: sessionKey.value }],
)
const workPhase = useWorkPhase({
  sessions: workPhaseSessions,
  activeToolCount: computed(() => activeTaskGroups.value.size),
  pendingConfirmationCount: computed(
    () => approvalEntries.value.filter(entry => !entry.resolution).length
      + (pendingClarify.value ? 1 : 0),
  ),
})

function focusOldestPendingApproval() {
  const pending = approvalEntries.value.find(entry => !entry.resolution)
  if (!pending) return
  // 复用既有审批聚焦链路（与侧栏 AttentionLayer 同一条），不在这里滚动 DOM。
  appStore.requestApprovalFocus({
    approvalId: pending.approval.id,
    sessionKey: pending.approval.sessionKey || sessionKey.value,
  })
}

const commandDeckActions = computed<Array<{ id: string; label: string }>>(() => {
  const actions: Array<{ id: string; label: string }> = []
  if (canStop.value) {
    actions.push({ id: 'stop-turn', label: t('shell.commandDeck.actions.stopTurn') })
  }
  if (approvalEntries.value.some(entry => !entry.resolution) || pendingClarify.value) {
    actions.push({ id: 'review-pending', label: t('shell.commandDeck.actions.reviewPending') })
  }
  if (lastTurnChangeSince.value !== null) {
    actions.push({ id: 'view-diff', label: t('shell.commandDeck.actions.viewDiff') })
  }
  // 没有更具体的下一步时才给设置入口：它是"兜底去处"，不是常驻按钮。
  if (actions.length === 0) {
    actions.push({ id: 'open-settings', label: t('shell.commandDeck.actions.openSettings') })
  }
  return actions
})

function onCommandDeckActivate(actionId: string) {
  if (actionId === 'stop-turn') {
    onComposerStop()
    return
  }
  if (actionId === 'review-pending') {
    focusOldestPendingApproval()
    return
  }
  if (actionId === 'view-diff') {
    fileChangesOpen.value = true
    return
  }
  if (actionId === 'open-settings') {
    router.push('/settings').catch(() => {})
  }
}



const historyRecoveryState = computed(() => {
  return resolveChatHistoryRecoveryState({
    isDraftLanding: isNewChatLanding.value,
    initialHistoryStatus: historyState.value.initialLoadStatus,
    retrying: historyState.value.retrying,
    recoveryError: historyState.value.recoveryError,
  })
})

const visibleHistoryRecoveryState = computed(() => (
  visibleChatHistoryRecoveryState(historyRecoveryState.value)
))

// 历史恢复失败态的有界自愈：初次读失败（首启瞬时不可用）不该只能等用户手点
// 「重新加载历史」。重连路径由 bootstrap 的 handleConnectionState 兜底，这里
// 补齐「连接从未掉线、读请求自身失败」这一窗口；预算耗尽仍是诚实的手动重试。
// 指数退避 5 档：1s → 3s → 8s → 20s → 45s，覆盖冷启动 / DB 恢复的常见窗口。
const HISTORY_AUTO_RETRY_DELAYS_MS = [1_000, 3_000, 8_000, 20_000, 45_000] as const
let historyAutoRetryTimer: ReturnType<typeof setTimeout> | null = null
let historyAutoRetryAttempt = 0
let observedHistoryFailure = false
// 每次「从非 error 进入 error」+1：视为一次新的故障会话，预算随之复位，
// 避免一次永久失败把后续所有真实故障也一起永久停住。
let historyFailureSeq = 0
let appliedHistoryFailureSeq = 0

function cancelHistoryAutoRetry() {
  if (!historyAutoRetryTimer) return
  clearTimeout(historyAutoRetryTimer)
  historyAutoRetryTimer = null
}

watch(visibleHistoryRecoveryState, state => {
  const failing = state === 'history-error'
  if (failing && !observedHistoryFailure) {
    observedHistoryFailure = true
    historyFailureSeq += 1
  } else if (!failing) {
    observedHistoryFailure = false
  }
  if (historyFailureSeq !== appliedHistoryFailureSeq) {
    appliedHistoryFailureSeq = historyFailureSeq
    historyAutoRetryAttempt = 0
  }
  if (failing) {
    if (
      historyAutoRetryTimer
      || historyAutoRetryAttempt >= HISTORY_AUTO_RETRY_DELAYS_MS.length
    ) return
    // 只有瞬时失败才消耗自动重试预算；永久失败（参数/协议被拒等）重跑也是
    // 同一个结果，直接留给手动按钮，并把预算标记为用尽，别用无意义的请求
    // 掩盖真实原因。
    const failure = lastHistoryFailure.value
    const transient = isTransientHistoryFailure({
      error: failure?.error,
      canonicalAvailable: failure?.canonicalAvailable ?? historyState.value.canonicalAvailable,
    })
    if (!transient) {
      historyAutoRetryAttempt = HISTORY_AUTO_RETRY_DELAYS_MS.length
      return
    }
    const delay = HISTORY_AUTO_RETRY_DELAYS_MS[historyAutoRetryAttempt]
    historyAutoRetryAttempt += 1
    historyAutoRetryTimer = setTimeout(() => {
      historyAutoRetryTimer = null
      if (visibleHistoryRecoveryState.value !== 'history-error') return
      void retryHistory()
    }, delay)
    return
  }
  cancelHistoryAutoRetry()
  // 恢复成功即复位预算：下一次真实故障重新享有自愈机会。
  if (state === null) historyAutoRetryAttempt = 0
})

const liveRecoveryState = computed(() => {
  if (livePhase.value === 'degraded') return 'live-degraded' as const
  if (
    livePhase.value === 'connecting'
    && historyRecoveryState.value === null
  ) {
    return 'live-connecting' as const
  }
  return null
})

const showConfirmedEmptySession = computed(() => shouldShowConfirmedEmptySession({
  isDraftLanding: isNewChatLanding.value,
  isStreaming: isStreaming.value,
  messageCount: messages.value.length,
  initialHistoryStatus: historyState.value.initialLoadStatus,
  // 裸 /chat（刷新后 lastRoute 只恢复路径、丢弃 ?session=）会重建一个临时草稿：
  // 它不请求历史，状态永远停在 pending。这里把它当作权威空会话，避免空态被跳过。
  isNewSession: pendingSessionIntent.value === 'new_chat',
}))

const composerPlaceholder = computed(() => {
  if (dockedPlanQuestionnaire.value) return t('chat.clarify.answerPlanQuestionnaire')
  if (replanActive.value) return t('chat.plan.revisePromptPlaceholder')
  if (collaboration.value.mode === 'plan') return t('chat.planMode.placeholder')
  if (isNewChatLanding.value) return t('chat.placeholderLanding')
  return isCompactViewport.value ? t('chat.placeholderCompact') : t('chat.placeholder')
})

const hasSendContent = computed(() => {
  return inputText.value.trim().length > 0 || pendingAttachments.value.some(isSendableAttachment)
})
const composerHasSendContent = computed(() =>
  replanActive.value ? inputText.value.trim().length > 0 : hasSendContent.value,
)

// A mixed-version gateway may know plans.setMode but not the atomic first-send
// contract. Hide Plan rather than claim a read-only turn that would run Default.
const planUiAvailable = computed(() =>
  rpc.supportsMethod('plans.setMode')
  && rpc.supportsMethod('plans.capabilities'),
)
const planCardPendingAction = computed<PlanCardAction | null>(() => {
  const action = planActionPending.value
  if (action === 'revise') return 'replan'
  return action === 'implement-current' || action === 'implement-new' || action === 'replan'
    ? action
    : null
})
const planActionsDisabled = computed(() =>
  isStreaming.value
  || planModeBusy.value
  || Boolean(liveSendBlockedReason.value)
  || planActionPending.value !== null
  || activePlanRun.value?.status === 'queued'
  || activePlanRun.value?.status === 'running',
)

// M2-C2锛氭墽琛屽墠鍦ㄨ鍒掑崱涓婂鍒犳敼瀛愪换鍔★紙浠呭綋鍓嶈鍒掍笖鏃犺繍琛屼腑浠诲姟鏃跺惎鐢級
const planCardEditing = computed(() => !planActionsDisabled.value)
function onPlanStepAdd(step: { stepTitle: string; details?: string; deps?: string[] }): void {
  void planStepEditAdd(step)
}
function onPlanStepRemove(stepId: string): void {
  void planStepEditRemove(stepId)
}
function onPlanStepUpdate(step: { stepId: string; stepTitle: string; details?: string; deps?: string[] }): void {
  void planStepEditUpdate(step)
}

const composerStopsPlanRun = computed(() =>
  executionDockRun.value?.status === 'queued'
  || executionDockRun.value?.status === 'running',
)

// 执行坞编排（clearExecutionDockHideTimer / syncExecutionDockRun）已迁入
// useChatExecutionDockController，经装配层统一接线（activePlanRun 变化 watch 与
// onUnmounted 清理均指向解构出的同名绑定）。

watch(
  () => [
    activePlanRun.value?.runId,
    activePlanRun.value?.status,
    activePlanRun.value?.stateRevision,
  ],
  syncExecutionDockRun,
  { immediate: true },
)
const currentPlanInHistory = computed(() => {
  const revisionId = currentPlan.value?.revisionId
  if (!revisionId) return false
  return renderedMessages.value.some(message =>
    message.planRevisions?.some(plan => plan.revisionId === revisionId),
  )
})

const landingSuggestionsHidden = computed(() => landingPrefilled.value)
const landingSuggestionsDisabled = computed(() => shouldDisableLandingSuggestions({
  landingPrefilled: landingPrefilled.value,
  composerText: inputText.value,
  attachmentCount: pendingAttachments.value.length,
}))

const queuedImageSendBlockedMessage = computed(() => {
  if (modelRoutingSettingsBusy.value) {
    return t('chat.composer.routingUpdateImageBlocked')
  }
  return modelRoutingMode.value === 'llm_ensemble' || modelRoutingMode.value === 'bloom_ensemble'
    ? t('chat.composer.ensembleImageUnsupported')
    : ''
})

const modelImageSendBlockedMessage = computed(() => {
  return hasSendableModelInputImageAttachment(pendingAttachments.value)
    ? queuedImageSendBlockedMessage.value
    : ''
})

const activeProjectStatusMessage = computed(() => {
  switch (activeWorkspaceStatus.value) {
    case 'resolving':
      return t('workspaces.activeProjectResolving')
    case 'unavailable':
      return t('workspaces.activeProjectUnavailable')
    case 'removed':
      return t('workspaces.activeProjectRemoved')
    case 'unknown':
    case 'error':
      return t('workspaces.activeProjectBlocksSending')
    default:
      return ''
  }
})

const activeProjectComposerBlockMessage = computed(() => {
  switch (activeWorkspaceStatus.value) {
    case 'resolving':
    case 'unavailable':
    case 'removed':
      return activeProjectStatusMessage.value
    default:
      return ''
  }
})

const unavailableReferenceMessage = computed(() => {
  const unavailable = contextRefs.value.find(ref => ref.unavailable)
  return unavailable
    ? t('chat.references.unavailableSendBlocked', {
        label: unavailable.label,
        reason: unavailable.unavailableReason || unavailable.id,
      })
    : ''
})

const composerSendBlockedMessage = computed(() =>
  (forkTransition.value
    ? t(
        forkTransition.value.phase === 'error'
          ? 'chat.forkOpenFailed'
          : forkTransition.value.phase === 'creating'
            ? 'chat.forkCreating'
            : forkTransition.value.phase === 'returning'
              ? 'chat.forkReturning'
              : 'chat.forkOpening',
      )
    : '')
  || unavailableReferenceMessage.value
  || modelImageSendBlockedMessage.value
  || liveSendBlockedReason.value
  || activeProjectComposerBlockMessage.value,
)

const sendButtonTitle = computed(() => {
  if (replanActive.value) return t('chat.plan.reviseSend')
  if (composerSendBlockedMessage.value) return composerSendBlockedMessage.value
  // 发送按钮是这一屏唯一必按的东西：产线挂着时让它的 tooltip 说出真实语义，
  // 而不是让用户去上方找一条可能收起的窄条。正在派单时说"在等回"，
  // 派不出去时**不**改这里（改了就等于宣称一个不会发生的派单），走降级 toast。
  if (line.armed.value && line.running.value) return t('chat.line.compose.dispatched')
  if (line.armed.value && !lineDegradationReason()) return t('chat.line.compose.armExplain')
  if (isCompactInFlightForCurrentSession()) return t('chat.sendQueuesUntilCompaction')
  if (isStreaming.value) {
    return busySendMode.value === 'steer' && composerSameTurnSteerAvailable.value
      ? t('chat.sendSteers')
      : t('chat.sendQueues')
  }
  return t('chat.send')
})

// 运行模式 / 沙箱设置 / 计划动作编排已迁入 useChatRunModeController；
// 以下 14 个函数被模板或 ChatView 其它逻辑引用，沿用控制器接线（另 2 个
// 内部助手 reportRunModePersistenceError / persistComposerRunMode 不导出）。
const {
  implementCurrentPlan,
  implementPlanInNewTask,
  reuseLastPlan,
  beginPlanRevision,
  cancelPlanRevision,
  cancelActivePlanRun,
  resumePlanRun,
  rollbackPlanRun,
  focusComposerAfterPlanRun,
  onComposerStop,
  setCollaborationMode,
  setComposerRunMode,
  cancelComposerSandboxSetup,
  confirmComposerSandboxSetup,
  runComposerSandboxSetupInBackground,
  setComposerModelRoutingMode,
  setComposerCodingModeEnabled,
} = useChatRunModeController(viewState, {
  chatPlans,
  sandboxSetupStore,
  sandboxSetupRecovery,
  onStop,
  pendingAttachments,
  liveSendBlockedReason,
  runModeLocked,
  setGlobalRunMode,
  setModelRoutingMode,
  setCodingModeEnabled,
  scheduleHistorySync,
  refreshRunModePreference,
})

const currentChatTitle = computed(() => {
  const firstUser = messages.value.find(msg => msg.role === 'user' && stripTimePrefix(msg.text || '').trim())
  if (firstUser) {
    return truncate(stripTimePrefix(firstUser.text).replace(/\s+/g, ' ').trim(), 28)
  }
  // 空会话此前把会话键尾段当标题渲染（真机实测标题是「聊天 8w1h8wxe」）——
  // 那串是内部 id 片段，对用户没有任何意义。没有消息时就说「新对话」，
  // 有消息时上面那条分支会立刻换成首句内容。
  return t('chat.newChat')
})

function focusComposer() {
  composerRef.value?.focusTextarea?.()
}

/** 落地页顶部的模型回显是只读的：点击后滚到输入框并打开唯一可写入口。 */
function openComposerModelPicker() {
  composerRef.value?.openModelPicker?.()
}

/**
 * 「下一步建议」只把提示词放进输入框，不替用户发送。
 * 已有草稿时追加而不是覆盖 —— 用户正在写的字不能被一个 chip 抹掉。
 */
function prefillComposerFromTurnSuggestion(prompt: string) {
  const text = prompt.trim()
  if (!text) return
  const current = inputText.value.trimEnd()
  if (!current.trim()) inputText.value = text
  else if (!current.includes(text)) inputText.value = `${current}\n${text}`
  focusComposer()
}

const chatMarkdownExport = useChatMarkdownExport({
  messages: renderedMessages,
  currentTitle: currentChatTitle,
  aiGeneratedLabel,
})
const { exportMarkdown } = chatMarkdownExport

const shareableMessageCount = computed(() => renderedMessages.value.filter(isShareableChatMessage).length)
const selectedShareCount = computed(() => selectedShareMessageIds.value.size)
const selectedShareMessages = computed(() =>
  renderedMessages.value.filter((message, index) =>
    isShareableChatMessage(message) && selectedShareMessageIds.value.has(chatMessageKey(message, index)),
  ),
)

/** 引用一条消息：把摘录作为 Markdown 引用块追加进输入框，发送权仍归用户。 */
function quoteMessage(message: ChatRenderedMessage) {
  const text = (message.text || '').trim()
  if (!text) return
  const excerpt = text.length > 1200 ? `${text.slice(0, 1200)}…` : text
  const quoted = excerpt.split('\n').map(line => `> ${line}`).join('\n')
  prefillComposerFromTurnSuggestion(`${quoted}\n\n`)
}

/** 批量复制：逐条保留角色与时间，正文按原样拼接。 */
async function copySelectedMessages() {
  const messages = selectedShareMessages.value
  if (!messages.length) return
  const body = messages
    .map(message => {
      const role = message.roleLabel || message.displayRole || message.role
      const stamp = message.timeStr ? ` · ${message.timeStr}` : ''
      return `${role}${stamp}\n${message.text || ''}`.trim()
    })
    .join('\n\n')
  try {
    await copyTextWithFallback(body)
    pushToast(t('chat.copied'), { tone: 'ok' })
  } catch {
    pushToast(t('chat.toast.copyFailed'), { tone: 'danger' })
  }
}

/** 批量导出：复用会话 Markdown 构建器，只把选中的消息写进文件。 */
function exportSelectedMessages() {
  const messages = selectedShareMessages.value
  if (!messages.length) return
  const markdown = buildChatMarkdown({
    title: currentChatTitle.value,
    exportedAt: new Date().toISOString(),
    messages,
    aiGeneratedLabel: aiGeneratedLabel.value,
  })
  downloadText(
    `Marguerite-chat-selected-${new Date().toISOString().slice(0, 10)}.md`,
    'text/markdown;charset=utf-8',
    markdown,
  )
}

/** 批量重跑：以选中的最后一条助手消息为锚，走既有 regenerate 路径。 */
function rerunSelectedTurn() {
  const anchor = [...selectedShareMessages.value]
    .reverse()
    .find(message => message.displayRole === 'assistant')
  if (!anchor) {
    pushToast(t('chat.shareSelectAssistant'), { tone: 'info' })
    return
  }
  endShareMode()
  regenerateMessage(anchor)
}

function copyLastAssistantReply() {
  const last = [...renderedMessages.value]
    .reverse()
    .find(message => message.displayRole === 'assistant' && !message.stopNotice)
  if (last) void copyMessage(last)
}

/* ── Helpers ───────────────────────────────────────────────────────── */

// readAuthToken 已抽出到 ./chat（views/chat/read-auth-token.ts），经顶部 import 消费。

// 运行模式 / 沙箱设置编排（reportRunModePersistenceError / persistComposerRunMode /
// setComposerRunMode / cancelComposerSandboxSetup / confirmComposerSandboxSetup /
// runComposerSandboxSetupInBackground / setComposerModelRoutingMode /
// setComposerCodingModeEnabled）已迁入 useChatRunModeController，经上方统一接线。

function onVoiceInput() {
  void toggleVoiceInput(appendComposerText)
}

// When voice isn't configured the mic button routes here instead of recording:
// tell the user what's missing and take them straight to the audio settings.
function onVoiceSetup() {
  pushToast(t('chat.toast.voiceSetupNeeded'), { tone: 'info' })
  router.push('/settings/capabilities').catch(() => {})
}

// P0-1c：鉴权失败（AUTH_FAILED）错误卡的两个操作。
// 「前往设置」直达模型服务设置页修复 Key；「重试」把上一条用户消息回填输入框并重新发送。
function openAuthSettings() {
  router.push('/settings/provider').catch(() => {})
}

async function retryAuthFailure() {
  // 发送侧幂等：优先复用失败轮次的 clientRequestId / clientMessageId，由网关
  // 幂等键阻断第二条用户消息落库（不再用「把文本塞回输入框再发一次」的方式）。
  const outcome = await chatSend.retryLastSend()
  if (outcome !== 'not_sent') return
  // 没有可复用的实时请求（例如刷新后）：不静默重发，避免制造重复历史；
  // 明确把原文放回输入框并告知用户「再发会新增一条记录」。
  const lastUser = [...messages.value].reverse().find((m) => m.role === 'user')
  const text = (lastUser?.text ?? '').trim()
  if (!text) return
  inputText.value = text
  autoResizeTextarea()
  pushToast(t('chat.errorCard.retryNeedsManualResend'), { tone: 'warn', duration: 7000 })
}

/**
 * T3：失败轮次的第三个出口 —— 「重发消息」。只把上一条用户消息原文回填输入框
 * （供编辑），**不自动发送**：刷新后的历史无法幂等重放，静默重发只会在服务端
 * 多出一条用户记录。与「重跑本轮」的区别是它不申请新的请求幂等键。
 */
function resendLastMessage() {
  const lastUser = [...messages.value].reverse().find((m) => m.role === 'user')
  const text = (lastUser?.text ?? '').trim()
  if (!text) return
  inputText.value = text
  autoResizeTextarea()
  pushToast(t('chat.errorCard.resendFilled'), { tone: 'info', duration: 6000 })
}

/**
 * B2：失败轮次卡片的「改计划」出口。目标是当前方案卡（会话里存在且可修订时），
 * 复用方案卡自身的 replan 通道（`beginPlanRevision`）—— 不新造第二套修订逻辑。
 * 没有方案卡时按钮不出现（`canReplan` 为 false），因此这里拿到的一定是有效目标。
 */
const failedTurnReplanTarget = computed<PlanCardActionTarget | null>(() => {
  const plan = currentPlan.value
  if (!plan || !plan.planId) return null
  return { planId: plan.planId, revisionId: currentPlanRevisionId.value || plan.revisionId }
})

function replanFromFailedTurn() {
  const target = failedTurnReplanTarget.value
  if (target) beginPlanRevision(target)
}

// B2「看日志」：失败轮次的技术细节落在日志页，直接跳过去比死路强。
function openTurnLogs() {
  router.push('/logs').catch(() => {})
}

/* ── Artifacts ─────────────────────────────────────────────────────── */

const sessionWorkbenchArtifacts = computed(() =>
  sessionArtifacts.value.filter(artifactUsesWorkbenchPreview),
)

const headerDeliverableCount = computed(() => sessionArtifacts.value.length)

const {
  downloadAttachment,
  downloadArtifact,
  openDeliverables,
  openArtifact,
  closeDeliverables,
  startShareMode,
  endShareMode,
  toggleShareMessage,
  saveShareImage,
  onShareDownload,
  onShareCopy,
  onShareSetTheme,
  closeSharePreview,
} = useChatArtifactShareController(viewState, {
  chatShareExport,
  artifactImageLightbox,
  workbenchStore,
  platform,
  workbenchEnabled,
  chatHeaderActionsRef,
  shareBannerRef,
  sessionArtifacts,
  sessionWorkbenchArtifacts,
  shareableMessageCount,
  readAuthToken,
})

/* 命令面板的会话内动作：只有 ChatView 挂载时才注册，离开聊天路由即注销，
   避免面板里出现「点了没反应」的死命令。 */
registerChatCommands({
  'focus-composer': focusComposer,
  'jump-latest': () => jumpToLatest(),
  'select-messages': startShareMode,
  'export-markdown': exportMarkdown,
  'copy-last-reply': copyLastAssistantReply,
})

// ── 右侧侧栏面板（计量条 / 文件更改 / 任务轴 / 产物追踪，分治迁出）──
// 依赖产物索引与打开动作，装配在两者就绪之后；模板引用名与迁移前一致。
const sidebarPanels = useChatSidebarPanels({
  rpc,
  sessionKey,
  messages,
  streamToolCalls: chatStream.streamToolCalls,
  sessionArtifacts,
  loadSessionArtifacts,
  isStreaming,
  streamArtifacts,
  openArtifact,
  openArtifactInSystem: (a) => artifactActions.openInSystem(a),
})
const {
  fileChangesOpen,
  fileChangesVisible,
  rightSidebarOpen,
  sidebarTasks,
  sidebarExecutions,
  taskAxisRunStatus,
  taskAxisUnavailable,
  sidebarChanges,
  onSidebarOpenArtifact,
  onSidebarOpenArtifactSystem,
  editingArtifact,
  onArtifactInlineSaved,
  sidebarDiagnostics,
  reloadSidebarArtifacts,
  staleKeys,
  liveKeys,
} = sidebarPanels
const sidebarSubagents = computed(() => subagentPanelEntries(renderedMessages.value))
// 右侧面板打开时，会话列是否向左让位。
//
// 判据刻意**不看视口断点**：`.content--chat` 的宽度已经扣掉了 docked 侧栏与
// 工作台占位，而面板宽度又是用户可拖的（280..55vw）。所以这里实测容器宽度，
// 与面板当前宽度一起交给 `chatSidePanelPlacement`：扣掉面板后仍有 ≥560px 才
// 并排（`--right-panel-w` = 面板宽）；否则聊天列保住整宽，面板改覆盖式抽屉
// （`--right-panel-w` = 0，RightSidebar 自身仍是 fixed 浮层）。
// 1024×768 + 文件树面板实测只剩 ~430px，正是这条规则要拦下的挤压。
const { width: rightPanelWidth, resizing: rightPanelResizing } = usePanelResize()
const chatRootRef = ref<HTMLElement | null>(null)
const chatFrameWidth = ref(0)
let chatFrameObserver: ResizeObserver | null = null

function measureChatFrameWidth() {
  const root = chatRootRef.value
  const parent = root?.parentElement
  if (!root || !parent) return
  const style = getComputedStyle(parent)
  const inner = parent.clientWidth
    - (Number.parseFloat(style.paddingLeft) || 0)
    - (Number.parseFloat(style.paddingRight) || 0)
  chatFrameWidth.value = Math.max(0, inner)
}

const rightPanelPlacement = computed(() => chatSidePanelPlacement(
  chatFrameWidth.value,
  rightPanelWidth.value,
))
const rightPanelReserve = computed(() => (
  rightSidebarOpen.value
    ? chatSidePanelReserve(chatFrameWidth.value, rightPanelWidth.value)
    : 0
))

/** 检查器头部的「工作台」入口：有可打开的产物或已有工作台项才可用。 */
const inspectorWorkbenchAvailable = computed(() => (
  workbenchEnabled.value
  && (workbenchStore.activeItem !== null || sessionArtifacts.value.length > 0)
))
const workbenchActive = computed(() =>
  workbenchStore.expanded && workbenchStore.activeItem !== null)

/** 检查器 → 宽工作台升级：同一右槽，先打开首个产物，再切换面板类型。 */
function openInspectorWorkbench() {
  if (!inspectorWorkbenchAvailable.value) return
  if (!workbenchStore.activeItem) {
    const artifact = sessionArtifacts.value[0]
    if (!artifact) return
    const opened = workbenchStore.openItem(createArtifactPreviewWorkbenchItem({
      artifact,
      navigationArtifacts: sessionArtifacts.value,
      nativeHtml: false,
      sessionKey: sessionKey.value,
    }))
    if (!opened) return
  } else if (!workbenchStore.expanded) {
    workbenchStore.setExpanded(true)
  }
  shellStore.upgradeToWorkbench()
}

// 同一右槽单面板：工作台一打开，检查器让位；工作台关闭后回落到原标签/宽度。
// 只有「检查器原本打开」时才升级，避免从其他入口打开工作台后凭空弹出检查器。
watch(
  workbenchActive,
  (open) => {
    if (open) {
      if (shellStore.rightOpen && shellStore.rightPanel === 'inspector') {
        shellStore.upgradeToWorkbench()
      }
      return
    }
    if (shellStore.rightOpen && shellStore.rightPanel === 'workbench') {
      shellStore.collapseWorkbench()
    }
  },
)
const chatDockPlan = computed(() => shellDockPlan({
  containerWidth: shellViewportWidth.value,
  containerHeight: shellViewportHeight.value,
  topbarHeight: dockTopbarHeight.value,
  mode: shellStore.dockMode,
}))
const chatDockHeight = computed(() => chatDockPlan.value.height)

/* 上拉面板的快捷键提示/ARIA 跟随用户改键，不写死 Ctrl+Shift+J。
   打开/关闭都只改 store；焦点归还统一回到底栏可见入口（若入口不存在，
   例如路由切换中，则保持当前焦点不动）。 */
const shortcutsStore = useShortcutsStore()
const shellMac = isMacPlatform()
const bottomSheetBinding = computed(() => shortcutsStore.effectiveBinding('toggle-bottom-panel'))
const bottomSheetShortcutHint = computed(() => formatBinding(bottomSheetBinding.value, shellMac))
const bottomSheetAriaShortcut = computed(() => bindingToAriaKeyshortcuts(bottomSheetBinding.value, shellMac))

function openBottomSheetFromDock() {
  shellStore.openBottomSheet()
}

function closeBottomSheetFromSheet() {
  shellStore.closeBottomSheet()
  // 两级延后：nextTick 让 v-if 移除与 inert 解除完成，setTimeout(0) 再避开
  // 浏览器对“被移除的关闭按钮”做的默认 focus 重置。
  void nextTick(() => {
    window.setTimeout(() => {
      document.querySelector<HTMLElement>('[data-testid="dock-pullup"]')?.focus()
    }, 0)
  })
}
const chatRootStyle = computed(() => ({
  fontSize: chatFontPx.value,
  '--right-panel-w': `${rightPanelReserve.value}px`,
  // 悬浮输入框是 absolute bottom:0；有底栏时把它抬起，避免盖住停靠区头部。
  '--chat-dock-h': `${chatDockHeight.value}px`,
}) as Record<string, string>)
onMounted(() => {
  measureChatFrameWidth()
  syncShellViewport()
  window.addEventListener('resize', syncShellViewport)
  if (typeof ResizeObserver === 'undefined') return
  const parent = chatRootRef.value?.parentElement
  if (!parent) return
  chatFrameObserver = new ResizeObserver(measureChatFrameWidth)
  chatFrameObserver.observe(parent)
})
onUnmounted(() => {
  chatFrameObserver?.disconnect()
  chatFrameObserver = null
  window.removeEventListener('resize', syncShellViewport)
})
// 晚绑回填：RPC 订阅接线先持占位，此处立即接管真实处理器。
onArtifactUpdated = sidebarPanels.onArtifactUpdated
// 双轨打开（系统程序优先，缺实现时由侧栏面板回退 Gateway 启动器/应用内预览）
const artifactActions = useArtifactActions({ rpc })


watch(sessionArtifacts, artifacts => {
  if (!sessionKey.value) return
  artifactImageLightbox.updateNavigation(artifacts, sessionKey.value)
  if (!workbenchEnabled.value) return
  for (const item of workbenchStore.items) {
    if (
      item.kind !== 'artifact-preview'
      || item.scope.type !== 'session'
      || item.scope.id !== sessionKey.value
    ) continue
    const artifact = artifactFromWorkbenchItem(item)
    if (!artifact) continue
    workbenchStore.updateItem(createArtifactPreviewWorkbenchItem({
      artifact,
      navigationArtifacts: artifacts,
      nativeHtml: item.hostKind === 'native-webcontents',
      sessionKey: sessionKey.value,
    }))
  }
})

/* ── Fork ──────────────────────────────────────────────────────────── */

// Fork orchestration lives in useChatForkController. The three watchers below
// (route.query.session hand-off, history status, live phase) still register in
// ChatView because it owns the lifecycle, but their bodies only call back into
// the controller — no fork state is mutated inline anymore.
// clearForkTransition / isForkTransitionActive / failForkTransition are
// intentionally not destructured: after the watcher bodies moved into the
// controller they have no remaining call site in this assembly layer.
const {
  retryForkTransition,
  returnToForkParent,
  forkConversation,
  resumeSandbox,
  applyForkRouteHandoff,
  syncForkFromHistoryStatus,
  syncForkFromLivePhase,
} = useChatForkController(viewState, {
  rpc,
  router,
  forkTransitionLifetime,
  isViewActive: () => chatViewActive,
  isViewDisposed: () => chatViewDisposed,
  readSessionFromUrl,
  renderedMessages,
  isStreaming,
  livePhase,
  historySessionKey,
  historyState,
  retryHistory,
  retryLive,
})

const {
  copyState: sessionCopyState,
  copyIconName: sessionCopyIcon,
  copyLiveText: sessionCopyLiveText,
  onCopyClick: onSessionCopyClick,
} = useCopyFeedback(async () => {
  if (!sessionKey.value) return false
  try {
    await copyTextWithFallback(sessionKey.value)
    return true
  } catch {
    pushToast(t('chat.toast.copyFailed'), { tone: 'danger' })
    return false
  }
})

// The export composable owns all filename composition and slugging (it is
// CJK-aware). Hand it the raw human title and nothing else — pre-mangling here
// (e.g. stripping non-ASCII) would erase Chinese titles before the slugger sees
// them, and pre-composing a filename only forced the composable to take it back
// apart.
function shareTitle(): string {
  return currentChatTitle.value
}

/* ── Streaming ─────────────────────────────────────────────────────── */

// scrollToBottom 已迁入 useChatComposerController。

function onThreadScroll() {
  const el = threadRef.value
  if (!el) return
  const gap = el.scrollHeight - el.scrollTop - el.clientHeight
  historyNavigationScrollLock.updateFromScroll(gap)
  if (gap > ERROR_CARD_NEAR_BOTTOM_PX) errorCardReadingSuppressed.value = false
  if (isNewChatLanding.value || !composerFxEnabled.value) {
    resetComposerRetraction()
    return
  }
  const wasCollapsed = composerCollapsed.value
  composerCollapsed.value = composerRetraction.observe({
    scrollTop: el.scrollTop,
    bottomGap: gap,
    intent: currentThreadScrollIntent(),
    canCollapse: !slashOpen.value && (composerRef.value?.canCollapse() ?? true),
    navigationLocked: historyNavigationScrollLock.locked,
  })
  if (composerCollapsed.value !== wasCollapsed) clearPendingComposerScrollIntent()
  scheduleErrorCardMeasure()
}

function onThreadWheel(event: WheelEvent) {
  if (event.deltaY === 0) return
  markThreadScrollIntent(event.deltaY < 0 ? 'up' : 'down')
}

function onThreadPointerMove(event: PointerEvent) {
  if (event.buttons !== 0 || event.pointerType === 'touch') {
    markThreadScrollIntent('either')
  }
}

function onThreadScrollKeydown(event: KeyboardEvent) {
  if (event.target !== event.currentTarget) return
  const up = event.key === 'ArrowUp'
    || event.key === 'PageUp'
    || event.key === 'Home'
    || (event.key === ' ' && event.shiftKey)
  const down = event.key === 'ArrowDown'
    || event.key === 'PageDown'
    || event.key === 'End'
    || (event.key === ' ' && !event.shiftKey)
  if (up || down) markThreadScrollIntent(up ? 'up' : 'down')
}

function syncComposerRetractionFromThread() {
  const el = threadRef.value
  if (!el) return
  clearPendingComposerScrollIntent()
  const gap = el.scrollHeight - el.scrollTop - el.clientHeight
  historyNavigationScrollLock.updateFromScroll(gap)
  composerCollapsed.value = composerRetraction.observe({
    scrollTop: el.scrollTop,
    bottomGap: gap,
    intent: null,
    canCollapse: !slashOpen.value && (composerRef.value?.canCollapse() ?? true),
    navigationLocked: false,
  })
  scheduleErrorCardMeasure()
}

function onHistoryNavigate() {
  cancelAnchorStabilization()
  syncComposerRetractionFromThread()
  historyNavigationScrollLock.start()
}

function onHistoryNavigateEnd() {
  historyNavigationScrollLock.finish()
  // Smooth-scroll frames and the final arrival are navigation, not transcript
  // browsing gestures. Establish a baseline without toggling the composer.
  syncComposerRetractionFromThread()
  if (autoScroll.value) expandComposer()
}

// Show the jump-to-latest affordance whenever the reader has scrolled up off the
// live edge (autoScroll releases at gap >= 60) and there is content to return to.
// Re-pinning autoScroll lets the stream resume following the bottom.
const showJumpToLatest = computed(() => !autoScroll.value && messages.value.length > 0)
function jumpToLatest() {
  cancelAnchorStabilization()
  historyNavigationScrollLock.finish()
  expandComposer()
  autoScroll.value = true
  scrollToBottom()
}

/* ── Textarea ──────────────────────────────────────────────────────── */

// 拖拽 / 剪贴板 编排（onChatDragEnter / onChatDragOver / onChatDragLeave /
// onChatDrop / onDocumentPaste）已迁入 useChatDragClipboardController，经装配层统一接线
// （模板 @drag* 绑定与 onMounted 内 useDocumentEvent('paste', …) 注册均指向解构出的同名绑定）。

function autoResizeTextarea() {
  composerRef.value?.resizeTextarea()
}

/* ── Document keydown (ESC) ────────────────────────────────────────── */

// onDocumentKeydown 横跨 share 模式 / 待发送队列 / 停止逻辑，属高危跨切面全局处理，
// 按"不盲拆高危"原则保留在本视图。

function onDocumentKeydown(e: KeyboardEvent) {
  if (e.key !== 'Escape') return
  if (e.defaultPrevented) return
  if (hasOpenDialogLayer()) return

  // The share preview modal owns Escape while it is open: it closes only the
  // preview (share mode stays active) via its own handler, so bail here and let
  // it run rather than tearing down the whole share mode underneath it.
  if (sharePreview.value) return

  if (shareMode.value) {
    e.preventDefault()
    endShareMode()
    return
  }

  const target = e.target
  const editableTarget = target instanceof HTMLInputElement
    || target instanceof HTMLSelectElement
    || (target instanceof HTMLTextAreaElement && !composerRef.value?.isTextareaFocused())
    || (target instanceof HTMLElement && target.isContentEditable)
  if (editableTarget) return

  if (canStop.value) {
    e.preventDefault()
    onComposerStop()
    return
  }

  if (pendingQueue.value.length > 0 && !composerRef.value?.isTextareaFocused()) {
    e.preventDefault()
    popAllPendingIntoComposer()
  }
}

/* ── Lifecycle ─────────────────────────────────────────────────────── */

// One-shot composer prefill carried in history state (the Sessions Hub task
// input navigates here with it). Consumed on draft entry so reload or
// back/forward does not re-apply the text.
// 项目 / 草稿编排（cancelActiveProjectValidation / openProjectPicker / chooseProjectPath /
// closeProjectDraft / validateActiveProjectBeforeSend / consumeDraftPrefill /
// draftProjectHydrationIsCurrent / syncDraftProjectFromRoute / enterDraft）已迁入
// useChatProjectController，经装配层 chatSessionRuntime 之后统一接线。

let chatViewActive = false

onMounted(async () => {
  chatViewActive = true
  chatViewDisposed = false
  void refreshEffortWire()
  const initialRouteFullPath = route.fullPath
  // Initialize session key. Without an explicit ?session= the view opens as a
  // draft instead of restoring a previous session.
  const initialSession = resolveInitialSession()
  sessionKey.value = initialSession.sessionKey
  void refreshInterruptedCheckpoint(sessionKey.value)
  let initialDraftProjectGeneration: number | null = null
  let initialAutoSendSnapshot: {
    text: string
    revision: number
    attachments: Attachment[]
  } | null = null
  if (initialSession.draft) {
    pendingSessionIntent.value = 'new_chat'
    initialDraftProjectGeneration = draftProjectHydration.begin()
    // Apply the hand-off before any asynchronous project/live work. A later
    // completion must never overwrite text the operator typed while waiting.
    consumeDraftPrefill()
    if (pendingAutoSend.value) {
      initialAutoSendSnapshot = {
        text: pendingAutoSend.value,
        revision: composerRevision.value,
        attachments: [...pendingAttachments.value],
      }
    }
  } else {
    activeProjectWorkspace.beginSessionResolution(initialSession.sessionKey)
    persistSession(sessionKey.value, { updateRoute: false, source: 'chatView.initialSession' })
  }

  // Load elevated mode
  loadElevatedMode()

  unsubs.push(rpc.on(
    'sandbox.run_mode.preference.changed',
    payload => applyRunModePreferenceChanged(payload),
  ))

  // 回合结束桌面通知（turn-ended）。判据全在 composable 里：
  // 仅桌面壳、窗口不聚焦、用户未关闭、且非 aborted。发不出去也不打扰主流程。
  // 用 `text_snapshot`（`chat.done` 的权威快照）而不是 UI 里最后一条消息：
  // 后者在流式收尾/history 替换的时序里可能还没落位。
  unsubs.push(rpc.on('chat.done', (payload) => {
    const p = (payload || {}) as {
      reason?: string
      text_snapshot?: string
      textSnapshot?: string
      text?: string
      session_key?: string
      sessionKey?: string
      key?: string
    }
    // Side-chat turns share the WS bus. They must not fire the main turn-ended
    // notification or refresh the main session's usage/pressure. Legacy frames
    // without a session key still count as the current session.
    const doneSession = String(p.session_key ?? p.sessionKey ?? p.key ?? '')
    if (doneSession && doneSession !== sessionKey.value) return
    const body = p.text_snapshot ?? p.textSnapshot ?? p.text ?? ''
    void notifyTurnEnded({ text: body, reason: p.reason })
    // 每回合结束后刷新用量/上下文压力：此前只在 config.get 时拉一次，
    // 长会话里 chip 会一直停在旧压力值（等于不告警）。
    void loadCurrentSessionUsage()
  }))

  // 侧栏「清空对话」：App.vue 调完 `sessions.reset` 后派发本窗口事件。只有
  // 当前会话要清视图 —— 别的会话没有渲染在这里，下次进入时历史本来就是空的。
  const onLocalSessionReset = (event: Event) => {
    const detail = localSessionResetDetail(event)
    if (!detail || !detail.keys.includes(sessionKey.value)) return
    resetSessionView()
  }
  window.addEventListener(LOCAL_SESSION_RESET_EVENT, onLocalSessionReset)
  unsubs.push(() => window.removeEventListener(LOCAL_SESSION_RESET_EVENT, onLocalSessionReset))

  // ≤820px 右侧浮条隐藏后，顶栏溢出菜单与 composer「更多」都经这个事件打开
  // 右侧工作台；落点仍是 focusSidebarTab（打开面板 + 切到文件树），不分叉。
  const onChatWorkbenchOpen = (event: Event) => {
    const tab = (event as CustomEvent<ChatWorkbenchOpenDetail>).detail?.tab
    if (
      tab === 'context'
      || tab === 'files'
      || tab === 'changes'
      || tab === 'evidence'
      || tab === 'subagents'
      || tab === 'artifacts'
    ) {
      focusSidebarTab(tab)
      return
    }
    // 旧事件值（tree / tasks）→ 新主标签，避免旧入口打开空白面板。
    if (tab === 'tree') {
      focusSidebarTab('files')
      return
    }
    if (tab === 'tasks') {
      focusSidebarTab('evidence')
      return
    }
    focusSidebarTab('files')
  }
  window.addEventListener(CHAT_WORKBENCH_OPEN_EVENT, onChatWorkbenchOpen)
  unsubs.push(() => window.removeEventListener(CHAT_WORKBENCH_OPEN_EVENT, onChatWorkbenchOpen))

  // Register event handlers before sessions.messages.subscribe can replay
  // buffered events, then start the two critical phases before any optional
  // config, usage, slash-command, or project-list RPC can enter the Gateway's
  // serialized dispatch queue.
  unsubs.push(chatRpcSubscriptions.subscribe())
  // Route-surviving subscription: kept alive across unmount (see globalRpcUnsub).
  globalRpcUnsub = globalRpcSubscriptions.subscribe()
  unsubs.push(chatApprovals.subscribe())
  unsubs.push(metaRuns.subscribe())
  unsubs.push(chatPlans.subscribe())
  unsubs.push(chatEscalations.subscribe())
  // P2·E 编排活动日志：常驻订阅 agent.started/stopped，供状态条实时展示。
  unsubs.push(orchActivity.subscribe())
  // 编排执行时间线：后端 `ProgressReporter` 把 member / tool 过程发到本会话
  // （`session.event.progress`，payload.kind = orchestration），这里接住并渲染。
  unsubs.push(rpc.on('session.event.progress', (payload: unknown, meta?: unknown) => {
    orchestrationRunsModel.handleFrame({
      payload: (payload ?? undefined) as Record<string, unknown> | undefined,
      meta: (meta ?? undefined) as { session?: string } | undefined,
    })
  }))
  // 编排终态对账：进度帧可能永久丢失（真机 2026-10-24 —— 卡片停在「运行中 31s」，
  // 独立 WS 客户端却收到了 run_completed）。原因可能是服务端写超时拆链、客户端 seq 断档
  // 重连，而网关不做进度补发。这里在「仍有 running 的编排」时每 20s 拉一次
  // `orchestration.status`（每个 run 的最后一条编排帧），只接受**终态帧**（幂等）：
  // 一旦确认已完成/失败，卡片就收敛，不再依赖「终态帧刚好在线」。
  // 没有 running 时该定时器零开销（一次数组遍历即返回）。
  const reconcileOrchestration = async (): Promise<void> => {
    const running = orchestrationRuns.value.filter(run => run.status === 'running')
    if (!running.length) return
    try {
      const res = await rpc.call<{
        runs?: Array<{ phase?: string; payload?: unknown; runId?: unknown }>
        coveredSince?: unknown
        historyOldest?: unknown
      }>(
        'orchestration.status',
        { sessionKey: sessionKey.value },
        // 对账是尽力而为：断线时不进 outbox（否则每 20s 堆一条永不结束的请求），
        // 也不能让慢网关把 UI 拖住。
        { timeoutMs: 8_000, queue: false },
      )
      const rows = res?.runs ?? []
      const seen = new Set<string>()
      for (const row of rows) {
        const phase = typeof row.phase === 'string' ? row.phase : ''
        if (typeof row.runId === 'string') seen.add(row.runId)
        if (phase !== 'run_completed' && phase !== 'run_failed') continue
        orchestrationRunsModel.handleFrame({
          payload: (row.payload ?? undefined) as Record<string, unknown> | undefined,
          meta: { session: sessionKey.value },
        })
      }
      // 覆盖窗口已包含该 run 的起点、服务端却完全没有它的任何帧 → 这条记录已经不存在了
      // （网关重启 / 后台任务被 kill / 进程崩溃）。如实收口为失败，不让卡片无限转圈。
      // `historyOldest` 是缓冲里最旧一条的时间：比它还早的 run 可能只是被 2000 条上限挤掉，
      // 不能据此判死（否则高频会话里仍在跑的长任务是会被误判）。
      const sinceMs = typeof res?.coveredSince === 'string' ? Date.parse(res.coveredSince) : Number.NaN
      const oldestMs = typeof res?.historyOldest === 'string' ? Date.parse(res.historyOldest) : Number.NaN
      const floorMs = Math.max(
        Number.isFinite(sinceMs) ? sinceMs : Number.NEGATIVE_INFINITY,
        Number.isFinite(oldestMs) ? oldestMs : Number.NEGATIVE_INFINITY,
      )
      if (Number.isFinite(floorMs)) {
        for (const run of running) {
          if (seen.has(run.runId) || run.startedAtMs < floorMs) continue
          orchestrationRunsModel.markRunLost(run.runId, t('chat.orchestration.runStateLost'))
        }
      }
    } catch (error) {
      // 对账失败不打断对话：下一轮再试；旧网关不支持该方法时也会落到这里。
      console.warn('[chat-view] 编排状态对账失败，下一轮重试', error)
    }
  }
  orchestrationReconcileTimer = setInterval(() => { void reconcileOrchestration() }, 20_000)
  unsubs.push(() => {
    if (orchestrationReconcileTimer !== null) {
      clearInterval(orchestrationReconcileTimer)
      orchestrationReconcileTimer = null
    }
  })
  // 重连成功立刻对一次：断线窗口内的终态帧不会补发，只能靠这一次查询收敛。
  watch(() => rpc.isConnected, (connected) => {
    if (connected) void reconcileOrchestration()
  })
  const sessionBootstrap = startSessionBootstrap({
    includeHistory: !initialSession.draft,
  })
  const initialDraftProjectSync = initialDraftProjectGeneration === null
    ? Promise.resolve(true)
    : sessionBootstrap.live.then(() =>
        syncDraftProjectFromRoute(initialDraftProjectGeneration!),
      )

  // Provisional Meta draft discovery is detached from the critical bootstrap.
  // It may rebind only an untouched draft and never delays ordinary chat.
  if (initialSession.draft) metaDraftRecovery.start(draftAgentId())
  const initialMetaSessionKey = sessionKey.value
  void sessionBootstrap.live.then((outcome) => {
    if (
      outcome.authoritative
      && chatViewActive
      && sessionKey.value === initialMetaSessionKey
    ) {
      if (initialSession.draft) metaDraftRecovery.retry(draftAgentId())
      return Promise.all([
        metaRuns.hydrateRecovery(),
        restoreDurableMetaControls(initialMetaSessionKey),
      ])
    }
  }).catch((error: unknown) => {
    console.warn(
      'Initial Meta recovery failed:',
      error instanceof Error ? error.message : error,
    )
  })
  // The entire dock can grow through attachments, pending work, and textarea
  // autoresize. Publish its real height locally so the thread always reserves
  // exactly enough clearance for the floating surface.
  const composerDock = composerRef.value?.composerElement()?.parentElement ?? null
  if (composerDock && typeof ResizeObserver !== 'undefined') {
    const publishComposerDockHeight = () => {
      const height = Math.ceil(composerDock.getBoundingClientRect().height)
      // 阅读态会把 dock 收起；这里只在「自然展开态」缓存高度，供
      // measureErrorCardReading 判断展开态是否本来就放得下错误卡。
      if (!composerCollapsedForUi.value && height > 0) expandedComposerDockHeight = height
      if (height === lastComposerDockHeight) {
        scheduleErrorCardMeasure()
        return
      }
      lastComposerDockHeight = height
      threadRef.value?.style.setProperty('--composer-dock-h', `${height}px`)
      scheduleErrorCardMeasure()
      if (autoScroll.value && composerDockPinFrame === null) {
        composerDockPinFrame = requestAnimationFrame(() => {
          composerDockPinFrame = null
          const thread = threadRef.value
          if (thread && autoScroll.value) thread.scrollTop = thread.scrollHeight
        })
      }
    }
    composerDockResizeObserver = new ResizeObserver(publishComposerDockHeight)
    composerDockResizeObserver.observe(composerDock)
    publishComposerDockHeight()
  }
  observeErrorCard()
  measureErrorCardReading()
  window.addEventListener('resize', onErrorCardViewportResize)

  // Focus textarea on desktop
  if (isDesktopViewport.value) {
    composerRef.value?.focusTextarea()
  }

  if (initialDraftProjectGeneration !== null) {
    const synced = await initialDraftProjectSync
    if (synced && shouldCanonicalizeInitialDraftRoute({
      disposed: chatViewDisposed,
      initialFullPath: initialRouteFullPath,
      currentFullPath: route.fullPath,
      currentPathIsDraft: isDraftRoute(),
      hasLegacyNewChatQuery: hasLegacyNewChatQuery(),
    })) {
      goToDraft({ replace: true })
    }
  }

  // Sessions Hub "Start task" hand-off: send the prefilled draft in one step.
  // Wait for the subscription first so the first turn streams into this view
  // rather than being missed before sessions.messages.subscribe registers.
  if (pendingAutoSend.value && initialAutoSendSnapshot) {
    const text = initialAutoSendSnapshot.text
    const autoSendSessionKey = sessionKey.value
    const autoSendGeneration = sessionBootstrap.generation
    const subscription = await sessionBootstrap.live
    pendingAutoSend.value = ''
    const composerUnchanged = autoSendDraftIsUnchanged(
      text,
      inputText.value,
      initialAutoSendSnapshot.attachments,
      pendingAttachments.value,
      initialAutoSendSnapshot.revision,
      composerRevision.value,
    )
    if (
      !chatViewDisposed
      && sessionKey.value === autoSendSessionKey
      && isSessionBootstrapCurrent(autoSendGeneration, autoSendSessionKey)
      && subscription.authoritative
      && livePhase.value === 'ready'
      && composerUnchanged
    ) {
      sendAutomaticInput()
    } else {
      // Fail closed: the Sessions Hub hand-off remains an editable draft. The
      // inline live-recovery state owns retry and explains why sending paused.
      composerRef.value?.focusTextarea()
    }
  }
})

onUnmounted(() => {
  chatViewActive = false
  chatViewDisposed = true
  // 上拉面板是 per-view 的；路由离开时收起，避免下次进入聊天页凭空弹出。
  shellStore.closeBottomSheet()
  forkTransitionLifetime.dispose()
  forkTransition.value = null
  durableRecoveryGeneration += 1
  metaDraftRecovery.invalidate()
  draftProjectHydration.invalidate()
  cancelSessionBootstrap()
  releaseOptionalRpcAdmission?.()
  releaseOptionalRpcAdmission = null
  cancelActiveProjectValidation()
  clearExecutionDockHideTimer()
  cancelHistoryAutoRetry()
  unsubs.forEach(fn => fn())
  unsubs = []
  // NOTE: `globalRpcUnsub` is intentionally NOT invoked here. The route-surviving
  // session/task/ensemble_progress subscriptions must keep firing after ChatView
  // leaves the route so the sidebar session list and run-status keep updating in
  // real time. The handle is retained (read below) so it outlives the view.
  void globalRpcUnsub
  cleanupPendingQueue()
  cleanupHistory()
  cleanupSessionArtifacts()
  cleanupStream()
  cleanupCompaction()
  cleanupVoiceInput()
  chatApprovals.cleanup()
  metaRuns.cleanup()
  if (composerDockResizeObserver) {
    composerDockResizeObserver.disconnect()
    composerDockResizeObserver = null
  }
  if (composerDockPinFrame !== null) {
    cancelAnimationFrame(composerDockPinFrame)
    composerDockPinFrame = null
  }
  if (errorCardResizeObserver) {
    errorCardResizeObserver.disconnect()
    errorCardResizeObserver = null
  }
  observedErrorCard = null
  if (errorCardMeasureFrame !== null) {
    cancelAnimationFrame(errorCardMeasureFrame)
    errorCardMeasureFrame = null
  }
  window.removeEventListener('resize', onErrorCardViewportResize)
  clearPendingComposerScrollIntent()
  threadRef.value?.style.removeProperty('--composer-dock-h')
  // Drop any live share-preview object URL so the blob can be reclaimed.
  if (sharePreview.value) {
    URL.revokeObjectURL(sharePreview.value.url)
    sharePreview.value = null
  }
})

useDocumentEvent('paste', onDocumentPaste)
useDocumentEvent('keydown', onDocumentKeydown)

// Watch for route changes
watch(() => route.query.session, async (newSession) => {
  durableRecoveryGeneration += 1
  metaDraftRecovery.invalidate()
  applyForkRouteHandoff(newSession)
  if (newSession && typeof newSession === 'string') {
    recordSessionNavigationDiag('route.query.session', {
      from: sessionKey.value,
      to: newSession,
      routeSession: newSession,
    })
    await switchToSession(newSession)
  }
})

// A route switch briefly retains the parent's terminal history status. Require
// the history composable to bind to the child key before treating `ready` as
// hand-off completion, otherwise the preview would disappear one tick early.
watch(
  () => [
    sessionKey.value,
    historySessionKey.value,
    historyState.value.initialLoadStatus,
  ] as const,
  ([activeKey, loadedKey, status]) => {
    syncForkFromHistoryStatus(activeKey, loadedKey, status)
  },
)

watch(
  () => [sessionKey.value, livePhase.value] as const,
  ([activeKey, phase]) => {
    syncForkFromLivePhase(activeKey, phase)
  },
)

// Entering the draft route resets to a clean draft for the requested agent.
watch(() => [route.path, route.query.agent, route.query.project], async () => {
  durableRecoveryGeneration += 1
  metaDraftRecovery.invalidate()
  const generation = draftProjectHydration.begin()
  if (!isDraftRoute()) return
  if (!await syncDraftProjectFromRoute(generation)) return
  enterDraft()
  metaDraftRecovery.start(draftAgentId())
})

watch(inputText, (value) => {
  if (value.length > 0) markProvisionalDraftUsed()
}, { flush: 'sync' })

watch(() => pendingAttachments.value.length, (count) => {
  if (count > 0) markProvisionalDraftUsed()
}, { flush: 'sync' })

watch(() => pendingQueue.value.length, (count) => {
  if (count > 0) markProvisionalDraftUsed()
}, { flush: 'sync' })

// Explicit new-task actions must reset even when navigation targets the exact
// draft URL already on screen (for example, clicking the same project pencil).
watch(freshTaskDraft.request, request => {
  if (!request) return
  draftProjectHydration.invalidate()
  landingPrefilled.value = false
  if (request.workspaceId && rpc.canChooseProject) {
    const workspace = projectWorkspaces.byId.value.get(request.workspaceId)
    if (workspace) {
      activeProjectWorkspace.beginProjectDraft(activeSnapshot(workspace))
    } else {
      activeProjectWorkspace.beginUnknownProjectDraft(request.workspaceId)
    }
  } else {
    activeProjectWorkspace.clearDraft()
  }
  startDraftSession(request.agentId)
  if (isDesktopViewport.value) composerRef.value?.focusTextarea()
})

watch(projectWorkspaces.workspaces, workspaces => {
  if (!rpc.canManageProjectWorkspaces) return
  const workspaceId = boundWorkspaceId.value
  if (!workspaceId) return
  const workspace = workspaces.find(item => item.id === workspaceId) || null
  activeProjectWorkspace.applyWorkspaceRefresh(
    workspace ? activeSnapshot(workspace) : null,
  )
})

watch(
  () => rpc.canChooseProject,
  allowed => {
    if (allowed) return
    projectPickerOpen.value = false
    if (!isDraftRoute() || !readProjectFromUrl()) return
    activeProjectWorkspace.clearDraft()
    freshTaskDraft.requestFreshTask(draftAgentId())
    goToDraft({
      agentId: draftAgentId(),
      projectId: null,
      replace: true,
    })
  },
)

// Legacy ?newChat=1 / ?new=1 links land on the draft route, then the params disappear.
watch(() => [route.query.newChat, route.query.new], () => {
  if (hasLegacyNewChatQuery()) goToDraft({ replace: true })
})

watch(sessionKey, () => {
  providerNetworkState.value = null
  interruptedTurn.value = null
  pendingForkBeforeMessageId.value = null
  // Retire any in-flight page walk and clear the old Session before starting
  // the new one, so a late response cannot leak deliverables across tabs/routes.
  resetSessionArtifacts()
  if (workbenchEnabled.value) workbenchStore.setSessionScope(sessionKey.value || null)
  if (shareMode.value) endShareMode()
  deliverablesOpen.value = false
  if (sessionKey.value && pendingSessionIntent.value !== 'new_chat') void loadSessionArtifacts()
})

// Hello refreshes method capabilities on reconnect. Retry the durable index
// for the current Session then; older gateways simply remain on history/live.
watch(() => rpc.state, (state, previous) => {
  if (
    state === 'connected'
    && previous !== 'connected'
    && sessionKey.value
    && pendingSessionIntent.value !== 'new_chat'
  ) {
    void loadSessionArtifactsAfterReconnect()
  }
})

watch(shareableMessageCount, (count) => {
  if (count === 0 && shareMode.value) endShareMode()
})

// Router-led turns hold the live answer/activity reveal back for [MIN,MAX] ms,
// then mount a block of content at once. Re-pin the thread on that reveal so it
// lands at the bottom instead of below the fold.
watch(answerRevealOpen, (open) => {
  if (open && autoScroll.value) scrollToBottom()
})

// An approval/clarify interrupt is a user-blocking control, not answer content.
// Reveal it immediately, re-pin the live edge, and keep it outside the
// collapsible activity surface so it cannot disappear while the backend waits.
watch(
  () => visiblePendingInterruptKeys.value,
  (keys, previousKeys = []) => {
    if (!keys.some(key => !previousKeys.includes(key))) return
    revealNow()
    autoScroll.value = true
    scrollToBottom()
  },
  { flush: 'post' },
)
</script>

<style scoped src="../styles/chat-view.css"></style>

<style scoped>
/* 右侧面板打开且可用宽度足够（扣掉面板仍有 ≥560px）→ 会话列向左平滑收缩
   （面板是 fixed 浮层，用 margin 让它真正让位，而不是被盖住）。宽度不够时
   ChatView 把 `--right-panel-w` 置 0，面板改为覆盖式抽屉，聊天列保住整宽。
   ⚠️ 这里**不再叠加** `--workbench-inset-right`：工作台 split 模式下它已经是
   `.app-workspace` 的 flex 子项，`.content` 的宽度早已扣掉它；再乘一次会让
   1440 下 chat 宽变 1px（2026-11-02 实测）。overlay 模式下该变量为 0。
   拖动分割线时关掉过渡，否则会话列会「追」着指针慢半拍。
   用户开了「减少动态效果」→ 直接瞬移，不做收缩动画。 */
.chat {
  margin-right: var(--right-panel-w, 0px);
  transition: margin-right var(--dur-base, 200ms) var(--ease-standard);
}
/* 底栏展开/收起时，悬浮输入框随之上移，始终停在停靠区上方而不是压住它。 */
.chat.chat--composer-floating .chat-composer-dock {
  bottom: var(--chat-dock-h, 0px);
}
.chat--panel-resizing { transition: none; }
@media (prefers-reduced-motion: reduce) {
  .chat { transition: none; }
}

/* 编排执行时间线在消息流末尾：与消息之间留出与普通消息一致的呼吸，
   并限制宽度跟随消息列（避免在宽屏上被拉成一条横贯全屏的卡片）。 */
.chat-orch-runs {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  margin: var(--sp-3) 0 var(--sp-5);
}

/* No shared sr-only utility exists in this repo (each component scopes its
   own), so the completion announcer's clip-out lives here: zero visual
   footprint, still exposed to assistive tech. */
.chat-turn-settled-announcer {
  position: absolute;
  width: 1px;
  height: 1px;
  padding: 0;
  margin: -1px;
  overflow: hidden;
  clip: rect(0, 0, 0, 0);
  white-space: nowrap;
  border: 0;
}

/* Epic A 内联编辑 / 预览覆盖层 */
.aie-overlay {
  position: fixed;
  inset: 0;
  z-index: var(--layer-modal);
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 5vh 5vw;
}
.aie-overlay__backdrop {
  position: absolute;
  inset: 0;
  background: color-mix(in srgb, var(--bg) 60%, transparent);
  backdrop-filter: blur(2px);
}
.aie-overlay__panel {
  position: relative;
  width: min(960px, 92vw);
  height: min(80vh, 720px);
  display: flex;
  background: var(--bg-elevated);
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-lg);
  box-shadow: var(--elev-3);
  overflow: hidden;
}
.aie-overlay__panel > :deep(.aie) { width: 100%; }

.aie-overlay-enter-active, .aie-overlay-leave-active {
  transition: opacity var(--dur-fast, 120ms) var(--ease-standard);
}
.aie-overlay-enter-from, .aie-overlay-leave-to { opacity: 0; }

@media (prefers-reduced-motion: reduce) {
  .aie-overlay-enter-active, .aie-overlay-leave-active { transition: none; }
}

/* Usage telemetry footnote — renders BELOW the composer's AI-generated
   disclaimer. Deliberately small print: muted, centered, never competing
   with the input surface. */
.chat-usage-strip {
  display: flex;
  flex-wrap: wrap;
  gap: 4px 14px;
  padding: 4px 16px 6px;
  font-size: var(--fs-xs);
  line-height: 1.5;
  color: var(--text-dim);
}
.chat-usage-strip--foot { justify-content: center; opacity: 0.85; }
.chat-usage-strip__item { white-space: nowrap; }
/* 降级说明允许折行：它通常比 token 计数长，nowrap 会把原因截成一截。 */
.chat-usage-strip__item--warn {
  color: var(--warn);
  white-space: normal;
}
</style>
