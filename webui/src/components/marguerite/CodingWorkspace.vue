<!-- CodingWorkspace.vue — Marguerite Coding mode.
     Vue 3 <script setup>, typed TypeScript, CSS only, no external assets.
     No real builds, no backend calls. Toolchain / build / run status is
     passed in via props; missing toolchains are shown as missing, never
     faked as ready. See README.md in this directory. -->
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
    </header>

    <!-- ── Target cards ─────────────────────────────────────────── -->
    <div class="coding__targets" data-testid="target-cards" aria-label="Build targets">
      <article
        v-for="target in targets"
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
            {{ target.toolchain === 'detected' ? 'Detected' : target.toolchain === 'partial' ? 'Partial' : 'Missing' }}
          </span>
        </header>
        <p class="target__subtitle">{{ target.subtitle }}</p>
        <p class="target__detail">{{ target.toolchainDetail }}</p>
        <ul class="target__checklist">
          <li v-for="item in target.checklist" :key="item.label">
            <span :class="['target__check', { 'target__check--done': item.done }]" aria-hidden="true">
              {{ item.done ? '✓' : '○' }}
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
      </article>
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
        </p>
        <div class="coding__run-actions">
          <button type="button" data-testid="run-btn" class="coding__btn coding__btn--primary" @click="requestRun">
            ▶ Run
          </button>
          <button type="button" data-testid="test-btn" class="coding__btn" @click="requestTest">
            ✓ Test
          </button>
        </div>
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
      </aside>
    </div>

    <!-- ── Terminal ─────────────────────────────────────────────── -->
    <div class="coding__terminal" data-testid="terminal-pane" aria-label="Terminal">
      <div class="coding__terminal-bar">
        <span>Terminal</span>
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
          placeholder="Type a command — noted, not executed in this layer"
          aria-label="Terminal input"
          @keyup.enter="runCommand(terminalInput)"
        />
      </div>
    </div>
  </section>
</template>

<script setup lang="ts">
import { computed, ref } from 'vue'

/* ── Types ─────────────────────────────────────────────────────── */

export type ToolchainState = 'detected' | 'missing' | 'partial'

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

/* ── Sensible defaults (honest: only Web/Desktop is detected) ──── */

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
      terminalSeed: ['$ gradle --version', 'Gradle not detected in this environment — see the Android target card.'],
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
      terminalSeed: ['$ ls project.config.json', 'project.config.json present — WeChat DevTools not detected.'],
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
      terminalSeed: ['$ npm run typecheck', 'Web/Desktop toolchain detected in this workspace.'],
    },
  ]
}

