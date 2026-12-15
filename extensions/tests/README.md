# 扩展端到端夹具（extensions/tests）

两版浏览器扩展（用户版 `extensions/assistant`、管理员版 `extensions/superbrain`）的
无头 DOM 夹具 + 分发一致性校验。**一条命令可重复运行；任何断言失败、任何页面错误都会让退出码非零。**

> 边界先说清楚：这里的 `chrome.*` 与 `fetch` 都是**页面内桩**，不等于真实浏览器扩展运行时。
> 详见文末「已知边界」。

## 运行前置

| 项 | 要求 | 本次实测 |
|---|---|---|
| Node | ≥ 18（用到 `fs.readdirSync` / `pathToFileURL` / `fs.cpSync`） | v24.11.1 |
| Playwright | 优先 `require('<仓库根>/webui/node_modules/playwright')`（由本文件相对解析，不写死本机绝对路径），失败再 `require('playwright')` | 命中 `webui/node_modules/playwright` |
| 浏览器 | Playwright 自带 Chromium（`chromium.launch({headless:true})`） | chromium 148.0.7778.96 |
| 网络 | **不需要**：页面走 `file://`，`fetch` / `chrome.tabs.sendMessage` 全部被桩接管 | — |

缺 Playwright 时夹具以退出码 `2` 结束并打印两条候选路径的失败原因，不会假装通过。

## 命令

```bash
node extensions/tests/run.cjs               # 两版全部 JS 的 node --check（16 个文件）+ 两个夹具
node extensions/tests/run.cjs --self-test   # 自证会红：正例全绿 + 30 个负例转红且子进程非零退出

node extensions/tests/verify-distribution.cjs              # 分发一致性：四处对齐才 exit 0
node extensions/tests/verify-distribution.cjs --self-test  # 分发校验自证：正例全绿 + 6 个反例转红 + 子进程非零
node extensions/tests/verify-distribution.cjs --pack       # 按当前源码重打包到 extension-dist/ 并打印登记块

node extensions/tests/chrome-runtime.cjs    # 真实 Chromium 扩展运行时取证（七条事实，报告写 out/chrome-runtime.report.json）

node extensions/tests/superbrain.harness.cjs [--mutation=名称] [--list-mutations]
node extensions/tests/assistant.harness.cjs [--mutation=名称] [--list-mutations]
```

退出码：`0` 全绿 / `1` 有断言失败、页面错误或分发漂移 / `2` 仪器或参数错误。
`run.cjs` 取的是 `spawnSync` 的 `status`，不经管道。
每个子夹具带 15 分钟挂死护栏（`CHILD_TIMEOUT_MS`，2026-12-15 补）：超时即杀并如实记仪器错误，
不让单个卡死的浏览器把整场 `--self-test` 变成无声阻塞（现场与判据见 `docs/agents/gotchas/02` 末条）。

产物（截图与 JSON 报告）写到 `extensions/tests/out/`，该目录由本目录 `.gitignore` 忽略，不入库。

## 真实扩展运行时取证（`chrome-runtime.cjs`）

用途：上面两个夹具里的 `chrome.*` 与 `fetch` 都是**页面内桩**，这个脚本用 Playwright 拉起**真实 Chromium**，
在真实 service worker、真实内容脚本、真实站点页面里取七条事实（两版扩展真实加载 + service worker 启动期
控制台零错误、管理员版 `importScripts("i18n.js")` 生效、`chrome.storage` 读写、manifest 权限实际放行/拒绝、
挂件注入 + i18n + 键盘可达、用户版不向页面暴露任何扩展资源、**工具栏弹窗与值班大屏在真实扩展里能打开 +
契约端点缺失时降级不白屏**），每条都要有读数，报告写到
`extensions/tests/out/chrome-runtime.report.json`。

运行前置：

- Node ≥ 22（要自建浏览器级 CDP 连接，用到全局 `WebSocket`）。
- Playwright 同上（优先仓库内 `webui/node_modules/playwright`，失败再 `require('playwright')`）。
- 浏览器：**能加载扩展的完整 Chromium** —— 脚本按 `channel: 'chromium'`（新版无头）→ 有头模式的顺序尝试；
  默认无头走的是 chrome-headless-shell，那个二进制不支持扩展。
- 网络：**不需要，全程离线** —— 站点请求由 `context.route` 离线 fulfill，非站点 http(s) 请求一律 abort 并记账，
  另叠一条 `--host-resolver-rules` DNS 黑洞；`chrome-extension://` 资源请求**不拦截**，交给浏览器按 manifest
  的 `web_accessible_resources` 真实放行/拒绝。

退出码（**非零即未通过**）：`0` 七条事实全部 `[PASS]` / `1` 有 `[FAIL]` / `2` 仪器或环境错误（Playwright 缺失、
带扩展的浏览器起不来、浏览器级 CDP 监听挂不上）/ `3` 没有 `[FAIL]` 但有 `[UNVERIFIED]`（未验证 ≠ 通过）。

## 断言清单

### 管理员版 `superbrain.harness.cjs`（280 项）

- 存储口径：`legacyTokenRemovedFromDisk`、`legacyTokenInSession`、`deviceLineShowsMigration`、
  `persistOnChecked`、`persistOnWritesLocal`、`persistOffUnchecked`、`persistOffRemovesLocal`、
  `tokenStillInSessionAfterToggle`、`tokenDefaultNoDiskCopy`（默认态全程磁盘无副本）、
  `optionsSaveWithoutPersistKeepsOffDisk`、`optionsLineSaysSessionOnly`、
  `optionsSaveWithPersistWritesLocal`、`optionsClearRemovesDiskAndSession`（第三态：断开）、
  `optionsClearLineSaysDisconnected`
- 告警列表与详情下钻：`alertItems`、`itemsHaveKey`、`detailVisible`、`listHiddenWhileDetailOpen`、
  `detailHasRunbook`、`detailSameRoot`、`detailTimeline`、`detailFalsePositive`、`detailDelivery`、
  `backRestoresList`
- 规则诊断（同源代跑）：`diagnoseVerdict`、`diagnoseSteps`、`diagnoseWentThroughBridge`
- 待升级与升级扫描：`dueItems`、`dueItemKey`、`dueOpensDetail`、`escalateViaBridge`、`escalateResult`、
  `escalateEchoesDelivered`（已发出如实回显）、`escalateEchoesUndeliveredWithReason`（未发出必须带原因、
  不得显示成「已发出」）
- 待升级清单与 `/status` 计数同源：`dueCountFromSameRoundStatus`（同一轮刷新里 `/status` 的
  `due_escalations` 计数 = 侧栏清单条数 = 摘要卡读数）、`dueKeysFromSameRoundResponse`
  （清单 key 集合逐条等于同一轮 `/alerts` 响应里 `due_escalations` 字段的 key 序列）
