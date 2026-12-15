<script setup lang="ts">
/**
 * Virtual stage: camera height, focal length, light direction, blocking and DOF as a
 * structured adjustable panel.
 *
 * Every edit goes into `shot.stage`; the prompt is compiled from those numbers by
 * `compilePrompt` (never hand-written prose). Panel = parameters, prompt = projection.
 */
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import ParamSlider from './ParamSlider.vue'
import { useStudioStore } from '../store'
import { projectStageMap } from '../stageMap'
import {
  STAGE_RANGES,
  compilePrompt,
  stageSourceSummary,
  type BlockingPosition,
  type Facing,
  type StageParams,
} from '../model'

const dofLabelKeys: Record<StageParams['dof'], string> = {
  deep: 'studio.stage.optDofDeep',
  medium: 'studio.stage.optDofMedium',
  shallow: 'studio.stage.optDofShallow',
}
const moveLabelKeys: Record<StageParams['cameraMove'], string> = {
  static: 'studio.stage.optStatic',
  push_in: 'studio.stage.optPushIn',
  pull_out: 'studio.stage.optPullOut',
  pan: 'studio.stage.optPan',
  tilt: 'studio.stage.optTilt',
  orbit: 'studio.stage.optOrbit',
  handheld: 'studio.stage.optHandheld',
}

const { t } = useI18n()
const store = useStudioStore()
const shot = computed(() => store.selectedShot)
const stage = computed(() => shot.value?.stage || null)
const stageMap = computed(() => (stage.value ? projectStageMap(stage.value) : null))
const sources = computed(() => (shot.value ? stageSourceSummary(shot.value) : null))
const floor = computed(
  () => (store.project?.spec?.floorProjection || {}) as Record<string, unknown>,
)

function set(key: string, value: unknown) {
  if (!shot.value) return
  store.patchStage(shot.value.id, { [key]: value })
}

function num(key: keyof typeof STAGE_RANGES) {
  return STAGE_RANGES[key]
}

function addBlocking() {
  if (!stage.value) return
  set('blocking', [
    ...stage.value.blocking,
    { actor: 'lead', position: 'center', facing: 'away', distanceM: 1.5, action: '' },
  ])
}

function updateBlocking(index: number, patch: Record<string, unknown>) {
  if (!stage.value) return
  const list = stage.value.blocking.map((item, i) => (i === index ? { ...item, ...patch } : item))
  set('blocking', list)
}

function removeBlocking(index: number) {
  if (!stage.value) return
  set('blocking', stage.value.blocking.filter((_, i) => i !== index))
}

function listToText(value: string[] | undefined): string {
  return (value || []).join(', ')
}

function textToList(value: string): string[] {
  return value
    .split(',')
    .map(item => item.trim())
    .filter(Boolean)
}

/** Write-back preview: shows which sentence the parameter just changed produces. */
const previewBits = computed(() => {
  if (!store.project || !shot.value) return []
  return compilePrompt(store.project, shot.value, shot.value.stage).blocks.slice(0, 3)
})
</script>