function defaultTargets(): TargetStatus[] {
  return [
    {
      id: 'android',
      label: 'Android',
      subtitle: 'Gradle · emulator AVD · APK build',
      toolchain: 'missing',
      toolchainDetail: 'Gradle not detected in this environment.',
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
      toolchain: 'missing',
      toolchainDetail: 'WeChat DevTools not detected in this environment.',
      checklist: [
        { label: 'project.config.json present', done: true },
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
      toolchain: 'missing',
      toolchainDetail: 'iOS Simulator is not available on Linux.',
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
      toolchain: 'detected',
      toolchainDetail: 'Node + webui toolchain present in this workspace.',
      checklist: [
        { label: 'Node / npm available', done: true },
        { label: 'WebUI source present', done: true },
        { label: 'Tauri desktop shell', done: true },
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
}>()

/** Resolved props: caller-supplied values, or the honest defaults. */
const projects = computed(() => props.projects ?? defaultProjects())
const targets = computed(() => props.targets ?? defaultTargets())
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

function runCommand(command: string): void {
  const cmd = command.trim()
  if (!cmd) return
  terminalLines.value.push(`$ ${cmd}`)
  terminalLines.value.push('Noted — no backend wired in this layer, so this command was not executed.')
  terminalInput.value = ''
}

function requestRun(): void {
  lastRequest.value = 'Run requested — not executed (no backend in this layer)'
  terminalLines.value.push('$ run — requested, not executed (no backend in this layer)')
  emit('run-requested', { kind: 'run', projectId: currentProjectId.value })
}

function requestTest(): void {
  lastRequest.value = 'Test requested — not executed (no backend in this layer)'
  terminalLines.value.push('$ test — requested, not executed (no backend in this layer)')
  emit('run-requested', { kind: 'test', projectId: currentProjectId.value })
}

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
// path, but without emitting: mounting is not a switch.
{
  const initial = projects.value.find((p) => p.id === initialProjectId.value) ?? projects.value[0]
  if (initial) applyProject(initial)
}

defineExpose({
  switchProject,
  openFile,
  runCommand,
  requestRun,
  requestTest,
  currentProjectId,
  currentDirectory,
  fileTree,
  openFilePath,
  openFileContent,
  activeToolContext,
  terminalLines,
  lastRequest,
})
</script>

<style scoped>
/* Coding visual language: cool slate + mint, monospaced, high-density.
   Deliberately unlike Video (dark/amber) and Office (light paper/serif). */
.coding {
  --slate-950: #0b1220;
  --slate-900: #0f172a;
  --slate-800: #1e293b;
  --slate-700: #334155;
  --slate-400: #94a3b8;
  --slate-200: #e2e8f0;
  --mint: #34d399;
  --mint-dim: #10b981;
  --amber-warn: #fbbf24;
  --red-missing: #f87171;
  background: var(--slate-900);
  color: var(--slate-200);
  font-family: ui-monospace, 'SF Mono', Menlo, Consolas, monospace;
  font-size: 12px;
  line-height: 1.45;
  padding: 12px;
  display: flex;
  flex-direction: column;
  gap: 10px;
  min-height: 100%;
  box-sizing: border-box;
}
.coding h2, .coding h3 { margin: 0; font-size: 13px; letter-spacing: 0.04em; }
.coding p { margin: 0; }
.coding code { font-family: inherit; }

.coding__header {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 12px;
  background: var(--slate-950);
  border: 1px solid var(--slate-800);
  border-radius: 8px;
  padding: 8px 12px;
}
.coding__title { display: flex; align-items: center; gap: 8px; }
.coding__title-mark { color: var(--mint); font-weight: 700; font-size: 16px; }
.coding__subtitle { color: var(--slate-400); font-size: 11px; }
.coding__switcher { display: flex; align-items: center; gap: 6px; margin-left: auto; }
.coding__switcher-label { color: var(--slate-400); text-transform: uppercase; font-size: 10px; letter-spacing: 0.08em; }
.coding__project-btn {
  background: var(--slate-800);
  color: var(--slate-200);
  border: 1px solid var(--slate-700);
  border-radius: 6px;
  padding: 5px 10px;
  font: inherit;
  cursor: pointer;
}
.coding__project-btn--active { border-color: var(--mint); color: var(--mint); background: #0f2a22; }
.coding__directory { color: var(--slate-400); }
.coding__directory code { color: var(--mint); }

.coding__targets {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(210px, 1fr));
  gap: 8px;
}
.target {
  background: var(--slate-950);
  border: 1px solid var(--slate-800);
  border-left: 3px solid var(--slate-700);
  border-radius: 8px;
  padding: 10px;
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.target--detected { border-left-color: var(--mint); }
.target--partial { border-left-color: var(--amber-warn); }
.target--missing { border-left-color: var(--red-missing); }
.target__header { display: flex; justify-content: space-between; align-items: baseline; gap: 8px; }
.target__badge {
  font-size: 10px;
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
.target__subtitle { color: var(--slate-400); font-size: 11px; }
.target__detail { color: var(--slate-200); }
.target__checklist { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 2px; }
.target__check { color: var(--slate-400); display: inline-block; width: 16px; }
.target__check--done { color: var(--mint); }
.target__meta { margin: 0; display: flex; gap: 16px; color: var(--slate-400); font-size: 11px; }
.target__meta dt { display: inline; }
.target__meta dd { display: inline; margin: 0 0 0 4px; color: var(--slate-200); }

.coding__workbench {
  display: grid;
  grid-template-columns: 200px 1fr 200px;
  gap: 8px;
  min-height: 320px;
}
.coding__tree, .coding__run {
  background: var(--slate-950);
  border: 1px solid var(--slate-800);
  border-radius: 8px;
  padding: 10px;
  overflow: auto;
}
.coding__tree ul { list-style: none; margin: 8px 0; padding: 0; }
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
.coding__file--active button { color: var(--mint); background: #0f2a22; border-radius: 4px; }
.coding__dir { color: var(--slate-400); margin-left: calc(var(--depth, 0) * 14px); }
.coding__file-icon { color: var(--mint-dim); display: inline-block; min-width: 18px; }
.coding__tree-note { color: var(--slate-400); font-size: 11px; margin-top: 10px; }
.coding__tree-note code { color: var(--mint); }

.coding__editor { display: flex; flex-direction: column; background: var(--slate-950); border: 1px solid var(--slate-800); border-radius: 8px; overflow: hidden; }
.coding__editor-bar { display: flex; justify-content: space-between; padding: 6px 10px; border-bottom: 1px solid var(--slate-800); color: var(--slate-400); }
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
  padding: 10px;
  font: inherit;
  line-height: 1.6;
  box-sizing: border-box;
}
.coding__run-note { color: var(--slate-400); font-size: 11px; margin: 8px 0; }
.coding__run-actions { display: flex; gap: 6px; }
.coding__btn {
  background: var(--slate-800);
  color: var(--slate-200);
  border: 1px solid var(--slate-700);
  border-radius: 6px;
  padding: 6px 12px;
  font: inherit;
  cursor: pointer;
}
.coding__btn--primary { background: var(--mint-dim); border-color: var(--mint-dim); color: #04150e; font-weight: 700; }
.coding__run-meta { margin: 12px 0 0; color: var(--slate-400); font-size: 11px; display: flex; flex-direction: column; gap: 6px; }
.coding__run-meta dd { margin: 2px 0 0; color: var(--slate-200); }

.coding__terminal { background: #05080f; border: 1px solid var(--slate-800); border-radius: 8px; overflow: hidden; }
.coding__terminal-bar { display: flex; justify-content: space-between; padding: 6px 10px; background: var(--slate-950); color: var(--slate-400); border-bottom: 1px solid var(--slate-800); }
.coding__terminal-lines { list-style: none; margin: 0; padding: 8px 10px; max-height: 120px; overflow: auto; color: var(--mint); }
.coding__terminal-input-row { display: flex; gap: 6px; padding: 6px 10px; border-top: 1px solid var(--slate-800); color: var(--mint); }
.coding__terminal-input { flex: 1; background: transparent; border: none; outline: none; color: var(--slate-200); font: inherit; }

@media (max-width: 760px) {
  .coding__workbench { grid-template-columns: 1fr; }
}
</style>
