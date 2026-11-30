/**
 * useDeviceControl.test.ts — 动作分级、Rule of Two 升级、审批队列、
 * 执行门禁、接管/停止、注入式 invoke 执行。
 *
 * 覆盖任务书要求：状态机转换（接管/停止/重复接管/审批拒绝后状态）、
 * 危险动作分级（删文件必须进审批、低风险观察不进审批）。
 *
 * Run: `npm run test:unit -- useDeviceControl`（独立 harness，见 review/harness）。
 */
import { describe, expect, it, vi } from 'vitest'
import {
  DEVICE_APPROVAL_TTL_MS,
  actionNeedsApproval,
  classifyDeviceAction,
  deviceArgsFor,
  deviceCommandFor,
  escalatedTier,
  isApprovalExpired,
  mapDeviceResult,
  mapDeviceWindowList,
  tierLabel,
  tierNeedsApproval,
  useDeviceControl,
} from './useDeviceControl'
import type { DeviceAction, DeviceApprovalRequest } from './useDeviceControl'

const CLICK: DeviceAction = {
  kind: 'mouse-click',
  target: '微信开发者工具',
  label: '点击运行按钮',
  x: 100,
  y: 200,
}
const DELETE_FILE: DeviceAction = {
  kind: 'file-delete',
  target: 'C:/proj/old.txt',
  label: '删除旧文件',
}
const LIST: DeviceAction = { kind: 'window-list', target: '全部窗口', label: '列出窗口' }
const PAY: DeviceAction = { kind: 'make-payment', target: '微信支付', label: '付款' }

function wired() {
  return useDeviceControl({
    backendWired: true,
    allowedTargets: ['微信开发者工具', 'C:/proj'],
    sessionId: 'dcs-test-1',
  })
}

describe('deviceBannerText — 设备横幅说“桌面”不说“浏览器”', () => {
  it('四态文案与控制对象一致', async () => {
    const { deviceBannerText } = await import('./useDeviceControl')
    expect(deviceBannerText('idle')).toBe('未在控制桌面')
    expect(deviceBannerText('running')).toBe('Mallow 正在控制桌面')
    expect(deviceBannerText('paused')).toContain('已暂停')
    expect(deviceBannerText('user-control')).toContain('你正在控制桌面')
  })
})

describe('classifyDeviceAction — 危险动作分级', () => {
  it('删文件/写文件/关窗口是 L2，必须进审批', () => {
    expect(classifyDeviceAction(DELETE_FILE)).toBe('L2')
    expect(classifyDeviceAction({ kind: 'file-write', target: 'C:/proj/a.txt', label: '写文件' })).toBe('L2')
    expect(classifyDeviceAction({ kind: 'window-close', target: '微信开发者工具', label: '关窗口' })).toBe('L2')
    expect(actionNeedsApproval(DELETE_FILE)).toBe(true)
  })

  it('低风险观察（列窗口/截图/读文件）是 L0，不进审批', () => {
    expect(classifyDeviceAction(LIST)).toBe('L0')
    expect(classifyDeviceAction({ kind: 'screenshot', target: '主屏', label: '截图' })).toBe('L0')
    expect(classifyDeviceAction({ kind: 'file-read', target: 'C:/proj/a.txt', label: '读文件' })).toBe('L0')
    expect(actionNeedsApproval(LIST)).toBe(false)
    expect(tierNeedsApproval('L0')).toBe(false)
    expect(tierNeedsApproval('L1')).toBe(false)
  })

  it('本地可逆动作（点击/打字/激活）是 L1，不进审批', () => {
    expect(classifyDeviceAction(CLICK)).toBe('L1')
    expect(classifyDeviceAction({ kind: 'key-type', target: '微信开发者工具', label: '打字', text: 'hi' })).toBe('L1')
    expect(actionNeedsApproval(CLICK)).toBe(false)
  })

  it('对外/敏感动作是 L3，没有对应的设备命令', () => {
    expect(classifyDeviceAction(PAY)).toBe('L3')
    expect(actionNeedsApproval(PAY)).toBe(true)
    expect(deviceCommandFor('make-payment')).toBeNull()
    expect(deviceCommandFor('send-message')).toBeNull()
    expect(deviceCommandFor('sign-in')).toBeNull()
    expect(deviceCommandFor('file-delete')).toBe('device_file_delete')
    expect(deviceCommandFor('window-list')).toBe('device_window_list')
  })

  it('tierLabel 四档文案齐全', () => {
    expect(tierLabel('L0')).toBe('观察')
    expect(tierLabel('L1')).toBe('本地可逆')
    expect(tierLabel('L2')).toBe('本地不可逆')
    expect(tierLabel('L3')).toBe('对外 / 敏感')
  })
})

