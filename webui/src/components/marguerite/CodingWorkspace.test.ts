// @vitest-environment happy-dom
/**
 * CodingWorkspace.test.ts — vitest + @vue/test-utils.
 * Run from the webui: `npm run test:unit -- CodingWorkspace`
 * Covers: atomic project switch, missing-toolchain display, run/test honesty.
 */
import { describe, expect, it } from 'vitest'
import { nextTick } from 'vue'
import { mount } from '@vue/test-utils'
import i18n from '@/i18n'
import CodingWorkspace, { type CodingProject, type TargetStatus } from './CodingWorkspace.vue'

const projects: CodingProject[] = [
  {
    id: 'android',
    name: 'Android App',
    directory: '/home/noah/projects/android-app',
    toolContext: 'android',
    openFile: 'MainActivity.kt',
    openFileContent: '// android entry',
    files: [{ name: 'MainActivity.kt', path: 'MainActivity.kt', kind: 'file' }],
    terminalSeed: ['$ cd android'],
  },
  {
    id: 'wechat',
    name: 'Mini Program',
    directory: '/home/noah/projects/mini',
    toolContext: 'wechat',
    openFile: 'pages/index/index.ts',
    openFileContent: '// mini-program entry',
    files: [{ name: 'index.ts', path: 'pages/index/index.ts', kind: 'file' }],
    terminalSeed: ['$ cd mini'],
  },
]

const targets: TargetStatus[] = [
  {
    id: 'android', label: 'Android', subtitle: 'Gradle · AVD · APK',
    toolchain: 'missing', toolchainDetail: 'Gradle not detected.',
    checklist: [{ label: 'Gradle installed', done: false }],
    lastBuild: null, lastRun: null,
  },
  {
    id: 'web', label: 'Web / Desktop', subtitle: 'Tauri webui',
    toolchain: 'detected', toolchainDetail: 'Node toolchain present.',
    checklist: [{ label: 'Node available', done: true }],
    lastBuild: null, lastRun: null,
  },
]

