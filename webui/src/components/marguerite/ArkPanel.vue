<!-- ArkPanel.vue — 协作方舟面板（桌面端 Coding 模式分区）。
     Vue 3 <script setup>，CSS only，无外部资源。
     文案全部走 vue-i18n 的 arkPanel.* 键（六语种齐全，见 webui/src/locales/），
     模板里不留硬编码中文——i18n 硬编码中文棘轮（scripts/check-i18n.mjs）对新文件
     是 0 容忍；PackPanel / McpCatalog 是既成模式。
     数据来源只有两条真实链路，二者都不调后端接口：
       1. 宿主通过 `projects` prop 传入已解析的快照（未来接线：宿主读本地 ark/ 文件）；
       2. 用户自选本地 Markdown 文件（<input type="file"> + FileReader），
          在本机解析成快照（见 ./ark/arkMarkdown.ts）。
     没有传快照、也没有选文件时，面板显示空状态 + 使用说明，不编造项目、
     不显示演示数据。写回日志与状态流转未接线：面板是只读视图，改日志请在
     编辑器里改 worklog.md（面板会如实说明这一点）。
     烂尾预警规则见 docs/design/ark-skills/staleness-rules.md（7/14/30 天）。
     Mallow 态只从真实信号推导，无信号时显示“未接信号”。 -->