describe('escalatedTier — Rule of Two：参数来自屏幕升一档', () => {
  it('屏幕来源的点击 L1→L2，必须进审批', () => {
    const fromScreen = { ...CLICK, paramSource: 'screen' as const }
    expect(escalatedTier(fromScreen)).toBe('L2')
    expect(actionNeedsApproval(fromScreen)).toBe(true)
  })

  it('屏幕来源的观察 L0→L1，仍不进审批', () => {
    expect(escalatedTier({ ...LIST, paramSource: 'screen' })).toBe('L1')
    expect(actionNeedsApproval({ ...LIST, paramSource: 'screen' })).toBe(false)
  })

  it('用户直接指令不升级；模型来源也不升级（升级只认屏幕来源）', () => {
    expect(escalatedTier({ ...CLICK, paramSource: 'user' })).toBe('L1')
    expect(escalatedTier({ ...CLICK, paramSource: 'model' })).toBe('L1')
    expect(escalatedTier(CLICK)).toBe('L1')
  })

  it('L2/L3 不再升级', () => {
    expect(escalatedTier({ ...DELETE_FILE, paramSource: 'screen' })).toBe('L2')
    expect(escalatedTier({ ...PAY, paramSource: 'screen' })).toBe('L3')
  })
})

describe('isApprovalExpired — 审批 5 分钟有效期', () => {
  it('刚创建的未过期；超过 TTL 的过期', () => {
    const req = {
      id: 'apr-1',
      action: DELETE_FILE,
      tier: 'L2',
      status: 'pending',
      createdAt: new Date(Date.now() - 60_000).toISOString(),
      decidedAt: null,
      approvalId: null,
    } as DeviceApprovalRequest
    expect(isApprovalExpired(req, Date.now())).toBe(false)
    expect(isApprovalExpired(req, Date.now() + DEVICE_APPROVAL_TTL_MS + 1)).toBe(true)
  })
})

describe('mapDeviceResult — 返回体校验', () => {
  it('合法返回体原样映射', () => {
    const outcome = mapDeviceResult({ ok: true, detail: '已点击', data: { actual: '100,200' } })
    expect(outcome.ok).toBe(true)
    expect(outcome.result?.detail).toBe('已点击')
    expect(outcome.result?.data).toEqual({ actual: '100,200' })
  })

  it('非法返回体判失败，不编造结果', () => {
    expect(mapDeviceResult(null).ok).toBe(false)
    expect(mapDeviceResult({ ok: 'yes' }).ok).toBe(false)
    expect(mapDeviceResult('done').result).toBeNull()
    expect(mapDeviceResult({ ok: false, detail: '目标窗口不在前台' }).reason).toContain('不在前台')
  })
})

describe('deviceArgsFor — 动作参数映射（键名须是 Rust 形参原名）', () => {
  it('点击带坐标与目标校验字段；删文件带审批 id；键一律 snake_case', () => {
    // Tauri invoke 按 Rust 形参名精确反序列化：camelCase 会因缺字段
    // 直接失败（见 device_control.rs 各命令签名）。不多传 Rust 未声明
    // 的参数（激活/最小化不带 target，鼠标点击不带 target）。
    expect(deviceArgsFor(CLICK, 'dcs-1')).toEqual({
      session_id: 'dcs-1',
      x: 100,
      y: 200,
      expect_title_contains: '微信开发者工具',
    })
    expect(deviceArgsFor({ ...DELETE_FILE, approvalId: 'a-9' }, 'dcs-1')).toEqual({
      session_id: 'dcs-1',
      path: 'C:/proj/old.txt',
      approval_id: 'a-9',
    })
    expect(deviceArgsFor(LIST, 'dcs-1')).toEqual({ session_id: 'dcs-1' })
    expect(
      deviceArgsFor({ kind: 'window-activate', target: '微信开发者工具', label: '激活', pid: 7 }, 'dcs-1'),
    ).toEqual({ session_id: 'dcs-1', pid: 7, expect_title_contains: '微信开发者工具' })
    expect(
      deviceArgsFor({ kind: 'window-minimize', target: '微信开发者工具', label: '最小化', pid: 7 }, 'dcs-1'),
    ).toEqual({ session_id: 'dcs-1', pid: 7 })
    // approval_id 在 Rust 侧是必填 String：缺失时传 ''，后端验审批会
    // 明确拒绝，而不是反序列化类型错。
    expect(deviceArgsFor(DELETE_FILE, 'dcs-1')).toEqual({
      session_id: 'dcs-1',
      path: 'C:/proj/old.txt',
      approval_id: '',
    })
  })
})

