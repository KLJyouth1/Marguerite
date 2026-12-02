// @vitest-environment happy-dom
/**
 * useFullAuthorization.test.ts — vitest.
 *
 * 覆盖：默认关闭、偏好读写回路、非法偏好回退关闭、存储不可用/
 * 写失败不抛错、开关切换与开启时间、isEnabledNow 重读存储、
 * 跳过留痕（字段、持久化、上限 100、损坏日志回空）、清空记录。
 *
 * 注意：happy-dom 提供真实 localStorage；带 fakeStorage 的用例用
 * Map 假存储，与默认存储路径分开测。
 */
import { beforeEach, describe, expect, it } from 'vitest'
import {
  FULL_AUTHORIZATION_AUDIT_KEY,
  FULL_AUTHORIZATION_PREFS_KEY,
  parseFullAuthorizationAudit,
  parseFullAuthorizationPrefs,
  readFullAuthorizationAudit,
  useFullAuthorization,
  writeFullAuthorizationPrefs,
} from './useFullAuthorization'
import type { FullAuthorizationStorage } from './useFullAuthorization'

function fakeStorage(initial: Record<string, string> = {}): FullAuthorizationStorage & {
  map: Map<string, string>
} {
  const map = new Map(Object.entries(initial))
  return {
    map,
    getItem: (key: string) => map.get(key) ?? null,
    setItem: (key: string, value: string) => {
      map.set(key, value)
    },
  }
}

function throwingStorage(): FullAuthorizationStorage {
  return {
    getItem: () => null,
    setItem: () => {
      throw new Error('quota exceeded')
    },
  }
}

describe('parseFullAuthorizationPrefs — 默认必须是关闭', () => {
  it('无记录时回退默认关闭', () => {
    expect(parseFullAuthorizationPrefs(null)).toEqual({ enabled: false, enabledAt: null })
  })

  it('合法的开启偏好原样通过', () => {
    expect(
      parseFullAuthorizationPrefs(
        JSON.stringify({ enabled: true, enabledAt: '2026-11-30T05:00:00.000Z' }),
      ),
    ).toEqual({ enabled: true, enabledAt: '2026-11-30T05:00:00.000Z' })
  })

  it('合法的关闭偏好原样通过', () => {
    expect(parseFullAuthorizationPrefs(JSON.stringify({ enabled: false, enabledAt: null }))).toEqual({
      enabled: false,
      enabledAt: null,
    })
  })

  it.each([
    ['非法 JSON', 'not-json{'],
    ['字符串', '"true"'],
    ['数字', '1'],
    ['数组', '[]'],
    ['空对象（缺 enabled）', '{}'],
    ['enabled 是字符串', '{"enabled":"yes","enabledAt":null}'],
    ['enabled 是数字', '{"enabled":1,"enabledAt":null}'],
    ['enabled 是 null', '{"enabled":null,"enabledAt":null}'],
    ['开启但无 enabledAt', '{"enabled":true}'],
    ['开启但 enabledAt 不是 ISO 时间', '{"enabled":true,"enabledAt":123}'],
    ['开启但 enabledAt 是空串', '{"enabled":true,"enabledAt":""}'],
    ['关闭但 enabledAt 非空', '{"enabled":false,"enabledAt":"2026-11-30T05:00:00.000Z"}'],
  ])('%s → 回退默认关闭', (_label, raw) => {
    expect(parseFullAuthorizationPrefs(raw)).toEqual({ enabled: false, enabledAt: null })
  })
})

describe('useFullAuthorization — 偏好读写', () => {
  beforeEach(() => {
    localStorage.removeItem(FULL_AUTHORIZATION_PREFS_KEY)
    localStorage.removeItem(FULL_AUTHORIZATION_AUDIT_KEY)
  })

  it('默认关闭，enabledAt 为 null', () => {
    const auth = useFullAuthorization(fakeStorage())
    expect(auth.enabled.value).toBe(false)
    expect(auth.enabledAt.value).toBeNull()
  })

  it('打开开关写入偏好并记下开启时间，关闭后清掉开启时间', () => {
    const storage = fakeStorage()
    const auth = useFullAuthorization(storage)
    auth.setEnabled(true)
    expect(auth.enabled.value).toBe(true)
    expect(auth.enabledAt.value).not.toBeNull()
    expect(Number.isNaN(Date.parse(auth.enabledAt.value as string))).toBe(false)
    expect(JSON.parse(storage.map.get(FULL_AUTHORIZATION_PREFS_KEY) as string)).toEqual({
      enabled: true,
      enabledAt: auth.enabledAt.value,
    })

    auth.setEnabled(false)
    expect(auth.enabled.value).toBe(false)
    expect(auth.enabledAt.value).toBeNull()
    expect(JSON.parse(storage.map.get(FULL_AUTHORIZATION_PREFS_KEY) as string)).toEqual({
      enabled: false,
      enabledAt: null,
    })
  })

  it('toggle 在开/关之间翻转', () => {
    const auth = useFullAuthorization(fakeStorage())
    auth.toggle()
    expect(auth.enabled.value).toBe(true)
    auth.toggle()
    expect(auth.enabled.value).toBe(false)
  })

  it('从存储预置的开启态挂载即开启', () => {
    const auth = useFullAuthorization(
      fakeStorage({
        [FULL_AUTHORIZATION_PREFS_KEY]: JSON.stringify({
          enabled: true,
          enabledAt: '2026-11-30T05:00:00.000Z',
        }),
      }),
    )
    expect(auth.enabled.value).toBe(true)
    expect(auth.enabledAt.value).toBe('2026-11-30T05:00:00.000Z')
  })

  it('存储不可用时回退默认关闭，开关操作不抛错', () => {
    const auth = useFullAuthorization(null)
    expect(auth.enabled.value).toBe(false)
    expect(() => auth.setEnabled(true)).not.toThrow()
    expect(auth.enabled.value).toBe(true)
    expect(() => auth.toggle()).not.toThrow()
  })

  it('写存储失败时静默忽略，本次会话内的开关状态仍然生效', () => {
    const auth = useFullAuthorization(throwingStorage())
    expect(() => auth.setEnabled(true)).not.toThrow()
    expect(auth.enabled.value).toBe(true)
    expect(auth.enabledAt.value).not.toBeNull()
  })

  it('isEnabledNow 重读存储：外部改动无需重新挂载即生效', () => {
    const storage = fakeStorage()
    const auth = useFullAuthorization(storage)
    expect(auth.isEnabledNow()).toBe(false)
    // 模拟设置页里的另一个开关实例改了同一键。
    writeFullAuthorizationPrefs(
      { enabled: true, enabledAt: '2026-11-30T05:00:00.000Z' },
      storage,
    )
    expect(auth.isEnabledNow()).toBe(true)
    expect(auth.enabled.value).toBe(true)
    expect(auth.enabledAt.value).toBe('2026-11-30T05:00:00.000Z')
    writeFullAuthorizationPrefs({ enabled: false, enabledAt: null }, storage)
    expect(auth.isEnabledNow()).toBe(false)
    expect(auth.enabled.value).toBe(false)
  })

  it('默认走真实 localStorage：写入后重新创建即读到开启态', () => {
    const first = useFullAuthorization()
    first.setEnabled(true)
    const second = useFullAuthorization()
    expect(second.enabled.value).toBe(true)
    expect(second.enabledAt.value).toBe(first.enabledAt.value)
  })
})

