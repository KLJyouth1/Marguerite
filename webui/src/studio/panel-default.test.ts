import { describe, expect, it, vi } from 'vitest'
import {
  defaultPanelOpen,
  PANEL_CHOICE_KEY,
  readPanelChoice,
  savePanelChoice,
  uniqueMessages,
} from './panel-default'

function memoryStorage(initial: Record<string, string> = {}): Storage {
  const data = new Map(Object.entries(initial))
  return {
    get length() {
      return data.size
    },
    key: (index: number) => [...data.keys()][index] ?? null,
    getItem: (key: string) => data.get(key) ?? null,
    setItem: (key: string, value: string) => void data.set(key, String(value)),
    removeItem: (key: string) => void data.delete(key),
    clear: () => data.clear(),
  }
}

function throwingStorage(): Storage {
  const boom = () => {
    throw new Error('storage disabled')
  }
  return { length: 0, key: () => null, getItem: boom, setItem: boom, removeItem: boom, clear: boom }
}

const usable = { choice: null, hasProject: true }

describe('defaultPanelOpen', () => {
  it('stays collapsed by default: the canvas owns the first frame and the chat waits as a capsule', () => {
    expect(defaultPanelOpen(usable)).toBe(false)
  })

  it('honours a manual choice instead of forcing the default', () => {
    expect(defaultPanelOpen({ ...usable, choice: 'closed' })).toBe(false)
    expect(defaultPanelOpen({ ...usable, choice: 'open' })).toBe(true)
  })

  it('never opens the card without a project, however it was asked for', () => {
    expect(defaultPanelOpen({ choice: 'open', hasProject: false })).toBe(false)
    expect(defaultPanelOpen({ choice: null, hasProject: false })).toBe(false)
  })
})

describe('panel choice persistence', () => {
  it('round-trips the choice through sessionStorage under the studio key', () => {
    const storage = memoryStorage()
    expect(readPanelChoice(storage)).toBeNull()
    savePanelChoice('closed', storage)
    expect(storage.getItem(PANEL_CHOICE_KEY)).toBe('closed')
    expect(readPanelChoice(storage)).toBe('closed')
  })

  it('treats unknown or absent values as no choice', () => {
    expect(readPanelChoice(memoryStorage({ [PANEL_CHOICE_KEY]: 'maybe' }))).toBeNull()
    expect(readPanelChoice(null)).toBeNull()
  })

  it('reports a broken storage instead of throwing', () => {
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => undefined)
    expect(readPanelChoice(throwingStorage())).toBeNull()
    savePanelChoice('open', throwingStorage())
    expect(warn).toHaveBeenCalledTimes(2)
    warn.mockRestore()
  })
})

describe('uniqueMessages', () => {
  it('keeps one copy of identical failures and drops blank input', () => {
    const same = '当前部署不支持制片台接口'
    expect(uniqueMessages([same, same, '', null, undefined, '  '])).toEqual([same])
  })

  it('preserves the order of distinct failures and trims them', () => {
    expect(uniqueMessages([' 项目接口失败 ', '能力接口失败', '项目接口失败'])).toEqual([
      '项目接口失败',
      '能力接口失败',
    ])
  })
})
