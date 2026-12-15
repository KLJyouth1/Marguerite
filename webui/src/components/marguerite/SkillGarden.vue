<!-- SkillGarden.vue — 技能花圃（Skill Garden）阶段 1 原型分区。
     桌面端主分区：三模式内嵌（ModesView 挂载，:mode 决定本模式过滤）。
     App 端只读浏览与官网公开目录页是后面的阶段，不做。
     数据：本地种子（gardenSeeds.ts，24 条，全部可追溯）+ localStorage
     （gardenStore.ts：已安装 / 评价 / 审核队列 / 方舟挂接）。
     不调任何后端接口；没有后端支撑的功能诚实标“未接通”，不做假按钮。
     i18n：模板内零硬编码中文，全部走 garden.* 键（check-i18n 的
     硬编码 CJK ratchet 拒绝新文件硬编码中文；六份语言文件须同键）。 -->
<template>
  <section class="garden" data-testid="skill-garden" :data-mode="mode">
    <header class="garden__header">
      <h2 class="garden__title">{{ t('garden.title') }}</h2>
      <p class="garden__intro">{{ t('garden.intro') }}</p>
      <p class="garden__count" role="status">
        {{ t('garden.seedCount', { count: visibleSeeds.length, total: totalSeeds }) }}
      </p>
    </header>

    <div class="garden__toolbar">
      <label class="garden__search">
        <span class="garden__search-label">{{ t('garden.searchLabel') }}</span>
        <input
          v-model="query"
          class="garden__search-input"
          type="search"
          :placeholder="t('garden.searchPlaceholder')"
          :aria-label="t('garden.searchLabel')"
          data-testid="garden-search"
        />
      </label>
      <div class="garden__chips" role="group" :aria-label="t('garden.scopeAll')">
        <button
          type="button"
          class="garden__chip"
          :class="{ 'is-active': scope === 'mode' }"
          :aria-pressed="scope === 'mode'"
          data-testid="garden-scope-mode"
          @click="scope = 'mode'"
        >
          {{ t('garden.scopeMode') }}
        </button>
        <button
          type="button"
          class="garden__chip"
          :class="{ 'is-active': scope === 'all' }"
          :aria-pressed="scope === 'all'"
          data-testid="garden-scope-all"
          @click="scope = 'all'"
        >
          {{ t('garden.scopeAll') }}
        </button>
        <button
          v-for="kind in kindFilters"
          :key="kind.id"
          type="button"
          class="garden__chip"
          :class="{ 'is-active': typeFilter === kind.id }"
          :aria-pressed="typeFilter === kind.id"
          :data-testid="`garden-type-${kind.id}`"
          @click="typeFilter = kind.id"
        >
          {{ t(kind.labelKey) }}
        </button>
      </div>
    </div>

    <!-- find-skills 式意图推荐（视觉调研 2026-12-02 图 4）：搜索词命中能力包
         intents 时置顶推荐，「说人话就能用」——数据来自 packs registry 既有 intents。 -->
    <div v-if="intentMatch" class="garden__intent" data-testid="garden-intent-match">
      <span class="garden__intent-badge">{{ t('garden.intentBadge') }}</span>
      <strong>{{ t(intentMatch.nameKey) }}</strong>
      <span class="garden__intent-desc">{{ t(intentMatch.descKey) }}</span>
    </div>

    <p v-if="!visibleSeeds.length" class="garden__empty" data-testid="garden-empty">
      {{ t('garden.empty') }}
    </p>

    <ul v-else class="garden__list">
      <li
        v-for="seed in visibleSeeds"
        :key="seed.id"
        class="garden__seed"
        data-testid="garden-seed"
        :data-seed-id="seed.id"
        :data-installed="isSeedInstalled(seed.id)"
      >
        <div class="garden__seed-head">
          <h3 class="garden__seed-name">{{ seed.name }}</h3>
          <span class="garden__badge">{{ t(kindLabelKey(seed.kind)) }}</span>
          <code class="garden__badge garden__badge--mode">{{ seed.mode }}</code>
          <span class="garden__badge garden__badge--l1">{{ t('garden.l1Passed') }}</span>
          <span class="garden__badge garden__badge--l2">{{ t('garden.l2Pending') }}</span>
        </div>
        <p class="garden__seed-desc">{{ seed.description }}</p>
        <p class="garden__trust">
          {{ t('garden.trustScore', { score: trustOf(seed).score }) }}
        </p>
        <ul class="garden__trust-parts">
          <li v-for="part in trustOf(seed).parts" :key="part.key">
            {{ t(`garden.trustPart${part.key[0].toUpperCase()}${part.key.slice(1)}`, { points: part.points }) }}
            {{ part.earned ? '+ ' + part.points : '+ 0' }}
          </li>
        </ul>
        <p class="garden__source">
          {{ t('garden.sourceLabel') }} {{ seed.source.doc }} · {{ seed.source.section }}
        </p>
        <p class="garden__version">
          {{ t('garden.versionLabel', { version: seed.version }) }} · {{ seed.publishedAt }}
        </p>
        <div class="garden__perms">
          <span class="garden__perms-title">{{ t('garden.permissionsLabel') }}</span>
          <ul>
            <li v-for="perm in seed.permissions" :key="perm.scope">
              <code>{{ perm.kind }}</code> {{ perm.scope }} — {{ perm.reason }}
            </li>
          </ul>
        </div>
        <p v-if="seed.arkVariant" class="garden__ark-note">
          {{ t('garden.arkVariantNote', { arkSkillId: seed.arkVariant.arkSkillId }) }}
          {{ t('garden.arkNoAcceptance') }}
        </p>
        <p v-if="seed.docsUrl" class="garden__docs">
          <a :href="seed.docsUrl" target="_blank" rel="noopener noreferrer">{{ t('garden.docsLink') }}</a>
        </p>
        <div class="garden__actions">
          <button
            v-if="seed.kind !== 'mcp-service'"
            type="button"
            class="garden__action"
            :data-testid="`garden-install-${seed.id}`"
            @click="toggleInstall(seed)"
          >
            {{ isSeedInstalled(seed.id) ? t('garden.uninstall') : t('garden.install') }}
          </button>
          <RouterLink
            v-if="seed.kind === 'mcp-service'"
            to="/mcp"
            class="garden__action garden__action--link"
            :data-testid="`garden-mcp-${seed.id}`"
          >
            {{ t('garden.goToMcp') }}
          </RouterLink>
          <button
            type="button"
            class="garden__action garden__action--ghost"
            :data-testid="`garden-details-${seed.id}`"
            :aria-expanded="expandedId === seed.id"
            @click="toggleDetails(seed.id)"
          >
            {{ t('garden.details') }}
          </button>
        </div>
        <p v-if="seed.kind !== 'mcp-service' && isSeedInstalled(seed.id)" class="garden__installed-note">
          {{ t('garden.installedNote') }}
        </p>

        <div v-if="expandedId === seed.id" class="garden__detail" data-testid="garden-detail">
          <section class="garden__reviews">
            <h4>{{ t('garden.details') }}</h4>
            <ul v-if="reviewsFor(seed.id).length" class="garden__review-list">
              <li v-for="review in reviewsFor(seed.id)" :key="review.at">
                {{ review.rating }} / 5 — {{ review.text || '—' }}
              </li>
            </ul>
            <p v-else class="garden__no-ratings">{{ t('garden.noRatings') }}</p>
            <div v-if="isSeedInstalled(seed.id)" class="garden__review-form">
              <label>
                <span>1–5</span>
                <select v-model.number="reviewDraft.rating" data-testid="garden-rating">
                  <option v-for="n in 5" :key="n" :value="n">{{ n }}</option>
                </select>
              </label>
              <input
                v-model="reviewDraft.text"
                type="text"
                :placeholder="t('garden.reviewPlaceholder')"
                data-testid="garden-review-text"
              />
              <button type="button" data-testid="garden-save-review" @click="saveReviewFor(seed)">
                {{ t('garden.saveReview') }}
              </button>
              <span v-if="reviewSaved" role="status">{{ t('garden.reviewSaved') }}</span>
            </div>
            <p v-else class="garden__review-needs-install">{{ t('garden.reviewNeedsInstall') }}</p>
          </section>

          <section class="garden__ark">
            <h4>{{ t('garden.arkTitle') }}</h4>
            <p>{{ t('garden.arkHint') }}</p>
            <div class="garden__ark-form">
              <input
                v-model="arkTaskInput"
                type="text"
                :placeholder="t('garden.arkTaskPlaceholder')"
                data-testid="garden-ark-task"
              />
              <button type="button" data-testid="garden-ark-attach" @click="attachArk(seed)">
                {{ t('garden.arkAttach') }}
              </button>
            </div>
            <p v-if="arkMessage" role="status">{{ arkMessage }}</p>
            <ul v-if="arkLinksFor(seed.id).length" class="garden__ark-links">
              <li v-for="link in arkLinksFor(seed.id)" :key="link.id">
                <code>{{ link.logLine }}</code>
              </li>
            </ul>
          </section>
        </div>
      </li>
    </ul>

    <section class="garden__publish" data-testid="garden-publish">
      <h3>{{ t('garden.publishTitle') }}</h3>
      <p>{{ t('garden.publishHint') }}</p>
      <p>{{ t('garden.updateDelayNote') }}</p>
      <textarea
        v-model="manifestText"
        class="garden__manifest"
        rows="8"
        :placeholder="t('garden.manifestPlaceholder')"
        data-testid="garden-manifest"
      />
      <button type="button" data-testid="garden-run-scan" @click="runScan">
        {{ t('garden.runScan') }}
      </button>
      <div v-if="scanResult" class="garden__scan" data-testid="garden-scan-result" role="status">
        <p v-if="scanResult.passed">{{ t('garden.scanPassed') }}</p>
        <p v-else>{{ t('garden.scanFailedCount', { count: scanResult.failures.length }) }}</p>
        <ul>
          <li
            v-for="check in scanResult.checks"
            :key="check.id"
            :class="{ 'is-fail': !check.passed }"
            :data-testid="`garden-check-${check.id}`"
          >
            {{ check.passed ? '✓' : '✗' }} {{ check.detail }}
          </li>
        </ul>
        <p v-if="updateAvailableAt">{{ t('garden.updateAvailableAt', { at: updateAvailableAt }) }}</p>
        <button
          type="button"
          :disabled="!scanResult.passed"
          data-testid="garden-submit-review"
          @click="submitReview"
        >
          {{ t('garden.submitReview') }}
        </button>
        <p v-if="submitMessage" role="status">{{ submitMessage }}</p>
      </div>
    </section>

    <section class="garden__queue" data-testid="garden-queue">
      <h3>{{ t('garden.queueTitle') }}</h3>
      <p>{{ t('garden.queueNote') }}</p>
      <p>{{ t('garden.trustFormula') }}</p>
      <ul v-if="reviewQueue.length" class="garden__queue-list">
        <li
          v-for="entry in reviewQueue"
          :key="entry.id"
          data-testid="garden-queue-entry"
          :data-entry-id="entry.id"
        >
          {{ entry.name }} {{ entry.version }} · {{ entry.submittedAt }} ·
          {{ t('garden.queuePending') }}
          <span v-if="entry.availableAt">
            {{ t('garden.updateAvailableAt', { at: entry.availableAt }) }}
          </span>
        </li>
      </ul>
      <p v-else>{{ t('garden.queueEmpty') }}</p>
    </section>
  </section>