<template>
  <div v-if="stage && shot" class="stage-panel" data-testid="studio-stage">
    <figure v-if="stageMap" class="stage-map" data-testid="studio-stage-map">
      <figcaption>
        <span>{{ t('studio.stage.map.title') }}</span>
        <span class="stage-map__boundary" data-testid="studio-stage-map-boundary">
          {{ t('studio.stage.map.boundary') }}
        </span>
      </figcaption>
      <svg
        class="stage-map__svg"
        viewBox="0 0 400 220"
        role="img"
        :aria-label="t('studio.stage.map.title')"
      >
        <defs>
          <marker id="stage-camera-arrow" markerWidth="6" markerHeight="6" refX="5" refY="3" orient="auto">
            <path d="M 0 0 L 6 3 L 0 6 Z" class="stage-map__arrowhead" />
          </marker>
        </defs>
        <rect x="1" y="1" width="398" height="218" rx="8" class="stage-map__floor" />
        <line
          x1="200"
          y1="12"
          x2="200"
          y2="208"
          class="stage-map__guide"
        />
        <line
          :x1="stageMap.camera.x * 400"
          :y1="stageMap.camera.y * 220"
          :x2="stageMap.subject.x * 400"
          :y2="stageMap.subject.y * 220"
          class="stage-map__camera-line"
          marker-end="url(#stage-camera-arrow)"
        />
        <line
          :x1="stageMap.keyLight.x * 400"
          :y1="stageMap.keyLight.y * 220"
          :x2="stageMap.subject.x * 400"
          :y2="stageMap.subject.y * 220"
          class="stage-map__light-line"
        />
        <circle
          :cx="stageMap.keyLight.x * 400"
          :cy="stageMap.keyLight.y * 220"
          r="7"
          class="stage-map__light"
        />
        <g
          data-stage-map-camera-shape
          :transform="`translate(${stageMap.camera.x * 400} ${stageMap.camera.y * 220})`"
        >
          <path d="M -9 -7 L 9 -7 L 7 7 L -7 7 Z" class="stage-map__camera" />
          <path d="M -4 -11 L 4 -11 L 4 -7 L -4 -7 Z" class="stage-map__camera" />
        </g>
        <g
          v-for="item in stageMap.blocking"
          :key="item.id"
          :data-stage-map-blocking="item.id"
          :transform="`translate(${item.x * 400} ${item.y * 220})`"
        >
          <circle r="9" class="stage-map__actor" />
          <path d="M 0 0 L 0 -15" :transform="`rotate(${item.facingAngle})`" class="stage-map__facing" />
          <text y="24" text-anchor="middle" class="stage-map__label">
            {{ stage.blocking[Number(item.id.split(':')[1])]?.actor || t('studio.stage.map.blocking') }}
          </text>
        </g>
        <g :transform="`translate(${stageMap.subject.x * 400} ${stageMap.subject.y * 220})`">
          <circle r="12" class="stage-map__subject" />
          <circle r="3" class="stage-map__subject-core" />
        </g>
      </svg>
      <div class="stage-map__legend">
        <span data-stage-map-camera>{{ t('studio.stage.map.camera') }} · {{ stageMap.camera.label }} · {{ t(dofLabelKeys[stage.dof]) }} · {{ t(moveLabelKeys[stage.cameraMove]) }}</span>
        <span>{{ t('studio.stage.map.keyLight') }} · {{ stageMap.keyLight.label }}</span>
        <span v-if="!stageMap.blocking.length">{{ t('studio.stage.map.empty') }}</span>
      </div>
    </figure>

    <div v-if="sources" class="src">
      <span class="src__chip">{{ t('studio.stage.paramSources') }}</span>
      <span>{{ t('studio.stage.sourceSpec', { count: sources.spec }) }}</span>
      <span>{{ t('studio.stage.sourceInferred', { count: sources.inferred }) }}</span>
      <span>{{ t('studio.stage.sourceDefault', { count: sources.fallback }) }}</span>
      <span v-if="shot.specRef?.lockId" class="src__lock">
        {{ t('studio.stage.lock', { id: shot.specRef.lockId.slice(0, 12) }) }}
      </span>
    </div>

    <details v-if="Object.keys(floor).length" class="floor">
      <summary>{{ t('studio.stage.floorProjection') }}</summary>
      <p v-if="floor.location" class="floor__row">
        <span>{{ t('studio.stage.location') }}</span>{{ floor.location }}
      </p>
      <p v-if="floor.time_of_day" class="floor__row">
        <span>{{ t('studio.stage.time') }}</span>{{ floor.time_of_day }}
      </p>
      <p v-if="floor.weather" class="floor__row">
        <span>{{ t('studio.stage.weather') }}</span>{{ floor.weather }}
      </p>
      <p v-if="floor.cast" class="floor__row">
        <span>{{ t('studio.stage.cast') }}</span>{{ JSON.stringify(floor.cast) }}
      </p>
      <p v-if="floor.audio_post" class="floor__row">
        <span>{{ t('studio.stage.audioPost') }}</span>{{ (floor.audio_post as string[]).join(' · ') }}
      </p>
      <p v-if="floor.continuity" class="floor__row">
        <span>{{ t('studio.stage.continuity') }}</span>{{ (floor.continuity as string[]).join(' · ') }}
      </p>
    </details>

    <div class="group">
      <h3 class="group__title">{{ t('studio.stage.camera') }}</h3>
      <ParamSlider
        :label="t('studio.stage.height')"
        :model-value="stage.cameraHeightM"
        :min="num('cameraHeightM')[0]"
        :max="num('cameraHeightM')[1]"
        :step="0.05"
        unit="m"
        :hint="
          stage.cameraHeightM <= 1
            ? t('studio.stage.hintLowAngle')
            : stage.cameraHeightM >= 2
              ? t('studio.stage.hintHighAngle')
              : t('studio.stage.hintEyeLevel')
        "
        @update:model-value="value => set('cameraHeightM', value)"
      />
      <ParamSlider
        :label="t('studio.stage.distance')"
        :model-value="stage.cameraDistanceM"
        :min="num('cameraDistanceM')[0]"
        :max="num('cameraDistanceM')[1]"
        :step="0.05"
        unit="m"
        @update:model-value="value => set('cameraDistanceM', value)"
      />
      <ParamSlider
        :label="t('studio.stage.pitch')"
        :model-value="stage.cameraPitchDeg"
        :min="num('cameraPitchDeg')[0]"
        :max="num('cameraPitchDeg')[1]"
        :step="1"
        unit="°"
        @update:model-value="value => set('cameraPitchDeg', value)"
      />
      <ParamSlider
        :label="t('studio.stage.yaw')"
        :model-value="stage.cameraYawDeg"
        :min="num('cameraYawDeg')[0]"
        :max="num('cameraYawDeg')[1]"
        :step="5"
        unit="°"
        @update:model-value="value => set('cameraYawDeg', value)"
      />
      <label class="row">
        <span>{{ t('studio.stage.move') }}</span>
        <select :value="stage.cameraMove" @change="set('cameraMove', ($event.target as HTMLSelectElement).value)">
          <option value="static">{{ t('studio.stage.optStatic') }}</option>
          <option value="push_in">{{ t('studio.stage.optPushIn') }}</option>
          <option value="pull_out">{{ t('studio.stage.optPullOut') }}</option>
          <option value="pan">{{ t('studio.stage.optPan') }}</option>
          <option value="tilt">{{ t('studio.stage.optTilt') }}</option>
          <option value="orbit">{{ t('studio.stage.optOrbit') }}</option>
          <option value="handheld">{{ t('studio.stage.optHandheld') }}</option>
        </select>
      </label>
      <ParamSlider
        :label="t('studio.stage.moveIntensity')"
        :model-value="stage.moveIntensity"
        :min="0"
        :max="1"
        :step="0.05"
        @update:model-value="value => set('moveIntensity', value)"
      />
    </div>

    <div class="group">
      <h3 class="group__title">{{ t('studio.stage.lensDof') }}</h3>
      <ParamSlider
        :label="t('studio.stage.focalLength')"
        :model-value="stage.focalLengthMm"
        :min="num('focalLengthMm')[0]"
        :max="num('focalLengthMm')[1]"
        :step="1"
        unit="mm"
        @update:model-value="value => set('focalLengthMm', value)"
      />
      <ParamSlider
        :label="t('studio.stage.aperture')"
        :model-value="stage.apertureF"
        :min="num('apertureF')[0]"
        :max="num('apertureF')[1]"
        :step="0.1"
        unit="f"
        @update:model-value="value => set('apertureF', value)"
      />
      <label class="row">
        <span>{{ t('studio.stage.dof') }}</span>
        <select :value="stage.dof" @change="set('dof', ($event.target as HTMLSelectElement).value)">
          <option value="deep">{{ t('studio.stage.optDofDeep') }}</option>
          <option value="medium">{{ t('studio.stage.optDofMedium') }}</option>
          <option value="shallow">{{ t('studio.stage.optDofShallow') }}</option>
        </select>
      </label>
      <label class="row">
        <span>{{ t('studio.stage.focus') }}</span>
        <select :value="stage.focusTarget" @change="set('focusTarget', ($event.target as HTMLSelectElement).value)">
          <option value="eyes">{{ t('studio.stage.optEyes') }}</option>
          <option value="hands">{{ t('studio.stage.optHands') }}</option>
          <option value="object">{{ t('studio.stage.optForeground') }}</option>
          <option value="background">{{ t('studio.stage.optBackground') }}</option>
        </select>
      </label>
    </div>

    <div class="group">
      <h3 class="group__title">{{ t('studio.stage.lighting') }}</h3>
      <ParamSlider
        :label="t('studio.stage.keyAzimuth')"
        :model-value="stage.keyAzimuthDeg"
        :min="num('keyAzimuthDeg')[0]"
        :max="num('keyAzimuthDeg')[1]"
        :step="5"
        unit="°"
        :hint="t('studio.stage.hintKeyAzimuth')"
        @update:model-value="value => set('keyAzimuthDeg', value)"
      />
      <ParamSlider
        :label="t('studio.stage.keyElevation')"
        :model-value="stage.keyElevationDeg"
        :min="num('keyElevationDeg')[0]"
        :max="num('keyElevationDeg')[1]"
        :step="1"
        unit="°"
        @update:model-value="value => set('keyElevationDeg', value)"
      />
      <ParamSlider
        :label="t('studio.stage.ratio')"
        :model-value="stage.fillStops"
        :min="num('fillStops')[0]"
        :max="num('fillStops')[1]"
        :step="0.5"
        unit="stops"
        :hint="t('studio.stage.hintStopRatio', { ratio: Math.pow(2, stage.fillStops).toFixed(1) })"
        @update:model-value="value => set('fillStops', value)"
      />
      <ParamSlider
        :label="t('studio.stage.colorTemp')"
        :model-value="stage.keyColorK"
        :min="num('keyColorK')[0]"
        :max="num('keyColorK')[1]"
        :step="50"
        unit="K"
        @update:model-value="value => set('keyColorK', value)"
      />
      <label class="row">
        <span>{{ t('studio.stage.quality') }}</span>
        <select :value="stage.keyHardness" @change="set('keyHardness', ($event.target as HTMLSelectElement).value)">
          <option value="soft">{{ t('studio.stage.optQualitySoft') }}</option>
          <option value="medium">{{ t('studio.stage.optQualityMedium') }}</option>
          <option value="hard">{{ t('studio.stage.optQualityHard') }}</option>
        </select>
      </label>
      <label class="row">
        <span>{{ t('studio.stage.practicals') }}</span>
        <input
          :value="listToText(stage.practicalLights)"
          :placeholder="t('studio.stage.practicalsPlaceholder')"
          @change="set('practicalLights', textToList(($event.target as HTMLInputElement).value))"
        />
      </label>
      <label class="row">
        <span>{{ t('studio.stage.atmosphere') }}</span>
        <input
          :value="stage.atmosphere"
          :placeholder="t('studio.stage.atmospherePlaceholder')"
          @input="set('atmosphere', ($event.target as HTMLInputElement).value)"
        />
      </label>
    </div>

    <div class="group">
      <h3 class="group__title">{{ t('studio.stage.blocking') }}</h3>
      <div v-for="(item, index) in stage.blocking" :key="index" class="blocking">
        <div class="blocking__row">
          <input
            class="blocking__actor"
            :value="item.actor"
            :placeholder="t('studio.stage.subjectPlaceholder')"
            @input="updateBlocking(index, { actor: ($event.target as HTMLInputElement).value })"
          />
          <select
            :value="item.position"
            @change="updateBlocking(index, { position: ($event.target as HTMLSelectElement).value as BlockingPosition })"
          >
            <option value="left_third">{{ t('studio.stage.optLeftThird') }}</option>
            <option value="center">{{ t('studio.stage.optCenter') }}</option>
            <option value="right_third">{{ t('studio.stage.optRightThird') }}</option>
          </select>
          <select
            :value="item.facing"
            @change="updateBlocking(index, { facing: ($event.target as HTMLSelectElement).value as Facing })"
          >
            <option value="away">{{ t('studio.stage.optAway') }}</option>
            <option value="three_quarter">{{ t('studio.stage.optThreeQuarter') }}</option>
            <option value="toward">{{ t('studio.stage.optToward') }}</option>
          </select>
          <input
            class="blocking__dist"
            :class="{
              'is-invalid':
                item.distanceM < num('blockingDistanceM')[0] ||
                item.distanceM > num('blockingDistanceM')[1],
            }"
            type="number"
            step="0.1"
            :min="num('blockingDistanceM')[0]"
            :max="num('blockingDistanceM')[1]"
            :value="item.distanceM"
            @input="updateBlocking(index, { distanceM: Number(($event.target as HTMLInputElement).value) })"
          />
          <button class="mini" type="button" @click="removeBlocking(index)">×</button>
        </div>
        <input
          class="blocking__action"
          :value="item.action || ''"
          :placeholder="t('studio.stage.blockingActionPlaceholder')"
          @input="updateBlocking(index, { action: ($event.target as HTMLInputElement).value })"
        />
      </div>
      <button class="mini" type="button" @click="addBlocking">{{ t('studio.stage.addSubject') }}</button>
    </div>

    <div class="group">
      <h3 class="group__title">{{ t('studio.stage.delivery') }}</h3>
      <ParamSlider
        :label="t('studio.stage.duration')"
        :model-value="stage.durationSec"
        :min="num('durationSec')[0]"
        :max="num('durationSec')[1]"
        :step="1"
        unit="s"
        :hint="t('studio.stage.hintDuration')"
        @update:model-value="value => set('durationSec', value)"
      />
      <ParamSlider
        :label="t('studio.stage.fps')"
        :model-value="stage.fps"
        :min="num('fps')[0]"
        :max="num('fps')[1]"
        :step="1"
        unit="fps"
        @update:model-value="value => set('fps', value)"
      />
      <ParamSlider
        :label="t('studio.stage.shutter')"
        :model-value="stage.shutterDeg"
        :min="num('shutterDeg')[0]"
        :max="num('shutterDeg')[1]"
        :step="15"
        unit="°"
        @update:model-value="value => set('shutterDeg', value)"
      />
      <label class="row">
        <span>{{ t('studio.stage.grade') }}</span>
        <input
          :value="stage.colorGrade"
          :placeholder="t('studio.stage.gradePlaceholder')"
          @input="set('colorGrade', ($event.target as HTMLInputElement).value)"
        />
      </label>
      <label class="row">
        <span>{{ t('studio.stage.negative') }}</span>
        <input
          :value="stage.negative"
          :placeholder="t('studio.stage.negativePlaceholder')"
          @input="set('negative', ($event.target as HTMLInputElement).value)"
        />
      </label>
    </div>

    <div class="preview">
      <h3 class="group__title">{{ t('studio.stage.writeBack') }}</h3>
      <p v-for="block in previewBits" :key="block.id" class="preview__line">
        <span>{{ block.label }}</span>{{ block.text }}
      </p>
    </div>
  </div>
  <p v-else class="stage-panel__empty">{{ t('studio.stage.selectShot') }}</p>