<template>
  <section class="ark" data-testid="ark-panel" :aria-label="t('arkPanel.title')">
    <header class="ark__header">
      <div>
        <h2>{{ t('arkPanel.title') }}</h2>
        <p class="ark__subtitle">{{ t('arkPanel.subtitle') }}</p>
      </div>
      <div class="ark__load">
        <label class="ark__load-label" for="ark-file-input">{{ t('arkPanel.loadLabel') }}</label>
        <input
          id="ark-file-input"
          data-testid="ark-file-input"
          class="ark__file-input"
          type="file"
          accept=".md,.markdown,text/markdown"
          multiple
          @change="onFilesPicked"
        />
        <span v-if="loadError" data-testid="ark-load-error" class="ark__load-error" role="alert">{{ loadError }}</span>
        <span v-else-if="ignoredFiles.length" data-testid="ark-ignored" class="ark__load-note">
          {{ t('arkPanel.ignored', { count: ignoredFiles.length, files: ignoredFiles.join('、') }) }}
        </span>
      </div>
    </header>

    <p v-if="sourceNote" data-testid="ark-source" class="ark__source">{{ sourceNote }}</p>

    <!-- 空状态：没有真实数据时只说明去哪找文件，不编造项目。 -->
    <div v-if="!projects.length" data-testid="ark-empty" class="ark__empty">
      <p>{{ t('arkPanel.emptyTitle') }}</p>
      <p>{{ t('arkPanel.emptyBody1') }}</p>
      <p>{{ t('arkPanel.emptyBody2') }}</p>
    </div>

    <template v-else>
      <nav class="ark__views" data-testid="ark-views" :aria-label="t('arkPanel.viewsLabel')">
        <button
          v-for="view in views"
          :key="view.id"
          type="button"
          :data-testid="`ark-view-${view.id}`"
          :class="['ark__view-btn', { 'ark__view-btn--active': activeView === view.id }]"
          :aria-pressed="activeView === view.id"
          @click="activeView = view.id"
        >
          {{ t(`arkPanel.views.${view.id}`) }}
        </button>
      </nav>

      <!-- ── 总览 ── -->
      <div v-if="activeView === 'overview'" data-testid="ark-overview" class="ark__overview">
        <div class="ark__cards">
          <article
            v-for="project in projects"
            :key="project.slug"
            :data-testid="`ark-card-${project.slug}`"
            :class="['ark__card', `ark__card--${project.tier}`]"
          >
            <header class="ark__card-head">
              <h3>{{ project.name }}</h3>
              <span :class="['ark__badge', `ark__badge--${project.tier}`]" :data-testid="`ark-tier-${project.slug}`">
                {{ t(`arkPanel.tier.${project.tier}`) }}
              </span>
            </header>
            <p class="ark__card-meta">
              {{ t('arkPanel.stage') }}：{{ project.stage }} ·
              {{ t('arkPanel.status') }}：{{ project.status }} ·
              {{ t('arkPanel.progress') }}：{{ progressText(project) }}
            </p>
            <p class="ark__card-meta">
              {{ t('arkPanel.lastActive') }}：{{ project.lastActive || t('arkPanel.unknown') }}
              <span v-if="project.idleDays !== null">（{{ t('arkPanel.idleDays', { days: project.idleDays }) }}）</span>
            </p>
            <p class="ark__card-meta">
              {{ t('arkPanel.mallow') }}：{{ project.mallowSignal ? t(`arkPanel.mallowState.${project.mallow}`) : t('arkPanel.noSignal') }}
            </p>
            <button type="button" class="ark__btn" :data-testid="`ark-open-${project.slug}`" @click="openProject(project.slug)">
              {{ t('arkPanel.openProject') }}
            </button>
          </article>
        </div>

        <section class="ark__half-done" data-testid="ark-half-done" :aria-label="t('arkPanel.halfDone')">
          <h3>{{ t('arkPanel.halfDone') }}</h3>
          <p v-if="!stalled.length">{{ t('arkPanel.noStalled') }}</p>
          <ul v-else>
            <li v-for="project in stalled" :key="project.slug">
              {{ project.name }} · {{ t(`arkPanel.tier.${project.tier}`) }} · {{ t('arkPanel.idleDays', { days: project.idleDays }) }} ·
              {{ t('arkPanel.nextStep') }}：{{ project.nextStep || t('arkPanel.notRecorded') }}
            </li>
          </ul>
        </section>

        <section class="ark__today" data-testid="ark-today" :aria-label="t('arkPanel.today')">
          <h3>{{ t('arkPanel.today') }}</h3>
          <p v-if="!todayList.length">{{ t('arkPanel.noToday') }}</p>
          <ol v-else>
            <li v-for="item in todayList" :key="item">{{ item }}</li>
          </ol>
        </section>

        <section class="ark__weekly" data-testid="ark-weekly" :aria-label="t('arkPanel.weekly')">
          <h3>{{ t('arkPanel.weekly') }}</h3>
          <p>{{ weekly.moved.length ? t('arkPanel.weeklyMoved', { items: weekly.moved.join('、') }) : t('arkPanel.weeklyMovedNone') }}</p>
          <p>{{ weekly.stalledThisWeek.length ? t('arkPanel.weeklyStalled', { items: weekly.stalledThisWeek.join('、') }) : t('arkPanel.weeklyStalledNone') }}</p>
          <p>{{ weekly.rescueOne ? t('arkPanel.weeklyRescue', { name: weekly.rescueOne }) : t('arkPanel.weeklyRescueNone') }}</p>
        </section>
      </div>

      <!-- ── 单项目 ── -->
      <div v-if="activeView === 'project' && activeProject" data-testid="ark-project" class="ark__project">
        <label class="ark__project-picker-label" for="ark-project-select">{{ t('arkPanel.projectLabel') }}</label>
        <select id="ark-project-select" data-testid="ark-project-select" v-model="activeSlug" class="ark__project-select">
          <option v-for="project in projects" :key="project.slug" :value="project.slug">{{ project.name }}</option>
        </select>

        <ol class="ark__pipeline" data-testid="ark-pipeline" :aria-label="t('arkPanel.pipelineLabel')">
          <li
            v-for="(stage, index) in stages"
            :key="stage.key"
            :class="['ark__stage', { 'ark__stage--done': stageIndex(activeProject.stage) > index, 'ark__stage--current': activeProject.stage === stage.value }]"
          >
            {{ stageIndex(activeProject.stage) > index ? '✓ ' : '' }}{{ t(`arkPanel.stageName.${stage.key}`) }}
          </li>
        </ol>

        <div class="ark__board" data-testid="ark-board" :aria-label="t('arkPanel.boardLabel')">
          <section v-for="column in columns" :key="column.key" class="ark__column">
            <h4>{{ t(`arkPanel.column.${column.key}`) }}</h4>
            <ul>
              <li v-for="task in tasksByStatus(column.value)" :key="task.id" :data-testid="`ark-task-${task.id}`">
                {{ task.id }} {{ task.title }} · {{ task.priority }} · {{ t('arkPanel.estimate', { estimate: task.estimate || t('arkPanel.notFilled') }) }}
              </li>
            </ul>
            <p v-if="!tasksByStatus(column.value).length" class="ark__column-empty">{{ t('arkPanel.columnEmpty') }}</p>
          </section>
        </div>

        <section class="ark__risks" data-testid="ark-risks" :aria-label="t('arkPanel.risks')">
          <h3>{{ t('arkPanel.risks') }}</h3>
          <p v-if="!activeProject.blocked.length && activeProject.tier === 'ok'">{{ t('arkPanel.noRisks') }}</p>
          <ul v-else>
            <li v-for="task in activeProject.blocked" :key="task.id">{{ t('arkPanel.blockedItem', { task: `${task.id} ${task.title}` }) }}</li>
            <li v-if="activeProject.tier !== 'ok'">{{ t('arkPanel.idleTier', { days: activeProject.idleDays, tier: t(`arkPanel.tier.${activeProject.tier}`) }) }}</li>
          </ul>
        </section>

        <section class="ark__resume" data-testid="ark-resume" :aria-label="t('arkPanel.resume')">
          <h3>{{ t('arkPanel.resume') }}</h3>
          <dl>
            <div><dt>{{ t('arkPanel.resumeWhere') }}</dt><dd>{{ resume.where || t('arkPanel.notRecorded') }}</dd></div>
            <div><dt>{{ t('arkPanel.resumeNext') }}</dt><dd>{{ resume.next || t('arkPanel.notRecorded') }}</dd></div>
            <div><dt>{{ t('arkPanel.resumeBlockers') }}</dt><dd>{{ resume.blockers || t('arkPanel.noBlockedRecord') }}</dd></div>
            <div><dt>{{ t('arkPanel.resumeFiles') }}</dt><dd>{{ resume.keyFiles || t('arkPanel.notRecorded') }}</dd></div>
            <div><dt>{{ t('arkPanel.resumeDecisions') }}</dt><dd>{{ resume.keyDecisions || t('arkPanel.notRecorded') }}</dd></div>
          </dl>
        </section>
      </div>

      <!-- ── 日志 ── -->
      <div v-if="activeView === 'log' && activeProject" data-testid="ark-log" class="ark__log">
        <label class="ark__project-picker-label" for="ark-log-select">{{ t('arkPanel.projectLabel') }}</label>
        <select id="ark-log-select" data-testid="ark-log-select" v-model="activeSlug" class="ark__project-select">
          <option v-for="project in projects" :key="project.slug" :value="project.slug">{{ project.name }}</option>
        </select>
        <p class="ark__log-note">
          {{ t('arkPanel.logNote', { slug: activeProject.slug }) }}
        </p>
        <p v-if="!activeProject.worklog.length">{{ t('arkPanel.noLog') }}</p>
        <article v-for="entry in activeProject.worklog" :key="entry.date" class="ark__entry">
          <h4>{{ entry.date }}</h4>
          <p v-if="entry.taskId">{{ entry.taskId }} {{ entry.taskTitle }}</p>
          <p class="ark__entry-body">{{ entry.body }}</p>
          <p v-if="entry.nextStep">{{ t('arkPanel.nextStep') }}：{{ entry.nextStep }}</p>
        </article>
      </div>
    </template>
  </section>
