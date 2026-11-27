import { describe, expect, it } from 'vitest'
import { defaultStage } from './model'
import { projectStageMap } from './stageMap'

describe('projectStageMap', () => {
  it('maps framing thirds and facing directions to normalized coordinates', () => {
    const stage = defaultStage()
    stage.blocking = [
      { actor: 'left', position: 'left_third', facing: 'away', distanceM: 2 },
      { actor: 'middle', position: 'center', facing: 'three_quarter', distanceM: 2 },
      { actor: 'right', position: 'right_third', facing: 'toward', distanceM: 2 },
    ]

    const map = projectStageMap(stage)

    expect(map.subject).toMatchObject({ x: 0.28, y: 0.5, facingAngle: 180 })
    expect(map.blocking.map(item => item.x)).toEqual([0.28, 0.5, 0.72])
    expect(map.blocking.map(item => item.facingAngle)).toEqual([180, -45, 0])
    expect(map.blocking[0].distanceM).toBe(2)
  })

  it('moves the camera with distance and applies yaw around the subject', () => {
    const stage = defaultStage()
    const base = projectStageMap(stage)
    const near = projectStageMap({ ...stage, cameraDistanceM: 1 })
    const far = projectStageMap({ ...stage, cameraDistanceM: 4 })
    const yawed = projectStageMap({ ...stage, cameraYawDeg: 45 })

    expect(far.camera.y).toBeGreaterThan(near.camera.y)
    expect(yawed.camera.x).toBeGreaterThan(base.camera.x)
    expect(yawed.camera.y).not.toBe(base.camera.y)
  })

  it('keeps camera distance visible at an edge framing and side yaw', () => {
    const stage = defaultStage()
    stage.blocking = [{ actor: 'lead', position: 'left_third', facing: 'toward', distanceM: 2 }]
    const near = projectStageMap({ ...stage, cameraDistanceM: 6, cameraYawDeg: -90 })
    const far = projectStageMap({ ...stage, cameraDistanceM: 12, cameraYawDeg: -90 })

    expect(far.camera.x).toBeLessThan(near.camera.x)
    expect(far.camera.x).toBeGreaterThanOrEqual(0)
    expect(near.camera.y).toBeCloseTo(far.camera.y)
  })

  it('places the key light from azimuth and elevation', () => {
    const stage = defaultStage()
    const low = projectStageMap({ ...stage, keyAzimuthDeg: 0, keyElevationDeg: 0 })
    const high = projectStageMap({ ...stage, keyAzimuthDeg: 0, keyElevationDeg: 90 })
    const right = projectStageMap({ ...stage, keyAzimuthDeg: 90, keyElevationDeg: 0 })

    expect(low.keyLight.x).toBeCloseTo(low.subject.x)
    expect(low.keyLight.y).toBeLessThan(low.subject.y)
    expect(Math.hypot(high.keyLight.x - high.subject.x, high.keyLight.y - high.subject.y)).toBeLessThan(
      Math.hypot(low.keyLight.x - low.subject.x, low.keyLight.y - low.subject.y),
    )
    expect(right.keyLight.x).toBeGreaterThan(right.subject.x)
  })

  it('keeps projected points bounded and blocking distance ordered', () => {
    const stage = defaultStage()
    stage.blocking = [
      { actor: 'near', position: 'left_third', facing: 'toward', distanceM: 0.1 },
      { actor: 'far', position: 'right_third', facing: 'away', distanceM: 12 },
    ]
    const map = projectStageMap({ ...stage, cameraDistanceM: 12, cameraYawDeg: 180, keyAzimuthDeg: -180 })

    for (const point of [map.subject, map.camera, map.keyLight, ...map.blocking]) {
      expect(point.x).toBeGreaterThanOrEqual(0)
      expect(point.x).toBeLessThanOrEqual(1)
      expect(point.y).toBeGreaterThanOrEqual(0)
      expect(point.y).toBeLessThanOrEqual(1)
      expect(Number.isFinite(point.x)).toBe(true)
      expect(Number.isFinite(point.y)).toBe(true)
    }
    expect(map.blocking[0].y).toBeLessThan(map.blocking[1].y)
  })

  it('uses stable blocking ids and labels the real camera and light parameters', () => {
    const stage = defaultStage()
    stage.cameraMove = 'orbit'
    stage.blocking = [{ actor: 'lead', position: 'center', facing: 'toward', distanceM: 2 }]

    const first = projectStageMap(stage)
    const second = projectStageMap(stage)

    expect(first.blocking[0].id).toBe(second.blocking[0].id)
    expect(first.camera.label).toContain('1.5m')
    expect(first.camera.label).toContain('2.2m')
    expect(first.camera.label).toContain('50mm')
    expect(first.camera.label).toContain('f/2.8')
    expect(first.camera.label).not.toContain('medium')
    expect(first.camera.label).not.toContain('orbit')
    expect(first.keyLight.label).toContain('-40°')
    expect(first.keyLight.label).toContain('25°')
  })
})