</template>

<style scoped>
.stage-panel {
  display: flex;
  flex-direction: column;
  gap: var(--sp-4);
  padding: var(--sp-3);
}
.stage-map {
  margin: 0;
  padding: var(--sp-2);
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: var(--bg-elevated);
}
.stage-map figcaption {
  display: flex;
  flex-wrap: wrap;
  justify-content: space-between;
  gap: var(--sp-1) var(--sp-2);
  color: var(--text-dim);
  font-size: 11px;
}
.stage-map__boundary {
  color: var(--accent);
}
.stage-map__svg {
  width: 100%;
  height: auto;
}
.stage-map__floor {
  fill: color-mix(in srgb, var(--text) 3%, transparent);
  stroke: var(--border);
}
.stage-map__guide {
  stroke: var(--border);
  stroke-dasharray: 4 5;
}
.stage-map__camera-line {
  fill: none;
  stroke: var(--accent);
  stroke-width: 1.5;
}
.stage-map__arrowhead {
  fill: var(--accent);
}
.stage-map__light-line {
  stroke: var(--warn);
  stroke-width: 1.5;
  stroke-dasharray: 3 4;
}
.stage-map__light {
  fill: color-mix(in srgb, var(--warn) 25%, var(--bg-surface));
  stroke: var(--warn);
}
.stage-map__camera {
  fill: color-mix(in srgb, var(--accent) 20%, var(--bg-surface));
  stroke: var(--accent);
}
.stage-map__actor {
  fill: var(--bg-surface);
  stroke: var(--text-muted);
}
.stage-map__facing {
  fill: none;
  stroke: var(--text-muted);
  stroke-width: 2;
}
.stage-map__subject {
  fill: color-mix(in srgb, var(--accent) 18%, var(--bg-surface));
  stroke: var(--accent);
  stroke-width: 2;
}
.stage-map__subject-core {
  fill: var(--accent);
}
.stage-map__label {
  fill: var(--text-muted);
  font-size: 11px;
}
.stage-map__legend {
  display: flex;
  flex-direction: column;
  gap: 3px;
  color: var(--text-muted);
  font-family: ui-monospace, monospace;
  font-size: 11px;
}
.src {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: var(--sp-2);
  font-size: 11px;
  color: var(--text-dim);
  padding: var(--sp-1) var(--sp-2);
  border-radius: var(--radius-sm);
  background: color-mix(in srgb, var(--text) 5%, transparent);
}
.src__chip {
  color: var(--accent);
  letter-spacing: 0.04em;
}
.src__lock {
  margin-left: auto;
  font-family: ui-monospace, monospace;
}
.floor {
  font-size: 11px;
  color: var(--text-muted);
  padding: var(--sp-2) var(--sp-3);
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
}
.floor summary {
  cursor: pointer;
  color: var(--text-dim);
}
.floor__row {
  display: grid;
  grid-template-columns: 62px 1fr;
  gap: var(--sp-2);
  margin: var(--sp-1) 0 0;
}
.floor__row span {
  color: var(--text-dim);
}
.group {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  padding-bottom: var(--sp-3);
  border-bottom: 1px dashed var(--border);
}
.group:last-of-type {
  border-bottom: none;
}
.group__title {
  margin: 0;
  font-size: 11px;
  letter-spacing: 0.08em;
  text-transform: uppercase;
  color: var(--text-dim);
}
.row {
  display: grid;
  grid-template-columns: 82px 1fr;
  align-items: center;
  gap: var(--sp-2);
  font-size: 11px;
  color: var(--text-muted);
}
.row select,
.row input {
  width: 100%;
  background: var(--bg-elevated);
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-sm);
  color: var(--text);
  font-size: 11px;
  padding: var(--sp-1) var(--sp-2);
}
.blocking {
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
  padding: var(--sp-2);
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: var(--bg-elevated);
}
.blocking__row {
  display: grid;
  grid-template-columns: 1fr 76px 88px 58px 24px;
  gap: var(--sp-1);
}
.blocking__row input,
.blocking__row select,
.blocking__action {
  background: var(--bg-surface);
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-sm);
  color: var(--text);
  font-size: 11px;
  padding: 3px 5px;
}
.blocking__action {
  width: 100%;
}
/* 与 ParamSlider 同纪律：越界标红不夹值，落盘归一化时才夹到量程。 */
.blocking__dist.is-invalid {
  color: var(--danger);
  border-color: var(--danger);
}
.mini {
  padding: 2px 7px;
  font-size: 11px;
  color: var(--text-muted);
  background: var(--bg-surface);
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  cursor: pointer;
  align-self: flex-start;
}
.mini:hover {
  color: var(--text);
}
.preview {
  display: flex;
  flex-direction: column;
  gap: 4px;
  padding: 8px;
  border-radius: var(--radius-sm);
  background: color-mix(in srgb, var(--accent) 7%, transparent);
}
.preview__line {
  margin: 0;
  font-size: 11px;
  line-height: 1.5;
  color: var(--text-muted);
}
.preview__line span {
  display: inline-block;
  min-width: 70px;
  margin-right: 6px;
  color: var(--accent);
}
.stage-panel__empty {
  padding: 24px;
  color: var(--text-dim);
  font-size: 12px;
}
</style>