describe('mapDeviceWindowList — device_window_list 的数组返回体', () => {
  it('合法数组映射为窗口列表（camelCase 的 processName）', () => {
    const out = mapDeviceWindowList([
      { pid: 7, processName: 'WeChatDevTools', title: '微信开发者工具' },
      { pid: 9, processName: 'Code', title: 'Marguerite — VS Code' },
    ])
    expect(out.ok).toBe(true)
    expect(out.windows).toHaveLength(2)
    expect(out.windows[0]).toEqual({ pid: 7, processName: 'WeChatDevTools', title: '微信开发者工具' })
  })

  it('非数组 / 条目非法判失败，不编造窗口列表', () => {
    expect(mapDeviceWindowList({ ok: true }).ok).toBe(false)
    expect(mapDeviceWindowList(null).ok).toBe(false)
    expect(mapDeviceWindowList([{ pid: 7, processName: 'x' }]).ok).toBe(false)
    expect(mapDeviceWindowList([{ pid: '7', processName: 'x', title: 't' }]).ok).toBe(false)
  })
})

describe('useDeviceControl — 执行门禁 canExecute', () => {
  it('未接线时一切执行都不允许', () => {
    const dc = useDeviceControl({ backendWired: false, allowedTargets: ['微信开发者工具'] })
    dc.control.start()
    expect(dc.canExecute(CLICK).allowed).toBe(false)
    expect(dc.canExecute(CLICK).reason).toContain('未接线')
  })

  it('会话未开始时不允许执行（须先 startSession）', () => {
    const dc = useDeviceControl({ backendWired: true, allowedTargets: ['微信开发者工具'] })
    dc.control.start()
    expect(dc.canExecute(CLICK).allowed).toBe(false)
    expect(dc.canExecute(CLICK).reason).toContain('会话未开始')
  })

  it('L0 观察不要求目标进 allowlist（“全部窗口”不是单个应用）', () => {
    const dc = wired()
    dc.control.start()
    expect(dc.canExecute(LIST).allowed).toBe(true)
    expect(dc.canExecute({ kind: 'screenshot', target: '主屏', label: '截图' }).allowed).toBe(true)
  })

  it('屏幕来源把 L0 升到 L1 后，同样要过 allowlist', () => {
    const dc = wired()
    dc.control.start()
    const fromScreen = { ...LIST, paramSource: 'screen' as const, target: '未知应用' }
    expect(dc.canExecute(fromScreen).allowed).toBe(false)
    expect(dc.canExecute(fromScreen).reason).toContain('allowlist')
  })

  it('不在 running 时不允许执行（idle / user-control 都不行）', () => {
    const dc = wired()
    expect(dc.canExecute(CLICK).allowed).toBe(false)
    expect(dc.canExecute(CLICK).reason).toContain('running')
    dc.control.start()
    dc.control.takeControl()
    expect(dc.canExecute(CLICK).allowed).toBe(false)
  })

  it('目标不在 allowlist 时不允许', () => {
    const dc = wired()
    dc.control.start()
    const outside = { ...CLICK, target: '未知应用' }
    expect(dc.canExecute(outside).allowed).toBe(false)
    expect(dc.canExecute(outside).reason).toContain('allowlist')
  })

  it('L3 动作不走设备命令，直接拒绝', () => {
    const dc = wired()
    dc.control.start()
    expect(dc.canExecute(PAY).allowed).toBe(false)
    expect(dc.canExecute(PAY).reason).toContain('MCP')
  })

  it('L2 无审批记录时不允许；批准后放行', () => {
    const dc = wired()
    dc.control.start()
    expect(dc.canExecute(DELETE_FILE).allowed).toBe(false)
    expect(dc.canExecute(DELETE_FILE).reason).toContain('审批')
    const req = dc.requestApproval(DELETE_FILE)
    expect(dc.canExecute(DELETE_FILE).allowed).toBe(false)
    dc.markApprovalGranted(req.id, 'apr-backend-1')
    expect(dc.canExecute(DELETE_FILE).allowed).toBe(true)
  })

  it('审批拒绝后状态：门禁仍不放行，拒绝记录留在队列里', () => {
    const dc = wired()
    dc.control.start()
    const req = dc.requestApproval(DELETE_FILE)
    dc.markApprovalDenied(req.id)
    expect(dc.canExecute(DELETE_FILE).allowed).toBe(false)
    expect(dc.approvals.value.find((a) => a.id === req.id)?.status).toBe('denied')
    expect(dc.pendingApprovals.value.length).toBe(0)
  })

  it('已决定的审批不能二次决定', () => {
    const dc = wired()
    const req = dc.requestApproval(DELETE_FILE)
    dc.markApprovalDenied(req.id)
    expect(dc.markApprovalGranted(req.id, 'x')).toBeNull()
    expect(dc.markApprovalDenied(req.id)).toBeNull()
  })
})

