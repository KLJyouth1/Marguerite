import type { BlockingPosition, Facing, StageParams } from './model'

export interface StageMapProjection {
  subject: { x: number; y: number; facingAngle: number }
  camera: { x: number; y: number; label: string }
  keyLight: { x: number; y: number; label: string }
  blocking: Array<{ id: string; x: number; y: number; facingAngle: number; distanceM: number }>
}

const framingX: Record<BlockingPosition, number> = {
  left_third: 0.28,
  center: 0.5,
  right_third: 0.72,
}
const facingAngle: Record<Facing, number> = {
  toward: 0,
  three_quarter: -45,
  away: 180,
}

function finite(value: number, fallback: number): number {
  return Number.isFinite(value) ? value : fallback
}

function unit(value: number): number {
  return Math.min(1, Math.max(0, value))
}

export function projectStageMap(stage: StageParams): StageMapProjection {
  const subjectPosition = stage.blocking[0]?.position || 'center'
  const subjectFacing = stage.blocking[0]?.facing || 'toward'
  const subject = { x: framingX[subjectPosition], y: 0.5, facingAngle: facingAngle[subjectFacing] }
  const distance = unit(finite(stage.cameraDistanceM, 2.2) / 12)
  const yaw = (finite(stage.cameraYawDeg, 0) * Math.PI) / 180
  const desiredCameraOffset = 0.14 + distance * 0.3
  const yawSin = Math.sin(yaw)
  const yawCos = Math.cos(yaw)
  const xLimit = yawSin === 0 ? Infinity : (yawSin > 0 ? 1 - subject.x : subject.x) / Math.abs(yawSin)
  const yLimit = yawCos === 0 ? Infinity : (yawCos > 0 ? 1 - subject.y : subject.y) / Math.abs(yawCos)
  const cameraOffset = Math.min(0.44, xLimit, yLimit) * unit(desiredCameraOffset / 0.44)
  const camera = {
    x: unit(subject.x + yawSin * cameraOffset),
    y: unit(subject.y + yawCos * cameraOffset),
    label: `${finite(stage.cameraHeightM, 1.5).toFixed(1)}m · ${finite(stage.cameraDistanceM, 2.2).toFixed(1)}m · ${finite(stage.focalLengthMm, 50)}mm · f/${finite(stage.apertureF, 2.8)}`,
  }

  const azimuth = (finite(stage.keyAzimuthDeg, 0) * Math.PI) / 180
  const elevation = unit(finite(stage.keyElevationDeg, 0) / 90)
  const lightRadius = 0.3 - elevation * 0.18
  const keyLight = {
    x: unit(subject.x + Math.sin(azimuth) * lightRadius),
    y: unit(subject.y - Math.cos(azimuth) * lightRadius),
    label: `${finite(stage.keyAzimuthDeg, 0)}° · ${finite(stage.keyElevationDeg, 0)}°`,
  }

  return {
    subject,
    camera,
    keyLight,
    blocking: stage.blocking.map((item, index) => ({
      id: `blocking:${index}`,
      x: framingX[item.position],
      y: unit(subject.y + unit(finite(item.distanceM, 1.5) / 12) * 0.36),
      facingAngle: facingAngle[item.facing],
      distanceM: item.distanceM,
    })),
  }
}
