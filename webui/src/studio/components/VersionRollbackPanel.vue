<script setup lang="ts">
/**
 * 版本回滚入口（工单 #38 / 审计缺口 §7，前端面）。
 *
 * 后端把每次保存的提示词都**追加**成 promptVersions，并把当时的虚拟场务参数快照
 * 存进 version.params；activePromptVersionId 是整份项目 PUT 里被校验保留的字段。
 * 所以「一键回滚」是真实的可逆动作：把 activePromptVersionId 指回旧版（生成即取旧提示词），
 * 或连 stage 配置一起还原（store.rollbackShotStage）——不需要后端新增端点。
 *
 * 每条版本的历史表现取自真实数据：该版本关联的 job 数（attempts）与候选审片结论
 * （asset.review.verdict），供回滚决策参考。
 */
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { useStudioStore } from '../store'
import { promptVersionUsage } from '../model'

const { t } = useI18n()
const store = useStudioStore()
const shot = computed(() => store.selectedShot)
const project = computed(() => store.project)
const busy = ref('')

const versions = computed(() => {
  const data = project.value
  const current = shot.value
  if (!data || !current) return []
  return current.promptVersions
    .slice()
    .sort((a, b) => b.version - a.version)
    .map(version => ({
      version,
      usage: promptVersionUsage(data, version.id),
      isCurrent: version.id === current.activePromptVersionId,
    }))
})

async function activate(versionId: string) {
  const current = shot.value
  if (!current) return
  busy.value = `activate:${versionId}`
  try {
    await store.activatePromptVersion(current.id, versionId)
  } finally {
    busy.value = ''
  }
}

async function restoreStage(versionId: string) {
  const current = shot.value
  if (!current) return
  busy.value = `stage:${versionId}`
  try {
    await store.rollbackShotStage(current.id, versionId)
  } finally {
    busy.value = ''
  }
}
</script>

<template>
  <div v-if="shot" class="versions" data-testid="studio-versions">
    <header class="versions__head">
      <h3 class="versions__title">{{ t('studio.versions.title') }}</h3>
      <span class="versions__meta">{{ t('studio.prompt.versionsMeta', { count: shot.promptVersions.length }) }}</span>
    </header>
    <p class="versions__hint">{{ t('studio.versions.hint') }}</p>

    <ul v-if="versions.length" class="versions__list" data-testid="studio-versions-list">
      <li
        v-for="row in versions"
        :key="row.version.id"
        class="ver"
        :class="{ 'is-current': row.isCurrent }"
      >
        <div class="ver__top">
          <span class="ver__no">v{{ row.version.version }}</span>
          <span v-if="row.isCurrent" class="ver__cur">{{ t('studio.prompt.current') }}</span>
          <span class="ver__when">{{ row.version.compiledAt.slice(5, 16).replace('T', ' ') }}</span>
        </div>
        <p class="ver__note">{{ row.version.note || t('studio.versions.noNote') }}</p>
        <div class="ver__stats">
          <span>{{ t('studio.prompt.attempt', { count: row.usage.jobs }) }}</span>
          <span>{{ t('studio.versions.candidates', { count: row.usage.candidates }) }}</span>
          <span class="ver__verdicts">
            <span
              v-for="code in row.usage.verdicts"
              :key="code"
              class="ver__chip"
              data-testid="studio-version-verdict"
            >{{ code }}</span>
            <span v-if="!row.usage.verdicts.length" class="ver__verdicts--na">{{ t('studio.versions.noVerdict') }}</span>
          </span>
        </div>
        <pre class="ver__text">{{ row.version.text }}</pre>
        <div class="ver__actions">
          <button
            v-if="!row.isCurrent"
            class="btn btn--primary btn--sm"
            type="button"
            :disabled="busy === `activate:${row.version.id}`"
            :data-testid="`studio-version-activate-${row.version.id}`"
            @click="activate(row.version.id)"
          >
            {{ t('studio.versions.activate') }}
          </button>
          <button
            class="btn btn--ghost btn--sm"
            type="button"
            :disabled="busy === `stage:${row.version.id}` || !row.version.params"
            :data-testid="`studio-version-stage-${row.version.id}`"
            @click="restoreStage(row.version.id)"
          >
            {{ t('studio.versions.restoreStage') }}
          </button>
        </div>
      </li>
    </ul>
    <p v-else class="versions__empty" data-testid="studio-versions-empty">{{ t('studio.versions.empty') }}</p>
  </div>
  <p v-else class="versions__empty">{{ t('studio.versions.noShot') }}</p>
</template>

<style scoped>
.versions {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  padding: var(--sp-3);
  min-height: 0;
  overflow: auto;
}
.versions__head {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: var(--sp-2);
}
.versions__title {
  margin: 0;
  font-size: 13px;
}
.versions__meta {
  font-size: 11px;
  color: var(--text-dim);
}
.versions__hint {
  margin: 0;
  font-size: 11px;
  color: var(--text-muted);
  line-height: 1.6;
}
.versions__list {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
}
.ver {
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
  padding: var(--sp-2);
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-elevated);
}
.ver.is-current {
  border-color: color-mix(in srgb, var(--accent) 50%, var(--border));
}
.ver__top {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
}
.ver__no {
  font-weight: 600;
  font-size: 12px;
  color: var(--text);
}
.ver__cur {
  font-size: var(--fs-2xs);
  color: var(--accent);
}
.ver__when {
  margin-left: auto;
  font-size: var(--fs-2xs);
  color: var(--text-dim);
  font-variant-numeric: tabular-nums;
}
.ver__note {
  margin: 0;
  font-size: 11px;
  color: var(--text-muted);
}
.ver__stats {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
  font-size: var(--fs-2xs);
  color: var(--text-dim);
  font-variant-numeric: tabular-nums;
}
.ver__verdicts--na {
  color: var(--text-dim);
  font-style: italic;
}
.ver__chip {
  font-family: ui-monospace, monospace;
  padding: 1px 6px;
  border-radius: var(--radius-pill);
  border: 1px solid var(--border);
  background: var(--bg-elevated);
  color: var(--text-muted);
  font-weight: 600;
}
.ver__text {
  margin: 0;
  font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
  font-size: 11px;
  line-height: 1.5;
  color: var(--text-muted);
  white-space: pre-wrap;
  word-break: break-word;
  max-height: 72px;
  overflow: auto;
  background: color-mix(in srgb, var(--text) 4%, var(--bg-surface));
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  padding: var(--sp-2);
}
.ver__actions {
  display: flex;
  gap: var(--sp-2);
}
.versions__empty {
  padding: var(--sp-3);
  color: var(--text-dim);
  font-size: 12px;
}
</style>