</template>

<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import type { ModeId } from './tokens'
import { GARDEN_SEEDS, findGardenSeed } from './gardenSeeds'
import { CAPABILITY_PACKS } from '@/capabilities/packs/registry'
import { computeTrustScore, type GardenSeed, type GardenSeedKind } from './gardenTypes'
import { rescanGardenUpdate, scanGardenManifest, type GardenScanResult } from './gardenL1Scan'
import {
  browserGardenStorage,
  installSeed,
  loadInstalled,
  loadReviewQueue,
  loadReviewsFor,
  saveReview,
  submitToReviewQueue,
  uninstallSeed,
  type GardenReviewEntry,
} from './gardenStore'
import {
  attachGardenSkillToArk,
  loadArkLinks as loadArkLinksFromStore,
  type GardenArkLink,
} from './gardenArkLink'

const props = defineProps<{ mode: ModeId }>()

const { t } = useI18n()
const storage = browserGardenStorage()

const query = ref('')
const scope = ref<'mode' | 'all'>('mode')
const typeFilter = ref<'all' | GardenSeedKind>('all')
const expandedId = ref<string | null>(null)
const installed = ref(loadInstalled(storage))
const queue = ref<GardenReviewEntry[]>(loadReviewQueue(storage))
const arkLinks = ref<GardenArkLink[]>(loadArkLinksFromStore(storage))

