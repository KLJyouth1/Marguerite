import { beforeEach, describe, expect, it, vi } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'
import { useRpcStore } from '@/stores/rpc'
import { useProjectWorkspaces } from './useProjectWorkspaces'

const PROJECT_METHODS = [
  'workspaces.list',
  'workspaces.open',
  'workspaces.update',
  'workspaces.pin',
  'workspaces.remove',
  'workspaces.history.delete',
]

function connectOwner(rpc: ReturnType<typeof useRpcStore>) {
  rpc.state = 'connected'
  rpc.auth = { principal: { isOwner: true } }
  rpc.methods = PROJECT_METHODS
}

describe('useProjectWorkspaces', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
  })

  it('distinguishes an unavailable project list from a successfully empty list', async () => {
    const rpc = useRpcStore()
    connectOwner(rpc)
    rpc.client = {
      call: vi.fn().mockRejectedValue(new Error('owner scope required')),
    } as never
    const projects = useProjectWorkspaces()

    await expect(projects.loadWorkspaces()).rejects.toThrow('owner scope required')

    expect(projects.workspaces.value).toEqual([])
    expect(projects.hasLoaded.value).toBe(false)
  })

  it('loads backend project order including empty projects', async () => {
    const rpc = useRpcStore()
    connectOwner(rpc)
    rpc.client = { call: vi.fn().mockResolvedValue({
      workspaces: [
        { id: 'b', name: 'B', path: '/repo/b', taskCount: 0, pinned: true, available: true },
        {
          id: 'a',
          name: 'A',
          path: '/repo/a',
          taskCount: 2,
          pinned: false,
          available: false,
          availabilityReason: 'missing',
        },
      ],
    }) } as never
    const projects = useProjectWorkspaces()

    await projects.loadWorkspaces()

    expect(projects.workspaces.value.map(item => item.id)).toEqual(['b', 'a'])
    expect(projects.workspaces.value[0].taskCount).toBe(0)
    expect(projects.workspaces.value[1].available).toBe(false)
    expect(projects.workspaces.value[1].availabilityReason).toBe('missing')
    expect(projects.hasLoaded.value).toBe(true)
  })

  it('calls lifecycle RPCs and refreshes the canonical list', async () => {
    const rpc = useRpcStore()
    connectOwner(rpc)
    const call = vi.fn()
      .mockResolvedValueOnce({ workspace: { id: 'a' } })
      .mockResolvedValue({ workspaces: [] })
    rpc.client = { call } as never
    const projects = useProjectWorkspaces()

    await projects.openWorkspace('/repo/a')

    expect(call).toHaveBeenNthCalledWith(
      1,
      'workspaces.open',
      { path: '/repo/a', trusted: true },
    )
    expect(call).toHaveBeenNthCalledWith(2, 'workspaces.list', undefined)
  })

  it('throws the gateway reason when workspaces.open fails inside an ok envelope', async () => {
    const rpc = useRpcStore()
    connectOwner(rpc)
    const call = vi.fn().mockResolvedValueOnce({ error: '目录不存在：/repo/gone' })
    rpc.client = { call } as never
    const projects = useProjectWorkspaces()

    await expect(projects.openWorkspace('/repo/gone')).rejects.toThrow(
      '目录不存在：/repo/gone',
    )
    // 失败的打开不是一次成功的打开：不再刷新列表、也不返回 null 冒充成功。
    expect(call).toHaveBeenCalledTimes(1)
  })

  it('returns the exact task keys deleted with project history', async () => {
    const rpc = useRpcStore()
    connectOwner(rpc)
    const call = vi.fn()
      .mockResolvedValueOnce({
        workspaceId: 'a',
        deletedTaskCount: 1,
        deletedSessionKeys: ['agent:main:webchat:project-a'],
      })
      .mockResolvedValueOnce({ workspaces: [] })
    rpc.client = { call } as never
    const projects = useProjectWorkspaces()

    const result = await projects.deleteWorkspaceHistory('a')

    expect(result.deletedSessionKeys).toEqual(['agent:main:webchat:project-a'])
    expect(call).toHaveBeenNthCalledWith(
      1,
      'workspaces.history.delete',
      { workspaceId: 'a' },
    )
  })

  it('preserves partial history deletion failure details instead of reporting success', async () => {
    const rpc = useRpcStore()
    connectOwner(rpc)
    const call = vi.fn()
      .mockResolvedValueOnce({
        ok: false,
        error: 'one delete failed',
        code: 'WORKSPACE_HISTORY_DELETE_FAILED',
        workspaceId: 'a',
        deletedTaskCount: 1,
        deletedSessionKeys: ['agent:main:webchat:deleted'],
        failedSessionKeys: ['agent:main:webchat:failed'],
      })
      .mockResolvedValueOnce({ workspaces: [] })
    rpc.client = { call } as never
    const projects = useProjectWorkspaces()

    const result = await projects.deleteWorkspaceHistory('a')

    expect(result.ok).toBe(false)
    expect(result.error).toBe('one delete failed')
    expect(result.deletedSessionKeys).toEqual(['agent:main:webchat:deleted'])
    expect(result.failedSessionKeys).toEqual(['agent:main:webchat:failed'])
  })

  it('preserves a successful history deletion result when its refresh fails', async () => {
    const rpc = useRpcStore()
    connectOwner(rpc)
    const call = vi.fn()
      .mockResolvedValueOnce({
        workspaceId: 'a',
        deletedTaskCount: 1,
        deletedSessionKeys: ['agent:main:webchat:deleted'],
      })
      .mockRejectedValueOnce(new Error('refresh unavailable'))
    rpc.client = { call } as never
    const projects = useProjectWorkspaces()

    const result = await projects.deleteWorkspaceHistory('a')

    expect(result.deletedSessionKeys).toEqual(['agent:main:webchat:deleted'])
    expect(projects.error.value).toBe('refresh unavailable')
  })

  it('removes a project locally when the authoritative removal succeeds but refresh fails', async () => {
    const rpc = useRpcStore()
    connectOwner(rpc)
    const call = vi.fn()
      .mockResolvedValueOnce({
        workspaces: [{
          id: 'remove-me',
          name: 'Remove me',
          path: '/repo/remove-me',
          taskCount: 1,
          available: true,
        }],
      })
      .mockResolvedValueOnce({ workspaceId: 'remove-me' })
      .mockRejectedValueOnce(new Error('refresh unavailable'))
    rpc.client = { call } as never
    const projects = useProjectWorkspaces()
    await projects.loadWorkspaces()

    await expect(projects.removeWorkspace('remove-me')).resolves.toBeUndefined()

    expect(projects.byId.value.has('remove-me')).toBe(false)
    expect(projects.error.value).toBe('refresh unavailable')
    expect(call).toHaveBeenNthCalledWith(
      2,
      'workspaces.remove',
      { workspaceId: 'remove-me' },
    )
  })

  it('does not refresh or report success when a workspace mutation returns an error', async () => {
    const rpc = useRpcStore()
    connectOwner(rpc)
    const call = vi.fn().mockResolvedValue({ error: '工作区不存在' })
    rpc.client = { call } as never
    const projects = useProjectWorkspaces()

    await expect(projects.setPinned('missing', true)).rejects.toThrow('工作区不存在')

    expect(call).toHaveBeenCalledTimes(1)
    expect(call).toHaveBeenCalledWith('workspaces.pin', { workspaceId: 'missing', pinned: true })
    expect(projects.error.value).toBe('工作区不存在')
  })

  it('keeps the local project when the backend rejects its removal with ok:false', async () => {
    const rpc = useRpcStore()
    connectOwner(rpc)
    const call = vi.fn()
      .mockResolvedValueOnce({
        workspaces: [{
          id: 'keep-me',
          name: 'Keep me',
          path: '/repo/keep-me',
          taskCount: 1,
          available: true,
        }],
      })
      .mockResolvedValueOnce({ ok: false, code: 'WORKSPACE_NOT_FOUND' })
    rpc.client = { call } as never
    const projects = useProjectWorkspaces()
    await projects.loadWorkspaces()

    await expect(projects.removeWorkspace('keep-me')).rejects.toThrow('WORKSPACE_NOT_FOUND')

    expect(projects.byId.value.has('keep-me')).toBe(true)
    expect(projects.error.value).toBe('WORKSPACE_NOT_FOUND')
    expect(call).toHaveBeenCalledTimes(2)
  })

  it('does not call owner-only workspace RPCs for a non-owner principal', async () => {
    const rpc = useRpcStore()
    rpc.state = 'connected'
    rpc.auth = { principal: { isOwner: false } }
    rpc.methods = PROJECT_METHODS
    const call = vi.fn()
    rpc.client = { call } as never
    const projects = useProjectWorkspaces()

    await expect(projects.loadWorkspaces()).resolves.toEqual([])
    await expect(projects.openWorkspace('/repo/a')).rejects.toThrow(
      'Project workspaces require a local owner.',
    )
    await expect(projects.removeWorkspace('a')).rejects.toThrow(
      'Project workspaces require a local owner.',
    )

    expect(call).not.toHaveBeenCalled()
    expect(projects.hasLoaded.value).toBe(false)
  })

  it('clears owner workspace state when the principal loses owner capability', async () => {
    const rpc = useRpcStore()
    connectOwner(rpc)
    rpc.client = {
      call: vi.fn().mockResolvedValue({
        workspaces: [{
          id: 'owner-project',
          name: 'Owner project',
          path: '/repo/owner',
          taskCount: 1,
          available: true,
        }],
      }),
    } as never
    const projects = useProjectWorkspaces()
    await projects.loadWorkspaces()

    rpc.auth = { principal: { isOwner: false } }
    await Promise.resolve()

    expect(projects.workspaces.value).toEqual([])
    expect(projects.hasLoaded.value).toBe(false)
  })
})