describe('useDeviceControl — 控制权状态机（复用 useAgentControl）', () => {
  it('接管/停止是同步动作；重复接管幂等', () => {
    const dc = wired()
    dc.control.start()
    expect(dc.control.state.value).toBe('running')
    expect(dc.dollState.value).toBe('working')
    dc.control.takeControl()
    expect(dc.control.state.value).toBe('user-control')
    expect(dc.dollState.value).toBe('listening')
    const again = dc.control.takeControl()
    expect(again.changed).toBe(false)
    expect(dc.control.state.value).toBe('user-control')
  })

  it('交还时有任务回到 running；stopAll 清空当前操作与待批请求', () => {
    const dc = wired()
    dc.control.start('task-1')
    dc.requestApproval(DELETE_FILE)
    dc.control.takeControl()
    dc.control.handBack()
    expect(dc.control.state.value).toBe('running')
    const stopped = dc.stopAll()
    expect(stopped.state).toBe('idle')
    expect(dc.control.activeTaskId.value).toBeNull()
    expect(dc.pendingApprovals.value.length).toBe(0)
    expect(dc.approvals.value[0].status).toBe('expired')
  })

  it('onChange 回调收到控制权变化', () => {
    const seen: string[] = []
    const dc = useDeviceControl({
      backendWired: true,
      onChange: (entry) => seen.push(`${entry.from}->${entry.to}`),
    })
    dc.control.start()
    dc.control.stop()
    expect(seen).toEqual(['idle->running', 'running->idle'])
  })
})

describe('useDeviceControl — execute（注入式 invoke）', () => {
  it('门禁通过时调 invoke，成功返回结果', async () => {
    const dc = wired()
    dc.control.start()
    const invoke = vi.fn().mockResolvedValue({ ok: true, detail: '已点击：100,200' })
    const outcome = await dc.execute(CLICK, invoke)
    expect(outcome.ok).toBe(true)
    expect(outcome.result?.detail).toBe('已点击：100,200')
    expect(invoke).toHaveBeenCalledWith(
      'device_mouse_click',
      expect.objectContaining({ x: 100, y: 200, session_id: 'dcs-test-1' }),
    )
    expect(dc.currentAction.value).toBeNull()
  })

  it('列窗口经数组映射成功：窗口列表进 result.data，不判非法返回体', async () => {
    const dc = wired()
    dc.control.start()
    const invoke = vi.fn().mockResolvedValue([
      { pid: 7, processName: 'WeChatDevTools', title: '微信开发者工具' },
    ])
    const outcome = await dc.execute(LIST, invoke)
    expect(outcome.ok).toBe(true)
    expect(invoke).toHaveBeenCalledWith('device_window_list', { session_id: 'dcs-test-1' })
    const windows = (outcome.result?.data as { windows?: unknown[] } | undefined)?.windows
    expect(windows).toHaveLength(1)
    expect(outcome.result?.detail).toContain('1 个窗口')
  })

  it('列窗口返回非法数组时判失败', async () => {
    const dc = wired()
    dc.control.start()
    const invoke = vi.fn().mockResolvedValue([{ pid: 'x' }])
    const outcome = await dc.execute(LIST, invoke)
    expect(outcome.ok).toBe(false)
    expect(outcome.result).toBeNull()
  })

  it('L2 执行时自动回填已批准记录的后端 approvalId', async () => {
    const dc = wired()
    dc.control.start()
    const req = dc.requestApproval(DELETE_FILE)
    dc.markApprovalGranted(req.id, 'apr-backend-1')
    const invoke = vi.fn().mockResolvedValue({ ok: true, detail: '已删除' })
    const outcome = await dc.execute(DELETE_FILE, invoke)
    expect(outcome.ok).toBe(true)
    expect(invoke).toHaveBeenCalledWith(
      'device_file_delete',
      expect.objectContaining({ session_id: 'dcs-test-1', approval_id: 'apr-backend-1' }),
    )
  })

  it('门禁不通过时不调 invoke，不伪造执行', async () => {
    const dc = wired()
    dc.control.start()
    const invoke = vi.fn().mockResolvedValue({ ok: true, detail: 'done' })
    const outcome = await dc.execute(DELETE_FILE, invoke)
    expect(outcome.ok).toBe(false)
    expect(invoke).not.toHaveBeenCalled()
  })

  it('未注入 invoke 时直接拒绝（未接线）', async () => {
    const dc = wired()
    dc.control.start()
    const outcome = await dc.execute(CLICK)
    expect(outcome.ok).toBe(false)
    expect(outcome.reason).toContain('未注入 invoke')
  })

  it('invoke 超时/抛错/非法返回体都判失败，不抛错', async () => {
    const dc = wired()
    dc.control.start()
    const failing = vi.fn().mockRejectedValue(new Error('boom'))
    expect((await dc.execute(CLICK, failing)).ok).toBe(false)
    const badPayload = vi.fn().mockResolvedValue('not-an-object')
    const bad = await dc.execute(CLICK, badPayload)
    expect(bad.ok).toBe(false)
    expect(bad.result).toBeNull()
    const slow = useDeviceControl({
      backendWired: true,
      allowedTargets: ['微信开发者工具'],
      sessionId: 'dcs-test-1',
      timeoutMs: 10,
    })
    slow.control.start()
    const hanging = vi.fn().mockImplementation(() => new Promise(() => {}))
    const timedOut = await slow.execute(CLICK, hanging)
    expect(timedOut.ok).toBe(false)
    expect(timedOut.reason).toContain('timed out')
  })
})