const reviewDraft = ref({ rating: 5, text: '' })
const reviewSaved = ref(false)
const arkTaskInput = ref('')
const arkMessage = ref('')

const manifestText = ref('')
const scanResult = ref<GardenScanResult | null>(null)
const parsedManifest = ref<Record<string, unknown> | null>(null)
const updateAvailableAt = ref<string | null>(null)
const pendingUpdateOf = ref<string | undefined>(undefined)
const submitMessage = ref('')

const totalSeeds = GARDEN_SEEDS.length

const kindFilters: Array<{ id: 'all' | GardenSeedKind; labelKey: string }> = [
  { id: 'all', labelKey: 'garden.typeAll' },
  { id: 'template', labelKey: 'garden.typeTemplate' },
  { id: 'skill', labelKey: 'garden.typeSkill' },
  { id: 'mcp-service', labelKey: 'garden.typeMcp' },
]

function kindLabelKey(kind: GardenSeedKind): string {
  if (kind === 'template') return 'garden.typeTemplate'
  if (kind === 'skill') return 'garden.typeSkill'
  return 'garden.typeMcp'
}

function trustOf(seed: GardenSeed) {
  return computeTrustScore(seed)
}

const visibleSeeds = computed(() => {
  const q = query.value.trim().toLowerCase()
  return GARDEN_SEEDS.filter((seed) => {
    // home 是三模式共用的总区（不是第四种模式）：没有 home 专属种子，
    // 「本模式」过滤对它只会清场——所以 home 不做模式过滤（契约见
    // SkillGarden.test.ts「renders all 24 seeds on home (no mode filter)」）。
    if (scope.value === 'mode' && props.mode !== 'home' && seed.mode !== 'all' && seed.mode !== props.mode) return false
    if (typeFilter.value !== 'all' && seed.kind !== typeFilter.value) return false
    if (q && !`${seed.name} ${seed.description}`.toLowerCase().includes(q)) return false
    return true
  })
})

