<script setup lang="ts">
/** Script / scenes / shots: the structural skeleton. Every generation hangs off a shot. */
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { useStudioStore } from '../store'

const { t } = useI18n()
const store = useStudioStore()
const project = computed(() => store.project)

const totalDuration = computed(() =>
  (project.value?.shots || []).reduce((sum, shot) => sum + (shot.stage.durationSec || 0), 0),
)

function setBrief(field: 'logline' | 'style', value: string) {
  if (!project.value) return
  project.value.brief[field] = value
  store.markDirty()
}
</script>

<template>
  <section class="script" data-testid="studio-script">
    <header class="script__head">
      <div>
        <h2 class="script__title">{{ t('studio.script.title') }}</h2>
        <p class="script__sub">
          {{ t('studio.script.meta', {
            scenes: project?.scenes.length || 0,
            shots: project?.shots.length || 0,
            duration: totalDuration,
          }) }}
        </p>
      </div>
      <button class="mini" type="button" data-testid="studio-add-scene" @click="store.addScene()">
        {{ t('studio.script.addScene') }}
      </button>
    </header>

    <div class="script__body">
      <div v-for="scene in project?.scenes || []" :key="scene.id" class="scene">
        <div class="scene__head">
          <span class="scene__index">SC {{ scene.index }}</span>
          <input
            v-model="scene.slug"
            class="scene__slug"
            :placeholder="t('studio.script.sceneSlugPlaceholder')"
            @input="store.markDirty()"
          />
          <button class="mini mini--ghost" type="button" @click="store.addShot(scene.id)">
            {{ t('studio.script.addShot') }}
          </button>
        </div>
        <input
          v-model="scene.synopsis"
          class="scene__synopsis"
          :placeholder="t('studio.script.sceneSynopsisPlaceholder')"
          @input="store.markDirty()"
        />
        <ul class="shots">
          <li
            v-for="shotId in scene.shotIds"
            :key="shotId"
            class="shot-row"
            :class="{ 'is-active': shotId === store.selectedShotId }"
            @click="store.selectedShotId = shotId"
          >
            <span class="shot-row__index">S{{ project?.shots.find(s => s.id === shotId)?.index }}</span>
            <span class="shot-row__title">
              {{ project?.shots.find(s => s.id === shotId)?.title || t('studio.script.shotFallback') }}
            </span>
            <span class="shot-row__board">
              <template v-if="project?.shots.find(s => s.id === shotId)?.storyboard">
                {{ project?.shots.find(s => s.id === shotId)?.storyboard?.shot_size }}
                · {{ project?.shots.find(s => s.id === shotId)?.storyboard?.lens_mm_ff }}mm
                · {{ project?.shots.find(s => s.id === shotId)?.durationSec }}s
              </template>
            </span>
            <span class="shot-row__status" :class="`s--${project?.shots.find(s => s.id === shotId)?.status}`">
              {{ project?.shots.find(s => s.id === shotId)?.status }}
            </span>
          </li>
        </ul>
      </div>
    </div>

    <footer class="script__foot">
      <label class="brief-row">
        <span>{{ t('studio.script.loglineLabel') }}</span>
        <input
          :value="project?.brief.logline || ''"
          :placeholder="t('studio.script.loglinePlaceholder')"
          @input="setBrief('logline', ($event.target as HTMLInputElement).value)"
        />
      </label>
      <label class="brief-row">
        <span>{{ t('studio.script.styleLabel') }}</span>
        <input
          :value="project?.brief.style || ''"
          :placeholder="t('studio.script.stylePlaceholder')"
          @input="setBrief('style', ($event.target as HTMLInputElement).value)"
        />
      </label>
    </footer>
  </section>
</template>

<style scoped>
.script {
  display: flex;
  flex-direction: column;
  min-height: 0;
  border: 1px solid var(--border);
  border-radius: var(--radius-lg);
  background: var(--bg-surface);
  overflow: hidden;
}
.script__head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  padding: var(--sp-3) var(--sp-3);
  border-bottom: 1px solid var(--border);
}
.script__title {
  margin: 0;
  font-size: 13px;
  letter-spacing: 0.04em;
}
.script__sub {
  margin: 2px 0 0;
  font-size: 11px;
  color: var(--text-dim);
  font-variant-numeric: tabular-nums;
}
.script__body {
  flex: 1;
  min-height: 0;
  overflow: auto;
  padding: var(--sp-2);
  display: flex;
  flex-direction: column;
  gap: var(--sp-3);
}
.scene {
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  padding: var(--sp-2);
  background: var(--bg-elevated);
}
.scene__head {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
}
.scene__index {
  font-size: 11px;
  font-weight: 700;
  color: var(--accent);
  letter-spacing: 0.06em;
}
.scene__slug {
  flex: 1;
  min-width: 0;
  background: transparent;
  border: 1px solid transparent;
  color: var(--text);
  font-size: 12px;
  padding: 2px 4px;
  border-radius: var(--radius-sm);
}
.scene__slug:hover,
.scene__slug:focus {
  border-color: var(--border);
  outline: none;
}
.scene__synopsis {
  width: 100%;
  margin-top: var(--sp-1);
  background: transparent;
  border: 1px solid transparent;
  color: var(--text-muted);
  font-size: 11px;
  padding: 2px 4px;
  border-radius: var(--radius-sm);
}
.scene__synopsis:hover,
.scene__synopsis:focus {
  border-color: var(--border);
  outline: none;
}
.shots {
  list-style: none;
  margin: var(--sp-2) 0 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: 2px;
}
.shot-row {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  padding: var(--sp-2) var(--sp-2);
  border-radius: var(--radius-sm);
  cursor: pointer;
  font-size: 12px;
}
.shot-row:hover {
  background: var(--bg-hover);
}
.shot-row.is-active {
  background: color-mix(in srgb, var(--accent) 14%, transparent);
  box-shadow: inset 2px 0 0 var(--accent);
}
.shot-row__index {
  font-variant-numeric: tabular-nums;
  font-weight: 700;
  color: var(--accent);
  font-size: 11px;
}
.shot-row__title {
  flex: 1;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.shot-row__status {
  font-size: 11px;
  color: var(--text-dim);
  letter-spacing: 0.02em;
}
.shot-row__board {
  font-size: 11px;
  color: var(--text-dim);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}
.s--generated { color: var(--ok); }
.s--generating { color: var(--accent); }
.s--failed { color: var(--danger); }
.s--prompted { color: var(--warn); }
.mini {
  padding: 3px 8px;
  font-size: 11px;
  color: var(--text-muted);
  background: var(--bg-elevated);
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  cursor: pointer;
}
.mini:hover {
  color: var(--text);
  background: var(--bg-hover);
}
.mini--ghost {
  background: transparent;
}
.script__foot {
  border-top: 1px solid var(--border);
  padding: var(--sp-2) var(--sp-3);
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
}
.brief-row {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  font-size: 11px;
  color: var(--text-dim);
}
.brief-row input {
  flex: 1;
  min-width: 0;
  background: var(--bg-elevated);
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-sm);
  padding: var(--sp-1) var(--sp-2);
  color: var(--text);
  font-size: 11px;
}
</style>