</template>

<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  buildProjectSnapshot,
  buildResumeSummary,
  buildWeeklyReport,
  groupArkFiles,
  todayItems,
  type ArkProjectSnapshot,
  type ArkTaskStatus,
  type ResumeSummary,
} from './ark/arkMarkdown'

const { t } = useI18n()

const props = defineProps<{
  /** 宿主传入的已解析快照（未来接线）。不传时面板只靠用户自选文件。 */
  projects?: ArkProjectSnapshot[]
}>()

type ArkView = 'overview' | 'project' | 'log'

const views: Array<{ id: ArkView }> = [
  { id: 'overview' },
  { id: 'project' },
  { id: 'log' },
]

/** 阶段：key 走 i18n，value 是日志文件里的原始阶段名（数据，不翻译）。 */
const stages: Array<{ key: 'direction' | 'requirements' | 'develop' | 'test' | 'accept'; value: string }> = [
  { key: 'direction', value: '方向' },
  { key: 'requirements', value: '需求' },
  { key: 'develop', value: '开发' },
  { key: 'test', value: '测试' },
  { key: 'accept', value: '验收' },
]
const columns: Array<{ key: 'todo' | 'inProgress' | 'toVerify' | 'done'; value: ArkTaskStatus }> = [
  { key: 'todo', value: '待办' },
  { key: 'inProgress', value: '进行中' },
  { key: 'toVerify', value: '待验证' },
  { key: 'done', value: '已完成' },
]