describe('useDeviceControl — 会话生命周期 startSession / endSession', () => {
  it('startSession 成功后 sessionId 写入，之后 execute 才能过门禁', async () => {
    const dc = useDeviceControl({ backendWired: true, allowedTargets: ['微信开发者工具'] })
    expect(dc.sessionId.value).toBe('')
    expect(dc.canExecute(CLICK).allowed).toBe(false)
    const invoke = vi.fn().mockResolvedValue({
      ok: true,
      detail: '设备控制会话已开始：dcs-9',
      data: { sessionId: 'dcs-9' },
    })
    const started = await dc.startSession('C:/proj', ['微信开发者工具'], invoke)
    expect(started).toEqual({ ok: true, sessionId: 'dcs-9', reason: null })
    expect(dc.sessionId.value).toBe('dcs-9')
    expect(invoke).toHaveBeenCalledWith('device_control_start', {
      project_root: 'C:/proj',
      allowed_apps: ['微信开发者工具'],
    })
    dc.control.start()
    expect(dc.canExecute(CLICK).allowed).toBe(true)
  })

  it('startSession 未接线 / 未注入 invoke / 后端未返回 id 时失败且不改原会话', async () => {
    const unwired = useDeviceControl({ backendWired: false })
    expect((await unwired.startSession('C:/proj', [], vi.fn())).ok).toBe(false)
    const dc = useDeviceControl({ backendWired: true, sessionId: 'dcs-old' })
    expect((await dc.startSession('C:/proj', [])).ok).toBe(false)
    expect(dc.sessionId.value).toBe('dcs-old')
    const noId = vi.fn().mockResolvedValue({ ok: true, detail: 'ok', data: {} })
    const res = await dc.startSession('C:/proj', [], noId)
    expect(res.ok).toBe(false)
    expect(res.reason).toContain('未返回会话 id')
    expect(dc.sessionId.value).toBe('dcs-old')
    const failing = vi.fn().mockRejectedValue(new Error('boom'))
    expect((await dc.startSession('C:/proj', [], failing)).ok).toBe(false)
    expect(dc.sessionId.value).toBe('dcs-old')
  })

  it('endSession 成功后清空 sessionId；失败时保留以便重试；无会话时直接拒绝', async () => {
    const dc = useDeviceControl({ backendWired: true, sessionId: 'dcs-9' })
    const failing = vi.fn().mockRejectedValue(new Error('boom'))
    expect((await dc.endSession(failing)).ok).toBe(false)
    expect(dc.sessionId.value).toBe('dcs-9')
    const invoke = vi.fn().mockResolvedValue({ ok: true, detail: '会话已结束' })
    expect((await dc.endSession(invoke)).ok).toBe(true)
    expect(invoke).toHaveBeenCalledWith('device_control_stop', { session_id: 'dcs-9' })
    expect(dc.sessionId.value).toBe('')
    expect((await dc.endSession(invoke)).ok).toBe(false)
  })
})
