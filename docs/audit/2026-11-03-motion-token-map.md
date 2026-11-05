# 动效 token 逐条对照（2026-11-03 P0-2）

> 90 条 >400ms 的动效声明全部换成 token；数值不变，只换写法。
> 34 个新 token 定义在 `webui/src/assets/foundation.css:160-195`；1200ms 复用 `--dur-slow`，1800ms 复用 `--dur-pulse`。
> 每行 `改前 -> 改后 token`，token 解析值列与改前数值相同。

| # | 文件:行 | 属性 | 改前 | 改后 token | 解析值 |
|---|---|---|---|---|---|
| 1 | `webui/src/assets/base.css:1130` | `animation` | `1.4s` | `var(--dur-ambient-1400)` | `1400ms` |
| 2 | `webui/src/styles/chat-shared.css:156` | `animation` | `1.4s` | `var(--dur-ambient-1400)` | `1400ms` |
| 3 | `webui/src/styles/chat-shared.css:370` | `animation` | `1.4s` | `var(--dur-ambient-1400)` | `1400ms` |
| 4 | `webui/src/styles/chat-view.css:405` | `animation` | `0.8s` | `var(--dur-ambient-800)` | `800ms` |
| 5 | `webui/src/styles/chat-view.css:625` | `animation` | `1s` | `var(--dur-ambient-1000)` | `1000ms` |
| 6 | `webui/src/styles/chat-view.css:693` | `animation` | `0.9s` | `var(--dur-ambient-900)` | `900ms` |
| 7 | `webui/src/themes/ember/world.css:139` | `animation` | `26s` | `var(--dur-ambient-26000)` | `26000ms` |
| 8 | `webui/src/themes/ember/world.css:143` | `animation` | `34s` | `var(--dur-ambient-34000)` | `34000ms` |
| 9 | `webui/src/themes/marguerite-night/world.css:185` | `animation` | `46s` | `var(--dur-ambient-46000)` | `46000ms` |
| 10 | `webui/src/themes/miami/world.css:105` | `animation` | `32s` | `var(--dur-ambient-32000)` | `32000ms` |
| 11 | `webui/src/themes/miami/world.css:118` | `animation` | `9s` | `var(--dur-ambient-9000)` | `9000ms` |
| 12 | `webui/src/themes/synthwave/world.css:135` | `animation` | `6s` | `var(--dur-ambient-6000)` | `6000ms` |
| 13 | `webui/src/themes/vapor/world.css:154` | `animation` | `5.2s` | `var(--dur-ambient-5200)` | `5200ms` |
| 14 | `webui/src/themes/vapor/world.css:160` | `animation` | `24s` | `var(--dur-ambient-24000)` | `24000ms` |
| 15 | `webui/src/themes/vapor/world.css:168` | `animation` | `6s` | `var(--dur-ambient-6000)` | `6000ms` |
| 16 | `webui/src/components/chat/ActivityDisclosure.vue:252` | `animation` | `2.3s` | `var(--dur-ambient-2300)` | `2300ms` |
| 17 | `webui/src/components/chat/ArtifactInlineEditor.vue:416` | `animation` | `1s` | `var(--dur-ambient-1000)` | `1000ms` |
| 18 | `webui/src/components/chat/AssistantActivityTimeline.vue:342` | `animation` | `0.9s` | `var(--dur-ambient-900)` | `900ms` |
| 19 | `webui/src/components/chat/ChatArtifactList.vue:451` | `animation` | `1.4s` | `var(--dur-ambient-1400)` | `1400ms` |
| 20 | `webui/src/components/chat/ChatComposer.vue:1454` | `animation` | `0.8s` | `var(--dur-ambient-800)` | `800ms` |
| 21 | `webui/src/components/chat/ChatEffortSlider.vue:430` | `animation` | `2.6s` | `var(--dur-ambient-2600)` | `2600ms` |
| 22 | `webui/src/components/chat/ChatEffortSlider.vue:446` | `animation` | `3.8s` | `var(--dur-ambient-3800)` | `3800ms` |
| 23 | `webui/src/components/chat/ChatEffortSlider.vue:529` | `animation` | `2.2s` | `var(--dur-ambient-2200)` | `2200ms` |
| 24 | `webui/src/components/chat/ChatSessionRecoveryStatus.vue:145` | `animation` | `0.8s` | `var(--dur-ambient-800)` | `800ms` |
| 25 | `webui/src/components/chat/ChatStallNotice.vue:78` | `animation` | `1.6s` | `var(--dur-ambient-1600)` | `1600ms` |
| 26 | `webui/src/components/chat/ClarifyCard.vue:924` | `animation` | `1.2s` | `var(--dur-slow)` | `1200ms` |
| 27 | `webui/src/components/chat/CompactionEvent.vue:101` | `animation` | `0.9s` | `var(--dur-ambient-900)` | `900ms` |
| 28 | `webui/src/components/chat/HeartbeatWaitIndicator.vue:90` | `animation` | `1.4s` | `var(--dur-ambient-1400)` | `1400ms` |
| 29 | `webui/src/components/chat/OrchestrationRunCard.vue:646` | `animation` | `1.4s` | `var(--dur-ambient-1400)` | `1400ms` |
| 30 | `webui/src/components/chat/OrchestrationRunCard.vue:666` | `animation` | `1.2s` | `var(--dur-slow)` | `1200ms` |
| 31 | `webui/src/components/chat/OrchestrationRunCard.vue:719` | `animation` | `1.4s` | `var(--dur-ambient-1400)` | `1400ms` |
| 32 | `webui/src/components/chat/OrchestrationRunCard.vue:860` | `animation` | `1.2s` | `var(--dur-slow)` | `1200ms` |
| 33 | `webui/src/components/chat/RightSidebar.vue:1423` | `animation` | `1.2s` | `var(--dur-slow)` | `1200ms` |
| 34 | `webui/src/components/chat/RightSidebar.vue:1433` | `animation` | `1.2s` | `var(--dur-slow)` | `1200ms` |
| 35 | `webui/src/components/chat/RightSidebar.vue:1556` | `animation` | `1.2s` | `var(--dur-slow)` | `1200ms` |
| 36 | `webui/src/components/chat/RouterFxStrip.vue:709` | `animation` | `1.55s` | `var(--dur-ambient-1550)` | `1550ms` |
| 37 | `webui/src/components/chat/RouterFxStrip.vue:813` | `animation` | `2.8s` | `var(--dur-ambient-2800)` | `2800ms` |
| 38 | `webui/src/components/chat/RouterFxStrip.vue:939` | `animation` | `0.8s` | `var(--dur-ambient-800)` | `800ms` |
| 39 | `webui/src/components/chat/SharePreviewModal.vue:292` | `animation` | `0.7s` | `var(--dur-ambient-700)` | `700ms` |
| 40 | `webui/src/components/chat/SourcesRow.vue:417` | `animation` | `1.2s` | `var(--dur-slow)` | `1200ms` |
| 41 | `webui/src/components/chat/VideoArtifactCard.vue:395` | `animation` | `1.4s` | `var(--dur-ambient-1400)` | `1400ms` |
| 42 | `webui/src/components/DataTable.vue:215` | `animation` | `1.4s` | `var(--dur-ambient-1400)` | `1400ms` |
| 43 | `webui/src/components/GlassBackdrop.vue:66` | `animation` | `96s` | `var(--dur-ambient-96000)` | `96000ms` |
| 44 | `webui/src/components/GlassBackdrop.vue:81` | `animation` | `118s` | `var(--dur-ambient-118000)` | `118000ms` |
| 45 | `webui/src/components/GlassBackdrop.vue:90` | `animation` | `132s` | `var(--dur-ambient-132000)` | `132000ms` |
| 46 | `webui/src/components/GlassBackdrop.vue:100` | `animation` | `108s` | `var(--dur-ambient-108000)` | `108000ms` |
| 47 | `webui/src/components/GlassBackdrop.vue:111` | `animation` | `142s` | `var(--dur-ambient-142000)` | `142000ms` |
| 48 | `webui/src/components/HistoryLoadSentinel.vue:206` | `animation` | `0.8s` | `var(--dur-ambient-800)` | `800ms` |
| 49 | `webui/src/components/HistoryLoadSentinel.vue:252` | `animation-duration` | `1.6s` | `var(--dur-ambient-1600)` | `1600ms` |
| 50 | `webui/src/components/LoadingSpinner.vue:20` | `animation` | `0.8s` | `var(--dur-ambient-800)` | `800ms` |
| 51 | `webui/src/components/LoadingSpinner.vue:31` | `animation-duration` | `1.6s` | `var(--dur-ambient-1600)` | `1600ms` |
| 52 | `webui/src/components/OnboardingOverlay.vue:576` | `animation` | `0.6s` | `var(--dur-ambient-600)` | `600ms` |
| 53 | `webui/src/components/pet/DesktopPet.vue:1536` | `animation` | `1.6s` | `var(--dur-ambient-1600)` | `1600ms` |
| 54 | `webui/src/components/pet/DesktopPet.vue:1576` | `animation` | `2.8s` | `var(--dur-ambient-2800)` | `2800ms` |
| 55 | `webui/src/components/pet/DesktopPet.vue:1669` | `animation` | `1.5s` | `var(--dur-ambient-1500)` | `1500ms` |
| 56 | `webui/src/components/pet/DesktopPet.vue:1712` | `animation` | `3.2s` | `var(--dur-ambient-3200)` | `3200ms` |
| 57 | `webui/src/components/pet/DesktopPet.vue:1719` | `animation` | `3.2s` | `var(--dur-ambient-3200)` | `3200ms` |
| 58 | `webui/src/components/pet/DesktopPet.vue:1742` | `animation` | `1.1s` | `var(--dur-ambient-1100)` | `1100ms` |
| 59 | `webui/src/components/pet/DesktopPet.vue:1750` | `animation` | `0.5s` | `var(--dur-ambient-500)` | `500ms` |
| 60 | `webui/src/components/pet/DesktopPet.vue:1768` | `animation` | `2.8s` | `var(--dur-ambient-2800)` | `2800ms` |
| 61 | `webui/src/components/pet/DesktopPet.vue:1785` | `animation` | `2s` | `var(--dur-ambient-2000)` | `2000ms` |
| 62 | `webui/src/components/pet/DesktopPet.vue:1793` | `animation` | `2s` | `var(--dur-ambient-2000)` | `2000ms` |
| 63 | `webui/src/components/pet/DesktopPet.vue:1802` | `animation` | `0.6s` | `var(--dur-ambient-600)` | `600ms` |
| 64 | `webui/src/components/run/RunTrace.vue:1710` | `animation` | `1.4s` | `var(--dur-ambient-1400)` | `1400ms` |
| 65 | `webui/src/components/sessions/SessionsAttentionStrip.vue:137` | `animation` | `2s` | `var(--dur-ambient-2000)` | `2000ms` |
| 66 | `webui/src/components/sessions/SessionsAttentionStrip.vue:141` | `animation` | `2s` | `var(--dur-ambient-2000)` | `2000ms` |
| 67 | `webui/src/components/sessions/SessionsAttentionStrip.vue:160` | `animation` | `1.5s` | `var(--dur-ambient-1500)` | `1500ms` |
| 68 | `webui/src/components/sessions/SessionsLedger.vue:347` | `animation` | `1.5s` | `var(--dur-ambient-1500)` | `1500ms` |
| 69 | `webui/src/components/sessions/SessionsLedger.vue:354` | `animation` | `2s` | `var(--dur-ambient-2000)` | `2000ms` |
| 70 | `webui/src/components/settings/CrossProjectMemoryPanel.vue:693` | `animation` | `0.8s` | `var(--dur-ambient-800)` | `800ms` |
| 71 | `webui/src/components/settings/CustomProvidersSection.vue:1298` | `animation` | `0.9s` | `var(--dur-ambient-900)` | `900ms` |
| 72 | `webui/src/components/settings/ProfileCard.vue:180` | `animation` | `0.8s` | `var(--dur-ambient-800)` | `800ms` |
| 73 | `webui/src/components/settings/ProfileCard.vue:236` | `animation-duration` | `1.6s` | `var(--dur-ambient-1600)` | `1600ms` |
| 74 | `webui/src/components/settings/SettingsMemoryPanel.vue:1673` | `animation` | `0.8s` | `var(--dur-ambient-800)` | `800ms` |
| 75 | `webui/src/components/settings/SettingsMemoryPanel.vue:2100` | `animation-duration` | `1.6s` | `var(--dur-ambient-1600)` | `1600ms` |
| 76 | `webui/src/components/UpdateDialog.vue:890` | `animation` | `1.3s` | `var(--dur-ambient-1300)` | `1300ms` |
| 77 | `webui/src/components/workbench/ArtifactPreviewPanel.vue:547` | `animation` | `1.4s` | `var(--dur-ambient-1400)` | `1400ms` |
| 78 | `webui/src/components/workbench/BrowserCdpPanel.vue:354` | `animation` | `2.2s` | `var(--dur-ambient-2200)` | `2200ms` |
| 79 | `webui/src/views/ChannelsView.vue:1812` | `animation` | `0.9s` | `var(--dur-ambient-900)` | `900ms` |
| 80 | `webui/src/views/CronView.vue:1367` | `animation` | `2s` | `var(--dur-ambient-2000)` | `2000ms` |
| 81 | `webui/src/views/CronView.vue:1862` | `animation` | `60s` | `var(--dur-ambient-60000)` | `60000ms` |
| 82 | `webui/src/views/CronView.vue:1867` | `animation` | `12s` | `var(--dur-ambient-12000)` | `12000ms` |
| 83 | `webui/src/views/CronView.vue:2218` | `animation` | `1s` | `var(--dur-ambient-1000)` | `1000ms` |
| 84 | `webui/src/views/ExpertCenterView.vue:862` | `animation` | `1.4s` | `var(--dur-ambient-1400)` | `1400ms` |
| 85 | `webui/src/views/LogsView.vue:1069` | `animation` | `1s` | `var(--dur-ambient-1000)` | `1000ms` |
| 86 | `webui/src/views/PetOverlayView.vue:810` | `animation` | `1.6s` | `var(--dur-ambient-1600)` | `1600ms` |
| 87 | `webui/src/views/SkillsView.vue:1932` | `animation` | `0.8s` | `var(--dur-ambient-800)` | `800ms` |
| 88 | `webui/src/views/SplashView.vue:437` | `animation` | `26s` | `var(--dur-ambient-26000)` | `26000ms` |
| 89 | `webui/src/views/SplashView.vue:473` | `animation` | `60s` | `var(--dur-ambient-60000)` | `60000ms` |
| 90 | `webui/src/views/TaskOverlayView.vue:371` | `animation` | `1.8s` | `var(--dur-pulse)` | `1800ms` |

## 一致性校验

- 声明数：90；不同数值：36（34 个新 token + 2 个既有 token）。
- `var(--dur-*)` 引用 39 个，定义 39 个，缺失 0，未使用 0。
- 门禁 `motion_over_limit`：90 -> 0；既有 `check-webui-motion.mjs`：passed。