describe('useFullAuthorization — 跳过留痕', () => {
  beforeEach(() => {
    localStorage.removeItem(FULL_AUTHORIZATION_PREFS_KEY)
    localStorage.removeItem(FULL_AUTHORIZATION_AUDIT_KEY)
  })

  it('recordSkip 写一条完整记录：时间、动作、所在面、上下文、开启时间', () => {
    const storage = fakeStorage()
    const auth = useFullAuthorization(storage)
    auth.setEnabled(true)
    const entry = auth.recordSkip({ action: 'run', surface: 'coding', detail: 'android' })
    expect(entry.via).toBe('full-authorization')
    expect(entry.actor).toBe('local-user')
    expect(entry.action).toBe('run')
    expect(entry.surface).toBe('coding')
    expect(entry.detail).toBe('android')
    expect(entry.enabledAt).toBe(auth.enabledAt.value)
    expect(Number.isNaN(Date.parse(entry.at))).toBe(false)
    expect(auth.auditLog.value).toHaveLength(1)

    // 持久化：重读同一存储键能找回这条记录。
    expect(readFullAuthorizationAudit(storage)).toEqual([entry])
    expect(JSON.parse(storage.map.get(FULL_AUTHORIZATION_AUDIT_KEY) as string)).toEqual([entry])
  })

  it('审计日志只保留最近 100 条，超出的从最旧的开始丢弃', () => {
    const storage = fakeStorage()
    const auth = useFullAuthorization(storage)
    auth.setEnabled(true)
    for (let i = 0; i < 105; i++) {
      auth.recordSkip({ action: 'test', surface: 'coding', detail: `project-${i}` })
    }
    expect(auth.auditLog.value).toHaveLength(100)
    expect(auth.auditLog.value[0].detail).toBe('project-5')
    expect(auth.auditLog.value[99].detail).toBe('project-104')
    expect(readFullAuthorizationAudit(storage)).toHaveLength(100)
  })

  it('审计日志损坏（非法 JSON / 非数组 / 条目结构不对）时回空记录，不阻塞开关', () => {
    expect(parseFullAuthorizationAudit('not-json{')).toEqual([])
    expect(parseFullAuthorizationAudit('{"at":"x"}')).toEqual([])
    expect(
      parseFullAuthorizationAudit(
        JSON.stringify([
          {
            at: '2026-11-30T05:00:00.000Z',
            action: 'run',
            surface: 'coding',
            detail: 'android',
            via: 'full-authorization',
            actor: 'local-user',
            enabledAt: null,
          },
          { at: 'bad', action: 'run' },
        ]),
      ),
    ).toHaveLength(1)
  })

  it('clearAuditLog 清空内存与存储', () => {
    const storage = fakeStorage()
    const auth = useFullAuthorization(storage)
    auth.setEnabled(true)
    auth.recordSkip({ action: 'export-docx', surface: 'office', detail: 'enterprise · .docx' })
    expect(auth.auditLog.value).toHaveLength(1)
    auth.clearAuditLog()
    expect(auth.auditLog.value).toEqual([])
    expect(readFullAuthorizationAudit(storage)).toEqual([])
  })

  it('写审计日志失败时不抛错、不阻塞，内存记录仍在', () => {
    const auth = useFullAuthorization(throwingStorage())
    auth.setEnabled(true)
    expect(() =>
      auth.recordSkip({ action: 'run', surface: 'coding', detail: 'android' }),
    ).not.toThrow()
    expect(auth.auditLog.value).toHaveLength(1)
  })

  it('read/write 审计日志在真实 localStorage 上走通', () => {
    const auth = useFullAuthorization()
    auth.setEnabled(true)
    auth.recordSkip({ action: 'export-pptx', surface: 'office', detail: 'deck · .pptx' })
    const reloaded = useFullAuthorization()
    expect(reloaded.auditLog.value).toHaveLength(1)
    expect(reloaded.auditLog.value[0].action).toBe('export-pptx')
  })
})