- 系统体检三张只读卡 + 版本：`systemNote`、`maintenanceCard`、`integrityCard`、`agentsCard`、`versionLine`
- 锁定态（没有管理台标签页）：`lockedNote`、`lockedCards`、`lockedVersionStillShows`
- kill-switch 走管理台登录态（无 token + 有管理台标签页）：`ksBridgeNoToken`、
  `ksBridgePanelSaysSession`、`ksBridgeWentThroughPageBridge`（桥消息名 `sb:page-kill-switch` 真的发出）、
  `ksBridgeNoDirectApiWrite`（没有任何动作类直连 API 写请求）、`ksBridgeReceiptOk`、
  `ksBridgeReceiptActorIsSession`
- kill-switch 锁定态（无 token + 无管理台标签页）：`ksLockedStateLine`、`ksLockedSaysNoAdminTab`、
  `ksLockedReceiptFailed`、`ksLockedZeroWrites`（零写请求）
- 四类动作回执 + 失败重试 + 刷新后仍在 + 上限：`receiptAckResultOk`、`receiptAckFields`、
  `receiptFalsePositiveOk`、`receiptFalsePositiveFields`、`receiptKillSwitchOk`、
  `receiptKillSwitchFields`、`receiptFailureShowsRetry`、`receiptRetryReusesSameEntry`、
  `receiptEscalateFields`、`receiptsSurviveReload`、`receiptsCappedAtLimit`、`receiptsKeepNewest`
  （四个 `*Fields` 断言都是字段级：动作 / 对象 / 时间 / 操作人 / 结果五项，标签必须在、值不许为空）
- 对话动作卡：`chatActionCards`、`chatUnknownActionIgnored`、`chatReadCardLabel`、`chatWriteCardPending`、
  `noWriteBeforeConfirm`、`readWentThroughBridge`、`readResultBackfilled`、`readResultNotModelText`、
  `noWriteAfterReadAction`、`writeCancelSendsNothing`、`writeAfterConfirmOnly`、`writeReceiptEvidence`、
  `chatSourcesRendered`、`chatSourceOpensSiteEntry`、`chatNoSourcesForChitchat`、
  `chatNoSourcesForFabricatedNumber`、
  `chatRichStructure`（0.4.2：AI 回复结构化——首行「结论短语 —」加粗、连续「- 」行合成 `<ul><li>`、
  「下一步：」独立 `.next` 动作行）、`chatMeBubbleStaysPlain`（用户气泡不套富渲染）
- 清理写动作卡的审批身份：`cleanupCardPending`、`cleanupCardSaysOwnerApproves`、
  `cleanupNoWriteBeforeConfirm`、`cleanupConfirmTipIsOwnerIdentity`、`cleanupWriteOmitsApprovedBy`
- 生成可停止：`stopButtonShown`、`stopPendingBubbleShown`、`stoppedRemovesPendingBubble`、
  `stoppedKeepsThread`、`stoppedInputEnabled`、`stoppedNoteShown`、`stoppedNoReplyBubble`、`stoppedRequestAborted`
- 7 级错误分级：`errorLevelUnauthenticated`、`errorLevelForbidden`、`errorLevelNetwork`、
  `errorLevelRatelimit`、`errorLevelModel`、`errorLevelServer`、`errorLevelsDistinctTexts`、
  `errorEntriesPresent`、`errorLevelBridge`、`errorBridgeHasEntry`、`errorBridgeTextIsNotGeneric`
- 离线态：`offlineStateLine`、`offlineKeepsLastKnown`、`offlineErrorCard`、`offlineFootNote`
- 通知策略（后台脚本）：`notifyQuietHoursNoNotification`、`notifyQuietHoursBadgeStillUpdates`、
  `notifyQuietHoursNoNotificationOnHeartbeat`、`notifyAfterQuietHours`、`notifyEscalationCreated`、
  `notifyAlertCreated`、`notifyPolicyStoredWithCapabilities`、`notifyDedupeNoRepeat`
- 静默时段内侧栏（侧栏页面 + 注入后台脚本）：`quietSideStartsCalm`、`quietSideBadgeEmptyBefore`、
  `quietSideNoNotification`（新告警出现也不弹桌面通知）、`quietSideBadgeStillUpdates`（角标仍如实更新）、
  `quietSideStateLineUpdates`（状态行如实变成「1 条待处理」）、`quietSideAlertRendered`
- 键盘路径（Task 9）：`kbdTabReachesApprovalsTab`、`kbdTabHasFocusRing`、`kbdEnterSwitchesTab`、
  `kbdTabReachesAlertTitle`、`kbdAlertTitleHasFocusRing`、`kbdEnterOpensDetail`、
  `kbdDetailFocusMovesToBack`、`kbdBackRestoresListAndFocus`、`kbdTabReachesAckButton`、
  `kbdEnterTriggersAck`、`kbdTabReachesChatInput`、`kbdInputHasFocusRing`、`kbdEnterSendsMessage`、
  `kbdTabReachesReadCardButton`、`kbdEnterRunsReadCard`、`kbdTabReachesPersistSwitch`、
  `kbdSwitchHasFocusRing`、`kbdSpaceTurnsPersistOn`、`kbdSpaceTurnsPersistOff`、
  `controlsHaveAccessibleNames`、`controlsAreKeyboardReachable`
- 减少动效（Task 9）：`reducedMotionStopsAnimations`、`reducedMotionStopsBlink`、
  `reducedMotionKeepsTabs`、`reducedMotionKeepsChat`、`reducedMotionKeepsActionCards`、
  `blinkRunsWithoutReducedMotion`（对照组，证明「不眨眼」不是空断言）
- 词条表（Task 9）：`i18nDefaultIsChinese`、`i18nHasExactlyTwoLanguages`、`i18nKeySetsMatchAndNonEmpty`、
  `i18nSwitchesToEnglish`、`i18nChromeHasNoChinese`、`i18nCardsRerenderedEnglish`、
  `i18nErrorCardEnglish`、`i18nNoMissingKeys`、`i18nPreferenceStored`、`i18nPreferenceSurvivesReload`、
  `i18nSwitchesBackToChinese`
- 权限与暴露资源（Task 10）：`permissionsMatchWhitelist`、`hostPermissionsSingleSite`、
  `warResourcesExact`、`warMatchesSiteRoot`、`warMatchesPathIsRootOnly`（回归护栏：任何带子路径的
  match pattern 都会被真实 Chromium 判非法并整包拒载）、`warUsesDynamicUrl`、
  `minimumChromeVersionSupportsDynamicUrl`、`everyPermissionHasCallSite`、`noTabsPermissionDeclared`、
  `warResourcesAllExist`、`warMediaOnlyReferencedByContentScript`
