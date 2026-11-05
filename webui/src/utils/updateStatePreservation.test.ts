// @vitest-environment happy-dom
import { beforeEach, describe, expect, it } from 'vitest'
import {
  clearUiStateSnapshot,
  readUiStateSnapshot,
  restoreMissingUiState,
  snapshotUiState,
  UPDATE_UI_STATE_SNAPSHOT_KEY,
} from './updateStatePreservation'

describe('updateStatePreservation', () => {
  beforeEach(() => {
    localStorage.clear()
  })

  it('snapshots theme, locale, and layout preferences before installing', () => {
    localStorage.setItem('marguerite-theme', 'ink')
    localStorage.setItem('marguerite-locale', 'zh-Hans')
    localStorage.setItem('marguerite.sidebar.width.v1', '320')
    const snapshot = snapshotUiState()
    expect(snapshot.values['marguerite-theme']).toBe('ink')
    expect(snapshot.values['marguerite-locale']).toBe('zh-Hans')
    expect(snapshot.values['marguerite.sidebar.width.v1']).toBe('320')
    expect(localStorage.getItem(UPDATE_UI_STATE_SNAPSHOT_KEY)).toContain('"ink"')
  })

  it('restores only missing keys and never overwrites newer preferences', () => {
    localStorage.setItem('marguerite-theme', 'ink')
    localStorage.setItem('marguerite-locale', 'en')
    snapshotUiState()

    // 更新后用户已经把主题改成 night；语言键被清空。
    localStorage.setItem('marguerite-theme', 'night')
    localStorage.removeItem('marguerite-locale')

    const restored = restoreMissingUiState()
    expect(restored).toContain('marguerite-locale')
    expect(restored).not.toContain('marguerite-theme')
    expect(localStorage.getItem('marguerite-theme')).toBe('night')
    expect(localStorage.getItem('marguerite-locale')).toBe('en')
  })

  it('does nothing when no snapshot exists', () => {
    localStorage.setItem('marguerite-theme', 'ink')
    expect(readUiStateSnapshot()).toBeNull()
    expect(restoreMissingUiState()).toEqual([])
  })

  it('clears the snapshot after a successful update', () => {
    localStorage.setItem('marguerite-theme', 'ink')
    snapshotUiState()
    clearUiStateSnapshot()
    expect(readUiStateSnapshot()).toBeNull()
  })
})
