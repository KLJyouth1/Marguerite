<!-- CodingWorkspace.vue — Marguerite Coding mode.
     Vue 3 <script setup>, typed TypeScript, CSS only, no external assets.
     No real builds. Toolchain probe is wired: on mount (unless a host
     passes `targets`) the component calls the Tauri `toolchain_probe`
     command via useToolchainProbe and maps real results into the target
     cards (see docs/design/toolchain-probe-implementation-2026-11-30.md).
     Until a probe runs, every card reads "Not checked yet" — unknown, not
     missing — and a failed / timed-out probe keeps it that way. A host
     that supplies real probe results via props can still show detected /
     partial / missing / unsupported. This layer never invents a result
     of its own. See README.md in this directory.
     iOS card visibility is the user's choice (Noah: "要不要隐藏用户定"):
     it is shown by default — on Windows the probe reports it
     `unsupported`, honestly — and a "Show iOS card" checkbox next to the
     re-check button lets the user hide it. Hiding is display-only: the
     probe still runs and the result is kept, so re-showing needs no
     re-probe. Preference lives in useToolchainDisplayPrefs
     (localStorage `marguerite.toolchain.display.v1`). -->
<template>
  <section class="coding" data-testid="coding-workspace" aria-label="Coding workspace">
    <!-- ── Header: project switcher ─────────────────────────────── -->
    <header class="coding__header">
      <div class="coding__title">
        <span class="coding__title-mark">&gt;_</span>
        <div>
          <h2>Coding</h2>
          <p class="coding__subtitle">Complete dev-environment surface</p>
        </div>
      </div>

      <div class="coding__switcher" data-testid="project-switcher" role="group" aria-label="Project switcher">
        <span class="coding__switcher-label">Project</span>
        <button
          v-for="project in projects"
          :key="project.id"
          type="button"
          :data-testid="`project-${project.id}`"
          :class="['coding__project-btn', { 'coding__project-btn--active': project.id === currentProjectId }]"
          :aria-pressed="project.id === currentProjectId"
          @click="switchProject(project.id)"
        >
          {{ project.name }}
        </button>
      </div>

      <p class="coding__directory" data-testid="current-directory" title="Current project directory">
        <span class="coding__directory-label">dir</span>
        <code>{{ currentDirectory }}</code>
      </p>
      <p v-if="usingSampleProjects" class="coding__sample-notice" data-testid="sample-projects-notice" role="note">
        {{ t('codingWorkspace.sampleProjectsNotice') }}
      </p>
      <p v-else-if="projectsLoading" class="coding__projects-status" data-testid="projects-loading" role="status">
        {{ t('codingWorkspace.projectsLoading') }}
      </p>
      <p
        v-else-if="projectsFailure"
        :class="['coding__projects-status', 'coding__projects-status--error']"
        :data-testid="projectsNotConnected ? 'projects-not-connected' : 'projects-error'"
        role="alert"
      >
        {{ projectsNotConnected
          ? t('codingWorkspace.projectsNotConnected', { error: projectsFailure.message })
          : t('codingWorkspace.projectsFailed', { error: projectsFailure.message }) }}
      </p>
      <p v-else-if="projectsEmpty" class="coding__projects-status" data-testid="projects-empty" role="status">
        {{ t('codingWorkspace.projectsEmpty') }}
      </p>
    </header>

    <!-- Status line (ref #2): one sentence is the only status outlet.
         Level 1: idle / waiting. Level 2: what was requested.
         Level 3: click to expand build details. Level 4 (terminal
         output) stays folded in the terminal pane below. -->
    <div class="coding__statusbar">
      <button
        type="button"
        class="coding__status"
        :class="{ 'is-busy': !!pendingAction }"
        data-testid="build-status"
        :aria-expanded="buildDetailsOpen"
        aria-controls="coding-build-details"
        @click="toggleBuildDetails"
      >
        <span class="coding__status-dot" :class="{ 'is-busy': !!pendingAction }" aria-hidden="true" />
        <span>{{ buildStatus }}</span>
        <span class="coding__status-caret" aria-hidden="true">{{ buildDetailsOpen ? '\u25b4' : '\u25be' }}</span>
      </button>
      <div v-if="buildDetailsOpen" id="coding-build-details" class="coding__build-details" data-testid="build-details">
        <p>{{ t('codingWorkspace.x46') }} {{ activeTargetLabel }}</p>
        <p>{{ t('codingWorkspace.x48') }} {{ lastRequest ?? t('codingWorkspace.x47') }}</p>
        <p>{{ t('codingWorkspace.x49') }} {{ terminalLines.length }} {{ t('codingWorkspace.x50') }}</p>
      </div>
    </div>

    <!-- ── Target cards ─────────────────────────────────────────── -->
    <div class="coding__targets" data-testid="target-cards" aria-label="Build targets">
      <article
        v-for="target in visibleTargets"
        :key="target.id"
        :data-testid="`target-card-${target.id}`"
        :class="['target', `target--${target.toolchain}`]"
      >
        <header class="target__header">
          <h3>{{ target.label }}</h3>
          <span
            :class="['target__badge', `target__badge--${target.toolchain}`]"
            :data-testid="`target-status-${target.id}`"
          >
            {{ toolchainBadgeLabel(target.toolchain) }}
          </span>
        </header>
        <p class="target__subtitle">{{ target.subtitle }}</p>
        <p class="target__detail">{{ target.toolchainDetail }}</p>
        <ul class="target__checklist">
          <li v-for="item in target.checklist" :key="item.label">
            <span
              :class="['target__check', { 'target__check--done': item.done && target.toolchain !== 'unchecked' && target.toolchain !== 'unsupported', 'target__check--unknown': target.toolchain === 'unchecked' || target.toolchain === 'unsupported' }]"
              aria-hidden="true"
            >
              {{ target.toolchain === 'unchecked' ? '?' : target.toolchain === 'unsupported' ? '–' : item.done ? '✓' : '○' }}
            </span>
            {{ item.label }}
          </li>
        </ul>
        <dl class="target__meta">
          <div>
            <dt>Last build</dt>
            <dd>{{ target.lastBuild ?? '— never' }}</dd>
          </div>
          <div>
            <dt>Last run</dt>
            <dd>{{ target.lastRun ?? '— never' }}</dd>
          </div>
        </dl>
        <!-- Per-card actions (B3, 2026-12-01): every button here either does
             something real or is honestly disabled. "Set as active target"
             switches the project (directory + file tree + editor + tool
             context move together via switchProject); "Re-check toolchain"
             re-runs the real Tauri toolchain probe; "Build" stays disabled
             because no build backend is wired in this layer — it must never
             pretend to build. Last build / Last run stay "— never" until a
             real build / run has happened in this layer; the probe does not
             invent them. -->
        <div class="target__actions">
          <button
            type="button"
            class="coding__btn"
            :data-testid="`target-select-${target.id}`"
            :disabled="target.id === currentProjectId"
            :title="target.id === currentProjectId ? t('codingWorkspace.alreadyCurrentTitle') : t('codingWorkspace.switchTargetTitle', { label: target.label })"
            @click="switchProject(target.id)"
          >
            {{ target.id === currentProjectId ? t('codingWorkspace.currentTarget') : t('codingWorkspace.setAsCurrent') }}
          </button>
          <button
            type="button"
            class="coding__btn"
            :data-testid="`target-reprobe-${target.id}`"
            :disabled="probing"
            :title="t('codingWorkspace.reprobeTitle')"
            @click="reprobeToolchain"
          >
            {{ t('codingWorkspace.reprobe') }}
          </button>
          <button
            type="button"
            class="coding__btn"
            :data-testid="`target-build-${target.id}`"
            disabled
            :title="t('codingWorkspace.buildTitle')"
          >
            {{ t('codingWorkspace.build') }}
          </button>
        </div>
      </article>
      <p class="coding__targets-note" data-testid="target-detection-note">
        Toolchain probe runs on mount through the Tauri toolchain_probe command
        (unless a host supplies target results). “Not checked” means the probe
        hasn't run or couldn't run here — for example outside the desktop shell —
        unknown, not missing; “Missing” is only shown when a probe ran and the
        toolchain was not found.
      </p>
      <div class="coding__targets-probe">
        <button
          type="button"
          data-testid="target-reprobe"
          class="coding__btn"
          :disabled="probing"
          @click="reprobeToolchain"
        >
          {{ probing ? 'Checking…' : 'Re-check toolchains' }}
        </button>
        <label class="coding__targets-display-toggle">
          <input
            type="checkbox"
            data-testid="toolchain-show-ios"
            :checked="showIosCard"
            @change="setShowIosCard(($event.target as HTMLInputElement).checked)"
          />
          Show iOS card
        </label>
        <span v-if="probeError" data-testid="target-probe-error" class="coding__targets-probe-error">{{ probeError }}</span>
        <span v-else-if="probedAt" data-testid="target-probed-at" class="coding__targets-probe-at">Last checked {{ probedAt }}</span>
      </div>
    </div>

    <!-- ── Workbench: tree / editor / run-test ──────────────────── -->
    <div class="coding__workbench">
      <aside class="coding__tree" data-testid="file-tree" aria-label="File tree">
        <h3>Files</h3>
        <ul>
          <li
            v-for="file in flatFiles"
            :key="file.path"
            :style="{ '--depth': file.depth }"
            :class="['coding__file', { 'coding__file--active': file.path === openFilePath }]"
          >
            <button
              v-if="file.kind === 'file'"
              type="button"
              :data-testid="`file-${file.path}`"
              @click="openFile(file.path)"
            >
              <span class="coding__file-icon" aria-hidden="true">{{ fileIcon(file.name) }}</span>
              {{ file.name }}
            </button>
            <span v-else class="coding__dir">
              <span aria-hidden="true">▸</span> {{ file.name }}/
            </span>
          </li>
        </ul>
        <p class="coding__tree-note">Tool context: <code data-testid="tool-context">{{ activeToolContext }}</code></p>
      </aside>

      <div class="coding__editor" data-testid="editor-pane">
        <div class="coding__editor-bar">
          <code>{{ openFilePath }}</code>
          <span class="coding__editor-lang">{{ editorLanguage }}</span>
        </div>
        <textarea
          v-model="openFileContent"
          data-testid="editor"
          class="coding__editor-input"
          :aria-label="`Editor — ${openFilePath}`"
          spellcheck="false"
        />
      </div>

      <aside class="coding__run" data-testid="run-panel" aria-label="Run and test panel">
        <h3>Run / Test</h3>
        <p class="coding__run-note">
          Run and test are requested from here. Nothing is executed by this
          layer — there is no backend wired in, so no build or test result
          is faked.
          <!-- 2026-11-30 闭环审计 B1/B2：两个按钮已禁用——点下去只会发一个本地事件、没有任何真实执行，
               留着可点是假执行；接线后再启用。审批卡与 requestRun / requestTest 逻辑保留，供接线后恢复。 -->
        </p>
        <div class="coding__run-actions">
          <button type="button" data-testid="run-btn" class="coding__btn coding__btn--primary" disabled :title="t('codingWorkspace.runDisabledTitle')" @click="requestRun">
            ▶ Run
          </button>
          <button type="button" data-testid="test-btn" class="coding__btn" disabled :title="t('codingWorkspace.testDisabledTitle')" @click="requestTest">
            ✓ Test
          </button>
        </div>
        <p v-if="fullAuthEnabled" class="coding__full-auth-note" data-testid="full-auth-notice" role="status">{{ t('codingWorkspace.x51') }}</p>
        <dl class="coding__run-meta">
          <div>
            <dt>Active target</dt>
            <dd>{{ activeTargetLabel }}</dd>
          </div>
          <div>
            <dt>Last request</dt>
            <dd data-testid="last-request">{{ lastRequest ?? '— none yet' }}</dd>
          </div>
        </dl>

        <!-- 结构化测试结果（§3.3-③）：只解析真实输出（粘贴 / 终端行 /
             宿主 testOutput prop）。Run / Test 按钮本身仍禁用——执行后端
             未接线，这里不执行任何命令，只解析已有的输出文本。 -->
        <div class="coding__tests" data-testid="test-results">
          <h4>{{ t('testResults.title') }}</h4>
          <p class="coding__tests-note">{{ t('testResults.hint') }}</p>
          <textarea
            v-model="pastedTestOutput"
            data-testid="test-output-input"
            class="coding__tests-input"
            :placeholder="t('testResults.pastePlaceholder')"
            :aria-label="t('testResults.pastePlaceholder')"
            spellcheck="false"
          />
          <div class="coding__tests-actions">
            <button type="button" data-testid="test-parse-pasted" class="coding__btn" :disabled="!pastedTestOutput.trim()" @click="parsePastedTests">{{ t('testResults.parsePasted') }}</button>
            <button type="button" data-testid="test-parse-terminal" class="coding__btn" :disabled="terminalLines.length === 0" @click="parseTerminalTests">{{ t('testResults.parseTerminal') }}</button>
          </div>
          <TestResultsTable :summary="testSummary" />
        </div>
      </aside>
    </div>

    <!-- Approval card (ref #9): tool execution is confirmed here first.
         Shield + title + what will happen + "Allow once" first +
         optional "always allow for this project" + revocable record
         (the remembered list is exposed and cleared via revokeRemembered).
         Nothing is executed by this layer either way. -->
    <div v-if="pendingAction" class="coding__approval" data-testid="approval-card" role="alertdialog" :aria-label="t('codingWorkspace.x52')">
      <svg class="coding__approval-shield" viewBox="0 0 24 24" width="22" height="22" aria-hidden="true">
        <path d="M12 2 L20 5 V11 C20 16.5 16.5 20.5 12 22 C7.5 20.5 4 16.5 4 11 V5 Z" fill="none" stroke="currentColor" stroke-width="1.8" />
        <path d="M8.5 12 L11 14.5 L15.5 9.5" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" />
      </svg>
      <div class="coding__approval-body">
        <h3>{{ t('codingWorkspace.x53') }}</h3>
        <p>{{ t('codingWorkspace.x54') }}<code>{{ currentProjectId }}</code>{{ t('codingWorkspace.x55') }} {{ pendingAction.kind === 'run' ? t('games.run') : t('console.channels.testConnection') }} {{ t('codingWorkspace.x56') }}</p>
        <label class="coding__approval-remember">
          <input type="checkbox" v-model="rememberAlways" data-testid="approval-remember" />
{{ t('codingWorkspace.x57') }}
        </label>
      </div>
      <div class="coding__approval-actions">
        <button type="button" data-testid="approval-allow" class="coding__btn coding__btn--primary" @click="approvePending">{{ t('chat.approval.allowOnce') }}</button>
        <button type="button" data-testid="approval-deny" class="coding__btn" @click="denyPending">{{ t('evolve.recordRejected') }}</button>
      </div>
    </div>

    <!-- Operation capsule (ref #11): a floating pill carries the
         outstanding request; it never pushes content aside. -->
    <div v-if="capsuleVisible" class="coding__capsule" data-testid="op-capsule" role="status">
      <span class="coding__capsule-ring" aria-hidden="true" />
      <span>{{ capsuleText }}</span>
      <button type="button" data-testid="capsule-dismiss" class="coding__capsule-dismiss" :aria-label="t('setup.runtime.migrationCompleteDismiss')" @click="dismissCapsule">\u00d7</button>
    </div>

    <!-- ── Terminal ─────────────────────────────────────────────── -->
    <div class="coding__terminal" :class="{ 'is-collapsed': !terminalOpen }" data-testid="terminal-pane" aria-label="Terminal">
      <div class="coding__terminal-bar">
        <span>Terminal</span>
        <button
          type="button"
          class="coding__terminal-toggle"
          data-testid="terminal-toggle"
          :aria-expanded="terminalOpen"
          @click="toggleTerminal"
        >{{ terminalOpen ? t('codingWorkspace.x58') : t('codingWorkspace.x59') }}</button>
        <span class="coding__terminal-dir">{{ currentDirectory }}</span>
      </div>
      <ol class="coding__terminal-lines">
        <li v-for="(line, i) in terminalLines" :key="i">
          <code>{{ line }}</code>
        </li>
      </ol>
      <div class="coding__terminal-input-row">
        <span aria-hidden="true">$</span>
        <input
          v-model="terminalInput"
          data-testid="terminal-input"
          class="coding__terminal-input"
          type="text"
          disabled
          :placeholder="t('codingWorkspace.terminalPlaceholder')"
          aria-label="Terminal input"
          :title="t('codingWorkspace.terminalTitle')"
          @keyup.enter="runCommand(terminalInput)"
        />
      </div>
    </div>
    <!-- 协作方舟：读本地 ark/ Markdown（用户自选），不调后端；只读视图。
         见 docs/design/collaboration-ark-2026-11-30.md 与 ark-skills/README.md。 -->
    <ArkPanel data-testid="ark-panel-section" />
  </section>
</template>

<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { parseTestOutput, type TestResultsSummary } from '@/utils/testResults'
import { applyProbeToTargets, probeToolchains } from '../../composables/useToolchainProbe'
import { useToolchainDisplayPrefs } from '../../composables/useToolchainDisplayPrefs'
import { useFullAuthorization } from '../../composables/useFullAuthorization'
import { useRpcStore } from '@/stores/rpc'
import {
  fetchWorkspaceProjects,
  type BridgeCode,
  type RpcCall,
  type WorkspaceProject,
} from '@/components/coding/codingWorkspaceBridge'
import ArkPanel from './ArkPanel.vue'
import TestResultsTable from './TestResultsTable.vue'

const { t } = useI18n()

/* ── Types ─────────────────────────────────────────────────────── */

/**
 * Toolchain probe outcome. 'unchecked' is the default: no probe ran in
 * this layer, so the state is unknown — never render it as 'missing'
 * (probe ran, not found) or 'detected' (probe ran, found). Hosts pass
 * real results via the `targets` prop; see
 * docs/design/toolchain-detection-2026-11-30.md.
 */
export type ToolchainState = 'detected' | 'missing' | 'partial' | 'unchecked' | 'unsupported'

/** Badge copy for a toolchain state. */
function toolchainBadgeLabel(state: ToolchainState): string {
  if (state === 'detected') return 'Detected'
  if (state === 'partial') return 'Partial'
  if (state === 'unchecked') return 'Not checked'
  if (state === 'unsupported') return 'Not supported'
  return 'Missing'
}

export interface FileNode {
  name: string
  path: string
  kind: 'file' | 'dir'
  children?: FileNode[]
}

export interface CodingProject {
  id: string
  name: string
  directory: string
  /** Tool context that switches with the project (android | wechat | ios | web). */
  toolContext: string
  files: FileNode[]
  openFile: string
  openFileContent: string
  /** Per-file preview content, keyed by path. */
  fileContents?: Record<string, string>
  terminalSeed?: string[]
}

export interface TargetChecklistItem {
  label: string
  done: boolean
}

export interface TargetStatus {
  id: 'android' | 'wechat' | 'ios' | 'web'
  label: string
  subtitle: string
  toolchain: ToolchainState
  toolchainDetail: string
  checklist: TargetChecklistItem[]
  /** Human-readable timestamp, or null when it has never happened. */
  lastBuild: string | null
  lastRun: string | null
}

/* ── Defaults: nothing is probed in this layer (all 'unchecked') ─── */

function defaultProjects(): CodingProject[] {
  return [
    {
      id: 'android',
      name: 'Marguerite Android',
      directory: '~/projects/marguerite-android',
      toolContext: 'android',
      openFile: 'app/src/main/java/app/marguerite/MainActivity.kt',
      openFileContent:
        'package app.marguerite\n\n// MainActivity — Android entry point.\n// Gradle / emulator status lives on the Android target card.\nclass MainActivity {\n  fun onCreate() {\n    // TODO: wire the Tauri/desktop bridge here.\n  }\n}\n',
      files: [
        {
          name: 'app', path: 'app', kind: 'dir', children: [
            {
              name: 'src', path: 'app/src', kind: 'dir', children: [
                { name: 'MainActivity.kt', path: 'app/src/main/java/app/marguerite/MainActivity.kt', kind: 'file' },
                { name: 'build.gradle.kts', path: 'app/build.gradle.kts', kind: 'file' },
              ],
            },
          ],
        },
        { name: 'settings.gradle.kts', path: 'settings.gradle.kts', kind: 'file' },
      ],
      fileContents: {
        'app/build.gradle.kts': '// app/build.gradle.kts\nplugins { id("com.android.application") }\n',
        'settings.gradle.kts': '// settings.gradle.kts\ninclude(":app")\n',
      },
      terminalSeed: ['$ gradle --version', 'Toolchain status not checked in this layer — see the Android target card.'],
    },
    {
      id: 'wechat',
      name: 'Marguerite Mini',
      directory: '~/projects/marguerite-mini',
      toolContext: 'wechat',
      openFile: 'pages/index/index.ts',
      openFileContent:
        '// pages/index/index.ts — WeChat Mini Program home page.\nPage({\n  data: { greeting: "你好，Marguerite" },\n  onLoad() {\n    // Preview via the WeChat DevTools QR flow (see target card).\n  },\n})\n',
      files: [
        { name: 'app.json', path: 'app.json', kind: 'file' },
        { name: 'project.config.json', path: 'project.config.json', kind: 'file' },
        {
          name: 'pages', path: 'pages', kind: 'dir', children: [
            { name: 'index.ts', path: 'pages/index/index.ts', kind: 'file' },
          ],
        },
      ],
      fileContents: {
        'app.json': '{\n  "pages": ["pages/index/index"],\n  "window": { "navigationBarTitleText": "Marguerite" }\n}\n',
        'project.config.json': '{\n  "appid": "— set in WeChat DevTools —",\n  "projectname": "marguerite-mini"\n}\n',
      },
      terminalSeed: ['$ ls project.config.json', 'project.config.json is sample content — WeChat DevTools status not checked.'],
    },
    {
      id: 'web',
      name: 'Marguerite Web',
      directory: '~/projects/marguerite/webui',
      toolContext: 'web',
      openFile: 'src/App.vue',
      openFileContent:
        '<!-- src/App.vue — Tauri web/desktop shell. -->\n<template>\n  <main id="app">\n    <!-- ModesView mounts CodingWorkspace / OfficeStudio here. -->\n  </main>\n</template>\n',
      files: [
        { name: 'package.json', path: 'package.json', kind: 'file' },
        {
          name: 'src', path: 'src', kind: 'dir', children: [
            { name: 'App.vue', path: 'src/App.vue', kind: 'file' },
            { name: 'main.ts', path: 'src/main.ts', kind: 'file' },
          ],
        },
      ],
      fileContents: {
        'package.json': '{\n  "name": "marguerite-webui",\n  "scripts": { "typecheck": "vue-tsc --noEmit" }\n}\n',
        'src/main.ts': '// src/main.ts\nimport { createApp } from "vue"\nimport App from "./App.vue"\ncreateApp(App).mount("#app")\n',
      },
      terminalSeed: ['$ npm run typecheck', 'Toolchain status not checked in this layer — see the Web / Desktop target card.'],
    },
  ]
}

function defaultTargets(): TargetStatus[] {
  return [
    {
      id: 'android',
      label: 'Android',
      subtitle: 'Gradle · emulator AVD · APK build',
      toolchain: 'unchecked',
      toolchainDetail: 'Not checked yet — toolchain probe runs on mount via the Tauri toolchain_probe command; status unknown until it returns. Gradle / emulator status is unknown, not missing.',
      checklist: [
        { label: 'Gradle installed', done: false },
        { label: 'Emulator AVD configured', done: false },
        { label: 'APK build', done: false },
      ],
      lastBuild: null,
      lastRun: null,
    },
    {
      id: 'wechat',
      label: 'WeChat Mini Program',
      subtitle: 'Project config · preview QR · DevTools',
      toolchain: 'unchecked',
      toolchainDetail: 'Not checked yet — toolchain probe runs on mount via the Tauri toolchain_probe command; status unknown until it returns. DevTools status is unknown, not missing.',
      checklist: [
        { label: 'project.config.json present', done: false },
        { label: 'WeChat DevTools installed', done: false },
        { label: 'Preview QR flow', done: false },
      ],
      lastBuild: null,
      lastRun: null,
    },
    {
      id: 'ios',
      label: 'iOS Simulator',
      subtitle: 'Simulator list · build / run',
      toolchain: 'unchecked',
      toolchainDetail: 'Not checked yet — toolchain probe runs on mount via the Tauri toolchain_probe command; status unknown until it returns. iOS Simulator needs macOS + Xcode; on other platforms it is unsupported, not missing.',
      checklist: [
        { label: 'Simulator runtime available', done: false },
        { label: 'Xcode build', done: false },
        { label: 'Run on simulator', done: false },
      ],
      lastBuild: null,
      lastRun: null,
    },
    {
      id: 'web',
      label: 'Web / Desktop',
      subtitle: 'Tauri webui · existing desktop shell',
      toolchain: 'unchecked',
      toolchainDetail: 'Not checked yet — toolchain probe runs on mount via the Tauri toolchain_probe command; status unknown until it returns. Node / npm / webui presence is unknown, not missing.',
      checklist: [
        { label: 'Node / npm available', done: false },
        { label: 'WebUI source present', done: false },
        { label: 'Tauri desktop shell', done: false },
      ],
      lastBuild: null,
      lastRun: null,
    },
  ]
}

/* ── Props / emits ─────────────────────────────────────────────── */
/* NOTE: defaults are resolved in setup body (below), not in
   withDefaults — defineProps() is hoisted and cannot reference the
   local defaultProjects()/defaultTargets() factories. */

const props = defineProps<{
  projects?: CodingProject[]
  targets?: TargetStatus[]
  initialProjectId?: string
  /** 宿主喂入的真实测试输出（有才解析）；平时为空，不伪造。 */
  testOutput?: string | null
}>()

/* Probe state: real results from the Tauri toolchain_probe command.
   `probedTargets` overrides the defaults (and, once set by a manual
   re-check, a host-supplied `targets` prop too — the newest probe wins). */
const probedTargets = ref<TargetStatus[] | null>(null)
const probeError = ref<string | null>(null)
const probing = ref(false)
const probedAt = ref<string | null>(null)

/* ── 真实项目列表（WEB-02）：经 codingWorkspaceBridge → RPC workspaces.list ──
 * 宿主的 `projects` prop 仍然优先；无宿主时挂载即拉真实项目。
 * 诚实状态机：loading / not-connected / failed 各自显式渲染，失败绝不伪装成
 * 空列表或假项目；仅当 RPC 明确不可用（方法不存在，或本组件没有 RPC 层可寻）
 * 才回退示例项目，且保留 sampleProjectsNotice 可见提示。 */
let rpcStoreInstance: ReturnType<typeof useRpcStore> | null = null
try {
  rpcStoreInstance = useRpcStore()
} catch (error) {
  // 无活动 Pinia（纯展示测试 / 无宿主嵌入）：本层没有 RPC 通道，等同方法不可用。
  // 后台诊断留痕：这是探测性降级而非用户可见失败，但静默吞掉会让「为什么显示示例项目」
  // 无从排查，所以显式 warn 并保留原因。
  console.warn('[coding-workspace] 无可用 RPC 层，回退示例项目并置 not-connected 态', error)
  rpcStoreInstance = null
}
const rpcStore = rpcStoreInstance

/** 真实工作区 → 组件 CodingProject 形状：只接线真实 path；文件树 / 工具链上下文未经本层探测，留空不伪造。 */
function toCodingProject(project: WorkspaceProject): CodingProject {
  return {
    id: project.id || project.path,
    name: project.name || project.path,
    directory: project.path,
    toolContext: '',
    files: [],
    openFile: '',
    openFileContent: '',
  }
}

const realProjects = ref<CodingProject[] | null>(null)
const projectsFailure = ref<{ code: BridgeCode; message: string } | null>(null)
/** 示例项目回退只在 RPC 明确不可用时启用（见上方诚实契约）。 */
const projectsSampleFallback = ref(rpcStore === null)
const projectsLoading = ref(props.projects === undefined && rpcStore !== null)

async function loadProjects(): Promise<void> {
  const store = rpcStore
  if (props.projects !== undefined || !store) return
  projectsLoading.value = true
  projectsFailure.value = null
  const call: RpcCall = (method, params) => store.call<Record<string, unknown>>(method, params)
  const result = await fetchWorkspaceProjects(call)
  projectsLoading.value = false
  if (result.ok) {
    realProjects.value = result.projects.map(toCodingProject)
    return
  }
  if (result.code === 'METHOD_UNAVAILABLE') {
    projectsSampleFallback.value = true
    return
  }
  projectsFailure.value = { code: result.code, message: result.error }
}

/** Resolved props: caller-supplied values, real gateway projects, or clearly labelled sample projects. */
const projects = computed<CodingProject[]>(() => {
  if (props.projects !== undefined) return props.projects
  if (realProjects.value !== null) return realProjects.value
  if (projectsSampleFallback.value) return defaultProjects()
  return []
})
const usingSampleProjects = computed(
  () => props.projects === undefined && realProjects.value === null && projectsSampleFallback.value,
)
const projectsNotConnected = computed(() => projectsFailure.value?.code === 'NOT_CONNECTED')
const projectsEmpty = computed(
  () => props.projects === undefined && realProjects.value !== null && realProjects.value.length === 0,
)
const targets = computed(() => probedTargets.value ?? props.targets ?? defaultTargets())

/* iOS card visibility is the user's choice, default shown. Display-only:
   hiding removes the card from the DOM but leaves `targets` (and the
   probe that fills it) untouched, so re-showing restores the last
   probed state without a re-probe. */
const { showIosCard, setShowIosCard } = useToolchainDisplayPrefs()
const visibleTargets = computed(() =>
  targets.value.filter((target) => target.id !== 'ios' || showIosCard.value),
)
const initialProjectId = computed(() => props.initialProjectId ?? 'android')

const emit = defineEmits<{
  (e: 'project-switch', payload: { id: string; directory: string; openFile: string; toolContext: string }): void
  (e: 'run-requested', payload: { kind: 'run' | 'test'; projectId: string }): void
}>()

/* ── State — the four things a project switch must move together ── */

const currentProjectId = ref(initialProjectId.value)
const currentDirectory = ref('')
const fileTree = ref<FileNode[]>([])
const openFilePath = ref('')
const openFileContent = ref('')
const activeToolContext = ref('')
const terminalLines = ref<string[]>([])
const terminalInput = ref('')
const lastRequest = ref<string | null>(null)

/* ── 结构化测试结果（§3.3-③）────────────────────────────────────────
 * 解析器只认真实输出：粘贴的文本，或终端当前已有的行（今天只是种子行，
 * 解析结果就是「未解析」，不伪装成用例）。宿主也可经 testOutput prop
 * 喂真实输出。0 用例 = 未解析，绝不渲染成通过。 */
const pastedTestOutput = ref('')
const testSummary = ref<TestResultsSummary | null>(null)

function parsePastedTests(): void {
  testSummary.value = parseTestOutput(pastedTestOutput.value)
}

function parseTerminalTests(): void {
  testSummary.value = parseTestOutput(terminalLines.value.join('\n'))
}

watch(
  () => props.testOutput,
  (next) => {
    if (typeof next === 'string' && next.trim()) testSummary.value = parseTestOutput(next)
  },
)
const terminalOpen = ref(false)
const buildDetailsOpen = ref(false)
const pendingAction = ref<{ kind: 'run' | 'test' } | null>(null)

/* Full authorization (ref #9 extension): an explicit user opt-in that
 * skips the approval card for Run / Test. Default off; the decision
 * point re-reads storage (isEnabledNow), so flipping the switch in
 * Settings takes effect without remounting. Every skip is written to
 * the local audit log via recordSkip(). The backend approval chain
 * (approval_decide) is untouched — this only stops the card popping.
 * 注意：模板里必须用顶层 fullAuthEnabled，不要写 fullAuth.enabled——
 * 嵌在普通对象里的 ref 在模板中不会自动解包，会恒为真，提示行将
 * 永远显示（2026-11-30 harness 首跑 4 个测试因此失败，已修）。 */
const fullAuth = useFullAuthorization()
const fullAuthEnabled = fullAuth.enabled
const rememberAlways = ref(false)
const rememberedProjects = ref<Set<string>>(new Set())
const capsuleVisible = ref(false)
const capsuleText = ref('')

/** One-sentence build status (ref #2, level 1/2). */
const buildStatus = computed(() => {
  if (pendingAction.value) return `\u7b49待确认 \u00b7 \u8bf7求${pendingAction.value.kind === 'run' ? '\u8fd0行' : '\u6d4b试'} ${activeTargetLabel.value}`
  if (lastRequest.value) return lastRequest.value
  return t('codingWorkspace.executionUnavailableStatus', { target: activeTargetLabel.value })
})

function toggleBuildDetails(): void {
  buildDetailsOpen.value = !buildDetailsOpen.value
}

function toggleTerminal(): void {
  terminalOpen.value = !terminalOpen.value
}

function applyProject(project: CodingProject): void {
  // One synchronous block: directory + file tree + editor file + tool
  // context are updated together, never one without the others.
  currentProjectId.value = project.id
  currentDirectory.value = project.directory
  fileTree.value = project.files
  openFilePath.value = project.openFile
  openFileContent.value = project.openFileContent
  activeToolContext.value = project.toolContext
  terminalLines.value = [...(project.terminalSeed ?? [`$ cd ${project.directory}`])]
}

/** Atomic project switch. Returns false and changes nothing if the id is unknown. */
function switchProject(projectId: string): boolean {
  const project = projects.value.find((p) => p.id === projectId)
  if (!project) return false
  applyProject(project)
  emit('project-switch', {
    id: project.id,
    directory: project.directory,
    openFile: project.openFile,
    toolContext: project.toolContext,
  })
  return true
}

function openFile(path: string): void {
  const project = projects.value.find((p) => p.id === currentProjectId.value)
  if (!project) return
  openFilePath.value = path
  openFileContent.value =
    project.fileContents?.[path] ?? `// ${path}\n// No preview content bundled in this layer.\n`
}

/**
 * Retained for wiring: the terminal input is disabled until a real
 * execution channel exists (B2, 2026-11-30 闭环审计), so this is
 * currently unreachable from the UI. Do not re-enable the input
 * without replacing the echo below with a real invoke.
 */
function runCommand(command: string): void {
  const cmd = command.trim()
  if (!cmd) return
  terminalLines.value.push(`$ ${cmd}`)
  terminalLines.value.push('Noted — no backend wired in this layer, so this command was not executed.')
  terminalInput.value = ''
}

/** Run / Test now open the approval card first (ref #9). A project
 *  the user marked "always allow" skips the card; the approval is
 *  revocable via revokeRemembered(). Behaviour change vs. the
 *  previous version, where requestRun/requestTest emitted at once. */
function requestRun(): void {
  requestAction('run')
}

function requestTest(): void {
  requestAction('test')
}

function requestAction(kind: 'run' | 'test'): void {
  if (fullAuth.isEnabledNow()) {
    fullAuth.recordSkip({ action: kind, surface: 'coding', detail: currentProjectId.value })
    doRequest(kind)
    return
  }
  if (rememberedProjects.value.has(currentProjectId.value)) {
    doRequest(kind)
    return
  }
  rememberAlways.value = false
  pendingAction.value = { kind }
}

function approvePending(): void {
  if (!pendingAction.value) return
  const kind = pendingAction.value.kind
  if (rememberAlways.value) rememberedProjects.value.add(currentProjectId.value)
  pendingAction.value = null
  doRequest(kind)
}

function denyPending(): void {
  if (!pendingAction.value) return
  const kind = pendingAction.value.kind
  pendingAction.value = null
  lastRequest.value = `${kind === 'run' ? 'Run' : 'Test'} declined by user — nothing was requested`
}

/** Revoke a remembered "always allow" for one project (or all). */
function revokeRemembered(projectId?: string): void {
  if (projectId) rememberedProjects.value.delete(projectId)
  else rememberedProjects.value.clear()
}

function dismissCapsule(): void {
  capsuleVisible.value = false
}

function doRequest(kind: 'run' | 'test'): void {
  const label = kind === 'run' ? 'Run' : 'Test'
  lastRequest.value = `${label} requested — not executed (no backend in this layer)`
  terminalLines.value.push(`$ ${kind} — requested, not executed (no backend in this layer)`)
  capsuleText.value = `\u5df2请求${kind === 'run' ? '\u8fd0行' : '\u6d4b试'} \u00b7 ${activeTargetLabel.value} \u00b7 \u7b49待宿主执行`
  capsuleVisible.value = true
  emit('run-requested', { kind, projectId: currentProjectId.value })
}

/* ── Toolchain probe: real results via the Tauri toolchain_probe command ── */

/**
 * Run the probe once and map real results into the target cards.
 * A failed / timed-out probe leaves the cards exactly as they were
 * (still 'unchecked' on first run) and only records the reason —
 * failure is never rendered as 'missing'.
 */
async function reprobeToolchain(): Promise<void> {
  if (probing.value) return
  probing.value = true
  probeError.value = null
  try {
    const outcome = await probeToolchains()
    if (outcome.ok) {
      probedTargets.value = applyProbeToTargets(targets.value, outcome.result)
      probedAt.value = outcome.result.probedAt
    } else {
      probeError.value = outcome.reason ?? 'Toolchain probe failed.'
    }
  } catch (error) {
    probeError.value =
      error instanceof Error ? `Toolchain probe failed: ${error.message}` : 'Toolchain probe failed.'
  } finally {
    probing.value = false
  }
}

onMounted(() => {
  // Only auto-probe when no host supplied targets: a host that passes
  // `targets` owns the data. Manual re-check always runs the probe.
  if (props.targets === undefined) void reprobeToolchain()
  // Real project list (WEB-02): skipped when a host owns `projects`, and
  // when no RPC layer exists here (falls back to labelled samples).
  void loadProjects()
})

/* ── Derived ───────────────────────────────────────────────────── */

interface FlatFile {
  name: string
  path: string
  kind: 'file' | 'dir'
  depth: number
}

function flatten(nodes: FileNode[], depth = 0, out: FlatFile[] = []): FlatFile[] {
  for (const node of nodes) {
    out.push({ name: node.name, path: node.path, kind: node.kind, depth })
    if (node.children) flatten(node.children, depth + 1, out)
  }
  return out
}

const flatFiles = computed(() => flatten(fileTree.value))

const editorLanguage = computed(() => {
  if (openFilePath.value.endsWith('.kt')) return 'Kotlin'
  if (openFilePath.value.endsWith('.ts')) return 'TypeScript'
  if (openFilePath.value.endsWith('.vue')) return 'Vue'
  if (openFilePath.value.endsWith('.json')) return 'JSON'
  return 'Text'
})

const activeTargetLabel = computed(() => {
  const target = targets.value.find((t) => t.id === (activeToolContext.value as TargetStatus['id']))
  return target ? target.label : activeToolContext.value
})

function fileIcon(name: string): string {
  if (name.endsWith('.kt')) return 'K'
  if (name.endsWith('.ts')) return 'T'
  if (name.endsWith('.vue')) return 'V'
  if (name.endsWith('.json')) return '{ }'
  return '·'
}

// Initialise from the initial project — silently, via the same atomic
// path, but without emitting: mounting is not a switch. When the real
// project list arrives asynchronously (loadProjects), the same watcher
// applies the first real project; a project already applied and still
// present in the list is never disturbed.
let projectApplied = false
watch(
  projects,
  (list) => {
    if (projectApplied && list.some((p) => p.id === currentProjectId.value)) return
    const initial = list.find((p) => p.id === initialProjectId.value) ?? list[0]
    if (initial) {
      applyProject(initial)
      projectApplied = true
    }
  },
  { immediate: true },
)

defineExpose({
  switchProject,
  openFile,
  runCommand,
  requestRun,
  requestTest,
  approvePending,
  denyPending,
  revokeRemembered,
  setFullAuthorization: fullAuth.setEnabled,
  fullAuthorizationEnabled: fullAuth.enabled,
  fullAuthorizationAuditLog: fullAuth.auditLog,
  dismissCapsule,
  reprobeToolchain,
  showIosCard,
  setShowIosCard,
  probing,
  probeError,
  probedAt,
  toggleTerminal,
  toggleBuildDetails,
  pendingAction,
  rememberAlways,
  rememberedProjects,
  capsuleVisible,
  capsuleText,
  terminalOpen,
  buildDetailsOpen,
  buildStatus,
  testSummary,
  parsePastedTests,
  parseTerminalTests,
  currentProjectId,
  currentDirectory,
  fileTree,
  openFilePath,
  openFileContent,
  activeToolContext,
  terminalLines,
  lastRequest,
  projectsLoading,
  projectsFailure,
  projectsNotConnected,
  realProjects,
  usingSampleProjects,
  loadProjects,
})
</script>

<style scoped>
/* Coding visual language: cool slate + mint, monospaced, high-density.
   Deliberately unlike Video (dark/amber) and Office (light paper/serif). */
.coding {
  background: var(--slate-900);
  color: var(--slate-200);
  font-family: ui-monospace, 'SF Mono', Menlo, Consolas, monospace;
  font-size: 12px;
  line-height: 1.45;
  padding: var(--sp-3);
  display: flex;
  flex-direction: column;
  gap: var(--sp-3);
  min-height: 100%;
  box-sizing: border-box;
}
.coding h2, .coding h3 { margin: 0; font-size: 13px; letter-spacing: 0.04em; }
.coding p { margin: 0; }
.coding code { font-family: inherit; }

/* Status line (ref #2): one sentence, hairline box, breathing dot
   while an approval is outstanding. */
.coding__statusbar { background: var(--slate-950); border: 1px solid var(--slate-800); border-radius: var(--radius-sm); padding: var(--sp-2) var(--sp-3); }
.coding__status {
  display: inline-flex; align-items: center; gap: var(--sp-2);
  background: none; border: 1px solid transparent; border-radius: 999px;
  color: var(--slate-400); font: inherit; font-size: 12px;
  padding: var(--sp-1) var(--sp-3) var(--sp-1) var(--sp-2); cursor: pointer;
}
.coding__status:hover { border-color: var(--slate-700); }
.coding__status.is-busy { color: var(--mint); background: var(--mint-deep); }
.coding__status-dot { width: 8px; height: 8px; flex-shrink: 0; border-radius: 999px; background: var(--slate-400); }
.coding__status-dot.is-busy { background: var(--mint); animation: coding-breathe var(--dur-ambient-2400) ease-in-out infinite; }
@keyframes coding-breathe {
  0%, 100% { opacity: 0.45; transform: scale(0.85); }
  50% { opacity: 1; transform: scale(1.15); }
}
.coding__status-caret { font-size: 11px; opacity: 0.7; }
.coding__build-details { display: flex; flex-direction: column; gap: var(--sp-1); padding: var(--sp-2) var(--sp-1) var(--sp-1); color: var(--slate-400); font-size: 11px; }
.coding__build-details p { margin: 0; }

/* Approval card (ref #9): shield + title + explanation; "Allow once"
   (mint, first) vs "Decline" (ghost). Mint only on the primary action. */
.coding__approval {
  display: flex; gap: var(--sp-3); align-items: flex-start;
  background: var(--slate-950); border: 1px solid var(--mint); border-radius: var(--radius-sm); padding: var(--sp-3);
}
.coding__approval-shield { color: var(--mint); flex-shrink: 0; margin-top: 2px; }
.coding__approval-body { flex: 1; min-width: 0; }
.coding__approval-body p { color: var(--slate-400); font-size: 11px; margin: var(--sp-2) 0; line-height: 1.6; }
.coding__approval-body code { color: var(--mint); }
.coding__approval-remember { display: flex; gap: var(--sp-2); align-items: center; color: var(--slate-400); font-size: 11px; cursor: pointer; }
.coding__approval-actions { display: flex; gap: var(--sp-2); flex-shrink: 0; }

/* Operation capsule (ref #11): floats, slides in var(--dur-enter), breathing ring. */
.coding__capsule {
  position: sticky; bottom: 8px; z-index: 5;
  display: flex; align-items: center; gap: var(--sp-3);
  align-self: flex-start; max-width: 100%;
  background: var(--slate-950); border: 1px solid var(--mint); border-radius: 999px;
  padding: var(--sp-2) var(--sp-2) var(--sp-2) var(--sp-3); font-size: 12px;
  box-shadow: 0 8px 24px var(--shade-40);
  animation: coding-capsule-in var(--dur-enter) cubic-bezier(0.16, 1, 0.3, 1);
}
@keyframes coding-capsule-in { from { opacity: 0; transform: translateY(8px); } to { opacity: 1; transform: translateY(0); } }
.coding__capsule-ring {
  width: 10px; height: 10px; flex-shrink: 0; border-radius: 999px;
  border: 2px solid var(--mint); animation: coding-breathe var(--dur-ambient-2400) ease-in-out infinite;
}
.coding__capsule-dismiss { background: none; border: none; color: var(--slate-400); font: inherit; font-size: 14px; cursor: pointer; padding: 0 var(--sp-2); }
.coding__capsule-dismiss:hover { color: var(--mint); }

/* Terminal folded by default (ref #2): the lines stay in the DOM so
   nothing is lost, but the pane collapses to its bar until opened. */
.coding__terminal-toggle { background: none; border: 1px solid var(--slate-700); border-radius: var(--radius-xs); color: var(--mint); font: inherit; font-size: 11px; padding: 2px 8px; cursor: pointer; }
.coding__terminal.is-collapsed .coding__terminal-lines,
.coding__terminal.is-collapsed .coding__terminal-input-row { display: none; }

.coding__header {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--sp-3);
  background: var(--slate-950);
  border: 1px solid var(--slate-800);
  border-radius: var(--radius-sm);
  padding: var(--sp-2) var(--sp-3);
}
.coding__title { display: flex; align-items: center; gap: var(--sp-2); }
.coding__title-mark { color: var(--mint); font-weight: 700; font-size: 16px; }
.coding__subtitle { color: var(--slate-400); font-size: 11px; }
.coding__switcher { display: flex; align-items: center; gap: var(--sp-2); margin-left: auto; }
.coding__switcher-label { color: var(--slate-400); text-transform: uppercase; font-size: 11px; letter-spacing: 0.08em; }
.coding__project-btn {
  background: var(--slate-800);
  color: var(--slate-200);
  border: 1px solid var(--slate-700);
  border-radius: var(--radius-sm);
  padding: var(--sp-1) var(--sp-3);
  font: inherit;
  cursor: pointer;
}
.coding__project-btn--active { border-color: var(--mint); color: var(--mint); background: var(--mint-deep); }
.coding__directory { color: var(--slate-400); }
.coding__directory code { color: var(--mint); }
.coding__sample-notice { flex-basis: 100%; margin: 0; color: var(--amber-warn); }
.coding__projects-status { flex-basis: 100%; margin: 0; color: var(--slate-400); }
.coding__projects-status--error { color: var(--red-missing); }

.coding__targets {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(210px, 1fr));
  gap: var(--sp-2);
}
.target {
  background: var(--slate-950);
  border: 1px solid var(--slate-800);
  border-left: 3px solid var(--slate-700);
  border-radius: var(--radius-sm);
  padding: var(--sp-3);
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
}
.target--detected { border-left-color: var(--mint); }
.target--partial { border-left-color: var(--amber-warn); }
.target--missing { border-left-color: var(--red-missing); }
.target--unchecked { border-left-color: var(--slate-400); }
.target--unsupported { border-left-color: var(--slate-400); }
.target__header { display: flex; justify-content: space-between; align-items: baseline; gap: var(--sp-2); }
.target__badge {
  font-size: 11px;
  text-transform: uppercase;
  letter-spacing: 0.08em;
  padding: 2px 7px;
  border-radius: 999px;
  border: 1px solid currentColor;
  white-space: nowrap;
}
.target__badge--detected { color: var(--mint); }
.target__badge--partial { color: var(--amber-warn); }
.target__badge--missing { color: var(--red-missing); }
.target__badge--unchecked { color: var(--slate-400); }
.target__badge--unsupported { color: var(--slate-400); }
.target__subtitle { color: var(--slate-400); font-size: 11px; }
.target__detail { color: var(--slate-200); }
.target__checklist { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 2px; }
.target__check { color: var(--slate-400); display: inline-block; width: 16px; }
.target__check--done { color: var(--mint); }
.target__check--unknown { color: var(--slate-400); }
.coding__targets-note { color: var(--slate-400); font-size: 11px; margin: var(--sp-2) 0 0; }
.coding__targets-probe { display: flex; align-items: center; gap: var(--sp-2); flex-wrap: wrap; grid-column: 1 / -1; }
.coding__targets-probe-error { color: var(--amber-warn); font-size: 11px; }
.coding__targets-display-toggle { display: inline-flex; gap: var(--sp-2); align-items: center; color: var(--slate-400); font-size: 11px; cursor: pointer; }
.coding__targets-display-toggle input { accent-color: var(--mint); cursor: pointer; }
.coding__targets-probe-at { color: var(--slate-400); font-size: 11px; }
.target__meta { margin: 0; display: flex; gap: var(--sp-4); color: var(--slate-400); font-size: 11px; }
.target__meta dt { display: inline; }
.target__meta dd { display: inline; margin: 0 0 0 var(--sp-1); color: var(--slate-200); }
.target__actions { margin: var(--sp-3) 0 0; display: flex; gap: var(--sp-2); flex-wrap: wrap; }
.target__actions .coding__btn { padding: var(--sp-1) var(--sp-3); font-size: 12px; }
.target__actions .coding__btn:disabled { opacity: 0.45; cursor: default; }

.coding__workbench {
  display: grid;
  grid-template-columns: 200px 1fr 200px;
  gap: var(--sp-2);
  min-height: 320px;
}
.coding__tree, .coding__run {
  background: var(--slate-950);
  border: 1px solid var(--slate-800);
  border-radius: var(--radius-sm);
  padding: var(--sp-3);
  overflow: auto;
}
.coding__tree ul { list-style: none; margin: var(--sp-2) 0; padding: 0; }
.coding__file button {
  background: none;
  border: none;
  color: var(--slate-200);
  font: inherit;
  cursor: pointer;
  padding: 2px 4px;
  margin-left: calc(var(--depth, 0) * 14px);
  text-align: left;
}
.coding__file--active button { color: var(--mint); background: var(--mint-deep); border-radius: var(--radius-xs); }
.coding__dir { color: var(--slate-400); margin-left: calc(var(--depth, 0) * 14px); }
.coding__file-icon { color: var(--mint-dim); display: inline-block; min-width: 18px; }
.coding__tree-note { color: var(--slate-400); font-size: 11px; margin-top: var(--sp-3); }
.coding__tree-note code { color: var(--mint); }

.coding__editor { display: flex; flex-direction: column; background: var(--slate-950); border: 1px solid var(--slate-800); border-radius: var(--radius-sm); overflow: hidden; }
.coding__editor-bar { display: flex; justify-content: space-between; padding: var(--sp-2) var(--sp-3); border-bottom: 1px solid var(--slate-800); color: var(--slate-400); }
.coding__editor-lang { color: var(--mint); }
.coding__editor-input {
  flex: 1;
  width: 100%;
  min-height: 260px;
  background: transparent;
  color: var(--slate-200);
  border: none;
  outline: none;
  resize: none;
  padding: var(--sp-3);
  font: inherit;
  line-height: 1.6;
  box-sizing: border-box;
}
.coding__run-note { color: var(--slate-400); font-size: 11px; margin: var(--sp-2) 0; }
.coding__run-actions { display: flex; gap: var(--sp-2); }
.coding__full-auth-note { color: var(--amber); font-size: 11px; margin: var(--sp-2) 0 0; line-height: 1.6; }
.coding__btn {
  background: var(--slate-800);
  color: var(--slate-200);
  border: 1px solid var(--slate-700);
  border-radius: var(--radius-sm);
  padding: var(--sp-2) var(--sp-3);
  font: inherit;
  cursor: pointer;
}
.coding__btn--primary { background: var(--mint-dim); border-color: var(--mint-dim); color: var(--term-deep); font-weight: 700; }
.coding__run-meta { margin: var(--sp-3) 0 0; color: var(--slate-400); font-size: 11px; display: flex; flex-direction: column; gap: var(--sp-2); }
.coding__run-meta dd { margin: 2px 0 0; color: var(--slate-200); }

.coding__terminal { background: var(--term-bg); border: 1px solid var(--slate-800); border-radius: var(--radius-sm); overflow: hidden; }
.coding__terminal-bar { display: flex; justify-content: space-between; padding: var(--sp-2) var(--sp-3); background: var(--slate-950); color: var(--slate-400); border-bottom: 1px solid var(--slate-800); }
.coding__terminal-lines { list-style: none; margin: 0; padding: var(--sp-2) var(--sp-3); max-height: 120px; overflow: auto; color: var(--mint); }
.coding__terminal-input-row { display: flex; gap: var(--sp-2); padding: var(--sp-2) var(--sp-3); border-top: 1px solid var(--slate-800); color: var(--mint); }
.coding__terminal-input { flex: 1; background: transparent; border: none; outline: none; color: var(--slate-200); font: inherit; }

@media (prefers-reduced-motion: reduce) {
  .coding__workbench .coding__status-dot.is-busy,
  .coding__workbench .coding__capsule-ring { animation: none; opacity: 1; }
  .coding__capsule { animation: none; }
}
@media (max-width: 768px) {
  .coding__workbench { grid-template-columns: 1fr; }
}
</style>