- 分发一致性（Task 11）：`distributionCheckExitZero`、`distributionCheckReportClean`、
  `distributionSuperbrainReading`、`readmeSaysSuperbrainNotPublic`、`downloadPageHasNoSuperbrainLink`、
  `distributionSelfTestExitZero`、`distributionNegativesAllRed`、`distributionNegativeSubprocessNonZero`
- 包内死文件棘轮（2026-12-14 新增）：`deadFilesWithinBaseline`、`deadFileBaselineEntriesStillDead`、
  `deadFileDetectorFlagsSyntheticFile`
- 对比度：`contrastDetailAtLeastAA`、`contrastSystemAtLeastAA`、`contrastErrorCardAtLeastAA`、
  `contrastOfflineAtLeastAA`、`contrastChatAtLeastAA`、`contrastSettingsAtLeastAA`
- **值班大屏（0.3.0 新增，`dashboard` 场景）**：`dashLoads`、`dashKpiValues`、`dashContractFromServer`、
  `dashHeatStripRendered`、`dashDonutAndSparkRendered`、`dashAlertBarsRendered`、`dashDueAreaRendered`、
  `dashTopologyRendered`、`dashTimelineRendered`、`dashReceiptsRendered`、`dashTriageAbnormalExpanded`、
  `dashTriageNormalCollapsed`、`dashVersionLine`、`dashFootNote`、`dashMotionRunsByDefault`（对照组：
  默认动效下花心标记确实在呼吸）
- **大屏降级（`dashboard-degraded` 场景，契约端点与时序端点都缺失）**：`dashDegradedContractLabel`、
  `dashDegradedSeriesNoData`、`dashDegradedNotBlank`、`dashDegradedKpiStillRendered`、
  `dashDegradedContrastAtLeastAA`
- **大屏可访问性（`dashboard-a11y` 场景，减少动效）**：`dashReducedMotionStopsAnimations`、
  `dashKbdReachesRefresh`、`dashKbdHasFocusRing`、`dashKbdReachesBlockSummary`、
  `dashControlsHaveAccessibleNames`、`dashControlsAreKeyboardReachable`、`dashContrastAtLeastAA`、
  `dashStrikeAreaWithinBudget`（橙色面积 ≤ 4%）、`dashStrikeOnlyAllowedParts`（橙色只出现在花心 / 焦点环 /
  运行脉冲）、`dashI18nSwitchesToEnglish`、`dashI18nChromeHasNoChinese`、`dashI18nNoMissingKeys`
- **工具栏弹窗（`popup` 场景）**：`popupStatusLamp`、`popupTopAlert`、`popupThreeEntries`、
  `popupTopActionIsTypedConfirm`、`popupNoRequestBeforeTypedConfirm`、`popupWrongTypedSendsNothing`、
  `popupTypedConfirmSendsRequest`、`popupReceiptHasEvidence`、`popupOpensDashboardWindow`、
  `popupOpensSidepanel`、`popupOpensAdmin`、`popupControlsHaveAccessibleNames`、
  `popupControlsAreKeyboardReachable`、`popupContrastAtLeastAA`
- **操控台（0.4.0 新增，`hub` 场景）**：`hubContractFromServer`、`hubDefenseCard`（封禁 / 锁定 / 待复核计数 +
  封禁行 + 风险榜 + 阈值）、`hubEvidenceCard`（链校验 + 保留期 + 最近事件）、`hubModelsCard`（模型行 + 生效模型 +
  顾问）、`hubTriage`、`hubActionList`（契约里扩展不支持的动作只渲染不执行）、
  `hubTypedGateOpens`、`hubNoRequestBeforeTyped`、`hubWrongTypedSendsNothing`、`hubTypedConfirmExecutes`、
  `hubReceiptHasEvidence`、`hubReadActionRunsWithoutApproval`、`hubOwnerOnlyFallsBackToBridge`
  （owner-only 写端点直连 403 → 回落页面同源代跑）、`hubUnbanTargetFromBans`、`hubUnbanExecutes`、
  `hubConsoleOnlyMarked`（0.4.1：契约 `auth=owner` 的动作标成「经管理台页面代跑」）、
  `hubConsoleMissingBlocks`（没有管理台标签页时这些按钮先禁用并写明原因，助理区给出提示）、
  `hubConsoleMissingSendsNothing`（禁用的按钮点不动，一个请求都不发）、
  `hubControlsHaveAccessibleNames`、`hubControlsAreKeyboardReachable`、`hubContrastAtLeastAA`、
  `hubStrikeAreaWithinBudget`、`hubStrikeOnlyAllowedParts`
- **操控台降级（`hub-degraded` 场景，契约与三张快照端点都缺失）**：`hubDegradedContractLabel`、
  `hubDegradedCardsNoData`、`hubDegradedNotBlank`、`hubDegradedBuiltinActions`、
  `hubDegradedBuiltinConsoleOnly`（内置默认契约没有 `auth` 字段时回落到本地表，run_probe 仍标成需管理台代跑）
- **弹窗 owner-only 顶层动作（0.4.1 新增，`popup-console` 场景，没有管理台标签页）**：
  `popupConsoleOnlyDisabledWithoutConsole`（按钮先禁用 + 写明「需要先打开管理台标签页」）、
  `popupConsoleOnlySendsNothing`（禁用的按钮点不动，一个请求都不发）
- **浏览器助理（`assistant` 场景）**：`assistantObserveLists`、`assistantSecretDisabled`（密码框选项直接禁用）、
  `assistantObserveWritesNoReceipt`（只读观察不写回执）、`assistantFillBlockedOnButton`、
  `assistantTypedGateOpens`、`assistantNoActBeforeConfirm`、`assistantWrongTypedSendsNothing`、
  `assistantClickExecutes`（消息里带 kind / path / 指纹）、`assistantReceiptHasEvidence`
- **静态闸（`static-guards` 场景）**：`esmModulesParse`（ES 模块走 `node --input-type=module --check` 真的被解析；
  `node --check` 对 ESM 语法的 `.js` 是空转，实测写错语法也 exit 0）、`newSurfacesHaveNoEvalOrRemoteCode`、
  `uiTokensMatchBrand`（`lib/ui.css` 的 `--mq-*` 与 `brand/web/marguerite-tokens.css` 逐字一致）

### 用户版 `assistant.harness.cjs`（152 项）

- 未登录态：`loggedOutStateLine`、`loggedOutLoginCardShown`、`loggedOutLoginCardVisible`、
  `loggedOutInputDisabled`、`loggedOutPlaceholder`、`loggedOutFootNote`、`loggedOutHero`、
  `loggedOutNoChatCall`
