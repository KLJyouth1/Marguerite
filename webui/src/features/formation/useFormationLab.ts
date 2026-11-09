/** 编队页状态：真实 RPC 编译 / 运行、审批轮询与错误态（无任何本地演示数据分支）。 */

import { computed, onBeforeUnmount, reactive, ref, watch } from 'vue'
import { useRpcStore } from '@/stores/rpc'
import {
  errorMessage,
  listFormationApprovals,
  requestCompile,
  requestRun,
  resolveFormationApproval,
} from './api'
import { DEFAULT_PRESET_ID, cloneConfig, presetById, presetIdForConfig } from './presets'
import type {
  CompiledFormation,
  FormationApproval,
  FormationConfig,
  FormationRun,
} from './types'

export type LabPhase = 'disconnected' | 'compiling' | 'ready' | 'running' | 'done' | 'error'

export function useFormationLab() {
  const rpc = useRpcStore()
  const initial = presetById(DEFAULT_PRESET_ID)
  const config = reactive<FormationConfig>(cloneConfig(initial.config))
  const goal = ref('')
  const nodeApproval = ref(true)

  const compiled = ref<CompiledFormation | null>(null)
  const run = ref<FormationRun | null>(null)
  const phase = ref<LabPhase>('disconnected')
  const error = ref<string | null>(null)
  const pendingApprovals = ref<FormationApproval[]>([])
  const resolvingApprovalId = ref<string | null>(null)

  const activePresetId = computed(() => presetIdForConfig(config))
  const canRun = computed(
    () => rpc.isConnected && goal.value.trim().length > 0 && compiled.value !== null && phase.value !== 'running' && phase.value !== 'compiling',
  )

  let compileSeq = 0
  let runSeq = 0
  let compileTimer: ReturnType<typeof setTimeout> | null = null
  let approvalTimer: ReturnType<typeof setInterval> | null = null

  function clearCompileTimer() {
    if (compileTimer !== null) {
      clearTimeout(compileTimer)
      compileTimer = null
    }
  }

  function stopApprovalPoll() {
    if (approvalTimer !== null) {
      clearInterval(approvalTimer)
      approvalTimer = null
    }
  }

  async function compileNow() {
    if (!rpc.isConnected) {
      phase.value = 'disconnected'
      compiled.value = null
      return
    }
    const seq = ++compileSeq
    phase.value = 'compiling'
    error.value = null
    try {
      const result = await requestCompile({ ...config }, goal.value.trim())
      if (seq !== compileSeq) return
      compiled.value = result
      phase.value = run.value ? 'done' : 'ready'
    } catch (err) {
      if (seq !== compileSeq) return
      compiled.value = null
      phase.value = 'error'
      error.value = errorMessage(err)
    }
  }

  function scheduleCompile() {
    clearCompileTimer()
    compileTimer = setTimeout(() => {
      void compileNow()
    }, 250)
  }

  async function refreshApprovals() {
    try {
      pendingApprovals.value = await listFormationApprovals()
    } catch (error) {
      // 审批查询失败不改写运行结果；页面保留「运行中」并等待下次轮询，但必须留痕。
      console.warn('useFormationLab: refreshApprovals failed, keeping previous state', error)
    }
  }

  function startApprovalPoll() {
    stopApprovalPoll()
    void refreshApprovals()
    approvalTimer = setInterval(() => {
      if (phase.value !== 'running') {
        stopApprovalPoll()
        return
      }
      void refreshApprovals()
    }, 2000)
  }

  async function runNow() {
    if (!canRun.value) return
    // 目标刚输入时编译可能还没落 DAG；先补一次真实编译，运行页才有待执行节点。
    if (!compiled.value || (goal.value.trim() && compiled.value.nodes.length === 0)) {
      await compileNow()
    }
    if (!compiled.value) return
    const seq = ++runSeq
    const sessionKey = `formation-${Date.now().toString(36)}`
    phase.value = 'running'
    error.value = null
    run.value = null
    pendingApprovals.value = []
    startApprovalPoll()
    try {
      const result = await requestRun({ ...config }, goal.value.trim(), nodeApproval.value, sessionKey)
      if (seq !== runSeq) return
      run.value = result
      phase.value = 'done'
    } catch (err) {
      if (seq !== runSeq) return
      run.value = null
      phase.value = 'error'
      error.value = errorMessage(err)
    } finally {
      if (seq === runSeq) {
        stopApprovalPoll()
        void refreshApprovals()
      }
    }
  }

  async function resolveApproval(id: string, approved: boolean) {
    resolvingApprovalId.value = id
    try {
      await resolveFormationApproval(id, approved)
      await refreshApprovals()
    } catch (err) {
      error.value = errorMessage(err)
    } finally {
      resolvingApprovalId.value = null
    }
  }

  function applyPreset(id: string) {
    const preset = presetById(id)
    Object.assign(config, cloneConfig(preset.config))
  }

  function resetRun() {
    run.value = null
    pendingApprovals.value = []
    if (compiled.value) phase.value = 'ready'
  }

  watch(
    config,
    () => {
      scheduleCompile()
    },
    { deep: true },
  )

  // 目标变化会改变后端推导出的任务/DAG，编译预览要同步刷新。
  watch(goal, () => {
    scheduleCompile()
  })

  watch(
    () => rpc.isConnected,
    (connected) => {
      if (connected) {
        void compileNow()
      } else {
        compileSeq += 1
        runSeq += 1
        clearCompileTimer()
        phase.value = 'disconnected'
        compiled.value = null
        stopApprovalPoll()
      }
    },
    { immediate: true },
  )

  onBeforeUnmount(() => {
    clearCompileTimer()
    stopApprovalPoll()
  })

  return {
    config,
    goal,
    nodeApproval,
    compiled,
    run,
    phase,
    error,
    pendingApprovals,
    resolvingApprovalId,
    activePresetId,
    canRun,
    compileNow,
    runNow,
    applyPreset,
    resolveApproval,
    resetRun,
    refreshApprovals,
  }
}
