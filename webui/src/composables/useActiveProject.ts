import { readonly, ref } from 'vue'

/**
 * 当前打开的项目（跨模块单一状态源）。
 *
 * 底栏此前只看聊天会话与项目草稿，于是 /studio 明明打开着「流水线自测 · 单镜双候选」，
 * 底栏仍写「未打开项目」——两个模块对"当前项目"各说各话。制片台、画布这类
 * 不落在聊天工作区的项目，打开时把名字登记到这里，离开时清掉，底栏统一读它。
 */
export interface ActiveProject {
  label: string
  /** 只有真正落在文件系统工作区里才有值；制片项目没有 git 工作区，留空。 */
  path: string
  source: 'studio' | 'design' | 'media'
}

const activeProject = ref<ActiveProject | null>(null)

export function useActiveProject() {
  return {
    activeProject: readonly(activeProject),
    setActiveProject(next: ActiveProject) {
      activeProject.value = next
    },
    clearActiveProject(source: ActiveProject['source']) {
      if (activeProject.value?.source === source) activeProject.value = null
    },
  }
}