- 已登录态：`loggedInStateLine`、`loggedInOrbOk`、`loggedInGreeting`、`loggedInCaps`、
  `loggedInLinks`、`loggedInLinkOpensSitePath`、`loggedInLoginCardHidden`、`loggedInInputEnabled`、
  `loggedInFootNote`
- 发送消息与动作按钮：`chatUserBubble`、`chatReplyBubble`、`chatPendingRemoved`、`chatBridgeCalled`、
  `chatRichStructure`（0.1.2：AI 回复结构化——首行「结论短语 —」加粗、连续「- 」行合成 `<ul><li>`、
  「下一步：」独立 `.next` 动作行）、
  `chatActionButtons`（只剩两个合法动作）、`chatActionUnsafeIgnored`（四个被拒动作逐条留说明）、
  `actionButtonOpensSitePath`、`actionButtonOpensHttps`、`actionRejectsJavascript`、
  `actionRejectsData`、`actionRejectsProtocolRelative`、`actionRejectsVbscriptAndTrim`
  （后四条：不得渲染可点控件、说明文案走词条表、全程不产生站外 URL）
- 站内路径兜底按钮：`fallbackActionButtons`（含最多 3 个的上限）、`fallbackActionOpensSitePath`
- 无站点标签页：`noSiteTabOpensAccount`、`noSiteTabStateLine`、`noSiteTabFootNote`、`noSiteTabLoginCardShown`
- 账户态读取失败文案：`accountFailureStateLine`、`accountFailureFootNote`、
  `accountFailureLoginCardShown`、`accountFailureInputDisabled`、`accountFailureNoAccountCall`
- 页面同源桥（真实 content script）：`bridgeAccountEndpointCalled`、`bridgeAccountFailureIsFaithful`、
  `bridgeChatAbortIsFaithful`、`bridgeChatFetchGotAbort`、`bridgeClearHistoryUsesDelete`、
  `bridgeClearHistoryReturnsOk`
- 设置页：`optionsVersionLine`、`optionsOpenAccount`、`optionsOpenDownload`、`optionsOpenDocs`、
  `optionsNoStorageWrite`
- 七级失败分级：`err_{offline,ratelimit,model,server,forbidden,bridge,unauthenticated}_{text,entry,works}`、
  `errLevelsDistinct`
- 生成可中断：`stopButtonShown`、`stopSendsAbort`、`stopCancelsBridgeRequest`、`stopNoPendingBubble`、
  `stopKeepsUserBubble`、`stopNoteShown`、`stopBackToInput`、`stopIgnoresLateReply`、`stopCanSendAgain`
- 来源（跟随服务端按「实际引用」给出的 `sources`）：`sourcesFactChips`、`sourcesFactOpensPricing`、
  `sourcesAccountBadge`、`sourcesAccountOpensAccount`、`sourcesAbsentForChitchat`、
  `sourcesEmptyOverridesKeywords`（**服务端 `sources: []` 但回复里出现「价格」（模型编造）时一个来源入口都不许渲染**）、
  `sourcesUnknownKindIgnored`（未知 kind 一律忽略）、`sourcesUnsafeHrefIgnored`（服务端来的
  `javascript:` href 不渲染、点击只开站内入口、全程无站外 URL）、
  `sourcesFallbackWithoutServerField`（响应里没有 `sources` 键的旧服务端 → 关键词回落仍生效）
- 历史清空：`clearSeedRendered`、`clearConfirmRequiresSecondClick`、`clearCancelKeepsHistory`、
  `clearIssuesDelete`、`clearHistoryUiEmpty`、`clearNoResidualWarning`、`clearAfterReloadEmpty`
- 键盘路径（Task 9）：`kbdTabReachesLinksTab`、`kbdTabHasFocusRing`、`kbdEnterSwitchesTab`、
  `kbdTabReachesLink`、`kbdLinkHasFocusRing`、`kbdEnterTriggersLink`、`kbdBackToChatTab`、
  `kbdTabReachesInput`、`kbdInputHasFocusRing`、`kbdEnterSendsMessage`、`kbdTabReachesActionButton`、
  `kbdActionHasFocusRing`、`kbdEnterTriggersAction`、`kbdOpensClearConfirm`、`kbdTabReachesCancel`、
  `kbdCancelClosesConfirm`、`kbdErrorRendersWithEntry`、`controlsHaveAccessibleNames`、
  `controlsAreKeyboardReachable`
- 减少动效（Task 9）：`reducedMotionStopsAnimations`、`reducedMotionStopsBlink`、
  `reducedMotionKeepsTabs`、`reducedMotionKeepsChat`、`reducedMotionKeepsActions`、
  `blinkRunsWithoutReducedMotion`
- 词条表（Task 9）：`i18nDefaultIsChinese`、`i18nHasExactlyTwoLanguages`、`i18nKeySetsMatchAndNonEmpty`、
  `i18nSwitchesToEnglish`、`i18nChromeHasNoChinese`、`i18nHeroFixedCopyEnglish`、
  `i18nActionsAndSourcesEnglish`、`i18nNoMissingKeys`、`i18nSwitchesBackToChinese`
- 权限与暴露资源（Task 10）：`permissionsMatchWhitelist`、`permissionsNoStorage`、
  `hostPermissionsSingleSite`、`webAccessibleResourcesEmpty`、`noChromeStorageCallSite`、
  `noGetUrlCallSite`、`sidePanelCallSiteExists`
- 分发一致性（Task 11）：`distributionCheckExitZero`、`distributionCheckReportClean`、
  `distributionAssistantReading`、`distributionSelfTestExitZero`、`distributionNegativesAllRed`、
  `distributionNegativeSubprocessNonZero`
- 包内死文件棘轮（2026-12-14 新增）：`deadFilesWithinBaseline`、`deadFileBaselineEntriesStillDead`、
  `deadFileDetectorFlagsSyntheticFile`
- 对比度：`contrastLoggedOutAtLeastAA`、`contrastAfterSendAtLeastAA`、`contrastAfterErrorAtLeastAA`

## 对比度配对与读数（WCAG 2.1 AA，正文 ≥ 4.5:1）

测量口径（夹具里 `probeContrast` 实跑，不是手算）：取元素的计算色作前景；背景向上找第一个不透明的
`background-color`，遇到渐变时取**最亮**的色标（浅色文字在亮底上最不利），逐层 alpha 合成；
再按 WCAG 相对亮度公式算比值。任何一对低于 4.5:1 即判红。

### 用户版（`rgb` 为实测合成后的前景 / 背景）