/** 意图→能力包推荐：搜索词与 packs intents 的 phrases/keywords 双向包含即命中。 */
const intentMatch = computed(() => {
  const q = query.value.trim().toLowerCase()
  if (q.length < 2) return null
  for (const pack of CAPABILITY_PACKS) {
    for (const intent of pack.intents ?? []) {
      const terms = [...(intent.phrases ?? []), ...(intent.keywords ?? [])]
      if (terms.some((p) => p.toLowerCase().includes(q) || q.includes(p.toLowerCase()))) return pack
    }
  }
  return null
})

const reviewQueue = computed(() => queue.value)

function isSeedInstalled(seedId: string): boolean {
  return installed.value.some((entry) => entry.seedId === seedId)
}

function toggleInstall(seed: GardenSeed): void {
  if (isSeedInstalled(seed.id)) {
    installed.value = uninstallSeed(storage, seed.id)
  } else {
    installed.value = installSeed(storage, seed.id, seed.version)
  }
  // 安装态变化后收起详情：详情区里「安装/评论」两块条件互斥，收起再展开
  // 让用户看到的是变化后的真实现状（契约：a review can only be saved after
  // install——安装后重新展开即见评论表单）。
  expandedId.value = null
}

function toggleDetails(seedId: string): void {
  expandedId.value = expandedId.value === seedId ? null : seedId
  reviewDraft.value = { rating: 5, text: '' }
  reviewSaved.value = false
  arkTaskInput.value = ''
  arkMessage.value = ''
}

function reviewsFor(seedId: string) {
  return loadReviewsFor(storage, seedId)
}

function saveReviewFor(seed: GardenSeed): void {
  const result = saveReview(storage, {
    seedId: seed.id,
    rating: reviewDraft.value.rating,
    text: reviewDraft.value.text.trim(),
    at: new Date().toISOString(),
  })
  reviewSaved.value = result.ok
  if (!result.ok) arkMessage.value = result.reason ?? ''
}

function arkLinksFor(seedId: string) {
  return arkLinks.value.filter((link) => link.seedId === seedId)
}

function attachArk(seed: GardenSeed): void {
  const result = attachGardenSkillToArk(storage, {
    seedId: seed.id,
    seedName: seed.name,
    arkTaskId: arkTaskInput.value,
  })
  if (result.ok && result.link) {
    arkLinks.value = loadArkLinksFromStore(storage)
    arkMessage.value = t('garden.arkAttached')
  } else {
    arkMessage.value = result.reason ?? ''
  }
}

