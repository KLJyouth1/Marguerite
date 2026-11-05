/**
 * 对话式剪辑面板的取数 / 回退编排。
 *
 * 只读后端的 `media.edit.state`（工作区里的项目文件 + 真实产物台账），
 * 没有项目就保持空态；后端不可用就明确 unsupported，不在前端拼一份假计划。
 */
import { computed, ref } from 'vue'
import { useRpcStore } from '@/stores/rpc'
import type {
  MediaEditCapabilities,
  MediaEditProject,
  MediaEditRollbackResponse,
  MediaEditStateResponse,
} from './model'

type MediaEditRpc = ReturnType<typeof useRpcStore>

export type MediaEditState =
  | 'idle'
  | 'loading'
  | 'ready'
  | 'empty'
  | 'unsupported'
  | 'error'

export interface UseMediaEditProjectOptions {
  rpc?: MediaEditRpc
  sessionKey: () => string
  projectPath: () => string
}

export function useMediaEditProject(options: UseMediaEditProjectOptions) {
  const rpc = options.rpc ?? useRpcStore()
  const project = ref<MediaEditProject | null>(null)
  const capabilities = ref<MediaEditCapabilities>({})
  const state = ref<MediaEditState>('idle')
  const errorMessage = ref('')
  const rollingBack = ref(false)
  const rollbackError = ref('')

  const currentVersion = computed(() => {
    const data = project.value
    if (!data || data.versions.length === 0) return null
    return data.versions.find(v => v.version === data.currentVersion)
      ?? data.versions[data.versions.length - 1]
      ?? null
  })

  const hasProject = computed(() => project.value !== null)

  function reset() {
    project.value = null
    capabilities.value = {}
    state.value = 'idle'
    errorMessage.value = ''
    rollbackError.value = ''
  }

  async function load(): Promise<void> {
    if (options.rpc?.supportsMethod && !options.rpc.supportsMethod('media.edit.state')) {
      reset()
      state.value = 'unsupported'
      return
    }
    const session = options.sessionKey().trim()
    const projectPath = options.projectPath().trim()
    if (!session && !projectPath) {
      reset()
      state.value = 'empty'
      return
    }
    state.value = 'loading'
    errorMessage.value = ''
    try {
      const response = await rpc.call<MediaEditStateResponse>('media.edit.state', {
        ...(session ? { sessionKey: session } : {}),
        ...(projectPath ? { projectPath } : {}),
      })
      if (!response || response.ok === false) {
        state.value = 'error'
        errorMessage.value = String(response?.error || '')
        project.value = null
        return
      }
      project.value = response.project ?? null
      capabilities.value = response.capabilities ?? {}
      state.value = response.project ? 'ready' : 'empty'
    } catch (error) {
      state.value = 'error'
      errorMessage.value = error instanceof Error ? error.message : String(error)
      project.value = null
    }
  }

  /**
   * 回退到某一版：后端会**新建一个版本**（版本链保留），不是删除历史。
   * 返回 `null` 表示成功；否则返回可显示的错误。
   */
  async function rollback(version: number): Promise<string | null> {
    const data = project.value
    if (!data || rollingBack.value) return ''
    if (version === data.currentVersion) return ''
    rollingBack.value = true
    rollbackError.value = ''
    try {
      const response = await rpc.call<MediaEditRollbackResponse>('media.edit.rollback', {
        projectId: data.projectId,
        version,
        projectPath: options.projectPath().trim() || data.workspace,
      })
      if (!response || response.ok === false) {
        const error = String(response?.error || '')
        rollbackError.value = error
        return error || '回退失败'
      }
      if (response.project) {
        project.value = response.project
        state.value = 'ready'
      } else {
        await load()
      }
      return null
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error)
      rollbackError.value = message
      return message
    } finally {
      rollingBack.value = false
    }
  }

  return {
    project,
    capabilities,
    state,
    errorMessage,
    rollingBack,
    rollbackError,
    currentVersion,
    hasProject,
    load,
    reset,
    rollback,
  }
}