| 元素 | 前景 | 背景 | 比值 |
|---|---|---|---|
| `.state`（已连接） | `rgb(74, 222, 128)` | `rgb(26, 26, 30)` | 9.96:1 |
| `.state.is-bad`（未登录） | `rgb(248, 113, 113)` | `rgb(26, 26, 30)` | 6.27:1 |
| `.foot` | `rgb(141, 141, 153)` | `rgb(25, 25, 28)` | 5.35:1 |
| `.hero` | `rgb(185, 185, 195)` | `rgb(19, 19, 21)` | 9.54:1 |
| `.msg.me` | `rgb(236, 236, 241)` | `rgb(42, 42, 49)` | 12.10:1 |
| `.msg.ai` | `rgb(185, 185, 195)` | `rgb(29, 29, 33)` | 8.63:1 |
| `.msg.sys`（错误文案） | `rgb(248, 113, 113)` | `rgb(19, 19, 21)` | 6.71:1 |
| `.srcs-title` | `rgb(141, 141, 153)` | `rgb(19, 19, 21)` | 5.66:1 |
| `.src` | `rgb(185, 185, 195)` | `rgb(19, 19, 21)` | 9.54:1 |
| `.act` | `rgb(236, 236, 241)` | `rgb(29, 29, 33)` | 14.27:1 |
| `.fix`（重试入口） | `rgb(236, 236, 241)` | `rgb(29, 29, 33)` | 14.27:1 |
| `.ghost`（清空历史） | `rgb(141, 141, 153)` | `rgb(19, 19, 21)` | 5.66:1 |
| `.section-title` | `rgb(141, 141, 153)` | `rgb(19, 19, 21)` | 5.66:1 |
| `.cap span` / `.link span` | `rgb(141, 141, 153)` | `rgb(29, 29, 33)` | 5.12:1 |
| `.login-card p` / `.confirm p` | `rgb(185, 185, 195)` | `rgb(29, 29, 33)` | 8.63:1 |
| `.btn.primary` | `rgb(26, 20, 9)` | `rgb(201, 168, 106)` | 8.10:1 |
| `.btn.danger` | `rgb(248, 113, 113)` | `rgb(29, 29, 33)` | 6.07:1 |
| `.tab.on` / `#chatInput` | `rgb(236, 236, 241)` | `rgb(29, 29, 33)` | 14.27:1 |

### 管理员版

| 元素 | 前景 | 背景 | 比值 |
|---|---|---|---|
| `.state` / `.state.is-bad` | `rgb(141, 141, 153)` | `rgb(19, 19, 21)` | 5.66:1 |
| `.foot` | `rgb(141, 141, 153)` | `rgb(19, 19, 21)` | 5.66:1 |
| `.hero` | `rgb(141, 141, 153)` | `rgb(19, 19, 21)` | 5.66:1 |
| `.section-title` / `.sys-note` / `.sys-version` / `.empty` | `rgb(141, 141, 153)` | `rgb(19, 19, 21)` | 5.66:1 |
| `.msg.me` | `rgb(236, 236, 241)` | `rgb(42, 42, 49)` | 12.10:1 |
| `.msg.ai` / `#chatInput` / `.row-head` / `.switch-line span` | `rgb(236, 236, 241)` | `rgb(27, 27, 31)` | 14.58:1 |
| `.item .t` | `rgb(236, 236, 241)` | `rgb(27, 27, 31)` | 14.58:1 |
| `.item .d` / `.receipt .d` / `.kv span` / `.kv b` / `.agent__head b` / `.agent__duty` / `.tag` / `.diff li` / `.row-note` / `.row-meta` | `rgb(141, 141, 153)` | `rgb(27, 27, 31)` | 5.23:1 |
| `.metric span` / `.detail__meta` / `.detail__sec > b` / `.act-card__note` / `.err-card__text` | `rgb(141, 141, 153)` | `rgb(32, 32, 36)` | 4.95:1 |
| `.metric b` / `.detail__head b` / `.detail__sec p` / `.detail .mini` / `.err-card__title` / `.err-card .mini` / `.act-card__head` / `.act-card__impact` | `rgb(236, 236, 241)` | `rgb(32, 32, 36)` | 13.79:1 |
| `.btn` | `rgb(236, 236, 241)` | `rgb(38, 38, 44)` | 12.78:1 |
| `.tab.on` | `rgb(236, 236, 241)` | `rgb(19, 19, 21)` | 15.76:1 |

> 本轮改动前有 5 处低于 4.5:1：`.empty` / `.foot`（`#6a6a75` ≈ 3.2–3.5）、`.tab`（`#6f6f7a` ≈ 3.7）、
> `.row-meta`（`#75757f` ≈ 3.8）、输入框占位符（`#6c6c77` ≈ 3.3–3.6）。现已全部并到 `--muted`（`#8d8d99`），
> 占位符另设 `opacity: 1`，不再吃浏览器默认的半透明灰。

### 管理员版新界面（值班大屏 / 工具栏弹窗 / 操控台，0.3.0–0.4.0；`lib/ui.css` 逐字取自 brand `--mq-*`）

| 元素 | 前景 | 背景 | 比值 |
|---|---|---|---|
| `.dash__title` / `.tile__value` / `.block > summary` / `.heat-row__name` / `.timeline-list li` / `.receipt-row` | `rgb(247, 247, 248)`（`--mq-paper`） | `rgb(18, 22, 31)`（`--mq-ink-raised`） | 16.91:1 |
| `.dash__contract` / `.dash__version` / `.tile__label` / `.block__flag` / `.block__note` / `.block__legend` | `rgb(233, 240, 255)`（`--mq-petal`） | `rgb(18, 22, 31)` | 15.83:1 |
| `.dash__foot` | `rgb(233, 240, 255)` | `rgb(11, 14, 20)`（`--mq-ink`） | 16.90:1 |
| `.empty`（降级态「暂无数据」） | `rgb(233, 240, 255)` | `rgb(18, 22, 31)` | 15.83:1 |
| `.popup__title` | `rgb(247, 247, 248)` | `rgb(11, 14, 20)` | 18.04:1 |
| `.popup__lamp` | `rgb(233, 240, 255)` | `rgb(11, 14, 20)` | 16.90:1 |
| `.popup__alert-title` / `.popup__entries .btn` / `.popup__action-label` | `rgb(247, 247, 248)` | `rgb(18, 22, 31)` | 16.91:1 |
| `.popup__alert-meta` / `.popup__action-note` / `.popup__result` | `rgb(233, 240, 255)` | `rgb(18, 22, 31)` | 15.83:1 |
| `.hub__h` / `.hub__action-label` / `.kv b` / `.rows li` | `rgb(247, 247, 248)`（`--mq-paper`） | `rgb(18, 22, 31)` | 16.91:1 |
| `.hub__note` / `.hub__action-impact` / `.hub__action-meta` / `.kv span` / `.rows li span` | `rgb(233, 240, 255)`（`--mq-petal`） | `rgb(18, 22, 31)` | 15.83:1 |