function runScan(): void {
  scanResult.value = null
  parsedManifest.value = null
  updateAvailableAt.value = null
  pendingUpdateOf.value = undefined
  submitMessage.value = ''
  let parsed: unknown
  try {
    parsed = JSON.parse(manifestText.value) as unknown
  } catch {
    scanResult.value = {
      passed: false,
      checks: [{ id: 'manifest-json', passed: false, detail: t('garden.publishInvalidJson') }],
      failures: [t('garden.publishInvalidJson')],
    }
    return
  }
  parsedManifest.value = (typeof parsed === 'object' && parsed !== null ? parsed : null) as Record<
    string,
    unknown
  > | null
  const manifestId = typeof parsed === 'object' && parsed !== null ? (parsed as { id?: unknown }).id : undefined
  const existing = typeof manifestId === 'string' ? findGardenSeed(manifestId) : undefined
  if (existing) {
    const rescan = rescanGardenUpdate({
      currentVersion: existing.version,
      newManifest: parsed,
      submittedAtMs: Date.now(),
    })
    scanResult.value = rescan.scan
    pendingUpdateOf.value = existing.version
    updateAvailableAt.value = rescan.availableAtMs ? new Date(rescan.availableAtMs).toISOString() : null
  } else {
    scanResult.value = scanGardenManifest(parsed)
  }
}

function submitReview(): void {
  if (!scanResult.value?.passed || !parsedManifest.value) return
  const m = parsedManifest.value as unknown as {
    id: string
    name: string
    version: string
    kind: string
  }
  const result = submitToReviewQueue(storage, {
    manifestId: m.id,
    name: m.name,
    version: m.version,
    kind: m.kind,
    scan: scanResult.value,
    updateOf: pendingUpdateOf.value,
    availableAtMs: updateAvailableAt.value ? Date.parse(updateAvailableAt.value) : null,
  })
  if (result.ok) {
    queue.value = loadReviewQueue(storage)
    submitMessage.value = t('garden.submitOk')
  } else {
    submitMessage.value = result.reason ?? ''
  }
}

defineExpose({ visibleSeeds })
</script>