const picked = ref<ArkProjectSnapshot[]>([])
const ignoredFiles = ref<string[]>([])
const loadError = ref('')
const activeView = ref<ArkView>('overview')
const activeSlug = ref('')

/** 宿主快照优先；没有时用自选文件解析出的快照。 */
const projects = computed<ArkProjectSnapshot[]>(() => (
  props.projects?.length ? props.projects : picked.value
))

const sourceNote = computed(() => {
  if (props.projects?.length) return t('arkPanel.sourceHost')
  if (picked.value.length) return t('arkPanel.sourcePicked', { count: picked.value.length })
  return ''
})

const activeProject = computed<ArkProjectSnapshot | undefined>(() => (
  projects.value.find(project => project.slug === activeSlug.value) ?? projects.value[0]
))

const stalled = computed(() => projects.value.filter(project => project.tier !== 'ok'))
const todayList = computed(() => todayItems(projects.value))
const weekly = computed(() => buildWeeklyReport(projects.value))
const resume = computed<ResumeSummary>(() => (
  activeProject.value
    ? buildResumeSummary(activeProject.value)
    : { where: '', next: '', blockers: '', keyFiles: '', keyDecisions: '' }
))

function progressText(project: ArkProjectSnapshot): string {
  if (project.progress === null) return t('arkPanel.noTasks')
  return `${project.doneTasks}/${project.totalTasks}`
}

function stageIndex(stage: string): number {
  return stages.findIndex(item => item.value === stage)
}

function tasksByStatus(status: ArkTaskStatus): ArkProjectSnapshot['tasks'] {
  return activeProject.value?.tasks.filter(task => task.status === status) ?? []
}

function openProject(slug: string): void {
  activeSlug.value = slug
  activeView.value = 'project'
}

/** FileReader 读文本（不用 Blob.text()：jsdom 等环境未实现它，FileReader 各处都有）。 */
function readFileText(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader()
    reader.onload = () => resolve(String(reader.result ?? ''))
    reader.onerror = () => reject(reader.error ?? new Error('FileReader failed to read the file'))
    reader.readAsText(file)
  })
}

async function onFilesPicked(event: Event): Promise<void> {
  loadError.value = ''
  const input = event.target as HTMLInputElement
  const files = Array.from(input.files ?? [])
  if (!files.length) return
  try {
    const texts = await Promise.all(files.map(async file => ({
      path: file.name,
      content: await readFileText(file),
    })))
    // 文件名即项目文件夹：多项目混选时按 worklog 的项目名分组兜底。
    // 带相对路径的选择（webkitdirectory）按路径分组；普通多选按文件名分组。
    const withPaths = files.map((file, index) => ({
      path: (file as File & { webkitRelativePath?: string }).webkitRelativePath || texts[index].path,
      content: texts[index].content,
    }))
    const { projects: grouped, ignored } = groupArkFiles(withPaths)
    ignoredFiles.value = ignored
    let snapshots = Object.entries(grouped).map(([slug, projectFiles]) => (
      buildProjectSnapshot(slug, projectFiles)
    ))
    if (!snapshots.length) {
      // 兜底：普通多选没有相对路径时，把整批文件当作一个项目（slug 取 worklog
      // 的项目名，取不到时为 'local'）；认不出的文件仍计入 ignored，不静默丢弃。
      const known = ['01-direction.md', '02-requirements.md', '03-tasks.md', '04-test-report.md', '05-acceptance.md', 'worklog.md']
      const projectFiles: Record<string, string> = {}
      for (const item of withPaths) {
        if (known.includes(item.path)) projectFiles[item.path] = item.content
      }
      if (Object.keys(projectFiles).length) {
        const probe = buildProjectSnapshot('local', projectFiles)
        snapshots = [buildProjectSnapshot(probe.name === 'local' ? 'local' : probe.name, projectFiles)]
        ignoredFiles.value = withPaths.filter(item => !known.includes(item.path)).map(item => item.path)
      }
    }
    if (!snapshots.length) {
      loadError.value = t('arkPanel.loadErrorNoArk')
      return
    }
    picked.value = snapshots
    activeSlug.value = snapshots[0].slug
    activeView.value = 'overview'
  } catch (error) {
    loadError.value = t('arkPanel.loadErrorRead', { error: error instanceof Error ? error.message : String(error) })
  } finally {
    // 允许重复选同一批文件。
    input.value = ''
  }
}
</script>