describe('CodingWorkspace', () => {
  it('switches directory, file tree, editor file and tool context together', async () => {
    const wrapper = mount(CodingWorkspace, {
      props: { projects, targets, initialProjectId: 'android' },
      global: { plugins: [i18n] },
    })
    const vm = wrapper.vm as unknown as {
      switchProject: (id: string) => boolean
      currentDirectory: string
      openFilePath: string
      openFileContent: string
      activeToolContext: string
      fileTree: CodingProject['files']
    }

    // Initial state is the android project, all four parts in agreement.
    expect(vm.currentDirectory).toBe('/home/noah/projects/android-app')
    expect(vm.openFilePath).toBe('MainActivity.kt')
    expect(vm.activeToolContext).toBe('android')

    // One atomic switch.
    expect(vm.switchProject('wechat')).toBe(true)
    await nextTick()

    // All four moved together — none still points at the old project.
    expect(vm.currentDirectory).toBe('/home/noah/projects/mini')
    expect(vm.fileTree).toEqual([{ name: 'index.ts', path: 'pages/index/index.ts', kind: 'file' }])
    expect(vm.openFilePath).toBe('pages/index/index.ts')
    expect(vm.openFileContent).toBe('// mini-program entry')
    expect(vm.activeToolContext).toBe('wechat')

    // The UI agrees too.
    expect(wrapper.find('[data-testid="current-directory"]').text()).toContain('/home/noah/projects/mini')
    expect(wrapper.find('[data-testid="tool-context"]').text()).toBe('wechat')
    expect(wrapper.emitted('project-switch')?.[0][0]).toEqual({
      id: 'wechat',
      directory: '/home/noah/projects/mini',
      openFile: 'pages/index/index.ts',
      toolContext: 'wechat',
    })
  })

  it('an unknown project id changes nothing', () => {
    const wrapper = mount(CodingWorkspace, {
      props: { projects, targets, initialProjectId: 'android' },
      global: { plugins: [i18n] },
    })
    const vm = wrapper.vm as unknown as { switchProject: (id: string) => boolean; currentDirectory: string }
    expect(vm.switchProject('does-not-exist')).toBe(false)
    expect(vm.currentDirectory).toBe('/home/noah/projects/android-app')
    expect(wrapper.emitted('project-switch')).toBeUndefined()
  })

  it('shows a missing toolchain as missing, never as ready', () => {
    const wrapper = mount(CodingWorkspace, {
      props: { projects, targets },
      global: { plugins: [i18n] },
    })
    const android = wrapper.find('[data-testid="target-card-android"]')
    expect(android.text()).toContain('Missing')
    expect(android.text()).toContain('Gradle not detected.')
    expect(android.text()).toContain('— never') // last build / last run
    expect(android.text()).not.toMatch(/Ready|Detected/)
    // The detected card is allowed to say Detected — and only that one.
    expect(wrapper.find('[data-testid="target-status-web"]').text()).toBe('Detected')
  })

  it('run/test buttons are disabled while the backend is not wired up: clicking does nothing', async () => {
    const wrapper = mount(CodingWorkspace, {
      props: { projects, targets },
      global: { plugins: [i18n] },
    })
    const run = wrapper.find('[data-testid="run-btn"]')
    const test = wrapper.find('[data-testid="test-btn"]')
    expect(run.attributes('disabled')).toBeDefined()
    expect(test.attributes('disabled')).toBeDefined()
    // The reason is stated in the title, through the locale files.
    expect(run.attributes('title')).toBeTruthy()
    expect(test.attributes('title')).toBeTruthy()
    expect(wrapper.find('[data-testid="build-status"]').text()).toMatch(/unavailable|not connected|不会运行|未接线/)
    await run.trigger('click')
    await test.trigger('click')
    await nextTick()
    expect(wrapper.find('[data-testid="approval-card"]').exists()).toBe(false)
    expect(wrapper.emitted('run-requested')).toBeUndefined()
    expect(wrapper.find('[data-testid="terminal-pane"]').text()).not.toContain('not executed')
  })

  it('a run/test request raised through the host is logged, not executed or faked as success', async () => {
    const wrapper = mount(CodingWorkspace, {
      props: { projects, targets },
      global: { plugins: [i18n] },
    })
    // The on-screen buttons are disabled (see the case above); the host may still call the
    // exposed requestRun / requestTest, which open the approval card first.
    const vm = wrapper.vm as unknown as { requestRun: () => void; requestTest: () => void }
    vm.requestRun()
    await nextTick()
    expect(wrapper.find('[data-testid="approval-card"]').exists()).toBe(true)
    expect(wrapper.emitted('run-requested')).toBeUndefined()
    await wrapper.find('[data-testid="approval-allow"]').trigger('click')
    await nextTick()
    expect(wrapper.find('[data-testid="last-request"]').text()).toContain('not executed')
    expect(wrapper.find('[data-testid="terminal-pane"]').text()).toContain('not executed')
    expect(wrapper.emitted('run-requested')?.[0][0]).toEqual({ kind: 'run', projectId: 'android' })

    vm.requestTest()
    await nextTick()
    await wrapper.find('[data-testid="approval-allow"]').trigger('click')
    await nextTick()
    expect(wrapper.emitted('run-requested')?.[1][0]).toEqual({ kind: 'test', projectId: 'android' })
  })

  it('renders the file tree and editor for the active project', () => {
    const wrapper = mount(CodingWorkspace, {
      props: { projects, targets },
      global: { plugins: [i18n] },
    })
    expect(wrapper.find('[data-testid="file-tree"]').text()).toContain('MainActivity.kt')
    expect((wrapper.find('[data-testid="editor"]').element as HTMLTextAreaElement).value).toContain('// android entry')
  })

  it('renders parsed cases from pasted real output through TestResultsTable', async () => {
    const wrapper = mount(CodingWorkspace, {
      props: { projects, targets },
      global: { plugins: [i18n] },
    })

    await wrapper.find('[data-testid="test-output-input"]').setValue('✓ parses a real pasted case (1ms)')
    await wrapper.find('[data-testid="test-parse-pasted"]').trigger('click')

    const table = wrapper.find('[data-testid="test-results-table"]')
    expect(table.exists()).toBe(true)
    expect(table.text()).toContain('parses a real pasted case')
    expect(table.find('.test-results__row--passed').exists()).toBe(true)
  })

  it('labels built-in projects as samples but does not label host projects that way', () => {
    const sampleWrapper = mount(CodingWorkspace, {
      props: { targets },
      global: { plugins: [i18n] },
    })
    expect(sampleWrapper.find('[data-testid="sample-projects-notice"]').exists()).toBe(true)

    const hostWrapper = mount(CodingWorkspace, {
      props: { projects, targets },
      global: { plugins: [i18n] },
    })
    expect(hostWrapper.find('[data-testid="sample-projects-notice"]').exists()).toBe(false)
  })
})