> 橙色 `--mq-strike` 只用于花心（`.mq-core`）、焦点环与运行脉冲（`.pulse--running`），
> 夹具实测面积占比 `dashStrikeAreaWithinBudget`（≤ 4%）与 `dashStrikeOnlyAllowedParts`（其余部位一个都不许出现）。

## 键盘可达与减少动效

- 键盘路径全部用**真实按键**（`Tab` / `Enter` / `Space`）驱动，不用 `element.click()`：
  切换页签、打开详情（焦点落到「返回」，返回后焦点回到那一行标题）、触发动作、发送消息、
  取消二次确认、切换「记住 token」开关都只用键盘完成。
- 每个可达控件都断言可见焦点环（`outlineStyle !== none` 且 `outlineWidth ≥ 2px`）；开关的焦点环画在
  滑块上（input 本体是透明的），夹具读的是兄弟节点。
- `probeControls` 逐个断言「可见交互控件都有可访问名称（aria-label / aria-labelledby / 包住的
  `<label>` / 自身文本 / title / placeholder）且 `tabIndex ≥ 0`」——图标按钮、页签、开关、时间输入都覆盖。
- 减少动效场景用 `page.emulateMedia({ reducedMotion: 'reduce' })` 加载页面，断言呼吸 / 眨眼 / 脉冲
  的 `animation-name` 全为 `none`，并用 MutationObserver 观察 5.2 秒确认形象**一帧都没换**；
  同一断言在默认动效场景里必须观察到 ≥1 次换帧（对照组）。

## 词条表（i18n）

两版各一个 `i18n.js`：默认中文、可切英文，**只有这两种语言**（`i18nHasExactlyTwoLanguages`）。
断言口径：

- 两张词条表的 key 集合必须完全一致且非空（`i18nKeySetsMatchAndNonEmpty`）；
- 切换后界面自己的文案里**不许再出现汉字**（`i18nChromeHasNoChinese`）——服务端/落盘数据
  （告警名、根因、影响范围、能力卡名字、回执对象、账户称呼）不在判定范围内；
- 切换后会重画状态行、页脚、身份行、设备行、问候卡、动作卡、错误卡与回执（各有断言）；
- 运行一遍后 `misses` 必须为空（`i18nNoMissingKeys`）；
- 管理员版把偏好写 `chrome.storage.local` 的 `sb.lang`（刷新后仍是英文），用户版写扩展页面的
  `localStorage`（因此不需要 `storage` 权限）。

## 权限清单对照（Task 10）