<style scoped>
.ark { display: flex; flex-direction: column; gap: var(--sp-3); padding: var(--sp-4); border-top: 1px solid var(--ark-border, var(--hairline)); }
.ark__header { display: flex; flex-wrap: wrap; gap: var(--sp-3); justify-content: space-between; align-items: flex-start; }
.ark__header h2 { margin: 0; }
.ark__subtitle { margin: var(--sp-1) 0 0; color: var(--ink-muted); }
.ark__load { display: flex; flex-direction: column; gap: var(--sp-2); }
.ark__load-label { font-weight: 600; }
.ark__load-error { color: var(--danger-ink); }
.ark__load-note { color: var(--ink-muted); }
.ark__source { color: var(--ink-muted); margin: 0; }
.ark__empty { border: 1px dashed var(--hairline-strong); padding: var(--sp-3); }
.ark__views { display: flex; gap: var(--sp-2); }
.ark__view-btn { padding: var(--sp-2) var(--sp-3); cursor: pointer; }
.ark__view-btn--active { font-weight: 700; text-decoration: underline; }
.ark__cards { display: grid; grid-template-columns: repeat(auto-fill, minmax(260px, 1fr)); gap: var(--sp-3); }
.ark__card { border: 1px solid var(--hairline-strong); padding: var(--sp-3); }
.ark__card--remind { border-color: var(--warn-line); }
.ark__card--warn, .ark__card--risk { border-color: var(--danger-ink); }
.ark__card-head { display: flex; justify-content: space-between; align-items: center; gap: var(--sp-2); }
.ark__card-head h3 { margin: 0; }
.ark__badge { padding: 2px 8px; border: 1px solid currentColor; white-space: nowrap; }
.ark__badge--remind { color: var(--mcp-guide); }
.ark__badge--warn, .ark__badge--risk { color: var(--danger-ink); }
.ark__card-meta { margin: var(--sp-2) 0; }
.ark__btn { cursor: pointer; }
.ark__half-done, .ark__today, .ark__weekly, .ark__risks, .ark__resume { border: 1px solid var(--hairline-strong); padding: var(--sp-3); margin-top: var(--sp-3); }
.ark__pipeline { display: flex; gap: var(--sp-2); list-style: none; padding: 0; margin: var(--sp-3) 0; flex-wrap: wrap; }
.ark__stage { padding: var(--sp-1) var(--sp-3); border: 1px solid var(--hairline-strong); }
.ark__stage--done { text-decoration: line-through; color: var(--ink-muted); }
.ark__stage--current { font-weight: 700; border-color: var(--ink-strong); }
.ark__board { display: grid; grid-template-columns: repeat(auto-fit, minmax(180px, 1fr)); gap: var(--sp-3); }
.ark__column { border: 1px solid var(--hairline-strong); padding: var(--sp-2); }
.ark__column h4 { margin: 0 0 var(--sp-2); }
.ark__column-empty { color: var(--ink-faint); }
.ark__log-note { color: var(--ink-muted); }
.ark__entry { border-top: 1px solid var(--hairline); padding: var(--sp-2) 0; }
.ark__entry-body { white-space: pre-wrap; }
.ark__project-select { margin: 0 0 var(--sp-2); }
</style>