<style scoped>
.garden {
  margin-top: 20px;
  padding: 16px 18px;
  border: 1px solid var(--mode-border);
  border-radius: var(--radius-xl);
  background: var(--mode-surface);
}
.garden__title {
  margin: 0;
  font-size: var(--fs-md);
}
.garden__intro,
.garden__count {
  margin: var(--sp-2) 0 0;
  font-size: 13px;
  color: var(--mode-muted);
}
.garden__toolbar {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-3);
  align-items: center;
  margin-top: var(--sp-3);
}
.garden__search {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  font-size: 13px;
  color: var(--mode-muted);
}
.garden__search-input,
.garden__manifest,
.garden__review-form input,
.garden__ark-form input {
  border: 1px solid var(--mode-border-strong);
  border-radius: var(--radius-md);
  background: var(--mode-bg);
  color: var(--mode-ink);
  font: inherit;
  font-size: 13px;
  padding: 7px 10px;
}
.garden__chips {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
}
.garden__chip {
  border: 1px solid var(--mode-border);
  border-radius: 999px;
  background: transparent;
  color: var(--mode-ink);
  font: inherit;
  font-size: 12px;
  padding: 5px 11px;
  cursor: pointer;
}
.garden__chip.is-active {
  background: var(--mode-accent);
  border-color: var(--mode-accent);
  color: var(--mode-bg);
}
.garden__empty {
  margin: var(--sp-4) 0 0;
  color: var(--mode-muted);
  font-size: 13px;
}
/* 意图推荐条（find-skills 模式）：命中 packs intents 时置顶。 */
.garden__intent {
  margin: var(--sp-4) 0 0;
  padding: var(--sp-3) var(--sp-3);
  border: 1px solid var(--mode-border);
  border-radius: var(--radius-md);
  background: var(--mode-surface);
  display: flex;
  align-items: baseline;
  gap: var(--sp-2);
  flex-wrap: wrap;
  font-size: 13px;
  color: var(--mode-ink);
}
.garden__intent-badge {
  flex: none;
  padding: 2px 8px;
  border-radius: var(--radius-pill);
  background: var(--mode-accent);
  color: var(--mode-bg);
  font-size: 11px;
  font-weight: 700;
}
.garden__intent-desc {
  color: var(--mode-muted);
}
.garden__list {
  list-style: none;
  margin: var(--sp-4) 0 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: var(--sp-3);
}
.garden__seed {
  border: 1px solid var(--mode-border);
  border-radius: var(--radius-lg);
  padding: var(--sp-3) var(--sp-4);
  background: var(--mode-bg);
}
.garden__seed-head {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--sp-2);
}
.garden__seed-name {
  margin: 0 var(--sp-1) 0 0;
  font-size: var(--fs-md);
}
.garden__badge {
  border: 1px solid var(--mode-border);
  border-radius: 999px;
  padding: 2px 8px;
  font-size: 11px;
  color: var(--mode-muted);
}
.garden__badge--l1 {
  color: var(--mode-success);
  border-color: var(--mode-success);
}
.garden__badge--l2 {
  color: var(--mode-muted);
}
.garden__seed-desc {
  margin: var(--sp-2) 0 0;
  font-size: 13px;
  line-height: 1.6;
}
.garden__trust,
.garden__source,
.garden__version,
.garden__ark-note {
  margin: var(--sp-2) 0 0;
  font-size: 12px;
  color: var(--mode-muted);
}
.garden__trust-parts {
  margin: var(--sp-1) 0 0;
  padding-left: var(--sp-4);
  font-size: 12px;
  color: var(--mode-muted);
}
.garden__perms {
  margin-top: var(--sp-2);
  font-size: 12px;
}
.garden__perms ul {
  margin: var(--sp-1) 0 0;
  padding-left: var(--sp-4);
  line-height: 1.6;
}
.garden__docs {
  margin: var(--sp-2) 0 0;
  font-size: 12px;
}
.garden__docs a {
  color: var(--mode-accent);
}
.garden__actions {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
  margin-top: var(--sp-3);
}
.garden__action {
  border: 1px solid var(--mode-accent);
  border-radius: var(--radius-md);
  background: var(--mode-accent);
  color: var(--mode-bg);
  font: inherit;
  font-size: 13px;
  padding: var(--sp-2) var(--sp-3);
  cursor: pointer;
  text-decoration: none;
}
.garden__action--ghost {
  background: transparent;
  border-color: var(--mode-border);
  color: var(--mode-ink);
}
.garden__action:disabled {
  opacity: 0.45;
  cursor: default;
}
.garden__installed-note {
  margin: var(--sp-2) 0 0;
  font-size: 12px;
  color: var(--mode-success);
}
.garden__detail {
  margin-top: var(--sp-3);
  padding-top: var(--sp-3);
  border-top: 1px solid var(--mode-border);
  font-size: 13px;
}
.garden__detail h4 {
  margin: 0 0 var(--sp-2);
  font-size: 13px;
}
.garden__review-list,
.garden__ark-links {
  margin: var(--sp-2) 0;
  padding-left: var(--sp-4);
  line-height: 1.6;
  word-break: break-word;
}
.garden__no-ratings,
.garden__review-needs-install {
  color: var(--mode-muted);
  font-size: 12px;
}
.garden__review-form,
.garden__ark-form {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
  align-items: center;
  margin-top: var(--sp-2);
}
.garden__review-form select {
  border: 1px solid var(--mode-border-strong);
  border-radius: var(--radius-sm);
  background: var(--mode-bg);
  color: var(--mode-ink);
  font: inherit;
  padding: var(--sp-1) var(--sp-2);
}
.garden__review-form button,
.garden__ark-form button,
.garden__publish button {
  border: 1px solid var(--mode-border);
  border-radius: var(--radius-md);
  background: transparent;
  color: var(--mode-ink);
  font: inherit;
  font-size: 13px;
  padding: var(--sp-2) var(--sp-3);
  cursor: pointer;
}
.garden__ark {
  margin-top: var(--sp-3);
}
.garden__publish,
.garden__queue {
  margin-top: 18px;
  padding-top: var(--sp-4);
  border-top: 1px solid var(--mode-border);
}
.garden__publish h3,
.garden__queue h3 {
  margin: 0 0 var(--sp-2);
  font-size: var(--fs-md);
}
.garden__publish p,
.garden__queue p {
  font-size: 13px;
  color: var(--mode-muted);
  line-height: 1.6;
}
.garden__manifest {
  width: 100%;
  box-sizing: border-box;
  margin: var(--sp-2) 0;
  font-family: var(--font-mono);
  resize: vertical;
}
.garden__scan ul {
  padding-left: var(--sp-4);
  font-size: 13px;
  line-height: 1.7;
}
.garden__scan .is-fail {
  color: var(--mode-error);
}
.garden__queue-list {
  padding-left: var(--sp-4);
  font-size: 13px;
  line-height: 1.7;
}
</style>