完整表格（每条权限 → 调用点 → 理由）在 [`extensions/README.md`](../README.md#权限与暴露资源逐条复核2026-12-13)。
夹具侧的机械断言：

| 断言 | 内容 |
|---|---|
| `permissionsMatchWhitelist` | manifest 的权限集合必须**等于**白名单（用户版 `sidePanel`；管理员版 `storage` / `alarms` / `notifications` / `sidePanel`） |
| `permissionsNoStorage` | 用户版不得再声明 `storage` |
| `hostPermissionsSingleSite` | 两版都只有 `https://marguerite.gxggm.com/*` |
| `webAccessibleResourcesEmpty` / `warResourcesExact` / `warMatchesSiteRoot` / `warMatchesPathIsRootOnly` / `warUsesDynamicUrl` | 用户版整段移除；管理员版收敛为 4 个具体头像文件 × 站点根 `https://marguerite.gxggm.com/*`（浏览器只接受这一种 match pattern）+ `use_dynamic_url` |
| `noChromeStorageCallSite` / `noGetUrlCallSite` / `everyPermissionHasCallSite` | 静态扫源文件：声明了的权限必须有调用点，没声明的能力不得暗用 |
| `warMediaOnlyReferencedByContentScript` | 暴露出去的头像只有页面挂件在用 |
| token 三态 | `tokenDefaultNoDiskCopy`（默认只走会话）、`persistOnWritesLocal`（记住开关）、`legacyTokenRemovedFromDisk`（旧副本迁移）、`optionsClearRemovesDiskAndSession`（断开） |

## 分发一致性（Task 11）

`verify-distribution.cjs` 比对四处：两版 manifest 版本号 ↔ `extensions/README.md` 的登记块 ↔
官网下载页登记（zip 文件名里的版本 + SHA-256）↔ **按当前源码确定性重算**的 zip（固定时间戳、
按路径字节序排序、stored 不压缩；因此源码改了却没重打包 / 没更新登记值必然转红）。
`extension-dist/` 里已有产物与重算值不一致也会判红。

本次读数（`--pack` 实测）：

| 扩展 | 版本 | zip | SHA-256 | 字节 | 文件数 |
|---|---|---|---|---|---|
| assistant | 0.1.2 | `marguerite-assistant-extension-0.1.2-chrome.zip` | `bb30472d9a1dd82e647d20bb668a91ff24d5e8a29dd8d0d524f2bf947c9c67ed` | 656973 | 18 |
| superbrain | 0.4.2 | `marguerite-superbrain-extension-0.4.2-chrome.zip` | `48113d61e367c8f74d74054d38c4e73cc34abbe922b0002c4565e093d886c5d3` | 960140 | 33 |

`--self-test` 的反例（6 个，全部必须转红）：改 manifest 版本号、改 README SHA、改 README 版本、
改下载页 SHA、下载页不再登记、往包里少放一个文件；另加一个**真实子进程反例**
（把树拷到临时目录、人为把 assistant manifest 版本改成 9.9.9，退出码必须非零）。

## 包内死文件棘轮（2026-12-14 新增）

判定口径：manifest 入口 → 引用边闭包，闭包之外即死文件（`lib/harness.cjs` 的 `analyzePackageDeadFiles`）。
起点与引用边的完整清单、以及两版的基线清单见
[`extensions/README.md`](../README.md#包内死文件早期构建产物)。

| 断言 | 内容 |
|---|---|
| `deadFilesWithinBaseline` | 包内死文件集合必须 ⊆ **显式基线**；基线之外出现任何新死文件立刻转红（两版基线均为空，等于「包里不许有死文件」） |
| `deadFileBaselineEntriesStillDead` | 基线条目必须是精确的包内相对路径（不许通配 / 前导斜杠 / 上跳），且每一条**现在仍然必须是死文件** —— 清理或接线之后必须同步从基线删条目，基线只许收缩 |
| `deadFileDetectorFlagsSyntheticFile` | 自证会咬人：用内存清单（现有包内文件 + 磁盘上并不存在的 `chunks/dead-synthetic-XYZ.js`）跑**同一个检测器**，合成文件必须被判死、必须落在基线之外，且其余文件的判定不变（死文件只多这一个） |

实测读数（两版各一个 `dead-files` 场景）：用户版 `files=18 roots=10 reachable=18 dead=0 baseline=0`；
管理员版 `files=33 roots=15 reachable=33 dead=0 baseline=0`（0.3.0 分层后新增的 `lib/*.js`、
`dashboard.html` / `dashboard.js`、`popup.html` / `popup.js`、`lib/ui.css`，以及 0.4.0 新增的
`hub.html` / `hub.js`、`lib/snapshots.js`、`lib/cards.js` 全部从 manifest 入口或包内引用可达）；
合成自证两版都是「合成文件被判死 + 落在基线之外」。

## 自证会红（`--self-test`）

产品代码在夹具任务里只读，所以「破坏实现」用**故障桩数据**模拟（等价于实现回归，例如
token 不再落盘）。每个故障注入都声明 `expectRed`（必须转红）与 `expectGreen`（必须保持绿），
`run.cjs --self-test` 逐条核对，并要求负例子进程**非零退出**；两侧读数都会打印。

| 夹具 | 故障注入 | 模拟的回归 | 必须转红 |
|---|---|---|---|
| superbrain | `token-disk` | 记住开关不再落盘（桩丢弃 `storage.local` 的 `sb.tokenLocal` 写入） | `persistOnWritesLocal`、`optionsSaveWithPersistWritesLocal` |
| superbrain | `detail-drill` | 详情下钻拿不到手册 / 时间线 / 误报记录（`/alerts` 响应清空三者） | `detailHasRunbook`、`detailTimeline`、`detailFalsePositive` |
| superbrain | `locked-state` | 锁定态被当成已接通（锁定页也返回管理台标签页） | `lockedNote`、`lockedCards` |
| superbrain | `bridge-action` | 页面同源代跑不可用（规则诊断 / 升级扫描 / kill-switch 的桥应答改为失败） | `diagnoseVerdict`、`diagnoseSteps`、`escalateResult`、`escalateEchoesDelivered`、`escalateEchoesUndeliveredWithReason`、`ksBridgeReceiptOk` |
| superbrain | `due-source` | `/status` 计数与 `/alerts` 清单不再同源（`/status` 的计数被拆成独立桩） | `dueCountFromSameRoundStatus` |
| superbrain | `receipt-disk` | 回执不再持久化（桩丢弃 `storage.local` 的 `sb.receipts` 写入，重试从磁盘读不回回执） | `receiptsSurviveReload`、`receiptEscalateFields` |
| superbrain | `pending-card` | 写动作不再生成待批卡（对话不再返回写动作卡） | `chatActionCards`、`chatWriteCardPending` |
| superbrain | `read-backfill` | 只读动作的真实结果回填不回来（只读动作桥应答改为失败） | `readResultBackfilled` |
| superbrain | `chat-sources-always` | 旧服务端无条件挂来源（闲聊那一轮的 chat 响应带上来源） | `chatNoSourcesForChitchat` |
| superbrain | `error-levels` | 多级失败被同一句文案盖住（所有故障都改成同一个 500） | `errorLevelUnauthenticated`、`errorLevelForbidden`、`errorLevelNetwork`、`errorLevelRatelimit`、`errorLevelModel`、`errorLevelsDistinctTexts` |
| superbrain | `stop-generation` | 生成中停不下来（对话请求不再挂起） | `stopButtonShown`、`stoppedNoteShown` |
| superbrain | `offline-connected` | 离线被当成已连接（网关其实可达） | `offlineStateLine`、`offlineErrorCard`、`offlineFootNote` |
| superbrain | `quiet-hours` | 静默时段照弹通知（策略里静默时段被关掉；后台脚本与侧栏两个场景） | `notifyQuietHoursNoNotification`、`notifyQuietHoursNoNotificationOnHeartbeat`、`quietSideNoNotification` |
| superbrain | `notify-dedupe` | 同一告警反复弹通知（策略里关掉去重） | `notifyDedupeNoRepeat` |
| superbrain | `dashboard-series-missing` | 大屏时序端点没上线（`/status/series` 路由被拿掉） | `dashHeatStripRendered`、`dashDonutAndSparkRendered`、`dashAlertBarsRendered`、`dashDueAreaRendered`、`dashKpiValues`（探针在线率磁贴优先取时序桶，时序没了就回落到 `/extension/status` 的 probes，读数必然变） |
| superbrain | `popup-action-fails` | 弹窗动作服务端没执行（kill-switch 写端点返回 500） | `popupTypedConfirmSendsRequest`、`popupReceiptHasEvidence` |
| superbrain | `hub-snapshot-shape` | 防御快照形状被破坏（`status` 不是对象，模拟服务端回归） | `hubDefenseCard` |
| superbrain | `assistant-act-nochange` | 页面执行后读数没变（模拟点击没生效） | `assistantClickExecutes`、`assistantReceiptHasEvidence` |
| assistant | `action-protocol` | 动作白名单失效（首轮对话的站内动作 href 换成 `javascript:`） | `actionButtonOpensSitePath`、`chatActionButtons`、`chatActionUnsafeIgnored` |
| assistant | `action-unsafe-allowed` | 收紧失效：不安全链接不再被拒绝（`javascript:` / `data:` / 协议相对 / `vbscript:` 全换成站内路径） | `actionRejectsJavascript`、`actionRejectsData`、`actionRejectsProtocolRelative`、`actionRejectsVbscriptAndTrim`、`chatActionButtons`、`chatActionUnsafeIgnored` |
| assistant | `login-gate` | 未登录判断失效（未登录场景的 `ma:state` 改为成功） | `loggedOutStateLine`、`loggedOutLoginCardShown`、`loggedOutLoginCardVisible`、`loggedOutInputDisabled`、`loggedOutPlaceholder`、`loggedOutFootNote`、`loggedOutHero` |
| assistant | `fallback-actions` | 兜底按钮失效（回复去掉全部站内路径） | `fallbackActionButtons`、`fallbackActionOpensSitePath` |
| assistant | `no-site-tab` | 无站点页时不再自动开个人中心（补一个站点标签页） | `noSiteTabOpensAccount`、`noSiteTabStateLine`、`noSiteTabFootNote` |
| assistant | `account-failure` | 错误文案被吞掉（失败场景的 `ma:state` 改为成功） | `accountFailureStateLine`、`accountFailureFootNote`、`accountFailureLoginCardShown`、`accountFailureInputDisabled` |
| assistant | `error-grading` | 七级失败塌成服务端错误（跨级笼统文案回归） | `err_offline_text`、`err_ratelimit_text`、`err_model_text`、`err_forbidden_text`、`err_forbidden_entry`、`err_forbidden_works`、`err_bridge_text`、`err_bridge_entry`、`err_bridge_works`、`err_unauthenticated_text`、`err_unauthenticated_entry`、`err_unauthenticated_works`、`errLevelsDistinct` |
| assistant | `error-grading-open` | 七级失败塌成无权限（入口与文案被统一成一级） | `err_offline_text`、`err_offline_entry`、`err_offline_works`、`err_ratelimit_text`、`err_ratelimit_entry`、`err_ratelimit_works`、`err_model_text`、`err_model_entry`、`err_model_works`、`err_server_text`、`err_server_entry`、`err_server_works`、`err_bridge_text`、`err_bridge_entry`、`err_bridge_works`、`err_unauthenticated_text`、`err_unauthenticated_entry`、`err_unauthenticated_works`、`errLevelsDistinct` |
| assistant | `stop-abort-ignored` | 页面桥忽略取消（请求没被真正取消） | `stopCancelsBridgeRequest` |
| assistant | `stop-instant-reply` | 生成中不提供停止入口（对话立即返回） | `stopButtonShown`、`stopSendsAbort`、`stopNoteShown` |
| assistant | `sources` | 服务端溯源判定失效（事实与账户两轮的 `sources` 被清空） | `sourcesFactChips`、`sourcesFactOpensPricing`、`sourcesAccountBadge`、`sourcesAccountOpensAccount` |
| assistant | `sources-keyword-fallback` | 客户端退回关键词猜测（编造价格那一轮丢掉 `sources` 键） | `sourcesEmptyOverridesKeywords` |
| assistant | `clear-history` | 清空后服务端仍返回旧记录（服务端删除不生效） | `clearHistoryUiEmpty`、`clearNoResidualWarning`、`clearAfterReloadEmpty` |
| assistant | `bridge-abort` | 桥层没把取消信号交给 fetch 且服务端拒绝清空 | `bridgeChatAbortIsFaithful`、`bridgeChatFetchGotAbort`、`bridgeClearHistoryReturnsOk` |

`--self-test` 自身退出码：正例全绿且负例全部按预期转红 → `0`；出现「该红没红 / 不该红却红」→ `1`。
负例的子进程退出码逐条打印（全部必须非零）。

## 已知边界

- **桩 ≠ 真实扩展运行时**：不覆盖 service worker 生命周期、清单权限的浏览器侧执行、
  真实 cookie / CSRF、真实跨源请求、CSP、`chrome.storage` 的配额与并发语义。
  权限与暴露资源的判定是「manifest 声明 ↔ 源文件调用点」的静态对账，不是浏览器真的拒绝/放行。
- **词条表的覆盖边界**：服务端与落盘数据不翻译（告警名、根因、影响范围、能力卡名字、
  回执对象、账户称呼、`/api/superbrain/*` 返回的 `status` 协议值如「已接通」）；
  来源跟随服务端按「实际引用」给出的 `sources`，只有响应里**没有** `sources` 键的旧服务端
  才回落到中文关键词规则（英文回复可能命中不到）；动作兜底仍按站内路径匹配回复正文。
  用户版把**已经落地的对话气泡及其动作 / 来源 / 错误气泡当内容**，切换语言时不重画
  （新发的消息按新语言渲染）；管理员版的动作卡与错误卡会按缓存重画。
  页面挂件（`content-scripts/content.js`）自带一张 5 句的小表并读同一个 `sb.lang`，**夹具不覆盖**
  （管理台标签页在夹具里是桩）。
- **用户版语言偏好存在扩展页面的 `localStorage`**：夹具走 `file://`，Chromium 下可用；
  真实扩展里 `chrome-extension://` 同源共享。隐私模式或禁用存储时只保留本次页面的选择。
- **对比度测量是计算值**：前景取计算色、背景逐层合成，渐变取最亮色标（对浅色文字最不利）；
  不含图片背景、阴影、叠层与实际渲染后的抗锯齿差异。
- **分发一致性只核对本仓库**：不下载线上 `/downloads/` 的字节，因此「线上副本是否已按新登记值覆盖上传」
  仍需发布流程保证。
- **动作链接白名单（2026-12-13 收紧）**：客户端 `safeActionUrl()` 只认**站内相对路径**（`/path` 与
  `path`）与 **`https://` 绝对地址**；`javascript:` / `data:` / `vbscript:`（大小写不敏感、去首尾空白后
  再判）与 `//host/path` 协议相对链接一律拒绝——协议相对交给 `new URL(href, SITE)` 会被解析成
  **站外 origin**（`https://evil.example/x`），所以连可点按钮都不渲染，只留一条走词条表的说明
  「该动作链接不安全，已忽略。」。夹具断言的是「不渲染可点控件 + 说明文案来自词条表 +
  全程不产生站外 URL」三件事，不是「一个标签页都不开」；服务端 `_safe_href()` 同样直接拒绝。
- **账户摘要**：侧栏当前不直接调用 `ma:account`（本人账户摘要由服务端注入对话提示），
  所以 UI 层的失败文案断言落在 `ma:state` 失败路径上；桥层另用真实 content script 断言
  `ma:account` 失败时如实回传 `{ok:false,status}`。
- **桩数据与真实接口的漂移**：`state` / `alerts` 等响应是夹具里的固定数据，
  与服务端契约的漂移由 `server/tests` 负责，夹具不自动发现。
- **无网络可运行性**：所有网络出口都被桩接管；页面错误与控制台 error 计入失败。
- **等待策略**：沿用固定 `waitForTimeout`（与原夹具一致），不做墙钟断言；
  两个眨眼观察窗口各 5.2 秒，是整套夹具里最慢的一段（`--self-test` 跑 30 遍，约 20–25 分钟）。
- **ES 模块与 `file://`（0.3.0 起，0.4.0 加操控台）**：值班大屏、工具栏弹窗与操控台都是 `<script type="module" src>`，
  `file://` 下模块脚本默认被 CORS 拦掉，所以管理员版夹具声明了 `launchArgs: ['--allow-file-access-from-files']`
  （`lib/harness.cjs` 的 `runHarness` 按 `def.launchArgs` 透传，默认空数组 —— 用户版夹具不受影响）。
  这是**加载能力**而不是判据放宽：真实扩展运行时走 `chrome-extension://`，模块本来就能加载，
  这一点由 `chrome-runtime.cjs` 的 fact7 在真机上取证。
- **`node --check` 对 ESM 语法的 `.js` 是空转**（实测：写错语法也 exit 0），
  所以新界面模块另有 `esmModulesParse` 断言，走 `node --input-type=module --check` 逐个真解析。
